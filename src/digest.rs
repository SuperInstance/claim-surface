//! Stable content digests, computed from source text only (never from export
//! ids). Two modes:
//!
//! * digest       -- whitespace/comment-normalized (stable under formatting).
//! * digest_alpha -- additionally alpha-renames bound variables to canonical
//!   names, so it is stable under binder renaming (upstream issues #58/#59 make
//!   binder names / export ids unstable, so we normalize them away).
//!
//! The hash is FNV-1a 64 (documented, reproducible, non-cryptographic).

use crate::lexer::{Lexer, TokKind};
use crate::model::Digest;

pub const FNV_OFFSET: u64 = 0xcbf29ce484222325;
pub const FNV_PRIME: u64 = 0x100000001b3;

/// Maximum alpha-normalizer recursion depth (guards against adversarial
/// deeply-nested input that would otherwise overflow the stack).
const MAX_DEPTH: usize = 256;

pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h = FNV_OFFSET;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(FNV_PRIME);
    }
    h
}

fn hex64(v: u64) -> String {
    format!("{:016x}", v)
}

fn from_hash(v: u64) -> Digest {
    Digest(hex64(v))
}

/// A token for the alpha normalizer: identifiers are bindable, everything else
/// is opaque structure.
enum ATok {
    Id(String),
    Op(String),
}

impl ATok {
    fn text(&self) -> &str {
        match self {
            ATok::Id(s) => s,
            ATok::Op(s) => s,
        }
    }
    fn is_id(&self) -> bool {
        matches!(self, ATok::Id(_))
    }
}

fn to_atoks(text: &str) -> Vec<ATok> {
    let mut out = Vec::new();
    for t in Lexer::new(text).collect() {
        if t.kind == TokKind::Eof {
            break;
        }
        match t.kind {
            TokKind::Ident => out.push(ATok::Id(t.text.to_string())),
            _ => out.push(ATok::Op(t.text.to_string())),
        }
    }
    out
}

/// Whitespace/comment-normalized canonical token string.
pub fn normalize(text: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for t in Lexer::new(text).collect() {
        if t.kind == TokKind::Eof {
            break;
        }
        parts.push(t.text);
    }
    parts.join(" ")
}

fn is_open(s: &str) -> bool {
    matches!(s, "(" | "{" | "[" | "\u{2983}" | "\u{27E8}" | "\u{2039}")
}

fn matching_close(s: &str) -> &str {
    match s {
        "(" => ")",
        "{" => "}",
        "[" => "]",
        "\u{2983}" => "\u{2984}",
        "\u{27E8}" => "\u{27E9}",
        "\u{2039}" => "\u{203A}",
        _ => ")",
    }
}

fn is_intro(s: &str) -> bool {
    // Note: U+21A6 (↦) is deliberately NOT an intro binder; it is a binder
    // *separator* (maps-to) that must never introduce fresh names on its right
    // (CS-R3-residual-A).
    matches!(
        s,
        "\u{2200}" | "\u{2203}" | "\u{03BB}" | "fun" | "\u{03A3}" | "\u{03A0}"
    )
}

fn is_binder_term(s: &str) -> bool {
    matches!(s, "," | "=>" | "\u{21A6}" | "\u{2192}")
}

/// Whether the bracket group at `i` (a `(`, `{`, or `[`) is a Pi-type binder
/// group in arrow position: it contains a top-level `:` and is immediately
/// followed by an arrow (`→`, `↦`, or ASCII `->`). Non-dependent groups such as
/// `(A → B)` contain no `:`, so they are not treated as binders.
fn arrow_binder_group(toks: &[ATok], i: usize) -> bool {
    let open = toks[i].text();
    let close = matching_close(open);
    let mut j = i + 1;
    let mut saw_ident = false;
    // The tokens before the first top-level ':' must all be binder identifiers.
    // Reject groups that start with a binder keyword or nested opener such as
    // `(∀ w : …)` / `(∃ …)` / `(fun …)` / `((…))` (D1 nested-enclosing-binder).
    while j < toks.len() {
        let t = toks[j].text();
        if t == ":" {
            break;
        }
        if t == open || t == close {
            return false;
        }
        if toks[j].is_id() {
            saw_ident = true;
        } else {
            return false;
        }
        j += 1;
    }
    if !saw_ident || j >= toks.len() || toks[j].text() != ":" {
        return false;
    }
    // Skip from the ':' to the matching close, tracking nested brackets.
    let mut depth = 1usize;
    while j < toks.len() {
        let t = toks[j].text();
        if t == open {
            depth += 1;
        } else if t == close {
            depth -= 1;
            if depth == 0 {
                break;
            }
        }
        j += 1;
    }
    if depth != 0 || j >= toks.len() {
        return false;
    }
    let next = j + 1;
    if next >= toks.len() {
        return false;
    }
    let t = toks[next].text();
    t == "\u{2192}"
        || t == "\u{21A6}"
        || (t == "-" && next + 1 < toks.len() && toks[next + 1].text() == ">")
}

/// Declaration keywords whose parameter binder groups are alpha-normalized.
fn is_decl_keyword(s: &str) -> bool {
    matches!(
        s,
        "def"
            | "abbrev"
            | "structure"
            | "inductive"
            | "class"
            | "theorem"
            | "lemma"
            | "instance"
            | "opaque"
            | "axiom"
            | "example"
    )
}

struct Alpha {
    scopes: Vec<Vec<(String, String)>>,
    counter: usize,
    depth: usize,
    /// Whether we are between a declaration keyword and its type ascription
    /// (i.e. the declaration's parameter binder region).
    decl_binders: bool,
    /// Whether an arrow-binder scope is currently pushed (the Pi-binder scope
    /// between the type `:` and `:=`). Popped at `:=` so free proof-body
    /// identifiers are not renamed by statement binders (CS-R3-residual-B).
    arrow_scope_active: bool,
}

impl Alpha {
    fn new() -> Self {
        Alpha {
            scopes: Vec::new(),
            counter: 0,
            depth: 0,
            decl_binders: false,
            arrow_scope_active: false,
        }
    }
    fn fresh(&mut self) -> String {
        self.counter += 1;
        // `#` cannot occur in a Lean identifier, so a fresh name can never
        // collide with a source identifier (the alpha-digest collision fix).
        format!("v#{}", self.counter)
    }
    fn lookup(&self, name: &str) -> Option<String> {
        for sc in self.scopes.iter().rev() {
            for (n, c) in sc.iter().rev() {
                if n == name {
                    return Some(c.clone());
                }
            }
        }
        None
    }
    fn bind(&mut self, name: &str) -> String {
        let c = self.fresh();
        self.scopes
            .last_mut()
            .unwrap()
            .push((name.to_string(), c.clone()));
        c
    }
    fn push_scope(&mut self) {
        self.scopes.push(Vec::new());
    }
    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    /// Process an opening bracket as a declaration binder group: bind the
    /// identifiers before the first ':', then scan the type until the matching
    /// close. Binds into the current scope (the declaration scope persists so
    /// the binders stay visible in the type and body).
    fn bind_group(&mut self, toks: &[ATok], i: &mut usize, open: &str) -> Vec<String> {
        let close = matching_close(open).to_string();
        let mut out = vec![open.to_string()];
        *i += 1;
        loop {
            if *i >= toks.len() {
                break;
            }
            let u = &toks[*i];
            if u.is_id() {
                let name = u.text().to_string();
                if name == "_" {
                    out.push("_".to_string());
                } else {
                    let c = self.bind(&name);
                    out.push(c);
                }
                *i += 1;
            } else if u.text() == ":" {
                out.push(":".to_string());
                *i += 1;
                let saved = self.decl_binders;
                self.decl_binders = false;
                let ty = self.seq(toks, i, &[close.as_str()]);
                out.extend(ty);
                self.decl_binders = saved;
                break;
            } else {
                break;
            }
        }
        if *i < toks.len() && toks[*i].text() == close {
            out.push(close);
            *i += 1;
        }
        out
    }

    /// Normalize a token sequence until one of stops (texts) or EOF.
    fn seq(&mut self, toks: &[ATok], i: &mut usize, stops: &[&str]) -> Vec<String> {
        if self.depth >= MAX_DEPTH {
            // Depth-limited: emit the remaining tokens literally (no recursion).
            let mut out = Vec::new();
            while *i < toks.len() && !stops.contains(&toks[*i].text()) {
                out.push(toks[*i].text().to_string());
                *i += 1;
            }
            return out;
        }
        self.depth += 1;
        let mut out = Vec::new();
        while *i < toks.len() {
            let text = toks[*i].text().to_string();
            if stops.contains(&text.as_str()) {
                break;
            }
            if is_open(&text) {
                if self.decl_binders {
                    let grp = self.bind_group(toks, i, &text);
                    out.extend(grp);
                    continue;
                }
                if arrow_binder_group(toks, *i) {
                    if !self.arrow_scope_active {
                        self.push_scope();
                        self.arrow_scope_active = true;
                    }
                    let grp = self.bind_group(toks, i, &text);
                    out.extend(grp);
                    continue;
                }
                let close = matching_close(&text).to_string();
                out.push(text.clone());
                self.push_scope();
                *i += 1;
                let inner = self.seq(toks, i, &[close.as_str()]);
                out.extend(inner);
                if *i < toks.len() && toks[*i].text() == close {
                    out.push(close);
                    *i += 1;
                }
                self.pop_scope();
            } else if is_intro(&text) {
                out.push(text.clone());
                self.push_scope();
                *i += 1;
                // binder list
                loop {
                    if *i >= toks.len() {
                        break;
                    }
                    let t = &toks[*i];
                    let tt = t.text().to_string();
                    if is_open(&tt) {
                        let close = matching_close(&tt).to_string();
                        out.push(tt.clone());
                        *i += 1;
                        loop {
                            if *i >= toks.len() {
                                break;
                            }
                            let u = &toks[*i];
                            if u.is_id() {
                                let name = u.text().to_string();
                                if name == "_" {
                                    out.push("_".to_string());
                                } else {
                                    let c = self.bind(&name);
                                    out.push(c);
                                }
                                *i += 1;
                            } else {
                                break;
                            }
                        }
                        if *i < toks.len() && toks[*i].text() == ":" {
                            out.push(":".to_string());
                            *i += 1;
                            let ty = self.seq(toks, i, &[close.as_str()]);
                            out.extend(ty);
                        }
                        if *i < toks.len() && toks[*i].text() == close {
                            out.push(close);
                            *i += 1;
                        }
                    } else if t.is_id() {
                        let name = t.text().to_string();
                        if name == "_" {
                            out.push("_".to_string());
                        } else {
                            let c = self.bind(&name);
                            out.push(c);
                        }
                        *i += 1;
                    } else if tt == ":" {
                        out.push(":".to_string());
                        *i += 1;
                        let mut type_stops: Vec<&str> = vec![",", "=>", "\u{21A6}", "\u{2192}"];
                        for s in stops {
                            if !type_stops.contains(s) {
                                type_stops.push(s);
                            }
                        }
                        let ty = self.seq(toks, i, &type_stops);
                        out.extend(ty);
                        break;
                    } else {
                        break;
                    }
                }
                if *i < toks.len() && is_binder_term(toks[*i].text()) {
                    out.push(toks[*i].text().to_string());
                    *i += 1;
                }
                let mut body_stops: Vec<&str> = stops.to_vec();
                for s in [",", "=>", "\u{21A6}", "\u{2192}"] {
                    if !body_stops.contains(&s) {
                        body_stops.push(s);
                    }
                }
                let body = self.seq(toks, i, &body_stops);
                out.extend(body);
                self.pop_scope();
            } else if toks[*i].is_id() {
                let name = toks[*i].text().to_string();
                if is_decl_keyword(&name) {
                    self.decl_binders = true;
                    self.push_scope();
                }
                match self.lookup(&name) {
                    Some(c) => out.push(c),
                    None => out.push(name),
                }
                *i += 1;
            } else {
                if text == ":" {
                    self.decl_binders = false;
                    if self.arrow_scope_active {
                        self.pop_scope();
                        self.arrow_scope_active = false;
                    }
                }
                out.push(text);
                *i += 1;
            }
        }
        self.depth -= 1;
        out
    }
}

/// Alpha-normalize (binder-renaming) canonical token string.
pub fn normalize_alpha(text: &str) -> String {
    let toks = to_atoks(text);
    let mut alpha = Alpha::new();
    alpha.push_scope();
    let mut i = 0usize;
    let out = alpha.seq(&toks, &mut i, &[]);
    out.join(" ")
}

/// Whitespace-normalized digest.
pub fn digest_of(text: &str) -> Digest {
    from_hash(fnv1a64(normalize(text).as_bytes()))
}

/// Binder-renaming (alpha) digest.
pub fn digest_alpha_of(text: &str) -> Digest {
    from_hash(fnv1a64(normalize_alpha(text).as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitespace_stable() {
        let a = "def foo : Prop := A \u{2227} B";
        let b = "def   foo :  Prop := A\u{2227}B";
        assert_eq!(digest_of(a), digest_of(b));
    }

    #[test]
    fn binder_rename_stable_forall() {
        let a = "def foo : Prop := \u{2200} (n : \u{2115}), n = n";
        let b = "def foo : Prop := \u{2200} (m : \u{2115}), m = m";
        assert_eq!(digest_alpha_of(a), digest_alpha_of(b));
    }

    #[test]
    fn binder_rename_stable_fun() {
        let a = "fun x => x";
        let b = "fun y => y";
        assert_eq!(digest_alpha_of(a), digest_alpha_of(b));
    }

    #[test]
    fn binder_rename_stable_decl_params() {
        // GPU-CS-2: explicit declaration binders are normalized too.
        let a = "theorem t (x : Nat) : P x := trivial";
        let b = "theorem t (y : Nat) : P y := trivial";
        assert_eq!(digest_alpha_of(a), digest_alpha_of(b));
    }

    #[test]
    fn binder_rename_stable_arrow_parenthesized() {
        // CS-R3: `(x : T) → P x` binders in the type are normalized too.
        let a = "theorem t : (x : Nat) → P x := trivial";
        let b = "theorem t : (y : Nat) → P y := trivial";
        assert_eq!(digest_alpha_of(a), digest_alpha_of(b));
    }

    #[test]
    fn nondependent_arrow_not_alpha_renamed() {
        // `(A → B)` has no binder (no ':'); distinct constants stay distinct.
        assert_ne!(
            digest_alpha_of("theorem t : (A → B) := f"),
            digest_alpha_of("theorem t : (C → D) := f")
        );
    }

    #[test]
    fn d1_nested_enclosing_binder_arrow_stable() {
        // The inner `(∀ w : …, w = w → w = a)` group is a nested forall, not an
        // arrow binder; the enclosing `a`/`b` binder must stay alpha-stable.
        let a = "theorem t : ∀ a : Nat, (∀ w : Nat, w = w → w = a) → True := by trivial";
        let b = "theorem t : ∀ b : Nat, (∀ w : Nat, w = w → w = b) → True := by trivial";
        assert_eq!(digest_alpha_of(a), digest_alpha_of(b));
    }

    #[test]
    fn maps_to_does_not_bind_right() {
        // CS-R3-residual-A: `↦` is a binder separator, not an intro; it must
        // never introduce fresh names for the tokens on its right.
        assert_ne!(
            digest_alpha_of("def f := x ↦ P x"),
            digest_alpha_of("def f := x ↦ Q y")
        );
        assert_ne!(
            digest_alpha_of("theorem t : (x : Nat) ↦ P x"),
            digest_alpha_of("theorem t : (x : Nat) ↦ Q y")
        );
        // `fun x ↦ x` still alpha-renames its binder.
        assert_eq!(digest_alpha_of("fun x ↦ x"), digest_alpha_of("fun y ↦ y"));
    }

    #[test]
    fn arrow_binder_scope_ends_at_assign() {
        // CS-R3-residual-B: statement binders must not rename free proof-body
        // identifiers after `:=`.
        assert_eq!(
            digest_alpha_of("theorem t : (x : Nat) → P x := x"),
            digest_alpha_of("theorem t : (y : Nat) → P y := x")
        );
        assert_ne!(
            digest_alpha_of("theorem t : (x : Nat) → P x := x"),
            digest_alpha_of("theorem t : (y : Nat) → P y := y")
        );
    }

    #[test]
    fn alpha_no_collision_with_source_ident() {
        // GPU-CS-1: a free identifier literally named a1 must not collide with
        // a generated fresh binder name.
        let a = "theorem t : Prop := \u{2200} (a1 : Nat), a1 = a1";
        let b = "theorem t : Prop := \u{2200} (x : Nat), a1 = a1";
        assert_ne!(digest_alpha_of(a), digest_alpha_of(b));
    }

    #[test]
    fn constants_preserved() {
        let a = "\u{2200} (n : \u{2115}), f n";
        let norm = normalize_alpha(a);
        assert_eq!(norm, "\u{2200} ( v#1 : \u{2115} ) , f v#1");
    }

    #[test]
    fn deep_nesting_is_bounded() {
        // GPU-CS-4: 20k nested parens must not overflow the stack.
        let mut s = String::from("def foo : Nat := ");
        for _ in 0..20_000 {
            s.push('(');
        }
        s.push('0');
        for _ in 0..20_000 {
            s.push(')');
        }
        let _ = digest_alpha_of(&s);
        let _ = digest_of(&s);
    }

    #[test]
    fn fnv_known_vector() {
        assert_eq!(fnv1a64(b""), 0xcbf29ce484222325);
        assert_eq!(fnv1a64(b"a"), 0xaf63dc4c8601ec8c);
    }
}

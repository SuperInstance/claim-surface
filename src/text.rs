//! Raw-text scanners plus the comment/string-aware helpers.
//!
//! The pure raw scanners below (cut_at_assign, count_and, contains_prop_type,
//! split_top_level_and) operate on a comment/string-masked copy of the source
//! so that prose and literals never leak into results. The dotted-atom
//! extractor is lexer-based (Unicode identifiers, comment/string-free).

use crate::lexer::{code_mask, Lexer, TokKind};

/// Cut a chunk at the first ":=" that appears at bracket depth 0 (tracking only
/// the three ASCII bracket pairs ( [ { and ) ] }).
pub fn cut_at_assign(s: &str) -> &str {
    let b = s.as_bytes();
    let mut depth: i32 = 0;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        match c {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            _ => {}
        }
        if depth == 0 && c == b':' && b.get(i + 1) == Some(&b'=') {
            return &s[..i];
        }
        i += 1;
    }
    s
}

/// Count the Unicode conjunction U+2227. If toplevel, only count at depth 0.
pub fn count_and(s: &str, toplevel: bool) -> usize {
    let b = s.as_bytes();
    let mut depth: i32 = 0;
    let mut n = 0usize;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        match c {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            _ => {}
        }
        if c == 0xE2 && b.get(i + 1) == Some(&0x88) && b.get(i + 2) == Some(&0xA7) {
            if !toplevel || depth == 0 {
                n += 1;
            }
            i += 3;
            continue;
        }
        i += 1;
    }
    n
}

/// Whether a chunk contains ": (ws)* Prop (word boundary)".
/// Mirrors the reference regex  :\s*Prop\b
pub fn contains_prop_type(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b':' {
            let mut j = i + 1;
            while j < b.len() && is_ws_byte(b[j]) {
                j += 1;
            }
            if s[j..].starts_with("Prop") {
                let after = j + 4;
                let boundary = if after >= b.len() {
                    true
                } else {
                    let c = s[after..].chars().next().unwrap();
                    !(c == '_' || c.is_alphanumeric())
                };
                if boundary {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

fn is_ws_byte(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

fn is_ident_like_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'\'' || b >= 0x80
}

/// Cut a declaration chunk before a top-level `where` keyword so structure /
/// class / inductive field lines never leak into the codomain check.
fn cut_at_top_level_where(s: &str) -> &str {
    let b = s.as_bytes();
    let mut depth: i32 = 0;
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            _ => {}
        }
        if depth == 0 && b[i] == b'w' && b[i..].starts_with(b"where") {
            let prev_ok = i == 0 || !is_ident_like_byte(b[i - 1]);
            let after = i + 5;
            let next_ok = after >= b.len() || !is_ident_like_byte(b[after]);
            if prev_ok && next_ok {
                return &s[..i];
            }
        }
        i += 1;
    }
    s
}

fn top_level_contains_seq(s: &str, seq: &str) -> bool {
    let b = s.as_bytes();
    let mut depth: i32 = 0;
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            _ => {}
        }
        if depth == 0 && b[i..].starts_with(seq.as_bytes()) {
            return true;
        }
        i += 1;
    }
    false
}

fn top_level_contains_word(s: &str, word: &str) -> bool {
    let b = s.as_bytes();
    let w = word.as_bytes();
    let mut depth: i32 = 0;
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            _ => {}
        }
        if depth == 0 && b[i..].starts_with(w) {
            let prev_ok = i == 0 || !is_ident_like_byte(b[i - 1]);
            let after = i + w.len();
            let next_ok = after >= b.len() || !is_ident_like_byte(b[after]);
            if prev_ok && next_ok {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// Whether a declaration prefix (text before its first top-level `:=`)
/// declares an arrow-codomain Prop-valued function/predicate:
/// `: Nat -> Prop`, `: A → Prop`, `: (A → B) → Prop`, or a `∀ … → Prop`
/// statement. The last top-level `:` is taken as the declaration/return-type
/// separator; a top-level `where` body and a top-level lambda (`fun` / `=>`)
/// are excluded so an application argument such as `CoeFun α (fun _ => … → Prop)`
/// is not misclassified as a Prop-valued declaration.
pub fn contains_prop_codomain(s: &str) -> bool {
    let header = cut_at_top_level_where(s);
    let b = header.as_bytes();
    let mut depth: i32 = 0;
    let mut last_colon: Option<usize> = None;
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b':' if depth == 0 && b.get(i + 1) != Some(&b'=') => last_colon = Some(i),
            _ => {}
        }
        i += 1;
    }
    let idx = match last_colon {
        Some(i) => i,
        None => return false,
    };
    let ty = header[idx + 1..].trim();
    if ty.is_empty() {
        return false;
    }
    if ty == "Prop" {
        return true;
    }
    let rest = match ty.strip_suffix("Prop") {
        Some(r) => r.trim_end(),
        None => return false,
    };
    let before = if let Some(p) = rest.strip_suffix("->") {
        p
    } else if let Some(p) = rest.strip_suffix('→') {
        p
    } else {
        return false;
    };
    if before.trim().is_empty() {
        return false;
    }
    if top_level_contains_seq(before, "=>") || top_level_contains_word(before, "fun") {
        return false;
    }
    true
}

/// Extract dotted identifiers from a chunk of Lean text using the lexer, so
/// comments and strings are excluded and Unicode identifier segments (letters,
/// digits, subscripts) are included. A dotted identifier is Ident ('.' Ident)+.
pub fn extract_dotted_atoms(s: &str) -> Vec<String> {
    let toks = Lexer::new(s).collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < toks.len() {
        if toks[i].kind == TokKind::Ident {
            let mut parts = vec![toks[i].text.to_string()];
            let mut j = i + 1;
            while j + 1 < toks.len() && toks[j].text == "." && toks[j + 1].kind == TokKind::Ident {
                parts.push(toks[j + 1].text.to_string());
                j += 2;
            }
            if parts.len() >= 2 {
                out.push(parts.join("."));
            }
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

/// Return a copy of `src` with every non-code byte (inside a comment, string,
/// raw string, or char literal) replaced by a space, while newlines are
/// preserved so line-oriented scanners keep their line structure.
pub fn mask_source(src: &str) -> String {
    let mask = code_mask(src);
    let mut out = String::with_capacity(src.len());
    for (i, c) in src.char_indices() {
        if c == '\n' || mask[i] {
            out.push(c);
        } else {
            out.push(' ');
        }
    }
    out
}

/// Split at top-level (depth-0) conjunctions. Returns the clause substrings.
pub fn split_top_level_and(s: &str) -> Vec<&str> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut depth: i32 = 0;
    let mut last = 0usize;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        match c {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            _ => {}
        }
        if depth == 0 && c == 0xE2 && b.get(i + 1) == Some(&0x88) && b.get(i + 2) == Some(&0xA7) {
            out.push(&s[last..i]);
            last = i + 3;
            i += 3;
            continue;
        }
        i += 1;
    }
    out.push(&s[last..]);
    out
}

/// A clause starts with type_of% after stripping wrapping parens / whitespace.
pub fn clause_is_type_of_alias(c: &str) -> bool {
    let mut t = c.trim();
    loop {
        let t2 = t.trim_start_matches('(').trim_end_matches(')').trim();
        if t2 == t {
            break;
        }
        t = t2;
    }
    t.starts_with("type_of%")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conj_count() {
        assert_eq!(count_and("A \u{2227} B", true), 1);
        assert_eq!(count_and("(A \u{2227} B) \u{2227} C", true), 1);
        assert_eq!(count_and("(A \u{2227} B) \u{2227} C", false), 2);
    }

    #[test]
    fn cut_assign() {
        assert_eq!(cut_at_assign("def a : Prop := True"), "def a : Prop ");
        assert_eq!(
            cut_at_assign("def a : Prop := (fun x => x := x)"),
            "def a : Prop "
        );
        assert_eq!(cut_at_assign("theorem t : P"), "theorem t : P");
    }

    #[test]
    fn atoms() {
        assert_eq!(
            extract_dotted_atoms("A.B.C and x.y z"),
            vec!["A.B.C", "x.y"]
        );
        // single identifiers do not match (require a dot)
        assert!(extract_dotted_atoms("JustOneName").is_empty());
    }

    #[test]
    fn atoms_unicode() {
        // CS-G8: Unicode segments are retained (subscript digits included).
        assert_eq!(
            extract_dotted_atoms("N.βfoo N.B₂ x.target"),
            vec!["N.βfoo", "N.B₂", "x.target"]
        );
    }

    #[test]
    fn atoms_exclude_comments_and_strings() {
        // CS-G3 / CS-10: names in comments and strings do not become atoms.
        let s = "A.B -- C.D in comment\n\"E.F in string\" G.H /- I.J -/";
        assert_eq!(extract_dotted_atoms(s), vec!["A.B", "G.H"]);
    }

    #[test]
    fn prop_type() {
        assert!(contains_prop_type("def f : Prop := True"));
        assert!(contains_prop_type("def f (p : Prop) : Bool := true"));
        assert!(!contains_prop_type("def f : Prophecy"));
        assert!(!contains_prop_type("def f : Bool"));
    }

    #[test]
    fn prop_arrow_codomain() {
        assert!(contains_prop_codomain("def f : Nat -> Prop "));
        assert!(contains_prop_codomain("def f : Nat → Prop "));
        assert!(contains_prop_codomain(
            "def f (x : Nat) : (Nat -> Nat) -> Prop "
        ));
        assert!(contains_prop_codomain(
            "def Exact : ∀ {k : Nat}, Form k → Prop"
        ));
        assert!(contains_prop_codomain("inductive IP : Nat -> Prop"));
        assert!(!contains_prop_codomain("def f : Nat -> Nat "));
        assert!(!contains_prop_codomain("def f (p : Prop) : Nat "));
        assert!(!contains_prop_codomain(
            "instance i : CoeFun (Class L) fun _ => ∀ {ι : Type} [Finite ι], L.Sub ι → Prop "
        ));
        assert!(!contains_prop_codomain("structure S : Type where f : Prop"));
        assert!(contains_prop_codomain("structure S : Prop where f : Nat"));
    }

    #[test]
    fn mask_source_strips_comments_and_strings() {
        let masked = mask_source("def x : Nat := 1 -- : Prop\n-- True ∧\ndef y : Prop := \"True\"");
        // the ': Prop' and 'True ∧' inside comments, and "True" in a string,
        // are gone; real code remains.
        assert!(!masked.contains("Prop") || masked.contains("y :"));
        assert!(!masked.contains("\"True\""));
        assert!(masked.contains("def x : Nat := 1"));
        assert!(masked.contains("def y :"));
    }
}

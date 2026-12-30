//! Dependency closure over the claim surface, with a namespace-aware
//! strict/loose resolver and ambiguity accounting.
//!
//! Resolution order of a reference from a declaration in namespace `ns`:
//! namespace-relative exact (ns.name, parent ns.name, ..., name), then opened
//! namespaces, unique dotted suffix, then a conservative last-segment fallback
//! (first segment not lowercase; atom prefix is a known namespace; target FQN
//! lives under that prefix). `@name` references and bare same-namespace
//! identifiers are resolved too. Bare identifiers are an *approximate*
//! confidence class: local binders and tactic/keyword tokens are filtered
//! heuristically, and a separate dotted-only (high-confidence) closure is
//! reported alongside.

use std::collections::{HashMap, HashSet};

use crate::lexer::{Lexer, TokKind, Token};
use crate::model::{Decl, DeclKind, Name};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ResolveKind {
    Exact,
    Suffix,
    LastSeg,
    Bare,
    AtRef,
    Ambiguous,
    External,
}

impl ResolveKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ResolveKind::Exact => "exact",
            ResolveKind::Suffix => "suffix",
            ResolveKind::LastSeg => "last_seg",
            ResolveKind::Bare => "bare",
            ResolveKind::AtRef => "at_ref",
            ResolveKind::Ambiguous => "ambiguous",
            ResolveKind::External => "external",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ResolutionStats {
    pub exact: usize,
    pub suffix: usize,
    pub last_seg: usize,
    pub bare: usize,
    pub at_ref: usize,
    /// Distinct ambiguous references, summed over declarations (deduplicated).
    pub ambiguous: usize,
    /// Raw ambiguous occurrences (not deduplicated).
    pub ambiguous_raw: usize,
    pub external: usize,
}

/// A resolved dependency edge (one record in the `edges` export).
#[derive(Debug, Clone)]
pub struct Edge {
    pub from: String,
    pub from_line: u32,
    pub from_kind: DeclKind,
    pub to: String,
    pub kind: ResolveKind,
    pub token: String,
    /// Number of source occurrences this deduplicated edge aggregates.
    pub occurrences: usize,
}

/// One ambiguous reference with its candidate targets.
#[derive(Debug, Clone)]
pub struct AmbiguousRef {
    pub token: String,
    pub candidates: Vec<String>,
    /// Number of source occurrences this deduplicated reference aggregates.
    pub occurrences: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RefKind {
    Dotted,
    AtIdent,
    Bare,
}

#[derive(Debug, Clone)]
struct Ref {
    kind: RefKind,
    text: String,
}

/// Keywords/tactic words that are never declaration references (bare-ref filter).
const BARE_STOP_WORDS: &[&str] = &[
    "let",
    "have",
    "show",
    "suffices",
    "by",
    "fun",
    "if",
    "then",
    "else",
    "match",
    "do",
    "return",
    "in",
    "where",
    "with",
    "hiding",
    "deriving",
    "at",
    "using",
    "as",
    "from",
    "to",
    "of",
    "and",
    "or",
    "not",
    "forall",
    "exists",
    "lambda",
    "sorry",
    "admit",
    "done",
    "exact",
    "apply",
    "intro",
    "intros",
    "rfl",
    "rwa",
    "simp",
    "simpa",
    "ext",
    "use",
    "refine",
    "constructor",
    "cases",
    "rcases",
    "induction",
    "assumption",
    "omega",
    "ring",
    "linarith",
    "tauto",
    "nlinarith",
    "positivity",
    "norm_num",
    "aesop",
    "grind",
    "exfalso",
    "contradiction",
    "trivial",
    "left",
    "right",
    "first",
    "focus",
    "all_goals",
    "any_goals",
    "change",
    "rw",
    "conv",
    "calc",
    "subst",
    "injection",
    "infer_instance",
    "inferInstance",
    "obtain",
    "rintro",
    "rintros",
    "nomatch",
    "theorem",
    "lemma",
    "def",
    "abbrev",
    "structure",
    "class",
    "inductive",
    "instance",
    "opaque",
    "axiom",
    "example",
    "namespace",
    "section",
    "end",
    "open",
    "attribute",
    "set_option",
    "variable",
    "variables",
    "universe",
    "universes",
    "macro",
    "elab",
    "syntax",
    "notation",
    "infix",
    "prefix",
    "postfix",
    "mutual",
    "private",
    "protected",
    "partial",
    "noncomputable",
    "unsafe",
    "scoped",
    "local",
    "nonrec",
    "irreducible",
    "meta",
];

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

/// Collect the identifiers in a binder group starting at `open_pos` (a `(`,
/// `{`, or `[` token): the names before the first `:` are binders. Returns the
/// collected names and the token index just past the matching close.
fn collect_group_binders(toks: &[Token], open_pos: usize, open: &str) -> (HashSet<String>, usize) {
    let close = match open {
        "(" => ")",
        "{" => "}",
        "[" => "]",
        _ => ")",
    };
    let mut names = HashSet::new();
    let mut j = open_pos + 1;
    while j < toks.len() {
        let t = &toks[j];
        if t.text == ":" || t.text == close {
            break;
        }
        if t.kind == TokKind::Ident {
            names.insert(t.text.to_string());
        }
        j += 1;
    }
    // skip to the matching close bracket
    let mut depth = 1usize;
    while j < toks.len() {
        if toks[j].text == open {
            depth += 1;
        } else if toks[j].text == close {
            depth -= 1;
            if depth == 0 {
                j += 1;
                break;
            }
        }
        j += 1;
    }
    (names, j)
}

/// Collect the local binder names introduced by a declaration's header and by
/// common binder forms in the body (`let`, `have`, `suffices`, `intro(s)`,
/// `obtain`, `fun`, `∀`/`∃`/`λ`). These names are excluded from bare-reference
/// resolution so locals do not become dependency edges.
fn collect_bound_names(text: &str) -> HashSet<String> {
    let toks = Lexer::new(text).collect();
    let mut out = HashSet::new();
    let n = toks.len();

    // 1. header parameter binders: [modifiers] keyword name, then binder groups
    //    until the type ascription ':'.
    let mut i = 0usize;
    while i < n {
        if toks[i].kind == TokKind::Ident && is_decl_keyword(toks[i].text) {
            let mut j = i + 1;
            if j < n && toks[j].kind == TokKind::Ident {
                j += 1;
                while j + 1 < n && toks[j].text == "." && toks[j + 1].kind == TokKind::Ident {
                    j += 2;
                }
            }
            while j < n {
                let t = toks[j].text;
                if t == "(" || t == "{" || t == "[" {
                    let (names, k) = collect_group_binders(&toks, j, t);
                    out.extend(names);
                    j = k;
                } else if t == ":" || t == "=" {
                    break;
                } else {
                    j += 1;
                }
            }
            break;
        }
        i += 1;
    }

    // 2. body binders: let/have/intro/obtain/fun/∀/∃/λ.
    i = 0;
    while i < n {
        let t = toks[i].text;
        if toks[i].kind == TokKind::Ident {
            match t {
                "let" | "have" | "suffices" | "intro" | "intros" | "obtain" | "rintro"
                | "rintros" => {
                    let mut j = i + 1;
                    while j < n {
                        if toks[j].kind == TokKind::Ident {
                            out.insert(toks[j].text.to_string());
                            j += 1;
                        } else if toks[j].text == "⟨" {
                            j += 1;
                            while j < n && toks[j].text != "⟩" {
                                if toks[j].kind == TokKind::Ident {
                                    out.insert(toks[j].text.to_string());
                                }
                                j += 1;
                            }
                            j += 1;
                        } else {
                            break;
                        }
                    }
                    i = j;
                    continue;
                }
                "fun" => {
                    let mut j = i + 1;
                    while j < n {
                        if toks[j].kind == TokKind::Ident {
                            out.insert(toks[j].text.to_string());
                            j += 1;
                        } else if toks[j].text == "(" || toks[j].text == "{" || toks[j].text == "["
                        {
                            let (names, k) = collect_group_binders(&toks, j, toks[j].text);
                            out.extend(names);
                            j = k;
                        } else {
                            break;
                        }
                    }
                    i = j;
                    continue;
                }
                _ => {}
            }
        }
        if t == "∀" || t == "∃" || t == "λ" {
            let mut j = i + 1;
            while j < n {
                if toks[j].kind == TokKind::Ident {
                    out.insert(toks[j].text.to_string());
                    j += 1;
                } else if toks[j].text == "(" || toks[j].text == "{" || toks[j].text == "[" {
                    let (names, k) = collect_group_binders(&toks, j, toks[j].text);
                    out.extend(names);
                    j = k;
                } else {
                    break;
                }
            }
            i = j;
            continue;
        }
        i += 1;
    }
    out
}

/// Extract references from a body: dotted identifiers, `@name` references
/// (including `@A.B` dotted), and bare single identifiers. Comments/strings are
/// excluded by the lexer.
fn extract_references(text: &str) -> Vec<Ref> {
    let toks = Lexer::new(text).collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < toks.len() {
        if toks[i].kind == TokKind::Eof {
            break;
        }
        if toks[i].text == "@" {
            if i + 1 < toks.len() && toks[i + 1].kind == TokKind::Ident {
                let mut parts = vec![toks[i + 1].text.to_string()];
                let mut j = i + 2;
                while j + 1 < toks.len()
                    && toks[j].text == "."
                    && toks[j + 1].kind == TokKind::Ident
                {
                    parts.push(toks[j + 1].text.to_string());
                    j += 2;
                }
                let text = parts.join(".");
                let kind = if parts.len() >= 2 {
                    RefKind::Dotted
                } else {
                    RefKind::AtIdent
                };
                out.push(Ref { kind, text });
                i = j;
                continue;
            }
            i += 1;
            continue;
        }
        if toks[i].kind == TokKind::Ident {
            let mut parts = vec![toks[i].text.to_string()];
            let mut j = i + 1;
            while j + 1 < toks.len() && toks[j].text == "." && toks[j + 1].kind == TokKind::Ident {
                parts.push(toks[j + 1].text.to_string());
                j += 2;
            }
            if parts.len() >= 2 {
                out.push(Ref {
                    kind: RefKind::Dotted,
                    text: parts.join("."),
                });
            } else {
                out.push(Ref {
                    kind: RefKind::Bare,
                    text: parts[0].clone(),
                });
            }
            i = j;
            continue;
        }
        i += 1;
    }
    out
}

fn last_segment(t: &str) -> &str {
    t.rsplit('.').next().unwrap_or(t)
}

fn atom_prefix(t: &str) -> &str {
    t.rsplit_once('.').map(|(p, _)| p).unwrap_or(t)
}

/// Ordered resolution candidates for a name in a namespace: most-specific first
/// (ns.name, parent-ns.name, ..., name).
fn namespace_chain(ns: &str, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    if ns.is_empty() {
        out.push(name.to_string());
        return out;
    }
    out.push(format!("{}.{}", ns, name));
    let mut cur = ns;
    while let Some((parent, _)) = cur.rsplit_once('.') {
        out.push(format!("{}.{}", parent, name));
        cur = parent;
    }
    out.push(name.to_string());
    out
}

#[derive(Debug, Clone, Default)]
struct NodeEdges {
    /// Deduplicated resolved edges: (target, kind, token, occurrences).
    resolved: Vec<(String, ResolveKind, String, usize)>,
    ambiguous: Vec<AmbiguousRef>,
}

/// Resolves references to declaration FQNs.
pub struct Resolver {
    fq_set: HashSet<String>,
    suffix: HashMap<String, Vec<String>>,
    last_seg: HashMap<String, Vec<String>>,
    namespace_prefixes: HashSet<String>,
    nodes: HashMap<String, NodeEdges>,
    decl_meta: HashMap<String, (u32, DeclKind)>,
    pub stats: ResolutionStats,
}

impl Resolver {
    pub fn build(decls: &[Decl]) -> Self {
        let mut fq_set: HashSet<String> = HashSet::new();
        let mut suffix: HashMap<String, Vec<String>> = HashMap::new();
        let mut last_seg: HashMap<String, Vec<String>> = HashMap::new();
        let mut namespace_prefixes: HashSet<String> = HashSet::new();
        for d in decls {
            fq_set.insert(d.fqn.clone());
            let parts: Vec<&str> = d.fqn.split('.').collect();
            for k in 0..parts.len() {
                let s = parts[k..].join(".");
                suffix.entry(s).or_default().push(d.fqn.clone());
            }
            let last = parts[parts.len() - 1].to_string();
            last_seg.entry(last).or_default().push(d.fqn.clone());
            for k in 1..parts.len() {
                namespace_prefixes.insert(parts[..k].join("."));
            }
        }
        for v in suffix.values_mut() {
            v.sort();
            v.dedup();
        }
        for v in last_seg.values_mut() {
            v.sort();
            v.dedup();
        }

        let mut resolver = Resolver {
            fq_set,
            suffix,
            last_seg,
            namespace_prefixes,
            nodes: HashMap::new(),
            decl_meta: HashMap::new(),
            stats: ResolutionStats::default(),
        };
        resolver.build_edges(decls);
        resolver
    }

    /// Whether the last-segment fallback should be attempted for a dotted atom:
    /// the first segment must not be lowercase (projection/field-like) and the
    /// atom's prefix must be a known namespace prefix.
    fn last_seg_eligible(&self, atom: &str) -> bool {
        let parts: Vec<&str> = atom.split('.').collect();
        if parts.len() < 2 {
            return false;
        }
        if let Some(c) = parts[0].chars().next() {
            if c.is_lowercase() {
                return false;
            }
        }
        let prefix = parts[..parts.len() - 1].join(".");
        self.namespace_prefixes.contains(&prefix)
    }

    /// Whether a last-segment candidate target is compatible with the atom:
    /// the target FQN must live under the atom's prefix namespace.
    fn last_seg_compatible(&self, atom: &str, target: &str) -> bool {
        let prefix = atom_prefix(atom);
        target.starts_with(&format!("{}.", prefix))
    }

    /// Resolve a single reference from namespace `ns` with opened namespaces.
    fn resolve_ref(&self, r: &Ref, ns: &str, opens: &[String]) -> (ResolveKind, Option<String>) {
        match r.kind {
            RefKind::Bare => {
                for cand in namespace_chain(ns, &r.text) {
                    if self.fq_set.contains(&cand) {
                        return (ResolveKind::Bare, Some(cand));
                    }
                }
                for o in opens {
                    let cand = format!("{}.{}", o, r.text);
                    if self.fq_set.contains(&cand) {
                        return (ResolveKind::Bare, Some(cand));
                    }
                }
                (ResolveKind::External, None)
            }
            RefKind::AtIdent => {
                for cand in namespace_chain(ns, &r.text) {
                    if self.fq_set.contains(&cand) {
                        return (ResolveKind::AtRef, Some(cand));
                    }
                }
                if let Some(c) = self.last_seg.get(last_segment(&r.text)) {
                    if c.len() == 1 {
                        return (ResolveKind::AtRef, Some(c[0].clone()));
                    }
                    if c.len() > 1 {
                        return (ResolveKind::Ambiguous, None);
                    }
                }
                (ResolveKind::External, None)
            }
            RefKind::Dotted => {
                for cand in namespace_chain(ns, &r.text) {
                    if self.fq_set.contains(&cand) {
                        return (ResolveKind::Exact, Some(cand));
                    }
                }
                if let Some(c) = self.suffix.get(&r.text) {
                    if c.len() == 1 {
                        return (ResolveKind::Suffix, Some(c[0].clone()));
                    }
                    if c.len() > 1 {
                        return (ResolveKind::Ambiguous, None);
                    }
                }
                if self.last_seg_eligible(&r.text) {
                    if let Some(c) = self.last_seg.get(last_segment(&r.text)) {
                        let compat: Vec<&String> = c
                            .iter()
                            .filter(|t| self.last_seg_compatible(&r.text, t))
                            .collect();
                        if compat.len() == 1 {
                            return (ResolveKind::LastSeg, Some(compat[0].clone()));
                        }
                        if compat.len() > 1 {
                            return (ResolveKind::Ambiguous, None);
                        }
                    }
                }
                (ResolveKind::External, None)
            }
        }
    }

    fn candidates(&self, r: &Ref) -> Vec<String> {
        match r.kind {
            RefKind::Dotted => {
                if let Some(c) = self.suffix.get(&r.text) {
                    return c.clone();
                }
                if self.last_seg_eligible(&r.text) {
                    if let Some(c) = self.last_seg.get(last_segment(&r.text)) {
                        return c
                            .iter()
                            .filter(|t| self.last_seg_compatible(&r.text, t))
                            .cloned()
                            .collect();
                    }
                }
                Vec::new()
            }
            RefKind::AtIdent => self
                .last_seg
                .get(last_segment(&r.text))
                .cloned()
                .unwrap_or_default(),
            RefKind::Bare => Vec::new(),
        }
    }

    fn build_edges(&mut self, decls: &[Decl]) {
        for d in decls {
            let refs = extract_references(&d.body);
            let bound = collect_bound_names(&d.body);
            let mut seen: HashSet<String> = HashSet::new();
            let mut resolved_raw: Vec<(String, ResolveKind, String)> = Vec::new();
            let mut ambiguous_raw: Vec<AmbiguousRef> = Vec::new();
            for r in refs {
                // The declaration's own name (short or fully-qualified) in its
                // header is not a reference (removes self-edges).
                if r.text == d.short_name || r.text == d.fqn {
                    continue;
                }
                // Bare identifiers that are keywords/tactics or local binders
                // are not dependency references.
                if r.kind == RefKind::Bare
                    && (BARE_STOP_WORDS.contains(&r.text.as_str()) || bound.contains(&r.text))
                {
                    continue;
                }
                let key = format!("{:?}:{}", r.kind, r.text);
                let first = seen.insert(key.clone());
                match self.resolve_ref(&r, &d.namespace, &d.opened) {
                    (ResolveKind::Ambiguous, None) => {
                        if first {
                            self.stats.ambiguous += 1;
                        }
                        self.stats.ambiguous_raw += 1;
                        let cands: Vec<String> = self
                            .candidates(&r)
                            .into_iter()
                            .filter(|c| c != &d.fqn)
                            .collect();
                        ambiguous_raw.push(AmbiguousRef {
                            token: r.text.clone(),
                            candidates: cands,
                            occurrences: 1,
                        });
                    }
                    (kind, Some(target)) => {
                        // A reference that resolves to the declaration itself is
                        // a self-loop (e.g. the bare last segment of a dotted
                        // short name); it contributes no dependency.
                        if target == d.fqn {
                            continue;
                        }
                        if first {
                            match kind {
                                ResolveKind::Exact => self.stats.exact += 1,
                                ResolveKind::Suffix => self.stats.suffix += 1,
                                ResolveKind::LastSeg => self.stats.last_seg += 1,
                                ResolveKind::Bare => self.stats.bare += 1,
                                ResolveKind::AtRef => self.stats.at_ref += 1,
                                _ => {}
                            }
                        }
                        resolved_raw.push((target, kind, r.text.clone()));
                    }
                    (ResolveKind::External, None) if r.kind != RefKind::Bare && first => {
                        // Unresolved bare identifiers are non-references (locals,
                        // keywords, binders); only unresolved dotted/@ references
                        // count as external dependencies.
                        self.stats.external += 1;
                    }
                    (ResolveKind::External, None) => {}
                    _ => {}
                }
            }

            // Deduplicate resolved edges by (target, kind, token), counting
            // occurrences; deterministic sort order.
            resolved_raw.sort();
            let mut resolved: Vec<(String, ResolveKind, String, usize)> = Vec::new();
            for (t, k, tok) in resolved_raw {
                if let Some(last) = resolved.last_mut() {
                    if last.0 == t && last.1 == k && last.2 == tok {
                        last.3 += 1;
                        continue;
                    }
                }
                resolved.push((t, k, tok, 1));
            }

            // Deduplicate ambiguous references by token.
            ambiguous_raw.sort_by(|a, b| a.token.cmp(&b.token));
            let mut ambiguous: Vec<AmbiguousRef> = Vec::new();
            for a in ambiguous_raw {
                if let Some(last) = ambiguous.last_mut() {
                    if last.token == a.token {
                        last.occurrences += 1;
                        continue;
                    }
                }
                ambiguous.push(a);
            }

            self.nodes.insert(
                d.fqn.clone(),
                NodeEdges {
                    resolved,
                    ambiguous,
                },
            );
            self.decl_meta.insert(d.fqn.clone(), (d.line, d.kind));
        }
    }

    /// Whether a name is a known declaration FQN.
    pub fn is_known(&self, fqn: &str) -> bool {
        self.fq_set.contains(fqn)
    }

    pub fn edge_count(&self) -> usize {
        self.nodes.len()
    }

    /// Resolved targets (strict) of a declaration.
    pub fn strict_targets(&self, fqn: &str) -> Vec<String> {
        let mut v: Vec<String> = self
            .nodes
            .get(fqn)
            .map(|n| n.resolved.iter().map(|(t, _, _, _)| t.clone()).collect())
            .unwrap_or_default();
        v.sort();
        v.dedup();
        v
    }

    /// Loose targets (strict + all ambiguous candidates) of a declaration.
    pub fn loose_targets(&self, fqn: &str) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        if let Some(n) = self.nodes.get(fqn) {
            for (t, _, _, _) in &n.resolved {
                v.push(t.clone());
            }
            for a in &n.ambiguous {
                v.extend(a.candidates.iter().cloned());
            }
        }
        v.sort();
        v.dedup();
        v
    }

    /// Ambiguous references of a declaration (for the edges export).
    pub fn ambiguous_refs(&self, fqn: &str) -> Vec<AmbiguousRef> {
        self.nodes
            .get(fqn)
            .map(|n| n.ambiguous.clone())
            .unwrap_or_default()
    }

    /// Resolved edges of a declaration (for the edges export).
    pub fn edges_of(&self, fqn: &str) -> Vec<Edge> {
        let (line, kind) = self
            .decl_meta
            .get(fqn)
            .copied()
            .unwrap_or((0, DeclKind::Def));
        self.nodes
            .get(fqn)
            .map(|n| {
                n.resolved
                    .iter()
                    .map(|(t, k, tok, occ)| Edge {
                        from: fqn.to_string(),
                        from_line: line,
                        from_kind: kind,
                        to: t.clone(),
                        kind: *k,
                        token: tok.clone(),
                        occurrences: *occ,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// All resolved edge records, in declaration order.
    pub fn edge_records(&self, decls: &[Decl]) -> Vec<Edge> {
        decls.iter().flat_map(|d| self.edges_of(&d.fqn)).collect()
    }

    /// Strict (resolved edges only) or loose (also follow ambiguous candidates)
    /// closure of the given roots. Returns (reached decls, ambiguous tokens seen).
    pub fn closure(
        &self,
        roots: &[Name],
        use_ambiguous: bool,
    ) -> (HashSet<String>, HashSet<String>) {
        self.closure_filtered(roots, use_ambiguous, true)
    }

    /// Closure with bare edges optionally excluded (the high-confidence
    /// dotted+@ subset).
    pub fn closure_filtered(
        &self,
        roots: &[Name],
        use_ambiguous: bool,
        include_bare: bool,
    ) -> (HashSet<String>, HashSet<String>) {
        let mut seen: HashSet<String> = HashSet::new();
        let mut amb_tokens: HashSet<String> = HashSet::new();
        let mut stack: Vec<String> = roots.to_vec();
        while let Some(x) = stack.pop() {
            if seen.contains(&x) || !self.nodes.contains_key(&x) {
                continue;
            }
            seen.insert(x.clone());
            if let Some(n) = self.nodes.get(&x) {
                for (t, k, _, _) in &n.resolved {
                    if !include_bare && *k == ResolveKind::Bare {
                        continue;
                    }
                    stack.push(t.clone());
                }
                if use_ambiguous {
                    for a in &n.ambiguous {
                        amb_tokens.insert(a.token.clone());
                        for c in &a.candidates {
                            stack.push(c.clone());
                        }
                    }
                } else {
                    for a in &n.ambiguous {
                        amb_tokens.insert(a.token.clone());
                    }
                }
            }
        }
        (seen, amb_tokens)
    }
}

#[derive(Debug, Clone, Default)]
pub struct ClosureStats {
    pub strict_decls: usize,
    pub strict_prop: usize,
    pub loose_decls: usize,
    pub loose_prop: usize,
    /// Strict closure excluding bare-identifier edges (dotted + @ref only),
    /// the high-confidence subset.
    pub strict_core_decls: usize,
    pub strict_core_prop: usize,
    /// Total ambiguous references, deduplicated per declaration (exposed).
    pub ambiguity_total: usize,
    /// Raw ambiguous occurrences (not deduplicated).
    pub ambiguity_raw_total: usize,
    /// Distinct ambiguous tokens reached in the strict closure.
    pub strict_ambiguous_distinct: usize,
}

/// Compute the closure of roots over the given declarations.
pub fn analyze(decls: &[Decl], roots: &[Name]) -> (Resolver, ClosureStats) {
    let resolver = Resolver::build(decls);
    let prop_of: HashMap<&str, bool> = decls
        .iter()
        .map(|d| (d.fqn.as_str(), d.prop_valued))
        .collect();
    let (strict, amb_strict) = resolver.closure(roots, false);
    let (loose, _amb_loose) = resolver.closure(roots, true);
    let (strict_core, _amb_core) = resolver.closure_filtered(roots, false, false);
    let strict_prop = strict
        .iter()
        .filter(|f| prop_of.get(f.as_str()) == Some(&true))
        .count();
    let loose_prop = loose
        .iter()
        .filter(|f| prop_of.get(f.as_str()) == Some(&true))
        .count();
    let strict_core_prop = strict_core
        .iter()
        .filter(|f| prop_of.get(f.as_str()) == Some(&true))
        .count();
    let stats = ClosureStats {
        strict_decls: strict.len(),
        strict_prop,
        loose_decls: loose.len(),
        loose_prop,
        strict_core_decls: strict_core.len(),
        strict_core_prop,
        ambiguity_total: resolver.stats.ambiguous,
        ambiguity_raw_total: resolver.stats.ambiguous_raw,
        strict_ambiguous_distinct: amb_strict.len(),
    };
    (resolver, stats)
}

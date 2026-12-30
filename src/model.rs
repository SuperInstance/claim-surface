//! Core data model for the claim-surface extractor.
//!
//! All types are plain owned structs (std String / Vec) so the library is
//! trivial to serialize by hand without a serde dependency.

/// A qualified or short name (just a String; no wrapper needed).
pub type Name = String;

/// A 1-based, inclusive source span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start_line: u32,
    pub end_line: u32,
    pub start_byte: usize,
    pub end_byte: usize,
}

/// The declaration keywords recognized by the extractor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DeclKind {
    Def,
    Abbrev,
    Structure,
    Inductive,
    Class,
    Theorem,
    Lemma,
    Instance,
    Opaque,
    Axiom,
}

impl DeclKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            DeclKind::Def => "def",
            DeclKind::Abbrev => "abbrev",
            DeclKind::Structure => "structure",
            DeclKind::Inductive => "inductive",
            DeclKind::Class => "class",
            DeclKind::Theorem => "theorem",
            DeclKind::Lemma => "lemma",
            DeclKind::Instance => "instance",
            DeclKind::Opaque => "opaque",
            DeclKind::Axiom => "axiom",
        }
    }

    /// Keyword -> kind (for the declaration-start keyword equivalence).
    pub fn from_keyword(kw: &str) -> Option<DeclKind> {
        Some(match kw {
            "def" => DeclKind::Def,
            "abbrev" => DeclKind::Abbrev,
            "structure" => DeclKind::Structure,
            "inductive" => DeclKind::Inductive,
            "class" => DeclKind::Class,
            "theorem" => DeclKind::Theorem,
            "lemma" => DeclKind::Lemma,
            "instance" => DeclKind::Instance,
            "opaque" => DeclKind::Opaque,
            "axiom" => DeclKind::Axiom,
            _ => return None,
        })
    }

    /// Declaration kinds that can carry a Prop-valued type (counted by
    /// `prop_valued` / `prop_by_kind` when the declaration's header is
    /// Prop-valued). `inductive … : Prop` is a Prop-valued inductive and is
    /// included so this predicate agrees with `Decl::prop_valued` (F6).
    pub fn is_prop_carrier(&self) -> bool {
        matches!(
            self,
            DeclKind::Def
                | DeclKind::Abbrev
                | DeclKind::Structure
                | DeclKind::Class
                | DeclKind::Inductive
        )
    }
}

/// One named declaration record (a def, abbrev, structure, theorem, ...).
#[derive(Debug, Clone)]
pub struct Decl {
    pub line: u32,
    pub kind: DeclKind,
    pub short_name: Name,
    /// The namespace in which the declaration sits (dot-joined), or "" at root.
    pub namespace: Name,
    /// Fully-qualified name: namespace + "." + short_name.
    pub fqn: Name,
    pub prop_valued: bool,
    pub span: Span,
    /// Namespaces opened (via `open …` / `open … in`) at this declaration's
    /// position, used for bare-reference resolution. Approximate.
    pub opened: Vec<String>,
    /// Whether this declaration uses type_of% @... in its statement.
    pub is_type_of_alias: bool,
    /// Raw source text of the declaration (from its line to the next decl).
    pub body: String,
}

/// A headline (or any) theorem with its extracted clause structure.
#[derive(Debug, Clone)]
pub struct Theorem {
    pub fqn: Name,
    pub line: u32,
    /// Number of conjunctions at bracket depth 0 in the statement.
    pub top_level_and: u32,
    /// Number of conjunctions at any depth in the statement.
    pub total_and: u32,
    /// Top-level clauses = top_level_and + 1.
    pub clauses: u32,
    /// Distinct dotted atoms in the statement (sorted).
    pub distinct_atoms: Vec<Name>,
    /// True when the whole statement is a conjunction of type_of% @... terms.
    pub is_type_of_alias: bool,
    /// Raw statement text (cut at the first top-level :=).
    pub statement: String,
}

/// A short-name collision: one short name used by multiple declarations.
#[derive(Debug, Clone)]
pub struct Collision {
    pub short_name: Name,
    pub count: usize,
    pub entries: Vec<CollisionEntry>,
}

#[derive(Debug, Clone)]
pub struct CollisionEntry {
    pub fqn: Name,
    pub line: u32,
    pub kind: DeclKind,
}

/// A triage finding. Evidence only; never a fidelity verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Finding {
    /// ": Prop := True" or a top-level "True AND" (vacuity) -- expected 0 here.
    Vacuous {
        fqn: Name,
        line: u32,
        detail: String,
    },
    /// A theorem whose statement is exactly a type_of% @... alias/redirect.
    Redirect { fqn: Name, line: u32 },
    /// A sorry inside an instance declaration.
    SorryInInstance { fqn: Name, line: u32 },
    /// A short name that also exists in Mathlib / Lean core (different meaning).
    ShadowedByExternal {
        short_name: Name,
        lines: Vec<u32>,
        external: String,
    },
    /// Dotted atoms in the headline closure that the resolver could not resolve.
    UnresolvedAtoms {
        strict_ambiguous: usize,
        external: usize,
    },
}

/// Aggregate counts (the golden acceptance numbers live here).
#[derive(Debug, Clone, Default)]
pub struct Counts {
    pub named_decls: usize,
    pub keyword_counted: usize,
    pub anonymous_instances: usize,
    pub prop_valued: usize,
    pub prop_by_kind: Vec<(DeclKind, usize)>,
    pub single_line_def_prop: usize,
    pub headline_theorems: usize,
    pub top_level_clauses: usize,
    pub total_and: usize,
    pub union_atoms: usize,
    pub summed_atoms: usize,
    pub short_name_dups: usize,
    pub fqn_dups: usize,
    pub sorry_sites: usize,
    pub sorry_in_instance: usize,
    pub new_file_uses: usize,
    pub vacuity: usize,
}

/// A content digest (FNV-1a 64, hex). Not cryptographic.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Digest(pub String);

impl Digest {
    pub fn hex(&self) -> &str {
        &self.0
    }
}

/// The complete extracted claim surface.
#[derive(Debug, Clone)]
pub struct Surface {
    pub decls: Vec<Decl>,
    pub theorems: Vec<Theorem>,
    /// Headline theorems: all `Results.*` theorems when the file has any
    /// (29 on Challenge.lean), otherwise **all** theorems (general fallback so
    /// `analyze_surface` / `review_units` are not empty on ordinary files).
    pub headline: Vec<Theorem>,
    pub collisions: Vec<Collision>,
    pub findings: Vec<Finding>,
    pub counts: Counts,
}

impl Surface {
    /// FQNs of every theorem in the surface (not just the headline subset).
    pub fn theorem_fqns(&self) -> Vec<Name> {
        self.theorems.iter().map(|t| t.fqn.clone()).collect()
    }
}

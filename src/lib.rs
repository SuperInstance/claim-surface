#![forbid(unsafe_code)]
//! claim-surface: a zero-dependency extractor for a Lean challenge file's
//! "claim surface" -- the theorems, their top-level clauses, and the
//! Prop-valued declarations they rest on -- with spans, digests, collision
//! detection, strict/loose closure, review units under a trust set, and a diff
//! between two versions.
//!
//! Explicit non-goal: this crate never decides semantic fidelity or proof
//! truth. Its output is evidence plus review units/triage only.
//!
//! # Example
//!
//!   use claim_surface::{analyze_surface, review_units, ReviewScope};
//!   let src = std::fs::read_to_string("Challenge.lean").unwrap();
//!   let (surface, resolver, closure) = analyze_surface(&src);
//!   assert_eq!(surface.counts.named_decls, 5230);
//!   assert_eq!(surface.counts.prop_valued, 2312);
//!   assert_eq!(closure.strict_prop, 1676);
//!   let units = review_units(&surface, &resolver, ReviewScope::HeadlineClosure);
//!   assert_eq!(units.len(), 1676);

pub mod closure;
pub mod diff;
pub mod digest;
pub mod json;
pub mod lexer;
pub mod model;
pub mod parse;
pub mod report;
pub mod review;
pub mod text;

pub use closure::{analyze, ClosureStats, ResolutionStats, ResolveKind, Resolver};
pub use diff::{diff, ChangedDecl, DiffReport};
pub use digest::{digest_alpha_of, digest_of, fnv1a64};
pub use model::*;
pub use parse::{extract, KNOWN_EXTERNAL_NAMES};
pub use review::{prop_decl_count, review_units, ReviewScope, ReviewUnit};

/// One-shot convenience: extract the surface and compute the closure of the
/// headline theorems. `surface.headline` is the `Results.*` subset when the
/// file has any; otherwise every theorem in the file is used as a root, so
/// ordinary Lean files get a non-empty closure / review surface.
pub fn analyze_surface(src: &str) -> (Surface, Resolver, ClosureStats) {
    let surface = extract(src);
    let roots: Vec<String> = surface.headline.iter().map(|t| t.fqn.clone()).collect();
    let (resolver, closure) = closure::analyze(&surface.decls, &roots);
    (surface, resolver, closure)
}

/// Explicit-root entry point: extract the surface and compute the closure for
/// the given theorem/declaration FQNs (empty `roots` yields an empty closure).
/// Use `surface.theorem_fqns()` for all theorems.
pub fn analyze_surface_with_roots(
    src: &str,
    roots: &[String],
) -> (Surface, Resolver, ClosureStats) {
    let surface = extract(src);
    let (resolver, closure) = closure::analyze(&surface.decls, roots);
    (surface, resolver, closure)
}

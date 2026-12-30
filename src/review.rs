//! Review units: the Prop-valued declarations a human reviewer must look at,
//! scoped by a trust policy. With Mathlib/Lean core trusted, the review surface
//! is the strict closure of the headline theorems (1,674 here — this follows the
//! strict closure, which *includes* the approximate bare-reference edges; the
//! strict-core (dotted + `@` only) subset is 400 Prop); trusting nothing, it is
//! the full Prop inventory (2,309).

use std::collections::HashMap;

use crate::closure::Resolver;
use crate::digest::{digest_alpha_of, digest_of};
use crate::model::{Decl, DeclKind, Digest, Name, Surface};

#[derive(Debug, Clone)]
pub struct ReviewUnit {
    pub fqn: Name,
    pub kind: DeclKind,
    pub line: u32,
    /// Whitespace-normalized digest of the declaration body.
    pub digest: Digest,
    /// Binder-renaming (alpha) digest of the declaration body.
    pub digest_alpha: Digest,
    /// Which headline theorems transitively reference this declaration.
    pub referenced_by: Vec<Name>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewScope {
    /// Trust Mathlib / Lean core: review only the strict closure of headlines.
    HeadlineClosure,
    /// Trust nothing: review every Prop-valued declaration.
    AllProps,
}

pub fn review_units(surface: &Surface, resolver: &Resolver, scope: ReviewScope) -> Vec<ReviewUnit> {
    let roots: Vec<String> = surface.headline.iter().map(|t| t.fqn.clone()).collect();
    let (reachable, _) = resolver.closure(&roots, false);

    // Build referenced_by: for each root, which prop decls are in its closure.
    let mut refs: HashMap<String, Vec<String>> = HashMap::new();
    for root in &roots {
        let (r, _) = resolver.closure(std::slice::from_ref(root), false);
        for f in r {
            refs.entry(f).or_default().push(root.clone());
        }
    }

    let mut units: Vec<ReviewUnit> = Vec::new();
    for d in surface.decls.iter().filter(|d| d.prop_valued) {
        let include = match scope {
            ReviewScope::HeadlineClosure => reachable.contains(&d.fqn),
            ReviewScope::AllProps => true,
        };
        if !include {
            continue;
        }
        let mut rb = refs.get(&d.fqn).cloned().unwrap_or_default();
        rb.sort();
        rb.dedup();
        units.push(ReviewUnit {
            fqn: d.fqn.clone(),
            kind: d.kind,
            line: d.line,
            digest: digest_of(&d.body),
            digest_alpha: digest_alpha_of(&d.body),
            referenced_by: rb,
        });
    }
    units.sort_by(|a, b| a.fqn.cmp(&b.fqn));
    units
}

/// Count of Prop-valued declarations (convenience).
pub fn prop_decl_count(surface: &Surface) -> usize {
    surface
        .decls
        .iter()
        .filter(|d: &&Decl| d.prop_valued)
        .count()
}

//! Diff two claim surfaces by FQN + content digest.

use std::collections::HashMap;

use crate::digest::digest_of;
use crate::model::{Digest, Surface};

#[derive(Debug, Clone)]
pub struct ChangedDecl {
    pub fqn: String,
    pub old_digest: Digest,
    pub new_digest: Digest,
}

#[derive(Debug, Clone, Default)]
pub struct DiffReport {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<ChangedDecl>,
    pub headline_clause_delta: i64,
    pub prop_valued_delta: i64,
    pub changed_count: usize,
}

pub fn diff(a: &Surface, b: &Surface) -> DiffReport {
    let map_a: HashMap<&str, (&str, &str)> = a
        .decls
        .iter()
        .map(|d| (d.fqn.as_str(), (d.body.as_str(), d.kind.as_str())))
        .collect();
    let map_b: HashMap<&str, &str> = b
        .decls
        .iter()
        .map(|d| (d.fqn.as_str(), d.body.as_str()))
        .collect();

    let mut report = DiffReport::default();

    // removed: in a, not b
    for fqn in map_a.keys() {
        if !map_b.contains_key(fqn) {
            report.removed.push(fqn.to_string());
        }
    }
    // added: in b, not a
    for fqn in map_b.keys() {
        if !map_a.contains_key(fqn) {
            report.added.push(fqn.to_string());
        }
    }
    // changed: same fqn, different (whitespace-normalized) digest
    for (fqn, (body_a, _)) in &map_a {
        if let Some(body_b) = map_b.get(fqn) {
            let da = digest_of(body_a);
            let db = digest_of(body_b);
            if da != db {
                report.changed.push(ChangedDecl {
                    fqn: fqn.to_string(),
                    old_digest: da,
                    new_digest: db,
                });
            }
        }
    }
    report.changed_count = report.changed.len();
    report.added.sort();
    report.removed.sort();
    report.changed.sort_by(|x, y| x.fqn.cmp(&y.fqn));

    let clauses_a: usize = a.headline.iter().map(|t| t.clauses as usize).sum();
    let clauses_b: usize = b.headline.iter().map(|t| t.clauses as usize).sum();
    report.headline_clause_delta = clauses_b as i64 - clauses_a as i64;
    let prop_a: usize = a.decls.iter().filter(|d| d.prop_valued).count();
    let prop_b: usize = b.decls.iter().filter(|d| d.prop_valued).count();
    report.prop_valued_delta = prop_b as i64 - prop_a as i64;

    report
}

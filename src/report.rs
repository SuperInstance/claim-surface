//! JSON / JSONL report builders (hand-rolled, no serde).

use crate::closure::{ClosureStats, ResolutionStats};
use crate::digest::{digest_alpha_of, digest_of};
use crate::json::Value;
use crate::model::*;

pub fn decl_to_json(d: &Decl) -> Value {
    Value::obj(vec![
        ("kind".to_string(), Value::str(d.kind.as_str())),
        ("fqn".to_string(), Value::str(&d.fqn)),
        ("short_name".to_string(), Value::str(&d.short_name)),
        ("namespace".to_string(), Value::str(&d.namespace)),
        ("line".to_string(), Value::int(d.line as i64)),
        ("prop_valued".to_string(), Value::bool(d.prop_valued)),
        ("type_of_alias".to_string(), Value::bool(d.is_type_of_alias)),
        ("digest".to_string(), Value::str(digest_of(&d.body).hex())),
        (
            "digest_alpha".to_string(),
            Value::str(digest_alpha_of(&d.body).hex()),
        ),
    ])
}

pub fn theorem_to_json(t: &Theorem) -> Value {
    Value::obj(vec![
        ("fqn".to_string(), Value::str(&t.fqn)),
        ("line".to_string(), Value::int(t.line as i64)),
        (
            "top_level_and".to_string(),
            Value::int(t.top_level_and as i64),
        ),
        ("total_and".to_string(), Value::int(t.total_and as i64)),
        ("clauses".to_string(), Value::int(t.clauses as i64)),
        (
            "distinct_atom_count".to_string(),
            Value::int(t.distinct_atoms.len() as i64),
        ),
        (
            "distinct_atoms".to_string(),
            Value::arr(t.distinct_atoms.iter().map(|a| Value::str(a)).collect()),
        ),
        ("type_of_alias".to_string(), Value::bool(t.is_type_of_alias)),
        (
            "digest".to_string(),
            Value::str(digest_of(&t.statement).hex()),
        ),
    ])
}

pub fn collision_to_json(c: &Collision) -> Value {
    Value::obj(vec![
        ("short_name".to_string(), Value::str(&c.short_name)),
        ("count".to_string(), Value::int(c.count as i64)),
        (
            "entries".to_string(),
            Value::arr(
                c.entries
                    .iter()
                    .map(|e| {
                        Value::obj(vec![
                            ("fqn".to_string(), Value::str(&e.fqn)),
                            ("line".to_string(), Value::int(e.line as i64)),
                            ("kind".to_string(), Value::str(e.kind.as_str())),
                        ])
                    })
                    .collect(),
            ),
        ),
    ])
}

pub fn review_unit_to_json(u: &crate::review::ReviewUnit) -> Value {
    Value::obj(vec![
        ("fqn".to_string(), Value::str(&u.fqn)),
        ("kind".to_string(), Value::str(u.kind.as_str())),
        ("line".to_string(), Value::int(u.line as i64)),
        ("digest".to_string(), Value::str(u.digest.hex())),
        ("digest_alpha".to_string(), Value::str(u.digest_alpha.hex())),
        (
            "referenced_by".to_string(),
            Value::arr(u.referenced_by.iter().map(|r| Value::str(r)).collect()),
        ),
    ])
}

pub fn finding_to_json(f: &Finding) -> Value {
    match f {
        Finding::Vacuous { fqn, line, detail } => Value::obj(vec![
            ("kind".to_string(), Value::str("Vacuous")),
            ("fqn".to_string(), Value::str(fqn)),
            ("line".to_string(), Value::int(*line as i64)),
            ("detail".to_string(), Value::str(detail)),
        ]),
        Finding::Redirect { fqn, line } => Value::obj(vec![
            ("kind".to_string(), Value::str("Redirect")),
            ("fqn".to_string(), Value::str(fqn)),
            ("line".to_string(), Value::int(*line as i64)),
        ]),
        Finding::SorryInInstance { fqn, line } => Value::obj(vec![
            ("kind".to_string(), Value::str("SorryInInstance")),
            ("fqn".to_string(), Value::str(fqn)),
            ("line".to_string(), Value::int(*line as i64)),
        ]),
        Finding::ShadowedByExternal {
            short_name,
            lines,
            external,
        } => Value::obj(vec![
            ("kind".to_string(), Value::str("ShadowedByExternal")),
            ("short_name".to_string(), Value::str(short_name)),
            (
                "lines".to_string(),
                Value::arr(lines.iter().map(|l| Value::int(*l as i64)).collect()),
            ),
            ("external".to_string(), Value::str(external)),
        ]),
        Finding::UnresolvedAtoms {
            strict_ambiguous,
            external,
        } => Value::obj(vec![
            ("kind".to_string(), Value::str("UnresolvedAtoms")),
            (
                "strict_ambiguous".to_string(),
                Value::int(*strict_ambiguous as i64),
            ),
            ("external".to_string(), Value::int(*external as i64)),
        ]),
    }
}

pub fn counts_to_json(c: &Counts) -> Value {
    Value::obj(vec![
        ("named_decls".to_string(), Value::int(c.named_decls as i64)),
        (
            "keyword_counted".to_string(),
            Value::int(c.keyword_counted as i64),
        ),
        (
            "anonymous_instances".to_string(),
            Value::int(c.anonymous_instances as i64),
        ),
        ("prop_valued".to_string(), Value::int(c.prop_valued as i64)),
        (
            "prop_by_kind".to_string(),
            Value::obj(
                c.prop_by_kind
                    .iter()
                    .map(|(k, v)| (k.as_str().to_string(), Value::int(*v as i64)))
                    .collect(),
            ),
        ),
        (
            "single_line_def_prop".to_string(),
            Value::int(c.single_line_def_prop as i64),
        ),
        (
            "headline_theorems".to_string(),
            Value::int(c.headline_theorems as i64),
        ),
        (
            "top_level_clauses".to_string(),
            Value::int(c.top_level_clauses as i64),
        ),
        ("total_and".to_string(), Value::int(c.total_and as i64)),
        ("union_atoms".to_string(), Value::int(c.union_atoms as i64)),
        (
            "summed_atoms".to_string(),
            Value::int(c.summed_atoms as i64),
        ),
        (
            "short_name_dups".to_string(),
            Value::int(c.short_name_dups as i64),
        ),
        ("fqn_dups".to_string(), Value::int(c.fqn_dups as i64)),
        ("sorry_sites".to_string(), Value::int(c.sorry_sites as i64)),
        (
            "sorry_in_instance".to_string(),
            Value::int(c.sorry_in_instance as i64),
        ),
        (
            "new_file_uses".to_string(),
            Value::int(c.new_file_uses as i64),
        ),
        ("vacuity".to_string(), Value::int(c.vacuity as i64)),
    ])
}

pub fn closure_to_json(c: &ClosureStats) -> Value {
    Value::obj(vec![
        (
            "strict_decls".to_string(),
            Value::int(c.strict_decls as i64),
        ),
        ("strict_prop".to_string(), Value::int(c.strict_prop as i64)),
        ("loose_decls".to_string(), Value::int(c.loose_decls as i64)),
        ("loose_prop".to_string(), Value::int(c.loose_prop as i64)),
        (
            "strict_core_decls".to_string(),
            Value::int(c.strict_core_decls as i64),
        ),
        (
            "strict_core_prop".to_string(),
            Value::int(c.strict_core_prop as i64),
        ),
        (
            "ambiguity_total".to_string(),
            Value::int(c.ambiguity_total as i64),
        ),
        (
            "ambiguity_raw_total".to_string(),
            Value::int(c.ambiguity_raw_total as i64),
        ),
        (
            "strict_ambiguous_distinct".to_string(),
            Value::int(c.strict_ambiguous_distinct as i64),
        ),
    ])
}

pub fn resolution_to_json(s: &ResolutionStats) -> Value {
    Value::obj(vec![
        ("exact".to_string(), Value::int(s.exact as i64)),
        ("suffix".to_string(), Value::int(s.suffix as i64)),
        ("last_seg".to_string(), Value::int(s.last_seg as i64)),
        ("bare".to_string(), Value::int(s.bare as i64)),
        ("at_ref".to_string(), Value::int(s.at_ref as i64)),
        ("ambiguous".to_string(), Value::int(s.ambiguous as i64)),
        (
            "ambiguous_raw".to_string(),
            Value::int(s.ambiguous_raw as i64),
        ),
        ("external".to_string(), Value::int(s.external as i64)),
    ])
}

/// The full summary JSON for a surface + its analysis.
pub fn summary_json(
    surface: &Surface,
    resolver: &crate::closure::Resolver,
    closure: &ClosureStats,
) -> Value {
    Value::obj(vec![
        ("counts".to_string(), counts_to_json(&surface.counts)),
        ("closure".to_string(), closure_to_json(closure)),
        (
            "resolution_stats".to_string(),
            resolution_to_json(&resolver.stats),
        ),
        (
            "findings".to_string(),
            Value::arr(surface.findings.iter().map(finding_to_json).collect()),
        ),
        (
            "headline_theorems".to_string(),
            Value::arr(surface.headline.iter().map(theorem_to_json).collect()),
        ),
        (
            "type_of_aliases".to_string(),
            Value::arr(
                surface
                    .headline
                    .iter()
                    .filter(|t| t.is_type_of_alias)
                    .map(|t| Value::str(&t.fqn))
                    .collect(),
            ),
        ),
        (
            "collisions".to_string(),
            Value::arr(surface.collisions.iter().map(collision_to_json).collect()),
        ),
    ])
}

pub fn to_jsonl(values: &[Value]) -> String {
    let mut out = String::new();
    for v in values {
        out.push_str(&crate::json::to_string(v));
        out.push('\n');
    }
    out
}

pub fn decls_jsonl(surface: &Surface) -> String {
    to_jsonl(&surface.decls.iter().map(decl_to_json).collect::<Vec<_>>())
}

pub fn theorems_jsonl(surface: &Surface) -> String {
    to_jsonl(
        &surface
            .headline
            .iter()
            .map(theorem_to_json)
            .collect::<Vec<_>>(),
    )
}

pub fn collisions_jsonl(surface: &Surface) -> String {
    to_jsonl(
        &surface
            .collisions
            .iter()
            .map(collision_to_json)
            .collect::<Vec<_>>(),
    )
}

pub fn review_units_jsonl(units: &[crate::review::ReviewUnit]) -> String {
    to_jsonl(&units.iter().map(review_unit_to_json).collect::<Vec<_>>())
}

/// Native deterministic edge export (schema `claim-surface/edges/v1`): one row
/// per declaration in declaration order, with resolved edges
/// (source/target/decl/line), strict and loose target lists, ambiguous
/// references with candidates, and per-declaration resolution counts.
pub fn edges_jsonl(surface: &Surface, resolver: &crate::closure::Resolver) -> String {
    let mut rows: Vec<Value> = Vec::new();
    for d in &surface.decls {
        let strict = resolver.strict_targets(&d.fqn);
        let loose = resolver.loose_targets(&d.fqn);
        let amb = resolver.ambiguous_refs(&d.fqn);
        let edges = resolver.edges_of(&d.fqn);
        let (mut exact, mut suffix, mut last_seg, mut bare, mut at_ref) =
            (0usize, 0usize, 0usize, 0usize, 0usize);
        for e in &edges {
            match e.kind {
                crate::closure::ResolveKind::Exact => exact += 1,
                crate::closure::ResolveKind::Suffix => suffix += 1,
                crate::closure::ResolveKind::LastSeg => last_seg += 1,
                crate::closure::ResolveKind::Bare => bare += 1,
                crate::closure::ResolveKind::AtRef => at_ref += 1,
                _ => {}
            }
        }
        rows.push(Value::obj(vec![
            ("schema".to_string(), Value::str("claim-surface/edges/v1")),
            ("from".to_string(), Value::str(&d.fqn)),
            ("line".to_string(), Value::int(d.line as i64)),
            ("kind".to_string(), Value::str(d.kind.as_str())),
            (
                "strict".to_string(),
                Value::arr(strict.iter().map(|s| Value::str(s)).collect()),
            ),
            (
                "loose".to_string(),
                Value::arr(loose.iter().map(|s| Value::str(s)).collect()),
            ),
            (
                "ambiguous".to_string(),
                Value::arr(
                    amb.iter()
                        .map(|a| {
                            Value::obj(vec![
                                ("token".to_string(), Value::str(&a.token)),
                                (
                                    "candidates".to_string(),
                                    Value::arr(
                                        a.candidates.iter().map(|c| Value::str(c)).collect(),
                                    ),
                                ),
                                ("occurrences".to_string(), Value::int(a.occurrences as i64)),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "edges".to_string(),
                Value::arr(
                    edges
                        .iter()
                        .map(|e| {
                            Value::obj(vec![
                                ("to".to_string(), Value::str(&e.to)),
                                ("kind".to_string(), Value::str(e.kind.as_str())),
                                ("token".to_string(), Value::str(&e.token)),
                                ("occurrences".to_string(), Value::int(e.occurrences as i64)),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "resolution".to_string(),
                Value::obj(vec![
                    ("exact".to_string(), Value::int(exact as i64)),
                    ("suffix".to_string(), Value::int(suffix as i64)),
                    ("last_seg".to_string(), Value::int(last_seg as i64)),
                    ("bare".to_string(), Value::int(bare as i64)),
                    ("at_ref".to_string(), Value::int(at_ref as i64)),
                    ("ambiguous".to_string(), Value::int(amb.len() as i64)),
                ]),
            ),
        ]));
    }
    to_jsonl(&rows)
}

//! Golden acceptance numbers on fixtures/Challenge.lean (sha256 7192667d...).
//! Re-baselined after the four expertise-first reviews (see FIX-NOTES.md for
//! the OLD -> NEW table).

use std::path::PathBuf;

use claim_surface::model::{DeclKind, Finding};
use claim_surface::{analyze_surface, review_units, ReviewScope};

fn challenge_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/Challenge.lean")
}

fn load() -> String {
    std::fs::read_to_string(challenge_path()).expect("fixtures/Challenge.lean must be present")
}

#[test]
fn golden_declaration_counts() {
    let (surface, _r, _c) = analyze_surface(&load());
    let c = &surface.counts;
    assert_eq!(c.named_decls, 5230);
    assert_eq!(c.keyword_counted, 5230);
    assert_eq!(c.anonymous_instances, 0);
    assert_eq!(c.named_decls + c.anonymous_instances, c.keyword_counted);
}

#[test]
fn golden_prop_valued() {
    // F4 outside-builder fix: arrow-codomain predicates are now counted.
    // Old -> new on fixtures/Challenge.lean: prop_valued 2309 -> 2312
    // (+1 def, +2 abbrev), specifically:
    //   4904 abbrev ...ClassSubquotientOfProduct : Cl x → List (Cl x) → Prop
    //   21345 abbrev ...IsFrobeniusOverRat : Pl ℚ → s.G → Prop
    //   33578 def ...IsComplete (A : Isob k) : (ℂ → ℂ) → Prop
    // All three are genuine predicate-valued declarations; no other golden
    // metric changed (decl counts, clauses, atoms, collisions, findings).
    let (surface, _r, _c) = analyze_surface(&load());
    assert_eq!(surface.counts.prop_valued, 2312);
    let by_kind: std::collections::HashMap<&str, usize> = surface
        .counts
        .prop_by_kind
        .iter()
        .map(|(k, v)| (k.as_str(), *v))
        .collect();
    assert_eq!(by_kind.get("def"), Some(&1815));
    assert_eq!(by_kind.get("abbrev"), Some(&15));
    assert_eq!(by_kind.get("structure"), Some(&464));
    assert_eq!(by_kind.get("class"), Some(&18));
    // Diagnostic: single-line "def ... : Prop". The golden says "approx 1,755";
    // distinct counting rules give 1751 (grep, this crate), 1755 (pro's
    // newline-spanning regex), 1762 (M4 multiline parse). Assert the range.
    let sp = surface.counts.single_line_def_prop;
    assert!((1750..=1765).contains(&sp), "single_line_def_prop = {}", sp);
}

#[test]
fn golden_headline_theorems() {
    let (surface, _r, _c) = analyze_surface(&load());
    let c = &surface.counts;
    assert_eq!(c.headline_theorems, 29);
    assert_eq!(surface.headline.len(), 29);
    assert_eq!(c.top_level_clauses, 156);
    assert_eq!(c.total_and, 232);
    assert_eq!(c.union_atoms, 278);
    assert_eq!(c.summed_atoms, 298);
    let min = surface.headline.iter().map(|t| t.clauses).min().unwrap();
    let max = surface.headline.iter().map(|t| t.clauses).max().unwrap();
    assert_eq!(min, 1);
    assert_eq!(max, 20);
}

#[test]
fn golden_type_of_aliases() {
    let (surface, _r, _c) = analyze_surface(&load());
    let aliases: Vec<&str> = surface
        .headline
        .iter()
        .filter(|t| t.is_type_of_alias)
        .map(|t| t.fqn.as_str())
        .collect();
    assert_eq!(aliases.len(), 5);
    for expected in [
        "Results.ramanujan",
        "Results.riemannForMotives",
        "Results.automorphyOfMotives",
        "Results.grandRiemann",
        "Results.eigenvalueOneQuarter",
    ] {
        assert!(aliases.contains(&expected), "missing alias {}", expected);
    }
}

#[test]
fn golden_collisions() {
    let (surface, _r, _c) = analyze_surface(&load());
    assert_eq!(surface.counts.short_name_dups, 654);
    assert_eq!(surface.counts.fqn_dups, 0);

    let lines_for = |name: &str| -> Vec<u32> {
        surface
            .collisions
            .iter()
            .find(|c| c.short_name == name)
            .map(|c| c.entries.iter().map(|e| e.line).collect())
            .unwrap_or_default()
    };
    assert_eq!(
        lines_for("GrandRiemann"),
        vec![22006, 23636, 32217, 32941, 32998]
    );
    assert_eq!(lines_for("Words"), vec![22785, 32011, 35192]);
    assert_eq!(lines_for("Ramanujan"), vec![19852, 23632]);
    let rh: Vec<u32> = surface
        .decls
        .iter()
        .filter(|d| d.short_name == "RiemannHypothesis")
        .map(|d| d.line)
        .collect();
    assert_eq!(rh, vec![23778]);
}

#[test]
fn golden_findings_and_hazards() {
    let (surface, _r, _c) = analyze_surface(&load());
    assert_eq!(surface.counts.sorry_sites, 516);
    assert_eq!(surface.counts.sorry_in_instance, 3);
    assert_eq!(surface.counts.new_file_uses, 643);
    assert_eq!(surface.counts.vacuity, 0);

    let redirects = surface
        .findings
        .iter()
        .filter(|f| matches!(f, Finding::Redirect { .. }))
        .count();
    assert_eq!(redirects, 5);
    let vacuous = surface
        .findings
        .iter()
        .filter(|f| matches!(f, Finding::Vacuous { .. }))
        .count();
    assert_eq!(vacuous, 0);
    let shadowed = surface
        .findings
        .iter()
        .filter(|f| matches!(f, Finding::ShadowedByExternal { .. }))
        .count();
    assert_eq!(shadowed, 1);
}

#[test]
fn golden_closure_and_resolution() {
    let (_surface, resolver, closure) = analyze_surface(&load());
    assert_eq!(closure.strict_decls, 3200);
    // F4 old -> new: strict_prop 1674 -> 1676 (two of the three new arrow
    // predicates are reachable from the headline closure).
    assert_eq!(closure.strict_prop, 1676);
    assert_eq!(closure.loose_decls, 3217);
    // F4 old -> new: loose_prop 1686 -> 1688.
    assert_eq!(closure.loose_prop, 1688);
    assert_eq!(closure.strict_core_decls, 581);
    assert_eq!(closure.strict_core_prop, 400);
    assert_eq!(closure.ambiguity_total, 3);
    assert_eq!(closure.ambiguity_raw_total, 3);
    assert_eq!(closure.strict_ambiguous_distinct, 1);

    let s = &resolver.stats;
    assert_eq!(s.exact, 2593);
    assert_eq!(s.suffix, 200);
    assert_eq!(s.last_seg, 1);
    assert_eq!(s.bare, 10717);
    assert_eq!(s.at_ref, 11);
    assert_eq!(s.ambiguous, 3);
    assert_eq!(s.ambiguous_raw, 3);
    assert_eq!(s.external, 12536);
}

#[test]
fn golden_review_units() {
    let (surface, resolver, _closure) = analyze_surface(&load());
    let trusted = review_units(&surface, &resolver, ReviewScope::HeadlineClosure);
    let all = review_units(&surface, &resolver, ReviewScope::AllProps);
    // F4 old -> new: trusted 1674 -> 1676; all 2309 -> 2312.
    assert_eq!(trusted.len(), 1676);
    assert_eq!(all.len(), 2312);
}

#[test]
fn golden_no_fqn_duplicates_and_kinds() {
    let (surface, _r, _c) = analyze_surface(&load());
    let def_kind = surface
        .decls
        .iter()
        .filter(|d| d.kind == DeclKind::Def)
        .count();
    let theorem_kind = surface
        .decls
        .iter()
        .filter(|d| d.kind == DeclKind::Theorem)
        .count();
    assert_eq!(def_kind, 3367);
    assert_eq!(theorem_kind, 438);
}

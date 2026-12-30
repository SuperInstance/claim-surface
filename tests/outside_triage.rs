//! Regression tests for outside-builder findings F3, F4, F6.

use claim_surface::model::DeclKind;
use claim_surface::{analyze_surface, analyze_surface_with_roots, review_units, ReviewScope};

fn prop_map(src: &str) -> std::collections::HashMap<String, (DeclKind, bool)> {
    let (surface, _r, _c) = analyze_surface(src);
    surface
        .decls
        .into_iter()
        .map(|d| (d.fqn, (d.kind, d.prop_valued)))
        .collect()
}

// ---------------------------------------------------------------------------
// F3: analyze_surface / review_units work on ordinary (non-Results.*) files
// ---------------------------------------------------------------------------

#[test]
fn f3_ordinary_file_uses_all_theorems_as_headline_roots() {
    let src = r#"namespace Demo
def fnProp : Nat -> Prop := fun n => n = 0
def fnPropU (n : Nat) : Prop := n = 0
theorem demo_main : fnProp 0 ∧ fnPropU 0 := by
  constructor
  · sorry
  · simp
end Demo
"#;
    let (surface, resolver, closure) = analyze_surface(src);
    assert_eq!(surface.theorems.len(), 1);
    assert_eq!(
        surface.headline.len(),
        1,
        "fallback headline should list all theorems"
    );
    assert_eq!(surface.counts.headline_theorems, 1);
    assert_eq!(surface.counts.top_level_clauses, 2);
    assert_eq!(surface.theorems[0].clauses, 2);
    assert_eq!(surface.theorem_fqns(), vec!["Demo.demo_main".to_string()]);

    assert!(closure.strict_decls >= 1, "closure must not be empty");
    assert!(closure.strict_prop >= 1, "Prop closure must not be empty");

    let units = review_units(&surface, &resolver, ReviewScope::HeadlineClosure);
    assert!(!units.is_empty(), "HeadlineClosure units must not be empty");
    assert!(units
        .iter()
        .any(|u| u.fqn == "Demo.fnProp" || u.fqn == "Demo.fnPropU"));

    // Explicit-root entry point.
    let (_, _, c_same) = analyze_surface_with_roots(src, &["Demo.demo_main".to_string()]);
    assert_eq!(c_same.strict_decls, closure.strict_decls);
    let (_, _, c_empty) = analyze_surface_with_roots(src, &[]);
    assert_eq!(c_empty.strict_decls, 0);
}

#[test]
fn f3_results_namespace_still_selects_only_results_headlines() {
    let src = r#"namespace Results
theorem t : Prop := True
end Results
theorem other : True := trivial
"#;
    let (surface, _r, _c) = analyze_surface(src);
    assert_eq!(surface.theorems.len(), 2);
    assert_eq!(surface.headline.len(), 1);
    assert_eq!(surface.headline[0].fqn, "Results.t");
    assert_eq!(surface.counts.headline_theorems, 1);
}

// ---------------------------------------------------------------------------
// F4: arrow-codomain Prop-valued declarations are detected
// ---------------------------------------------------------------------------

#[test]
fn f4_arrow_codomain_prop_valued() {
    let src = r#"def fnProp : Nat -> Prop := fun n => n = 0
def fnPropU (n : Nat) : Prop := n = 0
def fnPropUni : Nat → Prop := fun n => n = 0
def fnParent : (Nat -> Nat) -> Prop := fun f => True
def notProp : Nat -> Nat := fun n => n
def looser (p : Prop) : Nat := 0
instance cf : CoeFun (Class L) fun _ => ∀ {ι : Type} [Finite ι], L.Sub ι → Prop := sorry
structure S : Type where
  field : Prop
"#;
    let m = prop_map(src);
    assert!(m["fnProp"].1, "Nat -> Prop must be Prop-valued");
    assert!(m["fnPropU"].1, "direct : Prop must remain Prop-valued");
    assert!(m["fnPropUni"].1, "unicode arrow → Prop must be Prop-valued");
    assert!(m["fnParent"].1, "(Nat -> Nat) -> Prop must be Prop-valued");
    assert!(!m["notProp"].1, "Nat -> Nat must not be Prop-valued");
    // Documented loose rule remains: a Prop parameter still counts.
    assert!(m["looser"].1, "loose (p : Prop) : Nat rule preserved");
    // A lambda argument ending in -> Prop is not a declaration codomain.
    assert!(
        !m["cf"].1,
        "CoeFun ... (fun _ => ... → Prop) must not count"
    );
    // Existing documented loose rule unchanged: a structure has no := so its
    // masked body (including field : Prop) is still scanned by contains_prop_type.
    assert!(m["S"].1, "existing loose structure field rule preserved");
}

// ---------------------------------------------------------------------------
// F6: inductive Prop carriers agree with is_prop_carrier()
// ---------------------------------------------------------------------------

#[test]
fn f6_inductive_prop_carrier_consistent() {
    assert!(DeclKind::Inductive.is_prop_carrier());
    assert!(DeclKind::Def.is_prop_carrier());
    assert!(DeclKind::Abbrev.is_prop_carrier());
    assert!(DeclKind::Structure.is_prop_carrier());
    assert!(DeclKind::Class.is_prop_carrier());

    let src = "inductive IP : Prop where | mk : IP
inductive IN : Type where | mk : IN
";
    let m = prop_map(src);
    assert!(m["IP"].1, "inductive : Prop is prop_valued");
    assert_eq!(m["IP"].0, DeclKind::Inductive);
    assert!(m["IP"].0.is_prop_carrier());
    assert_eq!(m["IP"].1, m["IP"].0.is_prop_carrier());
    assert!(!m["IN"].1);
}

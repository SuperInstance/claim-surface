//! Regression tests for every confirmed defect from the four expertise-first
//! reviews (CS-*, CS-G*, GPU-CS-*). Each test asserts the corrected ("after")
//! behavior; fixtures are inlined so the tests do not depend on reviewer
//! scratch paths.

use claim_surface::closure::ResolveKind;
use claim_surface::{
    analyze_surface, diff, digest_alpha_of, digest_of, extract, review_units, ReviewScope,
};

fn names(surface: &claim_surface::Surface) -> Vec<&str> {
    surface.decls.iter().map(|d| d.fqn.as_str()).collect()
}

// ---- A. Lexer / parser / extraction ----

#[test]
fn cs1_line_comment_slash_does_not_mask() {
    let src =
        "-- note about /- block comments\ndef good : Prop := True\ntheorem t : Prop := good\n";
    let (s, _r, _c) = analyze_surface(src);
    assert_eq!(s.counts.named_decls, 2);
    assert_eq!(names(&s), vec!["good", "t"]);
}

#[test]
fn cs1_string_slash_does_not_mask() {
    let src = "def s : String := \"/-\"\ndef good : Prop := True\ntheorem t : Prop := good\n";
    let (s, _r, _c) = analyze_surface(src);
    assert_eq!(s.counts.named_decls, 3);
}

#[test]
fn cs1_raw_string_slash_does_not_mask() {
    let src = "def s : String := r#\"not a comment: /- sorry\"#\ndef good : Prop := True\ntheorem t : Prop := good\n";
    let (s, _r, _c) = analyze_surface(src);
    assert_eq!(s.counts.named_decls, 3);
}

#[test]
fn cs2_utf8_escape_and_trailing_backslash_no_panic() {
    let _ = analyze_surface("def s : String := \"\\é\"\n");
    let _ = analyze_surface("def s : String := \"abc\\");
}

#[test]
fn cs3_char_quote_does_not_swallow_code() {
    let src = "def c : Char := '\"'\ntheorem t : False := sorry\ndef use : String := new_file\n";
    let (s, _r, _c) = analyze_surface(src);
    assert_eq!(s.counts.named_decls, 3);
    assert_eq!(s.counts.sorry_sites, 1);
    assert_eq!(s.counts.new_file_uses, 1);
}

#[test]
fn cs14_zero_hash_raw_string_does_not_swallow_code() {
    // CS-14: r"..." (zero hashes) must lex as one Str token; /- and sorry
    // inside it are content, and following declarations still lex as code.
    let src = "def s : String := r\"/- sorry\"\ndef y := 1\ntheorem t : Prop := s = s := sorry\n";
    let (s, _r, _c) = analyze_surface(src);
    assert_eq!(names(&s), vec!["s", "y", "t"]);
    assert_eq!(s.counts.named_decls, 3);
    assert_eq!(s.counts.sorry_sites, 1); // only the real sorry on the last line
}

#[test]
fn cs4_raw_string_embedded_quote_no_false_sorry() {
    let src = "def s : String := r#\"a \" quote then sorry\"#\n";
    let (s, _r, _c) = analyze_surface(src);
    assert_eq!(s.counts.sorry_sites, 0);
}

#[test]
fn cs5_crlf_fqns_and_diff() {
    let lf = "namespace A\ndef a : Prop := True\nend\ndef top : Prop := True\n";
    let crlf = "namespace A\r\ndef a : Prop := True\r\nend\r\ndef top : Prop := True\r\n";
    let (s, _r, _c) = analyze_surface(crlf);
    assert_eq!(names(&s), vec!["A.a", "top"]);
    // digests identical, diff empty
    let sa = extract(lf);
    let sb = extract(crlf);
    let d = diff(&sa, &sb);
    assert_eq!(d.added.len(), 0);
    assert_eq!(d.removed.len(), 0);
    assert_eq!(d.changed.len(), 0);
}

#[test]
fn cs6_attributes_modifiers_priority_instances() {
    let src = "@[simp] theorem attr_thm : Prop := True\n@[simp]\ntheorem attr_thm_next : Prop := True\nunsafe def uns : Nat := 0\nscoped instance sc : C := sorry\nlocal instance loc : C := sorry\ninstance (priority := low) prio : C := sorry\nprivate theorem priv : Prop := True\nnoncomputable def nc : Prop := True\npartial def part : Nat := 0\n";
    let (s, _r, _c) = analyze_surface(src);
    assert_eq!(s.counts.named_decls, 9);
    assert_eq!(s.counts.keyword_counted, 9);
    assert_eq!(s.counts.anonymous_instances, 0);
    let got = names(&s);
    for expect in [
        "attr_thm",
        "attr_thm_next",
        "uns",
        "sc",
        "loc",
        "prio",
        "priv",
        "nc",
        "part",
    ] {
        assert!(got.contains(&expect), "missing {} in {:?}", expect, got);
    }
}

#[test]
fn cs6_priority_named_not_anonymous() {
    let src = "instance (priority := low) named : C := sorry\ninstance : C := sorry\n";
    let (s, _r, _c) = analyze_surface(src);
    assert_eq!(s.counts.named_decls, 1);
    assert_eq!(s.counts.keyword_counted, 2);
    assert_eq!(s.counts.anonymous_instances, 1);
    assert_eq!(s.decls[0].short_name, "named");
}

#[test]
fn cs7_trailing_sorry_with_comment_excluded() {
    let src = "instance a : C := sorry -- placeholder\ninstance b : C := have := h; sorry\ninstance c : C := by\n  sorry\n";
    let (s, _r, _c) = analyze_surface(src);
    assert_eq!(s.counts.sorry_sites, 3);
    assert_eq!(s.counts.sorry_in_instance, 2);
}

#[test]
fn cs8_vacuity_ignores_comments_and_strings() {
    let src = "-- example: : Prop := True\n-- another: True ∧ False\ndef note : String := \"True ∧ False and : Prop := True\"\ndef ok : Prop := 1 = 1\n";
    let (s, _r, _c) = analyze_surface(src);
    assert_eq!(s.counts.vacuity, 0);
}

#[test]
fn cs9_prop_comment_false_positive() {
    let src = "def x\n  -- : Prop\n  : Nat := 1\ndef y : Prop := True\n";
    let (s, _r, _c) = analyze_surface(src);
    assert_eq!(s.counts.prop_valued, 1);
    assert!(!s.decls[0].prop_valued);
    assert!(s.decls[1].prop_valued);
}

#[test]
fn cs10_comment_atoms_not_edges() {
    let src = "namespace A\ndef B : Prop := True\nend A\nnamespace Results\ntheorem t\n  -- See A.B for discussion\n  : True := trivial\nend Results\n";
    let (s, _r, _c) = analyze_surface(src);
    // the comment "A.B" must not add an atom to the theorem
    let t = s.headline.iter().find(|t| t.fqn == "Results.t").unwrap();
    assert!(t.distinct_atoms.is_empty(), "{:?}", t.distinct_atoms);
}

#[test]
fn cs11_end_with_comment_pops_namespace() {
    let src = "namespace A\ndef a : Prop := True\nend A -- done\ndef b : Prop := True\n";
    let (s, _r, _c) = analyze_surface(src);
    assert_eq!(names(&s), vec!["A.a", "b"]);
}

#[test]
fn cs12_bom_does_not_drop_first_decl() {
    let src = "\u{FEFF}theorem t : Prop := True\n";
    let (s, _r, _c) = analyze_surface(src);
    assert_eq!(s.counts.named_decls, 1);
    assert_eq!(s.decls[0].short_name, "t");
}

// ---- Closure graph defects ----

#[test]
fn csg1_attribute_decl_recorded() {
    let src = "namespace A\ndef before : Prop := True\n@[simp] def withAttr : Prop := True\ndef after : Prop := True\nend A\n";
    let (s, _r, _c) = analyze_surface(src);
    assert_eq!(names(&s), vec!["A.before", "A.withAttr", "A.after"]);
}

#[test]
fn csg2_body_window_stops_at_command() {
    let a = "namespace F\ndef Bar : Prop := True\ndef Baz : Prop := True\nend F\nnamespace N\ndef A : Prop := True\nattribute [simp] F.Bar\ndef B : Prop := True\nend N\nnamespace Results\ntheorem t : N.A := sorry\nend Results\n";
    let b = a.replace("F.Bar", "F.Baz");
    let (_sa, resolver, closure) = analyze_surface(a);
    let (_sb, _rb, _cb) = analyze_surface(&b);
    // N.A must not depend on F.Bar
    assert!(!resolver
        .strict_targets("N.A")
        .contains(&"F.Bar".to_string()));
    assert_eq!(closure.strict_decls, 2); // {Results.t, N.A}
                                         // changing the attribute line must not change any decl digest
    let da = extract(a);
    let db = extract(&b);
    let d = diff(&da, &db);
    assert_eq!(d.changed.len(), 0);
    assert_eq!(d.added.len(), 0);
    assert_eq!(d.removed.len(), 0);
}

#[test]
fn csg3_comment_string_atoms_no_phantom_edges() {
    let src = "namespace N\ndef target : Prop := True\ndef src : Prop :=\n  -- see N.target in a line comment\n  True\ndef src2 : Prop := \"N.target in a string\"\ndef src3 : Prop := /- N.target in a block comment -/ True\nend N\nnamespace Results\ntheorem t : N.src ∧ N.src2 ∧ N.src3 := sorry\nend Results\n";
    let (_s, resolver, closure) = analyze_surface(src);
    assert_eq!(closure.strict_decls, 4); // t + 3 src decls, NOT N.target
    assert_eq!(closure.strict_prop, 3);
    assert!(!resolver
        .strict_targets("Results.t")
        .contains(&"N.target".to_string()));
}

#[test]
fn csg4_at_ref_and_bare_references_resolve() {
    let src = "namespace Results\ntheorem target : True := sorry\ntheorem alias : type_of% @target := sorry\nend Results\nnamespace N\ndef helper : Prop := True\ntheorem bare : helper := sorry\nend N\n";
    let (_s, resolver, _c) = analyze_surface(src);
    assert_eq!(
        resolver.strict_targets("Results.alias"),
        vec!["Results.target".to_string()]
    );
    assert_eq!(
        resolver.strict_targets("N.bare"),
        vec!["N.helper".to_string()]
    );
}

#[test]
fn csg5_namespace_relative_resolution() {
    let src = "namespace A\ndef foo : Prop := True\nend A\nnamespace B\nnamespace A\ndef foo : Prop := True\nend A\ndef bar : Prop := A.foo\nend B\nnamespace Results\ntheorem t : B.bar := sorry\nend Results\n";
    let (_s, resolver, _c) = analyze_surface(src);
    assert_eq!(
        resolver.strict_targets("B.bar"),
        vec!["B.A.foo".to_string()]
    );
}

#[test]
fn csg6_lowercase_projection_no_lastseg_mislink() {
    let src = "def target : Prop := True\nnamespace M\ndef use (x : Nat) : Prop := x.target\ndef use2 : Prop := target\nend M\nnamespace Results\ntheorem t : M.use 0 := sorry\nend Results\n";
    let (_s, resolver, _c) = analyze_surface(src);
    assert!(!resolver
        .strict_targets("M.use")
        .contains(&"target".to_string()));
}

#[test]
fn csg7_end_comment_keeps_headline() {
    let src = "namespace A\ndef x : Prop := True\nend A -- closes the namespace\ndef y : Prop := True\nnamespace Results\ntheorem t : A.x := sorry\nend Results\n";
    let (s, _r, _c) = analyze_surface(src);
    assert_eq!(s.counts.headline_theorems, 1);
    assert!(s.headline.iter().any(|t| t.fqn == "Results.t"));
}

#[test]
fn csg8_unicode_identifier_atoms_resolve() {
    let src = "namespace N\ndef βfoo : Prop := True\ndef B₂ : Prop := True\ndef t1 : Prop := N.βfoo\ndef t2 : Prop := N.B₂\nend N\n";
    let (_s, resolver, _c) = analyze_surface(src);
    assert!(resolver
        .strict_targets("N.t1")
        .contains(&"N.βfoo".to_string()));
    assert!(resolver
        .strict_targets("N.t2")
        .contains(&"N.B₂".to_string()));
}

// ---- Digests / JSON / robustness ----

#[test]
fn gpucs1_alpha_no_collision() {
    let a = "theorem t : Prop := ∀ (a1 : Nat), a1 = a1";
    let b = "theorem t : Prop := ∀ (x : Nat), a1 = a1";
    assert_ne!(digest_alpha_of(a), digest_alpha_of(b));
    assert_eq!(digest_of(a), digest_of(a));
}

#[test]
fn gpucs2_decl_binder_rename_stable() {
    let a = "theorem t (x : Nat) : P x := trivial";
    let b = "theorem t (y : Nat) : P y := trivial";
    assert_eq!(digest_alpha_of(a), digest_alpha_of(b));
}

#[test]
fn gpucs4_deep_parens_and_arrays_no_abort() {
    let mut s = String::from("def foo : Nat := ");
    for _ in 0..20_000 {
        s.push('(');
    }
    s.push('0');
    for _ in 0..20_000 {
        s.push(')');
    }
    let (surface, _r, _c) = analyze_surface(&s);
    assert_eq!(surface.counts.named_decls, 1);
    let deep = format!("{}null{}", "[".repeat(100_000), "]".repeat(100_000));
    assert!(claim_surface::json::parse(&deep).is_err());
}

// ---- Edges export ----

#[test]
fn edges_export_schema_and_determinism() {
    let src = "namespace N\ndef a : Prop := True\ndef b : Prop := a ∧ N.a\nend N\nnamespace Results\ntheorem t : N.b := sorry\nend Results\n";
    let (surface, resolver, _c) = analyze_surface(src);
    let out1 = claim_surface::report::edges_jsonl(&surface, &resolver);
    let out2 = claim_surface::report::edges_jsonl(&surface, &resolver);
    assert_eq!(out1, out2); // deterministic
    let mut parsed = Vec::new();
    for line in out1.lines() {
        let v = claim_surface::json::parse(line).unwrap();
        assert_eq!(
            v.get("schema"),
            Some(&claim_surface::json::Value::str("claim-surface/edges/v1"))
        );
        parsed.push(v);
    }
    assert_eq!(parsed.len(), 3); // N.a, N.b, Results.t
}

#[test]
fn review_units_scope_still_works() {
    let src = "namespace Results\ntheorem t : Foo.P := sorry\n\nend Results\nnamespace Foo\ndef P : Prop := True\nend Foo\ndef Q : Prop := True\n";
    let (surface, resolver, _closure) = analyze_surface(src);
    let trusted = review_units(&surface, &resolver, ReviewScope::HeadlineClosure);
    let all = review_units(&surface, &resolver, ReviewScope::AllProps);
    assert_eq!(trusted.len(), 1);
    assert_eq!(trusted[0].fqn, "Foo.P");
    assert_eq!(all.len(), 2);
}

#[allow(unused)]
fn _resolve_kind_used(k: ResolveKind) -> &'static str {
    k.as_str()
}

// ---- Re-verification follow-up: RV-1 .. RV-4 ----

#[test]
fn rv1_prime_does_not_mask_following_byte() {
    // The apostrophe in A.B' / A.C' is a prime, not a char literal; the `)`
    // after s' must not be masked, so clause depth and primed atoms survive.
    let src = "namespace A\ndef B' : Prop := True\ndef C' : Prop := True\nend A\nnamespace Results\ntheorem t : (A.B' ∧ A.C') ∧ (A.B' ∧ A.C') ∧ A.B' := sorry\nend Results\n";
    let (s, _r, _c) = analyze_surface(src);
    let t = s.headline.iter().find(|t| t.fqn == "Results.t").unwrap();
    assert_eq!(t.top_level_and, 2);
    assert_eq!(t.clauses, 3);
    assert_eq!(t.total_and, 4);
    assert_eq!(
        t.distinct_atoms,
        vec!["A.B'".to_string(), "A.C'".to_string()]
    );
}

#[test]
fn rv2_dotted_short_name_no_self_edge() {
    let src = "namespace N\ndef A.foo : Prop := True\ntheorem t : N.A.foo := sorry\nend N\n";
    let (_s, resolver, _c) = analyze_surface(src);
    assert!(resolver.strict_targets("N.A.foo").is_empty());
    assert_eq!(resolver.strict_targets("N.t"), vec!["N.A.foo".to_string()]);
}

#[test]
fn rv2_edges_deduplicated_with_occurrences() {
    let src =
        "namespace Results\ndef b : Prop := True\ntheorem t : b ∧ b ∧ b := sorry\nend Results\n";
    let (_s, resolver, _c) = analyze_surface(src);
    let edges = resolver.edges_of("Results.t");
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0].to, "Results.b");
    assert_eq!(edges[0].occurrences, 3);
}

#[test]
fn rv3_header_binder_shadowing_excluded() {
    let src = "namespace Results\ndef foo : Prop := True\ndef bar : Prop := True\ntheorem t (foo : Nat) (bar : Nat) : foo = foo := rfl\nend Results\n";
    let (_s, resolver, closure) = analyze_surface(src);
    assert!(resolver.strict_targets("Results.t").is_empty());
    assert_eq!(closure.strict_decls, 1); // only Results.t itself
}

#[test]
fn rv3_tactic_keywords_excluded() {
    let src = "namespace N\ndef ext : Prop := True\ndef apply : Prop := True\ndef use : Prop := True\ntheorem t : True := by\n  ext\n  apply\n  use\n  intro h\n  exact h\nend N\n";
    let (_s, resolver, _c) = analyze_surface(src);
    assert!(resolver.strict_targets("N.t").is_empty());
}

#[test]
fn rv3_local_let_and_have_excluded() {
    let src = "namespace N\ndef helper : Prop := True\ndef val : Prop := True\ntheorem t : True := by\n  let helper := 1\n  have val : True := trivial\n  exact trivial\nend N\n";
    let (_s, resolver, _c) = analyze_surface(src);
    assert!(resolver.strict_targets("N.t").is_empty());
}

#[test]
fn rv3_open_namespace_resolves_bare() {
    let src = "namespace A\ndef helper : Prop := True\nend A\nnamespace Results\nopen A\ntheorem t : helper := sorry\nend Results\n";
    let (_s, resolver, _c) = analyze_surface(src);
    assert_eq!(
        resolver.strict_targets("Results.t"),
        vec!["A.helper".to_string()]
    );
}

#[test]
fn csr1_ambiguous_requires_nonempty_candidates() {
    // GaussianFoundations.rk has two last-seg candidates (A.rk, B.rk) but
    // neither lives under GaussianFoundations, so it must resolve external,
    // not Ambiguous-with-empty-candidates.
    let src = "namespace A\ndef rk : Nat := 1\nend A\nnamespace B\ndef rk : Nat := 2\nend B\nnamespace GaussianFoundations\ndef foo : Nat := 1\nend GaussianFoundations\ntheorem use : Prop := GaussianFoundations.rk = 0\n";
    let (_s, resolver, closure) = analyze_surface(src);
    assert_eq!(closure.ambiguity_total, 0);
    assert!(resolver.ambiguous_refs("use").is_empty());
    assert!(resolver.strict_targets("use").is_empty());
}

#[test]
fn csr2_dotted_last_segment_no_self_edge() {
    let src = "namespace N\ndef Foo.map (x : Nat) : Nat := x\ndef Ops.selfRef (x : Nat) : Nat := selfRef x\nend N\n";
    let (_s, resolver, _c) = analyze_surface(src);
    assert!(!resolver
        .strict_targets("N.Ops.selfRef")
        .contains(&"N.Ops.selfRef".to_string()));
}

#[test]
fn rv4_last_seg_requires_target_namespace_compatible() {
    let src = "namespace AlgebraicGeometry\ndef Something : Prop := True\nend AlgebraicGeometry\nnamespace GaussianFoundations\nstructure Spec (L L' : Nat) where\nend GaussianFoundations\nnamespace Results\ntheorem t : AlgebraicGeometry.Spec := sorry\nend Results\n";
    let (_s, resolver, _c) = analyze_surface(src);
    // AlgebraicGeometry.Spec is a Mathlib-style external atom; it must not
    // last-seg link to the unrelated local GaussianFoundations.Spec.
    assert!(resolver.strict_targets("Results.t").is_empty());
}

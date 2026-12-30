//! Adversarial and unit tests: comments/strings, multi-line declarations,
//! aliases, collisions, digests, JSONL round-trip, and diff.

use claim_surface::json::Value;
use claim_surface::{
    analyze_surface, diff, digest_alpha_of, digest_of, extract, review_units, ReviewScope,
};

#[test]
fn comments_and_strings_are_not_declarations_or_tokens() {
    let src = r#"/- block comment
def fake1 : Prop := True
theorem fake2 : Prop := sorry
-/
def real : Prop := sorry
-- def fake3 : Prop := sorry
"def fake4 : Prop := sorry in a string"
def real2 : Prop := 1 + 1 = 2
"#;
    let (surface, _r, _c) = analyze_surface(src);
    let names: Vec<&str> = surface
        .decls
        .iter()
        .map(|d| d.short_name.as_str())
        .collect();
    assert_eq!(names, vec!["real", "real2"]);
    assert_eq!(surface.counts.named_decls, 2);
    // only the one sorry inside 'real' counts
    assert_eq!(surface.counts.sorry_sites, 1);
    assert_eq!(surface.counts.new_file_uses, 0);
}

#[test]
fn nested_block_comments() {
    let src = r#"/- outer
/- inner -/
def hidden : Prop := True
-/
def visible : Prop := True
"#;
    let (surface, _r, _c) = analyze_surface(src);
    let names: Vec<&str> = surface
        .decls
        .iter()
        .map(|d| d.short_name.as_str())
        .collect();
    assert_eq!(names, vec!["visible"]);
}

#[test]
fn multiline_decls_where_and_classes() {
    let src = r#"namespace Foo
def multiline (x : Nat) : Prop :=
  x = x

structure S : Prop where
  field : Nat

class C : Prop where
  mem : Nat

abbrev A : Prop := True

end Foo
"#;
    let (surface, _r, _c) = analyze_surface(src);
    assert_eq!(surface.counts.named_decls, 4);
    assert_eq!(surface.counts.prop_valued, 4);
    let by_kind: std::collections::HashMap<&str, usize> = surface
        .counts
        .prop_by_kind
        .iter()
        .map(|(k, v)| (k.as_str(), *v))
        .collect();
    assert_eq!(by_kind.get("def"), Some(&1));
    assert_eq!(by_kind.get("structure"), Some(&1));
    assert_eq!(by_kind.get("class"), Some(&1));
    assert_eq!(by_kind.get("abbrev"), Some(&1));
    let fqns: Vec<&str> = surface.decls.iter().map(|d| d.fqn.as_str()).collect();
    assert!(fqns.contains(&"Foo.multiline"));
    assert!(fqns.contains(&"Foo.S"));
    assert!(fqns.contains(&"Foo.C"));
    assert!(fqns.contains(&"Foo.A"));
}

#[test]
fn open_in_is_tolerated() {
    let src = r#"namespace A
def x : Prop := True

end A

namespace B
open A in
def y : Prop := x

end B
"#;
    let (surface, _r, _c) = analyze_surface(src);
    // "open A in" is a scoped command line; the following def is at column 0
    // and is recorded in the lexical namespace B.
    assert_eq!(surface.counts.named_decls, 2);
    assert!(surface.decls.iter().any(|d| d.fqn == "B.y"));
}

#[test]
fn type_of_alias_detection() {
    let src = r#"namespace Results
theorem a : P := sorry
theorem b : Q := sorry
theorem c : type_of% @a := sorry
theorem d : (type_of% @a) ∧ type_of% @b := sorry
theorem e : P ∧ (type_of% @a) := sorry
end Results
"#;
    let (surface, _r, _c) = analyze_surface(src);
    let aliases: Vec<&str> = surface
        .headline
        .iter()
        .filter(|t| t.is_type_of_alias)
        .map(|t| t.fqn.as_str())
        .collect();
    assert_eq!(aliases, vec!["Results.c", "Results.d"]);
}

#[test]
fn collision_detection() {
    let src = r#"namespace A
def X : Prop := True

end A

namespace B
def X : Prop := True
def Y : Prop := True

end B
"#;
    let (surface, _r, _c) = analyze_surface(src);
    assert_eq!(surface.counts.short_name_dups, 1);
    assert_eq!(surface.counts.fqn_dups, 0);
    assert_eq!(surface.collisions.len(), 1);
    assert_eq!(surface.collisions[0].short_name, "X");
    assert_eq!(surface.collisions[0].count, 2);
}

#[test]
fn prop_valued_loose_semantics() {
    // Reference rule: ': Prop' anywhere before the first ':='. A (real : Prop)
    // parameter makes a non-Prop return count (documented looseness).
    let src = "def overIrr (real : Prop) (f : Nat) : Nat := 0\ndef plain : Prop := True\n";
    let (surface, _r, _c) = analyze_surface(src);
    let by_fqn: std::collections::HashMap<&str, bool> = surface
        .decls
        .iter()
        .map(|d| (d.fqn.as_str(), d.prop_valued))
        .collect();
    assert_eq!(by_fqn.get("overIrr"), Some(&true)); // loose rule
    assert_eq!(by_fqn.get("plain"), Some(&true));
}

#[test]
fn digest_whitespace_stable() {
    assert_eq!(
        digest_of("def A : Prop := X ∧ Y"),
        digest_of("def   A  :  Prop  :=  X∧Y")
    );
}

#[test]
fn digest_alpha_binder_rename_stable() {
    let a = "def A : Prop := ∀ (n : ℕ), n = n";
    let b = "def A : Prop := ∀ (m : ℕ), m = m";
    assert_eq!(digest_alpha_of(a), digest_alpha_of(b));
    // distinct constants stay distinct
    assert_ne!(
        digest_alpha_of("def A : Prop := f n"),
        digest_alpha_of("def A : Prop := g n")
    );
}

#[test]
fn jsonl_round_trip() {
    let src = "def A : Prop := True\ndef B : Prop := A\n";
    let (surface, _r, _c) = analyze_surface(src);
    let jsonl = claim_surface::report::decls_jsonl(&surface);
    let mut parsed: Vec<Value> = Vec::new();
    for line in jsonl.lines() {
        parsed.push(claim_surface::json::parse(line).expect("valid json line"));
    }
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].get("fqn"), Some(&Value::str("A")));
    assert_eq!(parsed[0].get("kind"), Some(&Value::str("def")));
    assert_eq!(parsed[0].get("prop_valued"), Some(&Value::bool(true)));
    assert_eq!(parsed[1].get("fqn"), Some(&Value::str("B")));
    match parsed[0].get("digest") {
        Some(Value::Str(d)) => assert_eq!(d.len(), 16),
        other => panic!("unexpected digest: {:?}", other),
    }
}

#[test]
fn diff_one_line_edit() {
    let a = "def A : Prop := True\ndef B : Prop := A\n";
    let b = "def A : Prop := True\ndef B : Prop := A ∧ A\n";
    let sa = extract(a);
    let sb = extract(b);
    let d = diff(&sa, &sb);
    assert_eq!(d.added.len(), 0);
    assert_eq!(d.removed.len(), 0);
    assert_eq!(d.changed.len(), 1);
    assert_eq!(d.changed[0].fqn, "B");
}

#[test]
fn review_units_scope() {
    let src = "namespace Results\ntheorem t : Foo.P := sorry\n\nend Results\nnamespace Foo\ndef P : Prop := True\nend Foo\ndef Q : Prop := True\n";
    let (surface, resolver, _closure) = analyze_surface(src);
    let trusted = review_units(&surface, &resolver, ReviewScope::HeadlineClosure);
    let all = review_units(&surface, &resolver, ReviewScope::AllProps);
    // trusted: only Foo.P (dotted atom reachable from Results.t); all: P and Q
    assert_eq!(trusted.len(), 1);
    assert_eq!(trusted[0].fqn, "Foo.P");
    assert_eq!(all.len(), 2);
}

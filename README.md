# claim-surface

A zero-external-dependency Rust crate that extracts the **claim surface** of a
Lean challenge file: the theorems, their top-level clauses, and the Prop-valued
declarations they rest on — with source spans, stable digests, short-name
collision detection, strict/loose dependency closure with ambiguity accounting,
review units under an explicit trust set, a native dependency-edge export, a
diff between two versions, and JSON/JSONL output.

It is the #1 crate of the gln-crates program, built as a Stage-3 prototype. It
was developed and validated against 'Challenge.lean' (sha256 '7192667d…'), the
claim-bearing source of the 'constantterm/gln' artifact, but it is **not
gln-specific**: it is a lexical extractor for any Lean 4 source file.

## Non-goals (read this first)

- **This crate NEVER decides semantic fidelity or proof truth.** Its output is
  *evidence* plus *review units / triage* only. A theorem that is sorry-free,
  well-scoped, and non-vacuous can still be false or meaningless; a theorem that
  uses 'sorry' can still be true. claim-surface reports what is claimed, where,
  and how it is wired together — it does not judge whether the claim holds or
  whether the name matches the meaning.
- It does **not** type-check or elaborate Lean (no Lean kernel, no .olean,
  no lake build).
- It does **not** derive digests from export ids (lean4export ids/binder names
  are unstable; see upstream lean4export issues #58/#59).
- It does not depend on 'constantterm/gln' or on any network access.

## Dependencies

0 runtime dependencies (one dev-dependency: `lexer-conformance-corpus`, test-only).
There is no regex crate, no serde, no tree-sitter,
no hashbrown. The lexer, text scanners, JSON serializer/parser, and hash are all
hand-written in this crate. '#![forbid(unsafe_code)]'. std is used (rather than
no_std+alloc) because the CLI and file/JSON output need std::env, std::io and
std::fmt; the core extraction itself is alloc-only and could be made no_std in
a later pass.

The single dev-dependency is the published golden-token corpus
(`lexer-conformance-corpus`), used only by `tests/corpus_tests.rs`. It is not
linked into the library or the CLI: `[dependencies]` is empty, so the shipped
artifact still has zero runtime dependencies.

## Lexer conformance corpus

`tests/corpus_tests.rs` drives this crate's **real** lexer
(`claim_surface::lexer::Lexer`) over the ten curated Lean 4 snippets of the
published [`lexer-conformance-corpus`](https://crates.io/crates/lexer-conformance-corpus)
crate and compares the result against that crate's hand-audited expected token
streams, using its token-diff conformance harness.

The corpus harness normalizes only the **golden** side, via explicit named
rules (`collapse_keywords`, `split_hash_commands`, `ungroup_attrs`,
`split_symbols`, `drop_comments`). The golden streams themselves are not
weakened to accommodate any lexer. claim-surface swallows comments entirely
(they are never tokens), so it runs under the `primitive_no_comments` profile.

Result: **10 of 10 snippets match.** claim-surface's number scanner accepts
`.` inside a numeric literal, so fractional numerals such as `3.5` lex as a
single token; no deviation has to be pinned for this crate.

## Build

    cargo build --release
    cargo test            # 122 tests (debug)
    cargo test --release  # same, release

Requires Rust 1.70+ (developed on rustc 1.99.1).

The corpus test needs network access on its first run, to fetch the
`lexer-conformance-corpus` dev-dependency from crates.io.

## CLI

    claim-surface summary <FILE>                human-readable summary
    claim-surface json    <FILE>                full JSON report to stdout
    claim-surface jsonl   <FILE> <KIND>         JSONL to stdout
    claim-surface diff    <A> <B>               JSON diff report

KIND for jsonl is one of: decls, theorems, collisions, review-units, edges.
For review-units, pass --all to trust nothing (review all Prop decls)
instead of the default (trust Mathlib/Lean core; review only the headline
closure).

`jsonl <FILE> edges` emits the native deterministic dependency-edge export
(schema `claim-surface/edges/v1`): one row per declaration in declaration order,
with resolved edges (`to`/`kind`/`token`/`occurrences` — deduplicated, with the
source occurrence count), strict and loose target lists, ambiguous references
with candidates, and per-declaration resolution counts (unique, matching the
summary resolution stats). `theorems` emits `surface.headline` (`Results.*`
when present, otherwise all theorems); `decls` emits every declaration. This is
the fold-in enabler for the trust-frontier consumer.

Example (on fixtures/Challenge.lean):

    cargo run --quiet -- summary fixtures/Challenge.lean

produces (re-baselined; see RESULTS.md and FIX-NOTES.md for old→new):

    named declaration records : 5230
    keyword-counted           : 5230 (0 anonymous instances)
    Prop-valued declarations  : 2312 (1815 def, 15 abbrev, 464 structure, 18 class)
    headline theorems         : 29 (Results.* selected when present; else all theorems)
    top-level clauses         : 156 (total AND: 232)
    distinct dotted atoms     : 278 union / 298 summed
    short-name dups           : 654 (0 FQN dups)
    sorry sites               : 516 (3 inside instances)
    new_file uses             : 643
    vacuity findings          : 0
    closure (strict)          : 3200 decls / 1676 Prop
    closure (loose)           : 3217 decls / 1688 Prop
    closure (strict core)     : 581 decls / 400 Prop (dotted+@, no bare)
    ambiguous tokens          : 3 (3 raw occurrences)
    review units              : 1676 (trust Mathlib/core) / 2312 (trust nothing)

## Library API

    use claim_surface::{analyze_surface, review_units, ReviewScope};

    let src = std::fs::read_to_string("Challenge.lean").unwrap();
    let (surface, resolver, closure) = analyze_surface(&src);

    surface.counts.named_decls;      // 5230
    surface.counts.prop_valued;      // 2312
    closure.strict_decls;            // 3200
    closure.strict_prop;             // 1676
    closure.loose_decls;             // 3217
    closure.strict_core_decls;       // 581 (dotted+@ only, no bare)
    closure.ambiguity_total;         // 3 (dedup per decl)

    let units = review_units(&surface, &resolver, ReviewScope::HeadlineClosure);
    // 1676 review units (trust Mathlib/Lean core)

    let edges = claim_surface::report::edges_jsonl(&surface, &resolver);
    // one JSONL row per decl, schema claim-surface/edges/v1

The public modules are: model, lexer, text, digest, parse, closure, review,
diff, json, report. The key entry points are parse::extract, closure::analyze,
review::review_units, diff::diff, and the report JSON/JSONL builders.

**Headline selection (general fallback).** `surface.headline` is all
`Results.*` theorems when the file contains any (29 on Challenge); when a file
has no `Results.*` theorem, **all theorems** become the headline roots, so
`analyze_surface`, `review_units(.., HeadlineClosure)`, clause counts and
closure are non-empty on ordinary Lean files. Use
`analyze_surface_with_roots(src, &roots)` for explicit roots and
`surface.theorem_fqns()` for every theorem FQN. `counts.headline_theorems`
and `counts.top_level_clauses` follow the same headline selection.

## Counting rules (exact)

These are the rules that reproduce the golden numbers; they are implemented in
src/parse.rs, src/text.rs and src/closure.rs.

1. **Named declaration records.** A line whose column 0 is def, abbrev,
   structure, inductive, class, theorem, lemma, instance, opaque or axiom,
   optionally preceded by modifiers (noncomputable / private / protected /
   partial / unsafe / scoped / local / nonrec / irreducible / meta) and any
   leading `@[...]` attribute groups, followed by whitespace and a name
   (non-empty run stopping at whitespace or one of the characters ( { [ :).
   Instance names are read after skipping leading `(priority := …)`/`{…}`/
   `[…]` binder groups. Namespaces (namespace X), sections and end are tracked
   to build fully-qualified names; comments after the keyword are ignored.
   This yields **5,230** named records (0 anonymous instances).

2. **Prop-valued declaration.** The declaration's text before its first :=
   either contains ": Prop" (a colon, optional whitespace, Prop, word boundary)
   — the reference (loose) rule — OR its return-type position (the last
   top-level colon, after cutting a top-level `where` body and rejecting a
   top-level `fun`/`=>`) ends in an arrow to Prop (`Nat -> Prop`,
   `Nat → Prop`, `… → Prop`). Evaluated on a comment/string-masked copy.
   The arrow-codomain rule was added for outside finding F4; it yields
   **2,312** = 1,815 def + 15 abbrev + 464 structure + 18 class (old 2,309 =
   1,814 + 13 + 464 + 18; +1 def, +2 abbrev: lines 4904, 21345, 33578 on
   Challenge). The rule remains deliberately *textual*: a parameter like
   (real : Prop) in a : Nat definition is still counted (documented looseness),
   and a lambda argument ending in `→ Prop` (e.g. `CoeFun α (fun _ => … → Prop)`)
   is not counted.

3. **Top-level clauses.** For a theorem, cut its body at the first depth-0
   :=; count the Unicode conjunction U+2227 at bracket depth 0 (tracking only
   ( [ { and ) ] }). Clauses = depth-0 conjunctions + 1. The 29 headline
   theorems have **156** top-level clauses and **232** total conjunctions.

4. **Dotted atoms.** Dotted identifiers are extracted by the lexer, so
   comments/strings are excluded and Unicode identifier segments (including
   subscript/superscript digits) are included. The 29 headline statements have
   **278** distinct atoms in union and **298** summed.

5. **Closure.** References in each declaration body (dotted atoms, `@name`
   references, and bare same-namespace identifiers) are resolved namespace-
   aware: namespace-relative exact (ns.name → parent-ns.name → … → name),
   then unique dotted suffix, then a conservative last-segment fallback (only
   when the first segment is not a lowercase variable and the atom's prefix is
   a known namespace; the target FQN must also live under that prefix).
   Strict closure follows only resolved edges; loose closure also follows
   every candidate of each ambiguous reference. Bare-identifier edges are an
   *approximate* confidence class (local binders and tactic/keyword tokens are
   filtered heuristically, and `open` namespaces are tracked approximately);
   the **strict core** closure (dotted + `@` references only) is the
   high-confidence subset. Strict = **3,200 decls / 1,676 Prop**, loose =
   **3,217 / 1,688**, strict core = **581 / 400**, with **3** distinct
   ambiguous references (3 raw occurrences) exposed. Review units (1,676 under the
   default trust set) follow the strict closure — which includes the approximate
   bare-identifier edges; only the 400 Prop in the strict core are the
   high-confidence subset. (Prop/closure/review numbers rose by F4 old→new:
   strict_prop 1,674→1,676, loose_prop 1,686→1,688, review units 1,674→1,676,
   all props 2,309→2,312.)

## Digests

digest_of is a whitespace/comment-normalized FNV-1a 64 hash over the lexed
token stream (stable under reformatting, including LF→CRLF). digest_alpha_of
additionally alpha-renames bound variables to canonical fresh names (`v#1`,
`v#2`, … — `#` cannot occur in a Lean identifier, so a fresh name can never
collide with a source identifier). It covers the binders forall, exists,
lambda, fun, Sigma, Pi, parenthesized binder groups, **explicit declaration
parameter binders** (`theorem t (x : T) : P x`), and **arrow-parenthesized
type binders** (`(x : T) → P x`), so it is stable under binder renaming for
those forms. Maps-to (`↦`) is a binder *separator*, not a binder: `fun x ↦ x`
is alpha-renamed, but a bare `x ↦ …` (maps-to without `fun`) is not
(documented heuristic limit). Both are computed from source text only — never from
export ids. FNV-1a is documented and reproducible but **not cryptographic**;
use it for within-corpus content-addressing, not security.

## Limits (parser fragility)

- **Lexical, not a Lean parser.** where, let, match, structure fields,
  macro/elab bodies, and attributes are tolerated but not interpreted; `where`
  / `mutual` / `deriving` sub-blocks are opaque.
- **Arrow-codomain Prop detection is textual.** It uses the last top-level
  colon before `:=` (after cutting a top-level `where` and rejecting a
  top-level `fun`/`=>`); multi-line `inductive … → Prop` declarations whose
  constructor list is not introduced by `where` can still be missed, and the
  old loose `: Prop`-anywhere rule (e.g. structure field text) is retained.
- **open … in** on its own line is tolerated (the following column-0
  declaration is recorded in the lexical namespace); 'open X in def y' on a
  single line is not (the def is not at column 0).
- **Alpha-normalization is a heuristic.** It handles the binder forms above but
  not let, match/pattern binders, structure fields, section `variable` binders,
  or bare `x ↦ …` maps-to notation, so digest_alpha is an over-approximation
  for exotic terms. Arrow-binder scope ends at `:=` (statement binders do not
  rename free proof-body identifiers).
- **Tactic proof-body binders** (`intro`/`rintro`/…) are not alpha-normalized;
  proof-local binder renaming can change `digest_alpha` (false non-equality, not
  collision; R1).
- **Nested inner binder after an inner arrow** is not alpha-normalized (preexisting
  heuristic; R2); a `∀` binder used after a top-level arrow in the body is left
  literal (false non-equality only; R-ALPHA).
- **Bare-reference resolution is approximate.** A bare identifier that matches
  a same-namespace (or ancestor/root, or `open`-ed) FQN becomes an edge; the
  extractor filters declaration-header and common `let`/`have`/`intro`/`obtain`/
  `fun`/`∀` binders and a tactic/keyword stop-list, but section `variable`
  binders, `match … with | pattern` binders, nested binders, and
  `open … renaming/hiding/from` aliasing are not modeled. The strict-core
  closure (dotted + `@` references only) is the high-confidence subset. The
  resolver indexes only the challenge's own FQNs, so Mathlib/Lean core
  references resolve as "external".
- **Char literals** are recognized only when well-formed ('x', '\n', '\u{…}');
  a standalone apostrophe otherwise lexes as a symbol (Lean's apostrophe is
  overwhelmingly a prime/transpose operator).
- **Interpolated strings** (s!"…{…}…") are scanned as a single string.
- **Raw strings** are terminated by the exact quote + `#`* sequence; nested
  quote+hash subtleties are not modeled.
- **Digest semantics are not validated** against lake comparator or
  olean-export digest; that is the highest-risk acceptance criterion.

## License

MIT OR Apache-2.0 — see [`LICENSE-MIT`](LICENSE-MIT) and
[`LICENSE-APACHE`](LICENSE-APACHE). Copyright (c) 2026 Casey DiGennaro /
SuperInstance. (The fixture fixtures/Challenge.lean is the upstream
Apache-2.0 challenge source, retained for testing only.)

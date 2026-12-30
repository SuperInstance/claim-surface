# RESULTS.md — claim-surface Stage-3 prototype (re-baselined, rev. 3)

Date: 2026-12-29. Toolchain: rustc/cargo 1.99.1. Fixture: fixtures/Challenge.lean
(sha256 7192667d9446d5714487fb3907e57df3184e74b949f0810ab0477fc7f0b54e1d,
37,779 lines, 1,927,468 bytes — verified [proved] by sha256sum).

Labels: [proved] I ran it here; [measured] logged number; [design] by
construction; [inferred] reasoning; [unverified] not independently re-checked.

This revision re-baselines after four review passes: the first fix pass, the
closure-graphs reverification (RV-1..RV-5), the GPU-numerics reverify2
(CS-R1..CS-R5), and the final reverify3 (D1..D5). See FIX-NOTES.md for the
per-defect record. No value was fudged; corrected causes are stated explicitly.

## 0.1.2 addendum (outside triage F4 re-baseline)

F4 added arrow-codomain Prop detection (`Nat -> Prop`, `Nat → Prop`, …). Three
existing Challenge.lean declarations are now correctly Prop-valued (lines 4904
abbrev, 21345 abbrev, 33578 def), shifting: prop_valued 2,309 -> **2,312**
(def 1,814 -> **1,815**, abbrev 13 -> **15**); closure strict_prop 1,674 ->
**1,676**; loose_prop 1,686 -> **1,688**; review units (trusted / all)
1,674 / 2,309 -> **1,676 / 2,312**. Every other metric in the tables below is
unchanged (the historical OLD → NEW table is retained as the pre-0.1.2 record).
See CHANGELOG 0.1.2 and FIX-NOTES §11. [measured]

## OLD → NEW baseline

Three stages: pre-fix, first pass, then the reverification follow-ups.

| Metric | Pre-fix | First pass | Follow-up |
|---|---|---|---|
| named declaration records | 5,076 | 5,230 | 5,230 |
| keyword / anonymous | 5,095 / 19 | 5,230 / 0 | 5,230 / 0 |
| Prop-valued declarations | 2,306 | 2,309 | 2,309 |
| Prop def / abbrev / structure / class | 1811/13/464/18 | 1814/13/464/18 | 1814/13/464/18 |
| single-line def…:Prop | 1,751 | 1,751 | 1,751 |
| headline (Results.*) | 29 | 29 | 29 |
| top-level clauses | 156 | 147 (regression) | **156** |
| total ∧ | 232 | 232 | 232 |
| distinct dotted atoms (union / summed) | 272 / 292 | 278 / 298 | 278 / 298 |
| short-name dups | 647 | 654 | 654 |
| FQN dups | 0 | 0 | 0 |
| sorry / in-instance / new_file / vacuity | 516/3/643/0 | 516/3/643/0 | 516/3/643/0 |
| closure (strict) | 724 / 443 | 2771 / 1528 | **3200 / 1674** |
| closure (loose) | 1681 / 789 | 2783 / 1540 | **3217 / 1686** |
| closure (strict core: dotted+@) | — | — | **581 / 400** |
| ambiguous tokens (dedup / raw) | 4530 / — | 16 / 36 | **3 / 3** |
| resolution exact | 2605 | 2957 | **2593** |
| resolution suffix | 1123 | 200 | 200 |
| resolution last_seg | 2262 | 4 | **1** |
| resolution bare / at_ref | — / — | 9285 / 11 | **10717 / 11** |
| resolution external | 6157 | 12520 | **12536** |
| review units (trusted / all) | 443 / 2306 | 1528 / 2309 | **1674 / 2309** |
| def / theorem records | 3352 / 329 | 3367 / 438 | 3367 / 438 |
| type_of% aliases | 5 | 5 | 5 |

## Golden checklist — all reproduced

Numbers are asserted in tests/golden.rs and printed by the CLI summary.

| # | Golden | Value | Status |
|---|---|---|---|
| 1 | named declaration records | 5,230 | [proved] |
| 2 | keyword-counted | 5,230 | [proved] |
| 3 | anonymous instances | 0 | [proved] |
| 4 | Prop-valued declarations | 2,309 | [proved] |
| 5 | … = def + abbrev + structure + class | 1,814 + 13 + 464 + 18 | [proved] |
| 6 | single-line def…:Prop | 1,751 (golden "≈1,755") | [measured] |
| 7 | Results.* headline theorems | 29 | [proved] |
| 8 | top-level clauses | 156 (min 1, max 20) | [proved] |
| 9 | total ∧ | 232 | [proved] |
| 10 | distinct dotted atoms | 278 union / 298 summed | [proved] |
| 11 | type_of% aliases | 5 | [proved] |
| 12 | short names declared >1 time | 654 | [proved] |
| 13 | FQN duplicates | 0 | [proved] |
| 14 | GrandRiemann ×5 lines | 22006 / 23636 / 32217 / 32941 / 32998 | [proved] |
| 15 | Words ×3 lines | 22785 / 32011 / 35192 | [proved] |
| 16 | Ramanujan ×2 lines | 19852 / 23632 | [proved] |
| 17 | RiemannHypothesis line | 23778 | [proved] |
| 18 | sorry sites | 516 | [proved] |
| 19 | sorry inside instance | 3 (1737 / 15194 / 16494) | [proved] |
| 20 | new_file uses | 643 | [proved] |
| 21 | vacuity findings | 0 | [proved] |
| 22 | closure (strict) | 3,200 / 1,674 | [proved] |
| 23 | closure (loose) | 3,217 / 1,686 | [proved] |
| 24 | closure (strict core) | 581 / 400 | [proved] |
| 25 | ambiguous tokens | 3 (3 raw) | [proved] |
| 26 | resolution stats | exact 2,593 / suffix 200 / last_seg 1 / bare 10,717 / at_ref 11 / external 12,536 | [proved] |
| 27 | review units (trusted / all) | 1,674 / 2,309 | [proved] |

Plus behavioural criteria, all [proved]: digests whitespace/comment/binder stable
(including explicit decl binders and arrow-parenthesized type binders `(x : T) → P x`;
nested enclosing binders stay stable across inner arrows; maps-to is a separator —
`fun x ↦ x` alpha-renames, bare `x ↦ …` does not); alpha fresh names collision-free;
JSON RFC 8259 conformant; depth-limited normalization/parse; LF/CRLF parity; `jsonl
edges` deterministic (schema `claim-surface/edges/v1`), deduplicated with
`occurrences`; self-edges absent; ambiguous refs always carry non-empty candidates;
broken pipe exits 0.

## Corrected causes (rev. 1 was wrong)

- **Prop 2,306 → 2,309**: 0 declarations were added as Prop-valued. Exactly 3
  existing defs flipped false→true because the fixed `cut_at_assign` no longer
  cuts at a named-argument `:=` inside parameters:
  `AutomorphicRepresentationsGL.Cusp.IsFin` (5435),
  `SectionsAndComplements.Close.RationalityOfParameters.Factors` (33643),
  `…IsFinitePart` (33652).
- **Clauses 156 vs 147**: 147 was the RV-1 apostrophe-prime masking regression
  (it erased `)` after `s'`, corrupting bracket depth in
  `Results.cusp_forms_equiv_irreducible_representations`). 156 is correct.
- **short-name dups 647 → 654**: the +7 are `Index, Spot, ext,
  instMeasurableSpaceSpace, mono, perm_iff, primes`, from attribute/priority-
  added declarations (not scoped/local instances).
- **exact 2,593**: non-self exact after removing 364 self-header edges.

## Exact commands

    cargo build --release
    cargo test                 # 55 lib + 9 golden + 4 outside_triage + 39 regression + 12 unit = 119 passed
    cargo test --release       # 119 passed
    cargo run --quiet -- summary fixtures/Challenge.lean
    cargo run --quiet -- json    fixtures/Challenge.lean
    cargo run --quiet -- jsonl   fixtures/Challenge.lean edges   # schema claim-surface/edges/v1
    cargo run --quiet -- jsonl   fixtures/Challenge.lean review-units | wc -l   # 1674
    cargo run --quiet -- jsonl   fixtures/Challenge.lean review-units --all | wc -l  # 2309

Cross-validation: scripts/probe3.py is retained as historical evidence only and
is no longer claimed to match the Rust output (it reports single-line 1,755 vs
1,751, new_file 644 vs 643, and type_of_aliases `genericTempered`×7).

## Remaining risks

- **Bare-reference resolution is an approximate confidence class** (filtered
  binders/keywords + approximate `open` tracking). Review units (1,674) follow the
  strict closure (bare-approx included); only the 400 Prop in the strict-core
  closure (581/400) are the high-confidence subset.
- **Parser fragility (lexical).** where/let/match/structure-field/macro-elab
  bodies are tolerated, not interpreted.
- **Digest vs lake comparator / olean-export digest is unvalidated.** [unverified]
- **Alpha-normalization is a heuristic** (let/match/structure fields not
  alpha-renamed; tactic proof-body binders `intro`/`rintro`/…, a nested inner binder
  after an inner arrow, and a `∀` binder used after a top-level arrow in the body are
  left literal — false non-equality only, R1/R2/R-ALPHA).
- **External-name table is a demo** (one-entry sample).
- **sorry-in-instance semantics.** "3" = non-trailing 'have := …; sorry' sites;
  the 79 trailing `:= sorry` admits are in the 516 total, not the "3".

## Non-goal (restated)

No fidelity verdict. Output is evidence + review units + triage only.

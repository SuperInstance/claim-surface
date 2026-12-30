# FIX-NOTES.md — claim-surface re-baseline (passes 1–4)

Date: 2026-12-29. Toolchain: rustc/cargo 1.99.1. Fixture: `fixtures/Challenge.lean`
(sha256 7192667d…, 37,779 lines, 1,927,468 bytes). Publication remains HELD pending
orchestrator/user go.

Scope: only files under this crate directory were changed. Review reports/scratch,
other crates, and `docs/STAGE3-NOTES.md` were left untouched.

## 1. Summary

Three passes: (1) CS-G1..G9 / CS-1..12 / GPU-CS-1..4, (2) reverification RV-1..RV-5,
(3) GPU-numerics reverify2 CS-R1..CS-R5, (4) final reverify3 D1..D5. Each pass
re-baselined the goldens and corrected documentation causes. (The pass-3 CS-R3
arrow-binder change introduced a nested-enclosing-binder regression, fixed in
pass 4 as D1, plus maps-to and `:=`-scope residuals.)

## 2. Pass-3 OLD → NEW table (reverify2, fixtures/Challenge.lean)

| Metric | Pass 2 | Pass 3 | Cause |
|---|---|---|---|
| ambiguous tokens (dedup / raw) | 16 / 36 | **3 / 3** | CS-R1: 13 zero-candidate last-seg refs reclassified external |
| resolution bare | 10,727 | **10,717** | CS-R2: 10 residual self-edges removed |
| resolution external | 12,523 | **12,536** | CS-R1: 13 refs moved to external |
| unique edges | 13,532 | **13,522** | CS-R2 |
| edge occurrences | 19,313 | **19,302** | CS-R2 (10 self-edges / 11 occurrences) |
| self-edges | 10 (11 occurrences) | **0** | CS-R2 post-resolution skip |
| empty-candidate ambiguous | 13 | **0** | CS-R1 |
| strict_ambiguous_distinct | 2 | **1** | CS-R1 |
| resolution exact / suffix / last_seg / at_ref | 2593/200/1/11 | 2593/200/1/11 | unchanged |
| closure strict / loose / core | 3200/1674 · 3217/1686 · 581/400 | unchanged | self-loops harmless to BFS |
| clauses / total ∧ / atoms | 156 / 232 / 278·298 | unchanged | — |

Determinism (3/3 identical): `json` `7b0df09a…`; `jsonl decls` `7019f0ef…`;
`jsonl edges` `f546cf65…` (decls changed vs pass 2 because CS-R3 corrected
`digest_alpha` for arrow-parenthesized binders). Broken pipe exits 0.

## 3. Pass-3 defects (CS-R1 .. CS-R5)

| ID | Status | What changed |
|---|---|---|
| CS-R1 (Medium) | fixed | `resolve_ref` Dotted last-seg now filters candidates by `last_seg_compatible` *before* classifying Ambiguous: 1 → LastSeg, >1 → Ambiguous, 0 → External. No ambiguous ref ever has empty `candidates` (13 → 0). |
| CS-R2 (Low-Med) | fixed | post-resolution skip when `target == d.fqn` in `build_edges` (covers the bare last-segment self-reference of dotted short-name decls); ambiguous candidates also exclude `d.fqn`. 10 self-edges / 11 occurrences → 0. |
| CS-R3 (Low-Med) | fixed | alpha normalizer now treats a bracket group containing a top-level `:` and followed by an arrow (`→`/`↦`/`->`) as a Pi-type binder, so `(x : T) → P x` is alpha-renamed; non-dependent `(A → B)` is unaffected. |
| CS-R4 (Low) | fixed | integer literals outside i64 are rejected (no lossy f64 fallback); floats still parse as `Float`. |
| CS-R5 (Low, doc) | fixed | old→new edge-record accounting clarified: the pass2→pass3 13,532→13,522 shift is **purely CS-R2 residual self-edge removal** (10 records / 11 occurrences removed; no other edge changes); RV-3/RV-2 are not part of that delta. |

## 3b. Pass-4 defects (reverify3 D1..D5)

| ID | Status | What changed |
|---|---|---|
| D1 (Low-Med) | fixed | `arrow_binder_group` now requires the tokens before the first top-level `:` to be binder identifiers, rejecting `(∀ …)` / `(∃ …)` / `(fun …)` / nested-opener groups. The nested `∀ a, (∀ w, … → w = a) → …` enclosing binder is alpha-stable again (repro equal). |
| CS-R3-residual-A (Med-Low) | fixed | removed `↦` from `is_intro` (maps-to is a separator, not a binder); `x ↦ P x` vs `x ↦ Q y` and `(x : Nat) ↦ P x` vs `(x : Nat) ↦ Q y` no longer collide; `fun x ↦ x` still alpha-renames. |
| CS-R3-residual-B (Low) | fixed | arrow-binder bindings are pushed into a dedicated scope popped at `:=`, so statement binders no longer rename free proof-body identifiers. |
| D2 (Low-Med, doc) | fixed | README test count (106), ambiguity (3), clauses (156); alpha-stability claim qualified for maps-to/nested forms; FIX-NOTES CS-R5 sentence corrected; `review.rs` comment corrected (1,674/2,309 + strict-core 400 caveat). |
| D3 (Low) | documented | section `variable` binders are not filtered from bare refs (no confirmed real Challenge hit); noted in README limits. |
| D4 (Low) | documented | `match … with \| pattern` binders still over-link (documented approximation); noted in README limits. |
| D5 (Low clarity) | fixed | `review.rs` and README now state that review units 1,674 follow the strict closure (bare-approx included) while only 400 Prop are strict-core. |

## 4. Pass-2 (RV-1..RV-5) — status retained

- RV-1 apostrophe-prime masking fixed (clauses 147→156); RV-2 self-header skip +
  dedup+occurrences; RV-3 binder/keyword filter + `open` tracking + strict-core
  confidence split; RV-4 last-seg target-namespace compatibility; RV-5 corrected
  causes/hashes. (See rev. 2 notes inline in RESULTS.md history.)

## 5. Corrected causes (authoritative)

- **Prop 2,306 → 2,309**: 0 declarations added; exactly 3 existing defs flipped
  false→true via named-argument `:=` inside parameters: `…Cusp.IsFin` (5435),
  `…Close.RationalityOfParameters.Factors` (33643), `…IsFinitePart` (33652).
- **Clauses 156** (147 was the RV-1 prime-mask regression).
- **short-name dups 647 → 654**: `Index, Spot, ext, instMeasurableSpaceSpace,
  mono, perm_iff, primes` from attribute/priority-added decls.
- **exact 2,593** = non-self (self-header edges removed).

## 6. Tests

- `tests/regression.rs`: 38 tests (CS-G, CS-1..12, GPU-CS, RV-1..4, CS-R1..R2).
- Inline unit tests in `src/{lexer,text,digest,json}.rs`.
- `tests/golden.rs`: re-baselined.

Counts (debug and release identical): 47 lib + 9 golden + 38 regression +
12 unit = **106 passed**.

## 7. Validation run

```
cargo test            # 106 passed (debug)
cargo test --release  # 106 passed (release)
cargo fmt --check     # clean
cargo clippy --all-targets -- -D warnings   # clean
# determinism: 3 repeated runs of json / jsonl decls / jsonl edges byte-identical
# broken pipe (`... | head -1`) exits 0
```

## 8. Remaining risks / documented limitations

- **Bare-reference resolution is an approximate confidence class** (header +
  `let`/`have`/`intro`/`obtain`/`fun`/`∀` binders and a tactic/keyword stop-list
  filtered; `open` namespaces tracked approximately). `strict_core` (581/400)
  is the high-confidence subset.
- **`open` scoping is approximate** (section-scoped; `renaming`/`hiding`/`from`
  ignored).
- **`where`/`mutual`/`deriving` sub-blocks** remain opaque (lexical extractor).
- **Alpha-normalization is still a heuristic** (let/match/pattern/structure-field
  binders not alpha-renamed; arrow-parenthesized binders are now covered).
- **Digest vs Lean's own statement-digest** is unvalidated against a lake build
  / .olean (highest-risk acceptance criterion).
- **`:= by sorry`** counted in the non-trailing sorry-in-instance subset
  (documented rule choice).
- **CS-13**: `jsonl <FILE> theorems` emits only `Results.*` headlines (documented).

## 9. Files changed (all under this crate)

`src/{lexer,model,parse,closure,digest,json,report,main,lib}.rs`,
`tests/{golden,regression}.rs`, `README.md`, `RESULTS.md`, `FIX-NOTES.md`,
`logs/validation.log`.

## 11. Outside-builder triage (2026-12-30, ob-01 lean-audit-gate)

Source: `outside-builders/CRITIQUE-ROLLUP.md` entry ob-01 and
`outside-builders/lean-audit-gate/FINDINGS.md`; full repro/observed table in
`stage3/review/TRIAGE-OUTSIDE.md`. Version 0.1.1 -> 0.1.2.

| ID | Sev | Status | Change |
|---|---|---|---|
| F3 | High | FIXED | `parse.rs`: when no `Results.*` theorem exists, `headline` falls back to all theorems (files with any `Results.*` keep the exact selection; Challenge goldens for declarations/headline/clauses unchanged). `model.rs`: `Surface::theorem_fqns()`; `lib.rs`: `analyze_surface_with_roots`; `review.rs`/CLI summaries inherit the fallback automatically. |
| F4 | Med | FIXED | `text.rs`: new `contains_prop_codomain` recognizes arrow-to-Prop codomains (`->` and `→`, incl. `∀ … → Prop` and `(A → B) → Prop`), cutting a top-level `where` body and rejecting a top-level `fun`/`=>`; `parse.rs` ORs it with the retained loose `: Prop` rule. |
| F6 | Low | FIXED | `DeclKind::is_prop_carrier()` includes `Inductive` so `inductive … : Prop` agrees with `Decl::prop_valued`; kinds documented. |

### Golden old → new (Challenge.lean)

F4 legitimately adds 3 arrow-codomain predicate declarations:
- line 4904 `abbrev LocalHarmonicAnalysis.LinkedSegments.ClassSubquotientOfProduct : Cl x → List (Cl x) → Prop`
- line 21345 `abbrev GeneralLinearForms.MainStatements₂.LanglandsGroupUniqueness.IsFrobeniusOverRat : Pl ℚ → s.G → Prop`
- line 33578 `def MainClauses.ArithmeticGeometry.Rest.ZerosAndPoles.IsComplete (A : Isob k) : (ℂ → ℂ) → Prop`

Metrics: prop_valued 2,309 -> **2,312** (def 1,814 -> **1,815**, abbrev 13 ->
**15**, structure 464, class 18); closure strict_prop 1,674 -> **1,676**;
loose_prop 1,686 -> **1,688**; review units trusted/all 1,674/2,309 ->
**1,676/2,312**. All other goldens (declaration counts 5,230, headline 29,
clauses 156/232, atoms 278/298, collisions, findings 516/3/643, resolution
stats, strict_core 581/400) unchanged. Golden test comments record the old
values. Tests 114 -> 119.

## 10. Pass-5 defect (CS-14): zero-hash raw strings

Date: 2026-12-29 (pre-publication fix; version 0.1.0 → 0.1.1).

| ID | Status | What changed |
|---|---|---|
| CS-14 (High) | fixed | Zero-hash raw string `r"..."` mis-lexed: `raw_string_hashes` (`src/lexer.rs:182`) returned the `#` count without advancing `self.pos` to the opening quote, while `scan_raw_string` (`src/lexer.rs:114`) assumed `self.pos` was at that quote and did `self.pos += 1`. For `hashes == 0` the closing-quote search matched the opening `"` immediately, yielding `str "r\""` plus a following ident and a string that swallowed the rest of the file. Fix: `raw_string_hashes` now takes `&mut self`, computes the hash count, sets `self.pos = j` (opening quote), and returns the count; the sole caller `next_token` (`src/lexer.rs:273`) is unchanged and the token still starts at `start` (the `r`). The `hashes >= 1` path is unchanged in behavior. `code_mask` / `line_comment_mask` (`src/lexer.rs:365`, raw-string branch at `src/lexer.rs:432`) already positioned their own cursor at the opening quote and were already correct; pinned by `code_mask_zero_hash_raw_string_consistent`. [proved] |

Challenge.lean baseline: the fixture contains no `r"` / `r#"` raw-string opener
(the sole `r"` substring match is `local notation "Qbar"`, a regular string), so
all golden numbers and digests are unchanged; all 9 golden tests pass. [measured]

Tests: +7 lexer unit tests (`raw_strings_zero_hash_lexed`,
`raw_strings_zero_hash_empty`, `raw_strings_zero_hash_stops_at_first_quote`,
`raw_strings_with_hashes_embedded_quote`,
`raw_strings_zero_hash_comment_markers_and_sorry`,
`raw_strings_zero_hash_followed_by_code_lines`,
`code_mask_zero_hash_raw_string_consistent`) and +1 regression test
(`cs14_zero_hash_raw_string_does_not_swallow_code`). Counts: 54 lib + 9 golden +
39 regression + 12 unit = **114 passed** (debug and release). [measured]

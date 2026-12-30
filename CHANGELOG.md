# Changelog

All notable changes to `claim-surface` are recorded here. Format loosely follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); this crate is a Stage-3
release candidate and has not been published. Claims are labelled `[proved]`,
`[measured]`, `[design]`, `[inferred]`, `[unverified]`.

## [0.1.6] - 2026-12-30

### Added
- `tests/corpus_tests.rs`: lexer conformance against the published
  `lexer-conformance-corpus` crate (<https://crates.io/crates/lexer-conformance-corpus>,
  version 0.1.0). It drives this crate's real lexer
  (`claim_surface::lexer::Lexer`) — not a transcription — over the corpus's ten
  curated Lean 4 snippets and compares against the hand-audited expected token
  streams with the corpus's token-diff harness. [proved; `tests/corpus_tests.rs`]
- Dev-dependency `lexer-conformance-corpus = "0.1.0"`. It is used only by the
  test target: `[dependencies]` remains empty, so the library and CLI still ship
  with zero runtime dependencies. [proved; `tests/corpus_tests.rs`]

### Result
- The shipped lexer matches **10 of the 10** corpus snippets. claim-surface
  swallows comments entirely, so it runs under the corpus harness's
  `primitive_no_comments` profile (the harness normalizes only the golden
  side, via explicit named rules — the golden streams are not weakened).
  claim-surface's number scanner accepts `.` inside a numeric literal, so
  fractional numerals such as `3.5` lex as one token and **no deviation has to
  be pinned** for this crate. [proved; `tests/corpus_tests.rs`]

## [0.1.4] - 2026-12-30

### Changed
- Metadata only: add `repository` (GitHub) and `homepage` (crates.io) links; no code changes.

## [0.1.3] - 2026-12-30

### Changed
- Metadata only: added `documentation = "https://docs.rs/claim-surface"` to Cargo.toml so
  docs.rs is linked from crates.io (the 0.1.x crates were published before the
  documentation metadata convention). No code or behaviour change.

## [0.1.2] - 2026-12-30

Outside-builder triage fixes (lean-audit-gate ob-01; F3/F4/F6).

### Fixed

- **F3 generality: `analyze_surface` / `review_units` returned empty closure and
  zero headline clauses on ordinary files.** `surface.headline` now falls back
  to **all theorems** when a file has no `Results.*` theorem; files that have
  any `Results.*` theorem keep the exact `Results.*` selection (Challenge.lean
  goldens for headline/counts unchanged). Added `Surface::theorem_fqns()` and
  `analyze_surface_with_roots(src, &roots)`. [proved; `tests/outside_triage.rs`]
- **F4 prop-valued false negative for arrow codomains.** `contains_prop_codomain`
  (text.rs) recognizes `: Nat -> Prop`, `: Nat → Prop`, `(A → B) → Prop` and
  `∀ … → Prop` codomains while excluding a top-level `where` body and a
  top-level `fun`/`=>` argument (`CoeFun α (fun _ => … → Prop)` stays false).
  The original loose `: Prop`-anywhere rule is retained. [proved]
- **F6 `DeclKind::is_prop_carrier()` now includes `Inductive`**, agreeing with
  `Decl::prop_valued` for `inductive … : Prop`; kinds documented on the method.
  [proved]

### Baselines (fixtures/Challenge.lean — honest old → new)

F4 legitimately flips 3 existing arrow-codomain predicates to Prop-valued:
line 4904 `abbrev …ClassSubquotientOfProduct : Cl x → List (Cl x) → Prop`,
line 21345 `abbrev …IsFrobeniusOverRat : Pl ℚ → s.G → Prop`,
line 33578 `def …IsComplete (A : Isob k) : (ℂ → ℂ) → Prop`.

| Metric | Old | New |
|---|---|---|
| prop_valued | 2,309 | **2,312** |
| prop by kind (def / abbrev / structure / class) | 1,814 / 13 / 464 / 18 | **1,815 / 15 / 464 / 18** |
| closure strict decls / prop | 3,200 / 1,674 | **3,200 / 1,676** (prop 1,674 → **1,676**) |
| closure loose decls / prop | 3,217 / 1,686 | **3,217 / 1,688** |
| closure strict core | 581 / 400 | 581 / 400 (unchanged) |
| review units (trusted / all) | 1,674 / 2,309 | **1,676 / 2,312** |
| declarations, clauses, atoms, collisions, findings, resolution stats | — | unchanged |

All other golden numbers are unchanged. [measured; `tests/golden.rs`]

### Tests

New `tests/outside_triage.rs` (4 tests) and `text.rs::prop_arrow_codomain`
unit test. Total tests 114 → 119 in debug and release. [proved]

## [0.1.1] - 2026-12-29

Lexer correctness fix for zero-hash raw strings (CS-14). No baseline changes on
`fixtures/Challenge.lean` (the fixture contains no raw strings).

### Fixed

- **Zero-hash raw strings (`r"..."`) mis-lexed and swallowed the rest of the
  file** (CS-14). `raw_string_hashes` returned the hash count without advancing
  the lexer cursor to the opening quote, while `scan_raw_string` assumed the
  cursor was already at that quote and skipped one byte; for `hashes == 0` the
  closing-quote search therefore matched the opening `"` immediately, yielding
  `str "r\""` + trailing garbage instead of one `str r"..."` token. The helper
  now advances `self.pos` to the opening quote before scanning. `code_mask` and
  `line_comment_mask` already advanced via their own cursor and are unchanged
  (pinned by a new consistency test). [proved]
- Regression tests added for `r"abc"`, `r""`, embedded-quote termination,
  `r#"..."#`, `r##"..."##`, `/-` + `sorry` inside a zero-hash raw string, and
  following code lines still lexing. Test count 106 → 114. [measured]

## [0.1.0] - 2026-12-30

Stage-3 release candidate after four fix passes and independent re-verification
(G1 READY with Low residuals only; G2 independent numeric/schema/determinism
checks PASS). Publication remains held pending G4 user go.

### Added

- Native deterministic dependency-edge export: `claim-surface jsonl <FILE> edges`
  (schema `claim-surface/edges/v1`), folded from the Stage-4 `trust-frontier`
  prototype: one row per declaration in declaration order, deduplicated edges with
  `occurrences`, strict/loose target lists, ambiguous candidates, and
  per-declaration resolution counts. [proved; G2 s3-05/s3-06]
- Arrow-parenthesized type-binder alpha normalization `(x : T) → P x`; maps-to
  (`↦`) treated as a binder separator, not an intro binder; arrow-binder scope
  bounded at `:=` so statement binders no longer rename proof-body identifiers.
  [measured; CS-R3 / CS-R3-residual-A/B / D1]
- Regression and golden tests grew from 37 to **106** (47 lib + 9 golden + 38
  regression + 12 unit), passing in debug and release. [proved; `logs/validation.log`]

### Fixed

- Lexical/parser defects: phantom block-comment masking (CS-1), lexer UTF-8/EOF
  panics (CS-2), incorrect `'"'` char-literal handling (CS-3), raw-string
  false positives (CS-4), CRLF corrupting FQNs/digests (CS-5), attribute/modifier
  declaration misses (CS-6), trailing-sorry instance false positive (CS-7),
  comment/string vacuity false positives (CS-8, CS-9), comment atoms/edges
  (CS-10), `end A -- comment` namespace leak (CS-11), BOM dropping the first
  declaration (CS-12). [measured]
- Dependency-graph defects: attribute-prefixed declarations silently dropped
  (CS-G1, 128 real declarations recovered), body windows spilling into following
  top-level commands (CS-G2), phantom comment/string edges (CS-G3), non-dotted
  references producing no edges (CS-G4), context-free exact-match shadowing
  (CS-G5), last-segment mislinks (CS-G6), inline comment after `end` corrupting
  the namespace stack (CS-G7), Unicode names dropped/truncated (CS-G8), and
  ambiguity accounting clarified as per-declaration deduplicated (CS-G9).
  [measured]
- Digest/JSON robustness: fresh alpha-name collisions (GPU-CS-1), explicit
  declaration binder alpha stability (GPU-CS-2), JSON parser/serializer
  non-conformance (GPU-CS-3), recursion stack overflow (GPU-CS-4), out-of-i64
  integer literals (CS-R4). [measured]
- Re-verification fixes: apostrophe-prime masking regression (RV-1; clauses
  147 → 156), duplicated edge records/self-header edges (RV-2), bare-identifier
  heuristic over-linking (RV-3), last-segment cross-namespace links (RV-4),
  documentation/accounting corrections (RV-5); ambiguous references with empty
  candidate sets (CS-R1; 16/36 → 3/3), residual self-edges (CS-R2; 10 records /
  11 occurrences → 0), arrow-parenthesized alpha normalization regression and
  proof-scope leaks (CS-R3, residual A/B, D1). [measured]
- Documented-only limits retained for D3 (section `variable` binders), D4
  (`match` pattern binders), D5 (confidence clarity), R1/R2/R-ALPHA alpha
  heuristics, and CS-13 (`jsonl theorems` emits `Results.*` headline only).
  [design]

### Changed

- **Breaking for consumers pinning pre-fix counts/digests** (0.1.0 was never
  published): the extractor was re-baselined. The stale pass-3 note's `jsonl
  decls` digest `cdbef3cf…` is `7019f0ef…` in the final build; `json` =
  `7b0df09a…`, `jsonl edges` = `f546cf65…`. The `edges/v1` export and
  `review-units` rows are additive. [proved; G2 s3-06]
- `open` scoping remains approximate (`renaming`/`hiding`/`from` ignored);
  `where`/`mutual`/`deriving` sub-blocks remain opaque. [design]
- Zero external dependencies and `#![forbid(unsafe_code)]` unchanged. [design]

### Baselines

Old→new on `fixtures/Challenge.lean` (old = pre-fix prototype; evidence G2 s3-04
and FIX-NOTES/RESULTS):

| Metric | Old | New |
|---|---|---|
| named declaration records | 5,076 | 5,230 |
| keyword / anonymous | 5,095 / 19 | 5,230 / 0 |
| Prop-valued declarations | 2,306 | 2,309 (1,814 def / 13 abbrev / 464 structure / 18 class) |
| single-line def…:Prop | ~1,755 (golden approx) | 1,751 |
| top-level clauses / total ∧ | 156 / 232 | 156 / 232 (147 was a pass-1 regression) |
| dotted atoms (union / summed) | 272 / 292 | 278 / 298 |
| short-name dups | 647 | 654 (0 FQN) |
| sorry / in-instance / new_file / vacuity | 516 / 3 / 643 / 0 | 516 / 3 / 643 / 0 |
| closure strict / loose / strict core | 724/443 · 1,681/789 · — | 3,200/1,674 · 3,217/1,686 · 581/400 |
| ambiguous tokens (dedup / raw) | 4,530 / — | 3 / 3 |
| resolution exact / suffix / last_seg / bare / at_ref / external | 2,605 / 1,123 / 2,262 / — / — / 6,157 | 2,593 / 200 / 1 / 10,717 / 11 / 12,536 |
| review units (trusted / all) | 443 / 2,306 | 1,674 / 2,309 |
| edges (records / occurrences / self) | — | 13,522 / 19,302 / 0 |
| tests | 37 | 106 |

### Limitations

See `README.md` Limits and `docs/STAGE3-NOTES.md` Known limitations: bare-reference
resolution is approximate (strict-core 581/400 is the high-confidence subset);
alpha normalization is heuristic (tactic proof binders, nested-inner binders
after an arrow, and a `∀` binder used after a top-level arrow are left literal —
false non-equality only); digest semantics are not validated against lake/.olean
[unverified]; this crate emits evidence and review units, never a fidelity or
proof-truth verdict.

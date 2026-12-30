//! Conformance integration: run claim-surface's REAL lexer against the
//! published `lexer-conformance-corpus` golden corpus.
//!
//! The corpus (crates.io: `lexer-conformance-corpus`) ships ten curated Lean 4
//! snippets with hand-audited expected token streams, plus a token-diff
//! conformance harness (`lexer_conformance_corpus::harness`) with explicit,
//! named normalization profiles.
//!
//! Unlike the corpus crate's own in-crate integration tests (which use
//! read-only transcriptions of each project lexer), this file drives the
//! actual `claim_surface::lexer::Lexer`. Nothing here is transcribed: the
//! tokens compared are the ones the shipped extractor produces.
//!
//! Profile: `primitive_no_comments` — claim-surface emits single-character
//! punctuation, does not classify keywords, and swallows comments entirely
//! (they are never tokens). The harness normalizes the golden side
//! accordingly (collapse_keywords, split_hash_commands, ungroup_attrs,
//! split_symbols, drop_comments).
//!
//! Unlike lean-trust-scan, claim-surface's number scanner accepts `.` inside
//! a numeric literal, so fractional numerals such as `3.5` lex as one token
//! and no deviation has to be pinned for this crate.

use claim_surface::lexer::{Lexer, TokKind};
use lexer_conformance_corpus::harness::{self, LexerAdapter, Profile, Token};
use lexer_conformance_corpus::Kind;

/// Adapts claim-surface's real lexer to the corpus harness.
struct ClaimSurfaceAdapter;

impl LexerAdapter for ClaimSurfaceAdapter {
    fn tokenize(&mut self, src: &str) -> Vec<Token> {
        let mut lexer = Lexer::new(src);
        let mut out: Vec<Token> = Vec::new();
        loop {
            let t = lexer.next_token();
            if t.kind == TokKind::Eof {
                break;
            }
            let kind = match t.kind {
                TokKind::Ident => Kind::Ident,
                TokKind::Number => Kind::Num,
                TokKind::Str => Kind::Str,
                TokKind::Char => Kind::Char,
                TokKind::Symbol => Kind::Sym,
                // Eof is handled above; unreachable.
                TokKind::Eof => continue,
            };
            out.push((kind, t.text.to_string()));
        }
        out
    }
}

fn run_corpus() -> harness::Summary {
    let mut adapter = ClaimSurfaceAdapter;
    harness::run_all(
        &mut adapter,
        &Profile::primitive_no_comments("claim-surface"),
    )
}

#[test]
fn corpus_snippets_are_all_discovered() {
    assert_eq!(lexer_conformance_corpus::corpus::len(), 10);
    assert!(!lexer_conformance_corpus::corpus::is_empty());
}

#[test]
fn claim_surface_lexer_matches_corpus() {
    let summary = run_corpus();

    assert_eq!(summary.total, 10);
    assert!(
        summary.is_all_passed(),
        "expected all 10 snippets to pass; claim-surface swallows comments \
         (primitive_no_comments) and supports fractional numerals, so no \
         deviation is expected\n{}",
        summary.render()
    );
}

#[test]
fn claim_surface_extract_handles_corpus_snippets() {
    // End-to-end: every corpus snippet is also consumable by the shipped
    // extractor's real pipeline, not just by the lexer. The corpus snippets
    // contain `sorry`, `axiom` and `unsafe`, so the extractor must report
    // them rather than crash or silently drop them.
    for snippet in lexer_conformance_corpus::corpus::snippets() {
        let surface = claim_surface::extract(snippet.source);
        // Every declared theorem must carry a non-empty FQN.
        for thm in &surface.theorems {
            assert!(
                !thm.fqn.is_empty(),
                "theorem without FQN in {}",
                snippet.name
            );
        }
        // The snippet named "08_tactics_sorry.lean" contains `sorry`; the
        // extractor must count at least one sorry site there.
        if snippet.name == "08_tactics_sorry.lean" {
            assert!(
                surface.counts.sorry_sites >= 1,
                "expected at least one sorry site in {}, got {}",
                snippet.name,
                surface.counts.sorry_sites
            );
        }
    }
}

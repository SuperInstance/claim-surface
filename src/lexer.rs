//! A hand-written, dependency-free lexer for a (useful) subset of Lean 4.
//!
//! Handles: nested block comments (/- ... -/), doc comments (/-- and /-!,
//! which are block comments closed by -/), line comments (--), string literals
//! with escapes, raw strings (r#"..."#), char literals ('x', '\n', '\u{...}'),
//! identifiers (ASCII + Unicode letters/digits/subscripts + prime '), numbers,
//! and symbols. This is exactly the piece that a regex scanner gets wrong (a
//! "sorry" inside a comment or string must not count), so we lex instead of
//! regexing.
//!
//! Limits (documented, see README): interpolated strings s!"...{...}..." are
//! scanned as a single string; raw-string terminators are matched by the exact
//! quote + #+ sequence (nested quote+hash subtleties are not modeled).

/// Token kinds the lexer emits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokKind {
    Ident,
    Symbol,
    Number,
    Str,
    Char,
    Eof,
}

#[derive(Debug, Clone, Copy)]
pub struct Token<'a> {
    pub kind: TokKind,
    pub text: &'a str,
    pub start: usize,
}

impl<'a> Token<'a> {
    pub fn is_ident(&self) -> bool {
        self.kind == TokKind::Ident
    }
    pub fn is_ident_eq(&self, s: &str) -> bool {
        self.kind == TokKind::Ident && self.text == s
    }
}

pub struct Lexer<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Lexer<'a> {
    pub fn new(src: &'a str) -> Self {
        Lexer {
            src,
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }
    fn starts_with(&self, s: &str) -> bool {
        self.src[self.pos..].starts_with(s)
    }

    fn bump(&mut self) {
        // advance one char (UTF-8 safe); never panics on a boundary
        if self.pos >= self.src.len() {
            return;
        }
        let c = self.src[self.pos..].chars().next().unwrap_or(' ');
        self.pos += c.len_utf8();
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if b == b' ' || b == b'\t' || b == b'\n' || b == b'\r' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn skip_line_comment(&mut self) {
        while let Some(b) = self.peek() {
            if b == b'\n' {
                break;
            }
            self.pos += 1;
        }
    }

    fn skip_block_comment(&mut self) {
        // assumes pos is just after "/-"
        let mut depth = 1usize;
        while self.pos < self.bytes.len() {
            if self.starts_with("/-") {
                depth += 1;
                self.pos += 2;
            } else if self.starts_with("-/") {
                depth -= 1;
                self.pos += 2;
                if depth == 0 {
                    return;
                }
            } else {
                self.bump();
            }
        }
    }

    /// Scan a raw string whose opening quote is at `self.pos` (immediately
    /// after `r` and any `#` prefix). `hashes` is the number of `#` in the
    /// prefix. Returns the token.
    fn scan_raw_string(&mut self, start: usize, hashes: usize) -> Token<'a> {
        // self.pos is at the opening '"'
        self.pos += 1;
        let mut close = String::from("\"");
        for _ in 0..hashes {
            close.push('#');
        }
        let close_bytes = close.as_bytes();
        while self.pos < self.bytes.len() {
            if self.bytes[self.pos..].starts_with(close_bytes) {
                self.pos += close_bytes.len();
                break;
            }
            self.bump();
        }
        Token {
            kind: TokKind::Str,
            text: &self.src[start..self.pos],
            start,
        }
    }

    /// Scan a char literal whose opening ' is at self.pos. Returns the token,
    /// or None if it does not look like a well-formed char literal (in which
    /// case the caller treats the ' as a symbol). Rewinds on failure.
    fn scan_char(&mut self, start: usize) -> Option<Token<'a>> {
        self.pos += 1; // opening '
        if self.pos >= self.bytes.len() {
            self.pos = start;
            return None;
        }
        if self.peek() == Some(b'\\') {
            self.pos += 1; // backslash
            if self.pos >= self.bytes.len() {
                self.pos = start;
                return None;
            }
            if self.starts_with("u{") {
                self.pos += 2;
                while self.pos < self.bytes.len() && self.peek() != Some(b'}') {
                    self.bump();
                }
                if self.pos >= self.bytes.len() {
                    self.pos = start;
                    return None;
                }
                self.pos += 1; // closing }
            } else {
                self.bump(); // escaped char
            }
        } else {
            self.bump(); // single char
        }
        if self.pos < self.bytes.len() && self.peek() == Some(b'\'') {
            self.pos += 1; // closing '
            return Some(Token {
                kind: TokKind::Char,
                text: &self.src[start..self.pos],
                start,
            });
        }
        self.pos = start;
        None
    }

    /// Whether a raw-string opener `r` + `#*` + `"` starts at self.pos. If so,
    /// advances `self.pos` to the opening `"` (as `scan_raw_string` expects)
    /// and returns the number of `#` (0..). Otherwise None (pos unchanged).
    fn raw_string_hashes(&mut self) -> Option<usize> {
        let mut j = self.pos + 1;
        while j < self.bytes.len() && self.bytes[j] == b'#' {
            j += 1;
        }
        if j < self.bytes.len() && self.bytes[j] == b'"' {
            let hashes = j - (self.pos + 1);
            self.pos = j;
            Some(hashes)
        } else {
            None
        }
    }

    /// Scan the next token. Comments are skipped silently.
    pub fn next_token(&mut self) -> Token<'a> {
        loop {
            self.skip_ws();
            let start = self.pos;
            match self.peek() {
                None => {
                    return Token {
                        kind: TokKind::Eof,
                        text: &self.src[self.pos..],
                        start,
                    };
                }
                Some(b'-') => {
                    if self.starts_with("/-") {
                        self.pos += 2;
                        self.skip_block_comment();
                        continue;
                    }
                    if self.starts_with("--") {
                        self.pos += 2;
                        self.skip_line_comment();
                        continue;
                    }
                    self.bump();
                    return Token {
                        kind: TokKind::Symbol,
                        text: &self.src[start..self.pos],
                        start,
                    };
                }
                Some(b'/') => {
                    if self.starts_with("/-") {
                        self.pos += 2;
                        self.skip_block_comment();
                        continue;
                    }
                    self.bump();
                    return Token {
                        kind: TokKind::Symbol,
                        text: &self.src[start..self.pos],
                        start,
                    };
                }
                Some(b'"') => {
                    self.pos += 1;
                    while self.pos < self.bytes.len() {
                        let b = self.peek().unwrap();
                        if b == b'\\' {
                            self.pos += 1; // consume backslash
                            self.bump(); // consume escaped char (UTF-8 safe)
                        } else if b == b'"' {
                            self.pos += 1;
                            break;
                        } else {
                            self.bump();
                        }
                    }
                    return Token {
                        kind: TokKind::Str,
                        text: &self.src[start..self.pos],
                        start,
                    };
                }
                Some(b'\'') => {
                    if let Some(tok) = self.scan_char(start) {
                        return tok;
                    }
                    // not a well-formed char literal: a standalone prime symbol
                    self.bump();
                    return Token {
                        kind: TokKind::Symbol,
                        text: &self.src[start..self.pos],
                        start,
                    };
                }
                Some(b'r') => {
                    if let Some(hashes) = self.raw_string_hashes() {
                        return self.scan_raw_string(start, hashes);
                    }
                    let c = self.src[self.pos..].chars().next().unwrap();
                    if is_ident_start(c) {
                        self.bump();
                        while self.pos < self.bytes.len() {
                            let c2 = self.src[self.pos..].chars().next().unwrap();
                            if is_ident_continue(c2) {
                                self.pos += c2.len_utf8();
                            } else {
                                break;
                            }
                        }
                        return Token {
                            kind: TokKind::Ident,
                            text: &self.src[start..self.pos],
                            start,
                        };
                    }
                    self.bump();
                    return Token {
                        kind: TokKind::Symbol,
                        text: &self.src[start..self.pos],
                        start,
                    };
                }
                Some(_) => {
                    let c = self.src[self.pos..].chars().next().unwrap();
                    if is_ident_start(c) {
                        self.pos += c.len_utf8();
                        while self.pos < self.bytes.len() {
                            let c2 = self.src[self.pos..].chars().next().unwrap();
                            if is_ident_continue(c2) {
                                self.pos += c2.len_utf8();
                            } else {
                                break;
                            }
                        }
                        return Token {
                            kind: TokKind::Ident,
                            text: &self.src[start..self.pos],
                            start,
                        };
                    }
                    if c.is_ascii_digit() {
                        self.pos += 1;
                        while self.pos < self.bytes.len() {
                            let c2 = self.src[self.pos..].chars().next().unwrap();
                            if c2.is_alphanumeric() || c2 == '.' || c2 == '_' || c2 == '\'' {
                                self.pos += c2.len_utf8();
                            } else {
                                break;
                            }
                        }
                        return Token {
                            kind: TokKind::Number,
                            text: &self.src[start..self.pos],
                            start,
                        };
                    }
                    // symbol (single char; multi-byte Unicode symbol handled by bump)
                    self.bump();
                    return Token {
                        kind: TokKind::Symbol,
                        text: &self.src[start..self.pos],
                        start,
                    };
                }
            }
        }
    }

    /// Collect all non-comment tokens until EOF.
    pub fn collect(mut self) -> Vec<Token<'a>> {
        let mut out = Vec::new();
        loop {
            let t = self.next_token();
            let done = t.kind == TokKind::Eof;
            out.push(t);
            if done {
                break;
            }
        }
        out
    }
}

/// Returns a byte-mask of the source: `true` at byte `i` means byte `i` is code
/// (not inside a block/line/doc comment, a string, a raw string, or a char
/// literal). Used to strip comments/strings before the raw text scanners and to
/// build the line-comment mask.
pub fn code_mask(src: &str) -> Vec<bool> {
    let b = src.as_bytes();
    let n = b.len();
    let mut mask = vec![true; n];
    let mut i = 0usize;
    while i < n {
        // block comment (also covers doc comments /-- and /-!)
        if b[i] == b'/' && b.get(i + 1) == Some(&b'-') {
            mask[i] = false;
            mask[i + 1] = false;
            i += 2;
            let mut depth = 1usize;
            while i < n {
                if b[i] == b'/' && b.get(i + 1) == Some(&b'-') {
                    mask[i] = false;
                    mask[i + 1] = false;
                    depth += 1;
                    i += 2;
                } else if b[i] == b'-' && b.get(i + 1) == Some(&b'/') {
                    mask[i] = false;
                    mask[i + 1] = false;
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    mask[i] = false;
                    i += 1;
                }
            }
            continue;
        }
        // line comment
        if b[i] == b'-' && b.get(i + 1) == Some(&b'-') {
            mask[i] = false;
            mask[i + 1] = false;
            i += 2;
            while i < n && b[i] != b'\n' {
                mask[i] = false;
                i += 1;
            }
            continue;
        }
        // string literal
        if b[i] == b'"' {
            mask[i] = false;
            i += 1;
            while i < n {
                if b[i] == b'\\' {
                    mask[i] = false;
                    i += 1;
                    if i < n {
                        mask[i] = false;
                        i += char_len_at(src, i);
                    }
                } else if b[i] == b'"' {
                    mask[i] = false;
                    i += 1;
                    break;
                } else {
                    mask[i] = false;
                    i += 1;
                }
            }
            continue;
        }
        // raw string: r + #* + "
        if b[i] == b'r' && i + 1 < n && (b[i + 1] == b'#' || b[i + 1] == b'"') {
            let mut j = i + 1;
            while j < n && b[j] == b'#' {
                j += 1;
            }
            if j < n && b[j] == b'"' {
                let hashes = j - (i + 1);
                for m in mask.iter_mut().take(j + 1).skip(i) {
                    *m = false;
                }
                let mut term = String::from("\"");
                for _ in 0..hashes {
                    term.push('#');
                }
                let tb = term.as_bytes();
                let mut k = j + 1;
                while k < n {
                    if b[k..].starts_with(tb) {
                        for x in 0..tb.len() {
                            mask[k + x] = false;
                        }
                        k += tb.len();
                        break;
                    } else {
                        mask[k] = false;
                        k += 1;
                    }
                }
                i = k;
                continue;
            }
        }
        // char literal (only when it is a well-formed literal, mirroring
        // Lexer::scan_char; an apostrophe after an identifier-continue char is
        // a prime and stays code).
        if b[i] == b'\'' {
            if prev_char_is_ident_continue(src, i) {
                // prime suffix on an identifier (e.g. s', rec') — code
                i += 1;
                continue;
            }
            if let Some(end) = char_literal_end(src, i) {
                for m in mask.iter_mut().take(end).skip(i) {
                    *m = false;
                }
                i = end;
                continue;
            }
            // standalone apostrophe (transpose/prime operator) — code
            i += 1;
            continue;
        }
        i += 1;
    }
    mask
}

/// Length in bytes of the UTF-8 char at `i` (assumes `i` is a char boundary).
fn char_len_at(src: &str, i: usize) -> usize {
    src[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1)
}

/// Whether the char immediately before byte `i` is an identifier-continue char
/// (so an apostrophe at `i` is a prime suffix, not a char-literal opener).
fn prev_char_is_ident_continue(src: &str, i: usize) -> bool {
    if i == 0 {
        return false;
    }
    matches!(src[..i].chars().next_back(), Some(c) if is_ident_continue(c))
}

/// If the `'` at byte `i` opens a well-formed char literal (a single char or an
/// escape, then a closing `'`), return the byte offset just past the closing
/// quote; otherwise None.
fn char_literal_end(src: &str, i: usize) -> Option<usize> {
    let b = src.as_bytes();
    let n = b.len();
    let mut j = i + 1;
    if j >= n {
        return None;
    }
    if b[j] == b'\\' {
        j += 1;
        if j >= n {
            return None;
        }
        if b[j] == b'u' && j + 1 < n && b[j + 1] == b'{' {
            j += 2;
            while j < n && b[j] != b'}' {
                j += 1;
            }
            if j >= n {
                return None;
            }
            j += 1; // closing }
        } else {
            j += char_len_at(src, j);
        }
    } else {
        j += char_len_at(src, j);
    }
    if j < n && b[j] == b'\'' {
        Some(j + 1)
    } else {
        None
    }
}

/// For each line (0-based index into a split('\n') result), whether the line's
/// column 0 is inside a (nested) block comment. Derived from the real code mask
/// so that a `/-` inside a line comment, string, or raw string cannot mask the
/// rest of the file.
pub fn line_comment_mask(src: &str, nlines: usize) -> Vec<bool> {
    let mask = code_mask(src);
    let b = src.as_bytes();
    let mut out = vec![false; nlines];
    let mut line = 0usize;
    let mut i = 0usize;
    while i < b.len() && line < nlines {
        out[line] = !mask[i];
        while i < b.len() && b[i] != b'\n' {
            i += 1;
        }
        if i < b.len() {
            i += 1;
        }
        line += 1;
    }
    out
}

/// Identifier start: Unicode letter or underscore.
fn is_ident_start(c: char) -> bool {
    c == '_' || c.is_alphabetic()
}

/// Identifier continue: letter, digit, subscript/superscript (via is_numeric),
/// underscore, or prime (Lean allows '). Note is_alphanumeric() already covers
/// Nd/Nl/No (including subscripts like \u{2082}), which is why Unicode
/// identifiers such as B\u{2082} lex as a single token.
fn is_ident_continue(c: char) -> bool {
    c == '_' || c == '\'' || c.is_alphanumeric()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn idents(src: &str) -> Vec<&str> {
        Lexer::new(src)
            .collect()
            .into_iter()
            .filter(|t| t.is_ident())
            .map(|t| t.text)
            .collect()
    }

    #[test]
    fn comments_and_strings_not_identifiers() {
        let src = "-- sorry def\n\ndef realDef : Prop := True /- nested /- inner -/ outer -/\n\n\"sorry in string def\" \n\n";
        let ids = idents(src);
        assert!(!ids.contains(&"sorry"));
        assert_eq!(ids.iter().filter(|s| **s == "def").count(), 1);
    }

    #[test]
    fn prime_is_part_of_identifier() {
        let ids = idents("def rec' : Prop := x' = y'");
        assert_eq!(ids, vec!["def", "rec'", "Prop", "x'", "y'"]);
    }

    #[test]
    fn unicode_identifiers() {
        let ids = idents("def 𝓞 : Type := \u{1D4E9}");
        assert!(ids.contains(&"𝓞"));
    }

    #[test]
    fn unicode_subscript_identifier() {
        // B₂ is a single identifier (subscript is numeric).
        let ids = idents("def B₂ : Prop := N.B₂");
        assert!(ids.contains(&"B₂"));
        assert!(ids.contains(&"N"));
    }

    #[test]
    fn symbols_are_single_chars() {
        let src = ":=\u{2227}\u{2192}";
        let toks = Lexer::new(src).collect();
        let syms: Vec<&str> = toks
            .iter()
            .filter(|t| t.kind == TokKind::Symbol)
            .map(|t| t.text)
            .collect();
        assert_eq!(syms, vec![":", "=", "\u{2227}", "\u{2192}"]);
    }

    #[test]
    fn utf8_escape_and_trailing_backslash_do_not_panic() {
        // CS-2: valid UTF-8 char after a backslash, and a trailing backslash at EOF.
        let _ = Lexer::new("def s : String := \"\\é\"").collect();
        let _ = Lexer::new("def s : String := \"abc\\").collect();
    }

    #[test]
    fn char_literals_lexed() {
        let toks = Lexer::new("'\"' '\'' '/' 'λ' '\n'").collect();
        let chars: Vec<&str> = toks
            .iter()
            .filter(|t| t.kind == TokKind::Char)
            .map(|t| t.text)
            .collect();
        assert_eq!(chars, vec!["'\"'", "'\''", "'/'", "'λ'", "'\n'"]);
    }

    #[test]
    fn raw_strings_lexed() {
        let toks = Lexer::new("r#\"a \" quote then sorry\"#").collect();
        let strs: Vec<&str> = toks
            .iter()
            .filter(|t| t.kind == TokKind::Str)
            .map(|t| t.text)
            .collect();
        assert_eq!(strs, vec!["r#\"a \" quote then sorry\"#"]);
        // raw string with two hashes
        let toks2 = Lexer::new("r##\"a \"# b\"##").collect();
        let strs2: Vec<&str> = toks2
            .iter()
            .filter(|t| t.kind == TokKind::Str)
            .map(|t| t.text)
            .collect();
        assert_eq!(strs2, vec!["r##\"a \"# b\"##"]);
    }

    #[test]
    fn raw_strings_zero_hash_lexed() {
        // CS-14: zero-hash raw strings must be a single Str token starting at r.
        let src = "r\"abc\" + 1";
        let toks = Lexer::new(src).collect();
        assert_eq!(toks.len(), 4);
        assert_eq!(toks[0].kind, TokKind::Str);
        assert_eq!(toks[0].text, "r\"abc\"");
        assert_eq!(toks[0].start, 0);
        assert_eq!(toks[1].kind, TokKind::Symbol);
        assert_eq!(toks[1].text, "+");
        assert_eq!(toks[1].start, 7);
        assert_eq!(toks[2].kind, TokKind::Number);
        assert_eq!(toks[2].text, "1");
        assert_eq!(toks[2].start, 9);
        assert_eq!(toks[3].kind, TokKind::Eof);
    }

    #[test]
    fn raw_strings_zero_hash_empty() {
        let toks = Lexer::new("r\"\"x").collect();
        assert_eq!(toks.len(), 3);
        assert_eq!(toks[0].kind, TokKind::Str);
        assert_eq!(toks[0].text, "r\"\"");
        assert_eq!(toks[0].start, 0);
        assert_eq!(toks[1].kind, TokKind::Ident);
        assert_eq!(toks[1].text, "x");
        assert_eq!(toks[1].start, 3);
    }

    #[test]
    fn raw_strings_zero_hash_stops_at_first_quote() {
        // Zero-hash raw strings have no embedded quotes: the first `"` closes
        // the literal, so the following identifier still lexes as code.
        let src = "r\"a \" b";
        let toks = Lexer::new(src).collect();
        assert_eq!(toks.len(), 3);
        assert_eq!(toks[0].kind, TokKind::Str);
        assert_eq!(toks[0].text, "r\"a \"");
        assert_eq!(toks[0].start, 0);
        assert_eq!(toks[1].kind, TokKind::Ident);
        assert_eq!(toks[1].text, "b");
        assert_eq!(toks[1].start, 6);
    }

    #[test]
    fn raw_strings_with_hashes_embedded_quote() {
        let toks = Lexer::new("r#\"a \" b\"# r##\"c \"# d\"##").collect();
        let strs: Vec<(&str, usize)> = toks
            .iter()
            .filter(|t| t.kind == TokKind::Str)
            .map(|t| (t.text, t.start))
            .collect();
        assert_eq!(strs, vec![("r#\"a \" b\"#", 0), ("r##\"c \"# d\"##", 11)]);
    }

    #[test]
    fn raw_strings_zero_hash_comment_markers_and_sorry() {
        // `/-` and `sorry` inside a zero-hash raw string are string content,
        // and the `"` after them closes the token so later code still lexes.
        let src = "def s : String := r\"/- sorry\"\ndef y := 1\n";
        let toks = Lexer::new(src).collect();
        let strs: Vec<(&str, usize)> = toks
            .iter()
            .filter(|t| t.kind == TokKind::Str)
            .map(|t| (t.text, t.start))
            .collect();
        assert_eq!(strs, vec![("r\"/- sorry\"", 18)]);
        assert!(
            !toks.iter().any(|t| t.is_ident_eq("sorry")),
            "sorry inside raw string must not lex as an identifier"
        );
        let idents: Vec<&str> = toks
            .iter()
            .filter(|t| t.is_ident())
            .map(|t| t.text)
            .collect();
        assert_eq!(idents, vec!["def", "s", "String", "def", "y"]);
        let ys = toks.iter().find(|t| t.is_ident_eq("y")).unwrap();
        assert_eq!(ys.start, 34);
    }

    #[test]
    fn raw_strings_zero_hash_followed_by_code_lines() {
        // CS-14 end-to-end at the token layer: a zero-hash raw string on its
        // own line must not swallow following declarations.
        let src = "def s : String := r\"abc\"\ndef y := 1\ntheorem t : True := sorry\n";
        let toks = Lexer::new(src).collect();
        let strs: Vec<&str> = toks
            .iter()
            .filter(|t| t.kind == TokKind::Str)
            .map(|t| t.text)
            .collect();
        assert_eq!(strs, vec!["r\"abc\""]);
        let def_count = toks.iter().filter(|t| t.is_ident_eq("def")).count();
        assert_eq!(def_count, 2);
        assert!(toks.iter().any(|t| t.is_ident_eq("theorem")));
        let sorry = toks.iter().find(|t| t.is_ident_eq("sorry")).unwrap();
        assert_eq!(sorry.start, src.find("sorry").unwrap());
    }

    #[test]
    fn code_mask_zero_hash_raw_string_consistent() {
        // code_mask/line_comment_mask already advanced to the opening quote via
        // its own cursor; keep the two paths pinned to the same zero-hash rule.
        let src =
            "def s : String := r\"/- sorry\"\ndef good : Prop := True\ntheorem t : Prop := good\n";
        let mask = line_comment_mask(src, 3);
        assert_eq!(mask, vec![false, false, false]);
        let m = code_mask("def s : String := r\"abc\"\ndef y := 1\n");
        let raw_start = "def s : String := ".len();
        for off in 0.."r\"abc\"".len() {
            assert!(
                !m[raw_start + off],
                "raw-string byte {} should be masked",
                off
            );
        }
        // the following code bytes stay code
        let after = raw_start + "r\"abc\"".len() + 1;
        assert!(m[after]);
    }

    #[test]
    fn code_mask_line_comment_with_slash() {
        // CS-1: a line comment mentioning /- must not mask following lines.
        // CS-1: the key property is that lines AFTER the line comment are
        // not masked (the /- in the comment must not leak).
        let src =
            "-- note about /- block comments\ndef good : Prop := True\ntheorem t : Prop := good\n";
        let mask = line_comment_mask(src, 3);
        assert_eq!(mask, vec![true, false, false]);
    }

    #[test]
    fn code_mask_string_with_slash() {
        let src = "def s : String := \"/-\"\ndef good : Prop := True\ntheorem t : Prop := good\n";
        let mask = line_comment_mask(src, 3);
        assert_eq!(mask, vec![false, false, false]);
    }

    #[test]
    fn code_mask_raw_string_with_slash() {
        let src = "def s : String := r#\"not a comment: /- sorry\"#\ndef good : Prop := True\ntheorem t : Prop := good\n";
        let mask = line_comment_mask(src, 3);
        assert_eq!(mask, vec![false, false, false]);
    }

    #[test]
    fn code_mask_real_block_comment() {
        let src = "/- block\ncomment -/\ndef good : Prop := True\n";
        let mask = line_comment_mask(src, 3);
        // line 0 is the comment opener, line 1 is inside, line 2 is outside.
        assert_eq!(mask, vec![true, true, false]);
    }

    #[test]
    fn code_mask_excludes_string_contents() {
        let mask = code_mask("def a := \": Prop := True\"");
        // the bytes inside the string are not code
        assert!(mask[8]); // 'd' of def is code
        assert!(!mask[10]); // '"' opens string, non-code
        assert!(!mask[11]); // ':' inside string, non-code
    }

    #[test]
    fn code_mask_prime_is_not_char_literal() {
        // RV-1: an apostrophe after an identifier is a prime; it and the next
        // byte (here a closing paren) must stay code.
        let mask = code_mask("s')");
        assert!(mask[0]); // 's'
        assert!(mask[1]); // prime
        assert!(mask[2]); // ')'
                          // but a well-formed char literal is masked
        let mask2 = code_mask("x 'a' y");
        assert!(!mask2[2]); // opening '
        assert!(!mask2[3]); // 'a'
        assert!(!mask2[4]); // closing '
    }
}

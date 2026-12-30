//! The claim-surface extractor: turns Lean source text into a Surface
//! (declarations, theorems, collisions, findings, counts).
//!
//! Counting rules (corrected):
//!   * declaration records are line-anchored (column 0) with optional
//!     modifiers and leading `@[...]` attributes;
//!   * namespaces / sections / ends are tracked to build FQNs (comments after
//!     the keyword are ignored);
//!   * a declaration body ends at the next top-level command (not at the next
//!     declaration), so trailing commands cannot leak into a body;
//!   * a declaration is "Prop-valued" iff its text before the first := contains
//!     ": Prop" (word-bounded), evaluated on a comment/string-masked copy;
//!   * top-level clauses = depth-0 conjunctions + 1; atoms are lexer-extracted
//!     dotted identifiers (Unicode, comment/string-free).

use std::collections::HashMap;

use crate::lexer::{code_mask, line_comment_mask, Lexer, TokKind};
use crate::model::*;
use crate::text::*;

const MODIFIERS: [&str; 10] = [
    "noncomputable",
    "private",
    "protected",
    "partial",
    "unsafe",
    "scoped",
    "local",
    "nonrec",
    "irreducible",
    "meta",
];

const KEYWORDS: [(&str, DeclKind); 10] = [
    ("def", DeclKind::Def),
    ("abbrev", DeclKind::Abbrev),
    ("structure", DeclKind::Structure),
    ("inductive", DeclKind::Inductive),
    ("class", DeclKind::Class),
    ("theorem", DeclKind::Theorem),
    ("lemma", DeclKind::Lemma),
    ("instance", DeclKind::Instance),
    ("opaque", DeclKind::Opaque),
    ("axiom", DeclKind::Axiom),
];

/// Other top-level command keywords that terminate a declaration body window.
const COMMAND_KEYWORDS: [&str; 17] = [
    "open",
    "attribute",
    "set_option",
    "variable",
    "variables",
    "universe",
    "universes",
    "example",
    "macro",
    "elab",
    "syntax",
    "notation",
    "infix",
    "prefix",
    "postfix",
    "mutual",
    "scoped",
];

/// Well-known Mathlib / Lean core short names used by the demo "shadowed by
/// external" check. This is a minimal, explicitly documented sample table, not
/// a full Mathlib symbol index.
pub const KNOWN_EXTERNAL_NAMES: &[(&str, &str)] =
    &[("RiemannHypothesis", "_root_.RiemannHypothesis (Mathlib)")];

#[derive(Clone)]
enum Frame {
    Ns(String),
    Sec(Option<String>),
}

impl Frame {
    fn name(&self) -> Option<&str> {
        match self {
            Frame::Ns(n) => Some(n),
            Frame::Sec(o) => o.as_deref(),
        }
    }
}

fn is_ws_byte(b: u8) -> bool {
    b == b' ' || b == b'\t' || b == b'\r'
}

fn is_ws_char(c: char) -> bool {
    c == ' ' || c == '\t' || c == '\r'
}

/// Remove comment and string content from a line (headers never contain
/// strings, but this is harmless). Returns a new owned string of code bytes.
fn strip_comments_from_line(line: &str) -> String {
    let mask = code_mask(line);
    let mut out = String::with_capacity(line.len());
    for (i, c) in line.char_indices() {
        if mask[i] {
            out.push(c);
        }
    }
    out
}

/// Skip a balanced bracket group starting at `open_pos` (the open bracket),
/// handling nesting and string literals. Returns the byte offset just after the
/// matching close bracket (or the line length if unterminated).
fn skip_bracket_group(line: &str, open_pos: usize, open: u8, close: u8) -> usize {
    let b = line.as_bytes();
    let n = b.len();
    let mut depth = 1usize;
    let mut i = open_pos + 1;
    while i < n {
        match b[i] {
            c if c == open => {
                depth += 1;
                i += 1;
            }
            c if c == close => {
                depth -= 1;
                i += 1;
                if depth == 0 {
                    return i;
                }
            }
            b'"' => {
                i += 1;
                while i < n && b[i] != b'"' {
                    if b[i] == b'\\' {
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                if i < n {
                    i += 1;
                }
            }
            _ => {
                i += 1;
            }
        }
    }
    n
}

/// Skip leading `@[...]` attribute groups (and the whitespace between them).
/// Returns the byte offset just past them (0 if the line does not start with an
/// attribute).
fn skip_attr_groups(line: &str) -> usize {
    let b = line.as_bytes();
    let n = b.len();
    let mut i = 0usize;
    loop {
        if b.get(i) == Some(&b'@') && b.get(i + 1) == Some(&b'[') {
            i = skip_bracket_group(line, i + 1, b'[', b']');
            while i < n && is_ws_byte(b[i]) {
                i += 1;
            }
            continue;
        }
        break;
    }
    i
}

/// Match (modifiers*)(keyword)(ws+) on a string whose leading attributes have
/// already been stripped. Returns the keyword kind and the byte offset just
/// after the keyword's trailing whitespace (name start), relative to `rest`.
fn match_decl_keyword(rest: &str) -> Option<(DeclKind, usize)> {
    let b = rest.as_bytes();
    let n = b.len();
    let mut i = 0usize;
    loop {
        let mut advanced = false;
        for m in MODIFIERS {
            if rest[i..].starts_with(m) {
                let after = i + m.len();
                if after < n && is_ws_byte(b[after]) {
                    let mut j = after;
                    while j < n && is_ws_byte(b[j]) {
                        j += 1;
                    }
                    i = j;
                    advanced = true;
                    break;
                }
            }
        }
        if !advanced {
            break;
        }
    }
    for (kw, kind) in KEYWORDS {
        if rest[i..].starts_with(kw) {
            let after = i + kw.len();
            if after < n && is_ws_byte(b[after]) {
                let mut j = after;
                while j < n && is_ws_byte(b[j]) {
                    j += 1;
                }
                return Some((kind, j));
            }
        }
    }
    None
}

/// Match (attrs)(modifiers*)(keyword)(ws+) at column 0. Returns the keyword
/// kind and the byte offset just after the keyword's trailing whitespace
/// (name start), relative to the original line.
fn match_decl_head(line: &str) -> Option<(DeclKind, usize)> {
    let off = skip_attr_groups(line);
    let rest = &line[off..];
    match_decl_keyword(rest).map(|(kind, rel)| (kind, off + rel))
}

fn match_namespace(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("namespace")?;
    let rest = rest.strip_prefix(is_ws_char)?;
    if rest.is_empty() {
        return None;
    }
    let end = rest.find(is_ws_char).unwrap_or(rest.len());
    Some(&rest[..end])
}

fn match_section_or_end<'a>(line: &'a str, kw: &str) -> Option<Option<&'a str>> {
    let t = line.trim_end_matches(is_ws_char);
    let rest = t.strip_prefix(kw)?;
    let rest = rest.trim_start_matches(is_ws_char);
    if rest.is_empty() {
        return Some(None);
    }
    if rest.contains(is_ws_char) {
        return None;
    }
    Some(Some(rest))
}

fn match_section(line: &str) -> Option<Option<&str>> {
    match_section_or_end(line, "section")
}

fn match_end(line: &str) -> Option<Option<&str>> {
    match_section_or_end(line, "end")
}

/// Parse an `open` command line: returns `(scoped, namespaces)` where `scoped`
/// is true for the `open ... in` form (applies to the next command only).
/// Approximate: ignores renaming/hiding/private/from clauses.
fn match_open_line(line: &str) -> Option<(bool, Vec<String>)> {
    let rest = line.strip_prefix("open")?;
    let rest = rest.strip_prefix(is_ws_char)?;
    let mut names = Vec::new();
    let mut scoped = false;
    for tok in rest.split_whitespace() {
        if tok == "in" {
            scoped = true;
            break;
        }
        match tok {
            "renaming" | "hiding" | "from" | "private" | "scoped" | "local" | "as" => break,
            _ => names.push(tok.to_string()),
        }
    }
    if names.is_empty() {
        return None;
    }
    Some((scoped, names))
}

/// Skip leading binder groups of an `instance` header (e.g. `(priority := low)`,
/// `{...}`), returning the offset where the instance name starts.
fn skip_instance_binders(line: &str, mut i: usize) -> usize {
    let b = line.as_bytes();
    let n = b.len();
    loop {
        while i < n && is_ws_byte(b[i]) {
            i += 1;
        }
        match b.get(i) {
            Some(&b'(') => {
                i = skip_bracket_group(line, i, b'(', b')');
            }
            Some(&b'{') => {
                i = skip_bracket_group(line, i, b'{', b'}');
            }
            Some(&b'[') => {
                i = skip_bracket_group(line, i, b'[', b']');
            }
            _ => break,
        }
    }
    i
}

/// Whether a line is a top-level command boundary (ends a declaration body).
/// Column 0 only; leading attributes, modifiers, and other command keywords are
/// recognized; comments are ignored.
fn is_top_level_command(line: &str) -> bool {
    if line.is_empty() {
        return false;
    }
    let b = line.as_bytes();
    if is_ws_byte(b[0]) {
        return false; // indented -> continuation
    }
    if b[0] == b'#' {
        return true;
    }
    let stripped = strip_comments_from_line(line);
    let trimmed = stripped.trim_start_matches(is_ws_char);
    if trimmed.is_empty() {
        return false;
    }
    let after_attrs = skip_attr_groups(trimmed);
    let rest = &trimmed[after_attrs..];
    let rest = rest.trim_start_matches(is_ws_char);
    if rest.is_empty() {
        return true; // bare attribute line
    }
    if match_decl_keyword(rest).is_some() {
        return true;
    }
    if match_namespace(rest).is_some() || match_section(rest).is_some() || match_end(rest).is_some()
    {
        return true;
    }
    for kw in COMMAND_KEYWORDS {
        if let Some(r) = rest.strip_prefix(kw) {
            if r.is_empty() || is_ws_char(r.chars().next().unwrap()) {
                return true;
            }
        }
    }
    false
}

/// single-line "def NAME ... : Prop" subset (diagnostic; reference regex
///   ^\s*(?:noncomputable\s+)?(?:irreducible\s+)?(?:private\s+)?def\s+\S+[^\n]*?:\s*Prop\b
fn is_single_line_def_prop(line: &str) -> bool {
    let mut rest = line.trim_start_matches(is_ws_char);
    for m in ["noncomputable", "irreducible", "private"] {
        if let Some(r) = rest.strip_prefix(m) {
            if r.chars().next().is_some_and(is_ws_char) {
                rest = r.trim_start_matches(is_ws_char);
            }
        }
    }
    let after_def = match rest.strip_prefix("def") {
        Some(r) => r,
        None => return false,
    };
    let after_ws = match after_def.strip_prefix(is_ws_char) {
        Some(r) => r,
        None => return false,
    };
    let b = after_ws.as_bytes();
    let mut saw_nonws = false;
    let mut i = 0;
    while i < b.len() {
        if !is_ws_byte(b[i]) {
            saw_nonws = true;
        }
        if b[i] == b':' {
            let mut j = i + 1;
            while j < b.len() && is_ws_byte(b[j]) {
                j += 1;
            }
            if after_ws[j..].starts_with("Prop") {
                let after = j + 4;
                let boundary = after >= b.len() || {
                    let c = after_ws[after..].chars().next().unwrap();
                    !(c == '_' || c.is_alphanumeric())
                };
                if boundary && saw_nonws {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

fn count_vacuity_prop_true(src: &str) -> usize {
    // : \s* Prop \s* := \s* True (word boundary), on comment/string-masked text
    let b = src.as_bytes();
    let n = b.len();
    let mut i = 0;
    let mut count = 0;
    while i < n {
        if b[i] == b':' {
            let mut j = i + 1;
            while j < n && is_ws_byte(b[j]) {
                j += 1;
            }
            if src[j..].starts_with("Prop") {
                let after_prop = j + 4;
                if after_prop < n
                    && !(b[after_prop].is_ascii_alphanumeric() || b[after_prop] == b'_')
                {
                    let mut k = after_prop;
                    while k < n && is_ws_byte(b[k]) {
                        k += 1;
                    }
                    if src[k..].starts_with(":=") {
                        let mut m = k + 2;
                        while m < n && is_ws_byte(b[m]) {
                            m += 1;
                        }
                        if src[m..].starts_with("True") {
                            let after_true = m + 4;
                            if after_true >= n
                                || !(b[after_true].is_ascii_alphanumeric() || b[after_true] == b'_')
                            {
                                count += 1;
                            }
                        }
                    }
                }
            }
        }
        i += 1;
    }
    count
}

fn count_vacuity_true_and(src: &str) -> usize {
    // "True" followed by ws* and U+2227 (byte-level), on masked text
    let b = src.as_bytes();
    let n = b.len();
    let mut i = 0;
    let mut count = 0;
    while i < n {
        if b.get(i) == Some(&b'T')
            && b.get(i + 1) == Some(&b'r')
            && b.get(i + 2) == Some(&b'u')
            && b.get(i + 3) == Some(&b'e')
        {
            let after = i + 4;
            if after >= n || !(b[after].is_ascii_alphanumeric() || b[after] == b'_') {
                let mut j = after;
                while j < n && is_ws_byte(b[j]) {
                    j += 1;
                }
                if b.get(j) == Some(&0xE2)
                    && b.get(j + 1) == Some(&0x88)
                    && b.get(j + 2) == Some(&0xA7)
                {
                    count += 1;
                }
            }
        }
        i += 1;
    }
    count
}

/// Whether a line ends with ":=" (ws)* "sorry" (ws)* (a trailing := sorry),
/// after comments have been stripped.
fn line_is_trailing_sorry(line: &str) -> bool {
    let stripped = strip_comments_from_line(line);
    let t = stripped.trim_end();
    if !t.ends_with("sorry") {
        return false;
    }
    let before = &t[..t.len() - "sorry".len()];
    before.trim_end().ends_with(":=")
}

/// Build line-start byte offsets for line number -> byte mapping.
fn line_starts(lines: &[&str]) -> Vec<usize> {
    let mut starts = Vec::with_capacity(lines.len());
    let mut off = 0usize;
    for l in lines {
        starts.push(off);
        off += l.len() + 1; // +1 for the newline we split on
    }
    starts
}

fn line_of_byte(starts: &[usize], byte: usize) -> u32 {
    match starts.binary_search(&byte) {
        Ok(i) => i as u32 + 1,
        Err(0) => 1,
        Err(i) => i as u32,
    }
}

struct RawRec {
    line: u32,
    kind: DeclKind,
    short: String,
    fqn: String,
    opened: Vec<String>,
}

/// Extract the claim surface from source text.
pub fn extract(src: &str) -> Surface {
    // Strip a leading UTF-8 BOM so the first declaration is not dropped; keep
    // the byte length to restore absolute offsets in spans.
    let bom_len = if src.starts_with('\u{FEFF}') { 3 } else { 0 };
    let src = &src[bom_len..];

    let lines: Vec<&str> = src.split('\n').collect();
    let starts = line_starts(&lines);
    let comment_mask = line_comment_mask(src, lines.len());
    let masked_src = mask_source(src);

    // ---- top-level command flags (for body windows) ----
    let command_flags: Vec<bool> = lines
        .iter()
        .enumerate()
        .map(|(i, l)| !comment_mask[i] && is_top_level_command(l))
        .collect();

    // ---- declaration records + namespaces (with open tracking) ----
    let mut frames: Vec<Frame> = Vec::new();
    let mut records: Vec<RawRec> = Vec::new();
    let mut keyword_counted = 0usize;
    // Approximate opened-namespace tracking for bare-reference resolution.
    let mut opens: Vec<String> = Vec::new();
    let mut scoped_open: Vec<String> = Vec::new(); // `open ... in` for next decl

    for (idx, l) in lines.iter().enumerate() {
        let line_no = idx as u32 + 1;
        if comment_mask[idx] {
            continue;
        }
        let clean = strip_comments_from_line(l);
        if let Some((scoped, names)) = match_open_line(&clean) {
            if scoped {
                scoped_open = names;
            } else {
                opens.extend(names);
            }
            continue;
        }
        if let Some(name) = match_namespace(&clean) {
            frames.push(Frame::Ns(name.to_string()));
            scoped_open.clear();
            continue;
        }
        if let Some(sec) = match_section(&clean) {
            frames.push(Frame::Sec(sec.map(|s| s.to_string())));
            opens.clear(); // new section scope (approximate)
            scoped_open.clear();
            continue;
        }
        if let Some(endname) = match_end(&clean) {
            match endname {
                None => {
                    frames.pop();
                }
                Some(nm) => {
                    for j in (0..frames.len()).rev() {
                        if frames[j].name() == Some(nm) {
                            frames.truncate(j);
                            break;
                        }
                    }
                }
            }
            opens.clear(); // closing scope (approximate)
            scoped_open.clear();
            continue;
        }
        if let Some((kind, j)) = match_decl_head(l) {
            keyword_counted += 1;
            let name_start = if kind == DeclKind::Instance {
                skip_instance_binders(l, j)
            } else {
                j
            };
            let mut end = name_start;
            for (off, c) in l[name_start..].char_indices() {
                if is_ws_char(c) || c == '(' || c == '{' || c == '[' || c == ':' {
                    break;
                }
                end = name_start + off + c.len_utf8();
            }
            if end == name_start {
                // anonymous instance (keyword counted, but no named record)
                continue;
            }
            let name = &l[name_start..end];
            let ns: Vec<&str> = frames
                .iter()
                .filter_map(|f| match f {
                    Frame::Ns(n) => Some(n.as_str()),
                    _ => None,
                })
                .collect();
            let fqn = if ns.is_empty() {
                name.to_string()
            } else {
                format!("{}.{}", ns.join("."), name)
            };
            let mut decl_opens = opens.clone();
            decl_opens.append(&mut scoped_open);
            records.push(RawRec {
                line: line_no,
                kind,
                short: name.to_string(),
                fqn,
                opened: decl_opens,
            });
        }
    }

    // ---- body windows: [decl line, next top-level command) ----
    let mut bodies: Vec<String> = Vec::with_capacity(records.len());
    let mut body_ranges: Vec<(usize, usize)> = Vec::with_capacity(records.len());
    for rec in records.iter() {
        let start = (rec.line - 1) as usize;
        let mut end = start + 1;
        while end < lines.len() && !command_flags[end] {
            end += 1;
        }
        body_ranges.push((start, end));
        bodies.push(lines[start..end].join("\n"));
    }

    // ---- Prop-valued (loose: ": Prop" before the first :=, on masked text) ----
    let mut prop_by_kind: HashMap<DeclKind, usize> = HashMap::new();
    let mut prop_flags: Vec<bool> = Vec::with_capacity(records.len());
    for (i, body) in bodies.iter().enumerate() {
        let masked = mask_source(body);
        let prefix = cut_at_assign(&masked);
        // Original loose rule (": Prop" anywhere before the first :=) OR a
        // structural arrow codomain (`Nat -> Prop` / `Nat → Prop`). Keeping
        // the old loose rule preserves the documented Challenge counting rule;
        // the codomain rule closes the predicate-valued function gap (F4).
        let pv = contains_prop_type(prefix) || contains_prop_codomain(prefix);
        prop_flags.push(pv);
        if pv {
            *prop_by_kind.entry(records[i].kind).or_insert(0) += 1;
        }
    }

    // ---- single-line def : Prop ----
    let mut single_line_def_prop = 0usize;
    for l in &lines {
        if is_single_line_def_prop(l) {
            single_line_def_prop += 1;
        }
    }

    // ---- lexer-based token counts (sorry / new_file, strings excluded) ----
    let mut sorry_sites = 0usize;
    let mut sorry_lines: Vec<u32> = Vec::new();
    let mut new_file_uses = 0usize;
    for t in Lexer::new(src).collect() {
        if t.kind == TokKind::Eof {
            break;
        }
        if t.kind == TokKind::Ident {
            match t.text {
                "sorry" => {
                    sorry_sites += 1;
                    sorry_lines.push(line_of_byte(&starts, t.start));
                }
                "new_file" => new_file_uses += 1,
                _ => {}
            }
        }
    }

    // ---- sorry inside instance (the non-trailing proof-obligation form) ----
    let mut sorry_in_instance = 0usize;
    let mut instance_sorry_lines: Vec<u32> = Vec::new();
    {
        let rec_lines: Vec<u32> = records.iter().map(|r| r.line).collect();
        for sl in &sorry_lines {
            let idx = match rec_lines.binary_search(sl) {
                Ok(i) => i,
                Err(i) => {
                    if i == 0 {
                        continue;
                    }
                    i - 1
                }
            };
            let in_instance = idx < records.len() && records[idx].kind == DeclKind::Instance;
            // trailing ":= sorry" admits the whole decl; the counted subset is
            // the non-trailing proof-obligation form (comments are stripped).
            let trailing = line_is_trailing_sorry(lines[(sl - 1) as usize]);
            if in_instance && !trailing {
                sorry_in_instance += 1;
                instance_sorry_lines.push(*sl);
            }
        }
    }

    // ---- theorems (all) + headline Results.* ----
    let mut theorems: Vec<Theorem> = Vec::new();
    let mut headline: Vec<Theorem> = Vec::new();
    for (i, r) in records.iter().enumerate() {
        if r.kind != DeclKind::Theorem {
            continue;
        }
        let body = &bodies[i];
        let masked = mask_source(body);
        let statement = cut_at_assign(&masked).to_string();
        let top = count_and(&statement, true) as u32;
        let total = count_and(&statement, false) as u32;
        let mut atoms = extract_dotted_atoms(&statement);
        atoms.sort();
        atoms.dedup();
        let is_alias = is_type_of_alias(&statement);
        let thm = Theorem {
            fqn: r.fqn.clone(),
            line: r.line,
            top_level_and: top,
            total_and: total,
            clauses: top + 1,
            distinct_atoms: atoms,
            is_type_of_alias: is_alias,
            statement: statement.clone(),
        };
        if r.fqn.starts_with("Results.") {
            headline.push(thm.clone());
        }
        theorems.push(thm);
    }

    // Generality fallback (F3): when a file has no Results.* theorems, treat
    // all theorems as headline roots so analyze_surface / review_units /
    // headline clause counts work on ordinary Lean files too. Files with any
    // Results.* theorem keep the exact Results.* selection (Challenge golden).
    if headline.is_empty() && !theorems.is_empty() {
        headline = theorems.clone();
    }

    // ---- collisions ----
    let mut by_short: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, r) in records.iter().enumerate() {
        by_short.entry(r.short.as_str()).or_default().push(i);
    }
    let mut collisions: Vec<Collision> = Vec::new();
    let mut short_name_dups = 0usize;
    let mut fqn_dups = 0usize;
    {
        let mut fqn_seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
        for r in &records {
            if !fqn_seen.insert(r.fqn.as_str()) {
                fqn_dups += 1;
            }
        }
        for (name, idxs) in &by_short {
            if idxs.len() > 1 {
                short_name_dups += 1;
                let entries = idxs
                    .iter()
                    .map(|&i| CollisionEntry {
                        fqn: records[i].fqn.clone(),
                        line: records[i].line,
                        kind: records[i].kind,
                    })
                    .collect();
                collisions.push(Collision {
                    short_name: name.to_string(),
                    count: idxs.len(),
                    entries,
                });
            }
        }
        collisions.sort_by(|a, b| a.short_name.cmp(&b.short_name));
    }

    // ---- findings ----
    let mut findings: Vec<Finding> = Vec::new();

    // vacuity (on masked source)
    let vacuity_true = count_vacuity_prop_true(&masked_src);
    let vacuity_and = count_vacuity_true_and(&masked_src);
    let vacuity = vacuity_true + vacuity_and;
    if vacuity_true > 0 {
        findings.push(Finding::Vacuous {
            fqn: String::new(),
            line: 0,
            detail: ": Prop := True".to_string(),
        });
    }
    if vacuity_and > 0 {
        findings.push(Finding::Vacuous {
            fqn: String::new(),
            line: 0,
            detail: "True AND".to_string(),
        });
    }

    // redirect (type_of% aliases)
    for thm in &headline {
        if thm.is_type_of_alias {
            findings.push(Finding::Redirect {
                fqn: thm.fqn.clone(),
                line: thm.line,
            });
        }
    }

    // sorry in instance (one finding per non-trailing proof-obligation site)
    for line in &instance_sorry_lines {
        findings.push(Finding::SorryInInstance {
            fqn: String::new(),
            line: *line,
        });
    }

    // shadowed by external
    for (name, external) in KNOWN_EXTERNAL_NAMES {
        if let Some(idxs) = by_short.get(name) {
            let mut lines = idxs.iter().map(|&i| records[i].line).collect::<Vec<_>>();
            lines.sort();
            findings.push(Finding::ShadowedByExternal {
                short_name: name.to_string(),
                lines,
                external: external.to_string(),
            });
        }
    }

    // ---- build Decls ----
    let mut decls: Vec<Decl> = Vec::with_capacity(records.len());
    for (i, r) in records.iter().enumerate() {
        let namespace = match r.fqn.rsplit_once('.') {
            Some((ns, _)) => ns.to_string(),
            None => String::new(),
        };
        decls.push(Decl {
            line: r.line,
            kind: r.kind,
            short_name: r.short.clone(),
            namespace,
            fqn: r.fqn.clone(),
            opened: r.opened.clone(),
            prop_valued: prop_flags[i],
            span: Span {
                start_line: r.line,
                end_line: (body_ranges[i].1) as u32,
                start_byte: starts[(r.line - 1) as usize] + bom_len,
                end_byte: if body_ranges[i].1 < lines.len() {
                    starts[body_ranges[i].1] + bom_len
                } else {
                    src.len() + bom_len
                },
            },
            is_type_of_alias: records[i].kind == DeclKind::Theorem
                && is_type_of_alias(cut_at_assign(&mask_source(&bodies[i]))),
            body: bodies[i].clone(),
        });
    }

    // ---- counts ----
    let mut prop_sorted: Vec<(DeclKind, usize)> = prop_by_kind.into_iter().collect();
    prop_sorted.sort_by_key(|(k, _)| *k);
    let prop_valued: usize = prop_sorted.iter().map(|(_, c)| c).sum();

    let mut headline_clauses = 0usize;
    let mut total_and = 0usize;
    let mut union_atoms: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut summed_atoms = 0usize;
    for thm in &headline {
        headline_clauses += thm.clauses as usize;
        total_and += thm.total_and as usize;
        summed_atoms += thm.distinct_atoms.len();
        for a in &thm.distinct_atoms {
            union_atoms.insert(a.clone());
        }
    }

    let counts = Counts {
        named_decls: records.len(),
        keyword_counted,
        anonymous_instances: keyword_counted - records.len(),
        prop_valued,
        prop_by_kind: prop_sorted,
        single_line_def_prop,
        headline_theorems: headline.len(),
        top_level_clauses: headline_clauses,
        total_and,
        union_atoms: union_atoms.len(),
        summed_atoms,
        short_name_dups,
        fqn_dups,
        sorry_sites,
        sorry_in_instance,
        new_file_uses,
        vacuity,
    };

    Surface {
        decls,
        theorems,
        headline,
        collisions,
        findings,
        counts,
    }
}

fn strip_type_prefix(statement: &str) -> &str {
    // strip "theorem NAME :" (up to the first depth-0 ':' that is not ':=').
    let b = statement.as_bytes();
    let mut depth: i32 = 0;
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            _ => {}
        }
        if depth == 0 && b[i] == b':' && b.get(i + 1) != Some(&b'=') {
            return statement[i + 1..].trim();
        }
        i += 1;
    }
    statement.trim()
}

fn is_type_of_alias(statement: &str) -> bool {
    let ty = strip_type_prefix(statement);
    let clauses = split_top_level_and(ty);
    if clauses.is_empty() {
        return false;
    }
    clauses.iter().all(|c| clause_is_type_of_alias(c))
}

/// Known external names exposed for tests.
pub fn known_external() -> &'static [(&'static str, &'static str)] {
    KNOWN_EXTERNAL_NAMES
}

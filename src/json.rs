//! Minimal, dependency-free JSON value model, serializer, and parser.
//! RFC 8259-conformant for the value model used by this crate (objects, arrays,
//! strings, booleans, null, i64 integers, finite f64 numbers). Non-finite
//! floats serialize as `null` (JSON has no NaN/Infinity); duplicate object keys,
//! raw control characters, leading zeros, and lone surrogates are rejected.

use std::collections::HashSet;

/// Maximum parser recursion depth (guards against adversarial nesting).
const MAX_DEPTH: usize = 128;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Arr(Vec<Value>),
    Obj(Vec<(String, Value)>),
}

impl Value {
    pub fn str(s: &str) -> Value {
        Value::Str(s.to_string())
    }
    pub fn int(i: i64) -> Value {
        Value::Int(i)
    }
    pub fn uint(i: usize) -> Value {
        Value::Int(i as i64)
    }
    pub fn bool(b: bool) -> Value {
        Value::Bool(b)
    }
    pub fn arr(v: Vec<Value>) -> Value {
        Value::Arr(v)
    }
    pub fn obj(entries: Vec<(String, Value)>) -> Value {
        Value::Obj(entries)
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Obj(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
}

pub fn escape_into(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

pub fn to_string(v: &Value) -> String {
    let mut out = String::new();
    write_value(v, &mut out);
    out
}

fn write_value(v: &Value, out: &mut String) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Int(i) => out.push_str(&i.to_string()),
        Value::Float(f) => {
            if f.is_finite() {
                // Debug formatting gives the shortest round-trippable decimal
                // (valid JSON number syntax), unlike Display which can emit a
                // 301-digit integer for 1e300.
                out.push_str(&format!("{:?}", f));
            } else {
                out.push_str("null"); // JSON has no NaN/Infinity
            }
        }
        Value::Str(s) => escape_into(s, out),
        Value::Arr(items) => {
            out.push('[');
            for (i, it) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(it, out);
            }
            out.push(']');
        }
        Value::Obj(entries) => {
            out.push('{');
            for (i, (k, val)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                escape_into(k, out);
                out.push(':');
                write_value(val, out);
            }
            out.push('}');
        }
    }
}

pub fn parse(s: &str) -> Result<Value, String> {
    let mut p = Parser {
        bytes: s.as_bytes(),
        pos: 0,
        depth: 0,
    };
    let v = p.parse_value()?;
    p.skip_ws();
    if p.pos != p.bytes.len() {
        return Err(format!("trailing data at byte {}", p.pos));
    }
    Ok(v)
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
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
    fn expect(&mut self, b: u8) -> Result<(), String> {
        if self.peek() == Some(b) {
            self.pos += 1;
            Ok(())
        } else {
            Err(format!("expected '{}' at byte {}", b as char, self.pos))
        }
    }

    fn parse_value(&mut self) -> Result<Value, String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            self.depth -= 1;
            return Err("nesting too deep".to_string());
        }
        self.skip_ws();
        let v = match self.peek() {
            None => {
                self.depth -= 1;
                return Err("unexpected end of input".to_string());
            }
            Some(b'{') => self.parse_object()?,
            Some(b'[') => self.parse_array()?,
            Some(b'"') => Value::Str(self.parse_string()?),
            Some(b't') => self.parse_lit("true", Value::Bool(true))?,
            Some(b'f') => self.parse_lit("false", Value::Bool(false))?,
            Some(b'n') => self.parse_lit("null", Value::Null)?,
            Some(c) if c == b'-' || c.is_ascii_digit() => self.parse_number()?,
            Some(c) => {
                self.depth -= 1;
                return Err(format!("unexpected byte {} at {}", c as char, self.pos));
            }
        };
        self.depth -= 1;
        Ok(v)
    }

    fn parse_lit(&mut self, lit: &str, v: Value) -> Result<Value, String> {
        if self.bytes[self.pos..].starts_with(lit.as_bytes()) {
            self.pos += lit.len();
            Ok(v)
        } else {
            Err(format!("expected {} at byte {}", lit, self.pos))
        }
    }

    fn parse_object(&mut self) -> Result<Value, String> {
        self.expect(b'{')?;
        self.skip_ws();
        let mut entries: Vec<(String, Value)> = Vec::new();
        let mut keys: HashSet<String> = HashSet::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Value::Obj(entries));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            if !keys.insert(key.clone()) {
                return Err(format!("duplicate key {}", key));
            }
            self.skip_ws();
            self.expect(b':')?;
            let val = self.parse_value()?;
            entries.push((key, val));
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(format!("expected ',' or '}}' at byte {}", self.pos)),
            }
        }
        Ok(Value::Obj(entries))
    }

    fn parse_array(&mut self) -> Result<Value, String> {
        self.expect(b'[')?;
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Value::Arr(items));
        }
        loop {
            let v = self.parse_value()?;
            items.push(v);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(format!("expected ',' or ']' at byte {}", self.pos)),
            }
        }
        Ok(Value::Arr(items))
    }

    fn read_hex4(&mut self) -> Result<u32, String> {
        let mut v = 0u32;
        for _ in 0..4 {
            let c = self
                .peek()
                .ok_or_else(|| "unterminated \\u escape".to_string())?;
            self.pos += 1;
            let d = (c as char)
                .to_digit(16)
                .ok_or_else(|| "bad \\u escape".to_string())?;
            v = v * 16 + d;
        }
        Ok(v)
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut out = String::new();
        loop {
            match self.peek() {
                None => return Err("unterminated string".to_string()),
                Some(b'"') => {
                    self.pos += 1;
                    break;
                }
                Some(b'\\') => {
                    self.pos += 1;
                    match self.peek() {
                        Some(b'"') => {
                            out.push('"');
                            self.pos += 1;
                        }
                        Some(b'\\') => {
                            out.push('\\');
                            self.pos += 1;
                        }
                        Some(b'/') => {
                            out.push('/');
                            self.pos += 1;
                        }
                        Some(b'b') => {
                            out.push('\u{0008}');
                            self.pos += 1;
                        }
                        Some(b'f') => {
                            out.push('\u{000c}');
                            self.pos += 1;
                        }
                        Some(b'n') => {
                            out.push('\n');
                            self.pos += 1;
                        }
                        Some(b'r') => {
                            out.push('\r');
                            self.pos += 1;
                        }
                        Some(b't') => {
                            out.push('\t');
                            self.pos += 1;
                        }
                        Some(b'u') => {
                            self.pos += 1;
                            let code = self.read_hex4()?;
                            if (0xD800..=0xDBFF).contains(&code) {
                                // high surrogate: must be followed by \uDC00-\uDFFF
                                if self.peek() == Some(b'\\')
                                    && self.bytes.get(self.pos + 1) == Some(&b'u')
                                {
                                    self.pos += 2;
                                    let low = self.read_hex4()?;
                                    if (0xDC00..=0xDFFF).contains(&low) {
                                        let combined =
                                            0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                                        out.push(char::from_u32(combined).unwrap());
                                    } else {
                                        return Err("invalid low surrogate".to_string());
                                    }
                                } else {
                                    return Err("lone high surrogate".to_string());
                                }
                            } else if (0xDC00..=0xDFFF).contains(&code) {
                                return Err("lone low surrogate".to_string());
                            } else {
                                out.push(
                                    char::from_u32(code)
                                        .ok_or_else(|| "bad code point".to_string())?,
                                );
                            }
                        }
                        None => return Err("unterminated string".to_string()),
                        Some(_b) => return Err(format!("bad escape at byte {}", self.pos)),
                    }
                }
                Some(b) if b < 0x20 => {
                    return Err(format!(
                        "raw control character in string at byte {}",
                        self.pos
                    ));
                }
                Some(_) => {
                    let rest = std::str::from_utf8(&self.bytes[self.pos..])
                        .map_err(|_| "invalid utf8".to_string())?;
                    let c = rest.chars().next().unwrap();
                    out.push(c);
                    self.pos += c.len_utf8();
                }
            }
        }
        Ok(out)
    }

    fn parse_number(&mut self) -> Result<Value, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        // integer part (no leading zeros)
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
            }
            Some(c) if c.is_ascii_digit() => {
                while let Some(d) = self.peek() {
                    if d.is_ascii_digit() {
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
            }
            _ => return Err(format!("invalid number at byte {}", self.pos)),
        }
        let mut is_float = false;
        if self.peek() == Some(b'.') {
            is_float = true;
            self.pos += 1;
            let mut digits = 0;
            while let Some(d) = self.peek() {
                if d.is_ascii_digit() {
                    self.pos += 1;
                    digits += 1;
                } else {
                    break;
                }
            }
            if digits == 0 {
                return Err(format!("invalid fraction at byte {}", self.pos));
            }
        }
        if self.peek() == Some(b'e') || self.peek() == Some(b'E') {
            is_float = true;
            self.pos += 1;
            if self.peek() == Some(b'+') || self.peek() == Some(b'-') {
                self.pos += 1;
            }
            let mut digits = 0;
            while let Some(d) = self.peek() {
                if d.is_ascii_digit() {
                    self.pos += 1;
                    digits += 1;
                } else {
                    break;
                }
            }
            if digits == 0 {
                return Err(format!("invalid exponent at byte {}", self.pos));
            }
        }
        let text =
            std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|_| "utf8".to_string())?;
        if is_float {
            let f: f64 = text.parse().map_err(|_| format!("bad number {}", text))?;
            Ok(Value::Float(f))
        } else {
            text.parse::<i64>()
                .map(Value::Int)
                .map_err(|_| format!("integer out of i64 range: {}", text))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let v = Value::obj(vec![
            ("fqn".to_string(), Value::str("Results.words")),
            ("line".to_string(), Value::int(37621)),
            ("clauses".to_string(), Value::int(15)),
            (
                "atoms".to_string(),
                Value::arr(vec![Value::str("A.B"), Value::str("C.D")]),
            ),
            ("flag".to_string(), Value::bool(true)),
            ("nil".to_string(), Value::Null),
        ]);
        let s = to_string(&v);
        let back = parse(&s).unwrap();
        assert_eq!(v, back);
    }

    #[test]
    fn escapes_round_trip() {
        let v = Value::str("quote \" and back\\ and \n newline and unicode \u{2200}");
        let s = to_string(&v);
        let back = parse(&s).unwrap();
        assert_eq!(v, back);
    }

    #[test]
    fn numbers() {
        assert_eq!(parse("42").unwrap(), Value::Int(42));
        assert_eq!(parse("-7").unwrap(), Value::Int(-7));
        assert_eq!(parse("1.5").unwrap(), Value::Float(1.5));
        assert_eq!(parse("1e300").unwrap(), Value::Float(1e300));
    }

    #[test]
    fn rejects_malformed_numbers() {
        assert!(parse("01").is_err());
        assert!(parse("-01").is_err());
        assert!(parse("1.").is_err());
        assert!(parse("1e").is_err());
        assert!(parse("1e+").is_err());
    }

    #[test]
    fn rejects_duplicate_keys() {
        assert!(parse("{\"a\":1,\"a\":2}").is_err());
    }

    #[test]
    fn rejects_raw_control_chars() {
        assert!(parse("\"a\nb\"").is_err());
        assert!(parse("\"a\tb\"").is_err());
    }

    #[test]
    fn accepts_backspace_and_formfeed() {
        let v = parse("\"a\\bb\\fc\"").unwrap();
        assert_eq!(v, Value::str("a\u{0008}b\u{000c}c"));
    }

    #[test]
    fn accepts_surrogate_pair() {
        let v = parse("\"\\ud83d\\ude00\"").unwrap();
        assert_eq!(v, Value::str("\u{1F600}"));
    }

    #[test]
    fn rejects_lone_surrogates() {
        assert!(parse("\"\\ud83d\"").is_err());
        assert!(parse("\"\\ude00\"").is_err());
    }

    #[test]
    fn float_1e300_round_trips() {
        let v = Value::Float(1e300);
        let s = to_string(&v);
        assert!(s.contains('e') || s.contains('.'), "got {}", s);
        let back = parse(&s).unwrap();
        match back {
            Value::Float(f) => assert_eq!(f, 1e300),
            other => panic!("expected float, got {:?}", other),
        }
    }

    #[test]
    fn non_finite_serializes_as_null() {
        assert_eq!(to_string(&Value::Float(f64::NAN)), "null");
        assert_eq!(to_string(&Value::Float(f64::INFINITY)), "null");
    }

    #[test]
    fn rejects_out_of_range_integers() {
        assert_eq!(parse("9223372036854775807").unwrap(), Value::Int(i64::MAX));
        assert_eq!(parse("-9223372036854775808").unwrap(), Value::Int(i64::MIN));
        assert!(parse("9223372036854775808").is_err());
        assert!(parse("-9223372036854775809").is_err());
    }

    #[test]
    fn depth_limited() {
        let deep = format!("{}null{}", "[".repeat(100_000), "]".repeat(100_000));
        assert!(parse(&deep).is_err());
        // shallow nesting parses
        let shallow = format!("{}null{}", "[".repeat(10), "]".repeat(10));
        assert!(parse(&shallow).is_ok());
    }
}

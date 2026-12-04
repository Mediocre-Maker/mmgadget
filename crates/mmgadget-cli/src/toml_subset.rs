//! Pure-Rust TOML subset parser tailored for `gadget.toml` manifests.

use std::fmt::Write as _;

/// Parsed TOML value.
#[derive(Clone, Debug, PartialEq)]
pub enum TomlValue {
    Str(String),
    Int(i64),
    Float(f64),
    Bool(bool),
    Array(Vec<TomlValue>),
    Table(Vec<(String, TomlValue)>),
}

impl TomlValue {
    pub fn type_name(&self) -> &'static str {
        match self {
            TomlValue::Str(_) => "string",
            TomlValue::Int(_) => "integer",
            TomlValue::Float(_) => "float",
            TomlValue::Bool(_) => "boolean",
            TomlValue::Array(_) => "array",
            TomlValue::Table(_) => "table",
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            TomlValue::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            TomlValue::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            TomlValue::Int(i) => Some(*i),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            TomlValue::Int(i) => Some(*i as f64),
            TomlValue::Float(f) => Some(*f),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[TomlValue]> {
        match self {
            TomlValue::Array(items) => Some(items.as_slice()),
            _ => None,
        }
    }

    pub fn as_table(&self) -> Option<&[(String, TomlValue)]> {
        match self {
            TomlValue::Table(entries) => Some(entries.as_slice()),
            _ => None,
        }
    }
}

/// Parsed TOML document containing top-level entries and `[section]` tables.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TomlDoc {
    pub sections: Vec<(String, Vec<(String, TomlValue)>)>,
}

impl TomlDoc {
    pub fn section(&self, name: &str) -> Option<&[(String, TomlValue)]> {
        self.sections
            .iter()
            .find(|(sec, _)| sec == name)
            .map(|(_, entries)| entries.as_slice())
    }
}

/// Escapes a string as a TOML basic string (including surrounding quotes).
pub fn toml_escape_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7F => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Parses a `gadget.toml` document using pure Rust.
pub fn parse_toml(input: &str) -> Result<TomlDoc, String> {
    let mut parser = TomlParser::new(input);
    parser.parse_document()
}

struct TomlParser<'a> {
    bytes: &'a [u8],
    pos: usize,
    line: usize,
}

impl<'a> TomlParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
            line: 1,
        }
    }

    fn err(&self, msg: impl Into<String>) -> String {
        format!("line {}: {}", self.line, msg.into())
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn advance_byte(&mut self) -> Option<u8> {
        let b = *self.bytes.get(self.pos)?;
        self.pos += 1;
        if b == b'\n' {
            self.line += 1;
        }
        Some(b)
    }

    fn skip_inline_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t')) {
            self.pos += 1;
        }
    }

    fn skip_ws_and_comments_multiline(&mut self) {
        loop {
            match self.peek() {
                Some(b' ' | b'\t' | b'\r') => {
                    self.pos += 1;
                }
                Some(b'\n') => {
                    self.advance_byte();
                }
                Some(b'#') => {
                    while let Some(b) = self.peek() {
                        if b == b'\n' {
                            break;
                        }
                        self.pos += 1;
                    }
                }
                _ => break,
            }
        }
    }

    fn skip_to_eol_expect_empty(&mut self) -> Result<(), String> {
        self.skip_inline_ws();
        if self.peek() == Some(b'#') {
            while let Some(b) = self.peek() {
                if b == b'\n' {
                    break;
                }
                self.pos += 1;
            }
        }
        match self.peek() {
            None => Ok(()),
            Some(b'\r') => {
                self.pos += 1;
                if self.peek() == Some(b'\n') {
                    self.advance_byte();
                    Ok(())
                } else {
                    Err(self.err("bare CR without LF"))
                }
            }
            Some(b'\n') => {
                self.advance_byte();
                Ok(())
            }
            Some(other) => Err(self.err(format!("unexpected trailing character '{}'", other as char))),
        }
    }

    fn parse_document(&mut self) -> Result<TomlDoc, String> {
        let mut sections: Vec<(String, Vec<(String, TomlValue)>)> = Vec::new();
        let mut current_section = String::new();
        let mut current_entries: Vec<(String, TomlValue)> = Vec::new();

        loop {
            self.skip_ws_and_comments_multiline();
            if self.pos >= self.bytes.len() {
                break;
            }
            if self.peek() == Some(b'[') {
                if !current_section.is_empty() || !current_entries.is_empty() {
                    if sections.iter().any(|(name, _)| *name == current_section) {
                        return Err(self.err(format!("duplicate table header [{current_section}]")));
                    }
                    sections.push((current_section, current_entries));
                    current_entries = Vec::new();
                }
                current_section = self.parse_section_header()?;
                if sections.iter().any(|(name, _)| *name == current_section) {
                    return Err(self.err(format!("duplicate table header [{current_section}]")));
                }
                self.skip_to_eol_expect_empty()?;
            } else {
                let key = self.parse_key()?;
                self.skip_inline_ws();
                if self.peek() != Some(b'=') {
                    return Err(self.err(format!("expected '=' after key '{key}'")));
                }
                self.pos += 1;
                self.skip_inline_ws();
                let value = self.parse_value(0)?;
                self.skip_to_eol_expect_empty()?;
                if current_entries.iter().any(|(k, _)| *k == key) {
                    return Err(self.err(format!(
                        "duplicate key '{key}' in section {}",
                        if current_section.is_empty() {
                            "<root>".to_owned()
                        } else {
                            format!("[{current_section}]")
                        }
                    )));
                }
                current_entries.push((key, value));
            }
        }

        if !current_section.is_empty() || !current_entries.is_empty() {
            if sections.iter().any(|(name, _)| *name == current_section) {
                return Err(self.err(format!("duplicate table header [{current_section}]")));
            }
            sections.push((current_section, current_entries));
        }

        Ok(TomlDoc { sections })
    }

    fn parse_section_header(&mut self) -> Result<String, String> {
        self.pos += 1; // '['
        if self.peek() == Some(b'[') {
            return Err(self.err("array-of-tables '[[' is not supported in gadget.toml"));
        }
        let mut parts = Vec::new();
        loop {
            self.skip_inline_ws();
            let seg = self.parse_key()?;
            parts.push(seg);
            self.skip_inline_ws();
            match self.peek() {
                Some(b'.') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(self.err("expected '.' or ']' in table header")),
            }
        }
        Ok(parts.join("."))
    }

    fn parse_key(&mut self) -> Result<String, String> {
        match self.peek() {
            Some(b'"') => self.parse_basic_string(),
            Some(b'\'') => self.parse_literal_string(),
            Some(b) if is_bare_key_byte(b) => {
                let start = self.pos;
                while let Some(ch) = self.peek() {
                    if is_bare_key_byte(ch) {
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                let key = std::str::from_utf8(&self.bytes[start..self.pos])
                    .map_err(|_| self.err("invalid UTF-8 in key"))?;
                Ok(key.to_owned())
            }
            _ => Err(self.err("expected TOML key")),
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<TomlValue, String> {
        if depth > 64 {
            return Err(self.err("TOML nesting depth exceeds limit (64)"));
        }
        match self.peek() {
            Some(b'"') => {
                if self.bytes[self.pos..].starts_with(b"\"\"\"") {
                    Err(self.err("multiline basic strings '\"\"\"' are not supported"))
                } else {
                    self.parse_basic_string().map(TomlValue::Str)
                }
            }
            Some(b'\'') => {
                if self.bytes[self.pos..].starts_with(b"'''") {
                    Err(self.err("multiline literal strings are not supported"))
                } else {
                    self.parse_literal_string().map(TomlValue::Str)
                }
            }
            Some(b'[') => self.parse_array(depth + 1),
            Some(b'{') => self.parse_inline_table(depth + 1),
            Some(b't') if starts_word(&self.bytes[self.pos..], b"true") => {
                self.pos += 4;
                Ok(TomlValue::Bool(true))
            }
            Some(b'f') if starts_word(&self.bytes[self.pos..], b"false") => {
                self.pos += 5;
                Ok(TomlValue::Bool(false))
            }
            Some(b'+' | b'-' | b'0'..=b'9') => self.parse_number(),
            Some(other) => Err(self.err(format!("unexpected value starting with '{}'", other as char))),
            None => Err(self.err("expected value before end of file")),
        }
    }

    fn parse_basic_string(&mut self) -> Result<String, String> {
        self.pos += 1; // opening '"'
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            match b {
                b'"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\n' | b'\r' => return Err(self.err("newline inside single-line basic string")),
                b'\\' => {
                    self.pos += 1;
                    let esc = *self
                        .bytes
                        .get(self.pos)
                        .ok_or_else(|| self.err("unterminated string escape"))?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => out.push(self.parse_unicode_hex(4)?),
                        b'U' => out.push(self.parse_unicode_hex(8)?),
                        other => {
                            return Err(self.err(format!("invalid escape '\\{}'", other as char)));
                        }
                    }
                }
                c if c < 0x20 && c != b'\t' => {
                    return Err(self.err(format!("control char 0x{c:02x} in string")));
                }
                c if c < 0x80 => {
                    out.push(c as char);
                    self.pos += 1;
                }
                _ => {
                    let rest = std::str::from_utf8(&self.bytes[self.pos..])
                        .map_err(|_| self.err("invalid UTF-8 in string"))?;
                    let ch = rest.chars().next().unwrap();
                    out.push(ch);
                    self.pos += ch.len_utf8();
                }
            }
        }
        Err(self.err("unterminated basic string"))
    }

    fn parse_unicode_hex(&mut self, len: usize) -> Result<char, String> {
        if self.pos + len > self.bytes.len() {
            return Err(self.err("truncated Unicode escape in string"));
        }
        let hex = std::str::from_utf8(&self.bytes[self.pos..self.pos + len])
            .map_err(|_| self.err("invalid UTF-8 in Unicode escape"))?;
        self.pos += len;
        let code = u32::from_str_radix(hex, 16)
            .map_err(|_| self.err(format!("invalid hex '{hex}' in Unicode escape")))?;
        char::from_u32(code).ok_or_else(|| self.err(format!("invalid Unicode scalar U+{code:04X}")))
    }

    fn parse_literal_string(&mut self) -> Result<String, String> {
        self.pos += 1; // opening '\''
        let start = self.pos;
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'\'' {
                let s = std::str::from_utf8(&self.bytes[start..self.pos])
                    .map_err(|_| self.err("invalid UTF-8 in literal string"))?;
                self.pos += 1;
                return Ok(s.to_owned());
            }
            if b == b'\n' || b == b'\r' {
                return Err(self.err("newline inside single-line literal string"));
            }
            if b < 0x20 && b != b'\t' {
                return Err(self.err(format!("control char 0x{b:02x} in literal string")));
            }
            self.pos += 1;
        }
        Err(self.err("unterminated literal string"))
    }

    fn parse_array(&mut self, depth: usize) -> Result<TomlValue, String> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        loop {
            self.skip_ws_and_comments_multiline();
            if self.peek() == Some(b']') {
                self.pos += 1;
                return Ok(TomlValue::Array(items));
            }
            items.push(self.parse_value(depth)?);
            self.skip_ws_and_comments_multiline();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(TomlValue::Array(items));
                }
                _ => return Err(self.err("expected ',' or ']' in array")),
            }
        }
    }

    fn parse_inline_table(&mut self, depth: usize) -> Result<TomlValue, String> {
        self.pos += 1; // '{'
        let mut entries: Vec<(String, TomlValue)> = Vec::new();
        self.skip_inline_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(TomlValue::Table(entries));
        }
        loop {
            self.skip_inline_ws();
            let key = self.parse_key()?;
            self.skip_inline_ws();
            if self.peek() != Some(b'=') {
                return Err(self.err(format!("expected '=' after '{key}' in inline table")));
            }
            self.pos += 1;
            self.skip_inline_ws();
            let val = self.parse_value(depth)?;
            if entries.iter().any(|(k, _)| *k == key) {
                return Err(self.err(format!("duplicate key '{key}' in inline table")));
            }
            entries.push((key, val));
            self.skip_inline_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(TomlValue::Table(entries));
                }
                _ => return Err(self.err("expected ',' or '}' in inline table")),
            }
        }
    }

    fn parse_number(&mut self) -> Result<TomlValue, String> {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if matches!(
                b,
                b'0'..=b'9' | b'+' | b'-' | b'.' | b'_' | b'e' | b'E'
            ) {
                self.pos += 1;
            } else {
                break;
            }
        }
        let raw = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| self.err("invalid UTF-8 in number"))?;
        if raw.is_empty()
            || raw.starts_with('_')
            || raw.ends_with('_')
            || raw.contains("__")
            || raw.contains("._")
            || raw.contains("_.")
        {
            return Err(self.err(format!("invalid numeric literal '{raw}'")));
        }
        let cleaned: String = raw.chars().filter(|c| *c != '_').collect();
        let looks_float = cleaned.contains('.') || cleaned.contains('e') || cleaned.contains('E');
        if !looks_float {
            let i: i64 = cleaned
                .parse()
                .map_err(|_| self.err(format!("invalid integer '{raw}'")))?;
            return Ok(TomlValue::Int(i));
        }
        if cleaned.ends_with('.') || cleaned.starts_with('.') || cleaned.starts_with("+.") || cleaned.starts_with("-.") {
            return Err(self.err(format!("invalid float '{raw}'")));
        }
        let f: f64 = cleaned
            .parse()
            .map_err(|_| self.err(format!("invalid float '{raw}'")))?;
        if !f.is_finite() {
            return Err(self.err(format!("non-finite float '{raw}'")));
        }
        Ok(TomlValue::Float(f))
    }
}

fn is_bare_key_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn starts_word(slice: &[u8], word: &[u8]) -> bool {
    if !slice.starts_with(word) {
        return false;
    }
    match slice.get(word.len()) {
        None => true,
        Some(b) => !(b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-'),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_full_manifest_with_multiline_arrays_and_inline_tables() {
        let src = r#"
# Top comment
[gadget]
id = "demo-part"
name = "Demo # Not a comment"
version = '0.1.0'
tags = [
  "cad", # inline comment
  "print",
]

[cad]
strict = true
min_wall_mm = 0.8
bed_mm = "256x256x256"

[sim]
target = "rubber-band"
sample_rate_hz = 48_000
params = { damping = 0.02, active = true }

[sim.params]
stiffness = 1.5
"#;
        let doc = parse_toml(src).expect("should parse valid TOML");
        let gadget = doc.section("gadget").unwrap();
        assert_eq!(
            gadget.iter().find(|(k, _)| k == "name").unwrap().1.as_str(),
            Some("Demo # Not a comment")
        );
        let sim = doc.section("sim").unwrap();
        assert_eq!(
            sim.iter()
                .find(|(k, _)| k == "sample_rate_hz")
                .unwrap()
                .1
                .as_i64(),
            Some(48_000)
        );
    }

    #[test]
    fn rejects_duplicate_keys_and_sections() {
        let dup_key = "[gadget]\nid = \"a\"\nid = \"b\"\n";
        assert!(parse_toml(dup_key).is_err());

        let dup_sec = "[gadget]\nid = \"a\"\n[gadget]\nname = \"b\"\n";
        assert!(parse_toml(dup_sec).is_err());
    }

    #[test]
    fn escapes_and_roundtrips_strings() {
        let raw = "hello \"world\"\nline2\\end";
        let escaped = toml_escape_string(raw);
        let doc = parse_toml(&format!("[gadget]\nsummary = {escaped}\n")).unwrap();
        assert_eq!(doc.section("gadget").unwrap()[0].1.as_str(), Some(raw));
    }
}

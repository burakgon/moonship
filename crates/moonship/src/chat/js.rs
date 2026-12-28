//! JSON as the chat's lines carry it: a value of its own, read with the
//! strict reader in `json.rs` and written back in the order it was built.

use crate::json;

#[cfg(test)]
thread_local! {
    /// How often a member was looked for on this thread: what a thing costs,
    /// for the tests that hold it to be as little however much there is.
    pub static LOOKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum J {
    #[default]
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    /// The one value `text` holds, read as strictly as `json::parse` does.
    pub fn parse(text: &str) -> Option<J> {
        json::parse(text).map(|value| Self::from(&value, text))
    }

    /// As JSON a person reads: two spaces in for each level.
    pub fn pretty(&self) -> String {
        let mut out = String::new();
        self.write_pretty(&mut out, 0);
        out
    }

    fn write_pretty(&self, out: &mut String, depth: usize) {
        let pad = |out: &mut String, depth: usize| out.extend(std::iter::repeat_n("  ", depth));
        match self {
            J::Arr(values) if !values.is_empty() => {
                out.push_str("[\n");
                for (k, value) in values.iter().enumerate() {
                    pad(out, depth + 1);
                    value.write_pretty(out, depth + 1);
                    out.push_str(if k + 1 < values.len() { ",\n" } else { "\n" });
                }
                pad(out, depth);
                out.push(']');
            }
            J::Obj(members) if !members.is_empty() => {
                out.push_str("{\n");
                for (k, (name, value)) in members.iter().enumerate() {
                    pad(out, depth + 1);
                    out.push_str(&J::Str(name.clone()).text());
                    out.push_str(": ");
                    value.write_pretty(out, depth + 1);
                    out.push_str(if k + 1 < members.len() { ",\n" } else { "\n" });
                }
                pad(out, depth);
                out.push('}');
            }
            other => out.push_str(&other.text()),
        }
    }

    /// A line an agent wrote, read leniently (`json::parse_lenient`).
    pub fn parse_agent(text: &str) -> Option<J> {
        json::parse_lenient(text).map(|value| Self::from(&value, text))
    }

    fn from(value: &json::Value, text: &str) -> J {
        match &value.kind {
            json::Kind::Null => J::Null,
            json::Kind::Bool => J::Bool(&text[value.start..value.end] == "true"),
            json::Kind::Number => J::Num(text[value.start..value.end].parse().unwrap_or(0.0)),
            json::Kind::String(s) => J::Str(s.clone()),
            json::Kind::Array(values) => J::Arr(values.iter().map(|v| Self::from(v, text)).collect()),
            json::Kind::Object(members) => J::Obj(members.iter().map(|m| (m.name.clone(), Self::from(&m.value, text))).collect()),
        }
    }

    pub fn obj() -> J {
        J::Obj(Vec::new())
    }

    /// This object with `key` set to `value`.
    pub fn with(mut self, key: &str, value: impl Into<J>) -> J {
        self.set(key, value);
        self
    }

    pub fn get(&self, key: &str) -> Option<&J> {
        #[cfg(test)]
        LOOKED.set(LOOKED.get() + 1);
        match self {
            J::Obj(members) => members.iter().find(|(name, _)| name == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Sets a member, where it is if there is one, else at the end; on
    /// anything but an object, nothing.
    pub fn set(&mut self, key: &str, value: impl Into<J>) {
        let value = value.into();
        if let J::Obj(members) = self {
            match members.iter_mut().find(|(name, _)| name == key) {
                Some((_, v)) => *v = value,
                None => members.push((key.to_owned(), value)),
            }
        }
    }

    /// Adds `more` to the words of member `key`, which begin with it where
    /// there are none.
    pub fn grow(&mut self, key: &str, more: &str) {
        let J::Obj(members) = self else { return };
        match members.iter_mut().find(|(name, _)| name == key) {
            Some((_, J::Str(words))) => words.push_str(more),
            _ => self.set(key, more),
        }
    }

    /// About how many bytes it takes in memory.
    pub fn weight(&self) -> usize {
        let inside = match self {
            J::Str(words) => words.len(),
            J::Arr(values) => values.iter().map(J::weight).sum(),
            J::Obj(members) => members.iter().map(|(name, value)| size_of::<String>() + name.len() + value.weight()).sum(),
            _ => 0,
        };
        size_of::<J>() + inside
    }

    pub fn remove(&mut self, key: &str) -> Option<J> {
        match self {
            J::Obj(members) => members.iter().position(|(name, _)| name == key).map(|at| members.remove(at).1),
            _ => None,
        }
    }

    pub fn str(&self, key: &str) -> Option<&str> {
        self.get(key)?.as_str()
    }

    pub fn num(&self, key: &str) -> Option<f64> {
        self.get(key)?.as_num()
    }

    pub fn arr(&self, key: &str) -> &[J] {
        self.get(key).map_or(&[], J::as_arr)
    }

    pub fn flag(&self, key: &str) -> bool {
        matches!(self.get(key), Some(J::Bool(true)))
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            J::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_num(&self) -> Option<f64> {
        match self {
            J::Num(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_arr(&self) -> &[J] {
        match self {
            J::Arr(values) => values,
            _ => &[],
        }
    }

    pub fn members(&self) -> &[(String, J)] {
        match self {
            J::Obj(members) => members,
            _ => &[],
        }
    }

    pub fn write(&self, out: &mut String) {
        match self {
            J::Null => out.push_str("null"),
            J::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            J::Num(n) if !n.is_finite() => out.push_str("null"),
            J::Num(n) if n.fract() == 0.0 && n.abs() < 9e15 => out.push_str(&(*n as i64).to_string()),
            J::Num(n) => out.push_str(&n.to_string()),
            J::Str(s) => quote(s, out),
            J::Arr(values) => {
                out.push('[');
                for (i, v) in values.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    v.write(out);
                }
                out.push(']');
            }
            J::Obj(members) => {
                out.push('{');
                for (i, (name, v)) in members.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    quote(name, out);
                    out.push(':');
                    v.write(out);
                }
                out.push('}');
            }
        }
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        self.write(&mut out);
        out
    }
}

/// `text` as a JSON string, its control characters escaped.
fn quote(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\u{0}'..='\u{1f}' => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            _ => out.push(c),
        }
    }
    out.push('"');
}

impl From<&str> for J {
    fn from(s: &str) -> J {
        J::Str(s.to_owned())
    }
}

impl From<String> for J {
    fn from(s: String) -> J {
        J::Str(s)
    }
}

impl From<&String> for J {
    fn from(s: &String) -> J {
        J::Str(s.clone())
    }
}

impl From<f64> for J {
    fn from(n: f64) -> J {
        J::Num(n)
    }
}

impl From<u64> for J {
    fn from(n: u64) -> J {
        J::Num(n as f64)
    }
}

impl From<usize> for J {
    fn from(n: usize) -> J {
        J::Num(n as f64)
    }
}

impl From<bool> for J {
    fn from(b: bool) -> J {
        J::Bool(b)
    }
}

impl From<Vec<J>> for J {
    fn from(values: Vec<J>) -> J {
        J::Arr(values)
    }
}

/// Milliseconds since 1970, as every time on the chat's lines is.
pub fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64)
}

/// How long `text` is in UTF-16 units, as a client counts `from`.
pub fn utf16(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_reads_and_writes_back_the_same_with_numbers_whole_where_they_are() {
        let line = r#"{"id":"i1","kind":"text","at":3,"x":12.5,"t":"a\"b\\c\nç🌙","b":[true,false,null],"o":{}}"#;
        let value = J::parse(line).unwrap();
        assert_eq!(value.text(), line);
        assert_eq!(value.num("at"), Some(3.0));
        assert_eq!(J::Num(1797000000000.0).text(), "1797000000000");
        assert_eq!(J::Str("\u{1}".into()).text(), "\"\\u0001\"");
        assert_eq!(utf16("a🌙ç"), 4);
    }
}

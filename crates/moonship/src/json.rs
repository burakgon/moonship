//! JSON as RFC 8259 has it, read strictly: the event an agent gives its
//! hooks, and an agent's settings file, which Moonship changes only where
//! it must. Every value keeps where it lies in the text, so that a change
//! touches those bytes and no others.

/// A value, and where it starts and ends in the text.
#[derive(Debug)]
pub struct Value {
    pub start: usize,
    pub end: usize,
    pub kind: Kind,
}

/// What a value is; of a literal or a number, only that, as nothing
/// Moonship reads needs more.
#[derive(Debug)]
pub enum Kind {
    Null,
    Bool,
    Number,
    String(String),
    Array(Vec<Value>),
    Object(Vec<Member>),
}

/// A member of an object, and where its name starts.
#[derive(Debug)]
pub struct Member {
    pub name: String,
    pub start: usize,
    pub value: Value,
}

impl Value {
    /// The value of the member called `name`, if this is an object with one.
    pub fn get(&self, name: &str) -> Option<&Value> {
        match &self.kind {
            Kind::Object(members) => members.iter().find(|member| member.name == name).map(|member| &member.value),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match &self.kind {
            Kind::String(text) => Some(text),
            _ => None,
        }
    }
}

/// How deep arrays and objects may nest.
const DEPTH: usize = 64;

/// The one value `text` holds, with nothing but whitespace around it, if
/// it is JSON and no object in it names a member twice: never a byte order
/// mark, a comment or a trailing comma, which some readers take.
pub fn parse(text: &str) -> Option<Value> {
    let mut parser = Parser { text: text.as_bytes(), at: 0, lenient: false };
    let value = parser.value(0)?;
    parser.space();
    (parser.at == text.len()).then_some(value)
}

/// As `parse`, for what an agent writes, which no person edits: nesting to
/// 512 deep, and a lone surrogate (a string cut inside a character, as
/// JavaScript cuts them) read as U+FFFD.
pub fn parse_lenient(text: &str) -> Option<Value> {
    let mut parser = Parser { text: text.as_bytes(), at: 0, lenient: true };
    let value = parser.value(0)?;
    parser.space();
    (parser.at == text.len()).then_some(value)
}

/// How deep what an agent writes may nest.
const DEPTH_LENIENT: usize = 512;

struct Parser<'a> {
    text: &'a [u8],
    at: usize,
    lenient: bool,
}

impl Parser<'_> {
    fn depth(&self) -> usize {
        if self.lenient { DEPTH_LENIENT } else { DEPTH }
    }

    fn space(&mut self) {
        while self.text.get(self.at).is_some_and(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn eat(&mut self, byte: u8) -> bool {
        let here = self.text.get(self.at) == Some(&byte);
        self.at += usize::from(here);
        here
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        self.space();
        let start = self.at;
        let kind = match *self.text.get(self.at)? {
            b'{' if depth < self.depth() => self.object(depth)?,
            b'[' if depth < self.depth() => self.array(depth)?,
            b'"' => Kind::String(self.string()?),
            b't' => self.word(b"true", Kind::Bool)?,
            b'f' => self.word(b"false", Kind::Bool)?,
            b'n' => self.word(b"null", Kind::Null)?,
            b'-' | b'0'..=b'9' => self.number()?,
            _ => return None,
        };
        Some(Value { start, end: self.at, kind })
    }

    fn word(&mut self, word: &[u8], kind: Kind) -> Option<Kind> {
        let here = self.text[self.at..].starts_with(word);
        self.at += if here { word.len() } else { 0 };
        here.then_some(kind)
    }

    fn digits(&mut self) -> usize {
        let from = self.at;
        while self.text.get(self.at).is_some_and(u8::is_ascii_digit) {
            self.at += 1;
        }
        self.at - from
    }

    fn number(&mut self) -> Option<Kind> {
        self.eat(b'-');
        if !self.eat(b'0') && self.digits() == 0 {
            return None;
        }
        if self.eat(b'.') && self.digits() == 0 {
            return None;
        }
        if self.eat(b'e') || self.eat(b'E') {
            let _ = self.eat(b'+') || self.eat(b'-');
            if self.digits() == 0 {
                return None;
            }
        }
        Some(Kind::Number)
    }

    /// A string, its escapes undone; a lone surrogate, which no UTF-8
    /// string can hold, makes it no good.
    fn string(&mut self) -> Option<String> {
        self.at += 1;
        let mut bytes = Vec::new();
        loop {
            let byte = *self.text.get(self.at)?;
            self.at += 1;
            match byte {
                b'"' => return String::from_utf8(bytes).ok(),
                b'\\' => {
                    let escaped = *self.text.get(self.at)?;
                    self.at += 1;
                    let char = match escaped {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => match self.hex()? {
                            high @ 0xd800..=0xdbff => {
                                let back = self.at;
                                let low = if self.eat(b'\\') && self.eat(b'u') { self.hex() } else { None };
                                match low {
                                    Some(low @ 0xdc00..=0xdfff) => char::from_u32(0x10000 + ((high - 0xd800) << 10) + (low - 0xdc00))?,
                                    _ if self.lenient => {
                                        self.at = back;
                                        '\u{fffd}'
                                    }
                                    _ => return None,
                                }
                            }
                            0xdc00..=0xdfff if self.lenient => '\u{fffd}',
                            unit => char::from_u32(unit)?,
                        },
                        _ => return None,
                    };
                    bytes.extend_from_slice(char.encode_utf8(&mut [0; 4]).as_bytes());
                }
                ..0x20 => return None,
                _ => bytes.push(byte),
            }
        }
    }

    /// The four hexadecimal digits of a `\u` escape.
    fn hex(&mut self) -> Option<u32> {
        let digits = self.text.get(self.at..self.at + 4)?;
        if !digits.iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
        self.at += 4;
        u32::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()
    }

    fn array(&mut self, depth: usize) -> Option<Kind> {
        self.at += 1;
        let mut elements = Vec::new();
        self.space();
        if self.eat(b']') {
            return Some(Kind::Array(elements));
        }
        loop {
            elements.push(self.value(depth + 1)?);
            self.space();
            if self.eat(b']') {
                return Some(Kind::Array(elements));
            }
            if !self.eat(b',') {
                return None;
            }
        }
    }

    fn object(&mut self, depth: usize) -> Option<Kind> {
        self.at += 1;
        let mut members: Vec<Member> = Vec::new();
        // Hooks usually have just a handful of fields. A tool request
        // or browser snapshot may contain thousands in one object.
        let mut names = std::collections::HashSet::new();
        self.space();
        if self.eat(b'}') {
            return Some(Kind::Object(members));
        }
        loop {
            self.space();
            let start = self.at;
            if self.text.get(self.at) != Some(&b'"') {
                return None;
            }
            let name = self.string()?;
            if members.len() == 16 {
                names.extend(members.iter().map(|m| m.name.clone()));
            }
            let repeated = if members.len() < 16 { members.iter().any(|m| m.name == name) } else { !names.insert(name.clone()) };
            if repeated { return None; }
            self.space();
            if !self.eat(b':') {
                return None;
            }
            let value = self.value(depth + 1)?;
            members.push(Member { name, start, value });
            self.space();
            if self.eat(b'}') {
                return Some(Kind::Object(members));
            }
            if !self.eat(b',') {
                return None;
            }
        }
    }
}

/// `text` as a JSON string.
pub fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for char in text.chars() {
        match char {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0}'..='\u{1f}' => out.push_str(&format!("\\u{:04x}", u32::from(char))),
            _ => out.push(char),
        }
    }
    out + "\""
}

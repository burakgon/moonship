//! The two ways agents write their own lists of servers, read into JSON:
//! TOML, as Codex's `config.toml` has it, and JSON as people write it, with
//! comments and a comma after the last. Read only: what is written into such
//! a file goes through the agent itself, or touches no byte but its own.

use crate::chat::js::J;

/// How deep the values of a file may lie in each other.
const DEPTH: usize = 32;

/// JSON with `//` and `/* */`, a comma after the last, and the mark some
/// editors begin a file with.
pub fn json(text: &str) -> Option<J> {
    let text = text.trim_start_matches('\u{feff}');
    if let Some(value) = J::parse_agent(text) {
        return Some(value);
    }
    let bytes = text.as_bytes();
    let mut plain = bytes.to_vec();
    // The comma that may be one too many: it comes after something.
    let (mut at, mut comma, mut after) = (0, None, false);
    while let Some(byte) = bytes.get(at) {
        match byte {
            b'"' => {
                at += 1;
                while bytes.get(at).is_some_and(|byte| *byte != b'"') {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
                (comma, after) = (None, true);
            }
            b'/' if matches!(bytes.get(at + 1), Some(b'/' | b'*')) => {
                let line = bytes[at + 1] == b'/';
                let end = if line { text[at..].find('\n') } else { text[at + 2..].find("*/").map(|end| end + 4) }.map_or(bytes.len(), |end| at + end);
                plain[at..end].fill(b' ');
                at = end;
                continue;
            }
            b',' => (comma, after) = (after.then_some(at), false),
            b'}' | b']' => {
                if let Some(comma) = comma.take() {
                    plain[comma] = b' ';
                }
                after = true;
            }
            byte if byte.is_ascii_whitespace() => {}
            _ => (comma, after) = (None, !matches!(byte, b'{' | b'[' | b':')),
        }
        at += 1;
    }
    J::parse_agent(std::str::from_utf8(&plain).ok()?)
}

/// TOML, whole or not at all. Dates, and numbers that are none in JSON, are
/// their text.
pub fn toml(text: &str) -> Option<J> {
    let mut reader = Toml { rest: text.trim_start_matches('\u{feff}') };
    let mut root = J::obj();
    let mut table: Vec<String> = Vec::new();
    loop {
        reader.blank();
        if reader.rest.is_empty() {
            return Some(root);
        }
        if reader.eat("[") {
            let one_of_many = reader.eat("[");
            table = reader.key()?;
            reader.eat(if one_of_many { "]]" } else { "]" }).then_some(())?;
            let place = down(&mut root, &table)?;
            if one_of_many {
                if *place == J::obj() {
                    *place = J::Arr(Vec::new());
                }
                let J::Arr(all) = place else { return None };
                all.push(J::obj());
            }
        } else {
            let key = reader.key()?;
            reader.eat("=").then_some(())?;
            let value = reader.value(0)?;
            put(down(&mut root, &table)?, &key, value)?;
        }
        reader.line_ends()?;
    }
}

/// The value that `path` leads to from `at`, made on the way where it is not
/// there: in a list of tables the last of them.
fn down<'a>(mut at: &'a mut J, path: &[String]) -> Option<&'a mut J> {
    for name in path {
        if let J::Arr(all) = at {
            at = all.last_mut()?;
        }
        let J::Obj(members) = at else { return None };
        let place = members.iter().position(|(known, _)| known == name).unwrap_or_else(|| {
            members.push((name.clone(), J::obj()));
            members.len() - 1
        });
        at = &mut members[place].1;
    }
    Some(at)
}

fn put(table: &mut J, key: &[String], value: J) -> Option<()> {
    let table = if let J::Arr(all) = table { all.last_mut()? } else { table };
    let (last, path) = key.split_last()?;
    let J::Obj(members) = down(table, path)? else { return None };
    if members.iter().any(|(known, _)| known == last) {
        return None;
    }
    members.push((last.clone(), value));
    Some(())
}

struct Toml<'a> {
    rest: &'a str,
}

impl Toml<'_> {
    fn eat(&mut self, word: &str) -> bool {
        let there = self.rest.strip_prefix(word);
        self.rest = there.unwrap_or(self.rest);
        there.is_some()
    }

    fn spaces(&mut self) {
        self.rest = self.rest.trim_start_matches([' ', '\t']);
    }

    /// Goes over empty lines and comments.
    fn blank(&mut self) {
        loop {
            self.rest = self.rest.trim_start_matches([' ', '\t', '\r', '\n']);
            if !self.rest.starts_with('#') {
                return;
            }
            self.rest = self.rest.split_once('\n').map_or("", |(_, rest)| rest);
        }
    }

    fn line_ends(&mut self) -> Option<()> {
        self.spaces();
        (self.rest.is_empty() || self.rest.starts_with(['\n', '\r', '#'])).then_some(())
    }

    /// The names of a key, with dots between them.
    fn key(&mut self) -> Option<Vec<String>> {
        let mut names = Vec::new();
        loop {
            self.spaces();
            names.push(if self.rest.starts_with(['"', '\'']) {
                self.string()?
            } else {
                let end = self.rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_').unwrap_or(self.rest.len());
                let (name, rest) = self.rest.split_at(end);
                self.rest = rest;
                (!name.is_empty()).then(|| name.to_owned())?
            });
            self.spaces();
            if !self.eat(".") {
                return Some(names);
            }
        }
    }

    fn value(&mut self, depth: usize) -> Option<J> {
        if depth > DEPTH {
            return None;
        }
        self.spaces();
        if self.rest.starts_with(['"', '\'']) {
            return self.string().map(J::Str);
        }
        if self.eat("[") {
            let mut all = Vec::new();
            loop {
                self.blank();
                if self.eat("]") {
                    return Some(J::Arr(all));
                }
                all.push(self.value(depth + 1)?);
                self.blank();
                if !self.eat(",") {
                    return self.eat("]").then_some(J::Arr(all));
                }
            }
        }
        if self.eat("{") {
            let mut table = J::obj();
            loop {
                self.blank();
                if self.eat("}") {
                    return Some(table);
                }
                let key = self.key()?;
                self.eat("=").then_some(())?;
                let value = self.value(depth + 1)?;
                put(&mut table, &key, value)?;
                self.blank();
                if !self.eat(",") {
                    return self.eat("}").then_some(table);
                }
            }
        }
        let end = self.rest.find([',', ']', '}', '#', '\n', '\r']).unwrap_or(self.rest.len());
        let (word, rest) = self.rest.split_at(end);
        self.rest = rest;
        match word.trim() {
            "" => None,
            "true" => Some(J::Bool(true)),
            "false" => Some(J::Bool(false)),
            word => Some(word.replace('_', "").parse().ok().filter(|number: &f64| number.is_finite()).map_or_else(|| J::from(word), J::Num)),
        }
    }

    /// A string in one of the four ways TOML writes one.
    fn string(&mut self) -> Option<String> {
        for quote in ["'''", "'"] {
            if self.eat(quote) {
                let (said, rest) = self.rest.split_once(quote).filter(|(said, _)| quote.len() == 3 || !said.contains('\n'))?;
                self.rest = rest;
                return Some(if quote.len() == 3 { without_first_break(said) } else { said }.to_owned());
            }
        }
        let many = self.eat("\"\"\"");
        if !many {
            self.eat("\"").then_some(())?;
        } else {
            self.rest = without_first_break(self.rest);
        }
        let mut said = String::new();
        loop {
            if many && self.eat("\"\"\"") {
                // Up to two quotes may stand before the three that end it.
                while self.rest.starts_with('"') && !said.ends_with("\"\"") {
                    self.eat("\"");
                    said.push('"');
                }
                return Some(said);
            }
            let c = self.rest.chars().next()?;
            self.rest = &self.rest[c.len_utf8()..];
            match c {
                '"' if !many => return Some(said),
                '\n' if !many => return None,
                '\\' => {
                    let c = self.rest.chars().next()?;
                    let after = &self.rest[c.len_utf8()..];
                    // A line that goes on below.
                    if many && (c.is_whitespace()) {
                        self.rest = self.rest.trim_start();
                        continue;
                    }
                    self.rest = after;
                    said.push(match c {
                        'b' => '\u{8}',
                        't' => '\t',
                        'n' => '\n',
                        'f' => '\u{c}',
                        'r' => '\r',
                        'e' => '\u{1b}',
                        '"' | '\\' => c,
                        'x' | 'u' | 'U' => {
                            let digits = after.get(
                                ..if c == 'x' {
                                    2
                                } else if c == 'u' {
                                    4
                                } else {
                                    8
                                },
                            )?;
                            self.rest = &after[digits.len()..];
                            char::from_u32(u32::from_str_radix(digits, 16).ok()?)?
                        }
                        _ => return None,
                    });
                }
                c => said.push(c),
            }
        }
    }
}

fn without_first_break(text: &str) -> &str {
    text.strip_prefix("\r\n").or_else(|| text.strip_prefix('\n')).unwrap_or(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codexs_file_reads_in_every_way_toml_has_of_writing_a_server() {
        let text = "\u{feff}# mine\nmodel = \"gpt-6\" # the one I like\nsaid = \"\"\"\\\n  one \\\n  two\"\"\"\n\n[mcp_servers.linear]\nurl = 'https://mcp.linear.app/mcp'\n\
                    http_headers = { \"X-Key\" = \"a # b\", Other = 'c' }\n[mcp_servers.\"my own\"] # with a space\ncommand = \"npx\"\nargs = [\n  \"-y\", # yes\n  \"pack\\u0061ge\",\n]\nstartup_timeout_sec = 1_0.5\n\
                    [mcp_servers.\"my own\".env]\nKEY = '''it's'''\n[projects.\"/home/u/web\"]\ntrust_level = \"trusted\"\n[[skills.config]]\npath = \"a\"\n[[skills.config]]\npath = \"b\"\nseen = 2026-12-24 08:00:00\n";
        let read = toml(text).unwrap();
        assert_eq!(read.str("said"), Some("one two"));
        let servers = read.get("mcp_servers").unwrap();
        assert_eq!(servers.get("linear").unwrap().text(), r#"{"url":"https://mcp.linear.app/mcp","http_headers":{"X-Key":"a # b","Other":"c"}}"#);
        assert_eq!(servers.get("my own").unwrap().text(), r#"{"command":"npx","args":["-y","package"],"startup_timeout_sec":10.5,"env":{"KEY":"it's"}}"#);
        assert_eq!(read.get("projects").unwrap().get("/home/u/web").unwrap().str("trust_level"), Some("trusted"));
        assert_eq!(read.get("skills").unwrap().text(), r#"{"config":[{"path":"a"},{"path":"b","seen":"2026-12-24 08:00:00"}]}"#);
        // The same server in dots, and in one line.
        for text in ["mcp_servers.a.command = \"x\"\nmcp_servers.a.args = []\n", "mcp_servers = { a = { command = \"x\", args = [] } }", "[mcp_servers]\na = { command = \"x\", args = [], }\r\n"] {
            assert_eq!(toml(text).unwrap().text(), r#"{"mcp_servers":{"a":{"command":"x","args":[]}}}"#, "{text}");
        }
        // What is none is none, and never half of it.
        for text in ["a = ", "a = \"x", "[a", "a = 1\na = 2", "a = [1, 2", "a = \"x\" b = 1", "= 1", "a = { b = 1", "a = \"\\q\"", "a.b = 1\na = 2"] {
            assert_eq!(toml(text), None, "{text}");
        }
        assert_eq!(toml("a = \"\"\"x\"\"\"\"\"").unwrap().text(), r#"{"a":"x\"\""}"#);
        assert!(toml(&format!("a = {}", "[".repeat(5000))).is_none());
    }

    #[test]
    fn json_as_people_write_it_reads() {
        let text = "\u{feff}{\n  // mine, not \"yours\"\n  \"a\": \"// no comment, }\", /* a , \n } */\n  \"b\": [1, 2, /* the last */ ],\n  \"c\": {\"d\": \"\\\"/*\", },\n}\n// the end";
        assert_eq!(json(text).unwrap().text(), r#"{"a":"// no comment, }","b":[1,2],"c":{"d":"\"/*"}}"#);
        for text in ["{\"a\": 1,, }", "{, }", "{\"a\": /* 1 }", "", "{\"a\": \"x", "{\"a\": \"x\\"] {
            assert_eq!(json(text), None, "{text}");
        }
        assert_eq!(json("{\"ı\": /* ş */ \"ğ\"}").unwrap().text(), "{\"ı\":\"ğ\"}");
    }
}

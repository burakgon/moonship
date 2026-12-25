//! The two ways agents write their own lists of servers, read into JSON:
//! TOML, as Codex's `config.toml` has it, and JSON as people write it, with
//! comments and a comma after the last. Read only: what is written into such
//! a file goes through the agent itself, or touches no byte but its own.

use crate::chat::js::J;
use std::collections::HashMap;
use std::ops::Range;

/// How deep the tables, names and values of TOML may lie in each other: what
/// goes over them goes as deep, in a file that came with a project as well.
const DEPTH: usize = 32;
/// How much of a file is read, in bytes and, of TOML, in names and values: one
/// that came with a project keeps no start of an agent waiting.
pub const LARGE: usize = 4 << 20;
const MANY: usize = 100_000;

/// Why a file was not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unread {
    /// It is no TOML.
    Not,
    Large,
}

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
    toml_or_why(text).ok()
}

/// The same, or why it is not read.
pub fn toml_or_why(text: &str) -> Result<J, Unread> {
    walked(text, |_, _, _| ())
}

/// What TOML says beside the tables of `mcp_servers` that `names` name, each
/// line of it that is not empty: a comment stands beside them wherever it is.
pub fn toml_beside(text: &str, names: &[&str]) -> Option<Vec<String>> {
    let mut theirs = Vec::new();
    walked(text, |path, at, comments| {
        if matches!(path, [servers, name, ..] if servers == "mcp_servers" && names.contains(&name.as_str())) {
            theirs.push((at, comments.join("\n")));
        }
    })
    .ok()?;
    let mut rest = text.to_owned();
    for (at, comments) in theirs.into_iter().rev() {
        rest.replace_range(at, &comments);
    }
    Some(rest.lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_owned).collect())
}

/// Whether TOML has all of `mcp_servers` in one pair of braces.
pub fn toml_in_braces(text: &str) -> bool {
    let mut braces = false;
    let _ = walked(text, |path, at, _| braces |= path == ["mcp_servers"] && !text[at].starts_with('['));
    braces
}

/// Reads TOML, and tells of each header and each key with its value the whole
/// name, where it stands, and the comments within it.
fn walked(text: &str, each: impl FnMut(&[String], Range<usize>, &[&str])) -> Result<J, Unread> {
    if text.len() > LARGE {
        return Err(Unread::Large);
    }
    let mut reader = Toml { rest: text.trim_start_matches('\u{feff}'), comments: Vec::new(), left: MANY };
    reader.all(text, each).ok_or(if reader.left == 0 { Unread::Large } else { Unread::Not })
}

/// Where the names of each table stand, by the places that lead to it: a file
/// of thousands is read in the time its length takes.
#[derive(Default)]
struct Names(HashMap<Vec<usize>, HashMap<String, usize>>);

impl Names {
    /// Those of the table at `way`, which has `members`.
    fn of(&mut self, way: &[usize], members: &[(String, J)]) -> &mut HashMap<String, usize> {
        self.0.entry(way.to_vec()).or_insert_with(|| members.iter().enumerate().map(|(at, (name, _))| (name.clone(), at)).collect())
    }

    /// The value that `path` leads to from `at`, made on the way where it is
    /// not there: in a list of tables the last of them. `way` leads to `at`,
    /// and then to that value.
    fn down<'a>(&mut self, mut at: &'a mut J, way: &mut Vec<usize>, path: &[String]) -> Option<&'a mut J> {
        for name in path {
            let J::Obj(members) = newest(at, way)? else { return None };
            let names = self.of(way, members);
            let place = *names.entry(name.clone()).or_insert(members.len());
            if place == members.len() {
                members.push((name.clone(), J::obj()));
            }
            way.push(place);
            at = &mut members[place].1;
        }
        Some(at)
    }

    /// Puts `value` under `key` into the table at `way`, unless it has one of
    /// that name.
    fn put(&mut self, table: &mut J, way: &mut Vec<usize>, key: &[String], value: J) -> Option<()> {
        let table = newest(table, way)?;
        let (last, path) = key.split_last()?;
        let J::Obj(members) = self.down(table, way, path)? else { return None };
        if self.of(way, members).insert(last.clone(), members.len()).is_some() {
            return None;
        }
        members.push((last.clone(), value));
        Some(())
    }
}

/// `at` itself, or of a list of tables the last.
fn newest<'a>(at: &'a mut J, way: &mut Vec<usize>) -> Option<&'a mut J> {
    let J::Arr(all) = at else { return Some(at) };
    way.push(all.len());
    all.last_mut()
}

struct Toml<'a> {
    rest: &'a str,
    /// Those it went over since this was emptied.
    comments: Vec<&'a str>,
    /// How many more names and values it reads.
    left: usize,
}

impl<'a> Toml<'a> {
    fn all(&mut self, text: &str, mut each: impl FnMut(&[String], Range<usize>, &[&str])) -> Option<J> {
        let (mut root, mut names) = (J::obj(), Names::default());
        let mut table: Vec<String> = Vec::new();
        loop {
            self.blank();
            if self.rest.is_empty() {
                return Some(root);
            }
            let start = text.len() - self.rest.len();
            self.comments.clear();
            let mut way = Vec::new();
            if self.eat("[") {
                let one_of_many = self.eat("[");
                table = self.key()?;
                self.eat(if one_of_many { "]]" } else { "]" }).then_some(())?;
                let place = names.down(&mut root, &mut way, &table)?;
                if one_of_many {
                    if *place == J::obj() {
                        *place = J::Arr(Vec::new());
                    }
                    let J::Arr(all) = place else { return None };
                    all.push(J::obj());
                }
                each(&table, start..text.len() - self.rest.len(), &self.comments);
            } else {
                let key = self.key()?;
                self.eat("=").then_some(())?;
                let value = self.value(table.len() + key.len())?;
                let place = names.down(&mut root, &mut way, &table)?;
                names.put(place, &mut way, &key, value)?;
                each(&[table.as_slice(), &key].concat(), start..text.len() - self.rest.len(), &self.comments);
            }
            self.line_ends()?;
        }
    }

    /// One more name or value; none where that is one too many.
    fn counts(&mut self) -> Option<()> {
        self.left = self.left.saturating_sub(1);
        (self.left > 0).then_some(())
    }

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
            let (comment, rest) = self.rest.split_once('\n').unwrap_or((self.rest, ""));
            self.comments.push(comment);
            self.rest = rest;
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
            self.counts()?;
            if names.len() == DEPTH {
                return None;
            }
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
        self.counts()?;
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
            let (mut table, mut names) = (J::obj(), Names::default());
            loop {
                self.blank();
                if self.eat("}") {
                    return Some(table);
                }
                let key = self.key()?;
                self.eat("=").then_some(())?;
                let value = self.value(depth + key.len())?;
                names.put(&mut table, &mut Vec::new(), &key, value)?;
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
        if self.eat("'''") {
            let (said, rest) = self.rest.split_once("'''")?;
            self.rest = rest;
            return Some(without_first_break(said).to_owned() + self.more_of('\''));
        }
        if self.eat("'") {
            let (said, rest) = self.rest.split_once('\'').filter(|(said, _)| !said.contains('\n'))?;
            self.rest = rest;
            return Some(said.to_owned());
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
                return Some(said + self.more_of('"'));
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

    /// The one or two quotes that may stand before the three that end a
    /// string: they come after them, as those are found first.
    fn more_of(&mut self, quote: char) -> &'a str {
        let (said, rest) = self.rest.split_at(self.rest.chars().take(2).take_while(|c| *c == quote).count());
        self.rest = rest;
        said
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
            assert_eq!(toml_or_why(text), Err(Unread::Not), "{text}");
        }
        // Up to two quotes may stand before the three that end it.
        for (text, said) in [("\"\"\"x\"\"\"\"\"", "x\"\""), ("\"\"\"\\\"\\\"\"\"\"\"", "\"\"\""), ("'''it''''", "it'"), ("'''x'''''", "x''"), ("''''''", ""), ("''", "")] {
            assert_eq!(toml(&format!("a = {text}\nb = 1")).unwrap().str("a"), Some(said), "{text}");
        }
    }

    /// A file that comes with a project may be anything: it ends no program
    /// that reads it, and keeps it for no time worth a word.
    #[test]
    fn a_file_of_any_depth_and_length_is_read_or_refused_at_once() {
        for (text, reads) in [
            (format!("a = {}{}", "[".repeat(DEPTH), "]".repeat(DEPTH)), true),
            (format!("{}a = 1", "a.".repeat(DEPTH - 1)), true),
            (format!("a = {}{}", "[".repeat(DEPTH + 1), "]".repeat(DEPTH + 1)), false),
            (format!("{}a = 1", "a.".repeat(DEPTH)), false),
            (format!("[{0}a]\n{0}a = {1}1{2}", "a.".repeat(12), "[".repeat(12), "]".repeat(12)), false),
            (format!("a = {}", "[".repeat(200_000)), false),
            (format!("a = {}", "{a=".repeat(200_000)), false),
            (format!("{}a = 1", "a.".repeat(200_000)), false),
            (format!("[{}a]", "a.".repeat(200_000)), false),
        ] {
            assert_eq!(toml_or_why(&text).map(|_| ()), if reads { Ok(()) } else { Err(Unread::Not) }, "{}", &text[..40]);
        }
        let took = |text: &str| {
            let began = crate::sys::worked();
            let read = toml_or_why(text).map(|read| read.members().len());
            (read, crate::sys::worked() - began)
        };
        let projects = |many: usize| (0..many).map(|at| format!("[projects.\"/work/of/mine/{at}\"]\ntrust_level = \"trusted\"\n")).collect::<String>();
        let (read, took_long) = took(&projects(20_000));
        assert_eq!(read, Ok(1));
        assert!(took_long < std::time::Duration::from_secs(3), "{took_long:?}");
        for text in [projects(40_000), format!("a = [{}]", "1,".repeat(200_000)), " ".repeat(LARGE + 1)] {
            let (read, took_long) = took(&text);
            assert_eq!(read, Err(Unread::Large));
            assert!(took_long < std::time::Duration::from_secs(3), "{took_long:?}");
        }
        // Each name of a table is there once, also of one with thousands.
        let keys: String = (0..10_000).map(|at| format!("k{at} = 1\n")).collect();
        assert_eq!(toml(&keys).unwrap().members().len(), 10_000);
        assert_eq!(toml_or_why(&format!("{keys}k77 = 2")), Err(Unread::Not));
        for text in ["a = { b = 1 }\n[a]\nb = 2", "a = { b = 1, b = 2 }", "[[a]]\nb = 1\nb = 2", "[[a]]\nb = 1\n[[a]]\nb = 1\nc.d = 1\nc.d = 2"] {
            assert_eq!(toml_or_why(text), Err(Unread::Not), "{text}");
        }
    }

    #[test]
    fn what_stands_beside_a_server_is_told_with_every_comment() {
        let text = "\u{feff}# mine\nmodel = \"gpt-6\"\n\n[mcp_servers.a] # of a\ncommand = \"x\" # why\n# in a\nargs = [\n  \"-y\", # in its words\n]\n[mcp_servers.a.env]\nKEY = \"1\"\n\n[mcp_servers.b]\nurl = \"u\"\n# the end";
        let beside = |names: &[&str]| toml_beside(text, names).unwrap().join("|");
        assert_eq!(beside(&["a"]), "\u{feff}# mine|model = \"gpt-6\"|# of a|# why|# in a|# in its words|[mcp_servers.b]|url = \"u\"|# the end");
        assert_eq!(beside(&["b", "c"]), beside(&[]).replace("[mcp_servers.b]|url = \"u\"|", ""));
        assert_eq!(toml_beside("a = ", &[]), None);
        assert_eq!(toml_beside("mcp_servers.a.url = 'x'\n[mcp_servers]\nb = { url = 'y' }", &["a", "b"]).unwrap(), ["[mcp_servers]"]);
        for (text, braces) in [("mcp_servers = { a = { url = 'x' } }", true), ("[x]\nmcp_servers = {}", false), (text, false), ("[mcp_servers]\na = { url = 'x' }", false)] {
            assert_eq!(toml_in_braces(text), braces, "{text}");
        }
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

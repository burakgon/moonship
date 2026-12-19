//! Go to Heading or Definition (⇧⌘O): the headings of Markdown and the
//! definitions of code, by the words that make them, in the families of
//! languages the colouring knows; found as they are typed, Return goes
//! to the line. Read from the text as it is, unsaved edits and all.
use super::{
    Files,
    syntax::{self, Language},
};
use crate::app::{
    picker::{Face, Item, Pick, Picker},
    search::fold,
    sidebar::Rect,
    theme::Theme,
};
use desktop::window::{Event, View};
use std::borrow::Cow;

/// The most a file's outline holds.
const MOST: usize = 5000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Entry {
    pub name: String,
    pub kind: &'static str,
    /// From 0.
    pub line: usize,
    /// What it is in: the heading over it, the type it belongs to.
    pub within: String,
}

pub(super) struct Outline {
    pub picker: Picker,
    entries: Vec<Entry>,
    found: Vec<usize>,
}

/// The words that make a definition, and what each is called.
const KINDS: [(&str, &str); 22] = [
    ("fn", "function"),
    ("func", "function"),
    ("function", "function"),
    ("def", "function"),
    ("fun", "function"),
    ("class", "class"),
    ("struct", "struct"),
    ("enum", "enum"),
    ("trait", "trait"),
    ("interface", "interface"),
    ("protocol", "protocol"),
    ("impl", "impl"),
    ("extension", "extension"),
    ("mod", "module"),
    ("module", "module"),
    ("namespace", "namespace"),
    ("type", "type"),
    ("object", "object"),
    ("union", "union"),
    ("macro_rules!", "macro"),
    ("record", "record"),
    ("actor", "actor"),
];

/// What may stand before those words.
const BEFORE: [&str; 22] = [
    "pub", "export", "default", "async", "static", "private", "public", "protected", "internal", "abstract", "final", "open",
    "override", "unsafe", "const", "extern", "inline", "data", "sealed", "declare", "fileprivate", "mutating",
];

fn identifier(text: &str) -> &str {
    let end = text.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$')).unwrap_or(text.len());
    &text[..end]
}

/// The definition a line of code makes, if any: its kind and name.
fn definition(line: &str) -> Option<(&'static str, String)> {
    let mut rest = line.trim_start();
    loop {
        let word = rest.split(|c: char| c.is_whitespace()).next()?;
        let bare = word.split('(').next().unwrap_or(word);
        if BEFORE.contains(&bare) || word.starts_with('"') {
            rest = rest[word.len()..].trim_start();
            continue;
        }
        let (_, kind) = KINDS.iter().find(|(w, _)| *w == word)?;
        rest = rest[word.len()..].trim_start();
        break Some(match *kind {
            // `impl Trait for Type`, `extension Type: Protocol`: all of it.
            "impl" | "extension" => (kind, rest.split(['{', ';']).next().unwrap_or(rest).split(" where ").next().unwrap_or("").trim().to_owned()),
            _ => {
                // A Go method names its receiver first.
                let rest = if rest.starts_with('(') { rest.split_once(')').map_or("", |(_, r)| r.trim_start()) } else { rest };
                let name = identifier(rest.trim_start_matches('*'));
                if name.is_empty() || name.len() > 200 {
                    return None;
                }
                // Not a call, as `type(x)` in Python.
                if rest.get(name.len()..).is_some_and(|after| after.trim_start().starts_with('(')) && *kind == "type" {
                    return None;
                }
                (kind, name.to_owned())
            }
        });
    }
}

/// The headings or the definitions of the file at `path`.
pub(super) fn entries(path: &str, text: &str) -> Vec<Entry> {
    let language = syntax::language(path);
    let mut out = Vec::new();
    // What each level of headings, or of indentation, is in.
    let mut over: Vec<(usize, String)> = Vec::new();
    let mut fenced = false;
    for (n, line) in text.lines().enumerate() {
        if out.len() >= MOST {
            break;
        }
        if matches!(language, Language::Markdown) {
            if line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~") {
                fenced = !fenced;
            }
            let hashes = line.bytes().take_while(|&b| b == b'#').count();
            if fenced || !(1..=6).contains(&hashes) || !line[hashes..].starts_with(' ') {
                continue;
            }
            let name = line[hashes..].trim().trim_end_matches('#').trim().to_owned();
            over.retain(|(level, _)| *level < hashes);
            let within = over.iter().map(|(_, name)| name.as_str()).collect::<Vec<_>>().join(" › ");
            over.push((hashes, name.clone()));
            out.push(Entry { name, kind: "heading", line: n, within });
            continue;
        }
        if matches!(language, Language::Plain | Language::Data) {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") || trimmed.starts_with('#') && !matches!(language, Language::Slash) || trimmed.starts_with('*') {
            continue;
        }
        let Some((kind, name)) = definition(line) else { continue };
        over.retain(|(at, _)| *at < indent);
        let within = over.last().map(|(_, name)| name.clone()).unwrap_or_default();
        if matches!(kind, "impl" | "class" | "struct" | "enum" | "trait" | "interface" | "protocol" | "extension" | "module" | "namespace" | "object" | "actor" | "record") {
            over.push((indent, name.clone()));
        }
        out.push(Entry { name, kind, line: n, within });
    }
    out
}

impl Outline {
    fn find(&mut self) {
        let key = fold(self.picker.text.value.trim());
        self.found = (0..self.entries.len()).filter(|&i| key.is_empty() || fold(&self.entries[i].name).contains(&key)).collect();
    }

    fn item(&self, at: usize) -> Item<'_> {
        let entry = self.found.get(at).and_then(|&i| self.entries.get(i));
        Item {
            face: Face::None,
            name: Cow::Borrowed(entry.map_or("", |e| e.name.as_str())),
            aside: Cow::Borrowed(entry.map_or("", |e| e.within.as_str())),
            end: Cow::Owned(entry.map_or_else(String::new, |e| format!("{} · line {}", e.kind, e.line + 1))),
            ink: None,
            state: None,
        }
    }
}

impl Files {
    /// Opens it on the file's text, at the entry the cursor is in.
    pub(super) fn open_outline(&mut self, head: Rect) {
        let Some(e) = self.current() else { return };
        let entries = entries(&e.doc.path, &e.field.value);
        let line = e.line(e.field.cursor);
        let at = entries.iter().rposition(|entry| entry.line <= line).unwrap_or(0);
        let mut outline = Outline { picker: Picker::on(at), found: Vec::new(), entries };
        outline.picker.under = Some(head);
        outline.find();
        self.outline = Some(outline);
    }

    fn outline_layout(&self, outline: &Outline, scale: f64) -> crate::app::picker::Layout {
        outline.picker.lay_out(self.window, scale, (outline.found.len(), outline.entries.len()), None)
    }

    pub(super) fn outline_input(&mut self, view: View, event: &Event, scale: f64) -> bool {
        let Some(outline) = &self.outline else { return false };
        let layout = self.outline_layout(outline, scale);
        let Some(outline) = &mut self.outline else { return false };
        match outline.picker.input(view, event, &layout) {
            Pick::Typed => {
                outline.find();
                outline.picker.reset();
            }
            Pick::Take(at) => {
                let line = outline.found.get(at).and_then(|&i| outline.entries.get(i)).map(|e| e.line);
                self.outline = None;
                if let (Some(line), Some(e)) = (line, self.current_mut()) {
                    e.goto(line + 1);
                }
            }
            Pick::Close | Pick::Back => self.outline = None,
            Pick::Done | Pick::Stay => {}
        }
        view.request_frame();
        true
    }

    pub(super) fn draw_outline(&self, scale: f64, theme: &Theme, marks: &mut Vec<crate::app::renderer::Mark<'static>>) -> Option<Rect> {
        let outline = self.outline.as_ref()?;
        let layout = self.outline_layout(outline, scale);
        let empty = if outline.entries.is_empty() { "No headings or definitions in this file" } else { "None of that name" };
        Some(outline.picker.draw(&layout, theme, "Go to a heading or definition", empty, None, |at| outline.item(at), marks))
    }

    pub(super) fn describe_outline(&self, scale: f64, out: &mut String) {
        if let Some(outline) = &self.outline {
            let layout = self.outline_layout(outline, scale);
            out.push_str(&outline.picker.describe(&layout, |at| outline.item(at)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outline_reads_headings_and_definitions() {
        let md = entries("README.md", "# Orbit\n```\n# not\n```\n## Running it\n#hashtag\n");
        assert_eq!(md.iter().map(|e| (e.name.as_str(), e.line, e.within.as_str())).collect::<Vec<_>>(), [("Orbit", 0, ""), ("Running it", 4, "Orbit")]);
        let rs = entries("main.rs", "pub(crate) struct System {\n}\nimpl System {\n    pub async fn planets(&self) {}\n}\n// fn not\nmacro_rules! orbit {}\n");
        assert_eq!(
            rs.iter().map(|e| (e.kind, e.name.as_str(), e.within.as_str())).collect::<Vec<_>>(),
            [("struct", "System", ""), ("impl", "System", ""), ("function", "planets", "System"), ("macro", "orbit", "")]
        );
        let go = entries("main.go", "func (s *System) Planets() []Planet {\ntype Planet struct {\n");
        assert_eq!(go.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Planets", "Planet"]);
        let py = entries("orbit.py", "class Orbit:\n    def draw(self):\n# def not\n");
        assert_eq!(py.iter().map(|e| (e.name.as_str(), e.within.as_str())).collect::<Vec<_>>(), [("Orbit", ""), ("draw", "Orbit")]);
    }
}

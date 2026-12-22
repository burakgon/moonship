//! Find through every file of the page: its count, the files it is in, a
//! folded file opening when its match is gone to.
use super::{Changes, Diff, Kind, TextField, View, page::Load};
use crate::app::search::search_line;
use crate::letters::meant;
use std::ops::Range;

const MOST: usize = 10_000;

/// A match: in which file of the page, which of its lines, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Hit {
    pub file: usize,
    pub line: usize,
    pub span: Range<usize>,
}

fn find(diff: &Diff, file: usize, query: &str, limit: usize) -> Vec<Hit> {
    let mut hits = vec![];
    for (line, row) in diff.lines.iter().enumerate() {
        if hits.len() >= limit || query.is_empty() {
            break;
        }
        if !matches!(row.kind, Kind::Hunk | Kind::Info) {
            search_line(&row.text, query, meant, |span| {
                hits.push(Hit { file, line, span });
                hits.len() < limit
            });
        }
    }
    hits
}

#[derive(Default)]
pub(super) struct Find {
    pub field: TextField,
    pub open: bool,
    pub typing: bool,
    /// The match has to come in sight with the next frame.
    pub reveal: bool,
    hits: Vec<Hit>,
    focused: Option<usize>,
    /// Not everything was looked through: too many matches, or files not
    /// read yet.
    partly: bool,
}

impl Find {
    pub fn close(&mut self) {
        let field = std::mem::take(&mut self.field);
        *self = Find { field, ..Find::default() };
        self.field.clear_composing();
    }

    pub fn current(&self) -> Option<&Hit> {
        self.hits.get(self.focused?)
    }

    /// The matches in a line of a file, in their order.
    pub fn row(&self, file: usize, line: usize) -> &[Hit] {
        let hits = &self.hits;
        let first = hits.partition_point(|hit| (hit.file, hit.line) < (file, line));
        let count = hits[first..].partition_point(|hit| (hit.file, hit.line) == (file, line));
        &hits[first..first + count]
    }

    /// How many matches a file has.
    pub fn in_file(&self, file: usize) -> usize {
        if !self.open {
            return 0;
        }
        let first = self.hits.partition_point(|hit| hit.file < file);
        self.hits[first..].partition_point(|hit| hit.file == file)
    }

    fn files(&self) -> usize {
        let mut files: Vec<usize> = self.hits.iter().map(|hit| hit.file).collect();
        files.dedup();
        files.len()
    }

    pub fn status(&self) -> String {
        if !self.open {
            return String::new();
        }
        match (self.field.value.is_empty(), self.hits.len()) {
            (true, _) => String::new(),
            (_, 0) if self.partly => "Searching…".into(),
            (_, 0) => "No match".into(),
            (_, count) => {
                let more = if self.partly { "+" } else { "" };
                let files = match self.files() {
                    1 => "1 file".to_owned(),
                    files => format!("{files} files"),
                };
                format!("{} of {count}{more} · {files}", self.focused.map_or(0, |at| at + 1))
            }
        }
    }

    /// What the list of files says of the matches.
    pub fn files_words(&self) -> Option<String> {
        if !self.open || self.hits.is_empty() {
            return None;
        }
        let term = &self.field.value;
        Some(match self.files() {
            1 => format!("Matches of “{term}” are in 1 file."),
            files => format!("Matches of “{term}” are in {files} files."),
        })
    }
}

impl Changes {
    pub(super) fn start_find(&mut self, view: View) {
        let open = std::mem::replace(&mut self.find.open, true);
        self.find.typing = true;
        self.filtering = false;
        self.find.field.select_all();
        if !open {
            self.scan(view);
        }
        self.dirty = true;
    }

    /// Looks for what is written now through every file read; those not
    /// read yet are asked for.
    pub(super) fn scan(&mut self, view: View) {
        let current = self.find.current().cloned();
        self.find.reveal = false;
        self.clear_choice();
        let term = self.find.field.value.clone();
        let mut hits = Vec::new();
        let mut partly = false;
        for (at, section) in self.sections.iter().enumerate() {
            match &section.load {
                Load::Here(diff) => {
                    let left = MOST.saturating_sub(hits.len());
                    if left == 0 {
                        partly = true;
                        break;
                    }
                    hits.extend(find(diff, at, &term, left));
                }
                Load::Waiting if !term.is_empty() => {
                    partly = true;
                    if let Some(loader) = &self.reading {
                        let _ = loader.want.send(at);
                    }
                }
                _ => {}
            }
        }
        self.find.partly = partly;
        // The match gone to stays the one gone to, where it is still one.
        let focused = current.and_then(|hit| hits.iter().position(|other| *other == hit)).or_else(|| {
            // Otherwise the first at or under the page's top.
            let front = self.front().unwrap_or(0);
            hits.iter().position(|hit| hit.file >= front).or((!hits.is_empty()).then_some(0))
        });
        self.find.hits = hits;
        self.find.focused = focused;
        self.show_hit();
        self.dirty = true;
        view.request_frame();
    }

    /// A file came while find is open: its matches join the others.
    pub(super) fn find_more(&mut self, at: usize) {
        let term = self.find.field.value.clone();
        if term.is_empty() {
            return;
        }
        let current = self.find.current().cloned();
        self.find.hits.retain(|hit| hit.file != at);
        if let Some(diff) = self.sections.get(at).and_then(|section| section.diff()) {
            let left = MOST.saturating_sub(self.find.hits.len());
            let more = find(diff, at, &term, left);
            let place = self.find.hits.partition_point(|hit| hit.file < at);
            self.find.hits.splice(place..place, more);
        }
        self.find.partly = self.sections.iter().any(|section| matches!(section.load, Load::Waiting)) || self.find.hits.len() >= MOST;
        let had = self.find.focused.is_some();
        self.find.focused = match current {
            Some(hit) => self.find.hits.iter().position(|other| *other == hit),
            None => (!self.find.hits.is_empty()).then_some(0),
        };
        if !had && self.find.focused.is_some() {
            self.show_hit();
        }
    }

    pub(super) fn find_wake(&mut self, _view: View) {}

    pub(super) fn step_hit(&mut self, back: bool) {
        let count = self.find.hits.len();
        if count > 0 {
            let at = self.find.focused.unwrap_or_default();
            self.find.focused = Some(if back { at + count - 1 } else { at + 1 } % count);
            self.show_hit();
        }
    }

    /// Brings the match in sight, its file opened where it was folded.
    fn show_hit(&mut self) {
        let Some(file) = self.find.current().map(|hit| hit.file) else { return };
        if let Some(section) = self.sections.get_mut(file)
            && !section.open
        {
            section.open = true;
            self.dirty = true;
        }
        self.find.reveal = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_original_ranges_in_normalized_unicode() {
        for (text, term, found) in [
            ("İSTANBUL ve İstanbul", "istanbul", vec!["İSTANBUL", "İstanbul"]),
            ("Öğe Şağ Ğöl", "go l", vec![]),
            ("Öğe Şağ Ğöl", "gol", vec!["Ğöl"]),
            ("Öğe Şag\u{306} G\u{306}öl", "gol", vec!["G\u{306}öl"]),
            ("HelloHello", "hello", vec!["Hello", "Hello"]),
            ("文🌙文", "文", vec!["文", "文"]),
            ("a 👩🏽‍💻 b", "👩", vec!["👩🏽‍💻"]),
            ("a 👩🏽‍💻 b", "💻 b", vec!["👩🏽‍💻 b"]),
        ] {
            let mut matches = vec![];
            search_line(text, term, meant, |r| {
                matches.push(&text[r]);
                true
            });
            assert_eq!(matches, found);
        }
    }
}

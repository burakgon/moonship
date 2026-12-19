//! Open files and the review of changes have tabs after the Terminals'.
//! File keys are local to the window. They can never be mistaken for a
//! Terminal number on a Core.
use super::*;
use std::fmt::Write as _;

#[derive(Clone, PartialEq, Eq)]
pub struct Document {
    pub key: u64,
    pub review: bool,
    /// A pull request's tab (0.31): its name is in `path`, "#128 Title".
    pub pull: bool,
    pub path: String,
    pub edited: bool,
    pub active: bool,
    pub split: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Select(u64),
    Close(u64),
    /// Puts the file in front beside the Terminal, or back.
    Split(u64),
}

impl Document {
    /// Include exactly as many parent components as distinguish this file
    /// from its neighbours. Keep the discriminating component at the left
    /// so it is still visible when the end of a tab is ellipsized.
    pub(super) fn label(&self, documents: &[Self]) -> &str {
        if self.review || self.pull {
            return &self.path;
        }
        let parents = documents
            .iter()
            .filter(|other| other.key != self.key)
            .map(|other| {
                self.path
                    .rsplit('/')
                    .zip(other.path.rsplit('/'))
                    .take_while(|(a, b)| a == b)
                    .count()
            })
            .max()
            .unwrap_or(0);
        self.path
            .rmatch_indices('/')
            .nth(parents)
            .map_or(&self.path, |(i, _)| &self.path[i + 1..])
    }
}

impl Bar {
    pub fn can_dock_file(&self) -> bool {
        let area = self.main_area();
        self.focus().is_some()
            && area.width as f64 >= 620. * self.scale
            && area.height as f64 >= 195. * self.scale
    }

    pub fn file_dock(&self) -> Option<Rect> {
        let share = self.documents.iter().find(|d| d.active)?.split?;
        let area = self.main_area();
        if (area.width as f64) < 620. * self.scale || (area.height as f64) < 195. * self.scale || self.focus().is_none()
        {
            return None;
        }
        let min = (285. * self.scale).round() as i32;
        let width = ((i64::from(area.width) * i64::from(share) + 5000) / 10000) as i32;
        let width = width.clamp(min, area.width - min);
        Some(Rect {
            x: area.x + area.width - width,
            width,
            ..area
        })
    }

    pub fn file_divider(&self) -> Option<Rect> {
        let panel = self.file_dock()?;
        let width = (9. * self.scale).round() as i32;
        Some(Rect {
            x: panel.x - width + 1,
            width,
            ..panel
        })
    }

    pub fn file_replaces_terminal(&self) -> bool {
        self.documents.iter().any(|d| d.active) && self.file_dock().is_none()
    }
    pub fn open_documents(&self) -> &[Document] {
        &self.documents
    }
    pub fn set_documents(&mut self, entries: Vec<Document>) -> bool {
        if self.documents == entries {
            return false;
        }
        self.documents = entries;
        true
    }

    pub(super) fn document(&self, key: u64) -> Option<&Document> {
        self.documents.iter().find(|d| d.key == key)
    }
    /// Where the file in front is read and edited.
    pub fn file_area(&self) -> Rect {
        self.file_dock().unwrap_or_else(|| self.main_area())
    }

    /// The file the strip's split button puts beside the Terminal, or back.
    fn splits(&self) -> Option<u64> {
        let document = self.documents.iter().find(|document| document.active && !document.review)?;
        (self.file_dock().is_some() || self.can_dock_file()).then_some(document.key)
    }

    pub fn document_at(&self, x: f64, y: f64) -> Option<Action> {
        if let Some((key, cross)) = self.file_at(x, y) {
            return Some(if cross { Action::Close(key) } else { Action::Select(key) });
        }
        if self.owns(x) || self.panel_covers(x) || !self.split_button().is_some_and(|rect| rect.contains(x, y)) {
            return None;
        }
        self.splits().map(Action::Split)
    }

    pub fn close_document(&self, key: u64) -> Option<Rect> {
        self.file_tabs().find(|&(tab, ..)| tab == key).map(|(_, _, cross)| cross)
    }

    pub fn document_tip(&self, x: f64, y: f64) -> Option<&str> {
        Some(match self.document_at(x, y)? {
            Action::Select(key) => &self.document(key)?.path,
            Action::Close(key) if self.document(key)?.review => "Close review",
            Action::Close(key) if self.document(key)?.pull => "Close pull request",
            Action::Split(key) if self.document(key).is_some_and(|d| d.pull) && self.file_dock().is_some() => "Move the pull request back to its tab",
            Action::Split(key) if self.document(key).is_some_and(|d| d.pull) => "Show the pull request beside the chat",
            Action::Close(_) => "Close file",
            Action::Split(_) if self.file_dock().is_some() => "Move the file back to its tab",
            Action::Split(_) => "Show the file beside the terminal",
        })
    }

    /// The icon and name of a file's tab. One with changes that are not
    /// saved has a dot in place of its icon.
    pub(super) fn document_face(&self, key: u64, r: Rect, ink: Rgb, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let Some(document) = self.document(key) else { return };
        let mut p = Paint { marks, scale: self.scale };
        let icon = Rect { x: r.x + p.px(10.), width: p.px(14.), ..r };
        if document.edited {
            let side = p.px(7.);
            p.fill(Rect { x: icon.x + (icon.width - side) / 2, y: icon.y + (icon.height - side) / 2, width: side, height: side }, 4., tint(theme.accent(), 255));
        } else {
            let mark = if document.review { Icon::Branch } else if document.pull { Icon::PullRequest } else { Icon::File };
            p.sized(icon, mark, 14., theme.chrome.secondary);
        }
        let x = r.x + p.px(32.);
        p.text(Rect { x, width: r.x + r.width - p.px(10.) - x, ..r }, document.label(&self.documents), Style::Tab, Align::Start, ink);
    }
    pub(super) fn describe_documents(&self, out: &mut String) {
        if let Some(r) = self.file_divider() {
            let _ = writeln!(out, "file-divider right {r}");
        }
        for (key, tab, cross) in self.file_tabs() {
            let Some(d) = self.document(key) else { continue };
            if d.review {
                let _ = writeln!(out, "review-tab changes {tab} {}\nreview-tab-close changes {cross} {}", d.active, d.active);
                continue;
            }
            if d.pull {
                let front = if d.active { "front" } else { "back" };
                let _ = writeln!(out, "pull-tab pull{key} {tab} {front} {}\npull-tab-close pull{key} {cross}", d.path.replace(char::is_control, " "));
                continue;
            }
            let path = d.path.replace(char::is_whitespace, "_");
            let _ = writeln!(out, "file-label {path} {tab} {}", d.label(&self.documents).replace(char::is_control, " "));
            let _ = writeln!(out, "file-tab {path} {tab} {} {}\nfile-tab-close {path} {cross} {} {}", d.active, d.edited, d.active, d.edited);
        }
        if let (Some(_), Some(r)) = (self.splits(), self.split_button()) {
            let direction = if self.file_dock().is_some() { "merge" } else { "right" };
            let _ = writeln!(out, "file-split {direction} {r}");
        }
    }
}

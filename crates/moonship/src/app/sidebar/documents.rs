//! The file and terminal tabs fit in one header. File keys are local to
//! the window. They can never be mistaken for a Terminal number on a Core.
use super::*;
use crate::app::card::Paint;
use std::fmt::Write as _;

#[derive(Clone, PartialEq, Eq)]
pub struct Document {
    pub key: u64,
    pub review: bool,
    pub path: String,
    pub edited: bool,
    pub active: bool,
    pub split: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Select(u64),
    Close(u64),
    Split(u64),
    More,
}

#[derive(Default)]
pub(super) struct Strip {
    slots: Vec<(Action, Rect)>,
}
impl Document {
    /// Include exactly as many parent components as distinguish this file
    /// from its neighbours. Keep the discriminating component at the left
    /// so it is still visible when the end of a tab is ellipsized.
    fn label(&self, documents: &[Self]) -> &str {
        if self.review {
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
            && self.popup().is_none()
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

    pub(super) fn dock_file_tabs(&mut self) {
        let Some(panel) = self.file_dock() else { return };
        let px = |v: f64| (v * self.scale).round() as i32;
        let tab = Rect {
            x: panel.x + px(4.),
            y: panel.y + px(4.),
            width: panel.width - px(8.),
            height: px(26.),
        };
        self.place_documents(tab);
    }

    pub(super) fn file_replaces_terminal(&self) -> bool {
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

    pub(super) fn document_space(&self, available: i32, terminals: usize, ideal: i32) -> i32 {
        let n = self.documents.len() as i32;
        if n == 0 || self.file_dock().is_some() {
            return 0;
        }
        let px = |v: f64| (v * self.scale).round() as i32;
        let left = px(if terminals > 1 { 115. } else { 71. });
        let cap = (available - left).max(0);
        if cap < px(44.) {
            return 0;
        }
        let share = (available * n / (n + terminals.min(4) as i32)).max(available - ideal);
        share.clamp(px(144.).min(cap), (px(178.) * n).min(cap))
    }

    pub(super) fn place_documents(&mut self, mut area: Rect) -> i32 {
        let n = self.documents.len();
        if n == 0 || area.width <= 0 {
            return area.x;
        }
        let px = |v: f64| (v * self.scale).round() as i32;
        let dock = self.file_dock().is_some();
        let split = self
            .documents
            .iter()
            .find(|d| d.active && !d.review)
            .filter(|_| (dock || self.can_dock_file()) && area.width >= px(120.))
            .map(|d| d.key);
        if split.is_some() {
            area.width -= px(26.)
        }
        // A short review label can share the strip with two paths even
        // when their preferred widths would require an overflow menu.
        let limit = (area.width / px(94.).max(1)).max(1) as usize;
        let count = n.min(limit);
        let more = if count < n { px(25.) } else { 0 };

        let active = self.documents.iter().position(|d| d.active).unwrap_or(n - 1);
        let skip = (active + 1).saturating_sub(count);
        let visible = &self.documents[skip..skip + count];
        let widths = super::tabs::fit(
            visible
                .iter()
                .map(|doc| super::tabs::preferred(doc.label(&self.documents), self.scale)),
            area.width - more,
        );
        for (doc, width) in visible.iter().zip(widths) {
            let mut r = Rect {
                width: width - px(3.),
                ..area
            };
            if doc.active && width >= px(78.) {
                let close = px(22.);
                r.width -= close;
                self.tabs.files.slots.push((
                    Action::Close(doc.key),
                    Rect {
                        x: r.x + r.width,
                        width: close,
                        ..r
                    },
                ));
            }
            self.tabs.files.slots.push((Action::Select(doc.key), r));
            area.x += width;
        }
        if more > 0 {
            self.tabs.files.slots.push((Action::More, Rect { width: more, ..area }));
        }
        area.x += more;
        if let Some(key) = split {
            self.tabs
                .files
                .slots
                .push((Action::Split(key), Rect { width: px(26.), ..area }));
            area.x += px(26.);
        }
        area.x
    }

    fn document(&self, key: u64) -> Option<&Document> {
        self.documents.iter().find(|d| d.key == key)
    }
    pub fn file_area(&self) -> Rect {
        if let Some(mut dock) = self.file_dock() {
            let h = (size::HEADER * self.scale).round() as i32;
            dock.y += h;
            dock.height -= h;
            return dock;
        }
        let mut area = self.main_area();
        if let Some(r) = self.tabs.bounds {
            let h = r.y + r.height + (self.scale * 0.5).round().max(1.) as i32 - area.y;
            area.y += h;
            area.height = (area.height - h).max(1);
        }
        area
    }
    pub fn document_at(&self, x: f64, y: f64) -> Option<Action> {
        self.tabs
            .files
            .slots
            .iter()
            .find_map(|(a, r)| r.contains(x, y).then_some(*a))
    }
    pub fn close_document(&self, key: u64) -> Option<Rect> {
        self.tabs
            .files
            .slots
            .iter()
            .find_map(|&(a, r)| (a == Action::Close(key)).then_some(r))
    }
    pub fn document_tip(&self, x: f64, y: f64) -> Option<&str> {
        Some(match self.document_at(x, y)? {
            Action::Select(key) => &self.document(key)?.path,
            Action::Close(key) if self.document(key)?.review => "Close review",
            Action::Close(_) => "Close file",
            Action::Split(_) if self.file_dock().is_some() => "Move file back to the tab strip",
            Action::Split(_) => "Open file beside the terminal",
            Action::More => "Show other open files",
        })
    }
    pub(super) fn draw_documents(&self, p: &mut Paint<'_, '_>, theme: &Theme) {
        let c = &theme.chrome;
        let hover = self.pointer.and_then(|(x, y)| self.document_at(x, y));
        let px = |v: f64| (v * self.scale).round() as i32;
        for &(action, r) in self.tabs.files.slots.iter().rev() {
            let over = hover == Some(action);
            match action {
                Action::Select(key) => {
                    let Some(doc) = self.document(key) else { continue };
                    if doc.active {
                        let width = r.width
                            + self
                                .tabs
                                .files
                                .slots
                                .iter()
                                .find_map(|&(a, r)| (a == Action::Close(key)).then_some(r.width))
                                .unwrap_or(0);
                        p.fill(Rect { width, ..r }, 5., c.focus);
                    } else if over {
                        p.fill(r, 5., c.group);
                    }
                    let icon = Rect { width: px(26.), ..r };
                    if doc.edited {
                        let d = px(7.);
                        p.fill(
                            Rect {
                                x: icon.x + (icon.width - d) / 2,
                                y: icon.y + (icon.height - d) / 2,
                                width: d,
                                height: d,
                            },
                            4.,
                            crate::app::card::tint(theme.accent(), 255),
                        );
                    } else {
                        p.icon(
                            icon,
                            if doc.review { Icon::Branch } else { Icon::File },
                            if doc.active { theme.accent() } else { c.secondary },
                        );
                    }
                    let title = doc.label(&self.documents);
                    p.text(
                        Rect {
                            x: r.x + px(26.),
                            width: r.width - px(28.),
                            ..r
                        },
                        title,
                        Style::Entry,
                        Align::Start,
                        if doc.active || over { c.label } else { c.secondary },
                    );
                }
                Action::Split(_) => {
                    if over {
                        p.fill(p.inset(r, 1., 2.), 4., c.tile);
                    }
                    p.icon(
                        r,
                        if self.file_dock().is_some() {
                            Icon::Detach
                        } else {
                            Icon::PaneRight
                        },
                        if over { c.label } else { c.secondary },
                    );
                }
                Action::Close(_) | Action::More => {
                    if over {
                        p.fill(p.inset(r, 1., 2.), 4., c.tile);
                    }
                    p.icon(
                        r,
                        if action == Action::More {
                            Icon::More
                        } else {
                            Icon::Close
                        },
                        if over { c.label } else { c.secondary },
                    );
                }
            }
        }
    }
    pub(super) fn describe_documents(&self, out: &mut String) {
        if let Some(r) = self.file_divider() {
            let _ = writeln!(out, "file-divider right {r}");
        }
        for &(action, r) in &self.tabs.files.slots {
            match action {
                Action::Select(key) | Action::Close(key) => {
                    let Some(d) = self.document(key) else { continue };
                    if d.review {
                        let kind = if matches!(action, Action::Select(_)) {
                            "review-tab"
                        } else {
                            "review-tab-close"
                        };
                        let _ = writeln!(out, "{kind} changes {r} {}", d.active);
                        continue;
                    }
                    let kind = if matches!(action, Action::Select(_)) {
                        let _ = writeln!(
                            out,
                            "file-label {} {r} {}",
                            d.path.replace(char::is_whitespace, "_"),
                            d.label(&self.documents).replace(char::is_control, " ")
                        );
                        "file-tab"
                    } else {
                        "file-tab-close"
                    };
                    let _ = writeln!(
                        out,
                        "{kind} {} {r} {} {}",
                        d.path.replace(char::is_whitespace, "_"),
                        d.active,
                        d.edited
                    );
                }
                Action::More => {
                    let _ = writeln!(out, "file-tabs more {r}");
                }
                Action::Split(_) => {
                    let direction = if self.file_dock().is_some() { "merge" } else { "right" };
                    let _ = writeln!(out, "file-split {direction} {r}");
                }
            }
        }
    }
}

use super::{Action, Changes, Kind, Modal, diff::visible};
mod annotations;
mod find;
mod history;
use crate::app::{
    card::{self, Paint, tint},
    glyphs::Style,
    icons::Icon,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::{Rgb, Theme},
};

#[derive(Clone, Copy)]
pub(super) struct Geometry {
    pub panel: Rect,
    pub list: Rect,
    pub code: Rect,
    pub narrow: bool,
    pub columns: usize,
    pub scale: f64,
    pub gutter: i32,
}

fn box_at(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect {
        x,
        y,
        width: width.max(0),
        height: height.max(0),
    }
}
fn end(r: Rect) -> i32 {
    r.x + r.width
}
fn bottom(r: Rect) -> i32 {
    r.y + r.height
}
fn size(scale: f64, n: f64) -> i32 {
    (scale * n).round() as i32
}

pub(super) const ITEM: f64 = 48.;
pub(super) const LINE: f64 = 21.;

impl Geometry {
    pub fn new(size_px: (usize, usize), scale: f64, detail: bool) -> Self {
        let px = |n| size(scale, n);
        let (w, h) = (size_px.0 as i32, size_px.1 as i32);
        let wide = w >= px(840.);
        let margin = if w < px(580.) || h < px(382.) {
            px(6.)
        } else if wide {
            px(25.)
        } else {
            px(14.)
        };
        let top = (px(33.)).min((h / 8).max(0));
        let width = (w - 2 * margin).clamp(0, px(1250.));
        let height = (h - margin - top).clamp(0, px(900.));
        let panel = box_at(
            (w - width) / 2,
            top + (h - margin - top - height) / 2,
            width,
            height,
        );
        let narrow = width < px(708.);
        let split = if narrow {
            if detail { 0 } else { width }
        } else {
            (width * 28 / 100).clamp(px(222.), px(320.))
        };
        let y = panel.y + px(62.);
        let bot = bottom(panel) - px(52.);
        let tabs = if bot - y >= px(156.) { px(36.) } else { 0 };
        let list = box_at(panel.x, y + px(51.) + tabs, split, bot - y - px(51.) - tabs);
        let code = box_at(
            panel.x + split,
            y + px(51.),
            width - split,
            bot - y - px(51.),
        );
        let gutter = if code.width < px(480.) {
            px(87.)
        } else {
            px(132.)
        };
        let columns = (((code.width - gutter - px(20.)).max(0) as f64)
            / (scale * if cfg!(target_os = "linux") { 8.4 } else { 7.9 }))
        .floor()
        .max(4.) as usize;
        Self {
            panel,
            list,
            code,
            narrow,
            columns,
            scale,
            gutter,
        }
    }
    pub fn page(&self, files: bool) -> f64 {
        if files {
            self.list.height as f64 / f64::from(size(self.scale, ITEM).max(1))
        } else {
            self.code.height as f64 / f64::from(size(self.scale, LINE).max(1))
        }
    }
}

#[derive(Default)]
pub(super) struct Scene {
    pub hits: Vec<(Action, Rect)>,
    pub marks: Vec<Mark<'static>>,
    pub cursor: Option<Rect>,
}

impl Scene {
    pub fn hit(&self, x: f64, y: f64) -> Option<Action> {
        self.hits
            .iter()
            .rev()
            .find(|(_, r)| r.contains(x, y))
            .map(|(a, _)| *a)
    }
    pub fn describe(&self, id: u32, panel: Rect) -> String {
        use std::fmt::Write;
        let mut text = format!("changes {id} {panel}\n");
        for (action, rect) in &self.hits {
            let (label, n) = match *action {
                Action::File(i) => ("change-file", i.to_string()),
                Action::Revision(i) => ("change-revision", i.to_string()),
                Action::Line(i) => ("change-line", i.to_string()),
                Action::Agent(i) => ("change-agent", i.to_string()),
                Action::Edit(i) => ("change-edit", i.to_string()),
                Action::Remove(i) => ("change-remove", i.to_string()),
                Action::CommentAt(i) => ("change-comment", i.to_string()),
                Action::Scope(s) => (
                    "change-scope",
                    match s {
                        None => "all",
                        Some(true) => "staged",
                        Some(false) => "unstaged",
                    }
                    .into(),
                ),
                _ => ("change", format!("{action:?}").to_lowercase()),
            };
            let _ = writeln!(text, "{label} {n} {rect}");
        }
        text
    }
}

// Every interactive target is derived from the same clipped rectangle
// as the labels, including partly visible first and last rows.
struct Canvas<'a> {
    p: Paint<'a, 'static>,
    hits: &'a mut Vec<(Action, Rect)>,
    theme: &'a Theme,
    hover: Option<Action>,
    accent: Rgb,
    plus: Rgb,
    minus: Rgb,
}
impl Canvas<'_> {
    fn px(&self, n: f64) -> i32 {
        self.p.px(n)
    }
    fn hit(&mut self, a: Action, r: Rect) {
        if r.width > 0 && r.height > 0 {
            self.hits.push((a, r))
        }
    }
    fn rule(&mut self, area: Rect) {
        self.p.fill(area, 0., self.theme.chrome.rule)
    }
    fn button(&mut self, a: Action, r: Rect, label: &str, primary: bool) {
        let chrome = &self.theme.chrome;
        let over = self.hover == Some(a);
        let bg = if primary {
            tint(self.accent, if over { 214 } else { 255 })
        } else if over {
            tint(chrome.label, 32)
        } else {
            chrome.group
        };
        self.p.fill(r, 8., bg);
        self.p.text(
            self.p.inset(r, 3., 0.),
            label,
            Style::Heading,
            Align::Center,
            if primary { [255; 3] } else { chrome.label },
        );
        self.hit(a, r);
    }
    fn icon(&mut self, a: Action, r: Rect, i: Icon) {
        if self.hover == Some(a) {
            self.p.fill(r, 7., self.theme.chrome.tile)
        }
        self.p.icon(r, i, self.theme.chrome.label);
        self.hit(a, r)
    }
    fn message(&mut self, room: Rect, title: &str, note: &str) {
        let chrome = &self.theme.chrome;
        let y = room.y + room.height / 2;
        let r = self.p.inset(room, 10., 0.);
        let label = box_at(r.x, y - self.px(26.), r.width, self.px(24.));
        self.p
            .text(label, title, Style::Heading, Align::Center, chrome.label);
        self.p.text(
            Rect {
                y: y + self.px(1.),
                ..label
            },
            note,
            Style::Message,
            Align::Center,
            chrome.secondary,
        )
    }
    fn row(&mut self, area: Rect, r: Rect, action: Action) {
        let y = r.y.max(area.y);
        self.hit(
            action,
            box_at(r.x, y, r.width, bottom(r).min(bottom(area)) - y),
        )
    }
    fn scroll_bar(&mut self, r: Rect, position: f64, count: usize, page: f64) {
        let max = count as f64 - page;
        if max <= 0. || page <= 0. {
            return;
        }
        let height = (r.height as f64 * page / count as f64)
            .round()
            .max(self.px(22.) as f64)
            .min(r.height as f64) as i32;
        let y = r.y + ((r.height - height) as f64 * (position / max).clamp(0., 1.)).round() as i32;
        self.p.fill(
            box_at(end(r) - self.px(5.), y, self.px(3.), height),
            1.5,
            tint(self.theme.chrome.secondary, 102),
        );
    }
}

impl Changes {
    pub(super) fn fit(&mut self, g: Geometry) {
        if self.modal == Modal::History {
            let h = g.history(self.history.rows());
            self.history.scroll = self.history.scroll.clamp(
                0.,
                (self.history.filtered.len() as f64 - h.list.height as f64 / h.row as f64).max(0.),
            );
        }
        if g.code.width > 0 {
            self.prepare(g.columns);
            self.reveal_match(g)
        }
        self.files_scroll = self
            .files_scroll
            .clamp(0., (self.filtered.len() as f64 - g.page(true)).max(0.));
        self.scroll = self
            .scroll
            .clamp(0., (self.rows.len() as f64 - g.page(false)).max(0.));
    }

    pub(super) fn scene(&self, g: Geometry, theme: &Theme) -> Scene {
        let px = |n| size(g.scale, n);
        let mut scene = Scene::default();
        let panel = g.panel;
        let chrome = &theme.chrome;
        let dark = theme.is_dark();
        let mut c = Canvas {
            p: Paint {
                marks: &mut scene.marks,
                scale: g.scale,
            },
            theme,
            hits: &mut scene.hits,
            hover: self.hovering,
            accent: if dark { [56, 110, 211] } else { [34, 92, 195] },
            plus: if dark { [115, 220, 171] } else { [14, 112, 67] },
            minus: if dark { [255, 145, 145] } else { [174, 47, 57] },
        };
        c.p.fill(
            box_at(0, 0, end(panel) + panel.x, bottom(panel) + panel.y),
            0.,
            [0, 0, 0, 90],
        );
        card::frame(panel, g.scale, theme, c.p.marks);
        let x = panel.x + px(16.);
        let right = end(panel) - px(14.);
        let control_y = panel.y + px(15.);
        let close = box_at(right - px(29.), control_y, px(29.), px(29.));
        c.icon(Action::Close, close, Icon::Close);
        let mut refresh = box_at(close.x - px(82.), control_y, px(76.), px(29.));
        let small =
            panel.width < px(462.) || panel.width < px(550.) && !self.review.notes.is_empty();
        if small {
            refresh.width = px(30.);
            refresh.x = close.x - px(35.);
        }
        if !self.busy() {
            c.button(
                Action::Refresh,
                refresh,
                if small { "↻" } else { "Refresh" },
                false,
            )
        }
        let mut title_end = refresh.x;
        if !self.review.notes.is_empty() || self.review.removed.is_some() {
            let w = px(if small { 70. } else { 94. });
            let b = box_at(refresh.x - px(7.) - w, control_y, w, refresh.height);
            title_end = b.x;
            c.button(
                Action::Notes,
                b,
                &format!("Notes  {}", self.review.notes.len()),
                false,
            );
        }
        let back = g.narrow && self.detail;
        if !self.busy() && (!back || panel.width >= px(522.)) {
            let w = px(if panel.width < px(406.) { 65. } else { 87. });
            let b = box_at(title_end - px(6.) - w, control_y, w, refresh.height);
            title_end = b.x;
            c.button(
                Action::History,
                b,
                if panel.width < px(406.) {
                    "History"
                } else {
                    "History  ▾"
                },
                self.call.historical(),
            );
        }
        let name_x = if back {
            c.button(
                Action::Files,
                box_at(x, control_y, px(60.), px(29.)),
                "‹ Files",
                false,
            );
            x + px(68.)
        } else if small {
            x
        } else {
            let icon = box_at(x, control_y, px(31.), px(31.));
            c.p.fill(icon, 9., tint(c.accent, 28));
            c.p.icon(icon, Icon::Branch, chrome.status[1]);
            x + px(43.)
        };
        let name = box_at(
            name_x,
            panel.y + px(9.),
            title_end - name_x - px(6.),
            px(22.),
        );
        let searching_file = self.file.as_ref().filter(|_| self.find.open);
        let default = if self.call.historical() {
            if self.history.comparing && name.width < px(145.) {
                "Branch"
            } else if self.history.comparing {
                "Branch changes"
            } else {
                "Commit"
            }
        } else {
            "Changes"
        };
        let label = searching_file.map_or(default.to_string(), |f| {
            visible(f.path.rsplit('/').next().unwrap_or(""))
        });
        c.p.text(
            name,
            &label,
            if searching_file.is_some() {
                Style::Heading
            } else {
                Style::Dialog
            },
            Align::Start,
            chrome.label,
        );
        let host = if self.connection.remote() {
            self.connection.name()
        } else {
            "This computer"
        };
        let folder = self
            .list
            .as_ref()
            .map_or(self.folder.as_str(), |l| &l.root)
            .rsplit('/')
            .next()
            .unwrap_or_default();
        let mut location = format!("{}  /  {}", visible(host), visible(folder));
        if g.narrow
            && let Some(summary) = self.find.progress()
        {
            location = summary;
        } else if let Some(f) = searching_file
            && !self.call.historical()
        {
            location = format!(
                "{}  ·  {location}",
                if f.staged { "Staged" } else { "Unstaged" }
            );
        }
        if let Some(list) = &self.list
            && !(self.find.open && g.narrow)
        {
            location.push_str(&format!("  ·  {}", visible(&list.branch)))
        }
        c.p.text(
            Rect {
                y: panel.y + px(30.),
                ..name
            },
            &location,
            Style::Message,
            Align::Start,
            chrome.secondary,
        );
        let top = panel.y + px(62.);
        c.rule(box_at(panel.x, top, panel.width, 1));
        let footer = box_at(panel.x, bottom(panel) - px(52.), panel.width, px(52.));
        c.rule(box_at(panel.x, footer.y, panel.width, 1));
        let area = box_at(panel.x, top, panel.width, footer.y - top);
        if let Some(list) = &self.list {
            if g.list.width > 0 {
                c.p.fill(
                    Rect {
                        width: g.list.width,
                        y: top + 1,
                        height: area.height - 1,
                        ..area
                    },
                    0.,
                    tint(chrome.label, 6),
                );
                if !g.narrow {
                    c.rule(box_at(end(g.list) - 1, top, 1, area.height))
                }
                let filter = box_at(
                    panel.x + px(12.),
                    top + px(10.),
                    g.list.width - px(24.),
                    px(32.),
                );
                if self.searching {
                    c.p.fill(c.p.inset(filter, -1.5, -1.5), 10., tint(c.accent, 192))
                }
                c.p.fill(filter, 8., tint(chrome.card, 255));
                c.p.fill(
                    filter,
                    8.,
                    tint(chrome.label, if self.searching { 6 } else { 17 }),
                );
                c.p.icon(
                    Rect {
                        width: px(31.),
                        ..filter
                    },
                    Icon::Search,
                    chrome.secondary,
                );
                c.hit(Action::Search, filter);
                let field = box_at(
                    filter.x + px(30.),
                    filter.y,
                    filter.width - px(57.),
                    filter.height,
                );
                scene.cursor = c.query(field, &self.filter, self.searching, "Filter files");
                if !self.filter.value.is_empty() {
                    c.icon(
                        Action::Clear,
                        box_at(end(filter) - px(27.), filter.y + px(3.), px(26.), px(26.)),
                        Icon::Close,
                    )
                }
                if g.list.y > top + px(60.) {
                    if self.call.historical() {
                        c.button(
                            Action::Current,
                            Rect {
                                y: filter.y + px(40.),
                                height: px(28.),
                                ..filter
                            },
                            "‹  Working tree",
                            false,
                        );
                    } else {
                        self.scopes(&mut c, g, filter);
                    }
                }
                if self.filtered.is_empty() {
                    let labels = if list.files.is_empty() {
                        if self.call.historical() {
                            ("No differences", "No files changed in this comparison.")
                        } else {
                            ("No changes", "Your working tree is clean.")
                        }
                    } else if self.scope.is_some() && self.filter.value.is_empty() {
                        (
                            if self.scope == Some(true) {
                                "Nothing staged"
                            } else {
                                "No unstaged changes"
                            },
                            "Choose All to see every change.",
                        )
                    } else {
                        ("No matching files", "Try part of a path.")
                    };
                    c.message(g.list, labels.0, labels.1);
                } else {
                    self.file_rows(&mut c, g, list);
                }
                let count = self.filtered.len();
                let summary = self.find.progress().unwrap_or_else(|| {
                    if self.call.historical() {
                        return format!(
                            "{} file{}  ·  Read only",
                            count,
                            if count == 1 { "" } else { "s" }
                        );
                    }
                    format!(
                        "{count} {}  ·  {} staged",
                        if count == 1 { "change" } else { "changes" },
                        self.filtered
                            .iter()
                            .filter(|&&i| list.files[i].staged)
                            .count()
                    )
                });
                c.p.text(
                    box_at(x, footer.y, g.list.width - px(28.), footer.height),
                    self.notice.as_deref().unwrap_or(&summary),
                    Style::Message,
                    Align::Start,
                    chrome.secondary,
                )
            }
            if g.code.width > 0 {
                self.content(&mut c, g, footer);
                if self.find.open && self.file.is_some() {
                    scene.cursor = self.find_bar(&mut c, g)
                }
            }
        } else if let Some(error) = &self.problem {
            c.message(area, "Changes unavailable", error)
        } else {
            c.message(area, "Reading changes…", &visible(&self.folder))
        }
        if self.modal != Modal::None {
            c.hits.clear();
            scene.cursor = None;
            c.p.fill(g.panel, card::RADIUS, [0, 0, 0, 98]);
            match self.modal {
                Modal::History => scene.cursor = self.history_panel(&mut c, g),
                Modal::Notes => self.notes_dialog(&mut c, g),
                Modal::Edit => scene.cursor = self.edit_dialog(&mut c, g),
                _ => self.dialog(&mut c, g),
            }
        } else if self.busy() {
            c.hits.retain(|(a, _)| *a == Action::Close)
        }
        scene
    }

    fn file_rows(&self, c: &mut Canvas, g: Geometry, list: &crate::review::List) {
        let px = |n| size(g.scale, n);
        let chrome = &c.theme.chrome;
        let first = self.files_scroll.floor() as usize;
        let row = px(ITEM);
        let mut y = g.list.y - (self.files_scroll.fract() * row as f64).round() as i32;
        c.p.marks.push(Mark::Clip(Some(g.list)));
        for at in first..self.filtered.len() {
            if y >= bottom(g.list) {
                break;
            }
            let path = &list.files[self.filtered[at]];
            let r = box_at(g.list.x + px(7.), y, g.list.width - px(14.), row);
            let action = Action::File(at);
            let active = self.file.as_ref() == Some(path);
            let shade = if active {
                Some(tint(c.accent, if c.theme.is_dark() { 56 } else { 30 }))
            } else if c.hover == Some(action) {
                Some(chrome.tile)
            } else {
                None
            };
            if let Some(shade) = shade {
                c.p.fill(c.p.inset(r, 0., 1.), 8., shade)
            }
            let (status, color) = match path.status {
                'A' | '?' => ("A", c.plus),
                'R' => ("R", chrome.status[1]),
                'D' => ("D", c.minus),
                'U' => ("!", c.minus),
                _ => ("M", chrome.status[2]),
            };
            let badge = box_at(r.x + px(9.), y + px(13.), px(22.), px(22.));
            c.p.fill(badge, 6., tint(color, 27));
            c.p.text(badge, status, Style::Caption, Align::Center, color);
            let count = if self.find.open && self.find.all {
                self.find.count(at)
            } else {
                self.review
                    .notes
                    .iter()
                    .filter(|n| n.file == *path && n.source == self.call)
                    .count()
            };
            if count > 0 {
                let chip = box_at(end(r) - px(31.), y + px(7.), px(23.), px(17.));
                c.p.fill(chip, 8., tint(chrome.status[1], 32));
                c.p.text(
                    chip,
                    &count.to_string(),
                    Style::Caption,
                    Align::Center,
                    chrome.status[1],
                );
            }
            let label = box_at(
                end(badge) + px(9.),
                r.y + px(5.),
                end(r) - end(badge) - px(if count > 0 { 44. } else { 18. }),
                px(20.),
            );
            let (folder, name) = path.path.rsplit_once('/').unwrap_or(("", &path.path));
            let stage = if self.call.historical() {
                match path.status {
                    'R' => "Renamed",
                    'A' => "Added",
                    'D' => "Deleted",
                    _ => "Modified",
                }
            } else if path.staged {
                "Staged"
            } else if path.status == '?' {
                "New file"
            } else {
                "Unstaged"
            };
            let desc = if let Some(from) = &path.from {
                format!("{stage}  ·  from {}", visible(from))
            } else if folder.is_empty() {
                stage.into()
            } else {
                format!("{stage}  ·  {}", visible(folder))
            };
            c.p.text(
                label,
                &visible(name),
                Style::Heading,
                Align::Start,
                chrome.label,
            );
            c.p.text(
                Rect {
                    y: y + px(23.),
                    ..label
                },
                &desc,
                Style::Note,
                Align::Start,
                chrome.secondary,
            );
            c.row(g.list, r, action);
            y += row;
        }
        c.p.marks.push(Mark::Clip(None));
        c.scroll_bar(g.list, self.files_scroll, self.filtered.len(), g.page(true))
    }

    fn content(&self, c: &mut Canvas, g: Geometry, footer: Rect) {
        use Action::*;
        let px = |n| size(g.scale, n);
        let code = g.code;
        let chrome = &c.theme.chrome;
        let title = box_at(
            code.x + px(14.),
            code.y - px(45.),
            code.width - px(28.),
            px(38.),
        );
        let Some(file) = &self.file else {
            c.message(code, "Review changes", "Choose a file to see its patch.");
            return;
        };
        let Some(d) = &self.diff else {
            if !self.find.open {
                c.p.text(
                    Rect {
                        width: title.width - px(38.),
                        ..title
                    },
                    &visible(&file.path),
                    Style::Heading,
                    Align::Start,
                    chrome.label,
                );
                c.icon(
                    Find,
                    box_at(end(title) - px(32.), title.y + px(4.), px(30.), px(30.)),
                    Icon::Search,
                );
            }
            c.message(
                code,
                if self.problem.is_some() {
                    "Cannot preview this change"
                } else {
                    "Reading patch…"
                },
                self.problem.unwrap_or_default(),
            );
            return;
        };
        if !self.find.open {
            let compact = code.width < px(470.);
            let navigation = d.hunks.len() > 1;
            let mut right = end(title);
            if navigation {
                right -= px(28.);
                c.button(
                    Next,
                    box_at(right, title.y + px(5.), px(28.), px(28.)),
                    "↓",
                    false,
                );
                right -= px(31.);
                c.button(
                    Previous,
                    box_at(right, title.y + px(5.), px(28.), px(28.)),
                    "↑",
                    false,
                );
                right -= px(7.);
            }
            if !compact || code.width < px(420.) {
                c.icon(
                    Copy,
                    box_at(right - px(29.), title.y + px(5.), px(29.), px(28.)),
                    Icon::Copy,
                );
                right -= px(36.);
            }
            c.icon(
                Find,
                box_at(right - px(29.), title.y + px(5.), px(29.), px(28.)),
                Icon::Search,
            );
            right -= px(33.);
            if !self.call.historical() && d.patch.file.status != 'D' {
                let r = |x, w| box_at(x, title.y + px(5.), w, px(28.));
                if code.width >= px(560.) {
                    right -= px(82.);
                    c.button(OpenFile, r(right, px(78.)), "Open file", false);
                } else if right - title.x > px(98.) {
                    right -= px(34.);
                    c.icon(OpenFile, r(right, px(29.)), Icon::Pencil);
                }
            }
            let counts = box_at(right - px(112.), title.y, px(112.), title.height);
            if compact {
                c.p.text(
                    Rect {
                        width: right - title.x,
                        ..title
                    },
                    &visible(file.path.rsplit('/').next().unwrap_or("")),
                    Style::Title,
                    Align::Start,
                    chrome.label,
                );
            } else {
                c.p.text(
                    Rect {
                        width: counts.x - title.x,
                        ..title
                    },
                    &visible(&file.path),
                    Style::Heading,
                    Align::Start,
                    chrome.label,
                );
                c.p.text(
                    Rect {
                        width: px(52.),
                        ..counts
                    },
                    &format!("+{}", d.plus),
                    Style::Code,
                    Align::End,
                    c.plus,
                );
                c.p.text(
                    Rect {
                        x: counts.x + px(53.),
                        width: px(55.),
                        ..counts
                    },
                    &format!("−{}", d.minus),
                    Style::Code,
                    Align::End,
                    c.minus,
                );
            }
        }
        let file_index = self.find.open.then(|| self.current()).flatten();
        let first = self.scroll.floor() as usize;
        let row = px(LINE);
        let mut y = code.y - (self.scroll.fract() * row as f64).round() as i32;
        c.p.marks.push(Mark::Clip(Some(code)));
        c.p.fill(code, 0., tint(c.theme.background, 146));
        let numbers = g.gutter - px(49.);
        for r in self.rows.iter().skip(first) {
            if y >= bottom(code) {
                break;
            }
            let line = &d.lines[r.line];
            let action = Line(r.line);
            let left = box_at(code.x + px(30.), y, numbers, row);
            let body = box_at(code.x + g.gutter, y, code.width - g.gutter - px(9.), row);
            let band = box_at(code.x, y, code.width, row);
            let (label, color, intensity) = match line.kind {
                Kind::Add => ("+", c.plus, 31),
                Kind::Remove => ("−", c.minus, 31),
                Kind::Hunk => ("", chrome.status[1], 21),
                Kind::Info => ("", chrome.secondary, 14),
                Kind::Context => ("", chrome.secondary, 0),
            };
            if intensity > 0 {
                c.p.fill(band, 0., tint(color, intensity));
            }
            let active = self.span().is_some_and(|(a, b)| a <= r.line && r.line <= b);
            let over = matches!(c.hover,Some(Line(i)|CommentAt(i)) if i==r.line);
            if active || over {
                c.p.fill(band, 0., tint(c.accent, if active { 48 } else { 20 }));
                c.p.fill(
                    Rect {
                        width: px(3.),
                        ..band
                    },
                    0.,
                    tint(c.accent, if active { 255 } else { 88 }),
                );
            }
            if r.from == 0 {
                let num = |n: Option<u32>| n.map(|i| i.to_string()).unwrap_or_default();
                if g.gutter > px(90.) {
                    c.p.text(
                        Rect {
                            width: numbers / 2,
                            ..left
                        },
                        &num(line.old),
                        Style::Code,
                        Align::End,
                        chrome.secondary,
                    );
                    c.p.text(
                        Rect {
                            x: left.x + numbers / 2,
                            width: numbers / 2,
                            ..left
                        },
                        &num(line.new),
                        Style::Code,
                        Align::End,
                        chrome.secondary,
                    );
                } else {
                    c.p.text(
                        left,
                        &num(line.new.or(line.old)),
                        Style::Code,
                        Align::End,
                        chrome.secondary,
                    );
                }
                c.p.text(
                    box_at(end(left), y, px(19.), row),
                    label,
                    Style::Heading,
                    Align::Center,
                    color,
                );
            }
            if let Some(index) = file_index {
                self.highlights(c, r, body, &line.text, index);
            }
            let ink = if matches!(line.kind, Kind::Info | Kind::Hunk) {
                chrome.secondary
            } else {
                chrome.label
            };
            c.p.text(
                body,
                &line.text[r.from..r.to],
                Style::Diff,
                Align::Start,
                ink,
            );
            c.row(code, band, action);
            let saved = self.note_at(r.line);
            if let Some(i) = saved
                && self.review.notes[i].start < r.line
            {
                c.p.fill(
                    box_at(code.x + px(15.), y, px(2.), row),
                    0.,
                    tint(chrome.status[1], 140),
                );
            } else if r.from == 0 && (over || saved.is_some()) && !self.dragging {
                let chip = box_at(code.x + px(4.), y + px(1.), px(24.), row - px(2.));
                let text = saved.map_or("+".into(), |i| (i + 1).to_string());
                c.p.fill(chip, 5., tint(c.accent, 255));
                c.p.text(
                    chip,
                    &text,
                    if saved.is_some() {
                        Style::Caption
                    } else {
                        Style::Heading
                    },
                    Align::Center,
                    [255; 3],
                );
                let a = saved.map_or(CommentAt(r.line), Edit);
                c.row(
                    code,
                    Rect {
                        y,
                        height: row,
                        ..chip
                    },
                    a,
                )
            }
            y += row;
        }
        c.p.marks.push(Mark::Clip(None));
        c.scroll_bar(code, self.scroll, self.rows.len(), g.page(false));
        self.review_footer(c, g, footer, file);
    }

    fn dialog(&self, c: &mut Canvas, g: Geometry) {
        use Action::*;
        let px = |n| size(g.scale, n);
        let p = g.panel;
        let chrome = &c.theme.chrome;
        let width = px(426.).min(p.width - px(18.)).max(0);
        let count = ((p.height - px(164.)) / px(39.).max(1)).clamp(1, 7) as usize;
        let count = count.min(self.agents.len().max(1));
        let choose = self.modal == Modal::Agent;
        let h = if choose {
            px(137.) + px(39.) * count as i32
        } else {
            px(190.)
        };
        let dialog = box_at(
            p.x + (p.width - width) / 2,
            p.y + (p.height - h) / 2,
            width,
            h,
        );
        card::frame(dialog, g.scale, c.theme, c.p.marks);
        let area = c.p.inset(dialog, 17., 14.);
        let staged = self.file.as_ref().is_some_and(|f| f.staged);
        let caption = if choose {
            "Choose an agent"
        } else if staged {
            "Unstage this file?"
        } else {
            "Stage this file?"
        };
        c.p.text(
            Rect {
                height: px(23.),
                ..area
            },
            caption,
            Style::Dialog,
            Align::Start,
            chrome.label,
        );
        let sub = Rect {
            y: area.y + px(24.),
            height: px(20.),
            ..area
        };
        c.p.text(
            sub,
            &format!(
                "{}  ·  {}",
                visible(self.connection.name()),
                if choose && !self.review.notes.is_empty() {
                    format!(
                        "{} review note{}",
                        self.review.notes.len(),
                        if self.review.notes.len() == 1 {
                            ""
                        } else {
                            "s"
                        }
                    )
                } else {
                    self.file
                        .as_ref()
                        .map_or_else(String::new, |f| visible(&f.path))
                }
            ),
            Style::Entry,
            Align::Start,
            chrome.secondary,
        );
        let row = box_at(area.x, bottom(area) - px(32.), area.width, px(32.));
        c.button(
            Cancel,
            Rect {
                width: px(81.),
                ..row
            },
            "Cancel",
            false,
        );
        if choose {
            let first = self.agent.saturating_sub(count - 1);
            if self.agents.is_empty() {
                c.p.text(
                    Rect {
                        y: bottom(sub) + px(10.),
                        height: px(28.),
                        ..area
                    },
                    "No agents available on this computer.",
                    Style::Message,
                    Align::Start,
                    chrome.label,
                )
            }
            for (j, prov) in self.agents.iter().skip(first).take(count).enumerate() {
                let i = first + j;
                let r = box_at(
                    area.x,
                    bottom(sub) + px(9.) + j as i32 * px(39.),
                    area.width,
                    px(36.),
                );
                c.button(
                    Agent(i),
                    r,
                    &format!("Draft with {}", prov.title()),
                    i == self.agent,
                );
            }
            if self.agents.len() > count {
                c.button(
                    Earlier,
                    box_at(end(row) - px(68.), row.y, px(31.), row.height),
                    "↑",
                    false,
                );
                c.button(
                    Later,
                    box_at(end(row) - px(33.), row.y, px(31.), row.height),
                    "↓",
                    false,
                )
            }
            c.p.text(
                box_at(area.x, row.y - px(24.), area.width, px(19.)),
                "Review the draft before sending.",
                Style::Note,
                Align::Start,
                chrome.secondary,
            )
        } else {
            c.p.text(
                Rect {
                    y: bottom(sub) + px(11.),
                    height: px(19.),
                    ..area
                },
                if staged {
                    "Remove this change from the next commit."
                } else {
                    "Include this change in the next commit."
                },
                Style::Entry,
                Align::Start,
                chrome.label,
            );
            c.p.text(
                Rect {
                    y: bottom(sub) + px(32.),
                    height: px(19.),
                    ..area
                },
                "Your working files stay as they are.",
                Style::Entry,
                Align::Start,
                chrome.label,
            );
            c.button(
                Confirm,
                box_at(end(row) - px(113.), row.y, px(113.), row.height),
                if staged { "Unstage file" } else { "Stage file" },
                true,
            )
        }
    }
}

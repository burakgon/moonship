//! Layout is the shared source of truth for drawing, pointer input, IME,
//! scrolling and the UI tests. Rectangles are always in backing pixels.
use super::{Action, Dialog, Files, Job};
use crate::app::{
    card::{self, Paint, tint},
    glyphs::Style,
    icons::Icon,
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::{TextField, measure, visible},
    theme::{Rgb, Theme},
};
use std::fmt::Write;
pub(super) fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect {
        x,
        y,
        width: w.max(0),
        height: h.max(0),
    }
}
pub(super) fn right(r: Rect) -> i32 {
    r.x + r.width
}
pub(super) fn bottom(r: Rect) -> i32 {
    r.y + r.height
}
pub(super) fn px(s: f64, n: f64) -> i32 {
    (s * n).round() as i32
}
#[derive(Clone, Copy)]
pub(super) struct Bounds {
    pub scale: f64,
    pub screen: Rect,
    pub panel: Rect,
    pub body: Rect,
    pub head: Rect,
    pub foot: Rect,
    pub bar: Rect,
    pub code: Rect,
    pub step: i32,
    pub cols: usize,
    pub narrow: bool,
    pub tiny: bool,
}
impl Bounds {
    pub fn new(f: &Files, area: Rect, scale: f64) -> Self {
        let (w, h) = (area.width, area.height);
        let p = |n| px(scale, n);
        let tight = w < p(570.) || h < p(430.);
        let pick = f.picking();
        let gap = if !pick {
            0
        } else if tight {
            p(5.)
        } else {
            p(21.)
        };
        let top = if pick { p(31.).min(h / 8) } else { 0 };
        let width = if pick { (w - 2 * gap).clamp(1, p(694.).max(1)) } else { w };
        // Pin the entry while filtering. Shrink only the space below it.
        let capacity = if f.catalog.is_some() {
            f.results.len().clamp(2, 8)
        } else {
            3
        };
        let picker_height = |count: usize| {
            if tight {
                137. + 46. * count as f64
            } else {
                163. + 50. * count as f64
            }
        };
        let full = if pick { (h - gap - top).clamp(1, p(picker_height(8)).max(1)) } else { h };
        let height = if pick {
            full.min(p(picker_height(capacity)))
        } else {
            full
        };
        let panel = rect(
            area.x + (w - width) / 2,
            area.y + top + (h - gap - top - full) / 3,
            width,
            height,
        );
        let tiny = full < p(302.);
        let narrow = width < p(460.);
        let head = rect(panel.x, panel.y, width, p(if !pick { 34. } else if tiny { 36. } else if tight { 48. } else {59.}));
        let fh = p(if !pick || tiny {34.} else if tight {42.} else {48.});
        let foot = rect(panel.x, bottom(panel) - fh, width, fh);
        let searching = f.current().is_some_and(|e| e.find.is_some());
        let bar = rect(
            panel.x,
            bottom(head),
            width,
            if pick || searching || f.outside.is_some() {
                p(if tiny {
                    34.
                } else if pick && !tight {
                    52.
                } else {
                    43.
                })
            } else {
                0
            },
        );
        let body = rect(panel.x, bottom(bar), width, foot.y - bottom(bar));
        let n = f.current().map_or(1, |e| e.lines.len());
        let gutter = p(if narrow { 19. } else { 26. })
            + measure(&"0".repeat((n.ilog10() as usize + 1).max(2)), scale);
        let code = rect(
            body.x + gutter,
            body.y,
            body.width - gutter - p(if narrow { 9. } else { 18. }),
            body.height,
        );
        let advance = measure("01234567890123456789", scale) as f64 / 20.;
        let cols = ((code.width - p(5.)).max(1) as f64 / advance.max(1.))
            .floor()
            .max(1.) as usize;
        let step = p(if pick {
            if tiny {
                36.
            } else if tight {
                46.
            } else {
                50.
            }
        } else {
            21.
        })
        .max(1);
        let mut bounds = Self {
            scale,
            screen: area,
            panel,
            body,
            head,
            bar,
            foot,
            code,
            step,
            cols,
            narrow,
            tiny,
        };
        if let Some(o) = f.visible_opening() {
            let width = width.min(p(560.));
            let stack = width < p(460.) && full >= p(120.);
            let extra = if stack { p(23.) } else { 0 };
            let height = full.min(p(if o.edited() { 158. } else { 82. }) + extra);
            let x = area.x + (w - width) / 2;
            let y = area.y + ((h - height) / 6).max(0);
            let pad = p(12.).min(width / 8);
            let line = p(39.).min(height / 2);
            bounds.panel = rect(x, y, width, height);
            bounds.head = rect(x + pad, y + p(2.), width - 2 * pad, line);
            bounds.foot = rect(x + pad, y + height - line - extra - p(3.), width - 2 * pad, line + extra);
            bounds.body = rect(x + pad, bottom(bounds.head), width - 2 * pad, bounds.foot.y - bottom(bounds.head));
        }
        bounds
    }
    pub fn page(self) -> f64 {
        (self.body.height as f64 / self.step as f64).max(1.)
    }
    pub fn row(self, index: usize, top: f64) -> Rect {
        rect(
            self.body.x,
            self.body.y + ((index as f64 - top) * self.step as f64).round() as i32,
            self.body.width,
            self.step,
        )
    }
    pub fn clipped(self, r: Rect) -> Rect {
        let y = r.y.max(self.body.y);
        rect(r.x, y, r.width, bottom(r).min(bottom(self.body)) - y)
    }
}
pub(super) struct Scene {
    pub marks: Vec<Mark<'static>>,
    pub cursor: Option<Rect>,
    pub field: Option<Rect>,
    pub hits: Vec<(Action, Rect)>,
}
impl Scene {
    pub fn hit(&self, x: f64, y: f64) -> Option<Action> {
        self.hits
            .iter()
            .rev()
            .find_map(|(a, r)| r.contains(x, y).then_some(*a))
    }
}
pub(super) struct Canvas<'a> {
    pub p: Paint<'a, 'static>,
    pub theme: &'a Theme,
    pub accent: Rgb,
    pub ink: Rgb,
    hits: &'a mut Vec<(Action, Rect)>,
    hover: Option<Action>,
}
impl Canvas<'_> {
    pub fn px(&self, n: f64) -> i32 {
        self.p.px(n)
    }
    fn hit(&mut self, a: Action, r: Rect) {
        if r.width > 0 && r.height > 0 {
            self.hits.push((a, r))
        }
    }
    fn field(
        &mut self,
        a: Action,
        r: Rect,
        field: &TextField,
        focused: bool,
        placeholder: &str,
    ) -> (Option<Rect>, Option<Rect>) {
        let theme = self.theme;
        self.p.fill(
            r,
            9.,
            if focused {
                tint(self.accent, 182)
            } else {
                theme.chrome.rule
            },
        );
        self.p
            .fill(self.p.inset(r, 1., 1.), 8., tint(theme.chrome.card, 255));
        let icon = rect(r.x + self.px(3.), r.y, self.px(28.), r.height);
        self.p.icon(icon, Icon::Search, theme.chrome.secondary);
        let mut text = rect(
            right(icon),
            r.y,
            right(r) - right(icon) - self.px(7.),
            r.height,
        );
        self.hit(a, r);
        if a == Action::Filter && !field.value.is_empty() && r.width > self.px(142.) {
            text.width = (text.width - self.px(25.)).max(1);
            self.icon(
                Action::Clear,
                rect(right(text), r.y, self.px(28.), r.height),
                Icon::Close,
            )
        }
        (
            Some(text),
            field.paint(&mut self.p, theme, text, focused, placeholder),
        )
    }
    pub fn rule(&mut self, r: Rect) {
        self.p.fill(r, 0., self.theme.chrome.rule)
    }
    fn button(&mut self, a: Action, r: Rect, title: &str, active: bool) {
        let over = self.hover == Some(a);
        let bg = if active {
            tint(self.accent, if over { 222 } else { 255 })
        } else {
            tint(self.theme.chrome.label, if over { 35 } else { 15 })
        };
        self.p.fill(r, if r.height<=self.px(26.){5.}else{8.}, bg);
        self.p.text(
            self.p.inset(r, 2., 0.),
            title,
            if r.height<=self.px(26.){Style::Message}else{Style::Heading},
            Align::Center,
            if active {
                [255; 3]
            } else {
                self.theme.chrome.label
            },
        );
        self.hit(a, r)
    }
    fn icon(&mut self, a: Action, r: Rect, ico: Icon) {
        if self.hover == Some(a) {
            self.p.fill(r, 7., self.theme.chrome.tile)
        }
        self.p.icon(r, ico, self.theme.chrome.label);
        self.hit(a, r)
    }
    pub fn scroll(&mut self, b: Bounds, top: f64, rows: usize) {
        let r = b.body;
        let max = rows as f64 - b.page();
        if max <= 0. || r.height <= 0 {
            return;
        }
        let height = ((r.height as f64 * b.page() / rows as f64).round() as i32)
            .max(self.px(20.))
            .min(r.height);
        let at = r.y + ((r.height - height) as f64 * top / max).round() as i32;
        self.p.fill(
            rect(right(r) - self.px(6.), at, self.px(3.).max(1), height),
            1.5,
            tint(self.theme.chrome.secondary, 105),
        )
    }
    fn empty(&mut self, r: Rect, title: &str, note: &str) {
        let r = self.p.inset(r, 10., 0.);
        let y = r.y + r.height / 2;
        let h = self.px(22.);
        self.p.text(
            rect(r.x, y - h, r.width, h),
            title,
            Style::Heading,
            Align::Center,
            self.theme.chrome.label,
        );
        self.p.text(
            rect(r.x, y, r.width, h),
            note,
            Style::Message,
            Align::Center,
            self.theme.chrome.secondary,
        )
    }
}
fn kind(path: &str) -> String {
    let extension = path.rsplit_once('.').map_or("", |(_, e)| e);
    if extension.is_empty()
        || extension.len() > 5
        || !extension.chars().all(|c| c.is_ascii_alphanumeric())
    {
        "TXT".into()
    } else {
        extension.to_ascii_uppercase()
    }
}
fn short(path: &str, width: i32, scale: f64) -> String {
    if path.len() < 96 && measure(path, scale) <= width {
        return path.to_owned();
    }
    let mut name = path.rsplit('/').take(4).collect::<Vec<_>>();
    while !name.is_empty() {
        let s = format!(
            "…/{}",
            name.iter().rev().copied().collect::<Vec<_>>().join("/")
        );
        if measure(&s, scale) <= width || name.len() == 1 {
            return s;
        }
        name.pop();
    }
    String::new()
}
impl Files {
    pub(super) fn fit(&mut self, b: Bounds) {
        if self.opening.is_some() {
            return;
        }
        if self.picking {
            self.scroll = self
                .scroll
                .clamp(0., (self.results.len() as f64 - b.page()).max(0.))
        } else if let (Some(preview),Some(e))=(&mut self.preview,&self.editor) {
            preview.fit(&e.field.value,b);
        } else if let Some(e) = self.current_mut() {
            e.fit(b.cols, b.page())
        }
    }
    fn location(&self, room: i32, s: f64) -> String {
        let root = self.catalog.as_ref().map_or(&self.folder, |c| &c.root);
        let host = if self.connection.remote() {
            self.connection.name()
        } else {
            "This computer"
        };
        let root = root.trim_end_matches('/');
        // A quit can reveal a draft from a different project. Keep the
        // parent directories when space allows, even for equal basenames.
        let name = if matches!(self.dialog, Dialog::Confirm(_)) {
            root
        } else {
            root.rsplit('/').next().unwrap_or(root)
        };
        let name = if name.is_empty() { "/" } else { name };
        let name = visible(name);
        let path = short(&name, room - measure(host, s) - px(s, 22.), s);
        if room < px(s, 150.) {
            path
        } else {
            format!("{host}   /   {path}")
        }
    }
    fn progress(&self, c: &mut Canvas, b: Bounds, o: &super::Opening) -> Option<Rect> {
        let p = |n| px(b.scale, n);
        let ch = &c.theme.chrome;
        let name = short(&visible(&o.path), b.head.width, b.scale);
        c.p.text(b.head, &name, Style::Title, Align::Start, ch.label);
        let stack = b.foot.height > p(44.);
        let mut info = if stack {
            rect(b.foot.x, bottom(b.foot) - p(38.), b.foot.width, p(38.))
        } else {
            b.foot
        };
        let mut button = |action, title, active| {
            let width = p(76.).min((b.foot.width - p(6.)) / 2);
            let height = p(29.).min(b.foot.height);
            let r = rect(right(info) - width, info.y + (info.height - height) / 2, width, height);
            info.width = (info.width - width - p(6.)).max(0);
            c.button(action, r, title, active);
        };
        let status = if o.confirming {
            button(Action::Cancel, "Keep", true);
            button(Action::Discard, "Discard", false);
            "Discard this draft?".to_owned()
        } else {
            button(Action::Cancel, if o.edited() { "Cancel…" } else { "Cancel" }, false);
            if !self.busy() {
                button(Action::Refresh, "Retry", true);
            }
            if let Some(issue) = self.issue {
                issue.short().to_owned()
            } else if let Some(message) = self.notice {
                message.to_owned()
            } else if o.rejected {
                "Input too large. Paste again after opening.".to_owned()
            } else {
                let room = if stack { b.foot.width } else { info.width };
                let location = self.location(room - p(115.), b.scale);
                format!("Opening line {}   ·   {location}", o.line)
            }
        };
        if stack {
            info = rect(b.foot.x, b.foot.y, b.foot.width, p(24.));
        }
        c.p.text(info, &status, Style::Message, Align::Start, ch.secondary);
        (o.edited() && b.body.height > 0).then(|| {
            o.draft.draw_focused(&mut c.p, b.body, c.theme, "", !o.confirming)
        })
    }

    fn picker(&self, c: &mut Canvas, b: Bounds) -> (Option<Rect>, Option<Rect>) {
        use Action::*;
        let p = |x| px(b.scale, x);
        let ch = &c.theme.chrome;
        let gap = p(if b.narrow { 9. } else { 16. });
        let right_button = rect(
            right(b.head) - gap - p(30.),
            b.head.y + (b.head.height - p(30.)) / 2,
            p(30.),
            p(30.),
        );
        c.icon(Close, right_button, Icon::Close);
        let title = rect(b.head.x + gap, b.head.y, p(105.), b.head.height);
        c.p.text(title, "Open File", Style::Dialog, Align::Start, ch.label);
        let info = rect(
            right(title),
            title.y,
            right_button.x - right(title) - p(8.),
            title.height,
        );
        c.p.text(
            info,
            &self.location(info.width, b.scale),
            Style::Message,
            Align::End,
            ch.secondary,
        );
        let search = rect(
            b.bar.x + gap,
            b.bar.y,
            b.bar.width - gap * 2,
            b.bar.height - p(if b.tiny { 3. } else { 8. }),
        );
        let result = c.field(
            Filter,
            search,
            &self.query,
            true,
            if b.narrow {
                "File name or file:line"
            } else {
                "Search files by name or path, or type file:line"
            },
        );
        let waiting = self.waiting();
        if self.results.is_empty() {
            let (title, note) = if self.busy() || waiting {
                ("Reading project…", "You can already type a name.")
            } else if self.issue.is_some() {
                ("Couldn't open files", "Check the computer and try again.")
            } else if self.query.value.is_empty() {
                ("No files here", "Open a project or create a file first.")
            } else {
                ("No matching files", "Try a shorter name or path.")
            };
            c.empty(b.body, title, note);
        } else if let Some(catalog) = &self.catalog {
            c.p.marks.push(Mark::Clip(Some(b.body)));
            let start = self.scroll.floor() as usize;
            for (pos, &i) in self
                .results
                .iter()
                .enumerate()
                .skip(start)
                .take(b.page().ceil() as usize + 1)
            {
                let Some(path) = catalog.paths.get(i) else {
                    continue;
                };
                let row = b.row(pos, self.scroll);
                let hit = b.clipped(row);
                let a = Pick(pos);
                if !waiting {
                    c.hit(a, hit)
                }
                let chosen = pos == self.chosen;
                let over = self.hover == Some(a);
                if chosen || over {
                    c.p.fill(
                        c.p.inset(row, 6., 1.),
                        9.,
                        if chosen {
                            tint(c.accent, if c.theme.is_dark() { 58 } else { 25 })
                        } else {
                            ch.group
                        },
                    )
                }
                let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
                let icon = rect(
                    row.x + gap,
                    row.y + (row.height - p(29.)) / 2,
                    p(48.),
                    p(29.),
                );
                let ink = match super::syntax::language(name) {
                    super::syntax::Language::Hash => super::syntax::Tone::Value.ink(c.theme),
                    super::syntax::Language::Slash => super::syntax::Tone::Type.ink(c.theme),
                    super::syntax::Language::Data => super::syntax::Tone::Number.ink(c.theme),
                    super::syntax::Language::Markdown => super::syntax::Tone::Keyword.ink(c.theme),
                    _ => ch.secondary,
                };
                c.p.fill(icon, 6., tint(ink, 25));
                c.p.text(icon, &kind(name), Style::Caption, Align::Center, ink);
                let recent = self.query.value.is_empty() && self.recents.contains(&i);
                let right_text = if recent && !b.narrow {
                    "Recent"
                } else if chosen {
                    "↵"
                } else {
                    ""
                };
                let w = p(if recent && !b.narrow { 58. } else { 22. });
                let end = rect(right(row) - w - gap, row.y, w, row.height);
                c.p.text(
                    end,
                    right_text,
                    Style::Note,
                    Align::End,
                    if chosen { c.ink } else { ch.secondary },
                );
                let x = right(icon) + p(11.);
                let width = end.x - x - p(4.);
                let label = rect(x, row.y, width, row.height);
                if dir.is_empty() || b.tiny {
                    c.p.text(
                        label,
                        if b.tiny { path } else { name },
                        Style::Heading,
                        Align::Start,
                        ch.label,
                    )
                } else {
                    let y = row.y + row.height / 2;
                    c.p.text(
                        rect(x, y - p(19.), width, p(20.)),
                        name,
                        Style::Heading,
                        Align::Start,
                        ch.label,
                    );
                    c.p.text(
                        rect(x, y + p(1.), width, p(17.)),
                        &short(dir, width, b.scale),
                        Style::Note,
                        Align::Start,
                        ch.secondary,
                    )
                }
            }
            c.p.marks.push(Mark::Clip(None));
            c.scroll(b, self.scroll, self.results.len());
        }
        c.rule(rect(b.foot.x, b.foot.y, b.foot.width, 1));
        let refresh = rect(
            b.foot.x + gap,
            b.foot.y + (b.foot.height - p(28.)) / 2,
            p(65.),
            p(28.),
        );
        if !self.busy() {
            c.button(Refresh, refresh, "Refresh", false)
        }
        let number = self.results.len();
        let label = if self.busy() {
            "Opening…".into()
        } else if waiting {
            "Searching…".into()
        } else if let Some(e) = self.issue {
            if b.narrow {
                e.short().into()
            } else {
                e.message().into()
            }
        } else if let Some(n) = self.notice {
            n.into()
        } else if b.narrow {
            format!("{number} files")
        } else {
            format!(
                "{number} {}   ·   ↑↓  Move      ↵  Open      Esc  Back",
                if number == 1 { "file" } else { "files" }
            )
        };
        let footer = rect(
            right(refresh) + p(8.),
            b.foot.y,
            right(b.foot) - right(refresh) - gap - p(8.),
            b.foot.height,
        );
        c.p.text(
            footer,
            &label,
            Style::Message,
            Align::End,
            if self.issue.is_some() {
                ch.status[4]
            } else {
                ch.secondary
            },
        );
        result
    }

    fn editor_chrome(&self, c: &mut Canvas, b: Bounds) -> (Option<Rect>, Option<Rect>) {
        use Action::*;
        let Some(e) = self.current() else {
            return (None, None);
        };
        let p = |x| px(b.scale, x);
        let ch = &c.theme.chrome;
        let gap = p(if b.narrow {5.} else {8.});
        let head = b.head;
        let h=p(26.);
        let row=|r:Rect,x,w|rect(x,r.y+(r.height-h)/2,w,h);
        let back=row(head,head.x+gap,p(26.));
        c.icon(Back,back,Icon::Folder);
        let mut end=right(head)-gap;
        if let Some(close)=self.tab_close{
            c.hit(Close,close);
        }else{
            let close=row(head,end-p(26.),p(26.));
            c.icon(Close,close,Icon::Close);
            end=close.x-p(3.);
        }
        if self.outside.is_none() && e.doc.editable && (e.dirty() || self.busy()) {
            let save = row(head, end - p(55.), p(55.));
            end = save.x - p(4.);
            if e.dirty() && !self.busy() && self.attached && !self.check_before_save {
                c.button(Save, save, "Save", true)
            } else {
                c.p.text(
                    save,
                    if matches!(self.pending.as_ref().map(|p| p.job), Some(Job::Save(_))) {
                        "Saving"
                    } else if e.dirty() {
                        "Edited"
                    } else {
                        "Saved"
                    },
                    Style::Message,
                    Align::Center,
                    ch.secondary,
                )
            }
        }
        if !b.narrow && self.outside.is_none() {
            let find = row(head, end - p(32.), p(32.));
            end = find.x - p(4.);
            c.icon(Find, find, Icon::Search);
            if e.undoable() && head.width >= p(512.) {
                let undo = row(head, end - p(54.), p(54.));
                end = undo.x - p(4.);
                c.button(Undo, undo, "Undo", false)
            }
            if e.redoable() && head.width >= p(512.) {
                let redo = row(head, end - p(54.), p(54.));
                end = redo.x - p(4.);
                c.button(Redo, redo, "Redo", false)
            }
        }
        if self.markdown() {
            let w=p(72.).min((end-right(back)-gap).max(0));
            let toggle=row(head,end-w,w);
            end=toggle.x-p(4.);
            c.button(self.preview_action(),toggle,if self.preview.is_some() {"Source"}else{"Preview"},false);
        }
        let x=right(back)+p(4.);
        let width=end-x-p(5.);
        let (dir,name) = e.doc.path.rsplit_once('/').unwrap_or(("", &e.doc.path));
        let root=self.catalog.as_ref().map_or(&self.folder,|catalog| &catalog.root);
        let basename=root.trim_end_matches('/').rsplit('/').next().unwrap_or(root);
        let host=self.connection.remote().then(||self.connection.name());
        let mut parts=Vec::with_capacity(4);
        if let Some(host)=host { parts.push(host); }
        parts.push(basename);
        if !dir.is_empty() { parts.push(dir); }
        // A compact tab may only have room for the disambiguating folder.
        if self.tab_close.is_none() || head.width < p(620.) {
            parts.push(name);
        }
        let breadcrumb=visible(&parts.join("   /   "));
        c.p.text(rect(x,head.y,width,head.height),&short(&breadcrumb,width,b.scale),Style::Message,Align::Start,ch.secondary);
        c.hit(Back,rect(x,head.y,width,head.height));
        let mut fields = (None, None);
        if self.outside.is_some() {
            let bar = b.bar;
            let free = bar.width - 2 * gap;
            let w = free / 4;
            let btn = |i| row(bar, bar.x + gap + i * w, w - p(3.));
            c.button(Draft, btn(0), "Draft", !self.on_disk);
            c.button(Disk, btn(1), "On disk", self.on_disk);
            c.button(
                Keep,
                btn(2),
                if b.narrow { "Keep" } else { "Keep draft" },
                false,
            );
            c.button(
                UseDisk,
                btn(3),
                if b.narrow { "Load" } else { "Use disk copy" },
                false,
            );
        } else if let Some(find) = &e.find {
            let bar = b.bar;
            let close = row(bar, right(bar) - gap - p(29.), p(29.));
            c.icon(Done, close, Icon::Close);
            let next = row(bar, close.x - p(30.), p(28.));
            c.button(Next, next, "↓", false);
            let prev = row(bar, next.x - p(31.), p(28.));
            c.button(Prev, prev, "↑", false);
            let count = if b.narrow { p(44.) } else { p(88.) };
            let field = row(bar, bar.x + gap, prev.x - count - bar.x - gap - p(3.));
            let status = format!(
                "{}/{}{}",
                find.index.map_or(0, |i| i + 1),
                find.hits.len(),
                if find.hits.len() == 10000 { "+" } else { "" }
            );
            c.p.text(
                rect(right(field), bar.y, count, bar.height),
                &status,
                Style::Note,
                Align::Center,
                ch.secondary,
            );
            fields = c.field(Find, field, &find.query, find.focus, "Find");
        }
        c.rule(rect(b.body.x, b.body.y, b.body.width, 1));
        c.rule(rect(b.foot.x, b.foot.y, b.foot.width, 1));
        let ft = b.foot;
        let mut end = right(ft) - gap;
        let issue = self.issue.or_else(|| {
            self.check_before_save
                .then_some(crate::review::files::Issue::Conflict)
        });
        let problem = issue.is_some() || !self.attached;
        if self.outside.is_none() {
            if problem && self.attached && !self.busy() {
                let r = row(ft, end - p(88.), p(88.));
                end = r.x - p(4.);
                c.button(Check, r, "Check file", false);
            } else if !problem {
                let r = row(
                    ft,
                    end - p(if b.narrow { 57. } else { 94. }),
                    p(if b.narrow { 57. } else { 94. }),
                );
                end = r.x - p(4.);
                c.button(Ask, r, if b.narrow { "Ask" } else { "Ask agent" }, true);
            }
        }
        let compact = ft.width < p(580.);
        if !problem && self.outside.is_none() {
            let r = row(
                ft,
                end - p(if compact { 30. } else { 86. }),
                p(if compact { 30. } else { 86. }),
            );
            end = r.x - p(4.);
            if compact {
                c.icon(Copy, r, Icon::Copy)
            } else {
                c.button(Copy, r, "Copy path", false)
            }
            if b.narrow {
                let r = row(ft, end - p(30.), p(30.));
                end = r.x - p(4.);
                c.icon(Find, r, Icon::Search)
            }
            if !compact {
                let r = row(ft, end - p(65.), p(65.));
                end = r.x - p(4.);
                c.button(Check, r, "Reload", false)
            }
        }
        let status = if !self.attached {
            if b.narrow {
                "Terminal changed. Copy your draft."
            } else {
                "Terminal changed. Copy or close this draft."
            }
            .into()
        } else if let Some(issue) = issue {
            if compact {
                issue.short().to_string()
            } else {
                issue.message().to_string()
            }
        } else if let Some(s) = self.notice {
            s.into()
        } else if self.outside.is_some() {
            if compact {
                "Compare your draft with the disk copy."
            } else {
                "File changed outside Moonship. Compare before saving."
            }
            .into()
        } else if self.busy() {
            "Checking file…".into()
        } else if self.preview.is_some() {
            if compact { "Preview".into() } else { "Double-click a line to edit".into() }
        } else {
            let (a, z) = e.line_span();
            let line = if a == z {
                format!("Ln {}", a + 1)
            } else {
                format!("Lines {}–{}", a + 1, z + 1)
            };
            if compact {
                line
            } else if !e.doc.editable {
                format!("{line}   ·   Read only")
            } else {
                format!(
                    "{line} of {}    ·    UTF-8    ·    {}",
                    e.lines.len(),
                    if e.doc.crlf { "CRLF" } else { "LF" }
                )
            }
        };
        c.p.text(
            rect(ft.x + gap, ft.y, end - ft.x - gap - p(3.), ft.height),
            &status,
            Style::Message,
            Align::Start,
            if problem { ch.status[4] } else { ch.secondary },
        );
        fields
    }
    fn modal(&self, c: &mut Canvas, b: Bounds) {
        use Action::*;
        if self.dialog == Dialog::None {
            return;
        }
        let ch = &c.theme.chrome;
        let p = |x| px(b.scale, x);
        let panel = b.panel;
        let w = (panel.width - p(14.)).min(p(442.)).max(1);
        let small = w < p(355.);
        let count = if self.dialog == Dialog::Agent {
            self.agents.len()
        } else {
            0
        };
        let h = (p(if count > 0 {
            98.
        } else if small {
            165.
        } else {
            146.
        }) + count as i32 * p(40.))
        .min(panel.height - p(10.))
        .max(1);
        let r = rect(
            panel.x + (panel.width - w) / 2,
            panel.y + (panel.height - h) / 2,
            w,
            h,
        );
        c.hits.clear();
        c.p.fill(panel, card::RADIUS, tint([0, 0, 0], 112));
        card::frame(r, b.scale, c.theme, c.p.marks);
        let gap = p(if small { 9. } else { 17. });
        let x = r.x + gap;
        let room = w - 2 * gap;
        let heading = rect(x, r.y + p(9.), room, p(24.));
        if self.dialog == Dialog::Agent {
            let close = rect(right(r) - gap - p(28.), r.y + p(7.), p(28.), p(28.));
            c.icon(Cancel, close, Icon::Close);
            c.p.text(
                rect(x, heading.y, room - p(32.), heading.height),
                "Ask about this code",
                Style::Dialog,
                Align::Start,
                ch.label,
            );
            let label = if small {
                "Review before sending".to_string()
            } else {
                format!(
                    "{}   ·   Review before sending",
                    self.current().unwrap().reference()
                )
            };
            let text = rect(x, bottom(heading), room, p(19.));
            c.p.text(text, &label, Style::Note, Align::Start, ch.secondary);
            let y = bottom(text) + p(5.);
            let avail = bottom(r) - gap - y;
            let visible = (avail / p(34.).max(1)).max(1) as usize;
            let offset = self.provider.saturating_sub(visible - 1);
            let row = (avail / visible.min(count).max(1) as i32).clamp(1, p(42.));
            for (i, agent) in self.agents.iter().enumerate().skip(offset).take(visible) {
                let area = rect(x, y + row * (i - offset) as i32, room, row - p(3.));
                c.button(Agent(i), area, &agent.title(), i == self.provider)
            }
            if visible < count {
                c.p.text(
                    rect(x, bottom(r) - p(16.), room, p(16.)),
                    &format!("↑ ↓   {} / {}", self.provider + 1, count),
                    Style::Caption,
                    Align::Center,
                    ch.secondary,
                )
            }
        } else {
            let can = self.attached
                && self.outside.is_none()
                && self.editor.as_ref().is_some_and(|e| e.doc.editable);
            let title = if can {
                "Save changes?"
            } else if self.outside.is_some() {
                "File changed on disk"
            } else {
                "Save unavailable"
            };
            c.p.text(heading, title, Style::Dialog, Align::Start, ch.label);
            let name = visible(self.editor.as_ref().map_or("", |e| e.doc.path.as_str()));
            let file = rect(x, bottom(heading) + p(1.), room, p(22.));
            c.p.text(file, &short(&name, room, b.scale), Style::Diff, Align::Start, ch.label);
            let h = p(32.);
            let y = bottom(r) - gap - h;
            let stack = small && can && y - bottom(file) >= h + p(26.);
            let buttons = if stack { y - h - p(6.) } else { y };
            let place = rect(x, bottom(file), room, p(20.).min(buttons - bottom(file)));
            if place.height >= p(14.) {
                c.p.text(place, &self.location(room, b.scale), Style::Note, Align::Start, ch.secondary);
            }
            if !can {
                let width = (room - p(6.)) / 2;
                c.button(Discard, rect(x, y, width, h), "Discard", false);
                c.button(Cancel, rect(x + width + p(6.), y, width, h), "Cancel", true);
            } else if stack {
                let width = (room - p(6.)) / 2;
                c.button(Cancel, rect(x, y - h - p(6.), width, h), "Cancel", false);
                c.button(
                    Discard,
                    rect(x + width + p(6.), y - h - p(6.), width, h),
                    "Discard",
                    false,
                );
                c.button(SaveThen, rect(x, y, room, h), "Save", true)
            } else {
                let width = (room - p(12.)) / 3;
                c.button(Discard, rect(x, y, width, h), "Discard", false);
                c.button(
                    Cancel,
                    rect(x + width + p(6.), y, width, h),
                    "Cancel",
                    false,
                );
                c.button(SaveThen, rect(x + 2 * width + p(12.), y, width, h), "Save", true)
            }
        }
    }
    pub(super) fn scene(&self, b: Bounds, t: &Theme, paint: bool) -> Scene {
        let mut marks = Vec::new();
        let mut hits = Vec::new();
        let opening = self.visible_opening();
        if self.opening.is_some() && opening.is_none() && self.editor.is_none() {
            return Scene { marks, cursor: None, field: None, hits };
        }
        if self.picking() {
            marks.push(card::filled(b.screen, 0., b.scale, [0, 0, 0, 79]));
            card::frame(b.panel, b.scale, t, &mut marks);
        } else {
            marks.push(card::filled(b.panel,0.,b.scale,tint(t.background,255)));
            marks.push(card::filled(b.head,0.,b.scale,tint(t.chrome.window,255)));
            marks.push(card::filled(b.foot,0.,b.scale,tint(t.chrome.window,255)));
        }
        let mut c = Canvas {
            p: Paint {
                marks: &mut marks,
                scale: b.scale,
            },
            theme: t,
            hits: &mut hits,
            hover: self.hover,
            accent: if t.is_dark() {
                [64, 99, 205]
            } else {
                [43, 88, 188]
            },
            ink: if t.is_dark() {
                [160, 186, 255]
            } else {
                [41, 79, 168]
            },
        };
        if let Some(o) = opening {
            let cursor = self.progress(&mut c, b, o);
            return Scene { marks, cursor, field: None, hits };
        }
        let (field, mut cursor) = if self.picking {
            self.picker(&mut c, b)
        } else {
            self.editor_chrome(&mut c, b)
        };
        if !self.picking
            && let Some(editor) = self.current()
        {
            c.hit(Action::Code, b.body);
            if let Some(preview)=&self.preview {
                if paint{preview.draw(&mut c,b,editor.field.selection().map(|_|editor.line_span()));}
            }else if paint {
                let focused = !self.terminal_focus &&
                    editor.find.as_ref().is_none_or(|f| !f.focus) && self.dialog == Dialog::None;
                let caret = editor.draw(&mut c, b, focused);
                if focused {
                    cursor = caret
                }
            }
        }
        if self.dialog != Dialog::None {
            cursor = None;
            self.modal(&mut c, b)
        }
        Scene {
            marks,
            cursor,
            field,
            hits,
        }
    }
    pub fn describe(&self, area: Rect, s: f64, t: &Theme) -> String {
        let b = Bounds::new(self, area, s);
        let scene = self.scene(b, t, false);
        let mode = if self.opening.is_some() {
            "opening"
        } else if self.picking {
            "picker"
        } else if self.on_disk {
            "disk"
        } else {
            "editor"
        };
        let mut out = format!("files {} {} {mode} {:?}\n", self.id, b.panel, self.dialog);
        if matches!(self.dialog, Dialog::Confirm(_)) {
            let root = self.catalog.as_ref().map_or(&self.folder, |c| &c.root);
            let _ = writeln!(out, "file-destination {} {} {}", visible(self.connection.name()), visible(root), visible(self.path().unwrap_or("")));
        }
        if self.busy() || self.waiting() {
            out.push_str("files-busy\n")
        }
        if let Some(issue) = self.issue {
            let _ = writeln!(out, "files-error {issue:?}");
        }
        if let Some(o) = &self.opening {
            let _ = writeln!(out, "file-opening {} {} {}", visible(&o.path), b.body, o.draft.field.value.len());
        } else if let Some(e) = self.current() {
            let (a, z) = e.line_span();
            let _ = writeln!(
                out,
                "files-lines {} {} {} {}",
                a + 1,
                z + 1,
                e.lines.len(),
                e.dirty()
            );
            if !self.picking && let Some(preview)=&self.preview{
                preview.describe(b,&mut out,self.current().and_then(|e|e.field.selection().map(|_|e.line_span())));
            }else if !self.picking {
                for (i, row) in e
                    .rows
                    .iter()
                    .enumerate()
                    .skip(e.top as usize)
                    .take(b.page().ceil() as usize + 1)
                {
                    let r = b.clipped(b.row(i, e.top));
                    if r.height > 0 {
                        let _ = writeln!(out, "file-line {} {r}", row.line + 1);
                    }
                }
            }
        }
        for (a, r) in scene.hits {
            let key = format!("{a:?}")
                .to_ascii_lowercase()
                .replace('(', " ")
                .replace(')', "");
            let _ = writeln!(out, "file {key} {r}");
        }
        out
    }
}

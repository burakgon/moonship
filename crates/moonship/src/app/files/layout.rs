//! Layout is the shared source of truth for drawing, pointer input, IME,
//! scrolling and the UI tests. Rectangles are always in backing pixels.
use super::{Action, Dialog, Files, Job};
use crate::app::{
    card::{self, Paint, tint},
    glyphs::Style,
    icons::{self, Icon},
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
    pub panel: Rect,
    pub body: Rect,
    /// The line at the top: where the file is, and what can be done.
    pub head: Rect,
    /// The amber line of a file changed on disk, or the find bar.
    pub bar: Rect,
    pub code: Rect,
    pub step: i32,
    pub cols: usize,
    pub narrow: bool,
    /// Markdown as it is meant, beside its source.
    pub aside: Option<Rect>,
}
impl Bounds {
    pub fn new(f: &Files, area: Rect, scale: f64) -> Self {
        let p = |n| px(scale, n);
        let narrow = area.width < p(460.);
        let head = rect(area.x, area.y, area.width, p(32.));
        let searching = f.current().is_some_and(|e| e.find.is_some()) || f.going.is_some() || f.big_bar();
        let replacing = f.going.is_none() && f.current().and_then(|e| e.find.as_ref()).is_some_and(|f| f.replace.is_some());
        let height = if f.outside.is_some() {
            p(44.)
        } else if replacing {
            p(43. + 34.)
        } else if searching {
            p(43.)
        } else {
            0
        };
        let bar = rect(area.x, bottom(head), area.width, height);
        let mut body = rect(area.x, bottom(bar) + p(2.), area.width, bottom(area) - bottom(bar) - p(2.));
        // Side by side, the source at the left and what it means at the
        // right; where there is no room for both, the source alone.
        let aside = (f.both() && area.width >= p(620.)).then(|| {
            let half = area.width / 2;
            let aside = rect(body.x + half + p(1.).max(1), body.y, body.width - half - p(1.).max(1), body.height);
            body.width = half;
            aside
        });
        let n = f.current().map(|e| e.lines.len()).or_else(|| f.big().map(|big| big.count().unwrap_or(1 << 20) as usize)).unwrap_or(1);
        let gutter = p(if narrow { 19. } else { 26. }) + measure(&"0".repeat((n.ilog10() as usize + 1).max(2)), scale);
        let code = rect(body.x + gutter, body.y, body.width - gutter - p(if narrow { 9. } else { 18. }), body.height);
        let advance = measure("01234567890123456789", scale) as f64 / 20.;
        let cols = ((code.width - p(5.)).max(1) as f64 / advance.max(1.)).floor().max(1.) as usize;
        let mut bounds = Self { scale, panel: area, body, head, bar, code, step: p(21.).max(1), cols, narrow, aside };
        // A file on its way: a small card at the foot of where it will be,
        // with what is typed before it is there.
        if let Some(o) = f.visible_opening() {
            let width = (area.width - p(24.)).min(p(460.)).max(0);
            let draft = if o.edited() { o.draft.height(width - p(16.), scale).min(p(84.)) } else { 0 };
            let height = (p(36.) + draft).min(area.height);
            let x = area.x + (area.width - width) / 2;
            let y = (bottom(area) - height - p(16.)).max(area.y);
            bounds.panel = rect(x, y, width, height);
            bounds.head = rect(x, y, width, p(36.));
            bounds.body = rect(x + p(8.), y + p(36.), width - p(16.), draft - p(6.));
        }
        bounds
    }
    /// The bounds of what is beside the source, for its Markdown.
    pub fn reading(self) -> Self {
        match self.aside {
            Some(aside) => Self { body: aside, code: aside, narrow: aside.width < px(self.scale, 460.), aside: None, ..self },
            None => self,
        }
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
    pub ink: Rgb,
    hits: &'a mut Vec<(Action, Rect)>,
    hover: Option<Action>,
}
impl Canvas<'_> {
    pub fn px(&self, n: f64) -> i32 {
        self.p.px(n)
    }
    pub(super) fn hit(&mut self, a: Action, r: Rect) {
        if r.width > 0 && r.height > 0 {
            self.hits.push((a, r))
        }
    }
    pub(super) fn field(
        &mut self,
        a: Action,
        r: Rect,
        field: &TextField,
        focused: bool,
        placeholder: &str,
    ) -> (Option<Rect>, Option<Rect>) {
        let theme = self.theme;
        if focused {
            self.p.fill(self.p.inset(r, -2., -2.), 10., tint(theme.accent(), 0xc0));
            self.p.fill(r, 8., tint(theme.chrome.card, 255));
        }
        self.p.fill(r, 8., tint(theme.chrome.label, 0x12));
        // Only what finds has the sign of finding.
        let start = if a == Action::Find {
            let icon = rect(r.x + self.px(3.), r.y, self.px(28.), r.height);
            self.p.icon(icon, Icon::Search, theme.chrome.secondary);
            right(icon)
        } else {
            r.x + self.px(10.)
        };
        let text = rect(start, r.y, right(r) - start - self.px(7.), r.height);
        self.hit(a, r);
        (Some(text), field.paint(&mut self.p, theme, text, focused, placeholder))
    }
    /// A button of the editor's lines: a quiet face, lighter under the
    /// pointer.
    pub(super) fn button(&mut self, a: Action, r: Rect, title: &str, style: Style, ink: Rgb) {
        let over = self.hover == Some(a);
        self.p.fill(r, if r.height <= self.px(24.) { 7. } else { 8. }, tint(self.theme.chrome.label, if over { 0x20 } else { 0x12 }));
        self.p.text(r, title, style, Align::Center, ink);
        self.hit(a, r)
    }
    /// A button with the key that presses it, at its end.
    pub(super) fn button_key(&mut self, a: Action, r: Rect, title: &str, key: &str) {
        let over = self.hover == Some(a);
        let ch = &self.theme.chrome;
        self.p.fill(r, 8., tint(ch.label, if over { 0x20 } else { 0x12 }));
        let wide = (Style::Message.wide(key) * self.p.scale).ceil() as i32;
        let pad = self.px(12.);
        self.p.text(rect(r.x + pad, r.y, r.width - wide - pad * 2 - self.px(6.), r.height), title, Style::Message, Align::Start, ch.label);
        self.p.text(rect(right(r) - pad - wide, r.y, wide, r.height), key, Style::Message, Align::End, ch.tertiary);
        self.hit(a, r)
    }
    /// Choices of which one is chosen, side by side up to `end`: where
    /// they begin.
    pub(super) fn segments(&mut self, end: i32, y: i32, height: i32, items: &[(Action, &str, bool)]) -> i32 {
        let pad = self.px(10.);
        let inset = self.px(2.);
        let widths: Vec<i32> = items.iter().map(|(_, word, _)| (Style::Message.wide(word) * self.p.scale).ceil() as i32 + 2 * pad).collect();
        let total = widths.iter().sum::<i32>() + 2 * inset;
        let group = rect(end - total, y, total, height);
        let ch = &self.theme.chrome;
        self.p.fill(group, 8., tint(ch.label, 0x0e));
        let mut x = group.x + inset;
        for (&(a, word, chosen), width) in items.iter().zip(widths) {
            let r = rect(x, y + inset, width, height - 2 * inset);
            if chosen {
                self.p.fill(r, 6., tint(ch.label, if self.theme.is_dark() { 0x26 } else { 0x1c }));
            } else if self.hover == Some(a) {
                self.p.fill(r, 6., tint(ch.label, 0x10));
            }
            self.p.text(r, word, Style::Message, Align::Center, if chosen { ch.label } else { ch.secondary });
            if !chosen {
                self.hit(a, r);
            }
            x += width;
        }
        group.x
    }
    pub(super) fn icon(&mut self, a: Action, r: Rect, ico: Icon, side: f64) {
        let over = self.hover == Some(a);
        if over {
            self.p.fill(r, crate::app::theme::scale::CONTROL, self.theme.over())
        }
        self.p.sized(r, ico, side, if over { self.theme.chrome.label } else { self.theme.chrome.secondary });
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
}

/// How a key is written with Command, or with Control on Linux.
const ASK_KEY: &str = if cfg!(target_os = "macos") { "⌘⏎" } else { "Ctrl+⏎" };

impl Files {
    pub(super) fn fit(&mut self, b: Bounds) {
        if self.opening.is_some() {
            return;
        }
        self.big_fit(b);
        let alone = self.preview.as_ref().is_some_and(|p| !p.both);
        self.settle_notes();
        self.lay_notes(b);
        if !alone && let Some(e) = self.current_mut() {
            e.wrap = super::wrap::wraps(&e.doc.path);
            e.fit(b.cols, b.page());
            e.fit_across(b);
        }
        if let (Some(t), Some(e)) = (&mut self.table, &self.editor) {
            t.fit(&e.doc.path, &e.field.value, b);
        }
        if let (Some(preview), Some(e)) = (&mut self.preview, &self.editor) {
            if alone {
                preview.fit(&e.field.value, b);
            } else if b.aside.is_some() {
                let r = b.reading();
                preview.fit(&e.field.value, r);
                preview.follow(e.rows.get(e.at_shown(e.top.max(0.) as usize).0).map_or(1, |row| row.line + 1), r);
            }
        }
    }
    /// Where the files are: the computer if it is another one, and the
    /// project.
    pub(super) fn location(&self) -> String {
        let root = self.catalog.as_ref().map_or(&self.folder, |c| &c.root);
        let root = root.trim_end_matches('/');
        let name = root.rsplit('/').next().unwrap_or(root);
        let name = visible(self.project.as_deref().unwrap_or(if name.is_empty() { "/" } else { name }));
        match self.connection.remote() {
            true => format!("{} / {name}", visible(self.connection.name())),
            false => name,
        }
    }
    /// The notice of what was just done, while it is fresh.
    pub(super) fn notice(&self) -> Option<&'static str> {
        self.notice.filter(|(_, when)| when.elapsed() < super::NOTICE).map(|(said, _)| said)
    }
    /// The small card of a file on its way.
    fn progress(&self, c: &mut Canvas, b: Bounds, o: &super::Opening) -> Option<Rect> {
        let p = |n| px(b.scale, n);
        let ch = &c.theme.chrome;
        card::small(b.panel, 12., b.scale, c.theme, c.p.marks);
        let head = b.head;
        let mut end = right(head) - p(6.);
        let mut button = |c: &mut Canvas, action, title: &str| {
            let width = (Style::Tab.wide(title) * b.scale).ceil() as i32 + p(24.);
            let r = rect(end - width, head.y + (head.height - p(26.)) / 2, width, p(26.));
            end = r.x - p(6.);
            c.button(action, r, title, Style::Tab, ch.label);
        };
        let name = visible(o.path.rsplit('/').next().unwrap_or(&o.path));
        let wrong = self.issue.map(|issue| issue.message().to_owned()).or_else(|| self.notice().map(str::to_owned)).or_else(|| o.rejected.then(|| "Input too large. Paste again after opening.".to_owned()));
        let (says, icon) = if o.confirming {
            button(c, Action::Cancel, "Keep");
            button(c, Action::Discard, "Discard");
            ("Discard what you typed?".to_owned(), None)
        } else {
            button(c, Action::Cancel, "Cancel");
            match wrong {
                Some(wrong) => {
                    if !self.busy() {
                        button(c, Action::Refresh, "Retry");
                    }
                    (wrong, Some((Icon::Problem, ch.status[4])))
                }
                None if o.line > 1 => (format!("Opening {name} at line {}", o.line), Some((Icon::Spinner(o.step()), c.theme.accent()))),
                None => (format!("Opening {name}"), Some((Icon::Spinner(o.step()), c.theme.accent()))),
            }
        };
        let x = head.x + p(if icon.is_some() { 34. } else { 14. });
        if let Some((icon, ink)) = icon {
            c.p.sized(rect(head.x + p(12.), head.y, p(14.), head.height), icon, 14., ink);
        }
        c.p.text(rect(x, head.y, end - x - p(4.), head.height), &says, Style::Tab, Align::Start, ch.label);
        (o.edited() && b.body.height > 0).then(|| o.draft.draw_focused(&mut c.p, b.body, c.theme, "", !o.confirming))
    }

    /// The line at the top and the one under it, if any; and the find
    /// field with its caret.
    fn editor_chrome(&self, c: &mut Canvas, b: Bounds) -> (Option<Rect>, Option<Rect>) {
        use Action::*;
        let Some(e) = self.current() else {
            return (None, None);
        };
        let p = |x| px(b.scale, x);
        let ch = &c.theme.chrome;
        let head = b.head;
        let middle = |height: i32| head.y + (head.height - height) / 2;
        let mut end = right(head) - p(10.);
        if let Some(close) = self.tab_close {
            c.hit(Close, close);
        }
        let more = rect(end - p(28.), middle(p(28.)), p(28.), p(28.));
        c.icon(More, more, Icon::More, 16.);
        end = more.x - p(8.);
        if self.outside.is_none() {
            let find = rect(end - p(28.), middle(p(28.)), p(28.), p(28.));
            c.icon(Find, find, Icon::Search, 15.);
            end = find.x - p(8.);
        }
        // Markdown as its source, as it is meant, or both side by side; an
        // SVG as its source or its picture.
        if (self.markdown() || self.svg()) && self.outside.is_none() && head.width >= p(640.) {
            let alone = self.preview.as_ref().is_some_and(|p| !p.both);
            let meant = if self.svg() { "Picture" } else { "Preview" };
            let modes = [(Source, "Source", self.preview.is_none()), (Both, "Side by Side", self.both()), (Preview, meant, alone)];
            end = c.segments(end, middle(p(24.)), p(24.), &modes) - p(10.);
        } else if self.svg_name() && !self.svg() && head.width >= p(480.) {
            // Elsewhere than on a Mac, nothing here draws an SVG.
            let said = "Source only";
            let width = (Style::Message.wide(said) * b.scale).ceil() as i32;
            c.p.text(rect(end - width, head.y, width, head.height), said, Style::Message, Align::End, ch.tertiary);
            end -= width + p(10.);
        }
        // A CSV or TSV file as its source or as its table.
        if self.tabular() && head.width >= p(480.) {
            let modes = [(Source, "Source", self.table.is_none()), (TableView, "Table", self.table.is_some())];
            end = c.segments(end, middle(p(24.)), p(24.), &modes) - p(10.);
        }
        // The notes that wait, on lines of files and on the diff, as the
        // Changes panel has them.
        let waiting = self.notes_waiting();
        if waiting > 0 && self.outside.is_none() && head.width >= p(420.) {
            let words = if waiting == 1 { "Send 1 note…".to_owned() } else { format!("Send {waiting} notes…") };
            let width = (Style::Branch.wide(&words) * b.scale).ceil() as i32 + p(20.);
            let send = rect(end - width, middle(p(24.)), width, p(24.));
            c.p.fill(send, 7., tint(ch.label, if self.hover == Some(SendNotes) { 0x20 } else { 0x12 }));
            c.p.text(send, &words, Style::Branch, Align::Center, ch.label);
            c.hit(SendNotes, send);
            end = send.x - p(10.);
        }
        // A note just deleted, a press away from coming back.
        if self.note_undo() && head.width >= p(420.) {
            let width = (Style::Message.wide("Undo") * b.scale).ceil() as i32 + p(24.);
            let undo = rect(end - width, middle(p(24.)), width, p(24.));
            c.button(UndoNote, undo, "Undo", Style::Message, ch.label);
            end = undo.x - p(8.);
        }
        let saving = matches!(self.pending.as_ref().map(|p| p.job), Some(Job::Save(_)));
        if self.outside.is_none() && e.doc.editable && (e.dirty() || saving) {
            if e.dirty() && !self.busy() && self.attached {
                let width = (Style::Message.wide("Save") * b.scale).ceil() as i32 + p(24.);
                let save = rect(end - width, middle(p(24.)), width, p(24.));
                c.button(Save, save, "Save", Style::Message, ch.secondary);
                end = save.x - p(8.);
            }
            let said = if saving { "Saving…" } else { "Edited" };
            let width = (Style::Message.wide(said) * b.scale).ceil() as i32 + p(2.);
            c.p.text(rect(end - width, head.y, width, head.height), said, Style::Message, Align::End, ch.tertiary);
            end -= width + p(8.);
        }
        // Where the file is, and after it what is to be known of it.
        let status = match (self.attached, self.issue) {
            (false, _) => Some(("Terminal changed. Copy your draft.".to_owned(), true)),
            (_, Some(issue)) => Some((issue.message().to_owned(), true)),
            _ if self.notice().is_some() => self.notice().map(|n| (n.to_owned(), false)),
            _ if self.watch.missed > 0 => Some(("Can’t look at the file on disk now. Trying again.".to_owned(), false)),
            _ if !e.doc.editable => Some(("Read only".to_owned(), false)),
            _ if let Some(sorted) = self.table.as_ref().and_then(|t| t.sort_words()) => Some((sorted, false)),
            _ => None,
        };
        self.where_line(c, b, &e.doc.path, end, status);
        let mut fields = (None, None);
        if self.outside.is_some() {
            self.conflict(c, b);
        } else if let Some(going) = &self.going {
            let bar = b.bar;
            let gap = p(if b.narrow { 5. } else { 8. });
            let row = |x, w| rect(x, bar.y + (bar.height - p(26.)) / 2, w, p(26.));
            let close = row(right(bar) - gap - p(28.), p(28.));
            c.icon(Done, close, Icon::Close, 16.);
            let hint = format!("1 to {}", e.lines.len());
            let room = (Style::Note.wide(&hint) * b.scale).ceil() as i32 + p(16.);
            let field = row(bar.x + gap + p(6.), (close.x - room - bar.x - gap - p(9.)).min(p(320.)));
            c.p.text(rect(right(field) + p(8.), bar.y, room, bar.height), &hint, Style::Note, Align::Start, ch.secondary);
            fields = c.field(Going, field, going, true, "Go to line");
        } else if let Some(find) = &e.find {
            let bar = b.bar;
            let gap = p(if b.narrow { 5. } else { 8. });
            let row = |x, w| rect(x, bar.y + (p(43.) - p(26.)) / 2, w, p(26.));
            let close = row(right(bar) - gap - p(28.), p(28.));
            c.icon(Done, close, Icon::Close, 16.);
            let next = row(close.x - p(30.), p(28.));
            c.icon(Next, next, Icon::Down, 13.);
            let prev = row(next.x - p(31.), p(28.));
            c.icon(Prev, prev, Icon::Up, 13.);
            let count = if b.narrow { p(44.) } else { p(88.) };
            let field = row(bar.x + gap + p(6.), prev.x - count - bar.x - gap - p(9.));
            let status = format!("{}/{}{}", find.index.map_or(0, |i| i + 1), find.hits.len(), if find.hits.len() == 10000 { "+" } else { "" });
            c.p.text(rect(right(field), bar.y, count, p(43.)), &status, Style::Note, Align::Center, ch.secondary);
            fields = c.field(Find, field, &find.query, find.focus && !find.on_replace, "Find");
            if let Some(with) = &find.replace {
                // What a match is replaced with, under it: one, or all.
                let down = |r: Rect| Rect { y: r.y + p(34.), ..r };
                let width = (Style::Message.wide("Replace All") * b.scale).ceil() as i32 + p(20.);
                let all = down(row(right(bar) - gap - width, width));
                c.button(ReplaceAll, all, "Replace All", Style::Message, ch.label);
                let one_width = (Style::Message.wide("Replace") * b.scale).ceil() as i32 + p(20.);
                let one = rect(all.x - p(6.) - one_width, all.y, one_width, all.height);
                c.button(ReplaceOne, one, "Replace", Style::Message, ch.label);
                let second = rect(field.x, down(field).y, (one.x - p(8.) - field.x).min(field.width), field.height);
                let made = c.field(Replacing, second, with, find.focus && find.on_replace, "Replace with");
                if find.focus && find.on_replace {
                    fields = made;
                }
            }
        }
        fields
    }

    /// Where the file is, up to `end`, and after it what is to be known of
    /// it, in red where it went wrong.
    pub(super) fn where_line(&self, c: &mut Canvas, b: Bounds, path: &str, end: i32, status: Option<(String, bool)>) {
        let p = |x| px(b.scale, x);
        let ch = &c.theme.chrome;
        let head = b.head;
        let x = head.x + p(16.);
        let room = end - x - p(8.);
        let room = if status.is_some() { room - room / 3 } else { room };
        let crumb = self.crumb(path, room, b.scale);
        let mut at = x;
        let wide = |text: &str| (Style::Message.wide(text) * b.scale).ceil() as i32;
        for (i, part) in crumb.iter().enumerate() {
            if i > 0 {
                c.p.text(rect(at + p(7.), head.y, wide("/"), head.height), "/", Style::Message, Align::Start, ch.tertiary);
                at += p(14.) + wide("/");
            }
            let last = i + 1 == crumb.len();
            let width = wide(part).min(x + room - at).max(0);
            c.p.text(rect(at, head.y, width, head.height), part, Style::Message, Align::Start, if last { ch.label } else { ch.tertiary });
            at += width;
        }
        if let Some((status, red)) = status {
            let x = at + p(14.);
            c.p.text(rect(x, head.y, end - x - p(4.), head.height), &status, Style::Message, Align::Start, if red { c.theme.status_label("error") } else { ch.secondary });
        }
    }

    /// The parts of where a file is, as wide as `room` lets them be: the
    /// computer if it is another one, the project, its folders and its
    /// name. The folders give way first, then the project, then the
    /// computer.
    pub(super) fn crumb(&self, path: &str, room: i32, scale: f64) -> Vec<String> {
        let root = self.catalog.as_ref().map_or(&self.folder, |c| &c.root).trim_end_matches('/');
        let project = self.project.clone().unwrap_or_else(|| root.rsplit('/').next().filter(|name| !name.is_empty()).unwrap_or("/").to_owned());
        let mut parts: Vec<String> = self.connection.remote().then(|| visible(self.connection.name())).into_iter().collect();
        parts.push(visible(&project));
        let (folders, name) = path.rsplit_once('/').unwrap_or(("", path));
        let mut first = parts.len();
        parts.extend(folders.split('/').filter(|folder| !folder.is_empty()).map(visible));
        parts.push(visible(name));
        let wide = |parts: &[String]| parts.iter().map(|part| Style::Message.wide(part) * scale).sum::<f64>() as i32 + (parts.len() as i32 - 1) * px(scale, 21.);
        while wide(&parts) > room && parts.len() > 1 {
            let folders = parts.len() - 1 - first;
            if folders > 1 || folders == 1 && parts[first] != "…" {
                parts.splice(first..parts.len() - 1, ["…".to_owned()]);
            } else {
                parts.remove(first - usize::from(folders == 0));
                first -= usize::from(folders == 0);
            }
        }
        parts
    }

    /// The amber line of a file that changed on disk while it was edited.
    fn conflict(&self, c: &mut Canvas, b: Bounds) {
        use Action::*;
        let p = |x| px(b.scale, x);
        let ch = &c.theme.chrome;
        let bar = b.bar;
        c.p.fill(bar, 0., tint(ch.status[2], 0x1a));
        let wide = |text: &str| (Style::Tab.wide(text) * b.scale).ceil() as i32 + p(24.);
        let first = if self.on_disk { (Draft, "Show Mine") } else { (Disk, "Compare") };
        let full = [first, (Keep, "Keep Mine"), (UseDisk, "Use the New One")];
        let short = [first, (Keep, "Mine"), (UseDisk, "New")];
        // The buttons in full where that leaves room to say why they are
        // there, else in a word each, with fewer words before them.
        let fits = |buttons: &[(Action, &str)]| buttons.iter().map(|(_, title)| wide(title) + p(6.)).sum::<i32>() + p(196.) <= bar.width;
        let roomy = fits(&full);
        let buttons = if roomy { full } else { short };
        let mut end = right(bar) - p(10.);
        for (action, title) in buttons.iter().rev() {
            let r = rect(end - wide(title), bar.y + (bar.height - p(26.)) / 2, wide(title), p(26.));
            c.button(*action, r, title, Style::Tab, ch.label);
            end = r.x - p(6.);
        }
        let says = match (self.on_disk, roomy) {
            (true, true) => "This is the file on disk now, read only.",
            (true, false) => "On disk, read only.",
            (false, true) => "This file changed on disk while you were editing it.",
            (false, false) => "Changed on disk.",
        };
        let x = bar.x + p(16.);
        c.p.text(rect(x, bar.y, end - x - p(6.), bar.height), says, Style::Tab, Align::Start, ch.label);
    }

    /// The button that gives the lines chosen to an agent: at the end of
    /// what is chosen, under it or else over it, never on it.
    fn ask(&self, c: &mut Canvas, b: Bounds) {
        // What Find chose is Find's.
        let chosen = |e: &&super::Editor| e.field.selection().is_some_and(|(a, z)| a < z) && e.find.is_none();
        let Some(e) = self.current().filter(chosen).filter(|_| self.dialog == Dialog::None) else { return };
        let p = |x| px(b.scale, x);
        let ch = &c.theme.chrome;
        let words = &self.asks;
        let width = p(12. + 13. + 8.) + (Style::Tab.wide(words) * b.scale).ceil() as i32 + p(8.) + (Style::Message.wide(ASK_KEY) * b.scale).ceil() as i32 + p(12.);
        let width = width.min(b.body.width - p(28.));
        let height = p(32.);
        let x = right(b.panel) - p(14.) - width;
        let (first, last) = e.line_span();
        let span = if self.previewing() {
            None
        } else {
            let start = e.rows.partition_point(|row| row.line < first);
            let end = e.rows.partition_point(|row| row.line <= last).max(start + 1);
            Some((b.row(e.shown(start), e.top).y, bottom(b.row(e.shown(end - 1), e.top))))
        };
        let y = match span {
            Some((_, below)) if below + p(6.) + height <= bottom(b.body) - p(6.) => below + p(6.),
            Some((over, _)) if over - p(6.) - height >= b.body.y + p(4.) => over - p(6.) - height,
            // The lines chosen fill the view: at its foot.
            _ => bottom(b.body) - height - p(14.),
        };
        let r = rect(x, y, width, height);
        card::small(r, 10., b.scale, c.theme, c.p.marks);
        if self.hover == Some(Action::Ask) {
            c.p.fill(r, 10., tint(ch.label, 0x0c));
        }
        c.p.sized(rect(r.x + p(12.), r.y, p(13.), r.height), Icon::Agent, 13., ch.label);
        let key = (Style::Message.wide(ASK_KEY) * b.scale).ceil() as i32;
        let text = rect(r.x + p(33.), r.y, r.width - p(33.) - key - p(20.), r.height);
        c.p.text(text, words, Style::Tab, Align::Start, ch.label);
        c.p.text(rect(right(r) - p(12.) - key, r.y, key, r.height), ASK_KEY, Style::Message, Align::End, ch.tertiary);
        c.hit(Action::Ask, r);
        // Beside it, a note on the lines for the agent, sent later with
        // the others.
        let width = (Style::Tab.wide("Add Note") * b.scale).ceil() as i32 + p(26.);
        let note = rect(r.x - p(6.) - width, r.y, width, r.height);
        if note.x >= b.body.x + p(8.) {
            card::small(note, 10., b.scale, c.theme, c.p.marks);
            if self.hover == Some(Action::AddNote) {
                c.p.fill(note, 10., tint(ch.label, 0x0c));
            }
            c.p.text(note, "Add Note", Style::Tab, Align::Center, ch.label);
            c.hit(Action::AddNote, note);
        }
    }

    pub(super) fn scene(&self, b: Bounds, t: &Theme, paint: bool) -> Scene {
        let mut marks = Vec::new();
        let mut hits = Vec::new();
        let opening = self.visible_opening();
        if self.opening.is_some() && opening.is_none() && self.editor.is_none() {
            return Scene { marks, cursor: None, field: None, hits };
        }
        if opening.is_none() {
            marks.push(card::filled(b.panel, 0., b.scale, tint(t.background, 255)));
        }
        let mut c = Canvas {
            p: Paint { marks: &mut marks, scale: b.scale },
            theme: t,
            hits: &mut hits,
            hover: self.hover,
            ink: if t.is_dark() { [160, 186, 255] } else { [41, 79, 168] },
        };
        if let Some(o) = opening {
            let cursor = self.progress(&mut c, b, o);
            return Scene { marks, cursor, field: None, hits };
        }
        if let Some(seen) = self.seen.as_deref().filter(|_| self.editor.is_none()) {
            let (field, cursor) = self.seen_chrome(&mut c, b, seen);
            // Its body has what can be pressed too: laid out to be found,
            // but for a large file's, which takes its own presses.
            if paint || seen.big.is_none() {
                self.seen_body(&mut c, b, seen);
            }
            return Scene { marks, cursor, field, hits };
        }
        let (field, mut cursor) = self.editor_chrome(&mut c, b);
        if let Some(editor) = self.current() {
            c.hit(Action::Code, b.body);
            if let (Some(preview), Some(aside)) = (self.preview.as_ref().filter(|p| p.both), b.aside) {
                c.hit(Action::Rendered, aside);
                if paint {
                    c.p.fill(rect(aside.x - c.px(1.).max(1), aside.y, c.px(1.).max(1), aside.height), 0., tint(c.theme.chrome.label, 0x16));
                    preview.draw(&mut c, b.reading(), None);
                }
            }
            if let Some(table) = &self.table {
                if paint {
                    table.draw(&mut c, b);
                }
            } else if let Some(preview) = self.preview.as_ref().filter(|p| !p.both) {
                if paint {
                    preview.draw(&mut c, b, editor.field.selection().map(|_| editor.line_span()));
                }
            } else if paint {
                let focused = !self.terminal_focus && !self.tree_focus && editor.find.as_ref().is_none_or(|f| !f.focus) && self.dialog == Dialog::None;
                let caret = editor.draw(&mut c, b, focused && self.writing.is_none());
                if focused && self.writing.is_none() {
                    cursor = caret
                }
                self.draw_margin(&mut c, b);
            }
            // Their buttons are pressed and told whether or not it paints.
            self.draw_notes(&mut c, b);
            if self.writing.is_some() {
                let keys = !self.terminal_focus && !self.tree_focus && self.dialog == Dialog::None;
                if let Some(caret) = self.draw_writing(&mut c, b, keys) {
                    cursor = Some(caret);
                }
            } else {
                self.ask(&mut c, b);
            }
            if !self.previewing() {
                self.draw_margin_card(&mut c, b);
            }
        }
        if self.outline.is_some() {
            c.hits.clear();
            cursor = self.draw_outline(b.scale, t, c.p.marks);
        }
        if let Some((question, _)) = &self.question {
            cursor = None;
            c.hits.clear();
            question.draw(self.window, b.scale, t, c.p.marks);
        }
        Scene { marks, cursor, field, hits }
    }
    pub fn describe(&self, area: Rect, s: f64, t: &Theme) -> String {
        let b = Bounds::new(self, area, s);
        let scene = self.scene(b, t, false);
        let mode = if self.opening.is_some() {
            "opening"
        } else if self.on_disk {
            "disk"
        } else {
            "editor"
        };
        let mut out = format!("files {} {} {mode} {:?}\n", self.id, b.panel, self.dialog);
        if let Some((question, _)) = &self.question {
            let root = self.catalog.as_ref().map_or(&self.folder, |c| &c.root);
            let _ = writeln!(out, "file-destination {} {} {}", visible(self.connection.name()), visible(root), visible(self.path().unwrap_or("")));
            out.push_str(&question.places(self.window, s));
        }
        if self.busy() {
            out.push_str("files-busy\n")
        }
        if let Some(issue) = self.issue {
            let _ = writeln!(out, "files-error {issue:?}");
        }
        if let Some(notice) = self.notice() {
            let _ = writeln!(out, "files-notice {notice}");
        }
        if let Some(o) = &self.opening {
            let _ = writeln!(out, "file-opening {} {} {}", visible(&o.path), b.body, o.draft.field.value.len());
        } else if let Some(seen) = self.seen.as_deref().filter(|_| self.editor.is_none()) {
            seen.describe(b, &mut out);
        } else if let Some(e) = self.current() {
            let (a, z) = e.line_span();
            let _ = writeln!(out, "files-lines {} {} {} {}", a + 1, z + 1, e.lines.len(), e.dirty());
            let _ = writeln!(out, "files-wrap {} {} {} {}", if e.wrap { "on" } else { "off" }, e.left, e.widest, e.rows.len());
            self.describe_margin(&mut out);
            self.describe_outline(s, &mut out);
            if self.markdown() {
                let shown = match &self.preview {
                    None => "source",
                    Some(p) if p.both => "both",
                    Some(_) => "preview",
                };
                let _ = writeln!(out, "files-markdown {shown}");
            }
            if let (Some(preview), Some(aside)) = (self.preview.as_ref().filter(|p| p.both), b.aside) {
                let _ = writeln!(out, "files-aside {aside}");
                preview.describe(b.reading(), &mut out, None);
            }
            if let Some(table) = &self.table {
                table.describe(b, &mut out);
            } else if let Some(preview) = self.preview.as_ref().filter(|p| !p.both) {
                preview.describe(b, &mut out, self.current().and_then(|e| e.field.selection().map(|_| e.line_span())));
            } else {
                let first = e.at_shown(e.top.max(0.) as usize).0;
                for (i, row) in e.rows.iter().enumerate().skip(first).take_while(|(i, _)| (e.shown(*i) as f64) <= e.top + b.page().ceil() + 1.) {
                    let r = b.clipped(b.row(e.shown(i), e.top));
                    if r.height > 0 {
                        let _ = writeln!(out, "file-line {} {r}", row.line + 1);
                    }
                }
                self.describe_notes(b, &mut out);
            }
            // Written over rendered Markdown or a table as over the source.
            self.describe_writing(b, &mut out);
        }
        for (a, r) in scene.hits {
            let key = format!("{a:?}").to_ascii_lowercase();
            let words = if a == Action::Ask { format!(" {}", self.asks) } else { String::new() };
            let _ = writeln!(out, "file {key} {r}{words}");
        }
        out
    }
}

impl super::Opening {
    /// Where the arc of its card is in its turn.
    pub(super) fn step(&self) -> u8 {
        let steps = self.since.elapsed().as_micros() / icons::STEP.as_micros();
        (steps % u128::from(icons::TURN)) as u8
    }
}

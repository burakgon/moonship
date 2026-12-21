//! The list of the page's files at its left: a filter, each file with its
//! letter, name, folder and lines. A press goes to the file; the file at the
//! page's top is lit as the page scrolls.
use super::{
    Action, Changes, fold,
    page::Load,
    scene::{Canvas, Geometry, LIST, bottom, cut, end, letter},
    visible,
};
use crate::app::{
    card::tint,
    glyphs::Style,
    icons::Icon,
    look::{self, State},
    renderer::{Align, Mark},
    sidebar::Rect,
};

const ROW: f64 = 26.;
const TOP: f64 = 74.;

impl Changes {
    /// The files the filter lets through, in the page's order.
    pub(super) fn listed_files(&self) -> Vec<usize> {
        let term = fold(&self.filter.value);
        (0..self.sections.len()).filter(|&at| term.is_empty() || fold(&self.sections[at].file.path).contains(&term)).collect()
    }

    /// Where the list's rows begin, and how many are in sight.
    pub(super) fn list_rows(&self, g: &Geometry, list: Rect) -> (Rect, usize) {
        let px = |n: f64| g.px(n);
        let rows = Rect { x: list.x + px(6.), y: list.y + px(TOP), width: list.width - px(12.), height: (list.height - px(TOP) - px(56.)).max(0) };
        (rows, (f64::from(rows.height) / f64::from(px(ROW).max(1))).floor().max(0.) as usize)
    }

    pub(super) fn draw_list(&self, c: &mut Canvas<'_>, g: &Geometry, list: Rect, keys: bool) -> Option<Rect> {
        let chrome = c.theme.chrome;
        c.p.fill(list, 0., tint(c.theme.plane(0), 0xff));
        c.p.fill(Rect { x: end(list) - c.px(1.).max(1), width: c.px(1.).max(1), ..list }, 0., c.theme.edge());
        // Its head: how many files; a pull request's lines added and taken
        // away, and how many of its files are viewed. The menu hides it.
        let head = Rect { x: list.x + c.px(12.), y: list.y + c.px(8.), width: list.width - c.px(24.), height: c.px(24.) };
        let count = self.sections.len().to_string();
        let title = c.wide(Style::Strong, "Files");
        c.p.text(Rect { width: title, ..head }, "Files", Style::Strong, Align::Start, chrome.label);
        let mut parts = vec![(count, chrome.tertiary)];
        if let Some((plus, minus)) = self.given.as_ref().and_then(|_| self.totals()) {
            if plus > 0 {
                parts.push((format!("+{plus}"), chrome.status[3]));
            }
            if minus > 0 {
                parts.push((format!("−{minus}"), chrome.status[4]));
            }
        }
        let mut x = head.x + title + c.px(6.);
        for (text, ink) in &parts {
            let width = c.wide(Style::Message, text);
            c.p.text(Rect { x, width, ..head }, text, Style::Message, Align::Start, *ink);
            x += width + c.px(6.);
        }
        let mut told = parts.iter().map(|(text, _)| text.as_str()).collect::<Vec<_>>().join(" ");
        if let Some(viewed) = self.given.as_ref().and_then(|given| given.viewed.as_ref()) {
            let seen = self.sections.iter().filter(|section| viewed.files.contains(&section.file.path) && !viewed.changed_since.contains(&section.file.path)).count();
            let words = format!("{seen} of {} viewed", self.sections.len());
            let width = c.wide(Style::Message, &words);
            if end(head) - width > x + c.px(8.) {
                c.p.text(Rect { x: end(head) - width, width, ..head }, &words, Style::Message, Align::Start, chrome.tertiary);
                told = format!("{told} · {words}");
            }
        }
        c.say(format_args!("change list-head"), head, &told);
        // The filter.
        let field = Rect { x: list.x + c.px(8.), y: list.y + c.px(38.), width: list.width - c.px(16.), height: c.px(26.) };
        let typing = keys && self.filtering;
        let typed = !self.filter.value.is_empty() || !self.filter.composing.is_empty();
        let text = look::search(&mut c.p, field, "Filter files", typed, "", State { focus: typing, ..State::REST }, c.theme);
        let caret = if typed || typing { self.filter.paint_in(Style::Quiet, &mut c.p, c.theme, text, typing, "") } else { None };
        c.say(format_args!("change filter"), field, &visible(&self.filter.value));
        c.hit(Action::Filter, field);
        // The rows.
        let (rows, room) = self.list_rows(g, list);
        let shown = self.listed_files();
        let front = self.front();
        let first = (self.list_top.max(0.) as usize).min(shown.len().saturating_sub(room.max(1)));
        c.p.marks.push(Mark::Clip(Some(rows)));
        c.clip = Some(rows);
        for (n, &at) in shown.iter().enumerate().skip(first).take(room + 1) {
            let Some(section) = self.sections.get(at) else { continue };
            let row = Rect { y: rows.y + (n - first) as i32 * c.px(ROW), height: c.px(ROW), ..rows };
            if front == Some(at) {
                c.p.fill(row, 6., tint(chrome.label, 0x16));
            } else if c.hover_is(Action::Row(at)) {
                c.p.fill(row, 6., c.theme.over());
            }
            let (mark, ink) = letter(section.file.status, c.theme);
            c.p.text(Rect { x: row.x + c.px(6.), width: c.px(12.), ..row }, &mark.to_string(), Style::Letter, Align::Center, ink);
            // Its lines, at the right.
            let mut right = end(row) - c.px(6.);
            let mut counts = Vec::new();
            match &section.load {
                Load::Here(diff) => {
                    if diff.plus > 0 {
                        counts.push((format!("+{}", diff.plus), chrome.status[3]));
                    }
                    if diff.minus > 0 {
                        counts.push((format!("−{}", diff.minus), chrome.status[4]));
                    }
                }
                Load::Pictures(_) => counts.push(("picture".to_owned(), chrome.tertiary)),
                _ => {}
            }
            for (text, ink) in counts.iter().rev() {
                let width = c.wide(Style::Count, text);
                right -= width;
                c.p.text(Rect { x: right, width, ..row }, text, Style::Count, Align::Start, *ink);
                right -= c.px(5.);
            }
            let viewed = self.given.as_ref().and_then(|given| given.viewed.as_ref()).is_some_and(|viewed| viewed.files.contains(&section.file.path));
            if viewed {
                right -= c.px(14.);
                c.p.sized(Rect { x: right, width: c.px(12.), ..row }, Icon::Check, 10., chrome.tertiary);
                right -= c.px(4.);
            }
            let path = visible(&section.file.path);
            let (folder, name) = path.rsplit_once('/').map_or(("", path.as_str()), |(folder, name)| (folder, name));
            let x = row.x + c.px(24.);
            let room = (right - x - c.px(6.)).max(0);
            let name = cut(Style::Message, name, f64::from(room) / c.p.scale);
            let width = c.wide(Style::Message, &name);
            c.p.text(Rect { x, width, ..row }, &name, Style::Message, Align::Start, chrome.label);
            if !folder.is_empty() && room - width > c.px(30.) {
                let folder = cut(Style::Message, folder, f64::from(room - width - c.px(6.)) / c.p.scale);
                c.p.text(Rect { x: x + width + c.px(5.), width: room - width - c.px(5.), ..row }, &folder, Style::Message, Align::Start, chrome.tertiary);
            }
            let told = counts.iter().map(|(text, _)| text.as_str()).collect::<Vec<_>>().join(" ");
            c.say(format_args!("change file {at}"), row, &format!("{mark} {path} {told}{}", if front == Some(at) { " | in front" } else { "" }));
            c.hit(Action::Row(at), row);
        }
        c.p.marks.push(Mark::Clip(None));
        c.clip = None;
        if shown.is_empty() && !self.filter.value.is_empty() {
            let words = "No file has that in its name";
            c.p.text(Rect { height: c.px(ROW), ..rows }, words, Style::Message, Align::Center, chrome.tertiary);
            c.say(format_args!("change files-none"), rows, words);
        }
        // What a press does, and where find found something.
        let foot = Rect { x: list.x + c.px(12.), y: bottom(rows) + c.px(8.), width: list.width - c.px(24.), height: c.px(18.) };
        c.p.text(foot, "A press goes to the file.", Style::Message, Align::Start, chrome.tertiary);
        if let Some(words) = self.find.files_words() {
            let words = cut(Style::Message, &words, f64::from(foot.width) / c.p.scale);
            c.p.text(Rect { y: foot.y + c.px(18.), ..foot }, &words, Style::Message, Align::Start, chrome.tertiary);
        }
        let _ = LIST;
        if typing { caret } else { None }
    }
}


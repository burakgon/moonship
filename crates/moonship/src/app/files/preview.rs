//! A Markdown preview belongs to its editor, including unsaved text.
//! Coordinates map back to source lines so double-click can resume editing.
use super::{
    Action, Dialog, Files,
    layout::{Bounds, Canvas, rect},
};
use crate::app::{
    card::tint,
    reading::{self, Line},
    renderer::Mark,
    sidebar::Rect,
};
use std::fmt::Write;

#[derive(Default)]
pub(super) struct Preview {
    lines: Vec<(i32, Line)>,
    width: i32,
    scale: f64,
    height: i32,
    top: f64,
    anchor: usize,
    pub selection_anchor: Option<usize>,
}

fn content(b: Bounds) -> Rect {
    let pad = (if b.narrow { 14. } else { 30. } * b.scale) as i32;
    let width = (b.body.width - 2 * pad).clamp(1, (780. * b.scale) as i32);
    rect(b.body.x + (b.body.width - width) / 2, b.body.y, width, b.body.height)
}
impl Preview {
    pub fn at(line: usize) -> Self {
        Self {
            anchor: line,
            ..Default::default()
        }
    }
    pub fn fit(&mut self, body: &str, b: Bounds) {
        let r = content(b);
        if self.width != r.width || self.scale != b.scale {
            let source = self.start().unwrap_or(self.anchor);
            self.width = r.width;
            self.scale = b.scale;
            let mut y = (16. * b.scale).round() as i32;
            self.lines = reading::layout(body, self.width as f64 / b.scale, true)
                .into_iter()
                .map(|l| {
                    let top = y;
                    y += (l.kind.height() * b.scale).round() as i32;
                    (top, l)
                })
                .collect();
            self.height = y + (22. * b.scale) as i32;
            let before = self.lines.partition_point(|(_, l)| l.source < source);
            self.top = self
                .lines
                .get(before)
                .map_or(0., |(y, _)| (y - (16. * b.scale) as i32) as f64);
        }
        self.scroll(0., b);
    }
    pub fn scroll(&mut self, by: f64, b: Bounds) {
        self.top = (self.top + by).clamp(0., (self.height - b.body.height).max(0) as f64);
    }
    pub fn at_y(&self, y: f64, b: Bounds) -> Option<usize> {
        let top = (y - b.body.y as f64 + self.top) as i32;
        let i = self.lines.partition_point(|(at, _)| *at <= top).saturating_sub(1);
        self.lines.get(i).map(|(_, l)| l.source)
    }
    pub fn start(&self) -> Option<usize> {
        let top = (self.top + 16. * self.scale) as i32;
        let i = self.lines.partition_point(|(y, _)| *y <= top).saturating_sub(1);
        self.lines.get(i).map(|(_, l)| l.source)
    }
    fn visible(&self, b: Bounds) -> impl Iterator<Item = (Rect, &Line)> {
        let area = content(b);
        let first = self
            .lines
            .partition_point(|(y, _)| *y < self.top as i32)
            .saturating_sub(1);
        self.lines[first..]
            .iter()
            .take_while(move |(y, _)| *y < self.top as i32 + area.height)
            .map(move |(at, l)| {
                let y = area.y + at - self.top as i32;
                let h = (l.kind.height() * b.scale).round() as i32;
                (rect(area.x, y, area.width, h), l)
            })
    }
    pub fn draw(&self, c: &mut Canvas, b: Bounds, selection: Option<(usize, usize)>) {
        c.p.marks.push(Mark::Clip(Some(b.body)));
        for (r, line) in self.visible(b) {
            if selection.is_some_and(|(a, b)| (a + 1..=b + 1).contains(&line.source)) {
                c.p.fill(r, 0., tint(c.theme.accent(), 44));
                c.p.fill(
                    Rect {
                        width: c.p.px(2.).max(1),
                        x: r.x - c.p.px(7.),
                        ..r
                    },
                    0.,
                    tint(c.theme.accent(), 194),
                );
            }
            line.paint(&mut c.p, r, c.theme);
        }
        if self.height > b.body.height {
            let h = b.body.height.max(1) as f64;
            let ratio = h / f64::from(self.height.max(1));
            let length = (h * ratio).max(22. * b.scale).min(h);
            let top = self.top * (h - length) / (self.height as f64 - h).max(1.);
            let w = c.p.px(4.);
            c.p.fill(
                rect(b.body.x + b.body.width - w * 2, b.body.y + top as i32, w, length as i32),
                2.,
                tint(c.theme.chrome.label, 62),
            );
        }
        c.p.marks.push(Mark::Clip(None));
    }
    pub fn describe(&self, b: Bounds, out: &mut String, selection: Option<(usize, usize)>) {
        for (r, line) in self.visible(b) {
            let _ = writeln!(out, "markdown-line {} {r} {:?}", line.source, line.kind);
            if selection.is_some_and(|(a, b)| (a + 1..=b + 1).contains(&line.source)) {
                let _ = writeln!(out, "markdown-selected {} {r}", line.source);
            }
        }
    }
}

impl Files {
    pub(super) fn markdown(&self) -> bool {
        self.outside.is_none()
            && !self.picking
            && self.path().is_some_and(|s| {
                s.rsplit_once('.').is_some_and(|(_, ext)| {
                    matches!(ext.to_ascii_lowercase().as_str(), "md" | "markdown" | "mdx" | "mdown")
                })
            })
    }
    pub(super) fn show_preview(&mut self) {
        if self.markdown()
            && let Some(e) = &mut self.editor
        {
            e.find = None;
            e.field.clear_composing();
            self.preview = Some(Preview::at(e.line(e.field.cursor) + 1));
        }
    }
    pub(super) fn show_source(&mut self, at: Option<usize>) {
        if let Some(preview) = self.preview.take()
            && let Some(e) = &mut self.editor
        {
            if let Some(line) = at {
                e.goto(line);
            } else if let Some(line) = preview.start() {
                e.top = e.rows.partition_point(|r| r.line + 1 < line) as f64;
                e.reveal = false;
            }
        }
    }
    pub(super) fn previewing(&self) -> bool {
        self.preview.is_some() && !self.picking && self.outside.is_none() && self.dialog == Dialog::None
    }
    pub(super) fn preview_action(&self) -> Action {
        if self.preview.is_some() {
            Action::Source
        } else {
            Action::Preview
        }
    }
}

//! Project only the viewport into the existing native renderer. Selection,
//! mouse and composition use the same font metrics and display escapes.
use super::{
    editor::Editor,
    layout::{Bounds, Canvas, rect, right},
    syntax,
};
use crate::app::{
    card::tint,
    glyphs::Style,
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::{measure, visible},
};
use std::ops::Range;
fn offset(line: &str, byte: usize, b: Bounds) -> i32 {
    measure(&visible(&line[..byte.min(line.len())]), b.scale)
}
fn nearest(line: &str, x: f64, b: Bounds) -> usize {
    if x <= 0. {
        return 0;
    }
    let mut ends = vec![0];
    let mut pos = 0;
    for c in vt::graphemes(line) {
        pos += c.len();
        ends.push(pos)
    }
    let i = ends.partition_point(|&p| (offset(line, p, b) as f64) < x);
    if i >= ends.len() {
        return line.len();
    }
    let before = ends[i.saturating_sub(1)];
    let after = ends[i];
    if x * 2. < (offset(line, before, b) + offset(line, after, b)) as f64 {
        before
    } else {
        after
    }
}
fn colored(c: &mut Canvas, b: Bounds, r: Rect, x0: i32, line: &str, lang: syntax::Language) {
    let end = right(b.body);
    let mut x = x0;
    for (span, tone) in syntax::lex(lang, line) {
        if x >= end {
            break;
        }
        let text = visible(&line[span.clone()]);
        if !text.trim().is_empty() {
            c.p.text(
                rect(x, r.y, end - x + c.px(100.), r.height),
                &text,
                Style::Diff,
                Align::Start,
                tone.ink(c.theme),
            )
        }
        x = x0 + offset(line, span.end, b);
    }
}
impl Editor {
    pub fn locate(&mut self, b: Bounds, x: f64, y: f64, drag: bool, shift: bool, clicks: usize) {
        if self.rows.is_empty() {
            return;
        }
        if let Some(f) = &mut self.find {
            f.focus = false
        }
        self.field.clear_composing();
        let first = b.body.y as f64;
        let height = b.step as f64;
        if drag {
            if y < first {
                self.scroll(-1., b.page())
            }
            if y >= first + b.body.height as f64 {
                self.scroll(1., b.page())
            }
        }
        let row = ((y - first) / height + self.top)
            .floor()
            .clamp(0., (self.rows.len() - 1) as f64) as usize;
        let item = self.rows[row];
        if !drag {
            self.field.dragging = true;
            self.gutter_drag = (x < b.code.x as f64 || clicks >= 3).then_some(if shift {
                self.line(self.field.anchor)
            } else {
                item.line
            });
        }
        if let Some(start) = self.gutter_drag {
            self.select_lines(start, item.line);
        } else {
            let col = nearest(&self.field.value[item.range()], x - b.code.x as f64, b);
            self.move_to(item.start + col, shift || drag);
            if !drag && clicks == 2 {
                self.field.select_word_at(self.field.cursor)
            }
        }
        self.reveal = false;
    }
    pub fn draw(&self, c: &mut Canvas, b: Bounds, focused: bool) -> Option<Rect> {
        let ch = &c.theme.chrome;
        let sel = self.field.selection();
        let mut caret = None;
        let lang = syntax::language(&self.doc.path);
        let top = self.top;
        let cursor = self.row(self.field.cursor);
        c.p.marks.push(Mark::Clip(Some(b.body)));
        let first = top as usize;
        for (i, row) in self
            .rows
            .iter()
            .enumerate()
            .skip(first)
            .take(b.page().ceil() as usize + 1)
        {
            let row = *row;
            let r = b.row(i, top);
            let current = i == cursor;
            let line = &self.field.value[row.range()];
            let margin = rect(
                r.x,
                r.y,
                b.code.x - r.x - c.px(if b.narrow { 5. } else { 12. }),
                r.height,
            );
            if sel.is_none() && current {
                c.p.fill(r, 0., tint(c.ink, 19))
            }
            if row.start == self.lines[row.line] {
                c.p.text(
                    margin,
                    &(row.line + 1).to_string(),
                    Style::Diff,
                    Align::End,
                    if current { c.ink } else { ch.secondary },
                )
            }
            let highlight = |c: &mut Canvas, span: Range<usize>, color| {
                if span.start > row.end || span.end <= row.start {
                    return;
                }
                let start = (span.start.saturating_sub(row.start)).min(line.len());
                let end = (span.end - row.start).min(line.len());
                let x = b.code.x + offset(line, start, b);
                let w = (offset(line, end, b) + b.code.x - x
                    + if span.end > row.end { c.px(5.) } else { 0 })
                .max(c.px(2.));
                c.p.fill(rect(x, r.y, w, r.height), 2., color)
            };
            if let Some(f) = &self.find {
                let start = f.hits.partition_point(|h| h.end <= row.start);
                for h in f.hits.iter().skip(start).take_while(|h| h.start <= row.end) {
                    highlight(c, h.clone(), tint([230, 164, 35], 81))
                }
            }
            if let Some((a, z)) = sel {
                highlight(c, a..z, tint(c.ink, 74))
            }
            let at = self.field.cursor.saturating_sub(row.start).min(line.len());
            let composing = focused && current && !self.field.composing.is_empty();
            if composing {
                colored(c, b, r, b.code.x, &line[..at], lang);
                let x = b.code.x + offset(line, at, b);
                let marked = visible(&self.field.composing);
                let width = measure(&marked, b.scale);
                c.p.fill(
                    rect(x, r.y + r.height - c.px(2.), width, c.px(1.).max(1)),
                    0.,
                    tint(c.ink, 250),
                );
                c.p.text(
                    rect(x, r.y, width + c.px(5.), r.height),
                    &marked,
                    Style::Diff,
                    Align::Start,
                    c.ink,
                );
                colored(c, b, r, x + width, &line[at..], lang)
            } else {
                colored(c, b, r, b.code.x, line, lang)
            }
            if current && focused {
                let mut x = b.code.x + offset(line, at, b);
                if composing {
                    x += measure(
                        &visible(
                            &self
                                .field
                                .composing
                                .chars()
                                .take(self.field.composing_cursor)
                                .collect::<String>(),
                        ),
                        b.scale,
                    )
                }
                let at = rect(
                    x.min(right(b.body) - c.px(3.)),
                    r.y + c.px(2.),
                    c.px(1.5).max(1),
                    r.height - c.px(4.),
                );
                if sel.is_none() || composing {
                    c.p.fill(at, 0., tint(c.ink, 255))
                }
                caret = Some(at)
            }
        }
        c.p.marks.push(Mark::Clip(None));
        c.scroll(b, self.top, self.rows.len());
        caret
    }
}

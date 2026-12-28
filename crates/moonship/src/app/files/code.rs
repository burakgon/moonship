//! Project only the viewport into the existing native renderer. Selection,
//! mouse and composition use the same font metrics and display escapes.
use super::{
    conflicts::{self, Side},
    editor::{Editor, cells},
    layout::{Bounds, Canvas, px, rect, right},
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
    colored_from(c, b, r, x0, line, 0, lang)
}

/// How far before a row its line is read for the row's colours.
const CONTEXT: usize = 4096;

/// What of `line` is from its byte `from`, coloured as all of it is.
fn colored_from(c: &mut Canvas, b: Bounds, r: Rect, x0: i32, line: &str, from: usize, lang: syntax::Language) {
    syntax::draw_row(&mut c.p,c.theme,Rect{x:x0,width:right(b.body)-x0,..r},line,from,lang);
}
/// The width of a cell of the code's font.
fn advance(b: Bounds) -> f64 {
    measure("01234567890123456789", b.scale) as f64 / 20.
}
/// Of a long row moved `left` pixels, the bytes in sight across `width`,
/// a cell or two to spare at each side: what is drawn of it.
fn in_sight(line: &str, left: i32, width: i32, b: Bounds) -> (usize, usize) {
    let advance = advance(b).max(1.);
    let (first, last) = ((f64::from(left) / advance) as usize, ((f64::from(left + width)) / advance).ceil() as usize + 2);
    let (mut used, mut at, mut from) = (0, 0, None);
    for g in vt::graphemes(line) {
        if from.is_none() && used + cells(g) + 2 > first {
            from = Some(at);
        }
        if used > last {
            return (from.unwrap_or(at), at);
        }
        used += cells(g);
        at += g.len();
    }
    (from.unwrap_or(at), line.len())
}
impl Editor {
    /// Lines that are not wrapped: moved no further than the widest row
    /// needs, and so that the caret is in sight once it moved.
    pub fn fit_across(&mut self, b: Bounds) {
        if self.wrap {
            (self.left, self.across) = (0, false);
            return;
        }
        let room = (b.code.width - px(b.scale, 5.)).max(1);
        if std::mem::take(&mut self.across) && let Some(row) = self.rows.get(self.row(self.field.cursor)).copied() {
            let line = &self.field.value[row.range()];
            let x = offset(line, self.field.cursor.saturating_sub(row.start), b);
            let margin = px(b.scale, 40.).min(room / 4);
            if x < self.left + margin {
                self.left = x - margin;
            } else if x > self.left + room - margin {
                self.left = x - room + margin;
            }
        }
        let most = (self.widest as f64 * advance(b)).ceil() as i32 + px(b.scale, 24.) - room;
        self.left = self.left.clamp(0, most.max(0));
    }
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
            // Past a side, the lines move under the pointer; fit_across
            // keeps them within the widest.
            if !self.wrap && self.gutter_drag.is_none() {
                if x >= f64::from(right(b.code)) {
                    self.left += px(b.scale, 24.);
                } else if x < f64::from(b.code.x) {
                    self.left = (self.left - px(b.scale, 24.)).max(0);
                }
            }
        }
        let shown = ((y - first) / height + self.top)
            .floor()
            .clamp(0., (self.shown_rows() - 1) as f64) as usize;
        let index = self.at_shown(shown).0;
        let item = self.rows[index];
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
            let col = nearest(&self.field.value[item.range()], x - b.code.x as f64 + f64::from(self.left), b);
            // Past the end of a row its line goes on from: on that row.
            let pos = self.on_row(index, item.start + col);
            self.move_to(pos, shift || drag);
            if drag { self.field.drag_to(pos) } else { self.field.press_at(pos, shift, clicks) }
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
        let first = self.at_shown(top.max(0.) as usize).0;
        let last = top + b.page().ceil() + 1.;
        // Lines moved to the left go under the gutter, never over it.
        let x0 = b.code.x - self.left;
        let across = (self.left > 0).then(|| rect(b.code.x - c.px(2.), b.body.y, right(b.body) - b.code.x + c.px(2.), b.body.height));
        for (i, row) in self.rows.iter().enumerate().skip(first) {
            let shown = self.shown(i);
            if shown as f64 > last {
                break;
            }
            let row = *row;
            let r = b.row(shown, top);
            let current = i == cursor && !self.unlit;
            let line = &self.field.value[row.range()];
            let margin = rect(
                r.x,
                r.y,
                b.code.x - r.x - c.px(if b.narrow { 5. } else { 12. }),
                r.height,
            );
            // A file in conflict: our side's lines and theirs, each on its
            // colour, and Git's own in red.
            let (side, marker) = conflicts::at(&self.conflicts, row.line).unwrap_or((Side::Neither, false));
            match side {
                Side::Ours => c.p.fill(r, 0., tint(c.theme.accent(), 0x1a)),
                Side::Theirs => c.p.fill(r, 0., tint(ch.status[3], 0x17)),
                Side::Neither => {}
            }
            if sel.is_none() && current {
                c.p.fill(r, 0., tint(c.ink, 19))
            }
            if row.start == self.lines[row.line] {
                c.p.text(
                    margin,
                    &(row.line + 1).to_string(),
                    Style::Diff,
                    Align::End,
                    if current { c.ink } else { ch.tertiary },
                )
            }
            // Whole lines chosen are chosen across the card.
            let whole = sel.filter(|&(a, z)| a <= row.start && z >= row.end && z > row.start);
            if whole.is_some() {
                c.p.fill(r, 0., tint(c.theme.accent(), 0x42))
            }
            if across.is_some() {
                c.p.marks.push(Mark::Clip(across));
            }
            let highlight = |c: &mut Canvas, span: Range<usize>, color| {
                if span.start > row.end || span.end <= row.start {
                    return;
                }
                let start = (span.start.saturating_sub(row.start)).min(line.len());
                let end = (span.end - row.start).min(line.len());
                let x = x0 + offset(line, start, b);
                let w = (offset(line, end, b) + x0 - x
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
            if let Some((a, z)) = sel.filter(|_| whole.is_none()) {
                highlight(c, a..z, tint(c.theme.accent(), 0x42))
            }
            let at = self.field.cursor.saturating_sub(row.start).min(line.len());
            let composing = focused && current && !self.field.composing.is_empty();
            if composing {
                colored(c, b, r, x0, &line[..at], lang);
                let x = x0 + offset(line, at, b);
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
            } else if marker {
                let ink = c.theme.status_label("error");
                c.p.text(Rect { x: x0, width: right(b.body) - x0, ..r }, &visible(line), Style::Diff, Align::Start, ink);
            } else if self.wrap || line.len() <= 512 {
                // Coloured as its line is, read from its start where that
                // is near: a comment or a string goes on into the next row.
                let start = self.lines.get(row.line).copied().filter(|&s| s <= row.start && row.start - s <= CONTEXT).unwrap_or(row.start);
                colored_from(c, b, r, x0, &self.field.value[start..row.end], row.start - start, lang)
            } else {
                // Of a long row, what is in sight.
                let (from, to) = in_sight(line, self.left, right(b.body) - b.code.x, b);
                colored(c, b, r, x0 + offset(line, from, b), &line[from..to], lang)
            }
            if current && focused {
                let mut x = x0 + offset(line, at, b);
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
            if across.is_some() {
                c.p.marks.push(Mark::Clip(Some(b.body)));
            }
        }
        c.p.marks.push(Mark::Clip(None));
        c.scroll(b, self.top, self.shown_rows());
        caret
    }
}

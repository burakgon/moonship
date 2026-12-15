//! Unified and split views have one source of line numbers, click targets,
//! selection, copy and notes. Never select a spacer in the shorter half.
use super::super::{
    diff::{Diff, Row},
    rows::Band,
};
use super::*;
use crate::app::{files::syntax, text_field::measure};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Unified,
    Before,
    After,
}

impl Geometry {
    pub(super) fn can_split(self) -> bool {
        self.code.width >= size(self.scale, 680.)
    }
    fn side_gutter(self) -> i32 {
        size(self.scale, 85.)
    }
    pub(super) fn side_columns(self) -> usize {
        let cell = if cfg!(target_os = "linux") { 8.4 } else { 7.9 };
        (((self.code.width / 2 - self.side_gutter() - size(self.scale, 18.)) as f64 / (cell * self.scale)) as usize)
            .max(4)
    }
}

struct Fragment<'a> {
    row: &'a Row,
    band: Rect,
    side: Side,
}

impl Changes {
    pub(super) fn patch(&self, c: &mut Canvas, g: Geometry, d: &Diff) {
        let px = |n| size(g.scale, n);
        let step = px(LINE);
        let code = g.code;
        let mut y = code.y - (self.scroll.fract() * step as f64).round() as i32;
        c.p.marks.push(Mark::Clip(Some(code)));
        c.p.fill(code, 0., tint(c.theme.background, 146));
        for &item in self.display.bands.iter().skip(self.scroll.floor() as usize) {
            if y >= bottom(code) {
                break;
            }
            let r = box_at(code.x, y, code.width, step);
            match item {
                Band::Full(i) => self.fragment(
                    c,
                    g,
                    d,
                    Fragment {
                        row: &self.rows[i],
                        band: r,
                        side: Side::Unified,
                    },
                ),
                Band::Pair(l, h) => {
                    let w = r.width / 2;
                    for (side, x, width, index) in [(Side::Before, r.x, w, l), (Side::After, r.x + w, r.width - w, h)] {
                        let band = box_at(x, y, width, step);
                        if let Some(i) = index {
                            self.fragment(
                                c,
                                g,
                                d,
                                Fragment {
                                    row: &self.rows[i],
                                    band,
                                    side,
                                },
                            );
                        } else {
                            c.p.fill(band, 0., tint(c.theme.chrome.secondary, 12));
                        }
                    }
                    c.rule(box_at(r.x + w, y, px(0.5).max(1), step));
                }
                Band::Note(i) => {
                    let Some(note) = self.review.notes.get(i) else { continue };
                    let over = c.hover == Some(Action::InlineNote(i));
                    c.p.fill(r, 0., tint(c.accent, if over { 58 } else { 29 }));
                    c.p.fill(box_at(r.x + px(15.), r.y, px(2.), r.height), 0., tint(c.accent, 190));
                    c.p.text(
                        box_at(r.x + px(32.), y, px(64.), step),
                        &format!("Note {}", i + 1),
                        Style::Caption,
                        Align::Start,
                        c.theme.chrome.status[1],
                    );
                    let body = note.body.lines().next().unwrap_or_default();
                    c.p.text(
                        box_at(r.x + px(99.), y, r.width - px(142.), step),
                        &visible(body),
                        Style::Message,
                        Align::Start,
                        c.theme.chrome.label,
                    );
                    c.p.icon(
                        box_at(end(r) - px(34.), y, px(26.), step),
                        Icon::Pencil,
                        c.theme.chrome.secondary,
                    );
                    c.row(code, r, Action::InlineNote(i));
                }
            }
            y += step;
        }
        c.p.marks.push(Mark::Clip(None));
        c.scroll_bar(code, self.scroll, self.display.bands.len(), g.page(false));
    }

    fn fragment(&self, c: &mut Canvas, g: Geometry, d: &Diff, f: Fragment<'_>) {
        use Action::*;
        let Fragment { row: r, band, side } = f;
        let px = |n| size(g.scale, n);
        let line = &d.lines[r.line];
        let gutter = if side == Side::Unified {
            g.gutter
        } else {
            g.side_gutter()
        };
        let chrome = &c.theme.chrome;
        let left = box_at(band.x + px(30.), band.y, gutter - px(49.), band.height);
        let body = box_at(band.x + gutter, band.y, band.width - gutter - px(8.), band.height);
        let (label, color, intensity) = match line.kind {
            Kind::Add => ("+", c.plus, 30),
            Kind::Remove => ("−", c.minus, 30),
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
                Rect { width: px(3.), ..band },
                0.,
                tint(c.accent, if active { 255 } else { 88 }),
            );
        }
        if r.from == 0 {
            let num = |n: Option<u32>| n.map(|n| n.to_string()).unwrap_or_default();
            if gutter > px(90.) {
                let width = left.width / 2;
                c.p.text(
                    Rect { width, ..left },
                    &num(line.old),
                    Style::Code,
                    Align::End,
                    chrome.secondary,
                );
                c.p.text(
                    Rect {
                        x: left.x + width,
                        width,
                        ..left
                    },
                    &num(line.new),
                    Style::Code,
                    Align::End,
                    chrome.secondary,
                );
            } else {
                let n = match side {
                    Side::Before => line.old,
                    Side::After => line.new,
                    Side::Unified => line.new.or(line.old),
                };
                c.p.text(left, &num(n), Style::Code, Align::End, chrome.secondary);
            }
            c.p.text(
                box_at(end(left), band.y, px(19.), band.height),
                label,
                Style::Heading,
                Align::Center,
                color,
            );
        }
        if let Some(range) = &self.display.emphasis[r.line] {
            let a = r.from.max(range.start);
            let b = r.to.min(range.end);
            if a < b {
                let x = body.x + measure(&line.text[r.from..a], g.scale);
                let w = measure(&line.text[a..b], g.scale).min(end(body) - x);
                c.p.fill(
                    Rect {
                        x,
                        width: w.max(0),
                        ..body
                    },
                    2.,
                    tint(color, 58),
                );
            }
        }
        if self.find.open
            && let Some(i) = self.current()
        {
            self.highlights(c, r, body, &line.text, i);
        }
        let text = &line.text[r.from..r.to];
        if matches!(line.kind, Kind::Hunk | Kind::Info) {
            c.p.text(body, text, Style::Diff, Align::Start, chrome.secondary);
        } else {
            // Keep the first half from drawing into the second, even
            // when a fallback font has a wider glyph than the code font.
            if side == Side::Before {
                c.p.marks.push(Mark::Clip(Some(Rect {
                    width: band.width,
                    ..g.code
                })));
            }
            syntax::draw(&mut c.p, c.theme, body, text, syntax::language(&d.patch.file.path));
            if side == Side::Before {
                c.p.marks.push(Mark::Clip(Some(g.code)));
            }
        }
        c.row(g.code, band, Line(r.line));
        let saved = self.note_at(r.line);
        if let Some(i) = saved
            && self.review.notes[i].start < r.line
        {
            c.p.fill(
                box_at(band.x + px(15.), band.y, px(2.), band.height),
                0.,
                tint(chrome.status[1], 140),
            );
        } else if r.from == 0 && (over || saved.is_some()) && !self.dragging {
            let chip = box_at(band.x + px(4.), band.y + px(1.), px(24.), band.height - px(2.));
            let text = saved.map_or_else(|| "+".into(), |i| (i + 1).to_string());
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
            c.row(
                g.code,
                Rect {
                    y: band.y,
                    height: band.height,
                    ..chip
                },
                saved.map_or(CommentAt(r.line), Edit),
            );
        }
    }
}

use super::super::TextField;
use super::*;

thread_local! {
    static MONO:Option<desktop::font::Font>=desktop::font::Font::monospaced(Style::Diff.font().0).ok();
}
fn measure(text: &str, scale: f64) -> i32 {
    if text.is_empty() {
        return 0;
    }
    let w = MONO.with(|f| {
        f.as_ref()
            .and_then(|f| f.line(text))
            .map_or_else(|| text.chars().count() as f64 * 7.6, |l| l.bounds().0)
    });
    (w * scale).round() as i32
}

impl Canvas<'_> {
    pub(super) fn query(
        &mut self,
        field: Rect,
        f: &TextField,
        focused: bool,
        placeholder: &str,
    ) -> Option<Rect> {
        let scale = self.p.scale;
        let px = |n| size(scale, n);
        let chrome = &self.theme.chrome;
        let mut v = f.value.clone();
        v.insert_str(f.cursor, &f.composing);
        let cursor = f.cursor
            + f.composing
                .chars()
                .take(f.composing_cursor)
                .map(char::len_utf8)
                .sum::<usize>();
        if v.is_empty() {
            self.p.text(
                Rect {
                    x: field.x + px(if focused { 4. } else { 0. }),
                    ..field
                },
                placeholder,
                Style::Entry,
                Align::Start,
                chrome.secondary,
            );
        }
        let mut start = 0;
        let room = (field.width - px(7.)).max(1);
        if measure(&v[..cursor], scale) > room {
            let mut at = Vec::new();
            let mut end = cursor;
            for g in vt::graphemes(&v[..cursor]) {
                at.push(cursor - end);
                end -= g.len();
            }
            at.push(cursor);
            let n = at.partition_point(|&i| measure(&v[i..cursor], scale) > room);
            start = at.get(n).copied().unwrap_or(cursor);
        }
        let caret = |i: usize| {
            box_at(
                field.x + measure(&v[start..i.max(start)], scale).min(field.width),
                field.y + px(7.),
                px(1.5).max(1),
                field.height - px(14.),
            )
        };
        let pos = caret(cursor);
        if focused {
            if let Some((a, b)) = f.selection().filter(|_| f.composing.is_empty()) {
                self.p.fill(
                    Rect {
                        width: caret(b).x - caret(a).x,
                        ..caret(a)
                    },
                    2.,
                    tint(self.accent, 80),
                );
            } else {
                self.p.fill(pos, 0., tint(chrome.status[1], 255))
            }
        }
        self.p.marks.push(Mark::Clip(Some(field)));
        let line = Rect {
            width: measure(&v[start..], scale) + px(5.),
            ..field
        };
        self.p
            .text(line, &v[start..], Style::Diff, Align::Start, chrome.label);
        self.p.marks.push(Mark::Clip(None));
        focused.then_some(pos)
    }
}

impl Changes {
    pub(super) fn reveal_match(&mut self, g: Geometry) {
        if g.code.width == 0 || !self.find.reveal {
            return;
        }
        if let Some(hit) = self.find.current() {
            let at = self.rows.partition_point(|r| {
                r.line < hit.line || r.line == hit.line && r.to <= hit.span.start
            });
            let page = g.page(false).max(1.);
            if (at as f64) < self.scroll || at as f64 + 1. > self.scroll + page {
                self.scroll = (at as f64 - (page * 0.35).floor()).max(0.);
            }
            let page = g.page(true).max(1.);
            self.files_scroll = self
                .files_scroll
                .clamp((hit.file as f64 + 1. - page).max(0.), hit.file as f64);
        }
        self.find.reveal = false;
    }

    pub(super) fn find_bar(&self, c: &mut Canvas, g: Geometry) -> Option<Rect> {
        use Action::*;
        let px = |n| size(g.scale, n);
        let t = box_at(
            g.code.x + px(9.),
            g.code.y - px(42.),
            g.code.width - px(18.),
            px(32.),
        );
        let chrome = &c.theme.chrome;
        let tiny = t.width < px(380.);
        let w = px(if tiny { 25. } else { 29. });
        let right = box_at(end(t) - w, t.y, w, t.height);
        c.icon(EndFind, right, Icon::Close);
        let down = Rect {
            x: right.x - w - px(2.),
            ..right
        };
        let up = Rect {
            x: down.x - w - px(3.),
            ..right
        };
        c.button(NextMatch, down, "↓", false);
        c.button(PrevMatch, up, "↑", false);
        let width = px(if tiny { 48. } else { 86. });
        let scope = box_at(up.x - width - px(6.), up.y, width, up.height);
        c.button(
            AllFiles,
            scope,
            match (self.find.all, tiny) {
                (true, true) => "All",
                (false, true) => "File",
                (true, false) => "All files",
                (false, false) => "This file",
            },
            self.find.all,
        );
        let search = Rect {
            width: scope.x - t.x - px(7.),
            ..t
        };
        if self.find.typing {
            c.p.fill(c.p.inset(search, -1., -1.), 9., tint(c.accent, 220));
        }
        c.p.fill(search, 8., tint(chrome.card, 255));
        c.p.fill(search, 8., tint(chrome.label, 15));
        c.hit(Find, search);
        let status = self.find.status();
        let label_w = if status.is_empty() {
            0
        } else {
            px(if tiny { 60. } else { 84. })
        };
        let leading = if !tiny {
            c.p.icon(
                Rect {
                    width: px(29.),
                    ..search
                },
                Icon::Search,
                chrome.secondary,
            );
            px(30.)
        } else {
            px(8.)
        };
        let field = box_at(
            search.x + leading,
            search.y,
            search.width - leading - label_w - px(5.),
            search.height,
        );
        let cursor = c.query(
            field,
            &self.find.field,
            self.find.typing,
            if tiny { "Find" } else { "Find in changes" },
        );
        c.p.text(
            box_at(
                end(search) - label_w - px(7.),
                search.y,
                label_w,
                search.height,
            ),
            &status,
            Style::Note,
            Align::End,
            if self.find.current().is_none() {
                c.minus
            } else {
                chrome.secondary
            },
        );
        cursor
    }

    pub(super) fn highlights(
        &self,
        c: &mut Canvas,
        r: &super::super::Row,
        area: Rect,
        text: &str,
        index: usize,
    ) {
        let hits = self.find.row(index, r.line);
        if hits.is_empty() {
            return;
        }
        let focused = self.find.current();
        let mut right = area.x;
        let mut last_end = r.from;
        let step = measure("0000000000", c.p.scale) as f64 / 10.;
        let start = hits.partition_point(|h| h.span.end <= r.from);
        for h in hits[start..].iter().take_while(|h| h.span.start < r.to) {
            let begin = r.from.max(h.span.start);
            let end = r.to.min(h.span.end);
            let pos = |n| {
                area.x
                    + if text.is_ascii() {
                        ((n - r.from) as f64 * step).round() as i32
                    } else {
                        measure(&text[r.from..n], c.p.scale)
                    }
            };
            let x = if last_end == begin { right } else { pos(begin) };
            right = pos(end);
            last_end = end;
            let active = Some(h) == focused;
            let gold = if c.theme.is_dark() {
                [255, 195, 71]
            } else {
                [252, 172, 0]
            };
            c.p.fill(
                box_at(x, area.y + 1, (right - x).max(1), area.height - 2),
                2.,
                tint(gold, if active { 119 } else { 59 }),
            );
            if active {
                c.p.fill(
                    box_at(x, bottom(area) - c.px(2.), right - x, c.px(2.)),
                    1.,
                    tint(gold, 220),
                );
            }
        }
    }
}

use super::*;
use Action::*;

fn short_title(text: &str, room: i32, scale: f64) -> String {
    let max = (room.max(0) as f64 / scale / 7.2).floor() as usize;
    let mut start = text.len();
    let mut cells = 0;
    for cluster in vt::graphemes(text).collect::<Vec<_>>().into_iter().rev() {
        cells += vt::cluster_width(cluster).max(1);
        if cells + 1 > max {
            break;
        }
        start -= cluster.len();
    }
    if start > 0 {
        format!("…{}", &text[start..])
    } else {
        text.into()
    }
}

pub(in crate::app::changes) struct EditLayout {
    panel: Rect,
    quote: Rect,
    pub body: Rect,
    actions: Rect,
}

impl Geometry {
    pub(in crate::app::changes) fn edit(self) -> EditLayout {
        let px = |n| size(self.scale, n);
        let p = self.panel;
        let w = px(582.).min(p.width - px(12.)).max(1);
        let h = px(345.).min(p.height - px(10.)).max(1);
        let panel = box_at(p.x + (p.width - w) / 2, p.y + (p.height - h) / 2, w, h);
        let pad = px(if w < px(390.) { 12. } else { 18. });
        let low = h < px(248.);
        let quote = box_at(
            panel.x + pad,
            panel.y + px(if low { 50. } else { 66. }),
            w - 2 * pad,
            if low { 0 } else { px(59.) },
        );
        let actions = box_at(
            quote.x,
            bottom(panel) - px(if low { 43. } else { 50. }),
            quote.width,
            px(32.),
        );
        let y = bottom(quote) + px(9.);
        let body = box_at(quote.x, y, quote.width, actions.y - px(29.) - y);
        EditLayout {
            panel,
            quote,
            body,
            actions,
        }
    }
}

impl Changes {
    pub(super) fn scopes(&self, c: &mut Canvas, g: Geometry, filter: Rect) {
        let chrome = &c.theme.chrome;
        let px = |n| size(g.scale, n);
        let strip = box_at(filter.x, filter.y + px(40.), filter.width, px(28.));
        c.p.fill(strip, 8., tint(chrome.label, 12));
        let mut x = strip.x + px(2.);
        let short = strip.width < px(224.);
        for (scope, title, weight) in [
            (None, "All", 20),
            (Some(false), "Unstaged", 44),
            (Some(true), "Staged", 36),
        ] {
            let action = Scope(scope);
            let width = if scope == Some(true) {
                end(strip) - px(2.) - x
            } else {
                (strip.width - px(4.)) * weight / 100
            };
            let r = box_at(x, strip.y + px(2.), width, strip.height - px(4.));
            let active = self.scope == scope;
            if active {
                c.p.fill(r, 6., tint(chrome.lifted, 255))
            } else if c.hover == Some(action) {
                c.p.fill(r, 6., chrome.tile)
            }
            c.p.text(
                r,
                title,
                if short { Style::Note } else { Style::Message },
                Align::Center,
                if active {
                    chrome.label
                } else {
                    chrome.secondary
                },
            );
            c.hit(action, r);
            x += width;
        }
    }
    pub(super) fn review_footer(
        &self,
        c: &mut Canvas,
        g: Geometry,
        footer: Rect,
        file: &crate::review::File,
    ) {
        let px = |n| size(g.scale, n);
        let chrome = &c.theme.chrome;
        let code = g.code;
        let small = code.width < px(410.);
        let tiny = code.width < px(345.);
        let gap = px(if tiny { 5. } else { 8. });
        let stage_w = px(if tiny {
            76.
        } else if small {
            97.
        } else {
            114.
        });
        let ask_w = px(if tiny { 98. } else { 115. });
        let note_w = px(if small { 91. } else { 105. });
        let stage = box_at(
            end(code) - px(10.) - stage_w,
            footer.y + px(10.),
            stage_w,
            px(32.),
        );
        let has_stage = !self.call.historical() || g.narrow;
        let send = box_at(
            (if has_stage { stage.x - gap } else { end(stage) }) - ask_w,
            stage.y,
            ask_w,
            stage.height,
        );
        let comment = box_at(send.x - gap - note_w, stage.y, note_w, stage.height);
        let count = self.review.notes.len();
        let ask = if count > 0 && (tiny || count >= 10) {
            format!("Send ({count})…")
        } else if count > 0 {
            format!("Send {count} note{}…", if count == 1 { "" } else { "s" })
        } else {
            "Ask agent…".into()
        };
        let saved = self.span().is_some_and(|(a, b)| {
            self.note_at(a).is_some_and(|i| {
                let n = &self.review.notes[i];
                a == n.start && b == n.end
            })
        });
        let stage_label = match (file.staged, small) {
            _ if self.busy() => "Updating…",
            (true, true) => "Unstage…",
            (true, false) => "Unstage file…",
            (false, true) => "Stage…",
            (false, false) => "Stage file…",
        };
        if self.call.historical() && g.narrow {
            c.button(
                Current,
                stage,
                if small { "Current" } else { "Working tree" },
                false,
            );
        } else if has_stage {
            c.button(Stage, stage, stage_label, false);
        }
        c.button(
            Comment,
            comment,
            if saved { "Edit note" } else { "+  Note" },
            false,
        );
        c.button(Ask, send, &ask, true);
        let left = box_at(
            code.x + px(14.),
            footer.y,
            comment.x - code.x - px(22.),
            footer.height,
        );
        if self.find.open && g.narrow {
            let status = self.find.progress().unwrap_or_default();
            let name = visible(file.path.rsplit('/').next().unwrap_or(""));
            let label = if status.is_empty() {
                name
            } else {
                format!("{name}  ·  {status}")
            };
            c.p.text(left, &label, Style::Message, Align::Start, chrome.secondary);
        } else if (px(420.)..px(470.)).contains(&code.width) {
            c.icon(
                Copy,
                box_at(left.x, stage.y, px(32.), stage.height),
                Icon::Copy,
            )
        } else if left.width > px(105.) {
            let hint = match self.span() {
                Some((a, b)) if a != b => format!("{} lines selected", b - a + 1),
                Some(_) => "Shift + click to extend".into(),
                None if left.width < px(216.) => "Drag to select lines".into(),
                None => "Drag across lines or double-click to add a note".into(),
            };
            c.p.text(
                left,
                self.notice.as_deref().unwrap_or(&hint),
                Style::Message,
                Align::Start,
                chrome.secondary,
            );
        }
        if let Some(notice) = &self.notice
            && left.width <= px(105.)
        {
            let bg = box_at(
                code.x + px(10.),
                bottom(code) - px(37.),
                code.width - px(20.),
                px(32.),
            );
            c.p.fill(bg, 7., tint(chrome.lifted, 255));
            c.p.text(
                c.p.inset(bg, 7., 0.),
                notice,
                Style::Message,
                Align::Center,
                chrome.label,
            );
        }
    }
    pub(super) fn edit_dialog(&self, c: &mut Canvas, g: Geometry) -> Option<Rect> {
        let e = self.review.editor.as_ref()?;
        let px = |n| size(g.scale, n);
        let EditLayout {
            panel,
            quote,
            body,
            actions,
        } = g.edit();
        let chrome = &c.theme.chrome;
        let low = quote.height == 0;
        let title = box_at(
            quote.x,
            panel.y + px(if low { 6. } else { 12. }),
            quote.width,
            px(23.),
        );
        card::frame(panel, g.scale, c.theme, c.p.marks);
        c.p.text(
            title,
            if e.index.is_some() {
                "Edit note"
            } else {
                "Add a review note"
            },
            Style::Dialog,
            Align::Start,
            chrome.label,
        );
        c.p.text(
            Rect {
                y: bottom(title),
                height: px(19.),
                ..title
            },
            &short_title(&e.note.title, title.width, g.scale),
            Style::Message,
            Align::Start,
            chrome.secondary,
        );
        if !low {
            c.p.fill(quote, 8., tint(chrome.label, 12));
            let lines = e.note.quote.lines().skip(1);
            let preview = lines.clone().count();
            let mut row = c.p.inset(quote, 11., 0.);
            row.y += px(if preview == 1 { 19. } else { 9. });
            row.height = px(20.);
            for text in lines.take(2) {
                let s = text.strip_prefix("> ").unwrap_or(text);
                let ink = if s.starts_with('+') {
                    c.plus
                } else if s.starts_with('-') {
                    c.minus
                } else {
                    chrome.label
                };
                c.p.text(
                    if preview > 2 {
                        Rect {
                            width: row.width - px(64.),
                            ..row
                        }
                    } else {
                        row
                    },
                    s,
                    Style::Diff,
                    Align::Start,
                    ink,
                );
                row.y += row.height;
            }
            if preview > 2 {
                c.p.text(
                    c.p.inset(quote, 11., 0.),
                    &format!("+{} lines", preview - 2),
                    Style::Caption,
                    Align::End,
                    chrome.secondary,
                );
            }
        }
        c.p.fill(c.p.inset(body, -1., -1.), 9., tint(c.accent, 204));
        c.p.fill(
            body,
            8.,
            tint(
                if c.theme.is_dark() {
                    c.theme.background
                } else {
                    chrome.window
                },
                255,
            ),
        );
        let caret = e
            .body
            .draw(&mut c.p, body, c.theme, "What should the agent check?");
        c.hit(Body, body);
        let hint = if actions.width < px(365.) {
            "Shift + Return for a new line"
        } else {
            "Return to save   ·   Shift + Return for a new line"
        };
        c.p.text(
            box_at(body.x, bottom(body) + px(2.), body.width, px(22.)),
            e.problem.unwrap_or(hint),
            Style::Note,
            Align::Start,
            if e.problem.is_some() {
                c.minus
            } else {
                chrome.secondary
            },
        );
        c.button(
            Cancel,
            Rect {
                width: px(76.),
                ..actions
            },
            "Cancel",
            false,
        );
        let save = Rect {
            x: end(actions) - px(110.),
            width: px(110.),
            ..actions
        };
        if !e.body.field.value.trim().is_empty() {
            c.button(
                Save,
                save,
                if e.index.is_some() {
                    "Save changes"
                } else {
                    "Add note"
                },
                true,
            );
        } else {
            c.p.fill(save, 8., chrome.group);
            c.p.text(
                save,
                "Save note",
                Style::Heading,
                Align::Center,
                chrome.secondary,
            );
        }
        Some(caret)
    }
    pub(super) fn notes_dialog(&self, c: &mut Canvas, g: Geometry) {
        let chrome = &c.theme.chrome;
        let px = |n| size(g.scale, n);
        let p = g.panel;
        let count = self.review.notes.len();
        let mini = p.width < px(400.);
        let low = p.height < px(244.);
        let row = px(if low { 51. } else { 65. });
        let top = px(if low { 43. } else { 68. });
        let b = px(59.);
        let capacity = ((p.height - px(20.) - top - b) / row.max(1)).clamp(1, 8) as usize;
        let page = capacity.min(count.max(1));
        let height = top + page as i32 * row + b;
        let w = px(615.).min(p.width - px(11.));
        let dialog = box_at(
            p.x + (p.width - w) / 2,
            p.y + (p.height - height) / 2,
            w,
            height,
        );
        card::frame(dialog, g.scale, c.theme, c.p.marks);
        let area = c.p.inset(dialog, if mini { 10. } else { 16. }, 0.);
        let title = box_at(area.x, area.y + px(11.), area.width, px(24.));
        c.p.text(
            title,
            &format!("Review notes  ·  {count}"),
            Style::Dialog,
            Align::Start,
            chrome.label,
        );
        if !low {
            c.p.text(
                Rect {
                    y: bottom(title),
                    ..title
                },
                if mini {
                    "Edit a note, or send them together."
                } else {
                    "Edit a note here. The agent also gets the lines it is about."
                },
                Style::Message,
                Align::Start,
                chrome.secondary,
            );
        }
        let list = box_at(area.x, area.y + top, area.width, row * page as i32);
        let first = self.review.at.saturating_sub(page - 1);
        for (i, note) in self.review.notes.iter().enumerate().skip(first).take(page) {
            let y = list.y + row * (i - first) as i32;
            let r = box_at(list.x, y, list.width - px(7.), row - px(3.));
            let action = Edit(i);
            if i == self.review.at {
                c.p.fill(
                    r,
                    8.,
                    tint(c.accent, if c.theme.is_dark() { 50 } else { 24 }),
                );
            } else if c.hover == Some(action) {
                c.p.fill(r, 8., chrome.tile)
            }
            let erase = box_at(
                end(r) - px(38.),
                r.y + (r.height - px(32.)) / 2,
                px(32.),
                px(32.),
            );
            let mark = box_at(
                r.x + px(8.),
                r.y + (r.height - px(22.)) / 2,
                px(22.),
                px(22.),
            );
            c.p.fill(mark, 7., tint(chrome.status[1], 32));
            c.p.text(
                mark,
                &(i + 1).to_string(),
                Style::Caption,
                Align::Center,
                chrome.status[1],
            );
            let label = box_at(
                end(mark) + px(10.),
                r.y + r.height / 2 - px(21.),
                erase.x - end(mark) - px(16.),
                px(21.),
            );
            c.p.text(
                label,
                &short_title(&note.title, label.width, g.scale),
                Style::Note,
                Align::Start,
                chrome.secondary,
            );
            c.p.text(
                Rect {
                    y: bottom(label),
                    ..label
                },
                &note.body.replace('\n', " "),
                Style::Heading,
                Align::Start,
                chrome.label,
            );
            c.hit(
                action,
                Rect {
                    width: erase.x - r.x,
                    ..r
                },
            );
            c.icon(Remove(i), erase, Icon::Trash);
        }
        if count == 0 {
            c.p.text(
                list,
                match (self.review.given, self.review.removed.len()) {
                    (false, _) => "Note removed",
                    (true, 1) => "An agent has this note",
                    (true, _) => "An agent has these notes",
                },
                Style::Message,
                Align::Center,
                chrome.secondary,
            );
        }
        c.scroll_bar(list, first as f64, count, page as f64);
        let controls = box_at(area.x, bottom(dialog) - px(46.), area.width, px(32.));
        c.button(
            Cancel,
            Rect {
                width: px(70.),
                ..controls
            },
            "Back",
            false,
        );
        if !self.review.removed.is_empty() {
            c.button(
                Undo,
                Rect {
                    x: controls.x + px(78.),
                    width: px(if mini { 66. } else { 117. }),
                    ..controls
                },
                if mini { "Undo" } else if self.review.given { "Bring back" } else { "Undo removal" },
                false,
            );
        }
        if count > 0 {
            let w = px(if mini { 116. } else { 148. });
            c.button(
                Ask,
                Rect {
                    x: end(controls) - w,
                    width: w,
                    ..controls
                },
                if mini {
                    "Send notes…"
                } else {
                    "Send to agent…"
                },
                true,
            );
        }
    }
}

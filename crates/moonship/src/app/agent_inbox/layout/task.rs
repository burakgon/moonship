//! Inline new-task controls. There is always a visible path back to the
//! conversation list, including when a provider or model picker is active.
use super::{
    super::task::{STARTERS, Task},
    *,
};

impl Canvas<'_> {
    fn task_choice(
        &mut self,
        a: Action,
        r: Rect,
        label: &str,
        selected: bool,
        enabled: bool,
        expand: bool,
    ) {
        let c = self.theme.chrome;
        let accent = self.theme.status_label("working");
        let hover = self.ui.hover == Some(a);
        let fg = if !enabled {
            c.secondary
        } else if selected {
            accent
        } else {
            c.label
        };
        if selected && enabled {
            self.p.fill(r, 8., tint(accent, 123));
            let inside = self.p.inset(r, 1., 1.);
            self.p.fill(inside, 7., tint(c.card, 255));
            self.p.fill(inside, 7., tint(accent, 23));
        } else {
            self.p
                .fill(r, 8., if hover && enabled { c.tile } else { c.group });
        }
        let scale = self.p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let label_rect = if expand {
            let width = px(20.);
            self.p.icon(
                rect(r.x + r.width - width - px(2.), r.y, width, r.height),
                Icon::Down,
                c.secondary,
            );
            rect(r.x + px(7.), r.y, r.width - width - px(7.), r.height)
        } else {
            self.p.inset(r, 4., 0.)
        };
        self.p.text(
            label_rect,
            label,
            if self.tight {
                Style::Caption
            } else {
                Style::Title
            },
            Align::Center,
            fg,
        );
        if enabled {
            self.hit(a, r);
        }
    }

    pub(super) fn task(&mut self, r: Rect, g: &mut Geometry, t: &Task) {
        use Action::*;
        let s = self.p.scale;
        let px = |v: f64| (v * s).round() as i32;
        let c = self.theme.chrome;
        let accent = self.theme.status_label("working");
        let message = t.message.as_ref();
        let can_edit = !t.busy() && !t.stale;
        // A stable origin keeps the caret in place as the user types, pastes,
        // or opens a model menu. Long requests scroll inside the editor.
        let room = r.height.min(px(462.));
        let r = rect(r.x, r.y + (r.height - room) * 2 / 5, r.width, room);
        let width = r.width.min(px(680.));
        let x = r.x + (r.width - width) / 2;
        let end = x + width;
        let small = r.height < px(if width < px(406.) { 350. } else { 302. });
        let tiny = r.height < px(190.);
        let narrow = width < px(406.);
        let gap = px(if tiny {
            3.
        } else if small {
            5.
        } else {
            8.
        });
        let h = px(if tiny {
            24.
        } else if small {
            29.
        } else {
            34.
        });
        let line = px(if tiny { 17. } else { 21. });
        let mut y = r.y;
        if t.picking() {
            self.task_picker(r, g, t);
            return;
        }
        let route = &t.source.route;
        let host = if route.remote() {
            route.name()
        } else {
            "This computer"
        };
        let project = t
            .source
            .folder
            .rsplit('/')
            .find(|s| !s.is_empty())
            .unwrap_or("/");
        if small {
            let project_w = (width / 2).min(px(220.));
            self.text(
                rect(x, y, width - project_w - gap, line),
                host,
                Style::Title,
                c.label,
            );
            self.p.text(
                rect(end - project_w, y, project_w, line),
                project,
                Style::Caption,
                Align::End,
                c.secondary,
            );
            y += line + gap;
        } else {
            let title = rect(x, y, width, px(33.));
            self.p
                .icon(rect(x, y, px(20.), title.height), Icon::Folder, accent);
            self.text(
                rect(x + px(28.), y, width - px(28.), title.height),
                &format!("{project}    ·    {host}"),
                Style::Dialog,
                c.label,
            );
            y += title.height;
            if r.height >= px(426.) {
                self.text(
                    rect(x + px(1.), y, width, line),
                    &t.source.folder,
                    Style::Note,
                    c.secondary,
                );
                y += line + px(11.);
            }
            y += gap;
        }
        let loading = t.pending.is_some();
        let count = t.providers.len();
        let per_row = (width / px(111.)).max(2) as usize;
        let grid =
            !small && count > 0 && count <= per_row * (if r.height > px(415.) { 2 } else { 1 });
        let model = message.and_then(|m| m.model());
        let folded_model = small && model.is_some();
        let single_model = grid && count == 1 && model.is_some() && width >= px(405.);
        if grid {
            for (i, p) in t.providers.iter().enumerate() {
                let n = per_row.min(count) as i32;
                let w = ((width + gap) / n).min(px(if single_model { 156. } else { 217. }));
                let row = rect(
                    x + (i as i32 % n) * w,
                    y + (i as i32 / n) * (h + gap),
                    w - gap,
                    h,
                );
                let chosen = message.is_some_and(|m| m.provider.agent == p.agent);
                if count == 1 {
                    self.p.fill(
                        row,
                        8.,
                        if self.ui.hover == Some(Provider(i)) {
                            c.tile
                        } else {
                            c.group
                        },
                    );
                    self.p.icon(
                        rect(row.x + px(3.), row.y, px(32.), row.height),
                        Icon::Agent,
                        accent,
                    );
                    self.text(
                        rect(row.x + px(35.), row.y, row.width - px(54.), row.height),
                        &p.title(),
                        Style::Title,
                        c.label,
                    );
                    self.p.icon(
                        rect(row.x + row.width - px(21.), row.y, px(16.), row.height),
                        Icon::Down,
                        c.secondary,
                    );
                    if can_edit {
                        self.hit(Provider(i), row);
                    }
                } else {
                    self.task_choice(Provider(i), row, &p.title(), chosen, can_edit, false);
                }
                if single_model {
                    self.model_choices(rect(x + w, y, width - w, h), t, gap);
                }
            }
            y += (count.div_ceil(per_row) as i32) * (h + gap);
        } else {
            let label = if loading {
                "Finding agents…".into()
            } else if count == 0 {
                "No agents found".into()
            } else {
                message
                    .map(|m| m.provider.title())
                    .unwrap_or_else(|| "Choose agent".into())
            };
            let w = if folded_model {
                (width * 38 / 100).min(px(182.))
            } else if count == 0 && !loading {
                width - px(84.)
            } else {
                width
            };
            self.task_choice(
                Providers,
                rect(x, y, w, h),
                &label,
                message.is_some(),
                can_edit && count > 0,
                count > 0,
            );
            if !loading && count == 0 {
                self.button(
                    RetryTask,
                    rect(end - px(79.), y, px(79.), h),
                    "Recheck",
                    false,
                    can_edit,
                );
            }
            if folded_model {
                self.model_choices(rect(x + w + gap, y, width - w - gap, h), t, gap);
            }
            y += h + gap;
        }
        let bottom = r.y + r.height - gap;
        let submit_h = if tiny { h } else { h + px(2.) };
        let submit_y = bottom - submit_h;
        let controls_y = if narrow && !tiny {
            submit_y - gap - h
        } else {
            submit_y
        };
        let note_y = controls_y - line - gap;
        let mut editor_end = note_y - gap;
        if !small && model.is_some() && !single_model {
            editor_end -= h + gap;
            self.model_choices(rect(x, editor_end + gap, width, h), t, gap);
        }
        let editing = message.is_some_and(|m| m.task);
        let tab = message.is_none_or(|m| m.separate);
        let roomy = editor_end - y > px(155.) && !small;
        if roomy {
            y += gap;
        }
        let editor = rect(x, y, width, editor_end - y);
        self.p.fill(
            editor,
            13.,
            if t.stale { c.rule } else { tint(accent, 106) },
        );
        let inner = self.p.inset(editor, 1., 1.);
        self.p.fill(inner, 12., tint(c.card, 255));
        self.p.fill(
            inner,
            12.,
            if self.theme.is_dark() {
                tint(self.theme.background, 116)
            } else {
                c.group
            },
        );
        let suggest = roomy
            && !editing
            && can_edit
            && t.editor.field.value.is_empty()
            && t.editor.field.composing.is_empty();
        let field = if suggest {
            let mut left = x + px(12.);
            let y = editor.y + editor.height - px(43.);
            for (i, (title, _)) in STARTERS.iter().enumerate() {
                let w = px([124., 117., 104.][i]);
                if left + w > end - px(9.) {
                    break;
                }
                let row = rect(left, y, w, px(31.));
                let a = Seed(i);
                self.p.fill(
                    row,
                    8.,
                    if self.ui.hover == Some(a) {
                        c.tile
                    } else {
                        c.group
                    },
                );
                self.p
                    .text(row, title, Style::Caption, Align::Center, c.label);
                self.hit(a, row);
                left += w + px(8.);
            }
            rect(inner.x, inner.y, inner.width, inner.height - px(48.))
        } else {
            inner
        };
        let hint = if editing {
            "Describe the change you want…"
        } else {
            "What would you like to know?"
        };
        g.cursor = Some(t.editor.draw(&mut self.p, field, self.theme, hint));
        g.field = Some(field);
        self.hit(Write, field);
        let mut note_w = width;
        let muted = c.secondary;
        let warn = self.theme.status_label("blocked");
        let (note, color) = if let Some(note) = &self.ui.notice {
            (note.as_str(), c.label)
        } else if t.stale {
            (
                if narrow {
                    "Source changed. Copy your draft."
                } else {
                    "Computer or folder changed. Copy your draft to a new task."
                },
                warn,
            )
        } else if !t.note.is_empty() {
            (t.note.as_str(), warn)
        } else if t.busy() {
            ("Starting…", accent)
        } else if let Some(issue) = message.and_then(|m| m.status()) {
            if message.is_some_and(|m| m.needs_login()) {
                note_w -= px(63.);
                self.button(
                    RetryTask,
                    rect(end - px(59.), note_y, px(59.), line),
                    "Retry",
                    false,
                    can_edit,
                );
            }
            (issue, warn)
        } else if message.is_some_and(|m| m.loading()) {
            ("Loading models…", muted)
        } else if message.is_some_and(|m| m.provider.custom()) {
            (
                if narrow {
                    "Custom agent · Account permissions"
                } else {
                    "Custom agent · Uses your account permissions"
                },
                warn,
            )
        } else if !loading && count == 0 {
            ("Install an agent on this computer, then recheck.", muted)
        } else if !loading && message.is_none() {
            ("Choose an agent above to continue", muted)
        } else if editing {
            ("Task · Can change files here", warn)
        } else if narrow {
            ("Ask · Advice only", muted)
        } else {
            ("Ask · Can read this project. No edits.", muted)
        };
        self.text(rect(x, note_y, note_w, line), note, Style::Note, color);
        let submit_w = px(if tiny {
            66.
        } else if narrow {
            112.
        } else {
            102.
        });
        let segmented_w = if tiny {
            (width - submit_w - gap * 3 - px(80.)).min(px(140.))
        } else {
            px(144.).min(width / 2)
        };
        let half = (segmented_w - gap) / 2;
        let enabled = can_edit && message.is_some();
        self.task_choice(
            ReadOnly,
            rect(x, controls_y, half, h),
            "Ask",
            !editing,
            enabled,
            false,
        );
        self.task_choice(
            AllowEdits,
            rect(x + half + gap, controls_y, half, h),
            "Task",
            editing,
            enabled,
            false,
        );
        let right = if controls_y == submit_y {
            end - submit_w - gap
        } else {
            end
        };
        let left = x + segmented_w + gap;
        let tab_r = rect(left, controls_y, (right - left).min(px(126.)), h);
        let box_w = px(if tiny { 12. } else { 14. });
        let check = rect(left + px(3.), controls_y + (h - box_w) / 2, box_w, box_w);
        if tab {
            self.p.fill(check, 4., tint(self.brand, 255));
            self.p
                .text(check, "✓", Style::Title, Align::Center, [255; 3]);
        } else {
            self.p.fill(check, 4., tint(c.secondary, 188));
            self.p
                .fill(self.p.inset(check, 1., 1.), 3., tint(c.card, 255));
        }
        self.text(
            rect(
                left + box_w + px(9.),
                controls_y,
                tab_r.width - box_w - px(9.),
                h,
            ),
            "New tab",
            Style::Caption,
            if enabled { c.label } else { muted },
        );
        if enabled {
            self.hit(TabMode, tab_r);
        }
        if narrow && !tiny {
            self.text(
                rect(x, submit_y, width - submit_w - gap, submit_h),
                "Return to send",
                Style::Note,
                c.secondary,
            );
        }
        let submit = rect(end - submit_w, submit_y, submit_w, submit_h);
        if !tiny && !narrow && tab_r.x + tab_r.width + px(155.) < submit.x && !t.stale {
            self.p.text(
                rect(
                    tab_r.x + tab_r.width,
                    submit_y,
                    submit.x - tab_r.x - tab_r.width - gap,
                    submit_h,
                ),
                "Shift ↵ for a new line",
                Style::Note,
                Align::End,
                c.secondary,
            );
        }
        if t.stale {
            self.button(
                Action::CopyDraft,
                submit,
                "Copy",
                true,
                !t.editor.field.value.is_empty(),
            );
        } else {
            self.button(
                Submit,
                submit,
                if t.busy() {
                    "Starting…"
                } else if tiny {
                    "Send"
                } else if editing {
                    "Start task"
                } else {
                    "Send"
                },
                true,
                t.can_submit(),
            );
        }
    }

    fn model_choices(&mut self, r: Rect, t: &Task, gap: i32) {
        let m = t.message.as_ref().unwrap();
        let level = m.level_label();
        let bound = if level.is_some() {
            (r.width / 3).clamp(self.p.px(64.), self.p.px(135.))
        } else {
            0
        };
        let w = if bound > 0 {
            r.width - bound - gap
        } else {
            r.width
        };
        let enabled = !t.stale && !t.busy();
        self.task_choice(
            Action::PickModel,
            rect(r.x, r.y, w, r.height),
            &m.model().unwrap().label,
            false,
            enabled,
            true,
        );
        if let Some(label) = level {
            self.task_choice(
                Action::PickEffort,
                rect(r.x + w + gap, r.y, bound, r.height),
                &label,
                false,
                enabled,
                true,
            );
        }
    }

    fn task_picker(&mut self, r: Rect, g: &mut Geometry, t: &Task) {
        use Action::*;
        let s = self.p.scale;
        let px = |v: f64| (v * s).round() as i32;
        let c = self.theme.chrome;
        let h = px(if self.tight { 28. } else { 37. });
        let (rows, at, title): (Vec<(Action, String)>, _, _) = if t.choose_provider {
            (
                t.providers
                    .iter()
                    .enumerate()
                    .map(|(i, p)| (Provider(i), p.title()))
                    .collect(),
                t.cursor,
                "Choose an agent".to_owned(),
            )
        } else if let Some(o) = t.message.as_ref().and_then(|m| m.options()) {
            let title = if !o.query.is_empty() {
                o.query
            } else if o.efforts {
                "Choose effort".into()
            } else {
                "Type to find a model".into()
            };
            (
                o.rows.into_iter().map(|(i, n)| (Pick(i), n)).collect(),
                o.at,
                title,
            )
        } else {
            return;
        };
        self.text(
            rect(r.x, r.y, r.width - px(74.), h),
            &title,
            Style::Heading,
            c.label,
        );
        self.button(
            PickBack,
            rect(r.x + r.width - px(67.), r.y, px(67.), h),
            "Back",
            false,
            true,
        );
        let y = r.y + h + px(5.);
        let count = ((r.height - h - px(30.)) / h).max(1) as usize;
        let first = at
            .saturating_sub(count / 2)
            .min(rows.len().saturating_sub(count));
        g.list = rect(r.x, y, r.width, h * (count as i32));
        for (i, (a, label)) in rows.iter().enumerate().skip(first).take(count) {
            let row = rect(r.x, y + (i - first) as i32 * h, r.width, h - px(3.));
            self.task_choice(*a, row, label, at == i, true, false);
        }
        if rows.is_empty() {
            self.text(
                rect(r.x, y, r.width, h),
                "No matches",
                Style::Entry,
                c.secondary,
            );
        }
        let foot = rect(r.x, r.y + r.height - px(23.), r.width, px(22.));
        self.text(
            foot,
            "↑ ↓  Select      ↵  Choose      Esc  Back",
            Style::Note,
            c.secondary,
        );
        self.p.text(
            foot,
            &format!("{} / {}", (at + 1).min(rows.len()), rows.len()),
            Style::Note,
            Align::End,
            c.secondary,
        );
    }
}

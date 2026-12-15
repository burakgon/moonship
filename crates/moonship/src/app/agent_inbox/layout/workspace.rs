//! Agents is a workspace, aligned with the selected terminal. Leave the
//! computer and terminal list visible. The second column collapses only
//! when there is too little room to read a conversation.
use super::*;

impl Inbox {
    pub(in super::super) fn scene(&self, panel: Rect, scale: f64, theme: &Theme) -> Scene {
        let px = |v: f64| (scale * v).round() as i32;
        let tight = panel.height < px(386.);
        let small = panel.width < px(544.);
        let populated = !self.entries.is_empty()
            || self.drafts.iter().any(|d| !d.editor.field.value.is_empty())
            || !self.query.value.is_empty()
            || self.filter != Filter::All;
        let home = self.detail.is_none() && !self.help && self.composing.is_none();
        let welcome = home
            && !populated
            && panel.width >= px(360.)
            && panel.height >= px(196.)
            && !self
                .hosts
                .iter()
                .any(|h| h.loading.is_some() || h.issue.is_some());
        // Asked for elsewhere, a new task or tab stands alone. The list
        // would arrive a moment later and push the page aside.
        let split = panel.width >= px(701.) && populated && !self.direct();
        let gap = px(if tight {
            8.
        } else if small {
            12.
        } else {
            18.
        });
        let c = theme.chrome;
        let mut g = Geometry::default();
        let mut hits = Vec::new();
        let mut marks = vec![];
        let mut t = Canvas {
            p: Paint {
                scale,
                marks: &mut marks,
            },
            ui: self,
            hits: &mut hits,
            theme,
            small,
            tight,
            brand: if theme.is_dark() {
                [53, 96, 204]
            } else {
                [34, 88, 191]
            },
        };
        // Cover even the corners of a previously split terminal.
        t.p.fill(panel, 0., tint(c.window, 255));
        t.p.fill(panel, 11., tint(c.card, 255));
        let head = px(if tight { 41. } else { 58. });
        let header = rect(panel.x + gap, panel.y, panel.width - 2 * gap, head);
        t.workspace_header(header, split, welcome);
        let y = panel.y + head;
        t.rule(rect(panel.x, y, panel.width, 1));
        let end = panel.x + panel.width;
        let body_h = panel.height - head - px(if tight { 5. } else { 12. });
        let body_y = y + px(if tight { 3. } else { 9. });
        let mut x = panel.x;
        let mut feed = None;
        let mut search = None;
        if split || home && !welcome {
            let w = if split {
                (panel.width * 39 / 100).clamp(px(300.), px(402.))
            } else {
                panel.width
            };
            let pad = px(if tight {
                7.
            } else if split || small {
                12.
            } else {
                18.
            });
            t.small = w < px(530.);
            t.list(rect(x + pad, body_y, w - 2 * pad, body_h), &mut g);
            search = g.field;
            if split {
                x += w;
                t.p.fill(rect(x, y, px(0.5).max(1), panel.height - head), 0., c.rule);
                if !home {
                    feed = Some((g.list, g.line, g.limit));
                    g = Geometry::default();
                }
            }
        }
        if split || !home || welcome {
            let pad = px(if tight {
                7.
            } else if end - x < px(432.) {
                13.
            } else {
                22.
            });
            let width = (end - x - 2 * pad).min(px(960.));
            let content = rect(x + (end - x - width) / 2, body_y, width, body_h);
            t.small = content.width < px(520.);
            if let Some(task) = self.task() {
                t.task(content, &mut g, task);
            } else if let Some(l) = &self.launcher {
                t.launcher(content, &mut g, l);
            } else if self.help {
                t.help(content, &mut g);
            } else if let Some(d) = &self.detail {
                t.detail(content, d, &mut g);
            } else if welcome {
                t.welcome(content);
            } else {
                t.overview(content);
            }
        }
        Scene {
            marks,
            panel,
            feed,
            search,
            field: g.field,
            cursor: g.cursor,
            list: g.list,
            line: g.line.max(1),
            rows: g.rows,
            launch_stops: g.launch_stops,
            limit: g.limit,
            hits,
        }
    }
}

impl Canvas<'_> {
    fn workspace_header(&mut self, r: Rect, split: bool, welcome: bool) {
        use Action::*;
        let scale = self.p.scale;
        let px = |v: f64| (scale * v).round() as i32;
        let c = self.theme.chrome;
        let nested = self.ui.help || self.ui.detail.is_some() || self.ui.composing.is_some();
        let mut left = r.x;
        let h = px(if self.tight { 28. } else { 32. });
        let y = r.y + (r.height - h) / 2;
        let mut right = r.x + r.width - h;
        self.icon(Close, rect(right, y, h, h), Icon::Close);
        right -= px(8.);
        // From elsewhere, the close button already goes where Back would.
        if nested && !self.ui.direct() {
            let w = px(if split { 85. } else { 56. });
            self.button(
                Back,
                rect(left, y, w, h),
                if split { "‹  Agents" } else { "‹  Back" },
                false,
                true,
            );
            left += w + px(10.);
        } else if !self.small {
            self.p.icon(
                rect(left, y, px(20.), h),
                Icon::Agent,
                self.theme.status_label("working"),
            );
            left += px(28.);
        }
        let mut action = |canvas: &mut Self, a, w: f64, s, strong| {
            let w = px(w);
            right -= w;
            canvas.button(a, rect(right, y, w, h), s, strong, true);
            right -= px(8.);
        };
        if self.ui.source.is_some()
            && !welcome
            && !self.ui.help
            && self.ui.composing.is_none()
            && self.ui.launcher.is_none()
            && (!nested || split)
        {
            if self.small {
                action(self, NewTask, 78., "+  Task", true);
            } else {
                action(self, NewTask, 105., "+  New task", true);
            }
            if self.small {
                action(self, NewTab, 76., "Agent tab", false);
            } else {
                action(self, NewTab, 106., "Agent tab", false);
            }
        }
        if !nested && r.width >= px(577.) {
            action(self, Help, 54., "Help", false);
        }
        if !self.ui.help
            && !welcome
            && self.ui.composing.is_none()
            && self.ui.launcher.is_none()
            && r.width >= px(481.)
        {
            right -= h;
            self.icon(Refresh, rect(right, y, h, h), Icon::Refresh);
            right -= px(8.);
        }
        let title = if self.ui.composing.is_some() {
            "New task"
        } else if self.ui.launcher.is_some() {
            "New agent tab"
        } else if self.ui.help {
            "Using agents"
        } else if let Some(d) = &self.ui.detail {
            &d.item.title
        } else {
            "Agents"
        };
        self.text(
            rect(left, r.y, right - left, r.height),
            title,
            Style::Dialog,
            c.label,
        );
    }

    fn welcome(&mut self, r: Rect) {
        let scale = self.p.scale;
        let px = |n: f64| (scale * n).round() as i32;
        let c = self.theme.chrome;
        let accent = self.theme.status_label("working");
        let width = r.width.min(px(526.));
        let x = r.x + (r.width - width) / 2;
        let small = r.height < px(236.);
        let show_hint = width >= px(408.) && r.height >= px(189.);
        let h = px(if show_hint { 70. } else { 44. });
        let header = px(if small { 36. } else { 78. });
        let mut y = r.y + ((r.height - header - 2 * h - px(18.)).max(0) * 2 / 5);
        self.p
            .icon(rect(x, y, px(27.), px(28.)), Icon::Agent, accent);
        self.text(
            rect(x + px(35.), y, width - px(35.), px(28.)),
            "Start a conversation",
            Style::Dialog,
            c.label,
        );
        let Some(source) = &self.ui.source else {
            self.text(
                rect(x, y + px(38.), width, px(26.)),
                "Select a connected terminal to start.",
                Style::Entry,
                c.secondary,
            );
            return;
        };
        if !small {
            let host = if source.route.remote() {
                source.route.name()
            } else {
                "This computer"
            };
            let project = source
                .folder
                .rsplit('/')
                .find(|s| !s.is_empty())
                .unwrap_or("/");
            self.text(
                rect(x + px(35.), y + px(32.), width - px(35.), px(23.)),
                &format!("{host}   ·   {project}"),
                Style::Entry,
                c.secondary,
            );
        }
        y += header;
        for (a, icon, title, hint) in [
            (
                Action::NewTask,
                Icon::Pencil,
                "Ask a question or start a task",
                "Write a request and choose who can edit the files.",
            ),
            (
                Action::NewTab,
                Icon::Prompt,
                "Open an agent terminal",
                "Work interactively with an installed agent.",
            ),
        ] {
            let row = rect(x, y, width, h);
            if row.y + row.height > r.y + r.height {
                break;
            }
            let over = self.ui.hover == Some(a);
            self.p.fill(row, 12., if over { c.tile } else { c.group });
            self.p.icon(rect(x + px(9.), y, px(33.), h), icon, accent);
            self.p.icon(
                rect(x + width - px(35.), y, px(28.), h),
                Icon::Right,
                c.secondary,
            );
            let label = rect(x + px(48.), y, width - px(85.), h);
            self.text(
                if show_hint {
                    rect(label.x, y + px(10.), label.width, px(25.))
                } else {
                    label
                },
                title,
                Style::Heading,
                c.label,
            );
            if show_hint {
                self.text(
                    rect(label.x, y + px(35.), label.width, px(23.)),
                    hint,
                    Style::Message,
                    c.secondary,
                );
            }
            self.hit(a, row);
            y += h + px(10.);
        }
    }

    fn overview(&mut self, r: Rect) {
        let s = self.p.scale;
        let px = |v: f64| (v * s).round() as i32;
        let c = self.theme.chrome;
        let accent = self.theme.status_label("working");
        let selected = self.ui.selection.as_ref().and_then(|k| {
            self.ui
                .entries
                .iter()
                .enumerate()
                .find(|(_, e)| &e.key == k)
        });
        let y = r.y + px(if self.tight { 0. } else { 17. });
        let line = |canvas: &mut Self, off: f64, h: f64, title: &str, style: Style, fg: Rgb| {
            canvas.text(rect(r.x, y + px(off), r.width, px(h)), title, style, fg);
        };
        if let Some((i, e)) = selected {
            line(
                self,
                0.,
                25.,
                &format!("{}  ·  {}", e.name, e.origin(&self.ui.hosts[e.key.host])),
                Style::Note,
                c.secondary,
            );
            line(self, 31., 29., &e.title, Style::Dialog, c.label);
            let mut top = y + px(74.);
            for part in multiline::wrap(
                &e.summary,
                (r.width as f64 / s - 3.).max(10.),
                multiline::width,
            )
            .into_iter()
            .take(10)
            {
                if top + px(78.) > r.y + r.height {
                    break;
                }
                self.text(
                    rect(r.x, top, r.width, px(20.)),
                    &e.summary[part],
                    Style::Entry,
                    c.label,
                );
                top += px(20.);
            }
            let action = match e.activity {
                Activity::Form | Activity::Turn(State::NeedsInput) => "View question",
                Activity::Approval => "Review request",
                Activity::Turn(State::Answered) => "Read result",
                _ => "Open conversation",
            };
            self.button(
                Action::Row(i),
                rect(r.x, top + px(14.), px(158.).min(r.width), px(34.)),
                action,
                true,
                true,
            );
        } else if !self.ui.query.value.is_empty() || self.ui.filter != Filter::All {
            let searching = !self.ui.query.value.is_empty();
            line(
                self,
                0.,
                32.,
                if searching {
                    "No matching conversations"
                } else {
                    "Nothing in this view"
                },
                Style::Dialog,
                c.label,
            );
            self.button(
                if searching {
                    Action::Clear
                } else {
                    Action::Filter(Filter::All)
                },
                rect(r.x, y + px(50.), px(163.), px(33.)),
                if searching {
                    "Clear search"
                } else {
                    "All conversations"
                },
                false,
                true,
            );
        } else {
            line(self, 0., 32., "Work with an agent", Style::Dialog, c.label);
            line(
                self,
                36.,
                24.,
                "Choose a conversation or open a new agent tab.",
                Style::Entry,
                c.secondary,
            );
            if self.ui.source.is_some() {
                self.button(
                    Action::NewTab,
                    rect(r.x, y + px(86.), px(159.), px(33.)),
                    "Open agent tab",
                    true,
                    true,
                );
            } else {
                line(
                    self,
                    68.,
                    22.,
                    "Choose a connected terminal first.",
                    Style::Note,
                    accent,
                );
            }
        }
    }
}

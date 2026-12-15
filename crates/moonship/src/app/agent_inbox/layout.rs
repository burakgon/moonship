mod launcher;
mod task;
mod thread;
mod workspace;
use super::*;
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    multiline,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::{Rgb, Theme},
};
use std::fmt::Write;

pub(super) struct Scene {
    pub marks: Vec<Mark<'static>>,
    pub panel: Rect,
    pub feed: Option<(Rect, i32, f64)>,
    pub search: Option<Rect>,
    pub list: Rect,
    pub line: i32,
    pub limit: f64,
    pub field: Option<Rect>,
    pub cursor: Option<Rect>,
    pub rows: Vec<usize>,
    pub launch_stops: Vec<(Action, Rect)>,
    hits: Vec<(Action, Rect)>,
}
fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect {
        x,
        y,
        width: w.max(0),
        height: h.max(0),
    }
}
impl Scene {
    pub fn hit(&self, x: f64, y: f64) -> Option<Action> {
        self.hits
            .iter()
            .rev()
            .find(|(_, r)| r.contains(x, y))
            .map(|(a, _)| *a)
    }
    pub fn describe(&self, ui: &Inbox) -> String {
        let mut s = format!("agent-inbox {}\n", self.panel);
        if let Some(d) = &ui.detail {
            let _ = writeln!(s, "inbox questions {}", d.item.questions);
            if d.expanded && !d.history.is_empty() {
                let _ = writeln!(s, "inbox earlier {}", d.history.len());
            }
        }
        if let Some(l) = &ui.launcher {
            if l.grants.questions {
                s += "inbox grant questions\n";
            }
            if l.grants.review {
                s += "inbox grant review\n";
            }
            if l.copied {
                s += "inbox command copied\n";
            }
            if l.grants.browser {
                s += "inbox grant browser\n";
            }
            if l.stale {
                s += "inbox stale source\n";
            }
            if l.warning.is_some() {
                s += "inbox launch warning\n";
            }
        }
        if let Some(t) = ui.task() {
            if t.stale {
                s += "inbox stale draft\n";
            }
            if t.keep() {
                s += "inbox task draft\n";
            }
            if t.message.as_ref().is_some_and(|m| m.separate) {
                s += "inbox task separate\n";
            }
            if t.message.as_ref().is_some_and(|m| m.task) {
                s += "inbox task edits\n";
            }
            if t.message.as_ref().is_some_and(|m| m.status().is_some()) {
                s += "inbox task issue\n";
            }
        }
        if ui.notice.is_some() {
            s += "inbox notice\n";
        }
        for &(action, r) in &self.hits {
            let key = match action {
                Action::Provider(at) => {
                    format!("provider {}", ui.task().unwrap().providers[at].agent)
                }
                Action::Pick(i) => format!("pick {i}"),
                Action::Seed(i) => format!("starter {i}"),
                Action::Choose(agent) => format!("choose {}", agent.name()),
                Action::Related(i) => {
                    let e = &ui.entries[i];
                    format!(
                        "related {} {}",
                        ui.hosts[e.key.host].route.name(),
                        e.key.terminal
                    )
                }
                Action::Row(i) => {
                    let e = &ui.entries[i];
                    let _ = writeln!(
                        s,
                        "inbox status {} {} {}",
                        ui.hosts[e.key.host].route.name(),
                        e.key.terminal,
                        e.label()
                    );
                    if e.activity == Activity::Saved {
                        let _ = writeln!(s, "inbox draft {r}");
                    }
                    format!(
                        "row {} {}",
                        ui.hosts[e.key.host].route.name(),
                        e.key.terminal
                    )
                }
                Action::Filter(f) => format!("filter {f:?}").to_lowercase(),
                _ => format!("{action:?}").to_ascii_lowercase(),
            };
            let _ = writeln!(s, "inbox {key} {r}");
        }
        s
    }
}

struct Canvas<'a> {
    p: Paint<'a, 'static>,
    hits: &'a mut Vec<(Action, Rect)>,
    ui: &'a Inbox,
    theme: &'a Theme,
    brand: Rgb,
    small: bool,
    tight: bool,
}

impl Canvas<'_> {
    fn hit(&mut self, a: Action, r: Rect) {
        if r.width > 0 && r.height > 0 {
            self.hits.push((a, r));
        }
    }
    fn icon(&mut self, a: Action, r: Rect, icon: Icon) {
        let c = self.theme.chrome;
        if self.ui.hover == Some(a) {
            self.p.fill(r, 8., c.tile);
        }
        self.p.icon(r, icon, c.secondary);
        self.hit(a, r)
    }
    fn text(&mut self, r: Rect, s: &str, style: Style, color: Rgb) {
        self.p.text(r, s, style, Align::Start, color);
    }
    fn button(&mut self, a: Action, r: Rect, title: &str, strong: bool, enabled: bool) {
        let c = self.theme.chrome;
        let over = enabled && self.ui.hover == Some(a);
        let danger = a == Action::Confirm;
        let bg = if strong && enabled {
            tint(
                if danger { [192, 58, 55] } else { self.brand },
                if over { 220 } else { 255 },
            )
        } else if over {
            c.tile
        } else {
            c.group
        };
        let fg = if !enabled {
            c.secondary
        } else if strong {
            [255; 3]
        } else if a == Action::Cancel {
            self.theme.status_label("error")
        } else {
            c.label
        };
        self.p.fill(r, 8., bg);
        self.p.text(
            self.p.inset(r, 4., 0.),
            title,
            if self.small {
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
    fn rule(&mut self, r: Rect) {
        self.p.fill(
            rect(r.x, r.y, r.width, self.p.px(0.5).max(1)),
            0.,
            self.theme.chrome.rule,
        )
    }
    fn track(&mut self, r: Rect, off: f64, limit: f64) {
        if limit <= 0. || r.height < 15 {
            return;
        }
        let h = r.height as f64;
        let thumb = (h * h / (h + limit))
            .round()
            .max(self.p.px(18.) as f64)
            .min(h) as i32;
        let pos = ((r.height - thumb) as f64 * off.clamp(0., limit) / limit).round() as i32;
        self.p.fill(
            rect(
                r.x + r.width - self.p.px(3.),
                r.y + pos,
                self.p.px(3.),
                thumb,
            ),
            1.5,
            tint(self.theme.chrome.secondary, 92),
        )
    }
    fn search(&mut self, r: Rect, scene: &mut Geometry) {
        let s = self.p.scale;
        let px = |v: f64| (s * v).round() as i32;
        let c = self.theme.chrome;
        self.p.fill(r, 10., c.edge);
        let inner = self.p.inset(r, 1., 1.);
        self.p.fill(inner, 9., tint(c.card, 255));
        self.p.fill(inner, 9., c.group);
        self.p.icon(
            Rect {
                width: px(34.),
                ..r
            },
            Icon::Search,
            c.secondary,
        );
        let input = rect(r.x + px(34.), r.y, r.width - px(66.), r.height);
        let hint = if self.small {
            "Search agents or tasks"
        } else {
            "Search agents, tasks, folders or computers"
        };
        scene.field = Some(input);
        scene.cursor = self.ui.query.paint(
            &mut self.p,
            self.theme,
            input,
            self.ui.detail.is_none() && !self.ui.help && self.ui.composing.is_none(),
            hint,
        );
        self.hit(Action::Search, r);
        if !self.ui.query.value.is_empty() {
            self.icon(
                Action::Clear,
                rect(
                    r.x + r.width - px(31.),
                    r.y + (r.height - px(26.)) / 2,
                    px(26.),
                    px(26.),
                ),
                Icon::Close,
            )
        }
    }
    fn tabs(&mut self, r: Rect) {
        let c = self.theme.chrome;
        let s = self.p.scale;
        let px = |v: f64| (s * v).round() as i32;
        let all = &self.ui.entries;
        let mut x = r.x;
        self.rule(rect(r.x, r.y + r.height - 1, r.width, 1));
        let compact = r.width < px(406.);
        for (i, f) in Filter::ALL.into_iter().enumerate() {
            let n = all
                .iter()
                .filter(|e| f == Filter::All || e.activity.group() == f)
                .count();
            let w = if compact {
                let end = if i == 3 {
                    r.x + r.width
                } else {
                    r.x + r.width * [16, 48, 75, 100][i] / 100
                };
                end - x
            } else {
                px([65., 108., 96., 93.][i])
            };
            let chosen = self.ui.filter == f;
            let a = Action::Filter(f);
            let seg = rect(x, r.y, w, r.height);
            if self.ui.hover == Some(a) {
                self.p.fill(self.p.inset(seg, 2., 5.), 7., c.group);
            }
            let color = if chosen {
                self.theme.status_label("working")
            } else {
                c.secondary
            };
            let label = if compact {
                f.label().to_owned()
            } else {
                format!("{}  {n}", f.label())
            };
            self.p.text(
                seg,
                &label,
                if compact {
                    Style::Caption
                } else {
                    Style::Title
                },
                Align::Center,
                color,
            );
            if chosen {
                self.p.fill(
                    rect(x + px(5.), r.y + r.height - px(2.), w - px(10.), px(2.)),
                    1.,
                    tint(c.status[1], 255),
                );
            }
            self.hit(a, seg);
            x += w;
        }
        if !self.small && r.x + r.width - x > px(134.) {
            let n = self.ui.hosts.iter().filter(|h| h.ready()).count();
            self.p.text(
                rect(x, r.y, r.x + r.width - x - px(4.), r.height),
                &format!("{n} computer{}", if n == 1 { "" } else { "s" }),
                Style::Note,
                Align::End,
                c.secondary,
            );
        }
    }
    fn row(&mut self, r: Rect, i: usize, selected: bool) {
        let c = self.theme.chrome;
        let s = self.p.scale;
        let px = |v: f64| (s * v).round() as i32;
        let e = &self.ui.entries[i];
        let a = Action::Row(i);
        let bg = if selected {
            tint(c.status[1], if self.theme.is_dark() { 37 } else { 20 })
        } else if self.ui.hover == Some(a) {
            c.group
        } else {
            [0; 4]
        };
        let primary = self.theme.status_label(e.activity.color());
        self.p.fill(self.p.inset(r, 1., 2.), 10., bg);
        let x = r.x + px(if self.small { 9. } else { 13. });
        let end = r.x + r.width - px(if self.small { 10. } else { 16. });
        let label = e.label();
        let badge_w = if e.inferred {
            px(100.)
        } else if self.small {
            px(74.)
        } else {
            px(92.)
        };
        let top = (r.height - px(if self.tight { 36. } else { 56. })) / 2 + r.y;
        let left = if self.small {
            x
        } else {
            let badge = rect(x, r.y + (r.height - px(34.)) / 2, px(34.), px(34.));
            self.p.fill(badge, 10., tint(primary, 22));
            self.p.icon(
                badge,
                if e.turn.is_some() {
                    Icon::Agent
                } else {
                    Icon::Prompt
                },
                primary,
            );
            x + px(46.)
        };
        let right = end - badge_w;
        let row = px(18.);
        let tag = rect(right, top, badge_w, row);
        self.p
            .text(tag, &label, Style::Caption, Align::End, primary);
        self.text(
            rect(left, top, right - left - px(6.), row),
            &e.title,
            Style::Heading,
            c.label,
        );
        let host = &self.ui.hosts[e.key.host];
        let mut meta = e.origin(host);
        if !e.name.is_empty() {
            meta = format!("{}  ·  {meta}", e.name);
        }
        if self
            .ui
            .drafts
            .iter()
            .any(|d| d.key == e.key && !d.editor.field.value.is_empty())
        {
            meta = format!("Draft  ·  {meta}");
        }
        if !self.tight {
            self.text(
                rect(left, top + px(19.), end - left, row),
                &e.summary,
                Style::Entry,
                c.label,
            );
        }
        self.text(
            rect(
                left,
                top + px(if self.tight { 18. } else { 38. }),
                end - left,
                row,
            ),
            &meta,
            Style::Note,
            c.secondary,
        );
    }
    fn list(&mut self, r: Rect, g: &mut Geometry) {
        let s = self.p.scale;
        let px = |v: f64| (s * v).round() as i32;
        let c = self.theme.chrome;
        let h = px(if self.tight { 30. } else { 36. });
        let gap = px(if self.tight { 2. } else { 6. });
        self.search(rect(r.x, r.y, r.width, h), g);
        let top = r.y + h + gap;
        let filters = px(if self.tight { 30. } else { 39. });
        self.tabs(rect(r.x, top, r.width, filters));
        let top = top + filters + px(3.);
        let footer = px(if self.tight { 26. } else { 41. });
        let bottom = r.y + r.height - footer;
        let list = rect(r.x, top, r.width, bottom - top);
        let line = px(if self.tight { 53. } else { 76. }).max(1);
        let rows = self.ui.filtered();
        let n = rows.len() as f64;
        let limit = (n * line as f64 - list.height as f64).max(0.);
        let off = self.ui.scroll.clamp(0., limit);
        self.p.marks.push(Mark::Clip(Some(list)));
        if rows.is_empty() {
            let pending = self.ui.hosts.iter().any(|h| h.loading.is_some());
            let (title, hint) = if pending {
                ("Loading conversations…", "")
            } else if !self.ui.query.value.is_empty() {
                (
                    "No matching tasks",
                    "Try another name or clear your search.",
                )
            } else {
                match self.ui.filter {
                    Filter::Needs => ("No questions waiting", "New requests will appear here."),
                    Filter::Active => ("No live agents", "Start an agent tab to work together."),
                    Filter::Results => ("No results yet", "Finished tasks will appear here."),
                    Filter::All => ("No conversations yet", "Ask a question or start a task."),
                }
            };
            let cy = top + list.height / 2;
            let space = list.height > px(96.);
            if space {
                self.p.icon(
                    rect(r.x, cy - px(43.), r.width, px(25.)),
                    Icon::Agent,
                    c.status[1],
                );
            }
            let y = if space { cy - px(12.) } else { cy - px(22.) };
            self.p.text(
                rect(r.x, y, r.width, px(20.)),
                title,
                Style::Heading,
                Align::Center,
                c.label,
            );
            self.p.text(
                rect(r.x, y + px(21.), r.width, px(21.)),
                hint,
                Style::Message,
                Align::Center,
                c.secondary,
            );
        }
        for (at, &i) in rows
            .iter()
            .enumerate()
            .skip((off / line as f64).floor() as usize)
        {
            let y = top + at as i32 * line - off.round() as i32;
            if y >= bottom {
                break;
            }
            let item = rect(list.x, y, list.width - px(4.), line);
            let selected = self
                .ui
                .detail
                .as_ref()
                .map(|d| &d.item.key)
                .or(self.ui.selection.as_ref())
                == Some(&self.ui.entries[i].key)
                && !self.ui.help
                && self.ui.composing.is_none();
            self.row(item, i, selected);
            self.hit(
                Action::Row(i),
                rect(
                    item.x,
                    y.max(top),
                    item.width,
                    (y + line).min(bottom) - y.max(top),
                ),
            );
        }
        self.p.marks.push(Mark::Clip(None));
        self.track(list, off, limit);
        self.rule(rect(r.x, bottom, r.width, 1));
        let issue = self
            .ui
            .hosts
            .iter()
            .filter(|h| h.present)
            .find_map(|h| h.issue);
        let loading = self.ui.hosts.iter().any(|h| h.loading.is_some());
        let prompt = if let Some(note) = &self.ui.notice {
            note
        } else if let Some(note) = issue {
            note
        } else if loading {
            "Loading updates…"
        } else if self.ui.detail.is_some() || self.ui.help || self.ui.composing.is_some() {
            if rows.is_empty() {
                ""
            } else {
                "Select a conversation to open it"
            }
        } else if self.small {
            "↑ ↓  Select       ↵  Open       Esc  Close"
        } else {
            "↑ ↓  Select       ↵  Open       Tab  Filter       Esc  Close"
        };
        let foot = rect(r.x + px(5.), bottom + px(2.), r.width - px(10.), footer);
        self.text(
            foot,
            prompt,
            Style::Note,
            if issue.is_some() {
                self.theme.status_label("error")
            } else {
                c.secondary
            },
        );
        g.list = list;
        g.line = line;
        g.rows = rows;
        g.limit = limit;
    }

    fn footer(&mut self, r: Rect, d: &Detail) {
        use Action::*;
        let ui = self.ui;
        let e = &d.item;
        let s = self.p.scale;
        let px = |v: f64| (v * s).round() as i32;
        let gap = px(if self.small { 5. } else { 9. });
        let valid = ui.current() && ui.sending.is_none();
        let can_reply = ui.can_reply();
        let send = ui.ready_to_send();
        if can_reply && !ui.waiting() {
            let h = px(if self.tight { 29. } else { 34. }).min(r.height);
            let w = px(108.).min((r.width - gap) / 2);
            let y = r.y + (r.height - h) / 2;
            self.button(
                Discard,
                rect(r.x, y, w, h),
                "Discard draft",
                false,
                ui.sending.is_none(),
            );
            self.button(
                CopyDraft,
                rect(r.x + r.width - w, y, w, h),
                "Copy draft",
                true,
                true,
            );
            return;
        }
        let task = d.full.as_ref().is_some_and(|t| t.question.task);
        let stopping = matches!(e.activity, Activity::Turn(State::Stopping));
        let paused = matches!(e.activity, Activity::Turn(State::Paused));
        let queued = matches!(e.activity, Activity::Turn(State::Queued | State::Paused));
        let cancel = d.full.as_ref().is_some_and(|t| t.open()) && !stopping;
        let mut left = r.x;
        let mut right = r.x + r.width;
        let h = px(if self.tight { 29. } else { 34. }).min(r.height);
        let y = r.y + (r.height - h) / 2;
        if d.confirm {
            let full = r.width > px(392.);
            let w = px(86.).min((r.width - gap) / 2);
            self.button(
                Keep,
                rect(right - 2 * w - gap, y, w, h),
                "Keep",
                false,
                true,
            );
            self.button(
                Confirm,
                rect(right - w, y, w, h),
                if queued { "Remove" } else { "Stop task" },
                true,
                valid,
            );
            if full {
                self.text(
                    rect(left, y, r.width - 2 * (w + gap), h),
                    if queued {
                        "Remove this queued message?"
                    } else {
                        "Stop this task and its delegated work?"
                    },
                    Style::Title,
                    self.theme.chrome.label,
                );
            }
            return;
        }
        if can_reply || paused {
            let w = px(if self.small { 85. } else { 117. }).min(r.width / 2);
            right -= w;
            let label = if paused {
                "Resume"
            } else if ui.sending.is_some() {
                "Sending…"
            } else if task && !self.small {
                "Reply to task"
            } else {
                "Send reply"
            };
            self.button(
                if paused { Resume } else { Send },
                rect(right, y, w, h),
                label,
                true,
                if paused { valid } else { send },
            );
            right -= gap;
        }
        if e.alive {
            let w = px(if self.small { 80. } else { 122. }).min(right - left);
            right -= w;
            self.button(
                Visit,
                rect(right, y, w, h),
                if self.small {
                    "Terminal"
                } else {
                    "Open terminal"
                },
                !can_reply && !paused,
                valid,
            );
            right -= gap;
        }
        if e.questions > 0 && e.revision != 0 {
            let w = px(142.).min(right - left);
            self.button(Dismiss, rect(left, y, w, h), "Hide reminder", false, valid);
        } else {
            if cancel {
                let w = px(if self.small { 59. } else { 75. }).min(right - left);
                self.button(
                    Cancel,
                    rect(left, y, w, h),
                    if queued { "Remove" } else { "Stop" },
                    false,
                    valid,
                );
                left += w + gap;
            }
            if d.full.is_some() && right - left >= px(55.) {
                let w = px(62.).min(right - left);
                self.button(Copy, rect(left, y, w, h), "Copy", false, true);
                left += w + gap;
            }
            if e.turn
                .as_ref()
                .is_some_and(|t| ui.hosts[e.key.host].live.contains(&t.question.parent))
                && right - left >= px(94.)
            {
                let w = px(106.).min(right - left);
                self.button(Parent, rect(left, y, w, h), "Go to parent", false, valid);
            }
        }
    }
    fn detail(&mut self, r: Rect, d: &Detail, g: &mut Geometry) {
        let ui = self.ui;
        let s = self.p.scale;
        let px = |v: f64| (v * s).round() as i32;
        let c = self.theme.chrome;
        let e = &d.item;
        let host = &ui.hosts[e.key.host];
        let status = self.theme.status_label(e.activity.color());
        let active = ui.can_reply() && !d.confirm;
        let header = px(if self.tight { 24. } else { 34. });
        let badge = px(if self.small { 84. } else { 98. });
        let mode = if let Some(t) = &e.turn {
            if t.question.task {
                "Task  ·  "
            } else {
                "Ask  ·  "
            }
        } else {
            ""
        };
        let info = format!("{}  ·  {mode}{}", e.name, e.origin(host));
        self.text(
            rect(r.x, r.y, r.width - badge, header),
            &info,
            Style::Note,
            c.secondary,
        );
        self.p.text(
            rect(r.x + r.width - badge, r.y, badge, header),
            &e.label(),
            Style::Title,
            Align::End,
            status,
        );
        let top = self.thread_links(r, d, header);
        let buttons = px(if self.tight { 39. } else { 55. });
        let foot = r.y + r.height - buttons;
        let extra = px(if self.tight { 19. } else { 29. });
        let mut bottom = foot - extra;
        let problem = !ui.current() && host.loading.is_none();
        let has_tip = d.confirm
            || active
            || ui.notice.is_some()
            || problem
            || e.questions > 0
            || d.loading.is_some()
            || ui.sending.is_some();
        if !has_tip {
            bottom = foot;
        }
        if active && let Some(draft) = ui.draft() {
            let h = px(if self.tight {
                45.
            } else if self.small {
                79.
            } else {
                95.
            })
            .min(((bottom - top) / 2).max(px(36.)));
            bottom -= h;
            let field = rect(r.x, bottom, r.width, h);
            self.p.fill(field, 10., tint(c.status[1], 188));
            let inner = self.p.inset(field, 1., 1.);
            self.p.fill(inner, 9., tint(c.card, 255));
            self.p.fill(inner, 9., c.group);
            g.field = Some(inner);
            g.cursor = Some(
                draft
                    .editor
                    .draw(&mut self.p, inner, self.theme, "Write a reply…"),
            );
            self.hit(Action::Answer, field);
            bottom -= px(5.);
        }
        if has_tip {
            let tip = if let Some(t) = &ui.notice {
                t
            } else if active && !ui.waiting() {
                if self.small {
                    "No longer waiting. Draft kept here."
                } else {
                    "This question is no longer waiting here. Your draft has not been sent."
                }
            } else if problem {
                if self.small {
                    "Offline or changed. Go back to review."
                } else {
                    "This item changed or went offline. Go back to review."
                }
            } else if d.loading.is_some() {
                "Loading conversation…"
            } else if ui.sending.is_some() {
                "Waiting for confirmation…"
            } else if d.confirm {
                "Earlier changes may remain."
            } else if active && !ui.reply_target() {
                if host.loading.is_some() {
                    "Checking for changes…"
                } else {
                    "The original terminal is unavailable."
                }
            } else if active && e.turn.as_ref().is_some_and(|t| t.question.task) {
                "Reply continues this task with edits allowed."
            } else if active {
                if self.small {
                    "Advice only  ·  Return to send"
                } else {
                    "Advice only  ·  Return to send  ·  Shift + Return for a new line"
                }
            } else if self.small {
                "Hiding keeps the question open."
            } else {
                "Hiding clears this reminder only. The agent keeps waiting for your answer."
            };
            self.text(
                rect(r.x, foot - extra, r.width, extra),
                tip,
                Style::Note,
                if problem {
                    self.theme.status_label("error")
                } else {
                    c.secondary
                },
            );
        }
        self.footer(rect(r.x, foot, r.width, buttons), d);
        let body = rect(r.x, top, r.width, bottom - top);
        self.rule(body);
        let line = px(if self.tight { 18. } else { 21. }).max(1);
        let width = body.width - px(22.);
        let pieces = d.sections(ui.current());
        let content = d.lines.borrow_mut().update(pieces, width, s);
        let high = content as i32 * line + px(12.);
        let limit = (high - body.height).max(0) as f64;
        let off = d.offset.clamp(0., limit);
        let y = body.y + px(5.) - off.round() as i32;
        self.p.marks.push(Mark::Clip(Some(body)));
        let cache = d.lines.borrow();
        for (index, (text, bold)) in cache
            .lines
            .iter()
            .enumerate()
            .skip((off / line as f64) as usize)
        {
            let at = y + index as i32 * line;
            if at >= bottom {
                break;
            }
            let color = if *bold {
                self.theme.status_label("working")
            } else {
                c.label
            };
            self.text(
                rect(r.x + px(7.), at, width, line),
                text,
                if *bold { Style::Caption } else { Style::Entry },
                color,
            );
        }
        self.p.marks.push(Mark::Clip(None));
        self.track(body, off, limit);
        g.list = body;
        g.line = line;
        g.limit = limit;
    }

    fn help(&mut self, r: Rect, g: &mut Geometry) {
        let c = self.theme.chrome;
        let s = self.p.scale;
        let px = |v: f64| (v * s).round() as i32;
        let items = [
            (
                "Work together in a new tab",
                "Choose Agent tab to use an interactive client with Moonship tools. Choose Other to connect any MCP client.",
            ),
            (
                "Ask for a second opinion",
                "Choose New task and an agent. Ask requests advice. Task allows project edits. Custom programs run with your account permissions.",
            ),
            (
                "Watch for a question",
                "A program can ask while still working. Open its Terminal to answer. Approvals and sign-in stay there.",
            ),
            (
                "Reply to a delegated task",
                "Select a question to see the request and reply here. The result still returns to the agent that started it.",
            ),
            (
                "Connect another tool",
                "In a Terminal run moonship capabilities. Use moonship questions to check optional question hooks.",
            ),
        ];
        let line = px(21.).max(1);
        let mut rows = Vec::new();
        for (head, body) in items {
            rows.push((head, true));
            for range in multiline::wrap(body, (r.width - px(10.)) as f64 / s, multiline::width) {
                rows.push((&body[range], false));
            }
            rows.push(("", false));
        }
        let limit = (rows.len() as i32 * line - r.height).max(0) as f64;
        let off = self.ui.help_scroll.clamp(0., limit);
        self.p.marks.push(Mark::Clip(Some(r)));
        for (idx, (text, bold)) in rows.iter().enumerate() {
            let at = r.y + idx as i32 * line - off.round() as i32;
            self.text(
                rect(r.x, at, r.width - px(10.), line),
                text,
                if *bold { Style::Heading } else { Style::Entry },
                if *bold { c.label } else { c.secondary },
            );
        }
        self.p.marks.push(Mark::Clip(None));
        self.track(r, off, limit);
        g.list = r;
        g.limit = limit;
        g.line = line;
    }
}
#[derive(Default)]
struct Geometry {
    list: Rect,
    line: i32,
    limit: f64,
    field: Option<Rect>,
    cursor: Option<Rect>,
    rows: Vec<usize>,
    launch_stops: Vec<(Action, Rect)>,
}

#[derive(Default)]
pub(super) struct Body {
    size: (i32, u64),
    basis: Vec<(&'static str, String)>,
    lines: Vec<(String, bool)>,
}
impl Body {
    fn update(&mut self, pieces: Vec<(&'static str, &str)>, width: i32, scale: f64) -> usize {
        if self.size != (width, scale.to_bits())
            || !self
                .basis
                .iter()
                .map(|(h, b)| (*h, b.as_str()))
                .eq(pieces.iter().copied())
        {
            self.size = (width, scale.to_bits());
            self.lines.clear();
            self.basis.clear();
            for (heading, body) in pieces {
                if !self.lines.is_empty() {
                    self.lines.push((String::new(), false));
                }
                self.lines.push((heading.to_owned(), true));
                let text = clean(body).replace('\t', "    ");
                for range in multiline::display_lines(&text, (width as f64 / scale - 2.).max(12.)) {
                    self.lines.push((text[range].to_owned(), false));
                }
                self.basis.push((heading, body.to_owned()));
            }
        }
        self.lines.len()
    }
}
impl Detail {
    fn sections(&self, current: bool) -> Vec<(&'static str, &str)> {
        let e = &self.item;
        let mut entries = Vec::new();
        if let Some(t) = self.full.as_ref().or(e.turn.as_ref()) {
            let q = &t.question;
            let answered = !t.answer.trim().is_empty();
            if answered {
                entries.push((
                    match t.state {
                        State::NeedsInput => "Question for you",
                        State::Failed => "What went wrong",
                        State::Cancelled => "Stopped",
                        _ => "Result",
                    },
                    t.answer.as_str(),
                ));
            }
            entries.push((
                if t.number > 1 && t.user {
                    "Your message"
                } else if t.number > 1 {
                    "Latest message"
                } else {
                    "Request"
                },
                q.text.as_str(),
            ));
            if !self.expanded
                && t.number > 1
                && self.full.is_some()
                && let Some(initial) = e.turn.as_ref()
                && !q
                    .text
                    .starts_with(initial.question.text.trim_end_matches('…'))
            {
                entries.push(("Request", initial.question.text.as_str()));
            }
            if self.expanded {
                for earlier in &self.history {
                    if !earlier.answer.trim().is_empty() {
                        entries.push((
                            if matches!(earlier.state, State::Clarified | State::NeedsInput) {
                                "Earlier question"
                            } else {
                                "Earlier response"
                            },
                            earlier.answer.as_str(),
                        ));
                    }
                    entries.push((
                        if earlier.user {
                            "Your earlier message"
                        } else {
                            "Earlier request"
                        },
                        earlier.question.text.as_str(),
                    ));
                }
            }
            if !q.model.is_empty() {
                entries.push(("Model", q.model.as_str()));
            }
            if !q.cwd.is_empty() {
                entries.push(("Project folder", q.cwd.as_str()));
            }
            if t.unread && !t.open() {
                entries.push((
                    "Delivery",
                    "The agent that requested this work can still collect the result.",
                ));
            }
        } else {
            let action = match e.activity {
                Activity::Approval => {
                    "Review the request in the original Terminal. Only you can approve the action."
                }
                Activity::Auth => {
                    "Complete sign-in in the original Terminal. Keep passwords and verification codes there."
                }
                Activity::Form if e.working => {
                    "This agent is still working. Open the Terminal to answer its questions."
                }
                Activity::Form => "Open the original Terminal to answer the agent.",
                Activity::Error => {
                    "Open the Terminal to see the error and decide what to try next."
                }
                Activity::InProgress => "Open this agent’s Terminal to follow the work.",
                _ => "Check the original Terminal for details.",
            };
            entries.push(("Interactive Terminal", e.title.as_str()));
            entries.push(("Next step", action));
            if !e.summary.is_empty() && e.questions == 0 {
                entries.push(("Latest update", e.summary.as_str()));
            }
            if !current && e.questions > 0 {
                entries.push(("Status", "These questions may already have been handled."));
            }
        }
        entries
    }
}

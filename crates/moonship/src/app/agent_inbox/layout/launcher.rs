use super::super::launcher::Launcher;
use super::*;
use crate::agents::Agent;

fn clip(r: Rect, to: Rect) -> Rect {
    let top = r.y.max(to.y);
    rect(
        r.x,
        top,
        r.width,
        (r.y + r.height).min(to.y + to.height) - top,
    )
}
enum Item {
    Copy(String, Style, Rgb),
    Choice(Action, &'static str, bool),
    Toggle(Action, &'static str, Vec<String>, bool),
    Rule,
}

impl Canvas<'_> {
    fn ring(&mut self, target: Action, frame: Rect, l: &Launcher) {
        if l.focus == Some(target) {
            self.p.fill(
                self.p.inset(frame, -2., -2.),
                10.,
                tint(self.theme.status_label("working"), 225),
            );
            self.p.fill(
                self.p.inset(frame, -0.8, -0.8),
                9.,
                tint(self.theme.chrome.card, 255),
            );
        }
    }

    pub(super) fn launcher(&mut self, r: Rect, g: &mut Geometry, l: &Launcher) {
        use Action::*;
        let scale = self.p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let c = self.theme.chrome;
        let accent = self.theme.status_label("working");
        let line = px(19.);
        let compact = r.width < px(495.);
        let warning = l.warning.as_ref();
        let bar_height = px(if self.tight { 43. } else { 57. })
            + if compact || warning.is_some() {
                line
            } else {
                0
            };
        let body = rect(r.x, r.y, r.width, r.height - bar_height);
        let x = r.x + px(3.);
        let width = r.width - px(12.);
        let interactive = !l.stale && !l.busy() && !l.retry();
        let mut rows = Vec::new();
        let mut y = px(2.);
        let wrap = |s: &str, w: i32| {
            multiline::wrap(s, (w as f64 / scale - 4.).max(6.), multiline::width)
                .into_iter()
                .map(|i| s[i].to_string())
                .collect::<Vec<_>>()
        };
        let host = if l.source.route.remote() {
            l.source.route.name()
        } else {
            "This computer"
        };
        let folder = &l.source.folder;
        let leaf = folder.rsplit('/').find(|s| !s.is_empty()).unwrap_or("/");
        rows.push((
            rect(x, y, width, px(23.)),
            Item::Copy(format!("{leaf}   ·   {host}"), Style::Heading, c.label),
        ));
        y += px(23.);
        for s in wrap(folder, width) {
            rows.push((
                rect(x, y, width, line),
                Item::Copy(s, Style::Entry, c.secondary),
            ));
            y += line;
        }
        y += px(14.);
        if l.loaded {
            let count = l.installed.len() + 1;
            let cols = count.min((width / px(115.).max(1)).max(1) as usize);
            let gap = px(6.);
            let h = px(35.);
            let step = (width + gap) / cols as i32;
            for (i, (action, label, on)) in l
                .installed
                .iter()
                .map(|a| (Choose(*a), a.title(), l.chosen == Some(*a)))
                .chain([(Other, "Other", l.chosen.is_none())])
                .enumerate()
            {
                let col = (i % cols) as i32;
                let row = (i / cols) as i32;
                let w = if col + 1 == cols as i32 {
                    width - col * step
                } else {
                    step - gap
                };
                rows.push((
                    rect(x + col * step, y + row * (h + gap), w, h),
                    Item::Choice(action, label, on),
                ));
            }
            y += count.div_ceil(cols) as i32 * (h + gap) + px(7.);
        }
        let command = l.grants.stdio();
        let sections: Vec<(&str, Style, Rgb)> = if !l.loaded {
            if l.busy() {
                vec![("Checking installed agents…", Style::Entry, c.secondary)]
            } else {
                vec![]
            }
        } else if l.chosen.is_none() {
            let intro = if l.installed.is_empty() {
                "No supported app found here. You can still connect a client that supports MCP."
            } else {
                "Connect any client that supports local MCP servers."
            };
            vec![
                (intro, Style::Entry, c.label),
                (
                    "Choose stdio and paste this command. Enter each word after moonship as a separate argument if asked.",
                    Style::Entry,
                    c.secondary,
                ),
                (&command, Style::Code, c.label),
                (
                    "Run the client inside this Moonship terminal. If you save the command, these options apply each time.",
                    Style::Entry,
                    c.secondary,
                ),
            ]
        } else {
            vec![(
                "Find tools, delegate work and check replies. The connection lasts for this tab.",
                Style::Entry,
                c.secondary,
            )]
        };
        for (text, style, color) in sections {
            for s in wrap(text, width) {
                rows.push((rect(x, y, width, line), Item::Copy(s, style, color)));
                y += line;
            }
            y += px(8.);
        }
        if l.loaded {
            let info = match l.chosen {
                Some(Agent::Codex) => {
                    "Codex also sends your prompts to a local hook. Moonship keeps no prompt text."
                }
                Some(Agent::Claude) => {
                    "Report when Claude asks a question. Review and answer in the terminal."
                }
                Some(Agent::Pi) => {
                    "Watch supported question tools in Pi. Review and answer in the terminal."
                }
                Some(Agent::OpenCode) | None => "",
            };
            for (action, label, detail, checked) in [
                (
                    QuestionSwitch,
                    "Show questions in Inbox",
                    info,
                    l.grants.questions,
                ),
                (
                    ReviewSwitch,
                    "Share Git changes",
                    "Read this project’s diffs, recent commits, branches and worktree names. No Git writes.",
                    l.grants.review,
                ),
                (
                    BrowserSwitch,
                    "Share browser tools",
                    "Let the agent read and control this tab’s pages, including signed-in sites. Requires the desktop browser.",
                    l.grants.browser,
                ),
            ] {
                if detail.is_empty() {
                    continue;
                }
                rows.push((rect(x, y, width, 1), Item::Rule));
                let detail = wrap(detail, width - px(57.));
                let height = px(47.) + detail.len() as i32 * line;
                rows.push((
                    rect(x, y, width, height),
                    Item::Toggle(action, label, detail, checked),
                ));
                y += height;
            }
        }
        if let Some(warning) = &l.warning
            && wrap(warning, width).len() > 1
        {
            y += px(4.);
            for s in wrap(warning, width) {
                rows.push((
                    rect(x, y, width, line),
                    Item::Copy(s, Style::Entry, self.theme.status_label("error")),
                ));
                y += line;
            }
        }
        let limit = (y + px(6.) - body.height).max(0) as f64;
        let off = self.ui.help_scroll.clamp(0., limit);
        self.p.marks.push(Mark::Clip(Some(body)));
        for (mut box_, row) in rows {
            let action = match &row {
                Item::Toggle(a, ..) | Item::Choice(a, ..) => Some(*a),
                _ => None,
            };
            if let Some(a) = action {
                g.launch_stops.push((a, box_));
            }
            box_.y += body.y - off.round() as i32;
            let hit = clip(box_, body);
            if hit.height <= 0 {
                continue;
            }
            if let Some(a) = action
                && interactive
            {
                self.ring(a, box_, l);
                self.hit(a, hit);
            }
            match row {
                Item::Copy(s, style, color) => self.text(box_, &s, style, color),
                Item::Rule => self.rule(box_),
                Item::Choice(a, s, on) => {
                    let over = self.ui.hover == Some(a) && interactive;
                    if on {
                        self.p.fill(box_, 8., tint(accent, 153));
                        self.p
                            .fill(self.p.inset(box_, 1., 1.), 7., tint(c.card, 255));
                        self.p
                            .fill(self.p.inset(box_, 1., 1.), 7., tint(accent, 24));
                    } else {
                        self.p.fill(box_, 8., if over { c.tile } else { c.group });
                    }
                    self.p.text(
                        box_,
                        s,
                        Style::Title,
                        Align::Center,
                        if on { accent } else { c.label },
                    );
                }
                Item::Toggle(a, label, lines, on) => {
                    if self.ui.hover == Some(a) && interactive {
                        self.p.fill(box_, 8., c.group);
                    }
                    let text = rect(
                        box_.x + px(3.),
                        box_.y + px(10.),
                        box_.width - px(55.),
                        px(23.),
                    );
                    self.text(text, label, Style::Title, c.label);
                    for (n, s) in lines.into_iter().enumerate() {
                        self.text(
                            rect(
                                text.x,
                                text.y + text.height + n as i32 * line,
                                text.width,
                                line,
                            ),
                            &s,
                            Style::Entry,
                            c.secondary,
                        );
                    }
                    let track = rect(
                        box_.x + box_.width - px(43.),
                        text.y + px(2.),
                        px(36.),
                        px(21.),
                    );
                    self.p.fill(
                        track,
                        11.,
                        if on {
                            tint(self.brand, 255)
                        } else {
                            tint(c.secondary, 131)
                        },
                    );
                    let knob = px(17.).min(track.height - 2);
                    let gap = (track.height - knob) / 2;
                    self.p.fill(
                        rect(
                            track.x + if on { track.width - gap - knob } else { gap },
                            track.y + gap,
                            knob,
                            knob,
                        ),
                        9.,
                        [255; 4],
                    );
                }
            }
        }
        self.p.marks.push(Mark::Clip(None));
        self.track(body, off, limit);
        g.list = body;
        g.line = line;
        g.limit = limit;
        let bar = rect(r.x, body.y + body.height, r.width, bar_height);
        self.rule(bar);
        let h = px(if self.tight { 31. } else { 36. });
        let dy = if compact || warning.is_some() {
            line
        } else {
            0
        };
        let top = bar.y + dy + (bar.height - dy - h) / 2;
        let summary = match (l.grants.questions, l.grants.review, l.grants.browser) {
            (false, false, false) => "No extra access",
            (true, false, false) => "Questions on",
            (false, true, false) => "Git review on",
            (false, false, true) => "Browser on",
            (true, true, false) => "Questions + Git",
            (true, false, true) => "Questions + browser",
            (false, true, true) => "Git + browser",
            (true, true, true) => "All 3 options on",
        };
        if dy > 0 {
            let label = warning
                .cloned()
                .unwrap_or_else(|| format!("{host}   ·   {summary}"));
            self.p.text(
                rect(x, bar.y + px(3.), bar.width - px(6.), line),
                &label,
                Style::Caption,
                Align::Center,
                if warning.is_some() {
                    self.theme.status_label("error")
                } else {
                    c.secondary
                },
            );
        }
        let w = px(if self.small { 148. } else { 186. }).min((bar.width - px(94.)).max(0));
        let primary = rect(bar.x + bar.width - w - px(2.), top, w, h);
        let second = rect(x, top, px(83.), h);
        self.ring(ReloadApps, second, l);
        self.button(ReloadApps, second, "Recheck", false, interactive);
        let (action, title, enabled) = if l.stale {
            (Back, "Back to inbox".to_string(), true)
        } else if l.retry() {
            (StartTab, "Retry".to_string(), l.can_open())
        } else if let Some(agent) = l.chosen {
            (
                StartTab,
                if l.busy() {
                    "Opening…".to_string()
                } else {
                    format!("Open {}", agent.title())
                },
                l.can_open(),
            )
        } else {
            (
                CopyMcp,
                if l.copied {
                    "Copied".into()
                } else {
                    "Copy command".into()
                },
                interactive && l.loaded,
            )
        };
        self.ring(action, primary, l);
        self.button(action, primary, &title, true, enabled);
        if bar.width >= px(495.) {
            let mid = rect(
                second.x + second.width + px(16.),
                top,
                primary.x - second.x - second.width - px(28.),
                h,
            );
            self.p.text(
                mid,
                &format!("{host}   ·   {summary}"),
                Style::Entry,
                Align::End,
                c.secondary,
            );
        }
    }
}

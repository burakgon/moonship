use super::*;
use crate::app::{multiline, workspaces::compact_path};
use std::fmt::Write as _;

fn frequency(minutes: u32) -> &'static str {
    match minutes {
        60 => "Hourly",
        1440 => "Daily",
        10080 => "Weekly",
        _ => "Manual",
    }
}

fn label(bot: &Bot) -> &'static str {
    match bot.status.as_str() {
        "running" => "Running",
        "answered" => "Answered",
        "failed" => "Failed",
        "needs_input" => "Waiting for reply",
        "stopping" => "Stopping…",
        "cancelled" => "Stopped",
        _ => "Ready",
    }
}

fn activity(bot: &Bot) -> Option<&'static str> {
    Some(match bot.status.as_str() {
        "running" | "stopping" => "working",
        "needs_input" => "blocked",
        "failed" => "error",
        "answered" => "done",
        "cancelled" => "stopped",
        _ => return None,
    })
}

impl Scene {
    fn bot_button(&mut self, pages: &Pages, theme: &Theme, r: Rect, button: (&str, &str, Intent), primary: bool) {
        let (key, label, intent) = button;
        let focused = pages.bots.keys.as_ref() == Some(&intent);
        if focused {
            self.tag(&format!("bot-focus {key}"), r);
        }
        let icon = if r.width < self.paint().px(54.) {
            match intent {
                Intent::Manage => Some(Icon::Settings),
                Intent::Terminal => Some(Icon::Prompt),
                Intent::Copy => Some(Icon::Copy),
                Intent::Choose(Picker::Workspace) => Some(Icon::Folder),
                _ => None,
            }
        } else {
            None
        };
        let a = Action::Bot(intent);
        let c = &theme.chrome;
        let busy = pages
            .pending
            .as_ref()
            .is_some_and(|job| !matches!(job.job, Job::Bot(Change::History(_))));
        if !busy {
            self.control(&format!("bot-action {key}"), r, a.clone());
        }
        let mut p = self.paint();
        if focused {
            p.fill(p.inset(r, -2., -2.), 7., tint(theme.accent(), 255));
        }
        p.fill(
            r,
            5.,
            if focused {
                c.tile
            } else if pages.hover.as_ref() == Some(&a) {
                c.focus
            } else if primary {
                tint(theme.accent(), 44)
            } else {
                c.group
            },
        );
        if let Some(icon) = icon {
            p.icon(r, icon, if busy { c.secondary } else { c.label });
            return;
        }
        p.text(
            r,
            label,
            Style::Message,
            Align::Center,
            if busy {
                c.secondary
            } else if primary {
                theme.accent()
            } else {
                c.label
            },
        );
    }

    pub(in super::super) fn bots(&mut self, pages: &Pages, bar: &Bar, theme: &Theme, area: Rect) {
        let state = &pages.bots;
        let scale = self.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let c = &theme.chrome;
        if let Some(form) = &state.form {
            self.bot_form(pages, form, bar, theme, area);
            return;
        }
        let bot = state.bot(bar);
        let wide = area.width >= px(685.);
        if bar.projects.bots.is_empty() {
            if bar.projects.busy() {
                self.empty_state(pages, theme, area, (Icon::Bot, "Loading bots…", "Checking for Ask agents."), None);
            } else if let Some(reason) = &bar.projects.error {
                self.empty_state(
                    pages, theme, area, (Icon::Problem, "Couldn’t load bots", reason),
                    Some(("page retry", "Try again", Action::Retry)),
                );
            } else if bar.projects.agents.is_empty() {
                self.empty_state(
                    pages, theme, area,
                    (Icon::Agent, "Set up an Ask agent",
                        "Install an agent that supports Ask mode on this computer, then refresh to create your first bot."),
                    Some(("page retry", "Check for agents", Action::Retry)),
                );
            } else {
                self.empty_state(
                    pages, theme, area,
                    (Icon::Bot, "Create your first bot",
                        "Save instructions in a workspace and return to the same conversation. Run it yourself or add a schedule later."),
                    Some(("bot-action new", "New bot", Action::Bot(Intent::New))),
                );
            }
            return;
        }
        let mut body = area;
        if wide || bot.is_none() {
            let part = if wide { px(207.).min(area.width / 3) } else { area.width };
            let col = Rect { width: part, ..area };
            let step = px(58.);
            let content = step * bar.projects.bots.len() as i32;
            self.max_scroll = (f64::from(content - col.height) / scale).max(0.);
            let offset = px(pages.scroll.min(self.max_scroll));
            self.marks.push(Mark::Clip(Some(col)));
            let mut y = area.y - offset;
            for bot in &bar.projects.bots {
                let row = rect(area.x, y, col.width, step - px(3.));
                y += step;
                if row.y + row.height <= area.y || row.y >= area.y + area.height {
                    continue;
                }
                let hit = rect(
                    row.x,
                    row.y.max(col.y),
                    row.width,
                    (row.y + row.height).min(col.y + col.height) - row.y.max(col.y),
                );
                let action = Action::Bot(Intent::Select(bot.id.clone()));
                let name = bot.name.replace(char::is_whitespace, "_");
                self.control(&format!("bot-row {name}"), hit, action.clone());
                let state_label = activity(bot);
                let ink = state_label.map_or(theme.accent(), |status| theme.status_label(status));
                if state_label.is_some() {
                    self.tag(&format!("bot-activity {name} {}", bot.status), hit);
                }
                let selected = state.selected.as_ref() == Some(&bot.id);
                let focused = matches!(&state.keys,Some(Intent::Select(id)) if id==&bot.id);
                if focused {
                    self.tag(&format!("bot-focus {name}"), hit);
                }
                let mut p = self.paint();
                if focused || selected {
                    p.fill(row, 6., tint(theme.accent(), if focused { 38 } else { 26 }));
                    p.fill(Rect { width: px(3.), ..row }, 1., tint(theme.accent(), 255));
                } else if pages.hover == Some(action) {
                    p.fill(row, 6., c.group);
                }
                let badge = rect(row.x + px(8.), row.y + (row.height - px(29.)) / 2, px(29.), px(29.));
                p.fill(badge, 8., tint(ink, 32));
                let initials: String = bot.name.split_whitespace()
                    .filter_map(|word| word.chars().find(|c| c.is_alphanumeric()))
                    .take(2).map(|c| c.to_ascii_uppercase()).collect();
                if !initials.is_empty() {
                    p.text(badge, &initials, Style::Heading, Align::Center, ink);
                } else {
                    p.icon(badge, Icon::Bot, ink);
                }
                if state_label.is_some() {
                    let dot = rect(badge.x + px(23.), badge.y + px(23.), px(8.), px(8.));
                    p.fill(p.inset(dot, -1.5, -1.5), 5.5, tint(c.card, 255));
                    p.fill(dot, 4., tint(ink, 255));
                }
                let r = rect(row.x + px(47.), row.y + px(5.), row.width - px(55.), px(22.));
                p.text(r, &bot.name, Style::Title, Align::Start, c.label);
                let workspace = bar
                    .projects
                    .workspaces
                    .iter()
                    .find(|ws| ws.id == bot.workspace)
                    .map_or("", |ws| if ws.root == ws.folder { &ws.project } else { &ws.name });
                let status = if state_label.is_some() { label(bot) } else { frequency(bot.minutes) };
                p.text(
                    Rect { y: r.y + px(20.), ..r },
                    &format!("{status} · {workspace}"),
                    Style::Note,
                    Align::Start,
                    if state_label.is_some() { ink } else { c.secondary },
                );
            }
            self.scrollbar(theme, col, content, offset);
            self.marks.push(Mark::Clip(Some(self.area)));
            if !wide {
                return;
            }
            let mid = col.x + part + px(12.);
            self.paint()
                .fill(rect(mid, area.y, px(0.5).max(1), area.height), 0., c.rule);
            body.x = mid + px(16.);
            body.width = area.x + area.width - body.x;
        }
        let Some(bot) = bot else {
            self.empty_state(
                pages, theme, body,
                (Icon::Bot, "Choose a bot", "View its instructions and conversation, send a message or manage its schedule."),
                Bots::can_create(bar).then_some(("bot-action new", "New bot", Action::Bot(Intent::New))),
            );
            return;
        };
        if state.managing {
            self.manage(pages, theme, bar, bot, body);
            return;
        }
        let top = body.y;
        let x = body.x;
        let right = x + body.width;
        let mut left = x;
        if !wide {
            self.bot_button(
                pages,
                theme,
                rect(x, top, px(52.), px(28.)),
                ("back", "‹ Bots", Intent::Back),
                false,
            );
            left += px(62.);
        }
        let compact = body.width < px(366.);
        let control = px(if compact { 32. } else { 76. });
        let edit = rect(right - control, top, control, px(28.));
        self.bot_button(pages, theme, edit, ("manage", "Manage", Intent::Manage), false);
        let mut end = edit.x - px(6.);
        if bot.terminal != 0 && bar.has_terminal(bot.terminal) {
            end -= control;
            self.bot_button(
                pages,
                theme,
                Rect {
                    x: end,
                    width: control,
                    ..edit
                },
                ("terminal", "Terminal", Intent::Terminal),
                false,
            );
        }
        let title = rect(left, top, end - left - px(6.), px(28.));
        self.tag("bot-title current", title);
        self.paint().text(
            title,
            &bot.name,
            Style::Dialog,
            Align::Start,
            c.label,
        );
        let short = body.height < px(210.);
        let running = matches!(bot.status.as_str(), "running" | "stopping");
        let inline = body.height < px(136.) && bot.status != "needs_input";
        let bottom = body.y + body.height;
        let run_h = px(if short { 28. } else { 30. });
        let run = rect(right - px(90.), bottom - run_h, px(90.), run_h);
        let prompt = if inline {
            rect(x, run.y, body.width - run.width - px(7.), run_h)
        } else {
            let height = px(if body.height > px(324.) {
                78.
            } else if short {
                30.
            } else {
                42.
            });
            rect(x, run.y - height - px(if short { 4. } else { 10. }), body.width, height)
        };
        let y = if short {
            top + px(30.)
        } else {
            let folder = bar
                .projects
                .workspaces
                .iter()
                .find(|ws| ws.id == bot.workspace)
                .map(|ws| bar.abbreviate(&ws.folder))
                .unwrap_or_default();
            self.paint().text(
                rect(x, top + px(33.), body.width, px(20.)),
                &format!("{} · {} · {}", bot.agent, frequency(bot.minutes), folder),
                Style::Note,
                Align::Start,
                c.secondary,
            );
            self.paint()
                .fill(rect(x, top + px(63.), body.width, px(0.5).max(1)), 0., c.rule);
            top + px(73.)
        };
        let history = rect(x, y, body.width, prompt.y - y - px(if short { 3. } else { 12. }));
        let messages = state.messages(bot, bar);
        if history.height > 0 {
            if let Some(messages) = messages {
                self.bot_history(pages, theme, bot, history, messages);
            } else {
                let text = if state.transcript(bot, bar).is_some() {
                    "Refresh to load this conversation."
                } else {
                    "Loading conversation…"
                };
                self.paint()
                    .text(history, text, Style::Message, Align::Center, c.secondary);
            }
        }
        if let Some(message) = &state.message {
            self.control("bot-field message", prompt, Action::Bot(Intent::Message));
            self.editor = Some(prompt);
            self.paint().fill(prompt, 6., c.group);
            let help = if bot.status == "needs_input" {
                "Reply to the question"
            } else {
                "Message, or run the saved instructions"
            };
            let focused = state.keys.is_none();
            let cursor = message.draw_focused(&mut self.paint(), prompt, theme, help, focused);
            if focused {
                self.cursor = Some(cursor);
            }
            self.marks.push(Mark::Clip(Some(self.area)));
        }
        if !running && state.can_run(bot, bar) {
            if state.needs_review(bot) {
                self.bot_button(pages, theme, run, ("review", "Review", Intent::Review), false);
            } else {
                self.bot_button(
                    pages,
                    theme,
                    run,
                    (
                        "run",
                        if bot.status == "needs_input" {
                            "Reply"
                        } else {
                            "Run bot"
                        },
                        Intent::Run,
                    ),
                    true,
                );
            }
        }
        let mut left = run.x - px(6.);
        if let Some(turn) = &bot.turn
            && matches!(bot.status.as_str(), "running" | "needs_input")
        {
            let rect = if running {
                run
            } else {
                Rect {
                    x: left - run.width,
                    ..run
                }
            };
            self.bot_button(
                pages,
                theme,
                rect,
                (
                    "stop",
                    if running { "Stop" } else { "Dismiss" },
                    Intent::Stop(turn.clone()),
                ),
                false,
            );
            left = rect.x - px(6.);
        }
        if inline {
            return;
        }
        if messages.is_some_and(|m| !m.is_empty()) && left - x > px(122.) {
            let width = if left - x > px(215.) { run.width } else { px(32.) };
            left -= width;
            self.bot_button(
                pages,
                theme,
                Rect { x: left, width, ..run },
                ("copy", "Copy last", Intent::Copy),
                false,
            );
            left -= px(6.);
        }
        self.paint().text(
            rect(x, run.y, left - x, run.height),
            label(bot),
            Style::Message,
            Align::Start,
            activity(bot).map_or(c.secondary, |status| theme.status_label(status)),
        );
    }

    fn bot_history(&mut self, pages: &Pages, theme: &Theme, bot: &Bot, area: Rect, history: &[Message]) {
        let state = &pages.bots;
        let scale = self.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let c = &theme.chrome;
        let step = px(21.);
        let width = (f64::from(area.width) / scale - 8.).max(1.);
        let mut preview = state.preview.borrow_mut();
        let instructions = history.is_empty() || state.show_instructions;
        if instructions && preview.text != bot.instructions {
            *preview = Message {
                text: bot.instructions.clone(),
                ..Message::default()
            };
        }
        let messages = history.iter().chain(instructions.then_some(&*preview));
        let height = messages
            .clone()
            .map(|m| px(39.) + px(m.layout(width).height()))
            .sum::<i32>();
        let max = f64::from((height - area.height).max(0)) / scale;
        self.history = Some((area, max));
        let _ = writeln!(self.description, "bot-history {area}");
        let offset = px(max - state.history_scroll.min(max));
        let mut start = area.y - offset;
        self.marks.push(Mark::Clip(Some(area)));
        for (index, message) in messages.enumerate() {
            if start >= area.y + area.height {
                break;
            }
            let r = rect(area.x, start, area.width, step);
            let layout = message.layout(width);
            start += px(39.) + px(layout.height());
            if start <= area.y {
                continue;
            }
            let (role, name) = if message.assistant {
                ("assistant", bot.name.as_str())
            } else if index == history.len() {
                (
                    "instructions",
                    if state.show_instructions {
                        "Updated instructions"
                    } else {
                        "Instructions"
                    },
                )
            } else {
                ("user", "You")
            };
            let _ = writeln!(self.description, "bot-message {role} {r}");
            if r.y + step > area.y {
                let mut label = r;
                if index < history.len() && r.y >= area.y && r.y + px(24.) <= area.y + area.height
                    && let Some(transcript) = &state.history
                {
                    let button = rect(area.x + area.width - px(30.), r.y, px(24.), px(24.));
                    label.width = (button.x - label.x).max(0);
                    let intent = Intent::CopyMessage(transcript.version.clone(), index);
                    let focused = state.keys.as_ref() == Some(&intent);
                    let a = Action::Bot(intent);
                    let hover = pages.hover.as_ref() == Some(&a);
                    self.control(&format!("bot-copy-message {index}"), button, a);
                    let mut p = self.paint();
                    if focused || hover {
                        p.fill(button, 5., c.group);
                    }
                    p.icon(button, Icon::Copy, if focused || hover { theme.accent() } else { c.secondary });
                }
                self.paint().text(
                    label,
                    name,
                    Style::Title,
                    Align::Start,
                    if message.assistant { theme.accent() } else { c.secondary },
                );
            }
            let top = r.y + px(24.);
            let first = layout.ends.partition_point(|&end| top + px(end) <= area.y);
            let mut y = if first == 0 { top } else { top + px(layout.ends[first - 1]) };
            for (i, line) in layout.rows.iter().enumerate().skip(first) {
                if y >= area.y + area.height {
                    break;
                }
                let end = top + px(layout.ends[i]);
                let row = rect(area.x, y, area.width - px(8.), end - y);
                if line.kind != reading::Kind::Text && line.first {
                    let _ = writeln!(self.description, "bot-content {:?} {row} {}", line.kind, line.source);
                }
                line.paint(&mut self.paint(), row, theme);
                y = end;
            }
        }
        self.scrollbar(theme, area, height, offset);
        self.marks.push(Mark::Clip(Some(self.area)));
    }
}

impl Scene {
    fn bot_form(&mut self, pages: &Pages, form: &Form, bar: &Bar, theme: &Theme, area: Rect) {
        let scale = self.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let c = &theme.chrome;
        let width = area.width.min(px(598.));
        let x = area.x + (area.width - width) / 2;
        let y = area.y + ((area.height - px(482.)).max(0) / 4);
        let short = area.height < px(350.);
        let bottom = (area.y + area.height).min(y + px(482.));
        let label = if form.editing.is_some() { "Edit bot" } else { "New bot" };
        let tiny = area.height < px(166.);
        let workspace = if tiny {
            rect(x, y, px(28.), px(26.))
        } else {
            rect(x + px(94.), y, width - px(94.), px(28.))
        };
        let path = bar.projects.workspaces.iter().find(|w| w.id == form.workspace).map(|w| {
            compact_path(&bar.abbreviate(&w.folder), workspace.width - px(36.), scale)
        });
        if !tiny {
            self.paint().text(
                rect(x, y, px(92.), px(28.)),
                label,
                Style::Dialog,
                Align::Start,
                c.label,
            );
        }
        if form.editing.is_none() {
            let caption = format!("{}  ▾", path.as_deref().unwrap_or("Choose workspace"));
            self.bot_button(
                pages,
                theme,
                workspace,
                ("workspace", &caption, Intent::Choose(Picker::Workspace)),
                path.is_none(),
            );
        } else if !tiny {
            self.paint().text(
                workspace,
                path.as_deref().unwrap_or("Workspace unavailable"),
                Style::Message,
                Align::End,
                c.secondary,
            );
        }
        let row = rect(
            x,
            y + px(if tiny {
                0.
            } else if short {
                35.
            } else {
                61.
            }),
            width,
            px(if tiny { 26. } else { 34. }),
        );
        let agent = Rect {
            x: x + width - width / 3,
            width: width / 3,
            ..row
        };
        let name_x = if tiny && form.editing.is_none() { x + px(34.) } else { x };
        let name = Rect {
            x: name_x,
            width: agent.x - name_x - px(12.),
            ..row
        };
        if !short {
            for (r, title) in [(name, "Name"), (agent, "Ask agent")] {
                self.paint().text(
                    Rect {
                        y: r.y - px(24.),
                        height: px(22.),
                        ..r
                    },
                    title,
                    Style::Title,
                    Align::Start,
                    c.secondary,
                );
            }
        }
        self.control("bot-field name", name, Action::Bot(Intent::Name));
        let text = self.paint().inset(name, 10., 0.);
        self.name = Some(text);
        let editing = pages.bots.keys.is_none() && form.choosing.is_none();
        let focused = editing && form.focus == Intent::Name;
        self.paint().fill(name, 5., if focused { c.tile } else { c.group });
        self.cursor = form
            .name
            .paint(&mut self.paint(), theme, text, focused, "Name this bot");
        self.bot_button(
            pages,
            theme,
            agent,
            ("agent", &format!("{}  ▾", form.agent), Intent::Choose(Picker::Agent)),
            false,
        );
        if let Some(picker) = form.choosing {
            let top = agent.y + agent.height + px(10.);
            let list = rect(x, top, width, bottom - top);
            let step = px(36.);
            let count = picker.count(bar);
            let content = step * count as i32;
            self.max_scroll = (f64::from(content - list.height) / scale).max(0.);
            let offset = px(pages.scroll.min(self.max_scroll));
            self.marks.push(Mark::Clip(Some(list)));
            for i in 0..count {
                let row = rect(x, top + i as i32 * step - offset, width - px(5.), step - px(3.));
                let y = row.y.max(top);
                let h = (row.y + row.height).min(bottom) - y;
                if h <= 0 {
                    continue;
                }
                let hit = Rect { y, height: h, ..row };
                let key = picker.key(bar, i);
                let room = (row.width - px(66.)).max(0);
                let (tag, icon, label, path) = match picker {
                    Picker::Agent => (format!("agent-{key}"), Icon::Agent, key, None),
                    Picker::Workspace => {
                        let ws = &bar.projects.workspaces[i];
                        let icon = if ws.git { Icon::Branch } else { Icon::Folder };
                        let path = bar.abbreviate(&ws.folder);
                        (format!("workspace-{}", ws.name.replace(char::is_whitespace, "_")), icon, ws.name.as_str(), Some(path))
                    }
                };
                let intent = Intent::Pick(picker, key.to_owned());
                let chosen = key == picker.selected(form);
                let focused = pages.bots.keys.as_ref() == Some(&intent);
                let action = Action::Bot(intent);
                let hover = pages.hover.as_ref() == Some(&action);
                if focused {
                    self.tag(&format!("bot-focus {tag}"), hit);
                }
                self.control(&format!("bot-action {tag}"), hit, action);
                let mut p = self.paint();
                if chosen || focused {
                    p.fill(row, 6., tint(theme.accent(), if focused { 62 } else { 40 }));
                } else if hover {
                    p.fill(row, 6., c.focus);
                }
                let ink = if chosen || focused { theme.accent() } else { c.label };
                p.icon(rect(x + px(7.), row.y, px(22.), row.height), icon, ink);
                let left = x + px(36.);
                if let Some(path) = path {
                    if room >= px(245.) {
                        let title = (room / 2).min(px(205.));
                        p.text(rect(left, row.y, title - px(16.), row.height), label, Style::Title, Align::Start, ink);
                        let path = compact_path(&path, room - title, scale);
                        p.text(rect(left + title, row.y, room - title, row.height), &path, Style::Message, Align::End, c.secondary);
                    } else {
                        p.text(rect(left, row.y, room, row.height), &compact_path(&path, room, scale), Style::Message, Align::Start, ink);
                    }
                } else {
                    p.text(rect(left, row.y, room, row.height), label, Style::Message, Align::Start, ink);
                }
                if chosen {
                    p.icon(rect(left + room + px(5.), row.y, px(22.), row.height), Icon::Complete, ink);
                }
            }
            self.scrollbar(theme, list, content, offset);
            self.marks.push(Mark::Clip(Some(self.area)));
            return;
        }
        let height = px(if tiny { 26. } else { 31. });
        let save = rect(x + width - px(96.), bottom - height, px(96.), height);
        let cancel = Rect {
            x: save.x - px(88.),
            width: px(80.),
            ..save
        };
        let hint_height = px(if short { 0. } else { 51. });
        let top = row.y
            + row.height
            + px(if tiny {
                4.
            } else if short {
                8.
            } else {
                42.
            });
        let field = rect(
            x,
            top,
            width,
            save.y - top - hint_height - px(if tiny { 4. } else { 10. }),
        );
        if !short {
            self.paint().text(
                rect(x, top - px(29.), width, px(26.)),
                "Instructions",
                Style::Title,
                Align::Start,
                c.secondary,
            );
            let hint = if form.editing.is_some() {
                "Saving changes pauses the schedule. Changing the agent starts a new conversation."
            } else {
                "Runs in Ask mode on this computer. Custom programs use your account permissions."
            };
            let lines = multiline::wrap(hint, f64::from(width) / scale, multiline::width);
            for (i, range) in lines.iter().take(2).enumerate() {
                self.paint().text(
                    rect(x, field.y + field.height + px(8. + 18. * i as f64), width, px(18.)),
                    &hint[range.clone()],
                    Style::Note,
                    Align::Start,
                    c.secondary,
                );
            }
        }
        self.control("bot-field instructions", field, Action::Bot(Intent::Instructions));
        self.editor = Some(field);
        let focused = editing && form.focus == Intent::Instructions;
        self.paint().fill(field, 6., if focused { c.tile } else { c.group });
        let cursor =
            form.instructions
                .draw_focused(&mut self.paint(), field, theme, "What should this bot do?", focused);
        if focused {
            self.cursor = Some(cursor);
        }
        self.marks.push(Mark::Clip(Some(self.area)));
        self.bot_button(pages, theme, cancel, ("cancel", "Cancel", Intent::Cancel), false);
        self.bot_button(pages, theme, save, ("save", "Save bot", Intent::Save), true);
    }
}

impl Scene {
    fn manage(&mut self, pages: &Pages, theme: &Theme, bar: &Bar, bot: &Bot, area: Rect) {
        let scale = self.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let c = &theme.chrome;
        let x = area.x;
        let w = area.width;
        let top = area.y;
        let compact = area.height < px(310.);
        let tiny = area.height < px(226.);
        let can_schedule = pages.bots.can_run(bot, bar);
        let confirm_enabled = pages
            .bots
            .confirming
            .as_ref()
            .is_some_and(|(expected, choice)| expected == bot && (choice == &Intent::Remove || can_schedule));
        let height = px(if tiny { 26. } else { 30. });
        if tiny && let Some((expected, action)) = &pages.bots.confirming {
            let (title, text, button) = match action {
                Intent::Schedule(n) => (
                    format!("Run {} {}?", expected.name, frequency(*n).to_lowercase()),
                    "Runs as you. May run once on wake or restart.",
                    "Schedule",
                ),
                _ => (
                    format!("Remove {}?", expected.name),
                    "Deletes the saved chat and schedule. The terminal stays open.",
                    "Remove bot",
                ),
            };
            self.paint()
                .text(rect(x, top, w, px(20.)), &title, Style::Title, Align::Start, c.label);
            let y = top + area.height - height;
            for (i, line) in multiline::wrap(text, (f64::from(w) / scale - 6.).max(1.), multiline::width)
                .into_iter()
                .enumerate()
            {
                let at = top + px(21. + 18. * i as f64);
                if at + px(18.) <= y {
                    self.paint().text(
                        rect(x, at, w, px(18.)),
                        &text[line],
                        Style::Message,
                        Align::Start,
                        c.secondary,
                    );
                }
            }
            self.bot_button(
                pages,
                theme,
                rect(x, y, px(84.), height),
                ("cancel", "Cancel", Intent::Cancel),
                false,
            );
            if !confirm_enabled {
                return;
            }
            self.bot_button(
                pages,
                theme,
                rect(x + px(94.), y, px(112.), height),
                ("confirm", button, Intent::Confirm),
                true,
            );
            return;
        }
        let label = rect(x, top, w - px(84.), height);
        self.paint()
            .text(label, &bot.name, Style::Dialog, Align::Start, c.label);
        let close = rect(x + w - px(74.), top, px(74.), height);
        self.bot_button(pages, theme, close, ("done", "Done", Intent::Done), false);
        let folder = bar
            .projects
            .workspaces
            .iter()
            .find(|ws| ws.id == bot.workspace)
            .map(|ws| bar.abbreviate(&ws.folder))
            .unwrap_or_default();
        if !tiny {
            self.paint().text(
                rect(x, top + px(31.), w, px(22.)),
                &format!("{} · {folder}", bot.agent),
                Style::Message,
                Align::Start,
                c.secondary,
            );
        }
        let mut y = top
            + px(if tiny {
                30.
            } else if compact {
                58.
            } else {
                77.
            });
        let paragraph = |scene: &mut Scene, at: i32, text: &str| {
            let mut y = at;
            for line in multiline::wrap(text, (f64::from(w) / scale - 6.).max(1.), multiline::width) {
                scene.paint().text(
                    rect(x, y, w, px(20.)),
                    &text[line],
                    Style::Message,
                    Align::Start,
                    c.secondary,
                );
                y += px(20.);
            }
            y
        };
        if let Some((expected, action)) = &pages.bots.confirming {
            let (title, message, button) = match action {
                Intent::Schedule(n) => (
                    format!("Run {} {}?", expected.name, frequency(*n).to_lowercase()),
                    "Runs on this computer even with the window closed. After sleep or restart, one late run may start. Custom programs run as you.",
                    "Schedule",
                ),
                _ => (
                    format!("Remove {}?", expected.name),
                    "This deletes the bot, its schedule and its saved conversation. Existing terminals and their Ask history stay open.",
                    "Remove bot",
                ),
            };
            self.paint()
                .text(rect(x, y, w, px(27.)), &title, Style::Title, Align::Start, c.label);
            y = paragraph(self, y + px(32.), message) + px(12.);
            self.bot_button(
                pages,
                theme,
                rect(x, y, px(84.), px(32.)),
                ("cancel", "Cancel", Intent::Cancel),
                false,
            );
            if !confirm_enabled {
                return;
            }
            self.bot_button(
                pages,
                theme,
                rect(x + px(94.), y, px(112.), px(32.)),
                ("confirm", button, Intent::Confirm),
                true,
            );
            return;
        }
        let frequency_label = if bot.minutes == 0 {
            "Schedule".into()
        } else {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            let minutes = bot.next.saturating_sub(now).div_ceil(60);
            let next = if minutes == 0 {
                "Due now".into()
            } else if minutes < 60 {
                format!("Next in {minutes} min")
            } else {
                format!("Next in {}h {}m", minutes / 60, minutes % 60)
            };
            format!("Schedule · {next}")
        };
        if area.height >= px(122.) {
            self.paint().text(
                rect(x, y, w, px(25.)),
                &frequency_label,
                Style::Title,
                Align::Start,
                c.label,
            );
            y += px(if tiny { 25. } else { 30. });
        }
        let gap = px(4.);
        let size = ((w + gap) / 4 - gap).min(px(115.));
        for (index, n) in [0, 60, 1440, 10080].into_iter().enumerate() {
            let label = frequency(n);
            let r = rect(x + index as i32 * (size + gap), y, size, height);
            if n == 0 || can_schedule {
                self.bot_button(
                    pages,
                    theme,
                    r,
                    (&label.to_ascii_lowercase(), label, Intent::Schedule(n)),
                    bot.minutes == n,
                );
            } else {
                self.paint().text(r, label, Style::Message, Align::Center, c.secondary);
            }
        }
        y += height + px(if tiny { 4. } else { 10. });
        if !tiny || area.height >= px(196.) {
            let hint = if can_schedule {
                "May run once on wake or restart. Select Manual to pause."
            } else if pages.bots.transcript(bot, bar).is_some() {
                "Refresh the conversation to enable scheduling."
            } else {
                "Loading conversation…"
            };
            y = paragraph(self, y, hint) + px(if compact { 8. } else { 28. });
        }
        // A schedule change replaces the bot revision. Wait for its new
        // settings before offering actions that capture that revision.
        let reason = if bar.projects.busy() {
            Some("Updating bot settings…")
        } else if bar.projects.error.is_some() {
            Some("Refresh Bots to edit or remove this bot.")
        } else if matches!(bot.status.as_str(), "running" | "needs_input" | "stopping") {
            Some("Finish or stop this run to edit or remove the bot.")
        } else {
            None
        };
        if let Some(reason) = reason {
            self.paint()
                .text(rect(x, y, w, height), reason, Style::Message, Align::Start, c.secondary);
        } else {
            self.bot_button(
                pages,
                theme,
                rect(x, y, px(104.), height),
                ("edit", "Edit bot", Intent::Edit),
                false,
            );
            self.bot_button(
                pages,
                theme,
                rect(x + px(115.), y, px(110.), height),
                ("remove", "Remove bot", Intent::Remove),
                false,
            );
        }
    }
}

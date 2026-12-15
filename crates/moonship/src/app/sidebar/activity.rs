//! Local and connected computers share a tab summary. A terminal title is
//! only a title. Its status, question and agent come from reported facts.
use super::*;
use crate::app::card::Paint;
use crate::app::projects::{cells, project_name};

#[derive(PartialEq, Eq)]
pub(super) struct TabSummary {
    pub id: u32,
    pub title: String,
    pub agent: String,
    pub detail: String,
    status: Option<usize>,
    inferred: bool,
    browser: bool,
}

impl Bar {
    pub(crate) fn has_project_chats(&self) -> bool {
        self.inbox_revision() != 0
            && self.project_mode()
            && self
                .facts
                .values()
                .any(|f| f.conversation && self.parent(f.id).is_none())
    }

    pub(crate) fn set_chat_summary(&mut self, index: &[crate::consult::Turn]) -> bool {
        let revision = self.inbox_revision();
        if self.chat_revision == Some(revision) {
            return false;
        }
        self.chat_revision = Some(revision);
        self.chat_questions.clear();
        let line = |text: &str| {
            crate::app::text_field::visible(text.lines().map(str::trim).find(|s| !s.is_empty()).unwrap_or_default())
                .chars()
                .take(120)
                .collect::<String>()
        };
        for t in index {
            let id = t.terminal;
            if !self.conversation(id) || self.parent(id).is_some() || !self.has_terminal(id) {
                continue;
            }
            let title = line(&t.question.text);
            if !title.is_empty() {
                self.chat_titles.entry(id).or_insert(title);
            }
            if t.state == crate::consult::State::NeedsInput {
                let question = line(&t.answer);
                if !question.is_empty() {
                    self.chat_questions.entry(id).or_insert(question);
                }
            }
        }
        self.measured = false;
        true
    }

    pub(crate) fn chat_question(&self, id: u32) -> Option<&str> {
        if self.chat_revision != Some(self.inbox_revision())
            || !self.terminal_facts(id).is_some_and(|f| {
                f.conversation
                    && f.exited.is_none()
                    && f.attention_status() == "blocked"
                    && !matches!(f.attention_kind(), "permission" | "auth")
            })
        {
            return None;
        }
        self.chat_questions.get(&id).map(String::as_str)
    }

    /// Keep the same order as the workspace strip, even if a layout
    /// arrives before the updated list of projects.
    pub(super) fn workspace_tabs(&self) -> Vec<Vec<u32>> {
        let mut groups = vec![Vec::new(); self.projects.workspaces.len()];
        for id in self.ids() {
            let host = self.browsers.anchor(id).unwrap_or(id);
            let root = self.sidebar.helpers.root(host);
            if let Some(index) = self.projects.workspace_index(root) {
                groups[index].push(id);
            }
        }
        groups
    }

    pub(super) fn expandable(&self, tabs: &[u32]) -> bool {
        tabs.len() > 1
            || tabs
                .first()
                .is_some_and(|&id| self.status(id).is_some() || self.conversation(id))
    }

    pub(super) fn tab_summary(&self, id: u32) -> TabSummary {
        let mut tab = TabSummary {
            id,
            title: self.pane_title(id).into_owned(),
            status: self.status(id),
            inferred: self.guessed(id),
            browser: self.browsers.anchor(id).is_some(),
            agent: String::new(),
            detail: String::new(),
        };
        let Some(f) = self
            .facts
            .get(&id)
            .filter(|_| tab.status.is_some() || self.conversation(id))
        else {
            return tab;
        };
        let app = match f.app.as_str() {
            "agy" | "antigravity" => "Antigravity",
            "claude" => "Claude",
            "" if f.conversation => "Chat",
            "" => "Agent",
            name => crate::agents::Agent::named(name).map_or(name, |a| a.title()),
        };
        let state = match (f.attention_status(), f.attention_kind()) {
            _ if f.exited.is_some() => "Exited",
            ("working", _) => "Running",
            ("blocked", "auth") => "Sign in",
            ("blocked", "permission") => "Needs approval",
            ("blocked", _) => "Needs input",
            ("error", _) => "Error",
            ("done", _) => "Done",
            _ => "Idle",
        };
        if !tab.title.eq_ignore_ascii_case(app) {
            tab.agent = app.to_owned();
        }
        let message = self
            .chat_question(id)
            .unwrap_or_else(|| self.message(id))
            .lines()
            .next()
            .unwrap_or_default()
            .trim();
        tab.detail = if tab.inferred {
            format!("Inferred · {state}")
        } else if message.is_empty() || message == tab.title || f.exited.is_some() {
            state.to_owned()
        } else {
            message.to_owned()
        };
        tab
    }
}

pub(super) fn status_icon(
    status: Option<usize>,
    inferred: bool,
    browser: bool,
    step: u8,
    theme: &Theme,
) -> (Icon, Rgb) {
    let c = &theme.chrome;
    if browser {
        return (Icon::Browser, theme.accent());
    }
    match status {
        Some(_) if inferred => (Icon::Agent, c.secondary),
        Some(1) => (Icon::Spinner(step), theme.accent()),
        Some(2) => (Icon::Question, c.status[2]),
        Some(3) => (Icon::Complete, c.status[3]),
        Some(4) => (Icon::Problem, c.status[4]),
        Some(_) => (Icon::Agent, c.secondary),
        None => (Icon::Prompt, c.secondary),
    }
}

impl TabSummary {
    pub fn height(&self) -> f64 {
        if self.detail.is_empty() { 25. } else { 41. }
    }

    pub fn tip(&self) -> String {
        [self.title.as_str(), &self.agent, &self.detail]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    }

    pub fn draw(&self, r: Rect, theme: &Theme, p: &mut Paint<'_, '_>, selected: bool, hover: bool, spin: u8) {
        let c = &theme.chrome;
        let scale = p.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let full = !self.detail.is_empty();
        let slot = Rect {
            x: r.x + px(13.),
            width: px(23.),
            height: if full { px(23.) } else { r.height },
            ..r
        };
        let title = Rect {
            x: slot.x + slot.width + px(1.),
            width: r.width - px(44.),
            ..slot
        };
        if selected || hover {
            p.fill(p.inset(r, 2., 0.), 5., if selected { c.focus } else { c.tile });
        }
        let (icon, ink) = status_icon(self.status, self.inferred, self.browser, spin, theme);
        p.icon(slot, icon, ink);
        let mut room = title;
        if !self.agent.is_empty() && title.width >= px(125.) {
            let width = px((self.agent.chars().count() as f64 * 6.25 + 5.).clamp(28., 76.)).min(title.width / 3);
            p.text(
                Rect {
                    x: title.x + title.width - width,
                    width,
                    ..title
                },
                &self.agent,
                Style::Note,
                Align::End,
                c.secondary,
            );
            room.width -= width + px(5.);
        }
        p.text(
            room,
            &self.title,
            Style::Entry,
            Align::Start,
            if full || selected || hover {
                c.label
            } else {
                c.secondary
            },
        );
        if full {
            let color = match (self.status, theme.is_dark()) {
                (Some(2), true) => [255, 186, 93],
                (Some(2), false) => [152, 77, 0],
                (Some(4), true) => [255, 135, 130],
                (Some(4), false) => [179, 39, 33],
                _ => c.secondary,
            };
            p.text(
                Rect {
                    y: r.y + px(20.),
                    height: px(17.),
                    ..title
                },
                &self.detail,
                Style::Note,
                Align::Start,
                color,
            );
        }
    }
}

/// A plain project still takes a single row. Share the row with its
/// checked-out branch when the name and a useful suffix both fit.
pub(super) fn project_caption(
    p: &mut Paint<'_, '_>,
    mut area: Rect,
    (name, shared): (&str, usize),
    branch: &str,
    style: Style,
    ink: Rgb,
    secondary: Rgb,
) {
    if !branch.is_empty() && branch != name {
        let gap = p.px(8.);
        let available = area.width - p.px(7.8 * cells(name) as f64 + 5.) - gap;
        if available >= p.px(43.) {
            let needed = p.px(6.1 * cells(branch) as f64 + 5.);
            let width = needed.min(available);
            let at = area.x + area.width - width;
            let text = if needed > available
                && let Some((_, tail)) = branch.rsplit_once('/')
            {
                Cow::Owned(format!("…/{tail}"))
            } else {
                Cow::Borrowed(branch)
            };
            p.text(Rect { x: at, width, ..area }, &text, Style::Note, Align::End, secondary);
            area.width -= width + gap;
        }
    }
    let room = ((area.width as f64 / p.scale - 5.) / 7.8) as usize;
    p.text(area, &project_name(name, shared, room), style, Align::Start, ink)
}

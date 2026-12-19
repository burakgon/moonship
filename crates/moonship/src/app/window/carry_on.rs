//! Profiles that carry on, in the window: a start whose profile's plan is
//! used up goes to its fallback and says so once where the work begins.
//! The picker's start, the new-work page's and the Agents page's form
//! call in here; what each says is drawn as a small card over the bottom
//! of the main area of the Terminal it opened, until it is put away.
use super::*;
use crate::app::agent_picker::Start;
use crate::app::card::{self, Paint};
use crate::app::icons::Icon;
use crate::app::new_tab::{self, Fall, Profile};

/// How long a fall waits for its Terminal's number.
const WAIT: Duration = Duration::from_secs(120);

/// What the window says of starts that fell back.
#[derive(Default)]
pub(super) struct Carry {
    /// Said of the start on its way, until its Terminal's number comes.
    pending: Option<(String, Instant)>,
    /// Said of each Terminal a start opened in a fallback's place, until
    /// it is put away.
    said: Vec<(u32, String)>,
    /// Its close button, where it was drawn last.
    close: std::cell::Cell<Option<Rect>>,
}

impl Viewer {
    /// The start of `start.profile` on `connection`, or, where that one's
    /// plan is used up, of its fallback as it is set up, which the start
    /// says once its Terminal is there.
    pub(super) fn fall_back(&mut self, connection: &Connection, start: Start) -> Start {
        let profiles = self.listed_profiles(connection);
        let Some((fall, to)) = self.fall_of(connection, &profiles, &start.profile) else { return start };
        let chat = start.argv.first().is_some_and(|word| word.starts_with("chat:"));
        self.carry.pending = Some((fall.words(&profiles, new_tab::now()), Instant::now()));
        Start { profile: to.id.clone(), title: to.title.clone(), argv: new_tab::start_words(&to, chat, &to.model, &to.effort) }
    }

    /// The same for the order of the new-work page: what it starts is the
    /// fallback, with the model and effort it chose where that is of the
    /// same agent, else as the fallback is set up.
    pub(super) fn fall_back_order(&mut self, connection: &Connection, profile: Option<Profile>, order: &mut crate::app::new_workspace::Order) -> Option<Profile> {
        let from = profile?;
        let profiles = self.listed_profiles(connection);
        let Some((fall, to)) = self.fall_of(connection, &profiles, &from.id) else { return Some(from) };
        order.profile.clone_from(&to.id);
        if to.agent != from.agent {
            order.choice = Default::default();
            order.default = false;
        }
        self.carry.pending = Some((fall.words(&profiles, new_tab::now()), Instant::now()));
        Some(to)
    }

    /// Where a start of `id` falls to, as its computer's readings tell.
    fn fall_of(&self, connection: &Connection, profiles: &[Profile], id: &str) -> Option<(Fall, Profile)> {
        let fall = new_tab::fallen(profiles, id, |id| connection.reading(id), new_tab::now())?;
        let to = profiles.iter().find(|profile| profile.id == fall.to)?.clone();
        Some((fall, to))
    }

    /// The profiles a computer lists, as the window knows them now.
    pub(super) fn listed_profiles(&self, connection: &Connection) -> Vec<Profile> {
        let bar = if self.connection.same(connection) { self.bar.as_ref() } else { self.fleet.bar(connection) };
        bar.and_then(|bar| bar.projects.profiles.clone()).unwrap_or_default()
    }

    /// A Terminal the window asked for is there: what its start had to
    /// say of a fall is said over it from now.
    pub(super) fn fall_opened(&mut self, id: u32) {
        if let Some((words, since)) = self.carry.pending.take()
            && since.elapsed() < WAIT
        {
            self.carry.said.retain(|(known, _)| *known != id);
            self.carry.said.push((id, words));
        }
    }

    /// What is said over the Terminal in front, where something is.
    fn fall_in_front(&self) -> Option<(u32, &str)> {
        let id = self.bar.as_ref().and_then(Bar::selection)?;
        self.carry.said.iter().find(|(known, _)| *known == id).map(|(id, words)| (*id, words.as_str()))
    }

    /// Where it is drawn: as the notice of a Terminal on its way is, over
    /// the bottom of the main area, as wide as its words.
    fn fall_area(&self, words: &str) -> Rect {
        let px = |n: f64| (self.glyphs.scale * n).round() as i32;
        let main = self.main_workspace();
        let wide = (Style::Tab.wide(words) * self.glyphs.scale).ceil() as i32 + px(34. + 12. + 28. + 8.);
        let width = wide.min(main.width - px(24.)).max(0);
        let height = px(34.);
        Rect { x: main.x + (main.width - width) / 2, y: main.y + main.height - height - px(16.), width, height }
    }

    pub(super) fn draw_fall(&self, marks: &mut Vec<Mark<'_>>) {
        self.carry.close.set(None);
        let Some((_, words)) = self.fall_in_front() else { return };
        if self.opening() {
            return;
        }
        let chrome = self.theme.chrome;
        let area = self.fall_area(words);
        card::small(area, 10., self.glyphs.scale, &self.theme, marks);
        let mut p = Paint { marks, scale: self.glyphs.scale };
        p.sized(Rect { x: area.x + p.px(12.), width: p.px(14.), ..area }, Icon::Refresh, 14., self.theme.status_label("blocked"));
        let close = Rect { x: area.x + area.width - p.px(8. + 22.), y: area.y + (area.height - p.px(22.)) / 2, width: p.px(22.), height: p.px(22.) };
        p.sized(close, Icon::Close, 12., chrome.tertiary);
        let x = area.x + p.px(34.);
        p.text(Rect { x, width: close.x - p.px(8.) - x, ..area }, words, Style::Tab, Align::Start, chrome.label);
        self.carry.close.set(Some(close));
    }

    /// A press on its close button puts it away; a Terminal that is gone
    /// takes what was said of it.
    pub(super) fn fall_input(&mut self, view: View, event: &Event) -> bool {
        if let Some(bar) = &self.bar
            && !self.carry.said.is_empty()
        {
            let ids = bar.ids();
            self.carry.said.retain(|(id, _)| ids.contains(id));
        }
        let Event::Mouse(mouse) = event else { return false };
        if mouse.kind != MouseKind::Down || mouse.button != 0 {
            return false;
        }
        let Some(close) = self.carry.close.get().filter(|close| close.contains(mouse.x, mouse.y)) else { return false };
        let _ = close;
        if let Some((id, _)) = self.fall_in_front() {
            self.carry.said.retain(|(known, _)| *known != id);
        }
        self.carry.close.set(None);
        view.request_frame();
        true
    }

    pub(super) fn describe_fall(&self) -> String {
        match self.fall_in_front() {
            Some((id, words)) if !self.opening() => format!("profiles fallen {id} {} | {words}\n", self.fall_area(words)),
            _ => String::new(),
        }
    }
}

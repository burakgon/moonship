//! Profiles that carry on, in the window: a start whose profile's plan is
//! used up goes to its fallback and says so once where the work begins.
//! The picker's start, the new-work page's and the Agents page's form
//! call in here; what each says is drawn as a small card over the bottom
//! of the main area of the Terminal it opened, until it is put away.
//! What a project always starts with, and where its work always goes, is
//! set from here too: the project's menu, its page's picker and place.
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
    said: Vec<Said>,
    /// Its close button, where it was drawn last.
    close: std::cell::Cell<Option<Rect>>,
    /// Why a computer did not keep what a project always starts with,
    /// said over the Terminal in front until it is put away.
    refused: std::sync::Arc<std::sync::Mutex<Option<String>>>,
}

/// What is said of the Terminal `id` of a computer, by that one's name,
/// and whether it listed it since: its number comes before a list has it.
struct Said {
    computer: String,
    id: u32,
    words: String,
    listed: bool,
}

impl Said {
    fn of(&self, connection: &Connection, id: u32) -> bool {
        self.id == id && self.computer == connection.name()
    }
}

impl Viewer {
    /// The profile a start of `from` on `connection` goes to: that one, or,
    /// where its plan is used up, its fallback, which the start says once
    /// its Terminal is there.
    pub(super) fn goes_to(&mut self, connection: &Connection, from: Profile) -> Profile {
        let profiles = self.listed_profiles(connection);
        let Some((fall, to)) = self.fall_of(connection, &profiles, &from.id) else { return from };
        self.carry.pending = Some((fall.words(&profiles, new_tab::now()), Instant::now()));
        to
    }

    /// The same for a start of the picker's: the fallback has the model and
    /// effort chosen for the start where it is of the same agent, else it
    /// starts as it is set up.
    pub(super) fn fall_back(&mut self, connection: &Connection, start: Start) -> Start {
        let Some(from) = self.listed_profiles(connection).into_iter().find(|profile| profile.id == start.profile) else { return start };
        let agent = from.agent;
        let to = self.goes_to(connection, from);
        if to.id == start.profile {
            return start;
        }
        let chat = start.argv.first().is_some_and(|word| word.starts_with("chat:"));
        let (model, effort) = if to.agent == agent { start.choice(&to) } else { (to.model.clone(), to.effort.clone()) };
        Start { argv: new_tab::start_words(&to, chat, &model, &effort), profile: to.id, title: to.title }
    }

    /// The same for the order of the new-work page.
    pub(super) fn fall_back_order(&mut self, connection: &Connection, profile: Option<Profile>, order: &mut crate::app::new_workspace::Order) -> Option<Profile> {
        let from = profile?;
        let agent = from.agent;
        let to = self.goes_to(connection, from);
        order.profile.clone_from(&to.id);
        if to.agent != agent {
            order.choice = Default::default();
            order.default = false;
        }
        Some(to)
    }

    /// The profile a start of `id` falls to, if its plan is used up.
    pub(super) fn falls_to(&self, connection: &Connection, id: &str) -> Option<Profile> {
        self.fall_of(connection, &self.listed_profiles(connection), id).map(|(_, to)| to)
    }

    /// Where a start of `id` falls to, as its computer's readings tell.
    fn fall_of(&self, connection: &Connection, profiles: &[Profile], id: &str) -> Option<(Fall, Profile)> {
        let fall = new_tab::fallen(profiles, id, |id| connection.reading(id), new_tab::now())?;
        let to = profiles.iter().find(|profile| profile.id == fall.to)?.clone();
        Some((fall, to))
    }

    /// Continue With, of the chat in Terminal `id` that its plan stopped:
    /// its profile's fallback starts beside it, handed `words` in its
    /// field; where it names none that can, the one picker under `under`
    /// chooses the profile.
    pub(super) fn carry_on_now(&mut self, view: View, id: u32, under: Rect, words: String) {
        let connection = self.connection.clone();
        let profiles = self.listed_profiles(&connection);
        let Some(from) = self.bar.as_ref().and_then(|bar| bar.profile_of(id)).cloned() else { return };
        let to = new_tab::fallback_for(&profiles, &from.id, |id| connection.reading(id), new_tab::now());
        match to.and_then(|to| profiles.iter().find(|profile| profile.id == to)) {
            Some(to) => {
                let chat = self.offers_of(&connection).chats(to.agent);
                let start = Start { profile: to.id.clone(), title: to.title.clone(), argv: new_tab::start_words(to, chat, &to.model, &to.effort) };
                self.hand_off(view, start, words);
            }
            None => {
                view.request_frame();
                let offers = self.offers_of(&connection);
                self.finding = None;
                self.agent_picker = Some(crate::app::agent_picker::AgentPicker::choose_carry(view, connection, offers, under, &from.id, words));
                self.pressed = None;
                self.forget_pointer(view);
            }
        }
    }

    /// The picker of Continue With took a profile: it starts, handed the
    /// words, with the model it was chosen with.
    pub(super) fn carry_chosen(&mut self, view: View, chosen: &crate::app::agent_picker::Chosen) {
        let words = self.agent_picker.as_ref().and_then(|picker| picker.carried()).map(str::to_owned).unwrap_or_default();
        self.close_agent_picker(view);
        let profiles = self.listed_profiles(&self.connection.clone());
        let Some(to) = chosen.profile.as_deref().and_then(|id| profiles.iter().find(|profile| profile.id == id)) else { return };
        let chat = self.offers_of(&self.connection.clone()).chats(to.agent);
        let start = Start { profile: to.id.clone(), title: to.title.clone(), argv: new_tab::start_words(to, chat, &chosen.model, &chosen.effort) };
        self.hand_off(view, start, words);
    }

    /// Starts in the workspace in front, the chat's, and holds the words
    /// for its field.
    fn hand_off(&mut self, view: View, start: Start, words: String) {
        self.start_from_picker(view, start);
        self.hold_pasted(view, words);
    }

    /// The profiles a computer lists, as the window knows them now.
    pub(super) fn listed_profiles(&self, connection: &Connection) -> Vec<Profile> {
        let bar = if self.connection.same(connection) { self.bar.as_ref() } else { self.fleet.bar(connection) };
        bar.and_then(|bar| bar.projects.profiles.clone()).unwrap_or_default()
    }

    /// A Terminal the window asked for is there: what its start had to
    /// say of a fall is said over it from now.
    pub(super) fn fall_opened(&mut self, connection: &Connection, id: u32) {
        if let Some((words, since)) = self.carry.pending.take()
            && since.elapsed() < WAIT
        {
            self.carry.said.retain(|said| !said.of(connection, id));
            self.carry.said.push(Said { computer: connection.name().to_owned(), id, words, listed: false });
        }
    }

    /// The start that was to say so opened nothing: no other says it.
    pub(super) fn fall_refused(&mut self) {
        self.carry.pending = None;
    }

    /// What is said over the Terminal in front, where something is: a
    /// refusal first.
    fn fall_in_front(&self) -> Option<(u32, String)> {
        let id = self.bar.as_ref().and_then(Bar::selection)?;
        if let Some(why) = self.carry.refused.lock().ok().and_then(|refused| refused.clone()) {
            return Some((id, why));
        }
        self.carry.said.iter().find(|said| said.of(&self.connection, id)).map(|said| (id, said.words.clone()))
    }

    /// The project at `root` on `connection` always starts with `profile`,
    /// or with the one used last again where none: the window shows it at
    /// once, and its computer keeps it.
    pub(super) fn set_always(&mut self, view: View, connection: &Connection, root: &str, profile: Option<&str>) {
        if let Some(last) = self.bar_of(connection).and_then(|bar| bar.projects.last_start.as_mut()) {
            last.set_always(root, profile);
        }
        self.send_always(view, connection, root, "profile", profile.unwrap_or("none"));
    }

    /// The same of where its work goes: its own folder, a folder of its
    /// own, or where it went last again.
    pub(super) fn set_always_place(&mut self, view: View, connection: &Connection, root: &str, place: &str) {
        let folder = match place {
            "folder" => Some(true),
            "branch" => Some(false),
            _ => None,
        };
        if let Some(last) = self.bar_of(connection).and_then(|bar| bar.projects.last_start.as_mut()) {
            last.set_always_place(root, folder);
        }
        self.send_always(view, connection, root, "place", place);
    }

    /// Tells the computer, off the window's thread; a refusal is said.
    fn send_always(&mut self, view: View, connection: &Connection, root: &str, key: &str, value: &str) {
        let words = vec!["always".to_owned(), root.to_owned(), key.to_owned(), value.to_owned()];
        let (connection, refused, waker) = (connection.clone(), self.carry.refused.clone(), view.waker());
        if let Ok(mut said) = refused.lock() {
            *said = None;
        }
        let _ = std::thread::Builder::new().name("project-always".into()).spawn(move || {
            if let Err(why) = connection.profiles(&words) {
                if let Ok(mut said) = refused.lock() {
                    *said = Some(why);
                }
                waker.wake();
            }
        });
        view.request_frame();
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
        let words = words.as_str();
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
            let (ids, front) = (bar.ids(), self.connection.name());
            self.carry.said.retain_mut(|said| {
                let elsewhere = said.computer != front;
                let there = ids.contains(&said.id);
                said.listed |= there && !elsewhere;
                elsewhere || there || !said.listed
            });
        }
        let Event::Mouse(mouse) = event else { return false };
        if mouse.kind != MouseKind::Down || mouse.button != 0 {
            return false;
        }
        let Some(close) = self.carry.close.get().filter(|close| close.contains(mouse.x, mouse.y)) else { return false };
        let _ = close;
        let refused = self.carry.refused.lock().ok().and_then(|mut refused| refused.take());
        if refused.is_none()
            && let Some((id, _)) = self.fall_in_front()
        {
            let connection = &self.connection;
            self.carry.said.retain(|said| !said.of(connection, id));
        }
        self.carry.close.set(None);
        view.request_frame();
        true
    }

    pub(super) fn describe_fall(&self) -> String {
        match self.fall_in_front() {
            Some((id, words)) if !self.opening() => format!("profiles fallen {id} {} | {words}\n", self.fall_area(&words)),
            _ => String::new(),
        }
    }
}

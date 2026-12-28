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
use crate::app::sidebar::Goes;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// How long a fall waits for its Terminal's number.
const WAIT: Duration = Duration::from_secs(120);
/// How high what is said of a fall is with one line, in points.
const FALL: f64 = 34.;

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
    /// What its computers are told of their profiles from here.
    telling: Arc<Mutex<Telling>>,
}

/// What computers are told of profiles and of what projects start with, off
/// the window's thread: one thing after the other as it was pressed, so
/// that a second press is never overtaken by the first.
#[derive(Default)]
struct Telling {
    words: VecDeque<(Connection, Vec<String>)>,
    busy: bool,
    /// Why one did not keep it, said over what is in front until it is put
    /// away; and the computer whose list is read anew then, which shows what
    /// holds there.
    refused: Option<String>,
    anew: Option<Connection>,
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

/// What is said of starts that go to another window with their Terminals:
/// also of the one on its way, where that goes.
#[derive(Default)]
pub(super) struct Part {
    pending: Option<(String, Instant)>,
    said: Vec<Said>,
}

impl Carry {
    pub(super) fn part(&mut self, route: &Connection, goes: &Goes, opening: bool) -> Part {
        Part {
            pending: self.pending.take_if(|_| opening),
            said: self.said.extract_if(.., |said| said.computer == route.name() && goes.has(said.id)).collect(),
        }
    }

    pub(super) fn join(&mut self, part: Part) {
        let Part { pending, said } = part;
        self.pending = pending.or(self.pending.take());
        self.said.extend(said);
    }
}

impl Viewer {
    /// The profile a start of `from` on `connection` goes to: that one, or,
    /// where its plan is used up, its fallback, which the start says once
    /// its Terminal is there.
    pub(super) fn goes_to(&mut self, connection: &Connection, from: Profile) -> Profile {
        let Some((to, words)) = self.falls(connection, &from.id) else { return from };
        self.carry.pending = Some((words, Instant::now()));
        to
    }

    /// Where a start of `id` goes instead, and what it then has to say, for
    /// one that waits for its Terminal itself (`say_fall`).
    pub(super) fn falls(&self, connection: &Connection, id: &str) -> Option<(Profile, String)> {
        let profiles = self.listed_profiles(connection);
        let (fall, to) = self.fall_of(connection, &profiles, id)?;
        Some((to, fall.words(&profiles, new_tab::now())))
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
            // Another account of the same agent goes on with all of it, where
            // the turn that was stopped stood.
            Some(to) if self.carries_to(id, to) => self.ask_carry(view, id, &to.id, true, None),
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
            self.say_fall(connection, id, words);
        }
    }

    /// Has `words` said over the Terminal `id`, until they are put away.
    pub(super) fn say_fall(&mut self, connection: &Connection, id: u32, words: String) {
        self.carry.said.retain(|said| !said.of(connection, id));
        self.carry.said.push(Said { computer: connection.name().to_owned(), id, words, listed: false });
    }

    /// The start that was to say so opened nothing: no other says it.
    pub(super) fn fall_refused(&mut self) {
        self.carry.pending = None;
    }

    /// What is said over the Terminal in front, where something is: a
    /// refusal first.
    fn fall_in_front(&self) -> Option<(u32, String)> {
        let id = self.bar.as_ref()?.selection();
        if let Some(why) = self.carry.telling.lock().ok().and_then(|telling| telling.refused.clone()) {
            return Some((id.unwrap_or_default(), why));
        }
        let id = id?;
        self.carry.said.iter().find(|said| said.of(&self.connection, id)).map(|said| (id, said.words.clone()))
    }

    /// The project at `root` on `connection` always starts with `profile`,
    /// or as every project does again where none: the window shows it at
    /// once, and its computer keeps it.
    pub(super) fn set_always(&mut self, view: View, connection: &Connection, root: &str, profile: Option<&str>) {
        if let Some(last) = self.bar_of(connection).and_then(|bar| bar.projects.last_start.as_mut()) {
            last.set_always(root, profile);
        }
        self.tell_profiles(view, connection, vec![["always", root, "profile", profile.unwrap_or("none")].map(str::to_owned).to_vec()]);
    }

    /// The same of where its work goes: its own folder, a folder of its
    /// own, or where every project's does again.
    pub(super) fn set_always_place(&mut self, view: View, connection: &Connection, root: &str, place: &str) {
        let folder = match place {
            "folder" => Some(true),
            "branch" => Some(false),
            _ => None,
        };
        if let Some(last) = self.bar_of(connection).and_then(|bar| bar.projects.last_start.as_mut()) {
            last.set_always_place(root, folder);
        }
        self.tell_profiles(view, connection, vec![["always", root, "place", place].map(str::to_owned).to_vec()]);
    }

    /// "Make This the Default for Work" in the picker: the profile `id` of
    /// its computer starts with `model` at `effort` from now, wherever a
    /// start chooses neither. The window shows it at once, and the computer
    /// keeps it. What is chosen for the start under way stays as it is.
    pub(super) fn set_default_choice(&mut self, view: View, id: &str, model: &str, effort: &str) {
        let Some(connection) = self.agent_picker.as_ref().map(|picker| picker.connection.clone()) else { return };
        let listed = self.bar_of(&connection).and_then(|bar| bar.projects.profiles.as_mut()?.iter_mut().find(|profile| profile.id == id));
        let Some(profile) = listed else { return };
        let words = profile.set_default(model, effort).to_vec();
        self.page_holds(id);
        self.tell_profiles(view, &connection, words);
        self.agent_picker_listed(view);
    }

    /// Tells the computer each of `words`, after what is still being told;
    /// a refusal is said, and what was to follow it is left.
    fn tell_profiles(&mut self, view: View, connection: &Connection, words: Vec<Vec<String>>) {
        view.request_frame();
        let telling = self.carry.telling.clone();
        let Ok(mut to_tell) = telling.lock() else { return };
        to_tell.refused = None;
        to_tell.words.extend(words.into_iter().map(|words| (connection.clone(), words)));
        if to_tell.busy || to_tell.words.is_empty() {
            return;
        }
        to_tell.busy = true;
        drop(to_tell);
        let waker = view.waker();
        let told = telling.clone();
        let started = std::thread::Builder::new().name("profiles-set".into()).spawn(move || {
            loop {
                let Ok(mut to_tell) = told.lock() else { return };
                let Some((connection, words)) = to_tell.words.pop_front() else {
                    to_tell.busy = false;
                    return;
                };
                drop(to_tell);
                if let Err(why) = connection.profiles(&words)
                    && let Ok(mut to_tell) = told.lock()
                {
                    to_tell.words.retain(|(to, _)| !to.same(&connection));
                    (to_tell.refused, to_tell.anew) = (Some(why), Some(connection));
                    drop(to_tell);
                    waker.wake();
                }
            }
        });
        if started.is_err()
            && let Ok(mut to_tell) = telling.lock()
        {
            to_tell.words.clear();
            (to_tell.busy, to_tell.refused, to_tell.anew) = (false, Some("This computer has no room for another task right now.".into()), Some(connection.clone()));
        }
    }

    /// Reads the list of a computer anew that did not keep what it was told
    /// of its profiles: the window showed it as kept.
    pub(super) fn tend_refused(&mut self) {
        let Some(connection) = self.carry.telling.lock().ok().and_then(|mut telling| telling.anew.take()) else { return };
        if let Some(bar) = self.bar_of(&connection) {
            bar.projects.refresh();
        }
    }

    /// Where it is drawn, and its lines: as the notice of a Terminal on its
    /// way is, at the foot of the work, as wide as its words.
    fn fall_area(&self, words: &str) -> (Rect, Vec<String>) {
        self.said_at_foot(words, (self.glyphs.scale * (34. + 12. + 28. + 8.)).round() as i32, FALL)
    }

    pub(super) fn draw_fall(&self, marks: &mut Vec<Mark<'_>>) {
        self.carry.close.set(None);
        let Some((_, words)) = self.fall_in_front() else { return };
        if self.opening_told() {
            return;
        }
        let chrome = self.theme.chrome;
        let (area, lines) = self.fall_area(&words);
        card::small(area, 10., self.glyphs.scale, &self.theme, marks);
        let mut p = Paint { marks, scale: self.glyphs.scale };
        let first = Rect { height: p.px(FALL), ..area };
        p.sized(Rect { x: area.x + p.px(12.), width: p.px(14.), ..first }, Icon::Refresh, 14., self.theme.status_label("blocked"));
        let close = Rect { x: area.x + area.width - p.px(8. + 22.), y: area.y + (area.height - p.px(22.)) / 2, width: p.px(22.), height: p.px(22.) };
        p.sized(close, Icon::Close, 12., chrome.tertiary);
        let x = area.x + p.px(34.);
        for (n, line) in lines.iter().enumerate() {
            p.text(Rect { x, y: first.y + p.px(super::link::LINE) * n as i32, width: close.x - p.px(8.) - x, ..first }, line, Style::Tab, Align::Start, chrome.label);
        }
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
        let refused = self.carry.telling.lock().ok().and_then(|mut telling| telling.refused.take());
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
            Some((id, words)) if !self.opening_told() => format!("profiles fallen {id} {} | {words}\n", self.fall_area(&words).0),
            _ => String::new(),
        }
    }
}

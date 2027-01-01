//! A conversation with a coding agent, drawn by Moonship in place of the
//! agent's own terminal program: the stream of its items, a field to write
//! in, its questions as cards. The program it speaks with is `moonship
//! chat` (`crate::chat`), on this computer or over a Bridge; a Terminal
//! whose program it is shows as its chat while the chat's form is a chat.

pub(crate) mod access;
pub(crate) mod aloud;
mod anew;
mod answers;
mod apart;
mod around;
mod arriving;
mod asked;
mod asking;
mod asleep;
mod below;
mod beside;
pub(crate) mod carried;
mod cause;
mod change;
pub(crate) mod chips;
mod chosen_bar;
mod closing;
mod command;
mod copied_over;
pub(crate) mod code;
pub(crate) mod composer;
mod drawing;
mod drawn;
mod earlier;
pub(crate) mod elsewhere;
mod embedded;
mod failure;
mod fields;
mod feed;
pub(crate) mod filed;
pub(crate) mod films;
mod find;
pub(crate) mod footnotes;
mod found;
mod forms;
mod from_web;
pub(crate) mod glance;
mod goal;
mod goes_with;
mod given;
mod going_on;
mod growing;
pub(crate) mod heard;
mod helpers;
mod html;
mod in_front;
mod in_place;
mod in_turn;
pub(super) mod keyed;
mod drag_out;
pub(crate) mod other_agent;
mod grip;
mod landed;
mod leads;
mod led_back;
mod lead;
mod left_off;
mod let_go;
mod looks;
pub(crate) mod pictures;
mod line;
mod listed;
#[cfg(test)]
mod long;
pub(crate) mod looking;
#[cfg(all(test, target_os = "linux"))]
mod low;
mod marking;
mod messages;
mod moving;
pub mod markdown;
pub(crate) mod mentions;
mod menu;
pub(super) mod model;
pub(crate) mod named;
mod named_on;
mod nearest;
mod notices;
mod now;
#[cfg(all(test, target_os = "linux"))]
pub(in crate::app) mod odd;
mod of_turn;
mod once_ready;
mod other_branch;
pub(crate) mod others;
mod drafts;
pub(crate) mod panel;
mod packed;
mod parts;
mod pasted_links;
mod pasted_pictures;
mod paths;
mod pace;
pub(crate) mod pills;
mod place;
pub(crate) mod placed;
mod plan_lines;
mod plan_notes;
mod planning;
mod preview;
mod printed;
pub mod pulls;
mod question;
mod ran;
mod replacing;
mod return_key;
mod rising;
mod reading;
mod reason;
mod secret;
mod rich;
pub(crate) mod under;
mod queue;
mod said;
mod sending;
mod sent;
pub(super) mod several;
mod shown;
mod side;
mod size;
mod tables;
pub(crate) mod slash;
mod spelling;
mod standing;
mod stepping;
mod stops;
pub(crate) mod takeback;
pub(crate) mod kin;
mod taken;
pub(crate) mod cut;
pub(crate) mod once;
pub(crate) mod teams;
pub(crate) mod text;
mod there;
pub(crate) mod to_resume;
mod todos;
mod turns;
mod two_named;
mod unheard;
mod unsent;
mod weighs;
pub(crate) mod view;
mod server_asks;
mod signs;
mod waits;
mod whole;
mod whose;
pub(crate) mod visual;
mod work;
mod writing;
pub(crate) mod panels;

pub(super) use sending::{held_in, key_named, key_signed, primary, send_held, send_key, send_with, sends, set_send_with};
#[cfg(test)]
pub(super) use sending::ByCommandReturn;
#[cfg(test)]
pub(super) use size::TextOf;
pub(super) use size::{grown, set_reading, zoom};
pub(super) use looks::set_contrast;
pub use looks::{Looks, NAMES as LOOKS, Reads};
pub(super) use reading::set_card;
pub(super) use view::{composer_face, set_widest};

use crate::app::{
    aloud::{Answer, says_anything},
    card::Paint,
    connection::Connection,
    menus::Command,
    sidebar::{Bar, ChatLine, Goes, Shown},
    theme::Theme,
};
use crate::app::line_notes::card::Press;
use crate::chat::aloud::Folds;
use desktop::window::{Dropped, Event, KeyKind, MouseKind, Pointer, View, modifiers};
use std::borrow::Cow;
use std::cell::RefCell;
use std::time::{Duration, Instant};
use view::{Frame, Talk};
pub use asking::CLICK;
pub(crate) use reading::Read;
pub(crate) use rich::Copied;
pub(crate) use tables::Table;
pub(crate) use drawing::file as png_of;
pub(crate) use line::signed;
pub(crate) use view::{Hit, Want};
pub(crate) use feed::{Act as Does, changed::File};
pub(crate) use chips::{Fill, Quote};
pub(crate) use closing::{Written, all_written, forget_field, put_aside, take_back};
pub(crate) use drafts::let_go_pending;
pub(crate) use feed::tokens;

/// The computer of a chat's project and the project's folder there, whose
/// drafts take what is put aside in it. `before` is what it was last.
fn project_of(route: &Connection, bar: &Bar, id: u32, before: Option<(String, String)>) -> Option<(String, String)> {
    let root = &bar.workspace_of(id)?.root;
    before.filter(|(computer, there)| computer == route.name() && there == root).or_else(|| Some(drafts_of(route, bar, root)))
}

/// The same for a project by its folder. What an earlier Moonship filed
/// under its name is there then.
fn drafts_of(route: &Connection, bar: &Bar, root: &str) -> (String, String) {
    let all = &bar.projects.workspaces;
    if let Some(name) = all.iter().find(|ws| ws.root == root).map(|ws| &ws.project) {
        let mut roots: Vec<&str> = all.iter().filter(|ws| ws.project == *name).map(|ws| ws.root.as_str()).collect();
        roots.sort_unstable();
        roots.dedup();
        chips::by_folder(route.name(), name, &roots);
    }
    (route.name().to_owned(), root.to_owned())
}

/// Who holds the conversation of Terminal `id`, as its computer tells:
/// the account it runs in and what that has left where its computer lists
/// accounts; the agent alone where it does not; none where it is not
/// known which agent it is.
fn held_by(route: &Connection, bar: &Bar, id: u32) -> Option<composer::HeldBy> {
    let Some(profile) = bar.profile_of(id) else {
        return bar.agent_in(id).map(|agent| composer::HeldBy { agent, account: String::new(), alone: true, left: None, said: String::new() });
    };
    let told = route.reading(&profile.id);
    let window = told.as_ref().and_then(crate::app::new_tab::shown_window);
    let left = window.map(crate::app::new_tab::left_of);
    let said = window.map(|window| crate::app::new_tab::left_words(window, crate::app::new_tab::now(), crate::app::new_tab::offset())).unwrap_or_default();
    let account = super::text_field::visible(profile.whose(&route.who(profile)));
    let alone = profile.name.is_empty() && !profile.is_one_of_several(bar.projects.profiles.as_deref().unwrap_or_default());
    Some(composer::HeldBy { agent: profile.agent, account, alone, left, said })
}

/// What a press finds, with the key held that opens elsewhere as that asks.
fn with_key(hit: view::Hit, held: usize) -> view::Hit {
    if held & super::window::LINK_MODIFIERS != 0 { hit.elsewhere() } else { hit }
}

/// Copy and Select All by Control alone, as in every program on Linux: the
/// menus' own keys have Shift there, and these come as any other.
fn of_the_menu(event: &Event) -> Option<Event> {
    let Event::Key(key) = event else { return None };
    let held = key.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION | modifiers::SHIFT);
    if key.kind != Some(KeyKind::Down) || key.composing || held != modifiers::CONTROL {
        return None;
    }
    match key.base.to_ascii_lowercase().as_str() {
        "c" => Some(Event::Copy),
        "a" => Some(Event::Command(Command::SelectAll as isize)),
        _ => None,
    }
}

/// What the window asks of a chat from its menus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Act {
    /// Go on as a chat, or as the agent's own program in the Terminal.
    Form(bool),
    Compact,
    Clear,
}

/// Which match of a find is shown of how many, and whether none is.
pub(crate) type Found = (Option<(u32, u32)>, bool);

/// A chat not shown for this long lets its line go.
const REST: Duration = Duration::from_secs(30);
/// How long a Terminal stays in sight while its conversation is read to be
/// shown as a chat in its place.
const TURN: Duration = Duration::from_secs(1);

/// The chats a window holds, of every computer it shows.
#[derive(Default)]
pub(crate) struct Talks {
    talks: RefCell<Vec<Talk>>,
    /// Which conversations in Terminals show as chats, and the one that
    /// was just chosen to, until it can be drawn.
    forms: forms::Forms,
    turning: Option<(u32, Instant)>,
    /// What the chats asked the window to do.
    wants: Vec<Want>,
    /// A chat went, with all it drew.
    closed: bool,
    /// How much of an agent's work the chats show, as the settings say.
    steps: crate::settings::Steps,
    hides: crate::settings::hides::Hides,
    /// Return makes a message wait its turn while the agent works, as the
    /// settings say.
    pub return_waits: bool,
    /// Where a chat stands once something was sent, as the settings say.
    pub after_sending: crate::settings::AfterSending,
    /// Where a chat stands as it is opened (0.53).
    pub opens: crate::settings::Opens,
    /// Whether words the system does not know are marked in the field.
    pub spells: bool,
    /// The window is the one in front: what its chats show is seen.
    pub in_front: bool,
    /// And what is written in them may come word by word: the system asks for
    /// no less motion.
    pub even: bool,
    /// What other parts put in the fields of chats not yet made, by their
    /// Terminal (0.29).
    fills: Vec<(Connection, u32, Fill)>,
    /// What chats that went left: the conversation they followed, and
    /// their questions with what was written for them, for the chat of the
    /// same Terminal made next (0.30.2).
    asks_left: Vec<Gone>,
    /// The chat the window went on to last by itself, by its computer and its
    /// Terminal, and when that was.
    led: Option<(Connection, u32, Instant)>,
    /// The step a chat that is not there yet is to begin at.
    leads: Option<(Connection, u32, String)>,
    /// The Terminal of the chat the pointer was pressed in, while it is held.
    held: Option<u32>,
    /// A chat drawn last says that its computer does not answer.
    said_away: std::cell::Cell<bool>,
    /// The field of each chat drawn last, with all that stands over it.
    feet: RefCell<Vec<crate::app::sidebar::Rect>>,
    /// A chat drawn last shows the ring of tests that still run.
    turns: std::cell::Cell<bool>,
    /// One is on its way to what is read in it, and one has the bar of that
    /// (0.52).
    glides: std::cell::Cell<bool>,
    reads_here: std::cell::Cell<bool>,
}

/// Why words handed to a chat did not go into its field (`Talks::paste_now`):
/// said as it is, so that nobody is told to close what they cannot see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// A panel of the chat is over its field.
    Panel,
    /// An answer of one's own is being written on a question's card.
    OwnAnswer,
    /// A note on a plan is, and cannot be kept as it is.
    OwnNote,
    /// Not taken for another reason: the chat not ready, or its field as
    /// it was.
    Untaken,
}

impl Refused {
    pub fn words(self) -> &'static str {
        match self {
            Refused::Panel => "Close the chat’s panel first, then send this again.",
            Refused::OwnAnswer => "Finish your answer in the chat first, then send this again.",
            Refused::OwnNote => "Finish your note in the chat first, then send this again.",
            Refused::Untaken => "The chat did not take the words. Nothing was sent; send this again.",
        }
    }
}

/// What a chat that went left for the next chat of its Terminal: its
/// computer and Terminal, the conversation it followed, and its questions
/// with what was written for them (0.30.2).
type Gone = (Connection, u32, Option<String>, Vec<answers::Left>);

/// Keeps what chats that went left, the last few.
fn left_asks(asks_left: &mut Vec<Gone>, gone: Vec<Gone>) {
    for (route, terminal, session, left) in gone.into_iter().filter(|(_, _, session, left)| session.is_some() || !left.is_empty()) {
        asks_left.retain(|(r, t, ..)| !(r.same(&route) && *t == terminal));
        if asks_left.len() >= 16 {
            asks_left.remove(0);
        }
        asks_left.push((route, terminal, session, left));
    }
}

/// Chats as they go to another window with their Terminals, and what they
/// left for the next one there.
#[derive(Default)]
pub(crate) struct Part {
    talks: Vec<Talk>,
    turning: Option<(u32, Instant)>,
    fills: Vec<(Connection, u32, Fill)>,
    asks_left: Vec<Gone>,
}

impl Talks {
    /// Takes out what goes to another window, as it is: a field and its
    /// cursor, a card half answered, the place one was reading, what is
    /// asked and what is on its way.
    pub fn part(&mut self, route: &Connection, goes: &Goes, here: bool) -> Part {
        let of = |r: &Connection, id: u32| r.same(route) && goes.has(id);
        self.held = self.held.filter(|&id| !(here && goes.has(id)));
        let part = Part {
            talks: self.talks.get_mut().extract_if(.., |talk| of(&talk.route, talk.terminal)).collect(),
            turning: self.turning.take_if(|(id, _)| here && goes.has(*id)),
            fills: self.fills.extract_if(.., |(r, id, _)| of(r, *id)).collect(),
            asks_left: self.asks_left.extract_if(.., |(r, id, ..)| of(r, *id)).collect(),
        };
        self.closed |= !part.talks.is_empty();
        part
    }

    /// Puts it in. A chat made here meanwhile gives way: it holds nothing yet.
    pub fn join(&mut self, view: View, part: Part) {
        let Part { mut talks, turning, fills, asks_left } = part;
        for talk in &mut talks {
            talk.moved(view);
            talk.set_shows(self.steps, &self.hides);
        }
        let here = self.talks.get_mut();
        here.retain(|own| !talks.iter().any(|talk| talk.terminal == own.terminal && talk.route.same(&own.route)));
        here.append(&mut talks);
        self.turning = turning.or(self.turning);
        self.fills.extend(fills);
        left_asks(&mut self.asks_left, asks_left);
    }

    /// The window goes on to the conversation of Terminal `id` by itself, at
    /// `at`: its chat is told, here or once there is one.
    pub fn led_to(&mut self, route: &Connection, id: u32, at: Instant) {
        self.led = Some((route.clone(), id, at));
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|talk| talk.terminal == id && talk.route.same(route)) {
            talk.led_to(at);
        }
    }

    /// Brings the chat of Terminal `id` to one of its steps, now or as it
    /// comes.
    pub fn lead_to_step(&mut self, route: &Connection, id: u32, step: String) {
        self.leads = None;
        match self.talks.get_mut().iter_mut().find(|talk| talk.terminal == id && talk.route.same(route)) {
            Some(talk) => talk.go_to_work(&step),
            None => self.leads = Some((route.clone(), id, step)),
        }
    }

    /// The Panes shown that are chats, of the computer in front.
    fn shown<'b>(&self, route: &Connection, bar: &'b Bar) -> impl Iterator<Item = &'b Shown> {
        bar.panes().iter().filter(|s| bar.chat_of(s.id).is_some() || self.forms.chat(route, bar, s.id))
    }

    /// Where a chat's parts are in its Pane, its foot as high as it needs,
    /// in a window of `scale`.
    fn frame(talk: &Talk, shown: &Shown, scale: f64) -> Frame {
        let (shown, kept) = &talk.left_by_card(&talk.left_by_side(shown, scale), scale);
        let (grown, _size) = grown(scale);
        Frame { kept: *kept, ..Frame::of(shown, (scale, grown), |width, room| talk.dock_height(width, grown, room), |_| talk.line_height()) }
    }

    /// The bottom of the head of the chat Pane `id` shows, in pixels,
    /// where it has one: the find card goes under it.
    pub fn head_foot(&self, route: &Connection, bar: &Bar, id: u32, scale: f64) -> Option<i32> {
        let shown = self.shown(route, bar).find(|s| s.id == id).copied()?;
        let talks = self.talks.borrow();
        let talk = talks.iter().find(|t| t.terminal == id && t.route.same(route))?;
        talk.head_foot(&Self::frame(talk, &shown, scale))
    }

    /// The heads of the chats in a split, each its Pane's line: where each
    /// is, and its name, its "…" and its cross.
    pub fn lines(&self, route: &Connection, bar: &Bar, scale: f64) -> Vec<ChatLine> {
        let talks = self.talks.borrow();
        self.shown(route, bar)
            .filter(|s| s.header.height > 0 && self.covers(route, bar, s.id))
            .filter_map(|s| {
                let talk = talks.iter().find(|t| t.terminal == s.id && t.route.same(route))?;
                let frame = Self::frame(talk, s, scale);
                let (title, more, cross) = talk.line_place(&frame)?;
                Some(ChatLine { id: s.id, line: frame.head, title, more, cross })
            })
            .collect()
    }

    /// Whether Pane `id` shows its chat, in place of its Terminal.
    pub fn covers(&self, route: &Connection, bar: &Bar, id: u32) -> bool {
        self.shows(route, bar, id) == Some(true) && self.turning.is_none_or(|(turning, _)| turning != id)
    }

    /// Whether the next frame draws a chat over the whole of Pane `id`.
    pub fn over(&self, route: &Connection, bar: &Bar, id: u32) -> bool {
        self.shown(route, bar).any(|shown| shown.id == id) && self.covers(route, bar, id) && self.made(route, id)
    }

    /// Whether the conversation in Terminal `id` shows as a chat or in its
    /// Terminal; none if it has only one form.
    pub fn shows(&self, route: &Connection, bar: &Bar, id: u32) -> Option<bool> {
        if bar.chat_of(id).is_some() {
            return Some(self.talks.borrow().iter().find(|t| t.terminal == id && t.route.same(route)).is_none_or(|t| t.conv.form() == "chat"));
        }
        self.forms.shows(route, bar, id)
    }

    /// Whether the chat of Terminal `id` was made, to take what is typed.
    pub fn made(&self, route: &Connection, id: u32) -> bool {
        self.talks.borrow().iter().any(|t| t.terminal == id && t.route.same(route))
    }

    /// Shows the conversation that goes on in Terminal `id` as a chat, or
    /// its Terminal: nothing of it is stopped or told.
    pub fn show(&mut self, view: View, route: &Connection, bar: &Bar, id: u32, chat: bool) {
        self.forms.choose(route, bar, id, chat);
        self.turning = None;
        if chat && !self.talks.get_mut().iter().any(|t| t.terminal == id && t.route.same(route) && t.conv.ready) {
            self.turning = Some((id, Instant::now()));
            view.waker().wake_after(TURN + Duration::from_millis(5));
        }
        self.sync(view, route, bar, true);
    }

    /// Closes the card under every chat's name, and the strip's lists:
    /// another surface took the front (0.31). Whether one was open.
    pub fn close_cards(&mut self) -> bool {
        let mut closed = false;
        for talk in self.talks.get_mut() {
            closed |= talk.reading.put_away() | talk.messages.close();
        }
        closed
    }

    /// How much of an agent's work every chat shows, from now on, and which
    /// kinds of rows none does; whether that changed.
    pub fn show_steps(&mut self, steps: crate::settings::Steps, hides: &crate::settings::hides::Hides) -> bool {
        if self.steps == steps && self.hides == *hides {
            return false;
        }
        self.steps = steps;
        self.hides.clone_from(hides);
        for talk in self.talks.get_mut() {
            talk.set_shows(steps, hides);
        }
        true
    }

    /// Whether a chat went since this was last asked: the glyphs its words
    /// were drawn with can go too.
    pub fn take_closed(&mut self) -> bool {
        std::mem::take(&mut self.closed)
    }

    /// The chats in which a turn, or a command the person ran, ended since
    /// this was last asked: by their computer and Terminal.
    pub fn take_ended(&mut self) -> Vec<(Connection, u32)> {
        self.talks.get_mut().iter_mut().filter_map(|talk| std::mem::take(&mut talk.conv.ended).then(|| (talk.route.clone(), talk.terminal))).collect()
    }

    /// What the chats asked the window to do since it last looked.
    pub fn take_wants(&mut self) -> Vec<Want> {
        std::mem::take(&mut self.wants)
    }

    /// The chat in whose field an "@" began since this was asked last: what
    /// it names beside files is to be told then.
    pub fn asks_others(&mut self) -> Option<(Connection, u32)> {
        let mut asks = None;
        for talk in self.talks.get_mut() {
            if std::mem::take(&mut talk.composer.asks_others) {
                asks = Some((talk.route.clone(), talk.terminal));
            }
        }
        asks
    }

    /// What an "@" names beside files in the chat of `terminal`.
    pub fn knows_others(&mut self, route: &Connection, terminal: u32, others: std::rc::Rc<others::Others>) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|talk| talk.terminal == terminal && talk.route.same(route)) {
            talk.composer.knows_others(others);
            talk.fill_menu();
        }
    }

    /// Opens a chat for each Pane that shows one, lets go of those no
    /// longer there, and takes what their lines heard; whether to draw.
    pub fn sync(&mut self, view: View, route: &Connection, bar: &Bar, wake: bool) -> bool {
        let mut redraw = false;
        let between = self.talks.get_mut().iter().filter(|t| t.between(route, bar)).filter_map(|t| Some((t.terminal, t.session.clone()?))).collect();
        self.forms.sync(route, bar, between);
        let shown: Vec<u32> = self.shown(route, bar).map(|s| s.id).collect();
        let talks = self.talks.get_mut();
        // A chat that began where a conversation was followed is another, and
        // the other way round.
        let mut gone = Vec::new();
        for mut t in talks.extract_if(.., |t| {
            let (chat, talk) = (bar.chat_of(t.terminal).is_some(), bar.talk_of(t.terminal).is_some());
            t.route.same(route) && !bar.closes(t.terminal) && !if t.followed { !chat } else { chat || !talk }
        }) {
            // Its field takes the notes along that wait on a plan.
            t.leave_plans(false);
            gone.push((t.route.clone(), t.terminal, t.session.clone().filter(|_| t.followed), t.let_go_of_asks()));
        }
        left_asks(&mut self.asks_left, gone);
        for &id in &shown {
            match talks.iter_mut().find(|t| t.terminal == id && t.route.same(route)) {
                Some(talk) => {
                    talk.seen = Instant::now();
                    // One that shows none for a moment stays that of the
                    // one it showed, until it goes.
                    if talk.followed
                        && let Some(now) = bar.talk_of(id)
                    {
                        talk.shows_there(now);
                    }
                    if talk.resting() {
                        talk.wake(view);
                    }
                }
                None => {
                    let mut talk = match bar.chat_of(id) {
                        Some(chat) => Talk::new(view, route, id, Some(chat), false),
                        None => Talk::new(view, route, id, bar.talk_of(id), true),
                    };
                    if let Some(at) = self.asks_left.iter().position(|(r, terminal, ..)| r.same(route) && *terminal == id) {
                        let (_, _, session, left) = self.asks_left.remove(at);
                        talk.take_left(left);
                        // The chat that went followed another conversation
                        // of this Terminal: what was written for that one is
                        // not lost with it.
                        if talk.followed && session.is_some() && talk.session != session {
                            talk.composer.project = project_of(route, bar, id, None);
                            talk.hand_over(composer::Composer::new(session.as_deref()));
                        }
                    }
                    talk.set_shows(self.steps, &self.hides);
                    if let Some((_, _, at)) = self.led.as_ref().filter(|(r, terminal, _)| r.same(route) && *terminal == id) {
                        talk.led_to(*at);
                    }
                    if let Some((.., step)) = self.leads.take_if(|(r, terminal, _)| r.same(route) && *terminal == id) {
                        talk.go_to_work(&step);
                    }
                    talks.push(talk);
                    redraw = true;
                }
            }
        }
        // Its Terminal in sight in its place shows what is said there, too.
        for talk in talks.iter_mut() {
            let in_sight = talk.route.same(route) && bar.panes().iter().any(|pane| pane.id == talk.terminal);
            talk.comes_to_sight(in_sight, self.opens);
            redraw |= talk.looked_at(self.in_front && in_sight);
        }
        if !wake {
            // What a person had open there may be closed now.
            talks.iter_mut().for_each(|talk| talk.renew(view));
            return redraw;
        }
        // A closed tab's chat goes, and all it held with it: what was
        // written for its questions is in its field, kept on the disk.
        let before = talks.len();
        let mut gone = Vec::new();
        // One that can still come back stays as it is, and so does one of the
        // computer in front until there is another way to it.
        for mut t in talks.extract_if(.., |t| t.route.retired() && !t.route.same(route) || !route.stale() && t.route.same(route) && !bar.closes(t.terminal) && bar.chat_of(t.terminal).is_none() && bar.talk_of(t.terminal).is_none() && !t.changes_there()) {
            gone.push((t.route.clone(), t.terminal, t.session.clone().filter(|_| t.followed), t.let_go_of_asks()));
        }
        left_asks(&mut self.asks_left, gone);
        self.closed |= talks.len() < before;
        for talk in talks.iter_mut() {
            let visible = talk.route.same(route) && shown.contains(&talk.terminal);
            talk.even = visible && self.even;
            if !visible {
                talk.film_stands();
            }
            redraw |= talk.glance_goes_on(view, visible) && visible;
            if visible {
                let ws = bar.projects.workspace(talk.terminal);
                let busy = ws.is_some_and(|ws| !bar.at_work_in(&ws.folder).is_empty());
                redraw |= talk.follow_branch(route, ws, busy);
            }
            if visible && (talk.moves_on() | talk.side_moves()) {
                view.request_frame();
                redraw = true;
            }
            if talk.poll() | talk.sends_once_ready() {
                redraw |= visible;
                // A page whose file came only after the press comes in front
                // where its person still has this chat there, and does not
                // write: elsewhere it stands on its card.
                let waits = visible && self.in_front && bar.focus() == Some(talk.terminal) && talk.typed.is_none_or(|at| at.elapsed() > asking::GUARD);
                self.wants.extend(talk.wants.extract_if(.., |want| matches!(want, Want::Picture(..) | Want::CopyPicture(..) | Want::SavePicture(..) | Want::Bring { .. } | Want::Stays { .. } | Want::Open(..) | Want::Pull(..) | Want::Page(..) | Want::Exported(..) | Want::PageTold(..) | Want::PlanFile(..) | Want::Takeback(takeback::Ask::Brought { .. }))).filter(|want| waits || !matches!(want, Want::Page(_, page) if page.late)));
                if let Some(says) = talk.tip_anew().filter(|_| visible) {
                    view.tip_says(&says);
                }
                if let Some(open) = &mut talk.panel {
                    open.panel.state(&talk.conv.state);
                    open.panel.follows(&talk.conv);
                }
            }
            talk.composer.return_waits = self.return_waits;
            talk.after_sending = self.after_sending;
            if talk.route.same(route) {
                talk.beside = bar.stands_beside(talk.terminal, talk.folder()).map(|at| at.folder).collect();
                let project = project_of(route, bar, talk.terminal, talk.composer.project.clone());
                if talk.composer.project != project {
                    // Known only now, or another one: its drafts are not counted yet.
                    talk.composer.project = project;
                    talk.composer.parked = usize::MAX;
                }
                let changes = chips::parked_changes();
                if talk.composer.parked == usize::MAX || talk.composer.parked_seen != changes {
                    talk.composer.parked = talk.composer.project.as_ref().map_or(0, |(computer, project)| chips::Parked::of(computer, project).drafts.len());
                    talk.composer.parked_seen = changes;
                    redraw |= visible;
                }
            }
            // What was put in its field before it was made.
            if talk.conv.ready {
                let mut at = 0;
                while at < self.fills.len() {
                    if self.fills[at].1 == talk.terminal && self.fills[at].0.same(&talk.route) {
                        let (_, _, fill) = self.fills.remove(at);
                        talk.fill(&fill);
                        redraw = true;
                    } else {
                        at += 1;
                    }
                }
            }
            // The draft as the chat's program tells it, and what is written
            // here, once nothing was typed for a moment.
            if talk.conv.drafts_new {
                talk.heard_draft();
                redraw |= visible;
            }
            talk.say_draft(false);
            if visible {
                redraw |= talk.spells(self.spells);
                talk.asks_commands();
            }
            if talk.composer.menu.is_some() || talk.files_coming.is_some() || visible && talk.names_files() {
                let before = talk.files_coming.is_some();
                let there = talk.route.same(route).then_some((bar, talk.terminal));
                talk.read_files(view, |folder| there.map(|(bar, id)| bar.folders_beside(id, folder)).unwrap_or_default());
                redraw |= before && talk.files_coming.is_none();
            }
            if visible && let Some(end) = talk.guard_ends() {
                view.waker().wake_after(end.saturating_duration_since(Instant::now()) + Duration::from_millis(5));
            }
            match talk.lost_yet(Instant::now()) {
                Ok(says) => redraw |= says && visible,
                Err(left) => view.waker().wake_after(left + Duration::from_millis(5)),
            }
            // What was chosen and written for its questions is kept beside
            // its draft; questions an earlier window kept that were not
            // asked again leave their words in the field (0.31).
            if talk.settle_kept_asks() && talk.conv.ready {
                view.waker().wake_after(Duration::from_millis(500));
            }
            talk.keep_asks();
            if let Some(next) = talk.read_again() {
                view.waker().wake_after(next + Duration::from_millis(5));
            }
            // What an earlier window sent and heard no answer to.
            talk.settle_sent();
            // The effort a key stepped to, once no further step comes.
            let (changed, next) = talk.settle_level(false);
            redraw |= changed && visible;
            if let Some(next) = next {
                view.waker().wake_after(next + Duration::from_millis(5));
            }
            // The notes on a plan: those another window wrote, and what
            // becomes of those whose plan is asked about no more.
            let (changed, next) = talk.follow_notes();
            redraw |= changed && visible;
            if let Some(next) = next {
                view.waker().wake_after(next + Duration::from_millis(5));
            }
            // A question in sight a moment after it was told goes once its
            // moment is over, and leaves what was written for it (0.30.2).
            if talk.lingering.is_some() {
                talk.follow_ask();
                redraw |= visible && talk.lingering.is_none();
                if let Some(end) = talk.linger_ends() {
                    view.waker().wake_after(end.saturating_duration_since(Instant::now()) + Duration::from_millis(5));
                }
            }
            // A panel's question no answer came to says so in time.
            if let Some(open) = &mut talk.panel {
                let (changed, next) = open.panel.tick();
                redraw |= changed && visible;
                if visible && let Some(next) = next {
                    view.waker().wake_after(next.saturating_duration_since(Instant::now()) + Duration::from_millis(5));
                }
            }
            talk.renew(view);
            // A turn that failed for want of a sign-in goes on once that is
            // through, wherever the person is by then.
            let signing = talk.follow_sign_in(&view.waker());
            if talk.follow_begun() {
                redraw |= visible;
                // Its page opens and its code is copied with no event here.
                let begun = talk.wants.extract_if(.., |want| matches!(want, Want::Clipboard(_) | Want::OpenOutside(..))).collect();
                Self::gives(view, begun, &mut self.wants);
            }
            if let Some(wait) = signing {
                view.waker().wake_after(wait + Duration::from_millis(5));
            }
            if !visible && signing.is_none() && talk.seen.elapsed() > REST && !talk.resting() && talk.composer.once.is_none() {
                talk.rest();
                talk.slims();
            }
        }
        // It can be drawn now, or it takes too long to wait for.
        if let Some((id, since)) = self.turning
            && (since.elapsed() >= TURN || !shown.contains(&id) || talks.iter().any(|t| t.terminal == id && t.route.same(route) && (t.conv.ready || t.lost.is_some())))
        {
            self.turning = None;
            redraw = true;
        }
        redraw
    }

    /// The field of the chat of Terminal `terminal`, on a computer: talking
    /// writes in it (voice, 0.29).
    pub fn composer(&mut self, route: &Connection, terminal: u32) -> Option<&mut composer::Composer> {
        self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)).map(|t| &mut t.composer)
    }

    /// The field of the chat in Terminal `terminal` that what is said goes in.
    pub fn hears_in(&mut self, route: &Connection, terminal: u32) -> Option<&mut crate::app::multiline::Editor> {
        self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)).map(view::Talk::hears_in)
    }

    /// What was said into the chat in Terminal `terminal` goes in its field,
    /// and with `sends` it goes to the agent, as by Return. Whether it went in.
    /// What that asks of the window is there at once, but only of a chat still
    /// `in_front`: nobody is led on from where they went meanwhile.
    pub fn said(&mut self, route: &Connection, terminal: u32, words: &str, sends: bool, in_front: bool) -> bool {
        let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) else { return false };
        let landed = talk.lands(words, sends && in_front);
        if in_front {
            self.wants.append(&mut talk.wants);
        } else {
            talk.wants.retain(|want| !matches!(want, Want::Onward));
        }
        landed
    }

    /// The chat in Terminal `terminal` shows nothing of what was being said.
    pub fn shows_nothing_said(&mut self, route: &Connection, terminal: u32) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) {
            talk.shows_nothing_said();
        }
    }

    /// Whether a key alone would answer the question of the chat in front.
    pub fn would_answer(&self, route: &Connection, bar: &Bar, key: &desktop::window::Key) -> bool {
        let Some(id) = self.target(route, bar, None).map(|shown| shown.id) else { return false };
        self.talks.borrow().iter().any(|talk| talk.terminal == id && talk.route.same(route) && talk.would_answer(key))
    }

    /// Which chat something is being said into now, and whether that is a
    /// recording of before, heard again.
    pub fn saying(&mut self, into: Option<(&Connection, u32, bool)>) {
        for talk in self.talks.get_mut() {
            match into.filter(|(route, terminal, _)| talk.terminal == *terminal && talk.route.same(route)) {
                Some((.., again)) if !talk.saying => talk.begins_saying(again),
                None if talk.saying => talk.ends_saying(),
                _ => {}
            }
        }
    }

    /// What is read aloud of which chat now, for it to show that.
    pub fn reads(&self, read: Option<(&crate::app::aloud::Of, crate::app::aloud::Shown)>) {
        self.reads_here.set(false);
        for talk in self.talks.borrow_mut().iter_mut() {
            let its = read.as_ref().filter(|(of, _)| talk.terminal == of.chat && talk.route.same(&of.route));
            talk.reads(its.map(|(_, shown)| shown.clone()));
        }
    }

    /// Whether the bar of what is read stands in one of them, as they were
    /// drawn last.
    pub fn reads_in_sight(&self) -> bool {
        self.reads_here.get()
    }

    /// Whether the chat in front has the keys for its text.
    pub fn typing(&self, route: &Connection, bar: &Bar) -> bool {
        bar.selection().is_some_and(|id| self.shows(route, bar, id) == Some(true))
    }

    /// The chat Pane a point is in, or the one keys go to: from the moment
    /// it was chosen, also while the Terminal is still in sight.
    fn target<'b>(&self, route: &Connection, bar: &'b Bar, point: Option<(f64, f64)>) -> Option<&'b Shown> {
        self.shown(route, bar).find(|s| match point {
            Some((x, y)) => self.covers(route, bar, s.id) && s.part.contains(x, y) && !bar.line_passes(s.id, x, y),
            None => bar.selection() == Some(s.id) && self.shows(route, bar, s.id) == Some(true),
        })
    }

    /// What the cards on the screen show has been seen there, as the window's
    /// tests see it when it is told to them: a press from now on is for it.
    pub fn seen(&mut self) {
        for asking in self.talks.get_mut().iter_mut().filter_map(|talk| talk.asking.as_mut()) {
            asking.came = None;
        }
    }

    /// Whether the pointer was pressed in a chat and is held still.
    pub fn held(&self) -> bool {
        self.held.is_some()
    }

    /// The pointer is pressed anew, wherever that is.
    pub fn let_go(&mut self) {
        self.held = None;
    }

    /// The pointer moved, whatever takes that: a chat it is over no more
    /// shows nothing under it, as the "+" beside a plan's line.
    pub fn pointed(&mut self, view: View, route: &Connection, bar: &Bar, event: &Event) {
        if let Event::Mouse(m) = event
            && m.kind == MouseKind::Moved
        {
            let over = self.target(route, bar, Some((m.x, m.y))).map(|shown| shown.id);
            self.left_by_pointer(view, over);
        }
    }

    /// Nothing is lit in any chat but `over`.
    fn left_by_pointer(&mut self, view: View, over: Option<u32>) {
        for t in self.talks.get_mut().iter_mut().filter(|t| over != Some(t.terminal)) {
            if t.hover.take().is_some() | t.dock_hover.take().is_some() | t.over.take().is_some() | t.plans.over.take().is_some() | t.composer.editor.point_at(None) | t.glance_left() {
                view.tool_tip(None);
                view.request_frame();
            }
        }
    }

    /// Takes an event for a chat, if one is its; Some(Some(id)) asks the
    /// window to bring Pane `id` in front. `files` are those of the
    /// workspace in front, for "@".
    pub fn input(&mut self, view: View, route: &Connection, bar: &Bar, event: &Event, scale: f64, files: Option<std::sync::Arc<crate::review::files::Catalog>>) -> Option<Option<u32>> {
        let point = match event {
            Event::Mouse(m) => Some((m.x, m.y)),
            Event::Scroll(s) => Some((s.x, s.y)),
            Event::Pinch(p) => Some((p.x, p.y)),
            Event::Drop { x, y, .. } => Some((*x, *y)),
            Event::Key(_) | Event::Text(_) | Event::Paste(_) | Event::Copy | Event::Command(_) | Event::Marked { .. } => None,
            Event::Focus(false) | Event::Left => {
                self.left_by_pointer(view, None);
                return None;
            }
            _ => return None,
        };
        let shown = *match event {
            // A pointer that is held stays with the chat it was pressed in,
            // wherever it goes: what it chooses there goes on, and is let go
            // there.
            Event::Mouse(m) if self.held.is_some() && matches!(m.kind, MouseKind::Dragged | MouseKind::Up) => {
                self.shown(route, bar).find(|s| self.held == Some(s.id) && self.covers(route, bar, s.id))?
            }
            _ => self.target(route, bar, point)?,
        };
        if let Event::Mouse(m) = event {
            match m.kind {
                MouseKind::Down => self.held = Some(shown.id),
                MouseKind::Up => self.held = None,
                _ => {}
            }
        }
        let talks = self.talks.get_mut();
        let talk = talks.iter_mut().find(|t| t.terminal == shown.id && t.route.same(route))?;
        // Those of the Files panel, until they are read for an "@".
        if talk.files.is_none() && files.is_some() {
            talk.files = files;
            talk.knows_names();
        }
        if talk.glance.is_some() {
            let frame = Self::frame(talk, &shown, scale);
            if talk.glance_input(view, &frame, event) {
                let down = matches!(event, Event::Mouse(m) if m.kind == MouseKind::Down && m.button == 0);
                Self::hand_over(view, talk, &mut self.wants);
                return Some((down && bar.selection() != Some(shown.id)).then_some(shown.id));
            }
        }
        if let Some(took) = talk.side_input(view, &shown, scale, event) {
            if took.draws || !talk.wants.is_empty() {
                Self::hand_over(view, talk, &mut self.wants);
            }
            return Some((took.down && bar.selection() != Some(shown.id)).then_some(shown.id));
        }
        let frame = Self::frame(talk, &shown, scale);
        if talk.pictured_input(view, &frame, event) {
            let down = matches!(event, Event::Mouse(m) if m.kind == MouseKind::Down && m.button == 0);
            self.wants.append(&mut talk.wants);
            return Some((down && bar.selection() != Some(shown.id)).then_some(shown.id));
        }
        let _size = size::held();
        let scale = frame.scale;
        let mut focus = None;
        let by_control = if cfg!(target_os = "linux") { of_the_menu(event) } else { None };
        // What is typed, dropped or pressed takes the keyboard from the
        // conversation back to the field.
        let writes = match event {
            Event::Text(_) | Event::Paste(_) | Event::Drop { .. } => true,
            Event::Marked { text, .. } => !text.is_empty(),
            Event::Mouse(m) => m.kind == MouseKind::Down,
            _ => false,
        };
        if writes && talk.walk_off() {
            view.request_frame();
        }
        match by_control.as_ref().unwrap_or(event) {
            Event::Mouse(m) => {
                if m.kind == MouseKind::Down && m.button == 0 && bar.selection() != Some(shown.id) {
                    focus = Some(shown.id);
                }
                // Each press begins anew, however the one before it ended.
                if m.kind == MouseKind::Down {
                    talk.end_selecting();
                }
                // One beside the note that is written keeps it: at once where
                // it is on the field or what is around it, as the rest of the
                // chat stands where it is until the press is done.
                if talk.note_mouse(m, scale) || talk.mouse_on_card(m, scale) {
                    view.request_frame();
                    return Some(focus);
                }
                // The line over the field of a chat its plan stopped.
                if talk.going_input(view, m) {
                    self.wants.append(&mut talk.wants);
                    return Some(focus);
                }
                let in_dock = talk.dock_at(m.x, m.y).is_some() || talk.card_at(m.x, m.y).is_some() || talk.dock.card.contains(m.x, m.y) || talk.panel_at(m.x, m.y);
                if m.kind == MouseKind::Moved {
                    // A panel lights what the pointer is over.
                    if talk.panel_at(m.x, m.y) || talk.panel_pointer.is_some_and(|(x, y)| talk.panel_at(x, y)) {
                        talk.panel_pointer = Some((m.x, m.y));
                        view.request_frame();
                    }
                    let card = talk.card_at(m.x, m.y);
                    if talk.card_hover != card {
                        talk.looks_at(card.as_ref());
                        talk.card_hover = card.clone();
                        view.request_frame();
                    }
                    // A waiting message under the pointer shows what can be
                    // done with it.
                    if talk.slot_hover_at(m.x, m.y) {
                        view.request_frame();
                    }
                    let dock = talk.dock_at(m.x, m.y);
                    let thing = talk.thing_at(m.x, m.y, scale);
                    if talk.composer.editor.point_at(thing.as_ref()) {
                        view.request_frame();
                    }
                    let hit = if dock.is_some() || card.is_some() { None } else { talk.hit(&frame, m.x, m.y) };
                    let read = match &hit {
                        Some(Hit::Read(spot)) => Some(spot.clone()),
                        _ => None,
                    };
                    if talk.reading.hover != read {
                        talk.messages.hovers(read.as_ref());
                        talk.reading.hover = read;
                        view.request_frame();
                    }
                    desktop::window::set_pointer(match (&dock, &hit) {
                        _ if card.is_some() => Pointer::Link,
                        (Some(composer::Press::Field), _) if thing.as_ref().is_some_and(|thing| talk.opens_thing(thing)) => Pointer::Link,
                        _ if talk.card_field_at(m.x, m.y) => Pointer::Text,
                        // On the bar beside its words it is no place in them.
                        (Some(composer::Press::Field), _) => {
                            let place = talk.field_place();
                            if talk.field().on_bar(m.x, m.y, place, scale) { Pointer::Arrow } else { Pointer::Text }
                        }
                        (Some(composer::Press::Said), _) if talk.composer.said_in().is_none() => Pointer::Arrow,
                        (Some(_), _) => Pointer::Link,
                        (None, Some(Hit::Read(reading::Spot::Card | reading::Spot::Messages))) => Pointer::Arrow,
                        (None, Some(Hit::Read(reading::Spot::Sought))) => Pointer::Text,
                        (None, Some(Hit::Plan(plan_notes::Spot::Card(_, Press::Body)))) => if talk.note_field_at(m.x, m.y) { Pointer::Text } else { Pointer::Arrow },
                        (None, Some(Hit::Act(_) | Hit::Link(_) | Hit::File(..) | Hit::InFiles(..) | Hit::Copy(_) | Hit::Picture(..) | Hit::Film(..) | Hit::Load(_) | Hit::Drawing(..) | Hit::Part(..) | Hit::Jump | Hit::Chosen(_) | Hit::Read(_) | Hit::Plan(_))) => Pointer::Link,
                        (None, Some(Hit::Page(_, page))) => if talk.page_opens(&page.file) { Pointer::Link } else { Pointer::Arrow },
                        (None, Some(Hit::Web(id, page))) => if talk.page_ended(id, page) { Pointer::Link } else { Pointer::Arrow },
                        (None, Some(Hit::Grip(_))) => Pointer::ResizeDown,
                        (None, Some(Hit::Text(_))) => Pointer::Text,
                        (None, None) => Pointer::Arrow,
                    });
                    let lit = hit.filter(|h| !matches!(h, Hit::Text(_)) && !matches!(h, Hit::Web(id, page) if !talk.page_ended(id, page)));
                    let dock = dock.filter(|d| *d != composer::Press::Field);
                    let over = if dock.is_some() || in_dock { None } else { talk.over_at(&frame, m.x, m.y) };
                    let panel_tip = if talk.panel_at(m.x, m.y) { talk.panel.as_ref().and_then(|open| open.panel.tip(m.x, m.y)) } else { talk.card_tip(m.x, m.y).or_else(|| thing.map(|thing| thing.whole).filter(|whole| !whole.is_empty())) };
                    if talk.hover != lit || talk.dock_hover != dock || talk.panel_tip != panel_tip || talk.over != over {
                        // The picture of a button says little: it has words.
                        view.tool_tip(match (&dock, &lit) {
                            _ if panel_tip.is_some() => panel_tip.clone(),
                            (Some(composer::Press::Room), _) => talk.fullness(),
                            (Some(composer::Press::Shorten), _) => talk.cold_said(),
                            // Why the model cannot change here (write); else the
                            // chip's dot in words, where the plan runs low (profiles).
                            (Some(composer::Press::Model), _) => talk.model_tip().or_else(|| talk.held_by.as_ref().filter(|held| composer::low(held.left) && !held.said.is_empty()).map(|held| crate::app::new_tab::capital_first(&held.said))),
                            (Some(composer::Press::Access | composer::Press::Mode), _) => talk.not_now("mode").or_else(|| talk.sleeps().map(str::to_owned)),
                            (_, Some(Hit::Act(act))) => talk.tip_of(act),
                            (_, Some(Hit::Read(reading::Spot::More))) => Some("More: find, fork, continue elsewhere, the steps shown and the agent's panels".to_owned()),
                            (_, Some(Hit::Read(reading::Spot::Title))) => Some("What this conversation holds; a double click renames it".to_owned()),
                            (_, Some(Hit::Read(reading::Spot::Rename))) => Some("Rename".to_owned()),
                            (_, Some(Hit::Jump)) => Some("Go to the end (View, Scroll to Bottom)".to_owned()),
                            (_, Some(Hit::Chosen(does))) => Some(does.tip().to_owned()),
                            (_, Some(Hit::Plan(plan_notes::Spot::Line(..)))) => Some("Add a note".to_owned()),
                            (_, Some(Hit::Drawing(_, press))) => press.tip(),
                            (_, Some(Hit::Part(id, press))) => talk.tip_of_part(id, press),
                            (_, Some(Hit::Page(_, page))) => talk.tip_of_page(&page.file),
                            (_, Some(Hit::Copy(text))) => talk.tip_of_copy(text),
                            (_, Some(Hit::File(path, line))) => Some(talk.tip_of_file(path, *line)),
                            (_, Some(Hit::Picture(id, n))) => talk.tip_of_picture(id, *n),
                            (_, Some(Hit::Film(id, n, part))) => talk.tip_of_film(id, *n, *part),
                            (_, Some(Hit::Link(link))) => talk.tip_of_link(link),
                            (_, Some(Hit::Read(reading::Spot::Line(part)))) => Some(talk.line_tip(part)),
                            (Some(composer::Press::TryFile(_)), _) => Some("Try Again".to_owned()),
                            (Some(composer::Press::MarkUp(_)), _) => Some("Mark up this picture: boxes, arrows, words, covers".to_owned()),
                            (Some(composer::Press::Look(n)), _) => talk.composer.files.get(*n).and_then(|file| packed::says(&file.own().to_string_lossy())).or_else(|| Some("Look at this file".to_owned())),
                            (Some(composer::Press::Parked), _) => Some(if cfg!(target_os = "linux") { "Drafts put aside in this project: Ctrl+S puts the field aside" } else { "Drafts put aside in this project: ⌘S puts the field aside" }.to_owned()),
                            (Some(composer::Press::Larger), _) => Some(if talk.composer.fills.get() { "Smaller Field (Esc)" } else { "Larger Field" }.to_owned()),
                            // The icon buttons say what they are, with
                            // their keys.
                            (Some(composer::Press::Plus), _) if talk.helper() => Some(if talk.dock.folded { "Add a file’s path, choose what the Helper may do" } else { "Add a file’s path" }.to_owned()),
                            (Some(composer::Press::Plus), _) if talk.dock.folded => Some("Add pictures, files or folders, choose the model and what the agent may do".to_owned()),
                            (Some(composer::Press::Plus), _) => Some("Add pictures, files or folders".to_owned()),
                            (Some(composer::Press::Send), _) => {
                                let held = held_in(talk.field());
                                let (key, onward) = if cfg!(target_os = "linux") { (key_named(held), "Ctrl+Alt+Return") } else { (key_signed(held), "⌥⌘↩") };
                                Some(format!("Send ({key}), or send and go to the next waiting agent ({onward})"))
                            }
                            (Some(composer::Press::Said), _) => talk.composer.said_in().map(|file| format!("Open {file} (→)")),
                            (Some(composer::Press::Stop), _) => Some(if talk.folded() { "Stop" } else { "Stop (Esc)" }.to_owned()),
                            // The first to go has a key of its own.
                            (Some(composer::Press::SendNow(id)), _) if talk.queued().first().is_some_and(|(first, _)| first == id) => Some(format!("Send it now ({})", writing::FIRST_NOW)),
                            (Some(composer::Press::Edit(id)), _) if talk.comes_up(id) => Some(format!("Edit ({} with the field empty)", if cfg!(target_os = "linux") { "Up" } else { "↑" })),
                            (Some(composer::Press::Edit(_)), _) => Some("Edit".to_owned()),
                            (Some(composer::Press::Whole(id)), _) => Some(if talk.waiting_open(id) { "Show Less" } else { "Show All" }.to_owned()),
                            (Some(composer::Press::Unqueue(_)), _) => Some("Don't Send".to_owned()),
                            (Some(composer::Press::Unquote(_)), _) => Some("Remove this quote".to_owned()),
                            (Some(composer::Press::Unfile(_)), _) => Some("Remove this file".to_owned()),
                            (Some(composer::Press::SendAll), _) => Some(talk.sends_all().to_owned()),
                            (Some(composer::Press::Aloud(bar)), _) => talk.read_tip(*bar),
                            // A step that opens nothing says when it was, too.
                            (None, None) => over.as_ref().and_then(|id| talk.tip_of_step(id)),
                            _ => None,
                        }.as_deref());
                        talk.hover = lit;
                        talk.points();
                        talk.dock_hover = dock;
                        talk.panel_tip = panel_tip;
                        view.request_frame();
                    }
                    if talk.over != over {
                        talk.over = over;
                        view.request_frame();
                    }
                    let lines = if in_dock { None } else { talk.plan_lines_at(&frame, m.x, m.y) };
                    if talk.plans.over != lines {
                        talk.plans.over = lines;
                        view.request_frame();
                    }
                    return Some(None);
                }
                if m.button == 0 && (talk.point_in_name(&frame, m) || talk.point_in_messages(&frame, m)) {
                    talk.selection = None;
                    view.request_frame();
                    return Some(focus);
                }
                if m.kind == MouseKind::Down && m.button == 0 {
                    let hit = if in_dock { None } else { talk.hit(&frame, m.x, m.y) };
                    // Leaving the name written anew keeps it.
                    if talk.reading.renaming.is_some() {
                        talk.keep_renaming();
                    }
                    // A press outside a card that is open puts it away.
                    if talk.read_put_away(hit.as_ref()) {
                        Self::hand_over(view, talk, &mut self.wants);
                        return Some(focus);
                    }
                    if m.clicks == 2 && hit == Some(Hit::Read(reading::Spot::Title)) {
                        talk.start_renaming();
                        Self::hand_over(view, talk, &mut self.wants);
                        return Some(focus);
                    }
                }
                // A right click in the field, on a word that is marked.
                if m.kind == MouseKind::Down && m.second() && talk.dock_at(m.x, m.y) == Some(composer::Press::Field) && talk.spelled_at(m.x, m.y, scale) {
                    Self::hand_over(view, talk, &mut self.wants);
                    return Some(focus);
                }
                // A right click on a conversation to go on with: its menu.
                if m.kind == MouseKind::Down && m.second() && let Some(composer::Press::Resume(n)) = talk.dock_at(m.x, m.y) {
                    talk.resume_menu_of(n);
                    Self::hand_over(view, talk, &mut self.wants);
                    return Some(focus);
                }
                // A right click on words that are chosen: what the bar at them
                // has, which goes (0.55). Elsewhere it is about what is there.
                if m.kind == MouseKind::Down && m.second() && !in_dock {
                    let hit = talk.hit(&frame, m.x, m.y);
                    if talk.about_chosen(&frame, hit.as_ref(), m.y) {
                        let lines = talk.chosen_menu();
                        talk.wants.push(Want::Pick(talk.terminal, lines, None));
                    } else {
                        // On a message its menu (`under::Message`), on a
                        // link, a file or a picture what can be done with
                        // that first.
                        let item = talk.message_at(&frame, m.x, m.y).or_else(|| talk.hides_at(&frame, m.x, m.y));
                        let over = hit.filter(|hit| matches!(hit, Hit::Link(_) | Hit::File(..) | Hit::Picture(..) | Hit::Film(..) | Hit::Load(_) | Hit::Act(Does::Pull(..) | Does::File(..) | Does::FileThere(..))));
                        if item.is_some() || over.is_some() {
                            talk.wants.push(Want::Message(talk.terminal, item, over));
                        }
                    }
                    // Either menu opens now, not at the next press.
                    Self::hand_over(view, talk, &mut self.wants);
                    return Some(None);
                }
                if !talk.selecting() && (in_dock || talk.field().field.dragging || talk.dock_pressed_any()) && talk.dock_mouse(m, scale) {
                } else {
                    let hit = talk.hit(&frame, m.x, m.y).map(|hit| with_key(hit, m.modifiers));
                    match m.kind {
                        MouseKind::Down if m.button == 0 => match hit {
                            Some(Hit::Grip(id)) => talk.takes_grip(&id, m.y, m.clicks),
                            Some(Hit::Film(id, n, films::Part::Track)) => talk.takes_track(&frame, &id, n, m.x),
                            hit => talk.mouse_down(hit, m.modifiers & modifiers::SHIFT != 0, m.clicks),
                        },
                        MouseKind::Dragged => {
                            if !talk.mouse_drag(&frame, m.x, m.y) {
                                return Some(None);
                            }
                        }
                        MouseKind::Up if m.button == 0 => {
                            talk.at_dots(&frame, hit.as_ref());
                            talk.mouse_up(hit);
                        }
                        _ => return Some(None),
                    }
                }
                if m.kind == MouseKind::Up && m.button == 0 {
                    talk.note_left();
                }
            }
            Event::Scroll(s) => {
                let step = if s.precise { 1. } else { 24. };
                // Sideways, or with Shift, a wheel moves a wide table.
                let dx = if s.modifiers & modifiers::SHIFT != 0 && s.dx == 0. { s.dy } else { s.dx };
                let field = talk.field_place();
                let in_field = if talk.writes_note() { talk.note_field_at(s.x, s.y) } else { field.contains(s.x, s.y) };
                // The menu over the field is over all else. One's own words,
                // and those of a note, scroll in their place only where they
                // are more than it shows.
                if let Some(moved) = talk.composer.scroll_menu(s.x, s.y, s.dy * step) {
                    if !moved {
                        return Some(None);
                    }
                } else if let Some(moved) = talk.roll_messages(&frame, s.x, s.y, s.dy * step).or_else(|| talk.scroll_list(&frame, s.x, s.y, s.dy * step)) {
                    if !moved {
                        return Some(None);
                    }
                } else if talk.panel_at(s.x, s.y) {
                    if let Some(open) = &mut talk.panel
                        && !open.panel.scroll(-s.dy * if s.precise { 1. } else { 24. })
                    {
                        return Some(None);
                    }
                } else if in_field && (!talk.writes_apart() || talk.field().overflows(field, scale)) {
                    talk.field().scroll(s.dy, s.precise, field, scale);
                } else if talk.card_rect.is_some_and(|r| r.contains(s.x, s.y)) {
                    let sideways = dx.abs() > s.dy.abs() || s.modifiers & modifiers::SHIFT != 0;
                    let (dx, dy) = if sideways { (dx * step, 0.) } else { (0., s.dy * step) };
                    if !talk.scroll_preview(s.x, s.y, dx, dy) {
                        talk.scroll_card(dy);
                    }
                } else if dx.abs() > s.dy.abs() || s.modifiers & modifiers::SHIFT != 0 {
                    if !talk.pan(&frame, s.x, s.y, dx * step) {
                        return Some(None);
                    }
                } else {
                    talk.scroll(&frame, s.dy * step);
                    talk.older(&frame);
                    // The sign beside a plan is at the line under the
                    // pointer, which is another now.
                    talk.plans.over = talk.plan_lines_at(&frame, s.x, s.y);
                }
            }
            // What is typed on a card for a key is not for the clipboard.
            Event::Copy if talk.types_on_card() => return Some(None),
            Event::Copy if talk.walks() && talk.selection.is_none() => {
                if let Some(text) = talk.copied_there() {
                    let _ = view.set_pasteboard_text(&text);
                }
                Self::hand_over(view, talk, &mut self.wants);
                return Some(None);
            }
            Event::Copy => {
                talk.copies_over();
                let line = talk.line_written().and_then(|line| line.selected_text().map(str::to_owned));
                let text = line.or_else(|| talk.field().field.selected_text().map(str::to_owned));
                if let Some(copied) = text.map(Copied::from).or_else(|| talk.copied()) {
                    let _ = copied.put(view);
                }
                return Some(None);
            }
            Event::Command(n) => match Command::numbered(*n)? {
                Command::SelectAll if let Some(line) = talk.line_written() => {
                    line.select_all();
                    talk.selection = None;
                }
                Command::SelectAll => {
                    let empty = if talk.writes_apart() { talk.field().field.value.is_empty() } else { talk.composer.empty() };
                    if empty || talk.selection.is_some() {
                        talk.select_all();
                    } else {
                        talk.field().select_all();
                    }
                }
                // Close Tab closes the chat's own small card alone.
                Command::CloseTerminal if talk.reading.card_open() => talk.reading.close(),
                Command::CloseTerminal if talk.messages.close() => {}
                Command::GoToSymbol => talk.seek_message(&frame),
                Command::PreviousMessage | Command::NextMessage if talk.messages.sought() => talk.step_listed(&frame, if *n == Command::PreviousMessage as isize { -1 } else { 1 }),
                Command::PageUp | Command::PageDown => talk.page_by(&frame, *n == Command::PageUp as isize, None, desktop::window::less_motion()),
                Command::PreviousMessage => {
                    talk.step_message(false);
                }
                Command::NextMessage => {
                    talk.step_message(true);
                }
                Command::AboutConversation => talk.toggle_about(reading::Anchor::Head),
                command @ (Command::ChooseModel | Command::LessEffort | Command::MoreEffort | Command::ChooseAccess | Command::NextAccess) if !talk.fieldless() => talk.by_key(command),
                Command::ScrollToTop => talk.scroll_top(&frame),
                Command::ScrollToBottom => talk.follow_end(),
                Command::ClearScrollback | Command::CopyMode => {}
                _ => return None,
            },
            Event::Key(k) if k.kind == Some(KeyKind::Down) && talk.reading.renaming.is_some() => talk.rename_key(view, k),
            Event::Key(k) if k.kind == Some(KeyKind::Down) && talk.messages.sought() => talk.message_key(&frame, view, k),
            Event::Key(k) if talk.walk_key(&frame, k, desktop::window::less_motion()) => {}
            Event::Key(k) if talk.page_key(&frame, k, scale, desktop::window::less_motion()) => {}
            Event::Key(k) if k.kind == Some(KeyKind::Down) && k.code == 0x35 && talk.reading.card_open() => talk.reading.close(),
            // The card about the conversation, open: a number pressed for it
            // puts it away, and answers nothing under it.
            Event::Key(k) if k.kind == Some(KeyKind::Down) && talk.reading.about.is_some() && talk.would_answer(k) => talk.reading.close(),
            // Option with the arrows goes from one of the person's messages
            // to the next, unless the field holds lines to move between or
            // has a waiting message to take up or to move.
            Event::Key(k)
                if k.kind == Some(KeyKind::Down)
                    && matches!(k.code, 0x7e | 0x7d)
                    && k.modifiers & (modifiers::OPTION | modifiers::COMMAND | modifiers::CONTROL | modifiers::SHIFT) == modifiers::OPTION
                    && !k.composing
                    && !talk.writes_apart()
                    && !talk.composer.text().contains('\n')
                    && !talk.moves_what_waits(k.code == 0x7e) =>
            {
                talk.step_message(k.code == 0x7d);
            }
            // Words chosen in the conversation have Esc before a card that
            // asks: it would answer that.
            Event::Key(k) if k.kind == Some(KeyKind::Down) && k.code == 0x35 && !k.composing && talk.selection.is_some() && talk.open_ask().is_some() => {
                talk.selection = None;
                talk.end_selecting();
            }
            // So have the lines of a plan that a press goes on to choose.
            Event::Key(k) if k.kind == Some(KeyKind::Down) && k.code == 0x35 && !k.composing && talk.choosing_lines() => talk.choose_no_lines(),
            // Any other key is the field's, and the keyboard with it; and
            // where that has nothing for Tab, it goes on to the buttons.
            Event::Key(k) if k.kind == Some(KeyKind::Down) => {
                talk.selection = None;
                talk.walk_off();
                if !talk.key(view, k, scale) && stops::goes_on(k) {
                    talk.tab_on(&frame);
                }
            }
            Event::Text(text) if talk.reading.renaming.is_some() => talk.rename_type(text),
            Event::Paste(text) if talk.reading.renaming.is_some() => talk.rename_type(text),
            Event::Text(text) | Event::Paste(text) if talk.messages.sought() => talk.message_typed(text, matches!(event, Event::Paste(_))),
            Event::Text(_) | Event::Paste(_) | Event::Marked { .. } | Event::Drop { .. } if talk.fieldless() => {}
            Event::Text(text) => {
                talk.selection = None;
                talk.insert(text);
                if self.spells {
                    talk.replaces(text);
                }
            }
            Event::Paste(text) => match view.pasteboard_files() {
                // Files copied in the Finder go along, as dropped ones.
                files if !files.is_empty() && !talk.writes_apart() => talk.attach(&files),
                _ => {
                    let page = view.pasteboard_html();
                    talk.paste_of(text, page.as_deref());
                    if talk.takes_pictures_beside() {
                        let pictures = pasted_pictures::beside(view, page.as_deref());
                        if !pictures.is_empty() {
                            talk.attach(&pictures);
                        }
                    }
                }
            },
            Event::Marked { text, selected } if let Some(line) = talk.line_written() => {
                line.composing = text.clone();
                line.composing_cursor = *selected;
            }
            Event::Marked { text, selected } => {
                if !text.is_empty() {
                    talk.over_question();
                }
                let field = &mut talk.field().field;
                field.composing = text.clone();
                field.composing_cursor = *selected;
            }
            Event::Drop { items, .. } => talk.take_dropped(items),
            // Nothing else reaches the Terminal under it.
            _ => return Some(None),
        }
        let id = talk.terminal;
        talk.read_files(view, |folder| bar.folders_beside(id, folder));
        Self::hand_over(view, talk, &mut self.wants);
        Some(focus)
    }

    /// What a chat asked the window to do, for the window; the clipboard at
    /// once.
    fn hand_over(view: View, talk: &mut Talk, wants: &mut Vec<Want>) {
        Self::gives(view, std::mem::take(&mut talk.wants), wants);
        view.request_frame();
    }

    fn gives(view: View, of: Vec<Want>, wants: &mut Vec<Want>) {
        for want in of {
            match want {
                Want::Clipboard(text) => {
                    let _ = view.set_pasteboard_text(&text);
                }
                Want::Words(copied) => {
                    let _ = copied.put(view);
                }
                want => wants.push(want),
            }
        }
    }

    /// The page of a chat calls a tool: its place, its number as it is open
    /// and that of the call.
    pub fn page_calls(&mut self, route: &Connection, terminal: u32, (spot, page, call): (u32, u32, f64), asks: &crate::chat::js::J) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) {
            talk.page_calls(spot, page, call, asks);
            // Where it cannot be asked now, the page hears so at once.
            self.wants.extend(talk.wants.extract_if(.., |want| matches!(want, Want::PageTold(..))));
        }
    }

    /// Goes to the part of the page at `spot` that is so far down that.
    pub fn page_leads(&mut self, route: &Connection, terminal: u32, spot: u32, at: f64) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) {
            talk.page_leads(spot, at);
        }
    }

    /// Does what a press on `hit` does in the chat of `terminal`.
    pub fn press_hit(&mut self, view: View, route: &Connection, terminal: u32, hit: &Hit) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) {
            talk.press(hit);
            Self::hand_over(view, talk, &mut self.wants);
        }
    }

    /// What a turn of the chat of `terminal` changed in a file, read by what
    /// `call` asks for: none where its repository is no longer there.
    pub fn read_file(&mut self, route: &Connection, terminal: u32, turn: String, file: File, call: Option<crate::review::Call>) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) {
            talk.read_file(turn, file, call);
        }
    }

    /// The way to file `n` of those a turn changed, and whether it is there.
    pub fn file_of_turn(&self, route: &Connection, terminal: u32, turn: &str, n: usize) -> Option<(String, bool)> {
        self.talks.borrow().iter().find(|t| t.terminal == terminal && t.route.same(route))?.file_of_turn(turn, n)
    }

    /// The keyboard goes to the conversation of the chat in front, or back to
    /// its field; whether there is one to go to.
    pub fn walk(&mut self, view: View, route: &Connection, bar: &Bar, scale: f64, on: bool) -> bool {
        let Some(shown) = self.target(route, bar, None).copied() else { return false };
        let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == shown.id && t.route.same(route)) else { return false };
        let frame = Self::frame(talk, &shown, scale);
        let _size = size::held();
        view.request_frame();
        if on { talk.walk(&frame) } else { talk.walk_off() }
    }

    /// Whether the conversation of the chat in front has the keyboard; none
    /// where no chat is in front.
    pub fn walks(&self, route: &Connection, bar: &Bar) -> Option<bool> {
        let id = self.target(route, bar, None)?.id;
        self.talks.borrow().iter().find(|t| t.terminal == id && t.route.same(route)).map(Talk::walks)
    }

    /// What a screen reader is told of each chat that shows, and what a press
    /// by it does: the Terminal it is of, and what is pressed there.
    pub fn heard(&mut self, route: &Connection, bar: &Bar, scale: f64) -> Vec<(desktop::window::heard::Heard, Option<(u32, heard::Pressed)>)> {
        let shown: Vec<Shown> = self.shown(route, bar).filter(|shown| self.covers(route, bar, shown.id)).copied().collect();
        let mut all = vec![];
        let _size = size::held();
        for shown in shown {
            let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == shown.id && t.route.same(route)) else { continue };
            let frame = Self::frame(talk, &shown, scale);
            all.extend(talk.heard(&frame).into_iter().map(|(heard, does)| (heard, does.map(|does| (shown.id, does)))));
        }
        all
    }

    /// Does what a press by a screen reader in the chat of `terminal` is for.
    pub fn press_heard(&mut self, view: View, route: &Connection, bar: &Bar, scale: f64, (terminal, what): &(u32, heard::Pressed)) {
        let Some(shown) = self.shown(route, bar).find(|shown| shown.id == *terminal).copied() else { return };
        let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == shown.id && t.route.same(route)) else { return };
        let frame = Self::frame(talk, &shown, scale);
        let _size = size::held();
        talk.press_heard(&frame, what);
        Self::hand_over(view, talk, &mut self.wants);
    }

    /// What is new in the chat in front, as a screen reader is to say it.
    pub fn news(&mut self, route: &Connection, bar: &Bar, how: crate::settings::Speaks, now: Instant) -> Vec<String> {
        let Some(id) = self.target(route, bar, None).map(|shown| shown.id) else { return vec![] };
        self.talks.get_mut().iter_mut().find(|t| t.terminal == id && t.route.same(route)).map(|talk| talk.news(how, now)).unwrap_or_default()
    }

    /// The whole path of a file the agent of `terminal` named, and whether a
    /// press on it opens it.
    pub fn file_named(&self, route: &Connection, terminal: u32, path: &str) -> Option<(String, bool)> {
        self.talks.borrow().iter().find(|t| t.terminal == terminal && t.route.same(route)).map(|talk| talk.file_named(path))
    }

    /// Whether Files can open a file the agent of `terminal` named.
    pub fn opens_in_files(&self, route: &Connection, terminal: u32, path: &str) -> bool {
        self.talks.borrow().iter().any(|t| t.terminal == terminal && t.route.same(route) && t.opens_in_files(path))
    }

    /// A file the window found for the chat of `terminal` opens over it.
    pub fn put_glance(&mut self, route: &Connection, terminal: u32, of: glance::Looked) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) {
            talk.put_glance(of);
        }
    }

    /// Whether a file stands over the chat of `terminal`, and the lines
    /// chosen in it, as a quote.
    pub fn glance_quote(&self, route: &Connection, terminal: u32) -> Option<Option<chips::Quote>> {
        self.talks.borrow().iter().find(|t| t.terminal == terminal && t.route.same(route)).filter(|t| t.glance_stands()).map(Talk::glance_quote)
    }

    /// The file over the chat of `terminal` goes: what was chosen in it is in
    /// the field.
    pub fn end_glance(&mut self, route: &Connection, terminal: u32) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) {
            talk.glance = None;
        }
    }

    /// The last turn of the chat of `terminal` that changed the file at a
    /// whole path, and which of its files that is.
    pub fn changed_last(&self, route: &Connection, terminal: u32, whole: &str) -> Option<(String, usize)> {
        self.talks.borrow().iter().find(|t| t.terminal == terminal && t.route.same(route))?.changed_last(whole)
    }

    /// The same path from the chat's folder, where it lies in that.
    pub fn path_within(&self, route: &Connection, terminal: u32, whole: &str) -> Option<String> {
        let talks = self.talks.borrow();
        let folder = talks.iter().find(|t| t.terminal == terminal && t.route.same(route))?.folder();
        whole.strip_prefix(folder)?.strip_prefix('/').filter(|short| !short.is_empty() && !folder.is_empty()).map(str::to_owned)
    }

    /// Where the file of a film or a sound of the chat of `terminal` is, on its
    /// computer.
    pub fn film_at(&self, route: &Connection, terminal: u32, id: &str, n: usize) -> Option<String> {
        self.talks.borrow().iter().find(|t| t.terminal == terminal && t.route.same(route))?.film_path(id, n)
    }

    /// What a menu over a picture of the chat of `terminal` offers, each with
    /// its key for `picked`.
    pub fn picture_offers(&self, route: &Connection, terminal: u32, id: &str, n: usize) -> Vec<(&'static str, String)> {
        self.talks.borrow().iter().find(|t| t.terminal == terminal && t.route.same(route)).map(|talk| talk.offers_of(id, n)).unwrap_or_default()
    }

    /// The kind of the row `id` that was right-clicked there, and what is
    /// copied of it.
    pub fn kind_of(&self, route: &Connection, terminal: u32, id: &str) -> Option<(crate::settings::hides::RowKind, Option<String>)> {
        self.talks.borrow().iter().find(|t| t.terminal == terminal && t.route.same(route))?.kind_of(id)
    }

    /// What the menu of a message there offers of what it quotes.
    pub fn quote_of(&self, route: &Connection, terminal: u32, id: &str) -> Option<(&'static str, String)> {
        self.talks.borrow().iter().find(|t| t.terminal == terminal && t.route.same(route))?.quote_of(id)
    }

    /// A choice of an option's menu, for the chat in Terminal `terminal`.
    pub fn choose(&mut self, route: &Connection, terminal: u32, option: &str, value: &str) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) {
            talk.choose(option, value);
        }
    }

    /// Files chosen for the chat in front.
    pub fn attach(&mut self, route: &Connection, bar: &Bar, paths: &[String]) {
        let Some(id) = bar.selection() else { return };
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == id && t.route.same(route)) {
            talk.attach(paths);
        }
    }

    /// A folder that was chosen for the chat of `id`: it is `named` in its
    /// words, or the chat goes on in it from now.
    pub fn folder_chosen(&mut self, view: View, route: &Connection, id: u32, folder: &str, named: bool) {
        let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == id && t.route.same(route)) else { return };
        if !named {
            talk.goes_on_in(folder);
        } else if !talk.fieldless() {
            talk.name_folder(folder);
        }
        Self::hand_over(view, talk, &mut self.wants);
    }

    /// What was dropped on the row of the chat of `id`, into its field; or
    /// why that does not take it now.
    pub fn dropped(&mut self, view: View, route: &Connection, id: u32, items: &[Dropped]) -> Result<(), &'static str> {
        let talk = self.talks.get_mut().iter_mut().find(|t| t.terminal == id && t.route.same(route)).filter(|talk| !talk.fieldless());
        let Some(talk) = talk else { return Err("This chat takes nothing now. It goes on in its Terminal.") };
        if talk.writing_own() {
            return Err("Finish your answer in the chat first, then drop it again.");
        }
        talk.take_dropped(items);
        Self::hand_over(view, talk, &mut self.wants);
        Ok(())
    }

    /// What the clipboard holds, for the chat that asked for it: its words
    /// go in as they are. Whether one of these did.
    pub fn pasteboard_told(&mut self, view: View, asked: usize, text: &str) -> bool {
        let Some(talk) = self.talks.get_mut().iter_mut().find(|talk| talk.composer.asked == Some(asked)) else { return false };
        talk.composer.asked = None;
        if !text.is_empty() {
            talk.insert(text);
        }
        Self::hand_over(view, talk, &mut self.wants);
        true
    }

    /// The source of the last thing the agent said in the chat of `id`.
    pub fn last_answer(&self, route: &Connection, id: u32) -> Option<String> {
        let talks = self.talks.borrow();
        let talk = talks.iter().find(|t| t.terminal == id && t.route.same(route))?;
        talk.conv.items.iter().rev().filter(|i| i.kind == "text").map(visual::said).find(|said| !said.trim().is_empty()).map(Cow::into_owned)
    }

    /// The answer `item` of the chat of `id`, or the last it has. None where
    /// it is still written, or says nothing.
    pub fn to_read(&self, route: &Connection, id: u32, item: Option<&str>) -> Option<Answer> {
        let talks = self.talks.borrow();
        let talk = talks.iter().find(|t| t.terminal == id && t.route.same(route))?;
        let folds = |i: &model::Item| &talk.opened.parts_of(i).folds;
        let whole = |i: &&model::Item| i.kind == "text" && i.inside.is_none() && !i.open() && says_anything(i.str("text"), folds(i));
        let found = match item {
            Some(item) => talk.conv.get(item).filter(whole),
            None => talk.conv.items.iter().rev().find(whole),
        };
        found.map(|i| Answer { item: i.id.clone(), words: i.str("text").to_owned(), folds: folds(i).clone() })
    }

    /// What of the answer `item` that folds was opened or shut in the chat of
    /// `id`.
    pub fn folds(&self, route: &Connection, id: u32, item: &str) -> Option<Folds> {
        let talks = self.talks.borrow();
        let talk = talks.iter().find(|t| t.terminal == id && t.route.same(route))?;
        Some(talk.opened.parts_of(talk.conv.get(item)?).folds.clone())
    }

    /// Hands the chat of `id` a file that stayed behind on another computer,
    /// or why it did not come.
    pub fn brought(&mut self, route: &Connection, id: u32, path: &str, came: Result<String, String>) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == id && t.route.same(route)) {
            talk.handed(path, came);
        }
    }

    /// Does what a menu asked of the chat of `id`.
    pub fn act(&mut self, route: &Connection, id: u32, act: Act) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == id && t.route.same(route)) {
            talk.act(act);
        }
    }

    /// Looks in the chat of `id` for `typed`, what its find bar says, and
    /// moves to the match before the one shown (`Some(true)`) or after it,
    /// bringing it into view. Which match is shown of how many, and whether
    /// none is found.
    pub fn find(&mut self, route: &Connection, bar: &Bar, id: u32, typed: &str, older: Option<bool>, scale: f64) -> Found {
        let Some(shown) = self.shown(route, bar).find(|s| s.id == id).copied() else { return (None, false) };
        let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == id && t.route.same(route)) else { return (None, false) };
        let _size = size::held();
        // In what a sub-agent said, where that has it.
        let frame = talk.leading_frame(&shown, scale).unwrap_or_else(|| Self::frame(talk, &shown, scale));
        let talk = talk.leading();
        talk.look_for(&frame, typed, older);
        talk.ask_find();
        talk.show_found(&frame);
        talk.found()
    }

    /// The find of the chat of `id` begins where Search found what was said.
    pub fn begin_find(&mut self, route: &Connection, id: u32, place: &super::said::Place) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == id && t.route.same(route)) {
            talk.find.get_or_insert_with(Default::default).begin(&place.before, &place.on);
        }
    }

    /// The card of a find lies over the chat of a Terminal, or over none:
    /// that chat leaves it room over its first rows.
    pub fn under_card(&self, route: &Connection, card: Option<(u32, crate::app::sidebar::Rect)>) {
        for talk in self.talks.borrow_mut().iter_mut() {
            talk.find_card = card.filter(|(id, _)| talk.terminal == *id && talk.route.same(route)).map(|(_, card)| card);
            let card = talk.find_card;
            if let Some(side) = talk.side_talk() {
                side.find_card = card;
            }
        }
    }

    /// Lets go of the finds of chats whose find bar closed; for the others,
    /// which match is shown of how many, as the chat grew.
    pub fn finds(&self, route: &Connection, open: &[u32]) -> Vec<(u32, Found)> {
        let mut out = vec![];
        for talk in self.talks.borrow_mut().iter_mut().filter(|t| t.route.same(route)) {
            if !open.contains(&talk.terminal) {
                talk.end_find();
                if let Some(side) = talk.side_talk() {
                    side.end_find();
                }
                continue;
            }
            let talk = talk.leading();
            if let Some(find) = &mut talk.find {
                find.refresh(&talk.conv);
                talk.ask_find();
                out.push((talk.terminal, talk.found()));
            }
        }
        out
    }

    /// As `shows`, where the conversation has both forms to choose: a chat
    /// of an agent that cannot go on in a Terminal has only its own.
    pub fn forms(&self, route: &Connection, bar: &Bar, id: u32) -> Option<bool> {
        let shows = self.shows(route, bar, id)?;
        let talks = self.talks.borrow();
        let agent = talks.iter().find(|t| t.terminal == id && t.route.same(route)).and_then(|t| t.conv.hello.str("agent")).filter(|a| !a.is_empty());
        // A chat of its own whose agent has no Terminal form, or is not
        // told yet, has no switch that would only refuse (0.30).
        let only = bar.chat_of(id).is_some() && agent.is_none_or(|a| !crate::chat::goes_on_in_terminal(a));
        (!only).then_some(shows)
    }

    /// Whether the chat of `id` can do `what` now, as its program says.
    fn with_talk<T>(&self, route: &Connection, id: u32, look: impl FnOnce(&Talk) -> T) -> Option<T> {
        self.talks.borrow().iter().find(|t| t.terminal == id && t.route.same(route)).map(look)
    }

    fn talk_mut(&mut self, route: &Connection, id: u32) -> Option<&mut Talk> {
        self.talks.get_mut().iter_mut().find(|t| t.terminal == id && t.route.same(route))
    }

    pub fn can(&self, route: &Connection, id: u32, what: &str) -> bool {
        self.talks.borrow().iter().find(|t| t.terminal == id && t.route.same(route)).is_some_and(|t| t.conv.state.arr("can").iter().any(|c| c.as_str() == Some(what)))
    }

    /// Whether its program says that it cannot, where it was opened here.
    pub fn can_not(&self, route: &Connection, id: u32, what: &str) -> bool {
        self.talks.borrow().iter().find(|t| t.terminal == id && t.route.same(route)).is_some_and(|t| t.conv.ready && !t.conv.state.arr("can").iter().any(|c| c.as_str() == Some(what)))
    }

    /// The options of the chat in Terminal `terminal`: for its menus.
    pub fn options(&self, route: &Connection, terminal: u32) -> Option<crate::chat::js::J> {
        self.talks.borrow().iter().find(|t| t.terminal == terminal && t.route.same(route)).map(|t| t.chosen_state().into_owned())
    }

    /// Draws each chat shown; where the caret of the one with the keys is.
    pub fn draw(&self, route: &Connection, bar: &Bar, theme: &Theme, p: &mut Paint<'_, '_>, keys: bool) -> Option<crate::app::sidebar::Rect> {
        let theme = &looks::themed(theme);
        let shown: Vec<Shown> = self.shown(route, bar).copied().collect();
        let spin = bar.step();
        let mut caret = None;
        for s in shown {
            if !self.covers(route, bar, s.id) {
                continue;
            }
            if let Some(talk) = self.talks.borrow_mut().iter_mut().find(|t| t.terminal == s.id && t.route.same(route)) {
                talk.focused = keys && bar.selection() == Some(s.id);
                talk.held_by = held_by(route, bar, s.id);
                talk.put_away = bar.put_away_said(s.id);
                talk.can_sleep = bar.sleep(s.id).is_some_and(|(sleep, _)| sleep == crate::asleep::CAN);
                (talk.abreast, talk.abreast_works) = bar.others_abreast(s.id);
                let name = bar.name(s.id);
                if talk.reading.title != name {
                    talk.reading.title = name.into_owned();
                }
                // In a split its head is the Pane's line, with its mark.
                talk.reading.mark = (s.header.height > 0).then(|| bar.pane_mark(s.id, theme));
                talk.going.plan = going_on::plan_of(route, bar, s.id);
                talk.takes_helps(bar, s.id);
                let frame = Self::frame(talk, &s, p.scale);
                let _size = size::held();
                talk.move_on(&frame, talk.focused);
                talk.show_found(&frame);
                talk.go_along(&frame, Instant::now());
                let from = p.marks.len();
                talk.paint(&frame, &mut Paint { marks: p.marks, scale: frame.scale }, theme, spin);
                talk.paint_side(&s, p.scale, (&mut *p.marks, from), theme, spin);
                talk.paint_coming(&frame, &mut Paint { marks: &mut *p.marks, scale: frame.scale }, theme);
                if talk.says_away() {
                    self.said_away.set(true);
                }
                self.feet.borrow_mut().extend(talk.foot);
                if talk.turns {
                    self.turns.set(true);
                }
                if talk.read.glides() {
                    self.glides.set(true);
                }
                if talk.shows_reading() {
                    self.reads_here.set(true);
                }
                talk.older(&frame);
                if talk.focused {
                    caret = talk.caret;
                }
            }
        }
        caret
    }

    /// What is said of a computer while it does not answer, with the button
    /// that leads back to it: each of its chats says it over its field. Told
    /// each time before they are drawn.
    pub fn away(&self, route: &Connection, word: Option<&(String, Option<&'static str>)>) {
        self.said_away.set(false);
        self.feet.borrow_mut().clear();
        for talk in self.talks.borrow_mut().iter_mut() {
            talk.away = word.filter(|_| talk.route.same(route)).cloned();
        }
    }

    /// Tells each chat on `route` what its computer is called, where there
    /// are several, and its home folder. Before they are drawn.
    pub fn stand_on(&self, route: &Connection, host: &model::Host) {
        for talk in self.talks.borrow_mut().iter_mut().filter(|talk| talk.route.same(route)) {
            talk.conv.stands(host.clone());
        }
    }

    /// Hands each chat on `route` whether Codex is still to be told of
    /// Moonship's hook, as `asks` knows of its Terminal.
    pub fn unapproved(&self, route: &Connection, asks: impl Fn(u32) -> bool) {
        for talk in self.talks.borrow_mut().iter_mut() {
            talk.unapproved = talk.route.same(route) && asks(talk.terminal);
        }
    }

    /// Whether a chat as it was drawn last said it.
    pub fn said_away(&self) -> bool {
        self.said_away.get()
    }

    /// How far down `card` goes and lies over no field of the chats as they
    /// were drawn last, `gap` over what it would lie on.
    pub fn over_feet(&self, card: crate::app::sidebar::Rect, gap: i32) -> i32 {
        let meets = |foot: &&crate::app::sidebar::Rect| card.x < foot.x + foot.width && foot.x < card.x + card.width && card.y < foot.y + foot.height + gap && foot.y < card.y + card.height + gap;
        self.feet.borrow().iter().filter(meets).map(|foot| foot.y - gap - card.height).min().unwrap_or(card.y)
    }

    /// Whether the chats as they were drawn last show a ring that turns with
    /// no turn running: that of tests that go on past theirs. Once for each
    /// time they are drawn.
    pub fn turns(&self) -> bool {
        self.turns.take()
    }

    /// Whether one of them goes along with what is read in it, and is on its
    /// way there: the next frame has it further. Once for each time they are
    /// drawn.
    pub fn glides(&self) -> bool {
        self.glides.take()
    }

    /// The card of each chat that asks, again, over the Panes faded for not
    /// having the keys: a card that waits stands out there too.
    pub fn draw_cards_over(&self, route: &Connection, bar: &Bar, theme: &Theme, p: &mut Paint<'_, '_>) {
        if bar.panes().len() < 2 {
            return;
        }
        let theme = &looks::themed(theme);
        for s in self.shown(route, bar) {
            if bar.selection() == Some(s.id) || !self.covers(route, bar, s.id) {
                continue;
            }
            if let Some(talk) = self.talks.borrow_mut().iter_mut().find(|t| t.terminal == s.id && t.route.same(route))
                && talk.open_ask().is_some()
                && let Some((column, foot)) = talk.cards_place
            {
                let (scale, _size) = grown(p.scale);
                talk.paint_cards(&mut Paint { marks: p.marks, scale }, theme, column, foot);
            }
        }
    }

    /// Puts words, quotes and files in the field of the chat of Terminal
    /// `terminal`, as another part of Moonship asks: what stands there is
    /// parked first where `fill.replace` says, else they go after it. A
    /// chat not yet made takes them once it is (FOR-NEIGHBOURS.md).
    pub fn fill(&mut self, route: &Connection, terminal: u32, fill: Fill) {
        if fill.is_empty() {
            return;
        }
        match self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route) && t.conv.ready) {
            Some(talk) => {
                talk.fill(&fill);
                // What one chose in the chat itself is looked at already.
                if talk.selection.is_none() {
                    talk.land_in_field();
                }
            }
            None => {
                // At most a few wait, the newest kept.
                if self.fills.len() >= 8 {
                    self.fills.remove(0);
                }
                self.fills.push((route.clone(), terminal, fill));
            }
        }
    }

    /// Puts words that name something where one types in the chat of
    /// `terminal`, blanks between them and what stands beside them; into one
    /// that is not made yet as soon as it is.
    pub fn name_in(&mut self, route: &Connection, terminal: u32, words: &str) {
        let talk = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route) && t.conv.ready);
        let Some(talk) = talk else { return self.fill(route, terminal, Fill { text: format!("{words} "), ..Fill::default() }) };
        if talk.fieldless() {
            return;
        }
        talk.glance = None;
        let _size = size::held();
        let field = &talk.field().field;
        let at = field.selection().map_or(field.cursor, |(from, _)| from);
        let apart = field.value.get(..at).and_then(|before| before.chars().next_back()).is_some_and(|before| !before.is_whitespace());
        talk.insert(&format!("{}{words} ", if apart { " " } else { "" }));
        talk.land_in_field();
    }

    /// The chat that shows whose field is at a point, where it takes words.
    pub fn field_under(&self, route: &Connection, bar: &Bar, (x, y): (f64, f64)) -> Option<u32> {
        let talks = self.talks.borrow();
        let takes = |id: u32| talks.iter().any(|talk| talk.terminal == id && talk.route.same(route) && !talk.fieldless() && !talk.covered() && talk.dock.card.contains(x, y));
        self.shown(route, bar).map(|shown| shown.id).find(|&id| self.covers(route, bar, id) && takes(id))
    }

    /// Where the card of the field of `terminal` was drawn.
    pub fn field_card(&self, route: &Connection, terminal: u32) -> Option<super::sidebar::Rect> {
        self.talks.borrow().iter().find(|t| t.terminal == terminal && t.route.same(route)).map(|talk| talk.dock.card)
    }

    /// Whether the chat of Terminal `id` takes words in its field now.
    pub fn ready(&self, route: &Connection, id: u32) -> bool {
        self.talks.borrow().iter().any(|t| t.terminal == id && t.route.same(route) && t.conv.ready)
    }

    /// Words handed to the agent of the chat in Terminal `terminal`, for the
    /// person to read and send: added to what its field holds, and a long
    /// text a file of its own over it, as a paste of it would be. A chat
    /// whose field a panel or an answer of one's own holds takes nothing,
    /// and says which; so does one not ready, or whose field stayed as it
    /// was (0.29: what the words hold, notes, leaves only once they are in).
    pub fn paste_now(&mut self, route: &Connection, terminal: u32, text: String) -> Result<(), Refused> {
        let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route) && t.conv.ready) else { return Err(Refused::Untaken) };
        if talk.panel.is_some() {
            return Err(Refused::Panel);
        }
        if talk.writing_own() {
            return Err(Refused::OwnAnswer);
        }
        // A note that is written on a plan waits with the others.
        if !talk.keep_note() {
            return Err(Refused::OwnNote);
        }
        let before = (talk.composer.text().len(), talk.composer.files.len());
        if chips::long_paste(&text) {
            talk.selection = None;
            talk.paste(&text);
        } else {
            talk.fill(&Fill { text, ..Fill::default() });
        }
        if (talk.composer.text().len(), talk.composer.files.len()) == before { Err(Refused::Untaken) } else { Ok(()) }
    }

    /// A choice of a menu a chat asked for with `Want::Pick`, by its key.
    pub fn picked(&mut self, view: View, route: &Connection, terminal: u32, key: &str) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) {
            talk.picked(key);
            Self::hand_over(view, talk, &mut self.wants);
        }
    }

    /// Something the chat of `terminal` is told by the window, under its
    /// field: why a command of the window's did not do what was asked.
    pub fn warn(&mut self, route: &Connection, terminal: u32, why: &str) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) {
            talk.composer.warning = Some(why.to_owned());
        }
    }

    /// The agent of the chat of `terminal` and the state its program told,
    /// for a command of another part to read what it can do.
    pub fn state(&self, route: &Connection, terminal: u32) -> Option<(String, crate::chat::js::J)> {
        let talks = self.talks.borrow();
        let talk = talks.iter().find(|t| t.terminal == terminal && t.route.same(route))?;
        Some((talk.conv.hello.str("agent").unwrap_or_default().to_owned(), talk.conv.state.clone()))
    }

    /// The words selected in the chat of `terminal`, as written.
    pub fn selected(&self, route: &Connection, terminal: u32) -> Option<String> {
        let mut talks = self.talks.borrow_mut();
        talks.iter_mut().find(|t| t.terminal == terminal && t.route.same(route))?.leading().copied().map(|copied| copied.text)
    }

    /// The first line of what is selected in the chat of a Terminal, as it
    /// reads.
    pub fn chosen_line(&self, route: &Connection, terminal: u32) -> Option<String> {
        let mut talks = self.talks.borrow_mut();
        talks.iter_mut().find(|t| t.terminal == terminal && t.route.same(route))?.leading().chosen_line()
    }

    pub fn describe(&self, route: &Connection, bar: &Bar, scale: f64, rows: &mut String) {
        let held = self.talks.borrow();
        let lines = held.iter().filter(|t| !t.resting()).count();
        rows.push_str(&format!("talks-held {} 0 0 0 0 lines {lines}\n", held.len()));
        drop(held);
        let shown: Vec<Shown> = self.shown(route, bar).copied().collect();
        for s in shown {
            if !self.covers(route, bar, s.id) {
                continue;
            }
            if let Some(talk) = self.talks.borrow_mut().iter_mut().find(|t| t.terminal == s.id && t.route.same(route)) {
                let _size = size::held();
                let frame = Self::frame(talk, &s, scale);
                talk.describe(&frame, rows);
                talk.describe_side(&s, scale, rows);
            }
        }
    }
}

//! The card of the Agents page that sets the accounts of one computer up on
//! another (ADR 0070), in the place of the list: which of them, what of
//! each goes along and what stays; and then, for each nobody is signed in
//! to there, the agent's own sign-in, one after another, in a Terminal of
//! that computer that the card shows. The page a sign-in leads to opens in
//! the person's own browser; what they paste goes to the agent's program
//! alone, and nothing here reads or keeps it.
use super::*;
use crate::app::agents::Section;
use crate::app::connection::Connection;
use crate::chat::js::J;
use crate::profiles::elsewhere::{self as carried, Along, Of, Variable};
use crate::sys::Waits as _;
use crate::wire::{self, Reply, Request};
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

/// Sizes, in points: from the page's edges, the title and what is under it,
/// an account's tile and check, a line of its words, a key's row, what a
/// row keeps over and under its words, the foot, and the Terminal's edge.
const SIDE: f64 = 22.;
const TOP: f64 = 16.;
const TITLE: f64 = 28.;
const SIGN: f64 = 26.;
const CHECK: f64 = 16.;
const FIRST: f64 = 18.;
const WORDS: f64 = 17.;
const KEY: f64 = 24.;
const PAD: f64 = 10.;
const IN: f64 = 14.;
const FOOT: f64 = 46.;
const BUTTON: f64 = 26.;
const EDGE: f64 = 8.;
/// The rows of the Terminal a sign-in is seen in, where there is little
/// room.
const ROWS: i32 = 9;

/// How many rows a sign-in of `agent` fills in a Terminal of `cols` columns:
/// the address of Claude Code's page is a hundred letters, of an older one
/// five hundred, and the window finds it only where all of it is in sight;
/// what Codex says is fifteen lines, some of them long.
fn rows_of(agent: Agent, cols: i32) -> i32 {
    match agent {
        Agent::Codex if cols < 80 => 19,
        Agent::Codex => 15,
        _ => (5 + 500 / cols.max(1)).clamp(ROWS, 15),
    }
}

/// What can be pressed on the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum At {
    /// The computer the accounts go to, of those connected.
    To,
    /// The check of an account, by its id here; that of a variable that may
    /// be a key; and that which has one that is there take this computer's
    /// settings.
    Tick(String),
    Key(String, String),
    Take(String),
    Cancel,
    Add,
    /// The Terminal of the sign-in under way.
    Terminal,
    /// The page it leads to, opened again.
    Page,
    /// Of an account by its place in the list: is gone past; signs in now,
    /// after all, or once more; or stays signed in as somebody else than
    /// here.
    Skip(usize),
    Again(usize),
    Keep(usize),
    /// The rest as it is, and the end.
    Later,
    Done,
    /// The quiet line on the page of a computer that lacks some; and, of
    /// the menu of an account's row, the card for that one.
    Lacking,
    Use,
}

impl At {
    pub(super) fn word(&self) -> &'static str {
        match self {
            At::To => "elsewhere-to",
            At::Tick(_) => "elsewhere-tick",
            At::Key(..) => "elsewhere-key",
            At::Take(_) => "elsewhere-take",
            At::Cancel => "elsewhere-cancel",
            At::Add => "elsewhere-add",
            At::Terminal => "elsewhere-terminal",
            At::Page => "elsewhere-page",
            At::Skip(_) => "elsewhere-skip",
            At::Again(_) => "elsewhere-again",
            At::Keep(_) => "elsewhere-keep",
            At::Later => "elsewhere-later",
            At::Done => "elsewhere-done",
            At::Lacking => "elsewhere-add-them",
            At::Use => "elsewhere-use",
        }
    }
}

/// What the person changed of an account's row: whether it goes, which of
/// its keys go too, and whether one that is there takes these settings.
#[derive(Clone, Debug, Default)]
struct Wish {
    goes: Option<bool>,
    keys: Vec<String>,
    take: bool,
}

/// How an account of here stands on the other computer.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Place {
    /// Its agent is not installed there.
    NoAgent,
    /// It is not known yet: who is signed in there is being read.
    Looks,
    /// It is not there and is made under this name; and who is signed in to
    /// the one of its own name there, where that is another account.
    New(String, Option<String>),
    /// It is there by this id, and nobody is signed in to it.
    Out(String),
    /// It is there by this id.
    There(String),
}

/// An account of here in the card.
struct Account {
    profile: Profile,
    place: Place,
    /// Who is signed in to it here, where that is known.
    address: String,
    along: Along,
    /// Nobody is signed in to it here either.
    out: bool,
    /// What starts here while its plan is used up, where that is there too
    /// or goes there with it.
    stands_in: Option<String>,
    /// Set up there otherwise than here: what is set there, empty where
    /// nothing is.
    differs: Option<String>,
    /// What is to be set there for it to be as here.
    changes: Vec<(&'static str, String)>,
}

impl Account {
    /// Its settings go with it by themselves: nothing is set there that
    /// they would take the place of.
    fn brings(&self) -> bool {
        match self.place {
            Place::New(..) => true,
            Place::Out(_) => self.differs.as_deref() == Some(""),
            _ => false,
        }
    }

    /// Whether the settings of one that is there become those of here.
    fn changes(&self, wish: &Wish, goes: bool) -> bool {
        self.differs.is_some() && (wish.take || goes && self.brings())
    }
}

/// How far the card is.
enum Stage {
    Choosing,
    /// They are being made there; what came of each so far.
    Making(mpsc::Receiver<Made>),
    Signing,
}

/// What came of an account sent to the other computer: its id there, or
/// why it was refused; and that all were sent, with the profiles there now.
enum Made {
    One(String, Result<String, String>),
    All(Option<String>),
}

/// An account as its sign-in goes there.
struct Step {
    here: String,
    there: String,
    agent: Agent,
    name: String,
    /// Who is signed in to it here, else who was there before: empty where
    /// neither is known.
    address: String,
    /// Whether that is who it is here.
    mine: bool,
    /// It uses the sign-in of this one, by its place.
    with: Option<usize>,
    /// The page of it that opened by itself: that one opens so once.
    opened: Option<String>,
    stand: Stand,
}

/// How a sign-in stands.
enum Stand {
    /// Whether it needs one is being read.
    Looks,
    Waits,
    Signs(Signs),
    /// The agent's program said that it is signed in: as whom is read.
    Asks,
    /// Signed in as somebody else than here.
    Other(String),
    Done(String),
    /// It needs no sign-in: it has a key, or was signed in.
    Ready,
    /// It has this computer's settings now.
    Settled,
    Skipped,
    /// The sign-in did not come about, and why.
    Failed(String),
    /// The other computer did not take it, or not its settings, and why.
    Refused(String),
}

impl Stand {
    /// Whether nothing more comes of it by itself, nor waits for the person.
    fn over(&self) -> bool {
        matches!(self, Stand::Done(_) | Stand::Ready | Stand::Settled | Stand::Skipped | Stand::Refused(_))
    }

    /// Whether it is as it should be.
    fn well(&self) -> bool {
        matches!(self, Stand::Done(_) | Stand::Ready | Stand::Settled)
    }

    /// Whether something of it turns.
    fn turns(&self) -> bool {
        match self {
            Stand::Looks | Stand::Asks => true,
            Stand::Signs(signs) => signs.page.is_none(),
            _ => false,
        }
    }
}

/// A sign-in under way: its Terminal there once that is known, the page it
/// leads to once its program told it, and what comes of it. It ends as this
/// goes, however the card is left.
struct Signs {
    terminal: Option<u32>,
    page: Option<String>,
    /// The way to its Terminal is interrupted: nothing typed gets there.
    away: bool,
    told: mpsc::Receiver<Heard>,
    wanted: Arc<AtomicBool>,
    connection: Connection,
}

enum Heard {
    Terminal(u32),
    Refused(String),
    /// Its program ended, with this status: none where its Terminal went.
    Over(Option<i32>, Option<String>),
}

impl Drop for Signs {
    fn drop(&mut self) {
        self.wanted.store(false, Ordering::Release);
        if let Some(terminal) = self.terminal {
            let connection = self.connection.clone();
            // One that cannot be told keeps it a while and ends it then.
            let _ = std::thread::Builder::new().name("sign-in-over".into()).spawn(move || connection.profiles(&["sign-in-over".to_owned(), terminal.to_string()]));
        }
    }
}

pub struct Elsewhere {
    /// The computers, by the names the page has them by.
    from: String,
    to: String,
    /// The one account it was opened for: only that goes until the person
    /// says otherwise.
    one: Option<String>,
    wishes: HashMap<String, Wish>,
    /// What each account's variables hold, as this computer told them.
    variables: HashMap<String, Vec<Variable>>,
    reading: Option<mpsc::Receiver<(String, Vec<Variable>)>>,
    stage: Stage,
    /// Opened for the sign-in of an account that is there: nothing is added.
    alone: bool,
    steps: Vec<Step>,
    top: f64,
    /// A Terminal's cell, in pixels, as the window draws it.
    pub cell: Cell<(usize, usize)>,
}

/// A part of the card.
#[derive(Clone, Debug, PartialEq)]
enum Piece {
    Words(String, Ink, Style, Align),
    Select(String),
    Check(At, bool, bool),
    /// One that is there already, where the others have their check.
    There,
    Tile(Agent, bool),
    Button(At, String, Look, bool),
    Sign(Marked),
    /// The line over a row, the foot's, and the ground of the Terminal.
    Over,
    Rule,
    Ground,
}

impl Piece {
    fn at(&self) -> Option<At> {
        match self {
            Piece::Select(_) => Some(At::To),
            Piece::Check(at, _, off) | Piece::Button(at, _, _, off) => (!off).then(|| at.clone()),
            Piece::Ground => Some(At::Terminal),
            _ => None,
        }
    }
}

/// Where the parts of the card lie, in pixels.
#[derive(Default)]
pub(super) struct Laid {
    head: Vec<(Piece, Rect)>,
    view: Rect,
    group: Rect,
    rows: Vec<(Piece, Rect)>,
    /// Each row, as the seam tells it.
    told: Vec<(String, Rect)>,
    full: i32,
    /// How far they are scrolled, in points.
    top: f64,
    foot: Vec<(Piece, Rect)>,
    /// Where the Terminal's cells are.
    cells: Option<Rect>,
}

impl Laid {
    pub(super) fn spots(&self) -> Vec<(Spot, Rect)> {
        self.head.iter().chain(&self.rows).chain(&self.foot).filter_map(|(piece, r)| Some((Spot::Elsewhere(piece.at()?), *r))).collect()
    }

    /// The part of the card `spot` is seen in, where that scrolls.
    pub(super) fn view_of(&self, spot: &Spot) -> Option<Rect> {
        self.rows.iter().any(|(piece, _)| piece.at().is_some_and(|at| *spot == Spot::Elsewhere(at))).then_some(self.view)
    }

    /// How far its rows can be scrolled, in points.
    fn room(&self, scale: f64) -> f64 {
        f64::from((self.full - self.view.height).max(0)) / scale
    }
}

/// A quiet line at the list's foot on the page of a computer: that it lacks
/// accounts of this one, or that Moonship is not set up in agents there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Lacking {
    rule: Rect,
    words: Vec<(String, Rect)>,
    button: (String, Rect),
    spot: Spot,
    /// Moonship there is updated now, which the page tells over its list.
    waits: bool,
}

impl Lacking {
    pub(super) fn spot(&self) -> Option<(Spot, Rect)> {
        (!self.waits).then(|| (self.spot.clone(), self.button.1))
    }

    pub(super) fn top(&self) -> i32 {
        self.rule.y
    }
}

/// Whether two addresses are one: letters of either case are the same.
fn same(one: &str, other: &str) -> bool {
    one.trim().eq_ignore_ascii_case(other.trim())
}

/// "1 account", "3 accounts".
fn accounts(n: usize) -> String {
    if n == 1 { "1 account".to_owned() } else { format!("{n} accounts") }
}

/// The name an account is told by where its agent stands beside it.
fn called(profile: &Profile) -> String {
    if profile.name.is_empty() { profile.id.split_once('@').map_or_else(|| profile.agent.title().to_owned(), |(_, slug)| slug.to_owned()) } else { profile.name.clone() }
}

/// Whether nobody is signed in to `profile` on its computer, as its agent
/// said last.
fn signed_out(section: &Section, profile: &Profile) -> bool {
    matches!(section.connection.reading(&profile.id), Some(Told::Problem(Problem::SignedOut)))
}

/// The colour a profile is marked with, by its word.
fn hue(profile: &Profile) -> &'static str {
    profile.colour.and_then(|at| crate::profiles::COLOURS.get(at)).copied().unwrap_or_default()
}

/// How many lines what goes along of an account may take.
const LINES: usize = 8;

/// `words` in lines of `room` that show all of them, as far as `LINES` go:
/// nothing goes to another computer that the card did not name. A word wider
/// than a line, as the name of a variable can be, goes on in the next.
fn in_full(words: &str, style: Style, room: i32, scale: f64) -> Vec<String> {
    let fits = |line: &str| wide(style, line, scale) <= room;
    let mut lines: Vec<String> = Vec::new();
    for word in words.split(' ') {
        match lines.last_mut().filter(|line| fits(&format!("{line} {word}"))) {
            Some(line) => {
                line.push(' ');
                line.push_str(word);
            }
            None => lines.push(word.to_owned()),
        }
        while let Some(at) = lines.last().filter(|line| !fits(line)).and_then(|line| goes_on(line, fits)) {
            let rest = lines.last_mut().map(|line| line.split_off(at)).unwrap_or_default();
            lines.push(rest);
        }
    }
    if lines.len() > LINES {
        let rest = lines.split_off(LINES - 1).join(" ");
        lines.push(rest);
    }
    lines
}

/// Where a word wider than a line goes on in the next: after the last of
/// its joints that there is room for, or where the line is full.
fn goes_on(word: &str, fits: impl Fn(&str) -> bool) -> Option<usize> {
    let ends: Vec<usize> = word.char_indices().skip(1).map(|(at, _)| at).take_while(|at| fits(&word[..*at])).collect();
    let full = *ends.last()?;
    let joint = |at: &&usize| **at * 3 > full && word[..**at].ends_with(['_', '-', '/', '=', '.', ',']);
    Some(ends.iter().rev().find(joint).copied().unwrap_or(full))
}

impl Section {
    /// Why it did not do what was asked, in its own words: what it calls
    /// itself there is that computer's name in this window.
    fn refusal(&self, why: &str) -> String {
        let why = self.said(if why.is_empty() { "This computer did not answer." } else { why });
        if self.computer == "local" {
            return why;
        }
        ["this Mac", "this computer", "This Mac", "This computer"].iter().fold(why, |why, this| why.replace(this, &self.title))
    }
}

impl Along {
    /// What a setting of `profile` is to be on the other computer too: also
    /// that it has none. None where it stays, as arguments with a key do.
    fn settles(&self, profile: &Profile, key: &str) -> Option<String> {
        let has = match key {
            "model" => &*profile.model,
            "effort" => &*profile.effort,
            "arguments" => &*profile.arguments,
            _ => hue(profile),
        };
        (has.is_empty() || self.says.iter().any(|(known, _)| *known == key)).then(|| has.to_owned())
    }
}

/// Pages of the agents' makers: one of these opens by itself as its
/// program asks for it. Any other opens as the person presses for it.
const MAKERS: [&str; 6] = ["claude.ai", "claude.com", "platform.claude.com", "console.anthropic.com", "auth.openai.com", "chatgpt.com"];

pub fn is_the_makers(page: &str) -> bool {
    let Some(rest) = page.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    MAKERS.contains(&host)
}

/// The page a sign-in leads to, as its program printed it on `screen`: the
/// first address there, a link it marked or one in its text. One in its text
/// is whole once the program went on under it.
pub fn page_on(screen: &vt::Screen) -> Option<String> {
    let rows = usize::from(screen.size().1);
    for row in 0..rows {
        for (col, cell) in screen.line(row).iter().enumerate() {
            if let Some(uri) = screen.link(cell).filter(|uri| uri.starts_with("https://")) {
                return Some(uri.to_owned());
            }
            if let Some(url) = screen.url_at(row, col).filter(|url| url.text.starts_with("https://") && screen.cursor().row > url.last.0) {
                return Some(url.text);
            }
        }
    }
    None
}

impl Agents {
    fn computer(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|section| section.computer == name)
    }

    /// Whether the card shows.
    pub fn is_elsewhere(&self) -> bool {
        self.elsewhere.is_some()
    }

    /// Whether something on it turns: a sign-in that starts, or what is
    /// read of one.
    pub fn elsewhere_turns(&self) -> bool {
        self.elsewhere.as_ref().is_some_and(|card| matches!(card.stage, Stage::Signing) && card.steps.iter().any(|step| step.stand.turns()))
    }

    /// The computers accounts of `from` can go to: those of the page but
    /// itself that told their profiles.
    fn others(&self, from: &str) -> Vec<&Section> {
        self.sections.iter().filter(|section| section.computer != from && section.profiles.is_some()).collect()
    }

    /// Whether an account of the chosen tab can be used on another
    /// computer: one is connected.
    pub fn has_others(&self) -> bool {
        self.section().is_some_and(|section| !self.others(&section.computer).is_empty())
    }

    /// Opens the card for the accounts of `from`: for `one` of them alone,
    /// by its id, or for all; to the computer `to`, or to the first that
    /// lacks some.
    pub fn open_elsewhere(&mut self, from: &str, to: Option<&str>, one: Option<&str>, waker: &Waker) {
        let Some(here) = self.computer(from).filter(|section| section.profiles.is_some()) else { return };
        let names: Vec<String> = self.others(from).iter().map(|section| section.computer.clone()).collect();
        let lacks = |name: &&String| match one {
            Some(one) => matches!(self.places(from, name).into_iter().find(|(profile, ..)| profile.id == one), Some((_, Place::New(..) | Place::Out(_), _))),
            None => self.lacks(from, name) > 0,
        };
        let Some(to) = to.map(str::to_owned).or_else(|| names.iter().find(lacks).or(names.first()).cloned()) else { return };
        let asked: Vec<String> = here.profiles.iter().flatten().filter(|profile| !profile.environment.is_empty()).map(|profile| profile.id.clone()).collect();
        let (connection, woken) = (here.connection.clone(), waker.clone());
        let (tx, reading) = mpsc::channel();
        let sent = std::thread::Builder::new().name("variables".into()).spawn(move || {
            for id in asked {
                let told = connection.profiles(&["values".to_owned(), id.clone()]).ok().and_then(|answer| carried::variables(&answer));
                if tx.send((id, told.unwrap_or_default())).is_err() {
                    return;
                }
                woken.wake();
            }
        });
        self.leave_form();
        self.close_output();
        (self.focus, self.hover, self.removing) = (None, None, None);
        self.elsewhere = Some(Elsewhere {
            from: from.to_owned(),
            to,
            one: one.map(str::to_owned),
            wishes: HashMap::new(),
            variables: HashMap::new(),
            reading: sent.ok().map(|_| reading),
            stage: Stage::Choosing,
            alone: false,
            steps: Vec::new(),
            top: 0.,
            cell: Cell::new((0, 0)),
        });
    }

    /// Whether an account of another computer is signed in to on the card,
    /// so that its page opens on this one: one of an agent that has a
    /// sign-in, where its Moonship can. None until that has told.
    pub fn signs_in(&self, computer: &str, id: &str) -> Option<bool> {
        let there = self.computer(computer).filter(|there| there.computer != "local" && there.profile(id).is_some_and(|profile| has_login(profile.agent)));
        match there.filter(|_| self.computer("local").is_some()) {
            Some(there) => there.signs,
            None => Some(false),
        }
    }

    /// Opens the card at the sign-in of the account `id` of `computer`: as
    /// who is signed in to it here, else as who was there before.
    pub fn sign_in_elsewhere(&mut self, computer: &str, id: &str) {
        let Some((there, profile)) = self.computer(computer).and_then(|there| Some((there, there.profile(id)?))) else { return };
        let here = self.places("local", computer).into_iter().find_map(|(_, place, address)| match place {
            Place::Out(other) | Place::There(other) if other == id && !address.is_empty() => Some(address),
            _ => None,
        });
        let mine = here.is_some();
        let address = here.or_else(|| there.connection.account(id)).unwrap_or_default();
        let step = Step { here: id.to_owned(), there: id.to_owned(), agent: profile.agent, name: called(profile), address, mine, with: None, opened: None, stand: Stand::Waits };
        self.leave_form();
        self.close_output();
        (self.focus, self.hover, self.removing) = (None, None, None);
        self.elsewhere = Some(Elsewhere {
            from: "local".to_owned(),
            to: computer.to_owned(),
            one: Some(id.to_owned()),
            wishes: HashMap::new(),
            variables: HashMap::new(),
            reading: None,
            stage: Stage::Signing,
            alone: true,
            steps: vec![step],
            top: 0.,
            cell: Cell::new((0, 0)),
        });
    }

    /// Opens it for the account `one` of the chosen tab, or for all of this
    /// computer's, else of the tab's.
    pub fn use_elsewhere(&mut self, one: Option<&str>, waker: &Waker) {
        let local = self.computer("local").filter(|section| one.is_none() && section.profiles.is_some());
        let Some(from) = local.or(self.section()).map(|section| section.computer.clone()) else { return };
        self.open_elsewhere(&from, None, one, waker);
    }

    /// What Search says of it: which computers lack accounts of this one.
    /// None where no other is connected.
    pub fn elsewhere_offer(&self) -> Option<String> {
        self.computer("local").filter(|section| section.profiles.is_some())?;
        let others = self.others("local");
        let lacks: Vec<String> = others.iter().filter(|section| self.lacks("local", &section.computer) > 0).map(|section| section.title.clone()).collect();
        (!others.is_empty()).then(|| lacks.join(", "))
    }

    /// What the head's "…" has of it: the chosen account on another
    /// computer, and on the page of one that lacks some, those, where the
    /// line that says it has no room.
    pub fn elsewhere_head(&self) -> Vec<(String, &'static str)> {
        let mut offers = Vec::new();
        if let (Some(there), Some((.., signs))) = (self.section(), self.lacking()) {
            let here = self.computer("local").map(Section::place).unwrap_or_default();
            offers.push((if signs { format!("Add Accounts of {}…", the_titled(&here)) } else { format!("Update Moonship on {}", there.title) }, "lacking"));
        }
        if let Some(profile) = self.chosen_profile().filter(|_| self.adding.is_none() && self.has_others()) {
            offers.push((format!("Use {} on Another Computer…", called(profile)), "elsewhere"));
        }
        offers
    }

    /// What one of those does.
    pub(super) fn elsewhere_chosen(&mut self, word: &str, waker: &Waker) -> Outcome {
        match word {
            "lacking" => self.see_lacking(waker),
            "elsewhere" => {
                let one = self.chosen_id().map(str::to_owned);
                self.use_elsewhere(one.as_deref(), waker);
                Outcome::Stay
            }
            _ => Outcome::Stay,
        }
    }

    /// Opens it for what the computer of the chosen tab lacks; or has its
    /// Moonship updated, where that has to be first.
    fn see_lacking(&mut self, waker: &Waker) -> Outcome {
        let (Some(to), Some((.., signs))) = (self.section().map(|section| section.computer.clone()), self.lacking()) else { return Outcome::Stay };
        if !signs {
            self.names_left = true;
            return Outcome::Moonship(vec![to]);
        }
        self.open_elsewhere("local", Some(&to), None, waker);
        Outcome::Stay
    }

    /// What the card's menu of computers offers: each as a person calls it,
    /// by its name, and whether it is the one chosen.
    pub fn elsewhere_places(&self) -> Vec<(String, String, bool)> {
        let Some(card) = self.elsewhere.as_ref().filter(|card| matches!(card.stage, Stage::Choosing)) else { return Vec::new() };
        self.others(&card.from).iter().map(|section| (section.title.clone(), section.computer.clone(), section.computer == card.to)).collect()
    }

    pub fn elsewhere_to(&mut self, computer: &str) {
        let known = self.computer(computer).is_some();
        if let Some(card) = self.elsewhere.as_mut().filter(|card| known && matches!(card.stage, Stage::Choosing)) {
            card.to = computer.to_owned();
            card.wishes.clear();
            card.top = 0.;
        }
    }

    /// Puts the card away: on the page of the other computer where
    /// something was done there, else where it was opened.
    fn close_elsewhere(&mut self) {
        let Some(card) = self.elsewhere.take() else { return };
        self.focus = None;
        self.hover = None;
        let to = if matches!(card.stage, Stage::Choosing) { None } else { self.sections.iter().position(|section| section.computer == card.to) };
        if let Some(to) = to {
            self.choose_tab(to);
            // The first that is not signed in there, or the first of all.
            let first = card.steps.iter().find(|step| matches!(step.stand, Stand::Waits | Stand::Skipped | Stand::Signs(_) | Stand::Failed(_))).or(card.steps.first()).map(|step| step.there.clone());
            if let Some(id) = first.filter(|id| self.section().is_some_and(|section| section.profile(id).is_some())) {
                self.choose(Pick::Profile(id));
            }
        }
    }

    /// Each account of `from`, how it stands on `to`, and who is signed in
    /// to it here. One of the same agent and name is the same account unless
    /// somebody else is signed in to it there; and so is any that nobody
    /// else here is and that has the same address.
    fn places(&self, from: &str, to: &str) -> Vec<(Profile, Place, String)> {
        let (Some(here), Some(there)) = (self.computer(from), self.computer(to)) else { return Vec::new() };
        let mine: Vec<&Profile> = here.profiles.iter().flatten().collect();
        let theirs: Vec<&Profile> = there.profiles.iter().flatten().collect();
        let address = |section: &Section, id: &str| section.connection.account(id).unwrap_or_default();
        let named = |mine: &Profile| theirs.iter().copied().find(|other| other.id == mine.id).or_else(|| theirs.iter().copied().find(|other| other.agent == mine.agent && !mine.name.is_empty() && other.name.to_lowercase() == mine.name.to_lowercase()));
        // Who else is signed in to the one of its name there.
        let somebody = |mine: &Profile, other: &Profile| {
            let (a, b) = (address(here, &mine.id), address(there, &other.id));
            (!a.is_empty() && !b.is_empty() && !same(&a, &b)).then_some(b)
        };
        let mut found: Vec<Option<&Profile>> = mine.iter().map(|profile| named(profile).filter(|other| somebody(profile, other).is_none())).collect();
        for at in 0..mine.len() {
            let who = address(here, &mine[at].id);
            if found[at].is_none() && !who.is_empty() {
                let free = |other: &&&Profile| other.agent == mine[at].agent && same(&address(there, &other.id), &who) && !found.iter().flatten().any(|taken| taken.id == other.id);
                found[at] = theirs.iter().find(free).copied();
            }
        }
        let read = |profile: &Profile| there.connection.reading(&profile.id);
        let place = |(profile, found): (&&Profile, &Option<&Profile>)| match found {
            Some(other) if !has_login(other.agent) => Place::There(other.id.clone()),
            Some(other) => match read(other) {
                Some(Told::Problem(Problem::SignedOut)) => Place::Out(other.id.clone()),
                None if there.connection.asking_usage(&other.id) => Place::Looks,
                _ => Place::There(other.id.clone()),
            },
            None if !there.installed().contains(&profile.agent) => Place::NoAgent,
            None => {
                let other = named(profile).and_then(|other| somebody(profile, other));
                // One of its name is there: it goes by who it is.
                let name = if other.is_some() { address(here, &profile.id) } else { called(profile) };
                Place::New(name.chars().take(40).collect(), other)
            }
        };
        let places: Vec<Place> = mine.iter().zip(&found).map(place).collect();
        // An agent nobody is signed in to is listed for what is set of it.
        let plain = |profile: &Profile| profile.model.is_empty() && profile.effort.is_empty() && profile.arguments.is_empty() && profile.environment.is_empty() && profile.colour.is_none();
        let account = |profile: &Profile| profile.id.contains('@') || !plain(profile) || has_login(profile.agent) && !signed_out(here, profile);
        mine.iter().zip(places).filter(|(profile, _)| account(profile)).map(|(profile, place)| ((*profile).clone(), place, address(here, &profile.id))).collect()
    }

    /// How many accounts of `from` are not on `to`.
    fn lacks(&self, from: &str, to: &str) -> usize {
        self.places(from, to).iter().filter(|(profile, place, _)| self.missing(from, profile, place)).count()
    }

    /// Whether an account of `from` is missing where its place is `place`:
    /// somebody is signed in to it, and nobody there.
    fn missing(&self, from: &str, profile: &Profile, place: &Place) -> bool {
        matches!(place, Place::New(..) | Place::Out(_)) && !self.computer(from).is_some_and(|section| signed_out(section, profile))
    }

    /// What goes along of a profile, as far as its variables were read.
    fn along(&self, card: &Elsewhere, profile: &Profile) -> Along {
        let none = Vec::new();
        let variables = card.variables.get(&profile.id).unwrap_or(&none);
        Along::of(Of { agent: profile.agent, program: &profile.program, arguments: &profile.arguments, model: &profile.model, effort: &profile.effort, colour: hue(profile), variables })
    }

    /// The accounts the card lists.
    fn accounts(&self, card: &Elsewhere) -> Vec<Account> {
        let there = self.computer(&card.to);
        let places = self.places(&card.from, &card.to);
        // What starts in the place of one, by its name, and by its id there
        // where it has one.
        let stands_in = |profile: &Profile| {
            let (other, place, _) = places.iter().find(|(other, ..)| !profile.fallback.is_empty() && other.id == profile.fallback)?;
            match place {
                Place::There(id) | Place::Out(id) => Some((called(other), id.clone())),
                Place::New(..) => self.goes(card, other, place).then(|| (called(other), String::new())),
                _ => None,
            }
        };
        let account = |(profile, place, address): &(Profile, Place, String)| {
            let along = self.along(card, profile);
            let stands_in = stands_in(profile);
            let (mut differs, mut changes) = (None, Vec::new());
            if let (Place::There(id) | Place::Out(id), Some(there)) = (place, there)
                && let Some(other) = there.profile(id)
            {
                // A name of its own it keeps.
                if other.name.is_empty() && !profile.name.is_empty() {
                    changes.push(("name", profile.name.clone()));
                }
                for (key, has) in [("model", &*other.model), ("effort", &*other.effort), ("arguments", &*other.arguments), ("colour", hue(other))] {
                    changes.extend(along.settles(profile, key).filter(|value| value != has).map(|value| (key, value)));
                }
                let starts = match &stands_in {
                    Some((_, id)) => *id != other.fallback,
                    None => profile.fallback.is_empty() && !other.fallback.is_empty(),
                };
                if starts && profile.fallback.is_empty() {
                    changes.push(("fallback", String::new()));
                }
                if starts || !changes.is_empty() || along.variables.iter().any(|name| !other.environment.contains(name)) {
                    let mut has = self.settings_of(there, other);
                    has.extend(there.profile(&other.fallback).map(|fallback| format!("{} while its plan is used up", called(fallback))));
                    differs = Some(has.join(" · "));
                }
                changes.extend(along.says.iter().filter(|(key, _)| *key == "variable").cloned());
            }
            let out = self.computer(&card.from).is_some_and(|here| signed_out(here, profile));
            Account { profile: profile.clone(), place: place.clone(), address: address.clone(), along, out, stands_in: stands_in.map(|(name, _)| name), differs, changes }
        };
        places.iter().map(account).collect()
    }

    /// What a profile of `section` is set to, in the words its page has:
    /// its colour, its model, its effort, its arguments and the names of its
    /// variables.
    fn settings_of(&self, section: &Section, profile: &Profile) -> Vec<String> {
        let listed = section.connection.models(profile.agent.name());
        let mut said: Vec<String> = Some(capital(hue(profile))).filter(|colour| !colour.is_empty()).into_iter().collect();
        if !profile.model.is_empty() {
            said.push(model_label(listed.as_ref().map(|listed| &listed[..]), &profile.model));
        }
        if !profile.effort.is_empty() {
            said.push(crate::models::effort_label_of(profile.agent.name(), &profile.effort));
        }
        said.extend(Some(profile.arguments.clone()).filter(|arguments| !arguments.is_empty()));
        said.extend(profile.environment.iter().cloned());
        said
    }

    /// Whether an account goes: as the person said, else each that is
    /// missing there; where the card was opened for one, that alone.
    fn goes(&self, card: &Elsewhere, profile: &Profile, place: &Place) -> bool {
        let can = matches!(place, Place::New(..) | Place::Out(_));
        can && card.wishes.get(&profile.id).and_then(|wish| wish.goes).unwrap_or_else(|| match &card.one {
            Some(one) => *one == profile.id,
            None => self.missing(&card.from, profile, place),
        })
    }

    /// The line at the foot of the list of a computer that lacks accounts of
    /// the one this window runs on: how many, and what the button says. Where
    /// its Moonship is of before, that it is to be updated first.
    pub(super) fn lacking(&self) -> Option<(String, String, bool)> {
        let section = self.section().filter(|section| section.computer != "local")?;
        let here = self.computer("local")?;
        let signs = section.signs?;
        let places = self.places("local", &section.computer);
        // Counted once it is known who is signed in to each.
        let asks = |profile: &Profile| here.connection.reading(&profile.id).is_none() && here.connection.asking_usage(&profile.id);
        if self.adding.is_some() || places.iter().any(|(profile, place, _)| matches!(place, Place::Looks) || asks(profile)) {
            return None;
        }
        let n = places.iter().filter(|(profile, place, _)| self.missing("local", profile, place)).count();
        if n == 0 {
            return None;
        }
        let words = format!("{} of {} {} not on {}.", accounts(n), here.place(), if n == 1 { "is" } else { "are" }, section.title);
        Some(match signs {
            true => (words, if n == 1 { "Add It…" } else { "Add Them…" }.to_owned(), true),
            false => (format!("{words} Update Moonship there first."), "Update Moonship".to_owned(), false),
        })
    }

    /// Where the quiet lines stand in the list's column, from its foot up.
    pub(super) fn lay_lacking(&self, list: Rect, scale: f64) -> Vec<Lacking> {
        let accounts = self.lacking().map(|(words, button, signs)| {
            let waits = !signs && self.section().is_some_and(|section| self.moonship_goes(&section.computer));
            (words, button, Spot::Elsewhere(At::Lacking), waits)
        });
        let agents = self.not_set_up().map(|words| (words, "Set Up…".to_owned(), Spot::Set(Set::All), false));
        let px = |n: f64| (n * scale).round() as i32;
        let (room, x) = (list.width - px(36.), list.x + px(18.));
        let mut foot = list.y + list.height;
        accounts.into_iter().chain(agents).map(|(words, button, spot, waits)| {
            let lines = lines_of(&words, Style::Message, room, 4, scale);
            let y = foot - (px(12.) + px(WORDS) * lines.len() as i32 + px(8.) + px(BUTTON) + px(14.));
            let words = lines.into_iter().enumerate().map(|(at, line)| (line, Rect { x, y: y + px(12.) + px(WORDS) * at as i32, width: room, height: px(WORDS) })).collect();
            let w = wide(Style::Entry, &button, scale) + px(22.);
            let button = (button, Rect { x, y: foot - px(14.) - px(BUTTON), width: w.min(room), height: px(BUTTON) });
            foot = y;
            Lacking { rule: Rect { x: list.x, y, width: list.width, height: px(1.).max(1) }, words, button, spot, waits }
        }).collect()
    }

    /// The Terminal the card shows: its computer, and its number there.
    pub fn elsewhere_terminal(&self) -> Option<(String, u32)> {
        let card = self.elsewhere.as_ref()?;
        card.steps.iter().find_map(|step| if let Stand::Signs(signs) = &step.stand { Some((card.to.clone(), signs.terminal?)) } else { None })
    }

    /// Where its cells are drawn.
    pub fn elsewhere_cells(&self, size: (usize, usize), scale: f64) -> Option<Rect> {
        self.elsewhere_terminal()?;
        self.lay_out(size, scale).elsewhere?.cells
    }

    /// Whether what is typed goes to that Terminal.
    pub fn elsewhere_types(&self) -> bool {
        self.focus == Some(Spot::Elsewhere(At::Terminal)) && self.elsewhere_terminal().is_some()
    }

    pub fn elsewhere_typed(&mut self) {
        self.focus = Some(Spot::Elsewhere(At::Terminal));
    }

    pub fn elsewhere_cell(&self, cell: (usize, usize)) {
        if let Some(card) = &self.elsewhere {
            card.cell.set(cell);
        }
    }

    /// Whether the way to that Terminal is interrupted, as it is now; and
    /// whether that is news.
    pub fn elsewhere_away(&mut self, away: bool) -> bool {
        let signs = self.elsewhere.iter_mut().flat_map(|card| &mut card.steps).find_map(|step| if let Stand::Signs(signs) = &mut step.stand { Some(signs) } else { None });
        signs.is_some_and(|signs| std::mem::replace(&mut signs.away, away) != away)
    }

    /// Whether the page of the sign-in under way is not known yet.
    pub fn elsewhere_wants_page(&self) -> bool {
        self.elsewhere.as_ref().is_some_and(|card| card.steps.iter().any(|step| matches!(&step.stand, Stand::Signs(signs) if signs.page.is_none())))
    }

    /// Its program told the page: whether it is to open by itself now, as
    /// it is one of its makers' and did not open so yet.
    pub fn elsewhere_page(&mut self, page: String) -> bool {
        let step = self.elsewhere.iter_mut().flat_map(|card| &mut card.steps).find(|step| matches!(&step.stand, Stand::Signs(signs) if signs.page.is_none()));
        let Some(Step { opened, stand: Stand::Signs(signs), .. }) = step else { return false };
        let opens = is_the_makers(&page) && opened.as_ref() != Some(&page);
        if opens {
            *opened = Some(page.clone());
        }
        signs.page = Some(page);
        opens
    }

    /// Takes in what came for the card, and goes on. Whether anything did.
    pub fn tend_elsewhere(&mut self, waker: &Waker) -> bool {
        let Some(mut card) = self.elsewhere.take() else { return false };
        let mut came = false;
        while let Some(told) = card.reading.as_ref().map(mpsc::Receiver::try_recv) {
            match told {
                Ok((id, variables)) => drop(card.variables.insert(id, variables)),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => card.reading = None,
            }
            came = true;
        }
        let mut done = None;
        if let Stage::Making(made) = &card.stage {
            for made in made.try_iter() {
                came = true;
                match made {
                    Made::One(here, answer) => {
                        let Some(step) = card.steps.iter_mut().find(|step| step.here == here) else { continue };
                        match answer {
                            Ok(there) => step.there = there,
                            Err(why) => step.stand = Stand::Refused(why),
                        }
                    }
                    Made::All(body) => done = Some(body),
                }
            }
        }
        if let Some(body) = done {
            card.stage = Stage::Signing;
            card.top = 0.;
            if let Some(section) = self.sections.iter_mut().find(|section| section.computer == card.to) {
                if let Some(body) = &body {
                    section.told(body);
                }
                // Whether each needs a sign-in is its agent's to say.
                let looks: Vec<String> = card.steps.iter().filter(|step| matches!(step.stand, Stand::Looks)).map(|step| step.there.clone()).collect();
                section.connection.ask_usage(&looks, waker, true);
            }
        }
        if matches!(card.stage, Stage::Signing) {
            came |= self.tend_steps(&mut card, waker);
        }
        self.elsewhere = Some(card);
        came
    }

    fn tend_steps(&mut self, card: &mut Elsewhere, waker: &Waker) -> bool {
        let Some(connection) = self.computer(&card.to).map(|section| section.connection.clone()) else { return false };
        let mut came = false;
        // Its computer was away for so long that another way leads there now:
        // what goes on there is seen by that one.
        if let Some(at) = card.steps.iter().position(|step| matches!(&step.stand, Stand::Signs(signs) if !signs.connection.same(&connection))) {
            self.begin_step(card, at, &connection, waker);
            came = true;
        }
        let Some(there) = self.computer(&card.to) else { return came };
        for at in 0..card.steps.len() {
            let owner = card.steps[at].with.map(|with| &card.steps[with].stand).map(|stand| (matches!(stand, Stand::Done(_) | Stand::Ready), matches!(stand, Stand::Skipped | Stand::Refused(_))));
            let step = &mut card.steps[at];
            let next = match &mut step.stand {
                // One that uses another's is signed in as that is.
                Stand::Looks | Stand::Waits if owner.is_some() => match owner {
                    Some((true, _)) => Some(Stand::Ready),
                    Some((_, true)) => Some(Stand::Skipped),
                    _ if matches!(step.stand, Stand::Looks) => Some(Stand::Waits),
                    _ => None,
                },
                Stand::Looks if !connection.asking_usage(&step.there) => Some(match connection.reading(&step.there) {
                    Some(Told::Problem(Problem::SignedOut)) => Stand::Waits,
                    Some(Told::Left(..)) if connection.account(&step.there).is_some_and(|who| !step.address.is_empty() && !same(&who, &step.address)) => Stand::Other(connection.account(&step.there).unwrap_or_default()),
                    Some(Told::Left(..)) => connection.account(&step.there).map_or(Stand::Ready, Stand::Done),
                    Some(Told::Problem(Problem::Unsupported)) => Stand::Ready,
                    // It could not be read: the sign-in tells.
                    _ => Stand::Waits,
                }),
                Stand::Signs(signs) => {
                    let mut next = None;
                    for told in signs.told.try_iter() {
                        came = true;
                        match told {
                            Heard::Terminal(terminal) => signs.terminal = Some(terminal),
                            Heard::Refused(why) => next = Some(Stand::Failed(there.refusal(&why))),
                            Heard::Over(Some(0), _) => next = Some(Stand::Asks),
                            // The way there went, not the sign-in.
                            Heard::Over(None, _) if signs.connection.retired() => {}
                            Heard::Over(_, Some(said)) => next = Some(Stand::Failed(there.said(&format!("{} said: {said}", step.agent.title())))),
                            Heard::Over(_, None) => next = Some(Stand::Failed("The sign-in ended before it was done.".to_owned())),
                        }
                    }
                    if matches!(next, Some(Stand::Asks)) {
                        connection.ask_usage(std::slice::from_ref(&step.there), waker, true);
                    }
                    next
                }
                Stand::Asks if !connection.asking_usage(&step.there) => {
                    let who = connection.account(&step.there).unwrap_or_default();
                    Some(match who.is_empty() || step.address.is_empty() || same(&who, &step.address) {
                        true => Stand::Done(who),
                        false => Stand::Other(who),
                    })
                }
                _ => None,
            };
            if let Some(next) = next {
                step.stand = next;
                came = true;
            }
        }
        // The next begins once nothing of the one before needs the person,
        // and its computer is there.
        let busy = |stand: &Stand| matches!(stand, Stand::Signs(_) | Stand::Asks | Stand::Other(_) | Stand::Failed(_));
        if !card.steps.iter().any(|step| busy(&step.stand))
            && !is_away(&connection)
            && let Some(at) = card.steps.iter().position(|step| matches!(step.stand, Stand::Waits) && step.with.is_none())
            && !card.steps[..at].iter().any(|step| matches!(step.stand, Stand::Looks))
        {
            self.begin_step(card, at, &connection, waker);
            came = true;
        }
        came
    }

    /// Begins the sign-in of a step: the agent's own, on its computer. One
    /// that goes on there already is shown again.
    fn begin_step(&mut self, card: &mut Elsewhere, at: usize, connection: &Connection, waker: &Waker) {
        let step = &mut card.steps[at];
        let mut words = vec!["sign-in".to_owned(), step.there.clone()];
        words.extend(Some(step.address.clone()).filter(|address| !address.is_empty()));
        let (tx, told) = mpsc::channel();
        let wanted = Arc::new(AtomicBool::new(true));
        let (asked, waker, goes) = (connection.clone(), waker.clone(), wanted.clone());
        let sent = std::thread::Builder::new().name("sign-in".into()).spawn(move || {
            let answer = asked.profiles(&words).and_then(|body| J::parse(&body).and_then(|told| told.num("terminal")).map(|terminal| terminal as u32).ok_or_else(|| "This computer did not answer.".to_owned()));
            let over = match answer {
                Err(why) => Heard::Refused(why),
                Ok(terminal) => {
                    if tx.send(Heard::Terminal(terminal)).is_err() || !goes.load(Ordering::Acquire) {
                        // The card went meanwhile.
                        let _ = asked.profiles(&["sign-in-over".to_owned(), terminal.to_string()]);
                        return;
                    }
                    waker.wake();
                    let status = ended(&asked, terminal, &goes);
                    Heard::Over(status, status.filter(|status| *status != 0).and_then(|_| said_last(&asked, terminal)))
                }
            };
            let _ = tx.send(over);
            waker.wake();
        });
        step.stand = match sent {
            Ok(_) => Stand::Signs(Signs { terminal: None, page: None, away: false, told, wanted, connection: connection.clone() }),
            Err(_) => Stand::Failed("Moonship could not start it.".to_owned()),
        };
        card.top = f64::MAX;
        self.focus = Some(Spot::Elsewhere(At::Terminal));
    }

    /// What a press on the card does.
    pub(super) fn press_elsewhere(&mut self, at: At, layout: &Layout, waker: &Waker) -> Outcome {
        match at {
            At::Lacking => return self.see_lacking(waker),
            At::Use => return self.elsewhere_chosen("elsewhere", waker),
            _ => {}
        }
        let Some(mut card) = self.elsewhere.take() else { return Outcome::Stay };
        let choosing = matches!(card.stage, Stage::Choosing);
        let mut outcome = Outcome::Stay;
        let mut close = false;
        match at {
            At::To if choosing => outcome = Outcome::Elsewhere(layout.rect(self, &Spot::Elsewhere(At::To)).unwrap_or_default()),
            At::Tick(id) if choosing => {
                if let Some(account) = self.accounts(&card).into_iter().find(|account| account.profile.id == id) {
                    let goes = self.goes(&card, &account.profile, &account.place);
                    card.wishes.entry(id).or_default().goes = Some(!goes);
                }
            }
            At::Key(id, name) if choosing => {
                let keys = &mut card.wishes.entry(id).or_default().keys;
                match keys.iter().position(|known| *known == name) {
                    Some(at) => drop(keys.remove(at)),
                    None => keys.push(name),
                }
            }
            At::Take(id) if choosing => {
                let take = &mut card.wishes.entry(id).or_default().take;
                *take = !*take;
            }
            At::Add if choosing => self.make(&mut card, waker),
            At::Page => {
                let page = card.steps.iter().find_map(|step| if let Stand::Signs(signs) = &step.stand { signs.page.clone() } else { None });
                outcome = page.map_or(Outcome::Stay, Outcome::Page);
            }
            At::Skip(at) => {
                if let Some(step) = card.steps.get_mut(at).filter(|step| matches!(step.stand, Stand::Signs(_) | Stand::Failed(_))) {
                    step.stand = Stand::Skipped;
                }
            }
            At::Again(at) => {
                if let Some(connection) = self.computer(&card.to).map(|section| section.connection.clone())
                    && at < card.steps.len()
                {
                    // One at a time: the one under way waits again.
                    for step in &mut card.steps {
                        if matches!(step.stand, Stand::Signs(_)) {
                            step.stand = Stand::Waits;
                        }
                    }
                    card.steps[at].opened = None;
                    self.begin_step(&mut card, at, &connection, waker);
                }
            }
            At::Keep(at) => {
                if let Some(step) = card.steps.get_mut(at)
                    && let Stand::Other(who) = &step.stand
                {
                    step.stand = Stand::Done(who.clone());
                }
            }
            At::Terminal => self.focus = Some(Spot::Elsewhere(At::Terminal)),
            At::Cancel | At::Later | At::Done => close = true,
            _ => {}
        }
        self.elsewhere = Some(card);
        if close {
            self.close_elsewhere();
        } else {
            self.tend_elsewhere(waker);
        }
        outcome
    }

    /// Esc on the card: the keys leave the Terminal first, as they leave a
    /// field; then the rest is left as it is.
    pub(super) fn leave_elsewhere(&mut self) {
        if self.elsewhere_types() {
            self.focus = None;
        } else if self.elsewhere.as_ref().is_some_and(|card| !matches!(card.stage, Stage::Making(_))) {
            self.close_elsewhere();
        }
    }

    /// Return on the card: its one main button.
    pub(super) fn elsewhere_main(&mut self, layout: &Layout, waker: &Waker) -> Outcome {
        let main = layout.elsewhere.as_ref().and_then(|laid| laid.foot.iter().find_map(|(piece, _)| if let Piece::Button(at, _, Look::Primary, false) = piece { Some(at.clone()) } else { None }));
        main.map_or(Outcome::Stay, |at| self.press_elsewhere(at, layout, waker))
    }

    pub(super) fn scroll_elsewhere(&mut self, by: f64, laid: &Laid, scale: f64) {
        let room = laid.room(scale);
        if let Some(card) = &mut self.elsewhere {
            let top = if card.top > 1e9 { laid.top } else { card.top };
            card.top = crate::between(top.min(room) - by, 0., room);
        }
    }

    /// Scrolls the rows so that `spot`, which has the keys, is in sight.
    pub(super) fn show_on_card(&mut self, spot: &Spot, laid: &Laid, scale: f64) {
        let Some((_, r)) = laid.rows.iter().find(|(piece, _)| piece.at().is_some_and(|at| *spot == Spot::Elsewhere(at))) else { return };
        let pad = (10. * scale).round() as i32;
        let (top, bottom) = (r.y - pad, r.y + r.height + pad);
        let by = match (top < laid.view.y, bottom > laid.view.y + laid.view.height) {
            (true, _) => laid.view.y - top,
            (_, true) => laid.view.y + laid.view.height - bottom,
            _ => return,
        };
        self.scroll_elsewhere(f64::from(by) / scale, laid, scale);
    }

    /// Sends what is ticked to the other computer, each at once on its own:
    /// what was made is there, whatever becomes of the next.
    fn make(&mut self, card: &mut Elsewhere, waker: &Waker) {
        let (Some(here), Some(there)) = (self.computer(&card.from), self.computer(&card.to)) else { return };
        let (from, to) = (here.connection.clone(), there.connection.clone());
        struct Order {
            here: String,
            /// Whose sign-in here it uses, by id.
            whose: String,
            /// What it is made with, of this name; none where it is there.
            new: Option<(Agent, String, Along)>,
            /// What is set of the one there.
            changes: Vec<(&'static str, String)>,
            /// Its keys that go, by name.
            keys: Vec<String>,
            there: String,
            fallback: String,
        }
        let accounts = self.accounts(card);
        let mut ids: HashMap<String, String> = HashMap::new();
        let mut orders = Vec::new();
        let mut steps = Vec::new();
        for account in &accounts {
            let id = &account.profile.id;
            let wish = card.wishes.get(id).cloned().unwrap_or_default();
            let is_there = match &account.place {
                Place::There(there) | Place::Out(there) => Some(there.clone()),
                _ => None,
            };
            if let Some(there) = &is_there {
                ids.insert(id.clone(), there.clone());
            }
            let goes = self.goes(card, &account.profile, &account.place);
            let changes = account.changes(&wish, goes);
            if !goes && !changes {
                continue;
            }
            let whose = if account.profile.sign_in.is_empty() { id.clone() } else { account.profile.sign_in.clone() };
            let new = match &account.place {
                Place::New(name, _) => Some((account.profile.agent, name.clone(), account.along.clone())),
                _ => None,
            };
            let sent = new.is_some() || changes;
            let with = steps.iter().position(|step: &Step| step.here == whose && whose != *id);
            steps.push(Step {
                here: id.clone(),
                there: is_there.clone().unwrap_or_default(),
                agent: account.profile.agent,
                name: called(&account.profile),
                address: account.address.clone(),
                mine: true,
                with,
                opened: None,
                stand: match goes {
                    true if has_login(account.profile.agent) => Stand::Looks,
                    true => Stand::Ready,
                    false => Stand::Settled,
                },
            });
            orders.push(Order {
                here: id.clone(),
                whose,
                new,
                changes: if changes { account.changes.clone() } else { Vec::new() },
                keys: if sent { wish.keys.into_iter().filter(|key| account.along.keys.contains(key)).collect() } else { Vec::new() },
                there: is_there.unwrap_or_default(),
                fallback: if sent { account.profile.fallback.clone() } else { String::new() },
            });
        }
        if orders.is_empty() {
            return;
        }
        let (tx, made) = mpsc::channel();
        let waker = waker.clone();
        let sent = std::thread::Builder::new().name("accounts".into()).spawn(move || {
            let mut body = None;
            for order in &orders {
                // Its keys, read as they are sent and kept nowhere.
                let read = |key: &String| {
                    let value = from.profiles(&["value".to_owned(), order.here.clone(), key.clone()]).ok().and_then(|answer| J::parse(&answer)?.str("value").map(str::to_owned));
                    value.map(|value| ("variable", format!("{key}={value}"))).ok_or_else(|| format!("{key} could not be read here."))
                };
                let keys: Result<Vec<_>, String> = order.keys.iter().map(read).collect();
                let done = keys.and_then(|keys| {
                    let Some((agent, name, along)) = &order.new else {
                        for (key, value) in order.changes.iter().cloned().chain(keys) {
                            body = Some(to.profiles(&["set".to_owned(), order.there.clone(), key.to_owned(), value])?);
                        }
                        return Ok(order.there.clone());
                    };
                    // Its sign-in is its own there, or that of the one whose
                    // it uses here where that is there too.
                    let whose = ids.get(&order.whose).filter(|_| order.whose != order.here).map_or("own", String::as_str);
                    let mut words = along.words(*agent, name, has_login(*agent).then_some(whose));
                    words.extend(keys.into_iter().flat_map(|(key, value)| [key.to_owned(), value]));
                    let answer = to.profiles(&words)?;
                    let id = J::parse(&answer).and_then(|told| told.str("added").map(str::to_owned)).ok_or("This computer did not say what it made.")?;
                    body = Some(answer);
                    Ok(id)
                });
                if let Ok(id) = &done {
                    ids.insert(order.here.clone(), id.clone());
                }
                // Though the card may be gone: what was begun is made whole.
                let _ = tx.send(Made::One(order.here.clone(), done));
                waker.wake();
            }
            // What starts in its place while its plan is used up, once all
            // are there.
            for order in orders.iter().filter(|order| !order.fallback.is_empty()) {
                if let (Some(id), Some(fallback)) = (ids.get(&order.here), ids.get(&order.fallback))
                    && let Ok(answer) = to.profiles(&["set".to_owned(), id.clone(), "fallback".to_owned(), fallback.clone()])
                {
                    body = Some(answer);
                }
            }
            let _ = tx.send(Made::All(body));
            waker.wake();
        });
        if sent.is_ok() {
            (card.stage, card.steps) = (Stage::Making(made), steps);
        }
    }

    /// What the card says under its name: what comes, or that nothing is
    /// missing there. It hangs on no tick, so that nothing moves as one is
    /// set.
    fn intro(&self, card: &Elsewhere, here: &Section, there: &Section) -> String {
        let to = there.place();
        let accounts = self.accounts(card);
        let settles = match card.stage {
            Stage::Choosing => !accounts.is_empty() && accounts.iter().all(|account| matches!(account.place, Place::There(_))),
            _ => card.steps.iter().all(|step| matches!(step.stand, Stand::Settled)),
        };
        let differs = !matches!(card.stage, Stage::Choosing) || accounts.iter().any(|account| account.differs.is_some());
        match (settles, accounts.len()) {
            (false, 1) => "Its settings go there now. Then you sign in to it there, once: a login stays on the computer it was made on.".to_owned(),
            (false, _) => "Their settings go there now. Then you sign in to each one there, once: a login stays on the computer it was made on.".to_owned(),
            (_, 1) if differs => format!("It is on {to} already, and can take the settings of {}.", here.place()),
            (_, 1) => format!("It is on {to} already. There is nothing to add."),
            _ if differs => format!("They are all on {to} already. One that is set differently there can take the settings of {}.", here.place()),
            _ => format!("They are all on {to} already. There is nothing to add."),
        }
    }

    /// The card, in `r`: the place of the list and the profile.
    pub(super) fn lay_elsewhere(&self, r: Rect, scale: f64) -> Option<Laid> {
        let card = self.elsewhere.as_ref()?;
        let (Some(here), Some(there)) = (self.computer(&card.from), self.computer(&card.to)) else { return Some(Laid::default()) };
        let px = |n: f64| (n * scale).round() as i32;
        let side = if r.width < px(440.) { px(14.) } else { px(SIDE) };
        let inner = Rect { x: r.x + side, y: r.y + px(TOP), width: (r.width - 2 * side).max(0), height: (r.height - px(TOP)).max(0) };
        let mut laid = Laid::default();
        let mut y = inner.y;
        let line = Rect { y, height: px(TITLE), ..inner };
        let words = |words: String, ink, style| Piece::Words(words, ink, style, Align::Start);
        match card.stage {
            Stage::Choosing | Stage::Making(_) => {
                let title = "Use Your Accounts on";
                let w = wide(Style::Dialog, title, scale);
                laid.head.push((words(title.to_owned(), Ink::Label, Style::Dialog), Rect { width: w + 1, ..line }));
                let name = visible(&there.title);
                let select = the::select_wide(&name, scale).min((inner.width - w - px(9.)).max(0));
                laid.head.push((Piece::Select(name), Rect { x: line.x + w + px(9.), width: select, ..line }));
                y += px(TITLE + 7.);
                for sentence in lines_of(&self.intro(card, here, there), Style::Message, inner.width, 3, scale) {
                    laid.head.push((words(sentence, Ink::Secondary, Style::Message), Rect { y, height: px(WORDS), ..inner }));
                    y += px(WORDS);
                }
            }
            Stage::Signing => {
                let (title, tail) = self.signing_title(card, there);
                let w = wide(Style::Dialog, &title, scale);
                laid.head.push((words(page::cut(Style::Dialog, &title, inner.width, scale), Ink::Label, Style::Dialog), Rect { width: w.min(inner.width) + 1, ..line }));
                if !tail.is_empty() && w + px(10.) + wide(Style::Quiet, &tail, scale) <= inner.width {
                    laid.head.push((words(tail, Ink::Secondary, Style::Quiet), Rect { x: line.x + w + px(10.), y: line.y + px(1.), width: inner.width - w - px(10.), ..line }));
                }
                y += px(TITLE);
            }
        }
        y += px(12.);
        let foot = Rect { y: r.y + r.height - px(FOOT) - px(10.), height: px(FOOT), ..inner };
        laid.view = Rect { x: r.x, y, width: r.width, height: (foot.y - px(8.) - y).max(0) };
        // The rows, from the view's top; then as far up as they are scrolled.
        let column = Rect { y, ..inner };
        let end = match card.stage {
            Stage::Choosing | Stage::Making(_) => self.lay_accounts(card, here, there, column, &mut laid, scale),
            Stage::Signing => self.lay_steps(card, here, there, column, &mut laid, scale),
        };
        laid.full = end - y;
        let room = (laid.full - laid.view.height).max(0);
        // The sign-in under way is in sight, whole.
        let top = match laid.rows.iter().find(|(piece, _)| *piece == Piece::Ground) {
            Some((_, ground)) if card.top > 1e9 => (ground.y + ground.height + px(PAD) - y - laid.view.height).max(0),
            _ => (card.top.min(1e6) * scale).round() as i32,
        }
        .min(room);
        for (_, r) in laid.rows.iter_mut() {
            r.y -= top;
        }
        for (_, r) in laid.told.iter_mut() {
            r.y -= top;
        }
        if let Some(cells) = &mut laid.cells {
            cells.y -= top;
        }
        laid.top = f64::from(top) / scale;
        laid.group = Rect { y: y - top, height: laid.full, ..column };
        self.lay_elsewhere_foot(card, there, foot, &mut laid, scale);
        Some(laid)
    }

    /// The accounts of here, each with its check, what goes along of it and
    /// what stays. Where the last ends.
    fn lay_accounts(&self, card: &Elsewhere, here: &Section, there: &Section, column: Rect, laid: &mut Laid, scale: f64) -> i32 {
        let px = |n: f64| (n * scale).round() as i32;
        let (from, to) = (here.place(), there.place());
        let off = !matches!(card.stage, Stage::Choosing);
        let mut y = column.y;
        let accounts = self.accounts(card);
        for (n, account) in accounts.iter().enumerate() {
            let id = &account.profile.id;
            let wish = card.wishes.get(id).cloned().unwrap_or_default();
            let goes = self.goes(card, &account.profile, &account.place);
            let top = y;
            if n > 0 {
                laid.rows.push((Piece::Over, Rect { y, height: px(1.).max(1), ..column }));
            }
            let (check_x, tile_x) = (column.x + px(IN), column.x + px(IN + CHECK + 11.));
            let x = tile_x + px(SIGN + 11.);
            let end = column.x + column.width - px(IN);
            let room = (end - x).max(0);
            // What stands at its end, where it does not go.
            let state = match &account.place {
                Place::NoAgent => format!("{} is not installed there", account.profile.agent.title()),
                Place::Looks => "Checking…".to_owned(),
                Place::There(_) => "Already there".to_owned(),
                Place::Out(_) => "Not signed in there".to_owned(),
                Place::New(..) if account.out => "Not signed in here".to_owned(),
                Place::New(..) => String::new(),
            };
            let name = visible(&if account.profile.name.is_empty() || column.width < px(420.) { called(&account.profile) } else { account.profile.title.clone() });
            let name_w = wide(Style::Quiet, &name, scale);
            let state_w = if state.is_empty() { 0 } else { wide(Style::Message, &state, scale) + px(12.) };
            let address_w = wide(Style::Message, &account.address, scale);
            let mut lines: Vec<(Piece, Rect)> = Vec::new();
            let mut ly = y + px(PAD);
            let first = Rect { x, y: ly, width: room, height: px(FIRST) };
            lines.push((Piece::Words(page::cut(Style::Quiet, &name, room - state_w, scale), if matches!(account.place, Place::NoAgent) { Ink::Tertiary } else { Ink::Label }, Style::Quiet, Align::Start), first));
            let beside = !account.address.is_empty() && name_w + px(9.) + address_w + state_w <= room;
            if beside {
                lines.push((Piece::Words(account.address.clone(), Ink::Secondary, Style::Message, Align::Start), Rect { x: x + name_w + px(9.), width: address_w + 1, ..first }));
            }
            if !state.is_empty() {
                lines.push((Piece::Words(state, Ink::Tertiary, Style::Message, Align::End), first));
            }
            ly += px(FIRST);
            // Its words, those under a check after it.
            let side = px(CHECK);
            let after = side + px(8.);
            let put = |lines: &mut Vec<(Piece, Rect)>, ly: &mut i32, from: i32, said: Vec<String>, ink: Ink| {
                for line in said {
                    lines.push((Piece::Words(page::cut(Style::Message, &line, room - from, scale), ink, Style::Message, Align::Start), Rect { x: x + from, y: *ly, width: room - from, height: px(WORDS) }));
                    *ly += px(WORDS);
                }
            };
            let say = |lines: &mut Vec<(Piece, Rect)>, ly: &mut i32, (from, words): (i32, &str), ink: Ink, most: usize| put(lines, ly, from, lines_of(words, Style::Message, room - from, most, scale), ink);
            let check = |lines: &mut Vec<(Piece, Rect)>, ly: &mut i32, at: At, (on, off): (bool, bool), words: &str| {
                let row = Rect { x, y: *ly + px(3.), width: room, height: px(KEY) };
                lines.push((Piece::Check(at, on, off), Rect { x, y: row.y + (row.height - side) / 2, width: side, height: side }));
                lines.push((Piece::Words(page::cut(Style::Message, words, room - after, scale), if on { Ink::Label } else { Ink::Secondary }, Style::Message, Align::Start), Rect { x: x + after, width: room - after, ..row }));
                *ly += px(KEY + 3.);
            };
            if !beside && !account.address.is_empty() {
                say(&mut lines, &mut ly, (0, &account.address), Ink::Secondary, 1);
            }
            if let Place::New(name, Some(who)) = &account.place {
                say(&mut lines, &mut ly, (0, &format!("{} on {to} is signed in as {who}. This one is added as {name}.", called(&account.profile))), Ink::Secondary, 3);
            }
            let bits = self.goes_along(here, account).join(" · ");
            // Where something is set there, only as it is asked for.
            if let Some(has) = account.differs.as_ref().filter(|_| !account.brings()) {
                check(&mut lines, &mut ly, At::Take(id.clone()), (wish.take, off), &format!("Take {from}’s settings"));
                put(&mut lines, &mut ly, after, in_full(if bits.is_empty() { "Nothing is set here" } else { &bits }, Style::Message, room - after, scale), Ink::Secondary);
                if !has.is_empty() {
                    say(&mut lines, &mut ly, (after, &format!("There now: {has}")), Ink::Tertiary, 2);
                }
            } else if account.brings() && !bits.is_empty() {
                put(&mut lines, &mut ly, 0, in_full(&bits, Style::Message, room, scale), Ink::Secondary);
            }
            if account.brings() || wish.take && account.differs.is_some() {
                for sentence in account.along.stays_words(account.profile.agent, &from, &to) {
                    say(&mut lines, &mut ly, (if account.brings() { 0 } else { after }, &sentence), Ink::Tertiary, 3);
                }
                for key in &account.along.keys {
                    let on = wish.keys.contains(key);
                    let (words, stays) = (format!("Copy {key} to {to} too"), format!("Stays on {from}"));
                    let row = Rect { y: ly + px(3.), height: px(KEY), ..first };
                    check(&mut lines, &mut ly, At::Key(id.clone(), key.clone()), (on, off || !(goes || wish.take)), &words);
                    // Where there is no room for it the empty tick says it.
                    if !on && after + wide(Style::Message, &words, scale) + px(12.) + wide(Style::Message, &stays, scale) <= room {
                        lines.push((Piece::Words(stays, Ink::Tertiary, Style::Message, Align::End), row));
                    }
                }
            }
            y = ly + px(PAD);
            // The check and the tile stand at its first two lines.
            let head = if ly - (top + px(PAD)) >= px(FIRST + WORDS) { px(FIRST + WORDS) } else { px(FIRST) };
            let middle = top + px(PAD) + head / 2;
            let at = |x: i32, side: i32| Rect { x, y: middle - side / 2, width: side, height: side };
            match account.place {
                Place::New(..) | Place::Out(_) => laid.rows.push((Piece::Check(At::Tick(id.clone()), goes, off), at(check_x, px(CHECK)))),
                Place::There(_) => laid.rows.push((Piece::There, at(check_x, px(CHECK)))),
                _ => {}
            }
            laid.rows.push((Piece::Tile(account.profile.agent, matches!(account.place, Place::NoAgent)), at(tile_x, px(SIGN))));
            laid.told.push((id.clone(), Rect { y: top, height: y - top, ..column }));
            laid.rows.extend(lines);
        }
        y
    }

    /// What goes along of an account, in the words its page has: its name
    /// where the one there has none, its colour, what it starts with, its
    /// variables but for the keys, and what starts in its place.
    fn goes_along(&self, here: &Section, account: &Account) -> Vec<String> {
        let (profile, along) = (&account.profile, &account.along);
        let arguments = along.says.iter().any(|(key, _)| *key == "arguments");
        let sent = Profile { arguments: if arguments { profile.arguments.clone() } else { String::new() }, environment: along.variables.clone(), ..profile.clone() };
        let name = account.changes.iter().find(|(key, _)| *key == "name").map(|(_, name)| format!("Named {name}"));
        let stands_in = account.stands_in.as_ref().map(|name| format!("{name} while its plan is used up"));
        name.into_iter().chain(self.settings_of(here, &sent)).chain(stands_in).collect()
    }

    /// The title while they sign in, and what is after it.
    fn signing_title(&self, card: &Elsewhere, there: &Section) -> (String, String) {
        let to = visible(&the_titled(&there.place()));
        let count = |of: fn(&Stand) -> bool| card.steps.iter().filter(|step| of(&step.stand)).count();
        let (ready, all) = (count(Stand::well), card.steps.len());
        if count(Stand::over) < all {
            let now = card.steps.iter().position(|step| !step.stand.over()).unwrap_or(0) + 1;
            return (format!("Sign In on {to}"), if all > 1 { format!("{now} of {all}") } else { String::new() });
        }
        let refused = count(|stand| matches!(stand, Stand::Refused(_)));
        let left = [(refused, "not added"), (all - ready - refused, "not signed in")].into_iter().filter(|(n, _)| *n > 0).map(|(n, what)| format!("{n} {what}")).collect::<Vec<_>>().join(", ");
        match ready {
            0 if refused == all => (format!("Not Added to {to}"), String::new()),
            0 => (format!("Not Signed In on {to} Yet"), String::new()),
            1 => (format!("1 Account Is Ready on {to}"), left),
            n => (format!("{n} Accounts Are Ready on {to}"), left),
        }
    }

    /// How a step is marked, what is said of it, and its buttons.
    fn step_words(&self, card: &Elsewhere, here: &Section, there: &Section, at: usize) -> (Marked, String, Vec<(At, &'static str)>) {
        let step = &card.steps[at];
        let to = there.place();
        let skip = (At::Skip(at), "Skip");
        let (marked, words, mut buttons) = match &step.stand {
            Stand::Signs(signs) if signs.away || is_away(&there.connection) => (Marked::Waits, format!("{} is not connected. It goes on once it is back.", the_titled(&to)), vec![skip]),
            Stand::Signs(signs) => match (&signs.page, step.agent) {
                (None, _) => (Marked::Turns, format!("Starting its sign-in on {to}…"), vec![skip]),
                (Some(page), _) if !is_the_makers(page) => (Marked::Asks, "The page below is at an address Moonship does not know. Look at it before you open it.".to_owned(), vec![(At::Page, "Open the Page"), skip]),
                // As whom, since a browser is often signed in as another.
                (Some(_), agent) => {
                    let who = &step.address;
                    let words = match (agent, who.is_empty()) {
                        (Agent::Codex, true) => "In your browser, type the code below. It goes on by itself.".to_owned(),
                        (Agent::Codex, false) => format!("In your browser, sign in as {who} and type the code below. It goes on by itself."),
                        (_, true) => "In your browser, press Authorize. Then paste the code here.".to_owned(),
                        (_, false) => format!("In your browser, press Authorize as {who}. Then paste the code here."),
                    };
                    (Marked::Asks, words, vec![(At::Page, "Open the Page Again"), skip])
                }
            },
            Stand::Looks => (Marked::Turns, "Checking whether it is signed in…".to_owned(), vec![]),
            Stand::Waits => match step.with {
                Some(with) => (Marked::Waits, format!("Signs in with {}", card.steps[with].name), vec![]),
                None => (Marked::Waits, "Waits for its turn".to_owned(), vec![]),
            },
            Stand::Asks => (Marked::Turns, "Signed in. Checking the account…".to_owned(), vec![]),
            Stand::Other(who) => (Marked::Asks, if step.mine { format!("Signed in as {who}. On {} it is {}.", here.place(), step.address) } else { format!("Signed in as {who}. Before, it was {}.", step.address) }, vec![(At::Keep(at), "Keep It"), (At::Again(at), "Sign In Again")]),
            Stand::Done(who) if who.is_empty() => (Marked::Done, "Signed in".to_owned(), vec![]),
            Stand::Done(who) => (Marked::Done, format!("Signed in as {who}"), vec![]),
            Stand::Ready => (Marked::Done, match step.with {
                Some(with) => format!("Signed in with {}", card.steps[with].name),
                None => "Ready: it needs no sign-in".to_owned(),
            }, vec![]),
            Stand::Settled => (Marked::Done, format!("Has the settings of {} now", here.place()), vec![]),
            Stand::Skipped => (Marked::Waits, "Not signed in".to_owned(), vec![(At::Again(at), "Sign In…")]),
            Stand::Refused(why) => (Marked::Failed, format!("{} {}", if step.there.is_empty() { "Not added." } else { "Its settings were not all changed." }, crate::updates::sentence(&there.refusal(why))), vec![]),
            Stand::Failed(why) => (Marked::Failed, crate::updates::sentence(why), vec![(At::Again(at), "Try Again"), skip]),
        };
        // Of one alone the card's own button is the way out.
        if card.steps.len() == 1 {
            buttons.retain(|(at, _)| !matches!(at, At::Skip(_)));
        }
        (marked, words, buttons)
    }

    fn lay_steps(&self, card: &Elsewhere, here: &Section, there: &Section, column: Rect, laid: &mut Laid, scale: f64) -> i32 {
        let px = |n: f64| (n * scale).round() as i32;
        let mut y = column.y;
        for (at, step) in card.steps.iter().enumerate() {
            let top = y;
            if at > 0 {
                laid.rows.push((Piece::Over, Rect { y, height: px(1.).max(1), ..column }));
            }
            let tile_x = column.x + px(IN);
            let x = tile_x + px(SIGN + 11.);
            let right = column.x + column.width - px(IN);
            let (marked, words, buttons) = self.step_words(card, here, there, at);
            let widths: Vec<i32> = buttons.iter().map(|(_, words)| wide(Style::Entry, words, scale) + px(22.)).collect();
            let need: i32 = widths.iter().sum::<i32>() + px(8.) * widths.len().saturating_sub(1) as i32;
            let shows = matches!(step.stand, Stand::Signs(_));
            // Beside its words where they keep room, else under them, or
            // under the Terminal.
            let sign = px(13. + 6.);
            let beside = buttons.is_empty() || right - px(14.) - need - x - sign >= wide(Style::Message, &words, scale).min(px(300.));
            let end = if beside && !buttons.is_empty() { right - need - px(14.) } else { right };
            let name = visible(&step.name);
            let first = Rect { x, y: y + px(PAD - 1.), width: (end - x).max(0), height: px(FIRST) };
            laid.rows.push((Piece::Words(page::cut(Style::Quiet, &name, first.width, scale), Ink::Label, Style::Quiet, Align::Start), first));
            let after = x + wide(Style::Quiet, &name, scale) + px(9.);
            // Who it is to be, until it says so itself.
            let says = matches!(&step.stand, Stand::Done(who) if !who.is_empty()) || matches!(step.stand, Stand::Other(_));
            if !step.address.is_empty() && !says && after + wide(Style::Message, &step.address, scale) <= end {
                laid.rows.push((Piece::Words(step.address.clone(), Ink::Secondary, Style::Message, Align::Start), Rect { x: after, width: end - after, ..first }));
            }
            let mut ly = first.y + first.height;
            laid.rows.push((Piece::Sign(marked), Rect { x, y: ly, width: px(13.), height: px(WORDS) }));
            let ink = if matches!(marked, Marked::Asks | Marked::Failed) { Ink::Label } else { Ink::Secondary };
            for line in lines_of(&words, Style::Message, (end - x - sign).max(0), 3, scale) {
                laid.rows.push((Piece::Words(page::cut(Style::Message, &line, end - x - sign, scale), ink, Style::Message, Align::Start), Rect { x: x + sign, y: ly, width: (end - x - sign).max(0), height: px(WORDS) }));
                ly += px(WORDS);
            }
            let head = ly - first.y;
            laid.rows.push((Piece::Tile(step.agent, false), Rect { x: tile_x, y: first.y + px(FIRST + WORDS) / 2 - px(SIGN) / 2, width: px(SIGN), height: px(SIGN) }));
            let place = |laid: &mut Laid, mut bx: i32, by: i32| {
                for ((spot, words), w) in buttons.iter().zip(&widths) {
                    laid.rows.push((Piece::Button(spot.clone(), (*words).to_owned(), Look::Plain, false), Rect { x: bx, y: by, width: *w, height: px(BUTTON) }));
                    bx += w + px(8.);
                }
            };
            if beside {
                place(laid, right - need, first.y + (head - px(BUTTON)) / 2);
            }
            if shows {
                let (cw, ch) = card.cell.get();
                let (cw, ch) = (if cw == 0 { px(8.) } else { cw as i32 }, if ch == 0 { px(17.) } else { ch as i32 });
                let edge = px(EDGE);
                let others = (card.steps.len() as i32 - 1).max(0) * px(2. * PAD + FIRST + WORDS);
                let left = laid.view.height - others - head - px(3. * PAD) - 2 * edge - if beside { 0 } else { px(BUTTON + 8.) };
                let width = column.width - 2 * px(IN);
                let rows = crate::between(left / ch, ROWS, rows_of(step.agent, (width - 2 * edge) / cw.max(1)));
                let ground = Rect { x: column.x + px(IN), y: ly + px(PAD), width, height: rows * ch + 2 * edge };
                laid.rows.push((Piece::Ground, ground));
                let room = ground.width - 2 * edge;
                laid.cells = Some(Rect { x: ground.x + edge, y: ground.y + edge, width: room - room % cw.max(1), height: rows * ch });
                ly = ground.y + ground.height;
            }
            if !beside {
                place(laid, if shows { column.x + px(IN) } else { x }, ly + px(8.));
                ly += px(8. + BUTTON);
            }
            y = ly + px(PAD);
            laid.told.push((step.here.clone(), Rect { y: top, height: y - top, ..column }));
        }
        y
    }

    fn lay_elsewhere_foot(&self, card: &Elsewhere, there: &Section, r: Rect, laid: &mut Laid, scale: f64) {
        let px = |n: f64| (n * scale).round() as i32;
        let line = Rect { y: r.y + px(12.), height: px(CONTROL), ..r };
        laid.foot.push((Piece::Rule, Rect { height: px(1.).max(1), ..r }));
        let (said, buttons): (Vec<String>, Vec<Piece>) = match card.stage {
            Stage::Choosing | Stage::Making(_) => {
                let accounts_ = self.accounts(card);
                let goes: Vec<&Account> = accounts_.iter().filter(|account| self.goes(card, &account.profile, &account.place)).collect();
                let new = goes.iter().filter(|account| matches!(account.place, Place::New(..))).count();
                let takes = accounts_.iter().filter(|account| account.differs.is_some() && card.wishes.get(&account.profile.id).is_some_and(|wish| wish.take)).filter(|account| !self.goes(card, &account.profile, &account.place)).count();
                let n = goes.len();
                // One that uses another's sign-in has none of its own.
                let signs = goes.iter().filter(|account| has_login(account.profile.agent) && !goes.iter().any(|other| other.profile.id == account.profile.sign_in && other.profile.id != account.profile.id)).count();
                let many = |verb: &str, n: usize| if n == 1 { format!("{verb} 1 Account") } else { format!("{verb} {n} Accounts") };
                let making = matches!(card.stage, Stage::Making(_));
                let main = match (making, n, new, takes) {
                    (true, ..) => "Adding…".to_owned(),
                    (_, 0, _, 0) => "Add Accounts".to_owned(),
                    (_, 0, _, takes) => many("Change", takes),
                    (_, n, 0, _) => many("Sign In to", n),
                    (_, n, ..) => many("Add", n),
                };
                let old = there.signs == Some(false);
                let said = match (old, n + takes, signs) {
                    (true, ..) => vec![format!("{} runs an older Moonship: update it first.", there.title), format!("Update Moonship on {} first.", there.place())],
                    (_, 0, _) => vec![],
                    (_, _, 0) => vec![format!("Kept on {}, for every window and phone.", there.place()), String::new()],
                    (_, _, 1) => vec!["Its sign-in comes next.".to_owned()],
                    (_, _, signs) => vec![format!("Their {signs} sign-ins come next, one after another."), format!("Then {signs} sign-ins.")],
                };
                (said, vec![Piece::Button(At::Cancel, "Cancel".to_owned(), Look::Plain, making), Piece::Button(At::Add, main, Look::Primary, making || old || n + takes == 0)])
            }
            Stage::Signing => {
                match card.steps.iter().all(|step| step.stand.over()) {
                    true => (vec![], vec![Piece::Button(At::Done, "Done".to_owned(), Look::Primary, false)]),
                    false if card.alone => (vec![], vec![Piece::Button(At::Later, "Cancel".to_owned(), Look::Plain, false)]),
                    false => ({
                        let added = !card.steps.iter().any(|step| matches!(step.stand, Stand::Refused(_)));
                        let left = card.steps.iter().filter(|step| !step.stand.over()).count();
                        let (are, signs) = match (card.steps.len(), left) {
                            (1, _) => ("It is", "Sign in whenever you like."),
                            (_, 1) => ("The accounts are", "Sign in to this one whenever you like."),
                            _ => ("The accounts are", "Sign in to the rest whenever you like."),
                        };
                        added.then(|| format!("{are} on {} already. {signs}", there.place())).into_iter().chain([signs.to_owned()]).collect()
                    }, vec![Piece::Button(At::Later, "Later".to_owned(), Look::Plain, false)]),
                }
            }
        };
        let mut end = line.x + line.width;
        let mut placed = Vec::new();
        for piece in buttons.into_iter().rev() {
            let Piece::Button(_, words, look, _) = &piece else { continue };
            let w = if *look == Look::Primary { wide(Style::Tab, words, scale) + px(28.) } else { wide(Style::Entry, words, scale) + px(22.) };
            placed.push((piece, Rect { x: end - w, width: w, ..line }));
            end -= w + px(8.);
        }
        let room = (end - px(6.) - line.x).max(0);
        // Whole, or in fewer words.
        if let Some(words) = said.iter().find(|words| !words.is_empty() && wide(Style::Message, words, scale) <= room) {
            laid.foot.push((Piece::Words(words.clone(), Ink::Tertiary, Style::Message, Align::Start), Rect { width: room, ..line }));
        }
        placed.reverse();
        laid.foot.extend(placed);
    }

    pub(super) fn draw_elsewhere(&self, p: &mut Paint<'_, '_>, laid: &Laid, theme: &Theme) {
        let step = self.step.get();
        let hovered = |at: &At| self.hover.as_ref().is_some_and(|spot| matches!(spot, Spot::Elsewhere(over) if over == at));
        let focused = |at: &At| self.focus.as_ref().is_some_and(|spot| matches!(spot, Spot::Elsewhere(over) if over == at));
        let one = |p: &mut Paint<'_, '_>, piece: &Piece, r: Rect| match piece {
            Piece::Words(words, ink, style, align) => p.text(r, words, *style, *align, ink_of(*ink, theme)),
            Piece::Select(value) => the::select(p, r, value, Face_::hover(hovered(&At::To)).focused(focused(&At::To)), theme),
            Piece::Check(at, on, off) => the::check(p, r, *on, Face_::hover(hovered(at) && !off).focused(focused(at)).off(*off), theme),
            Piece::There => p.sized(r, Icon::Check, 13., theme.chrome.tertiary),
            Piece::Tile(agent, dim) => draw_tile(p, r, Some(*agent), *dim, theme),
            Piece::Button(at, words, look, off) => {
                let kind = if *look == Look::Primary { the::Kind::Main } else { the::Kind::Plain };
                the::button(p, r, words, None, kind, Face_::hover(hovered(at) && !off).focused(focused(at)).off(*off), theme);
            }
            Piece::Sign(marked) => p.sized(r, marked.icon(step), 13., marked.ink(theme)),
            Piece::Over => the::row_rule(p, r.x, r.y, r.width, theme),
            Piece::Rule => p.fill(r, 0., theme.edge()),
            Piece::Ground => {
                p.fill(r, 8., tint(theme.background, 0xff));
                the::edge(p, r, 8., theme.edge());
                if focused(&At::Terminal) {
                    the::ring(p, r, 8., theme);
                }
            }
        };
        for (piece, r) in &laid.head {
            one(p, piece, *r);
        }
        p.marks.push(Mark::Clip(Some(laid.view)));
        if laid.group.height > 0 {
            the::group(p, laid.group, theme);
        }
        for (piece, r) in &laid.rows {
            one(p, piece, *r);
        }
        p.marks.push(Mark::Clip(None));
        for (piece, r) in &laid.foot {
            one(p, piece, *r);
        }
    }

    pub(super) fn draw_lacking(&self, p: &mut Paint<'_, '_>, lacking: &Lacking, theme: &Theme) {
        p.fill(lacking.rule, 0., theme.edge());
        for (words, r) in &lacking.words {
            p.text(*r, words, Style::Message, Align::Start, theme.chrome.secondary);
        }
        let (spot, off) = (Some(&lacking.spot), lacking.waits);
        the::button(p, lacking.button.1, &lacking.button.0, None, the::Kind::Plain, Face_::hover(self.hover.as_ref() == spot && !off).focused(self.focus.as_ref() == spot).off(off), theme);
    }

    /// The part of the card the Terminal is seen in: its view.
    pub fn elsewhere_view(&self, size: (usize, usize), scale: f64) -> Option<Rect> {
        Some(self.lay_out(size, scale).elsewhere?.view)
    }

    /// What the seam has of the card: each part where it lies.
    pub(super) fn describe_elsewhere(&self, laid: &Laid) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        let Some(card) = &self.elsewhere else { return out };
        let stage = match card.stage {
            Stage::Choosing => "choosing",
            Stage::Making(_) => "making",
            Stage::Signing => "signing",
        };
        let said = |pieces: &[(Piece, Rect)], within: Option<Rect>| -> String {
            let inside = |r: &Rect| within.is_none_or(|row| r.y >= row.y && r.y + r.height <= row.y + row.height);
            pieces.iter().filter(|(_, r)| inside(r)).filter_map(|(piece, _)| if let Piece::Words(words, ..) = piece { Some(words.as_str()) } else { None }).collect::<Vec<_>>().join(" | ")
        };
        let focused = |at: &At| if self.focus == Some(Spot::Elsewhere(at.clone())) { " focused" } else { "" };
        let _ = writeln!(out, "agents-elsewhere {} {stage} {} {} | {}", laid.view, card.from, card.to, said(&laid.head, None));
        for (id, r) in &laid.told {
            let hidden = if r.y + r.height <= laid.view.y || r.y >= laid.view.y + laid.view.height { " hidden" } else { "" };
            let mark = laid.rows.iter().filter(|(_, at)| at.y >= r.y && at.y < r.y + r.height).find_map(|(piece, _)| match piece {
                Piece::Sign(marked) => Some(marked.word()),
                Piece::Check(At::Tick(_), on, _) => Some(if *on { "on" } else { "off" }),
                Piece::There => Some("there"),
                _ => None,
            });
            let _ = writeln!(out, "agents-elsewhere-row {id} {r} {}{hidden} | {}", mark.unwrap_or("none"), said(&laid.rows, Some(*r)));
        }
        for (piece, r) in laid.head.iter().chain(&laid.rows).chain(&laid.foot) {
            let Some(at) = (match piece {
                Piece::Check(at, ..) | Piece::Button(at, ..) => Some(at.clone()),
                other => other.at(),
            }) else { continue };
            let of = match &at {
                At::Tick(id) | At::Take(id) => format!(" {id}"),
                At::Key(id, name) => format!(" {id} {name}"),
                At::Skip(at) | At::Again(at) | At::Keep(at) => format!(" {}", card.steps[*at].here),
                _ => String::new(),
            };
            let (state, words) = match piece {
                Piece::Check(_, on, off) => (format!("{}{}", if *on { " on" } else { " off" }, if *off { " dim" } else { "" }), String::new()),
                Piece::Button(_, words, _, off) => (if *off { " dim".to_owned() } else { String::new() }, words.clone()),
                Piece::Select(value) => (String::new(), value.clone()),
                _ => (String::new(), String::new()),
            };
            let _ = writeln!(out, "button agents-{}{of} {r}{state}{} | {words}", at.word(), focused(&at));
        }
        let foot = said(&laid.foot, None);
        if !foot.is_empty() {
            let _ = writeln!(out, "agents-elsewhere-foot | {foot}");
        }
        if let (Some((computer, terminal)), Some(cells)) = (self.elsewhere_terminal(), laid.cells) {
            let _ = writeln!(out, "agents-elsewhere-cells {computer} {terminal} {cells}");
        }
        out
    }

    pub(super) fn describe_lacking(&self, lacking: &Lacking) -> String {
        let words: Vec<&str> = lacking.words.iter().map(|(words, _)| words.as_str()).collect();
        let dim = if lacking.waits { " dim" } else { "" };
        let focused = if self.focus.as_ref() == Some(&lacking.spot) { " focused" } else { "" };
        let what = if matches!(lacking.spot, Spot::Set(_)) { "not-set-up" } else { "lacking" };
        format!("agents-{what} | {}\nbutton agents-{} {}{dim}{focused} | {}\n", words.join(" "), lacking.spot.word(), lacking.button.1, lacking.button.0)
    }
}

/// Waits until the program in Terminal `id` of a computer ends: its
/// status, none where the Terminal went first. A way there that is cut is
/// waited for, as long as the sign-in is `wanted`.
fn ended(connection: &Connection, id: u32, wanted: &AtomicBool) -> Option<i32> {
    let wants = || wanted.load(Ordering::Acquire);
    let mut stream = connection.stream(false).ok().or_else(|| connection.reconnect(wants))?;
    loop {
        let answer = wire::send(&mut stream, &Request::Wait { id }.encode()).and_then(|()| wire::receive(&mut stream, wire::MAX_FRAME));
        match answer.ok().as_deref().and_then(Reply::decode) {
            Some(Reply::Exited { status }) => return Some(status),
            Some(_) => return None,
            None => stream = connection.reconnect(wants).filter(|_| wants())?,
        }
    }
}

/// Whether nothing gets to the computer of `connection` now: one the window
/// heard before does not answer, or its way was given up.
fn is_away(connection: &Connection) -> bool {
    connection.retired() || connection.disconnected()
}

/// What the program in Terminal `id` said last, as it gave up: the line its
/// person would look at there.
fn said_last(connection: &Connection, id: u32) -> Option<String> {
    let mut stream = connection.stream(false).ok()?;
    stream.reads_within(Some(Duration::from_secs(10))).ok()?;
    wire::send(&mut stream, &Request::Read { id, history: false }.encode()).ok()?;
    match Reply::decode(&wire::receive(&mut stream, wire::MAX_FRAME).ok()?)? {
        Reply::Screen { rows } => last_line(&rows),
        _ => None,
    }
}

/// The last line of `rows` that has words, but never the one a code was
/// typed in, nor an address.
fn last_line(rows: &[String]) -> Option<String> {
    let line = rows.iter().map(|row| row.trim()).rfind(|row| !row.is_empty())?;
    (!line.contains(" > ") && !line.contains("://")).then(|| visible(line).chars().take(160).collect())
}

/// A computer as a title names it, and the beginning of a sentence: "This
/// Mac", or its name.
fn the_titled(place: &str) -> String {
    match place.strip_prefix("this ") {
        Some(rest) => format!("This {}", capital(rest)),
        None => place.to_owned(),
    }
}

/// `words` with a capital.
fn capital(words: &str) -> String {
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

#[cfg(test)]
mod tests {
    use super::super::tests::lab;
    use super::*;

    /// The sign-in of Claude Code on studio as it stands from its beginning,
    /// and what tells of it.
    fn begins(page: &mut Agents) -> mpsc::Sender<Heard> {
        let connection = page.sections[1].connection.clone();
        let (tx, told) = mpsc::channel();
        let step = &mut page.elsewhere.as_mut().unwrap().steps[0];
        step.stand = Stand::Signs(Signs { terminal: None, page: None, away: false, told, wanted: Arc::default(), connection });
        tx
    }

    fn said(page: &Agents) -> String {
        page.step_words(page.elsewhere.as_ref().unwrap(), &page.sections[0], &page.sections[1], 0).1
    }

    #[test]
    fn a_sign_in_asks_nothing_of_its_person_while_nothing_they_type_gets_there() {
        let mut page = lab();
        page.sections[1].connection.keep_account("claude", "alex@example.com");
        page.sign_in_elsewhere("studio", "claude");
        let tells = begins(&mut page);
        assert_eq!(said(&page), "Starting its sign-in on studio…");
        assert!(page.elsewhere_page("https://claude.ai/oauth/authorize?z-1".to_owned()));
        let asks = "In your browser, press Authorize as alex@example.com. Then paste the code here.";
        let away = "studio is not connected. It goes on once it is back.";
        assert_eq!(said(&page), asks);
        // Its computer answers again, and its Terminal is not heard yet.
        assert!(page.elsewhere_away(true) && !page.elsewhere_away(true));
        assert_eq!(said(&page), away);
        assert!(page.elsewhere_away(false));
        assert_eq!(said(&page), asks);
        // Its way was given up, and there is no other one yet: that is no end
        // of the sign-in, and nothing else begins.
        page.sections[1].connection.retire();
        tells.send(Heard::Over(None, None)).unwrap();
        page.tend_elsewhere(&Waker::default());
        assert_eq!(said(&page), away);
        // One that ended while its computer is there is told as one.
        page.sections[1].connection = Connection::default();
        begins(&mut page).send(Heard::Over(None, None)).unwrap();
        page.tend_elsewhere(&Waker::default());
        assert_eq!(said(&page), "The sign-in ended before it was done.");
    }

    #[test]
    fn what_comes_is_said_of_one_account_or_of_several() {
        let mut page = lab();
        let intro = |page: &mut Agents| {
            page.open_elsewhere("local", Some("studio"), None, &Waker::default());
            page.intro(page.elsewhere.as_ref().unwrap(), &page.sections[0], &page.sections[1])
        };
        assert!(intro(&mut page).starts_with("Their settings go there now. Then you sign in to each one there, once: "));
        page.sections[0].profiles.as_mut().unwrap().retain(|profile| profile.id == "claude@work");
        assert!(intro(&mut page).starts_with("Its settings go there now. Then you sign in to it there, once: "));
    }

    /// The name of a variable is wider than the card of a narrow window.
    #[test]
    fn what_goes_along_is_shown_whole_however_narrow_the_card_is() {
        let words = "Purple · --dangerously-skip-permissions · CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS";
        let room = |text: &str| wide(Style::Message, text, 2.);
        assert_eq!(in_full(words, Style::Message, room(words), 2.), [words]);
        let narrow = in_full(words, Style::Message, room("CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PER"), 2.);
        assert_eq!(narrow, ["Purple · --dangerously-skip-permissions ·", "CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_", "PERMISSIONS"]);
        for least in [room("CLAUDE_CODE_EVEN_"), room("--dangerously-skip-permissions")] {
            let lines = in_full(words, Style::Message, least, 2.);
            assert!(lines.iter().all(|line| room(line) <= least), "{lines:?}");
            assert_eq!(lines.concat().replace(' ', ""), words.replace(' ', ""));
        }
        // With no joint it is broken where the line is full, and what is
        // longer than the card takes is cut in its last line alone.
        let (long, line) = ("x".repeat(100), "x".repeat(40));
        assert_eq!(in_full(&long, Style::Message, room(&line), 2.), [line.clone(), line, "x".repeat(20)]);
        let many = in_full(&"word ".repeat(100), Style::Message, room("word word"), 2.);
        assert!(many.len() == LINES && many[..LINES - 1].iter().all(|line| line == "word word") && many[LINES - 1].starts_with("word word word"), "{many:?}");
    }

    /// The other computer calls itself "this computer"; what an agent's
    /// program said stands as it did.
    #[test]
    fn why_another_computer_did_not_sign_in_has_its_name_here() {
        let mut page = lab();
        page.sign_in_elsewhere("studio", "claude");
        let told = |page: &mut Agents, heard: Heard| {
            begins(page).send(heard).unwrap();
            page.tend_elsewhere(&Waker::default());
            said(page)
        };
        assert_eq!(told(&mut page, Heard::Refused("Claude Code is not installed on this computer.".to_owned())), "Claude Code is not installed on studio.");
        for silent in ["", "This computer did not answer."] {
            assert_eq!(told(&mut page, Heard::Refused(silent.to_owned())), "studio did not answer.");
        }
        assert_eq!(told(&mut page, Heard::Over(Some(1), Some("This computer has no browser".to_owned()))), "Claude Code said: This computer has no browser.");
        page.elsewhere.as_mut().unwrap().steps[0].stand = Stand::Refused("Cannot reach this computer.".to_owned());
        assert_eq!(said(&page), "Its settings were not all changed. Cannot reach studio.");
    }

    #[test]
    fn the_page_of_a_sign_in_opens_by_itself_once_also_where_it_is_seen_by_another_way() {
        let (one, other) = ("https://claude.ai/oauth/authorize?z-1", "https://claude.ai/oauth/authorize?z-2");
        let mut page = lab();
        page.sign_in_elsewhere("studio", "claude");
        let mut opens = |address: &str| {
            begins(&mut page);
            page.elsewhere_page(address.to_owned())
        };
        assert_eq!((opens(one), opens(one)), (true, false));
        // One that began anew there leads to another.
        assert_eq!((opens(other), opens(other)), (true, false));
    }

    #[test]
    fn a_page_is_known_once_all_of_its_address_is_there() {
        let mut screen = vt::Screen::new(30, 9);
        screen.feed(b"If the browser didn't open:\r\nhttps://claude.ai/oauth/auth");
        assert_eq!(page_on(&screen), None);
        screen.feed(b"orize?z-1&login_hint=alex%40example.com");
        assert_eq!(page_on(&screen), None);
        screen.feed(b"\r\nPaste code here if prompted > ");
        assert_eq!(page_on(&screen).as_deref(), Some("https://claude.ai/oauth/authorize?z-1&login_hint=alex%40example.com"));
        // A link the program marked is whole at its first letter.
        let mut screen = vt::Screen::new(30, 9);
        screen.feed(b"Visit \x1b]8;;https://claude.ai/oauth/authorize?z-2\x1b\\h");
        assert_eq!(page_on(&screen).as_deref(), Some("https://claude.ai/oauth/authorize?z-2"));
    }

    #[test]
    fn a_page_opens_by_itself_only_where_it_is_one_of_the_makers() {
        for page in ["https://claude.ai/oauth/authorize?z-1&login_hint=alex%40example.com", "https://auth.openai.com/codex/device", "https://platform.claude.com"] {
            assert!(is_the_makers(page), "{page}");
        }
        for page in ["http://claude.ai/oauth", "https://claude.ai.example.com/", "https://claude.ai@example.com/", "https://example.com/claude.ai", "https://claude.ai:8443/x", "https://claude.ai\\@example.com", "https://", "file:///claude.ai"] {
            assert!(!is_the_makers(page), "{page}");
        }
    }

    #[test]
    fn what_a_program_said_last_is_never_the_line_a_code_was_typed_in() {
        let said = |rows: &[&str]| last_line(&rows.iter().map(|row| (*row).to_owned()).collect::<Vec<_>>());
        assert_eq!(said(&["Paste code here if prompted > code#state", "Login failed: Request failed with status code 400  ", "", ""]).as_deref(), Some("Login failed: Request failed with status code 400"));
        assert_eq!(said(&["If the browser didn't open, visit:", "Paste code here if prompted > code#state", ""]), None);
        assert_eq!(said(&["https://claude.ai/oauth/authorize?z-1"]), None);
        assert_eq!(said(&["", " "]), None);
    }
}

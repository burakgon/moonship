//! The one list: a heading for each computer, its projects under it, and
//! under a project the agents in its own folder and then the workspaces made
//! for a task, each agent with the Helpers it has at work. What a press does
//! carries names: two computers may use the same numbers.
use super::*;
use super::foot_row::Button;
use crate::app::foot::Piece;
use crate::app::projects::{self, Workspace};
use crate::rows::{Mark as Placed, Put, Row};
use std::fmt::Write as _;

mod bands;
mod dragging;
mod moving;
mod temp;
mod windowed;

pub use bands::Banded;
pub use dragging::Landing;
pub use moving::Thing;

/// What goes on in a workspace or a Terminal, by how much it asks of the
/// user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum State {
    /// Its agent was put to sleep: nothing of it runs until it is woken.
    /// The least of all: whoever is awake beside it is told of first.
    Asleep,
    #[default]
    Quiet,
    /// Its agent is being woken.
    Waking,
    /// Its conversation waits for its plan: it goes on by itself at the
    /// reset, or could once the person sets it to (0.29).
    Plan,
    /// An answer the user has not looked at yet.
    Done,
    Working,
    /// Its conversation waits for its plan, and nothing goes on without
    /// the person: the reset passed, or it will not go on (0.29).
    PlanNeedsYou,
    Waiting,
    Failed,
}

impl State {
    /// What it is looked for by, in the languages of those who do.
    pub fn words(self) -> &'static str {
        match self {
            State::Asleep | State::Waking => "asleep sleeping uykuda uyuyor",
            State::Quiet => "idle boşta",
            State::Plan => "plan limit reset paused later kota limit sıfırlanma",
            State::PlanNeedsYou => "plan limit reset needs you kota limit sıfırlandı",
            State::Done => "done finished completed bitti tamamlandı",
            State::Working => "working running çalışıyor",
            State::Waiting => "waiting blocked attention question approval bekliyor soru onay",
            State::Failed => "failed error hata başarısız",
        }
    }

    /// Whether it wants the person: its sign leads to it.
    fn wants(self) -> bool {
        matches!(self, State::Done | State::PlanNeedsYou | State::Waiting | State::Failed)
    }

    fn word(self) -> &'static str {
        match self {
            State::Asleep => "asleep",
            State::Quiet => "quiet",
            State::Waking => "waking",
            State::Plan => "plan",
            State::PlanNeedsYou => "plan-needs-you",
            State::Done => "done",
            State::Working => "working",
            State::Waiting => "waiting",
            State::Failed => "failed",
        }
    }

    /// Its icon and ink: none for one that asks nothing. A state that was
    /// only guessed is drawn as quietly as the text beside it.
    pub fn icon(self, inferred: bool, step: u8, theme: &Theme) -> Option<(Icon, Rgb)> {
        let status = &theme.chrome.status;
        let (icon, ink) = match self {
            State::Quiet => return None,
            // Asleep it asks nothing and does nothing: one sign, without a
            // colour, and none either while it is on its way back.
            State::Asleep => (Icon::Moon, theme.chrome.secondary),
            State::Waking => (Icon::Spinner(step), theme.chrome.secondary),
            State::Working => (Icon::Spinner(step), theme.accent()),
            State::Waiting => (Icon::Question, status[2]),
            State::Done => (Icon::Complete, status[3]),
            State::Failed => (Icon::Problem, status[4]),
            // A plan's stop is no failure: a clock, in the warning colour.
            State::Plan | State::PlanNeedsYou => (Icon::Clock, status[2]),
        };
        Some((icon, if inferred { theme.chrome.secondary } else { ink }))
    }
}

/// An agent in a tab of a workspace or in a Pane of one, or another program
/// there while it wants the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agent {
    pub terminal: u32,
    icon: Icon,
    name: String,
    /// How much of the name it shares with another one's beside it.
    shared: usize,
    line: String,
    /// For how long it has been as it is; empty where that is not known.
    age: String,
    pub(super) state: State,
    inferred: bool,
    /// Where the person put it, if they did: an agent in a project's own
    /// folder is a row of its own.
    pub(super) put: Option<Placed>,
    /// When the person last looked at it, by this computer's clock.
    pub(super) touched: Option<u64>,
    /// Whether the person muted it, as an agent of a project's own folder.
    pub(super) muted: bool,
    /// The tab it is in, by the first Terminal there: those of a Split share
    /// one. None for one that another agent opened, which stands where that
    /// one's tab does. And whether that tab is pinned.
    pub(super) tab: Option<u32>,
    pub(super) pinned: bool,
}

impl Agent {
    pub(super) fn name(&self) -> &str {
        &self.name
    }

    /// Whether there is something for the second line of its row.
    fn says(&self) -> bool {
        !self.line.is_empty() || !self.age.is_empty()
    }

    /// Whether it is a row a person moves: with a tab to move, and not put
    /// away.
    pub(super) fn moves(&self) -> bool {
        self.tab.is_some() && self.put.is_none()
    }

    /// Whether it goes along with another one of its folder: the two share a
    /// tab, and neither is put away without the other.
    pub(super) fn goes_with(&self, other: &Agent) -> bool {
        self.terminal == other.terminal || self.tab.is_some() && self.tab == other.tab && self.put.is_some() == other.put.is_some()
    }
}

/// How tall a row under a project is: with a second line or without.
fn tall(says: bool) -> f64 {
    if says { 42. } else { 30. }
}

/// A Helper at work, under the agent that opened it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Helper {
    pub terminal: u32,
    icon: Icon,
    /// The agent whose row it stands under, if that has one.
    pub(super) under: Option<u32>,
    name: String,
    line: String,
    pub(super) state: State,
    inferred: bool,
}

/// A workspace as the list shows it, on whichever computer it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub workspace: String,
    /// The folder of its project, and what that is called.
    pub(super) root: String,
    pub(super) project: String,
    /// The Terminal to show for it: none while it is closed.
    pub terminal: Option<u32>,
    letters: String,
    hue: usize,
    pub name: String,
    /// How much of the name it shares with another project's.
    pub(super) shared: usize,
    /// Its branch, or the project it belongs to.
    aside: String,
    folder: String,
    /// That folder is one of its own, not the project's.
    apart: bool,
    /// What the one agent says that asks most of the user, for how long, and
    /// how it goes: as if there were no other.
    line: String,
    age: String,
    pub state: State,
    inferred: bool,
    /// The Terminal the user was in last.
    last: Option<u32>,
    /// It is the project's own folder, which the project's heading stands
    /// for, and not made for one task.
    pub(super) own: bool,
    /// Its project is archived out of the list (0.31).
    pub(super) archived: bool,
    /// The group its project stands under, by its place among those of its
    /// computer: none for a project in no group, and for one on top of the
    /// list for a pin.
    pub(super) grouped: Option<usize>,
    /// Why its project stands on top of the list, if it does; and whether a
    /// Terminal of its own is pinned, which lifts it among its project's.
    top: Option<moving::Top>,
    pinned: bool,
    /// In the order of their tabs.
    pub(super) agents: Vec<Agent>,
    pub helpers: Vec<Helper>,
    /// How many of its agents wait for the user.
    pub waiting: usize,
    /// It was asked for here and is not made yet.
    pub start: Option<u64>,
    /// Where the person put it, if they did: a workspace made for a task.
    pub put: Option<Placed>,
    /// Its alerts are muted.
    pub muted: bool,
    /// When the person last looked at it, by this computer's clock.
    pub(super) touched: Option<u64>,
    /// The other window it is in, as its row says it: none where it is in
    /// the one whose list this is. And whether its project has another.
    elsewhere: Option<&'static str>,
    project_windowed: bool,
    /// A temp project: a row of its own after its computer's projects,
    /// never under one. Its `root` is a key of its own, not the folder of
    /// the project it may be in, and `tabs` how many tabs it holds.
    pub(super) temp: bool,
    tabs: usize,
}

impl Entry {
    /// The project's name, as its heading has it.
    pub(super) fn heading(&self) -> &str {
        if self.own { &self.name } else { &self.project }
    }

    pub fn aside(&self) -> &str {
        &self.aside
    }

    /// The Terminals of its agents, in the order of their tabs.
    pub fn agents(&self) -> impl Iterator<Item = u32> + '_ {
        self.agents.iter().map(|agent| agent.terminal)
    }

    pub fn line(&self) -> &str {
        &self.line
    }

    pub fn guessed(&self) -> bool {
        self.inferred
    }

    /// Whether its agents have rows of their own. A workspace made for a
    /// task is called by what its one agent is at: that needs no second row.
    fn spreads(&self) -> bool {
        self.agents.len() > usize::from(!self.own)
    }

    /// The tab a press on its row shows: the one that wants its person, else
    /// the one they were in last. Agents with rows of their own want them
    /// there.
    fn opens(&self) -> Option<u32> {
        if self.spreads() { self.last } else { self.terminal }
    }

    /// Whether a Terminal of it has a row to itself.
    fn has_row(&self, id: u32) -> bool {
        self.helpers.iter().any(|helper| helper.terminal == id) || self.spreads() && self.agents.iter().any(|agent| agent.terminal == id)
    }

    /// The agent whose row is the workspace's own.
    fn one(&self) -> Option<&Agent> {
        self.agents.first().filter(|_| !self.spreads())
    }

    /// Whether the row of a task has a second line: for what its one agent
    /// says, and for news of any other program.
    fn says(&self) -> bool {
        self.one().is_some_and(Agent::says) || self.agents.is_empty() && self.state != State::Quiet
    }
}

/// A project's heading, as its menu is made from it: its computer, its
/// folder, its name as the heading says it, and the workspace of the
/// project's own folder, which is not always in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    pub computer: String,
    pub root: String,
    pub name: String,
    pub own: Option<String>,
}

/// What a project whose rows are folded away tells in its heading.
struct Sum {
    agents: usize,
    state: State,
    inferred: bool,
    /// The one it tells of, where that one wants the user: its workspace,
    /// by its place, and its Terminal, or none for a start that failed.
    wants: Option<(usize, Option<u32>)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub status: String,
    pub detail: String,
    pub rows: Vec<Entry>,
    /// It has no project to start a branch in yet.
    pub bare: bool,
    /// It opens temp projects: its "+" does with the modifier held.
    pub temps: bool,
    /// The groups a person put its projects in, and whether it keeps them,
    /// and the order they give its list.
    pub bands: Vec<projects::ProjectGroup>,
    pub arranges: bool,
}

impl Group {
    pub fn local() -> Self {
        Self { name: "local".into(), status: "local".into(), detail: "This computer".into(), rows: vec![], bare: false, temps: false, bands: vec![], arranges: false }
    }

    pub fn title(&self) -> &str {
        match self.name.as_str() {
            "local" if cfg!(target_os = "macos") => "This Mac",
            "local" => "This computer",
            name => name,
        }
    }

    /// Its title as a sentence has it: "this Mac", or its name.
    pub(super) fn place(&self) -> &str {
        match self.name.as_str() {
            "local" if cfg!(target_os = "macos") => "this Mac",
            "local" => "this computer",
            name => name,
        }
    }

    pub(super) fn connected(&self) -> bool {
        matches!(self.status.as_str(), "local" | "online")
    }

    /// The workspaces of the project whose first one this is.
    pub(super) fn block(&self, first: usize) -> &[Entry] {
        let rest = self.rows.get(first..).unwrap_or_default();
        let same = rest.iter().take_while(|entry| entry.root == rest[0].root).count();
        &rest[..same]
    }

    /// Whether there is anything under the heading of the project whose
    /// first workspace this is.
    fn folds(&self, first: usize) -> bool {
        let block = self.block(first);
        block.len() > 1 || block.iter().any(|entry| !entry.own || entry.spreads() || !entry.helpers.is_empty())
    }

    /// All that goes on in a project, told as one.
    fn sum(&self, first: usize) -> Sum {
        self.sum_of(first..first + self.block(first).len())
    }

    /// The same of any rows, by their places. Asleep only where every agent
    /// there is. What was archived has no row and is not among them: once
    /// its agent asks something, it is back.
    fn sum_of(&self, rows: impl Iterator<Item = usize>) -> Sum {
        let mut sum = Sum { agents: 0, state: State::Asleep, inferred: false, wants: None };
        let mut told = false;
        let listed = |put: Option<Placed>| put.is_none_or(|mark| mark.put != Put::Archived);
        for (at, entry) in rows.filter_map(|at| Some((at, self.rows.get(at)?))).filter(|(_, entry)| listed(entry.put)) {
            let agents = entry.agents.iter().filter(|agent| listed(agent.put));
            sum.agents += agents.clone().count();
            let agents = agents.map(|agent| (agent.terminal, agent.state, agent.inferred));
            let left = |under: Option<u32>| entry.agents.iter().any(|agent| Some(agent.terminal) == under && !listed(agent.put));
            let helpers = entry.helpers.iter().filter(|helper| !left(helper.under)).map(|helper| (helper.terminal, helper.state, helper.inferred));
            for (terminal, state, inferred) in agents.chain(helpers) {
                told = true;
                if state > sum.state {
                    (sum.state, sum.inferred) = (state, inferred);
                    sum.wants = state.wants().then_some((at, Some(terminal)));
                }
            }
            // A shell at rest beside them says nothing.
            if entry.agents.is_empty() && entry.state > sum.state.max(State::Quiet) {
                told = true;
                (sum.state, sum.inferred) = (entry.state, entry.inferred);
                sum.wants = (entry.start.is_some() && entry.state == State::Failed).then_some((at, None));
            }
        }
        if !told {
            sum.state = State::Quiet;
        }
        sum
    }

    /// Whom the sign of what is folded leads to, by the name its row has
    /// where that is open, and what they say.
    fn leads_to(&self, sum: &Sum) -> Option<String> {
        let (row, terminal) = sum.wants?;
        let entry = self.rows.get(row)?;
        let agents = entry.agents.iter().map(|agent| (agent.terminal, if entry.spreads() { &agent.name } else { &entry.name }, &agent.line));
        let helpers = entry.helpers.iter().map(|helper| (helper.terminal, &helper.name, &helper.line));
        let (name, line) = agents.chain(helpers).find(|(id, ..)| Some(*id) == terminal).map_or((&entry.name, &entry.line), |(_, name, line)| (name, line));
        Some(if line.is_empty() { format!("Go to {name}") } else { format!("Go to {name} · {line}") })
    }

    /// What stands beside the name of a computer that is not connected. The
    /// full reason belongs in the tip and in Computers.
    fn state(&self) -> &str {
        match self.status.as_str() {
            "local" | "online" => "",
            "offline" => "Connect",
            "retrying" => "Retrying…",
            _ => self.detail.split(" · ").next().unwrap_or_default(),
        }
    }
}

/// What a press in the list, or on what stays in place around it, does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Hide,
    New,
    Search,
    Computer(String),
    /// New work on one computer.
    Start(String),
    /// A workspace where it was left: in a tab of it, or where none is open
    /// on the page for new work, at its folder.
    Open { computer: String, workspace: String, terminal: Option<u32> },
    /// The page for new work at the folder of a workspace.
    Work { computer: String, workspace: String },
    /// Puts away what is under a project's heading, or shows it again; or
    /// under a group's, by its id.
    Fold { computer: String, project: String },
    /// The page of a project, where new work is written.
    Add { computer: String, project: String },
    /// The settings of the project of a workspace, by its id (0.30).
    ProjectSettings(String),
    /// Add Project, on one computer (0.30).
    AddProject(String),
    /// A scheduled task's row: its last run's conversation (0.31).
    Task(usize),
    /// The bar's "can work": whether to go on with the account that can
    /// work, as Continue with Another Agent asks (0.31).
    CanWork,
    Agent { computer: String, terminal: u32 },
    Helper { computer: String, terminal: u32 },
    /// One that is being made, or could not be.
    Starting(u64),
    Folder(String),
    /// What the plans have left, over the chip of one, or over `+N`.
    Usage(Option<usize>),
    Notice,
    /// The line about Moonship on the other computers, and its ×.
    Others,
    OthersAway,
    Computers,
    Settings,
    /// The Agents card, from a plan in the bar at the window's bottom.
    Agents,
    /// The development servers, and the menu of what keeps the computer
    /// awake, from the bar's end.
    Servers,
    Awake,
    /// Marks a row Done, or brings it back.
    Done { computer: String, row: Row },
    /// Snoozes a row, or brings it back.
    Snooze { computer: String, row: Row },
    /// Shows a project's rows put away, or folds them.
    Shelf { computer: String, project: String },
    /// Shows a computer's archived projects, or leaves them out (0.31).
    Archived { computer: String },
    /// What the list shows, from the control at its head.
    Filter,
    /// The notifications, from the bell.
    Bell,
    /// The pages of the named rows under the list (0.30).
    PullRequests,
    Tasks,
    /// Puts rows where the person chose, from a menu or a key: each row
    /// with its computer.
    Put { rows: Vec<(String, Row)>, how: How },
    /// Marks a notification of a computer read or unread.
    Read { computer: String, number: u64, read: bool },
    /// Marks all of every connected computer read.
    ReadAll,
    /// Shows what the person chose of the list.
    See(super::tidy::Seeing),
    /// Lets go of the rows chosen.
    LetGo,
    /// A press on the bar of the rows chosen where it has no button: it
    /// does nothing but keep the press off the rows under the bar.
    BlocksPresses,
    /// The menu of the "…" of that bar: what else is done to the rows
    /// chosen, all together.
    ChosenMenu,
    /// A temp project on a computer, from the "+" of its heading with the
    /// modifier held: in the folder in front, or in the home of another.
    Temp(String),
    /// The menu of a temp project of the computer in front, from the "⋯"
    /// at its row's end, and Close Temp Project from the "×": by its id.
    TempMenu(String),
    CloseTemp(String),
}

/// Where rows are put, or what is done to them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    Done,
    /// Back where it would stand, from Done, snoozed or archived.
    Back,
    /// Snoozed for so many seconds from now.
    Snooze(u64),
    /// The times to snooze until, as a menu.
    SnoozeMenu,
    /// The card that asks until when.
    SnoozeUntil,
    /// A time of one's own, typed.
    Archive,
    Mute(bool),
}

/// What a button over a row does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quick {
    Done,
    Snooze,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Computer(usize),
    Start(usize),
    /// The heading of a project, by its first workspace.
    Project(usize, usize),
    /// The tile there, which folds what is under it, and the "+" at its end.
    Fold(usize, usize),
    Add(usize, usize),
    /// The gear there, to the project's settings (0.30).
    Gear(usize, usize),
    /// The sign at the end of a folded project, where it tells of one that
    /// wants the user: a press on it goes there.
    Sign(usize, usize),
    /// The heading of a group of projects, by its place among those of its
    /// computer, and the same sign there.
    Band(usize, usize),
    BandSign(usize, usize),
    /// A workspace made for a task.
    Entry(usize, usize),
    Agent(usize, usize, usize),
    Helper(usize, usize, usize),
    Folder(usize),
    /// A scheduled task's one row, by its place among the tasks told
    /// (0.31).
    Task(usize, usize),
    /// The line at a project's foot that holds its rows put away.
    Shelf(usize, usize),
    /// The line at a computer's foot, "1 archived · Show", with how many of
    /// its projects are archived (0.31).
    Archived(usize, usize),
    /// A button over the row of a task, or of an agent of it.
    Quick(usize, usize, Option<usize>, Quick),
    /// A temp project's row, and at its end under the pointer its menu and
    /// what closes it.
    Temp(usize, usize),
    TempMore(usize, usize),
    TempClose(usize, usize),
    /// Under a computer's heading, where what the list shows leaves none of
    /// its projects: that nothing matches, and the way back to all of it.
    Nothing(usize),
    ShowAll(usize),
}

/// Where a row's icon has its middle and where its words begin, in points
/// from the row's left: under those of "New Work" and "Search".
const MIDDLE: f64 = 18.;
const WORDS: f64 = 36.;
/// How much further in a row stands that belongs to the one above it: its
/// icon comes under the other's words.
const STEP: f64 = 18.;
/// How far before a folded project's sign its "+" stands.
const SIGNED: f64 = 28.;

/// What a project's line shows beside its name: the arrow in place of its
/// tile and the "+" at its end while the pointer is over it, and folded
/// what goes on under it.
struct Beside {
    arrow: Option<Icon>,
    sum: Option<Sum>,
    adds: bool,
}

/// What a row under a project says.
struct Said<'a> {
    icon: Icon,
    name: &'a str,
    shared: usize,
    /// It is at work in a copy of its own, not in the project's folder.
    apart: bool,
    line: &'a str,
    age: &'a str,
    state: State,
    inferred: bool,
    /// Its agent is a job its shell holds stopped (0.29).
    stopped: bool,
    /// The colour of the profile it runs in, as a mark before its name.
    hue: Option<usize>,
    /// Where the person put it: drawn back, with its mark at its end.
    put: Option<Put>,
    /// Its alerts are muted: a sign after its name.
    muted: bool,
    /// The pointer is over it: its buttons stand at its end.
    quick: bool,
    /// What Git waits on in its folder, as "2 conflicts", and in which color
    /// of a status, or nothing.
    held: Option<(&'a str, usize)>,
    /// The other window it is in, where the row says so.
    elsewhere: Option<&'static str>,
}

impl Kind {
    /// The project it is the heading of, or a part of that heading.
    fn heading(self) -> Option<(usize, usize)> {
        match self {
            Kind::Project(group, row) | Kind::Fold(group, row) | Kind::Add(group, row) | Kind::Gear(group, row) | Kind::Sign(group, row) => Some((group, row)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Place {
    pub(super) rect: Rect,
    pub(super) kind: Kind,
}

pub struct List {
    pub(super) groups: Vec<Group>,
    /// The computer this window looks at: its rows are its own Bar's.
    pub(super) active: String,
    folded: HashSet<String>,
    /// The projects folded, each by its computer's name and its folder.
    away: HashSet<(String, String)>,
    pub(super) places: Vec<Place>,
    /// The lines that end a group, before a project in none.
    rules: Vec<Rect>,
    scroll: f64,
    most: f64,
    /// Bring the row in front into view once.
    pub(super) reveal: bool,
    /// What's New was not read since the last update.
    pub unread: bool,
    /// The projects whose rows put away are shown, each by its computer's
    /// name and its folder.
    pub(super) shelves: HashSet<(String, String)>,
    /// The computers whose archived projects are shown (0.31).
    pub(super) archived: HashSet<String>,
    /// What the list shows, as the person chose it last.
    pub(super) seeing: super::tidy::Seeing,
    /// The rows chosen with ⌘ or Shift, each by its computer, and the one a
    /// Shift-click goes from.
    pub(super) picked: Vec<(String, Row)>,
    pub(super) anchor: Option<(String, Row)>,
    /// What is kept of temp projects: whether the "+" shows their sign, and
    /// when each was first seen.
    temps: temp::Temps,
    /// The heading whose fold was changed last: by its computer, and by what
    /// it is folded by.
    turned: Option<(String, String)>,
    /// What a press on a heading or a row holds, dragged or not yet.
    grip: Option<dragging::Grip>,
}

impl Default for List {
    fn default() -> Self {
        Self {
            groups: vec![Group::local()],
            active: "local".into(),
            folded: HashSet::new(),
            away: HashSet::new(),
            places: Vec::new(),
            rules: Vec::new(),
            scroll: 0.,
            most: 0.,
            reveal: true,
            unread: crate::app::releases::unread(),
            shelves: HashSet::new(),
            archived: HashSet::new(),
            seeing: super::tidy::Seeing::load(),
            picked: Vec::new(),
            anchor: None,
            temps: Default::default(),
            turned: None,
            grip: None,
        }
    }
}

impl List {
    /// The one list goes on as another computer comes in front, whose `self`
    /// was. When each temp project was first seen stays with its computer.
    pub(super) fn go_on_from(&mut self, old: &mut List) {
        let temps = std::mem::take(&mut self.temps);
        *self = std::mem::take(old);
        old.temps = std::mem::replace(&mut self.temps, temps);
        self.reveal = true;
    }

    /// Whether the list goes on past its box's top, and past its bottom.
    pub(super) fn goes_on(&self) -> (bool, bool) {
        (self.scroll > 0.5, self.scroll + 0.5 < self.most)
    }
}

impl List {
    pub(super) fn entry(&self, kind: Kind) -> Option<(&Group, &Entry)> {
        let (Kind::Project(group, row)
        | Kind::Fold(group, row)
        | Kind::Add(group, row)
        | Kind::Gear(group, row)
        | Kind::Sign(group, row)
        | Kind::Entry(group, row)
        | Kind::Agent(group, row, _)
        | Kind::Helper(group, row, _)
        | Kind::Shelf(group, row)
        | Kind::Temp(group, row)
        | Kind::TempMore(group, row)
        | Kind::TempClose(group, row)
        | Kind::Quick(group, row, ..)) = kind
        else {
            return None;
        };
        let group = self.groups.get(group)?;
        Some((group, group.rows.get(row)?))
    }

    /// Whether what is under a project's heading is put away.
    pub(super) fn away(&self, computer: &str, project: &str) -> bool {
        !self.away.is_empty() && self.away.contains(&(computer.to_owned(), project.to_owned()))
    }

    fn action(&self, kind: Kind) -> Option<Action> {
        let name = |group: usize| Some(self.groups.get(group)?.name.clone());
        Some(match kind {
            Kind::Computer(group) => Action::Computer(name(group)?),
            // "+" adds a project to its computer by any of its three ways.
            Kind::Start(group) => Action::AddProject(name(group)?),
            Kind::Folder(group) => Action::Folder(name(group)?),
            Kind::Task(_, task) => Action::Task(task),
            Kind::Fold(..) => {
                let (group, first) = self.entry(kind)?;
                Action::Fold { computer: group.name.clone(), project: first.root.clone() }
            }
            // A project's name opens its page, whatever is under it and
            // whatever of it is open: what is there has a row of its own, or
            // a number of the keys. Its "+" does the same.
            Kind::Project(..) | Kind::Add(..) => {
                let (group, first) = self.entry(kind)?;
                Action::Add { computer: group.name.clone(), project: first.root.clone() }
            }
            Kind::Sign(_, at) => {
                let (group, _) = self.entry(kind)?;
                match group.sum(at).wants? {
                    (_, Some(terminal)) => Action::Agent { computer: group.name.clone(), terminal },
                    (row, None) => Action::Starting(group.rows.get(row)?.start?),
                }
            }
            Kind::Gear(..) => Action::ProjectSettings(self.entry(kind)?.1.workspace.clone()),
            Kind::Band(group, band) => Action::Fold { computer: name(group)?, project: self.groups.get(group)?.bands.get(band)?.id.clone() },
            Kind::BandSign(at, band) => {
                let group = self.groups.get(at)?;
                match group.band_sum(band, self.archived.contains(&group.name)).wants? {
                    (_, Some(terminal)) => Action::Agent { computer: group.name.clone(), terminal },
                    (row, None) => Action::Starting(group.rows.get(row)?.start?),
                }
            }
            Kind::Entry(..) => {
                let (group, row) = self.entry(kind)?;
                if let Some(id) = row.start {
                    return Some(Action::Starting(id));
                }
                Action::Open { computer: group.name.clone(), workspace: row.workspace.clone(), terminal: row.opens() }
            }
            Kind::Agent(_, _, at) => {
                let (group, row) = self.entry(kind)?;
                Action::Agent { computer: group.name.clone(), terminal: row.agents.get(at)?.terminal }
            }
            Kind::Helper(_, _, at) => {
                let (group, row) = self.entry(kind)?;
                Action::Helper { computer: group.name.clone(), terminal: row.helpers.get(at)?.terminal }
            }
            Kind::Shelf(..) => {
                let (group, first) = self.entry(kind)?;
                Action::Shelf { computer: group.name.clone(), project: first.root.clone() }
            }
            Kind::Archived(group, _) => Action::Archived { computer: self.groups.get(group)?.name.clone() },
            Kind::Quick(group, row, at, quick) => {
                let row_kind = at.map_or(Kind::Entry(group, row), |at| Kind::Agent(group, row, at));
                let (computer, row) = self.row_of(row_kind)?;
                match quick {
                    Quick::Done => Action::Done { computer, row },
                    Quick::Snooze => Action::Snooze { computer, row },
                }
            }
            // As a project's name: its page, at the only folder it has.
            Kind::Temp(..) => {
                let (group, row) = self.entry(kind)?;
                Action::Work { computer: group.name.clone(), workspace: row.workspace.clone() }
            }
            Kind::TempMore(..) => Action::TempMenu(self.entry(kind)?.1.workspace.clone()),
            Kind::TempClose(..) => Action::CloseTemp(self.entry(kind)?.1.workspace.clone()),
            Kind::Nothing(_) => return None,
            // What the filter's "All" does: its two switches stay.
            Kind::ShowAll(_) => Action::See(tidy::Seeing { filter: tidy::Filter::All, ..self.seeing }),
        })
    }

    /// The row a place is, as the person puts it away: a task's workspace,
    /// also from the row of an agent of it, or an agent in a project's own
    /// folder.
    pub(super) fn row_of(&self, kind: Kind) -> Option<(String, Row)> {
        let (group, entry) = self.entry(kind)?;
        if entry.start.is_some() {
            return None;
        }
        let row = match kind {
            Kind::Entry(..) if !entry.own => Row::Workspace(entry.workspace.clone()),
            Kind::Agent(_, _, at) if entry.own => Row::Terminal(entry.agents.get(at)?.terminal),
            Kind::Agent(..) => Row::Workspace(entry.workspace.clone()),
            _ => return None,
        };
        Some((group.name.clone(), row))
    }
}

/// The first letters of a project's name: of its first two words, or the
/// first two of its only one.
fn letters(name: &str) -> String {
    let name = name.rsplit('/').next().unwrap_or(name);
    let mut words = name.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty());
    let (Some(first), second) = (words.next(), words.next()) else { return "·".into() };
    let mut own = vt::graphemes(first);
    let one = own.next().unwrap_or_default();
    let upper = |s: &str| s.to_uppercase();
    match second.and_then(|word| vt::graphemes(word).next()) {
        Some(two) => upper(one) + &upper(two),
        // A wide character fills the tile alone.
        None if vt::cluster_width(one) > 1 => one.to_owned(),
        None => upper(one) + own.next().unwrap_or_default(),
    }
}

/// A color for each project that stays with its name, the next free one
/// where two would look the same: in the order they were added, so that one
/// that is moved keeps its own, and so do the others.
fn hues(projects: &projects::Projects) -> HashMap<&str, usize> {
    let mut taken = [0usize; HUES];
    let mut found = HashMap::new();
    for ws in projects.firsts() {
        let name = ws.project.bytes().fold(2166136261u32, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(16777619));
        let first = (name >> 8) as usize % HUES;
        let hue = (0..HUES).map(|step| (first + step) % HUES).min_by_key(|&hue| taken[hue]).unwrap_or(first);
        taken[hue] += 1;
        found.insert(ws.root.as_str(), hue);
    }
    found
}

/// The rows a workspace has under its project's heading: where each begins,
/// its height and what it is.
fn rows_of(entry: &Entry, group: usize, row: usize) -> Vec<(f64, f64, Kind)> {
    // The agents of a task that has several stand under its name.
    // So do those of a temp project, under its name.
    let step = if entry.temp || !entry.own && entry.spreads() { STEP } else { 0. };
    let helpers = |under: &dyn Fn(&Helper) -> bool| {
        let all = entry.helpers.iter().enumerate().filter(|(_, helper)| under(helper));
        all.map(|(helper, _)| (10. + step + STEP, 26., Kind::Helper(group, row, helper))).collect::<Vec<_>>()
    };
    let mut rows = Vec::new();
    if !entry.own {
        rows.push((10., tall(entry.says()), Kind::Entry(group, row)));
    }
    if !entry.spreads() {
        rows.extend(helpers(&|_| true));
        return rows;
    }
    for (at, agent) in entry.agents.iter().enumerate() {
        rows.push((10. + step, tall(agent.says()), Kind::Agent(group, row, at)));
        rows.extend(helpers(&|helper| helper.under == Some(agent.terminal)));
    }
    rows.extend(helpers(&|helper| helper.under.is_none()));
    rows
}

/// The tile a project goes by, or a temp project: its letters in its
/// colours, in grey where nothing of it is open, or an icon in their place.
pub(super) fn tile_marks(entry: &Entry, tile: Rect, icon: Option<Icon>, closed: bool, theme: &Theme, p: &mut Paint<'_, '_>) {
    let c = &theme.chrome;
    if entry.temp {
        p.sized(tile, Icon::Dashed, 22., c.tertiary);
        return p.sized(tile, Icon::Prompt, 12., c.secondary);
    }
    let (ink, under) = if closed { (c.secondary, c.hover) } else { theme.hue(entry.hue) };
    p.fill(tile, 6., under);
    match icon {
        Some(icon) => p.sized(tile, icon, 15., ink),
        None => p.text(tile, &entry.letters, Style::Chip, Align::Center, ink),
    }
}

/// Whether a workspace is its project's own folder.
fn own(ws: &Workspace) -> bool {
    ws.main() || ws.name == ws.project
}

/// Where the projects are kept that are folded: a line for each, its
/// computer and its folder there.
fn away_path() -> Option<std::path::PathBuf> {
    crate::restore::path().map(|path| path.with_file_name("folded"))
}

fn folded_from(lines: &str) -> HashSet<(String, String)> {
    lines.lines().filter_map(|line| line.split_once('\t')).map(|(computer, project)| (computer.to_owned(), project.to_owned())).collect()
}

fn folded_lines(away: &HashSet<(String, String)>) -> String {
    let mut lines: Vec<_> = away.iter().map(|(computer, project)| format!("{computer}\t{project}\n")).collect();
    lines.sort_unstable();
    lines.concat()
}

/// How much two names have in common from the start.
fn alike(a: &str, b: &str) -> usize {
    a.char_indices().zip(b.chars()).take_while(|((_, one), other)| one == other).last().map_or(0, |((at, c), _)| at + c.len_utf8())
}

/// One line of what a program or an agent says.
fn first_line(text: &str) -> &str {
    text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default()
}

/// What the row of an agent that sleeps says: what it said last, that it is
/// on its way back, or why it is not. None of one that is awake.
fn asleep(facts: &Facts) -> Option<String> {
    let says = first_line(&facts.sleep_says);
    Some(match facts.sleep {
        crate::asleep::ASLEEP if says.is_empty() => "Asleep".to_owned(),
        crate::asleep::ASLEEP => format!("Asleep · {says}"),
        crate::asleep::WAKING => "Waking…".to_owned(),
        crate::asleep::NOT_WOKEN => format!("It did not wake: {says}"),
        _ => return None,
    })
}

impl Bar {
    /// What its Core told of a Terminal's conversation waiting for its
    /// plan, while its Status is the error a reader of before shows for it.
    pub(crate) fn plan_stop(&self, id: u32) -> Option<&crate::plan_stop::PlanStop> {
        self.agent(id).filter(|facts| facts.exited.is_none() && facts.attention_status() == "error")?;
        self.sidebar.plans.iter().find(|(terminal, _)| *terminal == id).map(|(_, stop)| stop)
    }

    /// The Status an Alert hears of a Terminal: "limit" for a conversation
    /// its plan stopped, which rings as its own kind.
    pub(crate) fn alert_status(&self, id: u32) -> Option<&str> {
        let facts = self.facts.get(&id)?;
        Some(if self.plan_stop(id).is_some() { "limit" } else { facts.attention_status() })
    }

    /// What a banner of a Terminal's Agent says under its name: what it
    /// said, or of a plan's stop, its notice's words.
    pub(crate) fn banner_words(&self, id: u32) -> String {
        match (self.plan_stop(id), self.facts.get(&id)) {
            (_, Some(facts)) if let Some(says) = asleep(facts) => says,
            (Some(stop), Some(facts)) => {
                let agent = crate::conversations::title(facts.agent());
                let agent = if agent.is_empty() { "An agent" } else { agent };
                let now = crate::core::seconds();
                format!("{}. {}.", stop.title(agent), stop.line(now, &crate::plan_stop::clock(now)))
            }
            _ => self.message(id).to_owned(),
        }
    }

    pub fn state(&self, id: u32) -> State {
        let Some(facts) = self.agent(id).filter(|facts| facts.exited.is_none()) else { return State::Quiet };
        // An answer or a failure nobody looked at keeps its sign, as of any
        // agent; the moon comes once it was read.
        let unread = match facts.status.as_str() {
            "done" => self.needs(id),
            "error" => self.looked != Some(id),
            _ => false,
        };
        match facts.sleep {
            crate::asleep::ASLEEP if !unread => return State::Asleep,
            crate::asleep::WAKING => return State::Waking,
            crate::asleep::NOT_WOKEN => return State::Failed,
            _ => {}
        }
        match facts.attention_status() {
            "working" => State::Working,
            "blocked" => State::Waiting,
            "error" => match self.plan_stop(id) {
                Some(stop) if stop.needs_you(crate::core::seconds()) => State::PlanNeedsYou,
                Some(_) => State::Plan,
                None => State::Failed,
            },
            "done" if self.needs(id) => State::Done,
            _ => State::Quiet,
        }
    }

    /// The second line of a row: what the agent asks or says, or what runs
    /// there.
    fn says(&self, id: u32) -> String {
        let Some(facts) = self.facts.get(&id) else { return String::new() };
        let folder = || self.abbreviate(&facts.folder);
        if self.agent(id).is_none() && !facts.conversation {
            // An agent that has reported nothing yet has nothing to say.
            if !facts.app.is_empty() {
                return String::new();
            }
            let shell = facts.name.is_empty() && (facts.title.is_empty() || facts.title == facts.program);
            return if shell && crate::core::SHELLS.contains(&facts.program.as_str()) { folder() } else { self.name(id).into_owned() };
        }
        if facts.exited.is_some() {
            return "Ended".into();
        }
        if let Some(says) = asleep(facts) {
            return says;
        }
        // Its plan's stop says the way it waits, whatever its agent said.
        if let Some(stop) = self.plan_stop(id) {
            let now = crate::core::seconds();
            return stop.line(now, &crate::plan_stop::clock(now));
        }
        let message = first_line(self.chat_question(id).unwrap_or_else(|| self.message(id)));
        if !message.is_empty() {
            let message = self.workspace_of(id).map_or_else(|| message.to_owned(), |ws| ws.in_a_row(message));
            // What an agent asks is a sentence, however it writes it.
            let mut rest = message.chars();
            return match rest.next() {
                Some(first) if self.state(id) == State::Waiting => first.to_uppercase().chain(rest).collect(),
                _ => message.clone(),
            };
        }
        match (facts.attention_status(), facts.attention_kind()) {
            // A bell says no more than that.
            ("blocked", _) if facts.inferred => "Wants your attention".into(),
            ("blocked", "auth") => "Sign in to continue".into(),
            ("blocked", "permission") => "Needs your approval".into(),
            ("blocked", _) => "Needs your answer".into(),
            ("error", _) => "Stopped with an error".into(),
            _ => {
                let name = self.name(id);
                if name.is_empty() { folder() } else { name.into_owned() }
            }
        }
    }

    /// Whether the agent in a Terminal is a job its shell holds stopped.
    fn stopped(&self, id: u32) -> bool {
        self.facts.get(&id).is_some_and(Facts::stopped)
    }

    /// For how long the agent in a Terminal has been as it is.
    fn age(&self, id: u32) -> String {
        let since = self.sidebar.since.iter().find(|(terminal, _)| *terminal == id);
        since.map(|&(_, since)| crate::app::shipping::age(crate::core::seconds(), since)).unwrap_or_default()
    }

    /// Whether a Terminal is followed in the list: the agents, from the
    /// moment they are opened until their tab is closed, and any other
    /// program while it wants the user.
    fn followed(&self, id: u32) -> bool {
        let Some(facts) = self.facts.get(&id) else { return false };
        let named = crate::app::new_workspace::agent_title(facts.agent()).is_some() || facts.program == "moonship";
        named || self.conversation(id) || self.agent(id).is_some_and(|facts| !facts.inferred) || self.state(id) != State::Quiet || self.needs(id)
    }

    fn agent_row(&self, id: u32) -> Agent {
        let (name, state, mut line) = (self.name(id).into_owned(), self.state(id), self.says(id));
        if self.facts.get(&id).is_some_and(|facts| facts.exited.is_some()) {
            line = "Ended".into();
        }
        // One that said nothing is told of by its own name, if the row does
        // not say that already.
        if line == name || line.is_empty() {
            line = self.agent_named(id).filter(|agent| *agent != name).unwrap_or_default().to_owned();
        }
        // Marked by its tab, as the Core marks it: a Terminal opened from
        // another workspace goes with its opener's.
        let row = Row::Terminal(self.root(id));
        let (put, touched, muted) = (self.sidebar.list.mark(&row), self.sidebar.list.touched(&row), self.sidebar.list.muted(&row));
        let tab = self.sidebar.rows.iter().find(|row| row.contains(id)).and_then(|row| {
            let mut members = Vec::new();
            row.terminals(&mut members);
            let pinned = self.sidebar.pinned.iter().any(|&pin| row.contains(self.root(pin)));
            members.first().map(|&first| (first, pinned))
        });
        Agent {
            terminal: id,
            icon: self.kind(id),
            name,
            shared: 0,
            line,
            age: self.age(id),
            state,
            inferred: self.guessed(id),
            put,
            touched,
            muted,
            tab: tab.map(|(first, _)| first),
            pinned: tab.is_some_and(|(_, pinned)| pinned),
        }
    }

    /// A Helper is listed while it works, asks something or has an answer
    /// nobody read, and while it is the one in front.
    pub(super) fn helper_shows(&self, id: u32) -> bool {
        let running = self.facts.get(&id).is_some_and(|f| f.exited.is_none());
        let plain = self.agent(id).is_none() && !self.conversation(id);
        self.focus() == Some(id) || self.state(id) != State::Quiet || self.needs(id) || running && plain
    }

    /// This computer's workspaces, those of a project together and its own
    /// folder first. What holds a pinned Terminal comes before the rest.
    pub fn entries(&self) -> Vec<Entry> {
        let listed = &self.projects.workspaces;
        let mut roots = Vec::<(&str, Vec<&Workspace>)>::new();
        let mut at = HashMap::<&str, usize>::new();
        for ws in listed.iter().filter(|ws| !ws.temp) {
            let index = *at.entry(&ws.root).or_insert_with(|| {
                roots.push((&ws.root, Vec::new()));
                roots.len() - 1
            });
            roots[index].1.push(ws);
        }
        let mut hues = hues(&self.projects);
        // The colour a project chose, since 0.29.
        for (root, hue) in hues.iter_mut() {
            if let Some(chosen) = self.projects.marks.get(*root).and_then(|mark| mark.hue) {
                *hue = chosen;
            }
        }
        let pins: Vec<_> = self.sidebar.pinned.iter().map(|&id| self.sidebar.helpers.root(id)).collect();
        let pinned = |ws: &Workspace| pins.iter().position(|id| ws.terminals.contains(id)).unwrap_or(usize::MAX);
        for (_, all) in &mut roots {
            all.sort_by_key(|ws| (!own(ws), pinned(ws)));
        }
        if !pins.is_empty() {
            roots.sort_by_key(|(_, all)| all.iter().map(|ws| pinned(ws)).min());
        }
        // A pinned project stands first (0.31), the rest as they were.
        roots.sort_by_key(|(root, _)| !self.projects.pinned(root));
        let lifted = |ws: &Workspace| pinned(ws) != usize::MAX;
        let tops: HashMap<&str, moving::Top> = roots.iter().filter_map(|(root, all)| Some((*root, self.top_of(root, all.iter().any(|ws| lifted(ws)))?))).collect();
        let bands = self.bands_of(&tops);
        let rows: Vec<_> = roots.into_iter().flat_map(|(_, all)| all).collect();
        let order: HashMap<_, _> = self.ids().into_iter().enumerate().map(|(at, id)| (id, at)).collect();
        let mut entries = Vec::with_capacity(rows.len());
        for ws in &rows {
            // One folder stands for its project: any other is a row under it.
            let own = own(ws) && entries.last().is_none_or(|before: &Entry| before.root != ws.root);
            let root = ws.root.as_str();
            entries.push(Entry { grouped: bands.get(root).copied(), top: tops.get(root).copied(), pinned: lifted(ws), ..self.entry(ws, hues[root], own, &order) });
        }
        // One on its way stands where it will be: last of its project.
        for start in &self.starting {
            let mut entry = self.starting(start, hues.get(start.root.as_str()).copied().unwrap_or(0));
            (entry.grouped, entry.top) = (bands.get(start.root.as_str()).copied(), tops.get(start.root.as_str()).copied());
            let after = rows.iter().rposition(|ws| ws.root == start.root);
            let at = after.map_or(entries.len(), |at| {
                let last = &rows[at].id;
                let at = entries.iter().position(|entry| &entry.workspace == last).unwrap_or(at);
                at + 1 + entries[at + 1..].iter().take_while(|entry| entry.start.is_some()).count()
            });
            entries.insert(at, entry);
        }
        // The temp projects, after the projects and in the order they were
        // made: each a row of its own, whatever project its folder is in.
        // One goes with its last tab, as it closes here too.
        let there = |ws: &&Workspace| ws.temp && (ws.terminals.is_empty() || self.open_in(ws).next().is_some());
        entries.extend(listed.iter().filter(there).map(|ws| self.temp_entry(ws, &order)));
        entries
    }

    fn starting(&self, start: &starts::Row, hue: usize) -> Entry {
        Entry {
            workspace: String::new(),
            root: start.root.clone(),
            project: start.project.clone(),
            terminal: None,
            letters: self.badge(&start.root, &start.project),
            hue,
            name: start.name.clone(),
            shared: 0,
            aside: self.called(&start.root, &start.project),
            folder: String::new(),
            apart: false,
            line: start.failed.clone().unwrap_or_else(|| "Starting…".into()),
            age: String::new(),
            state: if start.failed.is_some() { State::Failed } else { State::Working },
            inferred: false,
            last: None,
            own: false,
            archived: false,
            grouped: None,
            top: None,
            pinned: false,
            agents: vec![],
            helpers: vec![],
            waiting: 0,
            start: Some(start.id),
            put: None,
            muted: false,
            touched: None,
            elsewhere: None,
            project_windowed: self.project_windowed(&start.root),
            temp: false,
            tabs: 0,
        }
    }

    /// The letters and the color a project goes by here.
    pub fn tile(&self, root: &str, project: &str) -> (String, usize) {
        let mark = self.projects.marks.get(root);
        let letters = mark.map(|mark| mark.letters.clone()).filter(|letters| !letters.is_empty()).unwrap_or_else(|| self.badge(root, project));
        (letters, mark.and_then(|mark| mark.hue).unwrap_or_else(|| hues(&self.projects).get(root).copied().unwrap_or(0)))
    }

    /// What a project is called here, wherever it is named: the folder a
    /// shell starts in is no project of that name, but Home.
    pub fn called(&self, root: &str, project: &str) -> String {
        if self.abbreviate(root) == "~" { "Home".into() } else { project.to_owned() }
    }

    /// The letters on a project's tile, Home's a "~".
    fn badge(&self, root: &str, project: &str) -> String {
        if self.abbreviate(root) == "~" { "~".into() } else { letters(project) }
    }

    fn entry(&self, ws: &Workspace, hue: usize, own: bool, order: &HashMap<u32, usize>) -> Entry {
        let mut open: Vec<_> = ws.terminals.iter().copied().filter(|&id| self.sidebar.contains(id)).collect();
        open.sort_by_key(|id| order.get(id).copied().unwrap_or(usize::MAX));
        let last = self.projects.most_recent(&open).or_else(|| open.first().copied());
        // The one that asks most of the user speaks for the workspace. Of
        // two that ask the same, the last used does. Where every agent
        // sleeps one of them does, and not a shell beside it.
        let sleeps = |id: u32| self.state(id) == State::Asleep;
        let all_asleep = open.iter().any(|&id| sleeps(id)) && open.iter().all(|&id| sleeps(id) || !self.followed(id));
        let speaks = open.iter().copied().filter(|&id| !all_asleep || sleeps(id)).max_by_key(|&id| (self.state(id), Some(id) == last));
        let state = speaks.map_or(State::Quiet, |id| self.state(id));
        let leaving = self.leaving.contains(&ws.id);
        // Those a Helper opened are among its opener's already.
        let tabs: Vec<_> = open.iter().copied().filter(|&id| self.parent(id).is_none_or(|parent| !open.contains(&parent))).collect();
        let mut agents: Vec<_> = tabs.iter().copied().filter(|&id| !leaving && self.followed(id)).map(|id| self.agent_row(id)).collect();
        for at in 0..agents.len() {
            let others = agents.iter().enumerate().filter(|(other, _)| *other != at);
            agents[at].shared = others.map(|(_, other)| alike(&agents[at].name, &other.name)).max().unwrap_or(0);
        }
        let helpers = tabs
            .iter()
            .flat_map(|&id| self.helpers_of(id))
            .filter(|&id| self.helper_shows(id))
            .map(|id| {
                let name = self.name(id).into_owned();
                let line = Some(self.says(id)).filter(|line| *line != name).unwrap_or_default();
                let mut openers = std::iter::successors(self.parent(id), |&opener| self.parent(opener));
                let under = openers.find(|&opener| agents.iter().any(|agent| agent.terminal == opener));
                Helper { terminal: id, icon: self.kind(id), under, name, line, state: self.state(id), inferred: self.guessed(id) }
            })
            .collect::<Vec<_>>();
        let asks = |state: State| usize::from(state >= State::PlanNeedsYou);
        let waiting = open.iter().map(|&id| asks(self.state(id))).sum::<usize>()
            + helpers.iter().map(|helper| asks(helper.state)).sum::<usize>();
        let main = own || ws.main() || ws.name == ws.project;
        let called = self.called(&ws.root, &ws.project);
        Entry {
            workspace: ws.id.clone(),
            root: ws.root.clone(),
            project: ws.project.clone(),
            // A press goes back to where the user was, unless one wants them.
            terminal: if matches!(state, State::Asleep | State::Quiet | State::Waking | State::Working) { last } else { speaks },
            letters: self.badge(&ws.root, &ws.project),
            hue,
            // The issue it works on, as its branch or name tells it (0.31).
            name: match crate::projects::issues::of_workspace(&ws.name, ws.on()) {
                _ if main => called.clone(),
                Some(issue) if !ws.name.starts_with("Issue #") => format!("#{issue} {}", ws.name),
                _ => ws.name.clone(),
            },
            // What it shares with another project's name is of the name.
            shared: if main && called == ws.project { ws.shared_prefix } else { 0 },
            aside: if main { ws.branch.clone() } else { called },
            folder: self.abbreviate(&ws.folder),
            apart: ws.folder != ws.root,
            line: if leaving {
                "Deleting…".into()
            } else {
                speaks.map(|id| self.says(id)).filter(|line| !line.is_empty()).unwrap_or_else(|| self.abbreviate(&ws.folder))
            },
            age: speaks.filter(|&id| !leaving && self.followed(id)).map(|id| self.age(id)).unwrap_or_default(),
            state: if leaving { State::Working } else { state },
            inferred: speaks.is_some_and(|id| self.guessed(id)),
            last,
            own,
            archived: self.projects.archived(&ws.root),
            grouped: None,
            top: None,
            pinned: false,
            agents,
            helpers,
            waiting,
            start: None,
            put: (!own).then(|| Row::Workspace(ws.id.clone())).and_then(|row| self.sidebar.list.mark(&row)),
            muted: self.sidebar.list.muted(&Row::Workspace(ws.id.clone())),
            touched: self.sidebar.list.touched(&Row::Workspace(ws.id.clone())),
            elsewhere: if leaving { None } else { self.elsewhere(&ws.id) },
            project_windowed: self.project_windowed(&ws.root),
            temp: false,
            tabs: 0,
        }
    }

    /// What the window tells of this computer to the others' lists. The
    /// list of a window that holds less than all has the rows of that, under
    /// no group's heading, and also where their project is archived.
    pub fn group(&self, name: &str, status: &str, detail: &str) -> Group {
        let all = self.holds == Holds::Everything;
        let mut rows = self.entries();
        if !all {
            rows.retain(|entry| self.holds.lists(entry));
            for entry in &mut rows {
                (entry.grouped, entry.archived) = (None, false);
            }
        }
        Group {
            name: name.to_owned(),
            status: status.to_owned(),
            detail: detail.to_owned(),
            rows,
            bare: all && self.projects.ready && !self.projects.saved().any(Workspace::has_git),
            temps: self.projects.ready && self.projects.temps,
            bands: if all { self.projects.groups.clone() } else { Vec::new() },
            arranges: self.projects.arranges,
        }
    }

    /// Takes in what every computer's heading and rows are now. Whether any
    /// of it is new: this is asked once a second, and a window that draws
    /// for nothing keeps the memory of its frames.
    pub fn groups_changed(&mut self, active: &str, mut groups: Vec<Group>) -> bool {
        // The one in front fills in its own rows.
        if let Some(group) = groups.iter_mut().find(|group| group.name == active) {
            *group = self.group(&group.name, &group.status, &group.detail);
        }
        if self.list.active == active && self.list.groups == groups {
            return false;
        }
        self.folds_follow(&groups);
        self.list.active = active.to_owned();
        self.list.groups = groups;
        self.list.folded.retain(|name| self.list.groups.iter().any(|group| &group.name == name));
        self.lay_out(self.size, self.scale);
        true
    }

    /// Folds a project or a group of them, by its id, or shows what is under
    /// it again.
    pub fn fold_project(&mut self, computer: &str, project: &str) {
        let one = (computer.to_owned(), project.to_owned());
        self.list.turned = Some(one.clone());
        if !self.list.away.remove(&one) {
            // Those that are gone are forgotten.
            let List { groups, away, .. } = &mut self.list;
            away.retain(|(computer, project)| {
                let group = groups.iter().find(|group| &group.name == computer && group.connected() && !group.rows.is_empty());
                group.is_none_or(|group| group.rows.iter().any(|row| &row.root == project) || group.bands.iter().any(|band| &band.id == project))
            });
            away.insert(one);
        }
        self.lay_out(self.size, self.scale);
    }

    /// Folds what the window before this one had folded.
    pub fn fold_as_before(&mut self) {
        let kept = away_path().and_then(|path| std::fs::read_to_string(path).ok());
        self.list.away = folded_from(&kept.unwrap_or_default());
    }

    /// Keeps what is folded for the next main window, whose list has all.
    pub fn keep_folded(&self) {
        if let Some(path) = away_path().filter(|_| self.holds == Holds::Everything)
            && let Err(reason) = crate::restore::write(&path, folded_lines(&self.list.away).as_bytes())
        {
            eprintln!("moonship: {}: {reason}", path.display());
        }
    }

    /// Whether what is under a project's heading is folded, where the
    /// heading folds at all: by the project's computer and folder.
    pub fn heading_folds(&self, computer: &str, root: &str) -> Option<bool> {
        let group = self.list.groups.iter().find(|group| group.name == computer)?;
        let first = group.rows.iter().position(|row| row.root == root && !row.temp)?;
        group.folds(first).then(|| self.list.away(computer, root))
    }

    /// The project whose heading, or the chevron that folds it or the sign
    /// at its end, is at a point: its menu is the project's.
    pub fn heading_at(&self, x: f64, y: f64) -> Option<Heading> {
        let kind = self.place_at(x, y)?.kind;
        if !matches!(kind, Kind::Project(..) | Kind::Fold(..) | Kind::Sign(..)) {
            return None;
        }
        let (group, first) = self.list.entry(kind)?;
        if first.temp {
            return None;
        }
        Some(Heading {
            computer: group.name.clone(),
            root: first.root.clone(),
            name: first.heading().to_owned(),
            own: first.own.then(|| first.workspace.clone()),
        })
    }

    pub fn fold_computer(&mut self, name: &str) {
        if !self.list.folded.remove(name) {
            self.list.folded.insert(name.to_owned());
        }
        self.lay_out(self.size, self.scale);
    }

    /// Shows the rows of the computer in front.
    pub fn expand_active(&mut self) {
        if self.list.folded.remove(&self.list.active) {
            self.lay_out(self.size, self.scale);
        }
    }

    /// Where the list starts and ends: the lines above and below it stay.
    /// A very low window gives the first ones up for it.
    pub(super) fn list_top(&self) -> i32 {
        self.px(if self.size.1 as f64 >= 330. * self.scale { 120. } else { 46. })
    }

    /// The list's box ends above all that stays under it: the bar of the
    /// rows chosen, the line about the other computers, the notice, then the
    /// named rows and the foot's line (0.30). No row is ever drawn below it.
    pub(super) fn list_bottom(&self) -> i32 {
        let notice = if self.notice().is_some() { 38. } else { 0. };
        let chosen = if self.list.picked.is_empty() { 0. } else { super::tidy::CHOSEN };
        (self.fixed_top() - self.px(notice + chosen) - self.others_room()).max(self.list_top())
    }

    /// What a line above the foot says: that the Terminals are to be started
    /// again, an update, or that there is something to read about the last
    /// one. The first of them alone.
    pub fn notice(&self) -> Option<(Icon, Cow<'_, str>, Notice)> {
        if let Some(word) = &self.word {
            return Some((Icon::Problem, word.as_str().into(), Notice::Word));
        }
        if !self.whole() {
            return None;
        }
        if self.again {
            return Some((Icon::Refresh, "Start the Terminals again…".into(), Notice::Again));
        }
        if let Some((stage, text, _)) = &self.update {
            let icon = match *stage {
                "failed" => Icon::Problem,
                "fetching" => Icon::Spinner(self.spin),
                _ => Icon::Refresh,
            };
            return Some((icon, text.as_str().into(), Notice::Update));
        }
        self.list.unread.then(|| (Icon::Agent, concat!("What’s new in ", env!("CARGO_PKG_VERSION")).into(), Notice::News))
    }

    /// What stays in place around the list, where each is pressed.
    pub(super) fn fixed(&self) -> Vec<(Rect, Action)> {
        let (side, bottom) = (self.side(), self.size.1 as i32);
        let line = |y, height| Rect { x: self.px(10.), y, width: side - self.px(20.), height: self.px(height) };
        let mut fixed = vec![(self.toggle(), Action::Hide)];
        if self.listed() && self.whole() {
            fixed.push((self.filter_rect(), Action::Filter));
            fixed.push((self.bell_rect(), Action::Bell));
        }
        if self.list_top() >= self.px(120.) {
            fixed.push((line(self.px(52.), 34.), Action::New));
            fixed.push((line(self.px(86.), 34.), Action::Search));
        }
        if self.notice().is_some() {
            fixed.push((line(self.fixed_top() - self.px(38.), 34.), Action::Notice));
        }
        fixed.extend(self.others_fixed());
        fixed.extend(self.chosen_bar());
        if self.listed() {
            fixed.extend(self.named_fixed());
        }
        let _ = bottom;
        fixed
    }

    /// The rows the keys ⌘1 to ⌘9 go to, in the list's order. Folding a
    /// computer or what was put away gives no other row its number; what
    /// left the list has none: an archived workspace, an archived project
    /// while those are not shown, and what a task's row stands for.
    pub fn row_action(&self, number: usize) -> Option<Action> {
        let mut rows = self.list.groups.iter().enumerate().flat_map(|(at, group)| {
            let left = !self.list.archived.contains(&group.name);
            let listed = move |entry: &Entry| !(left && entry.archived || entry.put.is_some_and(|mark| mark.put == Put::Archived) || self.task_hides(at, entry));
            group.rows.iter().enumerate().filter(move |(_, entry)| listed(entry)).map(move |(row, _)| Kind::Entry(at, row))
        });
        self.list.action(rows.nth(number)?)
    }

    /// The tab a press on the row of a workspace shows, by its id.
    pub fn row_opens(&self, workspace: &str) -> Option<u32> {
        self.entries().iter().find(|row| row.workspace == workspace)?.opens()
    }

    /// Shows the archived projects of `computer`, or leaves them out again.
    pub fn show_archived(&mut self, computer: &str) {
        if !self.list.archived.remove(computer) {
            self.list.archived.insert(computer.to_owned());
        }
        self.lay_out_list();
    }

    /// "1 archived · Show", or "· Hide" while they are shown (0.31).
    fn archived_words(&self, group: usize, count: usize) -> String {
        let shown = self.list.groups.get(group).is_some_and(|g| self.list.archived.contains(&g.name));
        format!("{count} archived · {}", if shown { "Hide" } else { "Show" })
    }

    pub(super) fn lay_out_list(&mut self) {
        if let Some(at) = self.list.groups.iter().position(|group| group.name == self.list.active) {
            let (status, detail) = (&self.list.groups[at].status, &self.list.groups[at].detail);
            let group = self.group(&self.list.active, status, detail);
            self.folds_follow(std::slice::from_ref(&group));
            self.list.groups[at] = group;
        }
        self.list.places.clear();
        self.list.rules.clear();
        if !self.listed() {
            return;
        }
        let (px, side) = (|n: f64| (n * self.scale).round() as i32, self.side());
        let (top, bottom) = (self.list_top(), self.list_bottom());
        let (mut places, mut rules) = (Vec::new(), Vec::new());
        let mut y = top;
        let mut put = |y: &mut i32, left: f64, height: f64, kind| {
            places.push(Place { rect: Rect { x: px(left), y: *y, width: side - px(left + 10.), height: px(height) }, kind });
            *y += px(height) + px(1.);
        };
        for (at, group) in self.list.groups.iter().enumerate() {
            y += px(if at == 0 && top < px(120.) { 0. } else { 12. });
            if self.whole() {
                put(&mut y, 10., 30., Kind::Computer(at));
                if self.list.folded.contains(&group.name) {
                    continue;
                }
            }
            let midnight = tidy::midnight(crate::core::seconds());
            let mut row = 0;
            let mut archived = 0;
            let mut archived_told = false;
            // How many projects what the list shows left out, and how many
            // it showed.
            let (mut hidden, mut shown_any) = (0, false);
            // Whether the block before left room under it.
            let mut spaced = false;
            // Whether anything stands under the computer's heading yet; the
            // group whose heading was put last, and whether that is what
            // stands right above.
            let (mut begun, mut told, mut headed) = (false, None, false);
            // Whether the block before is of a group.
            let mut within = false;
            while row < group.rows.len() {
                let block = group.block(row);
                // An archived project is left out, unless they are shown
                // (0.31): a line at the computer's foot tells how many.
                if block[0].archived {
                    archived += 1;
                    if !self.list.archived.contains(&group.name) {
                        row += block.len();
                        continue;
                    }
                }
                // A task's runs have no rows of their own: the task's one
                // row stands for them (0.31).
                let rows = |seeing: tidy::Seeing| -> Vec<tidy::Seen> {
                    let shown = block.iter().enumerate().filter(|(_, entry)| !self.task_hides(at, entry));
                    shown.flat_map(|(n, entry)| self.rows_seen(entry, rows_of(entry, at, row + n), midnight, seeing)).collect()
                };
                let mut seen = rows(self.list.seeing);
                let mut tasks = if self.list.seeing.filter == tidy::Filter::All { self.tasks_in(at, row) } else { Vec::new() };
                // While the list shows less than all, a project with none of
                // it shown has no heading either.
                if self.list.seeing.filter != tidy::Filter::All && seen.is_empty() {
                    hidden += 1;
                    row += block.len();
                    continue;
                }
                shown_any = true;
                // The first of a group that shows has the group's heading
                // over it: right under its computer's, else a bit apart.
                if let Some(band) = block[0].grouped.filter(|&band| told != Some(band)) {
                    y += px(if !begun { 0. } else if spaced { 1. } else { 7. });
                    put(&mut y, 10., bands::HEIGHT, Kind::Band(at, band));
                    (told, headed, spaced) = (Some(band), true, false);
                }
                begun = true;
                // Folded, it shows no more than what needs the person, each
                // row under its project.
                if block[0].grouped.is_some_and(|band| self.list.away(&group.name, &group.bands[band].id)) {
                    let asks = rows(tidy::Seeing { filter: tidy::Filter::NeedsYou, ..self.list.seeing });
                    let passes = |kind: Kind| seen.iter().any(|one| one.kind == kind);
                    seen = asks.into_iter().filter(|one| passes(one.kind)).collect();
                    tasks.clear();
                    if seen.is_empty() {
                        row += block.len();
                        continue;
                    }
                }
                // One in no group is not taken for one of the group right
                // above it: it stands apart from its folded heading, and
                // under a line from the last of those that show.
                let alone = block[0].grouped.is_none() && !block[0].temp;
                let under = std::mem::replace(&mut within, block[0].grouped.is_some());
                if std::mem::take(&mut headed) && alone {
                    y += px(7.);
                } else if under && alone {
                    y += px(if spaced { 0. } else { 6. });
                    rules.push(Rect { x: px(18.), y, width: side - px(36.), height: px(1.) });
                    y += px(7.);
                }
                // A temp project is a row of two lines: eight points under
                // the projects, and four under the one before it.
                let apart = block[0].temp;
                // The projects' "1 archived · Show" closes the projects, before
                // the temp projects at the list's end (0.31).
                if apart && archived > 0 && !archived_told {
                    put(&mut y, 10., 26., Kind::Archived(at, archived));
                    archived_told = true;
                }
                if apart {
                    let first = row > 0 && !group.rows[row - 1].temp;
                    y += px(if !first { 3. } else if spaced { 1. } else { 7. });
                    put(&mut y, 10., temp::HEIGHT, Kind::Temp(at, row));
                } else {
                    put(&mut y, 10., 32., Kind::Project(at, row));
                }
                if apart || !self.list.away(&group.name, &block[0].root) {
                    let (shelved, shown): (Vec<_>, Vec<_>) = seen.into_iter().partition(|seen| seen.shelved);
                    for one in &shown {
                        put(&mut y, one.left, one.height, one.kind);
                    }
                    for &task in &tasks {
                        put(&mut y, 10., 42., Kind::Task(at, task));
                    }
                    // What was put away waits at the project's foot.
                    if !shelved.is_empty() {
                        put(&mut y, 10., 26., Kind::Shelf(at, row));
                        if self.shelf_open(&group.name, &block[0].root) {
                            for one in &shelved {
                                put(&mut y, one.left, one.height, one.kind);
                            }
                        }
                    }
                    // What belongs together stands together.
                    spaced = block.len() > 1 || block[0].spreads() || !shelved.is_empty();
                    y += px(if spaced { 6. } else { 0. });
                } else {
                    spaced = false;
                }
                row += block.len();
            }
            // None of its projects is shown: it says so under its heading,
            // with the way back to all of them, before what is archived.
            if hidden > 0 && !shown_any {
                y += px(7.);
                put(&mut y, 10., 22., Kind::Nothing(at));
                put(&mut y, 10., 24., Kind::ShowAll(at));
                y += px(6.);
            }
            if archived > 0 && !archived_told {
                y += px(if headed { 7. } else { 0. });
                put(&mut y, 10., 26., Kind::Archived(at, archived));
            }
            if group.bare && group.connected() {
                put(&mut y, 10., 34., Kind::Folder(at));
            }
        }
        // The way back to all of it is pressed on its words alone.
        for place in &mut places {
            if let Kind::ShowAll(_) = place.kind {
                place.rect = Rect { x: px(14.), width: self.wide(Style::Tab, tidy::SHOW_ALL) + px(12.), ..place.rect };
            }
        }
        // The place to start something, at the end of each heading.
        let starts: Vec<_> = places
            .iter()
            .filter_map(|place| {
                let Kind::Computer(at) = place.kind else { return None };
                let square = px(26.);
                let rect = Rect { x: side - px(27.) - square / 2, y: place.rect.y + px(2.), width: square, height: square };
                self.list.groups[at].connected().then_some(Place { rect, kind: Kind::Start(at) })
            })
            .collect();
        places.extend(starts);
        // The tile of a project that can be folded, over its heading.
        let tiles: Vec<_> = places
            .iter()
            .filter_map(|place| {
                let Kind::Project(at, row) = place.kind else { return None };
                let rect = Rect { width: px(WORDS - 4.), ..place.rect };
                self.list.groups[at].folds(row).then_some(Place { rect, kind: Kind::Fold(at, row) })
            })
            .collect();
        places.extend(tiles);
        // The sign of a folded project that leads to someone ends its row.
        let signs: Vec<_> = places
            .iter()
            .filter_map(|place| {
                let Kind::Project(at, row) = place.kind else { return None };
                let group = &self.list.groups[at];
                let leads = self.list.away(&group.name, &group.rows[row].root) && group.sum(row).wants.is_some();
                let square = px(26.);
                let rect = Rect { x: side - px(28.) - square / 2, y: place.rect.y + (place.rect.height - square) / 2, width: square, height: square };
                leads.then_some(Place { rect, kind: Kind::Sign(at, row) })
            })
            .collect();
        let adds: Vec<_> = places
            .iter()
            .filter_map(|place| {
                let Kind::Project(at, row) = place.kind else { return None };
                let square = px(26.);
                // The sign stays where it is under the pointer: a press that
                // was on its way to it never meets the "+".
                let end = if signs.iter().any(|sign| sign.kind == Kind::Sign(at, row)) { px(SIGNED) } else { 0 };
                let rect = Rect { x: side - px(27.) - square / 2 - end, y: place.rect.y + (place.rect.height - square) / 2, width: square, height: square };
                self.list.groups[at].connected().then_some(Place { rect, kind: Kind::Add(at, row) })
            })
            .collect();
        // Its settings, before the "+", on the computer in front.
        let gears: Vec<_> = adds
            .iter()
            .filter_map(|add| {
                let Kind::Add(at, row) = add.kind else { return None };
                let ready = self.projects.ready && self.list.groups[at].name == self.list.active;
                ready.then_some(Place { rect: Rect { x: add.rect.x - px(28.), ..add.rect }, kind: Kind::Gear(at, row) })
            })
            .collect();
        places.extend(signs);
        places.extend(self.band_signs(&places));
        places.extend(adds);
        places.extend(gears);
        let ends = self.temp_ends(&places);
        places.extend(ends);
        let quick = self.quick_places(&places);
        places.extend(quick);
        self.list.most = f64::from((y + px(8.) - bottom).max(0));
        // The row that is lit, or the heading of the folded group it is in.
        let reveal = std::mem::take(&mut self.list.reveal);
        let lit = |place: &&Place| self.in_front(place.kind);
        if reveal
            && let Some(row) = places.iter().filter(|place| !matches!(place.kind, Kind::Band(..))).find(lit).or_else(|| places.iter().find(lit))
        {
            let fade = self.fade();
            let (start, end) = (row.rect.y - top - fade, row.rect.y + row.rect.height + fade - bottom);
            self.list.scroll = self.list.scroll.max(f64::from(end)).min(f64::from(start));
        }
        self.list.scroll = self.list.scroll.clamp(0., self.list.most);
        let offset = self.list.scroll.round() as i32;
        for rect in places.iter_mut().map(|place| &mut place.rect).chain(&mut rules) {
            rect.y -= offset;
        }
        (self.list.places, self.list.rules) = (places, rules);
    }

    pub fn scroll_list(&mut self, dy: f64, precise: bool) -> bool {
        let before = self.list.scroll;
        let points = if precise { dy } else { dy * 51. };
        self.list.scroll = (before - points * self.scale).clamp(0., self.list.most);
        if before.round() == self.list.scroll.round() {
            return false;
        }
        self.lay_out_list();
        true
    }

    /// Whether a row is of what the Main area shows. That of an agent or of
    /// a Helper stands for itself; its workspace's does for everything else
    /// there, as a page or a shell, and a folded project's for all of it.
    pub(super) fn in_front(&self, kind: Kind) -> bool {
        if let Kind::Band(at, band) = kind {
            return self.band_holds_front(at, band);
        }
        if matches!(kind, Kind::Sign(..) | Kind::Shelf(..) | Kind::Archived(..) | Kind::Quick(..) | Kind::Task(..) | Kind::TempMore(..) | Kind::TempClose(..)) {
            return false;
        }
        let Some((group, entry)) = self.list.entry(kind) else { return false };
        if group.name != self.list.active {
            return false;
        }
        // The page new work is written on lights the row it is of, and none
        // of an agent there.
        let focus = self.selection().filter(|_| self.new_work.is_none());
        match kind {
            Kind::Helper(_, _, at) => entry.helpers.get(at).is_some_and(|helper| focus == Some(helper.terminal)),
            Kind::Agent(_, _, at) => entry.agents.get(at).is_some_and(|agent| focus == Some(agent.terminal)),
            Kind::Project(_, first) if self.list.away(&group.name, &entry.root) => {
                group.block(first).iter().any(|entry| self.shows(&entry.workspace))
            }
            Kind::Project(..) if !entry.own => false,
            _ => !focus.is_some_and(|focus| entry.has_row(focus)) && self.shows(&entry.workspace),
        }
    }

    /// Whether what is in front is in a row's workspace, whichever row of it
    /// is lit: not one of its Helpers, which has a row of its own.
    fn holds_front(&self, entry: &Entry) -> bool {
        let helps = |id: u32| entry.helpers.iter().any(|helper| helper.terminal == id);
        self.shows(&entry.workspace) && (self.new_work.is_some() || self.selection().is_some_and(|id| !helps(id)))
    }

    /// Whether "New Work" itself is lit: its page is in front, and of no
    /// project yet.
    fn new_work_lit(&self) -> bool {
        self.new_work.as_ref().is_some_and(|page| page.of.is_none())
    }

    pub(super) fn place_at(&self, x: f64, y: f64) -> Option<&Place> {
        if !self.owns(x) || y < f64::from(self.list_top()) || y >= f64::from(self.list_bottom()) {
            return None;
        }
        self.list.places.iter().rev().find(|place| place.rect.contains(x, y))
    }

    pub fn list_action_at(&self, x: f64, y: f64) -> Option<Action> {
        // The bar at the window's bottom keeps Computers and Settings in
        // reach, the list shown or not.
        if let Some(piece) = self.foot.at(x, y) {
            return match piece {
                // The account in front, one of its limits, or its banked
                // reset's last day: the card.
                Piece::Plan(at) => Some(Action::Usage(Some(at))),
                Piece::ResetEnds => Some(Action::Usage(self.foot.front_plan())),
                // The account that can work: whether to go on with it.
                Piece::CanWork(_) => Some(Action::CanWork),
                Piece::Updates => Some(Action::Agents),
                Piece::Servers => Some(Action::Servers),
                // Another computer's is a sign: its setting is its own.
                Piece::Awake => Some(Action::Awake),
            };
        }
        if !self.owns(x) {
            return None;
        }
        // Where two meet, the one drawn last, over the other.
        let fixed = self.fixed().into_iter().rfind(|(rect, _)| rect.contains(x, y)).map(|(_, action)| action);
        fixed.or_else(|| self.list.action(self.place_at(x, y)?.kind))
    }

    pub(super) fn list_tip(&self, x: f64, y: f64) -> Option<Cow<'_, str>> {
        let keys = |words: &str, command| Cow::Owned(crate::app::shortcuts::hint(words, command));
        if let Some(tip) = self.foot.at(x, y).and_then(|piece| self.foot.tip(piece)) {
            return Some(tip.into());
        }
        if let Some(place) = self.place_at(x, y) {
            return Some(Cow::Owned(match place.kind {
                Kind::Start(at) if self.temp_sign(at) => self.sign_tip(at),
                Kind::Start(at) => format!("Add a project to {}{}", self.list.groups[at].title(), self.temp_hint(at)),
                Kind::Temp(..) => self.list.entry(place.kind)?.1.tip(false),
                Kind::TempMore(..) => "More".into(),
                Kind::TempClose(..) => "Close Temp Project".into(),
                Kind::Folder(_) => "Open a project folder to start work in it".into(),
                Kind::Task(_, task) => {
                    let task = self.tasks.get(task)?;
                    format!("{} · {} · {}", task.name, task.count, task.last)
                }
                Kind::Computer(at) => {
                    let group = &self.list.groups[at];
                    match group.status.as_str() {
                        "local" => return None,
                        "offline" => format!("Connect to {}", group.name),
                        _ => format!("{} · {}", group.name, group.detail),
                    }
                }
                Kind::Project(..) | Kind::Entry(..) => {
                    let (_, entry) = self.list.entry(place.kind)?;
                    if entry.start.is_some() {
                        return Some(Cow::Owned(format!("{} · {}", entry.name, entry.line)));
                    }
                    let row = entry.tip(matches!(place.kind, Kind::Project(..)));
                    match self.pulls_told(&entry.workspace) {
                        Some(pulls) => format!("{row}\n{pulls}"),
                        None => row,
                    }
                }
                Kind::Fold(..) => {
                    let (group, entry) = self.list.entry(place.kind)?;
                    format!("{} {}", if self.list.away(&group.name, &entry.root) { "Show what is in" } else { "Fold" }, entry.project)
                }
                Kind::Add(..) => format!("Start something in {}", self.list.entry(place.kind)?.1.project),
                Kind::Gear(..) => "Project Settings".into(),
                Kind::Sign(_, first) => {
                    let (group, _) = self.list.entry(place.kind)?;
                    group.leads_to(&group.sum(first))?
                }
                Kind::Band(..) | Kind::BandSign(..) => self.band_tip(place.kind)?,
                Kind::Agent(_, _, at) => {
                    // The profile it runs in, where the row does not say it.
                    let agent = self.list.entry(place.kind)?.1.agents.get(at)?;
                    let profile = self.profile_title(agent.terminal).filter(|title| agent.name != *title && agent.line != *title).unwrap_or_default();
                    [agent.name.as_str(), &agent.line, profile].into_iter().filter(|said| !said.is_empty()).collect::<Vec<_>>().join(" · ")
                }
                Kind::Helper(_, _, at) => {
                    let helper = self.list.entry(place.kind)?.1.helpers.get(at)?;
                    if helper.line.is_empty() { helper.name.clone() } else { format!("{} · {}", helper.name, helper.line) }
                }
                Kind::Shelf(..) | Kind::Quick(..) => self.tidy_tip(place.kind)?,
                Kind::Archived(group, _) => {
                    if self.list.groups.get(group).is_some_and(|g| self.list.archived.contains(&g.name)) { "Leave the archived projects out".into() } else { "Show the archived projects".into() }
                }
                // They say what they are.
                Kind::Nothing(_) | Kind::ShowAll(_) => return None,
            }));
        }
        if self.list_action_at(x, y) == Some(Action::Bell) {
            return Some(Button::Bell.tip(self.bell_count()).into());
        }
        if let Some(tip) = self.list_action_at(x, y).as_ref().and_then(Bar::chosen_tip) {
            return Some(tip.into());
        }
        use crate::app::menus::Command;
        Some(match self.list_action_at(x, y)? {
            Action::Hide => keys("Hide the sidebar", Command::ToggleSidebar),
            Action::New => keys("New Work", Command::NewWorkspace),
            Action::Search => keys("Find a workspace, a terminal or a command", Command::GoToTerminal),
            Action::Computers => keys("Computers and phones", Command::Computers),
            Action::Settings => keys("Settings", Command::Settings),
            Action::Filter => Cow::Borrowed("Choose what the list shows"),
            // A row says its name already: its tip is there for its key.
            ref named if let Some(page) = super::named::Page::of(named) => Cow::Owned(page.tip()?),
            ref others if let Some(tip) = self.others_tip(others) => Cow::Owned(tip),
            Action::Notice => Cow::Borrowed(match self.notice()?.2 {
                Notice::Word => return self.word.as_deref().map(|word| format!("{word} Click to put this away.").into()),
                Notice::Again => "They run in an earlier login of this Mac",
                Notice::Update => "See what changed, and update",
                Notice::News => "See what changed in this version",
            }),
            _ => return None,
        })
    }

    /// The list, on the window's own color.
    pub(super) fn list_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let (top, bottom) = (self.list_top(), self.list_bottom());
        // A button whose menu is open stays as it is under the pointer, and
        // its row with it.
        let opener = self.list.places.iter().find(|place| crate::app::look::opened(place.rect));
        let hovered = opener.or_else(|| self.pointer.and_then(|(x, y)| self.place_at(x, y))).map(|place| place.kind);
        for place in &self.list.places {
            if place.rect.y < bottom && place.rect.y + place.rect.height > top {
                self.place_marks(place, hovered, theme, marks);
            }
        }
        for rule in self.list.rules.iter().filter(|rule| (top..bottom).contains(&rule.y)) {
            marks.push(filled(*rule, 0., self.scale, theme.chrome.rule));
        }
        self.aim_marks(theme, marks);
        // Rows pass under the lines that stay, and end in the list's box:
        // what stands under it covers all of a row that reaches past it,
        // as no row is higher than it.
        let [r, g, b] = theme.chrome.window;
        let width = self.side() - self.px(1.);
        marks.push(filled(Rect { x: 0, y: 0, width, height: top }, 0., self.scale, [r, g, b, 255]));
        marks.push(filled(Rect { x: 0, y: bottom, width, height: self.above() - bottom }, 0., self.scale, [r, g, b, 255]));
        self.box_marks(theme, marks);
        self.fixed_marks(theme, marks);
    }

    fn place_marks(&self, place: &Place, hovered: Option<Kind>, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        let r = place.rect;
        let over = hovered == Some(place.kind) || hovered.and_then(Bar::quick_row) == Some(place.kind);
        let mut p = Paint { marks, scale: self.scale };
        let end = r.x + r.width - p.px(10.);
        match place.kind {
            Kind::Computer(at) => {
                let group = &self.list.groups[at];
                let x = r.x + p.px(10.);
                // Cut short before what the "+" says while it shows the sign.
                let sign = self.temp_sign(at);
                let width = self.wide(Style::Section, group.title()).min(end - x - p.px(70.) - self.sign_room(at));
                p.text(Rect { x, width: width + 1, ..r }, group.title(), Style::Section, Align::Start, if over { c.label } else { c.secondary });
                let beside = x + width + p.px(7.);
                let ink = match group.status.as_str() {
                    "local" => None,
                    "online" => Some(c.status[3]),
                    "error" => Some(c.status[4]),
                    "offline" | "removed" => None,
                    _ => Some(c.status[2]),
                };
                if let Some(ink) = ink {
                    let side = p.px(6.);
                    p.fill(Rect { x: beside, y: r.y + (r.height - side) / 2, width: side, height: side }, 3., tint(ink, 255));
                }
                let state = group.state();
                if !state.is_empty() {
                    let from = beside + p.px(13.);
                    let ink = if group.status == "error" { theme.status_label("error") } else if over { c.label } else { c.secondary };
                    p.text(Rect { x: from, width: end - from, ..r }, state, Style::Note, Align::End, ink);
                }
                // Put away, it still tells who waits.
                let waiting = if self.list.folded.contains(&group.name) { group.rows.iter().map(|row| row.waiting).sum() } else { 0 };
                if waiting > 0 && !sign {
                    let at = Rect { x: end - p.px(48.), width: p.px(16.), ..r };
                    p.icon(at, Icon::Question, c.status[2]);
                }
            }
            Kind::Start(at) if self.temp_sign(at) => self.sign_marks(r, over, theme, &mut p),
            Kind::Start(_) => {
                if over {
                    p.fill(r, 8., c.hover);
                }
                p.sized(r, Icon::Plus, 14., if over { c.label } else { c.secondary });
            }
            Kind::Task(_, task) => self.task_marks(task, r, over, theme, &mut p),
            Kind::Temp(..) => {
                let Some((_, entry)) = self.list.entry(place.kind) else { return };
                let over = hovered.and_then(temp::row) == Some(place.kind);
                self.face(place, over, theme, &mut p);
                self.temp_marks(entry, place, hovered, theme, &mut p);
            }
            // Drawn with their row.
            Kind::TempMore(..) | Kind::TempClose(..) => {}
            Kind::Folder(_) => {
                if over {
                    p.fill(r, 9., c.hover);
                }
                p.icon(Rect { x: r.x + p.px(MIDDLE - 8.), width: p.px(16.), ..r }, Icon::Folder, c.secondary);
                let x = r.x + p.px(WORDS);
                p.text(Rect { x, width: end - x, ..r }, "Open a project folder…", Style::Title, Align::Start, if over { c.label } else { c.secondary });
            }
            Kind::Project(_, first) => {
                let Some((group, entry)) = self.list.entry(place.kind) else { return };
                let over = hovered.and_then(Kind::heading) == place.kind.heading();
                self.face(place, over, theme, &mut p);
                let away = self.list.away(&group.name, &entry.root);
                // Under the pointer its tile is the way to fold it.
                let arrow = (over && group.folds(first)).then_some(if away { Icon::Right } else { Icon::Down });
                let beside = Beside { arrow, sum: away.then(|| group.sum(first)), adds: over && group.connected() };
                self.heading_marks(entry, &beside, r, theme, &mut p);
            }
            // Drawn with its heading.
            Kind::Fold(..) => {}
            Kind::Band(at, band) => {
                let over = over || hovered == Some(Kind::BandSign(at, band));
                self.band_marks(at, band, r, over, theme, &mut p);
            }
            Kind::BandSign(at, band) => self.band_sign_marks(at, band, r, over, theme, &mut p),
            Kind::Add(..) if hovered.and_then(Kind::heading) == place.kind.heading() => {
                if over {
                    p.fill(r, 8., c.hover);
                }
                p.sized(r, Icon::Plus, 14., if over { c.label } else { c.secondary });
            }
            Kind::Add(..) => {}
            Kind::Gear(..) if hovered.and_then(Kind::heading) == place.kind.heading() => {
                if over {
                    p.fill(r, 8., c.hover);
                }
                p.sized(r, Icon::Settings, 14., if over { c.label } else { c.secondary });
            }
            Kind::Gear(..) => {}
            Kind::Sign(_, first) => {
                let Some((group, _)) = self.list.entry(place.kind) else { return };
                let sum = group.sum(first);
                if over {
                    p.fill(r, 8., c.hover);
                }
                if let Some((icon, ink)) = sum.state.icon(sum.inferred, self.spin, theme) {
                    p.sized(r, icon, 15., ink);
                }
            }
            Kind::Entry(..) => {
                let Some((_, entry)) = self.list.entry(place.kind) else { return };
                self.face(place, over, theme, &mut p);
                let quick = over && self.list.row_of(place.kind).is_some();
                self.entry_marks(entry, quick, r, theme, &mut p);
            }
            Kind::Agent(_, _, at) => {
                let Some((_, entry)) = self.list.entry(place.kind) else { return };
                let Some(agent) = entry.agents.get(at) else { return };
                self.face(place, over, theme, &mut p);
                // An agent of a task is put away with it.
                let (put, muted) = if entry.own { (agent.put.map(|mark| mark.put), agent.muted) } else { (None, false) };
                let quick = over && entry.own && self.list.row_of(place.kind).is_some();
                let said = Said { icon: agent.icon, name: &agent.name, shared: agent.shared, apart: false, line: &agent.line, age: &agent.age, state: agent.state, inferred: agent.inferred, stopped: self.stopped(agent.terminal), hue: self.profile_hue(agent.terminal), put, muted, quick, held: None, elsewhere: None };
                self.row_marks(&said, r, theme, &mut p);
            }
            Kind::Shelf(group, first) => {
                let Some((g, entry)) = self.list.entry(place.kind) else { return };
                if over {
                    p.fill(r, 9., c.hover);
                }
                let open = self.shelf_open(&g.name, &entry.root);
                p.sized(Rect { x: r.x + p.px(MIDDLE - 6.), width: p.px(12.), ..r }, if open { Icon::Down } else { Icon::Right }, 12., c.tertiary);
                let x = r.x + p.px(WORDS);
                p.text(Rect { x, width: r.x + r.width - x - p.px(10.), ..r }, &self.shelf_words(group, first), Style::Note, Align::Start, if over { c.secondary } else { c.tertiary });
            }
            Kind::Archived(group, count) => {
                if over {
                    p.fill(r, 9., c.hover);
                }
                let x = r.x + p.px(WORDS);
                p.text(Rect { x, width: r.x + r.width - x - p.px(10.), ..r }, &self.archived_words(group, count), Style::Note, Align::Start, if over { c.secondary } else { c.tertiary });
            }
            Kind::Nothing(_) => {
                let x = r.x + p.px(10.);
                p.text(Rect { x, width: end - x, ..r }, self.list.seeing.filter.nothing(), Style::Message, Align::Start, c.secondary);
            }
            Kind::ShowAll(_) => {
                if over {
                    p.fill(r, 6., c.hover);
                }
                p.text(Rect { x: r.x + p.px(6.), width: r.width - p.px(6.), ..r }, tidy::SHOW_ALL, Style::Tab, Align::Start, if over { c.label } else { crate::app::look::link_ink(theme) });
            }
            Kind::Quick(_, _, _, quick) => {
                let row = Bar::quick_row(place.kind);
                if hovered != Some(place.kind) && hovered.and_then(|kind| Bar::quick_row(kind).or(Some(kind))) != row {
                    return;
                }
                let put = row.and_then(|row| self.list.row_of(row)).and_then(|(computer, row)| self.mark_of(&computer, &row)).map(|mark| mark.put);
                let lit = matches!((quick, put), (Quick::Done, Some(Put::Done)) | (Quick::Snooze, Some(Put::Snoozed(_))));
                if hovered == Some(place.kind) {
                    p.fill(r, 6., c.hover);
                }
                let icon = if quick == Quick::Done { Icon::Check } else { Icon::Clock };
                let ink = if lit { theme.accent() } else if hovered == Some(place.kind) { c.label } else { c.secondary };
                p.sized(r, icon, 14., ink);
            }
            Kind::Helper(_, _, at) => {
                let Some(helper) = self.list.entry(place.kind).and_then(|(_, entry)| entry.helpers.get(at)) else { return };
                let line = p.px(1.5).max(1);
                p.fill(Rect { x: r.x - line / 2, width: line, height: r.height + p.px(1.), ..r }, 0., c.edge);
                let face = Rect { x: r.x + p.px(6.), width: r.width - p.px(6.), ..r };
                if self.in_front(place.kind) {
                    p.fill(face, 8., c.focus);
                } else if over {
                    p.fill(face, 8., c.hover);
                }
                let mut end = end;
                if let Some((icon, ink)) = helper.state.icon(helper.inferred, self.spin, theme) {
                    p.sized(Rect { x: end - p.px(15.), width: p.px(14.), ..r }, icon, 14., ink);
                    end -= p.px(21.);
                }
                p.sized(Rect { x: r.x + p.px(MIDDLE - 6.), width: p.px(12.), ..r }, helper.icon, 12., c.tertiary);
                let x = r.x + p.px(WORDS - 2.);
                let room = end - x;
                // A conversation's name can fill the row: what its agent says
                // keeps the room it takes, as far as a bit less than half.
                let says = if helper.line.is_empty() { 0 } else { self.wide(Style::Note, &helper.line) + p.px(8.) };
                let name = self.wide(Style::Helper, &helper.name).min((room - says).max(room * 11 / 20));
                p.text(Rect { x, width: name + 1, ..r }, &helper.name, Style::Helper, Align::Start, c.label);
                let x = x + name + p.px(8.);
                if end - x >= p.px(26.) {
                    let ink = if helper.state == State::Waiting { theme.status_label("blocked") } else { c.secondary };
                    p.text(Rect { x, width: end - x, ..r }, &helper.line, Style::Note, Align::Start, ink);
                }
            }
        }
    }

    /// What lies under a row: lit where it is in front, and under the
    /// pointer.
    fn face(&self, place: &Place, over: bool, theme: &Theme, p: &mut Paint<'_, '_>) {
        let (c, r) = (&theme.chrome, place.rect);
        const RADIUS: f64 = 10.;
        if self.picked(place.kind) {
            p.fill(r, RADIUS, tint(theme.accent(), if over { 0x40 } else { 0x2c }));
        } else if self.in_front(place.kind) {
            if c.focus_shadow[3] > 0 {
                let (radius, soft) = (p.px(RADIUS) as u16, p.px(3.) as u16);
                p.marks.push(Mark::Shadow { x: r.x, y: r.y + p.px(1.), width: r.width as u16, height: r.height as u16, radius, soft, color: c.focus_shadow });
            }
            p.fill(r, RADIUS, c.focus);
        } else if over {
            p.fill(r, RADIUS, c.hover);
        }
    }

    /// A name, short enough for its room, and how far it goes.
    pub(super) fn name_marks(&self, name: &str, shared: usize, at: Rect, style: Style, ink: Rgb, p: &mut Paint<'_, '_>) -> i32 {
        let room = at.width.max(0);
        let wide = self.wide(style, name);
        // As many of its letters as fit, by what one of them takes.
        let cells = || (0.96 * f64::from(room) * name.chars().count() as f64 / f64::from(wide)) as usize;
        let shown = if wide > room { projects::project_name(name, shared, cells()) } else { Cow::Borrowed(name) };
        p.text(Rect { width: room.min(wide + 1), ..at }, &shown, style, Align::Start, ink);
        at.x + room.min(wide)
    }

    /// A project: its tile, or the arrow that folds it, its name and its
    /// branch. Folded it tells how many agents are under it and what goes on
    /// there, up to the buttons at its end: those under the pointer, and the
    /// sign that leads to who wants the user.
    fn heading_marks(&self, entry: &Entry, beside: &Beside, r: Rect, theme: &Theme, p: &mut Paint<'_, '_>) {
        let c = &theme.chrome;
        let side = p.px(20.);
        let tile = Rect { x: r.x + p.px(MIDDLE) - side / 2, y: r.y + (r.height - side) / 2, width: side, height: side };
        let closed = entry.own && entry.terminal.is_none() && entry.agents.is_empty();
        tile_marks(entry, tile, beside.arrow, closed, theme, p);
        let x = r.x + p.px(WORDS);
        // A sign that leads to someone is drawn by itself, at the row's end.
        let signed = beside.sum.as_ref().is_some_and(|sum| sum.wants.is_some());
        let rests = if signed { 34. } else { 10. };
        let buttons = match (beside.adds, signed) {
            (true, true) => 62. + SIGNED,
            (true, false) => 62.,
            (false, _) => rests,
        };
        let mut end = r.x + r.width - p.px(buttons);
        if entry.own && beside.sum.is_none() {
            end = crate::app::pull_marks::draw(self.pull_shown(&entry.workspace), r, end, theme, p);
        }
        if let Some(sum) = &beside.sum {
            if let Some((icon, ink)) = sum.state.icon(sum.inferred, self.spin, theme).filter(|_| !signed) {
                p.sized(Rect { x: end - p.px(16.), width: p.px(16.), ..r }, icon, 15., ink);
                end -= p.px(24.);
            }
            if sum.agents > 0 {
                let count = sum.agents.to_string();
                let width = p.px(8. * count.len() as f64 + 9.);
                let height = p.px(16.);
                let pill = Rect { x: end - width, y: r.y + (r.height - height) / 2, width, height };
                p.fill(pill, 8., c.hover);
                p.text(pill, &count, Style::Count, Align::Center, c.secondary);
                end -= width + p.px(8.);
            }
        }
        if let Some((held, ink)) = self.held_in(&entry.workspace).filter(|_| entry.own) {
            let width = self.wide(Style::Note, held) + 1;
            p.text(Rect { x: end - width, width, ..r }, held, Style::Note, Align::Start, c.status[ink]);
            end -= width + p.px(8.);
        }
        let room = if entry.project_windowed { self.beside_words(windowed::OWN, (Style::Name, entry.heading(), entry.shared), end - x, p.px(buttons - rests)) } else { end - x };
        let from = self.name_marks(entry.heading(), entry.shared, Rect { x, width: room, ..r }, Style::Name, if closed { c.secondary } else { c.label }, p) + p.px(6.);
        // Its branch, and what runs there where no agent does: a shell that
        // is named after its folder says nothing with it. Or that it has a
        // window of its own.
        let runs = entry.own && entry.agents.is_empty() && entry.line != entry.folder && entry.line.to_lowercase() != entry.name.to_lowercase();
        let beside = [entry.aside.as_str(), if runs { &entry.line } else { "" }];
        let beside = beside.into_iter().filter(|text| entry.own && !text.is_empty()).collect::<Vec<_>>().join(" · ");
        let beside = if entry.project_windowed { windowed::OWN } else { &beside };
        if !beside.is_empty() && end - from >= p.px(26.) {
            p.text(Rect { x: from, width: end - from, ..r }, beside, Style::Note, Align::Start, c.tertiary);
        }
    }

    /// A workspace made for a task, by its name: with what its agent says,
    /// if it has one.
    fn entry_marks(&self, entry: &Entry, quick: bool, r: Rect, theme: &Theme, p: &mut Paint<'_, '_>) {
        let (one, says) = (entry.one(), entry.says());
        let said = Said {
            icon: one.map_or(Icon::Branch, |agent| agent.icon),
            name: &entry.name,
            shared: entry.shared,
            apart: one.is_some() && entry.apart,
            line: if says { &entry.line } else { "" },
            age: if says { &entry.age } else { "" },
            state: if entry.spreads() { State::Quiet } else { entry.state },
            inferred: entry.inferred,
            stopped: says && one.is_some_and(|agent| self.stopped(agent.terminal)),
            hue: one.and_then(|agent| self.profile_hue(agent.terminal)),
            put: entry.put.map(|mark| mark.put),
            muted: entry.muted,
            quick,
            held: self.held_in(&entry.workspace),
            elsewhere: entry.tells_window(),
        };
        // Its pull request's mark at the end of its first line, but where
        // its buttons take that end.
        let first = Rect { height: if says { p.px(26.) } else { r.height }, ..r };
        let pull = self.pull_shown(&entry.workspace).filter(|_| !quick);
        let end = crate::app::pull_marks::draw(pull, first, r.x + r.width - p.px(10.), theme, p);
        self.row_marks(&said, Rect { width: end + p.px(10.) - r.x, ..r }, theme, p);
    }

    /// A row under a project: at the left who, at the right how it goes. One
    /// at rest steps back behind those with news.
    fn row_marks(&self, said: &Said, r: Rect, theme: &Theme, p: &mut Paint<'_, '_>) {
        let c = &theme.chrome;
        // One put away steps back as one at rest does, unless it asks: a
        // question stays in sight with its mark.
        let asks = said.state == State::Waiting;
        let rests = matches!(said.state, State::Quiet | State::Asleep) || said.put.is_some() && !asks;
        let x = r.x + p.px(WORDS);
        let mut end = r.x + r.width - p.px(10.);
        let told = r.height > p.px(36.);
        let upper = if told { Rect { y: r.y + p.px(4.), height: p.px(18.), ..r } } else { r };
        if told {
            let lower = Rect { x, y: r.y + p.px(22.5), width: end - x, height: p.px(15.) };
            // A snoozed one tells when it comes back, in place of its age.
            let until = match said.put {
                Some(Put::Snoozed(until)) => format!("until {}", tidy::until_words(until, crate::core::seconds())),
                _ => String::new(),
            };
            let age = if until.is_empty() { said.age } else { until.as_str() };
            let since = if age.is_empty() { 0 } else { self.wide(Style::Age, age) + 1 };
            p.text(Rect { x: end - since, width: since, ..lower }, age, Style::Age, Align::End, c.tertiary);
            let ink = match said.state {
                State::Waiting | State::PlanNeedsYou if !said.inferred => theme.status_label("blocked"),
                State::Failed if !said.inferred => theme.status_label("error"),
                // Stopped with Ctrl-Z is more than at rest, and no failure.
                State::Quiet if said.stopped => c.secondary,
                State::Quiet | State::Asleep => c.tertiary,
                _ => c.secondary,
            };
            let (line, ink) = said.elsewhere.map_or((said.line, ink), |words| (words, c.tertiary));
            let width = lower.width - since - if since > 0 { p.px(8.) } else { 0 };
            p.text(Rect { width, ..lower }, line, Style::Note, Align::Start, ink);
        }
        p.sized(Rect { x: r.x + p.px(MIDDLE - 8.), width: p.px(16.), ..upper }, said.icon, 15., if rests { c.tertiary } else { c.secondary });
        let put = tidy::put_icon(said.put).filter(|_| !asks).map(|icon| (icon, 13., c.tertiary));
        let sign = put.or_else(|| said.state.icon(said.inferred, self.spin, theme).map(|(icon, ink)| (icon, 15., ink)));
        let signed = if sign.is_some() { p.px(24.) } else { 0 };
        let rest = end - signed;
        if said.quick {
            // Its buttons, Snooze and Done, take its end.
            end = r.x + r.width - p.px(56.);
        } else if let Some((icon, side, ink)) = sign {
            p.sized(Rect { x: end - p.px(16.), width: p.px(16.), ..upper }, icon, side, ink);
            end = rest;
        }
        let taken = rest - end;
        if let Some((held, ink)) = said.held {
            let width = self.wide(Style::Note, held) + 1;
            p.text(Rect { x: end - width, width, ..upper }, held, Style::Note, Align::Start, c.status[ink]);
            end -= width + p.px(8.);
        }
        // Of a copy of its own, beside those in the project's folder; and
        // muted, a bell struck through.
        let room = p.px(if said.apart { 17. } else { 0. } + if said.muted { 17. } else { 0. });
        let ink = if rests { c.secondary } else { c.label };
        let x = match said.hue {
            Some(hue) if end - x - room > p.px(60.) => crate::app::new_tab::mark(p, x, upper, hue, theme),
            _ => x,
        };
        let beside = said.elsewhere.filter(|_| !told);
        let width = end - x - room;
        let width = beside.map_or(width, |words| self.beside_words(words, (Style::Tab, said.name, said.shared), width, taken));
        let mut after = self.name_marks(said.name, said.shared, Rect { x, width, ..upper }, Style::Tab, ink, p);
        if said.apart {
            p.sized(Rect { x: after + p.px(4.), width: p.px(13.), ..upper }, Icon::Branch, 11., c.tertiary);
            after += p.px(17.);
        }
        if said.muted {
            p.sized(Rect { x: after + p.px(4.), width: p.px(13.), ..upper }, Icon::Muted, 11., c.tertiary);
            after += p.px(17.);
        }
        let from = after + p.px(6.);
        if let Some(words) = beside.filter(|_| end - from >= p.px(26.)) {
            p.text(Rect { x: from, width: end - from, ..upper }, words, Style::Note, Align::Start, c.tertiary);
        }
    }

    /// What Git waits on in a workspace's folder, as its row says it.
    fn held_in(&self, workspace: &str) -> Option<(&str, usize)> {
        self.held.as_ref().filter(|(id, ..)| id == workspace).map(|(_, word, ink)| (word.as_str(), *ink))
    }

    /// Says in its row what Git waits on in a workspace, or in none any
    /// more: whether that changes what shows.
    pub fn hold(&mut self, held: Option<(String, String, usize)>) -> bool {
        let changes = self.held != held;
        self.held = held;
        self.measured &= !changes;
        changes
    }

    /// The agents at work in a workspace, by name.
    pub fn working_in(&self, workspace: &str) -> Vec<String> {
        let Some(ws) = self.projects.workspaces.iter().find(|ws| ws.id == workspace) else { return vec![] };
        let all = ws.terminals.iter().flat_map(|&id| std::iter::once(id).chain(self.helpers_of(id)));
        all.filter(|&id| matches!(self.state(id), State::Working | State::Waiting)).map(|id| self.worker(id)).collect()
    }

    /// The agents at work in a folder, each by its name and whether it waits
    /// for you: those of every workspace that works in it with who helps
    /// them, and those that are on their way there.
    pub fn at_work_in(&self, folder: &str) -> Vec<(String, bool)> {
        let mut seen = HashSet::new();
        let open = self.projects.workspaces.iter().filter(|ws| ws.folder == folder).flat_map(|ws| &ws.terminals);
        let all = open.flat_map(|&id| std::iter::once(id).chain(self.helpers_of(id))).filter(|id| seen.insert(*id));
        let at_work = all.filter_map(|id| match self.state(id) {
            State::Working => Some((self.worker(id), false)),
            State::Waiting => Some((self.worker(id), true)),
            _ => None,
        });
        let coming = self.starting.iter().filter(|row| row.failed.is_none() && row.folder == folder && !row.agent.is_empty()).map(|row| &row.agent);
        let landed = self.landed.iter().filter(|one| one.folder == folder && self.says_nothing_yet(one)).map(|one| &one.agent);
        at_work.chain(coming.chain(landed).map(|agent| (agent.clone(), false))).collect()
    }

    /// Whether an agent that was just started has not said yet what it does.
    /// Until the list has its Terminal, the row of its start stands for it.
    pub fn says_nothing_yet(&self, one: &starts::Landed) -> bool {
        self.projects.workspace(one.terminal).is_some() && self.state(one.terminal) == State::Quiet
    }

    /// The agent in a Terminal by its own name, not by its tab's.
    fn worker(&self, id: u32) -> String {
        self.agent_named(id).map_or_else(|| self.name(id).into_owned(), str::to_owned)
    }

    /// Where the name of a workspace of the computer in front stands.
    pub(super) fn row_name(&self, id: &str) -> Option<Rect> {
        self.name_in(|kind, entry| matches!(kind, Kind::Entry(..) | Kind::Temp(..)) && entry.workspace == id)
    }

    /// And that of an agent's row.
    pub(super) fn agent_name(&self, id: u32) -> Option<Rect> {
        self.name_in(|kind, entry| matches!(kind, Kind::Agent(_, _, at) if entry.agents[at].terminal == id))
    }

    fn name_in(&self, wanted: impl Fn(Kind, &Entry) -> bool) -> Option<Rect> {
        let place = self.list.places.iter().find(|place| self.list.entry(place.kind).is_some_and(|(group, entry)| group.name == self.list.active && wanted(place.kind, entry)))?;
        let x = place.rect.x + self.px(WORDS - 5.);
        // A temp project's name stands in the line of its tile.
        let (top, height) = match place.kind {
            Kind::Temp(..) => (5., 22.),
            _ if place.rect.height > self.px(40.) => (3., 20.),
            _ => (5., 20.),
        };
        Some(Rect { x, y: place.rect.y + self.px(top), width: place.rect.x + place.rect.width - self.px(8.) - x, height: self.px(height) })
    }

    fn fixed_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        let mut p = Paint { marks, scale: self.scale };
        for (r, action) in self.fixed() {
            // Lit under the pointer, and while the menu it opened is open.
            let over = crate::app::look::lit(r, self.pointer.is_some_and(|(x, y)| r.contains(x, y)));
            let quiet = if over { c.label } else { c.secondary };
            let lead = Rect { x: r.x + p.px(10.), width: p.px(16.), ..r };
            let text = Rect { x: r.x + p.px(36.), width: r.width - p.px(46.), ..r };
            if action == Action::Filter {
                self.filter_marks(r, over, theme, &mut p);
                continue;
            }
            if action == Action::Bell {
                super::foot_row::draw(&mut p, r, Button::Bell, over, self.bell_count(), theme);
                continue;
            }
            if self.named_marks(r, &action, over, theme, &mut p) {
                continue;
            }
            if self.chosen_marks(r, &action, over, theme, &mut p) || self.others_marks(r, &action, over, theme, &mut p) {
                continue;
            }
            if action == Action::New && self.new_work_lit() {
                p.fill(r, 9., c.focus);
            } else if over {
                p.fill(r, if r.width == r.height { 8. } else { 9. }, c.hover);
            }
            match action {
                Action::Hide => p.icon(r, Icon::Sidebar, quiet),
                Action::New | Action::Search => {
                    use crate::app::menus::Command;
                    let (icon, label, command) = if action == Action::New {
                        (Icon::Plus, "New Work", Command::NewWorkspace)
                    } else {
                        (Icon::Search, "Search", Command::GoToTerminal)
                    };
                    p.icon(lead, icon, c.secondary);
                    p.text(text, label, Style::Title, Align::Start, c.label);
                    p.text(text, &crate::app::shortcuts::label(command), Style::Message, Align::End, c.tertiary);
                }
                Action::Notice => {
                    let Some((icon, says, notice)) = self.notice() else { continue };
                    // What is new is a row as the others are; an update,
                    // or what went wrong, stands out in its colour.
                    if notice == Notice::News {
                        p.icon(lead, icon, c.secondary);
                        p.text(text, &says, Style::Title, Align::Start, c.label);
                        continue;
                    }
                    let failed = icon == Icon::Problem;
                    let ink = if failed { c.status[4] } else { theme.accent() };
                    p.fill(r, 9., tint(ink, if over { 0x38 } else { 0x22 }));
                    p.icon(lead, icon, ink);
                    p.text(text, &says, Style::Title, Align::Start, c.label);
                }
                _ => {}
            }
        }
    }

    /// The texts the list has to know the width of.
    pub(super) fn list_texts(&self) -> impl Iterator<Item = (Style, &str)> {
        self.list.groups.iter().flat_map(|group| {
            let names = group.rows.iter().flat_map(|row| {
                let helpers = row.helpers.iter().flat_map(|helper| [(Style::Helper, helper.name.as_str()), (Style::Note, helper.line.as_str())]);
                let agents = row.agents.iter().flat_map(|agent| [(Style::Tab, agent.name.as_str()), (Style::Age, agent.age.as_str())]);
                let style = if row.own { Style::Name } else { Style::Tab };
                [(style, row.name.as_str()), (Style::Name, row.project.as_str()), (Style::Age, row.age.as_str())].into_iter().chain(agents).chain(helpers)
            });
            let bands = group.bands.iter().map(|band| (Style::Name, band.name.as_str()));
            std::iter::once((Style::Section, group.title())).chain(bands).chain(names)
        }).chain(self.held.iter().map(|(_, word, _)| (Style::Note, word.as_str()))).chain(temp::TEXTS).chain(tidy::TEXTS).chain(windowed::TEXTS)
    }

    /// Whether an arc turns in the list. One that nobody sees, scrolled away
    /// or on a computer that is folded, is not worth a frame.
    pub(super) fn list_turns(&self) -> bool {
        let (top, bottom) = (self.list_top(), self.list_bottom());
        let seen = self.list.places.iter().filter(|place| place.rect.y < bottom && place.rect.y + place.rect.height > top);
        let mut works = seen.filter_map(|place| {
            if let Kind::Band(..) = place.kind {
                return self.band_state(place.kind);
            }
            let (group, entry) = self.list.entry(place.kind)?;
            match place.kind {
                Kind::Helper(_, _, at) => entry.helpers.get(at).map(|helper| helper.state),
                Kind::Agent(_, _, at) => entry.agents.get(at).map(|agent| agent.state),
                Kind::Project(_, first) => self.list.away(&group.name, &entry.root).then(|| group.sum(first).state),
                Kind::Sign(..) | Kind::Shelf(..) | Kind::Archived(..) | Kind::Quick(..) | Kind::TempMore(..) | Kind::TempClose(..) => None,
                _ => (!entry.spreads()).then_some(entry.state),
            }
        });
        self.listed()
            && (works.any(|state| matches!(state, State::Working | State::Waking)) || self.notice().is_some_and(|(icon, ..)| matches!(icon, Icon::Spinner(_))) || matches!(self.others(), Some(crate::app::computers::Others::Going(..))))
    }

    pub(super) fn describe_list(&self, out: &mut String) {
        let _ = writeln!(out, "active-computer {} 0 0 0 0", self.list.active);
        if !self.listed() {
            return;
        }
        let word = |text: &str| text.replace(char::is_whitespace, "_");
        self.describe_windowed(out);
        for (rect, action) in self.fixed() {
            let (name, text) = match action {
                Action::Hide => ("sidebar", Cow::Borrowed("")),
                Action::New => ("new-workspace", "New Work".into()),
                Action::Search => ("search", "Search".into()),
                Action::Computers => ("computers", self.computer_words().into()),
                Action::Settings => ("settings", "Settings".into()),
                Action::Bell => ("bell", format!("Notifications {}", self.bell_count()).into()),
                ref named if let Some(page) = super::named::Page::of(named) => {
                    let (words, tone) = &self.named.words[page as usize];
                    let lit = if self.named.open == Some(page) { " lit" } else { "" };
                    let tone = match tone {
                        super::named::Tone::Waits => " waiting",
                        super::named::Tone::Failed => " failed",
                        super::named::Tone::Plain => "",
                    };
                    let said = if words.is_empty() { String::new() } else { format!(" | {words}{tone}") };
                    (page.word(), format!("{}{lit}{said}", page.name()).into())
                }
                ref chosen if let Some((name, said)) = self.chosen_words(chosen) => (name, said.into()),
                ref others if let Some((name, said)) = self.others_said(others) => (name, said.into()),
                Action::Notice => ("notice", self.notice().map(|(_, text, _)| text).unwrap_or_default()),
                _ => continue,
            };
            let _ = writeln!(out, "button {name} {rect} {text}");
            if action == Action::New && self.new_work_lit() {
                let _ = writeln!(out, "new-workspace-lit sidebar {rect}");
            }
        }
        for place in &self.list.places {
            let rect = place.rect;
            match place.kind {
                Kind::Computer(at) => {
                    let group = &self.list.groups[at];
                    let _ = writeln!(out, "computer {} {rect} {} {}", group.name, group.status, group.title());
                }
                // What the "+" does with the modifier held, where its
                // computer opens temp projects, and whether it shows that.
                Kind::Start(at) => {
                    let temp = if self.temp_sign(at) { " temp-sign" } else if self.list.groups[at].temps { " temp" } else { "" };
                    let _ = writeln!(out, "computer-new {} {rect}{temp}", self.list.groups[at].name);
                }
                Kind::Temp(..) => self.describe_temp(place, out),
                Kind::Band(..) | Kind::BandSign(..) => self.describe_band(place, out),
                Kind::TempMore(..) => {
                    let _ = writeln!(out, "temp-more {rect}");
                }
                Kind::TempClose(..) => {
                    let _ = writeln!(out, "temp-close {rect}");
                }
                Kind::Task(_, task) => {
                    let Some(task) = self.tasks.get(task) else { continue };
                    let failed = if task.failed { " failed" } else { "" };
                    let _ = writeln!(out, "task {} {rect} {} | {} | {}{failed}", task.id, task.name, task.count, task.last);
                }
                Kind::Folder(at) => {
                    let _ = writeln!(out, "open-folder {} {rect}", self.list.groups[at].name);
                }
                Kind::Project(..) if self.list.entry(place.kind).is_some_and(|(_, entry)| !entry.own) => {
                    let Some((group, entry)) = self.list.entry(place.kind) else { continue };
                    let _ = writeln!(out, "project {}.{} {rect}", group.name, word(&entry.project));
                }
                Kind::Project(..) | Kind::Entry(..) => {
                    let Some((group, entry)) = self.list.entry(place.kind) else { continue };
                    if let Some(id) = entry.start {
                        let _ = writeln!(out, "starting {}.{id} {rect} {} {} | {}", group.name, entry.state.word(), entry.name, entry.line);
                        continue;
                    }
                    // In front is the workspace of what the Main area shows,
                    // whichever row of it is lit.
                    let front = if group.name == self.list.active && self.holds_front(entry) { "front" } else { "back" };
                    let (name, state, terminal) = (word(&entry.name), entry.state.word(), entry.terminal.unwrap_or(0));
                    let _ = writeln!(out, "workspace {}.{name} {rect} {state} {front} {terminal} {} | {}", group.name, word(&entry.aside), entry.line);
                    if let Some((held, _)) = self.held_in(&entry.workspace) {
                        let _ = writeln!(out, "workspace-held {}.{name} {rect} {held}", group.name);
                    }
                }
                Kind::Add(..) => {
                    let Some((group, entry)) = self.list.entry(place.kind) else { continue };
                    let _ = writeln!(out, "project-new {}.{} {rect}", group.name, word(&entry.project));
                }
                Kind::Gear(..) => {
                    let Some((group, entry)) = self.list.entry(place.kind) else { continue };
                    let _ = writeln!(out, "project-settings {}.{} {rect}", group.name, word(&entry.project));
                }
                Kind::Sign(_, first) => {
                    let Some((group, entry)) = self.list.entry(place.kind) else { continue };
                    let _ = writeln!(out, "project-sign {}.{} {rect} {}", group.name, word(&entry.project), group.sum(first).state.word());
                }
                Kind::Fold(_, first) => {
                    let Some((group, entry)) = self.list.entry(place.kind) else { continue };
                    let (sum, how) = (group.sum(first), if self.list.away(&group.name, &entry.root) { "folded" } else { "open" });
                    let _ = writeln!(out, "fold {}.{} {rect} {how} {} {}", group.name, word(&entry.project), sum.agents, sum.state.word());
                }
                Kind::Agent(_, _, at) => {
                    let Some((group, entry)) = self.list.entry(place.kind) else { continue };
                    let Some(agent) = entry.agents.get(at) else { continue };
                    let front = if self.in_front(place.kind) { "front" } else { "back" };
                    let age = if agent.age.is_empty() { "-" } else { &agent.age };
                    let _ = writeln!(out, "agent {}.{} {rect} {} {front} {age} {} | {}", group.name, agent.terminal, agent.state.word(), agent.name, agent.line);
                }
                Kind::Helper(_, _, at) => {
                    let Some((group, entry)) = self.list.entry(place.kind) else { continue };
                    let Some(helper) = entry.helpers.get(at) else { continue };
                    let _ = writeln!(out, "helper {}.{} {rect} {} {} | {}", group.name, helper.terminal, helper.state.word(), helper.name, helper.line);
                }
                // Told by what tidies the list.
                Kind::Shelf(..) | Kind::Quick(..) => {}
                Kind::Archived(group, count) => {
                    let Some(g) = self.list.groups.get(group) else { continue };
                    let _ = writeln!(out, "list-archived {} {rect} {}", g.name, self.archived_words(group, count));
                }
                Kind::Nothing(group) => {
                    let Some(g) = self.list.groups.get(group) else { continue };
                    let _ = writeln!(out, "list-nothing {} {rect} {}", g.name, self.list.seeing.filter.nothing());
                }
                Kind::ShowAll(_) => {
                    let _ = writeln!(out, "button list-show-all {rect} {}", tidy::SHOW_ALL);
                }
            }
        }
        self.describe_tidy(out);
        self.describe_grip(out);
    }
}

/// What the line above the foot is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    Word,
    Again,
    Update,
    News,
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn listing(rows: &[(&str, &str, &str, &str, &[u32])]) -> Bar {
        let mut bar = Bar::new(Default::default());
        for &(project, folder, name, branch, terminals) in rows {
            let own = format!("/code/{project}");
            bar.projects.workspaces.push(Workspace {
                id: format!("id-{name}"),
                added: bar.projects.workspaces.len(),
                root: own.clone(),
                project: project.into(),
                shared_prefix: 0,
                folder: if folder.is_empty() { own } else { folder.into() },
                name: name.into(),
                branch: branch.into(),
                git: !branch.is_empty(),
                own: true,
                deletable: false,
                terminals: terminals.to_vec(),
                setup: None,
                temp: false,
                keep_in: None,
                checkout: None,
                named: false,
                repositories: vec![],
            });
            bar.sidebar.rows.extend(terminals.iter().map(|&id| Node::Terminal(id)));
        }
        bar.projects.index();
        bar.projects.ready = true;
        bar
    }

    /// The branch at the end of a row is for work in a folder of its own: work
    /// that goes on in the project's own folder has none.
    #[test]
    fn only_work_in_a_folder_of_its_own_has_the_sign_of_one() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[]), ("orbit", "", "Fix the list", "main", &[1]), ("orbit", "/ws/flaky", "Flaky test", "ms/flaky", &[2])]);
        agent(&mut bar, 1, "idle", "Looks right");
        agent(&mut bar, 2, "idle", "Looks right");
        shown(&mut bar);
        let theme = Theme::named("dark").unwrap();
        let mut marks = Vec::new();
        bar.list_marks(&theme, &mut marks);
        let signed = |row: usize| {
            let r = bar.list.places.iter().find(|place| place.kind == Kind::Entry(0, row)).unwrap().rect;
            marks.iter().any(|mark| matches!(mark, Mark::Icon { icon: Icon::Branch, y, .. } if (r.y..r.y + r.height).contains(y)))
        };
        assert_eq!([signed(1), signed(2)], [false, true]);
    }

    #[test]
    fn a_question_snoozed_counts_on_the_dock_and_stands_under_needs_you_and_an_answer_put_away_does_not() {
        use crate::notifications::Kind as Rings;
        use crate::rows::{Mark as Placed, Put, Row, Told, Why};
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 3])]);
        agent(&mut bar, 1, "done", "Finished");
        agent(&mut bar, 3, "blocked", "Allow edit?");
        bar.sidebar.unseen = vec![1, 3];
        let snoozed = Placed { put: Put::Snoozed(crate::core::seconds() + 3600), at: 100, why: Why::Person };
        let done = Placed { put: Put::Done, at: 100, why: Why::Person };
        bar.sidebar.list = Told { marks: vec![(Row::Terminal(1), done), (Row::Terminal(3), snoozed)], ..Told::default() };
        // Under All, both stand among those put away.
        assert!(!names(&mut bar).iter().any(|name| name == "agent 1" || name == "agent 3"));
        // The Dock counts the question, not the answer put away; the
        // person's Done would leave the question in sight.
        assert_eq!(bar.unseen_kinds().collect::<Vec<_>>(), [(Rings::Asks, false)]);
        assert!(bar.asks("local", &Row::Terminal(3)) && !bar.asks("local", &Row::Terminal(1)));
        // Under Needs You the question stands where it stands.
        bar.list.seeing.filter = Filter::NeedsYou;
        let names = names(&mut bar);
        assert!(names.contains(&"agent 3".to_owned()) && !names.contains(&"agent 1".to_owned()), "{names:?}");
    }

    #[test]
    fn an_agent_just_started_counts_as_at_work_in_its_folder_until_it_says_itself_what_it_does() {
        let mut bar = listing(&[("orbit", "/code/orbit", "orbit", "main", &[1]), ("orbit", "/code/orbit", "Fix the scroll", "main", &[2, 3]), ("orbit", "/code/.trees/skip", "Skip", "ms/skip", &[4])]);
        let at_work = |bar: &Bar| bar.at_work_in("/code/orbit");
        let named = |name: &str, waits: bool| (name.to_owned(), waits);
        let landed = |terminal: u32, folder: &str| starts::Landed { terminal, folder: folder.into(), agent: "Codex".into() };
        assert_eq!(at_work(&bar), []);
        // Three started one after the other are three before any of them
        // says a word; one in another folder is none of them.
        bar.landed = vec![landed(1, "/code/orbit"), landed(2, "/code/orbit"), landed(3, "/code/orbit"), landed(4, "/code/.trees/skip")];
        assert_eq!(at_work(&bar), vec![named("Codex", false); 3]);
        // Each says so itself from then on, and is counted once; one that
        // is done is not at work, nor one the list does not have yet: the
        // row of its start stands for it.
        agent(&mut bar, 1, "working", "");
        agent(&mut bar, 2, "blocked", "Allow edit?");
        assert_eq!((at_work(&bar).len(), at_work(&bar).iter().filter(|(_, waits)| *waits).count()), (3, 1));
        agent(&mut bar, 1, "done", "Done");
        bar.sidebar.unseen = vec![1];
        bar.landed.push(landed(9, "/code/orbit"));
        assert_eq!((at_work(&bar).len(), bar.says_nothing_yet(&bar.landed[0]), bar.says_nothing_yet(&bar.landed[2])), (2, false, true));
    }

    #[test]
    fn the_folder_a_shell_starts_in_is_home_with_its_tile_wherever_its_project_is_named() {
        let mut bar = listing(&[("someone", "", "someone", "", &[1]), ("someone", "/code/someone/notes", "Notes for later", "", &[2])]);
        bar.home = "/code/someone".into();
        bar.starting.push(starts::Row { id: 7, root: "/code/someone".into(), project: "someone".into(), name: "Write it down".into(), folder: String::new(), agent: String::new(), failed: None });
        let entries = bar.entries();
        let of = |name: &str| entries.iter().find(|entry| entry.name == name).map(|entry| (entry.letters.as_str(), entry.aside.as_str()));
        assert_eq!(of("Home"), Some(("~", "")));
        assert_eq!(of("Notes for later"), Some(("~", "Home")));
        assert_eq!(of("Write it down"), Some(("~", "Home")));
        assert_eq!((bar.called("/code/someone", "someone"), bar.tile("/code/someone", "someone").0), ("Home".into(), "~".into()));
        // Any other folder goes by its own name.
        assert_eq!((bar.called("/code/orbit", "orbit"), bar.tile("/code/orbit", "orbit").0), ("orbit".into(), letters("orbit")));
    }

    /// The computer names a repository whole; the row cuts a long name in
    /// its middle, as the button of Changes does, and keeps what runs there.
    #[test]
    fn the_setup_of_a_repository_with_a_long_name_leaves_room_for_what_runs() {
        let mut bar = listing(&[("web", "/code/web", "main", "", &[1])]);
        bar.projects.workspaces = crate::app::projects::told::rows("beside");
        let all = &mut bar.projects.workspaces[0].repositories;
        all[1].name = "customer-notifications-service".into();
        crate::app::projects::Repository::cut_names(all);
        bar.projects.workspaces[0].terminals = vec![1];
        bar.projects.index();
        for (said, line) in [
            ("Setting up customer-notifications-service: uv sync", "Setting up customer-…-service: uv sync"),
            ("Setup of customer-notifications-service failed", "Setup of customer-…-service failed"),
            ("Setting up web: pnpm install", "Setting up web: pnpm install"),
            ("Setting up the tests of customer-notifications-service", "Setting up the tests of customer-notifications-service"),
        ] {
            agent(&mut bar, 1, "working", said);
            assert_eq!(bar.says(1), line);
        }
    }

    pub(super) fn agent(bar: &mut Bar, id: u32, status: &str, message: &str) {
        let facts = Facts { id, status: status.into(), message: message.into(), app: "claude".into(), program: "claude".into(), ..Facts::default() };
        bar.facts.insert(id, facts);
    }

    /// As `agent`, of one that stands with sleep as its Core tells it.
    pub(super) fn sleeps(bar: &mut Bar, id: u32, sleep: u32, says: &str) {
        let (status, message) = if sleep == crate::asleep::NOT_WOKEN { ("error", says) } else { ("idle", crate::asleep::PRESS_RETURN) };
        agent(bar, id, status, message);
        let facts = bar.facts.get_mut(&id).unwrap();
        (facts.sleep, facts.sleep_says) = (sleep, says.to_owned());
    }

    /// What the list shows from its top down, as `describe` tells it: each
    /// row by its name, with its left edge, its height and the rest of it.
    pub(super) fn shown(bar: &mut Bar) -> Vec<(String, i32, i32, String)> {
        bar.lay_out((1280, 1200), 1.);
        bar.groups_changed("local", vec![Group::local()]);
        let row = |line: &str| -> Option<(String, i32, i32, String)> {
            let mut words = line.splitn(7, ' ');
            let kind = words.next().filter(|kind| ["workspace", "project", "agent", "helper"].contains(kind))?;
            let name = words.next()?.trim_start_matches("local.");
            let mut number = || words.next()?.parse::<i32>().ok();
            let (x, _, _, height) = (number()?, number()?, number()?, number()?);
            Some((format!("{kind} {name}"), x, height, words.next().unwrap_or_default().to_owned()))
        };
        bar.describe().lines().filter_map(row).collect()
    }

    pub(super) fn names(bar: &mut Bar) -> Vec<String> {
        shown(bar).into_iter().map(|(name, ..)| name).collect()
    }

    /// The middle of a row, a tile or a "+".
    pub(super) fn middle(bar: &Bar, what: &str) -> Option<(f64, f64)> {
        let scene = bar.describe();
        let line = scene.lines().find(|line| line.starts_with(&format!("{what} ")))?;
        let at: Vec<f64> = line.split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
        Some((at[0] + at[2] / 2., at[1] + at[3] / 2.))
    }

    /// Where a press on one goes.
    pub(super) fn press(bar: &Bar, what: &str) -> Option<Action> {
        let (x, y) = middle(bar, what)?;
        bar.list_action_at(x, y)
    }

    fn open(workspace: &str, terminal: Option<u32>) -> Option<Action> {
        Some(Action::Open { computer: "local".into(), workspace: format!("id-{workspace}"), terminal })
    }

    fn page(project: &str) -> Option<Action> {
        Some(Action::Add { computer: "local".into(), project: format!("/code/{project}") })
    }

    fn goes_to(terminal: u32) -> Option<Action> {
        Some(Action::Agent { computer: "local".into(), terminal })
    }

    #[test]
    fn every_agent_has_a_row_under_its_project_in_the_order_of_the_tabs_and_a_shell_has_none() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2, 3, 4, 6]), ("orbit", "/ws/flaky", "Flaky test", "ms/flaky-test", &[5])]);
        agent(&mut bar, 3, "working", "Running cargo test");
        agent(&mut bar, 1, "idle", "Looks right");
        agent(&mut bar, 5, "blocked", "Allow edit?");
        bar.facts.insert(2, Facts { id: 2, program: "zsh".into(), ..Facts::default() });
        // Opened to run an agent, it is there before that says a word.
        bar.facts.insert(4, Facts { id: 4, program: "codex".into(), ..Facts::default() });
        agent(&mut bar, 6, "working", "");
        bar.facts.get_mut(&6).unwrap().exited = Some(0);
        let rows = shown(&mut bar);
        let placed: Vec<_> = rows.iter().map(|(name, x, height, _)| (name.as_str(), *x, *height)).collect();
        // The project's own folder is its heading. One that says nothing
        // needs no second line.
        let under = [("agent 1", 10, 42), ("agent 3", 10, 42), ("agent 4", 10, 30), ("agent 6", 10, 42)];
        assert_eq!(placed[0], ("workspace orbit", 10, 32));
        assert_eq!(placed[1..5], under);
        assert_eq!(placed[5..], [("workspace Flaky_test", 10, 42)]);
        assert_eq!(rows[1].3, "quiet front - Claude Code | Looks right");
        assert_eq!(rows[3].3, "quiet back - Codex | ");
        assert_eq!(rows[4].3, "quiet back - Claude Code | Ended");
        // A bell is worth a row while it rings, whatever program rang it.
        bar.facts.insert(2, Facts { id: 2, program: "make".into(), status: "blocked".into(), inferred: true, ..Facts::default() });
        assert_eq!(names(&mut bar)[1..4], ["agent 1", "agent 2", "agent 3"]);
        // A chat is an agent before it has any name.
        bar.facts.insert(2, Facts { id: 2, program: "moonship".into(), conversation: true, ..Facts::default() });
        assert_eq!(names(&mut bar)[2], "agent 2");
    }

    /// Asleep an agent has one sign, without a colour: colour is for what
    /// works and for what needs the person.
    #[test]
    fn an_agent_asleep_keeps_its_row_with_its_last_words_and_has_a_moon_where_its_state_stands() {
        use crate::asleep::{ASLEEP, FOLDER_GONE, NOT_WOKEN, WAKING};
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2])]);
        agent(&mut bar, 2, "working", "Reading retry.rs");
        // The state's icon at the end of the first agent's row, and the ink
        // of its second line.
        let drawn = |bar: &mut Bar, theme: &str| {
            shown(bar);
            let theme = Theme::named(theme).unwrap();
            let line = bar.says(1);
            let (x, y) = middle(bar, "agent local.1").unwrap();
            let mut marks = vec![];
            bar.list_marks(&theme, &mut marks);
            let beside = |at: i32| (f64::from(at) - y).abs() < 24.;
            let icon = marks.iter().rev().find_map(|mark| match mark {
                Mark::Icon { icon, x: at, y, side, color } if f64::from(*at) > x && beside(*y) => Some((*icon, *at, *side, *color)),
                _ => None,
            });
            let ink = marks.iter().find_map(|mark| match mark {
                Mark::Label { text, color, y, .. } if *text == line && beside(*y) => Some(*color),
                _ => None,
            });
            (icon, ink.unwrap_or_else(|| panic!("no {line:?}")))
        };
        for theme in ["dark", "light"] {
            let c = Theme::named(theme).unwrap().chrome;
            agent(&mut bar, 1, "idle", "Fixed the login test");
            let rest = shown(&mut bar).remove(1);
            let (none, quiet) = drawn(&mut bar, theme);
            assert_eq!((none, quiet), (None, c.tertiary));
            sleeps(&mut bar, 1, ASLEEP, "Fixed the login test\nand the one beside it");
            let row = shown(&mut bar).remove(1);
            assert_eq!((&row.0, row.1, row.2), (&rest.0, rest.1, rest.2));
            assert_eq!((bar.state(1), row.3.as_str()), (State::Asleep, "asleep front - Claude Code | Asleep · Fixed the login test"));
            let (icon, ink) = drawn(&mut bar, theme);
            let (moon, at, side, color) = icon.unwrap();
            assert_eq!((moon, color, ink), (Icon::Moon, tint(c.secondary, 255), quiet));
            // On its way back it has the same place, and turns.
            sleeps(&mut bar, 1, WAKING, "");
            assert_eq!((bar.state(1), bar.says(1).as_str()), (State::Waking, "Waking…"));
            assert_eq!(drawn(&mut bar, theme).0, Some((Icon::Spinner(0), at, side, tint(c.secondary, 255))));
            assert!(bar.list_turns());
            // One that did not come back failed, and says why.
            sleeps(&mut bar, 1, NOT_WOKEN, FOLDER_GONE);
            assert_eq!((bar.state(1), bar.says(1).as_str()), (State::Failed, "It did not wake: Its folder is no longer there."));
            assert_eq!(bar.banner_words(1), "It did not wake: Its folder is no longer there.");
            assert_eq!(drawn(&mut bar, theme), (Some((Icon::Problem, at, side, tint(c.status[4], 255))), Theme::named(theme).unwrap().status_label("error")));
        }
        // One that said nothing sleeps without a word more.
        sleeps(&mut bar, 1, ASLEEP, "");
        assert_eq!(bar.says(1), "Asleep");
        // The spinner of the one that works is not the sleeper's.
        agent(&mut bar, 2, "idle", "Read");
        assert!(shown(&mut bar)[1].3.starts_with("asleep ") && !bar.list_turns());
    }

    #[test]
    fn an_answer_or_a_failure_nobody_looked_at_keeps_its_sign_while_its_agent_sleeps_and_then_gives_way_to_the_moon() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1])]);
        sleeps(&mut bar, 1, crate::asleep::ASLEEP, "Fixed the login test");
        bar.facts.get_mut(&1).unwrap().status = "done".into();
        bar.sidebar.unseen = vec![1];
        assert_eq!((bar.state(1), bar.says(1).as_str()), (State::Done, "Asleep · Fixed the login test"));
        assert!(Filter::NeedsYou.passes(bar.state(1), None, 0));
        bar.sidebar.unseen.clear();
        assert_eq!(bar.state(1), State::Asleep);
        assert!(!Filter::NeedsYou.passes(State::Asleep, None, 0) && !Filter::Working.passes(State::Asleep, None, 0));
        // So does a failure: its Core tells an error until somebody read it.
        let failed = |bar: &mut Bar, status: &str| {
            let facts = bar.facts.get_mut(&1).unwrap();
            (facts.status, facts.sleep_says) = (status.into(), "API Error: 529".into());
        };
        failed(&mut bar, "error");
        assert_eq!((bar.state(1), bar.says(1).as_str()), (State::Failed, "Asleep · API Error: 529"));
        assert!(Filter::NeedsYou.passes(bar.state(1), None, 0) && !bar.guessed(1));
        bar.looked = Some(1);
        assert_eq!(bar.state(1), State::Asleep);
        bar.looked = None;
        failed(&mut bar, "idle");
        assert_eq!((bar.state(1), bar.says(1).as_str()), (State::Asleep, "Asleep · API Error: 529"));
    }

    #[test]
    fn a_workspace_a_project_and_a_group_have_the_moon_only_where_every_agent_in_them_sleeps() {
        use crate::asleep::ASLEEP;
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1]), ("orbit", "/ws/flaky", "Flaky test", "ms/flaky-test", &[2, 3]), ("notes", "", "notes", "", &[4])]);
        bar.facts.insert(4, Facts { id: 4, program: "zsh".into(), ..Facts::default() });
        // A shell beside a sleeper, the last one used, does not speak for it.
        bar.facts.insert(3, Facts { id: 3, program: "zsh".into(), ..Facts::default() });
        bar.projects.remember(3);
        sleeps(&mut bar, 1, ASLEEP, "Looks right");
        sleeps(&mut bar, 2, ASLEEP, "Fixed the test");
        let told = |bar: &Bar| {
            let group = Group { name: "local".into(), status: "local".into(), rows: bar.entries(), ..Group::local() };
            let flaky = group.rows.iter().find(|row| row.name == "Flaky test").unwrap();
            (flaky.state, flaky.line.clone(), flaky.terminal, group.sum(0).state, group.sum(0).wants)
        };
        assert_eq!(told(&bar), (State::Asleep, "Asleep · Fixed the test".into(), Some(3), State::Asleep, None));
        // One at rest that is awake: nothing to tell, as before.
        agent(&mut bar, 3, "idle", "Ready");
        assert_eq!(told(&bar), (State::Quiet, "Ready".into(), Some(3), State::Quiet, None));
        // One at work speaks for the others; a question leads to who asks.
        agent(&mut bar, 3, "working", "Building");
        assert_eq!(told(&bar), (State::Working, "Building".into(), Some(3), State::Working, None));
        agent(&mut bar, 3, "blocked", "Which port?");
        let entry = bar.entries().iter().position(|row| row.name == "Flaky test").unwrap();
        assert_eq!(told(&bar), (State::Waiting, "Which port?".into(), Some(3), State::Waiting, Some((entry, Some(3)))));
        // A project without an agent has no moon.
        let rows = bar.entries();
        let notes = rows.iter().position(|row| row.name == "notes").unwrap();
        let group = Group { rows, ..Group::local() };
        assert_eq!(group.sum(notes).state, State::Quiet);
    }

    #[test]
    fn a_rows_buttons_take_the_end_of_its_line_from_its_pull_requests_mark() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1]), ("orbit", "/ws/flaky", "Flaky test", "ms/flaky-test", &[5])]);
        agent(&mut bar, 5, "working", "Reading");
        bar.pulls = crate::app::pull_marks::parse(r#"{"version":1,"pulls":[{"workspace":"id-Flaky test","number":128,"title":"Draw less","url":"https://github.com/team/orbit/pull/128","state":"open","checks":"failing"}]}"#).unwrap();
        shown(&mut bar);
        let theme = Theme::named("dark").unwrap();
        let (_, height) = middle(&bar, "workspace local.Flaky_test").unwrap();
        let drawn = |bar: &Bar| {
            let mut marks = vec![];
            bar.list_marks(&theme, &mut marks);
            let words = marks.iter().any(|mark| matches!(mark, Mark::Label { text, .. } if text == "#128"));
            let beside = |y: i32| (f64::from(y) - height).abs() < 20.;
            let buttons = marks.iter().filter(|mark| matches!(mark, Mark::Icon { icon: Icon::Clock | Icon::Check, y, .. } if beside(*y))).count();
            (words, buttons)
        };
        assert_eq!(drawn(&bar), (true, 0));
        // Under the pointer its buttons stand where the mark was.
        bar.pointer = middle(&bar, "workspace local.Flaky_test");
        assert_eq!(drawn(&bar), (false, 2));
    }

    /// With several repositories each has a pull request: the row shows the
    /// one that wants a look, and its tip tells of all under its name.
    #[test]
    fn a_row_shows_the_pull_request_that_wants_a_look_and_its_tip_tells_those_of_every_repository() {
        const WEB: &str = "00000000000000000000000000000003";
        const SERVER: &str = "00000000000000000000000000000004";
        let mut bar = listing(&[]);
        bar.projects.workspaces = crate::app::projects::told::rows("beside");
        bar.projects.index();
        let marks = |web: &str, server: &str| {
            let pull = |id: &str, number: u64, checks: &str| format!(r#"{{"workspace":"{id}","number":{number},"title":"Sign in once","url":"https://github.com/acme/x/pull/{number}","state":"open","checks":"{checks}"}}"#);
            crate::app::pull_marks::parse(&format!(r#"{{"version":1,"pulls":[{},{}]}}"#, pull(WEB, 12, web), pull(SERVER, 8, server))).unwrap()
        };
        let theme = Theme::named("dark").unwrap();
        let mut drawn = |web: &str, server: &str| {
            bar.pulls = marks(web, server);
            bar.pointer = None;
            shown(&mut bar);
            let mut marks = vec![];
            bar.list_marks(&theme, &mut marks);
            marks.iter().filter_map(|mark| if let Mark::Label { text, .. } = mark { text.starts_with('#').then(|| text.to_string()) } else { None }).collect::<Vec<_>>()
        };
        assert_eq!(drawn("passing", "failing"), ["#8"]);
        assert_eq!(drawn("running", "passing"), ["#12"]);
        // Of two that stand alike the project's own first.
        assert_eq!(drawn("passing", "passing"), ["#12"]);
        assert_eq!(drawn("passing", "failing"), ["#8"]);
        bar.pointer = middle(&bar, "workspace local.ms/fix");
        assert_eq!(bar.tip().and_then(|tip| tip.lines().last().map(str::to_owned)).as_deref(), Some("web #12 Checks passed · server #8 Checks failing"));
        // The menus' Pull Request is that of the one chosen in Changes.
        let ws = bar.projects.row_of(SERVER).unwrap();
        assert_eq!([Some(WEB), Some(SERVER), None].map(|chosen| bar.pull_to_show(ws, chosen).1), [12, 8, 8]);
    }

    /// Sixty projects, each with a shell, in a window that shows fewer.
    fn long_list() -> Bar {
        let rows: Vec<(String, [u32; 1])> = (1..=60).map(|n| (format!("p{n}"), [n])).collect();
        let rows: Vec<(&str, &str, &str, &str, &[u32])> = rows.iter().map(|(name, id)| (name.as_str(), "", name.as_str(), "main", &id[..])).collect();
        listing(&rows)
    }

    /// A list that goes on fades out at that end of its box, from all of the
    /// window's colour at the end itself to nothing, whatever stands beyond
    /// it, and no line is drawn there. An end it does not go on past has
    /// neither.
    #[test]
    fn a_list_that_goes_on_fades_out_at_its_ends_and_no_line_cuts_it() {
        let theme = Theme::named("dark").unwrap();
        let mut bar = long_list();
        for (used, unread) in [([false, false], false), ([true, true], false), ([true, true], true)] {
            (bar.named.used, bar.list.unread) = (used, unread);
            shown(&mut bar);
            let (top, bottom, fade) = (bar.list_top(), bar.list_bottom(), bar.fade());
            assert!(fade >= 20);
            for scroll in [0., bar.list.most / 2., bar.list.most] {
                bar.list.scroll = scroll;
                bar.lay_out_list();
                let mut marks = vec![];
                bar.list_marks(&theme, &mut marks);
                let lines = marks.iter().filter_map(|mark| if let Mark::Rect { y, width, height: 1 | 2, color, .. } = mark { (i32::from(*width) > bar.side() / 2).then_some((*y, *color)) } else { None });
                let long: Vec<(i32, [u8; 4])> = lines.collect();
                assert!(long.iter().all(|(_, ink)| ink[..3] == theme.chrome.window[..]), "{used:?} {unread} {scroll}: {long:?}");
                let end = |rows: Vec<i32>, goes_on: bool| {
                    let inks: Vec<u8> = rows.iter().filter_map(|row| long.iter().find(|(y, _)| y == row)).map(|(_, ink)| ink[3]).collect();
                    assert_eq!(inks.len(), if goes_on { rows.len() } else { 0 }, "{used:?} {unread} {scroll}");
                    assert!(!goes_on || inks[0] >= 250 && inks[inks.len() - 1] <= 5 && inks.windows(2).all(|two| two[0] >= two[1]), "{inks:?}");
                };
                end((top..top + fade).collect(), scroll > 0.);
                end((bottom - fade..bottom).rev().collect(), scroll < bar.list.most);
            }
        }
    }

    /// The row gone to stands clear of where the list fades out.
    #[test]
    fn a_row_brought_into_sight_is_not_under_the_fade() {
        let mut bar = long_list();
        shown(&mut bar);
        assert!(bar.list.most > 1000.);
        for id in [30, 31, 45, 44, 10, 60, 1] {
            bar.look_at(id);
            shown(&mut bar);
            let row = bar.list.places.iter().find(|place| bar.in_front(place.kind)).unwrap().rect;
            let (above, below) = bar.list.goes_on();
            let clear = |goes_on: bool| if goes_on { bar.fade() } else { 0 };
            assert!(row.y >= bar.list_top() + clear(above) && row.y + row.height <= bar.list_bottom() - clear(below), "{id}: {row:?}");
        }
    }

    #[test]
    fn a_task_goes_by_its_own_name_and_names_its_agents_only_where_it_has_several() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[]), ("orbit", "/ws/flaky", "Flaky test", "ms/flaky-test", &[1, 2]), ("orbit", "/ws/plain", "Plain", "ms/plain", &[])]);
        agent(&mut bar, 1, "working", "Reading retry.rs");
        assert_eq!(names(&mut bar), ["workspace orbit", "workspace Flaky_test", "workspace Plain"]);
        let mut layout = crate::layout::Layout::default();
        layout.add(1);
        layout.add(2);
        layout.add_helper(3, 1);
        bar.sidebar.helpers = layout.sidebar().helpers;
        agent(&mut bar, 3, "working", "Second opinion");
        let rows = |bar: &mut Bar| shown(bar).into_iter().map(|(name, x, height, _)| (name, x, height)).collect::<Vec<_>>();
        let row = |name: &str, x, height| (name.to_owned(), x, height);
        assert_eq!(rows(&mut bar)[1..3], [row("workspace Flaky_test", 10, 42), row("helper 3", 28, 26)]);
        // With a second agent its name is a line of its own, and each agent
        // stands under it, a Helper under the one that opened it.
        agent(&mut bar, 2, "idle", "Found it");
        let under = [row("workspace Flaky_test", 10, 30), row("agent 1", 28, 42), row("helper 3", 46, 26), row("agent 2", 28, 42), row("workspace Plain", 10, 30)];
        assert_eq!(rows(&mut bar)[1..], under);
    }

    #[test]
    fn a_press_on_a_row_goes_to_its_agent_and_one_on_a_projects_name_to_its_page() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2, 3]), ("orbit", "/ws/flaky", "Flaky test", "ms/flaky-test", &[4]), ("orbit", "/ws/plain", "Plain", "ms/plain", &[])]);
        agent(&mut bar, 1, "working", "Running cargo test");
        agent(&mut bar, 2, "blocked", "Allow edit?");
        bar.facts.insert(3, Facts { id: 3, program: "zsh".into(), ..Facts::default() });
        agent(&mut bar, 4, "done", "Pushed");
        bar.look_at(3);
        shown(&mut bar);
        assert_eq!(press(&bar, "agent local.2"), goes_to(2));
        assert_eq!(press(&bar, "workspace local.Flaky_test"), open("Flaky test", Some(4)));
        // Its name and its "+" do the same; back to where the user was in
        // it goes the number of the keys.
        assert_eq!(press(&bar, "workspace local.orbit"), page("orbit"));
        assert_eq!(press(&bar, "project-new local.orbit"), page("orbit"));
        assert_eq!(bar.row_action(0), open("orbit", Some(3)));
        // Nothing is open in this one: it is told so, and nothing is opened
        // for it here.
        assert_eq!(press(&bar, "workspace local.Plain"), open("Plain", None));
        // Its row is lit for the agent in front, and the heading for a shell
        // of the project, which has no row.
        let lit = |bar: &Bar| bar.list.places.iter().filter(|place| bar.in_front(place.kind)).map(|place| place.kind).collect::<Vec<_>>();
        bar.look_at(2);
        shown(&mut bar);
        assert_eq!(lit(&bar), [Kind::Agent(0, 0, 1)]);
        bar.look_at(3);
        shown(&mut bar);
        assert_eq!(lit(&bar), [Kind::Project(0, 0), Kind::Fold(0, 0), Kind::Add(0, 0), Kind::Gear(0, 0)]);
        bar.look_at(4);
        shown(&mut bar);
        assert_eq!(lit(&bar), [Kind::Entry(0, 1)]);
    }

    #[test]
    fn a_folded_project_tells_how_many_are_under_it_and_its_sign_goes_to_the_one_that_wants_the_user() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2]), ("orbit", "/ws/flaky", "Flaky test", "ms/flaky-test", &[3]), ("notes", "", "notes", "", &[])]);
        agent(&mut bar, 1, "working", "Running cargo test");
        agent(&mut bar, 2, "idle", "Looks right");
        agent(&mut bar, 3, "blocked", "Allow edit?");
        shown(&mut bar);
        // There is nothing to fold where nothing is under the heading.
        assert_eq!(press(&bar, "fold local.notes"), None);
        assert_eq!(bar.heading_folds("local", "/code/orbit"), Some(false));
        assert_eq!(bar.heading_folds("local", "/code/notes"), None);
        // Open, each one under it has its own sign and its own row.
        assert_eq!(press(&bar, "project-sign local.orbit"), None);
        let Some(Action::Fold { computer, project }) = press(&bar, "fold local.orbit") else { panic!() };
        bar.fold_project(&computer, &project);
        assert_eq!(names(&mut bar), ["workspace orbit", "workspace notes"]);
        assert!(bar.describe().lines().any(|line| line.starts_with("fold local.orbit ") && line.ends_with(" folded 3 waiting")));
        assert_eq!(press(&bar, "project-sign local.orbit"), goes_to(3));
        assert_eq!(press(&bar, "workspace local.orbit"), page("orbit"));
        let (x, y) = middle(&bar, "project-sign local.orbit").unwrap();
        assert_eq!(bar.list_tip(x, y).as_deref(), Some("Go to Flaky test · Allow edit?"));
        assert_eq!(bar.heading_at(x, y).map(|heading| heading.root).as_deref(), Some("/code/orbit"));
        // It is drawn once, where it is pressed, with the pointer on the row
        // and without: what comes in under the pointer stands beside it.
        let signs = |bar: &Bar| {
            let marks = bar.marks(&Theme::named("dark").unwrap());
            marks.iter().filter_map(|mark| if let Mark::Icon { icon: Icon::Question, x, .. } = mark { Some(*x) } else { None }).collect::<Vec<_>>()
        };
        let still = signs(&bar);
        assert_eq!(still.len(), 1);
        for what in ["workspace local.orbit", "project-sign local.orbit", "project-new local.orbit"] {
            bar.pointer = middle(&bar, what);
            assert_eq!(signs(&bar), still, "{what}");
        }
        bar.pointer = None;
        let across = |what: &str| told_at(&bar.describe(), &format!("{what} local.orbit ")).map(|(_, r)| (r.x, r.x + r.width)).unwrap();
        let (sign, plus, gear) = (across("project-sign"), across("project-new"), across("project-settings"));
        assert!(gear.1 <= plus.0 && plus.1 <= sign.0, "{gear:?} {plus:?} {sign:?}");
        // Whatever is in front there lights the heading, and the numbers of
        // the keys stay as they were.
        bar.look_at(3);
        shown(&mut bar);
        assert!(bar.list.places.iter().any(|place| place.kind == Kind::Project(0, 0) && bar.in_front(place.kind)));
        assert_eq!(bar.row_action(1), open("Flaky test", Some(3)));
        // With nobody waiting there is nobody to go to: one at work turns,
        // and is no button.
        agent(&mut bar, 3, "idle", "Done");
        bar.projects.remember(2);
        shown(&mut bar);
        assert_eq!(press(&bar, "project-sign local.orbit"), None);
        assert_eq!(press(&bar, "workspace local.orbit"), page("orbit"));
        assert_eq!(bar.row_action(0), open("orbit", Some(2)));
        // An answer nobody read is gone to as a question is.
        agent(&mut bar, 1, "idle", "Built");
        agent(&mut bar, 2, "done", "Looks right");
        bar.sidebar.unseen.push(2);
        shown(&mut bar);
        assert_eq!(press(&bar, "project-sign local.orbit"), goes_to(2));
        // So is new work that was not made. While it is made, it asks
        // nothing, whoever has an answer beside it.
        let start = |failed: Option<&str>| starts::Row { id: 7, root: "/code/orbit".into(), project: "orbit".into(), name: "Write it down".into(), folder: String::new(), agent: String::new(), failed: failed.map(str::to_owned) };
        bar.starting = vec![start(None)];
        shown(&mut bar);
        assert_eq!(press(&bar, "project-sign local.orbit"), None);
        bar.starting = vec![start(Some("The disk is full."))];
        shown(&mut bar);
        assert_eq!(press(&bar, "project-sign local.orbit"), Some(Action::Starting(7)));
        bar.starting.clear();
        // A project that is gone is not kept folded; one on a computer that
        // is away is.
        bar.list.away.extend([("local".into(), "/code/gone".into()), ("studio".into(), "/code/ingest".into())]);
        bar.fold_project("local", "/code/notes");
        let mut folded: Vec<_> = bar.list.away.iter().map(|(_, project)| project.as_str()).collect();
        folded.sort_unstable();
        assert_eq!(folded, ["/code/ingest", "/code/notes", "/code/orbit"]);
        bar.fold_project("local", "/code/orbit");
        assert_eq!(names(&mut bar).len(), 5);
    }

    #[test]
    fn a_task_whose_project_has_no_folder_in_the_list_stands_under_its_name_all_the_same() {
        let mut bar = listing(&[("orbit", "/ws/flaky", "Flaky test", "ms/flaky-test", &[1])]);
        agent(&mut bar, 1, "working", "Reading retry.rs");
        let rows = shown(&mut bar);
        assert_eq!(rows.iter().map(|(name, ..)| name.as_str()).collect::<Vec<_>>(), ["project orbit", "workspace Flaky_test"]);
        // Its name opens its page as any project's does, and its tile folds
        // what is under it.
        assert_eq!(press(&bar, "project local.orbit"), page("orbit"));
        assert_eq!(press(&bar, "fold local.orbit"), Some(Action::Fold { computer: "local".into(), project: "/code/orbit".into() }));
        // Its menu is the project's, as any heading's; a row's is not.
        let heading = |what: &str| middle(&bar, what).and_then(|(x, y)| bar.heading_at(x, y));
        assert_eq!(heading("project local.orbit"), Some(Heading { computer: "local".into(), root: "/code/orbit".into(), name: "orbit".into(), own: None }));
        assert_eq!(heading("workspace local.Flaky_test"), None);
    }

    #[test]
    fn names_that_begin_alike_are_cut_where_they_do_not_differ() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2])]);
        let name = "Rework how old invoices are brought in from the bank";
        for (id, end) in [(1, "(Branch)"), (2, "(Branch 2)")] {
            agent(&mut bar, id, "working", "Reading");
            bar.facts.get_mut(&id).unwrap().title = format!("{name} {end}");
        }
        bar.lay_out((1280, 800), 1.);
        bar.groups_changed("local", vec![Group::local()]);
        bar.lay_out((1280, 800), 1.);
        let marks = bar.marks(&Theme::named("dark").unwrap());
        let drawn: Vec<_> = marks
            .iter()
            .filter_map(|mark| match mark {
                Mark::Label { text, style: Style::Tab, x, .. } if *x < 200 && text.starts_with("Rework") => Some(text.to_string()),
                _ => None,
            })
            .collect();
        assert_eq!(drawn.len(), 2, "{drawn:?}");
        assert!(drawn[0].ends_with("(Branch)") && drawn[1].ends_with("(Branch 2)") && drawn.iter().all(|name| name.contains('…')), "{drawn:?}");
    }

    #[test]
    fn a_row_tells_for_how_long_it_has_been_as_it_is_and_is_drawn_again_when_that_changes() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2])]);
        agent(&mut bar, 1, "working", "Running cargo test");
        agent(&mut bar, 2, "idle", "Looks right");
        let now = crate::core::seconds();
        bar.sidebar.since = vec![(1, now - 4 * 60 - 5)];
        let ages = |bar: &mut Bar| shown(bar).into_iter().filter(|(name, ..)| name.starts_with("agent")).map(|(.., says)| says.split(' ').nth(2).unwrap().to_owned()).collect::<Vec<_>>();
        assert_eq!(ages(&mut bar), ["4m", "-"]);
        assert!(!bar.groups_changed("local", vec![Group::local()]));
        bar.sidebar.since = vec![(1, now - 3 * 3600)];
        assert!(bar.groups_changed("local", vec![Group::local()]));
        assert_eq!(ages(&mut bar), ["3h", "-"]);
    }

    #[test]
    fn the_time_and_the_sign_of_every_row_under_a_project_stand_at_one_line() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2]), ("orbit", "/ws/scroll", "Fix the scroll", "ms/scroll", &[3])]);
        for (id, status) in [(1, "working"), (2, "blocked"), (3, "working")] {
            agent(&mut bar, id, status, "Reading");
        }
        bar.sidebar.since = [1, 2, 3].map(|id| (id, crate::core::seconds() - 245)).to_vec();
        shown(&mut bar);
        let marks = bar.marks(&Theme::named("dark").unwrap());
        let side = bar.width() as i32;
        let times: Vec<i32> = marks.iter().filter_map(|mark| if let Mark::Label { text, style: Style::Age, x, .. } = mark { (text == "4m").then_some(*x) } else { None }).collect();
        let signs: Vec<i32> = marks.iter().filter_map(|mark| if let Mark::Icon { icon: Icon::Spinner(_) | Icon::Question, x, .. } = mark { (*x < side).then_some(*x) } else { None }).collect();
        assert!(times.len() == 3 && times.iter().all(|x| *x == times[0]), "{times:?}");
        assert!(signs.len() == 3 && signs.iter().all(|x| *x == signs[0]), "{signs:?}");
    }

    /// The rows a case says are shown, and those that are: how deep, kind,
    /// name, state, age and line.
    fn case(lines: &[&str]) -> (Vec<String>, Vec<String>) {
        let mut bar = listing(&[]);
        let mut layout = crate::layout::Layout::default();
        let (mut said, mut helpers, mut since, mut presses) = (vec![], vec![], vec![], vec![]);
        let now = crate::core::seconds();
        for line in lines {
            let (kind, rest) = line.split_once('\t').unwrap();
            let words: Vec<&str> = rest.split('\t').map(|word| if word == "-" { "" } else { word }).collect();
            let id = words[0].parse::<u32>().unwrap_or(0);
            let mut facts = bar.facts.get(&id).cloned().unwrap_or_default();
            match (kind, &words[..]) {
                ("workspace", &[id, project, name, branch, terminals]) => {
                    let own = name == project;
                    let root = format!("/code/{project}");
                    let folder = if own { root.clone() } else { format!("/ws/{id}") };
                    let terminals: Vec<u32> = terminals.split(',').filter_map(|id| id.parse().ok()).collect();
                    terminals.iter().for_each(|&id| {
                        layout.add(id);
                        bar.facts.insert(id, Facts { id, folder: folder.clone(), ..Facts::default() });
                    });
                    bar.projects.workspaces.push(Workspace {
                        id: id.into(),
                        added: bar.projects.workspaces.len(),
                        folder: folder.clone(),
                        root,
                        project: project.into(),
                        shared_prefix: 0,
                        name: name.into(),
                        branch: branch.into(),
                        git: !branch.is_empty(),
                        own: true,
                        deletable: !own,
                        terminals,
                        setup: None,
                        temp: false,
                        keep_in: None,
                        checkout: None,
                        named: false,
                        repositories: vec![],
                    });
                }
                ("terminal", &[_, program, app, status, message, title, name]) => {
                    facts = Facts { id, program: program.into(), app: app.into(), status: status.into(), message: message.into(), title: title.into(), name: name.into(), ..facts };
                }
                ("chat", _) => facts.conversation = true,
                ("sleep", &[_, how, says]) => {
                    let sleep = match how {
                        "asleep" => crate::asleep::ASLEEP,
                        "waking" => crate::asleep::WAKING,
                        "not-woken" => crate::asleep::NOT_WOKEN,
                        _ => panic!("{line}"),
                    };
                    (facts.sleep, facts.sleep_says) = (sleep, says.into());
                }
                ("bell", _) => facts.inferred = true,
                ("ended", _) => facts.exited = Some(0),
                ("helper", &[_, opener]) => helpers.push((id, opener.parse::<u32>().unwrap())),
                ("unseen", _) => bar.sidebar.unseen.push(id),
                ("since", &[_, ago]) => since.push((id, now - ago.parse::<u64>().unwrap())),
                ("folded", &[project]) => bar.fold_project("local", &format!("/code/{project}")),
                // The window remembers what was in front as its Core tells it.
                ("front", _) => {
                    layout.focus(id).unwrap();
                    bar.projects.remember(id);
                }
                ("row", _) => said.push(rest.to_owned()),
                ("press", &[what, which, ..]) => presses.push((what, which, rest)),
                _ => panic!("{line}"),
            }
            if bar.facts.contains_key(&id) || kind == "terminal" {
                bar.facts.insert(id, facts);
            }
        }
        helpers.iter().for_each(|&(helper, opener)| layout.add_helper(helper, opener));
        let told = layout.sidebar();
        (bar.sidebar.rows, bar.sidebar.helpers, bar.sidebar.focus, bar.sidebar.since) = (told.rows, told.helpers, told.focus, since);
        bar.projects.index();
        shown(&mut bar);
        let row = |place: &Place| {
            let (group, entry) = bar.list.entry(place.kind)?;
            let (kind, name, state, age, line) = match place.kind {
                Kind::Project(_, first) => {
                    let (sum, away) = (group.sum(first), bar.list.away(&group.name, &entry.root));
                    let branch = if entry.own { entry.aside.clone() } else { String::new() };
                    let (state, count) = if away { (sum.state.word(), sum.agents.to_string()) } else { ("", String::new()) };
                    ("project", &entry.project, state, count, branch)
                }
                Kind::Entry(..) if entry.says() => ("task", &entry.name, entry.state.word(), entry.age.clone(), entry.line.clone()),
                Kind::Entry(..) => ("task", &entry.name, if entry.spreads() { "" } else { entry.state.word() }, String::new(), String::new()),
                Kind::Agent(_, _, at) => {
                    let agent = &entry.agents[at];
                    ("agent", &agent.name, agent.state.word(), agent.age.clone(), agent.line.clone())
                }
                Kind::Helper(_, _, at) => {
                    let helper = &entry.helpers[at];
                    ("helper", &helper.name, helper.state.word(), String::new(), helper.line.clone())
                }
                _ => return None,
            };
            let deep = f64::from(place.rect.x - 10) / STEP;
            let words = [deep.to_string(), kind.into(), name.clone(), state.into(), age, line];
            Some(words.map(|word| if word.is_empty() { "-".to_owned() } else { word }).join("\t"))
        };
        let mut shown: Vec<_> = bar.list.places.iter().filter_map(row).collect();
        for (what, which, press) in presses {
            said.push(press.to_owned());
            shown.push(format!("{what}\t{which}\t{}", opens(&bar, what, which)));
        }
        (said, shown)
    }

    /// What a press on one opens, as the cases say it.
    fn opens(bar: &Bar, what: &str, which: &str) -> String {
        let pressed = |place: &&Place| {
            let Some((_, entry)) = bar.list.entry(place.kind) else { return false };
            match (what, place.kind) {
                ("project", Kind::Project(..)) | ("fold", Kind::Fold(..)) | ("sign", Kind::Sign(..)) => entry.project == which,
                ("task", Kind::Entry(..)) => entry.workspace == which,
                ("agent", Kind::Agent(_, _, at)) => entry.agents[at].terminal.to_string() == which,
                ("helper", Kind::Helper(_, _, at)) => entry.helpers[at].terminal.to_string() == which,
                _ => false,
            }
        };
        let Some(Rect { x, y, width, height }) = bar.list.places.iter().find(pressed).map(|place| place.rect) else { return "none\t-".into() };
        let project = |root: String| root.trim_start_matches("/code/").to_owned();
        match bar.list_action_at(f64::from(x + width / 2), f64::from(y + height / 2)) {
            Some(Action::Add { project: root, .. }) => format!("page\t{}", project(root)),
            // Nothing of it is open: the page, at its folder.
            Some(Action::Open { workspace, terminal: None, .. } | Action::Work { workspace, .. }) => format!("folder\t{workspace}"),
            Some(Action::Open { terminal: Some(id), .. } | Action::Agent { terminal: id, .. } | Action::Helper { terminal: id, .. }) => format!("tab\t{id}"),
            Some(Action::Fold { project: root, .. }) => format!("fold\t{}", project(root)),
            other => format!("{other:?}"),
        }
    }

    /// The phones' tests read the same file.
    #[test]
    fn the_list_shows_what_the_cases_say() {
        let file = include_str!("../../../../../docs/cases/list.txt");
        let lines: Vec<&str> = file.lines().filter(|line| !line.is_empty() && !line.starts_with('#')).collect();
        let cases: Vec<_> = lines.split(|line| line.starts_with("case\t")).skip(1).collect();
        let names = lines.iter().filter_map(|line| line.strip_prefix("case\t"));
        assert!(cases.len() > 5);
        for (name, case_lines) in names.zip(cases) {
            let (said, shown) = case(case_lines);
            assert_eq!(shown, said, "{name}");
        }
    }

    #[test]
    fn what_is_folded_reads_back() {
        let folded = HashSet::from([("local".to_owned(), "/code/orbit".to_owned()), ("dev box".to_owned(), "/srv/a b".to_owned())]);
        let lines = folded_lines(&folded);
        assert_eq!(lines, "dev box\t/srv/a b\nlocal\t/code/orbit\n");
        assert_eq!(folded_from(&lines), folded);
        assert_eq!(folded_from("no tab\n\n"), HashSet::new());
    }

    #[test]
    fn a_project_goes_by_its_first_letters() {
        for (name, tile) in [
            ("orbit", "Or"),
            ("api-server", "AS"),
            ("karargah-hq2", "KH"),
            ("moonship.dev", "MD"),
            ("work/orbit", "Or"),
            ("x", "X"),
            ("日本語", "日"),
            ("--", "·"),
        ] {
            assert_eq!(letters(name), tile, "{name}");
        }
    }

    #[test]
    fn projects_keep_their_color_and_two_next_to_each_other_differ() {
        let bar = listing(&[("orbit", "", "orbit", "main", &[]), ("atlas", "", "atlas", "main", &[]), ("notes", "", "notes", "", &[])]);
        let rows = bar.entries();
        let colors: HashSet<_> = rows.iter().map(|row| row.hue).collect();
        assert_eq!(colors.len(), 3);
        // Another project before it changes nothing unless they clash.
        let alone = listing(&[("atlas", "", "atlas", "main", &[])]).entries()[0].hue;
        assert!(rows[1].hue == alone || rows[0].hue == alone);
        // Nor does another place in the list, for it or for the others.
        let names = ["orbit", "atlas", "notes", "lumen", "kite", "tide", "cedar", "delta", "ember", "fjord"];
        let mut bar = listing(&names.map(|name| (name, "", name, "main", &[] as &[u32])));
        let hues = |bar: &Bar| {
            let mut hues: Vec<_> = bar.entries().iter().map(|row| (row.name.clone(), row.hue, bar.tile(&row.root, &row.project).1)).collect();
            hues.sort();
            hues
        };
        let before = hues(&bar);
        bar.projects.workspaces.reverse();
        bar.projects.index();
        assert_eq!((bar.entries()[0].name.as_str(), hues(&bar)), ("fjord", before));
    }

    /// “Orbit Orbit”, for a shell that calls itself after its folder.
    #[test]
    fn a_projects_line_does_not_say_its_name_twice() {
        let mut bar = listing(&[("Orbit", "", "Orbit", "", &[1])]);
        let mut beside = |title: &str| {
            bar.facts.insert(1, Facts { title: title.into(), program: "zsh".into(), folder: "/code/Orbit".into(), ..Facts::default() });
            bar.lay_out((1280, 800), 1.);
            let marks = bar.marks(&Theme::named("dark").unwrap());
            let row = marks.iter().find_map(|mark| if let Mark::Label { text, style: Style::Name, y, .. } = mark { (text == "Orbit").then_some(*y) } else { None }).unwrap();
            let words = marks.iter().filter_map(|mark| if let Mark::Label { text, style: Style::Note, y, .. } = mark { ((*y - row).abs() < 12).then(|| text.to_string()) } else { None });
            words.collect::<Vec<_>>()
        };
        assert_eq!(beside("cargo watch"), ["cargo watch"]);
        assert_eq!(beside("orbit"), [] as [&str; 0]);
        assert_eq!(beside("zsh"), [] as [&str; 0]);
    }

    #[test]
    fn a_row_names_the_branch_of_the_project_itself_and_the_project_of_the_others() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1]), ("orbit", "/ws/flaky", "Flaky test", "ms/flaky-test", &[2]), ("notes", "", "notes", "", &[])]);
        agent(&mut bar, 1, "working", "Measuring frame times");
        agent(&mut bar, 2, "blocked", "Allow edit to retry.rs?");
        let rows = bar.entries();
        let said = |row: &Entry| (row.name.clone(), row.aside.clone(), row.line.clone(), row.state);
        assert_eq!(said(&rows[0]), ("orbit".into(), "main".into(), "Measuring frame times".into(), State::Working));
        assert_eq!(said(&rows[1]), ("Flaky test".into(), "orbit".into(), "Allow edit to retry.rs?".into(), State::Waiting));
        assert_eq!(said(&rows[2]), ("notes".into(), String::new(), "/code/notes".into(), State::Quiet));
        assert_eq!((rows[1].terminal, rows[2].terminal, rows[1].waiting), (Some(2), None, 1));
        assert_eq!(rows[0].hue, rows[1].hue);
    }

    #[test]
    fn a_conversation_its_plan_stopped_waits_for_it_and_needs_the_person_only_where_nothing_goes_on_without_them() {
        use crate::plan_stop::{Case, Missed, PlanStop};
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2])]);
        agent(&mut bar, 1, "working", "Building");
        agent(&mut bar, 2, "error", "You've hit your limit");
        let row = |bar: &Bar| {
            let row = bar.entries().remove(0);
            (row.terminal, row.line, row.state, row.waiting)
        };
        // From a Core of before, which tells no plan's stop: a failure, as
        // it was.
        assert_eq!(row(&bar), (Some(2), "You've hit your limit".into(), State::Failed, 1));
        assert!(bar.needs_reply(2));
        let now = crate::core::seconds();
        let at = crate::plan_stop::clock(now);
        let stop = |case: Case, until: Option<u64>| PlanStop { case, until, limit: "5-hour limit".to_owned() };
        // One that goes on by itself, or whose plan is used up until a time
        // told, waits: the one at work speaks for the workspace, and it does
        // not need the person.
        for (case, line) in [(Case::GoesOn, format!("Goes on at {}", at(now + 3600))), (Case::UsedUp, format!("Plan used up until {}", at(now + 3600)))] {
            bar.sidebar.plans = vec![(2, stop(case, Some(now + 3600)))];
            assert_eq!(row(&bar), (Some(1), "Building".into(), State::Working, 0), "{case:?}");
            assert_eq!((bar.state(2), bar.says(2), bar.needs_reply(2), bar.alert_status(2)), (State::Plan, line, false, Some("limit")), "{case:?}");
            assert!(super::super::tidy::Filter::Working.passes(State::Plan, None, 0) && !super::super::tidy::Filter::NeedsYou.passes(State::Plan, None, 0));
        }
        // Where nothing goes on without the person, it needs them, and
        // speaks for the workspace over one at work.
        for (case, until, line) in [
            (Case::UsedUp, Some(now - 60), format!("Plan started anew at {}", at(now - 60))),
            (Case::UsedUp, None, "Plan used up".to_owned()),
            (Case::Passed, Some(now - 60), "Its reset time passed".to_owned()),
            (Case::WillNot(Missed::Terminal), Some(now + 3600), format!("Will not go on at {}", at(now + 3600))),
            (Case::WillNot(Missed::Conversation), Some(now - 60), format!("Did not go on at {}", at(now - 60))),
        ] {
            bar.sidebar.plans = vec![(2, stop(case, until))];
            assert_eq!(row(&bar), (Some(2), line.clone(), State::PlanNeedsYou, 1), "{case:?}");
            assert_eq!((bar.needs_reply(2), bar.alert_status(2)), (true, Some("limit")), "{case:?}");
            assert!(super::super::tidy::Filter::NeedsYou.passes(State::PlanNeedsYou, None, 0) && !super::super::tidy::Filter::Working.passes(State::PlanNeedsYou, None, 0));
        }
        // Once it works again, what was told of its plan is no more.
        agent(&mut bar, 2, "working", "Reading");
        assert_eq!((bar.state(2), bar.alert_status(2)), (State::Working, Some("working")));
        // Its words find it in the list's search.
        assert!(State::Plan.words().contains("limit") && State::PlanNeedsYou.words().contains("plan"));
    }

    #[test]
    fn the_terminal_that_asks_most_speaks_for_its_workspace_and_a_press_goes_to_it_if_it_wants_one() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2, 3, 4])]);
        bar.projects.remember(1);
        for (id, status, message) in [(1, "idle", "Ready"), (2, "working", "Building"), (3, "blocked", "Which port?"), (4, "done", "Pushed")] {
            agent(&mut bar, id, status, message);
        }
        let row = |bar: &Bar| {
            let row = bar.entries().remove(0);
            (row.terminal, row.line, row.state)
        };
        assert_eq!(row(&bar), (Some(3), "Which port?".into(), State::Waiting));
        agent(&mut bar, 3, "error", "Out of credit");
        assert_eq!(row(&bar), (Some(3), "Out of credit".into(), State::Failed));
        // One at work is told of, and a press goes back to the last used.
        agent(&mut bar, 3, "idle", "");
        assert_eq!(row(&bar), (Some(1), "Building".into(), State::Working));
        // An answer counts until it was looked at, then the one used last does.
        agent(&mut bar, 2, "idle", "Built");
        bar.sidebar.unseen.push(4);
        assert_eq!(row(&bar), (Some(4), "Pushed".into(), State::Done));
        bar.sidebar.unseen.clear();
        assert_eq!(row(&bar), (Some(1), "Ready".into(), State::Quiet));
    }

    #[test]
    fn a_shell_shows_its_folder_and_another_program_its_title() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1])]);
        let facts = |title: &str, program: &str| Facts { id: 1, title: title.into(), program: program.into(), folder: "/code/orbit/src".into(), ..Facts::default() };
        bar.facts.insert(1, facts("", "zsh"));
        assert_eq!(bar.entries()[0].line, "/code/orbit/src");
        bar.facts.insert(1, facts("cargo test", "cargo"));
        assert_eq!(bar.entries()[0].line, "cargo test");
        bar.facts.insert(1, facts("", "htop"));
        assert_eq!(bar.entries()[0].line, "htop");
    }

    #[test]
    fn every_computer_has_a_heading_and_the_rows_follow_it_wherever_the_list_is_scrolled() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1]), ("atlas", "", "atlas", "main", &[2])]);
        let studio = listing(&[("ingest", "", "ingest", "main", &[1])]).group("studio", "online", "12 ms");
        let offline = Group { name: "attic".into(), status: "offline".into(), detail: "Offline".into(), ..Group::local() };
        bar.lay_out((1280, 800), 1.);
        bar.groups_changed("local", vec![Group::local(), studio, offline]);
        let scene = bar.describe();
        let order: Vec<_> = scene
            .lines()
            .filter(|line| line.starts_with("computer ") || line.starts_with("workspace "))
            .map(|line| line.split(' ').nth(1).unwrap())
            .collect();
        assert_eq!(order, ["local", "local.orbit", "local.atlas", "studio", "studio.ingest", "attic"]);
        assert!(scene.contains("computer-new studio ") && !scene.contains("computer-new attic "));
        // The "+" of each adds a project to that one.
        for (computer, title) in [("local", bar.list.groups[0].title().to_owned()), ("studio", "studio".to_owned())] {
            let (x, y) = middle(&bar, &format!("computer-new {computer}")).unwrap();
            assert_eq!(bar.list_action_at(x, y), Some(Action::AddProject(computer.into())));
            assert_eq!(bar.list_tip(x, y), Some(format!("Add a project to {title}").into()));
        }
        // The same number on two computers is two places.
        let rows: Vec<_> = (0..3).map(|n| bar.row_action(n).unwrap()).collect();
        assert_eq!(rows[0], Action::Open { computer: "local".into(), workspace: "id-orbit".into(), terminal: Some(1) });
        assert_eq!(rows[2], Action::Open { computer: "studio".into(), workspace: "id-ingest".into(), terminal: Some(1) });
        assert!(bar.row_action(3).is_none());
        // A press finds what is drawn there, and nothing under the foot.
        let at = |bar: &Bar, name: &str| {
            let scene = bar.describe();
            let line = scene.lines().find(|line| line.starts_with(&format!("workspace {name} "))).unwrap().to_owned();
            let n: Vec<f64> = line.split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
            (n[0] + n[2] / 2., n[1] + n[3] / 2.)
        };
        let (x, y) = at(&bar, "local.atlas");
        assert_eq!(bar.list_action_at(x, y), page("atlas"));
        assert_eq!(press(&bar, "workspace studio.ingest"), Some(Action::Add { computer: "studio".into(), project: "/code/ingest".into() }));
        bar.lay_out((1280, 340), 1.);
        assert!(bar.scroll_list(-60., true));
        let (_, below) = at(&bar, "studio.ingest");
        assert!(below >= 296. || bar.list_action_at(x, below).is_some());
        // The foot's first button is Computers, where its icon stands.
        let scene = bar.describe();
        let computers = scene.lines().find(|line| line.starts_with("button computers ")).unwrap().to_owned();
        let n: Vec<f64> = computers.split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
        assert_eq!(bar.list_action_at(n[0] + n[2] / 2., n[1] + n[3] / 2.), Some(Action::Computers));
    }

    #[test]
    fn the_number_keys_count_no_row_that_left_the_list() {
        use crate::rows::{Mark as Placed, Row, Told, Why};
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1]), ("orbit", "/w/old", "old", "old", &[2]), ("orbit", "/w/run", "run", "run", &[3]), ("orbit", "/w/fix", "fix", "fix", &[4]), ("atlas", "", "atlas", "main", &[5]), ("notes", "", "notes", "main", &[6])]);
        let goes = |bar: &mut Bar| {
            shown(bar);
            (0..9).map_while(|n| bar.row_action(n)).map(|action| if let Action::Open { terminal, .. } = action { terminal.unwrap() } else { panic!() }).collect::<Vec<_>>()
        };
        assert_eq!(goes(&mut bar), [1, 2, 3, 4, 5, 6]);
        // Archived, made by a task's run, and in an archived project: none
        // of them is in the list, and the keys go to what is.
        bar.sidebar.list = Told { marks: vec![(Row::Workspace("id-old".into()), Placed { put: Put::Archived, at: 100, why: Why::Person })], ..Told::default() };
        bar.tasks = vec![crate::app::sidebar::task_lines::TaskLine { folder: "/code/orbit".into(), workspaces: vec!["id-run".into()], makes: true, ..Default::default() }];
        bar.projects.archived_roots.insert("/code/atlas".into());
        assert_eq!(goes(&mut bar), [1, 4, 6]);
        assert_eq!(names(&mut bar), ["workspace orbit", "workspace fix", "workspace notes"]);
        // Archived projects shown again have their numbers with them, and
        // folding what is there takes no number away.
        bar.show_archived("local");
        bar.fold_project("local", "/code/orbit");
        assert_eq!(goes(&mut bar), [1, 4, 5, 6]);
    }

    #[test]
    fn a_folded_computer_keeps_its_heading_and_tells_who_waits() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1])]);
        agent(&mut bar, 1, "blocked", "Which port?");
        bar.lay_out((1280, 800), 1.);
        bar.fold_computer("local");
        assert!(!bar.describe().contains("workspace local.orbit"));
        let marks = bar.marks(&Theme::named("dark").unwrap());
        assert!(marks.iter().any(|mark| matches!(mark, Mark::Icon { icon: Icon::Question, .. })));
        bar.fold_computer("local");
        assert!(bar.describe().contains("workspace local.orbit"));
    }

    #[test]
    fn a_helper_is_listed_while_it_works_or_is_in_front() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1])]);
        agent(&mut bar, 1, "working", "Asking codex");
        let mut layout = crate::layout::Layout::default();
        layout.add(1);
        layout.add_helper(2, 1);
        bar.sidebar.helpers = layout.sidebar().helpers;
        agent(&mut bar, 2, "working", "Reading render.rs");
        let helpers = |bar: &Bar| bar.entries()[0].helpers.iter().map(|h| (h.terminal, h.line.clone())).collect::<Vec<_>>();
        assert_eq!(helpers(&bar), [(2, "Reading render.rs".into())]);
        agent(&mut bar, 2, "idle", "Looks right");
        assert!(helpers(&bar).is_empty());
        bar.look_at(2);
        assert_eq!(helpers(&bar), [(2, "Looks right".into())]);
        // One that a Helper asks is listed once, though both are in the
        // workspace.
        layout.add_helper(3, 2);
        bar.sidebar.helpers = layout.sidebar().helpers;
        bar.projects.workspaces[0].terminals = vec![1, 2, 3];
        bar.sidebar.rows.extend([Node::Terminal(2), Node::Terminal(3)]);
        agent(&mut bar, 3, "working", "Running the tests");
        assert_eq!(helpers(&bar), [(2, "Looks right".into()), (3, "Running the tests".into())]);
    }

    #[test]
    fn what_a_helper_says_stays_in_sight_beside_a_long_name() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1])]);
        let mut layout = crate::layout::Layout::default();
        layout.add(1);
        layout.add_helper(2, 1);
        bar.sidebar.helpers = layout.sidebar().helpers;
        bar.lay_out((1280, 800), 1.);
        // Where the name and the line are drawn, and how wide: the line, if
        // there is room for one.
        let drawn = |bar: &mut Bar, name: &str, line: &str| {
            agent(bar, 2, "working", line);
            bar.facts.get_mut(&2).unwrap().title = name.into();
            bar.lay_out((1280, 800), 1.);
            let marks = bar.marks(&Theme::named("dark").unwrap());
            let place = |of: &str| marks.iter().find_map(|mark| match mark {
                Mark::Label { text, x, width, style: Style::Helper | Style::Note, .. } if text == of => Some((*x, i32::from(*width))),
                _ => None,
            });
            (place(name).unwrap(), place(line))
        };
        let long = "Look whether the retry in socket.rs waits long enough between two attempts";
        let (short, beside) = drawn(&mut bar, "Codex", "Allow edit to retry.rs in this folder and below?");
        let (_, width) = beside.unwrap();
        assert!(short.1 < width, "{short:?} {width}");
        // Both long: each keeps about half.
        let (name, line) = drawn(&mut bar, long, "Allow edit to retry.rs in this folder and below?");
        let ((x, name), (at, line)) = (name, line.unwrap());
        assert!(at >= x + name && line * 3 > name * 2, "{name} {line}");
        // A short line takes no more than it needs, and none nothing.
        let (more, short) = drawn(&mut bar, long, "Reading");
        assert!(more.1 > name && short.unwrap().1 < line, "{more:?} {short:?}");
        let (all, _) = drawn(&mut bar, long, "");
        assert!(all.1 > more.1, "{all:?} {more:?}");
    }

    #[test]
    fn a_workspace_whose_terminals_close_before_the_next_listing_stays_without_one() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2])]);
        bar.projects.remember(2);
        assert_eq!(bar.entries()[0].terminal, Some(2));
        // The layout and the listing travel apart: a closed tab can be told
        // before the workspaces are.
        bar.sidebar.rows.pop();
        assert_eq!(bar.entries()[0].terminal, Some(1));
        bar.sidebar.rows.clear();
        let rows = bar.entries();
        assert_eq!((rows.len(), rows[0].terminal, rows[0].workspace.as_str()), (1, None, "id-orbit"));
    }

    #[test]
    fn a_row_keeps_the_tab_used_last_when_the_listing_replaces_the_folders() {
        let mut bar = Bar::new(Default::default());
        bar.sidebar.rows = vec![Node::Terminal(1), Node::Terminal(2), Node::Terminal(3)];
        bar.projects.preview([(1, "/Atlas"), (2, "/Orbit"), (3, "/Orbit")].into_iter().map(|(id, folder)| (id, id, folder.into())));
        bar.projects.remember(3);
        bar.projects.remember(1);
        assert_eq!(bar.entries()[1].terminal, Some(3));
        // A computer uses lasting ids in place of the provisional ones.
        bar.projects.workspaces[1].id = "host-orbit".into();
        bar.projects.ready = true;
        assert_eq!(bar.entries()[1].terminal, Some(3));
    }

    #[test]
    fn a_list_that_is_as_it_was_asks_for_no_frame() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1])]);
        agent(&mut bar, 1, "working", "Reading render.rs");
        bar.lay_out((1280, 800), 1.);
        bar.groups_changed("local", vec![Group::local()]);
        assert!(!bar.groups_changed("local", vec![Group::local()]));
        agent(&mut bar, 1, "blocked", "Allow edit?");
        assert!(bar.groups_changed("local", vec![Group::local()]));
        assert!(!bar.groups_changed("local", vec![Group::local()]));
        assert_eq!(bar.list.groups[0].rows[0].line, "Allow edit?");
    }

    #[test]
    fn terminals_to_be_started_again_stand_before_an_update_and_go_on_standing_with_another_computer() {
        let mut bar = listing(&[("notes", "", "notes", "", &[1])]);
        let says = |bar: &Bar| bar.notice().map(|(_, says, notice)| (says.into_owned(), notice));
        assert!(bar.show_update(Some(("ready", "Update 9.9.9".into(), true))));
        assert!(bar.offer_again(true) && !bar.offer_again(true));
        let asks = Some(("Start the Terminals again…".to_owned(), Notice::Again));
        assert_eq!(says(&bar), asks);
        let mut other = listing(&[]);
        other.inherit(&mut bar);
        assert_eq!(says(&other), asks);
        assert!(other.offer_again(false));
        assert_eq!(says(&other), Some(("Update 9.9.9".to_owned(), Notice::Update)));
    }

    #[test]
    fn a_computer_without_a_project_offers_to_open_a_folder() {
        let mut bar = listing(&[("notes", "", "notes", "", &[1])]);
        bar.lay_out((1280, 800), 1.);
        assert!(bar.describe().contains("open-folder local "));
        bar.projects.workspaces[0].git = true;
        bar.lay_out((1280, 800), 1.);
        assert!(!bar.describe().contains("open-folder"));
    }

    #[test]
    fn temp_projects_are_rows_of_their_own_after_the_projects_and_the_plus_opens_one_with_its_modifier() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1]), ("orbit", "/code/orbit-fix", "fix", "fix", &[2])]);
        // One in a folder of a saved project, with two tabs; one elsewhere.
        for (id, name, root, folder, terminals) in [("t1", "api", "/code/orbit", "/code/orbit/crates/api", &[3u32, 4][..]), ("t2", "Old notes", "/home/notes", "/home/notes", &[5][..])] {
            let temp = Workspace { id: id.into(), root: root.into(), project: name.into(), folder: folder.into(), name: name.into(), terminals: terminals.to_vec(), temp: true, ..bar.projects.workspaces[0].clone() };
            bar.projects.workspaces.push(temp);
            bar.sidebar.rows.extend(terminals.iter().map(|&id| Node::Terminal(id)));
        }
        bar.projects.workspaces[2].keep_in = Some("id-orbit".into());
        bar.projects.index();
        bar.note_temps();
        bar.focus = Some(4);
        let see = |bar: &mut Bar| {
            bar.lay_out((1280, 800), 1.);
            bar.groups_changed("local", vec![Group::local()]);
            bar.lay_out((1280, 800), 1.);
            // Drawing it must hold for every row, the dashed ones too.
            for look in ["dark", "light", "oled"] {
                assert!(!bar.marks(&Theme::named(look).unwrap()).is_empty());
            }
            bar.describe()
        };
        let scene = see(&mut bar);
        let lines: Vec<&str> = scene.lines().filter(|line| ["workspace ", "temp "].iter().any(|kind| line.starts_with(kind))).collect();
        let kinds: Vec<&str> = lines.iter().map(|line| line.split(' ').take(2).collect::<Vec<_>>().join(" ")).map(|said| &*said.leak()).collect();
        // After the saved ones, each alone: the one in orbit's folder is
        // not a workspace under orbit, and no project's "+" or fold is its.
        assert_eq!(kinds, ["workspace local.orbit", "workspace local.fix", "temp local.api", "temp local.Old_notes"], "{scene}");
        assert!(lines[2].ends_with(" front 4 | /code/orbit/crates/api"), "{scene}");
        assert!(lines[3].ends_with(" back 5 | /home/notes"), "{scene}");
        assert!(scene.contains("temp-end local.api ") && scene.lines().any(|line| line.starts_with("temp-end local.api ") && line.ends_with(" 2 2 tabs")), "{scene}");
        assert_eq!(scene.matches("project-new ").count(), 1, "{scene}");
        assert_eq!(scene.matches("temp-more ").count(), 2, "{scene}");
        // A press on its row opens its page, on its cross closes it, on its
        // menu opens that. Its number of the keys goes back to its tab.
        assert_eq!(press(&bar, "temp local.Old_notes"), Some(Action::Work { computer: "local".into(), workspace: "t2".into() }));
        assert_eq!(bar.row_action(3), Some(Action::Open { computer: "local".into(), workspace: "t2".into(), terminal: Some(5) }));
        let ends = |what: &str, at: usize| {
            let line = scene.lines().filter(|line| line.starts_with(what)).nth(at).unwrap();
            let n: Vec<f64> = line.split(' ').skip(1).take(4).map(|n| n.parse().unwrap()).collect();
            bar.list_action_at(n[0] + n[2] / 2., n[1] + n[3] / 2.)
        };
        assert_eq!(ends("temp-more ", 1), Some(Action::TempMenu("t2".into())));
        assert_eq!(ends("temp-close ", 0), Some(Action::CloseTemp("t1".into())));
        // A computer of before opens none: its "+" is as it was, held key
        // or not. One that does opens one with the key, and says so.
        let plus = scene.lines().find(|line| line.starts_with("computer-new local ")).unwrap();
        assert!(!plus.ends_with("temp"), "{plus}");
        let n: Vec<f64> = plus.split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
        let (x, y) = (n[0] + n[2] / 2., n[1] + n[3] / 2.);
        assert_eq!(bar.temp_press(x, y, true), None);
        bar.projects.temps = true;
        let scene = see(&mut bar);
        assert!(scene.lines().any(|line| line.starts_with("computer-new local ") && line.ends_with(" temp")), "{scene}");
        assert_eq!(bar.temp_press(x, y, false), None);
        assert_eq!(bar.temp_press(x, y, true), Some(Action::Temp("local".into())));
        assert!(bar.show_temp_sign(true));
        assert!(!bar.show_temp_sign(true));
        let scene = see(&mut bar);
        assert!(scene.lines().any(|line| line.starts_with("computer-new local ") && line.ends_with(" temp-sign")), "{scene}");
        // In the home, whatever folder is in front.
        assert_eq!(bar.list_tip(x, y).as_deref(), Some("New temp project in ~"));
        // The last tab of one closed: its row leaves with it.
        bar.projects.workspaces.retain(|ws| ws.id != "t2");
        bar.projects.index();
        bar.note_temps();
        assert!(!see(&mut bar).contains("Old_notes"));
    }

    #[test]
    fn a_temp_project_tells_no_false_age_once_its_computer_is_in_front_again() {
        let with = |id: &str| {
            let mut bar = listing(&[("orbit", "", "orbit", "main", &[1])]);
            let temp = Workspace { id: id.into(), root: "/home/notes".into(), project: "notes".into(), folder: "/home/notes".into(), name: "notes".into(), terminals: vec![5], temp: true, ..bar.projects.workspaces[0].clone() };
            bar.projects.workspaces.push(temp);
            bar.sidebar.rows.push(Node::Terminal(5));
            bar.projects.index();
            // It was there before the window looked: since when, nobody knows.
            bar.note_temps();
            bar
        };
        let age = |bar: &mut Bar, computer: &str| {
            bar.lay_out((1280, 800), 1.);
            bar.groups_changed(computer, vec![Group { name: computer.into(), ..Group::local() }]);
            let scene = bar.describe();
            let line = scene.lines().find(|line| line.starts_with(&format!("temp-end {computer}.notes "))).unwrap_or_else(|| panic!("{scene}")).to_owned();
            line.rsplit(' ').next().unwrap().to_owned()
        };
        let (mut here, mut studio) = (with("t1"), with("t2"));
        assert_eq!(age(&mut here, "local"), "-");
        // Another computer in front, whose list is read anew, and back.
        studio.inherit(&mut here);
        studio.note_temps();
        assert_eq!(age(&mut studio, "studio"), "-");
        here.inherit(&mut studio);
        here.note_temps();
        assert_eq!(age(&mut here, "local"), "-");
        // One that comes while the window looks is as old as that.
        let new = Workspace { id: "t3".into(), name: "sums".into(), terminals: vec![6], ..here.projects.workspaces[1].clone() };
        here.projects.workspaces.push(new);
        here.sidebar.rows.push(Node::Terminal(6));
        here.projects.index();
        here.note_temps();
        here.list.active.clear();
        age(&mut here, "local");
        assert!(here.describe().lines().any(|line| line.starts_with("temp-end local.sums ") && line.ends_with(" now")), "{}", here.describe());
    }

    /// The line of the scene that begins so, and its rectangle.
    fn told_at(scene: &str, start: &str) -> Option<(String, Rect)> {
        let line = scene.lines().find(|line| line.starts_with(start))?;
        let n: Vec<i32> = line[start.len()..].split(' ').take(4).map(|n| n.parse().unwrap()).collect();
        Some((line.to_owned(), Rect { x: n[0], y: n[1], width: n[2], height: n[3] }))
    }

    #[test]
    fn rows_chosen_together_have_a_bar_that_says_how_many_and_marks_them_done_by_name() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1]), ("atlas", "", "atlas", "main", &[2])]);
        agent(&mut bar, 1, "working", "Reading");
        agent(&mut bar, 2, "idle", "Looks right");
        shown(&mut bar);
        let rows = vec![("local".to_owned(), Row::Terminal(1)), ("local".to_owned(), Row::Terminal(2))];
        bar.list.picked.clone_from(&rows);
        bar.lay_out_list();
        // A card at the list's foot: how many, Mark as Done by its name,
        // then "…" and ×, each square.
        let scene = bar.describe();
        let (card, card_r) = told_at(&scene, "button list-chosen ").unwrap();
        let (done, done_r) = told_at(&scene, "button list-chosen-done ").unwrap();
        let (_, more_r) = told_at(&scene, "button list-chosen-more ").unwrap();
        let (_, go_r) = told_at(&scene, "button list-chosen-let-go ").unwrap();
        assert!(card.ends_with(" 2") && done.ends_with(" Mark as Done"), "{scene}");
        assert_eq!((more_r.width, more_r.height, go_r.width, go_r.height, done_r.height), (30, 30, 30, 30, 24));
        assert!(done_r.x + done_r.width < more_r.x && more_r.x + more_r.width < go_r.x && go_r.x + go_r.width < card_r.x + card_r.width, "{scene}");
        // Each does what it says; the card under them does nothing.
        assert_eq!(press(&bar, "button list-chosen-done"), Some(Action::Put { rows: rows.clone(), how: How::Done }));
        assert_eq!(press(&bar, "button list-chosen-more"), Some(Action::ChosenMenu));
        assert_eq!(press(&bar, "button list-chosen-let-go"), Some(Action::LetGo));
        assert_eq!(bar.list_action_at(f64::from(card_r.x + 4), f64::from(card_r.y + card_r.height / 2)), Some(Action::BlocksPresses));
        // Its menu opens from the "…"'s left edge, over the whole bar.
        assert_eq!(bar.chosen_more(), Some(Rect { x: more_r.x, width: more_r.width, ..card_r }));
        // The pointer on them: the key of Mark as Done, what the others do.
        use crate::app::{menus::Command, shortcuts::hint};
        assert_eq!(Bar::chosen_tip(&Action::Put { rows: rows.clone(), how: How::Done }), Some(hint("Mark as Done", Command::MarkDone)));
        assert_eq!((Bar::chosen_tip(&Action::ChosenMenu).as_deref(), Bar::chosen_tip(&Action::LetGo).as_deref(), Bar::chosen_tip(&Action::BlocksPresses)), (Some("More"), Some("Let go (Esc)"), None));
        // All of them Done: it brings them back.
        let done = Placed { put: Put::Done, at: 100, why: crate::rows::Why::Person };
        bar.sidebar.list = crate::rows::Told { marks: vec![(Row::Terminal(1), done), (Row::Terminal(2), done)], ..crate::rows::Told::default() };
        bar.lay_out_list();
        let scene = bar.describe();
        assert!(told_at(&scene, "button list-chosen-back ").is_some_and(|(line, _)| line.ends_with(" Mark as Not Done")) && !scene.contains("\nbutton list-chosen-done "), "{scene}");
        assert_eq!(press(&bar, "button list-chosen-back"), Some(Action::Put { rows: rows.clone(), how: How::Back }));
        // In the narrowest list, a dozen chosen and all of them Done, the
        // widest button is whole and the count gives way to it: the number
        // alone, or nothing.
        let ids: Vec<u32> = (1..=12).collect();
        let mut bar = listing(&[("orbit", "", "orbit", "main", &ids)]);
        for &id in &ids {
            agent(&mut bar, id, "idle", "Looks right");
        }
        bar.sidebar.list = crate::rows::Told { marks: ids.iter().map(|&id| (Row::Terminal(id), done)).collect(), ..crate::rows::Told::default() };
        bar.set_width(size::LEAST_WIDTH);
        shown(&mut bar);
        bar.list.picked = ids.iter().map(|&id| ("local".to_owned(), Row::Terminal(id))).collect();
        bar.lay_out_list();
        let scene = bar.describe();
        let (_, card_r) = told_at(&scene, "button list-chosen ").unwrap();
        let (back, button) = told_at(&scene, "button list-chosen-back ").unwrap();
        let (_, more_r) = told_at(&scene, "button list-chosen-more ").unwrap();
        assert!(back.ends_with(" Mark as Not Done") && card_r.width == 220, "{scene}");
        assert!(button.x > card_r.x && button.x + button.width < more_r.x && f64::from(button.width) > Style::Quiet.wide("Mark as Not Done"), "{scene}");
        let theme = Theme::named("dark").unwrap();
        let counts: Vec<(String, i32)> = bar.marks(&theme).iter().filter_map(|mark| match mark {
            Mark::Label { text, style: Style::Title, x, y, .. } if *y >= card_r.y && *y < card_r.y + card_r.height && *x < button.x => Some((text.to_string(), *x)),
            _ => None,
        }).collect();
        assert!(counts.iter().all(|(words, x)| (words == "12 chosen" || words == "12") && x + (Style::Title.wide(words)).ceil() as i32 <= button.x), "{counts:?}");
    }

    #[test]
    fn a_computer_whose_projects_the_filter_leaves_out_says_so_under_its_heading_and_show_all_brings_them_back() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1]), ("atlas", "", "atlas", "main", &[2])]);
        agent(&mut bar, 1, "working", "Reading");
        agent(&mut bar, 2, "idle", "Looks right");
        // All, or a filter that leaves a project: no such line.
        for filter in [Filter::All, Filter::Working] {
            bar.list.seeing.filter = filter;
            shown(&mut bar);
            let scene = bar.describe();
            assert!(!scene.contains("\nlist-nothing ") && !scene.contains("\nbutton list-show-all "), "{scene}");
        }
        // Needs You leaves out both: under the computer's heading what it
        // matches, and the way back to all of them right under it.
        bar.list.seeing.filter = Filter::NeedsYou;
        assert!(names(&mut bar).is_empty());
        let scene = bar.describe();
        let (heading, heading_r) = told_at(&scene, "computer local ").unwrap();
        let (nothing, nothing_r) = told_at(&scene, "list-nothing local ").unwrap();
        let (_, all_r) = told_at(&scene, "button list-show-all ").unwrap();
        assert!(nothing.ends_with(" Nothing matches Needs You."), "{scene}");
        assert!(heading_r.y + heading_r.height <= nothing_r.y && nothing_r.y + nothing_r.height <= all_r.y && all_r.y - nothing_r.y < 30, "{heading} {scene}");
        // Pressed on its words alone, and as it reads.
        assert!(all_r.x == 14 && all_r.width < 100, "{all_r:?}");
        let seeing = bar.list.seeing;
        assert_eq!(press(&bar, "button list-show-all"), Some(Action::See(Seeing { filter: Filter::All, ..seeing })));
        assert_eq!(bar.list_action_at(f64::from(nothing_r.x + 20), f64::from(nothing_r.y + nothing_r.height / 2)), None);
        // Each filter in its own words.
        assert_eq!([Filter::NeedsYou, Filter::Working, Filter::MineToday].map(Filter::nothing), ["Nothing matches Needs You.", "Nothing matches Working.", "Nothing matches Mine Today."]);
    }
}

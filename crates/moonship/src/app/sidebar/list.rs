//! The one list of all computers: each project where the person last wrote in
//! it, its drawer open or shut, and in it the agents at work in its own
//! folder and the workspaces made for a task, the one written to last on top,
//! each agent with the Helpers it has at work. What a press does carries
//! names: two computers may use the same numbers.
use super::*;
use super::foot_row::Button;
use crate::app::foot::Piece;
use crate::app::projects::{self, Arriving, Recover, Stage, Workspace};
use crate::rows::{Mark as Placed, Place as Of, Put, Row};
use std::fmt::Write as _;

pub mod by_keys;
#[cfg(test)]
mod cases;
mod drawers;
mod drawing;
pub(in crate::app) use drawing::cut_middle;
mod heard;
pub mod kept;
pub(in crate::app::sidebar) mod layout;
mod onward;
mod recent;
mod stands;
#[cfg(test)]
mod stays;
mod windowed;
pub(super) use drawers::Drawer;
pub(super) use drawing::tile_marks;
pub use recent::Recent;
pub use stands::CutOff;
use drawers::{Times, ago};
use layout::UNREAD_LINES;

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

    /// Whether a row says it with a sign: one at rest has none.
    fn signed(self) -> bool {
        !matches!(self, State::Quiet | State::Asleep)
    }

    /// Whether what is said with it is said to the person: a question, an
    /// answer nobody read, a failure, and how a plan goes on.
    fn tells(self) -> bool {
        self.wants() || self == State::Plan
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
    /// Who it is, by its program or its own word; and its mark, which leads
    /// its row. Where it runs in another account than new work does there, its
    /// mark has that one's colour.
    who: String,
    icon: Icon,
    hue: Option<usize>,
    /// It is no agent: another program that only wants the user.
    rings: bool,
    name: String,
    /// How much of the name it shares with another one's beside it.
    shared: usize,
    /// What it says or does. Said to the person it is its row's second line,
    /// else it is in the row's tip alone.
    line: String,
    told: bool,
    /// For how long it has been as it is; empty where that is not known.
    age: String,
    /// When the person last wrote to it, and how long ago that is.
    times: Times,
    ago: String,
    pub(super) state: State,
    inferred: bool,
    /// Where the person put it, if they did: an agent in a project's own
    /// folder is a row of its own.
    pub(super) put: Option<Placed>,
    /// When the person last looked at it, by this computer's clock.
    pub(super) touched: Option<u64>,
    /// Whether the person muted it, as an agent of a project's own folder.
    pub(super) muted: bool,
    /// Whether they pinned its tab.
    pinned: bool,
    /// What its chat says of itself: a draft, sub-agents at work.
    pub(super) stands: crate::rows::Stands,
    /// It was at work as every program on its computer ended, and has not gone
    /// on since.
    cut: bool,
    /// Its chat is what runs in its Terminal, and none that follows an agent
    /// there.
    chats: bool,
}

impl Agent {
    pub(super) fn name(&self) -> &str {
        &self.name
    }
}

/// A Helper at work, under the agent that opened it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Helper {
    /// The agent whose row it stands under, if that has one.
    pub(super) under: Option<u32>,
    agent: Agent,
}

impl std::ops::Deref for Helper {
    type Target = Agent;

    fn deref(&self) -> &Agent {
        &self.agent
    }
}

/// A project that is on its way there, in the place it will have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Coming {
    pub stage: Stage,
    /// How far its clone is, of a hundred, where that was heard.
    pub percent: Option<u8>,
}

/// A workspace as the list shows it, on whichever computer it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub workspace: String,
    /// The folder of its project, and what that is called. Everything without
    /// a project is in one drawer, whose folder is "".
    pub(super) root: String,
    pub(super) project: String,
    /// The Terminal to show for it: none while it is closed.
    pub terminal: Option<u32>,
    letters: String,
    hue: usize,
    /// What it is called: a piece of work by the name of its first agent.
    pub name: String,
    /// How much of the name it shares with another project's.
    pub(super) shared: usize,
    /// Its branch, or the project it belongs to.
    aside: String,
    folder: String,
    /// It works in a folder of its own, and not in its project's: on a branch
    /// of its own, whose mark and pull request its row tells.
    apart: bool,
    /// The branch it is on there, as its row says it under its name. Work in
    /// the project's own folder says none.
    on: String,
    /// The issue it works on, as its branch or its name tells it: "#31".
    issue: String,
    /// What the one agent says that asks most of the user, for how long, and
    /// how it goes: as if there were no other.
    line: String,
    /// That is said to the person, though no agent of it is there to say it:
    /// why it could not be started, or that it is being deleted.
    told: bool,
    age: String,
    pub state: State,
    inferred: bool,
    /// When the person last wrote there, and how long ago that is; and the
    /// same of all of its project, also of what was closed there since.
    times: Times,
    ago: String,
    whole: Times,
    /// When they last gave a command to a shell that is open there.
    shells: u64,
    /// The Terminal the user was in last.
    last: Option<u32>,
    /// A page of the browser is open in it.
    paged: bool,
    /// It is the project's own folder, which the project's heading stands
    /// for, and not made for one task.
    pub(super) own: bool,
    /// Its project is archived out of the list (0.31), or pinned to its top.
    pub(super) archived: bool,
    pinned: bool,
    /// The person pinned a tab of it: a piece of work stands over the others
    /// of its project.
    lifted: bool,
    /// Real agents first, then other programs that want the user, each in
    /// the order of their tabs.
    pub(super) agents: Vec<Agent>,
    pub helpers: Vec<Helper>,
    /// How many of its agents wait for the user.
    pub waiting: usize,
    /// It was asked for here and is not made yet; and who is started in it, by
    /// their word, their mark and the colour of their account.
    pub start: Option<u64>,
    begins: Option<(String, Icon, Option<usize>)>,
    /// Its project is on its way: its folder is not there yet.
    pub(super) coming: Option<Coming>,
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
    /// It stands in no project: a folder as it is, with what is open in it.
    pub(super) temp: bool,
}

impl Entry {
    /// The project's name, as its heading has it.
    pub(super) fn heading(&self) -> &str {
        match self {
            Entry { temp: true, .. } => NO_PROJECT,
            Entry { own: true, .. } => &self.name,
            _ => &self.project,
        }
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

    /// Whether several conversations are in it. A program that is no agent
    /// and wants the person is none.
    fn several(&self) -> bool {
        self.agents.iter().filter(|agent| !agent.rings).count() > 1
    }

    /// Whether its row is that of its branch alone, with a row for each of
    /// its conversations one step in under it: on a branch of its own, where
    /// there are several.
    pub(super) fn branches(&self) -> bool {
        self.apart && !self.own && self.several()
    }

    /// Whether it is work in the project's own folder, beside the project
    /// itself, of which nothing is open any more.
    pub fn closed(&self) -> bool {
        !self.own && !self.apart && !self.temp && self.last.is_none() && !self.paged && self.start.is_none() && self.coming.is_none() && self.state == State::Quiet
    }

    /// Whether it has no row itself but where nothing is in it: what works in
    /// a project's own folder stands there by itself, each by its own time,
    /// also where several were opened as one piece of work.
    pub(super) fn each(&self) -> bool {
        self.own || !self.apart && self.several()
    }

    /// The agent whose row is that of the workspace itself: a piece of work
    /// goes by its first one, where its row is not its branch's.
    fn one(&self) -> Option<&Agent> {
        self.agents.first().filter(|_| !self.each() && !self.branches())
    }

    /// The agents that have rows of their own beside it, by their places.
    fn others(&self) -> std::ops::Range<usize> {
        usize::from(self.one().is_some())..self.agents.len()
    }

    /// Where an agent of it was put: with all of it, or by itself.
    pub(super) fn put_of(&self, agent: &Agent) -> Option<Placed> {
        self.put.or(agent.put)
    }

    /// Whether a press on its row leads back to where the person was in it:
    /// with one agent it does, with several each leads to its own.
    fn alone(&self) -> bool {
        self.others().is_empty()
    }

    /// The tab a press on its row shows.
    fn opens(&self) -> Option<u32> {
        match self.one() {
            Some(first) if !self.alone() => Some(first.terminal),
            _ => self.left(),
        }
    }

    /// The tab that a way to the workspace itself leads to: the one that
    /// wants its person, else the one they were in last. Agents with rows of
    /// their own want them there.
    fn left(&self) -> Option<u32> {
        if self.alone() { self.terminal } else { self.last }
    }

    /// Whether a Terminal of it has a row to itself.
    fn has_row(&self, id: u32) -> bool {
        self.helpers.iter().any(|helper| helper.terminal == id) || self.agents[self.others()].iter().any(|agent| agent.terminal == id)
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

/// All that goes on in a project, told as one.
struct Sum {
    state: State,
    inferred: bool,
    /// The one it tells of, where that one wants the user: its workspace,
    /// by its place, and its Terminal, or none for a start that failed.
    wants: Option<(usize, Option<u32>)>,
}

/// What everything without a project is called.
pub const NO_PROJECT: &str = "No Project";

/// The computer here, beside the name of a project that another has too.
const HERE: &str = if cfg!(target_os = "macos") { "This Mac" } else { "This Computer" };

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub status: String,
    pub detail: String,
    pub rows: Vec<Entry>,
    /// It has no project at all yet.
    pub bare: bool,
    /// Its projects are told: until then there is what it told last.
    pub told: bool,
    /// Who gave its Terminals their numbers.
    pub keeper: String,
    /// When what is kept of it was told, where it does not tell now.
    pub heard: u64,
    /// Why its list did not come, where that lasts, whether a person asks for
    /// it again now, and how they can go on without it.
    pub unread: Option<(String, bool, Recover)>,
}

impl Group {
    pub fn local() -> Self {
        Self { name: "local".into(), status: "local".into(), detail: "This computer".into(), rows: vec![], bare: false, told: false, keeper: String::new(), heard: 0, unread: None }
    }

    pub fn title(&self) -> &str {
        match self.name.as_str() {
            "local" => HERE,
            name => name,
        }
    }

    pub(super) fn connected(&self) -> bool {
        matches!(self.status.as_str(), "local" | "online")
    }

    /// Whether it does not answer, and the list has what it told last:
    /// nobody knows what goes on there now.
    pub(super) fn lost(&self) -> bool {
        !self.connected()
    }

    /// What its rows say while it does not answer: that it is tried again, why
    /// it cannot be reached where that is known, and how old they are.
    fn state(&self) -> String {
        let says = if self.detail.is_empty() { "Retrying…" } else { &self.detail };
        match ago(crate::core::seconds(), self.heard).as_str() {
            "" | "now" => says.to_owned(),
            ago => format!("{says} · as of {ago} ago"),
        }
    }

    /// Whether the list has anything of it.
    fn listed(&self) -> bool {
        self.connected() || !self.rows.is_empty()
    }

    /// The workspaces of the project whose first one this is.
    pub(super) fn block(&self, first: usize) -> &[Entry] {
        let rest = self.rows.get(first..).unwrap_or_default();
        let same = rest.iter().take_while(|entry| entry.root == rest[0].root).count();
        &rest[..same]
    }

    /// Where each of its projects begins.
    fn projects(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.rows.len()).filter(|&at| at == 0 || self.rows[at].root != self.rows[at - 1].root)
    }

    /// All that goes on in a project, told as one: by what asks most of the
    /// user. What was archived has no row and is not among them: once its
    /// agent asks something, it is back. Nor is what they marked as done or
    /// put away for later, unless it asks: they are through with how it ended.
    fn sum(&self, first: usize) -> Sum {
        let mut sum = Sum { state: State::Asleep, inferred: false, wants: None };
        if self.lost() {
            return Sum { state: State::Quiet, ..sum };
        }
        let mut told = false;
        let listed = |put: Option<Placed>, state: State| put.is_none_or(|mark| mark.put != Put::Archived && state == State::Waiting);
        for (at, entry) in (first..).zip(self.block(first)) {
            let agents = entry.agents.iter().filter(|agent| listed(entry.put_of(agent), agent.state)).map(|agent| (agent.terminal, agent.state, agent.inferred));
            // A Helper is put away with the one it works for.
            let over = |under: Option<u32>| entry.put.or_else(|| entry.agents.iter().find(|agent| Some(agent.terminal) == under)?.put);
            let helpers = entry.helpers.iter().filter(|helper| listed(over(helper.under), helper.state)).map(|helper| (helper.terminal, helper.state, helper.inferred));
            for (terminal, state, inferred) in agents.chain(helpers) {
                told = true;
                if state > sum.state {
                    (sum.state, sum.inferred) = (state, inferred);
                    sum.wants = state.wants().then_some((at, Some(terminal)));
                }
            }
            // A shell at rest beside them says nothing.
            if entry.agents.is_empty() && listed(entry.put, entry.state) && entry.state > sum.state.max(State::Quiet) {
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

    /// Whom the sign of a shut project leads to, by the name its row has
    /// where that is open, and what they say.
    fn leads_to(&self, sum: &Sum) -> Option<String> {
        let (row, terminal) = sum.wants?;
        let entry = self.rows.get(row)?;
        let helpers = entry.helpers.iter().map(|helper| &**helper);
        let said = entry.agents.iter().chain(helpers).find(|agent| Some(agent.terminal) == terminal);
        let (name, line) = said.map_or((&entry.name, &entry.line), |agent| (&agent.name, &agent.line));
        Some(if line.is_empty() { format!("Go to {name}") } else { format!("Go to {name} · {line}") })
    }

    /// Where a press on a project's name leads: to the conversation the
    /// person last wrote in, or to the Terminal they last looked at where no
    /// agent is; to none where nothing of it is open. What was put away is
    /// gone to only where there is nothing else, and so is what an agent or a
    /// scheduled task began, where they wrote nothing.
    fn last_of(&self, first: usize) -> Option<u32> {
        let agents = self.block(first).iter().flat_map(|entry| entry.agents.iter().map(move |agent| (entry, agent))).filter(|(_, agent)| !agent.rings);
        // A piece of work is as late as its row says; of several agents in it
        // each has its own time beside that.
        let last = agents.max_by_key(|(entry, agent)| {
            let row = if entry.each() { agent.times } else { entry.times.or_later(agent.times) };
            let theirs = row.wrote <= entry.whole.wrote;
            (entry.put_of(agent).is_none(), theirs, row.wrote, row.looked, agent.times.wrote, agent.times.looked, std::cmp::Reverse(agent.terminal))
        });
        let open = || self.block(first).iter().rev().filter(|entry| entry.last.is_some()).max_by_key(|entry| (entry.put.is_none(), entry.times.looked, entry.times.wrote));
        last.map(|(_, agent)| agent.terminal).or_else(|| open()?.last)
    }
}

/// What a press in the list, or on what stays in place around it, does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Hide,
    New,
    Search,
    /// A workspace where it was left: in a tab of it, or where none is open
    /// on the page for new work, at its folder.
    Open { computer: String, workspace: String, terminal: Option<u32> },
    /// The page for new work at the folder of a workspace.
    Work { computer: String, workspace: String },
    /// A project's name: opens its drawer, and goes to the conversation the
    /// person last wrote in there, or to the Terminal they last looked at; to
    /// the page for new work where nothing of it is open.
    Project { computer: String, project: String, terminal: Option<u32> },
    /// Opens the drawer of a project, or shuts it.
    Fold { computer: String, project: String },
    /// Shows the older rows of a project, which are under one line.
    Older { computer: String, project: String },
    /// A project on its way that has no conversation to go to: the page it
    /// was asked for on, by its id.
    Coming { computer: String, id: String },
    /// The page of a project, where new work is written.
    Add { computer: String, project: String },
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
    /// Shows the sub-agents a conversation has at work under its row, or no
    /// more; and goes to one of them, by its step in the chat.
    Team { computer: String, terminal: u32 },
    Member { computer: String, terminal: u32, step: String },
    /// Shows the archived projects, or leaves them out (0.31).
    Archived,
    /// Asks a computer once more for its projects, which did not come.
    AskAgain(String),
    /// Goes on without the list of a computer that does not read: with a new
    /// one, or with its last copy.
    Recover { computer: String, new: bool },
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
    /// New work on a computer without a project: the "+" of the drawer that
    /// has what stands there without one.
    Temp(String),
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
    /// Its conversation unread, as an answer nobody read, or read.
    Unread(bool),
    /// Marked as Done by the person alone, or by the rules too.
    Keep(bool),
}

/// What a button over a row does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quick {
    Done,
    Snooze,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// The heading of a project, by its first workspace: also of one that is
    /// on its way, and of all that is in none.
    Project(usize, usize),
    /// The tile there, which opens its drawer and shuts it, and the "+" at its
    /// end.
    Arrow(usize, usize),
    Add(usize, usize),
    /// The sign at the end of a shut one, where it tells of one that wants
    /// the user: a press on it goes there.
    Sign(usize, usize),
    /// A workspace made for a task, by its first agent, or a folder without a
    /// project that has shells alone.
    Entry(usize, usize),
    Agent(usize, usize, usize),
    Helper(usize, usize, usize),
    /// The line of a project's rows that were not written in for long.
    Older(usize, usize),
    /// A scheduled task's one row, by its place among the tasks told
    /// (0.31).
    Task(usize, usize),
    /// The line at a project's foot that holds its rows put away.
    Shelf(usize, usize),
    /// A button over the row of a task, or of an agent of it.
    Quick(usize, usize, Option<usize>, Quick),
    /// The number of the sub-agents such a row has at work, which shows them
    /// under it; and one of them there.
    Team(usize, usize, Option<usize>),
    Member(usize, usize, Option<usize>, usize),
    /// At the list's end: "1 archived · Show", with how many projects are
    /// archived (0.31).
    Archived(usize),
    /// Where what the list shows leaves none of the projects: that nothing
    /// matches, and the way back to all of it.
    Nothing,
    ShowAll,
    /// Why the list of a computer did not come, where its projects would
    /// stand, what asks for it again, and what goes on without it: with a new
    /// one, or with its last copy.
    Unread(usize),
    AskAgain(usize),
    Recover(usize, bool),
    /// Where there is no project at all.
    Folder,
}

impl Kind {
    /// The project it is the heading of, or a part of that heading.
    fn heading(self) -> Option<(usize, usize)> {
        match self {
            Kind::Project(group, row) | Kind::Arrow(group, row) | Kind::Add(group, row) | Kind::Sign(group, row) => Some((group, row)),
            _ => None,
        }
    }

    /// Whether they are one row: it, or a button in it.
    fn in_one_row(self, other: Kind) -> bool {
        let row = |kind| Bar::quick_row(kind).unwrap_or(kind);
        row(self) == row(other) || self.heading().is_some() && self.heading() == other.heading()
    }

    /// The computer it is of, and the workspace, by their places.
    fn of(self) -> Option<(usize, usize)> {
        match self {
            Kind::Entry(group, row) | Kind::Agent(group, row, _) | Kind::Helper(group, row, _) | Kind::Older(group, row) | Kind::Shelf(group, row) | Kind::Quick(group, row, ..) => Some((group, row)),
            Kind::Team(group, row, _) | Kind::Member(group, row, ..) => Some((group, row)),
            heading => heading.heading(),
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
    /// In which order the projects of all of them stand and which drawers
    /// are open, and what that came to last.
    order: super::order::Order,
    drawers: Vec<Drawer>,
    /// The projects whose rows are in sight, by their places.
    opened: HashSet<(usize, usize)>,
    /// When it was taken last, and what the disk has of what a hand did to the
    /// drawers.
    taken: u64,
    kept: crate::app::kept::Lines,
    pub(super) places: Vec<Place>,
    scroll: f64,
    most: f64,
    /// Bring the row in front into view once.
    pub(super) reveal: bool,
    /// What's New was not read since the last update.
    pub unread: bool,
    /// The projects whose rows put away are shown, each by its computer's
    /// name and its folder.
    pub(super) shelves: HashSet<(String, String)>,
    /// Whether the archived projects are shown (0.31).
    archived: bool,
    /// What the list shows, as the person chose it last.
    pub(super) seeing: super::tidy::Seeing,
    /// The rows chosen with ⌘ or Shift, each by its computer, and the one a
    /// Shift-click goes from.
    pub(super) picked: Vec<(String, Row)>,
    pub(super) anchor: Option<(String, Row)>,
    /// The conversations whose sub-agents are shown.
    teams: stands::Shown,
    /// The projects for whose new work something waits that was never
    /// started, by their computer and their folder.
    unstarted: HashSet<(String, String)>,
    /// Which of its rows has the keyboard.
    pub(super) keyed: by_keys::Keyed,
}

impl Default for List {
    fn default() -> Self {
        Self {
            groups: vec![Group::local()],
            active: "local".into(),
            order: Default::default(),
            drawers: Vec::new(),
            opened: HashSet::new(),
            taken: 0,
            kept: Default::default(),
            places: Vec::new(),
            scroll: 0.,
            most: 0.,
            reveal: true,
            unread: crate::app::releases::unread(),
            shelves: HashSet::new(),
            archived: false,
            seeing: super::tidy::Seeing::load(),
            picked: Vec::new(),
            anchor: None,
            teams: Default::default(),
            unstarted: HashSet::new(),
            keyed: Default::default(),
        }
    }
}

impl List {
    /// The one list goes on as another computer comes in front, whose `self`
    /// was.
    pub(super) fn go_on_from(&mut self, old: &mut List) {
        *self = std::mem::take(old);
        self.reveal = true;
    }

    /// Whether the list goes on past its box's top, and past its bottom.
    pub(super) fn goes_on(&self) -> (bool, bool) {
        (self.scroll > 0.5, self.scroll + 0.5 < self.most)
    }

    /// The conversation the person last wrote in, by its computer and its
    /// Terminal, of all that are open where one can write to them; where they
    /// wrote in none, the one they looked at last. What they put away comes
    /// after everything else.
    pub(super) fn last_written(&self) -> Option<(&str, u32)> {
        let rows = self.groups.iter().filter(|group| !group.lost()).flat_map(|group| group.rows.iter().map(move |entry| (group, entry)));
        let agents = rows.flat_map(|(group, entry)| entry.agents.iter().filter(|agent| !agent.rings).map(move |agent| (group, entry, agent)));
        agents.max_by_key(|(_, entry, agent)| (entry.put_of(agent).is_none(), agent.times.wrote, agent.times.looked, std::cmp::Reverse(agent.terminal))).map(|(group, _, agent)| (group.name.as_str(), agent.terminal))
    }

    pub(super) fn entry(&self, kind: Kind) -> Option<(&Group, &Entry)> {
        let (group, row) = kind.of()?;
        let group = self.groups.get(group)?;
        Some((group, group.rows.get(row)?))
    }

    /// The drawer of a project, by the place of its first workspace.
    fn drawer(&self, group: usize, first: usize) -> Option<&Drawer> {
        self.drawers.iter().find(|drawer| (drawer.group, drawer.first) == (group, first))
    }

    fn action(&self, kind: Kind) -> Option<Action> {
        // Of which computer, and which of its projects.
        let of = || self.entry(kind).map(|(group, first)| (group.name.clone(), first.root.clone()));
        Some(match kind {
            Kind::Folder => Action::Folder(self.active.clone()),
            Kind::Task(_, task) => Action::Task(task),
            Kind::Arrow(..) => {
                let (computer, project) = of()?;
                Action::Fold { computer, project }
            }
            Kind::Older(..) => {
                let (computer, project) = of()?;
                Action::Older { computer, project }
            }
            Kind::Project(at, first) => {
                let (group, entry) = self.entry(kind)?;
                let (computer, terminal) = (group.name.clone(), group.last_of(first));
                match &entry.coming {
                    Some(_) if terminal.is_none() => Action::Coming { computer, id: entry.workspace.clone() },
                    Some(_) => Action::Agent { computer, terminal: terminal? },
                    None => Action::Project { computer, project: self.groups[at].rows[first].root.clone(), terminal },
                }
            }
            Kind::Add(..) => match of()? {
                (computer, project) if project.is_empty() => Action::Temp(computer),
                (computer, project) => Action::Add { computer, project },
            },
            Kind::Sign(_, first) => {
                let (group, _) = self.entry(kind)?;
                match group.sum(first).wants? {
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
                let (computer, project) = of()?;
                Action::Shelf { computer, project }
            }
            Kind::Archived(_) => Action::Archived,
            Kind::Team(..) | Kind::Member(..) => return self.team_action(kind),
            Kind::Quick(group, row, at, quick) => {
                let row_kind = at.map_or(Kind::Entry(group, row), |at| Kind::Agent(group, row, at));
                let (computer, row) = self.row_of(row_kind)?;
                match quick {
                    Quick::Done => Action::Done { computer, row },
                    Quick::Snooze => Action::Snooze { computer, row },
                }
            }
            Kind::Nothing | Kind::Unread(_) => return None,
            Kind::AskAgain(at) => Action::AskAgain(self.groups.get(at)?.name.clone()),
            Kind::Recover(at, new) => Action::Recover { computer: self.groups.get(at)?.name.clone(), new },
            // What the filter's "All" does: its two switches stay.
            Kind::ShowAll => Action::See(tidy::Seeing { filter: tidy::Filter::All, ..self.seeing }),
        })
    }

    /// The row a place is, as the person puts it away: a task's workspace,
    /// also from the row of an agent of it, or an agent in a project's own
    /// folder, if it was not put away with others.
    pub(super) fn row_of(&self, kind: Kind) -> Option<(String, Row)> {
        let (group, entry) = self.entry(kind)?;
        if entry.start.is_some() || entry.coming.is_some() {
            return None;
        }
        let row = match kind {
            Kind::Entry(..) if !entry.own => Row::Workspace(entry.workspace.clone()),
            Kind::Agent(_, _, at) if entry.each() && entry.put.is_none() => Row::Terminal(entry.agents.get(at)?.terminal),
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

/// The color a name alone comes to.
fn hue_of(name: &str) -> usize {
    let name = name.bytes().fold(2166136261u32, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(16777619));
    (name >> 8) as usize % HUES
}

/// The color of a project called `name` beside those that are `taken`: the
/// next free one where two would look the same.
fn free_hue(name: &str, taken: &[usize; HUES]) -> usize {
    let first = hue_of(name);
    (0..HUES).map(|step| (first + step) % HUES).min_by_key(|&hue| taken[hue]).unwrap_or(first)
}

/// A color for each project that stays with its name: in the order they were
/// added, so that each keeps its own wherever it stands in the list.
fn hues(projects: &projects::Projects) -> HashMap<&str, usize> {
    let mut taken = [0usize; HUES];
    let mut found = HashMap::new();
    for ws in projects.firsts() {
        let hue = free_hue(&ws.project, &taken);
        taken[hue] += 1;
        found.insert(ws.root.as_str(), hue);
    }
    found
}

/// Whether a workspace is its project's own folder.
pub(super) fn own(ws: &Workspace) -> bool {
    ws.main() || ws.name == ws.project
}

/// What the row of a branch is called that has one beside its agents': as a
/// person called that work, or else by the branch.
pub(super) fn branch_name(ws: &Workspace) -> &str {
    if ws.named || ws.on().is_empty() { &ws.name } else { ws.on() }
}

/// What a row says where Git stands on no branch in a folder of its own, as in the
/// middle of a rebase: it stays as high as it is.
const NO_BRANCH: &str = "No branch";

/// The branch a workspace is on, by its name: of a piece of work in several
/// repositories that are no more on one, that of the first.
pub(super) fn branch_of(ws: &Workspace) -> Option<&str> {
    let each = ws.repositories.iter().filter(|_| ws.folder != ws.root).map(|one| one.branch.as_str());
    std::iter::once(ws.on()).chain(each).find(|branch| !branch.is_empty())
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
            _ => self.waits_on(id).unwrap_or_else(|| self.message(id).to_owned()),
        }
    }

    /// What the person is to do outside the conversation in a Terminal
    /// before its agent goes on there.
    fn waits_on(&self, id: u32) -> Option<String> {
        self.agent(id).filter(|facts| facts.attention_kind() == "waits").and_then(|_| self.asks_beside(id))
    }

    /// What the agent in a Terminal asks for beside its own program, which
    /// does not show it: a key, or what the person does elsewhere.
    pub fn asks_beside(&self, id: u32) -> Option<String> {
        let facts = self.agent(id).filter(|facts| facts.exited.is_none() && facts.questions > 0 && !facts.asks_for.is_empty())?;
        Some(if facts.elsewhere { format!("Waits for you: {}", facts.asks_for) } else { facts.asks_for.clone() })
    }

    pub fn state(&self, id: u32) -> State {
        let Some(facts) = self.agent(id).filter(|facts| facts.exited.is_none()) else { return State::Quiet };
        // An answer or a failure nobody looked at keeps its sign, as of any
        // agent; the moon comes once it was read.
        let unread = matches!(facts.status.as_str(), "done" | "error") && self.needs(id);
        match facts.sleep {
            crate::asleep::ASLEEP if !unread => return State::Asleep,
            crate::asleep::WAKING => return State::Waking,
            crate::asleep::NOT_WOKEN => return State::Failed,
            _ => {}
        }
        match facts.attention_status() {
            "working" => State::Working,
            "blocked" => State::Waiting,
            // One looked at is known: the chat keeps its words and what helps,
            // and the row stands as any other, as with an answer read.
            "error" => match self.plan_stop(id) {
                Some(stop) if stop.needs_you(crate::core::seconds()) => State::PlanNeedsYou,
                Some(_) => State::Plan,
                None if self.needs(id) => State::Failed,
                None => State::Quiet,
            },
            "done" if self.needs(id) => State::Done,
            _ => State::Quiet,
        }
    }

    /// What the agent in a Terminal asks or says, or what goes on with it:
    /// none of one that said nothing, nor of a shell.
    fn said(&self, id: u32) -> Option<String> {
        let facts = self.facts.get(&id)?;
        if self.agent(id).is_none() && !facts.conversation {
            return None;
        }
        if facts.exited.is_some() {
            return Some("Ended".into());
        }
        if let Some(says) = asleep(facts) {
            return Some(says);
        }
        // Its plan's stop says the way it waits, whatever its agent said.
        if let Some(stop) = self.plan_stop(id) {
            let now = crate::core::seconds();
            return Some(stop.line(now, &crate::plan_stop::clock(now)));
        }
        if let Some(waits) = self.waits_on(id) {
            return Some(waits);
        }
        let message = first_line(self.chat_question(id).unwrap_or_else(|| self.message(id)));
        if !message.is_empty() {
            let message = self.workspace_of(id).map_or_else(|| message.to_owned(), |ws| ws.in_a_row(message));
            // What an agent asks is a sentence, however it writes it.
            let mut rest = message.chars();
            return Some(match rest.next() {
                Some(first) if self.state(id) == State::Waiting => first.to_uppercase().chain(rest).collect(),
                _ => message.clone(),
            });
        }
        let says = match (facts.attention_status(), facts.attention_kind()) {
            // A bell says no more than that.
            ("blocked", _) if facts.inferred => "Wants your attention",
            ("blocked", "auth") => "Sign in to continue",
            ("blocked", "permission") => "Needs your approval",
            ("blocked", _) => "Needs your answer",
            ("error", _) => "Stopped with an error",
            _ => return None,
        };
        Some(says.into())
    }

    /// What is told of a Terminal beside its name: what its agent asks or
    /// says, else what runs there, or where.
    fn says(&self, id: u32) -> String {
        if let Some(said) = self.said(id) {
            return said;
        }
        let Some(facts) = self.facts.get(&id) else { return String::new() };
        // An agent that has reported nothing yet has nothing to say.
        if !facts.app.is_empty() && self.agent(id).is_none() && !facts.conversation {
            return String::new();
        }
        let shell = facts.name.is_empty() && (facts.title.is_empty() || facts.title == facts.program) && crate::core::SHELLS.contains(&facts.program.as_str());
        let name = self.name(id);
        if shell || name.is_empty() { self.abbreviate(&facts.folder) } else { name.into_owned() }
    }

    /// For how long the agent in a Terminal has been as it is.
    fn age(&self, id: u32) -> String {
        let since = self.sidebar.since.iter().find(|(terminal, _)| *terminal == id);
        since.map(|&(_, since)| crate::app::shipping::age(crate::core::seconds(), since)).unwrap_or_default()
    }

    /// Whether a Terminal is followed in the list: the agents, from the
    /// moment they are opened until their tab is closed, and any other
    /// program while it wants the user.
    pub(super) fn followed(&self, id: u32) -> bool {
        self.facts.contains_key(&id) && (!self.rings(id) || self.state(id) != State::Quiet || self.needs(id))
    }

    /// Whether a Terminal runs no agent: of what is followed, another program
    /// that only wants the user.
    pub(super) fn rings(&self, id: u32) -> bool {
        let Some(facts) = self.facts.get(&id) else { return true };
        let named = crate::app::new_workspace::agent_title(facts.agent()).is_some() || facts.program == "moonship";
        !named && !self.conversation(id) && self.agent(id).is_none_or(|facts| facts.inferred)
    }

    /// An agent as its row has it. `usual` is the profile that new work starts
    /// with there.
    fn agent_row(&self, id: u32, usual: Option<&str>) -> Agent {
        let (name, state) = (self.name(id).into_owned(), self.state(id));
        let facts = self.facts.get(&id);
        let ended = facts.is_some_and(|facts| facts.exited.is_some());
        let said = self.said(id);
        let told = state.tells() && said.as_ref().is_some_and(|said| *said != name);
        let mut line = if ended { "Ended".into() } else { said.unwrap_or_default() };
        // One that said nothing is told of by its own name, if the row does
        // not say that already.
        if line == name || line.is_empty() {
            line = self.agent_named(id).filter(|agent| *agent != name).unwrap_or_default().to_owned();
        }
        // Marked by its tab, as the Core marks it: a Terminal opened from
        // another workspace goes with its opener's.
        let row = Row::Terminal(self.root(id));
        let (put, touched, muted) = (self.sidebar.list.mark(&row), self.sidebar.list.touched(&row), self.sidebar.list.muted(&row));
        let who = facts.map_or("", Facts::agent);
        Agent {
            terminal: id,
            who: who.to_owned(),
            icon: Icon::agent(who),
            hue: self.profile_of(id).filter(|profile| usual != Some(profile.id.as_str())).and_then(|profile| profile.colour),
            rings: self.rings(id),
            name,
            shared: 0,
            line,
            told,
            age: self.age(id),
            times: self.agent_times(id),
            ago: String::new(),
            state,
            inferred: self.guessed(id),
            put,
            touched,
            muted,
            pinned: self.sidebar.pinned.contains(&id),
            stands: self.chat_stands(id),
            cut: self.was_cut(id),
            chats: self.chat_of(id).is_some(),
        }
    }

    /// Whether a Helper has a row under its opener: an agent as in a tab of
    /// its own, from the moment it is opened until it is closed, and any other
    /// program also while it runs. Never by what one looks at: a row that came
    /// as one went to it, and went as one left, was found by nobody.
    fn helper_shows(&self, id: u32) -> bool {
        self.followed(id) || self.facts.get(&id).is_some_and(|facts| facts.exited.is_none())
    }

    /// The Terminals of a workspace that are tabs of it, in no order: without
    /// the Helpers, each of which has a row and a tab of its own beside its
    /// opener's.
    pub(super) fn without_helpers<'a>(&'a self, ws: &'a Workspace) -> impl Iterator<Item = u32> + 'a {
        let open = |id: u32| ws.terminals.contains(&id) && self.sidebar.contains(id);
        ws.terminals.iter().copied().filter(move |&id| open(id) && !self.parent(id).is_some_and(open))
    }

    /// This computer's workspaces, those of a project together and its own
    /// folder first; then the projects that are on their way, and what is in
    /// none. In which order the list has them is the window's.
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
        for (_, all) in &mut roots {
            all.sort_by_key(|ws| !own(ws));
        }
        let rows: Vec<_> = roots.into_iter().flat_map(|(_, all)| all).collect();
        let order: HashMap<_, _> = self.ids().into_iter().enumerate().map(|(at, id)| (id, at)).collect();
        let mut entries = Vec::with_capacity(rows.len());
        for ws in &rows {
            // One folder stands for its project: any other is a row under it.
            let own = own(ws) && entries.last().is_none_or(|before: &Entry| before.root != ws.root);
            let root = ws.root.as_str();
            entries.push(self.entry(ws, hues[root], own, &order));
        }
        // What is asked for and not made yet belongs to its project too.
        self.begun.borrow_mut().retain(|id, _| self.starting.iter().any(|start| start.id == *id));
        let (loose, starts): (Vec<_>, Vec<_>) = self.starting.iter().partition(|start| start.root.is_empty());
        for start in starts {
            let entry = self.starting(start, hues.get(start.root.as_str()).copied().unwrap_or(0));
            let after = entries.iter().rposition(|entry| entry.root == start.root);
            entries.insert(after.map_or(entries.len(), |at| at + 1), entry);
        }
        // Once its folder is a project, that has its place.
        let coming = self.projects.offers.arriving.iter().filter(|one| !rows.iter().any(|ws| ws.root == one.folder));
        entries.extend(coming.map(|one| self.arriving(one)));
        // Without a project a folder goes with its last tab, as it closes
        // here too.
        let there = |ws: &&Workspace| ws.temp && (ws.terminals.is_empty() || self.open_in(ws).next().is_some());
        entries.extend(listed.iter().filter(there).map(|ws| self.entry(ws, 0, false, &order)));
        entries.extend(loose.into_iter().map(|start| self.starting(start, 0)));
        self.tell_whole(&mut entries);
        entries
    }

    fn starting(&self, start: &starts::Row, hue: usize) -> Entry {
        let begun = *self.begun.borrow_mut().entry(start.id).or_insert_with(crate::core::seconds);
        let temp = start.root.is_empty();
        let who = start.profile.split('@').next().unwrap_or_default();
        let begins = (!who.is_empty()).then(|| {
            let usual = self.projects.usual_in(&start.root);
            let profile = self.projects.profiles.iter().flatten().find(|profile| profile.id == start.profile);
            (who.to_owned(), Icon::agent(who), profile.filter(|profile| usual.as_ref() != Some(&profile.id)).and_then(|profile| profile.colour))
        });
        Entry {
            workspace: String::new(),
            root: start.root.clone(),
            project: if temp { NO_PROJECT.into() } else { start.project.clone() },
            terminal: None,
            letters: if temp { String::new() } else { self.badge(&start.root, &start.project) },
            hue,
            name: start.name.clone(),
            shared: 0,
            aside: if temp { String::new() } else { self.called(&start.root, &start.project) },
            folder: String::new(),
            apart: false,
            on: String::new(),
            issue: String::new(),
            line: start.failed.clone().or_else(|| start.far.clone()).unwrap_or_else(|| "Starting…".into()),
            told: start.failed.is_some(),
            age: String::new(),
            state: if start.failed.is_some() { State::Failed } else { State::Working },
            inferred: false,
            times: Times { wrote: begun, looked: begun },
            ago: String::new(),
            whole: Times::default(),
            shells: 0,
            last: None,
            paged: false,
            own: false,
            archived: false,
            pinned: !temp && self.projects.pinned(&start.root),
            lifted: false,
            agents: vec![],
            helpers: vec![],
            waiting: 0,
            start: Some(start.id),
            begins,
            coming: None,
            put: None,
            muted: false,
            touched: None,
            elsewhere: None,
            project_windowed: !temp && self.project_windowed(&start.root),
            temp,
        }
    }

    /// A project on its way, in the place it will have. Its first words wait
    /// in a chat of their own, whose row says how far it is; with none its
    /// heading does.
    fn arriving(&self, one: &Arriving) -> Entry {
        let percent = self.arrivals.get(&one.id).copied();
        let failed = one.stage == Stage::Failed;
        let (state, line) = match one.stage {
            // The person stopped it themselves.
            Stage::Failed if one.why.is_empty() => (State::Quiet, "Stopped".to_owned()),
            Stage::Failed => (State::Failed, first_line(&one.why).to_owned()),
            Stage::Trust => (State::Waiting, "Do you trust this folder?".to_owned()),
            Stage::Stopping => (State::Working, "Stopping…".to_owned()),
            Stage::Cloning => (State::Working, percent.map_or_else(|| "Cloning…".into(), |percent| format!("Cloning… {percent}%"))),
        };
        let mut agents: Vec<_> = one.terminal.filter(|&id| self.has_terminal(id)).map(|id| self.agent_row(id, self.projects.opens_on(None).as_deref())).into_iter().collect();
        for agent in &mut agents {
            // What its agent asks once the folder is there says more.
            if agent.state != State::Waiting {
                (agent.state, agent.line, agent.told) = (state, line.clone(), true);
            }
        }
        let began = if one.since > 0 { one.since.saturating_add_signed(self.ahead.saturating_neg()) } else { 0 };
        let times = agents.iter().map(|agent| agent.times).fold(Times { wrote: began, looked: began }, Times::or_later);
        let terminal = agents.first().map(|agent| agent.terminal);
        let (letters, hue) = self.tile(&one.folder, &one.title);
        Entry {
            workspace: one.id.clone(),
            root: one.folder.clone(),
            project: one.title.clone(),
            terminal,
            letters,
            hue,
            name: one.title.clone(),
            shared: 0,
            aside: String::new(),
            folder: self.abbreviate(&one.folder),
            apart: false,
            on: String::new(),
            issue: String::new(),
            line,
            told: failed,
            age: String::new(),
            state: if agents.is_empty() { state } else { State::Quiet },
            inferred: false,
            times,
            ago: String::new(),
            whole: times,
            shells: 0,
            last: terminal,
            paged: false,
            own: true,
            archived: false,
            pinned: false,
            lifted: false,
            waiting: agents.iter().filter(|agent| agent.state >= State::PlanNeedsYou).count(),
            agents,
            helpers: vec![],
            start: None,
            begins: None,
            coming: Some(Coming { stage: one.stage, percent }),
            put: None,
            muted: false,
            touched: None,
            elsewhere: None,
            project_windowed: false,
            temp: false,
        }
    }

    /// What its computer says how far a clone is: whether that is new.
    pub fn arrives(&mut self, id: &str, percent: Option<u8>) -> bool {
        self.arrivals.retain(|id, _| self.projects.offers.arriving.iter().any(|one| one.id == *id));
        match percent {
            Some(percent) => self.arrivals.insert(id.to_owned(), percent) != Some(percent),
            None => self.arrivals.remove(id).is_some(),
        }
    }

    /// The clones on their way whose rows are in sight, each by its computer
    /// and its id: they are asked how far they are.
    pub fn arriving_shown(&self) -> Vec<(String, String)> {
        if !self.listed() {
            return Vec::new();
        }
        let (top, bottom) = (self.list_top(), self.list_bottom());
        let seen = self.list.places.iter().filter(|place| place.rect.y < bottom && place.rect.y + place.rect.height > top);
        let mut shown: Vec<_> = seen
            .filter_map(|place| self.list.entry(place.kind))
            .filter(|(group, entry)| group.connected() && entry.coming.as_ref().is_some_and(|coming| coming.stage == Stage::Cloning))
            .map(|(group, entry)| (group.name.clone(), entry.workspace.clone()))
            .collect();
        shown.dedup();
        shown
    }

    /// The letters and the color a project goes by here. One that is still to
    /// come is the next to be added, and has them already.
    pub fn tile(&self, root: &str, project: &str) -> (String, usize) {
        let mark = self.projects.marks.get(root);
        let letters = mark.map(|mark| mark.letters.clone()).filter(|letters| !letters.is_empty()).unwrap_or_else(|| self.badge(root, project));
        let hue = mark.and_then(|mark| mark.hue).unwrap_or_else(|| {
            let hues = hues(&self.projects);
            hues.get(root).copied().unwrap_or_else(|| free_hue(project, &std::array::from_fn(|hue| hues.values().filter(|&&taken| taken == hue).count())))
        });
        (letters, hue)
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

    /// Whether the branch a workspace is on has a row for itself, since several
    /// conversations are on it, each with its own.
    pub(super) fn spreads(&self, ws: &Workspace) -> bool {
        !ws.temp && !own(ws) && ws.folder != ws.root && self.without_helpers(ws).filter(|&id| self.followed(id) && !self.rings(id)).count() > 1
    }

    fn entry(&self, ws: &Workspace, hue: usize, own: bool, order: &HashMap<u32, usize>) -> Entry {
        // A row says how its own goes and leads there. A Helper says and leads
        // to itself, in a row under it: also where it was looked at last, or
        // wants the user.
        let mut tabs: Vec<_> = self.without_helpers(ws).collect();
        tabs.sort_by_key(|id| order.get(id).copied().unwrap_or(usize::MAX));
        let last = self.projects.most_recent(&tabs).or_else(|| tabs.first().copied());
        // The one that asks most of the user speaks for the workspace. Of
        // two that ask the same, the last used does. Where every agent
        // sleeps one of them does, and not a shell beside it.
        let sleeps = |id: u32| self.state(id) == State::Asleep;
        let all_asleep = tabs.iter().any(|&id| sleeps(id)) && tabs.iter().all(|&id| sleeps(id) || !self.followed(id));
        let speaks = tabs.iter().copied().filter(|&id| !all_asleep || sleeps(id)).max_by_key(|&id| (self.state(id), Some(id) == last));
        let state = speaks.map_or(State::Quiet, |id| self.state(id));
        let leaving = self.leaving.contains(&ws.id);
        let usual = self.projects.opens_on(Some(ws).filter(|ws| !ws.temp));
        let usual = usual.as_deref();
        let mut agents: Vec<_> = tabs.iter().copied().filter(|&id| !leaving && self.followed(id)).map(|id| self.agent_row(id, usual)).collect();
        // The piece of work goes by its first agent, and no other program is
        // one for wanting the user.
        agents.sort_by_key(|agent| agent.rings);
        for at in 0..agents.len() {
            let others = agents.iter().enumerate().filter(|(other, _)| *other != at);
            agents[at].shared = others.map(|(_, other)| alike(&agents[at].name, &other.name)).max().unwrap_or(0);
        }
        let helpers = tabs
            .iter()
            .flat_map(|&id| self.helpers_of(id))
            .filter(|&id| !leaving && self.helper_shows(id))
            .map(|id| {
                let mut openers = std::iter::successors(self.parent(id), |&opener| self.parent(opener));
                let under = openers.find(|&opener| agents.iter().any(|agent| agent.terminal == opener));
                // It is put away, muted and pinned with its opener.
                Helper { under, agent: Agent { put: None, touched: None, muted: false, pinned: false, ..self.agent_row(id, usual) } }
            })
            .collect::<Vec<_>>();
        let asks = |state: State| usize::from(state >= State::PlanNeedsYou);
        let waiting = tabs.iter().map(|&id| asks(self.state(id))).chain(helpers.iter().map(|helper| asks(helper.state))).sum();
        let bare = tabs.iter().filter(|&&id| !agents.iter().any(|agent| agent.terminal == id));
        let shells = bare.map(|&id| self.agent_times(id).wrote).max().unwrap_or(0);
        let main = !ws.temp && (own || list::own(ws));
        let called = self.called(&ws.root, &ws.project);
        // The issue it works on, as its branch or name tells it (0.31).
        let issue = crate::projects::issues::of_workspace(&ws.name, ws.on()).filter(|_| !main && !ws.temp && !ws.name.starts_with("Issue #"));
        Entry {
            workspace: ws.id.clone(),
            root: if ws.temp { String::new() } else { ws.root.clone() },
            project: if ws.temp { NO_PROJECT.into() } else { ws.project.clone() },
            // A press goes back to where the user was, unless one wants them.
            terminal: if matches!(state, State::Asleep | State::Quiet | State::Waking | State::Working) { last } else { speaks },
            letters: if ws.temp { String::new() } else { self.badge(&ws.root, &ws.project) },
            hue,
            name: match agents.first() {
                _ if main => called.clone(),
                _ if self.spreads(ws) => branch_name(ws).to_owned(),
                Some(first) if !first.rings && !ws.temp => first.name.clone(),
                _ => ws.name.clone(),
            },
            // What it shares with another project's name is of the name.
            shared: if main && called == ws.project { ws.shared_prefix } else { 0 },
            aside: match main {
                true => ws.on().to_owned(),
                false if ws.temp => String::new(),
                false => called,
            },
            folder: self.abbreviate(&ws.folder),
            apart: ws.folder != ws.root,
            on: if ws.temp || ws.folder == ws.root { String::new() } else { super::super::text_field::visible(branch_of(ws).unwrap_or(NO_BRANCH)) },
            issue: issue.map(|issue| format!("#{issue}")).unwrap_or_default(),
            line: if leaving {
                "Deleting…".into()
            } else {
                speaks.map(|id| self.says(id)).filter(|line| !line.is_empty()).unwrap_or_else(|| self.abbreviate(&ws.folder))
            },
            told: leaving,
            age: speaks.filter(|&id| !leaving && self.followed(id)).map(|id| self.age(id)).unwrap_or_default(),
            state: if leaving { State::Working } else { state },
            inferred: speaks.is_some_and(|id| self.guessed(id)),
            times: self.workspace_times(ws),
            ago: String::new(),
            whole: Times::default(),
            shells,
            last,
            paged: self.browsers.keys().any(|key| self.workspace_id(key) == Some(ws.id.as_str())),
            // Without a project each agent has a row, as in a project's folder.
            own: own || ws.temp,
            archived: !ws.temp && self.projects.archived(&ws.root),
            pinned: !ws.temp && self.projects.pinned(&ws.root),
            lifted: tabs.iter().any(|id| self.sidebar.pinned.contains(id)),
            agents,
            helpers,
            waiting,
            start: None,
            begins: None,
            coming: None,
            put: (!own && !ws.temp).then(|| Row::Workspace(ws.id.clone())).and_then(|row| self.sidebar.list.mark(&row)),
            muted: self.sidebar.list.muted(&Row::Workspace(ws.id.clone())),
            touched: self.sidebar.list.touched(&Row::Workspace(ws.id.clone())),
            elsewhere: if leaving { None } else { self.elsewhere(&ws.id) },
            project_windowed: !ws.temp && self.project_windowed(&ws.root),
            temp: ws.temp,
        }
    }

    /// What the window tells of this computer to the others' lists. The
    /// list of a window that holds less than all has the rows of that, also
    /// where their project is archived.
    pub fn group(&self, name: &str, status: &str, detail: &str) -> Group {
        let all = self.holds == Holds::Everything;
        let mut rows = self.entries();
        if !all {
            rows.retain(|entry| self.holds.lists(entry));
            for entry in &mut rows {
                entry.archived = false;
            }
        }
        Group {
            name: name.to_owned(),
            status: status.to_owned(),
            detail: detail.to_owned(),
            rows,
            bare: all && self.projects.ready && !self.projects.saved().any(Workspace::has_git),
            told: self.projects.ready,
            keeper: String::new(),
            heard: 0,
            unread: self.projects.unread(),
        }
    }

    /// The rows of the computer in front as they are now, in place of what the
    /// list had of it. Until its projects are told there is what was kept of
    /// it, where anything was; and nothing any more once the person
    /// disconnected it.
    fn own_group(&self, had: &Group) -> Group {
        if !self.projects.ready && had.heard > 0 && !had.told {
            return Group { unread: self.projects.unread(), ..had.clone().until_told() };
        }
        let mut group = Group { keeper: had.keeper.clone(), ..self.group(&had.name, &had.status, &had.detail) };
        if group.left() {
            group.rows.clear();
        }
        group
    }

    /// What the list has of every computer.
    pub fn listed_groups(&self) -> &[Group] {
        &self.list.groups
    }

    /// Of a Terminal of a computer that does not answer: who gave it its
    /// number, and the workspace it is in, as they were told last.
    pub fn told_last(&self, computer: &str, id: u32) -> Option<(String, Option<String>)> {
        let group = self.list.groups.iter().find(|group| group.name == computer && group.lost())?;
        let helps = |entry: &Entry| entry.helpers.iter().any(|helper| helper.terminal == id);
        let entry = group.rows.iter().find(|entry| entry.agents().any(|agent| agent == id) || entry.terminal == Some(id) || entry.last == Some(id) || helps(entry))?;
        Some((group.keeper.clone(), Some(entry.workspace.clone()).filter(|id| !id.is_empty())))
    }

    /// Takes in what every computer's projects are now. Whether any of it is
    /// new, or stands elsewhere by the time alone: this is asked once a
    /// second, and a window that draws for nothing keeps the memory of its
    /// frames.
    pub fn groups_changed(&mut self, active: &str, mut groups: Vec<Group>) -> bool {
        // The one in front fills in its own rows.
        if let Some(group) = groups.iter_mut().find(|group| group.name == active) {
            *group = self.own_group(group);
        }
        let now = crate::core::seconds();
        for group in &mut groups {
            // One the person let go of leaves at once.
            if group.left() {
                group.rows.clear();
            }
            group.tell(now);
        }
        if self.list.active == active && self.list.groups == groups && !self.order_moves() {
            return false;
        }
        self.list.active = active.to_owned();
        self.list.groups = groups;
        self.lay_out(self.size, self.scale);
        true
    }

    /// The project whose heading, or the tile that opens its drawer or the
    /// sign at its end, is at a point: its menu is the project's.
    pub fn heading_at(&self, x: f64, y: f64) -> Option<Heading> {
        let kind = self.place_at(x, y)?.kind;
        if !matches!(kind, Kind::Project(..) | Kind::Arrow(..) | Kind::Sign(..)) {
            return None;
        }
        let (group, first) = self.list.entry(kind)?;
        if first.temp || first.coming.is_some() {
            return None;
        }
        Some(Heading {
            computer: group.name.clone(),
            root: first.root.clone(),
            name: first.heading().to_owned(),
            own: first.own.then(|| first.workspace.clone()),
        })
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
        self.list.unread.then(|| (Icon::Agent, concat!("What’s new in ", version!()).into(), Notice::News))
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

    /// What a press on the row of that number does, for the keys ⌘1 to ⌘9.
    pub fn row_action(&self, number: usize) -> Option<Action> {
        self.list.action(*self.numbered().get(number)?)
    }

    /// The number of the row called `name`, a computer's and its own, as the
    /// control channel tells them: none where no key goes to it.
    pub fn row_numbered(&self, name: &str) -> Option<usize> {
        self.numbered().into_iter().take(9).filter_map(|kind| self.list.entry(kind)).position(|(group, entry)| format!("{}.{}", group.name, word(&entry.name)) == name)
    }

    /// The rows those keys go to, in the list's order. A drawer that is shut
    /// and a line of older rows give no other row its number; what left the
    /// list has none: an archived workspace, an archived project while those
    /// are not shown, and what a task's row stands for.
    fn numbered(&self) -> Vec<Kind> {
        let mut rows = Vec::new();
        for drawer in &self.list.drawers {
            let first = &self.list.groups[drawer.group].rows[drawer.first];
            // A project's own folder counts where its heading stands.
            match first {
                Entry { coming: Some(_), .. } => rows.push(Kind::Project(drawer.group, drawer.first)),
                Entry { own: true, temp: false, .. } => rows.push(Kind::Entry(drawer.group, drawer.first)),
                _ => {}
            }
            for kind in drawer.rows.iter().copied().chain(self.put_away(drawer.group, drawer.first)) {
                match kind {
                    // Without a project a folder does where its first row is.
                    _ if first.temp => {
                        let folder = kind.of().map(|(group, row)| Kind::Entry(group, row));
                        rows.extend(folder.filter(|folder| !rows.contains(folder)));
                    }
                    Kind::Entry(..) => rows.push(kind),
                    // One whose agents each have a row counts where the first
                    // of those is.
                    Kind::Agent(group, row, _) if row != drawer.first => rows.extend(Some(Kind::Entry(group, row)).filter(|work| !rows.contains(work))),
                    _ => {}
                }
            }
        }
        rows
    }

    /// The tab a press on the row of a workspace shows, by its id.
    pub fn row_opens(&self, workspace: &str) -> Option<u32> {
        self.entries().iter().find(|row| row.workspace == workspace)?.opens()
    }

    /// Shows the archived projects, or leaves them out again.
    pub fn show_archived(&mut self) {
        self.list.archived = !self.list.archived;
        self.lay_out_list();
    }

    /// "1 archived · Show", or "· Hide" while they are shown (0.31).
    fn archived_words(&self, count: usize) -> String {
        format!("{count} archived · {}", if self.list.archived { "Hide" } else { "Show" })
    }

    pub fn scroll_list(&mut self, dy: f64, precise: bool) -> bool {
        // They look for something themselves.
        self.list.reveal = false;
        let before = self.list.scroll;
        let points = if precise { dy } else { dy * 51. };
        self.list.scroll = crate::between(before - points * self.scale, 0., self.list.most);
        if before.round() == self.list.scroll.round() {
            return false;
        }
        self.lay_out_list();
        true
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
        // What stands a step in has the room at its left too.
        let row = |kind| matches!(kind, Kind::Entry(..) | Kind::Agent(..) | Kind::Helper(..) | Kind::Member(..) | Kind::Task(..) | Kind::Older(..) | Kind::Shelf(..));
        self.list.places.iter().rev().find(|place| place.rect.contains(if row(place.kind) { x.max(f64::from(place.rect.x)) } else { x }, y))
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
            return self.place_tip(place.kind).map(Cow::Owned);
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

    /// What the pointer resting on a place of the list says.
    fn place_tip(&self, kind: Kind) -> Option<String> {
        let together = |said: &[&str]| said.iter().filter(|said| !said.is_empty()).copied().collect::<Vec<_>>().join(" · ");
        // Why it stands over others that were written in later.
        let held = |pinned: bool| if pinned { "Pinned" } else { "" };
        Some(match kind {
            Kind::Folder => "Open a project folder to start work in it".into(),
            Kind::Task(_, task) => {
                let task = self.tasks.get(task)?;
                together(&[&task.name, &task.count, &task.last])
            }
            Kind::Project(at, first) => {
                let (group, entry) = self.list.entry(kind)?;
                let tip = together(&[&entry.tip(true), self.computer_of(at).unwrap_or_default(), held(entry.pinned), self.unstarted_tip(at, first)]);
                // What it says while its computer does not answer, and while it
                // is on its way.
                let lost = group.state();
                let goes = if group.lost() { &lost } else if entry.coming.is_some() { &entry.line } else { "" };
                let pulls = self.pulls_told(&entry.workspace).filter(|_| entry.own && !entry.temp).unwrap_or_default();
                [tip.as_str(), goes, &pulls].into_iter().filter(|line| !line.is_empty()).collect::<Vec<_>>().join("\n")
            }
            Kind::Entry(..) => {
                let (group, entry) = self.list.entry(kind)?;
                if entry.start.is_some() {
                    return Some(together(&[&entry.name, &entry.line]));
                }
                // What it does now is told here alone, unless it wants the
                // person.
                let does = entry.one().map_or(entry.line.as_str(), |first| first.line.as_str());
                let lost = group.state();
                let does = if group.lost() { &lost } else if does == entry.folder { "" } else { does };
                let who = entry.one().and_then(|first| self.agent_there(group, first)).unwrap_or_default();
                let pulls = self.pulls_told(&entry.workspace).unwrap_or_default();
                let does = together(&[if who == does { "" } else { &who }, does]);
                let stands = entry.one().map_or_else(String::new, |first| self.stands_tip(kind, first));
                [together(&[&entry.tip(false), held(entry.lifted), &stands]).as_str(), &does, &pulls].into_iter().filter(|line| !line.is_empty()).collect::<Vec<_>>().join("\n")
            }
            Kind::Agent(_, _, at) => {
                let (group, entry) = self.list.entry(kind)?;
                let agent = entry.agents.get(at)?;
                // Without a project it says in which folder it is.
                let folder = if entry.temp { entry.folder.as_str() } else { "" };
                let window = entry.elsewhere.filter(|_| entry.temp).unwrap_or_default();
                self.agent_tip(group, agent, &[folder, window, held(agent.pinned && entry.each()), &self.stands_tip(kind, agent)])
            }
            Kind::Helper(_, _, at) => {
                let (group, entry) = self.list.entry(kind)?;
                let helper = entry.helpers.get(at)?;
                self.agent_tip(group, helper, &[&self.stands_tip(kind, helper)])
            }
            Kind::Arrow(at, first) => {
                let (_, entry) = self.list.entry(kind)?;
                format!("{} {}", if self.list.opened.contains(&(at, first)) { "Fold" } else { "Show what is in" }, entry.heading())
            }
            Kind::Add(..) => {
                let (group, entry) = self.list.entry(kind)?;
                if entry.temp { format!("New Work on {}", group.title()) } else { format!("New Work in {}", entry.heading()) }
            }
            Kind::Sign(_, first) => {
                let (group, _) = self.list.entry(kind)?;
                group.leads_to(&group.sum(first))?
            }
            Kind::Older(..) => "Show those you did not write to for long".into(),
            Kind::Shelf(..) | Kind::Quick(..) => self.tidy_tip(kind)?,
            Kind::Team(..) | Kind::Member(..) => self.team_tip(kind)?,
            Kind::Archived(_) => if self.list.archived { "Leave the archived projects out" } else { "Show the archived projects" }.into(),
            // They say what they are.
            Kind::Nothing | Kind::ShowAll | Kind::Unread(_) | Kind::AskAgain(_) | Kind::Recover(..) => return None,
        })
    }

    /// Why the list of a computer did not come, with which that is where
    /// there are several, in lines as wide as the list.
    fn unread_lines(&self, at: usize) -> Vec<String> {
        let Some((group, (why, ..))) = self.list.groups.get(at).and_then(|group| Some((group, group.unread.as_ref()?))) else { return vec![] };
        let words = if self.list.groups.len() > 1 { format!("{}: {why}", group.title()) } else { why.clone() };
        crate::app::tasks_page::lines_of(&words, Style::Message, self.side() - self.px(40.), UNREAD_LINES, self.scale)
    }

    /// What the button under that says: also that somebody pressed it.
    fn ask_again_words(&self, at: usize) -> &'static str {
        let asks = self.list.groups.get(at).and_then(|group| group.unread.as_ref()).is_some_and(|(_, asks, _)| *asks);
        if asks { "Trying again…" } else { crate::app::computers::TRY_AGAIN }
    }

    /// Who an agent is, by its profile where that is not its own: of the
    /// computer in front, whose profiles are known here.
    fn agent_there(&self, group: &Group, agent: &Agent) -> Option<String> {
        let here = || self.profile_title(agent.terminal).filter(|_| group.name == self.list.active);
        here().or_else(|| crate::app::new_workspace::agent_title(&agent.who)).filter(|title| *title != agent.name).map(str::to_owned)
    }

    fn agent_tip(&self, group: &Group, agent: &Agent, beside: &[&str]) -> String {
        let who = self.agent_there(group, agent).unwrap_or_default();
        let lost = group.state();
        let line = if group.lost() { &lost } else { agent.line.as_str() };
        let said: Vec<&str> = [agent.name.as_str()].into_iter().chain(beside.iter().copied()).chain([if who == line { "" } else { who.as_str() }, line]).filter(|said| !said.is_empty()).collect();
        said.join(" · ")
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

    pub(super) fn describe_list(&self, out: &mut String) {
        let _ = writeln!(out, "active-computer {} 0 0 0 0", self.list.active);
        // How each other computer is, which its projects show by their look.
        for group in self.list.groups.iter().filter(|group| group.name != "local") {
            let _ = writeln!(out, "computer-way {} {}", group.name, group.status);
        }
        if !self.listed() {
            return;
        }
        self.describe_windowed(out);
        for place in &self.list.places {
            if let Some((on, (group, entry))) = self.list.on(place.kind).zip(self.list.entry(place.kind)) {
                let _ = writeln!(out, "row-on {}.{} {} {on}", group.name, word(&entry.name), place.rect);
            }
        }
        self.describe_keyed(out);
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
            self.describe_place(place, out);
        }
        // What each of the keys for rows goes to, also where it has no line of
        // its own.
        out.push_str("numbered");
        for (group, entry) in self.numbered().into_iter().take(9).filter_map(|kind| self.list.entry(kind)) {
            let _ = write!(out, " {}.{}", group.name, word(&entry.name));
        }
        out.push('\n');
        self.describe_tidy(out);
        self.describe_stands(out);
    }

    /// A place of the list for a test: what it is, of which computer and what
    /// it is called, where it is, and what it says.
    fn describe_place(&self, place: &Place, out: &mut String) {
        let rect = place.rect;
        let of = |what: &str| self.list.entry(place.kind).map(|(group, entry)| format!("{what} {}.{} {rect}", group.name, word(entry.heading())));
        let line = match place.kind {
            Kind::Task(_, task) => self.tasks.get(task).map(|task| format!("task {} {rect} {} | {} | {}{}", task.id, task.name, task.count, task.last, if task.failed { " failed" } else { "" })),
            Kind::Folder => Some(format!("open-folder {} {rect}", self.list.active)),
            Kind::Nothing => Some(format!("list-nothing {} {rect} {}", self.list.active, self.list.seeing.filter.nothing())),
            Kind::ShowAll => Some(format!("button list-show-all {rect} {}", tidy::SHOW_ALL)),
            Kind::Unread(at) => self.list.groups.get(at).map(|group| format!("list-unread {} {rect} {}", group.name, self.unread_lines(at).join(" "))),
            Kind::AskAgain(at) => self.list.groups.get(at).map(|group| format!("button list-ask-again {rect} {} {}", group.name, self.ask_again_words(at))),
            Kind::Recover(at, new) => self.list.groups.get(at).map(|group| format!("button list-recover-{} {rect} {} {}", if new { "new" } else { "copy" }, group.name, Recover::words(new))),
            Kind::Archived(count) => Some(format!("list-archived {} {rect} {}", self.list.active, self.archived_words(count))),
            Kind::Older(..) => of("older").map(|line| format!("{line} {}", self.older_words(place.kind))),
            Kind::Add(..) => of("project-new"),
            Kind::Sign(_, first) => of("project-sign").zip(self.list.entry(place.kind)).map(|(line, (group, _))| format!("{line} {}", group.sum(first).state.word())),
            // Whether its drawer is open, how many are in it, and what goes on
            // there.
            Kind::Arrow(at, first) => of("fold").map(|line| {
                let how = if self.list.opened.contains(&(at, first)) { "open" } else { "folded" };
                format!("{line} {how} {} {}", self.count_in(at, first), self.list.groups[at].sum(first).state.word())
            }),
            // Its own folder has no other row than the heading. And of every
            // project how its drawer is, and on which computer it says it is.
            Kind::Project(at, first) => self.list.entry(place.kind).and_then(|(group, entry)| {
                let line = match entry {
                    Entry { coming: Some(_), .. } => format!("coming {}.{} {rect} {} | {}", group.name, word(&entry.name), entry.state.word(), entry.line),
                    Entry { own: true, temp: false, .. } => self.describe_workspace(group, entry, rect),
                    _ => of("project")?,
                };
                let how = if group.lost() { "lost" } else if self.list.opened.contains(&(at, first)) { "open" } else { "shut" };
                let said = self.list.drawer(at, first).map(|drawer| drawer.ago.as_str()).filter(|ago| !ago.is_empty()).unwrap_or("-");
                Some(format!("{line}\n{} {how} {said} {}", of("heading")?, self.computer_of(at).map_or_else(|| "-".to_owned(), word)))
            }),
            Kind::Entry(..) => self.list.entry(place.kind).map(|(group, entry)| match entry.start {
                Some(id) => format!("starting {}.{id} {rect} {} {} | {}", group.name, entry.state.word(), entry.name, entry.line),
                None => self.describe_workspace(group, entry, rect),
            }),
            Kind::Agent(_, _, at) => self.list.entry(place.kind).and_then(|(group, entry)| {
                let agent = entry.agents.get(at)?;
                let lit = if self.in_front(place.kind) { "front" } else { "back" };
                let age = if agent.age.is_empty() { "-" } else { &agent.age };
                Some(format!("agent {}.{} {rect} {} {lit} {age} {} | {}", group.name, agent.terminal, agent.state.word(), agent.name, agent.line))
            }),
            Kind::Helper(_, _, at) => self.list.entry(place.kind).and_then(|(group, entry)| {
                let helper = entry.helpers.get(at)?;
                Some(format!("helper {}.{} {rect} {} {} | {}", group.name, helper.terminal, helper.state.word(), helper.name, helper.line))
            }),
            // Described with what is tidy, and with what the chats say.
            Kind::Shelf(..) | Kind::Quick(..) | Kind::Team(..) | Kind::Member(..) => None,
        };
        if let Some(line) = line {
            let _ = writeln!(out, "{line}");
        }
    }

    fn describe_workspace(&self, group: &Group, entry: &Entry, rect: Rect) -> String {
        // In front is the workspace of what the Main area shows, whichever row
        // of it is lit.
        let front = if group.name == self.list.active && self.holds_front(entry) { "front" } else { "back" };
        // A folder without a project, where shells alone are open in it.
        if entry.temp {
            return format!("temp {}.{} {rect} {} {front} {} | {}", group.name, word(&entry.name), entry.state.word(), entry.terminal.unwrap_or(0), entry.line);
        }
        let mut line = format!("workspace {}.{} {rect} {} {front} {} {} | {}", group.name, word(&entry.name), entry.state.word(), entry.terminal.unwrap_or(0), word(&entry.aside), entry.line);
        if let Some((held, _)) = self.held_in(&entry.workspace) {
            let _ = write!(line, "\nworkspace-held {}.{} {rect} {held}", group.name, word(&entry.name));
        }
        line
    }
}

/// A name as one word, for a test.
fn word(text: &str) -> String {
    text.replace(char::is_whitespace, "_")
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
        bar.starting.push(starts::Row { id: 7, root: "/code/someone".into(), project: "someone".into(), name: "Write it down".into(), folder: String::new(), agent: String::new(), profile: String::new(), far: None, failed: None });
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
            let kind = words.next().filter(|kind| ["workspace", "project", "temp", "agent", "helper", "coming", "older"].contains(kind))?;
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

    /// Says how many seconds ago the person last wrote to each of these, as a
    /// computer that keeps that tells it.
    pub(super) fn wrote(bar: &mut Bar, ago: &[(u32, u64)]) {
        let now = crate::core::seconds();
        let one = |&(id, ago): &(u32, u64)| crate::rows::Wrote { kind: Of::Terminal, key: id.to_string(), wrote: now - ago, looked: now - ago };
        bar.sidebar.wrote = ago.iter().map(one).collect();
        bar.sidebar.tells_wrote = true;
    }

    /// What a press on a project's name does.
    fn leads(project: &str, terminal: Option<u32>) -> Option<Action> {
        Some(Action::Project { computer: "local".into(), project: format!("/code/{project}"), terminal })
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
    fn every_agent_has_a_row_under_its_project_the_one_written_to_last_on_top_and_a_shell_has_none() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2, 3, 4, 6]), ("orbit", "/ws/flaky", "Flaky test", "ms/flaky-test", &[5])]);
        agent(&mut bar, 3, "working", "Running cargo test");
        agent(&mut bar, 1, "idle", "Looks right");
        agent(&mut bar, 5, "blocked", "Allow edit?");
        bar.facts.insert(2, Facts { id: 2, program: "zsh".into(), ..Facts::default() });
        // Opened to run an agent, it is there before that says a word.
        bar.facts.insert(4, Facts { id: 4, program: "codex".into(), ..Facts::default() });
        agent(&mut bar, 6, "working", "");
        bar.facts.get_mut(&6).unwrap().exited = Some(0);
        wrote(&mut bar, &[(1, 600), (3, 60), (4, 1200), (5, 300), (6, 30_000)]);
        let rows = shown(&mut bar);
        let placed: Vec<_> = rows.iter().map(|(name, x, height, _)| (name.as_str(), *x, *height)).collect();
        // The project's own folder is its heading, and what is in it stands a
        // step in, in one column. A line under a name is for the branch it is
        // on, and one more for what is said to the person.
        assert_eq!(placed, [("workspace orbit", 10, 30), ("agent 3", 36, 28), ("workspace Flaky_test", 36, 56), ("agent 1", 36, 28), ("agent 4", 36, 28), ("agent 6", 36, 28)]);
        assert_eq!(rows[3].3, "quiet front - Claude Code | Looks right");
        assert_eq!(rows[4].3, "quiet back - Codex | ");
        assert_eq!(rows[5].3, "quiet back - Claude Code | Ended");
        // A bell is worth a row while it rings, whatever program rang it.
        bar.facts.insert(2, Facts { id: 2, program: "make".into(), status: "blocked".into(), inferred: true, ..Facts::default() });
        assert!(names(&mut bar).contains(&"agent 2".to_owned()));
        // A chat is an agent before it has any name.
        bar.facts.insert(2, Facts { id: 2, program: "moonship".into(), conversation: true, ..Facts::default() });
        assert!(names(&mut bar).contains(&"agent 2".to_owned()));
        bar.facts.insert(2, Facts { id: 2, program: "make".into(), ..Facts::default() });
        assert!(!names(&mut bar).contains(&"agent 2".to_owned()));
    }

    /// Asleep an agent rests as any other: nothing stands at its end but how
    /// long ago the person wrote to it, and its tip says that it sleeps.
    #[test]
    fn an_agent_asleep_rests_as_any_other_turns_on_its_way_back_and_says_why_it_did_not_wake() {
        use crate::asleep::{ASLEEP, FOLDER_GONE, NOT_WOKEN, WAKING};
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2])]);
        agent(&mut bar, 2, "working", "Reading retry.rs");
        wrote(&mut bar, &[(1, 7200), (2, 60)]);
        // The icon at the end of the first agent's row, and all its words with
        // their inks.
        let drawn = |bar: &mut Bar, theme: &str| {
            shown(bar);
            let theme = Theme::named(theme).unwrap();
            let row = bar.list.places.iter().find(|place| place.kind == Kind::Agent(0, 0, 0)).unwrap().rect;
            let mut marks = vec![];
            bar.list_marks(&theme, &mut marks);
            let inside = |y: i32| (row.y..row.y + row.height).contains(&y);
            let icon = marks.iter().rev().find_map(|mark| match mark {
                Mark::Icon { icon, x, y, side, color } if *x > row.x + row.width / 2 && inside(*y) => Some((*icon, *x, *side, *color)),
                _ => None,
            });
            let mut words: Vec<_> = marks.iter().filter_map(|mark| if let Mark::Label { text, color, x, y, .. } = mark { inside(*y).then(|| (*x, *y, text.to_string(), *color)) } else { None }).collect();
            // From the left, one line under the other.
            words.sort_by_key(|(x, y, ..)| (*x, *y));
            (row.height, icon, words.into_iter().map(|(_, _, text, ink)| (text, ink)).collect::<Vec<_>>())
        };
        for look in ["dark", "light"] {
            let theme = Theme::named(look).unwrap();
            let c = &theme.chrome;
            agent(&mut bar, 1, "idle", "Fixed the login test");
            let rest = drawn(&mut bar, look);
            assert_eq!((rest.0, rest.1, rest.2.last()), (28, None, Some(&("2h".to_owned(), c.tertiary))));
            sleeps(&mut bar, 1, ASLEEP, "Fixed the login test\nand the one beside it");
            assert_eq!((bar.state(1), drawn(&mut bar, look)), (State::Asleep, rest.clone()));
            let (x, y) = middle(&bar, "agent local.1").unwrap();
            assert_eq!(bar.list_tip(x, y).as_deref(), Some("Claude Code · Asleep · Fixed the login test"));
            // On its way back it turns.
            sleeps(&mut bar, 1, WAKING, "");
            assert_eq!((bar.state(1), bar.says(1).as_str()), (State::Waking, "Waking…"));
            let (height, icon, words) = drawn(&mut bar, look);
            let (turns, at, side, ink) = icon.unwrap();
            assert_eq!((height, turns, ink, words), (28, Icon::Spinner(0), tint(c.secondary, 255), rest.2[..1].to_vec()));
            // One that did not come back failed, and says why.
            sleeps(&mut bar, 1, NOT_WOKEN, FOLDER_GONE);
            let why = "It did not wake: Its folder is no longer there.";
            assert_eq!((bar.state(1), bar.says(1).as_str(), bar.banner_words(1).as_str()), (State::Failed, why, why));
            let (height, icon, words) = drawn(&mut bar, look);
            assert_eq!((height, icon), (42, Some((Icon::Problem, at, side, tint(c.status[4], 255)))));
            assert_eq!(words[1], (why.to_owned(), theme.status_label("error")));
        }
        // One that said nothing sleeps without a word more, and nothing turns
        // for it.
        sleeps(&mut bar, 1, ASLEEP, "");
        assert_eq!(bar.says(1), "Asleep");
        agent(&mut bar, 2, "idle", "Read");
        shown(&mut bar);
        assert!(!bar.list_turns());
        sleeps(&mut bar, 1, WAKING, "");
        shown(&mut bar);
        assert!(bar.list_turns());
    }

    #[test]
    fn an_answer_or_a_failure_nobody_looked_at_keeps_its_sign_while_its_agent_sleeps_and_then_gives_way_to_the_moon() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1])]);
        sleeps(&mut bar, 1, crate::asleep::ASLEEP, "Fixed the login test");
        bar.facts.get_mut(&1).unwrap().status = "done".into();
        bar.sidebar.unseen = vec![1];
        assert_eq!((bar.state(1), bar.says(1).as_str()), (State::Done, "Asleep · Fixed the login test"));
        assert!(Filter::NeedsYou.passes(bar.state(1), 0, 1));
        bar.sidebar.unseen.clear();
        assert_eq!(bar.state(1), State::Asleep);
        assert!(!Filter::NeedsYou.passes(State::Asleep, 0, 1) && !Filter::Working.passes(State::Asleep, 0, 1));
        // So does a failure: its Core tells an error until somebody read it.
        let failed = |bar: &mut Bar, status: &str| {
            let facts = bar.facts.get_mut(&1).unwrap();
            (facts.status, facts.sleep_says) = (status.into(), "API Error: 529".into());
        };
        failed(&mut bar, "error");
        bar.sidebar.unseen = vec![1];
        assert_eq!((bar.state(1), bar.says(1).as_str()), (State::Failed, "Asleep · API Error: 529"));
        assert!(Filter::NeedsYou.passes(bar.state(1), 0, 1) && !bar.guessed(1));
        bar.looked = Some(1);
        assert_eq!(bar.state(1), State::Asleep);
        (bar.looked, bar.sidebar.unseen) = (None, Vec::new());
        failed(&mut bar, "idle");
        assert_eq!((bar.state(1), bar.says(1).as_str()), (State::Asleep, "Asleep · API Error: 529"));
    }

    /// A failure calls for the person until they looked: from then on the row
    /// stands as any other, and holds no drawer open; its Terminal still says
    /// what went wrong.
    #[test]
    fn a_failure_one_has_looked_at_is_red_no_more() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1])]);
        agent(&mut bar, 1, "error", "Claude is overloaded at the moment.");
        bar.sidebar.unseen = vec![1];
        assert_eq!((bar.state(1), bar.entries()[0].waiting), (State::Failed, 1));
        assert!(Filter::NeedsYou.passes(bar.state(1), 0, 1));
        // While it is in front, and once its computer has it as seen.
        bar.looked = Some(1);
        assert_eq!(bar.state(1), State::Quiet);
        (bar.looked, bar.sidebar.unseen) = (None, Vec::new());
        assert_eq!((bar.state(1), bar.entries()[0].waiting, bar.says(1).as_str()), (State::Quiet, 0, "Claude is overloaded at the moment."));
        assert!(!Filter::NeedsYou.passes(bar.state(1), 0, 1));
        // The next one is news again.
        bar.sidebar.unseen = vec![1];
        assert_eq!(bar.state(1), State::Failed);
        // An agent that did not wake up stays as it is: nothing it was asked
        // is done until it does.
        sleeps(&mut bar, 1, crate::asleep::NOT_WOKEN, "Its folder is no longer there.");
        bar.sidebar.unseen.clear();
        assert_eq!(bar.state(1), State::Failed);
    }

    #[test]
    fn a_workspace_and_a_project_sleep_only_where_every_agent_in_them_does() {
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
            let flaky = group.rows.iter().find(|row| row.workspace == "id-Flaky test").unwrap();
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
        let entry = bar.entries().iter().position(|row| row.workspace == "id-Flaky test").unwrap();
        assert_eq!(told(&bar), (State::Waiting, "Which port?".into(), Some(3), State::Waiting, Some((entry, Some(3)))));
        // A project without an agent does not sleep: it rests.
        let rows = bar.entries();
        let notes = rows.iter().position(|row| row.name == "notes").unwrap();
        let group = Group { rows, ..Group::local() };
        assert_eq!(group.sum(notes).state, State::Quiet);
    }

    #[test]
    fn a_rows_buttons_take_the_end_of_its_line_and_its_name_stays_as_it_is() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1]), ("orbit", "/ws/flaky", "Flaky test", "ms/flaky-test", &[5])]);
        agent(&mut bar, 5, "working", "Reading");
        bar.pulls = crate::app::pull_marks::parse(r#"{"version":1,"pulls":[{"workspace":"id-Flaky test","number":128,"title":"Draw less","url":"https://github.com/team/orbit/pull/128","state":"open","checks":"failing"}]}"#).unwrap();
        shown(&mut bar);
        let theme = Theme::named("dark").unwrap();
        let row = bar.list.places.iter().find(|place| matches!(place.kind, Kind::Entry(..))).unwrap().rect;
        let drawn = |bar: &Bar| {
            let mut marks = vec![];
            bar.list_marks(&theme, &mut marks);
            let inside = |y: i32| (row.y..row.y + row.height).contains(&y);
            let words: Vec<(String, i32)> = marks.iter().filter_map(|mark| if let Mark::Label { text, x, y, .. } = mark { inside(*y).then(|| (text.to_string(), *x)) } else { None }).collect();
            let icons: Vec<Icon> = marks.iter().filter_map(|mark| if let Mark::Icon { icon, y, .. } = mark { inside(*y).then_some(*icon) } else { None }).collect();
            (words, icons)
        };
        let (still, signs) = drawn(&bar);
        assert_eq!((still.iter().map(|(text, _)| text.as_str()).collect::<Vec<_>>(), signs), (vec!["#128", "Flaky test", "ms/flaky-test"], vec![Icon::Claude, Icon::Spinner(0), Icon::Close, Icon::Branch]));
        // Under the pointer its buttons stand there; what it is stays told.
        bar.pointer = middle(&bar, "workspace local.Flaky_test");
        assert_eq!(drawn(&bar), (still[1..].to_vec(), vec![Icon::Claude, Icon::Branch, Icon::Check, Icon::Clock]));
    }

    /// The mark a conversation will have stands at the head of its row from the
    /// moment it was asked for, also of one that could not be started; a
    /// Terminal alone has that of a shell.
    #[test]
    fn what_is_starting_has_the_mark_of_its_agent_from_the_first_moment() {
        use super::drawing::Lead;
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1])]);
        let profile = |id: &str, colour| crate::app::new_tab::Profile { id: id.into(), colour, ..Default::default() };
        bar.projects.profiles = Some(vec![profile("claude", Some(1)), profile("claude@work", Some(4)), profile("codex", None)]);
        let mut lead = |profile: &str, failed: bool| {
            let root = "/code/orbit".to_owned();
            bar.starting = vec![starts::Row { id: 7, root, project: "orbit".into(), name: "New".into(), folder: String::new(), agent: String::new(), profile: profile.into(), far: None, failed: failed.then(|| "No room".into()) }];
            shown(&mut bar);
            let row = bar.list.places.iter().find(|place| bar.list.entry(place.kind).is_some_and(|(_, entry)| entry.start.is_some())).unwrap().kind;
            match bar.row_says(row, false).unwrap().lead {
                Lead::Agent(who, icon, hue) => format!("{who} {icon:?} {hue:?}"),
                lead => format!("{lead:?}"),
            }
        };
        // The one that new work starts with there has no colour of its own.
        assert_eq!(lead("claude", false), "claude Claude None");
        assert_eq!(lead("claude@work", false), "claude Claude Some(4)");
        assert_eq!(lead("codex", true), "codex Codex None");
        assert_eq!(lead("", false), "Shell");
    }

    /// A project that is a folder with several repositories is on the branch
    /// that all of them are on, and so is a piece of work in them.
    #[test]
    fn several_repositories_on_one_branch_are_told_by_it_and_by_none_once_they_part() {
        let mut bar = listing(&[("orbit", "", "orbit", "", &[]), ("orbit", "/ws/search", "Search", "", &[1, 2])]);
        [1, 2].iter().for_each(|&id| agent(&mut bar, id, "idle", "Ready"));
        let told = |bar: &mut Bar, branches: [&str; 2]| {
            for ws in &mut bar.projects.workspaces {
                let one = |name: &str, branch: &str| crate::app::projects::Repository { name: name.into(), folder: format!("{}/{name}", ws.folder), branch: branch.into(), ..Default::default() };
                ws.repositories = vec![one("app", branches[0]), one("server", branches[1])];
            }
            shown(bar);
            let entries = bar.entries();
            (bar.branch_told(&entries[0]).map(str::to_owned), entries[1].name.clone())
        };
        assert_eq!(told(&mut bar, ["ms/search", "ms/search"]), (Some("ms/search".into()), "ms/search".into()));
        assert_eq!(told(&mut bar, ["ms/search", "main"]), (None, "Search".into()));
    }

    /// What stands on top without its time saying so has a pin after its
    /// name; and the branch of a project's own folder is told where one can
    /// read it, not cut to a letter.
    #[test]
    fn a_pin_says_why_something_stands_on_top_and_a_branch_is_told_only_where_one_can_read_it() {
        let long = "a-project-with-a-long-name";
        let mut bar = listing(&[(long, "", long, "release-notes", &[]), (long, "/ws/one", "One", "one", &[1]), (long, "/ws/two", "Two", "two", &[2]), ("orbit", "", "orbit", "release-notes", &[3])]);
        [1, 2, 3].iter().for_each(|&id| agent(&mut bar, id, "idle", "Ready"));
        wrote(&mut bar, &[(1, 60), (2, 7200), (3, 30)]);
        let theme = Theme::named("dark").unwrap();
        let drawn = |bar: &mut Bar, what: fn(&Place) -> bool| {
            shown(bar);
            let mut marks = vec![];
            bar.list_marks(&theme, &mut marks);
            let line = |rect: Rect| {
                let inside = |y: i32| (rect.y..rect.y + rect.height).contains(&y);
                let words = marks.iter().filter_map(|mark| if let Mark::Label { text, y, .. } = mark { inside(*y).then(|| text.to_string()) } else { None });
                let pins = marks.iter().filter(|mark| matches!(mark, Mark::Icon { icon: Icon::Pin, y, .. } if inside(*y))).count();
                (words.collect::<Vec<_>>(), pins)
            };
            bar.list.places.iter().filter(|place| what(place)).map(|place| line(place.rect)).collect::<Vec<_>>()
        };
        let heads = |bar: &mut Bar| drawn(bar, |place| matches!(place.kind, Kind::Project(..)));
        let rows = |bar: &mut Bar| drawn(bar, |place| matches!(place.kind, Kind::Entry(..))).into_iter().map(|(words, pins)| (words[1].clone(), pins)).collect::<Vec<_>>();
        let says = |bar: &mut Bar, word: &str| heads(bar).into_iter().find(|(words, _)| words.iter().any(|one| one.contains(word))).unwrap();
        assert_eq!(heads(&mut bar).iter().map(|(_, pins)| *pins).collect::<Vec<_>>(), [0, 0]);
        assert_eq!(rows(&mut bar), [("One".to_owned(), 0), ("Two".to_owned(), 0)]);
        // A short name leaves its branch room, a long one a letter or two.
        assert!(says(&mut bar, "orbit").0.contains(&"release-notes".to_owned()));
        assert!(!says(&mut bar, "a-project").0.iter().any(|word| word.starts_with("rel") || word.ends_with("notes")), "{:?}", heads(&mut bar));
        // The project whose agent was written to longer ago is on top, and the
        // older of its two rows.
        bar.projects.pinned_roots.insert(format!("/code/{long}"));
        bar.sidebar.pinned = vec![2];
        let told = heads(&mut bar);
        assert!(told[0].0.iter().any(|word| word.starts_with("a-project")), "{told:?}");
        assert_eq!(told.iter().map(|(_, pins)| *pins).collect::<Vec<_>>(), [1, 0]);
        assert_eq!(rows(&mut bar), [("Two".to_owned(), 1), ("One".to_owned(), 0)]);
        let tip = |what: &str| middle(&bar, what).and_then(|(x, y)| bar.list_tip(x, y)).unwrap().into_owned();
        assert_eq!([format!("heading local.{long}"), "workspace local.Two".into(), "workspace local.One".into(), "heading local.orbit".into()].map(|what| tip(&what).contains("Pinned")), [true, true, false, false]);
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
        // Nobody wrote there yet, so it is shut.
        shown(&mut bar);
        let root = bar.projects.workspaces[0].root.clone();
        bar.turn_drawer("local", &root);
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

    /// A hundred projects, each with a shell, in a window that shows fewer.
    pub(super) fn long_list() -> Bar {
        let rows: Vec<(String, [u32; 1])> = (1..=100).map(|n| (format!("p{n}"), [n])).collect();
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
        for id in [50, 51, 75, 74, 10, 100, 1] {
            bar.look_at(id);
            shown(&mut bar);
            let row = bar.list.places.iter().find(|place| bar.in_front(place.kind)).unwrap().rect;
            let (above, below) = bar.list.goes_on();
            let clear = |goes_on: bool| if goes_on { bar.fade() } else { 0 };
            assert!(row.y >= bar.list_top() + clear(above) && row.y + row.height <= bar.list_bottom() - clear(below), "{id}: {row:?}");
        }
    }

    /// What is in front is not lost from sight as it goes elsewhere in the
    /// list, and one that has no row yet comes into sight with it. Nothing else
    /// takes the list from where the person moved it.
    #[test]
    fn what_is_in_front_comes_into_sight_where_it_goes_to_and_with_its_row() {
        let mut bar = long_list();
        (1..=100).for_each(|id| agent(&mut bar, id, "idle", ""));
        // All of them rest but for those told: nobody wrote there for a day.
        let since = |told: &[(u32, u64)]| -> Vec<(u32, u64)> {
            let rest = (1..=100).map(|id| (id, 86_400 + 60 * u64::from(id))).filter(|(id, _)| told.iter().all(|one| one.0 != *id));
            rest.chain(told.iter().copied()).collect()
        };
        let lit = |bar: &Bar| {
            let row = bar.list.places.iter().find(|place| bar.in_front(place.kind))?.rect;
            Some(row.y >= bar.list_top() && row.y + row.height <= bar.list_bottom())
        };
        wrote(&mut bar, &since(&[]));
        shown(&mut bar);
        bar.touch(false);
        bar.look_at(90);
        shown(&mut bar);
        assert!(bar.list.scroll > 1000. && lit(&bar) == Some(true));
        // They shut its drawer and write there: it goes to the top, and the
        // list goes with it.
        bar.turn_drawer("local", "/code/p90");
        shown(&mut bar);
        assert!(bar.list.scroll > 1000. && lit(&bar) == Some(true));
        wrote(&mut bar, &since(&[(90, 0)]));
        shown(&mut bar);
        assert_eq!((bar.list.scroll, lit(&bar)), (0., Some(true)));
        // They look for something further down, and meanwhile another goes to
        // the top, as one that is written in on a phone.
        assert!(bar.scroll_list(-1500., true));
        wrote(&mut bar, &since(&[(90, 9), (50, 5)]));
        shown(&mut bar);
        assert_eq!((bar.list.scroll, lit(&bar)), (1500., Some(false)));
        // A chat is begun in no project. It has its row there from the first
        // moment on, and nothing says that its folder is a project.
        bar.starting = vec![starts::Row { id: 7, root: String::new(), project: String::new(), name: "Why is the disk full".into(), folder: "/home".into(), agent: "Claude Code".into(), profile: String::new(), far: None, failed: None }];
        assert_eq!(names(&mut bar)[..3], ["project No_Project", "workspace p50", "agent 50"]);
        assert!(bar.describe().contains(" working Why is the disk full | Starting…\n"));
        assert_eq!((bar.list.scroll, lit(&bar)), (1500., Some(false)));
        // Its Terminal comes, and only then does that row go.
        let temp = Workspace { id: "t".into(), root: "/home".into(), project: "home".into(), folder: "/home".into(), name: "Home".into(), terminals: vec![200], temp: true, ..bar.projects.workspaces[0].clone() };
        bar.projects.workspaces.push(temp);
        bar.sidebar.rows.push(Node::Terminal(200));
        bar.projects.index();
        agent(&mut bar, 200, "working", "Reading");
        bar.look_at(200);
        wrote(&mut bar, &since(&[(90, 9), (50, 5), (200, 0)]));
        shown(&mut bar);
        assert_eq!(lit(&bar), Some(true));
        bar.starting.clear();
        shown(&mut bar);
        assert_eq!((bar.list.scroll, lit(&bar)), (0., Some(true)));
        // An hour without a hand on it: whoever comes back finds the list at
        // what is in front.
        assert!(bar.scroll_list(-1500., true));
        bar.list.order.touch(crate::core::seconds() - 3601);
        wrote(&mut bar, &since(&[(90, 9), (50, 5), (200, 2), (7, 1)]));
        assert!(bar.order_moves());
        shown(&mut bar);
        assert_eq!(lit(&bar), Some(true));
    }

    /// Going to what is in sight on another computer moves nothing in the
    /// list: that one has the whole of the same window for it.
    #[test]
    fn the_list_stays_as_what_is_in_sight_on_another_computer_comes_in_front() {
        let mut bar = long_list();
        (1..=100).for_each(|id| agent(&mut bar, id, "idle", ""));
        wrote(&mut bar, &(1..=100).map(|id| (id, 60 * u64::from(id))).collect::<Vec<_>>());
        let mut there = listing(&[("ingest", "", "ingest", "main", &[1])]);
        agent(&mut there, 1, "idle", "");
        wrote(&mut there, &[(1, 60 * 20 + 30)]);
        let other = there.group("workbench", "online", "12 ms");
        bar.lay_out((1280, 800), 1.);
        bar.groups_changed("local", vec![Group::local(), other.clone()]);
        assert!(bar.scroll_list(-1000., true));
        let row = |bar: &Bar| bar.list.places.iter().find(|place| matches!(place.kind, Kind::Agent(..)) && bar.list.entry(place.kind).is_some_and(|(group, _)| group.name == "workbench")).unwrap().rect;
        let stood = (bar.list.scroll, row(&bar));
        assert!(stood.1.y > bar.list_top() + 200 && stood.1.y + stood.1.height < bar.list_bottom() - 60, "{stood:?}");
        let here = bar.group("local", "online", "");
        there.inherit(&mut bar);
        there.groups_changed("workbench", vec![here, other]);
        there.lay_out((1280, 800), 1.);
        assert!(there.list.places.iter().any(|place| there.in_front(place.kind)));
        assert_eq!((there.list.scroll, row(&there)), stood);
    }

    #[test]
    fn work_with_one_agent_is_one_row_and_a_branch_with_several_has_its_own_with_each_a_step_in_under_it() {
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
        assert_eq!(rows(&mut bar)[1..3], [row("workspace Flaky_test", 36, 42), row("helper 3", 62, 28)]);
        // With two of them the branch has a row for itself, by its own name,
        // which says nothing to the person. They stand under it, and a Helper
        // under the one that opened it.
        agent(&mut bar, 2, "blocked", "Which port?");
        let under = [row("workspace ms/flaky-test", 36, 28), row("agent 1", 62, 28), row("helper 3", 88, 28), row("agent 2", 62, 42), row("workspace Plain", 36, 42)];
        assert_eq!(rows(&mut bar)[1..], under);
        // A press on each leads to its own, and one on the branch to the one
        // they were in last.
        assert_eq!((press(&bar, "workspace local.ms/flaky-test"), press(&bar, "agent local.1"), press(&bar, "agent local.2")), (open("Flaky test", Some(1)), goes_to(1), goes_to(2)));
        agent(&mut bar, 1, "blocked", "Allow edit?");
        assert_eq!(rows(&mut bar)[1..3], [row("workspace ms/flaky-test", 36, 28), row("agent 1", 62, 42)]);
        // The room at the left of a row is the row's.
        let agent = bar.list.places.iter().find(|place| matches!(place.kind, Kind::Agent(..))).unwrap().rect;
        assert_eq!(bar.list_action_at(12., f64::from(agent.y + agent.height / 2)), goes_to(1));
    }

    /// On a branch in a folder of its own: which one, its name does not say.
    #[test]
    fn a_row_says_the_branch_it_is_on_under_its_name_unless_that_is_its_name() {
        let mut bar = listing(&[
            ("orbit", "", "orbit", "next", &[1]),
            ("orbit", "/code/orbit", "Beside it", "next", &[2]),
            ("orbit", "/ws/flaky", "Flaky test", "ms/flaky-test", &[3]),
            ("orbit", "/ws/plain", "ms/plain", "ms/plain", &[4]),
            ("orbit", "/ws/moves", "Move the tests", "", &[5]),
        ]);
        for id in 1..=5 {
            agent(&mut bar, id, "idle", "Ready");
        }
        wrote(&mut bar, &[1, 2, 3, 4, 5].map(|id| (id, 60)));
        bar.projects.workspaces[1].own = false;
        bar.projects.workspaces[4].git = true;
        let height = |bar: &mut Bar, row: &str| {
            let rows = shown(bar);
            rows.iter().find(|(name, ..)| name == row).unwrap_or_else(|| panic!("{row}: {rows:?}")).2
        };
        let said = |bar: &Bar| -> Vec<String> {
            let scene = bar.describe();
            scene.lines().filter_map(|line| line.strip_prefix("row-on ")).map(|line| line.splitn(6, ' ').enumerate().filter(|(at, _)| matches!(at, 0 | 5)).map(|(_, word)| word).collect::<Vec<_>>().join(" ")).collect()
        };
        assert_eq!(["agent 1", "workspace Beside_it", "workspace Flaky_test", "workspace ms/plain", "workspace Move_the_tests"].map(|row| height(&mut bar, row)), [28, 28, 42, 28, 42]);
        // Git stands on none in the middle of a rebase: the row keeps its line.
        assert_eq!(said(&bar), ["local.Flaky_test ms/flaky-test", "local.Move_the_tests No branch"]);
        // What is said to the person has a line of its own under that.
        agent(&mut bar, 3, "blocked", "Allow edit?");
        assert_eq!(height(&mut bar, "workspace Flaky_test"), 56);
        let theme = Theme::named("dark").unwrap();
        let row = bar.list.places.iter().find(|place| bar.list.on(place.kind) == Some("ms/flaky-test")).unwrap().rect;
        let mut marks = vec![];
        bar.list_marks(&theme, &mut marks);
        let words: Vec<_> = marks.iter().filter_map(|mark| if let Mark::Label { text, y, .. } = mark { (row.y..row.y + row.height).contains(y).then(|| (text.to_string(), y - row.y)) } else { None }).collect();
        let at = |word: &str| words.iter().find(|(text, _)| text == word).unwrap().1;
        assert!(at("Flaky test") < at("ms/flaky-test") && at("ms/flaky-test") < at("Allow edit?"), "{words:?}");
        // In several repositories it is the one all are on, or else the
        // first's.
        let of = |name: &str, branch: &str| crate::app::projects::Repository { name: name.into(), branch: branch.into(), ..Default::default() };
        bar.projects.workspaces[4].git = false;
        for (branches, says) in [(["ms/a", "ms/a"], "ms/a"), (["ms/a", "ms/b"], "ms/a"), (["", "ms/b"], "ms/b")] {
            bar.projects.workspaces[4].repositories = vec![of("web", branches[0]), of("api", branches[1])];
            shown(&mut bar);
            assert_eq!(said(&bar)[1], format!("local.Move_the_tests {says}"));
        }
    }

    /// Where a picture of another app's window goes while a shell is in
    /// front. What was put away is of use only where there is nothing else.
    #[test]
    fn the_conversation_last_written_in_is_one_that_is_there_on_any_computer_that_answers() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2, 3, 4])]);
        assert_eq!(bar.last_written(), None);
        for id in [1, 2, 3] {
            agent(&mut bar, id, "idle", "Ready");
        }
        bar.facts.insert(4, Facts { id: 4, program: "zsh".into(), ..Facts::default() });
        wrote(&mut bar, &[(1, 600), (2, 60), (3, 7200), (4, 5)]);
        shown(&mut bar);
        assert_eq!(bar.last_written(), Some(("local", 2)));
        let done = Placed { put: Put::Done, at: 100, why: crate::rows::Why::Person };
        bar.sidebar.list = crate::rows::Told { marks: vec![(crate::rows::Row::Terminal(2), done)], ..Default::default() };
        shown(&mut bar);
        assert_eq!(bar.last_written(), Some(("local", 1)));
        let mut there = listing(&[("ingest", "", "ingest", "main", &[7])]);
        agent(&mut there, 7, "idle", "Ready");
        wrote(&mut there, &[(7, 300)]);
        for (way, last) in [("online", ("workbench", 7)), ("offline", ("local", 1))] {
            let other = there.group("workbench", way, "");
            bar.groups_changed("local", vec![Group::local(), other]);
            assert_eq!(bar.last_written(), Some(last), "{way}");
        }
    }

    #[test]
    fn a_press_on_a_row_goes_to_its_agent_and_one_on_a_projects_name_to_the_conversation_last_written_in() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2, 3]), ("orbit", "/ws/flaky", "Flaky test", "ms/flaky-test", &[4]), ("orbit", "/ws/plain", "Plain", "ms/plain", &[]), ("notes", "", "notes", "", &[])]);
        agent(&mut bar, 1, "working", "Running cargo test");
        agent(&mut bar, 2, "blocked", "Allow edit?");
        bar.facts.insert(3, Facts { id: 3, program: "zsh".into(), ..Facts::default() });
        agent(&mut bar, 4, "done", "Pushed");
        wrote(&mut bar, &[(1, 120), (2, 600), (4, 60)]);
        bar.look_at(3);
        shown(&mut bar);
        assert_eq!(press(&bar, "agent local.2"), goes_to(2));
        assert_eq!(press(&bar, "workspace local.Flaky_test"), open("Flaky test", Some(4)));
        // Whichever row that is; its "+" is where new work is written, and
        // back to where the person was in its own folder goes the number of
        // the keys.
        assert_eq!(press(&bar, "workspace local.orbit"), leads("orbit", Some(4)));
        assert_eq!(press(&bar, "project-new local.orbit"), page("orbit"));
        assert_eq!(bar.row_action(0), open("orbit", Some(3)));
        // Nothing is open in this one: it is told so, and nothing is opened
        // for it here. The same of a project of which nothing is.
        assert_eq!(press(&bar, "workspace local.Plain"), open("Plain", None));
        assert_eq!(press(&bar, "workspace local.notes"), leads("notes", None));
        // Its row is lit for the agent in front, and the heading for a shell
        // of the project, which has no row.
        let lit = |bar: &Bar| bar.list.places.iter().filter(|place| bar.in_front(place.kind)).map(|place| place.kind).collect::<Vec<_>>();
        bar.look_at(2);
        shown(&mut bar);
        assert_eq!(lit(&bar), [Kind::Agent(0, 0, 1)]);
        bar.look_at(3);
        shown(&mut bar);
        assert_eq!(lit(&bar), [Kind::Project(0, 0)]);
        bar.look_at(4);
        shown(&mut bar);
        assert_eq!(lit(&bar), [Kind::Entry(0, 1)]);
        // Where no agent is, its name leads to the Terminal looked at last.
        bar.facts.retain(|&id, _| id == 3);
        for id in [1, 2, 4] {
            bar.facts.insert(id, Facts { id, program: "zsh".into(), ..Facts::default() });
        }
        wrote(&mut bar, &[(1, 120), (2, 600), (3, 90), (4, 300)]);
        bar.projects.remember(2);
        shown(&mut bar);
        assert_eq!(press(&bar, "workspace local.orbit"), leads("orbit", Some(2)));
    }

    #[test]
    fn a_shut_project_tells_how_many_are_in_it_and_its_sign_goes_to_the_one_that_wants_the_person() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2]), ("orbit", "/ws/flaky", "Flaky test", "ms/flaky-test", &[3]), ("notes", "", "notes", "", &[])]);
        agent(&mut bar, 1, "working", "Running cargo test");
        agent(&mut bar, 2, "idle", "Looks right");
        agent(&mut bar, 3, "blocked", "Allow edit?");
        wrote(&mut bar, &[(1, 60), (2, 120), (3, 180)]);
        shown(&mut bar);
        // There is nothing to open where nothing is in it.
        assert_eq!(press(&bar, "fold local.notes"), None);
        assert_eq!((bar.drawer_open("local", "/code/orbit"), bar.drawer_open("local", "/code/notes")), (Some(true), None));
        // Open, each one in it has its own sign and its own row.
        assert_eq!(press(&bar, "project-sign local.orbit"), None);
        let Some(Action::Fold { computer, project }) = press(&bar, "fold local.orbit") else { panic!() };
        bar.turn_drawer(&computer, &project);
        assert_eq!(names(&mut bar), ["workspace orbit", "workspace notes"]);
        assert!(bar.describe().lines().any(|line| line.starts_with("fold local.orbit ") && line.ends_with(" folded 3 waiting")));
        assert_eq!(press(&bar, "project-sign local.orbit"), goes_to(3));
        assert_eq!(press(&bar, "workspace local.orbit"), leads("orbit", Some(1)));
        let (x, y) = middle(&bar, "project-sign local.orbit").unwrap();
        assert_eq!(bar.list_tip(x, y).as_deref(), Some("Go to Flaky test · Allow edit?"));
        assert_eq!(bar.heading_at(x, y).map(|heading| heading.root).as_deref(), Some("/code/orbit"));
        // It is drawn once in the list, where it is pressed, with the pointer
        // on the row and without: what comes in under the pointer stands
        // beside it.
        let side = bar.width() as i32;
        let signs = |bar: &Bar| {
            let marks = bar.marks(&Theme::named("dark").unwrap());
            marks.iter().filter_map(|mark| if let Mark::Icon { icon: Icon::Question, x, .. } = mark { (*x < side).then_some(*x) } else { None }).collect::<Vec<_>>()
        };
        let still = signs(&bar);
        assert_eq!(still.len(), 1);
        for what in ["workspace local.orbit", "project-sign local.orbit", "project-new local.orbit"] {
            bar.pointer = middle(&bar, what);
            assert_eq!(signs(&bar), still, "{what}");
        }
        bar.pointer = None;
        let across = |what: &str| told_at(&bar.describe(), &format!("{what} local.orbit ")).map(|(_, r)| (r.x, r.x + r.width)).unwrap();
        let (sign, plus) = (across("project-sign"), across("project-new"));
        assert!(plus.1 <= sign.0, "{plus:?} {sign:?}");
        // What is gone to is in sight: its drawer opens where it stands. Shut
        // over it, the heading is lit for what is in front there, and the
        // numbers of the keys stay as they were.
        bar.look_at(3);
        assert_eq!((names(&mut bar).len(), bar.drawer_open("local", "/code/orbit")), (5, Some(true)));
        bar.turn_drawer("local", "/code/orbit");
        shown(&mut bar);
        assert!(bar.list.places.iter().any(|place| place.kind == Kind::Project(0, 0) && bar.in_front(place.kind)));
        assert_eq!(bar.row_action(1), open("Flaky test", Some(3)));
        // With nobody waiting there is nobody to go to: one at work turns,
        // and is no button.
        agent(&mut bar, 3, "idle", "Done");
        bar.projects.remember(2);
        shown(&mut bar);
        assert_eq!(press(&bar, "project-sign local.orbit"), None);
        assert_eq!(bar.row_action(0), open("orbit", Some(2)));
        // An answer nobody read is gone to as a question is.
        agent(&mut bar, 1, "idle", "Built");
        agent(&mut bar, 2, "done", "Looks right");
        bar.sidebar.unseen.push(2);
        shown(&mut bar);
        assert_eq!(press(&bar, "project-sign local.orbit"), goes_to(2));
        // So is new work that was not made. While it is made, it asks
        // nothing, whoever has an answer beside it.
        let start = |failed: Option<&str>| starts::Row { id: 7, root: "/code/orbit".into(), project: "orbit".into(), name: "Write it down".into(), folder: String::new(), agent: String::new(), profile: String::new(), far: None, failed: failed.map(str::to_owned) };
        bar.starting = vec![start(None)];
        // The person wrote there again, so its drawer is open by itself.
        shown(&mut bar);
        assert_eq!(bar.drawer_open("local", "/code/orbit"), Some(true));
        bar.turn_drawer("local", "/code/orbit");
        shown(&mut bar);
        assert_eq!(press(&bar, "project-sign local.orbit"), None);
        bar.starting = vec![start(Some("The disk is full."))];
        shown(&mut bar);
        assert_eq!(press(&bar, "project-sign local.orbit"), Some(Action::Starting(7)));
    }

    #[test]
    fn a_task_whose_project_has_no_folder_in_the_list_stands_under_its_name_all_the_same() {
        let mut bar = listing(&[("orbit", "/ws/flaky", "Flaky test", "ms/flaky-test", &[1])]);
        agent(&mut bar, 1, "working", "Reading retry.rs");
        let rows = shown(&mut bar);
        assert_eq!(rows.iter().map(|(name, ..)| name.as_str()).collect::<Vec<_>>(), ["project orbit", "workspace Flaky_test"]);
        // Its name leads to what is in it as any project's does, and its tile
        // shuts its drawer.
        assert_eq!(press(&bar, "project local.orbit"), leads("orbit", Some(1)));
        assert_eq!(press(&bar, "project-new local.orbit"), page("orbit"));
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
    fn a_row_tells_for_how_long_it_has_been_as_it_is_or_when_the_person_wrote_there_and_is_drawn_again_when_that_changes() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2])]);
        agent(&mut bar, 1, "working", "Running cargo test");
        agent(&mut bar, 2, "idle", "Looks right");
        let now = crate::core::seconds();
        bar.sidebar.since = vec![(1, now - 4 * 60 - 5), (2, now - 60)];
        wrote(&mut bar, &[(1, 600), (2, 3700)]);
        let ages = |bar: &mut Bar| {
            shown(bar);
            let rows = bar.list.places.iter().filter(|place| matches!(place.kind, Kind::Agent(..)));
            rows.map(|place| bar.row_says(place.kind, false).unwrap().age.to_owned()).collect::<Vec<_>>()
        };
        assert_eq!(ages(&mut bar), ["4m", "1h"]);
        assert!(!bar.groups_changed("local", vec![Group::local()]));
        bar.sidebar.since[0].1 = now - 3 * 3600;
        assert!(bar.groups_changed("local", vec![Group::local()]));
        assert_eq!(ages(&mut bar), ["3h", "1h"]);
        wrote(&mut bar, &[(1, 600), (2, 7300)]);
        assert!(bar.groups_changed("local", vec![Group::local()]));
        assert_eq!(ages(&mut bar), ["3h", "2h"]);
    }

    #[test]
    fn the_time_and_the_sign_of_every_row_under_a_project_stand_at_one_line() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2]), ("orbit", "/ws/scroll", "Fix the scroll", "ms/scroll", &[3])]);
        for id in [1, 2, 3] {
            agent(&mut bar, id, "working", "Reading");
        }
        bar.sidebar.since = [1, 2, 3].map(|id| (id, crate::core::seconds() - 245)).to_vec();
        shown(&mut bar);
        let marks = bar.marks(&Theme::named("dark").unwrap());
        let side = bar.width() as i32;
        let times: Vec<i32> = marks.iter().filter_map(|mark| if let Mark::Label { text, style: Style::Age, x, .. } = mark { (text == "4m").then_some(*x) } else { None }).collect();
        let signs: Vec<i32> = marks.iter().filter_map(|mark| if let Mark::Icon { icon: Icon::Spinner(_), x, .. } = mark { (*x < side).then_some(*x) } else { None }).collect();
        assert!(times.len() == 3 && times.iter().all(|x| *x == times[0]), "{times:?}");
        assert!(signs.len() == 3 && signs.iter().all(|x| *x == signs[0]), "{signs:?}");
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
        bar.sidebar.unseen = vec![2];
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
            assert!(super::super::tidy::Filter::Working.passes(State::Plan, 0, 1) && !super::super::tidy::Filter::NeedsYou.passes(State::Plan, 0, 1));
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
            assert!(super::super::tidy::Filter::NeedsYou.passes(State::PlanNeedsYou, 0, 1) && !super::super::tidy::Filter::Working.passes(State::PlanNeedsYou, 0, 1));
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
        bar.sidebar.unseen = vec![3];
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
    fn the_projects_of_all_computers_are_one_list_by_when_the_person_last_wrote_there() {
        let quiet = |rows: &[(&str, &str, &str, &str, &[u32])], ago: &[(u32, u64)]| {
            let mut bar = listing(rows);
            ago.iter().for_each(|&(id, _)| agent(&mut bar, id, "idle", "Looks right"));
            wrote(&mut bar, ago);
            bar
        };
        let mut bar = quiet(&[("orbit", "", "orbit", "main", &[1]), ("atlas", "", "atlas", "main", &[2])], &[(1, 600), (2, 7200)]);
        let there = quiet(&[("ingest", "", "ingest", "main", &[1]), ("orbit", "", "orbit", "main", &[2])], &[(1, 3600), (2, 60)]);
        let groups = vec![Group::local(), there.group("workbench", "online", "12 ms"), there.group("attic", "offline", "Offline")];
        bar.lay_out((1280, 800), 1.);
        bar.groups_changed("local", groups.clone());
        let scene = bar.describe();
        let told = |kind: &str, at: usize| scene.lines().filter(|line| line.starts_with(kind)).map(|line| line.split(' ').nth(at).unwrap()).collect::<Vec<_>>();
        assert_eq!(told("workspace ", 1), ["workbench.orbit", "local.orbit", "workbench.ingest", "local.atlas"]);
        // Each says which computer it is on, this one too.
        let here = word(HERE);
        assert_eq!(told("heading ", 8), ["workbench", &here, "workbench", &here]);
        // The same number on two computers is two places.
        let rows: Vec<_> = (0..4).map(|n| bar.row_action(n).unwrap()).collect();
        assert_eq!(rows[0], Action::Open { computer: "workbench".into(), workspace: "id-orbit".into(), terminal: Some(2) });
        assert_eq!(rows[3], Action::Open { computer: "local".into(), workspace: "id-atlas".into(), terminal: Some(2) });
        assert!(bar.row_action(4).is_none());
        assert_eq!(press(&bar, "workspace workbench.ingest"), Some(Action::Project { computer: "workbench".into(), project: "/code/ingest".into(), terminal: Some(1) }));
        assert_eq!(press(&bar, "project-new workbench.ingest"), Some(Action::Add { computer: "workbench".into(), project: "/code/ingest".into() }));
        assert_eq!(press(&bar, "agent workbench.1"), Some(Action::Agent { computer: "workbench".into(), terminal: 1 }));
        // A press finds what is drawn there wherever the list is scrolled, and
        // nothing under the foot.
        bar.lay_out((1280, 340), 1.);
        assert!(bar.scroll_list(-60., true));
        let (x, below) = middle(&bar, "workspace local.atlas").unwrap();
        assert!(below >= f64::from(bar.list_bottom()) || bar.list_action_at(x, below).is_some());
        // The foot's first button is Computers, where its icon stands.
        assert_eq!(press(&bar, "button computers"), Some(Action::Computers));
        // With one computer alone nothing says which.
        bar.lay_out((1280, 800), 1.);
        bar.groups_changed("local", groups[..1].to_vec());
        assert!(bar.describe().lines().filter(|line| line.starts_with("heading ")).all(|line| line.ends_with(" -")));
    }

    #[test]
    fn the_number_keys_count_no_row_that_left_the_list() {
        use crate::rows::{Mark as Placed, Row, Told, Why};
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1]), ("orbit", "/w/old", "old", "old", &[2]), ("orbit", "/w/run", "run", "run", &[3]), ("orbit", "/w/fix", "fix", "fix", &[4]), ("atlas", "", "atlas", "main", &[5]), ("notes", "", "notes", "main", &[6])]);
        wrote(&mut bar, &[(1, 60), (2, 120), (3, 180), (4, 240), (5, 300), (6, 360)]);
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
        // shutting a drawer takes no number away.
        bar.show_archived();
        bar.turn_drawer("local", "/code/orbit");
        assert_eq!(goes(&mut bar), [1, 4, 5, 6]);
    }

    /// The agent in Terminal 1 opened these as its Helpers, which are in its
    /// workspace, as its Core tells it.
    pub(super) fn helps(bar: &mut Bar, helpers: &[(u32, u32)]) {
        let mut layout = crate::layout::Layout::default();
        bar.ids().into_iter().filter(|&id| bar.parent(id).is_none()).for_each(|id| layout.add(id));
        helpers.iter().for_each(|&(helper, opener)| layout.add_helper(helper, opener));
        bar.sidebar.helpers = layout.sidebar().helpers;
        for &(helper, opener) in helpers {
            let ws = bar.projects.workspaces.iter_mut().find(|ws| ws.terminals.contains(&opener)).unwrap();
            ws.terminals.retain(|&id| id != helper);
            ws.terminals.push(helper);
        }
        bar.projects.index();
    }

    #[test]
    fn a_helper_is_listed_until_it_is_closed_and_no_look_changes_the_list() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1])]);
        agent(&mut bar, 1, "working", "Asking codex");
        helps(&mut bar, &[(2, 1)]);
        agent(&mut bar, 2, "working", "Reading render.rs");
        let helpers = |bar: &Bar| bar.entries()[0].helpers.iter().map(|h| (h.terminal, h.line.clone())).collect::<Vec<_>>();
        assert_eq!(helpers(&bar), [(2, "Reading render.rs".into())]);
        // Its answer nobody read, then read; and whatever is in front.
        for (status, line, unseen) in [("done", "Looks right", vec![2]), ("idle", "Looks right", vec![])] {
            agent(&mut bar, 2, status, line);
            bar.sidebar.unseen = unseen;
            for front in [1, 2, 1] {
                bar.look_at(front);
                assert_eq!(helpers(&bar), [(2, line.into())], "{status} {front}");
                assert_eq!(names(&mut bar), ["workspace orbit", "agent 1", "helper 2"], "{status} {front}");
            }
        }
        // Its program ended: it is there to be read, until it is closed.
        bar.facts.get_mut(&2).unwrap().exited = Some(0);
        assert_eq!(helpers(&bar), [(2, "Ended".into())]);
        // One that a Helper asks is listed once, under the same agent.
        agent(&mut bar, 2, "idle", "Looks right");
        helps(&mut bar, &[(2, 1), (3, 2)]);
        agent(&mut bar, 3, "working", "Running the tests");
        assert_eq!(helpers(&bar), [(2, "Looks right".into()), (3, "Running the tests".into())]);
        // Another program is there while it runs, a look or none.
        helps(&mut bar, &[(4, 1)]);
        bar.facts.insert(4, Facts { id: 4, program: "node".into(), title: "npm run dev".into(), ..Facts::default() });
        assert_eq!(bar.entries()[0].helpers.iter().map(|h| h.terminal).collect::<Vec<_>>(), [4]);
        bar.facts.get_mut(&4).unwrap().exited = Some(0);
        for front in [1, 4] {
            bar.look_at(front);
            assert!(bar.entries()[0].helpers.is_empty(), "{front}");
        }
    }

    /// Of a piece of work with one agent, whose row led to the tab used last:
    /// a Helper is none of its tabs.
    #[test]
    fn a_row_leads_to_its_own_conversation_whichever_helper_of_it_was_looked_at_or_wants_the_person() {
        let mut bar = listing(&[("game", "", "game", "", &[]), ("game", "", "Name the game", "", &[1])]);
        bar.projects.workspaces[1].own = false;
        agent(&mut bar, 1, "working", "Asking two others");
        helps(&mut bar, &[(2, 1), (3, 1)]);
        agent(&mut bar, 2, "idle", "Too long");
        let goes = |bar: &mut Bar| {
            let rows = names(bar);
            assert_eq!(rows, ["workspace game", "workspace Name_the_game", "helper 2", "helper 3"], "{:?}", bar.focus());
            let ws = bar.projects.workspaces[1].clone();
            (press(bar, "workspace local.Name_the_game"), press(bar, "helper local.2"), bar.row_opens(&ws.id), bar.workspace_terminal(&ws))
        };
        let helper = |terminal| Some(Action::Helper { computer: "local".into(), terminal });
        for (status, unseen) in [("working", vec![]), ("done", vec![3]), ("blocked", vec![3]), ("error", vec![3])] {
            agent(&mut bar, 3, status, "Five names");
            bar.sidebar.unseen = unseen;
            for front in [1, 2, 3] {
                bar.look_at(front);
                assert_eq!(goes(&mut bar), (open("Name the game", Some(1)), helper(2), Some(1), Some(1)), "{status} {front}");
            }
        }
        // How it goes is its own to say, and each that waits is counted once.
        let row = bar.entries().remove(1);
        assert_eq!((row.state, row.line.as_str(), row.waiting), (State::Working, "Asking two others", 1));
        // A shell of its own is one of its tabs, as ever.
        bar.sidebar.rows.push(Node::Terminal(4));
        bar.projects.workspaces[1].terminals.push(4);
        bar.projects.index();
        bar.facts.insert(4, Facts { id: 4, program: "zsh".into(), ..Facts::default() });
        bar.look_at(4);
        assert_eq!(goes(&mut bar), (open("Name the game", Some(4)), helper(2), Some(4), Some(4)));
    }

    /// A shell can open one too. What it is opened for keeps its row in sight.
    #[test]
    fn a_shell_with_a_helper_is_no_empty_row_and_says_nothing_of_it() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[]), ("orbit", "/ws/plain", "Plain", "ms/plain", &[1])]);
        bar.facts.insert(1, Facts { id: 1, program: "zsh".into(), ..Facts::default() });
        bar.list.seeing.hide_empty = true;
        assert_eq!(names(&mut bar), ["workspace orbit"]);
        helps(&mut bar, &[(2, 1)]);
        for status in ["working", "idle"] {
            agent(&mut bar, 2, status, "Reading");
            assert_eq!(names(&mut bar), ["workspace orbit", "workspace Plain", "helper 2"], "{status}");
            assert_eq!((bar.entries()[1].state, press(&bar, "workspace local.Plain")), (State::Quiet, open("Plain", Some(1))));
        }
    }

    /// Nobody knows what goes on there, but which rows there are was told.
    #[test]
    fn the_helpers_of_a_computer_that_does_not_answer_keep_their_rows() {
        let mut there = listing(&[("notes", "", "notes", "main", &[1])]);
        helps(&mut there, &[(2, 1)]);
        agent(&mut there, 1, "working", "Asking codex");
        agent(&mut there, 2, "blocked", "Allow edit?");
        // Of today, so that its project's drawer is open.
        wrote(&mut there, &[(1, 600), (2, 600)]);
        let mut bar = listing(&[]);
        bar.lay_out((1280, 1200), 1.);
        for (status, told) in [("online", true), ("retrying", false), ("online", true)] {
            bar.groups_changed("local", vec![Group::local(), there.group("workbench", status, "")]);
            let helper = &bar.list.groups[1].rows[0].helpers[0];
            assert_eq!((helper.terminal, helper.under, helper.told, helper.state == State::Waiting), (2, Some(1), told, told), "{status}");
            assert_eq!(press(&bar, "helper workbench.2"), Some(Action::Helper { computer: "workbench".into(), terminal: 2 }), "{status}");
        }
        bar.groups_changed("local", vec![Group::local(), there.group("workbench", "retrying", "")]);
        assert_eq!(bar.told_last("workbench", 2).unwrap().1.as_deref(), Some("id-notes"));
    }

    /// A row is never under the line of the older ones while a Helper of it is
    /// what one looks at.
    #[test]
    fn a_row_whose_helper_is_in_front_is_no_older_one() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2, 3])]);
        (1..=3).for_each(|id| agent(&mut bar, id, "idle", ""));
        helps(&mut bar, &[(4, 2)]);
        agent(&mut bar, 4, "idle", "");
        wrote(&mut bar, &[(1, 600), (2, 90_000), (3, 180_000)]);
        bar.look_at(1);
        assert_eq!(names(&mut bar), ["workspace orbit", "agent 1", "older orbit"]);
        bar.look_at(4);
        assert_eq!(names(&mut bar), ["workspace orbit", "agent 1", "agent 2", "helper 4", "agent 3"]);
    }

    #[test]
    fn a_helper_at_work_has_its_name_alone_and_one_that_asks_has_its_question_under_it() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1])]);
        let mut layout = crate::layout::Layout::default();
        layout.add(1);
        layout.add_helper(2, 1);
        bar.sidebar.helpers = layout.sidebar().helpers;
        agent(&mut bar, 1, "working", "Asking codex");
        // How wide its row is, and how wide its name and the line under it are
        // drawn.
        let drawn = |bar: &mut Bar, name: &str, status: &str, line: &str| {
            agent(bar, 2, status, line);
            bar.facts.get_mut(&2).unwrap().title = name.into();
            shown(bar);
            let row = bar.list.places.iter().find(|place| matches!(place.kind, Kind::Helper(..))).unwrap().rect;
            let marks = bar.marks(&Theme::named("dark").unwrap());
            let labels = marks.iter().filter_map(|mark| match mark {
                Mark::Label { text, x, width, y, .. } if *x >= row.x && *x < row.x + row.width && (row.y..row.y + row.height).contains(y) => Some((text.to_string(), i32::from(*width))),
                _ => None,
            });
            (row, labels.collect::<Vec<_>>())
        };
        let (row, words) = drawn(&mut bar, "Codex", "working", "Reading render.rs");
        assert_eq!((row.height, words.iter().map(|(text, _)| text.as_str()).collect::<Vec<_>>()), (28, vec!["Codex"]));
        let (long, asks) = ("Look whether the retry in socket.rs waits long enough between two attempts", "Allow edit to retry.rs in this folder and in all that are below it?");
        let (row, words) = drawn(&mut bar, long, "blocked", asks);
        // Each has the row's whole width but for the sign.
        assert_eq!((row.height, words.len()), (42, 2));
        assert!(words[0].1 > row.width - 75 && words[1].1 > row.width - 50 && words[1].0 == asks, "{row:?} {words:?}");
        let (x, y) = middle(&bar, "helper local.2").unwrap();
        assert_eq!(bar.list_tip(x, y), Some(format!("{long} · Claude Code · {asks}").into()));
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
        // With others in the list it is there while none of them has one, and
        // one that told nothing so far does not hide it.
        bar.projects.workspaces[0].git = false;
        let offers = |bar: &mut Bar, told: bool, bare: bool| {
            let other = Group { name: "studio".into(), status: "online".into(), told, bare, ..Group::local() };
            bar.groups_changed("local", vec![Group::local(), other]);
            bar.describe().contains("open-folder local ")
        };
        assert_eq!([(false, false), (true, true), (true, false)].map(|(told, bare)| offers(&mut bar, told, bare)), [true, true, false]);
    }

    #[test]
    fn what_is_in_no_project_has_one_drawer_with_a_row_for_each_agent_and_one_for_a_folder_of_shells() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1])]);
        // One in a folder of a saved project, with an agent and a shell; one
        // elsewhere with a shell alone.
        for (id, name, root, folder, terminals) in [("t1", "api", "/code/orbit", "/code/orbit/crates/api", &[3u32, 4][..]), ("t2", "Old notes", "/home/notes", "/home/notes", &[5][..])] {
            let temp = Workspace { id: id.into(), root: root.into(), project: name.into(), folder: folder.into(), name: name.into(), terminals: terminals.to_vec(), temp: true, ..bar.projects.workspaces[0].clone() };
            bar.projects.workspaces.push(temp);
            bar.sidebar.rows.extend(terminals.iter().map(|&id| Node::Terminal(id)));
        }
        bar.projects.workspaces[1].keep_in = Some("id-orbit".into());
        bar.projects.index();
        for id in [4, 5] {
            bar.facts.insert(id, Facts { id, program: "zsh".into(), ..Facts::default() });
        }
        agent(&mut bar, 1, "idle", "Ready");
        agent(&mut bar, 3, "working", "Reading");
        wrote(&mut bar, &[(1, 3600), (3, 60), (5, 600)]);
        bar.focus = Some(4);
        shown(&mut bar);
        // Drawing it must hold in every look.
        for look in ["dark", "light", "oled"] {
            assert!(!bar.marks(&Theme::named(look).unwrap()).is_empty());
        }
        assert_eq!(names(&mut bar), ["project No_Project", "agent 3", "temp Old_notes", "workspace orbit", "agent 1"]);
        // The shell beside the agent has no row: the heading is lit for it.
        let lit: Vec<_> = bar.list.places.iter().filter(|place| bar.in_front(place.kind)).map(|place| place.kind).collect();
        assert!(matches!(lit[..], [Kind::Project(..)]), "{lit:?}");
        // Its name leads as a project's does and its "+" to new work without
        // one there; but it has no project's menu.
        let to = |id: &str, terminal: u32| Some(Action::Open { computer: "local".into(), workspace: id.into(), terminal: Some(terminal) });
        assert_eq!(press(&bar, "project local.No_Project"), Some(Action::Project { computer: "local".into(), project: String::new(), terminal: Some(3) }));
        assert_eq!(press(&bar, "project-new local.No_Project"), Some(Action::Temp("local".into())));
        assert_eq!((press(&bar, "agent local.3"), press(&bar, "temp local.Old_notes")), (goes_to(3), to("t2", 5)));
        let (x, y) = middle(&bar, "project local.No_Project").unwrap();
        assert_eq!(bar.heading_at(x, y), None);
        // An agent there says in which folder it is.
        let (x, y) = middle(&bar, "agent local.3").unwrap();
        assert_eq!(bar.list_tip(x, y).as_deref(), Some("Claude Code · /code/orbit/crates/api · Reading"));
        // A number of the keys for each folder, where its first row is.
        assert_eq!((0..4).map(|n| bar.row_action(n)).collect::<Vec<_>>(), [to("t1", 4), to("t2", 5), open("orbit", Some(1)), None]);
        // The last tab of one closed: its row leaves with it. With the last of
        // all the drawer does.
        bar.projects.workspaces.retain(|ws| ws.id != "t2");
        bar.projects.index();
        assert_eq!(names(&mut bar), ["project No_Project", "agent 3", "workspace orbit", "agent 1"]);
        bar.projects.workspaces.retain(|ws| !ws.temp);
        bar.projects.index();
        assert_eq!(names(&mut bar), ["workspace orbit", "agent 1"]);
    }

    #[test]
    fn a_conversation_has_one_name_in_its_row_on_its_tab_and_over_its_chat() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1]), ("orbit", "/w/fix", "Fix the scroll of the long list", "ms/fix", &[2])]);
        agent(&mut bar, 2, "idle", "");
        wrote(&mut bar, &[(2, 60)]);
        let named = |bar: &mut Bar, name: &str| {
            let row = format!("workspace {}", name.replace(' ', "_"));
            assert!(names(bar).contains(&row), "{row}: {:?}", names(bar));
            assert_eq!((bar.name(2), bar.terminal_title(2)), (name.into(), name.into()));
            assert_eq!(bar.name_held(&Holds::Workspace(bar.projects.workspaces[1].id.clone())).as_deref(), Some(name));
        };
        // What it was asked for first, until its conversation has a title.
        named(&mut bar, "Fix the scroll of the long list");
        bar.facts.get_mut(&2).unwrap().title = "The list keeps its place".into();
        named(&mut bar, "The list keeps its place");
        // One that says no more than who is there is none.
        bar.facts.get_mut(&2).unwrap().title = "Claude Code".into();
        named(&mut bar, "Fix the scroll of the long list");
        // What a person called the work stands before all of that.
        bar.facts.get_mut(&2).unwrap().title = "The list keeps its place".into();
        (bar.projects.workspaces[1].name, bar.projects.workspaces[1].named) = ("Scrolling".into(), true);
        named(&mut bar, "Scrolling");
        // A second conversation there: the branch has a row, which has that
        // name, and each of them its own, on its tab as in the list.
        bar.projects.workspaces[1].terminals.push(3);
        bar.projects.index();
        bar.sidebar.rows.push(Node::Terminal(3));
        agent(&mut bar, 3, "idle", "");
        bar.facts.get_mut(&3).unwrap().title = "Read the notes".into();
        let work = bar.projects.workspaces[1].id.clone();
        let several = |bar: &mut Bar, name: &str| {
            let rows: Vec<_> = bar.entries().into_iter().filter(|entry| entry.workspace == work).flat_map(|entry| [entry.name].into_iter().chain(entry.agents.into_iter().map(|agent| agent.name))).collect();
            assert_eq!(rows, [name, "The list keeps its place", "Read the notes"]);
            assert_eq!((bar.name(2), bar.name(3)), ("The list keeps its place".into(), "Read the notes".into()));
            assert_eq!(bar.name_held(&Holds::Workspace(work.clone())).as_deref(), Some(name));
            // A new name for one of them is not the branch's, nor the other
            // way round.
            assert_eq!((bar.named_with(2), bar.named_with(3), bar.first_agent(&work, false)), (None, None, None));
        };
        several(&mut bar, "Scrolling");
        bar.projects.workspaces[1].named = false;
        several(&mut bar, "ms/fix");
        bar.projects.workspaces[1].named = true;
        bar.projects.workspaces[1].terminals.pop();
        bar.projects.index();
        bar.sidebar.rows.pop();
        // An earlier version kept that at the tab.
        bar.facts.get_mut(&2).unwrap().name = "Long list".into();
        named(&mut bar, "Long list");
        assert_eq!(bar.named_with(2), Some(("id-Fix the scroll of the long list".into(), true)));
    }

    #[test]
    fn a_project_on_its_way_says_how_far_it_is_and_has_nothing_that_needs_its_folder() {
        let now = crate::core::seconds();
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1])]);
        bar.projects.offers.arriving.push(Arriving { id: "c1".into(), key: "k".into(), folder: "/code/notes".into(), title: "notes".into(), since: now, ..Arriving::default() });
        let coming = |bar: &mut Bar| {
            shown(bar);
            let scene = bar.describe();
            assert!(!scene.contains("project-new local.notes"), "{scene}");
            scene.lines().find(|line| line.starts_with("coming local.notes ")).unwrap().splitn(7, ' ').nth(6).unwrap().to_owned()
        };
        assert_eq!(coming(&mut bar), "working | Cloning…");
        assert_eq!(bar.arriving_shown(), [("local".to_owned(), "c1".to_owned())]);
        // It keeps its color as it comes, also beside one that has the same.
        for beside in ["orbit", "notes"] {
            let hue = |bar: &Bar| bar.entries().iter().rfind(|entry| entry.project == "notes").unwrap().hue;
            let mut on_its_way = listing(&[(beside, "", beside, "main", &[1])]);
            on_its_way.projects.offers.arriving.push(Arriving { folder: "/there/notes".into(), title: "notes".into(), ..Arriving::default() });
            let mut came = listing(&[(beside, "", beside, "main", &[1]), ("there", "", "there", "main", &[])]);
            came.projects.workspaces[1].project = "notes".into();
            assert_eq!(hue(&on_its_way), hue(&came), "{beside}");
        }
        // The same number again is no news.
        assert!(bar.arrives("c1", Some(43)) && !bar.arrives("c1", Some(43)));
        assert_eq!(coming(&mut bar), "working | Cloning… 43%");
        for look in ["dark", "light"] {
            assert!(!bar.marks(&Theme::named(look).unwrap()).is_empty());
        }
        assert_eq!(press(&bar, "coming local.notes"), Some(Action::Coming { computer: "local".into(), id: "c1".into() }));
        let (x, y) = middle(&bar, "coming local.notes").unwrap();
        assert_eq!(bar.heading_at(x, y), None);
        // It failed: it says why, and nobody is asked any more how far it is.
        (bar.projects.offers.arriving[0].stage, bar.projects.offers.arriving[0].why) = (Stage::Failed, "The server did not answer.".into());
        assert_eq!(coming(&mut bar), "failed | The server did not answer.");
        assert_eq!(bar.arriving_shown(), []);
        // The person stopped it, which is no failure.
        bar.projects.offers.arriving[0].why.clear();
        assert_eq!(coming(&mut bar), "quiet | Stopped");
        // It is a project now.
        bar.projects.offers.arriving.clear();
        assert_eq!(names(&mut bar), ["workspace orbit"]);
        assert!(!bar.arrives("c1", None));
    }

    /// Before any computer was heard each project has its place, at half its
    /// strength; and none moves as they answer one after the other.
    #[test]
    fn a_new_window_has_every_computer_in_its_place_before_one_of_them_answers() {
        let there = |project: &str, ago: u64| {
            let mut bar = listing(&[(project, "", project, "main", &[1])]);
            agent(&mut bar, 1, "blocked", "May I?");
            wrote(&mut bar, &[(1, ago)]);
            bar.group(project, "online", "Online")
        };
        let mut kept = kept::Kept::default();
        kept.hear(&[there("workbench", 60), there("attic", 7200)], |_| None);
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1])]);
        agent(&mut bar, 1, "idle", "");
        wrote(&mut bar, &[(1, 600)]);
        bar.lay_out((1280, 1200), 1.);
        let before = |name: &str| kept.group(name, "connecting", "Connecting…").unwrap();
        let stands = |bar: &mut Bar, workbench: Group, attic: Group| {
            bar.groups_changed("local", vec![Group::local(), workbench, attic]);
            let scene = bar.describe();
            scene.lines().filter(|line| line.starts_with("heading ")).map(|line| line.split(' ').enumerate().filter(|(at, _)| [1, 3, 6].contains(at)).map(|(_, word)| word.to_owned()).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>()
        };
        let first = stands(&mut bar, before("workbench"), before("attic"));
        assert_eq!(first.iter().map(|line| line.rsplit(' ').next().unwrap()).collect::<Vec<_>>(), ["lost", "open", "lost"]);
        // Nobody knows whether it still asks.
        assert!(!bar.asks("workbench", &Row::Terminal(1)));
        // A press on a row there says where it wants to go.
        assert_eq!(press(&bar, "agent workbench.1"), Some(Action::Agent { computer: "workbench".into(), terminal: 1 }));
        bar.touch(false);
        for (workbench, attic) in [(there("workbench", 60), before("attic")), (there("workbench", 60), there("attic", 7200))] {
            let now = stands(&mut bar, workbench, attic);
            let order = |lines: &[String]| lines.iter().map(|line| line.split(' ').next().unwrap().to_owned()).collect::<Vec<_>>();
            assert_eq!(order(&now), order(&first));
        }
        assert!(stands(&mut bar, there("workbench", 60), there("attic", 7200)).iter().all(|line| line.ends_with(" open")));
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
    fn a_list_that_the_filter_leaves_nothing_of_says_so_once_and_show_all_brings_it_back() {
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
        // Needs You leaves out both, here and on another computer: what it
        // matches is said once, and the way back to all of it is right under
        // that.
        bar.list.seeing.filter = Filter::NeedsYou;
        assert!(names(&mut bar).is_empty());
        bar.groups_changed("local", vec![Group::local(), listing(&[("ingest", "", "ingest", "main", &[1])]).group("workbench", "online", "12 ms")]);
        let scene = bar.describe();
        assert_eq!(scene.matches("\nlist-nothing ").count(), 1, "{scene}");
        let (nothing, nothing_r) = told_at(&scene, "list-nothing local ").unwrap();
        let (_, all_r) = told_at(&scene, "button list-show-all ").unwrap();
        assert!(nothing.ends_with(" Nothing matches Needs You."), "{scene}");
        assert!(nothing_r.y + nothing_r.height <= all_r.y && all_r.y - nothing_r.y < 30, "{scene}");
        // Pressed on its words alone, and as it reads.
        assert!(all_r.x == 14 && all_r.width < 100, "{all_r:?}");
        let seeing = bar.list.seeing;
        assert_eq!(press(&bar, "button list-show-all"), Some(Action::See(Seeing { filter: Filter::All, ..seeing })));
        assert_eq!(bar.list_action_at(f64::from(nothing_r.x + 20), f64::from(nothing_r.y + nothing_r.height / 2)), None);
        // Each filter in its own words.
        assert_eq!([Filter::NeedsYou, Filter::Working, Filter::MineToday].map(Filter::nothing), ["Nothing matches Needs You.", "Nothing matches Working.", "Nothing matches Mine Today."]);
    }

    #[test]
    fn a_list_that_did_not_come_says_why_over_what_is_shown_and_its_computer_is_asked_again_by_a_press() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1])]);
        agent(&mut bar, 1, "idle", "Looks right");
        shown(&mut bar);
        let there = listing(&[("ingest", "", "ingest", "main", &[1])]).group("workbench", "online", "12 ms");
        let tell = |bar: &mut Bar, asks: bool| {
            let unread = Some(("The list of projects could not be read.".to_owned(), asks, Recover::default()));
            bar.groups_changed("local", vec![Group::local(), Group { unread, ..there.clone() }]);
            bar.describe()
        };
        let scene = tell(&mut bar, false);
        // There are two computers: it says which one that is.
        let (says, says_r) = told_at(&scene, "list-unread workbench ").unwrap();
        assert!(says.ends_with(" workbench: The list of projects could not be read."), "{scene}");
        let (again, again_r) = told_at(&scene, "button list-ask-again ").unwrap();
        assert!(again.ends_with(" workbench Try Again") && says_r.y + says_r.height <= again_r.y, "{scene}");
        // What it told before stands under that, and so does what the other
        // one tells.
        for name in ["heading local.orbit ", "heading workbench.ingest "] {
            assert!(told_at(&scene, name).is_some_and(|(_, r)| r.y >= again_r.y + again_r.height), "{name}{scene}");
        }
        assert_eq!(press(&bar, "button list-ask-again"), Some(Action::AskAgain("workbench".into())));
        assert_eq!(bar.list_action_at(f64::from(says_r.x + 20), f64::from(says_r.y + says_r.height / 2)), None);
        assert!(tell(&mut bar, true).contains(" workbench Trying again…\n"));
        bar.groups_changed("local", vec![Group::local(), there.clone()]);
        let scene = bar.describe();
        assert!(!scene.contains("list-unread") && !scene.contains("list-ask-again"), "{scene}");
    }

    #[test]
    fn a_list_that_does_not_read_can_be_gone_on_without_where_it_says_why() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1])]);
        shown(&mut bar);
        let there = listing(&[("ingest", "", "ingest", "main", &[1])]).group("workbench", "online", "12 ms");
        let mut ways = |recover: Recover| {
            let unread = Some(("Cannot read Projects: it is damaged.".to_owned(), false, recover));
            bar.groups_changed("local", vec![Group::local(), Group { unread, ..there.clone() }]);
            let scene = bar.describe();
            let at = ["list-unread workbench ", "button list-ask-again ", "button list-recover-copy ", "button list-recover-new ", "heading workbench.ingest "].map(|what| told_at(&scene, what).map(|(_, r)| (r.y, r.height)));
            // One under the other, and the projects under all of them.
            let there: Vec<(i32, i32)> = at.into_iter().flatten().collect();
            assert!(there.windows(2).all(|two| two[0].0 + two[0].1 <= two[1].0), "{scene}");
            let pressed = ["copy", "new"].map(|way| press(&bar, &format!("button list-recover-{way}")));
            (there.len(), pressed)
        };
        let goes = |new| Some(Action::Recover { computer: "workbench".into(), new });
        assert_eq!(ways(Recover { copy: true, new: true }), (5, [goes(false), goes(true)]));
        assert_eq!(ways(Recover { copy: false, new: true }), (4, [None, goes(true)]));
        assert_eq!(ways(Recover::default()), (3, [None, None]));
    }
}

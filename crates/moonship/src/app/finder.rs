//! Search: one field for where to go, which file to open and what to do.
//! What can be found is read once as it opens, so that no row moves under a
//! hand. Nothing typed here is sent anywhere.
use super::{
    card::{Paint, tint},
    connection::Connection,
    glyphs::Style,
    files::{Among, Recent, Search, lists, parse},
    icons::Icon,
    menus::{self, Command},
    page,
    picker::{Face, High, Item, Pick, Picker},
    renderer::{Align, Mark},
    search::{fold, score},
    sidebar::{Action, Bar, Rect},
    theme::Theme,
};
use super::conversations::{Conversation, Conversations, Went};
use super::looked;
mod gathered;
pub mod look;
use gathered::Gathered;
use look::Looks;
use super::said::{Place, Saying};
use super::servers::Servers;
use crate::bridge::preview::Server;
use crate::review::files::{Call, Catalog, Issue};
use desktop::window::{Event, KeyKind, MouseKind, View};
use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// What Search offers to start: an agent, or one of its profiles.
pub struct Starts {
    pub title: String,
    pub agent: crate::agents::Agent,
    /// Whether it can be a chat there.
    pub chat: bool,
    pub profile: Option<String>,
}

/// Where a row leads.
#[derive(Clone, PartialEq)]
pub enum Goal {
    /// What a press on its row in the list does.
    Row(Action),
    /// A tab, by its computer and Terminal.
    Tab(String, u32),
    /// A file by its path in the folder of the Terminal in front, or in one
    /// of several repositories, by its id.
    File(String, String, Option<usize>),
    Command(Command),
    /// One that listens on the computer it was found on.
    Server(Connection, Server),
    /// An agent to start in the workspace in front: as a chat, or in a
    /// Terminal.
    Agent(crate::agents::Agent, bool),
    /// The same of a profile, by its id, where the computer has profiles.
    Profile(String, bool),
    /// A conversation of an agent on the computer it was found on, to go on
    /// with: as a chat, in a Terminal, or as agents open.
    Resume(Connection, Conversation, Option<bool>),
    /// A project's action to run in a workspace, by their ids.
    Action(String, String),
    /// The page of a workspace's pull request, by its number and address.
    Pull(String, u64, String),
    /// The same, found by what was said in it: with where that is.
    Said(Connection, Conversation, Place),
    /// A setting, by the seam's word for its row in Settings.
    Setting(String),
    /// Update the agents that are behind, as the Agents page's button does.
    Updates,
    /// The card that sets accounts up on another computer.
    Elsewhere,
    /// Update Moonship on the computers that have an older one, as the head
    /// of their list does.
    Computers,
    /// Go on with all conversations that were cut off, as the line at the foot
    /// of the list does.
    CutOff,
}

impl Goal {
    /// Whether both lead to the same thing, whatever is said of it now.
    fn same(&self, other: &Goal) -> bool {
        match (self, other) {
            (Goal::Row(Action::Open { computer, workspace, .. }), Goal::Row(Action::Open { computer: on, workspace: id, .. })) => (computer, workspace) == (on, id),
            (Goal::Pull(workspace, number, _), Goal::Pull(id, of, _)) => (workspace, number) == (id, of),
            (Goal::Resume(route, one, _), Goal::Resume(on, other, _)) | (Goal::Said(route, one, _), Goal::Said(on, other, _)) => {
                route == on && (&one.agent, &one.id) == (&other.agent, &other.id)
            }
            _ => self == other,
        }
    }

    /// The same, a workspace under the id it has now: before its computer
    /// told its projects it goes by another.
    fn under(self, now: impl Fn(&str, &str) -> Option<String>) -> Goal {
        match self {
            Goal::Row(Action::Open { computer, workspace, terminal }) => {
                let workspace = now(&computer, &workspace).unwrap_or(workspace);
                Goal::Row(Action::Open { computer, workspace, terminal })
            }
            goal => goal,
        }
    }
}

/// An action Search offers to run: "Run Test in orbit".
pub struct Run {
    pub workspace: String,
    /// The workspace's name.
    pub place: String,
    pub id: String,
    pub name: String,
    pub icon: Icon,
    /// Of the workspace in front: found by its name alone.
    pub front: bool,
}

/// What is looked through: each a tab under the field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Everything,
    Commands,
    Servers,
    Conversations,
}

impl Scope {
    /// The tabs, in their order.
    pub const TABS: [Scope; 4] = [Scope::Everything, Scope::Commands, Scope::Conversations, Scope::Servers];

    /// What its tab is called.
    pub const fn label(self) -> &'static str {
        match self {
            Scope::Everything => "All",
            Scope::Commands => "Commands",
            Scope::Conversations => "Conversations",
            Scope::Servers => "Servers",
        }
    }

    /// Its word in what the window's tests read.
    fn word(self) -> &'static str {
        match self {
            Scope::Everything => "everything",
            Scope::Commands => "commands",
            Scope::Conversations => "conversations",
            Scope::Servers => "servers",
        }
    }

    /// The tab `by` tabs on, round the ends.
    fn beside(self, by: isize) -> Scope {
        let at = Self::TABS.iter().position(|scope| *scope == self).unwrap_or_default();
        Self::TABS[(at as isize + by).rem_euclid(Self::TABS.len() as isize) as usize]
    }

    /// The command that opens Search on it: its key, and its row of a menu.
    pub fn command(self) -> Command {
        match self {
            Scope::Everything => Command::GoToTerminal,
            Scope::Commands => Command::Commands,
            Scope::Conversations => Command::ResumeConversation,
            Scope::Servers => Command::DevelopmentServers,
        }
    }
}

/// Where conversations belong: the folders of the project in front, and what
/// each computer knows of the folders and the profiles there, the one in
/// front first.
#[derive(Default, PartialEq)]
pub struct Belongs {
    pub here: Vec<String>,
    pub known: Vec<Known>,
}

/// What a computer knows of where its conversations belong.
#[derive(Clone, Default, PartialEq)]
pub struct Known {
    pub computer: String,
    /// The project of each folder a workspace has.
    pub projects: Vec<(String, String)>,
    /// Its profiles by their ids, each with its title: a conversation
    /// another account keeps is named by it.
    pub profiles: Vec<(String, String)>,
}

impl Belongs {
    fn here(&self, folder: &str) -> bool {
        self.here.iter().any(|here| folder == here || folder.strip_prefix(here.as_str()).is_some_and(|rest| rest.starts_with('/')))
    }

    fn known(&self, computer: &str) -> Option<&Known> {
        self.known.iter().find(|known| known.computer == computer)
    }

    /// Its project's name: a workspace's there, else its folder's own.
    fn project<'a>(&'a self, computer: &str, folder: &'a str) -> &'a str {
        let named = self.known(computer).and_then(|known| known.projects.iter().find(|(there, _)| there == folder)).map(|(_, project)| project.as_str());
        named.unwrap_or_else(|| folder.rsplit('/').find(|name| !name.is_empty()).unwrap_or(folder))
    }

    /// Whose it is: its profile's title, else its agent's.
    fn whose(&self, computer: &str, conversation: &Conversation) -> &str {
        let profile = self.known(computer).and_then(|known| known.profiles.iter().find(|(id, _)| *id == conversation.profile));
        profile.map_or(crate::conversations::title(&conversation.agent), |(_, title)| title.as_str())
    }
}

/// The branch a conversation was on, where that tells it from another: not
/// the one most work of a project is on.
fn branch_told(branch: &str) -> Option<&str> {
    Some(branch).filter(|branch| !branch.is_empty() && !matches!(*branch, "main" | "master"))
}

/// A workspace, a tab or a command, with the words it is found by.
#[derive(Clone, PartialEq)]
pub struct Entry {
    goal: Goal,
    face: Face,
    name: String,
    aside: String,
    end: String,
    state: super::sidebar::State,
    inferred: bool,
    /// The name, what it belongs to, and the rest.
    words: [String; 3],
    /// Found by its name alone, or by its agent being asleep: its workspace
    /// is found by the rest.
    tab: bool,
    /// What a command is listed under in its tab: its menu's name, or
    /// Computers, Agents or Actions.
    group: &'static str,
}

impl Entry {
    /// How well it answers all of the words: the less, the better.
    fn grade(&self, words: &[String]) -> Option<usize> {
        let [name, place, more] = &self.words;
        let found = words.iter().map(|word| {
            let near = score(word, name, place, "");
            if self.tab {
                // Its number finds it whole: #1 is not #12.
                if word.starts_with('#') {
                    return (place == word).then_some(0);
                }
                let sleeps = more.split_whitespace().any(|said| said.starts_with(word.as_str()));
                return near.filter(|grade| *grade <= 2).or_else(|| sleeps.then_some(4));
            }
            let near = near.filter(|grade| !matches!(self.goal, Goal::Command(_) | Goal::Setting(_)) || *grade <= 3);
            // A conversation's words are found as they were said, not
            // letter by letter.
            let near = near.filter(|grade| !matches!(self.goal, Goal::Resume(..)) || *grade <= 4);
            // A command's other words are not in sight: one is found where
            // what was typed begins it, as "pref" does "preferences" and
            // "ren" does not.
            let hidden = match self.goal {
                Goal::Command(_) | Goal::Setting(_) => more.split_whitespace().any(|said| said.starts_with(word.as_str())),
                _ => more.contains(word.as_str()),
            };
            near.or_else(|| hidden.then_some(4))
        });
        found.sum()
    }
}

/// A folder of the workspace in front whose files are found: that of its
/// Terminal, or one of several repositories, by its id and its name. Its list
/// is there already where the panel shows it.
pub struct Folder {
    pub id: String,
    pub name: String,
    pub call: Call,
    pub known: Option<Arc<Catalog>>,
}

/// Why the files of a folder were not told, by its name as [`Folder`] has it.
type Unread = (String, Issue);

/// The files of the workspace in front.
struct Names {
    connection: Connection,
    terminal: u32,
    /// The ids of the folders they are in, as `among` has them.
    ids: Vec<String>,
    among: Option<Among>,
    reading: Option<mpsc::Receiver<(Vec<Folder>, Option<Unread>)>>,
    /// Why they could not be told.
    failed: Option<Unread>,
    search: Option<Search>,
    recents: Vec<usize>,
    found: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Head(&'static str),
    Place(usize),
    File(usize),
    Command(usize),
    Server(usize),
    Conversation(usize),
    /// The computer that has the conversations under it, by its place among
    /// those asked.
    Computer(usize),
    /// A message found in a conversation.
    Said(usize),
    Setting(usize),
    /// What a sign typed first keeps Search to.
    Kind(usize),
}

pub enum Outcome {
    Stay,
    Close,
    Go(Goal),
    /// What else can be done with it, under its row.
    Menu(Goal, Rect),
    /// The "…" of a narrow row of tabs, under it: the tabs it has no room
    /// for, and where conversations are looked for if that has none either.
    Tabs(Vec<Scope>, Option<bool>, Rect),
}

/// A part of the row of tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    Tab(Scope),
    /// The tabs with no room, behind "…".
    More,
    /// Where conversations are looked for: This Project, or Everything.
    Chip(bool),
}

/// The row of tabs as it is laid out.
struct Tabs {
    row: page::RowLaid,
    /// Where conversations are looked for, while that shows: the whole,
    /// and This Project and Everything.
    chips: Option<(Rect, Vec<Rect>)>,
    /// How far the computers read, or which one could not tell: where it
    /// stands, in the words that fit there, and all of it. No words where
    /// there is room for a sign alone.
    told: Option<(Rect, String, String)>,
    /// The room kept for the chips, in points.
    slot: f64,
}

impl Tabs {
    fn at(&self, x: f64, y: f64) -> Option<Spot> {
        if let Some((_, each)) = &self.chips
            && let Some(at) = each.iter().position(|r| r.contains(x, y))
        {
            return Some(Spot::Chip(at == 0));
        }
        match self.row.spots.at(x as i32, y as i32)? {
            page::Part::Tab(i) => Scope::TABS.get(i).map(|scope| Spot::Tab(*scope)),
            page::Part::MoreTabs => Some(Spot::More),
            _ => None,
        }
    }

    /// What is under the pointer says in a tip: the tabs behind "…", and
    /// the whole of what had no room beside the tabs.
    fn tip(&self, x: f64, y: f64) -> Option<String> {
        match &self.told {
            Some((at, shown, all)) if at.contains(x, y) => (shown != all).then(|| all.clone()),
            _ => page::tip_at(&self.row.spots, x as i32, y as i32),
        }
    }
}

/// The words of where conversations are looked for.
pub const CHIPS: [&str; 2] = ["This Project", "Everything"];

/// The tabs, by their words.
const TAB_WORDS: [page::Tab<'static>; 4] = [
    page::Tab { words: Scope::Everything.label(), count: None, bad: false },
    page::Tab { words: Scope::Commands.label(), count: None, bad: false },
    page::Tab { words: Scope::Conversations.label(), count: None, bad: false },
    page::Tab { words: Scope::Servers.label(), count: None, bad: false },
];

pub struct Finder {
    list: Picker,
    places: Vec<Entry>,
    commands: Vec<Entry>,
    names: Option<Names>,
    /// What listens on each connected computer, the one in front first:
    /// none before they are looked for.
    servers: Vec<Servers>,
    /// Those of every computer that has them, once asked for; the rows of
    /// the project in front first.
    conversations: Gathered,
    talks: Vec<Entry>,
    /// How many of them are of the project in front.
    talks_here: usize,
    /// Where those begin of a computer that told its own late, and which.
    talks_late: Vec<(usize, usize)>,
    belongs: Belongs,
    rows: Vec<Row>,
    pub scope: Scope,
    /// What was said in the conversations of the computer in front, once
    /// something is typed; and the rows of what it found.
    said: Vec<Saying>,
    hits: Vec<Entry>,
    /// The settings, found by their names.
    settings: Vec<Entry>,
    /// Only the conversations of the project in front.
    pub here_only: bool,
    /// Whether the files of the workspace in front were asked for: once
    /// All shows, which finds them.
    files_asked: bool,
    /// The computer in front does not answer now: nothing is asked of it,
    /// and what only it knows is not said to be none.
    away: bool,
    /// The other computers that do not answer now, by name: what is on them
    /// cannot be found.
    offline: Vec<String>,
    /// A computer that answers has its projects still to tell: none is not
    /// said of them.
    telling: bool,
    /// Which edition of the window's own lists it has, for the window to
    /// see when there is another.
    pub edition: u64,
    /// Since when something asked for has not come, and whether that takes
    /// long enough to be said beside what was found by now.
    waited: Option<Instant>,
    slow: bool,
    /// The part of the row of tabs under the pointer.
    hover: Option<Spot>,
    /// The look at the conversation of the row gone to; and whether it was
    /// the pointer that went there last, and no key.
    looks: Looks,
    pointed: bool,
}

/// How long what was asked for may take, from the last letter typed, before
/// it is said.
const PATIENCE: Duration = Duration::from_millis(600);
/// What is said while it is on its way.
const LOOKING: &str = "Looking…";
/// What is said in few words where not all was looked through.
const PART: &str = "Not all searched";

/// How high the row of tabs under the field is, in points.
const TABS_HIGH: f64 = page::TAB_ROW;

/// How many rows on either side of the one gone to are looked for once it
/// is gone: about as many as are in sight.
const NEAR: usize = 10;

/// As many of each kind as leave the others in sight.
const FEW: usize = 6;
const MANY: usize = 100;

/// What Search lists of the window itself, with nothing asked for it: the
/// workspaces of the computers that answer, with their tabs, and what can
/// be done from here.
pub struct Listed {
    places: Vec<Entry>,
    commands: Vec<Entry>,
}

impl Listed {
    /// `bars` are the computers that answer, the one in front first, and
    /// `beyond` the [`Listed::places`] of those the window does not know;
    /// `browserless` is whether no pages of the first are opened here; `unfit`
    /// are commands that would do nothing now.
    pub fn new<'a>(bars: impl Iterator<Item = (&'a str, &'a Bar)>, beyond: &[Entry], browserless: bool, unfit: &[Command]) -> Self {
        let bars: Vec<_> = bars.collect();
        let several = bars.len() > 1 || !beyond.is_empty();
        let mut places: Vec<_> = bars.into_iter().enumerate().flat_map(|(at, (computer, bar))| found_on(computer, bar, several, at == 0)).collect();
        places.extend_from_slice(beyond);
        Self { places, commands: commands(browserless, unfit) }
    }

    /// The workspaces of some computers and their tabs, for the Search of a
    /// window that does not know those.
    pub fn places<'a>(bars: impl Iterator<Item = (&'a str, &'a Bar)>) -> Vec<Entry> {
        bars.flat_map(|(computer, bar)| found_on(computer, bar, true, false)).collect()
    }

    /// Add Repository… names the project it is for, the one in front: there is
    /// none to add without one, or on a computer that keeps one for each.
    pub fn with_repositories_of(mut self, project: Option<String>) -> Self {
        let its = |entry: &Entry| matches!(entry.goal, Goal::Command(Command::AddRepository));
        match project {
            Some(project) => self.commands.iter_mut().filter(|entry| its(entry)).for_each(|entry| {
                entry.name = format!("Add Repository to {project}…");
                entry.words[0] = fold(&entry.name);
            }),
            None => self.commands.retain(|entry| !its(entry)),
        }
        self
    }

    /// The actions of the workspaces of the computer in front.
    pub fn with_actions(mut self, runs: Vec<Run>) -> Self {
        for Run { workspace, place, id, name, icon, front } in runs {
            let title = format!("Run {name} in {place}");
            let words = [fold(&title), fold(if front { "action run script" } else { "action run script workspace" }), fold(&format!("{name} {place} dev test lint build"))];
            self.commands.push(Entry {
                goal: Goal::Action(workspace, id),
                face: Face::Icon(icon),
                name: title,
                aside: String::new(),
                end: String::new(),
                state: Default::default(),
                inferred: false,
                words,
                tab: false,
                group: "Actions",
            });
        }
        self
    }

    /// The agents that are behind, updated by one command that says what the
    /// Agents page's button does, `name`, and which they are.
    pub fn with_updates(self, updates: Option<(String, String)>) -> Self {
        self.with_update(Goal::Updates, "Agents", updates, "agents", "ajan")
    }

    /// The same of Moonship on the computers that have an older one.
    pub fn with_computers(self, updates: Option<(String, String)>) -> Self {
        self.with_update(Goal::Computers, "Computers", updates, "computers moonship", "bilgisayar")
    }

    /// And the conversations that were cut off, while there are any: what
    /// going on with all of them is called, and which they are.
    pub fn with_cut_off(mut self, cut: Option<(String, String)>) -> Self {
        if let Some((name, which)) = cut {
            let words = [fold(&name), fold("continue all chats conversations go on"), fold(&format!("{which} restart interrupted resume devam et sürdür kesilen sohbet"))];
            self.commands.push(Entry {
                goal: Goal::CutOff,
                face: Face::Icon(Icon::Play),
                name,
                aside: which,
                end: String::new(),
                state: Default::default(),
                inferred: false,
                words,
                tab: false,
                group: "Chats",
            });
        }
        self
    }

    fn with_update(mut self, goal: Goal, group: &'static str, update: Option<(String, String)>, of: &str, more: &str) -> Self {
        if let Some((name, which)) = update {
            let words = [fold(&name), fold(of), fold(&format!("{which} upgrade version newest latest güncelle sürüm {more}"))];
            self.commands.push(Entry {
                goal,
                face: Face::Icon(Icon::Refresh),
                name,
                aside: which,
                end: String::new(),
                state: Default::default(),
                inferred: false,
                words,
                tab: false,
                group,
            });
        }
        self
    }

    /// Accounts of this computer on another, where one is connected: the
    /// card of the Agents page, by what the page calls it, and which lacks
    /// some.
    pub fn with_elsewhere(mut self, lacks: Option<String>) -> Self {
        if let Some(lacks) = lacks {
            let name = "Use an Account on Another Computer…".to_owned();
            let words = [fold(&name), fold("agents"), fold(&format!("{lacks} profile sign in login copy add set up hesap diğer bilgisayar giriş"))];
            self.commands.push(Entry {
                goal: Goal::Elsewhere,
                face: Face::Icon(Icon::Computers),
                name,
                aside: lacks,
                end: String::new(),
                state: Default::default(),
                inferred: false,
                words,
                tab: false,
                group: "Agents",
            });
        }
        self
    }

    /// The agents of the computer in front, or its profiles where it has
    /// them, each in its two forms where it can be a chat there, by its
    /// title: "Claude Code · Work as a chat", "Claude Code · Work in a
    /// Terminal".
    pub fn with_agents(mut self, agents: &[Starts]) -> Self {
        for Starts { title, agent, chat, profile } in agents {
            let agent = *agent;
            for as_chat in [true, false] {
                if as_chat && !chat {
                    continue;
                }
                let name = if as_chat { format!("{title} as a chat") } else { format!("{title} in a Terminal") };
                let words = [fold(&name), fold("agent start new tab profile"), fold(if as_chat { "chat conversation sohbet" } else { "terminal tui" })];
                self.commands.push(Entry {
                    goal: match profile {
                        Some(id) => Goal::Profile(id.clone(), as_chat),
                        None => Goal::Agent(agent, as_chat),
                    },
                    face: Face::Icon(Icon::agent(agent.name())),
                    name,
                    aside: String::new(),
                    end: String::new(),
                    state: Default::default(),
                    inferred: false,
                    words,
                    tab: false,
                    group: "Agents",
                });
            }
        }
        self
    }
}

impl Finder {
    /// Each tab has what it lists from the first: another is chosen
    /// with what is typed kept.
    pub fn open(scope: Scope, listed: Listed) -> Self {
        let mut this = Self {
            list: Picker::default(),
            places: listed.places,
            commands: listed.commands,
            names: None,
            servers: Vec::new(),
            conversations: Gathered::default(),
            talks: vec![],
            talks_here: 0,
            talks_late: vec![],
            belongs: Belongs::default(),
            rows: vec![],
            scope,
            said: vec![],
            hits: vec![],
            settings: settings(),
            here_only: HERE_ONLY.load(Ordering::Relaxed),
            files_asked: false,
            away: false,
            offline: Vec::new(),
            telling: false,
            edition: 0,
            waited: None,
            slow: false,
            hover: None,
            looks: Looks::default(),
            pointed: false,
        };
        this.find();
        this
    }

    /// Takes what is listed now, as a workspace or a tab came, went or goes
    /// by another name. What is typed and the tab stay, and so does the row
    /// the user went to, wherever it stands now: once it is gone, the one
    /// in its place. `now` tells the id a computer's workspace goes by, by
    /// one it had. Whether anything is listed otherwise.
    pub fn list_again(&mut self, listed: Listed, now: impl Fn(&str, &str) -> Option<String>) -> bool {
        if self.places == listed.places && self.commands == listed.commands {
            return false;
        }
        let near = self.near().into_iter().map(|(goal, line)| (goal.under(&now), line)).collect();
        (self.places, self.commands) = (listed.places, listed.commands);
        self.find_again(near);
        true
    }

    /// Shows another tab, with what is typed kept.
    pub fn set_scope(&mut self, view: View, scope: Scope) {
        if self.show(scope) {
            self.ask_saying(view);
        }
    }

    /// Shows the next tab, or the one before, round its ends.
    pub fn next_tab(&mut self, view: View, by: isize) {
        self.set_scope(view, self.scope.beside(by));
    }

    /// The other computers that do not answer now, and whether one that
    /// does has its projects still to tell: whether either is news.
    pub fn set_others(&mut self, offline: Vec<String>, telling: bool) -> bool {
        let news = self.offline != offline || self.telling != telling;
        (self.offline, self.telling) = (offline, telling);
        news
    }

    /// Whether the computer in front answers now: whether that is news.
    /// Once it does again, what it could not tell is asked for again.
    pub fn set_away(&mut self, away: bool) -> bool {
        if std::mem::replace(&mut self.away, away) == away {
            return false;
        }
        if !away {
            let near = self.near();
            if self.servers.first().is_some_and(Servers::failed) {
                self.servers.clear();
            }
            self.conversations.forget_failed();
            self.take_talks();
            self.files_asked = self.names.as_ref().is_some_and(|names| names.failed.is_none());
            self.said.clear();
            self.take_hits();
            self.find_again(near);
        }
        true
    }

    /// Whether something that the tab shown lists has not come yet.
    fn waits(&self) -> bool {
        let servers = self.servers.iter().any(Servers::waits);
        let talks = self.conversations.waits() || self.saying_waits();
        match self.scope {
            Scope::Commands => false,
            Scope::Servers => servers,
            Scope::Conversations => talks,
            Scope::Everything => self.telling || servers || talks || self.names.as_ref().is_some_and(|names| names.reading.is_some() || names.search.as_ref().is_some_and(|search| search.waiting)),
        }
    }

    /// Looks whether what was asked for takes long by now, and at the
    /// conversation gone to: whether either is news. A quick answer says
    /// nothing on its way.
    pub fn tend_waiting(&mut self, view: View) -> bool {
        self.aim(view);
        let looked = self.looks.tend(view);
        if !self.waits() {
            self.waited = None;
        } else if self.waited.is_none() {
            self.waited = Some(Instant::now());
            view.waker().wake_after(PATIENCE);
        }
        let slow = self.waited.is_some_and(|at| at.elapsed() >= PATIENCE);
        std::mem::replace(&mut self.slow, slow) != slow || looked
    }

    /// Looks at the conversation of the row under the pointer, else of the
    /// one chosen; at none where that row is another kind. The pointer that
    /// leaves the list, as for the card itself, leaves it as it is.
    fn aim(&mut self, view: View) {
        let row = match self.list.hovered() {
            Some(at) => Some(at),
            None if self.pointed && self.looks.any() => return,
            None => self.list.taken(self.rows.len(), |at| matches!(self.rows[at], Row::Head(_) | Row::Computer(_))),
        };
        let goal = row.and_then(|at| match self.rows.get(at)? {
            Row::Conversation(talk) => Some(&self.talks.get(*talk)?.goal),
            Row::Said(hit) => Some(&self.hits.get(*hit)?.goal),
            _ => None,
        });
        let of = goal.and_then(|goal| match goal {
            Goal::Resume(route, conversation, _) | Goal::Said(route, conversation, _) => Some((route, conversation)),
            _ => None,
        });
        let front = self.conversations.front().map(|of| &of.route).or_else(|| self.said.first().map(Saying::route));
        self.looks.at(view, of, || {
            let Some((route, c)) = of else { return String::new() };
            let computer = route.name();
            let mut place = vec![self.belongs.whose(computer, c), self.belongs.project(computer, &c.folder)];
            place.extend(branch_told(&c.branch));
            place.extend(front.is_none_or(|front| !front.same(route)).then(|| called(computer)));
            place.join(" · ")
        });
    }

    /// Where the look goes, beside the list or under it.
    fn look_at(&self, layout: &super::picker::Layout, size: (usize, usize), scale: f64) -> Option<look::Spot> {
        self.looks.any().then(|| look::place(layout.card, layout.deepest(), size, scale)).flatten()
    }

    /// Shows the tab, the first row chosen: whether it is another.
    fn show(&mut self, scope: Scope) -> bool {
        if self.scope == scope {
            return false;
        }
        self.scope = scope;
        (self.hover, self.pointed) = (None, false);
        self.list.reset();
        self.settle_talks();
        self.find();
        true
    }

    /// Whether the files of the workspace in front are to be asked for
    /// now: All finds them, and they were not asked for yet.
    pub fn wants_files(&self) -> bool {
        self.scope == Scope::Everything && !self.files_asked
    }

    /// The files are to be asked for again, as another workspace is in
    /// front, or the first one is known.
    pub fn forget_files(&mut self) {
        self.files_asked = false;
        if self.names.is_some() {
            let near = self.near();
            self.names = None;
            self.find_again(near);
        }
    }

    /// The files of a folder are found too: those that are known already,
    /// or once its computer told them. They are asked for once; there are
    /// none where there is no folder.
    pub fn add_files(&mut self, view: View, connection: &Connection, terminal: u32, folders: Vec<Folder>, recent: &Recent) {
        self.files_asked = true;
        if folders.is_empty() {
            return;
        }
        let mut names = Names {
            connection: connection.clone(),
            terminal,
            ids: vec![],
            among: None,
            reading: None,
            failed: None,
            search: None,
            recents: vec![],
            found: vec![],
        };
        if folders.iter().all(|folder| folder.known.is_some()) {
            names.take(view, folders, recent);
            // What was typed in another tab is looked for at once.
            names.ask(parse_file(&self.list.text.value));
        } else {
            names.read(view, folders);
        }
        self.names = Some(names);
    }

    pub fn with_servers(mut self, servers: Vec<Servers>) -> Self {
        self.servers = servers;
        self.find();
        self
    }

    /// What was said in the conversations of these computers, the one in
    /// front first, is looked through too, for what is typed already.
    /// Whether they are others than before.
    pub fn add_saying(&mut self, view: View, routes: &[Connection]) -> bool {
        let others = self.hear(routes);
        if others {
            self.ask_saying(view);
        }
        others
    }

    /// Listens to these computers: to one that came since too, and no more
    /// to one that is gone. What another found already stays.
    fn hear(&mut self, routes: &[Connection]) -> bool {
        if self.said.iter().map(Saying::route).eq(routes) {
            return false;
        }
        let near = self.near();
        let mut before = std::mem::take(&mut self.said);
        self.said = routes
            .iter()
            .map(|route| match before.iter().position(|said| said.route() == route) {
                Some(at) => before.swap_remove(at),
                None => Saying::new(route.clone()),
            })
            .collect();
        self.take_hits();
        self.find_again(near);
        true
    }

    /// Whether the chips of where conversations are looked for show: in
    /// its own scope, or where `@` keeps Search to conversations; none
    /// where no project is in front to keep to.
    fn chips(&self) -> bool {
        let talks = self.scope == Scope::Conversations || self.scope == Scope::Everything && prefixed(self.typed()).0 == Some(Only::Conversations);
        talks && !self.belongs.here.is_empty()
    }

    /// Only the project in front's.
    fn only_here(&self) -> bool {
        self.here_only && self.chips()
    }

    /// Looks for conversations in the project in front alone, or in all.
    pub fn keep_to(&mut self, view: View, here: bool) {
        self.here_only = here;
        HERE_ONLY.store(here, Ordering::Relaxed);
        self.list.reset();
        self.ask_saying(view);
        self.settle_talks();
        self.find();
    }

    /// Asks again for what was said, as the words and the chips are now.
    fn ask_saying(&mut self, view: View) {
        self.waited = None;
        let (only, rest) = prefixed(self.typed());
        let words = match (self.scope, only) {
            (Scope::Conversations, _) | (Scope::Everything, None | Some(Only::Conversations)) => rest.to_owned(),
            _ => String::new(),
        };
        // A tab's number, a port or a server is not looked for there.
        let words = if words.starts_with('#') || words.starts_with(':') || "localhost".starts_with(&words) && words.len() >= 5 { String::new() } else { words };
        let here = self.only_here().then(|| self.belongs.here.clone());
        for (at, said) in self.said.iter_mut().enumerate() {
            match &here {
                // The project in front is on the computer in front.
                Some(_) if at > 0 => said.ask(view, "", &[]),
                Some(folders) => said.ask(view, &words, folders),
                None => said.ask(view, &words, &[]),
            }
        }
    }

    /// The rows of the messages found: of the computer in front first, each
    /// computer's newest first.
    fn take_hits(&mut self) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        // Its find bar looks for the longest of them.
        let terms = crate::conversations::said::Words::of(prefixed(self.typed()).1).0;
        let term = terms.into_iter().max_by_key(|term| term.chars().count()).unwrap_or_default();
        let mut hits = Vec::new();
        for (at, said) in self.said.iter().enumerate() {
            let Some(found) = &said.found else { continue };
            let computer = if at == 0 { String::new() } else { format!(" · {}", called(said.route().name())) };
            for (c, told) in &found.talks {
                let agent = self.belongs.whose(said.route().name(), c);
                let end = match (c.terminal, c.elsewhere()) {
                    (Some(_), _) => "Open".to_owned(),
                    (None, true) => "Running".to_owned(),
                    (None, false) => super::shipping::age(now, c.used / 1000),
                };
                for hit in told {
                    let who = if hit.you { "You" } else { agent };
                    hits.push(Entry {
                        goal: Goal::Said(said.route().clone(), c.clone(), hit.place(&term)),
                        face: Face::Icon(Icon::agent(&c.agent)),
                        name: hit.line.clone(),
                        aside: format!("{who} · {}{computer}", c.title),
                        end: end.clone(),
                        state: Default::default(),
                        inferred: false,
                        words: [fold(&hit.line), fold(&c.title), String::new()],
                        tab: false,
                        group: "",
                    });
                }
            }
        }
        self.hits = hits;
    }

    /// Whether any computer is still reading for what is typed.
    fn saying_waits(&self) -> bool {
        self.said.iter().any(Saying::waits)
    }

    /// Where conversations belong, as the computer's list of projects says
    /// now: it can come, or change, after the conversations did. Whether
    /// they stand otherwise for it.
    pub fn belong(&mut self, belongs: Belongs) -> bool {
        if self.belongs == belongs {
            return false;
        }
        let near = self.near();
        self.belongs = belongs;
        self.take_talks();
        self.take_hits();
        self.find_again(near);
        true
    }

    /// The conversations of these computers are found, the one in front
    /// first: `ask` asks one that was not asked yet, as one that came since.
    /// Whether they are others than before.
    pub fn list_conversations(&mut self, view: View, routes: &[Connection], ask: impl FnMut(&Connection) -> Conversations) -> bool {
        let near = self.near();
        if !self.conversations.follow(routes, ask) {
            return false;
        }
        // Until then those of other projects are held back.
        view.waker().wake_after(PATIENCE);
        self.take_talks();
        self.find_again(near);
        true
    }

    /// Whether the conversations are to be asked for now: what is typed may
    /// be one's, or their tab shows; and of a computer that came since, once
    /// they were. Their own tab asks whatever the computer in front is known
    /// to keep, so that one that cannot tell says why.
    pub fn wants_conversations(&self, has: bool) -> bool {
        match self.scope {
            _ if self.conversations.asked() => true,
            Scope::Conversations => true,
            Scope::Everything => has && !self.typed().is_empty(),
            Scope::Commands | Scope::Servers => false,
        }
    }

    /// Puts the conversations a computer told late where they belong, as
    /// the rows are others now anyway.
    fn settle_talks(&mut self) {
        if self.conversations.settle() {
            self.take_talks();
        }
    }

    /// A conversation of this computer is there no more: it is neither listed
    /// nor found by what was said in it, and the row after it is gone to.
    pub fn gone(&mut self, route: &Connection, conversation: &Conversation) {
        let near = self.near();
        let mut any = self.conversations.leave_out(route, conversation);
        for found in self.said.iter_mut().filter(|said| said.route() == route).filter_map(|said| said.found.as_mut()) {
            let before = found.talks.len();
            found.talks.retain(|(c, _)| !c.is(conversation));
            any |= found.talks.len() < before;
        }
        if any {
            self.take_talks();
            self.take_hits();
            self.find_again(near);
        }
    }

    /// The rows of the conversations that came, as they are listed.
    fn take_talks(&mut self) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let order = self.conversations.order(&self.belongs);
        let entry = |(at, (of, c)): (usize, &(usize, &Conversation))| {
            let computer = self.conversations.computer(*of);
            let (agent, project) = (self.belongs.whose(computer, c), self.belongs.project(computer, &c.folder));
            let end = match (c.terminal, c.elsewhere()) {
                (Some(_), _) => "Open".to_owned(),
                (None, true) => "Running".to_owned(),
                (None, false) => super::shipping::age(now, c.used / 1000),
            };
            // Of the project in front it says that nowhere, nor of the
            // computer in front.
            let went = c.went.as_ref().map(Went::says);
            let mut beside = vec![agent];
            beside.extend(went.as_deref());
            beside.extend((at >= order.here).then_some(project));
            beside.extend(branch_told(&c.branch));
            beside.extend((*of > 0).then(|| called(computer)));
            let mut place = beside.join(" ");
            if at < order.here {
                place = format!("{place} {project}");
            }
            Some(Entry {
                goal: Goal::Resume(self.conversations.route(*of)?.clone(), (*c).clone(), None),
                face: Face::Icon(Icon::agent(&c.agent)),
                name: c.title.clone(),
                aside: beside.join(" · "),
                end,
                state: Default::default(),
                inferred: false,
                words: [fold(&c.title), fold(&place), fold(&c.folder)],
                tab: false,
                group: "",
            })
        };
        let talks = order.rows.iter().enumerate().filter_map(entry).collect();
        (self.talks_here, self.talks_late) = (order.here, order.late);
        self.talks = talks;
    }

    /// Whether what is typed asks for a server, and none were read yet:
    /// looking for them is work for the computer.
    pub fn wants_servers(&self) -> bool {
        let typed = self.typed();
        let port = typed.trim_start_matches("localhost").trim_start_matches(':');
        let asked = typed.len() >= 5 && "localhost".starts_with(typed) || typed != port && !typed.is_empty() || port.len() >= 4 && port.bytes().all(|b| b.is_ascii_digit());
        self.servers.is_empty() && (self.scope == Scope::Servers || self.scope == Scope::Everything && asked)
    }

    /// Takes what came in: every answer that did, as one wake can tell of
    /// several. Whether other rows are found by it, or it says otherwise.
    pub fn wake(&mut self, view: View, recent: &Recent) -> bool {
        let near = self.near();
        let mut came = false;
        for servers in &mut self.servers {
            came |= servers.poll();
        }
        if self.conversations.poll() {
            self.take_talks();
            came = true;
        }
        let mut heard = false;
        for said in &mut self.said {
            heard |= said.poll(view);
        }
        if heard {
            self.take_hits();
            came = true;
        }
        if let Some(names) = &mut self.names {
            match names.reading.as_ref().map(mpsc::Receiver::try_recv) {
                None | Some(Err(mpsc::TryRecvError::Empty)) => {}
                Some(Ok((folders, failed))) => {
                    names.reading = None;
                    came |= failed.is_some();
                    names.failed = failed;
                    if folders.iter().any(|folder| folder.known.is_some()) {
                        names.take(view, folders, recent);
                        names.ask(parse_file(&self.list.text.value));
                    }
                }
                Some(Err(_)) => {
                    names.reading = None;
                    names.failed = Some((String::new(), Issue::Access));
                    came = true;
                }
            }
            if let Some(found) = names.search.as_mut().and_then(Search::ready) {
                names.found = found;
                came = true;
            }
        }
        if came {
            self.find_again(near);
        }
        came
    }

    /// Finds what is typed again in lists that are others now. The row the
    /// user went to stays chosen, wherever it is: Return must lead where it
    /// led a moment ago. `near` is what [`Self::near`] told before.
    fn find_again(&mut self, near: Vec<(Goal, String)>) {
        self.find();
        let now = |(goal, line): &(Goal, String)| self.rows.iter().position(|&row| self.leads(row).is_some_and(|(to, said)| to.same(goal) && said == line));
        if let Some(at) = near.iter().find_map(now) {
            self.list.follow(at);
        }
    }

    /// The row the user went to, by where it leads, as its place in its list
    /// may be another's in a moment; then those about it, for one that is
    /// gone. None while the first is chosen as it came.
    fn near(&self) -> Vec<(Goal, String)> {
        let Some(at) = self.list.went_to().filter(|&at| at < self.rows.len()) else { return vec![] };
        let (before, from) = self.rows.split_at(at);
        let about = from.iter().take(NEAR).chain(before.iter().rev().take(NEAR));
        about.filter_map(|&row| self.leads(row)).map(|(goal, line)| (goal.into_owned(), line.to_owned())).collect()
    }

    pub fn terminal(&self) -> Option<u32> {
        self.names.as_ref().map(|names| names.terminal)
    }

    fn typed(&self) -> &str {
        self.list.text.value.trim()
    }

    fn find(&mut self) {
        let typed = self.typed().to_owned();
        self.rows.clear();
        let only_here = self.only_here();
        if self.scope == Scope::Conversations {
            let typed = prefixed(&typed).1;
            let words: Vec<String> = fold(&typed.replace('"', " ")).split_whitespace().map(str::to_owned).collect();
            let found: Vec<usize> = (0..self.talks.len()).filter(|&at| !only_here || at < self.talks_here).filter(|&at| words.is_empty() || self.talks[at].grade(&words).is_some()).collect();
            // A head only where there are both; and one over those that came
            // from a computer once the others showed.
            let mut under = None;
            for row in found {
                let of = self.talks_late.iter().rev().find(|(from, _)| row >= *from).map(|&(_, computer)| computer);
                let group = (row >= self.talks_here, of);
                if under.is_some_and(|under| under != group) || under.is_none() && of.is_some() {
                    self.rows.push(of.map_or(Row::Head("Other projects"), Row::Computer));
                }
                under = Some(group);
                self.rows.push(Row::Conversation(row));
            }
            if !words.is_empty() && !self.hits.is_empty() {
                self.rows.push(Row::Head("Said in conversations"));
                self.rows.extend((0..self.hits.len()).map(Row::Said));
            }
            return;
        }
        // A sign before the words keeps All to one kind, as `?` lists them;
        // in the tab of its own kind it changes nothing.
        let (only, typed) = match prefixed(&typed) {
            (Some(Only::Commands), rest) if self.scope == Scope::Commands => (None, rest.to_owned()),
            (only, rest) if self.scope == Scope::Everything => (only, rest.to_owned()),
            _ => (None, typed.clone()),
        };
        let words: Vec<String> = fold(&typed.replace('"', " ")).split_whitespace().map(str::to_owned).collect();
        if words.is_empty() {
            self.rows = match (only, self.scope) {
                (Some(Only::Commands), _) => (0..self.commands.len()).map(Row::Command).collect(),
                (Some(Only::Conversations), _) => (0..self.talks.len()).filter(|&at| !only_here || at < self.talks_here).map(Row::Conversation).collect(),
                (Some(Only::Kinds), _) => (0..KINDS.len()).map(Row::Kind).collect(),
                (None, Scope::Commands) => self.command_rows(),
                (None, Scope::Servers) => self.server_rows(""),
                (None, _) => self.places.iter().enumerate().filter(|(_, place)| !place.tab).map(|(at, _)| Row::Place(at)).collect(),
            };
            return;
        }
        let servers = self.server_rows(&typed);
        let ranked = |entries: &[Entry]| {
            let mut found: Vec<_> = entries.iter().enumerate().filter_map(|(at, entry)| Some((entry.grade(&words)?, at))).collect();
            found.sort_by_key(|&(grade, _)| grade);
            found
        };
        let (places, commands, mut talks, settings) = (ranked(&self.places), ranked(&self.commands), ranked(&self.talks), ranked(&self.settings));
        if only_here {
            talks.retain(|&(_, at)| at < self.talks_here);
        }
        // The file search has its own order: how good its first is, is
        // judged by the same rule.
        let files: Vec<usize> = self.names.as_ref().map(|names| names.found.clone()).unwrap_or_default();
        let best = self.names.as_ref().and_then(|names| {
            let path = fold(&names.among.as_ref()?.told(*files.first()?)?);
            let (folder, name) = path.rsplit_once('/').unwrap_or(("", &path));
            let query = fold(parse(&typed).0);
            Some(score(&query, name, folder, "").unwrap_or(5))
        });
        let mut kinds = vec![
            (places.first().map(|found| found.0), "Workspaces", places.iter().map(|&(_, at)| Row::Place(at)).collect::<Vec<_>>()),
            (best, "Files", files.into_iter().map(Row::File).collect()),
            (commands.first().map(|found| found.0), "Commands", commands.iter().map(|&(_, at)| Row::Command(at)).collect()),
            ((!servers.is_empty()).then_some(0), "Servers", servers),
            (talks.first().map(|found| found.0), "Conversations", talks.iter().map(|&(_, at)| Row::Conversation(at)).collect()),
            (settings.first().map(|found| found.0), "Settings", settings.iter().map(|&(_, at)| Row::Setting(at)).collect()),
            // Found by its computer: after what is found by its name.
            ((!self.hits.is_empty()).then_some(4 * words.len()), "Said in conversations", (0..self.hits.len()).map(Row::Said).collect()),
        ];
        kinds.retain(|(grade, ..)| grade.is_some());
        // A tab keeps to its kind, and a sign typed first in All to one.
        match (self.scope, only) {
            (Scope::Commands, _) | (_, Some(Only::Commands)) => kinds.retain(|(_, name, _)| matches!(*name, "Commands" | "Settings")),
            (Scope::Servers, _) => kinds.retain(|(_, name, _)| *name == "Servers"),
            (_, Some(Only::Conversations)) => kinds.retain(|(_, name, _)| matches!(*name, "Conversations" | "Said in conversations")),
            (_, Some(Only::Kinds)) => kinds.clear(),
            _ => {}
        }
        // What answers best comes first.
        kinds.sort_by_key(|(grade, ..)| grade.map(|grade| grade / words.len().max(1)));
        let most = if kinds.len() > 1 { FEW } else { MANY };
        for (_, name, rows) in kinds {
            if self.scope == Scope::Everything {
                self.rows.push(Row::Head(name));
            }
            self.rows.extend(rows.into_iter().take(most));
        }
    }

    /// The commands before anything is typed in their tab: those used most
    /// first, then each menu's under the menu's name, then the agents and
    /// the actions, each under theirs.
    fn command_rows(&self) -> Vec<Row> {
        let mut rows = Vec::with_capacity(self.commands.len() + 12);
        let mut under = "";
        for (at, entry) in self.commands.iter().enumerate() {
            let first = matches!(entry.goal, Goal::Command(command) if FIRST.contains(&command));
            if !first && entry.group != under && !entry.group.is_empty() {
                under = entry.group;
                rows.push(Row::Head(under));
            }
            rows.push(Row::Command(at));
        }
        rows
    }

    fn lay_out(&self, size: (usize, usize), scale: f64) -> super::picker::Layout {
        // Of a message found, who said it and where stands under its line.
        let high = |row: &Row| match row {
            Row::Head(_) | Row::Computer(_) => High::Head,
            Row::Said(_) => High::Two,
            _ => High::Row,
        };
        let rows: Vec<High> = self.rows.iter().map(high).collect();
        // The tabs under the field; nothing found is said as the window's
        // one empty state, or with what was searched under it.
        let spare = if self.scope == Scope::Conversations { look::spare(size, scale) } else { 0 };
        self.list.lay_out_tabbed(size, scale, &rows, TABS_HIGH, spare).with_empty(Icon::Search).with_told(&self.note(), &self.below(), size.1)
    }

    /// Whether a key pressed does this here, as the table of each place's
    /// keys says.
    fn means(key: &desktop::window::Key, act: &str) -> bool {
        super::place_keys::place("search").and_then(|here| here.act(key, |asked| asked == act)).is_some()
    }

    pub fn input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        view.request_frame();
        let layout = self.lay_out(size, scale);
        // The row of tabs: a tab, the tabs with no room, and where
        // conversations are looked for.
        let tabs = self.tabs_laid(&layout, scale);
        // A press on the look is none beside the card, which closes it.
        let look = self.look_at(&layout, size, scale).and_then(|spot| self.looks.rect(spot, scale));
        match event {
            Event::Mouse(mouse) if look.is_some_and(|look| look.contains(mouse.x, mouse.y)) && mouse.kind != MouseKind::Up => {
                if mouse.kind == MouseKind::Moved {
                    desktop::window::set_pointer(desktop::window::Pointer::Arrow);
                    view.tool_tip(None);
                    self.hover = None;
                    self.list.left();
                }
                return Outcome::Stay;
            }
            Event::Mouse(mouse) if mouse.kind == MouseKind::Moved => self.pointed |= layout.row_at(mouse.x, mouse.y).is_some(),
            Event::Key(key) if key.kind == Some(KeyKind::Down) => self.pointed = false,
            Event::Text(_) | Event::Paste(_) => self.pointed = false,
            _ => {}
        }
        let mut chosen = None;
        match event {
            Event::Mouse(mouse) => {
                let spot = tabs.at(mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        self.hover = spot;
                        let tip = tabs.tip(mouse.x, mouse.y).or_else(|| layout.whole(mouse.x, mouse.y, |at| self.item(at, None)));
                        view.tool_tip(tip.as_deref());
                        if spot.is_some() {
                            desktop::window::set_pointer(desktop::window::Pointer::Link);
                            return Outcome::Stay;
                        }
                    }
                    MouseKind::Down if mouse.button == 0 => match spot {
                        Some(Spot::Tab(scope)) => {
                            self.set_scope(view, scope);
                            return Outcome::Stay;
                        }
                        Some(Spot::More) => {
                            let folded = tabs.row.tabs_folded.iter().filter_map(|&i| Scope::TABS.get(i).copied()).collect();
                            let here = (self.chips() && tabs.chips.is_none()).then_some(self.here_only);
                            return Outcome::Tabs(folded, here, tabs.row.spots.rect(page::Part::MoreTabs).unwrap_or_default());
                        }
                        Some(Spot::Chip(here)) => chosen = Some(here),
                        None => {}
                    },
                    _ => {}
                }
            }
            Event::Left => self.hover = None,
            // Tab goes from This Project to Everything and back.
            Event::Key(key) if key.kind == Some(KeyKind::Down) && self.chips() && Self::means(key, "chips") => chosen = Some(!self.here_only),
            _ => {}
        }
        if let Some(here) = chosen {
            self.keep_to(view, here);
            return Outcome::Stay;
        }
        // A server can be opened in more than one way.
        let asked = match event {
            Event::Mouse(mouse) if mouse.kind == MouseKind::Down && mouse.button == 1 => layout.row_at(mouse.x, mouse.y),
            Event::Key(key) if key.kind == Some(KeyKind::Down) && Self::means(key, "menu") && self.list.text.value.len() == self.list.text.cursor => self.list.chosen(&layout),
            _ => None,
        };
        if let Some(at) = asked
            && let Some(Row::Server(server)) = self.rows.get(at)
            && let (Some(goal), Some(rect)) = (self.server(*server), layout.rect(at))
        {
            return Outcome::Menu(goal, rect);
        }
        // What else is done with a conversation stands in its menu.
        let resumes = |row: Option<&Row>| match row {
            Some(Row::Conversation(talk)) => Some(self.talks[*talk].goal.clone()),
            Some(Row::Said(hit)) => match &self.hits[*hit].goal {
                Goal::Said(route, conversation, _) => Some(Goal::Resume(route.clone(), conversation.clone(), None)),
                _ => None,
            },
            _ => None,
        };
        if let Some(at) = asked
            && let Some(goal) = resumes(self.rows.get(at))
            && let Some(rect) = layout.rect(at)
        {
            return Outcome::Menu(goal, rect);
        }
        match self.list.input(view, event, &layout) {
            Pick::Stay => Outcome::Stay,
            Pick::Typed => {
                if let Some(names) = &mut self.names {
                    names.ask(parse_file(&self.list.text.value));
                }
                self.ask_saying(view);
                self.settle_talks();
                self.find();
                Outcome::Stay
            }
            // Only Escape leaves from here. One Backspace too many would
            // delete in the prompt behind it.
            Pick::Back if !matches!(event, Event::Key(key) if key.code == 0x35) => Outcome::Stay,
            Pick::Close | Pick::Back => Outcome::Close,
            // There is no button: ⌘Return takes the row chosen, as Return.
            Pick::Done => self.list.chosen(&layout).map_or(Outcome::Stay, |at| self.take(view, at)),
            Pick::Take(at) => self.take(view, at),
        }
    }

    /// Goes where the row at `at` leads. A kind leads nowhere: its sign is
    /// typed, for what follows it.
    fn take(&mut self, view: View, at: usize) -> Outcome {
        let Some(&row) = self.rows.get(at) else { return Outcome::Stay };
        if let Row::Kind(kind) = row {
            self.list.text = super::text_field::TextField::new(KINDS[kind].0.to_owned(), false);
            self.list.reset();
            self.ask_saying(view);
            self.find();
            return Outcome::Stay;
        }
        self.leads(row).map_or(Outcome::Stay, |(goal, _)| Outcome::Go(goal.into_owned()))
    }

    /// Where a row leads, and of a message the line it shows: a conversation
    /// can have more than one that was found.
    fn leads(&self, row: Row) -> Option<(Cow<'_, Goal>, &str)> {
        let goal = match row {
            Row::Head(_) | Row::Computer(_) | Row::Kind(_) => return None,
            Row::Place(at) => Cow::Borrowed(&self.places.get(at)?.goal),
            Row::Command(at) => Cow::Borrowed(&self.commands.get(at)?.goal),
            Row::Conversation(at) => Cow::Borrowed(&self.talks.get(at)?.goal),
            Row::Setting(at) => Cow::Borrowed(&self.settings.get(at)?.goal),
            Row::Said(at) => {
                let hit = self.hits.get(at)?;
                return Some((Cow::Borrowed(&hit.goal), &hit.name));
            }
            Row::Server(at) => Cow::Owned(self.server(at)?),
            Row::File(at) => {
                let names = self.names.as_ref()?;
                let (folder, path) = names.among.as_ref()?.at(at)?;
                Cow::Owned(Goal::File(names.ids.get(folder)?.clone(), path.to_owned(), parse(self.typed()).1))
            }
        };
        Some((goal, ""))
    }

    /// The servers that match, those of the computer in front first, each by
    /// its place among all of them.
    fn server_rows(&self, typed: &str) -> Vec<Row> {
        let mut first = 0;
        let mut rows = Vec::new();
        for servers in &self.servers {
            rows.extend(servers.matches(typed).into_iter().map(|at| Row::Server(first + at)));
            first += servers.count();
        }
        rows
    }

    /// The server at a place among all of them, with those of its computer.
    fn server_at(&self, mut at: usize) -> Option<(&Servers, &crate::bridge::preview::Server)> {
        for servers in &self.servers {
            match servers.row(at) {
                Some(server) => return Some((servers, server)),
                None => at -= servers.count(),
            }
        }
        None
    }

    /// What is said where no server is found: why the computer in front could
    /// not tell its own, that there is none, or that none matches.
    fn no_servers(&self) -> &'static str {
        let front = self.servers.first();
        if self.servers.iter().any(|servers| servers.count() > 0) { "No matching servers" } else { front.map_or(LOOKING, Servers::empty) }
    }

    fn server(&self, at: usize) -> Option<Goal> {
        let (servers, server) = self.server_at(at)?;
        Some(Goal::Server(servers.route.clone(), *server))
    }

    pub fn select_all(&mut self) {
        self.list.text.select_all();
    }

    fn item<'a>(&'a self, at: usize, theme: Option<(&Theme, u8)>) -> Item<'a> {
        let entry = |entry: &'a Entry| Item {
            face: match &entry.face {
                Face::Icon(icon) => Face::Icon(*icon),
                Face::Tile(letters, hue) => Face::Tile(letters.clone(), *hue),
                Face::None => Face::None,
            },
            name: entry.name.as_str().into(),
            aside: entry.aside.as_str().into(),
            end: entry.end.as_str().into(),
            ink: None,
            state: theme.and_then(|(theme, step)| entry.state.icon(entry.inferred, step, theme)),
        };
        match self.rows[at] {
            Row::Head(name) => Item { face: Face::None, name: name.into(), aside: "".into(), end: "".into(), ink: None, state: None },
            Row::Computer(of) => Item { face: Face::None, name: called(self.conversations.computer(of)).into(), aside: "".into(), end: "".into(), ink: None, state: None },
            Row::Place(at) => entry(&self.places[at]),
            // Their tab lists them under their menus' names, until something
            // is typed: a row is its name and its keys, and what else it
            // says. The best match first, each says its menu again.
            Row::Command(at) if self.scope == Scope::Commands => {
                let command = &self.commands[at];
                let named = self.typed().is_empty() && command.aside == command.group;
                Item { face: Face::None, aside: if named { "" } else { command.aside.as_str() }.into(), ..entry(command) }
            }
            Row::Setting(at) if self.scope == Scope::Commands => Item { face: Face::None, ..entry(&self.settings[at]) },
            Row::Command(at) => entry(&self.commands[at]),
            Row::Conversation(at) => entry(&self.talks[at]),
            Row::Said(at) => entry(&self.hits[at]),
            Row::Setting(at) => entry(&self.settings[at]),
            Row::Kind(at) => {
                let (sign, name, aside) = KINDS[at];
                Item { face: Face::Tile(sign.into(), 0), name: name.into(), aside: aside.into(), end: "".into(), ink: None, state: None }
            }
            Row::Server(at) => {
                let (name, aside, end) = self.server_at(at).map_or_else(Default::default, |(servers, server)| {
                    let computer = servers.route.name();
                    let end = if computer == "local" { String::new() } else { computer.to_owned() };
                    let of = servers.workspace(server);
                    (format!("localhost:{}", server.port), of.map_or_else(|| server.runtime.to_owned(), |of| format!("{of} · {}", server.runtime)), end)
                });
                Item { face: Face::Icon(Icon::Server), name: name.into(), aside: aside.into(), end: end.into(), ink: None, state: None }
            }
            Row::File(at) => {
                let path = self.names.as_ref().and_then(|names| names.among.as_ref()?.told(at)).unwrap_or_default();
                let (folder, name) = path.rsplit_once('/').unwrap_or(("", &*path));
                Item { face: Face::Icon(Icon::File), name: name.to_owned().into(), aside: folder.to_owned().into(), end: "".into(), ink: None, state: None }
            }
        }
    }

    fn hint(&self) -> &'static str {
        match self.scope {
            // What has a tab of its own is named there.
            Scope::Everything => "Search workspaces, files and settings",
            Scope::Commands => "Run a command",
            Scope::Servers => "Find a development server by name or port",
            Scope::Conversations => "Find a conversation to resume",
        }
    }

    /// What a list with no rows says: that it is looked for still, why it
    /// could not be, or that there is none.
    fn note(&self) -> Cow<'_, str> {
        const AWAY: &str = "This computer is not connected";
        let nothing = self.typed().is_empty();
        Cow::Borrowed(match self.scope {
            Scope::Commands => "Nothing found",
            Scope::Servers => match self.servers.first() {
                Some(_) if self.waits() => LOOKING,
                Some(_) => self.no_servers(),
                None if self.away => AWAY,
                None => LOOKING,
            },
            Scope::Conversations => match self.conversations.front() {
                None if self.away => AWAY,
                None => LOOKING,
                Some(Conversations { error: Some(reason), .. }) => reason,
                Some(_) if self.waits() => LOOKING,
                Some(_) if nothing && self.only_here() => "No conversations of this project yet",
                Some(_) if nothing => "No conversations to resume here yet",
                Some(_) => match self.said.first().and_then(|said| said.error.as_deref()) {
                    Some(reason) => reason,
                    None => return self.none_found(),
                },
            },
            Scope::Everything if nothing && self.telling => LOOKING,
            Scope::Everything if nothing => "No workspaces yet: type to find a command, a setting or a conversation",
            Scope::Everything => {
                if self.waits() {
                    LOOKING
                } else if self.typed().starts_with(':') {
                    // A port typed asks for servers alone.
                    if self.servers.is_empty() { if self.away { AWAY } else { "Nothing found" } } else { self.no_servers() }
                } else if self.away {
                    "Nothing found while this computer is not connected"
                } else {
                    return self.none_found();
                }
            }
        })
    }

    /// The computers that are not connected, where every one is looked through for
    /// what is typed and not the one in front alone.
    fn left_out(&self) -> &[String] {
        let everywhere = match self.scope {
            Scope::Everything => !self.typed().starts_with(['>', '?', ':']) && !self.only_here(),
            Scope::Conversations => !self.only_here(),
            Scope::Commands | Scope::Servers => false,
        };
        if everywhere { &self.offline } else { &[] }
    }

    /// That there is none, as far as the computers that answer can tell: one
    /// that did not read all its conversations may have it.
    fn none_found(&self) -> Cow<'_, str> {
        match self.left_out() {
            _ if self.ended() => PART.into(),
            [] => "Nothing found".into(),
            [name] => format!("Nothing found while {name} is not connected").into(),
            names => format!("Nothing found while {} computers are not connected", names.len()).into(),
        }
    }

    /// Whether a computer was asked no further before it had read all its
    /// conversations.
    fn ended(&self) -> bool {
        self.said.iter().any(|said| said.short().is_some())
    }

    /// The computers that are not connected, in a few words, and what that means
    /// for what is typed.
    fn offline_says(&self) -> Option<[String; 2]> {
        let whole = match self.left_out() {
            [] => return None,
            [name] => format!("{name} is not connected"),
            names => format!("{} computers are not connected", names.len()),
        };
        Some([format!("{whole}: not searched"), whole])
    }

    /// What each computer looked through for the words typed: of those that
    /// answered, the one in front first.
    fn answers(&self) -> Vec<looked::Answer<'_>> {
        self.said.iter().filter_map(|said| Some((said.route().name(), said.found.as_ref()?.looked.as_ref(), said.short()))).collect()
    }

    /// What the computers lack to list every conversation.
    fn lacks(&self) -> Vec<String> {
        self.conversations.lacks()
    }

    /// What a list with no rows says under [`Self::note`]: whose
    /// conversations were looked through where nothing was found, and what
    /// was not and why. None while that is not known.
    fn below(&self) -> Vec<String> {
        if !self.rows.is_empty() || self.away || self.waits() {
            return Vec::new();
        }
        if self.scope == Scope::Conversations {
            let failed = self.conversations.front().is_none_or(|talks| talks.error.is_some()) || self.said.first().is_some_and(|said| said.error.is_some());
            if failed || self.typed().is_empty() {
                return if failed { Vec::new() } else { self.lacks() };
            }
        }
        // Where only another kind is looked for, none of them was asked.
        let mut says = looked::searched(&self.answers());
        // The line over it says that but where a computer ended early.
        says.extend(self.offline_says().filter(|_| self.ended()).map(|[says, _]| says + "."));
        says.extend(self.said.iter().filter_map(|said| said.error.clone()));
        says
    }

    pub fn draw(&self, size: (usize, usize), scale: f64, theme: &Theme, step: u8, marks: &mut Vec<Mark<'_>>) -> Rect {
        super::picker::behind(size, theme, marks);
        let layout = self.lay_out(size, scale);
        let caret = self.list.draw(&layout, theme, self.hint(), &self.note(), None, |at| self.item(at, Some((theme, step))), marks);
        let hits = self.marked(&layout);
        let mut p = Paint { marks, scale };
        // The words in the lines that were said.
        for (rect, at, hit) in hits {
            let (line, Some(spots)) = (self.hits[hit].name.as_str(), self.spots(hit)) else { continue };
            let name = layout.name(rect, &self.item(at, None));
            for &(at, end) in spots {
                let before = (Style::Title.wide(&line[..at]) * scale).round() as i32;
                let wide = (Style::Title.wide(&line[at..end]) * scale).round() as i32;
                if before + wide > name.width {
                    break;
                }
                let under = Rect { x: name.x + before, y: name.y + name.height / 2 + p.px(7.5), width: wide, height: p.px(1.).max(1) };
                p.fill(under, 1., tint(theme.accent(), 0xff));
            }
        }
        self.draw_tabs(&layout, theme, &mut p);
        if let Some(spot) = self.look_at(&layout, size, scale) {
            self.looks.draw(spot, scale, theme, marks);
        }
        caret
    }

    /// The rows of messages in sight: where each is, which row it is, and
    /// the message it shows.
    fn marked(&self, layout: &super::picker::Layout) -> Vec<(Rect, usize, usize)> {
        let said = |at: usize| if let Some(Row::Said(hit)) = self.rows.get(at) { Some(*hit) } else { None };
        (0..self.rows.len()).filter_map(|at| Some((layout.rect(at)?, at, said(at)?))).collect()
    }

    /// Where the words are in a message's line, as its computer told.
    fn spots(&self, hit: usize) -> Option<&[(usize, usize)]> {
        let mut left = hit;
        for said in &self.said {
            for (_, hits) in said.found.iter().flat_map(|found| &found.talks) {
                if left < hits.len() {
                    return Some(&hits[left].spots);
                }
                left -= hits.len();
            }
        }
        None
    }

    /// The row of tabs under the field: the tabs from the left, under the
    /// field's icon; at the right where conversations are looked for, while
    /// they are; and between them how far the computers read, which moves
    /// neither.
    fn tabs_laid(&self, layout: &super::picker::Layout, scale: f64) -> Tabs {
        let px = |n: f64| (n * scale).round() as i32;
        let band = layout.band();
        let inner = Rect { x: band.x + px(3.), width: band.width - px(4.), ..band };
        let room = f64::from(inner.width) / scale;
        let slot = CHIPS.iter().map(|words| Style::Quiet.wide(words) + 22.).sum::<f64>() + 6.;
        // The chips, where they fit beside the tab shown and the "…" of the
        // rest; Tab goes from one to the other all the same.
        let fewest = page::LEFT + Style::Title.wide(self.scope.label()) + 18. + super::theme::scale::CONTROL_HIGH + 18. + slot + page::GAP + page::RIGHT;
        let chips = self.chips() && fewest <= room;
        let slot = if chips { slot } else { 0. };
        let mut row = page::row_at(inner, &self.tab_row(slot), scale);
        // Its line goes from one edge of the card to the other.
        let edge = px(1.).max(1);
        row.rect = Rect { x: band.x + edge, width: band.width - 2 * edge, ..band };
        let chips = row.spots.rect(page::Part::Slot(0)).filter(|_| chips).map(|r| super::look::segments(&CHIPS, r.x + r.width, r.y + r.height / 2, scale));
        let from = row.spots.parts.iter().filter(|(part, _)| matches!(part, page::Part::Tab(_) | page::Part::MoreTabs)).map(|(_, r)| r.x + r.width).max().unwrap_or(inner.x) + px(14.);
        let to = chips.as_ref().map_or(inner.x + inner.width - px(page::RIGHT), |(whole, _)| whole.x - px(10.));
        let told = self.told().and_then(|words| {
            let wide = |words: &str| (Style::Message.wide(words) * scale).ceil() as i32 + 1;
            // What is over in a moment needs no sign in place of its words.
            let sign = || (!words[2].ends_with('…')).then(|| (px(16.), String::new()));
            let (width, shown) = words.iter().map(|words| (wide(words), words.clone())).find(|(width, _)| *width <= to - from).or_else(sign)?;
            (width <= to - from).then(|| (Rect { x: to - width, width, ..band }, shown, words[0].clone()))
        });
        Tabs { row, chips, told, slot }
    }

    /// What is said beside the tabs, in fewer words each: how far the
    /// computers read, what was not looked through and why, or that more
    /// may come. A list with no rows says it itself.
    fn told(&self) -> Option<[String; 3]> {
        if let Some(reading) = self.said.iter().find_map(Saying::reading) {
            return Some([reading, "Still reading…".into(), "Reading…".into()]);
        }
        let typed = !self.typed().is_empty();
        if self.away && self.scope == Scope::Everything && typed && !self.rows.is_empty() {
            return Some(["This computer is not connected: its files and conversations were not searched".into(), "This computer is not connected".into(), "Not connected".into()]);
        }
        if let Some(said) = self.said.iter().find(|said| said.error.is_some())
            && !(self.rows.is_empty() && (self.scope == Scope::Conversations || !self.waits()))
        {
            let computer = match said.route().name() {
                "local" if cfg!(target_os = "macos") => "This Mac",
                "local" => "This computer",
                name => name,
            };
            return Some([said.error.clone()?, format!("{computer} was not searched"), PART.into()]);
        }
        // A computer that could not list its conversations, where another did.
        if self.scope == Scope::Conversations
            && !self.rows.is_empty()
            && let Some((computer, why)) = self.conversations.failed()
        {
            let short = format!("Nothing of {} is listed", looked::called(computer));
            return Some([why.to_owned(), short, "Not all listed".into()]);
        }
        // Files are found in All, unless a sign keeps it to another kind.
        let files = self.scope == Scope::Everything && typed && !self.typed().starts_with(['>', '@', '?', '#', ':']);
        if let Some((name, failed)) = self.names.as_ref().and_then(|names| names.failed.as_ref()).filter(|_| files) {
            let why = failed.unlisted();
            return Some(match name.as_str() {
                "" => [format!("{why}: its files were not searched"), "Files were not searched".into(), PART.into()],
                name => [format!("{why}: the files of {name} were not searched"), format!("The files of {name} were not searched"), PART.into()],
            });
        }
        if self.rows.is_empty() {
            return None;
        }
        let untold = |says: Vec<String>| (!says.is_empty()).then(|| [says.join(" "), PART.into(), PART.into()]);
        // The list as it is before anything is typed: of conversations it
        // says whose are missing.
        if !typed && self.scope != Scope::Conversations {
            return None;
        }
        if self.slow {
            return Some([LOOKING; 3].map(str::to_owned));
        }
        if !typed {
            return match self.offline_says() {
                Some([_, whole]) => Some([format!("{whole}: not listed"), whole, "Not all listed".into()]),
                None => untold(self.lacks()),
            };
        }
        // What a computer that is not connected has is missing from the rows.
        match self.offline_says() {
            None => untold(looked::left_out(&self.answers())),
            Some([says, whole]) => Some([says, whole, PART.into()]),
        }
    }

    fn tab_row(&self, slot: f64) -> page::Row<'static> {
        page::Row { tabs: &TAB_WORDS, chosen: Scope::TABS.iter().position(|scope| *scope == self.scope), slot, ..page::Row::default() }
    }

    fn draw_tabs(&self, layout: &super::picker::Layout, theme: &Theme, p: &mut Paint<'_, '_>) {
        let tabs = self.tabs_laid(layout, p.scale);
        let hover = match self.hover {
            Some(Spot::Tab(scope)) => Scope::TABS.iter().position(|tab| *tab == scope).map(page::Part::Tab),
            Some(Spot::More) => Some(page::Part::MoreTabs),
            _ => None,
        };
        page::row(p, &tabs.row, &self.tab_row(tabs.slot), page::Lit::hover(hover), theme, &mut page::quiet);
        match &tabs.told {
            Some((at, words, _)) if words.is_empty() => p.icon(*at, Icon::Info, theme.chrome.tertiary),
            Some((at, words, _)) => p.text(*at, words, Style::Message, Align::End, theme.chrome.tertiary),
            None => {}
        }
        if let Some((whole, each)) = &tabs.chips {
            let over = match self.hover {
                Some(Spot::Chip(here)) => Some(usize::from(!here)),
                _ => None,
            };
            super::look::segmented(p, *whole, each, &CHIPS, Some(usize::from(!self.only_here())), over, super::look::State::REST, theme);
        }
    }

    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        let layout = self.lay_out(size, scale);
        let mut note = if self.rows.is_empty() { format!("search-note 0 0 0 0 {}\n", self.note()) } else { String::new() };
        note.extend(self.below().iter().map(|says| format!("search-below 0 0 0 0 {says}\n")));
        // The row of tabs: each tab by its scope's word, the one shown
        // chosen; the tabs with no room behind "…"; the chips; the words.
        let tabs = self.tabs_laid(&layout, scale);
        let mut row = String::new();
        for (part, rect) in &tabs.row.spots.parts {
            match part {
                page::Part::Tab(i) => {
                    let Some(scope) = Scope::TABS.get(*i) else { continue };
                    let chosen = if *scope == self.scope { " chosen" } else { "" };
                    row.push_str(&format!("search-tab {} {rect}{chosen} {}\n", scope.word(), scope.label()));
                }
                page::Part::MoreTabs => {
                    let folded: Vec<&str> = tabs.row.tabs_folded.iter().filter_map(|&i| Scope::TABS.get(i).map(|scope| scope.label())).collect();
                    row.push_str(&format!("search-tab more {rect} {}\n", folded.join(", ")));
                }
                _ => {}
            }
        }
        if let Some((rect, words, all)) = &tabs.told {
            let sign = if words.is_empty() { format!("sign {all}") } else { words.clone() };
            row.push_str(&format!("search-reading {rect} {sign}\n"));
        }
        if let Some((_, each)) = &tabs.chips {
            for (at, rect) in each.iter().enumerate() {
                let here = at == 0;
                let on = if here == self.only_here() { " on" } else { "" };
                row.push_str(&format!("search-chip {} {rect}{on}\n", if here { "here" } else { "everything" }));
            }
        }
        let look = self.look_at(&layout, size, scale).map_or(String::new(), |spot| self.looks.describe(spot, scale));
        format!("search {} {}\n{note}{row}{look}{}", self.scope.word(), layout.card, self.list.describe(&layout, |at| self.item(at, None)))
    }
}

/// Whether conversations are looked for in the project in front alone, as
/// it was chosen last while Moonship runs.
static HERE_ONLY: AtomicBool = AtomicBool::new(false);

/// What a sign typed first keeps Search to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Only {
    Commands,
    Conversations,
    /// What each sign finds, as rows.
    Kinds,
}

/// The signs, what each finds and how, as `?` lists them.
const KINDS: [(&str, &str, &str); 4] = [
    (">", "Commands and settings", "by name"),
    ("@", "Conversations", "by title, or by what was said in them"),
    ("#", "Tabs", "by number, as #3"),
    (":", "Development servers", "by port, as :3000"),
];

/// The sign typed first, and the words after it.
fn prefixed(typed: &str) -> (Option<Only>, &str) {
    let only = match typed.chars().next() {
        Some('>') => Only::Commands,
        Some('@') => Only::Conversations,
        Some('?') => Only::Kinds,
        _ => return (None, typed),
    };
    (Some(only), typed[1..].trim_start())
}

/// What the file search looks for: nothing after a sign that keeps Search
/// to another kind, as a tab's number and a server's port do.
fn parse_file(typed: &str) -> &str {
    let words = typed.trim_start();
    if prefixed(words).0.is_some() || words.starts_with(['#', ':']) { "" } else { typed }
}

/// Every setting, found by its title, its group and its name in the file.
fn settings() -> Vec<Entry> {
    super::settings_screen::findable()
        .into_iter()
        // Its command is found, with its keys.
        .filter(|(word, ..)| word != "keyboard-shortcuts")
        .map(|(word, title, group, keys)| Entry {
            goal: Goal::Setting(word),
            face: Face::Icon(Icon::Settings),
            name: title.to_owned(),
            aside: format!("Settings · {group}"),
            end: String::new(),
            state: Default::default(),
            inferred: false,
            words: [fold(title), fold(group), fold(&format!("settings preferences {keys}"))],
            tab: false,
            group: "",
        })
        .collect()
}

impl Names {
    fn read(&mut self, view: View, mut folders: Vec<Folder>) {
        let (tx, rx) = mpsc::channel();
        let (connection, waker) = (self.connection.clone(), view.waker());
        let reading = std::thread::Builder::new().name("file-names".into()).spawn(move || {
            let unknown: Vec<usize> = (0..folders.len()).filter(|&at| folders[at].known.is_none()).collect();
            let lists = lists(&connection, unknown.iter().map(|&at| folders[at].call.clone()).collect());
            let mut failed = None;
            for (at, list) in unknown.into_iter().zip(lists) {
                match list {
                    Ok(list) => folders[at].known = Some(Arc::new(list)),
                    Err(issue) => failed = failed.or_else(|| Some((folders[at].name.clone(), issue))),
                }
            }
            if tx.send((folders, failed)).is_ok() {
                waker.wake();
            }
        });
        self.reading = reading.is_ok().then_some(rx);
    }

    /// Those that were told: one of several repositories that could not be
    /// read leaves the files of the others.
    fn take(&mut self, view: View, folders: Vec<Folder>, recent: &Recent) {
        let way = |name: String| if name.is_empty() { name } else { format!("{name}/") };
        let there = folders.into_iter().filter_map(|folder| Some((folder.id, (way(folder.name), folder.known?))));
        let (ids, lists) = there.unzip();
        let among = Among::several(lists);
        self.ids = ids;
        self.recents = recent.among(&among);
        self.search = Search::new(view, among.clone());
        self.among = Some(among);
    }

    fn ask(&mut self, typed: &str) {
        if typed.trim().is_empty() {
            self.found.clear();
        } else if let Some(search) = &mut self.search {
            search.filter(typed, &self.recents);
        }
    }
}

/// What a computer is called in a row: this one is not known by its name.
pub fn called(computer: &str) -> &str {
    match computer {
        "local" if cfg!(target_os = "macos") => "This Mac",
        "local" => "This computer",
        name => name,
    }
}

/// The workspaces of a computer and their tabs. Of the one in front those
/// used last come first and the one the user is in comes last: there is no
/// need to go there.
fn found_on(computer: &str, bar: &Bar, several: bool, front: bool) -> Vec<Entry> {
    let place = called(computer);
    let end = if several { place.to_owned() } else { String::new() };
    let here = bar.focus().and_then(|id| bar.projects.workspace(bar.root(id))).map(|ws| ws.id.clone());
    let mut rows: Vec<_> = bar.entries().into_iter().filter(|row| row.start.is_none() && !row.closed()).collect();
    if front {
        let used = |id: &str| bar.projects.workspaces.iter().find(|ws| ws.id == id).map_or(0, |ws| bar.projects.used(ws));
        rows.sort_by_key(|row| (here.as_ref() == Some(&row.workspace), std::cmp::Reverse(used(&row.workspace))));
    }
    let mut found = Vec::new();
    for row in rows {
        let Some(ws) = bar.projects.workspaces.iter().find(|ws| ws.id == row.workspace) else { continue };
        let tabs: Vec<_> = ws.terminals.iter().copied().filter(|&id| bar.has_terminal(id)).collect();
        // A page is found as a tab of its workspace.
        let pages = bar.browsers.keys().filter(|&key| bar.workspace_id(key) == Some(ws.id.as_str()));
        // Its pull request finds it too, by "#128" and by its title.
        let pull = bar.pulls_of(ws).map(|(.., mark)| format!("#{} {}", mark.number, mark.title)).collect::<Vec<_>>().join(" ");
        // One whose agents all sleep is found by that also while it has the
        // sign of an answer not read.
        let asleep = row.agents().next().is_some() && row.agents().all(|id| bar.sleeps(id));
        let sleeps = |sleeps: bool| if sleeps { super::sidebar::State::Asleep.words() } else { "" };
        let branches = ws.branches().map(|(.., branch)| branch).collect::<Vec<_>>().join(" ");
        let more = [&ws.project, &branches, &ws.name, &row.line().to_owned(), &place.to_owned(), &row.state.words().to_owned(), &sleeps(asleep).to_owned(), &ws.folder, &pull];
        let (letters, hue) = bar.tile(&ws.root, &ws.project);
        // Without a project by its sign, and by the folder it is in.
        let of = if ws.temp { super::sidebar::NO_PROJECT } else { row.aside() };
        let aside = if ws.temp { format!("{of} · {}", bar.abbreviate(&ws.folder)) } else { of.to_owned() };
        found.push(Entry {
            goal: Goal::Row(Action::Open { computer: computer.to_owned(), workspace: ws.id.clone(), terminal: row.terminal }),
            face: if ws.temp { Face::Icon(Icon::Prompt) } else { Face::Tile(letters, hue) },
            words: [fold(&row.name), fold(of), fold(&more.map(String::as_str).join(" "))],
            name: row.name.clone(),
            aside,
            end: end.clone(),
            state: row.state,
            inferred: row.guessed(),
            tab: false,
            group: "",
        });
        for id in tabs.iter().flat_map(|&id| std::iter::once(id).chain(bar.helpers_of(id))).chain(pages) {
            let name = bar.name(id).into_owned();
            // The row stands for the tab it is called after, but for one
            // that sleeps there beside another that is awake.
            if fold(&name) == fold(&row.name) && (!bar.sleeps(id) || asleep) {
                continue;
            }
            found.push(Entry {
                goal: Goal::Tab(computer.to_owned(), id),
                face: Face::Icon(bar.kind(id)),
                words: [fold(&name), format!("#{id}"), fold(sleeps(bar.sleeps(id)))],
                name,
                aside: row.name.clone(),
                end: end.clone(),
                state: bar.state(id),
                inferred: bar.guessed(id),
                tab: true,
                group: "",
            });
        }
    }
    if front {
        found.extend(pulls_of(bar));
    }
    found
}

/// The pull requests of the workspaces of a computer, each leading to its
/// page: found by their number whole, "#12" is not "#128", and by title.
/// Among the workspaces of Search they are found only by what is typed.
fn pulls_of(bar: &Bar) -> Vec<Entry> {
    let mut found: Vec<Entry> = bar
        .projects
        .workspaces
        .iter()
        .flat_map(|ws| bar.pulls_of(ws).map(move |pull| (ws, pull)))
        .map(|(ws, (id, of, mark))| {
            let state = match (mark.state.as_str(), mark.checks.as_str()) {
                ("merged" | "closed", _) => super::sidebar::State::Quiet,
                _ if mark.conflict => super::sidebar::State::Failed,
                (_, "failing") => super::sidebar::State::Failed,
                (_, "running" | "waiting") => super::sidebar::State::Working,
                _ => super::sidebar::State::Quiet,
            };
            let number = super::pull_marks::called(of, mark.number);
            Entry {
                goal: Goal::Pull(id.to_owned(), mark.number, mark.url.clone()),
                face: Face::Icon(Icon::PullRequest),
                name: mark.title.clone(),
                aside: format!("{number} · {}", if ws.main() || ws.name == ws.branch { &ws.project } else { &ws.name }),
                end: mark.words(),
                state,
                inferred: false,
                words: [fold(&mark.title), format!("#{}", mark.number), fold(&format!("{} {} {} {}", ws.name, ws.branch, mark.words(), of.unwrap_or_default()))],
                tab: true,
                group: "",
            }
        })
        .collect();
    found.sort_by_key(|entry| match &entry.goal {
        Goal::Pull(_, number, _) => std::cmp::Reverse(*number),
        _ => std::cmp::Reverse(0),
    });
    found
}

/// What the menus can do, with their keys: where no pages of the computer in
/// front are opened here, none of what one does.
fn commands(browserless: bool, unfit: &[Command]) -> Vec<Entry> {
    let mut seen = Vec::new();
    let mut all: Vec<_> = menus::APP.into_iter().flat_map(|menu| menu.items.iter().map(move |item| (menu.title, item))).filter_map(|(menu, item)| {
        let &desktop::window::MenuItem::Command(mut title, tag, ..) = item else { return None };
        let command = Command::numbered(tag)?;
        // A command in two menus is one.
        if seen.contains(&command) {
            return None;
        }
        seen.push(command);
        match command {
            Command::Commands | Command::GoToTerminal | Command::Quit | Command::ClearScrollback | Command::SecureKeyboardEntry => return None,
            command if command.browser() && (browserless || !desktop::browser::available()) || unfit.contains(&command) => return None,
            Command::ToggleSidebar => title = "Toggle Sidebar",
            _ => {}
        }
        let words = [fold(title), fold(menu), fold(aliases(command))];
        Some(Entry {
            goal: Goal::Command(command),
            face: Face::Icon(if command == Command::NewHomeTerminal { Icon::Prompt } else { Icon::Right }),
            // As the menu has it: "New Tab…", which asks what the tab is
            // to be, is not "New Tab", which opens one.
            name: title.to_owned(),
            aside: menu.to_owned(),
            end: super::shortcuts::label(command),
            state: Default::default(),
            inferred: false,
            words,
            tab: false,
            group: menu,
        })
    }).collect();
    all.sort_by_key(|entry| if let Goal::Command(command) = entry.goal { priority(command) } else { FIRST.len() });
    all
}

/// What is offered before anything is typed, and the order of commands that
/// match as well as each other.
const FIRST: [Command; 8] = [
    Command::NewWorkspace,
    Command::NewTerminal,
    Command::Browser,
    Command::NewPaneRight,
    Command::NewPaneBelow,
    Command::Review,
    Command::ShowWaitingAgent,
    Command::Settings,
];

fn priority(command: Command) -> usize {
    FIRST.iter().position(|&first| first == command).unwrap_or(FIRST.len())
}

/// Other words a command is looked for by.
fn aliases(command: Command) -> &'static str {
    match command {
        Command::Browser => "chromium chrome web page tab",
        Command::BrowserTab => "chromium web open link url",
        Command::ResumeConversation => "history earlier session conversation chat claude codex antigravity agent continue resume geçmiş önceki sohbet konuşma sürdür",
        Command::DevelopmentServers => "find local remote dev servers localhost port preview vite node python forwarded ports stop close ssh tunnel",
        Command::WhatsNew => "what's new whats new changelog release notes version updates yenilikler sürüm",
        Command::OpenFolder => "add project browse directory files open path git proje klasör",
        Command::AddRepository => "git repo several repositories monorepo multi together depo ekle",
        Command::NewWorkspace => "create start new workspace task worktree branch project separate agent ajan görev yeni iş çalışma alanı dal",
        Command::Review => "git diff changes staged unstaged files patch review hunk history commit notes compare push pull request",
        Command::SwitchForm => "conversation claude code view form show sohbet",
        Command::Devices => "simulator emulator devices ios android iphone ipad pixel watch phone tablet foldable xcode avd panel mirror live simülatör emülatör cihaz telefon",
        Command::PairPhone => "direct qr pair scan ios ipad iphone mobile device quic sharing access permissions devices settings wifi tailscale",
        Command::Computers => "bridge remote ssh connect network machines map phones iphone ipad android",
        Command::MarkupBrowser => "annotate feedback capture draw",
        Command::NewPaneBelow => "split bottom horizontal",
        Command::NewPaneRight => "split side vertical",
        Command::SetUpAgents => "install moonship skill hook mod extension agents claude codex pi",
        Command::Settings => "preferences theme font",
        Command::ScheduledTasks | Command::NewScheduledTask => "schedule scheduled task cron timer daily nightly every morning automation recurring routine repeat zamanlanmış görev",
        Command::AgentStatus => "/status /cost /usage chat agent status version account model plan left durum",
        Command::AgentContext => "/context chat tokens room full compact bağlam",
        Command::McpServers => "/mcp chat tools servers sign in connect",
        Command::MemoryFiles => "/memory chat claude.md agents.md instructions memory files remember hafıza",
        Command::AgentPermissions => "/permissions chat rules allow deny always allowed commands tools permissions izinler",
        Command::SubAgents => "/agents chat subagents sub agents",
        Command::AgentTodos => "/todos chat tasks plan list yapılacaklar",
        Command::AgentReview => "/review codex chat diff branch commit inceleme",
        Command::ChooseModel => "/model chat agent switch opus sonnet haiku fable gpt model değiştir seç",
        Command::LessEffort | Command::MoreEffort => "/effort chat agent reasoning thinking level low medium high max düşünme çaba azalt artır",
        Command::ChooseAccess | Command::NextAccess => "chat agent permission mode permissions ask before accept edits auto plan first full access shift tab izin mod",
        Command::Shortcuts => "keys keyboard keybindings keybind hotkeys bind remap ghostty kısayol tuş",
        Command::Agents => "agents profiles accounts usage plans limits versions sign in login models",
        Command::Welcome => "welcome start set up onboarding first run install agent sign in getting started hoş geldin kurulum başlangıç",
        Command::BrowserProfiles => "browser chromium cookies sign in accounts separate agents permission profil çerez oturum ajan izin",
        Command::SwitchBrowserProfile => "browser chrome chromium change profile account person user page profil değiştir geç hesap tarayıcı",
        Command::SwitchPageLook => "browser page site dark mode light mode appearance theme prefers-color-scheme color scheme test koyu açık karanlık aydınlık mod tema görünüm tarayıcı",
        Command::ImportCookies => "browser cookies chrome safari firefox arc brave edge sign in session bring import çerez aktar oturum",
        Command::PrivateBrowser => "incognito private browser page window gizli",
        Command::OpenInNewWindow | Command::OpenInMainWindow | Command::CloseWindow | Command::MainWindow => "detach pop out second screen monitor ayrı pencere ikinci ekran taşı",
        Command::NewHomeTerminal => "temp temporary quick shell terminal home folder ~ scratch throwaway no project agent chat geçici hızlı ev klasörü projesiz",
        Command::NewWorkWithoutProject => "no project loose temp temporary scratch home folder another folder agent chat question projesiz geçici",
        Command::Sleep | Command::SleepQuiet => "asleep idle memory free ram pause suspend agent uyku uyut uykuya al bellek boşalt",
        Command::CopyTerminalNumber => "copy pane tab id @ ask agent clipboard numara kopyala",
        Command::NextPart | Command::PreviousPart => "f6 focus keyboard move between regions areas list sidebar chat panel klavye odak bölüm",
        Command::PointAtElements => "design mode element inspect select pick send agent chat öğe seç",
        Command::AddWindow => "picture screenshot snapshot screen capture other app safari figma attach message ekran görüntüsü pencere resim ekle",
        _ => "",
    }
}

#[cfg(target_os = "linux")]
pub(super) fn shortcut(key: &str, held: usize) -> String {
    desktop::window::shortcut_label(key, held)
}

#[cfg(target_os = "macos")]
pub(super) fn shortcut(key: &str, held: usize) -> String {
    use desktop::window::modifiers::{COMMAND, CONTROL, OPTION, SHIFT};
    if key.is_empty() {
        return String::new();
    }
    let mut text: String = [(CONTROL, "⌃"), (OPTION, "⌥"), (SHIFT, "⇧"), (COMMAND, "⌘")].into_iter().filter(|(mask, _)| held & mask != 0).map(|(_, name)| name).collect();
    text.push_str(match key {
        "\t" | "\u{19}" => "⇥",
        "\r" => "↩",
        "\u{f702}" => "←",
        "\u{f703}" => "→",
        "\u{f700}" => "↑",
        "\u{f701}" => "↓",
        "\u{f729}" => "↖",
        "\u{f72b}" => "↘",
        "\u{f72c}" => "⇞",
        "\u{f72d}" => "⇟",
        key => key,
    });
    text.to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With several repositories a pull request goes by the name of its own,
    /// leads to that one's page, and finds its workspace too.
    #[test]
    fn the_pull_requests_of_a_workspace_are_found_by_their_repositories() {
        let mut bar = Bar::new(Default::default());
        bar.projects.workspaces = crate::app::projects::told::rows("beside");
        let [web, server] = ["00000000000000000000000000000003", "00000000000000000000000000000004"];
        let pull = |id: &str, number: u64, title: &str| format!(r#"{{"workspace":"{id}","number":{number},"title":"{title}","url":"https://github.com/acme/x/pull/{number}","state":"open","checks":"passing"}}"#);
        bar.pulls = crate::app::pull_marks::parse(&format!(r#"{{"version":1,"pulls":[{},{}]}}"#, pull(web, 12, "Sign in once"), pull(server, 8, "Keep the login"))).unwrap();
        let found: Vec<_> = pulls_of(&bar).into_iter().map(|entry| (entry.name, entry.aside, entry.goal)).collect();
        let goal = |id: &str, number: u64| Goal::Pull(id.into(), number, format!("https://github.com/acme/x/pull/{number}"));
        assert!(found == [("Sign in once".into(), "web #12 · web".into(), goal(web, 12)), ("Keep the login".into(), "server #8 · web".into(), goal(server, 8))], "{:?}", found.iter().map(|(name, aside, _)| (name, aside)).collect::<Vec<_>>());
    }

    fn place(name: &str, project: &str, more: &str) -> Entry {
        Entry {
            goal: Goal::Tab("local".into(), 1),
            face: Face::None,
            name: name.into(),
            aside: project.into(),
            end: String::new(),
            state: Default::default(),
            inferred: false,
            words: [fold(name), fold(project), fold(more)],
            tab: false,
            group: "",
        }
    }

    fn finder(typed: &str) -> Finder {
        let mut this = Finder {
            list: Picker::default(),
            places: vec![
                place("orbit", "main", "waiting for you"),
                place("Skip idle frames", "orbit", "working claude"),
                place("Settings page", "atlas", ""),
            ],
            commands: commands(false, &[]),
            names: None,
            servers: Vec::new(),
            conversations: Gathered::default(),
            talks: vec![],
            talks_here: 0,
            talks_late: vec![],
            belongs: Belongs::default(),
            rows: vec![],
            scope: Scope::Everything,
            said: vec![],
            hits: vec![],
            settings: settings(),
            here_only: false,
            files_asked: false,
            away: false,
            offline: Vec::new(),
            telling: false,
            edition: 0,
            waited: None,
            slow: false,
            hover: None,
            looks: Looks::default(),
            pointed: false,
        };
        this.list.text = super::super::text_field::TextField::new(typed.into(), false);
        this.find();
        this
    }

    /// All were used at one time, so that each stays where it was told.
    fn talk(title: &str, agent: &str, folder: &str, terminal: Option<u32>, running: bool) -> Conversation {
        static NOW: std::sync::LazyLock<u64> = std::sync::LazyLock::new(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64);
        Conversation { agent: agent.into(), id: title.into(), title: title.into(), folder: folder.into(), used: *NOW - 3 * 3_600_000, chat: true, running, terminal, profile: String::new(), listed: true, journal: false, branch: String::new(), went: None }
    }

    impl Finder {
        /// Once these computers told their conversations, the one in front
        /// first.
        fn with_conversations(mut self, told: Vec<Conversations>) -> Finder {
            self.conversations = Gathered::of(told);
            self.take_talks();
            self.find();
            self
        }
    }

    /// Where those of this computer belong, with Orbit in front.
    fn belongs(projects: &[(&str, &str)], profiles: &[(&str, &str)]) -> Belongs {
        let pairs = |of: &[(&str, &str)]| of.iter().map(|(one, other)| ((*one).to_owned(), (*other).to_owned())).collect();
        Belongs { here: vec!["/w/orbit".into()], known: vec![Known { computer: "local".into(), projects: pairs(projects), profiles: pairs(profiles) }] }
    }

    /// The conversations of a computer, newest first, with the project
    /// Orbit in front: in Search's own scope or among the rest.
    fn talking(typed: &str, scope: Scope) -> Finder {
        let mut finder = finder("");
        finder.scope = scope;
        if scope == Scope::Conversations {
            finder.places.clear();
            finder.commands.clear();
        } else {
            finder.places.push(place("Picker notes", "orbit", ""));
        }
        let mut told = Conversations::default();
        told.rows = vec![
            talk("Flaky bridge test", "claude", "/w/orbit/crates", Some(4), false),
            talk("Picker drawing", "claude", "/w/atlas", None, false),
            talk("Rename the socket", "codex", "/w/orbit", None, true),
            talk("Smaller previews", "antigravity", "/w/orbits", None, false),
        ];
        told.rows.extend((1..=8).map(|n| talk(&format!("Picker step {n}"), "claude", "/w/atlas", None, false)));
        finder.belong(belongs(&[("/w/atlas", "Atlas")], &[]));
        finder = finder.with_conversations(vec![told]);
        finder.list.text = super::super::text_field::TextField::new(typed.into(), false);
        finder.find();
        finder
    }

    fn shown(finder: &Finder) -> Vec<String> {
        (0..finder.rows.len()).map(|at| {
            let item = finder.item(at, None);
            [item.name.as_ref(), item.aside.as_ref(), item.end.as_ref()].join(" | ")
        }).collect()
    }

    #[test]
    fn conversations_of_the_project_in_front_come_first_and_the_rest_under_a_head() {
        let found = shown(&talking("", Scope::Conversations));
        assert_eq!(found[..5], [
            "Flaky bridge test | Claude Code | Open",
            "Rename the socket | Codex | Running",
            "Other projects |  | ",
            "Picker drawing | Claude Code · Atlas | 3h",
            "Smaller previews | Antigravity · orbits | 3h",
        ]);
        assert_eq!(found.len(), 13);
        // One group alone has no head.
        assert_eq!(shown(&talking("socket", Scope::Conversations)), ["Rename the socket | Codex | Running"]);
        assert_eq!(shown(&talking("atlas drawing", Scope::Conversations)), ["Picker drawing | Claude Code · Atlas | 3h"]);
        assert!(shown(&talking("nothing like it", Scope::Conversations)).is_empty());
    }

    #[test]
    fn a_conversation_another_account_keeps_is_named_by_its_profile_and_found_by_it() {
        let listed = |typed: &str, profiles: &[(&str, &str)]| {
            let mut finder = finder("");
            finder.scope = Scope::Conversations;
            finder.places.clear();
            finder.commands.clear();
            let mut told = Conversations::default();
            told.rows = vec![talk("Mine", "claude", "/w/orbit", None, false), talk("Theirs", "claude", "/w/orbit", None, false), talk("Elsewhere", "claude", "/w/atlas", None, false)];
            told.rows[1].profile = "claude@work".into();
            told.rows[2].profile = "claude@work".into();
            finder.belong(belongs(&[], profiles));
            finder = finder.with_conversations(vec![told]);
            finder.list.text = super::super::text_field::TextField::new(typed.into(), false);
            finder.find();
            shown(&finder)
        };
        let work = &[("claude@work", "Claude Code · Work")];
        assert_eq!(listed("", work), ["Mine | Claude Code | 3h", "Theirs | Claude Code · Work | 3h", "Other projects |  | ", "Elsewhere | Claude Code · Work · atlas | 3h"]);
        assert_eq!(listed("work", work), ["Theirs | Claude Code · Work | 3h", "Other projects |  | ", "Elsewhere | Claude Code · Work · atlas | 3h"]);
        // A profile its computer does not list: by its agent's name.
        assert_eq!(listed("", &[])[1], "Theirs | Claude Code | 3h");
    }

    #[test]
    fn a_list_of_projects_that_comes_late_puts_the_conversations_where_they_belong() {
        let mut finder = talking("", Scope::Conversations);
        // Nothing was known of the projects when they were read.
        assert!(finder.belong(Belongs::default()));
        let found = shown(&finder);
        assert_eq!(found[..2], ["Flaky bridge test | Claude Code · crates | Open", "Picker drawing | Claude Code · atlas | 3h"]);
        // The user went to the second one.
        finder.list.follow(1);
        let orbit = || belongs(&[("/w/atlas", "Atlas")], &[]);
        assert!(finder.belong(orbit()));
        assert_eq!(shown(&finder)[..4], shown(&talking("", Scope::Conversations))[..4]);
        assert_eq!(finder.item(finder.list.went_to().unwrap(), None).name, "Picker drawing");
        // The same again changes nothing.
        assert!(!finder.belong(orbit()));
        // Asked for as soon as something is typed, where the computer in
        // front has any; and from then on of one that comes to answer.
        let mut finder = super::tests::finder("");
        assert!(!finder.wants_conversations(true));
        finder.list.text = super::super::text_field::TextField::new("socket".into(), false);
        assert!(finder.wants_conversations(true) && !finder.wants_conversations(false));
        finder.show(Scope::Servers);
        assert!(!finder.wants_conversations(true));
        finder.show(Scope::Conversations);
        assert!(finder.wants_conversations(false));
        finder = finder.with_conversations(vec![Conversations::default()]);
        finder.show(Scope::Commands);
        assert!(finder.wants_conversations(false));
    }

    /// What studio told: beside what this computer did in [`talking`].
    fn of_studio() -> Conversations {
        let studio = Connection::new(Some(crate::bridge::Destination::other("studio")), false);
        let mut told = Conversations::told(studio, vec![talk("Tidal charts", "codex", "/srv/notes", None, false), talk("Older charts", "claude", "/w/orbit", Some(7), false)]);
        // One between those of this computer, and one before all of them.
        told.rows[0].used -= 60_000;
        told.rows[0].branch = "fix/tides".into();
        told.rows[1].used -= 7_200_000;
        told.rows[1].branch = "main".into();
        told
    }

    #[test]
    fn the_conversations_of_every_computer_are_one_list_by_when_they_were_used_last() {
        let mut finder = talking("", Scope::Conversations);
        let here = std::mem::take(finder.conversations.front_mut());
        finder = finder.with_conversations(vec![here, of_studio()]);
        let found = shown(&finder);
        // The project in front is on the computer in front: its folder
        // elsewhere is another's. A branch says what the project's own does
        // not, and the computer is said where it is not the one in front.
        assert_eq!(found[2..5], ["Other projects |  | ", "Picker drawing | Claude Code · Atlas | 3h", "Smaller previews | Antigravity · orbits | 3h"]);
        assert_eq!(found[found.len() - 2..], ["Tidal charts | Codex · notes · fix/tides · studio | 3h", "Older charts | Claude Code · orbit · studio | Open"]);
        // Found by each word a row says, and by its folder.
        let mut found_by = |typed: &str| {
            type_in(&mut finder, typed);
            names(&finder)
        };
        for typed in ["tides", "studio codex", "notes charts", "srv"] {
            assert_eq!(found_by(typed), ["Tidal charts"], "{typed}");
        }
        assert_eq!(found_by("studio"), ["Tidal charts", "Older charts"]);
        assert!(found_by("main").is_empty());
        // It leads to its own computer.
        type_in(&mut finder, "tidal");
        let Some((goal, _)) = finder.leads(finder.rows[0]) else { panic!() };
        assert!(matches!(goal.as_ref(), Goal::Resume(route, one, None) if route.name() == "studio" && one.title == "Tidal charts"));
        // A profile is named as its own computer calls it.
        let mut with = belongs(&[("/w/atlas", "Atlas")], &[]);
        with.known.push(Known { computer: "studio".into(), projects: vec![("/srv/notes".into(), "Field Notes".into())], profiles: vec![("codex@work".into(), "Codex · Work".into())] });
        finder.belong(with);
        type_in(&mut finder, "field notes");
        assert_eq!(shown(&finder), ["Tidal charts | Codex · Field Notes · fix/tides · studio | 3h"]);
    }

    #[test]
    fn a_computer_that_tells_its_conversations_late_has_them_after_the_others_until_something_is_typed() {
        let (sent, answer) = mpsc::channel();
        let mut finder = talking("", Scope::Conversations);
        let here = std::mem::take(finder.conversations.front_mut());
        let told = of_studio();
        let mut waiting = Conversations::waiting(answer);
        (waiting.route, waiting.asked) = (told.route.clone(), Instant::now().checked_sub(PATIENCE));
        let before = shown(&finder);
        finder = finder.with_conversations(vec![here, waiting]);
        // It takes long: what the others told shows, and where it does not
        // answer that is said beside the tabs.
        assert_eq!(shown(&finder), before);
        assert!(finder.waits());
        finder.list.follow(4);
        sent.send(Ok((told.rows.clone(), None))).unwrap();
        let near = finder.near();
        assert!(finder.conversations.poll());
        finder.take_talks();
        finder.find_again(near);
        let found = shown(&finder);
        assert_eq!(found[..before.len()], before, "No row moved.");
        assert_eq!(found[before.len()..], ["studio |  | ", "Tidal charts | Codex · notes · fix/tides · studio | 3h", "Older charts | Claude Code · orbit · studio | Open"]);
        assert_eq!(finder.list.went_to(), Some(4));
        // Once something is typed they are among the others.
        finder.show(Scope::Everything);
        finder.show(Scope::Conversations);
        assert!(!shown(&finder).iter().any(|row| row.starts_with("studio |")));
        assert_eq!(shown(&finder).len(), before.len() + 2);
        // One that cannot tell its own is said beside what the others told.
        let mut unread = Conversations::told(told.route.clone(), vec![]);
        unread.error = Some("studio does not answer.".into());
        let here = std::mem::take(finder.conversations.front_mut());
        finder = finder.with_conversations(vec![here, unread]);
        assert_eq!(finder.told(), Some(["studio does not answer.", "Nothing of studio is listed", "Not all listed"].map(str::to_owned)));
        // So is one that is not connected.
        let here = std::mem::take(finder.conversations.front_mut());
        finder = finder.with_conversations(vec![here]);
        assert_eq!(finder.told(), None);
        finder.set_others(vec!["studio".into()], false);
        assert_eq!(finder.told(), Some(["studio is not connected: not listed", "studio is not connected", "Not all listed"].map(str::to_owned)));
    }

    #[test]
    fn among_the_rest_conversations_are_a_kind_of_their_own_a_few_at_a_time() {
        let found = names(&talking("picker", Scope::Everything));
        let at = found.iter().position(|name| name == "Conversations").unwrap_or_else(|| panic!("{found:?}"));
        let talks: Vec<&String> = found[at + 1..].iter().take_while(|name| !["Workspaces", "Commands"].contains(&name.as_str())).collect();
        assert_eq!(talks.len(), FEW, "{found:?}");
        assert_eq!(talks[0], "Picker drawing");
        // Alone, all of them.
        assert_eq!(names(&talking("picker step", Scope::Everything)).len(), 9);
    }

    fn names(finder: &Finder) -> Vec<String> {
        (0..finder.rows.len()).map(|at| finder.item(at, None).name.into_owned()).collect()
    }

    /// Add Repository… says which project it is for, and is found by its name;
    /// where there is none to add to, it is not there.
    #[test]
    fn a_repository_is_added_to_the_project_the_row_names() {
        let found = |typed: &str, project: Option<&str>| {
            let mut finder = finder(typed);
            finder.commands = Listed { places: vec![], commands: commands(false, &[]) }.with_repositories_of(project.map(str::to_owned)).commands;
            finder.find();
            names(&finder).into_iter().filter(|name| name.contains("Repository")).collect::<Vec<_>>()
        };
        for typed in ["repository", "add web", "server repository"] {
            let project = if typed.starts_with("server") { "server" } else { "web" };
            assert_eq!(found(typed, Some(project)), [format!("Add Repository to {project}…")], "{typed}");
        }
        assert!(found("repository", None).is_empty());
    }

    #[test]
    fn nothing_typed_lists_the_workspaces_alone() {
        assert_eq!(names(&finder("")), ["orbit", "Skip idle frames", "Settings page"]);
    }

    #[test]
    fn what_answers_best_comes_first_whatever_it_is() {
        let found = names(&finder("settings"));
        assert_eq!(found[..2], ["Workspaces", "Settings page"]);
        assert_eq!(found[2..4], ["Commands", "Settings…"]);
        let found = names(&finder("split right"));
        assert_eq!(found[..2], ["Commands", "Split Right"]);
        // A name in another language, and a state.
        assert!(names(&finder("çalışma alanı")).contains(&"New Work…".to_owned()));
        assert!(names(&finder("waiting")).contains(&"orbit".to_owned()));
    }

    #[test]
    fn a_tab_is_found_by_its_whole_number() {
        let mut finder = finder("");
        for (name, number) in [("zsh", "#1"), ("zsh", "#12")] {
            finder.places.push(Entry { tab: true, ..place(name, number, "") });
        }
        let found = |finder: &mut Finder, typed: &str| {
            finder.list.text = super::super::text_field::TextField::new(typed.into(), false);
            finder.find();
            finder.rows.iter().filter_map(|row| if let Row::Place(at) = row { Some(finder.places[*at].words[1].clone()) } else { None }).collect::<Vec<_>>()
        };
        assert_eq!(found(&mut finder, "#1"), ["#1"]);
        assert_eq!(found(&mut finder, "zsh #12"), ["#12"]);
        assert_eq!(found(&mut finder, "zsh"), ["#1", "#12"]);
    }

    #[test]
    fn a_tab_whose_agent_sleeps_is_found_by_that_too_and_no_other_is() {
        use super::super::sidebar::State;
        let mut finder = finder("");
        // The second has the tick of an answer not read.
        for (name, state, sleeps) in [("Fix the login", State::Asleep, true), ("Read the logs", State::Done, true), ("Port the docs", State::Quiet, false)] {
            finder.places.push(Entry { tab: true, state, ..place(name, "#7", if sleeps { State::Asleep.words() } else { "" }) });
        }
        let found = |finder: &mut Finder, typed: &str| {
            finder.list.text = super::super::text_field::TextField::new(typed.into(), false);
            finder.find();
            names(finder).into_iter().filter(|name| ["Fix the login", "Read the logs", "Port the docs"].contains(&name.as_str())).collect::<Vec<_>>()
        };
        for typed in ["asleep", "sleeping", "uykuda", "Uyku", "uyuyor"] {
            assert_eq!(found(&mut finder, typed), ["Fix the login", "Read the logs"], "{typed}");
        }
        assert_eq!(found(&mut finder, "login asleep"), ["Fix the login"]);
        // Not by a part of a word, nor by what its state says while awake.
        assert!(found(&mut finder, "leep").is_empty() && found(&mut finder, "idle").is_empty());
    }

    #[test]
    fn every_word_has_to_be_found() {
        assert_eq!(names(&finder("idle orbit")), ["Workspaces", "Skip idle frames"]);
        assert!(names(&finder("idle atlas")).is_empty());
    }

    #[test]
    fn a_word_a_command_is_found_by_and_does_not_show_counts_from_where_a_word_of_it_begins() {
        let has = |typed: &str, name: &str| names(&finder(typed)).contains(&name.to_owned());
        assert!(has("pref", "Settings…") && has("font", "Settings…"));
        // "renc" begins no word ("ren" begins "A limit renewed" since 0.31).
        assert!(!has("renc", "Settings…"), "{:?}", names(&finder("renc")));
        assert!(!has("eferences", "Settings…"));
        // Each of its words, as they are written: "notes" of "release
        // notes", and "what's" with the quote a keyboard types.
        assert!(has("notes", "What’s New…") && !has("otes", "What’s New…"));
        assert!(has("what's", "What’s New…"));
        // What the row shows is found as before: "ttings" stands in its name.
        assert!(has("ttings", "Settings…"));
    }

    #[test]
    fn a_setting_is_found_by_its_title_and_by_its_name_in_the_file() {
        let settings = |typed: &str| {
            let finder = finder(typed);
            finder.rows.iter().filter_map(|row| if let Row::Setting(at) = row { Some(finder.settings[*at].name.clone()) } else { None }).collect::<Vec<_>>()
        };
        assert_eq!(settings("font size"), ["Terminal text size"]);
        assert_eq!(settings("font")[..2], ["Font", "Code font"]);
        // The chats' has the shorter name, which both hold.
        assert_eq!(settings("text size"), ["Text size", "Terminal text size"]);
        assert!(settings("agents open as").contains(&"Agents open as".to_owned()));
        // Its command has its keys: the setting is not shown twice.
        assert!(!settings("keyboard shortcuts").contains(&"Keyboard shortcuts".to_owned()) && names(&finder("keyboard shortcuts")).contains(&"Keyboard Shortcuts…".to_owned()));
    }

    #[test]
    fn a_sign_typed_first_keeps_search_to_its_kind_and_a_question_mark_lists_them() {
        assert_eq!(names(&finder(">split right"))[..2], ["Commands", "Split Right"]);
        assert!(!names(&finder(">orbit")).contains(&"orbit".to_owned()));
        assert_eq!(names(&finder("?")), ["Commands and settings", "Conversations", "Tabs", "Development servers"]);
        let found = names(&talking("@picker", Scope::Everything));
        assert_eq!(found[0], "Conversations");
        assert!(!found.contains(&"Picker notes".to_owned()), "{found:?}");
        for sign in [">split", "@split", "?", "#3", ":3000", " :3000"] {
            assert_eq!(parse_file(sign), "", "{sign}");
        }
        assert_eq!(parse_file("main.rs:12"), "main.rs:12");
    }

    #[test]
    fn a_message_found_says_whose_it_is_and_of_which_conversation_and_the_chips_keep_to_the_project() {
        let mut finder = talking("socket", Scope::Conversations);
        let mut said = Saying::new(Connection::default());
        let line = |you: bool, line: &str| crate::app::said::Hit { you, at: 0, line: line.into(), spots: vec![] };
        said.found = Some(crate::app::said::Found {
            talks: vec![(talk("Picker drawing", "claude", "/w/atlas", None, false), vec![line(false, "the socket list"), line(true, "Draw the socket")])],
            read: 4,
            of: 4,
            looked: None,
        });
        finder.said = vec![said];
        finder.take_hits();
        finder.find();
        assert_eq!(shown(&finder), [
            "Rename the socket | Codex | Running",
            "Said in conversations |  | ",
            "the socket list | Claude Code · Picker drawing | 3h",
            "Draw the socket | You · Picker drawing | 3h",
        ]);
        // Found by what was said alone, they stand under their head too.
        type_in(&mut finder, "zz");
        assert_eq!(names(&finder), ["Said in conversations", "the socket list", "Draw the socket"]);
        type_in(&mut finder, "socket");
        // This Project: the conversations of the project in front alone.
        finder.here_only = true;
        finder.find();
        assert_eq!(shown(&finder)[0], "Rename the socket | Codex | Running");
        finder.list.text = super::super::text_field::TextField::new(String::new(), false);
        finder.find();
        assert_eq!(names(&finder), ["Flaky bridge test", "Rename the socket"]);
    }

    /// A workspace by its id and the tab it opens on, with its branch.
    fn workspace(id: &str, terminal: u32, name: &str, branch: &str) -> Entry {
        Entry { goal: Goal::Row(Action::Open { computer: "local".into(), workspace: id.into(), terminal: Some(terminal) }), ..place(name, branch, "") }
    }

    /// For lists in which every workspace keeps its id.
    fn as_it_was(_: &str, _: &str) -> Option<String> {
        None
    }

    fn type_in(finder: &mut Finder, words: &str) {
        finder.list.text = super::super::text_field::TextField::new(words.into(), false);
        finder.find();
    }

    fn go_to(finder: &mut Finder, name: &str) {
        let at = names(finder).iter().position(|row| row == name).unwrap_or_else(|| panic!("no {name:?} in {:?}", names(finder)));
        finder.list.follow(at);
    }

    /// The row Return takes, once the user went to one.
    fn gone_to(finder: &Finder) -> String {
        let layout = finder.lay_out((2560, 1600), 2.);
        assert!(finder.list.went_to().is_some());
        finder.item(finder.list.chosen(&layout).unwrap(), None).name.into_owned()
    }

    #[test]
    fn an_open_search_lists_workspaces_as_they_come_and_go_with_the_one_gone_to_kept() {
        let now = |places: Vec<Entry>| Listed { places, commands: commands(false, &[]) };
        let found = |finder: &Finder| finder.rows.iter().filter_map(|row| if let Row::Place(at) = row { Some(finder.places[*at].name.clone()) } else { None }).collect::<Vec<_>>();
        // Opened before the computer told its projects: the folders of its
        // Terminals stand for them, on no branch.
        let mut finder = Finder::open(Scope::Everything, now(vec![workspace("local-1", 1, "Orbit", ""), workspace("local-2", 2, "Atlas", "")]));
        go_to(&mut finder, "Atlas");
        // Told, a workspace has an id of its own and may open on another
        // tab, and one no tab was open in comes first: the one gone to is
        // the one its folder turned out to be in.
        let told = || now(vec![workspace("c", 3, "Comet", "main"), workspace("a", 1, "Orbit", "main"), workspace("b", 7, "Atlas", "main")]);
        assert!(finder.list_again(told(), |computer, id| (computer == "local").then(|| if id == "local-2" { "b" } else { "a" }.to_owned())));
        assert_eq!(found(&finder), ["Comet", "Orbit", "Atlas"]);
        assert_eq!(gone_to(&finder), "Atlas");
        // The same again is no news.
        assert!(!finder.list_again(told(), as_it_was));
        // With something typed that only the projects have found. Another
        // name and another tab that speaks for it, and it is the same one.
        type_in(&mut finder, "main");
        finder.list.reset();
        go_to(&mut finder, "Orbit");
        assert!(finder.list_again(now(vec![workspace("d", 4, "Dawn", "main"), workspace("c", 3, "Comet", "main"), workspace("a", 9, "Orbit 2", "main"), workspace("b", 2, "Atlas", "main")]), as_it_was));
        assert_eq!(found(&finder), ["Dawn", "Comet", "Orbit 2", "Atlas"]);
        assert_eq!((gone_to(&finder).as_str(), finder.typed(), finder.scope), ("Orbit 2", "main", Scope::Everything));
        // Gone: the one after it is chosen, and after the last the one
        // before it.
        assert!(finder.list_again(now(vec![workspace("d", 4, "Dawn", "main"), workspace("c", 3, "Comet", "main"), workspace("b", 2, "Atlas", "main")]), as_it_was));
        assert_eq!(gone_to(&finder), "Atlas");
        finder.commands.clear();
        finder.find();
        assert!(finder.list_again(Listed { places: vec![workspace("d", 4, "Dawn", "main"), workspace("c", 3, "Comet", "main")], commands: vec![] }, as_it_was));
        assert_eq!(gone_to(&finder), "Comet");
        // The first one, chosen as it came, is the first one still.
        finder.list.reset();
        assert!(finder.list_again(Listed { places: vec![workspace("c", 3, "Comet", "main")], commands: vec![] }, as_it_was));
        assert!(finder.list.went_to().is_none());
    }

    #[test]
    fn the_command_gone_to_stays_as_the_agents_and_the_actions_of_the_project_come() {
        let listed = || Listed { places: vec![], commands: commands(false, &[]) }.with_agents(&[Starts { title: "Claude Code".into(), agent: crate::agents::Agent::Claude, chat: true, profile: None }]);
        let runs = || vec![Run { workspace: "a".into(), place: "Orbit".into(), id: "test".into(), name: "Test".into(), icon: Icon::Play, front: true }];
        let mut finder = Finder::open(Scope::Commands, Listed { places: vec![], commands: commands(false, &[]) });
        go_to(&mut finder, "Split Down");
        assert!(finder.list_again(listed().with_actions(runs()), as_it_was));
        assert_eq!(gone_to(&finder), "Split Down");
        // An action that goes with its project, the last there is: the row
        // before it, never the name over them.
        go_to(&mut finder, "Run Test in Orbit");
        assert!(finder.list_again(listed(), as_it_was));
        assert_eq!(gone_to(&finder), "Claude Code in a Terminal");
    }

    #[test]
    fn the_message_gone_to_stays_as_another_computer_answers_or_goes() {
        let [front, studio] = [Connection::default(), Connection::default()];
        let told = |title: &str, lines: &[&str]| {
            let hit = |line: &&str| crate::app::said::Hit { you: false, at: 0, line: (*line).to_owned(), spots: vec![] };
            Some(crate::app::said::Found { talks: vec![(talk(title, "claude", "/w/atlas", None, false), lines.iter().map(hit).collect())], read: 1, of: 1, looked: None })
        };
        let mut finder = finder("");
        finder.show(Scope::Conversations);
        assert!(finder.hear(&[front.clone(), studio.clone()]));
        finder.said[1].found = told("Theirs", &["the first socket", "the second socket"]);
        finder.take_hits();
        type_in(&mut finder, "socket");
        // Two lines of one conversation, which lead to the same place.
        go_to(&mut finder, "the second socket");
        // The computer in front answers later, and its lines come first.
        let near = finder.near();
        finder.said[0].found = told("Ours", &["one socket", "two sockets", "three sockets"]);
        finder.take_hits();
        finder.find_again(near);
        assert_eq!(names(&finder), ["Said in conversations", "one socket", "two sockets", "three sockets", "the first socket", "the second socket"]);
        assert_eq!(gone_to(&finder), "the second socket");
        // The other goes, and what it found with it; what the one in front
        // found stays, and is not asked for again.
        let left = [front];
        assert!(finder.hear(&left) && !finder.hear(&left));
        assert_eq!(names(&finder), ["Said in conversations", "one socket", "two sockets", "three sockets"]);
        assert_eq!(gone_to(&finder), "three sockets");
    }

    /// What the computer in front answers to the words typed: that it found
    /// `lines`, in the conversations of these agents.
    fn answers(finder: &mut Finder, lines: &[&str], looked: Option<looked::Looked>) {
        let hit = |line: &&str| crate::app::said::Hit { you: true, at: 0, line: (*line).to_owned(), spots: vec![(0, 3)] };
        let talks = if lines.is_empty() { vec![] } else { vec![(talk("Picker drawing", "claude", "/w/atlas", None, false), lines.iter().map(hit).collect())] };
        let mut said = Saying::new(Connection::default());
        said.found = Some(crate::app::said::Found { talks, read: 4, of: 4, looked });
        finder.said = vec![said];
        finder.take_hits();
        finder.find();
    }

    fn looked_through(chats: &[&str], needs: bool) -> looked::Looked {
        let mut whole: Vec<String> = ["Claude Code", "Codex", "Pi", "OpenCode", "Antigravity"].map(str::to_owned).to_vec();
        whole.retain(|agent| !needs || agent != "OpenCode");
        let needs = if needs { vec![("OpenCode".to_owned(), "sqlite3".to_owned())] } else { vec![] };
        looked::Looked { whole, chats: chats.iter().map(|agent| (*agent).to_owned()).collect(), needs, unread: Vec::new() }
    }

    const SEARCHED: &str = "Searched: Claude Code, Codex, Pi, OpenCode, Antigravity, and the chats you had here in the last 30 days.";
    const NEEDS: &str = "OpenCode’s conversations need sqlite3 on this computer.";
    const UPDATE: &str = "Update Moonship on this computer to search Pi and OpenCode too.";

    #[test]
    fn where_nothing_is_found_it_is_said_whose_conversations_were_looked_through() {
        let nothing = |scope: Scope, typed: &str, looked: Option<looked::Looked>| {
            let mut finder = talking(typed, scope);
            answers(&mut finder, &[], looked);
            assert!(finder.rows.is_empty(), "{:?}", names(&finder));
            finder
        };
        let finder = nothing(Scope::Conversations, "thundering herd", Some(looked_through(&["Gemini CLI"], false)));
        assert_eq!((finder.note().as_ref(), finder.below()), ("Nothing found", vec![SEARCHED.to_owned(), "What was said to Gemini CLI in a Terminal is not searched.".to_owned()]));
        assert!(finder.told().is_none());
        assert!(finder.describe((2560, 1600), 2.).contains(&format!("\nsearch-note 0 0 0 0 Nothing found\nsearch-below 0 0 0 0 {SEARCHED}\nsearch-below 0 0 0 0 What was said ")));
        // Among everything too; not where only another kind was looked for.
        assert_eq!(nothing(Scope::Everything, "thundering herd", Some(looked_through(&[], false))).below(), [SEARCHED]);
        let mut commands = nothing(Scope::Everything, ">thundering herd", None);
        commands.said.clear();
        assert!(commands.note() == "Nothing found" && commands.below().is_empty());
        // What was not, and why.
        assert_eq!(nothing(Scope::Conversations, "thundering herd", Some(looked_through(&[], true))).below()[1..], [NEEDS]);
        let mut older = nothing(Scope::Conversations, "thundering herd", None);
        assert_eq!(older.below(), [UPDATE]);
        // One of another computer that could not be asked says it there;
        // that of the one in front is said in place of it all.
        older.said.push(Saying::new(Connection::default()));
        older.said[1].error = Some("studio does not answer.".into());
        assert_eq!(older.below(), [UPDATE, "studio does not answer."]);
        older.said[0].error = older.said[1].error.take();
        assert!(older.note() == "studio does not answer." && older.below().is_empty());
        // Not where a computer ended before the last of them: it may have it.
        for scope in [Scope::Conversations, Scope::Everything] {
            let mut ended = nothing(scope, "thundering herd", Some(looked_through(&["Gemini CLI"], false)));
            ended.said[0].found.as_mut().unwrap().read = 1;
            let part = ["Searched 1 of 4 conversations on this computer.", "What was said to Gemini CLI in a Terminal is not searched."];
            assert_eq!((ended.note().as_ref(), ended.below()), ("Not all searched", part.map(str::to_owned).to_vec()));
            ended.set_others(vec!["studio".into()], false);
            assert_eq!((ended.note().as_ref(), &ended.below()[2..]), ("Not all searched", &["studio is not connected: not searched.".to_owned()][..]));
        }
        // Nothing yet of a list that lacks one agent's.
        let mut empty = finder_of_none(Some(looked_through(&[], true)));
        assert_eq!((empty.note().as_ref(), empty.below()), ("No conversations to resume here yet", vec![NEEDS.to_owned()]));
        empty.set_away(true);
        assert!(empty.below().is_empty());
        assert!(finder_of_none(Some(looked_through(&[], false))).below().is_empty() && finder_of_none(None).below().is_empty());
    }

    /// Search in its tab of conversations, where the computer has none.
    fn finder_of_none(looked: Option<looked::Looked>) -> Finder {
        let mut finder = finder("");
        finder.show(Scope::Conversations);
        let mut none = Conversations::default();
        none.looked = looked;
        finder.with_conversations(vec![none])
    }

    #[test]
    fn beside_what_is_found_it_is_said_that_not_all_was_searched() {
        let told = |finder: &Finder| finder.told().map(|[whole, _, short]| (whole, short));
        let part = |why: &str| Some((why.to_owned(), "Not all searched".to_owned()));
        for scope in [Scope::Conversations, Scope::Everything] {
            let mut finder = talking("socket", scope);
            answers(&mut finder, &["the socket list"], Some(looked_through(&["Gemini CLI"], false)));
            assert_eq!(told(&finder), None);
            answers(&mut finder, &["the socket list"], Some(looked_through(&[], true)));
            assert_eq!(told(&finder), part(NEEDS));
            // A computer of a Moonship that reads fewer agents'.
            answers(&mut finder, &["the socket list"], None);
            assert_eq!(told(&finder), part(UPDATE));
            // One that ended before the last of its conversations.
            finder.said[0].found.as_mut().unwrap().read = 1;
            assert_eq!(told(&finder), part(&format!("Searched 1 of 4 conversations on this computer. {UPDATE}")));
            // A computer that is not connected is said first.
            if scope == Scope::Everything {
                finder.set_others(vec!["studio".into()], false);
                assert_eq!(told(&finder), part("studio is not connected: not searched"));
            }
        }
        // The list before anything is typed lacks them too.
        let mut listed = talking("", Scope::Conversations);
        assert_eq!(told(&listed), None);
        listed.conversations.front_mut().looked = Some(looked_through(&[], true));
        assert_eq!(told(&listed), part(NEEDS));
        listed.show(Scope::Everything);
        assert_eq!(told(&listed), None);
    }

    #[test]
    fn a_message_found_has_two_lines_and_what_is_said_of_none_fits_every_window() {
        for scale in [1., 1.5, 2.] {
            let px = |n: f64| (n * scale).round() as i32;
            for (w, h) in [(320., 220.), (560., 380.), (1280., 800.)] {
                let size = ((w * scale) as usize, (h * scale) as usize);
                let mut finder = talking("socket", Scope::Conversations);
                answers(&mut finder, &["the socket list", "Draw the socket"], None);
                let layout = finder.lay_out(size, scale);
                let high: Vec<i32> = (0..finder.rows.len()).filter_map(|at| layout.rect(at)).map(|r| r.height).collect();
                assert_eq!(high, [px(36.), px(26.), px(46.), px(46.)][..high.len()], "{w}x{h}");
                assert!(h < 380. || high.len() == 4, "{high:?} at {w}x{h}");
                // That not all was searched has room beside the chips, as a
                // sign where the system's letters are wider.
                assert!(w < 1280. || finder.tabs_laid(&layout, scale).told.is_some_and(|(_, words, whole)| ["Not all searched", ""].contains(&words.as_str()) && whole == UPDATE));
                let mut none = talking("thundering herd", Scope::Conversations);
                answers(&mut none, &[], Some(looked_through(&["Gemini CLI", "Kimi Code", "Droid"], true)));
                let card = none.lay_out(size, scale).card;
                assert!(card.y >= 0 && card.y + card.height <= size.1 as i32 - px(8.), "{card} at {w}x{h}");
                // As high as its lines, and no higher.
                let before = Finder { said: vec![], ..none }.lay_out(size, scale).card;
                assert!(card.y == before.y && (h < 800. || card.height > before.height - px(72.)), "{card} and {before} at {w}x{h}");
            }
        }
    }

    #[test]
    fn a_command_shows_the_keys_the_menu_has() {
        let found = finder("split down");
        let item = found.item(1, None);
        assert_eq!(item.name, "Split Down");
        assert_eq!(item.end, if cfg!(target_os = "linux") { "Ctrl+Alt+Shift+D" } else { "⇧⌘D" });
        // Named as the menu has them, "…" and all.
        for (words, name) in [("rename tab", "Rename Tab…"), ("pane id", "Copy Terminal Number"), ("skill", "Set Up Your Agents…"), ("accounts", "Agents…"), ("preferences", "Settings…"), ("add project", "Open Folder…")] {
            assert!(names(&finder(words)).contains(&name.to_owned()), "{words}: {:?}", names(&finder(words)));
        }
        assert!(!names(&finder("quit")).iter().any(|name| name.starts_with("Quit")));
    }

    #[test]
    fn the_commands_tab_lists_the_first_ones_and_then_each_menu_under_its_name() {
        let mut finder = finder("");
        assert!(finder.show(Scope::Commands));
        let found = names(&finder);
        // The first ones with nothing over them, then each menu's name over
        // its commands: each menu once, in the menu bar's order.
        let first: Vec<&str> = FIRST.iter().filter_map(|&command| finder.commands.iter().find(|entry| matches!(entry.goal, Goal::Command(of) if of == command))).map(|entry| entry.name.as_str()).collect();
        assert_eq!(found[..first.len()], first[..]);
        assert_eq!((found[0].as_str(), found[first.len()].as_str()), ("New Work…", "Moonship"));
        let heads: Vec<&str> = finder.rows.iter().filter_map(|row| if let Row::Head(name) = row { Some(*name) } else { None }).collect();
        let menus: Vec<&str> = menus::APP.iter().map(|menu| menu.title).filter(|title| heads.contains(title)).collect();
        assert_eq!(heads, menus);
        // A command is its name and its keys: no sign before it, and no
        // menu's name beside it, as its heading says that.
        for at in (0..finder.rows.len()).filter(|&at| !matches!(finder.rows[at], Row::Head(_))) {
            let item = finder.item(at, None);
            assert!(matches!(item.face, Face::None) && item.aside.is_empty(), "{}", item.name);
        }
        // Each command once: "New Tab…" asks what the tab is to be, and
        // "New Tab" opens one.
        assert_eq!(found.iter().filter(|name| *name == "New Tab").count(), 1);
        assert_eq!(found.iter().filter(|name| *name == "New Tab…").count(), 1);
        assert_eq!(found.iter().filter(|name| *name == "Settings…").count(), 1);
        // The agents and the actions are commands too, under their own.
        let mut listed = Listed { places: vec![], commands: finder.commands };
        listed = listed.with_agents(&[Starts { title: "Claude Code".into(), agent: crate::agents::Agent::Claude, chat: true, profile: None }]);
        finder.commands = listed.commands;
        finder.find();
        let found = names(&finder);
        let agents = found.iter().position(|name| name == "Agents").unwrap_or_else(|| panic!("{found:?}"));
        assert_eq!(found[agents + 1..agents + 3], ["Claude Code as a chat", "Claude Code in a Terminal"]);
    }

    #[test]
    fn another_tab_keeps_what_is_typed_and_lists_only_its_own_kind() {
        let mut finder = finder("split");
        let all = names(&finder);
        assert!(all.contains(&"Commands".to_owned()) && all.contains(&"Split Right".to_owned()), "{all:?}");
        // Commands: the same words, the commands alone and no heading, so
        // each says its menu.
        assert!(finder.show(Scope::Commands));
        assert_eq!(finder.typed(), "split");
        assert_eq!(names(&finder)[..2], ["Split Right", "Split Down"]);
        let item = finder.item(0, None);
        assert!(matches!(item.face, Face::None) && item.aside == finder.commands.iter().find(|entry| entry.name == "Split Right").unwrap().group, "{}", item.aside);
        assert!(!item.aside.is_empty());
        assert!(!finder.rows.iter().any(|row| matches!(row, Row::Head(_) | Row::Place(_))));
        // The sign of commands changes nothing in their own tab; another
        // sign is only typed there.
        finder.list.text = super::super::text_field::TextField::new(">split".into(), false);
        finder.find();
        assert_eq!(names(&finder)[..2], ["Split Right", "Split Down"]);
        finder.list.text = super::super::text_field::TextField::new("@split".into(), false);
        finder.find();
        assert!(finder.rows.is_empty());
        // Servers, before they are read: none, and it says it looks.
        finder.list.text = super::super::text_field::TextField::new("split".into(), false);
        assert!(finder.show(Scope::Servers));
        assert!(finder.rows.is_empty() && finder.wants_servers());
        assert_eq!(finder.note(), "Looking…");
        // All again, as it was.
        assert!(finder.show(Scope::Everything) && !finder.show(Scope::Everything));
        assert_eq!(names(&finder), all);
        // All asks for the files of the workspace in front once.
        assert!(finder.wants_files());
        finder.files_asked = true;
        assert!(!finder.wants_files());
    }

    #[test]
    fn the_tabs_follow_each_other_round_their_ends() {
        let mut at = Scope::Everything;
        for wanted in [Scope::Commands, Scope::Conversations, Scope::Servers, Scope::Everything] {
            assert_eq!(wanted.beside(-1), at);
            at = at.beside(1);
            assert_eq!(at, wanted);
        }
    }

    #[test]
    fn a_list_with_no_rows_says_whether_it_looks_still_or_why_there_are_none() {
        // Commands are known: there is nothing to wait for.
        let mut finder = finder("zz");
        finder.show(Scope::Commands);
        assert_eq!(finder.note(), "Nothing found");
        finder.show(Scope::Everything);
        assert_eq!(finder.note(), "Nothing found");
        // What another computer has cannot be found while it is not connected;
        // the commands of this one can.
        assert!(finder.set_others(vec!["studio".into()], false) && !finder.set_others(vec!["studio".into()], false));
        assert_eq!(finder.note(), "Nothing found while studio is not connected");
        assert!(finder.set_others(vec!["studio".into(), "attic".into()], false));
        assert_eq!(finder.note(), "Nothing found while 2 computers are not connected");
        finder.show(Scope::Commands);
        assert_eq!(finder.note(), "Nothing found");
        finder.show(Scope::Everything);
        for sign in [">", "?"] {
            type_in(&mut finder, &format!("{sign}zz"));
            assert_eq!(finder.note(), "Nothing found", "{sign}");
        }
        type_in(&mut finder, "zz");
        finder.set_others(Vec::new(), false);
        // One that answers has its projects still to tell: none is not said
        // of them, with words typed or without.
        assert!(finder.set_others(Vec::new(), true) && !finder.set_others(Vec::new(), true));
        assert_eq!(finder.note(), "Looking…");
        finder.places.clear();
        type_in(&mut finder, "");
        assert_eq!(finder.note(), "Looking…");
        assert!(finder.set_others(Vec::new(), false));
        assert!(finder.note().starts_with("No workspaces yet"));
        type_in(&mut finder, "zz");
        // Conversations that are read still, as others answered already.
        let (sent, answer) = mpsc::channel();
        finder.conversations = Gathered::of(vec![Conversations::waiting(answer)]);
        assert_eq!(finder.note(), "Looking…");
        finder.show(Scope::Conversations);
        assert_eq!(finder.note(), "Looking…");
        drop(sent);
        assert!(finder.conversations.poll());
        assert_eq!(finder.note(), "Could not read the conversations.");
        // The computer in front is away: nothing is asked of it, and none
        // is not said of what only it knows.
        finder.conversations = Gathered::default();
        assert_eq!(finder.note(), "Looking…");
        assert!(finder.set_away(true) && !finder.set_away(true));
        assert_eq!(finder.note(), "This computer is not connected");
        finder.show(Scope::Servers);
        assert_eq!(finder.note(), "This computer is not connected");
        finder.show(Scope::Everything);
        assert_eq!(finder.note(), "Nothing found while this computer is not connected");
        finder.list.text = super::super::text_field::TextField::new(":3000".into(), false);
        finder.find();
        assert_eq!(finder.note(), "This computer is not connected");
        // Back again: what it could not tell is asked for again.
        finder.servers = vec![Servers::new(Connection::default(), Some("This computer is not connected"), || {})];
        finder.files_asked = true;
        assert!(!finder.wants_servers() && !finder.wants_files());
        assert!(finder.set_away(false));
        assert!(finder.wants_servers() && finder.wants_files() && finder.said.is_empty());
        assert_eq!(finder.note(), "Nothing found");
    }

    #[test]
    fn what_was_not_looked_through_is_said_beside_the_tabs_in_the_words_that_fit() {
        let scale = 2.;
        let told = |finder: &Finder, width: usize| {
            let layout = finder.lay_out((width, 1600), scale);
            let tabs = finder.tabs_laid(&layout, scale);
            let taken = tabs.row.spots.parts.iter().filter(|(part, _)| matches!(part, page::Part::Tab(_) | page::Part::MoreTabs)).map(|(_, r)| r.x + r.width).max().unwrap();
            tabs.told.map(|(at, shown, all)| {
                assert!(taken < at.x && at.x + at.width <= layout.card.x + layout.card.width, "{shown} at {width}");
                (shown, all)
            })
        };
        let unread = |of: &str| Some((of.to_owned(), Issue::Access));
        let names = |failed| Names { connection: Connection::default(), terminal: 1, ids: vec![String::new()], among: None, reading: None, failed, search: None, recents: vec![], found: vec![] };
        // Files that could not be read, once something is looked for.
        let mut finder = finder("");
        finder.names = Some(names(unread("")));
        assert_eq!(told(&finder, 2560), None);
        for (typed, said) in [("split", true), (">split", false), (":3000", false)] {
            finder.list.text = super::super::text_field::TextField::new(typed.into(), false);
            finder.find();
            assert_eq!(told(&finder, 2560).is_some(), said, "{typed}");
        }
        finder.list.text = super::super::text_field::TextField::new("split".into(), false);
        finder.find();
        let (shown, all) = told(&finder, 2560).unwrap();
        assert_eq!((shown.as_str(), all.as_str()), ("Files were not searched", "This folder could not be read: its files were not searched"));
        // Its whole reason is in the tip, as is what the tabs behind "…" are.
        let layout = finder.lay_out((2560, 1600), scale);
        let tabs = finder.tabs_laid(&layout, scale);
        let at = tabs.told.as_ref().unwrap().0;
        assert_eq!(tabs.tip(f64::from(at.x + 2), f64::from(at.y + 2)).as_deref(), Some(all.as_str()));
        // One of several repositories is named.
        finder.names = Some(names(unread("server")));
        assert_eq!(told(&finder, 2560), Some(("The files of server were not searched".into(), "This folder could not be read: the files of server were not searched".into())));
        // Still on its way: said once that takes long, beside what was
        // found by now, and not in a tab that waits for nothing.
        let (_sent, answer) = mpsc::channel();
        finder.names = Some(Names { reading: Some(answer), ..names(None) });
        assert!(finder.waits());
        assert_eq!(told(&finder, 2560), None);
        finder.slow = true;
        assert_eq!(told(&finder, 2560), Some(("Looking…".into(), "Looking…".into())));
        finder.show(Scope::Commands);
        assert!(!finder.waits());
        finder.show(Scope::Everything);
        finder.slow = false;
        // Read, or another tab: nothing to say.
        finder.names = Some(names(None));
        assert_eq!(told(&finder, 2560), None);
        finder.names = Some(names(unread("")));
        finder.show(Scope::Commands);
        assert_eq!(told(&finder, 2560), None);
        // Another computer away: said of what is looked for everywhere, once
        // something is, and after that more may come.
        finder.show(Scope::Everything);
        finder.names = Some(names(None));
        finder.set_others(vec!["studio".into()], false);
        assert_eq!(told(&finder, 2560), Some(("studio is not connected: not searched".into(), "studio is not connected: not searched".into())));
        // In a narrower window fewer words, or none where the tabs need the
        // room; whichever are said, the tip has all of it.
        let words: Vec<_> = (640..=2560).step_by(20).filter_map(|width| told(&finder, width)).collect();
        assert!(words.iter().all(|(_, all)| all == "studio is not connected: not searched"));
        assert!(words.iter().any(|(shown, _)| shown == "studio is not connected"));
        finder.slow = true;
        assert_eq!(told(&finder, 2560).unwrap().0, "Looking…");
        finder.slow = false;
        for (typed, said) in [("", false), (">split", false), ("zz", false), ("split", true)] {
            type_in(&mut finder, typed);
            assert_eq!(told(&finder, 2560).is_some(), said, "{typed}");
        }
        finder.set_others(vec!["studio".into(), "attic".into()], false);
        assert!(told(&finder, 2560).unwrap().1.starts_with("2 computers are not connected: "));
        finder.show(Scope::Commands);
        assert_eq!(told(&finder, 2560), None);
        // The computer in front away.
        finder.show(Scope::Everything);
        finder.set_away(true);
        assert_eq!(told(&finder, 2560).unwrap().0, "This computer is not connected");
    }

    #[test]
    fn the_tabs_lie_under_the_field_the_chips_beside_them_for_conversations_and_no_foot() {
        let (size, scale) = ((2560, 1600), 2.);
        let px = |n: f64| (n * scale).round() as i32;
        let mut finder = finder("");
        let layout = finder.lay_out(size, scale);
        let tabs = finder.tabs_laid(&layout, scale);
        // The row of tabs is right under the field, and the card ends
        // with its rows: there is no foot, and no button in it.
        assert_eq!((tabs.row.rect.y, tabs.row.rect.height), (layout.card.y + px(54.), px(TABS_HIGH)));
        assert_eq!(layout.card.height, px(54.) + px(TABS_HIGH) + 2 * px(8.) + 3 * px(36.));
        let scene = finder.describe(size, scale);
        assert!(!scene.contains("button pick-done") && !scene.contains("search-chip"), "{scene}");
        let said: Vec<&str> = scene.lines().filter_map(|line| line.strip_prefix("search-tab ")).map(|line| line.split(' ').next().unwrap_or_default()).collect();
        assert_eq!(said, ["everything", "commands", "conversations", "servers"]);
        assert!(scene.lines().any(|line| line.starts_with("search-tab everything ") && line.ends_with(" chosen All")), "{scene}");
        // A press on a tab finds it.
        let r = tabs.row.spots.rect(page::Part::Tab(2)).unwrap();
        assert_eq!(tabs.at(f64::from(r.x + r.width / 2), f64::from(r.y + r.height / 2)), Some(Spot::Tab(Scope::Conversations)));
        // Conversations, and no project in front: there is nothing to keep
        // to, so nothing is offered that does nothing.
        finder.show(Scope::Conversations);
        assert!(!finder.describe(size, scale).contains("search-chip"));
        // With one: This Project and Everything at the row's right.
        finder.belong(belongs(&[], &[]));
        let layout = finder.lay_out(size, scale);
        let tabs = finder.tabs_laid(&layout, scale);
        let (whole, each) = tabs.chips.clone().unwrap();
        assert!(whole.x > r.x + r.width && whole.x + whole.width <= layout.card.x + layout.card.width - px(page::RIGHT) + 1, "{whole} {}", layout.card);
        assert!(whole.y >= tabs.row.rect.y && whole.y + whole.height <= tabs.row.rect.y + tabs.row.rect.height);
        assert_eq!(tabs.at(f64::from(each[1].x + 2), f64::from(each[1].y + 2)), Some(Spot::Chip(false)));
        let scene = finder.describe(size, scale);
        assert!(scene.lines().any(|line| line.starts_with("search-chip everything ") && line.ends_with(" on")), "{scene}");
        // A narrower card: the tabs with no room are behind "…", never the
        // one shown; narrower still, the chips go too, never over a tab.
        let layout = finder.lay_out((900, 800), scale);
        let tabs = finder.tabs_laid(&layout, scale);
        assert!(!tabs.row.tabs_folded.is_empty() && !tabs.row.tabs_folded.contains(&2), "{:?}", tabs.row.tabs_folded);
        let more = tabs.row.spots.rect(page::Part::MoreTabs).unwrap();
        assert!(more.x + more.width <= tabs.chips.as_ref().unwrap().0.x, "{more} {:?}", tabs.chips);
        assert_eq!(tabs.at(f64::from(more.x + 2), f64::from(more.y + 2)), Some(Spot::More));
        let layout = finder.lay_out((560, 800), scale);
        let tabs = finder.tabs_laid(&layout, scale);
        assert!(tabs.chips.is_none() && tabs.row.spots.rect(page::Part::Tab(2)).is_some_and(|tab| tab.x + tab.width <= layout.card.x + layout.card.width));
    }
}

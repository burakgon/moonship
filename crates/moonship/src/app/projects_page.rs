//! The Projects page: each computer's projects and what each is set to,
//! what holds for all of them, a project added from an address or made
//! new, and the workspaces that can go. Every change goes to the
//! project's own computer as a `projects` request, in the background: the
//! window waits for nothing, and what has not come yet has its own look.
use super::settings_screen::{self, Work};
use super::{
    connection::Connection,
    text_field::{TextField, visible},
};
use crate::json::{self, Kind, Value};
use desktop::window::Waker;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc;
use std::time::{Duration, Instant};

mod page;

pub use page::{Outcome, Spot};

/// What the right side of the page shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    /// What every project follows.
    All,
    Project(String),
    /// A project from an address, or a new one.
    Add,
    /// The workspaces that can go: of one project, or of all.
    Cleanup(Option<String>),
}

/// A field of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Control {
    Name,
    Mark,
    Workspaces,
    Branch,
    Days,
    /// Where a project's folder is now, typed.
    Moved,
    Projects,
    AllWorkspaces,
    AllBranch,
    AllDays,
    Address,
    CloneInto,
    NewName,
    NewIn,
    EnvName(u16),
    EnvValue(u16),
    /// The setup command of a repository of the project shown (0.31), by its
    /// place among them: 0 is the one of a project that has one.
    Setup(u16),
}

/// A word of the seam for one of several repositories, by its place: the
/// first has the word a project of one has.
fn nth(word: &str, at: u16) -> String {
    if at == 0 { word.to_owned() } else { format!("{word}-{at}") }
}

impl Control {
    /// How the seam names it.
    fn word(self) -> String {
        match self {
            Control::Name => "name".into(),
            Control::Mark => "mark".into(),
            Control::Workspaces => "workspaces".into(),
            Control::Branch => "branch".into(),
            Control::Days => "days".into(),
            Control::Moved => "moved".into(),
            Control::Projects => "all-projects".into(),
            Control::AllWorkspaces => "all-workspaces".into(),
            Control::AllBranch => "all-branch".into(),
            Control::AllDays => "all-days".into(),
            Control::Address => "address".into(),
            Control::CloneInto => "clone-into".into(),
            Control::NewName => "new-name".into(),
            Control::NewIn => "new-in".into(),
            Control::EnvName(at) => format!("env-name-{at}"),
            Control::EnvValue(at) => format!("env-value-{at}"),
            Control::Setup(at) => nth("setup", at),
        }
    }

    /// The setting a field keeps, where leaving it saves: of the project
    /// shown, or of all (`true`).
    fn setting(self) -> Option<(&'static str, bool)> {
        Some(match self {
            Control::Name => ("name", false),
            Control::Mark => ("mark", false),
            Control::Workspaces => ("workspaces", false),
            Control::Branch => ("branch", false),
            Control::Days => ("cleanup-days", false),
            Control::Projects => ("projects", true),
            Control::AllWorkspaces => ("workspaces", true),
            Control::AllBranch => ("branch", true),
            Control::AllDays => ("cleanup-days", true),
            _ => return None,
        })
    }
}

/// The ink of words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    Label,
    Secondary,
    Tertiary,
    Done,
    Blocked,
}

/// A repository of a project, as its computer tells it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Its {
    /// The id its own programs are asked by.
    pub id: String,
    /// The name that sets it apart: none where the project has no other.
    pub name: String,
    /// Its folder in the project, gone where it is `missing`.
    pub folder: String,
    pub missing: bool,
}

/// The repositories of a project as its computer just looked at them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Holds {
    pub all: Vec<Its>,
    /// The folders of those in the project's folder it does not have.
    pub found: Vec<String>,
    /// What keeps them does not read, and nothing is changed in it.
    pub unread: bool,
}

/// A project of a computer's list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listed {
    pub root: String,
    pub name: String,
    /// Its own folder's row in the list.
    pub workspace: String,
    pub letters: String,
    pub hue: usize,
    pub missing: bool,
    /// Whether its own folder is a repository, and those it has where that is
    /// not all: with others, or in a folder without Git.
    pub git: bool,
    pub repositories: Vec<Its>,
    /// Since 0.29, where its computer keeps them: the profile its new work
    /// always starts with, by its id, and whether that work always goes
    /// in its own folder, or always in a folder of its own; none of either
    /// where nothing is said.
    pub always: Option<String>,
    pub goes: Option<bool>,
    /// How many workspaces it has, its own folder's among them.
    pub workspaces: usize,
    /// Pinned first in the lists, archived out of them (0.31).
    pub pinned: bool,
    pub archived: bool,
}

impl Listed {
    /// Whether anything of it has branches.
    pub fn branches(&self) -> bool {
        self.git || !self.repositories.is_empty()
    }

    pub fn several(&self) -> bool {
        self.repositories.len() > 1
    }

    /// Its repositories, each with a setup, a start and Git programs of its
    /// own: of a project that is one, or has none, its folder.
    pub fn each(&self) -> Vec<Its> {
        match self.repositories.as_slice() {
            [] => vec![Its { id: self.workspace.clone(), folder: self.root.clone(), ..Its::default() }],
            [one] => vec![Its { name: String::new(), ..one.clone() }],
            all => all.to_vec(),
        }
    }
}

/// What holds for all projects of a computer, and Moonship's own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct All {
    pub projects: String,
    pub by_owner: bool,
    pub workspaces: String,
    pub branch: Option<String>,
    pub merged: Option<bool>,
    pub days: Option<u32>,
    pub auto: Option<bool>,
    pub default_projects: String,
    pub default_workspaces: String,
    pub default_branch: String,
    /// The computer's home and GitHub name, where it tells them (0.29).
    pub home: String,
    pub user: String,
    /// Why the settings file there does not read, where it does not: then
    /// nothing is changed.
    pub trouble: String,
}

impl All {
    pub fn place(&self) -> &str {
        if self.projects.is_empty() { &self.default_projects } else { &self.projects }
    }

    pub fn workspaces_place(&self) -> &str {
        if self.workspaces.is_empty() { &self.default_workspaces } else { &self.workspaces }
    }

    pub fn branch_pattern(&self) -> &str {
        self.branch.as_deref().unwrap_or(&self.default_branch)
    }

    pub fn merged(&self) -> bool {
        self.merged.unwrap_or(true)
    }

    pub fn days(&self) -> u32 {
        self.days.unwrap_or(30)
    }

    pub fn auto(&self) -> bool {
        self.auto.unwrap_or(false)
    }
}

/// What a project is set to on its computer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told {
    pub name: String,
    pub color: String,
    pub mark: String,
    pub workspaces: String,
    pub branch: Option<String>,
    pub start: String,
    pub shared: Vec<(String, String)>,
    /// By name; none where its value may be a key.
    pub variables: Vec<(String, Option<String>)>,
    pub merged: Option<bool>,
    pub days: Option<u32>,
    pub auto: Option<bool>,
    /// Its computer keeps a Hidden tick of each variable (0.31).
    pub hides: bool,
    /// Pinned first in the lists, archived out of them: none where its
    /// computer keeps neither (before 0.31).
    pub pinned: Option<bool>,
    pub archived: Option<bool>,
    /// Each of its workspaces has ports of its own: none where its computer
    /// is an earlier one that gives none.
    pub ports: Option<bool>,
}

/// What a project is on disk, as its computer reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    pub missing: bool,
    pub found: Option<String>,
    /// The folder found is the very one that moved, not a copy.
    pub moved: bool,
    /// Copies of the same repository, none surely the one that moved.
    pub copies: Vec<String>,
    pub shown: String,
    pub remote: String,
    pub default: String,
    pub branches: Vec<String>,
    /// Folders Git ignores that a workspace could bring along: their path,
    /// size, and whether there is more than was counted.
    pub candidates: Vec<(String, u64, bool)>,
    pub cheap: bool,
    pub user: String,
    pub workspaces_shown: String,
    pub gh: bool,
}

/// A workspace the cleanup looked at.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gone {
    pub id: String,
    pub name: String,
    pub root: String,
    pub folder: String,
    pub branch: String,
    pub merged: String,
    pub touched: u64,
    pub bytes: u64,
    pub more: bool,
    pub why: String,
    pub holds: String,
    pub terminals: u32,
    pub safe: bool,
    pub key: String,
    pub fate: String,
    pub problem: String,
    /// What Delete keeps of it, and what it cannot: files not committed
    /// (to Git's stash), commits found nowhere else (on its branch, which
    /// stays) and ignored files found nowhere else (lost).
    pub uncommitted: u64,
    pub commits: u64,
    pub lost: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cleanup {
    pub now: u64,
    pub items: Vec<Gone>,
    /// When Moonship last deleted merged workspaces by itself, and which.
    pub last: Option<(u64, Vec<String>)>,
}

/// A clone, as the computer that makes it tells it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cloning {
    pub id: String,
    pub address: String,
    pub folder: String,
    pub shown: String,
    pub state: String,
    pub stage: String,
    pub percent: i64,
    pub detail: String,
    pub said: String,
    /// A folder at its place still, where it did not end.
    pub left: bool,
}

/// The ticked workspaces of a computer as they are deleted, one after the
/// other: how many of them are done, of how many, and the name of each that
/// stayed with why.
#[derive(Debug)]
struct Deleting {
    done: usize,
    all: usize,
    stayed: Vec<(String, String)>,
    /// Something written in their chats went into the drafts.
    aside: bool,
}

/// A repository of the person's on GitHub.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Repo {
    pub name: String,
    pub private: bool,
    pub about: String,
}

/// A project's setup: its command, whether it runs, the file it came from.
pub type SetupState = (String, bool, String);

/// A computer's part of the page: its tab.
pub struct Section {
    /// `local` for this one, and as a person calls it.
    pub computer: String,
    pub title: String,
    pub connection: Connection,
    pub projects: Vec<Listed>,
    /// Its list not read yet.
    pub unread: bool,
    /// A Moonship of before 0.29, which keeps no settings of a project.
    pub earlier: bool,
    /// Whether a project there can have several repositories; what each has,
    /// as it was last looked at; and the workspaces with more than one.
    pub several: bool,
    pub holds: HashMap<String, Result<Holds, String>>,
    pub works: HashSet<String>,
    pub all: Option<All>,
    /// What each project is set to and is on disk; and each of its other
    /// repositories, by its folder.
    pub told: HashMap<String, Told>,
    pub about: HashMap<String, Result<About, String>>,
    pub cleanup: Option<Result<Cleanup, String>>,
    pub clones: Vec<Cloning>,
    polling: bool,
    pub repositories: Option<Result<Vec<Repo>, String>>,
    /// Whether this computer is the one the window has in front.
    pub here: bool,
    /// Of each repository, by its folder, what its own Git settings run that
    /// a person allowed, each setting and its value: empty where nothing is
    /// allowed, or its computer does not tell (before 0.29).
    pub programs: HashMap<String, Vec<(String, String)>>,
    /// Since 0.29: the profiles its computer starts, each by its id and as
    /// the picker names it, where it keeps what a project's new work
    /// always starts with and where it goes; none where it does not.
    pub starts: Option<Vec<(String, String)>>,
    /// Of each repository, by its folder, its setup: the command, whether it
    /// runs, and the file it came from; none where it has none (0.31).
    pub setups: HashMap<String, Result<Option<SetupState>, String>>,
    /// Of each project, its actions and what its files propose (0.31).
    pub actions: HashMap<String, Result<crate::app::actions::Told, String>>,
    /// What can go of all its projects, for the list's row and each
    /// project's Cleanup (0.31); the Cleanup page keeps its own.
    pub can_go: Option<Result<Cleanup, String>>,
}

impl Section {
    /// Its computer, as a sentence names it: "this Mac", or its name.
    pub fn place(&self) -> String {
        match self.computer.as_str() {
            "local" if cfg!(target_os = "macos") => "this Mac".to_owned(),
            "local" => "this computer".to_owned(),
            _ => self.title.clone(),
        }
    }

    pub fn new(computer: String, title: String, connection: Connection, here: bool) -> Section {
        Section {
            computer,
            title,
            connection,
            projects: Vec::new(),
            unread: true,
            earlier: false,
            several: false,
            holds: HashMap::new(),
            works: HashSet::new(),
            all: None,
            told: HashMap::new(),
            about: HashMap::new(),
            cleanup: None,
            clones: Vec::new(),
            polling: false,
            repositories: None,
            here,
            programs: HashMap::new(),
            starts: None,
            setups: HashMap::new(),
            actions: HashMap::new(),
            can_go: None,
        }
    }

    /// A folder of this computer as the page writes it: from `~` where it
    /// lies under the home the computer told.
    pub fn shown(&self, path: &str) -> String {
        let home = self.all.as_ref().map_or("", |all| all.home.trim_end_matches('/'));
        match path.strip_prefix(home) {
            Some(rest) if !home.is_empty() && rest.is_empty() => "~".into(),
            Some(rest) if !home.is_empty() && rest.starts_with('/') => format!("~{rest}"),
            _ => path.to_owned(),
        }
    }

    /// The folder of this computer that `typed` names, as `shown` writes
    /// one: from `/`, or from `~` for the home the computer told.
    pub fn folder(&self, typed: &str) -> Option<String> {
        if self.here {
            return crate::projects::tools::expand(typed).map(|folder| folder.display().to_string());
        }
        let home = self.all.as_ref().map(|all| all.home.trim_end_matches('/')).filter(|home| !home.is_empty());
        match typed.strip_prefix('~') {
            Some(rest) if rest.is_empty() || rest.starts_with('/') => home.map(|home| format!("{home}{rest}")),
            _ => typed.starts_with('/').then(|| typed.to_owned()),
        }
    }

    pub fn listed(&self, root: &str) -> Option<&Listed> {
        self.projects.iter().find(|p| p.root == root)
    }
}

/// A variable of the project shown, as a row of two fields.
#[derive(Clone, Debug, Default)]
pub struct Var {
    /// Its name as its computer holds it: none for the empty row at the end.
    pub held: Option<String>,
    pub name: TextField,
    pub value: TextField,
    /// Its value was not told, as it may be a key: dotted until its eye.
    pub hidden: bool,
    pub shown: bool,
}

/// A project by its folder, and the folder of the repository of it that is
/// meant: the same for what is the project's own.
#[derive(Clone, Debug)]
struct Whose {
    root: String,
    folder: String,
}

impl Whose {
    fn own(root: &str) -> Self {
        Self { root: root.to_owned(), folder: root.to_owned() }
    }
}

/// What was asked of a computer, for its answer.
#[derive(Clone, Debug)]
enum Asked {
    All,
    Told(Whose),
    /// A change of a setting of a project or of a repository of it, or of
    /// all's (none), and what says Saved once it is kept.
    Change(Option<Whose>, String),
    Value(String, String),
    About(Whose),
    /// The repositories a project has, and what else is in its folder.
    Holds(String),
    /// What can go: of one project, or of all.
    Cleanup(Option<String>),
    /// A ticked workspace deleted, or refused: its id and its name.
    Deleted(String, String),
    DeletedAll,
    Clones,
    /// The address as it was typed.
    Clone(String),
    CloneDone,
    Repositories,
    /// The name as it was typed.
    New(String),
    Publish(String),
    Relocate(String, String),
    /// What a repository's own Git settings run that a person allowed, and
    /// Stop Allowing of it.
    Programs(Whose),
    Disallow(Whose),
    /// A repository's setup, read or changed (0.31).
    Setup(Whose),
    SetupChange(Whose),
    /// A project's actions, read; and one of its proposals kept.
    Actions(String),
    ActionsAdd(String),
    /// A `.env` file read, for the variables of a project.
    Import(String),
    /// What can go of all projects, for the list's row.
    CanGo,
}

impl Asked {
    /// The folder of the project it is about; none where it is about none.
    fn root(&self) -> Option<&str> {
        match self {
            Asked::Change(whose, _) => whose.as_ref().map(|whose| whose.root.as_str()),
            Asked::Told(whose) | Asked::About(whose) | Asked::Programs(whose) | Asked::Setup(whose) => Some(&whose.root),
            Asked::SetupChange(whose) | Asked::Disallow(whose) => Some(&whose.root),
            Asked::Value(root, _) | Asked::Relocate(root, _) | Asked::Publish(root) | Asked::Holds(root) => Some(root),
            Asked::Actions(root) | Asked::ActionsAdd(root) | Asked::Import(root) => Some(root),
            _ => None,
        }
    }
}

struct Answer {
    section: usize,
    asked: Asked,
    said: Result<String, String>,
}

/// What something on its way is of: the section of its computer, the folder
/// of its project where it is of one, and the name of its row.
type Of = (usize, Option<String>, String);

/// The form of Add Project.
#[derive(Clone, Debug)]
pub struct Adding {
    /// A folder on the computer, from an address, or new: the three ways,
    /// as equal tabs (0.30).
    pub folder: bool,
    pub address: bool,
    /// Into a folder per host and owner: none follows all projects.
    pub by_owner: Option<bool>,
    pub ignore: &'static str,
    pub github: bool,
    pub private: bool,
    /// An address on the pasteboard, offered while nothing is typed; and
    /// the question to the clipboard for one.
    pub paste: Option<String>,
    pub asked: Option<usize>,
    /// What the computer made last, and what it said of it.
    pub made: Option<(String, String)>,
}

impl Default for Adding {
    fn default() -> Self {
        Adding { folder: true, address: false, by_owner: None, ignore: "general", github: false, private: true, paste: None, asked: None, made: None }
    }
}

/// The kinds of `.gitignore` a new project can begin with, as the Core
/// names them, and how a person calls them.
pub const IGNORES: [(&str, &str); 7] = [("none", "None"), ("general", "General"), ("node", "Node"), ("python", "Python"), ("rust", "Rust"), ("go", "Go"), ("swift", "Swift")];

/// What stands in a field whose value is not shown.
pub const DOTS: &str = "••••••••••••";

/// The number of a row's field; past the 65,536th row none.
pub fn field_at(at: usize) -> u16 {
    u16::try_from(at).unwrap_or(u16::MAX)
}

/// How long Saved stands beside what was kept.
const SAVED_FOR: Duration = super::card::SAVED_FOR;

pub struct ProjectsPage {
    /// Where Settings shows it (0.30): its crumb's row is the head.
    pub inside: Option<crate::app::settings_screen::Place>,
    pub sections: Vec<Section>,
    pub tab: usize,
    pub chosen: Pick,
    focus: Option<Spot>,
    hover: Option<Spot>,
    list_top: f64,
    detail_top: f64,
    fields: HashMap<Control, TextField>,
    /// What each field was last filled with from its computer: a field is
    /// filled again only where nobody changed it since.
    filled: HashMap<Control, String>,
    env: Vec<Var>,
    /// The row whose × asks first, as its value may be a key.
    env_removing: Option<usize>,
    /// What is on its way to its computer; and, of what is shown, what was
    /// kept a moment ago or refused, by the names of their rows.
    on_way: HashSet<Of>,
    saved: Option<(String, Instant)>,
    refused: Option<(String, String)>,
    /// The clone that did not end, tried again: it goes once the new one
    /// began.
    again: Option<Cloning>,
    /// A sentence over the detail about what was done last.
    note: Option<(String, Ink)>,
    /// The folder a project moved to as typed, where its repository may be
    /// another: how it differs, for a person to choose it anyway.
    differs: Option<(String, String)>,
    /// Which of a project's tabs shows: New Work, Repositories, Setup,
    /// Variables, Actions, Git Hooks, Cleanup or Name and Mark. It stays as
    /// another project is chosen.
    pub showing: usize,
    /// The repository whose × asks first, by its folder; and whether the menu
    /// of Add Repository… opens by itself once the project's are read.
    taking_out: Option<String>,
    /// What of that one is not saved or not sent, in words: the window tells.
    unsaved_there: String,
    offers: bool,
    /// Archived projects shown in the list, and a change that the lists
    /// are to be read again for (0.31).
    show_archived: bool,
    relist: bool,
    /// Publish to GitHub, asked: private or not.
    publishing: Option<bool>,
    pub adding: Adding,
    ticks: HashSet<String>,
    /// The ticked as they are deleted, while it goes on; and why each that
    /// stayed did, for its row.
    deleting: Option<Deleting>,
    deleted: HashMap<String, String>,
    /// The failed clones whose Git text is open under Details.
    details: HashSet<String>,
    /// The repository, by its place, whose allowed Git settings are open
    /// under What runs….
    what_runs: Option<u16>,
    /// Import .env… waits for its file.
    pub importing: bool,
    /// The page went, and stays only for what is on its way; and what was
    /// refused since, for the window to say.
    gone: bool,
    unsaid: Vec<String>,
    tx: mpsc::Sender<Answer>,
    rx: mpsc::Receiver<Answer>,
}

/// What new work of a computer's projects starts with and where it goes, as
/// that computer has it: what each project sets of its own, and the profiles
/// it starts. What all projects follow is this window's.
pub fn work_of(section: &Section) -> Work {
    let projects = section.projects.iter().map(|p| (p.root.clone(), p.name.clone(), p.always.clone(), p.goes)).collect();
    Work { projects, profiles: section.starts.clone().unwrap_or_default(), scope: None, ..settings_screen::work() }
}

/// How a computer is called on the page.
pub fn title_of(connection: &Connection) -> String {
    let here = if cfg!(target_os = "macos") { "This Mac" } else { "This computer" };
    if connection.name() == "local" { here.to_owned() } else { connection.name().to_owned() }
}

impl ProjectsPage {
    pub fn new(sections: Vec<Section>, chosen: Pick) -> ProjectsPage {
        let (tx, rx) = mpsc::channel();
        ProjectsPage {
            inside: None,
            sections,
            tab: 0,
            chosen,
            focus: None,
            hover: None,
            list_top: 0.,
            detail_top: 0.,
            fields: HashMap::new(),
            filled: HashMap::new(),
            env: Vec::new(),
            env_removing: None,
            on_way: HashSet::new(),
            saved: None,
            refused: None,
            again: None,
            note: None,
            differs: None,
            showing: 0,
            taking_out: None,
            unsaved_there: String::new(),
            offers: false,
            show_archived: false,
            relist: false,
            publishing: None,
            adding: Adding::default(),
            ticks: HashSet::new(),
            deleting: None,
            deleted: HashMap::new(),
            details: HashSet::new(),
            what_runs: None,
            importing: false,
            gone: false,
            unsaid: Vec::new(),
            tx,
            rx,
        }
    }

    pub fn section(&self) -> Option<&Section> {
        self.sections.get(self.tab)
    }

    fn section_mut(&mut self) -> Option<&mut Section> {
        self.sections.get_mut(self.tab)
    }

    /// The project the detail shows.
    pub fn root(&self) -> Option<&str> {
        match &self.chosen {
            Pick::Project(root) => Some(root),
            _ => None,
        }
    }

    /// Asks `args` of the computer of section `at`, in the background.
    fn ask(&self, at: usize, asked: Asked, args: Vec<String>, waker: &Waker) {
        let Some(connection) = self.sections.get(at).map(|section| section.connection.clone()) else { return };
        let (tx, waker) = (self.tx.clone(), waker.clone());
        let _ = std::thread::Builder::new().name("projects-page".into()).spawn(move || {
            let words: Vec<&str> = args.iter().map(String::as_str).collect();
            let said = super::projects::request(&connection, &words);
            if tx.send(Answer { section: at, asked, said }).is_ok() {
                waker.wake();
            }
        });
    }

    /// The project the detail shows, as its computer lists it.
    fn shown(&self) -> Option<&Listed> {
        self.section()?.listed(self.root()?)
    }

    /// The repository in `folder` of the project shown, or what is the
    /// project's own.
    fn whose(&self, folder: &str) -> Option<Whose> {
        let root = self.root()?;
        let its = folder == root || self.shown().is_some_and(|listed| listed.repositories.iter().any(|one| one.folder == folder));
        its.then(|| Whose { root: root.to_owned(), folder: folder.to_owned() })
    }

    /// The repository at a place among those of the project shown.
    fn nth_of(&self, at: u16) -> Option<Its> {
        let root = self.root()?;
        match self.shown() {
            Some(listed) => listed.each().into_iter().nth(usize::from(at)),
            None => (at == 0).then(|| Its { folder: root.to_owned(), ..Its::default() }),
        }
    }

    /// Where a repository of a project stands among them.
    fn place_of(&self, at: usize, whose: &Whose) -> Option<u16> {
        let listed = self.sections.get(at).and_then(|section| section.listed(&whose.root));
        let Some(listed) = listed else { return (whose.folder == whose.root).then_some(0) };
        listed.each().iter().position(|one| one.folder == whose.folder).and_then(|at| u16::try_from(at).ok())
    }

    /// What says Saved or why not of `key`, in the repository in `folder`:
    /// `key` itself for what is of the project's own folder.
    fn key_in(&self, key: &str, folder: &str) -> String {
        if self.root() == Some(folder) { key.to_owned() } else { format!("{key}:{folder}") }
    }

    /// Asks what the detail shows, of the computer in front: once, and
    /// again where `again`.
    pub fn look(&mut self, waker: &Waker, again: bool) {
        let at = self.tab;
        let Some(section) = self.sections.get(at) else { return };
        if section.earlier {
            return;
        }
        if again || section.all.is_none() {
            self.ask(at, Asked::All, words(&["settings", "all"]), waker);
        }
        match self.chosen.clone() {
            Pick::Project(root) => {
                let own = Whose::own(&root);
                if again || !section.told.contains_key(&root) {
                    self.ask(at, Asked::Told(own.clone()), words(&["settings", &root]), waker);
                }
                if again || !section.about.contains_key(&root) {
                    self.ask(at, Asked::About(own.clone()), words(&["about", &root]), waker);
                }
                // Asked of the project's own folder, as the Changes panel
                // asks it.
                if (again || !section.programs.contains_key(&root))
                    && let Some(id) = section.listed(&root).map(|listed| listed.workspace.clone()).filter(|id| !id.is_empty())
                {
                    self.ask(at, Asked::Programs(own.clone()), words(&["programs", &id]), waker);
                }
                if again || !section.setups.contains_key(&root) {
                    self.ask(at, Asked::Setup(own), words(&["setup", &root]), waker);
                }
                if again || !section.actions.contains_key(&root) {
                    self.ask(at, Asked::Actions(root.clone()), words(&["actions", &root]), waker);
                }
                // What can go, for the list's row and the Cleanup section.
                if section.can_go.is_none() {
                    self.ask(at, Asked::CanGo, words(&["cleanup", "all"]), waker);
                }
                self.look_each(again, waker);
            }
            Pick::Add => {
                if again || section.repositories.is_none() {
                    self.ask(at, Asked::Repositories, words(&["repositories"]), waker);
                }
                if again || section.clones.is_empty() {
                    self.ask(at, Asked::Clones, words(&["clones"]), waker);
                }
            }
            Pick::Cleanup(_) => {
                if again || section.cleanup.is_none() {
                    self.look_again(waker);
                }
            }
            Pick::All => {
                if section.can_go.is_none() {
                    self.ask(at, Asked::CanGo, words(&["cleanup", "all"]), waker);
                }
            }
        }
    }

    /// Asks what the tab in front says of the repositories of the project
    /// shown: which it has and what else its folder holds, each time that tab
    /// comes in front; and of each but its own folder what that tab has of
    /// it, one after the other, as there can be many.
    fn look_each(&self, again: bool, waker: &Waker) {
        let at = self.tab;
        let (Some(section), Some(listed)) = (self.section().filter(|section| section.several), self.shown()) else { return };
        let (root, tab) = (&listed.root, self.tab_shown());
        if tab == "repositories" {
            self.ask(at, Asked::Holds(root.clone()), words(&["repositories", root]), waker);
        }
        let mut all: Vec<(Asked, Vec<String>)> = Vec::new();
        for one in listed.each().into_iter().filter(|one| one.folder != *root && !one.missing) {
            let folder = &one.folder;
            let whose = Whose { root: root.clone(), folder: folder.clone() };
            if matches!(tab, "new-work" | "setup") {
                if again || !section.told.contains_key(folder) {
                    all.push((Asked::Told(whose.clone()), words(&["settings", folder])));
                }
                if again || !section.about.contains_key(folder) {
                    all.push((Asked::About(whose.clone()), words(&["about", folder])));
                }
            }
            if tab == "setup" && (again || !section.setups.contains_key(folder)) {
                all.push((Asked::Setup(whose.clone()), words(&["setup", folder])));
            }
            if tab == "git-hooks" && (again || !section.programs.contains_key(folder)) {
                all.push((Asked::Programs(whose), words(&["programs", &one.id])));
            }
        }
        if all.is_empty() {
            return;
        }
        let (connection, tx, waker) = (section.connection.clone(), self.tx.clone(), waker.clone());
        let _ = std::thread::Builder::new().name("projects-page".into()).spawn(move || {
            for (asked, args) in all {
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                if tx.send(Answer { section: at, asked, said: super::projects::request(&connection, &args) }).is_err() {
                    return;
                }
                waker.wake();
            }
        });
    }

    /// What a computer answered after one was added to the project at `root`
    /// or taken out of it, from wherever that was asked.
    pub fn holds(&mut self, computer: &str, root: &str, body: &str) {
        if let Some(section) = self.sections.iter_mut().find(|section| section.computer == computer)
            && let Some(holds) = read_holds(body)
        {
            section.holds.insert(root.to_owned(), Ok(holds));
        }
    }

    /// Opens the menu of Add Repository… under its button once the
    /// repositories of the project shown are read.
    pub fn offer_repositories(&mut self) {
        self.offers = true;
    }

    /// The project shown and the place of that button, once, when it is there
    /// to open its menu.
    pub fn take_offer(&mut self, size: (usize, usize), scale: f64) -> Option<(String, super::sidebar::Rect)> {
        let root = self.root().filter(|_| self.offers)?.to_owned();
        if !self.section()?.holds.contains_key(&root) {
            return None;
        }
        self.offers = false;
        let under = self.lay_out(size, scale).rect(&Spot::Act(page::Act::AddRepository(None)))?;
        Some((root, under))
    }

    /// Asks again for the actions of the project shown: the Edit Actions
    /// sheet over the page may have changed them.
    pub fn read_actions_again(&mut self, waker: &Waker) {
        let Pick::Project(root) = self.chosen.clone() else { return };
        self.ask(self.tab, Asked::Actions(root.clone()), words(&["actions", &root]), waker);
    }

    /// Asks the computer in front which workspaces can go now.
    fn look_again(&mut self, waker: &Waker) {
        let Pick::Cleanup(of) = self.chosen.clone() else { return };
        let at = self.tab;
        if let Some(section) = self.sections.get_mut(at) {
            section.cleanup = None;
        }
        self.deleted.clear();
        self.ask_cleanup(of, waker);
    }

    /// Asks the computer in front what can go of the project `of`, or of
    /// all.
    fn ask_cleanup(&self, of: Option<String>, waker: &Waker) {
        let args = words(&["cleanup", of.as_deref().unwrap_or("all")]);
        self.ask(self.tab, Asked::Cleanup(of), args, waker);
    }

    /// What was said and asked of what the page shows goes with it, as
    /// something else is shown in its place.
    fn turn(&mut self) {
        self.detail_top = 0.;
        self.publishing = None;
        self.refused = None;
        self.saved = None;
        self.note = None;
        self.differs = None;
        (self.taking_out, self.offers, self.what_runs) = (None, false, None);
        // A folder typed for one project is none of another's.
        self.fields.remove(&Control::Moved);
        self.env_removing = None;
        self.deleted.clear();
    }

    /// Shows `pick` on the computer in front.
    pub fn choose(&mut self, pick: Pick, waker: &Waker) {
        if self.chosen != pick {
            self.turn();
            if matches!(pick, Pick::Cleanup(_))
                && let Some(section) = self.section_mut()
            {
                section.cleanup = None;
            }
        }
        // Add Project is for typing: its caret waits in the first field.
        self.focus = (pick == Pick::Add && !self.adding.folder).then_some(Spot::Field(if self.adding.address { Control::Address } else { Control::NewName }));
        self.chosen = pick;
        self.fill(true);
        self.look(waker, false);
    }

    /// Goes to the tab of `at`.
    pub fn go_to_tab(&mut self, at: usize, waker: &Waker) {
        if at == self.tab || at >= self.sections.len() {
            return;
        }
        self.turn();
        self.adding.made = None;
        self.tab = at;
        self.list_top = 0.;
        let pick = match &self.chosen {
            Pick::Project(_) | Pick::Cleanup(Some(_)) => Pick::All,
            other => other.clone(),
        };
        self.chosen = Pick::All;
        self.choose(pick, waker);
    }

    /// This computer's Moonship was just handed off to this version: what
    /// its section kept of the one before is asked anew.
    pub fn anew(&mut self, waker: &Waker) {
        for section in self.sections.iter_mut().filter(|section| !section.connection.remote()) {
            section.earlier = false;
        }
        self.look(waker, true);
    }

    /// Takes what came from the computers. Whether anything did.
    pub fn poll(&mut self, waker: &Waker) -> bool {
        let mut any = false;
        while let Ok(answer) = self.rx.try_recv() {
            any = true;
            self.take(answer, waker);
        }
        if self.saved.as_ref().is_some_and(|(_, at)| at.elapsed() >= SAVED_FOR) {
            self.saved = None;
            any = true;
        }
        any
    }

    /// The page goes, as Settings shows another section or closes: what is
    /// typed in a field is kept, as leaving it for another keeps it. The
    /// window keeps the page as long as something is `unanswered`.
    pub fn leave_page(&mut self, waker: &Waker) {
        (self.gone, self.refused) = (true, None);
        self.leave(None, waker);
        self.say_refused(self.tab, &Asked::Change(self.root().map(Whose::own), String::new()));
    }

    /// Whether what was asked for is still to be answered, or still goes on:
    /// the workspaces ticked are deleted to the last one.
    pub fn unanswered(&self) -> bool {
        !self.on_way.is_empty() || self.deleting.is_some()
    }

    /// What was refused with the page no longer there to say it, once.
    pub fn unsaid(&mut self) -> Vec<String> {
        std::mem::take(&mut self.unsaid)
    }

    /// What the project at `root` of the computer of section `at` is called.
    fn called(&self, at: usize, root: &str) -> String {
        self.sections.get(at).and_then(|section| section.listed(root)).map_or_else(|| root.rsplit('/').next().unwrap_or_default().to_owned(), |listed| listed.name.clone())
    }

    /// What the row `key` of what is shown is, for what is on its way.
    fn of(&self, key: &str) -> Of {
        (self.tab, self.root().map(str::to_owned), key.to_owned())
    }

    /// Whether what the row `key` of what is shown asked for is on its way.
    fn under_way(&self, key: &str) -> bool {
        self.on_way.contains(&self.of(key))
    }

    /// Whether the page shows the rows that say what came of `asked`, of the
    /// computer of section `at`.
    fn shows(&self, at: usize, asked: &Asked) -> bool {
        let pick = match asked {
            Asked::Change(None, _) => Pick::All,
            Asked::Clone(_) | Asked::New(_) => Pick::Add,
            Asked::Deleted(..) | Asked::DeletedAll => return self.cleans(at),
            asked => match asked.root() {
                Some(root) => Pick::Project(root.to_owned()),
                None => return true,
            },
        };
        !self.gone && at == self.tab && self.chosen == pick
    }

    /// What was refused of `asked`, whose rows the page does not show, is
    /// the window's to say.
    fn say_refused(&mut self, at: usize, asked: &Asked) {
        let Some((_, why)) = self.refused.take() else { return };
        let named = |root: &str| self.called(at, root);
        // One of several repositories by its own name.
        let its = |whose: &Whose| {
            let listed = self.sections.get(at).and_then(|section| section.listed(&whose.root)).filter(|listed| listed.several());
            let one = listed.and_then(|listed| listed.repositories.iter().find(|one| one.folder == whose.folder));
            one.map_or_else(|| named(&whose.root), |one| one.name.clone())
        };
        self.unsaid.push(match asked {
            Asked::Change(None, _) => format!("The settings of all projects were not changed. {why}"),
            Asked::Relocate(root, _) => format!("{} was not found again. {why}", named(root)),
            Asked::Publish(root) => format!("{} was not published. {why}", named(root)),
            Asked::Clone(_) => format!("The repository was not cloned. {why}"),
            Asked::New(_) => format!("The project was not made. {why}"),
            Asked::Change(Some(whose), _) | Asked::SetupChange(whose) | Asked::Disallow(whose) => format!("{} was not changed. {why}", its(whose)),
            Asked::ActionsAdd(root) | Asked::Import(root) => format!("{} was not changed. {why}", named(root)),
            _ => why,
        });
    }

    fn take(&mut self, answer: Answer, waker: &Waker) {
        let (at, asked) = (answer.section, answer.asked.clone());
        if self.shows(at, &asked) {
            self.take_in(answer, waker);
            return;
        }
        // Asked for on what is shown no more: what is said of what is stays
        // as it is, and a refusal is the window's to say.
        let said = (self.refused.take(), self.saved.take(), self.note.take());
        self.take_in(answer, waker);
        self.say_refused(at, &asked);
        (self.refused, self.saved, self.note) = said;
    }

    fn take_in(&mut self, answer: Answer, waker: &Waker) {
        let Answer { section: at, asked, said } = answer;
        if said.as_ref().is_err_and(|why| why == crate::projects::UNKNOWN) {
            if let Some(section) = self.sections.get_mut(at) {
                section.earlier = true;
            }
            self.on_way.retain(|(of, ..)| *of != at);
            return;
        }
        let in_front = at == self.tab;
        let shown = self.shows(at, &asked);
        // A change asked, not a read: its Saved or its refusal is said.
        let asked_kind = matches!(asked, Asked::SetupChange(_) | Asked::ActionsAdd(_));
        match asked {
            Asked::All => {
                if let Some(all) = said.ok().as_deref().and_then(read_all) {
                    if let Some(section) = self.sections.get_mut(at) {
                        section.all = Some(all);
                    }
                    if in_front {
                        self.fill(false);
                    }
                }
            }
            Asked::Told(whose) => {
                if let Ok(body) = said
                    && let Some((told, all)) = read_told(&body)
                    && let Some(section) = self.sections.get_mut(at)
                {
                    section.told.insert(whose.folder, told);
                    section.all = Some(all);
                    if in_front && self.root() == Some(whose.root.as_str()) {
                        self.fill(false);
                    }
                }
            }
            Asked::Holds(root) => {
                let older = self.sections.get(at).map(|section| super::projects::older(&section.connection)).unwrap_or_default();
                let holds = said.and_then(|body| read_holds(&body).ok_or(older));
                if let Some(section) = self.sections.get_mut(at) {
                    section.holds.insert(root, holds);
                }
            }
            Asked::Change(whose, key) => {
                self.on_way.remove(&(at, whose.as_ref().map(|whose| whose.root.clone()), key.clone()));
                match said {
                    Ok(body) => {
                        if let Some(section) = self.sections.get_mut(at) {
                            match &whose {
                                Some(whose) => {
                                    if let Some((told, all)) = read_told(&body) {
                                        section.told.insert(whose.folder.clone(), told);
                                        section.all = Some(all);
                                    }
                                }
                                None => {
                                    if let Some(all) = read_all(&body) {
                                        section.all = Some(all);
                                    }
                                }
                            }
                        }
                        if self.refused.as_ref().is_some_and(|(refused, _)| *refused == key) {
                            self.refused = None;
                        }
                        // Pinned or archived, or its workspaces have ports
                        // or none: every list is read again.
                        self.relist |= matches!(key.as_str(), "pinned" | "archived" | "ports");
                        self.saved = Some((key, Instant::now()));
                        let waker = waker.clone();
                        let _ = std::thread::Builder::new().name("projects-saved".into()).spawn(move || {
                            std::thread::sleep(SAVED_FOR);
                            waker.wake();
                        });
                        if in_front {
                            self.fill(false);
                        }
                    }
                    Err(why) => {
                        if shown {
                            self.not_kept(&key);
                        }
                        self.refused = Some((key, why));
                    }
                }
            }
            Asked::Value(_, name) => {
                let Some(at) = self.env.iter().position(|row| row.held.as_deref() == Some(name.as_str())).filter(|_| shown) else { return };
                match said {
                    Ok(body) => {
                        let value = json::parse(&body).as_ref().and_then(|v| super::projects::text(v, "value"));
                        if let (Some(value), Some(row)) = (value, self.env.get_mut(at)) {
                            // What was typed over it since stays.
                            if row.value.value.is_empty() {
                                row.value = TextField::new(value, false);
                            }
                            row.shown = true;
                        }
                    }
                    Err(why) => self.refused = Some((format!("var:{at}"), why)),
                }
            }
            Asked::About(whose) => {
                let older = self.sections.get(at).map(|section| super::projects::older(&section.connection)).unwrap_or_default();
                let about = said.and_then(|body| read_about(&body).ok_or(older));
                if let Some(section) = self.sections.get_mut(at) {
                    section.about.insert(whose.folder, about);
                }
            }
            Asked::Cleanup(of) => {
                // Another list was asked for since, or another computer's:
                // its rows and ticks are not these.
                let of_all = of.is_none();
                if !in_front || self.chosen != Pick::Cleanup(of) {
                    return;
                }
                let cleanup = said.and_then(|body| read_cleanup(&body).ok_or_else(|| "The computer told nothing Moonship can read.".to_owned()));
                if let Ok(found) = &cleanup {
                    // What can go and holds nothing is ticked; the rest only
                    // where a person ticks it.
                    self.ticks = found.items.iter().filter(|gone| !gone.why.is_empty() && gone.safe && !gone.key.is_empty()).map(|gone| gone.id.clone()).collect();
                }
                if let Some(section) = self.sections.get_mut(at) {
                    if of_all {
                        section.can_go = Some(cleanup.clone());
                    }
                    section.cleanup = Some(cleanup);
                }
            }
            Asked::Deleted(id, name) => {
                // What can go is counted again.
                if let Some(section) = self.sections.get_mut(at) {
                    section.can_go = None;
                }
                let shown = self.cleans(at);
                if shown && said.is_ok() {
                    self.ticks.remove(&id);
                }
                let Some(going) = &mut self.deleting else { return };
                going.done += 1;
                if let Err(why) = said {
                    going.stayed.push((name, why.clone()));
                    if shown {
                        self.deleted.insert(id, why);
                    }
                }
            }
            Asked::DeletedAll => {
                // What can go is counted again: for the list's row and each
                // project's Cleanup too, where the page is not on the list of
                // all, whose answer tells it.
                if let Some(section) = self.sections.get_mut(at) {
                    section.can_go = None;
                }
                if !self.gone && !(self.cleans(at) && self.chosen == Pick::Cleanup(None)) {
                    self.ask(at, Asked::CanGo, words(&["cleanup", "all"]), waker);
                }
                let Some(Deleting { done, stayed, aside, .. }) = self.deleting.take() else { return };
                // The list it was asked for on is not looked at any more:
                // what stayed is the window's to say.
                if !self.cleans(at) {
                    self.unsaid.extend(stayed.into_iter().map(|(name, why)| format!("{name} was not deleted. {why}")));
                    return;
                }
                let failed = stayed.len();
                let gone = done - failed;
                let (mut says, ink) = match (gone, failed) {
                    (_, 0) => (if gone == 1 { "Deleted 1 workspace.".into() } else { format!("Deleted {gone} workspaces.") }, Ink::Done),
                    (0, _) => ("Nothing was deleted: each says why.".into(), Ink::Blocked),
                    _ => (format!("Deleted {gone}; {failed} stayed, each says why."), Ink::Blocked),
                };
                if aside {
                    says.push_str(" What you wrote there is in the project’s drafts.");
                }
                self.note = Some((says, ink));
                // What the computer says now; what each said stays in sight.
                if let Pick::Cleanup(of) = self.chosen.clone() {
                    self.ask_cleanup(of, waker);
                }
            }
            Asked::Clones => {
                let polling = match said.ok().as_deref().and_then(read_clones) {
                    Some(clones) => {
                        let running = clones.iter().any(|clone| clone.state == "running");
                        if let Some(section) = self.sections.get_mut(at) {
                            section.clones = clones;
                        }
                        running
                    }
                    None => false,
                };
                if let Some(section) = self.sections.get_mut(at) {
                    section.polling = polling;
                }
                if polling {
                    self.poll_clones(at, waker);
                }
            }
            Asked::Clone(typed) => {
                self.on_way.remove(&(at, None, "clone".into()));
                let again = self.again.take();
                match said.map(|body| json::parse(&body).and_then(|v| v.get("clone").and_then(|clone| read_clone(&body, clone)))) {
                    Ok(Some(clone)) => {
                        if let Some(again) = again {
                            if let Some(section) = self.sections.get_mut(at) {
                                section.clones.retain(|known| known.id != again.id);
                            }
                            self.ask(at, Asked::CloneDone, words(&["clone-dismiss", &again.id]), waker);
                        }
                        if let Some(section) = self.sections.get_mut(at) {
                            section.clones.retain(|known| known.id != clone.id);
                            section.clones.insert(0, clone);
                            if !section.polling {
                                section.polling = true;
                                self.poll_clones(at, waker);
                            }
                        }
                        self.sent(Control::Address, &typed);
                        self.refused = None;
                        // The new clone stands at the top of the form.
                        if shown {
                            self.detail_top = 0.;
                        }
                    }
                    Ok(None) => self.refused = Some(("clone".into(), "The computer told nothing Moonship can read.".into())),
                    // The folder a clone that did not end left: the person's
                    // to remove or rename, never Moonship's.
                    Err(_) if again.as_ref().is_some_and(|again| again.left) => {
                        let shown = again.map(|again| again.shown).unwrap_or_default();
                        self.refused = Some(("clone".into(), format!("Remove or rename the folder at {shown} first.")));
                    }
                    Err(why) => self.refused = Some(("clone".into(), why)),
                }
            }
            Asked::CloneDone => self.ask(at, Asked::Clones, words(&["clones"]), waker),
            Asked::Repositories => {
                let repositories = said.and_then(|body| read_repositories(&body).ok_or_else(|| "GitHub told nothing Moonship can read.".to_owned()));
                if let Some(section) = self.sections.get_mut(at) {
                    section.repositories = Some(repositories);
                }
            }
            Asked::New(typed) => {
                self.on_way.remove(&(at, None, "make".into()));
                if let Ok(body) = &said
                    && let Some(value) = json::parse(body)
                {
                    let folder = super::projects::text(&value, "folder").unwrap_or_default();
                    let shown = super::projects::text(&value, "shown").unwrap_or_default();
                    let note = super::projects::text(&value, "note").unwrap_or_default();
                    let github = super::projects::text(&value, "github").unwrap_or_default();
                    let mut said = format!("Made {shown}.");
                    if !github.is_empty() {
                        said = format!("Made {shown} and published it to {}.", github.trim_start_matches("https://"));
                    }
                    if !note.is_empty() {
                        said = format!("{said} {note}");
                    }
                    // Shown, it is looked for on the computer in front.
                    self.adding.made = in_front.then_some((folder, said));
                    self.sent(Control::NewName, &typed);
                    self.refused = None;
                }
                if let Err(why) = said {
                    self.refused = Some(("make".into(), why));
                }
            }
            Asked::Publish(root) => {
                self.on_way.remove(&(at, Some(root.clone()), "publish".into()));
                match said {
                    Ok(body) => {
                        let url = json::parse(&body).as_ref().and_then(|v| super::projects::text(v, "github")).unwrap_or_default();
                        if shown {
                            self.publishing = None;
                        }
                        self.note = Some((format!("Published to {}.", url.trim_start_matches("https://")), Ink::Done));
                        self.ask(at, Asked::About(Whose::own(&root)), words(&["about", &root]), waker);
                    }
                    Err(why) => self.refused = Some(("publish".into(), why)),
                }
            }
            Asked::Relocate(root, to) => {
                self.on_way.remove(&(at, Some(root.clone()), "relocate".into()));
                match said {
                    Ok(body) => {
                        let value = json::parse(&body);
                        if let Some(differs) = value.as_ref().and_then(|v| super::projects::text(v, "differs")) {
                            // Use It Anyway is for the project shown alone.
                            if shown {
                                self.differs = Some((to, differs));
                            } else {
                                let to = self.sections.get(at).map_or_else(|| to.clone(), |section| section.shown(&to));
                                self.refused = Some(("relocate".into(), format!("{to} may hold another repository. {differs}")));
                            }
                            return;
                        }
                        let note = value.as_ref().and_then(|v| super::projects::text(v, "note")).unwrap_or_default();
                        // As its computer has it: its real path.
                        let to = value.as_ref().and_then(|v| super::projects::text(v, "root")).filter(|root| !root.is_empty()).unwrap_or(to);
                        if let Some(section) = self.sections.get_mut(at) {
                            section.about.remove(&root);
                            section.told.remove(&root);
                            if let Some(listed) = section.projects.iter_mut().find(|p| p.root == root) {
                                listed.root.clone_from(&to);
                                listed.missing = false;
                            }
                        }
                        if shown {
                            self.differs = None;
                            self.chosen = Pick::Project(to);
                            self.note = Some((if note.is_empty() { "Found again.".into() } else { note }, Ink::Done));
                            self.fields.remove(&Control::Moved);
                            self.look(waker, false);
                        }
                    }
                    Err(why) => self.refused = Some(("relocate".into(), why)),
                }
            }
            Asked::Setup(whose) | Asked::SetupChange(whose) => {
                let changed = asked_kind;
                // As `key_in` says it, whichever project is shown by now.
                let key = if whose.folder == whose.root { "setup".to_owned() } else { format!("setup:{}", whose.folder) };
                let control = self.place_of(at, &whose).map(Control::Setup);
                if changed {
                    self.on_way.remove(&(at, Some(whose.root.clone()), key.clone()));
                }
                match said.map(|body| read_setup(&body)) {
                    Ok(setup) => {
                        if let Some(section) = self.sections.get_mut(at) {
                            section.setups.insert(whose.folder.clone(), Ok(setup.clone()));
                        }
                        if changed {
                            self.saved = Some((key.clone(), Instant::now()));
                            let waker = waker.clone();
                            let _ = std::thread::Builder::new().name("projects-saved".into()).spawn(move || {
                                std::thread::sleep(SAVED_FOR);
                                waker.wake();
                            });
                        }
                        let refused = self.refused.as_ref().is_some_and(|(refused, _)| *refused == key);
                        if let Some(control) = control
                            && in_front
                            && self.root() == Some(whose.root.as_str())
                            && self.focus != Some(Spot::Field(control))
                            && !refused
                        {
                            let command = setup.map(|(command, ..)| command).unwrap_or_default();
                            self.fields.insert(control, TextField::new(command.clone(), false));
                            self.filled.insert(control, command);
                        }
                    }
                    Err(why) if changed => {
                        if let Some(control) = control.filter(|_| shown) {
                            self.not_kept(&key_of(control));
                        }
                        self.refused = Some((key, why));
                    }
                    Err(why) => {
                        if let Some(section) = self.sections.get_mut(at) {
                            section.setups.insert(whose.folder, Err(why));
                        }
                    }
                }
            }
            Asked::Actions(root) | Asked::ActionsAdd(root) => {
                if asked_kind {
                    self.on_way.remove(&(at, Some(root.clone()), "actions:add".into()));
                }
                let older = self.sections.get(at).map(|section| super::projects::older(&section.connection)).unwrap_or_default();
                let told = said.map_err(|why| if why == crate::projects::UNKNOWN { older.clone() } else { why }).and_then(|body| crate::app::actions::Told::of(&body).ok_or(older));
                match told {
                    // What the project has stays in sight.
                    Err(why) if asked_kind => self.refused = Some(("actions:add".into(), why)),
                    told => {
                        if let Some(section) = self.sections.get_mut(at) {
                            section.actions.insert(root, told);
                        }
                    }
                }
            }
            Asked::CanGo => {
                let cleanup = said.and_then(|body| read_cleanup(&body).ok_or_else(|| "The computer told nothing Moonship can read.".to_owned()));
                if let Some(section) = self.sections.get_mut(at) {
                    section.can_go = Some(cleanup);
                }
            }
            Asked::Import(root) => {
                self.on_way.remove(&(at, Some(root.clone()), "var:paste".into()));
                match said {
                    Ok(text) => self.import_env(at, root, &text, waker),
                    Err(why) => self.refused = Some(("var:paste".into(), why)),
                }
            }
            Asked::Programs(whose) => {
                let allowed = said.ok().and_then(|body| read_allowed(&body)).unwrap_or_default();
                if let Some(section) = self.sections.get_mut(at) {
                    section.programs.insert(whose.folder, allowed);
                }
            }
            Asked::Disallow(whose) => {
                let key = if whose.folder == whose.root { "stop-allowing".to_owned() } else { format!("stop-allowing:{}", whose.folder) };
                self.on_way.remove(&(at, Some(whose.root.clone()), key.clone()));
                match said {
                    Ok(_) => {
                        if let Some(section) = self.sections.get_mut(at) {
                            section.programs.insert(whose.folder.clone(), Vec::new());
                        }
                        let one = self.sections.get(at).and_then(|section| section.listed(&whose.root)).and_then(|listed| listed.each().into_iter().find(|one| one.folder == whose.folder));
                        if in_front && self.root() == Some(whose.root.as_str()) {
                            let (of, panel) = match one.as_ref().filter(|one| !one.name.is_empty()) {
                                Some(one) => (visible(&one.name), "the"),
                                None => ("this repository".to_owned(), "its"),
                            };
                            self.note = Some((format!("Moonship asks again before it runs {of}’s own Git hooks: press Allow in {panel} Changes panel to allow them again."), Ink::Done));
                        }
                        if let Some(one) = one.filter(|one| !one.id.is_empty()) {
                            self.ask(at, Asked::Programs(whose), words(&["programs", &one.id]), waker);
                        }
                    }
                    Err(why) => self.refused = Some((key, why)),
                }
            }
        }
    }

    /// Asks again in a moment how the clones of section `at` go.
    fn poll_clones(&self, at: usize, waker: &Waker) {
        let Some(connection) = self.sections.get(at).map(|section| section.connection.clone()) else { return };
        let (tx, waker) = (self.tx.clone(), waker.clone());
        let _ = std::thread::Builder::new().name("projects-clones".into()).spawn(move || {
            std::thread::sleep(Duration::from_millis(700));
            let said = super::projects::request(&connection, &["clones"]);
            if tx.send(Answer { section: at, asked: Asked::Clones, said }).is_ok() {
                waker.wake();
            }
        });
    }

    /// The fields of the detail, as its computer told them: every one, or
    /// only those nobody changed since they were filled.
    fn fill(&mut self, all: bool) {
        let values = self.held();
        let told = self.root().and_then(|root| self.section()?.told.get(root)).cloned();
        let focused = match &self.focus {
            Some(Spot::Field(control)) => Some(*control),
            _ => None,
        };
        for (control, value) in values {
            let changed = self.fields.get(&control).is_some_and(|field| Some(&field.value) != self.filled.get(&control));
            if Some(control) == focused || (!all && changed && self.refused.as_ref().is_some_and(|(key, _)| *key == key_of(control))) {
                continue;
            }
            if all || !changed || self.under_way(&key_of(control)) || self.saved.as_ref().is_some_and(|(key, _)| *key == key_of(control)) {
                self.fields.insert(control, TextField::new(value.clone(), false));
                self.filled.insert(control, value);
            }
        }
        // The variables: a row for each, and an empty one last.
        let variables = told.map(|told| told.variables).unwrap_or_default();
        let typing = match focused {
            Some(Control::EnvName(at) | Control::EnvValue(at)) => Some(usize::from(at)),
            _ => None,
        };
        let mut rows: Vec<Var> = Vec::new();
        for (name, value) in variables {
            let before = self.env.iter().find(|row| row.held.as_deref() == Some(name.as_str()));
            let mut row = Var { held: Some(name.clone()), name: TextField::new(name.clone(), false), value: TextField::default(), hidden: value.is_none(), shown: false };
            match (&value, before) {
                (Some(value), _) => row.value = TextField::new(value.clone(), false),
                // A value shown by its eye stays shown.
                (None, Some(before)) if before.shown => {
                    row.value = before.value.clone();
                    row.shown = true;
                }
                _ => {}
            }
            rows.push(row);
        }
        // The row being typed keeps what is typed in it.
        if let Some(at) = typing
            && let Some(row) = self.env.get(at)
        {
            match rows.get_mut(at) {
                Some(kept) if kept.held == row.held => *kept = row.clone(),
                None if row.held.is_none() => rows.push(row.clone()),
                _ => {}
            }
        }
        if rows.last().is_none_or(|row| row.held.is_some()) {
            rows.push(Var::default());
        }
        self.env = rows;
    }

    /// What the fields of what is shown say on its computer, as it told.
    fn held(&self) -> Vec<(Control, String)> {
        let section = self.section();
        let told = self.root().and_then(|root| section?.told.get(root));
        let every = section.and_then(|section| section.all.as_ref());
        let mut values: Vec<(Control, String)> = Vec::new();
        if let Some(told) = told {
            values.push((Control::Name, told.name.clone()));
            values.push((Control::Mark, told.mark.clone()));
            values.push((Control::Workspaces, told.workspaces.clone()));
            values.push((Control::Branch, told.branch.clone().unwrap_or_default()));
            values.push((Control::Days, told.days.map(|days| days.to_string()).unwrap_or_default()));
        }
        // The setup of each of its repositories, as far as it is read: never
        // what another project's was.
        for (at, one) in (0..).map_while(|at| Some((at, self.nth_of(at)?))) {
            let setup = section.and_then(|section| section.setups.get(&one.folder)?.as_ref().ok()?.as_ref());
            values.push((Control::Setup(at), setup.map(|(command, ..)| command.clone()).unwrap_or_default()));
        }
        if let Some(every) = every {
            values.push((Control::Projects, every.projects.clone()));
            values.push((Control::AllWorkspaces, every.workspaces.clone()));
            values.push((Control::AllBranch, every.branch.clone().unwrap_or_default()));
            values.push((Control::AllDays, every.days.map(|days| days.to_string()).unwrap_or_default()));
        }
        values
    }

    /// What was typed in the field `key` names was not kept: it stays there,
    /// and is not what its computer holds.
    fn not_kept(&mut self, key: &str) {
        for (control, held) in self.held() {
            if key_of(control) == key {
                self.filled.insert(control, held);
            }
        }
    }

    /// Keeps what a field says, where leaving it saves. Whether it went.
    fn keep(&mut self, control: Control, waker: &Waker) -> bool {
        if let Control::EnvName(at) | Control::EnvValue(at) = control {
            return self.keep_env(usize::from(at), matches!(control, Control::EnvValue(_)), waker);
        }
        if let Control::Setup(at) = control {
            return self.keep_setup(at, waker);
        }
        let Some((key, all)) = control.setting() else { return true };
        let Some(value) = self.fields.get(&control).map(|field| field.value.trim().to_owned()) else { return true };
        if self.filled.get(&control).is_some_and(|filled| *filled == value) {
            return true;
        }
        let root = if all { None } else { self.root().map(str::to_owned) };
        if !all && root.is_none() {
            return true;
        }
        let value = match (key, value.as_str()) {
            ("branch", "") => "--follow".to_owned(),
            ("cleanup-days", "") => "follow".to_owned(),
            ("cleanup-days", "0") => "never".to_owned(),
            _ => value,
        };
        self.filled.insert(control, self.fields.get(&control).map(|field| field.value.trim().to_owned()).unwrap_or_default());
        self.change(root, key, vec![value], key_of(control), waker);
        true
    }

    /// Sends a change of a setting: of the project at `root`, or of all.
    fn change(&mut self, root: Option<String>, key: &str, value: Vec<String>, saved: String, waker: &Waker) {
        self.change_of(root.as_deref().map(Whose::own), key, value, saved, waker);
    }

    /// The same, of one repository of a project.
    fn change_of(&mut self, whose: Option<Whose>, key: &str, value: Vec<String>, saved: String, waker: &Waker) {
        let mut args = vec!["settings".to_owned(), whose.as_ref().map_or_else(|| "all".into(), |whose| whose.folder.clone()), key.to_owned()];
        args.extend(value);
        self.on_way.insert((self.tab, whose.as_ref().map(|whose| whose.root.clone()), saved.clone()));
        if self.refused.as_ref().is_some_and(|(key, _)| *key == saved) {
            self.refused = None;
        }
        self.ask(self.tab, Asked::Change(whose, saved), args, waker);
    }

    /// Keeps a row of the variables: its name, or its value.
    fn keep_env(&mut self, at: usize, value: bool, waker: &Waker) -> bool {
        let Some(root) = self.root().map(str::to_owned) else { return true };
        let Some(row) = self.env.get(at).cloned() else { return true };
        let name = row.name.value.trim().to_owned();
        let saved = format!("var:{at}");
        match (&row.held, value) {
            // Called anew where it stands.
            (Some(held), false) if !name.is_empty() && name != *held => {
                self.change(Some(root), "rename-variable", vec![held.clone(), name], saved, waker);
            }
            (Some(_), false) => {
                if name.is_empty()
                    && let Some(row) = self.env.get_mut(at)
                {
                    row.name = TextField::new(row.held.clone().unwrap_or_default(), false);
                }
            }
            (Some(held), true) => {
                // A hidden value nobody showed or typed stays as it is.
                if row.hidden && !row.shown && row.value.value.is_empty() {
                    return true;
                }
                self.change(Some(root), "variable", vec![format!("{held}={}", row.value.value)], saved, waker);
            }
            // The row being typed: kept once it has a name, from its value,
            // or as its name is left for elsewhere.
            (None, _) if name.is_empty() && !row.value.value.is_empty() => {
                self.refused = Some((saved, "A variable needs a name, as API_URL.".into()));
                return false;
            }
            (None, _) if name.is_empty() => {}
            (None, _) => self.change(Some(root), "variable", vec![format!("{name}={}", row.value.value)], saved, waker),
        }
        true
    }

    /// A paste of `NAME=value` lines, or of a whole `.env` file, into a
    /// row's name: a row for each. Whether it was such a paste.
    fn paste_env(&mut self, words: &str, waker: &Waker) -> bool {
        let Some(pairs) = super::agents::pasted_variables(words) else { return false };
        let Some(root) = self.root().map(str::to_owned) else { return false };
        let pairs: Vec<(String, String)> = pairs.into_iter().take(crate::projects::settings::MOST_VARIABLES).collect();
        let saved = "var:paste".to_owned();
        self.on_way.insert(self.of(&saved));
        let Some(connection) = self.section().map(|section| section.connection.clone()) else { return true };
        let (tx, waker, at) = (self.tx.clone(), waker.clone(), self.tab);
        let _ = std::thread::Builder::new().name("projects-paste".into()).spawn(move || {
            let mut last = Err("Nothing was pasted.".to_owned());
            for (name, value) in pairs {
                let set = format!("{name}={value}");
                last = super::projects::request(&connection, &["settings", &root, "variable", &set]);
                if last.is_err() {
                    break;
                }
            }
            if tx.send(Answer { section: at, asked: Asked::Change(Some(Whose::own(&root)), saved), said: last }).is_ok() {
                waker.wake();
            }
        });
        self.focus = None;
        true
    }

    /// Import .env…: the file chosen, read off the window's thread on
    /// this computer, its lines kept as variables of the project shown, as
    /// a paste of them is. A file of more than 256 KB is refused.
    pub fn import_env_file(&mut self, path: String, waker: &Waker) {
        let Some(root) = self.root().map(str::to_owned) else { return };
        self.on_way.insert(self.of("var:paste"));
        self.refused = None;
        let (tx, waker, at) = (self.tx.clone(), waker.clone(), self.tab);
        let _ = std::thread::Builder::new().name("projects-import".into()).spawn(move || {
            let said = match std::fs::metadata(&path) {
                Ok(meta) if meta.is_file() && meta.len() <= 256 << 10 => std::fs::read(&path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).map_err(|e| format!("The file could not be read: {e}.")),
                Ok(meta) if meta.is_file() => Err("That file is larger than a .env file is: up to 256 KB.".into()),
                Ok(_) => Err("Choose a file, not a folder.".into()),
                Err(e) => Err(format!("The file could not be read: {e}.")),
            };
            if tx.send(Answer { section: at, asked: Asked::Import(root), said }).is_ok() {
                waker.wake();
            }
        });
    }

    fn import_env(&mut self, at: usize, root: String, text: &str, waker: &Waker) {
        if at != self.tab || self.root() != Some(root.as_str()) {
            return;
        }
        if !self.paste_env(text, waker) {
            self.refused = Some(("var:paste".into(), "That file holds no NAME=value line.".into()));
        }
    }

    /// The Hidden tick of a variable: its value told only to its eye, or
    /// shown though it looks like a key.
    fn hide(&mut self, at: usize, waker: &Waker) {
        let Some(root) = self.root().map(str::to_owned) else { return };
        let Some(row) = self.env.get(at) else { return };
        let Some(held) = row.held.clone() else { return };
        let how = if row.hidden { "off" } else { "on" };
        self.change(Some(root), "hide", vec![held, how.into()], format!("var:{at}"), waker);
    }

    /// Takes a variable away.
    fn unset(&mut self, at: usize, waker: &Waker) {
        let Some(root) = self.root().map(str::to_owned) else { return };
        let Some(row) = self.env.get(at) else { return };
        let Some(held) = row.held.clone() else {
            // The row being typed is only emptied.
            if let Some(row) = self.env.get_mut(at) {
                *row = Var::default();
            }
            return;
        };
        if row.hidden && self.env_removing != Some(at) {
            self.env_removing = Some(at);
            return;
        }
        self.env_removing = None;
        self.change(Some(root), "variable", vec![held], format!("var:{at}"), waker);
    }

    /// Shows a value that may be a key, or dots it again.
    fn press_eye(&mut self, at: usize, waker: &Waker) {
        let Some(root) = self.root().map(str::to_owned) else { return };
        let Some(row) = self.env.get_mut(at) else { return };
        let Some(held) = row.held.clone() else { return };
        if row.shown {
            row.shown = false;
            row.value = TextField::default();
            return;
        }
        self.ask(self.tab, Asked::Value(root.clone(), held.clone()), words(&["value", &root, &held]), waker);
    }

    /// Flips a switch of the project shown, or of all.
    fn flip(&mut self, key: &'static str, waker: &Waker) {
        let Some(section) = self.section() else { return };
        let all = section.all.clone().unwrap_or_default();
        match key {
            "all:by-owner" => self.change(None, "by-owner", vec![on_off(!all.by_owner)], key.into(), waker),
            "all:cleanup-merged" => self.change(None, "cleanup-merged", vec![on_off(!all.merged())], key.into(), waker),
            "all:cleanup-auto" => self.change(None, "cleanup-auto", vec![on_off(!all.auto())], key.into(), waker),
            "cleanup-merged" | "cleanup-auto" => {
                let Some(root) = self.root().map(str::to_owned) else { return };
                let told = section.told.get(&root).cloned().unwrap_or_default();
                let on = if key == "cleanup-merged" { told.merged.unwrap_or(all.merged()) } else { told.auto.unwrap_or(all.auto()) };
                self.change(Some(root), key, vec![on_off(!on)], key.into(), waker);
            }
            "ports" => {
                let Some(root) = self.root().map(str::to_owned) else { return };
                let Some(on) = section.told.get(&root).and_then(|told| told.ports) else { return };
                self.change(Some(root), key, vec![on_off(!on)], key.into(), waker);
            }
            "add:by-owner" => self.adding.by_owner = Some(!self.adding.by_owner.unwrap_or(all.by_owner)),
            "add:github" => self.adding.github = !self.adding.github,
            _ => {}
        }
    }

    /// A project's own setting is left to what all projects say.
    fn follow(&mut self, key: &'static str, waker: &Waker) {
        let Some(root) = self.root().map(str::to_owned) else { return };
        self.change(Some(root), key, vec!["follow".into()], key.into(), waker);
    }

    /// What Add Project's address field would clone into, as a person
    /// reads it, or why it cannot.
    pub fn clone_target(&self) -> Option<Result<String, String>> {
        let typed = self.fields.get(&Control::Address).map(|field| field.value.trim().to_owned()).unwrap_or_default();
        if typed.is_empty() {
            return None;
        }
        let all = self.section().and_then(|section| section.all.clone()).unwrap_or_default();
        let by_owner = self.adding.by_owner.unwrap_or(all.by_owner);
        let address = match crate::projects::address::read(&typed, crate::projects::address::Protocol::Https) {
            Ok(address) => address,
            Err(why) => return Some(Err(why)),
        };
        let below = crate::projects::address::folder_below(&address, by_owner)?;
        let parent = self.fields.get(&Control::CloneInto).map(|field| field.value.trim().to_owned()).filter(|typed| !typed.is_empty()).unwrap_or_else(|| all.place().to_owned());
        Some(Ok(format!("{}/{}", parent.trim_end_matches('/'), below)))
    }

    /// Where a new project would be made, as a person reads it.
    pub fn new_target(&self) -> Option<String> {
        let name = self.fields.get(&Control::NewName).map(|field| field.value.trim().to_owned()).filter(|name| !name.is_empty())?;
        let all = self.section().and_then(|section| section.all.clone()).unwrap_or_default();
        let parent = self.fields.get(&Control::NewIn).map(|field| field.value.trim().to_owned()).filter(|typed| !typed.is_empty()).unwrap_or_else(|| all.place().to_owned());
        Some(format!("{}/{}", parent.trim_end_matches('/'), crate::projects::folder_name(&name)?))
    }

    /// What was sent of a field was done, and goes from it: what was typed
    /// in it since stays.
    fn sent(&mut self, control: Control, typed: &str) {
        if self.fields.get(&control).is_some_and(|field| field.value.trim() == typed) {
            self.fields.insert(control, TextField::default());
        }
    }

    /// Begins the clone the form says.
    fn clone_now(&mut self, waker: &Waker) {
        let typed = self.fields.get(&Control::Address).map(|field| field.value.trim().to_owned()).unwrap_or_default();
        if typed.is_empty() {
            self.refused = Some(("clone".into(), "Paste a repository’s address, or type owner/name.".into()));
            return;
        }
        let all = self.section().and_then(|section| section.all.clone()).unwrap_or_default();
        let parent = self.fields.get(&Control::CloneInto).map(|field| field.value.trim().to_owned()).filter(|typed| !typed.is_empty()).unwrap_or_else(|| all.place().to_owned());
        let mut args = vec!["clone".to_owned(), typed.clone(), parent];
        if self.adding.by_owner.unwrap_or(all.by_owner) {
            args.push("--by-owner".into());
        }
        self.on_way.insert(self.of("clone"));
        self.refused = None;
        self.ask(self.tab, Asked::Clone(typed), args, waker);
    }

    /// Clones again what failed, into the same folder.
    fn clone_again(&mut self, id: &str, waker: &Waker) {
        let Some(clone) = self.section().and_then(|section| section.clones.iter().find(|clone| clone.id == id)).cloned() else { return };
        self.fields.insert(Control::Address, TextField::new(clone.address.clone(), false));
        // The folder it went to, less what the address adds to it.
        let parent = crate::projects::address::read(&clone.address, crate::projects::address::Protocol::Https).ok().and_then(|address| {
            [true, false].into_iter().find_map(|by_owner| {
                let below = crate::projects::address::folder_below(&address, by_owner)?;
                let folder = std::path::Path::new(&clone.folder);
                folder.ends_with(&below).then(|| {
                    self.adding.by_owner = Some(by_owner);
                    folder.ancestors().nth(std::path::Path::new(&below).components().count()).map(|parent| parent.display().to_string())
                })?
            })
        });
        if let Some(parent) = parent {
            self.fields.insert(Control::CloneInto, TextField::new(parent, false));
        }
        // It stays until the new one began, as the folder it left may be
        // there still.
        self.clone_now(waker);
        if self.under_way("clone") {
            self.again = Some(clone);
        }
    }

    /// Makes the new project the form says.
    fn make_now(&mut self, waker: &Waker) {
        let name = self.fields.get(&Control::NewName).map(|field| field.value.trim().to_owned()).unwrap_or_default();
        if name.is_empty() {
            self.refused = Some(("make".into(), "Name the project first.".into()));
            return;
        }
        let all = self.section().and_then(|section| section.all.clone()).unwrap_or_default();
        let parent = self.fields.get(&Control::NewIn).map(|field| field.value.trim().to_owned()).filter(|typed| !typed.is_empty()).unwrap_or_else(|| all.place().to_owned());
        let mut args = vec!["new".to_owned(), name.clone(), parent, "--ignore".into(), self.adding.ignore.into()];
        if self.adding.github {
            args.push("--github".into());
            args.push(if self.adding.private { "private" } else { "public" }.into());
        }
        self.on_way.insert(self.of("make"));
        self.refused = None;
        self.adding.made = None;
        self.ask(self.tab, Asked::New(name), args, waker);
    }

    /// Whether the workspaces that can go of the computer of section `at`
    /// are what the page shows.
    fn cleans(&self, at: usize) -> bool {
        !self.gone && at == self.tab && matches!(self.chosen, Pick::Cleanup(_))
    }

    /// The ticked workspaces that can go: the id, the name and the key of
    /// each.
    fn chosen_to_go(&self) -> Vec<(String, String, String)> {
        let Some(Ok(cleanup)) = self.section().and_then(|section| section.cleanup.as_ref()) else { return vec![] };
        cleanup.items.iter().filter(|gone| self.ticks.contains(&gone.id) && !gone.key.is_empty()).map(|gone| (gone.id.clone(), gone.name.clone(), gone.key.clone())).collect()
    }

    /// The computer they are on, and their ids, where Delete would delete
    /// them now.
    pub fn ticked(&self) -> Option<(Connection, Vec<String>)> {
        let ids: Vec<String> = self.chosen_to_go().into_iter().map(|(id, ..)| id).collect();
        (!ids.is_empty() && self.deleting.is_none()).then_some((self.section()?.connection.clone(), ids))
    }

    /// What is written in their chats cannot be put aside: they stay.
    pub fn cannot_delete(&mut self, why: &str) {
        self.note = Some((format!("Nothing was deleted: what you wrote there and did not send cannot be kept. {why}"), Ink::Blocked));
    }

    /// Deletes the ticked workspaces, one after the other, each by the key
    /// of what it was found to hold: one that changed since is refused by
    /// its computer and stays. Something written in their chats was put
    /// `aside`, or nothing is.
    pub fn delete_ticked(&mut self, aside: bool, waker: &Waker) {
        let chosen = self.chosen_to_go();
        self.deleting = Some(Deleting { done: 0, all: chosen.len(), stayed: Vec::new(), aside });
        self.deleted.clear();
        self.note = None;
        let Some(connection) = self.section().map(|section| section.connection.clone()) else { return };
        let (tx, waker, at) = (self.tx.clone(), waker.clone(), self.tab);
        let _ = std::thread::Builder::new().name("projects-cleanup".into()).spawn(move || {
            for (id, name, key) in chosen {
                let said = super::projects::request(&connection, &["delete", &id, &key]);
                if tx.send(Answer { section: at, asked: Asked::Deleted(id, name), said }).is_err() {
                    return;
                }
                waker.wake();
            }
            if tx.send(Answer { section: at, asked: Asked::DeletedAll, said: Ok(String::new()) }).is_ok() {
                waker.wake();
            }
        });
    }

    /// Whether a project was pinned or archived since this was asked: the
    /// lists are read again.
    pub fn take_relist(&mut self) -> bool {
        std::mem::take(&mut self.relist)
    }

    /// The branch new work of the project shown starts from, in the
    /// repository in `folder`, as its menu chose it: empty for its default.
    pub fn set_start(&mut self, at: usize, folder: &str, branch: String, waker: &Waker) {
        let Some(whose) = self.whose(folder).filter(|_| at == self.tab) else { return };
        let saved = self.key_in("start", folder);
        self.change_of(Some(whose), "start", vec![branch], saved, waker);
    }

    /// What each project of a computer can always start with, as its list
    /// has it now.
    pub fn starts(&mut self, computer: &str, starts: Option<Vec<(String, String)>>) {
        if let Some(section) = self.sections.iter_mut().find(|section| section.computer == computer)
            && section.starts != starts
        {
            section.starts = starts;
        }
    }

    /// The list of a computer changed: its projects as it lists them now,
    /// with whether one can have several repositories there and the
    /// workspaces that have more than one. What the tab in front says of
    /// repositories that came to the project shown is asked for.
    pub fn listed(&mut self, computer: &str, projects: Vec<Listed>, several: bool, works: HashSet<String>, waker: &Waker) {
        let Some(at) = self.sections.iter().position(|section| section.computer == computer) else { return };
        let had = (at == self.tab).then(|| self.shown().map(|listed| listed.repositories.clone())).flatten();
        let section = &mut self.sections[at];
        section.unread = false;
        let could = std::mem::replace(&mut section.several, several);
        section.works = works;
        if section.projects != projects {
            section.projects = projects;
        }
        let has = (at == self.tab).then(|| self.shown().map(|listed| listed.repositories.clone())).flatten();
        if has.is_some() && (had != has || could != several) {
            self.fill(false);
            self.look_each(false, waker);
        }
    }

    /// Whether a field of it has the keyboard.
    pub fn typing(&self) -> bool {
        matches!(self.focus, Some(Spot::Field(_)))
    }

    /// Selects all of the field with the keys.
    pub fn select_all(&mut self) {
        if let Some(Spot::Field(control)) = self.focus
            && let Some(field) = self.field_of(control)
        {
            field.select_all();
        }
    }
}

/// What was kept, refused or is on its way, for a field.
/// A project's setup as `projects setup` answers it: none where it has
/// none (`{}`).
fn read_setup(body: &str) -> Option<(String, bool, String)> {
    let value = json::parse(body)?;
    let command = super::projects::text(&value, "command")?;
    let on = value.get("on").is_some_and(|v| matches!(v.kind, Kind::Bool) && body.get(v.start..v.end) == Some("true"));
    Some((command, on, super::projects::text(&value, "from").unwrap_or_default()))
}

/// A project's repositories as `projects repositories` answers them.
fn read_holds(body: &str) -> Option<Holds> {
    let value = super::projects::read(body)?;
    let all = super::projects::array(&value, "repositories")?;
    let all = all.iter().map(|one| Its { id: string(one, "id"), name: string(one, "name"), folder: string(one, "folder"), missing: flag(body, one, "missing") == Some(true) });
    let found = super::projects::array(&value, "found").unwrap_or_default().iter().filter_map(Value::as_str).map(str::to_owned).collect();
    Some(Holds { all: all.filter(|one| !one.id.is_empty()).collect(), found, unread: flag(body, &value, "unread") == Some(true) })
}

fn key_of(control: Control) -> String {
    format!("field:{}", control.word())
}

fn on_off(on: bool) -> String {
    if on { "on".into() } else { "off".into() }
}

/// What a repository's own Git settings run that a person allowed, as
/// `projects programs` tells it: nothing where it is not allowed now.
fn read_allowed(body: &str) -> Option<Vec<(String, String)>> {
    let root = json::parse(body)?;
    if !flag(body, &root, "allowed")? {
        return Some(Vec::new());
    }
    let Some(Value { kind: Kind::Array(list), .. }) = root.get("list") else { return None };
    let named = |item: &Value| {
        let key = item.get("key")?.as_str()?;
        Some(if flag(body, item, "hook").unwrap_or(false) { format!("hook {key}") } else { key.to_owned() })
    };
    Some(list.iter().filter_map(|item| Some((named(item)?, item.get("value")?.as_str()?.to_owned()))).collect())
}

/// Stop Allowing of a repository of the project shown: its computer forgets
/// every set of its settings a person allowed.
impl ProjectsPage {
    fn stop_allowing(&mut self, at: u16, waker: &Waker) {
        let Some(one) = self.nth_of(at).filter(|one| !one.id.is_empty()) else { return };
        let Some(whose) = self.whose(&one.folder) else { return };
        self.on_way.insert(self.of(&self.key_in("stop-allowing", &one.folder)));
        self.refused = None;
        self.ask(self.tab, Asked::Disallow(whose), words(&["forget-programs", &one.id]), waker);
    }
}

fn words(all: &[&str]) -> Vec<String> {
    all.iter().map(|word| (*word).to_owned()).collect()
}

fn flag(body: &str, value: &Value, key: &str) -> Option<bool> {
    value.get(key).filter(|v| matches!(v.kind, Kind::Bool)).map(|v| &body[v.start..v.end] == "true")
}

fn int(body: &str, value: &Value, key: &str) -> Option<i64> {
    value.get(key).filter(|v| matches!(v.kind, Kind::Number)).and_then(|v| body[v.start..v.end].parse().ok())
}

fn string(value: &Value, key: &str) -> String {
    super::projects::text(value, key).unwrap_or_default()
}

fn rule(body: &str, value: Option<&Value>) -> (Option<bool>, Option<u32>, Option<bool>) {
    let Some(value) = value else { return (None, None, None) };
    (flag(body, value, "merged"), int(body, value, "days").and_then(|days| u32::try_from(days).ok()), flag(body, value, "auto"))
}

fn read_all_in(body: &str, value: &Value) -> Option<All> {
    let all = value.get("all")?;
    let defaults = value.get("defaults")?;
    let (merged, days, auto) = rule(body, all.get("cleanup"));
    Some(All {
        projects: string(all, "projects"),
        by_owner: flag(body, all, "byOwner").unwrap_or(false),
        workspaces: string(all, "workspaces"),
        branch: all.get("branch").and_then(Value::as_str).map(str::to_owned),
        merged,
        days,
        auto,
        default_projects: string(defaults, "projects"),
        default_workspaces: string(defaults, "workspaces"),
        default_branch: string(defaults, "branch"),
        home: string(value, "home"),
        user: string(value, "user"),
        trouble: string(value, "trouble"),
    })
}

fn read_all(body: &str) -> Option<All> {
    read_all_in(body, &super::projects::read(body)?)
}

fn read_told(body: &str) -> Option<(Told, All)> {
    let value = super::projects::read(body)?;
    let all = read_all_in(body, &value)?;
    let shared = super::projects::array(&value, "shared").unwrap_or_default().iter().map(|v| (string(v, "path"), string(v, "how"))).filter(|(path, _)| !path.is_empty()).collect();
    let variables = super::projects::array(&value, "variables")
        .unwrap_or_default()
        .iter()
        .map(|v| (string(v, "name"), if flag(body, v, "hidden") == Some(true) { None } else { Some(string(v, "value")) }))
        .filter(|(name, _)| !name.is_empty())
        .collect();
    let (merged, days, auto) = rule(body, value.get("cleanup"));
    let told = Told {
        name: string(&value, "name"),
        color: string(&value, "color"),
        mark: string(&value, "mark"),
        workspaces: string(&value, "workspaces"),
        branch: value.get("branch").and_then(Value::as_str).map(str::to_owned),
        start: string(&value, "start"),
        shared,
        variables,
        merged,
        days,
        auto,
        hides: flag(body, &value, "hides") == Some(true),
        pinned: flag(body, &value, "pinned"),
        archived: flag(body, &value, "archived"),
        ports: flag(body, &value, "ports"),
    };
    Some((told, all))
}

fn read_about(body: &str) -> Option<About> {
    let value = super::projects::read(body)?;
    if flag(body, &value, "missing") == Some(true) {
        let copies = super::projects::array(&value, "copies").unwrap_or_default().iter().filter_map(Value::as_str).map(str::to_owned).collect();
        return Some(About { missing: true, found: value.get("found").and_then(Value::as_str).map(str::to_owned), moved: flag(body, &value, "moved") == Some(true), copies, ..About::default() });
    }
    let names = |key: &str| super::projects::array(&value, key).unwrap_or_default().iter().filter_map(Value::as_str).map(str::to_owned).collect::<Vec<_>>();
    let candidates = super::projects::array(&value, "candidates")
        .unwrap_or_default()
        .iter()
        .map(|v| (string(v, "path"), int(body, v, "bytes").and_then(|n| u64::try_from(n).ok()).unwrap_or(0), flag(body, v, "more").unwrap_or(false)))
        .filter(|(path, ..)| !path.is_empty())
        .collect();
    Some(About {
        missing: false,
        found: None,
        moved: false,
        copies: Vec::new(),
        shown: string(&value, "shown"),
        remote: string(&value, "remote"),
        default: string(&value, "default"),
        branches: names("branches"),
        candidates,
        cheap: string(&value, "copying") == "cheap",
        user: string(&value, "user"),
        workspaces_shown: string(&value, "workspacesShown"),
        gh: flag(body, &value, "gh").unwrap_or(false),
    })
}

fn read_cleanup(body: &str) -> Option<Cleanup> {
    let value = super::projects::read(body)?;
    let number = |v: &Value, key: &str| int(body, v, key).and_then(|n| u64::try_from(n).ok()).unwrap_or(0);
    let items = super::projects::array(&value, "workspaces")?
        .iter()
        .map(|v| Gone {
            id: string(v, "id"),
            name: string(v, "name"),
            root: string(v, "root"),
            folder: string(v, "folder"),
            branch: string(v, "branch"),
            merged: string(v, "merged"),
            touched: number(v, "touched"),
            bytes: number(v, "bytes"),
            more: flag(body, v, "more").unwrap_or(false),
            why: string(v, "why"),
            holds: string(v, "holds"),
            terminals: u32::try_from(number(v, "terminals")).unwrap_or(u32::MAX),
            safe: flag(body, v, "safe").unwrap_or(false),
            key: string(v, "key"),
            fate: string(v, "fate"),
            problem: string(v, "problem"),
            uncommitted: number(v, "uncommitted"),
            commits: number(v, "commits"),
            lost: number(v, "lost"),
        })
        .filter(|gone| !gone.id.is_empty())
        .collect();
    let last = value.get("last").filter(|v| matches!(v.kind, Kind::Object(_))).map(|v| (number(v, "at"), super::projects::array(v, "deleted").unwrap_or_default().iter().filter_map(Value::as_str).map(str::to_owned).collect()));
    Some(Cleanup { now: number(&value, "now"), items, last })
}

fn read_clone(body: &str, v: &Value) -> Option<Cloning> {
    let id = string(v, "id");
    if id.is_empty() {
        return None;
    }
    Some(Cloning {
        id,
        address: string(v, "address"),
        folder: string(v, "folder"),
        shown: string(v, "shown"),
        state: string(v, "state"),
        stage: string(v, "stage"),
        // Below 0 where git has not said how far it is.
        percent: int(body, v, "percent").unwrap_or(-1),
        detail: string(v, "detail"),
        said: string(v, "said"),
        left: flag(body, v, "left").unwrap_or(false),
    })
}

fn read_clones(body: &str) -> Option<Vec<Cloning>> {
    let value = super::projects::read(body)?;
    Some(super::projects::array(&value, "clones")?.iter().filter_map(|v| read_clone(body, v)).collect())
}

fn read_repositories(body: &str) -> Option<Vec<Repo>> {
    let value = super::projects::read(body)?;
    Some(
        super::projects::array(&value, "repositories")?
            .iter()
            .map(|v| Repo { name: string(v, "name"), private: flag(body, v, "private").unwrap_or(false), about: string(v, "about") })
            .filter(|repo| repo.name.contains('/'))
            .collect(),
    )
}

/// A size as a person reads it: 412 MB, 1.2 GB.
pub fn size(bytes: u64, more: bool) -> String {
    let more = if more { "over " } else { "" };
    let (value, unit) = match bytes {
        0..1_000 => return format!("{more}{bytes} bytes"),
        1_000..1_000_000 => (bytes as f64 / 1e3, "KB"),
        1_000_000..1_000_000_000 => (bytes as f64 / 1e6, "MB"),
        _ => (bytes as f64 / 1e9, "GB"),
    };
    if value < 10. { format!("{more}{value:.1} {unit}") } else { format!("{more}{value:.0} {unit}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_computer_tells_of_a_project_reads_back_with_its_hidden_values_unknown() {
        let body = r#"{"version":1,"root":"/w/orbit","name":"Orbit","color":"teal","mark":"","workspaces":"","branch":null,"start":"","shared":[{"path":"node_modules","how":"link"}],"variables":[{"name":"API_URL","value":"https://x.test"},{"name":"GITHUB_TOKEN","hidden":true}],"cleanup":{"days":7},"all":{"projects":"","byOwner":true,"workspaces":"~/wt","branch":"{user}/{name}","cleanup":{}},"defaults":{"projects":"~/Developer","workspaces":"~/Moonship Workspaces","branch":"ms/{name}","merged":true,"days":30,"auto":false}}"#;
        let (told, all) = read_told(body).unwrap();
        assert_eq!(told.variables, vec![("API_URL".into(), Some("https://x.test".into())), ("GITHUB_TOKEN".into(), None)]);
        assert_eq!((told.days, told.merged, told.branch), (Some(7), None, None));
        assert_eq!((all.place(), all.workspaces_place(), all.branch_pattern(), all.by_owner, all.merged()), ("~/Developer", "~/wt", "{user}/{name}", true, true));
        assert_eq!(size(412_300_000, false), "412 MB");
        assert_eq!(size(1_234_000_000, true), "over 1.2 GB");
    }
}

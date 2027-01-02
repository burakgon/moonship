//! New work: what is to be done, by whom, and where: in a project there is,
//! one that is still to be made, brought or added, or in none. What that is
//! is `new_work`'s; here it is asked on one page of the main area, whose
//! card has the words and who does it, and all but the words is filled in
//! already. Starting it is the window's work, so that the next one can be
//! written while the last is still being made.
use super::{
    agent_picker::Chosen,
    attached::{self, File},
    card::{Paint, tint},
    connection::Connection,
    conversations::{Conversation, Conversations},
    glyphs::Style,
    icons::Icon,
    new_tab::{Profile, Told},
    new_work::{
        Aim, Do, Fell, Kind, On, Want, coming_key,
        begin::{Begins, Unanswered},
        find::{Finder, Within},
        says::{self as sentence, Says},
        world::World,
    },
    picker::{Face, Item, Pick, Picker},
    projects::{self, Setup, Workspace},
    renderer::{Align, Mark},
    sidebar::{Bar, Rect},
    talk::{
        self,
        composer::{self, Composer, Menu},
        keyed,
        mentions::{self, Names},
        pictures::Pictures,
    },
    text_field::{TextField, visible},
    theme::Theme,
};
use crate::{
    agents::Agent,
    chat::js::J,
    models::{Choice, effort_label_of},
    review::workspaces::{self, Answer, Base, Call, DEFAULT, Issue, Project},
    usage::Problem,
};

mod asks;
mod card;
mod drafts;
pub use drafts::{Draft, Drafts, Drawer, Of};
use drafts::Set;
mod lead;
pub mod linked;
mod list;
mod options;
pub(crate) use options::is_pull_base;
mod others;
pub use others::{Adds, Among, Joins, Other, named};
mod page;
mod place;
pub use page::Room;
pub mod recent;
mod rows;
mod several;
mod turn;
pub(crate) use several::{named_beside, project_of, said_key, starts_from, takes_of};
pub use several::{Each, Takes};
mod under;
use several::{Kept, Several, Told as ToldOfEach};
use desktop::window::{self, Dropped, Event, Key, KeyKind, MouseKind, Pointer, View, Waker, modifiers};
use std::{
    cell::RefCell,
    collections::HashMap,
    fmt::Write as _,
    sync::mpsc,
    time::{Duration, Instant},
};

/// For how long the sentence is lit where more was asked for than there is.
const FLASH: Duration = Duration::from_millis(700);

const TOO_LONG: &str = "That is too long for a first message. Put it in a file and name the file here.";

/// The saved workspace a new one is made from: the project's own folder, or
/// the row it was asked for on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Source {
    pub id: String,
    /// The folder of its project.
    pub root: String,
    /// What the list calls its project.
    pub project: String,
    pub folder: String,
    pub branch: String,
    /// The project's own folder, where this is a checkout beside it: its
    /// row, the folder and the branch there.
    pub own: Option<(String, String, String)>,
    /// This is a checkout beside it, and the project's own folder is not in
    /// the list: there is no row to put work there by.
    pub beside: bool,
    pub git: bool,
    /// The profile the project's work starts with, as set for it or for
    /// all projects (empty for a Terminal only), and whether its work goes
    /// to its own folder: none where nothing says.
    pub started: Option<String>,
    pub in_folder: Option<bool>,
    /// Where it was said its work always goes: its own folder, or a new
    /// branch (the tick "Make This the Default").
    pub always: Option<bool>,
    /// The repositories of its project, where its computer tells them: none
    /// where the folder is all there is.
    pub each: Vec<Each>,
}

impl Source {
    pub fn of(ws: &Workspace, bar: &Bar) -> Self {
        let last = bar.projects.last_start.as_ref();
        let in_folder = last.map_or_else(|| super::new_tab::defaults().1, |last| last.in_folder(&ws.root));
        let root = &ws.root;
        let linked = ws.linked();
        let own = bar.projects.own_folder(root).filter(|_| linked);
        let main = bar.projects.main(root).unwrap_or(ws);
        Self {
            id: ws.id.clone(),
            root: root.clone(),
            project: bar.called(root, &ws.project),
            folder: ws.folder.clone(),
            branch: ws.branch.clone(),
            beside: linked && own.is_none(),
            own: own.map(|own| (own.id.clone(), own.folder.clone(), own.branch.clone())),
            git: ws.has_git(),
            each: Each::all(main, ws),
            started: last.and_then(|last| last.opens_on(&ws.root, &offered(bar).unwrap_or_default())),
            // One that keeps a single row for a folder cannot tell two
            // pieces of work in it apart: a branch, unless a person said.
            in_folder: in_folder.or((!bar.projects.named_workspaces).then_some(false)),
            always: last.and_then(|last| last.always_in_folder(&ws.root)),
        }
    }

    /// Whether this is a piece of work, not the project itself.
    fn linked(&self) -> bool {
        self.own.is_some() || self.beside
    }

    /// The one repository a folder without Git holds, where it holds one.
    fn only(&self) -> Option<&Each> {
        self.each.first().filter(|_| self.each.len() == 1)
    }

    /// The row of the project's own folder, that folder, and the branch
    /// there; this one's where that is not in the list.
    pub fn own(&self) -> (&str, &str, &str) {
        self.own.as_ref().map_or((&self.id, &self.folder, &self.branch), |(id, folder, branch)| (id, folder, branch))
    }

    /// Where its work goes until something else is chosen: the project's
    /// own folder, unless a person said a new branch or that folder is not
    /// in the list.
    fn place(&self) -> Place {
        if self.beside || self.in_folder == Some(false) { Place::Fresh } else { Place::Folder }
    }

    /// The profile its new work opens on, where it is one there still; a
    /// Terminal only, as well.
    fn profile(&self, profiles: &[Profile]) -> Option<String> {
        self.started.clone().filter(|id| id.is_empty() || profiles.iter().any(|profile| profile.id == *id))
    }
}

/// Where its work goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// A branch of its own, from the newest of the project's default branch.
    Fresh,
    /// One that goes on from what its source has committed.
    Here,
    /// One from another branch, by its name and what is said of it.
    From(String, String),
    /// No branch: the project's own files.
    Folder,
    /// One from a commit, by its whole hash and what is said of it: its
    /// short hash and subject (0.31).
    Commit(String, String),
    /// One from what a link was about, a branch or a pull request that is
    /// not among the project's branches: its computer fetches it.
    Wanted(Want),
    /// No branch either: the folder of a piece of work that is there
    /// already.
    Work(Work),
}

/// A piece of work whose folder more goes into: its row, what it is called,
/// and the branch and folder it has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Work {
    pub id: String,
    pub name: String,
    pub branch: String,
    pub folder: String,
    /// Its other repositories, each by its id there and the way to it from
    /// that folder.
    pub others: Vec<(String, String)>,
}

impl Work {
    pub fn of(ws: &Workspace) -> Self {
        let others = ws.repositories.iter().filter(|one| one.id != ws.id && !one.missing).map(|one| (one.id.clone(), one.at.clone()));
        Self { id: ws.id.clone(), name: ws.name.clone(), branch: ws.on().to_owned(), folder: ws.folder.clone(), others: others.collect() }
    }
}

impl Place {
    /// Whether a branch is made for it.
    pub fn branches(&self) -> bool {
        !matches!(self, Place::Folder | Place::Work(_))
    }

    /// The branch it stands for among those the computer lists. What is said
    /// of a branch changes when it moves: its name is enough if no other has
    /// it.
    pub fn find<'a>(&self, project: &'a Project) -> Option<&'a Base> {
        match self {
            Place::Fresh => project.usual(),
            Place::Here => project.bases.first(),
            _ => self.among(&project.bases),
        }
    }

    /// The same of a branch that was chosen by its name.
    fn among<'a>(&self, bases: &'a [Base]) -> Option<&'a Base> {
        let Place::From(name, detail) = self else { return None };
        let mut same = bases.iter().filter(|base| &base.name == name);
        let exact = same.clone().find(|base| &base.detail == detail);
        exact.or_else(|| same.next().filter(|_| same.next().is_none()))
    }
}

/// What is to be started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub source: Source,
    pub words: String,
    /// The program's name: none for the shell.
    pub agent: String,
    /// The profile it starts, where its computer has profiles: then the
    /// agent is that profile's, and the choice what this start says other
    /// than the profile, both or neither.
    pub profile: String,
    pub place: Place,
    /// Whether the agent gets the words as its first message. Otherwise
    /// they name the workspace.
    pub task: bool,
    /// Whether it opens as a chat, where the agent can be one.
    pub chat: bool,
    /// The model and effort the agent is told at its start.
    pub choice: Choice,
    /// The agent's default model, where the profile names one: the start
    /// says so, for itself alone.
    pub default: bool,
    /// The pictures and files that go with the words, by their paths here.
    pub files: Vec<String>,
    /// The keys that have a place in the words.
    pub keys: Vec<keyed::Key>,
    /// The workspace's name as written in the card of where the work
    /// goes, and its branch's whole name: empty and none where its
    /// computer names them (0.31).
    pub name: String,
    pub branch: Option<String>,
    /// The repositories a new branch is made in, where its project has
    /// several; and whether the start names them, which has the next new
    /// branch of the project made in the same ones.
    pub takes: Vec<Takes>,
    pub names_takes: bool,
    /// The task it has together with others, and who it is among them: none
    /// where one agent alone starts (0.52).
    pub among: Option<Among>,
    /// What it is in where that is no project of the list: made, brought or
    /// added first, or without a project. The source is nothing then.
    pub begins: Option<Box<Begins>>,
}

impl Order {
    /// The same in the project's own folder instead of on a branch of its
    /// own: none where that is no choice, or where several have one task.
    pub fn in_folder(&self) -> Option<Order> {
        let can = self.place.branches() && self.begins.is_none() && self.among.is_none() && !self.source.beside;
        can.then(|| Order { place: Place::Folder, branch: None, takes: vec![], names_takes: false, ..self.clone() })
    }

    /// One that says nothing yet, for a test.
    #[cfg(test)]
    pub fn none() -> Self {
        Self {
            source: Source::default(),
            words: String::new(),
            agent: String::new(),
            profile: String::new(),
            place: Place::Folder,
            task: false,
            chat: false,
            choice: Choice::default(),
            default: false,
            files: vec![],
            keys: vec![],
            name: String::new(),
            branch: None,
            takes: vec![],
            names_takes: false,
            among: None,
            begins: None,
        }
    }

    /// The order as its computer is given it where something is made or
    /// brought first: a press is told from another by it.
    pub fn text(&self) -> String {
        self.begins.as_ref().map(|begins| begins.what.order(Some(super::new_work::begin::start(self, &self.files, &[], ""))).text()).unwrap_or_default()
    }

    /// What its words are kept by, on a computer: those of a project by its
    /// folder.
    pub fn kept_by(&self, computer: &str) -> (String, String) {
        match &self.begins {
            Some(begins) => begins.aim.kept_by(),
            None => (computer.to_owned(), self.source.root.clone()),
        }
    }

    /// The folder it goes into, where that is there already: none for a new
    /// branch.
    pub fn folder(&self) -> &str {
        if let Some(begins) = &self.begins {
            return begins.folder_there();
        }
        match &self.place {
            Place::Folder => self.source.own().1,
            Place::Work(work) => &work.folder,
            _ => "",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Words,
    /// The switch of the three kinds; the first line, which opens the one
    /// list or takes the name of a new project; its computer; the folder
    /// above the one that is made; and what one can do beside the sentence.
    Kind(Kind),
    Project,
    Written,
    Computer,
    Way,
    Link(usize),
    Agent,
    /// One that starts beside it, by its number from 1 on, and the × of each,
    /// the page's own being 0: there are none of one alone.
    Other(usize),
    LessOne(usize),
    /// Chat | Terminal: as a chat, or not.
    Form(bool),
    Start,
    /// The two halves of where the work goes; without a project the home
    /// folder and another; and the × of the folder of a piece of work that is
    /// there already, which brings the two back.
    Folder,
    NewBranch,
    Home,
    Another,
    Clear,
    /// The folder a conversation has of its own, which becomes the project it
    /// goes on in, and an empty one; and the way back to it.
    Own,
    Empty,
    Cancel,
    /// The new branch's name, which opens the card of its details; and what
    /// is in that card: Branch Name, Start From, Name, "Edit in orbit’s
    /// Settings…", and the tick that makes a new branch the project's
    /// default.
    Details,
    Branch,
    From,
    Name,
    Settings,
    Default,
    /// In a project with several repositories, in the place of Start From:
    /// the tick of each, where each starts, and Add Repository….
    Tick(usize),
    FromOf(usize),
    AddRepository,
    /// The × of a file over the field, and the file, to look at.
    Unfile(usize),
    Filed(usize),
    /// The field's "+", for pictures and files.
    Plus,
    /// A conversation of the project to go on with, and the link to all of
    /// them; or a row of what else is under the card.
    Resume(usize),
    All,
    Under(usize),
}

/// What an item of its menus does.
#[derive(Clone, Debug)]
pub enum Change {
    Agent(String),
    /// A profile, by its id; the shell where empty.
    Profile(String),
    /// As a chat, or in a Terminal, for an agent that can be both.
    Form(bool),
    /// A model of the agent's list, or its own where empty; and a level of
    /// the model's effort.
    Model(String),
    Effort(String),
}

pub enum Outcome {
    Stay,
    Close,
    Start,
    /// The same behind the page, which stays for the next.
    StartBehind,
    /// What the window does for it: another computer, its own file window, a
    /// sign-in.
    Do(Do),
    /// It opens as a chat from now, or in a Terminal.
    Form(bool),
    /// The project's page in Settings, for its setup (0.31).
    Settings,
    /// Where the project's work goes from now: its own folder, or a new
    /// branch; or as is said for all projects again.
    Always(Option<bool>),
    Menu(Part, Rect),
    /// The pictures and files to go with the words are to be chosen, and
    /// folders to be named in them where the work is on this computer; and one of
    /// those there is to be looked at.
    Files,
    Look(String),
    /// A conversation goes on instead, or all of them are to be looked
    /// through.
    Resume(Conversation),
    Conversations,
}

enum Known {
    /// A folder without Git has no branches.
    Nothing,
    /// What comes of it: the branches, with what is told of each of several
    /// repositories, or what is known instead.
    Reading(mpsc::Receiver<Result<(Project, Option<ToldOfEach>), Known>>),
    Read(Project),
    Failed(Issue),
    /// Not read either, in the computer's own words.
    Refused(String),
}

pub struct NewWorkspace {
    pub connection: Connection,
    /// What it is for: one of the three kinds, on which computer, and what
    /// that stands on.
    pub aim: Aim,
    /// That project, where it is one of the list of its computer.
    pub source: Option<Source>,
    /// What computers answered about what it is for, and what they are asked.
    asked: sentence::Asked,
    asks: asks::Asks,
    /// The one list, or the menu of the folder's way, while one of them is
    /// open: how far its rows are scrolled, what the lit one leads to, and
    /// where the keys were before.
    finder: Option<Finder>,
    way: Option<list::Way>,
    list_scrolled: f64,
    over_lit: Option<Do>,
    before_over: Part,
    /// Since when the sentence is lit.
    flash: Option<Instant>,
    /// What was pressed without words and is not there yet, as the button
    /// says it: "Creating…".
    begun: Option<&'static str>,
    /// The last press that no answer came to.
    unanswered: Unanswered,
    /// Who was chosen by hand, a profile and its agent: on another computer
    /// it is the same one, or another of that agent. The agent where that
    /// one has none of it.
    hand: Option<(String, String)>,
    lacks: Option<String>,
    /// How its project's work was to begin, while another kind of start
    /// shows: it is so again once that project is back.
    aside: Option<(String, Set)>,
    /// Its project was in the list since it was chosen: gone from it, it
    /// was forgotten.
    listed: bool,
    /// Its computer had no project to stand on: the first that comes is taken.
    none_yet: bool,
    /// What was written for it may be kept by these too, from before it was
    /// what it is now.
    pub was: Vec<Of>,
    /// The profile whose sign-in a Return here opened, as it was signed out.
    signing: Option<String>,
    /// The chat's own composer: the words, and the pictures and files that
    /// go with them.
    pub composer: Composer,
    agent: String,
    place: Place,
    /// The programs of this computer that take a first message, and whether
    /// its Moonship can pass one on.
    agents: Vec<String>,
    /// Where the computer has profiles, those of such programs: the one
    /// chosen, none for the shell, and the model and effort it starts with,
    /// which begin at the profile's own.
    profiles: Option<Vec<Profile>>,
    profile: String,
    /// The computer tells what new work there starts with: another project
    /// chosen on the page comes with its own.
    notes_starts: bool,
    /// A profile was chosen on this page by hand: another project chosen
    /// keeps it.
    by_hand: bool,
    /// The model and effort it starts with this time, and whether they stay
    /// though its profile is set up anew: that was done from here.
    choice: Choice,
    choice_held: bool,
    /// Those that start beside it, the task an order was one of that came
    /// back, where the work was to go before each needed a branch, and which
    /// of them the picker of agents is open for.
    others: Vec<Other>,
    joins: Option<Joins>,
    before_others: Option<Place>,
    picks: Option<usize>,
    tasks: bool,
    /// The agents that can be a chat on this computer, whether the one
    /// chosen opens as one, and whether that was chosen on this page.
    chat_agents: Vec<String>,
    chat: bool,
    form_chosen: bool,
    /// How agents open where nothing is chosen.
    usual_chat: bool,
    /// Whether the computer tells work in one folder apart, and which
    /// branch the project starts from.
    names: bool,
    known: Known,
    /// How many files of the project's own folder are not committed, as its
    /// computer told, and what was asked of it; and whether somebody was at
    /// work there when last looked at: then it is asked again after.
    changed: Option<usize>,
    counting: Option<mpsc::Receiver<Result<String, String>>>,
    busy: bool,
    /// Whether the computer did not answer when last looked at.
    lost: bool,
    branches: Option<Picker>,
    /// What became of the last try, and whether that failed or can be put
    /// right on the page.
    says: Option<(String, bool)>,
    /// What is said of what was written before, and whether something is
    /// wrong with it.
    kept_note: Option<(String, bool)>,
    /// What is said of a link that filled this in, until its words are gone.
    linked: Vec<String>,
    hover: Option<Part>,
    held: Option<Part>,
    focus: Part,
    /// Whether the computer tells an agent a model at its start.
    models: bool,
    /// Whether the computer runs a project's setup in a new workspace, and
    /// each project's as it was told; what is shown of this one, and what
    /// the computer said of it last, to go back to where a change fails.
    setups: bool,
    /// The computer takes files for its Terminals from this one.
    uploads: bool,
    /// Its computer takes keys apart from the words.
    start_keys: bool,
    known_setups: HashMap<String, Setup>,
    setup: Option<Setup>,
    /// What was asked of the computer about it: since 0.31 the page only
    /// reads it, and its project's page in Settings changes it.
    asking: Option<mpsc::Receiver<Result<String, String>>>,
    /// Its project's page was opened from here: the setup is read again
    /// once the page has the keys back.
    stale_setup: bool,
    waker: Option<Waker>,
    /// The card of the new branch's details is open, and what is written in
    /// its two fields: empty follows what the page makes of the words.
    options: bool,
    name: TextField,
    branch_name: TextField,
    /// What the project's settings say of names, and the lists Start From
    /// offers, as its computer told them, of the project they were asked of.
    rules: options::Asked<options::Rules>,
    rules_anew: options::Asked<options::Rules>,
    lists: options::Lists,
    /// Where a branch would start, kept while the work goes into a folder
    /// that is there.
    kept_from: Place,
    /// Where it went before its page was opened for a piece of work, whose
    /// folder it goes to by itself.
    before_work: Option<Place>,
    /// The repositories of a project that has several; what was chosen of
    /// them before they were read; and how far their rows are scrolled, in
    /// points, where there are more than the card shows.
    several: Option<Several>,
    kept_each: Kept,
    rows_scrolled: f64,
    /// The way in new work to the one repository of a folder without Git.
    only_at: String,
    /// The setups of its repositories, asked for by their folders.
    asking_each: Option<Asking<Vec<String>, Vec<Said>>>,
    /// The thumbnails of the pictures that go with the words.
    pictures: RefCell<Pictures>,
    /// The files "@" names: of the project and the branch it starts from,
    /// or the folder, by their keys; and those asked for.
    named: Option<(Naming, Files)>,
    naming: Option<Asking<Naming, Files>>,
    /// The names after "@" in the words that were files of where the work
    /// was to go: where it goes now one may be none.
    knows: Vec<String>,
    /// The conversations of its computer, asked for as the page opens.
    recent: Conversations,
    /// How far the page is scrolled, in points, where it is higher than
    /// the window.
    scrolled: f64,
}

/// What the agent chip says of a program: the shell as the picker names
/// it.
fn shell_or(program: &str) -> &str {
    if program.is_empty() { "Terminal Only" } else { title(program) }
}

/// What a program is called.
pub fn title(program: &str) -> &str {
    match agent_title(program) {
        Some(title) => title,
        None if program.is_empty() => "Terminal",
        None => program,
    }
}

/// What an agent Moonship knows is called, by its program or its own word.
pub fn agent_title(name: &str) -> Option<&'static str> {
    match Agent::named(name) {
        Some(agent) => Some(agent.title()),
        None => [crate::directory::ANTIGRAVITY, crate::antigravity::APP].contains(&name).then_some("Antigravity"),
    }
}

/// The profiles the page offers: those whose agent takes first words on
/// that computer. None where it has none to tell of.
fn offered(bar: &Bar) -> Option<Vec<Profile>> {
    let takes = |profile: &&Profile| bar.projects.task_agents.iter().any(|name| name == profile.agent.name());
    Some(bar.projects.profiles.as_ref()?.iter().filter(takes).cloned().collect())
}

/// What "@" names files of, the folder its agent starts in first: each by
/// its id, the key of a branch of it, or "" for what is there now, and the
/// way to it from there, "" for that folder itself.
type Naming = Vec<(String, String, String)>;
type Files = Result<std::sync::Arc<Vec<String>>, String>;

/// What a computer answers, in its words, and what was asked of it with
/// what that is about.
type Said = Result<String, String>;
type Asking<About, Answers> = (About, mpsc::Receiver<Answers>);

impl NewWorkspace {
    /// It is in another window now, as it was.
    pub fn moved(&mut self, view: View) {
        self.waker = Some(view.waker());
        (self.hover, self.held) = (None, None);
    }

    /// Opens it for what a start is for; the project where that is one of
    /// its computer's list, and `here` where it goes on from the branch of the
    /// row it was asked for on.
    pub fn open(view: View, world: &World<'_>, aim: Aim, source: Option<Source>, here: bool, mut draft: Draft) -> Self {
        let bar = world.bar(&aim.at);
        let connection = world.find(&aim.at).map_or_else(Connection::default, |there| there.route.clone());
        let agents = bar.projects.task_agents.clone();
        let profiles = offered(bar);
        let agent = connection
            .last_program()
            .filter(|name| name.is_empty() || agents.contains(name))
            .or_else(|| agents.first().cloned())
            .unwrap_or_default();
        let started = bar.projects.last_start.as_ref();
        let profile = profiles
            .as_ref()
            .and_then(|profiles| {
                match started {
                    // What new work in the project opens on.
                    Some(last) => last.opens_on(source.as_ref().map_or("", |source| &source.root), profiles),
                    // A computer that tells none of it: the one chosen on
                    // this page last, else the first.
                    None => {
                        let known = |id: &String| id.is_empty() || profiles.iter().any(|profile| profile.id == *id);
                        connection.last_program().filter(known).or_else(|| profiles.first().map(|profile| profile.id.clone()))
                    }
                }
            })
            .unwrap_or_default();
        let known_setups: HashMap<_, _> = bar.projects.mains().filter_map(|ws| Some((ws.root.clone(), ws.setup.clone()?))).collect();
        let setup = source.as_ref().and_then(|source| known_setups.get(&source.root).cloned());
        let connection_of_recent = connection.clone();
        let (was, none_yet) = (aim.kept_before(world), world.at_hand(&aim.at, false).is_none());
        let mut card = Self {
            lost: connection.disconnected(),
            connection,
            place: if here { Place::Here } else { source.as_ref().map_or(Place::Fresh, Source::place) },
            aim,
            source,
            asked: sentence::Asked::default(),
            asks: asks::Asks::default(),
            finder: None,
            way: None,
            list_scrolled: 0.,
            over_lit: None,
            before_over: Part::Words,
            flash: None,
            begun: None,
            unanswered: Unanswered::default(),
            hand: None,
            lacks: None,
            aside: None,
            listed: false,
            none_yet,
            was,
            signing: None,
            composer: Composer::new(None),
            agent,
            agents,
            profiles,
            profile: String::new(),
            notes_starts: started.is_some(),
            by_hand: false,
            choice: Choice::default(),
            choice_held: false,
            others: vec![],
            joins: None,
            before_others: None,
            picks: None,
            tasks: bar.projects.tasks,
            chat_agents: bar.projects.chat_agents.clone(),
            chat: false,
            form_chosen: false,
            usual_chat: false,
            names: bar.projects.named_workspaces,
            known: Known::Nothing,
            changed: None,
            counting: None,
            busy: false,
            branches: None,
            says: None,
            kept_note: None,
            linked: Vec::new(),
            hover: None,
            held: None,
            focus: Part::Words,
            setups: bar.projects.setups,
            uploads: bar.projects.uploads,
            start_keys: bar.projects.start_keys,
            models: bar.projects.agent_models,
            known_setups,
            setup,
            asking: None,
            stale_setup: false,
            waker: Some(view.waker()),
            options: false,
            name: TextField::default(),
            branch_name: TextField::default(),
            rules: options::Asked::Not,
            rules_anew: options::Asked::Not,
            lists: options::Lists::default(),
            kept_from: Place::Fresh,
            before_work: None,
            several: None,
            kept_each: Kept::default(),
            rows_scrolled: 0.,
            only_at: String::new(),
            asking_each: None,
            pictures: RefCell::default(),
            named: None,
            naming: None,
            knows: vec![],
            recent: {
                let waker = view.waker();
                Conversations::new(connection_of_recent, !bar.projects.ready || bar.projects.conversations, move || waker.wake())
            },
            scrolled: 0.,
        };
        if card.place.branches() {
            card.kept_from = card.place.clone();
        }
        card.read(view);
        card.read_setup();
        card.read_rules();
        // Asked for as the card opens, once in the window's life: the menu
        // has them once they are there, and nothing waits for them.
        if card.models {
            card.connection.ask_models(&card.agents, &view.waker());
        }
        if let Some(profiles) = &card.profiles {
            // One read as signed out is read anew: it may be signed in since.
            let (out, read): (Vec<String>, Vec<String>) =
                profiles.iter().map(|profile| profile.id.clone()).partition(|id| matches!(card.connection.reading(id), Some(Told::Problem(Problem::SignedOut))));
            card.connection.ask_usage(&out, &view.waker(), true);
            card.connection.ask_usage(&read, &view.waker(), false);
            card.take_profile(profile);
        }
        // Asked for from what is in front, it goes on from there.
        if here {
            draft.set.place = None;
        }
        card.go_on(draft);
        card.take_want();
        card.focus = card.first_part();
        card
    }

    /// Where the keys are as it opens: in the words, or in the name of a new
    /// project that has none yet.
    fn first_part(&self) -> Part {
        match &self.aim.turn {
            Some(turn) if turn.neither() => Part::Own,
            _ if self.aim.kind == Kind::New && self.aim.own().is_none() && self.aim.name.value.trim().is_empty() => Part::Written,
            // A conversation that goes on has no words: they rest there all
            // the same, and Return is the button's.
            _ => Part::Words,
        }
    }

    /// The page goes to what it stands on now: that computer's agents, and
    /// the project where it is one of its list. Who was chosen by hand stays,
    /// and so does all that was written.
    pub fn follow_aim(&mut self, view: View, world: &World<'_>) {
        self.was = self.aim.kept_before(world);
        let bar = world.bar(&self.aim.at);
        let root = match (self.aim.kind, &self.aim.on) {
            (Kind::Existing, On::Project(root)) => Some(root.clone()),
            _ => None,
        };
        let source = |root: &str| bar.projects.main(root).map(|ws| Source::of(ws, bar));
        if let Some(there) = world.find(&self.aim.at)
            && !self.connection.leads_as(&there.route)
        {
            self.go_over(view, world, root.as_deref().and_then(source));
        } else if self.source.as_ref().map(|source| &source.root) != root.as_ref() {
            match root.as_deref().and_then(source) {
                Some(source) => self.take_source(view, source),
                // Its list is read again: what stands there stays till then.
                None if root.is_some() && !bar.projects.ready => {}
                None => self.leave_source(),
            }
        }
        self.take_want();
        self.keep_branch();
    }

    /// To another computer: a page there, with what was written on this one.
    fn go_over(&mut self, view: View, world: &World<'_>, source: Option<Source>) {
        self.set_aside();
        let bar = world.bar(&self.aim.at);
        let agents = &bar.projects.task_agents;
        let (mut profile, mut agent, mut lacks) = (None, None, None);
        match (&self.hand, offered(bar)) {
            (None, _) => {}
            // A Terminal only is on every one.
            (Some((_, own)), profiles) if own.is_empty() => match profiles {
                Some(_) => profile = Some(String::new()),
                None => agent = Some(String::new()),
            },
            (Some((id, own)), Some(profiles)) => {
                let of = |profile: &&Profile| profile.agent.name() == own;
                let found = profiles.iter().filter(of).find(|profile| profile.id == *id).or_else(|| profiles.iter().find(of));
                match found {
                    Some(found) => profile = Some(found.id.clone()),
                    None => lacks = Some(own.clone()),
                }
            }
            (Some((_, own)), None) if agents.contains(own) => agent = Some(own.clone()),
            (Some((_, own)), None) => lacks = Some(own.clone()),
        }
        // The branches and models there are others.
        let mut draft = self.draft();
        draft.profile = profile;
        let others = others::there(&self.others, &offered(bar).unwrap_or_default());
        draft.set = Set { name: std::mem::take(&mut draft.set.name), choice: draft.set.choice.take(), others, ..Set::default() };
        let mut next = Self::open(view, world, self.aim.clone(), source, false, draft).with_form(self.usual_chat);
        if let Some(agent) = agent {
            next.agent = agent;
        }
        (next.lacks, next.hand, next.aside, next.focus) = (lacks, self.hand.take(), self.aside.take(), self.focus);
        std::mem::swap(&mut next.composer, &mut self.composer);
        std::mem::swap(&mut next.asked, &mut self.asked);
        std::mem::swap(&mut next.unanswered, &mut self.unanswered);
        (next.kept_note, next.scrolled, next.before_over) = (self.kept_note.take(), self.scrolled, self.before_over);
        next.linked = std::mem::take(&mut self.linked);
        *self = next;
    }

    /// How the work of its project was to begin is kept for as long as
    /// something else shows.
    fn set_aside(&mut self) {
        if let Some(source) = &self.source {
            self.aside = Some((source.root.clone(), self.set_by_hand()));
        }
    }

    /// Its project is not what the page stands on any more.
    fn leave_source(&mut self) {
        self.set_aside();
        self.before_others = None;
        (self.source, self.listed, self.place, self.setup, self.known) = (None, false, Place::Folder, None, Known::Nothing);
        self.options = false;
        self.leave_project();
        self.forget_asked();
    }

    /// Stands on a project of the list from now.
    fn take_source(&mut self, view: View, source: Source) {
        self.set_aside();
        self.before_others = None;
        self.listed = false;
        self.setup = self.known_setups.get(&source.root).cloned();
        // What was asked of the last one is not this one's.
        self.forget_asked();
        // A choice of a folder or a branch was about the last one: the place
        // is this one's, and so is the profile, unless one was chosen here. A
        // new branch starts from this one's default until another is chosen.
        self.place = source.place();
        self.kept_from = Place::Fresh;
        self.options = false;
        self.leave_project();
        let before = self.aside.take_if(|(root, _)| *root == source.root);
        self.source = Some(source);
        if !self.by_hand && self.lacks.is_none() {
            self.take_projects();
        }
        if let Some((_, set)) = before {
            self.take_place(set.place);
        }
        self.read(view);
        self.asking = None;
        self.read_setup();
        self.read_rules();
    }

    /// Where a link led to its project, a new branch goes on from what that
    /// was about: from the branch where the project has it, else from what
    /// its computer fetches.
    fn take_want(&mut self) {
        let Some(want) = self.aim.want.clone().filter(|_| self.source.is_some()) else { return };
        let there = match &self.known {
            // Behind the branch of a link a folder in it may be named: the
            // longest that is there is meant.
            Known::Read(project) if want.pull.is_none() => crate::projects::branches_said(&want.branch).iter().find_map(|branch| {
                let names = [branch.clone(), format!("origin/{branch}")];
                names.iter().find_map(|name| project.bases.iter().find(|base| base.name == *name)).map(|base| Place::From(base.name.clone(), base.detail.clone()))
            }),
            _ => None,
        };
        let known = there.is_some();
        let place = there.unwrap_or(Place::Wanted(want));
        if self.kept_from != place {
            if self.place.branches() || !matches!(self.kept_from, Place::Wanted(_)) {
                self.place = place.clone();
            }
            self.kept_from = place;
        }
        if known {
            self.aim.want = None;
        }
    }

    /// What is written on it, and who was chosen for that by hand, as it is
    /// kept for its project.
    pub fn draft(&self) -> Draft {
        Draft {
            words: self.composer.text().to_owned(),
            files: self.paths(),
            keys: self.composer.keys_to_go(),
            profile: (self.by_hand && self.profiles.is_some()).then(|| self.profile.clone()),
            form: self.form_chosen(),
            set: self.set_by_hand(),
            aim: matches!((self.aim.kind, &self.aim.on), (Kind::Existing, On::Repository(_))).then(|| Box::new(self.aim.clone())),
        }
    }

    /// Who and where as they were chosen on it, for the next that is written
    /// there: neither what is written nor its names, nor the branch a link was
    /// about, which is brought for this one. One agent has the next, however
    /// many had this.
    pub fn chosen_on_it(&self) -> Draft {
        let Draft { profile, form, set: Set { choice, place, .. }, .. } = self.draft();
        let place = place.filter(|(_, place, kept)| ![place, kept].iter().any(|place| matches!(place, Place::Wanted(_))));
        Draft { profile, form, set: Set { choice, place, ..Set::default() }, ..Draft::default() }
    }

    /// The piece of work whose folder it goes into.
    pub fn work(&self) -> Option<&Work> {
        if let Place::Work(work) = &self.place { Some(work) } else { None }
    }

    fn set_by_hand(&self) -> Set {
        let choice = self.chosen_profile().filter(|profile| self.choice.model != profile.model || self.choice.effort != profile.effort);
        // Nobody chose the folder of the piece of work whose page this is, nor
        // the branch that several agents need.
        let place = if matches!(self.place, Place::Work(_)) { self.before_work.as_ref() } else { Some(self.before_others.as_ref().unwrap_or(&self.place)) };
        let place = self.source.as_ref().zip(place).filter(|(source, place)| {
            let usual = source.place();
            **place != usual || self.kept_from != Place::Fresh && self.kept_from != usual
        });
        Set {
            choice: choice.map(|profile| (profile.id.clone(), self.choice.clone())),
            place: place.map(|(source, place)| (source.folder.clone(), place.clone(), self.kept_from.clone())),
            name: self.name.value.clone(),
            branch: self.branch_name.value.clone(),
            others: self.others.clone(),
            joins: self.joins.clone(),
        }
    }

    /// Goes on with what was written for its project, in place of what is on
    /// it. Where nobody was chosen for that by hand, or one who is gone, the
    /// project's own starts; and so with the rest of what was chosen.
    pub fn go_on(&mut self, draft: Draft) {
        if let Some(aim) = &draft.aim {
            self.aim.again(aim);
        }
        // Who else had what stood there is that one's.
        self.others.clear();
        self.keep_branch();
        let files: Vec<File> = draft.files.iter().filter_map(|path| self.file_of(path)).collect();
        self.composer.clear();
        // Those of a start that came back say which one that was.
        let words = crate::chat::secrets::start::own(&draft.words);
        self.composer.set(&talk::placed::unnumbered(&words, files.iter().map(|file| file.name.as_str())));
        self.composer.files = files;
        self.composer.keys_again(draft.keys);
        self.composer.find_places();
        if std::mem::take(&mut self.by_hand) {
            self.take_projects();
        }
        if let Some(id) = draft.profile.filter(|id| self.profiles.as_ref().is_some_and(|profiles| id.is_empty() || profiles.iter().any(|profile| profile.id == *id))) {
            self.by_hand = true;
            self.take_profile(id);
            self.hand = Some((self.profile.clone(), self.agent.clone()));
        }
        (self.chat, self.form_chosen) = (draft.form.unwrap_or(self.usual_chat), draft.form.is_some());
        let Set { choice, place, name, branch, others, joins } = draft.set;
        if let Some((_, choice)) = choice.filter(|(profile, _)| *profile == self.profile) {
            self.choice = choice;
        }
        self.take_place(place);
        (self.name, self.branch_name) = (TextField::new(name, false), TextField::new(branch, false));
        (self.others, self.joins) = (others, joins);
        self.keep_branch();
    }

    /// Where its work was to go, as that was chosen by hand from a folder.
    fn take_place(&mut self, place: Option<(String, Place, Place)>) {
        if let Some((source, (from, place, kept_from))) = self.source.as_ref().zip(place) {
            // What goes on from where the person was does so from there
            // alone, and there may be no row to put work there by any more.
            let there = |place: &Place| match place {
                Place::Here => source.folder == from,
                Place::Folder => !source.beside,
                _ => true,
            };
            if there(&place) && there(&kept_from) {
                (self.place, self.kept_from) = (place, kept_from);
            }
        }
    }

    /// Chooses the profile its project's work starts with, where its
    /// computer tells one.
    fn take_projects(&mut self) {
        if self.notes_starts
            && let Some(id) = self.profiles.as_deref().zip(self.source.as_ref()).and_then(|(profiles, source)| source.profile(profiles))
        {
            self.take_profile(id);
        }
    }

    /// The profile chosen, where its computer read it as signed out: a
    /// start with it could only fail, and Return opens its sign-in instead.
    /// Of several the first that is. A computer that cannot tell it says
    /// nothing, and it starts as ever.
    pub fn signed_out(&self) -> Option<&Profile> {
        let others = self.others.iter().filter_map(|other| self.profile_of(&other.profile));
        self.chosen_profile().into_iter().chain(others).find(|profile| self.is_out(&profile.id))
    }

    /// A Return here opened the sign-in of the profile `id`: while it is
    /// read as signed out, the page says so.
    pub fn signing_in(mut self, id: Option<&str>) -> Self {
        self.signing = id.map(str::to_owned);
        self
    }

    /// Chooses a profile, or the shell: the agent is its, and what it starts
    /// with its own.
    fn take_profile(&mut self, id: String) {
        let Some(profiles) = &self.profiles else { return };
        let found = profiles.iter().find(|profile| profile.id == id);
        self.agent = found.map(|profile| profile.agent.name().to_owned()).unwrap_or_default();
        self.choice = found.map(|profile| Choice { model: profile.model.clone(), effort: profile.effort.clone(), ..Default::default() }).unwrap_or_default();
        self.profile = if found.is_some() { id } else { String::new() };
        self.choice_held = false;
    }

    /// The default of the profile `id` was set beside what is chosen here,
    /// which stays for this start whatever that one is now.
    pub fn hold_choice(&mut self, id: &str) {
        self.choice_held |= self.profile == id;
    }

    fn chosen_profile(&self) -> Option<&Profile> {
        self.profile_of(&self.profile)
    }

    /// Follows the agents its computer lists now, and their profiles.
    pub fn follow_agents(&mut self, projects: &projects::Projects) -> bool {
        if self.agents != projects.task_agents {
            self.agents.clone_from(&projects.task_agents);
        }
        if self.chat_agents != projects.chat_agents {
            self.chat_agents.clone_from(&projects.chat_agents);
        }
        self.follow_profiles(projects.profiles.as_deref())
    }

    /// Follows the profiles as its computer lists them now, `all`: the one
    /// chosen starts as it is set up now and the chip says so, unless
    /// another model or effort was chosen on this page. One that is gone
    /// stays as it was shown: Return says that it is gone. Whether what
    /// the chip says changed.
    pub fn follow_profiles(&mut self, all: Option<&[Profile]>) -> bool {
        let (Some(was), Some(all)) = (&self.profiles, all) else { return false };
        let agents = &self.agents;
        let listed = all.iter().filter(|profile| agents.iter().any(|name| name == profile.agent.name()));
        if was.iter().eq(listed.clone()) {
            return false;
        }
        let now: Vec<Profile> = listed.cloned().collect();
        let set_up = |profiles: &[Profile]| profiles.iter().find(|profile| profile.id == self.profile).map(|profile| (profile.model.clone(), profile.effort.clone()));
        let follows = match (set_up(was), set_up(&now)) {
            (Some(_), None) => return false,
            (Some(before), Some(since)) if !self.choice_held && before != since && before == (self.choice.model.clone(), self.choice.effort.clone()) => Some(since),
            _ => None,
        };
        let gone = |other: &Other| was.iter().any(|profile| profile.id == other.profile) && !now.iter().any(|profile| profile.id == other.profile);
        if self.others.iter().any(gone) {
            return false;
        }
        self.profiles = Some(now);
        // Its computer may say something else of one with other arguments.
        self.stale_setup = true;
        let Some((model, effort)) = follows else { return false };
        self.choice = Choice { model, effort, ..Default::default() };
        true
    }

    /// With what was asked for before, and why it came to nothing.
    pub fn again(view: View, world: &World<'_>, computer: &str, order: Order, says: String) -> Self {
        let pressed = order.begins.as_ref().map(|begins| (order.text(), begins.key.clone()));
        let (branch, joins) = others::came_back(&order);
        let set = Set { name: order.name, branch: branch.unwrap_or_default(), joins, ..Set::default() };
        let draft = Draft { words: order.words, files: order.files, keys: order.keys, set, ..Draft::default() };
        let (aim, source) = match order.begins {
            Some(begins) => (begins.aim, Some(order.source).filter(|source| !source.id.is_empty())),
            None => {
                let mut aim = Aim::at(computer);
                aim.project(computer, &order.source.root);
                (aim, Some(order.source))
            }
        };
        let mut card = Self::open(view, world, aim, source, false, draft);
        if let Some((text, key)) = pressed {
            card.unanswered.fell(text, &key, &says);
        }
        (card.agent, card.place) = (order.agent, order.place);
        card.says = (!says.is_empty()).then_some((says, true));
        if card.place.branches() {
            card.kept_from = card.place.clone();
        }
        if let Some(kept) = Kept::of(order.takes, order.names_takes) {
            card.kept_each = kept;
        }
        (card.chat, card.usual_chat) = (order.chat, order.chat);
        if card.profiles.is_some() {
            card.take_profile(order.profile);
            card.by_hand = true;
            card.hand = Some((card.profile.clone(), card.agent.clone()));
            // A model chosen, or Default where the profile names one: as
            // the person left it.
            if !order.choice.model.is_empty() || order.default {
                card.choice = order.choice;
            }
        }
        card
    }

    /// What stands in the way of a start, in the card.
    pub fn refused(&mut self, says: String) {
        self.says = Some((says, true));
        self.begun = None;
    }

    /// What was pressed without words is on its way: the button says so, and
    /// no other press counts meanwhile.
    pub fn begin(&mut self, says: &'static str) {
        (self.begun, self.says) = (Some(says), None);
    }

    /// What it waited for is there: its button does what it says again.
    pub fn go_ahead(&mut self) {
        self.begun = None;
    }

    /// What its button makes, brings or adds came to nothing, for `why`: the
    /// same once more has the same key where nobody knows.
    pub fn fell(&mut self, order: String, key: &str, why: String) {
        self.unanswered.fell(order, key, &why);
        self.refused(why);
    }

    /// That is there now, or on its way: the page stands on it.
    pub fn began(&mut self, begun: &crate::app::new_work::begin::Begun, what: &crate::app::new_work::begin::What) {
        self.begun = None;
        if begun.coming {
            self.aim.began(&begun.id);
        } else {
            self.aim.made(&begun.folder, begun.note(what));
        }
        if let Some(warning) = &begun.warning {
            self.says = Some((warning.clone(), false));
        }
        self.focus = Part::Words;
    }

    /// The key a press on its button has, for the order that says `text`.
    pub fn key_for(&mut self, text: &str) -> String {
        self.unanswered.key_for(text)
    }

    /// What its button makes, brings or adds, with nobody to start in it: the
    /// order for its computer.
    pub fn makes(&self, world: &World<'_>) -> Option<(crate::app::new_work::begin::What, J)> {
        let what = self.aim.begins(world, &self.asked)?;
        let order = what.order(None);
        Some((what, order))
    }

    /// What a server said where the page says that something failed.
    pub fn details(&self, world: &World<'_>) -> Option<String> {
        let failed = self.aim.failed.as_ref().map(|failed| failed.detail.clone());
        let said = || match &self.aim.on {
            On::Arriving(id) => world.find(&self.aim.at)?.arrives(id).map(|one| one.detail.clone()),
            _ => self.asked.look(&self.aim).map(|look| look.why.clone()),
        };
        failed.or_else(said).filter(|said| !said.trim().is_empty())
    }

    /// Who an order was given to, on the page that comes back with it.
    pub fn began_with(&mut self, ordered: &crate::app::new_work::begin::Ordered) {
        let chat = ordered.agent.starts_with("chat:");
        let word = |profile: &Profile, chat: bool| crate::app::new_tab::start_word(profile, chat);
        let of = self.profiles.iter().flatten().find(|profile| word(profile, true) == ordered.agent || word(profile, false) == ordered.agent).map(|profile| profile.id.clone());
        match of {
            Some(id) => {
                self.take_profile(id);
                if !ordered.model.is_empty() {
                    self.choice = Choice { model: ordered.model.clone(), effort: ordered.effort.clone(), ..Choice::default() };
                }
            }
            None if ordered.agent.is_empty() && self.profiles.is_some() => self.take_profile(String::new()),
            None => {}
        }
        self.by_hand = true;
        self.hand = Some((self.profile.clone(), self.agent.clone()));
        if !ordered.agent.is_empty() && self.can_chat() {
            self.chat = chat;
        }
    }

    /// Whether a press on its button starts somebody: without words it only
    /// makes, brings or adds.
    pub fn starts(&self) -> bool {
        self.aim.starts(&self.who())
    }

    /// What is to be said of what was written before, and whether something
    /// is wrong with it. Whether that is another than it was.
    pub fn tell_kept(&mut self, note: Option<(String, bool)>) -> bool {
        let other = self.kept_note != note;
        self.kept_note = note;
        other
    }

    /// Has what a link fills in: its words in place of those there, its agent
    /// and model where this computer has them. All else stays. `unknown` is
    /// the project it names, where there is none of that name.
    pub fn fill_in(&mut self, link: &linked::Linked, unknown: Option<&str>) {
        self.composer.set(&link.words);
        self.composer.find_places();
        self.linked = vec!["Filled in by a link. Read it before you start.".into()];
        match link.hidden {
            0 => {}
            1 => self.linked.push("1 hidden character was removed.".into()),
            n => self.linked.push(format!("{n} hidden characters were removed.")),
        }
        if let Some(name) = unknown {
            self.linked.push(format!("No project here is called “{}”.", visible(name)));
        }
        let Some(agent) = &link.agent else { return };
        let named = Agent::named(agent).map_or(agent.as_str(), |agent| agent.name());
        // The account that is chosen stays where it is one of that agent.
        let id = self.profiles.as_ref().map(|profiles| {
            let of = |profile: &&Profile| profile.agent.name() == named;
            profiles.iter().filter(of).find(|profile| profile.id == self.profile).or_else(|| profiles.iter().find(of)).map(|profile| profile.id.clone())
        });
        match id {
            Some(Some(id)) if id == self.profile => {}
            Some(Some(id)) => self.change(Change::Profile(id)),
            None if self.agents.iter().any(|one| one == named) => self.change(Change::Agent(named.to_owned())),
            _ => return self.linked.push(format!("“{}” is not set up here.", visible(agent))),
        }
        if let Some(model) = &link.model {
            self.change(Change::Model(model.clone()));
        }
    }

    /// Has these words under what is on it, the cursor behind them.
    pub fn add_under(&mut self, words: &str) {
        let there = self.composer.text().trim_end().to_owned();
        self.composer.set(&if there.is_empty() { words.to_owned() } else { format!("{there}\n\n{words}") });
        self.composer.find_places();
    }

    /// What is said of the link that filled this in.
    fn link_says(&self) -> Option<String> {
        (!self.linked.is_empty() && !self.composer.text().trim().is_empty()).then(|| self.linked.join(" "))
    }

    /// The link that fills in what is on it, without its files: none where
    /// there are no words, or too many.
    pub fn as_link(&self, world: &World<'_>) -> Option<String> {
        let chosen = self.chosen();
        let project = match (&self.aim.kind, &self.aim.on) {
            (Kind::Existing, On::Project(root)) => world.find(&self.aim.at).and_then(|there| there.name_of(root)),
            _ => None,
        };
        linked::made(self.composer.text(), &self.agent, &chosen.model, &project.unwrap_or_default())
    }

    /// The row of the list the page is of: the work whose folder was chosen
    /// on it, else its project's own folder; without a project that of what
    /// runs in its folder already. None where there is none.
    pub fn row(&self, bar: &Bar) -> Option<String> {
        if self.aim.kind == Kind::NoProject {
            let folder = if self.aim.folder.is_empty() { bar.home_there()? } else { self.aim.folder.clone() };
            return bar.projects.workspaces.iter().find(|ws| ws.temp && ws.folder == folder).map(|ws| ws.id.clone());
        }
        if let Place::Work(work) = &self.place {
            return Some(work.id.clone());
        }
        let source = self.source.as_ref()?;
        Some(bar.projects.main(&source.root).map_or(&source.id, |ws| &ws.id).clone())
    }

    /// With the folder of a piece of work that is there already as the
    /// place this goes to.
    pub fn with_work(mut self, work: Work) -> Self {
        let place = std::mem::replace(&mut self.place, Place::Work(work));
        self.before_work = Some(self.before_others.take().unwrap_or(place));
        self
    }

    /// Opening agents as chats, as the settings say, unless that was chosen
    /// on it.
    pub fn with_form(mut self, chat: bool) -> Self {
        self.usual_chat = chat;
        if !self.form_chosen {
            self.chat = chat;
        }
        self
    }

    /// Whether its agent opens as a chat, where that was chosen on it: how
    /// the next ones open too, once its work starts.
    pub fn form_chosen(&self) -> Option<bool> {
        self.form_chosen.then_some(self.chat)
    }

    /// Whether the agent chosen can be a chat here: only then does its
    /// menu offer the form.
    fn can_chat(&self) -> bool {
        !self.agent.is_empty() && self.chat_agents.contains(&self.agent)
    }

    /// How it opens, where its agent can be both, or one of several: as a
    /// chat or in a Terminal.
    pub fn form_shown(&self) -> Option<bool> {
        (self.can_chat() || self.others.iter().any(|other| self.chat_agents.contains(&other.agent))).then_some(self.chat)
    }

    /// What starts the page's own agent: `orders` has all that start.
    pub fn order(&self, world: &World<'_>) -> Order {
        // What its project has not is brought there first, and so is all that
        // is no project yet.
        let brings = !matches!((self.aim.kind, &self.aim.on), (Kind::Existing, On::Project(_))) || matches!(self.place, Place::Wanted(_));
        let begins = brings.then(|| self.aim.begins(world, &self.asked)).flatten();
        Order {
            begins: begins.map(|what| Box::new(Begins { what, key: String::new(), aim: self.aim.clone() })),
            source: self.source.clone().unwrap_or_default(),
            words: self.composer.words_to_go().trim().to_owned(),
            agent: self.agent.clone(),
            place: if self.branching() || !self.place.branches() { self.place.clone() } else { Place::Folder },
            task: self.takes_task() && (!self.composer.editor.field.value.trim().is_empty() || !self.composer.files.is_empty()),
            chat: self.chat && self.can_chat(),
            profile: self.profile.clone(),
            choice: match self.chosen_profile() {
                // What differs from the profile's own, both or neither; or
                // what its computer may not have as its own yet.
                Some(profile) if profile.just_set || self.choice.model != profile.model || self.choice.effort != profile.effort => self.choice.clone(),
                Some(_) => Choice::default(),
                None if self.models && !self.agent.is_empty() && self.profiles.is_none() => self.connection.told(&self.agent),
                None => Choice::default(),
            },
            default: self.chosen_profile().is_some_and(|profile| self.choice.model.is_empty() && (profile.just_set || !profile.model.is_empty())),
            files: self.paths(),
            keys: self.composer.keys_to_go(),
            name: self.name_sent(),
            branch: self.branch_sent(),
            takes: self.several.as_ref().filter(|_| self.branch_there()).map(Several::takes).unwrap_or_default(),
            // A piece of work has the branch in its own repositories: only
            // ticks a person turned there are the project's from then on.
            names_takes: self.several.as_ref().is_some_and(|several| several.by_hand) || self.source.as_ref().is_some_and(|source| !source.linked()),
            among: None,
        }
    }

    /// What is chosen, as the agent picker is told it: the profile, or on
    /// a computer of before profiles the agent's name, none for the shell;
    /// the model and effort it starts with. A new workspace takes no
    /// arguments of its own.
    pub fn chosen(&self) -> Chosen {
        let choice = if self.profiles.is_some() { self.choice.clone() } else { self.connection.chosen(&self.agent) };
        let profile = if self.profiles.is_some() { &self.profile } else { &self.agent };
        Chosen {
            profile: Some(profile.clone()).filter(|said| !said.is_empty()),
            model: choice.model,
            effort: choice.effort,
        }
    }

    /// Takes what the picker chose, as the menu's choices were taken: what
    /// differs, the account first, then its model and effort. Of several it
    /// is for the one the picker was opened for.
    pub fn take(&mut self, chosen: &Chosen) {
        if let Some(n) = self.picks.filter(|n| *n > 0) {
            return self.take_other(n, chosen);
        }
        let before = self.chosen();
        let said = chosen.profile.clone().unwrap_or_default();
        if chosen.profile != before.profile {
            self.change(if self.profiles.is_some() { Change::Profile(said) } else { Change::Agent(said) });
        }
        if !self.agent.is_empty() {
            if chosen.model != self.chosen().model {
                self.change(Change::Model(chosen.model.clone()));
            }
            if chosen.effort != self.chosen().effort {
                self.change(Change::Effort(chosen.effort.clone()));
            }
        }
    }

    /// Where the files are, on this computer: the person's own.
    pub fn paths(&self) -> Vec<String> {
        self.composer.files.iter().map(|f| f.own().display().to_string()).collect()
    }

    /// The file at `path`, as it goes with the words.
    fn file_of(&self, path: &str) -> Option<File> {
        let mut file = File::of(path)?;
        file.begins_jpeg(self.waker.as_ref());
        Some(file)
    }

    /// Takes the JPEGs that were made meanwhile of pictures no model is shown
    /// as they are; whether there was one.
    fn poll_jpegs(&mut self) -> bool {
        let came: Vec<_> = self.composer.files.iter_mut().filter_map(File::takes_jpeg).collect();
        if let Some(why) = came.iter().find_map(|came| came.as_ref().err()) {
            self.says = Some((why.clone(), false));
        }
        !came.is_empty()
    }

    /// Takes pictures and files to go with the words, as a chat's composer
    /// takes them, each once and at its place where words stand. A folder
    /// does not go: it is named in them, where the work is on this computer.
    fn attach(&mut self, path: &str) {
        let Some(file) = File::of(path) else { return self.name_folder(path) };
        if let Some(at) = attached::again(&self.composer.files, &file) {
            if !self.composer.place_file_at(at) {
                self.says = Some((attached::goes_already(&self.composer.files[at]), false));
            }
            return;
        }
        match attached::admit(&self.composer.files, &file) {
            Ok(()) => {
                self.composer.files.extend(self.file_of(path));
                self.composer.place_file();
            }
            Err(why) => self.says = Some((why, false)),
        }
    }

    fn name_folder(&mut self, path: &str) {
        let name = std::path::Path::new(path).file_name().map_or_else(|| path.to_owned(), |name| name.to_string_lossy().into_owned());
        if !std::path::Path::new(path).is_dir() {
            self.says = Some((format!("{name} could not be read, and does not go with the words."), false));
        } else if self.connection.remote() {
            self.says = Some((format!("{name} is a folder of this computer: only files go with the words."), false));
        } else {
            self.write_on(&format!("{} ", talk::mentions::at(if path.len() > 1 { path.trim_end_matches('/') } else { path })));
        }
    }

    /// A folder of the computer the work is on, chosen there: it is named in
    /// the words.
    pub fn names(&mut self, path: &str) {
        self.focus = Part::Words;
        self.write_on(&format!("{} ", talk::mentions::at(if path.len() > 1 { path.trim_end_matches('/') } else { path })));
        self.composer.settle_places();
    }

    /// The line of "+" for that, by the computer where it is another one.
    pub fn names_folders(&self) -> String {
        if self.connection.remote() { format!("Add a Folder’s Path on {}…", self.connection.name()) } else { "Add a Folder’s Path…".to_owned() }
    }

    /// Whether the panel its "+" opens has folders too.
    pub fn takes_folders(&self) -> bool {
        !cfg!(target_os = "linux") && !self.connection.remote()
    }

    /// Takes what was chosen with its "+".
    pub fn attach_files(&mut self, paths: &[String]) {
        self.says = None;
        for path in paths {
            self.attach(path);
        }
    }

    /// The thumbnails of the pictures, as far as they are made.
    fn thumbs(&self, scale: f64) -> Vec<Option<u64>> {
        let Some(waker) = &self.waker else { return vec![None; self.composer.files.len()] };
        let side = (attached::THUMB * scale).round() as usize;
        let mut pictures = self.pictures.borrow_mut();
        self.composer.files.iter().map(|f| if f.picture() { pictures.want(waker, &crate::app::talk::pictures::Source::File(f.path.to_string_lossy().into_owned()), side, side, 6. * scale) } else { None }).collect()
    }

    /// The model chosen for the agent, with its effort, as its chip says
    /// it: none where it is as set in the agent.
    fn model_says(&self) -> Option<String> {
        if !self.models || self.agent.is_empty() {
            return None;
        }
        if self.profiles.is_some() {
            return self.model_of(&self.agent, &self.choice);
        }
        let chosen = self.connection.chosen(&self.agent);
        let model = self.connection.models(&self.agent)?.iter().find(|m| m.id == chosen.model)?.label.clone();
        Some(if chosen.effort.is_empty() { model } else { format!("{model} · {}", effort_label_of(&self.agent, &chosen.effort)) })
    }

    /// What an agent starts with, as its list calls it: the model and the
    /// effort, each empty where it is the agent's own.
    fn labels_of(&self, agent: &str, choice: &Choice) -> [String; 2] {
        let model = &choice.model;
        let model = self.connection.models(agent).and_then(|models| models.iter().find(|m| m.id == *model).map(|m| m.label.clone())).unwrap_or_else(|| model.clone());
        [model, if choice.effort.is_empty() { String::new() } else { effort_label_of(agent, &choice.effort) }]
    }

    /// The two in one, as a chip says them: none where both are the agent's
    /// own, or its computer tells an agent none.
    fn model_of(&self, agent: &str, choice: &Choice) -> Option<String> {
        let says = self.labels_of(agent, choice).into_iter().filter(|said| !said.is_empty()).collect::<Vec<_>>().join(" · ");
        Some(says).filter(|said| self.models && !said.is_empty())
    }

    fn takes_task(&self) -> bool {
        self.tasks && !self.agent.is_empty()
    }

    /// Whether there is a commit to start a branch from. While that is not
    /// known, a repository is taken to have one.
    fn branching(&self) -> bool {
        self.source.as_ref().is_some_and(|source| source.git)
            && self.several.as_ref().is_none_or(|several| several.stuck().is_none())
            && !matches!(&self.known, Known::Read(project) if project.bases.is_empty())
    }

    /// Asks the computer what the project's setup is now: its file may say
    /// something else since the list was read.
    fn read_setup(&mut self) {
        if !self.setups || self.asking.is_some() || self.asking_each.is_some() {
            return;
        }
        let Some(source) = &self.source else { return };
        // Of several repositories each has its own: they are asked for once
        // the card that says them is open.
        if !source.each.is_empty() {
            if self.options || source.only().is_some() {
                let folders: Vec<String> = source.each.iter().filter(|one| !one.missing).map(|one| one.folder.clone()).collect();
                let all = folders.iter().map(|folder| vec!["setup".to_owned(), folder.clone()]).collect();
                self.asking_each = self.asked(move |ask| Vec::into_iter(all).map(|args: Vec<String>| ask(&args)).collect()).map(|answers| (folders, answers));
            }
            return;
        }
        let root = source.root.clone();
        self.asking = self.ask(vec!["setup".to_owned(), root]);
    }

    /// Asks the project's computer `args` off the window's thread: the
    /// answer comes with a wake.
    fn ask(&self, args: Vec<String>) -> Option<mpsc::Receiver<Result<String, String>>> {
        self.asked(move |ask| ask(&args))
    }

    /// Asks the project's computer what `all` asks, off the window's thread:
    /// what comes of it comes with a wake.
    fn asked<T: Send + 'static>(&self, all: impl FnOnce(&dyn Fn(&[String]) -> Result<String, String>) -> T + Send + 'static) -> Option<mpsc::Receiver<T>> {
        let (tx, rx) = mpsc::channel();
        let (connection, waker) = (self.connection.clone(), self.waker.clone());
        let asking = std::thread::Builder::new().name("new-workspace".into()).spawn(move || {
            let ask = |args: &[String]| projects::request(&connection, &args.iter().map(String::as_str).collect::<Vec<_>>());
            if tx.send(all(&ask)).is_ok()
                && let Some(waker) = waker
            {
                waker.wake();
            }
        });
        asking.is_ok().then_some(rx)
    }

    /// What the computer answered about the setup.
    fn setup_told(&mut self, answer: Result<String, String>) {
        match answer {
            Ok(body) => {
                let state = Setup::of(&body);
                if let Some(root) = self.source.as_ref().map(|source| source.root.clone()) {
                    match &state {
                        Some(state) => self.known_setups.insert(root, state.clone()),
                        None => self.known_setups.remove(&root),
                    };
                }
                self.setup = state;
            }
            // An earlier Moonship: it runs nothing first.
            Err(reason) if reason == crate::projects::UNKNOWN => (self.setups, self.setup) = (false, None),
            Err(_) => {}
        }
    }

    /// Takes the computer's answer about the setup, or those about each
    /// repository's.
    fn poll_setup(&mut self) -> bool {
        if let Some((folders, answers)) = &self.asking_each {
            let answers = match answers.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(_) => vec![],
                Ok(answers) => answers,
            };
            for (folder, answer) in folders.iter().zip(answers) {
                // One that did not say is as it was known.
                let Ok(body) = answer else { continue };
                match Setup::of(&body) {
                    Some(setup) => self.known_setups.insert(folder.clone(), setup),
                    None => self.known_setups.remove(folder),
                };
            }
            self.asking_each = None;
            if let Some(only) = self.source.as_ref().and_then(Source::only) {
                self.setup = self.known_setups.get(&only.folder).cloned();
            }
            return true;
        }
        let Some(answer) = &self.asking else { return false };
        let answer = match answer.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(_) => Err("Cannot reach this computer.".to_owned()),
            Ok(answer) => answer,
        };
        self.asking = None;
        self.setup_told(answer);
        true
    }

    /// Whether the setup's line can be there: on a computer that runs one,
    /// for a new branch.
    fn setting_up(&self) -> bool {
        self.setups && self.branch_there()
    }

    /// The agents, with their models and efforts, as a press on their chip
    /// opens them. A conversation that goes on has its own.
    pub fn choose_agent(&mut self, world: &World<'_>, room: Room) -> Outcome {
        if self.turns().is_some() || self.over() {
            return Outcome::Stay;
        }
        self.held = None;
        Outcome::Menu(Part::Agent, self.form(world, room).card.rect)
    }

    /// How hard the agent thinks, a level `up` or down: of the model chosen,
    /// as the picker offers them. Where there is none, it is said under the
    /// card.
    pub fn step_effort(&mut self, up: bool) {
        if self.turns().is_some() || self.agent.is_empty() || !self.models {
            return;
        }
        let chosen = self.chosen();
        let model = self.connection.models(&self.agent).and_then(|models| models.iter().find(|m| m.id == chosen.model).cloned());
        let says = match model {
            None => "Choose a model first: its effort goes with it.".to_owned(),
            Some(model) if model.efforts.is_empty() => format!("{} has no levels of effort to choose.", model.label),
            Some(model) => {
                if let Some(level) = crate::models::stepped(&model.efforts, &chosen.effort, &model.default, up) {
                    self.change(Change::Effort(level));
                }
                return;
            }
        };
        self.says = Some((says, false));
    }

    /// ⌘E: a new branch chosen, with the card of its details open and the
    /// keys in its name; and put away again. Nothing where there are no
    /// branches, or the work goes into a folder of other work. Of what is no
    /// project of its computer yet the card has the name alone.
    pub fn turn_details(&mut self, world: &World<'_>, room: Room) {
        // What is no project of its computer yet says by its halves whether
        // it can have a branch.
        let fresh = self.source.is_none() && self.halves(world).iter().any(|half| half.part == Part::NewBranch);
        if self.branches.is_some() || self.over() || !self.branching() && !fresh || matches!(self.place, Place::Work(_)) || self.turns().is_some() {
            return;
        }
        if self.unfolded() {
            return self.close_options();
        }
        if fresh {
            self.aim.fresh = true;
        } else {
            self.choose(self.kept_from.clone());
        }
        self.open_options();
        self.keep_card_in_view(world, room);
    }

    /// Opens the card of the details, the keys in the branch's name, or in
    /// the work's where its computer names the branch itself: the menu of
    /// "@" gives way.
    fn open_options(&mut self) {
        self.options = true;
        self.composer.menu = None;
        self.focus = if self.branch_editable() { Part::Branch } else { Part::Name };
        self.read_setup();
    }

    /// Puts the card of the details away: the keys that were in it go back
    /// to the words.
    pub fn close_options(&mut self) {
        self.options = false;
        if matches!(self.focus, Part::Name | Part::Branch | Part::From | Part::Default | Part::Settings | Part::Tick(_) | Part::FromOf(_) | Part::AddRepository) {
            self.focus = Part::Words;
        }
    }

    /// The work goes to `place` from now, and the keys back to the words.
    fn choose(&mut self, place: Place) {
        // Another start than what a link was about.
        if place.branches() && !matches!(place, Place::Wanted(_)) {
            self.aim.want = None;
        }
        if place.branches() {
            self.kept_from = place.clone();
        } else {
            self.options = false;
        }
        self.place = place;
        self.keep_branch();
        self.says = None;
        self.composer.menu = None;
        self.focus = Part::Words;
    }

    /// Asks how many files of the project's own folder are not committed.
    /// Its computer reads the branches anew for that, and does only so many
    /// such things at once, a start being one of them: it is asked once the
    /// page has the branches, never beside their reading.
    fn count(&mut self) {
        if !matches!(self.known, Known::Read(_)) {
            return;
        }
        let Some(id) = self.source.as_ref().filter(|source| source.git && !source.beside).map(|source| source.own().0.to_owned()) else { return };
        self.counting = self.ask(vec!["bases".to_owned(), id]);
    }

    /// What is known of the folder of a project goes with it, and so does
    /// an answer that is on its way.
    fn leave_project(&mut self) {
        (self.changed, self.counting, self.busy) = (None, None, false);
    }

    fn poll_count(&mut self) -> bool {
        let Some(answer) = &self.counting else { return false };
        let changed = match answer.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            // An earlier Moonship does not say, nor one whose Git is slow.
            Err(_) | Ok(Err(_)) => None,
            Ok(Ok(body)) => J::parse(&body).and_then(|said| said.num("changed")).filter(|n| *n >= 0.).map(|n| n as usize),
        };
        self.counting = None;
        std::mem::replace(&mut self.changed, changed) != changed
    }

    fn read(&mut self, view: View) {
        self.known = Known::Nothing;
        let Some(source) = self.source.as_ref().filter(|source| source.git) else { return };
        let (tx, rx) = mpsc::channel();
        let (connection, waker) = (self.connection.clone(), view.waker());
        let (id, folder, names) = (source.id.clone(), source.folder.clone(), self.names);
        // What a project's repositories are told by tells each of them.
        let each = !source.each.is_empty();
        let reading = std::thread::Builder::new().name("branches".into()).spawn(move || {
            let told = if each {
                several::ask(&connection, &id).map_err(Known::Refused)
            } else {
                branches(&connection, &id, &folder, names).map(|project| (project, None)).map_err(Known::Failed)
            };
            if tx.send(told).is_ok() {
                waker.wake();
            }
        });
        self.known = if reading.is_ok() { Known::Reading(rx) } else { Known::Failed(Issue::Busy) };
    }

    /// Takes what the computer told of its branches. One that was lost is
    /// asked again once it is back. What the page stands on may be there by
    /// now, or may have come to nothing.
    pub fn wake(&mut self, view: View, world: &World<'_>) -> bool {
        let told = self.composer.found_elsewhere() | self.poll_setup() | self.poll_count() | self.pictures.get_mut().poll() | self.poll_named() | self.recent.poll() | self.poll_asked() | self.poll_jpegs() | self.tend_asks(world);
        let was = self.aim.trying;
        self.aim.trying &= world.find(&self.aim.at).is_some_and(|there| there.link != crate::app::new_work::world::Link::There);
        if was && !self.aim.trying {
            // It is there: what nobody could be asked is asked now.
            self.asks.anew();
        }
        let settled = self.aim.settle(world);
        self.follow_aim(view, world);
        self.look_for_names();
        self.keep_lit(world);
        let lit = self.flash.is_some_and(|since| since.elapsed() >= FLASH);
        if lit {
            self.flash = None;
        }
        let told = told | settled | lit | (was != self.aim.trying);
        let branches = self.wake_branches(view);
        if branches {
            self.take_want();
        }
        // The branch "@" names files of may be known only now.
        if branches && (self.composer.menu.is_some() || self.composer.searches()) {
            self.follow();
        }
        told | branches
    }

    /// What "@" names files of: the project, and the branch it starts
    /// from or "" for the folder as it is; none while the branch is not
    /// known. What starts from a commit has the files of the branch that is
    /// checked out, as nearly all of them are.
    fn naming_key(&self) -> Option<Naming> {
        let Some(source) = &self.source else {
            // A folder that is no project is asked about by its path; not the
            // home folder, which has everything of a person in it.
            let folder = match (self.aim.kind, &self.aim.on) {
                (Kind::Existing, On::Folder(folder)) => folder,
                (Kind::NoProject, _) => &self.aim.folder,
                _ => return None,
            };
            return (!folder.is_empty()).then(|| vec![(folder.clone(), String::new(), String::new())]);
        };
        let as_it_is = |id: &str, at: &str| (id.to_owned(), String::new(), at.to_owned());
        if let Place::Work(work) = &self.place {
            return Some(std::iter::once(as_it_is(&work.id, "")).chain(work.others.iter().map(|(id, at)| as_it_is(id, at))).collect());
        }
        if !self.branch_there() {
            let others = source.each.iter().filter(|one| one.folder != source.root && !one.missing);
            return Some(std::iter::once(as_it_is(source.own().0, "")).chain(others.map(|one| as_it_is(&one.id, &one.at))).collect());
        }
        if let Some(several) = &self.several {
            return several.named_from(&source.id);
        }
        let Known::Read(project) = &self.known else { return None };
        let base = if matches!(self.place, Place::Commit(..)) { Place::Here.find(project) } else { self.place.find(project) };
        let key = said_key(base?);
        Some(match source.only() {
            // What lies beside it goes along.
            Some(only) => vec![as_it_is(&source.id, ""), (only.asks.clone(), key, self.only_at.clone())],
            None => vec![(source.id.clone(), key, String::new())],
        })
    }

    /// The menu for what is written now: what an "@" names, its files asked
    /// for of the computer the first time. A "/" opens nothing here.
    fn follow(&mut self) {
        let Some((composer::Naming::File, at, query)) = self.composer.being_named() else {
            self.composer.menu = None;
            return;
        };
        let key = self.naming_key();
        let named = self.named.as_ref().filter(|(of, _)| Some(of) == key.as_ref()).map(|(_, files)| files.clone());
        let files = match &named {
            Some(Ok(files)) => Ok(files.as_slice()),
            // A computer before 0.19 names no files: no menu there.
            Some(Err(why)) if why == crate::projects::UNKNOWN => {
                self.composer.menu = None;
                return;
            }
            None if key.is_some() || matches!(self.known, Known::Reading(_)) => Err(Names::Coming),
            _ => Err(Names::Failed),
        };
        if named.is_none() && self.naming.as_ref().is_none_or(|(of, _)| Some(of) != key.as_ref())
            && let Some(key) = key
        {
            self.ask_named(key);
        }
        let names = files.err().unwrap_or_default();
        let Some(items) = self.composer.named_by_at(files, &query, &[]) else {
            self.composer.menu = None;
            return;
        };
        let chosen = self.composer.menu.as_ref().filter(|m| m.query == query).map_or(0, |m| m.chosen.min(items.len().saturating_sub(1)));
        self.composer.menu = Some(Menu { naming: composer::Naming::File, at, query, items, chosen, shows: composer::Shows::default(), names });
    }

    /// The names after "@" in the words are files of where the work goes:
    /// there they are looked for, and after a change of that again.
    fn look_for_names(&mut self) {
        if !self.composer.text().contains('@') {
            return;
        }
        // Paths of this computer are nothing where the work is on another.
        self.composer.elsewhere = if self.connection.remote() { None } else { self.composer.elsewhere.take().or_else(|| self.waker.as_ref().map(talk::elsewhere::Elsewhere::new)) };
        let Some(key) = self.naming_key() else { return self.composer.knows(None, "", None) };
        match self.named.as_ref().filter(|(of, _)| *of == key) {
            Some((_, Ok(files))) => {
                let known = names_in(self.composer.text()).filter(|name| files.iter().any(|file| file == name) && !self.knows.iter().any(|known| known == name));
                let known: Vec<String> = known.map(str::to_owned).collect();
                self.knows.extend(known);
            }
            None if self.naming.as_ref().is_none_or(|(of, _)| *of != key) && names_in(self.composer.text()).next().is_some() => self.ask_named(key.clone()),
            _ => {}
        }
        // The words show which of them are there.
        let there = self.named.as_ref().filter(|(of, _)| *of == key).and_then(|(_, files)| files.as_ref().ok());
        self.composer.knows(there.cloned().map(talk::pills::Paths::Of), "", None);
    }

    /// Those of them that are no files where it goes now: a project that is
    /// made has none yet, and of a repository on its way nobody knows.
    fn names_gone(&self) -> Vec<&str> {
        let known = names_in(self.composer.text()).filter(|name| self.knows.iter().any(|known| known == name));
        if self.aim.kind == Kind::New {
            return known.collect();
        }
        let key = self.naming_key();
        match self.named.as_ref().filter(|(of, _)| Some(of) == key.as_ref()) {
            Some((_, Ok(files))) => known.filter(|name| !files.iter().any(|file| file == name)).collect(),
            _ => vec![],
        }
    }

    fn ask_named(&mut self, key: Naming) {
        let (tx, rx) = mpsc::channel();
        let (connection, waker, all) = (self.connection.clone(), self.waker.clone(), key.clone());
        let read = move || {
            let mut files = Vec::new();
            for (n, (id, key, at)) in all.iter().enumerate() {
                let args = ["files", id, key];
                match projects::request(&connection, if key.is_empty() { &args[..2] } else { &args }) {
                    Ok(text) => files.extend(text.lines().filter(|line| !line.is_empty()).map(|path| if at.is_empty() { path.to_owned() } else { format!("{at}/{path}") })),
                    Err(why) if n == 0 => return Err(why),
                    // The others are named without one that cannot be read.
                    Err(_) => {}
                }
            }
            Ok(std::sync::Arc::new(mentions::with_folders(files)))
        };
        let asking = std::thread::Builder::new().name("files".into()).spawn(move || {
            if tx.send(read()).is_ok()
                && let Some(waker) = waker
            {
                waker.wake();
            }
        });
        if asking.is_ok() {
            self.naming = Some((key, rx));
        }
    }

    fn poll_named(&mut self) -> bool {
        let Some((key, answer)) = &self.naming else { return false };
        let answer = match answer.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(_) => Err("Cannot reach this computer.".to_owned()),
            Ok(answer) => answer,
        };
        self.named = Some((key.clone(), answer));
        self.naming = None;
        self.look_for_names();
        if self.composer.menu.is_some() || self.composer.searches() {
            self.follow();
        }
        true
    }

    /// Whether an "@" began in its words since that was asked last: what it
    /// names beside files is to be told then.
    pub fn asks_others(&mut self) -> bool {
        std::mem::take(&mut self.composer.asks_others)
    }

    /// What an "@" names beside files, for the computer the work goes to.
    pub fn knows_others(&mut self, others: std::rc::Rc<talk::others::Others>) {
        self.composer.knows_others(others);
        if self.composer.menu.is_some() || self.composer.searches() {
            self.follow();
        }
    }

    /// The computer the work goes to, and the folder of its project there.
    pub fn others_of(&self) -> (&str, Option<&str>) {
        (&self.aim.at, self.source.as_ref().map(|source| source.root.as_str()))
    }

    /// What the menu says where it names nothing.
    fn menu_none(&self) -> String {
        let key = self.naming_key();
        if self.source.is_none() && key.is_none() {
            return if self.aim.kind == Kind::NoProject { "The files of the home folder are not named here.".into() } else { "Files are named once they are there.".into() };
        }
        let of = if self.source.is_some() { "project" } else { "folder" };
        match self.named.as_ref().filter(|(of, _)| Some(of) == key.as_ref()) {
            // Its branches are not to be had, and so no files of one.
            None if key.is_none() && !matches!(self.known, Known::Reading(_)) => format!("The {of}’s files cannot be read."),
            None => format!("Reading the {of}’s files…"),
            Some((_, Err(_))) => format!("The {of}’s files cannot be read."),
            Some((_, Ok(_))) => format!("No file of the {of} has that name."),
        }
    }

    /// Puts the chosen name of the menu in place of what was written for
    /// it; whether there was one.
    fn accept(&mut self) -> bool {
        let Some(menu) = self.composer.menu.take() else { return false };
        let Some(puts) = menu.lit().map(|row| row.puts.clone()) else { return false };
        let f = &mut self.composer.editor.field;
        let cursor = f.cursor;
        f.set_cursor(menu.at, false);
        f.set_cursor(cursor, true);
        self.write(&puts);
        true
    }

    fn wake_branches(&mut self, view: View) -> bool {
        let lost = self.connection.disconnected();
        if std::mem::replace(&mut self.lost, lost) && !lost {
            if !matches!(self.known, Known::Read(_)) {
                self.read(view);
            }
            self.count();
            return true;
        }
        let Known::Reading(answer) = &self.known else { return false };
        self.known = match answer.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(_) => Known::Failed(Issue::Offline),
            Ok(Ok((project, told))) => {
                let counted = told.as_ref().is_some_and(|told| told.changed.is_some());
                self.take_told(&project, told);
                self.known = Known::Read(project);
                // What is not committed there came along.
                if !counted {
                    self.count();
                }
                return true;
            }
            Ok(Err(known)) => known,
        };
        true
    }

    /// What was told of each repository, where there are several: ticks and
    /// starting points a person chose stay.
    fn take_told(&mut self, project: &Project, told: Option<ToldOfEach>) {
        let kept = self.several.take().map_or_else(|| std::mem::take(&mut self.kept_each), |several| several.kept());
        let (Some(source), Some(told)) = (&self.source, told) else { return };
        self.changed = told.changed.or(self.changed);
        self.only_at = told.only_at();
        self.several = Several::of(told, project, source, self.kept_from == Place::Here, &kept);
        // Another repository came to the one there was: what that was to
        // start from holds for it.
        if matches!(self.kept_from, Place::From(..) | Place::Commit(..))
            && let Some(own) = self.several.as_mut().and_then(|several| several.ones.iter_mut().find(|one| one.own))
        {
            own.place = std::mem::replace(&mut self.kept_from, Place::Fresh);
            if self.place.branches() {
                self.place = Place::Fresh;
            }
        }
    }

    fn base(&self) -> Option<&Base> {
        match &self.known {
            Known::Read(project) => self.place.find(project),
            _ => None,
        }
    }

    /// What its source has checked out, as its computer told when the card
    /// read the branches: the list may still say what it was before. Nothing
    /// where nothing is committed.
    fn here(&self) -> &str {
        match &self.known {
            Known::Read(project) => Place::Here.find(project).map_or("", said),
            _ => self.source.as_ref().map_or("", |source| &source.branch),
        }
    }

    /// What there is to say of who starts and how, once nothing is missing of
    /// what it is for: what stands in the way first.
    fn note(&self, bar: &Bar) -> Option<Says> {
        let written = !self.composer.text().trim().is_empty() || !self.composer.files.is_empty();
        if let Some(out) = self.signed_out().filter(|_| self.starts()) {
            // The chip names it; the words wait on the page for it.
            if self.signing.as_ref() == Some(&out.id) {
                return Some(Says::warns(format!("Finish the sign-in in its Terminal, then press {}.", talk::send_key())).next("Sign In…", Do::AgentSignIn));
            }
            let not = if self.with_others() { format!("{} is not signed in.", visible(&out.title)) } else { "Not signed in.".to_owned() };
            return Some(Says::warns(if written { format!("{not} Your words wait here.") } else { not }).next("Sign In…", Do::AgentSignIn));
        }
        if let Some(says) = self.several_note(bar, written) {
            return Some(says);
        }
        let there = self.source.as_ref();
        if let Some(source) = there.filter(|_| !self.names && !self.branch_there()) {
            return Some(Says::plain(format!("It opens as a tab of {}. Update Moonship on {} to keep it apart.", visible(&source.project), self.computer())));
        }
        match &self.known {
            Known::Failed(Issue::Old) if there.is_some() && self.place.branches() => {
                return Some(Says::warns(format!("Update Moonship on {} to start a branch there.", self.computer())));
            }
            Known::Failed(issue) if there.is_some() && self.place.branches() => return Some(Says::warns(issue.message())),
            Known::Refused(why) if there.is_some() && self.place.branches() => return Some(Says::warns(why.clone())),
            _ => {}
        }
        if !self.files_go() {
            return Some(if self.agent.is_empty() {
                Says::warns("Choose an agent for the files to go to.").next(sentence::AGENT, Do::Agent)
            } else if self.takes_task() && self.can_chat() {
                Says::warns(format!("Files go with a chat on {}.", self.computer())).next(sentence::AGENT, Do::Agent)
            } else {
                Says::warns(format!("Update Moonship on {} to start its agents with files.", self.computer())).next("Update It", Do::Update)
            });
        }
        if self.task_length() > crate::projects::TASK_LIMIT {
            return Some(Says::warns(TOO_LONG).next("Shorten It", Do::Shorten));
        }
        if let Some(why) = self.branch_refused().filter(|_| there.is_some()) {
            return Some(Says::warns(why).next("Change the Name", Do::Branch));
        }
        let gone = self.names_gone();
        if !gone.is_empty() {
            return Some(Says::warns(format!("Not there: {}", gone.iter().map(|name| format!("@{}", visible(name))).collect::<Vec<_>>().join(", "))));
        }
        if !self.tasks && !self.agent.is_empty() {
            return Some(Says::plain(format!("Update Moonship on {} to start its agents with a task.", self.computer())));
        }
        // What several cost is said with whatever else there is to say.
        let at_once = self.at_once();
        let with = |says: &str| at_once.as_ref().map_or_else(|| says.to_owned(), |at_once| format!("{at_once} {says}"));
        if let Some(says) = self.link_says() {
            return Some(Says::plain(with(&says)));
        }
        if let Some((says, wrong)) = &self.kept_note {
            return Some(if *wrong { Says::warns(with(says)) } else { Says::plain(with(says)) });
        }
        if let Some(says) = self.falls() {
            return Some(Says::plain(with(&says)));
        }
        if self.withheld() {
            return Some(Says::plain(with("Codex’s commands in a Terminal go without this project’s variables. In a chat they have them.")));
        }
        if let Some(at_once) = at_once {
            return Some(Says::plain(at_once));
        }
        // Why a new branch is the one place there is.
        let beside = there.filter(|source| source.beside && self.branch_there())?;
        Some(Says::plain(format!("{}’s own folder is not in the list. Open it to start work there.", visible(&beside.project))))
    }

    /// Who starts instead, where the plan of the one chosen is used up and
    /// it names another whose plan is not: of several the first it is so of.
    fn falls(&self) -> Option<String> {
        let (profiles, now) = (self.profiles.as_deref()?, crate::app::new_tab::now());
        let fall = self.each().iter().find_map(|one| crate::app::new_tab::fallen(profiles, &one.profile, |id| self.connection.reading(id), now))?;
        let title = |id: &str| profiles.iter().find(|profile| profile.id == id).map_or_else(|| id.to_owned(), |profile| visible(&profile.title));
        Some(format!("{}’s plan is used up{}. {} starts instead.", title(&fall.from), card::until_says(fall.until), title(&fall.to)))
    }

    fn computer(&self) -> &str {
        match self.connection.name() {
            "local" => "this computer",
            name => name,
        }
    }

    /// How long the first message is: in a Terminal, with the files' paths
    /// behind the words.
    fn task_length(&self) -> usize {
        let words = self.composer.words_to_go();
        let words = words.trim();
        if self.composer.files.is_empty() || self.all_chats() { words.len() } else { super::starts::behind(words, &self.paths()).len() }
    }

    /// Whether the files have somewhere to go: to an agent that takes a
    /// first message; on another computer, one before 0.19, as a chat.
    fn files_go(&self) -> bool {
        self.composer.files.is_empty() || self.takes_task() && (self.uploads || !self.connection.remote() || self.all_chats())
    }

    pub fn change(&mut self, change: Change) {
        self.says = None;
        self.focus = Part::Words;
        match change {
            Change::Agent(name) => {
                self.connection.remember_program(&name);
                (self.hand, self.lacks) = (Some((String::new(), name.clone())), None);
                self.agent = name;
            }
            Change::Profile(id) => {
                self.connection.remember_program(&id);
                (self.by_hand, self.lacks) = (true, None);
                self.take_profile(id);
                self.hand = Some((self.profile.clone(), self.agent.clone()));
            }
            Change::Form(chat) => (self.chat, self.form_chosen) = (chat, true),
            // Kept for the agent on this computer, beside the agent last
            // chosen: a level the next model has too stays.
            // Where the computer has profiles, for this start: a level the
            // next model has too stays, and one with levels starts at its
            // default.
            Change::Model(model) if self.profiles.is_some() => {
                let levels = self.connection.models(&self.agent).and_then(|models| models.iter().find(|m| m.id == model).map(|m| (m.efforts.clone(), m.default.clone()))).unwrap_or_default();
                let effort = if levels.0.contains(&self.choice.effort) { self.choice.effort.clone() } else { levels.1 };
                self.choice = Choice { model, effort, ..Default::default() };
            }
            Change::Effort(effort) if self.profiles.is_some() => self.choice.effort = effort,
            Change::Model(model) => {
                let effort = self.connection.chosen(&self.agent).effort;
                self.connection.choose(&self.agent, Choice { model, effort, ..Default::default() });
            }
            Change::Effort(effort) => {
                let model = self.connection.chosen(&self.agent).model;
                self.connection.choose(&self.agent, Choice { model, effort, ..Default::default() });
            }
        }
    }

    /// What the empty field asks, by whom it is done; a plain Terminal only
    /// takes a name.
    fn asks(&self) -> String {
        match &self.lacks {
            _ if self.with_others() => "What should they do?".into(),
            Some(lacks) => format!("What should {} do?", title(lacks)),
            None if self.takes_task() => format!("What should {} do?", title(&self.agent)),
            None => "Name it, if you like".into(),
        }
    }

    /// The quiet line under it: that "@" names a file, on a computer that
    /// tells its files' names, in a project whose files are there.
    fn second(&self) -> Option<String> {
        (self.takes_task() && self.lacks.is_none() && self.uploads && self.source.is_some()).then(|| "@ names a file".into())
    }

    /// The keys go to the words again: ⌘N, or "New Work" in the Sidebar,
    /// while the page is there.
    pub fn write_again(&mut self) {
        if self.branches.is_none() {
            self.shut_over();
            self.focus = self.first_part();
        }
        self.read_setup();
        self.count();
    }

    /// The field of the card of the details that has the keys, where one
    /// has.
    fn field_in_focus(&mut self) -> Option<&mut TextField> {
        match self.focus {
            Part::Name if self.unfolded() => Some(&mut self.name),
            Part::Branch if self.unfolded() && self.branch_editable() => Some(&mut self.branch_name),
            Part::Written if self.aim.kind == Kind::New => Some(&mut self.aim.name),
            _ => None,
        }
    }

    pub fn input(&mut self, view: View, event: &Event, world: &World<'_>, room: Room) -> Outcome {
        view.request_frame();
        // The page has the keys: no picker is open for one of its agents.
        if room.keys {
            self.unpick();
        }
        // Back from the project's page: its setup may say something else.
        if std::mem::take(&mut self.stale_setup) {
            self.read_setup();
            self.read_rules();
        }
        if self.branches.is_some() {
            return self.start_input(view, event, room);
        }
        let before = (self.composer.editor.field.value.len(), self.composer.editor.field.cursor, self.composer.editor.field.value.clone());
        let files = self.composer.files.len();
        let card = self.options;
        let outcome = self.input_page(view, event, world, room);
        self.go_on_from(view, world);
        self.composer.settle_places();
        if files != self.composer.files.len() || before.2 != self.composer.editor.field.value {
            self.keep_in_view(world, room);
        }
        // The card of the details comes into sight as it opens.
        if self.options && !card {
            self.keep_card_in_view(world, room);
        }
        // What is written, or where the cursor went, may name a file.
        if self.focus != Part::Words || !matches!(outcome, Outcome::Stay) {
            self.composer.menu = None;
        } else if before != (self.composer.editor.field.value.len(), self.composer.editor.field.cursor, self.composer.editor.field.value.clone()) {
            self.follow();
            // The menu of "@" and the card are never both there.
            if self.composer.menu.is_some() {
                self.close_options();
            }
        }
        outcome
    }

    /// After something was pressed: the page is about what was chosen, and
    /// the sentence is lit for its moment.
    pub fn go_on_from(&mut self, view: View, world: &World<'_>) {
        self.follow_aim(view, world);
        if self.flash.is_some() {
            view.waker().wake_after(FLASH + Duration::from_millis(1));
        }
    }

    fn input_page(&mut self, view: View, event: &Event, world: &World<'_>, room: Room) -> Outcome {
        let form = self.form(world, room);
        let scale = room.scale;
        // The list, or the menu of the folder's way, has all of it while it
        // is open.
        if let Some(over) = &form.over {
            return match self.over_input(view, event, world, over, scale) {
                Some(what) => self.does(world, room, what),
                None => Outcome::Stay,
            };
        }
        if let Some(menu) = self.composer.menu.as_mut().filter(|_| matches!(event, Event::Mouse(_) | Event::Left)) {
            let rows = form.menu.iter().flat_map(|(_, rows)| rows);
            menu.shows.pointed = if let Event::Mouse(mouse) = event { rows.into_iter().position(|r| r.contains(mouse.x, mouse.y)) } else { None };
        }
        // Of what is written, copied or dropped a conversation that goes on
        // takes only the name of its project.
        let written = matches!(event, Event::Text(_) | Event::Paste(_) | Event::Marked { .. } | Event::Copy | Event::Picture(_) | Event::Drop { .. });
        let lists = self.focus == Part::Project && self.aim.own().is_none() && matches!(event, Event::Text(_));
        if self.aim.turn.is_some() && written && !lists && self.focus != Part::Written {
            return Outcome::Stay;
        }
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => return self.key(view, key, world, room, &form),
            // A letter on the name opens the list with it.
            Event::Text(words) if self.focus == Part::Project && !words.trim().is_empty() => {
                self.open_list(Within::All, Some(words.trim().to_owned()));
                self.over_typed(world);
                self.at_end_of_list();
                return Outcome::Stay;
            }
            Event::Text(words) | Event::Paste(words) if let Some(field) = self.field_in_focus() => {
                field.clear_composing();
                // One line: what is pasted with lines is put on one.
                let line = words.replace(['\r', '\n'], " ");
                if field.insert(&line, matches!(event, Event::Paste(_))) {
                    self.typed();
                }
            }
            // Files copied in the Finder go with the words, as dropped ones.
            Event::Paste(_) if let files = view.pasteboard_files() && !files.is_empty() => {
                let items = files.into_iter().map(Dropped::File).collect();
                return self.input_page(view, &Event::Drop { items, x: 0., y: 0. }, world, room);
            }
            Event::Paste(words) if self.pastes_key(words) => {}
            Event::Text(words) | Event::Paste(words) => {
                self.focus = Part::Words;
                self.write(words);
                if matches!(event, Event::Paste(_)) {
                    self.composer.editor.settle();
                }
            }
            Event::Marked { text, selected } => match self.field_in_focus() {
                Some(field) => {
                    field.composing.clone_from(text);
                    field.composing_cursor = *selected;
                }
                None => {
                    let field = &mut self.composer.editor.field;
                    field.composing.clone_from(text);
                    field.composing_cursor = *selected;
                }
            },
            Event::Copy => {
                let words = match self.focus {
                    Part::Name if self.options => self.name.selected_text(),
                    Part::Branch if self.options => self.branch_name.selected_text(),
                    Part::Written if self.aim.kind == Kind::New => self.aim.name.selected_text(),
                    _ => self.composer.editor.field.selected_text(),
                };
                if let Some(words) = words {
                    let _ = view.set_pasteboard_text(words);
                }
            }
            Event::Picture(path) => {
                self.says = None;
                self.attach(path);
            }
            // Anywhere on the card, pictures and files go with the words, as
            // into a chat's composer; a folder's path and text are written.
            Event::Drop { items, .. } => {
                self.says = None;
                for item in items {
                    match item {
                        Dropped::File(path) => self.attach(path),
                        Dropped::Text(text) => self.write_on(text),
                    }
                }
            }
            Event::Scroll(scroll) if form.card.words.contains(scroll.x, scroll.y) && form.card.long() => {
                let (scale, _size) = talk::grown(scale);
                self.composer.editor.scroll(scroll.dy, scroll.precise, form.card.words, scale);
            }
            // More repositories than the card shows scroll in it.
            Event::Scroll(scroll) if let Some(rows) = form.options.as_ref().and_then(|opts| opts.rows.as_ref()) && rows.most > 0 && rows.shown.contains(scroll.x, scroll.y) => {
                let by = if scroll.precise { scroll.dy } else { scroll.dy * 16. };
                self.rows_scrolled = crate::between(self.rows_scrolled - by, 0., f64::from(rows.most) / scale);
            }
            // Higher than the window, the page scrolls.
            Event::Scroll(scroll) => {
                let by = if scroll.precise { scroll.dy } else { scroll.dy * 16. };
                self.scrolled = crate::between(self.scrolled - by, 0., f64::from(form.most) / scale);
            }
            Event::Left => {
                (self.hover, self.held) = (None, None);
                self.composer.editor.point_at(None);
            }
            Event::Mouse(mouse) if let Some((_, rows)) = &form.menu && let Some(n) = rows.iter().position(|r| r.contains(mouse.x, mouse.y)) => {
                window::set_pointer(Pointer::Link);
                if mouse.kind == MouseKind::Down && mouse.button == 0 {
                    if let Some(menu) = &mut self.composer.menu {
                        menu.chosen = n;
                    }
                    self.accept();
                    self.focus = Part::Words;
                }
            }
            Event::Mouse(mouse) => {
                // A press beside the card of the details puts it away, and
                // goes on to what is there.
                if mouse.kind == MouseKind::Down && Self::beside_card(&form, mouse.x, mouse.y) {
                    self.close_options();
                }
                // The name of a new project is written in a field.
                if form.lead.named == lead::Name::Written {
                    let (rect, field) = (form.lead.name, &mut self.aim.name);
                    let text = options::inside(rect, scale);
                    match mouse.kind {
                        MouseKind::Down if mouse.button == 0 && rect.contains(mouse.x, mouse.y) => {
                            self.focus = Part::Written;
                            field.locate_in(Style::Display, mouse.x, text, scale, mouse.modifiers & modifiers::SHIFT != 0, mouse.clicks);
                            field.dragging = true;
                            return Outcome::Stay;
                        }
                        MouseKind::Dragged if field.dragging => {
                            field.locate_in(Style::Display, mouse.x, text, scale, true, 1);
                            return Outcome::Stay;
                        }
                        MouseKind::Up => field.dragging = false,
                        MouseKind::Moved if rect.contains(mouse.x, mouse.y) => {
                            window::set_pointer(Pointer::Text);
                            self.hover = None;
                            return Outcome::Stay;
                        }
                        _ => {}
                    }
                }
                // The two fields of the card: a press puts the caret there.
                if let Some(opts) = &form.options {
                    let fields = [(Part::Name, Some(opts.name)), (Part::Branch, opts.branch.filter(|_| self.branch_editable()))];
                    for (part, rect) in fields {
                        let Some(rect) = rect else { continue };
                        let text = options::inside(rect, scale);
                        let style = options::style_of(part);
                        let field = if part == Part::Name { &mut self.name } else { &mut self.branch_name };
                        match mouse.kind {
                            MouseKind::Down if mouse.button == 0 && rect.contains(mouse.x, mouse.y) => {
                                self.focus = part;
                                field.locate_in(style, mouse.x, text, scale, mouse.modifiers & modifiers::SHIFT != 0, mouse.clicks);
                                field.dragging = true;
                                return Outcome::Stay;
                            }
                            MouseKind::Dragged if field.dragging => {
                                field.locate_in(style, mouse.x, text, scale, true, 1);
                                return Outcome::Stay;
                            }
                            MouseKind::Up => field.dragging = false,
                            MouseKind::Moved if rect.contains(mouse.x, mouse.y) => {
                                window::set_pointer(Pointer::Text);
                                self.hover = None;
                                return Outcome::Stay;
                            }
                            _ => {}
                        }
                    }
                }
                let taken = form.card.going.is_none() && {
                    let (scale, _size) = talk::grown(scale);
                    self.composer.editor.mouse(mouse, form.card.words, scale)
                };
                if taken {
                    self.focus = Part::Words;
                    return Outcome::Stay;
                }
                let part = self.at(&form, mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        let thing = self.thing_at(&form, mouse.x, mouse.y, scale);
                        self.composer.editor.point_at(thing.as_ref());
                        window::set_pointer(match part {
                            Some(Part::Words) => Pointer::Text,
                            Some(_) => Pointer::Link,
                            None => Pointer::Arrow,
                        });
                        self.hover = part;
                    }
                    MouseKind::Down if mouse.button == 0 => {
                        self.held = part;
                        // A menu, or the card of the details, opens on the
                        // press, as everywhere.
                        if let Some(chip) = part.filter(|part| part.opens()) {
                            return self.press(world, room, chip, &form);
                        }
                    }
                    MouseKind::Up if self.held.is_some() && self.held == part => {
                        if let Some(Part::Resume(at)) = part
                            && let Some(conversation) = self.recent(world).into_iter().nth(at)
                        {
                            self.held = None;
                            return Outcome::Resume(conversation);
                        }
                        if let Some(part) = self.held.take().filter(|part| !part.opens() && *part != Part::Words) {
                            return self.press(world, room, part, &form);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    /// A field of the card was written in: it holds from now, and says so.
    fn typed(&mut self) {
        self.says = None;
        if self.focus == Part::Written {
            self.aim.wrote_name();
        }
    }

    fn write(&mut self, words: &str) {
        self.says = None;
        self.write_on(words);
    }

    /// A key that is pasted alone stands in the words by its name, as in a
    /// chat's message, and goes apart from them; whether it was one. Undo has
    /// it back as it was pasted.
    fn pastes_key(&mut self, text: &str) -> bool {
        let one = text.trim();
        if !self.start_keys || !self.takes_task() || text.len() > 4096 || one.contains('\n') || self.composer.editor.in_code() {
            return false;
        }
        let Some(found) = crate::chat::secrets::forms::key(one) else { return false };
        (self.focus, self.says) = (Part::Words, None);
        if !self.composer.put_key(&found) {
            self.says = Some((TOO_LONG.into(), false));
        }
        true
    }

    /// Why it does not start: a key of the words is in no window any more.
    pub fn key_gone(&self) -> Option<String> {
        self.composer.key_gone().map(|name| format!("{name} is no longer kept. Paste it again."))
    }

    /// The same, where what was said before of what came with them stays.
    fn write_on(&mut self, words: &str) {
        if !self.composer.editor.insert(words) {
            self.says = Some((TOO_LONG.into(), false));
        }
    }

    /// The sentence lights up for a moment: more was asked for than there is.
    fn light(&mut self) {
        self.flash = Some(Instant::now());
    }

    fn flashes(&self) -> bool {
        self.flash.is_some_and(|since| since.elapsed() < FLASH)
    }

    /// What a press on the page, in its list or in one of its menus leads to,
    /// as far as that is the page's own: the rest is the window's.
    pub fn does(&mut self, world: &World<'_>, room: Room, what: Do) -> Outcome {
        let at = self.aim.at.clone();
        // The arrows of the switch leave the keys on it.
        let switched = matches!((self.focus, &what), (Part::Kind(_), Do::Kind(_)));
        match what {
            Do::Wait => return Outcome::Stay,
            Do::Open(within) => {
                // What was written as a new project's name goes along: it is
                // the address, or what the repository is called.
                let typed = (self.finder.is_none() && self.aim.kind == Kind::New && within == Within::Repositories).then(|| self.aim.name.value.trim().to_owned());
                self.open_list(within, typed);
                self.over_typed(world);
                return Outcome::Stay;
            }
            Do::Path => {
                self.open_way(world);
                return Outcome::Stay;
            }
            Do::Name => {
                self.shut_over();
                self.focus = Part::Written;
                self.aim.name.select_all();
                self.light();
                return Outcome::Stay;
            }
            Do::Shorten => {
                self.shut_over();
                self.focus = Part::Words;
                self.light();
                return Outcome::Stay;
            }
            Do::Branch => {
                self.shut_over();
                self.open_options();
                self.branch_name.select_all();
                self.keep_card_in_view(world, room);
                self.light();
                return Outcome::Stay;
            }
            Do::Agent => {
                self.shut_over();
                return Outcome::Menu(self.not_there(), self.card_rect(world, room));
            }
            Do::OneAgent => {
                self.shut_over();
                self.one_agent();
                self.focus = Part::Words;
                return Outcome::Stay;
            }
            Do::Halves => {
                self.shut_over();
                self.focus = Part::Own;
                self.light();
                return Outcome::Stay;
            }
            Do::Back => return Outcome::Close,
            Do::Files => return Outcome::Files,
            Do::NameFolder => return Outcome::Do(Do::NameFolder),
            Do::Own(at) => self.aim.become_own(world, Some(at)),
            Do::Kind(kind) => {
                self.aim.choose(kind);
                self.aim.take_at_hand(world, true);
            }
            Do::Named(name) => self.aim.begin_named(&name),
            Do::Project(computer, root) => self.aim.project(&computer, &root),
            Do::Same(computer, spot) => self.aim.same(world, &computer, &spot),
            Do::Arriving(computer, id) => self.aim.arriving(&computer, &id),
            Do::Folder(computer, folder) => self.aim.folder(&computer, &folder),
            Do::Repository(repo) => self.aim.repository(world, *repo, &at),
            Do::CloneNamed => {
                self.aim.clone_named(world, &at);
            }
            Do::CloneFrom(computer, root) => self.aim.clone_of(world, &computer, &root),
            Do::CloneTo(computer) => self.aim.go_to(world, &computer),
            Do::Computer(computer) => self.aim.computer(world, &computer),
            Do::PutIn(parent) => self.aim.put_in(&parent),
            Do::Loose(folder) => {
                let home = world.find(&at).and_then(|there| there.home());
                self.aim.loose(&at, if home.as_deref() == Some(folder.as_str()) { "" } else { &folder });
            }
            Do::LookAgain => {
                self.asked.look = None;
                self.asks.anew();
            }
            Do::Connect => {
                self.aim.trying = true;
                return Outcome::Do(Do::Connect);
            }
            other => {
                self.shut_over();
                return Outcome::Do(other);
            }
        }
        (self.finder, self.way, self.over_lit) = (None, None, None);
        (self.says, self.flash, self.composer.menu) = (None, None, None);
        self.focus = if switched { Part::Kind(self.aim.kind) } else { self.first_part() };
        Outcome::Stay
    }

    fn press(&mut self, world: &World<'_>, room: Room, part: Part, form: &page::Form) -> Outcome {
        match part {
            Part::Words | Part::Written => Outcome::Stay,
            // What is missing comes first, by its name; and what is on its
            // way is not asked for twice.
            Part::Start => match self.next(&self.says(world)) {
                Some((_, step)) => self.does(world, room, step),
                None => Outcome::Start,
            },
            Part::Kind(kind) => self.does(world, room, Do::Kind(kind)),
            // Behind the name of a folder it has of its own are the others.
            Part::Project if self.aim.own().is_some() => {
                self.held = None;
                Outcome::Menu(part, form.lead.name)
            }
            Part::Project => {
                self.held = None;
                self.does(world, room, Do::Open(Within::All))
            }
            Part::Cancel => Outcome::Close,
            Part::Own => match self.aim.turn.as_ref().map(|turn| turn.shown()) {
                Some(at) => self.does(world, room, Do::Own(at)),
                None => Outcome::Stay,
            },
            Part::Empty => {
                self.aim.become_own(world, None);
                (self.says, self.flash) = (None, None);
                self.focus = Part::Written;
                Outcome::Stay
            }
            Part::Way => {
                self.held = None;
                self.does(world, room, Do::Path)
            }
            Part::Link(at) => match form.lead.says.links.get(at).cloned() {
                Some((_, Do::Details)) => form.lead.links.get(at).map_or(Outcome::Stay, |rect| Outcome::Menu(part, *rect)),
                Some((_, what)) => self.does(world, room, what),
                None => Outcome::Stay,
            },
            Part::Under(at) => match self.under_does(world, room, at) {
                Some(what) => self.does(world, room, what),
                None => Outcome::Stay,
            },
            // Of work without a project it is the large name.
            Part::Computer => {
                self.held = None;
                let under = form.lead.at.as_ref().map(|(rect, _)| *rect).or(matches!(form.lead.named, lead::Name::Computer(_)).then_some(form.lead.name));
                under.map_or(Outcome::Stay, |rect| Outcome::Menu(part, rect))
            }
            Part::Home => self.does(world, room, Do::Loose(String::new())),
            Part::Another => {
                self.held = None;
                let half = form.card.halves.iter().find(|laid| laid.half.part == Part::Another);
                half.map_or(Outcome::Stay, |laid| Outcome::Menu(part, laid.rect))
            }
            // Of what is no project of its computer yet the page itself
            // knows which of the two it is.
            Part::Folder | Part::NewBranch if self.source.is_none() => {
                self.aim.fresh = part == Part::NewBranch;
                self.options &= self.aim.fresh;
                self.focus = Part::Words;
                Outcome::Stay
            }
            Part::Folder => {
                self.choose(Place::Folder);
                Outcome::Stay
            }
            Part::NewBranch => {
                self.choose(self.kept_from.clone());
                Outcome::Stay
            }
            Part::Clear => {
                self.choose(self.source.as_ref().map_or(Place::Folder, Source::place));
                Outcome::Stay
            }
            Part::Form(chat) => {
                self.focus = Part::Words;
                if chat == self.chat { Outcome::Stay } else { Outcome::Form(chat) }
            }
            Part::Details => {
                self.held = None;
                if self.unfolded() {
                    self.close_options();
                } else if self.branch_there() {
                    self.open_options();
                }
                Outcome::Stay
            }
            Part::Name | Part::Branch => {
                self.focus = part;
                Outcome::Stay
            }
            Part::From => {
                (self.held, self.focus) = (None, Part::From);
                // It hangs under its select where six rows fit there, else
                // it stands in the middle of the window.
                let bottom = form.area.y + form.area.height;
                let under = form.options.as_ref().and_then(|opts| opts.from).filter(|r| r.y + r.height + r.height * 12 <= bottom);
                self.open_from_under(under);
                Outcome::Stay
            }
            Part::Tick(at) => {
                self.focus = part;
                self.says = None;
                if let Some(several) = &mut self.several {
                    several.turn(at);
                }
                Outcome::Stay
            }
            Part::FromOf(at) => {
                (self.held, self.focus) = (None, part);
                let bottom = form.area.y + form.area.height;
                let row = form.options.as_ref().and_then(|opts| opts.rows.as_ref()?.each.get(at)?.from);
                if let Some(several) = &mut self.several {
                    several.open = Some(at);
                }
                self.open_from_under(row.filter(|r| r.y + r.height + r.height * 12 <= bottom));
                Outcome::Stay
            }
            Part::AddRepository => {
                self.held = None;
                let under = form.options.as_ref().and_then(|opts| Some(opts.rows.as_ref()?.add));
                under.map_or(Outcome::Stay, |under| Outcome::Menu(part, under))
            }
            Part::Default => {
                let Some(source) = &mut self.source else { return Outcome::Stay };
                // Ticked, the project's work goes to a new branch from now;
                // unticked, where all projects' does again.
                source.always = if source.always == Some(false) { None } else { Some(false) };
                self.focus = Part::Default;
                Outcome::Always(source.always)
            }
            Part::Settings => {
                self.stale_setup = true;
                Outcome::Settings
            }
            Part::Unfile(at) => {
                if self.composer.unfile(at).is_some() {
                    self.says = None;
                }
                self.hover = None;
                Outcome::Stay
            }
            Part::Filed(at) => self.composer.files.get(at).map_or(Outcome::Stay, |file| Outcome::Look(file.own().display().to_string())),
            // One panel has files and folders where both are of this computer.
            Part::Plus if self.takes_folders() => Outcome::Files,
            Part::Plus => Outcome::Menu(part, form.card.plus),
            Part::All => Outcome::Conversations,
            // Only a press resumes one: see `input_page`.
            Part::Resume(_) => Outcome::Stay,
            Part::Agent | Part::Other(_) => {
                self.held = None;
                // The agents open under the card, as wide as it.
                Outcome::Menu(part, form.card.rect)
            }
            Part::LessOne(n) => {
                self.less(n);
                self.focus = Part::Words;
                Outcome::Stay
            }
        }
    }

    fn key(&mut self, view: View, key: &Key, world: &World<'_>, room: Room, form: &page::Form) -> Outcome {
        let scale = room.scale;
        let held = key.modifiers & (modifiers::SHIFT | modifiers::OPTION);
        let command = key.modifiers & modifiers::COMMAND != 0 || cfg!(target_os = "linux") && key.modifiers & modifiers::CONTROL != 0;
        // Wherever the keys are. Without a word there is nothing to go on with
        // behind the page, and what comes before a start does so here too.
        if !key.composing && self.aim.turn.is_none() && starts_behind(key) {
            if key.repeat || !self.who().words {
                return Outcome::Stay;
            }
            return match self.press(world, room, Part::Start, form) {
                Outcome::Start => Outcome::StartBehind,
                other => other,
            };
        }
        // The name of a new project: Return goes on to the words. Where the
        // name will not do it stays, and the sentence says why; an address is
        // a repository's.
        if !key.composing && self.focus == Part::Written && self.field_in_focus().is_some_and(|field| field.composing.is_empty()) {
            match key.code {
                0x35 => return if key.repeat { Outcome::Stay } else { Outcome::Close },
                0x24 | 0x4c => {
                    if key.repeat {
                        return Outcome::Stay;
                    }
                    return match self.next(&self.says(world)) {
                        // A conversation has no words to go on to.
                        Some((_, step)) if step != Do::Name && self.aim.turn.is_some() => self.does(world, room, step),
                        None if self.aim.turn.is_some() => self.press(world, room, Part::Start, form),
                        Some((_, step @ Do::CloneNamed)) => self.does(world, room, step),
                        Some((_, Do::Name)) => {
                            self.light();
                            Outcome::Stay
                        }
                        _ => {
                            self.focus = Part::Words;
                            Outcome::Stay
                        }
                    };
                }
                0x30 => {
                    self.tab(key.modifiers & modifiers::SHIFT != 0, form, scale);
                    return Outcome::Stay;
                }
                _ => {}
            }
        }
        // A field of the card has its keys but Esc, which puts the card
        // away, Return and Tab.
        if !key.composing && self.field_in_focus().is_some() {
            match key.code {
                0x35 if !key.repeat => {
                    self.close_options();
                    return Outcome::Stay;
                }
                0x24 | 0x4c => return if key.repeat { Outcome::Stay } else { self.press(world, room, Part::Start, form) },
                0x30 => {
                    self.tab(key.modifiers & modifiers::SHIFT != 0, form, scale);
                    return Outcome::Stay;
                }
                _ => {}
            }
        }
        if let Some(field) = self.field_in_focus() {
            let before = field.value.clone();
            field.edit_key(view, key);
            if field.value != before {
                self.typed();
            }
            return Outcome::Stay;
        }
        // The menu of "@" has the keys it needs first.
        if !key.composing && self.focus == Part::Words && self.composer.menu.is_some() {
            match key.code {
                0x35 => {
                    self.composer.shut_menu();
                    return Outcome::Stay;
                }
                0x24 | 0x4c | 0x30 if held == 0 && !command => {
                    // Not before the files are read.
                    let early = self.composer.menu.as_ref().is_some_and(|menu| menu.names == Names::Coming);
                    if !early && !self.accept() {
                        self.composer.menu = None;
                    }
                    return Outcome::Stay;
                }
                0x7e | 0x7d if held == 0 => {
                    if let Some(menu) = &mut self.composer.menu {
                        let n = menu.items.len().max(1);
                        menu.chosen = if key.code == 0x7e { (menu.chosen + n - 1) % n } else { (menu.chosen + 1) % n };
                    }
                    return Outcome::Stay;
                }
                _ => {}
            }
        }
        if !key.composing {
            match key.code {
                // Esc puts the card of the details away first.
                0x35 if self.unfolded() => {
                    if !key.repeat {
                        self.close_options();
                    }
                    return Outcome::Stay;
                }
                0x35 => return if key.repeat { Outcome::Stay } else { Outcome::Close },
                // Chat | Terminal goes to the other with any key that
                // presses it.
                0x24 | 0x4c | 0x31 | 0x7b | 0x7c if matches!(self.focus, Part::Form(_)) => return if key.repeat { Outcome::Stay } else { Outcome::Form(!self.chat) },
                // The switch is one stop: the arrows go from kind to kind.
                0x7b | 0x7c if let Part::Kind(kind) = self.focus => {
                    let kinds = self.kinds();
                    let at = kinds.iter().position(|one| *one == kind).unwrap_or(0);
                    let next = if key.code == 0x7b { at.checked_sub(1) } else { Some(at + 1).filter(|at| *at < kinds.len()) };
                    return next.map_or(Outcome::Stay, |at| self.does(world, room, Do::Kind(kinds[at])));
                }
                0x24 | 0x4c | 0x31 | 0x7d if matches!(self.focus, Part::Kind(_)) => {
                    self.focus = self.first_part();
                    return Outcome::Stay;
                }
                0x24 | 0x4c if self.focus != Part::Words => return if key.repeat { Outcome::Stay } else { self.press(world, room, self.focus, form) },
                0x24 | 0x4c if self.aim.turn.is_some() => return if key.repeat { Outcome::Stay } else { self.press(world, room, Part::Start, form) },
                // Shift or Option writes another line, and so does one in a
                // block of code.
                0x24 | 0x4c if held == 0 && talk::sends(key, talk::held_in(&self.composer.editor)) => return if key.repeat { Outcome::Stay } else { self.press(world, room, Part::Start, form) },
                0x24 | 0x4c => {
                    self.says = (!self.composer.editor.new_line()).then(|| (TOO_LONG.into(), false));
                    return Outcome::Stay;
                }
                // In a list or a block of code it is the text's.
                0x30 if self.focus == Part::Words && held & !modifiers::SHIFT == 0 && self.composer.editor.tab(held == modifiers::SHIFT) => return Outcome::Stay,
                0x30 => {
                    self.tab(key.modifiers & modifiers::SHIFT != 0, form, scale);
                    return Outcome::Stay;
                }
                0x31 | 0x7d if self.focus != Part::Words => {
                    return if key.repeat { Outcome::Stay } else { self.press(world, room, self.focus, form) };
                }
                _ => {}
            }
        }
        if self.aim.turn.is_some() {
            return Outcome::Stay;
        }
        self.focus = Part::Words;
        // A file that was taken off comes back by ⌘Z too, in its turn.
        let undoes = talk::primary(key) && key.modifiers & modifiers::OPTION == 0 && !key.composing && key.base.eq_ignore_ascii_case("z");
        if undoes && self.composer.step_things(key.modifiers & modifiers::SHIFT != 0) {
            return Outcome::Stay;
        }
        let before = self.composer.editor.field.value.len();
        {
            let (scale, _size) = talk::grown(scale);
            self.composer.editor.key(view, key, form.card.words, scale);
        }
        if self.composer.editor.field.value.len() != before {
            self.says = None;
        }
        Outcome::Stay
    }

    /// The focus goes to the next part, or with Shift to the one before, as
    /// they stand on the page: into the card of the details where it is
    /// open, in the order of its rows.
    fn tab(&mut self, back: bool, form: &page::Form, scale: f64) {
        let goes_on = self.aim.turn.is_some();
        let mut order = if goes_on { vec![Part::Cancel] } else { vec![Part::Words, Part::Agent] };
        for n in 0..form.card.less.len() {
            order.extend((n > 0).then_some(Part::Other(n)));
            order.push(Part::LessOne(n));
        }
        if form.card.forms.is_some() {
            order.push(Part::Form(true));
        }
        order.push(Part::Start);
        for laid in &form.card.halves {
            if !laid.half.alone || laid.half.part == Part::Clear {
                order.push(laid.half.part);
            }
            if laid.details.is_some() {
                order.push(Part::Details);
            }
        }
        if let Some(opts) = &form.options {
            order.extend(opts.branch.map(|_| Part::Branch));
            order.extend(opts.from.map(|_| Part::From));
            order.extend(opts.rows.iter().flat_map(|rows| rows.parts()));
            let there = [(Part::Name, true), (Part::Settings, opts.link.is_some()), (Part::Default, opts.tick.is_some())];
            order.extend(there.into_iter().filter(|(_, there)| *there).map(|(part, _)| part));
        }
        order.extend(form.under.iter().flat_map(|under| under.stops()));
        // And round to what stands over the card, from its top.
        if form.lead.kinds.is_some() {
            order.push(Part::Kind(self.aim.kind));
        }
        order.extend(match form.lead.named {
            lead::Name::Opens(_) => Some(Part::Project),
            lead::Name::Computer(_) => Some(Part::Computer),
            lead::Name::Written => Some(Part::Written),
            lead::Name::Alone(_) => None,
        });
        order.extend(form.lead.at.as_ref().filter(|_| form.lead.others).map(|_| Part::Computer));
        order.extend(form.lead.way.as_ref().map(|_| Part::Way));
        order.extend((0..form.lead.links.len()).map(Part::Link));
        // At rest the keys of a page without words are the button's.
        let from = if goes_on && self.focus == Part::Words { Part::Start } else { self.focus };
        let at = order.iter().position(|part| *part == from).unwrap_or(0);
        let by = if back { order.len() - 1 } else { 1 };
        self.focus = order[(at + by) % order.len()];
        // A repository's row out of sight comes into it with the keys.
        if let (Part::Tick(n) | Part::FromOf(n), Some(rows)) = (self.focus, form.options.as_ref().and_then(|opts| opts.rows.as_ref())) {
            self.rows_scrolled = crate::between(self.rows_scrolled + f64::from(rows.off(n)) / scale, 0., f64::from(rows.most) / scale);
        }
    }

    /// What the page is of once the project's own folder came into the list,
    /// where it had one place alone.
    fn has_both(&self, bar: &Bar) -> Option<Source> {
        let source = self.source.as_ref().filter(|source| source.beside)?;
        let ws = bar.projects.saved().find(|ws| ws.id == source.id)?;
        Some(Source::of(ws, bar)).filter(|now| !now.beside)
    }

    /// Follows the list of its computer: what was on its way may be there or
    /// have come to nothing, and a project that was in it and is gone was
    /// forgotten: the page goes on with none. One that opened before there
    /// was any project there goes on with the first that comes. One that had one
    /// place alone may have both now. Whether that was so, and the clone that
    /// came to nothing.
    pub fn follow_list(&mut self, view: View, world: &World<'_>) -> (bool, Option<Fell>) {
        let fell = self.aim.fell(world);
        let mut changed = fell.is_some() | self.aim.settle(world);
        self.none_yet |= world.at_hand(&self.aim.at, false).is_none();
        // Not under the hand of whoever is choosing just now.
        if self.none_yet && self.finder.is_none() && self.aim.take_at_hand(world, false) {
            (self.none_yet, changed) = (false, true);
        }
        if changed {
            self.follow_aim(view, world);
        }
        // What was written while it was cloned is for the repository again.
        self.was.extend(fell.iter().map(|fell| (self.aim.at.clone(), coming_key(&fell.id))));
        let bar = world.bar(&self.aim.at);
        // The project it stands on may only be known now.
        if self.source.is_none() && matches!((self.aim.kind, &self.aim.on), (Kind::Existing, On::Project(root)) if bar.projects.main(root).is_some()) {
            self.follow_aim(view, world);
            return (true, fell);
        }
        if let Some(now) = self.has_both(bar) {
            // Another place to choose, and what is chosen stays.
            self.source = Some(now);
            self.count();
            return (true, fell);
        }
        // Once nobody is at work in the project's own folder any more, what
        // they left there is counted anew.
        let busy = self.busy_now(bar);
        if std::mem::replace(&mut self.busy, busy) && !busy {
            self.count();
        }
        let each = self.follow_each(view, bar) | changed;
        // The work whose folder this goes into was archived: its folder is
        // gone with it, and the project's own place holds again.
        if let Place::Work(work) = &self.place
            && !bar.projects.workspaces.iter().any(|ws| ws.id == work.id)
            && let Some(source) = &self.source
        {
            self.place = source.place();
            self.keep_branch();
        }
        let Some(source) = &self.source else { return (each, fell) };
        if bar.projects.saved().any(|ws| ws.root == source.root) {
            self.listed = true;
            return (each, fell);
        }
        if !self.listed {
            return (each, fell);
        }
        self.aim.on = On::Nothing;
        self.leave_source();
        self.aside = None;
        (true, fell)
    }

    /// Follows its project's repositories as the list has them now: where
    /// one came, went or is another, all are read anew. Whether what is said
    /// of them changed.
    fn follow_each(&mut self, view: View, bar: &Bar) -> bool {
        let Some(source) = self.source.as_ref() else { return false };
        let Some(ws) = bar.projects.workspaces.iter().find(|ws| ws.id == source.id) else { return false };
        let each = Each::all(bar.projects.main(&source.root).unwrap_or(ws), ws);
        if each == source.each {
            return false;
        }
        let which = |each: &[Each]| each.iter().map(|one| (one.id.clone(), one.asks.clone(), one.folder.clone(), one.missing)).collect::<Vec<_>>();
        let others = which(&each) != which(&source.each);
        if let Some(source) = &mut self.source {
            (source.each, source.git) = (each, ws.has_git());
        }
        if others {
            self.read(view);
            self.read_setup();
        }
        true
    }

    /// What was just made or added is there, and the list of its computer has
    /// no row for it yet: a start in it waits for that.
    pub fn unlisted(&self) -> bool {
        self.aim.kind == Kind::Existing && matches!(self.aim.on, On::Folder(_)) && !self.aim.note.is_empty()
    }

    /// Whether its computer has yet to tell what a press begins with: that row,
    /// or where its projects go. The press waits for it.
    pub fn untold(&self, world: &World<'_>) -> bool {
        self.unlisted() || self.aim.unplaced(world)
    }

    /// Whether something comes before a start as the page stands, which its
    /// sentence and its button say.
    pub fn asks_first(&self, world: &World<'_>) -> bool {
        self.next(&self.says(world)).is_some_and(|(_, step)| !matches!(step, Do::Wait))
    }

    /// Has the button say that it waits for that.
    pub fn wait(&mut self) {
        self.begin(match self.aim.kind {
            _ if self.starts() => "Starting…",
            Kind::New => "Creating…",
            _ => "Cloning…",
        });
    }

    pub fn select_all(&mut self) {
        if let Some(list) = &mut self.branches {
            return list.text.select_all();
        }
        if let Some(field) = self.over_field() {
            return field.select_all();
        }
        match self.field_in_focus() {
            Some(field) => field.select_all(),
            None => self.composer.editor.select_all(),
        }
    }

    /// What has a name of its own in the words at a pixel, as a file.
    fn thing_at(&self, form: &page::Form, x: f64, y: f64, scale: f64) -> Option<super::multiline::pieces::Piece> {
        let (scale, _size) = talk::grown(scale);
        self.composer.editor.thing_at(x, y, form.card.words, scale)
    }

    /// More of what is at a pixel than it says itself.
    pub fn tip(&self, x: f64, y: f64, world: &World<'_>, room: Room) -> Option<String> {
        if self.branches.is_some() || self.over() {
            return None;
        }
        let bar = world.bar(&self.aim.at);
        let form = self.form(world, room);
        let project = || self.source.as_ref().map(|source| visible(&source.project)).unwrap_or_default();
        match self.at(&form, x, y)? {
            Part::Words => self.thing_at(&form, x, y, room.scale).map(|thing| visible(&thing.whole)),
            Part::Project => self.whole_way(world),
            Part::Computer if matches!(form.lead.named, lead::Name::Computer(_)) => self.whole_way(world),
            Part::Way => self.aim.makes_at(world).map(|way| visible(&way)),
            Part::Agent => self.agent_tip(),
            Part::Other(n) => self.other_tip(self.others.get(n.checked_sub(1)?)?),
            Part::LessOne(n) => Some(format!("Start without {}", self.whos().get(n)?)),
            Part::Start if self.aim.turn.is_none() && self.who().words => {
                let row = super::place_keys::place("new-workspace")?.rows.iter().find(|row| row.act == BEHIND)?;
                Some(format!("Start in the background: {}", row.keys().first()?.label_as_held()))
            }
            Part::Filed(_) => Some("Look at this file".into()),
            Part::Plus => Some("Attach pictures or files".into()),
            // Who is at work there stands in the place of what happens to
            // the files.
            // Of many repositories the half says how many, the tip which.
            Part::Folder => self.source.as_ref().filter(|source| source.each.len() > 1 || !bar.at_work_in(source.own().1).is_empty()).map(|source| self.folder_says(source, true)),
            // The whole name, where the half has no room for it, and the key
            // that opens its details.
            Part::Details => {
                let key = super::shortcuts::label(super::menus::Command::UseSelectionForFind);
                let key = if key.is_empty() { key } else { format!(" ({key})") };
                Some(format!("{}: its name, where it starts and what runs first{key}", self.branch_says().words()))
            }
            Part::Tick(at) => {
                let several = self.several.as_ref()?;
                let one = several.ones.get(at)?;
                Some(several.stays(at).filter(|_| one.why.is_none()).unwrap_or_else(|| format!("{}\n{}", one.name(), visible(&one.of.folder))))
            }
            Part::FromOf(at) => self.several.as_ref()?.ones.get(at).map(several::One::select_tip),
            Part::AddRepository => Some("Work of this project gets it too, on the same branch".into()),
            Part::Clear => Some("Choose another place".into()),
            Part::Settings => Some(format!("Its setup is changed on {}'s page in Settings", project())),
            Part::Default => Some("New work of this project goes to a new branch from now: Settings › Projects says it too".into()),
            _ => None,
        }
    }

    /// Who starts and how, with what its plan has left and the arguments
    /// it was given in Settings.
    fn agent_tip(&self) -> Option<String> {
        if self.agent.is_empty() {
            return None;
        }
        let profile = self.chosen_profile();
        let name = profile.map_or_else(|| title(&self.agent).to_owned(), |profile| visible(&profile.title));
        self.tip_of(profile, &name, self.can_chat(), self.model_says())
    }

    /// The same of one that starts beside it.
    fn other_tip(&self, other: &Other) -> Option<String> {
        let profile = self.profile_of(&other.profile)?;
        self.tip_of(Some(profile), &visible(&profile.title), self.chat_agents.contains(&other.agent), self.model_of(&other.agent, &other.choice))
    }

    fn tip_of(&self, profile: Option<&Profile>, name: &str, can_chat: bool, model: Option<String>) -> Option<String> {
        let form = match can_chat.then_some(self.chat) {
            Some(true) => " as a chat",
            Some(false) => " in a Terminal",
            None => "",
        };
        let model = model.map(|model| format!(", with {model}")).unwrap_or_default();
        let told = profile.and_then(|profile| self.connection.reading(&profile.id));
        let left = told.as_ref().and_then(crate::app::new_tab::shown_window).map(|window| format!(" · {}", crate::app::new_tab::left_words(window, crate::app::new_tab::now(), crate::app::new_tab::offset())));
        let own = profile.map(|profile| profile.arguments.trim()).filter(|own| !own.is_empty()).map(|own| format!(" · {own}"));
        Some(format!("{name}{form}{model}{}{}", left.unwrap_or_default(), own.unwrap_or_default()))
    }
}

impl Part {
    /// Whether it opens a menu or a card, which it does on the press.
    fn opens(self) -> bool {
        matches!(self, Part::Project | Part::Computer | Part::Way | Part::Another | Part::Agent | Part::Other(_) | Part::From | Part::Details | Part::FromOf(_) | Part::AddRepository)
    }
}

/// What the table of keys calls starting behind the page.
const BEHIND: &str = "behind";

fn starts_behind(key: &Key) -> bool {
    super::place_keys::place("new-workspace").is_some_and(|page| page.act(key, |act| act == BEHIND).is_some())
}

/// The names after "@" in the words, without what ends a sentence.
fn names_in(words: &str) -> impl Iterator<Item = &str> {
    mentions::named_in(words).map(|name| name.trim_end_matches('.')).filter(|name| !name.is_empty())
}

/// The default branch goes by its own name, wherever its newest commit is.
fn plain(name: &str) -> &str {
    name.strip_prefix("origin/").unwrap_or(name)
}

/// A branch by its name, or the commit checked out where none is.
fn said(base: &Base) -> &str {
    if base.name == "HEAD" { &base.short } else { plain(&base.name) }
}

/// What a computer knows of the branches of a saved workspace's project.
/// One that keeps no names is not asked for the default branch: it would
/// refuse the question.
pub fn branches(connection: &Connection, id: &str, folder: &str, names: bool) -> Result<Project, Issue> {
    if connection.retired() || connection.stale() {
        return Err(Issue::Offline);
    }
    let stream = connection.stream(false).map_err(|_| Issue::Offline)?;
    let call = Call::saved(id, folder);
    match workspaces::run(stream, connection.remote(), if names { call.with_default() } else { call })? {
        Answer::Project(project) => Ok(project),
        _ => Err(Issue::Check),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::app::new_work::{
        turn::Turn,
        world::{
            Computer, Link,
            made::{Made, four, one, world},
        },
    };
    use crate::projects::turn::{Goes, How, Look, Own};

    fn bar() -> Bar {
        Bar::new(super::super::sidebar::Shared::default())
    }

    /// The computers of a window that has this one alone, by its list.
    fn alone<'a>(card: &NewWorkspace, bar: &'a Bar) -> World<'a> {
        World(vec![Computer { name: "local", called: "This Mac".into(), link: Link::There, route: card.connection.clone(), bar, heard: None }])
    }

    /// The step before a start, by its words: none where a press starts.
    fn step(card: &NewWorkspace) -> Option<String> {
        let bar = bar();
        card.next(&card.says(&alone(card, &bar))).map(|(words, _)| words)
    }

    fn ready(card: &NewWorkspace) -> bool {
        step(card).is_none()
    }

    fn ordered(card: &NewWorkspace) -> Order {
        card.order(&alone(card, &bar()))
    }

    #[test]
    fn the_page_that_stays_is_for_the_same_again_with_who_and_where_as_they_were_and_nothing_written() {
        let behind = |on: &dyn Fn(&mut Aim)| {
            let mut aim = Aim::at("studio");
            on(&mut aim);
            aim.behind()
        };
        let project = behind(&|aim| aim.project("studio", "/work/orbit"));
        assert_eq!((project.kind, &project.on, project.at.as_str()), (Kind::Existing, &On::Project("/work/orbit".into()), "studio"));
        let loose = behind(&|aim| aim.loose("studio", "/work/notes"));
        assert_eq!((loose.kind, loose.folder.as_str(), loose.at.as_str()), (Kind::NoProject, "/work/notes", "studio"));
        // A new project is begun by then: the next has no name yet.
        let new = behind(&|aim| aim.begin_named("Atlas"));
        assert_eq!((new.kind, new.name.value.as_str(), new.at.as_str()), (Kind::New, "", "studio"));

        let mut card = card(true, true);
        card.composer.set("Mend the parser");
        (card.name, card.branch_name) = (TextField::new("Parser".into(), false), TextField::new("ms/parser".into(), false));
        (card.chat, card.form_chosen, card.place) = (true, true, Place::From("next".into(), "2 days ago".into()));
        let next = card.chosen_on_it();
        assert!(next.nothing() && next.form == Some(true) && next.set.name.is_empty() && next.set.branch.is_empty(), "{next:?}");
        assert_eq!(next.set.place.as_ref().map(|(_, place, _)| place), Some(&card.place));
        // What a link was about was for the one that was started.
        card.place = Place::Wanted(Want { branch: "fix".into(), pull: None });
        assert_eq!(card.chosen_on_it().set.place, None);
    }

    /// The page of a project on a computer that keeps names, or does not.
    fn card(names: bool, git: bool) -> NewWorkspace {
        let folder = "/work/orbit".to_owned();
        NewWorkspace {
            connection: Connection::default(),
            source: Some(Source { id: "7f".into(), root: folder.clone(), project: "orbit".into(), folder, branch: String::new(), git, ..Source::default() }),
            aim: {
                let mut aim = Aim::at("local");
                aim.project("local", "/work/orbit");
                aim
            },
            asked: sentence::Asked::default(),
            asks: asks::Asks::default(),
            finder: None,
            way: None,
            list_scrolled: 0.,
            over_lit: None,
            before_over: Part::Words,
            flash: None,
            begun: None,
            unanswered: Unanswered::default(),
            hand: None,
            lacks: None,
            aside: None,
            listed: false,
            none_yet: false,
            was: vec![],
            signing: None,
            composer: Composer::new(None),
            agent: String::new(),
            place: Place::Fresh,
            agents: vec![],
            profiles: None,
            profile: String::new(),
            notes_starts: false,
            by_hand: false,
            choice: Choice::default(),
            choice_held: false,
            others: vec![],
            joins: None,
            before_others: None,
            picks: None,
            tasks: names,
            chat_agents: vec![],
            chat: false,
            form_chosen: false,
            usual_chat: false,
            names,
            known: Known::Nothing,
            changed: None,
            counting: None,
            busy: false,
            lost: false,
            branches: None,
            says: None,
            kept_note: None,
            linked: Vec::new(),
            hover: None,
            held: None,
            focus: Part::Words,
            setups: true,
            uploads: true,
            start_keys: true,
            models: false,
            known_setups: HashMap::new(),
            setup: None,
            asking: None,
            stale_setup: false,
            waker: None,
            options: false,
            name: TextField::default(),
            branch_name: TextField::default(),
            rules: options::Asked::Not,
            rules_anew: options::Asked::Not,
            lists: options::Lists::default(),
            kept_from: Place::Fresh,
            before_work: None,
            several: None,
            kept_each: Kept::default(),
            rows_scrolled: 0.,
            only_at: String::new(),
            asking_each: None,
            pictures: RefCell::default(),
            named: None,
            naming: None,
            knows: vec![],
            recent: Conversations::default(),
            scrolled: 0.,
        }
    }

    /// The main area beside the Sidebar in a window of 1360 by 820 points, on
    /// a screen of twice as many pixels.
    fn room() -> Room {
        Room { size: (2720, 1640), area: Rect { x: 528, y: 80, width: 2192, height: 1560 }, scale: 2., keys: true, whole: true }
    }

    /// The same main area so many points wide.
    fn narrow(width: i32) -> Room {
        Room { area: Rect { width: width * 2, ..room().area }, ..room() }
    }

    fn base(name: &str, detail: &str, key: u8) -> Base {
        Base { key: [key; 32], name: name.into(), detail: detail.into(), short: "1f13b37c0".into() }
    }

    fn told(bases: Vec<Base>) -> Known {
        Known::Read(Project { name: "orbit".into(), destination: String::new(), checkouts: vec![], bases, agents: vec![] })
    }

    /// The page as it opens: an agent that can be a chat, on a project whose
    /// branches are known, in the project's own folder.
    fn opened() -> NewWorkspace {
        let mut card = card(true, true);
        (card.agents, card.chat_agents, card.agent) = (vec!["claude".into(), "codex".into()], vec!["claude".into()], "claude".into());
        (card.known, card.place) = (told(vec![base("main", "Current branch", 1), base("origin/main", DEFAULT, 2), base("fix/scroll", "Local branch", 3)]), Place::Folder);
        card
    }

    /// The same with the profiles of its computer, and words on it.
    fn with_profiles() -> NewWorkspace {
        let profile = |id: &str, agent: Agent, name: &str| Profile { id: id.into(), agent, title: agent.title().into(), name: name.into(), ..Profile::default() };
        let mut card = opened();
        card.profiles = Some(vec![profile("claude", Agent::Claude, "Main"), profile("claude@work", Agent::Claude, "Work"), profile("codex", Agent::Codex, "Main")]);
        card.profile = "claude".into();
        card.composer.set("Mend the parser");
        card
    }

    /// Nothing is said of several before there is a second. Then each has a
    /// branch, and the place is what it was once one is left.
    #[test]
    fn several_agents_have_one_task_each_on_a_branch_of_its_own_and_one_alone_is_as_before() {
        let (bar, mut card) = (bar(), with_profiles());
        let all = alone(&card, &bar);
        assert_eq!((card.adds(&all), card.note(&bar), card.orders(&all).len()), (Adds::Yes, None, 1));
        assert!(card.orders(&all)[0].among.is_none() && !card.describe(&all, room()).contains("new-agent"));
        // The next is an agent that is not among them, then another account,
        // then the page's own once more, and four are the most.
        for (n, id) in [(1, "codex"), (2, "claude@work"), (3, "claude")] {
            assert_eq!(card.add_other(&all, None), Some(n));
            assert_eq!(card.others[n - 1].profile, id);
        }
        assert!(matches!(card.adds(&all), Adds::Not(_)) && card.add_other(&all, None).is_none());
        assert_eq!(noted(&card), Some(("4 agents work on it at once.".into(), false)));
        assert!(card.place.branches() && ready(&card));
        let mut orders = card.orders(&all);
        for order in &mut orders {
            order.branch = Some("ms/parser".into());
        }
        card.tell_apart(&mut orders);
        let among: Vec<&Among> = orders.iter().map(|order| order.among.as_ref().unwrap()).collect();
        assert!(among.iter().all(|one| one.key == among[0].key && !one.key.is_empty()));
        assert_eq!(among.iter().map(|one| one.who.as_str()).collect::<Vec<_>>(), ["Claude Code · Main", "Codex", "Claude Code · Work", "Claude Code · Main 2"]);
        assert_eq!(orders.iter().map(|order| order.branch.as_deref().unwrap()).collect::<Vec<_>>(), ["ms/parser-claude-code-main", "ms/parser-codex", "ms/parser-claude-code-work", "ms/parser-claude-code-main-2"]);
        assert!(orders.iter().all(|order| order.words == "Mend the parser" && order.place.branches()));
        // One that came to nothing goes back with the name as it was written.
        let (branch, joins) = others::came_back(&orders[1]);
        assert_eq!((branch.as_deref(), joins.unwrap().key), (Some("ms/parser"), among[0].key.clone()));
        // The page's own taken away, the next is it.
        card.less(0);
        assert_eq!((card.profile.as_str(), card.others.len()), ("codex", 2));
        card.less(2);
        card.less(1);
        assert_eq!((card.with_others(), &card.place), (false, &Place::Folder));
        assert_eq!((noted(&card), card.orders(&all).len()), (None, 1));
    }

    #[test]
    fn several_agents_are_refused_with_the_reason_where_each_cannot_have_a_branch() {
        let (bar, mut card) = (bar(), with_profiles());
        let all = alone(&card, &bar);
        card.source.as_mut().unwrap().git = false;
        assert!(matches!(card.adds(&all), Adds::Not(why) if why.contains("project with Git")));
        // Agents that are on the page already are not started, nor lost.
        card.source.as_mut().unwrap().git = true;
        card.add_other(&all, None);
        card.source.as_mut().unwrap().git = false;
        assert_eq!(step(&card).as_deref(), Some("Use One Agent"));
        assert!(matches!(card.does(&all, room(), Do::OneAgent), Outcome::Stay));
        assert!(!card.with_others() && ready(&card));
        // A Terminal only is nobody to give a task to.
        (card.agent, card.profile) = (String::new(), String::new());
        assert_eq!(card.adds(&all), Adds::No);
    }

    /// The workspace and its branch end with who it is, however long the name
    /// of the work.
    #[test]
    fn a_long_name_gives_way_before_who_it_is_does() {
        assert_eq!((named("Login fix", 1, "Codex"), named("Login fix", 2, "Codex")), ("Login fix · Codex".into(), "Login fix 2 · Codex".into()));
        let long = named(&"Give every photograph its date as a name ".repeat(20), 1, "Claude Code · Work");
        assert!(long.contains('…') && workspaces::slug(&long).ends_with("claude-code-work"), "{long}");
    }

    /// The halves as they stand: each by its word, whether it holds, its
    /// title and what it says.
    fn halves(card: &NewWorkspace, bar: &Bar) -> Vec<(&'static str, bool, String, String)> {
        card.halves(&alone(card, bar)).into_iter().map(|half| (half.word, half.chosen, half.title, half.says.words())).collect()
    }

    fn says(halves: &[(&str, bool, &str, &str)]) -> Vec<(&'static str, bool, String, String)> {
        let word = |word: &str| ["folder", "branch", "work"].into_iter().find(|known| *known == word).unwrap();
        halves.iter().map(|(of, holds, title, says)| (word(of), *holds, (*title).to_owned(), (*says).to_owned())).collect()
    }

    /// Its computer finds a folder gone as it reads where a branch can start,
    /// maybe before the list has it: nobody works in that one's files.
    #[test]
    fn the_projects_folder_does_not_name_a_repository_that_is_gone() {
        let source = several::tests::source("beside", 0);
        let mut card = card(true, true);
        card.several = Some(several::tests::several("bases", &source, true));
        let before = card.folder_says(&source, true);
        assert!(before.contains("web") && before.contains("server"), "{before}");
        card.several.as_mut().unwrap().ones[1].why = Some(crate::app::projects::GONE.into());
        let after = card.folder_says(&source, true);
        assert!(after.contains("web") && !after.contains("server"), "{after}");
    }

    fn noted(card: &NewWorkspace) -> Option<(String, bool)> {
        card.note(&bar()).map(|note| (note.words, note.warns || note.bad))
    }

    #[test]
    fn the_menu_of_files_leaves_the_words_in_sight_and_cuts_no_button_in_two() {
        let (bar, mut card) = (bar(), opened());
        use composer::{Row, Sign};
        let row = Row { sign: Sign::File, name: "render.rs".into(), aside: "src".into(), puts: "@src/render.rs ".into(), ..Row::default() };
        for points in [11, 14, 20] {
            let _text = crate::app::talk::TextOf::points(points);
            for lines in 1..=9 {
                card.composer.set(&vec!["A line"; lines].join("\n"));
                card.composer.menu = Some(Menu { naming: composer::Naming::File, at: 0, query: "re".into(), items: vec![row.clone(); 4], chosen: 0, shows: composer::Shows::default(), names: Names::Read });
                let form = card.form(&alone(&card, &bar), room());
                let (menu, row) = (form.menu.unwrap().0, form.card.words.y + (form.card.rows * card::ROW * 2. * f64::from(points) / 14.) as i32);
                let buttons = form.card.plus.y.min(form.card.start.y);
                assert!(menu.y + menu.height <= form.card.words.y || menu.y >= row && menu.y <= buttons, "{points} {lines}: {menu:?} under {row}, over {buttons}");
            }
        }
    }

    /// A conversation without a project on the page where it becomes one, with
    /// the folders its agent made, over the made-up computers.
    fn turning(computers: &[Made], title: &str, look: Look) -> NewWorkspace {
        let turn = Turn::new(7, title.into(), Some(Agent::Claude), look);
        NewWorkspace { source: None, aim: Aim::turning(&world(computers), "local", turn, None).unwrap(), focus: Part::Start, ..card(true, true) }
    }

    fn made(folders: &[&str]) -> Look {
        let own = folders.iter().map(|name| Own { folder: format!("/Users/ada/Developer/{name}"), how: How::Made, git: true, goes: Goes::Whole }).collect();
        Look { agent: "Claude".into(), now: "/Users/ada".into(), own, ..Look::default() }
    }

    /// The conversation stands where the words would be, in one of the two
    /// kinds it can go on in, with the way back beside the button; its
    /// computer is said and cannot be changed.
    #[test]
    fn a_conversation_stands_on_the_card_and_nothing_is_written_there() {
        let computers = four();
        let all = world(&computers);
        let card = turning(&computers, "Sort my photos by date", made(&["photo-names"]));
        let said = card.describe(&all, room());
        let line = |of: &str| said.lines().find(|line| line.starts_with(of)).unwrap_or_else(|| panic!("no {of} in {said}")).to_owned();
        assert!(line("new-kind existing ").ends_with(" Existing Project") && line("new-kind new ").ends_with(" New Project") && !said.contains("new-kind none"), "{said}");
        assert!(line("new-goes page ").ends_with(" Sort my photos by date | The whole conversation goes along."), "{said}");
        // One folder of its own alone: there is no menu behind its name.
        assert!(line("new-lead page ").ends_with(" photo-names") && !said.contains("chip project") && line("new-at page ").ends_with(" This Mac"), "{said}");
        assert!(line("new-place own ").contains(" holds") && line("new-place own ").ends_with(" photo-names | Made in this conversation"), "{said}");
        assert!(line("new-place empty ").ends_with(" New Folder | Empty, with Git") && !line("new-place empty ").contains(" holds"), "{said}");
        assert!(line("button start ").ends_with(" Turn into Project") && line("button cancel ").ends_with(" Cancel"), "{said}");
        for none in ["new-words", "chip computer", "chip agent", "new-form", "new-under", "new-dock", "button attach"] {
            assert!(!said.contains(none), "{none} in {said}");
        }
        // An agent that goes on with a summary says so before.
        let card = turning(&computers, "Sort my photos", Look { agent: "Antigravity".into(), goes: Goes::Summary, own: vec![Own { folder: "/Users/ada/Developer/photo-names".into(), how: How::Made, git: true, goes: Goes::Summary }], ..made(&[]) });
        assert!(card.describe(&all, room()).contains("| Antigravity goes on with a summary of it. What was said stays here to read."));
    }

    #[test]
    fn the_card_of_a_conversation_holds_its_title_and_its_buttons_however_narrow() {
        let computers = four();
        let all = world(&computers);
        for title in ["Sort", &"Give my photographs of the summer their dates as names ".repeat(4)] {
            for goes in [Goes::Whole, Goes::Summary] {
                let own = vec![Own { folder: format!("/Users/ada/Developer/{}", "photo-names-".repeat(9)), how: How::Made, git: true, goes }];
                let card = turning(&computers, title, Look { own, goes, ..made(&[]) });
                for width in [300, 340, 420, 560, 760, 1096] {
                    let form = card.form(&all, narrow(width));
                    let going = form.card.going.as_ref().unwrap();
                    assert!(going.inside(&form.card), "{width}: {:?} {}", form.card.rect, card.describe(&all, narrow(width)));
                    assert!(form.card.rect.x >= form.area.x && form.card.rect.x + form.card.rect.width <= form.area.x + form.area.width, "{width}");
                }
            }
        }
    }

    /// Its two halves are the folder that was made and a new one, whose name
    /// is written then; Return in that presses the button.
    #[test]
    fn a_conversation_goes_to_its_own_folder_or_to_a_new_one_by_name() {
        let computers = four();
        let all = world(&computers);
        let mut card = turning(&computers, "Sort my photos", made(&["photo-gallery", "photo-names"]));
        let form = card.form(&all, room());
        // Of several the first, and behind its name are the others.
        assert!(matches!(card.press(&all, room(), Part::Project, &form), Outcome::Menu(Part::Project, r) if r == form.lead.name));
        assert!(matches!(card.does(&all, room(), Do::Own(1)), Outcome::Stay));
        assert_eq!(card.asks_to_turn(&all).unwrap().1, r#"{"to":"own","folder":"/Users/ada/Developer/photo-names"}"#);
        assert!(matches!(card.press(&all, room(), Part::Start, &form), Outcome::Start));
        assert!(matches!(card.press(&all, room(), Part::Empty, &form), Outcome::Stay));
        assert_eq!((card.focus, card.asks_to_turn(&all)), (Part::Written, None));
        // Without a name nothing goes, and the keys stay in it.
        assert!(matches!(card.press(&all, room(), Part::Start, &form), Outcome::Stay));
        assert_eq!(card.focus, Part::Written);
        card.aim.name = TextField::new("photos".into(), false);
        card.typed();
        let (key, to) = card.asks_to_turn(&all).unwrap();
        assert_eq!(to, r#"{"to":"new","folder":"/Users/ada/Developer/photos","title":"photos"}"#);
        // The same press has the same key where its answer did not come, and
        // another place another.
        card.fell(to.clone(), &key, crate::projects::CHECK.into());
        assert_eq!(card.asks_to_turn(&all).unwrap(), (key.clone(), to.clone()));
        card.fell(to, &key, crate::projects::CHECK.into());
        assert!(matches!(card.press(&all, room(), Part::Own, &form), Outcome::Stay));
        assert_ne!(card.asks_to_turn(&all).unwrap().0, key);
        assert!(matches!(card.press(&all, room(), Part::Cancel, &form), Outcome::Close));
        // What the page says of a prompt that nobody can see goes with the
        // press.
        let mut unseen = turning(&computers, "Sort my photos", Look { unseen: true, ..made(&["photo-names"]) });
        assert_eq!(unseen.asks_to_turn(&all).unwrap().1, r#"{"to":"own","folder":"/Users/ada/Developer/photo-names","knowing":["unseen"]}"#);
        // Every stop of Tab is something that is there.
        for _ in 0..12 {
            let form = card.form(&all, room());
            card.tab(false, &form, 2.);
            assert!(!matches!(card.focus, Part::Words | Part::Agent | Part::Computer | Part::Form(_) | Part::Folder | Part::NewBranch), "{:?}", card.focus);
        }
    }

    /// A new branch of a repository that is still to be cloned, or of a
    /// folder that is in no list, can be given a name, which is all there is
    /// to say of it yet.
    #[test]
    fn the_branch_of_what_is_no_project_yet_is_named_in_its_card() {
        let computers = four();
        let all = world(&computers);
        let mut card = card(true, true);
        card.source = None;
        let site = crate::projects::address::sought("https://github.com/ada/super-zarta").unwrap();
        for on in [On::Repository(crate::app::new_work::Repo { site, typed: String::new() }), On::Folder("/Users/ada/Developer/openzip".into())] {
            card.aim = Aim::at("local");
            card.aim.on = on;
            card.name = TextField::default();
            assert!(card.form(&all, room()).options.is_none());
            card.turn_details(&all, room());
            assert_eq!((card.options, card.focus, card.aim.fresh), (true, Part::Name, true));
            let form = card.form(&all, room());
            let opts = form.options.as_ref().unwrap();
            assert_eq!(opts.labels.iter().map(|(_, label)| *label).collect::<Vec<_>>(), ["Name"]);
            assert!(opts.frame.contains(f64::from(opts.name.x + 4), f64::from(opts.name.y + 4)) && opts.branch.is_none() && opts.from.is_none() && opts.tick.is_none());
            card.field_in_focus().unwrap().insert("Fix the login", false);
            let branch = card.halves(&all).into_iter().find(|half| half.part == Part::NewBranch).unwrap();
            assert!(branch.chosen && branch.says.words().starts_with("Fix the login, from "), "{}", branch.says.words());
            assert_eq!(ordered(&card).name, "Fix the login");
            // Tab goes on from it and comes to nothing that is not there.
            for _ in 0..12 {
                card.tab(false, &form, 2.);
                assert!(!matches!(card.focus, Part::Branch | Part::From | Part::Default | Part::Settings), "{:?}", card.focus);
            }
            // The project's folder has no name to give.
            assert!(matches!(card.press(&all, room(), Part::Folder, &form), Outcome::Stay));
            assert!(card.form(&all, room()).options.is_none() && !card.options);
        }
    }

    /// Names after "@" are files of where the work was to go. Where it goes
    /// now one may be none: that one is named, and what never was a file, as
    /// somebody's name, is not.
    #[test]
    fn a_name_after_an_at_that_is_not_where_the_work_goes_now_is_said() {
        let mut card = opened();
        card.composer.set("Ask @ada about @README.md, @src/render.rs and @docs/.");
        let there = |card: &mut NewWorkspace, files: &[&str]| {
            card.named = Some((card.naming_key().unwrap(), Ok(std::sync::Arc::new(mentions::with_folders(files.iter().map(|file| (*file).to_owned()).collect())))));
            card.look_for_names();
        };
        there(&mut card, &["README.md", "docs/guide.md", "src/render.rs"]);
        assert_eq!(noted(&card), None);
        // Another project: its files are read before anything is said.
        card.source.as_mut().unwrap().id = "another".into();
        assert_eq!(noted(&card), None);
        there(&mut card, &["README.md"]);
        assert_eq!(noted(&card), Some(("Not there: @src/render.rs, @docs/".into(), true)));
        assert!(ready(&card), "it is said and stops nothing");
        // A project that is made has no file at all.
        card.source = None;
        card.aim.choose(Kind::New);
        assert_eq!(card.names_gone(), ["README.md", "src/render.rs", "docs/"]);
        // Of a repository that is still to come nobody knows.
        card.aim.choose(Kind::Existing);
        let site = crate::projects::address::sought("https://github.com/ada/super-zarta").unwrap();
        card.aim.on = On::Repository(crate::app::new_work::Repo { site, typed: String::new() });
        assert!(card.names_gone().is_empty() && card.naming_key().is_none());
        // A folder in no list is asked by its path, and no home folder is.
        card.aim.on = On::Folder("/Users/ada/Developer/openzip".into());
        assert_eq!(card.naming_key(), Some(vec![("/Users/ada/Developer/openzip".into(), String::new(), String::new())]));
        card.aim.loose("local", "");
        assert_eq!(card.naming_key(), None);
        card.aim.loose("local", "/Users/ada/Downloads");
        assert_eq!(card.naming_key().unwrap()[0].0, "/Users/ada/Downloads");
    }

    /// Work without a project begins on a computer: that is the large name,
    /// and behind it are all of them, no list of projects.
    #[test]
    fn the_name_of_work_without_a_project_is_the_computer_and_opens_their_menu() {
        let loose = |computers: &[Made]| {
            let mut card = card(true, true);
            card.source = None;
            card.aim = Aim::at("local");
            card.aim.loose("local", "");
            let form = card.form(&world(computers), room());
            (card, form)
        };
        let computers = four();
        let all = world(&computers);
        let (mut card, form) = loose(&computers);
        let r = form.lead.name;
        assert_eq!(card.at(&form, f64::from(r.x + r.width / 2), f64::from(r.y + r.height / 2)), Some(Part::Computer));
        assert!(matches!(card.press(&all, room(), Part::Computer, &form), Outcome::Menu(Part::Computer, under) if under == r));
        assert!(card.finder.is_none());
        let said = card.describe(&all, room());
        assert!(said.lines().any(|line| line.starts_with("chip computer ") && line.ends_with(" This Mac")) && !said.contains("chip project"), "{said}");
        for _ in 0..12 {
            card.tab(false, &form, 2.);
            assert_ne!(card.focus, Part::Project);
        }
        // Where there is one computer there is nothing to choose.
        let (card, form) = loose(&one());
        let r = form.lead.name;
        assert_eq!(card.at(&form, f64::from(r.x + r.width / 2), f64::from(r.y + r.height / 2)), None);
    }

    #[test]
    fn the_page_in_a_projects_own_window_says_the_project_and_offers_no_other() {
        let (bar, mut card) = (bar(), opened());
        let own = Room { whole: false, ..room() };
        let (there, form) = (card.form(&alone(&card, &bar), room()), card.form(&alone(&card, &bar), own));
        assert!(there.lead.kinds.is_some() && form.lead.kinds.is_none());
        let said = card.describe(&alone(&card, &bar), own);
        assert!(said.contains(" orbit\n") && !said.contains("chip project") && !said.contains("new-kind"), "{said}");
        let middle = |r: Rect| (f64::from(r.x + r.width / 2), f64::from(r.y + r.height / 2));
        let ((x, y), (own_x, own_y)) = (middle(there.lead.name), middle(form.lead.name));
        assert_eq!((card.at(&there, x, y), card.at(&form, own_x, own_y)), (Some(Part::Project), None));
        for _ in 0..12 {
            card.tab(false, &form, 2.);
            assert!(!matches!(card.focus, Part::Project | Part::Kind(_) | Part::Computer), "{:?}", card.focus);
        }
    }

    #[test]
    fn the_card_stands_where_it_stands_whatever_is_written_and_the_conversations_give_way_before_the_heading() {
        let (bar, mut card) = (bar(), opened());
        let form = card.form(&alone(&card, &bar), room());
        // As wide as it gets and as high as it is empty, its middle at so
        // much of the main area.
        assert_eq!((form.card.rect.width, form.card.rect.height), (660 * 2, 191 * 2));
        let middle = f64::from(form.card.rect.y + form.card.rect.height / 2 - room().area.y);
        assert!((middle - f64::from(room().area.height) * page::MIDDLE).abs() <= 1., "{middle}");
        let lead = form.lead.rect;
        // Three conversations under it do not move it, nor does what is
        // written.
        let talk = |n: u64| Conversation { agent: "claude".into(), id: n.to_string(), title: format!("Task {n}"), folder: "/work/orbit".into(), used: n, chat: false, running: false, terminal: None, profile: String::new(), listed: true, journal: false, branch: String::new(), went: None };
        card.recent.rows = (1..=3).map(talk).collect();
        let form = card.form(&alone(&card, &bar), room());
        assert_eq!((form.lead.rect, form.under.as_ref().map(under::Under::shown)), (lead, Some(3)));
        let empty = form.card.rect.height;
        card.composer.set("One\ntwo\nthree\nfour\nfive");
        let form = card.form(&alone(&card, &bar), room());
        assert!(form.card.rect.height > empty && form.lead.rect == lead, "{} {:?}", form.card.rect.height, form.lead.rect);
        card.composer.set("");
        // Lower, the conversations give way, the last of them first, and
        // the heading stands where it stands with none.
        let low = |height: i32| Room { area: Rect { height, ..room().area }, ..room() };
        let mut fewer = false;
        for height in (500..=1500).rev().step_by(10) {
            card.recent.rows.clear();
            let without = card.form(&alone(&card, &bar), low(height)).lead.rect;
            card.recent.rows = (1..=3).map(talk).collect();
            let form = card.form(&alone(&card, &bar), low(height));
            let rows = form.under.as_ref().map_or(0, under::Under::shown);
            assert_eq!(form.lead.rect, without, "{height}");
            fewer |= (1..3).contains(&rows);
        }
        assert!(fewer);
        // Lower still, the heading rises toward the margin; written to the
        // most, the card pushes it up before anything of it leaves the page.
        assert!(card.form(&alone(&card, &bar), low(500)).lead.rect.y < lead.y);
        card.composer.set(&["A line"; 12].join("\n"));
        for height in (1000..=1500).rev().step_by(10) {
            let form = card.form(&alone(&card, &bar), low(height));
            let (foot, bottom) = (form.card.rect.y + form.card.rect.height, low(height).area.y + low(height).area.height);
            assert!(form.most == 0 && foot <= bottom, "{height}: {foot} {}", form.most);
        }
    }

    #[test]
    fn the_empty_field_asks_by_who_does_it_and_says_that_at_names_a_file_where_there_are_files_to_name() {
        let mut card = opened();
        assert_eq!((card.asks().as_str(), card.second().as_deref()), ("What should Claude Code do?", Some("@ names a file")));
        // A computer of before 0.19 names no files.
        card.uploads = false;
        assert_eq!(card.second(), None);
        // A plain Terminal does nothing it is told: the words are its name.
        card.agent = String::new();
        assert_eq!((card.asks().as_str(), card.second()), ("Name it, if you like", None));
        // Nor does an agent that takes no first message.
        (card.agent, card.tasks) = ("claude".into(), false);
        assert_eq!((card.asks().as_str(), card.second()), ("Name it, if you like", None));
    }

    /// What its server told of a repository holds while that is on its way:
    /// the halves say the same before and after the press.
    #[test]
    fn the_halves_of_a_repository_name_its_branch_also_while_it_is_cloned() {
        use crate::app::new_work::{Repo, repository_key, told};
        let (bar, mut card) = (bar(), opened());
        let typed = "https://github.com/ada/gum";
        let repo = Repo { site: crate::projects::address::pasted(typed).unwrap(), typed: typed.into() };
        card.aim.on = On::Repository(repo.clone());
        assert_eq!(halves(&card, &bar), says(&[("folder", true, "Project Folder", "On its default branch"), ("branch", false, "New Branch", "From its default branch, in a folder of its own")]));
        let look = told::Look::read(r#"{"version":1,"state":"open","default":"trunk","folder":"/x"}"#).unwrap();
        card.asked.look = Some(("local".into(), repository_key(&repo), look));
        let named = says(&[("folder", true, "Project Folder", "On trunk"), ("branch", false, "New Branch", "From trunk, in a folder of its own")]);
        assert_eq!(halves(&card, &bar), named);
        card.aim.began("c1");
        assert_eq!((card.aim.on.clone(), halves(&card, &bar)), (On::Arriving("c1".into()), named));
    }

    #[test]
    fn both_halves_are_there_with_what_each_does_to_the_files_and_one_alone_says_why() {
        let (mut bar, mut card) = (bar(), opened());
        // Nothing chosen: the project's own folder.
        assert_eq!(halves(&card, &bar), says(&[("folder", true, "Project Folder", "On main, in your own files"), ("branch", false, "New Branch", "From main, in a folder of its own")]));
        card.changed = Some(3);
        assert_eq!(halves(&card, &bar)[0].3, "On main, with your 3 uncommitted files");
        // A new branch: named after the words once there are some.
        card.choose(Place::Fresh);
        assert_eq!(halves(&card, &bar), says(&[("folder", false, "Project Folder", "On main, with your 3 uncommitted files"), ("branch", true, "New Branch", "Named after your task, from main")]));
        // An issue written there by its number is in the branch's name.
        card.composer.set("Fix #41. Find the cause first.");
        assert_eq!(halves(&card, &bar)[1].3, "ms/fix-41 from main");
        card.composer.set("Find the cause of #41");
        assert_eq!(halves(&card, &bar)[1].3, "ms/find-the-cause-of-41 from main");
        // Where branches come from is kept while the other half is chosen.
        card.choose(Place::From("fix/scroll".into(), "Local branch".into()));
        card.choose(Place::Folder);
        assert_eq!(halves(&card, &bar)[1], says(&[("branch", false, "New Branch", "From fix/scroll, in a folder of its own")])[0]);
        // Not known yet, nothing is said of where one starts.
        card.known = Known::Nothing;
        card.kept_from = Place::Fresh;
        assert_eq!(halves(&card, &bar)[1].3, "In a folder of its own");
        card.choose(Place::Fresh);
        card.composer.set("");
        assert_eq!(halves(&card, &bar)[1].3, "Named after your task");

        // Without a commit and without Git there is one place, which nothing
        // chosen changes.
        card.known = told(vec![]);
        assert_eq!(halves(&card, &bar), says(&[("folder", true, "Project Folder", "It is empty, so there is no branch to start from.")]));
        assert_eq!(ordered(&card).place, Place::Folder);
        card.source.as_mut().unwrap().git = false;
        assert_eq!(halves(&card, &bar), says(&[("folder", true, "Project Folder", "In your own files. Without Git there are no branches.")]));
        // Who is on the way to the folder counts as at work there: three
        // quick starts are three, a Terminal only and one that failed none.
        let mut card = opened();
        let starting = |id: u64, agent: &str| crate::app::starts::Row { id, root: "/work/orbit".into(), project: "orbit".into(), name: String::new(), folder: "/work/orbit".into(), agent: agent.into(), profile: String::new(), far: None, failed: None };
        bar.starting = vec![starting(1, "Claude Code")];
        assert_eq!(halves(&card, &bar)[0].3, "Claude Code is at work there now");
        bar.starting.push(starting(2, "Codex"));
        assert_eq!(halves(&card, &bar)[0].3, "Claude Code and Codex are at work there now");
        bar.starting.push(starting(3, "Claude Code"));
        assert_eq!(halves(&card, &bar)[0].3, "3 agents are at work there now");
        bar.starting.extend([starting(4, ""), crate::app::starts::Row { failed: Some("It failed".into()), ..starting(5, "Codex") }, crate::app::starts::Row { folder: String::new(), ..starting(6, "Codex") }]);
        assert_eq!(halves(&card, &bar)[0].3, "3 agents are at work there now");
        // The same where it is the one place there is.
        card.known = told(vec![]);
        assert_eq!(halves(&card, &bar)[0].3, "3 agents are at work there now. It is empty, so there is no branch to start from.");
    }

    /// A row of orbit in the list.
    fn row(id: &str, folder: &str, branch: &str) -> Workspace {
        Workspace {
            id: id.into(),
            added: 0,
            root: "/work/orbit".into(),
            project: "orbit".into(),
            shared_prefix: 0,
            name: String::new(),
            folder: folder.into(),
            branch: branch.into(),
            git: true,
            own: true,
            deletable: false,
            terminals: vec![],
            setup: None,
            temp: false,
            keep_in: None,
            checkout: None,
            named: false,
            repositories: vec![],
        }
    }

    /// Of a project a checkout beside its own folder can be all there is in
    /// the list, as where one made by hand was opened. That is no project
    /// folder: a new branch is the one place then, and the page says why.
    #[test]
    fn a_checkout_is_never_taken_for_the_folder_of_a_project_that_is_not_in_the_list() {
        let mut bar = bar();
        bar.projects.named_workspaces = true;
        bar.projects.workspaces = vec![row("9c", "/work/orbit-lens", "fix-the-lens")];
        let source = Source::of(&bar.projects.workspaces[0], &bar);
        let mut card = opened();
        card.known = told(vec![base("fix-the-lens", "Current branch", 1), base("origin/main", DEFAULT, 2)]);
        (card.place, card.source) = (source.place(), Some(source));
        assert_eq!(halves(&card, &bar), says(&[("branch", true, "New Branch", "Named after your task, from main")]));
        assert_eq!((ordered(&card).place.clone(), ordered(&card).folder()), (Place::Fresh, ""));
        assert_eq!(noted(&card), Some(("orbit’s own folder is not in the list. Open it to start work there.".into(), false)));
        // The cross on the folder of a piece of work gives that one back.
        card.place = Place::Work(Work { id: "9c".into(), name: "fix-the-lens".into(), branch: "fix-the-lens".into(), folder: "/work/orbit-lens".into(), others: vec![] });
        assert_eq!((halves(&card, &bar)[0].0, noted(&card)), ("work", None));
        let form = card.form(&alone(&card, &bar), room());
        card.press(&alone(&card, &bar), room(), Part::Clear, &form);
        assert_eq!(halves(&card, &bar).iter().map(|half| half.0).collect::<Vec<_>>(), ["branch"]);
        // What shares the project's own folder stands for it as well.
        bar.projects.workspaces.push(Workspace { own: false, name: "Read the docs".into(), ..row("7f", "/work/orbit", "main") });
        let source = Source::of(&bar.projects.workspaces[0], &bar);
        assert_eq!((source.own(), source.place()), (("7f", "/work/orbit", "main"), Place::Folder));
    }

    /// The page can open on a row that has a branch and a folder of its own:
    /// a new branch starts from there, and the other place is the project's
    /// own folder all the same.
    #[test]
    fn the_projects_own_folder_is_offered_from_whichever_row_the_page_opens() {
        let mut bar = bar();
        bar.projects.workspaces = vec![row("9c", "/work/.trees/skip", "ms/skip-idle-frames"), row("7f", "/work/orbit", "main")];
        bar.starting = vec![crate::app::starts::Row { id: 1, root: "/work/orbit".into(), project: "orbit".into(), name: String::new(), folder: "/work/.trees/skip".into(), agent: "Codex".into(), profile: String::new(), far: None, failed: None }];
        let mut card = opened();
        // Its branches as they are read there: the one checked out first.
        card.known = told(vec![base("ms/skip-idle-frames", "Current branch", 1), base("origin/main", DEFAULT, 2)]);
        card.source = Some(Source::of(&bar.projects.workspaces[0], &bar));
        assert_eq!(halves(&card, &bar)[0], says(&[("folder", true, "Project Folder", "On main, in your own files")])[0]);
        assert_eq!(ordered(&card).folder(), "/work/orbit");
        assert_eq!(card.naming_key(), Some(vec![("7f".into(), String::new(), String::new())]));
        // A new branch goes on from the row's.
        card.choose(Place::Here);
        assert_eq!((ordered(&card).source.id.as_str(), halves(&card, &bar)[1].3.as_str()), ("9c", "Named after your task, from ms/skip-idle-frames"));
        assert_eq!(card.naming_key(), Some(vec![("9c".into(), "01".repeat(32), String::new())]));
        // From a commit the files are those of the branch checked out there.
        card.choose(Place::Commit("1f13b37c0".into(), "Skip them".into()));
        assert_eq!(card.naming_key(), Some(vec![("9c".into(), "01".repeat(32), String::new())]));
        // The project's own row is both at once.
        let own = Source::of(&bar.projects.workspaces[1], &bar);
        assert_eq!((own.own(), own.own.is_none()), (("7f", "/work/orbit", "main"), true));
    }

    /// The count of files that are not committed is asked for once the
    /// branches are there, as its computer does only so many such things at
    /// once, and none of one project is ever said of another.
    #[test]
    fn files_not_committed_are_counted_after_the_branches_and_for_one_project_alone() {
        let (bar, mut card) = (bar(), opened());
        for known in [Known::Nothing, Known::Reading(mpsc::channel().1), Known::Failed(Issue::Offline)] {
            card.known = known;
            card.count();
            assert!(card.counting.is_none());
        }
        card.known = told(vec![base("main", "Current branch", 1)]);
        card.count();
        assert!(card.counting.take().is_some());
        // An answer on its way for the last project goes with it.
        let (tell, answer) = mpsc::channel();
        (card.counting, card.changed) = (Some(answer), Some(2));
        card.leave_project();
        assert!(tell.send(Ok(r#"{"changed":3}"#.into())).is_err() && !card.poll_count());
        assert_eq!(halves(&card, &bar)[0].3, "On main, in your own files");
        let (tell, answer) = mpsc::channel();
        card.counting = Some(answer);
        tell.send(Ok(r#"{"changed":3}"#.into())).unwrap();
        assert!(card.poll_count() && halves(&card, &bar)[0].3 == "On main, with your 3 uncommitted files");
    }

    #[test]
    fn the_folder_of_work_that_is_there_already_is_one_half_until_its_cross_brings_the_two_back() {
        let (bar, card) = (bar(), opened());
        let work = Work { id: "9c".into(), name: "Skip idle frames".into(), branch: "ms/skip-idle-frames".into(), folder: "/work/.trees/skip".into(), others: vec![] };
        let mut card = card.with_work(work.clone());
        assert_eq!(halves(&card, &bar), says(&[("work", true, "Skip idle frames", "On ms/skip-idle-frames, in the folder it already has")]));
        assert_eq!((ordered(&card).place.clone(), ordered(&card).folder(), ordered(&card).branch), (Place::Work(work), "/work/.trees/skip", None));
        // "@" names that folder's files, and there are no details to open.
        assert_eq!(card.naming_key(), Some(vec![("9c".into(), String::new(), String::new())]));
        card.turn_details(&alone(&card, &bar), room());
        assert!(!card.options && matches!(card.place, Place::Work(_)));
        let form = card.form(&alone(&card, &bar), room());
        let clear = form.card.halves[0].clear.unwrap();
        assert_eq!(card.at(&form, f64::from(clear.x + 2), f64::from(clear.y + 2)), Some(Part::Clear));
        // Beside the × nothing is chosen by a press: it is the only one.
        assert_eq!(card.at(&form, f64::from(form.card.halves[0].rect.x + 8), f64::from(clear.y + 2)), None);
        card.press(&alone(&card, &bar), room(), Part::Clear, &form);
        assert_eq!(halves(&card, &bar).iter().map(|half| (half.0, half.1)).collect::<Vec<_>>(), [("folder", true), ("branch", false)]);
        // To the place the project's work goes to, as the page opens with.
        let mut card = card.with_work(Work { id: "9c".into(), name: "Skip idle frames".into(), branch: String::new(), folder: "/work/.trees/skip".into(), others: vec![] });
        assert_eq!(halves(&card, &bar)[0].3, "In the folder it already has");
        card.source.as_mut().unwrap().in_folder = Some(false);
        card.press(&alone(&card, &bar), room(), Part::Clear, &form);
        assert_eq!(card.place, Place::Fresh);
    }

    #[test]
    fn a_press_on_a_half_chooses_it_and_the_keys_go_back_to_the_words() {
        let (bar, mut card) = (bar(), opened());
        let form = card.form(&alone(&card, &bar), room());
        let part = |card: &NewWorkspace, n: usize| {
            let r = card.form(&alone(card, &bar), room()).card.halves[n].rect;
            card.at(&card.form(&alone(card, &bar), room()), f64::from(r.x + r.width / 2), f64::from(r.y + 4))
        };
        assert_eq!((part(&card, 0), part(&card, 1)), (Some(Part::Folder), Some(Part::NewBranch)));
        card.focus = Part::NewBranch;
        card.press(&alone(&card, &bar), room(), Part::NewBranch, &form);
        assert_eq!((card.place.clone(), card.focus), (Place::Fresh, Part::Words));
        card.press(&alone(&card, &bar), room(), Part::Folder, &form);
        assert_eq!((card.place.clone(), card.focus), (Place::Folder, Part::Words));
        assert!(ordered(&card).branch.is_none() && ordered(&card).place == Place::Folder);
    }

    #[test]
    fn the_details_open_on_a_new_branch_with_the_keys_in_its_name_and_go_again() {
        let (bar, mut card) = (bar(), opened());
        card.rules = options::Asked::Got(Ok(options::Rules { pattern: "ms/{name}".into(), user: String::new(), naming: true, withheld: vec![] }));
        // From the project's folder too: a new branch is chosen then.
        card.turn_details(&alone(&card, &bar), room());
        assert_eq!((card.place.clone(), card.options, card.focus), (Place::Fresh, true, Part::Branch));
        let form = card.form(&alone(&card, &bar), room());
        let opts = form.options.as_ref().unwrap();
        // Under the card, its right end at the card's.
        assert_eq!((opts.frame.x + opts.frame.width, opts.frame.y), (form.card.rect.x + form.card.rect.width, form.card.rect.y + form.card.rect.height + 14));
        assert_eq!((opts.frame.width, opts.labels.iter().map(|(_, label)| *label).collect::<Vec<_>>()), (470 * 2, vec!["Branch Name", "Start From", "Name", "Setup"]));
        // Tab goes through its rows as they stand, from the branch's half.
        let mut order = vec![];
        for _ in 0..14 {
            order.push(card.focus);
            card.tab(false, &form, 2.);
        }
        assert_eq!(order[..5], [Part::Branch, Part::From, Part::Name, Part::Settings, Part::Default]);
        assert_eq!(order[5..], [Part::Kind(Kind::Existing), Part::Project, Part::Words, Part::Agent, Part::Form(true), Part::Start, Part::Folder, Part::NewBranch, Part::Details]);
        card.tab(true, &form, 2.);
        assert_eq!(card.focus, Part::Details, "back from the name as it came");
        // A name written there is the branch's, and one Git takes for none
        // says why and starts nothing.
        card.branch_name.value = "fix/idle".into();
        assert_eq!((card.halves(&alone(&card, &bar))[1].says.words().as_str(), ordered(&card).branch.as_deref()), ("fix/idle from main", Some("fix/idle")));
        card.branch_name.value = "fix idle..".into();
        assert!(noted(&card).is_some_and(|(_, wrong)| wrong));
        // The button leads to it, from wherever the keys are.
        assert_eq!(step(&card).as_deref(), Some("Change the Name"));
        card.close_options();
        assert!(matches!(card.press(&alone(&card, &bar), room(), Part::Start, &form), Outcome::Stay));
        assert_eq!((card.options, card.focus), (true, Part::Branch));
        card.branch_name.value.clear();
        // The same keys put it away; the branch stays chosen.
        card.focus = Part::Name;
        card.turn_details(&alone(&card, &bar), room());
        assert_eq!((card.options, card.focus, card.place.clone()), (false, Part::Words, Place::Fresh));
        // Choosing the project's folder puts it away as well.
        card.turn_details(&alone(&card, &bar), room());
        card.choose(Place::Folder);
        assert!(!card.options && card.form(&alone(&card, &bar), room()).options.is_none());
        // Without branches there is nothing to open.
        card.known = told(vec![]);
        card.turn_details(&alone(&card, &bar), room());
        assert!(!card.options && card.place == Place::Folder);
    }

    /// Every part of the card that is pressed or read, by a word.
    fn parts(form: &page::Form) -> Vec<(String, Rect)> {
        let card = &form.card;
        let mut all = vec![("plus".to_owned(), card.plus), ("agent".to_owned(), card.agent), ("start".to_owned(), card.start)];
        if let Some((whole, _)) = &card.forms {
            all.push(("forms".into(), *whole));
        }
        all.extend(card.halves.iter().map(|laid| (laid.half.title.clone(), laid.rect)));
        all
    }

    #[test]
    fn nothing_of_the_card_lies_over_another_part_or_leaves_it_however_narrow_the_page_is() {
        let (bar, mut card) = (bar(), opened());
        let profile = |title: &str| Profile { id: "claude".into(), title: title.into(), name: title.into(), model: "claude-opus-5-6".into(), effort: "high".into(), ..Profile::default() };
        let low = |used: f32| Told::Left(crate::usage::Usage { windows: vec![crate::usage::Window { kind: crate::usage::Kind::FiveHours, scope: String::new(), used, resets: Some(4_102_444_800), binds: true }], ..Default::default() }, Some(0));
        card.models = true;
        for title in ["Claude Code", "Claude Code · The Account of the Whole Team"] {
            (card.profiles, card.profile, card.choice) = (Some(vec![profile(title)]), "claude".into(), Choice { model: "claude-opus-5-6".into(), effort: "high".into(), ..Default::default() });
            for used in [10., 81., 100.] {
                card.connection.keep("claude", Some(low(used)), None);
                for place in [Place::Folder, Place::Fresh] {
                    card.choose(place);
                    for words in ["", "Skip the frames of panes that nobody sees and measure what is left of them"] {
                        card.composer.set(words);
                        for width in [262, 300, 340, 360, 414, 470, 520, 600, 716, 900, 1096, 1800] {
                            let form = card.form(&alone(&card, &bar), narrow(width));
                            let said = format!("{title} {used} {width} {words}: {}", card.describe(&alone(&card, &bar), narrow(width)));
                            let r = form.card.rect;
                            assert!(r.x >= room().area.x + 28 * 2 && r.x + r.width <= room().area.x + width * 2 - 28 * 2 + 1, "{said}");
                            let parts = parts(&form);
                            for (n, (name, a)) in parts.iter().enumerate() {
                                assert!(a.width > 0 && a.x >= r.x && a.y >= r.y && a.x + a.width <= r.x + r.width && a.y + a.height <= r.y + r.height, "{name} leaves the card: {said}");
                                for (other, b) in &parts[n + 1..] {
                                    let over = a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;
                                    assert!(!over, "{name} over {other}: {said}");
                                }
                            }
                            // The two halves are as wide and as high as each
                            // other, one beside the other as long as their
                            // titles have room, and their words stay in them.
                            let [folder, branch] = &form.card.halves[..] else { panic!("{said}") };
                            assert_eq!((folder.rect.height, folder.rect.width), (branch.rect.height, branch.rect.width), "{said}");
                            assert_eq!(folder.rect.y == branch.rect.y, width >= 414, "{said}");
                            // How it opens can be chosen in all but the
                            // narrowest window the list stands beside.
                            assert!(form.card.forms.is_some() || width < 300, "{said}");
                            for laid in [folder, branch] {
                                assert!(laid.inside(), "{said}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn no_line_of_a_sentence_begins_or_ends_with_the_blank_it_was_broken_at() {
        let words = "Works in /tmp/lab/Orbit itself, on studio-in-the-cellar-behind-the-kitchen. Without Git there are no branches.";
        for room in 60..500 {
            let lines = super::card::wrapped(Style::Entry, words, room, 1.);
            assert!(lines.iter().all(|line| !line.is_empty() && line.trim() == line), "{room}: {lines:?}");
            assert_eq!(lines.concat().replace(' ', ""), words.replace(' ', ""));
        }
    }

    #[test]
    fn narrow_the_model_goes_from_the_line_first_then_the_arrow_of_start() {
        let (bar, mut card) = (bar(), opened());
        card.models = true;
        card.connection.listed("claude", vec![crate::models::Model { id: "claude-opus-5-6".into(), label: "Opus 5.6".into(), efforts: vec!["high".into()], default: String::new() }]);
        let plan = Told::Left(crate::usage::Usage { windows: vec![crate::usage::Window { kind: crate::usage::Kind::FiveHours, scope: String::new(), used: 81., resets: None, binds: true }], ..Default::default() }, Some(0));
        let own = Profile { id: "claude".into(), title: "Claude Code".into(), model: "claude-opus-5-6".into(), effort: "high".into(), ..Profile::default() };
        (card.profiles, card.profile, card.choice) = (Some(vec![own]), "claude".into(), Choice { model: "claude-opus-5-6".into(), effort: "high".into(), ..Default::default() });
        card.connection.keep("claude", Some(plan), None);
        let chip = |card: &NewWorkspace, width: i32| card.form(&alone(card, &bar), narrow(width)).card.chip.says();
        assert_eq!(chip(&card, 1096), "Claude Code | Opus 5.6 · High | 19% left");
        assert_eq!(chip(&card, 540), "Claude Code | 19% left");
        // Where the window is 760 wide beside the list, who it is and how it
        // opens are there: the chip's tip has the rest.
        assert_eq!((chip(&card, 470), card.form(&alone(&card, &bar), narrow(470)).card.forms.is_some()), ("Claude Code".to_owned(), true));
        // Its plan with much left is not said here: the chip's tip has it.
        card.connection.keep("claude", Some(Told::Left(crate::usage::Usage { windows: vec![crate::usage::Window { kind: crate::usage::Kind::FiveHours, scope: String::new(), used: 40., resets: None, binds: true }], ..Default::default() }, Some(0))), None);
        assert_eq!(chip(&card, 1096), "Claude Code | Opus 5.6 · High");
        assert_eq!(card.agent_tip().as_deref(), Some("Claude Code in a Terminal, with Opus 5.6 · High · 60% left"));
    }

    #[test]
    fn a_plan_used_up_says_until_when_and_who_starts_instead_where_somebody_does() {
        let (bar, mut card) = (bar(), opened());
        card.models = true;
        let of = |id: &str, agent: Agent, title: &str, fallback: &str| Profile { id: id.into(), agent, title: title.into(), fallback: fallback.into(), model: "one".into(), ..Profile::default() };
        card.profiles = Some(vec![of("claude", Agent::Claude, "Claude Code", "codex"), of("codex", Agent::Codex, "Codex", "")]);
        (card.profile, card.choice) = ("claude".into(), Choice { model: "one".into(), ..Default::default() });
        let resets = new_tab_now() + 1200;
        let up = |used: f32| Told::Left(crate::usage::Usage { windows: vec![crate::usage::Window { kind: crate::usage::Kind::FiveHours, scope: String::new(), used, resets: Some(resets), binds: true }], ..Default::default() }, Some(0));
        card.connection.keep("claude", Some(up(100.)), None);
        let until = card::until_says(Some(resets));
        assert!(until.starts_with(" until "), "{until}");
        assert_eq!(card.chip().says(), format!("Claude Code | used up{until}"), "no model beside it");
        assert_eq!(card.note(&bar), Some(Says::plain(format!("Claude Code’s plan is used up{until}. Codex starts instead."))));
        // It starts all the same: the window asks the computer who does.
        assert!(ready(&card));
        // The other's is used up too, or there is none: nobody is named.
        card.connection.keep("codex", Some(up(100.)), None);
        assert_eq!(card.note(&bar), None);
        card.connection.keep("codex", None, None);
        card.profiles.as_mut().unwrap()[0].fallback.clear();
        assert_eq!(card.note(&bar), None);
    }

    #[test]
    fn codex_in_a_terminal_says_that_its_commands_go_without_the_projects_variables_after_what_comes_first() {
        let (bar, mut card) = (bar(), opened());
        let of = |id: &str, agent: Agent, title: &str, fallback: &str| Profile { id: id.into(), agent, title: title.into(), fallback: fallback.into(), ..Profile::default() };
        card.profiles = Some(vec![of("claude", Agent::Claude, "Claude Code", ""), of("codex", Agent::Codex, "Codex", "claude"), of("codex@alone", Agent::Codex, "Codex · Alone", "")]);
        card.chat_agents.push("codex".into());
        card.take_profile("codex".into());
        card.chat = false;
        assert_eq!(card.note(&bar), None, "its settings are not read yet");
        card.rules = options::Asked::Got(Ok(options::Rules { pattern: "ms/{name}".into(), user: String::new(), naming: true, withheld: vec!["codex".into()] }));
        let says = Some(Says::plain("Codex’s commands in a Terminal go without this project’s variables. In a chat they have them."));
        assert_eq!(card.note(&bar), says);
        assert!(ready(&card));
        // Told an effort, it runs them by itself.
        card.choice.effort = "high".into();
        assert_eq!(card.note(&bar), None);
        card.choice.effort.clear();
        card.chat = true;
        assert_eq!(card.note(&bar), None);
        card.chat = false;
        for other in ["claude", "codex@alone", ""] {
            card.take_profile(other.into());
            assert_eq!(card.note(&bar), None, "{other}");
        }
        card.take_profile("codex".into());
        // Where another starts instead, that is what there is to say.
        let window = crate::usage::Window { kind: crate::usage::Kind::FiveHours, scope: String::new(), used: 100., resets: Some(new_tab_now() + 1200), binds: true };
        card.connection.keep("codex", Some(Told::Left(crate::usage::Usage { windows: vec![window], ..Default::default() }, Some(0))), None);
        assert!(card.note(&bar).is_some_and(|note| note.words.ends_with(" Claude Code starts instead.")));
        card.profiles.as_mut().unwrap()[1].fallback.clear();
        assert_eq!(card.note(&bar), says);
    }

    /// Words that wait under those on the page are said wherever nothing is
    /// in the way of a start, before what the page makes; what stands in the
    /// way of one comes first.
    #[test]
    fn words_that_wait_under_those_on_the_page_are_said_before_what_it_makes() {
        let computers = four();
        let world = world(&computers);
        let mut card = opened();
        card.aim = Aim::default();
        card.aim.computer(&world, "local");
        card.aim.begin_named("bulut");
        let says = |card: &NewWorkspace| card.says(&world);
        let before = says(&card);
        assert!(before.words.starts_with("A new folder") && !before.stops(), "{before:?}");
        card.tell_kept(Some(("Your earlier draft is kept.".into(), false)));
        assert_eq!(says(&card), Says::plain("Your earlier draft is kept."));
        card.aim.begin_named("!!!");
        assert_eq!(says(&card).words, "Name it with a letter or a digit.");
        card.aim.begin_named("bulut");
        card.tell_kept(None);
        assert_eq!(says(&card), before);
    }

    fn new_tab_now() -> u64 {
        crate::app::new_tab::now()
    }

    #[test]
    fn with_the_computer_gone_the_words_stay_and_nothing_starts_until_it_is_back() {
        let (bar, mut card) = (bar(), opened());
        let off = |card: &NewWorkspace| {
            let mut world = alone(card, &bar);
            world.0[0].link = Link::Off;
            card.says(&world)
        };
        card.connection.follow(true);
        assert!(ready(&card));
        card.connection.follow(false);
        card.composer.set("Fix the login");
        let says = off(&card);
        assert_eq!((says.words.as_str(), says.bad, card.next(&says)), ("Not connected.", true, Some(("Connect".to_owned(), Do::Connect))));
        assert!(!ready(&card));
        card.connection.follow(true);
        assert!(ready(&card) && noted(&card).is_none() && card.composer.text() == "Fix the login");
    }

    #[test]
    fn it_goes_on_from_the_branch_its_computer_told_not_from_what_the_list_still_says() {
        let mut card = card(true, true);
        (card.source.as_mut().unwrap().branch, card.place) = ("fix/scroll".into(), Place::Here);
        assert_eq!(card.base_says(), "fix/scroll");
        // Back on main since the list last heard.
        card.known = told(vec![base("main", "Current branch", 1), base("fix/scroll", "Local branch", 2)]);
        assert_eq!((card.base_says().as_str(), card.base().unwrap().key), ("main", [1; 32]));
        // On no branch, the commit is said.
        card.known = told(vec![base("HEAD", "Current branch", 3), base("origin/main", DEFAULT, 1)]);
        assert_eq!(card.base_says(), "1f13b37c0");
        card.place = Place::Folder;
        assert_eq!(halves(&card, &bar())[0].3, "On commit 1f13b37c0, in your own files");
        // Nothing committed yet: no branch can start.
        card.known = told(vec![]);
        assert!(!card.branching() && card.base_says().is_empty());
    }

    /// A folder does not go with the words: it is named in them, or, where the
    /// work is on another computer, which has none there, that is said. A file
    /// put in once more gets its place among words that came since, and goes
    /// once.
    #[test]
    fn a_folder_is_named_in_the_words_and_a_file_goes_once() {
        let folder = std::env::temp_dir().join(format!("moonship-put-in-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("my parts")).unwrap();
        std::fs::write(folder.join("notes.txt"), "one").unwrap();
        let [parts, notes, gone] = ["my parts", "notes.txt", "gone.txt"].map(|name| folder.join(name).display().to_string());
        let mut card = card(true, true);
        let puts_in = |card: &mut NewWorkspace, path: &String| {
            card.attach_files(std::slice::from_ref(path));
            (card.composer.files.len(), card.composer.text().to_owned(), card.says.take().map(|(says, _)| says))
        };
        assert_eq!(puts_in(&mut card, &notes), (1, String::new(), None));
        let named = format!("@\"{parts}\" ");
        assert_eq!(puts_in(&mut card, &parts), (1, named.clone(), None));
        let (files, words, says) = puts_in(&mut card, &notes);
        assert!((files, says) == (1, None) && words.starts_with(&named) && words.contains("[notes.txt]"), "{words}");
        assert_eq!(puts_in(&mut card, &notes), (1, words.clone(), Some("notes.txt goes along already.".into())));
        assert_eq!(puts_in(&mut card, &gone), (1, words.clone(), Some("gone.txt could not be read, and does not go with the words.".into())));
        card.connection = Connection::new(Some(crate::bridge::Destination::other("workbench")), true);
        assert_eq!(puts_in(&mut card, &parts), (1, words, Some("my parts is a folder of this computer: only files go with the words.".into())));
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_folder_chosen_at_its_computer_is_named_in_the_words() {
        let mut card = card(true, true);
        assert_eq!(card.names_folders(), "Add a Folder’s Path…");
        card.names("/work/orbit/my parts/");
        assert_eq!(card.composer.text(), "@\"/work/orbit/my parts\" ");
        card.connection = Connection::new(Some(crate::bridge::Destination::other("workbench")), true);
        assert_eq!((card.names_folders().as_str(), card.takes_folders()), ("Add a Folder’s Path on workbench…", false));
    }

    #[test]
    fn a_key_pasted_alone_stands_in_the_words_by_its_name_and_goes_beside_them() {
        const KEY: &str = "npm_QX7TzLm20PaWcVb8RkYe41HsNdUfGiJo35Mn";
        let mut card = card(true, true);
        (card.agents, card.agent) = (vec!["claude".into()], "claude".into());
        assert!(!card.pastes_key("npm run build") && card.pastes_key(&format!("{KEY}\n")));
        let order = ordered(&card);
        assert_eq!((order.words.trim(), order.keys.len()), ("⟦NPM_TOKEN⟧", 1));
        assert!(card.draft().keys == order.keys && card.key_gone().is_none());
        // A computer before 0.54 takes none apart from the words.
        card.start_keys = false;
        assert!(!card.pastes_key(KEY));
    }

    #[test]
    fn files_wait_for_an_agent_to_go_to_and_count_in_the_first_message() {
        let mut card = card(true, true);
        card.agents = vec!["claude".into()];
        let file = |name: &str, path: &str| File { name: name.into(), kind: "text/plain".into(), bytes: 3, path: path.into(), id: None, sent: 0, failed: None, asking: None, there: false, pasted: None, jpeg: None, mark: None, changed: None };
        card.composer.files = vec![file("notes.txt", "/tmp/a b/notes.txt")];
        // The shell takes no first message: the files would go nowhere.
        assert!(!ready(&card));
        assert_eq!(noted(&card), Some(("Choose an agent for the files to go to.".into(), true)));
        assert_eq!(step(&card).as_deref(), Some("Choose an Agent…"));
        card.agent = "claude".into();
        assert!(ready(&card) && noted(&card).is_none());
        let order = ordered(&card);
        assert!(order.task && order.words.is_empty() && order.files == ["/tmp/a b/notes.txt"]);
        assert_eq!(crate::app::starts::behind("Fix it\n", &order.files), "Fix it /tmp/a\\ b/notes.txt");
        // In a Terminal the paths count in the first message's length.
        card.composer.editor.field.value = "x".repeat(crate::projects::TASK_LIMIT - 5);
        assert_eq!(step(&card).as_deref(), Some("Shorten It"));
        // That step gives the keys to the words, and says it whatever the
        // last start came to.
        (card.focus, card.says) = (Part::Agent, Some(("The name is taken.".into(), true)));
        assert_eq!(step(&card).as_deref(), Some("Shorten It"));
        let bar = bar();
        assert!(matches!(card.does(&alone(&card, &bar), room(), Do::Shorten), Outcome::Stay));
        assert_eq!(card.focus, Part::Words);
        card.says = None;
        card.composer.files.clear();
        assert!(ready(&card));
    }

    // The agent chip had a menu of its own, the agents, the form, models
    // and efforts; the agent picker offers them now, and Chat | Terminal
    // stands beside the chip. What the page starts is the same.
    #[test]
    fn an_agent_that_can_be_a_chat_has_chat_and_terminal_beside_its_chip_and_what_the_picker_is_told() {
        let (bar, mut card) = (bar(), opened());
        let forms = |card: &NewWorkspace| card.form(&alone(card, &bar), room()).card.forms.is_some();
        card.agent = "codex".into();
        assert_eq!((card.chip().says(), card.form_shown(), forms(&card), card.chosen().profile.as_deref()), ("Codex".to_owned(), None, false, Some("codex")));
        card.agent = "claude".into();
        assert_eq!((card.chip().says(), ordered(&card).chat, card.form_shown(), forms(&card)), ("Claude Code".to_owned(), false, Some(false), true));
        // A press on the other asks for it: the choice is every start's, so
        // the window keeps it; on the one that holds nothing happens.
        let form = card.form(&alone(&card, &bar), room());
        assert!(matches!(card.press(&alone(&card, &bar), room(), Part::Form(true), &form), Outcome::Form(true)));
        assert!(matches!(card.press(&alone(&card, &bar), room(), Part::Form(false), &form), Outcome::Stay));
        card.chat = true;
        assert_eq!((card.chip().says(), ordered(&card).chat, card.form_shown()), ("Claude Code".to_owned(), true, Some(true)));
        // A shell is no chat, whatever was chosen for agents.
        card.agent = String::new();
        assert!(!ordered(&card).chat && !forms(&card));
        assert_eq!((card.chip().says(), card.chosen().profile), ("Terminal Only".to_owned(), None));
    }

    #[test]
    fn a_profile_its_computer_read_as_signed_out_says_so_and_return_is_to_sign_it_in() {
        let mut card = card(true, true);
        let profile = Profile { id: "claude".into(), title: "Claude Code".into(), model: "claude-opus-5-6".into(), ..Profile::default() };
        (card.agents, card.agent, card.profile, card.profiles) = (vec!["claude".into()], "claude".into(), "claude".into(), Some(vec![profile]));
        // A computer that told nothing of it: it starts as ever.
        assert!(card.signed_out().is_none() && noted(&card).is_none());
        assert_eq!(card.chip().says(), "Claude Code");
        card.connection.keep("claude", Some(Told::Problem(Problem::SignedOut)), None);
        assert_eq!(card.signed_out().map(|profile| profile.id.as_str()), Some("claude"));
        assert_eq!(card.chip().says(), "Claude Code | Sign in");
        assert_eq!(card.note(&bar()), Some(Says::warns("Not signed in.").next("Sign In…", Do::AgentSignIn)));
        // What is written waits, which the page says.
        card.composer.set("Fix the login");
        assert_eq!(card.note(&bar()), Some(Says::warns("Not signed in. Your words wait here.").next("Sign In…", Do::AgentSignIn)));
        // Once a Return opened its sign-in, the page says that it did; of
        // another profile it says nothing of the kind.
        let card = card.signing_in(Some("claude"));
        assert_eq!(noted(&card), Some((format!("Finish the sign-in in its Terminal, then press {}.", talk::send_key()), true)));
        let card = card.signing_in(Some("claude@work"));
        assert!(noted(&card).is_some_and(|(says, _)| says.starts_with("Not signed in. ")));
        // Signed in, it is the profile as ever.
        card.connection.keep("claude", Some(Told::Left(crate::usage::Usage { plan: "Max".into(), windows: vec![], ..Default::default() }, None)), None);
        assert!(card.signed_out().is_none());
        assert_eq!(card.chip().says(), "Claude Code");
    }

    #[test]
    fn a_profile_set_up_anew_while_the_page_is_open_starts_as_its_chip_then_says() {
        let work = |model: &str, effort: &str, arguments: &str| Profile {
            id: "claude@work".into(),
            agent: Agent::Claude,
            title: "Claude Code · Work".into(),
            name: "Work".into(),
            arguments: arguments.into(),
            home: String::new(),
            model: model.into(),
            effort: effort.into(),
            environment: vec![],
            program: String::new(),
            sign_in: String::new(),
            usage_of: String::new(),
            ..Profile::default()
        };
        let mut card = card(true, true);
        (card.agents, card.profiles) = (vec!["claude".into()], Some(vec![work("claude-opus-5-5", "high", "")]));
        card.take_profile("claude@work".into());
        let says = |card: &NewWorkspace| (card.choice.model.clone(), card.choice.effort.clone());
        let sent = |card: &NewWorkspace| (ordered(card).choice.model, ordered(card).choice.effort, ordered(card).default);
        assert_eq!(says(&card), ("claude-opus-5-5".into(), "high".into()));
        // Told as it was: nothing changes.
        assert!(!card.follow_profiles(Some(&[work("claude-opus-5-5", "high", "")])));
        // Another model since, from another window: the chip says it, and
        // the start names nothing, which starts the profile as it is.
        assert!(card.follow_profiles(Some(&[work("claude-sonnet-5", "", "")])));
        assert_eq!(says(&card), ("claude-sonnet-5".into(), String::new()));
        assert_eq!(sent(&card), (String::new(), String::new(), false));
        // Something else of it: the chip says what it said.
        assert!(!card.follow_profiles(Some(&[work("claude-sonnet-5", "", "--chrome")])));
        assert_eq!(card.chosen_profile().map(|profile| profile.arguments.as_str()), Some("--chrome"));
        // What was chosen on the page holds, and is what the start names.
        card.choice = Choice { model: "claude-haiku-5-5".into(), effort: "low".into(), ..Default::default() };
        assert!(!card.follow_profiles(Some(&[work("claude-opus-5-5", "max", "--chrome")])));
        assert_eq!(says(&card), ("claude-haiku-5-5".into(), "low".into()));
        assert_eq!(sent(&card), ("claude-haiku-5-5".into(), "low".into(), false));
        // Made the profile's default from here: the start says it all the
        // same until its computer lists it. No more so, or not kept there,
        // it holds on the page.
        card.hold_choice("claude@work");
        let set = |model: &str, effort: &str| Profile { just_set: true, ..work(model, effort, "--chrome") };
        assert!(!card.follow_profiles(Some(&[set("claude-haiku-5-5", "low")])));
        assert_eq!(sent(&card), ("claude-haiku-5-5".into(), "low".into(), false));
        assert!(!card.follow_profiles(Some(&[work("claude-haiku-5-5", "low", "--chrome")])));
        assert_eq!(sent(&card), (String::new(), String::new(), false));
        assert!(!card.follow_profiles(Some(&[work("claude-opus-5-5", "max", "--chrome")])));
        assert_eq!((says(&card), sent(&card)), (("claude-haiku-5-5".into(), "low".into()), ("claude-haiku-5-5".into(), "low".into(), false)));
        // The profile gone back to its own default, beside a page on
        // Default: that is said too, as its computer may still name one.
        let choice = std::mem::take(&mut card.choice);
        assert!(!card.follow_profiles(Some(&[set("", "")])));
        assert_eq!(sent(&card), (String::new(), String::new(), true));
        assert!(!card.follow_profiles(Some(&[work("claude-opus-5-5", "max", "--chrome")])));
        (card.choice, card.choice_held) = (choice, false);
        // Default chosen on the page, though the profile names a model
        // since: the start says so itself.
        card.choice = Choice::default();
        assert!(!card.follow_profiles(Some(&[work("claude-opus-5-5", "low", "--chrome")])));
        assert_eq!(sent(&card), (String::new(), String::new(), true));
        // Gone from its computer: the page stays as it was shown.
        assert!(!card.follow_profiles(Some(&[])));
        assert_eq!(card.chosen_profile().map(|profile| profile.id.as_str()), Some("claude@work"));
        // A computer that tells no profiles: nothing to follow.
        assert!(!card.follow_profiles(None));
    }

    #[test]
    fn what_is_drawn_as_an_icon_alone_or_cut_says_what_it_is_in_a_tip() {
        let (mut bar, mut card) = (bar(), opened());
        card.choose(Place::Fresh);
        card.composer.set("Skip the frames of panes that nobody sees");
        let tip = |card: &NewWorkspace, bar: &Bar, r: Rect| card.tip(f64::from(r.x + r.width / 2), f64::from(r.y + r.height / 2), &alone(card, bar), room());
        let form = card.form(&alone(&card, &bar), room());
        assert_eq!(tip(&card, &bar, form.card.plus).as_deref(), Some("Attach pictures or files"));
        // The branch's whole name, which a narrow half cuts, and the key
        // that opens its details.
        let details = form.card.halves[1].details.unwrap();
        let key = super::super::shortcuts::label(super::super::menus::Command::UseSelectionForFind);
        assert_eq!(tip(&card, &bar, details), Some(format!("{} from main: its name, where it starts and what runs first ({key})", card.branch_shown())));
        // Who is at work in the folder stands in the place of what happens
        // to the files: the tip has that.
        assert_eq!(tip(&card, &bar, form.card.halves[0].rect), None);
        bar.starting = vec![crate::app::starts::Row { id: 1, root: "/work/orbit".into(), project: "orbit".into(), name: String::new(), folder: "/work/orbit".into(), agent: "Codex".into(), profile: String::new(), far: None, failed: None }];
        assert_eq!(tip(&card, &bar, form.card.halves[0].rect).as_deref(), Some("On main, in your own files"));
    }

    #[test]
    fn the_chip_says_the_model_chosen_once_known_as_the_picker_chose_it() {
        use crate::models::{Choice, Model};
        let mut card = card(true, true);
        card.agents = vec!["claude".into(), "codex".into(), "agy".into()];
        card.chat_agents = vec!["claude".into()];
        card.agent = "claude".into();
        card.models = true;
        let bar = bar();
        let model = |id: &str, label: &str, efforts: &[&str]| Model { id: id.into(), label: label.into(), efforts: efforts.iter().map(|e| (*e).to_owned()).collect(), default: String::new() };
        let haiku = model("claude-haiku-5-5", "Haiku 5.5", &["low", "high"]);
        let opus = model("claude-opus-5-5", "Opus 5.5", &["low", "medium", "high", "xhigh", "max"]);
        card.connection.listed("claude", vec![haiku.clone(), opus.clone()]);
        card.connection.listed("codex", vec![]);
        assert_eq!(card.chip().says(), "Claude Code");
        card.connection.choose("claude", Choice { model: "claude-haiku-5-5".into(), effort: String::new(), ..Default::default() });
        assert_eq!(card.chip().says(), "Claude Code | Haiku 5.5");
        card.connection.choose("claude", Choice { model: "claude-haiku-5-5".into(), effort: "high".into(), ..Default::default() });
        assert_eq!(card.chip().says(), "Claude Code | Haiku 5.5 · High");
        assert_eq!((card.chosen().model, card.chosen().effort), ("claude-haiku-5-5".to_owned(), "high".to_owned()));
        // As a chat it says no more; the tip tells the form.
        card.chat = true;
        assert_eq!(card.chip().says(), "Claude Code | Haiku 5.5 · High");
        let chip = card.form(&alone(&card, &bar), room()).card.agent;
        let at = (f64::from(chip.x + chip.width / 2), f64::from(chip.y + chip.height / 2));
        assert_eq!(card.tip(at.0, at.1, &alone(&card, &bar), room()).as_deref(), Some("Claude Code as a chat, with Haiku 5.5 · High"));
        assert_eq!((ordered(&card).choice.model, ordered(&card).choice.effort), ("claude-haiku-5-5".to_owned(), "high".to_owned()));
        // Each agent has its own.
        card.agent = "codex".into();
        assert_eq!((card.chip().says(), ordered(&card).choice.model), ("Codex".to_owned(), String::new()));
        // A model gone from the list is as set again.
        card.agent = "claude".into();
        card.connection.listed("claude", vec![opus]);
        assert_eq!((card.chip().says(), ordered(&card).choice.model), ("Claude Code".to_owned(), String::new()));
        // Antigravity names a model with its level, as it lists them.
        card.agent = "agy".into();
        card.connection.listed("agy", vec![Model { default: "low".into(), ..model("gemini-4-neon", "Gemini 4 Neon", &["low", "xhigh"]) }]);
        card.connection.choose("agy", Choice { model: "gemini-4-neon".into(), effort: String::new(), ..Default::default() });
        assert_eq!((ordered(&card).choice.model, ordered(&card).choice.effort), ("gemini-4-neon-low".to_owned(), "low".to_owned()));
        card.connection.choose("agy", Choice { model: "gemini-4-neon".into(), effort: "xhigh".into(), ..Default::default() });
        assert_eq!((card.chip().says(), ordered(&card).choice.model), ("Antigravity | Gemini 4 Neon · XHigh".to_owned(), "gemini-4-neon-xhigh".to_owned()));
        // A computer before 0.19 is told none.
        card.models = false;
        assert_eq!((card.chip().says(), ordered(&card).choice.model), ("Antigravity".to_owned(), String::new()));
    }

    /// The keys of the agent: its picker under the card, and the efforts of
    /// the model chosen one after the other.
    #[test]
    fn a_key_opens_the_picker_and_one_steps_through_the_efforts() {
        use crate::models::{Choice, Model};
        let (bar, mut card) = (bar(), card(true, true));
        (card.agents, card.agent, card.models) = (vec!["claude".into()], "claude".into(), true);
        let model = |id: &str, label: &str, efforts: &[&str]| Model { id: id.into(), label: label.into(), efforts: efforts.iter().map(|e| (*e).to_owned()).collect(), default: String::new() };
        card.connection.listed("claude", vec![model("claude-haiku-5-5", "Haiku 5.5", &[]), model("claude-opus-5-6", "Opus 5.6", &["low", "medium", "high", "xhigh", "max"])]);
        let all = alone(&card, &bar);
        assert!(matches!(card.choose_agent(&all, room()), Outcome::Menu(Part::Agent, under) if under == card.form(&all, room()).card.rect));
        // Of no model, and of one without levels, it says so.
        let said = |card: &mut NewWorkspace, up: bool| {
            card.step_effort(up);
            (card.chip().says(), card.says.take().map(|(says, _)| says))
        };
        assert_eq!(said(&mut card, true), ("Claude Code".to_owned(), Some("Choose a model first: its effort goes with it.".to_owned())));
        card.connection.choose("claude", Choice { model: "claude-haiku-5-5".into(), ..Default::default() });
        assert_eq!(said(&mut card, true), ("Claude Code | Haiku 5.5".to_owned(), Some("Haiku 5.5 has no levels of effort to choose.".to_owned())));
        // As its model has it, which is High, one goes on from there, and
        // stops at the last.
        card.connection.choose("claude", Choice { model: "claude-opus-5-6".into(), ..Default::default() });
        for says in ["XHigh", "Max", "Max"] {
            assert_eq!(said(&mut card, true), (format!("Claude Code | Opus 5.6 · {says}"), None));
        }
        assert_eq!((said(&mut card, false), ordered(&card).choice.effort), (("Claude Code | Opus 5.6 · XHigh".to_owned(), None), "xhigh".to_owned()));
        // A plain Terminal has none.
        card.agent.clear();
        assert_eq!(said(&mut card, true).1, None);
    }

    #[test]
    fn a_computer_before_0_16_says_what_becomes_of_work_in_a_folder_it_has() {
        let tab = Some(("It opens as a tab of orbit. Update Moonship on this computer to keep it apart.".to_owned(), false));
        assert_eq!(noted(&card(true, false)), None);
        assert_eq!(noted(&card(false, false)), tab);
        let mut shared = card(false, true);
        assert_eq!(noted(&shared), None, "a branch is kept apart by every version");
        shared.place = Place::Folder;
        assert_eq!(noted(&shared), tab);
    }

    #[test]
    fn with_nothing_chosen_the_button_says_so_and_a_press_on_it_opens_the_list() {
        let (bar, mut card) = (bar(), card(true, true));
        (card.source, card.aim) = (None, Aim::at("local"));
        card.composer.set("Fix the login");
        let world = alone(&card, &bar);
        assert_eq!((card.aim.named(&world).as_str(), card.chip().says().as_str()), ("", "Terminal Only"));
        let form = card.form(&world, room());
        assert!(form.card.halves.is_empty() && matches!(form.lead.named, lead::Name::Opens(_)));
        assert!(!card.branching() && card.naming_key().is_none());
        assert!(card.order(&world).begins.is_none(), "nothing begins with nothing chosen");
        assert!(matches!(card.press(&world, room(), Part::Start, &form), Outcome::Stay));
        assert!(card.over() && card.finder.is_some(), "the list is open");
        // Closed again, the keys are where they were, and the words too.
        card.shut_over();
        assert_eq!((card.over(), card.focus, card.composer.text()), (false, Part::Words, "Fix the login"));
        // "@" says what it waits for.
        assert_eq!(card.menu_none(), "Files are named once they are there.");
    }

    #[test]
    fn one_that_is_too_old_for_branches_is_called_by_its_name() {
        let mut card = card(false, true);
        card.known = Known::Failed(Issue::Old);
        assert_eq!(noted(&card), Some(("Update Moonship on this computer to start a branch there.".into(), true)));
        // In the project's own folder nothing of that stands in the way.
        card.names = true;
        card.place = Place::Folder;
        assert_eq!(noted(&card), None);
    }
}

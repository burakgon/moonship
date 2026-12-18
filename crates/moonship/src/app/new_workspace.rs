//! The card for a new workspace: what is to be done, in which project, by
//! which agent and from where. One field takes the task and the rest is
//! filled in already. Starting it is the window's work, so that the next one
//! can be written while the last is still being made.
use super::{
    attached::{self, File},
    card::{self, Paint, tint},
    connection::Connection,
    glyphs::Style,
    icons::Icon,
    multiline::Editor,
    new_tab::Profile,
    picker::{self, Face, Item, Pick, Picker},
    projects::{self, Setup, Workspace},
    renderer::{Align, Mark},
    sidebar::{Bar, Rect},
    talk::{
        composer::{self, Menu},
        pictures::Pictures,
    },
    text_field::visible,
    theme::Theme,
};
use crate::{
    agents::Agent,
    models::{Choice, effort_label},
    review::workspaces::{self, Answer, Base, Call, DEFAULT, Issue, Project},
};
use desktop::window::{self, Dropped, Event, Key, KeyKind, MouseKind, Pointer, View, Waker, modifiers};
use std::{
    cell::RefCell,
    collections::HashMap,
    fmt::Write as _,
    sync::mpsc,
    time::{Duration, Instant},
};

/// The saved workspace a new one is made from: the project's own folder, or
/// the row it was asked for on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub id: String,
    pub root: String,
    /// What the list calls its project.
    pub project: String,
    pub folder: String,
    pub branch: String,
    pub git: bool,
}

impl Source {
    pub fn of(ws: &Workspace, bar: &Bar) -> Self {
        Self {
            id: ws.id.clone(),
            root: ws.root.clone(),
            project: bar.called(&ws.root, &ws.project),
            folder: ws.folder.clone(),
            branch: ws.branch.clone(),
            git: ws.git,
        }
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
}

impl Place {
    /// The branch it stands for among those the computer lists. What is said
    /// of a branch changes when it moves: its name is enough if no other has
    /// it.
    pub fn find<'a>(&self, project: &'a Project) -> Option<&'a Base> {
        let bases = &project.bases;
        match self {
            Place::Fresh => bases.iter().find(|base| base.detail == DEFAULT).or_else(|| bases.first()),
            Place::Here => bases.first(),
            Place::From(name, detail) => {
                let mut same = bases.iter().filter(|base| &base.name == name);
                let exact = same.clone().find(|base| &base.detail == detail);
                exact.or_else(|| same.next().filter(|_| same.next().is_none()))
            }
            Place::Folder => None,
        }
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
    /// says so, and its computer forgets the profile's once it started.
    pub default: bool,
    /// The pictures and files that go with the words, by their paths here.
    pub files: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Words,
    Project,
    Agent,
    Place,
    Start,
    /// The line of the project's setup, under the chips: a press ticks it.
    Setup,
    /// Its "Edit…", and the field that opens in its place.
    Edit,
    /// The × of a file over the field.
    Unfile(usize),
}

/// What an item of its menus does.
#[derive(Clone, Debug)]
pub enum Change {
    Project(Source),
    /// Another folder of this computer.
    Folder,
    Agent(String),
    /// A profile, by its id; the shell where empty.
    Profile(String),
    Place(Place),
    /// The list of all branches.
    Branches,
    /// As a chat, or in a Terminal, for an agent that can be both.
    Form(bool),
    /// A model of the agent's list, or its own where empty; and a level of
    /// the model's effort.
    Model(String),
    Effort(String),
}

/// A line of one of its menus: what it says, whether it holds now, and what
/// it does.
pub enum Line {
    Choice(String, bool, Change),
    /// What the lines under it have in common.
    Heading(String),
    Rule,
}

pub enum Outcome {
    Stay,
    Close,
    Start,
    Menu(Part, Rect),
}

enum Known {
    /// A folder without Git has no branches.
    Nothing,
    Reading(mpsc::Receiver<Result<Project, Issue>>),
    Read(Project),
    Failed(Issue),
}

pub struct NewWorkspace {
    pub connection: Connection,
    pub source: Source,
    pub words: Editor,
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
    choice: Choice,
    tasks: bool,
    /// The agents that can be a chat on this computer, and whether the one
    /// chosen opens as one.
    chat_agents: Vec<String>,
    chat: bool,
    /// Whether the computer tells work in one folder apart, and which
    /// branch the project starts from.
    names: bool,
    known: Known,
    /// Whether the computer did not answer when last looked at.
    lost: bool,
    branches: Option<Picker>,
    /// What became of the last try.
    says: Option<String>,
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
    known_setups: HashMap<String, Setup>,
    setup: Option<Setup>,
    told: Option<Setup>,
    /// What was asked of the computer about it, whether as a change, and
    /// the change to send once that is answered: the last one wins.
    asking: Option<(bool, mpsc::Receiver<Result<String, String>>)>,
    queued: Option<Vec<String>>,
    /// That a change was kept, for the list to be read again.
    kept: bool,
    /// The field its command is written in, while it is open.
    command: Option<Editor>,
    waker: Option<Waker>,
    /// The pictures and files that go with the words, and their
    /// thumbnails.
    pub files: Vec<File>,
    pictures: RefCell<Pictures>,
    /// The menu of "@", and the files it names: of the project and the
    /// branch it starts from, or the folder, by their keys; and those asked
    /// for.
    menu: Option<Menu>,
    named: Option<(Naming, Result<Vec<String>, String>)>,
    naming: Option<(Naming, mpsc::Receiver<Result<String, String>>)>,
}

/// What the line says of a setup: the command by its first words, and "…"
/// where more follows than its flags.
pub fn setup_says(command: &str) -> String {
    let short = crate::projects::setup::short(command);
    let mut lines = command.lines().filter(|line| !line.trim().is_empty());
    let first = lines.next().unwrap_or_default();
    let words: Vec<_> = first.split_whitespace().take_while(|word| !matches!(*word, "&&" | "||" | ";" | "|" | "&")).collect();
    let cut = words.len() < first.split_whitespace().count() || words.iter().any(|word| word.ends_with(';'));
    // Past four words, before a flag, they are not said either.
    let unsaid = words.iter().take_while(|word| !word.starts_with('-')).count() > short.split_whitespace().count();
    let more = lines.next().is_some() || cut || unsaid;
    format!("Run {short}{} first", if more { "…" } else { "" })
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

/// A project's id and the key of a branch of it, or "" for its folder.
type Naming = (String, String);

struct Form {
    card: Rect,
    /// The menu of "@" and its rows.
    menu: Option<(Rect, Vec<Rect>)>,
    /// The files over the field, and where each one's × is.
    files: Vec<Rect>,
    unfile: Vec<Rect>,
    words: Rect,
    chips: Vec<(Part, Rect)>,
    start: Rect,
    /// The setup's line, or its field while it is open, and the line's
    /// "Edit…".
    setup: Option<Rect>,
    edit: Option<Rect>,
    note: Option<Rect>,
    /// Whether the branch's chip says less, to keep one row.
    short: bool,
}

const PAD: f64 = 18.;
const GAP: f64 = 6.;
const CHIP: f64 = 30.;

impl NewWorkspace {
    pub fn open(view: View, bar: &Bar, connection: Connection, source: Source, here: bool, (words, files): (String, Vec<String>)) -> Self {
        let agents = bar.projects.task_agents.clone();
        let profiles: Option<Vec<Profile>> = bar.projects.profiles.as_ref().map(|all| all.iter().filter(|profile| agents.iter().any(|name| name == profile.agent.name())).cloned().collect());
        let agent = connection
            .last_program()
            .filter(|name| name.is_empty() || agents.contains(name))
            .or_else(|| agents.first().cloned())
            .unwrap_or_default();
        // The profile chosen on this card last, else the first.
        let profile = profiles
            .as_ref()
            .and_then(|profiles| {
                let last = connection.last_program();
                last.filter(|id| id.is_empty() || profiles.iter().any(|profile| profile.id == *id)).or_else(|| profiles.first().map(|profile| profile.id.clone()))
            })
            .unwrap_or_default();
        let known_setups: HashMap<_, _> = bar.projects.mains().filter_map(|ws| Some((ws.root.clone(), ws.setup.clone()?))).collect();
        let setup = known_setups.get(&source.root).cloned();
        let mut card = Self {
            lost: connection.disconnected(),
            connection,
            place: if here { Place::Here } else { Place::Fresh },
            source,
            words: Editor::task(words),
            agent,
            agents,
            profiles,
            profile: String::new(),
            choice: Choice::default(),
            tasks: bar.projects.tasks,
            chat_agents: bar.projects.chat_agents.clone(),
            chat: false,
            names: bar.projects.named_workspaces,
            known: Known::Nothing,
            branches: None,
            says: None,
            hover: None,
            held: None,
            focus: Part::Words,
            setups: bar.projects.setups,
            uploads: bar.projects.uploads,
            models: bar.projects.agent_models,
            known_setups,
            told: setup.clone(),
            setup,
            asking: None,
            queued: None,
            kept: false,
            command: None,
            waker: Some(view.waker()),
            files: files.iter().filter_map(|path| File::of(path)).collect(),
            pictures: RefCell::default(),
            menu: None,
            named: None,
            naming: None,
        };
        card.read(view);
        card.read_setup();
        // Asked for as the card opens, once in the window's life: the menu
        // has them once they are there, and nothing waits for them.
        if card.models {
            card.connection.ask_models(&card.agents, &view.waker());
        }
        if let Some(profiles) = &card.profiles {
            card.connection.ask_usage(&profiles.iter().map(|profile| profile.id.clone()).collect::<Vec<_>>(), &view.waker(), false);
            card.take_profile(profile);
        }
        card
    }

    /// Chooses a profile, or the shell: the agent is its, and what it starts
    /// with its own.
    fn take_profile(&mut self, id: String) {
        let Some(profiles) = &self.profiles else { return };
        let found = profiles.iter().find(|profile| profile.id == id);
        self.agent = found.map(|profile| profile.agent.name().to_owned()).unwrap_or_default();
        self.choice = found.map(|profile| Choice { model: profile.model.clone(), effort: profile.effort.clone(), ..Default::default() }).unwrap_or_default();
        self.profile = if found.is_some() { id } else { String::new() };
    }

    fn chosen_profile(&self) -> Option<&Profile> {
        self.profiles.as_ref()?.iter().find(|profile| profile.id == self.profile)
    }

    /// With what was asked for before, and why it came to nothing.
    pub fn again(view: View, bar: &Bar, connection: Connection, order: Order, says: String) -> Self {
        let mut card = Self::open(view, bar, connection, order.source, false, (order.words, order.files));
        (card.agent, card.place, card.says, card.chat) = (order.agent, order.place, Some(says), order.chat);
        if card.profiles.is_some() {
            card.take_profile(order.profile);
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
        self.says = Some(says);
    }

    /// Opening agents as chats, as the settings say.
    pub fn with_form(mut self, chat: bool) -> Self {
        self.chat = chat;
        self
    }

    /// Whether the agent chosen can be a chat here: only then does its
    /// menu offer the form.
    fn can_chat(&self) -> bool {
        !self.agent.is_empty() && self.chat_agents.contains(&self.agent)
    }

    /// The chips, in their order.
    fn parts(&self) -> Vec<Part> {
        vec![Part::Project, Part::Agent, Part::Place]
    }

    pub fn order(&self) -> Order {
        Order {
            source: self.source.clone(),
            words: self.words.field.value.trim().to_owned(),
            agent: self.agent.clone(),
            place: if self.branching() { self.place.clone() } else { Place::Folder },
            task: self.takes_task() && (!self.words.field.value.trim().is_empty() || !self.files.is_empty()),
            chat: self.chat && self.can_chat(),
            profile: self.profile.clone(),
            choice: match self.chosen_profile() {
                // What differs from the profile's own, both or neither.
                Some(profile) if self.choice.model != profile.model || self.choice.effort != profile.effort => self.choice.clone(),
                Some(_) => Choice::default(),
                None if self.models && !self.agent.is_empty() && self.profiles.is_none() => self.connection.told(&self.agent),
                None => Choice::default(),
            },
            default: self.chosen_profile().is_some_and(|profile| self.choice.model.is_empty() && !profile.model.is_empty()),
            files: self.paths(),
        }
    }

    /// Where the files are, on this computer.
    pub fn paths(&self) -> Vec<String> {
        self.files.iter().map(|f| f.path.display().to_string()).collect()
    }

    /// Takes pictures and files to go with the words, as a chat's composer
    /// takes them; whether each could be. A folder is not one: its path is
    /// written instead.
    fn attach(&mut self, path: &str) -> bool {
        let Some(file) = File::of(path) else { return false };
        match attached::admit(&self.files, &file) {
            Ok(()) => self.files.push(file),
            Err(why) => self.says = Some(why),
        }
        true
    }

    /// The thumbnails of the pictures, as far as they are made.
    fn thumbs(&self, scale: f64) -> Vec<Option<u64>> {
        let Some(waker) = &self.waker else { return vec![None; self.files.len()] };
        let side = (attached::THUMB * scale).round() as usize;
        let mut pictures = self.pictures.borrow_mut();
        self.files.iter().map(|f| if f.picture() { pictures.want(waker, &crate::app::talk::pictures::Source::File(f.path.to_string_lossy().into_owned()), side, side, 6. * scale) } else { None }).collect()
    }

    /// The model chosen for the agent, with its effort, as its chip says
    /// it: none where it is as set in the agent.
    fn model_says(&self) -> Option<String> {
        if !self.models || self.agent.is_empty() {
            return None;
        }
        if self.profiles.is_some() {
            let model = &self.choice.model;
            let model = self.connection.models(&self.agent).and_then(|models| models.iter().find(|m| m.id == *model).map(|m| m.label.clone())).unwrap_or_else(|| model.clone());
            let says = [model, if self.choice.effort.is_empty() { String::new() } else { effort_label(&self.choice.effort) }];
            return Some(says.into_iter().filter(|said| !said.is_empty()).collect::<Vec<_>>().join(" · ")).filter(|said| !said.is_empty());
        }
        let chosen = self.connection.chosen(&self.agent);
        let model = self.connection.models(&self.agent)?.iter().find(|m| m.id == chosen.model)?.label.clone();
        Some(if chosen.effort.is_empty() { model } else { format!("{model} · {}", effort_label(&chosen.effort)) })
    }

    fn takes_task(&self) -> bool {
        self.tasks && !self.agent.is_empty()
    }

    /// Whether there is a commit to start a branch from. While that is not
    /// known, a repository is taken to have one.
    fn branching(&self) -> bool {
        self.source.git && !matches!(&self.known, Known::Read(project) if project.bases.is_empty())
    }

    /// Asks the computer what the project's setup is now: its file may say
    /// something else since the list was read.
    fn read_setup(&mut self) {
        if self.setups {
            self.send(vec![], false);
        }
    }

    /// Sends a change of the setup, or a question about it, to the
    /// computer that has the folder.
    fn send(&mut self, change: Vec<String>, changes: bool) {
        if self.asking.is_some() {
            if changes {
                self.queued = Some(change);
            }
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (connection, waker) = (self.connection.clone(), self.waker.clone());
        let mut args = vec!["setup".to_owned(), self.source.root.clone()];
        args.extend(change);
        let asking = std::thread::Builder::new().name("setup".into()).spawn(move || {
            let args: Vec<_> = args.iter().map(String::as_str).collect();
            if tx.send(projects::request(&connection, &args)).is_ok()
                && let Some(waker) = waker
            {
                waker.wake();
            }
        });
        if asking.is_ok() {
            self.asking = Some((changes, rx));
        }
    }

    fn change_setup(&mut self, change: &[&str]) {
        self.send(change.iter().map(|word| (*word).to_owned()).collect(), true);
    }

    /// What the computer answered. A change that failed goes back to what
    /// it said before.
    fn setup_told(&mut self, changed: bool, answer: Result<String, String>) {
        match answer {
            Ok(body) => {
                let state = Setup::of(&body);
                match &state {
                    Some(state) => self.known_setups.insert(self.source.root.clone(), state.clone()),
                    None => self.known_setups.remove(&self.source.root),
                };
                self.told.clone_from(&state);
                if self.queued.is_none() {
                    self.setup = state;
                }
                self.kept |= changed;
            }
            // An earlier Moonship: it runs nothing first.
            Err(reason) if !changed && reason == crate::projects::UNKNOWN => (self.setups, self.setup) = (false, None),
            Err(_) if !changed => {}
            Err(reason) => {
                self.says = Some(reason);
                self.setup.clone_from(&self.told);
            }
        }
    }

    /// Takes the computer's answer about the setup, and sends what waited
    /// for it.
    fn poll_setup(&mut self) -> bool {
        let Some((changed, answer)) = &self.asking else { return false };
        let answer = match answer.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(_) => Err("Cannot reach this computer.".to_owned()),
            Ok(answer) => answer,
        };
        let changed = *changed;
        self.asking = None;
        self.setup_told(changed, answer);
        if let Some(change) = self.queued.take() {
            self.send(change, true);
        }
        true
    }

    /// Waits a moment for what was changed to be kept: a workspace started
    /// now runs what the card shows, and a change made just before the card
    /// is put away is not lost.
    pub fn settle(&mut self) {
        let until = Instant::now() + Duration::from_secs(3);
        while let Some((changed, answer)) = self.asking.take() {
            let answer = match answer.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Err(mpsc::RecvTimeoutError::Timeout) => return self.asking = Some((changed, answer)),
                Err(_) => Err("Cannot reach this computer.".to_owned()),
                Ok(answer) => answer,
            };
            self.setup_told(changed, answer);
            if let Some(change) = self.queued.take() {
                self.send(change, true);
            }
        }
    }

    /// Whether a change was kept since this was asked last.
    pub fn kept(&mut self) -> bool {
        std::mem::take(&mut self.kept)
    }

    /// Whether the line of the setup can be there: where something new is
    /// made, on a computer that runs one.
    fn setting_up(&self) -> bool {
        self.setups && self.branching() && self.place != Place::Folder
    }

    /// Whether the line is there, and its field.
    fn setup_line(&self) -> Option<&Setup> {
        self.setup.as_ref().filter(|_| self.setting_up() && self.command.is_none())
    }

    fn editing(&self) -> Option<&Editor> {
        self.command.as_ref().filter(|_| self.setting_up())
    }

    /// Ticks the line, or takes the tick back. A tick names the command it
    /// shows: the computer ticks none other.
    fn tick(&mut self) {
        let Some(setup) = &mut self.setup else { return };
        setup.on = !setup.on;
        let (on, command) = (setup.on, setup.command.clone());
        self.says = None;
        if on {
            self.change_setup(&["--on", &command]);
        } else {
            self.change_setup(&["--off"]);
        }
    }

    /// Opens the field with the command, or an empty one where nothing is
    /// known: the project's "Setup Command…", ⌘E, or the line's "Edit…".
    pub fn edit_setup(&mut self) {
        if !self.setting_up() || self.branches.is_some() {
            return;
        }
        if self.command.is_none() {
            let mut editor = Editor::command(self.setup.as_ref().map(|setup| setup.command.clone()).unwrap_or_default());
            editor.field.cursor = editor.field.value.len();
            self.command = Some(editor);
        }
        self.focus = Part::Edit;
    }

    /// Keeps what the field says: the same command ticked, one's own words
    /// as a yes, nothing as what the project proposes.
    fn keep_setup(&mut self) {
        let Some(editor) = self.command.take() else { return };
        let text = editor.field.value.trim().to_owned();
        self.says = None;
        match &self.setup {
            _ if text.is_empty() && self.setup.is_none() => {}
            _ if text.is_empty() => self.change_setup(&["--clear"]),
            Some(setup) if setup.command == text => {
                if !setup.on {
                    self.tick();
                }
            }
            _ => {
                self.setup = Some(Setup { command: text.clone(), on: true, from: String::new() });
                self.change_setup(&["--set", &text]);
            }
        }
        // The next Return starts it.
        if self.focus == Part::Edit {
            self.focus = Part::Words;
        }
    }

    /// Leaves the field as the command was.
    fn leave_setup(&mut self) {
        self.command = None;
        self.focus = Part::Words;
    }

    fn read(&mut self, view: View) {
        self.known = Known::Nothing;
        if !self.source.git {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (connection, waker) = (self.connection.clone(), view.waker());
        let (id, folder, names) = (self.source.id.clone(), self.source.folder.clone(), self.names);
        let reading = std::thread::Builder::new().name("branches".into()).spawn(move || {
            if tx.send(branches(&connection, &id, &folder, names)).is_ok() {
                waker.wake();
            }
        });
        self.known = if reading.is_ok() { Known::Reading(rx) } else { Known::Failed(Issue::Busy) };
    }

    /// Takes what the computer told of its branches. One that was lost is
    /// asked again once it is back.
    pub fn wake(&mut self, view: View) -> bool {
        let told = self.poll_setup() | self.pictures.get_mut().poll() | self.poll_named();
        let branches = self.wake_branches(view);
        // The branch "@" names files of may be known only now.
        if branches && self.menu.is_some() {
            self.follow();
        }
        told | branches
    }

    /// What "@" names files of: the project, and the branch it starts
    /// from or "" for its folder as it is; none while the branch is not
    /// known.
    fn naming_key(&self) -> Option<Naming> {
        let id = self.source.id.clone();
        if !self.branching() || self.place == Place::Folder {
            return Some((id, String::new()));
        }
        Some((id, self.base()?.key.iter().map(|byte| format!("{byte:02x}")).collect()))
    }

    /// The menu for what is written now: the files whose names have what
    /// follows an "@", asked for of the computer the first time. A "/"
    /// opens nothing here.
    fn follow(&mut self) {
        let Some((true, at, query)) = composer::token_in(&self.words.field) else {
            self.menu = None;
            return;
        };
        let key = self.naming_key();
        let named = self.named.as_ref().filter(|(of, _)| Some(of) == key.as_ref()).map(|(_, files)| files);
        let items = match named {
            Some(Ok(files)) => composer::files_named(files, &query.to_lowercase()),
            // A computer before 0.19 names no files: no menu there.
            Some(Err(why)) if why == crate::projects::UNKNOWN => {
                self.menu = None;
                return;
            }
            _ => vec![],
        };
        if named.is_none() && self.naming.as_ref().is_none_or(|(of, _)| Some(of) != key.as_ref()) && let Some(key) = key {
            self.ask_named(key);
        }
        let chosen = self.menu.as_ref().filter(|m| m.query == query).map_or(0, |m| m.chosen.min(items.len().saturating_sub(1)));
        self.menu = Some(Menu { files: true, at, query, items, chosen });
    }

    fn ask_named(&mut self, key: Naming) {
        let (tx, rx) = mpsc::channel();
        let (connection, waker) = (self.connection.clone(), self.waker.clone());
        let mut args = vec!["files".to_owned(), key.0.clone()];
        if !key.1.is_empty() {
            args.push(key.1.clone());
        }
        let asking = std::thread::Builder::new().name("files".into()).spawn(move || {
            let args: Vec<_> = args.iter().map(String::as_str).collect();
            if tx.send(projects::request(&connection, &args)).is_ok()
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
        let files = answer.map(|text| text.lines().filter(|l| !l.is_empty()).map(str::to_owned).collect());
        self.named = Some((key.clone(), files));
        self.naming = None;
        if self.menu.is_some() {
            self.follow();
        }
        true
    }

    /// What the menu says where it names nothing.
    fn menu_none(&self) -> &'static str {
        match self.named.as_ref().filter(|(of, _)| Some(of) == self.naming_key().as_ref()) {
            None => "Reading the project’s files…",
            Some((_, Err(_))) => "The project’s files cannot be read.",
            Some((_, Ok(_))) => "No file of the project has that name.",
        }
    }

    /// Puts the chosen name of the menu in place of what was written for
    /// it; whether there was one.
    fn accept(&mut self) -> bool {
        let Some(menu) = self.menu.take() else { return false };
        let Some((_, _, insert)) = menu.items.get(menu.chosen).cloned() else { return false };
        let f = &mut self.words.field;
        let cursor = f.cursor;
        f.set_cursor(menu.at, false);
        f.set_cursor(cursor, true);
        self.write(&insert);
        true
    }

    fn wake_branches(&mut self, view: View) -> bool {
        let lost = self.connection.disconnected();
        if std::mem::replace(&mut self.lost, lost) && !lost && !matches!(self.known, Known::Read(_)) {
            self.read(view);
            return true;
        }
        let Known::Reading(answer) = &self.known else { return false };
        self.known = match answer.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(_) => Known::Failed(Issue::Offline),
            Ok(Ok(project)) => Known::Read(project),
            Ok(Err(issue)) => Known::Failed(issue),
        };
        true
    }

    fn base(&self) -> Option<&Base> {
        match &self.known {
            Known::Read(project) => self.place.find(project),
            _ => None,
        }
    }

    fn where_to(&self) -> String {
        if !self.branching() || self.place == Place::Folder {
            return "In the project folder".into();
        }
        let from = match (&self.place, self.base()) {
            (Place::From(name, _), _) => name,
            (Place::Here, _) => self.here(),
            (_, base) => base.map_or("", said),
        };
        if from.is_empty() { "New branch".into() } else { format!("New branch from {from}") }
    }

    /// What its source has checked out, as its computer told when the card
    /// read the branches: the list may still say what it was before. Nothing
    /// where nothing is committed.
    fn here(&self) -> &str {
        match &self.known {
            Known::Read(project) => Place::Here.find(project).map_or("", said),
            _ => &self.source.branch,
        }
    }

    fn note(&self) -> Option<(String, bool)> {
        if let Some(says) = &self.says {
            return Some((says.clone(), true));
        }
        if self.connection.disconnected() {
            return Some((format!("{} is not connected.", self.computer()), true));
        }
        if !self.names && (!self.branching() || self.place == Place::Folder) {
            return Some((format!("It opens as a tab of {}. Update Moonship on {} to keep it apart.", visible(&self.source.project), self.computer()), false));
        }
        match &self.known {
            Known::Failed(Issue::Old) if self.place != Place::Folder => {
                return Some((format!("Update Moonship on {} to start a branch there.", self.computer()), true));
            }
            Known::Failed(issue) if self.place != Place::Folder => return Some((issue.message().into(), true)),
            _ => {}
        }
        if !self.files_go() {
            let says = if self.agent.is_empty() {
                "Choose an agent for the files to go to.".into()
            } else if self.takes_task() && self.can_chat() {
                format!("Files go with a chat on {}.", self.computer())
            } else {
                format!("Update Moonship on {} to start its agents with files.", self.computer())
            };
            return Some((says, true));
        }
        if self.task_length() > crate::projects::TASK_LIMIT {
            return Some(("That is too long for a first message. Put it in a file and name the file here.".into(), true));
        }
        if !self.tasks && !self.agent.is_empty() {
            return Some((format!("Update Moonship on {} to start its agents with a task.", self.computer()), false));
        }
        None
    }

    fn computer(&self) -> &str {
        match self.connection.name() {
            "local" => "this computer",
            name => name,
        }
    }

    /// Whether the words are all said of it: an agent can also be opened
    /// with nothing to do yet.
    fn ready(&self) -> bool {
        !self.connection.disconnected() && self.task_length() <= crate::projects::TASK_LIMIT && self.files_go()
    }

    /// How long the first message is: in a Terminal, with the files' paths
    /// behind the words.
    fn task_length(&self) -> usize {
        let order = self.order();
        if order.chat || order.files.is_empty() { order.words.len() } else { super::starts::behind(&order.words, &order.files).len() }
    }

    /// Whether the files have somewhere to go: to an agent that takes a
    /// first message; on another computer, one before 0.19, as a chat.
    fn files_go(&self) -> bool {
        self.files.is_empty() || self.takes_task() && (self.uploads || !self.connection.remote() || self.chat && self.can_chat())
    }

    /// What a press on a chip offers.
    pub fn menu(&self, part: Part, bar: &Bar) -> Vec<Line> {
        match part {
            Part::Project => {
                let mut lines: Vec<_> = bar
                    .projects
                    .mains()
                    .map(|ws| Line::Choice(bar.called(&ws.root, &ws.project), ws.root == self.source.root, Change::Project(Source::of(ws, bar))))
                    .collect();
                lines.extend([Line::Rule, Line::Choice("Open Folder…".into(), false, Change::Folder)]);
                lines
            }
            Part::Agent if self.profiles.is_some() => self.profile_menu(),
            Part::Agent => {
                let offer = |name: &str, says: &str| Line::Choice(says.into(), self.agent == name, Change::Agent(name.into()));
                let mut lines: Vec<_> = self.agents.iter().map(|name| offer(name, title(name))).collect();
                lines.push(offer("", "Terminal only"));
                // How it opens, where it can be both.
                if self.can_chat() {
                    let chat = self.chat;
                    lines.extend([Line::Rule, Line::Choice("As a Chat".into(), chat, Change::Form(true)), Line::Choice("In a Terminal".into(), !chat, Change::Form(false))]);
                }
                // Its models, once known; the levels of effort of the one
                // chosen.
                let models = self.connection.models(&self.agent).filter(|models| self.models && !self.agent.is_empty() && !models.is_empty());
                if let Some(models) = models {
                    let chosen = self.connection.chosen(&self.agent);
                    lines.extend([Line::Rule, Line::Heading("Model".into()), Line::Choice("Default".into(), chosen.model.is_empty(), Change::Model(String::new()))]);
                    lines.extend(models.iter().map(|m| Line::Choice(m.label.clone(), m.id == chosen.model, Change::Model(m.id.clone()))));
                    if let Some(model) = models.iter().find(|m| m.id == chosen.model && !m.efforts.is_empty()) {
                        lines.extend([Line::Rule, Line::Heading("Effort".into()), Line::Choice("Default".into(), chosen.effort.is_empty(), Change::Effort(String::new()))]);
                        lines.extend(model.efforts.iter().map(|level| Line::Choice(effort_label(level), *level == chosen.effort, Change::Effort(level.clone()))));
                    }
                }
                lines
            }
            Part::Place if self.branching() => {
                let mut lines = Vec::new();
                let mut offer = |name: &str, place: Place| {
                    let holds = self.place == place;
                    lines.push(Line::Choice(format!("New Branch from {name}"), holds, Change::Place(place)));
                };
                let mut named = Vec::new();
                if let Known::Read(project) = &self.known
                    && let Some(base) = Place::Fresh.find(project)
                {
                    offer(said(base), Place::Fresh);
                    named.push(said(base).to_owned());
                }
                let here = self.here().to_owned();
                if !here.is_empty() && !named.contains(&here) {
                    offer(&here, Place::Here);
                    named.push(here);
                }
                if let Place::From(name, _) = &self.place {
                    offer(name, self.place.clone());
                }
                if matches!(&self.known, Known::Read(project) if project.bases.len() > named.len()) {
                    lines.push(Line::Choice("Other Branch…".into(), false, Change::Branches));
                }
                lines.extend([Line::Rule, Line::Choice("Work in the Project Folder".into(), self.place == Place::Folder, Change::Place(Place::Folder))]);
                lines
            }
            _ => vec![],
        }
    }

    /// The agent chip's menu where the computer has profiles: each with
    /// what its plan has left, how it opens, and the model and effort it
    /// starts with, the profile's own at first.
    fn profile_menu(&self) -> Vec<Line> {
        let Some(profiles) = &self.profiles else { return vec![] };
        let mut lines: Vec<_> = profiles
            .iter()
            .map(|profile| {
                let says = match super::new_tab::left(&self.connection, &profile.id) {
                    Some(left) => format!("{} — {left}", profile.title),
                    None => profile.title.clone(),
                };
                Line::Choice(says, self.profile == profile.id, Change::Profile(profile.id.clone()))
            })
            .collect();
        lines.push(Line::Choice("Terminal only".into(), self.profile.is_empty(), Change::Profile(String::new())));
        if self.can_chat() {
            let chat = self.chat;
            lines.extend([Line::Rule, Line::Choice("As a Chat".into(), chat, Change::Form(true)), Line::Choice("In a Terminal".into(), !chat, Change::Form(false))]);
        }
        let (Some(profile), Some(models)) = (self.chosen_profile(), self.connection.models(&self.agent).filter(|models| self.models && !models.is_empty())) else { return lines };
        let chosen = &self.choice;
        lines.extend([Line::Rule, Line::Heading("Model".into())]);
        // The agent's default: where the profile names a model, the start
        // says so, as the start card's does.
        lines.push(Line::Choice("Default".into(), chosen.model.is_empty(), Change::Model(String::new())));
        lines.extend(models.iter().map(|m| Line::Choice(m.label.clone(), m.id == chosen.model, Change::Model(m.id.clone()))));
        if let Some(model) = models.iter().find(|m| m.id == chosen.model && !m.efforts.is_empty()) {
            lines.extend([Line::Rule, Line::Heading("Effort".into())]);
            if profile.agent != Agent::Antigravity {
                lines.push(Line::Choice("Default".into(), chosen.effort.is_empty(), Change::Effort(String::new())));
            }
            lines.extend(model.efforts.iter().map(|level| Line::Choice(effort_label(level), *level == chosen.effort, Change::Effort(level.clone()))));
        }
        lines
    }

    pub fn change(&mut self, view: View, change: Change) {
        self.keep_setup();
        self.says = None;
        self.focus = Part::Words;
        match change {
            Change::Project(source) => {
                if source.root != self.source.root {
                    self.settle();
                    self.source = source;
                    // A choice of files or a branch was about the last one.
                    self.place = Place::Fresh;
                    self.setup = self.known_setups.get(&self.source.root).cloned();
                    self.told.clone_from(&self.setup);
                    self.read(view);
                    self.read_setup();
                }
            }
            Change::Agent(name) => {
                self.connection.remember_program(&name);
                self.agent = name;
            }
            Change::Profile(id) => {
                self.connection.remember_program(&id);
                self.take_profile(id);
            }
            Change::Place(place) => {
                self.place = place;
                self.menu = None;
            }
            Change::Branches => {
                let at = self.base().and_then(|base| self.found("").iter().position(|found| found.key == base.key));
                self.branches = Some(Picker::on(at.unwrap_or(0)));
            }
            Change::Folder => {}
            Change::Form(chat) => self.chat = chat,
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

    /// The branches that have every word of a query.
    fn found(&self, query: &str) -> Vec<&Base> {
        let Known::Read(project) = &self.known else { return vec![] };
        let query = super::search::fold(query.trim());
        let has = |base: &&Base| {
            let text = super::search::fold(&format!("{} {} {}", base.name, base.detail, base.short));
            query.split_whitespace().all(|word| text.contains(word))
        };
        project.bases.iter().filter(has).collect()
    }

    fn form(&self, size: (usize, usize), scale: f64) -> Form {
        let px = |n: f64| (n * scale).round() as i32;
        let wide = picker::place(size, scale, px(100.)).width - 2 * px(PAD);
        let width = px(86.);
        let parts = self.parts();
        let widths_of = |short: bool| -> Vec<i32> {
            parts
                .iter()
                .map(|&part| {
                    let caret = if self.opens(part) { 18. } else { 0. };
                    px(10. + if part == Part::Project { 18. } else { 16. } + 7. + Style::Tab.wide(&self.label_as(part, short)) + caret + 11.)
                })
                .collect()
        };
        let gap = px(GAP);
        let over = |widths: &[i32]| widths.iter().sum::<i32>() + gap * widths.len() as i32 + width > wide;
        // One row beside Start, as long as it can be: the branch says less
        // first, then the project's and the agent's names end short; only
        // a narrow card takes a second row.
        let mut short = false;
        let mut widths = widths_of(false);
        if over(&widths) {
            short = true;
            widths = widths_of(true);
        }
        let named: Vec<usize> = parts.iter().enumerate().filter(|(_, p)| matches!(p, Part::Project | Part::Agent)).map(|(i, _)| i).collect();
        while over(&widths) {
            let Some(&longest) = named.iter().filter(|&&i| widths[i] > px(90.)).max_by_key(|&&i| widths[i]) else { break };
            widths[longest] -= 1;
        }
        let two = over(&widths);
        if two {
            short = false;
            widths = widths_of(false);
        }
        let fit = |widths: &mut [i32], room: i32| {
            // The longest gives way first.
            while widths.iter().sum::<i32>() + gap * widths.len() as i32 > room + gap {
                let Some(longest) = widths.iter_mut().max().filter(|width| **width > px(36.)) else { break };
                *longest -= 1;
            }
        };
        if two {
            let (first, second) = widths.split_at_mut(parts.len() - 1);
            fit(first, wide);
            fit(second, wide - width - gap);
        }
        let row = px(CHIP) + gap;
        let note = if self.note().is_some() { px(26.) } else { 0 };
        // The setup's line, or its field: one row of the command to five.
        let field = self.editing().map(|editor| editor.height(wide, scale).clamp(px(28.), px(5. * 18. + 10.)));
        let setup = match field {
            Some(high) => px(10.) + high,
            None if self.setup_line().is_some() => px(26.),
            None => 0,
        };
        let tiles = if self.files.is_empty() { 0 } else { px(attached::height(&self.files, f64::from(wide) / scale) + 9.) };
        let fixed = 2 * px(PAD) + tiles + px(10.) + px(CHIP + 2.) + if two { row } else { 0 } + setup + note;
        let room = size.1 as i32 - 2 * px(8.) - fixed;
        // It grows with what is written, up to half of the window.
        let high = self.words.height(wide, scale).max(px(104.)).min((size.1 as i32 / 2).max(px(104.))).min(room).max(px(26.));
        let card = picker::place(size, scale, fixed + high);
        let files = attached::tiles(&self.files, card.x + px(PAD), card.y + px(PAD), wide, scale);
        let unfile = files.iter().map(|tile| attached::unfile(*tile, scale)).collect();
        let words = Rect { x: card.x + px(PAD), y: card.y + px(PAD) + tiles, width: wide, height: high };
        let y = words.y + high + px(10.);
        let last = if two { y + row } else { y };
        let start = Rect { x: words.x + wide - width, y: last, width, height: px(CHIP + 2.) };
        let mut x = words.x;
        let chips = parts
            .iter()
            .enumerate()
            .map(|(at, &part)| {
                if two && part == Part::Place {
                    x = words.x;
                }
                let top = if part == Part::Place { last } else { y };
                let rect = Rect { x, y: top + px(1.), width: widths[at], height: px(CHIP) };
                x += widths[at] + gap;
                (part, rect)
            })
            .collect();
        let below = start.y + start.height;
        let (setup, edit) = match (field, self.setup_line()) {
            (Some(high), _) => (Some(Rect { x: words.x, y: below + px(10.), width: wide, height: high }), None),
            (None, Some(line)) => {
                // The box, what it runs, and "Edit…" after it.
                let edit = px(Style::Note.wide("Edit…") + 8.);
                let says = px(14. + 8. + Style::Note.wide(&setup_says(&line.command)) + 4.).min(wide - px(8.) - edit - px(6.)).max(px(40.));
                let line = Rect { x: words.x + px(4.), y: below + px(8.), width: says, height: px(18.) };
                (Some(line), Some(Rect { x: line.x + line.width + px(6.), width: edit, ..line }))
            }
            _ => (None, None),
        };
        let after = setup.map_or(below, |r| r.y + r.height);
        let note = (note > 0).then(|| Rect { x: words.x + px(4.), y: after + px(8.), width: wide - px(8.), height: px(18.) });
        // The menu of "@" floats under the field, over the chips.
        let menu = self.menu.as_ref().map(|menu| {
            let (w, h) = composer::menu_size(menu, wide, scale);
            let r = Rect { x: words.x, y: words.y + words.height + px(4.), width: w, height: h };
            let rows = (0..menu.items.len()).map(|n| Rect { x: r.x + px(6.), y: r.y + px(6. + 30. * n as f64), width: r.width - px(12.), height: px(30.) }).collect();
            (r, rows)
        });
        Form { card, menu, files, unfile, words, chips, start, setup, edit, note, short }
    }

    /// Whether a chip opens a menu.
    fn opens(&self, part: Part) -> bool {
        part != Part::Place || self.branching()
    }

    /// What a chip says; the branch's in fewer words where `short`.
    fn label_as(&self, part: Part, short: bool) -> String {
        match part {
            Part::Place if short => {
                let whole = self.where_to();
                match whole.strip_prefix("New branch from ") {
                    Some(base) => visible(&format!("From {base}")),
                    None if whole == "In the project folder" => "Project folder".into(),
                    None => visible(&whole),
                }
            }
            part => self.label(part),
        }
    }

    fn label(&self, part: Part) -> String {
        match part {
            Part::Project => visible(&self.source.project),
            // The model chosen says enough: the form is in its menu and
            // its tip.
            // A profile of a name of its own says it.
            Part::Agent if self.profiles.is_some() => {
                let name = self.chosen_profile().map(|profile| profile.name.clone()).unwrap_or_default();
                match (name.is_empty(), self.model_says()) {
                    (true, Some(model)) => model,
                    (false, Some(model)) => format!("{name} · {model}"),
                    _ => {
                        let named = self.chosen_profile().map_or_else(|| title(&self.agent).to_owned(), |profile| profile.title.clone());
                        if self.order().chat { format!("{named} as a Chat") } else { named }
                    }
                }
            }
            Part::Agent => match self.model_says() {
                Some(model) => model,
                None if self.order().chat => format!("{} as a Chat", title(&self.agent)),
                None => title(&self.agent).into(),
            },
            Part::Place => visible(&self.where_to()),
            Part::Words | Part::Start | Part::Setup | Part::Edit | Part::Unfile(_) => String::new(),
        }
    }

    fn hint(&self) -> String {
        if self.takes_task() { format!("What should {} do?", title(&self.agent)) } else { "Name this workspace".into() }
    }

    /// The part at a pixel. A chip with nothing to choose only says something.
    fn at(&self, form: &Form, x: f64, y: f64) -> Option<Part> {
        let chip = form.chips.iter().find(|(part, rect)| rect.contains(x, y) && self.opens(*part)).map(|(part, _)| *part);
        let line = form.setup.filter(|r| self.command.is_none() && r.contains(x, y)).map(|_| Part::Setup);
        let edit = form.edit.filter(|r| r.contains(x, y)).map(|_| Part::Edit);
        let unfile = form.unfile.iter().position(|r| r.contains(x, y)).map(Part::Unfile);
        unfile.or(chip).or(line)
            .or(edit)
            .or_else(|| form.start.contains(x, y).then_some(Part::Start))
            .or_else(|| form.words.contains(x, y).then_some(Part::Words))
    }

    /// What is written goes to the field that has the focus.
    fn writing_to(&mut self) -> &mut Editor {
        match &mut self.command {
            Some(editor) if self.focus == Part::Edit => editor,
            _ => {
                self.focus = Part::Words;
                &mut self.words
            }
        }
    }

    pub fn input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        view.request_frame();
        if self.branches.is_some() {
            return self.branch_input(view, event, size, scale);
        }
        let before = (self.words.field.value.len(), self.words.field.cursor, self.words.field.value.clone());
        let outcome = self.input_card(view, event, size, scale);
        // What is written, or where the cursor went, may name a file.
        if self.focus != Part::Words || !matches!(outcome, Outcome::Stay) {
            self.menu = None;
        } else if before != (self.words.field.value.len(), self.words.field.cursor, self.words.field.value.clone()) {
            self.follow();
        }
        outcome
    }

    fn input_card(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        let form = self.form(size, scale);
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => return self.key(view, key, &form, scale),
            Event::Text(words) | Event::Paste(words) if self.focus == Part::Edit && self.command.is_some() => {
                let _ = self.writing_to().insert(words);
            }
            // Files copied in the Finder go with the words, as dropped ones.
            Event::Paste(_) if let files = view.pasteboard_files() && !files.is_empty() => {
                let items = files.into_iter().map(Dropped::File).collect();
                return self.input_card(view, &Event::Drop { items, x: 0., y: 0. }, size, scale);
            }
            Event::Text(words) | Event::Paste(words) => {
                self.focus = Part::Words;
                self.write(words);
            }
            Event::Marked { text, selected } => {
                let field = &mut self.writing_to().field;
                field.composing.clone_from(text);
                field.composing_cursor = *selected;
            }
            Event::Copy => {
                let field = match &self.command {
                    Some(editor) if self.focus == Part::Edit => &editor.field,
                    _ => &self.words.field,
                };
                if let Some(words) = field.selected_text() {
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
                let mut words = String::new();
                for item in items {
                    match item {
                        Dropped::File(path) if self.attach(path) => {}
                        Dropped::File(path) if path.contains(char::is_whitespace) => words.push_str(&format!("\"{path}\" ")),
                        Dropped::File(path) => words.push_str(&format!("{path} ")),
                        Dropped::Text(text) => words.push_str(text),
                    }
                }
                if !words.is_empty() {
                    self.write(&words);
                }
            }
            Event::Scroll(scroll) if form.words.contains(scroll.x, scroll.y) => {
                self.words.scroll(scroll.dy, scroll.precise, form.words, scale);
            }
            Event::Left => (self.hover, self.held) = (None, None),
            Event::Mouse(mouse) if let Some((_, rows)) = &form.menu && let Some(n) = rows.iter().position(|r| r.contains(mouse.x, mouse.y)) => {
                window::set_pointer(Pointer::Link);
                if mouse.kind == MouseKind::Down && mouse.button == 0 {
                    if let Some(menu) = &mut self.menu {
                        menu.chosen = n;
                    }
                    self.accept();
                    self.focus = Part::Words;
                }
            }
            Event::Mouse(mouse) => {
                if let (Some(editor), Some(r)) = (&mut self.command, form.setup)
                    && editor.mouse(mouse, r, scale)
                {
                    self.focus = Part::Edit;
                    return Outcome::Stay;
                }
                // A press anywhere else keeps what the field says, as
                // Return does.
                if mouse.kind == MouseKind::Down && self.command.is_some() {
                    self.keep_setup();
                    return Outcome::Stay;
                }
                if self.words.mouse(mouse, form.words, scale) {
                    self.focus = Part::Words;
                    return Outcome::Stay;
                }
                let part = self.at(&form, mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        window::set_pointer(match part {
                            Some(Part::Words) => Pointer::Text,
                            Some(_) => Pointer::Link,
                            None => Pointer::Arrow,
                        });
                        self.hover = part;
                    }
                    MouseKind::Down if mouse.button == 0 => {
                        if !form.card.contains(mouse.x, mouse.y) {
                            return Outcome::Close;
                        }
                        self.held = part;
                        // A menu opens on the press, as everywhere.
                        if let Some(chip) = part.filter(|part| !matches!(part, Part::Start | Part::Words | Part::Setup | Part::Edit | Part::Unfile(_))) {
                            return self.press(chip, &form);
                        }
                    }
                    MouseKind::Up if self.held.is_some() && self.held == part => {
                        if let Some(part @ (Part::Start | Part::Setup | Part::Edit | Part::Unfile(_))) = self.held.take() {
                            return self.press(part, &form);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    fn write(&mut self, words: &str) {
        self.says = None;
        if !self.words.insert(words) {
            self.says = Some("That is too long for a first message. Put it in a file and name the file here.".into());
        }
    }

    fn press(&mut self, part: Part, form: &Form) -> Outcome {
        match part {
            Part::Words => Outcome::Stay,
            Part::Start if self.ready() => {
                // It runs what the card says.
                self.keep_setup();
                self.settle();
                Outcome::Start
            }
            Part::Start => Outcome::Stay,
            Part::Setup => {
                self.tick();
                Outcome::Stay
            }
            Part::Edit => {
                self.edit_setup();
                Outcome::Stay
            }
            Part::Unfile(at) => {
                if at < self.files.len() {
                    self.files.remove(at);
                    self.says = None;
                }
                self.hover = None;
                Outcome::Stay
            }
            part => {
                self.held = None;
                let rect = form.chips.iter().find(|(chip, _)| *chip == part).map_or(form.start, |(_, rect)| *rect);
                if self.opens(part) { Outcome::Menu(part, rect) } else { Outcome::Stay }
            }
        }
    }

    fn key(&mut self, view: View, key: &Key, form: &Form, scale: f64) -> Outcome {
        let held = key.modifiers & (modifiers::SHIFT | modifiers::OPTION);
        if self.focus == Part::Edit
            && let (Some(editor), Some(r)) = (&mut self.command, form.setup)
        {
            match key.code {
                _ if key.composing => {}
                0x35 => {
                    if !key.repeat {
                        self.leave_setup();
                    }
                    return Outcome::Stay;
                }
                // Shift writes another line.
                0x24 | 0x4c if key.modifiers & modifiers::SHIFT == 0 => {
                    if !key.repeat {
                        self.keep_setup();
                    }
                    return Outcome::Stay;
                }
                // Tab goes on from the line: to the words, or back to Start.
                0x30 => {
                    self.keep_setup();
                    if key.modifiers & modifiers::SHIFT != 0 {
                        self.focus = Part::Start;
                    }
                    return Outcome::Stay;
                }
                _ => {
                    editor.key(view, key, r, scale);
                    return Outcome::Stay;
                }
            }
        }
        // The menu of "@" has the keys it needs first.
        if !key.composing && self.focus == Part::Words && self.menu.is_some() {
            match key.code {
                0x35 => {
                    self.menu = None;
                    return Outcome::Stay;
                }
                0x24 | 0x4c | 0x30 if held == 0 && key.modifiers & modifiers::COMMAND == 0 => {
                    if !self.accept() {
                        self.menu = None;
                    }
                    return Outcome::Stay;
                }
                0x7e | 0x7d if held == 0 => {
                    if let Some(menu) = &mut self.menu {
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
                0x35 => return if key.repeat { Outcome::Stay } else { Outcome::Close },
                0x24 | 0x4c if self.focus != Part::Words => return if key.repeat { Outcome::Stay } else { self.press(self.focus, form) },
                // Shift or Option writes another line.
                0x24 | 0x4c if held == 0 => return if key.repeat { Outcome::Stay } else { self.press(Part::Start, form) },
                0x24 | 0x4c => {
                    self.write("\n");
                    return Outcome::Stay;
                }
                0x30 => {
                    self.tab(key.modifiers & modifiers::SHIFT != 0);
                    return Outcome::Stay;
                }
                0x31 | 0x7d if self.focus != Part::Words && !(key.code == 0x7d && self.focus == Part::Setup) => {
                    return if key.repeat { Outcome::Stay } else { self.press(self.focus, form) };
                }
                _ => {}
            }
        }
        self.focus = Part::Words;
        let before = self.words.field.value.len();
        self.words.key(view, key, form.words, scale);
        if self.words.field.value.len() != before {
            self.says = None;
        }
        Outcome::Stay
    }

    /// The focus goes to the next part, or with Shift to the one before.
    fn tab(&mut self, back: bool) {
        let line = self.setup_line().is_some();
        let order: Vec<_> = [Part::Words, Part::Project, Part::Agent, Part::Place, Part::Start, Part::Setup]
            .into_iter()
            .filter(|part| if *part == Part::Setup { line } else { self.opens(*part) })
            .collect();
        let at = order.iter().position(|part| *part == self.focus).unwrap_or(0);
        let by = if back { order.len() - 1 } else { 1 };
        self.focus = order[(at + by) % order.len()];
    }

    fn branch_input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        let Some(mut list) = self.branches.take() else { return Outcome::Stay };
        let found = self.found(&list.text.value);
        let layout = list.lay_out(size, scale, (found.len(), self.found("").len()), None);
        match list.input(view, event, &layout) {
            Pick::Take(at) => {
                if let Some(base) = found.get(at) {
                    self.place = if base.detail == DEFAULT { Place::Fresh } else { Place::From(base.name.clone(), base.detail.clone()) };
                }
            }
            // The words are still there.
            Pick::Back | Pick::Close => {}
            Pick::Stay | Pick::Typed | Pick::Done => self.branches = Some(list),
        }
        Outcome::Stay
    }

    pub fn failed(&mut self, reason: String) {
        self.says = Some(reason);
    }

    pub fn select_all(&mut self) {
        match (&mut self.branches, &mut self.command) {
            (Some(list), _) => list.text.select_all(),
            (None, Some(editor)) if self.focus == Part::Edit => editor.select_all(),
            (None, _) => self.words.select_all(),
        }
    }

    /// Draws it over the window, and tells where the caret is.
    pub fn draw(&self, bar: &Bar, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        picker::behind(size, theme, marks);
        if let Some(list) = &self.branches {
            let found = self.found(&list.text.value);
            let layout = list.lay_out(size, scale, (found.len(), self.found("").len()), None);
            return Some(list.draw(&layout, theme, "Start from which branch?", "No branch found", None, |at| branch(found[at]), marks));
        }
        let c = &theme.chrome;
        let form = self.form(size, scale);
        card::frame(form.card, scale, theme, marks);
        let mut p = Paint { marks, scale };
        if let Some(first) = form.files.first() {
            attached::paint(&mut p, theme, &self.files, &self.thumbs(scale), first.x, first.y, form.words.width);
        }
        let writing = self.focus == Part::Words;
        let caret = self.words.draw_focused(&mut p, form.words, theme, &self.hint(), writing);
        for (part, r) in form.chips {
            let lit = self.opens(part) && (self.hover == Some(part) || self.held == Some(part));
            if self.focus == part {
                card::ring(&mut p, r, 9., theme);
            }
            p.fill(r, 9., tint(c.label, if lit { 0x20 } else { 0x12 }));
            let mut x = r.x + p.px(10.);
            if part == Part::Project {
                let (letters, hue) = bar.tile(&self.source.root, &self.source.project);
                let (ink, under) = theme.hue(hue);
                let side = p.px(18.);
                let tile = Rect { x: r.x + p.px(7.), y: r.y + (r.height - side) / 2, width: side, height: side };
                p.fill(tile, 5.5, under);
                p.text(tile, &letters, Style::Chip, Align::Center, ink);
                x = tile.x + side + p.px(7.);
            } else {
                let icon = match part {
                    Part::Agent if self.agent.is_empty() => Icon::Prompt,
                    Part::Agent => Icon::agent(&self.agent),
                    _ if self.branching() && self.place != Place::Folder => Icon::Branch,
                    _ => Icon::Folder,
                };
                p.sized(Rect { x, width: p.px(14.), ..r }, icon, 14., c.secondary);
                x += p.px(21.);
            }
            let mut end = r.x + r.width - p.px(10.);
            if self.opens(part) {
                p.sized(Rect { x: end - p.px(10.), width: p.px(12.), ..r }, Icon::Down, 12., c.tertiary);
                end -= p.px(14.);
            }
            p.text(Rect { x, width: end - x + 1, ..r }, &self.label_as(part, form.short), Style::Tab, Align::Start, c.label);
        }
        let ready = self.ready();
        let faint = if !ready { 0x50 } else if self.hover == Some(Part::Start) { 0xdd } else { 0xff };
        if self.focus == Part::Start {
            card::ring(&mut p, form.start, 9., theme);
        }
        p.fill(form.start, 9., tint(c.label, faint));
        let name = Rect { x: form.start.x + p.px(14.), ..form.start };
        p.text(name, "Start", Style::Heading, Align::Start, c.card);
        let [from, to] = [c.card, c.label];
        let dim = std::array::from_fn(|i| ((u16::from(from[i]) * 6 + u16::from(to[i]) * 4) / 10) as u8);
        p.text(Rect { width: form.start.width - p.px(13.), ..form.start }, "⏎", Style::Heading, Align::End, dim);
        let mut field = None;
        match (form.setup, self.editing(), self.setup_line()) {
            (Some(r), Some(editor), _) => {
                let focused = self.focus == Part::Edit;
                if focused {
                    card::ring(&mut p, r, 8., theme);
                }
                p.fill(r, 8., tint(c.label, 0x12));
                let caret = editor.draw_focused(&mut p, r, theme, "A command to run first, as in a shell", focused);
                field = focused.then_some(caret);
            }
            (Some(r), None, Some(setup)) => {
                let side = p.px(14.);
                let square = Rect { x: r.x, y: r.y + (r.height - side) / 2, width: side, height: side };
                if self.focus == Part::Setup {
                    card::ring(&mut p, square, 4., theme);
                }
                let lit = matches!(self.hover, Some(Part::Setup));
                p.fill(square, 4., if setup.on { tint(theme.accent(), 255) } else { tint(c.label, if lit { 0x40 } else { 0x28 }) });
                if setup.on {
                    p.sized(square, Icon::Check, 12., [0xff; 3]);
                }
                let says = Rect { x: square.x + side + p.px(8.), width: r.x + r.width - square.x - side - p.px(8.), ..r };
                p.text(says, &setup_says(&setup.command), Style::Note, Align::Start, if setup.on || lit { c.label } else { c.secondary });
                // "Edit…" where the pointer or the focus is on the line.
                if let Some(edit) = form.edit
                    && (matches!(self.hover, Some(Part::Setup | Part::Edit)) || self.focus == Part::Setup)
                {
                    let ink = if self.hover == Some(Part::Edit) { theme.accent() } else { c.secondary };
                    p.text(Rect { x: edit.x + p.px(4.), width: edit.width - p.px(4.), ..edit }, "Edit…", Style::Note, Align::Start, ink);
                }
            }
            _ => {}
        }
        if let (Some(r), Some((says, wrong))) = (form.note, self.note()) {
            p.text(r, &says, Style::Note, Align::Start, if wrong { theme.status_label("error") } else { c.secondary });
        }
        if let (Some(menu), Some((r, _))) = (&self.menu, form.menu) {
            composer::paint_menu_in(&mut p, theme, menu, r, self.menu_none());
        }
        field.or(writing.then_some(caret))
    }

    /// Why a chip says what it says, at a pixel.
    pub fn tip(&self, x: f64, y: f64, size: (usize, usize), scale: f64) -> Option<String> {
        if self.branches.is_some() {
            return None;
        }
        let form = self.form(size, scale);
        match self.at(&form, x, y) {
            // The whole command, where the line says it short.
            Some(Part::Setup) => return self.setup.as_ref().map(|setup| setup.command.clone()),
            Some(Part::Edit) => return Some("Change the command it runs".into()),
            _ => {}
        }
        let (part, _) = form.chips.iter().find(|(_, rect)| rect.contains(x, y))?;
        Some(match part {
            Part::Project => self.source.folder.clone(),
            Part::Agent => {
                let model = self.model_says()?;
                let form = if self.order().chat { " as a chat" } else if self.can_chat() { " in a Terminal" } else { "" };
                format!("{}{form}, with {model}", title(&self.agent))
            }
            _ if !self.source.git => "Without Git there are no branches: it works in the project folder".into(),
            _ if !self.branching() => "Make the first commit to start branches".into(),
            _ if self.place == Place::Folder => "In the project folder: it works on the same files as the project".into(),
            // Its whole words, where the chip says less.
            _ if form.short => format!("{}. A folder and a branch of its own. What is not committed stays where it is", visible(&self.where_to())),
            _ => "A folder and a branch of its own. What is not committed stays where it is".into(),
        })
    }

    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        let mut out = String::new();
        if let Some(list) = &self.branches {
            let found = self.found(&list.text.value);
            let layout = list.lay_out(size, scale, (found.len(), self.found("").len()), None);
            return list.describe(&layout, |at| branch(found[at]));
        }
        let form = self.form(size, scale);
        let reading = if matches!(self.known, Known::Reading(_)) { " reading" } else { "" };
        let _ = writeln!(out, "new-workspace card {}{reading}", form.card);
        let _ = writeln!(out, "new-words field {}{} text {}", form.words, self.words.field.describe(), visible(&self.words.field.value.replace('\n', "⏎")));
        let _ = writeln!(out, "new-hint field {} {}", form.words, self.hint());
        if let (Some(menu), Some((r, rows))) = (&self.menu, &form.menu) {
            for (n, ((name, aside, _), row)) in menu.items.iter().zip(rows).enumerate() {
                let _ = writeln!(out, "new-menu {n} {row} {name}{}", if aside.is_empty() { String::new() } else { format!(" | {aside}") });
                if n == menu.chosen {
                    let _ = writeln!(out, "new-menu-chosen {n}");
                }
            }
            if menu.items.is_empty() {
                let _ = writeln!(out, "new-menu-none {r} {}", self.menu_none());
            }
        }
        for (n, ((file, tile), unfile)) in self.files.iter().zip(&form.files).zip(&form.unfile).enumerate() {
            let _ = writeln!(out, "new-file {n} {tile} {} | {}", file.name, file.says());
            let _ = writeln!(out, "new-unfile {n} {unfile}");
        }
        for (part, rect) in form.chips {
            let name = match part {
                Part::Project => "project",
                Part::Agent => "agent",
                _ => "place",
            };
            let focus = if self.focus == part { " focus" } else { "" };
            let _ = writeln!(out, "chip {name} {rect}{focus} {}", self.label_as(part, form.short));
        }
        let _ = writeln!(out, "button start {}{}", form.start, if self.ready() { "" } else { " off" });
        match (form.setup, self.editing(), self.setup_line()) {
            (Some(rect), Some(editor), _) => {
                let _ = writeln!(out, "setup-field {rect}{} text {}", editor.field.describe(), visible(&editor.field.value.replace('\n', "⏎")));
            }
            (Some(rect), None, Some(setup)) => {
                let (on, focus) = (if setup.on { "on" } else { "off" }, if self.focus == Part::Setup { " focus" } else { "" });
                let _ = writeln!(out, "setup-line {rect} {on}{focus} {}", setup_says(&setup.command));
                if let Some(edit) = form.edit {
                    let _ = writeln!(out, "setup-edit {edit}");
                }
            }
            _ => {}
        }
        if let (Some(rect), Some((says, wrong))) = (form.note, self.note()) {
            let _ = writeln!(out, "new-note {} {rect} {says}", if wrong { "wrong" } else { "plain" });
        }
        out
    }
}

/// What is said of most of them says nothing.
fn branch(base: &Base) -> Item<'_> {
    let detached = base.name == "HEAD";
    Item {
        face: Face::Icon(Icon::Branch),
        name: if detached { "Current commit".into() } else { base.name.as_str().into() },
        aside: if detached { base.short.as_str().into() } else { "".into() },
        end: if base.detail == "Local branch" { "".into() } else { base.detail.as_str().into() },
        ink: None,
        state: None,
    }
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

    /// The card for a project on a computer that keeps names, or does not.
    fn card(names: bool, git: bool) -> NewWorkspace {
        let folder = "/work/orbit".to_owned();
        NewWorkspace {
            connection: Connection::default(),
            source: Source { id: "7f".into(), root: folder.clone(), project: "orbit".into(), folder, branch: String::new(), git },
            words: Editor::task(String::new()),
            agent: String::new(),
            place: Place::Fresh,
            agents: vec![],
            profiles: None,
            profile: String::new(),
            choice: Choice::default(),
            tasks: names,
            chat_agents: vec![],
            chat: false,
            names,
            known: Known::Nothing,
            lost: false,
            branches: None,
            says: None,
            hover: None,
            held: None,
            focus: Part::Words,
            setups: true,
            uploads: true,
            models: false,
            known_setups: HashMap::new(),
            setup: None,
            told: None,
            asking: None,
            queued: None,
            kept: false,
            command: None,
            waker: None,
            files: vec![],
            pictures: RefCell::default(),
            menu: None,
            named: None,
            naming: None,
        }
    }

    #[test]
    fn it_goes_on_from_the_branch_its_computer_told_not_from_what_the_list_still_says() {
        let mut card = card(true, true);
        (card.source.branch, card.place) = ("fix/scroll".into(), Place::Here);
        assert_eq!(card.where_to(), "New branch from fix/scroll");
        let base = |name: &str, detail: &str, key: u8| Base { key: [key; 32], name: name.into(), detail: detail.into(), short: "1f13b37c0".into() };
        let told = |bases| Known::Read(Project { name: "orbit".into(), destination: String::new(), checkouts: vec![], bases, agents: vec![] });
        let offered = |card: &NewWorkspace| card.menu(Part::Place, &Bar::new(Default::default())).into_iter().filter_map(|line| if let Line::Choice(says, ..) = line { Some(says) } else { None }).collect::<Vec<_>>();
        // Back on main since the list last heard.
        card.known = told(vec![base("main", "Current branch", 1), base("fix/scroll", "Local branch", 2)]);
        assert_eq!((card.where_to().as_str(), card.base().unwrap().key), ("New branch from main", [1; 32]));
        assert_eq!(offered(&card), ["New Branch from main", "Other Branch…", "Work in the Project Folder"]);
        // On no branch, the commit is said.
        card.known = told(vec![base("HEAD", "Current branch", 3), base("origin/main", DEFAULT, 1)]);
        assert_eq!(card.where_to(), "New branch from 1f13b37c0");
        assert_eq!(offered(&card), ["New Branch from main", "New Branch from 1f13b37c0", "Work in the Project Folder"]);
        // Nothing committed yet: no branch can start.
        card.known = told(vec![]);
        assert_eq!(card.where_to(), "In the project folder");
    }

    #[test]
    fn files_wait_for_an_agent_to_go_to_and_count_in_the_first_message() {
        let mut card = card(true, true);
        card.agents = vec!["claude".into()];
        let file = |name: &str, path: &str| File { name: name.into(), kind: "text/plain".into(), bytes: 3, path: path.into(), id: None, sent: 0, failed: None, asking: None };
        card.files = vec![file("notes.txt", "/tmp/a b/notes.txt")];
        // The shell takes no first message: the files would go nowhere.
        assert!(!card.ready());
        assert_eq!(card.note(), Some(("Choose an agent for the files to go to.".into(), true)));
        card.agent = "claude".into();
        assert!(card.ready() && card.note().is_none());
        let order = card.order();
        assert!(order.task && order.words.is_empty() && order.files == ["/tmp/a b/notes.txt"]);
        assert_eq!(crate::app::starts::behind("Fix it\n", &order.files), "Fix it /tmp/a\\ b/notes.txt");
        // In a Terminal the paths count in the first message's length.
        card.words.field.value = "x".repeat(crate::projects::TASK_LIMIT - 5);
        assert!(!card.ready());
        card.files.clear();
        assert!(card.ready());
    }

    #[test]
    fn an_agent_that_can_be_a_chat_says_its_form_in_its_chip_and_menu() {
        let mut card = card(true, true);
        card.agents = vec!["claude".into(), "codex".into()];
        card.chat_agents = vec!["claude".into()];
        let bar = Bar::new(super::super::sidebar::Shared::default());
        let says = |card: &NewWorkspace| -> Vec<String> {
            let lines = card.menu(Part::Agent, &bar).into_iter();
            lines
                .map(|line| match line {
                    Line::Choice(title, holds, Change::Form(chat)) => format!("{}{title} ({})", if holds { "✓ " } else { "" }, if chat { "chat" } else { "terminal" }),
                    Line::Choice(title, holds, _) => format!("{}{title}", if holds { "✓ " } else { "" }),
                    Line::Heading(title) => format!("# {title}"),
                    Line::Rule => "—".into(),
                })
                .collect()
        };
        card.agent = "codex".into();
        assert_eq!(says(&card), ["Claude Code", "✓ Codex", "Terminal only"]);
        assert_eq!(card.label(Part::Agent), "Codex");
        card.agent = "claude".into();
        // No chip of its own: the agent's menu has the choice.
        assert_eq!(card.parts(), [Part::Project, Part::Agent, Part::Place]);
        assert_eq!(says(&card), ["✓ Claude Code", "Codex", "Terminal only", "—", "As a Chat (chat)", "✓ In a Terminal (terminal)"]);
        assert_eq!((card.label(Part::Agent), card.order().chat), ("Claude Code".to_owned(), false));
        card.chat = true;
        assert_eq!(says(&card)[4..], ["✓ As a Chat (chat)", "In a Terminal (terminal)"]);
        assert_eq!((card.label(Part::Agent), card.order().chat), ("Claude Code as a Chat".to_owned(), true));
        // A shell is no chat, whatever was chosen for agents.
        card.agent = String::new();
        assert!(!card.order().chat);
        assert_eq!(card.label(Part::Agent), "Terminal");
        assert_eq!(says(&card), ["Claude Code", "Codex", "✓ Terminal only"]);
    }

    #[test]
    fn the_agents_menu_has_its_models_once_known_and_the_chip_says_the_one_chosen() {
        use crate::models::{Choice, Model};
        let mut card = card(true, true);
        card.agents = vec!["claude".into(), "codex".into(), "agy".into()];
        card.chat_agents = vec!["claude".into()];
        card.agent = "claude".into();
        card.models = true;
        let bar = Bar::new(super::super::sidebar::Shared::default());
        let says = |card: &NewWorkspace| -> Vec<String> {
            let lines = card.menu(Part::Agent, &bar).into_iter();
            lines
                .map(|line| match line {
                    Line::Choice(title, holds, _) => format!("{}{title}", if holds { "✓ " } else { "" }),
                    Line::Heading(title) => format!("# {title}"),
                    Line::Rule => "—".into(),
                })
                .collect()
        };
        let model = |id: &str, label: &str, efforts: &[&str]| Model { id: id.into(), label: label.into(), efforts: efforts.iter().map(|e| (*e).to_owned()).collect(), default: String::new() };
        // Nothing waits for the list: until it is there, the part isn't.
        assert_eq!(says(&card).len(), 7);
        let haiku = model("claude-haiku-5-5", "Haiku 5.5", &["low", "high"]);
        let opus = model("claude-opus-5-5", "Opus 5.5", &["low", "medium", "high", "xhigh", "max"]);
        card.connection.listed("claude", vec![haiku.clone(), opus.clone()]);
        card.connection.listed("codex", vec![]);
        assert_eq!(says(&card)[7..], ["—", "# Model", "✓ Default", "Haiku 5.5", "Opus 5.5"]);
        assert_eq!(card.label(Part::Agent), "Claude Code");
        card.connection.choose("claude", Choice { model: "claude-haiku-5-5".into(), effort: String::new(), ..Default::default() });
        assert_eq!(says(&card)[10..], ["✓ Haiku 5.5", "Opus 5.5", "—", "# Effort", "✓ Default", "Low", "High"]);
        assert_eq!(card.label(Part::Agent), "Haiku 5.5");
        card.connection.choose("claude", Choice { model: "claude-haiku-5-5".into(), effort: "high".into(), ..Default::default() });
        assert_eq!(card.label(Part::Agent), "Haiku 5.5 · High");
        // As a chat it says no more; the tip tells the form.
        card.chat = true;
        assert_eq!(card.label(Part::Agent), "Haiku 5.5 · High");
        let form = card.form((1280, 800), 2.);
        let chip = form.chips.iter().find(|(part, _)| *part == Part::Agent).unwrap().1;
        let at = (f64::from(chip.x + chip.width / 2), f64::from(chip.y + chip.height / 2));
        assert_eq!(card.tip(at.0, at.1, (1280, 800), 2.).as_deref(), Some("Claude Code as a chat, with Haiku 5.5 · High"));
        assert_eq!((card.order().choice.model, card.order().choice.effort), ("claude-haiku-5-5".to_owned(), "high".to_owned()));
        // Each agent has its own, and one without a list has no part.
        card.agent = "codex".into();
        assert_eq!((card.label(Part::Agent), says(&card).len(), card.order().choice.model), ("Codex".to_owned(), 4, String::new()));
        // A model gone from the list is as set again.
        card.agent = "claude".into();
        card.connection.listed("claude", vec![opus]);
        assert_eq!((card.label(Part::Agent), card.order().choice.model), ("Claude Code as a Chat".to_owned(), String::new()));
        // Antigravity names a model with its level, as it lists them.
        card.agent = "agy".into();
        card.connection.listed("agy", vec![Model { default: "low".into(), ..model("gemini-4-neon", "Gemini 4 Neon", &["low", "xhigh"]) }]);
        card.connection.choose("agy", Choice { model: "gemini-4-neon".into(), effort: String::new(), ..Default::default() });
        assert_eq!((card.order().choice.model, card.order().choice.effort), ("gemini-4-neon-low".to_owned(), "low".to_owned()));
        card.connection.choose("agy", Choice { model: "gemini-4-neon".into(), effort: "xhigh".into(), ..Default::default() });
        assert_eq!((card.label(Part::Agent), card.order().choice.model), ("Gemini 4 Neon · XHigh".to_owned(), "gemini-4-neon-xhigh".to_owned()));
        // A computer before 0.19 is told none.
        card.models = false;
        assert_eq!((card.label(Part::Agent), card.order().choice.model), ("Antigravity".to_owned(), String::new()));
    }

    #[test]
    fn a_computer_before_0_16_says_what_becomes_of_work_in_a_folder_it_has() {
        let tab = Some(("It opens as a tab of orbit. Update Moonship on this computer to keep it apart.".to_owned(), false));
        assert_eq!(card(true, false).note(), None);
        assert_eq!(card(false, false).note(), tab);
        let mut shared = card(false, true);
        assert_eq!(shared.note(), None, "a branch is kept apart by every version");
        shared.place = Place::Folder;
        assert_eq!(shared.note(), tab);
    }

    #[test]
    fn the_line_says_a_command_by_its_first_words_and_an_ellipsis_where_more_follows() {
        for (command, says) in [
            ("pnpm install --frozen-lockfile", "Run pnpm install first"),
            ("yarn install --immutable", "Run yarn install first"),
            ("make deps", "Run make deps first"),
            ("pnpm install && pnpm build", "Run pnpm install… first"),
            ("npm ci\nnpm run build\n", "Run npm ci… first"),
            ("cp .env.example .env; pnpm i", "Run cp .env.example .env… first"),
            ("docker compose run web setup", "Run docker compose run web… first"),
            ("./scripts/setup.sh", "Run ./scripts/setup.sh first"),
        ] {
            assert_eq!(setup_says(command), says, "{command:?}");
        }
    }

    #[test]
    fn the_setup_has_a_line_where_something_new_is_made_and_the_line_is_in_the_tab_order() {
        let mut card = card(true, true);
        card.agent = "claude".into();
        card.agents = vec!["claude".into()];
        let has = |card: &NewWorkspace| card.describe((1280, 800), 2.).lines().find(|line| line.starts_with("setup-line ")).map(str::to_owned);
        // Nothing known: no line.
        assert_eq!(has(&card), None);
        card.setup = Some(Setup { command: "pnpm install --frozen-lockfile".into(), on: false, from: "pnpm-lock.yaml".into() });
        assert!(has(&card).is_some_and(|line| line.ends_with(" off Run pnpm install first")), "{:?}", has(&card));
        // In the project's own folder nothing is made, nor on a computer
        // that runs none.
        card.place = Place::Folder;
        assert_eq!(has(&card), None);
        card.place = Place::Fresh;
        card.setups = false;
        assert_eq!(has(&card), None);
        card.setups = true;
        // After Start, before the words again.
        let mut seen = vec![];
        for _ in 0..6 {
            card.tab(false);
            seen.push(card.focus);
        }
        assert_eq!(seen, [Part::Project, Part::Agent, Part::Place, Part::Start, Part::Setup, Part::Words]);
        // The whole command is the line's tip, and the line makes way for
        // its field.
        let line = card.form((1280, 800), 2.).setup.unwrap();
        let (x, y) = (f64::from(line.x + line.width / 2), f64::from(line.y + line.height / 2));
        assert_eq!(card.tip(x, y, (1280, 800), 2.).as_deref(), Some("pnpm install --frozen-lockfile"));
        card.edit_setup();
        assert_eq!(card.focus, Part::Edit);
        assert_eq!(has(&card), None);
        let field = card.describe((1280, 800), 2.).lines().find(|line| line.starts_with("setup-field ")).map(str::to_owned);
        assert!(field.is_some_and(|line| line.ends_with(" text pnpm install --frozen-lockfile")));
        card.leave_setup();
        assert_eq!((card.focus, card.command.is_none()), (Part::Words, true));
    }

    #[test]
    fn one_that_is_too_old_for_branches_is_called_by_its_name() {
        let mut card = card(false, true);
        card.known = Known::Failed(Issue::Old);
        assert_eq!(card.note(), Some(("Update Moonship on this computer to start a branch there.".into(), true)));
    }
}

//! New work: what is to be done, in which project, by which agent and from
//! where. The chat's own composer takes the task, on a page of the main
//! area, and the rest is filled in already. Starting it is the window's
//! work, so that the next one can be written while the last is still being
//! made.
use super::{
    agent_picker::Chosen,
    attached::{self, File},
    card::{self, Paint, tint},
    connection::Connection,
    conversations::{Conversation, Conversations},
    glyphs::Style,
    icons::Icon,
    multiline::Editor,
    new_tab::{Profile, Told},
    picker::{self, Face, Item, Pick, Picker},
    projects::{self, Setup, Workspace},
    renderer::{Align, Mark},
    sidebar::{self, Bar, Rect},
    talk::{
        composer::{self, Composer, Menu, Press, Shown, Who},
        pictures::Pictures,
    },
    text_field::visible,
    theme::Theme,
};
use crate::{
    agents::Agent,
    chat::js::J,
    models::{Choice, effort_label_of},
    review::workspaces::{self, Answer, Base, Call, DEFAULT, Issue, Project},
    usage::Problem,
};

mod page;
mod place;
pub use page::Room;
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
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Source {
    pub id: String,
    pub root: String,
    /// What the list calls its project.
    pub project: String,
    pub folder: String,
    pub branch: String,
    pub git: bool,
    /// The profile the project was last started with, as its computer
    /// tells it (empty for a Terminal only), and whether its last new
    /// workspace worked in its folder.
    pub started: Option<String>,
    pub in_folder: Option<bool>,
    /// Since 0.29: where its work always goes, its own folder or one of
    /// its own, where a person said; and whether its computer keeps that.
    pub always_in_folder: Option<bool>,
    pub carries: bool,
}

impl Source {
    pub fn of(ws: &Workspace, bar: &Bar) -> Self {
        let last = bar.projects.last_start.as_ref();
        Self {
            id: ws.id.clone(),
            root: ws.root.clone(),
            project: bar.called(&ws.root, &ws.project),
            folder: ws.folder.clone(),
            branch: ws.branch.clone(),
            git: ws.git,
            started: last.and_then(|last| last.of_project(&ws.root)).map(str::to_owned),
            in_folder: last.and_then(|last| last.in_folder(&ws.root)),
            always_in_folder: last.and_then(|last| last.always_in_folder(&ws.root)),
            carries: last.is_some_and(|last| last.carries),
        }
    }

    /// Where its last new workspace went: there again, a branch of its own
    /// where nothing says.
    fn place(&self) -> Place {
        if self.in_folder == Some(true) { Place::Folder } else { Place::Fresh }
    }

    /// The profile it was last started with, where it is one there still:
    /// a Terminal only, again.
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
    /// The composer's "+", for pictures and files.
    Plus,
    /// A conversation of the project to go on with, and the link to all of
    /// them.
    Resume(usize),
    All,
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
    /// Since 0.29: the place chosen is where the project's work always
    /// goes, or, where it is already, no longer.
    AlwaysPlace,
}

/// A line of one of its menus: what it says, whether it holds now, and what
/// it does.
pub enum Line {
    Choice(String, bool, Change),
    Rule,
}

pub enum Outcome {
    Stay,
    Close,
    Start,
    Menu(Part, Rect),
    /// The pictures and files to go with the words are to be chosen.
    Files,
    /// A conversation goes on instead, or all of them are to be looked
    /// through.
    Resume(Conversation),
    Conversations,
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
    /// None in a window with no project yet: its folder is asked for.
    pub source: Option<Source>,
    /// A folder was chosen for it and is being made a project; and Return
    /// was pressed meanwhile, to start once it is.
    adding: bool,
    waiting: bool,
    /// Its project was in the list since it was chosen: gone from it, it
    /// was forgotten.
    listed: bool,
    /// Its folder was made a project here a moment ago, and the list does
    /// not have its row yet.
    added: bool,
    /// Its profile is signed out, and a Return here opened its sign-in.
    signing: bool,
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
    /// The computer notes what its starts are made with: then the page
    /// opens with what its project was last started with.
    notes_starts: bool,
    /// A profile was chosen on this page by hand: another project chosen
    /// keeps it.
    by_hand: bool,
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
    /// A line of what is kept while this card is up, as an issue's card
    /// says that the draft before it is.
    kept_note: Option<&'static str>,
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
    /// The thumbnails of the pictures that go with the words.
    pictures: RefCell<Pictures>,
    /// The files "@" names: of the project and the branch it starts from,
    /// or the folder, by their keys; and those asked for.
    named: Option<(Naming, Result<Vec<String>, String>)>,
    naming: Option<(Naming, mpsc::Receiver<Result<String, String>>)>,
    /// The conversations of its computer, asked for as the page opens.
    recent: Conversations,
    /// How far the page is scrolled, in points, where it is higher than
    /// the window.
    scrolled: f64,
    /// The menu of the place, while it stands: the choice lit, by its
    /// place among them.
    place_menu: Option<usize>,
    /// Where the project's work always goes, as its place asked, for the
    /// window to tell its computer: the project's root and `folder`,
    /// `branch` or `none`.
    always_asked: Option<(String, &'static str)>,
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

/// What the agent chip says of a program: the shell as the picker names
/// it.
fn shell_or(program: &str) -> &str {
    if program.is_empty() { "Terminal only" } else { title(program) }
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

impl NewWorkspace {
    pub fn open(view: View, bar: &Bar, connection: Connection, source: Option<Source>, here: bool, (words, files): (String, Vec<String>)) -> Self {
        let agents = bar.projects.task_agents.clone();
        let profiles: Option<Vec<Profile>> = bar.projects.profiles.as_ref().map(|all| all.iter().filter(|profile| agents.iter().any(|name| name == profile.agent.name())).cloned().collect());
        let agent = connection
            .last_program()
            .filter(|name| name.is_empty() || agents.contains(name))
            .or_else(|| agents.first().cloned())
            .unwrap_or_default();
        let started = bar.projects.last_start.as_ref();
        let profile = profiles
            .as_ref()
            .and_then(|profiles| {
                let known = |id: &String| id.is_empty() || profiles.iter().any(|profile| profile.id == *id);
                let first = || profiles.first().map(|profile| profile.id.clone());
                match started {
                    // The one the project was last started with, else the
                    // one the computer was, where they are there still;
                    // else the first.
                    Some(computer) => source.as_ref().and_then(|source| source.profile(profiles)).or_else(|| computer.computer.clone().filter(known)).or_else(first),
                    // A computer that tells none of it: the one chosen on
                    // this page last, else the first.
                    None => connection.last_program().filter(known).or_else(first),
                }
            })
            .unwrap_or_default();
        let known_setups: HashMap<_, _> = bar.projects.mains().filter_map(|ws| Some((ws.root.clone(), ws.setup.clone()?))).collect();
        let setup = source.as_ref().and_then(|source| known_setups.get(&source.root).cloned());
        let connection_of_recent = connection.clone();
        let mut card = Self {
            lost: connection.disconnected(),
            connection,
            place: if here { Place::Here } else { source.as_ref().map_or(Place::Fresh, Source::place) },
            source,
            adding: false,
            waiting: false,
            listed: false,
            added: false,
            signing: false,
            composer: {
                let mut composer = Composer::new(None);
                composer.set(&words);
                composer.files = files.iter().filter_map(|path| File::of(path)).collect();
                composer
            },
            agent,
            agents,
            profiles,
            profile: String::new(),
            notes_starts: started.is_some(),
            by_hand: false,
            choice: Choice::default(),
            tasks: bar.projects.tasks,
            chat_agents: bar.projects.chat_agents.clone(),
            chat: false,
            names: bar.projects.named_workspaces,
            known: Known::Nothing,
            branches: None,
            says: None,
            kept_note: None,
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
            pictures: RefCell::default(),
            named: None,
            naming: None,
            recent: {
                let waker = view.waker();
                Conversations::new(connection_of_recent, !bar.projects.ready || bar.projects.conversations, move || waker.wake())
            },
            scrolled: 0.,
            place_menu: None,
            always_asked: None,
        };
        card.read(view);
        card.read_setup();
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
        card
    }

    /// The profile chosen, where its computer read it as signed out: a
    /// start with it could only fail, and Return opens its sign-in instead.
    /// A computer that cannot tell it says nothing, and it starts as ever.
    pub fn signed_out(&self) -> Option<&Profile> {
        self.chosen_profile().filter(|profile| matches!(self.connection.reading(&profile.id), Some(Told::Problem(Problem::SignedOut))))
    }

    /// A Return here opened the sign-in of the profile `id`: while it is
    /// read as signed out, the page says so.
    pub fn signing_in(mut self, id: Option<&str>) -> Self {
        self.signing = id.is_some_and(|id| id == self.profile);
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
    }

    fn chosen_profile(&self) -> Option<&Profile> {
        self.profiles.as_ref()?.iter().find(|profile| profile.id == self.profile)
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
            (Some(before), Some(since)) if before != since && before == (self.choice.model.clone(), self.choice.effort.clone()) => Some(since),
            _ => None,
        };
        self.profiles = Some(now);
        let Some((model, effort)) = follows else { return false };
        self.choice = Choice { model, effort, ..Default::default() };
        true
    }

    /// With what was asked for before, and why it came to nothing.
    pub fn again(view: View, bar: &Bar, connection: Connection, order: Order, says: String) -> Self {
        let mut card = Self::open(view, bar, connection, Some(order.source), false, (order.words, order.files));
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

    /// With a line of what is kept while it is up.
    pub fn with_kept_note(mut self, note: Option<&'static str>) -> Self {
        self.kept_note = note;
        self
    }

    /// Opening agents as chats, as the settings say.
    pub fn with_form(mut self, chat: bool) -> Self {
        self.chat = chat;
        self
    }

    /// With the profile chosen on the page put away before, where it is
    /// one there still: it is part of what was written.
    pub fn with_chosen(mut self, chosen: Option<String>) -> Self {
        if let Some(id) = chosen.filter(|id| self.profiles.as_ref().is_some_and(|profiles| id.is_empty() || profiles.iter().any(|profile| profile.id == *id))) {
            self.by_hand = true;
            self.take_profile(id);
        }
        self
    }

    /// The profile chosen on it by hand, to come back with what was
    /// written on it.
    pub fn chosen_by_hand(&self) -> Option<String> {
        (self.by_hand && self.profiles.is_some()).then(|| self.profile.clone())
    }

    /// Whether the agent chosen can be a chat here: only then does its
    /// menu offer the form.
    fn can_chat(&self) -> bool {
        !self.agent.is_empty() && self.chat_agents.contains(&self.agent)
    }

    /// How it opens, where its agent can be both: as a chat or in a
    /// Terminal.
    pub fn form_shown(&self) -> Option<bool> {
        self.can_chat().then_some(self.chat)
    }

    pub fn order(&self) -> Order {
        Order {
            source: self.source.clone().unwrap_or_default(),
            words: self.composer.editor.field.value.trim().to_owned(),
            agent: self.agent.clone(),
            place: if self.branching() { self.place.clone() } else { Place::Folder },
            task: self.takes_task() && (!self.composer.editor.field.value.trim().is_empty() || !self.composer.files.is_empty()),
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
    /// differs, the account first, then its model and effort.
    pub fn take(&mut self, view: View, chosen: &Chosen) {
        let before = self.chosen();
        let said = chosen.profile.clone().unwrap_or_default();
        if chosen.profile != before.profile {
            self.change(view, if self.profiles.is_some() { Change::Profile(said) } else { Change::Agent(said) });
        }
        if !self.agent.is_empty() {
            if chosen.model != self.chosen().model {
                self.change(view, Change::Model(chosen.model.clone()));
            }
            if chosen.effort != self.chosen().effort {
                self.change(view, Change::Effort(chosen.effort.clone()));
            }
        }
    }

    /// What its place asked of where the project's work always goes, once.
    pub fn take_always(&mut self) -> Option<(String, &'static str)> {
        self.always_asked.take()
    }

    /// Where the files are, on this computer.
    pub fn paths(&self) -> Vec<String> {
        self.composer.files.iter().map(|f| f.path.display().to_string()).collect()
    }

    /// Takes pictures and files to go with the words, as a chat's composer
    /// takes them; whether each could be. A folder is not one: its path is
    /// written instead.
    fn attach(&mut self, path: &str) -> bool {
        let Some(file) = File::of(path) else { return false };
        match attached::admit(&self.composer.files, &file) {
            Ok(()) => self.composer.files.push(file),
            Err(why) => self.says = Some(why),
        }
        true
    }

    /// Takes the pictures and files chosen with its "+".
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
            let model = &self.choice.model;
            let model = self.connection.models(&self.agent).and_then(|models| models.iter().find(|m| m.id == *model).map(|m| m.label.clone())).unwrap_or_else(|| model.clone());
            let says = [model, if self.choice.effort.is_empty() { String::new() } else { effort_label_of(&self.agent, &self.choice.effort) }];
            return Some(says.into_iter().filter(|said| !said.is_empty()).collect::<Vec<_>>().join(" · ")).filter(|said| !said.is_empty());
        }
        let chosen = self.connection.chosen(&self.agent);
        let model = self.connection.models(&self.agent)?.iter().find(|m| m.id == chosen.model)?.label.clone();
        Some(if chosen.effort.is_empty() { model } else { format!("{model} · {}", effort_label_of(&self.agent, &chosen.effort)) })
    }

    fn takes_task(&self) -> bool {
        self.tasks && !self.agent.is_empty()
    }

    /// Whether there is a commit to start a branch from. While that is not
    /// known, a repository is taken to have one.
    fn branching(&self) -> bool {
        self.source.as_ref().is_some_and(|source| source.git) && !matches!(&self.known, Known::Read(project) if project.bases.is_empty())
    }

    /// Asks the computer what the project's setup is now: its file may say
    /// something else since the list was read.
    fn read_setup(&mut self) {
        if self.setups && self.source.is_some() {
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
        let Some(root) = self.source.as_ref().map(|source| source.root.clone()) else { return };
        let (tx, rx) = mpsc::channel();
        let (connection, waker) = (self.connection.clone(), self.waker.clone());
        let mut args = vec!["setup".to_owned(), root];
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
                if let Some(root) = self.source.as_ref().map(|source| source.root.clone()) {
                    match &state {
                        Some(state) => self.known_setups.insert(root, state.clone()),
                        None => self.known_setups.remove(&root),
                    };
                }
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
        let Some(source) = self.source.as_ref().filter(|source| source.git) else { return };
        let (tx, rx) = mpsc::channel();
        let (connection, waker) = (self.connection.clone(), view.waker());
        let (id, folder, names) = (source.id.clone(), source.folder.clone(), self.names);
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
        let told = self.poll_setup() | self.pictures.get_mut().poll() | self.poll_named() | self.recent.poll();
        let branches = self.wake_branches(view);
        // The branch "@" names files of may be known only now.
        if branches && self.composer.menu.is_some() {
            self.follow();
        }
        told | branches
    }

    /// What "@" names files of: the project, and the branch it starts
    /// from or "" for its folder as it is; none while the branch is not
    /// known.
    fn naming_key(&self) -> Option<Naming> {
        let id = self.source.as_ref()?.id.clone();
        if !self.branching() || self.place == Place::Folder {
            return Some((id, String::new()));
        }
        Some((id, self.base()?.key.iter().map(|byte| format!("{byte:02x}")).collect()))
    }

    /// The menu for what is written now: the files whose names have what
    /// follows an "@", asked for of the computer the first time. A "/"
    /// opens nothing here.
    fn follow(&mut self) {
        // Without a project there are no files to name.
        let found = composer::token_in(&self.composer.editor.field).filter(|_| self.source.is_some());
        let Some((true, at, query)) = found else {
            self.composer.menu = None;
            return;
        };
        let key = self.naming_key();
        let named = self.named.as_ref().filter(|(of, _)| Some(of) == key.as_ref()).map(|(_, files)| files);
        let items = match named {
            Some(Ok(files)) => composer::files_named(files, &query.to_lowercase()),
            // A computer before 0.19 names no files: no menu there.
            Some(Err(why)) if why == crate::projects::UNKNOWN => {
                self.composer.menu = None;
                return;
            }
            _ => vec![],
        };
        if named.is_none() && self.naming.as_ref().is_none_or(|(of, _)| Some(of) != key.as_ref()) && let Some(key) = key {
            self.ask_named(key);
        }
        let chosen = self.composer.menu.as_ref().filter(|m| m.query == query).map_or(0, |m| m.chosen.min(items.len().saturating_sub(1)));
        self.composer.menu = Some(Menu { files: true, at, query, items, chosen, hints: Vec::new() });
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
        if self.composer.menu.is_some() {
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
        let Some(menu) = self.composer.menu.take() else { return false };
        let Some((_, _, insert)) = menu.items.get(menu.chosen).cloned() else { return false };
        let f = &mut self.composer.editor.field;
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
            _ => self.source.as_ref().map_or("", |source| &source.branch),
        }
    }

    fn note(&self) -> Option<(String, bool)> {
        if let Some(says) = &self.says {
            return Some((says.clone(), true));
        }
        if self.connection.disconnected() {
            return Some((format!("{} is not connected.", self.computer()), true));
        }
        if self.signed_out().is_some() {
            // The chip names it; the words wait on the page for it.
            let says = if self.signing { "Finish the sign-in in its Terminal, then press Return" } else { "Not signed in: Return opens its sign-in" };
            return Some((says.into(), false));
        }
        if let Some(source) = self.source.as_ref().filter(|_| !self.names && (!self.branching() || self.place == Place::Folder)) {
            return Some((format!("It opens as a tab of {}. Update Moonship on {} to keep it apart.", visible(&source.project), self.computer()), false));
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
        self.kept_note.map(|note| (note.to_owned(), false))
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
        self.composer.files.is_empty() || self.takes_task() && (self.uploads || !self.connection.remote() || self.chat && self.can_chat())
    }

    /// What a press on a chip offers.
    pub fn menu(&self, part: Part, bar: &Bar) -> Vec<Line> {
        match part {
            Part::Project => {
                let mut lines: Vec<_> = bar
                    .projects
                    .mains()
                    .map(|ws| Line::Choice(bar.called(&ws.root, &ws.project), self.source.as_ref().is_some_and(|source| ws.root == source.root), Change::Project(Source::of(ws, bar))))
                    .collect();
                lines.extend([Line::Rule, Line::Choice("Open Folder…".into(), false, Change::Folder)]);
                lines
            }
            // The page draws it, a line under each title: see `place`.
            Part::Place => self
                .places()
                .into_iter()
                .filter_map(|way| match way {
                    None => Some(Line::Rule),
                    Some(way) => way.change.map(|change| Line::Choice(way.title, way.holds, change)),
                })
                .collect(),
            _ => vec![],
        }
    }

    pub fn change(&mut self, view: View, change: Change) {
        self.place_menu = None;
        self.keep_setup();
        self.says = None;
        self.focus = Part::Words;
        match change {
            Change::Project(source) => {
                (self.adding, self.added) = (false, false);
                if self.source.as_ref().is_none_or(|known| known.root != source.root) {
                    self.listed = false;
                    self.settle();
                    self.setup = self.known_setups.get(&source.root).cloned();
                    // A choice of files or a branch was about the last one:
                    // the place is where this one's last new workspace was,
                    // and so is the profile, unless one was chosen here.
                    self.place = source.place();
                    if !self.by_hand
                        && self.notes_starts
                        && let Some(id) = self.profiles.as_deref().and_then(|profiles| source.profile(profiles))
                    {
                        self.take_profile(id);
                    }
                    self.source = Some(source);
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
                self.by_hand = true;
                self.take_profile(id);
            }
            Change::Place(place) => {
                self.place = place;
                self.composer.menu = None;
            }
            // Where the work goes now, always from now; or, where it does
            // already, where it went last again.
            Change::AlwaysPlace => {
                let folder = self.place == Place::Folder;
                if let Some(source) = &mut self.source {
                    let always = if source.always_in_folder == Some(folder) { None } else { Some(folder) };
                    source.always_in_folder = always;
                    let word = match always {
                        Some(true) => "folder",
                        Some(false) => "branch",
                        None => "none",
                    };
                    self.always_asked = Some((source.root.clone(), word));
                }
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

    /// Whether a chip opens a menu: the place's once there is a project,
    /// which says why it is in its own folder where it has no branches.
    fn opens(&self, part: Part) -> bool {
        part != Part::Place || self.source.is_some()
    }

    fn label(&self, part: Part) -> String {
        match part {
            Part::Project => self.source.as_ref().map_or_else(|| "Choose a folder…".into(), |source| visible(&source.project)),
            // The model chosen says enough: the form is in its menu and
            // its tip.
            // A profile of a name of its own says it.
            Part::Agent if let Some(profile) = self.signed_out() => format!("{} · Sign in", profile.title),
            Part::Agent if self.profiles.is_some() => {
                let name = self.chosen_profile().map(|profile| profile.name.clone()).unwrap_or_default();
                match (name.is_empty(), self.model_says()) {
                    (true, Some(model)) => model,
                    (false, Some(model)) => format!("{name} · {model}"),
                    _ => {
                        let named = self.chosen_profile().map_or_else(|| shell_or(&self.agent).to_owned(), |profile| profile.title.clone());
                        if self.order().chat { format!("{named} as a Chat") } else { named }
                    }
                }
            }
            Part::Agent => match self.model_says() {
                Some(model) => model,
                None if self.order().chat => format!("{} as a Chat", title(&self.agent)),
                None => shell_or(&self.agent).into(),
            },
            Part::Place => visible(&self.where_to()),
            Part::Words | Part::Start | Part::Setup | Part::Edit | Part::Unfile(_) | Part::Plus | Part::Resume(_) | Part::All => String::new(),
        }
    }

    /// What the empty composer says; with a project whose files "@" names,
    /// that too: since 0.19, with files taken from another computer.
    fn hint(&self) -> String {
        match (self.takes_task(), self.source.is_some() && self.uploads) {
            (false, _) => "Name the workspace".into(),
            (true, false) => format!("Describe a task for {}", title(&self.agent)),
            (true, true) => format!("Describe a task for {}. @ names a file", title(&self.agent)),
        }
    }

    /// The keys go to the words again: ⌘N, or "New workspace" in the
    /// Sidebar, while the page is there.
    pub fn write_again(&mut self) {
        if self.branches.is_none() && self.command.is_none() {
            self.focus = Part::Words;
        }
    }

    /// What is written goes to the field that has the focus.
    fn writing_to(&mut self) -> &mut Editor {
        match &mut self.command {
            Some(editor) if self.focus == Part::Edit => editor,
            _ => {
                self.focus = Part::Words;
                &mut self.composer.editor
            }
        }
    }

    pub fn input(&mut self, view: View, event: &Event, bar: &Bar, room: Room) -> Outcome {
        view.request_frame();
        if self.branches.is_some() {
            return self.branch_input(view, event, room.size, room.scale);
        }
        // The menu of the place takes the keys and the pointer while it
        // stands; anything else puts it away first.
        if self.place_menu.is_some() {
            if matches!(event, Event::Key(_) | Event::Text(_) | Event::Marked { .. } | Event::Mouse(_) | Event::Scroll(_) | Event::Left) {
                return self.place_input(view, event, bar, room);
            }
            self.place_menu = None;
        }
        let before = (self.composer.editor.field.value.len(), self.composer.editor.field.cursor, self.composer.editor.field.value.clone());
        let files = self.composer.files.len();
        let outcome = self.input_page(view, event, bar, room);
        if files != self.composer.files.len() || before.2 != self.composer.editor.field.value {
            self.keep_in_view(bar, room);
        }
        // What is written, or where the cursor went, may name a file.
        if self.focus != Part::Words || !matches!(outcome, Outcome::Stay) {
            self.composer.menu = None;
        } else if before != (self.composer.editor.field.value.len(), self.composer.editor.field.cursor, self.composer.editor.field.value.clone()) {
            self.follow();
        }
        outcome
    }

    fn input_page(&mut self, view: View, event: &Event, bar: &Bar, room: Room) -> Outcome {
        let form = self.form(bar, room);
        let scale = room.scale;
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => return self.key(view, key, &form, scale),
            Event::Text(words) | Event::Paste(words) if self.focus == Part::Edit && self.command.is_some() => {
                let _ = self.writing_to().insert(words);
            }
            // Files copied in the Finder go with the words, as dropped ones.
            Event::Paste(_) if let files = view.pasteboard_files() && !files.is_empty() => {
                let items = files.into_iter().map(Dropped::File).collect();
                return self.input_page(view, &Event::Drop { items, x: 0., y: 0. }, bar, room);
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
                    _ => &self.composer.editor.field,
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
                self.composer.editor.scroll(scroll.dy, scroll.precise, form.words, scale);
            }
            // Higher than the window, the page scrolls.
            Event::Scroll(scroll) => {
                let by = if scroll.precise { scroll.dy } else { scroll.dy * 16. };
                self.scrolled = (self.scrolled - by).clamp(0., f64::from(form.most) / scale);
            }
            Event::Left => (self.hover, self.held) = (None, None),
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
                if self.composer.editor.mouse(mouse, form.words, scale) {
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
                        self.held = part;
                        // A menu opens on the press, as everywhere.
                        if let Some(chip) = part.filter(|part| matches!(part, Part::Project | Part::Agent | Part::Place)) {
                            return self.press(chip, &form);
                        }
                    }
                    MouseKind::Up if self.held.is_some() && self.held == part => {
                        if let Some(Part::Resume(at)) = part
                            && let Some(conversation) = self.recent(bar).get(at).map(|c| (*c).clone())
                        {
                            self.held = None;
                            return Outcome::Resume(conversation);
                        }
                        if let Some(part) = self.held.take().filter(|part| !matches!(part, Part::Project | Part::Agent | Part::Place | Part::Words)) {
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
        if !self.composer.editor.insert(words) {
            self.says = Some("That is too long for a first message. Put it in a file and name the file here.".into());
        }
    }

    fn press(&mut self, part: Part, form: &page::Form) -> Outcome {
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
                if at < self.composer.files.len() {
                    self.composer.files.remove(at);
                    self.says = None;
                }
                self.hover = None;
                Outcome::Stay
            }
            Part::Plus => Outcome::Files,
            Part::All => Outcome::Conversations,
            // Only a press resumes one: see `input_page`.
            Part::Resume(_) => Outcome::Stay,
            Part::Place if self.opens(part) => {
                self.held = None;
                self.open_places();
                Outcome::Stay
            }
            part => {
                self.held = None;
                let rect = if part == Part::Agent { form.dock.card } else { form.chips.iter().find(|(chip, _)| *chip == part).map_or(form.start, |(_, rect)| *rect) };
                if self.opens(part) { Outcome::Menu(part, rect) } else { Outcome::Stay }
            }
        }
    }

    fn key(&mut self, view: View, key: &Key, form: &page::Form, scale: f64) -> Outcome {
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
        if !key.composing && self.focus == Part::Words && self.composer.menu.is_some() {
            match key.code {
                0x35 => {
                    self.composer.menu = None;
                    return Outcome::Stay;
                }
                0x24 | 0x4c | 0x30 if held == 0 && key.modifiers & modifiers::COMMAND == 0 => {
                    if !self.accept() {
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
        let before = self.composer.editor.field.value.len();
        self.composer.editor.key(view, key, form.words, scale);
        if self.composer.editor.field.value.len() != before {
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
        (self.adding, self.waiting) = (false, false);
    }

    /// Follows the list: a project that was in it and is gone was
    /// forgotten, and the page goes on with `next`, or with none. Whether
    /// that was so.
    pub fn follow_list(&mut self, view: View, bar: &Bar, next: impl FnOnce() -> Option<Source>) -> bool {
        let Some(source) = &self.source else { return false };
        if bar.projects.workspaces.iter().any(|ws| ws.root == source.root) {
            self.listed = true;
            return false;
        }
        if !self.listed {
            return false;
        }
        match next() {
            Some(next) => self.change(view, Change::Project(next)),
            None => {
                self.settle();
                (self.source, self.listed, self.place, self.setup, self.told, self.known) = (None, false, Place::Fresh, None, None, Known::Nothing);
            }
        }
        true
    }

    /// A folder was chosen for a page with no project: it is being made
    /// one.
    pub fn adding_folder(&mut self) {
        if self.source.is_none() {
            (self.adding, self.says) = (true, None);
        }
    }

    /// Whether its folder is being made a project: Return waits for it.
    pub fn adding(&self) -> bool {
        self.adding
    }

    /// Return was pressed while its folder is being made a project: it
    /// starts once it is.
    pub fn wait_for_folder(&mut self) {
        self.waiting = true;
    }

    /// Whether Return waited for the folder, which is known now: once.
    pub fn take_waiting(&mut self) -> bool {
        std::mem::take(&mut self.waiting) && self.source.is_some()
    }

    /// Its folder was just made a project: until the list has its row, a
    /// start in its folder could not be a tab of that row, and Return
    /// waits.
    pub fn just_added(&mut self) {
        self.added = self.source.is_some();
    }
    pub fn unlisted(&mut self, bar: &Bar) -> bool {
        if self.source.as_ref().is_some_and(|source| bar.projects.workspaces.iter().any(|ws| ws.id == source.id)) {
            self.added = false;
        }
        self.added
    }

    /// Return waited for the list to have the project just made, and it
    /// has it now: once.
    pub fn take_listed(&mut self, bar: &Bar) -> bool {
        self.waiting && self.source.is_some() && !self.unlisted(bar) && self.take_waiting()
    }

    pub fn select_all(&mut self) {
        match (&mut self.branches, &mut self.command) {
            (Some(list), _) => list.text.select_all(),
            (None, Some(editor)) if self.focus == Part::Edit => editor.select_all(),
            (None, _) => self.composer.editor.select_all(),
        }
    }

    /// Why a chip says what it says, at a pixel.
    pub fn tip(&self, x: f64, y: f64, bar: &Bar, room: Room) -> Option<String> {
        if self.branches.is_some() {
            return None;
        }
        let form = self.form(bar, room);
        match self.at(&form, x, y) {
            // The whole command, where the line says it short.
            Some(Part::Setup) => return self.setup.as_ref().map(|setup| setup.command.clone()),
            Some(Part::Edit) => return Some("Change the command it runs".into()),
            _ => {}
        }
        let (part, _) = form.chips.iter().find(|(_, rect)| rect.contains(x, y))?;
        Some(match part {
            Part::Project => self.source.as_ref().map_or_else(|| "The folder of the project to start in".into(), |source| source.folder.clone()),
            Part::Agent => {
                let model = self.model_says()?;
                let form = if self.order().chat { " as a chat" } else if self.can_chat() { " in a Terminal" } else { "" };
                format!("{}{form}, with {model}", title(&self.agent))
            }
            _ if !self.source.as_ref().is_some_and(|source| source.git) => "Without Git there are no branches: it works in the project folder".into(),
            _ if !self.branching() => "Make the first commit to start branches".into(),
            _ if self.place == Place::Folder => "In the project folder: it works on the same files as the project".into(),
            _ => "A folder and a branch of its own. What is not committed stays where it is".into(),
        })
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
            source: Some(Source { id: "7f".into(), root: folder.clone(), project: "orbit".into(), folder, branch: String::new(), git, started: None, in_folder: None, always_in_folder: None, carries: false }),
            adding: false,
            waiting: false,
            listed: false,
            added: false,
            signing: false,
            composer: Composer::new(None),
            agent: String::new(),
            place: Place::Fresh,
            agents: vec![],
            profiles: None,
            profile: String::new(),
            notes_starts: false,
            by_hand: false,
            choice: Choice::default(),
            tasks: names,
            chat_agents: vec![],
            chat: false,
            names,
            known: Known::Nothing,
            lost: false,
            branches: None,
            says: None,
            kept_note: None,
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
            pictures: RefCell::default(),
            named: None,
            naming: None,
            recent: Conversations::default(),
            scrolled: 0.,
            place_menu: None,
            always_asked: None,
        }
    }

    /// A window of 1360 by 850 points on a screen of twice as many pixels,
    /// its main area beside the Sidebar.
    fn room() -> Room {
        Room { size: (2720, 1700), area: Rect { x: 600, y: 100, width: 1500, height: 1500 }, scale: 2., keys: true }
    }

    #[test]
    fn the_composer_stands_where_it_stands_whatever_is_written_and_the_conversations_give_way_before_the_headline() {
        let bar = Bar::new(super::super::sidebar::Shared::default());
        let mut card = card(true, true);
        let form = card.form(&bar, room());
        // The middle of the empty composer at so much of the main area.
        let middle = f64::from(form.dock.card.y + form.dock.card.height / 2 - room().area.y);
        assert!((middle - f64::from(room().area.height) * page::MIDDLE).abs() <= 1., "{middle}");
        let lead = form.lead;
        // Three conversations under it do not move it, nor does what is
        // written.
        let talk = |n: u64| Conversation { agent: "claude".into(), id: n.to_string(), title: format!("Task {n}"), folder: "/work/orbit".into(), used: n, chat: false, running: false, terminal: None, profile: String::new() };
        card.recent.rows = (1..=3).map(talk).collect();
        let form = card.form(&bar, room());
        assert_eq!((form.lead, form.recent.as_ref().map(|r| r.rows.len())), (lead, Some(3)));
        let empty = form.dock.card.height;
        card.composer.set("One\ntwo\nthree\nfour\nfive");
        let form = card.form(&bar, room());
        assert!(form.dock.card.height > empty && form.lead == lead, "{} {:?}", form.dock.card.height, form.lead);
        card.composer.set("");
        // Lower, the conversations give way, the last of them first, and
        // the headline stands where it stands with none.
        let low = |height: i32| Room { area: Rect { height, ..room().area }, ..room() };
        let mut fewer = false;
        for height in (500..=1500).rev().step_by(10) {
            card.recent.rows.clear();
            let alone = card.form(&bar, low(height));
            card.recent.rows = (1..=3).map(talk).collect();
            let form = card.form(&bar, low(height));
            let rows = form.recent.as_ref().map_or(0, |r| r.rows.len());
            assert_eq!(form.lead, alone.lead, "{height}");
            fewer |= (1..3).contains(&rows);
        }
        assert!(fewer);
        // Lower still, the headline rises toward the margin; written to
        // the most, the composer pushes it up before anything under the
        // composer leaves the page.
        assert!(card.form(&bar, low(500)).lead.y < lead.y);
        card.composer.set(&["A line"; 12].join("\n"));
        for height in (720..=1500).rev().step_by(10) {
            let form = card.form(&bar, low(height));
            let bottom = low(height).area.y + low(height).area.height;
            assert!(form.most == 0 && form.note.y + form.note.height <= bottom, "{height}: {:?} {}", form.note, form.most);
        }
    }

    #[test]
    fn the_empty_field_says_that_at_names_a_file_where_there_are_files_to_name() {
        let mut card = card(true, true);
        card.agent = "claude".into();
        assert_eq!(card.hint(), "Describe a task for Claude Code. @ names a file");
        // A computer of before 0.19 names no files.
        card.uploads = false;
        assert_eq!(card.hint(), "Describe a task for Claude Code");
        card.uploads = true;
        card.source = None;
        assert_eq!(card.hint(), "Describe a task for Claude Code");
        card.agent = String::new();
        assert_eq!(card.hint(), "Name the workspace");
    }

    #[test]
    fn it_goes_on_from_the_branch_its_computer_told_not_from_what_the_list_still_says() {
        let mut card = card(true, true);
        (card.source.as_mut().unwrap().branch, card.place) = ("fix/scroll".into(), Place::Here);
        assert_eq!(card.where_to(), "New branch from fix/scroll");
        let base = |name: &str, detail: &str, key: u8| Base { key: [key; 32], name: name.into(), detail: detail.into(), short: "1f13b37c0".into() };
        let told = |bases| Known::Read(Project { name: "orbit".into(), destination: String::new(), checkouts: vec![], bases, agents: vec![] });
        let offered = |card: &NewWorkspace| card.menu(Part::Place, &Bar::new(Default::default())).into_iter().filter_map(|line| if let Line::Choice(says, ..) = line { Some(says) } else { None }).collect::<Vec<_>>();
        // Back on main since the list last heard.
        card.known = told(vec![base("main", "Current branch", 1), base("fix/scroll", "Local branch", 2)]);
        assert_eq!((card.where_to().as_str(), card.base().unwrap().key), ("New branch from main", [1; 32]));
        assert_eq!(offered(&card), ["New branch from main", "Another branch…", "orbit's own folder"]);
        // On no branch, the commit is said.
        card.known = told(vec![base("HEAD", "Current branch", 3), base("origin/main", DEFAULT, 1)]);
        assert_eq!(card.where_to(), "New branch from 1f13b37c0");
        assert_eq!(offered(&card), ["New branch from main", "New branch from 1f13b37c0", "orbit's own folder"]);
        // Nothing committed yet: no branch can start.
        card.known = told(vec![]);
        assert_eq!(card.where_to(), "In the project folder");
    }

    #[test]
    fn each_place_says_what_will_happen_before_it_is_chosen() {
        let base = |name: &str, detail: &str, key: u8| Base { key: [key; 32], name: name.into(), detail: detail.into(), short: "1f13b37c0".into() };
        let told = |bases| Known::Read(Project { name: "orbit".into(), destination: String::new(), checkouts: vec![], bases, agents: vec![] });
        let said = |card: &NewWorkspace| card.places().into_iter().map(|way| way.map(|way| (way.word, way.title, way.line, way.holds))).collect::<Vec<_>>();
        let mut card = card(true, true);
        card.known = told(vec![base("main", "Current branch", 1), base("fix/scroll", "Local branch", 2)]);
        let apart = "orbit's own folder stays as it is.";
        assert_eq!(
            said(&card),
            [
                Some(("fresh", "New branch from main".into(), format!("A folder of its own for this work. {apart}"), true)),
                Some(("branches", "Another branch…".into(), "A new branch from a branch other than main, in a folder of its own.".into(), false)),
                None,
                Some(("folder", "orbit's own folder".into(), "No new branch. The work happens in /work/orbit, on main.".into(), false)),
            ]
        );
        // Gone on from another branch, that one is offered too.
        card.place = Place::From("fix/scroll".into(), "Local branch".into());
        assert!(said(&card).contains(&Some(("from", "New branch from fix/scroll".into(), format!("A folder of its own, from fix/scroll. {apart}"), true))), "{:?}", said(&card));
        // A folder without Git has its own folder alone, and says why.
        let plain = super::tests::card(true, false);
        assert_eq!(said(&plain), [Some(("folder", "orbit's own folder".into(), "Not a Git repository: the work happens in the folder itself, /work/orbit.".into(), true))]);
        assert!(plain.opens(Part::Place) && plain.places()[0].as_ref().unwrap().change.is_none());
        // Open, under its chip: each title with its line under it, the rule
        // between, inside the column; the choice that holds lit.
        let mut card = card;
        card.place = Place::Fresh;
        card.open_places();
        assert_eq!(card.place_menu, Some(0));
        let room = Room { size: (1280, 800), area: Rect { x: 300, y: 50, width: 900, height: 740 }, scale: 1., keys: true };
        let form = card.form(&Bar::new(Default::default()), room);
        let laid = card.place_laid(&form, room).unwrap();
        let chip = form.chips.iter().find(|(part, _)| *part == Part::Place).unwrap().1;
        assert!(laid.card.y >= chip.y + chip.height && laid.card.x >= form.column.x && laid.card.x + laid.card.width <= form.column.x + form.column.width, "{:?} {chip:?}", laid.card);
        assert_eq!(laid.rows.iter().map(|(n, ..)| *n).collect::<Vec<_>>(), [0, 1, 3]);
        for (_, row, title, lines) in &laid.rows {
            assert!(!lines.is_empty() && lines.iter().all(|(_, r)| r.y >= title.y + title.height && r.y + r.height <= row.y + row.height));
        }
        assert!(laid.rules.len() == 1 && laid.rules[0].y > laid.rows[1].1.y + laid.rows[1].1.height - 1 && laid.rules[0].y < laid.rows[2].1.y);
        let mut out = String::new();
        card.describe_places(&mut out, &laid);
        assert!(out.contains(" holds lit New branch from main | A folder of its own for this work. orbit's own folder stays as it is.\n"), "{out}");
    }

    #[test]
    fn files_wait_for_an_agent_to_go_to_and_count_in_the_first_message() {
        let mut card = card(true, true);
        card.agents = vec!["claude".into()];
        let file = |name: &str, path: &str| File { name: name.into(), kind: "text/plain".into(), bytes: 3, path: path.into(), id: None, sent: 0, failed: None, asking: None, there: false, pasted: None };
        card.composer.files = vec![file("notes.txt", "/tmp/a b/notes.txt")];
        // The shell takes no first message: the files would go nowhere.
        assert!(!card.ready());
        assert_eq!(card.note(), Some(("Choose an agent for the files to go to.".into(), true)));
        card.agent = "claude".into();
        assert!(card.ready() && card.note().is_none());
        let order = card.order();
        assert!(order.task && order.words.is_empty() && order.files == ["/tmp/a b/notes.txt"]);
        assert_eq!(crate::app::starts::behind("Fix it\n", &order.files), "Fix it /tmp/a\\ b/notes.txt");
        // In a Terminal the paths count in the first message's length.
        card.composer.editor.field.value = "x".repeat(crate::projects::TASK_LIMIT - 5);
        assert!(!card.ready());
        card.composer.files.clear();
        assert!(card.ready());
    }

    // The agent chip had a menu of its own, the agents, the form, models
    // and efforts; the agent picker offers them now, and Chat or Terminal
    // is above the page. What the page shows and starts is the same.
    #[test]
    fn an_agent_that_can_be_a_chat_says_its_form_in_its_chip_and_what_the_picker_is_told() {
        let mut card = card(true, true);
        card.agents = vec!["claude".into(), "codex".into()];
        card.chat_agents = vec!["claude".into()];
        card.agent = "codex".into();
        assert_eq!((card.label(Part::Agent), card.form_shown(), card.chosen().profile.as_deref()), ("Codex".to_owned(), None, Some("codex")));
        card.agent = "claude".into();
        assert_eq!((card.label(Part::Agent), card.order().chat, card.form_shown()), ("Claude Code".to_owned(), false, Some(false)));
        card.chat = true;
        assert_eq!((card.label(Part::Agent), card.order().chat, card.form_shown()), ("Claude Code as a Chat".to_owned(), true, Some(true)));
        // A shell is no chat, whatever was chosen for agents.
        card.agent = String::new();
        assert!(!card.order().chat);
        assert_eq!((card.label(Part::Agent), card.chosen().profile), ("Terminal only".to_owned(), None));
    }

    #[test]
    fn a_profile_its_computer_read_as_signed_out_says_so_and_return_is_to_sign_it_in() {
        let mut card = card(true, true);
        let profile = Profile {
            id: "claude".into(),
            agent: Agent::Claude,
            title: "Claude Code".into(),
            name: String::new(),
            arguments: String::new(),
            home: String::new(),
            model: String::new(),
            effort: String::new(),
            environment: vec![],
            program: String::new(),
            sign_in: String::new(),
            usage_of: String::new(),
            ..Profile::default()
        };
        (card.agents, card.agent, card.profile, card.profiles) = (vec!["claude".into()], "claude".into(), "claude".into(), Some(vec![profile]));
        // A computer that told nothing of it: it starts as ever.
        assert!(card.signed_out().is_none() && card.note().is_none_or(|(says, _)| !says.contains("sign")));
        assert_eq!(card.label(Part::Agent), "Claude Code");
        card.connection.keep("claude", Some(Told::Problem(Problem::SignedOut)), None);
        assert_eq!(card.signed_out().map(|profile| profile.id.as_str()), Some("claude"));
        assert_eq!(card.label(Part::Agent), "Claude Code · Sign in");
        assert_eq!(card.note(), Some(("Not signed in: Return opens its sign-in".into(), false)));
        // Once a Return opened its sign-in, the page says that it did; of
        // another profile it says nothing of the kind.
        let card = card.signing_in(Some("claude"));
        assert_eq!(card.note(), Some(("Finish the sign-in in its Terminal, then press Return".into(), false)));
        let card = card.signing_in(Some("claude@work"));
        assert_eq!(card.note().map(|(says, _)| says).as_deref(), Some("Not signed in: Return opens its sign-in"));
        // Signed in, it is the profile as ever.
        card.connection.keep("claude", Some(Told::Left(crate::usage::Usage { plan: "Max".into(), windows: vec![] }, None)), None);
        assert!(card.signed_out().is_none());
        assert_eq!(card.label(Part::Agent), "Claude Code");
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
        let sent = |card: &NewWorkspace| (card.order().choice.model, card.order().choice.effort, card.order().default);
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
    fn the_chip_says_the_model_chosen_once_known_as_the_picker_chose_it() {
        use crate::models::{Choice, Model};
        let mut card = card(true, true);
        card.agents = vec!["claude".into(), "codex".into(), "agy".into()];
        card.chat_agents = vec!["claude".into()];
        card.agent = "claude".into();
        card.models = true;
        let bar = Bar::new(super::super::sidebar::Shared::default());
        let model = |id: &str, label: &str, efforts: &[&str]| Model { id: id.into(), label: label.into(), efforts: efforts.iter().map(|e| (*e).to_owned()).collect(), default: String::new() };
        let haiku = model("claude-haiku-5-5", "Haiku 5.5", &["low", "high"]);
        let opus = model("claude-opus-5-5", "Opus 5.5", &["low", "medium", "high", "xhigh", "max"]);
        card.connection.listed("claude", vec![haiku.clone(), opus.clone()]);
        card.connection.listed("codex", vec![]);
        assert_eq!(card.label(Part::Agent), "Claude Code");
        card.connection.choose("claude", Choice { model: "claude-haiku-5-5".into(), effort: String::new(), ..Default::default() });
        assert_eq!(card.label(Part::Agent), "Haiku 5.5");
        card.connection.choose("claude", Choice { model: "claude-haiku-5-5".into(), effort: "high".into(), ..Default::default() });
        assert_eq!(card.label(Part::Agent), "Haiku 5.5 · High");
        assert_eq!((card.chosen().model, card.chosen().effort), ("claude-haiku-5-5".to_owned(), "high".to_owned()));
        // As a chat it says no more; the tip tells the form.
        card.chat = true;
        assert_eq!(card.label(Part::Agent), "Haiku 5.5 · High");
        let form = card.form(&bar, room());
        let chip = form.chips.iter().find(|(part, _)| *part == Part::Agent).unwrap().1;
        let at = (f64::from(chip.x + chip.width / 2), f64::from(chip.y + chip.height / 2));
        assert_eq!(card.tip(at.0, at.1, &bar, room()).as_deref(), Some("Claude Code as a chat, with Haiku 5.5 · High"));
        assert_eq!((card.order().choice.model, card.order().choice.effort), ("claude-haiku-5-5".to_owned(), "high".to_owned()));
        // Each agent has its own.
        card.agent = "codex".into();
        assert_eq!((card.label(Part::Agent), card.order().choice.model), ("Codex".to_owned(), String::new()));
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
        let bar = Bar::new(super::super::sidebar::Shared::default());
        let has = |card: &NewWorkspace| card.describe(&bar, room()).lines().find(|line| line.starts_with("setup-line page ")).map(str::to_owned);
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
        let line = card.form(&bar, room()).setup.unwrap();
        let (x, y) = (f64::from(line.x + line.width / 2), f64::from(line.y + line.height / 2));
        assert_eq!(card.tip(x, y, &bar, room()).as_deref(), Some("pnpm install --frozen-lockfile"));
        card.edit_setup();
        assert_eq!(card.focus, Part::Edit);
        assert_eq!(has(&card), None);
        let field = card.describe(&bar, room()).lines().find(|line| line.starts_with("setup-field page ")).map(str::to_owned);
        assert!(field.is_some_and(|line| line.ends_with(" text pnpm install --frozen-lockfile")));
        card.leave_setup();
        assert_eq!((card.focus, card.command.is_none()), (Part::Words, true));
    }

    #[test]
    fn without_a_project_return_asks_for_its_folder_and_waits_while_it_is_read() {
        let mut card = card(true, true);
        card.source = None;
        card.composer.set("Fix the login");
        assert_eq!((card.label(Part::Project), card.label(Part::Agent)), ("Choose a folder…".to_owned(), "Terminal only".to_owned()));
        assert!(!card.branching() && card.naming_key().is_none() && card.ready());
        assert_eq!(card.opens_says().as_deref(), Some("Return asks for the folder to start in"));
        // Chosen, the folder is read: the place's room says so, and a
        // Return meanwhile waits for it.
        card.adding_folder();
        assert_eq!((card.place_says().as_str(), card.opens_says()), ("Reading the folder…", None));
        card.wait_for_folder();
        assert_eq!(card.opens_says().as_deref(), Some("It starts once the folder is read"));
        assert!(!card.take_waiting(), "never before the folder is known");
        card.wait_for_folder();
        card.source = Some(Source { id: "8a".into(), root: "/work/atlas".into(), project: "atlas".into(), folder: "/work/atlas".into(), branch: "main".into(), git: true, started: None, in_folder: None, always_in_folder: None, carries: false });
        card.adding = false;
        assert!(card.take_waiting() && !card.take_waiting(), "once");
        assert_eq!(card.order().source.project, "atlas");
        // Made a project a moment ago, it waits again until the list has
        // its row, which a start in its folder is a tab of.
        card.just_added();
        card.wait_for_folder();
        assert!(card.added && card.waiting);
        // Refused, it waits no longer.
        card.source = None;
        card.adding_folder();
        card.wait_for_folder();
        card.failed("The folder could not be added. Try again.".into());
        assert!(!card.adding() && !card.waiting);
    }

    #[test]
    fn one_that_is_too_old_for_branches_is_called_by_its_name() {
        let mut card = card(false, true);
        card.known = Known::Failed(Issue::Old);
        assert_eq!(card.note(), Some(("Update Moonship on this computer to start a branch there.".into(), true)));
    }
}

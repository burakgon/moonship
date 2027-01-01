//! The Agents page: the accounts of each computer that is connected, what
//! each plan has left, how each starts, which version of its agent each
//! runs, and a usage popover from the bar at the window's bottom. Every
//! change goes to the account's own computer as `Request::Profiles`, this
//! one's too, and the page draws from its answer; an update is its
//! computer's own, told with its list and followed on the page.
use super::{
    agent_picker,
    connection::Connection,
    mcp_page::Given,
    new_tab::{self, Profile},
    projects::{array, number, text},
    text_field::TextField,
};
use crate::agents::Agent;
use crate::updates;
use crate::versions::Told as Version;
use desktop::window::Waker;
use std::collections::VecDeque;
use std::sync::mpsc;
use std::time::{Duration, Instant};

mod environment;
pub mod limits;
mod page;
pub mod usage;

pub use page::{LeftOut, Outcome, Set, Spot, Why, goes, is_the_makers, offered, page_on};
/// How an update is marked, and what Update Now does, for the page Updates.
pub(super) use page::{Marked, now_words};
/// How a paste of `NAME=value` lines is read, for a project's variables too.
pub(super) use environment::{Copied, pasted as pasted_variables};

/// A computer's part of the page: its tab.
pub struct Section {
    /// Its name in the list, `local` for this one, and as a person calls it.
    pub computer: String,
    pub title: String,
    pub connection: Connection,
    /// None for a computer of before profiles.
    pub profiles: Option<Vec<Profile>>,
    /// What is wrong in its file, a sentence each.
    pub problems: Vec<String>,
    /// This computer's file of profiles, as its Core named it.
    pub file: String,
    /// Its home, as it tells it: empty where it does not (before 0.27).
    pub home: String,
    /// It tells the versions of its agents: none before 0.26 does, and
    /// none is asked.
    pub versions: bool,
    /// It keeps the updates of its agents itself and tells how each stands
    /// (`crate::updates`): since 0.42.2. An earlier one is given a Terminal
    /// for them.
    pub keeps: bool,
    /// Those it keeps, and its words for them; that nothing is heard of it
    /// now, so that they are as it told them last; and whether Moonship then
    /// tries to reach it again by itself.
    updates: Vec<updates::Entry>,
    /// Those that go on by themselves and need nobody (ADR 0078): only the
    /// row of their agent tells of them.
    quietly: Vec<updates::Entry>,
    /// What the computer does of itself about newer versions.
    pub itself: Option<updates::itself::Itself>,
    heard: String,
    pub lost: bool,
    pub wanted: bool,
    /// The most agents that were behind there since the page opened.
    counted: std::cell::Cell<usize>,
    /// What the Terminals named for an update that run there are called
    /// after "Update ": "Codex and Pi". Of an earlier one.
    pub updating: Vec<String>,
    /// It makes a profile whole in one request, like another, and changes
    /// its program and one variable alone: none before 0.27 does.
    pub setup: bool,
    /// It keeps what carries a profile on: since 0.29.
    pub carries: bool,
    /// Whether an agent can sign in there in a Terminal this window shows
    /// on a card (ADR 0070): none before it told of it does. None until it
    /// told its profiles.
    pub signs: Option<bool>,
    /// How Moonship is set up in its agents: none from one that does not
    /// tell.
    pub set_up: Option<super::setting_up::Told>,
    /// Its Moonship was older than this one when it was last looked at.
    pub older: bool,
    /// What each of its agents is given of its list of MCP servers, by the
    /// agent: nothing before it told that, or where it keeps none.
    pub servers: Vec<(String, Given)>,
    /// It told its profiles, and that it keeps such a list: that is read
    /// next. One that says nothing of it is not asked.
    pub servers_due: bool,
    /// The window had not read the computer's list when the page opened:
    /// the page takes its profiles from it once it has, and asks then. One
    /// read without them is of before 0.25, and is asked nothing.
    pub unread: bool,
    asking: Option<mpsc::Receiver<Answer>>,
}

/// Whether a word of an answer is `true`.
fn flag(body: &str, root: &crate::json::Value, word: &str) -> bool {
    root.get(word).is_some_and(|flag| matches!(flag.kind, crate::json::Kind::Bool) && &body[flag.start..flag.end] == "true")
}

/// This computer, as a sentence names it.
pub fn this_place() -> &'static str {
    if cfg!(target_os = "macos") { "this Mac" } else { "this computer" }
}

impl Section {
    pub fn new(computer: String, title: String, connection: Connection, profiles: Option<Vec<Profile>>) -> Self {
        Section { computer, title, connection, profiles, problems: vec![], file: String::new(), home: String::new(), versions: false, keeps: false, updates: vec![], quietly: vec![], itself: None, heard: String::new(), lost: false, wanted: false, counted: std::cell::Cell::new(0), updating: vec![], setup: false, carries: false, signs: None, set_up: None, older: false, servers: vec![], servers_due: false, unread: false, asking: None }
    }

    /// Whether a profile is made there in one request, and the folder of a
    /// sign-in of its own is chosen there: one that is not on the disk
    /// already. A computer that has not told of its profiles yet is taken for
    /// one that does it: one of before 0.27 changes nothing then, and says
    /// so.
    fn makes_whole(&self) -> bool {
        self.setup || self.signs.is_none()
    }

    /// Takes what the computer told of its profiles.
    fn told(&mut self, body: &str) -> Option<String> {
        let root = crate::json::parse(body)?;
        self.profiles = Some(new_tab::profiles(&root)?);
        self.versions = flag(body, &root, crate::profiles::VERSIONS);
        self.keeps = flag(body, &root, updates::FLAG);
        self.setup = flag(body, &root, crate::profiles::SETUP);
        self.carries = flag(body, &root, crate::profiles::CARRY);
        self.signs = Some(flag(body, &root, crate::profiles::SIGN_IN));
        self.servers_due = !self.connection.remote() || flag(body, &root, crate::mcp_list::asked::HERE);
        self.problems = problems(body, &root);
        if !self.connection.remote() {
            self.file = text(&root, "file").unwrap_or_default();
        }
        self.home = text(&root, "home").unwrap_or_default();
        text(&root, "added")
    }

    /// The updates its computer keeps, as it told them last.
    pub fn going(&self) -> &[updates::Entry] {
        &self.updates
    }

    /// Takes what its computer tells of them: those it told before.
    pub fn take_updates(&mut self, told: &str) -> Vec<updates::Entry> {
        self.heard = told.to_owned();
        let (quietly, told) = updates::of_agents(told).into_iter().partition(|entry| entry.by_itself && !entry.wants());
        let quietly = std::mem::replace(&mut self.quietly, quietly);
        std::mem::replace(&mut self.updates, told).into_iter().chain(quietly).collect()
    }

    /// Whether it brings new versions of its agents by itself.
    pub fn brings_itself(&self) -> bool {
        self.itself.is_some_and(|itself| itself.agents == super::updater::Mode::Download)
    }

    /// The agents installed there: those that have a profile of their own.
    fn installed(&self) -> Vec<Agent> {
        let mut agents: Vec<Agent> = Vec::new();
        for profile in self.profiles.iter().flatten() {
            if !agents.contains(&profile.agent) {
                agents.push(profile.agent);
            }
        }
        agents
    }

    /// The agents Moonship knows that are not installed there, in the order
    /// it offers them: none where it told nothing of its profiles.
    pub fn missing(&self) -> Vec<Agent> {
        if self.profiles.is_none() {
            return Vec::new();
        }
        let installed = self.installed();
        // Those that speak ACP alone are named only where they are installed.
        crate::agents::OFFERED.into_iter().filter(|agent| !installed.contains(agent) && !agent.extra()).collect()
    }

    /// `path` as the page writes it: from `~` where it lies under the home
    /// of its computer, as that one tells it; else as it is.
    pub fn shown(&self, path: &str) -> String {
        tilde(path, &self.home)
    }

    /// What its computer said, as the page shows it: each path under its
    /// home from `~`, and with a capital.
    pub fn said(&self, words: &str) -> String {
        let words = if self.home.len() > 1 { words.replace(&format!("{}/", self.home.trim_end_matches('/')), "~/") } else { words.to_owned() };
        let mut chars = words.chars();
        chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
    }

    /// Its computer, as a sentence names it: "this Mac", or its name.
    pub fn place(&self) -> String {
        if self.computer == "local" { this_place().to_owned() } else { self.computer.clone() }
    }

    /// What stands where its accounts would, where its computer told it
    /// has no agent: then there is nothing to add an account for.
    fn no_agent(&self) -> Option<String> {
        self.profiles.as_ref().filter(|profiles| profiles.is_empty()).map(|_| format!("No agent was found on {}.", self.place()))
    }

    /// The ids of its profiles.
    pub fn ids(&self) -> Vec<String> {
        self.profiles.iter().flatten().map(|profile| profile.id.clone()).collect()
    }

    pub fn profile(&self, id: &str) -> Option<&Profile> {
        self.profiles.as_ref()?.iter().find(|profile| profile.id == id)
    }

    /// Whether the agent of `profile` is being updated, or waits to be: its
    /// computer keeps an update of it, or, of before that, a Terminal named
    /// for the update of it or of a profile that runs the same program runs
    /// there.
    fn being_updated(&self, profile: &Profile) -> bool {
        if self.entry(&profile.id).is_some_and(|entry| !entry.state.over()) {
            return true;
        }
        if self.updating.is_empty() {
            return false;
        }
        let program = |id: &str| self.connection.version(id).map(|told| told.program).filter(|program| !program.is_empty());
        let mine = program(&profile.id);
        self.profiles.iter().flatten().filter(|other| self.updating.iter().any(|name| named_in(name, &other.title))).any(|other| other.id == profile.id || mine.is_some() && program(&other.id) == mine)
    }

    /// The profiles whose agents are being updated there.
    fn being_updated_ids(&self) -> Vec<String> {
        self.profiles.iter().flatten().filter(|profile| self.being_updated(profile)).map(|profile| profile.id.clone()).collect()
    }

    /// What its version shows of a profile.
    fn end(&self, profile: &Profile) -> End {
        if !self.versions {
            return End::Nothing;
        }
        let told = self.connection.version(&profile.id);
        // One that did not go through is behind as before.
        if let Some(entry) = self.entry(&profile.id).filter(|entry| !matches!(entry.state, updates::State::Failed(_) | updates::State::Cut(_))) {
            let installed = if entry.state == updates::State::Done && !entry.to.is_empty() { entry.to.clone() } else { told.map(|told| told.installed).filter(|installed| !installed.is_empty()).unwrap_or_else(|| entry.from.clone()) };
            return End::Goes { installed, entry: Box::new(entry.clone()) };
        }
        end_of(told.as_ref(), self.being_updated(profile))
    }

    /// The profiles whose agents "Update N Agents" brings up to date there:
    /// each program that Moonship can update and that is not being updated,
    /// once, by its first profile.
    fn updatable(&self) -> Vec<String> {
        if !self.versions {
            return Vec::new();
        }
        let mut programs: Vec<String> = Vec::new();
        let mut ids = Vec::new();
        for profile in self.profiles.iter().flatten() {
            let Some(told) = self.connection.version(&profile.id).filter(Version::updatable) else { continue };
            if self.being_updated(profile) || programs.contains(&told.program) {
                continue;
            }
            programs.push(told.program);
            ids.push(profile.id.clone());
        }
        ids
    }

    /// What an update of the agents of `ids` would bring, each by its
    /// profile's title and its versions as its row says them: `Codex 0.178.0
    /// → 0.179.0`.
    fn brings(&self, ids: &[String]) -> Vec<String> {
        ids.iter().filter_map(|id| Some(format!("{} {}", self.profile(id)?.title, end_of(self.connection.version(id).as_ref(), false).version()))).collect()
    }

    /// When the oldest of the readings its accounts show was made, as its
    /// computer told it: none where it told none.
    fn checked(&self) -> Option<u64> {
        self.profiles.iter().flatten().filter(|profile| self.connection.reading(&profile.id).is_some()).filter_map(|profile| self.connection.read_at(&profile.id)).min()
    }
}

/// What "Checked" says of a reading made at `read`, as the clock says `now`:
/// `Checked 4 min ago`.
pub fn checked_words(read: u64, now: u64) -> String {
    match now.saturating_sub(read) {
        ..60 => "Checked just now".to_owned(),
        seconds @ ..3600 => format!("Checked {} min ago", seconds / 60),
        seconds @ ..86_400 => format!("Checked {} h ago", seconds / 3600),
        seconds => format!("Checked {} d ago", seconds / 86_400),
    }
}

/// The models an account's select offers, by the picker's rules: Default,
/// then each its agent lists; one the account names that the list has not,
/// or while the list is not known, after Default as it is named. Each its
/// label, whether it holds, and its value.
pub fn model_offers(listed: Option<&[crate::models::Model]>, model: &str) -> Vec<(String, bool, String)> {
    let mut choices: Vec<(String, bool, String)> = agent_picker::model_choices(listed.unwrap_or_default(), model).into_iter().map(|choice| (choice.name, choice.holds, choice.value)).collect();
    if !model.is_empty() && !choices.iter().any(|(_, holds, _)| *holds) {
        choices.insert(1, (model.to_owned(), true, model.to_owned()));
    }
    choices
}

/// The efforts its select offers, by the picker's rules; of Default or a
/// model the list has not, Default and the one the account names, if any
/// (for Antigravity, which always says a level, that one alone).
pub fn effort_offers(agent: Agent, listed: Option<&[crate::models::Model]>, model: &str, effort: &str) -> Vec<(String, bool, String)> {
    let choices = agent_picker::effort_choices(listed.unwrap_or_default(), agent, model, effort);
    if choices.is_empty() {
        let named = (!effort.is_empty()).then(|| (crate::models::effort_label(effort), true, effort.to_owned()));
        let none = (agent != Agent::Antigravity || named.is_none()).then(|| ("Default".to_owned(), effort.is_empty(), String::new()));
        return none.into_iter().chain(named).collect();
    }
    choices.into_iter().map(|choice| (choice.name, choice.holds, choice.value)).collect()
}

/// What the select of what an account may do unasked offers (0.54): Default,
/// which leaves it to the agent, then each its program can be started with, and
/// what its `arguments` say where that is none of these. None for an agent
/// that is not told it. Each its label, whether it holds, and its value.
pub fn access_offers(agent: Agent, arguments: &str) -> Vec<(String, bool, String)> {
    use crate::profiles::access;
    let now = crate::settings::words(arguments).and_then(|words| access::said(agent, &words));
    // An agent that has no word for one asks by default.
    let offered = access::offered(agent);
    let other = now.filter(|now| !offered.is_empty() && !offered.contains(now));
    let row = |access: &str| (super::talk::access::called(access).to_owned(), now == Some(access), access.to_owned());
    let default = (!offered.is_empty()).then(|| ("Default".to_owned(), now.is_none(), String::new()));
    default.into_iter().chain(offered.iter().map(|access| row(access))).chain(other.map(row)).collect()
}

/// What a model's select says: the label of the one that holds.
pub fn model_label(listed: Option<&[crate::models::Model]>, model: &str) -> String {
    model_offers(listed, model).into_iter().find(|(_, holds, _)| *holds).map_or_else(|| "Default".to_owned(), |(label, ..)| label)
}

/// What `drawn` has of rings and tiles, each found as `marks::ring` and
/// `marks::tile`, the picker's, draw them at its place: the share of each
/// ring, and the agent of each tile. Panics at one drawn otherwise.
#[cfg(test)]
pub(crate) fn rings_and_tiles(drawn: &[super::renderer::Mark<'_>], theme: &super::theme::Theme, scale: f64) -> (Vec<u8>, Vec<Agent>) {
    use super::{card::Paint, icons::Icon, marks, renderer::Mark, sidebar::Rect};
    let said = |marks: &[Mark<'_>]| marks.iter().map(|mark| format!("{mark:?}")).collect::<Vec<_>>();
    // A tile's shape, its fill and its glyph, without their colours: that
    // of an agent not installed is drawn so and then halved.
    let shape = |mark: &Mark<'_>| match mark {
        Mark::Rect { x, y, width, height, radius, .. } => format!("rect {x} {y} {width} {height} {radius}"),
        Mark::Icon { icon, side, x, y, .. } => format!("icon {icon:?} {side} {x} {y}"),
        other => format!("{other:?}"),
    };
    let all = said(drawn);
    let (mut rings, mut tiles) = (Vec::new(), Vec::new());
    let mut at = 0;
    while at < drawn.len() {
        match &drawn[at] {
            Mark::Icon { icon: Icon::Share(100), side, x, y, .. } => {
                let place = Rect { x: *x, y: *y, width: i32::from(*side), height: i32::from(*side) };
                let share = match drawn.get(at + 1) {
                    Some(Mark::Icon { icon: Icon::Share(n), x: over, y: under, .. }) if (over, under) == (x, y) => *n,
                    _ => 0,
                };
                let as_drawn = [marks::Tone::Plain, marks::Tone::Warning, marks::Tone::Error].into_iter().find_map(|tone| {
                    let mut ring = Vec::new();
                    marks::ring(&mut Paint { marks: &mut ring, scale }, place, f32::from(share) / 100., tone, theme);
                    (all.get(at..at + ring.len()) == Some(&said(&ring)[..])).then_some(ring.len())
                });
                let Some(took) = as_drawn else { panic!("a ring not as marks::ring draws it, at {at}: {:?}", &all[at..(at + 2).min(all.len())]) };
                rings.push(share);
                at += took;
                continue;
            }
            Mark::Icon { icon, .. } if crate::agents::OFFERED.iter().any(|agent| Icon::agent(agent.name()) == *icon) => {
                let agent = crate::agents::OFFERED.into_iter().find(|agent| Icon::agent(agent.name()) == *icon).unwrap();
                let Some(Mark::Rect { x, y, width, height, .. }) = at.checked_sub(1).map(|before| &drawn[before]) else { panic!("a glyph with no tile, at {at}: {}", all[at]) };
                let mut tile = Vec::new();
                marks::tile(&mut Paint { marks: &mut tile, scale }, Rect { x: *x, y: *y, width: i32::from(*width), height: i32::from(*height) }, Some(agent), theme);
                assert_eq!(drawn[at - 1..=at].iter().map(shape).collect::<Vec<_>>(), tile.iter().map(shape).collect::<Vec<_>>(), "a tile not as marks::tile draws it");
                tiles.push(agent);
            }
            _ => {}
        }
        at += 1;
    }
    (rings, tiles)
}

/// What "Update N Agents" says.
pub fn update_all_words(n: usize) -> String {
    match n {
        1 => "Update 1 Agent".to_owned(),
        n => format!("Update {n} Agents"),
    }
}

/// Whether a Terminal called "Update " and `name` updates the profile
/// titled so: `name` is the titles it updates, as "A, B and C".
pub fn named_in(name: &str, title: &str) -> bool {
    name == title
        || name.starts_with(&format!("{title}, "))
        || name.starts_with(&format!("{title} and "))
        || name.contains(&format!(", {title}, "))
        || name.contains(&format!(", {title} and "))
        || name.ends_with(&format!(" and {title}"))
}

/// What a row shows at its end, of its agent's version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    /// Nothing was read, or nothing could be told.
    Nothing,
    /// The version installed, which is current, or which could not be
    /// compared, or is all that is read with checks off.
    Version(String),
    /// Behind the newest, and what can be done about it there.
    Behind { installed: String, newest: String, act: Option<Act> },
    /// Its update's Terminal runs: the version it had.
    Updating(String),
    /// Its computer keeps its update: the version there is, and how that
    /// stands.
    Goes { installed: String, entry: Box<updates::Entry> },
    Missing,
}

/// What a row that is behind offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Moonship runs the command, in a Terminal.
    Update,
    /// The command is the person's to run.
    Copy,
}

const UPDATE: &str = "Update";
const COPY: &str = "Copy Command";
const COPIED: &str = "Copied";
const UPDATING: &str = "Updating…";
const MISSING: &str = "not installed";
/// How long a button says what it copied.
const COPIED_FOR: Duration = Duration::from_millis(1600);
/// How long Update waits for the versions it asks anew as it is pressed,
/// before it goes on with those read last.
const PRESS_WAITS: Duration = Duration::from_secs(2);
/// How often the versions of agents being updated are asked again.
const LOOK_EVERY: Duration = Duration::from_secs(3);

/// What a reading shows at a row's end: only what is known, never a dash
/// or an error. An update runs until the reading is current: then the row
/// tells what it brought, though its Terminal is still open.
pub fn end_of(told: Option<&Version>, updating: bool) -> End {
    let Some(told) = told else { return End::Nothing };
    if updating && told.state != "current" {
        return End::Updating(told.installed.clone());
    }
    if told.state == "missing" {
        return End::Missing;
    }
    if told.state == "behind" && !told.installed.is_empty() && !told.newest.is_empty() {
        let act = match told.command.is_empty() {
            true => None,
            false if told.runs => Some(Act::Update),
            false => Some(Act::Copy),
        };
        return End::Behind { installed: told.installed.clone(), newest: told.newest.clone(), act };
    }
    match told.installed.is_empty() {
        true => End::Nothing,
        false => End::Version(told.installed.clone()),
    }
}

impl End {
    /// The version's words, as the row shows them.
    pub fn version(&self) -> String {
        match self {
            End::Nothing => String::new(),
            End::Version(installed) | End::Updating(installed) | End::Goes { installed, .. } => installed.clone(),
            End::Behind { installed, newest, .. } => format!("{installed} → {newest}"),
            End::Missing => MISSING.to_owned(),
        }
    }

    /// The same with what stands after it, for the card's seam.
    pub fn words(&self) -> String {
        match self {
            End::Updating(installed) if installed.is_empty() => UPDATING.to_owned(),
            End::Updating(installed) => format!("{installed} · {UPDATING}"),
            End::Goes { entry, .. } if entry.state != updates::State::Done => entry.short(),
            _ => self.version(),
        }
    }
}

/// What is wrong in a file of profiles, as sentences: `Line 4: …`.
pub fn problems(body: &str, root: &crate::json::Value) -> Vec<String> {
    let said = |v: &crate::json::Value| {
        let problem = text(v, "problem")?;
        Some(match v.get("line").and_then(|line| number(body, line)) {
            Some(line) => format!("Line {line}: {problem}"),
            None => problem,
        })
    };
    array(root, "profileProblems").map(|all| all.iter().filter_map(said).collect()).unwrap_or_default()
}

/// Whether an agent can have a login of its own: a home Moonship gives it.
pub fn has_login(agent: Agent) -> bool {
    matches!(agent, Agent::Claude | Agent::Codex)
}

/// The folder Moonship proposes for a profile's own login: by its agent
/// and name, never one for two agents.
pub fn home_for(id: &str) -> String {
    format!("~/.config/moonship/homes/{}", id.replace('@', "-"))
}

/// Whether two homes are the same folder, as a file of profiles says them.
fn same_folder(one: &str, other: &str) -> bool {
    let bare = |home: &str| home.trim().trim_end_matches('/').to_owned();
    !bare(one).is_empty() && bare(one) == bare(other)
}

/// The profile other than `id` whose home `home` is already.
fn home_of<'a>(profiles: &'a [Profile], home: &str, id: &str) -> Option<&'a Profile> {
    profiles.iter().find(|profile| profile.id != id && same_folder(&profile.home, home))
}

/// What is said of a folder that is another profile's home.
fn taken(home: &str, profile: &Profile) -> String {
    format!("{home} is the home of {} already: give it another folder.", profile.title)
}

/// What a form's computer answered: its list as told last, the id an add
/// was told, and what it refused.
#[derive(Default)]
struct Answer {
    body: Option<String>,
    added: Option<String>,
    refused: Option<String>,
}

/// What the page opens on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Show {
    /// An account of the computer in front, by its id.
    Account(String),
    /// The form that adds an account there: what "Add an account…" of the
    /// picker opens, for the agent of the account of that id where it is
    /// installed there.
    Add(Option<String>),
    /// The account of that id, the caret at the end of its Arguments
    /// field: what the picker's token of what it always starts with opens.
    Arguments(String),
    First,
}

/// A row of the list: an account, or an agent Moonship knows that is not
/// installed there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    Profile(String),
    Missing(Agent),
}

/// What a menu of the page chose: the model or the effort of an account,
/// or to open the file of profiles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Model(String),
    Effort(String),
    /// What it may do unasked, by its word; none for the agent's own way.
    Access(String),
    File,
    /// Since 0.29: the profile started in its place while its plan is used
    /// up, by id, none for none; whether pickers show it; its colour, none
    /// for no mark.
    Fallback(String),
    Shown(bool),
    Colour(String),
}

/// What a change on its way changes, or what was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Name,
    Arguments,
    Model,
    Effort,
    /// What it may do unasked, which stands in its arguments.
    Access,
    Home,
    Remove,
    Add,
    /// The program a profile runs, while it is changed.
    Program,
    /// The variables as a whole: one taken away, or what the form's
    /// computer refused of them.
    Variable,
    /// The name and the value of the row of a variable, by its place.
    EnvName(u16),
    EnvValue(u16),
    /// The form's program, arguments, model and effort: a profile being
    /// made.
    NewProgram,
    NewArguments,
    NewModel,
    NewEffort,
    NewAccess,
    /// The folder a profile being made signs in with, where it is one
    /// that is there already.
    NewHome,
    /// What carries a profile on: its fallback, whether pickers show it,
    /// and its colour.
    Fallback,
    Shown,
    Colour,
}

impl Control {
    /// As the seam says it.
    pub fn word(self) -> &'static str {
        match self {
            Control::Name => "name",
            Control::Arguments => "arguments",
            Control::Model => "model",
            Control::Effort => "effort",
            Control::Access => "access",
            Control::Home => "home",
            Control::Remove => "remove",
            Control::Add => "add",
            Control::Program => "program",
            Control::Variable => "variable",
            Control::EnvName(_) => "env-name",
            Control::EnvValue(_) => "env-value",
            Control::NewProgram => "new-program",
            Control::NewArguments => "new-arguments",
            Control::NewModel => "new-model",
            Control::NewEffort => "new-effort",
            Control::NewAccess => "new-access",
            Control::NewHome => "new-home",
            Control::Fallback => "fallback",
            Control::Shown => "pickers",
            Control::Colour => "colour",
        }
    }
}

/// A change to send a computer, in the words of `moonship profiles`; with
/// `home`, the account an add made is given its own sign-in after. `shown`
/// is what its control shows while it is on its way.
struct Job {
    section: usize,
    id: String,
    control: Control,
    words: Vec<Vec<String>>,
    home: bool,
    shown: String,
}

/// The form that adds an account, in the detail's place.
pub struct Adding {
    pub agent: Agent,
    pub name: TextField,
    /// A sign-in of its own.
    pub own: bool,
    /// The sign-in of a folder there already, which `home` names.
    pub folder: bool,
    pub home: TextField,
    /// Where it is not its own, whose: the first profile of that sign-in.
    pub sign_in: String,
    /// What it runs in place of the one installed, and starts with.
    pub program: TextField,
    pub model: String,
    pub effort: String,
    pub arguments: TextField,
    /// The profile it is made like: it has its variables, but those taken
    /// away here, and those given a value here have that one.
    pub like: Option<String>,
    pub copied: Vec<String>,
    pub added: Vec<(String, String)>,
    /// What it opened with, to tell whether anything was typed since; and
    /// whether Esc asked once.
    pub opened: String,
    pub asked: bool,
}

impl Adding {
    fn new(agent: Agent, own: bool) -> Adding {
        let mut adding = Adding {
            agent,
            name: TextField::default(),
            own,
            folder: false,
            home: TextField::default(),
            sign_in: String::new(),
            program: TextField::default(),
            model: String::new(),
            effort: String::new(),
            arguments: TextField::default(),
            like: None,
            copied: Vec::new(),
            added: Vec::new(),
            opened: String::new(),
            asked: false,
        };
        adding.opened = adding.said();
        adding
    }

    /// All the form says, to be compared.
    fn said(&self) -> String {
        let added: Vec<String> = self.added.iter().map(|(name, value)| format!("{name}={value}")).collect();
        let home = format!("folder {}", self.home.value);
        let sign_in = if self.folder {
            &home
        } else if self.own {
            "own"
        } else {
            &self.sign_in
        };
        [self.agent.name(), &self.name.value, sign_in, &self.program.value, &self.model, &self.effort, &self.arguments.value, &self.copied.join(" "), &added.join(" ")].join("\u{0}")
    }

    /// Whether anything was typed or chosen since it opened.
    pub fn typed(&self) -> bool {
        self.said() != self.opened
    }

    /// The names of the variables it will have, in order.
    pub fn variables(&self) -> Vec<String> {
        let mut names = self.copied.clone();
        for (name, _) in &self.added {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
        names
    }

    /// The request that makes it whole, in the words of `profiles add`:
    /// every key the form shows said, empty or not, so that what it is made
    /// like gives only the variables.
    pub fn words(&self, profiles: &[Profile]) -> Vec<String> {
        let mut words = vec!["add".to_owned(), self.agent.name().to_owned(), self.name.value.trim().to_owned()];
        let mut say = |key: &str, value: &str| words.extend([key.to_owned(), value.to_owned()]);
        if let Some(like) = &self.like {
            say("like", like);
        }
        // A folder there already is its home; else whose sign-in.
        match (has_login(self.agent), self.folder) {
            (true, true) => say("home", self.home.value.trim()),
            (true, false) => say("sign-in", if self.own { "own" } else { &self.sign_in }),
            (false, _) => {}
        }
        say("program", self.program.value.trim());
        say("model", &self.model);
        say("effort", &self.effort);
        say("arguments", self.arguments.value.trim());
        // Those it is like has and are taken away here.
        if let Some(like) = self.like.as_deref().and_then(|like| profiles.iter().find(|profile| profile.id == like)) {
            for name in like.environment.iter().filter(|name| !self.copied.contains(name)) {
                say("variable", name);
            }
        }
        for (name, value) in &self.added {
            say("variable", &format!("{name}={value}"));
        }
        words
    }
}

/// `path` from `~` where it lies under `home`.
fn tilde(path: &str, home: &str) -> String {
    let home = home.trim_end_matches('/');
    if home.is_empty() {
        return path.to_owned();
    }
    match path.strip_prefix(home) {
        Some("") => "~".to_owned(),
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => path.to_owned(),
    }
}

/// The sign-ins an agent has on a computer, each by its first profile and
/// named by it: "Personal's", or the agent's where it has no name.
pub fn sign_ins(profiles: &[Profile], agent: Agent) -> Vec<(String, String)> {
    let mut seen: Vec<(String, String)> = Vec::new();
    for profile in profiles.iter().filter(|profile| profile.agent == agent) {
        let first = if profile.sign_in.is_empty() { profile.id.clone() } else { profile.sign_in.clone() };
        if seen.iter().any(|(id, _)| *id == first) {
            continue;
        }
        let owner = profiles.iter().find(|known| known.id == first).unwrap_or(profile);
        let name = if owner.name.is_empty() { owner.agent.title() } else { owner.name.as_str() };
        seen.push((first, format!("{name}'s")));
    }
    seen
}

thread_local! {
    /// The forms of new profiles that were left with something in them, by
    /// their computers' names, the one left last at the end: New Profile…
    /// there brings that one back, also after the page closed. In no file:
    /// a variable of one can be a key.
    static UNMADE: std::cell::RefCell<Vec<(String, Adding)>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub struct Agents {
    /// Where Settings shows it, in its place for rows (0.30): no sheet,
    /// title or Esc of its own there.
    pub inside: Option<crate::app::settings_screen::Place>,
    /// Whether limits are said by what is used of them, not by what is
    /// left, as the settings have it; and why the settings could not be
    /// changed to it.
    pub used: bool,
    pub shows_refused: Option<String>,
    pub sections: Vec<Section>,
    /// The computer whose tab is chosen.
    pub tab: usize,
    /// The row chosen in its list.
    pub chosen: Option<Pick>,
    pub adding: Option<Adding>,
    /// The form that was left while it was on its way to its computer.
    sent_form: Option<(String, Adding)>,
    /// The page went, and stays only for what is on its way; and what was
    /// refused with nothing of it in sight, for the window to say.
    gone: bool,
    unsaid: Vec<String>,
    /// The account whose Remove is being asked.
    removing: Option<String>,
    /// The fields of the account chosen, as typed.
    name: TextField,
    arguments: TextField,
    /// The program of the chosen profile, while its row is a field.
    program: TextField,
    changing: bool,
    /// The variables of the chosen profile, or of the form, as rows; the
    /// values its computer told; the row whose × asks; and the eyes of the
    /// form pressed.
    env: Vec<environment::Row>,
    values: Option<environment::Values>,
    /// Keys typed into a field while a change of its profile was on its
    /// way: the field takes them once it is answered.
    typed: Option<page::Typed>,
    env_removing: Option<usize>,
    /// How many lines the last paste into a row left out.
    env_left_out: usize,
    pub(crate) env_paste: Option<Copied>,
    form_shown: Vec<String>,
    /// What was kept last, for Saved beside it, and when.
    saved: Option<(environment::Kept, Instant)>,
    /// The control that keys go to.
    focus: Option<Spot>,
    hover: Option<Spot>,
    /// How far the list and the detail are scrolled, in points.
    list_top: f64,
    detail_top: f64,
    /// What the detail keeps where it is as something above it grows.
    stands: Option<page::Stands>,
    /// The Copy Command pressed last, and when.
    copied: Option<(Spot, Instant)>,
    /// An Update or "Update N Agents" pressed, which waits for the versions
    /// of its profiles read anew: who is at work is told as it is now.
    pressing: Option<Pressing>,
    /// When the versions of the agents being updated are asked again next.
    look: Option<Instant>,
    /// The place over the list, of the updates each computer keeps (`page::going`):
    /// a quiet line for each computer left out of them; the step of what
    /// turns there; the button that was pressed and is not answered yet;
    /// words on their way to a computer; since when all went well; how far
    /// its rows are scrolled; and what one printed, shown in the list's
    /// place.
    pub left_out: Vec<page::LeftOut>,
    /// They are named, as all were just updated from here.
    names_left: bool,
    pub step: std::cell::Cell<u8>,
    starts: Option<(Spot, Instant)>,
    telling: Vec<(usize, mpsc::Receiver<Result<(), String>>)>,
    well: Option<Instant>,
    going_top: f64,
    /// The one among them that began to need the person: it stays in sight
    /// until they scroll.
    going_to: Option<(usize, u32)>,
    output: Option<Showing>,
    /// The card in the list's place that sets accounts up on another
    /// computer, while it shows.
    elsewhere: Option<page::Elsewhere>,
    /// Changes to send, in turn, and the one on its way.
    queue: VecDeque<Job>,
    sending: Option<(Job, mpsc::Receiver<Answer>)>,
    /// What a computer refused last: of which account and control, and why.
    refused: Option<(usize, String, Control, String)>,
    /// What was typed in the field that was refused, for when its account is
    /// chosen again: until then the field is another's.
    refused_words: String,
    /// An account just added with its own sign-in, which is signed in to
    /// finish.
    finishing: Option<String>,
    /// Whether the profile the form makes is signed in to once made; and
    /// the one made so, for the window to open its sign-in.
    signing_after: bool,
    signing: Option<(usize, String)>,
    /// The account of another computer that is signed in to once that has
    /// told whether its sign-in can be seen here: the computer and its id.
    pub sign_in_due: Option<(String, String)>,
    /// The system's panel was asked for the folder of the form's sign-in,
    /// or for the program of the form or of the chosen profile.
    pub asked_folder: bool,
    pub asked_program: bool,
}

/// What an update printed, as its computer has it: the tab and the number
/// it has there.
struct Showing {
    at: usize,
    id: u32,
    said: super::multiline::Editor,
    reading: Option<mpsc::Receiver<Result<String, String>>>,
    why: Option<String>,
}

/// An Update or "Update N Agents" that waits: its button, the section, the
/// profiles, and when it was pressed.
struct Pressing {
    spot: Spot,
    section: usize,
    ids: Vec<String>,
    at: Instant,
}

pub const EARLIER: &str = "An earlier Moonship: update it to set up agents there";
const NO_NAME: &str = "A profile needs a name, as Work.";
const NO_FOLDER: &str = "home: Give the folder it signs in with, as ~/.claude-work.";
/// The sign-in of a folder there already, as the form's control says it.
pub const FOLDER: &str = "folder";
const OPEN_QUOTE: &str = "A quote is left open.";

impl Agents {
    /// The page on what `show` says; the window asks its computers next.
    pub fn new(sections: Vec<Section>, show: Show) -> Self {
        let mut page = Agents {
            inside: None,
            used: false,
            shows_refused: None,
            sections,
            tab: 0,
            chosen: None,
            adding: None,
            sent_form: None,
            gone: false,
            unsaid: Vec::new(),
            removing: None,
            name: TextField::default(),
            arguments: TextField::default(),
            program: TextField::default(),
            changing: false,
            env: Vec::new(),
            values: None,
            typed: None,
            env_removing: None,
            env_left_out: 0,
            env_paste: None,
            form_shown: Vec::new(),
            saved: None,
            focus: None,
            hover: None,
            list_top: 0.,
            detail_top: 0.,
            stands: None,
            copied: None,
            pressing: None,
            look: None,
            left_out: Vec::new(),
            names_left: false,
            step: std::cell::Cell::new(0),
            starts: None,
            telling: Vec::new(),
            well: None,
            going_top: 0.,
            going_to: None,
            output: None,
            elsewhere: None,
            queue: VecDeque::new(),
            sending: None,
            refused: None,
            refused_words: String::new(),
            finishing: None,
            signing_after: false,
            signing: None,
            sign_in_due: None,
            asked_folder: false,
            asked_program: false,
        };
        page.show(show);
        page
    }

    /// Goes to what `show` says, on the computer in front.
    pub fn show(&mut self, show: Show) {
        self.leave_form();
        self.let_go();
        self.elsewhere = None;
        self.tab = 0;
        self.removing = None;
        match show {
            Show::Account(id) => match self.sections.iter().position(|section| section.profile(&id).is_some()) {
                Some(at) => {
                    self.tab = at;
                    self.choose(Pick::Profile(id));
                }
                None => self.choose_first(),
            },
            Show::Arguments(id) => match self.sections.iter().position(|section| section.profile(&id).is_some()) {
                Some(at) => {
                    self.tab = at;
                    self.choose(Pick::Profile(id));
                    if let Some(profile) = self.chosen_profile() {
                        self.arguments = TextField::new(profile.arguments.clone(), false);
                        self.focus = Some(page::Spot::Field(Control::Arguments));
                    }
                }
                None => self.choose_first(),
            },
            Show::Add(beside) => {
                self.choose_first();
                if self.begin_add() {
                    return;
                }
                let agent = beside.and_then(|id| self.section().and_then(|section| section.profile(&id)).map(|profile| profile.agent));
                if let Some(agent) = agent.filter(|agent| self.installed().contains(agent)) {
                    self.choose_agent(agent);
                }
            }
            Show::First => self.choose_first(),
        }
    }

    /// Asks each computer for its profiles as they are now, each plan what
    /// it has left, the models of its agents, and the version of each
    /// profile's agent where the computer can tell it: anew, with `fresh`,
    /// else as read lately. A computer of before profiles is asked nothing.
    pub fn ask(&mut self, waker: &Waker, fresh: bool) {
        for section in &mut self.sections {
            if section.profiles.is_none() {
                continue;
            }
            if section.asking.is_none() {
                section.asking = Some(send(section.connection.clone(), vec![vec![]], false, waker.clone()));
            }
            let ids = section.ids();
            section.connection.ask_usage(&ids, waker, fresh);
            if section.versions {
                section.connection.ask_versions(&ids, waker, fresh);
            }
            let agents: Vec<String> = section.installed().iter().map(|agent| agent.name().to_owned()).collect();
            section.connection.ask_models(&agents, waker);
        }
        self.want_values(waker);
    }

    /// What the window read of a computer's list since the page opened
    /// before it had: its profiles, none on a computer of before 0.25, and
    /// whether it tells versions. Asked then, as the page asks as it opens.
    pub fn read_late(&mut self, computer: &str, profiles: Option<Vec<Profile>>, versions: bool, waker: &Waker) {
        if self.fill_late(computer, profiles, versions) {
            self.ask(waker, false);
        }
    }

    /// The tab of `computer` given what its list told, where it waited for
    /// it: whether it did.
    fn fill_late(&mut self, computer: &str, profiles: Option<Vec<Profile>>, versions: bool) -> bool {
        let Some(at) = self.sections.iter().position(|section| section.unread && section.computer == computer) else { return false };
        let section = &mut self.sections[at];
        section.unread = false;
        section.profiles = profiles;
        section.versions = versions;
        self.keep_chosen();
        self.refill();
        true
    }

    /// What the page says of a tab that has no profiles: its computer is
    /// of before 0.25, or its list is not read yet.
    pub fn without_profiles(section: &Section) -> String {
        match section.unread {
            true => format!("Reading the agents of {}…", section.place()),
            false => EARLIER.to_owned(),
        }
    }

    /// Asks anew, as read lately, the versions on the computer of
    /// section `at`: an update ended there.
    pub fn ask_versions(&mut self, at: usize, waker: &Waker) {
        if let Some(section) = self.sections.get(at).filter(|section| section.versions) {
            section.connection.ask_versions(&section.ids(), waker, false);
        }
    }

    /// The Update or "Update N Agents" pressed, once the versions of its
    /// profiles were read anew, or after `PRESS_WAITS` with those read
    /// last: its section and profiles.
    pub fn pressed(&mut self) -> Option<(usize, Vec<String>)> {
        let pressing = self.pressing.as_ref()?;
        let connection = &self.sections.get(pressing.section)?.connection;
        let read = pressing.ids.iter().all(|id| connection.version_read_since(id, pressing.at));
        if !read && pressing.at.elapsed() < PRESS_WAITS {
            return None;
        }
        self.pressing.take().map(|pressing| (pressing.section, pressing.ids))
    }

    /// Who is at work is read anew first; pressed again meanwhile, it does
    /// nothing more.
    fn press_update(&mut self, spot: Spot, ids: Vec<String>, waker: &Waker) {
        if self.pressing.is_some() || ids.is_empty() {
            return;
        }
        let at = Instant::now();
        self.sections[self.tab].connection.ask_versions(&ids, waker, false);
        self.pressing = Some(Pressing { spot, section: self.tab, ids, at });
        waker.wake_after(PRESS_WAITS + Duration::from_millis(5));
    }

    /// While a Terminal updates agents on a section's computer, asks their
    /// versions again every `LOOK_EVERY`, as read lately: what the update
    /// brought is told once it stored it. Whether it asked.
    pub fn look(&mut self, waker: &Waker) -> bool {
        let updating: Vec<(usize, Vec<String>)> = self.sections.iter().enumerate().filter(|(_, section)| section.versions).map(|(at, section)| (at, section.being_updated_ids())).filter(|(_, ids)| !ids.is_empty()).collect();
        if updating.is_empty() {
            self.look = None;
            return false;
        }
        let now = Instant::now();
        if self.look.is_some_and(|due| now < due) {
            return false;
        }
        // The first time, the page was just asked.
        let due = self.look.is_some();
        if due {
            for (at, ids) in &updating {
                self.sections[*at].connection.ask_versions(ids, waker, false);
            }
        }
        self.look = Some(now + LOOK_EVERY);
        waker.wake_after(LOOK_EVERY + Duration::from_millis(5));
        due
    }

    /// The page goes, as Settings shows another section or closes: what is
    /// typed in a field is kept, as leaving it for another keeps it. The
    /// window keeps the page as long as something is `unanswered`.
    pub fn leave(&mut self, waker: &Waker) {
        (self.gone, self.refused) = (true, None);
        self.blur(waker);
        if let Some((section, id, _, why)) = self.refused.take() {
            self.unsaid.push(self.not_changed(section, &id, &why));
        }
        self.leave_form();
        // A sign-in under way ends with its card.
        self.elsewhere = None;
    }

    /// Whether a change is on its way, or waits to be sent.
    pub fn unanswered(&self) -> bool {
        self.sending.is_some() || !self.queue.is_empty()
    }

    /// What was refused with nothing of it in sight, once.
    pub fn unsaid(&mut self) -> Vec<String> {
        std::mem::take(&mut self.unsaid)
    }

    fn not_changed(&self, section: usize, id: &str, why: &str) -> String {
        let section = &self.sections[section];
        let whose = section.profile(id).map_or("The profile", |profile| profile.title.as_str());
        format!("{whose} was not changed. {}", section.said(why))
    }

    fn not_done(&self, job: &Job, added: bool, why: &str) -> String {
        if job.control != Control::Add {
            return self.not_changed(job.section, &job.id, why);
        }
        // The key its computer names first is the form's to show.
        let why = self.sections[job.section].said(why.split_once(": ").filter(|(key, _)| !key.contains(' ')).map_or(why, |(_, rest)| rest));
        if added { format!("{} was added, without a sign-in of its own. {why}", job.shown) } else { format!("{} was not added. {why}", job.shown) }
    }

    /// Takes what came; whether anything did.
    pub fn poll(&mut self, waker: &Waker) -> bool {
        let mut came = false;
        if self.copied.as_ref().is_some_and(|(_, at)| at.elapsed() >= COPIED_FOR) {
            self.copied = None;
            came = true;
        }
        if self.saved.as_ref().is_some_and(|(_, at)| at.elapsed() >= environment::SAVED_FOR) {
            self.saved = None;
            came = true;
        }
        came |= self.poll_values();
        came |= self.tend_going(waker);
        came |= self.tend_elsewhere(waker);
        for section in &mut self.sections {
            let Some(answer) = section.asking.as_ref().and_then(|rx| rx.try_recv().ok()) else { continue };
            section.asking = None;
            came = true;
            if let Some(body) = answer.body {
                section.told(&body);
                // What the plans of those it lists have left, where it was
                // not asked yet: the page opened before they were known.
                let unread: Vec<String> = section.ids().into_iter().filter(|id| section.connection.reading(id).is_none() && !section.connection.asking_usage(id)).collect();
                section.connection.ask_usage(&unread, waker, false);
                // Those it lists that were not asked yet, now that it said
                // whether it can tell.
                if section.versions {
                    let unread: Vec<String> = section.ids().into_iter().filter(|id| section.connection.version(id).is_none() && !section.connection.asking_version(id)).collect();
                    section.connection.ask_versions(&unread, waker, false);
                }
                let agents: Vec<String> = section.installed().iter().map(|agent| agent.name().to_owned()).collect();
                section.connection.ask_models(&agents, waker);
            }
        }
        if came {
            self.keep_chosen();
            self.refill();
        }
        if let Some((job, answer)) = self.sending.take() {
            match answer.try_recv() {
                Ok(answer) => {
                    self.answered(job, answer, waker);
                    came = true;
                }
                Err(mpsc::TryRecvError::Empty) => self.sending = Some((job, answer)),
                Err(mpsc::TryRecvError::Disconnected) => came = true,
            }
        }
        self.send_next(waker);
        self.want_values(waker);
        came
    }

    /// What a computer answered a change.
    fn answered(&mut self, job: Job, answer: Answer, waker: &Waker) {
        // A variable of the profile shown: its row says what came of it.
        // Not while the form is open: its rows are the form's then, not
        // those of the profile behind it.
        let shown_here = self.chosen_id() == Some(job.id.as_str()) && job.section == self.tab && self.adding.is_none();
        // The form it is of, where that was left meanwhile: the page stays
        // at what is in front of it now.
        let left = self.sent_form.take_if(|_| job.control == Control::Add);
        if let Some(why) = answer.refused.as_deref().filter(|_| self.gone || left.is_some()) {
            self.unsaid.push(self.not_done(&job, answer.added.is_some(), why));
        }
        let env = matches!(job.control, Control::EnvName(_) | Control::EnvValue(_) | Control::Variable) && shown_here && job.control != Control::Add;
        let section = &mut self.sections[job.section];
        if let Some(body) = &answer.body {
            section.told(body);
            let ids = section.ids();
            section.connection.ask_usage(&ids, waker, false);
            if section.versions {
                section.connection.ask_versions(&ids, waker, false);
            }
        }
        match (answer.refused, answer.added) {
            (None, added) => {
                if job.control == Control::Add
                    && let Some(added) = added
                {
                    if left.is_none() {
                        self.adding = None;
                        self.let_go();
                        self.form_shown.clear();
                        self.tab = job.section;
                        self.choose(Pick::Profile(added.clone()));
                        if job.home {
                            self.finishing = Some(added.clone());
                        }
                    }
                    if std::mem::take(&mut self.signing_after) {
                        self.signing = Some((job.section, added));
                    }
                }
                if job.control == Control::Remove {
                    self.removing = None;
                }
                // Its row again; the version at the head follows the
                // program, read anew.
                if job.control == Control::Program && self.chosen_id() == Some(job.id.as_str()) && job.section == self.tab {
                    self.changing = false;
                    let section = &self.sections[job.section];
                    if section.versions {
                        section.connection.ask_versions(std::slice::from_ref(&job.id), waker, true);
                    }
                }
                if matches!(job.control, Control::Name | Control::Arguments | Control::Program) && shown_here {
                    self.saved = Some((environment::Kept::Field(job.control), Instant::now()));
                    waker.wake_after(environment::SAVED_FOR + Duration::from_millis(5));
                }
                if env {
                    self.answered_env(job.control, &job.shown, &job.words, None, waker);
                }
            }
            // Added, but not given its own sign-in: chosen, with what was
            // refused under its sign-in.
            (Some(why), Some(added)) if job.control == Control::Add => {
                if left.is_none() {
                    self.adding = None;
                    self.tab = job.section;
                    self.choose(Pick::Profile(added.clone()));
                }
                self.refused = Some((job.section, added, Control::Home, why));
            }
            (Some(_), _) if left.is_some() => {
                self.signing_after = false;
                UNMADE.with_borrow_mut(|unmade| unmade.extend(left));
            }
            // What it refuses stands under its control, in its words; the
            // control shows what holds.
            (Some(why), _) if env => {
                self.answered_env(job.control, &job.shown, &job.words, Some(&why), waker);
            }
            (Some(why), _) => {
                if job.control == Control::Add {
                    self.signing_after = false;
                }
                // A variable's, of a profile no longer shown: its rows are
                // gone, so it stands with its variables when it is chosen
                // again, as that of a variable taken away.
                let control = match job.control {
                    Control::EnvName(_) | Control::EnvValue(_) => Control::Variable,
                    control => control,
                };
                self.refused = Some((job.section, job.id.clone(), control, why));
                self.refused_words.clone_from(&job.shown);
                // The form's field it is about takes the keys, or its
                // select.
                if job.control == Control::Add
                    && self.adding.is_some()
                    && let Some((control, _)) = self.form_refusal()
                {
                    self.focus = match control {
                        Control::NewModel | Control::NewEffort | Control::NewAccess => Some(Spot::Select(control)),
                        Control::Add | Control::NewProgram | Control::NewArguments | Control::NewHome => Some(Spot::Field(control)),
                        // Under the row of the variable it names.
                        Control::Variable => {
                            let why = self.form_refusal().map(|(_, why)| why).unwrap_or_default();
                            self.refused = None;
                            self.form_env_refusal(&why);
                            let at = self.env.iter().position(|row| row.refused.is_some()).unwrap_or_else(|| self.empty_row());
                            Some(Spot::Field(Control::EnvName(environment::field_at(at))))
                        }
                        _ => self.focus.take(),
                    };
                }
            }
        }
        self.keep_chosen();
        // What is typed for another account, or in the form, is not this
        // answer's to change.
        match shown_here {
            true => self.refill_all(),
            false => self.refill(),
        }
    }

    /// Sends the next change, once the one before was answered.
    fn send_next(&mut self, waker: &Waker) {
        if self.sending.is_some() {
            return;
        }
        let Some(job) = self.queue.pop_front() else { return };
        let connection = self.sections[job.section].connection.clone();
        let answer = send(connection, job.words.clone(), job.home, waker.clone());
        self.sending = Some((job, answer));
    }

    fn queue(&mut self, id: &str, control: Control, words: Vec<Vec<String>>, home: bool, shown: String, waker: &Waker) {
        if self.refused.as_ref().is_some_and(|(section, refused, ..)| *section == self.tab && refused == id) {
            self.refused = None;
        }
        self.queue.push_back(Job { section: self.tab, id: id.to_owned(), control, words, home, shown });
        self.send_next(waker);
    }

    /// Whether a change of the account `id` of the chosen computer is on
    /// its way, or waits to be sent.
    pub fn busy(&self, id: &str) -> bool {
        self.sending.iter().map(|(job, _)| job).chain(self.queue.iter()).any(|job| job.section == self.tab && job.id == id)
    }

    /// What a control of the chosen account shows while its change is on
    /// its way.
    pub fn on_its_way(&self, control: Control) -> Option<&str> {
        let id = self.chosen_id()?;
        self.sending.iter().map(|(job, _)| job).chain(self.queue.iter()).filter(|job| job.section == self.tab && job.id == id && job.control == control).last().map(|job| job.shown.as_str())
    }

    /// What was refused of a control of the chosen account.
    pub fn refusal(&self, control: Control) -> Option<&str> {
        let id = self.chosen_id()?;
        self.refused.as_ref().filter(|(section, refused, at, _)| *section == self.tab && refused == id && *at == control).map(|(.., why)| why.as_str())
    }

    pub fn section(&self) -> Option<&Section> {
        self.sections.get(self.tab)
    }

    /// The rows of the chosen computer's list: its accounts, then the
    /// agents not installed there.
    pub fn rows(&self) -> Vec<Pick> {
        let Some(section) = self.section() else { return Vec::new() };
        section.profiles.iter().flatten().map(|profile| Pick::Profile(profile.id.clone())).chain(section.missing().into_iter().map(Pick::Missing)).collect()
    }

    pub fn chosen_id(&self) -> Option<&str> {
        match &self.chosen {
            Some(Pick::Profile(id)) => Some(id),
            _ => None,
        }
    }

    pub fn chosen_profile(&self) -> Option<&Profile> {
        self.section()?.profile(self.chosen_id()?)
    }

    fn choose_first(&mut self) {
        self.let_go();
        self.chosen = self.rows().into_iter().next();
        self.refill_all();
    }

    /// Another account is chosen, or the form: what was typed, asked and
    /// found for the one before is not its own.
    fn let_go(&mut self) {
        self.changing = false;
        self.env.clear();
        self.env_removing = None;
        self.env_left_out = 0;
        self.env_paste = None;
    }

    /// Chooses a row: what was typed in a field of the one before is kept
    /// first, as a field leaves it.
    pub fn choose(&mut self, pick: Pick) {
        if self.chosen.as_ref() != Some(&pick) {
            self.detail_top = 0.;
            self.removing = None;
            self.let_go();
            self.finishing = self.finishing.take().filter(|id| Pick::Profile(id.clone()) == pick);
        }
        self.chosen = Some(pick);
        if matches!(self.focus, Some(Spot::Field(_))) {
            self.focus = None;
        }
        self.refill_all();
    }

    /// Chooses the computer of a tab, and the first row of its list.
    pub fn choose_tab(&mut self, tab: usize) {
        if tab >= self.sections.len() || tab == self.tab {
            return;
        }
        self.leave_form();
        self.tab = tab;
        self.removing = None;
        self.finishing = None;
        self.focus = None;
        (self.list_top, self.detail_top) = (0., 0.);
        self.choose_first();
    }

    /// Where the chosen account is gone, as one removed, the first row.
    fn keep_chosen(&mut self) {
        let rows = self.rows();
        if self.chosen.as_ref().is_none_or(|chosen| !rows.contains(chosen)) {
            self.chosen = rows.into_iter().next();
            if self.adding.is_none() {
                self.let_go();
                if matches!(self.focus, Some(Spot::Field(_) | Spot::Eye(_) | Spot::Unset(_) | Spot::KeyRemove(_) | Spot::KeyKeep(_))) {
                    self.focus = None;
                }
            }
        }
    }

    /// The fields that do not hold the keys show what the chosen account
    /// holds: a change of it on its way, as it was sent, and what it was
    /// refused, as it was typed, to be put right.
    fn refill(&mut self) {
        self.refill_env();
        let Some(profile) = self.chosen_profile() else { return };
        for (control, held) in [(Control::Name, profile.name.clone()), (Control::Arguments, profile.arguments.clone())] {
            if self.focus == Some(Spot::Field(control)) {
                continue;
            }
            let words = match (self.on_its_way(control), self.refusal(control)) {
                (Some(sent), _) => sent.to_owned(),
                (None, Some(_)) => self.refused_words.clone(),
                (None, None) => held,
            };
            if let Some(field) = self.field(control).filter(|field| field.value != words) {
                *field = TextField::new(words, false);
            }
        }
        // The program's row is a field only while it is changed.
        if !self.changing && self.refusal(Control::Program).is_some() {
            self.program = TextField::new(self.refused_words.clone(), false);
            self.changing = true;
        }
    }

    /// The same, the field that has the keys too.
    fn refill_all(&mut self) {
        let focus = self.focus.take_if(|focus| matches!(focus, Spot::Field(_)));
        self.refill();
        // A program or a variable refused keeps what was typed, and the keys,
        // to be put right.
        if let Some(Spot::Field(control)) = &focus
            && (self.refusal(*control).is_none() || matches!(control, Control::Program | Control::Name | Control::Arguments | Control::EnvName(_) | Control::EnvValue(_)))
        {
            self.focus = focus;
        }
        self.refill_env();
    }

    /// The field of a control.
    fn field(&mut self, control: Control) -> Option<&mut TextField> {
        match control {
            Control::Name => Some(&mut self.name),
            Control::Arguments => Some(&mut self.arguments),
            Control::Add => self.adding.as_mut().map(|adding| &mut adding.name),
            Control::Program => Some(&mut self.program),
            Control::EnvName(at) => self.env.get_mut(usize::from(at)).map(|row| &mut row.name),
            Control::EnvValue(at) => self.env.get_mut(usize::from(at)).map(|row| &mut row.value),
            Control::NewProgram => self.adding.as_mut().map(|adding| &mut adding.program),
            Control::NewArguments => self.adding.as_mut().map(|adding| &mut adding.arguments),
            Control::NewHome => self.adding.as_mut().map(|adding| &mut adding.home),
            _ => None,
        }
    }

    /// The same, to read.
    pub(crate) fn field_of(&self, control: Control) -> Option<&TextField> {
        match control {
            Control::Name => Some(&self.name),
            Control::Arguments => Some(&self.arguments),
            Control::Add => self.adding.as_ref().map(|adding| &adding.name),
            Control::Program => Some(&self.program),
            Control::EnvName(at) => self.env.get(usize::from(at)).map(|row| &row.name),
            Control::EnvValue(at) => self.env.get(usize::from(at)).map(|row| &row.value),
            Control::NewProgram => self.adding.as_ref().map(|adding| &adding.program),
            Control::NewArguments => self.adding.as_ref().map(|adding| &adding.arguments),
            Control::NewHome => self.adding.as_ref().map(|adding| &adding.home),
            _ => None,
        }
    }

    /// Whether a field of it has the keyboard.
    pub fn typing(&self) -> bool {
        matches!(self.focus, Some(Spot::Field(_))) || self.elsewhere_types()
    }

    pub fn select_all(&mut self) {
        if self.focus == Some(Spot::Printed)
            && let Some(output) = &mut self.output
        {
            output.said.select_all();
        }
        if let Some(Spot::Field(control)) = self.focus
            && let Some(field) = self.field(control)
        {
            field.select_all();
        }
    }

    /// Keeps what was typed in the field of `control`, as Return or leaving
    /// it does: sent where it differs from what the account holds; what
    /// cannot be sent is said under it, and the field keeps what was typed.
    /// Whether it was kept, or there was nothing to keep.
    pub fn keep(&mut self, control: Control, waker: &Waker) -> bool {
        if matches!(control, Control::EnvName(_) | Control::EnvValue(_)) {
            return self.keep_env(control, waker);
        }
        // The form keeps what is typed in it until it is added.
        if self.adding.is_some() {
            return true;
        }
        let Some(profile) = self.chosen_profile().cloned() else { return true };
        if control == Control::Program {
            self.keep_program(&profile.id, waker);
            return true;
        }
        let (value, held) = match control {
            Control::Name => (self.name.value.trim().to_owned(), profile.name.clone()),
            Control::Arguments => (self.arguments.value.trim().to_owned(), profile.arguments.clone()),
            _ => return true,
        };
        if value == held.trim() {
            return true;
        }
        let refused = match control {
            Control::Name if value.is_empty() => Some(NO_NAME),
            Control::Arguments if crate::settings::words(&value).is_none() => Some(OPEN_QUOTE),
            _ => None,
        };
        if let Some(why) = refused {
            self.refused = Some((self.tab, profile.id.clone(), control, why.to_owned()));
            self.refused_words = value;
            return false;
        }
        let words = vec![vec!["set".to_owned(), profile.id.clone(), control.word().to_owned(), value.clone()]];
        self.queue(&profile.id, control, words, false, value, waker);
        true
    }

    /// Sets the program typed, where it is another than the one the
    /// profile names: emptied, it runs the one installed again.
    fn keep_program(&mut self, id: &str, waker: &Waker) {
        let held = self.section().and_then(|section| section.profile(id)).map(|profile| profile.program.clone()).unwrap_or_default();
        let value = self.program.value.trim().to_owned();
        if value == held {
            self.changing = false;
            self.forget_refused(Control::Program);
            return;
        }
        let words = vec![vec!["set".to_owned(), id.to_owned(), "program".to_owned(), value.clone()]];
        self.queue(id, Control::Program, words, false, value, waker);
    }

    /// The program the system's panel answered, where the page asked for
    /// one: in the form, its field holds it; in the detail it is set, as
    /// Return sets what is typed.
    pub fn program_chosen(&mut self, path: Option<String>, waker: &Waker) {
        if !std::mem::take(&mut self.asked_program) {
            return;
        }
        let Some(path) = path else { return };
        let shown = self.section().map_or_else(|| path.clone(), |section| section.shown(&path));
        if let Some(adding) = &mut self.adding {
            adding.program = TextField::new(shown, false);
            adding.asked = false;
            self.focus = Some(Spot::Field(Control::NewProgram));
            self.forget_refused(Control::Add);
            return;
        }
        let Some(id) = self.chosen_id().map(str::to_owned) else { return };
        self.program = TextField::new(shown, false);
        self.changing = true;
        self.focus = None;
        self.keep_program(&id, waker);
    }

    /// The Program row of the chosen profile becomes a field holding the
    /// program it names, empty where it runs the one installed.
    pub fn change_program(&mut self) {
        let Some(id) = self.chosen_id() else { return };
        let held = self.section().and_then(|section| section.profile(id)).map(|profile| profile.program.clone()).unwrap_or_default();
        self.program = TextField::new(held, false);
        self.changing = true;
        self.focus = Some(Spot::Field(Control::Program));
    }

    fn forget_refused(&mut self, control: Control) {
        if self.refused.as_ref().is_some_and(|(.., at, _)| *at == control) {
            self.refused = None;
        }
    }

    /// Gives the field of `control` back what the account holds.
    pub fn restore(&mut self, control: Control) {
        self.forget_refused(control);
        if matches!(control, Control::EnvName(_) | Control::EnvValue(_)) {
            return self.restore_env(control);
        }
        let Some(profile) = self.chosen_profile().cloned() else { return };
        match control {
            Control::Name => self.name = TextField::new(profile.name.clone(), false),
            Control::Arguments => self.arguments = TextField::new(profile.arguments.clone(), false),
            Control::Program => {
                self.changing = false;
                self.forget_refused(Control::Program);
            }
            Control::EnvName(_) | Control::EnvValue(_) => self.restore_env(control),
            _ => {}
        }
    }

    /// What a menu of the page chose.
    pub fn change(&mut self, section: usize, id: &str, change: Change, waker: &Waker) {
        if section != self.tab {
            return;
        }
        // The form's, by the picker's rules.
        if id.is_empty()
            && let Some(adding) = &mut self.adding
        {
            let models = self.sections[section].connection.models(adding.agent.name());
            match change {
                Change::Model(model) => {
                    adding.effort = agent_picker::effort_after(models.as_deref().map_or(&[][..], Vec::as_slice), adding.agent, &model, &adding.effort);
                    adding.model = model;
                }
                Change::Effort(effort) => adding.effort = effort,
                // It stands in the arguments, where the person reads it.
                Change::Access(access) => match crate::profiles::access::written(adding.agent, &adding.arguments.value, &access) {
                    Ok(arguments) => adding.arguments = TextField::new(arguments, false),
                    Err(why) => self.refused = Some((self.tab, String::new(), Control::Add, format!("arguments: {why}"))),
                },
                Change::File | Change::Fallback(_) | Change::Shown(_) | Change::Colour(_) => {}
            }
            adding.asked = false;
            return;
        }
        let Some(profile) = self.sections.get(section).and_then(|s| s.profile(id)).cloned() else { return };
        let models = self.sections[section].connection.models(profile.agent.name());
        match change {
            Change::Model(model) => {
                let effort = agent_picker::effort_after(models.as_deref().map_or(&[][..], Vec::as_slice), profile.agent, &model, &profile.effort);
                let mut words = vec![vec!["set".to_owned(), id.to_owned(), "model".to_owned(), model.clone()]];
                if effort != profile.effort {
                    words.push(vec!["set".to_owned(), id.to_owned(), "effort".to_owned(), effort]);
                }
                if model != profile.model || words.len() > 1 {
                    let shown = model_label(models.as_deref().map(Vec::as_slice), &model);
                    self.queue(id, Control::Model, words, false, shown, waker);
                }
            }
            Change::Effort(effort) if effort != profile.effort => {
                let words = vec![vec!["set".to_owned(), id.to_owned(), "effort".to_owned(), effort.clone()]];
                self.queue(id, Control::Effort, words, false, crate::models::effort_label(&effort), waker);
            }
            Change::Effort(_) | Change::File => {}
            Change::Access(access) => {
                let Some((shown, false, _)) = access_offers(profile.agent, &profile.arguments).into_iter().find(|(.., value)| *value == access) else { return };
                // Said as its arguments, which a computer of any version takes.
                match crate::profiles::access::written(profile.agent, &profile.arguments, &access) {
                    Ok(arguments) => self.queue(id, Control::Access, vec![vec!["set".to_owned(), id.to_owned(), "arguments".to_owned(), arguments]], false, shown, waker),
                    Err(why) => self.refused = Some((self.tab, id.to_owned(), Control::Access, why)),
                }
            }
            Change::Fallback(to) if to != profile.fallback => {
                let shown = self.sections[section].profile(&to).map_or_else(|| "None".to_owned(), |to| to.title.clone());
                self.queue(id, Control::Fallback, vec![vec!["set".to_owned(), id.to_owned(), "fallback".to_owned(), to]], false, shown, waker);
            }
            Change::Shown(shown) if shown == profile.hidden => {
                let words = vec![vec!["set".to_owned(), id.to_owned(), "hidden".to_owned(), if shown { "no" } else { "yes" }.to_owned()]];
                self.queue(id, Control::Shown, words, false, if shown { "on" } else { "off" }.to_owned(), waker);
            }
            Change::Colour(colour) if new_tab::hue_of(&colour) != profile.colour => {
                self.queue(id, Control::Colour, vec![vec!["set".to_owned(), id.to_owned(), "colour".to_owned(), colour.clone()]], false, colour, waker);
            }
            Change::Fallback(_) | Change::Shown(_) | Change::Colour(_) => {}
        }
    }

    /// Gives the account its own sign-in, in the folder Moonship proposes,
    /// or the agent's usual one again.
    pub fn own_login(&mut self, id: &str, own: bool, waker: &Waker) {
        let Some(section) = self.section() else { return };
        // A computer that signs one in by its words chooses the folder: one
        // no other profile has and that is not on its disk already.
        if own && section.makes_whole() {
            let words = vec![vec!["set".to_owned(), id.to_owned(), "sign-in".to_owned(), "own".to_owned()]];
            self.queue(id, Control::Home, words, false, home_for(id), waker);
            return;
        }
        let profiles = section.profiles.as_deref().unwrap_or_default();
        let home = if own { home_for(id) } else { String::new() };
        if let Some(owner) = home_of(profiles, &home, id) {
            self.refused = Some((self.tab, id.to_owned(), Control::Home, taken(&home, owner)));
            return;
        }
        let words = vec![vec!["set".to_owned(), id.to_owned(), "home".to_owned(), home.clone()]];
        self.queue(id, Control::Home, words, false, home, waker);
    }

    /// Asks before an account is removed.
    pub fn ask_remove(&mut self, id: &str) {
        self.removing = Some(id.to_owned());
        self.focus = Some(Spot::RemoveNo);
    }

    /// Removes the account asked of, as the person said.
    pub fn remove(&mut self, waker: &Waker) {
        let Some(id) = self.removing.clone() else { return };
        self.focus = None;
        self.queue(&id, Control::Remove, vec![vec!["remove".to_owned(), id.clone()]], false, String::new(), waker);
    }

    pub fn cancel_remove(&mut self) {
        self.removing = None;
        self.focus = None;
    }

    /// New Profile…: the form that is open, or the one left last on the
    /// chosen computer, as it was; with neither an empty one. Whether there
    /// was one.
    pub fn begin_add(&mut self) -> bool {
        if self.adding.is_some() {
            self.focus = Some(Spot::Field(Control::Add));
            return true;
        }
        self.new_form();
        let Some(computer) = self.section().filter(|_| self.adding.is_some()).map(|section| section.computer.clone()) else { return false };
        let left = UNMADE.with_borrow_mut(|left| Some(left.remove(left.iter().rposition(|(of, _)| *of == computer)?).1));
        let Some(mut left) = left else { return false };
        left.asked = false;
        self.adding = Some(left);
        self.refill_env();
        true
    }

    /// The form leaves the page another way than by Cancel or Esc: what is
    /// in it is kept for New Profile…, or, on its way to its computer, till
    /// that answered.
    pub(super) fn leave_form(&mut self) {
        let sent = self.adding_sent();
        let Some(adding) = self.adding.take() else { return };
        self.let_go();
        self.form_shown.clear();
        let Some(computer) = self.section().map(|section| section.computer.clone()) else { return };
        if sent {
            self.sent_form = Some((computer, adding));
        } else if adding.typed() {
            UNMADE.with_borrow_mut(|left| left.push((computer, adding)));
        }
    }

    /// The form that adds an account on the chosen computer, empty.
    fn new_form(&mut self) {
        let Some(section) = self.section() else { return };
        let installed = section.installed();
        // The agent of the row chosen, where it is installed there.
        let chosen = self.chosen_profile().map(|profile| profile.agent).filter(|agent| installed.contains(agent));
        let Some(agent) = chosen.or_else(|| installed.first().copied()) else { return };
        let setup = section.setup;
        self.removing = None;
        self.let_go();
        self.form_shown.clear();
        // Where its computer makes one whole, the first sign-in of the agent
        // is chosen, as drawn; on one of before, a sign-in of its own, as
        // ever.
        let mut adding = Adding::new(agent, has_login(agent) && !setup);
        adding.sign_in = self.first_sign_in(agent);
        adding.opened = adding.said();
        self.adding = Some(adding);
        self.forget_refused(Control::Add);
        self.focus = Some(Spot::Field(Control::Add));
        self.refill_env();
    }

    /// The first sign-in of `agent` on the chosen computer.
    fn first_sign_in(&self, agent: Agent) -> String {
        let profiles = self.section().and_then(|section| section.profiles.as_deref()).unwrap_or_default();
        sign_ins(profiles, agent).into_iter().next().map(|(id, _)| id).unwrap_or_default()
    }

    /// The form, filled from the profile `id`: its agent, and its name
    /// with " 2", selected whole.
    pub fn duplicate(&mut self, id: &str) {
        let Some(profile) = self.section().and_then(|section| section.profile(id)).cloned() else { return };
        self.leave_form();
        self.new_form();
        if let Some(adding) = &mut self.adding {
            adding.agent = profile.agent;
            let name = if profile.name.is_empty() { profile.agent.title() } else { profile.name.as_str() };
            adding.name = TextField::new(format!("{name} 2"), true);
            // Its sign-in, what it runs and starts with, and its variables.
            adding.own = false;
            adding.sign_in = if profile.sign_in.is_empty() { profile.id.clone() } else { profile.sign_in.clone() };
            adding.program = TextField::new(profile.program.clone(), false);
            adding.model.clone_from(&profile.model);
            adding.effort.clone_from(&profile.effort);
            adding.arguments = TextField::new(profile.arguments.clone(), false);
            adding.like = Some(profile.id.clone());
            adding.copied.clone_from(&profile.environment);
            adding.opened = adding.said();
        }
        self.detail_top = 0.;
        self.refill_env();
    }

    /// Whose sign-in the form's profile uses: `own`, or the first profile
    /// of another.
    pub fn choose_sign_in(&mut self, who: &str) {
        if let Some(adding) = &mut self.adding {
            adding.own = who == "own";
            adding.folder = who == FOLDER;
            if !adding.own && !adding.folder {
                who.clone_into(&mut adding.sign_in);
            }
            adding.asked = false;
        }
        self.forget_refused(Control::Add);
    }

    /// The folder the system's panel answered for the form's sign-in,
    /// where the form asked for one.
    pub fn folder_chosen(&mut self, path: Option<String>) {
        if !std::mem::take(&mut self.asked_folder) {
            return;
        }
        let shown = path.map(|path| self.section().map_or_else(|| path.clone(), |section| section.shown(&path)));
        if let (Some(adding), Some(shown)) = (&mut self.adding, shown) {
            adding.home = TextField::new(shown, false);
            adding.folder = true;
            self.focus = Some(Spot::Field(Control::NewHome));
        }
        self.forget_refused(Control::Add);
    }

    /// The agents an account can be added for, on the chosen computer.
    pub fn installed(&self) -> Vec<Agent> {
        self.section().map(Section::installed).unwrap_or_default()
    }

    /// The agent of the account to add, chosen: its name is typed next.
    pub fn choose_agent(&mut self, agent: Agent) {
        let setup = self.section().is_some_and(|section| section.setup);
        let first = self.first_sign_in(agent);
        if let Some(adding) = &mut self.adding {
            if adding.agent != agent {
                // Another agent's: what was like a profile of the one before
                // is no longer, and its model is that agent's to say.
                adding.like = None;
                adding.copied.clear();
                adding.model.clear();
                adding.effort.clear();
                adding.sign_in = first;
                // A folder one agent signs in with is not another's, nor
                // its program or arguments: the name and variables stay.
                adding.folder = false;
                adding.program = TextField::default();
                adding.arguments = TextField::default();
            }
            adding.agent = agent;
            adding.own = has_login(agent) && !setup;
            adding.asked = false;
            if self.refused.as_ref().is_some_and(|(.., control, _)| *control == Control::Add) {
                self.refused = None;
            }
            if !setup {
                self.focus = Some(page::Spot::Field(Control::Add));
            }
        }
        self.refill_env();
    }

    pub fn cancel_add(&mut self) {
        self.adding = None;
        self.focus = None;
        self.let_go();
        self.form_shown.clear();
        if self.refused.as_ref().is_some_and(|(.., control, _)| *control == Control::Add) {
            self.refused = None;
        }
    }

    /// The id an add of `name` is likely given.
    fn guess(agent: Agent, name: &str) -> String {
        format!("{}@{}", agent.name(), slug_of(name))
    }

    /// Adds what the form says: a name, and a sign-in of its own where it
    /// says so, in a folder that is no other's.
    pub fn add(&mut self, waker: &Waker) {
        let Some(adding) = &self.adding else { return };
        if self.adding_sent() {
            return;
        }
        let name = adding.name.value.trim().to_owned();
        let agent = adding.agent;
        let home = adding.own && has_login(agent);
        if name.is_empty() {
            self.refused = Some((self.tab, String::new(), Control::Add, NO_NAME.to_owned()));
            self.focus = Some(Spot::Field(Control::Add));
            return;
        }
        let profiles = self.section().and_then(|s| s.profiles.as_deref()).unwrap_or_default();
        // Made whole in one request, where its computer can: a refusal of
        // any of it makes nothing. With its own sign-in, it is signed in to
        // once made.
        if self.section().is_some_and(Section::makes_whole) {
            // A folder of its own, said.
            if adding.folder && has_login(agent) && adding.home.value.trim().is_empty() {
                self.refused = Some((self.tab, String::new(), Control::Add, NO_FOLDER.to_owned()));
                self.focus = Some(Spot::Field(Control::NewHome));
                return;
            }
            let words = vec![adding.words(profiles)];
            self.signing_after = home;
            self.queue("", Control::Add, words, false, name, waker);
            return;
        }
        let guess = Self::guess(agent, &name);
        // The id it is likely given; another, where that is someone's.
        if home
            && !profiles.iter().any(|profile| profile.id == guess)
            && let Some(owner) = home_of(profiles, &home_for(&guess), &guess)
        {
            self.refused = Some((self.tab, String::new(), Control::Add, taken(&home_for(&guess), owner)));
            return;
        }
        let words = vec![vec!["add".to_owned(), agent.name().to_owned(), name.clone()]];
        self.queue("", Control::Add, words, home, name, waker);
    }

    /// The profile just made with a sign-in of its own, or the one that
    /// waits for its computer, once: its sign-in is opened as Sign in… opens
    /// it.
    pub fn signing(&mut self) -> Option<(usize, Profile)> {
        let told = self.sign_in_due.as_ref().and_then(|(computer, _)| self.sections.iter().position(|section| section.computer == *computer && section.signs.is_some()));
        let due = told.and_then(|section| Some((section, self.sign_in_due.take()?.1)));
        let (section, id) = self.signing.take().or(due)?;
        let profile = self.sections.get(section)?.profile(&id)?.clone();
        Some((section, profile))
    }

    /// What the form's refusal is about, and what it says of it: the field
    /// of the key its computer named first, or the name.
    pub fn form_refusal(&self) -> Option<(Control, String)> {
        let why = self.add_refused()?;
        let (key, rest) = match why.split_once(": ") {
            Some((key, rest)) if !key.contains(' ') => (key, rest),
            _ => (why.split(' ').next().unwrap_or_default(), why),
        };
        let control = match key {
            "name" => Control::Add,
            "program" => Control::NewProgram,
            "arguments" => Control::NewArguments,
            "model" => Control::NewModel,
            "effort" => Control::NewEffort,
            "home" if self.adding.as_ref().is_some_and(|adding| adding.folder) => Control::NewHome,
            "sign-in" | "home" | "like" => Control::Home,
            "variable" | "environment" => Control::Variable,
            _ => return Some((Control::Add, why.to_owned())),
        };
        Some((control, rest.to_owned()))
    }

    /// Whether an add is on its way.
    pub fn adding_sent(&self) -> bool {
        self.sending.iter().map(|(job, _)| job).chain(self.queue.iter()).any(|job| job.control == Control::Add)
    }

    /// What was refused of the form.
    pub fn add_refused(&self) -> Option<&str> {
        self.refused.as_ref().filter(|(section, _, control, _)| *section == self.tab && *control == Control::Add).map(|(.., why)| why.as_str())
    }

    /// What the model's select of the chosen account offers, or its
    /// effort's: each its label, whether it holds, and its value.
    pub fn choices(&self, effort: bool) -> Vec<(String, bool, String)> {
        // The form's, by the same rules.
        if let (Some(section), Some(adding)) = (self.section(), &self.adding) {
            let models = section.connection.models(adding.agent.name());
            let listed = models.as_deref().map(Vec::as_slice);
            return match effort {
                true => effort_offers(adding.agent, listed, &adding.model, &adding.effort),
                false => model_offers(listed, &adding.model),
            };
        }
        let (Some(section), Some(profile)) = (self.section(), self.chosen_profile()) else { return Vec::new() };
        let models = section.connection.models(profile.agent.name());
        let listed = models.as_deref().map(Vec::as_slice);
        match effort {
            true => effort_offers(profile.agent, listed, &profile.model, &profile.effort),
            false => model_offers(listed, &profile.model),
        }
    }

    /// What the select of what the chosen account may do unasked offers, or
    /// the form's.
    pub fn accesses(&self) -> Vec<(String, bool, String)> {
        match (&self.adding, self.chosen_profile()) {
            (Some(adding), _) => access_offers(adding.agent, &adding.arguments.value),
            (None, Some(profile)) => access_offers(profile.agent, &profile.arguments),
            (None, None) => Vec::new(),
        }
    }

    /// Whether the chosen account was just added with its own sign-in.
    pub fn finishing(&self) -> bool {
        self.finishing.as_deref().is_some_and(|id| self.chosen_id() == Some(id))
    }
}

/// The slug a name is likely given, for what is said before it is added.
fn slug_of(name: &str) -> String {
    let slug: String = name.trim().to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let slug = slug.split('-').filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-");
    if slug.is_empty() { "name".into() } else { slug }
}

/// Sends each of `words` to the computer as `Request::Profiles`, in turn,
/// each once the one before was answered yes, on a thread of its own. With
/// `home`, the profile an add made is then given the folder proposed for
/// its own login, where that is no other profile's.
fn send(connection: Connection, words: Vec<Vec<String>>, home: bool, waker: Waker) -> mpsc::Receiver<Answer> {
    let (tx, rx) = mpsc::channel();
    let sent = std::thread::Builder::new().name("profiles".into()).spawn(move || {
        let mut answer = Answer::default();
        let ask = |words: &[String], answer: &mut Answer| match connection.profiles(words) {
            Ok(body) => {
                if let Some(added) = crate::json::parse(&body).and_then(|root| text(&root, "added")) {
                    answer.added = Some(added);
                }
                answer.body = Some(body);
                true
            }
            Err(why) => {
                answer.refused = Some(why);
                false
            }
        };
        let mut done = true;
        for words in &words {
            done = ask(words, &mut answer);
            if !done {
                break;
            }
        }
        if let Some(added) = answer.added.clone().filter(|_| done && home) {
            let folder = home_for(&added);
            let listed = answer.body.as_deref().and_then(crate::json::parse).and_then(|root| new_tab::profiles(&root)).unwrap_or_default();
            match home_of(&listed, &folder, &added) {
                Some(owner) => answer.refused = Some(taken(&folder, owner)),
                None => drop(ask(&["set".to_owned(), added, "home".to_owned(), folder], &mut answer)),
            }
        }
        let _ = tx.send(answer);
        waker.wake();
    });
    if sent.is_err() {
        let (tx, failed) = mpsc::channel();
        let _ = tx.send(Answer { refused: Some("Could not ask the computer.".to_owned()), ..Answer::default() });
        return failed;
    }
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::new_tab::Told;

    #[test]
    fn a_tab_that_waited_for_its_computers_list_takes_what_it_told_and_says_it_is_reading_till_then() {
        let mut unread = Section::new("local".into(), "This Mac".into(), Connection::default(), None);
        unread.unread = true;
        let mut page = Agents::new(vec![unread], Show::First);
        // In this computer's words: "this Mac" on a Mac.
        assert_eq!(Agents::without_profiles(&page.sections[0]), format!("Reading the agents of {}…", page.sections[0].place()));
        // Another computer's list says nothing of this one.
        assert!(!page.fill_late("studio", Some(vec![profile("claude", Agent::Claude, "")]), true));
        assert!(page.fill_late("local", Some(vec![profile("claude", Agent::Claude, ""), profile("claude@work", Agent::Claude, "~/w")]), true));
        let section = &page.sections[0];
        assert!(!section.unread && section.versions && section.profiles.as_ref().is_some_and(|profiles| profiles.len() == 2));
        assert_eq!(page.chosen_id(), Some("claude"));
        // Once: what it holds then is the page's.
        assert!(!page.fill_late("local", None, false));
        // One whose list came without profiles is of before 0.25.
        let mut unread = Section::new("studio".into(), "studio".into(), Connection::default(), None);
        unread.unread = true;
        let mut page = Agents::new(vec![unread], Show::First);
        assert!(page.fill_late("studio", None, false));
        assert_eq!(Agents::without_profiles(&page.sections[0]), EARLIER);
    }

    pub(super) fn profile(id: &str, agent: Agent, home: &str) -> Profile {
        let name = id.split_once('@').map(|(_, name)| name.to_owned()).unwrap_or_default();
        let title = if name.is_empty() { agent.title().to_owned() } else { format!("{} · {name}", agent.title()) };
        Profile { id: id.into(), agent, title, name, arguments: "--chrome".into(), home: home.into(), model: String::new(), effort: String::new(), environment: vec![], program: String::new(), sign_in: String::new(), usage_of: String::new(), ..Profile::default() }
    }

    /// A version as a computer tells it.
    pub(super) fn version(installed: &str, newest: &str, state: &str, program: &str, command: &str, runs: bool) -> Version {
        Version { installed: installed.into(), newest: newest.into(), state: state.into(), program: program.into(), command: command.into(), runs, busy: 0, method: "brew".into(), beside: false, said: String::new() }
    }

    fn listed_model(id: &str, efforts: &[&str], default: &str) -> crate::models::Model {
        crate::models::Model { id: id.into(), label: id.to_uppercase(), efforts: efforts.iter().map(|e| (*e).to_owned()).collect(), default: default.into() }
    }

    /// The cases of the page's own rules before it took the picker's.
    #[test]
    fn the_selects_offer_what_the_options_of_a_start_offer_and_keep_an_effort_by_their_rules() {
        let listed = [listed_model("opus", &["low", "high", "xhigh"], ""), listed_model("haiku", &[], "")];
        let labels = |choices: Vec<(String, bool, String)>| choices.into_iter().map(|(label, holds, _)| format!("{}{label}", if holds { "*" } else { "" })).collect::<Vec<_>>();
        assert_eq!(labels(model_offers(Some(&listed), "")), ["*Default", "OPUS", "HAIKU"]);
        assert_eq!(labels(model_offers(Some(&listed), "opus")), ["Default", "*OPUS", "HAIKU"]);
        // One it names that is not listed, or while nothing is.
        assert_eq!(labels(model_offers(Some(&listed), "sonnet-9")), ["Default", "*sonnet-9", "OPUS", "HAIKU"]);
        assert_eq!(labels(model_offers(None, "")), ["*Default"]);
        assert_eq!(labels(effort_offers(Agent::Claude, Some(&listed), "opus", "high")), ["Default", "Low", "*High", "XHigh"]);
        assert_eq!(labels(effort_offers(Agent::Claude, Some(&listed), "", "")), ["*Default"]);
        assert_eq!(labels(effort_offers(Agent::Claude, Some(&listed), "haiku", "")), ["*Default"]);
        assert_eq!(labels(effort_offers(Agent::Claude, Some(&listed), "sonnet-9", "")), ["*Default"]);
        assert_eq!(labels(effort_offers(Agent::Claude, None, "opus", "high")), ["Default", "*High"]);
        // Antigravity always says a level.
        let agy = [listed_model("flash", &["low", "high"], "high")];
        assert_eq!(labels(effort_offers(Agent::Antigravity, Some(&agy), "flash", "low")), ["*Low", "High"]);
        assert_eq!(labels(effort_offers(Agent::Antigravity, None, "flash", "low")), ["*Low"]);
        assert_eq!(agent_picker::effort_after(&agy, Agent::Antigravity, "flash", ""), "high");
        assert_eq!(agent_picker::effort_after(&[listed_model("flash", &["low"], "")], Agent::Antigravity, "flash", ""), "low");
        // Kept where the new model has it, else none; none while the list
        // is not known.
        assert_eq!(agent_picker::effort_after(&listed, Agent::Claude, "opus", "high"), "high");
        assert_eq!(agent_picker::effort_after(&listed, Agent::Claude, "haiku", "high"), "");
        assert_eq!(agent_picker::effort_after(&listed, Agent::Claude, "", "high"), "");
        assert_eq!(agent_picker::effort_after(&[], Agent::Claude, "opus", "high"), "");
        assert_eq!((model_label(Some(&listed), "opus"), model_label(None, ""), model_label(None, "x")), ("OPUS".into(), "Default".into(), "x".into()));
    }

    #[test]
    fn a_profiles_own_folder_is_proposed_by_its_id_and_is_one_profiles_alone() {
        assert_eq!(home_for("claude@work"), "~/.config/moonship/homes/claude-work");
        assert_eq!(home_for("codex@work"), "~/.config/moonship/homes/codex-work");
        let homed = |id: &str, home: &str| Profile { home: home.into(), ..profile(id, Agent::Claude, home) };
        let listed = [homed("claude@work", "~/.config/moonship/homes/claude-work/"), homed("claude@x", "")];
        assert_eq!(home_of(&listed, "~/.config/moonship/homes/claude-work", "claude@y").map(|p| p.id.as_str()), Some("claude@work"));
        assert!(home_of(&listed, "~/.config/moonship/homes/claude-work", "claude@work").is_none());
        assert!(home_of(&listed, "", "claude@y").is_none());
        assert!(has_login(Agent::Claude) && has_login(Agent::Codex) && !has_login(Agent::Pi) && !has_login(Agent::Antigravity));
        assert_eq!(slug_of(" My Work "), "my-work");
    }

    #[test]
    fn a_rows_end_shows_what_is_known_of_its_version_and_what_can_be_done() {
        let behind = |command: &str, runs| version("0.178.0", "0.179.0", "behind", "/c", command, runs);
        assert_eq!(end_of(None, false), End::Nothing);
        assert_eq!(end_of(Some(&version("2.1.352", "2.1.352", "current", "/c", "/c update", true)), false), End::Version("2.1.352".into()));
        assert_eq!(end_of(Some(&behind("/c update", true)), false), End::Behind { installed: "0.178.0".into(), newest: "0.179.0".into(), act: Some(Act::Update) });
        assert_eq!(end_of(Some(&behind("npm install -g x", false)), false).words(), "0.178.0 → 0.179.0");
        assert!(matches!(end_of(Some(&behind("npm install -g x", false)), false), End::Behind { act: Some(Act::Copy), .. }));
        assert!(matches!(end_of(Some(&behind("", false)), false), End::Behind { act: None, .. }));
        assert_eq!(end_of(Some(&behind("/c update", true)), true).words(), "0.178.0 · Updating…");
        // Its update ends for the row once the reading is current, though
        // its Terminal is still open; one that failed leaves it behind.
        assert_eq!(end_of(Some(&version("0.179.0", "0.179.0", "current", "/c", "/c update", true)), true), End::Version("0.179.0".into()));
        assert_eq!(end_of(Some(&version("0.179.0", "", "unknown", "/c", "", false)), true).words(), "0.179.0 · Updating…");
        assert_eq!(end_of(Some(&version("", "", "missing", "", "", false)), true).words(), "Updating…");
        assert_eq!(end_of(Some(&version("", "", "missing", "", "", false)), false).words(), "not installed");
        // Nothing but what is known: no dash, no error.
        assert_eq!(end_of(Some(&version("0.178.0", "", "unknown", "/c", "/c update", true)), false), End::Version("0.178.0".into()));
        assert_eq!(end_of(Some(&version("", "", "unknown", "/c", "", false)), false), End::Nothing);
        // An update's Terminal is known by its name.
        assert!(named_in("Codex", "Codex") && named_in("Claude Code, Codex and Pi", "Codex") && named_in("Codex and Pi", "Codex") && named_in("Codex and Pi", "Pi"));
        assert!(!named_in("Codex · Work", "Codex") && !named_in("Pi", "Codex"));
    }

    #[test]
    fn a_computers_answer_gives_its_profiles_its_problems_its_file_and_the_agents_it_lacks() {
        let body = r#"{"added":"claude@work","file":"/h/.config/moonship/profiles","profiles":[{"id":"claude","agent":"claude","title":"Claude Code","name":"","program":"","home":"","arguments":"","environment":[],"model":"","effort":""},{"id":"claude@work","agent":"claude","title":"Claude Code · Work","name":"Work","program":"","home":"~/w","arguments":"","environment":[],"model":"","effort":""}],"profileProblems":[{"line":4,"problem":"arguments has a quote left open"}]}"#;
        let mut section = Section::new("local".into(), "This Mac".into(), Connection::default(), None);
        assert!(section.missing().is_empty());
        assert_eq!(section.told(body).as_deref(), Some("claude@work"));
        assert_eq!(section.profiles.as_ref().map(|all| all.iter().map(|p| (p.id.as_str(), p.home.as_str())).collect::<Vec<_>>()), Some(vec![("claude", ""), ("claude@work", "~/w")]));
        assert_eq!(section.problems, ["Line 4: arguments has a quote left open"]);
        assert_eq!(section.file, "/h/.config/moonship/profiles");
        assert_eq!(section.installed(), [Agent::Claude]);
        assert_eq!(section.missing(), [Agent::Codex, Agent::OpenCode, Agent::Pi, Agent::Antigravity]);
    }

    #[test]
    fn checked_says_how_old_the_oldest_reading_is_and_update_counts_its_agents() {
        let now = 1_797_508_800;
        assert_eq!(checked_words(now - 20, now), "Checked just now");
        assert_eq!(checked_words(now - 4 * 60 - 30, now), "Checked 4 min ago");
        assert_eq!(checked_words(now - 3 * 3600, now), "Checked 3 h ago");
        assert_eq!(checked_words(now - 2 * 86_400, now), "Checked 2 d ago");
        assert_eq!(checked_words(now + 60, now), "Checked just now");
        let connection = Connection::default();
        let usage = crate::usage::Usage { plan: "Max".into(), windows: vec![], ..Default::default() };
        connection.keep("claude", Some(Told::Left(usage.clone(), None)), None);
        connection.keep("claude@work", Some(Told::Left(usage, None)), None);
        let mut section = Section::new("local".into(), "This Mac".into(), connection.clone(), Some(vec![profile("claude", Agent::Claude, ""), profile("claude@work", Agent::Claude, ""), profile("pi", Agent::Pi, "")]));
        assert_eq!(section.checked(), None);
        connection.keep_read("claude", now - 60);
        connection.keep_read("claude@work", now - 300);
        connection.keep_read("pi", now - 9000);
        // Pi shows no reading: its time is not the page's.
        assert_eq!(section.checked(), Some(now - 300));
        section.profiles = None;
        assert_eq!(section.checked(), None);
        assert_eq!((update_all_words(1), update_all_words(2)), ("Update 1 Agent".into(), "Update 2 Agents".into()));
    }

    #[test]
    fn the_form_says_all_it_shows_in_one_request_that_makes_on_the_computer_what_it_shows() {
        let file = "[claude@work]\nname = Work\nhome = ~/w\narguments = --chrome\nenvironment = KEY=secret NOTE=x\nmodel = fable\neffort = high\n";
        let mut work = profile("claude@work", Agent::Claude, "~/w");
        (work.name, work.environment, work.model, work.effort, work.sign_in) = ("Work".into(), vec!["KEY".into(), "NOTE".into()], "fable".into(), "high".into(), "claude@work".into());
        let mut plain = profile("claude", Agent::Claude, "");
        plain.sign_in = "claude".into();
        let listed = vec![plain, work];
        let mut section = Section::new("local".into(), "This Mac".into(), Connection::default(), Some(listed.clone()));
        section.setup = true;
        let mut page = Agents::new(vec![section], Show::Account("claude@work".into()));
        let made = |words: &[String]| {
            let said: Vec<(&str, &str)> = words[3..].chunks(2).map(|pair| (pair[0].as_str(), pair[1].as_str())).collect();
            let (id, text) = crate::profiles::made(file, &words[1], &words[2], &said).unwrap();
            crate::profiles::Profiles::parse(&text).of(&id).unwrap().clone()
        };
        // New, on the first sign-in of the agent of the row chosen; the
        // name typed, nothing else.
        page.begin_add();
        let adding = page.adding.as_mut().unwrap();
        assert_eq!((adding.agent, adding.own, adding.sign_in.as_str(), adding.typed()), (Agent::Claude, false, "claude", false));
        adding.name = TextField::new("Nightly".into(), false);
        let words = adding.words(&listed);
        assert_eq!(words, ["add", "claude", "Nightly", "sign-in", "claude", "program", "", "model", "", "effort", "", "arguments", ""]);
        let new = made(&words);
        assert!(new.home.is_empty() && new.environment.is_empty() && new.arguments.is_empty(), "{new:?}");
        // Duplicated: its sign-in, what it starts with, and its variables
        // but one taken away and given anew; its arguments emptied here.
        page.duplicate("claude@work");
        let adding = page.adding.as_mut().unwrap();
        assert_eq!((adding.name.value.as_str(), adding.sign_in.as_str(), adding.copied.clone(), adding.typed()), ("Work 2", "claude@work", vec!["KEY".to_owned(), "NOTE".to_owned()], false));
        adding.arguments = TextField::default();
        adding.copied.retain(|name| name != "NOTE");
        adding.added.push(("NOTE".into(), "y".into()));
        assert!(adding.typed());
        let words = adding.words(&listed);
        assert_eq!(words, ["add", "claude", "Work 2", "like", "claude@work", "sign-in", "claude@work", "program", "", "model", "fable", "effort", "high", "arguments", "", "variable", "NOTE", "variable", "NOTE=y"]);
        let copy = made(&words);
        assert_eq!((copy.home.as_str(), copy.environment.as_str(), copy.arguments.as_str(), copy.model.as_str()), ("~/w", "KEY=secret NOTE=y", "", "fable"));
        // Its own sign-in instead: in a folder no other has.
        page.choose_sign_in("own");
        let words = page.adding.as_ref().unwrap().words(&listed);
        assert_eq!(made(&words).home, "~/.config/moonship/homes/claude-work-2");
        // A folder there already: its home, said in place of whose sign-in.
        page.choose_sign_in(FOLDER);
        page.adding.as_mut().unwrap().home = TextField::new("~/.claude-hand ".into(), false);
        let words = page.adding.as_ref().unwrap().words(&listed);
        assert!(words.windows(2).any(|pair| pair == ["home", "~/.claude-hand"]) && !words.iter().any(|word| word == "sign-in"), "{words:?}");
        assert_eq!(made(&words).home, "~/.claude-hand");
        page.choose_sign_in("own");
        assert!(!page.adding.as_ref().unwrap().folder);
        // Another agent: what was copied goes, and its first sign-in is
        // chosen.
        page.choose_agent(Agent::Codex);
        let adding = page.adding.as_ref().unwrap();
        assert!(adding.like.is_none() && adding.copied.is_empty() && adding.model.is_empty() && !adding.own);
    }

    /// The page is open before its computer has told of its profiles, on a
    /// slow link for seconds. The folder that Moonship would name may be on
    /// the disk there, signed in as someone else.
    #[test]
    fn a_sign_in_of_its_own_gets_a_folder_that_its_computer_chooses_also_before_that_has_told_of_its_profiles() {
        let listed = vec![profile("claude", Agent::Claude, ""), profile("claude@nightly", Agent::Claude, "")];
        let mut page = Agents::new(vec![Section::new("local".into(), "This Mac".into(), Connection::default(), Some(listed))], Show::Account("claude@nightly".into()));
        // What is asked for waits behind this one, and goes nowhere.
        page.sending = Some((Job { section: 0, id: "claude".into(), control: Control::Name, words: vec![], home: false, shown: String::new() }, mpsc::channel().1));
        let waker = Waker::default();
        let apart = |page: &mut Agents| {
            page.own_login("claude@nightly", true, &waker);
            page.queue.pop_back().unwrap().words
        };
        assert_eq!(apart(&mut page), [["set", "claude@nightly", "sign-in", "own"]]);
        page.begin_add();
        let adding = page.adding.as_mut().unwrap();
        (adding.name, adding.own) = (TextField::new("Solo".into(), false), true);
        page.add(&waker);
        assert_eq!(page.queue.pop_back().unwrap().words[0][..5], ["add", "claude", "Solo", "sign-in", "own"]);
        // One that has told, and is of before it chose.
        page.cancel_add();
        page.sections[0].signs = Some(false);
        assert_eq!(apart(&mut page), [["set", "claude@nightly", "home", home_for("claude@nightly").as_str()]]);
    }

    #[test]
    fn another_agent_in_the_form_starts_from_its_own_program_model_and_arguments_and_keeps_the_name_and_variables() {
        let mut section = Section::new("local".into(), "This Mac".into(), Connection::default(), Some(vec![profile("claude", Agent::Claude, ""), profile("codex", Agent::Codex, "")]));
        section.setup = true;
        let mut page = Agents::new(vec![section], Show::First);
        page.begin_add();
        page.choose_agent(Agent::Claude);
        let adding = page.adding.as_mut().unwrap();
        adding.name = TextField::new("Nightly".into(), false);
        adding.program = TextField::new("~/bin/claude-nightly".into(), false);
        adding.arguments = TextField::new("--verbose".into(), false);
        (adding.model, adding.effort) = ("claude-sonnet-5".into(), "high".into());
        adding.added.push(("HTTPS_PROXY".into(), "http://proxy:3128".into()));
        page.choose_sign_in(FOLDER);
        page.choose_agent(Agent::Codex);
        let adding = page.adding.as_ref().unwrap();
        assert_eq!((adding.program.value.as_str(), adding.arguments.value.as_str(), adding.model.as_str(), adding.effort.as_str(), adding.folder), ("", "", "", "", false));
        assert_eq!((adding.name.value.as_str(), adding.added.len(), adding.sign_in.as_str()), ("Nightly", 1, "codex"));
    }

    #[test]
    fn the_page_opens_on_the_account_asked_for_and_keeps_its_rows_in_order() {
        let connection = Connection::default();
        connection.keep("codex", None, Some(version("0.178.0", "0.179.0", "behind", "/codex", "/codex update", true)));
        let mut here = Section::new("local".into(), "This Mac".into(), connection, Some(vec![profile("claude", Agent::Claude, ""), profile("claude@work", Agent::Claude, ""), profile("codex", Agent::Codex, "")]));
        here.versions = true;
        let there = Section::new("studio".into(), "studio".into(), Connection::default(), Some(vec![profile("pi", Agent::Pi, "")]));
        let page = |show| Agents::new(vec![Section::new("local".into(), "This Mac".into(), here.connection.clone(), here.profiles.clone()), Section::new("studio".into(), "studio".into(), Connection::default(), there.profiles.clone())], show);
        let opened = page(Show::First);
        assert_eq!((opened.tab, opened.chosen.clone()), (0, Some(Pick::Profile("claude".into()))));
        assert_eq!(opened.rows(), [Pick::Profile("claude".into()), Pick::Profile("claude@work".into()), Pick::Profile("codex".into()), Pick::Missing(Agent::OpenCode), Pick::Missing(Agent::Pi), Pick::Missing(Agent::Antigravity)]);
        let opened = page(Show::Account("claude@work".into()));
        assert_eq!((opened.tab, opened.chosen_id()), (0, Some("claude@work")));
        assert_eq!(opened.name.value, "work");
        let opened = page(Show::Account("pi".into()));
        assert_eq!((opened.tab, opened.chosen_id()), (1, Some("pi")));
        // On an account, the caret at the end of what it starts with.
        let mut with = here.profiles.clone().unwrap_or_default();
        with[1].arguments = "--chrome".into();
        let opened = Agents::new(vec![Section::new("local".into(), "This Mac".into(), here.connection.clone(), Some(with))], Show::Arguments("claude@work".into()));
        assert_eq!((opened.chosen_id(), opened.focus.clone()), (Some("claude@work"), Some(page::Spot::Field(Control::Arguments))));
        assert_eq!((opened.arguments.value.as_str(), opened.arguments.describe()), ("--chrome", String::new()));
        let opened = page(Show::Arguments("gone".into()));
        assert_eq!((opened.chosen_id(), opened.focus.clone()), (Some("claude"), None));
        let opened = page(Show::Add(None));
        assert_eq!(opened.adding.as_ref().map(|adding| (adding.agent, adding.own)), Some((Agent::Claude, true)));
        // From beside an account: for its agent, its name typed next.
        let opened = page(Show::Add(Some("codex".into())));
        assert_eq!(opened.adding.as_ref().map(|adding| (adding.agent, adding.own)), Some((Agent::Codex, true)));
        assert_eq!(opened.focus, Some(page::Spot::Field(Control::Add)));
        // Of an account another computer has, the first agent of this one.
        let opened = page(Show::Add(Some("pi".into())));
        assert_eq!(opened.adding.as_ref().map(|adding| adding.agent), Some(Agent::Claude));
        let mut opened = Agents::new(vec![here], Show::First);
        // A tab of another computer, and its first row.
        opened.sections.push(there);
        opened.choose_tab(1);
        assert_eq!((opened.tab, opened.chosen_id()), (1, Some("pi")));
    }
}

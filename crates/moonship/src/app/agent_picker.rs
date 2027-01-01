//! The agent picker: one component wherever an agent is chosen, with every
//! account of every agent of a computer and what each has left, the models
//! of the one highlighted and the efforts of its model. It is told what to
//! show and tells what was chosen or is to be opened; it starts nothing
//! itself, and asks its computer only for the profiles, their models and
//! what their plans have left.
//!
//! How it is opened, and what comes back:
//!
//! - **choose**, from the composer of new work:
//!   `Viewer::choose_agent(view, &connection, composer, chosen)` opens it
//!   under the rectangle `composer`, as wide, with what is chosen now
//!   (`Chosen`: a profile's id or none for the shell, a model, an effort).
//!   Each change comes back at once,
//!   whole, through `Viewer::agent_chosen(view, &chosen)`
//!   (`app/window/agent_chosen.rs`), whose body the page fills in. It closes
//!   by Return, Esc or a press outside; nothing chosen is lost by that.
//! - **open**, from the "+" of a workspace's tab strip and New Tab…:
//!   `Viewer::open_agent_picker(view)` opens it slim under the "+", on the
//!   account new work starts with, with what else a tab can be first. A press on an
//!   account opens it as it starts; the › every account's row has, or →,
//!   widens it with the model and effort columns, where Return or Open
//!   opens it with what they say. The arrows on a row that is no profile
//!   make it slim again. Its foot says how agents open; wide, it adds what
//!   the plan has left and Open. What is opened comes back as `Outcome::Open`,
//!   which the window starts through its opening job; a Terminal, a
//!   resumed conversation and a browser as their commands.
//!   For work without a project (⇧⌘N) `Viewer::open_loose_picker(view)`
//!   opens the same near the top of the main area, with a Terminal and the
//!   profiles alone: what is chosen comes back as `Outcome::Loose`.
//! - **fixed**, from the model chip of a chat that runs:
//!   `Viewer::hold_agent_picker(view, id, chip)` opens it above the chip,
//!   with the models and efforts the chat itself offers (`Held`, read anew
//!   from the chat each time it is drawn or pressed). A choice comes back
//!   as `Outcome::Talk`, which goes to the chat as its menu's did; a press
//!   on a model leaves it open, on an effort closes it. The arrows only show
//!   what Return takes, which closes it too; by Esc or a press outside the
//!   chat is told nothing. It goes for good once that chat is not the one in
//!   front.
//!
//! Nothing is typed in it but what is looked for. Wide, a line under the
//! model and effort says what else the profile starts with, its arguments
//! and how many variables, and its "Edit Profile…" opens the Agents page on
//! that profile (`Outcome::Arguments`); "New Profile…", after the list, its
//! form for the agent of the profile it opened on (`Outcome::AddAccount`).
//! Under "+" the list ends in "Agents…", the Agents page on the profile
//! highlighted (`Outcome::Agents`). Where no profile is lit under the
//! composer the right side is one empty pane, with no foot under it. The
//! arrows reach each: ↓ past the last row is "New Profile…", under "+"
//! "Agents…" after it, and past the last model or effort the tick, where
//! it stands, then "Edit Profile…"; Return goes through, ↑ comes back.
//! Under the composer they are its only doors to the Agents page, so it has
//! no "Agents…". Where the model chosen offers no efforts, the effort
//! column holds the one "Default" sent, not to be pressed.
//!
//! Under the composer "Add Another Agent" stands over "New Profile…" where
//! one more agent can be given the same task, and says why where it cannot
//! (`AgentPicker::adding`): it adds the next that can start, and ⇧ with a
//! press on an agent, a model or an effort, or with Return on what typing
//! found, adds that one (`Outcome::Another`).
//!
//! A model and an effort chosen in it are for that start alone. The tick
//! under their columns, "Make This the Default for Work", makes them the
//! profile's own, and taken off gives back what that had before
//! (`Outcome::Default`, which the window tells the computer); it stands on
//! while the profile's own are what is chosen. A computer that writes a
//! start's choice into the profile by itself has no tick.
//!
//! In every use it lies inside the window: on its side of what opened it,
//! whole where it fits there, else as high as there is room with its
//! middle scrolling as long as four rows of its list show; else on the
//! other side the same way; only then over the main area, its middle
//! scrolling. Under "+" inside the main area where that has room. While it
//! stands, the caret is in it alone.
use super::{
    card::{Paint, tint},
    connection::Connection,
    glyphs::Style,
    icons::Icon,
    marks::{self, Tone},
    menus::Command,
    models_used,
    new_tab::{self, Profile, Told, start_words},
    new_workspace::Adds,
    renderer::{Align, Mark},
    search::{fold, score},
    sidebar::Rect,
    text_field::TextField,
    theme::{Rgb, Theme},
};
use crate::agents::Agent;
use crate::models::{Model, effort_label_of};
use crate::usage::Problem;
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, modifiers};
use std::cell::{Cell, RefCell};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// What is chosen: a profile, and the model and effort it starts with this
/// time.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chosen {
    /// A profile, by its id; on a computer of before profiles, the agent's
    /// name, as its own profile would be called; none for the shell alone.
    pub profile: Option<String>,
    /// A model as the agent names it, none for the agent's own choice; and
    /// an effort, none for the model's own.
    pub model: String,
    pub effort: String,
}

/// What a computer offers to start, as its list tells it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offers {
    /// Its profiles; none where its Moonship is of before them.
    pub profiles: Option<Vec<Profile>>,
    /// The agents new work starts with there: those that take its words.
    /// None where nothing tells them apart.
    pub works: Option<Vec<String>>,
    /// The agents it has, for such a computer.
    pub agents: Vec<Agent>,
    /// The agents it can talk with in a chat, by their chat names.
    pub chats: Vec<String>,
    /// It finds the agents' conversations, and the window has a browser.
    pub resume: bool,
    pub browser: bool,
    /// It uses a model and an effort chosen for a start for that start
    /// alone: a tick makes them the profile's own.
    pub defaults: bool,
}

impl Offers {
    pub fn profile(&self, at: usize) -> Option<&Profile> {
        self.profiles.as_ref()?.get(at)
    }

    /// Whether the agent can be a chat there.
    pub fn chats(&self, agent: Agent) -> bool {
        self.chats.iter().any(|name| name == agent.chat_name())
    }
}

/// Where it is opened, and so what it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    /// Under the composer of new work: a profile, a model and an effort
    /// to start with.
    Choose,
    /// Under "+": what a new tab can be, slim, or wide with the columns of
    /// the account highlighted.
    Open { wide: bool },
    /// Over the model chip of a chat that runs: its own models and efforts.
    Fixed,
}

/// A chat that runs, as *fixed* shows it: who holds it, and its model and
/// effort with the values it offers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Held {
    /// The chat, by its Terminal.
    pub terminal: u32,
    /// The agent, where the window knows it; the account's own name; and
    /// the profile whose plan is read.
    pub agent: Option<Agent>,
    pub account: String,
    pub profile: Option<String>,
    /// Its model and its effort, where it has them.
    pub options: [Option<Offered>; 2],
    /// Where its agent told no models: what stands in for them.
    pub instead: Option<Instead>,
    /// What its agent switches on and off for it, under Effort: whether it
    /// thinks, with its key (0.30), and with Claude Code whether it answers
    /// faster and works with many agents (0.51).
    pub switches: Vec<Switch>,
}

/// A switch of a chat: its option there, its name, whether it is on, and what
/// that means where the chat says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Switch {
    pub id: String,
    pub name: String,
    pub on: bool,
    pub about: Option<String>,
}

/// Those of the options of a chat, in this order.
const SWITCHES: [&str; 3] = ["thinking", "fast", "ultracode"];

impl Switch {
    /// The option `id` of `options` where it is one that may be turned.
    fn of(options: &[crate::chat::js::J], id: &str) -> Option<Switch> {
        let option = options.iter().find(|option| option.str("id") == Some(id) && !option.flag("locked"))?;
        let choice = |value: &str| option.arr("choices").iter().find(|choice| choice.str("id") == Some(value));
        let (on, _) = (choice("on")?, choice("off")?);
        Some(Switch { id: id.to_owned(), name: option.str("name")?.to_owned(), on: option.str("value") != Some("off"), about: on.str("about").map(str::to_owned) })
    }
}

/// What stands in where the chat's agent told no models (0.29): what a
/// start of it offers, as the picker of new work has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instead {
    /// Those are still asked of its computer.
    Asking,
    /// Those models.
    Start,
    /// A start of it knows none either.
    Nothing,
}

/// An option of a chat: the value that holds, whether it may be changed,
/// and what it may be.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offered {
    pub value: String,
    pub locked: bool,
    /// Its values: a model's with what the agent says of it.
    pub choices: Vec<Choice>,
}

/// The thinking key, as the menu shows it beside its switch: the chat's
/// own (⌥T, `talk::panels`), which this window takes.
const THINKING_KEY: &str = if cfg!(target_os = "macos") { "⌥T" } else { "Alt+T" };

/// The commands whose keys take the first models while the picker shows
/// them: a Terminal's by its number, ⌘1 to ⌘9.
pub const NUMBERED: [Command; 9] = [
    Command::Terminal1, Command::Terminal2, Command::Terminal3, Command::Terminal4, Command::Terminal5,
    Command::Terminal6, Command::Terminal7, Command::Terminal8, Command::LastTerminal,
];

/// The options of a chat, by their ids, in the order of its columns.
const HELD: [&str; 2] = ["model", "effort"];

impl Held {
    /// What the chat of `terminal` offers, from its state as the window
    /// reads it: none where it lets neither its model nor its effort be
    /// changed. Where Codex told no models (offline, or a fresh install),
    /// `start` stands in: the models a start of it offers on its computer,
    /// none while they are asked.
    pub fn of(terminal: u32, state: &crate::chat::js::J, agent: Option<Agent>, account: String, profile: Option<String>, start: Option<&[Model]>) -> Option<Self> {
        let mut options = HELD.map(|id| {
            let option = state.arr("options").iter().find(|option| option.str("id") == Some(id))?;
            let value = option.str("value").unwrap_or_default().to_owned();
            let choices = option
                .arr("choices")
                .iter()
                .filter_map(|choice| {
                    let (value, name) = (choice.str("id")?, choice.str("name")?);
                    let about = if id == "model" { choice.str("about").unwrap_or_default() } else { "" };
                    Some(Choice { name: name.to_owned(), about: about.to_owned(), value: value.to_owned(), holds: false })
                })
                .collect();
            let mut offered = Offered { value, locked: option.flag("locked"), choices };
            offered.hold();
            Some(offered)
        });
        let told_none = agent == Some(Agent::Codex) && options[0].as_ref().is_some_and(|model| !model.locked && model.choices.is_empty());
        let instead = told_none.then_some(match start {
            None => Instead::Asking,
            Some([]) => Instead::Nothing,
            Some(_) => Instead::Start,
        });
        if let (Some(Instead::Start), Some(start), Some(model)) = (instead, start, options[0].as_mut()) {
            model.choices = start.iter().map(|m| Choice { name: m.label.clone(), about: String::new(), value: m.id.clone(), holds: false }).collect();
            model.hold();
            let efforts = start.iter().find(|m| m.id == model.value).map(|m| m.efforts.clone()).unwrap_or_default();
            if options[1].as_ref().is_none_or(|effort| !effort.locked && effort.choices.is_empty()) && !efforts.is_empty() {
                let value = options[1].as_ref().map(|effort| effort.value.clone()).unwrap_or_default();
                let choices = efforts.iter().map(|level| Choice { name: effort_label_of(Agent::Codex.name(), level), about: String::new(), value: level.clone(), holds: false }).collect();
                let mut effort = Offered { value, locked: false, choices };
                effort.hold();
                options[1] = Some(effort);
            }
        }
        let open = options.iter().flatten().any(|option| !option.locked && !option.choices.is_empty());
        let switches: Vec<Switch> = SWITCHES.iter().filter_map(|id| Switch::of(state.arr("options"), id)).collect();
        (open || instead.is_some() || !switches.is_empty()).then_some(Self { terminal, agent, account, profile, options, instead, switches })
    }

    /// The line that says what stands in for the models its agent did not
    /// tell.
    fn instead_words(&self) -> Option<String> {
        let name = self.agent.map_or("Its agent", Agent::title);
        Some(match self.instead? {
            Instead::Asking => format!("{name} told no models: asking what a start offers…"),
            Instead::Start => format!("{name} told no models: these are what a start offers."),
            Instead::Nothing => format!("{name} told no models, and a start knows none either."),
        })
    }

    /// The values a column shows: of a locked option the one that holds
    /// alone.
    fn choices(&self, at: usize) -> Vec<Choice> {
        let Some(option) = &self.options[at] else { return vec![] };
        option.choices.iter().filter(|choice| !option.locked || choice.holds).cloned().collect()
    }
}

impl Offered {
    /// Ticks the value that holds.
    fn hold(&mut self) {
        for choice in &mut self.choices {
            choice.holds = choice.value == self.value;
        }
    }
}

/// A start of a profile that the window is asked for: the words its
/// computer is sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start {
    pub profile: String,
    pub title: String,
    pub argv: Vec<String>,
}

impl Start {
    /// The model and the effort chosen for it, as `start_words` takes them
    /// for `profile`: that one's own where none was.
    pub fn choice(&self, profile: &Profile) -> (String, String) {
        let said = |flag: &str| self.argv.iter().position(|word| word == flag).and_then(|at| self.argv.get(at + 1)).cloned();
        match said("--model") {
            Some(model) => (model, said("--effort").unwrap_or_default()),
            None => (profile.model.clone(), profile.effort.clone()),
        }
    }
}

/// What the user did with it.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    Close,
    /// Something else is chosen: all that is chosen now.
    Chosen(Chosen),
    /// One more agent gets the same task: this one, else the next that can
    /// start.
    Another(Option<Chosen>),
    /// A profile to open in a new tab of the workspace in front.
    Open(Start),
    /// Without a project: such a start, or none for a Terminal alone.
    Loose(Option<Start>),
    /// An agent of a computer of before profiles, as it always started.
    Agent(Agent),
    /// A Terminal, a resumed conversation, a browser.
    Command(Command),
    /// The Agents card, where accounts are set up: "Agents…".
    Agents,
    /// Its form that makes a profile, for the agent highlighted.
    AddAccount,
    /// The Agents page on the profile highlighted, the caret in its
    /// Arguments field: "Edit Profile…".
    Arguments,
    /// The profile starts with that model and effort from now, wherever a
    /// start names neither: the tick.
    Default { profile: String, model: String, effort: String },
    /// The chat's option of that id takes that value; and whether that
    /// was the last step, which closes it.
    Talk(String, String, bool),
    /// The Welcome page on its agents, where the computer has none:
    /// "Add an Agent…".
    SetUp,
}

/// What it chooses in place of a start, since 0.29: the fallback of a
/// profile, by its id; or the profile a chat its plan stopped goes on with
/// now, by the profile it ran in and the words it hands over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Setting {
    Fallback(String),
    Carry { from: String, words: String },
}

/// A row of the agent column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    /// A profile, by its place among the computer's.
    Account(usize),
    /// An agent of a computer of before profiles.
    Agent(Agent),
    /// The shell alone: a Terminal with no agent.
    Shell,
    Resume,
    Browser,
}

/// A row of what typing finds: a row of the agent column, or a model of an
/// account, by the account's place and the model's id.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Found {
    Row(Row),
    Model(usize, String),
}

/// Where the arrows put the keys past the last row of a column: on "Add
/// Another Agent" where one more can be, on "New Profile…" under the agent
/// column, and under "+" on "Agents…" after it;
/// or on the tick under the model and effort, and on "Edit Profile…" after
/// it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Door {
    Another,
    New,
    Agents,
    Default,
    Edit,
}

/// The column the arrows move in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Column {
    Agent,
    Model,
    Effort,
}

/// The model chosen last in a picker, told as that closes: the arrows go
/// through others on the way to it.
#[derive(Debug, Default)]
struct Took(Option<(Agent, String)>);

impl Drop for Took {
    fn drop(&mut self) {
        if let Some((agent, model)) = self.0.take() {
            models_used::took(agent, &model);
        }
    }
}

/// One value a column offers: what it says, what follows in the tertiary
/// colour, what it is, and whether it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub name: String,
    pub about: String,
    pub value: String,
    pub holds: bool,
}

/// The models a start of an agent can name: "Default", the agent's own
/// choice, first; then each its list has.
pub fn model_choices(models: &[Model], model: &str) -> Vec<Choice> {
    let default = Choice { name: "Default".into(), about: String::new(), value: String::new(), holds: model.is_empty() };
    std::iter::once(default).chain(models.iter().map(|m| Choice { name: m.label.clone(), about: String::new(), value: m.id.clone(), holds: m.id == model })).collect()
}

/// The efforts of the model chosen: "Default", the model's own, first,
/// except for Antigravity, which names a level of a model as a model of
/// its own, so that one of them is always said. None for "Default" or a
/// model it does not list.
pub fn effort_choices(models: &[Model], agent: Agent, model: &str, effort: &str) -> Vec<Choice> {
    let Some(model) = models.iter().find(|m| !model.is_empty() && m.id == model) else { return vec![] };
    let none = (agent != Agent::Antigravity || model.efforts.is_empty()).then(|| Choice { name: "Default".into(), about: String::new(), value: String::new(), holds: effort.is_empty() });
    none.into_iter().chain(model.efforts.iter().map(|level| Choice { name: effort_label_of(agent.name(), level), about: String::new(), value: level.clone(), holds: level == effort })).collect()
}

/// The effort that holds once another model is chosen: the one before
/// where the new model has it, else the model's own; for Antigravity the
/// model's own level, or its first.
pub fn effort_after(models: &[Model], agent: Agent, model: &str, effort: &str) -> String {
    match models.iter().find(|m| m.id == model) {
        None => String::new(),
        Some(m) if m.efforts.iter().any(|level| level == effort) => effort.to_owned(),
        Some(m) if agent == Agent::Antigravity => [&m.default].into_iter().chain(m.efforts.first()).find(|level| !level.is_empty()).cloned().unwrap_or_default(),
        Some(_) => String::new(),
    }
}

/// How a window of a plan is called in a meter: `5 h`, `Week`, or its
/// scope alone, `Opus`.
pub fn short_name(window: &crate::usage::Window) -> String {
    use crate::usage::Kind;
    match (window.kind, window.scope.as_str()) {
        (Kind::FiveHours, "") => "5 h".into(),
        (Kind::Week, "") => "Week".into(),
        (Kind::Month, "") => "Month".into(),
        (Kind::Other, "") => "Limit".into(),
        (Kind::FiveHours, scope) => format!("{scope} 5 h"),
        (_, scope) => scope.to_owned(),
    }
}

/// What an account's row says it has left.
#[derive(Clone, Debug, PartialEq)]
enum Left {
    /// A share of the window shown beside a start of it, from 0 to 100,
    /// and when it starts anew where its agent says: `18:44`.
    Share(f32, Tone, Option<String>),
    /// Words where there is no share: "Sign in", "Its own key".
    Words(&'static str),
    /// Asked, and not told yet: the ring's track.
    Asking,
    Nothing,
    /// Since 0.29: its plan is used up, until when where the agent says,
    /// and what starts in its place, where something does.
    UsedUp { until: Option<String>, then: Option<String> },
}

/// What a profile's plan has left, as its row shows it.
fn left_of(connection: &Connection, profile: &Profile) -> Left {
    left_by(connection.reading(&profile.id), connection.asking_usage(&profile.id), profile.agent)
}

/// What a row shows of the reading of a plan, `told` or none yet, and
/// whether it is being asked: a share by the window shown; "Sign in";
/// "Its own key" for an agent on a key of its own; the ring's track alone
/// while it is asked for the first time, or anew after it failed; else
/// nothing, where the agent tells no plan or the reading failed. Never
/// nothing while it is asked.
fn left_by(told: Option<Told>, asking: bool, agent: Agent) -> Left {
    match told {
        Some(told @ Told::Left(..)) => new_tab::shown_window(&told).map_or(Left::Nothing, |window| {
            let (left, tone) = new_tab::left_of(window);
            Left::Share(left, tone, window.resets.map(|at| crate::usage::when(at, new_tab::now(), new_tab::offset())))
        }),
        Some(Told::Problem(Problem::SignedOut)) => Left::Words("Sign in"),
        // Pi and OpenCode run on a key of their own, which tells no limits.
        Some(Told::Problem(Problem::Unsupported)) if matches!(agent, Agent::Pi | Agent::OpenCode) => Left::Words("Its own key"),
        _ if asking => Left::Asking,
        _ => Left::Nothing,
    }
}

/// Sizes, in points.
const FIND: f64 = 40.;
const ROW: f64 = 34.;
const OPTION: f64 = 32.;
const HEADING: f64 = 26.;
const FOOT: f64 = 40.;
const ARGUMENTS: f64 = 42.;
/// The row of the tick between the columns and that line.
const TICK: f64 = 34.;
const PAD: f64 = 6.;
const GAP: f64 = 1.;
const RULED: f64 = 11.;
const END: f64 = 32.;
const AGENT: f64 = 278.;
const EFFORT: f64 = 150.;
/// Under the composer the columns stand side by side from this width.
const SIDE: f64 = 600.;
const SLIM: f64 = 316.;
const WIDE: f64 = 682.;
const FIXED: f64 = 404.;
/// How high the columns of *fixed* are at the least.
const HELD_HIGH: f64 = 182.;
/// How high the fade is at an edge the list goes on past, in points.
const MORE: f64 = 36.;
/// The air between the card and the edges it keeps to.
const AIR: f64 = 8.;
/// How far under the top of the main area it stands where it hangs from no
/// button: past the strip.
const LOOSE_TOP: f64 = 56.;
/// A value with what is said of it under its name: the name's line with
/// the air above and under it, and each line said.
const OPTION_TWO: f64 = 31.;
const LINE: f64 = 15.;
/// The columns' least height under the composer, so that choosing another
/// account does not move the card.
const LEAST: f64 = 262.;
/// The fewest rows the model and effort columns keep room for.
const OPTIONS: usize = 4;

/// The pointer over a part.
fn pointer_of(part: Option<&Part>) -> Pointer {
    match part {
        Some(Part::Find) => Pointer::Text,
        Some(Part::Starts | Part::AnotherOff) | None => Pointer::Arrow,
        Some(_) => Pointer::Link,
    }
}

/// The words of the line that says what a profile starts with besides.
const STARTS: &str = "Starts with";
const EDIT: &str = "Edit Profile…";
/// After the rows of the agent column: a new profile's form, and under
/// "+" the Agents page.
const NEW: &str = "New Profile…";
/// Over it, where the task can go to several agents.
const ANOTHER: &str = "Add Another Agent";
const AGENTS: &str = "Agents…";
/// The button of the wide card under "+", which Return presses.
const OPEN: &str = "Open";
/// The way out where the computer has no agent: the Welcome page on them.
const ADD_ONE: &str = "Add an Agent…";

/// That line, laid out: its label; the profile's arguments, and whether
/// they are cut there; what follows them quietly, the variables or
/// "no extra arguments"; and whether a chat starts without the arguments.
struct StartsWith {
    label: Rect,
    own: String,
    own_rect: Rect,
    cut: bool,
    after: String,
    after_rect: Rect,
    chat: bool,
}

/// What a press finds.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    Find,
    Row(Row),
    /// The › of an account's row, which widens.
    Go(Row),
    Found(usize),
    Model(String),
    Effort(String),
    /// A switch of a chat that runs (0.30).
    Switch(usize),
    /// The tick that makes what is chosen the profile's own.
    Default,
    /// What the profile starts with besides, whose tip says all of it; and
    /// "Edit Profile…".
    Starts,
    Edit,
    /// "Add Another Agent", and where none can be added now.
    Another,
    AnotherOff,
    /// "New Profile…", and under "+" "Agents…" after it.
    Add,
    Agents,
    OpenAs(bool),
    Open,
    SetUp,
}

/// How long after its rows moved a press is still meant for what stood
/// there before.
const SETTLE: Duration = Duration::from_millis(350);

/// What the agent column holds, top to bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    Row(Row),
    Rule,
    /// What is said where the computer has no agent to start.
    Missing,
}

/// Where everything goes, in pixels.
#[derive(Debug, Default)]
struct Layout {
    card: Rect,
    head: Rect,
    field: Rect,
    /// The agent column, the model and the effort columns; one above the
    /// two others where the window is too narrow for them side by side.
    agent: Rect,
    model: Option<Rect>,
    effort: Option<Rect>,
    stacked: bool,
    rows: Vec<(Row, Rect)>,
    rules: Vec<Rect>,
    missing: Option<Rect>,
    /// "Add an Agent…" under it.
    set_up: Option<Rect>,
    another: Option<Rect>,
    add: Option<Rect>,
    models: Vec<(Choice, Rect)>,
    efforts: Vec<(Choice, Rect)>,
    /// The rows of the switches, under the efforts.
    switches: Vec<Rect>,
    /// The effort column holds the one "Default" that is sent, where the
    /// model chosen offers no efforts: nothing to press.
    efforts_fixed: bool,
    /// The tick's row, under both columns.
    tick: Option<Rect>,
    /// The line that says what the profile starts with, and its "Edit
    /// Profile…".
    starts: Option<Rect>,
    edit: Option<Rect>,
    /// Where no profile is lit: the right side as one pane, with nothing
    /// in it.
    pane: Option<Rect>,
    /// What typing found, in place of the columns, and how many rows of
    /// it there is room for.
    found: Vec<(usize, Rect)>,
    found_room: usize,
    note: Option<Rect>,
    foot: Rect,
    /// "Agents…", the last row of the list under "+".
    agents: Option<Rect>,
    /// "Open as" and its two sides, and Open.
    open_as: Option<[Rect; 2]>,
    open: Option<Rect>,
    /// Where it is too high for its place: the band the middle shows in,
    /// how far that is scrolled, and how far it can be.
    band: Option<Rect>,
    scrolled: i32,
    most: i32,
    /// Where what typing found shows, while it is typed.
    found_area: Rect,
}

impl Layout {
    /// Moves what stands between the head and the foot by `dy`.
    fn scroll_middle(&mut self, dy: i32) {
        let by = |r: &mut Rect| r.y += dy;
        for r in [&mut self.agent].into_iter().chain(self.model.as_mut()).chain(self.effort.as_mut()).chain(self.missing.as_mut()).chain(self.set_up.as_mut()).chain(self.another.as_mut()).chain(self.add.as_mut()).chain(self.agents.as_mut()) {
            by(r);
        }
        self.rows.iter_mut().for_each(|(_, r)| by(r));
        self.rules.iter_mut().for_each(by);
        self.models.iter_mut().chain(self.efforts.iter_mut()).for_each(|(_, r)| by(r));
        self.tick.iter_mut().chain(self.starts.as_mut()).chain(self.edit.as_mut()).chain(self.pane.as_mut()).for_each(by);
    }

    /// Whether a part of the middle is in sight whole.
    fn seen(&self, r: Rect) -> bool {
        self.band.is_none_or(|band| r.y >= band.y && r.y + r.height <= band.y + band.height)
    }

    /// Whether a point of the middle is in sight.
    fn shows(&self, x: f64, y: f64) -> bool {
        self.band.is_none_or(|band| band.contains(x, y))
    }
}

pub struct AgentPicker {
    pub connection: Connection,
    pub offers: Offers,
    pub use_: Use,
    /// What opened it.
    under: Rect,
    /// The highlighted row of the agent column, and what it starts with.
    at: Row,
    model: String,
    effort: String,
    /// The profile whose default was set here, and what it had before,
    /// which it has back once the tick is taken off; none where it has.
    ticked: Option<(String, Option<(String, String)>)>,
    column: Column,
    /// The models used last as it opened; and the one a person chose here,
    /// which is one of them once it closes.
    used: models_used::Used,
    took: Took,
    /// In *fixed*, the value the arrows show in the column they move in,
    /// until Return takes it: the chat is told nothing before.
    lit: Option<String>,
    find: TextField,
    /// What typing found, and the one Return takes.
    found: Vec<Found>,
    found_at: usize,
    /// The first of them in sight, and how much of a row the wheel has
    /// turned past it.
    found_top: usize,
    found_rest: f64,
    /// The door the keys are on, past the last row of their column.
    door: Option<Door>,
    /// The profile it opened on: "New Profile…" is for its agent.
    opened_on: Option<String>,
    /// The profile it was opened on where its computer had not listed it
    /// yet: its row is taken once it is listed, unless another was gone to.
    wanted: Option<String>,
    /// Agents open as chats, where they can be; and whether that was
    /// chosen here.
    chat: bool,
    form_chosen: bool,
    /// Opened to choose the agent that continues a chat (0.29): agents
    /// that have a chat alone, each as one.
    continues: bool,
    /// The agent and profile of the chat it continues (0.30): its own
    /// profile is left out, its agent's others come after every other.
    own: Option<(crate::agents::Agent, Option<String>)>,
    /// Opened for work without a project (0.55): it hangs from no button, and
    /// offers a Terminal and the profiles.
    loose: bool,
    hover: Option<Part>,
    /// The profiles as the computer tells them now: asked as it opens.
    asked: Option<mpsc::Receiver<Option<Vec<Profile>>>>,
    /// When what the computer told moved its rows last.
    moved: Option<Instant>,
    /// In *fixed*, the chat as the window last read it; and of its model
    /// and effort, what was chosen here and not told back by it yet, with
    /// the value it told before.
    held: RefCell<Option<Held>>,
    sent: RefCell<[Option<(String, String)>; 2]>,
    /// Each switch as it was pressed, and as the chat told it before: it
    /// holds the same way (0.30).
    switched: RefCell<Vec<(String, bool, bool)>>,
    /// The main area it keeps to, as the window last told it, and how far
    /// its middle is scrolled where it is too high for its place.
    within: Cell<Rect>,
    scroll: Cell<i32>,
    /// In *fixed*, its chat went from the front: it shows no more.
    gone: Cell<bool>,
    /// Since 0.29, in *choose* from a profile's form: the profile whose
    /// fallback is chosen, which it does not offer itself; a choice is
    /// taken with Return or a press, and Esc leaves it as it was.
    setting: Option<Setting>,
    /// Under the composer of new work: whether one more agent can be given
    /// the task, and whether it is one of several that is chosen.
    adds: Adds,
    several: bool,
}

impl std::fmt::Debug for AgentPicker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentPicker").field("use_", &self.use_).field("at", &self.at).field("model", &self.model).field("effort", &self.effort).finish_non_exhaustive()
    }
}

impl AgentPicker {
    /// Opens in *choose* under `under`, on what is chosen now; asks the
    /// computer for its profiles as they are now, their models and what
    /// their plans have left.
    pub fn choose(view: View, connection: Connection, offers: Offers, under: Rect, chosen: &Chosen) -> Self {
        let mut this = Self::new(connection, offers, Use::Choose, under);
        this.at = match &chosen.profile {
            None => Row::Shell,
            Some(id) => this.row_of(id).unwrap_or(Row::Shell),
        };
        (this.model, this.effort) = (chosen.model.clone(), chosen.effort.clone());
        this.opened_on = chosen.profile.clone();
        this.wanted = chosen.profile.clone().filter(|id| this.row_of(id).is_none());
        this.ask_profiles(view);
        this.ask(view);
        this
    }

    /// Opens in *choose* for the fallback of the profile `of`, under the
    /// control `under` of its form, on the fallback it has now: its
    /// profiles but that one, then "None".
    pub fn choose_fallback(view: View, connection: Connection, offers: Offers, under: Rect, of: &str, now: &str) -> Self {
        let mut this = Self::new(connection, offers, Use::Choose, under);
        this.setting = Some(Setting::Fallback(of.to_owned()));
        this.at = this.row_of(now).unwrap_or(Row::Shell);
        this.opened_on = Some(of.to_owned());
        this.ask_profiles(view);
        this.ask(view);
        this
    }

    /// The profile whose fallback it chooses, where it does.
    pub fn fallback_of(&self) -> Option<&str> {
        match &self.setting {
            Some(Setting::Fallback(of)) => Some(of),
            _ => None,
        }
    }

    /// Opens in *choose* for the profile a chat that ran in `from` goes on
    /// with now, given `words`: every profile but that one, and no shell.
    pub fn choose_carry(view: View, connection: Connection, offers: Offers, under: Rect, from: &str, words: String) -> Self {
        let mut this = Self::new(connection, offers, Use::Choose, under);
        this.setting = Some(Setting::Carry { from: from.to_owned(), words });
        this.at = this.accounts().first().copied().unwrap_or(Row::Shell);
        this.ask_profiles(view);
        this.ask(view);
        this
    }

    /// The words a chat hands over to the profile it chooses, where it
    /// chooses one to go on with.
    pub fn carried(&self) -> Option<&str> {
        match &self.setting {
            Some(Setting::Carry { words, .. }) => Some(words),
            _ => None,
        }
    }

    /// Opens in *open*, slim, under the "+" at `under`, on the account
    /// `on`, else the first; agents open as chats where `chat`.
    pub fn open(view: View, connection: Connection, offers: Offers, under: Rect, on: Option<&str>, chat: bool) -> Self {
        let mut this = Self::new(connection, offers, Use::Open { wide: false }, under);
        this.chat = chat;
        let first = this.accounts().first().copied().unwrap_or(Row::Shell);
        this.at = on.and_then(|id| this.row_of(id)).unwrap_or(first);
        this.opened_on = this.account(this.at).map(|profile| profile.id.clone());
        this.at_set_up();
        this.ask_profiles(view);
        this.ask(view);
        this
    }

    /// The same, to choose the agent that continues a chat: what has a
    /// chat alone, as a chat.
    pub fn continuing(mut self, own: Option<(crate::agents::Agent, Option<String>)>) -> Self {
        self.continues = true;
        self.own = own;
        self.chat = true;
        if !self.accounts().contains(&self.at) {
            self.at = self.accounts().first().copied().unwrap_or(Row::Shell);
        }
        self
    }

    /// The same for work without a project.
    pub fn without_project(mut self) -> Self {
        self.loose = true;
        self
    }

    pub fn loose(&self) -> bool {
        self.loose
    }

    /// What it hangs from: for work without a project a place of its own, in
    /// the middle of the main area near its top, as Search has it.
    fn hangs(&self, size: (usize, usize), scale: f64) -> Rect {
        if !self.loose {
            return self.under;
        }
        let px = |n: f64| (n * scale).round() as i32;
        let area = self.area(size);
        Rect { x: area.x + (area.width - px(SLIM)) / 2, y: area.y + px(LOOSE_TOP), width: px(SLIM), height: 0 }
    }

    /// Wide over `offers`, as tests of other parts draw it.
    #[cfg(test)]
    pub fn lab(connection: Connection, offers: Offers) -> Self {
        Self::new(connection, offers, Use::Open { wide: true }, Rect::default())
    }

    /// Whether agents open as chats, where that was chosen in it: how the
    /// next ones open too, once one started so.
    pub fn form_chosen(&self) -> Option<bool> {
        self.form_chosen.then_some(self.chat)
    }

    /// The button it stands under.
    pub fn under(&self) -> Rect {
        self.under
    }

    fn new(connection: Connection, offers: Offers, use_: Use, under: Rect) -> Self {
        Self {
            connection,
            offers,
            use_,
            under,
            at: Row::Shell,
            model: String::new(),
            effort: String::new(),
            ticked: None,
            column: Column::Agent,
            used: models_used::now(),
            took: Took::default(),
            lit: None,
            find: TextField::default(),
            found: vec![],
            found_at: 0,
            found_top: 0,
            found_rest: 0.,
            door: None,
            opened_on: None,
            wanted: None,
            chat: false,
            form_chosen: false,
            continues: false,
            own: None,
            loose: false,
            hover: None,
            asked: None,
            moved: None,
            held: RefCell::new(None),
            sent: RefCell::new([None, None]),
            switched: RefCell::default(),
            within: Cell::new(Rect::default()),
            scroll: Cell::new(0),
            gone: Cell::new(false),
            setting: None,
            adds: Adds::No,
            several: false,
        }
    }

    /// The page says whether one more agent can be given its task, and
    /// whether several have it: a Terminal only is nobody to give one to.
    pub fn adding(&mut self, adds: Adds, several: bool) {
        if self.use_ != Use::Choose || self.setting.is_some() {
            return;
        }
        (self.adds, self.several) = (adds, several);
        if self.adds != Adds::Yes && self.door == Some(Door::Another) {
            self.door = None;
        }
    }

    /// The main area of the window it opened in, which it keeps to.
    pub fn keep_within(&self, area: Rect) {
        self.within.set(area);
    }

    /// In *fixed*: its chat went from the front, and it with it, for good.
    pub fn go(&self) {
        self.gone.set(true);
    }

    pub fn gone(&self) -> bool {
        self.gone.get()
    }

    /// Opened under the "+", it hangs from it where the strip has it now:
    /// a tab's title that changes its width moves it.
    pub fn follow(&mut self, plus: Option<Rect>) {
        if let (Use::Open { .. }, Some(plus)) = (self.use_, plus.filter(|_| !self.loose)) {
            self.under = plus;
        }
    }

    /// Opens in *fixed* above the model chip `under` of a chat, with what
    /// the chat offers; asks what its account's plan has left.
    pub fn hold(view: View, connection: Connection, under: Rect, held: Held) -> Self {
        let mut this = Self::new(connection, Offers::default(), Use::Fixed, under);
        // Where its models are still asked, on them as they come.
        let model = held.options[0].as_ref().is_some_and(|option| !option.locked && (!option.choices.is_empty() || held.instead.is_some()));
        this.column = if model { Column::Model } else { Column::Effort };
        if let Some(profile) = &held.profile {
            this.connection.ask_usage(std::slice::from_ref(profile), &view.waker(), false);
        }
        *this.held.get_mut() = Some(held);
        this
    }

    /// The chat as the window reads it now: a value chosen here holds
    /// until the chat tells another than it told before.
    pub fn held_now(&self, mut fresh: Held) {
        for (at, sent) in self.sent.borrow_mut().iter_mut().enumerate() {
            let Some((value, was)) = sent.clone() else { continue };
            match &mut fresh.options[at] {
                Some(option) if option.value == was => {
                    option.value = value;
                    option.hold();
                }
                _ => *sent = None,
            }
        }
        self.switched.borrow_mut().retain(|(id, pressed, was)| match fresh.switches.iter_mut().find(|switch| switch.id == *id) {
            Some(switch) if switch.on == *was => {
                switch.on = *pressed;
                true
            }
            _ => false,
        });
        *self.held.borrow_mut() = Some(fresh);
    }

    /// What it says of the models that stand in for those the chat's
    /// agent did not tell, in *fixed*.
    fn held_instead_words(&self) -> Option<String> {
        self.held.borrow().as_ref()?.instead_words()
    }

    /// The chat it shows, in *fixed*.
    pub fn held_terminal(&self) -> Option<u32> {
        self.held.borrow().as_ref().map(|held| held.terminal)
    }

    /// The values of the chat's model or effort, in *fixed*.
    fn held_choices(&self, at: usize) -> Vec<Choice> {
        self.held.borrow().as_ref().map(|held| held.choices(at)).unwrap_or_default()
    }

    /// Whether the chat's effort can be chosen after its model.
    fn effort_open(&self) -> bool {
        self.held.borrow().as_ref().and_then(|held| held.options[1].as_ref()).is_some_and(|option| !option.locked && !option.choices.is_empty())
    }

    /// The chat's option at `at` takes `value`, shown at once as the chat
    /// will tell it back; `last` closes it.
    fn talk(&mut self, at: usize, value: String, last: bool) -> Outcome {
        let done = if last { Outcome::Close } else { Outcome::Stay };
        let Some(option) = self.held.get_mut().as_mut().and_then(|held| held.options[at].as_mut()).filter(|option| !option.locked) else { return Outcome::Stay };
        if option.value == value || !option.choices.iter().any(|choice| choice.value == value) {
            return done;
        }
        let sent = &mut self.sent.get_mut()[at];
        let was = sent.take().map_or_else(|| option.value.clone(), |(_, was)| was);
        *sent = Some((value.clone(), was));
        option.value.clone_from(&value);
        option.hold();
        if at == 0 && let Some(agent) = self.held.get_mut().as_ref().and_then(|held| held.agent) {
            self.took.0 = Some((agent, value.clone()));
        }
        Outcome::Talk(HELD[at].to_owned(), value, last)
    }

    /// What the plan of the chat's account has left, as its computer told.
    fn held_reading(&self) -> Option<Told> {
        let profile = self.held.borrow().as_ref()?.profile.clone()?;
        self.connection.reading(&profile)
    }

    /// Asks the computer for its profiles as they are now, where it has
    /// any: off the thread that draws, the answer waking the window.
    fn ask_profiles(&mut self, view: View) {
        if self.offers.profiles.is_none() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (route, waker) = (self.connection.clone(), view.waker());
        let asked = std::thread::Builder::new().name("profiles".into()).spawn(move || {
            let told = route.profiles(&[]).ok().and_then(|body| new_tab::profiles(&crate::json::parse(&body)?));
            if tx.send(told).is_ok() {
                waker.wake();
            }
        });
        self.asked = asked.ok().map(|_| rx);
    }

    /// Asks for what is not known yet: the models of its agents, and what
    /// each plan has left.
    fn ask(&self, view: View) {
        let Some(profiles) = &self.offers.profiles else { return };
        let mut agents: Vec<String> = profiles.iter().map(|profile| profile.agent.name().to_owned()).collect();
        agents.dedup();
        let waker = view.waker();
        self.connection.ask_models(&agents, &waker);
        self.connection.ask_usage(&profiles.iter().map(|profile| profile.id.clone()).collect::<Vec<_>>(), &waker, false);
    }

    /// What the computer offers now, from its list or its answer: the same
    /// account stays highlighted where it is still there. Profiles once
    /// told stay while it tells none.
    pub fn listed(&mut self, view: View, offers: Offers) {
        if self.take_listed(offers) {
            self.ask(view);
        }
    }

    /// Takes what the computer tells now: whether it has other profiles.
    /// Under "+" the profile highlighted starts as it is told now, unless
    /// another model or effort was chosen in it here, or its default set;
    /// under the composer what is chosen is the page's, and stays.
    fn take_listed(&mut self, mut offers: Offers) -> bool {
        if offers.profiles.is_none() {
            offers.profiles.clone_from(&self.offers.profiles);
        }
        if offers == self.offers {
            return false;
        }
        let ids = |offers: &Offers| offers.profiles.iter().flatten().map(|profile| profile.id.clone()).collect::<Vec<_>>();
        let new = ids(&offers) != ids(&self.offers);
        let held = self.id_of(self.at);
        let untouched = self.opens() && self.account(self.at).is_some_and(|profile| !self.ticked_here(profile) && set_up(profile) == (self.model.clone(), self.effort.clone()));
        let places = self.places();
        // What typing found and the keys stand on, by its profile: its
        // place in the list told now can be another.
        let lit = self.found.get(self.found_at).cloned().map(|found| {
            let row = match &found {
                Found::Row(row) => *row,
                Found::Model(at, _) => Row::Account(*at),
            };
            (self.id_of(row), row, found)
        });
        let (found, top) = (self.found.clone(), (self.found_top, self.found_rest));
        self.offers = offers;
        let mut moved = self.places() != places;
        self.at = match held {
            Some(id) => self.row_of(&id).unwrap_or(Row::Shell),
            None if self.rows().contains(&self.at) => self.at,
            None => Row::Shell,
        };
        if untouched {
            self.at_set_up();
        }
        // The profile it was opened on, listed only now: what is chosen of
        // it stays the page's.
        if let Some(row) = self.wanted.as_deref().and_then(|id| self.row_of(id)) {
            (self.at, self.wanted) = (row, None);
        }
        self.narrow_off_profiles();
        self.keep_column();
        if self.door == Some(Door::Default) && self.default_ticked().is_none() {
            self.door = None;
        }
        self.refind();
        if let Some((id, row, found)) = lit
            && let Some(row) = id.map_or(Some(row), |id| self.row_of(&id))
        {
            let now = match (found, row) {
                (Found::Model(_, model), Row::Account(at)) => Found::Model(at, model),
                _ => Found::Row(row),
            };
            self.found_at = self.found.iter().position(|found| *found == now).unwrap_or(0);
        }
        (self.found_top, self.found_rest) = top;
        moved |= self.found != found;
        if moved {
            self.moved = Some(Instant::now());
        }
        new
    }

    /// Takes the profiles once the computer told them, and finds again
    /// with the models that came since: whether anything came.
    pub fn poll(&mut self, view: View) -> bool {
        self.find_anew();
        let Some(asked) = &self.asked else { return false };
        match asked.try_recv() {
            Ok(told) => {
                self.asked = None;
                if told.is_some() {
                    self.listed(view, Offers { profiles: told, ..self.offers.clone() });
                }
                true
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.asked = None;
                false
            }
            Err(mpsc::TryRecvError::Empty) => false,
        }
    }

    fn opens(&self) -> bool {
        matches!(self.use_, Use::Open { .. })
    }

    /// Whether the model and effort columns show: where the computer has
    /// profiles, and under "+" once it is wide.
    fn columns(&self) -> bool {
        self.offers.profiles.is_some() && !matches!(self.use_, Use::Open { wide: false }) && self.setting.is_none()
    }

    /// Makes it wide or slim, under "+".
    fn widen(&mut self, wide: bool) {
        if self.opens() {
            self.use_ = Use::Open { wide };
            self.door = None;
        }
    }

    /// Wide under "+" is for a profile: on any other row it is slim again.
    fn narrow_off_profiles(&mut self) {
        if self.use_ == (Use::Open { wide: true }) && self.account(self.at).is_none() {
            self.widen(false);
        }
    }

    /// The accounts, in the computer's order, which never changes by use.
    fn accounts(&self) -> Vec<Row> {
        let chats = |agent: crate::agents::Agent| !self.continues || self.offers.chats.iter().any(|name| name == agent.chat_name());
        match &self.offers.profiles {
            // Never one hidden from pickers, nor, for a fallback, the
            // profile it is one of; one that continues a chat only where
            // its agent can hold a chat.
            Some(profiles) => {
                // Continuing, the chat's own profile is no choice, and
                // another agent comes before another account of its own.
                let own = self.own.as_ref().filter(|_| self.continues);
                let mut rows: Vec<(bool, Row)> = profiles
                    .iter()
                    .enumerate()
                    .filter(|(_, profile)| self.offered(profile) && chats(profile.agent))
                    .filter(|(_, profile)| own.and_then(|(_, id)| id.as_deref()) != Some(profile.id.as_str()))
                    .map(|(at, profile)| (own.is_some_and(|(agent, _)| *agent == profile.agent), Row::Account(at)))
                    .collect();
                rows.sort_by_key(|(same, _)| *same);
                rows.into_iter().map(|(_, row)| row).collect()
            }
            None => {
                let own = self.own.as_ref().filter(|_| self.continues).map(|(agent, _)| *agent);
                let mut rows: Vec<crate::agents::Agent> = self.offers.agents.iter().copied().filter(|&agent| chats(agent)).collect();
                rows.sort_by_key(|agent| Some(*agent) == own);
                rows.into_iter().map(Row::Agent).collect()
            }
        }
    }

    /// Whether what it offers is known: no list of profiles is still
    /// asked for.
    pub fn offers_listed(&self) -> bool {
        self.asked.is_none()
    }

    /// Whether it offers anything to continue with (0.30).
    pub fn has_choices(&self) -> bool {
        !self.accounts().is_empty()
    }

    /// Whose account a profile's row is, after its agent: its own name; of
    /// several of one agent, that without a name by who is signed in there.
    fn whose(&self, profile: &Profile) -> String {
        if profile.name.is_empty() && !profile.is_one_of_several(self.offers.profiles.as_deref().unwrap_or_default()) {
            return String::new();
        }
        super::text_field::visible(profile.whose(&self.connection.who(profile)))
    }

    /// What a profile's row says of its plan: used up, until when and what
    /// starts in its place, where it is; else what it has left.
    fn left(&self, profile: &Profile) -> Left {
        let now = new_tab::now();
        let reading = |id: &str| self.connection.reading(id);
        match self.connection.reading(&profile.id).as_ref().and_then(|told| new_tab::used_up(told, now)) {
            Some(until) => {
                let profiles = self.offers.profiles.as_deref().unwrap_or_default();
                let fall = new_tab::fallen(profiles, &profile.id, reading, now);
                let then = fall.and_then(|fall| profiles.iter().find(|to| to.id == fall.to)).map(|to| if to.agent == profile.agent { to.called().to_owned() } else { to.title.clone() });
                Left::UsedUp { until: until.map(|at| crate::usage::when(at, now, new_tab::offset())), then }
            }
            None => left_of(&self.connection, profile),
        }
    }

    /// Whether a profile has a row: not one hidden from pickers, nor, for
    /// a fallback, the profile it is one of, nor, under the composer of new
    /// work, one whose agent takes no words: that could not start it.
    fn offered(&self, profile: &Profile) -> bool {
        let from = match &self.setting {
            Some(Setting::Carry { from, .. }) => Some(from.as_str()),
            _ => self.fallback_of(),
        };
        let starts = self.use_ != Use::Choose || self.setting.is_some() || self.offers.works.as_ref().is_none_or(|works| works.iter().any(|name| name == profile.agent.name()));
        !profile.hidden && from != Some(profile.id.as_str()) && starts
    }

    /// The profiles as its computer told them last: it is asked as the
    /// picker opens.
    pub fn profiles(&self) -> Option<&[Profile]> {
        self.offers.profiles.as_deref()
    }

    /// What a new tab can be besides an agent, under "+".
    fn others(&self) -> Vec<Row> {
        if self.continues {
            return Vec::new();
        }
        if self.loose {
            return vec![Row::Shell];
        }
        [(Row::Shell, true), (Row::Resume, self.offers.resume), (Row::Browser, self.offers.browser)].into_iter().filter(|(_, offered)| *offered).map(|(row, _)| row).collect()
    }

    /// What the agent column holds: under the composer the accounts, then
    /// the shell alone; under "+" what else a tab can be, then the
    /// accounts.
    fn lines(&self) -> Vec<Line> {
        let accounts: Vec<Line> = self.accounts().into_iter().map(Line::Row).collect();
        let missing = self.missing().map(|_| Line::Missing);
        match self.use_ {
            Use::Choose if self.carried().is_some() || self.several => accounts.into_iter().chain(missing).collect(),
            Use::Choose => accounts.into_iter().chain(missing).chain([Line::Rule, Line::Row(Row::Shell)]).collect(),
            Use::Open { .. } => {
                let others = self.others();
                let rule = (!others.is_empty() && (!accounts.is_empty() || missing.is_some())).then_some(Line::Rule);
                others.into_iter().map(Line::Row).chain(rule).chain(accounts).chain(missing).collect()
            }
            Use::Fixed => vec![],
        }
    }

    /// Its rows have only just moved.
    fn settling(&self) -> bool {
        self.moved.is_some_and(|at| at.elapsed() < SETTLE)
    }

    /// What stands in each place of the agent column, by its name.
    fn places(&self) -> Vec<String> {
        let name = |line| match line {
            Line::Row(row) => self.id_of(row).unwrap_or_else(|| format!("{row:?}")),
            line => format!("{line:?}"),
        };
        self.lines().into_iter().map(name).collect()
    }

    fn rows(&self) -> Vec<Row> {
        self.lines()
            .into_iter()
            .filter_map(|line| match line {
                Line::Row(row) => Some(row),
                _ => None,
            })
            .collect()
    }

    /// What is said where the computer has no agent to start, as the
    /// Agents card names it.
    fn missing(&self) -> Option<String> {
        let place = match self.connection.name() {
            "local" if cfg!(target_os = "macos") => "this Mac",
            "local" => "this computer",
            name => name,
        };
        self.offers.profiles.as_ref().is_some_and(Vec::is_empty).then(|| format!("No agent was found on {place}"))
    }

    fn profile(&self, at: usize) -> Option<&Profile> {
        self.offers.profile(at)
    }

    /// The profile a row is, where it is one.
    fn account(&self, row: Row) -> Option<&Profile> {
        match row {
            Row::Account(at) => self.profile(at),
            _ => None,
        }
    }

    /// The agent a row starts.
    fn agent_of(&self, row: Row) -> Option<Agent> {
        match row {
            Row::Account(at) => self.profile(at).map(|profile| profile.agent),
            Row::Agent(agent) => Some(agent),
            _ => None,
        }
    }

    /// What a row is called by what is chosen: a profile's id, an agent's
    /// name for a computer of before profiles; none for the others.
    fn id_of(&self, row: Row) -> Option<String> {
        match row {
            Row::Account(at) => self.profile(at).map(|profile| profile.id.clone()),
            Row::Agent(agent) => Some(agent.name().to_owned()),
            _ => None,
        }
    }

    fn row_of(&self, id: &str) -> Option<Row> {
        match &self.offers.profiles {
            Some(profiles) => profiles.iter().position(|profile| profile.id == id && self.offered(profile)).map(Row::Account),
            None => self.offers.agents.iter().copied().find(|agent| agent.name() == id).map(Row::Agent),
        }
    }

    /// The models of an agent, once its computer told them.
    fn models(&self, agent: Agent) -> Option<Arc<Vec<Model>>> {
        self.connection.models(agent.name()).filter(|models| !models.is_empty())
    }

    /// The models of the account highlighted, and the efforts of its model.
    fn model_choices(&self) -> Vec<Choice> {
        if self.use_ == Use::Fixed {
            let agent = self.held.borrow().as_ref().and_then(|held| held.agent);
            let choices = self.held_choices(0);
            return match agent {
                Some(agent) => self.used.first(agent, choices),
                None => choices,
            };
        }
        let Some(profile) = self.account(self.at) else { return vec![] };
        self.models(profile.agent).map(|models| self.used.first(profile.agent, model_choices(&models, &self.model))).unwrap_or_default()
    }

    fn effort_choices(&self) -> Vec<Choice> {
        if self.use_ == Use::Fixed {
            return self.held_choices(1);
        }
        let Some(profile) = self.account(self.at) else { return vec![] };
        self.models(profile.agent).map(|models| effort_choices(&models, profile.agent, &self.model, &self.effort)).unwrap_or_default()
    }

    /// All that is chosen now.
    pub fn chosen(&self) -> Chosen {
        Chosen { profile: self.id_of(self.at), model: self.model.clone(), effort: self.effort.clone() }
    }

    /// Whether a profile starts with its arguments: a chat of Codex or
    /// Antigravity does not, of the agents that open as chats under "+".
    fn takes_arguments(&self, profile: &Profile) -> bool {
        !(self.opens() && self.as_chat(profile) && !crate::profiles::chat_takes_arguments(profile.agent))
    }

    /// Whether a profile opens as a chat from "+".
    fn as_chat(&self, profile: &Profile) -> bool {
        self.chat && self.offers.chats(profile.agent)
    }

    /// Highlights another row: an account starts as it is set up; under
    /// "+" any other row makes the picker slim.
    fn go_to(&mut self, row: Row) {
        self.wanted = None;
        if self.at == row {
            return;
        }
        self.at = row;
        self.at_set_up();
        if !matches!(row, Row::Account(_)) {
            self.column = Column::Agent;
        }
        self.narrow_off_profiles();
        self.keep_column();
    }

    /// The keys do not stay in a column that what is highlighted has
    /// nothing in: they go back to its models, or to the list. A chat's
    /// options are its own: there the arrows hold still.
    fn keep_column(&mut self) {
        if self.use_ != Use::Fixed && !self.columns_in_use().contains(&self.column) {
            self.column = if self.column == Column::Effort && !self.model_choices().is_empty() { Column::Model } else { Column::Agent };
        }
    }

    /// Under the composer, what the page says is chosen now: its profile
    /// was set up anew on its computer while the picker is open on it.
    pub fn follow_chosen(&mut self, chosen: &Chosen) {
        if self.use_ == Use::Choose && self.id_of(self.at) == chosen.profile {
            (self.model, self.effort) = (chosen.model.clone(), chosen.effort.clone());
            self.keep_column();
        }
    }

    /// The profile it opened on, whose agent "New Profile…" is for; none
    /// for the first agent.
    pub fn opened_on(&self) -> Option<String> {
        self.opened_on.clone()
    }

    /// With its columns, where no profile is lit (the shell alone, or a row
    /// after the list under the keys): its right side is one empty pane.
    fn bare(&self) -> bool {
        self.columns() && (matches!(self.door, Some(Door::New | Door::Another)) || self.account(self.at).is_none())
    }

    /// Whether the default of `profile` was set here.
    fn ticked_here(&self, profile: &Profile) -> bool {
        self.ticked.as_ref().is_some_and(|(id, _)| *id == profile.id)
    }

    /// Whether there is room for the tick under the model and effort: kept
    /// wherever their columns show, so that nothing moves as it comes.
    fn ticks(&self) -> bool {
        self.offers.defaults && self.columns()
    }

    /// Whether what is chosen is the profile's own: the tick, on or off.
    /// None where there is none: without a profile lit or its models told,
    /// and where neither the choice nor the profile names a model, which
    /// leaves nothing to make its default.
    fn default_ticked(&self) -> Option<bool> {
        let profile = self.account(self.at).filter(|_| self.ticks() && !self.bare())?;
        self.models(profile.agent)?;
        let own = set_up(profile);
        let named = !self.model.is_empty() || !own.0.is_empty() || self.ticked_here(profile);
        named.then(|| own == (self.model.clone(), self.effort.clone()))
    }

    /// A press on the tick: what is chosen is the profile's own from now.
    /// Taken off, the profile has back what it had before, or neither where
    /// that is the same.
    fn press_default(&mut self) -> Outcome {
        let (Some(on), Some(profile)) = (self.default_ticked(), self.account(self.at)) else { return Outcome::Stay };
        let (id, own) = (profile.id.clone(), set_up(profile));
        let before = self.ticked.take().filter(|(of, _)| *of == id).and_then(|(_, before)| before);
        let (model, effort) = if on {
            self.ticked = Some((id.clone(), None));
            before.filter(|before| *before != own).unwrap_or_default()
        } else {
            self.ticked = Some((id.clone(), Some(before.unwrap_or(own))));
            (self.model.clone(), self.effort.clone())
        };
        Outcome::Default { profile: id, model, effort }
    }

    /// The model and effort of the account highlighted, as it is set up.
    fn at_set_up(&mut self) {
        (self.model, self.effort) = self.account(self.at).map(set_up).unwrap_or_default();
    }

    fn set_model(&mut self, value: String) {
        let Some(profile) = self.account(self.at) else { return };
        let agent = profile.agent;
        let models = self.models(agent);
        self.effort = models.map(|models| effort_after(&models, agent, &value, &self.effort)).unwrap_or_default();
        self.took.0 = Some((agent, value.clone()));
        self.model = value;
    }

    /// What a row is called, and found by.
    fn name_of(&self, row: Row) -> String {
        match row {
            Row::Account(at) => self.profile(at).map(|profile| [profile.agent.title(), profile.name.as_str()].into_iter().filter(|said| !said.is_empty()).collect::<Vec<_>>().join(" ")).unwrap_or_default(),
            Row::Agent(agent) => agent.title().to_owned(),
            Row::Shell if self.fallback_of().is_some() => "None".to_owned(),
            Row::Shell if self.opens() => "Terminal".to_owned(),
            Row::Shell => "Terminal Only".to_owned(),
            Row::Resume => "Resume a Conversation…".to_owned(),
            Row::Browser => "Browser".to_owned(),
        }
    }

    /// What typing finds: the rows whose name has each word, as Search
    /// finds them, those it finds best first; then each model that has
    /// one, with its account.
    fn refind(&mut self) {
        let words: Vec<String> = fold(&self.find.value).split_whitespace().map(str::to_owned).collect();
        self.found.clear();
        (self.found_at, self.found_top, self.found_rest) = (0, 0, 0.);
        if words.is_empty() {
            return;
        }
        let graded = |name: &str, place: &str| words.iter().map(|word| score(word, &fold(name), &fold(place), "")).sum::<Option<usize>>();
        let mut rows: Vec<(usize, Found)> = self.rows().into_iter().filter_map(|row| Some((graded(&self.name_of(row), &self.id_of(row).unwrap_or_default())?, Found::Row(row)))).collect();
        let mut models = vec![];
        for (at, profile) in self.offers.profiles.iter().flatten().enumerate() {
            let Some(listed) = self.models(profile.agent).filter(|_| self.offered(profile) && self.setting.is_none()) else { continue };
            let account = self.name_of(Row::Account(at));
            for model in listed.iter() {
                // Its own name has one of the words at least: the account
                // alone finds the account.
                let named = words.iter().any(|word| score(word, &fold(&model.label), "", "").is_some());
                if let Some(grade) = graded(&model.label, &account).filter(|_| named) {
                    models.push((grade, Found::Model(at, model.id.clone())));
                }
            }
        }
        rows.sort_by_key(|(grade, _)| *grade);
        models.sort_by_key(|(grade, _)| *grade);
        self.found = rows.into_iter().chain(models).map(|(_, found)| found).collect();
    }

    /// Finds again what is typed, with what came since: the list stays
    /// where it is scrolled to and the same row lit, and a press just after
    /// its rows moved is none.
    fn find_anew(&mut self) {
        if !self.finding() {
            return;
        }
        let (before, at, top) = (std::mem::take(&mut self.found), self.found_at, (self.found_top, self.found_rest));
        self.refind();
        (self.found_top, self.found_rest) = top;
        if self.found == before {
            self.found_at = at;
            return;
        }
        self.found_at = before.get(at).and_then(|lit| self.found.iter().position(|found| found == lit)).unwrap_or(0);
        self.moved = Some(Instant::now());
    }

    fn finding(&self) -> bool {
        !self.find.value.trim().is_empty()
    }

    /// Takes what typing found: under the composer it is chosen, and the
    /// columns show again; under "+" it opens.
    fn take(&mut self, at: usize) -> Outcome {
        let Some(found) = self.found.get(at).cloned() else { return Outcome::Stay };
        match found {
            Found::Row(row) => self.go_to(row),
            Found::Model(account, model) => {
                self.go_to(Row::Account(account));
                self.set_model(model);
                self.column = Column::Model;
            }
        }
        self.find = TextField::default();
        self.refind();
        match self.use_ {
            Use::Choose => Outcome::Chosen(self.chosen()),
            Use::Open { .. } => self.open_at(),
            Use::Fixed => Outcome::Stay,
        }
    }

    /// Opens the row highlighted, with what the columns say.
    fn open_at(&mut self) -> Outcome {
        match self.at {
            Row::Shell if self.loose => Outcome::Loose(None),
            Row::Shell => Outcome::Command(Command::NewTerminal),
            Row::Resume => Outcome::Command(Command::ResumeConversation),
            Row::Browser => Outcome::Command(Command::BrowserTab),
            Row::Agent(agent) if self.loose => {
                let chat = self.chat && self.offers.chats(agent);
                let word = if chat { format!("chat:{}", agent.chat_name()) } else { agent.name().to_owned() };
                Outcome::Loose(Some(Start { profile: agent.name().to_owned(), title: agent.title().to_owned(), argv: vec![word] }))
            }
            Row::Agent(agent) => Outcome::Agent(agent),
            Row::Account(_) => self.start().map_or(Outcome::Stay, |start| self.opened(start)),
        }
    }

    /// Where a start goes: a tab of the workspace in front, or work without a
    /// project.
    fn opened(&self, start: Start) -> Outcome {
        if self.loose { Outcome::Loose(Some(start)) } else { Outcome::Open(start) }
    }

    /// The start of the account highlighted: as a chat where agents open
    /// so and it can be one; with the model and effort chosen. What else
    /// it starts with is the profile's own.
    fn start(&self) -> Option<Start> {
        let profile = self.account(self.at)?;
        let chat = self.as_chat(profile);
        Some(Start { profile: profile.id.clone(), title: profile.title.clone(), argv: start_words(profile, chat, &self.model, &self.effort) })
    }

    /// The start of an account as it is set up, as a press on its row
    /// opens it.
    fn start_set_up(&mut self, row: Row) -> Outcome {
        self.go_to(row);
        let Some(profile) = self.account(row) else { return Outcome::Stay };
        let chat = self.as_chat(profile);
        self.opened(Start { profile: profile.id.clone(), title: profile.title.clone(), argv: start_words(profile, chat, &profile.model, &profile.effort) })
    }

    /// The main area it keeps to: the window's whole before it is told.
    fn area(&self, size: (usize, usize)) -> Rect {
        let within = self.within.get();
        if within.width > 0 && within.height > 0 { within } else { Rect { x: 0, y: 0, width: size.0 as i32, height: size.1 as i32 } }
    }

    /// Where the card goes from top to bottom, `natural` high: its top, and
    /// how high it may be. On its side of what opened it, under the
    /// composer and "+", over the chip of a chat: whole where it fits
    /// there; else as high as there is room, its middle scrolling between
    /// its head and its foot, as long as `least` of it shows, four rows of
    /// its list. Else on the other side by the same two steps. Only then
    /// over the main area with eight points of air, as high as there is
    /// room for, its middle scrolling.
    fn place(&self, natural: i32, least: i32, size: (usize, usize), scale: f64) -> (i32, i32) {
        let px = |n: f64| (n * scale).round() as i32;
        let (high, air) = (size.1 as i32, px(AIR));
        // Under it six points down; over it six points up, eight over a chip.
        let from = self.hangs(size, scale);
        let under_top = from.y + from.height + px(6.);
        let over_bottom = from.y - px(if self.use_ == Use::Fixed { 8. } else { 6. });
        let under = (high - air - under_top, true);
        let over = (over_bottom - air, false);
        let sides = if self.use_ == Use::Fixed { [over, under] } else { [under, over] };
        for (room, below) in sides {
            let height = match room {
                room if natural <= room => natural,
                room if least <= room => room,
                _ => continue,
            };
            return (if below { under_top } else { over_bottom - height }, height);
        }
        let area = self.area(size);
        let top = (area.y + air).max(air);
        let bottom = (area.y + area.height - air).min(high - air);
        (top, natural.min((bottom - top).max(1)))
    }

    /// Lays everything out.
    fn lay_out(&self, size: (usize, usize), scale: f64) -> Layout {
        if self.use_ == Use::Fixed {
            return self.lay_out_held(size, scale);
        }
        let px = |n: f64| (n * scale).round() as i32;
        let wide = size.0 as i32;
        let margin = px(if wide < px(460.) { 8. } else { 12. });
        let columns = self.columns();
        let opens = self.opens();
        let room = (wide - 2 * margin).max(0);
        let area = self.area(size);
        let air = px(AIR);
        // Under the composer as wide as it is, the columns one above the
        // others where it is narrow; under "+" slim, or wide with them, as
        // narrow as the main area where that leaves the columns room.
        let (width, stacked) = match self.use_ {
            Use::Choose => {
                let width = self.under.width.max(px(SLIM)).min(room);
                (width, columns && width < px(SIDE))
            }
            _ => {
                let inside = area.width - 2 * air;
                let want = match columns {
                    true if inside >= px(SIDE) => px(WIDE).min(inside),
                    true => px(WIDE),
                    false => px(SLIM),
                };
                let stacked = columns && want > room;
                (if stacked { room.min(px(420.)) } else { want.min(room) }, stacked)
            }
        };
        // Flush with what opened it; under "+" inside the main area where
        // it fits there; inside the window always.
        // Under the line over a chat's field, flush with the right of its
        // Continue button, over the field.
        let x = if opens && width <= area.width - 2 * air {
            self.hangs(size, scale).x.min(area.x + area.width - air - width).max(area.x + air)
        } else if self.carried().is_some() {
            self.under.x + self.under.width - width
        } else {
            self.under.x
        };
        let x = x.min(wide - margin - width).max(margin);
        // How high each column is.
        let lines = self.lines();
        let heading = if columns && !opens { px(HEADING) } else { 0 };
        let tall = |line: &Line| match line {
            Line::Row(_) => px(ROW + GAP),
            // What is missing, and the way to it.
            Line::Missing => px(2. * ROW + GAP),
            Line::Rule => px(RULED),
        };
        let add = self.offers.profiles.is_some();
        let add = add && self.setting.is_none();
        // Under "+" "New Profile…" and "Agents…" follow the list after a
        // rule, rows of it; under the composer "New Profile…" stands at the
        // column's end.
        let doors = add && opens;
        let after = match (doors, add) {
            (true, _) => px(RULED) + 2 * px(ROW + GAP),
            (false, true) => px(END) + if self.adds == Adds::No { 0 } else { px(ROW + GAP) },
            (false, false) => 0,
        };
        let agent_high = px(PAD) + heading + lines.iter().map(tall).sum::<i32>() + after + px(PAD);
        // The foot: under "+" how agents open, where they can be chats, and
        // wide what the plan has left and Open; under the composer what the
        // plan has left. Under "+" with none of it, there is no foot.
        let open_as = opens && !self.continues && !self.offers.chats.is_empty();
        let foot_high = if opens && !open_as && !columns { 0 } else { px(FOOT) };
        let options = self.most_options().max(OPTIONS) as i32;
        // As high as the account with most values needs in one line each,
        // or as this one needs, with what it says of them under the names.
        let agent_wide = px(if opens { SLIM } else { AGENT });
        let model_wide = if stacked { width } else { width - agent_wide } - px(EFFORT);
        let need = |wide: i32, choices: Vec<Choice>| option_rows(Rect { x: 0, y: 0, width: wide, height: 0 }, choices, scale).last().map_or(0, |(_, r)| r.y + r.height) + px(PAD);
        let options_high = (px(PAD + HEADING) + px(OPTION + GAP) * options + px(PAD)).max(if columns { need(model_wide, self.model_choices()).max(need(px(EFFORT), self.effort_choices())) } else { 0 });
        let least = if opens { 0 } else { px(LEAST) };
        // Under the columns the tick, where there can be one, and what the
        // profile starts with besides.
        let tick_high = if self.ticks() { px(TICK) } else { 0 };
        let under_high = tick_high + px(ARGUMENTS);
        let middle = match (columns, stacked) {
            (false, _) => agent_high,
            (true, false) => agent_high.max(options_high + under_high).max(least),
            (true, true) => agent_high + options_high + under_high,
        };
        let natural = px(FIND) + middle + foot_high;
        // Four rows of its list in sight, with a rule among them where
        // there is one, under the head and over the foot.
        let four: i32 = lines
            .iter()
            .scan(0, |rows, line| {
                (*rows < 4).then(|| {
                    *rows += i32::from(matches!(line, Line::Row(_) | Line::Missing));
                    tall(line)
                })
            })
            .sum();
        let least = (px(FIND) + px(PAD) + heading + four + foot_high).min(natural);
        let (y, most) = self.place(natural, least, size, scale);
        // While a filter is typed, as high as what it found, its top where
        // it is.
        let found_high = px(2. * PAD) + px(ROW + GAP) * self.found.len().max(1) as i32 - px(GAP);
        let height = if self.finding() { (px(FIND) + found_high + foot_high).min(most) } else { most };
        let card = Rect { x, y, width, height };
        let head = Rect { height: px(FIND), ..card };
        let field = Rect { x: card.x + px(14. + 16. + 10.), width: card.width - px(14. + 16. + 10. + 14.), ..head };
        let top = head.y + head.height;
        let mut layout = Layout { card, head, field, stacked, ..Layout::default() };
        layout.agent = match (columns, stacked) {
            (true, false) => Rect { x: card.x, y: top, width: agent_wide, height: middle },
            (true, true) => Rect { x: card.x, y: top, width: card.width, height: agent_high },
            (false, _) => Rect { x: card.x, y: top, width: card.width, height: middle },
        };
        if columns {
            let (x, y, wide, high) = match stacked {
                false => (layout.agent.x + layout.agent.width, top, card.width - layout.agent.width, middle - under_high),
                true => (card.x, top + agent_high, card.width, options_high),
            };
            // Without a tick the columns go down to that line.
            let tick = self.default_ticked().map(|_| Rect { x, y: y + high, width: wide, height: tick_high });
            let high = if tick.is_some() { high } else { high + tick_high };
            let effort = Rect { x: x + wide - px(EFFORT), y, width: px(EFFORT), height: high };
            let model = Rect { x, y, width: effort.x - x, height: high };
            // What the profile starts with besides, and "Edit Profile…"
            // at its end, its words twelve points from it.
            let line = Rect { x, y: y + high + tick.map_or(0, |tick| tick.height), width: wide, height: px(ARGUMENTS) };
            if self.bare() {
                layout.pane = Some(Rect { x, y, width: wide, height: high + px(ARGUMENTS) });
            } else {
            (layout.tick, layout.starts) = (tick, Some(line));
            if self.account(self.at).is_some() {
                let words = px(Style::Message.wide(EDIT)) + 1;
                layout.edit = Some(Rect { x: line.x + line.width - px(12. + 6.) - words, y: line.y + (line.height - px(26.)) / 2, width: words + px(12.), height: px(26.) });
            }
            let fit = |column: Rect, choices| option_rows(column, choices, scale).into_iter().filter(|(_, r)| r.y + r.height <= column.y + column.height).collect();
            layout.models = fit(model, self.model_choices());
            layout.efforts = fit(effort, self.effort_choices());
            if layout.efforts.is_empty() && !layout.models.is_empty() {
                layout.efforts = fit(effort, vec![Choice { name: "Default".into(), about: String::new(), value: String::new(), holds: true }]);
                layout.efforts_fixed = true;
            }
            (layout.model, layout.effort) = (Some(model), Some(effort));
            }
        }
        let column = layout.agent;
        let row = |y: i32| Rect { x: column.x + px(PAD), y, width: column.width - px(2. * PAD), height: px(ROW) };
        let rule = |y: i32| Rect { x: column.x + px(PAD + 8.), y: y + px(5.), width: column.width - px(2. * (PAD + 8.)), height: px(0.5).max(1) };
        let mut y = column.y + px(PAD) + heading;
        for line in &lines {
            match line {
                Line::Row(at) => layout.rows.push((*at, row(y))),
                Line::Rule => layout.rules.push(rule(y)),
                Line::Missing => {
                    layout.missing = Some(row(y));
                    // Only where it starts an agent: not where it chooses a
                    // fallback, what a project starts with, or who goes on.
                    layout.set_up = (!self.continues && self.setting.is_none()).then(|| row(y + px(ROW)));
                }
            }
            y += tall(line);
        }
        if doors {
            layout.rules.push(rule(y));
            y += px(RULED);
            layout.add = Some(row(y));
            layout.agents = Some(row(y + px(ROW + GAP)));
        } else if add {
            let y = column.y + column.height - px(PAD + END);
            layout.add = Some(Rect { height: px(END), ..row(y) });
            layout.another = (self.adds != Adds::No).then(|| row(y - px(ROW + GAP)));
        }
        // What typing found takes the place of the columns.
        let area = Rect { x: card.x, y: top, width: card.width, height: card.height - px(FIND) - foot_high };
        layout.found_area = area;
        let fits = ((area.height - px(2. * PAD) + px(GAP)) / px(ROW + GAP)).max(1) as usize;
        layout.found_room = fits;
        layout.found = (self.found_top.min(self.found.len().saturating_sub(fits))..self.found.len()).take(fits).enumerate().map(|(n, at)| (at, Rect { x: area.x + px(PAD), y: area.y + px(PAD) + px(ROW + GAP) * n as i32, width: area.width - px(2. * PAD), height: px(ROW) })).collect();
        if self.finding() && self.found.is_empty() {
            layout.note = Some(Rect { x: area.x, y: area.y + px(PAD), width: area.width, height: px(ROW) });
        }
        let foot = Rect { y: card.y + card.height - foot_high, height: foot_high, ..card };
        layout.foot = foot;
        let button = |x: i32, width: i32| Rect { x, y: foot.y + (foot.height - px(26.)) / 2, width, height: px(26.) };
        if open_as {
            let x = foot.x + px(14.) + px(Style::Message.wide("Open as")) + px(10.);
            let side = |words: &str| px(Style::Message.wide(words) + 20.);
            let (chat, terminal) = (side("Chat"), side("Terminal"));
            let y = foot.y + (foot.height - px(28.)) / 2;
            layout.open_as = Some([Rect { x: x + px(2.), y: y + px(2.), width: chat, height: px(24.) }, Rect { x: x + px(2.) + chat, y: y + px(2.), width: terminal, height: px(24.) }]);
        }
        if columns && opens {
            let wide = super::look::keyed_wide(OPEN, false, super::look::RETURN_KEY, scale);
            layout.open = Some(button(foot.x + foot.width - px(14.) - wide, wide));
        }
        // Higher than its place: the middle scrolls, head and foot stay.
        if !self.finding() && height < natural {
            layout.most = natural - height;
            layout.scrolled = crate::between(self.scroll.get(), 0, layout.most);
            layout.scroll_middle(-layout.scrolled);
            layout.band = Some(area);
        }
        // Under the composer a pane has nothing under it: it goes down to
        // the card's end, with no foot.
        if self.use_ == Use::Choose && layout.band.is_none() && !self.finding()
            && let Some(pane) = &mut layout.pane
        {
            pane.height = card.y + card.height - pane.y;
            layout.foot = Rect { y: card.y + card.height, height: 0, ..card };
        }
        layout
    }

    /// *fixed*: a head that says whose chat it is, the model and effort
    /// columns, and the meters of its plan at the foot where it told them;
    /// its bottom 8 points over the chip, flush with its left edge.
    fn lay_out_held(&self, size: (usize, usize), scale: f64) -> Layout {
        let px = |n: f64| (n * scale).round() as i32;
        let wide = size.0 as i32;
        let margin = px(AIR);
        let (models, efforts) = (self.model_choices(), self.effort_choices());
        let effort_column = self.held.borrow().as_ref().is_some_and(|held| held.options[1].is_some());
        let width = px(FIXED).min((wide - 2 * margin).max(0));
        let x = self.under.x.min(wide - margin - width).max(margin);
        let effort_x = x + width - if effort_column { px(EFFORT) } else { 0 };
        // As high as the column that says most, four values at the least.
        let model = Rect { x, y: 0, width: effort_x - x, height: 0 };
        let effort = Rect { x: effort_x, y: 0, width: px(EFFORT), height: 0 };
        let need = |rows: Vec<(Choice, Rect)>| rows.last().map_or(0, |(_, r)| r.y + r.height) + px(PAD);
        let least = px(PAD + HEADING) + px(OPTION + GAP) * OPTIONS as i32 + px(PAD);
        let switches = self.held.borrow().as_ref().map_or(0, |held| held.switches.len());
        let under = if effort_column { need(option_rows(effort, efforts.clone(), scale)) } else { need(option_rows(model, models.clone(), scale)) };
        let switch_room = if switches > 0 { px((OPTION + GAP) * switches as f64 + GAP + 9.) } else { 0 };
        let middle = need(option_rows(model, models.clone(), scale)).max(if effort_column { need(option_rows(effort, efforts.clone(), scale)) } else { 0 }).max(under + switch_room).max(least).max(px(HELD_HIGH));
        let foot = if meters_of(self.held_reading().as_ref()) { px(FOOT) } else { 0 };
        let note = if self.held_instead_words().is_some() { px(ARGUMENTS) } else { 0 };
        let natural = px(FIND) + middle + note + foot;
        let least = (px(FIND) + px(PAD + HEADING) + px(OPTION + GAP) * 4 + note + foot).min(natural);
        let (y, height) = self.place(natural, least, size, scale);
        let card = Rect { x, y, width, height };
        let head = Rect { height: px(FIND), ..card };
        let top = head.y + head.height;
        let band = Rect { x, y: top, width, height: height - px(FIND) - note - foot };
        let most = natural - height;
        let scrolled = crate::between(self.scroll.get(), 0, most.max(0));
        let model = Rect { y: top - scrolled, height: middle, ..model };
        let effort = effort_column.then_some(Rect { y: top - scrolled, height: middle, ..effort });
        // Under the last effort, or the last model where it has none.
        let column = effort.unwrap_or(model);
        let first = column.y + under - px(PAD) + px(9.);
        let switches = (0..switches).map(|at| Rect { x: column.x + px(PAD), y: first + px((OPTION + GAP) * at as f64), width: column.width - px(2. * PAD), height: px(OPTION) }).collect();
        Layout {
            card,
            head,
            switches,
            agent: Rect { width: 0, ..model },
            models: option_rows(model, models, scale),
            efforts: effort.map(|effort| option_rows(effort, efforts, scale)).unwrap_or_default(),
            model: Some(model),
            effort,
            foot: Rect { y: card.y + card.height - foot, height: foot, ..card },
            note: (note > 0).then_some(Rect { y: card.y + card.height - foot - note, height: note, ..card }),
            band: (most > 0).then_some(band),
            scrolled,
            most: most.max(0),
            ..Layout::default()
        }
    }

    /// The most rows the model or effort column of any account takes.
    fn most_options(&self) -> usize {
        let mut most = 0;
        for profile in self.offers.profiles.iter().flatten() {
            let Some(models) = self.models(profile.agent) else { continue };
            let efforts = models.iter().map(|m| m.efforts.len() + 1).max().unwrap_or(0);
            most = most.max(models.len() + 1).max(efforts);
        }
        most.min(9)
    }

    /// What the tick says, as the one of where a project's work goes does.
    fn default_says(&self) -> String {
        self.account(self.at).map(|profile| format!("Make This the Default for {}", profile.called())).unwrap_or_default()
    }

    /// What the line under the model and effort says the profile
    /// highlighted starts with: where its arguments go, cut to there; and
    /// after them, or alone, how many variables, or "no extra arguments".
    fn starts_with(&self, layout: &Layout, scale: f64) -> Option<StartsWith> {
        let px = |n: f64| (n * scale).round() as i32;
        let (profile, line) = (self.account(self.at)?, layout.starts?);
        let label = Rect { x: line.x + px(16.), width: px(Style::Message.wide(STARTS)) + 1, ..line };
        let x = label.x + label.width + px(10.);
        let stop = layout.edit.map_or(line.x + line.width - px(12.), |edit| edit.x);
        let own = profile.arguments.trim().to_owned();
        let count = profile.environment.len();
        let mut more = match count {
            0 => String::new(),
            1 => "1 variable".to_owned(),
            n => format!("{n} variables"),
        };
        if own.is_empty() && more.is_empty() {
            more = "no extra arguments".to_owned();
        }
        let chat = !self.takes_arguments(profile);
        if chat && !own.is_empty() {
            more = [more.as_str(), "not in a chat"].into_iter().filter(|said| !said.is_empty()).collect::<Vec<_>>().join(" · ");
        }
        let after = if own.is_empty() || more.is_empty() { more.clone() } else { format!("· {more}") };
        let after_wide = if after.is_empty() { 0 } else { px(Style::Message.wide(&after)) + 1 };
        let gap = if own.is_empty() || after.is_empty() { 0 } else { px(6.) };
        let own_wide = if own.is_empty() { 0 } else { px(Style::Code.wide(&own)) + 1 };
        // Where both do not fit, the arguments keep half the room at the
        // least, and what follows is cut instead.
        let all = (stop - x).max(0);
        let room = (all - gap - after_wide).max(own_wide.min(all / 2));
        let own_rect = Rect { x, width: own_wide.min(room), ..line };
        let after_rect = Rect { x: own_rect.x + own_rect.width + gap, width: after_wide.min(stop - own_rect.x - own_rect.width - gap).max(0), ..line };
        Some(StartsWith { label, cut: own_wide > room, own, own_rect, after, after_rect, chat })
    }

    /// Where the › of a row is: under "+" while it is slim, at the end of
    /// each profile's row but the faint one of an account nobody is signed
    /// in to, whose end says so.
    fn go_rect(&self, row: Row, r: Rect, scale: f64) -> Option<Rect> {
        let shows = self.use_ == (Use::Open { wide: false }) && self.account(row).is_some_and(|profile| self.left(profile) != Left::Words("Sign in"));
        let px = |n: f64| (n * scale).round() as i32;
        shows.then(|| Rect { x: r.x + r.width - px(8. + 16.), width: px(16. + 8.), ..r })
    }

    fn part_at(&self, layout: &Layout, x: f64, y: f64, scale: f64) -> Option<Part> {
        if self.use_ == Use::Fixed {
            if !layout.shows(x, y) {
                return None;
            }
            if let Some((choice, _)) = layout.models.iter().find(|(_, r)| r.contains(x, y)) {
                return Some(Part::Model(choice.value.clone()));
            }
            if let Some(at) = layout.switches.iter().position(|r| r.contains(x, y)) {
                return Some(Part::Switch(at));
            }
            return layout.efforts.iter().find(|(_, r)| r.contains(x, y)).map(|(choice, _)| Part::Effort(choice.value.clone()));
        }
        if layout.head.contains(x, y) {
            return Some(Part::Find);
        }
        if let Some(side) = layout.open_as.and_then(|sides| sides.iter().position(|r| r.contains(x, y))) {
            return Some(Part::OpenAs(side == 0));
        }
        if layout.open.is_some_and(|r| r.contains(x, y)) {
            return Some(Part::Open);
        }
        if self.finding() {
            return layout.found.iter().find(|(_, r)| r.contains(x, y)).map(|&(at, _)| Part::Found(at));
        }
        if !layout.shows(x, y) {
            return None;
        }
        if let Some(&(row, r)) = layout.rows.iter().find(|(_, r)| r.contains(x, y)) {
            // The › is there to be pressed at the end of the row.
            let go = self.go_rect(row, r, scale).is_some() && x >= f64::from(r.x + r.width - (32. * scale) as i32);
            return Some(if go { Part::Go(row) } else { Part::Row(row) });
        }
        if let Some((choice, _)) = layout.models.iter().find(|(_, r)| r.contains(x, y)) {
            return Some(Part::Model(choice.value.clone()));
        }
        if let Some((choice, _)) = layout.efforts.iter().find(|(_, r)| r.contains(x, y)).filter(|_| !layout.efforts_fixed) {
            return Some(Part::Effort(choice.value.clone()));
        }
        if layout.another.is_some_and(|r| r.contains(x, y)) {
            return Some(if self.adds == Adds::Yes { Part::Another } else { Part::AnotherOff });
        }
        if layout.add.is_some_and(|r| r.contains(x, y)) {
            return Some(Part::Add);
        }
        if layout.agents.is_some_and(|r| r.contains(x, y)) {
            return Some(Part::Agents);
        }
        if layout.set_up.is_some_and(|r| r.contains(x, y)) {
            return Some(Part::SetUp);
        }
        if layout.edit.is_some_and(|r| r.contains(x, y)) {
            return Some(Part::Edit);
        }
        if layout.tick.is_some_and(|r| r.contains(x, y)) {
            return Some(Part::Default);
        }
        layout.starts.filter(|r| r.contains(x, y) && self.account(self.at).is_some()).map(|_| Part::Starts)
    }

    /// The pointer where it rests: a bar in the search, a hand on what a
    /// press does something with.
    pub fn pointer(&self, x: f64, y: f64, size: (usize, usize), scale: f64) -> Pointer {
        let layout = self.lay_out(size, scale);
        pointer_of(self.part_at(&layout, x, y, scale).as_ref())
    }

    /// What the tip says where the pointer rests: all the profile starts
    /// with besides, where the line says it short; where "Edit Profile…"
    /// leads.
    pub fn tip(&self, x: f64, y: f64, size: (usize, usize), scale: f64) -> Option<String> {
        if self.finding() {
            return None;
        }
        let layout = self.lay_out(size, scale);
        match self.part_at(&layout, x, y, scale)? {
            // What a switch is for, and what it costs.
            Part::Switch(at) => self.held.borrow().as_ref()?.switches.get(at)?.about.clone(),
            _ if self.use_ == Use::Fixed => None,
            Part::Edit => Some("Opens this profile in Agents".to_owned()),
            Part::Another => Some("It gets the same words, on a branch of its own. ⇧ with a press on an agent adds that one.".to_owned()),
            Part::AnotherOff => match &self.adds {
                Adds::Not(why) => Some(why.clone()),
                _ => None,
            },
            Part::Starts => {
                let profile = self.account(self.at)?;
                let own = profile.arguments.trim();
                let names = (!profile.environment.is_empty()).then(|| format!("Variables: {}", profile.environment.join(", ")));
                let chat = (!own.is_empty() && !self.takes_arguments(profile)).then(|| format!("A chat with {} takes no arguments: open it in a Terminal to use them.", profile.agent.title()));
                let said: Vec<String> = [(!own.is_empty()).then(|| own.to_owned()), names, chat].into_iter().flatten().collect();
                (!said.is_empty()).then(|| said.join("\n"))
            }
            _ => None,
        }
    }

    pub fn select_all(&mut self) {
        self.find.select_all();
    }

    /// The columns the arrows move between.
    fn columns_in_use(&self) -> Vec<Column> {
        if self.use_ == Use::Fixed {
            let open = |at: usize| self.held.borrow().as_ref().and_then(|held| held.options[at].as_ref()).is_some_and(|option| !option.locked && !option.choices.is_empty());
            return [(Column::Model, open(0)), (Column::Effort, open(1))].into_iter().filter(|(_, open)| *open).map(|(column, _)| column).collect();
        }
        let mut columns = vec![Column::Agent];
        if !self.model_choices().is_empty() {
            columns.push(Column::Model);
        }
        if !self.effort_choices().is_empty() {
            columns.push(Column::Effort);
        }
        columns
    }

    /// What a change of what is chosen tells: under the composer all that
    /// is chosen now; under "+" nothing until it opens.
    fn changed(&self) -> Outcome {
        match self.use_ {
            // A fallback is taken with Return or a press alone.
            Use::Choose if self.setting.is_some() => Outcome::Stay,
            Use::Choose => Outcome::Chosen(self.chosen()),
            Use::Open { .. } | Use::Fixed => Outcome::Stay,
        }
    }

    /// ← or → between the columns in use; nowhere where a chat told that
    /// none of its options is open any more.
    fn sideways(&mut self, by: isize) {
        let columns = self.columns_in_use();
        let at = columns.iter().position(|column| *column == self.column).unwrap_or(0) as isize;
        if let Some(&to) = columns.get(crate::between(at + by, 0, columns.len().max(1) as isize - 1) as usize) {
            self.column = to;
        }
    }

    /// Which value of its column the arrows are on: in *fixed* the one they
    /// show, as long as the chat offers it, else the one that holds.
    fn keys_on<'a>(&self, choices: impl IntoIterator<Item = &'a Choice>) -> Option<usize> {
        let mut holds = None;
        for (at, choice) in choices.into_iter().enumerate() {
            if self.lit.as_ref() == Some(&choice.value) {
                return Some(at);
            }
            if choice.holds {
                holds = Some(at);
            }
        }
        holds
    }

    /// ↑ or ↓ in the column that has the highlight: what it reaches is
    /// chosen at once; of a chat that runs it is only shown.
    fn step(&mut self, by: isize) -> Outcome {
        if self.use_ == Use::Fixed {
            let choices = self.held_choices(usize::from(self.column == Column::Effort));
            // On none, where the chat has one it does not offer: the first.
            let to = self.keys_on(&choices).map_or(0, |at| at.saturating_add_signed(by).min(choices.len() - 1));
            self.lit = choices.get(to).map(|choice| choice.value.clone());
            return Outcome::Stay;
        }
        // On a door, ↑ goes back to the last row of the column it is under,
        // from "Agents…" to "New Profile…", from that to "Add Another Agent"
        // where one can be added, and from "Edit Profile…" to
        // the tick; ↓ from "New Profile…" to "Agents…" and from the tick to
        // "Edit Profile…", where it has them.
        if let Some(door) = self.door {
            self.door = match door {
                Door::Another if by > 0 => Some(Door::New),
                Door::New if by < 0 && self.adds == Adds::Yes => Some(Door::Another),
                Door::New if by > 0 && self.opens() => Some(Door::Agents),
                Door::Agents if by < 0 => Some(Door::New),
                Door::Default if by > 0 => Some(Door::Edit),
                Door::Edit if by < 0 && self.default_ticked().is_some() => Some(Door::Default),
                _ if by < 0 => None,
                door => Some(door),
            };
            return Outcome::Stay;
        }
        match self.column {
            Column::Agent => {
                let rows = self.rows();
                let at = rows.iter().position(|row| *row == self.at).unwrap_or(0) as isize;
                // ↓ past the last row: "Add Another Agent" where one can be,
                // else "New Profile…", no profile; under "+" slim again.
                if by > 0 && at + 1 >= rows.len() as isize && self.offers.profiles.is_some() {
                    self.widen(false);
                    self.door = Some(if self.adds == Adds::Yes { Door::Another } else { Door::New });
                    return Outcome::Stay;
                }
                let Some(&to) = rows.get(crate::between(at + by, 0, rows.len().max(1) as isize - 1) as usize) else { return Outcome::Stay };
                self.go_to(to);
            }
            Column::Model | Column::Effort => {
                let choices = if self.column == Column::Model { self.model_choices() } else { self.effort_choices() };
                let at = choices.iter().position(|choice| choice.holds).unwrap_or(0) as isize;
                // ↓ past the last value: the tick, else "Edit Profile…".
                if by > 0 && at + 1 >= choices.len() as isize && self.columns() && self.account(self.at).is_some() {
                    self.door = Some(if self.default_ticked().is_some() { Door::Default } else { Door::Edit });
                    return Outcome::Stay;
                }
                let Some(choice) = choices.get(crate::between(at + by, 0, choices.len().max(1) as isize - 1) as usize) else { return Outcome::Stay };
                if self.column == Column::Model {
                    self.set_model(choice.value.clone());
                } else {
                    self.effort = choice.value.clone();
                }
            }
        }
        self.changed()
    }

    pub fn input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        view.request_frame();
        let layout = self.lay_out(size, scale);
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => {
                let outcome = self.key(view, key);
                // The row Return takes stays in sight, and so does what the
                // arrows are on.
                let room = layout.found_room.max(1);
                self.found_top = self.found_top.min(self.found_at).max((self.found_at + 1).saturating_sub(room));
                self.reveal(size, scale);
                outcome
            }
            Event::Scroll(scroll) if self.finding() => {
                if layout.card.contains(scroll.x, scroll.y) {
                    let by = if scroll.precise { scroll.dy / ((ROW + GAP) * scale) } else { scroll.dy };
                    let most = self.found.len().saturating_sub(layout.found_room) as f64;
                    let to = crate::between(self.found_top as f64 + self.found_rest - by, 0., most);
                    (self.found_top, self.found_rest) = (to.floor() as usize, to.fract());
                    self.hover = None;
                }
                Outcome::Stay
            }
            Event::Scroll(scroll) if layout.band.is_some() && layout.card.contains(scroll.x, scroll.y) => {
                let by = if scroll.precise { scroll.dy } else { scroll.dy * ROW * scale };
                self.scroll.set(crate::between((f64::from(layout.scrolled) - by).round(), 0., f64::from(layout.most)) as i32);
                self.hover = None;
                Outcome::Stay
            }
            Event::Text(_) | Event::Paste(_) | Event::Marked { .. } | Event::Copy if self.use_ == Use::Fixed => Outcome::Stay,
            Event::Text(words) | Event::Paste(words) => {
                let pasted = matches!(event, Event::Paste(_));
                self.find.clear_composing();
                if self.find.insert(words, pasted) {
                    self.door = None;
                    self.refind();
                }
                Outcome::Stay
            }
            Event::Marked { text, selected } => {
                self.find.composing.clone_from(text);
                self.find.composing_cursor = *selected;
                Outcome::Stay
            }
            Event::Copy => {
                if let Some(words) = self.find.selected_text() {
                    let _ = view.set_pasteboard_text(words);
                }
                Outcome::Stay
            }
            Event::Left => {
                self.hover = None;
                Outcome::Stay
            }
            Event::Mouse(mouse) => self.mouse(mouse, &layout, scale),
            _ => Outcome::Stay,
        }
    }

    /// Scrolls the middle, where it scrolls, so that what the keys are on
    /// is in sight whole, clear of the fade at an edge the list goes on
    /// past: the row highlighted, the value they are on in the column they
    /// move in, or the door.
    fn reveal(&self, size: (usize, usize), scale: f64) {
        let layout = self.lay_out(size, scale);
        let Some(band) = layout.band else { return };
        let on = |choices: &[(Choice, Rect)]| self.keys_on(choices.iter().map(|(choice, _)| choice)).map(|at| choices[at].1);
        let target = match (self.door, self.column) {
            (Some(Door::Another), _) => layout.another,
            (Some(Door::New), _) => layout.add,
            (Some(Door::Agents), _) => layout.agents,
            (Some(Door::Default), _) => layout.tick,
            (Some(Door::Edit), _) => layout.starts,
            (_, Column::Agent) => layout.rows.iter().find(|(row, _)| *row == self.at).map(|(_, r)| *r),
            (_, Column::Model) => on(&layout.models),
            (_, Column::Effort) => on(&layout.efforts),
        };
        let Some(r) = target else { return };
        let clear = Self::fade(band, scale).min((band.height - r.height).max(0) / 2);
        let (top, end) = (band.y + clear, band.y + band.height - clear);
        let by = if r.y < top {
            r.y - top
        } else if r.y + r.height > end {
            (r.y + r.height - end).min(r.y - top)
        } else {
            0
        };
        self.scroll.set(crate::between(layout.scrolled + by, 0, layout.most));
    }

    fn key(&mut self, view: View, key: &desktop::window::Key) -> Outcome {
        if self.use_ == Use::Fixed {
            return self.key_held(key);
        }
        if key.composing {
            if self.find.edit_key(view, key) {
                self.refind();
            }
            return Outcome::Stay;
        }
        let held = key.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
        const TAB: u16 = 0x30;
        const RETURN: u16 = 0x24;
        const ENTER: u16 = 0x4c;
        const ESCAPE: u16 = 0x35;
        const SPACE: u16 = 0x31;
        const LEFT: u16 = 0x7b;
        const RIGHT: u16 = 0x7c;
        const DOWN: u16 = 0x7d;
        const UP: u16 = 0x7e;
        let returned = matches!(key.code, RETURN | ENTER) && !key.repeat;
        if self.finding() {
            return match (key.code, held) {
                (UP | DOWN, 0) => {
                    let to = if key.code == UP { self.found_at.saturating_sub(1) } else { (self.found_at + 1).min(self.found.len().saturating_sub(1)) };
                    self.found_at = to;
                    Outcome::Stay
                }
                _ if returned && held == modifiers::SHIFT && self.adds != Adds::No => self.adds_one(&Part::Found(self.found_at)),
                _ if returned => self.take(self.found_at),
                (ESCAPE, _) if !key.repeat => {
                    self.find = TextField::default();
                    self.refind();
                    Outcome::Stay
                }
                _ => {
                    if self.find.edit_key(view, key) {
                        self.refind();
                    }
                    Outcome::Stay
                }
            };
        }
        match (key.code, held) {
            (UP, 0) => self.step(-1),
            (DOWN, 0) => self.step(1),
            // Return on a door goes through it; on the tick it presses it,
            // as Space does.
            _ if returned && self.door.is_some() => match self.door {
                Some(Door::Another) => Outcome::Another(None),
                Some(Door::New) => Outcome::AddAccount,
                Some(Door::Agents) => Outcome::Agents,
                Some(Door::Default) => self.press_default(),
                _ => Outcome::Arguments,
            },
            (SPACE, 0) if self.door == Some(Door::Default) => if key.repeat { Outcome::Stay } else { self.press_default() },
            (RIGHT | LEFT, 0) if self.door.is_some() => {
                self.door = None;
                Outcome::Stay
            }
            // → widens the slim picker of "+" onto the account's models.
            (RIGHT, 0) if self.use_ == (Use::Open { wide: false }) => {
                if self.account(self.at).is_some() {
                    self.widen(true);
                    self.column = if self.model_choices().is_empty() { Column::Agent } else { Column::Model };
                }
                Outcome::Stay
            }
            // ← from its models narrows it again.
            (LEFT, 0) if self.opens() && self.column == Column::Model => {
                self.widen(false);
                self.column = Column::Agent;
                Outcome::Stay
            }
            (RIGHT | LEFT, 0) => {
                self.sideways(if key.code == RIGHT { 1 } else { -1 });
                Outcome::Stay
            }
            // Nothing is typed but what is looked for.
            (TAB, _) => Outcome::Stay,
            _ if returned && self.opens() => self.open_at(),
            _ if returned && self.setting.is_some() => Outcome::Chosen(self.chosen()),
            (RETURN | ENTER | ESCAPE, _) if !key.repeat => Outcome::Close,
            // Held to clear what was typed, it stops at nothing.
            (0x33, _) => Outcome::Stay,
            _ => {
                if self.find.edit_key(view, key) {
                    self.door = None;
                    self.refind();
                }
                Outcome::Stay
            }
        }
    }

    /// ⌘1 to ⌘9: the model of that row is taken, as with a press on it. None
    /// where no models show, or fewer.
    pub fn number(&mut self, row: usize) -> Option<Outcome> {
        if !self.models_show() {
            return None;
        }
        let value = self.model_choices().get(row)?.value.clone();
        self.door = None;
        Some(self.press_model(value))
    }

    /// Whether the models stand on the card, with their numbers.
    pub fn models_show(&self) -> bool {
        !self.finding() && self.columns_in_use().contains(&Column::Model)
    }

    fn press_model(&mut self, value: String) -> Outcome {
        self.column = Column::Model;
        if self.use_ == Use::Fixed {
            // The first step, where an effort is chosen after it.
            self.lit = None;
            let last = !self.effort_open();
            return self.talk(0, value, last);
        }
        self.set_model(value);
        self.changed()
    }

    /// The keys of *fixed*: ↑ ↓ show another value in the column that has
    /// the highlight, Return takes the one shown and closes, → ← go between
    /// the columns and leave it, and so does Esc, which closes.
    fn key_held(&mut self, key: &desktop::window::Key) -> Outcome {
        const RETURN: u16 = 0x24;
        const ENTER: u16 = 0x4c;
        const ESCAPE: u16 = 0x35;
        const LEFT: u16 = 0x7b;
        const RIGHT: u16 = 0x7c;
        const DOWN: u16 = 0x7d;
        const UP: u16 = 0x7e;
        let held = key.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
        match (key.code, held) {
            (UP, 0) => self.step(-1),
            (DOWN, 0) => self.step(1),
            (LEFT | RIGHT, 0) => {
                let columns = self.columns_in_use();
                if let Some(&to) = columns.get(usize::from(key.code == RIGHT)).filter(|to| columns.len() > 1 && **to != self.column) {
                    self.column = to;
                    self.lit = None;
                }
                Outcome::Stay
            }
            (RETURN | ENTER, _) if !key.repeat => match self.lit.take().map(|value| self.talk(usize::from(self.column == Column::Effort), value, true)) {
                Some(told @ Outcome::Talk(..)) => told,
                // None shown, or one the chat has or no longer offers.
                _ => Outcome::Close,
            },
            (ESCAPE, _) if !key.repeat => Outcome::Close,
            _ => Outcome::Stay,
        }
    }

    fn mouse(&mut self, mouse: &desktop::window::Mouse, layout: &Layout, scale: f64) -> Outcome {
        let part = self.part_at(layout, mouse.x, mouse.y, scale);
        match mouse.kind {
            MouseKind::Moved => {
                window::set_pointer(pointer_of(part.as_ref()));
                self.hover = part;
                Outcome::Stay
            }
            MouseKind::Down if !layout.card.contains(mouse.x, mouse.y) => Outcome::Close,
            // The rows have only just moved: it was meant for another.
            MouseKind::Down if self.settling() => Outcome::Stay,
            // A right press on an account under "+" widens it, as its › does;
            // anywhere else it chooses nothing.
            MouseKind::Down if mouse.second() => match part {
                Some(Part::Row(row) | Part::Go(row)) if self.opens() && matches!(row, Row::Account(_)) => self.widen_on(row),
                _ => Outcome::Stay,
            },
            // ⇧ with a press gives the task to that one too.
            MouseKind::Down if mouse.button == 0 && mouse.modifiers & modifiers::SHIFT != 0 && self.adds != Adds::No && matches!(part, Some(Part::Row(_) | Part::Found(_) | Part::Model(_) | Part::Effort(_))) => part.map_or(Outcome::Stay, |part| self.adds_one(&part)),
            // In *fixed* a model is the first step, an effort the last.
            MouseKind::Down if mouse.button == 0 && self.use_ == Use::Fixed => match part {
                Some(Part::Model(value)) => self.press_model(value),
                Some(Part::Effort(value)) => {
                    self.column = Column::Effort;
                    self.lit = None;
                    self.talk(1, value, true)
                }
                // On or off at once; the menu stays.
                Some(Part::Switch(at)) => match self.held.get_mut().as_mut().and_then(|held| held.switches.get_mut(at)) {
                    Some(switch) => {
                        let sent = self.switched.get_mut();
                        let was = sent.iter().find(|(id, ..)| *id == switch.id).map_or(switch.on, |(.., was)| *was);
                        switch.on = !switch.on;
                        sent.retain(|(id, ..)| *id != switch.id);
                        sent.push((switch.id.clone(), switch.on, was));
                        Outcome::Talk(switch.id.clone(), if switch.on { "on" } else { "off" }.to_owned(), false)
                    }
                    None => Outcome::Stay,
                },
                _ => Outcome::Stay,
            },
            MouseKind::Down if mouse.button == 0 => {
                self.door = None;
                match part {
                    Some(Part::Default) => self.press_default(),
                    Some(Part::Find) => {
                        self.find.pointer_in(Style::Cell, mouse, layout.field, scale);
                        Outcome::Stay
                    }
                    Some(Part::Edit) => Outcome::Arguments,
                    Some(Part::Starts) => Outcome::Stay,
                    Some(Part::Found(at)) => self.take(at),
                    Some(Part::Go(row)) => self.widen_on(row),
                    Some(Part::Row(row)) => self.press_row(row),
                    Some(Part::Model(value)) => self.press_model(value),
                    Some(Part::Effort(value)) => {
                        self.effort = value;
                        self.column = Column::Effort;
                        self.changed()
                    }
                    Some(Part::Another) => Outcome::Another(None),
                    Some(Part::AnotherOff) => Outcome::Stay,
                    Some(Part::Add) => Outcome::AddAccount,
                    Some(Part::Agents) => Outcome::Agents,
                    Some(Part::SetUp) => Outcome::SetUp,
                    Some(Part::OpenAs(chat)) => {
                        (self.chat, self.form_chosen) = (chat, true);
                        Outcome::Stay
                    }
                    Some(Part::Open) => self.open_at(),
                    Some(Part::Switch(_)) | None => Outcome::Stay,
                }
            }
            MouseKind::Dragged | MouseKind::Up => {
                self.find.pointer_in(Style::Cell, mouse, layout.field, scale);
                Outcome::Stay
            }
            _ => Outcome::Stay,
        }
    }

    /// One more agent, as this part of it says: nothing where none can be
    /// added, or the part is no agent.
    fn adds_one(&self, part: &Part) -> Outcome {
        self.another_of(part).filter(|_| self.adds == Adds::Yes).map_or(Outcome::Stay, |chosen| Outcome::Another(Some(chosen)))
    }

    /// What a part would start: a profile as it is set up, or with that model
    /// or effort.
    fn another_of(&self, part: &Part) -> Option<Chosen> {
        let with = |profile: &Profile, model: String, effort: String| Chosen { profile: Some(profile.id.clone()), model, effort };
        let with_model = |profile: &Profile, model: &str, effort: &str| {
            let effort = self.models(profile.agent).map(|models| effort_after(&models, profile.agent, model, effort)).unwrap_or_default();
            with(profile, model.to_owned(), effort)
        };
        match part {
            Part::Row(row) => self.account(*row).map(|profile| {
                let (model, effort) = set_up(profile);
                with(profile, model, effort)
            }),
            Part::Found(at) => match self.found.get(*at)? {
                Found::Row(row) => self.another_of(&Part::Row(*row)),
                Found::Model(at, model) => self.profile(*at).map(|profile| with_model(profile, model, &profile.effort)),
            },
            Part::Model(model) => self.account(self.at).map(|profile| with_model(profile, model, &self.effort)),
            Part::Effort(effort) => self.account(self.at).map(|profile| with(profile, self.model.clone(), effort.clone())),
            _ => None,
        }
    }

    /// A press on a row: under the composer it is chosen; under "+" what
    /// else a tab can be opens, and so does an account as it starts while
    /// it is slim; wide, an account is chosen.
    fn press_row(&mut self, row: Row) -> Outcome {
        match (self.use_, row) {
            (Use::Choose, _) => {
                self.go_to(row);
                self.column = Column::Agent;
                Outcome::Chosen(self.chosen())
            }
            (Use::Open { wide: false }, Row::Account(_)) => self.start_set_up(row),
            (Use::Open { wide: true }, Row::Account(_)) => {
                self.go_to(row);
                self.column = Column::Agent;
                Outcome::Stay
            }
            (Use::Open { .. }, _) => {
                self.go_to(row);
                self.open_at()
            }
            (Use::Fixed, _) => Outcome::Stay,
        }
    }

    /// Widens it on an account, without opening it.
    fn widen_on(&mut self, row: Row) -> Outcome {
        self.go_to(row);
        self.widen(true);
        self.column = Column::Agent;
        Outcome::Stay
    }

    pub fn draw(&self, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let layout = self.lay_out(size, scale);
        let c = &theme.chrome;
        frame(layout.card, scale, theme, marks);
        let mut p = Paint { marks, scale };
        if self.use_ == Use::Fixed {
            self.draw_held(&mut p, theme, &layout);
            return None;
        }
        let rule = p.px(0.5).max(1);
        // The head: what is looked for.
        p.sized(Rect { x: layout.card.x + p.px(14.), width: p.px(16.), ..layout.head }, Icon::Search, 16., c.tertiary);
        if self.find.value.is_empty() && self.find.composing.is_empty() {
            let says = if self.continues { "Continue with…" } else if self.loose { "Open without a project…" } else { "Search agents and models" };
            p.text(layout.field, says, Style::Cell, Align::Start, c.tertiary);
        }
        let caret = self.find.paint_in(Style::Cell, &mut p, theme, layout.field, true, "");
        p.fill(Rect { y: layout.head.y + layout.head.height - rule, height: rule, ..layout.head }, 0., c.rule);
        if self.finding() {
            self.draw_found(&mut p, theme, &layout);
        } else {
            if let Some(band) = layout.band {
                p.marks.push(Mark::Clip(Some(band)));
            }
            self.draw_columns(&mut p, theme, &layout);
            if layout.band.is_some() {
                p.marks.push(Mark::Clip(None));
            }
        }
        draw_more(&mut p, theme, &self.more(&layout, scale));
        if layout.foot.height > 0 {
            p.fill(Rect { height: rule, ..layout.foot }, 0., c.rule);
            self.draw_foot(&mut p, theme, &layout);
        }
        caret
    }

    /// How high the fade is at an edge a list in `area` goes on past.
    fn fade(area: Rect, scale: f64) -> i32 {
        ((MORE * scale).round() as i32).min(area.height / 3)
    }

    /// The edges the list goes on past: the top once it is scrolled, the
    /// bottom while more is under it; what typing found as well.
    fn more(&self, layout: &Layout, scale: f64) -> Vec<(&'static str, Rect)> {
        let (area, above, below) = if self.finding() {
            let (first, last) = (layout.found.first().map_or(0, |(at, _)| *at), layout.found.last().map_or(0, |(at, _)| at + 1));
            (layout.found_area, first > 0, last < self.found.len())
        } else if let Some(band) = layout.band {
            (band, layout.scrolled > 0, layout.scrolled < layout.most)
        } else {
            return vec![];
        };
        let high = Self::fade(area, scale);
        let mut edges = Vec::new();
        if above {
            edges.push(("above", Rect { height: high, ..area }));
        }
        if below {
            edges.push(("below", Rect { y: area.y + area.height - high, height: high, ..area }));
        }
        edges
    }

    fn draw_columns(&self, p: &mut Paint<'_, '_>, theme: &Theme, layout: &Layout) {
        let c = &theme.chrome;
        let rule = p.px(0.5).max(1);
        let heading = |p: &mut Paint<'_, '_>, column: Rect, words: &str| {
            let r = Rect { x: column.x + p.px(PAD + 10.), y: column.y + p.px(PAD), width: column.width - p.px(2. * (PAD + 10.)), height: p.px(HEADING) };
            // A column's label as it is written, in the secondary ink:
            // nothing is in capitals but a key cap.
            p.text(r, words, Style::Caption, Align::Start, c.secondary);
        };
        if self.columns() && !self.opens() {
            heading(p, layout.agent, "Agent");
        }
        for &(row, r) in &layout.rows {
            // On a row after the list the keys are there alone: the
            // row chosen is said by what opened the picker.
            let lit = if self.at == row && !matches!(self.door, Some(Door::Another | Door::New | Door::Agents)) {
                Lit::Highlight
            } else if matches!(&self.hover, Some(Part::Row(at) | Part::Go(at)) if *at == row) {
                Lit::Hover
            } else {
                Lit::None
            };
            self.draw_row(p, theme, r, row, lit);
        }
        for r in &layout.rules {
            p.fill(Rect { height: rule, ..*r }, 0., c.rule);
        }
        if let (Some(r), Some(missing)) = (layout.missing, self.missing()) {
            p.text(Rect { x: r.x + p.px(10.), width: r.width - p.px(20.), ..r }, &missing, Style::Quiet, Align::Start, c.secondary);
        }
        if let Some(r) = layout.set_up {
            let lit = self.hover == Some(Part::SetUp);
            if lit {
                p.fill(r, 8., c.hover);
            }
            p.text(Rect { x: r.x + p.px(10.), width: r.width - p.px(20.), ..r }, ADD_ONE, Style::Quiet, Align::Start, theme.accent());
        }
        if let Some(r) = layout.another {
            let off = self.adds != Adds::Yes;
            draw_door(p, theme, r, Icon::Agent, ANOTHER, Lit::of(self.door == Some(Door::Another), self.hover == Some(Part::Another)), off);
        }
        for (r, part, door, icon, words) in [(layout.add, Part::Add, Door::New, Icon::Plus, NEW), (layout.agents, Part::Agents, Door::Agents, Icon::Settings, AGENTS)] {
            if let Some(r) = r {
                draw_door(p, theme, r, icon, words, Lit::of(self.door == Some(door), self.hover == Some(part)), false);
            }
        }
        // No profile lit: one pane, with nothing in it.
        if let Some(pane) = layout.pane {
            match layout.stacked {
                false => p.fill(Rect { x: pane.x, y: layout.agent.y, width: rule, height: (pane.y + pane.height).max(layout.agent.y + layout.agent.height) - layout.agent.y }, 0., c.rule),
                true => p.fill(Rect { x: pane.x, y: pane.y, width: pane.width, height: rule }, 0., c.rule),
            }
            return;
        }
        let (Some(model), Some(effort), Some(line)) = (layout.model, layout.effort, layout.starts) else { return };
        // The rules between the columns: the agent column's goes down the
        // whole of it, the effort's down to the line of what it starts
        // with.
        match layout.stacked {
            false => p.fill(Rect { x: model.x, y: layout.agent.y, width: rule, height: layout.agent.height }, 0., c.rule),
            true => p.fill(Rect { x: model.x, y: model.y, width: layout.card.width, height: rule }, 0., c.rule),
        }
        p.fill(Rect { x: effort.x, y: effort.y, width: rule, height: effort.height }, 0., c.rule);
        for under in layout.tick.iter().chain([&line]) {
            p.fill(Rect { height: rule, ..*under }, 0., c.rule);
        }
        if let (Some(r), Some(on)) = (layout.tick, self.default_ticked()) {
            let side = p.px(super::theme::scale::CHECK);
            let square = Rect { x: r.x + p.px(16.), y: r.y + (r.height - side) / 2, width: side, height: side };
            super::look::check(p, square, on, super::look::State::hover(self.hover == Some(Part::Default)).focused(self.door == Some(Door::Default)), theme);
            let x = square.x + side + p.px(8.);
            p.text(Rect { x, width: r.x + r.width - p.px(12.) - x, ..r }, &self.default_says(), Style::Entry, Align::Start, c.secondary);
        }
        if self.account(self.at).is_some() {
            heading(p, model, "Model");
            if !layout.efforts.is_empty() || !layout.models.is_empty() {
                heading(p, effort, "Effort");
            }
        }
        for (choices, column) in [(&layout.models, Column::Model), (&layout.efforts, Column::Effort)] {
            for (at, (choice, r)) in choices.iter().enumerate() {
                let part = if column == Column::Model { Part::Model(choice.value.clone()) } else { Part::Effort(choice.value.clone()) };
                let fixed = column == Column::Effort && layout.efforts_fixed;
                draw_option(p, theme, *r, choice, &key_of_row(column, at), choice.holds && self.column == column && self.door.is_none() && !fixed, self.hover.as_ref() == Some(&part) && !fixed);
            }
        }
        // What the profile starts with besides: its arguments as they are
        // set, which a chat other than Claude Code's goes without; then
        // quietly how many variables, or that there is nothing.
        let Some(starts) = self.starts_with(layout, p.scale) else { return };
        p.text(starts.label, STARTS, Style::Message, Align::Start, c.secondary);
        if !starts.own.is_empty() {
            p.text(starts.own_rect, &starts.own, Style::Code, Align::Start, if starts.chat { c.tertiary } else { c.label });
        }
        if !starts.after.is_empty() {
            p.text(starts.after_rect, &starts.after, Style::Message, Align::Start, c.tertiary);
        }
        if let Some(r) = layout.edit {
            let keys = self.door == Some(Door::Edit);
            let lit = keys || self.hover == Some(Part::Edit);
            if lit {
                p.fill(r, 7., if keys { c.tab } else { c.hover });
            }
            p.text(r, EDIT, Style::Message, Align::Center, if lit { c.label } else { c.secondary });
        }
    }

    /// *fixed*: whose chat it is, its plan's name at the end; its model and
    /// effort; what its plan has left.
    fn draw_held(&self, p: &mut Paint<'_, '_>, theme: &Theme, layout: &Layout) {
        let c = &theme.chrome;
        let rule = p.px(0.5).max(1);
        let head = layout.head;
        let (agent, account) = self.held.borrow().as_ref().map(|held| (held.agent, held.account.clone())).unwrap_or_default();
        let mut x = head.x + p.px(14.);
        let mut end = head.x + head.width - p.px(14.);
        if let Some(plan) = self.plan() {
            let wide = p.px(Style::Message.wide(&plan)) + 1;
            p.text(Rect { x: end - wide, width: wide, ..head }, &plan, Style::Message, Align::End, c.tertiary);
            end -= wide + p.px(12.);
        }
        if let Some(agent) = agent {
            marks::tile(p, Rect { x, y: head.y + (head.height - p.px(20.)) / 2, width: p.px(20.), height: p.px(20.) }, Some(agent), theme);
            x += p.px(20. + 10.);
        }
        let name = agent.map_or("Model and effort", Agent::title);
        let wide = p.px(Style::Title.wide(name)) + 1;
        p.text(Rect { x, width: wide.min(end - x), ..head }, name, Style::Title, Align::Start, c.label);
        if !account.is_empty() && end - x > wide + p.px(8. + 12.) {
            let x = x + wide + p.px(8.);
            p.text(Rect { x, width: end - x, ..head }, &account, Style::Cell, Align::Start, c.secondary);
        }
        p.fill(Rect { y: head.y + head.height - rule, height: rule, ..head }, 0., c.rule);
        let heading = |p: &mut Paint<'_, '_>, column: Rect, words: &str| {
            let r = Rect { x: column.x + p.px(PAD + 10.), y: column.y + p.px(PAD), width: column.width - p.px(2. * (PAD + 10.)), height: p.px(HEADING) };
            // A column's label as it is written, in the secondary ink:
            // nothing is in capitals but a key cap.
            p.text(r, words, Style::Caption, Align::Start, c.secondary);
        };
        if let Some(band) = layout.band {
            p.marks.push(Mark::Clip(Some(band)));
        }
        if let Some(model) = layout.model {
            heading(p, model, "Model");
        }
        if let Some(effort) = layout.effort {
            p.fill(Rect { width: rule, ..effort }, 0., c.rule);
            heading(p, effort, "Effort");
        }
        for (choices, column) in [(&layout.models, Column::Model), (&layout.efforts, Column::Effort)] {
            let on = self.keys_on(choices.iter().map(|(choice, _)| choice)).filter(|_| self.column == column);
            for (at, (choice, r)) in choices.iter().enumerate() {
                let part = if column == Column::Model { Part::Model(choice.value.clone()) } else { Part::Effort(choice.value.clone()) };
                draw_option(p, theme, *r, choice, &key_of_row(column, at), on == Some(at), self.hover.as_ref() == Some(&part));
            }
        }
        // The switches, under a rule; Thinking with its key beside it.
        for (at, r) in layout.switches.iter().copied().enumerate() {
            let Some(is) = self.held.borrow().as_ref().and_then(|held| held.switches.get(at).cloned()) else { continue };
            if at == 0 {
                p.fill(Rect { y: r.y - p.px(5.), height: rule, ..r }, 0., c.rule);
            }
            let over = self.hover == Some(Part::Switch(at));
            if over {
                p.fill(r, 8., c.hover);
            }
            let x = r.x + p.px(10.);
            let switch = crate::app::look::switch_at(r.x + r.width - p.px(10.), r.y + r.height / 2, p.scale);
            crate::app::look::switch(p, switch, is.on, crate::app::look::State::hover(over), theme);
            let mut end = switch.x - p.px(8.);
            if is.id == "thinking" {
                let key_w = p.px(Style::Message.wide(THINKING_KEY)) + 1;
                end -= key_w;
                p.text(Rect { x: end, width: key_w, ..r }, THINKING_KEY, Style::Message, Align::Start, c.tertiary);
            }
            p.text(Rect { x, width: end - x, ..r }, &is.name, Style::Cell, Align::Start, c.label);
        }
        if layout.band.is_some() {
            p.marks.push(Mark::Clip(None));
        }
        draw_more(p, theme, &self.more(layout, p.scale));
        if let (Some(note), Some(words)) = (layout.note, self.held_instead_words()) {
            p.fill(Rect { height: rule, ..note }, 0., c.rule);
            let x = note.x + p.px(14.);
            p.text(Rect { x, width: note.x + note.width - p.px(14.) - x, ..note }, &words, Style::Message, Align::Start, c.secondary);
        }
        if layout.foot.height > 0 {
            p.fill(Rect { height: rule, ..layout.foot }, 0., c.rule);
            let x = layout.foot.x + p.px(14.);
            draw_meters(p, theme, Rect { x, width: layout.foot.x + layout.foot.width - p.px(14.) - x, ..layout.foot }, self.held_reading().as_ref());
        }
    }

    /// The name of the plan of the chat's account, where its agent told
    /// one: "Max plan".
    fn plan(&self) -> Option<String> {
        match self.held_reading() {
            Some(Told::Left(usage, _)) if !usage.plan.trim().is_empty() => Some(format!("{} plan", usage.plan.trim())),
            _ => None,
        }
    }

    /// A row of the agent column, or of what typing found.
    fn draw_row(&self, p: &mut Paint<'_, '_>, theme: &Theme, r: Rect, row: Row, lit: Lit) {
        let c = &theme.chrome;
        let ground = match lit {
            Lit::Highlight => Some(c.tab),
            Lit::Hover => Some(c.hover),
            Lit::None => None,
        };
        if let Some(ground) = ground {
            p.fill(r, 8., ground);
        }
        let left = self.account(row).map_or(Left::Nothing, |profile| self.left(profile));
        // An account nobody is signed in to is faint.
        let off = left == Left::Words("Sign in");
        let tile = Rect { x: r.x + p.px(8.), y: r.y + (r.height - p.px(20.)) / 2, width: p.px(20.), height: p.px(20.) };
        let fade = |ink: Rgb| if off { blend(ink, c.card, 0.6) } else { ink };
        let (face, glyph) = theme.agent_tint(self.agent_of(row));
        let glyph_of = match (row, self.agent_of(row)) {
            (_, Some(agent)) => Icon::agent(agent.name()),
            (Row::Resume, _) => Icon::Refresh,
            (Row::Browser, _) => Icon::Browser,
            // A fallback's none starts nothing.
            (Row::Shell, _) if self.fallback_of().is_some() => Icon::Close,
            _ => Icon::Prompt,
        };
        marks::tile_of(p, tile, glyph_of, (fade(face), fade(glyph)));
        let (name, own) = match row {
            Row::Account(at) => self.profile(at).map(|profile| (profile.agent.title().to_owned(), self.whose(profile))).unwrap_or_default(),
            row => (self.name_of(row), String::new()),
        };
        let mut end = r.x + r.width - p.px(8.);
        if let Some(go) = self.go_rect(row, r, p.scale) {
            p.sized(Rect { x: go.x + go.width - p.px(8. + 12.), width: p.px(12.), ..go }, Icon::Right, 12., c.tertiary);
            end = go.x + go.width - p.px(8. + 12. + 6.);
        }
        // What the start of the row needs for the agent, its mark and its
        // own name: what it has left gives way to it.
        let colour = self.account(row).and_then(|profile| profile.colour).is_some();
        let own_wide = if own.is_empty() { 0. } else { 6. + Style::Quiet.wide(&own) };
        let keep = p.px(8. + 20. + 9. + Style::Quiet.wide(&name) + if colour { 6. + new_tab::MARK } else { 0. } + own_wide + 8. + 8.);
        let keys = self.keys_of(row);
        let end = if keys.is_empty() { self.draw_left(p, theme, Rect { width: end - r.x + p.px(8.), ..r }, &left, keep) } else { draw_key(p, theme, r, end, &keys, ground) };
        let x = tile.x + tile.width + p.px(9.);
        let wide = p.px(Style::Quiet.wide(&name)) + 1;
        let room = end - p.px(8.) - x;
        p.text(Rect { x, width: wide.min(room), ..r }, &name, Style::Quiet, Align::Start, fade(c.label));
        // Its colour's mark before its own name, so that two of one agent
        // are told apart at a glance.
        let mut at = x + wide + p.px(6.);
        if let Some(hue) = self.account(row).and_then(|profile| profile.colour).filter(|_| room > wide + p.px(6. + new_tab::MARK)) {
            at = new_tab::mark(p, at, r, hue, theme);
        }
        if !own.is_empty() && end - p.px(8.) - at > p.px(12.) {
            p.text(Rect { x: at, width: end - p.px(8.) - at, ..r }, &own, Style::Quiet, Align::Start, fade(c.secondary));
        }
    }

    /// What an account has left, at the end of its row: where it begins.
    /// `keep` is what the start of the row needs: a used-up account's
    /// words are made shorter so as to leave it that.
    fn draw_left(&self, p: &mut Paint<'_, '_>, theme: &Theme, r: Rect, left: &Left, keep: i32) -> i32 {
        let c = &theme.chrome;
        let end = r.x + r.width - p.px(8.);
        let ring = |p: &mut Paint<'_, '_>, x: i32| Rect { x, y: r.y + (r.height - p.px(14.)) / 2, width: p.px(14.), height: p.px(14.) };
        match left {
            // `19% left · resets 18:44`, or without when where the row
            // cannot hold it beside the account's name.
            Left::Share(share, tone, resets) => {
                let short = format!("{share}% left");
                let long = resets.as_ref().map(|at| format!("{short} · resets {at}"));
                let fits = |words: &str| p.px(Style::Message.wide(words) + 6. + 14.) <= r.width - keep;
                let words = long.filter(|long| fits(long)).unwrap_or(short);
                let wide = p.px(Style::Message.wide(&words)) + 1;
                p.text(Rect { x: end - wide, width: wide, ..r }, &words, Style::Message, Align::End, ink(*tone, theme));
                let at = ring(p, end - wide - p.px(6. + 14.));
                marks::ring(p, at, share / 100., *tone, theme);
                at.x
            }
            Left::Words(words) => {
                let wide = p.px(Style::Message.wide(words)) + 1;
                p.text(Rect { x: end - wide, width: wide, ..r }, words, Style::Message, Align::End, c.tertiary);
                end - wide
            }
            Left::Asking => {
                let at = ring(p, end - p.px(14.));
                marks::ring(p, at, 0., Tone::Plain, theme);
                at.x
            }
            // Used up: until when, in the tone of an error, and what starts
            // in its place; shorter where the row cannot hold it beside the
            // account's name, and never in more than two thirds of it.
            Left::UsedUp { until, then } => {
                let half = crate::between(r.width - keep, r.width / 3, r.width * 2 / 3);
                // In words, as a person reads it: `Used up until 09:00 ·
                // starts Personal instead`, then shorter.
                let until_words = |long: bool| until.as_ref().map_or_else(|| "Used up".to_owned(), |at| if long { format!("Used up until {at}") } else { format!("Until {at}") });
                let then_words = then.as_ref().map(|then| format!("· starts {then} instead"));
                let width = |until: &str, then: Option<&String>, ring: bool| {
                    p.px(Style::Message.wide(until) + if ring { 14. + 6. } else { 0. } + then.map_or(0., |then| 6. + Style::Message.wide(then)))
                };
                // The whole, then the time alone, then without the ring,
                // and last without what starts in its place.
                let forms = [(until_words(true), then_words.clone(), true), (until_words(false), then_words.clone(), true), (until_words(false), then_words, false)];
                let (until_words, then_words, ring_drawn) =
                    forms.into_iter().find(|(until, then, ring)| width(until, then.as_ref(), *ring) <= half).unwrap_or((until_words(false), None, true));
                let mut x = end;
                if let Some(then) = &then_words {
                    let wide = p.px(Style::Message.wide(then)) + 1;
                    x -= wide;
                    p.text(Rect { x, width: wide, ..r }, then, Style::Message, Align::Start, c.secondary);
                    x -= p.px(6.);
                }
                let wide = p.px(Style::Message.wide(&until_words)) + 1;
                x -= wide;
                // A plan used up is no failure: the waiting colour.
                p.text(Rect { x, width: wide, ..r }, &until_words, Style::Message, Align::Start, ink(Tone::Warning, theme));
                if !ring_drawn {
                    return x;
                }
                let at = ring(p, x - p.px(6. + 14.));
                marks::ring(p, at, 0., Tone::Warning, theme);
                at.x
            }
            Left::Nothing => end,
        }
    }

    fn draw_found(&self, p: &mut Paint<'_, '_>, theme: &Theme, layout: &Layout) {
        let c = &theme.chrome;
        if let Some(r) = layout.note {
            p.text(r, &format!("Nothing called “{}”", self.find.value.trim()), Style::Quiet, Align::Center, c.secondary);
        }
        for &(at, r) in &layout.found {
            let lit = if at == self.found_at {
                Lit::Highlight
            } else if self.hover == Some(Part::Found(at)) {
                Lit::Hover
            } else {
                Lit::None
            };
            match &self.found[at] {
                Found::Row(row) => self.draw_row(p, theme, r, *row, lit),
                Found::Model(account, model) => {
                    let Some(profile) = self.profile(*account) else { continue };
                    match lit {
                        Lit::Highlight => p.fill(r, 8., c.tab),
                        Lit::Hover => p.fill(r, 8., c.hover),
                        Lit::None => {}
                    }
                    let tile = Rect { x: r.x + p.px(8.), y: r.y + (r.height - p.px(20.)) / 2, width: p.px(20.), height: p.px(20.) };
                    marks::tile(p, tile, Some(profile.agent), theme);
                    let label = self.model_label(profile.agent, model);
                    let end = self.draw_left(p, theme, r, &self.left(profile), r.width / 2);
                    let x = tile.x + tile.width + p.px(9.);
                    let wide = p.px(Style::Quiet.wide(&label)) + 1;
                    let room = end - p.px(8.) - x;
                    p.text(Rect { x, width: wide.min(room), ..r }, &label, Style::Quiet, Align::Start, c.label);
                    if room > wide + p.px(24.) {
                        let account = self.name_of(Row::Account(*account));
                        p.text(Rect { x: x + wide + p.px(6.), width: room - wide - p.px(6.), ..r }, &format!("· {account}"), Style::Quiet, Align::Start, c.secondary);
                    }
                }
            }
        }
    }

    /// A model as its agent's list calls it.
    fn model_label(&self, agent: Agent, model: &str) -> String {
        self.models(agent).and_then(|models| models.iter().find(|m| m.id == model).map(|m| m.label.clone())).unwrap_or_else(|| model.to_owned())
    }

    fn draw_foot(&self, p: &mut Paint<'_, '_>, theme: &Theme, layout: &Layout) {
        let c = &theme.chrome;
        let foot = layout.foot;
        let mut x = foot.x + p.px(14.);
        let stop = layout.open.map_or(foot.x + foot.width - p.px(14.), |r| r.x - p.px(8.));
        // How agents open, under "+".
        if let Some([chat, terminal]) = layout.open_as {
            p.text(Rect { x, width: chat.x - x, ..foot }, "Open as", Style::Message, Align::Start, c.secondary);
            let seg = Rect { x: chat.x - p.px(2.), y: chat.y - p.px(2.), width: chat.width + terminal.width + p.px(4.), height: chat.height + p.px(4.) };
            // The window's segmented control.
            let hover = match self.hover {
                Some(Part::OpenAs(true)) => Some(0),
                Some(Part::OpenAs(false)) => Some(1),
                _ => None,
            };
            super::look::segmented(p, seg, &[chat, terminal], &["Chat", "Terminal"], Some(if self.chat { 0 } else { 1 }), hover, super::look::State::REST, theme);
            x = seg.x + seg.width + p.px(16.);
        }
        // What each window of the plan of the account in front has left,
        // with no name: the row in front says whose it is, under the
        // composer as under "+".
        if let Some(profile) = self.account(self.at).filter(|_| self.columns() || self.setting.is_some()) {
            draw_meters(p, theme, Rect { x, width: stop - x, ..foot }, self.connection.reading(&profile.id).as_ref());
        } else if self.at == Row::Shell {
            // A setting's choice of no profile says there what it does.
            let says = if self.fallback_of().is_some() { "No other profile starts in its place." } else { "" };
            p.text(Rect { x, width: stop - x, ..foot }, says, Style::Message, Align::Start, c.secondary);
        }
        if let Some(r) = layout.open {
            // The one blue of the card, what Return does, its key after
            // its word.
            let lit = self.hover == Some(Part::Open) && self.account(self.at).is_some();
            super::look::keyed(p, r, OPEN, None, super::look::RETURN_KEY, super::look::Kind::Main, super::look::State::hover(lit), theme);
        }
    }

    /// What it shows, as the window's tests read it.
    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        let layout = self.lay_out(size, scale);
        if self.use_ == Use::Fixed {
            return self.describe_held(&layout, scale);
        }
        let use_ = match self.use_ {
            Use::Choose => "choose",
            Use::Open { wide: false } => "open",
            Use::Open { wide: true } => "open wide",
            Use::Fixed => "fixed",
        };
        let mut out = format!("agent-picker {use_} {} {}{}{}\n", layout.card, self.connection.name(), if layout.stacked { " stacked" } else { "" }, if self.loose { " without-project" } else { "" });
        if self.settling() {
            out.push_str("picker-settling\n");
        }
        match &self.setting {
            Some(Setting::Fallback(of)) => out += &format!("profiles picker-fallback-of {of}\n"),
            Some(Setting::Carry { from, .. }) => out += &format!("profiles picker-carry {from}\n"),
            None => {}
        }
        out += &format!("picker-find field {}{} focused | {}\n", layout.field, self.find.describe(), self.find.value);
        let column = match (self.door, self.column) {
            (Some(Door::Another), _) => "another",
            (Some(Door::New), _) => "new-profile",
            (Some(Door::Agents), _) => "agents",
            (Some(Door::Default), _) => "default",
            (Some(Door::Edit), _) => "edit-profile",
            (_, Column::Agent) => "agent",
            (_, Column::Model) => "model",
            (_, Column::Effort) => "effort",
        };
        out += &format!("picker-keys {column}\n");
        let chosen = self.chosen();
        let said = |words: &str| if words.is_empty() { "-".to_owned() } else { words.to_owned() };
        out += &format!("picker-chosen {} {} {}\n", said(chosen.profile.as_deref().unwrap_or_default()), said(&chosen.model), said(&chosen.effort));
        if self.finding() {
            for &(at, r) in &layout.found {
                let reads = match &self.found[at] {
                    Found::Row(row) => self.row_words(*row),
                    Found::Model(account, model) => {
                        let Some(profile) = self.profile(*account) else { continue };
                        format!("{} · {}{}", self.model_label(profile.agent, model), profile.title, left_words(&self.left(profile)))
                    }
                };
                out += &format!("pick {at} {r} {}{reads}\n", if at == self.found_at { "chosen " } else { "" });
            }
            if let Some(r) = layout.note {
                out += &format!("picker-note {r} Nothing called “{}”\n", self.find.value.trim());
            }
        } else if let Some(band) = layout.band {
            out += &format!("picker-scroll {} {band} of {}\n", layout.scrolled, layout.most);
        }
        for (edge, r) in self.more(&layout, scale) {
            out += &format!("picker-more {edge} {r}\n");
        }
        if !self.finding() {
            for (at, &(row, r)) in layout.rows.iter().enumerate() {
                if !layout.seen(r) {
                    continue;
                }
                out += &format!("pick {at} {r} {}{}\n", if row == self.at { "chosen " } else { "" }, self.row_words(row));
                if let Some(go) = self.go_rect(row, r, scale) {
                    out += &format!("picker-go {at} {go}\n");
                }
                if let Some(profile) = self.account(row) {
                    out += &format!("picker-left {at} {}\n", left_state(&self.left(profile)));
                    if profile.name.is_empty() && !self.whose(profile).is_empty() {
                        out += &format!("picker-whose {at} {}\n", self.whose(profile));
                    }
                }
            }
            if let (Some(r), Some(missing)) = (layout.missing.filter(|r| layout.seen(*r)), self.missing()) {
                out += &format!("picker-note {r} {missing}\n");
            }
            if let Some(r) = layout.set_up.filter(|r| layout.seen(*r)) {
                out += &format!("button picker-set-up {r} {ADD_ONE}\n");
            }
            if let Some(r) = layout.another.filter(|r| layout.seen(*r)) {
                let off = if let Adds::Not(why) = &self.adds { format!(" off | {why}") } else { String::new() };
                out += &format!("button picker-another {r} {ANOTHER}{off}\n");
            }
            if let Some(r) = layout.add.filter(|r| layout.seen(*r)) {
                out += &format!("button picker-add {r} {NEW}\n");
            }
            if let Some(r) = layout.agents.filter(|r| layout.seen(*r)) {
                out += &format!("button picker-agents {r} {AGENTS}\n");
            }
            out += &describe_options(&layout);
            if let (Some(r), Some(on)) = (layout.tick.filter(|r| layout.seen(*r)), self.default_ticked()) {
                out += &format!("check picker-default {r} {} {}\n", if on { "on" } else { "off" }, self.default_says());
            }
            if let Some(starts) = self.starts_with(&layout, scale).filter(|_| layout.starts.is_some_and(|line| layout.seen(line))) {
                let line = layout.starts.unwrap_or_default();
                let state = if starts.own.is_empty() { "none" } else if starts.cut { "cut" } else { "whole" };
                let tip = self.tip(f64::from(starts.own_rect.x + 1), f64::from(line.y + line.height / 2), size, scale).unwrap_or_default().replace('\n', " / ");
                out += &format!("picker-starts line {line} {state} | {} | {} | {tip}\n", starts.own, starts.after);
            }
            if let Some(r) = layout.edit.filter(|r| layout.seen(*r)) {
                out += &format!("button picker-edit {r} {EDIT}\n");
            }
            if let Some(r) = layout.pane {
                out += &format!("picker-pane {r}\n");
            }
        }
        if let Some(profile) = self.account(self.at).filter(|_| self.columns())
            && let Some(Told::Left(usage, _)) = self.connection.reading(&profile.id)
        {
            for window in &usage.windows {
                let (left, tone) = new_tab::left_of(window);
                out += &format!("picker-meter {} {left}% {}\n", short_name(window), format!("{tone:?}").to_lowercase());
            }
        }
        if let Some(sides) = layout.open_as {
            for (r, (name, side)) in sides.iter().zip([("chat", true), ("terminal", false)]) {
                out += &format!("picker-open-as {name} {r}{}\n", if self.chat == side { " chosen" } else { "" });
            }
        }
        if let Some(r) = layout.open {
            out += &format!("button picker-open {r} {OPEN} {}\n", super::look::RETURN_KEY);
        }
        out
    }

    /// *fixed* in words: whose chat, its model and effort, its plan's
    /// meters.
    fn describe_held(&self, layout: &Layout, scale: f64) -> String {
        let held = self.held.borrow();
        let (terminal, agent, account) = held.as_ref().map(|held| (held.terminal, held.agent, held.account.as_str())).unwrap_or_default();
        let mut out = format!("agent-picker fixed {} {}\n", layout.card, self.connection.name());
        out += &format!("picker-held {terminal} {} | {account} | {}\n", agent.map_or("-", Agent::title), self.plan().unwrap_or_default());
        let (keys, choices) = if self.column == Column::Effort { ("effort", &layout.efforts) } else { ("model", &layout.models) };
        out += &format!("picker-keys {keys}\n");
        if let Some((shown, _)) = self.keys_on(choices.iter().map(|(choice, _)| choice)).map(|at| &choices[at]).filter(|(choice, _)| self.lit.as_ref() == Some(&choice.value)) {
            out += &format!("picker-lit {keys} {}\n", shown.name);
        }
        if let Some(band) = layout.band {
            out += &format!("picker-scroll {} {band} of {}\n", layout.scrolled, layout.most);
        }
        for (edge, r) in self.more(layout, scale) {
            out += &format!("picker-more {edge} {r}\n");
        }
        out += &describe_options(layout);
        for (r, is) in layout.switches.iter().zip(held.iter().flat_map(|held| &held.switches)) {
            let key = if is.id == "thinking" { format!(" {THINKING_KEY}") } else { String::new() };
            out += &format!("picker-{} {r}{} | {}{key}\n", is.id, if is.on { " on" } else { "" }, is.name);
        }
        if let (Some(note), Some(words)) = (layout.note, self.held_instead_words()) {
            out += &format!("picker-instead {note} | {words}\n");
        }
        if let Some(Told::Left(usage, _)) = self.held_reading().filter(|_| layout.foot.height > 0) {
            for window in &usage.windows {
                let (left, tone) = new_tab::left_of(window);
                out += &format!("picker-meter {} {left}% {}\n", short_name(window), format!("{tone:?}").to_lowercase());
            }
        }
        out
    }

    /// A row in words: its name, and what it has left or its key.
    fn row_words(&self, row: Row) -> String {
        match row {
            Row::Account(at) => self.profile(at).map(|profile| format!("{}{}", profile.title, left_words(&self.left(profile)))).unwrap_or_default(),
            row => match self.keys_of(row) {
                keys if keys.is_empty() => self.name_of(row),
                keys => format!("{} | {keys}", self.name_of(row)),
            },
        }
    }

    /// The command of a row that has keys of its own: a Terminal under
    /// "+", and Resume a Conversation….
    fn command_of(&self, row: Row) -> Option<Command> {
        match row {
            // The second press of its keys opens one.
            Row::Shell if self.loose => Some(Command::NewHomeTerminal),
            Row::Shell if self.opens() => Some(Command::NewTerminal),
            Row::Resume => Some(Command::ResumeConversation),
            _ => None,
        }
    }

    /// Its keys as the menus show them now: none where it has none.
    fn keys_of(&self, row: Row) -> String {
        self.command_of(row).map(super::shortcuts::label).unwrap_or_default()
    }
}

/// The model and effort columns in words: each value, the one that holds
/// chosen, and what the agent says of a model after it.
fn describe_options(layout: &Layout) -> String {
    let mut out = String::new();
    for (name, choices) in [("model", &layout.models), ("effort", &layout.efforts)] {
        for (at, (choice, r)) in choices.iter().enumerate().filter(|(_, (_, r))| layout.seen(*r)) {
            let about = if choice.about.is_empty() { String::new() } else { format!(" | {}", choice.about) };
            out += &format!("picker-{name} {at} {r} {}{}{about}\n", if choice.holds { "chosen " } else { "" }, choice.name);
        }
    }
    out
}

/// The rows of a model or effort column from its heading down. Where what
/// is said of a value does not fit beside its name, every value of the
/// column that says something has it under its name, in two lines at most.
fn option_rows(column: Rect, choices: Vec<Choice>, scale: f64) -> Vec<(Choice, Rect)> {
    let px = |n: f64| (n * scale).round() as i32;
    let width = column.width - px(2. * PAD);
    let room = said_room(width, scale);
    let beside = choices.iter().all(|choice| choice.about.is_empty() || Style::Quiet.wide(&choice.name) + 8. + Style::Message.wide(&choice.about) <= room);
    let mut y = column.y + px(PAD + HEADING);
    choices
        .into_iter()
        .map(|choice| {
            let lines = if beside || choice.about.is_empty() { 0 } else { said_lines(&choice.about, room).len() };
            let high = if lines == 0 { px(OPTION) } else { px(OPTION_TWO + LINE * lines as f64) };
            let r = Rect { x: column.x + px(PAD), y, width, height: high };
            y += high + px(GAP);
            (choice, r)
        })
        .collect()
}

/// How wide, in points, the words of a value of `width` pixels may be:
/// past its inset and the tick.
fn said_room(width: i32, scale: f64) -> f64 {
    f64::from(width) / scale - 10. - 30.
}

/// What is said of a value in lines `room` points wide, two at most: the
/// second ends with "…" where more was said.
fn said_lines(said: &str, room: f64) -> Vec<String> {
    let mut lines = super::talk::text::wrap_words(said, Style::Message, room);
    if lines.len() > 2 {
        let mut last: Vec<char> = lines[1].chars().collect();
        while !last.is_empty() && Style::Message.wide(&format!("{}…", last.iter().collect::<String>())) > room {
            last.pop();
        }
        lines.truncate(1);
        lines.push(format!("{}…", last.iter().collect::<String>().trim_end()));
    }
    lines
}

/// Whether a reading has windows to show as meters.
fn meters_of(told: Option<&Told>) -> bool {
    matches!(told, Some(Told::Left(usage, _)) if !usage.windows.is_empty())
}

/// The model and effort a profile starts with: no effort without a model.
fn set_up(profile: &Profile) -> (String, String) {
    let effort = if profile.model.is_empty() { String::new() } else { profile.effort.clone() };
    (profile.model.clone(), effort)
}

/// What stands at the end of an account's row, in a word: the tone of a
/// share, `asking` for the ring's track alone, `sign-in`, `own-key`, or
/// `nothing`.
fn left_state(left: &Left) -> String {
    match left {
        Left::Share(_, tone, _) => format!("{tone:?}").to_lowercase(),
        Left::Words("Sign in") => "sign-in".into(),
        Left::Words(_) => "own-key".into(),
        Left::Asking => "asking".into(),
        Left::Nothing => "nothing".into(),
        Left::UsedUp { .. } => "used-up".into(),
    }
}

/// What a row has left, after its name in the window's description.
fn left_words(left: &Left) -> String {
    match left {
        Left::Share(share, ..) => format!(" | {share}% left"),
        Left::Words(words) => format!(" | {words}"),
        Left::UsedUp { until, then } => format!(" | Used up{}{}", until.as_ref().map(|until| format!(" until {until}")).unwrap_or_default(), then.as_ref().map(|then| format!(" · starts {then} instead")).unwrap_or_default()),
        Left::Asking | Left::Nothing => String::new(),
    }
}

/// How a row stands out.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lit {
    None,
    Hover,
    Highlight,
}

impl Lit {
    /// The keys on it, else the pointer over it.
    fn of(keys: bool, hover: bool) -> Lit {
        if keys {
            Lit::Highlight
        } else if hover {
            Lit::Hover
        } else {
            Lit::None
        }
    }
}

/// A row after the list, as "New Profile…": as any row of the list, its tile
/// in the plain tint; faint where it does nothing now.
fn draw_door(p: &mut Paint<'_, '_>, theme: &Theme, r: Rect, icon: Icon, words: &str, lit: Lit, off: bool) {
    let c = &theme.chrome;
    match lit {
        Lit::Highlight => p.fill(r, 8., c.tab),
        Lit::Hover => p.fill(r, 8., c.hover),
        Lit::None => {}
    }
    let tile = Rect { x: r.x + p.px(8.), y: r.y + (r.height - p.px(20.)) / 2, width: p.px(20.), height: p.px(20.) };
    marks::tile_of(p, tile, icon, theme.agent_tint(None));
    let x = tile.x + tile.width + p.px(9.);
    p.text(Rect { x, width: r.x + r.width - p.px(8.) - x, ..r }, words, Style::Quiet, Align::Start, if off { c.tertiary } else { c.label });
}

/// The ink of words in a tone.
fn ink(tone: Tone, theme: &Theme) -> Rgb {
    new_tab::ink(tone, theme)
}

/// `ink` as much as `share` over `ground`.
fn blend(ink: Rgb, ground: Rgb, share: f64) -> Rgb {
    std::array::from_fn(|i| (f64::from(ground[i]) + share * (f64::from(ink[i]) - f64::from(ground[i]))).round() as u8)
}

/// Where a list goes on past an edge: the card's ground fades in over
/// its last points there, so that the row it cuts reads as going on
/// under it. No arrow: one over the rows lies on their words.
fn draw_more(p: &mut Paint<'_, '_>, theme: &Theme, more: &[(&str, Rect)]) {
    let ground = theme.chrome.card;
    for &(edge, r) in more {
        let steps = r.height.max(1);
        for i in 0..steps {
            let from_edge = if edge == "below" { steps - 1 - i } else { i };
            let share = 1. - f64::from(from_edge) / f64::from(steps);
            p.fill(Rect { y: r.y + i, height: 1, ..r }, 0., tint(ground, (f64::from(0xf4) * share.powf(0.7)).round() as u8));
        }
    }
}

/// The keys that do what a row does, at its end in a hairline box, on the
/// row's own ground: where the words before them end.
fn draw_key(p: &mut Paint<'_, '_>, theme: &Theme, r: Rect, end: i32, words: &str, ground: Option<[u8; 4]>) -> i32 {
    let c = &theme.chrome;
    let wide = p.px(Style::Age.wide(words) + 10.);
    let edge = p.px(0.5).max(1);
    let r = Rect { x: end - wide, y: r.y + (r.height - p.px(18.)) / 2, width: wide, height: p.px(18.) };
    p.fill(r, 5., c.rule);
    let inside = Rect { x: r.x + edge, y: r.y + edge, width: r.width - 2 * edge, height: r.height - 2 * edge };
    p.fill(inside, 4., tint(c.card, 0xff));
    if let Some(ground) = ground {
        p.fill(inside, 4., ground);
    }
    p.text(r, words, Style::Age, Align::Center, c.tertiary);
    r.x
}

/// The keys that take the model of a row: none past the ninth, nor for an
/// effort.
fn key_of_row(column: Column, at: usize) -> String {
    NUMBERED.get(at).filter(|_| column == Column::Model).map(|command| super::shortcuts::label(*command)).unwrap_or_default()
}

/// A value of the model or effort column: the one that holds with a tick, as
/// in a menu, on the hover's colour, any other with the keys that take it
/// where there is room for them; the one that has the keys on the tab's.
fn draw_option(p: &mut Paint<'_, '_>, theme: &Theme, r: Rect, choice: &Choice, key: &str, keys: bool, hover: bool) {
    let c = &theme.chrome;
    // What is said of it under its name, where the row is that high.
    let under = !choice.about.is_empty() && r.height > p.px(OPTION);
    let name_line = if under { Rect { y: r.y + p.px((OPTION_TWO - 17.) / 2.), height: p.px(17.), ..r } } else { r };
    if keys || choice.holds || hover {
        p.fill(r, 8., if keys { c.tab } else { c.hover });
    }
    if choice.holds {
        p.sized(Rect { x: r.x + r.width - p.px(10. + 14.), width: p.px(14.), ..name_line }, Icon::Check, 14., c.secondary);
    }
    let x = r.x + p.px(10.);
    let mut room = r.width - p.px(10. + if choice.holds { 30. } else { 10. });
    let wide = p.px(Style::Quiet.wide(&choice.name)) + 1;
    let key_wide = p.px(Style::Message.wide(key)) + 1;
    if !key.is_empty() && !choice.holds && room >= wide + p.px(8.) + key_wide {
        p.text(Rect { x: x + room - key_wide, width: key_wide, ..name_line }, key, Style::Message, Align::End, c.tertiary);
        room -= key_wide + p.px(8.);
    }
    p.text(Rect { x, width: wide.min(room), ..name_line }, &choice.name, Style::Quiet, Align::Start, c.label);
    if under {
        let words = said_room(r.width, p.scale);
        for (n, line) in said_lines(&choice.about, words).iter().enumerate() {
            let y = name_line.y + name_line.height + p.px(LINE) * n as i32;
            p.text(Rect { x, y, width: p.px(words) + 2, height: p.px(LINE) }, line, Style::Message, Align::Start, c.tertiary);
        }
    } else if !choice.about.is_empty() && room > wide + p.px(8. + 20.) {
        p.text(Rect { x: x + wide + p.px(8.), width: room - wide - p.px(8.), ..r }, &choice.about, Style::Message, Align::Start, c.tertiary);
    }
}

/// Each window of a plan as a small meter, as many as there is room for:
/// its short name, the meter, and what is left, in its tone.
fn draw_meters(p: &mut Paint<'_, '_>, theme: &Theme, room: Rect, told: Option<&Told>) {
    let Some(Told::Left(usage, _)) = told else { return };
    let c = &theme.chrome;
    let mut x = room.x;
    for window in &usage.windows {
        let (left, tone) = new_tab::left_of(window);
        let name = short_name(window);
        // As every place says it; used up in the waiting colour, no failure.
        let words = if tone == Tone::Error { "used up".to_owned() } else { format!("{left}% left") };
        let tone = if tone == Tone::Error { Tone::Warning } else { tone };
        let (name_w, words_w) = (p.px(Style::Message.wide(&name)) + 1, p.px(Style::Pill.wide(&words)) + 1);
        let wide = name_w + p.px(7. + 40. + 7.) + words_w;
        if x + wide > room.x + room.width {
            break;
        }
        let low = tone != Tone::Plain;
        p.text(Rect { x, width: name_w, ..room }, &name, Style::Message, Align::Start, if low { ink(tone, theme) } else { c.secondary });
        let bar = Rect { x: x + name_w + p.px(7.), width: p.px(40.), ..room };
        marks::meter(p, bar, left / 100., tone, theme);
        p.text(Rect { x: bar.x + bar.width + p.px(7.), width: words_w, ..room }, &words, Style::Pill, Align::Start, if low { ink(tone, theme) } else { c.label });
        x += wide + p.px(16.);
    }
}

/// The card it is drawn on: a popover's, as anything that floats.
fn frame(card: Rect, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
    let mut p = Paint { marks, scale };
    super::look::float(&mut p, card, super::look::Float::Popover, theme);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(id: &str, label: &str, efforts: &[&str], default: &str) -> Model {
        Model { id: id.into(), label: label.into(), efforts: efforts.iter().map(|level| (*level).to_owned()).collect(), default: default.into() }
    }

    fn said(choices: &[Choice]) -> Vec<String> {
        choices.iter().map(|choice| format!("{}{}", if choice.holds { "*" } else { "" }, choice.name)).collect()
    }

    #[test]
    fn it_goes_under_what_opened_it_whole_then_as_high_as_there_is_room_then_over_it_and_only_then_over_the_main_area() {
        // 342 points high, at least 252 to show four rows of its list, in a
        // window 980 by 610; under a composer or a chip 40 points high.
        let place = |use_: Use, y: i32, high: usize| AgentPicker::new(Connection::default(), Offers::default(), use_, Rect { x: 300, y, width: 600, height: 40 }).place(342, 252, (980, high), 1.);
        // (a) Under it, whole, six points down.
        assert_eq!(place(Use::Choose, 100, 610), (146, 342));
        // (b) Under it as high as there is room, to eight points over the
        // window's end: 316 points, its middle scrolling.
        assert_eq!(place(Use::Choose, 240, 610), (286, 316));
        // (c) Under it less than four rows: over it, whole, six points up;
        // else over it as high as there is room, from eight points down.
        assert_eq!(place(Use::Choose, 420, 610), (72, 342));
        assert_eq!(place(Use::Choose, 330, 610), (8, 316));
        // (d) Neither side: over the main area, eight points from its top.
        assert_eq!(place(Use::Choose, 150, 400), (8, 342));
        // The same under "+".
        assert_eq!(place(Use::Open { wide: false }, 240, 610), (286, 316));
        // A chat's chip is under the card it opens: over it first.
        assert_eq!(place(Use::Fixed, 420, 610), (70, 342));
        assert_eq!(place(Use::Fixed, 100, 610), (146, 342));
    }

    #[test]
    fn a_list_longer_than_its_room_fades_at_the_edge_it_goes_on_past() {
        let profile = |n: usize| Profile { id: format!("claude@{n}"), agent: Agent::Claude, title: format!("Claude Code · {n}"), name: format!("{n}"), arguments: String::new(), home: String::new(), model: String::new(), effort: String::new(), environment: vec![], program: String::new(), sign_in: String::new(), usage_of: String::new(), ..Profile::default() };
        let offers = Offers { profiles: Some((0..14).map(profile).collect()), ..Offers::default() };
        let picker = AgentPicker::new(Connection::default(), offers, Use::Choose, Rect { x: 300, y: 60, width: 600, height: 40 });
        let size = (1280, 460);
        let edges = |picker: &AgentPicker| {
            let layout = picker.lay_out(size, 1.);
            (layout.band.unwrap(), picker.more(&layout, 1.))
        };
        // At its top: the bottom fades, the top does not.
        let (band, more) = edges(&picker);
        assert_eq!(more, [("below", Rect { y: band.y + band.height - 36, height: 36, ..band })]);
        // Scrolled a little: both; to its end: the top alone.
        let most = picker.lay_out(size, 1.).most;
        picker.scroll.set(most / 2);
        assert_eq!(edges(&picker).1.iter().map(|(edge, _)| *edge).collect::<Vec<_>>(), ["above", "below"]);
        picker.scroll.set(most);
        assert_eq!(edges(&picker).1, [("above", Rect { height: 36, ..band })]);
        // Drawn: the card's ground over the edge's points, thickest at the
        // edge, over the rows; in the scene as `picker-more`.
        let theme = Theme::named("dark").unwrap();
        let mut marks = Vec::new();
        picker.draw(size, 1., &theme, &mut marks);
        let fade: Vec<(i32, u8)> = marks.iter().filter_map(|mark| match *mark {
            Mark::Rect { x, y, width, height: 1, color, .. } if x == band.x && i32::from(width) == band.width && color[..3] == theme.chrome.card => Some((y, color[3])),
            _ => None,
        }).collect();
        assert_eq!(fade.iter().map(|(y, _)| *y).collect::<Vec<_>>(), (band.y..band.y + 36).collect::<Vec<_>>());
        assert!(fade.windows(2).all(|two| two[0].1 > two[1].1) && fade[0].1 > 0xe0, "{fade:?}");
        let rows = marks.iter().position(|mark| matches!(mark, Mark::Label { .. })).unwrap();
        assert!(marks.iter().position(|mark| matches!(mark, Mark::Rect { height: 1, .. })).unwrap() > rows);
        assert!(picker.describe(size, 1.).contains(&format!("\npicker-more above {}\n", Rect { height: 36, ..band })));
        // Room for all of it: no mark.
        picker.scroll.set(0);
        assert!(picker.more(&picker.lay_out((1280, 1600), 1.), 1.).is_empty());
    }

    /// One more agent is offered where the page says it can be, and said why
    /// not where it cannot; nothing of it shows anywhere else.
    #[test]
    fn one_more_agent_is_added_by_its_row_and_by_shift_with_a_press_on_one() {
        let profile = |id: &str, agent: Agent, model: &str| Profile { id: id.into(), agent, title: agent.title().into(), model: model.into(), ..Profile::default() };
        let offers = Offers { profiles: Some(vec![profile("claude", Agent::Claude, "opus"), profile("codex", Agent::Codex, "")]), ..Offers::default() };
        let mut picker = AgentPicker::new(Connection::default(), offers, Use::Choose, Rect { x: 100, y: 60, width: 700, height: 40 });
        picker.connection.listed("claude", vec![model("opus", "Opus", &["low", "high"], ""), model("haiku", "Haiku", &["low"], "")]);
        (picker.at, picker.model, picker.effort) = (Row::Account(0), "opus".into(), "high".into());
        let size = (1000, 900);
        let row = |picker: &AgentPicker| picker.describe(size, 1.).lines().find(|line| line.starts_with("button picker-another")).map(str::to_owned);
        assert_eq!(row(&picker), None);
        assert_eq!(picker.adds_one(&Part::Row(Row::Account(1))), Outcome::Stay);
        // Why it cannot: the arrows pass it by.
        picker.adding(Adds::Not("Four agents at once are the most.".into()), true);
        assert!(row(&picker).unwrap().ends_with("Add Another Agent off | Four agents at once are the most."));
        assert_eq!(picker.adds_one(&Part::Row(Row::Account(1))), Outcome::Stay);
        // Among several a Terminal only is nobody.
        assert!(!picker.rows().contains(&Row::Shell));
        picker.adding(Adds::Yes, false);
        assert!(row(&picker).unwrap().ends_with(" Add Another Agent") && picker.rows().contains(&Row::Shell));
        let layout = picker.lay_out(size, 1.);
        let (another, add) = (layout.another.unwrap(), layout.add.unwrap());
        assert!(another.y + another.height <= add.y && layout.rows.iter().all(|(_, r)| r.y + r.height <= another.y));
        let one = |profile: &str, model: &str, effort: &str| Outcome::Another(Some(Chosen { profile: Some(profile.into()), model: model.into(), effort: effort.into() }));
        assert_eq!(picker.adds_one(&Part::Row(Row::Account(1))), one("codex", "", ""));
        assert_eq!(picker.adds_one(&Part::Model("haiku".into())), one("claude", "haiku", ""));
        assert_eq!(picker.adds_one(&Part::Effort("low".into())), one("claude", "opus", "low"));
        assert_eq!(picker.adds_one(&Part::Row(Row::Shell)), Outcome::Stay);
        // The arrows: past the last row to it, then to a new profile, and back.
        picker.at = Row::Shell;
        for (by, door) in [(1, Some(Door::Another)), (1, Some(Door::New)), (-1, Some(Door::Another)), (-1, None)] {
            picker.step(by);
            assert_eq!(picker.door, door);
        }
        // It goes from under the keys as nothing can be added any more.
        picker.step(1);
        picker.adding(Adds::No, false);
        assert!(picker.door.is_none() && row(&picker).is_none());
    }

    #[test]
    fn an_arrow_in_a_column_with_nothing_in_it_stays_where_it_is() {
        // A profile that starts with its agent's own model has no efforts,
        // and a chat may tell none: the keys can be in that column still,
        // from the row or the answer before.
        for by in [-1, 1] {
            for use_ in [Use::Choose, Use::Open { wide: true }, Use::Fixed] {
                let mut picker = AgentPicker::new(Connection::default(), Offers::default(), use_, Rect { x: 300, y: 100, width: 600, height: 40 });
                picker.column = Column::Effort;
                assert!(matches!(picker.step(by), Outcome::Stay));
                // ← and → too: a chat with no option open has no column.
                picker.sideways(by);
            }
        }
    }

    #[test]
    fn a_profile_taken_away_under_the_open_picker_leaves_the_keys_on_the_list_and_the_page_tells_what_it_follows() {
        let work = |model: &str| Profile { id: "claude@work".into(), agent: Agent::Claude, title: "Claude Code · Work".into(), name: "Work".into(), arguments: String::new(), home: String::new(), model: model.into(), effort: String::new(), environment: vec![], program: String::new(), sign_in: String::new(), usage_of: String::new(), ..Profile::default() };
        let offers = |profiles: Vec<Profile>| Offers { profiles: Some(profiles), ..Offers::default() };
        let mut picker = AgentPicker::new(Connection::default(), offers(vec![work("claude-haiku-5-5")]), Use::Open { wide: true }, Rect::default());
        picker.at = Row::Account(0);
        picker.at_set_up();
        // The keys in its models, and it is removed in another window.
        picker.column = Column::Model;
        picker.take_listed(offers(vec![]));
        assert!(picker.at == Row::Shell && picker.column == Column::Agent);
        for by in [-1, 1] {
            assert!(matches!(picker.step(by), Outcome::Stay));
        }
        // Under the composer, the page's profile set up anew: the picker
        // open on it says what the page says, and nothing of another's.
        let mut picker = AgentPicker::new(Connection::default(), offers(vec![work("claude-haiku-5-5")]), Use::Choose, Rect::default());
        picker.at = Row::Account(0);
        picker.at_set_up();
        let chosen = |profile: &str, model: &str| Chosen { profile: Some(profile.to_owned()), model: model.into(), effort: String::new() };
        picker.follow_chosen(&chosen("claude@work", "claude-opus-5-5"));
        assert_eq!(picker.model, "claude-opus-5-5");
        picker.follow_chosen(&chosen("claude@other", "claude-sonnet-5"));
        assert_eq!(picker.model, "claude-opus-5-5");
        // Opened on a profile before its computer had listed any: its row
        // is taken once it is listed, with what the page chose of it.
        let mut picker = AgentPicker::new(Connection::default(), Offers::default(), Use::Choose, Rect::default());
        (picker.wanted, picker.model) = (Some("claude@work".into()), "claude-opus-5-5".into());
        assert!(picker.at == Row::Shell);
        picker.take_listed(offers(vec![work("claude-haiku-5-5")]));
        assert!(picker.at == Row::Account(0) && picker.wanted.is_none());
        assert_eq!(picker.model, "claude-opus-5-5");
        // Unless another row was gone to meanwhile.
        let mut picker = AgentPicker::new(Connection::default(), Offers::default(), Use::Choose, Rect::default());
        picker.wanted = Some("claude@work".into());
        picker.go_to(Row::Shell);
        picker.take_listed(offers(vec![work("claude-haiku-5-5")]));
        assert!(picker.at == Row::Shell);
    }

    #[test]
    fn what_typing_found_and_the_arrows_went_to_stays_lit_as_the_profiles_are_told_anew() {
        let offers = |told: &[(&str, &str)]| {
            let profile = |(id, name): &(&str, &str)| Profile { id: (*id).into(), agent: Agent::Claude, title: format!("Claude Code · {name}"), name: (*name).into(), ..Profile::default() };
            Offers { profiles: Some(told.iter().map(profile).collect()), ..Offers::default() }
        };
        let connection = Connection::default();
        connection.listed("claude", vec![model("claude-opus-5-5", "Opus 5.5", &["low", "high"], "")]);
        let mut picker = AgentPicker::new(connection, offers(&[("claude@home", "Home"), ("claude@work", "Work")]), Use::Choose, Rect::default());
        let find = |picker: &mut AgentPicker, words: &str, to: Found| {
            picker.find.value = words.into();
            picker.refind();
            picker.found_at = picker.found.iter().position(|found| *found == to).unwrap();
        };
        let lit = |picker: &AgentPicker| picker.found[picker.found_at].clone();
        // Another profile is listed before it, and gone again.
        find(&mut picker, "claude", Found::Row(Row::Account(1)));
        picker.take_listed(offers(&[("claude", ""), ("claude@home", "Home"), ("claude@work", "Work")]));
        assert_eq!(lit(&picker), Found::Row(Row::Account(2)));
        // A model stays with its profile.
        find(&mut picker, "opus", Found::Model(2, "claude-opus-5-5".into()));
        picker.take_listed(offers(&[("claude@home", "Home"), ("claude@work", "Work")]));
        assert_eq!(lit(&picker), Found::Model(1, "claude-opus-5-5".into()));
        // It is gone itself: the first found is lit, never one that took
        // its place.
        find(&mut picker, "claude", Found::Row(Row::Account(0)));
        picker.take_listed(offers(&[("claude", ""), ("claude@work", "Work")]));
        assert_eq!(picker.found_at, 0);
        // Whatever wakes the window, the list stays where it was scrolled
        // to; models that come since move its rows, and it says so.
        find(&mut picker, "opus", Found::Model(1, "claude-opus-5-5".into()));
        (picker.found_top, picker.moved) = (1, None);
        picker.find_anew();
        assert!(picker.found_top == 1 && !picker.settling() && lit(&picker) == Found::Model(1, "claude-opus-5-5".into()));
        picker.connection.listed("claude", vec![model("claude-opus-5-6", "Opus 5.6", &[], ""), model("claude-opus-5-5", "Opus 5.5", &["low", "high"], "")]);
        picker.find_anew();
        assert!(picker.found_top == 1 && picker.settling() && lit(&picker) == Found::Model(1, "claude-opus-5-5".into()));
        assert_eq!(picker.found_at, 3);
    }

    #[test]
    fn the_models_begin_with_the_agents_own_choice_and_the_efforts_with_the_models() {
        let models = [model("claude-opus-5-5", "Opus 5.5", &["low", "high", "xhigh"], ""), model("claude-haiku-5-5", "Haiku 5.5", &[], "")];
        assert_eq!(said(&model_choices(&models, "claude-opus-5-5")), ["Default", "*Opus 5.5", "Haiku 5.5"]);
        assert_eq!(said(&model_choices(&models, "")), ["*Default", "Opus 5.5", "Haiku 5.5"]);
        assert_eq!(said(&effort_choices(&models, Agent::Claude, "claude-opus-5-5", "high")), ["Default", "Low", "*High", "XHigh"]);
        // The agent's own model, and one that takes none, have no efforts.
        assert!(effort_choices(&models, Agent::Claude, "", "").is_empty());
        assert_eq!(said(&effort_choices(&models, Agent::Claude, "claude-haiku-5-5", "")), ["*Default"]);
        // Antigravity always names one of its levels.
        let flash = [model("flash", "Flash", &["low", "high"], "high")];
        assert_eq!(said(&effort_choices(&flash, Agent::Antigravity, "flash", "high")), ["Low", "*High"]);
    }

    #[test]
    fn another_model_keeps_the_effort_it_has_and_antigravity_takes_its_own_level() {
        let models = [model("opus", "Opus", &["low", "high"], ""), model("haiku", "Haiku", &["low"], "")];
        assert_eq!(effort_after(&models, Agent::Claude, "haiku", "low"), "low");
        assert_eq!(effort_after(&models, Agent::Claude, "haiku", "high"), "");
        assert_eq!(effort_after(&models, Agent::Claude, "", "high"), "");
        let agy = [model("flash", "Flash", &["low", "high"], "high"), model("pro", "Pro", &["medium"], "")];
        assert_eq!(effort_after(&agy, Agent::Antigravity, "flash", "medium"), "high");
        assert_eq!(effort_after(&agy, Agent::Antigravity, "pro", "high"), "medium");
    }

    #[test]
    fn a_chat_offers_its_own_models_and_efforts_and_nothing_where_both_are_locked() {
        let state = |locked: &str| {
            crate::chat::js::J::parse(&format!(
                r#"{{"options":[{{"id":"model","value":"opus","locked":{locked},"choices":[{{"id":"opus","name":"Opus 5.5","about":"Most capable"}},{{"id":"haiku","name":"Haiku 5.5"}}]}},{{"id":"effort","value":"high","choices":[{{"id":"low","name":"Low","about":"Quick"}},{{"id":"high","name":"High"}}]}},{{"id":"mode","value":"plan","choices":[]}}]}}"#
            ))
            .unwrap()
        };
        let held = Held::of(3, &state("false"), Some(Agent::Claude), "Work".into(), Some("claude@work".into()), None).unwrap();
        let said = |choices: Vec<Choice>| choices.into_iter().map(|choice| format!("{}{}{}", if choice.holds { "*" } else { "" }, choice.name, if choice.about.is_empty() { String::new() } else { format!(" | {}", choice.about) })).collect::<Vec<_>>();
        // What the agent says of a model follows it; of an effort, nothing.
        assert_eq!(said(held.choices(0)), ["*Opus 5.5 | Most capable", "Haiku 5.5"]);
        assert_eq!(said(held.choices(1)), ["Low", "*High"]);
        // A model it may not change shows the one it has alone.
        let locked = Held::of(3, &state("true"), None, String::new(), None, None).unwrap();
        assert_eq!(said(locked.choices(0)), ["*Opus 5.5 | Most capable"]);
        // Neither to change, or no options at all: nothing to open.
        let none = crate::chat::js::J::parse(r#"{"options":[{"id":"model","value":"opus","locked":true,"choices":[{"id":"opus","name":"Opus 5.5"}]},{"id":"mode","value":"plan","choices":[{"id":"plan","name":"Plan"}]}]}"#).unwrap();
        assert!(Held::of(3, &none, None, String::new(), None, None).is_none());
        assert!(Held::of(3, &crate::chat::js::J::parse("{}").unwrap(), None, String::new(), None, None).is_none());
    }

    /// A chat that has a list of `models`, the one it has by its place, and
    /// two efforts; the picker over it, its keys in the models.
    fn over_a_chat(has: &str, models: usize) -> (AgentPicker, impl Fn(&str, usize) -> Held) {
        let told = |has: &str, models: usize| {
            let choices: Vec<String> = (0..models).map(|n| format!(r#"{{"id":"m{n}","name":"Model {n}"}}"#)).collect();
            let state = format!(r#"{{"options":[{{"id":"model","value":"{has}","choices":[{}]}},{{"id":"effort","value":"high","choices":[{{"id":"low","name":"Low"}},{{"id":"high","name":"High"}}]}}]}}"#, choices.join(","));
            Held::of(3, &crate::chat::js::J::parse(&state).unwrap(), Some(Agent::Claude), String::new(), None, None).unwrap()
        };
        let mut picker = AgentPicker::new(Connection::default(), Offers::default(), Use::Fixed, Rect { x: 300, y: 500, width: 200, height: 40 });
        picker.column = Column::Model;
        // In the order the chat tells them: other tests took some.
        picker.used = Default::default();
        *picker.held.get_mut() = Some(told(has, models));
        (picker, told)
    }

    #[test]
    fn the_arrows_only_show_a_chats_values_return_takes_the_one_shown_and_esc_tells_the_chat_nothing() {
        const RETURN: u16 = 0x24;
        const ESCAPE: u16 = 0x35;
        const LEFT: u16 = 0x7b;
        const RIGHT: u16 = 0x7c;
        const DOWN: u16 = 0x7d;
        const UP: u16 = 0x7e;
        let press = |picker: &mut AgentPicker, codes: &[u16]| {
            let mut last = Outcome::Stay;
            for (at, code) in codes.iter().enumerate() {
                last = picker.key_held(&desktop::window::Key { kind: Some(KeyKind::Down), code: *code, ..Default::default() });
                assert!(at + 1 == codes.len() || matches!(last, Outcome::Stay), "{codes:?} at {at}");
            }
            last
        };
        let shown = |picker: &AgentPicker| picker.describe((1280, 1600), 1.).lines().find_map(|line| line.strip_prefix("picker-lit ")).map(str::to_owned);
        // Past two models, and Esc: the chat has the one it had, and the
        // window has nothing to tell it.
        let (mut picker, _) = over_a_chat("m1", 6);
        assert!(matches!(press(&mut picker, &[DOWN, DOWN]), Outcome::Stay));
        assert_eq!(shown(&picker).as_deref(), Some("model Model 3"));
        assert!(picker.describe((1280, 1600), 1.).contains(" chosen Model 1\n"));
        assert!(matches!(press(&mut picker, &[ESCAPE]), Outcome::Close));
        // Return takes the last of them alone.
        let taken = |outcome: Outcome| if let Outcome::Talk(option, value, true) = outcome { format!("{option} {value}") } else { "nothing".into() };
        let (mut picker, _) = over_a_chat("m1", 6);
        assert_eq!(taken(press(&mut picker, &[DOWN, DOWN, RETURN])), "model m3");
        let (mut picker, _) = over_a_chat("m1", 6);
        assert_eq!(taken(press(&mut picker, &[RIGHT, UP, RETURN])), "effort low");
        // Nothing shown, the one it has gone back to, or a column left: it
        // closes, and the chat is told nothing.
        for codes in [&[RETURN][..], &[DOWN, UP, RETURN], &[DOWN, RIGHT, RETURN], &[DOWN, RIGHT, LEFT, RETURN]] {
            let (mut picker, _) = over_a_chat("m1", 6);
            assert!(matches!(press(&mut picker, codes), Outcome::Close), "{codes:?}");
        }
        // At either end it stays; from a model the list does not have it
        // goes to the first.
        let (mut picker, _) = over_a_chat("m1", 3);
        press(&mut picker, &[DOWN, DOWN, DOWN, DOWN]);
        assert_eq!(shown(&picker).as_deref(), Some("model Model 2"));
        press(&mut picker, &[UP, UP, UP, UP, UP]);
        assert_eq!(shown(&picker).as_deref(), Some("model Model 0"));
        let (mut picker, _) = over_a_chat("another", 3);
        press(&mut picker, &[DOWN]);
        assert_eq!(shown(&picker).as_deref(), Some("model Model 0"));
        // The chat offers it no more: the keys are on the one it has, and
        // Return tells it nothing.
        let (mut picker, told) = over_a_chat("m1", 6);
        press(&mut picker, &[DOWN, DOWN, DOWN]);
        picker.held_now(told("m1", 3));
        assert_eq!(shown(&picker), None);
        assert!(matches!(press(&mut picker, &[RETURN]), Outcome::Close));
        // What is shown is in sight, also in a list too long for its place,
        // and clear of the fade at the edges the list goes on past.
        for size in [(1280, 560), (1280, 300)] {
            let (mut picker, _) = over_a_chat("m1", 40);
            for (code, values) in [(DOWN, (2..40).collect::<Vec<_>>()), (UP, (0..39).rev().collect())] {
                for at in values {
                    press(&mut picker, &[code]);
                    picker.reveal(size, 1.);
                    let layout = picker.lay_out(size, 1.);
                    let (band, row) = (layout.band.expect("it scrolls"), layout.models[at].1);
                    assert!(row.y >= band.y && row.y + row.height <= band.y + band.height, "{at}: {row} in {band}");
                    let faded: Vec<_> = picker.more(&layout, 1.).into_iter().filter(|(_, r)| row.y < r.y + r.height && r.y < row.y + row.height).collect();
                    assert!(faded.is_empty(), "{at} at {row} in {band} of {size:?}: {faded:?}");
                }
            }
        }
    }

    /// ⌘1 to ⌘9 take the model of a row as a press on it does, and only those
    /// rows say a key.
    #[test]
    fn the_first_nine_models_are_taken_by_their_number() {
        let (mut picker, _) = over_a_chat("m1", 12);
        let mut taken = |row: usize| if let Some(Outcome::Talk(option, value, _)) = picker.number(row) { format!("{option} {value}") } else { "nothing".into() };
        assert_eq!([taken(2), taken(8), taken(40)], ["model m2", "model m8", "nothing"]);
        assert!(picker.models_show() && !AgentPicker::new(Connection::default(), Offers::default(), Use::Choose, Rect::default()).models_show());
        assert_eq!(key_of_row(Column::Model, 8), super::super::shortcuts::label(Command::LastTerminal));
        assert_eq!([key_of_row(Column::Model, 9), key_of_row(Column::Effort, 0)], ["", ""]);
    }

    /// Each in its row under the efforts, with what it costs in its tip: a
    /// press turns it, and it stays so until the chat tells of it, whatever
    /// else the chat tells first.
    #[test]
    fn what_a_chat_switches_on_and_off_is_turned_in_its_row_and_stays_so_until_the_chat_tells_it() {
        let told = |[thinks, fast, many]: [&str; 3]| {
            let switch = |id: &str, name: &str, value: &str, about: &str| format!(r#"{{"id":"{id}","name":"{name}","value":"{value}","choices":[{{"id":"on","name":"On","about":"{about}"}},{{"id":"off","name":"Off"}}]}}"#);
            let state = format!(r#"{{"options":[{{"id":"model","value":"opus","choices":[{{"id":"opus","name":"Opus"}}]}},{},{},{}]}}"#, switch("ultracode", "Ultracode", many, "Uses more"), switch("thinking", "Thinking", thinks, ""), switch("fast", "Fast Mode", fast, "Costs more"));
            Held::of(3, &crate::chat::js::J::parse(&state).unwrap(), Some(Agent::Claude), String::new(), None, None).unwrap()
        };
        let size = (1280, 1600);
        let mut picker = AgentPicker::new(Connection::default(), Offers::default(), Use::Fixed, Rect { x: 300, y: 500, width: 200, height: 40 });
        *picker.held.get_mut() = Some(told(["on", "off", "off"]));
        let shown = |picker: &AgentPicker| picker.describe(size, 1.).lines().filter(|line| ["picker-thinking ", "picker-fast ", "picker-ultracode "].iter().any(|row| line.starts_with(row))).map(|line| format!("{}{}", line.split_once(" | ").unwrap().1, if line.contains(" on |") { ": on" } else { "" })).collect::<Vec<_>>();
        let thinks = format!("Thinking {THINKING_KEY}: on");
        assert_eq!(shown(&picker), [thinks.as_str(), "Fast Mode", "Ultracode"]);
        let press = |picker: &mut AgentPicker, at: usize| {
            let layout = picker.lay_out(size, 1.);
            let r = layout.switches[at];
            let mouse = window::Mouse { kind: MouseKind::Down, button: 0, x: f64::from(r.x + 20), y: f64::from(r.y + r.height / 2), modifiers: 0, clicks: 1 };
            let tip = picker.tip(mouse.x, mouse.y, size, 1.);
            let Outcome::Talk(option, value, false) = picker.mouse(&mouse, &layout, 1.) else { panic!("it says nothing to the chat") };
            (option, value, tip)
        };
        assert_eq!(press(&mut picker, 1), ("fast".into(), "on".into(), Some("Costs more".into())));
        assert_eq!(press(&mut picker, 2), ("ultracode".into(), "on".into(), Some("Uses more".into())));
        // The chat tells something else first: what was pressed holds.
        picker.held_now(told(["off", "off", "off"]));
        assert_eq!(shown(&picker), [&format!("Thinking {THINKING_KEY}"), "Fast Mode: on", "Ultracode: on"]);
        // It has the one, and the other not yet; then it was not given.
        picker.held_now(told(["off", "on", "off"]));
        assert_eq!(shown(&picker)[1..], ["Fast Mode: on", "Ultracode: on"]);
        picker.held_now(told(["off", "off", "on"]));
        assert_eq!(shown(&picker)[1..], ["Fast Mode", "Ultracode: on"]);
        picker.held_now(told(["off", "off", "off"]));
        assert_eq!(shown(&picker)[1..], ["Fast Mode", "Ultracode"]);
    }

    // Codex offline or newly installed tells its chat no models: the chip
    // and /model open on what a start of Codex offers, in Codex's words,
    // and say so; never on nothing.
    #[test]
    fn a_codex_chat_that_told_no_models_offers_what_a_start_offers_and_says_so() {
        let state = crate::chat::js::J::parse(r#"{"options":[{"id":"model","value":"gpt-6.3-astra","shown":"gpt-6.3-astra","choices":[]},{"id":"mode","value":"edits","choices":[]}]}"#).unwrap();
        let start = [model("gpt-6.3-astra", "GPT-6.3-Astra", &["low", "high", "xhigh"], "low"), model("gpt-6.2-sol", "GPT-6.2-Sol", &["medium"], "")];
        let held = Held::of(4, &state, Some(Agent::Codex), String::new(), None, Some(&start)).unwrap();
        let said = |choices: Vec<Choice>| choices.into_iter().map(|choice| format!("{}{}", if choice.holds { "*" } else { "" }, choice.name)).collect::<Vec<_>>();
        assert_eq!(said(held.choices(0)), ["*GPT-6.3-Astra", "GPT-6.2-Sol"]);
        assert_eq!(said(held.choices(1)), ["Low", "High", "Extra High"]);
        assert_eq!(held.instead_words().as_deref(), Some("Codex told no models: these are what a start offers."));
        // While they are asked, and where a start knows none, it says so.
        let asking = Held::of(4, &state, Some(Agent::Codex), String::new(), None, None).unwrap();
        assert_eq!((asking.choices(0).len(), asking.instead), (0, Some(Instead::Asking)));
        assert_eq!(Held::of(4, &state, Some(Agent::Codex), String::new(), None, Some(&[])).unwrap().instead, Some(Instead::Nothing));
        // The start picker names the levels the same way.
        assert_eq!(said(effort_choices(&start, Agent::Codex, "gpt-6.3-astra", "")), ["*Default", "Low", "High", "Extra High"]);
    }

    #[test]
    fn the_line_under_the_columns_says_what_a_profile_starts_with_cut_where_it_ends_and_what_a_chat_goes_without() {
        let profile = |id: &str, agent: Agent, arguments: &str, environment: &[&str]| Profile { id: id.into(), agent, title: agent.title().into(), name: String::new(), arguments: arguments.into(), home: String::new(), model: String::new(), effort: String::new(), environment: environment.iter().map(|name| (*name).to_owned()).collect(), program: String::new(), sign_in: String::new(), usage_of: String::new(), ..Profile::default() };
        let long = format!("--add-dir {}", "/srv/shared/projects/orbit ".repeat(8));
        let profiles = vec![
            profile("claude", Agent::Claude, "--chrome", &[]),
            profile("claude@long", Agent::Claude, &long, &["HTTPS_PROXY", "NOTE"]),
            profile("codex", Agent::Codex, "--search", &["OPENAI_BASE_URL"]),
            profile("pi", Agent::Pi, "", &[]),
        ];
        let offers = Offers { profiles: Some(profiles), chats: vec![Agent::Codex.chat_name().to_owned(), Agent::Claude.chat_name().to_owned()], ..Offers::default() };
        let mut picker = AgentPicker::new(Connection::default(), offers, Use::Open { wide: true }, Rect::default());
        let line = |picker: &mut AgentPicker, at: usize| {
            picker.at = Row::Account(at);
            let layout = picker.lay_out((2720, 1700), 2.);
            let starts = picker.starts_with(&layout, 2.).expect("the line");
            assert!(starts.own_rect.x >= starts.label.x + starts.label.width && layout.edit.is_some_and(|edit| starts.after_rect.x + starts.after_rect.width <= edit.x), "in order, before Edit Profile…");
            (starts.own, starts.cut, starts.after, starts.chat)
        };
        assert_eq!(line(&mut picker, 0), ("--chrome".into(), false, String::new(), false));
        assert_eq!(line(&mut picker, 1), (long.trim().to_owned(), true, "· 2 variables".into(), false));
        assert_eq!(line(&mut picker, 3), (String::new(), false, "no extra arguments".into(), false));
        // As a chat: Codex's goes without its arguments, Claude Code's not.
        picker.chat = true;
        assert_eq!(line(&mut picker, 2), ("--search".into(), false, "· 1 variable · not in a chat".into(), true));
        assert_eq!(line(&mut picker, 0), ("--chrome".into(), false, String::new(), false));
        // Its tip says all: the arguments, the variables by name, and what
        // a chat goes without.
        picker.at = Row::Account(2);
        let layout = picker.lay_out((2720, 1700), 2.);
        let line = layout.starts.unwrap();
        let tip = picker.tip(f64::from(line.x + 40), f64::from(line.y + line.height / 2), (2720, 1700), 2.);
        assert_eq!(tip.as_deref(), Some("--search\nVariables: OPENAI_BASE_URL\nA chat with Codex takes no arguments: open it in a Terminal to use them."));
        let edit = layout.edit.unwrap();
        assert_eq!(picker.tip(f64::from(edit.x + 4), f64::from(edit.y + 4), (2720, 1700), 2.).as_deref(), Some("Opens this profile in Agents"));
        // In a Terminal, nothing: the row of the shell has no line to say.
        picker.at = Row::Shell;
        let layout = picker.lay_out((2720, 1700), 2.);
        assert!(picker.starts_with(&layout, 2.).is_none() && layout.edit.is_none());
    }

    #[test]
    fn a_profile_told_anew_starts_under_the_plus_as_it_is_told_unless_another_model_or_effort_was_chosen_in_it() {
        let work = |model: &str, effort: &str, name: &str| Profile { id: "claude@work".into(), agent: Agent::Claude, title: format!("Claude Code · {name}"), name: name.into(), arguments: String::new(), home: String::new(), model: model.into(), effort: effort.into(), environment: vec![], program: String::new(), sign_in: String::new(), usage_of: String::new(), ..Profile::default() };
        let offers = |profile: Profile| Offers { profiles: Some(vec![profile]), ..Offers::default() };
        let mut picker = AgentPicker::new(Connection::default(), offers(work("claude-haiku-5-5", "high", "Work")), Use::Open { wide: true }, Rect::default());
        picker.at = Row::Account(0);
        picker.at_set_up();
        let held = |picker: &AgentPicker| (picker.model.clone(), picker.effort.clone());
        assert_eq!(held(&picker), ("claude-haiku-5-5".into(), "high".into()));
        // Told anew without them, as its computer has it now: it starts so.
        picker.take_listed(offers(work("", "", "Work")));
        assert_eq!(held(&picker), (String::new(), String::new()));
        picker.take_listed(offers(work("claude-opus-5-5", "low", "Work")));
        assert_eq!(held(&picker), ("claude-opus-5-5".into(), "low".into()));
        // What was chosen in it holds, whatever is told of the profile.
        picker.model = "claude-haiku-5-5".into();
        picker.take_listed(offers(work("", "", "Work Two")));
        assert_eq!(held(&picker), ("claude-haiku-5-5".into(), "low".into()));
        // Under the composer what is chosen is the page's: it stays.
        let mut picker = AgentPicker::new(Connection::default(), offers(work("claude-haiku-5-5", "high", "Work")), Use::Choose, Rect::default());
        picker.at = Row::Account(0);
        picker.at_set_up();
        picker.take_listed(offers(work("", "", "Work")));
        assert_eq!(held(&picker), ("claude-haiku-5-5".into(), "high".into()));
        assert_eq!(picker.chosen(), Chosen { profile: Some("claude@work".into()), model: "claude-haiku-5-5".into(), effort: "high".into() });
    }

    /// Work as it is set up, highlighted in the wide card under "+" of a
    /// computer that keeps a start's choice to that start, or does not.
    fn on_work(set_up: (&str, &str), defaults: bool) -> AgentPicker {
        let connection = Connection::default();
        connection.listed("claude", vec![model("claude-opus-5-5", "Opus 5.5", &["low", "high"], ""), model("claude-haiku-5-5", "Haiku 5.5", &[], "")]);
        let mut picker = AgentPicker::new(connection, Offers { defaults, ..work_as(set_up) }, Use::Open { wide: true }, Rect { x: 1200, y: 88, width: 56, height: 56 });
        picker.at = Row::Account(0);
        picker.at_set_up();
        picker
    }

    fn work_as((model, effort): (&str, &str)) -> Offers {
        let work = Profile { id: "claude@work".into(), agent: Agent::Claude, title: "Claude Code · Work".into(), name: "Work".into(), model: model.into(), effort: effort.into(), ..Profile::default() };
        Offers { profiles: Some(vec![work]), defaults: true, ..Offers::default() }
    }

    /// The tick is pressed, and the window shows at once what it asks for.
    fn tick(picker: &mut AgentPicker) -> (String, String) {
        let Outcome::Default { profile, model, effort } = picker.press_default() else { panic!("no tick") };
        assert_eq!(profile, "claude@work");
        picker.take_listed(work_as((&model, &effort)));
        (model, effort)
    }

    #[test]
    fn the_tick_makes_what_is_chosen_the_profiles_own_and_taken_off_gives_back_what_it_had() {
        let two = |model: &str, effort: &str| (model.to_owned(), effort.to_owned());
        let held = |picker: &AgentPicker| (picker.model.clone(), picker.effort.clone());
        let mut picker = on_work(("claude-opus-5-5", "low"), true);
        assert_eq!(picker.default_ticked(), Some(true));
        // Off where another is chosen; pressed, that is the profile's own,
        // and another after it too.
        picker.effort = "high".into();
        assert_eq!(picker.default_ticked(), Some(false));
        assert_eq!(tick(&mut picker), two("claude-opus-5-5", "high"));
        assert_eq!(picker.default_ticked(), Some(true));
        picker.set_model("claude-haiku-5-5".into());
        assert_eq!(picker.default_ticked(), Some(false));
        assert_eq!(tick(&mut picker), two("claude-haiku-5-5", ""));
        // Taken off, it has what it had as the picker opened, and what is
        // chosen stays chosen.
        assert_eq!(tick(&mut picker), two("claude-opus-5-5", "low"));
        assert_eq!((picker.default_ticked(), held(&picker)), (Some(false), two("claude-haiku-5-5", "")));
        // A computer that did not keep it tells what holds there.
        tick(&mut picker);
        picker.take_listed(work_as(("claude-opus-5-5", "low")));
        assert_eq!((picker.default_ticked(), held(&picker)), (Some(false), two("claude-haiku-5-5", "")));
        // Its own taken off before anything was given it: it has neither.
        let mut picker = on_work(("claude-opus-5-5", "low"), true);
        assert_eq!(tick(&mut picker), two("", ""));
        assert_eq!((picker.default_ticked(), held(&picker)), (Some(false), two("claude-opus-5-5", "low")));
        assert_eq!(tick(&mut picker), two("claude-opus-5-5", "low"));
    }

    #[test]
    fn the_tick_stands_where_there_is_a_default_to_make_and_nothing_moves_as_it_comes() {
        let size = (2720, 1700);
        let mut picker = on_work(("", ""), true);
        // The agent's own choice, which is the profile's already.
        let before = picker.lay_out(size, 2.);
        assert!(picker.default_ticked().is_none() && before.tick.is_none());
        picker.set_model("claude-opus-5-5".into());
        let after = picker.lay_out(size, 2.);
        let (tick, line) = (after.tick.unwrap(), after.starts.unwrap());
        assert_eq!((after.card, after.starts, after.models.last().unwrap().1), (before.card, before.starts, before.models.last().unwrap().1));
        assert_eq!((tick.x, tick.width, tick.y + tick.height), (line.x, line.width, line.y));
        assert!(after.effort.unwrap().y + after.effort.unwrap().height == tick.y && before.effort.unwrap().y + before.effort.unwrap().height == line.y);
        assert!(picker.describe(size, 2.).contains(&format!("\ncheck picker-default {tick} off Make This the Default for Work\n")), "{}", picker.describe(size, 2.));
        // A computer that writes a start's choice into the profile by
        // itself has none, nor room for it.
        let mut older = on_work(("", ""), false);
        older.set_model("claude-opus-5-5".into());
        let without = older.lay_out(size, 2.);
        assert!(older.default_ticked().is_none() && without.tick.is_none() && matches!(older.press_default(), Outcome::Stay));
        assert!(without.card.height < after.card.height, "{} {}", without.card, after.card);
        // The keys leave it where it goes.
        picker.column = Column::Effort;
        picker.effort = "high".into();
        picker.step(1);
        assert_eq!(picker.door, Some(Door::Default));
        picker.take_listed(Offers { defaults: false, ..work_as(("", "")) });
        assert_eq!(picker.door, None);
    }

    /// The card under "+" of a computer with Claude Code, Codex and an
    /// Antigravity nobody is signed in to, its agents as chats: Claude Code
    /// highlighted, in a window of 1360 by 850 points at two pixels to one.
    fn under_plus() -> AgentPicker {
        let profile = |id: &str, agent: Agent| Profile { id: id.into(), agent, title: agent.title().into(), name: String::new(), arguments: String::new(), home: String::new(), model: String::new(), effort: String::new(), environment: vec![], program: String::new(), sign_in: String::new(), usage_of: String::new(), ..Profile::default() };
        let connection = Connection::default();
        connection.keep("agy", Some(Told::Problem(Problem::SignedOut)), None);
        let offers = Offers { profiles: Some(vec![profile("claude", Agent::Claude), profile("codex", Agent::Codex), profile("agy", Agent::Antigravity)]), chats: vec![Agent::Claude.chat_name().to_owned()], resume: true, browser: true, ..Offers::default() };
        let mut picker = AgentPicker::new(connection, offers, Use::Open { wide: false }, Rect { x: 1200, y: 88, width: 56, height: 56 });
        picker.at = Row::Account(0);
        picker
    }

    #[test]
    fn a_press_just_as_the_rows_move_starts_nothing_and_one_after_it_what_stands_there() {
        let size = (2720, 1700);
        let mut picker = under_plus();
        let all = picker.offers.clone();
        // Before the computer told that it has conversations to resume.
        picker.take_listed(Offers { resume: false, ..all.clone() });
        let place = |picker: &AgentPicker, row: Row| picker.lay_out(size, 2.).rows.iter().find(|(at, _)| *at == row).unwrap().1;
        let r = place(&picker, Row::Browser);
        let press = window::Mouse { kind: MouseKind::Down, button: 0, x: f64::from(r.x + 40), y: f64::from(r.y + r.height / 2), modifiers: 0, clicks: 1 };
        picker.take_listed(all.clone());
        assert_eq!(place(&picker, Row::Resume).y, r.y);
        let layout = picker.lay_out(size, 2.);
        // Pressed as they moved, however long laying them out took here.
        assert!(picker.moved.is_some());
        picker.moved = Some(Instant::now());
        assert!(matches!(picker.mouse(&press, &layout, 2.), Outcome::Stay));
        // The same again moves nothing, and holds no press.
        picker.moved = None;
        picker.take_listed(all);
        assert!(picker.moved.is_none());
        assert!(!matches!(picker.mouse(&press, &layout, 2.), Outcome::Stay));
    }

    /// The lines of its scene that begin so.
    fn told<'a>(scene: &'a str, start: &str) -> Vec<&'a str> {
        scene.lines().filter(|line| line.starts_with(start)).collect()
    }

    #[test]
    fn under_the_plus_every_profile_has_its_arrow_while_slim_and_the_list_ends_in_new_profile_and_agents() {
        let size = (2720, 1700);
        let mut picker = under_plus();
        let scene = picker.describe(size, 2.);
        // Terminal, Resume a Conversation… and the Browser, then the three
        // profiles: a › on each but Antigravity's, whose end says Sign in.
        let rows = told(&scene, "pick ");
        assert!(rows[1].ends_with(" Resume a Conversation…") || rows[1].contains(" Resume a Conversation… | "), "{scene}");
        assert_eq!(told(&scene, "picker-go ").iter().map(|line| line.split(' ').nth(1).unwrap()).collect::<Vec<_>>(), ["3", "4"], "{scene}");
        assert_eq!(told(&scene, "picker-left 5 "), ["picker-left 5 sign-in"]);
        // After a rule, New Profile… and Agents…, rows of the list as high
        // as the others: the foot says how agents open, and nothing else.
        let layout = picker.lay_out(size, 2.);
        let (last, add, agents) = (layout.rows.last().unwrap().1, layout.add.unwrap(), layout.agents.unwrap());
        assert!(layout.rules.last().is_some_and(|rule| rule.y > last.y + last.height && rule.y < add.y), "{:?}", layout.rules);
        assert_eq!((add.height, agents.height, agents.y, add.x, add.width), (last.height, last.height, add.y + 70, last.x, last.width));
        assert!(agents.y + agents.height <= layout.foot.y && layout.open.is_none() && layout.open_as.is_some(), "{scene}");
        assert!(scene.contains(&format!("\nbutton picker-add {add} New Profile…\n")) && scene.contains(&format!("\nbutton picker-agents {agents} Agents…\n")), "{scene}");
        // The arrows reach both past the last profile, Agents… the last;
        // ↑ comes back.
        picker.at = Row::Account(2);
        picker.step(1);
        assert_eq!(picker.door, Some(Door::New));
        picker.step(1);
        assert!(picker.describe(size, 2.).contains("\npicker-keys agents\n"));
        picker.step(1);
        assert_eq!(picker.door, Some(Door::Agents));
        picker.step(-1);
        assert_eq!(picker.door, Some(Door::New));
        picker.step(-1);
        assert_eq!((picker.door, picker.at), (None, Row::Account(2)));
        // Wide: no ›, the meters and Open, the card's one blue, with its
        // key; Agents… is still the last row of the list.
        picker.widen_on(Row::Account(0));
        let scene = picker.describe(size, 2.);
        assert!(scene.starts_with("agent-picker open wide ") && told(&scene, "picker-go ").is_empty(), "{scene}");
        let layout = picker.lay_out(size, 2.);
        let open = layout.open.unwrap();
        assert!(scene.contains(&format!("\nbutton picker-open {open} Open {}\n", crate::app::look::RETURN_KEY)) && layout.agents.is_some(), "{scene}");
        let theme = Theme::named("dark").unwrap();
        let mut marks = Vec::new();
        picker.draw(size, 2., &theme, &mut marks);
        // The caret of the search field aside, in its head.
        let blue: Vec<(i32, i32)> = marks.iter().filter_map(|mark| match *mark {
            Mark::Rect { x, y, color, .. } if color == tint(theme.blue(), 0xff) && y >= layout.head.y + layout.head.height => Some((x, y)),
            _ => None,
        }).collect();
        assert_eq!(blue, [(open.x, open.y)]);
        // A row that is no profile makes it slim again: the arrows on the
        // Browser, and past the last profile on New Profile….
        picker.step(-1);
        assert!(picker.at == Row::Browser && picker.use_ == (Use::Open { wide: false }));
        picker.widen_on(Row::Account(2));
        picker.step(1);
        assert!(picker.door == Some(Door::New) && picker.use_ == (Use::Open { wide: false }));
        // Under the composer no Agents… and no ›: New Profile… and Edit
        // Profile… are its doors, the pane of no profile says nothing.
        let mut picker = under_plus();
        picker.use_ = Use::Choose;
        picker.at = Row::Shell;
        let scene = picker.describe(size, 2.);
        assert!(!scene.contains("\nbutton picker-agents ") && told(&scene, "picker-go ").is_empty() && scene.contains("\nbutton picker-add "), "{scene}");
        assert_eq!(told(&scene, "picker-pane ").len(), 1, "{scene}");
        assert!(told(&scene, "picker-pane ")[0].split(' ').count() == 5, "{scene}");
    }

    #[test]
    fn the_keys_of_a_terminal_and_of_resume_are_the_menus_own_and_a_row_has_no_cap_where_its_command_has_none() {
        use crate::app::shortcuts::{self, Keymap};
        let size = (2720, 1700);
        let picker = under_plus();
        let theme = Theme::named("dark").unwrap();
        let caps = |picker: &AgentPicker| {
            let mut marks = Vec::new();
            picker.draw(size, 2., &theme, &mut marks);
            marks.iter().filter_map(|mark| match mark {
                Mark::Label { text, style: Style::Age, .. } => Some(text.to_string()),
                _ => None,
            }).collect::<Vec<_>>()
        };
        let (terminal, resume) = (shortcuts::label(Command::NewTerminal), shortcuts::label(Command::ResumeConversation));
        assert!(!terminal.is_empty() && !resume.is_empty());
        assert_eq!(caps(&picker), [terminal.clone(), resume.clone()]);
        assert_eq!(picker.row_words(Row::Shell), format!("Terminal | {terminal}"));
        // Its keys given to nothing: the row says none, and has no cap.
        let chord = shortcuts::now().keys(Command::NewTerminal)[0].clone();
        shortcuts::set(Keymap::of(&[shortcuts::unbound(&chord)], &[]));
        assert_eq!(caps(&picker), std::slice::from_ref(&resume));
        assert_eq!(picker.row_words(Row::Shell), "Terminal");
        assert_eq!(picker.row_words(Row::Resume), format!("Resume a Conversation… | {resume}"));
        shortcuts::set(Keymap::default());
    }

    #[test]
    fn the_end_of_an_accounts_row_says_each_state_of_its_plan_and_nothing_only_where_none_is_coming() {
        use crate::usage::{Kind, Usage, Window};
        let usage = |used: f32| Usage { plan: "Max".into(), windows: vec![Window { kind: Kind::Week, scope: String::new(), used, resets: None, binds: false }], ..Default::default() };
        // Asked for the first time: the ring's track alone.
        assert_eq!(left_by(None, true, Agent::Claude), Left::Asking);
        // Read: the share of the window shown, in its tone, while it is
        // asked anew too.
        assert_eq!(left_by(Some(Told::Left(usage(76.), Some(0))), true, Agent::Claude), Left::Share(24., Tone::Warning, None));
        assert_eq!(left_by(Some(Told::Left(usage(10.), Some(0))), false, Agent::Codex), Left::Share(90., Tone::Plain, None));
        // Signed out; on a key of its own.
        assert_eq!(left_by(Some(Told::Problem(Problem::SignedOut)), false, Agent::Antigravity), Left::Words("Sign in"));
        assert_eq!(left_by(Some(Told::Problem(Problem::Unsupported)), false, Agent::Pi), Left::Words("Its own key"));
        // An agent that tells no plan, a reading that failed or none that
        // came, a plan with no window to show: nothing, unless it is being
        // asked again.
        for told in [Some(Told::Problem(Problem::Unsupported)), Some(Told::Problem(Problem::Failed("no answer".into()))), Some(Told::Problem(Problem::NotInstalled)), None, Some(Told::Left(usage(10.), None))] {
            assert_eq!(left_by(told.clone(), false, Agent::Codex), Left::Nothing, "{told:?}");
        }
        assert_eq!(left_by(Some(Told::Problem(Problem::Failed("no answer".into()))), true, Agent::Codex), Left::Asking);
        assert_eq!(["asking", "warning", "sign-in", "own-key", "nothing"], [Left::Asking, Left::Share(1., Tone::Warning, None), Left::Words("Sign in"), Left::Words("Its own key"), Left::Nothing].map(|left| left_state(&left)));
    }

    #[test]
    fn a_window_is_called_short_in_a_meter() {
        use crate::usage::{Kind, Window};
        let window = |kind, scope: &str| Window { kind, scope: scope.into(), used: 10., resets: None, binds: false };
        assert_eq!(short_name(&window(Kind::FiveHours, "")), "5 h");
        assert_eq!(short_name(&window(Kind::Week, "")), "Week");
        assert_eq!(short_name(&window(Kind::Week, "Opus")), "Opus");
        assert_eq!(short_name(&window(Kind::Month, "GPT-6")), "GPT-6");
    }
}

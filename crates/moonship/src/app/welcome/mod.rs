//! The Welcome page: a person's first minutes, from a fresh install to an
//! agent at work. A sheet over the window with its steps on the left, each
//! said done or open, and the one chosen on the right: the agents found and
//! how to get one, chat or terminal, the look, alerts, the `moonship`
//! command, a first project, other devices. Every step can be skipped; the
//! page says how many are done, shows itself at a first start only, and
//! comes back from Help › Welcome… and from where an agent is missing.
pub mod bring;
pub mod catalogue;
pub mod command;
pub mod state;

use super::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    look::{self as the, Kind, State},
    marks,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::{DARK, LIGHT, OLED, Rgb, Theme, scale},
};
use crate::agents::Agent;
use crate::updates::{Entry, State as Goes};
use bring::Source;
use desktop::window::{Event, KeyKind, MouseKind, Pointer, Waker, modifiers};
pub use state::{STEPS, Step};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Sizes, in points.
const WIDE: f64 = 940.;
const HIGH: f64 = 700.;
const MARGIN: f64 = 24.;
const HEAD: f64 = 76.;
const FOOT: f64 = 64.;
const RAIL: f64 = 212.;
const RAIL_SLIM: f64 = 56.;
/// What a line of code leaves after it for its Copy.
const COPY: f64 = 30.;
const STEP_ROW: f64 = 40.;
const PAD: f64 = 32.;
const BUTTON: f64 = 28.;
const ROW: f64 = 60.;

/// What an agent of the table is on the computer in front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Is {
    /// Installed; its version and sign-in not read yet.
    Checking,
    /// Installed, and signed in or needing no sign-in Moonship can tell.
    Ready,
    SignedOut,
    Missing,
    /// It is being installed: in a Terminal that is open, or as its
    /// computer keeps it (`Found::install`).
    Installing,
    /// Installed, where whether it is signed in cannot be told without
    /// starting it: an agent that speaks ACP alone.
    Found,
}

impl Is {
    /// Whether the agent is on the computer, ready or not.
    fn here(self) -> bool {
        matches!(self, Is::Ready | Is::Found)
    }
}

/// Whether an agent is one of the more, under the fold: one that speaks
/// ACP alone.
fn more(agent: Agent) -> bool {
    matches!(agent, Agent::Acp(_))
}

#[derive(Clone, Debug)]
pub struct Found {
    pub agent: Agent,
    pub is: Is,
    /// Its version, its plan, and where its program is, as a person reads them.
    pub version: String,
    pub plan: String,
    pub at: String,
    /// How its install stands, or why it did not go through, where its
    /// computer keeps it.
    pub install: Option<Entry>,
}

/// Whether the system lets Moonship post alerts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alerts {
    Unavailable,
    NotAsked,
    Asking,
    Granted,
    Denied,
}

/// What the window knows that the page shows.
pub struct Now<'a> {
    pub agents: Vec<Found>,
    /// The profiles were not listed yet.
    pub listing: bool,
    pub settings: &'a crate::settings::Settings,
    pub remembered: (Theme, Theme),
    pub alerts: Alerts,
    pub projects: usize,
    pub computers: usize,
    /// The computer in front is this one, where installs run.
    pub here: bool,
    /// Its computer runs installs itself and keeps how each stands: none
    /// needs a Terminal in front.
    pub keeps: bool,
    /// Which step what turns is at.
    pub turned: u8,
    pub place: String,
}

/// How a theme tile writes the theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Auto,
    Light,
    Dark,
    Oled,
}

const LOOKS: [Look; 4] = [Look::Auto, Look::Light, Look::Dark, Look::Oled];

impl Look {
    fn title(self) -> &'static str {
        match self {
            Look::Auto => "System",
            Look::Light => "Light",
            Look::Dark => "Dark",
            Look::Oled => "OLED",
        }
    }
    fn word(self) -> &'static str {
        match self {
            Look::Auto => "auto",
            Look::Light => "light",
            Look::Dark => "dark",
            Look::Oled => "oled",
        }
    }
    /// What the tile says under its name.
    fn about(self) -> &'static str {
        match self {
            Look::Auto => "As the system is",
            Look::Light => "Bright and crisp",
            Look::Dark => "Easy on the eyes",
            Look::Oled => "True black",
        }
    }
    /// The setting's value, with the themes of each kind chosen before.
    pub fn value(self, (light, dark): (Theme, Theme)) -> String {
        match self {
            Look::Auto => format!("{}/{}", light.name, if dark.is_dark() { dark.name } else { DARK.name }),
            Look::Light => LIGHT.name.to_owned(),
            Look::Dark => DARK.name.to_owned(),
            Look::Oled => OLED.name.to_owned(),
        }
    }
    /// The one the settings hold, where one does.
    fn of(theme: (Theme, Theme)) -> Option<Look> {
        match theme {
            (light, dark) if light != dark => Some(Look::Auto),
            (one, _) if one.name == LIGHT.name => Some(Look::Light),
            (one, _) if one.name == DARK.name => Some(Look::Dark),
            (one, _) if one.name == OLED.name => Some(Look::Oled),
            _ => None,
        }
    }
}

/// What can be pressed.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Close,
    Step(Step),
    Back,
    Next,
    Install(Agent),
    /// The Terminal of an install that asks something, to answer it there.
    Answer(Agent),
    /// What an install that did not go through printed.
    Output(Agent),
    CopyLine(Agent),
    SignIn(Agent),
    AgentsPage,
    OpenAs(bool),
    Theme(Look),
    Bring(Source),
    Font,
    Smaller,
    Larger,
    AlertsOn,
    AlertSettings,
    Sounds,
    InstallCommand,
    CopyPath,
    AddLine,
    Skill,
    OpenFolder,
    Folder(usize),
    AddFolders,
    AddComputer,
    ConnectPhone,
    /// The fold of more agents.
    More,
}

impl Part {
    /// Its name on the seam, after `welcome-button `.
    fn word(&self) -> String {
        match self {
            Part::Close => "close".into(),
            Part::Step(step) => format!("step-{}", step.word()),
            Part::Back => "back".into(),
            Part::Next => "next".into(),
            Part::Install(agent) => format!("install-{}", agent.name()),
            Part::Answer(agent) => format!("answer-{}", agent.name()),
            Part::Output(agent) => format!("output-{}", agent.name()),
            Part::CopyLine(agent) => format!("copy-{}", agent.name()),
            Part::SignIn(agent) => format!("sign-in-{}", agent.name()),
            Part::AgentsPage => "agents-page".into(),
            Part::OpenAs(chat) => format!("open-as-{}", if *chat { "chat" } else { "terminal" }),
            Part::Theme(look) => format!("theme-{}", look.word()),
            Part::Bring(from) => format!("bring-{}", from.word()),
            Part::Font => "font".into(),
            Part::Smaller => "smaller".into(),
            Part::Larger => "larger".into(),
            Part::AlertsOn => "alerts-on".into(),
            Part::AlertSettings => "alert-settings".into(),
            Part::Sounds => "sounds".into(),
            Part::InstallCommand => "install-command".into(),
            Part::CopyPath => "copy-path".into(),
            Part::AddLine => "add-line".into(),
            Part::Skill => "skill".into(),
            Part::OpenFolder => "open-folder".into(),
            Part::Folder(at) => format!("folder-{at}"),
            Part::AddFolders => "add-folders".into(),
            Part::AddComputer => "add-computer".into(),
            Part::ConnectPhone => "connect-phone".into(),
            Part::More => "more-agents".into(),
        }
    }
}

/// What the window does for the page.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    Stay,
    Close,
    Install(Agent),
    Answer(Agent),
    Output(Agent),
    SignIn(Agent),
    AgentsPage,
    Write(&'static str, String),
    /// The menu of fonts, under the control.
    FontMenu(Rect),
    AskAlerts,
    AlertSettings,
    Copy(String),
    InstallCommand,
    AddLine,
    Skill,
    OpenFolder,
    AddFolders(Vec<String>),
    AddComputer,
    ConnectPhone,
}

/// A folder agents worked in lately, from their conversations.
#[derive(Clone, Debug, PartialEq)]
pub struct Recent {
    pub folder: String,
    pub conversations: usize,
    pub agents: Vec<Agent>,
    pub used: u64,
}

/// A job beside the window, and what it came to.
enum Job<T> {
    Idle,
    Waiting(mpsc::Receiver<T>),
    Done(T),
}

impl<T> Job<T> {
    fn start(work: impl FnOnce() -> T + Send + 'static, waker: &Waker, name: &str) -> Job<T>
    where
        T: Send + 'static,
    {
        let (tx, rx) = mpsc::channel();
        let waker = waker.clone();
        match std::thread::Builder::new().name(name.into()).spawn(move || {
            if tx.send(work()).is_ok() {
                waker.wake();
            }
        }) {
            Ok(_) => Job::Waiting(rx),
            Err(_) => Job::Idle,
        }
    }
    /// Takes the answer, if it came: whether it did.
    fn poll(&mut self) -> bool {
        let Job::Waiting(rx) = self else { return false };
        match rx.try_recv() {
            Ok(answer) => {
                *self = Job::Done(answer);
                true
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                *self = Job::Idle;
                true
            }
            Err(mpsc::TryRecvError::Empty) => false,
        }
    }
    fn done(&self) -> Option<&T> {
        match self {
            Job::Done(answer) => Some(answer),
            _ => None,
        }
    }
    fn waiting(&self) -> bool {
        matches!(self, Job::Waiting(_))
    }
}

/// The settings to write that taking a terminal's came to, or why not.
type Taken = Result<Vec<(&'static str, String)>, String>;

/// A line's words, their face and their ink.
type Line<'w> = (&'w str, Style, fn(&Theme) -> Rgb);
/// A button: what it is, its words and its look.
type Button<'w> = Option<(Part, &'w str, Face)>;
/// Words at a row's end, in their ink.
type End<'w> = Option<(&'w str, fn(&Theme) -> Rgb)>;

/// What the command step read: the command, and the skill's state.
pub type CommandRead = (Option<command::Command>, Option<crate::agents::SetUp>);

pub struct Welcome {
    pub step: Step,
    pub state: state::State,
    hover: Option<Part>,
    pressed: Option<Part>,
    focus: Option<Part>,
    /// How far the detail is scrolled, in points.
    top: f64,
    looked: Job<bring::Found>,
    taking: Option<(Source, Job<Taken>)>,
    taken: Vec<(Source, Result<Vec<String>, String>)>,
    read: Job<CommandRead>,
    /// What the last press on the command step came to.
    pub command_said: Option<Result<String, String>>,
    pub recent: Option<Result<Vec<Recent>, String>>,
    pub ticked: Vec<String>,
    pub adding: bool,
    pub added: Option<Result<usize, String>>,
    copied: Option<(Part, Instant)>,
    /// The fold of more agents, as it was opened or closed here; as the
    /// computer is where it was not: open where one of them is found.
    more: Option<bool>,
}

/// How long Copied shows.
const COPIED_FOR: Duration = Duration::from_millis(1600);

impl Welcome {
    pub fn new(step: Step, state: state::State) -> Welcome {
        Welcome {
            step,
            state,
            hover: None,
            pressed: None,
            focus: None,
            top: 0.,
            looked: Job::Idle,
            taking: None,
            taken: Vec::new(),
            read: Job::Idle,
            command_said: None,
            recent: None,
            ticked: Vec::new(),
            adding: false,
            added: None,
            copied: None,
            more: None,
        }
    }

    /// Whether the fold of more agents is open.
    fn more_open(&self, now: &Now) -> bool {
        self.more.unwrap_or_else(|| now.agents.iter().any(|found| more(found.agent) && found.is != Is::Missing))
    }

    /// Reads beside the window what the steps show: the terminals' settings
    /// and the command; again where `fresh`.
    pub fn ask(&mut self, waker: &Waker, fresh: bool) {
        if fresh || matches!(self.looked, Job::Idle) {
            let home = home();
            self.looked = Job::start(move || home.map(|home| bring::look(&home)).unwrap_or_default(), waker, "welcome-look");
        }
        if fresh || matches!(self.read, Job::Idle) {
            self.read = Job::start(read_command, waker, "welcome-command");
        }
    }

    /// Reads the command again, after it was installed or the skill set up.
    pub fn read_command_again(&mut self, waker: &Waker) {
        if !self.read.waiting() {
            self.read = Job::start(read_command, waker, "welcome-command");
        }
    }

    /// Takes what came beside the window: whether the page changed.
    pub fn wake(&mut self) -> Option<Vec<(&'static str, String)>> {
        self.looked.poll();
        self.read.poll();
        if self.copied.as_ref().is_some_and(|(_, at)| at.elapsed() >= COPIED_FOR) {
            self.copied = None;
        }
        let (from, job) = self.taking.as_mut()?;
        if !job.poll() {
            return None;
        }
        let from = *from;
        let Some((_, Job::Done(answer))) = self.taking.take() else { return None };
        let said = self.looked.done().and_then(|found| found.of(from)).and_then(|(_, plan)| plan.as_ref().ok()).map(bring::Plan::said).unwrap_or_default();
        self.taken.retain(|(known, _)| *known != from);
        match answer {
            Ok(writes) => {
                self.taken.push((from, Ok(said)));
                self.state.choose(Step::Look);
                Some(writes)
            }
            Err(why) => {
                self.taken.push((from, Err(why)));
                None
            }
        }
    }

    pub fn command(&self) -> Option<&command::Command> {
        self.read.done().and_then(|(command, _)| command.as_ref())
    }

    fn skill(&self) -> Option<&crate::agents::SetUp> {
        self.read.done().and_then(|(_, skill)| skill.as_ref())
    }

    /// Whether a step is done: as the computer is, or as it was chosen here.
    pub fn done(&self, step: Step, now: &Now) -> bool {
        match step {
            Step::Agents => now.agents.iter().any(|found| found.is.here()),
            Step::OpenAs | Step::Look => self.state.chose.contains(&step),
            Step::Alerts => matches!(now.alerts, Alerts::Granted | Alerts::Unavailable),
            Step::Command => self.command().is_some_and(|command| command.link == command::Link::Ours),
            Step::Project => now.projects > 0,
            // Done once a computer is added. Nothing on this computer knows
            // of a phone paired with it: a phone's route in is one SSH
            // connection, while it lasts, by an address alone.
            Step::Devices => now.computers > 0,
        }
    }

    pub fn count(&self, now: &Now) -> usize {
        STEPS.iter().filter(|step| self.done(**step, now)).count()
    }

    /// Goes to a step, at its top.
    pub fn go(&mut self, step: Step) {
        if self.step != step {
            self.step = step;
            self.top = 0.;
            self.focus = None;
        }
    }

    fn next(&mut self) -> Outcome {
        match STEPS.get(self.step.at() + 1) {
            Some(step) => {
                self.go(*step);
                Outcome::Stay
            }
            None => Outcome::Close,
        }
    }

    /// Takes the conversations' folders, the newest first, without those
    /// that are projects already, the home folder, or what is gone.
    pub fn recent_from(&mut self, rows: Result<Vec<crate::app::conversations::Conversation>, String>, projects: &[String]) {
        let home = home();
        self.recent = Some(rows.map(|rows| {
            let mut recent: Vec<Recent> = Vec::new();
            for row in rows {
                if row.folder.is_empty() || !row.folder.starts_with('/') || projects.contains(&row.folder) || home.as_deref().is_some_and(|home| home == std::path::Path::new(&row.folder)) {
                    continue;
                }
                let agent = Agent::offered(&row.agent);
                match recent.iter_mut().find(|known| known.folder == row.folder) {
                    Some(known) => {
                        known.conversations += 1;
                        known.used = known.used.max(row.used);
                        if let Some(agent) = agent.filter(|agent| !known.agents.contains(agent)) {
                            known.agents.push(agent);
                        }
                    }
                    None => recent.push(Recent { folder: row.folder, conversations: 1, agents: agent.into_iter().collect(), used: row.used }),
                }
            }
            recent.retain(|folder| std::path::Path::new(&folder.folder).is_dir());
            recent.sort_by_key(|folder| std::cmp::Reverse(folder.used));
            recent.truncate(8);
            recent
        }));
    }

    /// Starts taking a terminal's settings.
    fn take(&mut self, from: Source, waker: &Waker) {
        let Some(plan) = self.looked.done().and_then(|found| found.of(from)).and_then(|(_, plan)| plan.as_ref().ok()).cloned() else { return };
        let Some(themes) = crate::app::theme::folder() else {
            self.taken.push((from, Err("There is no home folder to keep themes in.".into())));
            return;
        };
        self.taking = Some((from, Job::start(move || bring::take(&plan, &themes), waker, "welcome-take")));
    }

    fn copy(&mut self, part: Part, text: String) -> Outcome {
        self.copied = Some((part, Instant::now()));
        Outcome::Copy(text)
    }

    /// What a press on a part does.
    fn press(&mut self, part: Part, now: &Now, waker: Option<&Waker>, under: Rect) -> Outcome {
        match part {
            Part::Close => Outcome::Close,
            Part::Step(step) => {
                self.go(step);
                Outcome::Stay
            }
            Part::Back => {
                if let Some(step) = self.step.at().checked_sub(1).and_then(|at| STEPS.get(at)) {
                    self.go(*step);
                }
                Outcome::Stay
            }
            Part::Next => self.next(),
            Part::More => {
                self.more = Some(!self.more_open(now));
                Outcome::Stay
            }
            Part::Install(agent) => Outcome::Install(agent),
            Part::Answer(agent) => Outcome::Answer(agent),
            Part::Output(agent) => Outcome::Output(agent),
            Part::CopyLine(agent) => match catalogue::entry(agent) {
                Some(entry) => self.copy(Part::CopyLine(agent), entry.line()),
                None => Outcome::Stay,
            },
            Part::SignIn(agent) => Outcome::SignIn(agent),
            Part::AgentsPage => Outcome::AgentsPage,
            Part::OpenAs(chat) => {
                self.state.choose(Step::OpenAs);
                Outcome::Write("agents-open-as", (if chat { "chat" } else { "terminal" }).into())
            }
            Part::Theme(look) => {
                self.state.choose(Step::Look);
                Outcome::Write("theme", look.value(now.remembered))
            }
            Part::Bring(from) => {
                if let Some(waker) = waker.filter(|_| self.taking.is_none()) {
                    self.take(from, waker);
                }
                Outcome::Stay
            }
            Part::Font => Outcome::FontMenu(under),
            Part::Smaller | Part::Larger => {
                let by = if part == Part::Larger { 1. } else { -1. };
                let size = (now.settings.font_size.round() + by).clamp(*crate::settings::FONT_SIZES.start(), *crate::settings::FONT_SIZES.end());
                self.state.choose(Step::Look);
                Outcome::Write("font-size", format!("{size:.0}"))
            }
            Part::AlertsOn => Outcome::AskAlerts,
            Part::AlertSettings => Outcome::AlertSettings,
            Part::Sounds => Outcome::Write("sounds", (if now.settings.sounds { "off" } else { "on" }).into()),
            Part::InstallCommand => Outcome::InstallCommand,
            Part::CopyPath => match self.command() {
                Some(command) => {
                    let line = command.line.clone();
                    self.copy(Part::CopyPath, line)
                }
                None => Outcome::Stay,
            },
            Part::AddLine => Outcome::AddLine,
            Part::Skill => Outcome::Skill,
            Part::OpenFolder => Outcome::OpenFolder,
            Part::Folder(at) => {
                if let Some(folder) = self.recent.as_ref().and_then(|recent| recent.as_ref().ok()).and_then(|recent| recent.get(at)) {
                    match self.ticked.iter().position(|known| *known == folder.folder) {
                        Some(known) => _ = self.ticked.remove(known),
                        None => self.ticked.push(folder.folder.clone()),
                    }
                }
                Outcome::Stay
            }
            Part::AddFolders => {
                let folders: Vec<String> = self.recent.as_ref().and_then(|recent| recent.as_ref().ok()).map(|recent| recent.iter().filter(|folder| self.ticked.contains(&folder.folder)).map(|folder| folder.folder.clone()).collect()).unwrap_or_default();
                if folders.is_empty() || self.adding {
                    return Outcome::Stay;
                }
                self.adding = true;
                self.added = None;
                Outcome::AddFolders(folders)
            }
            // A press opens a card; what the person does there counts.
            Part::AddComputer => Outcome::AddComputer,
            Part::ConnectPhone => Outcome::ConnectPhone,
        }
    }

    /// An event for the page.
    pub fn input(&mut self, event: &Event, now: &Now, size: (usize, usize), scale: f64, waker: &Waker) -> Outcome {
        let layout = self.lay_out(now, size, scale, None);
        match event {
            Event::Mouse(mouse) => {
                let at = layout.part_at(mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved | MouseKind::Dragged => self.hover = at.map(|(part, _)| part),
                    // No other button of the pointer presses anything here.
                    MouseKind::Down if mouse.button != 0 || mouse.second() => {}
                    MouseKind::Down => {
                        self.pressed = at.map(|(part, _)| part);
                        self.focus = None;
                    }
                    MouseKind::Up => {
                        let pressed = self.pressed.take();
                        if let Some((part, r)) = at.filter(|(part, _)| Some(part) == pressed.as_ref()) {
                            return self.press(part, now, Some(waker), r);
                        }
                    }
                }
                Outcome::Stay
            }
            Event::Scroll(scroll) => {
                if layout.detail.contains(scroll.x, scroll.y) {
                    let by = if scroll.precise { scroll.dy / scale } else { scroll.dy * 40. };
                    let room = f64::from((layout.full - layout.detail.height).max(0)) / scale;
                    self.top = (self.top - by).clamp(0., room);
                }
                Outcome::Stay
            }
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing => {
                let controls: Vec<(Part, Rect)> = layout.parts.iter().filter(|(part, _)| !matches!(part, Part::Step(_) | Part::Close)).cloned().collect();
                let focused = self.focus.clone().and_then(|focus| controls.iter().find(|(part, _)| *part == focus).cloned());
                // What the key means here, as the table of each place's keys
                // says.
                let act = super::place_keys::place("welcome").and_then(|here| {
                    here.act(key, |act| match act {
                        "tab" => !controls.is_empty(),
                        "press" => focused.is_some(),
                        "next" => focused.is_none(),
                        "let-go" => self.focus.is_some(),
                        _ => true,
                    })
                });
                match act {
                    Some("let-go") => self.focus = None,
                    Some("close") => return Outcome::Close,
                    // Up and down: the steps.
                    Some("step") if key.code == 0x7e => {
                        if let Some(step) = self.step.at().checked_sub(1).and_then(|at| STEPS.get(at)) {
                            self.go(*step);
                        }
                    }
                    Some("step") => {
                        if let Some(step) = STEPS.get(self.step.at() + 1) {
                            self.go(*step);
                        }
                    }
                    Some("tab") => {
                        let at = self.focus.as_ref().and_then(|focus| controls.iter().position(|(part, _)| part == focus));
                        let count = controls.len();
                        let next = match (at, key.modifiers & modifiers::SHIFT != 0) {
                            (None, false) => 0,
                            (None, true) => count - 1,
                            (Some(at), false) => (at + 1) % count,
                            (Some(at), true) => (at + count - 1) % count,
                        };
                        if let Some((part, r)) = controls.get(next) {
                            self.focus = Some(part.clone());
                            self.reveal(*r, &layout, scale);
                        }
                    }
                    // Return and the space press what has the keys;
                    // Return alone goes on.
                    Some("press") => {
                        if let Some((part, r)) = focused {
                            return self.press(part, now, Some(waker), r);
                        }
                    }
                    Some("next") => return self.next(),
                    _ => {}
                }
                Outcome::Stay
            }
            _ => Outcome::Stay,
        }
    }

    /// Scrolls the detail so that `r` is in its view.
    fn reveal(&mut self, r: Rect, layout: &Layout, scale: f64) {
        let view = layout.detail;
        let pad = (12. * scale) as i32;
        let by = if r.y + r.height + pad > view.y + view.height {
            f64::from(r.y + r.height + pad - (view.y + view.height)) / scale
        } else if r.y - pad < view.y {
            -f64::from(view.y - (r.y - pad)) / scale
        } else {
            return;
        };
        let room = f64::from((layout.full - layout.detail.height).max(0)) / scale;
        self.top = (self.top + by).clamp(0., room);
    }

    /// The pointer over the page.
    pub fn pointer(&self, now: &Now, size: (usize, usize), scale: f64, x: f64, y: f64) -> Pointer {
        let layout = self.lay_out(now, size, scale, None);
        if layout.part_at(x, y).is_some() { Pointer::Link } else { Pointer::Arrow }
    }

    pub fn draw(&self, now: &Now, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let mut drawn = Vec::new();
        self.lay_out(now, size, scale, Some((theme, &mut drawn)));
        marks.extend(drawn);
    }

    /// What the seam tells of it: the sheet, each step, and each control.
    pub fn describe(&self, now: &Now, size: (usize, usize), scale: f64) -> String {
        use std::fmt::Write;
        let layout = self.lay_out(now, size, scale, None);
        let mut out = String::new();
        let _ = writeln!(out, "welcome-page {} {} of {} done", layout.sheet, self.count(now), STEPS.len());
        for (step, r) in &layout.rail {
            let _ = writeln!(out, "welcome-step {} {r} {}{}", step.word(), if self.done(*step, now) { "done" } else { "open" }, if *step == self.step { " shown" } else { "" });
        }
        for (part, r) in &layout.parts {
            if matches!(part, Part::Step(_)) {
                continue;
            }
            let words = layout.words.iter().find(|(known, _)| known == part).map_or("", |(_, words)| words.as_str());
            let _ = writeln!(out, "welcome-button {} {r} {words}", part.word());
        }
        for line in &layout.said {
            let _ = writeln!(out, "welcome-says {line}");
        }
        out
    }
}

/// The home folder, from the environment.
fn home() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME").map(std::path::PathBuf::from).filter(|home| home.is_absolute())
}

/// Reads the command and the skill, beside the window.
fn read_command() -> CommandRead {
    let command = home().and_then(|home| {
        let exe = crate::beside::own().ok()?;
        let shell = std::env::var("SHELL").unwrap_or_default();
        let path = crate::agents::environment::login_path();
        let variable = |name: &str| crate::agents::environment::login_variable(name).or_else(|| std::env::var_os(name));
        Some(command::look(exe, &home, &shell, path.as_deref(), &variable))
    });
    (command, crate::agents::set_up().ok())
}

/// Where everything is, in pixels.
#[derive(Default)]
struct Layout {
    sheet: Rect,
    rail: Vec<(Step, Rect)>,
    /// The part of the detail in view, and how tall all of it is.
    detail: Rect,
    full: i32,
    parts: Vec<(Part, Rect)>,
    /// What each control says, for the seam.
    words: Vec<(Part, String)>,
    /// The sentences shown, for the seam.
    said: Vec<String>,
}

impl Layout {
    /// The control under a point: of the detail only where it shows.
    fn part_at(&self, x: f64, y: f64) -> Option<(Part, Rect)> {
        self.parts.iter().rev().find(|(part, r)| r.contains(x, y) && (self.fixed(part) || self.detail.contains(x, y))).cloned()
    }
    /// Whether a part stays where it is as the detail scrolls.
    fn fixed(&self, part: &Part) -> bool {
        matches!(part, Part::Close | Part::Step(_) | Part::Back | Part::Next)
    }
}

/// A button's look.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Face {
    Plain,
    Primary,
    Quiet,
}

/// Lays the page out, and draws it where `paint` is given: one walk, so
/// that what is drawn is what is pressed.
struct Pen<'p, 'm, 'a> {
    paint: Option<(&'p Theme, Paint<'m, 'a>)>,
    layout: Layout,
    scale: f64,
    hover: Option<Part>,
    focus: Option<Part>,
}

impl<'a> Pen<'_, '_, 'a> {
    fn px(&self, points: f64) -> i32 {
        (points * self.scale).round() as i32
    }
    fn text(&mut self, r: Rect, text: &str, style: Style, align: Align, ink: fn(&Theme) -> Rgb) {
        if let Some((theme, p)) = &mut self.paint {
            p.text(r, text, style, align, ink(theme));
        }
    }
    fn fill(&mut self, r: Rect, radius: f64, color: fn(&Theme) -> [u8; 4]) {
        if let Some((theme, p)) = &mut self.paint {
            p.fill(r, radius, color(theme));
        }
    }
    /// The window's check box, in the middle of `r`.
    fn tick(&mut self, r: Rect, ticked: bool, state: State) {
        if let Some((theme, p)) = &mut self.paint {
            let side = p.px(scale::CHECK);
            let square = Rect { x: r.x + (r.width - side) / 2, y: r.y + (r.height - side) / 2, width: side, height: side };
            the::check(p, square, ticked, state, theme);
        }
    }
    fn icon(&mut self, r: Rect, icon: Icon, points: f64, ink: fn(&Theme) -> Rgb) {
        if let Some((theme, p)) = &mut self.paint {
            p.sized(r, icon, points, ink(theme));
        }
    }
    fn tile(&mut self, r: Rect, agent: Option<Agent>, dim: bool) {
        if let Some((theme, p)) = &mut self.paint {
            let from = p.marks.len();
            marks::tile(p, r, agent, theme);
            if dim {
                for mark in &mut p.marks[from..] {
                    match mark {
                        Mark::Rect { color, .. } => color[3] = (u16::from(color[3]) * 6 / 10) as u8,
                        Mark::Icon { color, .. } => color[3] = 0x99,
                        _ => {}
                    }
                }
            }
        }
    }
    fn mark(&mut self, mark: Mark<'a>) {
        if let Some((_, p)) = &mut self.paint {
            p.marks.push(mark);
        }
    }
    fn said(&mut self, words: &str) {
        self.layout.said.push(words.to_owned());
    }

    /// Text wrapped in lines of `room` pixels, at most `most`: their rects.
    fn lines(&mut self, at: Rect, words: &str, style: Style, ink: fn(&Theme) -> Rgb, most: usize) -> i32 {
        let line = self.px(style_line(style));
        let lines = wrap(words, style, at.width, self.scale, most);
        for (n, text) in lines.iter().enumerate() {
            let r = Rect { x: at.x, y: at.y + n as i32 * line, width: at.width, height: line };
            self.text(r, text, style, Align::Start, ink);
        }
        self.said(words);
        line * lines.len() as i32
    }

    /// A button as wide as its words: its rect.
    fn button_wide(&self, words: &str) -> i32 {
        the::button_wide(words, false, self.scale) + self.px(6.)
    }

    /// The window's button.
    fn button(&mut self, r: Rect, part: Part, words: &str, face: Face) {
        let lit = self.hover.as_ref() == Some(&part);
        let focused = self.focus.as_ref() == Some(&part);
        if let Some((theme, p)) = &mut self.paint {
            let kind = match face {
                Face::Plain => Kind::Plain,
                Face::Primary => Kind::Main,
                Face::Quiet => Kind::Quiet,
            };
            the::button(p, r, words, None, kind, State::hover(lit).focused(focused), theme);
        }
        self.layout.words.push((part.clone(), words.to_owned()));
        self.layout.parts.push((part, r));
    }

    /// A small square button with an icon, and what it says for the seam.
    fn icon_button(&mut self, r: Rect, part: Part, icon: Icon, words: &str) {
        let lit = self.hover.as_ref() == Some(&part) || self.focus.as_ref() == Some(&part);
        if lit {
            self.fill(r, scale::CONTROL, Theme::over);
        }
        self.icon(r, icon, 14., if lit { |t: &Theme| t.chrome.label } else { |t: &Theme| t.chrome.secondary });
        self.layout.words.push((part.clone(), words.to_owned()));
        self.layout.parts.push((part, r));
    }
}

/// What is said under the install rows of `missing`: how an install runs,
/// on a computer that `keeps` it as on an earlier one, and what their lines
/// need that not every computer has; or, of another computer, `place`, that
/// its installs are not run from here.
pub fn install_note(missing: &[Agent], here: bool, keeps: bool, place: &str) -> String {
    let needing: Vec<(Agent, Option<u8>)> = missing.iter().filter_map(|agent| Some((*agent, catalogue::entry(*agent)?.needs()?.1))).collect();
    let titles: Vec<&str> = needing.iter().map(|(agent, _)| agent.title()).collect();
    let mut needs = match titles.as_slice() {
        [] => String::new(),
        [one] => format!(" {one}'s line needs npm, which comes with Node.js."),
        [first @ .., last] => format!(" The lines of {} and {last} need npm, which comes with Node.js.", first.join(", ")),
    };
    for (agent, node) in &needing {
        if let Some(version) = node {
            needs.push_str(&format!(" {}'s line needs Node.js {version} or later.", agent.title()));
        }
    }
    if here && keeps {
        format!("Each install runs its makers' own line. If it asks something, its row says so.{needs}")
    } else if here {
        format!("Each install runs its makers' own line in a Terminal you watch, where you can stop it.{needs}")
    } else {
        let here = if cfg!(target_os = "macos") { "this Mac" } else { "this computer" };
        format!("Installs run on {here} only. On {place}, run an agent's line in a terminal of its own.")
    }
}

/// What shows what an install that did not go through printed.
const OUTPUT: &str = "Show Output";

/// The least room a row's name takes beside its button, in points: with
/// less, the button goes under what the row says.
const NAME_LEAST: f64 = 140.;

/// The words on the button of an install row, and how wide it is.
pub fn install_button(keeps: bool) -> &'static str {
    if keeps { "Install" } else { "Install in a Terminal" }
}

pub fn install_button_wide(words: &str, scale: f64) -> i32 {
    the::button_wide(words, false, scale) + (6. * scale).round() as i32
}

/// Where the parts of an agent's install row lie: Welcome's first step
/// has one for each agent missing, and the Agents page the same.
pub struct InstallRow {
    pub row: Rect,
    tile: Rect,
    name: Rect,
    lines: Vec<(Rect, String)>,
    /// Copy, after the end of the line; the row's button, where it has one.
    pub copy: Rect,
    pub button: Option<Rect>,
}

/// An install row from the top of `at`: the agent's tile and name, its
/// makers' line whole under it, Copy after the line, and a button
/// `button_w` wide at its end, none where that is 0; under the line where
/// the name has no room beside it.
pub fn install_row_at(at: Rect, line: &str, button_w: i32, scale: f64) -> InstallRow {
    let px = move |points: f64| (points * scale).round() as i32;
    let text_x = at.x + px(13. + 34. + 12.);
    let mut beside = at.x + at.width - px(14.) - button_w - px(if button_w > 0 { 12. } else { 0. }) - text_x;
    let below = button_w > 0 && beside < px(NAME_LEAST);
    if below {
        beside = at.x + at.width - px(14.) - text_x;
    }
    let whole = |lines: &[String], room: i32| lines.iter().all(|line| (Style::Code.wide(line) * scale).ceil() as i32 <= room);
    let next_to = wrap(line, Style::Code, beside - px(COPY), scale, 2);
    let (under, room, lines) = match whole(&next_to, beside - px(COPY)) {
        true => (false, beside - px(COPY), next_to),
        // Under the title and the button, whole however long it is.
        false => {
            let room = at.x + at.width - px(14. + COPY) - text_x;
            (true, room, wrap_code(line, room, scale))
        }
    };
    // The name level with the button; its line directly under the name,
    // or, as wide as the row, under both.
    let under = under && !below;
    let name_y = px(if under { 14. } else { 11. });
    let top = px(if under { 42. } else { 31. });
    let end = top + lines.len() as i32 * px(17.);
    let row = Rect { height: (end + if below { px(8. + BUTTON) } else { 0 } + px(12.)).max(px(ROW)), ..at };
    let tile = Rect { x: row.x + px(13.), y: row.y + px((ROW - 34.) / 2.).min(px(13.)), width: px(34.), height: px(34.) };
    let name = Rect { x: text_x, y: row.y + name_y, width: beside, height: px(18.) };
    let last = lines.last().map_or(line, String::as_str);
    let line_w = ((Style::Code.wide(last) * scale).ceil() as i32).min(room);
    let copy = Rect { x: text_x + line_w.max(0) + px(4.), y: row.y + top - px(2.) + lines.len().saturating_sub(1) as i32 * px(17.), width: px(22.), height: px(20.) };
    let button = (button_w > 0).then(|| {
        let y = row.y + if below { end + px(8.) } else if under { name_y + px(9.) - px(BUTTON / 2.) } else { px((ROW - BUTTON) / 2.) };
        Rect { x: if below { text_x } else { row.x + row.width - px(14.) - button_w }, y, width: button_w, height: px(BUTTON) }
    });
    let lines = lines.into_iter().enumerate().map(|(n, words)| (Rect { x: text_x, y: row.y + top + n as i32 * px(17.), width: room, height: px(17.) }, words)).collect();
    InstallRow { row, tile, name, lines, copy, button }
}

/// The row as it is drawn, but for its button, which is the window's:
/// its group, the agent's tile dimmed, its name and line, and Copy, lit
/// where `lit`, a tick for a while once it copied.
pub fn paint_install_row(p: &mut Paint<'_, '_>, row: &InstallRow, agent: Agent, copied: bool, lit: bool, theme: &Theme) {
    let c = &theme.chrome;
    the::group(p, row.row, theme);
    let from = p.marks.len();
    marks::tile(p, row.tile, Some(agent), theme);
    for mark in &mut p.marks[from..] {
        match mark {
            Mark::Rect { color, .. } => color[3] = (u16::from(color[3]) * 6 / 10) as u8,
            Mark::Icon { color, .. } => color[3] = 0x99,
            _ => {}
        }
    }
    p.text(row.name, agent.title(), Style::Name, Align::Start, c.label);
    for (r, words) in &row.lines {
        p.text(*r, words, Style::Code, Align::Start, c.secondary);
    }
    if lit {
        p.fill(row.copy, scale::CONTROL, theme.over());
    }
    p.sized(row.copy, if copied { Icon::Check } else { Icon::Copy }, 14., if lit { c.label } else { c.secondary });
}

fn style_line(style: Style) -> f64 {
    (style.font().0 * 1.45).round()
}

/// `words` in lines `room` pixels wide, at most `most`, the last cut.
fn wrap(words: &str, style: Style, room: i32, scale: f64, most: usize) -> Vec<String> {
    let fits = |line: &str| (style.wide(line) * scale).ceil() as i32 <= room;
    let mut lines: Vec<String> = Vec::new();
    for word in words.split(' ') {
        let full = lines.len() >= most.max(1);
        match lines.last_mut() {
            Some(line) if full || fits(&format!("{line} {word}")) => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

/// A line of code in lines of `room` pixels with every character in sight,
/// as many as it takes: a word longer than a line, as an address, is broken
/// where the line ends.
fn wrap_code(code: &str, room: i32, scale: f64) -> Vec<String> {
    let fits = |line: &str| (Style::Code.wide(line) * scale).ceil() as i32 <= room;
    let mut lines: Vec<String> = Vec::new();
    for word in code.split(' ') {
        if let Some(line) = lines.last_mut().filter(|line| fits(&format!("{line} {word}"))) {
            line.push(' ');
            line.push_str(word);
            continue;
        }
        let mut piece = String::new();
        for c in word.chars() {
            piece.push(c);
            if !fits(&piece) && piece.chars().count() > 1 {
                piece.pop();
                lines.push(std::mem::take(&mut piece));
                piece.push(c);
            }
        }
        lines.push(piece);
    }
    lines
}

impl Welcome {
    /// Lays the page out for a window of `size` pixels; drawn too where
    /// `paint` is given.
    fn lay_out<'a>(&self, now: &Now, size: (usize, usize), scale: f64, paint: Option<(&Theme, &mut Vec<Mark<'a>>)>) -> Layout {
        let mut pen = Pen { paint: paint.map(|(theme, marks)| (theme, Paint { marks, scale })), layout: Layout::default(), scale, hover: self.hover.clone(), focus: self.focus.clone() };
        let px = |points: f64| (points * scale).round() as i32;
        let (w, h) = (size.0 as i32, size.1 as i32);
        let margin = if f64::from(w) / scale < 760. { px(14.) } else { px(MARGIN) };
        let width = (w - 2 * margin).min(px(WIDE)).max(px(300.));
        let height = (h - 2 * margin).min(px(HIGH)).max(px(320.));
        let sheet = Rect { x: (w - width) / 2, y: (h - height) / 2, width, height };
        pen.layout.sheet = sheet;
        // A page as Settings is.
        if let Some((theme, p)) = &mut pen.paint {
            the::page(p, size, sheet, theme);
        }
        // The head: the title, what the page is, and its ×.
        let done = self.count(now);
        let head = Rect { height: px(HEAD), ..sheet };
        pen.text(Rect { x: sheet.x + px(28.), y: sheet.y + px(16.), width: sheet.width - px(140.), height: px(28.) }, "Welcome to Moonship", Style::Display, Align::Start, |t| t.chrome.label);
        let tally = format!("{done} of {} done", STEPS.len());
        let sub = "Skip anything: Help › Welcome… brings this page back.";
        let sub_r = Rect { x: sheet.x + px(28.), y: sheet.y + px(46.), width: sheet.width - px(96.), height: px(18.) };
        let fits = (Style::Message.wide(sub) * scale) as i32 <= sub_r.width;
        // How much is done stands at the rail's foot, and here where a
        // narrow rail has no room for it.
        let slim = f64::from(sheet.width) / scale < 560.;
        pen.text(sub_r, if fits && !slim { sub } else { &tally }, Style::Message, Align::Start, |t| t.chrome.secondary);
        pen.said(&tally);
        let side = px(scale::CONTROL_HIGH);
        let close = Rect { x: sheet.x + sheet.width - px(20.) - side, y: head.y + (head.height - side) / 2, width: side, height: side };
        let lit = self.hover == Some(Part::Close) || self.focus == Some(Part::Close);
        if let Some((theme, p)) = &mut pen.paint {
            the::cross(p, close, lit, theme);
        }
        pen.layout.words.push((Part::Close, the::CLOSE_TIP.into()));
        pen.layout.parts.push((Part::Close, close));
        pen.fill(Rect { x: sheet.x, y: head.y + head.height - px(1.).max(1), width: sheet.width, height: px(1.).max(1) }, 0., Theme::edge);
        // The rail of steps.
        // Narrower with a narrower sheet, so that the step keeps its room.
        let rail_w = px(if slim { RAIL_SLIM } else { (f64::from(sheet.width) / scale * 0.27).clamp(176., RAIL) });
        let body = Rect { x: sheet.x, y: head.y + head.height, width: sheet.width, height: sheet.height - head.height };
        let rail = Rect { width: rail_w, ..body };
        pen.fill(Rect { x: rail.x + rail.width, y: rail.y, width: px(1.).max(1), height: rail.height }, 0., Theme::edge);
        for (n, step) in STEPS.into_iter().enumerate() {
            let r = Rect { x: rail.x + px(10.), y: rail.y + px(12.) + n as i32 * px(STEP_ROW), width: rail.width - px(20.), height: px(STEP_ROW - 4.) };
            self.rail_row(&mut pen, r, step, n, now, slim);
            pen.layout.rail.push((step, r));
            pen.layout.parts.push((Part::Step(step), r));
        }
        if !slim {
            // How much is done, as a bar at the rail's foot.
            let bar = Rect { x: rail.x + px(20.), y: rail.y + rail.height - px(34.), width: rail.width - px(40.), height: px(4.) };
            pen.fill(bar, 2., |t| t.chrome.rule);
            let part = bar.width * done as i32 / STEPS.len() as i32;
            if part > 0
                && let Some((theme, p)) = &mut pen.paint
            {
                p.fill(Rect { width: part, ..bar }, 2., tint(theme.status_label("done"), 0xff));
            }
            pen.text(Rect { y: bar.y - px(22.), height: px(16.), ..bar }, &tally, Style::Note, Align::Start, |t| t.chrome.secondary);
        }
        // The detail, and its foot.
        let detail_all = Rect { x: rail.x + rail.width, y: body.y, width: body.width - rail.width, height: body.height };
        let foot = Rect { y: detail_all.y + detail_all.height - px(FOOT), height: px(FOOT), ..detail_all };
        let view = Rect { height: detail_all.height - foot.height, ..detail_all };
        pen.layout.detail = view;
        let pad = px(if slim { 20. } else { PAD });
        let content = Rect { x: view.x + pad, y: view.y + px(24.) - px(self.top), width: view.width - 2 * pad, height: 0 };
        pen.mark(Mark::Clip(Some(view)));
        let end = self.detail(&mut pen, content, now);
        pen.mark(Mark::Clip(None));
        pen.layout.full = end - (view.y - px(self.top)) + px(24.);
        // A rule over the foot where the detail goes on under it, and what
        // goes on fading into the sheet rather than cut.
        if pen.layout.full > view.height {
            if px(self.top) < pen.layout.full - view.height
                && let Some((theme, p)) = &mut pen.paint
            {
                const BANDS: i32 = 8;
                let band = px(3.).max(1);
                for at in 0..BANDS {
                    let y = foot.y - (BANDS - at) * band;
                    let alpha = ((at + 1) * 255 / (BANDS + 1)) as u8;
                    p.fill(Rect { x: view.x, y, width: view.width, height: band }, 0., tint(theme.chrome.card, alpha));
                }
            }
            pen.fill(Rect { x: view.x, y: foot.y, width: view.width, height: px(1.).max(1) }, 0., Theme::edge);
        }
        let first = self.step.at() == 0;
        let last = self.step.at() + 1 == STEPS.len();
        let done_here = self.done(self.step, now);
        let (words, face) = match (last, done_here) {
            (true, _) => ("Start Working", Face::Primary),
            (false, true) => ("Next", Face::Primary),
            (false, false) => ("Skip", Face::Plain),
        };
        let wide = pen.button_wide(words).max(px(84.));
        let next = Rect { x: foot.x + foot.width - pad - wide, y: foot.y + (foot.height - px(BUTTON)) / 2, width: wide, height: px(BUTTON) };
        pen.button(next, Part::Next, words, face);
        if !first {
            let wide = pen.button_wide("Back");
            pen.button(Rect { x: foot.x + pad - px(10.), width: wide, ..next }, Part::Back, "Back", Face::Quiet);
        }
        pen.layout
    }

    fn rail_row(&self, pen: &mut Pen<'_, '_, '_>, r: Rect, step: Step, n: usize, now: &Now, slim: bool) {
        let scale = pen.scale;
        let px = move |points: f64| (points * scale).round() as i32;
        let shown = self.step == step;
        let lit = pen.hover == Some(Part::Step(step));
        if shown || lit {
            pen.fill(r, scale::HIGHLIGHT, Theme::over);
        }
        let done = self.done(step, now);
        let mark = Rect { x: r.x + px(8.), y: r.y + (r.height - px(20.)) / 2, width: px(20.), height: px(20.) };
        if done {
            if let Some((theme, p)) = &mut pen.paint {
                p.fill(mark, 10., tint(theme.status_label("done"), 0xff));
                p.sized(mark, Icon::Check, 11., [0xff, 0xff, 0xff]);
            }
        } else {
            if let Some((theme, p)) = &mut pen.paint {
                let ring = if shown { tint(theme.accent(), 0xff) } else { theme.chrome.rule };
                p.fill(mark, 10., ring);
                p.fill(Rect { x: mark.x + px(1.5), y: mark.y + px(1.5), width: mark.width - px(3.), height: mark.height - px(3.) }, 8.5, tint(theme.chrome.card, 0xff));
            }
            pen.text(mark, &(n + 1).to_string(), Style::Count, Align::Center, if shown { |t: &Theme| t.accent() } else { |t: &Theme| t.chrome.secondary });
        }
        if slim {
            return;
        }
        let text = Rect { x: mark.x + mark.width + px(10.), y: r.y, width: r.width - px(8. + 20. + 10. + 8.), height: r.height };
        let style = if shown { Style::Title } else { Style::Message };
        let wide = |style: Style, words: &str| (style.wide(words) * scale).ceil() as i32;
        // What it says beside the step only where the step's own name is
        // whole.
        let state = self.rail_state(step, now).filter(|state| wide(style, title(step)) + px(6.) + wide(Style::Note, state) <= text.width);
        let state_w = state.as_ref().map_or(0, |state| wide(Style::Note, state) + px(6.));
        pen.text(Rect { width: text.width - state_w, ..text }, title(step), style, Align::Start, |t| t.chrome.label);
        if let Some(state) = state {
            pen.text(Rect { x: text.x + text.width - state_w, width: state_w, ..text }, &state, Style::Note, Align::End, |t| t.chrome.tertiary);
        }
    }

    /// What the rail says beside a step.
    fn rail_state(&self, step: Step, now: &Now) -> Option<String> {
        match step {
            Step::Agents => {
                // Ready where each is told signed in; found where one is not.
                let here = now.agents.iter().filter(|found| found.is.here()).count();
                let found = now.agents.iter().any(|found| found.is == Is::Found);
                Some(match here {
                    0 if now.listing => return None,
                    0 => "None yet".into(),
                    n if found => format!("{n} found"),
                    n => format!("{n} ready"),
                })
            }
            Step::OpenAs => self.state.chose.contains(&step).then(|| (if now.settings.chat { "Chat" } else { "Terminal" }).into()),
            Step::Look => self.state.chose.contains(&step).then(|| Look::of(now.settings.theme).map_or_else(|| now.settings.theme.1.label().to_owned(), |look| look.title().to_owned())),
            Step::Alerts => match now.alerts {
                Alerts::Granted => Some("On".into()),
                Alerts::Denied => Some("Off".into()),
                Alerts::Unavailable => Some("Sounds only".into()),
                _ => None,
            },
            Step::Command => self.done(step, now).then(|| "Installed".into()),
            Step::Project => match now.projects {
                0 => None,
                1 => Some("1 project".into()),
                n => Some(format!("{n} projects")),
            },
            Step::Devices => match now.computers {
                0 => None,
                1 => Some("1 computer".into()),
                n => Some(format!("{n} computers")),
            },
        }
    }

    /// The step shown, from `at`: where it ends.
    fn detail(&self, pen: &mut Pen<'_, '_, '_>, at: Rect, now: &Now) -> i32 {
        let scale = pen.scale;
        let px = move |points: f64| (points * scale).round() as i32;
        let mut y = at.y;
        let eyebrow = format!("Step {} of {}", self.step.at() + 1, STEPS.len());
        pen.text(Rect { x: at.x, y, width: at.width, height: px(16.) }, &eyebrow, Style::Caption, Align::Start, |t| t.chrome.tertiary);
        y += px(22.);
        // Under the name the rail has for it: one step, one name.
        pen.text(Rect { x: at.x, y, width: at.width, height: px(26.) }, title(self.step), Style::Dialog, Align::Start, |t| t.chrome.label);
        pen.said(title(self.step));
        y += px(32.);
        y += pen.lines(Rect { y, ..at }, &about(self.step, now), Style::Entry, |t| t.chrome.secondary, 3);
        y += px(20.);
        let at = Rect { y, ..at };
        match self.step {
            Step::Agents => self.agents(pen, at, now),
            Step::OpenAs => self.open_as(pen, at, now),
            Step::Look => self.look(pen, at, now),
            Step::Alerts => self.alerts(pen, at, now),
            Step::Command => self.command_step(pen, at, now),
            Step::Project => self.project(pen, at, now),
            Step::Devices => self.devices(pen, at),
        }
    }

    /// A group's ground: a row of the step.
    fn group(pen: &mut Pen<'_, '_, '_>, r: Rect) {
        if let Some((theme, p)) = &mut pen.paint {
            the::group(p, r, theme);
        }
    }

    /// A row with a tile or an icon, a title and a line, and a button at
    /// its end: where it ends.
    #[allow(clippy::too_many_arguments)]
    fn row(pen: &mut Pen<'_, '_, '_>, at: Rect, lead: Lead, title_words: &str, line: Line<'_>, button: Button<'_>, end_words: End<'_>) -> i32 {
        let scale = pen.scale;
        let px = move |points: f64| (points * scale).round() as i32;
        let button_w = button.as_ref().map_or(0, |(_, words, _)| pen.button_wide(words));
        let end_w = end_words.map_or(0, |(words, _)| (Style::Note.wide(words) * pen.scale).ceil() as i32 + px(8.));
        let text_x = at.x + px(13. + 34. + 12.);
        let mut room = at.x + at.width - px(14.) - button_w.max(end_w) - px(if button_w + end_w > 0 { 12. } else { 0. }) - text_x;
        let below = button_w > 0 && room < px(NAME_LEAST);
        if below {
            room = at.x + at.width - px(14.) - text_x;
        }
        // Words too long for the room take a second line, and the row grows
        // for it.
        let lines = wrap(line.0, line.1, room, scale, if below { 4 } else { 2 });
        let more = (lines.len().max(1) as i32 - 1) * px(17.);
        let r = Rect { height: px(ROW) + more + if below { px(BUTTON) } else { 0 }, ..at };
        Self::group(pen, r);
        // Where a row of one line has them, whatever lines it has: the tile
        // and the button level with the name, its lines under it.
        let tile = Rect { x: r.x + px(13.), y: r.y + px((ROW - 34.) / 2.), width: px(34.), height: px(34.) };
        match lead {
            Lead::Agent(agent, dim) => pen.tile(tile, Some(agent), dim),
            Lead::Icon(icon) => {
                pen.fill(tile, 10., |t| t.chrome.tile);
                pen.icon(tile, icon, 18., |t| t.chrome.label);
            }
        }
        pen.text(Rect { x: text_x, y: r.y + px(11.), width: room, height: px(18.) }, title_words, Style::Name, Align::Start, |t| t.chrome.label);
        if lines.len() > 1 {
            for (n, words) in lines.iter().enumerate() {
                pen.text(Rect { x: text_x, y: r.y + px(31.) + n as i32 * px(17.), width: room, height: px(17.) }, words, line.1, Align::Start, line.2);
            }
        } else {
            pen.text(Rect { x: text_x, y: r.y + px(31.), width: room, height: px(17.) }, line.0, line.1, Align::Start, line.2);
        }
        pen.said(&format!("{title_words}: {}", line.0));
        if let Some((part, words, face)) = button {
            let b = Rect { x: r.x + r.width - px(14.) - button_w, y: r.y + px((ROW - BUTTON) / 2.), width: button_w, height: px(BUTTON) };
            let b = if below { Rect { x: text_x, y: r.y + px(31. + 17. + 8.) + more, ..b } } else { b };
            pen.button(b, part, words, face);
        } else if let Some((words, ink)) = end_words {
            pen.text(Rect { x: r.x + r.width - px(14.) - end_w, y: r.y, width: end_w, height: px(ROW) }, words, Style::Note, Align::End, ink);
            pen.said(words);
        }
        r.y + r.height
    }

    /// A missing agent: the line its makers give, whole, with its Copy, and
    /// what installs it. The line goes beside the button where it fits
    /// there whole, else under the name and the button, as wide as the row.
    fn install_row(pen: &mut Pen<'_, '_, '_>, at: Rect, agent: Agent, line: &str, button: Button<'_>, copied: bool, why: Option<&Entry>) -> i32 {
        let scale = pen.scale;
        let px = move |points: f64| (points * scale).round() as i32;
        let button_w = button.as_ref().map_or(0, |(_, words, _)| pen.button_wide(words));
        let mut row = install_row_at(at, line, button_w, pen.scale);
        // Why it is not here though it was to be installed: under the rest,
        // with what its program printed.
        let failed = why.map(|entry| {
            let output = entry.tells().then(|| pen.button_wide(OUTPUT));
            let x = row.name.x;
            let whole = row.row.x + row.row.width - px(14.) - x;
            let beside = whole - output.map_or(0, |w| w + px(12.));
            let below = output.is_some() && beside < px(NAME_LEAST);
            let lines = wrap(&entry.says(), Style::Note, if below { whole } else { beside }, scale, 4);
            let y = row.row.y + row.row.height;
            let words_h = lines.len() as i32 * px(17.);
            let high = if below { px(10.) + words_h + px(8. + BUTTON + 10.) } else { (words_h + px(20.)).max(px(BUTTON + 16.)) };
            let button = output.map(|w| match below {
                true => Rect { x, y: y + px(10.) + words_h + px(8.), width: w, height: px(BUTTON) },
                false => Rect { x: x + whole - w, y: y + (high - px(BUTTON)) / 2, width: w, height: px(BUTTON) },
            });
            row.row.height += high;
            let top = if below { y + px(10.) } else { y + (high - words_h) / 2 };
            (y, lines.into_iter().enumerate().map(|(n, words)| (Rect { x, y: top + n as i32 * px(17.), width: whole, height: px(17.) }, words)).collect::<Vec<_>>(), button)
        });
        let lit = pen.hover.as_ref() == Some(&Part::CopyLine(agent)) || pen.focus.as_ref() == Some(&Part::CopyLine(agent));
        if let Some((theme, p)) = &mut pen.paint {
            paint_install_row(p, &row, agent, copied, lit, theme);
        }
        pen.said(&format!("{}: {line}", agent.title()));
        pen.layout.words.push((Part::CopyLine(agent), (if copied { "Copied" } else { "Copy" }).to_owned()));
        pen.layout.parts.push((Part::CopyLine(agent), row.copy));
        if let (Some((part, words, face)), Some(r)) = (button, row.button) {
            pen.button(r, part, words, face);
        }
        if let Some((y, lines, output)) = failed {
            if let Some((theme, p)) = &mut pen.paint {
                the::row_rule(p, row.row.x, y, row.row.width, theme);
            }
            for (r, words) in &lines {
                pen.text(*r, words, Style::Note, Align::Start, |t| t.status_label("error"));
            }
            pen.said(&format!("{}: {}", agent.title(), lines.iter().map(|(_, words)| words.as_str()).collect::<Vec<_>>().join(" ")));
            if let Some(r) = output {
                pen.button(r, Part::Output(agent), OUTPUT, Face::Plain);
            }
        }
        row.row.y + row.row.height
    }

    /// The fold of more agents: what they are, how many are here, and a
    /// press that opens or closes it.
    fn fold(pen: &mut Pen<'_, '_, '_>, at: Rect, open: bool, now: &Now) -> i32 {
        let scale = pen.scale;
        let px = move |points: f64| (points * scale).round() as i32;
        let r = Rect { height: px(44.), ..at };
        let part = Part::More;
        let lit = pen.hover.as_ref() == Some(&part) || pen.focus.as_ref() == Some(&part);
        if let Some((theme, p)) = &mut pen.paint {
            the::group(p, r, theme);
            if lit {
                p.fill(r, scale::GROUP, theme.over());
            }
            if pen.focus.as_ref() == Some(&part) {
                the::ring(p, r, scale::GROUP, theme);
            }
        }
        pen.icon(Rect { x: r.x + px(14.), y: r.y, width: px(16.), height: r.height }, if open { Icon::Down } else { Icon::Right }, 11., |t| t.chrome.secondary);
        let title = "More agents";
        let title_w = (Style::Name.wide(title) * scale).ceil() as i32;
        let text_x = r.x + px(40.);
        pen.text(Rect { x: text_x, y: r.y, width: title_w, height: r.height }, title, Style::Name, Align::Start, |t| t.chrome.label);
        let here = now.agents.iter().filter(|found| more(found.agent) && found.is != Is::Missing).count();
        let end = if here > 0 { format!("{here} found") } else { String::new() };
        let end_w = (Style::Note.wide(&end) * scale).ceil() as i32;
        let names: Vec<&str> = now.agents.iter().filter(|found| more(found.agent)).map(|found| found.agent.title()).collect();
        let names = match names.as_slice() {
            [first @ .., last] if !first.is_empty() => format!("{} and {last}, each a chat of its own", first.join(", ")),
            _ => names.concat(),
        };
        let names_x = text_x + title_w + px(12.);
        pen.text(Rect { x: names_x, y: r.y, width: r.x + r.width - px(16.) - end_w - px(12.) - names_x, height: r.height }, &names, Style::Note, Align::Start, |t| t.chrome.tertiary);
        if here > 0 {
            pen.text(Rect { x: r.x + r.width - px(16.) - end_w, y: r.y, width: end_w, height: r.height }, &end, Style::Note, Align::End, |t| t.status_label("done"));
        }
        pen.layout.words.push((part.clone(), format!("{title}{}", if open { " open" } else { "" })));
        pen.layout.parts.push((part, r));
        r.y + r.height
    }

    /// A part of a step, titled as Settings titles its groups.
    fn caption(pen: &mut Pen<'_, '_, '_>, at: Rect, words: &str) -> i32 {
        let scale = pen.scale;
        let px = move |points: f64| (points * scale).round() as i32;
        pen.text(Rect { height: px(20.), ..at }, words, Style::Headline, Align::Start, |t| t.chrome.label);
        at.y + px(30.)
    }

    /// What a list under it is, as Settings' lists say it.
    fn list_caption(pen: &mut Pen<'_, '_, '_>, at: Rect, words: &str) -> i32 {
        let scale = pen.scale;
        let px = move |points: f64| (points * scale).round() as i32;
        pen.text(Rect { height: px(16.), ..at }, words, Style::Caption, Align::Start, |t| t.chrome.tertiary);
        at.y + px(24.)
    }

    fn agents(&self, pen: &mut Pen<'_, '_, '_>, at: Rect, now: &Now) -> i32 {
        let scale = pen.scale;
        let px = move |points: f64| (points * scale).round() as i32;
        let mut y = at.y;
        let open = self.more_open(now);
        let mut folded = false;
        for found in &now.agents {
            let Some(entry) = catalogue::entry(found.agent) else { continue };
            // The more agents, under a fold of their own.
            if more(found.agent) && !folded {
                folded = true;
                y = Self::fold(pen, Rect { y, ..at }, open, now) + px(8.);
            }
            if more(found.agent) && !open {
                continue;
            }
            let r = Rect { y, ..at };
            let title_words = found.agent.title();
            let known = |found: &Found| [found.version.as_str(), found.plan.as_str(), found.at.as_str()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ");
            y = match found.is {
                Is::Missing => {
                    let words = if found.install.is_some() { "Try Again" } else { install_button(now.keeps) };
                    let install = now.here.then_some((Part::Install(found.agent), words, Face::Plain));
                    let copied = self.copied.as_ref().is_some_and(|(part, _)| *part == Part::CopyLine(found.agent));
                    Self::install_row(pen, r, found.agent, &entry.line(), install, copied, found.install.as_ref())
                }
                Is::Checking => Self::row(pen, r, Lead::Agent(found.agent, false), title_words, ("Checking…", Style::Note, |t| t.chrome.tertiary), None, None),
                Is::Installing if now.keeps => {
                    let state = found.install.as_ref().map(|entry| &entry.state);
                    let button: Button<'_> = match state {
                        Some(Goes::Asks(_)) => Some((Part::Answer(found.agent), "Answer…", Face::Primary)),
                        Some(Goes::Quiet(_)) => Some((Part::Answer(found.agent), "Open Terminal", Face::Plain)),
                        _ => None,
                    };
                    let turns = button.is_none();
                    let says = found.install.as_ref().map_or_else(|| "Installing…".to_owned(), Entry::says);
                    let ink: fn(&Theme) -> Rgb = if matches!(state, Some(Goes::Asks(_))) { |t| t.status_label("blocked") } else { |t| t.chrome.secondary };
                    let end = Self::row(pen, r, Lead::Agent(found.agent, true), title_words, (&says, Style::Note, ink), button, None);
                    if turns {
                        pen.icon(Rect { x: r.x + r.width - px(14. + 18.), width: px(18.), height: end - r.y, ..r }, Icon::Spinner(now.turned), 16., |t| t.accent());
                    }
                    end
                }
                Is::Installing => Self::row(pen, r, Lead::Agent(found.agent, true), title_words, ("Installing in its Terminal…", Style::Note, |t| t.chrome.secondary), None, None),
                Is::SignedOut => {
                    let line = format!("Not signed in{}", if known(found).is_empty() { String::new() } else { format!(" · {}", known(found)) });
                    Self::row(pen, r, Lead::Agent(found.agent, false), title_words, (&line, Style::Note, |t| t.status_label("blocked")), Some((Part::SignIn(found.agent), "Sign In…", Face::Primary)), None)
                }
                Is::Ready => {
                    let line = known(found);
                    Self::row(pen, r, Lead::Agent(found.agent, false), title_words, (&line, Style::Note, |t| t.chrome.secondary), None, Some(("✓ Ready", |t: &Theme| t.status_label("done"))))
                }
                // It signs in as it starts, which is not done here.
                Is::Found => {
                    let line = [known(found), "Its sign-in shows when it starts".to_owned()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ");
                    Self::row(pen, r, Lead::Agent(found.agent, false), title_words, (&line, Style::Note, |t| t.chrome.secondary), None, Some(("✓ Installed", |t: &Theme| t.status_label("done"))))
                }
            } + px(8.);
        }
        y += px(4.);
        // What the lines in sight need that not every computer has.
        let missing: Vec<Agent> = now.agents.iter().filter(|found| found.is == Is::Missing && (open || !more(found.agent))).map(|found| found.agent).collect();
        let note = install_note(&missing, now.here, now.keeps, &now.place);
        y += pen.lines(Rect { y, ..at }, &note, Style::Note, |t| t.chrome.tertiary, 5);
        y += px(12.);
        let wide = pen.button_wide("Agents…");
        pen.button(Rect { x: at.x, y, width: wide, height: px(BUTTON) }, Part::AgentsPage, "Agents…", Face::Plain);
        let words = "Settings › Agents: accounts, arguments and what each plan has left.";
        pen.text(Rect { x: at.x + wide + px(12.), y, width: at.width - wide - px(12.), height: px(BUTTON) }, words, Style::Note, Align::Start, |t| t.chrome.tertiary);
        y + px(BUTTON)
    }

    fn open_as(&self, pen: &mut Pen<'_, '_, '_>, at: Rect, now: &Now) -> i32 {
        let scale = pen.scale;
        let px = move |points: f64| (points * scale).round() as i32;
        let gap = px(14.);
        let side = at.width < px(420.);
        let card_w = if side { at.width } else { (at.width - gap) / 2 };
        const CHAT: &str = "The conversation as messages: answers, steps and changes drawn, pictures in and out.";
        const TERMINAL: &str = "The agent's own screen, exactly as its makers ship it. Every agent has one.";
        // As high as the longer of the two says in its lines, up to three.
        let room = card_w - px(28.);
        let lines = [CHAT, TERMINAL].iter().map(|words| wrap(words, Style::Note, room, scale, 3).len()).max().unwrap_or(2).max(2);
        let card_h = px(214.) + lines as i32 * px(17.);
        let mut end = at.y;
        for (n, chat) in [true, false].into_iter().enumerate() {
            let r = if side { Rect { x: at.x, y: at.y + n as i32 * (card_h + gap), width: card_w, height: card_h } } else { Rect { x: at.x + n as i32 * (card_w + gap), y: at.y, width: card_w, height: card_h } };
            let chosen = now.settings.chat == chat;
            let part = Part::OpenAs(chat);
            let lit = pen.hover.as_ref() == Some(&part) || pen.focus.as_ref() == Some(&part);
            if let Some((theme, p)) = &mut pen.paint {
                if chosen {
                    let edge = p.px(2.);
                    p.fill(Rect { x: r.x - edge, y: r.y - edge, width: r.width + 2 * edge, height: r.height + 2 * edge }, 14., tint(theme.accent(), 0xff));
                }
                // The card's own ground under its shade, so that the ring
                // shows only round it.
                p.fill(r, 12., tint(theme.plane(1), 0xff));
                if lit && !chosen {
                    p.fill(r, 12., theme.over());
                }
                the::edge(p, r, 12., theme.edge());
            }
            let picture = Rect { x: r.x + px(12.), y: r.y + px(12.), width: r.width - px(24.), height: px(152.) };
            if let Some((theme, p)) = &mut pen.paint {
                preview(p, picture, chat, theme);
            }
            let title_words = if chat { "Chat" } else { "Terminal" };
            let words = if chat { CHAT } else { TERMINAL };
            pen.text(Rect { x: picture.x + px(2.), y: picture.y + picture.height + px(12.), width: picture.width - px(28.), height: px(18.) }, title_words, Style::Name, Align::Start, |t| t.chrome.label);
            if chosen {
                let tick = Rect { x: r.x + r.width - px(12. + 20.), y: picture.y + picture.height + px(11.), width: px(20.), height: px(20.) };
                if let Some((theme, p)) = &mut pen.paint {
                    p.fill(tick, 10., tint(theme.blue(), 0xff));
                    p.sized(tick, Icon::Check, 11., [0xff, 0xff, 0xff]);
                }
            }
            pen.lines(Rect { x: picture.x + px(2.), y: picture.y + picture.height + px(34.), width: picture.width - px(4.), height: 0 }, words, Style::Note, |t| t.chrome.secondary, 3);
            pen.layout.words.push((part.clone(), format!("{title_words}{}", if chosen { " chosen" } else { "" })));
            pen.layout.parts.push((part, r));
            end = r.y + r.height;
        }
        let y = end + px(18.);
        let words = "Either one switches to the other at any time, and both show the same conversation. An agent without a chat opens in its Terminal. Settings › General › Agents open as changes it later.";
        y + pen.lines(Rect { y, ..at }, words, Style::Note, |t| t.chrome.tertiary, 4)
    }

    fn look(&self, pen: &mut Pen<'_, '_, '_>, at: Rect, now: &Now) -> i32 {
        let scale = pen.scale;
        let px = move |points: f64| (points * scale).round() as i32;
        let mut y = Self::caption(pen, at, "Theme");
        let gap = px(12.);
        let tile_w = (at.width - 3 * gap) / 4;
        let held = Look::of(now.settings.theme);
        for (n, look) in LOOKS.into_iter().enumerate() {
            let r = Rect { x: at.x + n as i32 * (tile_w + gap), y, width: tile_w, height: px(78.) };
            let part = Part::Theme(look);
            let chosen = held == Some(look);
            let lit = pen.hover.as_ref() == Some(&part) || pen.focus.as_ref() == Some(&part);
            if let Some((theme, p)) = &mut pen.paint {
                let edge = p.px(if chosen { 2. } else { 1. });
                let ring = if chosen { tint(theme.accent(), 0xff) } else if lit { tint(theme.chrome.secondary, 0x80) } else { theme.edge() };
                p.fill(Rect { x: r.x - edge, y: r.y - edge, width: r.width + 2 * edge, height: r.height + 2 * edge }, 11., ring);
                // Inside the ring, under what a small window leaves bare.
                p.fill(r, 10., tint(theme.chrome.card, 0xff));
                p.fill(r, 10., theme.chrome.tile);
                mini(p, r, look, now.remembered);
            }
            let label = Rect { x: r.x, y: r.y + r.height + px(6.), width: r.width, height: px(17.) };
            pen.text(label, look.title(), if chosen { Style::Title } else { Style::Message }, Align::Center, |t| t.chrome.label);
            pen.text(Rect { y: label.y + px(16.), ..label }, look.about(), Style::Note, Align::Center, |t| t.chrome.tertiary);
            pen.layout.words.push((part.clone(), format!("{}{}", look.title(), if chosen { " chosen" } else { "" })));
            pen.layout.parts.push((part, Rect { height: r.height + px(40.), ..r }));
        }
        y += px(78. + 46.);
        if held.is_none() {
            let words = format!("Now: {}. A tile changes it.", now.settings.theme.1.label());
            y += pen.lines(Rect { y, ..at }, &words, Style::Note, |t| t.chrome.secondary, 1) + px(6.);
        }
        y += px(12.);
        y = Self::caption(pen, Rect { y, ..at }, "Your terminal's look");
        let sources: &[Source] = if cfg!(target_os = "macos") { &[Source::Ghostty, Source::ITerm] } else { &[Source::Ghostty] };
        for from in sources.iter().copied() {
            let r = Rect { y, ..at };
            let found = self.looked.done().map(|found| found.of(from));
            let taken = self.taken.iter().find(|(known, _)| *known == from).map(|(_, taken)| taken);
            let taking = self.taking.as_ref().is_some_and(|(known, _)| *known == from);
            let title_words = format!("{} settings", from.title());
            let button_words = format!("Use My {} Settings", from.title());
            y = match (found, taken, taking) {
                (None, ..) => Self::row(pen, r, Lead::Icon(Icon::Prompt), &title_words, ("Looking for them…", Style::Note, |t| t.chrome.tertiary), None, None),
                (Some(None), ..) => Self::row(pen, r, Lead::Icon(Icon::Prompt), &title_words, (&format!("No {} settings on {}.", from.title(), now.place), Style::Note, |t| t.chrome.tertiary), None, None),
                (_, _, true) => Self::row(pen, r, Lead::Icon(Icon::Prompt), &title_words, ("Taking them over…", Style::Note, |t| t.chrome.secondary), None, None),
                (_, Some(Ok(_)), _) => {
                    let line = found.flatten().map_or(String::new(), |(file, _)| shown_path(file));
                    Self::row(pen, r, Lead::Icon(Icon::Prompt), &title_words, (&line, Style::Note, |t| t.chrome.secondary), None, Some(("✓ Taken over", |t: &Theme| t.status_label("done"))))
                }
                (_, Some(Err(why)), _) => Self::row(pen, r, Lead::Icon(Icon::Prompt), &title_words, (why, Style::Note, |t| t.status_label("blocked")), Some((Part::Bring(from), "Try Again", Face::Plain)), None),
                (Some(Some((_, Err(why)))), None, false) => Self::row(pen, r, Lead::Icon(Icon::Prompt), &title_words, (why, Style::Note, |t| t.status_label("blocked")), None, None),
                (Some(Some((_, Ok(plan)))), None, false) if plan.is_empty() => Self::row(pen, r, Lead::Icon(Icon::Prompt), &title_words, ("Nothing in them that Moonship has a setting for.", Style::Note, |t| t.chrome.tertiary), None, None),
                (Some(Some((file, Ok(_)))), None, false) => {
                    let line = shown_path(file);
                    Self::row(pen, r, Lead::Icon(Icon::Prompt), &title_words, (&line, Style::Note, |t| t.chrome.secondary), Some((Part::Bring(from), &button_words, Face::Plain)), None)
                }
            } + px(6.);
            // What it takes over, or took; then what it cannot, said once
            // under the row, in as many lines as it needs.
            let said = match (taken, found.flatten()) {
                (Some(Ok(said)), _) => Some(format!("Took over: {}.", said.join(" · "))),
                (None, Some((_, Ok(plan)))) if !plan.is_empty() && !taking => Some(format!("Takes over: {}.", plan.said().join(" · "))),
                _ => None,
            };
            if let Some(said) = said {
                let ink = if taken.is_some() { |t: &Theme| t.status_label("done") } else { |t: &Theme| t.chrome.label };
                y += pen.lines(Rect { x: at.x + px(13.), y, width: at.width - px(26.), height: 0 }, &said, Style::Note, ink, 3) + px(2.);
            }
            if let Some(Some((_, Ok(plan)))) = found {
                let mut notes: Vec<String> = plan.problems.clone();
                if !plan.left.is_empty() {
                    let named: Vec<&str> = plan.left.iter().take(3).map(String::as_str).collect();
                    notes.push(match plan.left.len() {
                        1 => format!("Moonship has no setting for {}.", named.join("")),
                        n if n <= 3 => format!("Moonship has no setting for {}.", named.join(", ")),
                        n => format!("Moonship has no setting for {} and {} more.", named.join(", "), n - 3),
                    });
                }
                if !notes.is_empty() {
                    y += pen.lines(Rect { x: at.x + px(13.), y, width: at.width - px(26.), height: 0 }, &notes.join(" "), Style::Note, |t| t.chrome.tertiary, 2) + px(6.);
                }
            }
            y += px(4.);
        }
        y += px(10.);
        y = Self::caption(pen, Rect { y, ..at }, "Font");
        let r = Rect { y, height: px(ROW), ..at };
        Self::group(pen, r);
        let font = if now.settings.font.eq_ignore_ascii_case(crate::settings::SYSTEM_FONT) { crate::settings::SYSTEM_FONT.to_owned() } else { now.settings.font.clone() };
        // The window's select and stepper.
        let font_w = the::select_wide(&font, pen.scale).min(r.width / 2);
        let high = px(scale::CONTROL_HIGH);
        let control = Rect { x: r.x + px(14.), y: r.y + (r.height - high) / 2, width: font_w, height: high };
        let state = State::hover(pen.hover == Some(Part::Font)).focused(pen.focus == Some(Part::Font));
        if let Some((theme, p)) = &mut pen.paint {
            the::select(p, control, &font, state, theme);
        }
        pen.layout.words.push((Part::Font, font.clone()));
        pen.layout.parts.push((Part::Font, control));
        let size_words = if now.settings.font_size.fract() == 0. { format!("{:.0}", now.settings.font_size) } else { format!("{}", now.settings.font_size) };
        let (minus, value, plus) = the::stepper_at(r.x + r.width - px(14.), control.y + control.height / 2, pen.scale);
        let over = match &pen.hover {
            Some(Part::Smaller) => Some(false),
            Some(Part::Larger) => Some(true),
            _ => None,
        };
        let focused = matches!(pen.focus, Some(Part::Smaller | Part::Larger));
        if let Some((theme, p)) = &mut pen.paint {
            the::stepper(p, (minus, value, plus), &size_words, over, State::REST.focused(focused), theme);
        }
        pen.text(Rect { x: minus.x - px(60.), width: px(52.), ..minus }, "Points", Style::Note, Align::End, |t| t.chrome.secondary);
        pen.layout.words.push((Part::Smaller, "−".into()));
        pen.layout.parts.push((Part::Smaller, minus));
        pen.layout.words.push((Part::Larger, "+".into()));
        pen.layout.parts.push((Part::Larger, plus));
        pen.said(&format!("{size_words} points"));
        y += px(ROW + 8.);
        y + pen.lines(Rect { y, ..at }, "The letters of every Terminal. A chat keeps the system's.", Style::Note, |t| t.chrome.tertiary, 2)
    }

    fn alerts(&self, pen: &mut Pen<'_, '_, '_>, at: Rect, now: &Now) -> i32 {
        let scale = pen.scale;
        let px = move |points: f64| (points * scale).round() as i32;
        let system = if cfg!(target_os = "macos") { "macOS" } else { "Your desktop" };
        let r = Rect { y: at.y, ..at };
        let (title_words, line, ink, button): (&str, String, fn(&Theme) -> Rgb, Button<'_>) = match now.alerts {
            Alerts::NotAsked => ("Alerts are not on yet", format!("{system} asks you once whether Moonship may alert you."), |t| t.chrome.secondary, Some((Part::AlertsOn, "Turn On Alerts", Face::Primary))),
            Alerts::Asking => ("Waiting for your answer", format!("Answer the question {system} shows."), |t| t.chrome.secondary, None),
            Alerts::Granted => ("Alerts are on", format!("{system} shows Moonship's alerts."), |t| t.status_label("done"), None),
            Alerts::Denied => ("Alerts are turned off for Moonship", "Allow them in System Settings › Notifications › Moonship.".into(), |t| t.status_label("blocked"), Some((Part::AlertSettings, "Open System Settings…", Face::Plain))),
            Alerts::Unavailable => ("This copy of Moonship cannot post alerts", "Moonship.app in Applications can. This one sounds them only.".into(), |t| t.chrome.secondary, None),
        };
        let end = if now.alerts == Alerts::Granted { Some(("✓ On", (|t: &Theme| t.status_label("done")) as fn(&Theme) -> Rgb)) } else { None };
        let icon = match now.alerts {
            Alerts::Granted => Icon::Complete,
            Alerts::Denied => Icon::Warn,
            Alerts::Unavailable => Icon::Problem,
            Alerts::NotAsked | Alerts::Asking => Icon::Question,
        };
        let mut y = Self::row(pen, r, Lead::Icon(icon), title_words, (&line, Style::Note, ink), button, end) + px(14.);
        // The sound beside each alert.
        let tick = Rect { x: at.x + px(2.), y, width: px(18.), height: px(18.) };
        let part = Part::Sounds;
        pen.tick(tick, now.settings.sounds, State::hover(pen.hover.as_ref() == Some(&part)).focused(pen.focus.as_ref() == Some(&part)));
        let words = "Play a sound with each alert";
        let words_r = Rect { x: tick.x + px(26.), y: tick.y - px(1.), width: at.width - px(28.), height: px(20.) };
        pen.text(words_r, words, Style::Message, Align::Start, |t| t.chrome.label);
        let wide = (Style::Message.wide(words) * pen.scale).ceil() as i32 + px(30.);
        pen.layout.words.push((part.clone(), format!("{words}{}", if now.settings.sounds { " on" } else { " off" })));
        pen.layout.parts.push((part, Rect { x: tick.x - px(2.), y: tick.y - px(3.), width: wide, height: px(24.) }));
        y += px(26.);
        y += pen.lines(Rect { x: at.x + px(28.), y, width: at.width - px(28.), height: 0 }, "Also while Moonship is in front, where no alert of the system shows.", Style::Note, |t| t.chrome.tertiary, 2);
        y + px(14.)
    }

    fn command_step(&self, pen: &mut Pen<'_, '_, '_>, at: Rect, now: &Now) -> i32 {
        let scale = pen.scale;
        let px = move |points: f64| (points * scale).round() as i32;
        let r = Rect { y: at.y, ..at };
        let command = self.command();
        let mut y = match command.map(|command| &command.link) {
            None => Self::row(pen, r, Lead::Icon(Icon::Prompt), "moonship in every terminal", ("Looking for it…", Style::Note, |t| t.chrome.tertiary), None, None),
            Some(command::Link::None) => Self::row(pen, r, Lead::Icon(Icon::Prompt), "moonship in every terminal", ("A link in ~/.local/bin to this Moonship.", Style::Note, |t| t.chrome.secondary), Some((Part::InstallCommand, "Install the Command", Face::Primary)), None),
            Some(command::Link::Ours) => Self::row(pen, r, Lead::Icon(Icon::Prompt), "moonship in every terminal", ("~/.local/bin/moonship, a link to this Moonship.", Style::Note, |t| t.chrome.secondary), None, Some(("✓ Installed", |t: &Theme| t.status_label("done")))),
            Some(command::Link::Other(_)) => Self::row(pen, r, Lead::Icon(Icon::Prompt), "moonship in every terminal", ("~/.local/bin/moonship is another program, which Moonship leaves as it is.", Style::Note, |t| t.status_label("blocked")), None, None),
        } + px(8.);
        if let Some(Err(why)) = &self.command_said {
            y += pen.lines(Rect { x: at.x + px(13.), y, width: at.width - px(26.), height: 0 }, why, Style::Note, |t| t.status_label("blocked"), 2) + px(8.);
        }
        // The folder not on the PATH: the line that puts it there.
        if let Some(command) = command.filter(|command| command.link == command::Link::Ours && command.on_path == Some(false)) {
            let rc = command.rc.as_deref().map(shown_path);
            if let (true, Some(rc)) = (command.added, &rc) {
                let words = format!("Added to {rc}. A new terminal finds moonship.");
                y += pen.lines(Rect { x: at.x + px(13.), y, width: at.width - px(26.), height: 0 }, &words, Style::Note, |t| t.status_label("done"), 2) + px(8.);
            } else {
                let words = match &rc {
                    Some(rc) => format!("~/.local/bin is not on your PATH yet. This line in {rc} puts it there:"),
                    None => "~/.local/bin is not on your PATH yet. Add this folder to it in your shell's own setup:".to_owned(),
                };
                y += pen.lines(Rect { x: at.x + px(2.), y, width: at.width - px(4.), height: 0 }, &words, Style::Note, |t| t.chrome.secondary, 2) + px(6.);
                let add_words = rc.as_ref().map(|rc| format!("Add to {rc}"));
                let add_w = add_words.as_deref().map_or(0, |words| pen.button_wide(words) + px(10.));
                let code = Rect { x: at.x, y, width: at.width - add_w, height: px(32.) };
                pen.fill(code, 8., |t| t.chrome.tile);
                pen.text(Rect { x: code.x + px(12.), width: code.width - px(46.), ..code }, &command.line, Style::Code, Align::Start, |t| t.chrome.label);
                pen.said(&command.line);
                let copied = self.copied.as_ref().is_some_and(|(part, _)| *part == Part::CopyPath);
                pen.icon_button(Rect { x: code.x + code.width - px(30.), y: code.y + px(5.), width: px(24.), height: px(22.) }, Part::CopyPath, if copied { Icon::Check } else { Icon::Copy }, if copied { "Copied" } else { "Copy" });
                if let Some(words) = &add_words {
                    pen.button(Rect { x: code.x + code.width + px(10.), y: code.y + px(2.), width: add_w - px(10.), height: px(BUTTON) }, Part::AddLine, words, Face::Plain);
                }
                y += px(32. + 10.);
            }
        }
        y += px(10.);
        let (state, button) = match self.skill() {
            None => ("Reading what is set up…".to_owned(), "Set Up…"),
            Some(set) if set.done.is_empty() => ("Not set up. Agents learn Moonship's command, and Claude Code tells when it waits for you.".to_owned(), "Set Up…"),
            Some(set) if set.left.is_empty() => ("✓ Set up".to_owned(), "Set Up Again…"),
            Some(set) => (format!("Set up for {}", set.done.iter().map(|agent| agent.title()).collect::<Vec<_>>().join(", ")), "Set Up…"),
        };
        let ink: fn(&Theme) -> Rgb = if state.starts_with('✓') { |t| t.status_label("done") } else { |t| t.chrome.secondary };
        y = Self::row(pen, Rect { y, ..at }, Lead::Icon(Icon::Agent), "Moonship's skill and hook", (&state, Style::Note, ink), Some((Part::Skill, button, Face::Plain)), None) + px(10.);
        let _ = now;
        y + pen.lines(Rect { y, ..at }, "The same as Settings › General › Moonship's skill and hook. Each file it changes is named before it is changed.", Style::Note, |t| t.chrome.tertiary, 2)
    }

    fn project(&self, pen: &mut Pen<'_, '_, '_>, at: Rect, now: &Now) -> i32 {
        let scale = pen.scale;
        let px = move |points: f64| (points * scale).round() as i32;
        let mut y = at.y;
        let wide = pen.button_wide("Open a Project Folder…");
        pen.button(Rect { x: at.x, y, width: wide, height: px(BUTTON) }, Part::OpenFolder, "Open a Project Folder…", if now.projects == 0 { Face::Primary } else { Face::Plain });
        let line = match now.projects {
            0 => "Any folder: a checkout of git, or one that is not yet.".to_owned(),
            1 => "✓ 1 project in the list.".to_owned(),
            n => format!("✓ {n} projects in the list."),
        };
        let ink: fn(&Theme) -> Rgb = if now.projects > 0 { |t| t.status_label("done") } else { |t| t.chrome.tertiary };
        pen.text(Rect { x: at.x + wide + px(12.), y, width: at.width - wide - px(12.), height: px(BUTTON) }, &line, Style::Note, Align::Start, ink);
        pen.said(&line);
        y += px(BUTTON + 24.);
        y = Self::list_caption(pen, Rect { y, ..at }, "Where your agents worked lately");
        match &self.recent {
            None => y += pen.lines(Rect { y, ..at }, "Reading your agents' conversations…", Style::Note, |t| t.chrome.tertiary, 1),
            Some(Err(why)) => y += pen.lines(Rect { y, ..at }, why, Style::Note, |t| t.status_label("blocked"), 2),
            Some(Ok(recent)) if recent.is_empty() => y += pen.lines(Rect { y, ..at }, &format!("No other folders in your agents' conversations on {}.", now.place), Style::Note, |t| t.chrome.tertiary, 2),
            Some(Ok(recent)) => {
                for (n, folder) in recent.iter().enumerate() {
                    let r = Rect { y, height: px(52.), ..at };
                    let part = Part::Folder(n);
                    let ticked = self.ticked.contains(&folder.folder);
                    let lit = pen.hover.as_ref() == Some(&part) || pen.focus.as_ref() == Some(&part);
                    Self::group(pen, r);
                    if lit {
                        pen.fill(r, scale::GROUP, Theme::over);
                    }
                    let tick = Rect { x: r.x + px(14.), y: r.y + (r.height - px(18.)) / 2, width: px(18.), height: px(18.) };
                    pen.tick(tick, ticked, State::REST.focused(pen.focus.as_ref() == Some(&part)));
                    let name = std::path::Path::new(&folder.folder).file_name().and_then(|n| n.to_str()).unwrap_or(&folder.folder).to_owned();
                    let text_x = tick.x + tick.width + px(12.);
                    let tiles_w = px(20. * folder.agents.len().min(4) as f64 + 4.);
                    let room = r.x + r.width - px(14.) - tiles_w - text_x;
                    pen.text(Rect { x: text_x, y: r.y + px(8.), width: room, height: px(18.) }, &name, Style::Name, Align::Start, |t| t.chrome.label);
                    let count = match folder.conversations {
                        1 => "1 conversation".to_owned(),
                        n => format!("{n} conversations"),
                    };
                    let line = format!("{} · {count} · {}", shown_path(std::path::Path::new(&folder.folder)), ago(folder.used));
                    pen.text(Rect { x: text_x, y: r.y + px(27.), width: room, height: px(17.) }, &line, Style::Note, Align::Start, |t| t.chrome.secondary);
                    for (k, agent) in folder.agents.iter().take(4).enumerate() {
                        let t = Rect { x: r.x + r.width - px(14.) - px(20.) * (k as i32 + 1) + px(4.), y: r.y + (r.height - px(16.)) / 2, width: px(16.), height: px(16.) };
                        pen.tile(t, Some(*agent), false);
                    }
                    pen.layout.words.push((part.clone(), format!("{} {}", if ticked { "ticked" } else { "unticked" }, folder.folder)));
                    pen.layout.parts.push((part, r));
                    y += px(52. + 6.);
                }
                y += px(8.);
                let count = recent.iter().filter(|folder| self.ticked.contains(&folder.folder)).count();
                let words = match (self.adding, count) {
                    (true, _) => "Adding…".to_owned(),
                    (false, 0) => "Tick the folders to add".to_owned(),
                    (false, 1) => "Add 1 Project".to_owned(),
                    (false, n) => format!("Add {n} Projects"),
                };
                if count > 0 || self.adding {
                    let wide = pen.button_wide(&words);
                    pen.button(Rect { x: at.x, y, width: wide, height: px(BUTTON) }, Part::AddFolders, &words, Face::Primary);
                } else {
                    pen.text(Rect { x: at.x + px(2.), y, width: at.width, height: px(BUTTON) }, &words, Style::Note, Align::Start, |t| t.chrome.tertiary);
                }
                y += px(BUTTON + 10.);
                match &self.added {
                    Some(Ok(n)) => y += pen.lines(Rect { y, ..at }, &format!("✓ Added {n} {}.", if *n == 1 { "project" } else { "projects" }), Style::Note, |t| t.status_label("done"), 1),
                    Some(Err(why)) => y += pen.lines(Rect { y, ..at }, why, Style::Note, |t| t.status_label("blocked"), 2),
                    None => y += pen.lines(Rect { y, ..at }, "Nothing is added without its tick.", Style::Note, |t| t.chrome.tertiary, 1),
                }
            }
        }
        y
    }

    fn devices(&self, pen: &mut Pen<'_, '_, '_>, at: Rect) -> i32 {
        let scale = pen.scale;
        let px = move |points: f64| (points * scale).round() as i32;
        let mut y = Self::row(pen, Rect { y: at.y, ..at }, Lead::Icon(Icon::Monitor), "Another computer", ("Its agents in this same list, reached by SSH.", Style::Note, |t| t.chrome.secondary), Some((Part::AddComputer, "Add a Computer…", Face::Plain)), None) + px(8.);
        y = Self::row(pen, Rect { y, ..at }, Lead::Icon(Icon::Computers), "Your phone", ("Follow and answer your agents from an iPhone or an Android phone.", Style::Note, |t| t.chrome.secondary), Some((Part::ConnectPhone, "Connect a Phone…", Face::Plain)), None) + px(14.);
        y + pen.lines(Rect { y, ..at }, "Both stay in Settings › Computers and Phones, with the computers already added.", Style::Note, |t| t.chrome.tertiary, 2)
    }
}

/// What leads a row.
#[derive(Clone, Copy)]
enum Lead {
    Agent(Agent, bool),
    Icon(Icon),
}

/// A step's name, in the rail and over the step itself.
pub fn title(step: Step) -> &'static str {
    match step {
        Step::Agents => "Agents",
        Step::OpenAs => "Chat or Terminal",
        Step::Look => "Make It Yours",
        Step::Alerts => "Alerts",
        Step::Command => "Command Line",
        Step::Project => "A First Project",
        Step::Devices => "Other Devices",
    }
}

fn about(step: Step, now: &Now) -> String {
    let words = match step {
        Step::Agents if now.listing => "Moonship runs the coding agents you have. It is looking for them now.",
        // Also while the first one installs: nothing under it moves.
        Step::Agents if now.agents.iter().all(|found| matches!(found.is, Is::Missing | Is::Installing)) => {
            let how = if now.keeps { "Install one here" } else { "Install one in a Terminal you watch" };
            return format!("Moonship runs the coding agents you have, and none was found on {} yet. {how}, then sign in to it.", now.place);
        }
        Step::Agents if now.keeps => "Moonship runs the coding agents you have. One that is missing can be installed here.",
        Step::Agents => "Moonship runs the coding agents you have. One that is missing installs in a Terminal you watch.",
        Step::OpenAs => "A new agent opens as a chat or in its Terminal. Pick the one you would reach for first.",
        Step::Look => "The theme, the font and its size, or what your terminal has already. Each change shows at once.",
        Step::Alerts => "When an agent finishes or asks you something while Moonship is behind other windows, an alert tells you, and a click on it brings you there.",
        Step::Command => "Agents and scripts drive Moonship with the moonship command: they open Terminals, ask another agent, read what a Terminal shows. In Moonship's own Terminals it works already.",
        Step::Project => "A project is a folder Moonship starts agents in. Open one, or bring in the folders where your agents worked lately.",
        Step::Devices => "Moonship runs agents on your other computers and shows them on your phone, all from this one window.",
    };
    words.to_owned()
}

/// A path as a person reads it, the home folder as ~.
pub fn shown_path(path: &std::path::Path) -> String {
    let text = path.display().to_string();
    match home().and_then(|home| home.to_str().map(str::to_owned)).filter(|home| home.len() > 1).and_then(|home| text.strip_prefix(&home).map(str::to_owned)) {
        Some(rest) if rest.starts_with('/') || rest.is_empty() => format!("~{rest}"),
        _ => text,
    }
}

/// How long ago a moment in milliseconds since 1970 was.
fn ago(used: u64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    let minutes = now.saturating_sub(used) / 60_000;
    match minutes {
        0..=1 => "just now".into(),
        2..=59 => format!("{minutes} minutes ago"),
        60..=119 => "an hour ago".into(),
        120..=1439 => format!("{} hours ago", minutes / 60),
        1440..=2879 => "yesterday".into(),
        _ => format!("{} days ago", minutes / 1440),
    }
}

/// A small picture of an agent at work in each: the same ask, the same
/// change and the same answer, as a chat draws them and as a Terminal shows
/// them.
fn preview(p: &mut Paint<'_, '_>, r: Rect, chat: bool, theme: &Theme) {
    let c = &theme.chrome;
    let (ground, ink) = (theme.background, theme.foreground);
    let (added, removed) = (theme.status_label("done"), theme.status_label("error"));
    p.fill(r, 9., tint(ground, 0xff));
    let inside = p.inset(r, 12., 10.);
    let line_h = p.px(15.);
    // A line of the change, on its tint.
    let diff = |p: &mut Paint<'_, '_>, y: i32, sign: &str, words: &str, color: [u8; 3]| {
        let band = Rect { x: inside.x, y, width: inside.width, height: line_h - p.px(1.) };
        p.fill(band, 3., tint(color, 0x2a));
        p.text(Rect { x: band.x + p.px(6.), width: p.px(12.), ..band }, sign, Style::Code, Align::Start, color);
        p.text(Rect { x: band.x + p.px(18.), width: band.width - p.px(22.), ..band }, words, Style::Code, Align::Start, ink);
    };
    if chat {
        // The ask on the right, the step that changed a file and its
        // change, the answer, and the field at the foot.
        let ask = "Fix the flaky login test";
        let ask_w = ((Style::Note.wide(ask) * p.scale).ceil() as i32 + p.px(20.)).min(inside.width);
        let bubble = Rect { x: inside.x + inside.width - ask_w, y: inside.y, width: ask_w, height: p.px(22.) };
        p.fill(bubble, 11., tint(theme.accent(), 0x38));
        p.text(p.inset(bubble, 10., 0.), ask, Style::Note, Align::Start, ink);
        let mut y = bubble.y + bubble.height + p.px(7.);
        let step = Rect { x: inside.x, y, width: inside.width, height: p.px(15.) };
        p.sized(Rect { width: p.px(13.), ..step }, Icon::File, 10., c.secondary);
        let edited = "Edited auth.test.ts";
        let edited_w = (Style::Caption.wide(edited) * p.scale).ceil() as i32;
        p.text(Rect { x: step.x + p.px(17.), width: edited_w + p.px(2.), ..step }, edited, Style::Caption, Align::Start, c.secondary);
        let counts = Rect { x: step.x + p.px(23.) + edited_w, width: p.px(60.), ..step };
        p.text(counts, "+1", Style::Code, Align::Start, added);
        p.text(Rect { x: counts.x + p.px(18.), ..counts }, "−1", Style::Code, Align::Start, removed);
        y += p.px(19.);
        diff(p, y, "−", "await sleep(100)", removed);
        y += line_h;
        diff(p, y, "+", "await findByText(\"Welcome\")", added);
        y += line_h + p.px(6.);
        p.text(Rect { x: inside.x, y, width: inside.width, height: p.px(15.) }, "The test now waits for the page, not a timer.", Style::Note, Align::Start, ink);
        let field = Rect { x: inside.x, y: r.y + r.height - p.px(10. + 22.), width: inside.width, height: p.px(22.) };
        p.fill(field, 11., c.edge);
        p.fill(p.inset(field, 0.5, 0.5), 10.5, c.tile);
        p.text(Rect { x: field.x + p.px(10.), width: field.width - p.px(36.), ..field }, "Ask a follow-up…", Style::Note, Align::Start, c.tertiary);
        let send = Rect { x: field.x + field.width - p.px(19.), y: field.y + p.px(4.), width: p.px(14.), height: p.px(14.) };
        p.fill(send, 7., tint(theme.blue(), 0xff));
        p.sized(send, Icon::Up, 8., [0xff; 3]);
    } else {
        // What the agent's own screen shows of the same: the prompt, the
        // ask, the step, its change, the answer and the cursor.
        let mut y = inside.y;
        let text = |p: &mut Paint<'_, '_>, y: i32, mark: (&str, Rgb), words: &str, color: Rgb| {
            let row = Rect { x: inside.x, y, width: inside.width, height: line_h };
            p.text(Rect { width: p.px(14.), ..row }, mark.0, Style::Code, Align::Start, mark.1);
            p.text(Rect { x: row.x + p.px(14.), width: row.width - p.px(14.), ..row }, words, Style::Code, Align::Start, color);
        };
        text(p, y, ("❯", theme.accent()), "claude", ink);
        y += line_h;
        text(p, y, (">", c.tertiary), "fix the flaky login test", ink);
        y += line_h;
        text(p, y, ("●", added), "Update(auth.test.ts)", ink);
        y += line_h;
        diff(p, y, "−", "await sleep(100)", removed);
        y += line_h;
        diff(p, y, "+", "await findByText(\"Welcome\")", added);
        y += line_h;
        text(p, y, ("●", added), "Done. It waits for the page.", ink);
        y += line_h;
        p.fill(Rect { x: inside.x, y: y + p.px(2.), width: p.px(7.), height: p.px(12.) }, 1., tint(theme.accent(), 0xff));
    }
}

/// A theme's tile: a small window in its colours; Auto two of them.
fn mini(p: &mut Paint<'_, '_>, r: Rect, look: Look, (light, dark): (Theme, Theme)) {
    let window = |p: &mut Paint<'_, '_>, r: Rect, theme: &Theme| {
        let c = &theme.chrome;
        p.fill(r, 10., tint(c.window, 0xff));
        // The list, and a Terminal's card beside it.
        let list = Rect { x: r.x + p.px(8.), y: r.y + p.px(10.), width: r.width * 28 / 100, height: r.height - p.px(20.) };
        for n in 0..3 {
            let row = Rect { x: list.x, y: list.y + n * p.px(11.), width: list.width - n * p.px(4.), height: p.px(6.) };
            p.fill(row, 3., if n == 0 { tint(theme.accent(), 0xd0) } else { tint(c.secondary, 0x60) });
        }
        let card_r = Rect { x: list.x + list.width + p.px(6.), y: r.y + p.px(7.), width: r.x + r.width - p.px(7.) - (list.x + list.width + p.px(6.)), height: r.height - p.px(14.) };
        p.fill(card_r, 6., c.edge);
        p.fill(p.inset(card_r, 0.5, 0.5), 5.5, tint(theme.background, 0xff));
        for (n, share) in [80, 60, 70].into_iter().enumerate() {
            let line = Rect { x: card_r.x + p.px(7.), y: card_r.y + p.px(9.) + n as i32 * p.px(10.), width: (card_r.width - p.px(14.)) * share / 100, height: p.px(5.) };
            p.fill(line, 2.5, tint(theme.foreground, if n == 0 { 0xa0 } else { 0x60 }));
        }
    };
    match look {
        Look::Auto => {
            let dark = if dark.is_dark() { dark } else { DARK };
            let back = Rect { width: r.width * 70 / 100, height: r.height * 80 / 100, ..r };
            window(p, back, &light);
            let front = Rect { x: r.x + r.width * 30 / 100, y: r.y + r.height * 20 / 100, width: r.width * 70 / 100, height: r.height * 80 / 100 };
            let edge = p.px(1.);
            p.fill(Rect { x: front.x - edge, y: front.y - edge, width: front.width + 2 * edge, height: front.height + 2 * edge }, 11., [0, 0, 0, 0x40]);
            window(p, front, &dark);
        }
        Look::Light => window(p, r, &LIGHT),
        Look::Dark => window(p, r, &DARK),
        Look::Oled => window(p, r, &OLED),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now(settings: &crate::settings::Settings) -> Now<'_> {
        let found = |agent: Agent, is: Is| Found { agent, is, version: "1.0.0".into(), plan: String::new(), at: "~/.local/bin/x".into(), install: None };
        Now {
            agents: vec![found(Agent::Claude, Is::Ready), found(Agent::Codex, Is::SignedOut), found(Agent::OpenCode, Is::Missing), found(Agent::Pi, Is::Checking), found(Agent::Antigravity, Is::Missing), found(Agent::Acp(0), Is::Missing), found(Agent::Acp(2), Is::Missing), found(Agent::Acp(5), Is::Found)],
            listing: false,
            settings,
            remembered: (LIGHT, OLED),
            alerts: Alerts::NotAsked,
            projects: 0,
            computers: 0,
            here: true,
            keeps: true,
            turned: 0,
            place: "this Mac".into(),
        }
    }

    fn apart(one: &Rect, other: &Rect) -> bool {
        one.x + one.width <= other.x || other.x + other.width <= one.x || one.y + one.height <= other.y || other.y + other.height <= one.y
    }

    #[test]
    fn every_step_lays_out_inside_its_sheet_with_no_control_over_another_at_any_size() {
        let settings = crate::settings::Settings::default();
        let now = now(&settings);
        for step in STEPS {
            let mut page = Welcome::new(step, state::State::default());
            page.recent = Some(Ok(vec![Recent { folder: "/tmp".into(), conversations: 3, agents: vec![Agent::Claude, Agent::Codex], used: 0 }]));
            for scale in [1., 2.] {
                for (width, height) in [(1360., 850.), (700., 600.), (480., 520.)] {
                    let size = ((width * scale) as usize, (height * scale) as usize);
                    let layout = page.lay_out(&now, size, scale, None);
                    let said = format!("{step:?} {width}×{height}@{scale}");
                    let sheet = layout.sheet;
                    for (part, r) in &layout.parts {
                        assert!(r.width > 0 && r.height > 0, "{said}: {part:?} {r:?}");
                        assert!(r.x >= sheet.x && r.x + r.width <= sheet.x + sheet.width, "{said}: {part:?} {r:?} outside {sheet:?}");
                    }
                    let parts: Vec<&(Part, Rect)> = layout.parts.iter().collect();
                    // The detail scrolls under the foot, which takes what
                    // is pressed there: each against those that move as it does.
                    for (n, (part, r)) in parts.iter().enumerate() {
                        for (other, o) in parts[n + 1..].iter().filter(|(other, _)| layout.fixed(other) == layout.fixed(part)) {
                            assert!(apart(r, o), "{said}: {part:?} {r:?} over {other:?} {o:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_step_is_done_as_the_computer_is_or_as_it_was_chosen_here() {
        let settings = crate::settings::Settings::default();
        let mut now = now(&settings);
        let mut page = Welcome::new(Step::Agents, state::State::default());
        assert!(page.done(Step::Agents, &now));
        assert!(!page.done(Step::OpenAs, &now) && !page.done(Step::Alerts, &now) && !page.done(Step::Project, &now));
        assert_eq!(page.count(&now), 1);
        assert_eq!(page.press(Part::OpenAs(true), &now, None, Rect::default()), Outcome::Write("agents-open-as", "chat".into()));
        assert_eq!(page.press(Part::Theme(Look::Auto), &now, None, Rect::default()), Outcome::Write("theme", "light/oled".into()));
        now.alerts = Alerts::Granted;
        now.projects = 2;
        assert_eq!(page.count(&now), 5);
        // The last step's button closes it; the others go on.
        page.go(Step::Devices);
        assert_eq!(page.press(Part::Next, &now, None, Rect::default()), Outcome::Close);
        page.go(Step::Alerts);
        assert_eq!(page.press(Part::Next, &now, None, Rect::default()), Outcome::Stay);
        assert_eq!(page.step, Step::Command);
    }
}

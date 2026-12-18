//! The card "+" opens: the agents of the computer a tab opens on, as they
//! were set up there (its profiles), each started as last time with a
//! press or with the options of this one start; then a Terminal, a
//! conversation to resume or a browser page. A computer of before profiles
//! has a row for each of its agents, started as they always were.
use super::{
    card::{self, Paint, tint},
    connection::Connection,
    glyphs::Style,
    icons::Icon,
    menus::Command,
    picker::{self, Face, Item, Pick, Picker},
    projects::{array, text},
    renderer::{Align, Mark},
    search::fold,
    sidebar::Rect,
    text_field::{TextField, visible},
    theme::{Rgb, Theme},
};
use crate::agents::Agent;
use crate::json::Value;
use crate::models::{Model, effort_label};
use crate::usage::{Kind, Problem, Usage};
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, modifiers};
use std::sync::{Arc, OnceLock, mpsc};

/// A profile as its computer tells it: an agent as it was set up there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub id: String,
    pub agent: Agent,
    /// How a person calls it: the agent, and its own name.
    pub title: String,
    /// The name it was given; none for the agent as it is installed.
    pub name: String,
    /// What it adds to the agent's command, as written.
    pub arguments: String,
    /// Where it keeps its own login; none for the agent's usual home.
    pub home: String,
    /// What it starts with where a start names none.
    pub model: String,
    pub effort: String,
}

/// The profiles an answer has, `projects list`'s or that to `profiles`:
/// none where it has no such key, as a computer of before 0.25 answers.
/// One that is not whole is left out, the others stay.
pub fn profiles(root: &Value) -> Option<Vec<Profile>> {
    let listed = array(root, "profiles")?;
    let profile = |v: &Value| {
        let (id, title) = (text(v, "id")?, text(v, "title")?);
        (!id.is_empty() && !title.is_empty()).then_some(())?;
        let said = |key: &str| text(v, key).unwrap_or_default();
        Some(Profile { id, agent: Agent::offered(&text(v, "agent")?)?, title, name: said("name"), arguments: said("arguments"), home: said("home"), model: said("model"), effort: said("effort") })
    };
    Some(listed.iter().filter_map(profile).take(64).collect())
}

/// What a profile's plan has left, as its computer told it.
#[derive(Clone, Debug, PartialEq)]
pub enum Told {
    /// Its windows, and the one to show beside a start of it.
    Left(Usage, Option<usize>),
    Problem(Problem),
}

/// An answer of `usage::of`, here or there; none where it says nothing
/// this window reads.
pub fn told(answer: &str) -> Option<Told> {
    if let Some(usage) = Usage::parse(answer) {
        let show = crate::chat::js::J::parse(answer)?.num("show").filter(|at| *at >= 0.0).map(|at| at as usize).filter(|at| *at < usage.windows.len());
        return Some(Told::Left(usage, show));
    }
    Problem::parse(answer).map(Told::Problem)
}

/// How far east of Greenwich this computer's clock is: asked once, off
/// the thread that draws, before the first reading is kept.
static OFFSET: OnceLock<i64> = OnceLock::new();

pub fn learn_offset() {
    OFFSET.get_or_init(crate::usage::offset);
}

pub fn offset() -> i64 {
    OFFSET.get().copied().unwrap_or_default()
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// How a word stands out from the row it is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Dim,
    Warning,
    Error,
}

/// Whether little is left of a window: under a quarter.
fn low(window: &crate::usage::Window) -> bool {
    (100.0 - window.used).floor() < 25.0
}

/// A window of a plan in words, the same in every place: its scope and
/// kind, what is left, and where little is and `resets`, when it starts
/// anew: `Week 24% left · resets Sat 00:00`, `5 hours 97% left`.
pub fn window_words(window: &crate::usage::Window, resets: bool, now: u64, offset: i64) -> (String, Tone) {
    words_of(window, resets && low(window), now, offset)
}

/// A window in words, saying when it starts anew where `resets`.
fn words_of(window: &crate::usage::Window, resets: bool, now: u64, offset: i64) -> (String, Tone) {
    let kind = match window.kind {
        Kind::FiveHours => "5 hours",
        Kind::Week => "week",
        Kind::Month => "month",
        Kind::Other => "limit",
    };
    let name = match window.scope.as_str() {
        "" => format!("{}{}", kind[..1].to_uppercase(), &kind[1..]),
        scope => format!("{scope} {kind}"),
    };
    let when = window.resets.filter(|_| resets).map(|at| format!(" · resets {}", crate::usage::when(at, now, offset))).unwrap_or_default();
    match left_of(window) {
        (_, Tone::Error) => (format!("{name} used up{when}"), Tone::Error),
        (left, tone) => (format!("{name} {left}% left{when}"), tone),
    }
}

/// What is left of a window, in whole percent, and the tone it is said
/// in, wherever it is said: plain, the warning colour under a quarter, and
/// the error colour where nothing is.
pub fn left_of(window: &crate::usage::Window) -> (f32, Tone) {
    if window.used >= 100.0 {
        return (0.0, Tone::Error);
    }
    ((100.0 - window.used).floor(), if low(window) { Tone::Warning } else { Tone::Plain })
}

/// The window of a plan a profile's row shows: the one its computer says
/// to show beside a start of it.
pub fn shown_window(told: &Told) -> Option<&crate::usage::Window> {
    match told {
        Told::Left(usage, show) => usage.windows.get((*show)?),
        Told::Problem(_) => None,
    }
}

/// What stands at the end of a profile's row: what its plan has left by
/// the window its computer shows beside a start of it, `signed out`, or
/// nothing.
pub fn row_end(told: &Told, now: u64, offset: i64) -> Option<(String, Tone)> {
    match told {
        Told::Problem(Problem::SignedOut) => Some(("signed out".into(), Tone::Dim)),
        Told::Problem(_) => None,
        Told::Left(..) => Some(window_words(shown_window(told)?, true, now, offset)),
    }
}

/// Every window of a plan in words, each in its own tone, the one shown
/// first. A window with little left says when it starts anew right after
/// it; where every one that says so starts anew at the same moment, and
/// they stand together, it is said once, after the last of them:
/// `Fable week 14% left · Week 24% left · resets Sat 00:00`.
pub fn reading(usage: &Usage, show: Option<usize>, now: u64, offset: i64) -> Vec<(String, Tone)> {
    reading_as(usage, show, now, offset, low)
}

/// The same, saying when a window starts anew wherever `resets` says.
fn reading_as(usage: &Usage, show: Option<usize>, now: u64, offset: i64, resets: fn(&crate::usage::Window) -> bool) -> Vec<(String, Tone)> {
    let first = show.and_then(|at| usage.windows.get(at));
    let rest = usage.windows.iter().enumerate().filter(|(at, _)| Some(*at) != show.filter(|_| first.is_some())).map(|(_, window)| window);
    let order: Vec<_> = first.into_iter().chain(rest).collect();
    let resetting: Vec<usize> = (0..order.len()).filter(|&at| resets(order[at]) && order[at].resets.is_some()).collect();
    let once = resetting.len() > 1 && resetting.windows(2).all(|pair| pair[1] == pair[0] + 1 && order[pair[1]].resets == order[pair[0]].resets);
    let mut parts = Vec::new();
    for (at, window) in order.iter().enumerate() {
        parts.push(words_of(window, !once && resets(window), now, offset));
        if let Some(when) = window.resets.filter(|_| once && resetting.last() == Some(&at)) {
            let tone = if resetting.iter().any(|&at| order[at].used >= 100.0) { Tone::Error } else { Tone::Warning };
            parts.push((format!("resets {}", crate::usage::when(when, now, offset)), tone));
        }
    }
    parts
}

/// The ink of a tone, in the card's own colours.
pub fn ink(tone: Tone, theme: &Theme) -> Rgb {
    let c = &theme.chrome;
    match tone {
        Tone::Plain => c.secondary,
        Tone::Dim => c.tertiary,
        Tone::Warning => theme.status_label("blocked"),
        Tone::Error => theme.status_label("error"),
    }
}

/// Draws words in a row, each part in its tone and the dots between them
/// plain, from the left of `r` or ending at its right; what does not fit
/// is cut.
pub fn paint_parts(p: &mut Paint<'_, '_>, r: Rect, parts: &[(String, Tone)], end: bool, theme: &Theme) {
    const DOT: &str = " · ";
    let scale = p.scale;
    let wide = |text: &str| (Style::Note.wide(text) * scale).ceil() as i32;
    let all: i32 = parts.iter().map(|(words, _)| wide(words)).sum::<i32>() + wide(DOT) * (parts.len() as i32 - 1).max(0);
    let mut x = if end { (r.x + r.width - all).max(r.x) } else { r.x };
    let stop = r.x + r.width;
    for (at, (words, tone)) in parts.iter().enumerate() {
        for (text, tone) in [(DOT, Tone::Plain)].into_iter().filter(|_| at > 0).chain([(words.as_str(), *tone)]) {
            if x >= stop {
                return;
            }
            p.text(Rect { x, width: stop - x, ..r }, text, Style::Note, Align::Start, ink(tone, theme));
            x += wide(text);
        }
    }
}

/// What the options' head says of a profile's plan: its windows, or
/// `signed out`.
pub fn head_parts(told: &Told, now: u64, offset: i64) -> Vec<(String, Tone)> {
    match told {
        Told::Problem(Problem::SignedOut) => vec![("signed out".into(), Tone::Plain)],
        Told::Problem(_) => Vec::new(),
        Told::Left(usage, show) => reading(usage, *show, now, offset),
    }
}

/// Every window of a plan in words, the shown one first, each saying when
/// it starts anew, however much is left: what a chip of the bar at the
/// bottom tells under the pointer.
pub fn tip_words(told: &Told, now: u64, offset: i64) -> String {
    match told {
        Told::Left(usage, show) => reading_as(usage, *show, now, offset, |_| true).into_iter().map(|(words, _)| words).collect::<Vec<_>>().join(" · "),
        told => head_words(told, now, offset),
    }
}

/// The same as words alone.
pub fn head_words(told: &Told, now: u64, offset: i64) -> String {
    head_parts(told, now, offset).into_iter().map(|(words, _)| words).collect::<Vec<_>>().join(" · ")
}

/// What a profile's plan has left, in a row's words, as read last.
pub fn left(connection: &super::connection::Connection, profile: &str) -> Option<String> {
    connection.reading(profile).and_then(|told| row_end(&told, now(), offset())).map(|(words, _)| words)
}

/// What a profile starts with, as the agent's list of models calls it:
/// `Fable 5.2 · High`; nothing where it names neither.
pub fn starts_with(model: &str, effort: &str, models: Option<&[Model]>) -> String {
    let model = models.and_then(|models| models.iter().find(|m| m.id == model)).map_or(model, |m| m.label.as_str());
    let effort = if effort.is_empty() { String::new() } else { effort_label(effort) };
    [model, effort.as_str()].into_iter().filter(|said| !said.is_empty()).collect::<Vec<_>>().join(" · ")
}

/// The words a start of `profile` sends its computer: a chat or the
/// agent's own program, the model and effort chosen where they are not the
/// profile's (both, or the model alone where it takes no effort), and the
/// arguments of this start as one line as it was typed, which the
/// computer that runs the agent splits. A model of none where the profile
/// names one is the agent's default, said as `--model ""`: its computer
/// forgets the profile's once the Terminal is there, and never before.
pub fn start_words(profile: &Profile, chat: bool, model: &str, effort: &str, line: &str) -> Vec<String> {
    // A chat is named by the agent's chat name: `chat:antigravity@x`.
    let slug = profile.id.find('@').map_or("", |at| &profile.id[at..]);
    let mut argv = vec![if chat { format!("chat:{}{slug}", profile.agent.chat_name()) } else { format!("agent:{}", profile.id) }];
    if model.is_empty() && !profile.model.is_empty() {
        argv.extend(["--model".to_owned(), String::new()]);
        // The agent's own model at an effort: a Terminal's alone.
        if !effort.is_empty() && !chat {
            argv.extend(["--effort".to_owned(), effort.to_owned()]);
        }
    } else if !model.is_empty() && (model != profile.model || effort != profile.effort) {
        argv.extend(["--model".to_owned(), model.to_owned()]);
        if !effort.is_empty() {
            argv.extend(["--effort".to_owned(), effort.to_owned()]);
        }
    }
    if !line.trim().is_empty() {
        argv.extend(["--arguments".to_owned(), line.trim().to_owned()]);
    }
    argv
}

/// What is changed in the profile before such a start, in the words of
/// `moonship profiles`: its arguments, where those of this start are added
/// to them for good. Nothing else is changed before a start.
pub fn changes_first(profile: &Profile, always: Option<&str>) -> Vec<Vec<String>> {
    let line = always.map(str::trim).filter(|line| !line.is_empty());
    line.map(|line| {
        let own = profile.arguments.trim();
        vec!["set".to_owned(), profile.id.clone(), "arguments".to_owned(), if own.is_empty() { line.to_owned() } else { format!("{own} {line}") }]
    })
    .into_iter()
    .collect()
}

/// A row of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    /// A profile, by its place among the computer's.
    Profile(usize),
    /// An agent of a computer of before profiles.
    Agent(Agent),
    Terminal,
    Resume,
    Browser,
}

/// What the card offers, as the computer in front told it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offers {
    /// Its profiles; none where its Moonship is of before them.
    pub profiles: Option<Vec<Profile>>,
    /// The agents it has, for such a computer.
    pub agents: Vec<Agent>,
    /// The agents it can talk with in a chat, by their chat names.
    pub chats: Vec<String>,
    /// It finds the agents' conversations, and the window has a browser.
    pub resume: bool,
    pub browser: bool,
}

impl Offers {
    /// Every row, in the computer's order, which never changes by use.
    pub fn rows(&self) -> Vec<Row> {
        let agents: Vec<Row> = match &self.profiles {
            Some(profiles) => (0..profiles.len()).map(Row::Profile).collect(),
            None => self.agents.iter().copied().map(Row::Agent).collect(),
        };
        let others = [(Row::Terminal, true), (Row::Resume, self.resume), (Row::Browser, self.browser)];
        agents.into_iter().chain(others.into_iter().filter(|(_, offered)| *offered).map(|(row, _)| row)).collect()
    }

    pub fn profile(&self, at: usize) -> Option<&Profile> {
        self.profiles.as_ref()?.get(at)
    }

    pub fn name(&self, row: Row) -> &str {
        match row {
            Row::Profile(at) => self.profile(at).map_or("", |profile| profile.title.as_str()),
            Row::Agent(agent) => agent.title(),
            Row::Terminal => "Terminal",
            Row::Resume => "Resume a Conversation…",
            Row::Browser => "Browser",
        }
    }

    /// Whether the agent can be a chat there.
    pub fn chats(&self, agent: Agent) -> bool {
        self.chats.iter().any(|name| name == agent.chat_name())
    }

    /// The words a row is found by, besides its name: a profile's id and
    /// own name.
    fn words(&self, row: Row) -> Vec<&str> {
        match row {
            Row::Profile(at) => self.profile(at).map_or(vec![], |profile| vec![profile.title.as_str(), profile.id.as_str(), profile.name.as_str()]),
            Row::Agent(agent) => vec![agent.title(), agent.name()],
            row => vec![self.name(row)],
        }
    }

    /// The rows `typed` finds: those of which it begins a word.
    pub fn found(&self, typed: &str) -> Vec<Row> {
        let typed = fold(typed.trim());
        let begins = |said: &str| {
            let said = fold(said);
            said.starts_with(&typed) || said.split(|c: char| !c.is_alphanumeric()).any(|word| word.starts_with(&typed))
        };
        let finds = |row: &Row| typed.is_empty() || self.words(*row).into_iter().any(begins);
        self.rows().into_iter().filter(finds).collect()
    }

    /// Which of them is chosen: the first whose name or id begins with what
    /// was typed, else the first.
    pub fn best(&self, found: &[Row], typed: &str) -> usize {
        let typed = fold(typed.trim());
        found.iter().position(|row| self.words(*row).iter().take(2).any(|said| fold(said).starts_with(&typed))).unwrap_or(0)
    }
}

/// A start the card asks the window for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start {
    pub profile: String,
    pub title: String,
    pub argv: Vec<String>,
    /// What is changed in the profile first, in the words of `moonship
    /// profiles`.
    pub first: Vec<Vec<String>>,
    /// From the options: the card stays until the computer said yes, and
    /// says its no.
    pub stays: bool,
}

/// What the user did with the card.
pub enum Outcome {
    Stay,
    Close,
    Start(Start),
    /// An agent of a computer of before profiles, as it always started.
    Agent(Agent),
    Command(Command),
    /// How agents open from now on.
    OpenAs(bool),
    /// The values of a line of the options, under its value.
    Menu(Line, Rect),
    /// The Agents card, where the profiles are set up.
    Agents,
}

/// What came while the card waited.
pub enum Came {
    Nothing,
    Changed,
    /// The profile is changed: the start goes now.
    Send(Start),
    /// The computer opened it: the card goes.
    Opened(u32, Start),
}

/// A line of the options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Head,
    Model,
    Effort,
    Form,
    Arguments,
    Always,
}

/// What a press finds on the options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Back,
    Value(Line),
    Segment(bool),
    Field,
    Always,
    Start,
}

/// The options of one start of a profile.
pub struct Options {
    at: usize,
    model: String,
    effort: String,
    chat: bool,
    words: TextField,
    always: bool,
    line: Line,
    /// What its computer said to the start.
    problem: Option<String>,
    hover: Option<Part>,
}

/// What the check in the options' foot does.
const ALWAYS: &str = "Always use these arguments";

/// Sizes, in points.
const HEAD: f64 = 54.;
const LINE: f64 = 36.;
const NOTE: f64 = 24.;
const LABEL: f64 = 46.;
const VALUE: f64 = 100.;

struct Page {
    card: Rect,
    head: Rect,
    back: Rect,
    lines: Vec<(Line, Rect)>,
    segments: Option<[Rect; 2]>,
    note: Rect,
    always: Option<Rect>,
    start: Rect,
}

pub struct NewTab {
    pub connection: Connection,
    pub offers: Offers,
    list: Picker,
    found: Vec<Row>,
    options: Option<Options>,
    /// The profiles as the computer tells them now: asked as the card opens.
    asked: Option<mpsc::Receiver<Option<Vec<Profile>>>>,
    /// The changes to a profile a start waits for, and that start.
    changing: Option<(mpsc::Receiver<Result<(), String>>, Start)>,
    /// A start from the options, sent, and the computer's answer to come.
    starting: Option<(mpsc::Receiver<Result<u32, String>>, Start)>,
    hover_foot: Option<bool>,
    hover_agents: bool,
}

impl NewTab {
    /// Opened under the "+", it hangs from it where the strip has it now.
    pub fn follow(&mut self, plus: Option<Rect>) {
        if let (Some(under), Some(plus)) = (self.list.under.as_mut(), plus) {
            *under = plus;
        }
    }

    /// Opens on the profile started last from this window, under the "+"
    /// where it was pressed; asks the computer for its profiles as they are
    /// now, and what their plans have left.
    pub fn open(view: View, connection: Connection, offers: Offers, last: Option<&str>, under: Option<Rect>) -> Self {
        let mut this = Self { connection, offers, list: Picker::default(), found: vec![], options: None, asked: None, changing: None, starting: None, hover_foot: None, hover_agents: false };
        this.found = this.offers.rows();
        let at = last.and_then(|id| this.offers.profiles.iter().flatten().position(|profile| profile.id == id)).unwrap_or(0);
        this.list = Picker::on(at);
        this.list.under = under;
        if this.offers.profiles.is_some() {
            let (tx, rx) = mpsc::channel();
            let (route, waker) = (this.connection.clone(), view.waker());
            let asked = std::thread::Builder::new().name("profiles".into()).spawn(move || {
                let told = route.profiles(&[]).ok().and_then(|body| profiles(&crate::json::parse(&body)?));
                if tx.send(told).is_ok() {
                    waker.wake();
                }
            });
            this.asked = asked.ok().map(|_| rx);
        }
        this.ask(view);
        this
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
    /// row stays chosen. Profiles once told stay while it tells none.
    pub fn listed(&mut self, view: View, mut offers: Offers) {
        if offers.profiles.is_none() {
            offers.profiles.clone_from(&self.offers.profiles);
        }
        if offers == self.offers {
            return;
        }
        let ids = |offers: &Offers| offers.profiles.iter().flatten().map(|profile| profile.id.clone()).collect::<Vec<_>>();
        let new = ids(&offers) != ids(&self.offers);
        let chosen = self.found.get(self.list.went_to().unwrap_or(0)).and_then(|row| self.row_id(*row));
        let at_options = self.options.as_ref().and_then(|options| self.offers.profile(options.at)).map(|profile| profile.id.clone());
        self.offers = offers;
        self.find();
        if let Some(id) = chosen
            && let Some(at) = self.found.iter().position(|row| self.row_id(*row).as_deref() == Some(id.as_str()))
        {
            self.list.follow(at);
        }
        if let Some(id) = at_options {
            match self.offers.profiles.iter().flatten().position(|profile| profile.id == id) {
                Some(at) => self.options.iter_mut().for_each(|options| options.at = at),
                None => self.options = None,
            }
        }
        if new {
            self.ask(view);
        }
    }

    fn row_id(&self, row: Row) -> Option<String> {
        match row {
            Row::Profile(at) => self.offers.profile(at).map(|profile| profile.id.clone()),
            row => Some(self.offers.name(row).to_owned()),
        }
    }

    fn find(&mut self) {
        self.found = self.offers.found(&self.list.text.value);
    }

    /// Takes what came, if anything did.
    pub fn poll(&mut self, view: View) -> Came {
        if let Some(asked) = &self.asked {
            match asked.try_recv() {
                Ok(told) => {
                    self.asked = None;
                    if told.is_some() {
                        self.listed(view, Offers { profiles: told, ..self.offers.clone() });
                    }
                    return Came::Changed;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.asked = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some((changed, _)) = &self.changing {
            match changed.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {}
                answer => {
                    let Some((_, start)) = self.changing.take() else { return Came::Nothing };
                    match answer {
                        Ok(Ok(())) => {
                            self.changed(&start.first);
                            return Came::Send(start);
                        }
                        Ok(Err(reason)) => self.failed(reason),
                        Err(_) => self.failed("This computer did not answer.".into()),
                    }
                    return Came::Changed;
                }
            }
        }
        if let Some((opened, _)) = &self.starting {
            match opened.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {}
                answer => {
                    let Some((_, start)) = self.starting.take() else { return Came::Nothing };
                    match answer {
                        Ok(Ok(id)) => return Came::Opened(id, start),
                        Ok(Err(reason)) => self.failed(reason),
                        Err(_) => self.failed("Could not confirm the new terminal.".into()),
                    }
                    return Came::Changed;
                }
            }
        }
        Came::Nothing
    }

    /// Changes the profile as a start asks first, one change after the
    /// other, off the thread that draws.
    pub fn change_first(&mut self, view: View, start: Start) {
        let (tx, rx) = mpsc::channel();
        let (route, waker, words) = (self.connection.clone(), view.waker(), start.first.clone());
        let asked = std::thread::Builder::new().name("profiles".into()).spawn(move || {
            let done = words.iter().try_for_each(|words| route.profiles(words).map(drop));
            if tx.send(done).is_ok() {
                waker.wake();
            }
        });
        match asked {
            Ok(_) => self.changing = Some((rx, start)),
            Err(_) => self.failed("Could not change the profile.".into()),
        }
    }

    /// What its computer said yes to is the profile's own from now on: the
    /// line kept for good is no longer this start's, and is never sent twice.
    fn changed(&mut self, first: &[Vec<String>]) {
        for words in first {
            let [_, id, key, value] = words.as_slice() else { continue };
            if let Some(profile) = self.offers.profiles.iter_mut().flatten().find(|profile| &profile.id == id)
                && key == "arguments"
            {
                profile.arguments.clone_from(value);
            }
            if key == "arguments"
                && let Some(options) = &mut self.options
            {
                options.words = TextField::default();
                options.always = false;
            }
        }
    }

    /// Waits for the computer's answer to a start from the options.
    pub fn wait(&mut self, answer: mpsc::Receiver<Result<u32, String>>, start: Start) {
        self.starting = Some((answer, start));
    }

    /// What the computer said to a start, in its own words, under the
    /// field: the card stays.
    pub fn failed(&mut self, reason: String) {
        if let Some(options) = &mut self.options {
            options.problem = Some(reason.chars().filter(|c| !c.is_control()).take(400).collect());
        }
    }

    fn waits(&self) -> bool {
        self.changing.is_some() || self.starting.is_some()
    }

    pub fn select_all(&mut self) {
        match &mut self.options {
            Some(options) => options.words.select_all(),
            None => self.list.text.select_all(),
        }
    }

    fn models(&self, agent: Agent) -> Option<Arc<Vec<Model>>> {
        self.connection.models(agent.name()).filter(|models| !models.is_empty())
    }

    /// The options of a start of the profile at `at`, as the profile has
    /// them.
    fn options_of(&self, at: usize, chat: bool) -> Option<Options> {
        let profile = self.offers.profile(at)?;
        let chat = chat && self.offers.chats(profile.agent);
        let mut options = Options { at, model: profile.model.clone(), effort: profile.effort.clone(), chat, words: TextField::default(), always: false, line: Line::Model, problem: None, hover: None };
        if options.model.is_empty() {
            options.effort.clear();
        }
        Some(options)
    }

    /// What a press on the row of the profile at `at` starts: as last time.
    fn as_last_time(&self, at: usize, chat: bool) -> Option<Start> {
        let profile = self.offers.profile(at)?;
        let chat = chat && self.offers.chats(profile.agent);
        Some(Start { profile: profile.id.clone(), title: profile.title.clone(), argv: start_words(profile, chat, &profile.model, &profile.effort, ""), first: vec![], stays: false })
    }

    /// The layout of the list, with room at its foot for how agents open,
    /// and under the rows for what is missing, where it fits.
    fn lay_out(&self, size: (usize, usize), scale: f64) -> picker::Layout {
        let (count, all) = (self.found.len(), self.offers.rows().len());
        let lay_out = |more: usize| self.list.lay_out(size, scale, (count + more, all + more), Some("Agents…")).without_button();
        match self.missing() {
            Some(_) => lay_out(1).with_line().unwrap_or_else(|| lay_out(0)),
            None => lay_out(0),
        }
    }

    /// What is said under the rows where the computer has no agent to
    /// start, as the Agents card names it: only while nothing is typed, as
    /// all it can start is in sight then.
    fn missing(&self) -> Option<String> {
        let none = self.offers.profiles.as_ref().is_some_and(Vec::is_empty);
        let place = match self.connection.name() {
            "local" if cfg!(target_os = "macos") => "this Mac",
            "local" => "this computer",
            name => name,
        };
        (none && self.list.text.value.is_empty()).then(|| format!("No agent was found on {place}"))
    }

    fn foot(&self, layout: &picker::Layout, scale: f64) -> (Rect, Option<[Rect; 2]>) {
        let px = |n: f64| (n * scale).round() as i32;
        let card = layout.card;
        let foot = Rect { y: card.y + card.height - px(picker::FOOT), height: px(picker::FOOT), ..card };
        let segments = (!self.offers.chats.is_empty()).then(|| {
            let x = card.x + px(18.) + px(Style::Note.wide("Open as") + 10.);
            segments(Rect { x, y: foot.y + (foot.height - px(26.)) / 2, width: px(180.), height: px(26.) })
        });
        (foot, segments)
    }

    /// "Agents…" at the foot's right, where the computer has profiles.
    fn agents_button(&self, layout: &picker::Layout, scale: f64) -> Option<Rect> {
        self.offers.profiles.as_ref()?;
        let px = |n: f64| (n * scale).round() as i32;
        let (foot, _) = self.foot(layout, scale);
        let width = px(Style::Note.wide("Agents…") + 20.);
        Some(Rect { x: foot.x + foot.width - px(12.) - width, y: foot.y + (foot.height - px(26.)) / 2, width, height: px(26.) })
    }

    pub fn input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64, chat: bool) -> Outcome {
        view.request_frame();
        if self.options.is_some() {
            return self.options_input(view, event, size, scale);
        }
        let layout = self.lay_out(size, scale);
        let chosen = self.list.chosen(&layout).and_then(|at| self.found.get(at).copied());
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing => {
                let held = key.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
                let at_end = self.list.text.cursor == self.list.text.value.len() && self.list.text.selection().is_none();
                match (key.code, held) {
                    // Tab, and → past the text, lead to the options of the
                    // profile chosen.
                    (0x30, 0) | (0x7c, 0) if key.code == 0x30 || at_end => {
                        if let Some(Row::Profile(at)) = chosen {
                            self.options = self.options_of(at, chat);
                        }
                        return Outcome::Stay;
                    }
                    (0x30, _) => return Outcome::Stay,
                    // Nothing is behind the list to go back to.
                    (0x33 | 0x7b, _) if self.list.text.value.is_empty() => return Outcome::Stay,
                    _ => {}
                }
            }
            Event::Mouse(mouse) if mouse.kind == MouseKind::Down => {
                let row = layout.row_at(mouse.x, mouse.y).and_then(|at| Some((at, *self.found.get(at)?)));
                if let Some((at, Row::Profile(profile))) = row {
                    let more = layout.rect(at).is_some_and(|r| mouse.x >= f64::from(r.x + r.width - (34. * scale) as i32));
                    if mouse.button == 1 || mouse.button == 0 && more {
                        self.list.follow(at);
                        self.options = self.options_of(profile, chat);
                        return Outcome::Stay;
                    }
                }
                if let (_, Some(segments)) = self.foot(&layout, scale)
                    && mouse.button == 0
                    && let Some(side) = segments.iter().position(|r| r.contains(mouse.x, mouse.y))
                {
                    return Outcome::OpenAs(side == 0);
                }
                if mouse.button == 0 && self.agents_button(&layout, scale).is_some_and(|r| r.contains(mouse.x, mouse.y)) {
                    return Outcome::Agents;
                }
                if mouse.button != 0 {
                    return Outcome::Stay;
                }
            }
            Event::Mouse(mouse) if mouse.kind == MouseKind::Moved => {
                let over = self.foot(&layout, scale).1.and_then(|segments| segments.iter().position(|r| r.contains(mouse.x, mouse.y))).map(|side| side == 0);
                self.hover_foot = over;
                self.hover_agents = self.agents_button(&layout, scale).is_some_and(|r| r.contains(mouse.x, mouse.y));
                if over.is_some() || self.hover_agents {
                    window::set_pointer(Pointer::Link);
                    return Outcome::Stay;
                }
            }
            _ => {}
        }
        match self.list.input(view, event, &layout) {
            Pick::Stay | Pick::Done => Outcome::Stay,
            Pick::Typed => {
                self.find();
                let best = self.offers.best(&self.found, &self.list.text.value);
                self.list.follow(best);
                Outcome::Stay
            }
            Pick::Back | Pick::Close => Outcome::Close,
            Pick::Take(at) => match self.found.get(at).copied() {
                Some(Row::Profile(at)) => self.as_last_time(at, chat).map_or(Outcome::Stay, Outcome::Start),
                Some(Row::Agent(agent)) => Outcome::Agent(agent),
                Some(Row::Terminal) => Outcome::Command(Command::NewTerminal),
                Some(Row::Resume) => Outcome::Command(Command::ResumeConversation),
                Some(Row::Browser) => Outcome::Command(Command::BrowserTab),
                None => Outcome::Stay,
            },
        }
    }

    /// Where everything of the options goes, in a card as wide as the
    /// list's, at the same place.
    fn page(&self, options: &Options, size: (usize, usize), scale: f64) -> Page {
        let px = |n: f64| (n * scale).round() as i32;
        let profile = self.offers.profile(options.at);
        let form = profile.is_some_and(|profile| self.offers.chats(profile.agent));
        let lines: Vec<Line> = [Line::Model, Line::Effort].into_iter().chain(form.then_some(Line::Form)).chain([Line::Arguments]).collect();
        // What is said under the field has all the room it needs.
        let room = 640f64.min(size.0 as f64 / scale - 24.) - LABEL - VALUE - 18.;
        let rows = super::multiline::wrap(&self.says(options).0, room, |text| Style::Note.wide(text)).len().clamp(1, 4) as i32;
        let height = px(HEAD) + px(8.) + px(LINE) * lines.len() as i32 + px(NOTE) + px(NOTE - 6.) * (rows - 1) + px(8.) + px(picker::FOOT);
        let card = match self.list.under {
            Some(under) => picker::place_under(size, scale, height, under),
            None => picker::place(size, scale, height),
        };
        let head = Rect { height: px(HEAD), ..card };
        let back = Rect { x: card.x + px(8.), y: head.y + px(11.), width: px(32.), height: head.height - px(22.) };
        let left = card.x + px(LABEL + VALUE);
        let value = |y: i32| Rect { x: left, y: y + (px(LINE) - px(28.)) / 2, width: card.x + card.width - px(18.) - left, height: px(28.) };
        let top = head.y + head.height + px(8.);
        let lines: Vec<(Line, Rect)> = lines.into_iter().enumerate().map(|(at, line)| (line, value(top + px(LINE) * at as i32))).collect();
        let segments = lines.iter().find(|(line, _)| *line == Line::Form).map(|&(_, r)| segments(Rect { width: px(180.), ..r }));
        let field = lines.last().map_or(head, |&(_, r)| r);
        let note = Rect { y: field.y + field.height + px(4.), height: px(NOTE) - px(4.) + px(NOTE - 6.) * (rows - 1), ..field };
        let off = profile.is_none_or(|profile| options.chat && profile.agent != Agent::Claude);
        let start = Rect { x: card.x + card.width - px(12.) - px(96.), y: card.y + card.height - px(12.) - px(30.), width: px(96.), height: px(30.) };
        // Always is in the foot, under the field it is about.
        let always = Rect { x: left, y: start.y, width: px(Style::Note.wide(ALWAYS) + 24.), height: start.height };
        Page { card, head, back, lines, segments, note, always: (!off).then_some(always), start }
    }

    /// The lines that keys go to, in their order: those that can change.
    fn lines(&self, options: &Options) -> Vec<Line> {
        let Some(profile) = self.offers.profile(options.at) else { return vec![Line::Head] };
        let models = self.models(profile.agent);
        let efforts = !options.model.is_empty() && models.as_ref().is_some_and(|models| models.iter().any(|m| m.id == options.model && !m.efforts.is_empty()));
        let off = options.chat && profile.agent != Agent::Claude;
        let lines = [(Line::Head, true), (Line::Model, models.is_some()), (Line::Effort, efforts), (Line::Form, self.offers.chats(profile.agent)), (Line::Arguments, !off), (Line::Always, !off)];
        lines.into_iter().filter(|(_, on)| *on).map(|(line, _)| line).collect()
    }

    /// The values a line can have, each with its words and whether it holds.
    pub fn choices(&self, line: Line) -> Vec<(String, bool, String)> {
        let Some(options) = &self.options else { return vec![] };
        let Some(profile) = self.offers.profile(options.at) else { return vec![] };
        let Some(models) = self.models(profile.agent) else { return vec![] };
        match line {
            Line::Model => std::iter::once(("Default".to_owned(), options.model.is_empty(), String::new()))
                .chain(models.iter().map(|m| (m.label.clone(), m.id == options.model, m.id.clone())))
                .collect(),
            Line::Effort => {
                let Some(model) = models.iter().find(|m| m.id == options.model) else { return vec![] };
                // Antigravity names a level of each model as a model of its
                // own: one of them is always said.
                let none = (profile.agent != Agent::Antigravity || model.efforts.is_empty()).then(|| ("Default".to_owned(), options.effort.is_empty(), String::new()));
                none.into_iter().chain(model.efforts.iter().map(|level| (effort_label(level), *level == options.effort, level.clone()))).collect()
            }
            _ => vec![],
        }
    }

    /// Gives a line of the options the value chosen for it.
    pub fn set(&mut self, line: Line, value: String) {
        let Some(options) = &self.options else { return };
        let Some(profile) = self.offers.profile(options.at) else { return };
        let models = self.models(profile.agent);
        let agy = profile.agent == Agent::Antigravity;
        let Some(options) = &mut self.options else { return };
        options.problem = None;
        match line {
            Line::Model => {
                let model = models.iter().flat_map(|models| models.iter()).find(|m| m.id == value);
                options.effort = match model {
                    None => String::new(),
                    Some(model) if model.efforts.contains(&options.effort) => options.effort.clone(),
                    Some(model) if agy => [&model.default].into_iter().chain(model.efforts.first()).find(|level| !level.is_empty()).cloned().unwrap_or_default(),
                    Some(_) => String::new(),
                };
                options.model = value;
            }
            Line::Effort => options.effort = value,
            _ => {}
        }
    }

    /// The next value of a line, or the one before.
    fn turn(&mut self, line: Line, by: isize) {
        let choices = self.choices(line);
        let Some(at) = choices.iter().position(|(_, holds, _)| *holds).or((!choices.is_empty()).then_some(0)) else { return };
        let to = (at as isize + by).clamp(0, choices.len() as isize - 1) as usize;
        if let Some((_, _, value)) = choices.into_iter().nth(to) {
            self.set(line, value);
        }
    }

    /// What Start sends, or why it cannot be sent.
    fn start(&self) -> Result<Start, String> {
        let options = self.options.as_ref().ok_or_else(String::new)?;
        let profile = self.offers.profile(options.at).ok_or_else(String::new)?;
        let off = options.chat && profile.agent != Agent::Claude;
        let typed = if off { "" } else { options.words.value.trim() };
        if crate::settings::words(typed).is_none() {
            return Err("A quote is left open.".to_owned());
        }
        // What its computer would refuse is refused here, before anything
        // of the profile is changed.
        if !typed.is_empty() {
            crate::profiles::check(profile.agent, "arguments", typed)?;
        }
        let always = (options.always && !typed.is_empty()).then_some(typed);
        let argv = start_words(profile, options.chat, &options.model, &options.effort, if always.is_some() { "" } else { typed });
        Ok(Start { profile: profile.id.clone(), title: profile.title.clone(), argv, first: changes_first(profile, always), stays: true })
    }

    fn part_at(&self, page: &Page, x: f64, y: f64) -> Option<Part> {
        if page.back.contains(x, y) {
            return Some(Part::Back);
        }
        if page.start.contains(x, y) {
            return Some(Part::Start);
        }
        if let Some(r) = page.always
            && r.contains(x, y)
        {
            return Some(Part::Always);
        }
        if let Some(segments) = page.segments
            && let Some(side) = segments.iter().position(|r| r.contains(x, y))
        {
            return Some(Part::Segment(side == 0));
        }
        let (line, _) = page.lines.iter().find(|(line, r)| *line != Line::Form && r.contains(x, y))?;
        Some(if *line == Line::Arguments { Part::Field } else { Part::Value(*line) })
    }

    fn options_input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        let Some(options) = &self.options else { return Outcome::Stay };
        let page = self.page(options, size, scale);
        let lines = self.lines(options);
        let off = !lines.contains(&Line::Arguments);
        let field = page.lines.iter().find(|(line, _)| *line == Line::Arguments).map(|&(_, r)| Rect { x: r.x + (10. * scale) as i32, width: r.width - (20. * scale) as i32, ..r });
        let Some(options) = &mut self.options else { return Outcome::Stay };
        let step = |options: &mut Options, by: isize| {
            let at = lines.iter().position(|line| *line == options.line).unwrap_or(0) as isize;
            options.line = lines[(at + by).clamp(0, lines.len() as isize - 1) as usize];
        };
        if !lines.contains(&options.line) {
            options.line = if lines.contains(&Line::Model) { Line::Model } else { Line::Head };
        }
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => {
                if key.composing {
                    if options.line == Line::Arguments && options.words.edit_key(view, key) {
                        options.problem = None;
                    }
                    return Outcome::Stay;
                }
                let held = key.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
                let (line, shift) = (options.line, held & modifiers::SHIFT != 0);
                match key.code {
                    0x35 if !key.repeat => self.options = None,
                    0x24 | 0x4c if !key.repeat => return self.pressed_start(),
                    0x7e if held == 0 => step(options, -1),
                    0x7d if held == 0 => step(options, 1),
                    0x30 => step(options, if shift { -1 } else { 1 }),
                    0x7b if line == Line::Head && held == 0 => self.options = None,
                    0x7b | 0x7c if held == 0 && matches!(line, Line::Model | Line::Effort) => self.turn(line, if key.code == 0x7b { -1 } else { 1 }),
                    0x7b | 0x7c if held == 0 && line == Line::Form => options.chat = key.code == 0x7b,
                    0x7b | 0x7c if held == 0 && line == Line::Always => options.always = !options.always,
                    _ if line == Line::Arguments && options.words.edit_key(view, key) => options.problem = None,
                    _ => {}
                }
            }
            Event::Text(words) | Event::Paste(words) if !off => {
                if options.line == Line::Always && words == " " {
                    options.always = !options.always;
                    return Outcome::Stay;
                }
                // What is typed is for the arguments, from any line.
                options.line = Line::Arguments;
                options.words.clear_composing();
                if options.words.insert(words, matches!(event, Event::Paste(_))) {
                    options.problem = None;
                }
            }
            Event::Marked { text, selected } if !off => {
                options.line = Line::Arguments;
                options.words.composing.clone_from(text);
                options.words.composing_cursor = *selected;
            }
            Event::Copy => {
                if let Some(words) = options.words.selected_text() {
                    let _ = view.set_pasteboard_text(words);
                }
            }
            Event::Left => options.hover = None,
            Event::Mouse(mouse) => {
                let part = if page.card.contains(mouse.x, mouse.y) { self.part_at(&page, mouse.x, mouse.y) } else { None };
                let Some(options) = &mut self.options else { return Outcome::Stay };
                match mouse.kind {
                    MouseKind::Moved => {
                        options.hover = part;
                        window::set_pointer(match part {
                            Some(Part::Field) => Pointer::Text,
                            Some(_) => Pointer::Link,
                            None => Pointer::Arrow,
                        });
                    }
                    MouseKind::Down if mouse.button == 0 => match part {
                        _ if !page.card.contains(mouse.x, mouse.y) => return Outcome::Close,
                        Some(Part::Back) => self.options = None,
                        Some(Part::Start) => return self.pressed_start(),
                        Some(Part::Always) => {
                            options.always = !options.always;
                            options.line = Line::Always;
                        }
                        Some(Part::Segment(chat)) => {
                            options.chat = chat;
                            options.line = Line::Form;
                        }
                        Some(Part::Value(line)) if lines.contains(&line) => {
                            options.line = line;
                            let r = page.lines.iter().find(|(at, _)| *at == line).map(|&(_, r)| r).unwrap_or(page.card);
                            return Outcome::Menu(line, r);
                        }
                        Some(Part::Field) if !off => {
                            options.line = Line::Arguments;
                            if let Some(field) = field {
                                let shift = mouse.modifiers & modifiers::SHIFT != 0;
                                options.words.locate_in(Style::Code, mouse.x, field, scale, shift, mouse.clicks);
                                options.words.dragging = true;
                            }
                        }
                        _ => {}
                    },
                    MouseKind::Dragged if options.words.dragging => {
                        if let Some(field) = field {
                            options.words.locate_in(Style::Code, mouse.x, field, scale, true, 1);
                        }
                    }
                    MouseKind::Up => options.words.dragging = false,
                    _ => {}
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    fn pressed_start(&mut self) -> Outcome {
        if self.waits() {
            return Outcome::Stay;
        }
        match self.start() {
            Ok(start) => Outcome::Start(start),
            Err(reason) => {
                self.failed(reason);
                Outcome::Stay
            }
        }
    }

    /// What a profile's row says beside its title, and at its end.
    fn item<'a>(&'a self, row: Row, theme: &Theme) -> Item<'a> {
        let c = &theme.chrome;
        let plain = |face: Icon, end: String| Item { face: Face::Icon(face), name: self.offers.name(row).into(), aside: "".into(), end: end.into(), ink: None, state: None };
        let key = |key: &str| super::finder::shortcut(key, modifiers::COMMAND);
        match row {
            Row::Profile(at) => {
                let Some(profile) = self.offers.profile(at) else { return plain(Icon::Agent, String::new()) };
                let models = self.models(profile.agent);
                let left = self.connection.reading(&profile.id).and_then(|told| row_end(&told, now(), offset()));
                let ink = left.as_ref().map(|(_, tone)| ink(*tone, theme));
                Item {
                    face: Face::Icon(Icon::agent(profile.agent.name())),
                    name: profile.title.as_str().into(),
                    aside: starts_with(&profile.model, &profile.effort, models.as_deref().map(Vec::as_slice)).into(),
                    end: left.map(|(words, _)| words).unwrap_or_default().into(),
                    ink,
                    state: Some((Icon::Right, c.tertiary)),
                }
            }
            Row::Agent(agent) => plain(Icon::agent(agent.name()), String::new()),
            Row::Terminal => plain(Icon::Prompt, key("t")),
            Row::Resume => plain(Icon::Refresh, key("y")),
            Row::Browser => plain(Icon::Browser, String::new()),
        }
    }

    fn note(&self) -> String {
        format!("Nothing called “{}”", self.list.text.value.trim())
    }

    pub fn draw(&self, size: (usize, usize), scale: f64, theme: &Theme, chat: bool, marks: &mut Vec<Mark<'_>>) -> Rect {
        picker::behind(size, theme, marks);
        if let Some(options) = &self.options {
            return self.draw_options(options, size, scale, theme, marks);
        }
        let c = &theme.chrome;
        let layout = self.lay_out(size, scale);
        let caret = self.list.draw(&layout, theme, "New tab", &self.note(), None, |at| self.item(self.found[at], theme), marks);
        let mut p = Paint { marks, scale };
        if let (Some(r), Some(missing)) = (layout.line(), self.missing()) {
            p.text(r, &missing, Style::Title, Align::Center, c.secondary);
        }
        let rule = p.px(0.5).max(1);
        // A line between the agents and the rest.
        let first = self.found.iter().position(|row| !matches!(row, Row::Profile(_) | Row::Agent(_)));
        if let Some(first) = first.filter(|first| *first > 0)
            && let Some(r) = layout.rect(first)
        {
            p.fill(Rect { x: r.x + p.px(10.), y: r.y - rule / 2, width: r.width - p.px(20.), height: rule }, 0., c.rule);
        }
        let (foot, segments) = self.foot(&layout, scale);
        p.fill(Rect { height: rule, ..foot }, 0., c.rule);
        if let Some(segments) = segments {
            p.text(Rect { x: foot.x + p.px(18.), width: p.px(80.), ..foot }, "Open as", Style::Note, Align::Start, c.secondary);
            draw_segments(&mut p, theme, segments, chat, self.hover_foot, false);
        }
        if let Some(r) = self.agents_button(&layout, scale) {
            if self.hover_agents {
                p.fill(r, 7., tint(c.label, 0x14));
            }
            p.text(r, "Agents…", Style::Note, Align::Center, if self.hover_agents { c.label } else { c.secondary });
        }
        caret
    }

    fn draw_options(&self, options: &Options, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Rect {
        let c = &theme.chrome;
        let page = self.page(options, size, scale);
        let lines = self.lines(options);
        card::frame(page.card, scale, theme, marks);
        let mut p = Paint { marks, scale };
        let Some(profile) = self.offers.profile(options.at) else { return page.head };
        let models = self.models(profile.agent);
        // The head: back, the title, and every window of the plan.
        let focus = |line: Line| options.line == line;
        if focus(Line::Head) {
            card::ring(&mut p, page.back, 8., theme);
        } else if options.hover == Some(Part::Back) {
            p.fill(page.back, 8., c.hover);
        }
        p.sized(page.back, Icon::Left, 16., c.secondary);
        let x = page.card.x + p.px(LABEL);
        let title = (Style::Title.wide(&profile.title) * scale).ceil() as i32 + 1;
        let end = page.card.x + page.card.width - p.px(18.);
        p.text(Rect { x, width: title.min(end - x), ..page.head }, &profile.title, Style::Title, Align::Start, c.label);
        let parts = self.connection.reading(&profile.id).map(|told| head_parts(&told, now(), offset())).unwrap_or_default();
        let room = end - x - title - p.px(16.);
        if room > p.px(40.) {
            paint_parts(&mut p, Rect { x: end - room, width: room, ..page.head }, &parts, true, theme);
        }
        let rule = p.px(0.5).max(1);
        p.fill(Rect { y: page.head.y + page.head.height - rule, height: rule, ..page.head }, 0., c.rule);
        let mut caret = page.head;
        for &(line, r) in &page.lines {
            let on = lines.contains(&line);
            let label = Rect { x, width: r.x - x - p.px(8.), ..r };
            let name = match line {
                Line::Model => "Model",
                Line::Effort => "Effort",
                Line::Form => "Open as",
                _ => "Arguments",
            };
            p.text(label, name, Style::Message, Align::Start, c.secondary);
            match line {
                Line::Form => {
                    if let Some(segments) = page.segments {
                        let hover = match options.hover {
                            Some(Part::Segment(chat)) => Some(chat),
                            _ => None,
                        };
                        draw_segments(&mut p, theme, segments, options.chat, hover, focus(Line::Form));
                    }
                }
                Line::Arguments => {
                    if focus(Line::Arguments) {
                        card::ring(&mut p, r, 8., theme);
                    }
                    p.fill(r, 8., tint(c.label, if on { 0x12 } else { 0x08 }));
                    let field = Rect { x: r.x + p.px(10.), width: r.width - p.px(20.), ..r };
                    let hint = if on { "Added to its command, as in a shell" } else { "" };
                    if let Some(at) = options.words.paint_in(Style::Code, &mut p, theme, field, focus(Line::Arguments) && on, hint) {
                        caret = at;
                    }
                }
                Line::Model | Line::Effort => {
                    let says = self.value_says(options, line, models.as_deref().map(Vec::as_slice));
                    if focus(line) {
                        card::ring(&mut p, r, 8., theme);
                    }
                    let lit = on && options.hover == Some(Part::Value(line));
                    p.fill(r, 8., tint(c.label, if !on { 0x08 } else if lit { 0x20 } else { 0x12 }));
                    let mut end = r.x + r.width - p.px(10.);
                    if on {
                        p.sized(Rect { x: end - p.px(10.), width: p.px(12.), ..r }, Icon::Down, 12., c.tertiary);
                        end -= p.px(16.);
                    }
                    let text = Rect { x: r.x + p.px(10.), width: end - r.x - p.px(10.), ..r };
                    p.text(text, &says, Style::Tab, Align::Start, if on { c.label } else { c.tertiary });
                }
                _ => {}
            }
        }
        // Under the field: what is wrong, what cannot be, or what the
        // profile adds already, on as many rows as it takes.
        let (says, tone) = self.says(options);
        let ink = ink(tone, theme);
        let says = visible(&says);
        for (at, row) in super::multiline::wrap(&says, f64::from(page.note.width) / scale, |text| Style::Note.wide(text)).into_iter().take(4).enumerate() {
            let r = Rect { y: page.note.y + p.px(NOTE - 6.) * at as i32, height: p.px(NOTE) - p.px(4.), ..page.note };
            p.text(r, says[row].trim(), Style::Note, Align::Start, ink);
        }
        if let Some(r) = page.always {
            let side = p.px(14.);
            let square = Rect { x: r.x, y: r.y + (r.height - side) / 2, width: side, height: side };
            if focus(Line::Always) {
                card::ring(&mut p, square, 4., theme);
            }
            let lit = options.hover == Some(Part::Always);
            p.fill(square, 4., if options.always { tint(theme.accent(), 255) } else { tint(c.label, if lit { 0x40 } else { 0x28 }) });
            if options.always {
                p.sized(square, Icon::Check, 12., [0xff; 3]);
            }
            let words = Rect { x: square.x + side + p.px(7.), width: r.width - side - p.px(7.), ..r };
            p.text(words, ALWAYS, Style::Note, Align::Start, if options.always || lit { c.label } else { c.secondary });
        }
        // The foot: Start, and what goes on while it is answered.
        let foot = Rect { y: page.card.y + page.card.height - p.px(picker::FOOT), height: p.px(picker::FOOT), ..page.card };
        p.fill(Rect { height: rule, ..foot }, 0., c.rule);
        let ready = !self.waits() && self.start().is_ok();
        let faint = if !ready { 0x50 } else if options.hover == Some(Part::Start) { 0xdd } else { 0xff };
        p.fill(page.start, 9., tint(c.label, faint));
        p.text(Rect { x: page.start.x + p.px(14.), ..page.start }, "Start", Style::Heading, Align::Start, c.card);
        let [from, to] = [c.card, c.label];
        let dim = std::array::from_fn(|i| ((u16::from(from[i]) * 6 + u16::from(to[i]) * 4) / 10) as u8);
        p.text(Rect { width: page.start.width - p.px(13.), ..page.start }, "⏎", Style::Heading, Align::End, dim);
        if self.waits() {
            p.text(Rect { x: page.start.x - p.px(160.), width: p.px(148.), ..page.start }, "Starting…", Style::Note, Align::End, c.secondary);
        }
        caret
    }

    /// What is said under the field: what is wrong, what cannot be, or what
    /// the profile adds already; and how it stands out.
    fn says(&self, options: &Options) -> (String, Tone) {
        let Some(profile) = self.offers.profile(options.at) else { return (String::new(), Tone::Dim) };
        let typed = options.words.value.trim();
        let refused = if typed.is_empty() { None } else { crate::profiles::check(profile.agent, "arguments", typed).err() };
        match &options.problem {
            Some(problem) => (problem.clone(), Tone::Error),
            None if options.chat && profile.agent != Agent::Claude => (format!("A chat with {} takes no arguments", profile.agent.title()), Tone::Plain),
            None if crate::settings::words(typed).is_none() => ("A quote is left open.".to_owned(), Tone::Error),
            None if let Some(refused) = refused => (refused, Tone::Error),
            None if !profile.arguments.trim().is_empty() => (format!("After the profile's own: {}", profile.arguments.trim()), Tone::Dim),
            None => (String::new(), Tone::Dim),
        }
    }

    /// What the value of a line says.
    fn value_says(&self, options: &Options, line: Line, models: Option<&[Model]>) -> String {
        let model = models.and_then(|models| models.iter().find(|m| m.id == options.model));
        match line {
            Line::Model if options.model.is_empty() => "Default".into(),
            Line::Model => model.map_or_else(|| options.model.clone(), |m| m.label.clone()),
            Line::Effort if options.model.is_empty() => "Default".into(),
            Line::Effort if options.effort.is_empty() => "Default".into(),
            Line::Effort => effort_label(&options.effort),
            _ => String::new(),
        }
    }

    /// What the card shows, as the window's tests read it.
    pub fn describe(&self, size: (usize, usize), scale: f64, chat: bool) -> String {
        if let Some(options) = &self.options {
            return self.describe_options(options, size, scale);
        }
        let layout = self.lay_out(size, scale);
        let card = layout.card;
        let mut out = format!("new-tab list {card} {}\n", self.connection.name());
        out += &self.list.describe(&layout, |at| self.item(self.found[at], &super::theme::DARK));
        for (at, row) in self.found.iter().enumerate() {
            if let (Row::Profile(profile), Some(r)) = (row, layout.rect(at)) {
                let more = Rect { x: r.x + r.width - (34. * scale) as i32, width: (34. * scale) as i32, ..r };
                out += &format!("new-tab-more {at} {more}\n");
                // How what its plan has left stands out.
                let told = self.offers.profile(*profile).and_then(|profile| self.connection.reading(&profile.id));
                if let Some((_, tone)) = told.and_then(|told| row_end(&told, now(), offset())) {
                    out += &format!("new-tab-left {at} {}\n", format!("{tone:?}").to_lowercase());
                }
            }
        }
        if self.found.is_empty() {
            out += &format!("new-tab-note 0 0 0 0 {}\n", self.note());
        }
        if let (Some(r), Some(missing)) = (layout.line(), self.missing()) {
            out += &format!("new-tab-note {r} {missing}\n");
        }
        if let (_, Some(segments)) = self.foot(&layout, scale) {
            for (r, (name, holds)) in segments.iter().zip([("chat", chat), ("terminal", !chat)]) {
                out += &format!("new-tab-open-as {name} {r}{}\n", if holds { " chosen" } else { "" });
            }
        }
        if let Some(r) = self.agents_button(&layout, scale) {
            out += &format!("button new-tab-agents {r}\n");
        }
        out
    }

    fn describe_options(&self, options: &Options, size: (usize, usize), scale: f64) -> String {
        let page = self.page(options, size, scale);
        let Some(profile) = self.offers.profile(options.at) else { return String::new() };
        let models = self.models(profile.agent);
        let lines = self.lines(options);
        let windows = self.connection.reading(&profile.id).map(|told| head_words(&told, now(), offset())).unwrap_or_default();
        let mut out = format!("new-tab options {} {}\n", page.card, profile.id);
        out += &format!("new-tab-head back {} {} | {windows}\n", page.back, profile.title);
        out += &format!("new-tab-focus {}\n", format!("{:?}", options.line).to_lowercase());
        let state = |line: Line| format!("{}{}", if options.line == line { " focused" } else { "" }, if lines.contains(&line) { "" } else { " off" });
        for &(line, r) in &page.lines {
            match line {
                Line::Model | Line::Effort => {
                    let name = if line == Line::Model { "model" } else { "effort" };
                    out += &format!("new-tab-line {name} {r}{} | {}\n", state(line), self.value_says(options, line, models.as_deref().map(Vec::as_slice)));
                }
                Line::Form => {
                    for (r, (name, holds)) in page.segments.iter().flatten().zip([("chat", options.chat), ("terminal", !options.chat)]) {
                        out += &format!("new-tab-form {name} {r}{}{}\n", if holds { " chosen" } else { "" }, state(Line::Form));
                    }
                }
                _ => out += &format!("new-tab-arguments field {r}{}{} | {}\n", options.words.describe(), state(Line::Arguments), options.words.value),
            }
        }
        if let Some(r) = page.always {
            out += &format!("new-tab-always check {r}{} {}\n", state(Line::Always), if options.always { "on" } else { "off" });
        }
        let says = match self.says(options) {
            (says, Tone::Error) => format!("problem {says}"),
            (says, _) => format!("note {says}"),
        };
        out += &format!("new-tab-says {}\n", says.trim_end());
        let ready = !self.waits() && self.start().is_ok();
        out += &format!("button new-tab-start {}{}\n", page.start, if ready { "" } else { " off" });
        out
    }
}

/// The two halves of a control that chooses one of two.
fn segments(r: Rect) -> [Rect; 2] {
    let half = r.width / 2;
    [Rect { width: half, ..r }, Rect { x: r.x + half, width: r.width - half, ..r }]
}

fn draw_segments(p: &mut Paint<'_, '_>, theme: &Theme, [chat, terminal]: [Rect; 2], chosen: bool, hover: Option<bool>, focused: bool) {
    let c = &theme.chrome;
    let whole = Rect { width: terminal.x + terminal.width - chat.x, ..chat };
    if focused {
        card::ring(p, whole, 7., theme);
    }
    p.fill(whole, 7., c.tile);
    for (r, chat, name) in [(chat, true, "Chat"), (terminal, false, "Terminal")] {
        let inner = p.inset(r, 2., 2.);
        let holds = chat == chosen;
        if holds {
            p.fill(inner, 5.5, tint(c.chosen, 255));
        } else if hover == Some(chat) {
            p.fill(inner, 5.5, c.hover);
        }
        let ink: Rgb = if holds { c.label } else { c.secondary };
        p.text(r, name, Style::Note, Align::Center, ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::Window;

    fn profile(id: &str, title: &str, model: &str, effort: &str) -> Profile {
        let (agent, name) = id.split_once('@').map_or((id, ""), |(agent, _)| (agent, title.rsplit(" · ").next().unwrap()));
        Profile { id: id.into(), agent: Agent::offered(agent).unwrap(), title: title.into(), name: name.into(), arguments: String::new(), home: String::new(), model: model.into(), effort: effort.into() }
    }

    fn offers() -> Offers {
        let profiles = vec![
            profile("claude", "Claude Code", "claude-fable-5-2", "high"),
            profile("claude@work", "Claude Code · Work", "claude-opus-5-5", ""),
            profile("codex", "Codex", "", ""),
            profile("agy", "Antigravity", "", ""),
            profile("pi", "Pi", "", ""),
        ];
        Offers { profiles: Some(profiles), agents: vec![], chats: vec!["claude".into(), "codex".into()], resume: true, browser: true }
    }

    #[test]
    fn a_computers_profiles_are_read_from_its_answer_and_one_that_is_not_whole_is_left_out() {
        let body = r#"{"version":1,"profiles":[{"id":"claude","agent":"claude","title":"Claude Code","name":"","program":"","home":"","arguments":"--chrome","environment":[],"model":"claude-fable-5-2","effort":"high"},{"id":"agy@x","agent":"agy","title":"Antigravity · X","name":"X","model":"flash","effort":"low"},{"id":"nobody","agent":"nobody","title":"Nobody"},{"id":"codex","title":"Codex"},{"id":"bad","agent":"codex","title":"Bad\u001b[2J"}],"profileProblems":[]}"#;
        let told = profiles(&crate::json::parse(body).unwrap()).unwrap();
        assert_eq!(told.len(), 2);
        assert_eq!(told[0], Profile { id: "claude".into(), agent: Agent::Claude, title: "Claude Code".into(), name: String::new(), arguments: "--chrome".into(), home: String::new(), model: "claude-fable-5-2".into(), effort: "high".into() });
        assert_eq!((told[1].agent, told[1].name.as_str(), told[1].model.as_str()), (Agent::Antigravity, "X", "flash"));
        // A computer of before profiles says nothing of them; one with none
        // installed says so.
        assert_eq!(profiles(&crate::json::parse(r#"{"version":1,"workspaces":[]}"#).unwrap()), None);
        assert_eq!(profiles(&crate::json::parse(r#"{"profiles":[]}"#).unwrap()), Some(vec![]));
    }

    #[test]
    fn the_rows_are_the_profiles_in_their_order_then_what_else_a_tab_can_be() {
        let mut offers = offers();
        assert_eq!(offers.rows(), [Row::Profile(0), Row::Profile(1), Row::Profile(2), Row::Profile(3), Row::Profile(4), Row::Terminal, Row::Resume, Row::Browser]);
        // A computer of before profiles: its agents, and no conversations.
        (offers.profiles, offers.agents, offers.resume, offers.browser) = (None, vec![Agent::Codex], false, false);
        assert_eq!(offers.rows(), [Row::Agent(Agent::Codex), Row::Terminal]);
        assert_eq!(offers.name(Row::Agent(Agent::Codex)), "Codex");
    }

    #[test]
    fn typing_narrows_by_a_word_of_the_title_or_the_id_and_chooses_what_it_begins() {
        let offers = offers();
        let names = |typed: &str| offers.found(typed).into_iter().map(|row| offers.name(row).to_owned()).collect::<Vec<_>>();
        assert_eq!(names("co"), ["Claude Code", "Claude Code · Work", "Codex", "Resume a Conversation…"]);
        let found = offers.found("co");
        assert_eq!(offers.name(found[offers.best(&found, "co")]), "Codex");
        assert_eq!(names("work"), ["Claude Code · Work"]);
        assert_eq!(names("claude@"), ["Claude Code · Work"]);
        assert_eq!(names("TER"), ["Terminal"]);
        assert_eq!(names("brow"), ["Browser"]);
        assert_eq!(names(""), offers.rows().into_iter().map(|row| offers.name(row).to_owned()).collect::<Vec<_>>());
        assert!(names("zz").is_empty());
        let found = offers.found("cl");
        assert_eq!(offers.name(found[offers.best(&found, "cl")]), "Claude Code", "the first that it begins");
        let found = offers.found("wo");
        assert_eq!(offers.name(found[offers.best(&found, "wo")]), "Claude Code · Work", "the first when none begins so");
    }

    fn usage(windows: &[(Kind, &str, f32, Option<u64>)]) -> Usage {
        Usage { plan: "Max".into(), windows: windows.iter().map(|&(kind, scope, used, resets)| Window { kind, scope: scope.into(), used, resets, binds: false }).collect() }
    }

    #[test]
    fn what_a_plan_has_left_reads_at_the_rows_end_by_the_window_shown() {
        // Thursday 2026-12-17 12:00 UTC, in a zone three hours east.
        let (now, east) = (1_797_508_800, 3 * 3600);
        let friday = now + 30 * 3600;
        let week = usage(&[(Kind::Week, "", 76., Some(friday)), (Kind::Week, "Fable", 86., Some(friday)), (Kind::FiveHours, "", 3., None)]);
        let end = |show: Option<usize>| row_end(&Told::Left(week.clone(), show), now, east);
        assert_eq!(end(Some(0)), Some(("Week 24% left · resets Fri 21:00".into(), Tone::Warning)));
        assert_eq!(end(Some(1)), Some(("Fable week 14% left · resets Fri 21:00".into(), Tone::Warning)));
        assert_eq!(end(Some(2)), Some(("5 hours 97% left".into(), Tone::Plain)));
        assert_eq!(end(None), None);
        let up = usage(&[(Kind::Week, "", 100., Some(now + 5 * 86_400))]);
        assert_eq!(row_end(&Told::Left(up, Some(0)), now, east), Some(("Week used up · resets Tue 15:00".into(), Tone::Error)));
        assert_eq!(row_end(&Told::Problem(Problem::SignedOut), now, east), Some(("signed out".into(), Tone::Dim)));
        assert_eq!(row_end(&Told::Problem(Problem::Unsupported), now, east), None);
        // The options name every window in the same words, the one shown
        // first; when those with little left start anew together is said once.
        assert_eq!(head_words(&Told::Left(week.clone(), Some(1)), now, east), "Fable week 14% left · Week 24% left · resets Fri 21:00 · 5 hours 97% left");
        assert_eq!(head_words(&Told::Left(week, Some(2)), now, east), "5 hours 97% left · Week 24% left · Fable week 14% left · resets Fri 21:00");
        let up = usage(&[(Kind::Month, "GPT-6", 100., None), (Kind::Other, "", 10., None)]);
        assert_eq!(head_words(&Told::Left(up, None), now, east), "GPT-6 month used up · Limit 90% left");
    }

    #[test]
    fn each_window_reads_in_its_own_tone_and_says_when_it_starts_anew_after_itself_or_once_for_all() {
        // Thursday 2026-12-17 12:00 UTC, in a zone three hours east.
        let (now, east) = (1_797_508_800, 3 * 3600);
        let (friday, evening) = (now + 30 * 3600, now + 6 * 3600);
        let read = |windows: &[(Kind, &str, f32, Option<u64>)]| reading(&usage(windows), None, now, east);
        let part = |words: &str, tone| (words.to_owned(), tone);
        // None low: nothing says when it starts anew.
        assert_eq!(read(&[(Kind::Week, "", 40., Some(friday)), (Kind::FiveHours, "", 3., Some(evening))]), [part("Week 60% left", Tone::Plain), part("5 hours 97% left", Tone::Plain)]);
        // One low: it says so right after itself, in its tone.
        assert_eq!(read(&[(Kind::Week, "", 40., Some(friday)), (Kind::Week, "Fable", 86., Some(friday))]), [part("Week 60% left", Tone::Plain), part("Fable week 14% left · resets Fri 21:00", Tone::Warning)]);
        // Two low that start anew at the same moment: once, after both.
        assert_eq!(
            read(&[(Kind::Week, "", 76., Some(friday)), (Kind::Week, "Fable", 86., Some(friday)), (Kind::FiveHours, "", 3., None)]),
            [part("Week 24% left", Tone::Warning), part("Fable week 14% left", Tone::Warning), part("resets Fri 21:00", Tone::Warning), part("5 hours 97% left", Tone::Plain)]
        );
        // Two low that start anew at different moments: each after itself.
        assert_eq!(
            read(&[(Kind::FiveHours, "", 90., Some(evening)), (Kind::Week, "", 100., Some(friday))]),
            [part("5 hours 10% left · resets 21:00", Tone::Warning), part("Week used up · resets Fri 21:00", Tone::Error)]
        );
        // The same moment, but a window with more left between them: each.
        assert_eq!(
            read(&[(Kind::Week, "", 76., Some(friday)), (Kind::FiveHours, "", 3., Some(evening)), (Kind::Week, "Fable", 100., Some(friday))]),
            [part("Week 24% left · resets Fri 21:00", Tone::Warning), part("5 hours 97% left", Tone::Plain), part("Fable week used up · resets Fri 21:00", Tone::Error)]
        );
        let up = read(&[(Kind::Week, "", 100., Some(friday)), (Kind::Week, "Fable", 90., Some(friday))]);
        assert_eq!(up.last(), Some(&part("resets Fri 21:00", Tone::Error)));
    }

    #[test]
    fn an_answer_about_a_plan_is_read_with_the_window_to_show() {
        let answer = r#"{"read":1797508800,"plan":"Max","windows":[{"kind":"week","scope":"","used":76,"resets":1797627600,"binds":true},{"kind":"week","scope":"Fable","used":86,"resets":1797627600,"binds":false}],"show":1}"#;
        let Some(Told::Left(usage, show)) = told(answer) else { panic!("{answer}") };
        assert_eq!((usage.windows.len(), show), (2, Some(1)));
        // A window that is not there is none to show.
        assert!(matches!(told(&answer.replace(r#""show":1"#, r#""show":7"#)), Some(Told::Left(_, None))));
        assert_eq!(told(r#"{"read":1,"problem":"signed out"}"#), Some(Told::Problem(Problem::SignedOut)));
        assert_eq!(told("This Moonship does not know that."), None);
    }

    #[test]
    fn a_row_says_what_its_profile_starts_with_as_the_models_list_calls_it() {
        let models = [Model { id: "claude-fable-5-2".into(), label: "Fable 5.2".into(), efforts: vec!["low".into(), "high".into()], default: String::new() }];
        assert_eq!(starts_with("claude-fable-5-2", "high", Some(&models)), "Fable 5.2 · High");
        assert_eq!(starts_with("claude-fable-5-2", "xhigh", None), "claude-fable-5-2 · XHigh");
        assert_eq!(starts_with("", "", Some(&models)), "");
        assert_eq!(starts_with("", "low", None), "Low");
    }

    #[test]
    fn a_start_says_the_model_and_effort_only_where_they_are_not_the_profiles_and_its_arguments_after_dashes() {
        let [own, work] = [profile("claude", "Claude Code", "claude-fable-5-2", "high"), profile("claude@work", "Claude Code · Work", "", "")];
        assert_eq!(start_words(&own, true, "claude-fable-5-2", "high", ""), ["chat:claude"]);
        // Default where the profile names a model: the start says so.
        assert_eq!(start_words(&own, false, "", "", ""), ["agent:claude", "--model", ""]);
        assert_eq!(start_words(&own, false, "", "low", ""), ["agent:claude", "--model", "", "--effort", "low"]);
        assert_eq!(start_words(&own, true, "", "low", ""), ["chat:claude", "--model", ""]);
        assert_eq!(start_words(&work, false, "", "", ""), ["agent:claude@work"]);
        // A chat is named by the agent's chat name, a profile's name after it.
        let [agy, fast] = [profile("agy", "Antigravity", "", ""), profile("agy@fast", "Antigravity · Fast", "", "")];
        assert_eq!(start_words(&agy, true, "flash", "low", ""), ["chat:antigravity", "--model", "flash", "--effort", "low"]);
        assert_eq!(start_words(&fast, true, "", "", ""), ["chat:antigravity@fast"]);
        assert_eq!(start_words(&fast, false, "", "", ""), ["agent:agy@fast"]);
        assert_eq!(start_words(&own, false, "claude-fable-5-2", "high", " "), ["agent:claude"]);
        assert_eq!(start_words(&own, false, "claude-fable-5-2", "low", ""), ["agent:claude", "--model", "claude-fable-5-2", "--effort", "low"]);
        // An effort of none is the model alone.
        assert_eq!(start_words(&own, false, "claude-fable-5-2", "", ""), ["agent:claude", "--model", "claude-fable-5-2"]);
        // The arguments go as typed, ~ and quotes too: the computer that
        // runs the agent splits them.
        assert_eq!(start_words(&work, false, "claude-haiku-5-5", "high", " --add-dir '~/my shared' "), ["agent:claude@work", "--model", "claude-haiku-5-5", "--effort", "high", "--arguments", "--add-dir '~/my shared'"]);
        // Arguments kept for good are the only change before a start.
        let set = |key: &str, value: &str| vec!["set".to_owned(), "claude".into(), key.into(), value.into()];
        assert_eq!(changes_first(&own, None), Vec::<Vec<String>>::new());
        let chrome = Profile { arguments: "--chrome".into(), ..own.clone() };
        assert_eq!(changes_first(&chrome, Some(" --add-dir ../x ")), [set("arguments", "--chrome --add-dir ../x")]);
        assert_eq!(changes_first(&own, Some("--verbose")), [set("arguments", "--verbose")]);
    }
}

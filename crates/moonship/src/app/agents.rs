//! The Agents card: the profiles of each computer that is connected, what
//! each plan has left, which version of its agent each runs, and the small
//! forms that change them. Every change goes to the profile's own computer
//! as `Request::Profiles`, this one's too, and the card draws from its
//! answer; an update is the window's, in a Terminal on that computer.
use super::{
    card::{self, Paint, tint},
    connection::Connection,
    glyphs::Style,
    icons::Icon,
    new_tab::{self, Profile, Told, Tone},
    picker,
    projects::{array, number, text},
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::{TextField, visible},
    theme::Theme,
};
use crate::agents::Agent;
use crate::usage::Problem;
use crate::versions::Told as Version;
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, Waker, modifiers};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// A computer's part of the card.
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
    /// It tells the versions of its agents: none before 0.26 does, and
    /// none is asked.
    pub versions: bool,
    /// What the Terminals named for an update that run there are called
    /// after "Update ": "Codex and Pi".
    pub updating: Vec<String>,
    asking: Option<mpsc::Receiver<Answer>>,
}

impl Section {
    pub fn new(computer: String, title: String, connection: Connection, profiles: Option<Vec<Profile>>) -> Self {
        Section { computer, title, connection, profiles, problems: vec![], file: String::new(), versions: false, updating: vec![], asking: None }
    }

    /// Takes what the computer told of its profiles.
    fn told(&mut self, body: &str) -> Option<String> {
        let root = crate::json::parse(body)?;
        self.profiles = Some(new_tab::profiles(&root)?);
        self.versions = root.get(crate::profiles::VERSIONS).is_some_and(|flag| matches!(flag.kind, crate::json::Kind::Bool) && &body[flag.start..flag.end] == "true");
        self.problems = problems(body, &root);
        if !self.connection.remote() {
            self.file = text(&root, "file").unwrap_or_default();
        }
        text(&root, "added")
    }

    /// The agents installed there: those that have a profile of their own.
    fn installed(&self) -> Vec<Agent> {
        let mut agents: Vec<Agent> = self.profiles.iter().flatten().map(|profile| profile.agent).collect();
        agents.dedup();
        agents
    }

    /// Its computer, as a sentence names it: "this Mac", or its name.
    pub fn place(&self) -> String {
        match self.computer.as_str() {
            "local" if cfg!(target_os = "macos") => "this Mac".to_owned(),
            "local" => "this computer".to_owned(),
            name => name.to_owned(),
        }
    }

    /// What stands where its rows would, where its computer told it has
    /// no agent: then there is nothing to add a profile for.
    fn no_agent(&self) -> Option<String> {
        self.profiles.as_ref().filter(|profiles| profiles.is_empty()).map(|_| format!("No agent was found on {}.", self.place()))
    }

    /// The ids of its profiles.
    pub fn ids(&self) -> Vec<String> {
        self.profiles.iter().flatten().map(|profile| profile.id.clone()).collect()
    }

    /// Whether the agent of `profile` is being updated: a Terminal named for
    /// the update of it, or of a profile that runs the same program, runs
    /// there.
    fn being_updated(&self, profile: &Profile) -> bool {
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

    /// What the end of a profile's row shows.
    fn end(&self, profile: &Profile) -> End {
        if !self.versions {
            return End::Nothing;
        }
        end_of(self.connection.version(&profile.id).as_ref(), self.being_updated(profile))
    }

    /// The profiles whose agents Update All brings up to date there: each
    /// program that Moonship can update and that is not being updated,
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

    /// What Update All would bring there, each program by its first
    /// profile's title and its versions as its row says them: `Codex
    /// 0.178.0 → 0.179.0`.
    pub fn updates(&self) -> Vec<String> {
        let title = |id: &String| self.profiles.iter().flatten().find(|profile| profile.id == *id).map(|profile| profile.title.clone());
        self.updatable().iter().filter_map(|id| Some(format!("{} {}", title(id)?, end_of(self.connection.version(id).as_ref(), false).version()))).collect()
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
const UPDATE_ALL: &str = "Update All";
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
            End::Version(installed) | End::Updating(installed) => installed.clone(),
            End::Behind { installed, newest, .. } => format!("{installed} → {newest}"),
            End::Missing => MISSING.to_owned(),
        }
    }

    /// The same with what stands after it, for the card's seam.
    pub fn words(&self) -> String {
        match self {
            End::Updating(installed) if installed.is_empty() => UPDATING.to_owned(),
            End::Updating(installed) => format!("{installed} · {UPDATING}"),
            _ => self.version(),
        }
    }

    /// The face of the version's words: figures of one width.
    fn face(&self) -> Style {
        if matches!(self, End::Missing) { Style::Note } else { Style::Figure }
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

/// What a row says after its title: the plan, then every window in its
/// own tone, or that it is signed out; nothing where nothing was read.
pub fn row_parts(told: Option<&Told>, now: u64, offset: i64) -> Vec<(String, Tone)> {
    let mut parts = match told {
        Some(Told::Left(usage, _)) if !usage.plan.is_empty() => vec![(usage.plan.clone(), Tone::Plain)],
        _ => Vec::new(),
    };
    parts.extend(told.map(|told| new_tab::head_parts(told, now, offset)).unwrap_or_default());
    parts
}

/// The same as words alone.
pub fn row_words(told: Option<&Told>, now: u64, offset: i64) -> String {
    row_parts(told, now, offset).into_iter().map(|(words, _)| words).collect::<Vec<_>>().join(" · ")
}

/// A row's words, the dots between them, as they fit in `room` pixels:
/// where they do not, they end in "…" where the room does, each in its
/// tone; nothing where not even that fits.
fn fitted(parts: &[(String, Tone)], room: i32, scale: f64) -> Vec<(String, Tone)> {
    let mut all: Vec<(String, Tone)> = Vec::new();
    for (at, (words, tone)) in parts.iter().enumerate() {
        if at > 0 {
            all.push((" · ".into(), Tone::Plain));
        }
        all.push((words.clone(), *tone));
    }
    let wide = |text: &str| (Style::Note.wide(text) * scale).ceil() as i32;
    let whole: String = all.iter().map(|(words, _)| words.as_str()).collect();
    if wide(&whole) <= room {
        return all;
    }
    let room = room - wide("…");
    if room < 0 {
        return Vec::new();
    }
    // The longest beginning that fits before the "…", without the space or
    // the dot it would end in.
    let mut cut: Vec<(String, Tone)> = Vec::new();
    let mut shown = String::new();
    'parts: for (words, tone) in &all {
        let mut part = String::new();
        for c in words.chars() {
            shown.push(c);
            if wide(&shown) > room {
                if !part.is_empty() {
                    cut.push((part, *tone));
                }
                break 'parts;
            }
            part.push(c);
        }
        cut.push((part, *tone));
    }
    while let Some((part, _)) = cut.last_mut() {
        let kept = part.trim_end_matches([' ', '·']).len();
        part.truncate(kept);
        if !part.is_empty() {
            break;
        }
        cut.pop();
    }
    match cut.last_mut() {
        Some((part, _)) => part.push('…'),
        None => cut.push(("…".into(), Tone::Plain)),
    }
    cut
}

/// The face of what is typed in a form: fixed-width for arguments and a
/// path alone.
fn face(change: Option<Change>) -> Style {
    if matches!(change, Some(Change::Arguments | Change::Login)) { Style::Code } else { Style::Body }
}

const FILE: &str = "Open Profiles File";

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

/// What a ⋯ of a row offers, by what it changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Rename,
    Arguments,
    Login,
    SignIn,
    Remove,
}

impl Change {
    pub fn label(self) -> &'static str {
        match self {
            Change::Rename => "Rename…",
            Change::Arguments => "Arguments…",
            Change::Login => "Its Own Login…",
            Change::SignIn => "Open to Sign In",
            Change::Remove => "Remove…",
        }
    }

    /// Those a profile has: an agent's own has neither a name to change nor
    /// a Remove; a login of its own only Claude Code and Codex have.
    pub fn of(profile: &Profile) -> Vec<Change> {
        let own = !profile.id.contains('@');
        [Change::Rename, Change::Arguments, Change::Login, Change::SignIn, Change::Remove]
            .into_iter()
            .filter(|change| match change {
                Change::Rename | Change::Remove => !own,
                Change::Login => has_login(profile.agent),
                _ => true,
            })
            .collect()
    }
}

/// A small form in the card's place: a line of text, Save, Esc back.
pub struct Form {
    /// None to add a profile.
    pub change: Option<Change>,
    pub section: usize,
    pub id: String,
    pub agent: Agent,
    pub field: TextField,
    /// A login of its own.
    pub own: bool,
    focus: Spot,
    pub problem: Option<String>,
    sending: Option<mpsc::Receiver<Answer>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Spot {
    Refresh,
    Row(usize, String),
    SignIn(usize, String),
    Update(usize, String),
    Copy(usize, String),
    More(usize, String),
    Add(usize),
    UpdateAll(usize),
    File,
    Field,
    Check,
    Agent,
    Save,
    Back,
}

pub enum Outcome {
    Stay,
    Close,
    /// The ⋯ of a row, under it.
    More(usize, String, Rect),
    /// The agents that can be added there, under their chip.
    Agents(Rect),
    SignIn(usize, Profile),
    Open(String),
    Refresh,
}

pub struct Agents {
    pub sections: Vec<Section>,
    pub form: Option<Form>,
    focus: Option<Spot>,
    hover: Option<Spot>,
    top: f64,
    /// The Copy Command pressed last, and when.
    copied: Option<(Spot, Instant)>,
    /// An Update or Update All pressed, which waits for the versions of
    /// its profiles read anew: who is at work is told as it is now.
    pressing: Option<Pressing>,
    /// When the versions of the agents being updated are asked again next.
    look: Option<Instant>,
}

/// An Update or Update All that waits: its button, the section, the
/// profiles, and when it was pressed.
struct Pressing {
    spot: Spot,
    section: usize,
    ids: Vec<String>,
    at: Instant,
}

/// Sizes, in points.
const WIDE: f64 = 760.;
const PAD: f64 = 22.;
const HEAD: f64 = 56.;
const SECTION: f64 = 30.;
const ROW: f64 = 36.;
const LINE: f64 = 20.;
const FOOT: f64 = 40.;
const TITLE: f64 = 200.;
/// A row of two lines: the first, then the second under it, which has the
/// plan's words and the version where the first has too little room for
/// them; and a foot whose buttons take two.
const FIRST: f64 = 32.;
const SECOND: f64 = 30.;
const TWO: f64 = 66.;
const FOOT_LINE: f64 = 34.;
/// The least room the plan's words are left beside the title before a row
/// takes its second line.
const WORDS: f64 = 80.;
const EARLIER: &str = "An earlier Moonship: update it to set up agents there";

struct Layout {
    card: Rect,
    title: Rect,
    list: Rect,
    spots: Vec<(Spot, Rect)>,
    /// Each section's heading, its rows, and the lines under them.
    headings: Vec<(usize, Rect)>,
    rows: Vec<Row>,
    lines: Vec<(usize, String, Rect)>,
    full: i32,
}

/// Where the parts of a row lie, and what they show.
struct Row {
    at: usize,
    n: usize,
    rect: Rect,
    title: Rect,
    /// The plan's words, cut to their room with "…" where they do not fit.
    plan: Rect,
    words: Vec<(String, Tone)>,
    end: End,
    version: Rect,
    /// Where "Updating…" stands, in the place of a button.
    updating: Option<Rect>,
}

impl Layout {
    fn at(&self, x: f64, y: f64) -> Option<Spot> {
        let inside = |spot: &Spot| matches!(spot, Spot::Refresh | Spot::Field | Spot::Check | Spot::Agent | Spot::Save | Spot::Back) || self.list.contains(x, y);
        self.spots.iter().rev().find(|(spot, r)| r.contains(x, y) && inside(spot)).map(|(spot, _)| spot.clone())
    }

    fn rect(&self, spot: &Spot) -> Option<Rect> {
        self.spots.iter().find(|(s, _)| s == spot).map(|(_, r)| *r)
    }
}

fn wide(style: Style, text: &str, scale: f64) -> i32 {
    (style.wide(text) * scale).ceil() as i32
}

impl Agents {
    pub fn open(sections: Vec<Section>, waker: &Waker) -> Self {
        let mut card = Agents { sections, form: None, focus: None, hover: None, top: 0., copied: None, pressing: None, look: None };
        card.ask(waker, false);
        card
    }

    /// Asks each computer for its profiles as they are now, each plan what
    /// it has left, and the version of each profile's agent where the
    /// computer can tell it: anew, with `fresh`, else as read lately.
    pub fn ask(&mut self, waker: &Waker, fresh: bool) {
        for section in &mut self.sections {
            if section.profiles.is_none() {
                continue;
            }
            let ids = section.ids();
            section.connection.ask_usage(&ids, waker, fresh);
            if section.versions {
                section.connection.ask_versions(&ids, waker, fresh);
            }
            if section.asking.is_none() {
                section.asking = Some(send(section.connection.clone(), vec![vec![]], false, waker.clone()));
            }
        }
    }

    /// Asks anew, as read lately, the versions on the computer of
    /// section `at`: an update ended there.
    pub fn ask_versions(&mut self, at: usize, waker: &Waker) {
        if let Some(section) = self.sections.get(at).filter(|section| section.versions) {
            section.connection.ask_versions(&section.ids(), waker, false);
        }
    }

    /// The Update or Update All pressed, once the versions of its profiles
    /// were read anew, or after `PRESS_WAITS` with those read last: its
    /// section and profiles.
    pub fn pressed(&mut self) -> Option<(usize, Vec<String>)> {
        let pressing = self.pressing.as_ref()?;
        let connection = &self.sections.get(pressing.section)?.connection;
        let read = pressing.ids.iter().all(|id| connection.version_read_since(id, pressing.at));
        if !read && pressing.at.elapsed() < PRESS_WAITS {
            return None;
        }
        self.pressing.take().map(|pressing| (pressing.section, pressing.ids))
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
        // The first time, the card was just asked.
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

    /// Takes what came; whether anything did.
    pub fn poll(&mut self, waker: &Waker) -> bool {
        let mut came = false;
        if self.copied.as_ref().is_some_and(|(_, at)| at.elapsed() >= COPIED_FOR) {
            self.copied = None;
            came = true;
        }
        for section in &mut self.sections {
            let Some(answer) = section.asking.as_ref().and_then(|rx| rx.try_recv().ok()) else { continue };
            section.asking = None;
            came = true;
            if let Some(body) = answer.body {
                section.told(&body);
                // Those it lists that were not asked yet, now that it said
                // whether it can tell.
                if section.versions {
                    let unread: Vec<String> = section.ids().into_iter().filter(|id| section.connection.version(id).is_none() && !section.connection.asking_version(id)).collect();
                    section.connection.ask_versions(&unread, waker, false);
                }
            }
        }
        let Some(form) = &mut self.form else { return came };
        let Some(answer) = form.sending.as_ref().and_then(|rx| rx.try_recv().ok()) else { return came };
        form.sending = None;
        let section = &mut self.sections[form.section];
        if let Some(body) = &answer.body {
            section.told(body);
            let ids = section.ids();
            section.connection.ask_usage(&ids, waker, false);
            if section.versions {
                section.connection.ask_versions(&ids, waker, false);
            }
        }
        match (answer.refused, answer.added) {
            (None, _) => self.form = None,
            // Added, but not given its own login: the form is that of its
            // login now, and Save asks that again.
            (Some(why), Some(added)) if form.change.is_none() => {
                let field = TextField::new(home_for(&added), false);
                *form = Form { change: Some(Change::Login), section: form.section, id: added, agent: form.agent, field, own: true, focus: Spot::Field, problem: Some(why), sending: None };
            }
            // What it refuses stands under the field, in its words.
            (Some(why), _) => form.problem = Some(why),
        }
        true
    }

    pub fn profile(&self, section: usize, id: &str) -> Option<&Profile> {
        self.sections.get(section)?.profiles.as_ref()?.iter().find(|profile| profile.id == id)
    }

    /// The form of a change a ⋯ offered; Open to Sign In is the window's.
    pub fn begin(&mut self, section: usize, id: &str, change: Change) {
        let Some(profile) = self.profile(section, id).cloned() else { return };
        let value = match change {
            Change::Rename => profile.name.clone(),
            Change::Arguments => profile.arguments.clone(),
            Change::Login if profile.home.is_empty() => home_for(&profile.id),
            Change::Login => profile.home.clone(),
            Change::SignIn | Change::Remove => String::new(),
        };
        let focus = if change == Change::Login { Spot::Check } else { Spot::Field };
        self.form = Some(Form { change: Some(change), section, id: profile.id.clone(), agent: profile.agent, field: TextField::new(value, true), own: !profile.home.is_empty(), focus, problem: None, sending: None });
    }

    /// The form that adds a profile on a computer.
    pub fn add(&mut self, section: usize) {
        let Some(agent) = self.sections.get(section).and_then(|s| s.installed().first().copied()) else { return };
        self.form = Some(Form { change: None, section, id: String::new(), agent, field: TextField::default(), own: has_login(agent), focus: Spot::Field, problem: None, sending: None });
    }

    /// The agents a profile can be added for, on the form's computer.
    pub fn installed(&self) -> Vec<Agent> {
        self.form.as_ref().and_then(|form| self.sections.get(form.section)).map(Section::installed).unwrap_or_default()
    }

    pub fn choose_agent(&mut self, agent: Agent) {
        if let Some(form) = &mut self.form {
            form.agent = agent;
            form.own = has_login(agent);
            form.problem = None;
        }
    }

    pub fn select_all(&mut self) {
        if let Some(form) = &mut self.form {
            form.field.select_all();
        }
    }

    /// What the form sends its computer, in the words of `moonship
    /// profiles`, as typed; an add's own login is asked after, of the id it
    /// was told.
    pub fn words(form: &Form) -> Result<Vec<Vec<String>>, String> {
        let set = |key: &str, value: &str| vec!["set".to_owned(), form.id.clone(), key.to_owned(), value.to_owned()];
        let value = form.field.value.trim();
        Ok(match form.change {
            Some(Change::Rename) if value.is_empty() => return Err("A profile needs a name, as Work.".into()),
            Some(Change::Rename) => vec![set("name", value)],
            Some(Change::Arguments) if crate::settings::words(value).is_none() => return Err("A quote is left open.".into()),
            Some(Change::Arguments) => vec![set("arguments", value)],
            Some(Change::Login) if form.own && value.is_empty() => return Err("Say where its own login is kept.".into()),
            Some(Change::Login) => vec![set("home", if form.own { value } else { "" })],
            Some(Change::Remove) => vec![vec!["remove".to_owned(), form.id.clone()]],
            Some(Change::SignIn) => vec![],
            None if value.is_empty() => return Err("A profile needs a name, as Work.".into()),
            None => vec![vec!["add".to_owned(), form.agent.name().to_owned(), value.to_owned()]],
        })
    }

    fn save(&mut self, waker: &Waker) {
        let Some(form) = &mut self.form else { return };
        if form.sending.is_some() {
            return;
        }
        // A folder is the home of one profile alone.
        let profiles = self.sections[form.section].profiles.as_deref().unwrap_or_default();
        let value = form.field.value.trim();
        let guess = format!("{}@{}", form.agent.name(), slug_of(value));
        let (home, id) = match form.change {
            Some(Change::Login) if form.own => (value.to_owned(), form.id.clone()),
            // The id it is likely given; another, where that is someone's.
            None if form.own && has_login(form.agent) && !profiles.iter().any(|profile| profile.id == guess) => (home_for(&guess), guess),
            _ => (String::new(), String::new()),
        };
        if let Some(owner) = home_of(profiles, &home, &id) {
            form.problem = Some(taken(&home, owner));
            return;
        }
        match Self::words(form) {
            Err(why) => form.problem = Some(why),
            Ok(words) => {
                form.problem = None;
                let connection = self.sections[form.section].connection.clone();
                let home = form.change.is_none() && form.own && has_login(form.agent);
                form.sending = Some(send(connection, words, home, waker.clone()));
            }
        }
    }

    fn lay_out(&self, size: (usize, usize), scale: f64) -> Layout {
        let px = |n: f64| (n * scale).round() as i32;
        let margin = px(12.);
        let width = px(WIDE).min(size.0 as i32 - 2 * margin).max(0);
        let mut spots = vec![];
        let (mut headings, mut rows, mut lines) = (vec![], vec![], vec![]);
        let card_x = (size.0 as i32 - width) / 2;
        // Where it would reach under the window's own buttons, which end 84
        // points in around a line 26 points down, it begins below them.
        let least = if cfg!(target_os = "macos") && card_x < px(84.) { px(44.) } else { px(8.) };
        let most = size.1 as i32 - least - px(8.);
        let (x, inner) = (card_x + px(PAD), width - 2 * px(PAD));
        let end = x + inner;
        let clock = (new_tab::now(), new_tab::offset());
        // Every section's height, at its place under the head: a row's and
        // a foot's are known from the card's width alone.
        let mut full = 0;
        let content: i32 = match &self.form {
            Some(form) => px(form_height(form)),
            None => {
                let list = Rect { x: card_x + px(12.), y: 0, width: width - 2 * px(12.), height: 0 };
                for (at, section) in self.sections.iter().enumerate() {
                    full += px(SECTION);
                    full += match &section.profiles {
                        None => px(LINE),
                        Some(profiles) => {
                            let rows: i32 = (0..profiles.len()).map(|n| self.place_row(at, n, 0, (x, end), list, scale, clock).0.rect.height).sum();
                            let none = if section.no_agent().is_some() { px(LINE) } else { 0 };
                            rows + none + px(LINE) * section.problems.len() as i32 + self.foot(at, 0, (x, end), scale).1
                        }
                    };
                }
                full
            }
        };
        let height = (px(HEAD) + content + px(14.)).min(most);
        let card = Rect { x: card_x, y: px(84.).min((size.1 as i32 - height) / 3).max(least), width, height };
        let title = Rect { x, y: card.y + px(18.), width: inner, height: px(24.) };
        let list = Rect { x: card.x + px(12.), y: card.y + px(HEAD), width: card.width - 2 * px(12.), height: (height - px(HEAD) - px(14.)).max(0) };
        if let Some(form) = &self.form {
            self.form_spots(form, &mut spots, &mut lines, list, x, inner, scale);
            return Layout { card, title, list, spots, headings, rows, lines, full: 0 };
        }
        let esc = wide(Style::Message, "Esc", scale);
        let refresh = wide(Style::Tab, "Refresh", scale) + px(24.);
        spots.push((Spot::Refresh, Rect { x: x + inner - esc - px(14.) - refresh, y: title.y - px(2.), width: refresh, height: px(28.) }));
        let mut y = list.y - (self.top * scale).round() as i32;
        for (at, section) in self.sections.iter().enumerate() {
            headings.push((at, Rect { x, y, width: inner, height: px(SECTION) }));
            y += px(SECTION);
            let Some(profiles) = &section.profiles else {
                lines.push((at, EARLIER.to_owned(), Rect { x, y, width: inner, height: px(LINE) }));
                y += px(LINE);
                continue;
            };
            for n in 0..profiles.len() {
                let (row, mut at_row) = self.place_row(at, n, y, (x, end), list, scale, clock);
                y += row.rect.height;
                spots.append(&mut at_row);
                rows.push(row);
            }
            if let Some(none) = section.no_agent() {
                lines.push((at, none, Rect { x, y, width: inner, height: px(LINE) }));
                y += px(LINE);
            }
            for problem in &section.problems {
                lines.push((at, problem.clone(), Rect { x, y, width: inner, height: px(LINE) }));
                y += px(LINE);
            }
            let (mut foot, height) = self.foot(at, y, (x, end), scale);
            spots.append(&mut foot);
            y += height;
        }
        Layout { card, title, list, spots, headings, rows, lines, full }
    }

    /// Where the parts of row `n` of section `at` lie, from `y`, between
    /// `x` and `end`; and what can be pressed there. From the end, right
    /// to left: ⋯, Open to Sign In, what the version offers, the version;
    /// the plan's words have what is left after the title. Where that
    /// would leave them too little, the row takes a second line, under the
    /// title, for the words, the version and its button.
    #[allow(clippy::too_many_arguments)]
    fn place_row(&self, at: usize, n: usize, y: i32, (x, end): (i32, i32), list: Rect, scale: f64, (now, offset): (u64, i64)) -> (Row, Vec<(Spot, Rect)>) {
        let px = |v: f64| (v * scale).round() as i32;
        let section = &self.sections[at];
        let profile = &section.profiles.as_deref().unwrap_or_default()[n];
        let id = || profile.id.clone();
        let shown = section.end(profile);
        let parts = row_parts(section.connection.reading(&profile.id).as_ref(), now, offset);
        let button = |label: &str| wide(Style::Tab, label, scale) + px(20.);
        let sign_in = matches!(section.connection.reading(&profile.id), Some(Told::Problem(Problem::SignedOut))).then(|| button(Change::SignIn.label()));
        let act = match &shown {
            End::Behind { act: Some(Act::Update), .. } => Some((Some(Spot::Update(at, id())), button(UPDATE))),
            End::Behind { act: Some(Act::Copy), .. } => Some((Some(Spot::Copy(at, id())), button(COPY))),
            End::Updating(_) => Some((None, wide(Style::Note, UPDATING, scale))),
            _ => None,
        };
        let version = match shown.version() {
            words if words.is_empty() => 0,
            words => wide(shown.face(), &words, scale),
        };
        // Right to left from `right` on a line from `top`, `high`: Open to
        // Sign In where `sign` says, what the version offers, the version;
        // and where the words before them have to end.
        let line = |right: i32, top: i32, high: i32, sign: bool| {
            let mut cursor = right;
            let mut put = |w: i32, h: i32, gap: i32| {
                let r = Rect { x: cursor - w, y: top + (high - h) / 2, width: w, height: h };
                cursor = r.x - gap;
                r
            };
            let sign_in = sign_in.filter(|_| sign).map(|w| put(w, px(26.), px(8.)));
            let act = act.as_ref().map(|(spot, w)| (spot.clone(), put(*w, if spot.is_some() { px(26.) } else { high }, px(10.))));
            let version = (version > 0).then(|| put(version, high, px(12.)));
            (sign_in, act, version, cursor)
        };
        let title_x = x + px(26.);
        let more_at = |top: i32, high: i32| Rect { x: end - px(28.), y: top + (high - px(28.)) / 2, width: px(28.), height: px(28.) };
        let one = line(end - px(36.), y, px(ROW), true);
        let room = one.3 - (x + px(TITLE));
        let two = (!parts.is_empty() || version > 0 || sign_in.is_some()) && room < px(WORDS);
        let (rect, more, title, (sign_in, act, version_at, words_end), words_from) = if two {
            let more = more_at(y, px(FIRST));
            // Open to Sign In stays by the title, which gives way to it.
            let sign_in = sign_in.map(|w| Rect { x: more.x - px(8.) - w, y: y + (px(FIRST) - px(26.)) / 2, width: w, height: px(26.) });
            let title_end = sign_in.map_or(more.x - px(8.), |r| r.x - px(8.));
            let second = line(end, y + px(FIRST), px(SECOND), false);
            let title = Rect { x: title_x, y, width: (title_end - title_x).clamp(0, px(TITLE - 30.)), height: px(FIRST) };
            (Rect { x: list.x, y, width: list.width, height: px(TWO) }, more, title, (sign_in, second.1, second.2, second.3), title_x)
        } else {
            let more = more_at(y, px(ROW));
            let title = Rect { x: title_x, y, width: px(TITLE - 30.).min((one.3 - title_x).max(0)), height: px(ROW) };
            (Rect { x: list.x, y, width: list.width, height: px(ROW) }, more, title, one, x + px(TITLE))
        };
        let (top, high) = if two { (y + px(FIRST), px(SECOND)) } else { (y, px(ROW)) };
        let plan = Rect { x: words_from, y: top, width: (words_end - words_from).max(0), height: high };
        let mut spots = vec![(Spot::Row(at, id()), rect), (Spot::More(at, id()), more)];
        if let Some(r) = sign_in {
            spots.push((Spot::SignIn(at, id()), r));
        }
        let mut updating = None;
        match act {
            Some((Some(spot), r)) => spots.push((spot, r)),
            Some((None, r)) => updating = Some(r),
            None => {}
        }
        let words = fitted(&parts, plan.width, scale);
        let version = version_at.unwrap_or(Rect { x: plan.x + plan.width, width: 0, ..plan });
        (Row { at, n, rect, title, plan, words, end: shown, version, updating }, spots)
    }

    /// The buttons at the foot of section `at`, from `y`, and its height:
    /// Add a Profile…, then Update All where two or more of its programs
    /// can be brought up to date; Open Profiles File at the end, on a line
    /// of its own where there is no room beside them.
    fn foot(&self, at: usize, y: i32, (x, end): (i32, i32), scale: f64) -> (Vec<(Spot, Rect)>, i32) {
        let px = |v: f64| (v * scale).round() as i32;
        let section = &self.sections[at];
        let mut spots = Vec::new();
        let (top, mut taken) = (y + px(6.), x);
        // A profile is added for an agent found there: none, no button.
        if section.no_agent().is_none() {
            let add = Rect { x, y: top, width: wide(Style::Tab, "Add a Profile…", scale) + px(24.), height: px(28.) };
            spots.push((Spot::Add(at), add));
            taken = add.x + add.width;
        }
        if section.updatable().len() > 1 {
            let all = Rect { x: taken + px(8.), y: top, width: wide(Style::Tab, UPDATE_ALL, scale) + px(24.), height: px(28.) };
            taken = all.x + all.width;
            spots.push((Spot::UpdateAll(at), all));
        }
        if spots.is_empty() && section.file.is_empty() {
            return (spots, 0);
        }
        let mut height = px(FOOT);
        if !section.file.is_empty() {
            let open = wide(Style::Tab, FILE, scale) + px(24.);
            let mut file = Rect { x: end - open, y: top, width: open, height: px(28.) };
            if file.x < taken + px(8.) {
                file.y += px(FOOT_LINE);
                height += px(FOOT_LINE);
            }
            spots.push((Spot::File, file));
        }
        (spots, height)
    }

    #[allow(clippy::too_many_arguments)]
    fn form_spots(&self, form: &Form, spots: &mut Vec<(Spot, Rect)>, lines: &mut Vec<(usize, String, Rect)>, list: Rect, x: i32, inner: i32, scale: f64) {
        let px = |n: f64| (n * scale).round() as i32;
        let mut y = list.y + px(4.);
        if form.change.is_none() {
            let chip = wide(Style::Tab, form.agent.title(), scale) + px(44.);
            spots.push((Spot::Agent, Rect { x, y, width: chip, height: px(30.) }));
            y += px(40.);
        }
        if form.change == Some(Change::Remove) {
            lines.push((form.section, "Its lines go from the profiles file. A folder of its own login stays.".into(), Rect { x, y, width: inner, height: px(LINE) }));
            y += px(30.);
        }
        if form.change.is_none() {
            // Its name, what its computer refused of it, then its own login
            // with what that does right under it.
            spots.push((Spot::Field, Rect { x, y, width: inner, height: px(34.) }));
            y += px(40.);
            if let Some(problem) = &form.problem {
                lines.push((form.section, problem.clone(), Rect { x, y: y - px(2.), width: inner, height: px(36.) }));
                y += px(40.);
            }
            if has_login(form.agent) {
                spots.push((Spot::Check, Rect { x, y, width: wide(Style::Note, "Its own login", scale) + px(30.), height: px(26.) }));
                y += px(28.);
            }
            let (says, _) = self.form_note(form);
            let indent = if has_login(form.agent) { px(28.) } else { 0 };
            lines.push((form.section, says, Rect { x: x + indent, y, width: inner - indent, height: px(36.) }));
            y += px(44.);
        } else {
            if form.change == Some(Change::Login) {
                spots.push((Spot::Check, Rect { x, y, width: wide(Style::Note, "A login of its own", scale) + px(30.), height: px(26.) }));
                y += px(34.);
            }
            if matches!(form.change, Some(Change::Rename | Change::Arguments | Change::Login)) {
                spots.push((Spot::Field, Rect { x, y, width: inner, height: px(34.) }));
                y += px(40.);
            }
            // What is said under the field: two lines.
            lines.push((form.section, self.form_says(form).0, Rect { x, y, width: inner, height: px(36.) }));
            y += px(40.);
        }
        let save = wide(Style::Heading, form_save(form), scale) + px(36.);
        let back = wide(Style::Tab, "Cancel", scale) + px(28.);
        spots.push((Spot::Save, Rect { x: x + inner - save, y, width: save, height: px(30.) }));
        spots.push((Spot::Back, Rect { x: x + inner - save - px(8.) - back, y, width: back, height: px(30.) }));
    }

    pub fn input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        view.request_frame();
        let waker = view.waker();
        let layout = self.lay_out(size, scale);
        if self.form.is_some() {
            return self.form_input(view, event, &layout, &waker, scale);
        }
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing => {
                let rows: Vec<Spot> = layout.spots.iter().filter(|(spot, _)| matches!(spot, Spot::Row(..))).map(|(spot, _)| spot.clone()).collect();
                let at = self.focus.as_ref().and_then(|focus| rows.iter().position(|row| row == focus));
                match key.code {
                    0x35 => return Outcome::Close,
                    0x7e if !rows.is_empty() => self.focus = Some(rows[at.map_or(rows.len() - 1, |at| at.saturating_sub(1))].clone()),
                    0x7d if !rows.is_empty() => self.focus = Some(rows[at.map_or(0, |at| (at + 1).min(rows.len() - 1))].clone()),
                    // Return or → show what can be done to the row.
                    0x24 | 0x4c | 0x7c => {
                        if let Some(Spot::Row(section, id)) = &self.focus
                            && let Some(r) = layout.rect(&Spot::More(*section, id.clone()))
                        {
                            return Outcome::More(*section, id.clone(), r);
                        }
                    }
                    _ => {}
                }
            }
            Event::Scroll(scroll) => {
                let by = if scroll.precise { scroll.dy / scale } else { scroll.dy * ROW };
                let room = f64::from((layout.full - layout.list.height).max(0)) / scale;
                self.top = (self.top - by).clamp(0., room);
                self.hover = None;
            }
            Event::Left => self.hover = None,
            Event::Mouse(mouse) => {
                let spot = layout.at(mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        let pressable = matches!(spot, Some(Spot::Refresh | Spot::SignIn(..) | Spot::Update(..) | Spot::Copy(..) | Spot::More(..) | Spot::Add(_) | Spot::UpdateAll(_) | Spot::File));
                        window::set_pointer(if pressable { Pointer::Link } else { Pointer::Arrow });
                        self.hover = spot;
                    }
                    MouseKind::Down if !layout.card.contains(mouse.x, mouse.y) => return Outcome::Close,
                    MouseKind::Down => match spot {
                        Some(Spot::Refresh) => return Outcome::Refresh,
                        Some(Spot::SignIn(section, id)) => {
                            if let Some(profile) = self.profile(section, &id) {
                                return Outcome::SignIn(section, profile.clone());
                            }
                        }
                        // Who is at work is read anew first; pressed again
                        // meanwhile, it does nothing more.
                        Some(spot @ (Spot::Update(..) | Spot::UpdateAll(_))) if self.pressing.is_none() => {
                            let (section, ids) = match &spot {
                                Spot::Update(section, id) => (*section, vec![id.clone()]),
                                Spot::UpdateAll(section) => (*section, self.sections[*section].updatable()),
                                _ => return Outcome::Stay,
                            };
                            if !ids.is_empty() {
                                let at = Instant::now();
                                self.sections[section].connection.ask_versions(&ids, &waker, false);
                                self.pressing = Some(Pressing { spot, section, ids, at });
                                waker.wake_after(PRESS_WAITS + Duration::from_millis(5));
                            }
                        }
                        Some(spot @ Spot::Copy(..)) => {
                            let Spot::Copy(section, id) = &spot else { return Outcome::Stay };
                            let command = self.sections[*section].connection.version(id).map(|told| told.command).unwrap_or_default();
                            if !command.is_empty() && view.set_pasteboard_text(&command).is_ok() {
                                self.copied = Some((spot, Instant::now()));
                                view.waker().wake_after(COPIED_FOR + Duration::from_millis(5));
                            }
                        }
                        Some(Spot::More(section, id)) => {
                            let r = layout.rect(&Spot::More(section, id.clone())).unwrap_or_default();
                            self.focus = Some(Spot::Row(section, id.clone()));
                            return Outcome::More(section, id, r);
                        }
                        Some(Spot::Add(section)) => self.add(section),
                        Some(Spot::File) => {
                            if let Some(section) = self.sections.iter().find(|section| !section.file.is_empty()) {
                                return Outcome::Open(section.file.clone());
                            }
                        }
                        Some(row @ Spot::Row(..)) => self.focus = Some(row),
                        _ => {}
                    },
                    _ => {}
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    fn form_input(&mut self, view: View, event: &Event, layout: &Layout, waker: &Waker, scale: f64) -> Outcome {
        let Some(form) = &mut self.form else { return Outcome::Stay };
        let typing = layout.rect(&Spot::Field).is_some() && (form.change != Some(Change::Login) || form.own);
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing => {
                let held = key.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
                match (key.code, held) {
                    (0x35, _) => self.form = None,
                    (0x24 | 0x4c, 0) => self.save(waker),
                    // Tab goes between the check and the field.
                    (0x30, _) if layout.rect(&Spot::Check).is_some() && typing => form.focus = if form.focus == Spot::Field { Spot::Check } else { Spot::Field },
                    _ if form.focus == Spot::Field && typing && form.field.edit_key(view, key) => form.problem = None,
                    _ => {}
                }
            }
            Event::Text(words) | Event::Paste(words) if form.focus == Spot::Check && words == " " => form.own = !form.own,
            Event::Text(words) | Event::Paste(words) if typing => {
                form.focus = Spot::Field;
                form.field.clear_composing();
                if form.field.insert(words, matches!(event, Event::Paste(_))) {
                    form.problem = None;
                }
            }
            Event::Marked { text, selected } if typing => {
                form.focus = Spot::Field;
                form.field.composing.clone_from(text);
                form.field.composing_cursor = *selected;
            }
            Event::Copy => {
                if let Some(words) = form.field.selected_text() {
                    let _ = view.set_pasteboard_text(words);
                }
            }
            Event::Left => self.hover = None,
            Event::Mouse(mouse) => {
                let spot = layout.at(mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        window::set_pointer(match spot {
                            Some(Spot::Field) if typing => Pointer::Text,
                            Some(Spot::Check | Spot::Agent | Spot::Save | Spot::Back) => Pointer::Link,
                            _ => Pointer::Arrow,
                        });
                        self.hover = spot;
                    }
                    MouseKind::Down if !layout.card.contains(mouse.x, mouse.y) => self.form = None,
                    MouseKind::Down => match spot {
                        Some(Spot::Save) => self.save(waker),
                        Some(Spot::Back) => self.form = None,
                        Some(Spot::Check) => {
                            form.own = !form.own;
                            form.focus = Spot::Check;
                        }
                        Some(Spot::Agent) => return Outcome::Agents(layout.rect(&Spot::Agent).unwrap_or_default()),
                        Some(Spot::Field) if typing => {
                            form.focus = Spot::Field;
                            let r = layout.rect(&Spot::Field).unwrap_or_default();
                            let pad = (10. * scale).round() as i32;
                            let field = Rect { x: r.x + pad, width: r.width - 2 * pad, ..r };
                            form.field.locate_in(face(form.change), mouse.x, field, scale, mouse.modifiers & modifiers::SHIFT != 0, mouse.clicks);
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    pub fn draw(&self, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Rect {
        let layout = self.lay_out(size, scale);
        picker::behind(size, theme, marks);
        card::frame(layout.card, scale, theme, marks);
        let c = &theme.chrome;
        let mut p = Paint { marks, scale };
        let mut caret = Rect::default();
        let lit = |spot: &Spot| self.hover.as_ref() == Some(spot) || self.waits(spot);
        let button = |p: &mut Paint<'_, '_>, r: Rect, label: &str, spot: &Spot, main: bool, off: bool| {
            if main {
                p.fill(r, 9., tint(c.label, if off { 0x50 } else if lit(spot) { 0xdd } else { 0xff }));
                p.text(r, label, Style::Heading, Align::Center, c.card);
            } else {
                p.fill(r, 9., tint(c.label, if lit(spot) { 0x20 } else { 0x12 }));
                p.text(r, label, Style::Tab, Align::Center, c.label);
            }
        };
        if let Some(form) = &self.form {
            p.text(layout.title, &visible(&self.form_title(form)), Style::Dialog, Align::Start, c.label);
            if let Some(r) = layout.rect(&Spot::Agent) {
                button(&mut p, r, "", &Spot::Agent, false, false);
                p.sized(Rect { x: r.x + p.px(10.), width: p.px(16.), ..r }, Icon::agent(form.agent.name()), 14., c.secondary);
                p.text(Rect { x: r.x + p.px(32.), width: r.width - p.px(40.), ..r }, form.agent.title(), Style::Tab, Align::Start, c.label);
            }
            if let Some(r) = layout.rect(&Spot::Check) {
                if form.focus == Spot::Check {
                    card::ring(&mut p, r, 7., theme);
                }
                let mark = Rect { x: r.x + p.px(4.), y: r.y + (r.height - p.px(16.)) / 2, width: p.px(16.), height: p.px(16.) };
                p.fill(mark, 4., if form.own { tint(theme.accent(), 0xff) } else { tint(c.label, 0x20) });
                if form.own {
                    p.text(mark, "✓", Style::Note, Align::Center, c.card);
                }
                let label = if form.change.is_none() { "Its own login" } else { "A login of its own" };
                p.text(Rect { x: mark.x + p.px(24.), width: r.width - p.px(28.), ..r }, label, Style::Note, Align::Start, c.label);
            }
            if let Some(r) = layout.rect(&Spot::Field) {
                let on = form.change != Some(Change::Login) || form.own;
                if form.focus == Spot::Field && on {
                    card::ring(&mut p, r, 8., theme);
                }
                p.fill(r, 8., tint(c.label, if on { 0x12 } else { 0x08 }));
                let field = Rect { x: r.x + p.px(10.), width: r.width - p.px(20.), ..r };
                let hint = match form.change {
                    Some(Change::Arguments) => "Added to its command, as in a shell",
                    Some(Change::Login) if !on => "Its usual home",
                    None => "Name, as Work",
                    _ => "",
                };
                if let Some(at) = form.field.paint_in(face(form.change), &mut p, theme, field, form.focus == Spot::Field && on, hint) {
                    caret = at;
                }
            }
            for (_, said, r) in &layout.lines {
                let warn = form.problem.as_ref() == Some(said);
                let (text, ink) = (said.as_str(), if warn { theme.status_label("error") } else { c.secondary });
                let rows = super::multiline::wrap(text, f64::from(r.width) / scale, |t| Style::Note.wide(t));
                for (n, range) in rows.into_iter().take(2).enumerate() {
                    p.text(Rect { y: r.y + n as i32 * p.px(17.), height: p.px(17.), ..*r }, &text[range], Style::Note, Align::Start, ink);
                }
            }
            if let Some(r) = layout.rect(&Spot::Back) {
                button(&mut p, r, "Cancel", &Spot::Back, false, false);
            }
            if let Some(r) = layout.rect(&Spot::Save) {
                button(&mut p, r, form_save(form), &Spot::Save, true, form.sending.is_some());
            }
            return caret;
        }
        p.text(layout.title, "Agents", Style::Dialog, Align::Start, c.label);
        p.text(layout.title, "Esc", Style::Message, Align::End, c.tertiary);
        if let Some(r) = layout.rect(&Spot::Refresh) {
            button(&mut p, r, "Refresh", &Spot::Refresh, false, false);
        }
        let edge = p.px(2.);
        let list = layout.list;
        p.marks.push(Mark::Clip(Some(Rect { x: list.x - edge, y: list.y - edge, width: list.width + 2 * edge, height: list.height + 2 * edge })));
        for &(at, r) in &layout.headings {
            p.text(r, &visible(&self.sections[at].title), Style::Section, Align::Start, c.secondary);
        }
        for row in &layout.rows {
            let (at, r) = (row.at, row.rect);
            let section = &self.sections[at];
            let Some(profile) = section.profiles.as_ref().and_then(|profiles| profiles.get(row.n)) else { continue };
            let spot = |make: fn(usize, String) -> Spot| make(at, profile.id.clone());
            let focused = self.focus.as_ref() == Some(&spot(Spot::Row));
            if focused {
                card::ring(&mut p, r, 9., theme);
            }
            if lit(&spot(Spot::Row)) || focused {
                p.fill(r, 9., if theme.is_dark() { c.hover } else { c.focus_on_card() });
            }
            let x = r.x + p.px(10.);
            p.sized(Rect { x, width: p.px(16.), ..row.title }, Icon::agent(profile.agent.name()), 14., c.secondary);
            p.text(row.title, &visible(&profile.title), Style::Tab, Align::Start, c.label);
            // The plan's words, cut to their room already.
            let mut at_x = row.plan.x;
            for (words, tone) in &row.words {
                let wide = wide(Style::Note, words, p.scale);
                p.text(Rect { x: at_x, width: (row.plan.x + row.plan.width - at_x).max(0), ..row.plan }, words, Style::Note, Align::Start, new_tab::ink(*tone, theme));
                at_x += wide;
            }
            // The version: in the first ink only where it is behind.
            let behind = matches!(row.end, End::Behind { .. });
            p.text(row.version, &row.end.version(), row.end.face(), Align::End, if behind { c.label } else { c.secondary });
            if let Some(u) = row.updating {
                p.text(u, UPDATING, Style::Note, Align::End, c.secondary);
            }
            if let Some(b) = layout.rect(&spot(Spot::SignIn)) {
                button(&mut p, b, Change::SignIn.label(), &spot(Spot::SignIn), false, false);
            }
            if let Some(b) = layout.rect(&spot(Spot::Update)) {
                button(&mut p, b, UPDATE, &spot(Spot::Update), false, false);
            }
            let copy = spot(Spot::Copy);
            if let Some(b) = layout.rect(&copy) {
                button(&mut p, b, if self.copied(&copy) { COPIED } else { COPY }, &copy, false, false);
            }
            let more = layout.rect(&spot(Spot::More)).unwrap_or(r);
            if lit(&spot(Spot::More)) {
                p.fill(more, 8., tint(c.label, 0x14));
            }
            p.text(more, "⋯", Style::Tab, Align::Center, c.secondary);
        }
        for (at, said, r) in &layout.lines {
            let section = &self.sections[*at];
            let ink = match () {
                _ if section.profiles.is_none() => c.tertiary,
                _ if section.no_agent().as_ref() == Some(said) => c.secondary,
                _ => theme.status_label("blocked"),
            };
            p.text(*r, said, Style::Note, Align::Start, ink);
        }
        for (spot, r) in &layout.spots {
            match spot {
                Spot::Add(_) => button(&mut p, *r, "Add a Profile…", spot, false, false),
                Spot::UpdateAll(_) => button(&mut p, *r, UPDATE_ALL, spot, false, false),
                Spot::File => {
                    if lit(spot) {
                        p.fill(*r, 9., tint(c.label, 0x14));
                    }
                    p.text(*r, FILE, Style::Tab, Align::Center, c.secondary);
                }
                _ => {}
            }
        }
        p.marks.push(Mark::Clip(None));
        caret
    }

    /// Whether `spot` is the Update or Update All that was pressed and
    /// waits.
    fn waits(&self, spot: &Spot) -> bool {
        self.pressing.as_ref().is_some_and(|pressing| pressing.spot == *spot)
    }

    /// Whether the Copy Command of `spot` was pressed a moment ago.
    fn copied(&self, spot: &Spot) -> bool {
        self.copied.as_ref().is_some_and(|(copied, at)| copied == spot && at.elapsed() < COPIED_FOR)
    }

    fn form_title(&self, form: &Form) -> String {
        let named = self.profile(form.section, &form.id).map(|profile| profile.title.clone()).unwrap_or_default();
        let on = &self.sections[form.section].title;
        match form.change {
            Some(Change::Rename) => format!("Rename {named}"),
            Some(Change::Arguments) => format!("Arguments of {named}"),
            Some(Change::Login) => format!("Login of {named}"),
            Some(Change::Remove) => format!("Remove {named}?"),
            Some(Change::SignIn) => named,
            None => format!("Add a Profile on {on}"),
        }
    }

    /// What is said under the field: what its computer refused, else what
    /// the form does.
    fn form_says(&self, form: &Form) -> (String, bool) {
        match &form.problem {
            Some(problem) => (problem.clone(), true),
            None => self.form_note(form),
        }
    }

    /// What the form does.
    fn form_note(&self, form: &Form) -> (String, bool) {
        let says = match form.change {
            Some(Change::Arguments) => "Added to the agent's command at each start of it.".to_owned(),
            Some(Change::Login) if form.own => "It signs in on its own there, apart from the agent's usual home.".to_owned(),
            Some(Change::Login) => "It uses the agent's usual home, and its sign-in.".to_owned(),
            None if form.own && has_login(form.agent) => format!("It signs in on its own, in {}. Open it to sign in.", home_for(&format!("{}@{}", form.agent.name(), slug_of(&form.field.value)))),
            None => "It shares the agent's usual home and sign-in.".to_owned(),
            _ => String::new(),
        };
        (says, false)
    }

    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        let layout = self.lay_out(size, scale);
        let mut out = String::new();
        if let Some(form) = &self.form {
            let kind = form.change.map_or("add", |change| match change {
                Change::Rename => "rename",
                Change::Arguments => "arguments",
                Change::Login => "login",
                Change::SignIn => "sign-in",
                Change::Remove => "remove",
            });
            out += &format!("agents form {kind} {} | {}\n", layout.card, self.form_title(form));
            if let Some(r) = layout.rect(&Spot::Agent) {
                out += &format!("agents-agent {r} | {}\n", form.agent.title());
            }
            if let Some(r) = layout.rect(&Spot::Check) {
                out += &format!("agents-check {r} {}\n", if form.own { "on" } else { "off" });
            }
            if let Some(r) = layout.rect(&Spot::Field) {
                let off = form.change == Some(Change::Login) && !form.own;
                out += &format!("agents-field {r}{}{} | {}\n", if form.focus == Spot::Field && !off { " focused" } else { "" }, if off { " off" } else { "" }, form.field.value);
            }
            let (says, warn) = self.form_says(form);
            out += &format!("agents-says {} {says}\n", if warn { "problem" } else { "note" });
            for spot in [Spot::Back, Spot::Save] {
                if let Some(r) = layout.rect(&spot) {
                    let name = if spot == Spot::Save { "save" } else { "back" };
                    out += &format!("button agents-{name} {r}{}\n", if spot == Spot::Save && form.sending.is_some() { " off" } else { "" });
                }
            }
            return out;
        }
        out += &format!("agents card {}\n", layout.card);
        let (now, offset) = (new_tab::now(), new_tab::offset());
        for &(at, r) in &layout.headings {
            let section = &self.sections[at];
            out += &format!("agents-section {} {r} | {}\n", section.computer, section.title);
        }
        for row in &layout.rows {
            let (at, r) = (row.at, row.rect);
            let section = &self.sections[at];
            let Some(profile) = section.profiles.as_ref().and_then(|profiles| profiles.get(row.n)) else { continue };
            let focused = if self.focus.as_ref() == Some(&Spot::Row(at, profile.id.clone())) { " focused" } else { "" };
            let name = format!("{}.{}", section.computer, profile.id);
            // What its version shows comes after its plan, where it shows any.
            let version = match row.end.words() {
                words if words.is_empty() => String::new(),
                words => format!(" | {words}"),
            };
            out += &format!("agents-row {name} {r}{focused} | {} | {}{version}\n", profile.title, row_words(section.connection.reading(&profile.id).as_ref(), now, offset));
            // Where its parts lie, and the plan's words as they fit.
            let words: String = row.words.iter().map(|(words, _)| words.as_str()).collect();
            out += &format!("agents-title {name} {}\nagents-plan {name} {} | {words}\n", row.title, row.plan);
            if row.end != End::Nothing {
                out += &format!("agents-version {name} {} | {}\n", row.version, row.end.version());
            }
            if let Some(u) = row.updating {
                out += &format!("agents-updating {name} {u}\n");
            }
        }
        for (at, said, _) in &layout.lines {
            let section = &self.sections[*at];
            let kind = match () {
                _ if section.profiles.is_none() => "earlier",
                _ if section.no_agent().as_ref() == Some(said) => "none",
                _ => "problem",
            };
            out += &format!("agents-{kind} {} | {said}\n", section.computer);
        }
        for (spot, r) in &layout.spots {
            let name = |at: &usize| &self.sections[*at].computer;
            match spot {
                Spot::Refresh => out += &format!("button agents-refresh {r}\n"),
                Spot::SignIn(at, id) => out += &format!("button agents-sign-in {}.{id} {r}\n", name(at)),
                Spot::Update(at, id) => out += &format!("button agents-update {}.{id} {r}{}\n", name(at), if self.waits(spot) { " pressed" } else { "" }),
                Spot::Copy(at, id) => out += &format!("button agents-copy {}.{id} {r}{}\n", name(at), if self.copied(spot) { " copied" } else { "" }),
                Spot::More(at, id) => out += &format!("button agents-more {}.{id} {r}\n", name(at)),
                Spot::Add(at) => out += &format!("button agents-add {} {r}\n", name(at)),
                Spot::UpdateAll(at) => out += &format!("button agents-update-all {} {r}{}\n", name(at), if self.waits(spot) { " pressed" } else { "" }),
                Spot::File => out += &format!("button agents-file {r}\n"),
                _ => {}
            }
        }
        out
    }
}

fn form_height(form: &Form) -> f64 {
    let mut height = 4. + 40. + 40.;
    if form.change.is_none() {
        height += 40. + 40. + 4. + if form.problem.is_some() { 40. } else { 0. } + if has_login(form.agent) { 28. } else { 0. };
        return height;
    }
    if form.change == Some(Change::Remove) {
        height += 30.;
    }
    if form.change == Some(Change::Login) {
        height += 34.;
    }
    if matches!(form.change, Some(Change::Rename | Change::Arguments | Change::Login)) {
        height += 40.;
    }
    height
}

fn form_save(form: &Form) -> &'static str {
    match form.change {
        Some(Change::Remove) => "Remove",
        None => "Add",
        _ => "Save",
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
    use crate::usage::{Kind, Usage, Window};

    fn profile(id: &str, agent: Agent, home: &str) -> Profile {
        Profile { id: id.into(), agent, title: agent.title().into(), name: String::new(), arguments: "--chrome".into(), home: home.into(), model: String::new(), effort: String::new() }
    }

    #[test]
    fn a_row_says_the_plan_and_every_window_or_that_it_is_signed_out() {
        let (now, east) = (1_765_800_000, 3 * 3600);
        let window = |kind, scope: &str, used, resets| Window { kind, scope: scope.into(), used, resets, binds: false };
        let usage = Usage { plan: "Max".into(), windows: vec![window(Kind::Week, "", 76., Some(now + 3600)), window(Kind::Week, "Fable", 86., Some(now + 3600))] };
        let words = row_words(Some(&Told::Left(usage.clone(), Some(1))), now, east);
        assert_eq!(words, format!("Max · Fable week 14% left · Week 24% left · resets {}", crate::usage::when(now + 3600, now, east)));
        assert_eq!(row_words(Some(&Told::Left(Usage { plan: String::new(), ..usage }, None)), now, east).split(" · ").next(), Some("Week 24% left"));
        let mut three = Usage { plan: "Max".into(), windows: vec![window(Kind::Week, "", 76., Some(now + 3600)), window(Kind::Week, "Fable", 86., Some(now + 3600))] };
        three.windows.push(window(Kind::FiveHours, "", 3., Some(now + 1800)));
        assert!(row_words(Some(&Told::Left(three, Some(1))), now, east).ends_with(" · 5 hours 97% left"));
        assert_eq!(row_words(Some(&Told::Problem(Problem::SignedOut)), now, east), "signed out");
        assert_eq!(row_words(None, now, east), "");
    }

    #[test]
    fn a_profile_offers_what_it_can_have_and_each_form_says_its_change_in_the_words_of_the_command() {
        let own = profile("claude", Agent::Claude, "");
        let work = profile("claude@work", Agent::Claude, "");
        let pi = profile("pi@x", Agent::Pi, "");
        assert_eq!(Change::of(&own), [Change::Arguments, Change::Login, Change::SignIn]);
        assert_eq!(Change::of(&work), [Change::Rename, Change::Arguments, Change::Login, Change::SignIn, Change::Remove]);
        assert_eq!(Change::of(&pi), [Change::Rename, Change::Arguments, Change::SignIn, Change::Remove]);
        assert_eq!(home_for("claude@work"), "~/.config/moonship/homes/claude-work");
        assert_eq!(home_for("codex@work"), "~/.config/moonship/homes/codex-work");
        let homed = |id: &str, home: &str| Profile { home: home.into(), ..profile(id, Agent::Claude, home) };
        let listed = [homed("claude@work", "~/.config/moonship/homes/claude-work/"), homed("claude@x", "")];
        assert_eq!(home_of(&listed, "~/.config/moonship/homes/claude-work", "claude@y").map(|p| p.id.as_str()), Some("claude@work"));
        assert!(home_of(&listed, "~/.config/moonship/homes/claude-work", "claude@work").is_none());
        assert!(home_of(&listed, "", "claude@y").is_none());
        let form = |change, value: &str, own| Form { change, section: 0, id: "claude@work".into(), agent: Agent::Claude, field: TextField::new(value.into(), false), own, focus: Spot::Field, problem: None, sending: None };
        let words = |change, value: &str, own| Agents::words(&form(change, value, own));
        let line = |words: &[&str]| vec![words.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>()];
        assert_eq!(words(Some(Change::Rename), " Office ", false), Ok(line(&["set", "claude@work", "name", "Office"])));
        assert!(words(Some(Change::Rename), " ", false).is_err());
        assert_eq!(words(Some(Change::Arguments), "--add-dir '~/x y'", false), Ok(line(&["set", "claude@work", "arguments", "--add-dir '~/x y'"])));
        assert_eq!(words(Some(Change::Arguments), "--add-dir 'x", false), Err("A quote is left open.".into()));
        assert_eq!(words(Some(Change::Login), "~/.config/moonship/homes/work", true), Ok(line(&["set", "claude@work", "home", "~/.config/moonship/homes/work"])));
        assert_eq!(words(Some(Change::Login), "~/kept", false), Ok(line(&["set", "claude@work", "home", ""])));
        assert_eq!(words(Some(Change::Remove), "", false), Ok(line(&["remove", "claude@work"])));
        assert_eq!(words(None, "İş", true), Ok(line(&["add", "claude", "İş"])));
        // What a person typed is sent as typed.
        assert_eq!(words(Some(Change::Arguments), "--append-system-prompt 'see {home}'", false), Ok(line(&["set", "claude@work", "arguments", "--append-system-prompt 'see {home}'"])));
        assert_eq!(words(None, "İş", false), Ok(line(&["add", "claude", "İş"])));
        assert!(words(None, "", true).is_err());
    }

    /// A version as a computer tells it.
    fn version(installed: &str, newest: &str, state: &str, program: &str, command: &str, runs: bool) -> Version {
        Version { installed: installed.into(), newest: newest.into(), state: state.into(), program: program.into(), command: command.into(), runs, busy: 0 }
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
    fn words_that_do_not_fit_end_in_an_ellipsis_in_their_tones() {
        let parts = vec![("Max".to_owned(), Tone::Plain), ("Week 24% left".to_owned(), Tone::Plain)];
        let whole = fitted(&parts, 10_000, 1.);
        assert_eq!(whole.iter().map(|(words, _)| words.as_str()).collect::<String>(), "Max · Week 24% left");
        let room = (Style::Note.wide("Max · Wee") + Style::Note.wide("…")).ceil() as i32;
        let cut: String = fitted(&parts, room, 1.).iter().map(|(words, _)| words.as_str()).collect();
        assert!(cut.starts_with("Max · W") && cut.ends_with('…') && Style::Note.wide(&cut).ceil() as i32 <= room, "{cut}");
        // Never ending in the dot between them.
        let cut: String = fitted(&parts, (Style::Note.wide("Max · ") + Style::Note.wide("…")).ceil() as i32, 1.).iter().map(|(words, _)| words.as_str()).collect();
        assert_eq!(cut, "Max…");
        assert!(fitted(&parts, 1, 1.).is_empty());
    }

    #[test]
    fn a_computer_with_no_agent_says_so_where_its_rows_would_be_and_offers_none_to_add() {
        let section = Section::new("studio".into(), "studio".into(), Connection::default(), Some(vec![]));
        let card = Agents { sections: vec![section], form: None, focus: None, hover: None, top: 0., copied: None, pressing: None, look: None };
        let said = card.describe((1280, 800), 1.);
        assert!(said.contains("\nagents-none studio | No agent was found on studio.\n"), "{said}");
        assert!(!said.contains("button agents-add") && !said.contains("button agents-update-all"), "{said}");
        // One of before 0.25 keeps its own line.
        let earlier = Section::new("studio".into(), "studio".into(), Connection::default(), None);
        let card = Agents { sections: vec![earlier], form: None, focus: None, hover: None, top: 0., copied: None, pressing: None, look: None };
        let said = card.describe((1280, 800), 1.);
        assert!(said.contains(&format!("\nagents-earlier studio | {EARLIER}\n")) && !said.contains("agents-none"), "{said}");
    }

    #[test]
    fn nothing_in_a_row_or_a_foot_overlaps_in_any_window() {
        use crate::usage::{Kind, Usage, Window};
        let now = new_tab::now();
        let window = |kind, scope: &str, used| Window { kind, scope: scope.into(), used, resets: Some(now + 3600), binds: false };
        let usage = Usage { plan: "Max".into(), windows: vec![window(Kind::Week, "", 76.), window(Kind::Week, "Fable", 86.), window(Kind::FiveHours, "", 3.)] };
        let connection = Connection::default();
        let profiles = vec![
            profile("claude", Agent::Claude, ""),
            profile("claude@work", Agent::Claude, ""),
            profile("codex", Agent::Codex, ""),
            profile("codex@x", Agent::Codex, ""),
            profile("pi", Agent::Pi, ""),
            profile("opencode", Agent::OpenCode, ""),
            profile("agy", Agent::Antigravity, ""),
        ];
        connection.keep("claude", Some(Told::Left(usage.clone(), Some(1))), Some(version("2.1.352", "2.1.360", "behind", "/claude", "/claude update", true)));
        connection.keep("claude@work", Some(Told::Problem(Problem::SignedOut)), Some(version("2.1.352", "2.1.360", "behind", "/claude", "/claude update", true)));
        connection.keep("codex", Some(Told::Left(usage, None)), Some(version("0.177.0", "0.179.0", "behind", "/codex", "npm install -g @openai/codex@latest", false)));
        connection.keep("codex@x", Some(Told::Problem(Problem::SignedOut)), Some(version("0.178.0", "0.179.0", "behind", "/codex2", "/codex2 update", true)));
        connection.keep("pi", None, Some(version("", "", "missing", "", "", false)));
        connection.keep("opencode", None, Some(version("2.5.0", "2.5.1", "behind", "/opencode", "/brew upgrade opencode", true)));
        connection.keep("agy", None, Some(version("1.6.0", "1.6.0", "current", "/agy", "/agy update", true)));
        let mut section = Section::new("local".into(), "This Mac".into(), connection, Some(profiles));
        section.versions = true;
        section.file = "/h/.config/moonship/profiles".into();
        section.updating = vec!["OpenCode".into()];
        let card = Agents { sections: vec![section], form: None, focus: None, hover: None, top: 0., copied: None, pressing: None, look: None };
        // Two programs Moonship can update, OpenCode's being updated.
        assert_eq!(card.sections[0].updatable(), ["claude", "codex@x"]);
        for scale in [1., 2.] {
            for (width, height) in [(320., 2000.), (360., 2000.), (480., 2000.), (620., 2000.), (900., 2000.), (1280., 2000.), (2000., 2000.)] {
                let size = ((width * scale) as usize, (height * scale) as usize);
                let layout = card.lay_out(size, scale);
                let at = |spot: &Spot| layout.rect(spot);
                let within = |r: Rect| r.x >= layout.card.x && r.x + r.width <= layout.card.x + layout.card.width;
                let apart = |one: &Rect, other: &Rect| one.x + one.width <= other.x || other.x + other.width <= one.x || one.y + one.height <= other.y || other.y + other.height <= one.y;
                for row in &layout.rows {
                    let id = card.sections[0].profiles.as_ref().unwrap()[row.n].id.clone();
                    let spots = [Spot::SignIn(0, id.clone()), Spot::Update(0, id.clone()), Spot::Copy(0, id.clone()), Spot::More(0, id.clone())];
                    let parts: Vec<Rect> = [row.title, row.plan, row.version].into_iter().chain(row.updating).chain(spots.iter().filter_map(at)).filter(|r| r.width > 0).collect();
                    let said = format!("{width}×{height}@{scale} {id}: {}", card.describe(size, scale));
                    for (n, part) in parts.iter().enumerate() {
                        assert!(within(*part) && part.y >= row.rect.y && part.y + part.height <= row.rect.y + row.rect.height, "{said}");
                        assert!(parts[n + 1..].iter().all(|other| apart(part, other)), "{part:?} {said}");
                    }
                    // The version is whole, wherever it is behind.
                    if let End::Behind { .. } = row.end {
                        assert_eq!(row.version.width, wide(Style::Figure, &row.end.version(), scale), "{said}");
                    }
                }
                // Clear of the window's own buttons, and within the window.
                assert!(layout.card.y + layout.card.height <= size.1 as i32, "{width}@{scale}");
                if cfg!(target_os = "macos") && layout.card.x < (84. * scale) as i32 {
                    assert!(layout.card.y >= (40. * scale) as i32, "{width}@{scale}");
                }
                let foot: Vec<Rect> = [Spot::Add(0), Spot::UpdateAll(0), Spot::File].iter().filter_map(at).collect();
                assert_eq!(foot.len(), 3);
                for (n, part) in foot.iter().enumerate() {
                    assert!(within(*part) && foot[n + 1..].iter().all(|other| apart(part, other)), "{width}@{scale}: {}", card.describe(size, scale));
                }
            }
        }
    }

    #[test]
    fn a_computers_answer_gives_its_profiles_its_problems_and_its_file() {
        let body = r#"{"added":"claude@work","file":"/h/.config/moonship/profiles","profiles":[{"id":"claude","agent":"claude","title":"Claude Code","name":"","program":"","home":"","arguments":"","environment":[],"model":"","effort":""},{"id":"claude@work","agent":"claude","title":"Claude Code · Work","name":"Work","program":"","home":"~/w","arguments":"","environment":[],"model":"","effort":""}],"profileProblems":[{"line":4,"problem":"arguments has a quote left open"}]}"#;
        let mut section = Section::new("local".into(), "This Mac".into(), Connection::default(), None);
        assert_eq!(section.told(body).as_deref(), Some("claude@work"));
        assert_eq!(section.profiles.as_ref().map(|all| all.iter().map(|p| (p.id.as_str(), p.home.as_str())).collect::<Vec<_>>()), Some(vec![("claude", ""), ("claude@work", "~/w")]));
        assert_eq!(section.problems, ["Line 4: arguments has a quote left open"]);
        assert_eq!(section.file, "/h/.config/moonship/profiles");
        assert_eq!(section.installed(), [Agent::Claude]);
        assert_eq!(slug_of(" My Work "), "my-work");
    }
}

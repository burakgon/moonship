//! Updates, a section of Settings (ADR 0078): a group for each computer,
//! with its Moonship, its agents and what Moonship gives to them, how each
//! stands and what can be done about it, and the switch that has it bring
//! new versions by itself. What a computer does of itself needs nobody: only
//! what asks, did not go through or waits for a person has a button. The page
//! shows what the window knows and says what is pressed; the window does it.
use super::{
    agents::{self, Marked},
    card::Paint,
    glyphs::Style,
    icons::Icon,
    look::{self, Kind as Face, State as Now},
    marks, multiline, page,
    renderer::{Align, Mark},
    setting_up::{Reach, State as Stands, Told as SetUp},
    settings_screen::Place,
    sidebar::Rect,
    text_field::visible,
    theme::{Theme, scale},
    updater::Mode,
};
use crate::agents::Agent;
use crate::updates::{self, Entry, Kind, State, itself::Itself};
use crate::versions::Told;
use desktop::window::{self, Event, Key, KeyKind, MouseKind, Pointer, View, modifiers};
use std::fmt::Write as _;
use std::time::{Duration, Instant};

/// Sizes, in points: the column and the air over it, a computer's name and
/// what is under it, between two of them; a row with one line under its
/// name, that line, and a tile; a button; the least room words keep beside
/// the buttons before those go under them.
const COLUMN: f64 = 720.;
const TOP: f64 = 18.;
const CAPTION: f64 = 24.;
const UNDER_CAPTION: f64 = 4.;
const BETWEEN: f64 = 18.;
const ENTRY: f64 = 48.;
const LINE: f64 = 17.;
const TILE: f64 = 26.;
const PAD: f64 = 12.;
const BUTTON: f64 = 26.;
const BESIDE: f64 = 190.;
/// What a row says begins so far after its mark.
const SAYS: f64 = 13. + 6.;
/// The most lines of a reason.
const MOST: usize = 3;
/// How long a button that was pressed looks so before its computer told what
/// came of it.
pub const PRESSED: Duration = Duration::from_secs(4);

/// Moonship on a computer, or an agent there that some of its profiles run.
#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    pub kind: Kind,
    /// The profiles that run it, by the first of which it is asked for;
    /// Moonship has a word of its own.
    pub profiles: Vec<String>,
    pub title: String,
    pub agent: Option<Agent>,
    /// What is known of its version, and whether that is asked just now.
    pub told: Option<Told>,
    pub asking: bool,
    /// Its update, where its computer keeps one.
    pub entry: Option<Entry>,
    /// The version that lies on this computer already, which its window goes
    /// on as.
    pub lies: Option<String>,
}

impl Thing {
    pub fn id(&self) -> &str {
        self.profiles.first().map_or("", String::as_str)
    }

    /// Its update while that is still to be told: until it is over, and then
    /// what wants the person.
    fn going(&self) -> Option<&Entry> {
        self.entry.as_ref().filter(|entry| !entry.state.over() || entry.wants())
    }

    /// One that went through, whose version may still be read anew.
    fn came(&self) -> Option<&Entry> {
        self.entry.as_ref().filter(|entry| entry.state == State::Done)
    }

    fn behind(&self) -> Option<&Told> {
        self.told.as_ref().filter(|told| told.state == "behind" && self.lies.is_none() && self.came().is_none_or(|entry| entry.to != told.newest))
    }

    /// Whether a person can have it brought: it is behind, Moonship brings it
    /// there, and none is on its way.
    fn due(&self) -> bool {
        self.behind().is_some_and(Told::updatable) && self.entry.as_ref().is_none_or(|entry| entry.state.over())
    }

    /// `2.1.3 → 2.1.4`, or the one there is.
    fn versions(&self) -> String {
        match (self.going(), &self.told) {
            (Some(entry), _) if !entry.versions().is_empty() => entry.versions(),
            (_, Some(told)) if self.lies.is_some() || self.behind().is_some() => format!("{} → {}", told.installed, self.lies.as_ref().unwrap_or(&told.newest)),
            (_, told) => self.came().map(|entry| entry.to.clone()).filter(|to| !to.is_empty()).or_else(|| told.as_ref().map(|told| told.installed.clone())).unwrap_or_default(),
        }
    }
}

/// A computer, as its group shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Machine {
    /// "local", or its name; and as the Sidebar calls it.
    pub name: String,
    pub title: String,
    pub reach: Reach,
    /// Its Moonship first.
    pub things: Vec<Thing>,
    pub set_up: Option<SetUp>,
    /// What it does of itself: none from one that does nothing of itself.
    pub itself: Option<Itself>,
}

impl Machine {
    fn brings(&self, kind: Kind) -> bool {
        self.itself.is_some_and(|itself| (if kind == Kind::Moonship { itself.moonship } else { itself.agents }) == Mode::Download)
    }

    /// What a person can have brought there.
    fn due(&self) -> Vec<&Thing> {
        self.things.iter().filter(|thing| thing.due()).collect()
    }

    /// How many there are behind that a press brings and that do not come by
    /// themselves; and how many only their own command does.
    fn to_update(&self) -> (usize, usize) {
        let behind = |by_hand: bool| self.things.iter().filter(|thing| thing.going().is_none() && thing.behind().is_some_and(|told| told.updatable() != by_hand && (by_hand || !self.brings(thing.kind)))).count();
        (behind(false), behind(true))
    }

    /// How many ask something or did not go through.
    fn stuck(&self) -> usize {
        self.things.iter().filter(|thing| thing.entry.as_ref().is_some_and(Entry::wants)).count() + usize::from(matches!(self.reach, Reach::NotUpdated(_)))
    }

    fn goes(&self) -> usize {
        self.things.iter().filter(|thing| thing.entry.as_ref().is_some_and(|entry| !entry.state.over())).count() + usize::from(matches!(self.reach, Reach::Updates(_)))
    }

    /// How one of its rows stands, and the mark before that.
    fn says(&self, thing: &Thing, now: u64) -> (String, Option<Marked>) {
        match &self.reach {
            Reach::Updates(step) if thing.kind == Kind::Moonship => return (step.clone(), Some(Marked::Turns)),
            Reach::NotUpdated(why) if thing.kind == Kind::Moonship => return (why.clone(), Some(Marked::Failed)),
            _ => {}
        }
        if let Some(version) = &thing.lies {
            return (format!("{version} is installed. This window goes on as it once nobody uses it."), Some(Marked::Waits));
        }
        if let Some(entry) = thing.going() {
            return (entry.says(), Some(Marked::of(&entry.state)));
        }
        if let Some(told) = thing.behind() {
            // It is here, and the Core could not go on as it yet.
            if thing.kind == Kind::Moonship && !told.said.is_empty() {
                return (told.said.clone(), Some(Marked::Waits));
            }
            let says = match () {
                () if !told.runs => "A newer version is out. It is updated by the command that installed it.",
                () if self.brings(thing.kind) => "A newer version is out and installs by itself",
                () => "A newer version is out",
            };
            return (says.to_owned(), Some(Marked::Behind));
        }
        if let Some(entry) = thing.came() {
            let how = if entry.by_itself { "Updated by itself" } else { "Updated" };
            return (if entry.at > 0 { format!("{how}, {}", past(entry.at, now)) } else { how.to_owned() }, Some(Marked::Done));
        }
        let says = match thing.told.as_ref().map(|told| told.state.as_str()) {
            None if thing.asking => "Looking…",
            None => "Its version is not known",
            Some("current") => "Up to date",
            Some("missing") => "It was not found there",
            Some(_) if self.itself.is_some_and(|itself| (if thing.kind == Kind::Moonship { itself.moonship } else { itself.agents }) == Mode::Off) => "Nothing looks for a newer version",
            Some(_) => "Its newest version is not known",
        };
        (says.to_owned(), None)
    }

    /// What can be done about one of them, and whether that is asked for.
    fn deeds(&self, thing: &Thing) -> Vec<(Do, &'static str)> {
        match &self.reach {
            Reach::Updates(_) if thing.kind == Kind::Moonship => return Vec::new(),
            Reach::NotUpdated(_) if thing.kind == Kind::Moonship => return vec![(Do::Update, "Try Again")],
            _ => {}
        }
        if thing.lies.is_some() {
            return vec![(Do::Restart, "Restart")];
        }
        let command = thing.told.as_ref().is_some_and(|told| !told.command.is_empty());
        let Some(entry) = thing.going() else {
            return match thing.behind() {
                Some(told) if told.updatable() => vec![(Do::Update, "Update")],
                Some(_) if command => vec![(Do::Command, "Copy Command")],
                _ => Vec::new(),
            };
        };
        let output = entry.tells().then_some((Do::Output, "Show Output"));
        match &entry.state {
            State::Waits(_) => vec![(Do::Now, "Update Now"), (Do::Out, "Don’t Update")],
            State::Queued => vec![(Do::Out, "Don’t Update")],
            State::Runs | State::Done => Vec::new(),
            State::Asks(_) => vec![(Do::Answer, "Answer…")],
            State::Quiet(_) => vec![(Do::Answer, "Open Terminal")],
            State::Failed(why) if why.ends_with(updates::BY_HAND) && command => output.into_iter().chain([(Do::Command, "Copy Command")]).collect(),
            State::Failed(_) => output.into_iter().chain([(Do::Again, "Try Again")]).collect(),
            State::Cut(_) => vec![(Do::Again, "Try Again")],
        }
    }

    /// How what Moonship gives to its agents stands there, and what the
    /// button beside it says: none where its agents are not known.
    fn set_up(&self) -> Option<(String, Option<Marked>, &'static str)> {
        let told = self.set_up.as_ref().filter(|told| !told.rows.is_empty())?;
        let named = |which: &dyn Fn(&super::setting_up::Row) -> bool| {
            let mut titles: Vec<String> = Vec::new();
            for row in told.rows.iter().filter(|row| which(row)) {
                let name = row.id.split('@').next().unwrap_or(&row.id);
                let title = Agent::offered(name).map_or_else(|| name.to_owned(), |agent| agent.title().to_owned());
                if !titles.contains(&title) {
                    titles.push(title);
                }
            }
            crate::versions::and(&titles)
        };
        if let Some(row) = told.rows.iter().find(|row| row.state == Stands::Cannot) {
            return Some((format!("It could not be put there for {}. {}", named(&|row| row.state == Stands::Cannot), row.why), Some(Marked::Failed), "Set Up…"));
        }
        if told.rows.iter().all(|row| told.misses(row)) {
            return Some(("Your agents learn to ask each other, use the browser and run servers in tabs".into(), Some(Marked::Behind), "Set Up…"));
        }
        if told.rows.iter().any(|row| told.misses(row)) {
            return Some((format!("Not set up for {}", named(&|row| told.misses(row))), Some(Marked::Behind), "Set Up…"));
        }
        if told.rows.iter().any(|row| row.state == Stands::Changed) {
            return Some((format!("Something of it was changed for {}, and stays as it is", named(&|row| row.state == Stands::Changed)), None, "Show"));
        }
        if told.rows.iter().any(|row| row.state == Stands::Asks) {
            return Some((format!("{} asks once whether it may run Moonship’s hook", named(&|row| row.state == Stands::Asks)), Some(Marked::Asks), "Show"));
        }
        Some((format!("Set up for {}, and renewed with Moonship", named(&|_| true)), Some(Marked::Done), "Show"))
    }
}

/// When something was, as its row says it: `14:05`, `yesterday 14:05`, `3 days
/// ago`.
fn past(at: u64, now: u64) -> String {
    let day = |seconds: u64| (i64::try_from(seconds).unwrap_or(0) + crate::sys::utc_offset(at)).div_euclid(86_400);
    let clock = crate::plan_stop::clock(at)(at);
    match day(now) - day(at) {
        ..=0 => clock,
        1 => format!("yesterday {clock}"),
        days => format!("{days} days ago"),
    }
}

/// What is done about one of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    Update,
    /// This window begins anew as the version that lies here.
    Restart,
    /// Not waiting for the agents at work.
    Now,
    Out,
    /// Its Terminal comes to the front.
    Answer,
    Again,
    /// What it printed.
    Output,
    /// Its command, for the person to run.
    Command,
}

impl Do {
    /// As its computer is told it, and the seam names it.
    pub fn word(self) -> &'static str {
        match self {
            Do::Update => "update",
            Do::Restart => "restart",
            Do::Now => "now",
            Do::Out => "out",
            Do::Answer => "answer",
            Do::Again => "again",
            Do::Output => "output",
            Do::Command => "command",
        }
    }
}

/// What can be pressed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    Refresh,
    All,
    /// All there is on one computer.
    On(String),
    Thing(Do, String, String),
    SetUp(String),
    Itself(String),
}

impl Spot {
    /// As the seam names it, after `button updates-`.
    fn word(&self) -> String {
        match self {
            Spot::Refresh => "look".into(),
            Spot::All => "all".into(),
            Spot::On(name) => format!("on {name}"),
            Spot::Thing(what, name, id) => format!("{} {name}.{id}", what.word()),
            Spot::SetUp(name) => format!("set-up {name}"),
            Spot::Itself(name) => format!("itself {name}"),
        }
    }
}

/// What the window does after an event.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    Close,
    /// The versions are asked anew.
    Refresh,
    /// These are brought: on each computer what is behind there, by the first
    /// of its profiles.
    Start(Vec<(String, Vec<String>)>),
    Do(Do, String, String),
    /// The card that sets the agents of every computer up; or the page of the
    /// agents of one, where nothing is missing.
    SetUp,
    Agents(String),
    /// A computer brings new versions by itself from now on, or does not.
    Itself(String, bool),
}

#[derive(Clone, Debug)]
enum What {
    Thing(usize),
    SetUp,
    Itself,
    /// Something to be said in place of rows.
    Note(String),
}

struct Row {
    at: usize,
    what: What,
    r: Rect,
    /// Where its words begin and end.
    x: i32,
    end: i32,
    title: String,
    versions: String,
    says: Vec<String>,
    marked: Option<Marked>,
}

struct Layout {
    head: page::HeadLaid,
    view: Rect,
    /// How tall all of it is.
    full: i32,
    captions: Vec<(usize, Rect)>,
    boxes: Vec<Rect>,
    rows: Vec<Row>,
    buttons: Vec<(Spot, &'static str, Face, Rect)>,
    switches: Vec<(usize, Rect)>,
}

impl Layout {
    /// What can be pressed, from the first to the last.
    fn spots(&self) -> Vec<(Spot, Rect)> {
        let head = self.head.spots.parts.iter().filter_map(|(part, r)| {
            Some((
                match part {
                    page::Part::Plain(0) => Spot::Refresh,
                    page::Part::Main => Spot::All,
                    _ => return None,
                },
                *r,
            ))
        });
        head.chain(self.buttons.iter().map(|(spot, _, _, r)| (spot.clone(), *r))).collect()
    }

    fn at(&self, x: f64, y: f64) -> Option<Spot> {
        let seen = self.view.contains(x, y);
        self.spots().into_iter().find(|(spot, r)| (seen || matches!(spot, Spot::Refresh | Spot::All)) && r.contains(x, y)).map(|(spot, _)| spot)
    }

    fn room(&self) -> i32 {
        (self.full - self.view.height).max(0)
    }
}

fn wide(style: Style, text: &str, scale: f64) -> i32 {
    (style.wide(text) * scale).ceil() as i32
}

/// Words in at most `MOST` lines no wider than `room`, the last of them cut.
fn lines(words: &str, room: i32, scale: f64) -> Vec<String> {
    let broken = multiline::wrap(words, f64::from(room.max(1)), |text| Style::Message.wide(text) * scale);
    let mut lines: Vec<String> = broken.into_iter().map(|line| words[line].trim().to_owned()).collect();
    if lines.len() > MOST {
        let rest = lines.split_off(MOST - 1).join(" ");
        lines.push(page::cut(Style::Message, &rest, room, scale));
    }
    lines
}

/// What the switch of a computer says of what it does now.
fn itself_line(itself: Itself) -> &'static str {
    match (itself.moonship, itself.agents) {
        (Mode::Download, Mode::Download) => "New versions of Moonship and of your agents install by themselves, once no agent they could disturb is at work.",
        (Mode::Download, _) => "Only new versions of Moonship install by themselves.",
        (_, Mode::Download) => "Only new versions of your agents install by themselves.",
        (Mode::Off, Mode::Off) => "Nothing looks for new versions here.",
        _ => "You are told of new versions, and install them yourself.",
    }
}

fn on(itself: Itself) -> bool {
    itself.moonship == Mode::Download && itself.agents == Mode::Download
}

#[derive(Default)]
pub struct UpdatesPage {
    /// Where Settings shows it.
    pub inside: Option<Place>,
    machines: Vec<Machine>,
    top: f64,
    focus: Option<Spot>,
    hover: Option<Spot>,
    held: Option<Spot>,
    /// What was pressed and is not answered yet.
    pressed: Vec<(Spot, Instant)>,
    /// The Copy Command pressed last.
    copied: Option<(Spot, Instant)>,
    tip: Option<String>,
    /// Which step what turns is at.
    pub step: std::cell::Cell<u8>,
}

impl UpdatesPage {
    /// Takes the computers as the window has them now: whether that is news.
    pub fn take(&mut self, machines: Vec<Machine>) -> bool {
        let before = self.pressed.len();
        self.pressed.retain(|(_, at)| at.elapsed() < PRESSED);
        if self.machines == machines {
            return self.pressed.len() != before;
        }
        // What was pressed is answered by what its computer says of it.
        for now in &machines {
            let changed = self.machines.iter().find(|was| was.name == now.name).is_none_or(|was| was != now);
            if changed {
                self.pressed.retain(|(spot, _)| !matches!(spot, Spot::On(name) | Spot::Thing(_, name, _) | Spot::Itself(name) if *name == now.name));
            }
        }
        self.pressed.retain(|(spot, _)| *spot != Spot::All);
        self.machines = machines;
        true
    }

    pub fn machines(&self) -> &[Machine] {
        &self.machines
    }

    /// Whether something of it turns while it is looked at.
    pub fn turns(&self) -> bool {
        self.machines.iter().any(|of| matches!(of.reach, Reach::Updates(_)) || of.things.iter().any(|thing| thing.entry.as_ref().is_some_and(|entry| entry.state == State::Runs)))
    }

    /// The line at the head: what goes on, or what there is for a person.
    fn state(&self) -> String {
        let goes: usize = self.machines.iter().map(Machine::goes).sum();
        let (due, by_hand) = self.machines.iter().map(Machine::to_update).fold((0, 0), |(due, by_hand), (one, other)| (due + one, by_hand + other));
        let stuck: usize = self.machines.iter().map(Machine::stuck).sum();
        let known = |of: &Machine| of.things.iter().any(|thing| thing.told.is_some());
        match goes {
            1 => "1 update goes on".into(),
            2.. => format!("{goes} updates go on"),
            _ if stuck == 1 => "1 update needs you".into(),
            _ if stuck > 1 => format!("{stuck} updates need you"),
            _ if due > 0 => format!("{due} to update"),
            _ if !self.machines.iter().any(known) => "Looking…".into(),
            _ if self.machines.iter().any(|of| !of.due().is_empty()) => "New versions install by themselves".into(),
            _ if by_hand > 0 => format!("{by_hand} to update by hand"),
            _ => "Everything is up to date".into(),
        }
    }

    /// What is behind everywhere and can be brought.
    fn due(&self) -> Vec<(String, Vec<String>)> {
        self.machines.iter().map(|of| (of.name.clone(), of.due().iter().map(|thing| thing.id().to_owned()).collect::<Vec<_>>())).filter(|(_, ids)| !ids.is_empty()).collect()
    }

    fn waits(&self, spot: &Spot) -> bool {
        self.pressed.iter().any(|(pressed, _)| pressed == spot || *pressed == Spot::All && matches!(spot, Spot::On(_) | Spot::Thing(Do::Update, ..)) || matches!((pressed, spot), (Spot::On(all), Spot::Thing(Do::Update, name, _)) if all == name))
    }

    fn lay_out(&self, size: (usize, usize), scale_: f64) -> Layout {
        let px = |n: f64| (n * scale_).round() as i32;
        let area = self.inside.map_or(Rect { x: 0, y: 0, width: size.0 as i32, height: size.1 as i32 }, |place| place.area);
        let state = self.state();
        let head = self.with_head(&state, |head| page::head_at(self.inside.map_or(Rect { height: px(46.), ..area }, |place| place.head_rect(scale_)), head, scale_));
        let hair = px(1.).max(1);
        let top = area.y + self.inside.map_or(px(46.), |place| place.head) + hair;
        let view = Rect { y: top, height: (area.y + area.height - top).max(0), ..area };
        let column = (view.width - px(if view.width < px(480.) { 24. } else { 44. })).min(px(COLUMN)).max(0);
        let cx = view.x + (view.width - column) / 2;
        let from = view.y - px(self.top);
        let mut y = from + px(TOP);
        let mut laid = Layout { head, view, full: 0, captions: Vec::new(), boxes: Vec::new(), rows: Vec::new(), buttons: Vec::new(), switches: Vec::new() };
        let now = crate::core::seconds();
        let several = self.machines.len() > 1;
        for (at, of) in self.machines.iter().enumerate() {
            let caption = Rect { x: cx + px(2.), y, width: column - px(2.), height: px(CAPTION) };
            // All of one computer, where the head's button is of several.
            if several && of.due().len() > 1 {
                let w = look::button_wide("Update All", false, scale_);
                laid.buttons.push((Spot::On(of.name.clone()), "Update All", Face::Plain, Rect { x: cx + column - w, y: y + (caption.height - px(BUTTON)) / 2, width: w, height: px(BUTTON) }));
            }
            laid.captions.push((at, caption));
            y += caption.height + px(UNDER_CAPTION);
            let begins = y;
            for what in self.whats(of) {
                let row = self.lay_row(&mut laid, (at, of), what, Rect { x: cx, y, width: column, height: 0 }, now, scale_);
                y += row.r.height;
                laid.rows.push(row);
            }
            laid.boxes.push(Rect { x: cx, y: begins, width: column, height: y - begins });
            y += px(BETWEEN);
        }
        laid.full = y - from;
        laid
    }

    /// The rows of a computer, from the first to the last.
    fn whats(&self, of: &Machine) -> Vec<What> {
        if of.reach == Reach::Away {
            let goes = if of.things.iter().any(|thing| thing.entry.as_ref().is_some_and(|entry| !entry.state.over())) { "Not connected. Its updates go on there." } else { "Not connected. It is brought up to date once it is back." };
            return vec![What::Note(goes.into())];
        }
        let mut whats: Vec<What> = (0..of.things.len()).map(What::Thing).collect();
        whats.extend(of.set_up().map(|_| What::SetUp));
        whats.extend(of.itself.map(|_| What::Itself));
        whats
    }

    fn lay_row(&self, laid: &mut Layout, (at, of): (usize, &Machine), what: What, r: Rect, now: u64, scale_: f64) -> Row {
        let px = |n: f64| (n * scale_).round() as i32;
        let right = r.x + r.width - px(PAD);
        let tiled = !matches!(what, What::Itself | What::Note(_));
        let x = r.x + px(PAD) + if tiled { px(TILE + 11.) } else { px(2.) };
        let (mut title, mut versions, mut marked) = (String::new(), String::new(), None);
        let mut buttons: Vec<(Spot, &'static str, Face)> = Vec::new();
        let mut switch = 0;
        let says = match &what {
            What::Thing(n) => {
                let thing = &of.things[*n];
                (title, versions) = (visible(&thing.title), thing.versions());
                let (says, mark) = of.says(thing, now);
                marked = mark;
                for (does, words) in of.deeds(thing) {
                    let spot = Spot::Thing(does, of.name.clone(), thing.id().to_owned());
                    let words = if self.copied.as_ref().is_some_and(|(copied, _)| *copied == spot) { "Copied" } else { words };
                    buttons.push((spot, words, if does == Do::Answer { Face::Primary } else { Face::Plain }));
                }
                says
            }
            What::SetUp => {
                let (says, mark, button) = of.set_up().unwrap_or((String::new(), None, "Show"));
                (title, marked) = ("Moonship in your agents".into(), mark);
                buttons.push((Spot::SetUp(of.name.clone()), button, Face::Plain));
                says
            }
            What::Itself => {
                title = "Update by itself".into();
                switch = px(scale::SWITCH.0);
                itself_line(of.itself.unwrap_or_default()).to_owned()
            }
            What::Note(words) => words.clone(),
        };
        let widths: Vec<i32> = buttons.iter().map(|(_, words, _)| look::button_wide(words, false, scale_)).collect();
        let beside = widths.iter().map(|w| w + px(6.)).sum::<i32>() + if switch > 0 { switch + px(6.) } else { 0 };
        let end = if beside > 0 { right - beside - px(6.) } else { right };
        // Where the words would have too little room, the buttons go under
        // them.
        let under = !buttons.is_empty() && end - x < px(BESIDE);
        let end = if under { right } else { end };
        let indent = if marked.is_some() { px(SAYS) } else { 0 };
        let says = lines(&says, (end - x - indent).max(1), scale_);
        let name = if title.is_empty() { 0 } else { px(18.) };
        let words = name + px(LINE) * says.len() as i32;
        let least = if title.is_empty() { px(40.) } else { px(ENTRY) };
        let mut height = (words + px(13.)).max(least);
        let mid = r.y + height.min(px(ENTRY)) / 2;
        if under {
            height += px(BUTTON) + px(2.);
        }
        let mut bx = if under { x } else { right - beside + px(6.) };
        for ((spot, words, face), w) in buttons.into_iter().zip(widths) {
            let by = if under { r.y + height - px(BUTTON) - px(9.) } else { mid - px(BUTTON) / 2 };
            laid.buttons.push((spot, words, face, Rect { x: bx, y: by, width: w, height: px(BUTTON) }));
            bx += w + px(6.);
        }
        if switch > 0 {
            let r = look::switch_at(right, mid, scale_);
            laid.switches.push((at, r));
            laid.buttons.push((Spot::Itself(of.name.clone()), "", Face::Quiet, Rect { x: r.x - px(4.), y: r.y - px(4.), width: r.width + px(8.), height: r.height + px(8.) }));
        }
        Row { at, what, r: Rect { height, ..r }, x, end, title, versions, says, marked }
    }

    /// The page's part of Settings' head, for `with`.
    fn with_head<T>(&self, state: &str, with: impl FnOnce(&page::Head<'_>) -> T) -> T {
        let buttons = [page::Button::icon(Icon::Refresh, "Look for New Versions")];
        let bits = [page::Bit::new(state)];
        let due: usize = self.due().iter().map(|(_, ids)| ids.len()).sum();
        let main = (due > 0).then(|| page::Main { off: self.waits(&Spot::All), ..page::Main::new("Update All") });
        with(&page::Head { state: &bits, plain: &buttons, main, ..page::Head::default() })
    }

    fn lit(&self) -> page::Lit {
        let part = |spot: &Option<Spot>| match spot {
            Some(Spot::Refresh) => Some(page::Part::Plain(0)),
            Some(Spot::All) => Some(page::Part::Main),
            _ => None,
        };
        page::Lit { hover: part(&self.hover), pressed: part(&self.held), keys: part(&self.focus) }
    }

    pub fn input(&mut self, view: View, event: &Event, size: (usize, usize), scale_: f64) -> Outcome {
        let layout = self.lay_out(size, scale_);
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => self.key(key, &layout, size, scale_),
            Event::Scroll(scroll) if layout.view.contains(scroll.x, scroll.y) => {
                let by = if scroll.precise { scroll.dy / scale_ } else { scroll.dy * ENTRY };
                self.scroll(-by, &layout, scale_);
                Outcome::Stay
            }
            Event::Left => {
                (self.hover, self.held) = (None, None);
                Outcome::Stay
            }
            Event::Mouse(mouse) => {
                let spot = layout.at(mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        window::set_pointer(if spot.is_some() { Pointer::Link } else { Pointer::Arrow });
                        let tip = page::tip_at(&layout.head.spots, mouse.x as i32, mouse.y as i32).or_else(|| spot.as_ref().and_then(|spot| self.tip_of(spot)));
                        if tip != self.tip {
                            view.tool_tip(tip.as_deref());
                            self.tip = tip;
                        }
                        self.hover = spot;
                        Outcome::Stay
                    }
                    MouseKind::Down if layout.head.unseen(mouse.x, mouse.y) => Outcome::Stay,
                    MouseKind::Down if mouse.button == 0 && !mouse.second() => {
                        self.focus = None;
                        self.held = spot;
                        Outcome::Stay
                    }
                    MouseKind::Up if mouse.button == 0 => match self.held.take().filter(|held| Some(held) == spot.as_ref()) {
                        Some(held) => self.press(held),
                        None => Outcome::Stay,
                    },
                    _ => Outcome::Stay,
                }
            }
            _ => Outcome::Stay,
        }
    }

    fn scroll(&mut self, by: f64, layout: &Layout, scale_: f64) {
        self.top = crate::between(self.top + by, 0., f64::from(layout.room()) / scale_);
    }

    fn key(&mut self, key: &Key, layout: &Layout, size: (usize, usize), scale_: f64) -> Outcome {
        self.held = None;
        match key.code {
            0x35 if !key.repeat => return Outcome::Close,
            // Tab and Shift-Tab, round what can be pressed.
            0x30 => {
                let order: Vec<Spot> = layout.spots().into_iter().map(|(spot, _)| spot).filter(|spot| !self.waits(spot)).collect();
                if order.is_empty() {
                    return Outcome::Stay;
                }
                let at = self.focus.as_ref().and_then(|focus| order.iter().position(|spot| spot == focus));
                let next = match (at, key.modifiers & modifiers::SHIFT != 0) {
                    (Some(at), false) => (at + 1) % order.len(),
                    (Some(at), true) => (at + order.len() - 1) % order.len(),
                    (None, false) => 0,
                    (None, true) => order.len() - 1,
                };
                self.focus = Some(order[next].clone());
                self.show_focus(size, scale_);
            }
            // Return, Enter and the space bar press what the keys are on.
            0x24 | 0x4c | 0x31 if !key.repeat => {
                if let Some(spot) = self.focus.clone() {
                    return self.press(spot);
                }
            }
            0x7e => self.scroll(-ENTRY, layout, scale_),
            0x7d => self.scroll(ENTRY, layout, scale_),
            0x74 => self.scroll(-f64::from(layout.view.height) / scale_ + ENTRY, layout, scale_),
            0x79 => self.scroll(f64::from(layout.view.height) / scale_ - ENTRY, layout, scale_),
            0x73 => self.top = 0.,
            0x77 => self.scroll(f64::from(layout.room()), layout, scale_),
            _ => {}
        }
        Outcome::Stay
    }

    /// Scrolls so that what the keys are on is in sight.
    fn show_focus(&mut self, size: (usize, usize), scale_: f64) {
        let layout = self.lay_out(size, scale_);
        let Some((_, r)) = layout.buttons.iter().map(|(spot, _, _, r)| (spot, r)).find(|(spot, _)| Some(*spot) == self.focus.as_ref()) else { return };
        let (pad, view) = ((14. * scale_) as i32, layout.view);
        let by = if r.y - pad < view.y { r.y - pad - view.y } else { (r.y + r.height + pad - view.y - view.height).max(0) };
        self.scroll(f64::from(by) / scale_, &layout, scale_);
    }

    /// Whether the switch of a computer stands on: as it was pressed, until
    /// the computer says it.
    fn stands_on(&self, of: &Machine) -> bool {
        on(of.itself.unwrap_or_default()) != self.waits(&Spot::Itself(of.name.clone()))
    }

    fn press(&mut self, spot: Spot) -> Outcome {
        if self.waits(&spot) {
            return Outcome::Stay;
        }
        let of = |name: &str| self.machines.iter().find(|of| of.name == name);
        let outcome = match &spot {
            Spot::Refresh => return Outcome::Refresh,
            Spot::All => Outcome::Start(self.due()),
            Spot::On(name) => Outcome::Start(self.due().into_iter().filter(|(of, _)| of == name).collect()),
            Spot::Thing(Do::Update, name, id) => Outcome::Start(vec![(name.clone(), vec![id.clone()])]),
            // The Terminal, the page or the pasteboard is where that goes on.
            Spot::Thing(what @ (Do::Answer | Do::Output | Do::Command | Do::Restart), name, id) => return Outcome::Do(*what, name.clone(), id.clone()),
            Spot::Thing(what, name, id) => Outcome::Do(*what, name.clone(), id.clone()),
            Spot::SetUp(name) => return if of(name).and_then(Machine::set_up).is_some_and(|(.., button)| button == "Show") { Outcome::Agents(name.clone()) } else { Outcome::SetUp },
            Spot::Itself(name) => {
                let Some(of) = of(name) else { return Outcome::Stay };
                Outcome::Itself(name.clone(), !on(of.itself.unwrap_or_default()))
            }
        };
        self.pressed.push((spot, Instant::now()));
        outcome
    }

    /// The command of one was put on the pasteboard.
    pub fn copied(&mut self, name: &str, id: &str) {
        self.copied = Some((Spot::Thing(Do::Command, name.to_owned(), id.to_owned()), Instant::now()));
    }

    /// Something that was pressed was refused: it can be pressed again.
    pub fn refused(&mut self) {
        self.pressed.clear();
    }

    /// The command that updates one, as its computer tells it.
    pub fn command_of(&self, name: &str, id: &str) -> Option<String> {
        let of = self.machines.iter().find(|of| of.name == name)?;
        of.things.iter().find(|thing| thing.id() == id)?.told.as_ref().map(|told| told.command.clone())
    }

    /// The update of one, by the number its computer gave it.
    pub fn entry_of(&self, name: &str, id: &str) -> Option<&Entry> {
        let of = self.machines.iter().find(|of| of.name == name)?;
        of.things.iter().find(|thing| thing.id() == id)?.entry.as_ref()
    }

    fn tip_of(&self, spot: &Spot) -> Option<String> {
        match spot {
            Spot::Thing(Do::Now, name, id) => match self.entry_of(name, id)?.state {
                State::Waits(at_work) => Some(agents::now_words(at_work).trim_end_matches('.').to_owned()),
                _ => None,
            },
            Spot::Thing(Do::Command, name, id) => self.command_of(name, id),
            _ => None,
        }
    }

    pub fn draw(&self, size: (usize, usize), scale_: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let layout = self.lay_out(size, scale_);
        let c = &theme.chrome;
        let mut p = Paint { marks, scale: scale_ };
        let state = self.state();
        self.with_head(&state, |head| page::head(&mut p, &layout.head, head, self.lit(), theme, &mut |_, _, _| {}));
        let hair = p.px(1.).max(1);
        p.fill(Rect { y: layout.view.y - hair, height: hair, ..layout.view }, 0., theme.edge());
        p.marks.push(Mark::Clip(Some(layout.view)));
        for (at, r) in &layout.captions {
            p.text(*r, &visible(&self.machines[*at].title), Style::Caption, Align::Start, c.secondary);
        }
        for r in &layout.boxes {
            look::group(&mut p, *r, theme);
        }
        let step = self.step.get();
        let mut last = None;
        for row in &layout.rows {
            if last == Some(row.at) {
                look::row_rule(&mut p, row.r.x, row.r.y, row.r.width, theme);
            }
            last = Some(row.at);
            self.draw_row(&mut p, row, step, theme);
        }
        for (spot, words, face, r) in &layout.buttons {
            let state = Now { hover: self.hover.as_ref() == Some(spot), pressed: self.held.as_ref() == Some(spot), off: self.waits(spot), focus: self.focus.as_ref() == Some(spot) };
            if let Spot::Itself(name) = spot {
                let Some((at, r)) = layout.switches.iter().find(|(at, _)| self.machines[*at].name == *name) else { continue };
                look::switch(&mut p, *r, self.stands_on(&self.machines[*at]), Now { off: false, ..state }, theme);
                continue;
            }
            look::button(&mut p, *r, words, None, *face, state, theme);
        }
        p.marks.push(Mark::Clip(None));
    }

    fn draw_row(&self, p: &mut Paint<'_, '_>, row: &Row, step: u8, theme: &Theme) {
        let c = &theme.chrome;
        let r = row.r;
        let tile = Rect { x: r.x + p.px(PAD), y: r.y + (p.px(ENTRY) - p.px(TILE)) / 2, width: p.px(TILE), height: p.px(TILE) };
        match &row.what {
            What::Thing(n) => {
                let thing = &self.machines[row.at].things[*n];
                match thing.kind {
                    Kind::Moonship => marks::tile_of(p, tile, Icon::Moon, theme.agent_tint(None)),
                    _ => marks::tile(p, tile, thing.agent, theme),
                }
            }
            What::SetUp => marks::tile_of(p, tile, Icon::Wrench, theme.agent_tint(None)),
            What::Itself | What::Note(_) => {}
        }
        let under = p.px(18.) + p.px(LINE) * row.says.len() as i32;
        let mut y = r.y + if row.title.is_empty() { (r.height - p.px(LINE) * row.says.len() as i32) / 2 } else { (p.px(ENTRY).max(under + p.px(13.)) - under) / 2 };
        let room = (row.end - row.x).max(0);
        if !row.title.is_empty() {
            let line = Rect { x: row.x, y, width: room, height: p.px(18.) };
            p.text(line, &row.title, Style::Quiet, Align::Start, c.label);
            let after = wide(Style::Quiet, &row.title, p.scale) + p.px(8.);
            if !row.versions.is_empty() && after < room {
                let versions = page::cut(Style::Message, &row.versions, room - after, p.scale);
                p.text(Rect { x: row.x + after, width: room - after, ..line }, &versions, Style::Message, Align::Start, c.tertiary);
            }
            y += p.px(18.);
        }
        let mut x = row.x;
        if let Some(marked) = row.marked {
            p.sized(Rect { x, y, width: p.px(13.), height: p.px(LINE) }, marked.icon(step), 13., marked.ink(theme));
            x += p.px(SAYS);
        }
        let ink = if matches!(row.marked, Some(Marked::Asks | Marked::Failed)) { c.label } else { c.secondary };
        for says in &row.says {
            p.text(Rect { x, y, width: (row.end - x).max(0), height: p.px(LINE) }, says, Style::Message, Align::Start, ink);
            y += p.px(LINE);
        }
    }

    pub fn describe(&self, size: (usize, usize), scale_: f64) -> String {
        let layout = self.lay_out(size, scale_);
        let mut out = format!("updates page {} {}\n", layout.view, self.state());
        for (at, r) in &layout.captions {
            let of = &self.machines[*at];
            let _ = writeln!(out, "updates-computer {} {r} {}", of.name, visible(&of.title));
        }
        for row in &layout.rows {
            let name = &self.machines[row.at].name;
            let which = match &row.what {
                What::Thing(n) => self.machines[row.at].things[*n].id().to_owned(),
                What::SetUp => "set-up".into(),
                What::Itself => "itself".into(),
                What::Note(_) => "note".into(),
            };
            let _ = writeln!(out, "updates-row {name}.{which} {} {} | {} | {}", row.r, row.title, row.versions, row.says.join(" "));
        }
        for (spot, r) in layout.spots() {
            let words = match &spot {
                Spot::Refresh => "Look for New Versions".to_owned(),
                Spot::All => "Update All".to_owned(),
                Spot::Itself(name) => self.machines.iter().find(|of| of.name == *name).map_or("off", |of| if self.stands_on(of) { "on" } else { "off" }).to_owned(),
                spot => layout.buttons.iter().find(|(other, ..)| other == spot).map_or("", |(_, words, ..)| words).to_owned(),
            };
            let focus = if self.focus.as_ref() == Some(&spot) { " focus" } else { "" };
            let off = if self.waits(&spot) && !matches!(spot, Spot::Itself(_)) { " off" } else { "" };
            let _ = writeln!(out, "button updates-{} {r}{off}{focus} | {words}", spot.word());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::settings_screen::Section;
    use super::*;

    const SIZE: (usize, usize) = (1280, 860);

    fn told(state: &str, from: &str, to: &str) -> Option<Told> {
        Some(Told { installed: from.into(), newest: to.into(), state: state.into(), command: "npm install -g".into(), runs: true, ..Told::default() })
    }

    fn thing(id: &str, told: Option<Told>, entry: Option<Entry>) -> Thing {
        let agent = Agent::offered(id);
        Thing {
            kind: if agent.is_some() { Kind::Update } else { Kind::Moonship },
            profiles: vec![id.into()],
            title: agent.map_or("Moonship", |agent| agent.title()).into(),
            agent,
            told,
            asking: false,
            entry,
            lies: None,
        }
    }

    fn entry(id: u32, state: State) -> Option<Entry> {
        Some(Entry { id, from: "1".into(), to: "2".into(), state, ..Entry::default() })
    }

    fn itself(moonship: Mode, agents: Mode) -> Option<Itself> {
        Some(Itself { moonship, agents })
    }

    fn machine(name: &str, itself: Option<Itself>, things: Vec<Thing>) -> Machine {
        let title = if name == "local" { "This Mac" } else { name };
        Machine { name: name.into(), title: title.into(), reach: Reach::There, things, set_up: None, itself }
    }

    fn page(machines: Vec<Machine>, size: (usize, usize)) -> UpdatesPage {
        let mut page = UpdatesPage { inside: Some(Place::of(Section::Updates, size, 2.)), ..UpdatesPage::default() };
        assert!(page.take(machines));
        page
    }

    /// What a row says, and the buttons beside it.
    fn row(page: &UpdatesPage, which: &str) -> (String, Vec<String>) {
        let scene = page.describe(SIZE, 2.);
        let start = format!("updates-row {which} ");
        let line = scene.lines().find(|line| line.starts_with(&start)).unwrap_or_else(|| panic!("{which}: {scene}"));
        let ends = format!(" {which}");
        let buttons = scene.lines().filter(|line| line.starts_with("button updates-")).filter(|line| line.split(" | ").next().is_some_and(|name| name.contains(&ends))).map(|line| line.split(" | ").last().unwrap().to_owned());
        (line.split_once(" | ").unwrap().1.to_owned(), buttons.collect())
    }

    fn both() -> Option<Itself> {
        itself(Mode::Download, Mode::Download)
    }

    fn by_hand() -> Option<Itself> {
        itself(Mode::Check, Mode::Check)
    }

    #[test]
    fn a_row_says_how_it_stands_and_has_a_button_only_for_what_can_be_done() {
        let codex = |told, entry| page(vec![machine("local", by_hand(), vec![thing("codex", told, entry)])], SIZE);
        let says = |told, entry| row(&codex(told, entry), "local.codex");
        let behind = || told("behind", "1", "2");
        assert_eq!(says(told("current", "2", "2"), None), ("2 | Up to date".into(), vec![]));
        assert_eq!(says(behind(), None), ("1 → 2 | A newer version is out".into(), vec!["Update".into()]));
        assert_eq!(says(behind(), entry(1, State::Waits(2))), ("1 → 2 | Waits for 2 agents at work".into(), vec!["Update Now".into(), "Don’t Update".into()]));
        assert_eq!(says(behind(), entry(1, State::Runs)), ("1 → 2 | Updating to 2…".into(), vec![]));
        assert_eq!(says(behind(), entry(1, State::Asks("Go on?".into()))), ("1 → 2 | It asks “Go on?”".into(), vec!["Answer…".into()]));
        assert_eq!(says(behind(), entry(1, State::Failed("The disk is full".into()))).1, ["Try Again"]);
        // What it printed is there to be read where a Terminal keeps it.
        let printed = entry(1, State::Failed("The disk is full".into())).map(|entry| Entry { terminal: Some(4), ..entry });
        assert_eq!(says(behind(), printed).1, ["Show Output", "Try Again"]);
        // Its version may still be read anew once it went through.
        assert_eq!(says(behind(), entry(1, State::Done)), ("2 | Updated".into(), vec![]));
        // One that Moonship does not update has its command.
        let own = behind().map(|told| Told { runs: false, ..told });
        assert_eq!(says(own, None).1, ["Copy Command"]);
        assert_eq!(says(None, None), (" | Its version is not known".into(), vec![]));
        // A Moonship that is installed, and that the one that runs could not go
        // on as, says so and why, also where new ones come by themselves.
        let waits = told("behind", "1", "2").map(|told| Told { said: "Moonship 2 is installed and waits to be taken on.".into(), ..told });
        for itself in [both(), by_hand()] {
            let page = page(vec![machine("local", itself, vec![thing("moonship", waits.clone(), None)])], SIZE);
            assert_eq!(row(&page, "local.moonship"), ("1 → 2 | Moonship 2 is installed and waits to be taken on.".into(), vec!["Update".into()]));
        }
    }

    #[test]
    fn what_comes_by_itself_counts_for_nobody_and_what_does_not_go_through_does() {
        let there = |itself, state: Option<Entry>| page(vec![machine("local", itself, vec![thing("moonship", told("current", "9", "9"), None), thing("codex", told("behind", "1", "2"), state)])], SIZE);
        assert_eq!(there(both(), None).state(), "New versions install by themselves");
        assert_eq!(there(by_hand(), None).state(), "1 to update");
        assert_eq!(there(itself(Mode::Download, Mode::Check), None).state(), "1 to update");
        assert_eq!(there(both(), entry(1, State::Waits(1))).state(), "1 update goes on");
        assert_eq!(there(both(), entry(1, State::Failed("No".into()))).state(), "1 update needs you");
        assert_eq!(there(both(), entry(1, State::Done)).state(), "Everything is up to date");
        let own = told("behind", "1", "2").map(|told| Told { runs: false, ..told });
        assert_eq!(page(vec![machine("local", both(), vec![thing("pi", own, None)])], SIZE).state(), "1 to update by hand");
        // It can be had at once all the same.
        let mut now = there(both(), None);
        assert_eq!(now.press(Spot::All), Outcome::Start(vec![("local".into(), vec!["codex".into()])]));
        // Pressed once, until its computer told of it.
        assert_eq!(now.press(Spot::Thing(Do::Update, "local".into(), "codex".into())), Outcome::Stay);
        now.take(vec![machine("local", both(), vec![thing("codex", told("behind", "1", "2"), None)])]);
        assert_eq!(now.press(Spot::Thing(Do::Update, "local".into(), "codex".into())), Outcome::Start(vec![("local".into(), vec!["codex".into()])]));
    }

    #[test]
    fn the_switch_of_a_computer_is_on_where_all_of_it_comes_by_itself() {
        let mut page = page(vec![machine("local", both(), vec![]), machine("studio", itself(Mode::Download, Mode::Check), vec![]), machine("old", None, vec![])], SIZE);
        let on = |page: &UpdatesPage| page.machines.iter().map(|of| page.stands_on(of)).collect::<Vec<_>>();
        assert_eq!(on(&page), [true, false, true]);
        assert!(!page.describe(SIZE, 2.).contains("updates-itself old"), "{}", page.describe(SIZE, 2.));
        assert_eq!(page.press(Spot::Itself("studio".into())), Outcome::Itself("studio".into(), true));
        // As it was pressed, before the computer answered.
        assert_eq!(on(&page), [true, true, true]);
        assert_eq!(page.press(Spot::Itself("local".into())), Outcome::Itself("local".into(), false));
        assert!(!on(&page)[0]);
        page.refused();
        assert_eq!(on(&page), [true, false, true]);
    }

    #[test]
    fn a_computer_that_is_not_connected_has_a_line_and_nothing_to_press() {
        let away = Machine { reach: Reach::Away, ..machine("studio", None, vec![thing("codex", told("behind", "1", "2"), None)]) };
        let page = page(vec![away], SIZE);
        let scene = page.describe(SIZE, 2.);
        assert!(scene.contains("Not connected. It is brought up to date once it") && !scene.contains("updates-update"), "{scene}");
    }

    #[test]
    fn nothing_lies_on_anything_else_in_a_window_of_any_width() {
        let long = "It asked “Do you want to replace the global installation of this program with the new one?”. Update it yourself to answer";
        let of = |name: &str| {
            let failed = entry(3, State::Failed(long.into())).map(|entry| Entry { terminal: Some(4), ..entry });
            machine(name, by_hand(), vec![thing("moonship", told("behind", "0.46.0", "0.47.0"), entry(1, State::Waits(12))), thing("codex", told("behind", "0.178.0", "0.179.0"), failed), thing("claude", told("behind", "2.1.352", "2.1.360"), None)])
        };
        for width in [560, 700, 900, 1280, 2560] {
            for scale in [1., 2.] {
                let size = ((f64::from(width) * scale) as usize, (900. * scale) as usize);
                let mut page = page(vec![of("local"), of("a-computer-with-a-long-name.example")], size);
                page.inside = Some(Place::of(Section::Updates, size, scale));
                let laid = page.lay_out(size, scale);
                let apart = |a: &Rect, b: &Rect| a.x + a.width <= b.x || b.x + b.width <= a.x || a.y + a.height <= b.y || b.y + b.height <= a.y;
                for (at, (spot, _, _, r)) in laid.buttons.iter().enumerate() {
                    assert!(laid.buttons[at + 1..].iter().all(|(.., other)| apart(r, other)), "{width}: {spot:?}");
                    assert!(r.x >= laid.view.x && r.x + r.width <= laid.view.x + laid.view.width, "{width}: {spot:?} {r}");
                }
                for row in &laid.rows {
                    let words = Rect { x: row.x, width: row.end - row.x, ..row.r };
                    let under = row.says.len() as i32 * (LINE * scale) as i32 + (30. * scale) as i32;
                    let words = Rect { height: words.height.min(under), ..words };
                    assert!(words.width >= (150. * scale) as i32, "{width}: {words}");
                    let beside = laid.buttons.iter().filter(|(.., r)| r.y >= row.r.y && r.y < row.r.y + row.r.height);
                    for (spot, _, _, r) in beside {
                        assert!(apart(&words, r) || matches!(spot, Spot::Itself(_)), "{width}: {spot:?} {r} on {words}");
                    }
                }
                for pair in laid.rows.windows(2) {
                    assert!(pair[0].r.y + pair[0].r.height <= pair[1].r.y, "{width}");
                }
            }
        }
    }

    #[test]
    fn the_keys_go_round_all_that_can_be_pressed_and_bring_it_into_sight() {
        let of = |name: &str| machine(name, by_hand(), ["codex", "claude", "pi"].map(|id| thing(id, told("behind", "1", "2"), None)).to_vec());
        let size = (1280, 700);
        let mut page = page(["local", "a", "b", "c"].map(of).to_vec(), size);
        let laid = page.lay_out(size, 2.);
        assert!(laid.room() > 0);
        let all = laid.spots().len();
        let tab = |shift| Key { kind: Some(KeyKind::Down), code: 0x30, modifiers: if shift { modifiers::SHIFT } else { 0 }, ..Key::default() };
        let mut seen = Vec::new();
        for _ in 0..all {
            let laid = page.lay_out(size, 2.);
            assert_eq!(page.key(&tab(false), &laid, size, 2.), Outcome::Stay);
            let spot = page.focus.clone().unwrap();
            let laid = page.lay_out(size, 2.);
            let r = laid.spots().into_iter().find(|(one, _)| *one == spot).unwrap().1;
            assert!(matches!(spot, Spot::Refresh | Spot::All) || r.y >= laid.view.y && r.y + r.height <= laid.view.y + laid.view.height, "{spot:?} {r}");
            assert!(!seen.contains(&spot));
            seen.push(spot);
        }
        let laid = page.lay_out(size, 2.);
        page.key(&tab(false), &laid, size, 2.);
        assert_eq!(page.focus, Some(seen[0].clone()));
        let laid = page.lay_out(size, 2.);
        page.key(&tab(true), &laid, size, 2.);
        assert_eq!(page.focus, Some(seen[all - 1].clone()));
    }

    #[test]
    fn a_time_is_said_as_far_back_as_it_is() {
        let noon = 1_766_750_400 / 86_400 * 86_400 + 43_200;
        let said = |back: u64| past(noon - back, noon);
        assert!(said(60).len() == 5 || said(60).ends_with('M'), "{}", said(60));
        assert!(said(86_400).starts_with("yesterday "), "{}", said(86_400));
        assert_eq!(said(3 * 86_400), "3 days ago");
    }
}

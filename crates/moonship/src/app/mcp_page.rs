//! The MCP Servers page, a section of Settings: a computer's one list of MCP
//! servers for all its coding agents. The servers stand at the left, and
//! under them what stands only in an agent's own list; at the right the
//! chosen one, with how it answered, a switch for each agent, and the fields
//! that say what it is; or the form that adds one, from whatever the
//! server's page gives. Of several computers the first tab has them all, a
//! row for each server (`everywhere`). Drawn, said and pressed here; what a
//! computer is asked, and what it answered, is in `computer`.
mod add;
mod computer;
mod draw;
mod everywhere;
mod fields;
#[cfg(test)]
mod tests;
mod way_out;

use super::agents::Copied;
use super::{
    connection::Connection,
    glyphs::Style,
    icons::Icon,
    look::{self, Kind},
    page,
    question::{Question, Tone, Words},
    settings_screen::Place,
    sidebar::Rect,
    text_field::TextField,
    theme::scale,
};
use crate::mcp_list::{self, told};
use add::Form;
use computer::{Computer, Happened, Job, On, Step, Unkept, What};
pub use computer::{Known, Pick, pretend};
use everywhere::{Between, Cell};
use desktop::window::{self, Event, Key, KeyKind, Mouse, MouseKind, Pointer, View, Waker, modifiers};
use fields::{Field, Fields, Own, Typed};
use std::time::{Duration, Instant};
use told::{How, Standing, Told};

/// A server that is tried for longer says that a first start can take a
/// while.
const SLOW: Duration = Duration::from_secs(5);
/// A sign-in that takes longer shows where to paste the address the browser
/// ended on.
const BACK: Duration = Duration::from_secs(10);

/// Sizes, in points: as the Browser page has them.
const LIST: f64 = 292.;
const LIST_NARROW: f64 = 190.;
const NARROW: f64 = 640.;
const ROW: f64 = 46.;
const TILE: f64 = 34.;
const ITEM_TILE: f64 = 44.;
const LABEL: f64 = 152.;
/// The least room a value has beside its label; with less it stands under it.
const VALUE: f64 = 200.;
/// The least room a variable's value has beside its name; with less it
/// stands under it.
const PAIR: f64 = 150.;
const CONTROL: f64 = scale::CONTROL_HIGH;
/// What a dot takes at the end of a tab.
const DOT: f64 = 14.;
/// A row of an agent, its tile, and the least room for its line beside its
/// name.
const USED: f64 = 38.;
const AGENT: f64 = 24.;
const LINE: f64 = 140.;
/// A line of a tool.
const TOOL: f64 = 22.;
/// The most lines of a server's last words at once, and of a button's words.
const SAID: i32 = 6;

/// What a field that is left has changed, if anything: what of the server,
/// what was typed, and as it is sent; or which field says why it cannot be.
type Changed = Result<Option<(What, String, String)>, (Field, String)>;

/// What can be pressed on the page, or hold the keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    /// All Computers, the first tab.
    All,
    Tab(usize),
    /// A server among all computers: its name, which leads to its page; it on
    /// a computer, by that one's name; and on all that lack it.
    Name(String),
    Cell(String, String),
    PutAll(String),
    /// Moonship on a computer, to be updated.
    Update(String),
    /// The others have the server chosen as it was.
    ChangeThere,
    /// Add a Server… in the head, and where there is none yet.
    Add,
    FirstAdd,
    HeadMore,
    Row(Pick),
    /// One of an agent's own into the list: by that agent and its name; and
    /// all of them.
    Take(String, String),
    TakeAll,
    /// The list, read again.
    Again,
    Try,
    Remove,
    /// The server's last words.
    Said,
    /// Of an agent, by its id.
    Use(String),
    SignIn(String),
    CancelSignIn(String),
    Back(String),
    Finish(String),
    CopyCommand(String),
    /// At an address, or a command.
    Runs(bool),
    Field(Field),
    /// Of a value, or of the command or the address.
    Eye(Field),
    /// Of a row of the variables or headers.
    Cross(usize),
    CrossRemove(usize),
    CrossKeep(usize),
    AddValue,
    PasteEnv,
    PasteAdd,
    PasteCancel,
    Tools,
    /// Of the form: its text, a server's tick, one of several, its answers.
    Paste,
    Tick(usize),
    Draft(usize),
    /// A computer that the form's servers go to, by its name.
    On(String),
    Save,
    Cancel,
}

impl Spot {
    fn word(&self) -> String {
        match self {
            Spot::All => "tab-all".into(),
            Spot::Tab(at) => format!("tab-{at}"),
            Spot::Name(server) => format!("name-{server}"),
            Spot::Cell(server, computer) => format!("cell-{server}@{computer}"),
            Spot::PutAll(server) => format!("put-all-{server}"),
            Spot::Update(computer) => format!("update-{computer}"),
            Spot::ChangeThere => "change-there".into(),
            Spot::Add => "add".into(),
            Spot::FirstAdd => "first-add".into(),
            Spot::HeadMore => "page-more".into(),
            Spot::Row(Pick::Server(name)) => format!("row-{name}"),
            Spot::Row(Pick::Found(agent, name)) => format!("found-{agent}-{name}"),
            Spot::Take(agent, name) => format!("take-{agent}-{name}"),
            Spot::TakeAll => "take-all".into(),
            Spot::Again => "again".into(),
            Spot::Try => "try".into(),
            Spot::Remove => "remove".into(),
            Spot::Said => "said".into(),
            Spot::Use(agent) => format!("use-{agent}"),
            Spot::SignIn(agent) => format!("signin-{agent}"),
            Spot::CancelSignIn(agent) => format!("cancel-{agent}"),
            Spot::Back(agent) => format!("back-{agent}"),
            Spot::Finish(agent) => format!("finish-{agent}"),
            Spot::CopyCommand(agent) => format!("copy-{agent}"),
            Spot::Runs(address) => (if *address { "at-an-address" } else { "a-command" }).into(),
            Spot::Field(field) => field.word(),
            Spot::Eye(Field::Value(at)) => format!("eye-{at}"),
            Spot::Eye(field) => format!("eye-{}", field.word()),
            Spot::Cross(at) => format!("cross-{at}"),
            Spot::CrossRemove(at) => format!("cross-remove-{at}"),
            Spot::CrossKeep(at) => format!("cross-keep-{at}"),
            Spot::AddValue => "add-value".into(),
            Spot::PasteEnv => "paste-env".into(),
            Spot::PasteAdd => "paste-add".into(),
            Spot::PasteCancel => "paste-cancel".into(),
            Spot::Tools => "tools".into(),
            Spot::Paste => "paste".into(),
            Spot::Tick(at) => format!("tick-{at}"),
            Spot::Draft(at) => format!("draft-{at}"),
            Spot::On(computer) => format!("on-{computer}"),
            Spot::Save => "save".into(),
            Spot::Cancel => "cancel".into(),
        }
    }

    /// Whether what is typed goes into it.
    fn writes(&self) -> bool {
        matches!(self, Spot::Field(_) | Spot::Paste | Spot::Back(_))
    }

    /// The row of the variables or headers it is in.
    fn row(&mut self) -> Option<&mut usize> {
        match self {
            Spot::Field(Field::ValueName(at) | Field::Value(at)) | Spot::Eye(Field::Value(at)) | Spot::Cross(at) | Spot::CrossRemove(at) | Spot::CrossKeep(at) => Some(at),
            _ => None,
        }
    }
}

/// How words stand out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ink {
    Label,
    Second,
    Third,
    /// Somebody has to do something.
    Orange,
    /// Something failed.
    Red,
}

/// What moves with what, and is cut by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Zone {
    /// Stays where it is.
    Fixed,
    List,
    Detail,
}

/// What stands somewhere on the page.
#[derive(Clone, Debug, PartialEq)]
enum Part {
    Row {
        pick: Pick,
        name: String,
        line: String,
        ink: Ink,
        turns: bool,
        room: i32,
    },
    /// A server's tile, in the head of its page; of one found, quieter.
    Tile(bool),
    /// An agent's.
    Agent(String),
    Words(String, Style, Ink),
    /// The same in the middle of its room.
    Middle(String, Style, Ink),
    Icon(Icon, f64, Ink),
    Spinner,
    /// A button, its words and whether it is off.
    Button(Spot, String, Kind, bool),
    /// The smaller one of a list's row.
    Small(Spot, String, bool),
    /// An agent's switch, whether it is on.
    Switch(String, bool),
    Runs(bool),
    Field(Field),
    Back(String),
    Eye(Field, bool),
    Cross(usize),
    Saved,
    Tools(usize, bool),
    Said,
    Paste,
    /// One of several servers of the form: its name and what is said of it,
    /// each in its place, beside each other or one under the other.
    Draft {
        at: usize,
        name: String,
        named: Rect,
        says: String,
        said: Rect,
        beside: bool,
        ink: Ink,
        open: bool,
    },
    Tick(usize, bool),
    /// A server among all computers: its tile, its name and what it is.
    Name {
        server: String,
        line: String,
    },
    /// It on one of them, named by its `title`: how it stands there, what of
    /// that is written, and all of it as a sentence.
    Cell {
        server: String,
        computer: String,
        title: String,
        cell: Cell,
        says: &'static str,
        sentence: String,
    },
    /// A computer that the form's servers go to, where it is ticked.
    On {
        computer: String,
        title: String,
        on: bool,
    },
    Rule,
}

impl Part {
    fn spots(&self, r: Rect, scale: f64) -> Vec<(Spot, Rect)> {
        let one = |spot: Spot| vec![(spot, r)];
        match self {
            Part::Row { pick, .. } => one(Spot::Row(pick.clone())),
            Part::Button(spot, _, _, false) | Part::Small(spot, _, false) => one(spot.clone()),
            Part::Switch(agent, _) => one(Spot::Use(agent.clone())),
            Part::Runs(_) => runs_at(r, scale).1.into_iter().zip([false, true]).map(|(r, address)| (Spot::Runs(address), r)).collect(),
            Part::Field(field) => one(Spot::Field(*field)),
            Part::Back(agent) => one(Spot::Back(agent.clone())),
            Part::Eye(field, _) => one(Spot::Eye(*field)),
            Part::Cross(at) => one(Spot::Cross(*at)),
            Part::Tools(..) => one(Spot::Tools),
            Part::Said => one(Spot::Said),
            Part::Paste => one(Spot::Paste),
            Part::Draft { at, .. } => one(Spot::Draft(*at)),
            Part::Tick(at, _) => one(Spot::Tick(*at)),
            Part::Name { server, .. } => one(Spot::Name(server.clone())),
            Part::Cell { server, computer, .. } => one(Spot::Cell(server.clone(), computer.clone())),
            Part::On { computer, .. } => one(Spot::On(computer.clone())),
            _ => Vec::new(),
        }
    }
}

/// The two choices of what a server runs, in the row `r`.
const RUNS: [&str; 2] = ["A Command", "At an Address"];

fn runs_at(r: Rect, scale: f64) -> (Rect, Vec<Rect>) {
    let (whole, _) = look::segments(&RUNS, 0, r.y + r.height / 2, scale);
    look::segments(&RUNS, r.x + whole.width, r.y + r.height / 2, scale)
}

/// What the window does after an event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    Close,
    /// The menu of what the head had no room for, under its "…".
    HeadMore(Rect),
    /// The menu of the row chosen, where the pointer is.
    Row,
    /// The menu of what is offered under a button, which may be the one
    /// that ends its row.
    Choose {
        under: Rect,
        ends: bool,
        which: Vec<(String, Do)>,
    },
    /// Remove…, asked over the page, of a server of the computer named; and
    /// of those others, where a person ticks it.
    Remove {
        computer: String,
        server: String,
        also: Vec<String>,
    },
    /// Moonship on the computer named is to be updated.
    Moonship(String),
    /// Whether agents with lists of their own are to have servers there.
    Ask(Asks),
    /// A page to sign an agent of the computer named in to a server on, for
    /// the person's browser.
    Browser {
        computer: String,
        server: String,
        agent: String,
        url: String,
    },
    Copy(String),
    /// Something was refused that has no place on the page any more.
    Failed(String),
}

/// What a menu of the page does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Do {
    Add,
    Press(Spot),
    SignIn { server: String, agent: String, profile: String },
}

/// What is asked over the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// Whether agents with lists of their own are to have servers there.
    Own(Asks),
    /// Whether a server is removed, as `Outcome::Remove` says it.
    Remove { computer: String, server: String, also: Vec<String> },
    /// What of a server goes along to other computers.
    Along,
}

/// What a person answered to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    /// Yes, and whether its box is ticked.
    Yes(bool),
    /// Its third answer.
    Other,
    No,
    /// It was put away with Esc.
    Nothing,
}

/// The servers and the agents of a question for agents' own lists, on the
/// computer named.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asks {
    pub computer: String,
    pub agents: Vec<String>,
    pub servers: Vec<String>,
}

/// Where everything is.
struct Laid {
    sheet: Rect,
    page_head: page::HeadLaid,
    /// All Computers, and each of them, a tab.
    tabs: Option<(Rect, Vec<Rect>)>,
    body: Rect,
    list: Option<Rect>,
    rows_view: Rect,
    rows_most: i32,
    detail_view: Rect,
    detail_most: i32,
    parts: Vec<(Part, Rect, Zone)>,
    /// What words that are cut, or say little, say under the pointer.
    tips: Vec<(Rect, Zone, String)>,
    scale: f64,
}

impl Laid {
    fn view(&self, zone: Zone) -> Rect {
        match zone {
            Zone::Fixed => self.sheet,
            Zone::List => self.rows_view,
            Zone::Detail => self.detail_view,
        }
    }

    /// What can be pressed, in the order Tab goes through it.
    fn spots(&self) -> Vec<(Spot, Rect, Zone)> {
        let head = self.page_head.spots.parts.iter().filter_map(|&(part, r)| match part {
            page::Part::Plain(0) => Some((Spot::Add, r, Zone::Fixed)),
            page::Part::More => Some((Spot::HeadMore, r, Zone::Fixed)),
            _ => None,
        });
        let tabs = self.tabs.iter().flat_map(|(_, each)| each.iter().enumerate().map(|(at, r)| (at.checked_sub(1).map_or(Spot::All, Spot::Tab), *r, Zone::Fixed)));
        let parts = self.parts.iter().flat_map(|(part, r, zone)| part.spots(*r, self.scale).into_iter().map(|(spot, r)| (spot, r, *zone)));
        head.chain(tabs).chain(parts).collect()
    }

    /// A column that became shorter than it is scrolled ends where it is seen.
    fn within(&mut self, list_top: i32, detail_top: i32) {
        for (zone, beyond) in [(Zone::List, list_top - self.rows_most), (Zone::Detail, detail_top - self.detail_most)] {
            if beyond > 0 {
                self.parts.iter_mut().filter(|(.., of)| *of == zone).for_each(|(_, r, _)| r.y += beyond);
                self.tips.iter_mut().filter(|(_, of, _)| *of == zone).for_each(|(r, ..)| r.y += beyond);
            }
        }
    }

    fn at(&self, x: f64, y: f64) -> Option<Spot> {
        self.spots().into_iter().rev().find(|(_, r, zone)| r.contains(x, y) && self.view(*zone).contains(x, y)).map(|(spot, ..)| spot)
    }

    fn rect(&self, spot: &Spot) -> Option<Rect> {
        self.spots().into_iter().find(|(at, ..)| at == spot).map(|(_, r, _)| r)
    }
}

fn wide(style: Style, text: &str, scale: f64) -> i32 {
    (style.wide(text) * scale).ceil() as i32
}

/// As much of a command or an address as fits in `room`: unlike words, it is
/// cut where the room ends, since one part of it alone may be long and what
/// it runs is seldom its first.
fn as_fits(text: &str, style: Style, room: i32, scale: f64) -> String {
    if wide(style, text, scale) <= room {
        return text.to_owned();
    }
    let mut ends: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
    let fits = ends.partition_point(|&end| wide(style, &format!("{}…", &text[..end]), scale) <= room);
    ends.truncate(fits);
    ends.last().map_or_else(String::new, |&end| format!("{}…", text[..end].trim_end()))
}

/// `text` in lines no wider than `room`: a word that is wider than that goes
/// on in the next line, after a sign of it where there is one.
fn wrapped(style: Style, text: &str, room: i32, scale: f64) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if wide(style, &format!("{line} {word}"), scale) <= room => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
        while let Some(line) = lines.last_mut().filter(|line| wide(style, line, scale) > room) {
            let ends: Vec<usize> = line.char_indices().skip(1).map(|(at, _)| at).collect();
            let fits = ends.partition_point(|&end| wide(style, &line[..end], scale) <= room).max(1);
            let Some(&most) = ends.get(fits - 1) else { break };
            let sign = line[..most].rfind(['/', '-', '_', '.', ':']).map(|at| at + 1);
            let rest = line.split_off(sign.filter(|at| at * 3 > most).unwrap_or(most));
            lines.push(rest);
        }
    }
    lines
}

/// The same in lines of about one length, for words in the middle: none ends
/// with a word alone.
fn balanced(style: Style, text: &str, room: i32, scale: f64) -> Vec<String> {
    let lines = wrapped(style, text, room, scale);
    let step = (8. * scale).round().max(1.) as i32;
    let mut narrower = room;
    while narrower > step && wrapped(style, text, narrower - step, scale).len() == lines.len() && !lines.is_empty() {
        narrower -= step;
    }
    wrapped(style, text, narrower, scale)
}

/// A column of the page, filled from its top down.
struct Col<'a> {
    laid: &'a mut Laid,
    x: i32,
    y: i32,
    width: i32,
    /// Where a value stands: beside its label, or under it.
    value_x: i32,
    value_w: i32,
    /// How far the column is scrolled.
    top: i32,
    zone: Zone,
    scale: f64,
}

impl Col<'_> {
    fn new(laid: &mut Laid, r: Rect, y: i32, zone: Zone, scale: f64) -> Col<'_> {
        let px = |n: f64| (n * scale).round() as i32;
        let beside = r.width - px(LABEL) >= px(VALUE);
        let label = if beside { px(LABEL) } else { 0 };
        Col { laid, x: r.x, y, width: r.width, value_x: r.x + label, value_w: r.width - label, top: r.y - y, zone, scale }
    }

    fn px(&self, n: f64) -> i32 {
        (n * self.scale).round() as i32
    }

    fn put(&mut self, part: Part, r: Rect) {
        self.laid.parts.push((part, r, self.zone));
    }

    /// Words in as many lines as they take, from `x`, `width` wide.
    fn lines(&mut self, x: i32, width: i32, text: &str, style: Style, ink: Ink, high: f64) {
        for line in wrapped(style, text, width, self.scale) {
            let r = Rect { x, y: self.y, width, height: self.px(high) };
            self.put(Part::Words(line, style, ink), r);
            self.y += self.px(high);
        }
    }

    fn words(&mut self, text: &str, style: Style, ink: Ink, high: f64) {
        self.lines(self.x, self.width, text, style, ink, high);
    }

    /// What is said under a value.
    fn note(&mut self, text: &str, ink: Ink) {
        self.lines(self.value_x, self.value_w, text, Style::Message, ink, 19.);
        self.y += self.px(4.);
    }

    /// A part's title, as the groups of Settings have it.
    fn caption(&mut self, text: &str) {
        let r = Rect { x: self.x, y: self.y, width: self.width, height: self.px(20.) };
        self.put(Part::Words(text.to_owned(), Style::Headline, Ink::Label), r);
        self.y += self.px(28.);
    }

    /// The label of the row that comes: beside its value, or over it.
    fn label(&mut self, text: &str) {
        let beside = self.value_x > self.x;
        let r = Rect { x: self.x, y: self.y, width: if beside { self.value_x - self.x - self.px(8.) } else { self.width }, height: self.px(if beside { CONTROL } else { 20. }) };
        self.put(Part::Words(text.to_owned(), Style::Entry, Ink::Second), r);
        if !beside {
            self.y += self.px(22.);
        }
    }

    /// What is there to be read alone, whole: in as many lines as it takes in
    /// `width`.
    fn reads(&mut self, text: &str, width: i32) {
        let r = Rect { width, ..self.value() };
        let lines = wrapped(Style::Mono, text, width, self.scale);
        self.y += self.px(20.) * (lines.len() as i32 - 1).max(0);
        for (n, line) in lines.into_iter().enumerate() {
            self.put(Part::Words(line, Style::Mono, Ink::Label), Rect { y: r.y + self.px(4.) + self.px(20.) * n as i32, height: self.px(20.), ..r });
        }
    }

    /// The room of a value, a control high.
    fn value(&self) -> Rect {
        Rect { x: self.value_x, y: self.y, width: self.value_w, height: self.px(CONTROL) }
    }

    fn end(&mut self) {
        let view = self.laid.view(self.zone);
        let most = (self.y + self.top + self.px(20.) - view.y - view.height).max(0);
        match self.zone {
            Zone::List => self.laid.rows_most = most,
            _ => self.laid.detail_most = most,
        }
    }
}

/// What an agent's row says beside its name, and what stands at its end.
struct AgentSays {
    line: String,
    /// What it says where the whole would take more than two lines.
    brief: Option<String>,
    ink: Ink,
    tip: String,
    /// The switch, where there is one, and whether it is on.
    switch: Option<bool>,
    button: Option<(Spot, &'static str)>,
}

/// Where the page opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Show {
    /// At what was chosen last.
    List,
    /// At a server, by its name.
    Server(String),
    /// With the form that adds one.
    Add,
}

/// What an agent of a computer has of its list, for that agent's page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Given {
    /// These servers, by name.
    Servers(Vec<String>),
    /// None can be given to it, and why.
    No(String),
}

/// The page. It stays as Settings goes from it, with what is written in it
/// and what is on its way: a value of it can be a key, so it is in no file.
#[derive(Default)]
pub struct McpPage {
    /// Where Settings shows it, while it does.
    pub inside: Option<Place>,
    computers: Vec<Computer>,
    /// Those that are not reached now, with what was written for them.
    elsewhere: Vec<Computer>,
    tab: usize,
    focus: Option<Spot>,
    hover: Option<Spot>,
    held: Option<Spot>,
    list_top: i32,
    detail_top: i32,
    /// The column the pointer is over, for its scroll bar.
    over: Option<Zone>,
    tip: Option<String>,
    /// The row whose × asks first.
    asks: Option<usize>,
    /// What Paste .env… found, to be added or not.
    env: Option<Copied>,
    /// What to show once its computer told its list.
    wants: Option<Show>,
    /// Questions that came with an answer, till one can be asked.
    to_ask: Vec<Asks>,
    between: Between,
}

impl McpPage {
    /// Settings shows it, for `computers`, the one in front first, and says
    /// which saved ones are not connected (`absent`). Several of them are
    /// shown together first.
    pub fn show(&mut self, computers: Vec<Known>, absent: Vec<String>, waker: &Waker) {
        self.elsewhere.splice(0..0, std::mem::take(&mut self.computers));
        for now in computers {
            let computer = self.taken_up(now);
            self.computers.push(computer);
        }
        self.are_absent(absent);
        self.look(waker);
        (self.tab, self.list_top, self.detail_top) = (0, 0, 0);
        (self.focus, self.hover, self.held, self.over) = (None, None, None, None);
        self.begin_between();
        if self.computers.len() > 1 {
            self.show_all();
        }
    }

    /// Settings shows it still, and these computers answer now: one that did
    /// not before has its tab after the others. One that does not any more
    /// keeps its own, with what is written there.
    pub fn go_on(&mut self, computers: Vec<Known>, absent: Vec<String>, waker: &Waker) {
        self.are_absent(absent);
        for now in computers {
            if let Some(computer) = self.computers.iter_mut().find(|computer| computer.name == now.name) {
                if computer.known(now) {
                    computer.away = None;
                    computer.look(waker);
                }
                continue;
            }
            let mut computer = self.taken_up(now);
            computer.look(waker);
            self.computers.push(computer);
        }
    }

    /// The computer the page has a tab for now: as it was left, with what is
    /// written there, or for the first time.
    fn taken_up(&mut self, now: Known) -> Computer {
        match self.elsewhere.iter().position(|computer| computer.name == now.name) {
            Some(at) => {
                let mut computer = self.elsewhere.remove(at);
                computer.known(now);
                computer.away = None;
                computer
            }
            None => Computer::new(now),
        }
    }

    /// Reads every computer's list again.
    pub fn look(&mut self, waker: &Waker) {
        for computer in &mut self.computers {
            computer.look(waker);
        }
    }

    /// Reads the lists of these computers where another page says what their
    /// agents are given: this one need not be shown for that.
    pub fn read_for(&mut self, computers: Vec<Known>, waker: &Waker) {
        for now in computers {
            match self.computers.iter_mut().chain(&mut self.elsewhere).find(|computer| computer.name == now.name) {
                Some(computer) => {
                    computer.known(now);
                    computer.look(waker);
                }
                None => {
                    let mut computer = Computer::new(now);
                    computer.look(waker);
                    self.elsewhere.push(computer);
                }
            }
        }
    }

    /// What each agent of a computer is given of its list, by the agent:
    /// nothing before that computer told it, or where it keeps none.
    pub fn given(&self, computer: &str) -> Vec<(String, Given)> {
        let known = self.computers.iter().chain(&self.elsewhere).find(|known| known.name == computer);
        let Some((computer, told)) = known.and_then(|known| Some((known, known.told.as_ref().filter(|told| told.problem.is_empty())?))) else { return Vec::new() };
        let of = |agent: &told::Agent| match agent.why.is_empty() {
            true => Given::Servers(told.servers.iter().filter(|server| server.used.iter().any(|used| used.agent == agent.id && computer.has(&server.name, used))).map(|server| server.name.clone()).collect()),
            false => Given::No(agent.why.clone()),
        };
        told.agents.iter().map(|agent| (agent.id.clone(), of(agent))).collect()
    }

    /// Settings shows another section, or goes: what is typed is kept as
    /// leaving its field keeps it, no value stays readable, and the rest is
    /// there again when the page is.
    pub fn leave(&mut self, waker: &Waker) {
        self.blur(waker);
        self.put_form_away();
        self.wants = None;
        self.leave_between();
        self.computers.iter_mut().for_each(Computer::close_eyes);
    }

    /// The window is about to quit, and what is on its way would go with it:
    /// what stands typed in a field is sent as leaving the field sends it, and
    /// the answers are waited for till `until`. The keys stay where they are,
    /// for a quit that is called off.
    pub fn settle(&mut self, until: Instant, waker: &Waker) -> Vec<Outcome> {
        let focus = self.focus.clone();
        self.blur_to(focus.as_ref(), waker);
        self.focus = focus;
        let mut outcomes = Vec::new();
        while self.computers.iter().chain(&self.elsewhere).any(Computer::sends) && Instant::now() < until {
            // A program that is started to be tried would only be ended again.
            outcomes.extend(self.take_in(false, waker).1);
            std::thread::sleep(Duration::from_millis(2));
        }
        outcomes
    }

    /// What a quit would take along, of the computers that `of` takes.
    pub fn unkept(&self, of: impl Fn(&str) -> bool) -> Unkept {
        let mut all = Unkept::default();
        self.computers.iter().chain(&self.elsewhere).filter(|computer| of(&computer.name)).for_each(|computer| computer.unkept(&mut all));
        all.servers.sort_unstable();
        all.servers.dedup();
        all
    }

    /// The way to a computer of the page.
    pub fn way_to(&self, computer: &str) -> Option<Connection> {
        self.computers.iter().chain(&self.elsewhere).find(|known| known.name == computer).map(|known| known.connection.clone())
    }

    /// The browser has the page of a sign-in: whether it finds its way back
    /// to the agent by itself.
    pub fn sign_in_opened(&mut self, computer: &str, server: &str, agent: &str, comes_back: bool) {
        let known = self.computers.iter_mut().chain(&mut self.elsewhere).find(|known| known.name == computer);
        if let Some(signing) = known.and_then(|known| known.signing_in_mut(server, agent)) {
            signing.apart = !comes_back;
        }
    }

    pub fn computer(&self) -> Option<&Computer> {
        self.computers.get(self.tab)
    }

    fn computer_mut(&mut self) -> Option<&mut Computer> {
        self.computers.get_mut(self.tab)
    }

    /// Goes to a computer by its name, the one in front where there is none,
    /// and to what is to be shown of it.
    pub fn go_to(&mut self, computer: Option<&str>, show: Show, waker: &Waker) {
        if let Some(at) = computer.and_then(|name| self.computers.iter().position(|known| known.name == name)) {
            self.go_to_tab(at, waker);
        } else if self.between.all && show != Show::List {
            self.go_to_tab(0, waker);
        }
        self.wants = Some(show);
        self.show_wanted(waker);
    }

    fn show_wanted(&mut self, waker: &Waker) {
        if self.computer().is_none_or(Computer::reading) {
            return;
        }
        match self.wants.take() {
            Some(Show::Server(name)) if self.computer().is_some_and(|computer| computer.server(&name).is_some()) => self.choose(Pick::Server(name), waker),
            Some(Show::Add) => self.begin(waker),
            _ => {}
        }
    }

    fn go_to_tab(&mut self, at: usize, waker: &Waker) {
        if at >= self.computers.len() {
            return;
        }
        self.blur(waker);
        self.put_form_away();
        self.wants = None;
        self.leave_all();
        self.tab = at;
        (self.list_top, self.detail_top) = (0, 0);
        if let Some(computer) = self.computer_mut() {
            computer.look(waker);
        }
    }

    /// Chooses a row: what is typed is kept as leaving its field keeps it,
    /// and the form is put away as it is.
    fn choose(&mut self, pick: Pick, waker: &Waker) {
        self.blur(waker);
        self.put_form_away();
        self.detail_top = 0;
        if let Some(computer) = self.computer_mut() {
            computer.choose(pick, waker);
        }
    }

    /// Add a Server…: the form, as it was left where something is written
    /// in it, its text with the keys. Pressed before the computer told its
    /// list, it comes with that.
    fn begin(&mut self, waker: &Waker) {
        if self.computer().is_some_and(Computer::reading) {
            self.wants = Some(Show::Add);
            return;
        }
        self.blur(waker);
        let Some(computer) = self.computer_mut() else { return };
        if computer.told.as_ref().is_none_or(|told| !told.problem.is_empty()) {
            return;
        }
        if computer.form.is_none() {
            let mut form = computer.draft.take().unwrap_or_else(Form::new);
            // It goes to this computer, whatever was ticked in it before.
            form.on = vec![computer.name.clone()];
            computer.form = Some(form);
            self.detail_top = 0;
        }
        self.focus = Some(Spot::Paste);
    }

    fn put_form_away(&mut self) {
        (self.asks, self.env) = (None, None);
        let Some(computer) = self.computer_mut() else { return };
        // One on its way stays till it is answered.
        if computer.adding() {
            return;
        }
        if let Some(mut form) = computer.form.take() {
            form.close_eyes();
            computer.draft = Some(form).filter(Form::written);
            self.detail_top = 0;
        }
        if !matches!(self.focus, Some(Spot::Add | Spot::All | Spot::Tab(_))) {
            self.focus = None;
        }
    }

    fn fields(&self) -> Option<&Fields> {
        let computer = self.computer().filter(|_| !self.all_shown())?;
        match &computer.form {
            Some(form) => form.fields(),
            None => computer.open.as_ref().map(|open| &open.fields),
        }
    }

    fn fields_mut(&mut self) -> Option<&mut Fields> {
        if self.all_shown() {
            return None;
        }
        let computer = self.computer_mut()?;
        match &mut computer.form {
            Some(form) => form.fields_mut(),
            None => computer.open.as_mut().map(|open| &mut open.fields),
        }
    }

    fn forming(&self) -> bool {
        self.computer().is_some_and(|computer| computer.form.is_some())
    }

    /// The one-line field with the keys.
    fn field_mut(&mut self) -> Option<&mut TextField> {
        match self.focus.clone()? {
            Spot::Field(field) => self.fields_mut()?.typed_mut(field).map(|typed| &mut typed.field),
            Spot::Back(agent) => {
                let computer = self.computer_mut()?;
                let server = computer.chosen_server()?.name.clone();
                computer.signing_in_mut(&server, &agent).map(|signing| &mut signing.back)
            }
            _ => None,
        }
    }

    /// Whether what is typed goes into a field of the page.
    pub fn typing(&self) -> bool {
        self.inside.is_some() && self.focus.as_ref().is_some_and(Spot::writes)
    }

    /// Whether Copy is its own: of a field, or of a server's last words.
    pub fn copies(&self) -> bool {
        self.typing() || self.inside.is_some() && self.focus == Some(Spot::Said)
    }

    /// Whether something on it turns while it is looked at.
    pub fn turns(&self) -> bool {
        self.inside.is_some() && self.computers.iter().any(Computer::turns) || self.goes_between()
    }

    /// When it has to be drawn again though nothing happened.
    pub fn wake_at(&self) -> Option<Instant> {
        self.inside.and(self.computer()?.wake_at())
    }

    pub fn select_all(&mut self) {
        match &self.focus {
            Some(Spot::Paste) => {
                if let Some(form) = self.computer_mut().and_then(|computer| computer.form.as_mut()) {
                    form.paste.select_all();
                }
            }
            Some(Spot::Said) => {
                if let Some(open) = self.computer_mut().and_then(|computer| computer.open.as_mut()) {
                    open.said.select_all();
                }
            }
            _ => {
                if let Some(field) = self.field_mut() {
                    field.select_all();
                }
            }
        }
    }

    /// What Copy copies.
    fn selected(&mut self) -> Option<String> {
        match &self.focus {
            Some(Spot::Paste) => self.computer()?.form.as_ref()?.paste.field.selected_text().map(str::to_owned),
            Some(Spot::Said) => self.computer()?.open.as_ref()?.said.field.selected_text().map(str::to_owned),
            // What is dotted is copied by no one: its field is empty then.
            _ => self.field_mut()?.selected_text().map(str::to_owned),
        }
    }

    // --- Answers

    /// Takes in what the computers answered: whether anything changed, and
    /// what the window has to do.
    pub fn poll(&mut self, waker: &Waker) -> (bool, Vec<Outcome>) {
        self.take_in(true, waker)
    }

    /// The same; servers that wait to be tried are started only with `tries`.
    fn take_in(&mut self, tries: bool, waker: &Waker) -> (bool, Vec<Outcome>) {
        let (mut any, mut outcomes, mut went) = (false, Vec::new(), Vec::new());
        let shown = self.inside.filter(|_| !self.all_shown()).map(|_| self.tab);
        // Rows come and go with an answer, and so does the server whose
        // fields these are: the keys stay with what they were in.
        let forming = self.forming();
        let fields = self.fields().map(|fields| fields.own);
        let row = |page: &McpPage, at: usize| page.fields().and_then(|fields| fields.rows.get(at)).map(|row| row.own);
        let keys = self.focus.clone().and_then(|mut focus| focus.row().map(|at| *at)).and_then(|at| row(self, at));
        let asks = self.asks.and_then(|at| row(self, at));
        for (at, computer) in self.computers.iter_mut().chain(&mut self.elsewhere).enumerate() {
            computer.seen = shown == Some(at);
            let (changed, happened) = computer.poll(waker);
            if tries {
                computer.start_tries(waker);
            }
            any |= changed;
            for happened in happened {
                match happened {
                    Happened::Ask { servers, agents } => self.to_ask.push(Asks { computer: computer.name.clone(), agents, servers }),
                    Happened::Browser { server, agent, url } => outcomes.push(Outcome::Browser { computer: computer.name.clone(), server, agent, url }),
                    Happened::Failed(why) => outcomes.push(Outcome::Failed(why)),
                    Happened::Put { server, form, why } => went.push((computer.name.clone(), server, form, why)),
                    Happened::Stays { server, why } => went.push((computer.name.clone(), server, false, Some(why))),
                }
            }
        }
        for (computer, server, form, why) in went {
            self.went(&computer, &server, form, why, &mut outcomes);
        }
        any |= self.take_carried(waker, &mut outcomes);
        if tries {
            any |= self.compare(waker);
        }
        if any {
            let there = |page: &McpPage, own: Option<Own>| page.fields().and_then(|fields| fields.rows.iter().position(|row| Some(row.own) == own));
            if forming && !self.forming() {
                // The form that was added is gone.
                self.detail_top = 0;
                if !matches!(self.focus, Some(Spot::Add | Spot::All | Spot::Tab(_))) {
                    self.focus = None;
                }
            }
            if fields != self.fields().map(|fields| fields.own) {
                (self.asks, self.env) = (None, None);
                if matches!(self.focus, Some(Spot::Field(_) | Spot::Runs(_) | Spot::AddValue | Spot::PasteEnv | Spot::PasteAdd | Spot::PasteCancel)) {
                    self.focus = None;
                }
            }
            self.asks = there(self, asks).filter(|_| self.asks.is_some());
            let at = there(self, keys);
            let gone = self.focus.as_mut().and_then(Spot::row).is_some_and(|row| at.map(|at| *row = at).is_none());
            if gone {
                self.focus = None;
            }
            self.show_wanted(waker);
        }
        (any, outcomes)
    }

    /// The question to ask now, where one came with an answer and is still
    /// to be asked.
    pub fn next_question(&mut self) -> Option<(Asked, Question)> {
        if let Some(question) = self.next_along() {
            return Some((Asked::Along, question));
        }
        while !self.to_ask.is_empty() {
            let mut asks = self.to_ask.remove(0);
            if let Some(told) = self.computers.iter().find(|computer| computer.name == asks.computer).and_then(|computer| computer.told.as_ref()) {
                asks.agents.retain(|id| told.agent(id).is_some_and(|agent| agent.own.is_none()));
                asks.servers.retain(|name| told.server(name).is_some());
            }
            if let Some(mut question) = self.question(&asks) {
                // It comes by itself, a moment after a Return maybe.
                question.unasked();
                return Some((Asked::Own(asks), question));
            }
        }
        None
    }

    /// What a question for agents' own lists says, on the computer it is of.
    pub fn question(&self, asks: &Asks) -> Option<Question> {
        const WORDS: Words = Words { card: "mcp-own", cancel: "dont-add", accept: "add" };
        let computer = self.computers.iter().find(|computer| computer.name == asks.computer)?;
        let told = computer.told.as_ref()?;
        let agents: Vec<&told::Agent> = asks.agents.iter().filter_map(|id| told.agent(id)).collect();
        let asked: Vec<&told::Server> = asks.servers.iter().filter_map(|name| told.server(name)).collect();
        // What an agent has itself it keeps: that does not go into its list.
        let gets = |id: &str, server: &told::Server| server.used.iter().any(|used| used.agent == id && used.switch());
        let servers: Vec<&told::Server> = asked.iter().copied().filter(|server| agents.iter().any(|agent| gets(&agent.id, server))).collect();
        let what = match servers.as_slice() {
            [] => return None,
            [one] => one.name.clone(),
            many => format!("{} servers", many.len()),
        };
        let whose: Vec<String> = agents.iter().map(|agent| format!("{}'s", agent.title)).collect();
        // Which computer's, where there are several.
        let on = if self.computers.len() > 1 { format!(" on {}", computer.place()) } else { String::new() };
        let (title, says) = match agents.as_slice() {
            [] => return None,
            [one] => (format!("Add {what} to {}'s own list{on}?", one.title), "It reads servers only from a list of its own. Moonship adds its entry and changes nothing else there. It then has it outside Moonship, too."),
            _ => (format!("Add {what} to {} own lists{on}?", page::names(&whose)), "They read servers only from a list of their own. Moonship adds its entry and changes nothing else there. They then have it outside Moonship, too."),
        };
        let says = if servers.len() == 1 { says.to_owned() } else { says.replace("its entry", "its entries").replace("has it", "has them").replace("have it", "have them") };
        let mut question = Question::new(WORDS, title, vec![(Tone::Plain, says)], "Add").declining("Don't Add");
        question.block = agents.iter().flat_map(|agent| agent.files.iter().cloned()).collect();
        for agent in &agents {
            let own = asked.iter().filter_map(|server| server.used.iter().find(|used| used.agent == agent.id && !used.theirs.is_empty()));
            let own: Vec<String> = own.map(|used| used.theirs.clone()).collect();
            if !own.is_empty() {
                question.after.push((Tone::Plain, format!("{} keeps its own {}.", agent.title, page::names(&own))));
            }
        }
        let has = |id: &str, what: fn(&told::Server) -> bool| agents.iter().any(|agent| agent.id == id) && servers.iter().any(|server| what(server) && gets(id, server));
        if has("agy", |server| server.headers) {
            question.after.push((Tone::Plain, "Antigravity's file holds the headers as they are. Only you can read it.".into()));
        }
        if has("codex", |server| server.keyed) {
            question.after.push((Tone::Plain, "Codex's file holds the address with its key. Only you can read it.".into()));
        }
        question.after.push((Tone::Plain, "Turn a server off or remove it, and its entry goes.".into()));
        Some(question)
    }

    /// What a person answered to what was asked over the page. Don't Add is an
    /// answer, too: it is kept, and not asked again; Esc is none.
    pub fn answered(&mut self, asked: Asked, said: Said, waker: &Waker) {
        match (asked, said) {
            (Asked::Own(asks), Said::Yes(_) | Said::No) => self.may_write(&asks, said != Said::No, waker),
            (Asked::Remove { computer, server, also }, Said::Yes(ticked)) => {
                self.remove(&computer, &server, waker);
                also.iter().filter(|_| ticked).for_each(|computer| self.remove(computer, &server, waker));
            }
            (Asked::Along, said) => self.along_answered(said, waker),
            _ => {}
        }
    }

    /// Whether Moonship may add its entries to agents' own lists.
    fn may_write(&mut self, asks: &Asks, yes: bool, waker: &Waker) {
        let Some(computer) = self.computers.iter_mut().find(|computer| computer.name == asks.computer) else { return };
        for agent in &asks.agents {
            computer.change(Job::Allow { agent: agent.clone(), yes, servers: asks.servers.clone() }, waker);
        }
    }

    /// What goes with a server that is removed: who has it; and whether it
    /// goes from the computers of `also` as well, which nobody ticked yet.
    pub fn removal(&self, computer: &str, server: &str, also: &[String]) -> Option<Question> {
        const WORDS: Words = Words { card: "mcp-remove", cancel: "cancel", accept: "remove" };
        let computer = self.computers.iter().find(|known| known.name == computer)?;
        let told = computer.told.as_ref()?;
        let server = told.server(server)?;
        let have: Vec<&told::Agent> = told.agents.iter().filter(|agent| server.used.iter().any(|used| used.agent == agent.id && computer.loses(&server.name, used))).collect();
        let names = |of: &[&told::Agent]| page::names(&of.iter().map(|agent| agent.title.clone()).collect::<Vec<_>>());
        let start: Vec<&told::Agent> = have.iter().copied().filter(|agent| AS_THEY_START.contains(&agent.id.as_str())).collect();
        // What it has, once its computer told it whole. Something is always
        // lost for good, so Return never removes one.
        let whole = computer.open.as_ref().filter(|open| open.server == server.name && open.revision.is_some());
        let lost = match whole.map(|open| (open.fields.address, open.fields.rows.iter().all(|row| row.empty()))) {
            None => "Its variables and headers go with it.",
            Some((false, false)) => "Its variables go with it.",
            Some((false, true)) => "Its command goes with it.",
            Some((true, false)) => "Its headers go with it.",
            Some((true, true)) => "Its address goes with it.",
        };
        let mut lines = vec![(Tone::Lost, lost.to_owned())];
        let terminal = match start.len() {
            0 => String::new(),
            1 => format!(" In a Terminal, {} loses it once Moonship starts it again.", names(&start)),
            _ => format!(" In a Terminal, {} lose it once Moonship starts them again.", names(&start)),
        };
        if !have.is_empty() {
            lines.push((Tone::Plain, format!("{} {} it from your next message on.{terminal}", names(&have), if have.len() == 1 { "loses" } else { "lose" })));
        }
        let from = if self.computers.len() > 1 { format!(" from {}", computer.place()) } else { String::new() };
        let mut question = Question::new(WORDS, format!("Remove {}{from}?", server.name), lines, "Remove Server");
        if !also.is_empty() {
            question.check = Some((format!("From {}, too", crate::versions::and(&self.places_of(also))), false));
        }
        Some(question)
    }

    fn remove(&mut self, computer: &str, server: &str, waker: &Waker) {
        if let Some(computer) = self.computers.iter_mut().find(|known| known.name == computer) {
            computer.change(Job::Remove(server.to_owned()), waker);
        }
    }

    // --- Where everything is

    fn lay_out(&self, size: (usize, usize), scale: f64) -> Laid {
        let px = |n: f64| (n * scale).round() as i32;
        let sheet = self.inside.map_or(Rect { x: 0, y: 0, width: size.0 as i32, height: size.1 as i32 }, |place| place.area);
        let mut head = Rect { height: self.inside.map_or(px(56.), |place| place.head), ..sheet };
        let buttons = head_buttons(self.cannot_add());
        let page_head = page::head_at(self.inside.map_or(head, |place| place.head_rect(scale)), &page_head(&buttons), scale);
        // The computers, on a line of their own under the head: a dot where
        // one has something to do.
        let mut tabs = None;
        if self.computers.len() > 1 {
            let of = |computer: &Computer| wide(Style::Message, &computer.title, scale) + px(if self.wants_someone(computer).is_some() { 20. + DOT } else { 20. });
            let widths: Vec<i32> = std::iter::once(wide(Style::Message, ALL, scale) + px(20.)).chain(self.computers.iter().map(of)).collect();
            let (x, y, room) = (sheet.x + px(20.), head.y + head.height + px(4.), sheet.width - px(40.));
            head.height += px(36.);
            let need: i32 = widths.iter().sum::<i32>() + px(4.);
            let share = (need > room).then(|| (room - px(4.)) / widths.len() as i32);
            let mut at = x + px(2.);
            let each: Vec<Rect> = widths
                .iter()
                .map(|natural| {
                    let width = share.map_or(*natural, |share| share.min(*natural));
                    let r = Rect { x: at, y: y + px(2.), width, height: px(24.) };
                    at += width;
                    r
                })
                .collect();
            tabs = Some((Rect { x, y, width: at + px(2.) - x, height: px(28.) }, each));
        }
        let mut body = Rect { x: sheet.x, y: head.y + head.height, width: sheet.width, height: (sheet.height - head.height).max(0) };
        let mut laid = Laid { sheet, page_head, tabs, body, list: None, rows_view: Rect::default(), rows_most: 0, detail_view: body, detail_most: 0, parts: Vec::new(), tips: Vec::new(), scale };
        if self.all_shown() {
            self.lay_out_everywhere(body, scale, &mut laid);
            laid.within(self.list_top, self.detail_top);
            return laid;
        }
        let Some(computer) = self.computer() else { return laid };
        if let Some(why) = &computer.away {
            let again = if computer.is_older() { (Spot::Update(computer.name.clone()), "Update Moonship") } else { (Spot::Again, "Try Again") };
            lay_out_state(&mut laid, body, "", why, vec![(again.0, again.1.to_owned(), Kind::Plain)], scale);
            return laid;
        }
        let Some(told) = &computer.told else {
            // This computer tells its own at once.
            if computer.name != "local" {
                lay_out_state(&mut laid, body, "", &format!("Reading the servers of {}…", computer.title), Vec::new(), scale);
            }
            return laid;
        };
        if !told.problem.is_empty() {
            lay_out_state(&mut laid, body, "", &computer.sentence(&told.problem), vec![(Spot::Again, "Try Again".to_owned(), Kind::Plain)], scale);
            return laid;
        }
        // An agent that keeps a server that went: it is in neither column, so
        // this stands over both.
        if !told.note.is_empty() {
            let line = Rect { x: body.x + px(20.), width: (body.width - px(40.)).max(0), ..body };
            let mut col = Col::new(&mut laid, line, line.y + px(8.), Zone::Fixed, scale);
            col.words(&computer.sentence(&told.note), Style::Message, Ink::Red, 19.);
            let high = (col.y + px(8.) - body.y).min(body.height);
            body = Rect { y: body.y + high, height: body.height - high, ..body };
            (laid.body, laid.detail_view) = (body, body);
        }
        if told.servers.is_empty() && told.found.is_empty() && computer.form.is_none() {
            lay_out_state(&mut laid, body, "No MCP servers yet", &format!("Write a server once, and every agent on {} has it.", computer.place()), vec![(Spot::FirstAdd, ADD.to_owned(), Kind::Plain)], scale);
            return laid;
        }
        // The list, narrower where the page is.
        let narrow = sheet.width < px(NARROW);
        let mut detail = body;
        if !(told.servers.is_empty() && told.found.is_empty()) && !self.between.all {
            let list = Rect { width: px(if narrow { LIST_NARROW } else { LIST }), ..body };
            laid.list = Some(list);
            laid.rows_view = Rect { x: list.x + px(8.), y: list.y + px(8.), width: list.width - px(16.), height: (list.height - px(16.)).max(0) };
            self.lay_out_list(computer, told, narrow, scale, &mut laid);
            detail = Rect { x: list.x + list.width, width: body.width - list.width, ..body };
        }
        laid.detail_view = Rect { x: detail.x + px(18.), y: detail.y + px(1.), width: detail.width - px(18.), height: (detail.height - px(2.)).max(0) };
        // As the form of an account, no wider than a page is read.
        let inner = Rect { x: detail.x + px(24.), y: detail.y + px(18.), width: (detail.width - px(48.)).max(0), height: (detail.height - px(18.)).max(0) };
        let bottom = body.y + body.height;
        if let Some(form) = &computer.form {
            self.lay_out_form(form, inner, bottom, scale, &mut laid);
        } else if is_first(computer, told) {
            self.lay_out_first(computer, told, detail, scale, &mut laid);
        } else {
            match &computer.chosen {
                Some(Pick::Server(name)) => {
                    if let Some(server) = told.server(name) {
                        self.lay_out_server(computer, told, server, inner, scale, &mut laid);
                    }
                }
                Some(Pick::Found(agent, name)) => {
                    if let Some(found) = computer.found(agent, name) {
                        self.lay_out_found(computer, agent, found, inner, scale, &mut laid);
                    }
                }
                None => {}
            }
        }
        laid.within(self.list_top, self.detail_top);
        laid
    }

    /// Whether nothing can be added now: the list is not there to add to.
    fn cannot_add(&self) -> bool {
        self.computer().is_none_or(|computer| computer.away.is_some() || computer.told.as_ref().is_none_or(|told| !told.problem.is_empty()))
    }

    /// The ink of what somebody has to do in a computer's list: a failure
    /// first, then a sign-in.
    fn wants_someone(&self, computer: &Computer) -> Option<Ink> {
        let told = computer.told.as_ref()?;
        let inks: Vec<Ink> = told.servers.iter().filter(|server| computer.tried_since(&server.name).is_none()).map(|server| ink_of(&told.standing(server))).collect();
        [Ink::Red, Ink::Orange].into_iter().find(|ink| inks.contains(ink))
    }

    /// The agents' own servers can be added, none is in the list yet.
    fn lay_out_first(&self, computer: &Computer, told: &Told, detail: Rect, scale: f64, laid: &mut Laid) {
        let place = computer.place();
        let mut whose: Vec<&(String, String)> = Vec::new();
        for of in told.found.iter().flat_map(|found| &found.of) {
            if !whose.contains(&of) {
                whose.push(of);
            }
        }
        // In the order the agents have everywhere, what is none of them last.
        whose.sort_by_key(|(id, _)| told.agents.iter().position(|agent| id.split('@').next() == Some(&agent.id)).unwrap_or(told.agents.len()));
        let whose: Vec<String> = whose.into_iter().map(|(_, title)| title.clone()).collect();
        let (all, can) = (told.found.len(), computer.takeable().len());
        let have = format!("{} {} {all} of {} own.", page::names(&whose), if whose.len() == 1 { "has" } else { "have" }, if whose.len() == 1 { "its" } else { "their" });
        let have = capital(&have);
        let them = if can == 1 { "it" } else { "them" };
        let says = match can {
            0 if all == 1 => format!("{have} It cannot be added here."),
            0 => format!("{have} None of them can be added here."),
            _ if can == all => format!("{have} Add {them} here, and every agent on {place} has {them}."),
            _ => format!("{have} Add {can} of them here, and every agent on {place} has {them}."),
        };
        let mut buttons = vec![(Spot::FirstAdd, ADD.to_owned(), Kind::Plain)];
        if can > 0 {
            let words = match can {
                1 if all == 1 => "Add It".to_owned(),
                1 => "Add 1 Server".to_owned(),
                _ if can == all => format!("Add All {can}"),
                _ => format!("Add {can} Servers"),
            };
            buttons.insert(0, (Spot::TakeAll, words, Kind::Main));
        }
        lay_out_state(laid, detail, "No MCP servers in your list yet", &says, buttons, scale);
    }

    fn lay_out_list(&self, computer: &Computer, told: &Told, narrow: bool, scale: f64, laid: &mut Laid) {
        let px = |n: f64| (n * scale).round() as i32;
        let view = laid.rows_view;
        let mut col = Col::new(laid, view, view.y - self.list_top, Zone::List, scale);
        let caption = |col: &mut Col, text: &str, less: i32| {
            let r = Rect { x: col.x + px(9.), y: col.y, width: col.width - px(18.) - less, height: px(26.) };
            col.put(Part::Words(text.to_owned(), Style::Caption, Ink::Third), r);
        };
        if !told.servers.is_empty() {
            caption(&mut col, "Your List", 0);
            col.y += px(28.);
            for server in &told.servers {
                let (whole, brief, ink, turns) = self.row_says(computer, told, server);
                let r = Rect { x: col.x, y: col.y, width: col.width, height: px(ROW) };
                let room = r.width - px(9. + TILE + 11. + 8.) - if turns || matches!(ink, Ink::Orange | Ink::Red) { px(20.) } else { 0 };
                let fits = wide(Style::Message, &whole, scale) <= room;
                if !fits || wide(Style::Quiet, &server.name, scale) > room {
                    col.laid.tips.push((r, Zone::List, format!("{} · {whole}", server.name)));
                }
                let line = if fits { whole } else { brief };
                col.put(Part::Row { pick: Pick::Server(server.name.clone()), name: server.name.clone(), line, ink, turns, room }, r);
                col.y += px(ROW);
            }
            col.y += px(12.);
        }
        if !told.found.is_empty() {
            let takeable = computer.takeable();
            // The first state has it large beside the list.
            let all = takeable.len() > 1 && !is_first(computer, told);
            let (found, words) = ("Found in Your Agents", "Add All");
            let all_w = look::small_wide(words, scale);
            let under = narrow || px(9.) + wide(Style::Caption, found, scale) + px(8.) + all_w + px(8.) > col.width;
            caption(&mut col, found, if all && !under { all_w + px(8.) } else { 0 });
            if all {
                if under {
                    col.y += px(26.);
                }
                let r = Rect { x: if under { col.x + px(9.) } else { col.x + col.width - px(8.) - all_w }, y: col.y + px(1.), width: all_w, height: px(24.) };
                let off = takeable.iter().all(|(agent, name)| computer.taking(agent, name));
                col.put(Part::Small(Spot::TakeAll, words.into(), off), r);
                if under {
                    col.y += px(4.);
                }
            }
            col.y += px(28.);
            for found in &told.found {
                let Some((agent, _)) = found.of.first() else { continue };
                let r = Rect { x: col.x, y: col.y, width: col.width, height: px(ROW) };
                let taking = computer.taking(agent, &found.name);
                let add_w = look::small_wide("Add", scale);
                // In a narrow list the name has the room: its page has the
                // button.
                let add = !narrow && found.cannot.is_empty() && !taking;
                let room = r.width
                    - px(9. + TILE + 11. + 8.)
                    - if add {
                        add_w + px(8.)
                    } else if taking {
                        px(20.)
                    } else {
                        0
                    };
                let whole = if taking { "Adding…".to_owned() } else { format!("In {}", whose(found)) };
                let fits = wide(Style::Message, &whole, scale) <= room;
                if !fits || wide(Style::Quiet, &found.name, scale) > room {
                    col.laid.tips.push((r, Zone::List, format!("{} · {whole}", found.name)));
                }
                let line = if fits { whole } else { format!("In {}", so_many_agents(found.of.len())) };
                col.put(Part::Row { pick: Pick::Found(agent.clone(), found.name.clone()), name: found.name.clone(), line, ink: Ink::Third, turns: taking, room }, r);
                if add {
                    col.put(Part::Small(Spot::Take(agent.clone(), found.name.clone()), "Add".into(), false), Rect { x: r.x + r.width - px(8.) - add_w, y: r.y + (r.height - px(24.)) / 2, width: add_w, height: px(24.) });
                }
                col.y += px(ROW);
            }
        }
        // The last row ends with the list, not with air under it.
        col.y -= px(20.);
        col.end();
    }

    /// What stands under a server's name in the list, the same said shorter
    /// for where it has no room, and whether it is tried now: what there is
    /// to do, else who has it.
    fn row_says(&self, computer: &Computer, told: &Told, server: &told::Server) -> (String, String, Ink, bool) {
        let one = |words: String, ink: Ink, turns: bool| (words.clone(), words, ink, turns);
        if computer.removing(&server.name) {
            return one("Removing…".into(), Ink::Third, true);
        }
        if computer.tried_since(&server.name).is_some() {
            return one("Trying…".into(), Ink::Third, true);
        }
        let standing = told.standing(server);
        match ink_of(&standing) {
            Ink::Third => {}
            Ink::Orange => return (standing.words(), "Not signed in".into(), Ink::Orange, false),
            ink => return one(standing.words(), ink, false),
        }
        let mut have = Vec::new();
        for agent in &told.agents {
            let Some(used) = server.used.iter().find(|used| used.agent == agent.id) else { continue };
            if computer.has(&server.name, used) {
                have.push(agent.title.clone());
            }
        }
        match have.len() {
            0 => one("No agent".into(), Ink::Third, false),
            n if n == told.agents.len() && n > 1 => one("Every agent".into(), Ink::Third, false),
            n => (page::names(&have), so_many_agents(n), Ink::Third, false),
        }
    }

    /// The head of what is chosen: its tile, its name, a line and its
    /// buttons, on a line of their own where the name would have too little
    /// room. It stays; what is under it scrolls. Gives back the column.
    #[allow(clippy::too_many_arguments)]
    fn lay_out_head<'a>(&self, name: &str, says: (String, Ink, bool), tip: &str, quiet: bool, buttons: Vec<(Spot, String, Kind, bool)>, detail: Rect, scale: f64, laid: &'a mut Laid) -> Col<'a> {
        let px = |n: f64| (n * scale).round() as i32;
        let top = detail.y;
        laid.parts.push((Part::Tile(quiet), Rect { x: detail.x, y: top, width: px(ITEM_TILE), height: px(ITEM_TILE) }, Zone::Fixed));
        let after = detail.x + px(ITEM_TILE + 14.);
        let widths: Vec<i32> = buttons.iter().map(|(_, words, ..)| look::button_wide(words, false, scale)).collect();
        let need: i32 = widths.iter().map(|w| w + px(10.)).sum();
        let wrap = !buttons.is_empty() && after + px(90.) + need > detail.x + detail.width;
        let y = if wrap { top + px(ITEM_TILE + 10.) } else { top + px(8.) };
        // Under the name they begin where it does, else they end at the
        // right.
        let mut x = if wrap { detail.x } else { detail.x + detail.width - need + px(10.) };
        let end = if wrap || buttons.is_empty() { detail.x + detail.width } else { x - px(12.) };
        for ((spot, words, kind, off), width) in buttons.into_iter().zip(widths) {
            let r = Rect { x, y, width: width.min(detail.width), height: px(CONTROL) };
            laid.parts.push((Part::Button(spot, words, kind, off), r, Zone::Fixed));
            x += width + px(10.);
        }
        let room = (end - after).max(0);
        // A long name in as many lines as it takes: a server that was found
        // has it nowhere else.
        let mut extra = 0;
        for (n, line) in wrapped(Style::Dialog, name, room, scale).into_iter().enumerate() {
            extra = px(24.) * n as i32;
            laid.parts.push((Part::Words(line, Style::Dialog, Ink::Label), Rect { x: after, y: top + px(1.) + extra, width: room, height: px(24.) }, Zone::Fixed));
        }
        let (line, ink, turns) = says;
        let mut at = Rect { x: after, y: top + px(26.) + extra, width: room, height: px(18.) };
        if turns {
            laid.parts.push((Part::Spinner, Rect { width: px(14.), ..at }, Zone::Fixed));
            at = Rect { x: at.x + px(20.), width: at.width - px(20.), ..at };
        }
        // Its line is a sentence, and no sentence is cut.
        for (n, line) in wrapped(Style::Message, &line, at.width, scale).into_iter().enumerate() {
            let r = Rect { y: at.y + px(18.) * n as i32, ..at };
            extra += if n > 0 { px(18.) } else { 0 };
            if !tip.is_empty() {
                laid.tips.push((r, Zone::Fixed, tip.to_owned()));
            }
            laid.parts.push((Part::Words(line, Style::Message, ink), r, Zone::Fixed));
        }
        if wrap && extra > 0 {
            for (part, r, _) in &mut laid.parts {
                if matches!(part, Part::Button(..)) {
                    r.y += extra;
                }
            }
        }
        let high = px(ITEM_TILE + 18.) + if wrap { px(CONTROL + 10.) } else { 0 } + extra;
        let under = top + high - px(10.);
        let view = laid.detail_view;
        laid.detail_view = Rect { y: under, height: (view.y + view.height - under).max(0), ..view };
        let from = Rect { y: top + high, ..detail };
        Col::new(laid, from, from.y - self.detail_top, Zone::Detail, scale)
    }

    fn lay_out_server(&self, computer: &Computer, told: &Told, server: &told::Server, detail: Rect, scale: f64, laid: &mut Laid) {
        let px = |n: f64| (n * scale).round() as i32;
        let since = computer.tried_since(&server.name);
        let removing = computer.removing(&server.name);
        let standing = told.standing(server);
        let says = match (removing, since) {
            (true, _) => ("Removing…".to_owned(), Ink::Third, true),
            (_, Some(_)) => ("Trying…".to_owned(), Ink::Third, true),
            _ if standing == Standing::Untried => ("Not tried yet".to_owned(), Ink::Third, false),
            _ => (standing.words(), ink_of(&standing), false),
        };
        let tip = if since.is_some() || server.answered.is_none() || server.unread { String::new() } else { tried_tip(server) };
        let mut buttons = vec![(Spot::Try, try_words(computer, server).to_owned(), Kind::Plain, since.is_some() || removing), (Spot::Remove, "Remove…".to_owned(), Kind::Danger, removing)];
        buttons.retain(|(spot, ..)| !server.unread || *spot == Spot::Remove);
        let mut col = self.lay_out_head(&server.name, says, &tip, false, buttons, detail, scale, laid);
        if let Some(why) = computer.refused(&server.name, &On::Server) {
            col.words(why, Style::Quiet, Ink::Red, 20.);
            col.y += px(12.);
        }
        match since {
            Some(since) if since.elapsed() >= SLOW => {
                let program = server.shown.split(' ').next().unwrap_or_default();
                let says = if !server.address && ["npx", "uvx", "docker"].contains(&program) { format!("The first start can take a while: {program} downloads the server.") } else { "It has a minute to answer.".to_owned() };
                col.words(&says, Style::Message, Ink::Second, 19.);
                col.y += px(12.);
            }
            None if matches!(standing, Standing::Failed | Standing::Unread) => {
                col.words(&computer.failure(&server.why), Style::Quiet, Ink::Label, 20.);
                if let Some(open) = computer.open.as_ref().filter(|open| open.server == server.name && !open.said.field.value.is_empty()) {
                    col.y += px(6.);
                    let high = open.said.height(col.width, scale).min(px(18.) * SAID + px(16.));
                    let r = Rect { x: col.x, y: col.y, width: col.width, height: high };
                    col.put(Part::Said, r);
                    col.y += high;
                }
                col.y += px(18.);
            }
            _ => {}
        }
        self.lay_out_on(&mut col, &server.name);
        col.caption("Used By");
        if told.agents.is_empty() {
            col.words(&format!("No agent was found on {}.", computer.place()), Style::Message, Ink::Third, 19.);
        } else {
            self.lay_out_used(&mut col, computer, told, server);
        }
        col.y += px(20.);
        let open = computer.open.as_ref().filter(|open| open.server == server.name);
        // Its parts are its computer's to tell.
        if let Some(why) = open.and_then(|open| open.why.as_ref()) {
            col.caption("Server");
            col.words(why, Style::Quiet, Ink::Red, 20.);
            col.y += px(16.);
        } else if let Some(open) = open.filter(|open| open.revision.is_some()) {
            col.caption("Server");
            self.lay_out_name(&mut col, &open.fields, None);
            // A sign-in is of the name, too.
            let signed: Vec<String> = told.agents.iter().filter(|agent| server.used.iter().any(|used| used.agent == agent.id && used.signed.iter().any(|(_, signed)| *signed))).map(|agent| agent.title.clone()).collect();
            if open.fields.name.typed() && open.fields.name.text() != server.name && !signed.is_empty() {
                col.note(&format!("With another name, {} {} you to sign in again.", page::names(&signed), if signed.len() == 1 { "asks" } else { "ask" }), Ink::Second);
            }
            self.lay_out_runs(&mut col, &open.fields, true);
            self.lay_out_values(&mut col, &open.fields);
            col.y += px(16.);
        }
        if !server.tools.is_empty() && since.is_none() {
            let open = computer.open.as_ref().is_some_and(|open| open.tools);
            let r = Rect { x: col.x, y: col.y, width: col.width, height: px(CONTROL) };
            col.put(Part::Tools(server.tools.len(), open), r);
            col.y += px(CONTROL + 4.);
            if open {
                let widest = server.tools.iter().map(|tool| wide(Style::Mono, &tool.name, scale)).max().unwrap_or_default();
                let name_w = widest.min(col.width * 45 / 100);
                for tool in &server.tools {
                    let r = Rect { x: col.x + px(20.), y: col.y, width: name_w, height: px(TOOL) };
                    let about = Rect { x: r.x + name_w + px(14.), width: (col.width - px(34.) - name_w).max(0), ..r };
                    col.put(Part::Words(tool.name.clone(), Style::Mono, Ink::Label), r);
                    col.put(Part::Words(tool.about.clone(), Style::Message, Ink::Second), about);
                    if wide(Style::Mono, &tool.name, scale) > r.width || wide(Style::Message, &tool.about, scale) > about.width {
                        let tip = if tool.about.is_empty() { tool.name.clone() } else { format!("{} · {}", tool.name, tool.about) };
                        col.laid.tips.push((Rect { width: col.width, ..r }, Zone::Detail, tip));
                    }
                    col.y += px(TOOL);
                }
            }
            col.y += px(12.);
        }
        col.words(&format!("Kept on {}, in a file only you can read.", computer.place()), Style::Message, Ink::Third, 19.);
        col.end();
    }

    /// A row for each agent, and what a change does.
    fn lay_out_used(&self, col: &mut Col, computer: &Computer, told: &Told, server: &told::Server) {
        let scale = col.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let name_x = col.x + px(AGENT + 10.);
        let names = told.agents.iter().map(|agent| wide(Style::Entry, &agent.title, scale)).max().unwrap_or_default();
        let line_x = (col.x + px(LABEL)).max(name_x + names + px(14.));
        let right = col.x + col.width;
        // All rows alike: the line beside the name, or under it.
        let beside = right - px(scale::SWITCH.0 + 10.) - line_x >= px(LINE);
        for agent in &told.agents {
            let Some(used) = server.used.iter().find(|used| used.agent == agent.id) else { continue };
            let mut says = self.agent_says(computer, told, server, agent, used);
            let mut end = right - if says.switch.is_some() { px(scale::SWITCH.0 + 10.) } else { 0 };
            let button = says.button.clone().map(|(spot, words)| (spot, words, look::button_wide(words, false, scale)));
            let x = if beside { line_x } else { name_x };
            // A button beside the line, but not in its place.
            let below = button.as_ref().is_some_and(|(.., w)| end - px(10.) - w - x < px(LINE).min(wide(Style::Message, &says.line, scale)));
            let mut at = None;
            if let Some((spot, words, w)) = button {
                if !below {
                    end -= w;
                }
                at = Some((spot, words, w, end));
                if !below {
                    end -= px(10.);
                }
            }
            let mut lines = wrapped(Style::Message, &says.line, (end - x).max(px(40.)), scale);
            if lines.len() > 2
                && let Some(brief) = says.brief.take()
            {
                lines = wrapped(Style::Message, &brief, (end - x).max(px(40.)), scale);
                says.tip = std::mem::take(&mut says.line);
            }
            let high = px(16.) * lines.len() as i32;
            let row = if beside { px(USED).max(high + px(14.)) } else { px(USED).max(px(18.) + high + px(12.)) };
            let y = col.y;
            // All of it in the middle of the row; over its lines the name
            // has the first.
            let middle = |high: i32| y + (row - high) / 2;
            let first = if beside { Rect { x: col.x, y, width: col.width, height: row } } else { Rect { x: col.x, y: middle(px(18.) + high), width: col.width, height: px(18.) } };
            col.put(Part::Agent(agent.id.clone()), Rect { x: col.x, y: middle(px(AGENT)), width: px(AGENT), height: px(AGENT) });
            let name = Rect { x: name_x, width: if beside { line_x - name_x - px(8.) } else { end - name_x }, ..first };
            if wide(Style::Entry, &agent.title, scale) > name.width {
                col.laid.tips.push((name, Zone::Detail, agent.title.clone()));
            }
            col.put(Part::Words(agent.title.clone(), Style::Entry, Ink::Label), name);
            let from = if beside { middle(high) } else { first.y + first.height };
            for (n, line) in lines.iter().enumerate() {
                let r = Rect { x, y: from + px(16.) * n as i32, width: end - x, height: px(16.) };
                col.put(Part::Words(line.clone(), Style::Message, says.ink), r);
                if !says.tip.is_empty() {
                    col.laid.tips.push((r, Zone::Detail, says.tip.clone()));
                }
            }
            if let Some(on) = says.switch {
                let r = look::switch_at(right, y + row / 2, scale);
                col.put(Part::Switch(agent.id.clone(), on), r);
            }
            col.y += row;
            if let Some((spot, words, w, left)) = at {
                let r = if below { Rect { x, y: col.y, width: w.min(right - x), height: px(CONTROL) } } else { Rect { x: left, y: middle(px(CONTROL)), width: w, height: px(CONTROL) } };
                col.put(Part::Button(spot, words.to_owned(), Kind::Plain, false), r);
                if below {
                    col.y += px(CONTROL + 8.);
                }
            }
            self.lay_out_back(col, computer, server, agent, x);
        }
        col.y += px(6.);
        if server.answered == Some(mcp_list::Answered::SignIn) && told.agents.iter().any(|agent| agent.signs == told::Signs::Here && agent.why.is_empty() && agent.profiles.len() > 1) {
            col.words("Each profile signs in for itself.", Style::Message, Ink::Third, 19.);
        }
        col.words(&changes_say(told), Style::Message, Ink::Third, 19.);
    }

    /// Where the address the browser ended on is pasted, while it is waited
    /// for: once that took a while, or where it cannot come back by itself.
    fn lay_out_back(&self, col: &mut Col, computer: &Computer, server: &told::Server, agent: &told::Agent, x: i32) {
        let Some(signing) = computer.signing_in(&server.name, &agent.id).filter(|signing| signing.step == Step::Waiting && (signing.apart || signing.since.elapsed() >= BACK)) else { return };
        let (scale, right) = (col.scale, col.x + col.width);
        let px = |n: f64| (n * scale).round() as i32;
        col.lines(x, right - x, "If the browser ends on a page that does not open, paste its address here:", Style::Message, Ink::Second, 19.);
        col.y += px(4.);
        // Finish beside the field, or under it where that would be too short
        // to see an address in.
        let finish = look::button_wide("Finish", false, scale);
        let beside = right - x - finish - px(8.);
        let field = Rect { x, y: col.y, width: if beside < px(PAIR) { right - x } else { beside }, height: px(CONTROL) };
        col.put(Part::Back(agent.id.clone()), field);
        let mut button = Rect { x: right - finish, width: finish, ..field };
        if beside < px(PAIR) {
            col.y += px(CONTROL + 6.);
            button = Rect { x, y: col.y, ..button };
        }
        col.put(Part::Button(Spot::Finish(agent.id.clone()), "Finish".into(), Kind::Plain, false), button);
        col.y += px(CONTROL + 6.);
        if let Some(why) = &signing.refused {
            col.lines(x, right - x, why, Style::Message, Ink::Red, 19.);
        }
        col.y += px(6.);
    }

    /// What an agent's row says: what there is to do before where it is.
    fn agent_says(&self, computer: &Computer, told: &Told, server: &told::Server, agent: &told::Agent, used: &told::Used) -> AgentSays {
        let says = |line: &str, ink: Ink| AgentSays { line: line.to_owned(), brief: None, ink, tip: String::new(), switch: None, button: None };
        if !agent.why.is_empty() {
            return says(&agent.why, Ink::Third);
        }
        if !used.theirs.is_empty() {
            return AgentSays { tip: format!("Remove it in {}, and it gets the one from your list.", agent.title), ..says(&format!("Uses its own “{}”", used.theirs), Ink::Third) };
        }
        if used.fixed {
            // What would come of it stands after the reason itself.
            return AgentSays { brief: used.why.rsplit_once(", which ").map(|(why, _)| why.to_owned()), ..says(&used.why, Ink::Third) };
        }
        let (on, pending) = computer.switched(&server.name, used);
        let switched = |line: &str, ink: Ink| AgentSays { switch: Some(on), ..says(line, ink) };
        if let Some(why) = computer.refused(&server.name, &On::Agent(agent.id.clone())) {
            return switched(why, Ink::Red);
        }
        if pending {
            return switched(if on && agent.how == How::Own { "Adding…" } else { "" }, Ink::Third);
        }
        // Also of one that is off: an agent whose list could not be changed
        // still has it.
        if !used.why.is_empty() {
            return AgentSays { button: (!used.copy.is_empty()).then(|| (Spot::CopyCommand(agent.id.clone()), "Copy Command")), ..switched(&computer.sentence(&used.why), Ink::Red) };
        }
        if !on {
            return switched("", Ink::Third);
        }
        let outside = "In its own list, so also outside Moonship";
        if server.answered == Some(mcp_list::Answered::SignIn) {
            let sign_in = Some((Spot::SignIn(agent.id.clone()), "Sign In"));
            match computer.signing_in(&server.name, &agent.id).map(|signing| &signing.step) {
                Some(Step::Asking) => return switched("Asking where to sign in…", Ink::Third),
                Some(Step::Waiting) => return AgentSays { button: Some((Spot::CancelSignIn(agent.id.clone()), "Cancel")), ..switched("Waiting for your browser…", Ink::Second) },
                Some(Step::Ended(why)) => return AgentSays { button: sign_in, ..switched(why, Ink::Red) },
                None => {}
            }
            let tip = if used.written { outside } else { "" };
            let (line, ink, button) = match &agent.signs {
                told::Signs::Itself => ("Signs in for itself".to_owned(), Ink::Third, None),
                told::Signs::There(word) => (format!("Sign in there: {word} in its Terminal"), Ink::Third, None),
                told::Signs::Here => {
                    let unsigned = told.unsigned(server, &agent.id);
                    if used.signed.is_empty() && computer.asks_signed(&server.name) {
                        return AgentSays { tip: tip.to_owned(), button: sign_in, ..switched("Checking its sign-in…", Ink::Third) };
                    }
                    let called = |wants: bool| page::names(&agent.profiles.iter().filter(|(id, _)| unsigned.contains(id) == wants).map(|(id, name)| profile_name(agent, id, name)).collect::<Vec<_>>());
                    if unsigned.is_empty() {
                        ("Signed in".to_owned(), Ink::Third, None)
                    } else if unsigned.len() == agent.profiles.len() {
                        ("Not signed in".to_owned(), Ink::Orange, sign_in)
                    } else {
                        (format!("Signed in on {}, not on {}", called(false), called(true)), Ink::Third, sign_in)
                    }
                }
            };
            return AgentSays { tip: tip.to_owned(), button, ..switched(&line, ink) };
        }
        switched(if used.written { outside } else { "" }, Ink::Third)
    }

    /// The field of a name, and what is wrong with it.
    fn lay_out_name(&self, col: &mut Col, fields: &Fields, taken: Option<&str>) {
        col.label("Name");
        let r = Rect { width: col.px(260.).min(col.value_w), ..col.value() };
        self.lay_out_field(col, Field::Name, r, None, fields.refused(Field::Name).or(taken));
    }

    /// What it runs: a choice of the two, where `both`, and its field, with
    /// an eye where a key stands in it.
    fn lay_out_runs(&self, col: &mut Col, fields: &Fields, both: bool) {
        if both {
            col.label("Runs");
            let r = col.value();
            col.put(Part::Runs(fields.address), r);
            col.y += col.px(CONTROL + 8.);
        }
        col.label(if fields.address { "Address" } else { "Command" });
        let (field, r) = (fields.runs(), col.value());
        self.lay_out_field(col, field, r, fields.eye(field), fields.refused(field));
    }

    fn lay_out_field(&self, col: &mut Col, field: Field, r: Rect, eye: Option<bool>, why: Option<&str>) {
        col.put(Part::Field(field), r);
        if let Some(open) = eye {
            col.put(Part::Eye(field, open), eye_at(r, col.scale));
        }
        if !self.forming() && self.computer().and_then(Computer::saved) == Some(field) {
            // Beside a short field, in a long one's end.
            let w = super::card::saved_wide(col.scale);
            let x = r.x + r.width + col.px(10.);
            let end = if eye.is_some() { col.px(28.) } else { 0 };
            let x = if x + w <= col.value_x + col.value_w { x } else { r.x + r.width - end - w - col.px(6.) };
            col.put(Part::Saved, Rect { x, width: w, ..r });
        }
        col.y += col.px(CONTROL + 8.);
        if let Some(why) = why {
            col.y -= col.px(4.);
            col.note(why, Ink::Red);
        }
    }

    /// The variables or headers as rows: its name, its value beside it or,
    /// where that would show too little of either, under it, dotted with an
    /// eye where it looks like a key, and an ×; under one what is wrong with
    /// it, or what its × asks; and what adds another.
    fn lay_out_values(&self, col: &mut Col, fields: &Fields) {
        let scale = col.scale;
        let px = |n: f64| (n * scale).round() as i32;
        col.label(if fields.address { "Headers" } else { "Variables" });
        let (gap, cross) = (px(6.), px(26.));
        let widest = fields.rows.iter().map(|row| wide(Style::Mono, row.name.text(), scale) + px(24.)).max().unwrap_or_default();
        let whole = col.value();
        let beside = px(130.).max(whole.width * 34 / 100).max(widest.min(whole.width * 45 / 100)).min(whole.width / 2);
        let over = whole.width - beside - 2 * gap - cross < px(PAIR);
        let name_w = if over { (whole.width - gap - cross).max(0) } else { beside };
        let saved = self.computer().and_then(Computer::saved).filter(|_| !self.forming());
        for at in 0..fields.rows.len() {
            let line = col.value();
            let name = Rect { width: name_w, ..line };
            let value = if over { Rect { y: name.y + px(CONTROL + 4.), ..name } } else { Rect { x: name.x + name_w + gap, width: (line.width - name_w - 2 * gap - cross).max(0), ..line } };
            col.put(Part::Field(Field::ValueName(at)), name);
            col.put(Part::Field(Field::Value(at)), value);
            let eye = fields.eye(Field::Value(at));
            if let Some(open) = eye {
                col.put(Part::Eye(Field::Value(at), open), eye_at(value, scale));
            }
            for (field, r, end) in [(Field::ValueName(at), name, 0), (Field::Value(at), value, if eye.is_some() { px(28.) } else { 0 })] {
                if saved == Some(field) {
                    let w = super::card::saved_wide(scale);
                    col.put(Part::Saved, Rect { x: r.x + r.width - end - w - px(6.), width: w, ..r });
                }
            }
            col.put(Part::Cross(at), Rect { x: line.x + line.width - cross, width: cross, ..line });
            col.y = value.y + px(CONTROL) + gap;
            if self.asks == Some(at) {
                let (keep, remove) = (look::small_wide("Keep", scale), look::small_wide("Remove", scale));
                let asks = wide(Style::Note, "Remove this key?", scale);
                let mut r = Rect { x: line.x, y: col.y - px(2.), width: asks, height: px(24.) };
                // At the right, or over its answers where it has no room
                // beside them.
                let need = asks + px(8.) + remove + gap + keep;
                if need <= line.width {
                    r.x = line.x + line.width - need;
                }
                col.put(Part::Words("Remove this key?".into(), Style::Note, Ink::Second), r);
                r = if need <= line.width { Rect { x: r.x + asks + px(8.), ..r } } else { Rect { y: r.y + px(24.), ..r } };
                col.put(Part::Small(Spot::CrossRemove(at), "Remove".into(), false), Rect { width: remove, ..r });
                col.put(Part::Small(Spot::CrossKeep(at), "Keep".into(), false), Rect { x: r.x + remove + gap, width: keep, ..r });
                col.y = r.y + px(32.);
            }
            for field in [Field::ValueName(at), Field::Value(at)] {
                if let Some(why) = fields.refused(field) {
                    col.y -= px(2.);
                    col.note(why, Ink::Red);
                }
            }
            // The next pair stands apart from this one.
            col.y += px(if over { 6. } else { 0. });
        }
        let add = if fields.address { "Add Header" } else { "Add Variable" };
        let add_w = look::button_wide(add, true, scale);
        let line = col.value();
        col.put(Part::Button(Spot::AddValue, add.into(), Kind::Plain, false), Rect { width: add_w, ..line });
        // A .env file has variables, never headers.
        if !fields.address {
            let paste_w = look::button_wide(PASTE_ENV, false, scale);
            let mut r = Rect { x: line.x + add_w + px(8.), width: paste_w, ..line };
            if r.x + r.width > line.x + line.width {
                r = Rect { x: line.x, y: line.y + px(CONTROL) + gap, ..r };
                col.y += px(CONTROL) + gap;
            }
            col.put(Part::Button(Spot::PasteEnv, PASTE_ENV.into(), Kind::Plain, false), r);
        }
        col.y += px(CONTROL + 8.);
        if let Some((found, _)) = self.env.as_ref().and_then(Copied::found) {
            let says = match found.len() {
                0 => "The clipboard holds no NAME=value lines. Copy the lines of a .env file, then press Paste .env… again.".to_owned(),
                n => {
                    let shown = found.iter().take(8).map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(", ");
                    let more = if n > 8 { format!(" and {} more", n - 8) } else { String::new() };
                    format!("Found {n} {} on the clipboard: {shown}{more}.", if n == 1 { "variable" } else { "variables" })
                }
            };
            col.note(&says, Ink::Second);
            let mut r = col.value();
            if !found.is_empty() {
                let words = if found.len() == 1 { "Add 1 Variable".to_owned() } else { format!("Add {} Variables", found.len()) };
                r.width = look::button_wide(&words, false, scale);
                col.put(Part::Button(Spot::PasteAdd, words, Kind::Plain, false), r);
                r.x += r.width + px(8.);
            }
            let words = if found.is_empty() { "Close" } else { "Cancel" };
            r.width = look::button_wide(words, false, scale);
            col.put(Part::Button(Spot::PasteCancel, words.into(), Kind::Quiet, false), r);
            col.y += px(CONTROL + 8.);
        }
    }

    /// One of an agent's own, to be read: whose it is, what it runs, the
    /// names of its values.
    fn lay_out_found(&self, computer: &Computer, agent: &str, found: &told::Found, detail: Rect, scale: f64, laid: &mut Laid) {
        let px = |n: f64| (n * scale).round() as i32;
        let taking = computer.taking(agent, &found.name);
        let buttons = if found.cannot.is_empty() { vec![(Spot::Take(agent.to_owned(), found.name.clone()), if taking { "Adding…".to_owned() } else { "Add to the List".to_owned() }, Kind::Main, taking)] } else { Vec::new() };
        let mut col = self.lay_out_head(&found.name, (format!("In {}", whose(found)), Ink::Third, false), "", true, buttons, detail, scale, laid);
        if let Some(why) = computer.refused(&found.name, &On::Found) {
            col.words(why, Style::Quiet, Ink::Red, 20.);
            col.y += px(12.);
        }
        if !found.cannot.is_empty() {
            col.words(&mcp_list::not_added(&found.cannot), Style::Quiet, Ink::Label, 20.);
            col.y += px(12.);
        }
        col.label(if found.address { "Address" } else { "Command" });
        col.reads(&found.shown, col.value_w);
        col.y += px(CONTROL + 8.);
        if !found.names.is_empty() {
            col.label(if found.address { "Headers" } else { "Variables" });
            // Each value beside its name, or under it where that is long: as
            // the fields of a server of the list have them.
            let widest = found.names.iter().map(|name| wide(Style::Mono, name, scale)).max().unwrap_or_default();
            let (from, dots) = (widest + px(14.), wide(Style::Mono, DOTS, scale) + 1);
            let beside = from + dots <= col.value_w;
            for name in &found.names {
                col.reads(name, if beside { widest } else { col.value_w });
                if !beside {
                    col.y += px(20.);
                }
                let r = Rect { x: col.value_x + if beside { from } else { 0 }, y: col.y + px(4.), width: dots, height: px(20.) };
                col.put(Part::Words(DOTS.into(), Style::Mono, Ink::Third), r);
                col.y += px(CONTROL);
            }
            col.y += px(8.);
        }
        col.y += px(4.);
        col.words(&format!("It stays as it is in {}.", whose(found)), Style::Message, Ink::Third, 19.);
        col.end();
    }

    // --- What a person does

    /// Takes an event of the page's place.
    pub fn input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        let laid = self.lay_out(size, scale);
        (self.list_top, self.detail_top) = (self.list_top.min(laid.rows_most), self.detail_top.min(laid.detail_most));
        let had = self.focus.clone();
        let outcome = self.take(view, event, &laid, scale);
        // What is looked at now may be on several computers.
        self.compare(&view.waker());
        // What the keys went to comes into sight, where it is now.
        if self.focus != had
            && let Some(focus) = self.focus.clone()
        {
            let laid = self.lay_out(size, scale);
            self.reveal(&laid, &focus);
        }
        outcome
    }

    fn take(&mut self, view: View, event: &Event, laid: &Laid, scale: f64) -> Outcome {
        let waker = view.waker();
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => return self.key(view, key, laid),
            Event::Text(text) => self.write(text, false, &waker),
            Event::Paste(text) => self.write(text, true, &waker),
            Event::Marked { text, selected } => {
                let field = match self.focus {
                    Some(Spot::Paste) => self.computer_mut().and_then(|computer| computer.form.as_mut()).map(|form| &mut form.paste.field),
                    _ => self.field_mut(),
                };
                if let Some(field) = field {
                    field.composing.clone_from(text);
                    field.composing_cursor = *selected;
                }
            }
            Event::Copy => {
                if let Some(words) = self.selected() {
                    let _ = view.set_pasteboard_text(&words);
                }
            }
            Event::Scroll(scroll) => {
                let by = if scroll.precise { scroll.dy } else { scroll.dy * ROW * scale };
                let over = laid.parts.iter().find(|(part, r, _)| matches!(part, Part::Paste | Part::Said) && r.contains(scroll.x, scroll.y)).map(|(part, r, _)| (part.clone(), *r));
                // A long text scrolls in its field first.
                if let Some((part, r)) = over
                    && let Some(editor) = self.computer().and_then(|computer| if part == Part::Paste { computer.form.as_ref().map(|form| &form.paste) } else { computer.open.as_ref().map(|open| &open.said) })
                    && editor.overflows(r, scale)
                {
                    editor.scroll(if scroll.precise { scroll.dy / scale } else { scroll.dy * 3. }, scroll.precise, r, scale);
                } else if laid.detail_view.contains(scroll.x, scroll.y) {
                    self.detail_top = (self.detail_top - by.round() as i32).clamp(0, laid.detail_most);
                } else if laid.rows_view.contains(scroll.x, scroll.y) {
                    self.list_top = (self.list_top - by.round() as i32).clamp(0, laid.rows_most);
                }
            }
            Event::Left => (self.hover, self.held, self.over) = (None, None, None),
            Event::Mouse(mouse) => return self.pointer(view, mouse, laid),
            _ => {}
        }
        Outcome::Stay
    }

    /// What is typed or pasted goes where the keys are.
    fn write(&mut self, text: &str, pasted: bool, waker: &Waker) {
        if self.form_goes() {
            return;
        }
        match self.focus.clone() {
            Some(Spot::Paste) => {
                let Some(form) = self.computer_mut().and_then(|computer| computer.form.as_mut()) else { return };
                form.paste.field.clear_composing();
                let fits = form.paste.insert(text);
                form.read(pasted);
                if !fits {
                    form.refuse("That is too long: Moonship reads up to 256 KB here.".into());
                }
            }
            Some(Spot::Field(Field::ValueName(at))) if pasted && self.paste_rows(at, text, waker) => {}
            Some(Spot::Field(field)) => {
                if let Some(fields) = self.fields_mut() {
                    let mut refused = None;
                    if let Some(typed) = fields.typed_mut(field) {
                        typed.field.clear_composing();
                        if pasted && matches!(field, Field::Value(_)) {
                            refused = typed.field.paste_value(text).err();
                        } else {
                            typed.field.insert(text, pasted);
                        }
                    }
                    match refused {
                        Some(why) => fields.refuse(field, why),
                        None => fields.clear(field),
                    }
                }
            }
            Some(Spot::Back(_)) => {
                if let Some(field) = self.field_mut() {
                    field.clear_composing();
                    field.insert(text, pasted);
                }
            }
            _ => {}
        }
    }

    fn pointer(&mut self, view: View, mouse: &Mouse, laid: &Laid) -> Outcome {
        let (x, y, scale) = (mouse.x, mouse.y, laid.scale);
        let spot = laid.at(x, y);
        match mouse.kind {
            MouseKind::Moved => {
                window::set_pointer(match &spot {
                    Some(spot) if spot.writes() || *spot == Spot::Said => Pointer::Text,
                    Some(_) => Pointer::Link,
                    None => Pointer::Arrow,
                });
                let tip = page::tip_at(&laid.page_head.spots, x as i32, y as i32).or_else(|| self.tip_at(laid, spot.as_ref(), x, y));
                if tip != self.tip {
                    view.tool_tip(tip.as_deref());
                    self.tip = tip;
                }
                self.hover = spot;
                self.over = [Zone::List, Zone::Detail].into_iter().find(|zone| laid.view(*zone).contains(x, y));
            }
            MouseKind::Down if laid.page_head.unseen(x, y) => {}
            // A row's menu, as everywhere: the row is chosen first.
            MouseKind::Down if mouse.second() => {
                self.held = None;
                if let Some(Spot::Row(pick)) = spot {
                    self.choose(pick, &view.waker());
                    return Outcome::Row;
                }
            }
            MouseKind::Down if mouse.button == 0 => {
                if self.focus.is_some() && self.focus != spot {
                    self.blur_to(spot.as_ref(), &view.waker());
                }
                match &spot {
                    Some(Spot::Paste | Spot::Said) => {
                        self.focus = spot.clone();
                        self.editor(laid, |editor, r| editor.mouse(mouse, r, scale));
                    }
                    Some(at) if at.writes() => {
                        self.focus = spot.clone();
                        let r = laid.rect(at).map(|r| self.text_rect(at, r, scale));
                        let style = style_of(at);
                        if let (Some(r), Some(field)) = (r, self.field_mut()) {
                            field.pointer_in(style, mouse, r, scale);
                        }
                    }
                    Some(at) => {
                        self.focus = None;
                        self.held = spot.clone();
                        // A menu opens on the press, as everywhere.
                        if matches!(at, Spot::HeadMore | Spot::SignIn(_)) {
                            self.held = None;
                            return self.press(at.clone(), laid, view);
                        }
                    }
                    None => self.focus = None,
                }
            }
            MouseKind::Dragged | MouseKind::Up => {
                match self.focus.clone() {
                    Some(Spot::Paste | Spot::Said) => self.editor(laid, |editor, r| editor.mouse(mouse, r, scale)),
                    Some(at) if at.writes() => {
                        let r = laid.rect(&at).map(|r| self.text_rect(&at, r, scale));
                        if let (Some(r), Some(field)) = (r, self.field_mut()) {
                            field.pointer_in(style_of(&at), mouse, r, scale);
                        }
                    }
                    _ => {}
                }
                if mouse.kind == MouseKind::Up
                    && mouse.button == 0
                    && let Some(held) = self.held.take().filter(|held| Some(held) == spot.as_ref())
                {
                    return self.press(held, laid, view);
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    /// The text with the keys, in its place.
    fn editor(&mut self, laid: &Laid, take: impl FnOnce(&mut super::multiline::Editor, Rect) -> bool) {
        let Some(focus) = self.focus.clone() else { return };
        let Some(r) = laid.rect(&focus) else { return };
        let Some(computer) = self.computer_mut() else { return };
        let editor = match focus {
            Spot::Paste => computer.form.as_mut().map(|form| &mut form.paste),
            Spot::Said => computer.open.as_mut().map(|open| &mut open.said),
            _ => None,
        };
        if let Some(editor) = editor {
            take(editor, r);
        }
    }

    /// Where the words of a field stand in it: before its eye.
    fn text_rect(&self, spot: &Spot, r: Rect, scale: f64) -> Rect {
        let px = |n: f64| (n * scale).round() as i32;
        let eye = if let Spot::Field(field) = spot { self.fields().and_then(|fields| fields.eye(*field)) } else { None };
        Rect { x: r.x + px(10.), width: (r.width - px(if eye.is_some() { 42. } else { 20. })).max(0), ..r }
    }

    /// What `field` shows while nobody writes in it: what stands there, but
    /// for a key in it whose eye is closed.
    fn rests_as(&self, field: Field) -> Option<String> {
        let fields = self.fields()?;
        let dotted = (field == fields.runs() && !fields.open).then(|| fields.dotted()).flatten();
        dotted.or_else(|| Some(fields.typed(field)?.field.value.clone()))
    }

    /// What is under the pointer says, where a tip has something to say.
    fn tip_at(&self, laid: &Laid, spot: Option<&Spot>, x: f64, y: f64) -> Option<String> {
        let named = |at: &usize| self.fields().and_then(|fields| fields.rows.get(*at)).map(|row| row.name.text().to_owned()).filter(|name| !name.is_empty());
        match spot {
            Some(Spot::Eye(field)) => {
                let open = self.fields().and_then(|fields| fields.eye(*field)).unwrap_or_default();
                let what = if matches!(field, Field::Value(_)) { "value" } else { "key" };
                return Some(format!("{} its {what}", if open { "Hide" } else { "Show" }));
            }
            Some(Spot::Cross(at)) => return Some(named(at).map_or_else(|| "Remove this row".into(), |name| format!("Remove {name}"))),
            // A field that shows only the beginning of what it says.
            Some(Spot::Field(field)) if self.focus.as_ref() != spot => {
                let (text, r) = (self.rests_as(*field)?.trim().to_owned(), laid.rect(spot?)?);
                return (wide(style_of(spot?), &text, laid.scale) > self.text_rect(spot?, r, laid.scale).width).then_some(text);
            }
            Some(Spot::Use(agent)) => {
                let title = self.computer()?.told.as_ref()?.agent(agent)?.title.clone();
                return Some(title);
            }
            _ => {}
        }
        laid.tips.iter().rev().find(|(r, zone, _)| r.contains(x, y) && laid.view(*zone).contains(x, y)).map(|(.., tip)| tip.clone())
    }

    fn key(&mut self, view: View, key: &Key, laid: &Laid) -> Outcome {
        self.held = None;
        let waker = view.waker();
        let focus = self.focus.clone();
        let writes = focus.as_ref().is_some_and(Spot::writes);
        let shift = key.modifiers & modifiers::SHIFT != 0;
        if writes && key.composing {
            self.edit(view, key, laid);
            return Outcome::Stay;
        }
        match key.code {
            0x35 if !key.repeat => return self.escape(&waker),
            0x35 => {}
            0x30 => self.tab(laid, shift, &waker),
            // Return in the form's text adds; with Shift or Option it is a
            // new line there.
            0x24 | 0x4c if focus == Some(Spot::Paste) && key.modifiers & (modifiers::SHIFT | modifiers::OPTION) == 0 => self.save(&waker),
            0x24 | 0x4c if matches!(focus, Some(Spot::Field(_) | Spot::Back(_))) => self.enter(&waker),
            _ if writes => self.edit(view, key, laid),
            _ if focus == Some(Spot::Said) && self.reads_key(key) => self.edit(view, key, laid),
            0x7b..=0x7e if self.among_cells(key.code, laid) => {}
            // Up and down the list, where no field has the keys.
            0x7e | 0x7d if !self.forming() => self.step(key.code == 0x7d, laid, &waker),
            0x24 | 0x4c | 0x31 if !key.repeat => match focus {
                Some(spot) => return self.press(spot, laid, view),
                None if self.forming() && key.code != 0x31 => self.save(&waker),
                None => {}
            },
            _ => {}
        }
        Outcome::Stay
    }

    /// Whether a key only reads the server's last words: goes through them,
    /// takes all of them or copies.
    fn reads_key(&self, key: &Key) -> bool {
        let primary = key.modifiers & if cfg!(target_os = "linux") { modifiers::CONTROL } else { modifiers::COMMAND } != 0;
        matches!(key.code, 0x7b | 0x7c | 0x7d | 0x7e | 0x73 | 0x77) || primary && matches!(key.base.to_ascii_lowercase().as_str(), "a" | "c")
    }

    /// Whether the form is on its way: what was written in it now would go
    /// with it as it is added.
    fn form_goes(&self) -> bool {
        self.computer().is_some_and(|computer| computer.form.is_some() && computer.adding())
    }

    fn edit(&mut self, view: View, key: &Key, laid: &Laid) {
        if self.form_goes() {
            return;
        }
        match self.focus.clone() {
            Some(Spot::Paste) => {
                let before = self.computer().and_then(|computer| computer.form.as_ref()).map(|form| form.paste.field.value.clone());
                self.editor(laid, |editor, r| editor.key(view, key, r, laid.scale));
                if let Some(form) = self.computer_mut().and_then(|computer| computer.form.as_mut())
                    && Some(&form.paste.field.value) != before.as_ref()
                {
                    form.read(false);
                }
            }
            Some(Spot::Said) => self.editor(laid, |editor, r| editor.key(view, key, r, laid.scale)),
            Some(Spot::Field(field)) => {
                if self.field_mut().is_some_and(|text| text.edit_key(view, key))
                    && let Some(fields) = self.fields_mut()
                {
                    fields.clear(field);
                }
            }
            _ => {
                if let Some(field) = self.field_mut() {
                    field.edit_key(view, key);
                }
            }
        }
    }

    /// What the clipboard holds, where Paste .env… asked for it and what it
    /// was pressed in still shows. Whether it was asked here.
    pub fn pasteboard_told(&mut self, asked: usize, text: &str) -> bool {
        if self.env != Some(Copied::Asked(asked)) {
            return false;
        }
        self.env = Some(Copied::Found(last_of_each(super::agents::pasted_variables(text).unwrap_or_default(), false), 0));
        true
    }

    /// Esc: a field of a server is as it was, the form is put away as it is,
    /// and else the page closes.
    fn escape(&mut self, waker: &Waker) -> Outcome {
        if self.asks.take().is_some() || self.env.take().is_some() {
            return Outcome::Stay;
        }
        if self.forming() {
            self.blur(waker);
            self.put_form_away();
            return Outcome::Stay;
        }
        match self.focus.take() {
            Some(Spot::Field(field)) => {
                if let Some(fields) = self.fields_mut() {
                    fields.clear(field);
                    if let Some(typed) = fields.typed_mut(field) {
                        typed.restore();
                    }
                    if let Field::ValueName(at) | Field::Value(at) = field
                        && fields.rows.get(at).is_some_and(|row| row.held.is_none() && row.empty())
                    {
                        fields.rows.remove(at);
                    }
                }
                Outcome::Stay
            }
            Some(Spot::Back(_) | Spot::Said) => Outcome::Stay,
            _ => Outcome::Close,
        }
    }

    /// Tab and Shift-Tab go round what can be pressed; Up and Down are for
    /// the list's rows.
    fn tab(&mut self, laid: &Laid, back: bool, waker: &Waker) {
        let order: Vec<Spot> = laid.spots().into_iter().map(|(spot, ..)| spot).filter(|spot| !matches!(spot, Spot::Row(_) | Spot::Runs(_)) || *spot == Spot::Runs(self.fields().is_some_and(|fields| !fields.address))).collect();
        if order.is_empty() {
            return;
        }
        let at = self.focus.as_ref().and_then(|focus| order.iter().position(|spot| spot == focus));
        let next = match at {
            Some(at) if back => (at + order.len() - 1) % order.len(),
            Some(at) => (at + 1) % order.len(),
            None if back => order.len() - 1,
            None => 0,
        };
        let to = order[next].clone();
        self.blur_to(Some(&to), waker);
        self.focus = Some(to.clone());
        if matches!(to, Spot::Field(_) | Spot::Back(_))
            && let Some(field) = self.field_mut()
        {
            field.select_all();
        }
    }

    /// What has the keys comes into sight.
    fn reveal(&mut self, laid: &Laid, spot: &Spot) {
        let Some((_, r, zone)) = laid.spots().into_iter().find(|(at, ..)| at == spot) else { return };
        let view = laid.view(zone);
        let pad = (12. * laid.scale).round() as i32;
        let (top, most) = match zone {
            Zone::Fixed => return,
            Zone::List => (&mut self.list_top, laid.rows_most),
            Zone::Detail => (&mut self.detail_top, laid.detail_most),
        };
        if r.y < view.y {
            *top = (*top - (view.y - r.y) - pad).max(0);
        } else if r.y + r.height > view.y + view.height {
            *top = (*top + (r.y + r.height - view.y - view.height) + pad).min(most);
        }
    }

    /// The row above or below the one chosen.
    fn step(&mut self, down: bool, laid: &Laid, waker: &Waker) {
        let rows: Vec<Pick> = laid.parts.iter().filter_map(|(part, ..)| if let Part::Row { pick, .. } = part { Some(pick.clone()) } else { None }).collect();
        let at = self.computer().and_then(|computer| computer.chosen.as_ref()).and_then(|chosen| rows.iter().position(|row| row == chosen));
        let to = match at {
            Some(at) if down => (at + 1).min(rows.len().saturating_sub(1)),
            Some(at) => at.saturating_sub(1),
            None => 0,
        };
        if let Some(pick) = rows.get(to).cloned() {
            self.focus = None;
            self.choose(pick.clone(), waker);
            self.reveal(laid, &Spot::Row(pick));
        }
    }

    /// Return in a one-line field.
    fn enter(&mut self, waker: &Waker) {
        let Some(focus) = self.focus.clone() else { return };
        match focus {
            Spot::Back(agent) => {
                if let Some(computer) = self.computer_mut()
                    && let Some(server) = computer.chosen_server().map(|server| server.name.clone())
                {
                    computer.finish(&server, &agent, waker);
                }
            }
            // From a name to its value.
            Spot::Field(Field::ValueName(at)) => {
                let empty = self.fields().and_then(|fields| fields.rows.get(at)).is_none_or(fields::Row::empty);
                if self.forming() && empty {
                    self.save(waker);
                } else if self.keep(Field::ValueName(at), true, waker) {
                    self.focus = Some(Spot::Field(Field::Value(at)));
                }
            }
            Spot::Field(Field::Value(at)) => {
                let (typed, asked) = self.fields().and_then(|fields| fields.rows.get(at)).map_or((false, false), |row| (row.held.is_none(), row.missing));
                if !self.keep(Field::Value(at), true, waker) {
                    return;
                }
                if typed {
                    // The next one, as in a profile's variables.
                    self.add_value();
                } else if self.forming() || asked {
                    self.save(waker);
                }
            }
            Spot::Field(_) if self.forming() => self.save(waker),
            Spot::Field(field) => {
                self.keep(field, true, waker);
            }
            _ => {}
        }
    }

    /// The keys leave where they are: what is typed there is kept, or stays
    /// with why it cannot be.
    fn blur(&mut self, waker: &Waker) {
        self.blur_to(None, waker);
    }

    /// The same, where they go to `to`.
    fn blur_to(&mut self, to: Option<&Spot>, waker: &Waker) {
        let Some(Spot::Field(field)) = self.focus.take() else { return };
        let row = to.cloned().and_then(|mut to| to.row().copied());
        // A new value may be written before its name: on the way to that
        // nobody asks for it.
        let names_it = matches!((field, to), (Field::Value(at), Some(Spot::Field(Field::ValueName(to)))) if at == *to);
        let unnamed = |fields: &Fields| row.and_then(|at| fields.rows.get(at)).is_some_and(|row| row.held.is_none() && row.name.text().is_empty());
        if !(names_it && self.fields().is_some_and(unnamed)) {
            self.keep(field, false, waker);
        }
        // A row nothing was written in is none, but where the keys go on in it.
        if let Some(fields) = self.fields_mut() {
            while fields.rows.last().is_some_and(fields::Row::empty) && row != Some(fields.rows.len() - 1) {
                fields.rows.pop();
            }
        }
    }

    /// Keeps what a field says: in the form at once, of a server of the list
    /// by asking its computer. Whether nothing was wrong with it. A value left
    /// empty beside a new name waits, but where Return (`entered`) says that
    /// it is so.
    fn keep(&mut self, field: Field, entered: bool, waker: &Waker) -> bool {
        if self.forming() {
            return match field {
                Field::ValueName(at) if self.fields().and_then(|fields| fields.rows.get(at)).is_some_and(|row| row.held.is_none() && row.value.text().is_empty()) => true,
                Field::ValueName(at) | Field::Value(at) => self.fields_mut().is_none_or(|fields| fields.settle(at)),
                _ => true,
            };
        }
        let Some(computer) = self.computer_mut() else { return true };
        let Some(server) = computer.open.as_ref().map(|open| open.server.clone()) else { return true };
        let was_address = computer.server(&server).is_some_and(|server| server.address);
        let taken = |name: &str| computer.told.as_ref().and_then(|told| told.server(name)).filter(|other| other.name != server).map(|other| mcp_list::taken(&other.name));
        let Some(open) = &computer.open else { return true };
        let fields = &open.fields;
        let Some(typed) = fields.typed(field) else { return true };
        // What somebody else made of it meanwhile goes by Return alone.
        if !entered && fields.over_another(field) {
            return true;
        }
        let text = typed.text().to_owned();
        // What is wrong, or what is to be said of it.
        let change: Changed = match field {
            Field::Name if text == server => Ok(None),
            Field::Name => match mcp_list::check_name(&text).err().or_else(|| taken(&text)) {
                Some(why) => Err((field, why)),
                None => Ok(Some((What::Name, text.clone(), crate::chat::js::J::obj().with("name", &text).text()))),
            },
            Field::Command | Field::Address if !typed.typed() || text.is_empty() && fields.address != was_address => Ok(None),
            Field::Command => computer::command_said(&text).map(|said| Some((What::Runs, typed.field.value.clone(), said))).map_err(|why| (field, why)),
            Field::Address => computer::address_said(&text).map(|said| Some((What::Runs, typed.field.value.clone(), said))).map_err(|why| (field, why)),
            Field::ValueName(at) => {
                let row = &fields.rows[at];
                match &row.held {
                    Some(old) if *old == text => Ok(None),
                    _ if text.is_empty() && row.empty() => Ok(None),
                    _ if text.is_empty() => Err((field, unnamed(fields.address))),
                    _ if fields.named(&text, at).is_some() => Err((field, format!("{text} is set already: give it its value in its own row."))),
                    Some(old) => Ok(Some((What::Renamed(old.clone(), text.clone()), typed.field.value.clone(), computer::renamed_said(old, &text)))),
                    // A new one waits for its value.
                    None if row.value.field.value.is_empty() => Ok(None),
                    None => Ok(Some(value_of(fields, &text, &row.value))),
                }
            }
            Field::Value(at) => {
                let row = &fields.rows[at];
                let name = row.held.clone().unwrap_or_else(|| row.name.text().to_owned());
                match &row.held {
                    Some(_) if !row.value.typed() => Ok(None),
                    Some(_) => Ok(Some(value_of(fields, &name, &row.value))),
                    None if row.empty() => Ok(None),
                    None if name.is_empty() => Err((Field::ValueName(at), unnamed(fields.address))),
                    None if fields.named(&name, at).is_some() => Err((Field::ValueName(at), format!("{name} is set already: give it its value in its own row."))),
                    None if row.value.field.value.is_empty() && !entered => Ok(None),
                    None => Ok(Some(value_of(fields, &name, &row.value))),
                }
            }
        };
        let fields = computer.open.as_mut().map(|open| &mut open.fields);
        match (change, fields) {
            (Ok(Some((what, sent, said))), _) => {
                // What is on its way already is not sent again.
                let job = Job::Set { server, what, sent, said };
                if !computer.waits_for(&job) {
                    computer.change(job, waker);
                }
                true
            }
            (Err((field, why)), Some(fields)) => {
                fields.refuse(field, why);
                false
            }
            (Ok(None), Some(fields)) if field == Field::Name => {
                // Spaces round it are nothing typed.
                fields.name.restore();
                true
            }
            _ => true,
        }
    }

    /// Adds what the form says, or goes to what is missing in it.
    fn save(&mut self, waker: &Waker) {
        let Some(form) = self.computer().filter(|computer| !computer.adding()).and_then(|computer| computer.form.as_ref()) else { return };
        let servers = (!form.drafts().is_empty()).then(|| form.servers(&self.form_goes_into(form)));
        let nowhere = form.on.is_empty();
        let Some(form) = self.computer_mut().and_then(|computer| computer.form.as_mut()) else { return };
        match servers {
            None => {
                form.read(true);
                self.focus = Some(Spot::Paste);
            }
            Some(Ok(servers)) if servers.is_empty() || nowhere => {}
            Some(Ok(servers)) => {
                form.said = None;
                self.add_everywhere(servers, waker);
            }
            Some(Err((at, field, why))) => {
                if form.read.len() > 1 {
                    form.open = Some(at);
                }
                if let Some(fields) = form.fields_mut() {
                    fields.refuse(field, why);
                    if let Some(typed) = fields.typed_mut(field) {
                        typed.field.select_all();
                    }
                }
                self.focus = Some(Spot::Field(field));
            }
        }
    }

    /// A row for another variable or header, its name with the keys.
    fn add_value(&mut self) {
        if let Some(fields) = self.fields_mut() {
            let at = fields.blank();
            self.focus = Some(Spot::Field(Field::ValueName(at)));
        }
    }

    /// Lines pasted into a name, `NAME=value` or `Name: value` of a header,
    /// make a row each. Whether it was such a paste.
    fn paste_rows(&mut self, at: usize, text: &str, waker: &Waker) -> bool {
        let Some(fields) = self.fields_mut() else { return false };
        let pairs = if fields.address {
            let lines: Vec<&str> = text.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
            let pairs: Vec<(String, String)> = lines.iter().filter_map(|line| line.split_once(':')).map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned())).collect();
            (pairs.len() == lines.len()).then_some(pairs)
        } else {
            super::agents::pasted_variables(text)
        };
        let Some(pairs) = pairs.filter(|pairs| !pairs.is_empty()).map(|pairs| last_of_each(pairs, fields.address)) else { return false };
        if fields.rows.get(at).is_some_and(|row| row.held.is_none()) {
            fields.rows.remove(at);
        }
        self.add_rows(pairs, waker);
        self.add_value();
        true
    }

    /// Several variables or headers at once: one that is there has its new
    /// value, and one the list would refuse stays with why. The others are
    /// one change, after which the server is tried once.
    fn add_rows(&mut self, pairs: Vec<(String, String)>, waker: &Waker) {
        let forming = self.forming();
        let Some(fields) = self.fields_mut() else { return };
        let mut given: Vec<(String, String)> = Vec::new();
        for (name, value) in pairs {
            let at = fields.row_of(&name).unwrap_or_else(|| fields.blank());
            let row = &mut fields.rows[at];
            if row.held.is_none() {
                row.name.field = TextField::new(name.clone(), false);
            }
            row.value.field = TextField::new(value.clone(), false);
            let name = row.held.clone().unwrap_or(name);
            match fields.wrong(&name, &value) {
                _ if forming => _ = fields.settle(at),
                Some(why) => fields.refuse(Field::ValueName(at), why),
                None => given.push((name, value)),
            }
        }
        let said = computer::values_said(fields.address, &given);
        if !forming
            && !given.is_empty()
            && let Some(computer) = self.computer_mut()
            && let Some(server) = computer.open.as_ref().map(|open| open.server.clone())
        {
            computer.change(Job::Set { server, what: What::Values(given), sent: String::new(), said }, waker);
        }
    }

    /// Does what a spot is for.
    fn press(&mut self, spot: Spot, laid: &Laid, view: View) -> Outcome {
        let waker = &view.waker();
        let chosen = self.computer().and_then(Computer::chosen_server).map(|server| server.name.clone());
        let name = self.computer().map(|computer| computer.name.clone()).unwrap_or_default();
        match spot {
            Spot::All => {
                self.go_to_all(waker);
                self.focus = self.focus.is_some().then_some(Spot::All);
            }
            Spot::Tab(at) => {
                self.go_to_tab(at, waker);
                self.focus = self.focus.is_some().then_some(Spot::Tab(at));
            }
            Spot::Name(server) => self.press_name(&server, waker),
            Spot::Cell(server, computer) => return self.press_cell(&server, &computer, waker),
            Spot::PutAll(server) => self.put_on_all(&server, waker),
            Spot::Update(computer) => return Outcome::Moonship(computer),
            Spot::ChangeThere => self.change_there(waker),
            Spot::On(computer) => self.press_on(&computer),
            Spot::Add | Spot::FirstAdd => self.begin(waker),
            Spot::HeadMore => return laid.rect(&Spot::HeadMore).map_or(Outcome::Stay, Outcome::HeadMore),
            // One pressed where the list's edge cuts it comes into sight.
            Spot::Row(pick) => {
                self.choose(pick.clone(), waker);
                self.reveal(laid, &Spot::Row(pick));
            }
            Spot::Take(agent, name) => {
                if let Some(computer) = self.computer_mut() {
                    computer.change(Job::Take(agent, name), waker);
                }
            }
            Spot::TakeAll => {
                if let Some(computer) = self.computer_mut() {
                    for (agent, name) in computer.takeable() {
                        if !computer.taking(&agent, &name) {
                            computer.change(Job::Take(agent, name), waker);
                        }
                    }
                }
            }
            Spot::Again => {
                if let Some(computer) = self.computer_mut() {
                    computer.away = None;
                    computer.look(waker);
                }
            }
            Spot::Try => {
                if let (Some(server), Some(computer)) = (chosen, self.computer_mut()) {
                    computer.try_it(&server, waker);
                }
            }
            Spot::Remove => return chosen.map_or(Outcome::Stay, |server| Outcome::Remove { also: self.also_have(&server, &name), computer: name, server }),
            Spot::Use(agent) => return chosen.map_or(Outcome::Stay, |server| self.switch(&server, &agent, waker)),
            Spot::SignIn(agent) => return chosen.map_or(Outcome::Stay, |server| self.sign_in(&server, &agent, laid, waker)),
            Spot::CancelSignIn(agent) => {
                if let (Some(server), Some(computer)) = (chosen, self.computer_mut()) {
                    computer.cancel(&server, &agent, waker);
                }
            }
            Spot::Finish(agent) => {
                if let (Some(server), Some(computer)) = (chosen, self.computer_mut()) {
                    computer.finish(&server, &agent, waker);
                }
            }
            Spot::CopyCommand(agent) => {
                let command = self.computer().and_then(Computer::chosen_server).and_then(|server| server.used.iter().find(|used| used.agent == agent)).map(|used| used.copy.clone());
                return command.map_or(Outcome::Stay, Outcome::Copy);
            }
            Spot::Runs(address) => {
                if let Some(fields) = self.fields_mut()
                    && fields.address != address
                {
                    let field = fields.runs();
                    fields.clear(field);
                    fields.address = address;
                    self.focus = Some(Spot::Field(if address { Field::Address } else { Field::Command }));
                }
            }
            Spot::Eye(Field::Value(at)) => self.press_eye(at, waker),
            Spot::Eye(_) => {
                if let Some(fields) = self.fields_mut() {
                    fields.open ^= true;
                }
            }
            Spot::Cross(at) => self.press_cross(at, waker),
            Spot::CrossRemove(at) => {
                self.asks = None;
                self.take_away(at, waker);
            }
            Spot::CrossKeep(at) => {
                self.asks = None;
                self.focus = self.focus.take().map(|_| Spot::Cross(at));
            }
            Spot::AddValue => self.add_value(),
            Spot::PasteEnv => self.env = Some(Copied::Asked(view.ask_pasteboard(false))),
            Spot::PasteAdd => {
                if let Some(Copied::Found(pairs, _)) = self.env.take() {
                    self.add_rows(pairs, waker);
                }
                self.focus = None;
            }
            Spot::PasteCancel => {
                self.env = None;
                self.focus = None;
            }
            Spot::Tools => {
                if let Some(open) = self.computer_mut().and_then(|computer| computer.open.as_mut()) {
                    open.tools ^= true;
                }
            }
            Spot::Tick(at) => {
                if let Some(draft) = self.computer_mut().and_then(|computer| computer.form.as_mut()).and_then(|form| form.read.get_mut(at)) {
                    draft.ticked ^= true;
                }
            }
            Spot::Draft(at) => {
                (self.asks, self.env) = (None, None);
                if let Some(form) = self.computer_mut().and_then(|computer| computer.form.as_mut()) {
                    form.open = if form.open == Some(at) { None } else { Some(at) };
                }
            }
            Spot::Save => self.save(waker),
            // What was written goes: Esc and every other way keeps it.
            Spot::Cancel => {
                if let Some(computer) = self.computer_mut().filter(|computer| !computer.adding()) {
                    computer.form = None;
                }
                (self.focus, self.asks, self.env) = (None, None, None);
                self.detail_top = 0;
            }
            Spot::Field(_) | Spot::Paste | Spot::Back(_) | Spot::Said => self.focus = Some(spot),
        }
        Outcome::Stay
    }

    /// An agent's switch. One with a list of its own is asked about first,
    /// where nobody said yes to that yet.
    fn switch(&mut self, server: &str, agent: &str, waker: &Waker) -> Outcome {
        let Some(computer) = self.computer_mut() else { return Outcome::Stay };
        let Some(told) = &computer.told else { return Outcome::Stay };
        let Some(used) = told.server(server).and_then(|server| server.used.iter().find(|used| used.agent == agent)) else { return Outcome::Stay };
        let (on, _) = computer.switched(server, used);
        if !on && told.agent(agent).is_some_and(|agent| agent.how == How::Own && agent.own != Some(true)) {
            return Outcome::Ask(Asks { computer: computer.name.clone(), agents: vec![agent.to_owned()], servers: vec![server.to_owned()] });
        }
        computer.change(Job::Use { server: server.to_owned(), agent: agent.to_owned(), on: !on }, waker);
        Outcome::Stay
    }

    /// Sign In: of several profiles that are not signed in, which.
    fn sign_in(&mut self, server: &str, agent: &str, laid: &Laid, waker: &Waker) -> Outcome {
        let Some(computer) = self.computer_mut() else { return Outcome::Stay };
        let Some(told) = &computer.told else { return Outcome::Stay };
        let (Some(of), Some(known)) = (told.agent(agent), told.server(server)) else { return Outcome::Stay };
        let unsigned = told.unsigned(known, agent);
        let which: Vec<(String, Do)> = of.profiles.iter().filter(|(id, _)| unsigned.contains(id)).map(|(id, name)| (profile_name(of, id, name), Do::SignIn { server: server.to_owned(), agent: agent.to_owned(), profile: id.clone() })).collect();
        match which.as_slice() {
            [(_, Do::SignIn { profile, .. })] => {
                let profile = profile.clone();
                computer.sign_in(server, agent, &profile, waker);
                Outcome::Stay
            }
            [] => Outcome::Stay,
            _ => {
                let Some(under) = laid.rect(&Spot::SignIn(agent.to_owned())) else { return Outcome::Stay };
                let view = laid.detail_view;
                Outcome::Choose { under, ends: under.x + under.width / 2 > view.x + view.width / 2, which }
            }
        }
    }

    fn press_eye(&mut self, at: usize, waker: &Waker) {
        let forming = self.forming();
        let Some(row) = self.fields_mut().and_then(|fields| fields.rows.get_mut(at)) else { return };
        if row.open || row.known.is_some() || forming {
            row.open ^= true;
            // What is hidden again is asked for again.
            if !row.open && !forming {
                row.known = None;
            }
            row.refill();
        } else if let Some(name) = row.held.clone()
            && let Some(computer) = self.computer_mut()
        {
            computer.ask_value(&name, waker);
        }
    }

    /// The × of a row: one that is typed goes, a key asks once, any other is
    /// taken away at once.
    fn press_cross(&mut self, at: usize, waker: &Waker) {
        let Some(row) = self.fields().and_then(|fields| fields.rows.get(at)) else { return };
        if row.held.is_some() && row.hidden {
            self.asks = Some(at);
            self.focus = self.focus.take().map(|_| Spot::CrossKeep(at));
        } else {
            self.take_away(at, waker);
        }
    }

    fn take_away(&mut self, at: usize, waker: &Waker) {
        let forming = self.forming();
        self.focus = None;
        let Some(fields) = self.fields_mut() else { return };
        let address = fields.address;
        let Some(row) = fields.rows.get(at) else { return };
        match row.held.clone().filter(|_| !forming) {
            None => {
                fields.rows.remove(at);
                fields.clear(Field::ValueName(at));
                fields.clear(Field::Value(at));
            }
            Some(name) => {
                if let Some(computer) = self.computer_mut()
                    && let Some(server) = computer.open.as_ref().map(|open| open.server.clone())
                {
                    let said = computer::gone_said(address, &name);
                    computer.change(Job::Set { server, what: What::Gone(name), sent: String::new(), said }, waker);
                }
            }
        }
    }

    // --- Menus

    /// What the menu of the row chosen offers: what its page has a button
    /// for, and whether that removes it, which comes last.
    pub fn row_jobs(&self, size: (usize, usize), scale: f64) -> (String, Vec<(&'static str, Spot, bool)>) {
        let Some(computer) = self.computer() else { return (String::new(), Vec::new()) };
        let (name, jobs) = match (&computer.chosen, computer.chosen_server()) {
            (Some(Pick::Server(name)), Some(server)) => (name.clone(), vec![(try_words(computer, server), Spot::Try, false), ("Remove…", Spot::Remove, true)]),
            (Some(Pick::Found(agent, name)), _) => (name.clone(), vec![("Add to the List", Spot::Take(agent.clone(), name.clone()), false)]),
            _ => return (String::new(), Vec::new()),
        };
        let laid = self.lay_out(size, scale);
        (name, jobs.into_iter().filter(|(_, spot, _)| laid.rect(spot).is_some()).collect())
    }

    /// A choice of a menu of the page.
    pub fn chose(&mut self, what: Do, view: View, size: (usize, usize), scale: f64) -> Outcome {
        match what {
            Do::Add => self.begin(&view.waker()),
            Do::Press(spot) => {
                let laid = self.lay_out(size, scale);
                if laid.rect(&spot).is_some() {
                    return self.press(spot, &laid, view);
                }
            }
            Do::SignIn { server, agent, profile } => {
                if let Some(computer) = self.computer_mut() {
                    computer.sign_in(&server, &agent, &profile, &view.waker());
                }
            }
        }
        Outcome::Stay
    }
}

const ADD: &str = "Add a Server…";
const ALL: &str = "All Computers";
const PASTE_ENV: &str = "Paste .env…";
/// What stands for a value that is not shown.
const DOTS: &str = "••••••••••••";

/// The eye at the end of the field in `r`.
fn eye_at(r: Rect, scale: f64) -> Rect {
    let px = |n: f64| (n * scale).round() as i32;
    Rect { x: r.x + r.width - px(28.), y: r.y + (r.height - px(24.)) / 2, width: px(24.), height: px(24.) }
}

/// The head's one button.
fn head_buttons(off: bool) -> [page::Button<'static>; 1] {
    [page::Button { icon: Some(Icon::Plus), off, ..page::Button::words(ADD) }]
}

/// The page's part of Settings' head: no name of its own, Settings has it.
fn page_head<'a>(buttons: &'a [page::Button<'a>]) -> page::Head<'a> {
    page::Head { plain: buttons, ..page::Head::default() }
}

/// What stands in the middle of `r` where there is nothing to list: its
/// icon, what there is not, a sentence, and what can be done.
fn lay_out_state(laid: &mut Laid, r: Rect, title: &str, says: &str, buttons: Vec<(Spot, String, Kind)>, scale: f64) {
    let px = |n: f64| (n * scale).round() as i32;
    let room = (r.width - px(48.)).clamp(0, px(380.));
    let titles = balanced(Style::Strong, title, room, scale);
    let lines = balanced(Style::Quiet, says, room, scale);
    // The buttons beside each other, or under each other where they have no
    // room.
    let widths: Vec<i32> = buttons.iter().map(|(_, words, _)| look::button_wide(words, false, scale)).collect();
    let row = widths.iter().sum::<i32>() + px(10.) * (widths.len() as i32 - 1).max(0);
    let stacked = row > r.width - px(32.);
    let rows = if buttons.is_empty() {
        0
    } else if stacked {
        buttons.len() as i32
    } else {
        1
    };
    let high = px(28. + 12.) + px(22.) * titles.len() as i32 + px(19.) * lines.len() as i32 + if rows > 0 { px(16.) + rows * px(CONTROL) + (rows - 1) * px(8.) } else { 0 };
    let mut y = r.y + ((r.height - high) / 2).max(px(12.));
    laid.parts.push((Part::Icon(Icon::Server, 24., Ink::Third), Rect { x: r.x + (r.width - px(28.)) / 2, y, width: px(28.), height: px(28.) }, Zone::Fixed));
    y += px(28. + 12.);
    let x = r.x + (r.width - room) / 2;
    for (lines, style, ink, high) in [(titles, Style::Strong, Ink::Label, 22.), (lines, Style::Quiet, Ink::Second, 19.)] {
        for line in lines {
            laid.parts.push((Part::Middle(line, style, ink), Rect { x, y, width: room, height: px(high) }, Zone::Fixed));
            y += px(high);
        }
    }
    y += px(16.);
    let mut x = r.x + (r.width - row) / 2;
    for ((spot, words, kind), w) in buttons.into_iter().zip(widths) {
        let at = if stacked { r.x + (r.width - w) / 2 } else { x };
        laid.parts.push((Part::Button(spot, words, kind, false), Rect { x: at, y, width: w, height: px(CONTROL) }, Zone::Fixed));
        if stacked {
            y += px(CONTROL + 8.);
        } else {
            x += w + px(10.);
        }
    }
}

/// What starts a server to see its tools is called.
fn try_words(computer: &Computer, server: &told::Server) -> &'static str {
    if server.answered.is_none() && computer.tried_since(&server.name).is_none() { "Try" } else { "Try Again" }
}

/// The ink of how a server stands: a colour only where somebody has to do
/// something.
fn ink_of(standing: &Standing) -> Ink {
    match standing {
        Standing::SignIn => Ink::Orange,
        Standing::Failed | Standing::Unread => Ink::Red,
        _ => Ink::Third,
    }
}

fn capital(words: &str) -> String {
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

fn so_many_agents(count: usize) -> String {
    if count == 1 { "1 agent".into() } else { format!("{count} agents") }
}

/// Whether nothing is in the list yet and what the agents have could be, which
/// is said beside it until one of them is chosen or a new one is written.
fn is_first(computer: &Computer, told: &Told) -> bool {
    told.servers.is_empty() && computer.form.is_none() && !matches!(computer.chosen, Some(Pick::Found(..)))
}

/// Whose a server of the agents' own is.
fn whose(found: &told::Found) -> String {
    page::names(&found.of.iter().map(|(_, title)| title.clone()).collect::<Vec<_>>())
}

/// A profile as a sentence names it: the plain one, which has no name, by its
/// agent's.
fn profile_name(agent: &told::Agent, id: &str, name: &str) -> String {
    if !name.is_empty() {
        return name.to_owned();
    }
    if id == agent.id { agent.title.clone() } else { id.to_owned() }
}

/// When a server was tried, and what it says it is.
fn tried_tip(server: &told::Server) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |now| now.as_secs());
    let minutes = now.saturating_sub(server.tried) / 60;
    let ago = match minutes {
        0..=1 => "just now".to_owned(),
        2..=59 => format!("{minutes} minutes ago"),
        60..=119 => "an hour ago".to_owned(),
        120..=1439 => format!("{} hours ago", minutes / 60),
        1440..=2879 => "yesterday".to_owned(),
        _ => format!("{} days ago", minutes / 1440),
    };
    if server.version.is_empty() { format!("Tried {ago}") } else { format!("Tried {ago} · version {}", server.version) }
}

/// The agents that are given the list as Moonship starts them, and so have a
/// change in a Terminal once it starts them again; the others read a list of
/// their own before each message.
const AS_THEY_START: [&str; 3] = ["claude", "pi", "opencode"];

/// From when a change is there, and what the agents have outside Moonship.
fn changes_say(told: &Told) -> String {
    let start: Vec<String> = told.agents.iter().filter(|agent| AS_THEY_START.contains(&agent.id.as_str()) && agent.why.is_empty()).map(|agent| agent.title.clone()).collect();
    let terminal = match start.len() {
        0 => String::new(),
        1 => format!(" In a Terminal, {} has it once Moonship starts it again. Typed in a shell, it has only its own servers.", start[0]),
        _ => format!(" In a Terminal, {} have it once Moonship starts them again. Typed in a shell, they have only their own servers.", page::names(&start)),
    };
    format!("Chats have a change from your next message on.{terminal}")
}

fn unnamed(address: bool) -> String {
    (if address { "A header needs a name, as Authorization." } else { "A variable needs a name, as API_KEY." }).to_owned()
}

/// Of a variable or a header that is said twice the last counts, as in a
/// shell.
fn last_of_each(pairs: Vec<(String, String)>, address: bool) -> Vec<(String, String)> {
    let same = |one: &str, other: &str| if address { one.eq_ignore_ascii_case(other) } else { one == other };
    let mut each: Vec<(String, String)> = Vec::new();
    for (name, value) in pairs {
        each.retain(|(known, _)| !same(known, &name));
        each.push((name, value));
    }
    each
}

/// What is sent of a value: itself, what it is of, and what the computer is
/// told.
fn value_of(fields: &Fields, name: &str, value: &Typed) -> (What, String, String) {
    let given = vec![(name.to_owned(), value.field.value.clone())];
    let said = computer::values_said(fields.address, &given);
    (What::Values(given), String::new(), said)
}

/// The letters a field is written in.
fn style_of(spot: &Spot) -> Style {
    if *spot == Spot::Field(Field::Name) { Style::Entry } else { Style::Mono }
}

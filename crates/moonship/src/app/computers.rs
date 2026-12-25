//! The card of the other computers: each saved one with how its connection
//! stands and the one thing to do about it, a face to add one or to change
//! its address, and, where there is no Moonship Direct, the code a phone
//! scans. The card only says what is to be done: the window does it beside
//! the user and tells the card how it went.
mod others;
mod phone;
mod qr;

pub use others::{Others, behind, update_words};

use super::{
    card::{self, Paint, tint},
    glyphs::Style,
    icons::Icon,
    multiline, page, picker,
    renderer::{Align, Mark},
    settings_screen::Place,
    sidebar::Rect,
    text_field::{TextField, visible},
    theme::Theme,
};
use crate::{
    bridge::{self, Step},
    network::picture::{Device, Id, Picture, Stands},
    update::Version,
};
use desktop::window::{self, Event, Key, KeyKind, Mouse, MouseKind, Pointer, View, modifiers};
use std::{fmt::Write as _, sync::mpsc};

/// What the button says of a computer that does not answer.
pub const TRY_AGAIN: &str = "Try Again";
/// What the button says on a phone's row.
const REMOVE: &str = "Remove…";

/// A computer as the card shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Machine {
    pub name: String,
    /// Its account, address and port: never the rest of its route.
    pub address: String,
    /// What the user wrote for it, for its address to be changed.
    pub route: String,
    pub link: Link,
    /// The Moonship there, where it is before this one.
    pub older: Option<Version>,
    /// Why that could not be updated the last time.
    pub refused: Option<String>,
}

impl Machine {
    /// Whether its row says what went wrong.
    fn troubled(&self) -> bool {
        match &self.link {
            Link::Online => self.refused.is_some(),
            Link::Failed(trouble) => !trouble.absent,
            _ => false,
        }
    }

    /// The one thing to do about it, at the row's end.
    pub fn choice(&self) -> Option<(Choice, &'static str)> {
        Some(match &self.link {
            Link::Online if self.older.is_some() => (Choice::Install, if self.refused.is_some() { TRY_AGAIN } else { "Update" }),
            Link::Online | Link::Incoming => (Choice::Disconnect, "Disconnect"),
            Link::Connecting | Link::Placing(_) => (Choice::Cancel, "Cancel"),
            Link::Failed(trouble) | Link::Retrying(Some(trouble)) if trouble.absent => (Choice::Install, "Install"),
            // Moonship tries again by itself: this is for one who does not
            // want to wait for it.
            Link::Failed(_) | Link::Retrying(_) => (Choice::Connect, TRY_AGAIN),
            Link::Offline => (Choice::Connect, "Connect"),
            Link::Busy(_) => return None,
        })
    }
}

/// Why a computer could not connect, as a sentence that says what to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trouble {
    pub says: String,
    /// It answers and only lacks Moonship, which can be put there.
    pub absent: bool,
}

impl Trouble {
    /// `reason` is what the Bridge tells, `address` what it was to reach.
    pub fn read(reason: &str, address: &str) -> Self {
        let host = host(address);
        match bridge::absent(reason, host) {
            Some(Ok(())) => Self { says: format!("Moonship is not on {host} yet. It is one program of {} in ~/.local/bin, for your account there.", bridge::ROOM), absent: true },
            Some(Err(says)) => Self { says, absent: false },
            None => Self { says: plain(reason, address), absent: false },
        }
    }

    pub fn said(says: String) -> Self {
        Self { says, absent: false }
    }

    /// The same where Moonship tries again by itself: that is no person's to
    /// do there.
    pub fn while_retrying(&self) -> String {
        match self.says.strip_suffix(", then try again.") {
            Some(says) => format!("{says}."),
            None => self.says.trim_end_matches(" Try again.").to_owned(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    Online,
    Connecting,
    /// Moonship is being put there, or updated.
    Placing(Step),
    /// It is wanted and away: Moonship tries again by itself. Why the last
    /// try failed, where that is known.
    Retrying(Option<Trouble>),
    /// It waits for a person.
    Failed(Trouble),
    Offline,
    /// What is being done to it.
    Busy(&'static str),
    /// Another computer's Moonship, working on this one.
    Incoming,
}

/// How long an update by the updater there goes on before its row says that
/// it can.
const LONG: std::time::Duration = std::time::Duration::from_secs(20);

/// What the putting there has come to, for a row and for a button.
pub fn step(step: Step) -> String {
    match step {
        Step::Waiting => "Waits for its turn".into(),
        Step::Looking => "Starting…".into(),
        Step::Fetching(percent) => format!("Downloading… {percent} %"),
        Step::Sending(percent) => format!("Installing… {percent} %"),
        Step::Updating(_) => "Updating…".into(),
        Step::Connecting => "Connecting…".into(),
    }
}

impl Link {
    pub fn connected(&self) -> bool {
        matches!(self, Link::Online | Link::Connecting | Link::Placing(_) | Link::Retrying(_) | Link::Incoming)
    }

    fn word(&self) -> &'static str {
        match self {
            Link::Online => "online",
            Link::Connecting => "connecting",
            Link::Placing(_) => "placing",
            Link::Retrying(_) => "retrying",
            Link::Failed(trouble) if trouble.absent => "absent",
            Link::Failed(_) => "failed",
            Link::Offline => "offline",
            Link::Busy(_) => "busy",
            Link::Incoming => "incoming",
        }
    }
}

/// What a press or a menu does to a computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Show,
    Edit,
    Connect,
    Disconnect,
    /// Puts Moonship there, or updates the one that is.
    Install,
    /// Stops it connecting.
    Cancel,
    Remove,
}

/// What the window is asked to do.
pub enum Outcome {
    Stay,
    Close,
    Do(String, Choice),
    /// The menu of a row, under its button.
    Menu(String, Rect),
    /// The networks a phone can reach this computer on.
    Networks(Rect),
    /// Save a new computer, and what follows.
    Add { name: String, route: String, then: Next },
    /// Give a saved one another address, and what follows.
    Set { name: String, route: String, then: Next },
    /// Pair a phone: by Moonship Direct where there is Direct.
    Phone,
    /// Take a phone's access back, once the person said so.
    Remove(Id),
    /// The head's "…", under it: the buttons it had no room for.
    Folded { under: Rect, add: bool, phone: bool },
    /// Bring Moonship up to date on every connected one that is behind.
    All,
}

/// The phones of this computer, as the Phones block shows them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Phones {
    /// Not read yet.
    #[default]
    Reading,
    Known(Picture),
}

impl Phones {
    fn all(&self) -> Vec<&Device> {
        match self {
            Self::Known(picture) => picture.phones().collect(),
            Self::Reading => Vec::new(),
        }
    }

    /// What stands where there is none, or where some may be missing.
    fn says(&self) -> Option<String> {
        match self {
            Self::Reading => Some("Reading the phones…".to_owned()),
            Self::Known(picture) => match &picture.unread {
                Some(why) => Some(why.clone()),
                None if picture.phones().next().is_none() => Some("No phone is connected yet: Connect a Phone… connects one. One with an older app is listed once its app is up to date.".to_owned()),
                None => None,
            },
        }
    }
}

/// How a phone stands, under its name.
fn stands(phone: &Device) -> String {
    if !phone.why.is_empty() {
        return phone.why.clone();
    }
    let now = crate::network::records::now();
    let says = phone.quiet(now, crate::sys::utc_offset(now));
    match (phone.stands, says.as_str()) {
        (Stands::Seen(_), "Today" | "Yesterday") => format!("Last seen {}", says.to_lowercase()),
        (Stands::Seen(_), _) => format!("Last seen {says}"),
        _ => says,
    }
}

/// A phone that never said what it is called has no number behind the word:
/// nobody could tell by that which one it is, and the day under it does.
fn called(phone: &Device) -> &str {
    if phone.older { "Phone" } else { &phone.name }
}

/// What follows once a computer is saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    Nothing,
    Connect,
    /// Put Moonship there first.
    Install,
}

/// The parts that can be pressed, pointed at and gone to with Tab.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Spot {
    Row(String),
    Button(String),
    More(String),
    Add,
    Phone,
    Address,
    Name,
    /// The tick that a computer's agents are set up as it is added.
    SetUp,
    Back,
    Main,
    Network,
    /// Remove… on a phone's row.
    Remove(Id),
    /// The page head's "…", where its buttons have no room.
    PageMore,
    /// The head's one press for all that have an older Moonship.
    All,
}

/// The face to add a computer with, or to change a saved one's address.
#[derive(Clone, Debug)]
pub struct Form {
    /// The computer whose address it changes: its name stays.
    editing: Option<String>,
    address: TextField,
    name: TextField,
    /// The user wrote the name: it no longer follows the address.
    named: bool,
    /// What went wrong the last time, until something is changed.
    says: Option<Trouble>,
    /// The computer it waits for.
    sent: Option<String>,
    /// The name and the route it tried last to add: saved for the try, it
    /// leaves the list again in a moment if that failed.
    tried: Option<(String, String)>,
    /// The saved computer was connected: saving connects it again.
    reconnect: bool,
    /// Whether its agents are set up too, as the person ticked it; none
    /// where they left it as it stood.
    pub set_up: Option<bool>,
}

impl Form {
    fn adding() -> Self {
        let field = || TextField::new(String::new(), false);
        Self { editing: None, address: field(), name: field(), named: false, says: None, sent: None, tried: None, reconnect: false, set_up: None }
    }

    fn editing(machine: &Machine) -> Self {
        Self {
            editing: Some(machine.name.clone()),
            address: TextField::new(machine.route.clone(), false),
            name: TextField::new(machine.name.clone(), false),
            named: true,
            says: None,
            sent: None,
            tried: None,
            reconnect: machine.link.connected(),
            set_up: None,
        }
    }

    /// Whether there is anything in it worth keeping.
    pub fn written(&self) -> bool {
        self.editing.is_none() && !(self.address.value.trim().is_empty() && self.name.value.trim().is_empty())
    }

    /// The computer it waits for.
    pub fn sent(&self) -> Option<&str> {
        self.sent.as_deref()
    }

    pub fn failed(&mut self, trouble: Trouble) {
        (self.says, self.sent) = (Some(trouble), None);
    }

    /// How its computer stands while it waits for it.
    fn waits(&self, machines: &[Machine]) -> Option<Link> {
        let name = self.sent.as_ref()?;
        machines.iter().find(|m| &m.name == name).map(|m| m.link.clone()).filter(|link| matches!(link, Link::Connecting | Link::Placing(_) | Link::Busy(_)))
    }

    fn waiting(&self, machines: &[Machine]) -> bool {
        self.waits(machines).is_some()
    }

    /// Only Moonship is missing there: the main button puts it there.
    fn absent(&self) -> bool {
        self.says.as_ref().is_some_and(|trouble| trouble.absent)
    }

    fn main_label(&self, machines: &[Machine]) -> String {
        match self.waits(machines) {
            Some(Link::Placing(now)) => return step(now),
            Some(_) if self.editing.is_some() && !self.reconnect => "Saving…",
            Some(_) => "Connecting…",
            None if self.absent() => "Install and Connect",
            None if self.says.is_some() => "Try Again",
            None if self.editing.is_some() => "Save",
            None => "Connect",
        }
        .into()
    }

    /// What is said under the fields, and whether something is wrong.
    fn hint(&self) -> (String, bool) {
        if let Some(trouble) = &self.says {
            return (trouble.says.clone(), !trouble.absent);
        }
        let hint = match (&self.editing, self.reconnect) {
            (None, _) => "Moonship signs in with your own SSH; your keys stay where they are. If Moonship is not on that computer yet, it asks before it installs it there.",
            (Some(_), true) => "Moonship signs in with your own SSH; your keys stay where they are. Saving connects it again.",
            (Some(_), false) => "Moonship signs in with your own SSH; your keys stay where they are.",
        };
        (hint.into(), false)
    }

    /// The name and the route to save, or what is wrong with them.
    fn check(&self, machines: &[Machine]) -> Result<(String, String), String> {
        let route = self.address.value.split_whitespace().collect::<Vec<_>>().join(" ");
        let name = self.name.value.trim().to_owned();
        let mut words = route.split(' ');
        let first = words.next().unwrap_or_default();
        if route.is_empty() {
            return Err("Write the SSH address of the computer, such as dev@studio.local.".into());
        }
        if first.eq_ignore_ascii_case("ssh") {
            let rest = words.collect::<Vec<_>>().join(" ");
            return Err(format!("Leave out “ssh”: {} is enough.", if rest.is_empty() { "the address" } else { &rest }));
        }
        let host = first.rsplit_once('@').map_or(first, |(_, host)| host);
        if host.parse::<std::net::Ipv6Addr>().is_err()
            && let Some((host, port)) = host.split_once(':')
            && !port.is_empty()
            && port.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(format!("Write the port apart: {host} --port {port}."));
        }
        if name.is_empty() {
            return Err("Give it a name for the list.".into());
        }
        let own = |m: &Machine| self.tried.as_ref().is_some_and(|(name, route)| (&m.name, &m.route) == (name, route));
        if self.editing.as_deref() != Some(&name) && machines.iter().any(|m| m.name.eq_ignore_ascii_case(&name) && !own(m)) {
            return Err(format!("There is a computer called {name} already. Give this one another name."));
        }
        crate::bridge::check(&name, &route).map_err(|why| match why {
            crate::bridge::Wrong::Name if name.eq_ignore_ascii_case("local") => "“local” is this computer. Give it another name.".into(),
            crate::bridge::Wrong::Name => "A name has up to 48 letters, digits, dots, dashes or underscores.".into(),
            crate::bridge::Wrong::Address => "That is not an SSH address. Write one such as dev@studio.local, or a name from ~/.ssh/config.".into(),
            crate::bridge::Wrong::Option(option) => format!("Check “{option}”: Moonship takes --port, --identity, --host-key-alias and --bin."),
        })?;
        Ok((name, route))
    }
}

/// The name a computer gets from its address: its host, without the user
/// and the domain, as a profile's name can be, and not one there is.
pub fn suggest(address: &str, taken: &[&str]) -> String {
    let first = address.split_whitespace().next().unwrap_or_default();
    let host = first.rsplit_once('@').map_or(first, |(_, host)| host);
    let host = host.trim_matches(['[', ']']);
    let name = if host.parse::<std::net::Ipv4Addr>().is_ok() {
        host.to_owned()
    } else if host.parse::<std::net::Ipv6Addr>().is_ok() {
        host.replace(':', "-")
    } else {
        host.split('.').next().unwrap_or_default().to_owned()
    };
    let name: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || "._-".contains(*c)).collect();
    let mut name = name.trim_start_matches(|c: char| !c.is_ascii_alphanumeric()).to_owned();
    name.truncate(44);
    if name.is_empty() || name.eq_ignore_ascii_case("local") {
        return name;
    }
    let free = |name: &str| !taken.iter().any(|taken| taken.eq_ignore_ascii_case(name));
    let mut n = 1;
    let mut found = name.clone();
    while !free(&found) {
        n += 1;
        found = format!("{name}-{n}");
    }
    found
}

/// The computer of an address, without the account and the options.
fn host(address: &str) -> &str {
    let first = address.split_whitespace().next().unwrap_or(address);
    first.rsplit_once('@').map_or(first, |(_, host)| host)
}

/// Why a computer could not connect, as a sentence that says what to do.
/// `address` is what it was asked to connect to.
pub fn plain(reason: &str, address: &str) -> String {
    let (first, host) = (address.split_whitespace().next().unwrap_or(address), host(address));
    let has = |words: &[&str]| words.iter().any(|word| reason.contains(word));
    if has(&["Permission denied", "Too many authentication failures"]) {
        "The key was refused. Check ~/.ssh/config, then try again.".into()
    } else if has(&["identity file"]) {
        "Its key file is gone. Choose Edit… to give another, then try again.".into()
    } else if has(&["REMOTE HOST IDENTIFICATION HAS CHANGED"]) {
        "Its host key changed. Check ~/.ssh/known_hosts, then try again.".into()
    } else if has(&["Host key verification failed", "no matching host key type"]) {
        format!("Its host key is not known here. Run ssh {first} once in a Terminal, then try again.")
    } else if has(&["device identity changed"]) {
        "Another Moonship answers there now. Check that computer before you go on.".into()
    } else if has(&["Could not resolve", "not known", "nodename nor servname"]) {
        format!("{host} was not found. Check the address.")
    } else if has(&["timed out", "No route to host", "Connection refused", "unreachable", "Host is down", "Connection closed", "Connection reset"]) {
        format!("{host} did not answer. Is it on, and can you reach it with ssh?")
    } else if reason.contains("moonship") && has(&["not found", "No such file"]) {
        format!("Moonship is not installed on {host}. Install it there, then try again.")
    } else if has(&["incompatible bridge"]) {
        format!("The Moonship on {host} could not answer. Update it, then try again.")
    } else if reason.starts_with(bridge::UNREAD) {
        "How to reach it cannot be read any more. Choose Edit… to write it again.".into()
    } else if has(&["missing or invalid bridge"]) {
        "It is no longer saved. Add it again.".into()
    } else {
        // What SSH said comes last: the rest is the same each time.
        let said = reason.rsplit(". ").find(|part| !part.trim().is_empty()).unwrap_or(reason).trim().trim_end_matches('.');
        let said = said.split_once(" unavailable. ").map_or(said, |(_, rest)| rest);
        let said = said.trim_start_matches("offline ").trim_start_matches("retrying ").trim();
        if said.is_empty() { "It could not connect. Try again.".into() } else { format!("{}. Try again.", capital(said)) }
    }
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

type Read = mpsc::Receiver<Result<phone::Card, phone::Problem>>;

/// The code a phone scans to reach this computer over SSH.
struct Phone {
    reading: Option<Read>,
    card: Option<Result<phone::Card, phone::Problem>>,
    /// Come to from the rows, it goes back to them.
    rows: bool,
}

enum Face {
    List,
    Form(Box<Form>),
    Phone(Phone),
}

pub struct Computers {
    /// Where Settings shows its list (0.30); its form and a phone's code
    /// stay a card over Settings.
    pub inside: Option<crate::app::settings_screen::Place>,
    face: Face,
    /// The rows' names as they stand: they keep their places while the
    /// pointer is over the card.
    order: Vec<String>,
    /// The row it was opened for.
    marked: Option<String>,
    /// What was written for a new one and not saved.
    draft: Option<Form>,
    focus: Option<Spot>,
    hover: Option<Spot>,
    held: Option<Spot>,
    /// What the button held down did when it was pressed.
    meant: Option<Choice>,
    /// The row under the pointer: those above it stay, even gone, so that
    /// no other row moves under it.
    pointed: Option<usize>,
    /// How far the rows are scrolled, in points.
    top: f64,
    /// How Moonship on the computers stands, as the Sidebar tells it.
    pub others: Option<Others>,
    /// Whether the agents of a computer that is added are set up unless its
    /// tick is taken off: as this computer's are.
    pub sets_up: bool,
    /// The paired phones, under the computers.
    pub phones: Phones,
    /// The phones being read, or one's access being taken back: what was
    /// read after, and what went wrong.
    phones_job: Option<mpsc::Receiver<(Phones, Option<String>)>>,
    phones_read: Option<std::time::Instant>,
}

/// Sizes, in points, as the drawing has them.
const PAD: f64 = 22.;
const ROW: f64 = 56.;
/// Settings' column, and a group's caption over its box.
const COLUMN: f64 = 720.;
const GROUP: f64 = 17.;
const FIELD: f64 = 40.;
const LINE: f64 = 17.;
/// The caption over a field, with what parts it from the field.
const CAPTION: f64 = 18.;

/// The captions over the fields of the form, and what an empty address
/// shows.
const ADDRESS: &str = "SSH address";
const NAME: &str = "Name in the list";
const ADDRESS_EXAMPLE: &str = "dev@studio.local, or a name from ~/.ssh/config";
const SET_UP: &str = "Set up its agents too";

struct Layout {
    card: Rect,
    title: Option<Rect>,
    /// Where the rows are, and what they scroll in.
    list: Rect,
    rows: Vec<Rect>,
    spots: Vec<(Spot, Rect)>,
    /// What is said: under the title, under the fields, beside the code.
    lines: Vec<(String, Rect)>,
    code: Option<(Rect, i32)>,
    /// How high all rows are, in pixels.
    full: i32,
    /// What is said under the fields ends in an ellipsis.
    cut: bool,
    scale: f64,
    /// The fields of the form have their captions over them.
    captions: bool,
    /// Of a phone: the caption over the way it reaches this computer, the
    /// way's name where there is no choice of it, and what it takes.
    way: Option<Way>,
    /// The Phones block under the computers: its caption, a row a
    /// phone, or what is said where none is listed.
    phones: Option<PhonesLayout>,
    /// In Settings: the page's head, the groups' captions, and the boxes
    /// their rows stand in.
    head: Option<page::HeadLaid>,
    groups: Vec<(&'static str, Rect)>,
    boxes: Vec<Rect>,
}

/// Where the Phones block lies, scrolled with the computers.
#[derive(Default)]
struct PhonesLayout {
    caption: Rect,
    rows: Vec<Rect>,
    lines: Vec<(String, Rect)>,
}

/// How a phone's card says the way the phone reaches this computer.
struct Way {
    caption: Rect,
    name: Option<Rect>,
    lines: Vec<(String, Rect)>,
}

/// What stands over the way a phone reaches this computer.
fn way_caption() -> String {
    // Nothing is in capitals but a key cap.
    format!("The phone reaches {} over", if cfg!(target_os = "linux") { "this computer" } else { "this Mac" })
}

impl Layout {
    fn at(&self, x: f64, y: f64) -> Option<Spot> {
        let rows = |spot: &Spot| !matches!(spot, Spot::Row(_) | Spot::Button(_) | Spot::More(_) | Spot::Remove(_)) || self.list.contains(x, y);
        // Buttons lie on their rows: they come first.
        self.spots.iter().rev().find(|(spot, r)| r.contains(x, y) && rows(spot)).map(|(spot, _)| spot.clone())
    }

    fn rect(&self, spot: &Spot) -> Option<Rect> {
        self.spots.iter().find(|(s, _)| s == spot).map(|(_, r)| *r)
    }

    /// How far the rows can be scrolled: to the end of them.
    fn end(&self) -> f64 {
        f64::from((self.full - self.list.height).max(0)) / self.scale
    }
}

fn wide(style: Style, text: &str, scale: f64) -> i32 {
    (style.wide(text) * scale).ceil() as i32
}

fn wrap(text: &str, style: Style, room: f64) -> Vec<String> {
    style.face(|font| {
        multiline::lines_in(text, room, font, |s| font.and_then(|f| f.line(s)).map_or(s.chars().count() as f64 * 7., |l| l.bounds().0))
    })
    .into_iter()
    .map(|range| text[range].trim_end().to_owned())
    .collect()
}

impl Computers {
    /// Reads the phones while the list shows, again every few seconds; hears
    /// what was read. A failure to say comes back once.
    pub fn tend_phones(&mut self, view: View) -> Option<String> {
        let mut failed = None;
        if let Some(job) = &self.phones_job {
            match job.try_recv() {
                Ok((phones, why)) => {
                    self.phones_job = None;
                    self.phones = phones;
                    self.phones_read = Some(std::time::Instant::now());
                    failed = why;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.phones_job = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let stale = self.phones_read.is_none_or(|at| at.elapsed() >= std::time::Duration::from_secs(3));
        if matches!(self.face, Face::List) && self.phones_job.is_none() && stale {
            self.spawn_phones(view, None);
        }
        failed
    }

    /// What was read of the phones last.
    pub fn known(&self) -> Option<&Picture> {
        match &self.phones {
            Phones::Known(picture) => Some(picture),
            Phones::Reading => None,
        }
    }

    /// Takes back a phone's access, then reads the list again.
    pub fn remove_phone(&mut self, view: View, id: Id) {
        self.spawn_phones(view, Some(id));
    }

    fn spawn_phones(&mut self, view: View, remove: Option<Id>) {
        let (tx, rx) = mpsc::channel();
        let waker = view.waker();
        let spawned = std::thread::Builder::new().name("phones".into()).spawn(move || {
            let why = remove.and_then(|id| crate::network::change(crate::network::Change::Remove(id)).err()).map(|why| format!("The phone was not removed: {why}"));
            if tx.send((Phones::Known(crate::network::picture()), why)).is_ok() {
                waker.wake();
            }
        });
        if spawned.is_ok() {
            self.phones_job = Some(rx);
        }
    }

    pub fn open(marked: Option<String>, draft: Option<Form>) -> Self {
        Self { inside: None, face: Face::List, order: vec![], marked, draft, focus: None, hover: None, held: None, meant: None, pointed: None, top: 0., others: None, sets_up: false, phones: Phones::default(), phones_job: None, phones_read: None }
    }

    /// Back from a form or a phone's code to the list, keeping what was
    /// written for a new computer.
    pub fn show_list(&mut self) {
        if let Face::Form(form) = std::mem::replace(&mut self.face, Face::List)
            && form.written()
        {
            self.draft = Some(*form);
        }
        self.hover = None;
    }

    /// Whether it shows its list, not a form or a phone's code.
    pub fn listing(&self) -> bool {
        matches!(self.face, Face::List)
    }

    /// What was written in it for a new computer, as it goes away.
    pub fn into_draft(self) -> Option<Form> {
        match self.face {
            Face::Form(form) if form.written() => Some(*form),
            _ => self.draft,
        }
    }

    /// The form that waits for this computer, open or put away.
    pub fn form_for(&mut self, name: &str) -> Option<&mut Form> {
        match &mut self.face {
            Face::Form(form) if form.sent() == Some(name) => Some(form),
            _ => self.draft.as_mut().filter(|form| form.sent() == Some(name)),
        }
    }

    /// A computer added from what was put away: there is nothing left to
    /// write for it.
    pub fn added(&mut self, name: &str) {
        self.draft = self.draft.take().filter(|form| form.sent() != Some(name));
    }

    /// Whether a form waits for this computer on the card now.
    pub fn waits_for(&self, name: &str) -> bool {
        matches!(&self.face, Face::Form(form) if form.sent() == Some(name))
    }

    /// Back to the rows, once a change was saved.
    pub fn listed(&mut self) {
        self.face = Face::List;
        self.focus = None;
    }

    pub fn edit(&mut self, machine: &Machine) {
        self.face = Face::Form(Box::new(Form::editing(machine)));
        self.focus = Some(Spot::Address);
    }

    pub fn add(&mut self) {
        self.face = Face::Form(Box::new(self.draft.take().unwrap_or_else(Form::adding)));
        self.focus = Some(Spot::Address);
        self.select_field();
    }

    /// Whether text of it has the keyboard.
    pub fn typing(&self) -> bool {
        matches!(self.face, Face::Form(_)) && matches!(self.focus, Some(Spot::Address | Spot::Name))
    }

    /// Shows the code a phone scans: reading this computer's addresses and
    /// host keys takes a moment, beside the window. `rows`: it was come to
    /// from them.
    pub fn phone(&mut self, view: View, rows: bool) {
        let rows = match &self.face {
            Face::Phone(phone) => phone.rows,
            _ => rows,
        };
        let (tx, rx) = mpsc::channel();
        let waker = view.waker();
        let reading = std::thread::Builder::new().name("phone-code".into()).spawn(move || {
            if tx.send(phone::Card::local()).is_ok() {
                waker.wake();
            }
        });
        self.face = Face::Phone(Phone { reading: reading.is_ok().then_some(rx), card: None, rows });
        self.focus = None;
    }

    /// Takes what was read for a phone.
    pub fn wake(&mut self) -> bool {
        let Face::Phone(phone) = &mut self.face else { return false };
        let Some(reading) = &phone.reading else { return false };
        match reading.try_recv() {
            Err(mpsc::TryRecvError::Empty) => false,
            Ok(card) => {
                (phone.card, phone.reading) = (Some(card), None);
                true
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                (phone.card, phone.reading) = (Some(Err(phone::Problem::NoNetwork)), None);
                true
            }
        }
    }

    /// The networks a phone can reach this computer on, and the one the
    /// code is for.
    pub fn networks(&self) -> Vec<(&'static str, bool)> {
        match &self.face {
            Face::Phone(Phone { card: Some(Ok(card)), .. }) => (0..card.count()).map(|at| (card.network(at), at == card.selected)).collect(),
            _ => vec![],
        }
    }

    pub fn choose_network(&mut self, at: usize) {
        if let Face::Phone(Phone { card: Some(Ok(card)), .. }) = &mut self.face {
            card.choose(at);
        }
    }

    pub fn select_all(&mut self) {
        if let Face::Form(form) = &mut self.face {
            match self.focus {
                Some(Spot::Name) if form.editing.is_none() => form.name.select_all(),
                _ => {
                    self.focus = Some(Spot::Address);
                    form.address.select_all();
                }
            }
        }
    }

    /// The rows in their places: one that went stays as long as the
    /// pointer is on it or under it, and new ones come last.
    fn rows(&self, machines: &[Machine]) -> Vec<Machine> {
        let gone = |name: &String| Machine { name: name.clone(), address: String::new(), route: String::new(), link: Link::Busy("Removed"), older: None, refused: None };
        let mut rows: Vec<_> = self
            .order
            .iter()
            .enumerate()
            .filter_map(|(at, name)| match machines.iter().find(|m| &m.name == name) {
                Some(machine) => Some(machine.clone()),
                None => self.pointed.filter(|&pointed| at <= pointed).map(|_| gone(name)),
            })
            .collect();
        rows.extend(machines.iter().filter(|m| !self.order.contains(&m.name)).cloned());
        rows
    }

    /// Where a row's name and what is said of it are: an incoming one goes
    /// by its address.
    fn title(machine: &Machine) -> &str {
        if machine.link == Link::Incoming { &machine.address } else { &machine.name }
    }

    pub fn status(machine: &Machine) -> String {
        let here = if cfg!(target_os = "macos") { "this Mac" } else { "this computer" };
        match &machine.link {
            Link::Online => match (&machine.refused, machine.older) {
                (Some(why), _) => why.clone(),
                (None, Some(version)) => format!("Online · Moonship {version} · {}", machine.address),
                (None, None) => format!("Online · {}", machine.address),
            },
            Link::Connecting => "Connecting…".into(),
            // It tells nothing of how far it is.
            Link::Placing(Step::Updating(since)) if since.elapsed() > LONG => "Updating… Its own updater can take a few minutes.".into(),
            Link::Placing(now) => step(*now),
            Link::Retrying(None) => "Retrying…".into(),
            Link::Retrying(Some(trouble)) if trouble.absent => "Retrying… Moonship is not installed there".into(),
            Link::Retrying(Some(trouble)) => format!("Retrying… {}", trouble.while_retrying()),
            Link::Failed(trouble) if trouble.absent => "Moonship is not there yet".into(),
            Link::Failed(trouble) => trouble.says.clone(),
            Link::Offline => format!("Not connected · {}", machine.address),
            Link::Busy(what) => (*what).into(),
            Link::Incoming => format!("Working on {here}"),
        }
    }

    /// How a row stands, in the lines that `width` holds: what went wrong
    /// has a second one, in a row that stays as high, for the button of the
    /// next one may be about to be pressed. And whether some of it is cut.
    fn said(machine: &Machine, width: i32, scale: f64) -> (Vec<String>, bool) {
        let says = Self::status(machine);
        let room = f64::from(width.max(0)) / scale;
        let mut lines = if machine.troubled() { wrap(&says, Style::Message, room) } else { vec![says] };
        if lines.len() > 2 {
            let rest = lines.split_off(1).join(" ");
            lines.push(rest);
        }
        let cut = lines.last().is_some_and(|last| Style::Message.wide(last) > room);
        (lines, cut)
    }

    /// From where to where the words of a row go: beside its tile, and the
    /// dot where it has one, and up to its button.
    fn words_room(layout: &Layout, machine: &Machine, r: Rect, scale: f64) -> (i32, i32) {
        let px = |points: f64| (points * scale).round() as i32;
        let name = &machine.name;
        let end = layout.rect(&Spot::Button(name.clone())).or(layout.rect(&Spot::More(name.clone()))).map_or(r.x + r.width - px(12.), |b| b.x) - px(12.);
        let dot = if matches!(machine.link, Link::Failed(_) | Link::Busy("Removed")) { 0 } else { px(13.) };
        (r.x + px(12.) + px(34.) + px(12.) + dot, end)
    }

    /// What is said under the pointer: what a button of a sign alone does,
    /// and the whole of what a row has no room for.
    fn tip(&self, rows: &[Machine], layout: &Layout, scale: f64) -> Option<String> {
        match self.hover.as_ref()? {
            Spot::More(_) => Some("More for This Computer".to_owned()),
            Spot::Row(name) => {
                let (machine, &r) = rows.iter().zip(&layout.rows).find(|(machine, _)| machine.name == *name)?;
                let (from, to) = Self::words_room(layout, machine, r, scale);
                Self::said(machine, to - from, scale).1.then(|| Self::status(machine))
            }
            _ => None,
        }
    }

    fn lay_out(&self, rows: &[Machine], size: (usize, usize), scale: f64) -> Layout {
        match &self.face {
            Face::List => self.list_layout(rows, size, scale),
            Face::Form(form) => self.form_layout(form, rows, size, scale),
            Face::Phone(phone) => self.phone_layout(phone, size, scale),
        }
    }

    /// What the one press for all says, and whether there is nothing to press
    /// for now: where two or more of the computers have an older Moonship.
    /// One alone has it on its row. While they are updated it says how far
    /// that is, so that no other button comes to where it was pressed.
    fn all_words(&self, rows: &[Machine]) -> Option<(String, bool)> {
        let behind = behind(rows);
        match &self.others {
            _ if behind.len() > 1 => Some((update_words(&behind), false)),
            Some(going @ Others::Going(_, names)) if names.len() > 1 => Some((going.words()[1].clone(), true)),
            _ => None,
        }
    }

    /// The page's head.
    fn with_head<T>(&self, rows: &[Machine], with: impl FnOnce(&page::Head<'_>) -> T) -> T {
        let all = self.all_words(rows);
        let buttons = [page::Button::words("Add a Computer…"), page::Button::words("Connect a Phone…")];
        let main = all.as_ref().map(|(words, off)| page::Main { off: *off, ..page::Main::new(words) });
        with(&page::Head { plain: &buttons, main, ..page::Head::default() })
    }

    /// Settings' page of Computers and Phones: in its head Add a Computer…
    /// and Connect a Phone…; under it, in one column, the computers and the
    /// phones, each a group of rows in a box of its own. It can have fewer
    /// rows now than as it was scrolled: the last one is then at its foot,
    /// and never above it.
    fn list_layout(&self, rows: &[Machine], size: (usize, usize), scale: f64) -> Layout {
        let layout = self.list_layout_at(self.top, rows, size, scale);
        let end = layout.end();
        if self.top <= end { layout } else { self.list_layout_at(end, rows, size, scale) }
    }

    /// The same, its rows scrolled to `top`.
    fn list_layout_at(&self, top: f64, rows: &[Machine], size: (usize, usize), scale: f64) -> Layout {
        let px = |n: f64| (n * scale).round() as i32;
        // Always in Settings; were it not, over the whole window.
        let place = self.inside.unwrap_or_else(|| {
            let area = Rect { x: 0, y: 0, width: size.0 as i32, height: size.1 as i32 };
            Place { area, head: px(46.), from: px(22.), to: area.width - px(14.) }
        });
        let area = place.area;
        let head = self.with_head(rows, |head| page::head_at(place.head_rect(scale), head, scale));
        let off = self.all_words(rows).is_some_and(|(_, off)| off);
        let mut spots = vec![];
        for (part, spot) in [(page::Part::Plain(0), Spot::Add), (page::Part::Plain(1), Spot::Phone), (page::Part::Main, Spot::All), (page::Part::More, Spot::PageMore)] {
            if let Some(r) = head.spots.rect(part).filter(|_| spot != Spot::All || !off) {
                spots.push((spot, r));
            }
        }
        // What scrolls: all under the head.
        let below = area.y + place.head + px(1.);
        let list = Rect { x: area.x, y: below, width: area.width, height: (area.y + area.height - below).max(0) };
        let column = (area.width - px(2. * 24.)).min(px(COLUMN)).max(0);
        let x = area.x + (area.width - column) / 2;
        let top = (top * scale).round() as i32;
        let (mut groups, mut boxes, mut lines, mut layout_rows) = (vec![], vec![], vec![], vec![]);
        let mut y = list.y + px(18.) - top;
        // The computers.
        groups.push(("Computers", Rect { x: x + px(2.), y, width: column - px(4.), height: px(GROUP) }));
        y += px(GROUP + 7.);
        let from = y;
        if rows.is_empty() {
            let says = "Work on another computer as if it were this one. All it takes is SSH.";
            y += px(12.);
            for line in wrap(says, Style::Message, f64::from(column - px(28.)) / scale) {
                lines.push((line, Rect { x: x + px(14.), y, width: column - px(28.), height: px(17.) }));
                y += px(17.);
            }
            y += px(12.);
        }
        // A row's button stands in the same column on a row with no menu.
        let end = x + column - px(12.);
        let more_x = end - px(28.);
        for machine in rows {
            let r = Rect { x, y, width: column, height: px(ROW) };
            layout_rows.push(r);
            let pressable = !matches!(machine.link, Link::Busy(_) | Link::Incoming);
            if pressable {
                spots.push((Spot::Row(machine.name.clone()), r));
                spots.push((Spot::More(machine.name.clone()), Rect { x: more_x, y: r.y + (r.height - px(28.)) / 2, width: px(28.), height: px(28.) }));
            }
            if let Some((_, label)) = machine.choice() {
                let width = super::look::button_wide(label, false, scale);
                spots.push((Spot::Button(machine.name.clone()), Rect { x: more_x - px(8.) - width, y: r.y + (r.height - px(28.)) / 2, width, height: px(28.) }));
            }
            y += px(ROW);
        }
        boxes.push(Rect { x, y: from, width: column, height: y - from });
        y += px(18.);
        // The phones, under them.
        let mut block = PhonesLayout { caption: Rect { x: x + px(2.), y, width: column - px(4.), height: px(GROUP) }, ..PhonesLayout::default() };
        y += px(GROUP + 7.);
        let from = y;
        if let Some(said) = self.phones.says() {
            y += px(12.);
            for line in wrap(&said, Style::Message, f64::from(column - px(28.)) / scale) {
                block.lines.push((line, Rect { x: x + px(14.), y, width: column - px(28.), height: px(17.) }));
                y += px(17.);
            }
            y += px(12.);
        }
        for phone in self.phones.all() {
            let r = Rect { x, y, width: column, height: px(ROW) };
            let width = super::look::button_wide(REMOVE, false, scale);
            spots.push((Spot::Remove(phone.id.clone()), Rect { x: end - width, y: r.y + (r.height - px(28.)) / 2, width, height: px(28.) }));
            block.rows.push(r);
            y += px(ROW);
        }
        boxes.push(Rect { x, y: from, width: column, height: y - from });
        y += px(18.);
        let full = y + top - list.y;
        Layout { card: area, title: None, list, rows: layout_rows, spots, lines, code: None, full, cut: false, scale, captions: false, way: None, phones: Some(block), head: Some(head), groups, boxes }
    }

    fn form_layout(&self, form: &Form, rows: &[Machine], size: (usize, usize), scale: f64) -> Layout {
        let px = |n: f64| (n * scale).round() as i32;
        let place = picker::place(size, scale, 0);
        let (x, inner) = (place.x + px(PAD), place.width - 2 * px(PAD));
        let (hint, _) = form.hint();
        let mut lines = wrap(&hint, Style::Message, f64::from(inner - px(4.)) / scale);
        // A low window gives up the words under the fields, then the title,
        // never a field or the buttons.
        let most = size.1 as i32 - 2 * px(8.);
        let all = lines.len();
        let (mut title, mut gap) = (px(38.), px(16.));
        // The captions over the fields give way last.
        let mut caption = px(CAPTION);
        // Of one that is added, whether its agents are set up, under its
        // name; in the lowest window it goes as it stands, unseen.
        let mut tick = if form.editing.is_none() { px(12. + 22.) } else { 0 };
        let room = |title: i32, gap: i32, lines: usize, caption: i32, tick: i32| px(18. + 40. + 10. + 40. + 44. + 18.) + tick + 2 * caption + gap + title + if lines > 0 { px(10.) + px(LINE) * lines as i32 } else { 0 };
        if room(title, gap, all, caption, tick) > most {
            gap = px(10.);
        }
        while room(title, gap, lines.len(), caption, tick) > most && lines.len() > usize::from(form.says.is_some()) {
            lines.pop();
        }
        if room(title, gap, lines.len(), caption, tick) > most {
            title = 0;
            lines = wrap(&hint, Style::Message, f64::from(inner - px(4.)) / scale);
            if room(title, gap, usize::from(form.says.is_some()), caption, tick) > most {
                caption = 0;
            }
            if room(title, gap, usize::from(form.says.is_some()), caption, tick) > most {
                tick = 0;
            }
            while room(title, gap, lines.len(), caption, tick) > most && !lines.is_empty() {
                lines.pop();
            }
        }
        // What does not fit goes on the last line, which ends in an ellipsis.
        let cut = lines.len() < all && !lines.is_empty();
        if cut {
            let before: usize = lines[..lines.len() - 1].iter().map(|line| line.split_whitespace().count()).sum();
            let rest: Vec<_> = hint.split_whitespace().skip(before).collect();
            *lines.last_mut().unwrap() = rest.join(" ");
        }
        let height = room(title, gap, lines.len(), caption, tick).min(most);
        let card = picker::place(size, scale, height);
        let mut y = card.y + px(18.);
        let title = (title > 0).then(|| Rect { x, y, width: inner, height: px(24.) });
        y += if title.is_some() { px(38.) } else { 0 };
        let address = Rect { x, y: y + caption, width: inner, height: px(FIELD) };
        let name = Rect { y: address.y + px(FIELD + 10.) + caption, ..address };
        y = name.y + name.height;
        let set_up = (tick > 0).then(|| Rect { x: x + px(2.), y: y + tick - px(22.), width: px(24.) + wide(Style::Quiet, SET_UP, scale) + px(4.), height: px(22.) });
        y += tick;
        let mut said = vec![];
        if !lines.is_empty() {
            y += px(10.);
            for line in lines {
                said.push((line, Rect { x: x + px(2.), y, width: inner - px(4.), height: px(LINE) }));
                y += px(LINE);
            }
        }
        let buttons = (card.y + card.height - px(18. + 44.)).max(y + gap) + px(5.);
        // While it counts up, the button keeps its size.
        let label = match form.waits(rows) {
            Some(Link::Placing(Step::Looking | Step::Fetching(_) | Step::Sending(_))) => step(Step::Fetching(100)),
            _ => form.main_label(rows),
        };
        let width = |style: Style, label: &str| wide(style, label, scale) + px(28.);
        let main = width(Style::Heading, &label).max(px(76.));
        let main = Rect { x: x + inner - main, y: buttons, width: main, height: px(30.) };
        let back = Rect { x: main.x - px(8.) - width(Style::Tab, "Cancel"), width: width(Style::Tab, "Cancel"), ..main };
        let mut spots = vec![(Spot::Address, address), (Spot::Name, name), (Spot::Back, back), (Spot::Main, main)];
        spots.extend(set_up.map(|r| (Spot::SetUp, r)));
        Layout { card, title, list: Rect::default(), rows: vec![], spots, lines: said, code: None, full: 0, cut, scale, captions: caption > 0, way: None, phones: None, head: None, groups: vec![], boxes: vec![] }
    }

    fn phone_layout(&self, phone: &Phone, size: (usize, usize), scale: f64) -> Layout {
        let px = |n: f64| (n * scale).round() as i32;
        let most = size.1 as i32 - 2 * px(8.);
        let place = picker::place(size, scale, 0);
        let (x, inner) = (place.x + px(PAD), place.width - 2 * px(PAD));
        let modules = match &phone.card {
            Some(Ok(card)) => Some(card.code.side as i32 + 8),
            _ => None,
        };
        // The code beside the words where there is room, over them where
        // the card is narrow, and none where it would be too small to scan.
        let beside = inner >= px(440.) && modules.is_some();
        let fixed = px(18. + 38.) + px(16. + 44. + 18.);
        let networks = self.networks().len() > 1;
        let column = if beside { inner - px(220.) } else { inner };
        // The way it reaches this computer: a caption, the choice or its one
        // name, and a line of what it takes.
        let way = self.networks().into_iter().find(|(_, on)| *on).map(|(name, _)| name);
        let way_lines = way.and_then(phone::line).map(|line| wrap(&line, Style::Message, f64::from(column) / scale)).unwrap_or_default();
        let control = if networks { 28. } else { 18. };
        let text = |words: usize| px(18.) * words as i32 + if way.is_some() { px(14. + 14. + 4. + control + 6.) + px(16.) * way_lines.len() as i32 } else { 0 };
        let shown = |code: bool| wrap(&self.phone_words(phone, code).1, Style::Entry, f64::from(column) / scale);
        let room = most - fixed - if beside { 0 } else { text(shown(true).len()) + px(16.) };
        let code = modules.and_then(|side| {
            let unit = (px(200.).min(room).min(inner) / side).min(px(4.));
            (unit >= 2.max(px(1.5))).then_some((side * unit, unit))
        });
        let words = shown(code.is_some() || modules.is_none());
        let text = text(words.len());
        let body = match code {
            Some((side, _)) if beside => side.max(text),
            Some((side, _)) => side + px(16.) + text,
            None => text,
        };
        let height = (fixed + body).min(most);
        let card = picker::place(size, scale, height);
        let title = Rect { x, y: card.y + px(18.), width: inner, height: px(24.) };
        let top = title.y + px(38.);
        let (code, mut y, left) = match code {
            Some((side, unit)) if beside => (Some((Rect { x, y: top, width: side, height: side }, unit)), top + (side - text).max(0) / 2, x + side + px(24.)),
            Some((side, unit)) => (Some((Rect { x: x + (inner - side) / 2, y: top, width: side, height: side }, unit)), top + side + px(16.), x),
            None => (None, top, x),
        };
        let width = x + inner - left;
        let mut lines = vec![];
        for line in words {
            lines.push((line, Rect { x: left, y, width, height: px(18.) }));
            y += px(18.);
        }
        let mut spots = vec![];
        let way = way.map(|label| {
            let caption = Rect { x: left, y: y + px(14.), width, height: px(14.) };
            y = caption.y + px(18.);
            let mut name = None;
            if networks {
                let room = wide(Style::Tab, label, scale) + px(11. + 6. + 12. + 8.);
                spots.push((Spot::Network, Rect { x: left, y, width: room.min(width), height: px(28.) }));
            } else {
                name = Some(Rect { x: left, y, width, height: px(18.) });
            }
            y += px(control + 6.);
            let lines = way_lines
                .into_iter()
                .map(|line| {
                    let r = Rect { x: left, y, width, height: px(16.) };
                    y += px(16.);
                    (line, r)
                })
                .collect();
            Way { caption, name, lines }
        });
        let label = if matches!(phone.card, Some(Err(_))) { "Try Again" } else { "Done" };
        let main = (wide(Style::Heading, label, scale) + px(28.)).max(px(76.));
        let main = Rect { x: x + inner - main, y: card.y + card.height - px(18. + 44. - 5.), width: main, height: px(30.) };
        spots.push((Spot::Main, main));
        Layout { card, title: Some(title), list: Rect::default(), rows: vec![], spots, lines, code, full: 0, cut: false, scale, captions: false, way, phones: None, head: None, groups: vec![], boxes: vec![] }
    }

    /// The phone face's title and its one sentence, with the code shown or
    /// not.
    fn phone_words(&self, phone: &Phone, code: bool) -> (&'static str, String) {
        match &phone.card {
            None => ("Connect a Phone", "Reading the addresses of this computer…".into()),
            Some(Err(problem)) => {
                let (title, what) = problem.instructions();
                (title, what.into())
            }
            Some(Ok(card)) if code => ("Connect a Phone", format!("Scan this with Moonship on your phone to work here over SSH as {}.", card.user)),
            Some(Ok(_)) => ("Connect a Phone", "Make the window larger to show the code to scan.".into()),
        }
    }

    /// The parts Tab goes through, in order.
    fn order_of(&self, rows: &[Machine], layout: &Layout) -> Vec<Spot> {
        match &self.face {
            Face::List => {
                let named = |name: &str| [Spot::Row(name.into()), Spot::Button(name.into()), Spot::More(name.into())];
                let mut spots: Vec<_> = rows.iter().flat_map(|m| named(&m.name)).filter(|spot| layout.rect(spot).is_some()).collect();
                spots.extend(layout.spots.iter().filter(|(spot, _)| matches!(spot, Spot::Remove(_))).map(|(spot, _)| spot.clone()));
                // The head's buttons first, as they stand.
                let head: Vec<Spot> = [Spot::Add, Spot::Phone, Spot::All, Spot::PageMore].into_iter().filter(|spot| layout.rect(spot).is_some()).collect();
                head.into_iter().chain(spots).collect()
            }
            Face::Form(form) => {
                let mut spots = vec![Spot::Address];
                if form.editing.is_none() {
                    spots.extend([Spot::Name, Spot::SetUp]);
                }
                spots.extend([Spot::Back, Spot::Main]);
                spots.retain(|spot| layout.rect(spot).is_some());
                spots
            }
            Face::Phone(_) => layout.spots.iter().map(|(spot, _)| spot.clone()).collect(),
        }
    }

    pub fn input(&mut self, view: View, event: &Event, machines: &[Machine], size: (usize, usize), scale: f64) -> Outcome {
        view.request_frame();
        let listed = matches!(self.face, Face::List);
        let rows = self.rows(machines);
        let layout = self.lay_out(&rows, size, scale);
        let outcome = match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => self.key(view, key, &rows, &layout, machines),
            Event::Text(text) | Event::Paste(text) => {
                self.write(text, matches!(event, Event::Paste(_)), machines);
                Outcome::Stay
            }
            Event::Marked { text, selected } => {
                if let Some(field) = self.field() {
                    field.composing.clone_from(text);
                    field.composing_cursor = *selected;
                }
                Outcome::Stay
            }
            Event::Copy => {
                let text = match &mut self.face {
                    Face::Phone(Phone { card: Some(Ok(card)), .. }) => Some(card.json.clone()),
                    _ => self.field().and_then(|field| field.selected_text().map(str::to_owned)),
                };
                if let Some(text) = text {
                    let _ = view.set_pasteboard_text(&text);
                }
                Outcome::Stay
            }
            Event::Scroll(scroll) if matches!(self.face, Face::List) => {
                let by = if scroll.precise { scroll.dy / scale } else { scroll.dy * ROW };
                let end = layout.end();
                self.top = (self.top.min(end) - by).clamp(0., end);
                self.hover = None;
                Outcome::Stay
            }
            Event::Left => {
                (self.hover, self.held, self.pointed) = (None, None, None);
                Outcome::Stay
            }
            Event::Mouse(mouse) => {
                let was = self.tip(&rows, &layout, scale);
                let outcome = self.mouse(mouse, &rows, &layout, scale, machines);
                let tip = self.tip(&rows, &layout, scale);
                if tip != was {
                    view.tool_tip(tip.as_deref());
                }
                let over = layout.list.contains(mouse.x, mouse.y).then(|| layout.rows.iter().position(|r| r.contains(mouse.x, mouse.y))).flatten();
                self.pointed = over.filter(|_| listed && matches!(self.face, Face::List));
                outcome
            }
            _ => Outcome::Stay,
        };
        // Rows keep their places only under the pointer.
        self.order = match self.pointed {
            Some(_) => self.rows(machines).into_iter().map(|m| m.name).collect(),
            None => machines.iter().map(|m| m.name.clone()).collect(),
        };
        outcome
    }

    fn field(&mut self) -> Option<&mut TextField> {
        let Face::Form(form) = &mut self.face else { return None };
        match self.focus {
            Some(Spot::Address) => Some(&mut form.address),
            Some(Spot::Name) if form.editing.is_none() => Some(&mut form.name),
            _ => None,
        }
    }

    /// Text goes to the field in use, or to the address.
    fn write(&mut self, text: &str, pasted: bool, machines: &[Machine]) {
        if !matches!(self.face, Face::Form(_)) {
            return;
        }
        if !matches!(self.focus, Some(Spot::Address | Spot::Name)) {
            self.focus = Some(Spot::Address);
        }
        let Some(field) = self.field() else { return };
        field.clear_composing();
        if field.insert(text, pasted) {
            self.changed(machines);
        }
    }

    /// After a field changed: the name follows the address until it is
    /// written, and what went wrong is said no more.
    fn changed(&mut self, machines: &[Machine]) {
        let focus = self.focus.clone();
        let Face::Form(form) = &mut self.face else { return };
        form.says = None;
        if form.editing.is_some() {
            return;
        }
        if focus == Some(Spot::Name) {
            form.named = !form.name.value.trim().is_empty();
        }
        if !form.named {
            let taken: Vec<&str> = machines.iter().map(|m| m.name.as_str()).collect();
            form.name = TextField::new(suggest(&form.address.value, &taken), false);
        }
    }

    fn key(&mut self, view: View, key: &Key, rows: &[Machine], layout: &Layout, machines: &[Machine]) -> Outcome {
        let shift = key.modifiers & modifiers::SHIFT != 0;
        let plain = key.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION) == 0;
        if !key.composing {
            match key.code {
                0x35 if key.repeat => return Outcome::Stay,
                0x35 => return self.back(machines),
                0x24 | 0x4c if key.repeat => return Outcome::Stay,
                0x24 | 0x4c if plain => return self.press(&self.returns(), layout, rows, machines),
                0x30 => {
                    let order = self.order_of(rows, layout);
                    let at = self.focus.as_ref().and_then(|focus| order.iter().position(|spot| spot == focus));
                    let start = self.marked.as_ref().and_then(|name| order.iter().position(|spot| *spot == Spot::Row(name.clone())));
                    let next = match at {
                        Some(at) if shift => (at + order.len() - 1) % order.len(),
                        Some(at) => (at + 1) % order.len(),
                        None if shift => order.len() - 1,
                        None => start.unwrap_or(0),
                    };
                    self.focus = order.get(next).cloned();
                    self.select_field();
                    self.reveal(layout);
                    return Outcome::Stay;
                }
                // Up and down go from row to row, in the same column.
                0x7d | 0x7e if matches!(self.face, Face::List) && !rows.is_empty() => {
                    let names: Vec<_> = rows.iter().filter(|m| layout.rect(&Spot::Row(m.name.clone())).is_some()).map(|m| m.name.clone()).collect();
                    let now = match &self.focus {
                        Some(Spot::Row(name) | Spot::Button(name) | Spot::More(name)) => Some(name.clone()),
                        _ => self.marked.clone(),
                    };
                    let at = now.and_then(|name| names.iter().position(|n| *n == name));
                    let to = match (at, key.code == 0x7d) {
                        (Some(at), true) => (at + 1).min(names.len().saturating_sub(1)),
                        (Some(at), false) => at.saturating_sub(1),
                        (None, _) => 0,
                    };
                    if let Some(name) = names.get(to).cloned() {
                        let spot = match &self.focus {
                            Some(Spot::Button(_)) if layout.rect(&Spot::Button(name.clone())).is_some() => Spot::Button(name),
                            Some(Spot::More(_)) => Spot::More(name),
                            _ => Spot::Row(name),
                        };
                        self.focus = Some(spot);
                        self.reveal(layout);
                    }
                    return Outcome::Stay;
                }
                0x31 if !self.typing() => {
                    let Some(spot) = self.focus.clone() else { return Outcome::Stay };
                    return if key.repeat { Outcome::Stay } else { self.press(&spot, layout, rows, machines) };
                }
                _ => {}
            }
        }
        if !matches!(self.face, Face::Form(_)) {
            return Outcome::Stay;
        }
        if !matches!(self.focus, Some(Spot::Address | Spot::Name)) {
            self.focus = Some(Spot::Address);
        }
        if self.field().is_some_and(|field| field.edit_key(view, key)) {
            self.changed(machines);
        }
        Outcome::Stay
    }

    /// What Return presses: the button with the keys, or the main thing to
    /// do.
    fn returns(&self) -> Spot {
        match &self.focus {
            Some(spot @ (Spot::Row(_) | Spot::Button(_) | Spot::More(_) | Spot::Remove(_) | Spot::Add | Spot::Phone | Spot::All | Spot::PageMore | Spot::Back | Spot::Network)) => spot.clone(),
            _ if matches!(self.face, Face::List) => Spot::Add,
            _ => Spot::Main,
        }
    }

    /// A field gone to with Tab has all of it selected, to be written over.
    fn select_field(&mut self) {
        if let Some(field) = self.field() {
            field.select_all();
        }
    }

    /// Scrolls the row in use into sight.
    fn reveal(&mut self, layout: &Layout) {
        let (list, scale) = (layout.list, layout.scale);
        let r = match &self.focus {
            Some(Spot::Row(name) | Spot::Button(name) | Spot::More(name)) => layout.rect(&Spot::Row(name.clone())),
            // A phone's button is in the middle of its row.
            Some(spot @ Spot::Remove(_)) => layout.rect(spot).map(|r| {
                let high = (ROW * scale).round() as i32;
                Rect { y: r.y + (r.height - high) / 2, height: high, ..r }
            }),
            _ => None,
        };
        let Some(r) = r else { return };
        self.top = self.top.min(layout.end());
        let (above, below) = (list.y - r.y, r.y + r.height - (list.y + list.height));
        if above > 0 {
            self.top = (self.top - f64::from(above) / scale).max(0.);
        } else if below > 0 {
            self.top += f64::from(below) / scale;
        }
    }

    /// One step back: from a form or the code to the rows, from the rows
    /// out of the card. A computer being added stops connecting.
    fn back(&mut self, machines: &[Machine]) -> Outcome {
        self.held = None;
        match &mut self.face {
            Face::List | Face::Phone(Phone { rows: false, .. }) => Outcome::Close,
            Face::Phone(_) => {
                self.listed();
                Outcome::Stay
            }
            Face::Form(form) => {
                let waiting = if form.waiting(machines) { form.sent.take() } else { None };
                form.sent = None;
                // What was written for a new one is there again next time.
                if form.editing.is_none() {
                    self.draft = form.written().then(|| (**form).clone());
                }
                // Opened over Settings it gives Settings' list back; opened
                // alone, over Welcome, it goes.
                let alone = self.inside.is_none();
                self.listed();
                match waiting {
                    Some(name) => Outcome::Do(name, Choice::Cancel),
                    None if alone => Outcome::Close,
                    None => Outcome::Stay,
                }
            }
        }
    }

    fn press(&mut self, spot: &Spot, layout: &Layout, rows: &[Machine], machines: &[Machine]) -> Outcome {
        self.held = None;
        let row = |name: &str| rows.iter().find(|m| m.name == name);
        match spot {
            Spot::Row(name) => Outcome::Do(name.clone(), Choice::Show),
            Spot::Button(name) => match row(name).and_then(Machine::choice) {
                Some((choice, _)) => Outcome::Do(name.clone(), choice),
                None => Outcome::Stay,
            },
            Spot::More(name) => match layout.rect(spot) {
                Some(r) => Outcome::Menu(name.clone(), r),
                None => Outcome::Stay,
            },
            Spot::Add => {
                self.add();
                Outcome::Stay
            }
            Spot::Phone => Outcome::Phone,
            Spot::All => Outcome::All,
            Spot::PageMore => match layout.rect(spot) {
                Some(under) => Outcome::Folded { under, add: layout.rect(&Spot::Add).is_none(), phone: layout.rect(&Spot::Phone).is_none() },
                None => Outcome::Stay,
            },
            Spot::Network => layout.rect(spot).map_or(Outcome::Stay, Outcome::Networks),
            Spot::Back => self.back(machines),
            Spot::Main => self.main(machines),
            Spot::Address | Spot::Name => Outcome::Stay,
            Spot::SetUp => {
                if let Face::Form(form) = &mut self.face {
                    form.set_up = Some(!form.set_up.unwrap_or(self.sets_up));
                }
                Outcome::Stay
            }
            Spot::Remove(id) => Outcome::Remove(id.clone()),
        }
    }

    /// What the main button does.
    fn main(&mut self, machines: &[Machine]) -> Outcome {
        match &mut self.face {
            Face::List => Outcome::Stay,
            Face::Phone(phone) if matches!(phone.card, Some(Err(_))) => Outcome::Phone,
            Face::Phone(_) => Outcome::Close,
            Face::Form(form) => {
                if form.waiting(machines) {
                    return Outcome::Stay;
                }
                let others: Vec<Machine> = machines.iter().filter(|m| m.link != Link::Incoming).cloned().collect();
                let (name, route) = match form.check(&others) {
                    Ok(checked) => checked,
                    Err(says) => {
                        form.says = Some(Trouble::said(says));
                        return Outcome::Stay;
                    }
                };
                let (failed, absent) = (form.says.is_some(), form.absent());
                // What is being done about it stays in sight meanwhile.
                form.says = form.says.take().filter(|_| absent);
                let then = if absent { Next::Install } else { Next::Connect };
                match form.editing.clone() {
                    None => {
                        form.sent = Some(name.clone());
                        form.tried = Some((name.clone(), route.clone()));
                        Outcome::Add { name, route, then }
                    }
                    Some(_) if !failed && machines.iter().any(|m| m.name == name && m.route == route) => {
                        self.listed();
                        Outcome::Stay
                    }
                    Some(_) => {
                        form.sent = Some(name.clone());
                        Outcome::Set { name, route, then: if form.reconnect || failed { then } else { Next::Nothing } }
                    }
                }
            }
        }
    }

    fn mouse(&mut self, mouse: &Mouse, rows: &[Machine], layout: &Layout, scale: f64, machines: &[Machine]) -> Outcome {
        let spot = layout.at(mouse.x, mouse.y);
        match mouse.kind {
            MouseKind::Moved => {
                let fixed = matches!(&self.face, Face::Form(form) if form.editing.is_some());
                window::set_pointer(match &spot {
                    Some(Spot::Address) => Pointer::Text,
                    Some(Spot::Name) if !fixed => Pointer::Text,
                    Some(Spot::Name) | None => Pointer::Arrow,
                    Some(_) => Pointer::Link,
                });
                self.hover = spot;
            }
            MouseKind::Down if layout.head.as_ref().is_some_and(|head| head.unseen(mouse.x, mouse.y)) => {}
            // A right press on a computer's row: what its "…" offers, where
            // the pointer is.
            MouseKind::Down if mouse.second() => {
                if let Some(Spot::Row(name) | Spot::Button(name) | Spot::More(name)) = spot
                    && layout.rect(&Spot::More(name.clone())).is_some()
                {
                    return Outcome::Menu(name, Rect::default());
                }
            }
            MouseKind::Down if mouse.button == 0 => {
                if !layout.card.contains(mouse.x, mouse.y) {
                    // In Settings the rest is Settings'.
                    if self.inside.is_some() && matches!(self.face, Face::List) {
                        return Outcome::Stay;
                    }
                    return Outcome::Close;
                }
                match spot {
                    Some(field @ (Spot::Address | Spot::Name)) => {
                        let editing = matches!(&self.face, Face::Form(form) if form.editing.is_some());
                        if field == Spot::Name && editing {
                            return Outcome::Stay;
                        }
                        let r = layout.rect(&field).unwrap_or_default();
                        self.focus = Some(field.clone());
                        let room = self.text_room(&field, r, scale);
                        let shift = mouse.modifiers & modifiers::SHIFT != 0;
                        if let Some(text) = self.field() {
                            text.locate_in(Style::Body, mouse.x, room, scale, shift, mouse.clicks);
                            text.dragging = true;
                        }
                    }
                    // A menu opens on the press, as everywhere.
                    Some(spot @ (Spot::More(_) | Spot::Network | Spot::PageMore)) => {
                        self.focus = None;
                        return self.press(&spot, layout, rows, machines);
                    }
                    spot => {
                        self.meant = Self::choice(spot.as_ref(), rows);
                        self.held = spot;
                        if !matches!(self.face, Face::Form(_)) {
                            self.focus = None;
                        }
                    }
                }
            }
            MouseKind::Dragged => {
                if let Some(field @ (Spot::Address | Spot::Name)) = self.focus.clone()
                    && let Some(r) = layout.rect(&field)
                {
                    let room = self.text_room(&field, r, scale);
                    if let Some(text) = self.field().filter(|text| text.dragging) {
                        text.locate_in(Style::Body, mouse.x, room, scale, true, 1);
                    }
                }
            }
            MouseKind::Up => {
                if let Some(text) = self.field() {
                    text.dragging = false;
                }
                // Only what is still under the pointer, and would do the same:
                // a refresh can turn Disconnect into Connect while it is held.
                let held = self.held.take().filter(|held| Some(held) == spot.as_ref() && Self::choice(Some(held), rows) == self.meant);
                if let Some(held) = held {
                    return self.press(&held, layout, rows, machines);
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    /// Where a field's text goes: the name leaves room for what it is.
    fn text_room(&self, field: &Spot, r: Rect, scale: f64) -> Rect {
        let px = |n: f64| (n * scale).round() as i32;
        let _ = field;
        Rect { x: r.x + px(13.), width: (r.width - px(26.)).max(0), ..r }
    }

    /// Draws it over the window, and tells where the caret is. Its form
    /// and a phone's code stand over Settings' list, which stays under
    /// their scrim.
    pub fn draw(&self, machines: &[Machine], size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let rows = self.rows(machines);
        if self.inside.is_some() || matches!(self.face, Face::List) {
            let list = self.list_layout(&rows, size, scale);
            self.draw_rows(&rows, &list, theme, &mut Paint { marks: &mut *marks, scale });
            if matches!(self.face, Face::List) {
                return None;
            }
        }
        let layout = self.lay_out(&rows, size, scale);
        picker::behind(size, theme, marks);
        card::frame(layout.card, scale, theme, marks);
        let c = &theme.chrome;
        let mut p = Paint { marks, scale };
        let title = match &self.face {
            Face::List => String::new(),
            Face::Form(form) => form.editing.as_ref().map_or_else(|| "Add a Computer".to_owned(), |name| format!("Edit “{name}”")),
            Face::Phone(phone) => self.phone_words(phone, true).0.to_owned(),
        };
        if let Some(r) = layout.title {
            p.text(r, &title, Style::Dialog, Align::Start, c.label);
        }
        match &self.face {
            Face::List => None,
            Face::Form(form) => self.draw_form(form, machines, &layout, theme, &mut p),
            Face::Phone(phone) => {
                self.draw_phone(phone, &layout, theme, &mut p);
                None
            }
        }
    }

    /// What a row's button does now.
    fn choice(spot: Option<&Spot>, rows: &[Machine]) -> Option<Choice> {
        let Some(Spot::Button(name)) = spot else { return None };
        rows.iter().find(|m| &m.name == name).and_then(Machine::choice).map(|(choice, _)| choice)
    }

    fn lit(&self, spot: &Spot) -> bool {
        self.hover.as_ref() == Some(spot) || self.held.as_ref() == Some(spot)
    }

    /// The page's head, part by part, as the pointer and the keys light it.
    fn head_lit(&self) -> page::Lit {
        let part = |spot: &Spot| match spot {
            Spot::Add => Some(page::Part::Plain(0)),
            Spot::Phone => Some(page::Part::Plain(1)),
            Spot::All => Some(page::Part::Main),
            Spot::PageMore => Some(page::Part::More),
            _ => None,
        };
        page::Lit { hover: self.hover.as_ref().and_then(part), pressed: self.held.as_ref().and_then(part), keys: self.focus.as_ref().and_then(part) }
    }

    /// A row's tile: its icon on the quiet ground of a tile.
    fn tile(p: &mut Paint<'_, '_>, r: Rect, icon: Icon, theme: &Theme) -> i32 {
        let c = &theme.chrome;
        let side = p.px(34.);
        let tile = Rect { x: r.x + p.px(12.), y: r.y + (r.height - side) / 2, width: side, height: side };
        p.fill(tile, 9., tint(c.label, 0x14));
        p.sized(tile, icon, 19., c.secondary);
        tile.x + tile.width + p.px(12.)
    }

    fn draw_rows(&self, rows: &[Machine], layout: &Layout, theme: &Theme, p: &mut Paint<'_, '_>) {
        let c = &theme.chrome;
        let scale = p.scale;
        if let Some(head) = &layout.head {
            self.with_head(rows, |words| page::head(p, head, words, self.head_lit(), theme, &mut page::quiet));
        }
        let list = layout.list;
        p.marks.push(Mark::Clip(Some(list)));
        for (name, r) in &layout.groups {
            p.text(*r, name, Style::Heading, Align::Start, c.label);
        }
        if let Some(block) = &layout.phones {
            p.text(block.caption, "Phones", Style::Heading, Align::Start, c.label);
        }
        for r in &layout.boxes {
            super::look::group(p, *r, theme);
        }
        for (said, r) in layout.lines.iter().chain(layout.phones.iter().flat_map(|block| &block.lines)) {
            p.text(*r, said, Style::Message, Align::Start, c.secondary);
        }
        // A rule between two rows of a box.
        let rule = |p: &mut Paint<'_, '_>, r: Rect, first: bool| {
            if !first {
                p.fill(Rect { x: r.x + p.px(1.), y: r.y, width: r.width - p.px(2.), height: p.px(1.).max(1) }, 0., theme.edge());
            }
        };
        for (at, (machine, &r)) in rows.iter().zip(&layout.rows).enumerate() {
            if r.y + r.height < list.y || r.y > list.y + list.height {
                continue;
            }
            let name = &machine.name;
            let row = Spot::Row(name.clone());
            let inner = Rect { x: r.x + p.px(1.), y: r.y + p.px(1.), width: r.width - p.px(2.), height: r.height - p.px(2.) };
            if self.lit(&row) || self.marked.as_ref() == Some(name) || self.focus.as_ref() == Some(&row) {
                // On a white card the light theme's hover would hardly show.
                p.fill(inner, 9., if theme.is_dark() { c.hover } else { c.focus_on_card() });
            }
            if self.focus.as_ref() == Some(&row) {
                ring(p, inner, 9., theme);
            }
            rule(p, r, at == 0);
            let x = Self::tile(p, r, Icon::Monitor, theme);
            let (from, end) = Self::words_room(layout, machine, r, scale);
            let (lines, _) = Self::said(machine, end - from, scale);
            let gone = machine.link == Link::Busy("Removed");
            let ink = if gone { c.tertiary } else { c.label };
            // A second line has its room of what is left over and under one.
            let (name_y, line_y) = if lines.len() > 1 { (4., 22.) } else { (10., 30.) };
            p.text(Rect { x, y: r.y + p.px(name_y), width: end - x, height: p.px(17.) }, &visible(Self::title(machine)), Style::Name, Align::Start, ink);
            let line = Rect { x: from, y: r.y + p.px(line_y), width: end - from, height: p.px(15.) };
            let dot = match machine.link {
                Link::Online | Link::Incoming => Some(c.status[3]),
                Link::Connecting | Link::Placing(_) | Link::Retrying(_) => Some(c.status[2]),
                Link::Busy(_) if !gone => Some(c.status[2]),
                Link::Offline => Some(c.tertiary),
                _ => None,
            };
            if let Some(ink) = dot {
                let side = p.px(7.);
                p.fill(Rect { x, y: line.y + (line.height - side) / 2, width: side, height: side }, 3.5, tint(ink, 255));
            }
            let ink = if machine.troubled() { theme.status_label("error") } else { c.secondary };
            for (at, words) in (0..).zip(&lines) {
                p.text(Rect { y: line.y + at * line.height, ..line }, words, Style::Message, Align::Start, ink);
            }
            if let (Some(b), Some((_, label))) = (layout.rect(&Spot::Button(name.clone())), machine.choice()) {
                let spot = Spot::Button(name.clone());
                let state = super::look::State::hover(self.lit(&spot)).focused(self.focus.as_ref() == Some(&spot));
                super::look::button(p, b, label, None, super::look::Kind::Plain, state, theme);
            }
            if let Some(m) = layout.rect(&Spot::More(name.clone())) {
                let spot = Spot::More(name.clone());
                if self.focus.as_ref() == Some(&spot) {
                    super::look::ring(p, m, crate::app::theme::scale::CONTROL, theme);
                }
                let lit = super::look::lit(m, self.lit(&spot));
                if lit {
                    p.fill(m, crate::app::theme::scale::CONTROL, theme.over());
                }
                p.sized(m, Icon::More, 16., if lit { c.label } else { c.secondary });
            }
        }
        if let Some(block) = &layout.phones {
            for (at, (phone, &r)) in self.phones.all().into_iter().zip(&block.rows).enumerate() {
                rule(p, r, at == 0);
                let x = Self::tile(p, r, Icon::Phone, theme);
                let spot = Spot::Remove(phone.id.clone());
                let end = layout.rect(&spot).map_or(r.x + r.width, |b| b.x) - p.px(12.);
                p.text(Rect { x, y: r.y + p.px(10.), width: end - x, height: p.px(17.) }, called(phone), Style::Name, Align::Start, c.label);
                p.text(Rect { x, y: r.y + p.px(30.), width: end - x, height: p.px(15.) }, &stands(phone), Style::Message, Align::Start, c.secondary);
                if let Some(b) = layout.rect(&spot) {
                    let state = super::look::State::hover(self.lit(&spot)).focused(self.focus.as_ref() == Some(&spot));
                    super::look::button(p, b, REMOVE, None, super::look::Kind::Plain, state, theme);
                }
            }
        }
        p.marks.push(Mark::Clip(None));
        if layout.full > list.height && list.height > 0 {
            let track = list;
            let height = (track.height * track.height / layout.full).max(p.px(24.));
            let most = f64::from(layout.full - track.height);
            let y = track.y + (f64::from(track.height - height) * (self.top * scale / most).clamp(0., 1.)) as i32;
            p.fill(Rect { x: track.x + track.width - p.px(5.), y, width: p.px(3.), height }, 1.5, tint(c.secondary, 0x6e));
        }
    }

    /// A button of the card's foot: the main one blue, the card's one.
    #[allow(clippy::too_many_arguments)]
    fn button(&self, p: &mut Paint<'_, '_>, r: Rect, spot: &Spot, label: &str, main: bool, off: bool, theme: &Theme) {
        use super::look::{Kind, State};
        let state = State { hover: self.lit(spot) && !off, pressed: false, off, focus: self.focus.as_ref() == Some(spot) };
        super::look::button(p, r, label, None, if main { Kind::Main } else { Kind::Plain }, state, theme);
    }

    fn draw_form(&self, form: &Form, machines: &[Machine], layout: &Layout, theme: &Theme, p: &mut Paint<'_, '_>) -> Option<Rect> {
        let c = &theme.chrome;
        let scale = p.scale;
        let mut caret = None;
        for field in [Spot::Address, Spot::Name] {
            let Some(r) = layout.rect(&field) else { continue };
            let fixed = field == Spot::Name && form.editing.is_some();
            let focused = self.focus.as_ref() == Some(&field);
            super::look::field(p, r, super::look::State::REST.focused(focused).off(fixed), theme);
            let room = self.text_room(&field, r, scale);
            let text = if field == Spot::Address { &form.address } else { &form.name };
            // Its caption over it, which stays while it is typed in.
            if layout.captions {
                // A field's label as it is written, in the secondary ink.
                p.text(caption_of(r, scale), if field == Spot::Address { ADDRESS } else { NAME }, Style::Caption, Align::Start, c.secondary);
            }
            if fixed {
                p.text(room, &visible(&text.value), Style::Body, Align::Start, c.secondary);
                continue;
            }
            let hint = if field == Spot::Address { ADDRESS_EXAMPLE } else { "" };
            if let Some(at) = text.paint_in(Style::Body, p, theme, room, focused, hint) {
                caret = Some(at);
            }
        }
        if let Some(r) = layout.rect(&Spot::SetUp) {
            let state = super::look::State::hover(self.lit(&Spot::SetUp)).focused(self.focus == Some(Spot::SetUp));
            super::look::check(p, Rect { y: r.y + (r.height - p.px(16.)) / 2, width: p.px(16.), height: p.px(16.), ..r }, form.set_up.unwrap_or(self.sets_up), state, theme);
            p.text(Rect { x: r.x + p.px(24.), width: r.width - p.px(24.), ..r }, SET_UP, Style::Quiet, Align::Start, c.label);
        }
        let (_, wrong) = form.hint();
        for (line, r) in &layout.lines {
            p.text(*r, line, Style::Message, Align::Start, if wrong { theme.status_label("error") } else { c.secondary });
        }
        let waiting = form.waiting(machines);
        for (spot, label, main) in [(Spot::Back, "Cancel", false), (Spot::Main, &*form.main_label(machines), true)] {
            if let Some(r) = layout.rect(&spot) {
                self.button(p, r, &spot, label, main, main && waiting, theme);
            }
        }
        caret
    }

    fn draw_phone(&self, phone: &Phone, layout: &Layout, theme: &Theme, p: &mut Paint<'_, '_>) {
        let c = &theme.chrome;
        if let (Some((square, unit)), Some(Ok(card))) = (layout.code, &phone.card) {
            draw_code(p, &card.code, square, unit);
        }
        for (line, r) in &layout.lines {
            p.text(*r, line, Style::Entry, Align::Start, c.secondary);
        }
        let label = self.networks().into_iter().find(|(_, on)| *on).map_or("", |(name, _)| name);
        if let Some(way) = &layout.way {
            p.text(way.caption, &way_caption(), Style::Caption, Align::Start, c.secondary);
            if let Some(r) = way.name {
                p.text(r, label, Style::Tab, Align::Start, c.label);
            }
            for (line, r) in &way.lines {
                p.text(*r, line, Style::Message, Align::Start, c.secondary);
            }
        }
        if let Some(r) = layout.rect(&Spot::Network) {
            if self.focus.as_ref() == Some(&Spot::Network) {
                ring(p, r, 8., theme);
            }
            p.fill(r, 8., tint(c.label, if super::look::lit(r, self.lit(&Spot::Network)) { 0x20 } else { 0x12 }));
            let label = self.networks().into_iter().find(|(_, on)| *on).map_or("", |(name, _)| name);
            p.text(Rect { x: r.x + p.px(11.), width: r.width - p.px(30.), ..r }, label, Style::Tab, Align::Start, c.label);
            p.sized(Rect { x: r.x + r.width - p.px(20.), width: p.px(12.), ..r }, Icon::Down, 12., c.tertiary);
        }
        if let Some(r) = layout.rect(&Spot::Main) {
            let label = if matches!(phone.card, Some(Err(_))) { "Try Again" } else { "Done" };
            self.button(p, r, &Spot::Main, label, true, false, theme);
        }
    }

    pub fn describe(&self, machines: &[Machine], size: (usize, usize), scale: f64) -> String {
        let rows = self.rows(machines);
        let layout = self.lay_out(&rows, size, scale);
        let mut out = String::new();
        let face = match &self.face {
            Face::List => "list",
            Face::Form(form) if form.editing.is_some() => "edit",
            Face::Form(_) => "add",
            Face::Phone(Phone { card: Some(Err(_)), .. }) => "phone-help",
            Face::Phone(_) => "phone",
        };
        let _ = writeln!(out, "computers card {} {face}", layout.card);
        let focus = |spot: &Spot| if self.focus.as_ref() == Some(spot) { " focus" } else { "" };
        match &self.face {
            Face::List => {
                for (said, r) in &layout.lines {
                    let _ = writeln!(out, "computers-says {r} {said}");
                }
                for (machine, r) in rows.iter().zip(&layout.rows) {
                    let name = &machine.name;
                    let shown = r.y + r.height > layout.list.y && r.y < layout.list.y + layout.list.height;
                    if !shown {
                        continue;
                    }
                    let marked = if self.marked.as_ref() == Some(name) { " marked" } else { "" };
                    let row = Spot::Row(name.clone());
                    let _ = writeln!(out, "computers-row {name} {r} {}{marked}{} | {} | {}", machine.link.word(), focus(&row), visible(Self::title(machine)), Self::status(machine));
                    if let (Some(b), Some((_, label))) = (layout.rect(&Spot::Button(name.clone())), machine.choice()) {
                        let _ = writeln!(out, "computers-button {name} {b}{} {label}", focus(&Spot::Button(name.clone())));
                    }
                    if let Some(m) = layout.rect(&Spot::More(name.clone())) {
                        let _ = writeln!(out, "computers-more {name} {m}{}", focus(&Spot::More(name.clone())));
                    }
                }
                if let Some(block) = &layout.phones {
                    let _ = writeln!(out, "projects-phones {} Phones", block.caption);
                    for (said, r) in &block.lines {
                        let _ = writeln!(out, "projects-phones-says {r} {said}");
                    }
                    for (at, (phone, r)) in self.phones.all().into_iter().zip(&block.rows).enumerate() {
                        let _ = writeln!(out, "projects-phone {} {r} {} | {}", at + 1, called(phone), stands(phone));
                        let spot = Spot::Remove(phone.id.clone());
                        if let Some(b) = layout.rect(&spot) {
                            let _ = writeln!(out, "projects-phone-remove {} {b}{} {REMOVE}", at + 1, focus(&spot));
                        }
                    }
                }
                for (spot, word) in [(Spot::Add, "computers-add"), (Spot::Phone, "computers-phone"), (Spot::PageMore, "computers-page-more")] {
                    if let Some(r) = layout.rect(&spot) {
                        let _ = writeln!(out, "{word} {r}{}", focus(&spot));
                    }
                }
                let all = layout.head.as_ref().and_then(|head| head.spots.rect(page::Part::Main));
                if let Some((r, (words, off))) = all.zip(self.all_words(&rows)) {
                    let _ = writeln!(out, "computers-update-all {r}{}{} {words}", if off { " dim" } else { "" }, focus(&Spot::All));
                }
            }
            Face::Form(form) => {
                for (spot, word, field) in [(Spot::Address, "address", &form.address), (Spot::Name, "name", &form.name)] {
                    let Some(r) = layout.rect(&spot) else { continue };
                    let how = match spot {
                        Spot::Name if form.editing.is_some() => " fixed",
                        Spot::Name if form.named => " written",
                        Spot::Name => " follows",
                        _ => "",
                    };
                    if layout.captions {
                        let _ = writeln!(out, "computers-caption {word} {} {}", caption_of(r, scale), if spot == Spot::Address { ADDRESS } else { NAME });
                    }
                    let _ = writeln!(out, "computers-field {word} {r}{how}{}{} text {}", focus(&spot), field.describe(), visible(&field.value));
                    if spot == Spot::Address && field.value.is_empty() && field.composing.is_empty() {
                        let _ = writeln!(out, "computers-example address {} {ADDRESS_EXAMPLE}", self.text_room(&spot, r, scale));
                    }
                }
                if let Some(r) = layout.rect(&Spot::SetUp) {
                    let _ = writeln!(out, "computers-set-up {r} {}{} {SET_UP}", if form.set_up.unwrap_or(self.sets_up) { "on" } else { "off" }, focus(&Spot::SetUp));
                }
                // Where its lines are drawn, if any, and all it says.
                let (said, wrong) = form.hint();
                let shown = match (layout.lines.first(), layout.lines.last()) {
                    (Some((_, first)), Some((_, last))) => Rect { height: last.y + last.height - first.y, ..*first },
                    _ => Rect::default(),
                };
                let cut = if layout.cut { " cut" } else { "" };
                let _ = writeln!(out, "computers-hint {} {shown}{cut} {said}", if wrong { "wrong" } else { "plain" });
                for (spot, word, label) in [(Spot::Back, "computers-cancel", "Cancel"), (Spot::Main, "computers-main", &*form.main_label(machines))] {
                    if let Some(r) = layout.rect(&spot) {
                        let off = if spot == Spot::Main && form.waiting(machines) { " off" } else { "" };
                        let _ = writeln!(out, "{word} {r}{off}{} {label}", focus(&spot));
                    }
                }
            }
            Face::Phone(_) => {
                let said: Vec<_> = layout.lines.iter().map(|(line, _)| line.as_str()).collect();
                let _ = writeln!(out, "computers-says {} {}", layout.card, said.join(" "));
                if let Some((r, _)) = layout.code {
                    let _ = writeln!(out, "computers-code {r}");
                }
                let label = self.networks().into_iter().find(|(_, on)| *on).map_or("", |(name, _)| name);
                if let Some(r) = layout.rect(&Spot::Network) {
                    let _ = writeln!(out, "computers-network {r}{} {label}", focus(&Spot::Network));
                }
                if let Some(way) = &layout.way {
                    let _ = writeln!(out, "computers-way-caption network {} {}", way.caption, way_caption());
                    if let Some(r) = way.name {
                        let _ = writeln!(out, "computers-way network {r} {label}");
                    }
                    if let (Some((_, first)), Some((_, last)), Some(line)) = (way.lines.first(), way.lines.last(), phone::line(label)) {
                        let r = Rect { height: last.y + last.height - first.y, ..*first };
                        let _ = writeln!(out, "computers-way-line network {r} {line}");
                    }
                }
                if let Some(r) = layout.rect(&Spot::Main) {
                    let _ = writeln!(out, "computers-main {r}{}", focus(&Spot::Main));
                }
            }
        }
        out
    }
}

/// Where the caption of a field stands: over it, from its text's start.
fn caption_of(field: Rect, scale: f64) -> Rect {
    let px = |n: f64| (n * scale).round() as i32;
    Rect { x: field.x + px(2.), y: field.y - px(CAPTION), width: field.width - px(4.), height: px(14.) }
}

/// The ring of the part the keyboard is on: a larger shape behind it, and
/// the card's face over its middle.
fn ring(p: &mut Paint<'_, '_>, r: Rect, radius: f64, theme: &Theme) {
    let edge = p.px(2.);
    let around = Rect { x: r.x - edge, y: r.y - edge, width: r.width + 2 * edge, height: r.height + 2 * edge };
    p.fill(around, radius + 2., tint(theme.accent(), 0xc0));
    p.fill(r, radius, tint(theme.chrome.card, 0xff));
}

/// Dark runs of modules on white, whatever the theme: as a phone's camera
/// reads them best.
fn draw_code(p: &mut Paint<'_, '_>, code: &qr::Code, square: Rect, unit: i32) {
    p.fill(square, 6., [255; 4]);
    for (y, row) in code.modules.chunks_exact(code.side).enumerate() {
        let mut x = 0;
        while x < row.len() {
            if !row[x] {
                x += 1;
                continue;
            }
            let start = x;
            while x < row.len() && row[x] {
                x += 1;
            }
            let run = Rect { x: square.x + (start as i32 + 4) * unit, y: square.y + (y as i32 + 4) * unit, width: (x - start) as i32 * unit, height: unit };
            p.fill(run, 0., [0, 0, 0, 255]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(name: &str, link: Link) -> Machine {
        Machine { name: name.into(), address: format!("dev@{name}.local"), route: format!("dev@{name}.local"), link, older: None, refused: None }
    }

    fn phone(id: Id, name: &str) -> Device {
        let kind = crate::network::picture::Kind::Phone;
        Device { id, former: None, name: name.into(), kind, stands: Stands::Present, why: String::new(), system: String::new(), moonship: String::new(), all: false, older: false, ssh: false }
    }

    #[test]
    fn a_name_follows_the_address_as_a_profile_can_have_it() {
        for (address, name) in [
            ("dev@studio.local", "studio"),
            ("studio", "studio"),
            ("ops@build-box.example.com --port 2222", "build-box"),
            ("192.168.1.20", "192.168.1.20"),
            ("dev@2001:db8::7", "2001-db8--7"),
            ("dev@[fe80::1]", "fe80--1"),
            ("dev@_x.example", "x"),
            ("", ""),
        ] {
            assert_eq!(suggest(address, &[]), name, "{address}");
        }
        // Not one the list has already.
        assert_eq!(suggest("dev@studio", &["Studio"]), "studio-2");
        assert_eq!(suggest("dev@studio", &["studio", "studio-2"]), "studio-3");
        assert_eq!(suggest(&format!("{}.local", "a".repeat(60)), &[]).len(), 44);
    }

    #[test]
    fn a_failure_says_what_is_wrong_and_what_to_do() {
        let refused = "studio unavailable. offline SSH ended before the remote Moonship answered. Permission denied (publickey).";
        assert_eq!(plain(refused, "dev@studio.local"), "The key was refused. Check ~/.ssh/config, then try again.");
        let silent = "SSH handshake timed out";
        assert_eq!(plain(silent, "dev@studio.local --port 22"), "studio.local did not answer. Is it on, and can you reach it with ssh?");
        let missing = "SSH ended before the remote Moonship answered. sh: 1: /opt/moonship: not found";
        assert_eq!(plain(missing, "dev@box"), "Moonship is not installed on box. Install it there, then try again.");
        let unknown = "SSH ended before the remote Moonship answered. Host key verification failed.";
        assert_eq!(plain(unknown, "dev@box"), "Its host key is not known here. Run ssh dev@box once in a Terminal, then try again.");
        let changed = "SSH ended before the remote Moonship answered. REMOTE HOST IDENTIFICATION HAS CHANGED. Host key verification failed.";
        assert_eq!(plain(changed, "dev@box"), "Its host key changed. Check ~/.ssh/known_hosts, then try again.");
        let odd = "studio unavailable. offline something new happened.";
        assert_eq!(plain(odd, "dev@studio"), "Something new happened. Try again.");
        let left = "studio unavailable. offline the login it was connected in has ended";
        assert_eq!(plain(left, "dev@studio"), "The login it was connected in has ended. Try again.");
        for raw in [refused, silent, missing, odd] {
            assert!(!plain(raw, "dev@studio").contains("unavailable"), "{raw}");
        }
    }

    #[test]
    fn only_a_computer_that_lacks_moonship_is_offered_it() {
        let read = |system: &str| Trouble::read(&format!("box unavailable. offline SSH ended before the remote Moonship answered. moonship: not found on {system}."), "dev@box.local --port 22");
        let linux = read("Linux x86_64");
        assert!(linux.absent && linux.says.starts_with("Moonship is not on box.local yet."), "{linux:?}");
        let mac = read("Darwin arm64");
        assert!(mac.absent && mac.says.starts_with("Moonship is not on box.local yet."), "{mac:?}");
        // Nothing is made for it.
        let other = read("FreeBSD amd64");
        assert!(!other.absent && !other.says.is_empty(), "{other:?}");
        assert!(!Trouble::read("SSH handshake timed out", "dev@box").absent);
        let mut form = Form::adding();
        let label = |form: &Form| form.main_label(&[]);
        assert_eq!(label(&form), "Connect");
        form.failed(linux.clone());
        assert_eq!((label(&form).as_str(), form.hint()), ("Install and Connect", (linux.says.clone(), false)));
        form.failed(other.clone());
        assert_eq!((label(&form).as_str(), form.hint()), ("Try Again", (other.says.clone(), true)));
        // In the rows: what to do about it is at the end of each.
        let row = |link: Link, older: Option<&str>| {
            let machine = Machine { older: older.and_then(Version::parse), ..machine("box", link) };
            (machine.choice().unwrap().1, Computers::status(&machine))
        };
        assert_eq!(row(Link::Failed(linux), None), ("Install", "Moonship is not there yet".into()));
        assert_eq!(row(Link::Failed(mac), None), ("Install", "Moonship is not there yet".into()));
        assert_eq!(row(Link::Failed(other.clone()), None), ("Try Again", other.says));
        // One that is wanted and away goes on by itself, and says why it is
        // not there: the button is for who will not wait.
        assert_eq!(row(Link::Retrying(None), None), ("Try Again", "Retrying…".into()));
        assert_eq!(row(Link::Retrying(Some(read("Linux x86_64"))), None), ("Install", "Retrying… Moonship is not installed there".into()));
        for (reason, says) in [
            ("SSH ended before the remote Moonship answered. dev@box: Permission denied (publickey).", "Retrying… The key was refused. Check ~/.ssh/config."),
            ("SSH ended before the remote Moonship answered. ssh: connect to host box port 22: Connection refused", "Retrying… box.local did not answer. Is it on, and can you reach it with ssh?"),
            ("something new happened", "Retrying… Something new happened."),
        ] {
            assert_eq!(row(Link::Retrying(Some(Trouble::read(reason, "dev@box.local --port 22"))), None), ("Try Again", says.into()));
        }
        assert_eq!(row(Link::Online, Some("0.5.0")), ("Update", "Online · Moonship 0.5.0 · dev@box.local".into()));
        assert_eq!(row(Link::Online, None), ("Disconnect", "Online · dev@box.local".into()));
        let refused = Machine { older: Version::parse("0.5.0"), refused: Some("There is no room for Moonship on box. It needs 26 MB.".into()), ..machine("box", Link::Online) };
        assert_eq!((refused.choice().unwrap().1, Computers::status(&refused), refused.troubled()), (TRY_AGAIN, "There is no room for Moonship on box. It needs 26 MB.".into(), true));
        assert_eq!(row(Link::Placing(Step::Sending(40)), Some("0.5.0")), ("Cancel", "Installing… 40 %".into()));
        // The updater there tells nothing of its way, and can take long.
        let since = |seconds| Link::Placing(Step::Updating(std::time::Instant::now() - std::time::Duration::from_secs(seconds)));
        assert_eq!(row(since(1), Some("0.5.0")).1, "Updating…");
        assert_eq!(row(since(21), Some("0.5.0")).1, "Updating… Its own updater can take a few minutes.");
    }

    /// The press for all comes to where Connect a Phone… stood as soon as a
    /// second computer says that it is behind: one made before that is drawn
    /// was meant for what is on the screen.
    #[test]
    fn a_press_made_before_the_one_for_all_is_drawn_begins_nothing() {
        let size = (1280, 800);
        let rows = [machine("box", Link::Online), machine("studio", Link::Online)];
        let behind = rows.clone().map(|machine| Machine { older: Version::parse("0.5.0"), ..machine });
        let mut card = Computers::open(None, None);
        let draw = |card: &Computers, rows: &[Machine]| {
            page::new_frame();
            page::on_screen(|| {
                card.draw(rows, size, 1., &crate::app::theme::DARK, &mut Vec::new());
            });
        };
        let at = card.list_layout(&rows, size, 1.).rect(&Spot::Phone).unwrap();
        let press = |card: &mut Computers, rows: &[Machine]| {
            let (layout, x, y) = (card.list_layout(rows, size, 1.), f64::from(at.x + at.width / 2), f64::from(at.y + at.height / 2));
            [MouseKind::Down, MouseKind::Up].map(|kind| card.mouse(&Mouse { kind, button: 0, x, y, modifiers: 0, clicks: 1 }, rows, &layout, 1., rows))
        };
        draw(&card, &rows);
        assert_eq!(card.list_layout(&behind, size, 1.).at(f64::from(at.x + at.width / 2), f64::from(at.y + at.height / 2)), Some(Spot::All));
        assert!(matches!(press(&mut card, &behind), [Outcome::Stay, Outcome::Stay]));
        // Seen, it is pressed.
        draw(&card, &behind);
        assert!(matches!(press(&mut card, &behind), [Outcome::Stay, Outcome::All]));
    }

    #[test]
    fn what_went_wrong_has_a_second_line_in_a_row_as_high_and_the_whole_under_the_pointer() {
        let why = "There is no room for Moonship on box. It needs 26 MB.";
        let refused = [Machine { older: Version::parse("0.5.0"), refused: Some(why.into()), ..machine("box", Link::Online) }];
        let mut card = Computers::open(None, None);
        card.hover = Some(Spot::Row("box".into()));
        let at = |wide: usize| {
            let layout = card.lay_out(&refused, (wide, 800), 1.);
            let (from, to) = Computers::words_room(&layout, &refused[0], layout.rows[0], 1.);
            (Computers::said(&refused[0], to - from, 1.), layout.rows[0].height, card.tip(&refused, &layout, 1.))
        };
        let (wide, narrow, least) = (at(900), at(480), at(330));
        assert_eq!(wide, ((vec![why.to_owned()], false), ROW as i32, None));
        assert_eq!((narrow.0.0.len(), narrow.0.0.join(" "), narrow.0.1, narrow.1, narrow.2), (2, why.to_owned(), false, ROW as i32, None));
        assert_eq!((least.0.0.len(), least.0.1, least.1, least.2), (2, true, ROW as i32, Some(why.to_owned())));
    }

    #[test]
    fn a_form_says_what_is_wrong_before_anything_is_saved() {
        let mut form = Form::adding();
        let check = |form: &Form| form.check(&[machine("studio", Link::Online)]);
        form.address = TextField::new("ssh dev@lab.local".into(), false);
        assert!(check(&form).unwrap_err().contains("dev@lab.local is enough"));
        form.address = TextField::new("dev@lab.local:2222".into(), false);
        assert!(check(&form).unwrap_err().contains("lab.local --port 2222"));
        form.address = TextField::new("dev@lab.local   --port 2222".into(), false);
        assert!(check(&form).unwrap_err().contains("name"));
        form.name = TextField::new("studio".into(), false);
        assert!(check(&form).unwrap_err().contains("already"));
        // The one it tried itself is no other, while the list still has it.
        form.tried = Some(("studio".into(), machine("studio", Link::Online).route));
        assert!(check(&form).is_ok());
        form.tried = Some(("studio".into(), "dev@elsewhere.local".into()));
        assert!(check(&form).unwrap_err().contains("already"));
        form.name = TextField::new("lab".into(), false);
        assert_eq!(check(&form), Ok(("lab".into(), "dev@lab.local --port 2222".into())));
        // An IPv6 address is not a port.
        form.address = TextField::new("dev@2001:db8::7".into(), false);
        assert!(check(&form).is_ok());
    }

    #[test]
    fn each_field_has_its_caption_over_it_and_the_line_says_what_connect_does() {
        let machines = [machine("studio", Link::Online)];
        let mut card = Computers::open(None, None);
        card.add();
        let layout = card.lay_out(&machines, (1280, 800), 1.);
        let (address, name) = (layout.rect(&Spot::Address).unwrap(), layout.rect(&Spot::Name).unwrap());
        // Over each field, its caption, clear of the field over it.
        let (over_address, over_name) = (caption_of(address, 1.), caption_of(name, 1.));
        assert!(over_address.y + over_address.height <= address.y && over_name.y + over_name.height <= name.y && address.y + address.height < over_name.y);
        assert!(layout.title.is_some_and(|title| title.y + title.height <= over_address.y));
        let said: Vec<&str> = layout.lines.iter().map(|(line, _)| line.as_str()).collect();
        assert_eq!(said.join(" "), "Moonship signs in with your own SSH; your keys stay where they are. If Moonship is not on that computer yet, it asks before it installs it there.");
        let described = card.describe(&machines, (1280, 800), 1.);
        assert!(described.contains(&format!("\ncomputers-caption address {over_address} SSH address\n")) && described.contains(&format!("\ncomputers-caption name {over_name} Name in the list\n")), "{described}");
        assert!(described.contains(" dev@studio.local, or a name from ~/.ssh/config\n"), "{described}");
        assert!(described.contains(" off Set up its agents too\n"), "{described}");
        // Edit keeps that saving connects it again, and asks nothing of its
        // agents.
        card.edit(&machines[0]);
        let described = card.describe(&machines, (1280, 800), 1.);
        assert!(!described.contains("computers-set-up "), "{described}");
        let hint = described.lines().find(|line| line.starts_with("computers-hint plain ")).unwrap();
        assert!(hint.ends_with(" 17 Moonship signs in with your own SSH; your keys stay where they are. Saving connects it again."), "{hint}");
        assert!(described.contains("\ncomputers-caption name ") && described.contains(" fixed "), "{described}");
    }

    #[test]
    fn the_agents_of_a_new_computer_are_set_up_as_these_are_unless_the_tick_is_turned() {
        let machines = [machine("studio", Link::Online)];
        for by_itself in [false, true] {
            let mut card = Computers::open(None, None);
            card.sets_up = by_itself;
            card.add();
            let layout = card.lay_out(&machines, (1280, 800), 1.);
            let set_up = |card: &Computers| if let Face::Form(form) = &card.face { form.set_up } else { None };
            let says = |card: &Computers| card.describe(&machines, (1280, 800), 1.).lines().find_map(|line| line.strip_prefix("computers-set-up ").map(|line| line.contains(" on "))).unwrap();
            // Left as it stands, it says nothing of its own.
            assert_eq!((says(&card), set_up(&card)), (by_itself, None));
            card.press(&Spot::SetUp, &layout, &machines, &machines);
            assert_eq!((says(&card), set_up(&card)), (!by_itself, Some(!by_itself)));
            // Tab goes to it after the name, and Return there connects.
            card.focus = Some(Spot::SetUp);
            let order = card.order_of(&machines, &layout);
            assert!(order.windows(2).any(|two| two == [Spot::Name, Spot::SetUp]) && card.returns() == Spot::Main);
        }
    }

    #[test]
    fn rows_keep_their_places_under_the_pointer_and_settle_when_it_leaves() {
        let mut card = Computers::open(None, None);
        let three = [machine("a", Link::Online), machine("b", Link::Offline), machine("c", Link::Offline)];
        card.order = three.iter().map(|m| m.name.clone()).collect();
        let names = |card: &Computers, machines: &[Machine]| card.rows(machines).into_iter().map(|m| m.name).collect::<Vec<_>>();
        // On b, a goes and d comes: b stays where it was.
        card.pointed = Some(1);
        let two = [three[1].clone(), three[2].clone(), machine("d", Link::Offline)];
        assert_eq!(card.rows(&two)[0].link, Link::Busy("Removed"));
        assert_eq!(names(&card, &two), ["a", "b", "c", "d"]);
        // On a, one under it may go.
        card.pointed = Some(0);
        let first = [three[0].clone(), three[2].clone()];
        assert_eq!(names(&card, &first), ["a", "c"]);
        // Away from the rows, they settle.
        card.pointed = None;
        assert_eq!(names(&card, &two), ["b", "c", "d"]);
    }

    #[test]
    fn return_presses_remove_where_it_has_the_keys_and_its_row_comes_into_sight() {
        let id = |first: u8| Id::Phone(format!("{first:02x}").repeat(16));
        let mut card = Computers::open(None, None);
        card.phones = Phones::Known(Picture { devices: (1..=12).map(|first| phone(id(first), "iPhone")).collect(), ..Picture::default() });
        let machines = [machine("studio", Link::Online)];
        let (size, scale) = ((1280, 480), 1.);
        card.focus = Some(Spot::Remove(id(12)));
        let layout = card.lay_out(&machines, size, scale);
        card.reveal(&layout);
        let layout = card.lay_out(&machines, size, scale);
        let button = layout.rect(&Spot::Remove(id(12))).unwrap();
        assert!(button.y >= layout.list.y && button.y + button.height <= layout.list.y + layout.list.height, "{button:?} {:?}", layout.list);
        let spot = card.returns();
        assert!(matches!(card.press(&spot, &layout, &machines, &machines), Outcome::Remove(phone) if phone == id(12)));
        // With nothing that has the keys, Return adds a computer.
        card.focus = None;
        assert!(card.returns() == Spot::Add);
    }

    #[test]
    fn the_buttons_and_the_field_in_use_stay_in_a_small_window() {
        let machines: Vec<_> = ["studio", "build-box", "a-computer-with-a-very-long-name-indeed"].iter().map(|n| machine(n, Link::Failed(Trouble::said("The key was refused. Check ~/.ssh/config, then try again.".into())))).collect();
        for scale in [1., 2.] {
            for (w, h) in [(320., 240.), (480., 320.), (1280., 800.)] {
                let size = ((w * scale) as usize, (h * scale) as usize);
                let inside = |card: Rect, r: Rect| r.x >= card.x && r.y >= card.y && r.x + r.width <= card.x + card.width && r.y + r.height <= card.y + card.height;
                let mut card = Computers::open(None, None);
                let layout = card.lay_out(&machines, size, scale);
                assert!(layout.card.y >= 0 && layout.card.y + layout.card.height <= size.1 as i32, "{w}x{h}");
                // Add a Computer… and Connect a Phone… in the head, over the
                // list: where it has no room, the first of them behind "…".
                let phone = layout.rect(&Spot::Phone).unwrap();
                let add = layout.rect(&Spot::Add).or_else(|| layout.rect(&Spot::PageMore)).unwrap();
                for r in [add, phone] {
                    assert!(inside(layout.card, r), "{r:?} {w}x{h}");
                    assert!(r.y + r.height <= layout.list.y, "{r:?} {:?} {w}x{h}", layout.list);
                }
                assert!(add.x + add.width <= phone.x || phone.x + phone.width <= add.x, "{add:?} {phone:?} {w}x{h}");
                card.add();
                if let Face::Form(form) = &mut card.face {
                    form.says = Some(Trouble::said("studio.local did not answer. Is it on, and can you reach it with ssh? ".repeat(3)));
                }
                let layout = card.lay_out(&machines, size, scale);
                for spot in [Spot::Address, Spot::Name, Spot::Back, Spot::Main] {
                    assert!(inside(layout.card, layout.rect(&spot).unwrap()), "{spot:?} {w}x{h}");
                }
                // The tick of its agents stands under its name, but in the
                // lowest window.
                let tick = layout.rect(&Spot::SetUp);
                assert_eq!(tick.is_some(), h > 240., "{w}x{h}");
                let name = layout.rect(&Spot::Name).unwrap();
                assert!(tick.is_none_or(|tick| inside(layout.card, tick) && tick.y >= name.y + name.height && layout.lines.iter().all(|(_, r)| r.y >= tick.y + tick.height)), "{tick:?} {w}x{h}");
                assert!(!layout.lines.is_empty(), "what went wrong is said at {w}x{h}");
                let (name, main) = (layout.rect(&Spot::Name).unwrap(), layout.rect(&Spot::Main).unwrap());
                assert!(name.y + name.height <= main.y && layout.lines.iter().all(|(_, r)| r.y + r.height <= main.y), "{w}x{h}");
            }
        }
    }
}

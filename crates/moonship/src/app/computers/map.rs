//! The map at the head of Computers and Phones: the computers, the phones
//! and the lines between them, and under it one bar that says in words what
//! is chosen and offers what can be done about it. Pressing a device chooses
//! it, and every other one it could be connected with has a tick or a plus
//! then: pressing that one connects the two, or takes it back. So does
//! drawing a line from one to the other.
//!
//! Where there are more lines than can be read one by one, phones that have
//! all computers hang on one that they share, and many computers do on one
//! from this computer. Whoever is chosen has lines of its own again.
//!
//! It draws from `network::Picture` and says what is to be done as an `Act`:
//! the window does it beside the person. What a person changed is shown at
//! once and stands until the network has it so, or says why it cannot be: a
//! network that was read a moment before the press takes nothing back.
pub mod glimpse;
#[cfg(any(test, debug_assertions))]
pub mod made_up;
mod motion;
mod places;

use super::{Choice, Dot, Machine};
use crate::app::{
    card::{Paint, tint},
    curve::{Curve, Point, Way},
    glyphs::Style,
    icons::Icon,
    look::{self, Kind, State},
    page::SETTLE,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::{Rgb, Theme, scale as measure},
};
use crate::network::{
    Change,
    picture::{self, Device, How, Id, Kind as Of, Line, Picture, Stands},
};
use super::super::text_field::{TextField, visible};
use desktop::window::{Key, Mouse, MouseKind, Pointer, View, modifiers};
use motion::{Key as Known, Motion, Part, Piece, Shown, Strand};
use places::{Row, Stage, What, Wire};
use std::{
    fmt::Write as _,
    time::{Duration, Instant},
};

/// What gives a phone every computer, also one that is added later.
const CONNECT_ALL: &str = "Connect All";

/// How high the bar is, in points: one row; or its words over its buttons
/// where the page is narrow; or over two rows of them where it is as narrow
/// as a window can be.
const BAR: f64 = 52.;
const BAR_TWO: f64 = 92.;
const BAR_THREE: f64 = 132.;
/// The narrowest page whose bar is one row, and the narrowest that has room
/// for all buttons beside each other.
const ONE_ROW: f64 = 520.;
const ONE_OF_BUTTONS: f64 = 372.;
/// How near a line the pointer has to be, in points.
const NEAR: f64 = 7.;
/// How far a device is drawn before it is a line and no press, and how near
/// another one takes it.
const PULL: f64 = 5.;
const REACH: f64 = 20.;
/// From so many lines on, those at rest are paler: they are read one by one
/// no longer.
const MANY: usize = 24;
/// How much of the text's color there is in a line that is not there and
/// could be, and how much is left of one while another is chosen.
const PALE: f64 = 0.27;
const FADED: f64 = 0.3;
/// The dot on a tile and how far its words are from it, in points.
const DOT: f64 = 6.;
const DOT_GAP: f64 = 5.;
/// How long what a person changed is shown as they want it, while the network
/// does not have it so yet.
const HOPE: Duration = Duration::from_secs(4);

/// Seconds since 1970, as the network counts them.
pub(super) fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// What is chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Chosen {
    Device(Id),
    Line([Id; 2]),
}

/// What the map asks the window to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    AddComputer,
    ConnectPhone,
    /// Who is connected with what, from now on: one change, or several that
    /// one press makes.
    Change(Change),
    Changes(Vec<Change>),
    /// Asks whether a phone is to go.
    Remove(Id),
    /// What the row of a computer offers.
    Computer(String, Choice),
}

/// What can be pressed on the map.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    Device(Id),
    /// The tick or the plus at a device's corner.
    Badge(Id),
    /// The pale tile of a row that has nobody yet.
    More(Row),
    Line([Id; 2]),
    /// The short line by which a device hangs on one that many share: all
    /// it is connected with, and so the device itself.
    Stem(Id),
    /// The arrow at the left (false) or the right end of a long row.
    Aside(Row, bool),
    /// A button of the bar, by its place.
    Button(usize),
    /// Where a phone's name is written.
    Name,
}

/// How a device stands to the one that is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Badge {
    Ticked,
    /// Connected for as long as it is known here at all: a phone with this
    /// computer.
    Firm,
    Free,
}

/// A press that is still held, and where the pointer is.
#[derive(Clone, Debug)]
struct Held {
    spot: Option<Spot>,
    /// What the button of the bar did as it was pressed: another one can
    /// come to its place while it is held.
    does: Option<Does>,
    from: Point,
    to: Point,
    /// It was drawn far enough to be a line.
    drawn: bool,
}

/// What a button of the bar does.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Does {
    Act(Act),
    /// Has the bar take a phone's name; keeps what was written; or leaves
    /// it as it was.
    Name(Id),
    Keep,
    Leave,
}

/// A button of the bar.
#[derive(Clone, Debug, PartialEq)]
struct Offer {
    does: Does,
    words: &'static str,
    kind: Kind,
}

impl Offer {
    /// The agent's question that it answers.
    fn answers(&self) -> Option<u64> {
        if let Does::Act(Act::Change(Change::Answer(id, _))) = self.does { Some(id) } else { None }
    }
}

/// How a device stands, as its tile says it.
#[derive(Clone, Debug, PartialEq)]
struct Standing {
    id: Id,
    words: String,
    dot: Option<Dot>,
    wrong: bool,
}

/// The map in the window: the stage, the bar under it and all that can be
/// pressed, in the window's pixels.
#[derive(Debug)]
pub struct Laid {
    pub stage: Stage,
    /// Where the stage is, and the bar.
    pub area: Rect,
    pub bar: Rect,
    /// Whether there is something to press in the bar, or to write. Else it
    /// is no box, but a sentence in the middle of the place kept for one.
    boxed: bool,
    says: Vec<(Rect, String)>,
    /// What the bar says is why something was not done.
    wrong: bool,
    /// The bar's buttons as they stand: what it is there for is the last.
    offers: Vec<(Rect, Offer)>,
    /// Where a phone's name is written, while it is.
    field: Option<Rect>,
    low: bool,
    /// Whether a name takes two lines in the smaller tiles.
    two: bool,
    stands: Vec<Standing>,
    badges: Vec<(Id, Rect, Badge)>,
    asides: Vec<(Rect, Row, bool)>,
    scale: f64,
}

#[derive(Debug, Default)]
pub struct Map {
    picture: Picture,
    /// The network was read: before that the map is empty, not one that
    /// says there is nothing.
    read: bool,
    chosen: Option<Chosen>,
    /// A phone that was connected a moment ago: it is chosen once it is here.
    awaited: Option<Id>,
    /// Where the keys are, while they are in the map; and whether a person
    /// uses them, and so has to see where that is.
    at: Option<What>,
    by_keys: bool,
    hover: Option<Spot>,
    held: Option<Held>,
    scroll: [f64; 2],
    /// What the bar says until something else is pressed: why a change was
    /// not made, or that what was chosen is gone; and whether it is wrong.
    told: Option<(String, bool)>,
    /// What a person changed and the network does not have so yet, and how
    /// long it is shown for all that.
    hopes: Vec<(Change, Instant)>,
    /// A phone's name as it is written.
    naming: Option<(Id, TextField)>,
    /// The end that lines which come now grow from, those that grew from
    /// their second end, and one that is there already, as it was drawn by
    /// hand.
    source: Option<Id>,
    turned: Vec<[Id; 2]>,
    drawn: Option<[Id; 2]>,
    /// The lines there were in the last picture: one that is not among them
    /// is new, and grows.
    known: Vec<[Id; 2]>,
    motion: Motion,
    /// The row was turned by the wheel: it is where it is at once.
    at_once: bool,
    /// The room the map had when it was last seen to.
    room: (i32, i32),
    /// Where the bar has the answers to an agent's question, and since when.
    answers: Option<(Vec<(Rect, u64)>, Instant)>,
}

/// What a button of the bar does, where that is what is pressed.
fn does_of<'a>(spot: Option<&Spot>, laid: &'a Laid) -> Option<&'a Does> {
    let Some(Spot::Button(n)) = spot else { return None };
    laid.offers.get(*n).map(|(_, offer)| &offer.does)
}

/// A device's sign.
pub(super) fn sign(kind: Of) -> Icon {
    match kind {
        Of::Laptop => Icon::Laptop,
        Of::Desktop => Icon::Desktop,
        Of::Server => Icon::Rack,
        Of::Phone => Icon::Handset,
        Of::Fold => Icon::Foldable,
        Of::Tablet => Icon::Tablet,
    }
}

/// `name` in `room` points: cut in its middle where it is longer, as two
/// that begin alike are told apart by how they end.
fn middle(name: &str, style: Style, room: f64) -> String {
    style.cut("map, middle", name, room, || {
        let chars: Vec<char> = name.chars().collect();
        let cut = |keep: usize| {
            let back = keep * 2 / 5;
            let (front, end): (String, String) = (chars[..keep - back].iter().collect(), chars[chars.len() - back..].iter().collect());
            format!("{}…{}", front.trim_end(), end.trim_start())
        };
        (2..chars.len()).rev().map(cut).find(|cut| style.wide(cut) <= room).unwrap_or_else(|| "…".to_owned())
    })
}

/// `name` in `room` points in two lines, where one has no room for it: parted
/// where both are the most alike in length, and with a second one that is cut
/// where even two have no room.
fn in_two(name: &str, style: Style, room: f64) -> Vec<String> {
    if style.wide(name) <= room {
        return vec![name.to_owned()];
    }
    // After a space, which goes, or after a sign that joins two words.
    let parts = name.char_indices().filter(|(_, sign)| matches!(sign, ' ' | '-' | '_' | '.')).map(|(at, sign)| {
        let (one, other) = name.split_at(at + sign.len_utf8());
        (one.trim_end(), other.trim_start())
    });
    let parts: Vec<(&str, &str)> = parts.filter(|(one, other)| !one.is_empty() && !other.is_empty() && style.wide(one) <= room).collect();
    let longest = |(one, other): &(&str, &str)| style.wide(one).max(style.wide(other));
    let best = parts.iter().filter(|(_, other)| style.wide(other) <= room).min_by(|a, b| longest(a).total_cmp(&longest(b)));
    match best.or(parts.last()) {
        Some((one, other)) => vec![(*one).to_owned(), middle(other, style, room)],
        None => vec![middle(name, style, room)],
    }
}

/// `words` in `room` points: as many of the first as it has room for.
fn first(words: &str, style: Style, room: f64) -> String {
    let mut words = words.to_owned();
    while style.wide(&words) > room {
        let Some(at) = words.rfind(' ') else { break };
        words.truncate(at);
        if !words.ends_with('…') {
            words.push('…');
        }
    }
    words
}

/// How a device stands, in `room` points: another computer in the words its
/// row begins with, and with the row's dot; a phone here or when it was. A
/// day that has no room for how it came about is still the day.
fn standing(device: &Device, machines: &[Machine], style: Style, room: impl Fn(bool) -> f64) -> Standing {
    let now = now();
    let offset = crate::sys::utc_offset(now);
    let row = machines.iter().find(|machine| device.id == Id::Computer(machine.name.clone()));
    let (words, dot, wrong) = match (row, device.stands) {
        (Some(row), _) => (row.short(), row.dot(), row.troubled()),
        _ if device.shut() => ("Access ended".to_owned(), None, true),
        (None, Stands::Online | Stands::Present) => (device.quiet(now, offset), Some(Dot::On), false),
        (None, Stands::Away | Stands::Off) => (device.quiet(now, offset), Some(Dot::Off), false),
        (None, Stands::Here | Stands::Seen(_) | Stands::Since(_)) => (device.quiet(now, offset), None, device.garbled()),
    };
    // The words say it too: they have the dot's room where they need it.
    let dot = dot.filter(|_| style.wide(&words) <= room(true) || style.wide(&words) > room(false));
    let room = room(dot.is_some());
    let words = match device.stands {
        Stands::Since(at) if style.wide(&words) > room => {
            let day = picture::day(at, now, offset);
            let day = if matches!(day.as_str(), "Today" | "Yesterday") { day.to_lowercase() } else { day };
            format!("Since {day}")
        }
        _ => first(&words, style, room),
    };
    Standing { id: device.id.clone(), words, dot, wrong }
}

/// A color on the way from one to another.
fn blend(from: Rgb, to: Rgb, t: f64) -> Rgb {
    std::array::from_fn(|i| (f64::from(from[i]) + (f64::from(to[i]) - f64::from(from[i])) * t).round() as u8)
}

/// The words a test finds a device by.
pub(super) fn seam(id: &Id) -> String {
    match id {
        Id::Here => "here".to_owned(),
        Id::Computer(name) => format!("computer:{name}"),
        Id::Phone(id) => format!("phone:{id}"),
    }
}

fn on(area: Rect, r: Rect) -> Rect {
    Rect { x: area.x + r.x, y: area.y + r.y, ..r }
}

fn beside(area: Rect, way: &Way) -> Way {
    way.moved((f64::from(area.x), f64::from(area.y)))
}

/// Why the line between a phone and this computer is not taken back alone.
fn firm() -> String {
    format!("A connected phone always has {}. Remove… takes both away.", picture::this())
}

/// Does a change to a network as it is shown: as it will be once it is made.
fn made(picture: &mut Picture, change: &Change) {
    let join = |picture: &mut Picture, one: &Id, other: &Id| {
        if picture.line(one, other).is_some_and(Line::connected) {
            return;
        }
        picture.lines.retain(|line| !line.joins(one, other));
        let (first, second) = phone_first(one, other);
        let ends = [first.clone(), second.clone()];
        // A phone has a computer from then on; to another computer the way
        // is made first.
        let how = if ends[0] == Id::Here { How::Making } else { How::Idle };
        for device in picture.devices.iter_mut().filter(|device| how == How::Making && device.id == ends[1] && device.stands == Stands::Off) {
            device.stands = Stands::Away;
        }
        picture.lines.push(Line { ends, how });
    };
    let missing = |picture: &mut Picture, of: &Id| {
        let missing: Vec<[Id; 2]> = picture.missing().into_iter().map(|[one, other]| [one.clone(), other.clone()]).filter(|ends| ends.contains(of)).collect();
        for [one, other] in &missing {
            join(picture, one, other);
        }
    };
    let decided = |picture: &mut Picture, which: &dyn Fn(&Id) -> bool| {
        picture.devices.iter_mut().filter(|device| which(&device.id)).for_each(|device| device.undecided = false);
    };
    match change {
        Change::Connect(one, other) => {
            join(picture, one, other);
            decided(picture, &|id| id == one || id == other);
        }
        Change::Disconnect(one, other) => {
            decided(picture, &|id| id == one || id == other);
            picture.lines.retain(|line| !line.joins(one, other));
            for device in picture.devices.iter_mut().filter(|device| device.id == *one || device.id == *other) {
                device.all = false;
                if matches!(device.id, Id::Computer(_)) && (*one == Id::Here || *other == Id::Here) {
                    device.stands = Stands::Off;
                }
            }
        }
        Change::All(id, all) => {
            if *all {
                missing(picture, id);
            }
            for device in picture.devices.iter_mut().filter(|device| device.id == *id) {
                (device.all, device.undecided) = (*all, false);
            }
        }
        Change::Rename(id, name) => {
            for device in picture.devices.iter_mut().filter(|device| device.id == *id && !name.is_empty()) {
                device.name.clone_from(name);
            }
        }
        Change::Remove(id) => {
            picture.devices.retain(|device| device.id != *id);
            picture.lines.retain(|line| !line.ends.contains(id));
        }
        Change::Answer(number, yes) => {
            // Also an answer says what the phone is to have.
            let about = picture.asks.iter().find(|ask| ask.id == *number).filter(|_| *yes).map(|ask| ask.phone.clone());
            decided(picture, &|id| about.as_ref() == Some(id));
            let asked = |line: &Line| line.how == How::Asked(*number);
            if *yes {
                picture.lines.iter_mut().filter(|line| asked(line)).for_each(|line| line.how = How::Idle);
            } else {
                picture.lines.retain(|line| !asked(line));
            }
            picture.asks.retain(|ask| ask.id != *number);
        }
    }
}

/// The two ends as a line and a change have them: a phone before a computer,
/// and this computer before another.
fn phone_first<'a>(one: &'a Id, other: &'a Id) -> (&'a Id, &'a Id) {
    let first = matches!(one, Id::Phone(_)) || *one == Id::Here && !matches!(other, Id::Phone(_));
    if first { (one, other) } else { (other, one) }
}

impl Map {
    /// The map as it was when the page was last open: it is there at once.
    pub fn open(before: Option<&Picture>) -> Self {
        Self { picture: before.cloned().unwrap_or_default(), read: before.is_some(), ..Self::default() }
    }

    /// Takes the network as it is now. One that was chosen and is gone is
    /// said to be.
    pub fn take(&mut self, mut picture: Picture) {
        let now = Instant::now();
        self.follow(&picture);
        self.hopes.retain(|(change, until)| {
            let mut hoped = picture.clone();
            made(&mut hoped, change);
            *until > now && hoped != picture
        });
        for (change, _) in &self.hopes {
            made(&mut picture, change);
        }
        self.read = true;
        if picture == self.picture {
            return;
        }
        let before = std::mem::replace(&mut self.picture, picture);
        if let Some(id) = self.awaited.take() {
            self.choose(id);
        }
        let gone = |id: &Id| before.device(id).filter(|_| self.picture.device(id).is_none()).map(|device| format!("{} is no longer connected.", device.name));
        match &self.chosen {
            Some(Chosen::Device(id)) => {
                if let Some(says) = gone(id) {
                    (self.chosen, self.told) = (None, Some((says, false)));
                }
            }
            Some(Chosen::Line([one, other])) if self.picture.line(one, other).is_none() => {
                let says = gone(one).or_else(|| gone(other));
                (self.chosen, self.told) = (None, says.map(|says| (says, false)).or(self.told.take()));
            }
            _ => {}
        }
        // Keys on one that is gone are on this computer.
        if let Some(What::Device(id)) = &self.at
            && self.picture.device(id).is_none()
        {
            self.at = Some(What::Device(Id::Here));
        }
        if self.naming.as_ref().is_some_and(|(id, _)| self.picture.device(id).is_none()) {
            self.naming = None;
        }
        if let Some(held) = &self.held
            && let Some(Spot::Device(id) | Spot::Badge(id)) = &held.spot
            && self.picture.device(id).is_none()
        {
            self.held = None;
        }
    }

    /// A phone that says who it is goes by another id from then on: whatever
    /// meant it here goes on meaning it, and nothing on the map moves.
    fn follow(&mut self, now: &Picture) {
        let turned = now.devices.iter().filter_map(|device| Some((device.former.clone()?, device.id.clone())));
        let turned: Vec<(Id, Id)> = turned.filter(|(former, _)| now.device(former).is_none()).collect();
        if turned.is_empty() {
            return;
        }
        let mut ids: Vec<&mut Id> = self.motion.devices();
        ids.extend(self.picture.devices.iter_mut().map(|device| &mut device.id));
        ids.extend(self.picture.lines.iter_mut().flat_map(|line| &mut line.ends));
        match &mut self.chosen {
            Some(Chosen::Device(id)) => ids.push(id),
            Some(Chosen::Line(ends)) => ids.extend(ends),
            None => {}
        }
        for spot in self.hover.iter_mut().chain(self.held.as_mut().and_then(|held| held.spot.as_mut())) {
            match spot {
                Spot::Device(id) | Spot::Badge(id) | Spot::Stem(id) => ids.push(id),
                Spot::Line(ends) => ids.extend(ends),
                Spot::More(_) | Spot::Aside(..) | Spot::Button(_) | Spot::Name => {}
            }
        }
        if let Some(What::Device(id)) = &mut self.at {
            ids.push(id);
        }
        ids.extend(self.naming.as_mut().map(|(id, _)| id).into_iter().chain(&mut self.awaited).chain(&mut self.source));
        ids.extend(self.turned.iter_mut().chain(&mut self.known).chain(&mut self.drawn).flatten());
        for (change, _) in &mut self.hopes {
            match change {
                Change::Connect(one, other) | Change::Disconnect(one, other) => ids.extend([one, other]),
                Change::All(id, _) | Change::Rename(id, _) | Change::Remove(id) => ids.push(id),
                Change::Answer(..) => {}
            }
        }
        for id in ids {
            if let Some((_, now)) = turned.iter().find(|(former, _)| former == id) {
                id.clone_from(now);
            }
        }
    }

    /// Why a change was not made, in a sentence: the bar says it, and the
    /// network that is read after it shows what is.
    pub fn refused(&mut self, why: String) {
        self.hopes.clear();
        self.told = Some((why, true));
    }

    pub fn picture(&self) -> &Picture {
        &self.picture
    }

    /// Whether the network was read at all.
    pub fn read(&self) -> bool {
        self.read
    }

    /// Chooses a device; one that was just connected as soon as it is there.
    pub fn choose(&mut self, id: Id) {
        // It may have said who it is since it was connected.
        let id = self.picture.devices.iter().find(|device| device.former.as_ref() == Some(&id)).map_or(id, |device| device.id.clone());
        self.awaited = self.picture.device(&id).is_none().then(|| id.clone());
        if self.awaited.is_some() {
            return;
        }
        self.at = Some(What::Device(id.clone()));
        (self.chosen, self.told, self.naming) = (Some(Chosen::Device(id)), None, None);
    }

    /// Chooses a phone, and has the bar take its name.
    pub fn name(&mut self, id: Id) {
        let Some(device) = self.picture.device(&id) else { return };
        let field = TextField::new(device.name.clone(), true);
        self.choose(id.clone());
        self.naming = Some((id, field));
    }

    /// A name that is written.
    pub(super) fn field(&mut self) -> Option<&mut TextField> {
        self.naming.as_mut().map(|(_, field)| field)
    }

    pub fn typing(&self) -> bool {
        self.naming.is_some()
    }

    /// Leaves a name as it was.
    pub fn leave_name(&mut self) {
        self.naming = None;
    }

    /// The keys come into the map: on what is chosen, or this computer.
    pub fn enter(&mut self) {
        let id = match &self.chosen {
            Some(Chosen::Device(id)) => id.clone(),
            _ => Id::Here,
        };
        self.at = Some(What::Device(id));
        self.by_keys = true;
    }

    /// The pointer left the page.
    pub fn leave(&mut self) {
        (self.hover, self.held) = (None, None);
        if let Some((_, field)) = &mut self.naming {
            field.dragging = false;
        }
    }

    /// Shows a change at once, as it will be once it is made.
    pub fn hope(&mut self, change: Change) {
        if let Change::Remove(id) = &change {
            self.chosen.take_if(|chosen| match chosen {
                Chosen::Device(one) => one == id,
                Chosen::Line(ends) => ends.contains(id),
            });
        }
        made(&mut self.picture, &change);
        self.hopes.push((change, Instant::now() + HOPE));
    }

    /// What connects two that are not, or takes the line between them back.
    /// None for a line that goes only with its phone.
    fn turn(&self, one: &Id, other: &Id) -> Option<Act> {
        let line = self.picture.line(one, other).filter(|line| line.connected());
        match (one, other) {
            (Id::Here, Id::Computer(name)) | (Id::Computer(name), Id::Here) => Some(Act::Computer(name.clone(), if line.is_some() { Choice::Disconnect } else { Choice::Connect })),
            _ if line.is_some_and(Line::firm) => None,
            _ => {
                let (phone, computer) = phone_first(one, other);
                let (phone, computer) = (phone.clone(), computer.clone());
                Some(Act::Change(if line.is_some() { Change::Disconnect(phone, computer) } else { Change::Connect(phone, computer) }))
            }
        }
    }

    /// The tick or the plus of a device beside the one that is chosen.
    fn badge(&self, id: &Id) -> Option<Badge> {
        let Some(Chosen::Device(chosen)) = &self.chosen else { return None };
        if chosen == id {
            return None;
        }
        match self.picture.line(chosen, id).filter(|line| line.connected()) {
            Some(line) if line.firm() => Some(Badge::Firm),
            Some(_) => Some(Badge::Ticked),
            None => self.picture.could(chosen).iter().any(|device| device.id == *id).then_some(Badge::Free),
        }
    }

    /// What the bar says, and whether something is wrong.
    fn words(&self) -> (String, bool) {
        if !self.read {
            return (String::new(), false);
        }
        if let Some(to) = self.would() {
            return (to, false);
        }
        if let Some(told) = &self.told {
            return told.clone();
        }
        if let (None, None, Some(ask)) = (&self.chosen, &self.picture.unread, self.picture.asks.first()) {
            return (format!("{} asks: {}.", ask.by, self.picture.asked(ask)), false);
        }
        let chosen = match &self.chosen {
            // The list of the phones says it right under this.
            None if self.picture.unread.is_some() && self.picture.unread == self.picture.phones_unread => return (String::new(), false),
            None => picture::Chosen::Nothing,
            Some(Chosen::Device(id)) => picture::Chosen::Device(id),
            Some(Chosen::Line([one, other])) => picture::Chosen::Line(one, other),
        };
        (self.picture.says(chosen), self.chosen.is_none() && self.picture.unread.is_some())
    }

    /// The device that a line is drawn from by hand, and the one that would
    /// take it now.
    fn drawing(&self) -> Option<(&Id, Option<&Id>)> {
        let held = self.held.as_ref().filter(|held| held.drawn)?;
        let Some(Spot::Device(from)) = &held.spot else { return None };
        let to = if let Some(Spot::Device(to)) = &self.hover { Some(to) } else { None };
        Some((from, to))
    }

    /// What letting go of the line that is drawn would do.
    fn would(&self) -> Option<String> {
        let (from, to) = self.drawing()?;
        let (phone, computer) = phone_first(from, to?);
        let (phone, computer) = (self.picture.device(phone)?, self.picture.device(computer)?);
        Some(format!("{}.", picture::sentence(phone.place(), &[computer.place()], &[], false)))
    }

    /// The buttons of the bar: what it is there for first.
    fn offers(&self, machines: &[Machine]) -> Vec<Offer> {
        let offer = |act: Act, words: &'static str, kind: Kind| Offer { does: Does::Act(act), words, kind };
        let answers = |id: u64| vec![offer(Act::Change(Change::Answer(id, true)), "Allow", Kind::Main), offer(Act::Change(Change::Answer(id, false)), "Don’t Allow", Kind::Plain)];
        if !self.read {
            return Vec::new();
        }
        // Nothing else to press while a line is in the hand.
        if self.drawing().is_some() {
            return Vec::new();
        }
        if self.naming.is_some() {
            return vec![Offer { does: Does::Keep, words: "Save", kind: Kind::Main }, Offer { does: Does::Leave, words: "Cancel", kind: Kind::Plain }];
        }
        match &self.chosen {
            None => {
                if self.picture.unread.is_some() {
                    return Vec::new();
                }
                if let Some(ask) = self.picture.asks.first() {
                    return answers(ask.id);
                }
                if self.picture.phones().next().is_none() {
                    return vec![offer(Act::ConnectPhone, "Connect a Phone…", Kind::Main)];
                }
                // Only for one of which nobody has said yet what it is to
                // have: who has all but one of them has decided so.
                let all: Vec<Change> = self.picture.undecided().into_iter().map(|phone| Change::All(phone.id.clone(), true)).collect();
                if all.is_empty() { Vec::new() } else { vec![offer(Act::Changes(all), CONNECT_ALL, Kind::Main)] }
            }
            Some(Chosen::Device(id @ Id::Phone(_))) => {
                let (shut, garbled) = self.picture.device(id).map_or((false, false), |phone| (phone.shut(), phone.garbled()));
                let mut offers = Vec::new();
                if shut {
                    offers.push(offer(Act::ConnectPhone, "Connect Again…", Kind::Main));
                } else if !self.picture.could(id).is_empty() {
                    offers.push(offer(Act::Changes(vec![Change::All(id.clone(), true)]), CONNECT_ALL, Kind::Main));
                }
                // Its name would be written where nothing can be read.
                if !garbled {
                    offers.push(Offer { does: Does::Name(id.clone()), words: "Rename…", kind: Kind::Plain });
                }
                offers.push(offer(Act::Remove(id.clone()), "Remove…", Kind::Plain));
                offers
            }
            Some(Chosen::Device(Id::Computer(name))) => {
                let Some(machine) = machines.iter().find(|machine| machine.name == *name) else { return Vec::new() };
                let mut offers: Vec<Offer> = machine.choice().map(|(choice, words)| offer(Act::Computer(name.clone(), choice), words, Kind::Plain)).into_iter().collect();
                offers.push(offer(Act::Computer(name.clone(), Choice::Edit), "Edit…", Kind::Plain));
                offers.push(offer(Act::Computer(name.clone(), Choice::Remove), "Remove…", Kind::Plain));
                offers
            }
            Some(Chosen::Device(Id::Here)) => Vec::new(),
            Some(Chosen::Line([one, other])) => match self.picture.line(one, other).map(|line| (line.how, line.firm())) {
                Some((How::Asked(id), _)) => answers(id),
                Some((_, true)) => vec![offer(Act::Remove(phone_first(one, other).0.clone()), "Remove…", Kind::Plain)],
                Some(_) => self.turn(one, other).map(|act| offer(act, "Disconnect", Kind::Plain)).into_iter().collect(),
                None => Vec::new(),
            },
        }
    }

    /// The map across the page `page`, from its top on, and its bar over the
    /// `column` of rows under it.
    pub fn lay_out(&self, page: Rect, column: Rect, low: bool, machines: &[Machine], scale: f64) -> Laid {
        let px = |points: f64| (points * scale).round() as i32;
        let stage = places::lay_out(&self.picture, page.width, low, self.scroll, scale);
        let area = Rect { height: stage.height, ..page };
        let points = f64::from(column.width) / scale;
        let two = points < ONE_ROW;
        let bar = Rect { x: column.x, y: area.y + area.height, width: column.width, height: px(if points < ONE_OF_BUTTONS { BAR_THREE } else if two { BAR_TWO } else { BAR }) };
        // The buttons at the bar's end, what it is there for last: it is
        // at the same place whatever is chosen. One that has no room beside
        // the others stands over them.
        let (gap, tall) = (px(8.), px(measure::CONTROL_HIGH));
        let top = if two { bar.y + bar.height - px(12.) - tall } else { bar.y + (bar.height - tall) / 2 };
        let edge = bar.x + bar.width - px(12.);
        let (mut right, mut y) = (edge, top);
        let mut offers: Vec<(Rect, Offer)> = self
            .offers(machines)
            .into_iter()
            .map(|offer| {
                let wide = look::button_wide(offer.words, false, scale);
                if right < edge && right - wide < bar.x + px(12.) {
                    (right, y) = (edge, y - tall - gap);
                }
                let r = Rect { x: right - wide, y, width: wide, height: tall };
                right = r.x - gap;
                (r, offer)
            })
            .collect();
        offers.reverse();
        // The words, in up to two lines; or the field.
        let (words, wrong) = self.words();
        let end = if two || offers.is_empty() { bar.x + bar.width - px(14.) } else { offers[0].0.x - px(14.) };
        let left = bar.x + px(14.);
        let room = (end - left).max(0);
        let boxed = self.naming.is_some() || !offers.is_empty();
        let field = self.naming.is_some().then(|| Rect { x: bar.x + px(12.), y: if two { bar.y + px(12.) } else { top }, width: (end - left + px(4.)).min(px(420.)).max(0), height: tall });
        let mut lines = if field.is_some() { Vec::new() } else { super::wrap(&words, Style::Quiet, f64::from(room) / scale) };
        if lines.len() > 2 {
            let rest = lines.split_off(1).join(" ");
            lines.push(rest);
        }
        lines.retain(|line| !line.is_empty());
        let line = px(17.);
        // Over the buttons where both have a row of their own, and else in
        // the middle.
        let from = if two && !offers.is_empty() { bar.y + px(11.) } else { bar.y + (bar.height - line * lines.len() as i32) / 2 };
        let says = lines.into_iter().enumerate().map(|(n, words)| (Rect { x: left, y: from + line * n as i32, width: room, height: line }, words)).collect();
        // How everything stands, in the room of its tile.
        let (name_style, line_style) = tile_styles(stage.small);
        let stands = self
            .picture
            .devices
            .iter()
            .filter_map(|device| {
                let wide = f64::from(stage.device(&device.id)?.width) / scale - 2. * side_room(stage.small);
                Some(standing(device, machines, line_style, |dot| if dot { wide - DOT - DOT_GAP } else { wide }))
            })
            .collect();
        let two = stage.small && !low && self.picture.devices.iter().any(|device| stage.device(&device.id).is_some_and(|r| name_style.wide(&device.name) > f64::from(r.width) / scale - 2. * side_room(true)));
        // The badges, half over their tiles' upper right corner.
        let side = px(if stage.small { 18. } else { 20. });
        let corner = |r: Rect| Rect { x: r.x + r.width - side + px(5.), y: r.y - px(5.), width: side, height: side };
        let badges = stage
            .tiles
            .iter()
            .filter_map(|tile| {
                let What::Device(id) = &tile.what else { return None };
                Some((id.clone(), corner(on(area, tile.rect)), self.badge(id)?))
            })
            .collect();
        let round = px(28.);
        let mut asides = Vec::new();
        for (row, (left, right)) in [Row::Computers, Row::Phones].into_iter().zip(stage.hidden) {
            let (top, high) = stage.row(row);
            let y = area.y + top + (high - round) / 2;
            if left >= 1. {
                asides.push((Rect { x: area.x + px(8.), y, width: round, height: round }, row, false));
            }
            if right >= 1. {
                asides.push((Rect { x: area.x + area.width - px(8.) - round, y, width: round, height: round }, row, true));
            }
        }
        Laid { stage, area, bar, boxed, says, wrong, offers, field, low, two, stands, badges, asides, scale }
    }

    /// What is under a point.
    fn spot(&self, laid: &Laid, x: f64, y: f64) -> Option<Spot> {
        if laid.field.is_some_and(|r| r.contains(x, y)) {
            return Some(Spot::Name);
        }
        if let Some(n) = laid.offers.iter().position(|(r, _)| r.contains(x, y)) {
            return Some(Spot::Button(n));
        }
        if !laid.area.contains(x, y) {
            return None;
        }
        if let Some((_, row, right)) = laid.asides.iter().find(|(r, ..)| r.contains(x, y)) {
            return Some(Spot::Aside(*row, *right));
        }
        // A badge is a little larger to the pointer than it is.
        let out = (4. * laid.scale).round() as i32;
        let large = |r: Rect| Rect { x: r.x - out, y: r.y - out, width: r.width + 2 * out, height: r.height + 2 * out };
        if let Some((id, ..)) = laid.badges.iter().find(|(_, r, _)| large(*r).contains(x, y)) {
            return Some(Spot::Badge(id.clone()));
        }
        if let Some(tile) = laid.stage.tiles.iter().find(|tile| on(laid.area, tile.rect).contains(x, y)) {
            return Some(match &tile.what {
                What::Device(id) => Spot::Device(id.clone()),
                What::More(row) => Spot::More(*row),
            });
        }
        self.line_at(&laid.stage, (x - f64::from(laid.area.x), y - f64::from(laid.area.y)), NEAR * laid.scale)
    }

    /// Whether a line is drawn by itself. One that shares another's way is so
    /// only while it is chosen, or the device whose lines come forward one by
    /// one.
    fn alone(&self, wire: &Wire) -> bool {
        !wire.shared
            || match &self.chosen {
                None => false,
                Some(Chosen::Line(ends)) => *ends == wire.ends,
                // The line over the computers is this one's as a whole.
                Some(Chosen::Device(id)) => wire.ends.contains(id) && (&wire.ends[0], id) != (&Id::Here, &Id::Here),
            }
    }

    /// What is nearest to a point of the map, no farther than `near` pixels:
    /// a line, or the short one by which a device hangs on another.
    fn line_at(&self, stage: &Stage, at: Point, near: f64) -> Option<Spot> {
        let own = stage.wires.iter().filter(|wire| self.alone(wire)).map(|wire| (wire.way.off(at), Spot::Line(wire.ends.clone())));
        let under = stage.under.as_ref().and_then(|line| line.near(at)).map(|(id, far)| (far, Spot::Stem(id.clone())));
        let over = stage.over.as_ref().and_then(|line| line.near(at)).and_then(|(id, far)| {
            let ends = [Id::Here, id.clone()];
            let spot = if *id == Id::Here { Spot::Stem(Id::Here) } else { stage.wires.iter().any(|wire| wire.ends == ends).then_some(Spot::Line(ends))? };
            Some((far, spot))
        });
        // One whose lines are shown one by one hangs on nothing meanwhile.
        let chosen = |spot: &Spot| matches!((spot, &self.chosen), (Spot::Stem(id), Some(Chosen::Device(chosen))) if id == chosen);
        let near = own.chain(under).chain(over).filter(|(far, spot)| *far <= near && !chosen(spot));
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, spot)| spot)
    }

    /// The device that takes a line drawn to that point: the nearest of
    /// those it could be connected with.
    fn taker(&self, laid: &Laid, from: &Id, x: f64, y: f64) -> Option<Id> {
        let far = |r: Rect| {
            let away = |at: f64, start: i32, long: i32| (f64::from(start) - at).max(at - f64::from(start + long)).max(0.);
            away(x, r.x, r.width).hypot(away(y, r.y, r.height))
        };
        let could = self.picture.could(from);
        let near = could.iter().filter_map(|device| Some((far(on(laid.area, laid.stage.device(&device.id)?)), &device.id)));
        near.filter(|(far, _)| *far <= REACH * laid.scale).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, id)| id.clone())
    }

    /// Whether the map or its bar is there.
    pub fn within(laid: &Laid, x: f64, y: f64) -> bool {
        laid.area.contains(x, y) || laid.bar.contains(x, y)
    }

    /// The pointer over the map, a press and its release: what is to be done.
    pub fn mouse(&mut self, mouse: &Mouse, laid: &Laid) -> Option<Act> {
        let at = (mouse.x, mouse.y);
        match mouse.kind {
            MouseKind::Down if mouse.button == 0 => {
                let spot = self.spot(laid, mouse.x, mouse.y);
                self.by_keys = false;
                if let Some(Spot::Device(id) | Spot::Badge(id)) = &spot {
                    self.at = Some(What::Device(id.clone()));
                }
                if let (Some(Spot::Name), Some(r), Some((_, field))) = (&spot, laid.field, &mut self.naming) {
                    field.locate_in(Style::Quiet, mouse.x, written(r, laid.scale), laid.scale, mouse.modifiers & modifiers::SHIFT != 0, mouse.clicks);
                    field.dragging = true;
                }
                self.hover = spot.clone();
                self.held = Some(Held { does: does_of(spot.as_ref(), laid).cloned(), spot, from: at, to: at, drawn: false });
                None
            }
            MouseKind::Dragged | MouseKind::Moved if self.held.is_some() => {
                let mut held = self.held.take()?;
                held.to = at;
                match &held.spot {
                    Some(Spot::Device(id)) => {
                        if !held.drawn && (at.0 - held.from.0).hypot(at.1 - held.from.1) > PULL * laid.scale && !self.picture.could(id).is_empty() {
                            // It is chosen from here on: the others show
                            // whether they would take the line.
                            held.drawn = true;
                            (self.chosen, self.told, self.naming) = (Some(Chosen::Device(id.clone())), None, None);
                        }
                        self.hover = if held.drawn { self.taker(laid, id, at.0, at.1).map(Spot::Device) } else { self.spot(laid, at.0, at.1).filter(|spot| Some(spot) == held.spot.as_ref()) };
                    }
                    Some(Spot::Name) => {
                        if let (Some(r), Some((_, field))) = (laid.field, &mut self.naming) {
                            field.locate_in(Style::Quiet, at.0, written(r, laid.scale), laid.scale, true, 1);
                        }
                    }
                    _ => self.hover = self.spot(laid, at.0, at.1).filter(|spot| Some(spot) == held.spot.as_ref()),
                }
                self.held = Some(held);
                None
            }
            MouseKind::Up if mouse.button == 0 => {
                let held = self.held.take()?;
                let now = self.spot(laid, at.0, at.1);
                let taker = std::mem::replace(&mut self.hover, now);
                if let Some((_, field)) = &mut self.naming {
                    field.dragging = false;
                }
                if let (true, Some(Spot::Device(from))) = (held.drawn, &held.spot) {
                    let Some(Spot::Device(to)) = taker else { return None };
                    (self.told, self.naming) = (None, None);
                    let act = self.turn(from, &to)?;
                    self.drawn = Some([from.clone(), to]);
                    return self.does(act);
                }
                if self.hover != held.spot || does_of(held.spot.as_ref(), laid) != held.does.as_ref() {
                    return None;
                }
                match held.spot {
                    Some(spot) => self.press(&spot, laid),
                    // The ground: nothing is chosen any more. The bar is
                    // none, its words are read there.
                    None if laid.area.contains(at.0, at.1) => {
                        (self.chosen, self.told, self.naming) = (None, None, None);
                        None
                    }
                    None => None,
                }
            }
            MouseKind::Moved => {
                self.hover = self.spot(laid, mouse.x, mouse.y);
                None
            }
            _ => None,
        }
    }

    /// Whether the answers to an agent's question have stood where they are
    /// for long enough.
    fn still(&self) -> bool {
        self.answers.as_ref().is_some_and(|(_, since)| since.elapsed() >= SETTLE)
    }

    /// Whether a press that began on the map is held.
    pub fn holds(&self) -> bool {
        self.held.is_some()
    }

    /// What the pointer is over: something to press, text, or neither.
    pub fn points(&self) -> Pointer {
        match &self.hover {
            Some(Spot::Name) => Pointer::Text,
            Some(_) if self.drawing().is_none() => Pointer::Link,
            _ => Pointer::Arrow,
        }
    }

    /// Shows at once what will be, and hands it on.
    fn does(&mut self, act: Act) -> Option<Act> {
        let to = |name: &String| (Id::Here, Id::Computer(name.clone()));
        match &act {
            Act::Change(change) => self.hope(change.clone()),
            Act::Changes(changes) => changes.iter().for_each(|change| self.hope(change.clone())),
            Act::Computer(name, Choice::Connect) => {
                let (here, there) = to(name);
                self.hope(Change::Connect(here, there));
            }
            Act::Computer(name, Choice::Disconnect) => {
                let (here, there) = to(name);
                self.hope(Change::Disconnect(here, there));
            }
            _ => {}
        }
        Some(act)
    }

    fn press(&mut self, spot: &Spot, laid: &Laid) -> Option<Act> {
        self.awaited = None;
        self.told = None;
        // A press anywhere else leaves a name as it was.
        if !matches!(spot, Spot::Button(_) | Spot::Name) {
            self.naming = None;
        }
        match spot {
            Spot::Badge(id) if self.badge(id) == Some(Badge::Firm) => {
                self.told = Some((firm(), false));
                None
            }
            Spot::Device(id) | Spot::Badge(id) => {
                // A plus connects wherever its device is pressed. What is
                // connected goes only with a press on the tick itself: who
                // presses a device to see what it is connected with cuts
                // nothing.
                let turns = match self.badge(id) {
                    Some(Badge::Free) => true,
                    Some(Badge::Ticked) => matches!(spot, Spot::Badge(_)),
                    Some(Badge::Firm) | None => false,
                };
                match self.chosen.clone() {
                    Some(Chosen::Device(chosen)) if turns => {
                        let act = self.turn(&chosen, id)?;
                        self.source = Some(chosen);
                        self.does(act)
                    }
                    Some(Chosen::Device(chosen)) if chosen == *id => {
                        self.chosen = None;
                        None
                    }
                    _ => {
                        self.chosen = Some(Chosen::Device(id.clone()));
                        None
                    }
                }
            }
            Spot::Line(ends) => {
                let same = matches!(&self.chosen, Some(Chosen::Line(chosen)) if chosen == ends);
                self.chosen = (!same).then(|| Chosen::Line(ends.clone()));
                None
            }
            Spot::Stem(id) => {
                self.chosen = Some(Chosen::Device(id.clone()));
                None
            }
            Spot::More(Row::Computers) => Some(Act::AddComputer),
            Spot::More(Row::Phones) => Some(Act::ConnectPhone),
            Spot::Aside(row, right) => {
                let by = f64::from(laid.area.width) * 0.7;
                let n = usize::from(*row == Row::Phones);
                self.scroll[n] = laid.stage.scrolled[n] + if *right { -by } else { by };
                None
            }
            Spot::Name => None,
            // An agent asks unasked: a press just as its question comes was
            // meant for what the bar had before.
            Spot::Button(n) if laid.offers.get(*n)?.1.answers().is_some() && !self.still() => None,
            Spot::Button(n) => match laid.offers.get(*n)?.1.does.clone() {
                Does::Name(id) => {
                    self.name(id);
                    None
                }
                Does::Keep => self.keep_name(),
                Does::Leave => {
                    self.naming = None;
                    None
                }
                Does::Act(act) => {
                    if let Act::Changes(changes) = &act
                        && let [Change::All(id, _)] = changes.as_slice()
                    {
                        self.source = Some(id.clone());
                    }
                    self.does(act)
                }
            },
        }
    }

    /// The name is what is written by now. None at all: what the phone calls
    /// itself.
    fn keep_name(&mut self) -> Option<Act> {
        let (id, field) = self.naming.take()?;
        let name = field.value.trim().to_owned();
        let same = self.picture.device(&id).is_none_or(|device| device.name == name);
        if same { None } else { self.does(Act::Change(Change::Rename(id, name))) }
    }

    /// Turns the wheel sideways over a row that goes on past the page: whether
    /// there is one, and it is not the page that is to be scrolled.
    pub fn scroll(&mut self, laid: &Laid, (x, y): Point, by: f64) -> bool {
        if by == 0. || !laid.area.contains(x, y) {
            return false;
        }
        let upper = y - f64::from(laid.area.y) < f64::from(laid.stage.height) / 2.;
        let n = usize::from(!upper);
        if laid.stage.hidden[n] == (0., 0.) {
            return false;
        }
        self.scroll[n] = laid.stage.scrolled[n] + by;
        self.at_once = true;
        true
    }

    /// A key while the keys are in the map: whether it was the map's, and
    /// what is to be done.
    pub fn key(&mut self, view: View, key: &Key, laid: &Laid) -> (bool, Option<Act>) {
        const LEFT: u16 = 0x7b;
        const RIGHT: u16 = 0x7c;
        const DOWN: u16 = 0x7d;
        const UP: u16 = 0x7e;
        let returns = matches!(key.code, 0x24 | 0x4c);
        self.by_keys = true;
        if let Some((_, field)) = &mut self.naming {
            if returns && !key.repeat && !key.composing {
                return (true, self.keep_name());
            }
            return (field.edit_key(view, key), None);
        }
        let at = self.at.clone().unwrap_or(What::Device(Id::Here));
        match key.code {
            LEFT | RIGHT | DOWN | UP => {
                let Some(from) = laid.stage.tile(&at) else {
                    self.at = Some(What::Device(Id::Here));
                    return (true, None);
                };
                let middle = |r: Rect| r.x + r.width / 2;
                let to = laid.stage.tiles.iter().filter(|tile| match key.code {
                    LEFT => tile.rect.y == from.y && tile.rect.x < from.x,
                    RIGHT => tile.rect.y == from.y && tile.rect.x > from.x,
                    DOWN => tile.rect.y > from.y,
                    _ => tile.rect.y < from.y,
                });
                if let Some(tile) = to.min_by_key(|tile| (middle(tile.rect) - middle(from)).abs()) {
                    self.at = Some(tile.what.clone());
                    self.bring(laid, tile.rect);
                }
                (true, None)
            }
            0x31 | 0x24 | 0x4c if key.repeat => (true, None),
            0x31 => {
                let spot = match at {
                    What::Device(id) if self.badge(&id).is_some() => Spot::Badge(id),
                    What::Device(id) => Spot::Device(id),
                    What::More(row) => Spot::More(row),
                };
                (true, self.press(&spot, laid))
            }
            _ if returns => {
                // What an agent asks is not allowed by a Return that was
                // meant for something else.
                match (&at, laid.offers.last()) {
                    (What::More(row), _) => (true, self.press(&Spot::More(*row), laid)),
                    (_, Some((_, offer))) if offer.answers().is_some() => (true, None),
                    (_, Some(_)) => (true, self.press(&Spot::Button(laid.offers.len() - 1), laid)),
                    (What::Device(id), None) => (true, self.press(&Spot::Device(id.clone()), laid)),
                }
            }
            _ => (false, None),
        }
    }

    /// Esc: lets go of what is drawn, of a name that is written, of what the
    /// bar says or of what is chosen. False where there is none of these.
    pub fn back(&mut self) -> bool {
        self.held.take().is_some_and(|held| held.drawn) || self.naming.take().is_some() || self.told.take().is_some() || self.chosen.take().is_some()
    }

    /// The tile that has the keys, where it is in the window.
    pub fn keyed(&self, laid: &Laid) -> Option<Rect> {
        Some(on(laid.area, laid.stage.tile(self.at.as_ref()?)?))
    }

    /// Scrolls a row until a tile of it is seen whole.
    fn bring(&mut self, laid: &Laid, tile: Rect) {
        let n = usize::from(laid.stage.tiles.first().is_some_and(|first| first.rect.y != tile.y));
        if laid.stage.hidden[n] == (0., 0.) {
            return;
        }
        let margin = (44. * laid.scale).round() as i32;
        let (past, short) = (tile.x + tile.width + margin - laid.stage.width, margin - tile.x);
        let by = if past > 0 { -past } else { short.max(0) };
        self.scroll[n] = laid.stage.scrolled[n] + f64::from(by);
    }

    /// Whether the pointer or a press is near enough for a line to be lit.
    fn lit(&self, ends: &[Id; 2]) -> bool {
        self.held.is_none() && matches!(&self.hover, Some(Spot::Line(line)) if line == ends)
    }

    /// Every line as it is drawn while nothing moves: green where the two are
    /// connected now, grey where they belong together and are not at this
    /// moment, dashed in amber while it is made. What is chosen comes
    /// forward, and all others fade back.
    fn strands(&self, laid: &Laid, theme: &Theme) -> Vec<Strand> {
        let (c, stage) = (&theme.chrome, &laid.stage);
        let own: Vec<&Wire> = stage.wires.iter().filter(|wire| self.alone(wire)).collect();
        let rest: f64 = match (theme.is_dark(), theme.is_black()) {
            (false, _) => 0.47,
            (true, true) => 0.4,
            (true, false) => 0.38,
        };
        let rest = if own.len() > MANY { rest * 0.7 } else { rest };
        let look = |how: How| match how {
            How::Making | How::Asked(_) => (c.status[2], 1.),
            How::InUse => (c.status[3], 1.),
            How::Idle => (c.label, rest),
        };
        let forward = |strong: f64| (rest.max(strong) * 2.).min(1.);
        // Mixed with the page and not seen through: where many cross they
        // are no darker than one.
        let mixed = |ink: Rgb, strong: f64| {
            let [r, g, b] = blend(theme.plane(0), ink, strong).map(f64::from);
            [r, g, b, 255.]
        };
        let strand = |key: Known, way: Way, ink: [f64; 4], layer: u8| Strand { key, way, grown: 1., ink, light: 0., layer };
        let mut strands = Vec::new();

        // Where the chosen device could have one and has none.
        let device = if let Some(Chosen::Device(id)) = &self.chosen { Some(id) } else { None };
        let pale = stage.loose.iter().filter(|(ends, _)| device.is_some_and(|id| ends.contains(id)));
        strands.extend(pale.map(|(ends, way)| strand(Known::Loose(ends.clone()), way.clone(), mixed(c.label, PALE), 0)));

        // What many share: what is being made under what is connected, and
        // over that what is connected now, for each of those that use it.
        for (row, line) in [(Row::Computers, &stage.over), (Row::Phones, &stage.under)] {
            let Some(line) = line else { continue };
            let whole = row == Row::Computers && device == Some(&Id::Here);
            let shade = |how: How| {
                let (ink, strong) = look(how);
                mixed(ink, if whole { forward(strong) } else { strong * if self.chosen.is_some() { FADED } else { 1. } })
            };
            // One whose lines are shown one by one has no part in it.
            let part = |wire: &&Wire| wire.shared && (wire.ends[0] == Id::Here) == (row == Row::Computers) && (whole || device.is_none_or(|id| !wire.ends.contains(id)));
            let wires: Vec<&Wire> = stage.wires.iter().filter(part).collect();
            let mut hang = |of: Part, wires: &[&Wire], bare: &[&Id], ink: [f64; 4], layer: u8| {
                let strung = line.of(|id| wires.iter().any(|wire| wire.ends.contains(id)));
                strands.extend(strung.across.map(|way| strand(Known::Shared(row, of.clone(), None), way, ink, layer)));
                strands.extend(strung.stems.into_iter().filter(|(id, _)| !bare.contains(&id)).map(|(id, way)| strand(Known::Shared(row, of.clone(), Some(id)), way, ink, layer)));
            };
            let (making, there): (Vec<&Wire>, Vec<&Wire>) = wires.into_iter().partition(|wire| wire.how == How::Making);
            let used: Vec<&Wire> = there.iter().copied().filter(|wire| wire.how == How::InUse).collect();
            hang(Part::Making, &making, &[], shade(How::Making), 1);
            // Where a green one turns off there is no grey one under it.
            let bare: Vec<&Id> = used.iter().flat_map(|wire| &wire.ends).collect();
            hang(Part::All, &there, &bare, shade(How::Idle), 2);
            let mut whose: Vec<&Id> = used.iter().map(|wire| &wire.ends[0]).collect();
            whose.dedup();
            for one in whose {
                let its: Vec<&Wire> = used.iter().copied().filter(|wire| wire.ends[0] == *one).collect();
                hang(Part::Used(one.clone()), &its, &[], shade(How::InUse), 3);
            }
        }

        for wire in own {
            let (ink, strong) = look(wire.how);
            let (strong, light, layer) = match &self.chosen {
                Some(Chosen::Line(chosen)) if *chosen == wire.ends => (forward(strong), 1., 6),
                Some(Chosen::Device(id)) if wire.ends.contains(id) => (forward(strong), 0., 5),
                Some(_) => (strong * FADED, 0., 4),
                None => (strong, 0., if wire.how == How::Idle { 2 } else { 4 }),
            };
            let way = if self.turned.contains(&wire.ends) { wire.way.back() } else { wire.way.clone() };
            let dashed = matches!(wire.how, How::Making | How::Asked(_));
            strands.push(Strand { light, ..strand(Known::Line(wire.ends.clone(), dashed), way, mixed(ink, strong), layer) });
        }
        strands
    }

    /// Has the map come to what it is to show now: before each picture of
    /// it. With `still` it is there at once.
    pub fn tend(&mut self, laid: &Laid, still: bool, theme: &Theme) {
        // Until the network is read there is nothing.
        if !self.read {
            return;
        }
        let answers: Vec<(Rect, u64)> = laid.offers.iter().filter_map(|(r, offer)| Some((*r, offer.answers()?))).collect();
        if self.answers.as_ref().is_none_or(|(there, _)| *there != answers) {
            self.answers = Some((answers, Instant::now()));
        }
        // A new line grows from the device that was pressed, and else from
        // its first end.
        let ends = || laid.stage.wires.iter().map(|wire| &wire.ends);
        let new: Vec<[Id; 2]> = ends().filter(|ends| !self.known.contains(ends)).cloned().collect();
        self.turned.retain(|turned| !new.contains(turned) && ends().any(|ends| ends == turned));
        self.turned.extend(new.iter().filter(|ends| self.source.as_ref() == Some(&ends[1])).cloned());
        self.source = None;
        if !new.is_empty() || self.known.len() != laid.stage.wires.len() {
            self.known = ends().cloned().collect();
        }
        let pieces = laid.stage.tiles.iter().map(|tile| Piece { what: tile.what.clone(), rect: tile.rect, there: 1. }).collect();
        let on = |yes: bool| if yes { 1. } else { 0. };
        let shown = Shown { pieces, strands: self.strands(laid, theme), badges: on(!laid.badges.is_empty()), bar: on(laid.boxed) };
        // In a window that gets another size, and under the wheel, all of it
        // is where it is.
        let room = (laid.area.width, laid.area.height);
        let moved = std::mem::replace(&mut self.room, room) != room;
        let still = still || moved || std::mem::take(&mut self.at_once);
        self.motion.show(shown, new, self.drawn.take().as_ref(), still, Instant::now());
    }

    /// Whether anything on it still moves, so that another picture has to
    /// follow.
    pub fn moves(&self) -> bool {
        self.motion.moves(Instant::now())
    }

    /// The line drawn by hand: from its tile's edge to the pointer; or, where
    /// one takes it, as it will be between the two.
    fn live(&self, laid: &Laid) -> Option<Way> {
        let (from, to) = self.drawing()?;
        if let Some(to) = to {
            let mut after = self.picture.clone();
            made(&mut after, &Change::Connect(from.clone(), to.clone()));
            let stage = places::lay_out(&after, laid.stage.width, laid.low, laid.stage.scrolled, laid.scale);
            let wire = stage.wires.iter().find(|wire| wire.ends.contains(from) && wire.ends.contains(to))?;
            return Some(beside(laid.area, &wire.way));
        }
        let tile = on(laid.area, laid.stage.device(from)?);
        let end = self.held.as_ref()?.to;
        let (head, foot) = (f64::from(tile.y), f64::from(tile.y + tile.height));
        // It leaves by the edge that looks to where it goes: a phone's by its
        // head, always.
        let by_head = !laid.stage.upper(&What::Device(from.clone())) || end.1 < (head + foot) / 2.;
        let start = (f64::from(tile.x) + f64::from(tile.width) / 2., if by_head { head } else { foot });
        let far = (end.1 - start.1).abs();
        let bend = (far * 0.55).max(28. * laid.scale);
        // One that ends beside where it began goes over what is between.
        let arch = if by_head { end.1 > start.1 - 12. * laid.scale } else { end.1 < start.1 + 12. * laid.scale };
        let out = if by_head { -bend } else { bend };
        let into = if arch { out } else { -out.signum() * bend.min(far * 0.6) };
        Some(Curve { from: start, out: (start.0, start.1 + out), into: (end.0, end.1 + into), to: end }.into())
    }
}

/// Where a name is written in its field.
fn written(r: Rect, scale: f64) -> Rect {
    let side = (10. * scale).round() as i32;
    Rect { x: r.x + side, width: (r.width - 2 * side).max(0), ..r }
}

/// What the name and the words under it on a tile are written in.
fn tile_styles(small: bool) -> (Style, Style) {
    if small { (Style::Section, Style::Age) } else { (Style::Name, Style::Note) }
}

/// The room between a tile's edge and its words, in points.
fn side_room(small: bool) -> f64 {
    if small { 4. } else { 8. }
}

/// How high two lines of a name stand over each other, in points.
const NAME_LINE: f64 = 15.;

/// A line of the map: whole, or in dashes.
fn draw_strand(p: &mut Paint<'_, '_>, way: &Way, grown: f64, dashed: bool, pen: f64, color: [u8; 4]) {
    let curves = if dashed { way.dashes(5. * p.scale, 6. * p.scale, grown) } else { way.grown(grown) };
    p.marks.extend(curves.into_iter().map(|curve| Mark::Curve { curve, pen, color }));
}

/// The light round a line that is chosen or under the pointer, as strong as
/// that. One of several parts is mixed with the page, as they lie over each
/// other where they meet.
fn draw_light(p: &mut Paint<'_, '_>, way: &Way, grown: f64, pen: f64, light: f64, theme: &Theme) {
    let strong = 0.22 * light;
    let color = if way.parts().len() == 1 { tint(theme.accent(), (255. * strong).round() as u8) } else { tint(blend(theme.plane(0), theme.accent(), strong), 0xff) };
    draw_strand(p, way, grown, false, pen + 8. * p.scale, color);
}

/// How a long row goes on past the page: it becomes the page's ground on its
/// way to the edge, with the lines that go there.
fn draw_end(p: &mut Paint<'_, '_>, laid: &Laid, row: Row, right: bool, ground: Rgb) {
    // Under the round arrow nothing is left; beside it the row comes.
    const STRIPS: i32 = 32;
    const SOFT: f64 = 13.;
    let (area, (upper, high), (lower, _)) = (laid.area, laid.stage.row(Row::Computers), laid.stage.row(Row::Phones));
    let (top, foot) = match row {
        Row::Computers => (0, lower),
        Row::Phones => (upper + high, area.height),
    };
    let wide = p.px(2.);
    for n in 0..STRIPS {
        // The first is at the edge.
        let t = (f64::from(STRIPS - n) / SOFT).min(1.);
        let x = if right { area.x + area.width - (n + 1) * wide } else { area.x + n * wide };
        p.fill(Rect { x, y: area.y + top, width: wide, height: foot - top }, 0., tint(ground, (255. * t * t * (3. - 2. * t)).round() as u8));
    }
}

/// The outline of a place that is still free, in dashes: as many along each
/// side as fit, and one round each corner.
fn draw_free(p: &mut Paint<'_, '_>, r: Rect, radius: f64, color: [u8; 4]) {
    let pen = (1.25 * p.scale).round().max(1.);
    let half = pen / 2.;
    let (left, top) = (f64::from(r.x) + half, f64::from(r.y) + half);
    let (right, foot) = (f64::from(r.x + r.width) - half, f64::from(r.y + r.height) - half);
    let round = (radius * p.scale - half).max(0.);
    let (dash, gap) = (3.5 * p.scale, 4.5 * p.scale);
    let mut add = |curve: Curve| p.marks.push(Mark::Curve { curve, pen, color });
    let near = round * (1. - 0.5523);
    for (x, y, sx, sy) in [(left, top, 1., 1.), (right, top, -1., 1.), (right, foot, -1., -1.), (left, foot, 1., -1.)] {
        let corner = Curve { from: (x, y + sy * round), out: (x, y + sy * near), into: (x + sx * near, y), to: (x + sx * round, y) };
        add(corner.part(0.3, 0.7));
    }
    let sides = [((left + round, top), (right - round, top)), ((left + round, foot), (right - round, foot)), ((left, top + round), (left, foot - round)), ((right, top + round), (right, foot - round))];
    for (from, to) in sides {
        for curve in Way::from(Curve::line(from, to)).dashes(dash, gap, 1.) {
            add(curve);
        }
    }
}

impl Map {
    /// Draws the map and its bar, and tells where the caret is of a name that
    /// is written. `keys` are in it, or on a button of its bar.
    pub fn draw(&self, p: &mut Paint<'_, '_>, laid: &Laid, keys: Keys, theme: &Theme) -> Option<Rect> {
        let shown = self.motion.at(Instant::now()).0;
        let c = &theme.chrome;
        let pen = places::pen(laid.scale);
        for way in laid.stage.invites.iter().filter(|_| self.read) {
            draw_strand(p, &beside(laid.area, way), 1., true, pen, tint(blend(theme.plane(0), c.label, PALE), 0xff));
        }
        // One under the pointer that shares its way with others has its light
        // under all of them.
        for wire in laid.stage.wires.iter().filter(|wire| self.lit(&wire.ends) && !self.alone(wire)) {
            draw_light(p, &beside(laid.area, &wire.way), 1., pen, 0.5, theme);
        }
        for strand in &shown.strands {
            let way = beside(laid.area, &strand.way);
            let light = strand.light.max(if strand.key.ends().is_some_and(|ends| self.lit(ends)) { 0.5 } else { 0. });
            if light > 0. {
                draw_light(p, &way, strand.grown, pen, light, theme);
            }
            draw_strand(p, &way, strand.grown, strand.key.dashed(), pen, strand.ink.map(|part| part.round() as u8));
        }
        let live = self.live(laid);
        if let Some(way) = &live {
            draw_strand(p, way, 1., true, pen, tint(c.status[2], 0xff));
            if let Some((x, y)) = way.parts().last().map(|part| part.to) {
                let side = (8. * laid.scale).round() as i32;
                p.fill(Rect { x: x.round() as i32 - side / 2, y: y.round() as i32 - side / 2, width: side, height: side }, 4., tint(c.status[2], 0xff));
            }
        }
        for piece in &shown.pieces {
            self.draw_piece(p, laid, piece, keys, live.is_some(), theme);
        }
        for (id, r, badge) in &laid.badges {
            self.draw_badge(p, id, *r, *badge, shown.badges, theme);
        }
        for (r, row, right) in &laid.asides {
            draw_end(p, laid, *row, *right, theme.plane(0));
            let hover = self.hover == Some(Spot::Aside(*row, *right));
            look::surface(p, *r, 14., theme.plane(2), true, theme);
            if hover {
                p.fill(*r, 14., theme.over());
            }
            p.sized(*r, if *right { Icon::Right } else { Icon::Left }, 14., if hover { c.label } else { c.secondary });
        }
        self.draw_bar(p, laid, shown.bar, keys, theme)
    }

    /// A tile: its sign, its name and how it stands; or the pale one of a
    /// row that has nobody yet.
    fn draw_piece(&self, p: &mut Paint<'_, '_>, laid: &Laid, piece: &Piece, keys: Keys, drawing: bool, theme: &Theme) {
        let c = &theme.chrome;
        let r = on(laid.area, piece.rect);
        let ground = theme.plane(0);
        let there = |alpha: u8| (f64::from(alpha) * piece.there).round() as u8;
        let ink = |ink: Rgb| blend(ground, ink, piece.there);
        let radius = 14.;
        let px = |points: f64| (points * laid.scale).round() as i32;
        let small = laid.stage.small;
        // Where one of the names takes two lines, every sign and every state
        // is as high as beside it, and a name of one line is in the middle.
        let (sign_top, side, name_top, line_top) = match (small, laid.low, laid.two) {
            (false, ..) => (12., 32., 50., 67.),
            (true, true, _) => (10., 24., 39., 55.),
            (true, false, false) => (16., 24., 46., 62.),
            (true, false, true) => (10., 24., 45., 68.),
        };
        let (name_style, line_style) = tile_styles(small);
        let part = |top: f64, high: f64| Rect { x: r.x + px(3.), y: r.y + px(top), width: r.width - 2 * px(3.), height: px(high) };
        let room = f64::from(r.width) / laid.scale - 2. * side_room(small);
        let icon = |p: &mut Paint<'_, '_>, icon: Icon, side: f64, top: f64, color: [u8; 4]| {
            let side = px(side);
            p.marks.push(Mark::Icon { icon, side: side as u16, x: r.x + (r.width - side) / 2, y: r.y + px(top), color });
        };
        let keyed = keys == Keys::Map && self.by_keys && !self.typing() && self.at.as_ref().is_some_and(|at| *at == piece.what);
        match &piece.what {
            What::More(row) => {
                let hover = self.hover == Some(Spot::More(*row)) && self.held.as_ref().is_none_or(|held| held.spot == self.hover);
                // The line that leads here ends at its edge.
                p.fill(r, radius, tint(ground, there(0xff)));
                if hover {
                    p.fill(r, radius, theme.over());
                }
                if keyed {
                    look::ring(p, r, radius, theme);
                }
                draw_free(p, r, radius, tint(c.label, there(if hover { 0x66 } else { 0x38 })));
                // The one that will stand there, pale, and what a press does.
                let (kind, words) = if *row == Row::Computers { (Icon::Desktop, "Add a Computer") } else { (Icon::Handset, "Connect a Phone") };
                icon(p, kind, side, sign_top + 4., tint(if hover { c.secondary } else { c.tertiary }, there(0xff)));
                let style = if small { Style::Age } else { Style::Message };
                let lines = in_two(words, style, room);
                let middle = (name_top + line_top) / 2. + 2.;
                for (n, line) in lines.iter().enumerate() {
                    let top = middle + (n as f64 - (lines.len() - 1) as f64 / 2.) * NAME_LINE;
                    p.text(part(top, 17.), line, style, Align::Center, ink(if hover { c.label } else { c.secondary }));
                }
            }
            What::Device(id) => {
                let Some(device) = self.picture.device(id) else {
                    // It is on its way out: its place, without a word.
                    p.fill(r, radius, tint(theme.plane(2), there(0xff)));
                    look::edge(p, r, radius, tint([theme.edge()[0], theme.edge()[1], theme.edge()[2]], there(theme.edge()[3])));
                    return;
                };
                let chosen = matches!(&self.chosen, Some(Chosen::Device(one)) if one == id);
                let hover = matches!(&self.hover, Some(Spot::Device(one) | Spot::Badge(one) | Spot::Stem(one)) if one == id);
                let takes = drawing && hover;
                let [er, eg, eb, ea] = theme.edge();
                if takes {
                    // It glows as the line comes near.
                    let out = px(2.);
                    p.marks.push(Mark::Shadow { x: r.x - out, y: r.y - out, width: (r.width + 2 * out) as u16, height: (r.height + 2 * out) as u16, radius: px(radius + 2.) as u16, soft: px(10.) as u16, color: tint(c.status[2], 0x70) });
                }
                if keyed {
                    look::ring(p, r, radius, theme);
                }
                p.fill(r, radius, tint(theme.plane(2), there(0xff)));
                if hover && !drawing {
                    p.fill(r, radius, theme.over());
                }
                if chosen {
                    look::edge_of(p, r, radius, 2., tint(theme.accent(), there(0xff)));
                } else if takes {
                    look::edge_of(p, r, radius, 2., tint(c.status[2], there(0xff)));
                } else {
                    look::edge(p, r, radius, [er, eg, eb, there(ea)]);
                }
                let off = device.stands == Stands::Off;
                icon(p, sign(device.kind), side, sign_top, tint(if off { c.tertiary } else { c.label }, there(0xff)));
                // A name shows as it is written.
                let name = self.naming.as_ref().filter(|(one, field)| one == id && !field.value.trim().is_empty()).map_or(device.name.as_str(), |(_, field)| field.value.trim());
                let name = visible(name);
                let lines = if laid.two { in_two(&name, name_style, room) } else { vec![middle(&name, name_style, room)] };
                let first = name_top - (lines.len() - 1) as f64 * NAME_LINE / 2.;
                for (n, line) in lines.iter().enumerate() {
                    p.text(part(first + n as f64 * NAME_LINE, 17.), line, name_style, Align::Center, ink(if off { c.secondary } else { c.label }));
                }
                // How it stands: a dot and a word, together in the middle.
                let Some(stands) = laid.stands.iter().find(|stands| stands.id == *id) else { return };
                let line = part(line_top, 15.);
                let (dot_side, dot_gap) = (px(DOT), px(DOT_GAP));
                let before = if stands.dot.is_some() { dot_side + dot_gap } else { 0 };
                let wide = ((line_style.wide(&stands.words) * laid.scale).ceil() as i32 + 1).min(line.width - before);
                let x = line.x + (line.width - before - wide) / 2;
                if let Some(dot) = stands.dot {
                    p.fill(Rect { x, y: line.y + (line.height - dot_side) / 2, width: dot_side, height: dot_side }, 3., tint(dot.ink(theme), there(0xff)));
                }
                p.text(Rect { x: x + before, width: wide, ..line }, &stands.words, line_style, Align::Start, ink(if stands.wrong { theme.status_label("error") } else { c.secondary }));
            }
        }
    }

    /// The tick or the plus at a corner, `there` as far as it has come.
    fn draw_badge(&self, p: &mut Paint<'_, '_>, id: &Id, r: Rect, badge: Badge, there: f64, theme: &Theme) {
        let c = &theme.chrome;
        // Lit where a press would change it.
        let hover = match &self.hover {
            Some(Spot::Badge(one)) => one == id && badge != Badge::Firm,
            Some(Spot::Device(one)) => one == id && badge == Badge::Free,
            _ => false,
        };
        let alpha = |full: u8| (f64::from(full) * there).round() as u8;
        let out = p.px(2.);
        let around = Rect { x: r.x - out, y: r.y - out, width: r.width + 2 * out, height: r.height + 2 * out };
        let round = f64::from(r.width) / p.scale / 2.;
        // Cut out of the tile's edge by a line of the page's ground.
        p.fill(around, round + 2., tint(theme.plane(0), alpha(0xff)));
        let icon = |p: &mut Paint<'_, '_>, icon: Icon, points: f64, color: [u8; 4]| {
            let side = p.px(points);
            p.marks.push(Mark::Icon { icon, side: side as u16, x: r.x + (r.width - side) / 2, y: r.y + (r.height - side) / 2, color });
        };
        match badge {
            Badge::Ticked | Badge::Firm => {
                let face = if badge == Badge::Firm { c.status[0] } else { theme.blue() };
                p.fill(r, round, tint(face, alpha(0xff)));
                if hover {
                    p.fill(r, round, tint([0xff; 3], alpha(0x24)));
                }
                icon(p, Icon::Check, 12., tint([0xff; 3], alpha(0xff)));
            }
            Badge::Free => {
                p.fill(r, round, tint(theme.plane(2), alpha(0xff)));
                let ink = if hover { theme.accent() } else { c.secondary };
                look::edge_of(p, r, round, 1.5, tint(ink, alpha(0xff)));
                icon(p, Icon::Plus, 13., tint(if hover { ink } else { c.label }, alpha(0xff)));
            }
        }
    }

    /// The bar with what can be pressed in it; or, where there is nothing, a
    /// quiet sentence. `there` is how far it is a bar: what comes in the
    /// place of the other comes out of the page's ground.
    fn draw_bar(&self, p: &mut Paint<'_, '_>, laid: &Laid, there: f64, keys: Keys, theme: &Theme) -> Option<Rect> {
        if laid.boxed {
            look::group(p, laid.bar, theme);
        }
        let (ink, align) = match (laid.wrong, laid.boxed) {
            (true, boxed) => (theme.danger(), if boxed { Align::Start } else { Align::Center }),
            (false, true) => (theme.chrome.label, Align::Start),
            (false, false) => (theme.chrome.secondary, Align::Center),
        };
        for (r, words) in &laid.says {
            p.text(*r, words, Style::Quiet, align, ink);
        }
        let caret = laid.field.zip(self.naming.as_ref()).and_then(|(r, (_, field))| {
            let focused = keys == Keys::Map;
            let room = look::field(p, r, State::REST.focused(focused), theme);
            field.paint_in(Style::Quiet, p, theme, room, focused, "What it calls itself")
        });
        for (n, (r, offer)) in laid.offers.iter().enumerate() {
            let hover = self.hover == Some(Spot::Button(n));
            let pressed = hover && self.held.as_ref().is_some_and(|held| held.spot == self.hover);
            look::button(p, *r, offer.words, None, offer.kind, State { hover, pressed, off: false, focus: keys == Keys::Button(n) }, theme);
        }
        let come = if laid.boxed { there } else { 1. - there };
        if come < 1. {
            p.fill(laid.bar, 0., tint(theme.plane(0), ((1. - come) * 255.).round() as u8));
        }
        caret
    }

    /// What is said of what the pointer is on.
    pub fn tip(&self, laid: &Laid) -> Option<String> {
        if self.held.is_some() {
            return None;
        }
        let named = |id: &Id| self.picture.device(id);
        match self.hover.as_ref()? {
            Spot::Badge(id) => {
                let Some(Chosen::Device(chosen)) = &self.chosen else { return None };
                let (one, other) = phone_first(chosen, id);
                let (one, other) = (named(one)?.place(), named(other)?.place());
                Some(match self.badge(id)? {
                    Badge::Firm => firm(),
                    Badge::Ticked => picture::sentence(one, &[], &[other], false),
                    Badge::Free => picture::sentence(one, &[other], &[], false),
                })
            }
            Spot::Device(id) => {
                let device = named(id)?;
                let r = laid.stage.device(id)?;
                let (style, room) = (tile_styles(laid.stage.small).0, f64::from(r.width) / laid.scale - 2. * side_room(laid.stage.small));
                let cut = if laid.two { in_two(&device.name, style, room).iter().any(|line| line.contains('…')) } else { style.wide(&device.name) > room };
                match (device.why.is_empty(), cut) {
                    (false, _) => Some(device.why.clone()),
                    (true, true) => Some(device.name.clone()),
                    (true, false) => None,
                }
            }
            Spot::Line([one, other]) => Some(self.picture.says(picture::Chosen::Line(one, other))),
            Spot::Stem(id) => Some(self.picture.says(picture::Chosen::Device(id))),
            Spot::Aside(Row::Computers, _) => Some("More Computers".to_owned()),
            Spot::Aside(Row::Phones, _) => Some("More Phones".to_owned()),
            Spot::More(_) | Spot::Button(_) | Spot::Name => None,
        }
    }

    /// How many buttons the bar has, for Tab to go through.
    pub fn buttons(laid: &Laid) -> usize {
        laid.offers.len()
    }

    /// What Return and Space press on a button of the bar.
    pub fn press_button(&mut self, n: usize, laid: &Laid) -> Option<Act> {
        self.press(&Spot::Button(n), laid)
    }

    /// The map in lines, as the window's tests and whoever cannot see it read
    /// it: every device, line and button with where it is.
    pub fn describe(&self, laid: &Laid, keys: Keys) -> String {
        let mut text = String::new();
        if !self.read {
            let _ = writeln!(text, "map {} reading", laid.area);
            return text;
        }
        let _ = writeln!(text, "map {}{}", laid.area, if laid.stage.small { " small" } else { "" });
        for tile in &laid.stage.tiles {
            let r = on(laid.area, tile.rect);
            let focus = if keys == Keys::Map && self.by_keys && !self.typing() && self.at.as_ref().is_some_and(|at| *at == tile.what) { " focus" } else { "" };
            match &tile.what {
                What::More(row) => {
                    let _ = writeln!(text, "map-more {} {r}{focus}", if *row == Row::Computers { "computer" } else { "phone" });
                }
                What::Device(id) => {
                    let Some(device) = self.picture.device(id) else { continue };
                    let chosen = if matches!(&self.chosen, Some(Chosen::Device(one)) if one == id) { " chosen" } else { "" };
                    let says = laid.stands.iter().find(|stands| stands.id == *id).map_or("", |stands| stands.words.as_str());
                    let _ = writeln!(text, "map-device {} {r} {}{chosen}{focus} | {} | {says}", seam(id), device.kind.word(), device.name);
                }
            }
        }
        for (id, r, badge) in &laid.badges {
            let word = match badge {
                Badge::Ticked => "ticked",
                Badge::Firm => "firm",
                Badge::Free => "free",
            };
            let _ = writeln!(text, "map-badge {} {r} {word}", seam(id));
        }
        for wire in &laid.stage.wires {
            let word = match wire.how {
                How::Making => "making",
                How::Asked(_) => "asked",
                How::InUse => "used",
                How::Idle => "idle",
            };
            let chosen = if matches!(&self.chosen, Some(Chosen::Line(one)) if *one == wire.ends) { " chosen" } else { "" };
            // A point of it that is nobody else's: not far from its port, or
            // on the short line of one that shares its way. Those that hang
            // between the rows have none.
            let at = match (self.alone(wire), &laid.stage.over) {
                (true, _) => wire.way.parts().first().map(|part| part.at(0.12)),
                (false, Some(over)) if wire.ends[0] == Id::Here => over.at(&wire.ends[1]),
                _ => None,
            };
            let at = at.map_or("- -".to_owned(), |(x, y)| format!("{:.0} {:.0}", x + f64::from(laid.area.x), y + f64::from(laid.area.y)));
            let _ = writeln!(text, "map-line {} {} {at} {word}{chosen}{}", seam(&wire.ends[0]), seam(&wire.ends[1]), if self.alone(wire) { "" } else { " shared" });
        }
        if let Some(under) = &laid.stage.under {
            for (id, (x, y)) in self.picture.devices.iter().filter_map(|device| Some((&device.id, under.at(&device.id)?))) {
                let _ = writeln!(text, "map-stem {} {:.0} {:.0}", seam(id), x + f64::from(laid.area.x), y + f64::from(laid.area.y));
            }
        }
        let how = if laid.wrong { " wrong" } else { "" };
        let _ = writeln!(text, "map-bar {}{how}{} | {}", laid.bar, if laid.boxed { "" } else { " quiet" }, laid.says.iter().map(|(_, words)| words.as_str()).collect::<Vec<_>>().join(" "));
        if let (Some(r), Some((_, field))) = (laid.field, &self.naming) {
            let _ = writeln!(text, "map-field {r}{} {} text {}", if keys == Keys::Map { " focus" } else { "" }, field.describe(), visible(&field.value));
        }
        for (n, (r, offer)) in laid.offers.iter().enumerate() {
            let _ = writeln!(text, "map-button {n} {r}{}{} | {}", if offer.kind == Kind::Main { " main" } else { "" }, if keys == Keys::Button(n) { " focus" } else { "" }, offer.words);
        }
        text
    }
}

/// Where the keys are, as far as the map is asked: elsewhere, on one of its
/// devices or in the field of its bar, or on a button of that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keys {
    Elsewhere,
    Map,
    Button(usize),
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: Rect = Rect { x: 40, y: 100, width: 1816, height: 0 };
    const COLUMN: Rect = Rect { x: 228, y: 0, width: 1440, height: 0 };

    fn phone(n: usize) -> Id {
        Id::Phone(format!("{:032x}", 0xa000 + n))
    }

    fn computer(name: &str) -> Id {
        Id::Computer(name.into())
    }

    fn map(word: &str) -> Map {
        let mut map = Map::open(None);
        map.take(made_up::named(word).unwrap());
        map
    }

    fn laid(map: &Map) -> Laid {
        map.lay_out(PAGE, COLUMN, false, &[], 2.)
    }

    fn middle_of(r: Rect) -> Point {
        (f64::from(r.x) + f64::from(r.width) / 2., f64::from(r.y) + f64::from(r.height) / 2.)
    }

    fn tile(map: &Map, id: &Id) -> Point {
        let laid = laid(map);
        middle_of(on(laid.area, laid.stage.device(id).unwrap()))
    }

    fn badge(map: &Map, id: &Id) -> Point {
        middle_of(laid(map).badges.iter().find(|(one, ..)| one == id).unwrap().1)
    }

    fn mouse(map: &mut Map, kind: MouseKind, (x, y): Point) -> Option<Act> {
        let laid = laid(map);
        map.mouse(&Mouse { kind, button: 0, x, y, modifiers: 0, clicks: 1 }, &laid)
    }

    fn press(map: &mut Map, at: Point) -> Option<Act> {
        let _ = mouse(map, MouseKind::Down, at);
        mouse(map, MouseKind::Up, at)
    }

    fn says(map: &Map) -> String {
        laid(map).says.into_iter().map(|(_, words)| words).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn a_plus_connects_wherever_its_device_is_pressed_and_a_tick_alone_takes_back() {
        let mut map = map("half");
        let (iphone, pc, studio) = (phone(0), computer("pc"), computer("studio"));
        let at = tile(&map, &iphone);
        assert_eq!(press(&mut map, at), None);
        assert_eq!((map.badge(&pc), map.badge(&studio), map.badge(&Id::Here)), (Some(Badge::Free), Some(Badge::Ticked), Some(Badge::Firm)));
        let at = tile(&map, &pc);
        assert_eq!(press(&mut map, at), Some(Act::Change(Change::Connect(iphone.clone(), pc.clone()))));
        // It is there at once, and is now a tick.
        assert_eq!(map.badge(&pc), Some(Badge::Ticked));
        // A press on one that is connected shows that one, and cuts nothing.
        let at = tile(&map, &studio);
        assert_eq!(press(&mut map, at), None);
        assert_eq!(map.chosen, Some(Chosen::Device(studio.clone())));
        assert!(map.picture.line(&iphone, &studio).is_some());
        // Its tick does.
        map.choose(iphone.clone());
        let at = badge(&map, &studio);
        assert_eq!(press(&mut map, at), Some(Act::Change(Change::Disconnect(iphone.clone(), studio.clone()))));
        assert!(map.picture.line(&iphone, &studio).is_none());
    }

    #[test]
    fn the_tick_between_a_phone_and_this_computer_says_why_it_stays() {
        let mut map = map("all");
        map.choose(phone(0));
        let at = badge(&map, &Id::Here);
        assert_eq!(press(&mut map, at), None);
        assert!(map.picture.line(&phone(0), &Id::Here).is_some());
        assert!(says(&map).contains("Remove… takes both away"), "{}", says(&map));
        map.choose(Id::Here);
        let at = badge(&map, &phone(1));
        assert_eq!(press(&mut map, at), None);
        assert!(map.picture.line(&phone(1), &Id::Here).is_some());
    }

    #[test]
    fn a_line_drawn_to_one_that_takes_it_connects_and_one_let_go_in_the_air_does_nothing() {
        let mut map = map("half");
        let (iphone, pc) = (phone(0), computer("pc"));
        let (from, to) = (tile(&map, &iphone), tile(&map, &pc));
        let half = ((from.0 + to.0) / 2., (from.1 + to.1) / 2.);
        let _ = mouse(&mut map, MouseKind::Down, from);
        let _ = mouse(&mut map, MouseKind::Dragged, half);
        assert!(map.live(&laid(&map)).is_some() && map.would().is_none());
        // The one it starts from is chosen: the others show whether they
        // would take it, and there is nothing else to press.
        let shown = laid(&map);
        assert_eq!(map.chosen, Some(Chosen::Device(iphone.clone())));
        assert!(shown.badges.iter().any(|(id, _, badge)| *id == pc && *badge == Badge::Free) && shown.offers.is_empty(), "{:?}", shown.badges);
        assert_eq!(mouse(&mut map, MouseKind::Up, half), None);
        assert!(map.picture.line(&iphone, &pc).is_none() && !laid(&map).offers.is_empty());

        let _ = mouse(&mut map, MouseKind::Down, from);
        // Near its tile is enough.
        let near = (to.0, to.1 + 100.);
        let _ = mouse(&mut map, MouseKind::Dragged, near);
        assert_eq!(says(&map), "Connect iPhone 17 Pro with pc.");
        assert_eq!(mouse(&mut map, MouseKind::Up, near), Some(Act::Change(Change::Connect(iphone.clone(), pc.clone()))));
        assert!(map.picture.line(&iphone, &pc).is_some());
        // A press that trembled is a press.
        map.chosen = None;
        let at = tile(&map, &iphone);
        let _ = mouse(&mut map, MouseKind::Down, at);
        let _ = mouse(&mut map, MouseKind::Dragged, (at.0 + 3., at.1));
        assert_eq!(mouse(&mut map, MouseKind::Up, (at.0 + 3., at.1)), None);
        assert_eq!(map.chosen, Some(Chosen::Device(iphone)));
    }

    #[test]
    fn this_computer_and_another_go_the_way_their_row_does() {
        let mut map = map("off");
        let mini = computer("mac-mini");
        map.choose(Id::Here);
        let at = tile(&map, &mini);
        assert_eq!(press(&mut map, at), Some(Act::Computer("mac-mini".into(), Choice::Connect)));
        assert_eq!(map.picture.line(&Id::Here, &mini).unwrap().how, How::Making);
        let at = badge(&map, &computer("studio"));
        assert_eq!(press(&mut map, at), Some(Act::Computer("studio".into(), Choice::Disconnect)));
    }

    #[test]
    fn escape_lets_go_of_one_thing_after_the_other() {
        let mut map = map("half");
        let (from, to) = (tile(&map, &phone(0)), tile(&map, &computer("pc")));
        map.choose(phone(0));
        let _ = mouse(&mut map, MouseKind::Down, from);
        let _ = mouse(&mut map, MouseKind::Dragged, to);
        assert!(map.back() && map.drawing().is_none() && map.chosen.is_some());
        map.name(phone(0));
        map.told = Some(("It did not answer.".into(), true));
        assert!(map.back() && !map.typing() && map.told.is_some());
        assert!(map.back() && map.told.is_none() && map.chosen.is_some());
        assert!(map.back() && map.chosen.is_none());
        assert!(!map.back());
    }

    #[test]
    fn a_change_is_shown_until_the_network_has_it_or_it_is_refused() {
        let (iphone, pc) = (phone(0), computer("pc"));
        let mut map = map("half");
        let before = made_up::named("half").unwrap();
        map.choose(iphone.clone());
        let at = tile(&map, &pc);
        let _ = press(&mut map, at);
        // A look that was on its way does not have it yet.
        map.take(before.clone());
        assert!(map.picture.line(&iphone, &pc).is_some());
        let mut after = before.clone();
        made(&mut after, &Change::Connect(iphone.clone(), pc.clone()));
        map.take(after);
        assert!(map.hopes.is_empty() && map.picture.line(&iphone, &pc).is_some());

        let at = badge(&map, &pc);
        let _ = press(&mut map, at);
        assert!(map.picture.line(&iphone, &pc).is_none());
        map.refused("studio did not answer.".into());
        let mut back = before.clone();
        made(&mut back, &Change::Connect(iphone.clone(), pc.clone()));
        map.take(back);
        assert!(map.picture.line(&iphone, &pc).is_some(), "what was refused is not shown as done");
        assert!(laid(&map).wrong && says(&map) == "studio did not answer.");
    }

    #[test]
    fn one_that_was_chosen_and_is_removed_elsewhere_is_said_to_be_gone() {
        let mut map = map("4+2");
        map.choose(phone(1));
        map.name(phone(1));
        let mut fewer = made_up::named("4+2").unwrap();
        made(&mut fewer, &Change::Remove(phone(1)));
        map.take(fewer);
        assert!(map.chosen.is_none() && !map.typing());
        assert_eq!(says(&map), "iPad Air is no longer connected.");
        assert!(!laid(&map).wrong);
    }

    /// Without anything chosen: what the bar says, and what it offers.
    fn at_rest(map: &Map) -> (String, Vec<&'static str>) {
        (says(map), laid(map).offers.iter().map(|(_, offer)| offer.words).collect())
    }

    #[test]
    fn all_computers_are_offered_only_until_somebody_said_what_a_phone_is_to_have() {
        // Two phones from before there was anything to say about them.
        let mut map = map("undecided");
        assert_eq!(at_rest(&map), ("iPhone 17 Pro and iPad Air do not have all 4 computers.".into(), vec!["Connect All"]));
        // One of them gets a single computer: that is what it is to have.
        map.choose(phone(1));
        let at = badge(&map, &computer("pc"));
        let _ = press(&mut map, at);
        map.chosen = None;
        assert_eq!(at_rest(&map), ("iPhone 17 Pro has 1 of 4 computers.".into(), vec!["Connect All"]));
        // The press is for the other one alone.
        let at = middle_of(laid(&map).offers[0].0);
        assert_eq!(press(&mut map, at), Some(Act::Changes(vec![Change::All(phone(0), true)])));
        assert_eq!(at_rest(&map), ("iPad Air has 2 of 4 computers.".into(), vec![]));
        // The phone itself has the button, by the same name.
        map.choose(phone(1));
        assert_eq!(at_rest(&map).1, ["Remove…", "Rename…", "Connect All"]);
        let mut told = map.picture.clone();
        told.lines.retain(|line| !line.ends.contains(&computer("pc")) || line.ends[0] != phone(0));
        made(&mut told, &Change::All(phone(1), true));
        (map.chosen, map.hopes) = (None, Vec::new());
        map.take(told);
        assert_eq!(at_rest(&map), ("iPhone 17 Pro has 3 of 4 computers.".into(), vec![]));
    }

    #[test]
    fn a_phone_whose_access_ended_says_so_and_is_connected_again_from_there() {
        let mut map = map("shut");
        assert_eq!(at_rest(&map), ("MacBook Pro does not let iPad Air in any more. Connect it again.".into(), vec![]));
        let stands = |map: &Map, id: &Id| laid(map).stands.iter().find(|stands| stands.id == *id).map(|stands| (stands.words.clone(), stands.wrong));
        assert_eq!(stands(&map, &phone(1)), Some(("Access ended".into(), true)));
        // What it has is still its own; there is nothing to give it now.
        map.choose(phone(1));
        assert_eq!(at_rest(&map).1, ["Remove…", "Rename…", "Connect Again…"]);
        assert!(laid(&map).badges.iter().all(|(.., badge)| *badge != Badge::Free) && laid(&map).badges.len() == 3);
        let at = middle_of(laid(&map).offers[2].0);
        assert_eq!(press(&mut map, at), Some(Act::ConnectPhone));

        // One that cannot be read can only be taken away.
        let mut map = self::map("garbled");
        assert_eq!(at_rest(&map), ("What this Mac knows of one of its phones could not be read.".into(), vec![]));
        assert!(laid(&map).wrong);
        let garbled = map.picture.phones().find(|phone| phone.garbled()).unwrap().id.clone();
        assert_eq!(stands(&map, &garbled), Some(("Not known".into(), true)));
        map.choose(garbled);
        assert_eq!(at_rest(&map).1, ["Remove…"]);
        // Where it is all of them, their list alone says it.
        let map = self::map("unread");
        assert_eq!(at_rest(&map), (String::new(), vec![]));
        assert!(!laid(&map).wrong && laid(&map).says.is_empty());
    }

    #[test]
    fn a_phone_that_says_who_it_is_stays_the_one_that_is_chosen_named_and_awaited() {
        let mut map = map("4+2");
        let own = Id::Phone("8f1c02d47ab95e3360cc1f2a9b7e54d1".into());
        let mut later = map.picture.clone();
        for device in later.devices.iter_mut().filter(|device| device.id == phone(1)) {
            (device.id, device.former) = (own.clone(), Some(phone(1)));
        }
        later.lines.iter_mut().flat_map(|line| &mut line.ends).filter(|id| **id == phone(1)).for_each(|id| id.clone_from(&own));
        let shown = laid(&map);
        map.tend(&shown, true, &crate::app::theme::DARK);
        map.name(phone(1));
        map.hope(Change::Disconnect(phone(1), computer("pc")));
        map.take(later.clone());
        assert_eq!((&map.chosen, map.naming.as_ref().map(|(id, _)| id), &map.at), (&Some(Chosen::Device(own.clone())), Some(&own), &Some(What::Device(own.clone()))));
        assert!(map.told.is_none() && map.picture.line(&own, &computer("pc")).is_none(), "what was wanted of it still is");
        // Nothing fades: its tile and its lines are the ones that stand there.
        assert!(map.motion.devices().iter().all(|id| **id != phone(1)));
        // The card that connected it may still have the other one.
        map.choose(Id::Here);
        map.choose(phone(1));
        assert_eq!(map.chosen, Some(Chosen::Device(own)));
    }

    #[test]
    fn a_phone_that_was_connected_is_chosen_once_it_is_here() {
        let mut map = map("2+1");
        let before = map.picture().clone();
        map.choose(phone(1));
        assert_eq!(map.chosen, None, "it is not here yet");
        map.take(made_up::named("4+2").unwrap());
        assert_eq!(map.chosen, Some(Chosen::Device(phone(1))));
        // Whoever presses something else meanwhile keeps that.
        let mut map = self::map("2+1");
        map.choose(phone(1));
        let at = tile(&map, &Id::Here);
        let _ = press(&mut map, at);
        map.take(made_up::named("4+2").unwrap());
        assert_eq!(map.chosen, Some(Chosen::Device(Id::Here)));
        map.take(before);
        assert_eq!(map.chosen, Some(Chosen::Device(Id::Here)));
    }

    #[test]
    fn no_press_that_was_meant_for_something_else_answers_an_agent() {
        let seen = |map: &mut Map| {
            let laid = laid(map);
            map.tend(&laid, true, &crate::app::theme::DARK);
        };
        let main = |map: &Map| {
            let (r, offer) = laid(map).offers.pop().unwrap();
            (r, offer.words)
        };
        let stood = |map: &mut Map| {
            let since = &mut map.answers.as_mut().unwrap().1;
            *since = since.checked_sub(SETTLE).unwrap();
        };
        let mut map = map("asked");
        let (r, words) = main(&map);
        let at = middle_of(r);
        assert_eq!(words, "Allow");
        // Nobody has seen it yet, and then it has only just come.
        assert_eq!(press(&mut map, at), None);
        seen(&mut map);
        assert_eq!(press(&mut map, at), None);
        stood(&mut map);
        seen(&mut map);
        assert_eq!(press(&mut map, at), Some(Act::Change(Change::Answer(7, true))));

        // One that is held as the question comes to its place was meant for
        // what stood there, however long it is held.
        let mut map = self::map("undecided");
        seen(&mut map);
        let (r, words) = main(&map);
        let at = middle_of(r);
        assert_eq!((words, mouse(&mut map, MouseKind::Down, at)), (CONNECT_ALL, None));
        map.take(made_up::named("asked").unwrap());
        seen(&mut map);
        stood(&mut map);
        let (r, words) = main(&map);
        assert!(words == "Allow" && r.contains(at.0, at.1), "{words} {r:?} {at:?}");
        assert_eq!(mouse(&mut map, MouseKind::Up, at), None);
        assert_eq!(press(&mut map, at), Some(Act::Change(Change::Answer(7, true))));
    }

    #[test]
    fn the_bar_is_as_high_whatever_it_says_and_what_it_is_for_stays_at_its_end() {
        for word in ["alone", "first-phone", "no-phone", "4+2", "half", "missing", "undecided", "asked", "older", "shut", "garbled", "unread", "many"] {
            // At twice the scale: windows of 1140, 780, 480 and 320 points.
            for (width, column) in [(1816, 1440), (1096, 1000), (856, 760), (536, 440)] {
                let mut map = map(word);
                let ids: Vec<Id> = map.picture.devices.iter().map(|device| device.id.clone()).collect();
                let wires: Vec<[Id; 2]> = map.picture.lines.iter().map(|line| line.ends.clone()).collect();
                let chosen = std::iter::once(None).chain(ids.into_iter().map(|id| Some(Chosen::Device(id)))).chain(wires.into_iter().map(|ends| Some(Chosen::Line(ends))));
                let (mut heights, mut ends) = (Vec::new(), Vec::new());
                for chosen in chosen {
                    map.chosen = chosen.clone();
                    let page = Rect { x: 40, y: 100, width, height: 0 };
                    let column = Rect { x: 40 + (width - column) / 2, y: 0, width: column, height: 0 };
                    let laid = map.lay_out(page, column, false, &[], 2.);
                    heights.push((laid.area.height, laid.bar.height));
                    if let Some((r, _)) = laid.offers.last() {
                        ends.push(r.x + r.width);
                    }
                    let first = laid.offers.first().map_or(i32::MAX, |(r, _)| r.x);
                    let one_row = laid.bar.height == (BAR * 2.) as i32;
                    for (r, words) in &laid.says {
                        assert!(!words.is_empty() && r.y >= laid.bar.y && r.y + r.height <= laid.bar.y + laid.bar.height, "{word} {width} {chosen:?}: {words:?} {r:?} in {:?}", laid.bar);
                        assert!(!one_row || r.x + r.width <= first, "{word} {width} {chosen:?}");
                    }
                    assert!(laid.offers.iter().all(|(r, _)| r.x >= laid.bar.x && r.y + r.height <= laid.bar.y + laid.bar.height), "{word} {width} {chosen:?}: {:?}", laid.offers);
                    assert_eq!(laid.boxed, !laid.offers.is_empty(), "a box is there for what is to be pressed in it");
                }
                heights.dedup();
                ends.dedup();
                assert!(heights.len() == 1 && ends.len() <= 1, "{word} {width}: {heights:?} {ends:?}");
            }
        }
    }

    fn strands(map: &Map) -> Vec<Strand> {
        map.strands(&laid(map), &crate::app::theme::DARK)
    }

    /// The lines between two that are shown by themselves.
    fn own(map: &Map) -> Vec<[Id; 2]> {
        strands(map).iter().filter_map(|strand| strand.key.ends().cloned()).collect()
    }

    #[test]
    fn what_is_not_connected_shows_only_beside_the_one_that_is_chosen() {
        let loose = |map: &Map| strands(map).into_iter().filter_map(|strand| if let Known::Loose(ends) = strand.key { Some(ends) } else { None }).collect::<Vec<_>>();
        let mut map = map("half");
        assert_eq!(loose(&map), Vec::<[Id; 2]>::new());
        map.choose(phone(0));
        let pale = loose(&map);
        assert!(pale.len() == 2 && pale.iter().all(|ends| ends.contains(&phone(0))), "{pale:?}");
        // A line to one that is away is there: whole, and grey.
        let mut map = Map::open(None);
        map.take(made_up::named("away").unwrap());
        assert!(strands(&map).iter().all(|strand| !strand.key.dashed()));
    }

    #[test]
    fn what_many_share_is_one_line_until_one_of_them_is_chosen() {
        let mut map = map("some");
        // The phone with some of the computers has lines of its own.
        assert!(own(&map).len() == 3 && own(&map).iter().all(|ends| ends[0] == phone(1)));
        let green = |map: &Map, of: &Id| strands(map).iter().any(|strand| matches!(&strand.key, Known::Shared(_, Part::Used(id), _) if id == of));
        assert!(green(&map, &phone(0)) && green(&map, &Id::Here) && !green(&map, &phone(2)));

        // One that hangs on the shared line has its own once it is chosen,
        // and is no part of the other meanwhile.
        map.choose(phone(0));
        assert_eq!(own(&map).iter().filter(|ends| ends[0] == phone(0)).count(), 9);
        assert!(!green(&map, &phone(0)));
        let stems = |map: &Map, of: &Id| strands(map).iter().any(|strand| matches!(&strand.key, Known::Shared(Row::Phones, _, Some(id)) if id == of));
        assert!(!stems(&map, &phone(0)) && stems(&map, &phone(2)));

        // Another computer: to each of its phones, and to this one.
        map.choose(computer("studio"));
        let to: Vec<Id> = own(&map).into_iter().filter(|ends| ends[1] == computer("studio")).map(|ends| ends[0].clone()).collect();
        assert_eq!(to, [Id::Here, phone(0), phone(1), phone(2)]);

        // This one: its phones each, while the line to the others comes
        // forward as a whole.
        map.choose(Id::Here);
        assert_eq!(own(&map).iter().filter(|ends| ends[1] == Id::Here).count(), 3);
        assert!(own(&map).iter().all(|ends| ends[0] != Id::Here) && green(&map, &Id::Here));
    }

    #[test]
    fn a_short_line_leads_to_its_device_and_one_over_the_computers_is_that_of_the_two() {
        let mut map = map("9+3");
        let at = |map: &Map, of: &dyn Fn(&Stage) -> Point| {
            let laid = laid(map);
            let (x, y) = of(&laid.stage);
            (x + f64::from(laid.area.x), y + f64::from(laid.area.y))
        };
        let stem = at(&map, &|stage| stage.under.as_ref().unwrap().at(&phone(2)).unwrap());
        assert_eq!(press(&mut map, stem), None);
        assert_eq!(map.chosen, Some(Chosen::Device(phone(2))));
        map.chosen = None;
        let over = at(&map, &|stage| stage.over.as_ref().unwrap().at(&computer("pc")).unwrap());
        assert_eq!(press(&mut map, over), None);
        assert_eq!(map.chosen, Some(Chosen::Line([Id::Here, computer("pc")])));
        assert!(own(&map) == [[Id::Here, computer("pc")]] && says(&map).contains("is connected with pc"), "{}", says(&map));
    }

    #[test]
    fn only_a_line_that_is_new_grows() {
        let theme = crate::app::theme::DARK;
        let mut map = map("9+3");
        let first = laid(&map);
        map.tend(&first, true, &theme);
        // Lines that were a part of another show themselves as a whole.
        map.choose(phone(0));
        let chosen = laid(&map);
        map.tend(&chosen, false, &theme);
        assert!(map.moves() && map.motion.at(Instant::now()).0.strands.iter().all(|strand| strand.grown == 1.));
        // What is new between two grows from the one that was pressed.
        let mut map = self::map("half");
        let first = laid(&map);
        map.tend(&first, true, &theme);
        map.choose(computer("pc"));
        let at = tile(&map, &phone(0));
        assert_eq!(press(&mut map, at), Some(Act::Change(Change::Connect(phone(0), computer("pc")))));
        let after = laid(&map);
        map.tend(&after, false, &theme);
        let shown = map.motion.at(Instant::now()).0;
        let line = shown.strands.iter().find(|strand| strand.key.ends().is_some_and(|ends| *ends == [phone(0), computer("pc")])).unwrap();
        assert!(line.grown < 1.);
        let (from, pc) = (line.way.parts()[0].from, after.stage.device(&computer("pc")).unwrap());
        assert!(from.1 < f64::from(pc.y + pc.height), "from the computer: {from:?}");
    }

    #[test]
    fn a_tile_says_what_its_row_begins_with() {
        use super::super::{Link, Step, Trouble};
        let map = map("4+2");
        let of = |link: Link| {
            let machine = Machine { name: "pc".into(), address: "dev@pc.local".into(), route: "dev@pc.local".into(), link, older: None, refused: None };
            let laid = map.lay_out(PAGE, COLUMN, false, &[machine], 2.);
            let stands = laid.stands.iter().find(|stands| stands.id == computer("pc")).unwrap();
            (stands.words.clone(), stands.dot, stands.wrong)
        };
        assert_eq!(of(Link::Online), ("Online".into(), Some(Dot::On), false));
        assert_eq!(of(Link::Connecting), ("Connecting…".into(), Some(Dot::Busy), false));
        assert_eq!(of(Link::Placing(Step::Sending(40))), ("Installing… 40 %".into(), Some(Dot::Busy), false));
        assert_eq!(of(Link::Retrying(None)), ("Retrying…".into(), Some(Dot::Busy), false));
        assert_eq!(of(Link::Offline), ("Not connected".into(), Some(Dot::Off), false));
        assert_eq!(of(Link::Failed(Trouble::said("It did not answer.".into()))), ("Not connected".into(), None, true));
        // A phone that is here has the word of a computer that is.
        let laid = laid(&map);
        assert_eq!(laid.stands.iter().find(|stands| stands.id == phone(0)).map(|stands| (stands.words.as_str(), stands.dot)), Some(("Online", Some(Dot::On))));
        assert_eq!(first("Waits for its turn", Style::Note, 70.), "Waits for…");
    }

    #[test]
    fn a_small_tile_has_the_whole_name_in_two_lines_and_the_whole_state() {
        use super::super::Link;
        let two = |name: &str| in_two(name, Style::Section, 82.);
        assert_eq!(two("studio"), ["studio"]);
        // In two as soon as one line has no room for it, where it parts best.
        for (name, parts) in [("iPhone 17 Pro", ["iPhone", "17 Pro"]), ("Galaxy Z Fold7", ["Galaxy", "Z Fold7"])] {
            let whole = Style::Section.wide(name);
            assert_eq!(in_two(name, Style::Section, whole), [name]);
            assert_eq!(in_two(name, Style::Section, whole - 1.), parts);
        }
        assert_eq!(two("build-server-02").concat(), "build-server-02");
        // One that not even two have room for, and one with nowhere to part.
        let long = two("The other MacBook Pro in the kitchen");
        assert!(long.len() == 2 && long[1].contains('…') && long[1].ends_with('n'), "{long:?}");
        let one = two("averylongnamewithoutaspace");
        assert!(one.len() == 1 && one[0].contains('…'), "{one:?}");

        let map = map("9+3");
        let machine = Machine { name: "pc".into(), address: "dev@pc.local".into(), route: "dev@pc.local".into(), link: Link::Offline, older: None, refused: None };
        let laid = map.lay_out(PAGE, COLUMN, false, &[machine], 2.);
        assert!(laid.stage.small && laid.two);
        assert_eq!(laid.stands.iter().find(|stands| stands.id == computer("pc")).map(|stands| stands.words.as_str()), Some("Not connected"));
        // A low window has the room for one line of it.
        assert!(!map.lay_out(PAGE, COLUMN, true, &[], 2.).two);
    }
}

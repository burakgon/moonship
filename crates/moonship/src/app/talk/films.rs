//! The films and sounds of a conversation, played where they stand (0.54):
//! those an answer names, a message was sent with or a turn recorded. The
//! picture of a film is there first, and nothing plays until it is pressed.
//! Of this computer the file itself is played; one of another comes from the
//! chat's program first, all of it, and is kept here for two days. A frame of
//! a film goes into the message as a picture, with the moment it is of. What
//! this window cannot play, the system's player opens.

use super::feed::{self, Body, Row};
use super::model::Item;
use super::stops::Spot;
use super::text;
use super::view::{Frame, Hit, Talk, Want, laid_of, text_left, text_top};
use crate::app::card::{Paint, tint};
use crate::app::glyphs::Style;
use crate::app::icons::Icon;
use crate::app::renderer::{self, Align, Mark};
use crate::app::sidebar::Rect;
use crate::app::theme::Theme;
use crate::chat::js::J;
use desktop::film::Now;
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// How large a film stands at most, and how wide at least; the line under it
/// and the bar over its foot; and the card of a sound.
const MOST: (f64, f64) = (480., 320.);
const LEAST: f64 = 200.;
const CAPTION: f64 = 24.;
const BAR: f64 = 32.;
const EDGE: f64 = 6.;
const CARD: (f64, f64) = (420., 56.);
/// Where the words of a sound begin, beside its button.
const BESIDE: f64 = 56.;
/// The room of a button, and of a time beside the track.
const BUTTON: f64 = 30.;
const TIME: f64 = 44.;
/// What is as wide has room for its times and for the button for a note.
const ROOMY: f64 = 260.;
/// The most pixels its pictures have each way: twice the points above.
const PIXELS: (usize, usize) = (960, 640);

/// How often what plays is looked at, and for how long after it was sent
/// elsewhere or opened.
const FRAME: Duration = Duration::from_millis(33);
const TICK: Duration = Duration::from_millis(200);
const SETTLES: Duration = Duration::from_millis(1500);
/// How long apart it is sent elsewhere while its track is held.
const APART: Duration = Duration::from_millis(80);

/// How much of a file is asked for at once, how many such stretches at a time,
/// the largest that is brought, and how long one is kept.
const PART: u64 = 384 << 10;
const AT_ONCE: usize = 3;
const LARGEST: u64 = 1 << 30;
const KEPT: Duration = Duration::from_secs(2 * 86_400);
/// How many pictures of films are asked for at once.
const STILLS: usize = 2;
/// How many frames go with one message.
const NOTES: usize = 8;
/// How far an arrow goes, in seconds.
const STEP: f64 = 5.;

/// A film or a sound of an item, as the chat's program tells of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Film {
    /// The item it is of, and its number there.
    pub id: String,
    pub n: usize,
    pub name: String,
    /// Where it is on the chat's computer.
    pub path: String,
    pub kind: String,
    pub sound: bool,
    pub bytes: u64,
    /// How long it is, in seconds, and how large its pictures are: 0 where
    /// that is not known.
    pub long: f64,
    pub wide: f64,
    pub high: f64,
    /// How the words of an answer write it.
    pub(super) written: Option<String>,
}

/// The films and sounds of an item: of a finished turn what its steps
/// recorded.
pub fn of(item: &Item) -> Vec<Film> {
    let own = item.j.arr("media");
    let all = if own.is_empty() { item.j.get("ran").map_or(&[][..], |ran| ran.arr("media")) } else { own };
    let one = |one: &J| {
        let number = |key: &str| one.num(key).filter(|value| *value > 0.).unwrap_or(0.);
        let path = one.str("file").unwrap_or_default().to_owned();
        let name = one.str("name").filter(|name| !name.is_empty()).unwrap_or_else(|| path.rsplit('/').next().unwrap_or_default());
        Film {
            id: item.id.clone(),
            n: number("n") as usize,
            name: text::as_is(name),
            kind: one.str("type").unwrap_or_default().to_owned(),
            sound: one.str("play") == Some("sound"),
            bytes: number("bytes") as u64,
            long: number("ms") / 1000.,
            wide: number("w"),
            high: number("h"),
            written: one.str("as").map(str::to_owned),
            path,
        }
    };
    all.iter().map(one).collect()
}

/// `1:23`, and `1:02:03` of what is longer than an hour.
pub fn clock(seconds: f64) -> String {
    let all = seconds.max(0.) as u64;
    let (hours, minutes, seconds) = (all / 3600, all / 60 % 60, all % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

impl Film {
    /// How large it stands where there is so much room: a film with the line
    /// under it.
    pub fn size(&self, room: f64) -> (f64, f64) {
        if self.sound {
            return (room.min(CARD.0), CARD.1);
        }
        let known = self.wide >= 1. && self.high >= 1.;
        let (wide, high) = if known { (self.wide, self.high) } else { (16., 9.) };
        // No larger than it is, but where its buttons would find no room.
        let least = if known { (LEAST / wide).max(1.) } else { f64::INFINITY };
        let by = (MOST.0.min(room) / wide).min(MOST.1 / high).min(least);
        ((wide * by).round().max(LEAST).min(room), (high * by).round().max(80.) + CAPTION)
    }

    /// Where its picture lies in such a room: all of it, or in the middle.
    fn picture(&self, (wide, high): (f64, f64)) -> [f64; 4] {
        let high = high - CAPTION;
        if self.wide < 1. || self.high < 1. {
            return [0., 0., wide, high];
        }
        let by = (wide / self.wide).min(high / self.high);
        let (w, h) = ((self.wide * by).round().min(wide), (self.high * by).round().min(high));
        // What a rounding leaves over is no border.
        let (w, h) = (if wide - w < 2. { wide } else { w }, if high - h < 2. { high } else { h });
        [((wide - w) / 2.).round(), ((high - h) / 2.).round(), w, h]
    }

    /// How long it is and how large, as far as that is known.
    fn about(&self) -> String {
        let long = (self.long > 0.).then(|| clock(self.long.round()));
        let size = (self.bytes > 0).then(|| crate::app::attached::bytes(self.bytes));
        long.into_iter().chain(size).collect::<Vec<_>>().join(" · ")
    }

    /// What is said of it: its name, how long it is and how large.
    pub(super) fn words(&self) -> String {
        let about = self.about();
        if about.is_empty() { self.name.clone() } else { format!("{} · {about}", self.name) }
    }

    pub(super) fn is(&self, id: &str, n: usize) -> bool {
        self.id == id && self.n == n
    }
}

/// What a press on it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// Plays it, or has it stand.
    Play,
    /// Goes to a moment of it.
    Track,
    Mute,
    /// The frame that is seen goes into the message.
    Note,
    /// The system's player opens it.
    Open,
}

/// Where its parts are in the room it has, those that lie over others first:
/// of one that is not `open` here it is its button and the one that opens it
/// elsewhere.
fn parts(film: &Film, (wide, high): (f64, f64), open: bool) -> Vec<(Part, [f64; 4])> {
    let mut all = Vec::with_capacity(5);
    if film.sound {
        let top = (high - BUTTON) / 2.;
        all.push((Part::Open, [wide - BUTTON - 8., top, BUTTON, BUTTON]));
        if open {
            let mute = wide - 2. * BUTTON - 8.;
            all.push((Part::Mute, [mute, top, BUTTON, BUTTON]));
            all.push((Part::Track, [BESIDE, high - 26., (mute - 12. - BESIDE).max(20.), 18.]));
        }
        all.push((Part::Play, [0., 0., wide, high]));
        return all;
    }
    let foot = high - CAPTION;
    all.push((Part::Open, [wide - CAPTION, foot + 2., CAPTION, CAPTION - 2.]));
    if open {
        let (top, roomy) = (foot - BAR - EDGE, wide >= ROOMY);
        let mute = wide - EDGE - 2. - BUTTON;
        all.push((Part::Mute, [mute, top, BUTTON, BAR]));
        if roomy {
            all.push((Part::Note, [mute - BUTTON, top, BUTTON, BAR]));
        }
        let beside = if roomy { TIME } else { 6. };
        let (from, to) = (EDGE + 2. + BUTTON + beside, if roomy { mute - BUTTON } else { mute } - beside);
        all.push((Part::Track, [from, top, (to - from).max(20.), BAR]));
    }
    all.push((Part::Play, [0., 0., wide, foot]));
    all
}

fn on([left, top, wide, high]: [f64; 4], (x, y): (f64, f64)) -> bool {
    (left..=left + wide).contains(&x) && (top..=top + high).contains(&y)
}

/// What a press does at a point of the room it has, while it is not open.
pub(super) fn at(film: &Film, size: (f64, f64), point: (f64, f64)) -> Option<Hit> {
    parts(film, size, false).into_iter().find(|(_, place)| on(*place, point)).map(|(part, _)| Hit::Film(film.id.clone(), film.n, part))
}

/// What of one can be pressed while it is not open, and how that is called.
pub(super) fn stops(film: &Film, size: (f64, f64)) -> Vec<([f64; 4], String)> {
    let called = |part: Part| if part == Part::Open { "Open in Player".to_owned() } else { format!("Play {}", film.name) };
    parts(film, size, false).into_iter().map(|(part, place)| (place, called(part))).collect()
}

/// The films and sounds that a row shows, each with its room there: the row
/// itself, or those that stand among the words of an answer.
pub(super) fn in_row(row: &Row) -> Vec<(&Film, [f64; 4])> {
    if let Body::Film(film) = &row.body {
        return vec![(&**film, [0., 0., row.width, row.height])];
    }
    let Some(laid) = laid_of(row).filter(|laid| !laid.shown.is_empty()) else { return Vec::new() };
    let (left, top) = (text_left(row), text_top(row));
    let there = laid.shown.iter().filter_map(|one| Some((&**one.film.as_ref()?, [left + one.chip.x, top + one.chip.y, one.chip.width, one.chip.height])));
    // Of an answer that is folded, those that are seen whole.
    there.filter(|(_, [_, y, _, high])| y + high <= row.height + 0.5).collect()
}

/// The picture of a film that the chat's program makes.
#[derive(Debug, Clone, PartialEq)]
enum Still {
    Comes,
    /// It is this file here.
    Here(String),
    /// There is none.
    Not,
}

/// What a film is brought for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum For {
    Play,
    Open,
}

/// A file on its way from another computer.
#[derive(Debug)]
struct Coming {
    to: For,
    /// What it is known by there, and how large it is, once that was told.
    stamp: String,
    bytes: u64,
    got: u64,
    /// Where the stretches begin that are asked for, and where the next one.
    asked: BTreeSet<u64>,
    next: u64,
    file: Option<(std::fs::File, PathBuf, PathBuf)>,
}

#[derive(Debug)]
enum Is {
    Coming(Coming),
    Plays(desktop::film::Film),
    /// It cannot be played here, and why.
    Not(String),
}

/// A picture of it as the window has it.
#[derive(Debug)]
struct Picture {
    key: u64,
    width: usize,
    height: usize,
    /// As it is, for a note on it.
    pixels: Vec<u8>,
}

/// The film or the sound that is open: one at a time in a chat.
#[derive(Debug)]
struct Open {
    film: Film,
    is: Is,
    now: Now,
    muted: bool,
    picture: Option<Picture>,
    /// How wide it was drawn last, in points.
    wide: f64,
    /// Until when it is looked at though it stands.
    until: Instant,
}

/// The track of what is open, held by the pointer: from which pixel on, how
/// wide, and when it was sent elsewhere last.
#[derive(Debug)]
struct Held {
    from: f64,
    wide: f64,
    sent: Instant,
    to: f64,
}

#[derive(Debug)]
pub struct Films {
    /// Which of all chats' these are: what begins to play has the others stand.
    own: u64,
    open: Option<Open>,
    stills: HashMap<(String, usize), Still>,
    wanted: Vec<(String, usize)>,
    held: Option<Held>,
    /// A frame for the message, and the words with it, of a chat that has no
    /// field of its own.
    noted: Option<(String, String)>,
}

/// Whose film plays now.
static PLAYS: AtomicU64 = AtomicU64::new(0);

fn next_number() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Default for Films {
    fn default() -> Self {
        Films { own: next_number(), open: None, stills: HashMap::new(), wanted: Vec::new(), held: None, noted: None }
    }
}

impl Drop for Films {
    fn drop(&mut self) {
        self.closes();
    }
}

impl Open {
    /// Sends it to a moment.
    fn seek(&mut self, to: f64) {
        if let Is::Plays(player) = &self.is {
            let to = if self.now.long > 0. { crate::between(to, 0., self.now.long) } else { to.max(0.) };
            player.seek(to);
            (self.now.at, self.now.ended, self.until) = (to, false, Instant::now() + SETTLES);
        }
    }

    fn plays(&mut self, plays: bool) {
        if plays && self.now.ended {
            self.seek(0.);
        }
        if let Is::Plays(player) = &self.is {
            player.play(plays);
            (self.now.plays, self.until) = (plays, Instant::now() + SETTLES);
        }
    }

    /// Takes in how it is now; whether that is to be drawn, and when to look
    /// again.
    fn goes_on(&mut self) -> (bool, Option<Duration>) {
        let Is::Plays(player) = &self.is else { return (false, None) };
        let now = player.now();
        if let Some(why) = now.failed {
            let first = why.lines().next().unwrap_or_default().trim();
            self.is = Is::Not(if first.is_empty() { "It cannot be played here.".to_owned() } else { first.to_owned() });
            return (true, None);
        }
        let mut new = now != self.now && (!self.film.sound || (now.at * 5.) as i64 != (self.now.at * 5.) as i64 || (now.plays, now.ended, now.ready) != (self.now.plays, self.now.ended, self.now.ready));
        if let Some(picture) = player.picture() {
            let (width, height, pixels) = super::pictures::upright(picture.width, picture.height, picture.pixels, player.lies());
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            ("film", next_number()).hash(&mut hasher);
            let key = hasher.finish();
            let mut shown = pixels.clone();
            // Its corners are round where it fills its room.
            let [_, _, wide, _] = self.film.picture(self.film.size(self.wide));
            if wide >= self.film.size(self.wide).0 {
                super::pictures::round(&mut shown, width, height, feed::THUMB_RADIUS * width as f64 / wide.max(1.));
            }
            renderer::give_picture(key, width, height, shown);
            if let Some(last) = self.picture.replace(Picture { key, width, height, pixels }) {
                renderer::forget_pictures(&[last.key]);
            }
            new = true;
        }
        let looks = now.plays || !now.ready || Instant::now() < self.until;
        let again = looks.then_some(if self.film.sound || !now.ready { TICK / 2 } else { FRAME });
        self.now = now;
        (new, again)
    }
}

impl Films {
    fn closes(&mut self) {
        self.held = None;
        if let Some(open) = self.open.take() {
            if let Some(picture) = &open.picture {
                renderer::forget_pictures(&[picture.key]);
            }
            if let Is::Coming(Coming { file: Some((_, part, _)), .. }) = &open.is {
                let _ = std::fs::remove_file(part);
            }
        }
    }

    fn open_as(&self, film: &Film) -> Option<&Open> {
        self.open.as_ref().filter(|open| open.film.is(&film.id, film.n))
    }

    /// Whether its bar is there to be pressed.
    fn plays_here(&self, film: &Film) -> bool {
        self.open_as(film).is_some_and(|open| matches!(open.is, Is::Plays(_)))
    }

    /// What a press at a point of a row does, where a film or a sound is open
    /// there.
    pub(super) fn at(&self, row: &Row, x: f64, y: f64) -> Option<Hit> {
        self.open.as_ref()?;
        let (film, [left, top, wide, high]) = in_row(row).into_iter().find(|(film, place)| on(*place, (x, y)) && self.plays_here(film))?;
        let parts = parts(film, (wide, high), true);
        parts.into_iter().find(|(_, place)| on(*place, (x - left, y - top))).map(|(part, _)| Hit::Film(film.id.clone(), film.n, part))
    }

    /// What of a row the keyboard can go to, `all` being that where none is
    /// open: what is open there says what a press does now, and has more.
    pub(super) fn spots(&self, row: &Row, mut all: Vec<Spot>) -> Vec<Spot> {
        let Some(open) = &self.open else { return all };
        let Some((film, [left, top, wide, high])) = in_row(row).into_iter().find(|(film, _)| open.film.is(&film.id, film.n)) else { return all };
        for spot in &mut all {
            if spot.hit == Hit::Film(film.id.clone(), film.n, Part::Play) {
                spot.name = format!("{} {}", self.called(film, Part::Play), film.name);
            }
        }
        if !self.plays_here(film) {
            return all;
        }
        for (part, [x, y, w, h]) in parts(film, (wide, high), true).into_iter().filter(|(part, _)| matches!(part, Part::Mute | Part::Note)) {
            all.push(Spot { at: [left + x, top + y, w, h], hit: Hit::Film(film.id.clone(), film.n, part), name: self.called(film, part) });
        }
        super::stops::in_order(all, |spot| spot.at)
    }

    /// The chat's program began anew: what was asked of the last one is not
    /// answered. Of another conversation nothing stays.
    pub(super) fn renew(&mut self, other: bool) {
        self.stills.retain(|_, still| !other && *still != Still::Comes);
        if other {
            self.closes();
        } else if let Some(open) = self.open.take_if(|open| matches!(open.is, Is::Coming(_))) {
            let film = open.film.clone();
            self.open = Some(open);
            self.closes();
            self.open = Some(Open::of(film, Is::Not("It did not come whole. Play it again.".to_owned())));
        }
    }

    /// What a part of it is called now.
    fn called(&self, film: &Film, part: Part) -> String {
        let open = self.open_as(film);
        match part {
            Part::Play => match open.map(|open| (&open.is, open.now.plays)) {
                Some((Is::Coming(_), _)) => "Stop",
                Some((Is::Plays(_), true)) => "Pause",
                _ if !desktop::film::plays(&film.kind) => "Open in Player",
                _ => "Play",
            }
            .to_owned(),
            Part::Track => String::new(),
            Part::Mute => if open.is_some_and(|open| open.muted) { "Unmute" } else { "Mute" }.to_owned(),
            Part::Note => format!("Note at {}", clock(open.map_or(0., |open| open.now.at))),
            Part::Open => "Open in Player".to_owned(),
        }
    }

    /// The pictures of films to ask the chat's program for next.
    pub(super) fn next(&mut self) -> Vec<J> {
        let free = STILLS.saturating_sub(self.stills.values().filter(|still| **still == Still::Comes).count()).min(self.wanted.len());
        let next: Vec<_> = self.wanted.drain(..free).collect();
        self.wanted.clear();
        let asks = |(id, n): (String, usize)| {
            let request = J::obj().with("do", "media").with("id", id.as_str()).with("n", n).with("still", true);
            self.stills.insert((id, n), Still::Comes);
            request
        };
        next.into_iter().map(asks).collect()
    }

    /// Draws one where it stands: `lit` is the part under the pointer, and
    /// `want` gives the file at a path as a picture so large, or says whether
    /// it never comes.
    pub(super) fn paint(&mut self, film: &Film, at: Rect, p: &mut Paint<'_, '_>, t: &Theme, lit: Option<Part>, want: &mut dyn FnMut(&str, i32, i32) -> Result<u64, bool>) {
        let size = (f64::from(at.width) / p.scale, f64::from(at.height) / p.scale);
        if let Some(open) = self.open.as_mut().filter(|open| open.film.is(&film.id, film.n)) {
            open.wide = size.0;
        }
        if film.sound {
            return self.paint_sound(film, (at, size), p, t, lit);
        }
        let c = &t.chrome;
        let foot = at.height - p.px(CAPTION);
        let room = Rect { height: foot, ..at };
        let [x, y, w, h] = film.picture(size);
        let place = Rect { x: at.x + p.px(x), y: at.y + p.px(y), width: p.px(w), height: p.px(h) };
        let fills = w >= size.0 && h >= size.1 - CAPTION;
        let key = self.open_as(film).and_then(|open| open.picture.as_ref()).map(|picture| Ok(picture.key));
        let which = (film.id.clone(), film.n);
        let key = key.unwrap_or_else(|| match self.stills.get(&which) {
            Some(Still::Here(path)) => want(path, place.width, place.height),
            Some(Still::Not) => Err(true),
            Some(Still::Comes) => Err(false),
            None => {
                self.wanted.push(which);
                Err(false)
            }
        });
        if fills && key.is_ok() {
            feed::edge(p, room, c.label);
        } else {
            p.fill(room, feed::THUMB_RADIUS, if key.is_ok() { [0, 0, 0, 0xff] } else { tint(c.label, 0x0f) });
        }
        if let Ok(key) = key {
            p.marks.push(Mark::Picture { key, x: place.x, y: place.y, width: place.width as u16, height: place.height as u16 });
        }
        let open = self.open_as(film);
        const WHITE: [u8; 3] = [0xff; 3];
        let plays = open.is_some_and(|open| matches!(open.is, Is::Plays(_)));
        if !plays {
            // Its button in the middle, and how long it is.
            let side = p.px(48.);
            let button = Rect { x: room.x + (room.width - side) / 2, y: room.y + (room.height - side) / 2, width: side, height: side };
            p.fill(button, 24., [0, 0, 0, if lit == Some(Part::Play) { 0xc0 } else { 0x99 }]);
            match open.map(|open| &open.is) {
                Some(Is::Coming(coming)) if lit != Some(Part::Play) && coming.bytes > 0 => p.text(button, &format!("{} %", coming.got * 100 / coming.bytes), Style::Note, Align::Center, WHITE),
                Some(Is::Coming(_)) => p.sized(button, Icon::Close, 18., WHITE),
                _ => p.sized(button, Icon::Play, 20., WHITE),
            }
            if film.long > 0. {
                let long = clock(film.long.round());
                let wide = p.px(text::wide(Style::Figure, &long) + 14.);
                let r = Rect { x: room.x + room.width - wide - p.px(EDGE), y: room.y + room.height - p.px(EDGE + 20.), width: wide, height: p.px(20.) };
                p.fill(r, 6., [0, 0, 0, 0x99]);
                p.text(r, &long, Style::Figure, Align::Center, WHITE);
            }
        } else if let Some(open) = open.filter(|open| !open.now.plays || lit.is_some() || self.held.is_some()) {
            // While it plays and nobody points at it, nothing lies over it.
            let r = |[x, y, w, h]: [f64; 4], p: &Paint<'_, '_>| Rect { x: at.x + p.px(x), y: at.y + p.px(y), width: p.px(w), height: p.px(h) };
            let top = size.1 - CAPTION - BAR - EDGE;
            let bar = r([EDGE, top, size.0 - 2. * EDGE, BAR], p);
            p.fill(bar, 10., [0, 0, 0, 0x99]);
            let play = r([EDGE + 2., top, BUTTON, BAR], p);
            p.sized(play, if open.now.plays { Icon::Pause } else { Icon::Play }, 15., WHITE);
            for (part, place) in parts(film, size, true) {
                let r = r(place, p);
                let icon = match part {
                    Part::Mute if open.muted => Icon::SpeakerOff,
                    Part::Mute => Icon::Speaker,
                    Part::Note => Icon::Pencil,
                    Part::Track => {
                        track(p, r, &open.now, WHITE, [0xff, 0xff, 0xff, 0x59]);
                        if size.0 >= ROOMY {
                            let wide = p.px(TIME);
                            p.text(Rect { x: r.x - wide, width: wide, ..r }, &clock(open.now.at), Style::Figure, Align::Center, WHITE);
                            p.text(Rect { x: r.x + r.width, width: wide, ..r }, &clock(open.long()), Style::Figure, Align::Center, WHITE);
                        }
                        continue;
                    }
                    _ => continue,
                };
                if lit == Some(part) {
                    p.fill(Rect { y: r.y + p.px(4.), height: r.height - p.px(8.), ..r }, 6., [0xff, 0xff, 0xff, 0x33]);
                }
                p.sized(r, icon, 15., WHITE);
            }
        }
        // The line under it: its name, and how long and how large it is, how
        // much of it came, or why it does not play.
        let line = Rect { y: at.y + foot + p.px(2.), height: p.px(CAPTION - 2.), ..at };
        let about = self.says(film);
        let out = p.px(CAPTION);
        let behind = if about.is_empty() { 0. } else { text::wide(Style::Note, &about) + 8. };
        let words = (size.0 - CAPTION - 4.).max(20.);
        let named = text::wide(Style::Note, &film.name).min((words - behind).max(words * 0.35));
        p.text(Rect { x: line.x + p.px(2.), width: p.px(named) + 2, ..line }, &film.name, Style::Note, Align::Start, c.label);
        p.text(Rect { x: line.x + p.px(2. + named + 8.), width: p.px((words - named - 8.).max(0.)), ..line }, &about, Style::Note, Align::Start, c.secondary);
        let button = Rect { x: line.x + line.width - out, width: out, ..line };
        if lit == Some(Part::Open) {
            p.fill(button, 6., tint(c.label, 0x10));
        }
        p.sized(button, Icon::OpenOut, 13., if lit == Some(Part::Open) { c.label } else { c.tertiary });
    }

    fn paint_sound(&self, film: &Film, (at, size): (Rect, (f64, f64)), p: &mut Paint<'_, '_>, t: &Theme, lit: Option<Part>) {
        let c = &t.chrome;
        p.fill(at, 12., tint(c.label, 0x0f));
        let open = self.open_as(film);
        let plays = open.is_some_and(|open| matches!(open.is, Is::Plays(_)));
        let r = |[x, y, w, h]: [f64; 4], p: &Paint<'_, '_>| Rect { x: at.x + p.px(x), y: at.y + p.px(y), width: p.px(w), height: p.px(h) };
        let button = r([10., (size.1 - 36.) / 2., 36., 36.], p);
        p.fill(button, 18., tint(c.label, if lit == Some(Part::Play) { 0x24 } else { 0x14 }));
        match open.map(|open| (&open.is, open.now.plays)) {
            Some((Is::Coming(_), _)) => p.sized(button, Icon::Close, 15., c.label),
            Some((Is::Plays(_), true)) => p.sized(button, Icon::Pause, 16., c.label),
            _ => p.sized(button, Icon::Play, 16., c.label),
        }
        let end = size.0 - BUTTON - 8. - if plays { BUTTON } else { 0. } - 12.;
        let times = open.filter(|_| plays).map(|open| format!("{} / {}", clock(open.now.at), clock(open.long())));
        let behind = times.as_deref().map_or(0., |times| text::wide(Style::Figure, times) + 10.);
        p.text(r([BESIDE, 8., (end - BESIDE - behind).max(20.), 20.], p), &film.name, Style::Entry, Align::Start, c.label);
        if let (Some(open), Some(times)) = (open, &times) {
            p.text(r([BESIDE, 8., end - BESIDE, 20.], p), times, Style::Figure, Align::End, c.secondary);
            if let Some((_, place)) = parts(film, size, true).into_iter().find(|(part, _)| *part == Part::Track) {
                track(p, r(place, p), &open.now, t.accent(), tint(c.label, 0x24));
            }
        } else {
            p.text(r([BESIDE, 28., end - BESIDE, 18.], p), &self.says(film), Style::Note, Align::Start, c.secondary);
        }
        for (part, place) in parts(film, size, plays) {
            let icon = match part {
                Part::Open => Icon::OpenOut,
                Part::Mute if open.is_some_and(|open| open.muted) => Icon::SpeakerOff,
                Part::Mute => Icon::Speaker,
                _ => continue,
            };
            let r = r(place, p);
            if lit == Some(part) {
                p.fill(r, 8., tint(c.label, 0x10));
            }
            p.sized(r, icon, 14., if lit == Some(part) { c.label } else { c.secondary });
        }
    }

    /// What is said of it beside its name.
    fn says(&self, film: &Film) -> String {
        match self.open_as(film).map(|open| &open.is) {
            Some(Is::Not(why)) => why.clone(),
            Some(Is::Coming(coming)) if coming.bytes > 0 => format!("{} of {}", crate::app::attached::bytes(coming.got), crate::app::attached::bytes(coming.bytes)),
            _ => film.about(),
        }
    }

    /// The one that is open and those of a row, for the control channel.
    pub(super) fn describe(&self, row: &Row, (x, y): (i32, i32), scale: f64, out: &mut String) {
        let px = |v: f64| (v * scale).round() as i32;
        for (film, [left, top, wide, high]) in in_row(row) {
            let open = self.open_as(film);
            let how = match open.map(|open| (&open.is, &open.now)) {
                None => "closed".to_owned(),
                Some((Is::Coming(coming), _)) => format!("comes {} of {}", coming.got, coming.bytes),
                Some((Is::Not(why), _)) => format!("not: {why}"),
                Some((Is::Plays(_), now)) => format!("{} at {:.1} of {:.1}", if now.plays { "plays" } else { "stands" }, now.at, now.long),
            };
            let picture = open.and_then(|open| open.picture.as_ref()).map_or_else(|| self.stills.get(&(film.id.clone(), film.n)).map_or("no picture yet".to_owned(), |still| format!("{still:?}")), |picture| format!("{} by {}", picture.width, picture.height));
            let _ = writeln!(out, "talk-film {}/{} {} {} {} {} {} | {how} | {picture}", film.id, film.n, x + px(left), y + px(top), px(wide), px(high), film.name);
            for (part, [px_, py, w, h]) in parts(film, (wide, high), self.plays_here(film)) {
                let _ = writeln!(out, "talk-film-part {}/{}/{part:?} {} {} {} {} {}", film.id, film.n, x + px(left + px_), y + px(top + py), px(w), px(h), self.called(film, part));
            }
        }
    }
}

impl Open {
    /// How long it is: as it says itself once it is open.
    fn long(&self) -> f64 {
        if self.now.long > 0. { self.now.long } else { self.film.long }
    }
}

/// The line of what was played of it and what is to come, with its knob.
fn track(p: &mut Paint<'_, '_>, r: Rect, now: &Now, ink: [u8; 3], rest: [u8; 4]) {
    let high = p.px(4.).max(2);
    let line = Rect { y: r.y + (r.height - high) / 2, height: high, ..r };
    p.fill(line, 2., rest);
    let part = if now.long > 0. { (now.at / now.long).clamp(0., 1.) } else { 0. };
    let done = (f64::from(r.width) * part).round() as i32;
    if done > 0 {
        p.fill(Rect { width: done.max(high), ..line }, 2., tint(ink, 0xff));
    }
    let knob = p.px(10.);
    p.fill(Rect { x: r.x + done - knob / 2, y: r.y + (r.height - knob) / 2, width: knob, height: knob }, 5., tint(ink, 0xff));
}

/// The folder of films brought from other computers, this person's alone;
/// what was not played for two days goes.
fn folder() -> Option<PathBuf> {
    use std::os::unix::fs::DirBuilderExt;
    #[cfg(test)]
    std::env::var_os("MOONSHIP_RESTORE")?;
    let folder = crate::restore::path()?.parent()?.join("films");
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder).ok()?;
    for old in std::fs::read_dir(&folder).ok()?.flatten() {
        if old.metadata().and_then(|meta| meta.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|age| age > KEPT)) {
            let _ = std::fs::remove_file(old.path());
        }
    }
    Some(folder)
}

/// What the file of a film is called here: its own name behind what it is
/// known by on its computer, so that the same one is brought once.
fn called_here(film: &Film, stamp: &str) -> String {
    let mark: String = crate::sys::sha256(format!("{stamp} {}", film.path).as_bytes())[..6].iter().map(|byte| format!("{byte:02x}")).collect();
    let name: String = Path::new(&film.path).file_name().and_then(|name| name.to_str()).unwrap_or("film").chars().map(|c| if c.is_control() || c == '/' { '-' } else { c }).collect();
    // The end of a long name says what it is.
    let from = name.char_indices().rev().map(|(at, _)| at).take(80).last().unwrap_or(0);
    format!("{mark}-{}", &name[from..])
}

/// What is to be done after a stretch of a film came.
#[derive(Debug)]
enum Next {
    Ask(Vec<J>),
    /// It is all here, at this path.
    Here(PathBuf),
    Not(String),
    Nothing,
}

impl Coming {
    fn new(to: For) -> Coming {
        Coming { to, stamp: String::new(), bytes: 0, got: 0, asked: BTreeSet::new(), next: 0, file: None }
    }

    /// The stretches to ask for now: the first alone, as that says how much
    /// there is.
    fn asks(&mut self, film: &Film) -> Vec<J> {
        let mut all = Vec::new();
        while self.asked.len() < if self.file.is_some() { AT_ONCE } else { 1 } && (self.next == 0 || self.next < self.bytes) {
            all.push(J::obj().with("do", "media").with("id", film.id.as_str()).with("n", film.n).with("from", self.next).with("most", PART));
            self.asked.insert(self.next);
            self.next += PART;
        }
        all
    }

    fn takes(&mut self, film: &Film, request: &J, answer: &J) -> Next {
        let from = request.num("from").unwrap_or(0.).max(0.) as u64;
        if !self.asked.remove(&from) {
            return Next::Nothing;
        }
        if let Some(why) = answer.str("error") {
            return Next::Not(why.to_owned());
        }
        let (stamp, bytes) = (answer.str("stamp").unwrap_or_default(), answer.num("bytes").unwrap_or(0.).max(0.) as u64);
        if self.file.is_none() {
            if bytes == 0 || bytes > LARGEST {
                return Next::Not(if bytes == 0 { "This file is empty.".to_owned() } else { format!("It is too large to be brought here ({}).", crate::app::attached::bytes(bytes)) });
            }
            (self.stamp, self.bytes) = (stamp.to_owned(), bytes);
            let Some(folder) = folder() else { return Next::Not("There is no folder here to keep it in.".to_owned()) };
            let whole = folder.join(called_here(film, stamp));
            // It was brought before.
            if whole.metadata().is_ok_and(|meta| meta.is_file() && meta.len() == bytes) {
                let _ = std::fs::File::options().append(true).open(&whole).and_then(|file| file.set_modified(std::time::SystemTime::now()));
                return Next::Here(whole);
            }
            let part = folder.join(format!("{}-{}.part", std::process::id(), next_number()));
            use std::os::unix::fs::OpenOptionsExt;
            match std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&part) {
                Ok(file) => self.file = Some((file, part, whole)),
                Err(error) => return Next::Not(format!("It could not be kept here: {error}.")),
            }
        }
        // Written anew on its computer meanwhile: what came is of another.
        if stamp != self.stamp || bytes != self.bytes {
            return Next::Not("It was changed while it came. Play it again.".to_owned());
        }
        let data = answer.str("data").and_then(|data| crate::resume::base64(data.as_bytes())).unwrap_or_default();
        let whole = data.len() as u64 == PART.min(self.bytes.saturating_sub(from));
        let Some((file, part, to)) = &self.file else { return Next::Nothing };
        if !whole {
            return Next::Not("It did not come whole. Play it again.".to_owned());
        }
        if let Err(error) = std::os::unix::fs::FileExt::write_all_at(file, &data, from) {
            return Next::Not(format!("It could not be kept here: {error}."));
        }
        self.got += data.len() as u64;
        if self.got < self.bytes {
            return Next::Ask(self.asks(film));
        }
        match std::fs::rename(part, to) {
            Ok(()) => Next::Here(to.clone()),
            Err(error) => Next::Not(format!("It could not be kept here: {error}.")),
        }
    }
}

impl Talk {
    fn film(&self, id: &str, n: usize) -> Option<Film> {
        of(self.conv.get(id)?).into_iter().find(|film| film.n == n)
    }

    /// A press on a part of a film or a sound.
    pub(super) fn film_pressed(&mut self, id: &str, n: usize, part: Part) {
        let Some(film) = self.film(id, n) else { return };
        let own = self.films.own;
        let open = self.films.open.as_mut().filter(|open| open.film.is(id, n));
        match (part, open) {
            (Part::Play, Some(open)) => match &open.is {
                Is::Plays(_) => {
                    let plays = !open.now.plays;
                    open.plays(plays);
                    if plays {
                        PLAYS.store(own, Ordering::Relaxed);
                    }
                    self.waker.wake_after(FRAME);
                }
                Is::Coming(_) => self.films.closes(),
                Is::Not(_) => self.film_opens(film, For::Play),
            },
            (Part::Play, None) => self.film_opens(film, For::Play),
            (Part::Mute, Some(open)) => {
                open.muted = !open.muted;
                if let Is::Plays(player) = &open.is {
                    player.mute(open.muted);
                }
            }
            (Part::Note, Some(_)) => self.film_noted(),
            (Part::Open, open) => {
                if let Some(open) = open {
                    open.plays(false);
                }
                self.film_opens(film, For::Open);
            }
            _ => {}
        }
    }

    /// Plays it here, or has the system's player open it; one of another
    /// computer is brought first.
    fn film_opens(&mut self, film: Film, to: For) {
        let to = if desktop::film::plays(&film.kind) { to } else { For::Open };
        if !self.route.remote() {
            let path = PathBuf::from(&film.path);
            return self.film_here(film, path, to);
        }
        self.films.closes();
        let mut coming = Coming::new(to);
        let asks = coming.asks(&film);
        self.films.open = Some(Open::of(film, Is::Coming(coming)));
        for request in asks {
            self.ask(request);
        }
    }

    /// The file is on this computer, at `path`.
    fn film_here(&mut self, film: Film, path: PathBuf, to: For) {
        let looks = path.clone();
        // An agent chose its name: it is where that leads that is opened.
        let there = super::named::in_time(move || std::fs::canonicalize(looks).ok().filter(|real| real.is_file()));
        let real = match there {
            Some(Some(real)) => real,
            not => {
                self.films.closes();
                let why = if not.is_none() { "Its disk does not answer." } else { "This file is gone." };
                self.films.open = Some(Open::of(film, Is::Not(why.to_owned())));
                return;
            }
        };
        if to == For::Open {
            if self.films.open_as(&film).is_some_and(|open| !matches!(open.is, Is::Plays(_))) {
                self.films.closes();
            }
            // What is no film by where its name leads is not run.
            let whole = real.to_string_lossy().into_owned();
            self.wants.push(if crate::chat::media::is(&whole) { Want::Read(whole) } else { Want::Show(whole) });
            return;
        }
        self.films.closes();
        let sound = film.sound;
        let is = match desktop::film::Film::open(&real, if sound { (16, 16) } else { PIXELS }) {
            Ok(player) => Is::Plays(player),
            Err(why) => Is::Not(why),
        };
        let mut open = Open::of(film, is);
        open.plays(true);
        self.films.open = Some(open);
        PLAYS.store(self.films.own, Ordering::Relaxed);
        self.waker.wake_after(FRAME);
    }

    /// The frame that is seen goes with the message as a picture, and which
    /// moment it is into its words.
    fn film_noted(&mut self) {
        let Some(open) = self.films.open.as_mut() else { return };
        open.plays(false);
        let (at, name) = (clock(open.now.at), open.film.name.clone());
        let Some(picture) = &open.picture else { return };
        let made = desktop::png::encode(picture.width, picture.height, &picture.pixels);
        let kept = made.ok().and_then(|png| {
            let path = super::chips::kept_folder("frames")?.join(format!("{FRAME_NAME}{}.png", at.replace(':', "-")));
            std::fs::write(&path, png).ok()?;
            Some(path.to_string_lossy().into_owned())
        });
        let Some(path) = kept else {
            self.composer.warning = Some("This frame could not be kept as a picture.".to_owned());
            return;
        };
        let frame = (path, format!("At {at} of {name}: "));
        if self.inner {
            self.films.noted = Some(frame);
        } else {
            self.takes_frame(frame);
        }
    }

    /// A frame for the message of the chat this one stands beside.
    pub(super) fn film_note(&mut self) -> Option<(String, String)> {
        self.films.noted.take()
    }

    /// The frame of a film goes with the message that is being written, and
    /// the words with it stand there.
    pub(super) fn takes_frame(&mut self, (path, words): (String, String)) {
        if self.composer.files.iter().filter(|file| file.name.starts_with(FRAME_NAME)).count() >= NOTES {
            self.composer.warning = Some(format!("{NOTES} frames go with this message already: send it, or take one out."));
            return;
        }
        self.attach(&[path]);
        self.insert(&words);
    }

    /// An arrow at the one that is open and chosen by the keyboard: five
    /// seconds on, or back; whether there is such a one.
    pub(super) fn film_moves(&mut self, on: bool) -> bool {
        let Some((_, Spot { hit: Hit::Film(id, n, Part::Play), .. })) = self.chosen() else { return false };
        let Some(open) = self.films.open.as_mut().filter(|open| open.film.is(&id, n) && matches!(open.is, Is::Plays(_))) else { return false };
        open.seek(open.now.at + if on { STEP } else { -STEP });
        self.waker.wake_after(FRAME);
        true
    }

    /// An answer about a film: its picture, or a stretch of its file.
    pub(super) fn film_told(&mut self, request: &J, answer: &J) -> bool {
        let (id, n) = (request.str("id").unwrap_or_default(), request.num("n").unwrap_or(0.) as usize);
        if request.flag("still") {
            let name = self.film(id, n).map(|film| film.name).unwrap_or_default();
            let bytes = answer.str("data").and_then(|data| crate::resume::base64(data.as_bytes()));
            let kept = bytes.and_then(|bytes| super::pictures::kept(&name, &bytes).ok());
            self.films.stills.insert((id.to_owned(), n), kept.map_or(Still::Not, |path| Still::Here(path.to_string_lossy().into_owned())));
            return true;
        }
        let Some(open) = self.films.open.as_mut().filter(|open| open.film.is(id, n)) else { return false };
        let Is::Coming(coming) = &mut open.is else { return false };
        match coming.takes(&open.film, request, answer) {
            Next::Nothing => return false,
            Next::Ask(asks) => {
                for request in asks {
                    self.ask(request);
                }
            }
            Next::Here(path) => {
                let (film, to) = (open.film.clone(), coming.to);
                self.film_here(film, path, to);
            }
            Next::Not(why) => {
                let film = open.film.clone();
                self.films.closes();
                self.films.open = Some(Open::of(film, Is::Not(why)));
            }
        }
        true
    }

    /// What plays goes on; whether to draw again.
    pub(super) fn film_goes_on(&mut self) -> bool {
        let own = self.films.own;
        let Some(open) = self.films.open.as_mut() else { return false };
        // Another began to play.
        if open.now.plays && PLAYS.load(Ordering::Relaxed) != own {
            open.plays(false);
        }
        let (new, again) = open.goes_on();
        if let Some(again) = again {
            self.waker.wake_after(again);
        }
        new
    }

    /// The chat went out of sight: what plays stands.
    pub(super) fn film_stands(&mut self) {
        if let Some(open) = self.films.open.as_mut().filter(|open| open.now.plays) {
            open.plays(false);
        }
        self.side_stands();
    }

    /// Nobody was here for a while: it is closed, but for what comes.
    pub(super) fn film_rests(&mut self) {
        if self.films.open.as_ref().is_some_and(|open| !matches!(open.is, Is::Coming(_))) {
            self.films.closes();
        }
    }

    /// A press on the track of the one that is open: it goes there, and with
    /// the pointer until that lets go.
    pub(super) fn takes_track(&mut self, frame: &Frame, id: &str, n: usize, x: f64) {
        self.settle(frame);
        let Some((_, built)) = &self.built else { return };
        let px = |v: f64| v * frame.scale;
        let held = built.rows.iter().filter(|row| row.id == id).find_map(|row| {
            let (film, [left, _, wide, high]) = in_row(row).into_iter().find(|(film, _)| film.n == n)?;
            let [from, _, long, _] = parts(film, (wide, high), true).into_iter().find(|(part, _)| *part == Part::Track)?.1;
            Some((f64::from(frame.column.x) + px(row.x + left + from), px(long)))
        });
        let Some((from, wide)) = held else { return };
        self.films.held = Some(Held { from, wide, sent: Instant::now() - APART, to: 0. });
        self.pulls_track(x);
    }

    /// The pointer went to `x` with the track held; whether it is.
    pub(super) fn pulls_track(&mut self, x: f64) -> bool {
        let Films { held: Some(held), open: Some(open), .. } = &mut self.films else { return false };
        held.to = ((x - held.from) / held.wide.max(1.)).clamp(0., 1.) * open.now.long;
        open.now.at = held.to;
        if held.sent.elapsed() >= APART {
            held.sent = Instant::now();
            let to = held.to;
            open.seek(to);
            self.waker.wake_after(FRAME);
        }
        true
    }

    pub(super) fn leaves_track(&mut self) -> bool {
        let Some(held) = self.films.held.take() else { return false };
        if let Some(open) = &mut self.films.open {
            open.seek(held.to);
        }
        self.waker.wake_after(FRAME);
        true
    }

    /// What a rest on a part of one says.
    pub(super) fn tip_of_film(&self, id: &str, n: usize, part: Part) -> Option<String> {
        let film = self.film(id, n)?;
        Some(self.films.called(&film, part)).filter(|called| !called.is_empty())
    }

    /// Where the file of one is, on the chat's computer.
    pub(super) fn film_path(&self, id: &str, n: usize) -> Option<String> {
        self.film(id, n).map(|film| film.path)
    }

    /// The file of one that is on this computer, to be dragged out.
    pub(super) fn film_file(&self, id: &str, n: usize) -> Option<String> {
        self.film_path(id, n).filter(|_| !self.route.remote())
    }
}

/// How the name of a frame that goes with a message begins.
const FRAME_NAME: &str = "frame-";

impl Open {
    fn of(film: Film, is: Is) -> Open {
        Open { film, is, now: Now::default(), muted: false, picture: None, wide: MOST.0, until: Instant::now() + SETTLES }
    }
}

#[cfg(test)]
mod tests {
    use super::super::feed::{Built, Cache, Opened, build};
    use super::super::model::Conversation;
    use super::super::stops;
    use super::*;

    const TOUR: &str = r#"{"n":0,"file":"/w/out/tour.mp4","name":"tour.mp4","type":"video/mp4","play":"film","bytes":3145728,"ms":83000,"w":1920,"h":1080,"as":"out/tour.mp4"}"#;
    const CALL: &str = r#"{"n":1,"file":"/w/call.m4a","name":"call.m4a","type":"audio/mp4","play":"sound","bytes":90000,"ms":9000,"as":"call.m4a"}"#;

    fn told(items: &str) -> Conversation {
        let mut c = Conversation::default();
        c.apply(&J::parse(&format!(r#"{{"n":1,"set":[{items}]}}"#)).unwrap());
        c
    }

    fn item(line: &str) -> Item {
        told(line).items[0].clone()
    }

    fn built(items: &str, opened: &Opened) -> Built {
        build(&told(items), &mut Cache::default(), opened, 700., 0.)
    }

    fn names(all: Vec<Spot>) -> Vec<String> {
        all.into_iter().map(|spot| spot.name).collect()
    }

    /// An answer that shows the one and names the other.
    fn answer() -> Built {
        built(&format!(r#"{{"id":"x","kind":"text","at":1,"text":"Here it is:\n\n![The tour](out/tour.mp4)\n\nAnd [the call](https://example.com/call).","media":[{TOUR},{CALL}]}}"#), &Opened::default())
    }

    fn film(wide: f64, high: f64) -> Film {
        let item = item(&format!(r#"{{"id":"a","kind":"text","at":1,"text":"![Tour](out/tour.mp4)","media":[{{"n":0,"file":"/w/out/tour.mp4","name":"tour.mp4","type":"video/mp4","play":"film","bytes":3145728,"ms":83000,"w":{wide},"h":{high},"as":"out/tour.mp4"}}]}}"#));
        of(&item).remove(0)
    }

    #[test]
    fn a_film_stands_in_its_shape_and_its_buttons_find_room() {
        let tour = film(1920., 1080.);
        assert_eq!((tour.size(700.), tour.about().as_str()), ((480., 270. + CAPTION), "1:23 · 3.1 MB"));
        assert_eq!(tour.picture(tour.size(700.)), [0., 0., 480., 270.]);
        // One of a phone held upright lies in the middle of its room.
        let phone = film(1080., 2340.);
        let size = phone.size(700.);
        assert_eq!(size, (LEAST, 320. + CAPTION));
        assert_eq!(phone.picture(size), [26., 0., 148., 320.]);
        for (film, room) in [(film(1920., 1080.), 700.), (film(1080., 2340.), 700.), (film(320., 240.), 240.), (film(0., 0.), 300.)] {
            for open in [false, true] {
                let (wide, high) = film.size(room);
                for (part, [x, y, w, h]) in parts(&film, (wide, high), open) {
                    assert!(x >= 0. && y >= 0. && x + w <= wide + 0.5 && y + h <= high + 0.5, "{part:?} of {wide} by {high}: {x} {y} {w} {h}");
                }
            }
        }
    }

    #[test]
    fn one_stands_where_an_answer_shows_it_and_any_other_under_its_words() {
        let built = answer();
        let [words, call] = &built.rows[..] else { panic!("{:?}", built.rows) };
        let [(tour, [_, top, wide, high])] = in_row(words)[..] else { panic!("{words:?}") };
        assert_eq!((tour.n, wide, high), (0, 480., 270. + CAPTION));
        assert!(top > 20. && top + high < words.height, "{top} of {}", words.height);
        assert!(matches!(&call.body, Body::Film(film) if film.n == 1), "{call:?}");
        assert_eq!((call.width, call.height), CARD);
        assert_eq!(names(stops::spots(words, &[])), ["Play tour.mp4", "Open in Player", "the call"]);
        assert_eq!(names(stops::spots(call, &[])), ["Play call.m4a", "Open in Player"]);
    }

    #[test]
    fn what_a_message_went_with_plays_over_it_and_is_no_chip_besides() {
        let sent = |other: &str| built(&format!(r#"{{"id":"u","kind":"user","at":1,"state":"sent","text":"Look","files":[{other}{{"name":"tour.mp4","path":"/w/out/tour.mp4","type":"video/mp4","bytes":3145728}}],"media":[{TOUR}]}}"#), &Opened::default());
        let both = sent(r#"{"name":"plan.pdf","path":"/w/plan.pdf","type":"application/pdf","bytes":9},"#);
        let [files, film, ..] = &both.rows[..] else { panic!("{:?}", both.rows) };
        let Body::Files { chips } = &files.body else { panic!("{files:?}") };
        assert_eq!(chips.iter().map(|chip| chip.name.as_str()).collect::<Vec<_>>(), ["plan.pdf"]);
        assert!(matches!(film.body, Body::Film(_)) && film.x + film.width == 700., "{film:?}");
        assert_eq!((film.y - files.y - files.height).round(), 6.);
        assert!(matches!(sent("").rows[0].body, Body::Film(_)));
    }

    /// Under What Ran, opened; what plays nowhere is a line of it still.
    #[test]
    fn what_a_turn_recorded_plays_under_what_ran() {
        let items = format!(r#"{{"id":"t","kind":"turn","at":1,"began":0,"ms":9000,"end":"done","ran":{{"line":"passed","about":"tests","n":2,"runs":[{{"step":"s","kind":"tests","what":"make check","how":"passed","passed":2,"exit":0}}],"clips":[{{"path":"/w/out/tour.mp4","bytes":3145728}},{{"path":"/w/old.avi","bytes":4}}],"media":[{TOUR}]}}}},{{"id":"s","kind":"step","turn":"t","at":2,"verb":"run","title":"Ran","what":"make check","state":"done","exit":0}},{{"id":"x","kind":"text","turn":"t","at":3,"text":"Done."}}"#);
        let films = |built: &Built| built.rows.iter().filter(|row| matches!(row.body, Body::Film(_))).count();
        assert_eq!(films(&built(&items, &Opened::default())), 0);
        let open = built(&items, &Opened { ran: ["t".to_owned()].into(), ..Opened::default() });
        assert_eq!(films(&open), 1);
        let said = open.rows.iter().find(|row| matches!(row.body, Body::WhatRan { .. })).map(feed::words).unwrap();
        assert!(said.contains("old.avi") && !said.contains("tour.mp4"), "{said}");
    }

    #[test]
    fn what_is_open_says_what_a_press_does_now() {
        let built = answer();
        let (row, call) = (&built.rows[1], in_row(&built.rows[1])[0].0.clone());
        let mut films = Films::default();
        let said = |films: &Films| names(films.spots(row, stops::spots(row, &[]))).remove(0);
        films.open = Some(Open::of(call.clone(), Is::Coming(Coming::new(For::Play))));
        assert_eq!(said(&films), "Stop call.m4a");
        // Its program began anew: what was asked of the last one never comes.
        films.renew(false);
        assert!(films.says(&call).starts_with("It did not come whole."), "{}", films.says(&call));
        let play = if desktop::film::plays(&call.kind) { "Play" } else { "Open in Player" };
        assert_eq!(said(&films), format!("{play} call.m4a"));
        films.renew(true);
        assert!(films.open.is_none());
    }

    #[test]
    fn a_moment_is_told_as_a_clock_does() {
        assert_eq!([0., 9.9, 83.4, 3723.].map(clock), ["0:00", "0:09", "1:23", "1:02:03"]);
    }

    #[test]
    fn a_press_plays_it_or_opens_it_elsewhere_until_it_is_open() {
        let tour = film(1920., 1080.);
        let size = tour.size(700.);
        let does = |x: f64, y: f64| if let Some(Hit::Film(_, _, part)) = at(&tour, size, (x, y)) { Some(part) } else { None };
        assert_eq!([does(240., 100.), does(240., 260.), does(470., 285.), does(100., 285.)], [Some(Part::Play), Some(Part::Play), Some(Part::Open), None]);
    }

    /// The first stretch says how much there is; then several come at a time,
    /// in whatever order, and one that was not asked for changes nothing.
    #[test]
    fn a_film_of_another_computer_comes_in_stretches() {
        let tour = film(1920., 1080.);
        let mut coming = Coming::new(For::Play);
        let first = coming.asks(&tour);
        assert_eq!((first.len(), first[0].num("from"), first[0].num("most")), (1, Some(0.), Some(PART as f64)));
        assert!(coming.asks(&tour).is_empty());
        // Without a folder to keep it in, as here, it says so.
        let answer = |from: u64, bytes: u64, data: &[u8]| J::obj().with("from", from).with("bytes", bytes).with("stamp", "1").with("data", crate::resume::encoded(data));
        assert!(matches!(coming.takes(&tour, &J::obj().with("from", PART), &answer(PART, 9, b"x")), Next::Nothing));
        assert!(matches!(coming.takes(&tour, &J::obj().with("from", 0u64), &answer(0, 0, b"")), Next::Not(_)));
        let mut coming = Coming::new(For::Play);
        coming.asks(&tour);
        assert!(matches!(coming.takes(&tour, &J::obj().with("from", 0u64), &J::obj().with("error", "This file is gone.")), Next::Not(why) if why == "This file is gone."));
        // Brought here before, by what it is known by there.
        assert_eq!(called_here(&tour, "1"), called_here(&tour, "1"));
        assert_ne!(called_here(&tour, "1"), called_here(&tour, "2"));
        assert!(called_here(&tour, "1").ends_with("-tour.mp4"));
    }
}

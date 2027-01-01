//! `moonship devices keep`: the one process of a computer that shows its
//! simulators and emulators and lets them be used. A window, a phone, another
//! computer and an agent's command all come to it, by a socket in the runtime
//! folder, and all see one and the same screen. It is begun by the first who
//! comes and ends a while after the last has gone. The devices do not end
//! with it.
//!
//! One thread knows everything and waits for nothing: what takes time is done
//! beside it and tells it (`Event`).
use super::act::{self, Asked, With};
use super::android::emulator::{self, Finger, Link, Order, Round, Shape};
use super::android::record::{self, Recorder};
use super::android::sdk::Sdk;
use super::device::{Device, Form, State, System, raw};
use super::flow::{Fit, Flow, Late};
use super::guest::Guest;
use super::host::{self, Host};
use super::wire::{self, Said};
use super::{SOCKET, apple};
use crate::chat::js::J;
use crate::runtime::Runtime;
use crate::sys;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, File};
use std::io::{self, BufReader, Write};
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

/// Which one of these this Moonship has: raised with every change of what it
/// says or does, so that an older one that still runs gives way to it.
pub const EDITION: u32 = 1;

/// How long it stays with nobody there.
const ALONE: Duration = Duration::from_secs(40);
/// How often it looks whether an emulator has come or gone.
const LOOK: Duration = Duration::from_millis(1200);
/// How long a finger that a wheel moves stays after the last of it.
const RESTS: Duration = Duration::from_millis(110);
/// How often it is told how far a device is open that is being folded.
const FOLDS: Duration = Duration::from_millis(60);
/// How long a button is held that is only pressed.
const PRESS: Duration = Duration::from_millis(70);
/// How long an agent is said to use a device after it last did.
const USES: Duration = Duration::from_secs(600);
/// The finger that a wheel moves: a hand's own come before it.
const WHEEL: u32 = 9;
/// How near the edge of its glass a finger comes down, in points, to be one
/// that came in over it.
const EDGE: f64 = 22.;
/// How long what was asked of a screen that nobody looks at holds: an app
/// turns it whenever it likes.
const FRESH: Duration = Duration::from_millis(250);
/// What an app takes at most to turn with its device.
const TURNS: Duration = Duration::from_millis(1500);

pub enum Event {
    Come(u64, Sender<Vec<u8>>),
    Said(u64, J),
    Gone(u64),
    Host(u64, J),
    HostGone(u64),
    Picture(u32, Vec<u8>),
    /// Nothing encodes a watch's pictures.
    Blind(u32),
    /// The part for a simulator is written, that for a watch or the other.
    Part(bool, Result<PathBuf, String>),
    Guest(String, u64, J),
    GuestGone(String, u64),
    About(String, Result<About, String>),
    /// What was found, and how many looks that answers.
    Avds(Option<Sdk>, Vec<Device>, u32),
    Linked(String, Result<Arc<Link>, String>),
    Emulator(String, u64, emulator::Said),
    Hinge(String, Option<u32>),
    /// The screen of a simulator is off, as that says itself.
    Night(String),
    Rounds(String, Vec<Round>),
    Did { client: u64, ask: Option<f64>, asked: Asked, result: Result<J, String> },
}

/// How a screen is now, as each system tells it.
pub enum About {
    Apple(J),
    Google(Shape),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum How {
    /// By a layer that a window of this login shows as its own.
    Layer,
    H264,
    /// In a file that is written anew each time.
    Map,
}

struct Watch {
    client: u64,
    /// The number that its client gave it.
    own: u32,
    device: String,
    how: How,
    fit: Fit,
    rate: u32,
    bits: u32,
    flow: Flow,
    /// Whether it was begun, and is not to be again.
    begun: bool,
    /// Not before this.
    again: Option<Instant>,
    /// What was last said of its screen, for when it is light again.
    screen: Option<J>,
    waits: Option<&'static str>,
    recorder: Option<Recorder>,
    held: VecDeque<Vec<u8>>,
    last: u64,
}

struct Client {
    to: Sender<Vec<u8>>,
    follows: bool,
    /// Of what its hand does, where it says when that was.
    late: Late,
}

/// A finger that a wheel moves over a screen.
struct Wheel {
    client: u64,
    x: f64,
    y: f64,
    until: Instant,
}

/// What is known of one device besides what the list has.
#[derive(Default)]
struct Hands {
    guest: Option<Guest>,
    ready: bool,
    /// Why it takes no touches, where it takes none.
    deaf: Option<String>,
    /// Its display, by the name that a touch says, that which the part inside
    /// was told of, and so many quarters clockwise as it is turned from how it
    /// is built.
    display: String,
    prepared: String,
    quarter: u32,
    /// How it was last held here. What is in front need not turn with it.
    held: Option<u32>,
    /// How large it is to its apps, as it stands upright.
    points: (f64, f64),
    /// When that was last told.
    known: Option<Instant>,
    asking: bool,
    /// What came before it could be said.
    waiting: Vec<(u64, J)>,
    hinge: Option<u32>,
    users: HashMap<u32, Instant>,
    wheel: Option<Wheel>,
    /// The fingers on it, by whom, and where.
    fingers: HashMap<u32, (u64, f64, f64)>,
    keys: HashMap<u32, u64>,
    link: Option<Arc<Link>>,
    linking: bool,
    looking: bool,
    shape: Option<Shape>,
    /// Its screen is off. A simulator is asked for that once all of its
    /// picture is black.
    dark: bool,
    black: bool,
    /// How round each screen of an emulator is, once it was asked.
    rounds: Option<Vec<Round>>,
}

impl Hands {
    /// What the program for Apple's simulators says of the display that is on.
    fn is_as(&mut self, told: &J) {
        self.display = told.str("display").unwrap_or_default().to_owned();
        self.quarter = told.num("quarter").unwrap_or(0.) as u32;
        if let [Some(wide), Some(tall)] = told.arr("points").iter().map(J::as_num).collect::<Vec<_>>()[..] {
            self.points = (wide, tall);
        }
        self.known = Some(Instant::now());
    }

    /// How round an emulator's picture is at each corner, from the top left
    /// clockwise as it stands, where it is `width` wide.
    fn corners(&self, width: u32) -> J {
        let shape = self.shape.unwrap_or_default();
        let built = if shape.quarter % 2 == 1 { (shape.height, shape.width) } else { (shape.width, shape.height) };
        let round = self.rounds.iter().flatten().find(|(size, _)| *size == built).map_or([0; 4], |(_, round)| *round);
        let by = f64::from(width) / f64::from(shape.width.max(1));
        J::Arr((0..4).map(|at| J::Num(f64::from(round[(at + 4 - shape.quarter as usize % 4) % 4]) * by)).collect())
    }

    fn is_shaped(&mut self, shape: Shape, scale: f64) {
        (self.shape, self.quarter, self.known) = (Some(shape), shape.quarter, Some(Instant::now()));
        self.points = ((f64::from(shape.width) / scale).round(), (f64::from(shape.height) / scale).round());
    }
}

enum Later {
    /// A line for the part inside a simulator.
    Guest(String, String),
    Press(String, &'static str, bool),
    /// The list, with how far those that are being folded are open.
    List,
    /// Whoever turned a device hears whether what is on it turned as well:
    /// its number and that of its question, the device, how it is held now,
    /// and until when that is waited for.
    Turned(u64, Option<f64>, String, u32, Instant),
}

struct Keep {
    events: Sender<Event>,
    folder: PathBuf,
    developer: Option<PathBuf>,
    host: Option<Arc<Host>>,
    /// When it ended before its time.
    faults: Vec<Instant>,
    host_again: Option<Instant>,
    apple: Vec<Device>,
    /// Whether its list has come once, or why none does.
    apple_known: bool,
    apple_why: Option<String>,
    parts: HashMap<bool, Option<PathBuf>>,
    sdk: Option<Sdk>,
    sdk_known: bool,
    android: Vec<Device>,
    looks: Sender<()>,
    looked: Option<Instant>,
    clients: HashMap<u64, Client>,
    /// Those who asked for the list once and wait for it.
    lists: Vec<(u64, Option<f64>)>,
    /// Whoever made a device hears of it once the list has it, or then: the
    /// next thing they do is to start it.
    made: Vec<(Instant, u64, Option<f64>, J)>,
    /// Looks for emulators that were asked for and have not come back.
    out: u32,
    alone: Option<Instant>,
    watches: HashMap<u32, Watch>,
    next: u32,
    hands: HashMap<String, Hands>,
    /// What the emulators' pictures were last said to be.
    mapped: HashMap<String, Shape>,
    later: Vec<(Instant, Later)>,
    told: String,
    over: bool,
}

/// What everybody hears first.
pub fn hello() -> J {
    J::obj().with("is", "hello").with("edition", u64::from(EDITION)).with("mac", cfg!(target_os = "macos"))
}

pub fn run() -> io::Result<()> {
    crate::apart::for_itself();
    let runtime = Runtime::locate();
    runtime.ensure_private()?;
    let folder = runtime.dir.join("devices");
    fs::create_dir_all(&folder)?;
    let lock = File::create(folder.join("lock"))?;
    // One that leaves has it for a moment longer.
    let until = Instant::now() + Duration::from_secs(6);
    while !sys::try_lock(&lock)? {
        if Instant::now() > until || super::who().is_some_and(|edition| edition >= EDITION) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let socket = runtime.dir.join(SOCKET);
    let _ = fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket)?;
    let (events, heard) = mpsc::channel();
    let come = events.clone();
    std::thread::Builder::new().name("devices-come".into()).spawn(move || {
        for (number, stream) in (1..).zip(listener.incoming()) {
            match stream {
                Ok(stream) => drop(come_in(number, stream, &come)),
                // With no file left to open it fails each time at once.
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        }
    })?;
    let mut keep = Keep::new(folder, events)?;
    keep.runs(&heard);
    let _ = fs::remove_file(&socket);
    // The words that are still on their way.
    std::thread::sleep(Duration::from_millis(30));
    Ok(())
}

/// Reads what one says on a thread of its own and writes on another: a slow
/// one holds nobody else up.
fn come_in(number: u64, stream: UnixStream, events: &Sender<Event>) -> io::Result<()> {
    let _ = sys::socket_buffers(std::os::fd::AsRawFd::as_raw_fd(&stream));
    let (to, frames) = mpsc::channel::<Vec<u8>>();
    let mut out = stream.try_clone()?;
    std::thread::Builder::new().name("devices-says".into()).spawn(move || {
        for frame in frames {
            if out.write_all(&frame).is_err() {
                break;
            }
        }
        let _ = out.shutdown(Shutdown::Both);
    })?;
    let events = events.clone();
    std::thread::Builder::new().name("devices-hears".into()).spawn(move || {
        let mut from = BufReader::with_capacity(1 << 14, stream);
        let _ = events.send(Event::Come(number, to));
        while let Ok(Some(said)) = wire::read(&mut from) {
            if let Said::Json(told) = said
                && events.send(Event::Said(number, told)).is_err()
            {
                break;
            }
        }
        let _ = events.send(Event::Gone(number));
    })?;
    Ok(())
}

impl Keep {
    fn new(folder: PathBuf, events: Sender<Event>) -> io::Result<Self> {
        let (looks, asked) = mpsc::channel();
        let tell = events.clone();
        std::thread::Builder::new().name("devices-look".into()).spawn(move || look(&asked, &tell))?;
        let mut keep = Self {
            events,
            folder,
            developer: apple::developer(),
            host: None,
            faults: Vec::new(),
            host_again: None,
            apple: Vec::new(),
            apple_known: !cfg!(target_os = "macos"),
            apple_why: None,
            parts: HashMap::new(),
            sdk: None,
            sdk_known: false,
            android: Vec::new(),
            looks,
            looked: None,
            clients: HashMap::new(),
            lists: Vec::new(),
            made: Vec::new(),
            out: 0,
            alone: Some(Instant::now()),
            watches: HashMap::new(),
            next: 1,
            hands: HashMap::new(),
            mapped: HashMap::new(),
            later: Vec::new(),
            told: String::new(),
            over: false,
        };
        if keep.developer.is_none() && cfg!(target_os = "macos") {
            keep.apple_why = Some(act::NO_XCODE.into());
        }
        keep.begin_host();
        keep.apple_known |= keep.host.is_none();
        Ok(keep)
    }

    fn runs(&mut self, heard: &Receiver<Event>) {
        while !self.over {
            match heard.recv_timeout(self.until().saturating_duration_since(Instant::now())) {
                Ok(event) => self.hears(event),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            self.ticks(Instant::now());
        }
    }

    /// When something is to be done next, if nobody says anything.
    fn until(&self) -> Instant {
        let now = Instant::now();
        let mut until = now + Duration::from_secs(30);
        let mut by = |at: Option<Instant>| until = at.map_or(until, |at| until.min(at));
        by(self.alone.map(|since| since + ALONE));
        by(self.host_again);
        by(self.later.iter().map(|(at, _)| *at).min());
        by(self.made.iter().map(|(at, ..)| *at).min());
        by(self.watches.values().filter_map(|watch| watch.again).min());
        by(self.hands.values().filter_map(|hands| hands.wheel.as_ref().map(|wheel| wheel.until)).min());
        if self.wants_looks() {
            by(Some(self.looked.map_or(now, |at| at + LOOK)));
        }
        until
    }

    fn wants_looks(&self) -> bool {
        self.clients.values().any(|client| client.follows) || !self.watches.is_empty()
    }

    fn ticks(&mut self, now: Instant) {
        if self.alone.is_some_and(|since| now >= since + ALONE) {
            self.over = true;
            return;
        }
        if self.host_again.is_some_and(|at| now >= at) {
            self.host_again = None;
            self.begin_host();
        }
        let (due, later) = std::mem::take(&mut self.later).into_iter().partition(|(at, _)| *at <= now);
        self.later = later;
        let due: Vec<(Instant, Later)> = due;
        for (_, what) in due {
            match what {
                Later::Guest(id, line) => self.guest_says(&id, line),
                Later::Press(id, key, down) => {
                    if let Some(link) = self.hands.get(&id).and_then(|hands| hands.link.clone()) {
                        link.does(Order::Press { key, down });
                    }
                }
                Later::List => self.tell_list(),
                Later::Turned(client, ask, id, to, until) => {
                    let Some(quarter) = self.hands.get(&id).map(|hands| hands.quarter) else {
                        self.answer(client, ask, Err("The device was shut down.".into()));
                        continue;
                    };
                    if quarter % 2 == to % 2 || now >= until {
                        self.answer(client, ask, Ok(J::obj().with("stays", quarter % 2 != to % 2)));
                        continue;
                    }
                    self.asks_about(&id, System::Ios);
                    self.later.push((now + TURNS / 10, Later::Turned(client, ask, id, to, until)));
                }
            }
        }
        let (there, comes): (Vec<_>, Vec<_>) = std::mem::take(&mut self.made).into_iter().partition(|(at, _, _, told)| *at <= now || told.str("id").is_some_and(|id| self.state(id).is_some()));
        self.made = comes;
        there.into_iter().for_each(|(_, client, ask, told)| self.answer(client, ask, Ok(told)));
        let resting: Vec<String> = self.hands.iter().filter(|(_, hands)| hands.wheel.as_ref().is_some_and(|wheel| now >= wheel.until)).map(|(id, _)| id.clone()).collect();
        resting.iter().for_each(|id| self.lift(id));
        if self.watches.values().any(|watch| watch.again.is_some_and(|at| now >= at)) {
            self.settle();
        }
        if self.wants_looks() && self.looked.is_none_or(|at| now >= at + LOOK) {
            self.looked = Some(now);
            self.looks_out();
        }
    }

    fn looks_out(&mut self) {
        if self.looks.send(()).is_ok() {
            self.out += 1;
        }
    }

    /// Whether both were looked for: a list before that would say of the
    /// others that they are gone.
    fn known(&self) -> bool {
        self.sdk_known && self.apple_known
    }

    // --- Who is there, and what they are told ---

    fn tell(&self, client: u64, told: &J) {
        if let Some(client) = self.clients.get(&client) {
            let _ = client.to.send(wire::json(told));
        }
    }

    fn answer(&self, client: u64, ask: Option<f64>, result: Result<J, String>) {
        let Some(ask) = ask else { return };
        let told = match result {
            Ok(told @ J::Obj(_)) => told,
            Ok(told) => J::obj().with("told", told),
            Err(why) => J::obj().with("failed", why),
        };
        self.tell(client, &told.with("answer", ask));
    }

    /// Tells a watch something about itself, by the number its client has.
    fn tell_watch(&self, number: u32, told: J) {
        if let Some(watch) = self.watches.get(&number) {
            self.tell(watch.client, &told.with("watch", u64::from(watch.own)));
        }
    }

    fn devices(&self) -> Vec<Device> {
        let now = Instant::now();
        let mut all: Vec<Device> = self.apple.iter().chain(&self.android).cloned().collect();
        for one in &mut all {
            if let Some(hands) = self.hands.get(&one.id) {
                one.users = hands.users.iter().filter(|(_, at)| now.duration_since(**at) < USES).map(|(id, _)| *id).collect();
                one.users.sort_unstable();
                one.hinge = hands.hinge.filter(|_| one.form == Form::Foldable);
                one.deaf = hands.deaf.clone();
            }
        }
        all
    }

    fn device(&self, id: &str) -> Option<Device> {
        self.devices().into_iter().find(|one| one.id == id)
    }

    fn scale(&self, id: &str) -> f64 {
        self.android.iter().find(|one| one.id == id).map_or(1., |one| one.scale)
    }

    fn state(&self, id: &str) -> Option<State> {
        self.apple.iter().chain(&self.android).find(|one| one.id == id).map(|one| one.state)
    }

    fn list(&self) -> J {
        let all: Vec<J> = self.devices().iter().map(Device::json).collect();
        let part = |able: bool, why: Option<&str>| {
            let told = J::obj().with("able", able);
            why.map_or(told.clone(), |why| told.with("why", why))
        };
        let apple = cfg!(target_os = "macos").then(|| part(self.apple_why.is_none(), self.apple_why.as_deref()));
        let told = J::obj().with("is", "devices").with("devices", J::Arr(all));
        let told = apple.map_or(told.clone(), |apple| told.with("ios", apple));
        told.with("android", part(self.sdk.is_some(), self.sdk.is_none().then_some(act::NO_ANDROID)))
    }

    /// Tells everybody who follows, where anything has changed.
    fn tell_list(&mut self) {
        if !self.known() {
            return;
        }
        if self.out == 0 {
            for (client, ask) in std::mem::take(&mut self.lists) {
                self.answer(client, ask, Ok(self.list()));
            }
        }
        if !self.clients.values().any(|client| client.follows) {
            return;
        }
        let told = self.list();
        let text = told.text();
        if text == self.told {
            return;
        }
        self.told = text;
        for client in self.clients.values().filter(|client| client.follows) {
            let _ = client.to.send(wire::json(&told));
        }
    }

    // --- What comes ---

    fn hears(&mut self, event: Event) {
        match event {
            Event::Come(number, to) => {
                self.clients.insert(number, Client { to, follows: false, late: Late::default() });
                self.alone = None;
                self.tell(number, &hello());
            }
            Event::Gone(number) => self.gone(number),
            Event::Said(number, told) => self.asked(number, told),
            Event::Host(number, told) => {
                if self.host.as_ref().is_some_and(|host| host.number == number) {
                    self.host_says(told);
                }
            }
            Event::HostGone(number) => {
                if self.host.as_ref().is_some_and(|host| host.number == number) {
                    self.host_gone();
                }
            }
            Event::Picture(number, picture) => self.picture(number, picture),
            Event::Blind(number) => {
                self.tell_watch(number, J::obj().with("is", "waits").with("why", "fault").with("told", "The emulator does not encode its picture."));
                if let Some(watch) = self.watches.get_mut(&number) {
                    watch.recorder = None;
                }
            }
            Event::Part(watch, written) => match written {
                Ok(path) => {
                    self.parts.insert(watch, Some(path));
                    let wanted: Vec<String> = self.hands.iter().filter(|(_, hands)| hands.guest.is_none() && !hands.waiting.is_empty()).map(|(id, _)| id.clone()).collect();
                    wanted.iter().for_each(|id| self.begin_guest(id));
                    let looked: Vec<String> = self.watches.values().map(|watch| watch.device.clone()).collect();
                    looked.iter().for_each(|id| self.begin_guest(id));
                }
                Err(why) => {
                    self.parts.remove(&watch);
                    self.refuse_all(&why);
                }
            },
            Event::Guest(id, number, told) => self.guest_said(&id, number, &told),
            Event::GuestGone(id, number) => {
                if let Some(hands) = self.hands.get_mut(&id)
                    && hands.guest.as_ref().is_some_and(|guest| guest.number == number)
                {
                    (hands.guest, hands.ready, hands.prepared) = (None, false, String::new());
                    hands.fingers.clear();
                    hands.keys.clear();
                    hands.wheel = None;
                }
            }
            Event::About(id, told) => {
                let scale = self.scale(&id);
                let hands = self.hands.entry(id.clone()).or_default();
                hands.asking = false;
                match told {
                    Ok(About::Apple(told)) => hands.is_as(&told),
                    Ok(About::Google(shape)) => hands.is_shaped(shape, scale),
                    Err(why) => return self.refuse(&id, &why),
                }
                self.prepares(&id);
                self.says_again(&id);
            }
            Event::Avds(sdk, devices, asked) => {
                (self.sdk, self.sdk_known) = (sdk, true);
                self.out = self.out.saturating_sub(asked);
                if devices != self.android {
                    self.android = devices;
                    self.changed();
                } else {
                    self.tell_list();
                }
            }
            Event::Linked(id, link) => self.linked(&id, link),
            Event::Emulator(id, number, said) => {
                if self.hands.get(&id).and_then(|hands| hands.link.as_ref()).is_some_and(|link| link.number == number) {
                    self.emulator_says(&id, said);
                }
            }
            Event::Night(id) => {
                if self.hands.get(&id).is_some_and(|hands| hands.black) {
                    self.falls_dark(&id);
                }
            }
            Event::Hinge(id, degrees) => {
                self.hands.entry(id).or_default().hinge = degrees;
                self.tell_list();
            }
            Event::Rounds(id, rounds) => self.is_round(&id, rounds),
            Event::Did { client, ask, asked, result } => {
                match (&asked, result) {
                    (Asked::Create { .. }, Ok(told)) => self.made.push((Instant::now() + Duration::from_secs(8), client, ask, told)),
                    (_, result) => self.answer(client, ask, result),
                }
                if asked.changes() {
                    self.looked = None;
                }
            }
        }
    }

    fn gone(&mut self, client: u64) {
        self.clients.remove(&client);
        self.lists.retain(|(by, _)| *by != client);
        let watches: Vec<u32> = self.watches.iter().filter(|(_, watch)| watch.client == client).map(|(&number, _)| number).collect();
        watches.into_iter().for_each(|number| self.unwatch(number));
        // What it held down is let go.
        let held: Vec<(String, Vec<[f64; 4]>, Vec<u32>)> = self
            .hands
            .iter()
            .map(|(id, hands)| {
                let fingers = hands.fingers.iter().filter(|(_, (by, _, _))| *by == client).map(|(&which, &(_, x, y))| [f64::from(which), 2., x, y]).collect();
                let keys = hands.keys.iter().filter(|(_, by)| **by == client).map(|(&usage, _)| usage).collect();
                (id.clone(), fingers, keys)
            })
            .collect();
        for (id, fingers, keys) in held {
            if !fingers.is_empty() {
                self.touch(client, &id, &fingers, None);
            }
            keys.into_iter().for_each(|usage| self.key(client, &id, usage, false));
            if let Some(hands) = self.hands.get_mut(&id) {
                hands.waiting.retain(|(by, _)| *by != client);
            }
        }
        if self.clients.is_empty() {
            self.alone = Some(Instant::now());
        }
        self.settle();
    }

    fn asked(&mut self, client: u64, told: J) {
        let ask = told.num("ask");
        let id = told.str("device").unwrap_or_default().to_owned();
        let own = told.num("watch").unwrap_or(0.) as u32;
        match told.str("do").unwrap_or_default() {
            "hello" => {}
            // Whoever is far away hears by it that the line still stands.
            "beat" => self.answer(client, ask, Ok(J::obj())),
            "leave" => {
                self.answer(client, ask, Ok(J::obj()));
                self.over = true;
            }
            "follow" => {
                if let Some(client) = self.clients.get_mut(&client) {
                    client.follows = true;
                }
                if self.known() {
                    let list = self.list();
                    self.tell(client, &list);
                }
                self.looked = None;
            }
            "list" => {
                // As it is now: whoever asks once hears of no later one.
                self.lists.push((client, ask));
                self.looks_out();
                self.tell_list();
            }
            "watch" => self.watch(client, own, &told),
            "unwatch" => {
                if let Some(number) = self.number(client, own) {
                    self.unwatch(number);
                    self.settle();
                }
            }
            "ack" => {
                if let (Some(number), Some(seen)) = (self.number(client, own), told.num("number")) {
                    self.seen(number, seen as u64);
                }
            }
            "whole" => {
                if let (Some(number), Some(host)) = (self.number(client, own), &self.host) {
                    host.word(format!("whole {number}"));
                }
            }
            "use" => {
                if let Some(terminal) = told.num("terminal").filter(|&n| n > 0.) {
                    self.hands.entry(id).or_default().users.insert(terminal as u32, Instant::now());
                    self.tell_list();
                }
                self.answer(client, ask, Ok(J::obj()));
            }
            "kinds" => self.kinds(client, ask),
            "touch" | "scroll" | "key" | "text" | "press" | "turn" | "fold" | "about" => self.hand(client, &id, told),
            // Those with a window decide themselves whether they do.
            "show" => {
                let said = J::obj().with("is", "show").with("device", id.as_str()).with("terminal", told.num("terminal").unwrap_or(0.));
                let mut seen = false;
                for client in self.clients.values().filter(|client| client.follows) {
                    seen |= client.to.send(wire::json(&said)).is_ok();
                }
                self.answer(client, ask, if seen { Ok(J::obj()) } else { Err("No window of Moonship is open.".into()) });
            }
            _ => match Asked::read(&told) {
                Some(Ok(asked)) => self.does(client, ask, &id, told, asked),
                Some(Err(why)) => self.answer(client, ask, Err(why)),
                None => self.answer(client, ask, Err("This Moonship does not know that.".into())),
            },
        }
    }

    fn number(&self, client: u64, own: u32) -> Option<u32> {
        self.watches.iter().find(|(_, watch)| watch.client == client && watch.own == own).map(|(&number, _)| number)
    }

    fn with(&self, id: &str) -> With {
        With {
            developer: self.developer.clone(),
            host: self.host.clone(),
            sdk: self.sdk.clone(),
            link: self.hands.get(id).and_then(|hands| hands.link.clone()),
            folder: self.folder.clone(),
        }
    }

    fn kinds(&self, client: u64, ask: Option<f64>) {
        let (with, to) = (self.with(""), self.clients.get(&client).map(|client| client.to.clone()));
        let (Some(to), Some(ask)) = (to, ask) else { return };
        beside("devices-kinds", move || {
            let ios = with.developer.as_deref().map(apple::kinds).and_then(Result::ok).unwrap_or(J::Arr(Vec::new()));
            let android = with.sdk.as_ref().map_or(J::Arr(Vec::new()), super::android::create::kinds);
            let _ = to.send(wire::json(&J::obj().with("ios", ios).with("android", android).with("answer", ask)));
        });
    }

    fn does(&mut self, client: u64, ask: Option<f64>, id: &str, told: J, asked: Asked) {
        let device = self.device(id);
        if device.is_none() && !matches!(asked, Asked::Create { .. }) {
            self.answer(client, ask, Err("There is no such device any more.".into()));
            return;
        }
        if let Some(device) = &device
            && device.system == System::Android
            && device.state.runs()
            && asked.wants_link()
            && !self.has_link(id)
        {
            self.hands.entry(id.to_owned()).or_default().waiting.push((client, told));
            return;
        }
        let (with, events, folder) = (self.with(id), self.events.clone(), self.folder.clone());
        beside("devices-does", move || {
            let result = act::act(&with, device.as_ref(), &asked).and_then(|told| {
                // Whoever starts one waits until it is up.
                if matches!(asked, Asked::Start | Asked::Restart)
                    && let Some(device) = &device
                {
                    up(&with, device, &folder)?;
                }
                Ok(told)
            });
            let _ = events.send(Event::Did { client, ask, asked, result });
        });
        // It shows soon, and nobody need wait for the next look.
        self.looked = None;
    }

    // --- Who looks ---

    fn watch(&mut self, client: u64, own: u32, told: &J) {
        if let Some(old) = self.number(client, own) {
            self.unwatch(old);
        }
        let how = match told.str("as") {
            Some("layer") => How::Layer,
            Some("map") => How::Map,
            _ => How::H264,
        };
        let number = |key: &str, usual: f64, least: f64, most: f64| crate::between(told.num(key).unwrap_or(usual), least, most) as u32;
        let (edge, rate, bits) = (number("edge", 1600., 160., 4096.), number("rate", 60., 5., 120.), number("bits", 6e6, 2e5, 6e7));
        let device = told.str("device").unwrap_or_default().to_owned();
        let watch = Watch { client, own, device: device.clone(), how, fit: Fit::new(edge), rate, bits, flow: Flow::new(rate, bits, Instant::now()), begun: false, again: None, screen: None, waits: None, recorder: None, held: VecDeque::new(), last: 0 };
        self.watches.insert(self.next, watch);
        self.next += 1;
        self.settle();
        // The first touch is not to wait for what takes it.
        self.begin_guest(&device);
    }

    fn unwatch(&mut self, number: u32) {
        if let Some(watch) = self.watches.remove(&number)
            && watch.begun
            && watch.how != How::Map
            && let Some(host) = &self.host
        {
            host.say(&J::obj().with("do", "unwatch").with("watch", u64::from(number)));
        }
    }

    fn waits(&mut self, number: u32, why: &'static str) {
        if let Some(watch) = self.watches.get_mut(&number)
            && watch.waits != Some(why)
        {
            watch.waits = Some(why);
            self.tell_watch(number, J::obj().with("is", "waits").with("why", why));
        }
    }

    /// Its screen has gone off. Its last pictures are still on their way then:
    /// only its screen, said once more, tells that it is on again.
    fn falls_dark(&mut self, id: &str) {
        let Some(hands) = self.hands.get_mut(id) else { return };
        hands.dark = true;
        for number in self.those(id) {
            self.waits(number, "dark");
        }
    }

    fn lights(&mut self, id: &str) {
        if !self.hands.get_mut(id).is_some_and(|hands| std::mem::take(&mut hands.dark)) {
            return;
        }
        for number in self.those(id) {
            let watch = self.watches.get_mut(&number).unwrap();
            if watch.waits == Some("dark")
                && let Some(screen) = watch.screen.clone()
            {
                watch.waits = None;
                self.tell_watch(number, screen);
            }
        }
    }

    /// The numbers of those who watch it.
    fn those(&self, id: &str) -> Vec<u32> {
        self.watches.iter().filter(|(_, watch)| watch.device == id).map(|(&number, _)| number).collect()
    }

    /// Begins what is wanted and can be, and ends what nobody wants.
    fn settle(&mut self) {
        let now = Instant::now();
        let mut numbers: Vec<u32> = self.watches.keys().copied().collect();
        numbers.sort_unstable();
        for number in numbers {
            let watch = &self.watches[&number];
            let (id, how) = (watch.device.clone(), watch.how);
            if watch.begun || watch.again.is_some_and(|at| now < at) {
                continue;
            }
            // It is tried now. What cannot be yet says itself when it can.
            self.watches.get_mut(&number).unwrap().again = None;
            let Some(device) = self.apple.iter().chain(&self.android).find(|one| one.id == id) else {
                // The list may not be there yet.
                if self.known() {
                    self.tell_watch(number, J::obj().with("is", "ended").with("why", "There is no such device any more."));
                    self.watches.remove(&number);
                }
                continue;
            };
            let (state, system) = (device.state, device.system);
            if !state.runs() {
                self.waits(number, if state == State::Stopping { "stopping" } else { "off" });
                continue;
            }
            if state == State::Starting {
                self.waits(number, "starting");
            }
            match (system, how) {
                (System::Ios, How::Map) => self.waits(number, "fault"),
                (System::Ios, _) => {
                    if self.host.is_some() {
                        self.begin_watch(number);
                    }
                }
                (System::Android, _) => {
                    if self.has_link(&id) {
                        self.look_at(&id);
                        if self.hands[&id].dark {
                            self.waits(number, "dark");
                        } else if self.hands[&id].shape.is_some() {
                            self.show_emulator(number);
                        }
                    }
                }
            }
        }
        // An emulator writes no pictures for nobody.
        let watched: HashSet<&str> = self.watches.values().map(|watch| watch.device.as_str()).collect();
        let idle: Vec<String> = self.hands.iter().filter(|(id, hands)| hands.looking && !watched.contains(id.as_str())).map(|(id, _)| id.clone()).collect();
        for id in idle {
            let hands = self.hands.get_mut(&id).unwrap();
            (hands.looking, hands.shape, hands.dark) = (false, None, false);
            if let Some(link) = hands.link.clone() {
                let _ = link.look(false, &id, &self.events);
            }
            if self.mapped.remove(&id).is_some()
                && let Some(host) = &self.host
            {
                host.say(&J::obj().with("do", "unmap").with("name", id));
            }
        }
    }

    /// Has the program for a Mac show it, by a layer or by pictures.
    fn begin_watch(&mut self, number: u32) {
        let (Some(host), Some(watch)) = (&self.host, self.watches.get_mut(&number)) else { return };
        (watch.begun, watch.again, watch.screen) = (true, None, None);
        host.say(
            &J::obj()
                .with("do", "watch")
                .with("watch", u64::from(number))
                .with("name", watch.device.as_str())
                .with("as", if watch.how == How::Layer { "layer" } else { "h264" })
                .with("edge", u64::from(watch.fit.edge()))
                .with("rate", u64::from(watch.rate))
                .with("bits", u64::from(watch.flow.bits())),
        );
    }

    fn picture(&mut self, number: u32, picture: Vec<u8>) {
        let now = Instant::now();
        let Some(watch) = self.watches.get_mut(&number) else { return };
        // A recorder cannot be asked to wait: what it writes does.
        if watch.recorder.is_some() && (watch.flow.is_full() || !watch.held.is_empty()) {
            watch.held.push_back(picture);
            if watch.held.len() > 40 {
                self.record(number, true);
            }
            return;
        }
        self.send_picture(number, &picture, now);
    }

    fn send_picture(&mut self, number: u32, picture: &[u8], now: Instant) {
        let Some(watch) = self.watches.get_mut(&number) else { return };
        if let Some(which) = wire::number(picture) {
            watch.flow.sent(which, picture.len(), now);
            watch.last = which;
        }
        watch.waits = watch.waits.filter(|why| *why == "dark");
        if let Some(client) = self.clients.get(&watch.client) {
            let _ = client.to.send(wire::picture(watch.own, picture));
        }
    }

    fn seen(&mut self, number: u32, seen: u64) {
        let now = Instant::now();
        let Some(watch) = self.watches.get_mut(&number) else { return };
        watch.flow.seen(seen, now);
        if watch.recorder.is_none() {
            if let Some(shape) = watch.screen.as_ref().and_then(|told| Some((told.num("width")?, told.num("height")?))) {
                // One that begins, or stands still, has said nothing of it yet.
                let bits = if watch.flow.is_narrow() { watch.flow.bits() } else { watch.bits };
                watch.fit.fits(shape, bits, watch.rate, now);
            }
            if let Some(host) = &self.host {
                host.word(format!("saw {number} {seen} {} {} {}", watch.flow.room(), watch.flow.bits(), watch.fit.edge()));
            }
            return;
        }
        while let Some(watch) = self.watches.get_mut(&number)
            && !watch.flow.is_full()
            && let Some(picture) = watch.held.pop_front()
        {
            self.send_picture(number, &picture, now);
        }
    }

    // --- Apple's ---

    fn begin_host(&mut self) {
        if host::program().is_none() {
            if cfg!(target_os = "macos") && self.apple_why.is_none() {
                self.apple_why = Some("This Moonship cannot show simulators: its helper for them is missing.".into());
            }
            return;
        }
        match Host::begin(self.developer.as_deref(), &self.events) {
            Ok(host) => self.host = Some(host),
            Err(why) => self.apple_why = Some(format!("The simulators cannot be shown: {why}")),
        }
    }

    fn host_gone(&mut self) {
        self.host = None;
        self.mapped.clear();
        let now = Instant::now();
        self.faults.retain(|at| now.duration_since(*at) < Duration::from_secs(60));
        self.faults.push(now);
        for watch in self.watches.values_mut().filter(|watch| watch.how != How::Map && watch.recorder.is_none()) {
            watch.begun = false;
        }
        // One that ends each time it is begun is left alone for a while.
        let wait = [0, 300, 1000, 3000, 10_000][self.faults.len().saturating_sub(1).min(4)];
        self.host_again = Some(now + Duration::from_millis(wait));
        if self.faults.len() > 4 {
            let numbers: Vec<u32> = self.watches.keys().copied().collect();
            numbers.into_iter().for_each(|number| self.waits(number, "fault"));
        }
    }

    fn host_says(&mut self, told: J) {
        let number = told.num("watch").unwrap_or(0.) as u32;
        match told.str("is").unwrap_or_default() {
            "hello" => {
                if self.developer.is_some() {
                    self.apple_why = (!told.flag("simulators")).then(|| told.str("why").filter(|why| !why.is_empty()).unwrap_or("Xcode’s simulators are not there.").to_owned());
                }
                // Its list comes right after it, where there is one.
                self.apple_known |= self.apple_why.is_some();
                // Those that were shown before it ended.
                let ids: Vec<String> = self.hands.iter().filter(|(_, hands)| hands.looking).map(|(id, _)| id.clone()).collect();
                ids.iter().for_each(|id| self.map(id));
                self.changed();
                // And what was to be done with others.
                let waiting: Vec<(u64, J)> = self.hands.values_mut().flat_map(|hands| std::mem::take(&mut hands.waiting)).collect();
                waiting.into_iter().for_each(|(client, told)| self.asked(client, told));
            }
            "devices" => {
                self.apple = told.arr("devices").iter().filter_map(apple::device).collect();
                self.apple_known = true;
                self.changed();
            }
            "screen" => {
                let Some(watch) = self.watches.get_mut(&number) else { return };
                let mut told = told;
                watch.waits = None;
                let id = watch.device.clone();
                let hands = self.hands.entry(id.clone()).or_default();
                if id.starts_with("avd:") {
                    told.set("quarter", u64::from(hands.shape.unwrap_or_default().quarter));
                    told.set("points", J::Arr(vec![J::Num(hands.points.0), J::Num(hands.points.1)]));
                } else {
                    hands.is_as(&told);
                    hands.black = told.flag("night");
                    hands.dark &= hands.black;
                }
                let dark = hands.dark;
                self.watches.get_mut(&number).unwrap().screen = Some(told.clone());
                self.tell_watch(number, told);
                if dark {
                    self.waits(number, "dark");
                }
                self.prepares(&id);
                self.says_again(&id);
            }
            "night" => {
                let id = told.str("name").unwrap_or_default().to_owned();
                let Some(hands) = self.hands.get_mut(&id) else { return };
                hands.black = told.flag("now");
                if !hands.black {
                    return self.lights(&id);
                }
                // A page can be black as well.
                let (Some(developer), events) = (self.developer.clone(), self.events.clone()) else { return };
                beside("devices-night", move || {
                    if apple::asleep(&developer, &id) {
                        let _ = events.send(Event::Night(id));
                    }
                });
            }
            "ended" => {
                let Some(watch) = self.watches.get_mut(&number) else { return };
                watch.begun = false;
                if told.flag("soon") {
                    watch.again = Some(Instant::now() + Duration::from_millis(350));
                } else if told.flag("off") {
                    self.waits(number, "off");
                } else {
                    self.tell_watch(number, told);
                    self.watches.remove(&number);
                }
            }
            _ => {}
        }
    }

    /// The part that runs inside one, begun before anybody needs it.
    fn begin_guest(&mut self, id: &str) {
        let Some(device) = self.apple.iter().find(|one| one.id == id && one.state == State::On) else { return };
        let watch = device.form == Form::Watch;
        let hands = self.hands.entry(id.to_owned()).or_default();
        if hands.guest.is_some() || hands.deaf.is_some() {
            return;
        }
        let Some(developer) = &self.developer else { return };
        match self.parts.get(&watch) {
            Some(Some(program)) => match Guest::begin(developer, id, program, &self.events) {
                Ok(guest) => hands.guest = Some(guest),
                Err(why) => {
                    let why = format!("It takes no touches: {why}");
                    self.refuse(id, &why);
                }
            },
            Some(None) => {}
            None => {
                let Some(host) = self.host.clone() else { return };
                self.parts.insert(watch, None);
                let (path, events) = (self.folder.join(if watch { "guest-watch" } else { "guest-phone" }), self.events.clone());
                beside("devices-part", move || {
                    let asked = J::obj().with("do", "guest").with("path", path.to_string_lossy().into_owned()).with("of", if watch { "watch" } else { "phone" });
                    let _ = events.send(Event::Part(watch, host.ask(asked, Duration::from_secs(10)).map(|_| path)));
                });
            }
        }
    }

    fn guest_said(&mut self, id: &str, number: u64, told: &J) {
        let Some(hands) = self.hands.get_mut(id).filter(|hands| hands.guest.as_ref().is_some_and(|guest| guest.number == number)) else { return };
        match told.str("is").unwrap_or_default() {
            "ready" => {
                hands.ready = true;
                self.prepares(id);
                self.says_again(id);
            }
            "failed" => {
                let why = told.str("why").unwrap_or("It takes no touches.").to_owned();
                hands.deaf = Some(why.clone());
                self.refuse(id, &why);
                self.tell_list();
            }
            "hinge" => {
                hands.hinge = told.num("degrees").map(|degrees| degrees as u32);
                // It is told a hundred times a second while it moves.
                if !self.later.iter().any(|(_, what)| matches!(what, Later::List)) {
                    self.later.push((Instant::now() + FOLDS, Later::List));
                }
            }
            _ => {}
        }
    }

    /// Has the part inside it make a finger for its display, which takes a
    /// moment, before somebody has one there.
    fn prepares(&mut self, id: &str) {
        let Some(hands) = self.hands.get_mut(id).filter(|hands| hands.ready && !hands.display.is_empty() && hands.display != hands.prepared) else { return };
        hands.prepared = hands.display.clone();
        let line = format!("screen {}", hands.display);
        self.guest_says(id, line);
    }

    fn guest_says(&self, id: &str, line: String) {
        if let Some(guest) = self.hands.get(id).and_then(|hands| hands.guest.as_ref()) {
            guest.says(line);
        }
    }

    // --- Google's ---

    /// Whether its channel is open. Where it is not, it is being opened.
    fn has_link(&mut self, id: &str) -> bool {
        let runs = self.state(id).is_some_and(State::runs);
        // It may have been ended and begun again between two looks.
        match self.hands.get(id).and_then(|hands| hands.link.as_ref()).map(|link| link.is_open()) {
            Some(true) => return true,
            Some(false) => self.unlink(id),
            None => {}
        }
        let hands = self.hands.entry(id.to_owned()).or_default();
        if hands.linking || !runs {
            return false;
        }
        let Some(sdk) = self.sdk.clone() else { return false };
        hands.linking = true;
        let (id, folder, events) = (id.to_owned(), self.folder.clone(), self.events.clone());
        beside("devices-link", move || {
            let found = emulator::running(Some(&sdk.avds)).into_iter().find(|one| one.id() == id).ok_or_else(|| "The emulator has ended.".to_owned());
            let link = found.and_then(|found| Link::new(&found, &sdk, &folder, &events));
            let _ = events.send(Event::Linked(id, link));
        });
        false
    }

    fn linked(&mut self, id: &str, link: Result<Arc<Link>, String>) {
        let hands = self.hands.entry(id.to_owned()).or_default();
        hands.linking = false;
        match link {
            Ok(link) => {
                hands.link = Some(link.clone());
                let (id, events) = (id.to_owned(), self.events.clone());
                if self.android.iter().any(|one| one.id == id && one.form == Form::Foldable) {
                    let id = id.clone();
                    let link = link.clone();
                    beside("devices-hinge", move || drop(events.send(Event::Hinge(id, link.hinge()))));
                }
                self.asks_rounds(&id);
                self.settle();
                self.says_again(&id);
            }
            Err(why) => {
                let numbers: Vec<u32> = self.watches.iter().filter(|(_, watch)| watch.device == id).map(|(&number, _)| number).collect();
                for number in numbers {
                    self.watches.get_mut(&number).unwrap().again = Some(Instant::now() + Duration::from_secs(3));
                    self.tell_watch(number, J::obj().with("is", "waits").with("why", "fault").with("told", why.as_str()));
                }
                self.refuse(id, &why);
            }
        }
    }

    /// Has it write its pictures, where it does not yet.
    fn look_at(&mut self, id: &str) {
        let Some(hands) = self.hands.get_mut(id) else { return };
        let Some(link) = hands.link.clone().filter(|_| !hands.looking) else { return };
        match link.look(true, id, &self.events) {
            Ok(()) => hands.looking = true,
            Err(why) => self.refuse(id, &why),
        }
    }

    /// Tells the program for a Mac what an emulator's pictures are now.
    fn map(&mut self, id: &str) {
        let (Some(host), Some(hands)) = (&self.host, self.hands.get(id)) else { return };
        let (Some(link), Some(shape)) = (&hands.link, hands.shape) else { return };
        host.say(&J::obj().with("do", "map").with("name", id).with("path", link.picture.to_string_lossy().into_owned()).with("width", u64::from(shape.width)).with("height", u64::from(shape.height)).with("corners", hands.corners(shape.width)));
        host.word(format!("drew {id}"));
        self.mapped.insert(id.to_owned(), shape);
    }

    /// Shows one who looks an emulator whose pictures come.
    fn show_emulator(&mut self, number: u32) {
        let watch = &self.watches[&number];
        let (id, how) = (watch.device.clone(), watch.how);
        let Some(shape) = self.hands[&id].shape else { return };
        match how {
            How::Map => {
                let path = self.hands[&id].link.as_ref().map(|link| link.picture.to_string_lossy().into_owned()).unwrap_or_default();
                let told = J::obj().with("is", "screen").with("path", path).with("width", u64::from(shape.width)).with("height", u64::from(shape.height)).with("turn", 0u64).with("quarter", u64::from(shape.quarter)).with("corners", self.hands[&id].corners(shape.width));
                let watch = self.watches.get_mut(&number).unwrap();
                (watch.begun, watch.again, watch.waits, watch.screen) = (true, None, None, Some(told.clone()));
                self.tell_watch(number, told);
            }
            _ if self.host.is_some() => {
                if self.mapped.get(&id) != Some(&shape) {
                    self.map(&id);
                }
                self.begin_watch(number);
            }
            How::H264 => self.record(number, false),
            How::Layer => self.waits(number, "fault"),
        }
    }

    /// Begins the emulator's own encoder for one who looks, anew where it is
    /// turned or where the line does not carry what it writes.
    fn record(&mut self, number: u32, lighter: bool) {
        let Some(watch) = self.watches.get_mut(&number) else { return };
        let Some((link, shape)) = self.hands.get(&watch.device).and_then(|hands| Some((hands.link.clone()?, hands.shape?))) else { return };
        let Some(sdk) = &self.sdk else { return };
        let bits = if lighter { (watch.bits / 4 * 3).min(watch.flow.bits()).max(600_000) } else { watch.bits };
        watch.fit.is_for((shape.width.into(), shape.height.into()), bits, watch.rate);
        let size = record::size(shape, watch.fit.edge());
        let recorder = Recorder::new(sdk.adb(), link.serial.clone(), number, size, bits, watch.last, self.events.clone());
        let watch = self.watches.get_mut(&number).unwrap();
        (watch.begun, watch.again, watch.waits, watch.bits) = (true, None, None, bits);
        watch.held.clear();
        watch.flow = Flow::new(watch.rate, bits, Instant::now());
        match recorder {
            Ok(recorder) => {
                watch.recorder = Some(recorder);
                let corners = self.hands[&watch.device].corners(size.0);
                let told = J::obj().with("is", "screen").with("width", u64::from(size.0)).with("height", u64::from(size.1)).with("turn", 0u64).with("quarter", u64::from(shape.quarter)).with("corners", corners);
                watch.screen = Some(told.clone());
                self.tell_watch(number, told);
            }
            Err(_) => self.waits(number, "fault"),
        }
    }

    fn emulator_says(&mut self, id: &str, said: emulator::Said) {
        let numbers = self.those(id);
        match said {
            emulator::Said::Painted(None) => self.falls_dark(id),
            emulator::Said::Painted(Some(shape)) => {
                let scale = self.scale(id);
                let hands = self.hands.get_mut(id).unwrap();
                let other = hands.shape != Some(shape);
                let first = hands.shape.is_none();
                hands.is_shaped(shape, scale);
                if self.mapped.contains_key(id) && other {
                    self.map(id);
                } else if let Some(host) = self.host.as_ref().filter(|_| self.mapped.contains_key(id)) {
                    host.word(format!("drew {id}"));
                }
                for number in numbers {
                    let watch = &self.watches[&number];
                    let (begun, how, recorded) = (watch.begun, watch.how, watch.recorder.is_some());
                    if !begun || first || other && (how == How::Map || recorded) {
                        self.show_emulator(number);
                    }
                    if how == How::Map {
                        self.tell_watch(number, J::obj().with("is", "drew"));
                    }
                }
                self.lights(id);
                self.says_again(id);
            }
            emulator::Said::Ended(why) => {
                let hands = &self.hands[id];
                let never = hands.looking && hands.shape.is_none() && !hands.dark;
                self.unlink(id);
                // One that never shows anything would be asked again at once,
                // without an end.
                if let Some(why) = why.filter(|_| never) {
                    self.linked(id, Err(why));
                }
            }
        }
    }

    /// Asks how round its screens are, which the picture does not say. Android
    /// knows it only once it is up.
    fn asks_rounds(&self, id: &str) {
        let up = self.state(id) == Some(State::On);
        let (Some(hands), Some(sdk)) = (self.hands.get(id).filter(|_| up), &self.sdk) else { return };
        let Some(link) = hands.link.clone().filter(|_| hands.rounds.is_none()) else { return };
        let (id, adb, events) = (id.to_owned(), sdk.adb(), self.events.clone());
        beside("devices-rounds", move || drop(events.send(Event::Rounds(id, link.rounds(&adb)))));
    }

    fn is_round(&mut self, id: &str, rounds: Vec<Round>) {
        let Some(hands) = self.hands.get_mut(id).filter(|_| !rounds.is_empty()) else { return };
        if hands.rounds.replace(rounds.clone()) == Some(rounds) || hands.shape.is_none() {
            return;
        }
        // Those who look are told of it as of any other change of the screen.
        if self.mapped.contains_key(id) {
            self.map(id);
        }
        let own: Vec<u32> = self.watches.iter().filter(|(_, watch)| watch.device == id && watch.begun && (watch.how == How::Map || watch.recorder.is_some())).map(|(&number, _)| number).collect();
        for number in own {
            let width = self.watches[&number].screen.as_ref().and_then(|screen| screen.num("width")).unwrap_or(0.) as u32;
            let corners = self.hands[id].corners(width);
            let watch = self.watches.get_mut(&number).unwrap();
            if let Some(screen) = &mut watch.screen {
                screen.set("corners", corners);
                let told = screen.clone();
                self.tell_watch(number, told);
            }
        }
    }

    fn unlink(&mut self, id: &str) {
        if let Some(hands) = self.hands.get_mut(id) {
            (hands.link, hands.looking, hands.shape, hands.dark, hands.wheel, hands.known) = (None, false, None, false, None, None);
            hands.fingers.clear();
            hands.keys.clear();
        }
        if self.mapped.remove(id).is_some()
            && let Some(host) = &self.host
        {
            host.say(&J::obj().with("do", "unmap").with("name", id));
        }
        for watch in self.watches.values_mut().filter(|watch| watch.device == id) {
            // It may have ended, or only let go of the channel.
            (watch.begun, watch.recorder, watch.again) = (false, None, Some(Instant::now() + Duration::from_millis(500)));
        }
        self.looked = None;
    }

    // --- Both ---

    /// The list has changed: some may be up now, and some have ended.
    fn changed(&mut self) {
        let states: HashMap<String, State> = self.apple.iter().chain(&self.android).map(|one| (one.id.clone(), one.state)).collect();
        let ended: Vec<String> = self.hands.keys().filter(|id| !states.get(*id).copied().is_some_and(State::runs)).cloned().collect();
        for id in ended {
            self.unlink(&id);
            let hands = self.hands.get_mut(&id).unwrap();
            (hands.guest, hands.ready, hands.known, hands.deaf, hands.hinge, hands.held, hands.rounds) = (None, false, None, None, None, None, None);
            hands.prepared.clear();
            hands.users.clear();
            self.refuse(&id, "The device was shut down.");
            if !states.contains_key(&id) {
                self.hands.remove(&id);
            }
        }
        for watch in self.watches.values_mut().filter(|watch| !states.get(&watch.device).copied().is_some_and(State::runs)) {
            watch.begun = false;
        }
        self.settle();
        let watched: Vec<String> = self.watches.values().map(|watch| watch.device.clone()).collect();
        watched.iter().for_each(|id| self.begin_guest(id));
        let linked: Vec<String> = self.hands.iter().filter(|(_, hands)| hands.link.is_some()).map(|(id, _)| id.clone()).collect();
        linked.iter().for_each(|id| self.asks_rounds(id));
        self.tell_list();
    }

    /// Everything that was to be said to it and could not be.
    fn says_again(&mut self, id: &str) {
        let Some(device) = self.apple.iter().chain(&self.android).find(|one| one.id == id) else { return };
        let system = device.system;
        let Some(hands) = self.hands.get_mut(id) else { return };
        let ready = match system {
            System::Ios => hands.known.is_some() && (hands.ready || hands.deaf.is_some()),
            System::Android => hands.link.is_some(),
        };
        if ready && !hands.waiting.is_empty() {
            for (client, told) in std::mem::take(&mut hands.waiting) {
                self.asked(client, told);
            }
        }
    }

    fn refuse(&mut self, id: &str, why: &str) {
        let Some(hands) = self.hands.get_mut(id) else { return };
        for (client, told) in std::mem::take(&mut hands.waiting) {
            self.answer(client, told.num("ask"), Err(why.to_owned()));
        }
    }

    fn refuse_all(&mut self, why: &str) {
        let ids: Vec<String> = self.hands.keys().cloned().collect();
        ids.iter().for_each(|id| self.refuse(id, why));
    }

    /// Whether what is known of its screen is how it is now: it is told so
    /// where somebody looks, and else it was asked a moment ago.
    fn sees(&self, id: &str) -> bool {
        let Some(hands) = self.hands.get(id) else { return false };
        hands.known.is_some_and(|at| at.elapsed() < FRESH)
            || hands.looking && hands.shape.is_some()
            || self.watches.values().any(|watch| watch.device == id && watch.begun && watch.screen.is_some() && !id.starts_with("avd:"))
    }

    fn asks_about(&mut self, id: &str, system: System) {
        let host = self.host.clone();
        let hands = self.hands.entry(id.to_owned()).or_default();
        if hands.asking {
            return;
        }
        let (own, events) = (id.to_owned(), self.events.clone());
        match (system, host, hands.link.clone()) {
            (System::Ios, Some(host), _) => {
                hands.asking = true;
                beside("devices-about", move || {
                    // Its screen is not there the moment it begins.
                    let mut told = Err(String::new());
                    for _ in 0..20 {
                        told = host.ask(J::obj().with("do", "about").with("name", own.as_str()), Duration::from_secs(5));
                        if told.is_ok() {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(300));
                    }
                    let _ = events.send(Event::About(own, told.map(About::Apple)));
                });
            }
            (System::Android, _, Some(link)) => {
                hands.asking = true;
                beside("devices-about", move || drop(events.send(Event::About(own, link.shape().map(About::Google)))));
            }
            // It is asked once that is there again.
            _ => {}
        }
    }

    /// What a hand does. It waits where the device is not ready for it, and
    /// comes here again.
    fn hand(&mut self, client: u64, id: &str, told: J) {
        let ask = told.num("ask");
        let Some(device) = self.apple.iter().chain(&self.android).find(|one| one.id == id) else {
            return self.answer(client, ask, Err("There is no such device any more.".into()));
        };
        let (system, form) = (device.system, device.form);
        if !device.state.runs() {
            let why = format!("{} is off.", device.name);
            return self.answer(client, ask, Err(why));
        }
        let what = told.str("do").unwrap_or_default().to_owned();
        // What goes by a place has to know how the screen is held now, and
        // what is told of the screen as well.
        let placed = matches!(what.as_str(), "touch" | "scroll" | "turn" | "about");
        let by_guest = what != "about" && (what != "turn" || form == Form::Foldable);
        let ready = match system {
            System::Ios => {
                self.begin_guest(id);
                let hands = self.hands.entry(id.to_owned()).or_default();
                if let Some(why) = hands.deaf.clone().filter(|_| by_guest) {
                    return self.answer(client, ask, Err(why));
                }
                let (ready, known) = (hands.ready || !by_guest, hands.known.is_some());
                let known = if placed { self.sees(id) } else { known };
                if !known {
                    self.asks_about(id, system);
                }
                known && ready
            }
            System::Android => {
                let (linked, known) = (self.has_link(id), !placed || self.sees(id));
                if linked && !known {
                    self.asks_about(id, system);
                }
                linked && known
            }
        };
        if !ready {
            let hands = self.hands.get_mut(id).unwrap();
            // A finger that nobody could follow is not played after minutes.
            if hands.waiting.len() < 400 {
                hands.waiting.push((client, told));
            }
            return;
        }
        let number = |key: &str| told.num(key).unwrap_or(0.);
        if what == "about" {
            let hands = &self.hands[id];
            let known = J::obj().with("width", hands.points.0).with("height", hands.points.1).with("quarter", u64::from(hands.quarter));
            return self.answer(client, ask, Ok(known));
        }
        let done: Result<(), String> = match what.as_str() {
            "touch" => {
                let fingers: Vec<[f64; 4]> = told.arr("at").iter().filter_map(|one| if let [which, phase, x, y] = one.as_arr() { Some([which.as_num()?, phase.as_num()?, x.as_num()?, y.as_num()?]) } else { None }).collect();
                let late = told.num("when").and_then(|when| Some(self.clients.get_mut(&client)?.late.of(when, Instant::now())));
                self.touch(client, id, &fingers, late);
                Ok(())
            }
            "scroll" => {
                self.scroll(client, id, [number("x"), number("y"), number("dx"), number("dy")], told.flag("end"));
                Ok(())
            }
            "key" => {
                self.key(client, id, number("usage") as u32, told.flag("down"));
                Ok(())
            }
            "text" => {
                self.text(id, system, told.str("text").unwrap_or_default());
                Ok(())
            }
            "press" => self.press(id, system, told.str("button").unwrap_or_default(), told.get("down").map(|down| *down == J::Bool(true))),
            "turn" => match self.turn(id, system, form, &told) {
                // Nearly all that is on a large screen turns with it, and an
                // Android is seen as it is held.
                Ok(to) if ask.is_some() && form == Form::Phone && system == System::Ios => {
                    let now = Instant::now();
                    self.later.push((now + TURNS / 10, Later::Turned(client, ask, id.to_owned(), to, now + TURNS)));
                    return;
                }
                done => done.map(drop),
            },
            _ => match told.get("to") {
                Some(J::Num(degrees)) => {
                    self.fold(id, system, degrees.clamp(0., 180.));
                    Ok(())
                }
                Some(J::Str(word)) => match word.as_str() {
                    "open" | "half" | "closed" => {
                        self.fold(id, system, if word == "open" { 180. } else if word == "half" { 100. } else { 0. });
                        Ok(())
                    }
                    other => Err(format!("“{other}” is not a way to fold it. Say open, half, closed or how many degrees.")),
                },
                _ => Err("Say open, half, closed or how many degrees.".into()),
            },
        };
        self.answer(client, ask, done.map(|()| J::obj()));
    }

    /// Fingers, each with its number, what it does (0 down, 1 moved, 2 up)
    /// and where it is in the picture as it stands upright.
    fn touch(&mut self, client: u64, id: &str, all: &[[f64; 4]], late: Option<f64>) {
        let Some(hands) = self.hands.get_mut(id) else { return };
        let mut line = format!("touch {}", hands.display);
        let mut fingers = Vec::new();
        for &[which, phase, x, y] in all {
            let (which, x, y) = (which.clamp(0., 9.) as u32, x.clamp(0., 1.), y.clamp(0., 1.));
            if phase >= 2. {
                hands.fingers.remove(&which);
            } else {
                hands.fingers.insert(which, (client, x, y));
            }
            let (rx, ry) = raw(x, y, hands.quarter);
            // A wheel has no edge to come over, wherever the pointer is.
            let over = phase < 1. && which != WHEEL && over_the_edge(x, y, hands.points);
            line.push_str(&format!(" {which} {} {rx:.5} {ry:.5}", if over { 3 } else { phase.clamp(0., 2.) as u32 }));
            fingers.push(Finger { which, down: phase < 2., x, y });
        }
        if fingers.is_empty() {
            return;
        }
        if let Some(late) = late.filter(|&late| late >= 0.5) {
            line.push_str(&format!(" {late:.1}"));
        }
        match hands.link.clone() {
            Some(link) => link.does(Order::Touch(fingers)),
            None => self.guest_says(id, line),
        }
    }

    /// A wheel or two fingers on a trackpad: one finger that goes over the
    /// glass as far as they do. `end` lets it go as it moves, and the device
    /// goes on by itself.
    fn scroll(&mut self, client: u64, id: &str, [x, y, dx, dy]: [f64; 4], end: bool) {
        let now = Instant::now();
        let on = self.hands.get(id).and_then(|hands| hands.wheel.as_ref()).map(|wheel| (wheel.x, wheel.y));
        if dx != 0. || dy != 0. {
            let (mut fx, mut fy) = on.unwrap_or((x.clamp(0.04, 0.96), y.clamp(0.04, 0.96)));
            if on.is_none() {
                self.touch(client, id, &[[f64::from(WHEEL), 0., fx, fy]], None);
            }
            let (nx, ny) = (fx + dx, fy + dy);
            if !(0.01..=0.99).contains(&nx) || !(0.01..=0.99).contains(&ny) {
                // It has come to the edge: lifted there, and put down again
                // where there is room to go on.
                self.touch(client, id, &[[f64::from(WHEEL), 1., nx.clamp(0.01, 0.99), ny.clamp(0.01, 0.99)]], None);
                self.touch(client, id, &[[f64::from(WHEEL), 2., nx.clamp(0.01, 0.99), ny.clamp(0.01, 0.99)]], None);
                (fx, fy) = (if dx.abs() > dy.abs() { if dx > 0. { 0.1 } else { 0.9 } } else { fx }, if dy.abs() >= dx.abs() { if dy > 0. { 0.2 } else { 0.8 } } else { fy });
                self.touch(client, id, &[[f64::from(WHEEL), 0., fx, fy]], None);
            } else {
                (fx, fy) = (nx, ny);
                self.touch(client, id, &[[f64::from(WHEEL), 1., fx, fy]], None);
            }
            if let Some(hands) = self.hands.get_mut(id) {
                hands.wheel = Some(Wheel { client, x: fx, y: fy, until: now + RESTS });
            }
        }
        if end {
            self.lift(id);
        }
    }

    fn lift(&mut self, id: &str) {
        if let Some(wheel) = self.hands.get_mut(id).and_then(|hands| hands.wheel.take()) {
            self.touch(wheel.client, id, &[[f64::from(WHEEL), 2., wheel.x, wheel.y]], None);
        }
    }

    fn key(&mut self, client: u64, id: &str, usage: u32, down: bool) {
        let Some(hands) = self.hands.get_mut(id) else { return };
        if down {
            hands.keys.insert(usage, client);
        } else {
            hands.keys.remove(&usage);
        }
        match hands.link.clone() {
            Some(link) => link.does(Order::Key { usage, down }),
            None => self.guest_says(id, format!("key {usage} {}", u8::from(down))),
        }
    }

    fn text(&mut self, id: &str, system: System, text: &str) {
        if system == System::Android {
            if let Some(link) = self.hands.get(id).and_then(|hands| hands.link.clone()) {
                link.does(Order::Text(text.to_owned()));
            }
            return;
        }
        // A new line is the key for it, and a line is one of what is said.
        for (n, line) in text.replace("\r\n", "\n").split(['\n', '\r']).enumerate() {
            if n > 0 {
                self.guest_says(id, "key 40 1".into());
                self.guest_says(id, "key 40 0".into());
            }
            if !line.is_empty() {
                self.guest_says(id, format!("text {line}"));
            }
        }
    }

    fn press(&mut self, id: &str, system: System, button: &str, down: Option<bool>) -> Result<(), String> {
        let now = Instant::now();
        if system == System::Android {
            let key = match button {
                "home" => "GoHome",
                "back" => "GoBack",
                "switcher" | "recents" => "AppSwitch",
                "lock" | "power" => "Power",
                "volumeup" => "AudioVolumeUp",
                "volumedown" => "AudioVolumeDown",
                other => return Err(format!("“{other}” is not a button of an Android device. It has home, back, switcher, lock, volumeup and volumedown.")),
            };
            let Some(link) = self.hands.get(id).and_then(|hands| hands.link.clone()) else { return Ok(()) };
            link.does(Order::Press { key, down: down.unwrap_or(true) });
            if down.is_none() {
                self.later.push((now + PRESS, Later::Press(id.to_owned(), key, false)));
            }
            return Ok(());
        }
        // By their numbers in USB HID, all of them on one page.
        let (usage, times) = match button {
            "home" => (64, 1),
            // As it was on those that had a button for it.
            "switcher" | "recents" => (64, 2),
            "lock" | "power" => (48, 1),
            "volumeup" => (233, 1),
            "volumedown" => (234, 1),
            other => return Err(format!("“{other}” is not a button of a simulator. It has home, switcher, lock, volumeup and volumedown.")),
        };
        if let Some(down) = down {
            self.guest_says(id, format!("press 12 {usage} {}", u8::from(down)));
            return Ok(());
        }
        for time in 0..times {
            let at = now + 2 * PRESS * time;
            for (after, down) in [(Duration::ZERO, 1), (PRESS, 0)] {
                self.later.push((at + after, Later::Guest(id.to_owned(), format!("press 12 {usage} {down}"))));
            }
        }
        Ok(())
    }

    /// Says how it is held from now on.
    fn turn(&mut self, id: &str, system: System, form: Form, told: &J) -> Result<u32, String> {
        let hands = self.hands.get_mut(id).ok_or("The device was shut down.")?;
        // The inner screen of one that is open is built in on its side.
        let now = hands.held.unwrap_or(if form == Form::Foldable { 0 } else { hands.quarter });
        let to = match told.get("to") {
            Some(J::Num(quarter)) => *quarter as u32 % 4,
            Some(J::Str(word)) => match word.as_str() {
                "right" => turned(now, 1, form),
                "left" => turned(now, 3, form),
                "upright" | "portrait" => 0,
                "landscape" => 3,
                "rotate" if now % 2 == 0 => 3,
                "rotate" => 0,
                other => return Err(format!("“{other}” is not a way to hold it. Say left, right, portrait or landscape.")),
            },
            _ => return Err("Say left, right, portrait or landscape.".into()),
        };
        hands.held = Some(to);
        if system == System::Android {
            if let Some(link) = hands.link.clone() {
                link.does(Order::Turn(to));
                link.turned(to, id, &self.events);
            }
            return Ok(to);
        }
        // As UIDeviceOrientation has it: 1 upright, 2 on its head, 3 with its
        // top to the left and 4 with it to the right.
        let held = [1, 4, 2, 3][to as usize];
        if form == Form::Foldable {
            self.guest_says(id, format!("pose {held}"));
            return Ok(to);
        }
        let host = self.host.clone().ok_or("The simulators cannot be reached now.")?;
        host.say(&J::obj().with("do", "turn").with("name", id).with("to", u64::from(held as u32)));
        Ok(to)
    }

    fn fold(&mut self, id: &str, system: System, degrees: f64) {
        let Some(hands) = self.hands.get_mut(id) else { return };
        if system == System::Ios {
            self.guest_says(id, format!("hinge {degrees}"));
            return;
        }
        if let Some(link) = hands.link.clone() {
            link.does(Order::Hinge(degrees));
            hands.hinge = Some(degrees as u32);
            self.tell_list();
        }
    }
}

/// How it is held after one more quarter, one clockwise or three. A phone is
/// not used on its head.
fn turned(from: u32, by: u32, form: Form) -> u32 {
    let to = (from + by) % 4;
    if to == 2 && form == Form::Phone { (to + by) % 4 } else { to }
}

fn beside(name: &str, what: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name(name.into()).spawn(what);
}

/// Looks for emulators each time that it is asked to, once for all who asked
/// in the meantime.
fn look(asked: &Receiver<()>, events: &Sender<Event>) {
    let mut sdk = None;
    let mut found: Option<Instant> = None;
    while asked.recv().is_ok() {
        let asks = 1 + asked.try_iter().count() as u32;
        // One that is installed later is found as well, though not at once.
        if sdk.is_none() && found.is_none_or(|at| at.elapsed() > Duration::from_secs(20)) {
            sdk = Sdk::find();
            found = Some(Instant::now());
        }
        let devices = sdk.as_ref().map(|sdk| sdk.devices(&emulator::running(Some(&sdk.avds)))).unwrap_or_default();
        if events.send(Event::Avds(sdk.clone(), devices, asks)).is_err() {
            break;
        }
    }
}

/// Waits until a device that was begun is up.
fn up(with: &With, device: &Device, folder: &Path) -> Result<(), String> {
    let until = Instant::now() + Duration::from_secs(240);
    if device.system == System::Ios {
        return with.developer.as_deref().map_or(Ok(()), |developer| apple::up(developer, &device.id));
    }
    let name = device.id.strip_prefix("avd:").unwrap_or(&device.id);
    loop {
        match emulator::running(with.sdk.as_ref().map(|sdk| sdk.avds.as_path())).into_iter().find(|one| one.name == name) {
            Some(one) if one.booted => return Ok(()),
            None => return Err(emulator::why(&folder.join(format!("{name}.log")))),
            _ if Instant::now() > until => return Err(format!("{} takes unusually long to start.", device.name)),
            _ => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

/// Whether a finger that comes down there, in the picture as it stands
/// upright, comes from outside: a swipe home, to the other apps, to what is
/// above. A real screen feels that and marks it, for its system to take it.
fn over_the_edge(x: f64, y: f64, (wide, high): (f64, f64)) -> bool {
    wide.min(high) > 300. && [x * wide, (1. - x) * wide, y * high, (1. - y) * high].iter().any(|from| *from < EDGE)
}

#[cfg(test)]
mod tests {
    use super::super::device::tests::device;
    use super::*;

    fn keep() -> (Keep, Receiver<Event>) {
        let folder = std::env::temp_dir().join(format!("ms-devices-keep-{}", std::process::id()));
        let (events, heard) = mpsc::channel();
        let (looks, _) = mpsc::channel();
        let keep = Keep {
            events,
            folder,
            developer: None,
            host: None,
            faults: Vec::new(),
            host_again: None,
            apple: vec![device("A", "Work", State::On), device("B", "Other", State::Off)],
            apple_known: true,
            apple_why: None,
            parts: HashMap::new(),
            sdk: None,
            sdk_known: true,
            android: Vec::new(),
            looks,
            looked: Some(Instant::now()),
            clients: HashMap::new(),
            lists: Vec::new(),
            made: Vec::new(),
            out: 0,
            alone: None,
            watches: HashMap::new(),
            next: 1,
            hands: HashMap::new(),
            mapped: HashMap::new(),
            later: Vec::new(),
            told: String::new(),
            over: false,
        };
        (keep, heard)
    }

    fn come(keep: &mut Keep, number: u64) -> Receiver<Vec<u8>> {
        let (to, said) = mpsc::channel();
        keep.hears(Event::Come(number, to));
        said.recv().unwrap();
        said
    }

    fn next(said: &Receiver<Vec<u8>>) -> J {
        let frame = said.recv_timeout(crate::patience::PATIENCE).unwrap();
        let Some(Said::Json(told)) = wire::read(&mut frame.as_slice()).unwrap() else { panic!("a picture") };
        told
    }

    #[test]
    fn whoever_follows_hears_of_each_change_and_nobody_twice_of_the_same() {
        let (mut keep, _heard) = keep();
        let (one, two) = (come(&mut keep, 1), come(&mut keep, 2));
        keep.asked(1, J::parse(r#"{"do":"follow"}"#).unwrap());
        assert_eq!(next(&one).arr("devices").len(), 2);
        keep.asked(2, J::parse(r#"{"do":"use","device":"A","terminal":76,"ask":4}"#).unwrap());
        assert_eq!(next(&two).num("answer"), Some(4.));
        assert_eq!(next(&one).arr("devices")[0].arr("users"), [J::Num(76.)]);
        keep.tell_list();
        assert!(one.try_recv().is_err() && two.try_recv().is_err());
    }

    #[test]
    fn whoever_makes_one_hears_of_it_when_it_is_there_to_be_started() {
        let (mut keep, _heard) = keep();
        let one = come(&mut keep, 1);
        let asked = Asked::Create { name: "New".into(), kind: "k".into(), system: None };
        keep.hears(Event::Did { client: 1, ask: Some(5.), asked, result: Ok(J::obj().with("id", "N")) });
        keep.ticks(Instant::now());
        assert!(one.try_recv().is_err());
        keep.apple.push(device("N", "New", State::Off));
        keep.ticks(Instant::now());
        let told = next(&one);
        assert_eq!((told.num("answer"), told.str("id")), (Some(5.), Some("N")));
    }

    #[test]
    fn who_looks_at_one_that_is_off_is_told_so_and_stays_until_it_is_gone() {
        let (mut keep, _heard) = keep();
        let one = come(&mut keep, 1);
        keep.asked(1, J::parse(r#"{"do":"watch","watch":3,"device":"B","as":"layer"}"#).unwrap());
        let told = next(&one);
        assert_eq!((told.str("is"), told.num("watch"), told.str("why")), (Some("waits"), Some(3.), Some("off")));
        keep.apple.remove(1);
        keep.changed();
        assert_eq!(next(&one).str("is"), Some("ended"));
        assert!(keep.watches.is_empty());
    }

    #[test]
    fn a_touch_goes_where_the_display_has_it_and_a_wheel_moves_a_finger_until_it_rests() {
        assert_eq!(raw(0.25, 0.1, 0), (0.25, 0.1));
        assert_eq!(raw(0.25, 0.1, 1), (0.1, 0.75));
        assert_eq!(raw(0.25, 0.1, 2), (0.75, 0.9));
        assert_eq!(raw(0.25, 0.1, 3), (0.9, 0.25));
        let phone = (402., 874.);
        assert!(over_the_edge(0.5, 0.98, phone) && over_the_edge(0.01, 0.5, phone) && over_the_edge(1., 0.5, phone) && over_the_edge(0.3, 0., phone));
        assert!(!over_the_edge(0.5, 0.97, phone) && !over_the_edge(0.06, 0.5, phone));
        assert!(!over_the_edge(0.5, 1., (208., 248.)), "a watch goes home by its crown");
        let (mut keep, _heard) = keep();
        keep.hands.insert("A".into(), Hands { known: Some(Instant::now()), ready: true, ..Hands::default() });
        keep.scroll(1, "A", [0.5, 0.5, 0., 0.1], false);
        let at = |keep: &Keep| keep.hands["A"].fingers.get(&WHEEL).map(|&(_, x, y)| (x, (y * 100.).round() / 100.));
        assert_eq!(at(&keep), Some((0.5, 0.6)));
        // Over the edge it begins again where there is room.
        keep.scroll(1, "A", [0.5, 0.5, 0., 0.45], false);
        assert_eq!(at(&keep), Some((0.5, 0.2)));
        keep.ticks(Instant::now() + RESTS);
        assert_eq!(at(&keep), None);
        keep.scroll(1, "A", [0.5, 0.5, 0., -0.1], false);
        keep.gone(1);
        assert_eq!(at(&keep), None, "whoever goes leaves no finger behind");
    }

    #[test]
    fn a_phone_goes_round_without_its_head_down_and_a_tablet_with_it() {
        let round = |by: u32, form: Form| (0..4).scan(0, |at, _| { *at = turned(*at, by, form); Some(*at) }).collect::<Vec<_>>();
        assert_eq!(round(1, Form::Phone), [1, 3, 0, 1]);
        assert_eq!(round(3, Form::Phone), [3, 1, 0, 3]);
        assert_eq!(round(1, Form::Tablet), [1, 2, 3, 0]);
    }

    #[test]
    fn what_cannot_be_done_is_answered_at_once() {
        let (mut keep, _heard) = keep();
        let one = come(&mut keep, 1);
        let mut why = |text: &str| {
            keep.asked(1, J::parse(text).unwrap());
            next(&one).str("failed").unwrap().to_owned()
        };
        assert_eq!(why(r#"{"do":"touch","device":"B","at":[[0,0,0.5,0.5]],"ask":1}"#), "Other is off.");
        assert_eq!(why(r#"{"do":"apps","device":"C","ask":2}"#), "There is no such device any more.");
        assert_eq!(why(r#"{"do":"sing","device":"A","ask":3}"#), "This Moonship does not know that.");
        assert_eq!(why(r#"{"do":"launch","device":"A","ask":4}"#), "“app” is missing.");
    }
}

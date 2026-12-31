//! The simulators and emulators of a computer as a window knows them: the
//! line to the one process there that has them (`crate::devices`), what that
//! told, and what was asked of it. How they look and what a press on them does
//! is in `window/devices.rs`.
use super::connection::Connection;
use crate::chat::js::J;
use crate::devices::device::Device;
use crate::devices::glance::{self, Glance};
use crate::devices::mp4::Film;
use crate::devices::wire::{self, Encoded, Said};
use desktop::glass::Shows;
use desktop::window::Waker;
use std::collections::HashMap;
use std::io::{BufReader, Write};
use std::net::Shutdown;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How long until a line that broke is tried again.
const AGAIN: Duration = Duration::from_secs(3);
/// How often a window looks whether anything runs, while no line is open.
const LOOK: Duration = Duration::from_secs(4);

enum Told {
    Open,
    Said(J),
    Ended(String),
}

/// Where the encoded pictures of one watch go: to a screen, or into a film.
enum Sink {
    Screen(Shows),
    Film(Filming),
}

struct Filming {
    path: PathBuf,
    film: Option<Film>,
    /// The time of its last picture, and when that came.
    last: Option<(u64, Instant)>,
    failed: Option<String>,
}

type Sinks = Arc<Mutex<HashMap<u32, Sink>>>;

/// The line to the devices of a computer. It ends with this.
struct Line {
    to: Sender<Vec<u8>>,
    told: Receiver<Told>,
    sinks: Sinks,
}

impl Line {
    fn open(route: &Connection, waker: Waker) -> Self {
        let ((to, frames), (tell, told)) = (mpsc::channel::<Vec<u8>>(), mpsc::channel());
        let sinks = Sinks::default();
        let (route, into) = (route.clone(), sinks.clone());
        // Where no thread begins, `tell` is gone, which is said as any end.
        let _ = std::thread::Builder::new().name("devices-line".into()).spawn(move || {
            let why = runs(&route, frames, &into, &tell, &waker).err().map_or_else(|| ENDED.to_owned(), |why| why.to_string());
            let _ = tell.send(Told::Ended(why));
            waker.wake();
        });
        Self { to, told, sinks }
    }

    fn say(&self, told: &J) {
        let _ = self.to.send(wire::json(told));
    }

    fn sinks(&self) -> std::sync::MutexGuard<'_, HashMap<u32, Sink>> {
        self.sinks.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

const ENDED: &str = "Moonship’s part for simulators and emulators has ended.";

/// Comes to the devices of a computer and tells all that they say, until
/// either side has enough.
fn runs(route: &Connection, frames: Receiver<Vec<u8>>, sinks: &Sinks, tell: &Sender<Told>, waker: &Waker) -> std::io::Result<()> {
    let stream = if route.remote() { route.devices()? } else { crate::devices::connect()? };
    let out = Arc::new(Mutex::new(stream.try_clone()?));
    let says = out.clone();
    // It ends as the window lets go of the line, and has the other end too.
    std::thread::Builder::new().name("devices-asks".into()).spawn(move || {
        let end = says.lock().unwrap_or_else(PoisonError::into_inner).try_clone();
        for frame in frames {
            if says.lock().unwrap_or_else(PoisonError::into_inner).write_all(&frame).is_err() {
                break;
            }
        }
        let _ = end.map(|end| end.shutdown(Shutdown::Both));
    })?;
    let mut goes = tell.send(Told::Open).is_ok();
    waker.wake();
    let mut from = BufReader::with_capacity(1 << 16, stream);
    while goes && let Some(said) = wire::read(&mut from)? {
        match said {
            Said::Picture(watch, bytes) => {
                let Some(picture) = Encoded::unpack(&bytes) else { continue };
                let fine = match sinks.lock().unwrap_or_else(PoisonError::into_inner).get_mut(&watch) {
                    Some(Sink::Screen(shows)) => shows.next(&picture.setup, &picture.units),
                    Some(Sink::Film(filming)) => filming.takes(&picture),
                    None => continue,
                };
                let of = |what: &str| wire::json(&J::obj().with("do", what).with("watch", u64::from(watch)).with("number", picture.number));
                let mut out = out.lock().unwrap_or_else(PoisonError::into_inner);
                out.write_all(&of("ack"))?;
                if !fine {
                    out.write_all(&of("whole"))?;
                }
            }
            Said::Json(told) => {
                // A film is as large as the screen it is of, which can turn.
                if let Some(watch) = told.num("watch")
                    && let Some(Sink::Film(filming)) = sinks.lock().unwrap_or_else(PoisonError::into_inner).get_mut(&(watch as u32))
                {
                    if told.str("is") == Some("screen") {
                        filming.is_of(told.num("width").unwrap_or(0.) as u32, told.num("height").unwrap_or(0.) as u32);
                    }
                    if told.str("is") != Some("ended") {
                        continue;
                    }
                }
                goes = tell.send(Told::Said(told)).is_ok();
                waker.wake();
            }
        }
    }
    Ok(())
}

impl Filming {
    fn is_of(&mut self, width: u32, height: u32) {
        match &mut self.film {
            Some(film) => film.turned(width, height),
            None if self.failed.is_none() => match Film::new(&self.path, width, height) {
                Ok(film) => self.film = Some(film),
                Err(why) => self.failed = Some(why.to_string()),
            },
            None => {}
        }
    }

    fn takes(&mut self, picture: &Encoded) -> bool {
        if let Some(film) = &mut self.film {
            if let Err(why) = film.add(picture) {
                (self.failed, self.film) = (Some(why.to_string()), None);
            }
            self.last = Some((picture.micros, Instant::now()));
        }
        true
    }

    fn end(self) -> Result<PathBuf, String> {
        if let Some(why) = self.failed {
            return Err(why);
        }
        let (Some(film), Some((micros, at))) = (self.film.filter(|film| !film.is_empty()), self.last) else {
            let _ = std::fs::remove_file(&self.path);
            return Err("Nothing was recorded.".into());
        };
        film.end(micros + at.elapsed().as_micros() as u64).map_err(|why| why.to_string())?;
        Ok(self.path)
    }
}

/// Whether there are devices of one system, and what is missing where there
/// are none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Able {
    pub able: bool,
    pub why: String,
}

impl Able {
    fn read(told: Option<&J>) -> Self {
        let told = told.unwrap_or(&J::Null);
        Self { able: told.flag("able"), why: told.str("why").unwrap_or_default().to_owned() }
    }
}

/// What came that the window has to do something about.
pub enum News {
    /// Of a watch of this window: its screen, that it waits, or its end.
    Watch(u32, J),
    /// An agent asks for a device to be shown: its Terminal, and which.
    Show(Option<u32>, String),
    /// What was asked is answered.
    Answer(Asked, Result<J, String>),
    /// The list came, in which something is another way.
    List,
    /// All that was watched is watched no more: the line is another one.
    Anew,
}

/// What the window asked, to know what the answer is of.
#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    /// Nothing is said where it went well; `Told` says these words then.
    Quiet,
    Told(String),
    Settings(String),
    Apps(String),
    /// An app went from this device: the page of its apps is read again.
    Uninstalled(String),
    Kinds,
    Created,
    Picture { path: PathBuf, keeps: bool },
    /// The text is in the device's clipboard, and goes in where it types.
    Pasted(String),
    Copied,
    /// It is held another way: what is open on it may stay as it was.
    Turned,
    /// What a form said.
    Slip,
}

/// The devices of the computer in front.
#[derive(Default)]
pub struct Side {
    route: Option<Connection>,
    line: Option<Line>,
    again: Option<Instant>,
    /// Why there is no line, once there was to be one.
    pub failed: Option<String>,
    pub list: Vec<Device>,
    /// Whether the list has come.
    pub known: bool,
    pub ios: Able,
    pub android: Able,
    asks: HashMap<u64, Asked>,
    count: u64,
    watches: u32,
    /// What the last look found, and when it was.
    glance: Option<Glance>,
    looks: Option<Receiver<Option<Glance>>>,
    looked: Option<Instant>,
}

impl Side {
    /// These are of another computer now. Whether they were not.
    pub fn is_of(&mut self, route: &Connection) -> bool {
        if self.route.as_ref().is_some_and(|known| known.same(route)) {
            return false;
        }
        *self = Self { route: Some(route.clone()), ..Self::default() };
        true
    }

    pub fn remote(&self) -> bool {
        self.route.as_ref().is_some_and(Connection::remote)
    }

    /// Whether this computer has what devices need, or some that run.
    pub fn there(&self) -> bool {
        self.glance.as_ref().is_some_and(|glance| glance.able) || self.ios.able || self.android.able
    }

    /// The devices that run, by the line where there is one.
    pub fn running(&self) -> Vec<String> {
        match &self.glance {
            Some(glance) if !self.known => glance.running.clone(),
            _ => self.list.iter().filter(|one| one.state.runs()).map(|one| one.id.clone()).collect(),
        }
    }

    pub fn device(&self, id: &str) -> Option<&Device> {
        self.list.iter().find(|one| one.id == id)
    }

    /// Looks whether anything runs, now and then, as long as no line tells of
    /// it. Whether something is another way than it was.
    pub fn glances(&mut self, waker: &Waker) -> bool {
        let Some(route) = self.route.clone() else { return false };
        let mut other = false;
        if let Some(looks) = &self.looks {
            match looks.try_recv() {
                Ok(glance) => {
                    self.looks = None;
                    if glance.is_some() && self.glance != glance {
                        (self.glance, other) = (glance, true);
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => self.looks = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.line.is_none() && self.looks.is_none() && self.looked.is_none_or(|at| at.elapsed() >= LOOK) {
            let (tell, looks) = mpsc::channel();
            let waker = waker.clone();
            let begun = std::thread::Builder::new().name("devices-glance".into()).spawn(move || {
                let _ = tell.send(if route.remote() { route.glance() } else { Some(glance::look()) });
                waker.wake();
            });
            self.looks = begun.is_ok().then_some(looks);
            self.looked = Some(Instant::now());
        }
        other
    }

    /// Whether another process of this computer has the devices in use, so
    /// that a line to it begins nothing.
    pub fn kept(&self) -> bool {
        self.glance.as_ref().is_some_and(|glance| glance.kept)
    }

    pub fn is_open(&self) -> bool {
        self.line.is_some()
    }

    /// Has a line, where there is none, and is told of every change.
    pub fn opens(&mut self, waker: &Waker) {
        let Some(route) = &self.route else { return };
        if self.line.is_some() || self.again.is_some_and(|at| at > Instant::now()) {
            return;
        }
        let line = Line::open(route, waker.clone());
        line.say(&J::obj().with("do", "follow"));
        self.line = Some(line);
    }

    /// Lets go of the line. The devices go on.
    pub fn closes(&mut self) {
        (self.line, self.known) = (None, false);
        self.asks.clear();
        self.looked = None;
    }

    pub fn tries_again(&mut self) {
        (self.again, self.failed) = (None, None);
    }

    pub fn say(&self, told: &J) {
        if let Some(line) = &self.line {
            line.say(told);
        }
    }

    /// What fingers do, and when that was where it goes over a line, which
    /// may bring much of it at once.
    pub fn touch(&self, told: J) {
        static BEGUN: LazyLock<Instant> = LazyLock::new(Instant::now);
        self.say(&if self.remote() { told.with("when", BEGUN.elapsed().as_secs_f64() * 1000.) } else { told });
    }

    /// One thing that a device is to do now.
    pub fn tell(&self, what: &str, device: &str) -> J {
        J::obj().with("do", what).with("device", device)
    }

    pub fn ask(&mut self, told: J, asked: Asked) {
        self.count += 1;
        self.asks.insert(self.count, asked);
        self.say(&told.with("ask", self.count));
    }

    pub fn asks_for(&self, asked: &Asked) -> bool {
        self.asks.values().any(|one| one == asked)
    }

    /// A number for one more watch.
    pub fn watch(&mut self) -> u32 {
        self.watches += 1;
        self.watches
    }

    /// The pictures of a watch go there.
    pub fn shows(&self, watch: u32, shows: Shows) {
        if let Some(line) = &self.line {
            line.sinks().insert(watch, Sink::Screen(shows));
        }
    }

    pub fn unwatch(&self, watch: u32) {
        if let Some(line) = &self.line {
            line.sinks().remove(&watch);
            line.say(&J::obj().with("do", "unwatch").with("watch", u64::from(watch)));
        }
    }

    /// Begins a film of a device's screen, and says the number of its watch.
    pub fn films(&mut self, device: &str, path: &Path) -> u32 {
        let watch = self.watch();
        if let Some(line) = &self.line {
            line.sinks().insert(watch, Sink::Film(Filming { path: path.to_owned(), film: None, last: None, failed: None }));
            line.say(&J::obj().with("do", "watch").with("watch", u64::from(watch)).with("device", device).with("as", "h264").with("edge", 1920u64).with("bits", 12_000_000u64));
        }
        watch
    }

    /// Ends it: where it is, or why there is none.
    pub fn filmed(&self, watch: u32) -> Result<PathBuf, String> {
        let sink = self.line.as_ref().and_then(|line| line.sinks().remove(&watch));
        self.unwatch(watch);
        match sink {
            Some(Sink::Film(filming)) => filming.end(),
            _ => Err("The recording was cut off.".into()),
        }
    }

    /// Takes in what came, and says what of it the window has to do something
    /// about.
    pub fn tends(&mut self, waker: &Waker) -> Vec<News> {
        let mut news = Vec::new();
        let Some(line) = &self.line else { return news };
        let mut ended = None;
        loop {
            match line.told.try_recv() {
                Ok(Told::Open) => self.failed = None,
                Ok(Told::Said(told)) => {
                    if let Some(ask) = told.num("answer") {
                        if let Some(asked) = self.asks.remove(&(ask as u64)) {
                            let answer = told.str("failed").map(str::to_owned);
                            news.push(News::Answer(asked, answer.map_or(Ok(told), Err)));
                        }
                        continue;
                    }
                    match told.str("is") {
                        Some("devices") => {
                            self.list = told.arr("devices").iter().filter_map(Device::read).collect();
                            (self.ios, self.android) = (Able::read(told.get("ios")), Able::read(told.get("android")));
                            self.known = true;
                            news.push(News::List);
                        }
                        Some("show") => news.extend(told.str("device").map(|device| News::Show(told.num("terminal").map(|id| id as u32), device.to_owned()))),
                        Some(_) => news.extend(told.num("watch").map(|watch| News::Watch(watch as u32, told.clone()))),
                        None => {}
                    }
                }
                Ok(Told::Ended(why)) => {
                    ended = Some(why);
                    break;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    ended = Some(ENDED.into());
                    break;
                }
            }
        }
        if let Some(why) = ended {
            // It is tried again by itself: as after an update, whose new
            // process takes the place of the old one.
            self.closes();
            (self.failed, self.again) = (Some(why), Some(Instant::now() + AGAIN));
            waker.wake_after(AGAIN + Duration::from_millis(20));
            news.push(News::Anew);
        }
        news
    }
}

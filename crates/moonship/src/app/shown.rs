//! What the windows of this App show of the browser of each computer, told to
//! the Core of that (ADR-0073, `core::pages`). It has the list of its pages,
//! wherever they are drawn, and gives each the number its agents know it by.
//! So a connection is kept with each Core that is connected here, this
//! computer's too. Over it goes which pages there are and which Terminals a
//! person uses here; and over it comes what an agent there wants of a page,
//! and what other windows show.
//!
//! All of this is the App's, for all its windows, and is seen to in the main
//! one. Whatever waits for a computer does so on a thread of its own.
use super::connection::Connection;
use super::door::Door;
use crate::chat::js::J;
use crate::sys::Waits as _;
use crate::update::Version;
use crate::wire::{self, Reply, Request};
use desktop::window::{View, Waker};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{self, Write};
use std::net::Shutdown;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

/// A page that does nothing but change its title does not keep a line busy.
const EVERY: Duration = Duration::from_millis(250);
/// The same Terminal is used again and again: that is told once in so long.
const USED: Duration = Duration::from_secs(1);
/// How long until a connection that broke is made anew, and until a computer
/// is asked again whose Moonship knew nothing of this.
const AGAIN: Duration = Duration::from_secs(1);
const LATER: Duration = Duration::from_secs(60);
/// More than this comes to whoever asked over a connection of its own.
const LARGE: usize = 64 << 10;
/// What a page may answer at most.
const WHOLE: usize = 64 << 20;

/// A page this App shows, as the list that has it tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The browser's own number for it.
    pub number: u32,
    pub title: String,
    pub url: String,
    /// The Terminal it was opened from, and its workspace.
    pub terminal: u32,
    pub workspace: String,
    /// The person's alone.
    pub private: bool,
    pub typed: bool,
    /// The computer whose browser it is in, as the list calls it, and the
    /// profile's id there.
    pub computer: String,
    pub profile: String,
}

/// A page that another window shows, as its computer's Core tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct There {
    /// The number its Core has for it.
    pub number: u32,
    pub terminal: u32,
    pub title: String,
    pub url: String,
    pub workspace: String,
    /// The profile it is in, by its id on that computer.
    pub profile: String,
    /// Something was typed in it, which stays there.
    pub typed: bool,
    /// Where that window is, and whether that is its own computer.
    pub window: String,
    pub here: bool,
    /// Its computer sleeps, or has no way here.
    pub away: bool,
}

impl There {
    pub fn read(row: &J) -> There {
        let text = |key: &str| row.str(key).unwrap_or_default().to_owned();
        let number = |key: &str| row.num(key).unwrap_or_default() as u32;
        There { number: number("page"), terminal: number("terminal"), title: text("title"), url: text("url"), workspace: text("workspace"), profile: text("profile"), typed: row.flag("typed"), window: text("window"), here: row.flag("here"), away: row.flag("away") }
    }
}

/// What the Core of a computer has for the windows here.
#[derive(Debug, PartialEq)]
pub enum Word {
    /// An agent in this Terminal there wants something of a page, and who that
    /// is (`browser_agents::Asker`): nothing where the Core there is of before
    /// that.
    Asks { call: u32, terminal: u32, args: Vec<String>, who: Vec<u8> },
    /// Another window has this page now, or a person closed it there: it goes
    /// here.
    Taken(u32),
    /// This page of another window comes here, from that address.
    Open(There),
    /// Which pages other windows show is other than before.
    Theirs,
    /// The Core knows this window from now on, or does not any more.
    Stands(bool),
    Number(u32, u32),
    Others(Vec<There>),
}

/// How the connection with a Core stands.
const ASKS: u8 = 0;
const KNOWN: u8 = 1;
/// The Moonship there is of before this.
const OLDER: u8 = 2;
const BROKE: u8 = 3;

struct Line {
    route: Connection,
    /// The Moonship its way ended at as it began.
    ends_at: Option<Version>,
    says: mpsc::Sender<Vec<u8>>,
    stands: Arc<AtomicU8>,
    /// All there is was told since it stands.
    told: bool,
    /// Since when it does not.
    over: Option<Instant>,
    /// What was asked over it in the last minutes, and over those before it:
    /// one that is asked again is not done again.
    calls: Calls,
    /// The one it takes the place of, which goes once this one stands: until
    /// then the Core asks over that, and an agent there is never told that
    /// this window is away.
    before: Option<Box<Line>>,
}

type Calls = Arc<Mutex<Vec<u32>>>;

impl Line {
    fn stands(&self) -> u8 {
        self.stands.load(Ordering::Acquire)
    }

    fn say(&self, words: &[&str], payload: Vec<u8>) {
        let _ = self.says.send(said(words, payload));
    }

    /// The one that the Core hears: this, or the one before it as long as this
    /// does not stand.
    fn standing(mut self) -> Option<Box<Line>> {
        if self.stands() == KNOWN { Some(Box::new(self)) } else { self.before.take().filter(|before| before.stands() == KNOWN) }
    }

    /// The same, where that was told all there is.
    fn hears(&self) -> Option<&Line> {
        let before = || self.before.as_deref().filter(|before| before.told && before.stands() == KNOWN);
        Some(self).filter(|line| line.told).or_else(before)
    }

    /// Whether the way goes to a newer Moonship by now, as that computer was
    /// updated. This one goes on over the way of before, which stays for as
    /// long as it does.
    fn left_behind(&self, now: Option<Version>) -> bool {
        self.ends_at.zip(now).is_some_and(|(before, now)| now > before)
    }
}

/// After what it still has to say, its connection ends.
impl Drop for Line {
    fn drop(&mut self) {
        let _ = self.says.send(Vec::new());
    }
}

fn said(words: &[&str], payload: Vec<u8>) -> Vec<u8> {
    Request::Browser { words: words.iter().map(|word| (*word).to_owned()).collect(), payload }.encode()
}

struct Page {
    computer: String,
    row: String,
    /// The number the Core of its computer has for it, once that is another
    /// one than here.
    number: Option<u32>,
    /// What that was told last, and when.
    told: Option<(String, Instant)>,
}

type Heard = Arc<Mutex<Vec<(String, Word)>>>;

#[derive(Default)]
struct Shown {
    /// This run of the App, the computer it is on, and what that is called:
    /// empty until there is somebody to tell.
    run: String,
    device: String,
    name: String,
    lines: HashMap<String, Line>,
    /// The computers whose Core knows of pages, also while they are away.
    knows: HashSet<String>,
    /// By the browser's numbers.
    pages: BTreeMap<u32, Page>,
    /// When the person used each Terminal of a computer last, and when that
    /// was told: 0 for the window itself.
    used: HashMap<(String, u32), (Instant, Option<Instant>)>,
    heard: Heard,
    theirs: HashMap<String, Vec<There>>,
    /// The pages on their way here, and the window that asked for each.
    comes: HashMap<(String, u32), View>,
    doors: BTreeMap<String, Door>,
    /// The main window's, and when it wakes for what waits to be told.
    waker: Option<Waker>,
    wakes: Option<Instant>,
    /// Moonship quits, and each Core heard so: none is connected with again.
    /// What is due in the windows is still handled until the App has ended.
    left: bool,
}

thread_local! {
    static SHOWN: RefCell<Shown> = RefCell::default();
}

/// Looks something up in it or changes it, and nothing else: no window is
/// called.
fn with<R>(act: impl FnOnce(&mut Shown) -> R) -> R {
    SHOWN.with_borrow_mut(act)
}

/// Keeps a connection with the Core at the end of each of `ways`, and tells
/// each what is new. `waker` is the main window's.
pub fn tend(ways: &[(Connection, Option<Version>)], waker: Waker) {
    with(|shown| {
        shown.waker = Some(waker);
        shown.tend(ways);
    });
}

/// What the Cores had to say since, each by its computer's name.
pub fn hear() -> Vec<(String, Word)> {
    with(|shown| {
        let heard = std::mem::take(&mut *shown.heard.lock().unwrap_or_else(PoisonError::into_inner));
        heard.into_iter().filter_map(|(computer, word)| Some((computer.clone(), shown.takes_in(&computer, word)?))).collect()
    })
}

/// Whether a computer has a browser that is used here: its Moonship knows of
/// that, also while it is away.
pub fn knows(computer: &str) -> bool {
    with(|shown| shown.knows.contains(computer))
}

/// The pages of `computer` that other windows show.
pub fn theirs<R>(computer: &str, look: impl FnOnce(&[There]) -> R) -> R {
    with(|shown| look(shown.theirs.get(computer).map_or(&[], Vec::as_slice)))
}

/// Takes in what a list has of the pages in it.
pub fn tell(rows: Vec<Row>) {
    with(|shown| {
        rows.into_iter().for_each(|row| shown.row(row));
        shown.flush(Instant::now());
    });
}

/// The browser told that a page is gone.
pub fn gone(number: u32) {
    with(|shown| {
        let Some(page) = shown.pages.remove(&number) else { return };
        if let Some(line) = shown.lines.get(&page.computer).and_then(Line::hears) {
            line.say(&["gone", &number.to_string()], Vec::new());
        }
    });
}

/// Page `old` opened anew as `new`, in another profile of the same computer:
/// it keeps the number that its Core has for it, and an agent goes on with it.
/// This is told before the browser tells that the old one is gone.
pub fn turned(old: u32, new: u32) {
    with(|shown| {
        if shown.turns(old, new) {
            shown.flush(Instant::now());
        }
    });
}

/// A person uses a window onto a computer here, with these Terminals in it.
pub fn used(computer: &str, terminals: impl Iterator<Item = u32>) {
    with(|shown| {
        let now = Instant::now();
        let mut news = false;
        for terminal in std::iter::once(0).chain(terminals) {
            let (at, told) = shown.used.entry((computer.to_owned(), terminal)).or_insert((now, None));
            *at = now;
            news |= told.is_none_or(|told| now.saturating_duration_since(told) >= USED);
        }
        if news {
            shown.flush(now);
        }
    });
}

/// Has a page of `computer` come here, to the window `to`, that another one
/// shows. Whether that can be asked now.
pub fn take(computer: &str, number: u32, to: View) -> bool {
    with(|shown| {
        let Some(line) = shown.lines.get(computer).and_then(Line::hears) else { return false };
        line.say(&["take", &number.to_string()], Vec::new());
        shown.comes.insert((computer.to_owned(), number), to);
        true
    })
}

/// Has a page of `computer` closed that another window shows. Whether that can
/// be asked now.
pub fn close(computer: &str, number: u32) -> bool {
    with(|shown| {
        let line = shown.lines.get(computer).and_then(Line::hears);
        line.map(|line| line.say(&["close", &number.to_string()], Vec::new())).is_some()
    })
}

/// The window that asked for a page that comes here.
pub fn asked_by(computer: &str, number: u32) -> Option<View> {
    with(|shown| shown.comes.remove(&(computer.to_owned(), number)))
}

/// The page here that agents of `computer` know by `number`, where another
/// number is this browser's.
pub fn known_as(computer: &str, number: u32) -> Option<u32> {
    with(|shown| shown.pages.iter().find(|(_, page)| page.computer == computer && page.number == Some(number)).map(|(own, _)| *own))
}

/// A page here is the one its computer's Core has this number for.
pub fn is(page: u32, computer: &str, number: u32) {
    with(|shown| {
        shown.pages.insert(page, Page { computer: computer.to_owned(), row: String::new(), number: Some(number), told: None });
        // The Core hears that only now.
        if let Some(theirs) = shown.theirs.get_mut(computer) {
            theirs.retain(|there| there.number != number);
        }
    });
}

/// The port of the way out for the pages of the computer at the end of
/// `route`: from now on, if there was none.
pub fn port(route: &Connection) -> io::Result<u16> {
    with(|shown| {
        if let Some(door) = shown.doors.get(route.name()) {
            door.leads(route);
            return Ok(door.port());
        }
        let door = Door::open(route.clone())?;
        let port = door.port();
        shown.doors.insert(route.name().to_owned(), door);
        Ok(port)
    })
}

/// The computers that have one, each with its port.
pub fn doors() -> Vec<(String, u16)> {
    with(|shown| shown.doors.iter().map(|(name, door)| (name.clone(), door.port())).collect())
}

/// A computer was removed: nothing goes out by way of it any more, and it has
/// no browser here.
pub fn forget(computer: &str) {
    with(|shown| {
        shown.doors.remove(computer);
        shown.knows.remove(computer);
        shown.theirs.remove(computer);
        shown.lines.remove(computer);
    });
}

/// Who asked is answered by this, from any thread: over the connection there
/// is, and over the one before it while that is there as well. The Core hears
/// one of them, and the first answer.
pub struct Answers(Vec<(Connection, mpsc::Sender<Vec<u8>>)>);

/// None where the connection with that computer broke since.
pub fn answers(computer: &str) -> Option<Answers> {
    with(|shown| {
        let line = shown.lines.get(computer)?;
        Some(Answers(line.before.as_deref().into_iter().chain([line]).map(|line| (line.route.clone(), line.says.clone())).collect()))
    })
}

impl Answers {
    pub fn give(&self, call: u32, result: Result<Vec<u8>, String>) {
        let (well, told) = match result {
            Ok(told) => (true, told),
            Err(why) => (false, why.into_bytes()),
        };
        let call = call.to_string();
        if well && told.len() > LARGE && self.0.iter().any(|(route, _)| carry(route, &call, &told).is_ok()) {
            return;
        }
        let answer = said(&["answer", &call, if well { "0" } else { "1" }], told);
        for (_, says) in &self.0 {
            let _ = says.send(answer.clone());
        }
    }
}

/// A picture or a film goes over a connection of its own, where it stands in
/// nobody's way.
fn carry(route: &Connection, call: &str, told: &[u8]) -> io::Result<()> {
    let mut stream = route.stream(false)?;
    stream.writes_within(Some(Duration::from_secs(40)))?;
    stream.write_all(&said(&["carries", call], Vec::new()))?;
    for part in told.chunks(LARGE) {
        stream.write_all(&said(&["part"], part.to_vec()))?;
    }
    stream.write_all(&said(&["end"], Vec::new()))
}

/// Moonship quits: each Core hears that its pages here are gone with it.
pub fn leaves() {
    let mut lines: Vec<Line> = with(|shown| shown.lines.drain().map(|(_, line)| line).collect());
    let before: Vec<Line> = lines.iter_mut().filter_map(|line| line.before.take()).map(|line| *line).collect();
    lines.extend(before);
    let stands: Vec<Arc<AtomicU8>> = lines.iter().filter(|line| line.stands() == KNOWN).map(|line| line.stands.clone()).collect();
    lines.iter().for_each(|line| line.say(&["leaves"], Vec::new()));
    with(|shown| shown.left = true);
    // Each says that it heard it. Until then its connection stays: the link to
    // another computer would end with this App before the word is over it.
    let until = Instant::now() + Duration::from_millis(300);
    while stands.iter().any(|stands| stands.load(Ordering::Acquire) == KNOWN) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
}

impl Shown {
    fn tend(&mut self, ways: &[(Connection, Option<Version>)]) {
        if self.left {
            return;
        }
        let now = Instant::now();
        self.lines.retain(|_, line| ways.iter().any(|(way, _)| way.same(&line.route)));
        for (computer, line) in &mut self.lines {
            match line.stands() {
                OLDER => drop(self.knows.remove(computer)),
                BROKE if line.over.is_none() => (line.over, line.told) = (Some(now), false),
                _ => {}
            }
            if matches!(line.stands(), OLDER) && line.over.is_none() {
                line.over = Some(now);
            }
            if matches!(line.stands(), KNOWN | OLDER) || line.before.as_ref().is_some_and(|before| before.stands() != KNOWN) {
                line.before = None;
            }
        }
        for (way, ends_at) in ways.iter().filter(|(way, _)| !way.stale()) {
            let rests = |line: &Line| line.over.is_none_or(|since| now < since + if line.stands() == OLDER { LATER } else { AGAIN });
            if self.lines.get(way.name()).is_some_and(|line| rests(line) && !line.left_behind(*ends_at)) {
                continue;
            }
            let calls = self.lines.get(way.name()).map(|line| line.calls.clone()).unwrap_or_default();
            if let Some(mut line) = self.begin(way, calls) {
                line.before = self.lines.remove(way.name()).and_then(Line::standing);
                self.lines.insert(way.name().to_owned(), line);
            }
        }
        for (way, _) in ways {
            if let Some(door) = self.doors.get(way.name()) {
                door.leads(way);
            }
        }
        self.flush(now);
    }

    fn begin(&mut self, way: &Connection, calls: Calls) -> Option<Line> {
        let waker = self.waker.clone()?;
        if self.run.is_empty() {
            let mut run = [0; 8];
            crate::sys::random(&mut run).ok()?;
            let hex = |bytes: &[u8]| bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
            self.device = hex(&crate::bridge::installation().ok()?);
            self.name = crate::sys::host_name().map(|name| super::text_field::visible(name.split('.').next().unwrap_or_default())).filter(|name| !name.is_empty()).unwrap_or_else(|| "another computer".into());
            self.run = hex(&run);
        }
        let hello = said(&["window", &self.run, &self.device, &self.name, if way.remote() { "over" } else { "here" }], Vec::new());
        let (says, queue) = mpsc::channel();
        let stands = Arc::new(AtomicU8::new(ASKS));
        let (route, now, heard, own, asked) = (way.clone(), stands.clone(), self.heard.clone(), says.clone(), calls.clone());
        let talks = move || {
            let hears = |word: Word| {
                heard.lock().unwrap_or_else(PoisonError::into_inner).push((route.name().to_owned(), word));
                waker.wake();
            };
            let over = talk(&route, &hello, queue, &own, &now, &asked, &hears);
            if now.swap(over, Ordering::AcqRel) == KNOWN {
                hears(Word::Stands(false));
            }
            waker.wake();
            waker.wake_after(AGAIN + Duration::from_millis(5));
        };
        std::thread::Builder::new().name("pages".into()).spawn(talks).ok()?;
        Some(Line { route: way.clone(), ends_at: way.ends_at(), says, stands, told: false, over: None, calls, before: None })
    }

    /// What is for the windows of what a Core told. It has a say in the pages
    /// of its own computer's browser and in no others, whatever it tells.
    fn takes_in(&mut self, computer: &str, word: Word) -> Option<Word> {
        match word {
            // It is still open here as the Core tells, right behind this, that
            // another window shows it.
            Word::Taken(there) => {
                let page = self.pages.get_mut(&there).filter(|page| page.computer == computer)?;
                page.number = None;
                Some(word)
            }
            Word::Number(there, number) => {
                if let Some(page) = self.pages.get_mut(&there).filter(|page| page.computer == computer) {
                    page.number = Some(number);
                }
                None
            }
            Word::Others(mut theirs) => {
                let here = |number: u32| self.pages.values().any(|page| page.computer == computer && page.number == Some(number));
                theirs.retain(|there| !here(there.number));
                self.theirs.insert(computer.to_owned(), theirs);
                Some(Word::Theirs)
            }
            word => Some(word),
        }
    }

    fn turns(&mut self, old: u32, new: u32) -> bool {
        let Some(Page { computer, row, number: Some(number), .. }) = self.pages.get(&old) else { return false };
        let page = Page { computer: computer.clone(), row: row.clone(), number: Some(*number), told: None };
        self.pages.insert(new, page);
        true
    }

    fn row(&mut self, row: Row) {
        let computer = row.computer;
        let text = J::obj().with("title", row.title.as_str()).with("url", row.url.as_str()).with("terminal", u64::from(row.terminal)).with("workspace", row.workspace.as_str()).with("private", row.private).with("typed", row.typed).with("profile", row.profile.as_str()).text();
        match self.pages.get_mut(&row.number) {
            Some(page) if page.computer == computer => page.row = text,
            _ => {
                self.pages.insert(row.number, Page { computer, row: text, number: None, told: None });
            }
        }
    }

    /// Tells each Core what it does not know yet. The rest comes a moment
    /// later, with a wake.
    fn flush(&mut self, now: Instant) {
        let mut later: Option<Duration> = None;
        let mut waits = |since: Instant, every: Duration| {
            let left = (since + every).saturating_duration_since(now);
            if !left.is_zero() {
                later = Some(later.map_or(left, |other| other.min(left)));
            }
            !left.is_zero()
        };
        for (computer, line) in self.lines.iter_mut().filter(|(_, line)| line.stands() == KNOWN) {
            let anew = !std::mem::replace(&mut line.told, true);
            if anew {
                // Noted by whoever tells it first, as that is not always `tend`.
                self.knows.insert(computer.clone());
                // A Core of before that passes the word over.
                line.say(&["knows", "profiles"], Vec::new());
            }
            for ((_, terminal), (at, told)) in self.used.iter_mut().filter(|((of, _), _)| of == computer) {
                let news = anew || told.is_none_or(|told| *at > told);
                if !news || !anew && told.is_some_and(|told| waits(told, USED)) {
                    continue;
                }
                *told = Some(now);
                line.say(&["claim", &terminal.to_string(), &now.saturating_duration_since(*at).as_millis().to_string()], Vec::new());
            }
            for (there, page) in self.pages.iter_mut().filter(|(_, page)| page.computer == *computer && !page.row.is_empty()) {
                if !anew && page.told.as_ref().is_some_and(|(row, at)| *row == page.row || waits(*at, EVERY)) {
                    continue;
                }
                page.told = Some((page.row.clone(), now));
                line.say(&["page", &there.to_string(), &page.number.unwrap_or(0).to_string()], page.row.clone().into_bytes());
            }
            if anew {
                let there: Vec<String> = self.pages.iter().filter(|(_, page)| page.computer == *computer).map(|(there, _)| there.to_string()).collect();
                let words: Vec<&str> = std::iter::once("all").chain(there.iter().map(String::as_str)).collect();
                line.say(&words, Vec::new());
            }
        }
        self.wakes = self.wakes.filter(|at| *at > now);
        if let Some(later) = later
            && self.wakes.is_none_or(|at| at > now + later)
            && let Some(waker) = &self.waker
        {
            let later = later + Duration::from_millis(1);
            self.wakes = Some(now + later);
            waker.wake_after(later);
        }
    }
}

/// The connection with one Core, from its first word to its end: how it stands
/// then.
fn talk(route: &Connection, hello: &[u8], queue: mpsc::Receiver<Vec<u8>>, own: &mpsc::Sender<Vec<u8>>, stands: &Arc<AtomicU8>, calls: &Calls, hears: &impl Fn(Word)) -> u8 {
    let begun = || -> io::Result<Option<std::os::unix::net::UnixStream>> {
        let mut stream = route.stream(false)?;
        stream.reads_within(Some(Duration::from_secs(15)))?;
        stream.writes_within(Some(Duration::from_secs(15)))?;
        stream.write_all(hello)?;
        // One of before this says that it does not know the word, or ends.
        let known = match wire::receive(&mut stream, wire::MAX_FRAME) {
            Ok(reply) => Reply::decode(&reply) == Some(Reply::Done),
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => false,
            Err(e) => return Err(e),
        };
        stream.reads_within(None)?;
        Ok(known.then_some(stream))
    };
    let mut stream = match begun() {
        Ok(Some(stream)) => stream,
        Ok(None) => return OLDER,
        Err(_) => return BROKE,
    };
    let Ok(mut to) = stream.try_clone() else { return BROKE };
    let writes = move || {
        for frame in queue {
            if frame.is_empty() || to.write_all(&frame).is_err() {
                break;
            }
        }
        let _ = to.shutdown(Shutdown::Both);
    };
    if std::thread::Builder::new().name("pages-tells".into()).spawn(writes).is_err() {
        return BROKE;
    }
    stands.store(KNOWN, Ordering::Release);
    hears(Word::Stands(true));
    while let Ok(frame) = wire::receive(&mut stream, WHOLE) {
        let Some(Reply::Browser { words, payload }) = Reply::decode(&frame) else { continue };
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let number = |word: &str| word.parse::<u32>().unwrap_or(0);
        let row = || std::str::from_utf8(&payload).ok().and_then(J::parse);
        match words[..] {
            ["asks", call, terminal, ref args @ ..] => {
                let _ = own.send(said(&["took", call], Vec::new()));
                let call = number(call);
                let mut calls = calls.lock().unwrap_or_else(PoisonError::into_inner);
                if !calls.contains(&call) {
                    let old = calls.len().saturating_sub(255);
                    calls.drain(..old);
                    calls.push(call);
                    hears(Word::Asks { call, terminal: number(terminal), args: args.iter().map(|&arg| arg.to_owned()).collect(), who: payload });
                }
            }
            ["number", there, of] => hears(Word::Number(number(there), number(of))),
            ["taken", there] => hears(Word::Taken(number(there))),
            ["open", of] => {
                if let Some(row) = row() {
                    hears(Word::Open(There { number: number(of), ..There::read(&row) }));
                }
            }
            ["pages"] => {
                if let Some(J::Arr(rows)) = row() {
                    hears(Word::Others(rows.iter().map(There::read).filter(|row| row.number != 0).collect()));
                }
            }
            ["left"] => break,
            // A later Core may have more to say.
            _ => {}
        }
    }
    let _ = own.send(Vec::new());
    BROKE
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page of a browser, as the list that has it tells it.
    fn page(number: u32, computer: &str) -> Row {
        Row { number, title: "Orbit".into(), url: "http://localhost:3000/".into(), terminal: 1, workspace: "w1".into(), private: false, typed: false, computer: computer.into(), profile: String::new() }
    }

    #[test]
    fn a_computer_has_a_say_in_the_pages_of_its_own_browser_alone() {
        let mut shown = Shown::default();
        [page(4, "local"), page(5, "studio"), page(6, "attic")].into_iter().for_each(|row| shown.row(row));
        for (number, goes) in [(4, None), (5, Some(Word::Taken(5))), (6, None), (7, None)] {
            assert_eq!(shown.takes_in("studio", Word::Taken(number)), goes, "{number}");
        }
        shown.takes_in("studio", Word::Number(4, 40));
        shown.takes_in("studio", Word::Number(5, 50));
        assert_eq!([4, 5].map(|number| shown.pages[&number].number), [None, Some(50)]);
        // One that opens anew in another profile is the same to its computer.
        assert!(shown.turns(5, 8) && !shown.turns(4, 9) && !shown.turns(7, 9));
        assert!(shown.pages[&8].number == Some(50) && shown.pages[&8].told.is_none() && !shown.pages.contains_key(&9));
    }

    /// A line that stands so, and what is said over it.
    fn line(stands: u8) -> (Line, mpsc::Receiver<Vec<u8>>) {
        let (says, hears) = mpsc::channel();
        (Line { route: Connection::default(), ends_at: None, says, stands: Arc::new(AtomicU8::new(stands)), told: stands == KNOWN, over: None, calls: Calls::default(), before: None }, hears)
    }

    /// The Core of a computer asks over the line of before until the next one
    /// stands, however long that takes and however often it is tried: what it
    /// is told over that one is heard, and only then does it end.
    #[test]
    fn a_line_goes_once_the_one_in_its_place_stands() {
        let mut shown = Shown::default();
        let ((first, hears), (mut next, later)) = (line(KNOWN), line(ASKS));
        let (way, stands) = (next.route.clone(), next.stands.clone());
        next.before = first.standing();
        shown.lines.insert("studio".into(), next);
        let heard = |from: &mpsc::Receiver<Vec<u8>>| from.try_iter().map(|said| said.len()).collect::<Vec<_>>();
        shown.tend(&[(way.clone(), None)]);
        assert!(heard(&hears).is_empty() && shown.lines["studio"].hears().is_some_and(|line| line.before.is_none()));
        // The next one broke as it began: it is tried again, and this one goes
        // on meanwhile.
        stands.store(BROKE, Ordering::Release);
        shown.tend(&[(way.clone(), None)]);
        shown.lines.get_mut("studio").unwrap().hears().unwrap().say(&["gone", "5"], Vec::new());
        assert!(heard(&hears).len() == 1 && heard(&later).is_empty());
        let broken = shown.lines.remove("studio").unwrap();
        let (mut third, last) = line(ASKS);
        (third.before, third.route) = (broken.standing(), way.clone());
        let stands = third.stands.clone();
        shown.lines.insert("studio".into(), third);
        assert!(heard(&later) == [0] && heard(&hears).is_empty());
        stands.store(KNOWN, Ordering::Release);
        shown.tend(&[(way, None)]);
        assert!(heard(&hears) == [0] && !heard(&last).is_empty() && shown.lines["studio"].told);
    }

    /// Its line says that it knows this window at any moment, and a page that
    /// is told then goes there first.
    #[test]
    fn a_computer_that_knows_this_window_has_a_browser_here_whatever_it_is_told_first() {
        let mut shown = Shown::default();
        let (line, hears) = line(ASKS);
        let stands = line.stands.clone();
        shown.lines.insert("studio".into(), line);
        shown.row(page(5, "studio"));
        shown.flush(Instant::now());
        assert!(!shown.knows.contains("studio") && hears.try_recv().is_err());
        stands.store(KNOWN, Ordering::Release);
        shown.flush(Instant::now());
        shown.tend(&[(shown.lines["studio"].route.clone(), None)]);
        assert!(shown.knows.contains("studio") && hears.try_iter().count() > 1);
    }

    /// What another window shows is a quiet tab here, unless it is one of this
    /// App's own: told of a page that just went there it is one at once,
    /// though the browser here has not closed it yet.
    #[test]
    fn a_page_that_went_to_another_window_is_known_as_that_ones_at_once() {
        let mut shown = Shown::default();
        shown.row(page(5, "studio"));
        shown.takes_in("studio", Word::Number(5, 50));
        let there = |number: u32| There::read(&J::obj().with("page", u64::from(number)).with("url", "http://localhost:3000/"));
        let numbers = |shown: &Shown| shown.theirs["studio"].iter().map(|there| there.number).collect::<Vec<_>>();
        shown.takes_in("studio", Word::Others(vec![there(50), there(51)]));
        assert_eq!(numbers(&shown), [51]);
        assert_eq!(shown.takes_in("studio", Word::Taken(5)), Some(Word::Taken(5)));
        shown.takes_in("studio", Word::Others(vec![there(50), there(51)]));
        assert_eq!(numbers(&shown), [50, 51]);
    }

    /// A wake that was due with the order to quit comes after it, and on Linux
    /// Chromium's loop hands on more of them until its pages have closed. A
    /// Core that one of them connected with anew lost this window once more,
    /// and without a word: it took it for one that is away, for a day.
    #[test]
    fn a_core_that_this_app_left_is_not_connected_with_once_more() {
        crate::alone::alone(|_| {
            let tends = || tend(&[(Connection::default(), None)], Waker::default());
            tends();
            assert_eq!(with(|shown| shown.lines.len()), 1);
            leaves();
            tends();
            assert_eq!(with(|shown| shown.lines.len()), 0);
        });
    }
}

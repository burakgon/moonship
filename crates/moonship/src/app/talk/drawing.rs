//! The diagrams and the formulas of a chat's answers, drawn (ADR-0054). A
//! program of its own, `moonship-draw`, reads the text and answers with
//! shapes and words (`draw/`); a thread asks it, one text at a time, and
//! paints what it said, never in a frame. Until a picture is there, and
//! where there is none, the text stands as it was written.

use super::code::Beside;
use super::drawn::{Letters, List};
use super::feed::Row;
use super::looking::Which;
use super::markdown::{self, FORMULA, Span};
use super::parts::Parts;
use super::text::{self, Deco, Ink, Laid, Line, Look, Run, wide};
use super::view::{Frame, Talk, laid_of, text_top};
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    renderer::{self, Align, Mark},
    sidebar::Rect,
    theme::{Rgb, Theme},
    windows::Each,
};
use crate::chat::js::J;
use desktop::window::Waker;
use std::borrow::Cow;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

/// The longest texts that are drawn, in bytes.
const LONGEST_DIAGRAM: usize = 64 << 10;
const LONGEST_FORMULA: usize = 8 << 10;
/// How long the helper has for one, how much it may answer with, and how
/// long it rests before it is let go.
const PATIENCE: Duration = Duration::from_secs(2);
const HEAVIEST: u64 = 9 << 20;
const REST: Duration = Duration::from_secs(60);
/// How often it is asked again for one it drew before, in new colors, where it
/// did not answer: a busy computer is slow to start it.
const AGAIN: u8 = 8;
/// How often the windows are woken while more is on its way.
const OFTEN: Duration = Duration::from_millis(40);
/// How much is kept of what was painted, past what is in sight; while there
/// is as much, none is painted before it is seen. And past how much that
/// goes too which was in sight a moment ago.
const PAINTED_MOST: usize = 64 << 20;
const PAINTED_EVER: usize = 256 << 20;
/// The size of the words that the helper draws for, and how high a picture
/// is at most among the words of a chat, both in points.
const POINTS: f64 = 14.;
const HIGHEST: f64 = 2400.;
/// The longest that is told of what is wrong in a text, in letters: a line
/// and the sign that it goes on.
const TOLD: usize = 201;
/// The head of a diagram's box, as a block of code has it, the room over
/// and under its picture, and that between the words of its head.
const HEAD: f64 = 30.;
const OVER: f64 = 22.;
const UNDER: f64 = 11.;
const APART: f64 = 24.;
/// The room at each side of a formula on lines of its own, for its Copy.
const BESIDE: f64 = 24.;
/// The widest a formula in a table is.
const CELL: f64 = 420.;
/// How many pixels each point of one has, made for the system to open; how
/// wide and high it is then at most, and of how many pixels; and the ground
/// left around it.
const LARGER: f64 = 3.;
const LARGEST_SIDE: f64 = 8000.;
const LARGEST: f64 = 10e6;
const AROUND: f64 = 16.;

/// What is drawn: a diagram, a formula on lines of its own, or in one. Or a
/// picture, which has its room among the words like them and is drawn there
/// by `shown`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum What {
    Diagram,
    Block,
    Line,
    Picture,
}

/// The colors one is drawn in, and whether they are dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colors {
    dark: bool,
    paper: Rgb,
    ink: Rgb,
    accent: Rgb,
}

impl Colors {
    /// Those of a theme, for one among quieter words or not. It lies on the
    /// box a block of code has.
    fn of(t: &Theme, quiet: bool) -> Colors {
        let ink = if quiet { t.chrome.secondary } else { t.chrome.label };
        Colors { dark: t.is_dark(), paper: super::view::blend(t.background, t.chrome.label, 0x0d), ink, accent: t.accent() }
    }
}

/// Why one is not drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// It could not be read: at this line, and what is wrong there, where
    /// that is known.
    Line(Option<usize>, String),
    Kind,
    Large,
    /// It took longer than it may: another time it may not.
    Slow,
    Formula,
    /// The helper is not there, or ended.
    Gone,
}

impl Why {
    fn read(said: &J) -> Why {
        match said.str("no") {
            Some("line") => {
                let wrong = said.str("said").unwrap_or_default().chars().filter(|c| !c.is_control()).take(TOLD).collect();
                Why::Line(said.num("line").map(|line| line as usize).filter(|line| *line > 0), wrong)
            }
            Some("kind") => Why::Kind,
            Some("large") => Why::Large,
            Some("slow") => Why::Slow,
            Some("formula") => Why::Formula,
            _ => Why::Gone,
        }
    }

    pub fn words(&self) -> String {
        match self {
            Why::Line(line, wrong) => {
                let what = line.map_or_else(|| "this diagram".to_owned(), |line| format!("line {line}"));
                let wrong = wrong.trim_end_matches('.');
                let more = if wrong.is_empty() { String::new() } else { format!(": {wrong}") };
                let end = if more.ends_with(['…', '!', '?']) { "" } else { "." };
                format!("Not drawn: {what} could not be read{more}{end}")
            }
            Why::Kind => "Not drawn: Moonship cannot draw this kind yet.".into(),
            Why::Large => "Not drawn: it is too large.".into(),
            Why::Slow => "Not drawn: it took too long.".into(),
            Why::Formula => "Not drawn: this formula could not be read.".into(),
            Why::Gone => "Not drawn.".into(),
        }
    }
}

#[derive(Debug, Clone)]
enum State {
    /// Not drawn yet.
    New,
    Drawn(Arc<List>),
    Not(Why),
}

/// Pixels that the renderer has: they go with this. `held` counts the bytes
/// of all there are.
#[derive(Debug)]
struct Pixels {
    key: u64,
    width: usize,
    height: usize,
    held: Arc<AtomicUsize>,
}

impl Pixels {
    fn new(key: u64, width: usize, height: usize, held: &Arc<AtomicUsize>) -> Pixels {
        let pixels = Pixels { key, width, height, held: held.clone() };
        held.fetch_add(pixels.bytes(), Relaxed);
        pixels
    }

    fn bytes(&self) -> usize {
        self.width * self.height * 4
    }
}

impl Drop for Pixels {
    fn drop(&mut self) {
        self.held.fetch_sub(self.bytes(), Relaxed);
        renderer::forget_pictures(&[self.key]);
    }
}

/// A picture of one: its key, what it is of, how wide, and when it was last
/// in sight.
#[derive(Debug)]
struct Painted {
    key: u64,
    of: Arc<List>,
    width: usize,
    /// None while it is being painted, and where it could not be.
    pixels: Option<Pixels>,
    seen: Instant,
}

/// A diagram or a formula, wherever it stands in the windows' chats.
#[derive(Debug)]
pub struct One {
    id: u64,
    what: What,
    text: String,
    quiet: bool,
    state: RefCell<State>,
    /// Counted up as what stands in a text for it changes.
    turn: Cell<u32>,
    /// The colors it is drawn in, and those it was asked for in.
    colors: Cell<Option<Colors>>,
    asked: Cell<Option<Colors>>,
    /// How often it was asked for in vain since it was drawn.
    tries: Cell<u8>,
    painted: RefCell<Vec<Painted>>,
}

impl PartialEq for One {
    fn eq(&self, other: &One) -> bool {
        self.id == other.id
    }
}

impl One {
    /// What it is drawn from, where it is.
    pub fn list(&self) -> Option<Arc<List>> {
        if let State::Drawn(list) = &*self.state.borrow() { Some(list.clone()) } else { None }
    }

    /// Draws it over a rectangle: as it was painted last, until it is
    /// painted so large and in its last colors.
    pub fn paint(&self, p: &mut Paint<'_, '_>, r: Rect) {
        self.paint_from(p, r, r.width);
    }

    /// Draws it over a rectangle from a picture of it `wide` pixels wide.
    fn paint_from(&self, p: &mut Paint<'_, '_>, r: Rect, wide: i32) {
        let Some(list) = self.list() else { return };
        let width = list.wide(wide.into());
        let mut painted = self.painted.borrow_mut();
        let fits = |one: &Painted| Arc::ptr_eq(&one.of, &list) && one.width.abs_diff(width) <= 1;
        if !painted.iter().any(fits) {
            // Those before the last ones shown are of no more use.
            while painted.len() > 3 {
                painted.remove(0);
            }
            let key = desk(|desk| desk.paint(self.id, &list, width));
            painted.push(Painted { key, of: list.clone(), width, pixels: None, seen: Instant::now() });
        }
        let near = |one: &&mut Painted| (!Arc::ptr_eq(&one.of, &list), one.width.abs_diff(width));
        let Some(best) = painted.iter_mut().filter(|one| one.pixels.is_some()).min_by_key(near) else { return };
        best.seen = Instant::now();
        let Some(pixels) = &best.pixels else { return };
        // One of fewer pixels than its place is made as large as that.
        let whole = fits(best) && width as i32 == r.width.max(1);
        let (width, height) = if whole { (pixels.width as i32, pixels.height as i32) } else { (r.width, r.height) };
        p.marks.push(Mark::Picture { key: best.key, x: r.x, y: r.y, width: width.max(1) as u16, height: height.max(1) as u16 });
    }

    /// Whether a picture of it is painted, in its last colors.
    fn shown(&self) -> bool {
        self.list().is_some_and(|list| self.painted.borrow().iter().any(|one| one.pixels.is_some() && Arc::ptr_eq(&one.of, &list)))
    }

    /// Has it drawn, where it is not yet or was in other colors: for words
    /// so large, with so much room, both in points.
    fn ask(&self, waker: &Waker, t: &Theme, points: f64, room: f64, scale: f64) {
        // Also where another window has asked for it already.
        wakes(waker);
        let colors = Colors::of(t, self.quiet);
        let wanted = match &*self.state.borrow() {
            State::New => true,
            State::Drawn(_) => self.colors.get() != Some(colors),
            State::Not(_) => false,
        };
        if !wanted || self.asked.get() == Some(colors) {
            return;
        }
        self.asked.set(Some(colors));
        desk(|desk| {
            desk.start();
            let key = desk.key();
            desk.tell(Job::Ask { id: self.id, what: self.what, text: self.text.clone(), colors, points, room, scale, key });
        });
    }

    /// Draws it alone, large, over a rectangle as wide for its height as
    /// `large` says, from a picture of it `wide` pixels wide.
    pub fn paint_large(&self, p: &mut Paint<'_, '_>, t: &Theme, waker: &Waker, r: Rect, wide: i32) {
        self.ask(waker, t, POINTS, f64::INFINITY, p.scale);
        let Some(list) = self.list() else { return };
        let paper = self.colors.get().map_or(t.background, |colors| colors.paper);
        p.fill(r, super::feed::THUMB_RADIUS, tint(paper, 0xff));
        let inside = |whole: i32| whole - 2 * (AROUND * f64::from(whole) / (list.width + 2. * AROUND)).round() as i32;
        let around = (r.width - inside(r.width)) / 2;
        self.paint_from(p, Rect { x: r.x + around, y: r.y + around, width: r.width - 2 * around, height: r.height - 2 * around }, inside(wide));
    }

    /// Has a picture of it made for the system to open, as `file` gives it
    /// once it is.
    pub fn make_file(&self) {
        let (Some(list), Some(colors)) = (self.list(), self.colors.get()) else { return };
        desk(|desk| {
            desk.files.retain(|(id, _)| *id != self.id);
            desk.tell(Job::File { id: self.id, list, ground: colors.paper });
        });
    }

    /// The bytes of that picture, once.
    pub fn file(&self) -> Option<Arc<Vec<u8>>> {
        desk(|desk| {
            let at = desk.files.iter().position(|(id, _)| *id == self.id)?;
            Some(desk.files.remove(at).1)
        })
    }
}

/// One as it stands among words: how large, in points, and where its text
/// ends in what was written.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    pub one: Rc<One>,
    pub width: f64,
    pub height: f64,
    /// How far down it the line lies that its words stand on, in a line of
    /// words; none on lines of its own.
    base: Option<f64>,
    pub end: usize,
}

/// How far down a line of words their own line lies.
fn stands(style: Style, line: f64) -> f64 {
    line / 2. + style.font().0 * 0.34
}

impl Drawn {
    fn new(one: &Rc<One>, list: &List, points: f64, room: f64, end: usize) -> Drawn {
        let by = fit(list, points, room);
        let base = (one.what == What::Line).then(|| list.base.unwrap_or(list.height) * by);
        Drawn { one: one.clone(), width: list.width * by, height: list.height * by, base, end }
    }

    /// The room of a picture, on a line without words, whose words are
    /// written up to `end`.
    pub fn room(width: f64, height: f64, end: usize) -> Drawn {
        let id = desk(|desk| desk.key());
        let one = One { id, what: What::Picture, text: String::new(), quiet: false, state: RefCell::new(State::New), turn: Cell::new(0), colors: Cell::new(None), asked: Cell::new(None), tries: Cell::new(0), painted: RefCell::default() };
        Drawn { one: Rc::new(one), width, height, base: None, end }
    }

    /// Whether it stands on lines of its own, and not among words.
    pub fn alone(&self) -> bool {
        self.base.is_none()
    }

    /// How far it reaches over and under a line of words so high.
    pub fn beyond(&self, style: Style, line: f64) -> (f64, f64) {
        let Some(base) = self.base else { return (0., self.height - line) };
        let stands = stands(style, line);
        ((base + 1. - stands).max(0.), (self.height - base + 1. - (line - stands)).max(0.))
    }

    /// Draws it in the line whose words are `high` pixels high from `y` on.
    pub fn paint(&self, p: &mut Paint<'_, '_>, x: i32, y: i32, high: i32, style: Style) {
        let px = |v: f64| (v * p.scale).round() as i32;
        let top = self.base.map_or(y, |base| y + high / 2 + px(style.font().0 * 0.34) - px(base));
        let r = Rect { x, y: top, width: px(self.width), height: px(self.height) };
        self.one.paint(p, r);
    }
}

/// How much larger or smaller a picture is among words `points` large: no
/// wider than its room, and no higher than any is.
fn fit(list: &List, points: f64, room: f64) -> f64 {
    (points / POINTS).min(room.max(1.) / list.width).min(HIGHEST / list.height)
}

/// How large a picture for the system is, in pixels.
pub fn large(list: &List) -> (f64, f64) {
    let (width, height) = (list.width + 2. * AROUND, list.height + 2. * AROUND);
    let by = LARGER.min(LARGEST_SIDE / width.max(height)).min((LARGEST / (width * height)).sqrt());
    ((width * by).round().max(1.), (height * by).round().max(1.))
}

/// What a diagram is, by its kind.
pub fn name(list: &List) -> &'static str {
    match list.kind.as_str() {
        "flowchart" => "Flowchart",
        "sequence" => "Sequence diagram",
        "class" => "Class diagram",
        "state" => "State diagram",
        "er" => "Entity diagram",
        "gantt" => "Gantt chart",
        "pie" => "Pie chart",
        "gitGraph" => "Git graph",
        "mindmap" => "Mindmap",
        "timeline" => "Timeline",
        "journey" => "User journey",
        "quadrantChart" => "Quadrant chart",
        "xychart" => "XY chart",
        "requirement" => "Requirement diagram",
        "c4" => "C4 diagram",
        "sankey" => "Sankey diagram",
        "block" => "Block diagram",
        "packet" => "Packet diagram",
        "kanban" => "Kanban board",
        "architecture" => "Architecture diagram",
        "radar" => "Radar chart",
        "treemap" => "Treemap",
        _ => "Diagram",
    }
}

/// What the thread is asked for.
enum Job {
    Ask { id: u64, what: What, text: String, colors: Colors, points: f64, room: f64, scale: f64, key: u64 },
    Paint { id: u64, list: Arc<List>, width: usize, key: u64 },
    /// A picture of it as a file has it, over the ground it has here.
    File { id: u64, list: Arc<List>, ground: Rgb },
}

/// What came of it: a list, how wide it is painted, and its picture, where
/// that was painted at once.
enum News {
    Asked { id: u64, colors: Colors, said: Result<(Arc<List>, usize, Option<Pixels>), Why>, key: u64 },
    Painted { id: u64, key: u64, pixels: Option<Pixels> },
    File { id: u64, bytes: Option<Arc<Vec<u8>>> },
}

/// Every diagram and formula of the windows' chats, and the thread that has
/// them drawn.
#[derive(Default)]
struct Desk {
    wakers: Wakers,
    ids: HashMap<(What, bool, String), u64>,
    ones: HashMap<u64, Rc<One>>,
    last: u64,
    jobs: Option<mpsc::Sender<Job>>,
    news: Option<mpsc::Receiver<News>>,
    /// Counted up as anything is to be drawn anew, and as texts are to be
    /// laid out anew.
    changed: u64,
    turned: u64,
    /// Pictures for the system that came, by whose they are.
    files: Vec<(u64, Arc<Vec<u8>>)>,
    /// The bytes of all that is painted.
    held: Arc<AtomicUsize>,
}

/// The windows that are told as anything is drawn, until they go.
type Wakers = Arc<Mutex<Vec<Weak<Waker>>>>;

/// This window's waker, once there is a drawing in its chats.
static WAKER: Each<OnceCell<Arc<Waker>>> = Each::new();

/// Has this window told as anything is drawn.
fn wakes(waker: &Waker) {
    WAKER.with(|own| {
        own.get_or_init(|| {
            let waker = Arc::new(waker.clone());
            desk(|desk| desk.wakers.lock().unwrap_or_else(PoisonError::into_inner).push(Arc::downgrade(&waker)));
            waker
        });
    });
}

thread_local! {
    static DESK: RefCell<Desk> = RefCell::default();
}

fn desk<R>(then: impl FnOnce(&mut Desk) -> R) -> R {
    DESK.with_borrow_mut(then)
}

/// The diagram or the formula of a text, as it is known or new.
fn one(what: What, quiet: bool, text: &str) -> Rc<One> {
    desk(|desk| {
        let key = (what, quiet, text.to_owned());
        if let Some(one) = desk.ids.get(&key).and_then(|id| desk.ones.get(id)) {
            return one.clone();
        }
        desk.last += 1;
        let id = desk.last;
        let most = if what == What::Diagram { LONGEST_DIAGRAM } else { LONGEST_FORMULA };
        let state = RefCell::new(if text.len() > most { State::Not(Why::Large) } else { State::New });
        let one = Rc::new(One { id, what, text: key.2.clone(), quiet, state, turn: Cell::new(0), colors: Cell::new(None), asked: Cell::new(None), tries: Cell::new(0), painted: RefCell::default() });
        desk.ids.insert(key, id);
        desk.ones.insert(id, one.clone());
        one
    })
}

impl Desk {
    fn tell(&mut self, job: Job) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }

    /// Starts the thread, for the first that is to be drawn.
    fn start(&mut self) {
        if self.jobs.is_some() {
            return;
        }
        let ((jobs, asked), (tell, news)) = (mpsc::channel(), mpsc::channel());
        let (wakers, held) = (self.wakers.clone(), self.held.clone());
        if std::thread::Builder::new().name("moonship-draw".into()).spawn(move || work(&asked, &tell, &wakers, &held)).is_ok() {
            (self.jobs, self.news) = (Some(jobs), Some(news));
        }
    }

    /// Has one painted so many pixels wide: the key it will have.
    fn paint(&mut self, id: u64, list: &Arc<List>, width: usize) -> u64 {
        let key = self.key();
        self.tell(Job::Paint { id, list: list.clone(), width, key });
        key
    }

    /// A key that no picture of the chats has: theirs are of 64 bits that
    /// are as good as drawn by lot.
    fn key(&mut self) -> u64 {
        self.last += 1;
        self.last
    }

    /// Takes in what the thread did.
    fn hear(&mut self) {
        let Some(news) = &self.news else { return };
        let news: Vec<News> = news.try_iter().collect();
        if news.is_empty() {
            return;
        }
        for one in news {
            self.changed += 1;
            match one {
                News::Asked { id, colors, said, key } => {
                    let Some(one) = self.ones.get(&id) else { continue };
                    if one.asked.get() == Some(colors) {
                        one.asked.set(None);
                    }
                    let before = one.list();
                    // What was drawn stays until it is drawn anew: in the
                    // colors of a dark theme nobody reads it on a light one.
                    let tries = one.tries.get();
                    if said.is_err() && before.is_some() && tries < AGAIN {
                        one.tries.set(tries + 1);
                        continue;
                    }
                    one.tries.set(0);
                    // Whatever it said, in these colors it said it.
                    one.colors.set(Some(colors));
                    let state = match said {
                        Ok((list, width, pixels)) => {
                            if pixels.is_some() {
                                one.painted.borrow_mut().push(Painted { key, of: list.clone(), width, pixels, seen: Instant::now() });
                            }
                            State::Drawn(list)
                        }
                        // What was drawn stays.
                        Err(_) if before.is_some() => continue,
                        Err(why) => State::Not(why),
                    };
                    let same = matches!((&before, &state), (Some(was), State::Drawn(now)) if (was.width, was.height, was.base) == (now.width, now.height, now.base));
                    *one.state.borrow_mut() = state;
                    if !same {
                        one.turn.set(one.turn.get() + 1);
                        self.turned += 1;
                    }
                }
                News::Painted { id, key, pixels } => {
                    let Some(one) = self.ones.get(&id) else { continue };
                    if let Some(painted) = one.painted.borrow_mut().iter_mut().find(|one| one.key == key) {
                        painted.pixels = pixels;
                    }
                }
                News::File { id, bytes } => self.files.extend(bytes.map(|bytes| (id, bytes))),
            }
        }
        self.sweep();
    }

    /// Has all drawn again that was not for the helper's fault: a formula
    /// among words has no Try Again of its own. Of those that took too long
    /// it is only the one that was pressed, since the others wait for it.
    fn try_again(&mut self, pressed: u64) {
        let left = |one: &&Rc<One>| match &*one.state.borrow() {
            State::Not(Why::Gone) => true,
            State::Not(Why::Slow) => one.id == pressed,
            _ => false,
        };
        for one in self.ones.values().filter(left) {
            one.state.replace(State::New);
            one.turn.set(one.turn.get() + 1);
        }
    }

    /// Lets go of what stands in no text any more, and of the pictures
    /// longest out of sight past what is kept.
    fn sweep(&mut self) {
        let gone: Vec<u64> = self.ones.iter().filter(|(_, one)| Rc::strong_count(one) == 1).map(|(id, _)| *id).collect();
        for id in gone {
            if let Some(one) = self.ones.remove(&id) {
                self.ids.remove(&(one.what, one.quiet, one.text.clone()));
                self.files.retain(|(of, _)| *of != id);
            }
        }
        if self.held.load(Relaxed) <= PAINTED_MOST {
            return;
        }
        let there = |one: &Rc<One>| one.painted.borrow().iter().filter(|one| one.pixels.is_some()).map(|painted| (painted.seen, one.id, painted.key)).collect::<Vec<_>>();
        let mut old: Vec<(Instant, u64, u64)> = self.ones.values().flat_map(there).collect();
        old.sort_unstable();
        for (seen, id, key) in old {
            // What is in sight is marked so each time it is drawn.
            let most = if seen.elapsed() > PATIENCE { PAINTED_MOST } else { PAINTED_EVER };
            if self.held.load(Relaxed) <= most {
                break;
            }
            if let Some(one) = self.ones.get(&id) {
                one.painted.borrow_mut().retain(|one| one.key != key);
            }
        }
    }
}

/// How often texts were to be laid out anew.
pub fn turned() -> u64 {
    desk(|desk| desk.turned)
}

/// Texts are to be laid out anew: a part of one is seen otherwise now.
pub fn turn() {
    desk(|desk| desk.turned += 1);
}

/// What a chat has seen of the drawings; what stands in it alone goes with
/// it.
#[derive(Debug, Default)]
pub struct Seen(u64);

impl Seen {
    /// Whether there is something new to draw.
    pub fn poll(&mut self) -> bool {
        let changed = desk(|desk| {
            desk.hear();
            desk.changed
        });
        std::mem::replace(&mut self.0, changed) != changed
    }
}

impl Drop for Seen {
    fn drop(&mut self) {
        let _ = DESK.try_with(|desk| desk.try_borrow_mut().map(|mut desk| desk.sweep()));
    }
}

/// The diagrams and formulas of a text that is laid out.
#[derive(Debug, Clone, Default)]
pub struct Set {
    /// Where they are drawn, how the parts of the text are to be seen: those
    /// that show as text, and what one chose of its code.
    parts: Option<Rc<Parts>>,
    ones: Vec<Used>,
    /// How much higher the text is than with nothing drawn.
    pub taller: f64,
    /// The Copy of each formula on lines of its own, seen as the pointer is
    /// over the text: its left, top, width and height, and what it copies.
    pub copies: Vec<([f64; 4], String)>,
}

/// One in a text: which turn it had taken, how large the words around it
/// are, and its room.
#[derive(Debug, Clone)]
struct Used {
    one: Rc<One>,
    turn: u32,
    points: f64,
    room: f64,
}

impl Set {
    /// Whether the text would be laid out the same now, with its parts to be
    /// seen as `parts` says.
    pub fn stands(&self, parts: &Parts) -> bool {
        self.parts.as_ref().is_none_or(|before| **before == *parts) && self.ones.iter().all(|used| used.one.turn.get() == used.turn)
    }

    /// What is left of it far from the view: enough to tell that.
    pub fn far(&self) -> Set {
        Set { copies: vec![], ..self.clone() }
    }

    /// How its parts are to be seen, where they can be pressed.
    pub fn parts(&self) -> Option<&Rc<Parts>> {
        self.parts.as_ref()
    }

    fn use_one(&mut self, what: What, ink: Ink, text: &str, points: f64, room: f64) -> Rc<One> {
        let one = one(what, ink != Ink::Label, text);
        self.ones.push(Used { one: one.clone(), turn: one.turn.get(), points, room });
        one
    }

    /// What a fence is drawn as: nothing before it is closed.
    pub fn fence(&self, lang: &str, open: bool) -> Option<What> {
        self.parts.as_ref().filter(|_| !open)?;
        match lang {
            _ if lang.eq_ignore_ascii_case("mermaid") => Some(What::Diagram),
            _ if lang.eq_ignore_ascii_case("math") => Some(What::Block),
            _ => None,
        }
    }

    /// Spans with the formulas among them drawn, where they are.
    pub fn spans<'s>(&mut self, spans: &'s [Span], look: Look, room: f64) -> Cow<'s, [Span]> {
        if self.parts.is_none() || !spans.iter().any(|span| span.style & FORMULA != 0) {
            return Cow::Borrowed(spans);
        }
        let points = look.style.font().0;
        let mut out = spans.to_vec();
        for span in out.iter_mut().filter(|span| span.style & FORMULA != 0) {
            let one = self.use_one(What::Line, look.ink, markdown::formula(&span.text), points, room);
            span.drawn = one.list().map(|list| Rc::new(Drawn::new(&one, &list, points, room, span.end)));
        }
        Cow::Owned(out)
    }

    /// The same for a table's cells; none where they have no formula.
    #[allow(clippy::type_complexity)]
    pub fn cells(&mut self, head: &[Vec<Span>], rows: &[Vec<Vec<Span>>], look: Look, room: f64) -> Option<(Vec<Vec<Span>>, Vec<Vec<Vec<Span>>>)> {
        self.parts.as_ref()?;
        if !head.iter().chain(rows.iter().flatten()).flatten().any(|span| span.style & FORMULA != 0) {
            return None;
        }
        let mut set = |cells: &[Vec<Span>]| cells.iter().map(|cell| self.spans(cell, look, room.min(CELL)).into_owned()).collect::<Vec<_>>();
        Some((set(head), rows.iter().map(|row| set(row)).collect()))
    }

    /// Has those drawn that are not yet, or not in these colors.
    fn ask(&self, waker: &Waker, t: &Theme, scale: f64) {
        for Used { one, points, room, .. } in &self.ones {
            one.ask(waker, t, *points, *room, scale);
        }
    }

    /// Where the Copy of each formula is.
    pub(super) fn copies(&self) -> impl Iterator<Item = [f64; 4]> {
        self.copies.iter().map(|(at, _)| *at)
    }

    /// The Copy of a formula at a place in the text.
    pub fn copy_at(&self, x: f64, y: f64) -> Option<&String> {
        let within = |[left, top, width, height]: &[f64; 4]| (*left..=left + width).contains(&x) && (*top..=top + height).contains(&y);
        self.copies.iter().find(|(at, _)| within(at)).map(|(_, text)| text)
    }

    /// Draws the Copy of each formula, the pointer being over the text. Of
    /// what they copy, `copying` is what the pointer is over the copying of,
    /// and what was just copied.
    pub fn paint_copies(&self, p: &mut Paint<'_, '_>, t: &Theme, x: i32, y: i32, copying: (Option<&str>, Option<&str>)) {
        let scale = p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        for ([left, top, width, height], text) in &self.copies {
            let r = Rect { x: x + px(*left), y: y + px(*top), width: px(*width), height: px(*height) };
            let done = copying.1 == Some(text.as_str());
            let ink = if done || copying.0 == Some(text.as_str()) { t.chrome.label } else { t.chrome.secondary };
            button(p, r, if done { Icon::Check } else { Icon::Copy }, if done { "Copied" } else { "Copy" }, ink);
        }
    }
}

/// An icon and its word, or the icon alone where there is no room for both.
pub(super) fn button(p: &mut Paint<'_, '_>, r: Rect, icon: Icon, word: &str, ink: Rgb) {
    let (side, after) = (p.px(16.), p.px(20.));
    p.sized(Rect { width: side, ..r }, icon, 14., ink);
    p.text(Rect { x: r.x + after, width: r.width - after, ..r }, word, Style::Note, Align::Start, ink);
}

/// What a word over or under a drawing does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Does {
    ShowText,
    ShowDiagram,
    OpenLarge,
    TryAgain,
}

impl Does {
    pub fn word(self) -> &'static str {
        match self {
            Does::ShowText => "Show Text",
            Does::ShowDiagram => "Show Diagram",
            Does::OpenLarge => "Open Large",
            Does::TryAgain => "Try Again",
        }
    }
}

/// How wide an icon is that stands without its word.
const ALONE: f64 = 16.;

/// A press on such a word: what it does, to which one, and where that was
/// written.
#[derive(Debug, Clone, PartialEq)]
pub struct Press {
    pub does: Does,
    pub one: Rc<One>,
    pub at: usize,
    /// Whether its word is there to be read, beside its icon.
    named: bool,
    /// It alone, among all that a pointer can be over.
    pub mark: String,
}

impl Press {
    fn new(does: Does, one: &Rc<One>, at: usize, named: bool) -> Press {
        Press { does, one: one.clone(), at, named, mark: format!("\u{1}{does:?} {} {at}", one.id) }
    }

    /// What the pointer over it says: its word, where its icon is alone.
    pub fn tip(&self) -> Option<String> {
        (!self.named).then(|| self.does.word().to_owned())
    }

    pub fn paint(&self, p: &mut Paint<'_, '_>, t: &Theme, r: Rect, lit: bool) {
        let icon = match self.does {
            Does::ShowText => Icon::File,
            Does::ShowDiagram => Icon::Picture,
            Does::OpenLarge => Icon::OpenOut,
            Does::TryAgain => {
                return p.text(r, self.does.word(), Style::Section, Align::Start, if lit { t.accent() } else { t.chrome.label });
            }
        };
        button(p, r, icon, self.does.word(), if lit { t.chrome.label } else { t.chrome.secondary });
    }
}

/// An answer laid out `room` points wide, its diagrams and formulas drawn
/// where they are, but those written at `texts`.
#[cfg(test)]
pub fn markdown(source: &str, open: bool, room: f64, ink: Ink, texts: &std::collections::HashSet<usize>) -> Laid {
    laid(&markdown::parse(source, open), room, ink, &Parts { texts: texts.clone(), ..Parts::default() })
}

/// The same of an answer's blocks, with its parts seen as `parts` says.
pub fn laid(blocks: &[markdown::Block], room: f64, ink: Ink, parts: &Parts) -> Laid {
    let mut laid = Laid { drawings: Set { parts: Some(Rc::new(parts.clone())), ..Set::default() }, ..Laid::default() };
    more(&mut laid, false, blocks, room, ink);
    laid
}

/// What a person wrote, in a bubble no wider than it has to be, `most` points
/// at most: a box or a line across it goes no further than the words do.
pub fn said(blocks: &[markdown::Block], most: f64, parts: &Parts) -> Laid {
    let within = |room: f64| {
        let mut laid = Laid { said: true, drawings: Set { parts: Some(Rc::new(parts.clone())), ..Set::default() }, ..Laid::default() };
        more(&mut laid, false, blocks, room, Ink::Label);
        laid
    };
    let mut laid = within(most);
    let needs = (laid.needs(most).ceil() + 1.).min(most);
    if laid.decos.iter().any(|deco| matches!(deco, Deco::Fill { x, width, .. } if x + width > needs)) {
        let rooms: Vec<f64> = laid.drawings.ones.iter().map(|used| used.room).collect();
        laid = within(needs);
        // What is not drawn yet is drawn for as much room as there can be.
        laid.drawings.ones.iter_mut().zip(rooms).for_each(|(used, room)| used.room = room);
        laid.widest = needs;
    }
    laid
}

/// Lays more blocks of it out under those it has: `after` others, or as the
/// first.
pub fn more(laid: &mut Laid, after: bool, blocks: &[markdown::Block], room: f64, ink: Ink) {
    let (top, known, decos) = (laid.height, laid.drawings.ones.len(), laid.decos.len());
    text::more(laid, after, blocks, room, ink);
    // What is drawn, or a page that stands in its place, is no long text.
    if laid.drawings.ones[known..].iter().any(|used| used.one.list().is_some()) || laid.decos[decos..].iter().any(|deco| matches!(deco, Deco::Drawn { .. })) {
        let mut written = Laid { height: top, ..Laid::default() };
        text::more(&mut written, after, blocks, room, ink);
        laid.drawings.taller += laid.height - written.height;
    }
}

/// A line that one takes alone, about the middle of its room.
fn alone(drawn: Drawn, text: String, src: usize, ink: Ink, (room, x): (f64, f64), y: f64) -> Line {
    let (width, height) = (drawn.width, drawn.height);
    let run = Run { x: 0., width, text, style: Style::Diff, ink, code: false, strike: false, looks: 0, link: None, src, drawn: Some(Rc::new(drawn)) };
    Line { x: x + (room - width) / 2., y, height, runs: vec![run], ..Line::default() }
}

/// A fence that is drawn: a diagram in the box a block of code has, a
/// formula without one. `code` lays out its text, with what else its block
/// has.
pub fn fence(what: What, text: &str, starts: &[usize], (room, x, ink): (f64, f64, Ink), y: &mut f64, laid: &mut Laid, code: &dyn Fn(Beside<'_>, &mut f64, &mut Laid)) {
    let at = starts.first().copied().unwrap_or(0);
    let end = text.rsplit('\n').next().map_or(at, |last| starts.last().map_or(at, |start| start + last.len()));
    let points = Style::Body.font().0;
    let inner = if what == What::Diagram { room - 28. } else { room - 2. * BESIDE };
    let one = laid.drawings.use_one(what, ink, text, points, inner);
    // As its lines are shown: the same words are found and chosen in both.
    let words = || text.replace('\t', "    ");
    let state = one.state.borrow().clone();
    match state {
        State::New => code(Beside::default(), y, laid),
        // Over its text, which may be long.
        State::Not(why) => {
            let says = |y: &mut f64, laid: &mut Laid| {
                refused(&why, &one, at, (room - 28., x + 14.), y, laid);
                *y += 6.;
            };
            code(Beside { says: Some(&says), ..Beside::default() }, y, laid);
        }
        State::Drawn(list) if what == What::Block => own_lines(&one, &list, (text, words(), at, end), (room, x, ink), y, laid),
        State::Drawn(_) if laid.drawings.parts.as_ref().is_some_and(|parts| parts.texts.contains(&at)) => {
            let top = *y;
            let named = 22. + wide(Style::Note, Does::ShowDiagram.word());
            let press = Press::new(Does::ShowDiagram, &one, at, named + 180. <= room);
            let width = if press.named { named } else { ALONE };
            code(Beside { width: width + APART, says: None }, y, laid);
            laid.decos.push(Deco::Does { x: x + room - 70. - APART - width, y: top, width, height: HEAD, press });
            // It is of the block's head, which stays in sight.
            if let Some(head) = laid.heads.last_mut() {
                head.decos.end = laid.decos.len();
            }
        }
        State::Drawn(list) => {
            let top = *y;
            // Its kind at the left; at the right what may be done, by name
            // where there is room.
            let kind = name(&list).to_owned();
            let names = ["Copy", Does::ShowText.word(), Does::OpenLarge.word()].map(|word| 22. + wide(Style::Note, word));
            let named = 14. + wide(Style::Note, &kind) + APART + names.iter().sum::<f64>() + 2. * APART + 25. <= room;
            let [copy, show, large] = if named { names } else { [ALONE; 3] };
            let presses = [Does::ShowText, Does::OpenLarge].map(|does| Press::new(does, &one, at, named));
            let (apart, last) = if named { (APART, 25.) } else { (12., 14.) };
            let mut right = x + room - last;
            for (press, width) in presses.into_iter().zip([show, large]).rev() {
                laid.decos.push(Deco::Does { x: right - width, y: top, width, height: HEAD, press });
                right -= width + apart;
            }
            // Room for "Copied" too, which goes a little beyond.
            let copied = if named { 22. + wide(Style::Note, "Copied") } else { copy };
            laid.decos.push(Deco::Copy { x: right - copy, y: top, width: copied, height: HEAD, text: text.to_owned() });
            right -= copy + apart;
            laid.decos.push(Deco::Word { x: x + 14., y: top, width: (right - x - 14.).max(0.), height: HEAD, text: kind, style: Style::Note, ink: Ink::Secondary, align: Align::Start });
            *y += HEAD + OVER;
            let line = alone(Drawn::new(&one, &list, points, inner, end), words(), at, ink, (room, x), *y);
            *y += line.height + UNDER;
            laid.lines.push(line);
            laid.decos.push(Deco::Fill { x, y: top, width: room, height: *y - top, radius: 12., alpha: 0x0d, ink: Ink::Label, pan: 0 });
        }
    }
}

/// A formula on lines of its own, as it was written until it is drawn.
pub fn formula(text: &str, written: &[Span], (room, x, ink): (f64, f64, Ink), y: &mut f64, laid: &mut Laid) {
    let look = Look { ink, ..text::BODY };
    let (at, end) = (written.first().map_or(0, |span| span.src), written.last().map_or(0, |span| span.end));
    let one = laid.drawings.parts.is_some().then(|| laid.drawings.use_one(What::Block, ink, text, look.style.font().0, room - 2. * BESIDE));
    let state = one.as_ref().map_or(State::New, |one| one.state.borrow().clone());
    match (state, one) {
        (State::Drawn(list), Some(one)) => {
            let words = written.iter().map(|span| span.text.as_str()).collect();
            own_lines(&one, &list, (text, words, at, end), (room, x, ink), y, laid);
        }
        (state, one) => {
            *y += text::paragraph(written, look, room, x, *y, &mut laid.lines);
            if let (State::Not(why), Some(one)) = (state, one) {
                *y += 6.;
                refused(&why, &one, at, (room, x), y, laid);
            }
        }
    }
}

/// A formula drawn on lines of its own: about their middle, and the Copy of
/// its text at their end.
fn own_lines(one: &Rc<One>, list: &List, (text, words, at, end): (&str, String, usize, usize), (room, x, ink): (f64, f64, Ink), y: &mut f64, laid: &mut Laid) {
    let drawn = Drawn::new(one, list, Style::Body.font().0, room - 2. * BESIDE, end);
    let line = alone(drawn, words, at, ink, (room, x), *y);
    // Its word too, where the formula leaves room for it.
    let named = 22. + wide(Style::Note, "Copied");
    let width = if line.x - x >= named + 8. { named } else { ALONE };
    let high = 20f64;
    laid.drawings.copies.push(([x + room - width, *y + (line.height - high) / 2., width, high], text.to_owned()));
    *y += line.height;
    laid.lines.push(line);
}

/// Why it is not drawn; and where another time it may be, Try Again behind
/// that.
fn refused(why: &Why, one: &Rc<One>, at: usize, (room, x): (f64, f64), y: &mut f64, laid: &mut Laid) {
    const HIGH: f64 = 18.;
    let mut end = 0.;
    for text in text::wrap_words(&why.words(), Style::Note, room) {
        end = wide(Style::Note, &text);
        laid.decos.push(Deco::Word { x, y: *y, width: room, height: HIGH, text, style: Style::Note, ink: Ink::Secondary, align: Align::Start });
        *y += HIGH;
    }
    if matches!(why, Why::Gone | Why::Slow) {
        let press = Press::new(Does::TryAgain, one, at, true);
        let width = wide(Style::Section, press.does.word()) + 2.;
        let (x, y) = if end + 10. + width <= room { (x + end + 10., *y - HIGH) } else { *y += HIGH; (x, *y - HIGH) };
        laid.decos.push(Deco::Does { x, y, width, height: HIGH, press });
    }
}

impl Talk {
    /// Has drawn what stands near the view and is not yet, or was in other
    /// colors: what is in sight first.
    pub(super) fn draw_near(&self, frame: &Frame, t: &Theme) {
        let Some((_, built)) = &self.built else { return };
        let (top, room) = (self.top, frame.height());
        let within = |from: f64, to: f64| built.rows[built.between(from, to)].iter().filter_map(laid_of);
        for laid in within(top, top + room).chain(within(top - 2. * room, top + 3. * room)) {
            laid.drawings.ask(&self.waker, t, frame.scale);
        }
    }

    /// What the pointer over the copying of `text` says, where its icon is
    /// alone.
    pub(super) fn tip_of_copy(&self, text: &str) -> Option<String> {
        let rows = &self.built.as_ref()?.1.rows;
        let alone = |laid: &Laid| {
            let decos = laid.decos.iter().filter_map(|deco| if let Deco::Copy { width, text, .. } = deco { Some((*width, text)) } else { None });
            let copies = laid.drawings.copies.iter().map(|(at, text)| (at[2], text));
            decos.chain(copies).any(|(width, of)| width <= ALONE && of == text)
        };
        rows.iter().filter_map(laid_of).any(alone).then(|| "Copy".to_owned())
    }

    /// Does what a word over or under a drawing of item `id` says.
    pub(super) fn drawing_pressed(&mut self, id: &str, press: &Press) {
        match press.does {
            Does::ShowText | Does::ShowDiagram => {
                let Some(item) = self.conv.get(id) else { return };
                let texts = &mut self.opened.parts_mut(item).texts;
                if press.does == Does::ShowText { texts.insert(press.at) } else { texts.remove(&press.at) };
                self.opened.rev += 1;
            }
            Does::OpenLarge => return self.show_large(Which::Drawing(id.to_owned(), press.one.clone())),
            Does::TryAgain => desk(|desk| desk.try_again(press.one.id)),
        }
        turn();
    }

    /// Where a drawing took the place of its text, or its text that of the
    /// drawing, the first line in sight that is there before and after stays
    /// where it is: `before` are the rows as they were, `top` where the view
    /// began.
    pub(super) fn keep_in_sight(&mut self, top: f64, before: &[Row]) {
        let Some((_, built)) = &self.built else { return };
        let first = before.partition_point(|row| row.y + row.height <= top);
        for was in &before[first..] {
            let Some(now) = built.rows.iter().find(|now| now.id == was.id && now.part == was.part) else { continue };
            let (Some(then), Some(laid)) = (laid_of(was), laid_of(now)) else {
                self.top = top + now.y - was.y;
                return;
            };
            let begins = |row: &Row, line: &Line| row.y + text_top(row) + line.y;
            for line in then.lines.iter().filter(|line| begins(was, line) + line.height > top) {
                let Some(src) = line.runs.first().map(|run| run.src) else { continue };
                if let Some(same) = laid.lines.iter().find(|line| line.runs.first().is_some_and(|run| run.src == src)) {
                    self.top = top + (begins(now, same) - under(same)) - (begins(was, line) - under(line));
                    return;
                }
            }
        }
    }
}

/// How far under the top of its box the first line of a diagram lies, drawn
/// or as text.
fn under(line: &Line) -> f64 {
    match line.runs.first() {
        Some(Run { drawn: Some(drawn), .. }) if drawn.one.what == What::Diagram => HEAD + OVER,
        Some(Run { drawn: None, style: Style::Diff, .. }) => HEAD,
        _ => 0.,
    }
}

/// The drawings of item `id`'s text and the words that go with them, for
/// the control channel: where each lies, the text being at (`x`, `y`).
pub fn describe(laid: &Laid, id: &str, x: i32, y: i32, scale: f64, out: &mut String) {
    use std::fmt::Write as _;
    let px = |v: f64| (v * scale).round() as i32;
    let mut say = |name: String, [left, top, width, height]: [f64; 4], what: &str| {
        let line = format!("talk-{name} {} {} {} {} {what}", x + px(left), y + px(top), px(width), px(height));
        let _ = writeln!(out, "{}", line.trim_end());
    };
    for line in &laid.lines {
        for (run, drawn) in line.runs.iter().filter_map(|run| Some((run, run.drawn.as_ref()?))).filter(|(_, drawn)| drawn.one.what != What::Picture) {
            let list = drawn.one.list().unwrap_or_default();
            let state = if drawn.one.shown() { "painted" } else { "being painted" };
            let words: String = list.words().chars().take(120).collect();
            say(format!("drawing {id}"), [line.x + run.x, line.y, drawn.width, line.height], &format!("{} {state} {words}", list.kind));
        }
    }
    for deco in &laid.decos {
        match deco {
            Deco::Does { x, y, width, height, press } => {
                let word = press.does.word().to_lowercase().replace(' ', "-");
                say(format!("drawing-button {id}/{word}"), [*x, *y, *width, *height], "");
            }
            Deco::Word { x, y, width, height, text, .. } if text.starts_with("Not drawn") => say(format!("drawing-not {id}"), [*x, *y, *width, *height], text),
            _ => {}
        }
    }
    for (at, _) in &laid.drawings.copies {
        say(format!("drawing-button {id}/copy-formula"), *at, "");
    }
    let waiting = laid.drawings.ones.iter().filter(|used| matches!(&*used.one.state.borrow(), State::New)).count();
    if waiting > 0 {
        say(format!("drawing-waits {id}"), [0.; 4], &waiting.to_string());
    }
}

/// The helper as it runs. What it is told is written, and what it says
/// read, on threads of their own: one that hangs holds up neither.
struct Helper {
    child: Child,
    ask: mpsc::Sender<String>,
    lines: mpsc::Receiver<Vec<u8>>,
    /// Whether it answered before.
    proven: bool,
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Helper {
    fn start() -> Option<Helper> {
        let program = crate::beside::program("MOONSHIP_DRAW", "moonship-draw")?;
        // Nothing of this process: neither its environment nor its folder.
        let mut child = Command::new(program).env_clear().current_dir("/").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let (input, output) = (child.stdin.take(), child.stdout.take());
        let ((ask, asked), (say, lines)) = (mpsc::channel::<String>(), mpsc::channel());
        let helper = Helper { child, ask, lines, proven: false };
        let (mut input, mut output) = (input?, BufReader::new(output?));
        let named = |name: &str| std::thread::Builder::new().name(name.into());
        named("moonship-draw-ask").spawn(move || {
            for line in asked {
                if input.write_all(line.as_bytes()).and_then(|()| input.flush()).is_err() {
                    return;
                }
            }
        }).ok()?;
        named("moonship-draw-hear").spawn(move || {
            loop {
                let mut line = Vec::new();
                let read = output.by_ref().take(HEAVIEST).read_until(b'\n', &mut line);
                if read.is_err() || line.last() != Some(&b'\n') || say.send(line).is_err() {
                    return;
                }
            }
        }).ok()?;
        Some(helper)
    }

    /// Its answer to one asking, which has `id`.
    fn answer(&mut self, id: u64, asking: &J) -> Result<J, Why> {
        self.ask.send(asking.text() + "\n").map_err(|_| Why::Gone)?;
        match self.lines.recv_timeout(PATIENCE) {
            Ok(line) => {
                let said = String::from_utf8(line).ok().and_then(|line| J::parse(&line)).filter(|said| said.num("id") == Some(id as f64));
                self.proven |= said.is_some();
                said.ok_or(Why::Gone)
            }
            // It gives up sooner by itself, and says so: one that never said
            // anything is slow to start, whatever it was asked.
            Err(RecvTimeoutError::Timeout) => Err(if self.proven { Why::Slow } else { Why::Gone }),
            Err(RecvTimeoutError::Disconnected) => Err(Why::Gone),
        }
    }
}

/// What the helper says to `asking`. One that did not answer is let go;
/// where it had answered before, another is asked once more: it may have
/// ended at rest.
fn answer(helper: &mut Option<Helper>, id: u64, asking: &J) -> Result<J, Why> {
    loop {
        if helper.is_none() {
            *helper = Helper::start();
        }
        let Some(held) = helper else { return Err(Why::Gone) };
        let proven = held.proven;
        match held.answer(id, asking) {
            Ok(said) => return Ok(said),
            Err(why) => {
                *helper = None;
                if why != Why::Gone || !proven {
                    return Err(why);
                }
            }
        }
    }
}

/// Paints one so many pixels wide, for the renderer to draw.
fn paint(list: &List, width: usize, key: u64, held: &Arc<AtomicUsize>) -> Option<Pixels> {
    let (width, height, pixels) = list.paint(width, None)?;
    renderer::give_picture(key, width, height, pixels);
    Some(Pixels::new(key, width, height, held))
}

/// What the helper said, as it is drawn `scale` times as large as `points`
/// and `room` ask for: a list, how wide it is painted, and its picture,
/// where there is room for one that nobody sees yet.
fn made(said: &J, (points, room, scale): (f64, f64, f64), key: u64, held: &Arc<AtomicUsize>) -> Result<(Arc<List>, usize, Option<Pixels>), Why> {
    if said.get("no").is_some() {
        return Err(Why::read(said));
    }
    let list = List::read(said).ok_or(Why::Gone)?;
    let width = list.wide(list.width * fit(&list, points, room) * scale);
    let ahead = held.load(Relaxed) < PAINTED_MOST;
    let pixels = if ahead { Some(paint(&list, width, key, held).ok_or(Why::Gone)?) } else { None };
    Ok((Arc::new(list), width, pixels))
}

/// The thread's work, until the App goes.
fn work(jobs: &mpsc::Receiver<Job>, news: &mpsc::Sender<News>, wakers: &Wakers, held: &Arc<AtomicUsize>) {
    let (mut helper, mut letters) = (None, Letters::default());
    let (mut next, mut woke) = (None, Instant::now());
    loop {
        let job = match next.take() {
            Some(job) => job,
            None => match jobs.recv_timeout(REST) {
                Ok(job) => job,
                Err(RecvTimeoutError::Timeout) => {
                    helper = None;
                    // Nothing to let go of any more: until there is a job.
                    let Ok(job) = jobs.recv() else { return };
                    job
                }
                Err(RecvTimeoutError::Disconnected) => return,
            },
        };
        let told = match job {
            Job::Ask { id, what, text, colors, points, room, scale, key } => {
                let said = answer(&mut helper, id, &asking(id, what, &text, colors, &mut letters));
                News::Asked { id, colors, said: said.and_then(|said| made(&said, (points, room, scale), key, held)), key }
            }
            Job::Paint { id, list, width, key } => News::Painted { id, key, pixels: paint(&list, width, key, held) },
            Job::File { id, list, ground } => {
                let made = file(&list, ground).map_err(|why| eprintln!("moonship: a drawing was not made a picture: {why}"));
                News::File { id, bytes: made.ok().map(Arc::new) }
            }
        };
        if news.send(told).is_err() {
            return;
        }
        next = jobs.try_recv().ok();
        if next.is_none() || woke.elapsed() >= OFTEN {
            wakers.lock().unwrap_or_else(PoisonError::into_inner).retain(|waker| waker.upgrade().inspect(|waker| waker.wake()).is_some());
            woke = Instant::now();
        }
    }
}

/// The line that asks for one, as `draw/src/lib.rs` reads it.
fn asking(id: u64, what: What, text: &str, colors: Colors, letters: &mut Letters) -> J {
    let hex = |[r, g, b]: Rgb| format!("{r:02x}{g:02x}{b:02x}");
    let what = match what {
        What::Diagram => "diagram",
        What::Block => "block",
        What::Line => "line",
        What::Picture => "picture",
    };
    // The clock on the wall: a plan with dates says which day is today.
    let now = crate::chat::js::now_ms();
    let now = now + 1000. * crate::sys::utc_offset((now / 1000.) as u64) as f64;
    J::obj()
        .with("id", id)
        .with("what", what)
        .with("text", text)
        .with("dark", colors.dark)
        .with("paper", hex(colors.paper))
        .with("ink", hex(colors.ink))
        .with("accent", hex(colors.accent))
        .with("now", now)
        .with("widths", letters.widths(text))
}

/// One as the bytes of a PNG, over its ground.
pub fn file(list: &List, ground: Rgb) -> Result<Vec<u8>, String> {
    let [r, g, b] = ground;
    let (width, height, pixels) = list.paint(large(list).0 as usize, Some((u32::from_be_bytes([r, g, b, 0xff]), AROUND))).ok_or("it cannot be drawn")?;
    desktop::png::encode(width, height, &pixels)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::app::{theme::DARK, windows::{Own, enter}};
    use std::collections::HashSet;

    /// What the helper said of a text, as if it had been asked: how large it
    /// drew it, or why not.
    pub fn said(what: What, text: &str, said: Result<(f64, f64), Why>) -> Rc<One> {
        let one = one(what, false, text);
        let kind = if what == What::Diagram { "gantt" } else { "formula" };
        let state = said.map(|(width, height)| {
            let list = J::obj().with("kind", kind).with("w", width).with("h", height).with("base", height * 0.75).with("items", J::Arr(vec![]));
            State::Drawn(Arc::new(List::read(&list).expect("a list")))
        });
        one.state.replace(state.unwrap_or_else(State::Not));
        one.turn.set(one.turn.get() + 1);
        one
    }

    fn laid(source: &str, open: bool, room: f64, texts: &[usize]) -> Laid {
        markdown(source, open, room, Ink::Label, &texts.iter().copied().collect())
    }

    /// What stands beside the words of a text: what is over and under its
    /// drawings.
    fn beside(laid: &Laid) -> Vec<String> {
        let word = |deco: &Deco| match deco {
            Deco::Word { text, .. } => Some(text.clone()),
            Deco::Does { press, .. } => Some(press.does.word().to_owned()),
            Deco::Copy { text, .. } => Some(format!("Copy {text:?}")),
            _ => None,
        };
        let mut words: Vec<String> = laid.decos.iter().filter_map(word).collect();
        words.sort();
        words
    }

    fn drawn(laid: &Laid) -> usize {
        laid.lines.iter().flat_map(|line| &line.runs).filter(|run| run.drawn.is_some()).count()
    }

    /// What a person wrote lies in a bubble as wide as its words and boxes
    /// have to be, each line on one of its own, with the marks it was typed
    /// with.
    #[test]
    fn what_one_wrote_has_a_bubble_as_wide_as_it_needs() {
        let of = |text: &str, most: f64| super::said(&markdown::typed(text, 0), most, &Parts::default());
        let right = |laid: &Laid| laid.lines.iter().filter_map(|line| line.runs.last().map(|run| line.x + run.x + run.width)).fold(0., f64::max);
        let boxes = |laid: &Laid| laid.decos.iter().filter_map(|deco| if let Deco::Fill { x, width, .. } = deco { Some(x + width) } else { None }).collect::<Vec<_>>();
        let marks = |laid: &Laid| laid.decos.iter().filter_map(|deco| if let Deco::Word { text, x, width, .. } = deco { Some((text.clone(), wide(Style::Body, text) <= *width && *x >= -2.)) } else { None }).collect::<Vec<_>>();
        let words = of("Fix it\n  now, please", 500.);
        assert_eq!((words.lines.len(), words.height, words.widest), (2, 42., right(&words)));
        // A box, and a line across, go no further than what is widest.
        let code = of("Run this:\n```sh\nmake\n```\n---\nand tell me", 500.);
        assert!(code.widest < 260. && boxes(&code) == [code.widest; 2], "{} {:?}", code.widest, boxes(&code));
        let wide_code = of(&format!("```\nlet {} = 1;\n```", "a".repeat(40)), 500.);
        assert!(wide_code.widest < 500. && wide_code.widest >= right(&wide_code) + 14. && wide_code.lines.len() == 1);
        // As wide as it may be, and there its lines wrap.
        let long = of(&format!("Look:\n```\nlet {} = 1;\n```", "a".repeat(140)), 500.);
        assert!((480. ..=500.).contains(&long.widest) && long.lines.len() > 2 && right(&long) <= 500. - 14., "{}", long.widest);
        let words = |laid: &Laid| laid.lines.iter().map(|line| line.runs.iter().map(|run| run.text.as_str()).collect::<String>()).collect::<Vec<_>>();
        let sentence = "A sentence that is a little longer than the bubble is wide, so that it goes on in the next line";
        assert_eq!(words(&of(&format!("{sentence}\n```\nmake\n```"), 400.))[..2], words(&of(sentence, 400.))[..]);
        let list = of("3. yes\n5. no\n12) later\n\n+ more", 500.);
        assert_eq!(marks(&list), [("3.".to_owned(), true), ("5.".to_owned(), true), ("12)".to_owned(), true), ("+".to_owned(), true)]);
        assert!(list.lines[..3].iter().all(|line| line.x == list.lines[0].x));
    }

    #[test]
    fn a_diagram_is_drawn_once_its_fence_is_closed_and_is_text_again_when_that_is_asked() {
        let source = "Before\n\n```mermaid\ngantt\n  a :1d\n```\n\nAfter";
        let (text, at) = ("gantt\n  a :1d", source.find("gantt").unwrap());
        let copy = format!("Copy {text:?}");
        // As it is written nothing is asked for.
        let written = laid(&source[..source.find("\n```\n\n").unwrap()], true, 600., &[]);
        assert!(written.drawings.ones.is_empty() && beside(&written) == [copy.as_str(), "Mermaid"], "{:?}", beside(&written));
        let whole = laid(source, false, 600., &[]);
        assert!(whole.drawings.ones.len() == 1 && drawn(&whole) == 0 && beside(&whole) == beside(&written));
        said(What::Diagram, text, Ok((300., 120.)));
        assert!(!whole.drawings.stands(&Parts::default()));
        let picture = laid(source, false, 600., &[]);
        assert!(picture.drawings.stands(&Parts::default()) && !picture.drawings.stands(&Parts { texts: HashSet::from([at]), ..Parts::default() }));
        assert_eq!(beside(&picture), [copy.as_str(), "Gantt chart", "Open Large", "Show Text"]);
        assert_eq!((drawn(&picture), picture.lines.len()), (1, 3));
        let shown = laid(source, false, 600., &[at]);
        assert_eq!((drawn(&shown), beside(&shown)), (0, vec![copy, "Mermaid".into(), "Show Diagram".into()]));
        assert_eq!(shown.height, whole.height);
    }

    #[test]
    fn what_is_not_drawn_keeps_its_text_and_says_why_over_it() {
        let source = "```mermaid\ngantt\n```\n\n$$x$$\n\nand $y$";
        let line = |line, wrong: &str| Why::Line(line, wrong.to_owned());
        for (why, words) in [
            (line(Some(3), ""), "Not drawn: line 3 could not be read."),
            (line(Some(3), "unexpected `]`"), "Not drawn: line 3 could not be read: unexpected `]`."),
            (line(None, ""), "Not drawn: this diagram could not be read."),
            (line(None, "nothing in it."), "Not drawn: this diagram could not be read: nothing in it."),
            (Why::Kind, "Not drawn: Moonship cannot draw this kind yet."),
            (Why::Large, "Not drawn: it is too large."),
        ] {
            said(What::Diagram, "gantt", Err(why));
            let laid = laid(source, false, 600., &[]);
            assert!(drawn(&laid) == 0 && beside(&laid) == ["Copy \"gantt\"", "Mermaid", words], "{:?}", beside(&laid));
            // Between the head of its block and its first line.
            let ends = |of: &str| laid.decos.iter().find_map(|deco| if let Deco::Word { y, height, text, .. } = deco { (text == of).then_some(y + height) } else { None }).unwrap();
            assert!(ends("Mermaid") < ends(words) && ends(words) < laid.lines[0].y, "{words}");
        }
        // One line is all that is told of what is wrong, however much that is.
        let long = format!("{{\"no\":\"line\",\"line\":2,\"said\":\"{}\"}}", "a [".repeat(400));
        let long = Why::read(&J::parse(&long).unwrap());
        assert!(long.words().chars().count() < TOLD + 60);
        // A formula says it under its lines, and is left as it was written
        // among words.
        said(What::Block, "x", Err(Why::Formula));
        said(What::Line, "y", Err(Why::Formula));
        let formulas = laid(source, false, 600., &[]);
        assert_eq!(beside(&formulas).iter().filter(|word| *word == "Not drawn: this formula could not be read.").count(), 1);
        let words: Vec<String> = formulas.lines.iter().map(super::super::feed::line_text).collect();
        assert_eq!(words, ["gantt", "$$x$$", "and $y$"]);
    }

    /// Without the helper nothing is drawn; one Try Again has all drawn
    /// that it left, a formula among words too, which has none of its own.
    #[test]
    fn try_again_is_for_all_that_the_helper_left() {
        let source = "```mermaid\ngantt\n```\n\nand $y$\n\n```mermaid\npie\n```";
        said(What::Diagram, "gantt", Err(Why::Gone));
        said(What::Line, "y", Err(Why::Gone));
        said(What::Diagram, "pie", Err(Why::Kind));
        let left = laid(source, false, 600., &[]);
        assert_eq!(beside(&left).iter().filter(|word| *word == "Try Again").count(), 1);
        let pressed = |laid: &Laid| laid.decos.iter().find_map(|deco| if let Deco::Does { press, .. } = deco { (press.does == Does::TryAgain).then_some(press.one.id) } else { None }).unwrap();
        let of = pressed(&left);
        desk(|desk| desk.try_again(of));
        let again = laid(source, false, 600., &[]);
        let new = |laid: &Laid| laid.drawings.ones.iter().filter(|used| matches!(&*used.one.state.borrow(), State::New)).map(|used| used.one.text.clone()).collect::<Vec<_>>();
        assert_eq!(new(&again), ["gantt", "y"]);
        assert!(!beside(&again).contains(&"Try Again".to_owned()) && !left.drawings.stands(&Parts::default()));
        // Of those that took too long only the one that is pressed.
        said(What::Diagram, "gantt", Err(Why::Slow));
        said(What::Diagram, "pie", Err(Why::Slow));
        said(What::Line, "y", Err(Why::Formula));
        let slow = laid(source, false, 600., &[]);
        assert_eq!(beside(&slow).iter().filter(|word| *word == "Try Again" || *word == "Not drawn: it took too long.").count(), 4);
        let of = pressed(&slow);
        desk(|desk| desk.try_again(of));
        assert_eq!(new(&laid(source, false, 600., &[])), ["gantt"]);
        // Where there is no room behind the words it stands under them.
        for room in [140., 200., 600.] {
            let narrow = laid(source, false, room, &[]);
            for deco in &narrow.decos {
                let Deco::Does { x, y, width, height, press } = deco else { continue };
                assert!(press.does != Does::TryAgain || x + width <= room && narrow.decos.iter().all(|other| !matches!(other, Deco::Word { x: left, y: top, text, style, .. } if (top - y).abs() < height - 1. && left + wide(*style, text) > *x)), "{room}");
            }
        }
    }

    /// A drawing is one for all windows: each that has one in its chats is
    /// told as it comes, whichever had it drawn, for as long as it is open.
    #[test]
    fn every_window_with_a_drawing_is_woken_for_it() {
        said(What::Line, "y", Err(Why::Formula));
        let laid = laid("and $y$", false, 600., &[]);
        let told = || desk(|desk| desk.wakers.lock().unwrap().iter().filter(|waker| waker.upgrade().is_some()).count());
        let (one, other) = (Own::default(), Own::default());
        for (window, count) in [(&one, 1), (&other, 2), (&one, 2)] {
            let _here = enter(window);
            laid.drawings.ask(&Waker::default(), &DARK, 2.);
            assert_eq!(told(), count);
        }
        drop(one);
        assert_eq!(told(), 1);
    }

    #[test]
    fn a_text_too_long_to_be_drawn_is_not_asked_for() {
        let long = "x".repeat(LONGEST_FORMULA + 1);
        assert!(matches!(&*one(What::Block, false, &long).state.borrow(), State::Not(Why::Large)));
        assert!(matches!(&*one(What::Diagram, false, &long).state.borrow(), State::New));
    }

    #[test]
    fn a_picture_is_no_wider_than_its_room_and_no_higher_than_any_is() {
        said(What::Diagram, "gantt", Ok((1000., 400.)));
        said(What::Diagram, "pie", Ok((100., 9600.)));
        said(What::Block, "x", Ok((800., 80.)));
        said(What::Line, "y", Ok((900., 90.)));
        let source = "```mermaid\ngantt\n```\n\n```mermaid\npie\n```\n\n$$x$$\n\nand $y$ on\n\n| a | b |\n|---|---|\n| $y$ | c |";
        for room in [300., 700., 1400.] {
            let laid = laid(source, false, room, &[]);
            let sizes: Vec<(f64, f64)> = laid.lines.iter().flat_map(|line| &line.runs).filter_map(|run| run.drawn.as_ref()).map(|one| (one.width, one.height)).collect();
            assert_eq!(sizes.len(), 5);
            for (width, height) in sizes {
                assert!(width <= room + 0.01 && height <= HIGHEST + 0.01, "{width} × {height} in {room}");
            }
        }
        // Where there is room, as large as the words around it.
        let laid = laid(source, false, 1400., &[]);
        let points = Style::Body.font().0;
        assert!((laid.lines[0].runs[0].width - 1000. * points / POINTS).abs() < 0.01);
    }

    /// Its words stand on the line of the words around it, which is as much
    /// higher as it needs; in a table too, where the cells beside it have
    /// their words on that line.
    #[test]
    fn a_formula_stands_on_the_line_of_its_words() {
        said(What::Line, "y", Ok((60., 80.)));
        let laid = laid("Some $y$ words\n\n| a | b |\n|---|---|\n| cell | $y$ |", false, 600., &[]);
        let line = laid.lines.iter().find(|line| line.runs.iter().any(|run| run.text == "Some ")).unwrap();
        let own = line.height - line.over - line.under;
        assert!(line.over > 0. && line.under > 0. && line.height >= 80. * Style::Body.font().0 / POINTS, "{line:?}");
        let formula = line.runs.iter().find_map(|run| run.drawn.as_ref()).unwrap();
        let stands_at = line.over + stands(Style::Body, own);
        assert!(stands_at >= formula.base.unwrap() && line.height - stands_at >= formula.height - formula.base.unwrap(), "{line:?}");
        let cells: Vec<(&str, f64)> = laid.lines.iter().rev().take(2).map(|line| (line.runs[0].text.as_str(), line.y + line.over)).collect();
        assert!(cells[0].0 == "$y$" && cells[1].0 == "cell" && (cells[0].1 - cells[1].1).abs() < 0.01, "{cells:?}");
    }

    /// An answer folds by how long it is as it was written: one that is read
    /// does not fold as its diagram comes.
    #[test]
    fn an_answer_does_not_fold_because_it_is_drawn() {
        let source = "Before\n\n```mermaid\ngantt\n```\n\nAfter";
        let before = laid(source, false, 600., &[]);
        said(What::Diagram, "gantt", Ok((300., 900.)));
        let after = laid(source, false, 600., &[]);
        assert!(after.height > before.height + 500. && !after.folds(before.height + 1., 100.));
        assert!(after.folds(before.height - 1., 100.) && !after.folds(before.height - 1., after.height));
    }

    /// What stands in no text any more goes, and of what was painted what
    /// was out of sight the longest.
    #[test]
    fn what_was_painted_is_let_go_of_once_it_is_much() {
        let held = desk(|desk| desk.held.clone());
        let paint = |one: &Rc<One>, key: u64, ago: u64| {
            let pixels = Some(Pixels::new(key, 2048, 4096, &held));
            let painted = Painted { key, of: one.list().unwrap(), width: 2048, pixels, seen: Instant::now().checked_sub(Duration::from_millis(ago)).unwrap() };
            one.painted.borrow_mut().push(painted);
        };
        // 32 MB each: two are kept, and what is in sight whatever it takes.
        let ones = ["a", "b", "c", "d"].map(|text| said(What::Diagram, text, Ok((300., 600.))));
        for (one, (key, ago)) in ones.iter().zip([(1, 60_000), (2, 90_000), (3, 0), (4, 30_000)]) {
            paint(one, key, ago);
        }
        let _gone = said(What::Diagram, "e", Ok((300., 600.))).id;
        desk(Desk::sweep);
        let kept = || ones.iter().map(|one| one.painted.borrow().len()).collect::<Vec<_>>();
        assert_eq!(kept(), [0, 0, 1, 1]);
        assert_eq!(desk(|desk| (desk.ones.len(), desk.ids.len())), (4, 4));
        // As very much goes by, what was in sight a moment ago goes too, the
        // oldest first: eight are kept then.
        for (key, ago) in (5..15).zip([400, 900, 100, 800, 200, 700, 300, 600, 500, 1000]) {
            paint(&ones[0], key, ago);
        }
        desk(Desk::sweep);
        assert_eq!(kept(), [7, 0, 1, 0]);
        assert_eq!(ones[0].painted.borrow().iter().map(|one| one.key).collect::<Vec<_>>(), [5, 7, 9, 10, 11, 12, 13]);
        assert_eq!(held.load(Relaxed), PAINTED_EVER);
        drop(ones);
        desk(Desk::sweep);
        assert_eq!(held.load(Relaxed), 0);
    }

    /// An answer may have thousands of formulas, each as large as any is:
    /// past what is kept none is painted before somebody sees it, and one in
    /// a table that moves sideways is seen once it is moved there.
    #[test]
    fn no_more_is_painted_before_it_is_seen_than_is_kept() {
        let held = Arc::new(AtomicUsize::new(0));
        let said = J::obj().with("kind", "formula").with("w", 720.).with("h", 2400.).with("items", J::Arr(vec![]));
        let of = |key: u64| made(&said, (POINTS, 720., 2.), key, &held).unwrap();
        let mut all: Vec<_> = (1..=100).map(of).collect();
        // Of 27.6 MB each.
        assert_eq!(all.iter().filter(|(_, _, pixels)| pixels.is_some()).count(), 3);
        assert!(all.iter().all(|(list, width, _)| (list.width, *width) == (720., 1440)));
        all.clear();
        assert!(held.load(Relaxed) == 0 && of(101).2.is_some());

        let row = |cell: &dyn Fn(usize) -> String| (0..30).map(|n| format!("| {} ", cell(n))).collect::<String>() + "|\n";
        let ones: Vec<Rc<One>> = (0..30).map(|n| super::tests::said(What::Line, &format!("t_{n}"), Ok((200., 40.)))).collect();
        let laid = laid(&(row(&|_| "a".into()) + &row(&|_| "-".into()) + &row(&|n| format!("$t_{n}$"))), false, 600., &[]);
        let seen = |pan: f64| {
            let mut marks = Vec::new();
            text::paint(&laid, &mut Paint { marks: &mut marks, scale: 1. }, &crate::app::theme::DARK, 0, 0, Rect { x: 0, y: 0, width: 600, height: 400 }, (None, None), &[pan]);
            ones.iter().map(|one| !one.painted.borrow().is_empty()).collect::<Vec<_>>()
        };
        let first = seen(0.);
        assert!(first[..2].iter().all(|seen| *seen) && !first[5..].iter().any(|seen| *seen), "{first:?}");
        assert!(!first[29] && seen(laid.pans[0].most())[29]);
    }

    /// The samples of `draw/tests/samples.md` as this computer paints them,
    /// a sheet for each kind in a dark theme and in a light one.
    #[test]
    #[ignore = "pictures, made by hand: MOONSHIP_DRAW=<helper> MOONSHIP_DRAWINGS=<folder> cargo test --bin moonship -- --ignored pictures_of_the_samples"]
    fn pictures_of_the_samples() {
        const WIDE: usize = 2400;
        const GAP: usize = 40;
        let Some(folder) = std::env::var_os("MOONSHIP_DRAWINGS").map(std::path::PathBuf::from) else { return };
        std::fs::create_dir_all(&folder).unwrap();
        let (mut helper, mut letters) = (None, Letters::default());
        let all = include_str!("../../../../../draw/tests/samples.md");
        let looks = [("dark", [0x0b, 0x0b, 0x0c], [0xe8, 0xe8, 0xed], [0x4f, 0x7d, 0xff]), ("light", [0xf3, 0xf3, 0xf4], [0x1d, 0x1d, 0x1f], [0x2f, 0x62, 0xf0])];
        for (look, paper, ink, accent) in looks {
            let colors = Colors { dark: look == "dark", paper, ink, accent };
            // A sheet: how high its rows are so far, and where each picture is.
            type Sheet = (usize, usize, usize, Vec<(usize, usize, usize, Vec<u8>)>);
            let mut sheets: HashMap<String, Sheet> = HashMap::new();
            for (id, part) in (1..).zip(all.split("\n## ").skip(1)) {
                let (name, rest) = part.split_once('\n').unwrap();
                let (kind, text) = rest.split_once("```").unwrap().1.split_once('\n').unwrap();
                let what = if kind == "mermaid" { What::Diagram } else { What::Block };
                let said = answer(&mut helper, id, &asking(id, what, text.split_once("\n```").unwrap().0, colors, &mut letters)).unwrap();
                let Some(list) = List::read(&said) else {
                    println!("{name}: {}", Why::read(&said).words());
                    continue;
                };
                let width = (list.width * 1.5).min((WIDE - 2 * GAP) as f64) as usize;
                let (width, height, pixels) = list.paint(width, Some((u32::from_be_bytes([paper[0], paper[1], paper[2], 0xff]), 0.))).unwrap();
                let (x, y, high, pictures) = sheets.entry(format!("{look}-{}", list.kind)).or_insert((GAP, GAP, 0, vec![]));
                if *x + width + GAP > WIDE {
                    (*x, *y, *high) = (GAP, *y + *high + GAP, 0);
                }
                pictures.push((*x, *y, width, pixels));
                (*x, *high) = (*x + width + GAP, height.max(*high));
            }
            for (name, (_, y, high, pictures)) in sheets {
                let height = y + high + GAP;
                let mut sheet = [paper[2], paper[1], paper[0], 0xff].repeat(WIDE * height);
                for (x, y, width, pixels) in pictures {
                    for (row, line) in pixels.chunks_exact(width * 4).enumerate() {
                        for (to, from) in sheet[((y + row) * WIDE + x) * 4..].as_chunks_mut::<4>().0.iter_mut().zip(line.as_chunks::<4>().0) {
                            *to = [from[2], from[1], from[0], from[3]];
                        }
                    }
                }
                desktop::png::write(&folder.join(format!("{name}.png")), WIDE, height, &sheet).unwrap();
            }
        }
    }
}

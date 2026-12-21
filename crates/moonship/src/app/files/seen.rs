//! A file that is not text to edit: a picture shown as it is meant, to fit
//! or at its own size, larger or smaller, the pictures of its folder a key
//! away; a PDF page by page, as a picture each; text too large to edit, read
//! only, a part at a time (`big`); anything else said for what it is, with
//! its size. All of it is
//! read through the Core of the computer the file is on, in pieces, off the
//! window's thread.
use super::layout::{Bounds, Canvas, bottom, px, rect, right};
use super::{Action, Files};
use crate::app::{
    attached::bytes,
    card::tint,
    connection::Connection,
    glyphs::Style,
    icons::Icon,
    renderer::{self, Align, Mark},
    sidebar::Rect,
};
use crate::review::files::{self, Act, Answer, Call, Info, Issue, Kind, PIECE};
use std::sync::{Arc, mpsc};

/// The largest picture read, and the most pixels it may have.
const MOST_BYTES: u64 = 64 << 20;
const MOST_PIXELS: usize = 60_000_000;
/// The widest or tallest picture given to the screen: a larger one is made
/// smaller first.
const SIDE: usize = 8192;
/// The steps of zoom, in pixels of the screen for one of the picture.
const STEPS: [f64; 13] = [0.05, 0.1, 0.25, 0.33, 0.5, 0.67, 1., 1.5, 2., 3., 4., 6., 8.];

/// Pixels of a PDF's page for a point of it, and the most on either side:
/// a page is never more than 4096 × 4096 pixels, 64 MB, whatever size it
/// says it is.
const PAGE_SCALE: f64 = 2.;
const PAGE_SIDE: usize = 4096;
const PAGE_BYTES: usize = 64 << 20;
/// How far the wheel goes past a page's end before the next page comes.
const TURN: f64 = 120.;

/// What a picture's name ends in.
const PICTURES: [&str; 12] = ["png", "jpg", "jpeg", "gif", "bmp", "tif", "tiff", "webp", "heic", "heif", "ico", "icns"];

pub(super) fn picture_name(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, end)| PICTURES.iter().any(|p| p.eq_ignore_ascii_case(end)))
}

/// What the first bytes of a file say it is.
fn picture_bytes(data: &[u8]) -> bool {
    data.starts_with(b"\x89PNG")
        || data.starts_with(&[0xff, 0xd8, 0xff])
        || data.starts_with(b"GIF8")
        || data.starts_with(b"BM")
        || data.starts_with(b"II*\0")
        || data.starts_with(b"MM\0*")
        || data.get(..4) == Some(b"RIFF") && data.get(8..12) == Some(b"WEBP")
        || data.get(4..8) == Some(b"ftyp")
}

pub(super) struct Picture {
    key: u64,
    width: usize,
    height: usize,
    /// Some of it is see-through: a checkered ground shows under it.
    clear: bool,
}

/// Drawings of SVGs a view waits for, in the whole App: no more than two
/// at once, the others wait their turn. A view that gives one up, as it
/// goes or draws other text, gives its turn back: a drawing that never
/// ends keeps none for good.
static DRAWINGS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
const DRAWINGS_MOST: usize = 2;
/// Drawings still going, given up or not: past so many nothing more is
/// handed to AppKit until some end.
static GOING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
const GOING_MOST: usize = 4;
/// A drawing under way so long, or a turn waited for so long, is said to
/// take too long.
const SLOW: std::time::Duration = std::time::Duration::from_secs(4);

/// A turn to draw: given back once, by the drawing that ends or by the
/// view that gives it up, whichever is first.
#[derive(Clone)]
struct Turn(std::sync::Arc<std::sync::atomic::AtomicBool>);

/// Why there is no turn now.
#[derive(Debug, PartialEq, Eq)]
enum NoTurn {
    /// Two drawings are waited for.
    Taken,
    /// Drawings given up have not ended.
    Stuck,
}

impl Turn {
    fn take() -> Result<Turn, NoTurn> {
        use std::sync::atomic::Ordering::SeqCst;
        GOING.try_update(SeqCst, SeqCst, |n| (n < GOING_MOST).then_some(n + 1)).map_err(|_| NoTurn::Stuck)?;
        if DRAWINGS.try_update(SeqCst, SeqCst, |n| (n < DRAWINGS_MOST).then_some(n + 1)).is_err() {
            GOING.fetch_sub(1, SeqCst);
            return Err(NoTurn::Taken);
        }
        Ok(Turn(std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false))))
    }

    /// The turn goes back, if it was not given back already.
    fn give_back(&self) {
        use std::sync::atomic::Ordering::SeqCst;
        if !self.0.swap(true, SeqCst) {
            DRAWINGS.fetch_sub(1, SeqCst);
        }
    }

    /// The drawing ended.
    fn ended(self) {
        self.give_back();
        GOING.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// What a person is told of a drawing that failed; the call that failed
/// goes to the log.
fn failed(why: &str) -> &'static str {
    eprintln!("svg: {why}");
    if why.starts_with("NSImage initWithData") {
        "macOS could not read it as a picture. Its text is under Source."
    } else if why.starts_with("NSImage size") {
        "It has no size macOS can draw. Its text is under Source."
    } else {
        "macOS could not draw it. Its text is under Source."
    }
}

/// An SVG's picture, drawn from its text off the window's thread, by
/// AppKit on a Mac; drawn again once the text changed since. One drawing
/// at a time for a view, the last text wanted next; never more than 4096
/// pixels on a side, 64 MB. What is refused is never handed to AppKit.
#[derive(Default)]
pub(super) struct Drawing {
    /// The hash of the text drawn, or being drawn.
    from: Option<u64>,
    picture: Option<Picture>,
    /// Why it is not drawn, in words for a person, and whether it was
    /// refused before anything drew it.
    problem: Option<&'static str>,
    refused: bool,
    waiting: Option<(mpsc::Receiver<Result<Picture, String>>, std::time::Instant)>,
    /// The turn of the drawing waited for.
    turn: Option<Turn>,
    /// Since when it waits for a turn, and why there is none.
    queued: Option<(std::time::Instant, NoTurn)>,
}

impl Drop for Drawing {
    /// A drawing given up gives its turn back, ended or not.
    fn drop(&mut self) {
        if let Some(turn) = self.turn.take() {
            turn.give_back();
        }
    }
}

impl Drawing {
    /// Takes the picture drawn, and draws `text` when it is not what was
    /// drawn, unless a drawing is on its way or two are in the App.
    pub(super) fn keep_up(&mut self, view: desktop::window::View, text: &str) {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::hash::DefaultHasher::new();
        text.hash(&mut hasher);
        let key = hasher.finish();
        if let Some((waiting, since)) = &self.waiting {
            match waiting.try_recv() {
                Ok(drawn) => {
                    (self.picture, self.problem, self.refused) = match drawn {
                        Ok(picture) => (Some(picture), None, false),
                        Err(why) => (None, Some(failed(&why)), false),
                    };
                }
                Err(mpsc::TryRecvError::Disconnected) => (self.picture, self.problem, self.refused) = (None, Some(failed("the drawing stopped")), false),
                // Other text over a drawing that takes long: that one is
                // given up, with its turn, and this one is drawn.
                Err(mpsc::TryRecvError::Empty) if since.elapsed() >= SLOW && self.from != Some(key) => {}
                Err(mpsc::TryRecvError::Empty) => {
                    // Said once it is slow.
                    if let Some(left) = SLOW.checked_sub(since.elapsed()) {
                        view.waker().wake_after(left + std::time::Duration::from_millis(20));
                    }
                    return;
                }
            }
            self.waiting = None;
            if let Some(turn) = self.turn.take() {
                turn.give_back();
            }
        }
        if self.from == Some(key) {
            return;
        }
        if let Some(refusal) = super::svg_safe::refused(text) {
            self.from = Some(key);
            (self.picture, self.problem, self.refused) = (None, Some(refusal.why), true);
            return;
        }
        let turn = match Turn::take() {
            Ok(turn) => turn,
            Err(why) => {
                // Said once it waits long: the slow card and Show Source.
                let since = self.queued.take().map_or_else(std::time::Instant::now, |(since, _)| since);
                self.queued = Some((since, why));
                view.waker().wake_after(std::time::Duration::from_millis(250));
                return;
            }
        };
        self.queued = None;
        self.from = Some(key);
        let (tx, rx) = mpsc::channel();
        let (bytes, waker, drawing) = (text.as_bytes().to_vec(), view.waker(), turn.clone());
        let started = std::thread::Builder::new().name("svg-drawn".into()).spawn(move || {
            let drawn = desktop::svg::render(&bytes, PAGE_SCALE, PAGE_SIDE).map(|(width, height, pixels)| {
                let clear = pixels.as_chunks::<4>().0.iter().any(|px| px[3] < 255);
                given(width, height, pixels, clear)
            });
            drawing.ended();
            // Gone unwanted: what it gave the screen goes too.
            if let Err(mpsc::SendError(drawn)) = tx.send(drawn) {
                drop(drawn);
            } else {
                waker.wake();
            }
        });
        match started {
            Ok(_) => {
                self.waiting = Some((rx, std::time::Instant::now()));
                self.turn = Some(turn);
                view.waker().wake_after(SLOW + std::time::Duration::from_millis(20));
            }
            Err(_) => {
                turn.ended();
                (self.problem, self.refused) = (Some("There is no thread to draw it on now. Its text is under Source."), false);
            }
        }
    }

    fn slow(&self) -> bool {
        self.waiting.as_ref().is_some_and(|(_, since)| since.elapsed() >= SLOW) || self.queued.as_ref().is_some_and(|(since, _)| since.elapsed() >= SLOW)
    }

    /// What the slow card says: why it waits.
    fn slow_words(&self) -> (&'static str, &'static str) {
        match &self.queued {
            Some((_, NoTurn::Taken)) if self.waiting.is_none() => ("Other SVGs are being drawn", "This one is drawn once one of them is done or closed. Its text is under Source."),
            Some((_, NoTurn::Stuck)) if self.waiting.is_none() => ("Other SVGs never finished drawing", "Nothing more is drawn until Moonship opens again. Its text is under Source."),
            _ => ("This SVG takes too long to draw", "Its text is under Source."),
        }
    }

    /// The picture fitted in the view, no larger than it is; or why it is
    /// not there.
    pub(super) fn draw(&self, c: &mut Canvas, b: Bounds) {
        let body = b.body;
        let p = |x| px(b.scale, x);
        if let Some(picture) = &self.picture {
            let room = (f64::from(body.width - p(48.)).max(1.), f64::from(body.height - p(48.)).max(1.));
            let s = (room.0 / picture.width as f64).min(room.1 / picture.height as f64).min(1.);
            let (w, h) = ((picture.width as f64 * s).round() as i32, (picture.height as f64 * s).round() as i32);
            let at = rect(body.x + (body.width - w) / 2, body.y + (body.height - h) / 2, w, h);
            paint(c, b, body, at, picture);
        } else if self.problem.is_some() || self.slow() {
            let (title, why) = match self.problem {
                Some(why) if self.refused => ("This SVG isn’t drawn here", why),
                Some(why) => ("This SVG can’t be drawn here", why),
                None => self.slow_words(),
            };
            let ch = &c.theme.chrome;
            let mid = body.y + body.height / 2;
            c.p.text(rect(body.x + p(20.), mid - p(44.), body.width - p(40.), p(24.)), title, Style::Title, Align::Center, ch.label);
            c.p.text(rect(body.x + p(20.), mid - p(18.), body.width - p(40.), p(22.)), why, Style::Message, Align::Center, ch.secondary);
            let width = (Style::Message.wide("Show Source") * b.scale).ceil() as i32 + p(24.);
            c.button(Action::Source, rect(body.x + (body.width - width) / 2, mid + p(14.), width, p(28.)), "Show Source", Style::Message, ch.label);
        }
    }

    pub(super) fn describe(&self, out: &mut String) {
        use std::fmt::Write;
        let _ = match (&self.picture, &self.problem) {
            (Some(p), _) => writeln!(out, "files svg picture {} {} {}", p.width, p.height, p.clear),
            (None, Some(why)) if self.refused => writeln!(out, "files svg refused {why}"),
            (None, Some(why)) => writeln!(out, "files svg problem {why}"),
            (None, None) if self.slow() => writeln!(out, "files svg slow"),
            (None, None) => writeln!(out, "files svg drawing"),
        };
    }
}

/// A picture at `at`, on a checkered ground where it is see-through, as
/// picture editors show it; what is outside `body` not drawn.
fn paint(c: &mut Canvas, b: Bounds, body: Rect, at: Rect, picture: &Picture) {
    let p = |x| px(b.scale, x);
    c.p.marks.push(Mark::Clip(Some(body)));
    if picture.clear {
        let side = p(10.).max(4);
        let dark = c.theme.is_dark();
        let (one, two) = if dark { ([58, 58, 62], [44, 44, 48]) } else { ([255, 255, 255], [222, 222, 226]) };
        let shown = rect(at.x.max(body.x), at.y.max(body.y), right(at).min(right(body)) - at.x.max(body.x), bottom(at).min(bottom(body)) - at.y.max(body.y));
        c.p.fill(shown, 0., tint(one, 255));
        let (x0, y0) = (shown.x - (shown.x - at.x).rem_euclid(side), shown.y - (shown.y - at.y).rem_euclid(side));
        let mut y = y0;
        while y < bottom(shown) {
            let mut x = x0 + if ((y - at.y) / side) % 2 == 0 { side } else { 0 };
            while x < right(shown) {
                let square = rect(x.max(shown.x), y.max(shown.y), (x + side).min(right(shown)) - x.max(shown.x), (y + side).min(bottom(shown)) - y.max(shown.y));
                c.p.fill(square, 0., tint(two, 255));
                x += 2 * side;
            }
            y += side;
        }
    }
    if at.width > 0 && at.height > 0 && at.width <= i32::from(u16::MAX) && at.height <= i32::from(u16::MAX) {
        c.p.marks.push(Mark::Picture { key: picture.key, x: at.x, y: at.y, width: at.width as u16, height: at.height as u16 });
    }
    c.p.marks.push(Mark::Clip(None));
}

impl Drop for Picture {
    fn drop(&mut self) {
        renderer::forget_pictures(&[self.key]);
    }
}

/// A PDF's pages: the document read once, one page drawn at a time, off
/// the window's thread.
pub(super) struct Pages {
    document: Arc<desktop::pdf::Document>,
    pub count: usize,
    /// The page shown, from 0.
    pub at: usize,
    /// A page being drawn, and where it comes.
    turning: Option<(usize, mpsc::Receiver<Option<Picture>>)>,
    /// The page last asked for: drawn once the one being drawn is done.
    wanted: Option<usize>,
    /// How far the wheel went past the end of the page.
    wheel: f64,
}

pub(super) enum Shown {
    Picture(Picture),
    /// What it is, as said: not text, or too long to edit here.
    Other(&'static str),
}

pub struct Seen {
    pub path: String,
    pub info: Info,
    pub(super) shown: Shown,
    /// Text too large to edit, read a part at a time.
    pub(super) big: Option<Box<super::big::Big>>,
    /// The pictures of its folder, in order, by path.
    pub(super) pictures: Vec<String>,
    pub(super) pages: Option<Pages>,
    /// Pixels of the screen for one of the picture; none to fit.
    zoom: Option<f64>,
    /// Where the middle of the picture is from the middle of the view.
    pan: (f64, f64),
    grab: Option<((f64, f64), (f64, f64))>,
}

/// A file on its way to be seen.
pub struct Loading {
    pub path: String,
    reply: mpsc::Receiver<files::Result<Seen>>,
}

impl Loading {
    /// Reads the file at `path` of the project `project` through the
    /// Core of `connection`.
    pub fn start(view: desktop::window::View, connection: &Connection, call: &Call, project: files::Key, path: &str) -> Option<Loading> {
        let (tx, rx) = mpsc::channel();
        let (conn, call, path_owned) = (connection.clone(), call.clone(), path.to_owned());
        let waker = view.waker();
        std::thread::Builder::new()
            .name("file-seen".into())
            .spawn(move || {
                let seen = load(&conn, &call, project, &path_owned, &waker);
                // Gone unwanted: what it gave the screen goes too.
                if let Err(mpsc::SendError(Ok(seen))) = tx.send(seen) {
                    drop(seen);
                } else {
                    waker.wake();
                }
            })
            .ok()?;
        Some(Loading { path: path.to_owned(), reply: rx })
    }

    pub fn ready(&self) -> Option<files::Result<Seen>> {
        match self.reply.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(Issue::Offline)),
        }
    }
}

/// Whether bytes are text: no NUL, and little that is not UTF-8, a
/// character cut at the end aside.
fn texty(data: &[u8]) -> bool {
    let bad: usize = data.utf8_chunks().map(|c| c.invalid().len()).sum();
    !data.contains(&0) && bad <= data.len() / 200
}

fn load(conn: &Connection, call: &Call, project: files::Key, path: &str, waker: &desktop::window::Waker) -> files::Result<Seen> {
    let ask = |act: Act| {
        if conn.retired() || conn.stale() {
            return Err(Issue::Offline);
        }
        files::run(conn.stream(false).map_err(|_| Issue::Offline)?, conn.remote(), call.clone().act(project, act))
    };
    let read = |from: u64| match ask(Act::Read { path: path.to_owned(), from, most: PIECE as u32 })? {
        Answer::Piece(piece) => Ok(piece),
        _ => Err(Issue::Update),
    };
    let first = read(0)?;
    let info = first.info.clone();
    let mut seen = Seen { path: path.to_owned(), info: info.clone(), shown: Shown::Other("Not a text file"), big: None, pictures: vec![], pages: None, zoom: None, pan: (0., 0.), grab: None };
    let pdf = first.data.starts_with(b"%PDF-");
    if !picture_bytes(&first.data) && !pdf {
        // Text is read a part at a time, up to 2 GB.
        if texty(&first.data) && info.size > files::MOST_SIZE {
            seen.shown = Shown::Other("Over 2 GB of text, too large to read here");
        } else if texty(&first.data) {
            seen.big = Some(Box::new(super::big::Big::new(waker.clone(), conn, call, project, path, info, &first.data)));
        }
        return Ok(seen);
    }
    if info.size > MOST_BYTES {
        seen.shown = Shown::Other(if pdf { "A PDF too large to show here" } else { "A picture too large to show here" });
        return Ok(seen);
    }
    let mut data = first.data;
    while (data.len() as u64) < info.size {
        let next = read(data.len() as u64)?;
        if next.info.stamp != info.stamp {
            return Err(Issue::Conflict);
        }
        if next.data.is_empty() {
            break;
        }
        data.extend_from_slice(&next.data);
    }
    if pdf {
        let document = desktop::pdf::Document::open(&data);
        drop(data);
        seen.shown = Shown::Other(match document.and_then(|d| d.pages().map(|count| (d, count))) {
            Ok((document, count)) => match page_picture(&document, 0) {
                Some(picture) => {
                    seen.pages = Some(Pages { document: Arc::new(document), count, at: 0, turning: None, wanted: None, wheel: 0. });
                    seen.shown = Shown::Picture(picture);
                    return Ok(seen);
                }
                None => "A PDF whose first page can’t be drawn",
            },
            Err(_) if cfg!(target_os = "linux") => "A PDF: its pages show on a Mac; open it in a PDF viewer here",
            Err(why) if why.contains("password") => "A PDF locked with a password",
            Err(_) => "A PDF that can’t be shown here",
        });
        return Ok(seen);
    }
    let Ok((width, height, pixels)) = desktop::png::render(&data, MOST_PIXELS) else {
        seen.shown = Shown::Other("A picture that can’t be shown here");
        return Ok(seen);
    };
    let (width, height, pixels) = crate::app::talk::pictures::upright(width, height, pixels, crate::chat::pictures::way(&data));
    let (width, height, pixels) = smaller(width, height, pixels);
    let clear = pixels.as_chunks::<4>().0.iter().any(|px| px[3] < 255);
    seen.shown = Shown::Picture(given(width, height, pixels, clear));
    // The other pictures of its folder, to go through with the arrows.
    let folder = path.rsplit_once('/').map_or("", |(dir, _)| dir);
    let listed = if folder.is_empty() { Ok(Answer::Entries(vec![])) } else { ask(Act::Folder { path: folder.to_owned(), hidden: false }) };
    let mut names: Vec<String> = match listed {
        Ok(Answer::Entries(entries)) if !folder.is_empty() => entries.into_iter().filter(|(name, kind)| *kind == Kind::File && picture_name(name)).map(|(name, _)| name).collect(),
        _ => vec![],
    };
    names.sort_by_key(|name| name.to_lowercase());
    seen.pictures = names.into_iter().map(|name| if folder.is_empty() { name } else { format!("{folder}/{name}") }).collect();
    Ok(seen)
}

/// Pixels given to the screen to draw, under a key of their own.
fn given(width: usize, height: usize, pixels: Vec<u8>, clear: bool) -> Picture {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let key = 0x5eed_f11e_0000_0000 | NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    renderer::give_picture(key, width, height, pixels);
    Picture { key, width, height, clear }
}

/// The page `index` of a PDF, drawn on white.
fn page_picture(document: &desktop::pdf::Document, index: usize) -> Option<Picture> {
    let (width, height, pixels) = document.page(index, |w, h| page_fit(w, h, PAGE_SCALE, PAGE_SIDE)).ok()?;
    Some(given(width, height, pixels, false))
}

/// How a page `w` by `h` points is drawn at `scale` pixels a point and no
/// side longer than `side`: its width and height in pixels, and the scale
/// it is drawn at. However large the page says it is, never more than 64 MB
/// of pixels; a page of no size, or one that would be more, is not drawn.
fn page_fit(w: f64, h: f64, scale: f64, side: usize) -> Result<desktop::pdf::Fit, String> {
    if !(w.is_finite() && h.is_finite() && scale.is_finite()) || w < 1. || h < 1. || scale <= 0. {
        return Err("a page of no size".into());
    }
    let scale = scale.min(side as f64 / w.max(h));
    let (width, height) = ((w * scale).round().max(1.), (h * scale).round().max(1.));
    if !(width <= side as f64 && height <= side as f64) {
        return Err("a page too large to draw".into());
    }
    let (width, height) = (width as usize, height as usize);
    if width.checked_mul(height).and_then(|n| n.checked_mul(4)).is_none_or(|n| n > PAGE_BYTES) {
        return Err("a page too large to draw".into());
    }
    Ok((width, height, scale))
}

/// A picture no wider nor taller than the screen takes, each pixel the
/// average of those it stands for.
fn smaller(width: usize, height: usize, pixels: Vec<u8>) -> (usize, usize, Vec<u8>) {
    let k = width.max(height).div_ceil(SIDE);
    if k <= 1 {
        return (width, height, pixels);
    }
    let (w, h) = (width / k, height / k);
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0u32; 4];
            for dy in 0..k {
                for dx in 0..k {
                    let at = ((y * k + dy) * width + x * k + dx) * 4;
                    if let Some(px) = pixels.get(at..at + 4) {
                        for (total, &c) in sum.iter_mut().zip(px) {
                            *total += u32::from(c);
                        }
                    }
                }
            }
            out.extend(sum.map(|total| (total / (k * k) as u32) as u8));
        }
    }
    (w, h, out)
}

impl Seen {
    pub(super) fn picture(&self) -> Option<&Picture> {
        match &self.shown {
            Shown::Picture(picture) => Some(picture),
            Shown::Other(_) => None,
        }
    }

    /// Pixels of the screen for one of the picture, in the view `body`.
    fn scale(&self, body: Rect) -> f64 {
        let Some(p) = self.picture() else { return 1. };
        self.zoom.unwrap_or_else(|| {
            let fit = (f64::from(body.width) / p.width as f64).min(f64::from(body.height) / p.height as f64);
            fit.clamp(0.01, 1.)
        })
    }

    /// Where the picture is drawn.
    fn place(&self, body: Rect) -> Option<Rect> {
        let p = self.picture()?;
        let s = self.scale(body);
        let (w, h) = ((p.width as f64 * s).round(), (p.height as f64 * s).round());
        // Never further than it may go: a page just turned asks for its top.
        let room = |size: f64, view: i32| ((size - f64::from(view)) / 2.).max(0.);
        let (rx, ry) = (room(w, body.width), room(h, body.height));
        let x = f64::from(body.x) + (f64::from(body.width) - w) / 2. + self.pan.0.clamp(-rx, rx);
        let y = f64::from(body.y) + (f64::from(body.height) - h) / 2. + self.pan.1.clamp(-ry, ry);
        Some(rect(x.round() as i32, y.round() as i32, w as i32, h as i32))
    }

    /// The picture moved by as much as it is larger than the view, never
    /// more.
    fn keep_in(&mut self, body: Rect) {
        let Some(p) = self.picture() else { return };
        let s = self.scale(body);
        let room = |size: f64, view: i32| ((size * s - f64::from(view)) / 2.).max(0.);
        let (rx, ry) = (room(p.width as f64, body.width), room(p.height as f64, body.height));
        self.pan = (self.pan.0.clamp(-rx, rx), self.pan.1.clamp(-ry, ry));
    }

    /// Whether it is shown at a size of its own rather than to fit.
    pub(super) fn zoomed(&self) -> bool {
        self.zoom.is_some()
    }

    /// Larger or smaller by a step, or to fit, or at its own size.
    pub(super) fn zoom(&mut self, body: Rect, how: Zoom) {
        let now = self.scale(body);
        self.zoom = match how {
            Zoom::Fit => None,
            Zoom::Actual => Some(1.),
            Zoom::In => Some(STEPS.iter().copied().find(|&s| s > now + 1e-6).unwrap_or(8.)),
            Zoom::Out => Some(STEPS.iter().rev().copied().find(|&s| s < now - 1e-6).unwrap_or(0.05)),
        };
        if self.zoom.is_none() {
            self.pan = (0., 0.);
        } else {
            let ratio = self.scale(body) / now;
            self.pan = (self.pan.0 * ratio, self.pan.1 * ratio);
        }
        self.keep_in(body);
    }

    pub(super) fn scroll(&mut self, body: Rect, dx: f64, dy: f64) {
        self.pan = (self.pan.0 + dx, self.pan.1 + dy);
        self.keep_in(body);
    }

    pub(super) fn grab(&mut self, x: f64, y: f64) {
        self.grab = Some(((x, y), self.pan));
    }

    pub(super) fn drag(&mut self, body: Rect, x: f64, y: f64) -> bool {
        let Some(((x0, y0), (px0, py0))) = self.grab else { return false };
        self.pan = (px0 + x - x0, py0 + y - y0);
        self.keep_in(body);
        true
    }

    pub(super) fn release(&mut self) {
        self.grab = None;
    }

    /// Another page of a PDF, `by` pages away, drawn while the page shown
    /// stays. One page is drawn at a time: turned again meanwhile, the last
    /// page asked for is drawn next, and those between never.
    pub(super) fn turn(&mut self, view: desktop::window::View, by: isize) {
        let Some(pages) = &mut self.pages else { return };
        let from = pages.wanted.or(pages.turning.as_ref().map(|(to, _)| *to)).unwrap_or(pages.at);
        let to = from.saturating_add_signed(by).min(pages.count - 1);
        if to == from {
            return;
        }
        pages.wanted = Some(to);
        Self::draw_wanted(pages, view.waker());
    }

    fn draw_wanted(pages: &mut Pages, waker: desktop::window::Waker) {
        if pages.turning.is_some() {
            return;
        }
        let Some(to) = pages.wanted.take().filter(|&to| to != pages.at) else { return };
        let (tx, rx) = mpsc::channel();
        let document = Arc::clone(&pages.document);
        let spawned = std::thread::Builder::new().name("file-page".into()).spawn(move || {
            // A page no longer wanted takes its pixels with it.
            if tx.send(page_picture(&document, to)).is_ok() {
                waker.wake();
            }
        });
        if spawned.is_ok() {
            pages.turning = Some((to, rx));
        }
    }

    /// The page drawn, if it came: then it is shown, from its top, and the
    /// page asked for since is drawn.
    pub(super) fn turned(&mut self, view: desktop::window::View) -> bool {
        let Some(pages) = &mut self.pages else { return false };
        let Some((to, rx)) = &pages.turning else { return false };
        let came = match rx.try_recv() {
            Ok(picture) => picture.map(|p| (*to, p)),
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => None,
        };
        pages.turning = None;
        pages.wheel = 0.;
        Self::draw_wanted(pages, view.waker());
        let Some((to, picture)) = came else { return false };
        pages.at = to;
        self.shown = Shown::Picture(picture);
        // From its top: as far down as the next frame keeps it in.
        self.pan = (self.pan.0, if self.zoom.is_some() { 1e9 } else { 0. });
        true
    }

    /// The wheel at a page's end turns to the next or the one before.
    pub(super) fn wheel(&mut self, view: desktop::window::View, body: Rect, dy: f64, scale: f64) {
        let before = self.pan.1;
        self.scroll(body, 0., dy);
        let Some(pages) = &mut self.pages else { return };
        if (self.pan.1 - before).abs() > 0.5 || dy == 0. {
            pages.wheel = 0.;
            return;
        }
        pages.wheel += dy;
        let by = if pages.wheel <= -TURN * scale { 1 } else if pages.wheel >= TURN * scale { -1 } else { return };
        pages.wheel = 0.;
        self.turn(view, by);
    }

    /// The picture before or after it in its folder.
    pub(super) fn beside(&self, after: bool) -> Option<&str> {
        let i = self.pictures.iter().position(|p| *p == self.path)?;
        let j = if after { i.checked_add(1)? } else { i.checked_sub(1)? };
        self.pictures.get(j).map(String::as_str)
    }

    /// "640 × 400 · 12 KB", or what it is and its size.
    pub(super) fn facts(&self) -> String {
        if let Some(pages) = &self.pages {
            return format!("Page {} of {} · {}", pages.at + 1, pages.count, bytes(self.info.size));
        }
        match &self.shown {
            Shown::Picture(p) => format!("{} × {} · {}", p.width, p.height, bytes(self.info.size)),
            Shown::Other(what) => format!("{what} · {}", bytes(self.info.size)),
        }
    }

    pub(super) fn describe(&self, b: Bounds, out: &mut String) {
        use std::fmt::Write;
        if let Some(big) = &self.big {
            return big.describe(b, out);
        }
        let zoom = self.zoom.map_or("fit".to_owned(), |z| format!("{}%", (z * 100.).round()));
        let place = self.place(b.body).map(|r| r.to_string()).unwrap_or_default();
        let kind = if self.pages.is_some() { "pdf" } else if self.picture().is_some() { "picture" } else { "other" };
        let at = self.pictures.iter().position(|p| *p == self.path).map_or(0, |i| i + 1);
        let _ = writeln!(out, "files seen {kind} {} {zoom} {at}/{} {place}", self.facts(), self.pictures.len());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Zoom {
    Fit,
    Actual,
    In,
    Out,
}

impl Files {
    /// The line at the top of a file seen: where it is, its size, and what
    /// can be done with it.
    pub(super) fn seen_chrome(&self, c: &mut Canvas, b: Bounds, seen: &Seen) -> (Option<Rect>, Option<Rect>) {
        use Action::*;
        if let Some(big) = &seen.big {
            return self.big_chrome(c, b, big);
        }
        let p = |x| px(b.scale, x);
        let head = b.head;
        let middle = |height: i32| head.y + (head.height - height) / 2;
        if let Some(close) = self.tab_close {
            c.hit(Close, close);
        }
        let mut end = right(head) - p(10.);
        let more = rect(end - p(28.), middle(p(28.)), p(28.), p(28.));
        c.icon(More, more, Icon::More, 16.);
        end = more.x - p(8.);
        if seen.picture().is_some() {
            let ink = c.theme.chrome.label;
            let zoom_in = rect(end - p(28.), middle(p(24.)), p(28.), p(24.));
            c.button(ZoomIn, zoom_in, "+", Style::Message, ink);
            let label = match seen.zoom {
                None => "Fit".to_owned(),
                Some(z) => format!("{}%", (z * 100.).round()),
            };
            let width = p(52.);
            let size = rect(zoom_in.x - p(4.) - width, middle(p(24.)), width, p(24.));
            c.button(Fit, size, &label, Style::Message, ink);
            let zoom_out = rect(size.x - p(4.) - p(28.), middle(p(24.)), p(28.), p(24.));
            c.button(ZoomOut, zoom_out, "−", Style::Message, ink);
            end = zoom_out.x - p(10.);
            if seen.pictures.len() > 1 || seen.pages.as_ref().is_some_and(|p| p.count > 1) {
                let next = rect(end - p(28.), middle(p(28.)), p(28.), p(28.));
                c.icon(Following, next, Icon::Right, 14.);
                let prior = rect(next.x - p(30.), middle(p(28.)), p(28.), p(28.));
                c.icon(Prior, prior, Icon::Left, 14.);
                end = prior.x - p(6.);
            }
        }
        let status = match self.trouble() {
            Some(trouble) => Some((trouble.to_owned(), true)),
            None => Some((self.notice().map_or_else(|| seen.facts(), str::to_owned), false)),
        };
        self.where_line(c, b, &seen.path, end, status);
        (None, None)
    }

    /// The picture, or what the file is, in the view.
    pub(super) fn seen_body(&self, c: &mut Canvas, b: Bounds, seen: &Seen) {
        let body = b.body;
        let ch = &c.theme.chrome;
        let p = |x| px(b.scale, x);
        c.hit(Action::Code, body);
        if let Some(big) = &seen.big {
            return big.draw(c, b);
        }
        match &seen.shown {
            Shown::Picture(picture) => {
                let Some(at) = seen.place(body) else { return };
                paint(c, b, body, at, picture);
            }
            Shown::Other(what) => {
                let mid = body.y + body.height / 2;
                c.p.sized(rect(body.x, mid - p(78.), body.width, p(44.)), Icon::File, 40., ch.tertiary);
                let name = seen.path.rsplit('/').next().unwrap_or(&seen.path);
                c.p.text(rect(body.x + p(20.), mid - p(24.), body.width - p(40.), p(24.)), name, Style::Title, Align::Center, ch.label);
                c.p.text(rect(body.x + p(20.), mid + p(2.), body.width - p(40.), p(22.)), what, Style::Message, Align::Center, ch.secondary);
                c.p.text(rect(body.x + p(20.), mid + p(24.), body.width - p(40.), p(22.)), &bytes(seen.info.size), Style::Message, Align::Center, ch.tertiary);
                // What can be done with it elsewhere: its folder, another
                // program, its path, as the tree's menu offers them.
                let mut buttons: Vec<(Action, std::borrow::Cow<'_, str>)> = vec![];
                if !self.connection.remote() {
                    buttons.push((Action::Reveal, std::borrow::Cow::Borrowed(if cfg!(target_os = "macos") { "Show in Finder" } else { "Show in File Manager" })));
                }
                if let Some((name, more)) = self.open_in {
                    buttons.push((Action::OpenIn, std::borrow::Cow::Owned(format!("Open in {name}"))));
                    if more {
                        buttons.push((Action::OpenInMenu, std::borrow::Cow::Borrowed("Open In…")));
                    }
                }
                buttons.push((Action::CopyPath, std::borrow::Cow::Borrowed("Copy Path")));
                let wide = |t: &str| (Style::Tab.wide(t) * b.scale).ceil() as i32 + p(28.);
                let total: i32 = buttons.iter().map(|(_, t)| wide(t)).sum::<i32>() + p(8.) * (buttons.len() as i32 - 1);
                let mut x = body.x + (body.width - total) / 2;
                for (action, title) in buttons {
                    let r = rect(x, mid + p(60.), wide(&title), p(28.));
                    c.button(action, r, &title, Style::Tab, ch.label);
                    x = right(r) + p(8.);
                }
            }
        }
    }
}

impl Files {
    /// What a file seen does with what comes: keys, the wheel, the pointer.
    pub(super) fn seen_input(&mut self, view: desktop::window::View, event: &desktop::window::Event, b: Bounds, theme: &crate::app::theme::Theme) -> super::Outcome {
        use desktop::window::{Event, KeyKind, MouseKind, modifiers};
        let mut a = None;
        let body = b.body;
        if self.big().is_some() {
            return self.big_input(view, event, b, theme);
        }
        let Some(seen) = self.seen.as_deref_mut() else { return super::Outcome::Stay };
        match event {
            Event::Key(k) if k.kind == Some(KeyKind::Down) && !k.composing => {
                let command = k.modifiers & (modifiers::COMMAND | modifiers::CONTROL) != 0;
                match (k.code, k.base.as_str()) {
                    (0x7b, _) => a = Some(Action::Prior),
                    (0x7c, _) => a = Some(Action::Following),
                    // A PDF's pages, as Preview turns them.
                    (0x74, _) if seen.pages.is_some() => seen.turn(view, -1),
                    (0x79, _) if seen.pages.is_some() => seen.turn(view, 1),
                    (0x73, _) if seen.pages.is_some() => seen.turn(view, -(isize::MAX / 2)),
                    (0x77, _) if seen.pages.is_some() => seen.turn(view, isize::MAX / 2),
                    (0x35, _) => a = Some(Action::Cancel),
                    (_, "w") if command => a = Some(Action::Close),
                    (_, "+" | "=") if !command => seen.zoom(body, Zoom::In),
                    (_, "-") if !command => seen.zoom(body, Zoom::Out),
                    (_, "0") if !command => seen.zoom(body, Zoom::Fit),
                    (_, "1") if !command => seen.zoom(body, Zoom::Actual),
                    _ => {}
                }
            }
            Event::Scroll(s) if body.contains(s.x, s.y) => {
                if s.modifiers & (modifiers::OPTION | modifiers::COMMAND) != 0 && s.dy != 0. {
                    seen.zoom(body, if s.dy > 0. { Zoom::In } else { Zoom::Out });
                } else {
                    let unit = if s.precise { b.scale } else { 40. * b.scale };
                    seen.scroll(body, s.dx * unit, 0.);
                    seen.wheel(view, body, s.dy * unit, b.scale);
                }
            }
            Event::Command(n) if crate::app::menus::Command::numbered(*n) == Some(crate::app::menus::Command::CloseTerminal) => a = Some(Action::Close),
            Event::Mouse(m) => {
                let hit = self.scene(b, theme, false).hit(m.x, m.y);
                let Some(seen) = self.seen.as_deref_mut() else { return super::Outcome::Stay };
                match m.kind {
                    MouseKind::Down if m.button == 0 => {
                        self.pressed = hit;
                        if hit == Some(Action::Code) {
                            seen.grab(m.x, m.y);
                            if m.clicks == 2 {
                                seen.zoom(body, if seen.zoom.is_none() { Zoom::Actual } else { Zoom::Fit });
                            }
                        }
                    }
                    MouseKind::Dragged => {
                        seen.drag(body, m.x, m.y);
                    }
                    MouseKind::Up if m.button == 0 => {
                        seen.release();
                        if let Some(action) = self.pressed.take().filter(|p| Some(*p) == hit && *p != Action::Code) {
                            a = Some(action);
                        }
                    }
                    MouseKind::Moved => {
                        if self.hover != hit {
                            self.hover = hit;
                        }
                        view.tool_tip(self.tip(hit, m.x, m.y).as_deref());
                        desktop::window::set_pointer(match hit {
                            Some(Action::Code) | None => desktop::window::Pointer::Arrow,
                            _ => desktop::window::Pointer::Link,
                        });
                    }
                    _ => {}
                }
            }
            Event::Left => {
                self.hover = None;
                view.tool_tip(None);
            }
            _ => {}
        }
        if a == Some(Action::More)
            && let Some(&(_, under)) = self.scene(b, theme, false).hits.iter().find(|(hit, _)| *hit == Action::More)
        {
            return super::Outcome::Menu(under);
        }
        if a == Some(Action::OpenInMenu)
            && let Some(&(_, under)) = self.scene(b, theme, false).hits.iter().find(|(hit, _)| *hit == Action::OpenInMenu)
        {
            return super::Outcome::OpenIn(Some(under));
        }
        let result = a.map_or(super::Outcome::Stay, |a| self.activate(view, a));
        view.request_frame();
        result
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_page_of_any_size_is_drawn_in_no_more_than_64_mb_or_not_at_all() {
        let fit = |w: f64, h: f64| super::page_fit(w, h, super::PAGE_SCALE, super::PAGE_SIDE);
        // A page box that is no number, infinite, or under a point.
        for (w, h) in [(f64::NAN, 612.), (612., f64::INFINITY), (f64::NEG_INFINITY, 612.), (0.5, 792.), (612., 0.), (-612., 792.)] {
            assert!(fit(w, h).is_err(), "{w} × {h}");
        }
        assert!(super::page_fit(612., 792., f64::NAN, super::PAGE_SIDE).is_err());
        // However large it says it is: no more than the side, nor 64 MB.
        for (w, h) in [(1e9, 1e9), (1e9, 1.), (1., 1e9), (3e38, 3e38), (f64::MAX, f64::MAX), (900_000., 2.), (612., 792.), (1., 1.)] {
            let (width, height, scale) = fit(w, h).unwrap();
            assert!(width <= 4096 && height <= 4096 && width * height * 4 <= 64 << 20 && scale <= 2., "{w} × {h}: {width} × {height}");
        }
        assert_eq!(fit(612., 792.).unwrap(), (1224, 1584, 2.));
    }
}

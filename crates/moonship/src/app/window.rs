//! The App's window onto a Terminal: its screen kept in step with the Core
//! by a thread of its own, drawn when it changes at the display's pace,
//! and what is typed sent to its program.
//!
//! With `--control`, the App never shows its window and can never become
//! active, so it never takes focus: it obeys lines on standard input
//! instead, for tests, and answers each on standard output.

use std::collections::VecDeque;
use std::io::{self, BufRead, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use macos::appkit::{self, App, Event, Handler, KeyKind, MouseKind, Policy, View, Waker, Window, modifiers};
use macos::font::Font;
use macos::metal::Target;

use super::glyphs::Glyphs;
use super::keys::{self, Keyboard};
use super::renderer::{self, Renderer};
use super::theme::Theme;
use super::{FONT_SIZE, SCALE};
use crate::cli;
use crate::wire::{self, Reply, Request};

/// How long a program drawing a synchronized frame keeps the screen as it
/// was before it is drawn anyway.
const SYNC_TIMEOUT: Duration = Duration::from_millis(150);

/// What the thread that reads the screen's changes shares with the main
/// thread.
struct Live {
    screen: vt::Screen,
    /// Bytes of the screen the Core is still sending: nothing is drawn
    /// until they have all come.
    owed: u64,
    /// The screen changed since it was last drawn.
    changed: bool,
    /// The Terminal is gone.
    done: bool,
    /// Control lines not yet obeyed.
    controls: VecDeque<String>,
    /// The number the screen's first row had when the Core sent it: the
    /// history counts rows from there.
    first: u64,
    /// Rows of the history the Core sent, not yet shown.
    viewport: Option<Viewport>,
}

impl Live {
    /// The number of the screen's first row now.
    fn top(&self) -> u64 {
        self.first + self.screen.history_total()
    }
}

/// Rows from `top` on, as bytes that draw them, and the oldest row the
/// history keeps.
struct Viewport {
    top: u64,
    start: u64,
    bytes: Vec<u8>,
}

/// The history shown in place of the screen, from row `top` on.
struct Back {
    top: u64,
    start: u64,
    screen: vt::Screen,
}

type Shared = Arc<Mutex<Live>>;

/// A screen kept in step with the Core's. It keeps no history: that stays
/// in the Core.
fn screen(cols: u16, rows: u16) -> vt::Screen {
    let mut screen = vt::Screen::new(cols, rows);
    screen.set_history_rows(0);
    screen
}

/// What a press and a drag select: cells, or the words or the lines they
/// touch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Cells,
    Words,
    Lines,
}

#[derive(Debug, Clone, Copy)]
struct Selection {
    /// Where the press was, and where the pointer is: (row, column).
    anchor: (usize, usize),
    head: (usize, usize),
    unit: Unit,
    /// The screen's count of rows scrolled when they were taken: the
    /// selection moves up with its text.
    at: u64,
}

impl Selection {
    /// The first and last cells selected now; None if nothing is, or it
    /// scrolled off the screen.
    fn span(&self, screen: &vt::Screen) -> Option<((usize, usize), (usize, usize))> {
        let shift = usize::try_from(screen.scrolled() - self.at).unwrap_or(usize::MAX);
        if self.anchor.0 < shift && self.head.0 < shift {
            return None;
        }
        let up = |(row, col): (usize, usize)| if row >= shift { (row - shift, col) } else { (0, 0) };
        let (a, b) = (up(self.anchor), up(self.head));
        let (first, last) = if a <= b { (a, b) } else { (b, a) };
        match self.unit {
            Unit::Cells => (first != last).then_some((first, last)),
            Unit::Words => Some(((first.0, screen.word_at(first.0, first.1).0), (last.0, screen.word_at(last.0, last.1).1))),
            Unit::Lines => Some(((first.0, 0), (last.0, usize::from(screen.size().0) - 1))),
        }
    }
}

fn lock(live: &Shared) -> std::sync::MutexGuard<'_, Live> {
    live.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Shows Terminal `id` in a window until it is closed, or the Terminal is
/// gone.
pub fn run(id: u32, control: bool) -> Result<(), String> {
    let mut stream = cli::connect_running().map_err(|e| e.to_string())?.ok_or("no Core is running")?;
    wire::send(&mut stream, &Request::Attach { id }.encode()).map_err(|e| e.to_string())?;
    let first = wire::receive(&mut stream, wire::MAX_FRAME).map_err(|e| e.to_string())?;
    let (cols, rows, owed) = match Reply::decode(&first) {
        Some(Reply::Attached { cols, rows, len }) => (cols, rows, len),
        Some(Reply::Failed { reason }) => return Err(reason),
        other => return Err(format!("unexpected reply: {other:?}")),
    };
    let writer = cli::connect_running().map_err(|e| e.to_string())?.ok_or("no Core is running")?;
    let live = Arc::new(Mutex::new(Live { screen: screen(cols, rows), owed, changed: true, done: false, controls: VecDeque::new(), first: 0, viewport: None }));
    let app = App::new(if control { Policy::Prohibited } else { Policy::Regular })?;
    let renderer = Renderer::new()?;
    let device = renderer.device().clone();
    let glyphs = Glyphs::new(Font::monospaced(FONT_SIZE)?, SCALE);
    let size = (f64::from(cols) * glyphs.cell.0 as f64 / SCALE, f64::from(rows) * glyphs.cell.1 as f64 / SCALE);
    let (requests, queue) = mpsc::channel();
    let viewer = Viewer {
        id,
        live: live.clone(),
        requests,
        renderer,
        glyphs,
        theme: Theme::named("dark").ok_or("no dark theme")?,
        app,
        control,
        capture: None,
        synchronized: None,
        marked: (String::new(), 0),
        reported: None,
        scrolled: (0.0, 0.0),
        selection: None,
        copy_wanted: false,
        back: None,
        wanted: None,
        keyboard: Keyboard::default(),
        stats: Stats::default(),
    };
    let window = Window::new("Moonship", size, &device, control, Box::new(viewer))?;
    if control {
        // Tests must never touch the user's clipboard.
        window.view().use_private_pasteboard(&format!("com.bgnresearch.moonship.test.{}", std::process::id()))?;
    }
    let waker = window.view().waker();
    let reader = (live.clone(), waker.clone());
    std::thread::spawn(move || read(stream, id, &reader.0, &reader.1));
    let replies = (live.clone(), waker.clone());
    std::thread::spawn(move || write(writer, &queue, &replies.0, &replies.1));
    if control {
        std::thread::spawn(move || controls(&live, &waker));
    } else {
        window.show();
    }
    app.run();
    drop(window);
    Ok(())
}

/// How often, and how far apart, a client tries to reach the Core again
/// once its connection broke: the Keeper starts a new Core at once, and
/// holds its socket meanwhile, so the first try normally succeeds.
const RECONNECT_TRIES: u32 = 40;
const RECONNECT_PAUSE: Duration = Duration::from_millis(50);

/// A new connection to the Core, once one is running again.
fn reconnect() -> Option<UnixStream> {
    for _ in 0..RECONNECT_TRIES {
        if let Ok(Some(stream)) = cli::connect_running() {
            return Some(stream);
        }
        std::thread::sleep(RECONNECT_PAUSE);
    }
    None
}

/// Takes in the screen's changes until the Terminal is gone. When the Core
/// crashes, attaches to the one the Keeper starts next, which sends the
/// screen afresh.
fn read(mut stream: UnixStream, id: u32, live: &Shared, waker: &Waker) {
    let mut inbox = Vec::new();
    let mut buf = vec![0; 64 * 1024];
    loop {
        let n = match stream.read(&mut buf) {
            Ok(n @ 1..) => n,
            _ => {
                inbox.clear();
                let attached = reconnect().and_then(|mut next| wire::send(&mut next, &Request::Attach { id }.encode()).ok().map(|()| next));
                match attached {
                    Some(next) => {
                        stream = next;
                        continue;
                    }
                    None => break,
                }
            }
        };
        inbox.extend_from_slice(&buf[..n]);
        let mut live = lock(live);
        loop {
            let frame = match wire::take_frame(&mut inbox, wire::MAX_FRAME) {
                Ok(Some(frame)) => frame,
                Ok(None) => break,
                Err(()) => {
                    live.done = true;
                    break;
                }
            };
            match Reply::decode(&frame) {
                Some(Reply::Output { bytes }) => {
                    live.screen.feed(&bytes);
                    // Answers to the program's queries come from the Core,
                    // never from here.
                    live.screen.take_events();
                    live.owed = live.owed.saturating_sub(bytes.len() as u64);
                }
                // The Core starts over: after a resize, or when this fell
                // behind.
                Some(Reply::Attached { cols, rows, len }) => {
                    (live.screen, live.owed, live.first) = (screen(cols, rows), len, 0);
                }
                Some(Reply::Numbered { first }) => live.first = first,
                Some(Reply::Done | Reply::Failed { .. }) => live.done = true,
                _ => {}
            }
            live.changed = true;
        }
        let done = live.done;
        drop(live);
        waker.wake();
        if done {
            return;
        }
    }
    lock(live).done = true;
    waker.wake();
}

/// Sends requests to the Core in order, each after the last is answered,
/// and passes on the history it sends. When the Core crashes, asks the one
/// the Keeper starts next; but what was typed and may have reached the
/// Core that crashed is never typed twice.
fn write(mut stream: UnixStream, queue: &mpsc::Receiver<Request>, live: &Shared, waker: &Waker) {
    for request in queue {
        let frame = request.encode();
        let reply = match exchange(&mut stream, &frame) {
            Ok(reply) => reply,
            Err(sent) => {
                let Some(next) = reconnect() else { return };
                stream = next;
                if sent && matches!(request, Request::Write { .. }) {
                    continue;
                }
                match exchange(&mut stream, &frame) {
                    Ok(reply) => reply,
                    Err(_) => return,
                }
            }
        };
        if let Some(Reply::Scrollback { top, start, bytes, .. }) = Reply::decode(&reply) {
            lock(live).viewport = Some(Viewport { top, start, bytes });
            waker.wake();
        }
    }
}

/// Sends a request and receives its reply; on failure, whether the request
/// was sent.
fn exchange(stream: &mut UnixStream, frame: &[u8]) -> Result<Vec<u8>, bool> {
    wire::send(stream, frame).map_err(|_| false)?;
    wire::receive(stream, wire::MAX_FRAME).map_err(|_| true)
}

/// Passes on the control lines of standard input; its end means quit.
fn controls(live: &Shared, waker: &Waker) {
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        lock(live).controls.push_back(line);
        waker.wake();
    }
    lock(live).controls.push_back("quit".into());
    waker.wake();
}

struct Viewer {
    id: u32,
    live: Shared,
    requests: mpsc::Sender<Request>,
    renderer: Renderer,
    glyphs: Glyphs,
    theme: Theme,
    app: App,
    control: bool,
    /// Where to write the next frame drawn, for the control channel.
    capture: Option<PathBuf>,
    /// When the program began the synchronized frame it is drawing.
    synchronized: Option<Instant>,
    /// Text an input method is composing, and where its cursor is in it.
    marked: (String, usize),
    /// The cell the pointer was last reported in: motion is reported once
    /// a cell.
    reported: Option<(u16, u16)>,
    /// Scrolling not yet a whole line, down and across.
    scrolled: (f64, f64),
    selection: Option<Selection>,
    /// The control channel waits for what Copy copies.
    copy_wanted: bool,
    /// The history shown in place of the screen, if it is scrolled back,
    /// and the row asked for last.
    back: Option<Back>,
    wanted: Option<u64>,
    keyboard: Keyboard,
    /// What the App measures of itself, with `--control` only.
    stats: Stats,
}

/// What the App measures of itself, for the control channel's `stats`.
#[derive(Default)]
struct Stats {
    /// When the first frame was committed.
    first: Option<SystemTime>,
    /// How long each frame took to lay out, encode and commit.
    drawing: Vec<Duration>,
    /// When the last of what was typed was sent, until a frame shows the
    /// screen changed.
    typed: Option<Instant>,
    /// From what was typed sent to the first frame after the screen
    /// changed, as with a program's echo.
    echoes: Vec<Duration>,
}

impl Handler for Viewer {
    fn event(&mut self, view: View, event: Event) {
        match event {
            Event::Wake => self.woken(view),
            Event::Frame => self.draw(view),
            Event::Resized { width, height, scale } => self.resized(view, width, height, scale),
            Event::Key(key) => {
                // A modifier key goes to the input method while it composes.
                if key.kind == Some(KeyKind::Modifiers) && !self.marked.0.is_empty() {
                    return;
                }
                let modes = lock(&self.live).screen.modes();
                let bytes = self.keyboard.bytes(&key, &modes);
                if !bytes.is_empty() {
                    self.type_in(view, bytes);
                }
            }
            Event::Text(text) => self.type_in(view, text.into_bytes()),
            Event::Marked { text, selected } => {
                self.marked = (text, selected);
                view.request_frame();
            }
            Event::Close => self.quit(view),
            Event::Mouse(mouse) => self.mouse(view, mouse),
            Event::Scroll(scroll) => self.scroll(view, scroll),
            Event::Focus(focused) => {
                let bytes = lock(&self.live).screen.modes().focus(focused);
                if let Some(bytes) = bytes {
                    self.send(bytes.to_vec());
                }
            }
            Event::Paste(text) => {
                let bytes = lock(&self.live).screen.modes().paste(&text);
                self.type_in(view, bytes);
            }
            Event::Copy => {
                let text = {
                    let live = lock(&self.live);
                    self.selection.and_then(|s| s.span(&live.screen)).map(|(first, last)| live.screen.text_between(first, last))
                };
                if let Some(text) = text
                    && let Err(reason) = view.set_pasteboard_text(&text)
                {
                    eprintln!("moonship: cannot copy: {reason}");
                }
                if std::mem::take(&mut self.copy_wanted) {
                    reply_text(&view.pasteboard_text().unwrap_or_default());
                }
            }
        }
    }
}

impl Viewer {
    fn woken(&mut self, view: View) {
        let (changed, done, controls, viewport, top, size) = {
            let mut live = lock(&self.live);
            let changed = live.changed && live.owed == 0;
            (changed, live.done, std::mem::take(&mut live.controls), live.viewport.take(), live.top(), live.screen.size())
        };
        for line in controls {
            self.obey(view, &line);
        }
        if let Some(viewport) = viewport
            && self.wanted.is_some()
            && viewport.top < top
        {
            let mut screen = screen(size.0, size.1);
            screen.feed(&viewport.bytes);
            // Asked for rows the history no longer keeps, it got its oldest.
            if self.wanted.is_some_and(|wanted| wanted < viewport.start) {
                self.wanted = Some(viewport.start);
            }
            self.back = Some(Back { top: viewport.top, start: viewport.start, screen });
            view.request_frame();
        }
        // History shown with the screen's rows below it shows them as they
        // are now.
        if changed
            && let Some(back) = &self.back
            && back.top + u64::from(size.1) > top
        {
            self.want(back.top);
        }
        if changed {
            view.request_frame();
        }
        if done && !self.control {
            self.app.terminate();
        }
    }

    fn draw(&mut self, view: View) {
        let mut live = lock(&self.live);
        if live.owed > 0 {
            // The reader wakes this once the rest has come.
            return;
        }
        let synchronized = live.screen.modes().synchronized;
        self.synchronized = match (synchronized, self.synchronized) {
            (true, None) => Some(Instant::now()),
            (true, since) => since,
            (false, _) => None,
        };
        if self.synchronized.is_some_and(|since| since.elapsed() < SYNC_TIMEOUT) {
            view.request_frame();
            return;
        }
        let Some(drawable) = view.next_drawable() else {
            view.request_frame();
            return;
        };
        let started = Instant::now();
        let changed = live.changed;
        let (width, height, _) = view.size();
        let shown = self.back.as_ref().map_or(&live.screen, |back| &back.screen);
        let selection = self.selection.and_then(|s| s.span(shown));
        let composing = if self.back.is_some() { ("", 0) } else { (self.marked.0.as_str(), self.marked.1) };
        let views = [renderer::View { screen: shown, x: 0, y: 0, cursor: self.back.is_none(), composing, selection }];
        // Input methods put their candidates by the cursor.
        let cursor = live.screen.cursor();
        let (cw, ch) = self.glyphs.cell;
        view.set_text_cursor(cursor.col * cw, cursor.row * ch, cw, ch);
        let frame = match self.renderer.draw(Target::Borrowed(drawable.texture()), (width, height), &self.theme, &mut self.glyphs, &views) {
            Ok(frame) => frame,
            Err(reason) => {
                eprintln!("moonship: cannot draw: {reason}");
                return;
            }
        };
        live.changed = false;
        drop(live);
        let copy = self.capture.is_some().then(|| drawable.copy(frame));
        drawable.present(frame);
        frame.commit();
        if self.control {
            let stats = &mut self.stats;
            stats.first.get_or_insert_with(SystemTime::now);
            stats.drawing.push(started.elapsed());
            if changed && let Some(typed) = stats.typed.take() {
                stats.echoes.push(typed.elapsed());
            }
        }
        let captured = match (self.capture.take(), copy) {
            (Some(path), Some(copy)) => {
                frame.wait();
                Some(copy.and_then(|(copy, width, height)| macos::png::write(&path, width, height, &copy.read())))
            }
            _ => None,
        };
        if let Some(result) = captured {
            reply(result);
        }
    }

    fn resized(&mut self, view: View, width: usize, height: usize, scale: f64) {
        if scale != self.glyphs.scale
            && let Ok(font) = Font::monospaced(FONT_SIZE)
        {
            self.glyphs = Glyphs::new(font, scale);
        }
        let (cols, rows) = ((width / self.glyphs.cell.0).max(1) as u16, (height / self.glyphs.cell.1).max(1) as u16);
        if (cols, rows) != lock(&self.live).screen.size() {
            let _ = self.requests.send(Request::Resize { id: self.id, cols, rows });
        }
        view.request_frame();
    }

    fn quit(&self, view: View) {
        view.release_private_pasteboard();
        self.app.terminate();
    }

    /// The cell at a pixel of the view, on the screen.
    fn cell_at(&self, x: f64, y: f64) -> (u16, u16) {
        let (cols, rows) = lock(&self.live).screen.size();
        let (cw, ch) = self.glyphs.cell;
        let col = (x.max(0.0) as usize / cw).min(usize::from(cols) - 1);
        let row = (y.max(0.0) as usize / ch).min(usize::from(rows) - 1);
        (col as u16, row as u16)
    }

    /// Gives the mouse to the program, if it tracks it and Shift is not
    /// held; else it selects.
    fn mouse(&mut self, view: View, mouse: appkit::Mouse) {
        let modes = lock(&self.live).screen.modes();
        if modes.mouse == vt::MouseTracking::None || mouse.modifiers & modifiers::SHIFT != 0 {
            self.select(view, mouse);
            return;
        }
        let button = match mouse.button {
            0 => vt::MouseButton::Left,
            1 => vt::MouseButton::Right,
            2 => vt::MouseButton::Middle,
            3 => vt::MouseButton::Back,
            4 => vt::MouseButton::Forward,
            _ => return,
        };
        let (col, row) = self.cell_at(mouse.x, mouse.y);
        let event = match mouse.kind {
            MouseKind::Down => vt::MouseEvent::Press(button),
            MouseKind::Up => vt::MouseEvent::Release(button),
            kind => {
                let pixels = modes.mouse_format == vt::MouseFormat::SgrPixels;
                if !pixels && self.reported == Some((col, row)) {
                    return;
                }
                vt::MouseEvent::Motion { held: (kind == MouseKind::Dragged).then_some(button) }
            }
        };
        self.reported = Some((col, row));
        let event = vt::Mouse { event, col, row, x: mouse.x as u32, y: mouse.y as u32, modifiers: keys::held(mouse.modifiers) };
        if let Some(bytes) = modes.mouse(event) {
            self.send(bytes);
        }
    }

    /// A press of the left button starts a selection, of cells, or of the
    /// words or lines it touches for a double or triple click; a drag moves
    /// its end.
    fn select(&mut self, view: View, mouse: appkit::Mouse) {
        if mouse.button != 0 {
            return;
        }
        let (col, row) = self.cell_at(mouse.x, mouse.y);
        let point = (usize::from(row), usize::from(col));
        let at = lock(&self.live).screen.scrolled();
        match mouse.kind {
            MouseKind::Down => {
                let unit = match mouse.clicks {
                    2 => Unit::Words,
                    3.. => Unit::Lines,
                    _ => Unit::Cells,
                };
                self.selection = Some(Selection { anchor: point, head: point, unit, at });
            }
            MouseKind::Dragged => {
                let Some(selection) = &mut self.selection else { return };
                // The press's cell has moved up with what scrolled since.
                let shift = usize::try_from(at - selection.at).unwrap_or(usize::MAX);
                selection.anchor.0 = selection.anchor.0.saturating_sub(shift);
                (selection.head, selection.at) = (point, at);
            }
            MouseKind::Up | MouseKind::Moved => return,
        }
        view.request_frame();
    }

    /// Steps of the wheel for the program, a line each: a trackpad's points
    /// are counted in lines of the cells' height.
    fn scroll(&mut self, view: View, scroll: appkit::Scroll) {
        let modes = lock(&self.live).screen.modes();
        let lines = |delta: f64| if scroll.precise { delta * self.glyphs.scale / self.glyphs.cell.1 as f64 } else { delta };
        self.scrolled = (self.scrolled.0 + lines(scroll.dy), self.scrolled.1 + lines(scroll.dx));
        let (down, across) = (self.scrolled.0.trunc(), self.scrolled.1.trunc());
        self.scrolled = (self.scrolled.0 - down, self.scrolled.1 - across);
        let (col, row) = self.cell_at(scroll.x, scroll.y);
        // Positive toward the top and the left of what is scrolled.
        let steps = [
            (if down > 0.0 { vt::Wheel::Up } else { vt::Wheel::Down }, down.abs() as usize),
            (if across > 0.0 { vt::Wheel::Left } else { vt::Wheel::Right }, across.abs() as usize),
        ];
        for (wheel, count) in steps {
            let event = vt::Mouse { event: vt::MouseEvent::Wheel(wheel), col, row, x: scroll.x as u32, y: scroll.y as u32, modifiers: keys::held(scroll.modifiers) };
            if count == 0 {
                continue;
            }
            match modes.mouse(event) {
                Some(bytes) => (0..count).for_each(|_| self.send(bytes.clone())),
                // The main screen's history scrolls instead.
                None if !modes.alt_screen && matches!(wheel, vt::Wheel::Up | vt::Wheel::Down) => {
                    let rows = count as i64 * if wheel == vt::Wheel::Up { 1 } else { -1 };
                    self.scroll_back(view, rows);
                }
                None => {}
            }
        }
    }

    /// Shows the history `rows` rows further back (forward if negative),
    /// back to the screen at the end.
    fn scroll_back(&mut self, view: View, rows: i64) {
        let top = lock(&self.live).top();
        let from = self.wanted.unwrap_or(top);
        let start = self.back.as_ref().map_or(0, |back| back.start);
        let to = from.saturating_add_signed(-rows).max(start);
        // A selection does not follow the history.
        self.selection = None;
        if to >= top {
            self.leave_history(view);
        } else if Some(to) != self.wanted {
            self.want(to);
        }
    }

    fn want(&mut self, top: u64) {
        self.wanted = Some(top);
        let _ = self.requests.send(Request::Scrollback { id: self.id, top });
    }

    /// Shows the screen again.
    fn leave_history(&mut self, view: View) {
        let (wanted, back) = (self.wanted.take(), self.back.take());
        if wanted.is_some() || back.is_some() {
            view.request_frame();
        }
    }

    /// Sends what the user types, showing the screen again if the history
    /// was.
    fn type_in(&mut self, view: View, bytes: Vec<u8>) {
        self.leave_history(view);
        self.send(bytes);
        if self.control {
            self.stats.typed = Some(Instant::now());
        }
    }

    fn send(&self, bytes: Vec<u8>) {
        if !bytes.is_empty() {
            let _ = self.requests.send(Request::Write { id: self.id, bytes });
        }
    }

    /// Obeys a line of the control channel.
    fn obey(&mut self, view: View, line: &str) {
        let words: Vec<&str> = line.split(' ').collect();
        match words.as_slice() {
            // Answered once the frame is drawn.
            ["frame", path] => {
                self.capture = Some(PathBuf::from(path));
                view.request_frame();
            }
            ["resize", width, height] => match (width.parse(), height.parse()) {
                (Ok(width), Ok(height)) => {
                    view.set_size(width, height);
                    reply(Ok(()));
                }
                _ => reply(Err(format!("not a size: {width} {height}"))),
            },
            ["quit"] => self.quit(view),
            ["click", x, y, rest @ ..] => reply(click(view, x, y, rest)),
            ["mouse", kind, button, x, y, clicks @ ..] => reply(mouse_control(view, kind, button, x, y, clicks.first().copied().unwrap_or("1"))),
            // Answered with what was copied, once Copy is handled: after this.
            ["copy"] => {
                self.copy_wanted = true;
                view.copy();
            }
            ["wheel", x, y, lines] => reply(wheel_control(view, x, y, lines)),
            ["paste", ..] => reply(view.paste(line.split_once(' ').map_or("", |(_, text)| text))),
            ["focus", how @ ("in" | "out")] => {
                view.focus(*how == "in");
                reply(Ok(()));
            }
            ["mark", selected, ..] => match selected.parse() {
                Ok(selected) => reply(view.compose(line.splitn(3, ' ').nth(2).unwrap_or(""), selected)),
                Err(_) => reply(Err(format!("not a position: {selected}"))),
            },
            ["commit", ..] => reply(view.commit(line.split_once(' ').map_or("", |(_, text)| text))),
            ["key", kind, code, held, characters, base, shifted] => reply(key_control(view, kind, code, held, [characters, base, shifted])),
            // When the first frame was committed, in nanoseconds since 1970;
            // then the time each frame took and each echo, in microseconds.
            ["stats"] => {
                let micros = |times: &[Duration]| times.iter().map(|t| t.as_micros().to_string()).collect::<Vec<_>>().join(",");
                let first = self.stats.first.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |t| t.as_nanos());
                reply_text(&format!("{first} {} {}", micros(&self.stats.drawing), micros(&self.stats.echoes)));
            }
            ["layout", layout] => {
                view.pretend_layout(layout);
                reply(Ok(()));
            }
            _ => reply(Err(format!("unknown control: {line}"))),
        }
    }
}

/// A press and a release of a button: `button` 0 (the default) for the
/// left one, 1 the right, 2 the middle; then `shift` to hold Shift.
fn click(view: View, x: &str, y: &str, rest: &[&str]) -> Result<(), String> {
    let button = rest.first().map_or(Ok(0), |b| number(b))?;
    let held = if rest.get(1) == Some(&"shift") { modifiers::SHIFT } else { 0 };
    for kind in [MouseKind::Down, MouseKind::Up] {
        view.mouse(kind, button, number(x)?, number(y)?, held, 1)?;
    }
    Ok(())
}

fn number<T: std::str::FromStr>(word: &str) -> Result<T, String> {
    word.parse().map_err(|_| format!("not a number: {word}"))
}

fn mouse_control(view: View, kind: &str, button: &str, x: &str, y: &str, clicks: &str) -> Result<(), String> {
    let kind = match kind {
        "down" => MouseKind::Down,
        "up" => MouseKind::Up,
        "drag" => MouseKind::Dragged,
        "move" => MouseKind::Moved,
        _ => return Err(format!("not a mouse event: {kind}")),
    };
    view.mouse(kind, number(button)?, number(x)?, number(y)?, 0, number(clicks)?)
}

/// A key as AppKit would hand it to the view: `down`, `repeat`, `up`, or
/// `flags` for a modifier key; its virtual key code and modifier flags, in
/// hexadecimal; and what it types with them, with none, and with Shift
/// alone, as UTF-8 in hexadecimal, `-` for nothing.
fn key_control(view: View, kind: &str, code: &str, held: &str, [characters, base, shifted]: [&str; 3]) -> Result<(), String> {
    let (kind, repeat) = match kind {
        "down" => (KeyKind::Down, false),
        "repeat" => (KeyKind::Down, true),
        "up" => (KeyKind::Up, false),
        "flags" => (KeyKind::Modifiers, false),
        _ => return Err(format!("not a key event: {kind}")),
    };
    let hex = |word: &str| u64::from_str_radix(word, 16).map_err(|_| format!("not hexadecimal: {word}"));
    let text = |word: &str| -> Result<String, String> {
        if word == "-" {
            return Ok(String::new());
        }
        let bytes = (0..word.len()).step_by(2).map(|i| word.get(i..i + 2).map_or(Err(format!("not hexadecimal: {word}")), hex)).collect::<Result<Vec<_>, _>>()?;
        String::from_utf8(bytes.into_iter().map(|b| b as u8).collect()).map_err(|_| format!("not UTF-8: {word}"))
    };
    let code = u16::try_from(hex(code)?).map_err(|_| format!("not a key code: {code}"))?;
    let (characters, base, shifted) = (text(characters)?, text(base)?, text(shifted)?);
    view.key(&appkit::Key { kind: Some(kind), code, modifiers: hex(held)? as usize, characters, base, shifted, repeat, ..appkit::Key::default() })
}

fn wheel_control(view: View, x: &str, y: &str, lines: &str) -> Result<(), String> {
    view.scroll(0, number(lines)?, false, number(x)?, number(y)?)
}

/// Answers a control line with text, its line ends and backslashes
/// escaped.
fn reply_text(text: &str) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "ok {}", text.replace('\\', "\\\\").replace('\n', "\\n"));
    let _ = out.flush();
}

/// Answers a control line.
fn reply(result: Result<(), String>) {
    let mut out = io::stdout().lock();
    let _ = match result {
        Ok(()) => writeln!(out, "ok"),
        Err(reason) => writeln!(out, "error {reason}"),
    };
    let _ = out.flush();
}

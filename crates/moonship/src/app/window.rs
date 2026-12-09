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
use std::time::{Duration, Instant};

use macos::appkit::{self, App, Event, Handler, MouseKind, Policy, View, Waker, Window, modifiers};
use macos::font::Font;
use macos::metal::Target;

use super::glyphs::Glyphs;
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
}

type Shared = Arc<Mutex<Live>>;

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
    let live = Arc::new(Mutex::new(Live { screen: vt::Screen::new(cols, rows), owed, changed: true, done: false, controls: VecDeque::new() }));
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
    };
    let window = Window::new("Moonship", size, &device, control, Box::new(viewer))?;
    if control {
        // Tests must never touch the user's clipboard.
        window.view().use_private_pasteboard(&format!("com.bgnresearch.moonship.test.{}", std::process::id()))?;
    }
    let waker = window.view().waker();
    let reader = (live.clone(), waker.clone());
    std::thread::spawn(move || read(stream, &reader.0, &reader.1));
    std::thread::spawn(move || write(writer, &queue));
    if control {
        std::thread::spawn(move || controls(&live, &waker));
    } else {
        window.show();
    }
    app.run();
    drop(window);
    Ok(())
}

/// Takes in the screen's changes until the Terminal is gone.
fn read(mut stream: UnixStream, live: &Shared, waker: &Waker) {
    let mut inbox = Vec::new();
    let mut buf = vec![0; 64 * 1024];
    while let Ok(n @ 1..) = stream.read(&mut buf) {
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
                    live.screen = vt::Screen::new(cols, rows);
                    live.owed = len;
                }
                Some(Reply::Done) => live.done = true,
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

/// Sends requests to the Core in order, each after the last is answered.
fn write(mut stream: UnixStream, queue: &mpsc::Receiver<Request>) {
    for request in queue {
        if wire::send(&mut stream, &request.encode()).is_err() || wire::receive(&mut stream, wire::MAX_FRAME).is_err() {
            return;
        }
    }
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
}

impl Handler for Viewer {
    fn event(&mut self, view: View, event: Event) {
        match event {
            Event::Wake => self.woken(view),
            Event::Frame => self.draw(view),
            Event::Resized { width, height, scale } => self.resized(view, width, height, scale),
            Event::Key(_) => {}
            Event::Text(text) => self.send(text.into_bytes()),
            Event::Marked { text, selected } => {
                self.marked = (text, selected);
                view.request_frame();
            }
            Event::Close => self.quit(view),
            Event::Mouse(mouse) => self.mouse(mouse),
            Event::Scroll(scroll) => self.scroll(scroll),
            Event::Focus(focused) => {
                let bytes = lock(&self.live).screen.modes().focus(focused);
                if let Some(bytes) = bytes {
                    self.send(bytes.to_vec());
                }
            }
            Event::Paste(text) => {
                let bytes = lock(&self.live).screen.modes().paste(&text);
                self.send(bytes);
            }
            Event::Copy => {}
        }
    }
}

impl Viewer {
    fn woken(&mut self, view: View) {
        let (changed, done, controls) = {
            let mut live = lock(&self.live);
            (live.changed && live.owed == 0, live.done, std::mem::take(&mut live.controls))
        };
        for line in controls {
            self.obey(view, &line);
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
        let (width, height, _) = view.size();
        let views = [renderer::View { screen: &live.screen, x: 0, y: 0, cursor: true, composing: (&self.marked.0, self.marked.1) }];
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
    /// held: Shift keeps the mouse for selecting.
    fn mouse(&mut self, mouse: appkit::Mouse) {
        let modes = lock(&self.live).screen.modes();
        if modes.mouse == vt::MouseTracking::None || mouse.modifiers & modifiers::SHIFT != 0 {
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
        let event = vt::Mouse { event, col, row, x: mouse.x as u32, y: mouse.y as u32, modifiers: key_modifiers(mouse.modifiers) };
        if let Some(bytes) = modes.mouse(event) {
            self.send(bytes);
        }
    }

    /// Steps of the wheel for the program, a line each: a trackpad's points
    /// are counted in lines of the cells' height.
    fn scroll(&mut self, scroll: appkit::Scroll) {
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
            let event = vt::Mouse { event: vt::MouseEvent::Wheel(wheel), col, row, x: scroll.x as u32, y: scroll.y as u32, modifiers: key_modifiers(scroll.modifiers) };
            for _ in 0..count {
                match modes.mouse(event) {
                    Some(bytes) => self.send(bytes),
                    // The main screen's history scrolls instead.
                    None => break,
                }
            }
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
            ["mouse", kind, button, x, y] => reply(mouse_control(view, kind, button, x, y)),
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

fn mouse_control(view: View, kind: &str, button: &str, x: &str, y: &str) -> Result<(), String> {
    let kind = match kind {
        "down" => MouseKind::Down,
        "up" => MouseKind::Up,
        "drag" => MouseKind::Dragged,
        "move" => MouseKind::Moved,
        _ => return Err(format!("not a mouse event: {kind}")),
    };
    view.mouse(kind, number(button)?, number(x)?, number(y)?, 0, 1)
}

fn wheel_control(view: View, x: &str, y: &str, lines: &str) -> Result<(), String> {
    view.scroll(0, number(lines)?, false, number(x)?, number(y)?)
}

/// The modifiers of an AppKit event, as the engine numbers them.
fn key_modifiers(flags: usize) -> vt::Modifiers {
    let mut held = vt::Modifiers::NONE;
    for (flag, modifier) in [
        (modifiers::SHIFT, vt::Modifiers::SHIFT),
        (modifiers::OPTION, vt::Modifiers::ALT),
        (modifiers::CONTROL, vt::Modifiers::CONTROL),
        (modifiers::COMMAND, vt::Modifiers::SUPER),
        (modifiers::CAPS_LOCK, vt::Modifiers::CAPS_LOCK),
    ] {
        if flags & flag != 0 {
            held = held | modifier;
        }
    }
    held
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

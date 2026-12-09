//! The App's window onto a Terminal: its screen kept in step with the Core
//! by a thread of its own, drawn when it changes at the display's pace,
//! and what is typed sent to its program.
//!
//! With `--control`, the App never shows its window and can never become
//! active, so it never takes focus: it obeys lines on standard input
//! instead, for tests, and answers each on standard output.

use std::collections::VecDeque;
use std::io::{self, BufRead, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use macos::appkit::{self, App, Event, Handler, KeyKind, MouseKind, Policy, View, Waker, Window, modifiers};
use macos::font::Font;
use macos::metal::Target;

use super::glyphs::Glyphs;
use super::keys::Keyboard;
use super::pane::{self, Ask, Pane, lock};
use super::renderer::Renderer;
use super::theme::Theme;
use super::{FONT_SIZE, SCALE};
use crate::cli;
use crate::wire::{self, Request};

/// Control lines not yet obeyed.
type Controls = Arc<Mutex<VecDeque<String>>>;

/// Shows Terminal `id` in a window until it is closed, or the Terminal is
/// gone.
pub fn run(id: u32, control: bool) -> Result<(), String> {
    let (stream, live) = pane::attach(id)?;
    let (cols, rows) = lock(&live).screen.size();
    let writer = cli::connect_running().map_err(|e| e.to_string())?.ok_or("no Core is running")?;
    let app = App::new(if control { Policy::Prohibited } else { Policy::Regular })?;
    let renderer = Renderer::new()?;
    let device = renderer.device().clone();
    let glyphs = Glyphs::new(Font::monospaced(FONT_SIZE)?, SCALE);
    let size = (f64::from(cols) * glyphs.cell.0 as f64 / SCALE, f64::from(rows) * glyphs.cell.1 as f64 / SCALE);
    let (requests, queue) = mpsc::channel();
    let controls = Controls::default();
    let viewer = Viewer {
        panes: vec![Pane::new(id, live.clone(), requests, glyphs.cell, glyphs.scale)],
        focused: 0,
        renderer,
        glyphs,
        theme: Theme::named("dark").ok_or("no dark theme")?,
        app,
        control,
        controls: controls.clone(),
        capture: None,
        marked: (String::new(), 0),
        copy_wanted: false,
        keyboard: Keyboard::default(),
        stats: Stats::default(),
    };
    let window = Window::new("Moonship", size, &device, control, Box::new(viewer))?;
    if control {
        // Tests must never touch the user's clipboard.
        window.view().use_private_pasteboard(&format!("com.bgnresearch.moonship.test.{}", std::process::id()))?;
    }
    let waker = window.view().waker();
    let reader = waker.clone();
    std::thread::spawn(move || pane::read(stream, id, &live, &reader));
    let replies = waker.clone();
    std::thread::spawn(move || write(writer, &queue, &replies));
    if control {
        std::thread::spawn(move || read_controls(&controls, &waker));
    } else {
        window.show();
    }
    app.run();
    drop(window);
    Ok(())
}

/// Sends requests to the Core in order, each after the last is answered,
/// and passes on what the Core answers to the Pane that asked. When the
/// Core crashes, asks the one the Keeper starts next; but what was typed
/// and may have reached the Core that crashed is never typed twice.
fn write(mut stream: UnixStream, queue: &mpsc::Receiver<Ask>, waker: &Waker) {
    for (request, asker) in queue {
        let frame = request.encode();
        let reply = match exchange(&mut stream, &frame) {
            Ok(reply) => reply,
            Err(sent) => {
                let Some(next) = cli::reconnect() else { return };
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
        if let Some(live) = asker {
            pane::answered(&live, &reply);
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
fn read_controls(controls: &Controls, waker: &Waker) {
    let push = |line: String| controls.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push_back(line);
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        push(line);
        waker.wake();
    }
    push("quit".into());
    waker.wake();
}

struct Viewer {
    panes: Vec<Pane>,
    /// The Pane keys go to.
    focused: usize,
    renderer: Renderer,
    glyphs: Glyphs,
    theme: Theme,
    app: App,
    control: bool,
    controls: Controls,
    /// Where to write the next frame drawn, for the control channel.
    capture: Option<PathBuf>,
    /// Text an input method is composing, and where its cursor is in it.
    marked: (String, usize),
    /// The control channel waits for what Copy copies.
    copy_wanted: bool,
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
                let Some(pane) = self.panes.get(self.focused) else { return };
                let modes = lock(&pane.live).screen.modes();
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
            Event::Mouse(mouse) => {
                if let Some(pane) = self.panes.get_mut(self.focused) {
                    pane.mouse(view, mouse);
                }
            }
            Event::Scroll(scroll) => {
                if let Some(pane) = self.panes.get_mut(self.focused) {
                    pane.scroll(view, scroll);
                }
            }
            Event::Focus(focused) => {
                let Some(pane) = self.panes.get(self.focused) else { return };
                let bytes = lock(&pane.live).screen.modes().focus(focused);
                if let Some(bytes) = bytes {
                    pane.send(bytes.to_vec());
                }
            }
            Event::Paste(text) => {
                let Some(pane) = self.panes.get(self.focused) else { return };
                let bytes = lock(&pane.live).screen.modes().paste(&text);
                self.type_in(view, bytes);
            }
            Event::Copy => {
                let text = self.panes.get(self.focused).and_then(Pane::selected);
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
        let controls = std::mem::take(&mut *self.controls.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
        for line in controls {
            self.obey(view, &line);
        }
        let mut gone = false;
        for pane in &mut self.panes {
            let (changed, done) = pane.woken(view);
            if changed {
                view.request_frame();
            }
            gone |= done;
        }
        if gone && !self.control {
            self.app.terminate();
        }
    }

    fn draw(&mut self, view: View) {
        let shared: Vec<_> = self.panes.iter().map(|pane| pane.live.clone()).collect();
        let lives: Vec<_> = shared.iter().map(lock).collect();
        let mut ready = true;
        for (pane, live) in self.panes.iter_mut().zip(&lives) {
            ready &= pane.ready(live, view);
        }
        if !ready {
            return;
        }
        let Some(drawable) = view.next_drawable() else {
            view.request_frame();
            return;
        };
        let started = Instant::now();
        let changed = lives.iter().any(|live| live.changed);
        let (width, height, _) = view.size();
        let marked = (self.marked.0.as_str(), self.marked.1);
        let views: Vec<_> = self
            .panes
            .iter()
            .zip(&lives)
            .enumerate()
            .map(|(i, (pane, live))| pane.view(live, if i == self.focused { marked } else { ("", 0) }))
            .collect();
        // Input methods put their candidates by the cursor.
        if let (Some(pane), Some(live)) = (self.panes.get(self.focused), lives.get(self.focused)) {
            let cursor = live.screen.cursor();
            let (cw, ch) = self.glyphs.cell;
            view.set_text_cursor(pane.at.0 + cursor.col * cw, pane.at.1 + cursor.row * ch, cw, ch);
        }
        let frame = match self.renderer.draw(Target::Borrowed(drawable.texture()), (width, height), &self.theme, &mut self.glyphs, &views) {
            Ok(frame) => frame,
            Err(reason) => {
                eprintln!("moonship: cannot draw: {reason}");
                return;
            }
        };
        drop(views);
        for mut live in lives {
            live.changed = false;
        }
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
        for pane in &mut self.panes {
            pane.fit(width, height, self.glyphs.cell, self.glyphs.scale);
        }
        view.request_frame();
    }

    fn quit(&self, view: View) {
        view.release_private_pasteboard();
        self.app.terminate();
    }

    /// Sends what the user types to the Pane keys go to, showing its screen
    /// again if its history was.
    fn type_in(&mut self, view: View, bytes: Vec<u8>) {
        let Some(pane) = self.panes.get_mut(self.focused) else { return };
        pane.leave_history(view);
        pane.send(bytes);
        if self.control {
            self.stats.typed = Some(Instant::now());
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

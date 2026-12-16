//! The App's window: the Sidebar, and beside it the Main area showing the
//! Terminal whose row is focused; or a window onto one Terminal alone.
//! Each Terminal shown has its screen kept in step with the Core by a
//! thread of its own, drawn when it changes at the display's pace, and what
//! is typed is sent to its program.
//!
//! With `--control`, the App never shows its window and can never become
//! active, so it never takes focus: it obeys lines on standard input
//! instead, for tests, and answers each on standard output. The explicit
//! --window-input variant gives the isolated test a real key window.

mod computers_sidebar;
mod previews;
mod navigation;
mod files;
mod documents;
mod explorer;
mod services;
mod projects;
mod pages;
mod confirm;
mod quit;
mod notes;
mod typing;

use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{HashMap, VecDeque};
use std::io::{self, BufRead, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use desktop::window::{
    self as native, App, Dropped, Event, Handler, KeyKind, MenuItem, MouseKind, Pointer, Policy, View, Waker, Window, modifiers,
};
use desktop::graphics::Target;
use desktop::notify::{self, Auth};

use super::alerts::{self, Alert, Alerts};
use super::close_card::{CloseCard, CloseControl};
use super::find_bar::{FindBar, Labels};
use super::switcher::{Card, Switcher};
use super::rename_card::{self, Prompt};
use super::changes::{Changes, Notebooks, Outcome};
use super::workspaces::{Workspaces, Outcome as WorkspaceOutcome};
use super::agent_inbox::{Inbox, Outcome as InboxOutcome};
use super::composer::{self, Action as Compose};
use super::trail::Trail;
use navigation::Spot;
use super::connection::Connection;
use super::hook_card::{HookCard, HookControl};
use super::icons;
use super::settings_screen::{Action as SettingAction, Control, Kept, SettingsScreen, Typed};
use super::sounds::Player;
use super::updater::{self, Stage, Updater};
use super::glyphs::{Glyphs, Style};
use super::menus::{self, Command};
use super::pane::{self, Ask, Asker, Copied, Marked, Pane, lock};
use super::renderer::{Align, Mark, Renderer};
use super::sidebar::{self, Bar, Button, Divider, Rect};
use super::theme::{DARK, LIGHT, Theme};
use super::SCALE;
use crate::layout::Side;
use crate::settings::{self, FONT_SIZES, Settings};
use crate::{agents, claude, cli};
use crate::wire::{self, Reply, Request};

/// Control lines not yet obeyed.
type Controls = Arc<Mutex<VecDeque<String>>>;

/// The user's default that keeps the Sidebar put away, and the View
/// menu's item's titles for what it does next.
const INSPECTOR_HIDDEN: &str = "InspectorHidden";
const SIDEBAR_HIDDEN: &str = "SidebarHidden";

/// The user's default that keeps how wide the Sidebar's edge made it, in
/// points, as Rex keeps its.
const SIDEBAR_WIDTH: &str = "SidebarWidth";
const INSPECTOR_WIDTH: &str = "InspectorWidth";

/// The user's defaults' flag for Secure Keyboard Entry, which is kept on
/// once asked for, as Terminal.app, iTerm2 and Ghostty keep it.
const SECURE_KEYBOARD: &str = "SecureKeyboardEntry";

/// How opaque a scroll bar's thumb is, out of 255: its Terminal's text at
/// a little under half, as macOS's overlay thumbs.
const SCROLLER_ALPHA: u8 = 0x73;

/// What the Help menu leads to: the README, which tells how to use it.
const HELP: &str = "https://github.com/burakgon/moonship#readme";
const HIDE_SIDEBAR: &str = "Hide Sidebar";
const SHOW_SIDEBAR: &str = "Show Sidebar";

/// The window's size when it first opens, in points.
const APP_SIZE: (f64, f64) = (1100.0, 700.0);

/// Moonship's bundle identifier: `UNUserNotificationCenter` is only touched
/// when running inside a `.app` bundle with this identifier.
const BUNDLE_ID: &str = "com.bgnresearch.moonship";

/// A notification recorded in control mode (which never touches
/// `UNUserNotificationCenter`).
struct RecordedNotification {
    identifier: String,
    terminal_id: u32,
    sound: String,
    title: String,
    body: String,
}

/// How the App posts and removes system notifications: only in a real
/// `Moonship.app` bundle, and recorded in control mode instead of touching
/// `UNUserNotificationCenter`.
enum Notifications {
    /// Outside a real `Moonship.app` bundle: behaves identically to today.
    Unavailable,
    /// Real `Moonship.app` bundle outside control mode.
    Real(Rc<OnceCell<notify::Center>>),
    /// Real `Moonship.app` bundle in control mode: records posts and removals.
    Control {
        auth: Auth,
        posted: Vec<RecordedNotification>,
        removed: Vec<String>,
        /// How many times the authorization would have been read again.
        refreshed: usize,
    },
}

impl Notifications {
    fn available(&self) -> bool {
        match self {
            Notifications::Unavailable => false,
            Notifications::Real(cell) => cell.get().is_some(),
            Notifications::Control { .. } => true,
        }
    }

    fn auth(&self) -> Option<Auth> {
        match self {
            Notifications::Unavailable => None,
            Notifications::Real(cell) => cell.get().map(notify::Center::auth),
            Notifications::Control { auth, .. } => Some(*auth),
        }
    }

    /// Reads the authorization again, as the user may have changed it in
    /// System Settings while the window was away.
    fn refresh(&mut self) {
        match self {
            Notifications::Unavailable => {}
            Notifications::Real(cell) => {
                if let Some(center) = cell.get() {
                    center.refresh();
                }
            }
            Notifications::Control { refreshed, .. } => *refreshed += 1,
        }
    }

    fn request_authorization(&mut self) {
        match self {
            Notifications::Unavailable => {}
            Notifications::Real(cell) => {
                if let Some(center) = cell.get() {
                    center.request_authorization();
                }
            }
            Notifications::Control { auth, .. } => {
                if *auth == Auth::NotAsked {
                    *auth = Auth::Asking;
                }
            }
        }
    }

    fn post(&mut self, identifier: &str, terminal_id: u32, title: &str, body: &str, sound: notify::Sound<'_>) {
        match self {
            Notifications::Unavailable => {}
            Notifications::Real(cell) => {
                if let Some(center) = cell.get()
                    && let Err(reason) = center.post(identifier, &terminal_id.to_string(), title, body, sound)
                {
                    eprintln!("moonship: cannot post a notification: {reason}");
                }
            }
            Notifications::Control { posted, .. } => {
                let sound = match sound {
                    notify::Sound::None => "none".to_owned(),
                    notify::Sound::Default => "default".to_owned(),
                    notify::Sound::Named(name) => name.to_owned(),
                };
                posted.push(RecordedNotification {
                    identifier: identifier.to_owned(),
                    terminal_id,
                    sound,
                    title: title.to_owned(),
                    body: body.to_owned(),
                });
            }
        }
    }

    fn remove_delivered(&mut self, identifiers: &[String]) {
        if identifiers.is_empty() {
            return;
        }
        match self {
            Notifications::Unavailable => {}
            Notifications::Real(cell) => {
                if let Some(center) = cell.get() {
                    center.remove_delivered(identifiers);
                }
            }
            Notifications::Control { removed, .. } => {
                removed.extend(identifiers.iter().cloned());
            }
        }
    }

    fn take_clicks(&self) -> Vec<Option<u32>> {
        match self {
            Notifications::Real(cell) => cell.get().map_or_else(Vec::new, notify::Center::take_clicks),
            Notifications::Unavailable | Notifications::Control { .. } => Vec::new(),
        }
    }
}

/// The settings as the file says them, each line not understood leaving
/// its setting as in `now`, and the problems, which are told; the defaults
/// if there is none. None if it cannot be read.
fn read_settings(now: &Settings) -> Option<(Settings, Vec<settings::Problem>)> {
    let Some(path) = settings::path() else { return Some((Settings::default(), Vec::new())) };
    match settings::read(&path, now) {
        Ok(Some((settings, problems))) => {
            for problem in &problems {
                eprintln!("moonship: {}", settings::told(&path, problem));
            }
            Some((settings, problems))
        }
        Ok(None) => Some((Settings::default(), Vec::new())),
        Err(reason) => {
            eprintln!("moonship: {reason}");
            None
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Control,
    /// An isolated test profile with ordinary AppKit input and focus.
    WindowInput,
}

/// The App: the Sidebar and the Main area, until the window is closed.
pub fn run_app(mode: Mode) -> Result<(), String> {
    let control = mode != Mode::Normal;
    // Finder installs and manual replacements do not run the updater.
    let connection = Connection::new(crate::bridge::selected().cloned(), false);
    let remote = connection.remote();
    if !control
        && !remote
        && let Err(reason) = agents::refresh()
    {
        eprintln!("moonship: cannot refresh agent skills: {reason}");
    }
    // Opening the App starts Moonship, if it is not running, and brings back
    // the Terminals of before a reboot, if they wait to be.
    let writer = cli::connect().map_err(|e| e.to_string())?;
    if !remote {
        let (argv, cwd, env) = cli::new_shell(&settings::current());
        let _ = cli::ask(&Request::Restore { argv, cwd, env });
    }
    let told = sidebar::Shared::default();
    let mut bar = Bar::new(told.clone());
    // Put away as it was left, as Rex keeps it; never in a test, which
    // must leave the user's defaults alone.
    if !control {
        bar.hide(native::remembered(SIDEBAR_HIDDEN));
        bar.inspector_hidden = native::remembered(INSPECTOR_HIDDEN);
        if let Some(width) = native::remembered_number(INSPECTOR_WIDTH).filter(|w| w.is_finite()) {
            bar.inspector_width = width.clamp(220., 480.);
        }
        if let Some(width) = native::remembered_number(SIDEBAR_WIDTH) {
            bar.set_width(width);
        }
    }
    if !remote && let Err(reason) = desktop::browser::prepare() {
        eprintln!("moonship: browser initialization failed: {reason}");
    }
    let (window, app, waker, controls) = open(mode, APP_SIZE, true, writer, connection.clone(), Some(bar), |_, _, _| Vec::new())?;
    // The Dock's menu, and folders given to the App from outside it; the
    // App comes forward for them, unless a test drives it.
    window.view().serve(&menus::DOCK, !control)?;
    if desktop::browser::available() {
        window.view().browser(match mode {
            Mode::Normal => "bind",
            Mode::Control => "bind-test",
            Mode::WindowInput => "bind-window-test",
        })?;
        if let Err(reason) = crate::browser::listen() {
            eprintln!("moonship: browser control unavailable: {reason}");
        }
    }
    let follower = waker.clone();
    std::thread::spawn(move || sidebar::follow(&told, &follower, &connection, true));
    if control {
        if mode == Mode::WindowInput {
            window.show();
        }
        std::thread::spawn(move || read_controls(&controls, &waker));
    } else {
        // Where it was left, as Ghostty's and Rex's open; never in a test,
        // which must leave the user's defaults alone.
        window.remember_frame("Moonship")?;
        window.show();
        #[cfg(target_os = "macos")]
        if !remote && notify::is_app_bundle(BUNDLE_ID)
            && let Err(reason) = crate::bridge::installation()
                .map_err(|error| error.to_string())
                .and_then(|id| desktop::direct::launch(&id))
        {
            eprintln!("moonship: Direct unavailable: {reason}");
        }
    }
    app.run();
    #[cfg(target_os = "macos")]
    desktop::direct::shutdown();
    drop(window);
    Ok(())
}

/// Shows Terminal `id` in a window until it is closed, or the Terminal is
/// gone.
pub fn run(id: u32, control: bool) -> Result<(), String> {
    let connection = Connection::new(crate::bridge::selected().cloned(), true);
    let (stream, live) = pane::attach(id, &connection)?;
    if lock(&live).owed == 0 {
        connection.screen_ready(true);
    }
    let (cols, rows) = lock(&live).screen.size();
    let writer = cli::connect_running().map_err(|e| e.to_string())?.ok_or("no Core is running")?;
    let (settings, _) = read_settings(&Settings::default()).unwrap_or_default();
    let cell = Glyphs::new(settings.terminal_font()?, SCALE).cell;
    let size = (f64::from(cols) * cell.0 as f64 / SCALE, f64::from(rows) * cell.1 as f64 / SCALE);
    let reading = live.clone();
    let panes = |requests: mpsc::Sender<Ask>, cell, scale| vec![Pane::new(id, live, requests, cell, scale)];
    let mode = if control { Mode::Control } else { Mode::Normal };
    let (window, app, waker, controls) = open(mode, size, false, writer, connection, None, panes)?;
    let reader = waker.clone();
    std::thread::spawn(move || pane::read(stream, id, &reading, &reader));
    if control {
        std::thread::spawn(move || read_controls(&controls, &waker));
    } else {
        window.show();
    }
    app.run();
    drop(window);
    Ok(())
}

/// Opens the window, `size` points, and starts the thread that asks the
/// Core what it is asked to on `writer`; the window does not show yet.
fn open(
    mode: Mode,
    size: (f64, f64),
    seamless: bool,
    writer: UnixStream,
    connection: Connection,
    bar: Option<Bar>,
    panes: impl FnOnce(mpsc::Sender<Ask>, (usize, usize), f64) -> Vec<Pane>,
) -> Result<(Window, App, Waker, Controls), String> {
    let control = mode != Mode::Normal;
    let app = App::new(if mode == Mode::Control { Policy::Prohibited } else { Policy::Regular })?;
    let hidden = bar.as_ref().is_some_and(Bar::hidden);
    if control {
        // Tests must not hang on the user's appearance: the App's stands in
        // for the system's, dark until told otherwise.
        app.set_appearance(Some(true))?;
    }
    // What the settings hold, taken before they are read: their watcher
    // begins from it, so that what is saved while the App opens, before it
    // watches anything, is not lost between the two.
    let watched = settings::path().map(|path| {
        let seen = settings::snapshot(&path);
        (path, seen)
    });
    let (settings, problems) = read_settings(&Settings::default()).unwrap_or_default();
    let dark = app.dark()?;
    let renderer = Renderer::new()?;
    let device = renderer.device().clone();
    let glyphs = Glyphs::new(settings.terminal_font()?, SCALE);
    let fixed = fixed(&settings);
    let (requests, queue) = mpsc::channel();
    let controls = Controls::default();
    let reload = Arc::new(AtomicBool::new(false));
    let with_bar = bar.is_some();
    let remembered = SettingsScreen::remembered(&settings, (LIGHT, DARK));
    // Tests see the first look at once.
    let first = if control { Duration::from_millis(300) } else { updater::FIRST };
    let (updater, worker) =
        (with_bar && crate::bridge::selected().is_none()).then(|| Updater::new(settings.updates, first)).flatten().unzip();
    let option = settings.option;
    // Decided once at launch from NSBundle.mainBundle: only a real Moonship.app
    // bundle uses UserNotifications, and control mode records without touching it.
    let in_bundle = with_bar && notify::is_app_bundle(BUNDLE_ID);
    let (notifications, notify_slot) = match (in_bundle, control) {
        (true, false) => {
            let slot = Rc::new(OnceCell::new());
            (Notifications::Real(slot.clone()), Some(slot))
        }
        (true, true) => (Notifications::Control { auth: Auth::NotAsked, posted: Vec::new(), removed: Vec::new(), refreshed: 0 }, None),
        (false, _) => (Notifications::Unavailable, None),
    };
    let viewer = Viewer {
        fleet: Default::default(),
        forwards: Default::default(),
        connection: connection.clone(),
        panes: panes(requests.clone(), glyphs.cell, glyphs.scale),
        zoomed: 0.0,
        focused: 0,
        bar,
        requests,
        size: (0, 0),
        pressed: None,
        pressed_tool: None,
        key: false,
        // Control mode never puts its window on screen, so assume visible
        // until `visible off` simulates hiding/minimization.
        visible: control,
        heard: None,
        pointer: Pointer::Arrow,
        link: None,
        pointed: None,
        links_opened: Vec::new(),
        moves: Vec::new(),
        told_defaults: Vec::new(),
        alerts: Alerts::default(),
        sounded: Vec::new(),
        player: Player::default(),
        notifications,
        delivered: HashMap::new(),
        next_notification: 0,
        pending_clicks: VecDeque::new(),
        forwarded: 0,
        badge: 0,
        renderer,
        glyphs,
        theme: if dark { settings.theme.1 } else { settings.theme.0 },
        settings,
        reload: reload.clone(),
        problems,
        remembered,
        screen: None,
        told: false,
        closing: None,
        confirmation: None,
        notes: None,
        switching: None,
        renaming: None,
        trail: Trail::default(),
        context: None,
        provider_choices: Vec::new(),
        titled: String::new(),
        // Never remembered for a test, which must leave the user's
        // defaults alone.
        secure: !control && native::remembered(SECURE_KEYBOARD),
        secured: false,
        hooking: None,
        computers: None,
        explorer: Default::default(),
        services: Default::default(),
        project_actions: Default::default(),
        pages: Default::default(),
        files: None,
        editors: Default::default(),
        recent_files: Default::default(),
        changes: None,
        workspaces: None,
        inbox: None,
        chats: Default::default(),
        notebooks: Notebooks::default(),
        foregrounds: Arc::default(),
        copied: Arc::default(),
        opened: None,
        app,
        control,
        controls: controls.clone(),
        capture: None,
        marked: (String::new(), 0),
        copy_wanted: false,
        stats: Stats::default(),
        // Tests see it still, as they see each frame they ask for.
        turning: !control,
        stilled: 0,
        turned: Instant::now(),
        next_step: None,
        updater,
        relaunched: None,
    };
    #[cfg(target_os = "linux")]
    let commands = (!viewer.connection.remote(), viewer.updater.is_some());
    let window = Window::new("Moonship", size, &device, control, seamless, Box::new(viewer))?;
    #[cfg(target_os = "linux")]
    window.view().set_desktop_commands(commands.0, commands.1);
    window.set_appearance(fixed)?;
    window.view().set_menus(if with_bar { &menus::APP } else { &menus::ONE })?;
    window.view().set_option(option);
    if hidden {
        window.view().retitle(Command::ToggleSidebar as isize, SHOW_SIDEBAR)?;
    }
    if !control && native::remembered(SECURE_KEYBOARD) {
        window.view().check(Command::SecureKeyboardEntry as isize, true)?;
    }
    if control {
        // Tests must never touch the user's clipboard.
        // A force-closed test can leave a named pasteboard until logout.
        // PID reuse must not pick up content from a previous process.
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        window
            .view()
            .use_private_pasteboard(&format!("com.bgnresearch.moonship.test.{}.{nonce}", std::process::id()))?;
    }
    let waker = window.view().waker();
    if let Some(slot) = notify_slot {
        match notify::Center::start(BUNDLE_ID, waker.clone()) {
            Ok(center) => {
                let _ = slot.set(center);
            }
            Err(reason) => eprintln!("moonship: notifications unavailable: {reason}"),
        }
    }
    if let Some(worker) = worker {
        let woken = waker.clone();
        std::thread::spawn(move || worker.run(&woken));
    }
    let replies = waker.clone();
    std::thread::spawn(move || write(writer, &queue, connection.remote(), || connection.reconnect(|| true), || replies.wake()));
    if let Some((path, seen)) = watched {
        let saved = waker.clone();
        std::thread::spawn(move || {
            let changed = || {
                reload.store(true, Ordering::Release);
                saved.wake();
            };
            if let Err(e) = settings::watch(&path, seen, changed) {
                eprintln!("moonship: cannot watch {}: {e}", path.display());
            }
        });
    }
    Ok((window, app, waker, controls))
}

/// How the window looks to AppKit, which draws its title bar: as the
/// themes the settings name are, if they are both dark or both light; as
/// the system, if they follow it from one to the other.
fn fixed(settings: &Settings) -> Option<bool> {
    let (light, dark) = settings.theme;
    (light.is_dark() == dark.is_dark()).then(|| dark.is_dark())
}

/// Sends requests to the Core in order, each after the last is answered,
/// and passes on what the Core answers to the Pane that asked. When the
/// Core crashes, asks the one the Keeper starts next; but what was typed
/// and may have reached the Core that crashed is never typed twice.
fn write(
    mut stream: UnixStream,
    queue: &mpsc::Receiver<Ask>,
    remote: bool,
    mut reconnect: impl FnMut() -> Option<UnixStream>,
    wake: impl Fn(),
) {
    let mut waiting: VecDeque<Ask> = VecDeque::new();
    let mut outstanding = 0;
    // Old Cores answer an unknown request with a failure. Old Bridges
    // close just that channel. Learn this once per writer, before typing.
    let mut supports_present = None;
    'requests: loop {
        if waiting.is_empty() {
            match queue.recv() {
                Ok(ask) => waiting.push_back(ask),
                Err(_) => return,
            }
        }
        waiting.extend(queue.try_iter());
        let Some((request, asker)) = waiting.pop_front() else { continue };
        if needless(&request, asker.is_some(), waiting.iter().map(|(later, _)| later)) {
            continue;
        }
        let request = match request {
            Request::Present { id, size, intent } if supports_present == Some(false) => {
                // A legacy Resize immediately takes over the other screen.
                if intent == wire::Presentation::Follow {
                    continue;
                }
                let Some(size) = size else { continue };
                size.resize(id)
            }
            other => other,
        };
        let frame = request.encode();
        // Keep all requests in order on one stream. Writes are the hot
        // path. They can be in flight together, and later questions drain
        // those acknowledgements before reading their own answer.
        let typing = remote && matches!(request, Request::Write { .. });
        let still_current =
            || matches!(&asker,Some(Asker::Input(live,seq)) if lock(live).subscription()==Some(*seq));
        if typing && !still_current() {
            continue;
        }
        if outstanding > 0 && (!typing || outstanding >= 64) {
            let drained = (0..outstanding).all(|_| wire::receive(&mut stream, 4096).is_ok());
            outstanding = 0;
            if !drained {
                let Some(next) = reconnect() else { return };
                stream = next;
            }
        }
        if typing {
            if !still_current() {
                continue;
            }
            if wire::send(&mut stream, &frame).is_err() {
                // A failed write_all never sent a complete framed request.
                // Never resend after a complete write, including on EOF.
                outstanding = 0;
                let Some(next) = reconnect() else { return };
                stream = next;
                if !still_current() || wire::send(&mut stream, &frame).is_err() {
                    continue;
                }
            }
            outstanding += 1;
            continue;
        }
        // The replacement stream can disappear too, for example while
        // sending the first resize after a route change. Keep the writer
        // alive across successive cuts. Once a complete frame was sent
        // only repeat queries and the idempotent resize.
        let mut retried = false;
        let reply = loop {
            let sent = match exchange(&mut stream, &frame) {
                Ok(reply) => break reply,
                Err(sent) => sent,
            };
            if retried {
                if !remote {
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            let Some(next) = reconnect() else { return };
            stream = next;
            if sent
                && remote
                && matches!(request, Request::Present { .. })
                && supports_present.is_none()
            {
                supports_present = Some(false);
                waiting.push_front((request, asker));
                continue 'requests;
            }
            if sent
                && (matches!(request, Request::Write { .. })
                    || remote
                        && !matches!(
                            request,
                            Request::Resize { .. }
                                | Request::Present { .. }
                                | Request::Scrollback { .. }
                                | Request::Find { .. }
                                | Request::CopyMove { .. }
                                | Request::CopyFind { .. }
                                | Request::CopyText { .. }
                                | Request::Text { .. }
                                | Request::Foreground { .. }
                        ))
            {
                continue 'requests;
            }
            retried = true;
        };
        if let Some(Asker::Reply(answer)) = asker {
            if let Some(reply) = Reply::decode(&reply) {
                let _ = answer.send((request, reply));
            }
            drop(answer);
            wake();
            continue;
        }
        // A Core of before the colors refuses a resize that tells them, and
        // one of before the size of cells a resize that tells it, as one
        // runs until it is handed off: each is told what it reads.
        let refused = |reply: &[u8]| matches!(Reply::decode(reply), Some(Reply::Failed { reason }) if reason == "malformed request");
        if matches!(request, Request::Present { .. }) {
            supports_present = Some(!refused(&reply));
            if supports_present == Some(false) {
                waiting.push_front((request, None));
            }
            continue;
        }
        let reply = match request {
            // A Core of before Panes opened beside opens a Terminal of its own.
            Request::Beside { argv, cwd, env, .. } | Request::Helper { argv, cwd, env, .. } if refused(&reply) => {
                waiting.push_front((Request::Open { argv, cwd, env }, asker));
                continue;
            }
            // A Core of before match counts refuses a Find that asks for one.
            Request::Find { id, text, row, col, backwards, count: true } if refused(&reply) => {
                exchange(&mut stream, &Request::Find { id, text, row, col, backwards, count: false }.encode()).unwrap_or(reply)
            }
            Request::Resize { id, cols, rows, cell: Some(cell), colors } if refused(&reply) => {
                let reply = match colors {
                    Some(_) => exchange(&mut stream, &Request::Resize { id, cols, rows, cell: Some(cell), colors: None }.encode()).unwrap_or(reply),
                    None => reply,
                };
                match refused(&reply) {
                    true => exchange(&mut stream, &Request::Resize { id, cols, rows, cell: None, colors: None }.encode()).unwrap_or(reply),
                    false => reply,
                }
            }
            _ => reply,
        };
        match asker {
            Some(Asker::Pane(live)) => {
                pane::answered(&live, &reply);
                wake();
            }
            Some(Asker::Opened(answer, title)) => {
                let result = match Reply::decode(&reply) {
                    Some(Reply::Opened { id }) => {
                        if let Some(title) = title {
                            waiting.push_front((Request::Rename { id, name: title.into() }, None));
                        }
                        Ok(id)
                    }
                    Some(Reply::Failed { reason }) => Err(reason),
                    _ => Err("Could not confirm the new terminal.".into()),
                };
                let _ = answer.send(result);
                wake();
            }
            Some(Asker::Found(live, asked)) => {
                pane::found(&live, asked, &reply);
                wake();
            }
            Some(Asker::Input(..)) => unreachable!("sent by the remote writer"),
            Some(Asker::Reply(_)) => unreachable!("answered with its request"),
            Some(Asker::Copied(copied)) => {
                let text = match Reply::decode(&reply) {
                    Some(Reply::Text { text }) => Some(text),
                    _ => None,
                };
                *copied.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(text);
                wake();
            }
            Some(Asker::Closing(id, answers)) => {
                let answer = match Reply::decode(&reply) {
                    Some(Reply::Foreground { name, busy }) => Some((name, busy)),
                    _ => None,
                };
                answers.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((id, answer));
                wake();
            }
            None => {}
        }
    }
}

#[test]
fn a_second_cut_during_resize_cannot_silence_the_window_or_repeat_a_command() {
    use std::net::Shutdown;
    // One dead socket. Its replacement accepts a frame, then closes
    // without a reply. Only the third socket can finish an exchange.
    for resize in [true, false] {
        let dead = UnixStream::pair().unwrap().0;
        let (second, mut partial) = UnixStream::pair().unwrap();
        partial.shutdown(Shutdown::Write).unwrap();
        let (third, mut live) = UnixStream::pair().unwrap();
        for _ in 0..2 {
            wire::send(&mut live, &Reply::Done.encode()).unwrap();
        }
        let first = if resize {
            Request::Resize { id: 1, cols: 80, rows: 24, cell: None, colors: None }
        } else {
            Request::Close { id: 1, helpers: false }
        };
        let original = first.encode();
        let (tx, queue) = mpsc::channel();
        tx.send((first, None)).unwrap();
        tx.send((Request::Focus { id: 2 }, None)).unwrap();
        drop(tx);
        let mut routes = [second, third].into_iter();
        write(dead, &queue, true, || routes.next(), || {});
        drop(routes);
        assert_eq!(wire::receive(&mut partial, 1024).unwrap(), original[4..]);
        if resize {
            assert_eq!(wire::receive(&mut live, 1024).expect("resize was abandoned"), original[4..]);
        }
        assert_eq!(wire::receive(&mut live, 1024).expect("writer terminated"), Request::Focus { id: 2 }.encode()[4..]);
    }
}

/// A path as a shell reads it, one word, as Ghostty writes a file dropped
/// on it (`Ghostty.Shell.escape`): a backslash before each character a
/// shell would take otherwise.
fn shell_escaped(path: &str) -> String {
    const SPECIAL: &str = "\\ ()[]{}<>\"'`!#$&;|*?\t";
    let mut escaped = String::with_capacity(path.len());
    for c in path.chars() {
        if SPECIAL.contains(c) {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

/// Whether a request is not to be sent, one asked for since making it
/// needless: a drag asks for many sizes or dividers, typing for many
/// finds, and output for many refreshes of the same page, and only the
/// last of each matters. One someone waits on is always sent, but a find,
/// as the find bar heeds only the last, and a page of history, as a Pane
/// shows the last that comes.
fn needless<'a>(request: &Request, awaited: bool, mut later: impl Iterator<Item = &'a Request>) -> bool {
    let heeded = awaited && !matches!(request, Request::Find { .. } | Request::Scrollback { .. });
    !heeded && later.any(|later| supersedes(later, request))
}

/// Whether a request makes an earlier one needless.
fn supersedes(later: &Request, earlier: &Request) -> bool {
    match (later, earlier) {
        (Request::Resize { id: a, .. }, Request::Resize { id: b, .. }) => a == b,
        (
            Request::Present {
                id: a,
                size,
                intent,
            },
            Request::Present {
                id: b,
                intent: earlier,
                ..
            },
        ) => {
            a == b
                && (size.is_none()
                    || *intent == wire::Presentation::Claim
                    || *earlier != wire::Presentation::Claim)
        }
        (Request::Find { id: a, .. }, Request::Find { id: b, .. }) => a == b,
        (Request::Scrollback { id: a, .. }, Request::Scrollback { id: b, .. }) => a == b,
        (Request::Divide { id: a, side: s, .. }, Request::Divide { id: b, side: t, .. }) => a == b && s == t,
        _ => false,
    }
}

#[test]
fn copy_mode_needs_only_the_last_page_asked_for_while_output_runs_ahead() {
    let pending = Request::Scrollback { id: 7, top: 20 };
    assert!(supersedes(&Request::Scrollback { id: 7, top: 20 }, &pending));
    assert!(supersedes(&Request::Scrollback { id: 7, top: 80 }, &pending));
    assert!(!supersedes(&Request::Scrollback { id: 9, top: 20 }, &pending));
    let motion = Request::CopyMove { id: 7, from: (20, 0), motion: vt::Motion::Down, count: 1, text: String::new() };
    assert!(!supersedes(&motion, &pending));
    assert!(!supersedes(&motion, &motion));
    // The page a Pane waits for is not sent once it has asked for another,
    // nor the text a find bar looks for once more is typed; a motion a
    // Pane waits for always is, and so is a size someone waits on.
    let find = |text: &str| Request::Find { id: 7, text: text.into(), row: 0, col: 0, backwards: true, count: true };
    let size = |cols| Request::Resize { id: 7, cols, rows: 24, cell: None, colors: None };
    assert!(needless(&pending, true, [Request::Scrollback { id: 7, top: 80 }].iter()));
    assert!(!needless(&pending, true, [Request::Scrollback { id: 9, top: 80 }, find("a")].iter()));
    assert!(needless(&find("a"), true, [find("ab")].iter()));
    assert!(!needless(&motion, true, [Request::CopyMove { id: 7, from: (21, 0), motion: vt::Motion::Down, count: 1, text: String::new() }].iter()));
    assert!(needless(&size(80), false, [size(81)].iter()));
    assert!(!needless(&size(80), true, [size(81)].iter()));
    assert!(!needless(&size(80), false, [].iter()));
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

/// What a press of the mouse went to: its drags and its release go there
/// too.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Pressed {
    /// The Sidebar, at a Terminal's row or not, or a Pane's header: where it
    /// was pressed; a drag once the pointer has gone far enough from there.
    Row { id: Option<u32>, at: (f64, f64), dragged: bool, by_row: bool },
    Pane(usize),
    /// The dimmed area behind a Helper. Consume the whole click.
    Dismiss(u32),
    /// The find bar, which a press leaves open.
    Find,
    /// A divider between Panes, dragged to divide its row or column anew.
    Divider(Divider),
    BrowserDivider(super::browser_pane::Slot),
    /// The Sidebar's edge, dragged to make it wider or narrower: where it
    /// was pressed, and how wide the Sidebar was then, in points.
    Edge {
        at: f64,
        width: f64,
        right: bool,
    },
    /// An entry in the Attention strip, which looks at its Agent when let
    /// go of.
    Entry(u32),
    /// A button at the Sidebar's head, used when let go of over it.
    Button(Button),
    /// Where the window has nothing but its title bar would: a press there
    /// moves the window.
    Chrome,
    /// The settings screen's card, at a control or not; or the window
    /// around a card, which puts it away when let go of.
    Setting(Option<Control>),
    Backdrop,
    /// The card that asks before a Terminal closes, at a control or not.
    Closing(Option<CloseControl>),
    /// The card that asks about Claude Code's hook, or about setting up
    /// the agents, at a control or not.
    Hook(Option<HookControl>),
}

/// The escape key's code (`kVK_Escape`).
/// The commands of a row's menu: told as a number from `ROW_TAG` on, its
/// Terminal's number and a 16-bit command or provider index.
const ROW_TAG: isize = 1 << 24;
const ROW_FOCUS: isize = 0;
const ROW_PIN: isize = 1;
const ROW_RIGHT: isize = 2;
const ROW_BELOW: isize = 3;
const ROW_CLOSE: isize = 4;
const ROW_RENAME: isize = 5;
const ROW_HELPER: isize = 6;
const ROW_DETACH: isize = 7;
const ROW_AGENT: isize = 8;
const ROW_TOOLS: isize = 12;
const ROW_PROVIDER: isize = 16;

fn row_tag(id: u32, action: isize) -> isize {
    ROW_TAG + ((id as isize) << 16) + action
}

const ESCAPE: u16 = 0x35;
/// Return's, and the keypad's Enter (`kVK_Return`, `kVK_ANSI_KeypadEnter`).
const RETURN: u16 = 0x24;
const ENTER: u16 = 0x4c;

/// The delete key's code, which deletes backward (`kVK_Delete`).
const DELETE: u16 = 0x33;

/// What the Main area says when there is no Terminal.
const LINK_MODIFIERS: usize = if cfg!(target_os = "linux") {
    modifiers::COMMAND | modifiers::CONTROL
} else {modifiers::COMMAND};
const HINT: &str = if cfg!(target_os = "linux") { "Ctrl+Shift+T opens a Terminal" } else { "⌘T opens a Terminal" };

/// Tab's key, the brackets' and the equals sign's, in their places on a
/// U.S. keyboard.
const TAB: u16 = 0x30;
const RIGHT_BRACKET: u16 = 0x1e;
const LEFT_BRACKET: u16 = 0x21;
const EQUAL: u16 = 0x18;

/// The keys of the digits 1 to 9, in their places on a U.S. keyboard.
const DIGITS: [u16; 9] = [0x12, 0x13, 0x14, 0x15, 0x17, 0x16, 0x1a, 0x1c, 0x19];

/// The arrow keys' codes (`kVK_LeftArrow`..`kVK_UpArrow`).
const LEFT: u16 = 0x7b;
const RIGHT: u16 = 0x7c;
const DOWN: u16 = 0x7d;
const UP: u16 = 0x7e;

/// How far the pointer goes, in points, before a press is a drag.
const DRAG: f64 = 4.0;

struct Delivered {
    route: Connection,
    terminal: u32,
    identifiers: Vec<String>,
}

struct Viewer {
    fleet: computers_sidebar::Fleet,
    forwards: super::forwards::Forwards,
    connection: Connection,
    /// The Terminals shown, in the order they are drawn.
    panes: Vec<Pane>,
    /// The text of a Terminal selected whole, once the Core tells it.
    copied: Copied,
    /// Points the View menu made the Terminals' text bigger by, or smaller:
    /// never written to the settings, which keep their size.
    zoomed: f64,
    /// The Pane keys go to.
    focused: usize,
    /// The Sidebar, in the App; none in a window onto one Terminal.
    bar: Option<Bar>,
    requests: mpsc::Sender<Ask>,
    /// The window's size, in pixels.
    size: (usize, usize),
    pressed: Option<Pressed>,
    pressed_tool: Option<Button>,
    /// The window is at the front, taking keys; whether it is on screen (in
    /// control mode, simulated via `visible`); and the Terminal last told that
    /// keys go to it.
    key: bool,
    visible: bool,
    heard: Option<u32>,
    /// What the pointer looks like.
    pointer: Pointer,
    /// The link the pointer is over with ⌘ held: its Pane, its number in
    /// the screen the Pane shows, and where it leads.
    link: Option<(usize, Marked, String)>,
    /// Where the pointer was last, while it is over the view.
    pointed: Option<(f64, f64)>,
    /// The links a ⌘-click would have opened, in control mode, which opens
    /// none.
    links_opened: Vec<String>,
    /// In control mode, how many clicks each press that would have moved
    /// the window was, for the control channel's `moves`.
    moves: Vec<usize>,
    /// In control mode, what the user's defaults would have been told, a
    /// line each, for the control channel's `defaults`.
    told_defaults: Vec<String>,
    alerts: Alerts,
    /// The Alerts sounded, and when, in control mode, which sounds none.
    sounded: Vec<(Alert, SystemTime)>,
    player: Player,
    /// System notifications through `UNUserNotificationCenter` (or recorded in
    /// control mode), only when running inside a real `Moonship.app` bundle.
    notifications: Notifications,
    /// Delivered notification identifiers per Terminal, removed when attended.
    delivered: HashMap<u32, Delivered>,
    next_notification: u64,
    /// Notification clicks received before the first Sidebar arrived.
    pending_clicks: VecDeque<Option<u32>>,
    /// In control mode, how many times a notification click brought the App forward.
    forwarded: usize,
    /// How many Agents wait for the user, as the Dock's badge shows it.
    badge: usize,
    renderer: Renderer,
    glyphs: Glyphs,
    /// The theme drawn, as the settings say for the appearance.
    theme: Theme,
    settings: Settings,
    /// Set when the settings file has changed, to be read again.
    reload: Arc<AtomicBool>,
    /// The lines of the settings file not understood.
    problems: Vec<settings::Problem>,
    /// The settings screen, while it shows; and the light and dark themes
    /// chosen last, for it to come back to from the other alone.
    screen: Option<SettingsScreen>,
    remembered: (Theme, Theme),
    /// The settings file, opened in the text editor: in control mode, only
    /// told.
    opened: Option<PathBuf>,
    /// Whether the Core has told the Sidebar yet.
    told: bool,
    /// The card that asks before a Terminal closes, while it shows; and
    /// what the Core tells of the programs in Terminals to close.
    closing: Option<CloseCard>,
    confirmation: Option<confirm::Prompt>,
    notes: Option<notes::Panel>,
    /// The switcher, while it shows: ⌘P's card, to choose a Terminal by
    /// typing.
    switching: Option<Switcher>,
    /// The Terminal being named, while the card that names it shows.
    renaming: Option<Prompt>,
    /// The Terminals keys went to, for Navigate Back and Forward.
    trail: Trail<Spot>,
    /// The menu a right click showed last, in control mode, which shows
    /// none: for the tests to read and choose from.
    context: Option<Vec<MenuItem>>,
    // Keep the exact choices shown, even if an agent is installed while
    // this menu is open.
    provider_choices: Vec<crate::directory::Provider>,
    /// What the window was last called: after the Terminal with keys.
    titled: String,
    /// Whether Secure Keyboard Entry was asked for, and whether the keys
    /// are held for the App now: only while its window has them.
    secure: bool,
    secured: bool,
    /// The card that asks, once, whether to add Moonship's hook to Claude
    /// Code's settings, while it shows.
    hooking: Option<HookCard>,
    computers: Option<super::computers::Map>,
    explorer: explorer::Explorer,
    services: services::Services,
    project_actions: projects::ProjectActions,
    pages: pages::Pages,
    files: Option<Box<super::files::Files>>,
    editors: documents::Editors,
    recent_files: super::files::Recent,
    changes: Option<Changes>,
    workspaces: Option<Workspaces>,
    inbox: Option<Inbox>,
    chats: super::agent_inbox::chat::Chats,
    notebooks: Notebooks,
    foregrounds: pane::Foregrounds,
    app: App,
    control: bool,
    controls: Controls,
    /// Where to write the next frame drawn, for the control channel.
    capture: Option<PathBuf>,
    /// Text an input method is composing, and where its cursor is in it.
    marked: (String, usize),
    /// The control channel waits for what Copy copies.
    copy_wanted: bool,
    /// What the App measures of itself, with `--control` only.
    stats: Stats,
    /// A working Agent's arc: whether it turns, as it does unless the
    /// control channel stills it; the step it is stilled at then; when it
    /// started turning, from which its steps are counted; and when its next
    /// step is due, if a wake is on its way for it.
    turning: bool,
    stilled: u8,
    turned: Instant,
    next_step: Option<Instant>,
    /// The updates of the bundle the App runs from, if it is one that
    /// updates (ADR-0007).
    updater: Option<Updater>,
    /// In control mode, the bundle the App would have opened anew once an
    /// update was installed.
    relaunched: Option<std::path::PathBuf>,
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
        let looked_at = self.panes.get(self.focused).map(|pane| pane.id);
        let helper = self.bar.as_ref().and_then(Bar::popup).is_some();
        // Hit-test the screen the pointer actually entered. A resize can
        // be answered before the rest of this event has been handled.
        // Tracking areas can report a stationary pointer on every redraw.
        // Still report motion to programs, but never treat it as input
        // that should take control of the shared terminal.
        let claim_after = match &event {
            Event::Mouse(mouse) => matches!(mouse.kind, MouseKind::Down | MouseKind::Dragged),
            Event::Scroll(scroll) => scroll.dx != 0.0 || scroll.dy != 0.0,
            Event::Resized {
                width,
                height,
                scale,
            } => {
                self.size != (0, 0)
                    && (self.size != (*width, *height) || self.glyphs.scale != *scale)
            }
            _ => false,
        };
        let claim_before = match &event {
            Event::Key(key) => key.kind == Some(KeyKind::Down),
            Event::Focus(focused) => *focused && !self.key,
            Event::Text(_) | Event::Paste(_) | Event::Drop { .. } | Event::Command(_) => true,
            _ => false,
        };
        let navigating = self.navigating(&event);
        let wake = matches!(event, Event::Wake);
        // A prompt can arrive between the wake for the initial blank
        // screen and its frame. The stream coalesces those two wakes.
        let prompt = matches!(event, Event::Frame) && self.waiting_for_prompt();
        if claim_before && !navigating {
            self.claim_size();
        }
        let passive = matches!(&event, Event::Frame | Event::Scroll(_) | Event::Left | Event::Copy)
            || matches!(&event, Event::Mouse(m) if m.kind == MouseKind::Moved);
        let press = matches!(&event, Event::Mouse(m) if m.kind == MouseKind::Down);
        let release = matches!(&event, Event::Mouse(m) if m.kind == MouseKind::Up);
        #[cfg(target_os = "linux")]
        if press || matches!(event, Event::Focus(false) | Event::Visible(false) | Event::Close) {
            view.cancel_paste();
        }
        self.handle(view, event);
        if release {
            self.project_actions.pressed_launch = None;
        }
        if wake || prompt {
            self.settle_opening(view);
        }
        if wake {
            self.check_paste_target(view);
        }
        if !passive {
            if !press {
                self.return_to_document(view);
            }
            self.sync_document_tabs(view);
            if !press {
                self.remember_location(view);
            }
        }
        if let Some(bar) = &mut self.bar && self.chats.sync(view, &self.connection, bar, wake) {
            self.place();
            view.request_frame();
        }
        if claim_after && !navigating {
            self.claim_size();
        }
        let covered = self.tool_in_front() || self.files.is_some() || self.changes.is_some();
        if let Some(bar) = &mut self.bar {
            bar.browsers.sync(view, covered, self.glyphs.scale, bar.dragging());
        }
        if self.bar.as_ref().and_then(Bar::popup).is_some() != helper {
            let title = if helper { "Close Terminal" } else { "Hide Helper" };
            if let Err(reason) = view.retitle(Command::CloseTerminal as isize, title) {
                eprintln!("moonship: {reason}");
            }
        }
        // The find bar is the Pane's keys go to: it closes as they go to
        // another.
        let moved = self.panes.get(self.focused).map(|pane| pane.id) != looked_at;
        #[cfg(target_os = "linux")]
        self.check_pending_paste(view, moved);
        if moved {
            self.panes.iter_mut().filter(|pane| Some(pane.id) == looked_at).for_each(|pane| pane.close_finding(view));
        }
        self.count_waiting();
        self.clear_attended();
    }
}

impl Viewer {
    fn claim_size(&mut self) {
        for pane in &mut self.panes {
            pane.reclaim_size();
        }
    }

    fn open_agent_inbox(&mut self, view: View) {
        if self.bar.is_none() { return; }
        if let Some(inbox) = &mut self.inbox { inbox.reopen(); }
        else { self.inbox = Some(Inbox::new()); }
        self.pressed = None;
        let id = self.bar.as_ref().and_then(Bar::focus);
        if (!self.told || id.is_some()) && let Some(inbox) = &mut self.inbox {
            inbox.await_source(&self.connection, id);
        }
        self.sync_inbox(view);
        view.request_frame();
    }

    fn new_agent_tab(&mut self, view: View, id: u32) {
        self.open_agent_inbox(view);
        if let Some(folder) = self.bar.as_ref().and_then(|bar| bar.works_in(id))
            && let Some(inbox) = &mut self.inbox {
            inbox.set_source(&self.connection, id, folder);
            inbox.launch(view);
            inbox.started_elsewhere();
        }
    }

    fn hide_inbox(&mut self) {
        if let Some(inbox) = &mut self.inbox {
            inbox.visible = false;
            if !inbox.retain_drafts() {
                self.inbox = None;
            }
        }
    }

    fn inbox_input(&mut self, view: View, event: &Event) -> bool {
        let area = self.main_workspace();
        let Some(inbox) = self.inbox.as_mut().filter(|i| i.visible) else { return false };
        let mut handled = true;
        let response = match event {
            Event::Mouse(m) if m.kind == MouseKind::Down && !area.contains(m.x, m.y)
                && self.bar.as_ref().is_some_and(|bar| bar.owns(m.x) || bar.button_at(m.x,m.y).is_some()) => {
                handled = false;
                InboxOutcome::Close
            }
            Event::Scroll(s) if self.bar.as_ref().is_some_and(|b| b.owns(s.x)) => return false,
            Event::Command(n) if !matches!(Command::numbered(*n), Some(Command::AgentInbox | Command::Find | Command::SelectAll | Command::CloseTerminal)) => {
                handled = false;
                InboxOutcome::Close
            }
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Drop { .. }
            | Event::Marked { .. } | Event::Scroll(_) | Event::Copy | Event::Command(_) | Event::Left => {
                inbox.input(view, event, area, self.glyphs.scale, &self.theme)
            }
            _ => return false,
        };
        if matches!(event, Event::Copy) && std::mem::take(&mut self.copy_wanted) {
            reply_text(&view.pasteboard_text().unwrap_or_default());
        }
        if matches!(response, InboxOutcome::Start) {
            if let Some(bar)=&self.bar {
                inbox.submit(&self.connection,bar,&self.settings,&self.requests);
                view.request_frame();
            }
        } else if !matches!(response, InboxOutcome::Stay) {
            self.hide_inbox();
            native::set_pointer(Pointer::Arrow);
            if let InboxOutcome::Visit(connection, id) = response {
                self.visit_terminal(view, &connection, id);
            }
            view.request_frame();
        }
        handled
    }

    fn open_workspaces(&mut self, view: View, id: u32, browse: bool) {
        let Some(bar) = &self.bar else { return };
        let folder = bar.works_in(id).unwrap_or_default().to_owned();
        if let Some(w) = &mut self.workspaces
            && w.connection.same(&self.connection) && (w.starting() || !browse && w.id == id && w.folder == folder) {
            w.visible = true;
        } else {
            self.workspaces = Some(Workspaces::open(view, id, folder, self.connection.clone(), browse));
        }
        self.pressed = None;
        view.request_frame();
    }

    fn workspace_input(&mut self, view: View, event: &Event) -> bool {
        let Some(w) = &mut self.workspaces else { return false };
        let current = self.connection.same(&w.connection) && !self.connection.retired()
            && self.bar.as_ref().is_some_and(|bar| w.current(bar));
        let interactive = matches!(event, Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Drop { .. }
            | Event::Marked { .. } | Event::Scroll(_) | Event::Copy | Event::Command(_) | Event::Left);
        if !current || self.connection.disconnected() {
            let visible = w.visible;
            self.workspaces = None;
            view.request_frame();
            return visible && interactive;
        }
        let mut handled = false;
        let result = match event {
            Event::Wake => w.wake(view),
            _ if !w.visible => return false,
            Event::Command(n) if !matches!(Command::numbered(*n), Some(Command::Workspaces | Command::Find | Command::SelectAll | Command::CloseTerminal)) => WorkspaceOutcome::Close,
            _ if interactive => {
                handled = true;
                w.input(view, event, self.bar.as_ref().unwrap(), self.size, self.glyphs.scale, &self.theme)
            }
            _ => return false,
        };
        match result {
            WorkspaceOutcome::Stay => return handled,
            WorkspaceOutcome::Close if w.starting() => w.visible = false,
            WorkspaceOutcome::Close => self.workspaces = None,
            WorkspaceOutcome::Files(id) => {
                self.workspaces = None;
                self.open_file(view, id, None);
            }
            WorkspaceOutcome::Show(id) => {
                self.workspaces = None;
                self.look_at(view, id);
            }
            WorkspaceOutcome::Opened(id) => {
                self.workspaces = None;
                self.pages.close();
                self.park_editor();
                self.leave_document();
                if let Some(bar)=&mut self.bar {bar.projects.refresh();}
                let _ = self.requests.send((Request::Focus { id }, None));
            }
        }
        native::set_pointer(Pointer::Arrow);
        view.request_frame();
        handled
    }

    fn open_changes(&mut self, view: View, id: u32) {
        let Some(bar) = &self.bar else { return };
        let folder = bar.works_in(id).unwrap_or_default().to_owned();
        let branch = bar.projects.branch(id).map(str::to_owned);
        self.put_away_changes();
        if self.resume_review(view, &folder) {return;}
        let mut changes = Changes::open(view, id, folder, self.connection.clone());
        changes.follow_branch(view, branch.as_deref());
        self.notebooks.restore(&mut changes);
        self.changes = Some(changes);
        self.pressed = None;
        view.request_frame();
    }

    fn put_away_changes(&mut self) {
        if let Some(changes) = self.changes.take() {
            self.notebooks.store(changes);
        }
    }

    fn review_surface(&self) -> super::changes::Surface {
        let main = self.bar.as_ref().map(Bar::file_area).unwrap_or_else(|| self.main_workspace());
        super::changes::Surface { main, inspector: self.bar.as_ref().and_then(Bar::inspector) }
    }

    fn changes_input(&mut self, view: View, event: &Event) -> bool {
        if self.for_window(event) { return false; }
        let area = self.review_surface();
        let Some(changes) = &mut self.changes else { return false };
        let current = self.connection.same(&changes.connection) && !self.connection.retired()
            && self.bar.as_ref().is_some_and(|bar| {
                bar.ids().contains(&changes.id) && bar.works_in(changes.id).unwrap_or_default() == changes.folder
            });
        if (!current || self.connection.disconnected()) && !changes.writing() {
            self.put_away_changes();
            view.request_frame();
            return matches!(event, Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Drop { .. });
        }
        match event {
            // Quit, or an item of a row's menu: the window answers it, and
            // the review waits in its tab.
            Event::Command(n)
                if changes.can_switch()
                    && Command::numbered(*n).is_none_or(|c| {
                        c == Command::Quit || c != Command::Review && c.reach() != super::menus::Reach::Document
                    }) =>
            {
                self.set_aside();
                view.request_frame();
                return false;
            }
            Event::Wake => {
                changes.wake(view);
                if std::mem::take(&mut changes.changed) {
                    self.explorer.refresh_changes(view, &changes.connection, &changes.folder);
                }
                return false;
            }
            Event::Mouse(_) | Event::Key(_) | Event::Scroll(_) | Event::Drop { .. } | Event::Paste(_) | Event::Text(_)
                | Event::Copy | Event::Marked { .. } | Event::Command(_) | Event::Left => {}
            _ => return false,
        }
        match changes.input(view, event, area, self.glyphs.scale, &self.theme) {
            Outcome::Stay => {
                changes.follow_branch(view, self.bar.as_ref().and_then(|bar| bar.projects.branch(changes.id)))
            }
            Outcome::Close => {
                let closed = changes.tab;
                self.put_away_changes();
                self.document_closed(closed);
            }
            Outcome::File(path, line) => {
                let id = changes.id;
                // Keep the source review until the file has actually opened.
                // Cancelling a delayed read must not fall through to a shell.
                self.open_file(view, id, Some((path, line)));
            }
            Outcome::Draft(provider, text) => {
                let mut prompt = Prompt::provider(changes.id, provider, &changes.folder);
                prompt.review = Some(changes.origin());
                prompt.type_in(&text, false);
                let waker = view.waker();
                prompt.message.as_mut().unwrap().load(self.connection.clone(), move || waker.wake());
                self.set_aside();
                self.renaming = Some(prompt);
            }
        }
        if matches!(event, Event::Copy) && std::mem::take(&mut self.copy_wanted) {
            reply_text(&view.pasteboard_text().unwrap_or_default());
        }
        true
    }

    fn chat_input(&mut self, view: View, event: &Event) -> bool {
        if (self.pressed.is_some() && matches!(event, Event::Mouse(_))) || self.pages.visible() || self.inbox.as_ref().is_some_and(|i| i.visible)
            || self.has_dialog() && !self.for_terminal(event) {return false;}
        let Some(bar) = &self.bar else {return false};
        if bar.dragging() || self.pressed_tool.is_some() {return false;}
        if let Some(select) = self.chats.input(view, &self.connection, bar, event, self.glyphs.scale, &self.theme) {
            if let Some(id) = select { self.look_at(view, id); }
            return true;
        }
        false
    }

    fn handle(&mut self, view: View, event: Event) {
        let Some(event) = self.meant(event) else { return };
        if self.confirmation_input(view, &event) || self.notes_input(view, &event) {
            return;
        }
        if self.opening_input(view, &event) {
            return;
        }
        if self.changes.as_ref().is_some_and(Changes::writing)
            && (matches!(event, Event::Close) ||
                matches!(&event,Event::Command(n) if Command::numbered(*n)==Some(Command::Quit))) {
            return;
        }
        if self.file_menu_input(view,&event) || self.tree_search_input(view,&event) {return;}
        if self.services_input(view, &event) { return; }
        if self.document_input(view,&event) {return;}
        if self.page_input(view, &event) { return; }
        if self.navigation_input(view, &event) { return; }
        if self.explorer_input(view, &event) { return; }
        if self.file_input(view, &event)
            || self.inbox_input(view, &event)
            || self.workspace_input(view, &event)
            || self.changes_input(view, &event)
        {
            // Only a visible sidebar or tool can receive the same press
            // that dismissed a clean editor. Never replay it to a terminal,
            // a covered control or through a draft confirmation.
            let destination = matches!(&event, Event::Mouse(m) if m.kind == MouseKind::Down
                && self.bar.as_ref().is_some_and(|bar| bar.owns(m.x) || bar.button_at(m.x, m.y).is_some()));
            if !destination
                || self.has_dialog()
                || self.inbox.as_ref().is_some_and(|i| i.visible)
                || self.navigation_input(view, &event)
            {
                return;
            }
        }
        if !matches!(event, Event::Key(_)) && self.chat_input(view, &event) {
            return;
        }
        if self.project_input(view, &event) {
            return;
        }
        if let Some(map) = &mut self.computers {
            match &event {
                Event::Command(n)
                    if !matches!(
                        Command::numbered(*n),
                        Some(Command::SelectAll | Command::Find)
                    ) =>
                {
                    self.computers = None;
                    view.request_frame();
                    if matches!(Command::numbered(*n), Some(Command::Computers | Command::CloseTerminal)) {
                        return;
                    }
                }
                Event::Mouse(_)
                | Event::Key(_)
                | Event::Scroll(_)
                | Event::Drop { .. }
                | Event::Paste(_)
                | Event::Text(_)
                | Event::Copy
                | Event::Marked { .. }
                | Event::Command(_) => {
                    if !map.input(view, &event, self.size, self.glyphs.scale) {
                        self.computers = None;
                        view.request_frame();
                    }
                    return;
                }
                Event::Wake => map.refresh(view),
                _ => {}
            }
        }
        // A local dialog owns its pointer sequence even if the selected
        // terminal disconnects or a machine refresh changes the sidebar.
        if let Some(screen) = &mut self.screen {
            match &event {
                Event::Mouse(mouse) => {
                    let action = screen.mouse(mouse);
                    self.pointed = Some((mouse.x, mouse.y));
                    self.point(mouse.x, mouse.y);
                    match action {
                        SettingAction::None => {}
                        SettingAction::Redraw => view.request_frame(),
                        SettingAction::Reflow => {
                            self.lay_out_settings();
                            view.request_frame();
                        }
                        SettingAction::Dismiss => self.toggle_settings(view),
                        SettingAction::Use(control) => {
                            self.lay_out_settings();
                            self.use_setting(view, control);
                            view.request_frame();
                        }
                    }
                    return;
                }
                Event::Scroll(s) => {
                    screen.scroll(s.dy,s.precise);
                    view.request_frame();
                    return;
                }
                Event::Left | Event::Focus(false) if screen.unpoint(matches!(event, Event::Focus(false))) => {
                    view.request_frame();
                }
                _ => {}
            }
        }
        if self.connection.disconnected() {
            if self.bar.as_mut().is_some_and(Bar::cancel_drag) {
                self.pressed = None;
                view.request_frame();
            }
            if matches!(event, Event::Wake) && !matches!(self.pressed, Some(Pressed::Button(Button::Computers))) {
                self.pressed = None;
            }
        }
        if self.machine_input(view,&event) { return; }
        if self.connection.remote() && matches!(event, Event::Browser { .. }) { return; }
        if self.connection.stale() {
            // A lost connection must not trap an open preview or block stopping a port.
            if self
                .switching
                .as_ref()
                .is_some_and(|s| s.has_servers() || s.has_ports())
            {
                match &event {
                    Event::Key(k) => return self.switch_key(view, k),
                    Event::Mouse(m) => return self.switch_mouse(view, m),
                    _ => {}
                }
            }
            match &event {
                Event::Command(n) if !matches!(Command::numbered(*n), Some(Command::AgentInbox | Command::Computers | Command::Quit | Command::ToggleSidebar | Command::Settings | Command::ForwardedPorts | Command::Direct | Command::PairPhone)) => return,
                _ if self.screen.is_some() => {},
                Event::Text(_) | Event::Paste(_) | Event::Key(_) | Event::Marked { .. } | Event::Drop { .. } => return,
                Event::Scroll(s) if !self.bar.as_ref().is_some_and(|b|b.owns(s.x)) => return,
                Event::Mouse(m) if self.bar.as_ref().and_then(|bar| bar.button_at(m.x, m.y)) != Some(Button::Computers) => return,
                Event::Wake => view.request_frame(),
                _ => {}
            }
        }
        match event {
            Event::Wake => {
                self.woken(view);
                if self.told
                    && let Some(bar) = &mut self.bar
                    && bar.sync_projects(&self.connection, view)
                {
                    if let Some(changes) = &mut self.changes {
                        changes.follow_branch(view, bar.projects.branch(changes.id));
                    }
                    // Update PTY geometry when the project layout changes.
                    self.place();
                }
                self.settle_startup(view);
                if self.pages.visible() {
                    self.refresh_page(view);
                }
                self.sync_explorer(view);
            }
            Event::Browser { id, action: 10 } => {
                if let Some(bar) = &self.bar
                    && bar.browsers.active != Some(id)
                    && let Some(key) = bar.browsers.key(id)
                {
                    self.select(view, key, false);
                }
            }
            Event::Browser { id, action: 11 } => {
                if let Some(bar) = &mut self.bar {
                    bar.register_browser(id);
                    let [r, g, b] = self.theme.chrome.window;
                    let _ = view.browser(&format!("color {r} {g} {b}"));
                    bar.sync_browser_agents(view);
                }
            }
            Event::Browser { id, action: 12 } => {
                if let Some(bar) = &mut self.bar
                    && let Ok(title) = view.browser(&format!("title {id}"))
                {
                    bar.browsers.set_title(id, &title);
                    view.request_frame();
                }
            }
            Event::Browser { id, action: 13 } => {
                if let Some(bar) = &self.bar {
                    let terminal = bar.browsers.host(id);
                    self.look_at(view, terminal);
                }
            }
            Event::Browser { id, action: 14 } => {
                if let Some(bar) = &mut self.bar
                    && let Some(key) = bar.browsers.key(id)
                {
                    bar.detach_browser(id);
                    self.look_at(view, key);
                }
            }
            Event::Browser { id, action: direction @ 15..=18 } => {
                if let Some(bar) = &self.bar
                    && bar.browsers.active == Some(id)
                {
                    let side = [Side::Left, Side::Right, Side::Up, Side::Down][(direction - 15) as usize];
                    let next = bar.pane_in(side).unwrap_or_else(|| bar.browsers.host(id));
                    self.look_at(view, next);
                }
            }
            Event::Browser { id, action: 19 } => {
                if let Some(bar) = &self.bar && let Some(key) = bar.browsers.key(id) {
                    // Showing a split from an agent must not leave the parent
                    // window key with no Terminal selected.
                    let target = if bar.browsers.needs_browser_focus(id) { key } else { bar.browsers.host(id) };
                    self.look_at(view, target);
                }
            }
            Event::Browser { id, action: 20 } => {
                if self.bar.as_ref().is_some_and(|bar| bar.ids().contains(&id)) {
                    self.look_at(view, id);
                }
            }
            Event::Browser { id, action: 21 } => {
                if let Some(bar) = &mut self.bar && let Ok(activity) = view.browser(&format!("activity {id}")) {
                    bar.browsers.set_activity(id, activity);
                    view.request_frame();
                }
            }
            Event::Browser { id, action: 22 } => {
                if self.bar.as_ref().is_some_and(|bar| bar.browsers.active == Some(id)) {
                    let _ = view.browser(&format!("focus {id}"));
                }
            }
            Event::Browser { id, action } => {
                if let Some(bar) = &mut self.bar {
                    let was_active = bar.browsers.active == Some(id);
                    bar.browsers.action(id, action);
                    if was_active
                        && matches!(action, 4..=9)
                        && let Some(key) = bar.browsers.key(id)
                    {
                        self.select(view, key, false);
                    } else {
                        bar.lay_out(self.size, self.glyphs.scale);
                        self.show(view);
                    }
                    view.request_frame();
                }
            }
            Event::Appearance => self.apply(view, self.settings.clone()),
            // Off the window, the pointer shows no card's or row's buttons,
            // and no link.
            Event::Left => {
                self.pointed = None;
                if let Some(bar) = &mut self.bar
                    && bar.point_at(None)
                {
                    view.tool_tip(None);
                    view.request_frame();
                }
                if self.link.take().is_some() {
                    for pane in &mut self.panes {
                        pane.link = None;
                    }
                    view.request_frame();
                }
            }
            Event::Open(path) => self.open_folder(view, &path),
            Event::FullScreen(full) => {
                if self.bar.as_mut().is_some_and(|bar| bar.set_full_screen(full)) {
                    self.place();
                    view.request_frame();
                }
            }
            Event::Command(number) if number >= ROW_TAG => {
                let (id, action) = (((number - ROW_TAG) >> 16) as u32, (number - ROW_TAG) & 0xffff);
                self.row_command(view, id, action);
            }
            Event::Command(number) => match Command::numbered(number) {
                // Asked already.
                Some(Command::CloseTerminal) if self.closing.is_some() => {}
                // One card at a time: the settings screen opens in place
                // of the switcher or the card that names a Terminal.
                Some(Command::Settings) => {
                    self.put_away_closing(view);
                    self.put_away_hook(view);
                    self.switching = None;
                    self.renaming = None;
                    self.toggle_settings(view);
                }
                // While a card is typed in, Select All is the card's, as in
                // any text field, and selects nothing of the Terminal
                // behind it: a field of the settings screen and the card
                // that names a Terminal select what they say again; the
                // switcher, which has no selection, does nothing.
                Some(Command::SelectAll) if let Some(screen) = self.screen.as_mut().filter(|screen| screen.typing().is_some()) => {
                    screen.select_all();
                    view.request_frame();
                }
                Some(Command::SelectAll) if let Some(renaming) = &mut self.renaming => {
                    renaming.select_all();
                    view.request_frame();
                }
                Some(Command::SelectAll) if self.switching.is_some() => {}
                Some(command) => {
                    // Every other command puts the cards away: the one
                    // that asks, and the one the user opened.
                    self.put_away_closing(view);
                    let asked = self.hooking.is_some();
                    self.put_away_hook(view);
                    let palette = self.switching.as_ref().is_some_and(|s| s.commands);
                    let switching = self.switching.take().is_some();
                    let in_front = asked | switching | self.renaming.take().is_some() | self.screen.is_some();
                    if self.screen.is_some() {
                        self.toggle_settings(view);
                    }
                    if in_front {
                        view.request_frame();
                    }
                    match command {
                        // Close Terminal closes what is in front, as ⌘W
                        // closes a Settings window and not the window
                        // behind it: with a card there, that was the card.
                        Command::CloseTerminal if in_front => {}
                        Command::CloseTerminal => {
                            if let Some(id) = self.bar.as_ref().and_then(|bar| bar.browsers.active) {
                                let _ = view.browser(&format!("close-tab {id}"));
                            } else if let Some(popup) = self.bar.as_ref().and_then(Bar::popup) {
                                self.dismiss(view, popup.id);
                            } else if let Some(id) = self.bar.as_ref().and_then(Bar::focus) {
                                self.ask_to_close(id);
                            }
                        }
                        Command::CheckForUpdates | Command::WhatsNew => self.show_notes(view, command == Command::CheckForUpdates),
                        Command::Quit => self.quit(view),
                        Command::NewTerminal => self.open_from_selection(view, projects::Shortcut::Tab),
                        Command::NewHelper => self.open_from_selection(view, projects::Shortcut::Helper),
                        Command::RenameTerminal => {
                            if let Some(id) = self.bar.as_ref().and_then(Bar::focus) {
                                self.start_rename(view, id);
                            }
                        }
                        Command::ToggleSidebar => self.toggle_sidebar(view),
                        Command::Bots => self.show_page(view, sidebar::Tool::Bots),
                        Command::Tasks => self.show_page(view, sidebar::Tool::Tasks),
                        Command::Board => self.show_page(view, sidebar::Tool::Board),
                        Command::Projects | Command::TerminalList => {
                            if let Some(bar) = &mut self.bar {
                                bar.projects.list_terminals = command == Command::TerminalList;
                                if !bar.projects.list_terminals {
                                    bar.projects.refresh();
                                }
                                if bar.hidden() {
                                    self.toggle_sidebar(view);
                                }
                                self.update_groups(view);
                                self.place();
                                view.request_frame();
                                view.waker().wake();
                            }
                        }
                        Command::ToggleInspector => {
                            if let Some(bar) = &mut self.bar {
                                bar.inspector_hidden = !bar.inspector_hidden;
                                if !self.control {
                                    native::remember(INSPECTOR_HIDDEN, bar.inspector_hidden);
                                }
                                self.place();
                                view.request_frame();
                            }
                        }
                        Command::Direct | Command::PairPhone => {
                            #[cfg(target_os = "macos")]
                            if !(if command == Command::PairPhone { desktop::direct::pair() } else { desktop::direct::show() }) {
                                self.computers = Some(super::computers::Map::manage(view, self.connection.name()));
                                view.request_frame();
                            }
                        }
                        Command::OpenFile => {
                            if let Some(id) = self.bar.as_ref().and_then(Bar::focus) {
                                self.open_file(view, id, None);
                            }
                        }
                        Command::Workspaces | Command::OpenFolder => {
                            let id = self.bar.as_ref().and_then(Bar::focus);
                            self.open_workspaces(view, id.unwrap_or(0), id.is_none() || command == Command::OpenFolder);
                        }
                        Command::Review => {
                            if let Some(id) = self.bar.as_ref().and_then(Bar::focus) {
                                self.open_changes(view, id);
                            }
                        }
                        Command::DevelopmentServers => self.show_servers(view),
                        Command::ForwardedPorts => {
                            self.forwards.retain_live();
                            self.switching = Some(Switcher::ports(self.forwards.list()));
                            self.pressed = None;
                            view.request_frame();
                        }
                        Command::Computers => {
                            self.computers = Some(super::computers::Map::manage(view, self.connection.name()));
                            self.pressed = None;
                            view.request_frame();
                        }
                        Command::Commands => {
                            if palette {
                                self.switch_to(view,None);
                            } else if self.bar.is_some() {
                                self.switching=Some(Switcher::commands());
                            }
                            view.request_frame();
                        }
                        Command::GoToTerminal => {
                            if switching && !palette {
                                self.switch_to(view,None);
                            } else if let Some(next)=self.terminal_switcher() {
                                self.switching=Some(next);
                            }
                            view.request_frame();
                        }
                        Command::AgentInbox => self.open_agent_inbox(view),
                        Command::NewTask => {
                            if let Some(id)=self.bar.as_ref().and_then(Bar::focus){ self.open_task(view,id); }
                        }
                        Command::AgentTab => {
                            if let Some(id) = self.bar.as_ref().and_then(Bar::focus) { self.new_agent_tab(view, id); }
                        }
                        Command::ShowWaitingAgent => self.show_waiting(view),
                        Command::NewPaneRight => self.open_from_selection(view, projects::Shortcut::Split(1)),
                        Command::NewPaneBelow => self.open_from_selection(view, projects::Shortcut::Split(3)),
                        Command::NextTerminal => self.step_terminal(view, 1),
                        Command::PreviousTerminal => self.step_terminal(view, -1),
                        Command::Terminal1 => self.show_terminal(view, Some(0)),
                        Command::Terminal2 => self.show_terminal(view, Some(1)),
                        Command::Terminal3 => self.show_terminal(view, Some(2)),
                        Command::Terminal4 => self.show_terminal(view, Some(3)),
                        Command::Terminal5 => self.show_terminal(view, Some(4)),
                        Command::Terminal6 => self.show_terminal(view, Some(5)),
                        Command::Terminal7 => self.show_terminal(view, Some(6)),
                        Command::Terminal8 => self.show_terminal(view, Some(7)),
                        Command::LastTerminal => self.show_terminal(view, None),
                        Command::DividerLeft => self.nudge(view, Side::Left),
                        Command::DividerRight => self.nudge(view, Side::Right),
                        Command::DividerUp => self.nudge(view, Side::Up),
                        Command::DividerDown => self.nudge(view, Side::Down),
                        Command::BalanceSplit => {
                            if let Some(bar) = &mut self.bar && let Some(id) = bar.browser_target()
                                && let Some(slot) = bar.browsers.slots.iter().find(|s| s.id == id && !s.zoom).copied()
                            {
                                bar.browsers.resize(slot, None);
                                self.place();
                                view.request_frame();
                            } else if let Some(bar) = &self.bar
                                && let Some(id) = bar.focus()
                                && bar.split_ids().len() > 1
                            {
                                let _ = self.requests.send((Request::Balance { id }, None));
                            }
                        }
                        Command::NavigateBack => self.navigate(view, -1),
                        Command::NavigateForward => self.navigate(view, 1),
                        Command::NextPane => self.step_pane(view, 1),
                        Command::PreviousPane => self.step_pane(view, -1),
                        Command::PaneLeft => self.focus_pane(view, Side::Left),
                        Command::PaneRight => self.focus_pane(view, Side::Right),
                        Command::PaneUp => self.focus_pane(view, Side::Up),
                        Command::PaneDown => self.focus_pane(view, Side::Down),
                        Command::ZoomPane => self.zoom_pane(view),
                        Command::Browser | Command::FocusBrowser | Command::BrowserTab | Command::MarkupBrowser
                        | Command::ReopenBrowser | Command::RestoreBrowser => {
                            if !self.connection.remote() && let (Some(id), Some(action)) = (self.bar.as_ref().and_then(Bar::browser_target), command.browser_action()) {
                                let _ = view.browser(&format!("{action} {id}"));
                            }
                        }
                        Command::Help => self.open(HELP),
                        Command::SetUpAgents => self.ask_about_agents(view),
                        Command::SecureKeyboardEntry => self.toggle_secure_keyboard(view),
                        Command::CopyMode => {
                            if let Some(pane) = self.panes.get_mut(self.focused) {
                                pane.enter_copy(view);
                            }
                        }
                        Command::Find => {
                            if let Some(pane) = self.panes.get_mut(self.focused) {
                                pane.open_finding(view);
                            }
                        }
                        Command::UseSelectionForFind => {
                            if let Some(pane) = self.panes.get_mut(self.focused) {
                                pane.find_selected(view);
                            }
                        }
                        Command::FindNext | Command::FindPrevious => {
                            if let Some(pane) = self.panes.get_mut(self.focused) {
                                match pane.finding() {
                                    Some(_) => pane.find_further(command == Command::FindNext),
                                    None => pane.open_finding(view),
                                }
                            }
                        }
                        Command::SelectAll => {
                            if let Some(pane) = self.panes.get_mut(self.focused) {
                                pane.select_all(view);
                            }
                        }
                        Command::ClearScrollback => {
                            if let Some(pane) = self.panes.get_mut(self.focused) {
                                pane.leave_copy(view);
                                pane.leave_history(view);
                                let _ = self.requests.send((Request::Clear { id: pane.id }, None));
                            }
                        }
                        Command::ScrollToTop | Command::PageUp | Command::PageDown | Command::ScrollToBottom => {
                            let pages = match command {
                                Command::ScrollToTop => i64::MAX,
                                Command::PageUp => 1,
                                Command::PageDown => -1,
                                _ => i64::MIN,
                            };
                            if let Some(pane) = self.panes.get_mut(self.focused) {
                                pane.page(view, pages);
                            }
                        }
                        Command::Bigger => self.zoom(view, 1.0),
                        Command::Smaller => self.zoom(view, -1.0),
                        Command::ActualSize => self.zoom(view, 0.0),
                        Command::Settings => {}
                    }
                }
                None => {}
            },
            Event::Frame => self.draw(view),
            Event::Resized { width, height, scale } => self.resized(view, width, height, scale),
            Event::Key(key) => {
                if key.kind == Some(KeyKind::Down) && key.code == ESCAPE && self.bar.as_mut().is_some_and(Bar::cancel_drag) {
                    self.pressed = None;
                    view.request_frame();
                    return;
                }
                // A key held shows a link under the pointer, and no card's
                // or row's buttons: the pointer did not move.
                if key.kind == Some(KeyKind::Modifiers)
                    && let Some((x, y)) = self.pointed
                {
                    self.hover(view, x, y, key.modifiers);
                }
                // The card that asks about Claude Code's hook, or about the
                // agents, takes every key: escape puts it away, and return
                // presses its first button; but return does not add the hook
                // alone, as that card comes unasked.
                if let Some(card) = &self.hooking {
                    let pressed = if matches!(key.code, RETURN | ENTER) { card.on_return() } else { None };
                    if key.kind == Some(KeyKind::Down) {
                        match pressed {
                            Some(HookControl::Add) => self.add_hook(view),
                            Some(_) => self.put_away_hook(view),
                            None if key.code == ESCAPE => self.put_away_hook(view),
                            None => {}
                        }
                    }
                    return;
                }
                // The card that asks before closing takes every key: return
                // closes, escape does not.
                if self.closing.is_some() {
                    if key.kind == Some(KeyKind::Down) {
                        match key.code {
                            RETURN | ENTER => self.close_asked(view),
                            ESCAPE => self.put_away_closing(view),
                            _ => {}
                        }
                    }
                    return;
                }
                // The settings screen takes every key: escape puts it away,
                // unless a field of it is being typed in.
                if self.screen.is_some() {
                    self.settings_key(view, &key);
                    return;
                }
                if key.kind == Some(KeyKind::Down) && self.shortcut(view, &key) {
                    return;
                }
                if self.chat_input(view, &Event::Key(key.clone())) {return;}
                // The switcher takes every other key.
                if self.switching.is_some() {
                    self.switch_key(view, &key);
                    return;
                }
                // So does the card that names a Terminal.
                if self.renaming.is_some() {
                    self.rename_key(view, &key);
                    return;
                }
                if let Some(pane) = self.panes.get_mut(self.focused).filter(|pane| pane.copying()) {
                    pane.copy_key(view, key);
                    return;
                }
                // The find bar takes every other key: none goes to the
                // program.
                if self.panes.get(self.focused).is_some_and(|pane| pane.finding().is_some()) {
                    self.find_key(view, &key);
                    return;
                }
                // A modifier key goes to the input method while it composes.
                if key.kind == Some(KeyKind::Modifiers) && !self.marked.0.is_empty() {
                    return;
                }
                let Some(pane) = self.panes.get_mut(self.focused) else { return };
                if pane.key(key) {
                    pane.leave_history(view);
                    if self.control {
                        self.stats.typed = Some(Instant::now());
                    }
                }
            }
            // Nothing typed or pasted goes past a card that asks, or past
            // the settings screen: there it goes in the field being typed
            // in, if one is.
            Event::Text(_) | Event::Paste(_) if self.closing.is_some() || self.hooking.is_some() => {}
            Event::Text(text) | Event::Paste(text) if let Some(screen) = &mut self.screen => {
                if screen.filter_choices(&text) || screen.type_in(&text) {
                    self.lay_out_settings();
                    view.request_frame();
                }
            }
            // Nor past the switcher: it takes the first line.
            Event::Text(text) | Event::Paste(text) if let Some(switcher) = &mut self.switching => {
                let line = text.lines().next().unwrap_or_default();
                let text = switcher.text.clone() + &line.chars().filter(|c| !c.is_control()).collect::<String>();
                switcher.set_text(text);
                view.request_frame();
            }
            // Nor past the card that names a Terminal: it takes one line.
            Event::Text(text) if let Some(renaming) = &mut self.renaming => {
                renaming.type_in(&text, false);
                view.request_frame();
            }
            Event::Paste(text) if let Some(renaming) = &mut self.renaming => {
                renaming.type_in(&text, true);
                view.request_frame();
            }
            Event::Text(text) | Event::Paste(text) if let Some(pane) = self.panes.get_mut(self.focused).filter(|pane| pane.copying()) => {
                pane.copy_typed(view, text);
            }
            // Nor past the find bar: it takes the first line.
            Event::Text(text) | Event::Paste(text) if let Some(pane) = self.panes.get_mut(self.focused) && let Some(finding) = pane.finding() => {
                let line = text.lines().next().unwrap_or_default();
                let text = finding.text.clone() + &line.chars().filter(|c| !c.is_control()).collect::<String>();
                pane.find_text(view, text);
            }
            Event::Text(text) => self.type_in(view, text.into_bytes()),
            Event::Marked { text, selected } if let Some(prompt) = &mut self.renaming
                && prompt.message.is_some() => {
                prompt.draft.field.composing = text;
                prompt.draft.field.composing_cursor = selected;
                view.request_frame();
            }
            Event::Marked { text, selected } => {
                self.marked = (text, selected);
                view.request_frame();
            }
            Event::Close => self.quit(view),
            Event::Mouse(mouse) if self.switching.is_some() => self.switch_mouse(view, &mouse),
            // A click away from the card that names a Terminal puts it away,
            // the name as it was, as a click away from the switcher does.
            Event::Mouse(mouse) if let Some(prompt) = self.renaming.as_mut()
                && let Some(message) = prompt.message.as_mut() => {
                if message.waiting.is_some() { return; }
                let card = composer::Card::new(self.size, self.glyphs.scale, message);
                if !message.picking() && prompt.draft.mouse(&mouse, card.field, self.glyphs.scale) {
                    view.request_frame();
                    return;
                }
                let hit = card.hit(mouse.x, mouse.y);
                if mouse.kind == MouseKind::Moved {
                    native::set_pointer(if hit.is_some() { Pointer::Link } else if !message.picking() && card.field.contains(mouse.x, mouse.y) { Pointer::Text } else { Pointer::Arrow });
                }
                if message.point(hit) { view.request_frame(); }
                if mouse.kind == MouseKind::Down && mouse.button == 0 && let Some(action) = hit {
                    match action {
                        Compose::Send => self.send_message(),
                        Compose::Close => self.renaming = None,
                        Compose::Retry => {
                            let waker = view.waker();
                            message.load(self.connection.clone(), move || waker.wake());
                        }
                        a => message.act(a),
                    }
                    view.request_frame();
                }
            }
            Event::Mouse(mouse) if let Some(card) = self.rename_card() => {
                if mouse.kind == MouseKind::Moved {
                    native::set_pointer(if card.field().contains(mouse.x, mouse.y) { Pointer::Text } else { Pointer::Arrow });
                } else if mouse.kind == MouseKind::Down && !card.inside(mouse.x, mouse.y) {
                    self.renaming = None;
                    view.request_frame();
                } else if let Some(renaming) = &mut self.renaming
                    && renaming.edit(|name| name.mouse(&mut self.glyphs, card.text(), card.field(), &mouse))
                {
                    view.request_frame();
                }
            }
            // A right click, or Control-click on macOS, shows a menu where no
            // program takes the mouse.
            Event::Mouse(mouse)
                if mouse.kind == MouseKind::Down
                    && (mouse.button == 1 || cfg!(target_os = "macos") && mouse.button == 0 && mouse.modifiers & modifiers::CONTROL != 0)
                    && let Some(items) = self.context_menu(view, mouse.x, mouse.y, mouse.modifiers) =>
            {
                match self.control {
                    true => self.context = Some(items),
                    false => view.pop_up_menu(items),
                }
            }
            Event::Mouse(mouse) => {
                // A press puts away the menu a right click showed.
                if mouse.kind == MouseKind::Down {
                    self.context = None;
                }
                // A Helper's delegation link can only select its own live child.
                // Never give an arbitrary terminal link to the system.
                if mouse.kind == MouseKind::Down && mouse.button == 0
                    && let Some(Pressed::Pane(i)) = self.target(mouse.x, mouse.y)
                    && let Some(pane) = self.panes.get(i)
                    && let Some(bar) = &self.bar
                    && bar.conversation(pane.id)
                    && let Some((_, uri)) = pane.link_at(mouse.x, mouse.y)
                    && let Some(child) = uri.strip_prefix("moonship-helper:").and_then(|s| s.parse::<u32>().ok())
                    && bar.parent(child) == Some(pane.id) && bar.conversation(child)
                {
                    self.look_at(view, child);
                    return;
                }
                // A ⌘-click on a link opens it, and goes nowhere else; nor does
                // its release, as nothing was pressed.
                if mouse.kind == MouseKind::Down
                    && mouse.button == 0
                    && mouse.modifiers & LINK_MODIFIERS != 0
                    && let Some(Pressed::Pane(i)) = self.target(mouse.x, mouse.y)
                    && let Some((_, uri)) = self.panes.get(i).and_then(|pane| pane.link_at(mouse.x, mouse.y))
                {
                    if mouse.modifiers & modifiers::SHIFT == 0 && self.preview_link(view, &uri) {
                        return;
                    }
                    if mouse.modifiers & modifiers::SHIFT == 0
                        && !self.connection.remote() && desktop::browser::available()
                        && uri
                            .split_once(':')
                            .is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
                    {
                        // Never send a failed in-app navigation to the
                        // user's personal browser without their request.
                        if let Err(reason) = view.browser(&format!("open {} {uri}", self.panes[i].id)) {
                            eprintln!("moonship: {reason}");
                        }
                    } else {
                        self.open(&uri);
                    }
                    return;
                }
                if matches!(mouse.kind, MouseKind::Moved | MouseKind::Dragged) {
                    // A move comes with no button held: a press whose
                    // release AppKit kept, as after a drag of the window, is
                    // over.
                    if mouse.kind == MouseKind::Moved {
                        if self.bar.as_mut().is_some_and(Bar::cancel_drag) {
                            view.request_frame();
                        }
                        self.pressed = None;
                    }
                    self.point_bar(view, mouse.x, mouse.y);
                    self.hover(view, mouse.x, mouse.y, mouse.modifiers);
                }
                let target = match mouse.kind {
                    MouseKind::Down => {
                        self.pressed = self.target(mouse.x, mouse.y);
                        self.pressed
                    }
                    MouseKind::Dragged | MouseKind::Up => self.pressed,
                    MouseKind::Moved => self.target(mouse.x, mouse.y),
                };
                if mouse.kind == MouseKind::Up {
                    self.pressed = None;
                }
                // A neutral press makes the parent key, but has no pane
                // action of its own. Give its visible Terminal the keyboard.
                if mouse.kind == MouseKind::Down
                    && matches!(target, None | Some(Pressed::BrowserDivider(_) | Pressed::Divider(_) | Pressed::Chrome | Pressed::Edge { .. } | Pressed::Row { id: None, .. }))
                    && let Some(bar) = &self.bar
                    && let Some(id) = bar.browsers.active
                    && !bar.browsers.needs_browser_focus(id)
                {
                    self.look_at(view, bar.browsers.host(id));
                }
                self.point(mouse.x, mouse.y);
                match target {
                    // A row is looked at when it is let go of where it was
                    // pressed: pressed and dragged, it is moved.
                    Some(Pressed::Row { id, at, dragged, by_row }) => match mouse.kind {
                        MouseKind::Dragged if !dragged && (mouse.x - at.0).hypot(mouse.y - at.1) >= DRAG * self.glyphs.scale => {
                            self.pressed = Some(Pressed::Row { id, at, dragged: true, by_row });
                            if let (Some(id), Some(bar)) = (id, &mut self.bar) {
                                bar.start_drag(id, at, (mouse.x, mouse.y), by_row);
                                view.request_frame();
                            }
                        }
                        MouseKind::Dragged if dragged => {
                            if let Some(bar) = &mut self.bar {
                                bar.drag_to((mouse.x, mouse.y));
                                view.request_frame();
                            }
                        }
                        MouseKind::Up if dragged => {
                            if let Some(bar) = &mut self.bar {
                                bar.drag_to((mouse.x, mouse.y));
                                let (requests, selection) = bar.end_drag();
                                for request in requests {
                                    let _ = self.requests.send((request, None));
                                }
                                if let Some(id) = selection {
                                    self.look_at(view, id);
                                }
                            }
                            view.request_frame();
                        }
                        MouseKind::Up => {
                            if let Some(id) = id {
                                let workspace = by_row && self.bar.as_ref().is_some_and(|b| b.workspace_row_at(at.0, at.1));
                                self.look_at(view, id);
                                if workspace {
                                    self.restore_workspace(view, id);
                                }
                            }
                        }
                        _ => {}
                    },
                    Some(Pressed::Entry(id)) => {
                        if mouse.kind == MouseKind::Up
                            && mouse.button == 0
                            && mouse.clicks == 1
                            && self
                                .bar
                                .as_ref()
                                .and_then(|bar| bar.entry_at(mouse.x, mouse.y))
                                == Some(id)
                        {
                            self.look_at(view, id);
                        }
                    }
                    Some(Pressed::Chrome) => {
                        if mouse.kind == MouseKind::Down {
                            self.move_window(view, mouse.clicks);
                        }
                    }
                    // With the left button alone: a right click on × is no
                    // way to close a Terminal. The second click of a double
                    // click uses no card's or row's button: where the
                    // first's was, another Terminal's may be now.
                    Some(Pressed::Button(button)) => {
                        let again = mouse.clicks > 1;
                        if mouse.kind == MouseKind::Up && mouse.button == 0 && !again && self.bar.as_ref().and_then(|bar| bar.button_at(mouse.x, mouse.y)) == Some(button) {
                            // Until the pointer moves, what slides under it
                            // shows no buttons.
                            self.forget_pointer(view);
                            match button {
                                Button::Tool(tool) => self.handle(view, Event::Command(tool.command() as isize)),
                                Button::Terminals => self.handle(view, Event::Command(Command::GoToTerminal as isize)),
                                Button::NewTerminal => self.launch_tab(view),
                                Button::Computers => self.handle(view, Event::Command(Command::Computers as isize)),
                                Button::Commands => self.handle(view, Event::Command(Command::Commands as isize)),
                                Button::Unread => {
                                    if let Some(bar) = &self.bar {
                                        let rows = bar
                                            .attention()
                                            .into_iter()
                                            .map(|id| {
                                                super::switcher::Jump::new(
                                                    &self.connection,
                                                    bar,
                                                    id,
                                                )
                                            })
                                            .collect();
                                        self.switching = Some(Switcher::unread(rows));
                                        view.request_frame();
                                    }
                                }
                                Button::Workspaces(id) => {
                                    if self.bar.as_ref().and_then(Bar::focus) != Some(id) { self.look_at(view, id); }
                                    self.open_workspaces(view, id, false);
                                }
                                Button::Review(id) => {
                                    if self.bar.as_ref().and_then(Bar::focus) != Some(id) { self.look_at(view, id); }
                                    self.open_changes(view, id);
                                }
                                Button::Browser(id) => {
                                    self.look_at(view, id);
                                    let _ = view.browser(&format!("toggle {id}"));
                                }
                                Button::NewHelper(id) => self.new_helper(view, id, None),
                                Button::Agents(id) => self.open_task(view, id),
                                Button::Mode(id) | Button::Send(id) | Button::Stop(id) => {
                                    let byte = match button {
                                        Button::Send(_) => b'\r',
                                        Button::Stop(_) => 3,
                                        _ => b'\t',
                                    };
                                    if let Some(pane) = self.panes.iter_mut().find(|p| p.id == id) {
                                        pane.send(vec![byte]);
                                    }
                                }
                                Button::Hide(id) => self.dismiss(view, id),
                                Button::Detach(id) => self.detach_helper(id),
                                Button::Peek(id) => {
                                    if self.bar.as_ref().and_then(Bar::focus) == Some(id) {
                                        self.dismiss(view, id);
                                    } else {
                                        self.look_at(view, id);
                                    }
                                }
                                Button::More(id, _) => {
                                    self.switching = Some(Switcher::helpers(id));
                                    view.request_frame();
                                }
                                Button::Fold(id) => {
                                    if self.bar.as_mut().is_some_and(|bar| bar.fold(id)) {
                                        self.look_at(view, id);
                                    }
                                    view.request_frame();
                                }
                                Button::Right(id) => self.open_beside(view, id, 1),
                                Button::Below(id) => self.open_beside(view, id, 3),
                                Button::Close(id) | Button::RowClose(id) => self.row_command(view, id, ROW_CLOSE),
                                Button::Update => self.open_version(view),
                            }
                        }
                    }
                    Some(Pressed::Setting(_)) => {} // Handled by the local settings card.
                    Some(Pressed::Dismiss(id)) => {
                        if mouse.kind == MouseKind::Up && mouse.button == 0
                            && matches!(self.target(mouse.x, mouse.y), Some(Pressed::Dismiss(now)) if now == id)
                        {
                            self.dismiss(view, id);
                        }
                    }
                    Some(Pressed::Backdrop) => {
                        if mouse.kind == MouseKind::Up {
                            if self.hooking.is_some() {
                                self.put_away_hook(view);
                            } else if self.closing.is_some() {
                                self.put_away_closing(view);
                            }
                        }
                    }
                    Some(Pressed::Closing(None) | Pressed::Hook(None)) => {}
                    Some(Pressed::Hook(Some(control))) => {
                        if mouse.kind == MouseKind::Up && self.hooking.as_ref().and_then(|card| card.control_at(mouse.x, mouse.y)) == Some(control) {
                            match control {
                                HookControl::Add => self.add_hook(view),
                                HookControl::Decline | HookControl::Done => self.put_away_hook(view),
                            }
                        }
                    }
                    Some(Pressed::Closing(Some(control))) => {
                        if mouse.kind == MouseKind::Up && self.closing.as_ref().and_then(|card| card.control_at(mouse.x, mouse.y)) == Some(control) {
                            match control {
                                CloseControl::Close => self.close_asked(view),
                                CloseControl::Cancel => self.put_away_closing(view),
                                CloseControl::Helpers => {
                                    if let Some(card) = &mut self.closing {
                                        card.with_helpers = !card.with_helpers;
                                    }
                                    view.request_frame();
                                }
                            }
                        }
                    }
                    Some(Pressed::BrowserDivider(slot)) => {
                        let reset = mouse.kind == MouseKind::Down && mouse.clicks > 1;
                        if reset { self.pressed = None; }
                        if (reset || matches!(mouse.kind, MouseKind::Dragged | MouseKind::Up)) && let Some(bar) = &mut self.bar {
                            bar.browsers.resize(slot, (!reset).then_some((mouse.x,mouse.y)));
                            self.place();
                            view.request_frame();
                        }
                    }
                    Some(Pressed::Divider(divider)) => {
                        if matches!(mouse.kind, MouseKind::Dragged | MouseKind::Up) {
                            let _ = self.requests.send((divider.to((mouse.x, mouse.y)), None));
                        }
                    }
                    // The Sidebar's edge goes where it is dragged, and stays
                    // there for the next launch; a double click puts it back
                    // where it starts, as Herdr's does.
                    Some(Pressed::Edge { at, width, right }) => {
                        let scale = self.glyphs.scale;
                        let Some(bar) = &mut self.bar else { return };
                        let moved = match mouse.kind {
                            MouseKind::Down if mouse.clicks > 1 => {
                                self.pressed = None;
                                let moved = if right {
                                    std::mem::replace(&mut bar.inspector_width, 248.) != 248.
                                } else {
                                    bar.reset_width()
                                };
                                self.remember_width(right, None);
                                moved
                            }
                            MouseKind::Dragged if right => bar.resize_inspector(width + (at - mouse.x) / scale),
                            MouseKind::Dragged => bar.set_width(width + (mouse.x - at) / scale),
                            MouseKind::Up => {
                                let now = if right { bar.inspector_width } else { bar.width() };
                                if now != width {
                                    self.remember_width(right, Some(now));
                                }
                                false
                            }
                            _ => false,
                        };
                        if moved {
                            self.place();
                            view.request_frame();
                        }
                    }
                    Some(Pressed::Find) => {}
                    Some(Pressed::Pane(i)) => {
                        // A press on a Pane closes the find bar of the one keys
                        // go to: keys go to the Pane again.
                        if mouse.kind == MouseKind::Down
                            && let Some(pane) = self.panes.get_mut(self.focused)
                        {
                            pane.close_finding(view);
                        }
                        if mouse.kind == MouseKind::Down && let Some(pane) = self.panes.get_mut(i) {
                            pane.leave_copy(view);
                        }
                        // A press on a Pane looks at it, and goes to it too.
                        if mouse.kind == MouseKind::Down
                            && i != self.focused
                            && let Some(id) = self.panes.get(i).map(|pane| pane.id)
                        {
                            self.look_at(view, id);
                        }
                        if let Some(pane) = self.panes.get_mut(i) {
                            pane.mouse(view, mouse);
                        }
                    }
                    None => {}
                }
            }
            Event::Scroll(scroll) if self.switching.is_some() => {
                if let Some((card, matches)) = self.switcher() && card.inside(scroll.x, scroll.y)
                    && let Some(switcher) = &mut self.switching
                {
                    switcher.scroll(scroll.dy, scroll.precise, matches.len());
                    view.request_frame();
                }
            }
            Event::Scroll(scroll) if self.renaming.is_some() => {
                if let Some(prompt) = self.renaming.as_mut()
                    && let Some(m) = prompt.message.as_mut() && scroll.dy != 0. {
                    let field = composer::Card::new(self.size, self.glyphs.scale, m).field;
                    if !m.picking() && field.contains(scroll.x, scroll.y) {
                        prompt.draft.scroll(scroll.dy, scroll.precise, field, self.glyphs.scale);
                        view.request_frame();
                    } else if m.step(if scroll.dy > 0. { -1 } else { 1 }) {
                        view.request_frame();
                    }
                }
            }
            Event::Scroll(scroll) => {
                if self.screen.is_none() && self.hooking.is_none() && self.closing.is_none()
                    && let Some(bar) = &mut self.bar && bar.owns(scroll.x)
                {
                    if bar.scroll_list(scroll.dy, scroll.precise) {
                        self.forget_pointer(view);
                        view.request_frame();
                    }
                    return;
                }
                if let Some(Pressed::Pane(i)) = self.target(scroll.x, scroll.y)
                    && let Some(pane) = self.panes.get_mut(i)
                {
                    pane.scroll(view, scroll);
                }
            }
            Event::Focus(focused) => {
                self.key = focused;
                self.hold_keys();
                // Back from System Settings, perhaps, where the user may
                // have allowed or turned off the notifications.
                if focused {
                    self.notifications.refresh();
                    if let Some(updater) = &self.updater {
                        updater.inspect();
                    }
                }
                // Clear stale hover until the next pointer movement.
                if !focused {
                    self.forget_pointer(view);
                }
                if self.tell_focus(view) {
                    view.request_frame();
                }
            }
            // Back on screen, a working Agent's arc turns on from where the
            // clock has it, and focus visibility updates.
            Event::Visible(shown) => {
                self.visible = shown;
                self.place();
                if self.tell_focus(view) || shown && self.bar.as_ref().is_some_and(Bar::spinning) {
                    view.request_frame();
                }
            }
            // Nothing dropped goes past the settings screen or a card either.
            Event::Drop { .. } if self.screen.is_some() || self.closing.is_some() || self.hooking.is_some()
                || self.switching.is_some() || self.renaming.is_some() => {}
            // What is dropped is pasted into the Pane it was dropped on, as
            // Ghostty pastes it: a file by its path, escaped for a shell.
            Event::Drop { items, x, y } => {
                let target = match self.target(x, y) {
                    Some(Pressed::Pane(i)) => i,
                    _ if self.bar.as_ref().and_then(Bar::popup).is_some() => return,
                    _ => self.focused,
                };
                let text: Vec<String> = items
                    .into_iter()
                    .map(|item| match item {
                        Dropped::File(path) => shell_escaped(&path),
                        Dropped::Text(text) => text,
                    })
                    .collect();
                self.terminal_paste(view, target, text.join(" "));
            }
            Event::Paste(text) => {
                self.terminal_paste(view, self.focused, text);
                if self.control {
                    self.stats.typed = Some(Instant::now());
                }
            }
            // While a card is typed in, Copy is the card's too: it copies
            // what the card says while all of it is selected, as in any
            // text field, and nothing of the Terminal behind it.
            Event::Copy if let Some(text) = self.typed_in() => {
                if let Some(text) = text
                    && let Err(reason) = view.set_pasteboard_text(text)
                {
                    eprintln!("moonship: cannot copy: {reason}");
                }
                if std::mem::take(&mut self.copy_wanted) {
                    reply_text(&view.pasteboard_text().unwrap_or_default());
                }
            }
            Event::Copy if let Some(pane) = self.panes.get_mut(self.focused).filter(|pane| pane.copying()) => {
                pane.copy_command(view);
                if !pane.copy_pending() && std::mem::take(&mut self.copy_wanted) {
                    reply_text(&view.pasteboard_text().unwrap_or_default());
                }
            }
            // The whole Terminal's text is the Core's: it goes on the
            // pasteboard once the Core tells it.
            Event::Copy if let Some(pane) = self.panes.get(self.focused).filter(|pane| pane.selects_all()) => {
                let _ = self.requests.send((Request::Text { id: pane.id }, Some(Asker::Copied(self.copied.clone()))));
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

    /// Shows on the Dock how many Agents wait for the user, after each
    /// event, as it changes; in control mode, only for the control channel.
    fn count_waiting(&mut self) {
        let count = self.bar.as_ref().map_or(0, Bar::waiting) + self.fleet.waiting();
        if count == self.badge {
            return;
        }
        self.badge = count;
        if !self.control
            && let Err(reason) = self.app.set_badge((count > 0).then(|| count.to_string()).as_deref())
        {
            eprintln!("moonship: cannot show the badge for {count}: {reason}");
        }
    }

    /// Asks the Core what runs in Terminal `id`, to close it.
    fn ask_to_close(&self, id: u32) {
        let _ = self.requests.send((Request::Foreground { id }, Some(Asker::Closing(id, self.foregrounds.clone()))));
    }

    /// Closes Terminal `id` as asked, now that the Core has told what runs
    /// in it: at once, unless that would end a program's work or leave
    /// Helpers behind; then the user is asked first.
    fn close_or_ask(&mut self, view: View, id: u32, answer: Option<(String, bool)>) {
        let Some(bar) = self.bar.as_ref().filter(|bar| bar.ids().contains(&id)) else { return };
        let helpers = bar.helpers_of(id);
        let running = match answer {
            Some((_, false)) => None,
            Some((name, true)) if !name.is_empty() => Some(name),
            // Not knowing what runs, the App says so.
            _ => Some("A program".to_owned()),
        };
        let browser = bar.browsers.key(id).is_some();
        let helper_browser = helpers.iter().any(|&helper| bar.browsers.key(helper).is_some());
        let mut unsent = false;
        let mut helper_draft = false;
        for (computer, terminal) in self.chats.drafts() {
            if computer.same(&self.connection) {
                unsent |= terminal == id;
                helper_draft |= helpers.contains(&terminal);
            }
        }
        if running.is_none() && helpers.is_empty() && !browser && !unsent {
            let _ = self.requests.send((Request::Close { id, helpers: false }, None));
            return;
        }
        let mut card = CloseCard::new(id, bar.name(id).into_owned(), running, helpers, browser, helper_browser);
        card.unsent = match (unsent, helper_draft) {
            (true, true) => Some("Closing tabs discards their unsent replies."),
            (true, false) => Some("Your unsent reply will be lost."),
            (false, true) => Some("Closing Helpers discards their unsent replies."),
            _ => None,
        };
        self.closing = Some(card);
        self.forget_pointer(view);
        self.place();
        view.request_frame();
    }

    /// Closes the Terminal the card asked about, and its Helpers if the
    /// user left them to close too.
    fn close_asked(&mut self, view: View) {
        if let Some(card) = self.closing.take() {
            let request = if card.with_helpers {
                Request::CloseWith { id: card.id, helpers: card.helpers }
            } else {
                Request::Close { id: card.id, helpers: false }
            };
            let _ = self.requests.send((request, None));
            view.request_frame();
        }
    }

    /// Puts away the card that asks before closing, closing nothing.
    fn put_away_closing(&mut self, view: View) {
        if self.closing.take().is_some() {
            view.request_frame();
        }
    }

    /// Asks, once, whether to add Moonship's hook to Claude Code's settings,
    /// when Claude Code is there without the hook and no other card shows:
    /// once the Core has told the Sidebar, which only the App's own window
    /// has. A hook seen there needs no asking ever after.
    fn ask_about_hook(&mut self) {
        if self.closing.is_some() || self.screen.is_some() || self.hooking.is_some() || claude::asked() {
            return;
        }
        match claude::state() {
            Some((claude::State::NotInstalled | claude::State::Unreadable, path)) => self.hooking = Some(HookCard::new(from_home(&path), claude::COMMAND)),
            Some((claude::State::Installed, _)) => claude::answered("installed"),
            _ => {}
        }
    }

    /// Asks whether to set up the agents on this Mac, as the user asked to
    /// from the menu: showing what `moonship skill setup` would change. With
    /// nothing to change, the card tells so, and what is in the way.
    fn ask_about_agents(&mut self, view: View) {
        self.hooking = Some(match agents::carry_out(&[], true, true, false) {
            Ok(report) if report.rows.iter().any(|row| row.changes) => {
                let files = report.rows.iter().filter(|row| row.changes).map(|row| (row.hook, from_home(&row.path))).collect();
                HookCard::agents(files, report.found)
            }
            done => set_up(done),
        });
        self.place();
        view.request_frame();
    }

    /// Does what the card asks about, as the user said to. Adds Claude
    /// Code's hook and puts the card away; or keeps it, telling why the
    /// hook could not be added. Sets up the agents, and tells what that
    /// did.
    fn add_hook(&mut self, view: View) {
        let Some(card) = &mut self.hooking else { return };
        if card.of_agents() {
            *card = set_up(agents::carry_out(&[], true, false, false));
        } else {
            claude::answered("yes");
            match claude::change(true) {
                Ok(()) => self.hooking = None,
                Err(why) => card.fail(why),
            }
        }
        self.place();
        view.request_frame();
    }

    /// Puts away the card that asks about Claude Code's hook, or about the
    /// agents: the hook answered no, unless the user said to add it.
    fn put_away_hook(&mut self, view: View) {
        if let Some(card) = self.hooking.take() {
            if card.unanswered() {
                claude::answered("no");
            }
            view.request_frame();
        }
    }

    /// Shows the settings screen, or puts it away.
    fn toggle_settings(&mut self, view: View) {
        self.pressed = None;
        self.context = None;
        if let Some(bar) = &mut self.bar { bar.cancel_drag(); }
        self.screen = match self.screen {
            Some(_) => None,
            None => Some(SettingsScreen::new(self.remembered)),
        };
        self.forget_pointer(view);
        self.place();
        view.request_frame();
    }

    /// Does what a control on the settings screen does: writes the setting
    /// it changes to the file, and applies it at once; opens a field, to be
    /// typed in; or opens the file.
    fn use_setting(&mut self, view: View, control: Control) {
        let Some(path) = settings::path() else {
            self.setting_failed(view, "No home directory for settings".into());
            return;
        };
        if control == Control::OpenFile {
            if let Err(reason) = settings::make(&path, &self.settings) {
                self.setting_failed(view, reason.briefly());
                return;
            }
            if self.control {
                self.opened = Some(path);
            } else {
                #[cfg(target_os = "macos")]
                let mut editor = std::process::Command::new("/usr/bin/open");
                #[cfg(target_os = "macos")]
                editor.arg("-t");
                #[cfg(target_os = "linux")]
                let mut editor = std::process::Command::new("xdg-open");
                match editor.arg(&path).spawn() {
                    // Waited for, so that it leaves nothing behind.
                    Ok(mut open) => drop(std::thread::spawn(move || open.wait())),
                    Err(e) => self.setting_failed(view, format!("Could not open settings ({e})")),
                }
            }
            return;
        }
        // A field is opened, to be typed in.
        if control.is_field() {
            if let Some(screen) = &mut self.screen {
                screen.open(control, &self.settings);
            }
            view.request_frame();
            return;
        }
        let Some((name, value)) = self.screen.as_mut().and_then(|screen| screen.change(control, &self.settings)) else { return };
        // What the file could not be written with is told under the rows.
        if let Err(why) = self.write_setting(view, &path, name, &value) {
            self.setting_failed(view, why);
        }
    }

    fn setting_failed(&mut self, view: View, why: String) {
        if let Some(screen) = &mut self.screen {
            screen.refuse(why);
            self.lay_out_settings();
            view.request_frame();
        }
    }

    /// Writes a setting to the file, its own line and no other, and
    /// applies what the file says then; or tells why it could not, in
    /// the few words the settings screen has room for.
    fn write_setting(&mut self, view: View, path: &Path, name: &str, value: &str) -> Result<(), String> {
        let text = settings::write_setting(path, name, value).map_err(|problem| problem.briefly())?;
        let (settings, problems) = Settings::parse(&text, &self.settings);
        self.problems = problems;
        self.apply(view, settings);
        self.place();
        view.request_frame();
        Ok(())
    }

    /// Lays the settings screen out again, as when what it tells under its
    /// rows changed.
    fn lay_out_settings(&mut self) {
        if let Some(screen) = &mut self.screen {
            screen.lay_out(self.size, self.glyphs.scale, &self.settings, &self.problems);
        }
    }

    /// A key pressed while the settings screen shows. With a field being
    /// typed in: return keeps what it says, if the settings take it and
    /// the file can be written, and so does tab, which then opens the
    /// other field; escape leaves the field, its setting as it was; delete
    /// and the arrows edit as in the card that names a Terminal; what keys
    /// type goes in the field. With none: escape puts the screen away, and
    /// tab opens the first field, with shift the last.
    fn settings_key(&mut self, view: View, key: &native::Key) {
        if key.kind != Some(KeyKind::Down) {
            return;
        }
        let Some(screen) = &mut self.screen else { return };
        if let Some(action)=screen.choice_key(key){
            if let SettingAction::Use(control)=action{self.use_setting(view,control);}
            view.request_frame();
            return;
        }
        let Some(other) = screen.typing().map(|typing| typing.other()) else {
            match key.code {
                ESCAPE => self.toggle_settings(view),
                TAB => {
                    let field = if key.modifiers & modifiers::SHIFT == 0 { Control::Command } else { Control::Folder };
                    screen.open(field, &self.settings);
                    view.request_frame();
                }
                _ => {}
            }
            return;
        };
        let typed: String = key.text.chars().filter(|c| !c.is_control()).collect();
        // What an input method composed is all a key sends.
        if key.composing {
            screen.type_in(&typed);
        } else {
            match key.code {
                ESCAPE => drop(screen.leave()),
                RETURN | ENTER | TAB => {
                    let kept = match screen.keep(&self.settings) {
                        // The field is left once the file says what it
                        // said; what the file could not be written with
                        // is told as what the settings would not take.
                        Kept::Change(name, value) => {
                            let written = match settings::path() {
                                Some(path) => self.write_setting(view, &path, name, &value),
                                None => Err("there is no home folder to keep a settings file in".into()),
                            };
                            let Some(screen) = &mut self.screen else { return };
                            match written {
                                Ok(()) => {
                                    screen.leave();
                                    true
                                }
                                Err(why) => {
                                    screen.refuse(why);
                                    false
                                }
                            }
                        }
                        Kept::Nothing => true,
                        Kept::Refused => false,
                    };
                    if key.code == TAB && kept
                        && let Some(screen) = &mut self.screen
                    {
                        screen.open(other, &self.settings);
                    }
                }
                DELETE => screen.delete(key.modifiers),
                LEFT | RIGHT | UP | DOWN => screen.deselect(),
                _ if !typed.is_empty() && key.modifiers & (modifiers::COMMAND | modifiers::CONTROL) == 0 => drop(screen.type_in(&typed)),
                _ => return,
            }
        }
        self.lay_out_settings();
        view.request_frame();
    }

    /// Reads the settings again, as they were saved: a line not understood
    /// leaves its setting as it is now.
    fn reload_settings(&mut self, view: View) {
        let Some((settings, problems)) = read_settings(&self.settings) else { return };
        if problems != self.problems {
            self.problems = problems;
            self.place();
            view.request_frame();
        }
        self.apply(view, settings);
    }

    /// Applies settings, and the appearance: what changed, and only that.
    fn apply(&mut self, view: View, mut settings: Settings) {
        let dark = self.app.dark().unwrap_or(true);
        let theme = if dark { settings.theme.1 } else { settings.theme.0 };
        if settings == self.settings && theme == self.theme {
            return;
        }
        // A font the settings choose is taken at their size.
        if (&settings.font, settings.font_size) != (&self.settings.font, self.settings.font_size) {
            match settings.terminal_font() {
                Ok(font) => (self.glyphs, self.zoomed) = (Glyphs::new(font, self.glyphs.scale), 0.0),
                Err(reason) => {
                    eprintln!("moonship: cannot use {} at {} points: {reason}", settings.font, settings.font_size);
                    settings.font.clone_from(&self.settings.font);
                    settings.font_size = self.settings.font_size;
                }
            }
        }
        if settings.theme != self.settings.theme
            && let Err(reason) = view.set_window_appearance(fixed(&settings))
        {
            eprintln!("moonship: cannot set the window's appearance: {reason}");
        }
        self.remembered = SettingsScreen::remembered(&settings, self.remembered);
        if let Some(updater) = &self.updater
            && settings.updates != self.settings.updates
        {
            updater.set_mode(settings.updates);
        }
        if settings.option != self.settings.option {
            view.set_option(settings.option);
        }
        self.settings = settings;
        if self.theme.chrome.window != theme.chrome.window && self.bar.as_ref().is_some_and(|b| !b.browsers.is_empty()) {
            let [r, g, b] = theme.chrome.window;
            let _ = view.browser(&format!("color {r} {g} {b}"));
        }
        self.theme = theme;
        self.place();
        view.request_frame();
    }

    fn woken(&mut self, view: View) {
        self.refresh_machines(view);
        self.refresh_previews(view);
        if self.reload.swap(false, Ordering::AcqRel) {
            self.reload_settings(view);
        }
        self.follow_update(view);
        self.message_sent(view);
        // A working Agent's arc is due its next step: a millisecond early,
        // the wake for it is not missed.
        if self.next_step.is_some_and(|due| Instant::now() + Duration::from_millis(1) >= due) {
            self.next_step = None;
            view.request_frame();
        }
        // A PNG read meanwhile is drawn now.
        if self.renderer.take_read() {
            view.request_frame();
        }
        let controls = std::mem::take(&mut *self.controls.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
        for line in controls {
            self.obey(view, &line);
        }
        let copied = self.copied.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
        // What the Pane shows, if the Core could not tell the whole.
        let copied = copied.map(|told| told.unwrap_or_else(|| self.panes.get(self.focused).map(Pane::shown_text).unwrap_or_default()));
        if let Some(text) = copied {
            if let Err(reason) = view.set_pasteboard_text(&text) {
                eprintln!("moonship: cannot copy: {reason}");
            }
            if std::mem::take(&mut self.copy_wanted) {
                reply_text(&view.pasteboard_text().unwrap_or_default());
            }
        }
        let answers = std::mem::take(&mut *self.foregrounds.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
        for (id, answer) in answers {
            self.close_or_ask(view, id, answer);
        }
        if let Some((update, snapshot)) = self.bar.as_mut().and_then(Bar::take_with_snapshot) {
            // A CLI upgrade inside this window keeps every socket open.
            // The new Core sends a fresh layout even if focus never moves.
            if snapshot && !self.connection.remote() && let Some(updater) = &self.updater
                && !matches!(updater.stage(), Stage::Replaced(_))
            {
                updater.inspect();
            }
            if let Some(bar) = &mut self.bar {
                bar.sync_browser_agents(view);
            }
            if let Some(bar) = &self.bar {
                self.notebooks.prune(&self.connection, |id| bar.has_terminal(id));
            }
            // A Terminal gone while the card asked about it needs no asking.
            if let Some(card) = &self.closing
                && !self.bar.as_ref().is_some_and(|bar| bar.ids().contains(&card.id))
            {
                self.closing = None;
            }
            // Nor does one gone while it was being named need a name: its
            // card, shown no more, would still take the keys.
            if let Some(renaming) = &self.renaming
                && !self.bar.as_ref().is_some_and(|bar| bar.ids().contains(&renaming.id))
            {
                self.renaming = None;
            }
            if !std::mem::replace(&mut self.told, true) {
                // Wait for the first project snapshot before adding a shell.
                if self.bar.as_ref().is_some_and(|bar| bar.ids().is_empty()) {
                    // A later shell is a separate choice, even on this computer.
                    if let Some(inbox) = &mut self.inbox { inbox.cancel_pending_source(); }
                    self.project_actions.startup = Some(self.connection.clone());
                }
                if !self.connection.remote() {
                    self.ask_about_hook();
                }
            }
            self.show_update(view, update);
            self.hear(view);
        }
        self.sync_inbox(view);
        if let Some(alert) = self.alerts.due(Instant::now()) {
            self.deliver_alert(view, &self.connection.clone(), alert);
        }
        self.pending_clicks.extend(self.notifications.take_clicks());
        if self.told {
            while let Some(id) = self.pending_clicks.pop_front() {
                self.notification_clicked(view, id);
            }
        }
        let mut gone = false;
        for pane in &mut self.panes {
            let copying = pane.copy_pending();
            let (changed, done) = pane.woken(view);
            if copying && !pane.copy_pending() && std::mem::take(&mut self.copy_wanted) {
                reply_text(&view.pasteboard_text().unwrap_or_default());
            }
            if changed {
                view.request_frame();
            }
            gone |= done;
            // A program the user ended closes its Terminal, as ⌘W does; one
            // that ended on its own stays, to show how it ended.
            if pane.ended_by_user() {
                let _ = self.requests.send((Request::Close { id: pane.id, helpers: false }, None));
            }
        }
        // A window onto one Terminal closes with it; the App shows another.
        if gone && !self.control && self.bar.is_none() {
            self.app.terminate();
        }
    }

    /// Whether the App's window is both the key window and on screen.
    fn in_front(&self, view: View) -> bool {
        self.key && if self.control { self.visible } else { view.on_screen() }
    }

    /// Delivers a due Alert: when the window is not key or not on screen inside
    /// a real `Moonship.app` bundle, posts system notifications (asking
    /// authorization on the first one); otherwise, or if authorization is
    /// denied or unanswered, plays the sound itself as before.
    fn deliver_alert(&mut self, view: View, route: &Connection, alert: Alert) {
        if !self.in_front(view) && self.notifications.available() {
            match self.notifications.auth() {
                Some(Auth::Granted) => {
                    self.post_notifications(route, &alert);
                    return;
                }
                Some(Auth::NotAsked) => {
                    self.notifications.request_authorization();
                }
                Some(Auth::Asking | Auth::Denied) | None => {}
            }
        }
        if self.settings.sounds {
            if self.control {
                self.sounded.push((alert, SystemTime::now()));
            } else {
                self.player.play(alert.sound);
            }
        }
    }

    /// Posts one notification per waiting Terminal in `alert`, carrying
    /// Moonship's alert sound on the single most urgent Terminal when sounds
    /// are enabled.
    fn post_notifications(&mut self, route: &Connection, alert: &Alert) {
        let origin = if self.connection.same(route) { self.bar.as_ref() } else { self.fleet.bar(route) };
        let Some(bar) = origin else { return };
        let ids: Vec<u32> = alert.ids.iter().copied().filter(|&id| bar.needs(id)).collect();
        if ids.is_empty() {
            return;
        }
        let sound_carrier = ids.iter().copied().find(|&id| bar.alert_sound(id) == Some(alert.sound)).or_else(|| ids.first().copied());
        let sound_file = format!("{}.wav", alert.sound.name());
        let resolved_sound = if !self.settings.sounds {
            notify::Sound::None
        } else if notify::bundle_has_resource(&sound_file) {
            notify::Sound::Named(&sound_file)
        } else {
            notify::Sound::Default
        };
        let items: Vec<(u32, String, String)> = ids.into_iter().map(|id| (id, bar.name(id).into_owned(), bar.message(id).to_owned())).collect();
        for (id, title, body) in items {
            self.next_notification += 1;
            let identifier = format!("moonship-{id}-{}", self.next_notification);
            let sound = if Some(id) == sound_carrier { resolved_sound } else { notify::Sound::None };
            // Native callbacks only carry a number. Keep the route with
            // that number so a click cannot jump to the same ID elsewhere.
            let (token,title) = if route.remote() {
                let token = self.delivered.iter().find(|(_, d)| d.terminal == id && d.route.same(route))
                    .map_or(u32::MAX - self.next_notification as u32, |(&key,_)|key);
                (token,format!("{} · {title}",route.name()))
            } else { (id,title) };
            self.notifications.post(&identifier, token, &title, &body, sound);
            self.delivered.entry(token).or_insert_with(|| Delivered { route: route.clone(), terminal: id, identifiers: Vec::new() }).identifiers.push(identifier);
        }
    }

    /// Handles a click on a notification for Terminal `id`: brings the App
    /// forward and, if that Terminal is still open, shows it as a click on its
    /// Sidebar row does.
    fn notification_clicked(&mut self, view: View, id: Option<u32>) {
        if self.control {
            self.forwarded += 1;
        } else {
            view.bring_forward();
        }
        if let Some(token) = id {
            if let Some(entry) = self.delivered.get(&token) {
                self.visit_terminal(view, &entry.route.clone(), entry.terminal);
            } else if !self.connection.remote() {
                self.visit_terminal(view, &self.connection.clone(), token);
            }
        }
    }

    /// Removes delivered notifications for any Terminal whose Alert has been
    /// cleared (attended to, no longer waiting, or closed).
    fn clear_attended(&mut self) {
        let Some(bar) = &self.bar else { return };
        if self.delivered.is_empty() {
            return;
        }
        let cleared: Vec<u32> = self.delivered.iter().filter_map(|(&token, entry)| {
            let origin = if self.connection.same(&entry.route) {Some(bar)} else {self.fleet.bar(&entry.route)};
            (!origin.is_some_and(|b| b.needs(entry.terminal))).then_some(token)
        }).collect();
        let mut identifiers = Vec::new();
        for id in cleared {
            if let Some(ids) = self.delivered.remove(&id) {
                identifiers.extend(ids.identifiers);
            }
        }
        if !identifiers.is_empty() {
            self.notifications.remove_delivered(&identifiers);
        }
    }

    /// Hears what the Core told of the Agents: an Alert for each that came
    /// to need the user, unless the user sees it, on screen with the window
    /// at the front; those that come together sound once. Decided as the
    /// Core tells it, drawn or not.
    fn hear(&mut self, view: View) {
        let front = self.in_front(view);
        let Some(bar) = &self.bar else { return };
        let shown = bar.popup().map_or_else(|| bar.panes(), std::slice::from_ref);
        if self.alerts.hear(&bar.ids(), bar.heard(), |id| front && shown.iter().any(|pane| pane.id == id), Instant::now()) {
            view.waker().wake_after(alerts::MERGE);
        }
    }

    /// What a pixel of the window is: a row of the Sidebar, or a Pane.
    fn target(&self, x: f64, y: f64) -> Option<Pressed> {
        if let Some(card) = &self.hooking {
            return Some(match card.control_at(x, y) {
                None if !card.inside(x, y) => Pressed::Backdrop,
                control => Pressed::Hook(control),
            });
        }
        if let Some(card) = &self.closing {
            return Some(match card.control_at(x, y) {
                None if !card.inside(x, y) => Pressed::Backdrop,
                control => Pressed::Closing(control),
            });
        }
        if let Some(screen) = &self.screen {
            return Some(match screen.control_at(x, y) {
                None if !screen.inside(x, y) => Pressed::Backdrop,
                control => Pressed::Setting(control),
            });
        }
        if self.find_bar().is_some_and(|bar| bar.inside(x, y)) {
            return Some(Pressed::Find);
        }
        match &self.bar {
            None => Some(Pressed::Pane(self.focused)),
            Some(bar) if let Some(id) = bar.entry_at(x, y) => Some(Pressed::Entry(id)),
            Some(bar) if let Some(id) = bar.browsers.header_at(x, y, self.glyphs.scale) => {
                Some(Pressed::Row { id: Some(id), at: (x, y), dragged: false, by_row: false })
            }
            Some(bar) if let Some(button) = bar.button_at(x, y) => Some(Pressed::Button(button)),
            // Before the head, which moves the window, and the rows' margin.
            Some(bar) if let Some(slot) = bar.browsers.slots.iter().find(|s| s.divider.contains(x,y)) => Some(Pressed::BrowserDivider(*slot)),
            Some(bar) if bar.edge_at(x, y) => Some(Pressed::Edge { at: x, width: bar.width(), right:false }),
            Some(bar) if bar.inspector_grip(x,y) => Some(Pressed::Edge {
                at:x, width:f64::from(bar.inspector()?.width)/self.glyphs.scale, right:true
            }),
            Some(bar) if let Some(id) = bar.tab_at(x,y) => Some(Pressed::Row { id:Some(id), at:(x,y), dragged:false, by_row:false }),
            Some(bar) if bar.moves_window(x, y) => Some(Pressed::Chrome),
            Some(bar) if bar.owns(x) => Some(Pressed::Row { id: bar.hit(x, y), at: (x, y), dragged: false, by_row: true }),
            Some(bar) if let Some(shown) = bar.popup() => {
                if shown.room.contains(x, y) {
                    self.panes.iter().position(|pane| pane.id == shown.id).map(Pressed::Pane)
                } else if shown.header.contains(x, y) {
                    Some(Pressed::Row { id: Some(shown.id), at: (x, y), dragged: false, by_row: false })
                } else if shown.part.contains(x, y) {
                    None
                } else {
                    Some(Pressed::Dismiss(shown.id))
                }
            }
            Some(bar) if let Some(divider) = bar.divider_at(x, y) => Some(Pressed::Divider(divider)),
            Some(bar) if let Some(id) = bar.header_at(x, y) => Some(Pressed::Row { id: Some(id), at: (x, y), dragged: false, by_row: false }),
            Some(_) => self
                .panes
                .iter()
                .position(|pane| {
                    let (left, top) = (pane.at.0 as f64, pane.at.1 as f64);
                    x >= left && y >= top && x < left + pane.room.0 as f64 && y < top + pane.room.1 as f64
                })
                .map(Pressed::Pane),
        }
    }

    /// Underlines the link the pointer is over with ⌘ held, and shows a
    /// hand over it.
    /// The card and the row under the pointer, which moved, show their
    /// buttons while nothing is pressed and no card is shown over the
    /// window. A button pressed keeps them as they were, to be let go of
    /// over it; any other press shows none.
    fn point_bar(&mut self, view: View, x: f64, y: f64) {
        let at = match self.pressed {
            Some(Pressed::Button(_)) => return,
            Some(_) => None,
            None => (self.closing.is_none() && self.hooking.is_none() && self.screen.is_none()).then_some((x, y)),
        };
        if let Some(bar) = &mut self.bar
            && bar.point_at(at)
        {
            view.tool_tip(bar.tip().as_deref());
            view.request_frame();
        }
    }

    /// The card and the row under the pointer show no buttons until it
    /// moves.
    fn forget_pointer(&mut self, view: View) {
        if let Some(bar) = &mut self.bar
            && bar.point_at(None)
        {
            view.tool_tip(None);
            view.request_frame();
        }
    }

    fn hover(&mut self, view: View, x: f64, y: f64, held: usize) {
        self.pointed = Some((x, y));
        let found = match (held & LINK_MODIFIERS != 0, self.target(x, y)) {
            (true, Some(Pressed::Pane(i))) => self.panes.get(i).and_then(|pane| pane.link_at(x, y)).map(|(link, uri)| (i, link, uri)),
            _ => None,
        };
        let at = |link: &Option<(usize, Marked, String)>| link.as_ref().map(|&(i, link, _)| (i, link));
        if at(&self.link) != at(&found) {
            for (i, pane) in self.panes.iter_mut().enumerate() {
                pane.link = found.as_ref().filter(|&&(at, ..)| at == i).map(|&(_, link, _)| link);
            }
            view.request_frame();
        }
        self.link = found;
        self.point(x, y);
    }

    /// Moves the window with the pointer, from a press `clicks` clicks long,
    /// as its title bar would. In control mode it keeps the press instead,
    /// for the control channel's `moves`: a synthesized press is no event
    /// AppKit is handling.
    fn move_window(&mut self, view: View, clicks: usize) {
        if self.control {
            self.moves.push(clicks);
        } else {
            view.move_window();
        }
    }

    /// Opens a link to the web or to mail as macOS does; any other it
    /// leaves, as a link may lead to a program, which a click should not
    /// run. In control mode it keeps what it would open, for the control
    /// channel's `opened`.
    fn open(&mut self, uri: &str) {
        let scheme = uri.split(':').next().unwrap_or_default().to_ascii_lowercase();
        if !["http", "https", "mailto"].contains(&scheme.as_str()) {
            return;
        }
        if self.control {
            self.links_opened.push(uri.to_owned());
        } else if let Err(reason) = native::open_url(uri) {
            eprintln!("moonship: {reason}");
        }
    }

    /// Shows what the pointer is over: a resize pointer over a divider, or
    /// dragging one; over a Terminal's text, a text pointer, unless its
    /// program takes the mouse; else an arrow.
    fn point(&mut self, x: f64, y: f64) {
        self.pointer = match self.pressed.or_else(|| self.target(x, y)) {
            None if self.bar.as_ref().is_some_and(|b| b.machine_at(x, y).is_some()) => Pointer::Link,
            Some(Pressed::Pane(_)) if self.link.is_some() => Pointer::Link,
            Some(Pressed::BrowserDivider(slot)) if slot.across() => Pointer::ResizeAcross,
            Some(Pressed::BrowserDivider(_)) => Pointer::ResizeDown,
            Some(Pressed::Divider(divider)) if divider.across() => Pointer::ResizeAcross,
            Some(Pressed::Divider(_)) => Pointer::ResizeDown,
            Some(Pressed::Edge { .. }) => Pointer::ResizeAcross,
            Some(Pressed::Pane(i)) if self.panes.get(i).is_some_and(|pane| lock(&pane.live).screen.modes().mouse == vt::MouseTracking::None) => Pointer::Text,
            // Over a field of the settings screen, as over any text field.
            Some(Pressed::Setting(Some(control))) if control.is_field() => Pointer::Text,
            Some(Pressed::Setting(Some(Control::OpenFile | Control::Values(_) | Control::Pick(_)))) => Pointer::Link,
            _ => Pointer::Arrow,
        };
        // AppKit may show the arrow again behind our back: set it each time.
        native::set_pointer(self.pointer);
    }

    /// Shows a Terminal's row, its keys going to it; the Core keeps where
    /// the user looked.
    /// Does what a key the App keeps for itself does, whatever the program
    /// asked for, by the key's place on a U.S. keyboard, whatever the
    /// layout: ⌘1 to ⌘8 show the Sidebar's Terminals by their places, ⌘9
    /// its last; and the keys of the menus' commands, for a layout whose
    /// characters the menus do not know them by. Whether it was such a key.
    fn shortcut(&mut self, view: View, key: &native::Key) -> bool {
        let Some(command) = self.bar.as_ref().and_then(|_| shortcut_of(key)) else {
            return false;
        };
        self.handle(view, Event::Command(command as isize));
        true
    }

    /// Puts the Sidebar away, or shows it again, as the next launch will;
    /// the View menu's item says what it does next.
    fn toggle_sidebar(&mut self, view: View) {
        let Some(bar) = &mut self.bar else { return };
        let hidden = !bar.hidden();
        bar.hide(hidden);
        if !self.control {
            native::remember(SIDEBAR_HIDDEN, hidden);
        }
        if let Err(reason) = view.retitle(Command::ToggleSidebar as isize, if hidden { SHOW_SIDEBAR } else { HIDE_SIDEBAR }) {
            eprintln!("moonship: {reason}");
        }
        self.place();
        view.request_frame();
    }

    /// Keeps how wide the Sidebar is for the next launch, or forgets it, for
    /// the width it starts at; in control mode, which must leave the user's
    /// defaults alone, it keeps what it would tell them instead.
    fn remember_width(&mut self, right: bool, width: Option<f64>) {
        let key = if right { INSPECTOR_WIDTH } else { SIDEBAR_WIDTH };
        if self.control {
            self.told_defaults.push(format!("{key} {}", width.map_or("-".into(), |width| width.to_string())));
        } else {
            native::remember_number(key, width);
        }
    }

    /// Turns Secure Keyboard Entry on or off, as the App's menu asks, and
    /// remembers it.
    fn toggle_secure_keyboard(&mut self, view: View) {
        self.secure = !self.secure;
        if !self.control {
            native::remember(SECURE_KEYBOARD, self.secure);
        }
        if let Err(reason) = view.check(Command::SecureKeyboardEntry as isize, self.secure) {
            eprintln!("moonship: {reason}");
        }
        self.hold_keys();
    }

    /// Holds the keys for the App while Secure Keyboard Entry is on and its
    /// window has them, and lets them go otherwise: macOS keeps them from
    /// every other app while held, so they are never held from behind, as
    /// Ghostty and iTerm2 let them go. A test only tells it.
    fn hold_keys(&mut self) {
        let hold = self.secure && self.key;
        if hold == self.secured {
            return;
        }
        if !self.control
            && let Err(reason) = native::secure_keyboard(hold)
        {
            eprintln!("moonship: {reason}");
            return;
        }
        self.secured = hold;
    }

    /// Opens a shell in a folder given to the App from outside its window,
    /// or in the folder of a file given, and shows it, as Terminal.app and
    /// Ghostty open a window there.
    fn open_folder(&mut self, view: View, path: &str) {
        if self.connection.remote() {
            return;
        }
        let path = Path::new(path);
        let Some(folder) = (if path.is_dir() { Some(path) } else { path.parent().filter(|_| path.exists()) }).filter(|folder| folder.is_dir()) else { return };
        let (argv, _, env) = self.connection.shell(&self.settings);
        self.start_terminal(view, Request::Open { argv, cwd: folder.to_string_lossy().into_owned(), env }, None);
    }

    /// Opens a shell as a login shell, or the command the settings give, at
    /// the end of the Sidebar, and shows it once it is open: in the folder
    /// the Terminal with keys works in, as Terminal.app, Ghostty and Rex
    /// open a tab, or else in the folder the settings give, as Ghostty's
    /// `working-directory` is second to it, also when that folder is gone.
    fn new_terminal(&mut self, view: View) {
        let (argv, start, env) = self.connection.shell(&self.settings);
        let here = self.panes.get(self.focused).and_then(|pane| {
            let bar = self.bar.as_ref()?;
            if bar.project_mode()
                && !bar.projects.ready
                && let Some(ws) = bar.projects.workspace(pane.id).filter(|w| !w.folder.is_empty())
            {
                return Some(ws.folder.as_str());
            }
            bar.works_in(pane.id)
        });
        let cwd =
            here.filter(|folder| self.connection.remote() || std::path::Path::new(folder).is_dir()).map_or(start, str::to_owned);
        self.start_terminal(view, Request::Open { argv, cwd, env }, None);
    }

    fn new_helper(&mut self, view: View, parent: u32, agent: Option<agents::Agent>) {
        let settings = agent.map(|agent| Settings { command: agent.name().into(), ..self.settings.clone() });
        let (mut argv, cwd, env) = self.connection.shell(settings.as_ref().unwrap_or(&self.settings));
        if self.connection.remote()
            && let Some(agent) = agent
        {
            argv.push(agent.name().to_owned());
        }
        self.start_terminal(view, Request::Helper { parent, argv, cwd, env, focus: true }, agent.map(|a| a.title()));
    }

    fn dismiss(&mut self, view: View, id: u32) {
        if let Some(parent) = self.bar.as_ref().and_then(|bar| bar.parent(id)) {
            self.look_at(view, parent);
        }
    }

    fn detach_helper(&self, id: u32) {
        let _ = self.requests.send((Request::Tab { id, at: 0 }, None));
    }

    /// Opens a shell beside the Terminal keys go to, on a side as `Join`
    /// numbers them; a new Terminal with none.
    fn new_pane(&mut self, view: View, side: u32) {
        let terminal = self.panes.get(self.focused).map(|pane| pane.id).or_else(|| self.bar.as_ref().and_then(Bar::focus));
        match terminal {
            Some(id) => self.open_beside(view, id, side),
            None => self.new_terminal(view),
        }
    }

    /// The computer header, tab strip and keyboard shortcut all open
    /// the saved workspace. Terminal List follows the shell directory.
    fn new_tab(&mut self, view: View) {
        if let Some(bar) = self.bar.as_ref().filter(|bar| bar.project_mode() && bar.projects.ready)
            && let Some(workspace) = bar.focus().and_then(|id| bar.projects.workspace(id))
        {
            self.open_workspace_tab(view, workspace.id.clone());
        } else {
            self.new_terminal(view);
        }
    }

    /// Opens a shell, or the command the settings give, beside Terminal
    /// `id`, in its folder, on a side as `Join` numbers them, and shows it.
    fn open_beside(&mut self, view: View, id: u32, side: u32) {
        let (argv, cwd, env) = self.connection.shell(&self.settings);
        self.start_terminal(view, Request::Beside { id, side, argv, cwd, env }, None);
    }

    /// Step through the active workspace, wrapping at either end.
    fn step_terminal(&mut self, view: View, by: isize) {
        let Some(bar) = &self.bar else { return };
        let ids = bar.tab_order();
        let Some(at) = bar.selection().and_then(|focus| ids.iter().position(|&id| id == focus)) else { return };
        let id = ids[(at as isize + by).rem_euclid(ids.len() as isize) as usize];
        self.look_at(view, id);
    }

    /// Show the tab at `place`, or the last for `None`. Ignore missing tabs.
    fn show_terminal(&mut self, view: View, place: Option<usize>) {
        let Some(bar) = &self.bar else { return };
        let ids = bar.tab_order();
        if let Some(&id) = place.map_or_else(|| ids.last(), |place| ids.get(place)) {
            self.look_at(view, id);
        }
    }

    /// Gives keys to the Pane `by` Panes after the one that has them, or
    /// before it, coming round at either end.
    fn step_pane(&mut self, view: View, by: isize) {
        let Some(bar) = &self.bar else { return };
        let ids = bar.split_ids();
        if ids.len() < 2 {
            return;
        }
        let Some(at) = bar.selection().and_then(|focus| ids.iter().position(|&id| id == focus)) else { return };
        let id = ids[(at as isize + by).rem_euclid(ids.len() as isize) as usize];
        self.look_at(view, id);
    }

    /// Moves a divider of the focused Pane a step toward `side`; the Core
    /// tells the Split as it is then.
    fn nudge(&mut self, view: View, side: Side) {
        if let Some(bar) = &mut self.bar && let Some(id) = bar.browser_target()
            && bar.browsers.nudge(id, side)
        {
            self.place();
            view.request_frame();
            return;
        }
        if let Some(request) = self.bar.as_ref().and_then(|bar| bar.nudge(side)) {
            let _ = self.requests.send((request, None));
        }
    }

    /// Gives keys to the Pane bordering the focused one on `side`, if any.
    fn focus_pane(&mut self, view: View, side: Side) {
        if let Some(id) = self.bar.as_ref().and_then(|bar| bar.pane_in(side)) {
            self.look_at(view, id);
        }
    }

    /// Zooms the focused Pane of a Split to fill the Main area, or puts it
    /// back.
    fn zoom_pane(&mut self, view: View) {
        if let Some(id) = self.bar.as_ref().and_then(|bar| bar.browsers.active) {
            self.handle(view, Event::Browser { id, action: 4 });
        } else if self.bar.as_mut().is_some_and(Bar::toggle_zoom) {
            self.show(view);
        }
    }

    fn look_at(&mut self, view: View, id: u32) {
        self.select(view, id, true);
    }

    fn select(&mut self, view: View, key: u32, focus_browser: bool) {
        self.leave_document();
        let Some(bar) = &mut self.bar else { return };
        let leaving_browser = bar.browsers.active.is_some();
        bar.look_at(key);
        let Some(id) = bar.focus() else { return };
        let browser = bar.browsers.active;
        let _ = self.requests.send((Request::Focus { id }, None));
        self.show(view);
        self.claim_size();
        if focus_browser && let Some(anchor) = browser {
            let _ = view.browser(&format!("focus {anchor}"));
        } else if leaving_browser && browser.is_none() {
            let _ = view.browser("focus-terminal");
        }
        view.request_frame();
    }

    /// Shows the Terminals the Sidebar's focused row holds: attaching to
    /// those not shown yet, letting go of those no longer shown.
    fn show(&mut self, view: View) {
        self.show_update(view, sidebar::Update::Refresh);
    }

    fn show_update(&mut self, view: View, update: sidebar::Update) {
        let Some(bar) = &mut self.bar else { return };
        let wanted: Vec<u32> = bar.panes().iter().map(|pane| pane.id).collect();
        let pressed = match self.pressed {
            Some(Pressed::Pane(i)) => self.panes.get(i).map(|pane| pane.id),
            _ => None,
        };
        self.panes.retain(|pane| {
            let keep = wanted.contains(&pane.id);
            if !keep {
                bar.park_reading(pane.id, pane.reading_position());
            }
            keep
        });
        for &id in &wanted {
            if self.panes.iter().any(|pane| pane.id == id) {
                continue;
            }
            match pane::subscribe(id, &self.connection) {
                Ok((stream, live)) => {
                    let mut pane = Pane::new(
                        id,
                        live.clone(),
                        self.requests.clone(),
                        self.glyphs.cell,
                        self.glyphs.scale,
                    );
                    if update == sidebar::Update::Follow {
                        pane.follow();
                    }
                    pane.restore_reading(bar.take_reading(id));
                    let waker = view.waker();
                    std::thread::spawn(move || pane::read(stream, id, &live, &waker));
                    self.panes.push(pane);
                }
                Err(reason) => eprintln!("moonship: cannot show terminal {id}: {reason}"),
            }
        }
        self.panes.sort_by_key(|pane| wanted.iter().position(|&id| id == pane.id));
        if let Some(id) = pressed {
            self.pressed = self.panes.iter().position(|pane| pane.id == id).map(Pressed::Pane);
        }
        // Never deliver the Helper's keys to its opener if it disappeared
        // while attaching. No Pane takes input until the next layout.
        self.focused = bar.selection().and_then(|id| self.panes.iter().position(|pane| pane.id == id)).unwrap_or(self.panes.len());
        let open: std::collections::HashSet<_> = bar.ids().into_iter().collect();
        self.trail.retain(|s| open.contains(&s.terminal));
        self.place();
        self.tell_focus(view);
        view.request_frame();
    }

    /// Tells the programs that keys go to them, or no longer do, as the
    /// window comes to the front or goes to the back, or keys go to another
    /// Pane; the Core tells those that asked. What the user looks at so,
    /// they have seen: it waits in no Attention strip. Whether the Sidebar
    /// changed.
    fn tell_focus(&mut self, view: View) -> bool {
        let front = self.in_front(view);
        let now = self.panes.get(self.focused).map(|pane| pane.id).filter(|_| front);
        let mut changed = false;
        if let Some(bar) = &mut self.bar {
            changed = bar.look(now);
            if let Some(id) = bar.seen() {
                let _ = self.requests.send((Request::Focus { id }, None));
            }
        }
        if now != self.heard {
            for (id, focused) in self.heard.map(|id| (id, false)).into_iter().chain(now.map(|id| (id, true))) {
                let _ = self.requests.send((Request::Focused { id, focused }, None));
            }
            self.heard = now;
        }
        changed
    }

    /// Puts each Pane where it goes, fitting its Terminal to it.
    fn place(&mut self) {
        if let Some(n) = &mut self.notes { n.resize(self.size, self.glyphs.scale); }
        let (width, height) = self.size;
        let (cell, scale) = (self.glyphs.cell, self.glyphs.scale);
        let colors = vt::Colors { foreground: self.theme.foreground, background: self.theme.background, cursor: self.theme.cursor };
        if let Some(screen) = &mut self.screen {
            screen.lay_out(self.size, scale, &self.settings, &self.problems);
        }
        if let Some(card) = &mut self.closing {
            card.lay_out(self.size, scale);
        }
        if let Some(card) = &mut self.hooking {
            card.lay_out(self.size, scale, &mut self.glyphs);
        }
        let Some(bar) = &mut self.bar else {
            for pane in &mut self.panes {
                pane.at = (0, 0);
                pane.fit((width, height), cell, scale, colors, self.visible);
            }
            return;
        };
        bar.lay_out(self.size, scale);
        for pane in &mut self.panes {
            let Some(shown) = bar.panes().iter().find(|shown| shown.id == pane.id) else { continue };
            let room = shown.room;
            pane.at = (room.x.max(0) as usize, room.y.max(0) as usize);
            pane.fit(
                (room.width.max(1) as usize, room.height.max(1) as usize),
                cell,
                scale,
                colors,
                self.visible,
            );
        }
    }

    /// Where the App draws each thing, a line each: the Sidebar's rows,
    /// then the Panes, as `pane <id> <x> <y> <width> <height>`, in pixels.
    fn describe(&self) -> String {
        let mut rows = self.bar.as_ref().map(Bar::describe).unwrap_or_default();
        self.describe_opening(&mut rows);
        if let Some(bar) = &self.bar {
            self.chats.describe(&self.connection, bar, self.glyphs.scale, &self.theme, &mut rows);
        }
        if let Some(key) = self.behind() {
            let name = self.editors.file(key).and_then(|f| f.path()).unwrap_or("Changes");
            rows.push_str(&format!("behind {name} {}\n", self.review_surface().main));
        }
        if !self.reviewing()
            && !self.pages.visible()
            && let Some(panel) = self.bar.as_ref().and_then(Bar::inspector)
        {
            if self.services.tool().is_some(){self.services.describe(panel,self.glyphs.scale,&self.theme,&mut rows);}
            else{self.explorer.describe(panel, self.glyphs.scale, &mut rows);}
        }
        if let Some(host) = self.connection.host() {
            let state = host.state();
            let syncing = self.connection.stale() || self.panes.iter().any(|p| lock(&p.live).accepting().is_none());
            rows.push_str(&format!("bridge {} 0 0 0 0 {}\n", host.name, if syncing && state == "online" { "syncing" } else { state }));
        }
        let panes: String = self
            .panes
            .iter()
            .map(|pane| format!("pane {} {} {} {} {}\n", pane.id, pane.at.0, pane.at.1, pane.room.0, pane.room.1))
            .collect();
        let now = Instant::now();
        let scrollers: String = self
            .panes
            .iter()
            .filter_map(|pane| Some((pane.id, pane.thumb(&lock(&pane.live), now)?)))
            .map(|(id, thumb)| format!("scroller {id} {} {} {} {}\n", thumb.x, thumb.y, thumb.width, thumb.height))
            .collect();
        let screen = self.screen.as_ref().map(SettingsScreen::describe).unwrap_or_default();
        let mut hint = self.hint().map(|hint| format!("hint new-terminal {hint}\n")).unwrap_or_default();
        if let Some([(_, a), (_, b)]) = self.bar.as_ref().and_then(Bar::empty_projects) {
            hint.push_str(&format!("empty workspaces {a}\nempty folder {b}\n"));
        }
        let closing = self.closing.as_ref().map(CloseCard::describe).unwrap_or_default();
        let hooking = self.hooking.as_ref().map(HookCard::describe).unwrap_or_default();
        let finding = self.panes.get(self.focused).and_then(|pane| {
            let bar = self.find_bar()?;
            pane.finding().map(|f| bar.describe(f)).or_else(|| Some(bar.describe_copy(&pane.describe_copy()?)))
        }).unwrap_or_default();
        let switching = match (self.switcher(), &self.switching) {
            (Some((card, matches)), Some(switcher)) => {
                card.describe(switcher, &self.connection, switcher.chosen(&matches))
            }
            _ => String::new(),
        };
        let renaming = match (self.rename_card(), &self.renaming) {
            (Some(card), Some(renaming)) => {
                if let Some(message) = &renaming.message {
                    let composer = composer::Card::new(self.size, self.glyphs.scale, message);
                    renaming.describe(composer.panel) + &composer.describe(message)
                } else {
                    card.describe(renaming)
                }
            }
            _ => String::new(),
        };
        let context: String = self.context.iter().flatten().enumerate().filter_map(|(i, item)| match item {
            MenuItem::Action(title, ..) | MenuItem::Command(title, ..) => Some(format!("context {i} 0 0 0 0 {title}\n")),
            MenuItem::Choice(title, _) => Some(format!("context {i} 0 0 0 0 {title}\n")),
            _ => None,
        }).collect();
        if let Some(scene) = self.page_scene() { rows.push_str(&scene.description); }
        if let Some(i) = &self.inbox { rows.push_str(&i.describe(self.main_workspace(), self.glyphs.scale, &self.theme)); }
        if let (Some(w), Some(bar)) = (&self.workspaces, &self.bar) { rows.push_str(&w.describe(bar, self.size, self.glyphs.scale, &self.theme)); }
        if let Some(f) = &self.files { rows.push_str(&f.describe(self.file_area(), self.glyphs.scale, &self.theme)); }
        if let Some(changes) = &self.changes { rows.push_str(&changes.describe(self.review_surface(), self.glyphs.scale, &self.theme)); }
        if let Some(map)=&self.computers {rows.push_str(&map.scene(self.size,self.glyphs.scale).describe());}
        if let Some(n) = &self.notes { n.describe(&mut rows); }
        if let Some(prompt) = &self.confirmation { prompt.describe(self.size, self.glyphs.scale, &mut rows); }
        rows + &panes + &scrollers + &hint + &screen + &closing + &hooking + &finding + &switching + &renaming + &context
    }

    fn show_servers(&mut self, view: View) {
        let unavailable = self.connection.stale().then_some("Computer offline");
        let waker = view.waker();
        let mut picker =
            Switcher::servers(self.connection.clone(), unavailable, move || waker.wake());
        if let Some(old) = self
            .switching
            .take()
            .filter(|s| s.on_route(&self.connection))
        {
            picker.set_https(old.https());
            picker.set_text(old.text);
            picker.link = old.link;
        }
        self.switching = Some(picker);
        self.pressed = None;
        view.request_frame();
    }

    /// The switcher's card, laid out, and the Terminals it lists: while it
    /// shows.
    fn switcher(&self) -> Option<(Card, std::sync::Arc<[u32]>)> {
        let (switcher, bar) = (self.switching.as_ref()?, self.bar.as_ref()?);
        let matches = if switcher.commands {
            let mut actions = super::switcher::matching_actions(&switcher.text);
            if self.connection.remote() {
                actions.retain(|&n| {
                    Command::numbered(n as isize)
                        .is_none_or(|command| command.browser_action().is_none())
                });
            }
            actions.into()
        } else if let Some(parent) = switcher.parent {
            let mut helpers = bar.matching(&switcher.text);
            helpers.retain(|&id| bar.parent(id) == Some(parent));
            helpers.into()
        } else {
            switcher.targets()
        };
        let chosen = switcher.chosen_index(matches.len());
        let details = !switcher.commands && switcher.parent.is_none();
        let main = Card::area(bar.main_area(), self.size, self.glyphs.scale);
        let mut card = if let Some(launch)=&switcher.launcher {
            Card::launch(main,self.glyphs.scale,&matches,chosen,launch,switcher.text.trim().is_empty())
        } else if switcher.details.is_some() {
            Card::preview(main, self.glyphs.scale, &matches, chosen)
        } else {
            Card::new(main, self.glyphs.scale, &matches, chosen, details)
        };
        if switcher.has_servers() || switcher.has_ports() {
            card.show_protocol(switcher);
        } else if details && switcher.launcher.is_none() {
            for &index in &matches[card.visible()] {
                if switcher
                    .target(index)
                    .is_none_or(|t| !self.switch_available(t))
                {
                    card.unavailable.push(index);
                }
            }
        }
        card.helpers = switcher.parent.is_some();
        card.commands = switcher.commands;
        Some((card, matches))
    }

    fn provider_items(&mut self, id: u32) -> Vec<MenuItem> {
        self.provider_choices = crate::directory::Provider::choices(self.connection.programs());
        self.provider_choices.iter().take(65536 - ROW_PROVIDER as usize).enumerate()
            .map(|(i, provider)| MenuItem::Choice(format!("Message {}…", provider.title()), row_tag(id, ROW_PROVIDER + i as isize)))
            .collect()
    }

    fn agent_menu(&mut self, id: u32) -> Vec<MenuItem> {
        let mut items = Vec::new();
        if let Some(bar) = &self.bar {
            for child in bar.helpers_of(id) {
                if bar.parent(child) == Some(id) && bar.conversation(child) {
                    items.push(MenuItem::Choice(format!("Continue {}", bar.untitled(child)), row_tag(child, ROW_FOCUS)));
                }
            }
        }
        if !items.is_empty() { items.push(MenuItem::Separator); }
        items.push(MenuItem::Command("New Agent Tab…", row_tag(id, ROW_TOOLS), "", 0));
        items.extend(self.provider_items(id));
        if matches!(items.last(), Some(MenuItem::Choice(..))) { items.push(MenuItem::Separator); }
        items.push(MenuItem::Command("Agent Inbox…", Command::AgentInbox as isize, "i", modifiers::COMMAND | modifiers::OPTION));
        items.push(MenuItem::Command("New Helper", row_tag(id, ROW_HELPER), "", 0));
        items
    }

    /// The menu a right click at a pixel shows, if any: on a Pane whose
    /// program does not take the mouse, or does with Shift held, what can
    /// be done to it, keys given to it first, as in Ghostty and
    /// Terminal.app; on a row of the Sidebar, or a Pane's header, what can
    /// be done to its Terminal, which keeps where keys go.
    fn context_menu(&mut self, view: View, x: f64, y: f64, held: usize) -> Option<Vec<MenuItem>> {
        use MenuItem::{Action, Command as Do, Separator};
        match self.target(x, y)? {
            Pressed::Button(Button::Agents(id)) => Some(self.agent_menu(id)),
            Pressed::Button(Button::Tool(sidebar::Tool::NewAgent)) => {
                let id = self.bar.as_ref()?.focus()?;
                Some(self.agent_menu(id))
            }
            Pressed::Button(Button::NewHelper(id)) => {
                // Look for agents only on demand, never as a header draws.
                let mut items = vec![Do("New Agent Tab…", row_tag(id, ROW_TOOLS), "", 0), Do("New Helper", row_tag(id, ROW_HELPER), "", 0)];
                let choices = self.provider_items(id);
                if !choices.is_empty() {
                    items.push(Separator);
                    items.extend(choices);
                }
                let interactive = agents::AGENTS.into_iter().enumerate().filter(|(_, a)| self.connection.available(*a))
                    .map(|(i, agent)| Do(agent.title(), row_tag(id, ROW_AGENT + i as isize), "", 0));
                let mut interactive = interactive.peekable();
                if interactive.peek().is_some() {
                    items.push(Separator);
                    items.extend(interactive);
                }
                Some(items)
            }
            Pressed::Pane(i) => {
                let pane = self.panes.get(i)?;
                let modes = lock(&pane.live).screen.modes();
                if modes.mouse != vt::MouseTracking::None && held & modifiers::SHIFT == 0 {
                    return None;
                }
                let (id, selected) = (pane.id, pane.selects_all() || pane.selected().is_some_and(|text| !text.is_empty()));
                if i != self.focused {
                    self.look_at(view, id);
                }
                let mut items = Vec::new();
                if selected {
                    items.push(Action("Copy", c"copy:", "", 0));
                }
                items.extend([
                    Action("Paste", c"paste:", "", 0),
                    Do("Select All", Command::SelectAll as isize, "", 0),
                    Separator,
                    Do("New Helper", Command::NewHelper as isize, "", 0),
                    Do("New Pane to the Right", Command::NewPaneRight as isize, "", 0),
                    Do("New Pane Below", Command::NewPaneBelow as isize, "", 0),
                    Separator,
                    Do("Clear Scrollback", Command::ClearScrollback as isize, "", 0),
                    Separator,
                    Do("Close Terminal", row_tag(id, ROW_CLOSE), "", 0),
                ]);
                if !self.connection.remote() && desktop::browser::available() {
                    let title = if self.bar.as_ref().is_some_and(|bar| bar.browsers.visible(id)) { "Hide Browser Pane" } else { "Show Browser Pane" };
                    items.insert(items.len() - 4, Do(title, Command::Browser as isize, "", 0));
                }
                Some(items)
            }
            Pressed::Row { id: Some(id), .. } => {
                if let Some(bar) = &self.bar
                    && let Some(anchor) = bar.browsers.anchor(id)
                {
                    let (label, action) =
                        if bar.browsers.tab(anchor) { ("Move Beside Terminal", ROW_RIGHT) } else { ("Move to Tab", ROW_DETACH) };
                    return Some(vec![
                        Do("Focus Browser Pane", row_tag(id, ROW_FOCUS), "", 0),
                        Do(label, row_tag(id, action), "", 0),
                        Separator,
                        Do("Close Browser Pane", row_tag(id, ROW_CLOSE), "", 0),
                    ]);
                }
                let pinned = self.bar.as_ref().is_some_and(|bar| bar.pinned(id));
                let mut items = vec![
                    Do(if pinned { "Unpin" } else { "Pin" }, row_tag(id, ROW_PIN), "", 0),
                    Do("Rename…", row_tag(id, ROW_RENAME), "", 0),
                    Separator,
                    Do("New Helper", row_tag(id, ROW_HELPER), "", 0),
                    Do("New Pane to the Right", row_tag(id, ROW_RIGHT), "", 0),
                    Do("New Pane Below", row_tag(id, ROW_BELOW), "", 0),
                    Separator,
                    Do("Close Terminal", row_tag(id, ROW_CLOSE), "", 0),
                ];
                if self.bar.as_ref().and_then(|bar| bar.parent(id)).is_some() {
                    items.insert(2, Do("Move to Tab", row_tag(id, ROW_DETACH), "", 0));
                }
                Some(items)
            }
            _ => None,
        }
    }

    /// Does to Terminal `id` what its row's menu was chosen for.
    fn row_command(&mut self, view: View, id: u32, action: isize) {
        if let Some(bar) = &mut self.bar
            && let Some(anchor) = bar.browsers.anchor(id)
        {
            match action {
                ROW_CLOSE => {
                    let _ = view.browser(&format!("close-pane {anchor}"));
                    return;
                }
                ROW_DETACH => bar.detach_browser(anchor),
                ROW_RIGHT => bar.browsers.beside(anchor, anchor, Side::Right),
                ROW_FOCUS => {}
                _ => return,
            }
            self.look_at(view, id);
            return;
        }
        if !self.bar.as_ref().is_some_and(|bar| bar.ids().contains(&id)) {
            return;
        }
        match action {
            ROW_PIN => {
                let pinned = self.bar.as_ref().is_some_and(|bar| bar.pinned(id));
                let _ = self.requests.send((Request::Pin { id, pinned: !pinned }, None));
            }
            ROW_HELPER => self.new_helper(view, id, None),
            ROW_DETACH => self.detach_helper(id),
            ROW_FOCUS => self.look_at(view, id),
            ROW_TOOLS => self.new_agent_tab(view, id),
            ROW_PROVIDER.. => {
                if let Some(provider) = self.provider_choices.get((action - ROW_PROVIDER) as usize) {
                    let folder = self.bar.as_ref().and_then(|bar| bar.works_in(id)).unwrap_or("Terminal folder");
                    let mut prompt = Prompt::provider(id, provider.clone(), folder);
                    let waker = view.waker();
                    prompt.message.as_mut().unwrap().load(self.connection.clone(), move || waker.wake());
                    self.renaming = Some(prompt);
                }
            }
            ROW_AGENT.. if let Some(agent) = agents::AGENTS.get((action - ROW_AGENT) as usize) => {
                self.new_helper(view, id, Some(*agent));
            }
            ROW_RIGHT => self.open_beside(view, id, 1),
            ROW_BELOW => self.open_beside(view, id, 3),
            ROW_CLOSE => self.ask_to_close(id),
            ROW_RENAME => self.start_rename(view, id),
            _ => {}
        }
        view.request_frame();
    }

    /// Opens the card that names Terminal `id`, with the name the Sidebar
    /// shows all selected; the switcher goes away.
    fn start_rename(&mut self, view: View, id: u32) {
        let Some(bar) = &self.bar else { return };
        if !bar.ids().contains(&id) {
            return;
        }
        self.switching = None;
        self.renaming = Some(Prompt::new(id, bar.name(id).into_owned()));
        view.request_frame();
    }

    /// What Copy copies while a card is typed in: all the card says, while
    /// all of it is selected, else nothing. `None` while no card is: a
    /// field of the settings screen, the card that names a Terminal, or the
    /// switcher, which has no selection.
    fn typed_in(&self) -> Option<Option<&str>> {
        if let Some(screen) = &self.screen {
            return screen.typing().map(|_| screen.selected());
        }
        if let Some(renaming) = &self.renaming {
            return Some(renaming.copied());
        }
        self.switching.as_ref().map(|_| None)
    }

    /// The card that names a Terminal, laid out over the Main area, while
    /// it shows and its Terminal is still there.
    fn rename_card(&self) -> Option<rename_card::Card> {
        let (renaming, bar) = (self.renaming.as_ref()?, self.bar.as_ref()?);
        bar.ids().contains(&renaming.id).then(|| rename_card::Card::new(bar.main_area(), self.glyphs.scale))
    }

    fn message_sent(&mut self, view: View) {
        let Some(message) = self.renaming.as_mut().and_then(|field| field.message.as_mut()) else { return };
        if message.refresh(&self.connection) { view.request_frame(); }
        match message.check_submission(&self.connection) {
            composer::Submission::Waiting => return,
            composer::Submission::Sent(id) => {
                if let Some(origin) = self.renaming.take().and_then(|p| p.review) {
                    self.notebooks.sent(&origin);
                    self.editors.sent(&origin);
                }
                self.leave_document();
                let _ = self.requests.send((Request::Focus { id }, None));
            }
            composer::Submission::Failed => {}
        }
        view.request_frame();
    }

    fn send_message(&mut self) {
        let Some(renaming) = &mut self.renaming else { return };
        let Some(message) = &mut renaming.message else { return };
        if !message.ready() || renaming.draft.field.value.trim().is_empty() { return; }
        if let Some(origin) = renaming.review.as_ref().or(renaming.source.as_ref())
            && (self.connection.stale() || !self.bar.as_ref().is_some_and(|bar|
                bar.has_terminal(renaming.id) && origin.matches(&self.connection, renaming.id, bar.works_in(renaming.id).unwrap_or_default())))
        {
            message.error = if renaming.source.is_some() { "The file’s folder or computer changed. Reopen the file." }
                else { "The review folder or connection changed. Reopen Changes." }.into();
            return;
        }
        let bound = renaming.review.as_ref().or(renaming.source.as_ref()).and_then(|_| self.bar.as_ref()?.works_in(renaming.id));
        message.submit(renaming.id, bound, &renaming.draft.field.value, &self.connection, &self.settings, &self.requests);
    }

    /// A key pressed while the card that names a Terminal shows: return
    /// names it as the field says, unless nothing was changed; escape puts
    /// the card away; every other key is the field's.
    fn rename_key(&mut self, view: View, key: &native::Key) {
        if key.kind != Some(KeyKind::Down) {
            return;
        }
        let Some(renaming) = &mut self.renaming else { return };
        if renaming.message.as_ref().is_some_and(|m| m.waiting.is_some()) { return; }
        let typed: String = key.text.chars().filter(|c| !c.is_control()).collect();
        if key.composing {
            renaming.type_in(&typed, false);
            view.request_frame();
            return;
        }
        if let Some(message) = &mut renaming.message {
            let alt = key.modifiers & modifiers::OPTION != 0;
            if (message.picking() || alt && matches!(key.code, 0x7d | 0x7e)) && message.key(key.code, &typed) {
                view.request_frame();
                return;
            }
            if !matches!(key.code, ESCAPE | RETURN | ENTER | 0x30) {
                let field = composer::Card::new(self.size, self.glyphs.scale, message).field;
                message.error.clear();
                if !renaming.draft.key(view, key, field, self.glyphs.scale) {
                    message.error = "This text exceeds the 16 KB draft limit.".into();
                }
                view.request_frame();
                return;
            }
        }
        match key.code {
            ESCAPE => self.renaming = None,
            0x30 if let Some(message) = &mut renaming.message => {
                if key.modifiers & modifiers::SHIFT != 0 { message.act(Compose::Separate); }
                else { message.task = !message.task; }
            }
            RETURN | ENTER if renaming.message.is_some() && key.modifiers & modifiers::SHIFT != 0 => renaming.type_in("\n", false),
            RETURN | ENTER if renaming.message.is_some() => {if !key.repeat {self.send_message()}},
            RETURN | ENTER => {
                if let Some((id, name)) = self.renaming.take().and_then(|field| field.given()) {
                    let _ = self.requests.send((Request::Rename { id, name }, None));
                }
            }
            _ => {
                renaming.edit(|name| name.edit_key(view, key));
            }
        }
        view.request_frame();
    }

    fn switch_available(&self, target: &super::switcher::Jump) -> bool {
        let bar = if target.route.same(&self.connection) {
            self.bar.as_ref()
        } else {
            self.fleet.bar(&target.route)
        };
        !target.route.stale() && !target.route.retired() && bar.is_some_and(|b| {
            target.available(b) && match target.destination {
                super::switcher::Destination::Document { terminal, key } =>
                    self.document_at(&target.route, b, terminal, key).is_some(),
                _ => true,
            }
        })
    }

    /// Shows the Terminal the switcher chose, and puts it away.
    fn switch_to(&mut self, view: View, id: Option<u32>) {
        let Some(switcher) = self.switching.take() else {
            return;
        };
        if let Some(launch)=switcher.launcher {
            return self.launch_choice(view,launch,id);
        }
        if switcher.has_servers() || switcher.has_ports() {
            return self.choose_preview(view, switcher, id);
        }
        if let Some(target) = id.and_then(|index| switcher.target(index)) {
            if self.switch_available(target) {
                use super::switcher::Destination;
                match &target.destination {
                    Destination::Terminal(id) => self.visit_terminal(view, &target.route, *id),
                    Destination::Workspace(id) => self.visit_saved(view, target.route.name(), id),
                    Destination::Document { terminal, key } => {
                        self.visit_terminal(view, &target.route, *terminal);
                        if target.route.same(&self.connection)
                            && self.bar.as_ref().and_then(Bar::focus) == Some(*terminal)
                        {
                            self.show_document(view, *key);
                        }
                    }
                }
            } else {
                self.switching = Some(switcher);
            }
            view.request_frame();
            return;
        }
        let commands = switcher.commands;
        match id {
            Some(id) if commands => {
                view.request_frame();
                // It does what its shortcut does from the same place.
                self.return_to_document(view);
                self.handle(view, Event::Command(id as isize));
            }
            Some(id) => self.look_at(view, id),
            None => view.request_frame(),
        }
    }

    /// A key pressed while the switcher shows: up and down, or ⌃P and ⌃N,
    /// choose; return shows what is chosen; escape puts it away; delete
    /// takes back as in the find bar; what keys type is looked for.
    fn switch_key(&mut self, view: View, key: &native::Key) {
        const UP: u16 = 0x7e;
        const DOWN: u16 = 0x7d;
        const P: u16 = 0x23;
        const N: u16 = 0x2d;
        if key.kind != Some(KeyKind::Down) {
            return;
        }
        let Some((card, matches)) = self.switcher() else { return };
        let Some(switcher) = &mut self.switching else { return };
        let typed: String = key.text.chars().filter(|c| !c.is_control()).collect();
        let held = key.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
        if key.repeat && matches!(key.code, RETURN | ENTER) && (switcher.has_ports() || switcher.has_servers()) {
            return;
        }
        if key.composing {
            if !typed.is_empty() {
                switcher.set_text(switcher.text.clone() + &typed);
            }
            view.request_frame();
            return;
        }
        match key.code {
            ESCAPE => return self.switch_to(view, None),
            LEFT if switcher.details.is_some() && held == 0 => return self.switch_to(view, None),
            LEFT | RIGHT if switcher.has_servers() && switcher.details.is_none() && held == 0 => {
                switcher.set_https(key.code == RIGHT)
            }
            0x0f if switcher.can_reload_servers()
                && (held == modifiers::COMMAND
                    || (cfg!(target_os = "linux") && held == modifiers::CONTROL)) =>
            {
                return self.show_servers(view);
            }
            RETURN | ENTER => {
                if matches.is_empty() && let Some(launch)=&mut switcher.launcher && !switcher.text.trim().is_empty() && launch.waiting(){
                    launch.enter=true;
                }else if let Some(id) = switcher.chosen(&matches) {
                    self.switch_to(view, Some(id));
                }
                return;
            }
            0x30 if held == 0 => switcher.step(1, matches.len()), // Tab
            0x30 if held == modifiers::SHIFT => switcher.step(-1, matches.len()),
            0x73 if held == 0 => switcher.choose(0), // Home
            0x77 if held == 0 => switcher.choose(matches.len().saturating_sub(1)), // End
            0x74 if held == 0 => switcher.step(-card.page_size(), matches.len()), // Page Up
            0x79 if held == 0 => switcher.step(card.page_size(), matches.len()), // Page Down
            UP if held == 0 => switcher.step(-1, matches.len()),
            DOWN if held == 0 => switcher.step(1, matches.len()),
            P if held == modifiers::CONTROL => switcher.step(-1, matches.len()),
            N if held == modifiers::CONTROL => switcher.step(1, matches.len()),
            DELETE => {
                let mut text = switcher.text.clone();
                if key.modifiers & modifiers::COMMAND != 0 {
                    text.clear();
                } else if key.modifiers & modifiers::OPTION != 0 {
                    let word = text.trim_end_matches(|c: char| !c.is_alphanumeric()).trim_end_matches(char::is_alphanumeric);
                    text.truncate(word.len());
                } else {
                    text.pop();
                }
                switcher.set_text(text);
            }
            _ if !typed.is_empty() && key.modifiers & (modifiers::COMMAND | modifiers::CONTROL) == 0 => {
                switcher.set_text(switcher.text.clone() + &typed);
            }
            _ => return,
        }
        view.request_frame();
    }

    /// The mouse while the switcher shows: over a row, it chooses it; a
    /// click on one shows it; a click off the card puts the card away.
    fn switch_mouse(&mut self, view: View, mouse: &native::Mouse) {
        let Some((card, matches)) = self.switcher() else { return };
        let row = card.row_at(mouse.x, mouse.y);
        match mouse.kind {
            MouseKind::Moved => {
                if let (Some(index), Some(switcher)) = (row, &mut self.switching) {
                    switcher.choose(index);
                    view.request_frame();
                }
            }
            MouseKind::Down if mouse.button == 0 => match row {
                _ if card.back_at(mouse.x, mouse.y)
                    && self.switching.as_ref().is_some_and(|s| s.details.is_some()) =>
                {
                    self.switch_to(view, None);
                }
                _ if card.reload_at(mouse.x, mouse.y)
                    && self
                        .switching
                        .as_ref()
                        .is_some_and(Switcher::can_reload_servers) =>
                {
                    self.show_servers(view)
                }
                _ if let Some(secure) = card.protocol_at(mouse.x, mouse.y)
                    && let Some(switcher) = &mut self.switching =>
                {
                    switcher.set_https(secure);
                    view.request_frame();
                }
                Some(index) => self.switch_to(view, matches.get(index).copied()),
                None if !card.inside(mouse.x, mouse.y) => self.switch_to(view, None),
                None => {}
            },
            _ => {}
        }
    }

    /// Where the Main area says how to open a Terminal: when there is none.
    fn hint(&self) -> Option<Rect> {
        let bar = self.bar.as_ref().filter(|bar| self.told && bar.ids().is_empty())?;
        let main = bar.main_area();
        let line = (20.0 * self.glyphs.scale).round() as i32;
        let shift = if bar.empty_projects().is_some() { (34. * self.glyphs.scale).round() as i32 } else { 0 };
        Some(Rect { x: main.x, y: main.y + (main.height - line) / 2 + shift, width: main.width, height: line })
    }

    fn draw(&mut self, view: View) {
        self.sync_explorer(view);
        // The window is called after the Terminal with keys, as Terminal.app's,
        // Ghostty's and iTerm2's are: in Mission Control, the Window menu
        // and VoiceOver.
        if self.bar.is_some() || self.connection.remote() {
            let title = self.bar.as_ref().and_then(|b| b.selection().map(|id| b.name(id))).unwrap_or(Cow::Borrowed("Moonship"));
            let title = match self.connection.host() {
                Some(host) => Cow::Owned(format!("{} · {title}", host.name)),
                None => title,
            };
            if title != self.titled.as_str() {
                view.set_window_title(&title);
                self.titled = title.into_owned();
            }
        }
        // PNGs are read aside, the window woken as each is read.
        if !self.renderer.reads_aside() {
            let waker = view.waker();
            self.renderer.read_aside(move || waker.wake());
        }
        self.renderer.take_read();
        let shared: Vec<_> = self.panes.iter().map(|pane| pane.live.clone()).collect();
        let lives: Vec<_> = shared.iter().map(lock).collect();
        let mut ready = true;
        for (pane, live) in self.panes.iter_mut().zip(&lives) {
            ready &= pane.ready(live, view);
        }
        // Waiting for a new computer must never leave the previous
        // computer on screen with the new one's hit targets.
        let waiting = !ready && self.connection.remote() && self.bar.is_some() && lives.iter().any(|live| live.incomplete());
        if !ready && !waiting {
            return;
        }
        let Some(drawable) = view.next_drawable() else {
            view.request_frame();
            return;
        };
        let started = Instant::now();
        let changed = lives.iter().any(|live| live.changed);
        let (width, height, _) = view.size();
        let marked = if self.opening() { ("", 0) } else { (self.marked.0.as_str(), self.marked.1) };
        let mut views: Vec<_> = self
            .panes
            .iter()
            .zip(&lives)
            .take(if waiting { 0 } else { self.panes.len() })
            .enumerate()
            .map(|(i, (pane, live))| {
                let focused = i == self.focused;
                let mut terminal = pane.view(live, if focused { marked } else { ("", 0) });
                terminal.focused = focused;
                terminal
            })
            .collect();
        // Input methods put their candidates by the cursor.
        if self.opening() {
            for pane in &mut views { pane.cursor = false; }
        }
        if let Some(shown) = views.get(self.focused) {
            let (x, y, cw, ch) = shown.grid.cursor(shown.screen.cursor());
            view.set_text_cursor(x, y, cw, ch);
        }
        // Rows that move glide to their places, a step each frame.
        let gliding = self.bar.as_mut().is_some_and(|bar| bar.glide(started));
        let step = if self.turning { self.step_at(started) } else { self.stilled };
        let reviewing = self.reviewing();
        if let Some(bar) = &mut self.bar {
            use sidebar::Tool;
            let previous = bar.section;
            // A review has the Inspector, behind a tool as well.
            bar.inspector_section = if reviewing { Some(Tool::Changes) } else { self.services.tool() };
            bar.section = if self.pages.visible() { self.pages.active }
                else if self.inbox.as_ref().is_some_and(|i| i.visible) { Some(Tool::Agents) }
                else if self.files.is_some() { Some(Tool::Files) }
                else if self.changes.is_some() { Some(Tool::Changes) }
                else if self.screen.is_some() { Some(Tool::Settings) }
                else if self.workspaces.as_ref().is_some_and(|w| w.visible) { Some(Tool::Workspaces) }
                else if self.switching.as_ref().is_some_and(|s| s.has_servers()) { Some(Tool::Servers) }
                else if self.switching.as_ref().is_some_and(|s| s.has_ports()) { Some(Tool::Ports) }
                else { None };
            if previous != bar.section {
                bar.lay_out(self.size, self.glyphs.scale);
            }
            bar.spin(step);
            bar.measure(&mut self.glyphs);
        }
        let surface = self.review_surface();
        let behind = self.behind();
        let mut marks = self.bar.as_ref().map(|bar| bar.marks(&self.theme)).unwrap_or_default();
        if !reviewing
            && !self.pages.visible()
            && let Some(panel) = self.bar.as_ref().and_then(Bar::inspector)
        {
            let file = behind.and_then(|key| self.editors.file(key)).or(self.files.as_deref());
            let selected = file.filter(|f| f.attached).and_then(|f| f.path());
            if self.services.tool().is_some(){
                self.services.draw(view,panel,self.glyphs.scale,&self.theme,&mut marks);
            }else{
                self.explorer.draw(view,panel, selected, self.glyphs.scale, &self.theme, &mut marks);
            }
        }
        let popup = self.bar.as_ref().filter(|_| !waiting).and_then(|bar| {
            let pane = self.panes.last()?;
            if pane.id != bar.popup()?.id {
                return None;
            }
            let mut marks = vec![];
            self.chats.draw(view, &self.connection, bar, &self.theme, true,
                &mut super::card::Paint { marks: &mut marks, scale: self.glyphs.scale });
            marks.extend(bar.popup_marks(&self.theme)?);
            Some(marks)
        });
        if popup.is_some() && let Some((_, behind)) = views.split_last_mut() {
            for pane in behind {
                pane.cursor = false;
                pane.copy_cursor = None;
            }
        }
        let mut over = Vec::new();
        if let Some(bar) = &self.bar {
            if !waiting {
                self.chats.draw(view, &self.connection, bar, &self.theme, false,
                    &mut super::card::Paint { marks: &mut over, scale: self.glyphs.scale });
            }
            over.extend(bar.over(&self.theme));
        }
        if waiting && !self.connection.disconnected() && let Some(bar) = &self.bar {
            let main = bar.main_area();
            over.push(Mark::Label { text: Cow::Borrowed("Loading terminal…"), style: Style::Entry, x: main.x,
                y: main.y + main.height / 2, width: main.width.max(0) as u16, align: Align::Center, color: self.theme.chrome.secondary });
        }
        if let Some(hint) = self.hint() {
            if let Some(bar) = &self.bar {
                bar.empty_project_marks(&self.theme, &mut over);
            }
            let baseline = (14.0 * self.glyphs.scale).round() as i32;
            let text = std::borrow::Cow::Borrowed(HINT);
            over.push(Mark::Label { text, style: Style::Entry, x: hint.x, y: hint.y + baseline, width: hint.width.max(0) as u16, align: Align::Center, color: self.theme.chrome.secondary });
        }
        // The scroll bars out, over their Terminals, in their text's color,
        // as macOS's overlay ones: drawn on while they fade.
        let mut fading = false;
        for (pane, live) in self.panes.iter().zip(&lives) {
            if popup.is_some() && self.panes.last().is_some_and(|last| last.id != pane.id) {
                continue;
            }
            if let Some(thumb) = pane.thumb(live, started) {
                let [r, g, b] = self.theme.foreground;
                let alpha = (f64::from(SCROLLER_ALPHA) * thumb.opacity).round() as u8;
                over.push(Mark::Rect { x: thumb.x, y: thumb.y, width: thumb.width, height: thumb.height, radius: thumb.width / 2, color: [r, g, b, alpha] });
                fading = true;
            }
        }
        if fading {
            view.request_frame();
        }
        if let (Some(bar), Some(pane)) = (self.find_bar(), self.panes.get(self.focused))
            && let Some(labels) = pane.copy_labels(&self.marked.0).or_else(|| {
                let finding = pane.finding()?;
                Some(Labels::entry((finding.text.clone() + &self.marked.0).into(), FindBar::status(finding)))
            })
        {
            let status_width = labels.status.as_deref().and_then(|s| self.glyphs.label(s, Style::Entry, bar.status_max(), self.theme.chrome.secondary)).map_or(0, |glyph| i32::from(glyph.width));
            let (_, room) = bar.text_room(status_width);
            let width = self.glyphs.label(&labels.text, Style::Entry, room as usize, self.theme.chrome.label).map_or(0, |glyph| i32::from(glyph.width));
            if labels.editing {
                let caret = bar.caret(width, status_width);
                view.set_text_cursor(caret.x.max(0) as usize, caret.y.max(0) as usize, caret.width as usize, caret.height as usize);
            }
            bar.marks(&self.theme, labels, status_width, width, &mut over);
        }
        // What a tool or a message to an agent covers stays in view behind.
        if let Some(file) = self.files.as_mut().filter(|_| self.renaming.is_some()) {
            file.draw_behind(view, surface.main, self.glyphs.scale, &self.theme, &mut over);
        } else if let Some(key) = behind {
            self.editors.draw(key, view, surface, self.glyphs.scale, &self.theme, &mut over);
        }
        if let (Some((card, matches)), Some(switcher), Some(bar)) = (self.switcher(), &self.switching, &self.bar) {
            let query = switcher.text.clone() + &self.marked.0;
            let (_, room) = card.text_room();
            let (text, width) = self.glyphs.tail(&query, Style::Heading, room as usize);
            let caret = card.caret(width);
            view.set_text_cursor(
                caret.x.max(0) as usize,
                caret.y.max(0) as usize,
                caret.width as usize,
                caret.height as usize,
            );
            card.marks(
                (bar, switcher),
                &self.theme,
                std::borrow::Cow::Owned(text),
                width,
                switcher.chosen(&matches),
                &mut over,
            );
        }
        if let (Some(card), Some(renaming), Some(bar)) = (self.rename_card(), &self.renaming, &self.bar) {
            let caret = if let Some(message) = &renaming.message {
                let composer = composer::Card::new(self.size, self.glyphs.scale, message);
                over.push(super::card::filled(super::sidebar::Rect { x:0, y:0, width:self.size.0 as i32, height:self.size.1 as i32 },
                    0., self.glyphs.scale, [0, 0, 0, if self.theme.is_dark() { 96 } else { 42 }]));
                composer.draw(message, &renaming.draft, &self.theme, &mut self.glyphs, &mut over)
            } else {
                let name = renaming.name.shown(&mut self.glyphs, card.text(), (&self.marked.0, self.marked.1));
                let caret = card.cursor(&name);
                card.marks(&self.theme, name, bar.untitled(renaming.id), &mut over);
                caret
            };
            view.set_text_cursor(caret.x.max(0) as usize, caret.y.max(0) as usize, caret.width as usize, caret.height as usize);
        }
        if let Some(screen) = &self.screen {
            // The field being typed in shows the end of what it says, and
            // of what an input method composes after it, where not all of
            // it fits: there the caret is.
            let typed = screen.typing().zip(screen.text_room()).map(|(typing, (_, room))| {
                let text = typing.text.clone() + &self.marked.0;
                let (text, width) = self.glyphs.tail(&text, Style::Entry, room.max(0) as usize);
                Typed { text: Cow::Owned(text), width, selected: typing.selected && self.marked.0.is_empty() }
            });
            if let Some(caret) = typed.as_ref().and_then(|typed| screen.caret(typed.width)) {
                view.set_text_cursor(caret.x.max(0) as usize, caret.y.max(0) as usize, caret.width as usize, caret.height as usize);
            }
            screen.marks(&self.theme, typed, &mut over);
        }
        if let Some(card) = &self.closing {
            card.marks(&self.theme, &mut over);
        }
        if let Some(card) = &self.hooking {
            card.marks(&self.theme, &mut over);
        }
        if self.connection.disconnected()
            && let Some(host) = self.connection.host()
        {
            let scale = self.glyphs.scale;
            let px = |n: f64| (n * scale).round() as i32;
            let width = px(386.).min(self.size.0 as i32);
            let x = (self.size.0 as i32 - width) / 2;
            let y = px(44.);
            let text = format!("{}  ·  Disconnected. Open Computers to check the link.", host.name);
            over.push(super::card::filled(Rect { x, y, width, height: px(31.) }, 9., scale, [107, 43, 27, 254]));
            over.push(Mark::Label {
                text: text.into(),
                style: Style::Note,
                x: x + px(8.),
                y: y + px(20.),
                width: (width - px(16.)).max(0) as u16,
                color: [255; 3],
                align: Align::Center,
            });
        }
        if let Some(scene) = self.page_scene() { scene.draw(view, &mut over); }
        if let Some(i) = &self.inbox { i.draw(view, self.main_workspace(), self.glyphs.scale, &self.theme, &mut over); }
        if let (Some(w), Some(bar)) = (&self.workspaces, &self.bar) {
            w.draw(view, bar, self.size, self.glyphs.scale, &self.theme, &mut over);
        }
        if let Some(changes) = &mut self.changes {
            changes.draw(view, surface, self.glyphs.scale, &self.theme, &mut over);
        }
        let file_area = self.file_area();
        if let Some(f) = &mut self.files && self.renaming.is_none() {
            f.suspended = false;
            f.draw(view, file_area, self.glyphs.scale, &self.theme, &mut over);
        }
        if let Some(map) = &self.computers {
            map.scene(self.size, self.glyphs.scale).marks(map, &self.theme, self.size, &mut over);
        }
        self.draw_opening(&mut over);
        if let Some(n) = &self.notes { n.draw(&self.theme, &mut over); }
        if let Some(prompt) = &self.confirmation {
            prompt.draw(self.size, self.glyphs.scale, &self.theme, &mut over);
        }
        // With the Sidebar, the window is its color under the cards; alone,
        // a Terminal fills it.
        let clear = if self.bar.is_some() {
            self.theme.chrome.window
        } else {
            self.theme.background
        };
        let popup = popup.as_deref();
        let drawn = self.renderer.draw(
            Target::Borrowed(drawable.texture()),
            (width, height),
            clear,
            &self.theme,
            &mut self.glyphs,
            &marks,
            &views,
            popup,
            &over,
        );
        drop((views, marks, over));
        // Drawn or not, the changes are taken: the next output read wakes
        // the window again, and a frame that could not be drawn is tried
        // again then.
        for (pane, mut live) in self.panes.iter_mut().zip(lives) {
            if waiting { continue; }
            live.changed = false;
            pane.drawn(&live);
            // What a program shown set the clipboard to.
            if let Some(text) = live.clipboard.take()
                && let Err(reason) = view.set_pasteboard_text(&text)
            {
                eprintln!("moonship: cannot set the clipboard: {reason}");
            }
        }
        let frame = match drawn {
            Ok(frame) => frame,
            Err(reason) => {
                eprintln!("moonship: cannot draw: {reason}");
                return;
            }
        };
        let copy = self.capture.is_some().then(|| drawable.copy(frame));
        drawable.present(frame);
        frame.commit();
        if gliding {
            view.request_frame();
        }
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
                Some(copy.and_then(|(copy, width, height)| desktop::png::write(&path, width, height, &copy.read())))
            }
            _ => None,
        };
        if let Some(result) = captured {
            reply(result);
        }
        self.turn(view, started);
    }

    /// The step of its turn a working Agent's arc is at, at `now`.
    fn step_at(&self, now: Instant) -> u8 {
        let steps = now.saturating_duration_since(self.turned).as_micros() / icons::STEP.as_micros();
        (steps % u128::from(icons::TURN)) as u8
    }

    /// Wakes the window when a working Agent's arc is due its next step,
    /// for as long as it shows one turning on screen: the window draws a
    /// frame for each step, some 24 a second, and none while it is hidden.
    fn turn(&mut self, view: View, now: Instant) {
        let shown = self.control || view.on_screen();
        if !self.turning || !shown || self.next_step.is_some() || !self.bar.as_ref().is_some_and(Bar::spinning) {
            return;
        }
        let step = icons::STEP.as_micros();
        let into = now.saturating_duration_since(self.turned).as_micros() % step;
        let delay = Duration::from_micros((step - into) as u64);
        self.next_step = Some(now + delay);
        view.waker().wake_after(delay);
    }

    fn resized(&mut self, view: View, width: usize, height: usize, scale: f64) {
        if scale != self.glyphs.scale
            && let Ok(font) = self.settings.terminal_font_at(self.settings.font_size + self.zoomed)
        {
            self.glyphs = Glyphs::new(font, scale);
        }
        self.size = (width, height);
        self.place();
        view.request_frame();
    }

    /// Quits, installing first an update that is ready: the next launch
    /// is of it, and the Terminals run on in it.
    fn quit(&self, view: View) {
        if let Some(updater) = &self.updater {
            updater.install_ready();
        }
        view.release_private_pasteboard();
        self.app.terminate();
    }

    /// Shows where an update stands; once one is installed, opens the App
    /// anew from it, the Terminals already in it.
    fn follow_update(&mut self, view: View) {
        let (Some(updater), Some(bar)) = (&self.updater, &mut self.bar) else { return };
        let stage = updater.stage();
        if bar.show_update(stage.shown()) {
            view.request_frame();
        }
        self.sync_notes(view, &stage);
        if !matches!(stage, Stage::Installed(_)) || self.relaunched.is_some() {
            return;
        }
        if self.block_restart() || self.confirmation.is_some() {
            return;
        }
        let Some(updater) = &self.updater else { return };
        let bundle = updater.bundle().to_owned();
        self.relaunched = Some(bundle.clone());
        if self.control {
            return;
        }
        use std::os::unix::process::CommandExt;
        let helper = bundle.join(if cfg!(target_os = "linux") { "bin/moonship" } else { "Contents/MacOS/moonship" });
        let pid = std::process::id().to_string();
        let opened = std::process::Command::new(helper)
            .args(["relaunch", &pid])
            .arg(&bundle)
            .process_group(0)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        match opened {
            Ok(_) => self.quit(view),
            Err(e) => eprintln!("moonship: the update is installed, but Moonship cannot open anew: {e}; open it again to use it"),
        }
    }

    /// Makes the Terminals' text `by` points bigger, or smaller if negative,
    /// within the sizes the settings allow; as the settings have it with 0.
    fn zoom(&mut self, view: View, by: f64) {
        let base = self.settings.font_size;
        let zoomed = if by == 0.0 { 0.0 } else { (base + self.zoomed + by).clamp(*FONT_SIZES.start(), *FONT_SIZES.end()) - base };
        if zoomed == self.zoomed {
            return;
        }
        match self.settings.terminal_font_at(base + zoomed) {
            Ok(font) => {
                (self.glyphs, self.zoomed) = (Glyphs::new(font, self.glyphs.scale), zoomed);
                self.place();
                view.request_frame();
            }
            Err(reason) => eprintln!("moonship: cannot use {} at {} points: {reason}", self.settings.font, base + zoomed),
        }
    }

    /// The find bar of the Pane keys go to, laid out, if it is open.
    fn find_bar(&self) -> Option<FindBar> {
        let pane = self.panes.get(self.focused).filter(|pane| pane.finding().is_some() || pane.copying())?;
        Some(FindBar::new(pane.at, pane.room, self.glyphs.scale))
    }

    /// A key pressed while the find bar is open: return finds further up,
    /// with shift further down; escape closes the bar; delete takes back
    /// the last character, with ⌥ the last word and what follows it, with
    /// ⌘ all of it, as in any text field, whose caret is at the end; what
    /// keys type is looked for after the rest.
    fn find_key(&mut self, view: View, key: &native::Key) {
        let Some(pane) = self.panes.get_mut(self.focused) else { return };
        let Some(text) = pane.finding().map(|finding| finding.text.clone()) else { return };
        if key.kind != Some(KeyKind::Down) {
            return;
        }
        let typed: String = key.text.chars().filter(|c| !c.is_control()).collect();
        // What an input method composed is all a key sends.
        if key.composing {
            if !typed.is_empty() {
                pane.find_text(view, text + &typed);
            }
            return;
        }
        match key.code {
            ESCAPE => pane.close_finding(view),
            RETURN | ENTER => pane.find_further(key.modifiers & modifiers::SHIFT == 0),
            DELETE => {
                let mut text = text;
                pane::delete_text(&mut text, key.modifiers);
                pane.find_text(view, text);
            }
            _ if !typed.is_empty() && key.modifiers & (modifiers::COMMAND | modifiers::CONTROL) == 0 => pane.find_text(view, text + &typed),
            _ => {}
        }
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
            ["browser", action] if matches!(*action, "state" | "close" | "toggle" | "next") || action.starts_with("click-") => {
                let id = self.bar.as_ref().and_then(Bar::browser_target).unwrap_or_default();
                match view.browser(&format!("{action} {id}")) {
                    Ok(value) => reply_text(&value),
                    Err(reason) => reply(Err(reason)),
                }
            }
            ["quit"] => self.quit(view),
            #[cfg(target_os = "macos")]
            ["native-close" | "native-quit"] => {
                self.app.request_close(view, words[0] == "native-close");
                reply(Ok(()));
            }
            ["click", x, y, rest @ ..] => reply(click(view, x, y, rest)),
            ["mouse", kind, button, x, y, rest @ ..] => reply(mouse_control(view, kind, button, x, y, rest)),
            // Chooses an item of the menu a right click showed, by its title.
            ["context-choose", title @ ..] => {
                let title = title.join(" ");
                let chosen = self.context.take().into_iter().flatten().find_map(|item| match item {
                    MenuItem::Command(shown, command, ..) if shown == title => Some(command),
                    MenuItem::Choice(shown, command) if shown == title => Some(command),
                    _ => None,
                });
                match chosen {
                    Some(command) => {
                        self.handle(view, Event::Command(command));
                        reply(Ok(()));
                    }
                    None => reply(Err(format!("no command in the menu: {title}"))),
                }
            }
            ["link"] => match &self.link {
                Some((_, _, uri)) => reply_text(uri),
                None => reply(Ok(())),
            },
            ["links"] => reply_text(&self.links_opened.join("\n")),
            ["moves"] => reply_text(&self.moves.iter().map(usize::to_string).collect::<Vec<_>>().join(",")),
            ["defaults"] => reply_text(&self.told_defaults.join("\n")),
            ["bundle"] => reply_text(&native::bundle().unwrap_or_default()),
            ["surfaces"] => reply_text(&view.surfaces().to_string()),
            ["restorable"] => reply_text(&view.restorable().to_string()),
            ["tabbing"] => reply_text(&view.tabbing_mode().to_string()),
            ["collection-behavior"] => reply_text(&format!("{:x}", view.collection_behavior())),
            ["draggable"] => reply_text(&view.press_moves_window().to_string()),
            ["pasteboard"] => reply_text(&view.pasteboard_text().unwrap_or_default()),
            // Answered with what was copied, once Copy is handled: after this.
            ["copy"] => {
                self.copy_wanted = true;
                view.copy();
            }
            ["wheel", x, y, lines] => reply(wheel_control(view, x, y, lines)),
            ["paste", ..] => reply(view.paste(line.split_once(' ').map_or("", |(_, text)| text))),
            // A path given to the App from outside its window, as the Dock
            // and Finder give one.
            ["open-path", ..] => {
                self.open_folder(view, line.split_once(' ').map_or("", |(_, path)| path));
                reply(Ok(()));
            }
            // What a drag drops at a pixel: items after a tab each, `file:`
            // and a path or `text:` and text.
            ["drop", ..] => match line.split('\t').next().unwrap_or_default().split(' ').skip(1).map(str::parse).collect::<Vec<Result<f64, _>>>()[..] {
                [Ok(x), Ok(y)] => {
                    let items = line.split('\t').skip(1).filter_map(|item| match item.split_once(':') {
                        Some(("file", path)) => Some(Dropped::File(path.to_owned())),
                        Some(("text", text)) => Some(Dropped::Text(text.to_owned())),
                        _ => None,
                    });
                    view.pretend_drop(items.collect(), x, y);
                    reply(Ok(()));
                }
                _ => reply(Err(format!("not a place: {line}"))),
            },
            ["focus", how @ ("in" | "out")] => {
                view.focus(*how == "in");
                reply(Ok(()));
            }
            ["visible", how @ ("on" | "off")] => {
                view.visible(*how == "on");
                reply(Ok(()));
            }
            ["fullscreen", "enter"] => {
                view.enter_full_screen();
                reply(Ok(()));
            }
            ["fullscreen", "exit"] => {
                view.exit_full_screen();
                reply(Ok(()));
            }
            ["fullscreen", "fail"] => {
                view.fail_full_screen();
                reply(Ok(()));
            }
            ["leave"] => {
                view.leave();
                reply(Ok(()));
            }
            ["mark", selected, ..] => match selected.parse() {
                Ok(selected) => reply(view.compose(line.splitn(3, ' ').nth(2).unwrap_or(""), selected)),
                Err(_) => reply(Err(format!("not a position: {selected}"))),
            },
            ["commit", ..] => reply(view.commit(line.split_once(' ').map_or("", |(_, text)| text))),
            ["key", kind, code, held, characters, base, shifted] => reply(key_control(view, kind, code, held, [characters, base, shifted])),
            ["key-equivalent", code, held, characters, base, shifted] => match parsed_key("down", code, held, [characters, base, shifted]).and_then(|key| view.key_equivalent(&key)) {
                Ok(taken) => reply_text(if taken { "taken" } else { "left" }),
                Err(reason) => reply(Err(reason)),
            },
            // When the first frame was committed, in nanoseconds since 1970;
            // then the time each frame took and each echo, in microseconds;
            // then the times the Panes' threads took in what the Core sent;
            // then the bytes of glyphs sent to the GPU.
            ["stats"] => {
                let micros = |times: &[Duration]| times.iter().map(|t| t.as_micros().to_string()).collect::<Vec<_>>().join(",");
                let first = self.stats.first.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |t| t.as_nanos());
                let reads = pane::READS.load(std::sync::atomic::Ordering::Relaxed);
                reply_text(&format!("{first} {} {} {reads} {}", micros(&self.stats.drawing), micros(&self.stats.echoes), self.renderer.uploaded()));
            }
            ["layout", layout] => {
                view.pretend_layout(layout);
                reply(Ok(()));
            }
            ["projects"] | ["terminal-list"] => {
                let command = if line == "projects" { Command::Projects } else { Command::TerminalList };
                self.handle(view, Event::Command(command as isize));
                reply(Ok(()));
            }
            ["bots"] => {
                self.handle(view, Event::Command(Command::Bots as isize));
                reply(Ok(()));
            }
            ["github-tasks"] => {
                self.handle(view, Event::Command(Command::Tasks as isize));
                reply(Ok(()));
            }
            ["workspace-board"] => {
                self.handle(view, Event::Command(Command::Board as isize));
                reply(Ok(()));
            }
            ["browse-folders"] => {
                self.handle(view, Event::Command(Command::OpenFolder as isize));
                reply(Ok(()));
            }
            ["agent-tab"] => {
                self.handle(view, Event::Command(Command::AgentTab as isize));
                reply(Ok(()));
            }
            ["agent-inbox"] => {
                self.handle(view, Event::Command(Command::AgentInbox as isize));
                reply(Ok(()));
            }
            ["workspaces"] => {
                self.handle(view, Event::Command(Command::Workspaces as isize));
                reply(Ok(()));
            }
            ["open-file"] => {
                self.handle(view, Event::Command(Command::OpenFile as isize));
                reply(Ok(()));
            }
            ["review-changes"] => {
                self.handle(view, Event::Command(Command::Review as isize));
                reply(Ok(()));
            }
            ["computers"] => {
                self.handle(view, Event::Command(Command::Computers as isize));
                reply(Ok(()));
            }
            ["describe"] => reply_text(&self.describe()),
            ["menus"] => match view.menus() {
                Ok(menus) => reply_text(&menus),
                Err(reason) => reply(Err(reason)),
            },
            // What the card that asks about Claude Code's hook tells, or
            // the one about setting up the agents.
            ["hook"] => match self.hooking.as_ref().filter(|card| !card.of_agents()) {
                Some(card) => reply_text(&card.told()),
                None => reply(Err("no card asks about Claude Code's hook".into())),
            },
            ["agents"] => match self.hooking.as_ref().filter(|card| card.of_agents()) {
                Some(card) => reply_text(&card.told()),
                None => reply(Err("no card asks about the agents".into())),
            },
            // What the Find, Clear Scrollback and View menu items do, for
            // the same reason.
            ["window-title"] => reply_text(&view.window_title()),
            // A command, by its number, as a menu item tells it.
            ["command", number] => match number.parse() {
                Ok(number) => {
                    self.handle(view, Event::Command(number));
                    reply(Ok(()));
                }
                Err(_) => reply(Err(format!("not a command's number: {number}"))),
            },
            // What Finder, the Dock and Finder's service ask of the App.
            ["open-with", path @ ..] => reply(native::open_with_app(&[&path.join(" ")])),
            ["serve-folder", path @ ..] => reply(native::serve_through(
                &format!("com.bgnresearch.moonship.test.service.{}", std::process::id()),
                "public.file-url",
                &format!("file://{}", path.join(" ")),
            )),
            ["dock-menu"] => reply_text(&native::dock_titles().join("\n")),
            ["dock-choose", title @ ..] => reply(native::choose_in_dock(&title.join(" "))),
            ["menu-checked", "secure-keyboard-entry"] => reply_text(&view.checked(Command::SecureKeyboardEntry as isize).to_string()),
            ["option-key"] => reply_text(settings::option_name(view.option())),
            ["secure-keyboard"] => reply_text(&format!("asked {} held {}", self.secure, self.secured)),
            ["menu-title", "close"] => reply_text(&view.menu_title(Command::CloseTerminal as isize).unwrap_or_default()),
            ["menu-title", "toggle-sidebar"] => reply_text(&view.menu_title(Command::ToggleSidebar as isize).unwrap_or_default()),
            [what @ ("new-terminal" | "toggle-sidebar" | "show-waiting-agent" | "go-to-terminal" | "select-all" | "find" | "find-next" | "find-previous" | "bigger" | "smaller" | "actual-size" | "clear" | "scroll-to-top" | "page-up" | "page-down" | "scroll-to-bottom" | "new-pane-right" | "new-pane-below")] => {
                let command = match *what {
                    "new-terminal" => Command::NewTerminal,
                    "toggle-sidebar" => Command::ToggleSidebar,
                    "show-waiting-agent" => Command::ShowWaitingAgent,
                    "go-to-terminal" => Command::GoToTerminal,
                    "select-all" => Command::SelectAll,
                    "find" => Command::Find,
                    "find-next" => Command::FindNext,
                    "find-previous" => Command::FindPrevious,
                    "bigger" => Command::Bigger,
                    "smaller" => Command::Smaller,
                    "actual-size" => Command::ActualSize,
                    "clear" => Command::ClearScrollback,
                    "scroll-to-top" => Command::ScrollToTop,
                    "page-up" => Command::PageUp,
                    "page-down" => Command::PageDown,
                    "scroll-to-bottom" => Command::ScrollToBottom,
                    "new-pane-right" => Command::NewPaneRight,
                    _ => Command::NewPaneBelow,
                };
                self.handle(view, Event::Command(command as isize));
                reply(Ok(()));
            }
            // What the Settings menu item does: AppKit matches a key to the
            // menus by the layout the user chose, which a test cannot.
            ["settings"] => {
                self.handle(view, Event::Command(Command::Settings as isize));
                reply(Ok(()));
            }
            ["check-updates"] => {
                self.handle(view, Event::Command(Command::CheckForUpdates as isize));
                reply(Ok(()));
            }
            ["relaunched"] => reply_text(&self.relaunched.as_ref().map(|path| path.display().to_string()).unwrap_or_default()),
            ["opened"] => reply_text(&self.opened.as_ref().map(|path| path.display().to_string()).unwrap_or_default()),
            ["alerts"] => {
                // `<sound> <id> ... @<milliseconds since 1970>`.
                let lines: Vec<String> = self
                    .sounded
                    .iter()
                    .map(|(alert, when)| {
                        let ms = when.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
                        format!("{} @{ms}", alert.ids.iter().fold(alert.sound.name().to_owned(), |line, id| format!("{line} {id}")))
                    })
                    .collect();
                reply_text(&lines.join("\n"));
            }
            ["notifications"] => {
                let lines: Vec<String> = match &self.notifications {
                    Notifications::Control { posted, .. } => posted
                        .iter()
                        .map(|n| format!("{}\t{}\t{}\t{}\t{}", n.identifier, n.terminal_id, n.sound, n.title, if n.body.is_empty() { "-" } else { &n.body }))
                        .collect(),
                    _ => Vec::new(),
                };
                reply_text(&lines.join("\n"));
            }
            ["notifications-removed"] => {
                let lines: &[String] = match &self.notifications {
                    Notifications::Control { removed, .. } => removed,
                    _ => &[],
                };
                reply_text(&lines.join("\n"));
            }
            ["notify-click", id] => match id.parse::<u32>() {
                Ok(id) => {
                    self.notification_clicked(view, Some(id));
                    reply(Ok(()));
                }
                Err(_) => reply(Err(format!("not a terminal id: {id}"))),
            },
            ["forwarded"] => reply_text(&self.forwarded.to_string()),
            ["notify-refreshed"] => match &self.notifications {
                Notifications::Control { refreshed, .. } => reply_text(&refreshed.to_string()),
                _ => reply(Err("notifications are unavailable".into())),
            },
            ["notify-auth"] => reply_text(match self.notifications.auth() {
                None => "unavailable",
                Some(Auth::NotAsked) => "not-asked",
                Some(Auth::Asking) => "asking",
                Some(Auth::Granted) => "granted",
                Some(Auth::Denied) => "denied",
            }),
            ["notify-auth", state @ ("granted" | "denied")] => match &mut self.notifications {
                Notifications::Control { auth, .. } => {
                    *auth = if *state == "granted" { Auth::Granted } else { Auth::Denied };
                    reply(Ok(()));
                }
                _ => reply(Err("notifications are unavailable".into())),
            },
            ["badge"] => reply_text(&if self.badge > 0 { self.badge.to_string() } else { String::new() }),
            ["text-cursor"] => reply_text(&view.text_cursor().map(|pixels| pixels.to_string()).join(" ")),
            ["pointer"] => reply_text(match self.pointer {
                Pointer::Arrow => "arrow",
                Pointer::Text => "text",
                Pointer::ResizeAcross => "resize-across",
                Pointer::ResizeDown => "resize-down",
                Pointer::Link => "link",
            }),
            ["appearance", look @ ("light" | "dark" | "system")] => {
                let dark = match *look {
                    "system" => None,
                    look => Some(look == "dark"),
                };
                reply(self.app.set_appearance(dark));
            }
            // Turns a working Agent's arc as the clock goes, or stills it.
            ["animate", how @ ("on" | "off")] => {
                self.turning = *how == "on";
                view.request_frame();
                reply(Ok(()));
            }
            // Stills it at a step of its turn.
            ["spin", step] => match step.parse::<u8>() {
                Ok(step) => {
                    self.stilled = step;
                    view.request_frame();
                    reply(Ok(()));
                }
                Err(_) => reply(Err(format!("not a step: {step}"))),
            },
            ["theme", rest @ ..] if !rest.is_empty() => {
                let name = rest.join(" ");
                match Theme::named(&name) {
                    Some(theme) => {
                        self.theme = theme;
                        view.request_frame();
                        reply(Ok(()));
                    }
                    None => reply(Err(format!("no theme {name}: {}", super::theme::available_names().join(", ")))),
                }
            }
            _ => reply(Err(format!("unknown control: {line}"))),
        }
    }
}

/// A press and a release of a button: `button` 0 (the default) for the
/// left one, 1 the right, 2 the middle; then `shift` or `command` to hold
/// that key.
fn click(view: View, x: &str, y: &str, rest: &[&str]) -> Result<(), String> {
    let button = rest.first().map_or(Ok(0), |b| number(b))?;
    let held = held(rest.get(1).copied())?;
    for kind in [MouseKind::Down, MouseKind::Up] {
        view.mouse(kind, button, number(x)?, number(y)?, held, 1)?;
    }
    Ok(())
}

fn number<T: std::str::FromStr>(word: &str) -> Result<T, String> {
    word.parse().map_err(|_| format!("not a number: {word}"))
}

/// The modifiers held during this mouse event.
fn held(name: Option<&str>) -> Result<usize, String> {
    match name {
        None => Ok(0),
        Some("shift") => Ok(modifiers::SHIFT),
        Some("control") => Ok(modifiers::CONTROL),
        Some("command") => Ok(modifiers::COMMAND),
        Some("command+shift") => Ok(modifiers::COMMAND | modifiers::SHIFT),
        Some(other) => Err(format!("not a key to hold: {other}")),
    }
}

/// A mouse event: `kind`, `button`, where, then how many clicks (1 if
/// left out) and the key held.
fn mouse_control(view: View, kind: &str, button: &str, x: &str, y: &str, rest: &[&str]) -> Result<(), String> {
    let clicks = rest.first().copied().unwrap_or("1");
    let held = held(rest.get(1).copied())?;
    let kind = match kind {
        "down" => MouseKind::Down,
        "up" => MouseKind::Up,
        "drag" => MouseKind::Dragged,
        "move" => MouseKind::Moved,
        _ => return Err(format!("not a mouse event: {kind}")),
    };
    view.mouse(kind, number(button)?, number(x)?, number(y)?, held, number(clicks)?)
}

/// The command a key is the shortcut of, by its place on the keyboard: the
/// menu misses some where a layout types another character there.
fn shortcut_of(key: &native::Key) -> Option<Command> {
    use modifiers::{COMMAND, CONTROL, OPTION, SHIFT};
    const TERMINALS: [Command; 9] = [
        Command::Terminal1, Command::Terminal2, Command::Terminal3,
        Command::Terminal4, Command::Terminal5, Command::Terminal6,
        Command::Terminal7, Command::Terminal8, Command::LastTerminal,
    ];
    Some(match (key.modifiers & (SHIFT | CONTROL | OPTION | COMMAND), key.code) {
        (COMMAND, code) if let Some(place) = DIGITS.iter().position(|&digit| digit == code) => TERMINALS[place],
        (held, 0x11) if held == COMMAND | OPTION => Command::NewHelper,
        (held, 0x26) if held == COMMAND | OPTION => Command::Workspaces,
        (held, 0x22) if held == COMMAND | OPTION => Command::AgentInbox,
        (COMMAND, 0x1f) => Command::OpenFile,
        (held, 0x1f) if held == COMMAND | OPTION => Command::OpenFolder,
        (held, 0x05) if held == COMMAND | OPTION => Command::Review,
        (CONTROL, TAB) => Command::NextTerminal,
        (held, TAB) if held == CONTROL | SHIFT => Command::PreviousTerminal,
        (held, RIGHT_BRACKET) if held == COMMAND | SHIFT => Command::NextTerminal,
        (held, LEFT_BRACKET) if held == COMMAND | SHIFT => Command::PreviousTerminal,
        (COMMAND, RIGHT_BRACKET) => Command::NextPane,
        (COMMAND, LEFT_BRACKET) => Command::PreviousPane,
        (held, LEFT) if held == COMMAND | OPTION => Command::PaneLeft,
        (held, RIGHT) if held == COMMAND | OPTION => Command::PaneRight,
        (held, UP) if held == COMMAND | OPTION => Command::PaneUp,
        (held, DOWN) if held == COMMAND | OPTION => Command::PaneDown,
        (held, RETURN | ENTER) if held == COMMAND | SHIFT => Command::ZoomPane,
        (held, LEFT_BRACKET) if held == COMMAND | OPTION => Command::NavigateBack,
        (held, LEFT) if held == CONTROL | COMMAND => Command::DividerLeft,
        (held, RIGHT) if held == CONTROL | COMMAND => Command::DividerRight,
        (held, UP) if held == CONTROL | COMMAND => Command::DividerUp,
        (held, DOWN) if held == CONTROL | COMMAND => Command::DividerDown,
        (held, EQUAL) if held == CONTROL | COMMAND => Command::BalanceSplit,
        (held, RIGHT_BRACKET) if held == COMMAND | OPTION => Command::NavigateForward,
        _ => return None,
    })
}

/// A key as AppKit would hand it to the view: `down`, `repeat`, `up`, or
/// `flags` for a modifier key; its virtual key code and modifier flags, in
/// hexadecimal; and what it types with them, with none, and with Shift
/// alone, as UTF-8 in hexadecimal, `-` for nothing.
fn key_control(view: View, kind: &str, code: &str, held: &str, texts: [&str; 3]) -> Result<(), String> {
    view.key(&parsed_key(kind, code, held, texts)?)
}

/// A key as the control channel gives it: its kind, its virtual key code
/// and the modifier flags held, in hexadecimal; what it types with them,
/// with none and with Shift alone, as UTF-8 in hexadecimal, `-` for none.
fn parsed_key(kind: &str, code: &str, held: &str, [characters, base, shifted]: [&str; 3]) -> Result<native::Key, String> {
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
    Ok(native::Key { kind: Some(kind), code, modifiers: hex(held)? as usize, characters, base, shifted, repeat, ..native::Key::default() })
}

/// The card that tells what setting up the agents did, or with nothing
/// to change what stands: why what could not be done could not be, the
/// file as the user would write it; then what the user is to know.
fn set_up(done: Result<agents::Report, String>) -> HookCard {
    match done {
        Ok(report) => {
            let failed = report.rows.iter().filter_map(|row| Some(format!("cannot change {}: {}", from_home(&row.path), row.problem.as_ref()?)));
            let hooks = report.rows.iter().any(|row| row.hook);
            HookCard::set_up(failed.collect(), report.notes, report.found, hooks)
        }
        Err(why) => HookCard::set_up(vec![why], Vec::new(), true, true),
    }
}

/// A path as the user would write it: from `~` in their home folder.
fn from_home(path: &Path) -> String {
    let home = std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_absolute() && home.parent().is_some());
    match home.as_deref().and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if !rest.as_os_str().is_empty() => format!("~/{}", rest.display()),
        _ => path.display().to_string(),
    }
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

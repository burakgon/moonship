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

mod adopting;
mod computers;
mod previews;
mod navigation;
mod menu;
mod handing;
mod files;
mod documents;
mod explorer;
mod devices;
mod projects;
mod shipping;
mod starting;
mod begins;
mod given;
mod copying;
mod new_work;
mod dropping;
mod failure_bar;
mod port_line;
mod asked_lines;
mod find_card;
mod finding;
mod agent_picker;
mod agent_chosen;
mod agents_card;
mod updates_card;
mod elsewhere;
mod tasks_page;
mod middle;
mod bar_account;
mod pull_tabs;
mod pulls_page;
mod named_rows;
mod named_in_chat;
mod naming;
mod of_message;
mod projects_page;
mod usage_popover;
mod awake_card;
mod abreast;
mod resuming;
mod upkeep;
mod removing;
mod link;
pub mod linked;
mod other_agent;
mod sleeping;
mod links;
mod confirm;
mod closing;
mod forms;
mod quit;
mod notes;
mod typing;
mod setting_card;
mod pages;
mod computer_pages;
mod floating;
mod reading;
mod actions;
mod pull_marks;
mod pull_page;
mod writer;
mod slash;
mod mcp_more;
mod parity;
mod takeback;
mod carried;
mod crossing;
mod shortcut_card;
mod notes_menu;
mod carry_on;
mod tidying;
mod welcome;
mod voice;
mod aloud;
mod browser_more;
mod page_profile;
mod profiles_there;
mod said_sign;
mod saying;
mod sent_notes;
mod forward;
mod network;
mod allowing;
mod phones;
mod hands;
mod temp;
mod arriving;
mod to_resume;
mod turning;
mod unfit;
mod drawn;
mod page_split;
mod project_flags;
mod repositories;
mod row_menu;
mod again;
mod ended;
mod own;
mod parts;
mod apart;
mod roads;
mod snapping;
mod onward;
mod sending;
mod talked;
mod unread;
mod kept;
mod behind;
mod recents;
mod row_drops;
mod teams;
mod cut;
mod called;
mod heard;
mod kin;
mod round;

pub(super) use parts::Part;
use std::borrow::Cow;
use std::cell::{Cell, OnceCell};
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
use super::find_bar::FindBar;
use super::naming::{Field, Named, Prompt};
use super::changes::{Changes, Home, Notebooks, Outcome};
use super::trail::Trail;
use navigation::{Spot, Standing};
use super::connection::Connection;
use super::setting_up::SettingUp;
use super::icons;
use super::mcp_page::Show;
use super::settings_screen::SettingsScreen;
use super::sounds::Player;
use super::updater::{self, Stage, Updater};
use super::glyphs::{Glyphs, Size, Style};
use super::menus::{self, Command};
use super::pane::{self, Ask, Asker, Copied, Marked, Pane, lock};
use super::renderer::{Align, Mark, Renderer};
use super::sidebar::{self, Bar, Button, Divider, Rect, Tab};
use super::theme::{DARK, LIGHT, Theme};
use super::windows::{self, Role};
use super::SCALE;
use crate::layout::Side;
use crate::settings::{self, FONT_SIZES, Settings};
use crate::{agents, cli};
use crate::wire::{self, Reply, Request};

/// Control lines not yet obeyed.
type Controls = Arc<Mutex<VecDeque<String>>>;

/// The user's default that keeps the Sidebar put away, and the View
/// menu's item's titles for what it does next.
const PANEL_HIDDEN: &str = "InspectorHidden";
const PANEL_OPEN: &str = "InspectorOpen";
const REVIEW_SPLIT: &str = "ReviewSplit";
const SIDEBAR_HIDDEN: &str = "SidebarHidden";

/// The user's default that keeps how wide the Sidebar's edge made it, in
/// points, as Rex keeps its.
const SIDEBAR_WIDTH: &str = "SidebarWidth";
const PANEL_WIDTH: &str = "InspectorWidth";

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
const APP_SIZE: (f64, f64) = (1280.0, 800.0);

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

/// There is no window, and `why` is said. Where no screen was reached, as from a
/// shell that outlived the one it was begun under, that is no matter of what an
/// App opens with, nor of its version. All else may be: the browser is in it by
/// then.
#[cfg(target_os = "linux")]
fn opens_none(why: &str) {
    if why == desktop::window::NO_SCREEN {
        super::plain::leaves();
        crate::update::back::leaves(false);
    }
}

/// How long the App waits with its window for the tabs: a person who sees
/// nothing for longer presses again.
const FIRST_PICTURE: Duration = Duration::from_millis(1500);

/// The App: the Sidebar and the Main area, until the window is closed.
pub fn run_app(mode: Mode) -> Result<(), String> {
    let control = mode != Mode::Normal;
    // Finder installs and manual replacements do not run the updater.
    let connection = Connection::new(crate::bridge::selected().cloned(), false);
    let remote = connection.remote();
    // One that ended twice as it opened does without what may be what ends it,
    // and says so in its middle (ADR-0097).
    let plain = super::plain::is();
    if !control && !remote {
        // Codex is asked for that, and a login shell: nothing waits for it.
        std::thread::spawn(crate::mcp_list::written::freshen);
    }
    // Before a Core leaves the first files of a new user: whether this is
    // a person's first start, which shows the Welcome page.
    welcome::first_start(super::welcome::state::at_start(control, remote));
    super::releases::begin();
    // Opening the App starts Moonship, if it is not running, and brings back
    // the Terminals of before a reboot, if they wait to be: beside the window,
    // which opens whatever is the matter with either (ADR-0094). As a rule
    // both are done before its first picture, which has the tabs then.
    connection.brings_tabs_back();
    let writer = {
        let (opens, opened) = mpsc::channel();
        let route = connection.clone();
        std::thread::spawn(move || route.begins(|core| drop(opens.send(core))));
        // Nobody takes one that comes after this: it ends as it is handed over,
        // and there is another one with each time that the tabs are refused.
        opened.recv_timeout(FIRST_PICTURE).ok().flatten()
    };
    // On a full disk the other computers wait for room too.
    if !remote && !plain && !connection.no_room() {
        crate::bridge::renew();
    }
    let told = sidebar::Shared::default();
    let mut bar = Bar::new(told.clone());
    bar.away = connection.remote();
    (bar.plain, bar.bare, bar.anew) = (plain, super::plain::bare(), crate::update::running_bundle().is_some());
    // Put away as it was left, as Rex keeps it; never in a test, which
    // must leave the user's defaults alone.
    if !control {
        bar.hide(native::remembered(SIDEBAR_HIDDEN));
        bar.panel_open = match (native::remembered(PANEL_HIDDEN), native::remembered(PANEL_OPEN)) {
            (true, _) => Some(false),
            (false, open) => open.then_some(true),
        };
        if let Some(width) = native::remembered_number(PANEL_WIDTH).filter(|w| w.is_finite()) {
            bar.panel_width = Bar::remembered_panel(width);
        }
        if let Some(width) = native::remembered_number(SIDEBAR_WIDTH) {
            bar.set_width(width);
        }
    }
    bar.drawers_as_before();
    if !remote
        && !plain
        && let Err(reason) = desktop::browser::prepare()
    {
        eprintln!("moonship: browser initialization failed: {reason}");
    }
    let opened = open(mode, APP_SIZE, Role::Main, writer, connection.clone(), Some(bar), |_, _, _| Vec::new());
    #[cfg(target_os = "linux")]
    let opened = opened.inspect_err(|why| opens_none(why));
    let (window, app, waker, controls) = opened?;
    // The Dock's menu, and folders given to the App from outside it; the
    // App comes forward for them, unless a test drives it. Without either, or
    // without the browser, there is a window still.
    let lacks = |what: &str, done: Result<(), String>| done.unwrap_or_else(|reason| eprintln!("moonship: {what}: {reason}"));
    lacks("the Dock has no menu, and folders do not open in the App", window.view().serve(&menus::DOCK, !control));
    if desktop::browser::available() {
        let bind = match mode {
            Mode::Normal => "bind",
            Mode::Control => "bind-test",
            Mode::WindowInput => "bind-window-test",
        };
        lacks("the window has no browser", window.view().browser(bind).map(drop));
        let (light, dark) = windows::settings().theme;
        let _ = window.view().browser(&pages::paints(if app.dark().unwrap_or(true) { &dark } else { &light }));
        #[cfg(target_os = "linux")]
        let _ = window.view().browser(&super::shortcuts::for_pages(&super::shortcuts::now()));
        if let Err(reason) = crate::browser::listen() {
            eprintln!("moonship: browser control unavailable: {reason}");
        }
    }
    #[cfg(target_os = "linux")]
    if let Err(reason) = crate::picture::listen({
        let waker = waker.clone();
        move || waker.wake()
    }) {
        eprintln!("moonship: moonship picture goes to no window of this one: {reason}");
    }
    if !plain {
        windows::come_back(connection.name());
        crate::crash::if_asked("app-whole");
    }
    let line = connection.line(&waker);
    std::thread::spawn(move || sidebar::follow(&told, &line));
    if control {
        if mode == Mode::WindowInput {
            window.show();
        }
        std::thread::spawn(move || read_controls(&controls, &waker));
    } else {
        // Where it was left, as Ghostty's and Rex's open; never in a test,
        // which must leave the user's defaults alone.
        lacks("the window does not stand where it was left", window.remember_frame(&apart::frame_name("local", &sidebar::Holds::Everything)).map(drop));
        window.show();
        #[cfg(target_os = "macos")]
        if !remote && notify::is_app_bundle(BUNDLE_ID)
            && let Err(reason) = crate::bridge::installation()
                .map_err(|error| error.to_string())
                .and_then(|id| desktop::direct::launch(&id))
                .and_then(|()| crate::road::shows_screens())
        {
            eprintln!("moonship: Direct unavailable: {reason}");
        }
    }
    app.run();
    #[cfg(target_os = "macos")]
    desktop::direct::shutdown();
    windows::end();
    drop(window);
    // What was kept since the quit waited for the disk.
    super::kept::settle();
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
    let (window, app, waker, controls) = open(mode, size, Role::One, Some(writer), connection, None, panes)?;
    let reader = waker.clone();
    std::thread::spawn(move || pane::read(Some(stream), id, &reading, &reader));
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
/// Core what it is asked to on `writer`, or on the next line there is; the
/// window does not show yet. What there is once in the program begins with its
/// first window: one of its own has that from there.
fn open(
    mode: Mode,
    size: (f64, f64),
    role: Role,
    writer: Option<UnixStream>,
    connection: Connection,
    bar: Option<Bar>,
    panes: impl FnOnce(mpsc::Sender<Ask>, (usize, usize), f64) -> Vec<Pane>,
) -> Result<(Window, App, Waker, Controls), String> {
    let control = mode != Mode::Normal;
    let begins = role != Role::Own;
    let app = match windows::app() {
        Some(app) => app,
        // A window of a test that macOS refuses to be without a place in the
        // Dock never begins, and its test starts another: by this it knows.
        None if mode == Mode::Control => App::new(Policy::Prohibited).unwrap_or_else(|reason| {
            eprintln!("moonship: {reason}");
            std::process::exit(75)
        }),
        None => App::new(Policy::Regular)?,
    };
    let hidden = bar.as_ref().is_some_and(Bar::hidden);
    if control && begins {
        // Tests must not hang on the user's appearance: the App's stands in
        // for the system's, dark until told otherwise.
        app.set_appearance(Some(true))?;
    }
    // What the settings hold, taken before they are read: their watcher
    // begins from it, so that what is saved while the App opens, before it
    // watches anything, is not lost between the two.
    let watched = settings::path().filter(|_| begins).map(|path| {
        let seen = settings::snapshot(&path);
        (path, seen)
    });
    let (settings, problems) = if begins { read_settings(&Settings::default()).unwrap_or_default() } else { (windows::settings(), Vec::new()) };
    super::talk::set_widest(settings.chat_width);
    super::talk::set_card(settings.about_card);
    super::talk::set_reading(&settings);
    super::talk::set_send_with(settings.send_with);
    let bar = bar.map(|mut bar| {
        bar.foot.on = settings.bar && begins;
        bar.named.shown = settings.sidebar_rows;
        bar.named.used = super::sidebar::named::used();
        bar
    });
    for kind in ["notes", "forms", super::shipping::WORDS].into_iter().filter(|_| begins) {
        super::kept::tidy(kind);
    }
    // What was typed in files and the notes on them go by age only where
    // their file is gone: looked at off the window's thread, as a disk
    // that hangs never keeps the window from opening.
    let _ = begins.then(|| std::thread::Builder::new().name("kept-tidy".into()).spawn(super::files::tidy_kept));
    let dark = app.dark()?;
    let renderer = Renderer::new()?;
    let device = renderer.device().clone();
    let glyphs = Glyphs::new(settings.terminal_font()?, SCALE);
    let fixed = fixed(&settings);
    let (requests, queue) = mpsc::channel();
    let controls = Controls::default();
    let reload = Arc::new(AtomicBool::new(false));
    let forwarded = Arc::new(AtomicBool::new(false));
    let with_bar = bar.is_some();
    let remembered = SettingsScreen::remembered(&settings, (LIGHT, DARK));
    super::talk::code::recall(control);
    // Tests see the first look at once.
    let first = if control { Duration::from_millis(300) } else { updater::FIRST };
    let (updater, worker) =
        (role == Role::Main && crate::bridge::selected().is_none()).then(|| Updater::new(crate::updates::itself::Itself::now().moonship, first)).flatten().unzip();
    // Only what the App runs from as a bundle can be opened anew.
    let again = updater.as_ref().map(|_| again::Again::at_start()).unwrap_or_default();
    let came_back = !control && updater.is_some() && !super::plain::is() && crate::crash::came_back();
    let option = settings.option;
    let keymap = Rc::new(super::shortcuts::of_settings(&settings));
    let applied = settings.clone();
    // Decided once at launch from NSBundle.mainBundle: only a real Moonship.app
    // bundle uses UserNotifications, and control mode records without touching it.
    let in_bundle = role == Role::Main && notify::is_app_bundle(BUNDLE_ID);
    let (notifications, notify_slot) = match (in_bundle, control) {
        (true, false) => {
            let slot = Rc::new(OnceCell::new());
            (Notifications::Real(slot.clone()), Some(slot))
        }
        (true, true) => (Notifications::Control { auth: Auth::NotAsked, posted: Vec::new(), removed: Vec::new(), refreshed: 0 }, None),
        (false, _) => (Notifications::Unavailable, None),
    };
    let viewer = Viewer {
        fleet: computers::Fleet::new(bar.as_ref().is_some_and(|bar| bar.plain)),
        lost: None,
        unreached: Default::default(),
        connection: connection.clone(),
        panes: panes(requests.clone(), glyphs.cell, glyphs.scale),
        zoomed: 0.0,
        focused: 0,
        bar,
        requests,
        size: (0, 0),
        pressed: None,
        find_card: Default::default(),
        held: None,
        carried_row: None,
        key: false,
        // Control mode never puts its window on screen, so assume visible
        // until `visible off` simulates hiding/minimization.
        visible: control,
        heard: None,
        hands: Default::default(),
        away: false,
        pointer: Pointer::Arrow,
        link: None,
        named: None,
        pointed: None,
        links_opened: Vec::new(),
        shifted: false,
        moves: Vec::new(),
        told_defaults: Vec::new(),
        alerts: Alerts::default(),
        showing_identity: false,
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
        forward: forwarded.clone(),
        problems,
        remembered,
        screen: None,
        over_settings: None,
        told: false,
        upkeep: Default::default(),
        confirmation: None,
        closings: Default::default(),
        floating: Default::default(),
        takeback: Default::default(),
        notes: None,
        finding: None,
        beyond: Default::default(),
        agent_picker: None,
        agents_card: None,
        updates_card: updates_card::UpdatesCard::default(),
        signing_in: None,
        sign_in_held: false,
        tasks_page: None,
        pulls: Default::default(),
        pulls_page: None,
        pulls_begun: Vec::new(),
        projects_page: None,
        usage_popover: None,
        awake_card: None,
        filled: false,
        comparing: None,
        kept_one: Vec::new(),
        desk: Default::default(),
        tidying: Default::default(),
        sought: None,
        naming: Default::default(),
        sleeping: Default::default(),
        carry: Default::default(),
        asked_over: Default::default(),
        linked: None,
        secure_previews: false,
        renaming: None,
        trail: Trail::default(),
        context: None,
        elsewhere: None,
        browser_more: Default::default(),
        mcp_page: Default::default(),
        offers: Default::default(),
        webs: super::webs::Webs::new(control),
        titled: String::new(),
        split_titled: page_split::SPLITS,
        windows_unfit: None,
        secured: false,
        setting_up: None,
        computers: None,
        computer_draft: None,
        network: network::Network::default(),
        left_pages: Vec::new(),
        explorer: Default::default(),
        devices: Default::default(),
        project_actions: Default::default(),
        arriving: Default::default(),
        files: None,
        editors: Default::default(),
        recent_files: Default::default(),
        changes: None,
        shipping: Default::default(),
        starting: Default::default(),
        to_resume: Default::default(),
        repositories: Default::default(),
        given: Default::default(),
        copying: None,
        kept: Default::default(),
        behind: Default::default(),
        recents: Default::default(),
        row_drops: Default::default(),
        saving: None,
        sign_due: Default::default(),
        dropping: Default::default(),
        snapping: Default::default(),
        stopping: None,
        helpers: Default::default(),
        talks: Default::default(),
        hearing: Default::default(),
        teams: Default::default(),
        cut_offs: Default::default(),
        called: Default::default(),
        exporting: Default::default(),
        voice: Default::default(),
        reader: Default::default(),
        voice_remote: None,
        notebooks: Notebooks::default(),
        review_split: !control && native::remembered(REVIEW_SPLIT),
        pull_request: None,
        pull_requests: Vec::new(),
        pull_page: None,
        pull_pages: Vec::new(),
        pull_focus: false,
        missed: false,
        still: false,
        commit_writing: Vec::new(),
        writer_tip: false,
        pull_marks: Default::default(),
        foregrounds: Vec::new(),
        copied: Arc::default(),
        opened: None,
        app,
        control,
        controls: controls.clone(),
        capture: None,
        marked: (String::new(), 0),
        half_made: false,
        middle_pressed: false,
        pull_held: false,
        copy_wanted: false,
        sent_notes: None,
        stats: Stats::default(),
        // Tests see it still, as they see each frame they ask for.
        turning: !control,
        stilled: 0,
        turned: Instant::now(),
        next_step: None,
        led_on: None,
        updater,
        adopts: Default::default(),
        relaunched: None,
        again,
        ended: Default::default(),
        asking: Default::default(),
        foot_of: None,
        looking: Default::default(),
        task_rows: Default::default(),
        look: None,
        updates: Default::default(),
        writing: Default::default(),
        welcome: welcome::at_first_start(),
        role,
        came_back,
        regained: false,
        gave_front: false,
        among: Default::default(),
        typed: Vec::new(),
        closed: false,
        keymap: keymap.clone(),
        own: Default::default(),
    };
    #[cfg(target_os = "linux")]
    let commands = (!viewer.connection.remote(), viewer.updater.is_some());
    let window = Window::new("Moonship", size, &device, control, role != Role::One, Box::new(viewer))?;
    if begins {
        // Never remembered for a test, which must leave the user's
        // defaults alone.
        windows::begin(app, window.view(), applied, !control && native::remembered(SECURE_KEYBOARD));
    }
    #[cfg(target_os = "linux")]
    window.view().set_desktop_commands(commands.0, commands.1);
    window.set_appearance(fixed)?;
    window.view().set_menus(&keymap.menus(if with_bar { &menus::APP } else { &menus::ONE }))?;
    super::shortcuts::set(keymap);
    window.view().set_option(option);
    if hidden {
        window.view().retitle(Command::ToggleSidebar as isize, SHOW_SIDEBAR)?;
    }
    if windows::secure() {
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
    let waker = window.view().own_waker();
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
    // Where an update was put in place and its Handoff failed, this
    // computer's Core still runs the version before: the App asks it again
    // as it starts, off the window's thread (0.29).
    if role == Role::Main && !connection.remote() {
        let (woken, route) = (waker.clone(), connection.clone());
        let _ = std::thread::Builder::new().name("core-forward".into()).spawn(move || {
            route.wait_for_tabs();
            forward::ask(&forwarded, &route, &woken);
        });
    }
    // An answer can be for what goes on in another window by then.
    let replies = window.view().waker();
    std::thread::spawn(move || write_to(&connection, writer, &queue, || replies.wake()));
    if let Some((path, seen)) = watched {
        let saved = waker.clone();
        std::thread::spawn(move || {
            let changed = || {
                reload.store(true, Ordering::Release);
                saved.wake();
            };
            settings::watch(&path, seen, changed)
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

/// `write` to the Core of a computer, on `writer` or else on the next line
/// there is, for as long as there is a way to it.
fn write_to(connection: &Connection, writer: Option<UnixStream>, queue: &mpsc::Receiver<Ask>, wake: impl Fn()) {
    let next = || connection.reconnect(|| true).map(|line| connection.patient(line));
    if let Some(first) = writer.map(|line| connection.patient(line)).or_else(next) {
        write(first, queue, connection.remote(), next, wake);
    }
}

/// Whether a Core may be told this once more, where its answer was lost and
/// nobody knows whether it was done: what asks, and what leaves everything as
/// the first time did. Typed twice, or opened twice, is never what a person
/// wanted.
fn told_twice(request: &Request) -> bool {
    match request {
        // A notice would come twice, and all else there says how it is to be.
        Request::List(words) => words.first().is_none_or(|first| first != "notify"),
        _ => matches!(
            request,
            Request::Resize { .. }
                | Request::Present { .. }
                | Request::Focus { .. }
                | Request::Focused { .. }
                | Request::Pin { .. }
                | Request::Rename { .. }
                | Request::Close { .. }
                | Request::CloseWith { .. }
                | Request::Tab { .. }
                | Request::Move { .. }
                | Request::Join { .. }
                | Request::Divide { .. }
                | Request::Balance { .. }
                | Request::Scrollback { .. }
                | Request::Find { .. }
                | Request::CopyMove { .. }
                | Request::CopyFind { .. }
                | Request::CopyText { .. }
                | Request::Text { .. }
                | Request::Foreground { .. }
        ),
    }
}

/// How often a request may break the line that it was sent on: with one that
/// always does a Core would end for as long as somebody asks it again.
const BREAKS: u32 = 3;

/// A tab was asked for, and nobody knows whether it opened.
pub(super) const UNCONFIRMED: &str = "Could not confirm the new tab. If it opened, it is in the list.";

/// Reads the answers to what was typed. Whether all of them came.
fn drained(stream: &mut impl io::Read, outstanding: &mut u32) -> bool {
    (0..std::mem::take(outstanding)).all(|_| wire::receive(stream, 4096).is_ok())
}

/// Sends requests to the Core in order, each after the last is answered,
/// and passes on what the Core answers to the Pane that asked. When the
/// Core crashes, asks the one the Keeper starts next, as often as it takes;
/// but what was typed and may have reached the Core that crashed is never
/// typed twice, and nothing else is done twice that one of them may have done.
fn write<Line: io::Read + io::Write>(
    mut stream: Line,
    queue: &mpsc::Receiver<Ask>,
    remote: bool,
    mut reconnect: impl FnMut() -> Option<Line>,
    wake: impl Fn(),
) {
    let mut waiting: VecDeque<Ask> = VecDeque::new();
    let mut outstanding = 0;
    // Old Cores answer an unknown request with a failure. Old Bridges
    // close just that channel. Learn this once per writer, before typing.
    let mut supports_present = None;
    'requests: loop {
        if waiting.is_empty() {
            let ask = match outstanding {
                0 => queue.recv().map_err(mpsc::RecvTimeoutError::from),
                // A key is not kept waiting by the answer to the one before.
                // Once nobody types these are waited for too: where none
                // comes, the window tells it.
                _ => queue.recv_timeout(Duration::from_secs(1)),
            };
            match ask {
                Ok(ask) => waiting.push_back(ask),
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if !drained(&mut stream, &mut outstanding) {
                        let Some(next) = reconnect() else { return };
                        stream = next;
                    }
                    continue;
                }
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
            || matches!(&asker,Some(Asker::Input(live,seq)) if lock(live).takes(*seq));
        if typing && !still_current() {
            continue;
        }
        if (!typing || outstanding >= 64) && !drained(&mut stream, &mut outstanding) {
            let Some(next) = reconnect() else { return };
            stream = next;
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
        // alive across successive cuts, however many. Once a complete frame
        // was sent, only what may be told twice is.
        let (mut broke, mut pause) = (0, Duration::ZERO);
        let reply = loop {
            let sent = match exchange(&mut stream, &frame) {
                Ok(reply) => break reply,
                Err(sent) => sent,
            };
            broke += u32::from(sent);
            std::thread::sleep(pause);
            pause = (2 * pause).clamp(Duration::from_millis(20), Duration::from_secs(1));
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
            if sent && (!told_twice(&request) || broke == BREAKS) {
                if let Some(Asker::Opened(answer)) = asker {
                    let _ = answer.send(Err(UNCONFIRMED.to_owned()));
                }
                wake();
                continue 'requests;
            }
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
            // One of before 0.42 looks at every Pane it opens beside another.
            Request::Beside { id, side, argv, cwd, env, focus: false }
                if matches!(Reply::decode(&reply), Some(Reply::Failed { reason }) if reason.ends_with("no such side")) =>
            {
                waiting.push_front((Request::Beside { id, side, argv, cwd, env, focus: true }, asker));
                continue;
            }
            // A Core of before Panes opened beside opens a Terminal of its own.
            Request::Beside { argv, cwd, env, .. } | Request::Helper { argv, cwd, env, .. } if refused(&reply) => {
                waiting.push_front((Request::Open { argv, cwd, env }, asker));
                continue;
            }
            // One of before 0.41.1 does not know the word for an answer that
            // was seen: it is told by the front, as each was before. Learned
            // anew each time, as it can be handed off to a later one.
            // Nor does each know that somebody looks at what the front is
            // handed on to.
            Request::List(ref words)
                if let [seen, id, _] | [_, id, _, _, seen] = words.as_slice()
                    && matches!(seen.as_str(), "seen" | "looked")
                    && let Ok(id) = id.parse()
                    && matches!(Reply::decode(&reply), Some(Reply::Failed { .. })) =>
            {
                exchange(&mut stream, &Request::Focus { id }.encode()).unwrap_or(reply)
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
            Some(Asker::Opened(answer)) => {
                let result = match Reply::decode(&reply) {
                    Some(Reply::Opened { id }) => Ok(id),
                    Some(Reply::Failed { reason }) => Err(reason),
                    _ => Err(UNCONFIRMED.into()),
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
            Request::Open { argv: vec!["sh".into()], cwd: "/orbit".into(), env: vec![] }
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

/// A Core that takes one frame and ends without an answer, as many of them as
/// are asked for, and then one that answers everything. What each was sent.
#[cfg(test)]
fn written_over(breaks: usize, requests: Vec<(Request, Option<Asker>)>, remote: bool) -> Vec<Vec<Vec<u8>>> {
    use std::net::Shutdown;
    let (mut ours, mut theirs): (Vec<_>, Vec<_>) = (0..=breaks).map(|_| UnixStream::pair().unwrap()).unzip();
    for (at, core) in theirs.iter_mut().enumerate() {
        if at == breaks {
            requests.iter().for_each(|_| wire::send(core, &Reply::Done.encode()).unwrap());
        } else {
            core.shutdown(Shutdown::Write).unwrap();
        }
    }
    let (tx, queue) = mpsc::channel();
    requests.into_iter().for_each(|request| tx.send(request).unwrap());
    drop(tx);
    let first = ours.remove(0);
    let mut next = ours.into_iter();
    write(first, &queue, remote, || next.next(), || {});
    drop(next);
    theirs.iter_mut().map(|core| std::iter::from_fn(|| wire::receive(core, 1 << 20).ok()).collect()).collect()
}

#[test]
fn a_line_that_breaks_twice_costs_no_request_after_it() {
    let resize = || Request::Resize { id: 1, cols: 80, rows: 24, cell: None, colors: None };
    let of = |request: Request| request.encode()[4..].to_vec();
    for remote in [false, true] {
        let sent = written_over(2, vec![(resize(), None), (Request::Focus { id: 2 }, None)], remote);
        assert_eq!(sent, [vec![of(resize())], vec![of(resize())], vec![of(resize()), of(Request::Focus { id: 2 })]], "remote: {remote}");
    }
}

#[test]
fn what_opens_or_types_is_told_once_and_whoever_waits_hears_that_nobody_knows() {
    let once: [fn() -> Request; 3] = [
        || Request::Open { argv: vec!["sh".into()], cwd: "/orbit".into(), env: vec![] },
        || Request::Write { id: 1, bytes: b"make clean\n".to_vec() },
        || Request::Clear { id: 1 },
    ];
    let of = |request: Request| request.encode()[4..].to_vec();
    for request in once {
        // What is typed at another computer has an asker of its own.
        for remote in [false, true].into_iter().filter(|remote| !remote || !matches!(request(), Request::Write { .. })) {
            let (answer, answers) = mpsc::channel();
            let sent = written_over(1, vec![(request(), Some(Asker::Opened(answer))), (Request::Focus { id: 2 }, None)], remote);
            assert_eq!(sent, [vec![of(request())], vec![of(Request::Focus { id: 2 })]], "{:?}, remote: {remote}", request());
            assert_eq!(answers.recv().unwrap(), Err(UNCONFIRMED.to_owned()), "{:?}, remote: {remote}", request());
        }
    }
}

#[test]
fn a_key_typed_at_another_computer_waits_for_no_answer_and_all_are_waited_for_once_nobody_types() {
    /// A line that tells when somebody waits for what comes on it.
    struct Heard(UnixStream, mpsc::Sender<()>);
    impl io::Read for Heard {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let _ = self.1.send(());
            self.0.read(buf)
        }
    }
    impl io::Write for Heard {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.write(buf)
        }
        fn flush(&mut self) -> io::Result<()> {
            self.0.flush()
        }
    }
    let (ours, mut theirs) = UnixStream::pair().unwrap();
    let mut answers = theirs.try_clone().unwrap();
    let (live, typed) = pane::there(&ours, Connection::new(None, true));
    let key = |byte: u8| (Request::Write { id: 1, bytes: vec![byte] }, Some(Asker::Input(live.clone(), typed)));
    let ((waits, waited), (tx, queue)) = (mpsc::channel(), mpsc::channel());
    let writer = std::thread::spawn(move || write(Heard(ours, waits), &queue, true, || None, || {}));
    let mut arrives = |byte: u8| {
        tx.send(key(byte)).unwrap();
        assert_eq!(wire::receive(&mut theirs, 1024).unwrap(), key(byte).0.encode()[4..]);
    };
    arrives(b'l');
    arrives(b's');
    assert!(waited.try_recv().is_err());
    waited.recv_timeout(Duration::from_secs(60)).unwrap();
    (0..2).for_each(|_| wire::send(&mut answers, &Reply::Done.encode()).unwrap());
    arrives(b'\n');
    drop(tx);
    writer.join().unwrap();
}

/// A request that ends every Core it reaches: asked for ever, none would live
/// again.
#[test]
fn a_request_that_breaks_every_line_is_given_up_and_the_next_one_is_told() {
    let close = || Request::Close { id: 1, helpers: false };
    let of = |request: Request| request.encode()[4..].to_vec();
    let sent = written_over(BREAKS as usize, vec![(close(), None), (Request::Focus { id: 2 }, None)], false);
    assert_eq!(sent, [vec![vec![of(close())]; BREAKS as usize], vec![vec![of(Request::Focus { id: 2 })]]].concat());
}

/// A path as a shell reads it, one word, as Ghostty writes a file dropped
/// on it (`Ghostty.Shell.escape`): a backslash before each character a
/// shell would take otherwise.
pub(crate) fn shell_escaped(path: &str) -> String {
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
fn exchange(stream: &mut (impl io::Read + io::Write), frame: &[u8]) -> Result<Vec<u8>, bool> {
    wire::send(stream, frame).map_err(|_| false)?;
    wire::receive(stream, wire::MAX_FRAME).map_err(|_| true)
}

/// Passes on the control lines of standard input; its end means quit. The
/// lines of one read are passed on together, to be obeyed in one turn: a
/// test can type before the Core answers what it pressed.
fn read_controls(controls: &Controls, waker: &Waker) {
    let push = |lines: &[u8]| -> bool {
        let mut queue = controls.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for line in lines.split(|&b| b == b'\n') {
            let Ok(line) = std::str::from_utf8(line) else { return false };
            queue.push_back(line.strip_suffix('\r').unwrap_or(line).to_owned());
        }
        true
    };
    let (mut input, mut partial) = (io::stdin().lock(), Vec::new());
    loop {
        let read = match input.fill_buf() {
            Ok([]) => break,
            Ok(read) => read,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        // Only what this read brought is looked at: a line can be a paste
        // of many megabytes.
        let (length, end) = (read.len(), read.iter().rposition(|&b| b == b'\n').map(|end| partial.len() + end));
        partial.extend_from_slice(read);
        input.consume(length);
        let Some(end) = end else { continue };
        let whole: Vec<u8> = partial.drain(..=end).collect();
        let pushed = push(&whole[..end]);
        waker.wake();
        if !pushed {
            partial.clear();
            break;
        }
    }
    if !partial.is_empty() {
        push(&partial);
    }
    controls.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push_back("quit".into());
    waker.wake();
}

/// What a press of the mouse went to: its drags and its release go there
/// too.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Pressed {
    /// A tab, with every Pane in it, or one Pane by the line over it:
    /// where it was pressed; a drag once the pointer has gone far enough
    /// from there.
    Tab { id: u32, at: (f64, f64), dragged: bool, whole: bool },
    Pane(usize),
    /// The card of a find or of copy mode, which a press leaves open, and
    /// what of it was pressed.
    Find(Option<super::find_bar::Part>),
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
    /// Where the window has nothing but its title bar would: a press there
    /// moves the window.
    Chrome,
}

/// The escape key's code (`kVK_Escape`).
const ESCAPE: u16 = 0x35;
/// Return's, and the keypad's Enter (`kVK_Return`, `kVK_ANSI_KeypadEnter`).
const RETURN: u16 = 0x24;
const ENTER: u16 = 0x4c;

/// The keys that open a link with a press.
pub(super) const LINK_MODIFIERS: usize = if cfg!(target_os = "linux") {
    modifiers::COMMAND | modifiers::CONTROL
} else {
    modifiers::COMMAND
};

/// Tab's key.
const TAB: u16 = 0x30;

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

pub(super) struct Viewer {
    fleet: computers::Fleet,
    connection: Connection,
    /// What is said of it while it is not there yet.
    unreached: link::Unreached,
    /// Since when the computer in front has not answered.
    lost: Option<Instant>,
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
    held: Option<navigation::Held>,
    /// The conversation whose row is held, to be dragged into a message.
    carried_row: Option<named_in_chat::Carried>,
    find_card: find_card::Card,
    /// The window is at the front, taking keys; whether it is on screen (in
    /// control mode, simulated via `visible`); and the Terminal last told that
    /// keys go to it.
    key: bool,
    visible: bool,
    heard: Option<u32>,
    /// Whether somebody is at the window.
    hands: hands::Hands,
    /// Another window took the keys from this one, so none of its Terminals
    /// shows where they would go.
    away: bool,
    /// What the pointer looks like.
    pointer: Pointer,
    /// The link the pointer is over with ⌘ held: its Pane, its number in
    /// the screen the Pane shows, and where it leads.
    link: Option<(usize, Marked, String)>,
    /// What the text there names, as it was looked up last.
    named: Option<links::Named>,
    /// Where the pointer was last, while it is over the view.
    pointed: Option<(f64, f64)>,
    /// The links a ⌘-click would have opened, in control mode, which opens
    /// none.
    links_opened: Vec<String>,
    /// Whether the event at hand is a press, or its release, with Shift
    /// held: the link it opens goes to the other browser (`links`).
    shifted: bool,
    /// In control mode, how many clicks each press that would have moved
    /// the window was, for the control channel's `moves`.
    moves: Vec<usize>,
    /// In control mode, what the user's defaults would have been told, a
    /// line each, for the control channel's `defaults`.
    told_defaults: Vec<String>,
    alerts: Alerts,
    showing_identity: bool,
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
    /// Set once this computer's Core, older than this App as it started,
    /// was handed off to it: what the window read of it is read anew.
    forward: Arc<AtomicBool>,
    /// The lines of the settings file not understood.
    problems: Vec<settings::Problem>,
    /// The settings screen, while it shows; and the light and dark themes
    /// chosen last, for it to come back to from the other alone.
    screen: Option<SettingsScreen>,
    /// The card opened from Settings and drawn over it, which gives
    /// Settings back as it was when it closes.
    over_settings: Option<setting_card::Over>,
    remembered: (Theme, Theme),
    /// The settings file, opened in the text editor: in control mode, only
    /// told.
    opened: Option<PathBuf>,
    /// Whether the Core has told the Sidebar yet.
    told: bool,
    /// The card that asks before a Terminal closes, while it shows; and
    /// what the Core tells of the programs in Terminals to close.
    upkeep: upkeep::Upkeep,
    confirmation: Option<confirm::Asked>,
    closings: closing::Closings,
    floating: floating::Floating,
    takeback: takeback::Taking,
    notes: Option<notes::Panel>,
    /// Search, while it shows.
    finding: Option<super::finder::Finder>,
    beyond: finding::Beyond,
    /// The agent picker, while it shows.
    agent_picker: Option<super::agent_picker::AgentPicker>,
    /// The profiles of each computer, and the forms that change them.
    agents_card: Option<super::agents::Agents>,
    /// The page Updates of Settings, while that shows it.
    updates_card: updates_card::UpdatesCard,
    /// The Terminal of the sign-in its card for another computer shows, and
    /// whether the pointer is held down in it.
    signing_in: Option<elsewhere::SignIn>,
    sign_in_held: bool,
    tasks_page: Option<super::tasks_page::TasksPage>,
    /// The open pull requests of the computer in front, read now and then
    /// for the Sidebar's count, and the page of them (0.30).
    pulls: super::pulls_page::PullList,
    pulls_page: Option<super::pulls_page::PullsPage>,
    /// The workspaces being started on pull requests' branches: what comes
    /// of each, on which computer, and what was asked (0.31).
    pulls_begun: Vec<pulls_page::Begun>,
    /// Each computer's projects, what each is set to, and what can go.
    projects_page: Option<super::projects_page::ProjectsPage>,
    /// Each computer's MCP servers, with what is written there and not kept.
    mcp_page: super::mcp_page::McpPage,
    usage_popover: Option<super::agents::usage::Popover>,
    /// The keep-awake card over the cup (0.31).
    awake_card: Option<awake_card::Awaking>,
    /// A page fills the window, as the last event left it.
    filled: bool,
    /// What several agents made of one task, beside each other, and those
    /// their computers were told to keep.
    comparing: Option<abreast::Comparing>,
    kept_one: Vec<abreast::Kept>,
    /// A project's actions and Open In: what they found and asked.
    desk: actions::Desk,
    /// What is done to keep the list tidy, and the bell's list.
    tidying: tidying::Tidying,
    /// A conversation named in a message that is looked for, to be opened.
    sought: Option<talked::Sought>,
    /// What an "@" names beside files.
    naming: naming::Naming,
    /// Agents that were put to sleep or woken here, and the bars of those
    /// in sight.
    sleeping: sleeping::Sleeping,
    /// What the window says of starts that went to a fallback.
    carry: carry_on::Carry,
    /// The lines over Terminals whose agents ask what only their chats show.
    asked_over: asked_lines::AskedLines,
    linked: Option<previews::Link>,
    secure_previews: bool,
    /// The Terminal being named, while the card that names it shows.
    renaming: Option<Prompt>,
    /// The Terminals keys went to, for Navigate Back and Forward.
    trail: Trail<Spot>,
    /// The menu a right click showed last, in control mode, which shows
    /// none: for the tests to read and choose from.
    context: Option<Vec<MenuItem>>,
    /// What the items of the menu shown last do.
    offers: menu::Offers,
    /// The pages that stand in the chats, as far as they are open here.
    webs: super::webs::Webs,
    /// What the window was last called: after the Terminal with keys.
    titled: String,
    /// The Panes menu calls Split Right and Split Down the tab's moves
    /// while a page is in front (0.31).
    split_titled: page_split::Titles,
    /// Which commands of windows the menu bar was told to leave out.
    windows_unfit: Option<Vec<Command>>,
    /// Whether the keys are held for the App now, as Secure Keyboard Entry
    /// asks: only while this window has them.
    secured: bool,
    /// The card that asks whether to set up the agents of every computer,
    /// and tells how that goes, while it shows.
    setting_up: Option<SettingUp>,
    /// The card of the computers, while it shows, and what was written in
    /// it for a new one and not saved.
    computers: Option<super::computers::Computers>,
    computer_draft: Option<super::computers::Form>,
    /// What is connected with what, as the page of Computers and Phones shows
    /// it.
    network: network::Network,
    /// Pages of Settings that went while a change was on its way.
    left_pages: Vec<setting_card::Left>,
    explorer: explorer::Explorer,
    devices: devices::Devices,
    project_actions: projects::ProjectActions,
    arriving: arriving::Arriving,
    files: Option<Box<super::files::Files>>,
    editors: documents::Editors,
    recent_files: super::files::Recent,
    changes: Option<Changes>,
    shipping: super::shipping::Shipping,
    starting: starting::Starting,
    to_resume: to_resume::ToResume,
    /// What was asked about the Git repositories of a project.
    repositories: repositories::Repositories,
    given: given::Given,
    /// A picture on its way to the clipboard.
    copying: copying::Copying,
    /// A picture that is being kept as a file.
    saving: Option<copying::Saving>,
    /// Conversations asked about, to be copied from or deleted.
    kept: kept::Kept,
    /// What was started behind the page of new work.
    behind: behind::Behind,
    recents: recents::Recents,
    row_drops: row_drops::RowDrops,
    /// When the wake comes that a page whose signs turn asked for.
    sign_due: Cell<Option<Instant>>,
    dropping: dropping::Dropping,
    snapping: snapping::Snapping,
    /// An agent told to stop so that its conversation goes on as a chat.
    stopping: Option<forms::Stopping>,
    /// What the Helpers of the computers shown were asked and ask.
    helpers: super::helpers::Helpers,
    /// The chats of `moonship chat`, drawn in place of their Terminals.
    talks: super::talk::Talks,
    /// What a screen reader hears of the window.
    hearing: heard::Reader,
    /// Who is at work in the conversations whose sub-agents the list shows.
    teams: super::talk::teams::Teams,
    /// The conversations that were cut off, while they are gone on with.
    cut_offs: cut::CutOffs,
    /// Names on their way to conversations, and those being written.
    called: called::Called,
    /// Conversations on their way into a file.
    exporting: Vec<kin::Exporting>,
    /// Talking instead of typing (0.29).
    voice: super::voice::Voice,
    /// What is read aloud (0.52).
    reader: aloud::Reader,
    /// The computer and the service a key typed next is for.
    voice_remote: Option<(String, String)>,
    notebooks: Notebooks,
    /// Diffs are read in two columns.
    review_split: bool,
    /// The card for a pull request, and those closed on their way.
    pull_request: Option<super::pull_request::PullRequest>,
    pull_requests: Vec<super::pull_request::PullRequest>,
    /// The page of a pull request, and those closed, with what was written.
    pull_page: Option<super::pull_page::PullPage>,
    pull_pages: Vec<super::pull_page::PullPage>,
    /// Whether the keys go to the one in front, in its tab, rather than to
    /// the chat beside it (0.31).
    pull_focus: bool,
    /// A press is held that was meant for a button which had just gone from
    /// under it.
    missed: bool,
    /// It draws nothing, as its tests have it: what they are told meanwhile
    /// is not on the screen.
    still: bool,
    /// The agent writing a commit message, one more where what was in
    /// another window came with its own; and whether the pointer's tip over
    /// its button is shown.
    commit_writing: Vec<super::writer::Writing>,
    writer_tip: bool,
    /// What the computer in front noted of its pull requests.
    pull_marks: super::pull_marks::Poll,
    /// For each tab to close, how many Terminals the Core is asked about,
    /// what it has told of them, and the pages that close with them.
    foregrounds: Vec<(Connection, usize, pane::Foregrounds, Vec<u32>)>,
    app: App,
    control: bool,
    /// The other window for a real browser's pages, in a test.
    elsewhere: Option<pages::Elsewhere>,
    /// The browser's profiles, imports, elements and pages' marks.
    browser_more: browser_more::BrowserMore,
    controls: Controls,
    /// Where to write the next frame drawn, for the control channel.
    capture: Option<PathBuf>,
    /// Text an input method is composing, and where its cursor is in it.
    marked: (String, usize),
    /// Whether an input method is composing, in a field or a Terminal.
    half_made: bool,
    /// The last press was in the room of a page in the middle.
    middle_pressed: bool,
    /// The pointer was pressed in a pull request's page and is held still.
    pull_held: bool,
    /// The control channel waits for what Copy copies.
    copy_wanted: bool,
    /// The notes on files an agent was just given, with Undo for a while.
    sent_notes: Option<sent_notes::Sent>,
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
    /// When a message that was sent led on to the agent in front.
    led_on: Option<Instant>,
    /// The updates of the bundle the App runs from, if it is one that
    /// updates (ADR-0007).
    updater: Option<Updater>,
    /// A panic ended the App a moment ago, and it opened again: to be said.
    came_back: bool,
    /// A newer Moonship that a person had put here from elsewhere.
    adopts: adopting::Adopts,
    /// What the App has a helper do once it has quit: the bundle it opens
    /// anew, and the Keeper of another login it ends before.
    relaunched: Option<Vec<std::ffi::OsString>>,
    /// A Core of another login, which the window asks about.
    again: again::Again,
    /// This computer's Keeper, once it ended under this window.
    ended: ended::Ended,
    /// When the bar at the window's bottom last asked what the plans of the
    /// computer in front have left.
    asking: super::foot::Asking,
    /// The computer whose bar was last tended, which is tended again as
    /// another comes in front.
    foot_of: Option<String>,
    /// When it last looked for the servers of the computer in front, and
    /// the look under way.
    looking: super::foot::Looking,
    look: Option<super::servers::Servers>,
    /// The scheduled tasks of the computer in front, as the list's rows of
    /// them and the Scheduled Tasks row read them (0.31).
    pub(super) task_rows: super::task_rows::TaskRows,
    /// What updates agents on each computer, by its name.
    updates: HashMap<String, super::foot::Updates>,
    /// What a chat's field waits for from elsewhere (0.29).
    writing: slash::Writing,
    /// The Welcome page, where it is open.
    welcome: Option<welcome::WelcomeCard>,
    /// What this window is in its program.
    role: Role,
    /// Other windows are open than before: what one closed left behind is
    /// this one's now, once one looks at it.
    regained: bool,
    /// What was in front here went to a window of its own.
    gave_front: bool,
    /// What it has to do with the others besides.
    among: own::Among,
    /// What was typed in another window for Terminals that show here next.
    typed: Vec<(u32, pane::Typed)>,
    /// This window of its own closed, and is still to be taken down.
    closed: bool,
    /// The keys its menus show.
    keymap: Rc<super::shortcuts::Keymap>,
    /// What the parts that draw keep of this window by themselves.
    own: super::windows::Own,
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
    /// How often the bar was tended.
    tended: u64,
}

impl Handler for Viewer {
    fn event(&mut self, view: View, event: Event) {
        crate::update::back::turned();
        let _here = super::windows::enter(&self.own);
        if self.closed || self.still && matches!(event, Event::Frame) {
            return;
        }
        // A quit asked for outside the windows asks about what is not saved
        // as closing the last one does.
        let event = match event {
            Event::Quit if self.asked_to_quit(view) => return,
            Event::Quit => Event::Close,
            // While there are others it closes alone, without a question.
            Event::Close if !windows::alone(view) => return self.close_window(view),
            Event::Reopen => return self.reopened(view),
            Event::Visible(true) | Event::Focus(true) => {
                windows::is_there(view);
                event
            }
            event => event,
        };
        let Some(event) = self.typed_here(view, event).and_then(|event| self.over_drawn(view, event)) else { return };
        if matches!(event, Event::Wake) && (self.showing_identity || self.connection.identity_notice().is_some()) {
            view.request_frame();
        }
        self.note_use(view, &event);
        let looked_at = self.panes.get(self.focused).map(|pane| pane.id);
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
        let became_key = matches!(event, Event::Focus(true)) && !self.key;
        let focus = matches!(event, Event::Focus(_));
        let shown = matches!(event, Event::Visible(true));
        // A prompt can arrive between the wake for the initial blank
        // screen and its frame. The stream coalesces those two wakes.
        let prompt = matches!(event, Event::Frame) && self.waiting_for_prompt();
        if claim_before && !navigating {
            self.claim_size();
        }
        if (claim_before || claim_after) && !matches!(event, Event::Focus(_) | Event::Resized { .. }) {
            self.tell_used();
            windows::used();
        }
        let passive = matches!(&event, Event::Frame | Event::Scroll(_) | Event::Pinch(_) | Event::Left | Event::Copy)
            || matches!(&event, Event::Mouse(m) if m.kind == MouseKind::Moved);
        let press = matches!(&event, Event::Mouse(m) if m.kind == MouseKind::Down);
        let release = matches!(&event, Event::Mouse(m) if m.kind == MouseKind::Up);
        #[cfg(target_os = "linux")]
        if press || matches!(event, Event::Focus(false) | Event::Visible(false) | Event::Close) {
            view.cancel_paste();
        }
        self.hold_list(view, &event);
        self.shifted = matches!(&event, Event::Mouse(m) if matches!(m.kind, MouseKind::Down | MouseKind::Up) && m.modifiers & modifiers::SHIFT != 0);
        // Of a press that did nothing, letting go does nothing either.
        self.missed &= !press;
        self.handle(view, event);
        self.missed |= press && super::page::missed();
        if self.closed {
            return;
        }
        self.said_waits(view);
        if self.awaits(view) {
            return self.tell_sight(view);
        }
        self.tell_page(view);
        self.settle_pages(view);
        self.tend_closing(view);
        if release {
            self.project_actions.pressed_launch = None;
        }
        if wake || prompt {
            self.settle_opening(view);
        }
        if wake {
            self.check_paste_target(view);
            self.settle_stopping(view);
            self.hear_behind(view);
        }
        if !passive {
            if !press {
                self.return_to_document(view);
            }
            self.sync_document_tabs(view);
            if !press {
                self.remember_location();
            }
            self.tend_shipping(view);
        }
        if wake && let Some(bar) = &mut self.bar && self.helpers.sync(view, &self.connection, bar) {
            self.place();
            view.request_frame();
        }
        self.talks.return_waits = self.settings.return_waits;
        self.talks.after_sending = self.settings.after_sending;
        self.talks.opens = self.settings.chosen.opens();
        self.talks.spells = self.settings.chosen.on(crate::settings::Choice::Spelling);
        super::multiline::show_marks(self.settings.chosen.on(crate::settings::Choice::Formats));
        self.talks.in_front = self.in_front(view);
        self.talks.even = self.talks.in_front && self.turning && !native::less_motion();
        if super::talk::set_contrast(self.settings.looks.contrast, native::more_contrast()) {
            view.request_frame();
        }
        self.take_page_quote(view);
        self.take_rows_quote(view);
        if let Some(bar) = &mut self.bar {
            let mut changed = self.talks.show_steps(self.settings.steps, &self.settings.hides) | self.talks.sync(view, &self.connection, bar, wake);
            for pane in &mut self.panes {
                pane.talk = self.talks.covers(&self.connection, bar, pane.id);
                let asleep = bar.sleeps(pane.id);
                changed |= std::mem::replace(&mut pane.asleep, asleep) != asleep;
            }
            let form = bar.selection().and_then(|id| self.talks.forms(&self.connection, bar, id));
            changed |= bar.show_form(form);
            if changed {
                view.request_frame();
            }
        }
        if self.talks.take_closed() {
            self.glyphs.empty();
            view.request_frame();
        }
        self.tend_teams(view);
        self.tend_cut_offs(view);
        self.tend_called(view);
        self.tend_exports(view);
        self.tell_unstarted(view);
        // A picture that was to be opened before it was here.
        self.chat_wants(view);
        // What the chats' answers ask of the window (0.29, taking back).
        self.takeback_answered(view);
        // What a chat's turn or command changed shows in Changes (0.29).
        self.chats_ended(view);
        // What an untouched chat can go on with instead (0.55).
        self.tend_to_resume(view);
        // What the plans have left comes with a wake, and so do the
        // profiles; another computer comes in front with a press.
        if wake || focus || shown || self.foot_of.as_deref().is_some_and(|computer| computer != self.connection.name()) {
            self.tend_foot(view, became_key);
        }
        if wake {
            self.updates_woken(view);
            // What waits until the one before was spoken asked for this wake,
            // and nothing may be drawn by then.
            self.tend_reader(view);
        }
        if claim_after && !navigating {
            self.claim_size();
        }
        self.tend_page_lists(view);
        self.settle_allowing(view);
        self.tend_filled(view);
        let (covered, card) = (self.pages_covered(view), self.allowing_place());
        if let Some(bar) = &mut self.bar {
            bar.browsers.sync(view, covered, card, self.glyphs.scale, bar.dragging());
        }
        // The find bar is the Pane's keys go to: it closes as they go to
        // another.
        let moved = self.panes.get(self.focused).map(|pane| pane.id) != looked_at;
        #[cfg(target_os = "linux")]
        self.check_pending_paste(view, moved);
        if moved {
            self.panes.iter_mut().filter(|pane| Some(pane.id) == looked_at).for_each(|pane| pane.close_finding(view));
        }
        if self.main() {
            self.count_waiting();
            self.clear_attended();
        }
        self.tend_named_rows(view);
        self.tell_sight(view);
    }
}

impl Viewer {
    /// Whether no page of the browser is in sight where one stands.
    fn pages_covered(&self, view: View) -> bool {
        // A file or a diff beside a Terminal leaves the pages there in sight.
        self.starting.writing()
            || self.tool_in_front()
            || self.middle_open()
            || self.comparing.is_some()
            || self.bar.as_ref().is_some_and(|bar| bar.file_replaces_terminal() || bar.over_card())
            // Minimized, or closed while others are open, it shows none: a
            // page has a window of its own on a Mac, which would come on the
            // screen alone.
            || view.minimized()
            || self.main() && windows::main_away()
    }

    /// Tells the bar at the window's bottom what the plans of the computer
    /// in front have left, and asks them anew when it is time: only while
    /// this window keeps up, and never while the bar is off.
    fn tend_foot(&mut self, view: View, became_key: bool) {
        self.stats.tended += 1;
        if self.foot_of.as_deref() != Some(self.connection.name()) {
            self.foot_of = Some(self.connection.name().to_owned());
        }
        self.tend_foot_end(view, became_key);
        self.tend_usage();
        self.tend_awake();
        self.tend_abreast(view);
        self.tend_tidy(view);
        self.tend_talked(view);
        self.tend_names(view);
        self.tend_sleeping(view);
        let now = Instant::now();
        let sections = self.updatable_sections(view, now);
        let stuck = self.stuck_updates();
        let keeps_up = self.keeps_up(view);
        let Some(bar) = &mut self.bar else { return };
        let computer = self.connection.name();
        let (plans, ids) = {
            let profiles = bar.projects.profiles.as_deref().filter(|_| bar.foot.on && bar.projects.ready).unwrap_or_default();
            let ids: Vec<String> = profiles.iter().map(|profile| profile.id.clone()).collect();
            (super::foot::plans(profiles, |id| self.connection.reading(id), |profile| self.connection.who(profile)), ids)
        };
        let changed = bar.tell_foot(computer, plans);
        if bar.tell_foot_updates(super::agents::offered(&sections), super::agents::goes(&sections).or(stuck)) || changed {
            view.request_frame();
        }
        // The versions with the plans, as kept: the network is asked only
        // where what was kept is an hour old.
        if self.asking.due(keeps_up, became_key, computer, &ids, now) {
            self.connection.ask_usage(&ids, &view.waker(), false);
            if sections.first().is_some_and(|front| front.versions) {
                self.connection.ask_versions(&ids, &view.waker(), false);
            }
            self.asking.asked(computer, &ids, now);
        }
        if let Some(wait) = self.asking.wake_in(keeps_up && !ids.is_empty(), now) {
            view.waker().wake_after(wait);
        }
    }

    /// The tabs the Agents page would open with, for the bar to count what
    /// can be updated and what goes on, on every connected computer: none
    /// where the bar is off, and nothing to update here where this one's
    /// settings turn that off. While the window keeps up, the versions on a
    /// computer that is not in front are asked every hour, and those where
    /// an update ended at once, as the page asks them; the agents it updated
    /// count as updating until they are told.
    fn updatable_sections(&mut self, view: View, now: Instant) -> Vec<crate::app::agents::Section> {
        if !self.bar.as_ref().is_some_and(|bar| bar.foot.on) {
            return Vec::new();
        }
        let (keeps_up, waker) = (self.keeps_up(view), view.waker());
        let mut sections = self.agents_sections();
        for (at, section) in sections.iter_mut().enumerate() {
            section.versions &= section.computer != "local" || self.settings.agent_updates != updater::Mode::Off;
            let bar = match at {
                0 => self.bar.as_ref(),
                _ => self.fleet.bar(&section.connection),
            };
            let Some(bar) = bar.filter(|_| section.versions) else { continue };
            let (ids, connection) = (section.ids(), &section.connection);
            // Those this window opened, followed by their numbers, however
            // soon they ended.
            let mut running = std::mem::take(&mut section.updating);
            // And those its computer keeps, by the names of their agents.
            running.extend(section.going().iter().filter(|entry| !entry.state.over()).map(|entry| entry.title.clone()));
            let ended = |id: u32| bar.terminal_facts(id).map(|facts| facts.exited.is_some() || facts.title == crate::versions::ENDED);
            let updates = self.updates.entry(section.computer.clone()).or_default();
            for name in updates.following(ended, now) {
                if !running.contains(&name) {
                    running.push(name);
                }
            }
            if updates.tell(running, keeps_up, now, |since| ids.iter().all(|id| connection.version_read_since(id, since))) {
                connection.ask_versions(&ids, &waker, false);
            } else if at > 0 && keeps_up && !connection.stale() {
                connection.ask_versions_after(&ids, super::foot::HOURLY, &waker);
            }
            section.updating = updates.updating();
        }
        sections
    }

    /// Tells the bar's end how many development servers the computer in
    /// front runs, looked for as the window becomes the key window and
    /// every half a minute while it keeps up, never while it does not; and
    /// whether that computer is kept awake, as its Core tells it holds.
    fn tend_foot_end(&mut self, view: View, became_key: bool) {
        let computer = self.connection.name().to_owned();
        let (now, keeps_up) = (Instant::now(), self.keeps_up(view));
        if self.look.as_ref().is_some_and(|look| look.route.name() != computer) {
            self.look = None;
        }
        let found = self.look.as_mut().and_then(|look| look.poll().then(|| look.found()));
        if found.is_some() {
            self.look = None;
        }
        let Some(bar) = &self.bar else { return };
        let on = bar.foot.on;
        if on && self.look.is_none() && !self.connection.stale() && self.looking.due(keeps_up, became_key, &computer, now) {
            self.look = Some(self.read_servers(view));
            self.looking.looked(&computer, now);
        }
        if let Some(wait) = self.looking.wake_in(keeps_up && on, now) {
            view.waker().wake_after(wait);
        }
        let here = !self.connection.remote();
        // The tasks of the computer in front, asked as often as the
        // servers are looked for (0.31), whether the window has a bar at
        // its foot or not: their rows are the list's.
        let asks = keeps_up && !self.connection.stale();
        if asks {
            self.task_rows.tend(&self.connection, &view.waker(), became_key);
        }
        let told = self.task_rows.poll();
        // Something was done to a task since that was asked: once more, as
        // nothing else would wake the window for it.
        if told && asks {
            self.task_rows.tend(&self.connection, &view.waker(), false);
        }
        let never_here = self.settings.awake == crate::settings::Awake::Off;
        let Some(bar) = &mut self.bar else { return };
        // The cup, always there (0.31): held now, allowed, or never, as this
        // computer's settings say, or another's Core tells.
        let cup = match (bar.kept_awake(), here) {
            (true, _) => super::foot::Cup::Held,
            (false, true) if never_here => super::foot::Cup::Never,
            (false, false) if bar.awake_told_as() == 2 => super::foot::Cup::Never,
            _ => super::foot::Cup::Allowed,
        };
        let mut changed = bar.tell_foot_end(found.clone(), Some((cup, here)));
        // The Scheduled Tasks row's words, and a row a task in the list
        // (0.31): from the tasks of the computer in front as its Core tells
        // them (the tasks part's `TaskRows`), "1 failed" in trouble's
        // colour; the rows drawn as the frame draws them.
        // Until it has told them, its list stays as it was when it was in
        // front before.
        if told || self.task_rows.rows().is_some() && (found.is_some() || became_key) {
            use super::sidebar::named::{Page, Tone};
            let next = if here { super::sidebar::named::tasks_words().0 } else { String::new() };
            let (words, failed) = super::task_rows::words(self.task_rows.rows().unwrap_or_default(), next);
            changed |= bar.named.tell_in(Page::Tasks, words, if failed { Tone::Failed } else { Tone::Plain });
        }
        if let Some(rows) = self.task_rows.rows().filter(|_| told || found.is_some() || became_key) {
            let tasks = rows
                .iter()
                .map(|row| super::sidebar::task_lines::TaskLine {
                    id: row.id.clone(),
                    name: if row.name.is_empty() { "Scheduled task".to_owned() } else { row.name.clone() },
                    folder: row.folder.clone(),
                    count: row.count_words(),
                    last: if row.last.is_some() { row.last_words() } else if row.on { "Not run yet".to_owned() } else { "Off".to_owned() },
                    failed: row.last.as_ref().is_some_and(super::task_rows::LastRun::failed),
                    workspaces: row.workspaces.clone(),
                    makes: row.makes,
                    terminal: row.last.as_ref().filter(|last| bar.holds_run(last.terminal, &last.chat, &last.session, &last.workspace)).map(|last| last.terminal),
                    agent: row.last.as_ref().map(|last| last.agent.clone()).unwrap_or_default(),
                    session: row.last.as_ref().map(|last| last.session.clone()).unwrap_or_default(),
                    chat: row.last.as_ref().is_some_and(|last| !last.chat.is_empty()),
                })
                .collect();
            changed |= bar.tell_tasks(tasks);
        }
        if changed {
            view.request_frame();
        }
    }

    /// Whether the event is a press, or its release, on a plan of the bar at
    /// the bottom or on its last chip.
    fn presses_a_plan(&self, event: &Event) -> bool {
        use super::foot::Piece;
        let Event::Mouse(mouse) = event else { return false };
        matches!(mouse.kind, MouseKind::Down | MouseKind::Up)
            && mouse.button == 0
            && self.bar.as_ref().and_then(|bar| bar.foot.at(mouse.x, mouse.y)).is_some_and(|piece| matches!(piece, Piece::Plan(_)))
    }

    fn claim_size(&mut self) {
        for pane in &mut self.panes {
            pane.reclaim_size();
        }
    }

    /// Opens the diff of the workspace in front, at what was pressed or at
    /// the first file that changed: of one of its repositories, by its id,
    /// or with none named of the one Changes has chosen.
    fn open_review(&mut self, view: View, of: Option<&str>, what: Option<super::changes::Shown>, name: &str) {
        let Some(bar) = &self.bar else { return };
        let Some(home) = Home::in_front(bar, self.shipping.older()) else { return };
        let home = match bar.workspace_in_front() {
            Some(ws) => {
                let first = ws.repositories.first().map_or(&ws.id, |one| &one.id);
                home.of_repository(ws, of.or(self.shipping.chosen()).filter(|id| ws.holds(id)).unwrap_or(first))
            }
            None => home,
        };
        let looks = self.shipping.told(&home.of).looks;
        self.leave_document();
        let there = self.changes.as_ref().is_some_and(|changes| changes.home.workspace == home.workspace) || self.resume_review(view, &home.workspace);
        match self.changes.take_if(|_| there) {
            Some(mut changes) if changes.home.of == home.of => {
                changes.home = home;
                self.changes = Some(changes);
            }
            before => {
                if before.is_none() {
                    self.park_editor();
                }
                super::changes::recall_shape(self.control, &self.settings.git);
                let mut changes = Changes::new(home, self.connection.clone(), looks);
                // Split and folded files as Settings › Diffs says (0.31).
                changes.split = if self.control { self.review_split } else { self.settings.git.split };
                changes.folded = self.settings.git.folded;
                // One page for the workspace: another repository comes into
                // the same tab, with its own notes.
                if let Some(before) = before {
                    (changes.tab, changes.split) = (before.tab, before.split);
                    self.notebooks.store(before);
                }
                self.notebooks.restore(&mut changes);
                self.changes = Some(changes);
            }
        }
        if let Some(changes) = &mut self.changes {
            changes.show(view, what, name);
        }
        self.pressed = None;
        view.request_frame();
    }

    fn put_away_changes(&mut self) {
        if let Some(changes) = self.changes.take() {
            self.notebooks.store(changes);
        }
    }

    /// The card's round corners, over a page or a bar on `part` of it.
    fn round_off(&self, part: Rect, marks: &mut Vec<Mark<'_>>) {
        if let Some(bar) = &self.bar {
            super::look::round_off(&mut super::card::Paint { marks, scale: self.glyphs.scale }, bar.card(), part, &self.theme);
        }
    }

    /// Where a document is in the card.
    fn review_area(&self) -> Rect {
        self.bar.as_ref().map(Bar::file_area).unwrap_or_else(|| self.main_workspace())
    }

    fn changes_input(&mut self, view: View, event: &Event) -> bool {
        if self.for_window(event) { return false; }
        // Under Settings or a page of the middle it takes nothing: it waits
        // as it is, what was typed in it too.
        if (self.screen.is_some() || self.middle_open()) && !matches!(event, Event::Wake) { return false; }
        self.settle_reviews();
        let area = self.review_area();
        let Some(changes) = &mut self.changes else { return false };
        // It goes with its workspace. A computer that is lost keeps what it
        // last showed.
        let there = self.connection.same(&changes.connection) && !self.connection.retired()
            && self.bar.as_ref().is_some_and(|bar| bar.keeps(&changes.home.workspace));
        if !there {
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
                        c == Command::Quit || c.reach() != super::menus::Reach::Document
                    }) =>
            {
                self.set_aside();
                view.request_frame();
                return false;
            }
            Event::Wake => {
                changes.wake(view);
                return false;
            }
            Event::Mouse(_) | Event::Key(_) | Event::Scroll(_) | Event::Drop { .. } | Event::Paste(_) | Event::Text(_)
                | Event::Copy | Event::Marked { .. } | Event::Command(_) | Event::Left => {}
            _ => return false,
        }
        let outcome = changes.input(view, event, area, self.glyphs.scale, &self.theme);
        changes.keep_notes();
        self.review_outcome(view, outcome);
        self.copy_told(view, event);
        true
    }

    fn review_outcome(&mut self, view: View, outcome: Outcome) {
        let Some(changes) = &self.changes else { return };
        // What acts in a workspace acts only from that workspace's page,
        // with that workspace in front: never on another's files.
        let front = self.bar.as_ref().and_then(Bar::workspace_in_front).map(|ws| ws.id.clone());
        let acts = matches!(outcome, Outcome::Stage(_) | Outcome::Discard(_) | Outcome::Ask(..) | Outcome::Show(..) | Outcome::Beside(..));
        if acts && !self.review_in_front(changes, front.as_deref()) {
            view.request_frame();
            return;
        }
        let id = self.bar.as_ref().and_then(Bar::terminal_in_front).unwrap_or(changes.home.terminal);
        let of = changes.home.of.clone();
        match outcome {
            Outcome::Stay => {
                let split = changes.split;
                if std::mem::replace(&mut self.review_split, split) != split && !self.control && self.main() {
                    native::remember(REVIEW_SPLIT, split);
                }
            }
            Outcome::Close => {
                let closed = changes.tab;
                self.put_away_changes();
                self.document_closed(closed);
            }
            // The diff stays until the file has opened. Who cancels a read
            // that takes long is back at the diff, not at a shell.
            Outcome::File(path, line) => self.open_file_of(view, &of, id, path, line),
            Outcome::Ask(text, notes) => {
                // The notes on lines waiting, the diff's and the files', go
                // in one message.
                let place = changes.files_place();
                let words = match notes {
                    true => self.waiting_notes(place),
                    false => Ok(handing::Words { text: self.about(&of, text), notes: None, files: Vec::new() }),
                };
                match words {
                    Ok(words) => self.ask_agent(view, id, words),
                    Err(reason) => self.opening_failed(view, reason),
                }
            }
            Outcome::Menu(under) => self.review_menu(view, under),
            Outcome::Offers(name, offers) => self.pressed_menu(view, &name, offers, menu::Offer::Review),
            Outcome::About(path, gone) => self.change_menu(view, of, path, gone),
            Outcome::Sources(under) => self.sources_menu(view, under),
            Outcome::Discard(files) => self.discard_changes(view, &of, files),
            Outcome::Stage(staging) => self.stage_change(view, staging),
            Outcome::Show(shown, name) => self.open_change(view, &of, shown, &name),
            Outcome::Beside(one, all) => self.open_in_another(view, &one, all),
            Outcome::Notes(press) => {
                let place = changes.notes_store();
                self.notes_press(view, id, place, press);
            }
            // Only a pull request's Files tab has these.
            Outcome::Viewed { .. } => {}
        }
    }

    fn chat_input(&mut self, view: View, event: &Event) -> bool {
        // The pointer that something holds is not the chat's; the keys are.
        if (self.pressing() && matches!(event, Event::Mouse(_)))
            || self.has_dialog() && !self.for_terminal(event) {return false;}
        // The window's own parts know where the pointer is over a chat too:
        // what it left is not lit any more, and the cross of the Pane it is
        // in shows.
        if let Event::Mouse(m) = event && m.kind == MouseKind::Moved {
            self.point_bar(view, m.x, m.y);
        }
        // A chat's find bar takes the keys, and a press on it; a press
        // elsewhere closes it, as over a Terminal.
        if let Some(pane) = self.panes.get(self.focused).filter(|pane| pane.talk && pane.finding().is_some()) {
            match event {
                Event::Key(_) | Event::Text(_) | Event::Paste(_) | Event::Marked { .. } => return false,
                // Select All is the bar's too, and Copy while something is
                // selected in it.
                Event::Command(n) if Command::numbered(*n) == Some(Command::SelectAll) => return false,
                Event::Copy if self.typed_in().is_some() => return false,
                Event::Mouse(m) if self.find_bar().is_some_and(|b| b.inside(m.x, m.y)) => return false,
                event if find_card::gives_way(event) => {
                    let id = pane.id;
                    if let Some(pane) = self.panes.iter_mut().find(|pane| pane.id == id) {
                        pane.close_finding(view);
                    }
                }
                _ => {}
            }
        }
        let Some(bar) = &self.bar else {return false};
        // The bell's list, what the plans have left or the keep-awake card,
        // open over a chat that asks: a key that would answer was meant for
        // that. It puts it away, and answers nothing.
        if let Event::Key(key) = event
            && key.kind == Some(KeyKind::Down)
            && (self.usage_popover.is_some() || self.awake_card.is_some() || self.bell_open())
            && self.talks.would_answer(&self.connection, bar, key)
        {
            (self.usage_popover, self.awake_card) = (None, None);
            self.close_bell(view);
            view.request_frame();
            return true;
        }
        let files = bar.selection().and_then(|id| self.explorer.catalog(&self.connection, bar, &bar.stands_at(id)));
        if let Some(select) = self.talks.input(view, &self.connection, bar, event, self.glyphs.scale, files) {
            if let Some(id) = select { self.look_at(view, id); }
            self.chat_wants(view);
            if matches!(event, Event::Copy) && std::mem::take(&mut self.copy_wanted) {
                reply_text(&view.private_pasteboard_text().unwrap_or_default());
            }
            return true;
        }
        false
    }

    /// Does what the chats asked of the window.
    pub(super) fn chat_wants(&mut self, view: View) {
        for want in self.talks.take_wants() {
            match want {
                super::talk::Want::Open(id, uri) => self.open_link(view, Some(id), &uri),
                super::talk::Want::OpenOutside(id, uri) => self.open_link_in(view, Some(id), &uri, previews::Open::Browser),
                super::talk::Want::SignIn(id, url) => {
                    let route = self.connection.clone();
                    self.open_sign_in(view, &route, Some(id), &url);
                }
                super::talk::Want::Servers(server) => self.open_mcp_page(view, None, server.map_or(Show::Add, Show::Server)),
                super::talk::Want::Pull(id, url) => {
                    let workspace = self.bar.as_ref().and_then(|bar| bar.workspace_id(id)).map(str::to_owned).unwrap_or_default();
                    if !self.open_pull_at(view, &workspace, &url) {
                        self.open_link(view, Some(id), &url);
                    }
                }
                super::talk::Want::Changed(id, path) => self.open_changed_by(view, id, &path),
                super::talk::Want::Show(path) => self.show_file(&path),
                super::talk::Want::Changes => self.show_panel(view, sidebar::Panel::Changes),
                super::talk::Want::File(id, path, line) => self.open_file(view, id, path, line),
                super::talk::Want::Glance(id, path, line) => self.glance_file(view, id, path, line),
                super::talk::Want::Menu(id, option, under) if option == "model" => self.hold_agent_picker(view, id, under),
                super::talk::Want::Menu(id, option, under) => self.talk_menu(view, id, &option, under),
                super::talk::Want::Terminal(id) => self.show_form(view, id, false),
                super::talk::Want::Visit(id) => self.look_at(view, id),
                super::talk::Want::Choose { named, folders } => {
                    let asks = match (named, folders) {
                        (true, _) => "Choose files or folders to name in the message",
                        (false, true) => "Choose pictures and files to send, or folders to name in the message",
                        (false, false) => "Choose pictures or files to send",
                    };
                    if let Err(reason) = view.choose_files(asks, "Add", folders) {
                        eprintln!("moonship: {reason}");
                    }
                }
                super::talk::Want::Folder(id, named) => {
                    let computer = self.connection.name().to_owned();
                    self.ask_folder(view, &computer, if named { begins::For::Named(Some(id)) } else { begins::For::Goes(id) });
                }
                super::talk::Want::Clipboard(_) | super::talk::Want::Words(_) => {}
                super::talk::Want::Picture(name, bytes) => self.open_picture(&name, &bytes),
                super::talk::Want::DragOut(paths) => self.drag_out(view, paths),
                super::talk::Want::CopyPicture(bytes) => self.copy_picture(view, bytes),
                super::talk::Want::SavePicture(name, bytes) => self.save_picture(view, &name, bytes),
                super::talk::Want::Reading(read) => self.reading_asks(view, read),
                super::talk::Want::Slash(id, name, words) => self.slash(view, id, &name, &words),
                super::talk::Want::Pick(id, lines, under) => self.pick_menu(view, id, lines, under),
                super::talk::Want::Read(path) => self.read_kept(&path),
                super::talk::Want::Takeback(ask) => self.takeback(view, ask),
                super::talk::Want::Exported(id, result) => self.exported(view, id, result),
                super::talk::Want::SetUp(id) => self.set_up_there(view, id),
                super::talk::Want::Reach => self.reach_again(view),
                super::talk::Want::Approve(id) => self.approve_there(view, id),
                super::talk::Want::Heard(id) => self.heard_of_hook(view, id),
                super::talk::Want::Carry(id, under, words) => self.carry_on_now(view, id, under, words),
                super::talk::Want::Login(id, note) => self.sign_in_for(view, id, &note),
                super::talk::Want::Update(id) => self.update_agent_of(view, id),
                super::talk::Want::Another(id) => self.choose_continuation(view, id),
                super::talk::Want::Snooze(id, after) => self.snooze_conversation(view, id, after),
                super::talk::Want::Text(path) => self.read_as_text(&path),
                super::talk::Want::Message(id, item, over) => self.message_menu(view, id, item.as_deref(), over),
                super::talk::Want::Undo(id) => self.turn_back(view, id),
                super::talk::Want::Turn(id, folder) => self.turn_into_project(view, id, Some(folder)),
                super::talk::Want::Run(id, command) => self.put_in_terminal(view, id, command),
                super::talk::Want::Bring { terminal, from, root, path } => self.bring_file(view, terminal, &from, root, path),
                super::talk::Want::Onward => self.sent_onward(view),
                super::talk::Want::Talked(talked, under) => self.open_talked(view, talked, under),
                super::talk::Want::Stays { computer, terminal, why } => self.message_stays(view, &computer, terminal, &why),
                super::talk::Want::Sleep(id) => {
                    let agent = (self.connection.name().to_owned(), id);
                    self.put_to_sleep(view, &[agent], true);
                }
                super::talk::Want::BringBack(id) => self.bring_back(view, id),
                super::talk::Want::Task(id) => self.open_task(view, id, Some("show")),
                super::talk::Want::ShowPage(page) => self.show_page_of(view, page),
                super::talk::Want::PlanFile(id, came) => self.plan_file(view, id, came),
                super::talk::Want::Compare(id) => self.compare(view, id),
                super::talk::Want::KeepOne(id) => self.keep_this_one(view, id),
                super::talk::Want::EndsSaying => self.ends_saying(view, 0),
                super::talk::Want::Page(id, page) => self.open_drawn(view, id, &page),
                super::talk::Want::Aloud(asks) => self.aloud_asked(view, asks),
                super::talk::Want::Carried(ask) => self.carried_asks(view, ask),
                super::talk::Want::OtherAgent(ask) => self.other_agent_asks(view, ask),
                super::talk::Want::Resume(id, conversation) => self.resume_in_place(view, id, *conversation),
                super::talk::Want::ResumeMenu(conversation, row) => {
                    let route = self.connection.clone();
                    self.resume_menu(view, route, *conversation, row);
                }
                super::talk::Want::Command(_, Command::AddToChat) => self.add_to_chat(view),
                super::talk::Want::Command(id, command) => self.takeback_for(view, id, command),
                super::talk::Want::PressPage(spot) => self.press_drawn(view, spot),
                super::talk::Want::PageTold(page, call, told) => self.webs.tells(page, call, told),
            }
        }
        self.aloud_folds();
    }

    /// Hands a pointer that is held to the chat or the pull request's page
    /// it was pressed in, wherever it goes: over the Sidebar and the panel
    /// what it chooses there goes on, and is let go there.
    fn held_there(&mut self, view: View, event: &Event) -> bool {
        let Event::Mouse(mouse) = event else { return false };
        match mouse.kind {
            MouseKind::Down => {
                self.talks.let_go();
                self.pull_held = false;
                false
            }
            MouseKind::Dragged | MouseKind::Up if self.talks.held() => self.chat_input(view, event),
            MouseKind::Dragged | MouseKind::Up if self.pull_held => self.pull_page_input(view, event),
            _ => false,
        }
    }

    /// Whether an event is of a press on a button of a page's head that has
    /// only just come to its place: it was meant for the one before, and
    /// neither the press nor letting it go does anything.
    fn misses(&mut self, event: &Event) -> bool {
        let Event::Mouse(mouse) = event else { return false };
        match mouse.kind {
            MouseKind::Down => self.missed = super::page::just_came(mouse.x, mouse.y),
            MouseKind::Up => return std::mem::take(&mut self.missed),
            MouseKind::Dragged => {}
            _ => return false,
        }
        self.missed
    }

    /// What the clipboard holds goes to what asked for it, whatever is in
    /// front by now; to nothing where that is gone.
    fn pasteboard_told(&mut self, view: View, asked: usize, text: &str) {
        let told = self.talks.pasteboard_told(view, asked, text)
            || self.agents_card.as_mut().is_some_and(|page| page.pasteboard_told(asked, text))
            || self.mcp_page.pasteboard_told(asked, text);
        if told {
            view.request_frame();
        }
    }

    fn handle(&mut self, view: View, event: Event) {
        self.recents.hear(&event);
        let Some(event) = self.meant(view, event) else { return };
        self.note_begun(&event);
        if let Event::Command(number) = event && self.command_led_away(view, number) {
            return;
        }
        // What is in front is another app's window: what stands here stays
        // until there is a picture of that.
        if matches!(event, Event::Command(number) if number == Command::AddWindow as isize) {
            return self.add_window(view);
        }
        // A press or a command can take the keys elsewhere: what a field
        // shows of a letter still being made goes first, or it would stay
        // behind where nothing is typed any more. A Terminal shows it where
        // the keys are.
        let elsewhere = matches!(&event, Event::Command(_)) || matches!(&event, Event::Mouse(m) if m.kind == MouseKind::Down);
        self.shipping.follow(&event);
        if elsewhere && std::mem::take(&mut self.half_made) && self.marked.0.is_empty() {
            self.handle(view, Event::Marked { text: String::new(), selected: 0 });
        }
        if let Event::Marked { text, .. } = &event {
            self.half_made = !text.is_empty();
        }
        self.clear_middle();
        if let Event::Pasteboard { asked, text } = event {
            return self.pasteboard_told(view, asked, &text.unwrap_or_default());
        }
        if let Event::Place(path) = event {
            return self.place_chosen(view, path);
        }
        if self.devices_first(view, &event) {
            return;
        }
        if let Event::Web { page, tells } = event {
            return self.drawn_tells(view, page, tells);
        }
        // What was closed last comes back whatever is in front by now, and
        // with its computer out of reach.
        if matches!(event, Event::Command(number) if number == Command::ReopenTab as isize) && self.undo_close(view) {
            return;
        }
        #[cfg(target_os = "linux")]
        if self.frame_input(view, &event) {
            return;
        }
        if self.allowing_input(view, &event) {
            return;
        }
        self.tree_pointed(view, &event);
        self.devices_pointed(view, &event);
        if self.voice_input(view, &event) || self.aloud_input(view, &event) || self.goes_round(view, &event) {
            return;
        }
        // A field out of sight, as its tab can go behind the dots, would
        // still take the keys: what is written by now is the name.
        if matches!(event, Event::Key(_) | Event::Text(_) | Event::Paste(_) | Event::Mouse(_)) && self.renaming.is_some() && self.name_field().is_none() {
            self.keep_name(view);
        }
        // A press on a plan of the bar at the bottom opens the Agents card,
        // and never puts it away as a press outside a card does.
        if self.agents_card.is_some() && self.presses_a_plan(&event) {
            return;
        }
        self.cross_panel(view, &event);
        if let Some(bar) = &self.bar {
            self.talks.pointed(view, &self.connection, bar, &event);
        }
        if self.held_there(view, &event) {
            return;
        }
        if self.floating_input(view, &event) || self.recents_input(view, &event) || self.list_takes(view, &event) || self.misses(&event) || self.confirmation_input(view, &event) || self.compare_input(view, &event) || self.notes_input(view, &event) || self.set_up_input(view, &event) || self.menu_input(view, &event) || self.usage_input(view, &event) || self.awake_input(view, &event) || self.tidy_input(view, &event) || self.agent_picker_input(view, &event) || self.failure_input(view, &event) || self.agents_input(view, &event) || self.over_middle_input(view, &event) || self.tasks_input(view, &event) || self.pulls_input(view, &event) || self.projects_input(view, &event) || self.mcp_input(view, &event) || self.welcome_input(view, &event) || self.browser_more_input(view, &event) || self.actions_page_input(view, &event) || self.over_page_input(view, &event) || self.starting_input(view, &event) || self.request_input(view, &event) || self.switch_input(view, &event) || self.finding_input(view, &event) || self.computers_input(view, &event) || self.settings_input(view, &event) || self.fall_input(view, &event) {
            return;
        }
        if self.sent_notes_input(view, &event) {
            return;
        }
        if self.opening_input(view, &event) || self.link_input(view, &event) {
            return;
        }
        if self.file_menu_input(view,&event) || self.tree_search_input(view,&event) {return;}
        if self.list_keys(view, &event) || self.chrome_input(view, &event) { return; }
        if self.writer_input(view, &event) || self.shipping_input(view, &event) || self.devices_input(view, &event) { return; }
        self.step_from_pull(&event);
        if self.document_input(view,&event) {return;}
        if self.explorer_input(view, &event) || self.pull_page_input(view, &event) { return; }
        if self.file_input(view, &event)
            || self.changes_input(view, &event)
        {
            // Only a visible sidebar or tool can receive the same press
            // that dismissed a clean editor. Never replay it to a terminal,
            // a covered control or through a draft confirmation.
            let destination = matches!(&event, Event::Mouse(m) if m.kind == MouseKind::Down
                && self.bar.as_ref().is_some_and(|bar| bar.owns(m.x) || bar.button_at(m.x, m.y).is_some()));
            if !destination
                || self.has_dialog()
                || self.chrome_input(view, &event)
            {
                return;
            }
        }
        if self.ends_at_page(view, &event) || self.failure_bar_input(view, &event) || self.asked_lines_input(view, &event) || self.sleeping_input(view, &event) {
            return;
        }
        if !matches!(event, Event::Key(_)) && self.chat_input(view, &event) {
            return;
        }
        if matches!(event, Event::Wake) {
            self.tend_link(view);
        }
        if self.connection.disconnected() {
            if self.bar.as_mut().is_some_and(Bar::cancel_drag) {
                self.pressed = None;
                view.request_frame();
            }
            if matches!(event, Event::Wake) {
                self.pressed = None;
            }
        }
        if let Event::Browser { id, action } = event {
            return self.page_event(view, id, action);
        }
        if self.connection.stale() {
            // A lost connection must not keep the user here: Search and the
            // keys for the list's rows lead to other computers.
            match &event {
                // What cannot be done without it says so where it is read.
                Event::Command(n) if !Command::numbered(*n).is_some_and(Command::without_computer) => {
                    self.pressed_unreached(view);
                    return;
                }
                _ if self.screen.is_some() => {},
                // The programs of this computer go on without its Core: what is
                // typed waits for the next one, as it does for one that hangs.
                // On another computer they may be elsewhere by then.
                Event::Text(_) | Event::Paste(_) | Event::Key(_) | Event::Marked { .. } | Event::Drop { .. } if !self.connection.remote() && !self.connection.ended() => {}
                Event::Text(_) | Event::Paste(_) | Event::Key(_) | Event::Marked { .. } | Event::Drop { .. } => return,
                Event::Scroll(s) if !self.bar.as_ref().is_some_and(|b|b.owns(s.x)) => return,
                Event::Mouse(_) => return,
                Event::Wake => view.request_frame(),
                _ => {}
            }
        }
        match event {
            Event::Wake => {
                self.woken(view);
                self.tend_refused();
                if self.told
                    && let Some(bar) = &mut self.bar
                    && bar.sync_projects(&self.connection, view)
                {
                    // Update PTY geometry when the project layout changes.
                    self.place();
                    self.agent_picker_listed(view);
                }
                self.tend_starts(view);
                self.tend_given(view);
                self.tend_copying(view);
                self.tend_kept(view);
                self.tend_recovering(view);
                self.tend_saving(view);
                self.tend_project_flags(view);
                self.tend_repositories(view);
                self.tend_drops(view);
                self.tend_row_drops(view);
                self.tend_snapping(view);
                self.tend_requests(view);
                self.tend_pull_page(view);
                if self.main() {
                    self.tend_pulls(view);
                    self.tend_allowing(view);
                }
                if self.network_owes() {
                    view.request_frame();
                }
                self.tend_pull_marks(view);
                self.tend_writer(view);
                self.tend_workspaces(view);
                self.settle_startup(view);
                self.tend_empty(view);
                self.sync_explorer(view);
                self.sync_devices(view);
                self.tend_actions(view);
                self.search_follows(view);
            }
            // Taken before a computer that does not answer keeps the rest.
            Event::Browser { .. } => {}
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
                self.point_card(view, None);
            }
            Event::Open(path) => self.open_folder(view, &path),
            // Taken before anything that is in front here: see `event`.
            Event::Folder(_) | Event::Place(_) | Event::Pasteboard { .. } | Event::Reopen | Event::Web { .. } => {}
            Event::Files(paths) => {
                if let Some(bar) = &self.bar {
                    self.talks.attach(&self.connection, bar, &paths);
                    view.request_frame();
                }
            }
            // A pasted picture goes with the message, as a dropped one does.
            Event::Picture(path) if self.pastes_below() => {
                if let Some(bar) = &self.bar
                    && self.talks.typing(&self.connection, bar)
                {
                    self.talks.attach(&self.connection, bar, &[path]);
                    view.request_frame();
                } else {
                    self.paste_picture_into(view, path);
                }
            }
            Event::Picture(_) => {}
            Event::FullScreen(full) => {
                if self.bar.as_mut().is_some_and(|bar| bar.set_full_screen(full)) {
                    self.place();
                    view.request_frame();
                }
            }
            Event::Command(number) => match Command::numbered(number) {
                // One card at a time: the settings screen opens in place
                // of the switcher or the card that names a Terminal.
                Some(Command::Settings) => {
                    self.put_away_set_up(view);
                    self.keep_name(view);
                    self.toggle_settings(view);
                }
                // While a card is typed in, Select All is the card's, as in
                // any text field, and selects nothing of the Terminal
                // behind it: the card that names a Terminal selects what it
                // says again, as the find bar does.
                Some(Command::SelectAll) if let Some(renaming) = &mut self.renaming => {
                    renaming.select_all();
                    view.request_frame();
                }
                Some(Command::SelectAll)
                    if self.setting_up.is_none()
                        && let Some(text) = self.panes.get_mut(self.focused).and_then(Pane::sought) =>
                {
                    text.select_all();
                    view.request_frame();
                }
                Some(command) => {
                    // Every other command puts the cards away: the one
                    // that asks, and the one the user opened.
                    let in_front = self.put_away_cards(view);
                    match command {
                        // Close Terminal closes what is in front, as ⌘W
                        // closes a Settings window and not the window
                        // behind it: with a card there, that was the card.
                        Command::CloseTerminal if in_front => {}
                        Command::CloseTerminal => {
                            if let Some(key) = self.bar.as_ref().and_then(|bar| bar.browsers.selection()) {
                                self.close_page(view, key);
                            } else if let Some(id) = self.bar.as_ref().and_then(Bar::focus) {
                                self.ask_to_close(&[id]);
                            } else {
                                self.close_empty(view);
                            }
                        }
                        Command::CheckForUpdates | Command::WhatsNew => self.show_notes(view, command == Command::CheckForUpdates),
                        Command::Quit => self.quit(view),
                        Command::OpenInNewWindow | Command::OpenInMainWindow | Command::CloseWindow | Command::MainWindow => self.window_command(view, command),
                        Command::NewTerminal => self.open_from_selection(view, projects::Shortcut::Tab),
                        Command::RenameTerminal => {
                            if let Some(id) = self.bar.as_ref().and_then(Bar::focus) {
                                self.start_rename(view, Named::Tab(id));
                            }
                        }
                        Command::CopyTerminalNumber => {
                            if let Some(id) = self.bar.as_ref().and_then(Bar::focus) {
                                self.copy_and_say(view, &id.to_string());
                            }
                        }
                        Command::ToggleSidebar => self.toggle_sidebar(view),
                        Command::ToggleInspector => self.toggle_panel(view),
                        Command::AddToChat => self.add_to_chat(view),
                        Command::AgentStatus | Command::AgentContext | Command::McpServers | Command::MemoryFiles | Command::AgentPermissions | Command::SubAgents | Command::AgentTodos | Command::AgentReview => self.agent_panel(view, command),
                        Command::PairPhone => self.pair_phone(view),
                        Command::NewWorkspace => self.new_selected_workspace(view),
                        Command::NewWorkWithoutProject => self.new_work_of_none(view),
                        Command::NewHomeTerminal => self.open_loose_picker(view),
                        Command::OpenFolder => self.ask_folder(view, "local", begins::For::Work),
                        Command::AddRepository => self.add_repository_in_front(view),
                        Command::Projects => self.open_projects(view, super::projects_page::Pick::All, None),
                        Command::Agents => self.open_agents(view, super::agents::Show::First),
                        Command::CleanUpWorkspaces => self.open_projects(view, super::projects_page::Pick::Cleanup(None), None),
                        Command::Review => self.toggle_side(view, sidebar::Panel::Changes),
                        Command::Devices => self.toggle_side(view, sidebar::Panel::Devices),
                        Command::SwitchForm => self.other_form(view),
                        Command::DevelopmentServers => self.search(view, super::finder::Scope::Servers),
                        Command::ResumeConversation => self.search(view, super::finder::Scope::Conversations),
                        Command::PullRequest => self.open_pull_page_in_front(view),
                        Command::PullRequests => self.open_pulls_page(view),
                        Command::NewTabCard => self.open_agent_picker(view),
                        Command::ScheduledTasks => self.open_tasks_page(view, None),
                        Command::NewScheduledTask => self.open_tasks_page(view, Some(Default::default())),
                        Command::ForkConversation | Command::AskOnTheSide | Command::ContinueConversation => self.takeback_command(view, command),
                        Command::Shortcuts => self.open_shortcuts(view, false),
                        Command::MarkDone
                        | Command::Snooze
                        | Command::Archive
                        | Command::Notifications
                        | Command::ArchivedWorkspaces
                        | Command::MuteWorkspace
                        | Command::MarkUnread
                        | Command::NotificationSettings => {
                            self.tidy_command(view, command);
                        }
                        Command::Sleep | Command::SleepQuiet => self.sleep_command(view, command),
                        Command::NewFile | Command::NewFolder | Command::ShowHiddenFiles | Command::CollapseFolders => {
                            self.tree_command(view, command);
                        }
                        // Of a file or a chat in front, which has them before:
                        // none is.
                        Command::GoToLine
                        | Command::FindAndReplace
                        | Command::BlameLine
                        | Command::NextChange
                        | Command::PreviousChange
                        | Command::GoToSymbol
                        | Command::AddNote
                        | Command::WordWrap
                        | Command::PreviousMessage
                        | Command::NextMessage
                        | Command::AboutConversation
                        | Command::ChooseModel
                        | Command::LessEffort
                        | Command::MoreEffort
                        | Command::ChooseAccess
                        | Command::NextAccess => self.does_not_fit(view, command),
                        Command::Computers => self.open_computers(view, None),
                        Command::Commands => self.search(view, super::finder::Scope::Commands),
                        Command::GoToTerminal => self.search(view, super::finder::Scope::Everything),
                        Command::ShowWaitingAgent => self.show_waiting(view),
                        Command::SwitchConversation => self.open_recents(view),
                        // With a page in front: that tab's move (0.31).
                        Command::NewPaneRight if self.split_page_in_front(view, true) => {}
                        Command::NewPaneBelow if self.split_page_in_front(view, false) => {}
                        Command::NewPaneRight => self.open_from_selection(view, projects::Shortcut::Split(1)),
                        Command::NewPaneBelow => self.open_from_selection(view, projects::Shortcut::Split(3)),
                        Command::NextTerminal => self.step_terminal(view, 1),
                        Command::PreviousTerminal => self.step_terminal(view, -1),
                        Command::Terminal1 => self.show_row(view, 0),
                        Command::Terminal2 => self.show_row(view, 1),
                        Command::Terminal3 => self.show_row(view, 2),
                        Command::Terminal4 => self.show_row(view, 3),
                        Command::Terminal5 => self.show_row(view, 4),
                        Command::Terminal6 => self.show_row(view, 5),
                        Command::Terminal7 => self.show_row(view, 6),
                        Command::Terminal8 => self.show_row(view, 7),
                        Command::LastTerminal => self.show_row(view, 8),
                        Command::DividerLeft => self.nudge(view, Side::Left),
                        Command::DividerRight => self.nudge(view, Side::Right),
                        Command::DividerUp => self.nudge(view, Side::Up),
                        Command::DividerDown => self.nudge(view, Side::Down),
                        // The split of the session with the keys, else the
                        // browser beside it.
                        Command::BalanceSplit => {
                            if let Some(bar) = &mut self.bar {
                                let split = bar.selection().filter(|&id| bar.browsers.page(id).is_none() && bar.split_of(id).len() > 1);
                                if let Some(id) = split {
                                    let _ = self.requests.send((Request::Balance { id }, None));
                                } else if let Some(slot) = bar.browsers.slot.filter(|slot| slot.side.is_some()) {
                                    bar.resize_browser(slot, None);
                                    self.place();
                                    view.request_frame();
                                }
                            }
                        }
                        Command::NavigateBack => self.navigate(view, -1),
                        Command::NavigateForward => self.navigate(view, 1),
                        // Taken before anything that is in front: see `goes_round`.
                        Command::NextPart | Command::PreviousPart => {}
                        Command::NextPane => self.step_pane(view, 1),
                        Command::PreviousPane => self.step_pane(view, -1),
                        Command::PaneLeft => self.focus_pane(view, Side::Left),
                        Command::PaneRight => self.focus_pane(view, Side::Right),
                        Command::PaneUp => self.focus_pane(view, Side::Up),
                        Command::PaneDown => self.focus_pane(view, Side::Down),
                        Command::ZoomPane => self.zoom_pane(view),
                        Command::Browser | Command::BrowserTab | Command::MarkupBrowser | Command::ReopenTab => {
                            self.browser_command(view, command);
                        }
                        Command::BrowserProfiles | Command::ImportCookies | Command::PrivateBrowser | Command::PointAtElements | Command::SwitchBrowserProfile | Command::SwitchPageLook => self.browser_more_command(view, command),
                        Command::Help => self.open(HELP),
                        Command::Welcome => self.open_welcome(view, None),
                        Command::SetUpAgents => self.ask_about_agents(view),
                        Command::RunAction | Command::ActionsMenu | Command::EditActions | Command::StopAction | Command::HandFailure
                        | Command::Action1 | Command::Action2 | Command::Action3 | Command::Action4 | Command::Action5
                        | Command::Action6 | Command::Action7 | Command::Action8 | Command::Action9
                        | Command::OpenInEditor | Command::OpenInMenu => self.actions_command(view, command),
                        Command::SecureKeyboardEntry => self.toggle_secure_keyboard(),
                        Command::CopyMode => {
                            if let Some(pane) = self.panes.get_mut(self.focused) {
                                pane.enter_copy(view);
                            }
                        }
                        Command::Find => {
                            if let Some(pane) = self.panes.get_mut(self.focused) {
                                pane.open_finding(view);
                            }
                            self.chat_find(view, None);
                        }
                        Command::UseSelectionForFind => self.find_chosen(view),
                        Command::FindNext | Command::FindPrevious => {
                            if let Some(pane) = self.panes.get_mut(self.focused) {
                                match pane.finding() {
                                    Some(_) => pane.find_further(command == Command::FindNext),
                                    None => pane.open_finding(view),
                                }
                            }
                            self.chat_find(view, Some(command == Command::FindNext));
                        }
                        Command::SelectAll => {
                            if let Some(pane) = self.panes.get_mut(self.focused) {
                                pane.select_all(view);
                            }
                        }
                        // What a sleeper said last is kept until it wakes.
                        Command::ClearScrollback if self.sleeps_through(view, self.focused) => {}
                        Command::ClearScrollback => {
                            if let Some(pane) = self.panes.get_mut(self.focused) {
                                pane.clear_scrollback(view);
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
                        // Talking took it, where it can be, and reading aloud.
                        Command::Talk | Command::ReadAloud => {}
                        Command::Bigger => self.size_text(view, 1),
                        Command::Smaller => self.size_text(view, -1),
                        Command::ActualSize => self.size_text(view, 0),
                        Command::Settings => {}
                        // Taken before all of these.
                        Command::AddWindow => {}
                    }
                }
                None => {}
            },
            Event::Frame => {
                super::page::on_screen(|| self.draw(view));
                self.tend_reader(view);
            }
            Event::Heard(key) => self.press_heard(view, &key),
            Event::Resized { width, height, scale } => self.resized(view, width, height, scale),
            Event::Key(key) => {
                if key.kind == Some(KeyKind::Down) && key.code == ESCAPE && !key.composing && self.let_go(view) {
                    return;
                }
                if self.led_on_by(&key) {
                    return;
                }
                // A key held shows a link under the pointer, and no card's
                // or row's buttons: the pointer did not move.
                if key.kind == Some(KeyKind::Modifiers)
                    && let Some((x, y)) = self.pointed
                {
                    self.hover(view, x, y, key.modifiers);
                }
                if key.kind == Some(KeyKind::Down) && self.shortcut(view, &key) {
                    return;
                }
                if self.chat_input(view, &Event::Key(key.clone())) {return;}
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
                // Escape takes back what waits for the agent here.
                if key.code == ESCAPE && key.kind == Some(KeyKind::Down) && !key.composing && self.take_back_here(view) {
                    return;
                }
                if self.sleeping_key(view, &key) || self.pastes_from_here(view, &key) {
                    return;
                }
                if key.kind == Some(KeyKind::Down) && self.meant_before() {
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
            // Nothing typed or pasted goes past a card that asks, nor past
            // a field in front.
            Event::Text(ref text) if self.enter(view, text, false) => {}
            Event::Paste(ref text) if self.enter(view, text, true) => {}
            Event::Text(text) => self.type_in(view, text.into_bytes()),
            // Nor does anything half written show where nothing is taken.
            Event::Marked { ref text, .. } if !text.is_empty() && self.renaming.is_none() && self.pane_has_keys() && self.sleeps_through(view, self.focused) => {}
            Event::Marked { text, selected } => {
                self.marked = (text, selected);
                view.request_frame();
            }
            Event::Close | Event::Quit => self.quit(view),
            // A click elsewhere keeps the name as it is written by then.
            Event::Mouse(mouse) if let Some(field) = self.name_field() => {
                if mouse.kind == MouseKind::Moved {
                    native::set_pointer(if field.inside(mouse.x, mouse.y) { Pointer::Text } else { Pointer::Arrow });
                } else if mouse.kind == MouseKind::Down && !field.inside(mouse.x, mouse.y) {
                    self.keep_name(view);
                } else if let Some(renaming) = &mut self.renaming
                    && renaming.edit(|name| name.mouse(&mut self.glyphs, field.text(), field.rect(), &mouse))
                {
                    view.request_frame();
                }
            }
            // A right click, or Control-click on macOS, shows a menu where no
            // program takes the mouse.
            Event::Mouse(mouse)
                if mouse.kind == MouseKind::Down && mouse.second() && self.context_menu(view, mouse.x, mouse.y, mouse.modifiers) => {}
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
                    && let Some((_, uri)) = self.link_in(i, mouse.x, mouse.y)
                {
                    let terminal = self.panes[i].id;
                    self.open_link(view, Some(terminal), &uri);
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
                // action of its own. The session beside the browser gets the
                // keyboard then.
                if mouse.kind == MouseKind::Down
                    && !self.starting.writing()
                    && matches!(target, None | Some(Pressed::BrowserDivider(_) | Pressed::Divider(_) | Pressed::Chrome | Pressed::Edge { .. }))
                    && let Some(bar) = &self.bar
                    && bar.browsers.active.is_some()
                    && bar.browser_is_beside()
                    && let Some(id) = bar.focus()
                {
                    self.look_at(view, id);
                }
                self.point(mouse.x, mouse.y);
                match target {
                    // A tab is looked at when it is let go of where it was
                    // pressed: pressed and dragged, it is moved.
                    Some(Pressed::Tab { id, at, dragged, whole }) => match mouse.kind {
                        MouseKind::Dragged if !dragged && (mouse.x - at.0).hypot(mouse.y - at.1) >= DRAG * self.glyphs.scale => {
                            self.pressed = Some(Pressed::Tab { id, at, dragged: true, whole });
                            if let Some(bar) = &mut self.bar {
                                bar.start_drag(id, (mouse.x, mouse.y), whole);
                                view.request_frame();
                            }
                        }
                        MouseKind::Dragged if dragged => {
                            let named = self.field_for_tab(id, (mouse.x, mouse.y)).is_some();
                            if let Some(bar) = &mut self.bar {
                                bar.drag_to((mouse.x, mouse.y));
                                if named {
                                    bar.drops_nowhere();
                                }
                                view.request_frame();
                            }
                        }
                        // Into the message it is let go over, named there.
                        MouseKind::Up if dragged && let Some(target) = self.field_for_tab(id, (mouse.x, mouse.y)) => {
                            if let Some(bar) = &mut self.bar {
                                bar.cancel_drag();
                            }
                            let here = self.connection.name().to_owned();
                            self.name_talk(view, &here, id, target);
                            view.request_frame();
                        }
                        MouseKind::Up if dragged => {
                            if let Some(bar) = &mut self.bar {
                                bar.drag_to((mouse.x, mouse.y));
                                let (requests, selection) = bar.end_drag();
                                for request in requests {
                                    let _ = self.requests.send((request, None));
                                }
                                if let Some(id) = selection.filter(|_| !self.starting.writing()) {
                                    self.look_at(view, id);
                                }
                            }
                            view.request_frame();
                        }
                        // A page goes by its own title.
                        MouseKind::Up if mouse.clicks == 2 && self.bar.as_ref().is_some_and(|bar| bar.browsers.page(id).is_none()) => self.start_rename(view, Named::Tab(id)),
                        MouseKind::Up => {
                            // A pull request in front goes behind its tab,
                            // with what was written in it (0.31).
                            self.park_pull();
                            self.look_at(view, id);
                        }
                        _ => {}
                    },
                    Some(Pressed::Chrome) => {
                        if mouse.kind == MouseKind::Down {
                            self.move_window(view, mouse.clicks);
                        }
                    }
                    Some(Pressed::BrowserDivider(slot)) => {
                        let reset = mouse.kind == MouseKind::Down && mouse.clicks > 1;
                        if reset { self.pressed = None; }
                        if (reset || matches!(mouse.kind, MouseKind::Dragged | MouseKind::Up)) && let Some(bar) = &mut self.bar {
                            bar.resize_browser(slot, (!reset).then_some((mouse.x, mouse.y)));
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
                        // Who makes the panel wider wants it.
                        if right && mouse.kind == MouseKind::Dragged {
                            self.decide_panel(true);
                        }
                        let Some(bar) = &mut self.bar else { return };
                        let moved = match mouse.kind {
                            MouseKind::Down if mouse.clicks > 1 => {
                                self.pressed = None;
                                let moved = if right {
                                    bar.resize_panel(sidebar::panel::WIDTH)
                                } else {
                                    bar.reset_width()
                                };
                                self.remember_width(right, None);
                                moved
                            }
                            MouseKind::Dragged if right => bar.resize_panel(width + (at - mouse.x) / scale),
                            MouseKind::Dragged => bar.set_width(width + (mouse.x - at) / scale),
                            MouseKind::Up => {
                                let now = if right { bar.panel_width } else { bar.width() };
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
                    Some(Pressed::Find(part)) => self.card_mouse(view, part, &mouse),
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
            // Only a picture comes closer, and it has taken it.
            Event::Pinch(_) => {}
            Event::Scroll(_) if self.renaming.is_some() => {}
            Event::Scroll(scroll) => {
                if let Some(bar) = &mut self.bar && bar.owns(scroll.x)
                {
                    if bar.scroll_list(scroll.dy, scroll.precise) {
                        self.forget_pointer(view);
                        view.request_frame();
                    }
                    return;
                }
                if let Some(pane) = self.wheeled(scroll.x, scroll.y).and_then(|i| self.panes.get_mut(i)) {
                    pane.scroll(view, scroll);
                }
            }
            Event::Focus(focused) => {
                self.key = focused;
                windows::keys(view, focused);
                self.hold_keys();
                // Back from System Settings, perhaps, where the user may
                // have allowed or turned off the notifications.
                if focused {
                    self.look_after_front();
                }
                // Clear stale hover until the next pointer movement.
                if !focused {
                    self.forget_pointer(view);
                }
                let turned = std::mem::replace(&mut self.away, !focused) == focused;
                if self.tell_focus(view) | turned {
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
            Event::Drop { .. } if self.renaming.is_some() => {}
            // What is dropped is pasted into the Pane it was dropped on, as
            // Ghostty pastes it: a file by its path, escaped for a shell.
            Event::Drop { items, x, y } => {
                let target = match self.target(x, y) {
                    Some(Pressed::Pane(i)) => i,
                    _ => self.focused,
                };
                self.drop_into(view, target, items);
            }
            Event::Paste(text) => {
                // Files copied in the Finder are written as dropped ones.
                match view.pasteboard_files() {
                    files if files.is_empty() => self.terminal_paste(view, self.focused, text),
                    files => self.drop_into(view, self.focused, files.into_iter().map(Dropped::File).collect()),
                }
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
                    reply_text(&view.private_pasteboard_text().unwrap_or_default());
                }
            }
            Event::Copy if let Some(pane) = self.panes.get_mut(self.focused).filter(|pane| pane.copying()) => {
                pane.copy_command(view);
                if !pane.copy_pending() && std::mem::take(&mut self.copy_wanted) {
                    reply_text(&view.private_pasteboard_text().unwrap_or_default());
                }
            }
            // The whole Terminal's text is the Core's, and that of rows out
            // of sight: it goes on the pasteboard once the Core tells it.
            Event::Copy if let Some(request) = self.panes.get(self.focused).and_then(Pane::selects_beyond) => {
                let _ = self.requests.send((request, Some(Asker::Copied(self.copied.clone()))));
            }
            Event::Copy => {
                let text = self.panes.get(self.focused).and_then(Pane::copies);
                if let Some(text) = text
                    && let Err(reason) = view.set_pasteboard_text(&text)
                {
                    eprintln!("moonship: cannot copy: {reason}");
                }
                if std::mem::take(&mut self.copy_wanted) {
                    reply_text(&view.private_pasteboard_text().unwrap_or_default());
                }
            }
        }
    }

    /// Shows on the Dock how many Agents wait for the user, after each
    /// event, as it changes; in control mode, only for the control channel.
    fn count_waiting(&mut self) {
        let count = self.dock_count();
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

    /// Asks the Core what runs in Terminals of the computer in front, to close
    /// them together.
    fn ask_to_close(&mut self, ids: &[u32]) {
        self.ask_to_close_there(&self.connection.clone(), ids, Vec::new());
    }

    /// And in those of any computer, by the connection to it, with the pages
    /// that are to close with them.
    fn ask_to_close_there(&mut self, route: &Connection, ids: &[u32], pages: Vec<u32>) {
        let Some(to) = self.requests_to(route) else { return };
        let answers = pane::Foregrounds::default();
        for &id in ids {
            let _ = to.send((Request::Foreground { id }, Some(Asker::Closing(id, answers.clone()))));
        }
        self.foregrounds.push((route.clone(), ids.len(), answers, pages));
    }

    /// The way to ask something of a computer, in front or not.
    fn requests_to(&self, route: &Connection) -> Option<mpsc::Sender<Ask>> {
        if self.connection.same(route) { Some(self.requests.clone()) } else { self.fleet.requests(route) }
    }

    /// Puts the cards away: a question, except the one about quitting, and
    /// what the user opened. Whether one of them was in front, or the one
    /// about a hook. A name being written is kept, as after a click beside
    /// it. Search answers its own keys (`finding_input`).
    fn put_away_cards(&mut self, view: View) -> bool {
        let in_front = self.setting_up.is_some() || self.renaming.is_some() || self.screen.is_some();
        if !matches!(self.confirmation, Some(confirm::Asked { matter: confirm::Matter::Quit, .. })) {
            self.confirmation = None;
        }
        self.put_away_set_up(view);
        self.keep_name(view);
        self.close_settings(view, true);
        if in_front {
            view.request_frame();
        }
        in_front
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
        if let Some(updater) = &self.updater {
            updater.set_mode(crate::updates::itself::Itself::now().moonship);
        }
        if settings.option != self.settings.option {
            view.set_option(settings.option);
        }
        if let Some(bar) = &mut self.bar {
            bar.foot.on = settings.bar && self.role != Role::Own;
            bar.named.shown = settings.sidebar_rows;
        }
        super::talk::set_widest(settings.chat_width);
        super::talk::set_card(settings.about_card);
        super::talk::set_reading(&settings);
        super::talk::set_send_with(settings.send_with);
        let updates = (settings.agent_updates == updater::Mode::Off) != (self.settings.agent_updates == updater::Mode::Off);
        // The Core of here does of itself what these say.
        let itself = crate::updates::itself::Itself::of(&settings) != crate::updates::itself::Itself::of(&self.settings);
        let keys = (&settings.keybinds, settings.ghostty_keys) != (&self.settings.keybinds, self.settings.ghostty_keys);
        let draws = (settings.chat_pages != self.settings.chat_pages).then_some(settings.chat_pages);
        self.settings = settings;
        if self.main() {
            windows::set_settings(view, &self.settings);
            draws.into_iter().for_each(crate::claude::mods::drawing);
        }
        if keys {
            self.install_keys(view);
        }
        // The bar's count of this computer's updates goes at once where
        // they are turned off, and is asked for where they are turned on.
        if updates {
            let ids = self.bar.as_ref().filter(|bar| bar.foot.on && bar.projects.ready && bar.projects.versions).and_then(|bar| bar.projects.profiles.as_ref()).map(|profiles| profiles.iter().map(|profile| profile.id.clone()).collect::<Vec<_>>());
            if let Some(ids) = ids.filter(|_| self.keeps_up(view) && self.settings.agent_updates != updater::Mode::Off && !self.connection.remote()) {
                self.connection.ask_versions(&ids, &view.waker(), false);
            }
            self.tend_foot(view, false);
        }
        if itself && self.main() {
            self.tell_itself();
        }
        let repaint = self.theme.background != theme.background;
        self.theme = theme;
        if repaint {
            self.paint_pages(view);
        }
        self.place();
        view.request_frame();
    }

    fn woken(&mut self, view: View) {
        self.tend_windows(view);
        if self.closed {
            return;
        }
        if self.main() {
            self.tend_ended(view);
            self.refresh_machines(view);
        }
        self.tend_ways(view);
        self.tend_shown(view);
        self.follow_link(view);
        if self.reload.swap(false, Ordering::AcqRel) {
            self.reload_settings(view);
        }
        if self.forward.swap(false, Ordering::AcqRel) {
            self.read_forward(view);
        }
        self.follow_update(view);
        // What a program shown set the clipboard to.
        for pane in &self.panes {
            if let Some(text) = lock(&pane.live).clipboard.take()
                && let Err(reason) = view.set_pasteboard_text(&text)
            {
                eprintln!("moonship: cannot set the clipboard: {reason}");
            }
        }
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
        if let Some(told) = copied {
            // What the Pane shows of it, if the Core could not tell it, as of
            // rows it keeps no longer.
            let text = told.filter(|text| !text.is_empty()).or_else(|| self.panes.get(self.focused).and_then(Pane::copies));
            if let Some(text) = text
                && let Err(reason) = view.set_pasteboard_text(&text)
            {
                eprintln!("moonship: cannot copy: {reason}");
            }
            if std::mem::take(&mut self.copy_wanted) {
                reply_text(&view.private_pasteboard_text().unwrap_or_default());
            }
        }
        for (route, count, answers, pages) in std::mem::take(&mut self.foregrounds) {
            let mut told = answers.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if told.len() == count {
                let told = std::mem::take(&mut *told);
                self.close_or_ask(view, &route, told, pages);
            } else {
                drop(told);
                self.foregrounds.push((route, count, answers, pages));
            }
        }
        self.take_told(view);
        self.ask_for_its_own(view);
        if self.closes_with_its_own(view) {
            return;
        }
        self.follow_again(view);
        if let Some(alert) = self.alerts.due(Instant::now()) {
            self.deliver_alert(&self.connection.clone(), alert);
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
                reply_text(&view.private_pasteboard_text().unwrap_or_default());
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
            super::talk::let_go_pending();
            super::line_notes::flush_waiting();
            self.app.terminate();
        }
    }

    /// Takes in what the Core told of the computer in front since, and what
    /// is closed here or came back.
    fn take_told(&mut self, view: View) {
        let Some((update, snapshot)) = self.bar.as_mut().and_then(Bar::take_with_snapshot) else { return };
        // A CLI upgrade inside this window keeps every socket open.
        // The new Core sends a fresh layout even if focus never moves.
        if snapshot && !self.connection.remote() && let Some(updater) = &self.updater
            && !matches!(updater.stage(), Stage::Replaced(_))
        {
            updater.inspect();
        }
        if let Some(bar) = &mut self.bar {
            bar.sync_browser_agents(view, self.connection.name());
        }
        if let Some(bar) = &self.bar {
            self.notebooks.prune(&self.connection, |id| bar.keeps(id));
        }
        self.check_closing();
        // One gone while it was being named needs no name: the
        // field, shown no more, would still take the keys.
        if let Some(id) = self.renaming.as_ref().and_then(|renaming| renaming.what.terminal())
            && !self.bar.as_ref().is_some_and(|bar| bar.ids().contains(&id))
        {
            self.renaming = None;
        }
        if !std::mem::replace(&mut self.told, true) && self.main() {
            // Wait for the first project snapshot before showing the
            // page a window with nothing in it shows.
            if self.bar.as_ref().is_some_and(|bar| bar.ids().is_empty()) {
                self.project_actions.startup = Some(self.connection.clone());
            }
        }
        self.show_update(view, update);
        if self.main() {
            self.hear(view);
        }
        self.page_lets_by(view);
        if let Some(project) = self.bar.as_mut().and_then(Bar::take_emptied).filter(|_| !self.has_dialog() && !self.opening()) {
            self.project_emptied(view, &project);
        }
    }

    /// Whether the App's window is both the key window and on screen.
    fn in_front(&self, view: View) -> bool {
        self.key && self.on_screen(view)
    }

    fn on_screen(&self, view: View) -> bool {
        if self.control { self.visible } else { view.on_screen() }
    }

    /// Whether it reads anew by itself what nobody tells it of, such as a
    /// file it shows or what a plan has left: while it has the keys, and
    /// while it stands in sight beside another window of Moonship's that
    /// has them.
    fn keeps_up(&self, view: View) -> bool {
        self.key || windows::in_front().is_some() && self.on_screen(view)
    }

    /// Delivers a due Alert: what the window in front does not hold posts
    /// system notifications inside a real `Moonship.app` bundle (asking
    /// authorization on the first one), as all does while none is in front;
    /// otherwise, or if authorization is denied or unanswered, plays the
    /// sound itself as before.
    fn deliver_alert(&mut self, route: &Connection, alert: Alert) {
        // What rings is as the settings say of its kind and its workspace.
        let Some((alert, ways)) = self.alert_ways(route, &alert) else { return };
        self.say_elsewhere(route, &alert);
        let sound = self.settings.sounds && ways.has(crate::notifications::Ways::SOUND);
        let own = sound && self.settings.rings.sound().is_some();
        let away = Alert { sound: alert.sound, ids: self.not_in_front(route, &alert.ids) };
        if ways.has(crate::notifications::Ways::SYSTEM) && !away.ids.is_empty() && self.notifications.available() {
            match self.notifications.auth() {
                Some(Auth::Granted) => {
                    let posted = self.post_notifications(route, &away, sound && !own);
                    if own || sound && !posted && away.ids != alert.ids {
                        self.sound_alert(alert);
                    }
                    return;
                }
                Some(Auth::NotAsked) => {
                    self.notifications.request_authorization();
                }
                Some(Auth::Asking | Auth::Denied) | None => {}
            }
        }
        if sound {
            self.sound_alert(alert);
        }
    }

    /// Posts one notification per waiting Terminal in `alert`, carrying
    /// Moonship's alert sound on the single most urgent Terminal when sounds
    /// are enabled. Whether one of them waits yet.
    fn post_notifications(&mut self, route: &Connection, alert: &Alert, sounds: bool) -> bool {
        let origin = if self.connection.same(route) { self.bar.as_ref() } else { self.fleet.bar(route) };
        let Some(bar) = origin else { return false };
        let ids: Vec<u32> = alert.ids.iter().copied().filter(|&id| bar.needs(id)).collect();
        if ids.is_empty() {
            return false;
        }
        let sound_carrier = ids.iter().copied().find(|&id| bar.alert_sound(id) == Some(alert.sound)).or_else(|| ids.first().copied());
        let sound_file = alert.sound.file();
        let resolved_sound = if !sounds {
            notify::Sound::None
        } else if notify::bundle_has_resource(sound_file) {
            notify::Sound::Named(sound_file)
        } else {
            notify::Sound::Default
        };
        let items: Vec<(u32, String, String)> = ids.into_iter().map(|id| (id, bar.name(id).into_owned(), bar.banner_words(id))).collect();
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
        true
    }

    /// Handles a click on a notification for Terminal `id`: brings the App
    /// forward and, if that Terminal is still open, shows it as a click on its
    /// Sidebar row does. One of a pull request goes to that, as its row in
    /// the bell's list does. What is in another window is that one's to show,
    /// which comes forward.
    fn notification_clicked(&mut self, view: View, id: Option<u32>) {
        if let Some((there, word)) = id.and_then(|id| self.asked_elsewhere(view, id)) {
            let _ = windows::tell(there, word);
            return windows::bring_forward(there, self.control);
        }
        if self.control {
            self.forwarded += 1;
        } else {
            view.bring_forward();
        }
        if let Some(token) = id {
            self.clear_front(view);
            if self.go_to_shown(view, token) {
                return;
            }
            if let Some(entry) = self.delivered.get(&token) {
                self.visit_terminal(view, &entry.route.clone(), entry.terminal);
            } else if !self.connection.remote() {
                self.visit_terminal(view, &self.connection.clone(), token);
            }
        }
    }

    /// Makes room for what was asked for from outside the window: it shows
    /// whatever was in front, as with a command that goes to a Terminal.
    fn clear_front(&mut self, view: View) {
        self.put_away_cards(view);
        self.put_folders_away();
        self.finding = None;
        self.agent_picker = None;
        self.agents_card = None;
        self.take_actions_page(view);
        self.projects_page = None;
        self.tasks_page = None;
        self.pulls_page = None;
        self.usage_popover = None;
        self.awake_card = None;
        self.comparing = None;
        self.computers = None;
        self.notes = None;
        self.set_aside();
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
    /// to need the user, unless the user sees it, on screen in the window
    /// at the front; those that come together sound once. Decided as the
    /// Core tells it, drawn or not.
    fn hear(&mut self, view: View) {
        self.tell_sight(view);
        let seen = windows::seen(self.connection.name());
        let Some(bar) = &self.bar else { return };
        if self.alerts.hear(&bar.ids(), bar.heard(), |id| seen.contains(&id), Instant::now()) {
            view.waker().wake_after(alerts::MERGE);
        }
    }

    /// What a pixel of the window is: a row of the Sidebar, or a Pane.
    fn target(&self, x: f64, y: f64) -> Option<Pressed> {
        if let Some(card) = self.find_bar().filter(|card| card.inside(x, y)) {
            return Some(Pressed::Find(card.part_at(x, y)));
        }
        match &self.bar {
            None => Some(Pressed::Pane(self.focused)),
            Some(bar) if bar.edge_at(x, y) => Some(Pressed::Edge { at: x, width: bar.width(), right: false }),
            Some(bar) if bar.owns(x) => bar.moves_window(x, y).then_some(Pressed::Chrome),
            // `chrome_input` answers for it.
            Some(bar) if bar.button_at(x, y).is_some() => None,
            Some(bar) if bar.panel_grip(x, y) => {
                Some(Pressed::Edge { at: x, width: f64::from(bar.panel()?.width) / self.glyphs.scale, right: true })
            }
            Some(bar) if let Some(slot) = bar.page_in_sight().filter(|slot| slot.grabbed(x, y, self.glyphs.scale)) => Some(Pressed::BrowserDivider(slot)),
            Some(bar) if let Some(id) = bar.tab_at(x, y) => Some(Pressed::Tab { id, at: (x, y), dragged: false, whole: true }),
            Some(bar) if bar.moves_window(x, y) => Some(Pressed::Chrome),
            // The browser by its tab or by its head, or one of its pages.
            Some(bar) if let Some((id, whole)) = bar.browser_at(x, y) => Some(Pressed::Tab { id, at: (x, y), dragged: false, whole }),
            // The Terminals are behind the page new work is written on.
            Some(_) if self.starting.writing() => None,
            Some(bar) if let Some(divider) = bar.divider_at(x, y) => Some(Pressed::Divider(divider)),
            Some(bar) if let Some(id) = bar.header_at(x, y) => Some(Pressed::Tab { id, at: (x, y), dragged: false, whole: false }),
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

    /// The card and the row under the pointer, which moved, show their
    /// buttons while nothing is pressed and no card is shown over the
    /// window. A button pressed keeps them as they were, to be let go of
    /// over it; any other press shows none.
    fn point_bar(&mut self, view: View, x: f64, y: f64) {
        let at = match self.pressed {
            _ if self.held.is_some() => return,
            Some(_) => None,
            None => (self.confirmation.is_none() && self.setting_up.is_none() && self.screen.is_none()).then_some((x, y)),
        };
        if let Some(bar) = &mut self.bar
            && bar.point_at(at)
        {
            view.tool_tip(bar.tip().as_deref());
            view.request_frame();
        }
        self.point_card(view, Some((x, y)));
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
        self.point_card(view, None);
    }

    /// Underlines the link the pointer is over with ⌘ held, and shows a
    /// hand over it.
    fn hover(&mut self, view: View, x: f64, y: f64, held: usize) {
        self.pointed = Some((x, y));
        let found = match (held & LINK_MODIFIERS != 0, self.target(x, y)) {
            (true, Some(Pressed::Pane(i))) => self.link_in(i, x, y).map(|(link, uri)| (i, link, uri)),
            _ => {
                self.named = None;
                None
            }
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

    /// Files of a chat are dragged out, to where they are let go.
    fn drag_out(&mut self, view: View, paths: Vec<String>) {
        if self.control {
            self.links_opened.extend(paths.into_iter().map(|path| format!("dragged {path}")));
        } else {
            desktop::drag::files(view, &paths);
        }
    }

    /// Shows a file in its folder, as the system shows one.
    fn show_file(&mut self, path: &str) {
        if self.control {
            self.links_opened.push(path.to_owned());
        } else if let Err(reason) = native::show_file(path) {
            eprintln!("moonship: {reason}");
        }
    }

    /// Has the system open a picture of a conversation: as a file of its
    /// own, which goes after a day.
    fn open_picture(&mut self, name: &str, bytes: &[u8]) {
        match super::talk::pictures::kept(name, bytes) {
            Ok(path) if self.control => self.links_opened.push(path.display().to_string()),
            Ok(path) => {
                if let Err(reason) = native::open_url(&format!("file://{}", path.display())) {
                    eprintln!("moonship: {reason}");
                }
            }
            Err(reason) => eprintln!("moonship: {reason}"),
        }
    }

    /// Shows what the pointer is over: a resize pointer over a divider, or
    /// dragging one; over a Terminal's text, a text pointer, unless its
    /// program takes the mouse; else an arrow.
    fn point(&mut self, x: f64, y: f64) {
        self.pointer = match self.pressed.or_else(|| self.target(x, y)) {
            None if self.bar.as_ref().is_some_and(|bar| bar.list_action_at(x, y).is_some() || bar.button_at(x, y).is_some()) => Pointer::Link,
            Some(Pressed::Pane(_)) if self.link.is_some() => Pointer::Link,
            Some(Pressed::BrowserDivider(slot)) if slot.across() => Pointer::ResizeAcross,
            Some(Pressed::BrowserDivider(_)) => Pointer::ResizeDown,
            Some(Pressed::Divider(divider)) if divider.across() => Pointer::ResizeAcross,
            Some(Pressed::Divider(_)) => Pointer::ResizeDown,
            Some(Pressed::Edge { .. }) => Pointer::ResizeAcross,
            Some(Pressed::Pane(i)) if self.panes.get(i).is_some_and(|pane| lock(&pane.live).screen.modes().mouse == vt::MouseTracking::None) => Pointer::Text,
            Some(Pressed::Find(part)) => self.card_pointer(part),
            _ => Pointer::Arrow,
        };
        // AppKit may show the arrow again behind our back: set it each time.
        native::set_pointer(self.pointer);
    }

    /// Does what a key the App keeps for itself does, whatever the program
    /// asked for, by the key's place on a U.S. keyboard, whatever the
    /// layout: ⌘1 to ⌘9 show the Sidebar's workspaces by their places; and
    /// the keys of the menus' commands, for a layout whose characters the
    /// menus do not know them by. Whether it was such a key.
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
        // A narrow window shows it over the card, until something is chosen.
        if bar.narrow() {
            bar.peek(!bar.peeking());
            return view.request_frame();
        }
        // Beside a page that fills the window it comes back with the rest.
        if self.unfill(view) && self.bar.as_ref().is_some_and(|bar| !bar.hidden()) {
            return;
        }
        let Some(bar) = &mut self.bar else { return };
        let hidden = !bar.hidden();
        bar.hide(hidden);
        if !self.control && self.main() {
            native::remember(SIDEBAR_HIDDEN, hidden);
        }
        self.name_sidebar(view);
        self.place();
        view.request_frame();
    }

    /// What the menu says it does with the Sidebar.
    fn name_sidebar(&self, view: View) {
        let away = self.bar.as_ref().is_some_and(|bar| bar.hidden() || bar.fills().is_some());
        if let Err(reason) = view.retitle(Command::ToggleSidebar as isize, if away { SHOW_SIDEBAR } else { HIDE_SIDEBAR }) {
            eprintln!("moonship: {reason}");
        }
    }

    /// Keeps how wide the Sidebar is for the next launch, or forgets it, for
    /// the width it starts at; in control mode, which must leave the user's
    /// defaults alone, it keeps what it would tell them instead.
    fn remember_width(&mut self, right: bool, width: Option<f64>) {
        if !self.main() {
            return;
        }
        let key = if right { PANEL_WIDTH } else { SIDEBAR_WIDTH };
        if self.control {
            self.told_defaults.push(format!("{key} {}", width.map_or("-".into(), |width| width.to_string())));
        } else {
            native::remember_number(key, width);
        }
    }

    /// Turns Secure Keyboard Entry on or off, as the App's menu asks, for
    /// every window, and remembers it.
    fn toggle_secure_keyboard(&mut self) {
        let on = !windows::secure();
        if !self.control {
            native::remember(SECURE_KEYBOARD, on);
        }
        for view in windows::set_secure(on) {
            if let Err(reason) = view.check(Command::SecureKeyboardEntry as isize, on) {
                eprintln!("moonship: {reason}");
            }
        }
        self.hold_keys();
    }

    /// Holds the keys for the App while Secure Keyboard Entry is on and its
    /// window has them, and lets them go otherwise: macOS keeps them from
    /// every other app while held, so they are never held from behind, as
    /// Ghostty and iTerm2 let them go. A test only tells it.
    fn hold_keys(&mut self) {
        let hold = windows::secure() && self.key;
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

    /// Opens a shell as a login shell, or the command the settings give, at
    /// the end of the Sidebar, and shows it once it is open: in the folder
    /// the Terminal with keys works in, as Terminal.app, Ghostty and Rex
    /// open a tab, or else in the folder the settings give, as Ghostty's
    /// `working-directory` is second to it, also when that folder is gone.
    fn new_terminal(&mut self, view: View) {
        let (argv, start, env) = self.connection.shell(&self.settings);
        let front = self.panes.get(self.focused).and_then(|pane| {
            let bar = self.bar.as_ref()?;
            if !bar.projects.ready
                && let Some(ws) = bar.projects.workspace(pane.id).filter(|w| !w.folder.is_empty())
            {
                return Some(ws.folder.as_str());
            }
            bar.works_in(pane.id)
        });
        let here = front.or_else(|| self.bar.as_ref()?.held_folder());
        let cwd =
            here.filter(|folder| self.connection.remote() || std::path::Path::new(folder).is_dir()).map_or(start, str::to_owned);
        self.start_terminal(view, Request::Open { argv, cwd, env }, None);
    }

    /// Opens a coding agent in a tab of its own, in the workspace in front,
    /// in the form the settings say.
    fn open_agent(&mut self, view: View, agent: agents::Agent) {
        self.open_agent_as(view, agent, None);
    }

    /// The same, as a chat or in a Terminal.
    fn open_agent_as(&mut self, view: View, agent: agents::Agent, chat: Option<bool>) {
        let Some(bar) = &self.bar else { return };
        let workspace = bar.tabs_go_to().cloned();
        self.page_gives_way(view);
        self.open_agent_in(view, workspace, agent, chat);
    }

    /// What an agent is started as, wherever one is started: `chat:NAME`
    /// where the computer can talk with it in a chat (CONTRACT.md §2,
    /// "Starting one") and that form is asked for, or the settings say it;
    /// else its own name, for its own program in a Terminal.
    pub(super) fn program_for(&self, name: &str, chat: Option<bool>) -> String {
        let name = name.strip_prefix("chat:").unwrap_or(name);
        let can = self.bar.as_ref().is_some_and(|bar| bar.projects.chat_agents.iter().any(|a| a == name));
        if can && chat.unwrap_or(self.settings.chat) && !name.is_empty() { format!("chat:{name}") } else { name.to_owned() }
    }

    fn open_agent_in(&mut self, view: View, workspace: Option<super::projects::Workspace>, agent: agents::Agent, chat: Option<bool>) {
        let program = self.program_for(agent.chat_name(), chat);
        let Some(bar) = &self.bar else { return };
        let (mut argv, start, env) = self.connection.shell(&Settings { command: agent.name().into(), ..self.settings.clone() });
        // The model and effort chosen on the card for this agent on an
        // earlier computer: one with profiles starts it as its profile says.
        let choice = if bar.projects.agent_models && bar.projects.profiles.is_none() { self.connection.told(agent.name()) } else { Default::default() };
        if program.starts_with("chat:") {
            // The computer makes its own chat program of the one word.
            argv = vec![program];
            argv.extend(crate::chat::told(&choice));
        } else {
            if self.connection.remote() {
                argv.push(agent.name().to_owned());
            }
            if !choice.model.is_empty() {
                argv.extend(crate::models::flags(agent.name(), &choice.model, &choice.effort));
            }
        }
        if let Some(request) = self.agent_request(workspace, argv, start, env) {
            self.start_terminal(view, request, Some(agent.title()));
        }
    }

    /// Opens a profile in a tab of its own, in the workspace given or the
    /// one in front, as a chat or in a Terminal. `(model, effort)` as
    /// `start_words` takes them: the profile's own to start it as it is set
    /// up.
    pub(super) fn open_profile_in(&mut self, view: View, workspace: Option<super::projects::Workspace>, profile: &super::new_tab::Profile, chat: bool, set: (&str, &str)) {
        self.open_profile_saying(view, workspace, profile, chat, set, None);
    }

    /// The same, `said` to it as its first words.
    pub(super) fn open_profile_saying(&mut self, view: View, workspace: Option<super::projects::Workspace>, profile: &super::new_tab::Profile, chat: bool, (model, effort): (&str, &str), said: Option<&str>) {
        let Some(bar) = &self.bar else { return };
        let workspace = workspace.or_else(|| bar.tabs_go_to().cloned());
        let (_, start, env) = self.connection.shell(&self.settings);
        let mut argv = super::new_tab::start_words(profile, chat, model, effort);
        argv.extend(said.into_iter().flat_map(|said| ["--first".to_owned(), said.to_owned()]));
        let Some(request) = self.agent_request(workspace, argv, start, env) else { return };
        self.page_gives_way(view);
        self.set_aside();
        let Some(answer) = self.press_opens(view, profile.title.clone(), false) else { return };
        self.opening_for(&request);
        if self.requests.send((request, Some(Asker::Opened(answer)))).is_err() {
            self.opening_failed(view, "Could not open terminal.");
        }
    }

    /// What opens an agent that runs `argv` in a tab of its own: in the
    /// workspace given, by its name where the computer knows names, else by
    /// its folder; with none, where the Terminal in front works, else in
    /// `start`.
    fn agent_request(&self, workspace: Option<super::projects::Workspace>, argv: Vec<String>, start: String, env: Vec<String>) -> Option<Request> {
        let bar = self.bar.as_ref()?;
        let here = bar.focus().and_then(|id| bar.works_in(id)).or_else(|| bar.held_folder()).map_or(start, str::to_owned);
        Some(Self::request_in(bar, &self.connection, workspace, argv, here, env))
    }

    /// The same on the computer whose list is `bar`: with no workspace in
    /// the folder `here`.
    fn request_in(bar: &Bar, route: &Connection, workspace: Option<super::projects::Workspace>, argv: Vec<String>, here: String, env: Vec<String>) -> Request {
        // Another computer of before 0.17 looks for an agent outside its
        // PATH only when it is asked by folder.
        let shared = |ws: &super::projects::Workspace| bar.projects.workspaces.iter().filter(|other| other.folder == ws.folder).count() > 1;
        let named = bar.projects.named_workspaces && (bar.projects.tasks || !route.remote() || workspace.as_ref().is_some_and(shared));
        match workspace {
            Some(ws) if named => Request::WorkspaceProgram { workspace: ws.id, argv, cwd: ws.folder, env },
            // The workspace is found by its folder.
            Some(ws) if !ws.folder.is_empty() => Request::Open { argv, cwd: ws.folder, env },
            _ => Request::Open { argv, cwd: here, env },
        }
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

    /// Another shell in the workspace in front, in its own folder.
    fn new_tab(&mut self, view: View) {
        if self.starting.writing() {
            return self.tab_from_page(view);
        }
        let there = self.bar.as_ref().filter(|bar| bar.projects.ready).and_then(|bar| match bar.selection() {
            Some(id) => bar.workspace_id(id),
            None => bar.tabs_go_to().map(|ws| ws.id.as_str()),
        });
        match there.map(str::to_owned) {
            Some(workspace) => self.open_workspace_tab(view, workspace),
            None => self.new_terminal(view),
        }
    }

    /// Opens a shell, or the command the settings give, beside Terminal
    /// `id`, in its folder, on a side as `Join` numbers them, and shows it.
    fn open_beside(&mut self, view: View, id: u32, side: u32) {
        let (argv, cwd, env) = self.connection.shell(&self.settings);
        self.start_terminal(view, Request::Beside { id, side, argv, cwd, env, focus: true }, None);
    }

    /// Step through the active workspace, wrapping at either end.
    fn step_terminal(&mut self, view: View, by: isize) {
        let Some(bar) = &self.bar else { return };
        let ids: Vec<u32> = bar.in_turn().into_iter().filter_map(|tab| if let Tab::Panes(ids) = tab { ids.first().copied() } else { None }).collect();
        let Some(at) = bar.selection().and_then(|focus| ids.iter().position(|&id| id == focus)) else { return };
        let id = ids[(at as isize + by).rem_euclid(ids.len() as isize) as usize];
        self.look_at(view, id);
    }

    /// Goes to a row of the list by its place there.
    fn show_row(&mut self, view: View, place: usize) {
        if let Some(action) = self.bar.as_ref().and_then(|bar| bar.row_action(place)) {
            self.list_action(view, action);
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

    /// Moves a divider of the focused Pane a step toward `side`, or that of
    /// the browser beside it; the Core tells the Split as it is then.
    fn nudge(&mut self, view: View, side: Side) {
        let Some(bar) = &mut self.bar else { return };
        let request = if bar.browsers.active.is_some() { None } else { bar.nudge(side) };
        if let Some(request) = request {
            let _ = self.requests.send((request, None));
        } else if bar.nudge_browser(side) {
            self.place();
            view.request_frame();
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
        // The browser fills the window.
        if let Some(key) = self.bar.as_ref().and_then(|bar| bar.browsers.selection()) {
            return self.fill_window(view, key);
        }
        if self.bar.as_mut().is_some_and(Bar::toggle_zoom) {
            self.show(view);
        }
    }

    /// Shows a Terminal's row, its keys going to it; the Core keeps where
    /// the user looked. The page new work is written on gives way to it.
    fn look_at(&mut self, view: View, id: u32) {
        self.page_gives_way(view);
        self.select(view, id, true);
    }

    fn select(&mut self, view: View, key: u32, focus_browser: bool) {
        if self.page_wanted(view, key) {
            return;
        }
        self.leave_document();
        let Some(bar) = &mut self.bar else { return };
        let leaving_browser = bar.browsers.active.is_some();
        bar.look_at(key);
        let page = bar.browsers.active;
        if let Some(id) = bar.focus() {
            let _ = self.requests.send((Request::Focus { id }, None));
        }
        self.show(view);
        self.claim_size();
        if focus_browser && let Some(page) = page {
            let _ = self.browser(view, &format!("focus {page}"));
        } else if leaving_browser && page.is_none() {
            let _ = self.browser(view, "focus-terminal");
        }
        view.request_frame();
    }

    /// Shows the Terminals the Sidebar's focused row holds: attaching to
    /// those not shown yet, letting go of those no longer shown.
    fn show(&mut self, view: View) {
        self.show_update(view, sidebar::Update::Refresh);
    }

    fn show_update(&mut self, view: View, update: sidebar::Update) {
        if self.awaits(view) {
            return;
        }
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
                    if let Some(at) = self.typed.iter().position(|(of, _)| *of == id) {
                        pane.go_on_with(self.typed.remove(at).1);
                    }
                    let waker = view.own_waker();
                    std::thread::spawn(move || pane::read(stream, id, &live, &waker));
                    self.panes.push(pane);
                }
                Err(reason) => eprintln!("moonship: cannot show terminal {id}: {reason}"),
            }
        }
        self.typed.clear();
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
    /// they have seen: it waits in no Attention strip. With nobody at the
    /// window nobody has. Whether the Sidebar changed.
    fn tell_focus(&mut self, view: View) -> bool {
        let front = self.in_front(view);
        let now = self.panes.get(self.focused).map(|pane| pane.id).filter(|_| front);
        let mut changed = false;
        if let Some(bar) = &mut self.bar {
            changed = bar.look(now.filter(|_| self.hands.sees(Instant::now())));
            if let Some(id) = bar.seen() {
                // Not by asking for it as the front once more: another may
                // have been asked for since that this window has not heard
                // of yet. That one would go from under who types in it.
                let _ = self.requests.send((crate::rows::seen_alone(id), None));
            }
        }
        self.take_front(now);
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
            screen.problems(&self.problems);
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
    /// Describes it to its tests, which have seen it so from then on.
    fn tell(&mut self) -> String {
        self.settle_as_drawn();
        if self.still {
            return self.describe();
        }
        let told = super::page::told(|| self.describe());
        self.talks.seen();
        told
    }

    fn describe(&self) -> String {
        // As the next frame will have it: a card may have closed since the last.
        if let Some(bar) = &self.bar {
            // Nothing is known to be open before the computer said so.
            bar.covered.set(!self.told || self.starting.in_front() || self.connection.identity_notice().is_some());
            bar.lit.set(self.agent_picker_lit());
        }
        self.tell_chat_lines(false);
        let mut rows = self.bar.as_ref().map(Bar::describe).unwrap_or_default();
        if self.bar.as_ref().is_some_and(|bar| bar.projects.ready) {
            rows.push_str("projects-ready\n");
        }
        self.describe_opening(&mut rows);
        self.describe_sent_notes(&mut rows);
        self.describe_link(&mut rows);
        self.describe_addresses(&mut rows);
        self.describe_drops(&mut rows);
        self.describe_carried_row(&mut rows);
        self.describe_snapping(&mut rows);
        if let Some(bar) = &self.bar {
            self.talks.describe(&self.connection, bar, self.glyphs.scale, &mut rows);
        }
        self.webs.describe(&mut rows);
        self.describe_voice(&mut rows);
        self.describe_aloud(&mut rows);
        if let Some(key) = self.behind() {
            let name = self.editors.file(key).and_then(|f| f.path()).unwrap_or("Changes");
            rows.push_str(&format!("behind {name} {}\n", self.review_area()));
        }
        rows.push_str(&self.describe_shipping());
        if let Some(bar) = &self.bar
            && bar.panel == sidebar::Panel::Files
            && let Some(panel) = bar.panel_area()
        {
            self.explorer.describe(panel, self.glyphs.scale, &mut rows);
        }
        self.describe_devices(&mut rows);
        if let Some(host) = self.connection.host() {
            let state = host.state();
            let waits = |live: &pane::Live| live.accepting().is_none() && !live.over();
            let syncing = self.connection.stale() || self.panes.iter().any(|p| waits(&lock(&p.live)));
            rows.push_str(&format!("bridge {} 0 0 0 0 {}\n", host.name, if syncing && state == "online" { "syncing" } else { state }));
        }
        let panes: String = self
            .panes
            .iter()
            .map(|pane| format!("pane {} {} {} {} {}\n", pane.id, pane.at.0, pane.at.1, pane.room.0, pane.room.1))
            .chain(self.panes.get(self.focused).filter(|_| self.pane_has_keys() && !self.pull_has_keys()).map(|pane| format!("pane-keys {} {} {} {} {}\n", pane.id, pane.at.0, pane.at.1, pane.room.0, pane.room.1)))
            .collect();
        let now = Instant::now();
        let scrollers: String = self
            .panes
            .iter()
            .filter_map(|pane| Some((pane.id, pane.thumb(&lock(&pane.live), now)?)))
            .map(|(id, thumb)| format!("scroller {id} {} {} {} {}\n", thumb.x, thumb.y, thumb.width, thumb.height))
            .collect();
        let screen = self.describe_settings();
        let setting_up = self.setting_up.as_ref().map(|card| card.describe(self.size, self.glyphs.scale)).unwrap_or_default();
        let finding = self.describe_card();
        let renaming = match (self.name_field(), &self.renaming) {
            (Some(field), Some(renaming)) => field.describe(renaming),
            _ => String::new(),
        };
        let context: String = self.context.iter().flatten().enumerate().filter_map(|(i, item)| match item {
            MenuItem::Action(title, ..) | MenuItem::Command(title, ..) => Some(format!("context {i} 0 0 0 0 {title}\n")),
            MenuItem::Choice(title, _) => Some(format!("context {i} 0 0 0 0 {}\n", shown_title(title))),
            MenuItem::Chosen(title, _) => Some(format!("context {i} 0 0 0 0 {0}\ncontext-holds {i} 0 0 0 0 {0}\n", shown_title(title))),
            MenuItem::Heading(title) => Some(format!("context-heading {i} 0 0 0 0 {title}\n")),
            _ => None,
        }).collect();
        rows.push_str(&self.describe_starting());
        rows.push_str(&self.describe_request());
        if let Some(finder) = &self.finding { rows.push_str(&finder.describe(self.size, self.glyphs.scale)); }
        rows.push_str(&self.describe_switcher());
        rows.push_str(&self.describe_agent_picker());
        rows.push_str(&self.describe_fall());
        rows.push_str(&self.describe_agents_card());
        rows.push_str(&self.describe_updates_page());
        rows.push_str(&self.describe_tasks_page());
        rows.push_str(&self.describe_pulls_page());
        rows.push_str(&self.describe_actions_page());
        rows.push_str(&self.describe_pull_page());
        rows.push_str(&self.describe_pull_marks());
        rows.push_str(&self.describe_welcome());
        rows.push_str(&self.describe_browser_more());
        rows.push_str(&self.describe_projects_page());
        rows.push_str(&self.describe_mcp_page());
        rows.push_str(&self.describe_usage());
        rows.push_str(&self.describe_awake());
        rows.push_str(&self.describe_compare());
        rows.push_str(&self.describe_tidy());
        // What waits under Settings or a page of the middle is not in sight.
        let middle = self.screen.is_some() || self.middle_open();
        if let Some(f) = self.files.as_ref().filter(|_| !middle) { rows.push_str(&f.describe(self.file_area(), self.glyphs.scale, &self.theme)); }
        if let Some(changes) = self.changes.as_ref().filter(|_| !middle) { rows.push_str(&changes.describe(self.review_area(), self.glyphs.scale, &self.theme)); }
        rows.push_str(&self.describe_computers());
        rows.push_str(&self.describe_allowing());
        rows.push_str(&self.describe_recents());
        self.describe_floating(&mut rows);
        if let Some(n) = &self.notes { n.describe(&mut rows); }
        if let Some(asked) = &self.confirmation { rows.push_str(&asked.question.describe(self.size, self.glyphs.scale)); }
        rows + &panes + &scrollers + &screen + &setting_up + &finding + &renaming + &context + &self.describe_failure_bar() + &self.describe_asked_lines() + &self.describe_sleeping()
    }

    /// Writes a new name over that of Terminal `id`, all of it selected: in
    /// its row of the list or on its tab, wherever the user asked for it.
    fn start_rename(&mut self, view: View, what: Named) {
        let (Some(bar), Some(id)) = (&self.bar, what.terminal()) else { return };
        if !bar.ids().contains(&id) {
            return;
        }
        // Its row may have gone meanwhile.
        let what = if bar.name_place(&what).is_some() { what } else { Named::Tab(id) };
        self.renaming = Some(Prompt::new(what, bar.name(id).into_owned()));
        self.leave_pages(view);
        // One behind the dots, or of another workspace, comes to the front.
        if self.name_field().is_none() {
            self.look_at(view, id);
        }
        view.request_frame();
    }

    fn rename_workspace(&mut self, view: View, id: String) {
        let Some(bar) = &self.bar else { return };
        let Some(name) = bar.work_name(&id) else { return };
        self.renaming = Some(Prompt::new(Named::Workspace(id), name));
        self.leave_pages(view);
        view.request_frame();
    }

    /// The name of a row of a computer that is not in front is written where it
    /// stands, and the person stays where they are.
    fn rename_there(&mut self, view: View, computer: String, row: crate::rows::Row) {
        let Some(bar) = self.list_named(&computer) else { return };
        let name = match &row {
            crate::rows::Row::Terminal(id) => bar.has_terminal(*id).then(|| bar.name(*id).into_owned()),
            crate::rows::Row::Workspace(id) => bar.work_name(id),
        };
        let Some(name) = name else { return };
        self.renaming = Some(Prompt::new(Named::There(computer, row), name));
        self.leave_pages(view);
        view.request_frame();
    }

    /// The name as it is written by now is the new one.
    fn keep_name(&mut self, view: View) {
        let Some(renaming) = self.renaming.take() else { return };
        let here = self.connection.clone();
        match renaming.given() {
            Some((Named::Tab(id) | Named::Row(id), name)) => self.name_terminal(view, &here, id, name),
            Some((Named::Workspace(id), name)) => self.name_work(view, &here, id, name),
            Some((Named::There(computer, row), name)) => {
                if let Some(route) = self.route_of(&computer) {
                    match row {
                        crate::rows::Row::Terminal(id) => self.name_terminal(view, &route, id, name),
                        crate::rows::Row::Workspace(id) => self.name_work(view, &route, id, name),
                    }
                }
            }
            None => {}
        }
        view.request_frame();
    }

    /// Gives a piece of work of a computer a name, and its first agent with it.
    fn name_work(&mut self, view: View, route: &Connection, id: String, name: String) {
        let (Some(to), Some(bar)) = (self.requests_to(route), self.bar_of(route)) else { return };
        let kept = bar.keeps_names();
        let first = bar.first_agent(&id, false);
        if let Some(first) = bar.first_agent(&id, kept).filter(|_| !name.trim().is_empty()) {
            let own = if kept { String::new() } else { name.clone() };
            let _ = to.send((Request::Rename { id: first, name: own }, None));
        }
        if let Some(first) = first {
            self.call(view, route, first, &name);
        }
        self.name_workspace(view, route, id, name);
    }

    /// Gives a Terminal of a computer a name, on its tab, in its row or over
    /// its chat. The first agent of a piece of work and the work have one: it
    /// is given to the work, which keeps it once the tab is closed.
    fn name_terminal(&mut self, view: View, route: &Connection, id: u32, name: String) {
        let (Some(to), Some(bar)) = (self.requests_to(route), self.bar_of(route)) else { return };
        let with = Some(bar).filter(|bar| bar.keeps_names()).and_then(|bar| bar.named_with(id));
        self.call(view, route, id, &name);
        match with {
            Some((workspace, own)) if !name.trim().is_empty() => {
                if own {
                    let _ = to.send((Request::Rename { id, name: String::new() }, None));
                }
                self.name_workspace(view, route, workspace, name);
            }
            _ => {
                let _ = to.send((Request::Rename { id, name }, None));
            }
        }
    }

    /// What Copy copies where text is typed: what is selected in a field of
    /// the settings screen, in the switcher or in the card that names a
    /// Terminal, and nothing where nothing is. `None` where Copy is the
    /// Terminal's: with no card in front, and nothing selected in the find
    /// bar.
    fn typed_in(&self) -> Option<Option<&str>> {
        if let Some(renaming) = &self.renaming {
            return Some(renaming.copied());
        }
        let sought = self.panes.get(self.focused).and_then(Pane::says)?.text?;
        sought.selected_text().map(Some)
    }

    /// The card that names a Terminal, laid out over the Main area, while
    /// it shows and its Terminal is still there.
    fn name_field(&self) -> Option<Field> {
        let (rect, style) = self.bar.as_ref()?.name_place(&self.renaming.as_ref()?.what)?;
        Some(Field::new(rect, style, self.glyphs.scale))
    }

    /// A key pressed while a name is changed: Return keeps what is written,
    /// Escape leaves it as it was, and every other key is the field's.
    fn rename_key(&mut self, view: View, key: &native::Key) {
        if key.kind != Some(KeyKind::Down) {
            return;
        }
        let Some(renaming) = &mut self.renaming else { return };
        let typed: String = key.text.chars().filter(|c| !c.is_control()).collect();
        if key.composing {
            renaming.type_in(&typed, false);
            view.request_frame();
            return;
        }
        match key.code {
            ESCAPE => self.renaming = None,
            RETURN | ENTER => self.keep_name(view),
            _ => {
                renaming.edit(|name| name.edit_key(view, key));
            }
        }
        view.request_frame();
    }

    fn draw(&mut self, view: View) {
        #[cfg(target_os = "linux")]
        self.sync_frame(view);
        self.clear_middle();
        // The page Settings shows in its place, opened or put away.
        self.tend_settings_pages(view);
        self.tend_sign_in(view);
        // The bar shows the account of the session in front (0.31).
        self.tend_front_account();
        // A pull request's diff, laid out while the window may still change.
        let pull_files = self.draw_pull_files(view);
        // The card under a chat's name goes once another surface takes the
        // front: a page, a card, Settings, a file or a review (0.31).
        if self.has_dialog() {
            self.close_chat_cards(view);
        }

        self.voice_frame();
        self.aloud_frame();
        self.sync_explorer(view);
        self.sync_devices(view);
        self.follow_plus();
        // A selection held past its Terminal's edge goes on in the history.
        if let Some(Pressed::Pane(i)) = self.pressed && let Some(pane) = self.panes.get_mut(i) {
            pane.pull_on(view);
        }
        // The window is called after the Terminal with keys, as Terminal.app's,
        // Ghostty's and iTerm2's are: in Mission Control, the Window menu
        // and VoiceOver. While new work is written it is called so.
        if self.bar.is_some() || self.connection.remote() {
            let front = match &self.bar {
                Some(_) if self.starting.card().is_some_and(|card| card.turns().is_none()) => Some(Cow::Borrowed("New Work")),
                bar => bar.as_ref().and_then(|b| b.selection().map(|id| b.name(id))),
            };
            // One of its own goes by what it holds first.
            let title = match (self.bar.as_ref().and_then(Bar::window_name), front) {
                (Some(name), Some(front)) if *front != *name => Cow::Owned(format!("{name} · {front}")),
                (Some(name), _) => Cow::Borrowed(name),
                (None, front) => front.unwrap_or(Cow::Borrowed("Moonship")),
            };
            let title = match self.connection.host() {
                Some(host) => Cow::Owned(format!("{} · {title}", host.name)),
                None => title,
            };
            if title != self.titled.as_str() {
                view.set_window_title(&title);
                self.titled = title.into_owned();
            }
        }
        self.title_splits(view);
        self.show_window_rows(view);
        self.tend_project_flags(view);
        // PNGs are read aside, the window woken as each is read.
        if !self.renderer.reads_aside() {
            let waker = view.own_waker();
            self.renderer.read_aside(move || waker.wake());
        }
        self.renderer.take_read();
        let shared: Vec<_> = self.panes.iter().map(|pane| pane.live.clone()).collect();
        let lives: Vec<_> = shared.iter().map(lock).collect();
        let mut ready = true;
        for (pane, live) in self.panes.iter_mut().zip(&lives) {
            pane.covered = self.bar.as_ref().is_some_and(|bar| self.talks.over(&self.connection, bar, pane.id));
            ready &= pane.ready(live, view);
        }
        let signing = self.signing_in.as_ref().map(elsewhere::SignIn::live);
        let mut signing = signing.as_ref().map(lock);
        let signs = signing.as_deref().is_some_and(|live| self.signing_in.as_mut().is_some_and(|shown| shown.ready(live, view)));
        // Waiting for a new computer must never leave the previous
        // computer on screen with the new one's hit targets.
        let waiting = !ready && self.connection.remote() && self.bar.is_some() && lives.iter().any(|live| live.blank());
        if !ready && !waiting {
            return;
        }
        // Nor is anything of the Terminals drawn behind the page new work is
        // written on.
        let hidden = waiting || self.starting.writing();
        let Some(drawable) = view.next_drawable() else {
            view.request_frame();
            return;
        };
        // A chat's find counts again what streamed in.
        let open: Vec<u32> = self.panes.iter().filter(|pane| pane.talk && pane.finding().is_some()).map(|pane| pane.id).collect();
        for (id, found) in self.talks.finds(&self.connection, &open) {
            if let Some(pane) = self.panes.iter_mut().find(|pane| pane.id == id) {
                pane.found_in_chat(found);
            }
        }
        self.tend_card(view, &lives);
        super::page::new_frame();
        let started = Instant::now();
        let changed = lives.iter().any(|live| live.changed);
        let (width, height, _) = view.size();
        let marked = if self.opening() { ("", 0) } else { (self.marked.0.as_str(), self.marked.1) };
        let keys = self.pane_has_keys() && !self.pull_has_keys();
        let mut views: Vec<_> = self
            .panes
            .iter()
            .zip(&lives)
            .take(if hidden { 0 } else { self.panes.len() })
            .enumerate()
            .map(|(i, (pane, live))| {
                let focused = i == self.focused && keys;
                let mut terminal = pane.view(live, if focused { marked } else { ("", 0) });
                terminal.focused = focused && !self.away;
                terminal
            })
            .collect();
        // Input methods put their candidates by the cursor.
        let still = self.opening() || self.connection.disconnected();
        for (shown, pane) in views.iter_mut().zip(&self.panes).filter(|(_, pane)| still || pane.asleep) {
            shown.cursor = false;
            // Nor is anything half written shown at it.
            if pane.asleep {
                shown.composing = ("", 0);
            }
        }
        if let Some(shown) = views.get(self.focused) {
            let (x, y, cw, ch) = shown.grid.cursor(shown.screen.cursor());
            view.set_text_cursor(x, y, cw, ch);
        }
        // The Terminal on a card, drawn with it and over all these.
        let sign_in = match (&self.signing_in, signing.as_deref()) {
            (Some(shown), Some(live)) if signs => {
                let types = !self.away && self.agents_card.as_ref().is_some_and(|card| card.elsewhere_types());
                views.push(shown.view(live, types));
                Some(views.len() - 1)
            }
            _ => None,
        };
        let step = if self.turning { self.step_at(started) } else { self.stilled };
        let lit = self.agent_picker_lit();
        // The button the open menu came from is drawn lit.
        super::look::set_opened(self.menu_opener());
        if let Some(bar) = &mut self.bar {
            bar.spin(step);
            bar.measure(&mut self.glyphs);
            // Nothing is known to be open before the computer said so.
            bar.covered.set(!self.told || self.starting.in_front() || self.connection.identity_notice().is_some());
            bar.lit.set(lit);
            bar.named.open = super::sidebar::named::open_page(self.pulls_page.is_some(), self.tasks_page.is_some());
        }
        self.tell_chat_lines(hidden);
        self.tell_chats_of_link();
        self.tell_chats_of_hook();
        let page = self.review_area();
        let reads = !self.keys_beside();
        let behind = self.behind();
        let marks = self.bar.as_ref().map(|bar| bar.marks(&self.theme)).unwrap_or_default();
        // In a narrow window the panel lies over everything the card shows.
        let veiled = self.bar.as_ref().is_some_and(|bar| bar.panel_over().is_some());
        let mut over = Vec::new();
        if let Some(bar) = &self.bar {
            bar.page_pictures(&self.theme, &mut over);
        }
        // After how many of them the window's own buttons are drawn.
        let mut framed = 0;
        // First of what is over the Terminals, and so under every card: only
        // there do the panel's lists end where they are to.
        if !veiled {
            self.draw_panel(view, behind, &mut over);
        }
        self.fade_lost(&mut over);
        // Under all that lies over a Terminal, as the list of a narrow
        // window does.
        if !self.starting.writing() {
            self.draw_failure_bar(&mut over);
            self.draw_asked_lines(&mut over);
        }
        if !hidden {
            self.draw_sleeping(&mut over);
        }
        self.draw_drops(&mut over);
        if let Some(bar) = &self.bar {
            if !hidden {
                let keys = self.key && keys && !self.webs.has_keys();
                if let Some(caret) = self.talks.draw(&self.connection, bar, &self.theme,
                    &mut super::card::Paint { marks: &mut over, scale: self.glyphs.scale }, keys)
                {
                    view.set_text_cursor(caret.x.max(0) as usize, caret.y.max(0) as usize, caret.width.max(1) as usize, caret.height.max(1) as usize);
                }
            }
            over.extend(bar.over(&self.theme));
            framed = over.len();
            // What floats from here on lies over a page that stands there.
            if bar.browsers.in_sight() {
                super::look::note_floats();
            }
            if !hidden {
                self.talks.draw_cards_over(&self.connection, bar, &self.theme, &mut super::card::Paint { marks: &mut over, scale: self.glyphs.scale });
            }
        }
        self.draw_carried_row(&mut over);
        if waiting && !self.starting.writing() && !self.connection.disconnected() && let Some(bar) = &self.bar {
            let main = bar.main_area();
            over.push(Mark::Label { text: Cow::Borrowed("Loading terminal…"), style: Style::Entry, size: Size::USUAL, x: main.x,
                y: main.y + main.height / 2, width: main.width.max(0) as u16, align: Align::Center, color: self.theme.chrome.secondary });
        }
        // The scroll bars out, over their Terminals, in their text's color,
        // as macOS's overlay ones: drawn on while they fade.
        let mut fading = false;
        for (pane, live) in self.panes.iter().zip(&lives).take(views.len()) {
            if let Some(thumb) = pane.thumb(live, started) {
                let [r, g, b] = self.theme.foreground;
                let alpha = (f64::from(SCROLLER_ALPHA) * thumb.opacity).round() as u8;
                // A bar over the Terminal's foot covers what is under it.
                let height = self.bar_top(pane).map_or(thumb.height, |top| thumb.height.min((top - thumb.y).max(0) as u16));
                over.push(Mark::Rect { x: thumb.x, y: thumb.y, width: thumb.width, height, radius: thumb.width / 2, color: [r, g, b, alpha] });
                fading = true;
            }
        }
        if fading || self.talks.glides() {
            view.request_frame();
        }
        self.draw_voice(&mut over);
        // The page new work is written on has a microphone of its own.
        if self.writes() {
            super::voice::hide();
        }
        if let (Some(mut bar), Some(pane)) = (self.find_bar(), self.panes.get(self.focused))
            && let Some(says) = pane.says()
        {
            // What is said into it stands there as what is being composed.
            let said = self.said_to_find(pane);
            bar.talked = said.is_some();
            let composing = said.as_ref().map_or((self.marked.0.as_str(), self.marked.1), |said| (said.as_str(), said.chars().count()));
            if let Some(caret) = bar.draw(&says, self.card_lit(), composing, &self.theme, &mut self.glyphs, &mut over) {
                view.set_text_cursor(caret.x.max(0) as usize, caret.y.max(0) as usize, caret.width as usize, caret.height as usize);
                if said.is_some() {
                    self.draw_said_to_find(&bar, pane, &says, caret, &mut over);
                }
            }
        }
        // What a tool or a message to an agent covers stays in view behind.
        if let Some(file) = self.files.as_mut().filter(|_| self.renaming.is_some()) {
            file.draw_behind(view, page, self.glyphs.scale, &self.theme, &mut over);
            self.round_off(page, &mut over);
        } else if let Some(key) = behind {
            self.editors.draw(key, view, page, self.glyphs.scale, &self.theme, &mut over);
            self.round_off(page, &mut over);
        }
        if let (Some(field), Some(renaming), Some(bar)) = (self.name_field(), &self.renaming, &self.bar) {
            let name = renaming.name.shown(&mut self.glyphs, field.text(), (&self.marked.0, self.marked.1));
            let caret = field.cursor(&name);
            let empty = match &renaming.what {
                Named::Tab(id) | Named::Row(id) => bar.untitled(*id),
                Named::There(computer, crate::rows::Row::Terminal(id)) => self.list_named(computer).map(|bar| bar.untitled(*id).into_owned()).unwrap_or_default().into(),
                Named::Workspace(_) | Named::There(..) => "".into(),
            };
            field.marks(&self.theme, name, empty, &mut over);
            view.set_text_cursor(caret.x.max(0) as usize, caret.y.max(0) as usize, caret.width as usize, caret.height as usize);
        }
        self.draw_settings(view, &mut over);
        self.draw_set_up(&mut over);
        // Settings and the pages of the middle take the place of what is
        // there: a diff page, a file or New Work waits under them, as it
        // is, and is drawn again once they have gone (0.31, one surface at a
        // time).
        let middle = self.screen.is_some() || self.middle_open();
        if let Some(changes) = self.changes.as_mut().filter(|_| !middle) {
            changes.draw(view, page, self.glyphs.scale, &self.theme, reads, &mut over);
            self.round_off(page, &mut over);
        }
        let file_area = self.file_area();
        let open_in = self.editor_for(false).map(|(_, name, more)| (name, more));
        if let Some(f) = self.files.as_mut().filter(|_| !middle) && self.renaming.is_none() {
            f.open_in = open_in;
            f.draw(view, file_area, self.glyphs.scale, &self.theme, &mut over);
            self.round_off(file_area, &mut over);
        }
        if !middle {
            self.draw_pull_page(view, &mut over, pull_files);
        }
        if self.screen.is_none() && self.writes() {
            self.draw_new_work(view, &mut over);
        }
        // The list of a narrow window lies over these as over the Terminals.
        let covers = self.starting.writing() || self.pull_page.is_some() || self.changes.is_some() || self.files.is_some();
        if covers && !middle && self.renaming.is_none() && let Some(bar) = self.bar.as_ref().filter(|bar| bar.peeking()) {
            bar.list_over(&self.theme, &mut over);
            bar.frame_marks(&self.theme, &mut over);
            framed = over.len();
        }
        self.draw_said_sign(&mut over);
        self.draw_read_sign(&mut over);
        if veiled && self.screen.is_none() && let Some(bar) = &self.bar {
            bar.panel_ground(&self.theme, &mut over);
            framed = over.len();
            self.draw_panel(view, behind, &mut over);
        }
        self.draw_welcome(&mut over);
        self.draw_computers(view, &mut over);
        let paged = self.page_in_front();
        if !paged {
            self.draw_opening(&mut over);
        }
        self.showing_identity = false;
        if let Some(text) = self.connection.identity_notice() {
            self.draw_identity_notice(&mut over, &text);
            self.showing_identity = true;
            self.wake_for_signs(view, Duration::from_millis(500));
        }
        self.draw_fall(&mut over);
        self.draw_sent_notes(&mut over);
        self.draw_link(&mut over);
        if self.screen.is_none() {
            self.draw_starting(view, &mut over);
        }
        self.draw_request(view, &mut over);
        self.draw_switcher(view, &mut over);
        if let Some(finder) = &self.finding {
            let at = finder.draw(self.size, self.glyphs.scale, &self.theme, self.bar.as_ref().map_or(0, Bar::step), &mut over);
            view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
        }
        self.draw_agent_picker(view, &mut over);
        self.draw_agents_card(view, &mut over);
        self.draw_updates_page(&mut over);
        self.draw_sign_in(sign_in, &mut over);
        self.draw_tasks_page(view, &mut over);
        self.draw_pulls_page(view, &mut over);
        // They stand on the head of a page in the middle as on the strip,
        // and the list of a narrow window lies over it.
        if self.middle_open() && let Some(bar) = &self.bar {
            bar.list_over(&self.theme, &mut over);
            bar.frame_marks(&self.theme, &mut over);
            framed = over.len();
        }
        self.draw_actions_page(view, &mut over);
        if paged {
            self.draw_opening(&mut over);
        }
        self.draw_agent_picker_over_page(view, &mut over);
        self.draw_browser_more(view, &mut over);
        self.draw_projects_page(view, &mut over);
        self.draw_mcp_page(view, &mut over);
        // A card opened from Settings, over Settings and its pages.
        self.draw_over_settings(view, &mut over);
        if self.screen.is_some() {
            self.draw_starting(view, &mut over);
        }
        self.draw_usage(&mut over);
        self.draw_awake(&mut over);
        self.draw_compare(&mut over);
        self.draw_tidy(view, &mut over);
        self.draw_allowing(&mut over);
        if let Some(n) = &self.notes { n.draw(&self.theme, &mut over); }
        if let Some(asked) = &self.confirmation {
            asked.question.draw(self.size, self.glyphs.scale, &self.theme, &mut over);
        }
        self.draw_recents(&mut over);
        self.draw_floating(view, &mut over);
        // Beside these a press closes them, on a page as well.
        let closes = self.floating.menu.is_some() || self.usage_popover.is_some() || self.awake_card.is_some() || self.bell_open();
        if let Some(bar) = &self.bar {
            bar.cover_frame(&over[framed..]);
        }
        self.webs.settle(view, &over, &self.theme);
        self.settle_devices(&over);
        // With the Sidebar, the window is its color under the cards; alone,
        // a Terminal fills it.
        let clear = if self.bar.is_some() {
            self.theme.chrome.window
        } else {
            self.theme.background
        };
        let drawn = self.renderer.draw(
            Target::Borrowed(drawable.texture()),
            (width, height),
            clear,
            &self.theme,
            &mut self.glyphs,
            &marks,
            &views,
            &over,
        );
        drop((views, marks, over));
        let floats = super::look::floats();
        let scale = self.glyphs.scale;
        if let Some(bar) = &mut self.bar {
            bar.browsers.cut_out(view, &floats, closes, scale);
        }
        if let (Some(shown), Some(live), true) = (&mut self.signing_in, signing.as_deref_mut(), signs) {
            live.changed = false;
            shown.drawn(live);
        }
        drop(signing);
        // Drawn or not, the changes are taken: the next output read wakes
        // the window again, and a frame that could not be drawn is tried
        // again then.
        for (pane, mut live) in self.panes.iter_mut().zip(lives) {
            if waiting { continue; }
            live.changed = false;
            pane.drawn(&live);
            if let Some(rest) = pane.watch_selection(&live, Instant::now()) {
                view.waker().wake_after(rest);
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
        crate::update::back::drew(self.connection.none_begins());
        super::plain::drew();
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
        self.sign_drawn(view);
        self.turn(view, started);
    }

    /// What the panel has under the choice between its sides.
    fn draw_panel(&self, view: View, behind: Option<u64>, marks: &mut Vec<Mark<'_>>) {
        let Some(bar) = &self.bar else { return };
        let Some(panel) = bar.panel_area() else { return };
        if bar.panel == sidebar::Panel::Files {
            let file = behind.and_then(|key| self.editors.file(key)).or(self.files.as_deref());
            let selected = file.filter(|f| f.attached).and_then(|f| self.explorer.path_of(&f.folder, f.path()?));
            self.explorer.draw(view, panel, selected.as_deref(), self.glyphs.scale, &self.theme, marks);
        } else if let Some(caret) = if bar.panel == sidebar::Panel::Devices { self.draw_devices(marks) } else { self.draw_shipping(marks) } {
            view.set_text_cursor(caret.x.max(0) as usize, caret.y.max(0) as usize, caret.width.max(1) as usize, caret.height.max(1) as usize);
        }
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
        let chats = self.talks.turns();
        if !self.turning || !shown || self.next_step.is_some() || !(self.bar.as_ref().is_some_and(Bar::spinning) || chats || self.shipping_turns() || self.pull_page_turns() || !self.commit_writing.is_empty() || self.mcp_page.turns() || self.updates_turn() || self.agents_card.as_ref().is_some_and(|page| page.turns()) || self.setting_up.as_ref().is_some_and(SettingUp::turns) || self.welcome_turns() || self.sleeping_turns() || self.link_turns() || self.devices_area().is_some() && self.devices.turns()) {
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
        // The cards over the bar go along with it.
        self.tend_usage();
        self.tend_awake();
        view.request_frame();
    }

    /// Moonship's strip is the window's top on Linux: the window's own
    /// buttons as the desktop asks for them now, and the primary menu under
    /// the button drawn for it.
    #[cfg(target_os = "linux")]
    fn sync_frame(&mut self, view: View) {
        let Some(bar) = &mut self.bar else { return };
        let frame = sidebar::Frame::from_layout(&view.decoration_layout(), view.maximized());
        if bar.frame.as_ref() != Some(&frame) {
            bar.frame = Some(frame);
            self.place();
        }
        if let Some(r) = self.bar.as_ref().and_then(|bar| bar.place_of(Button::MainMenu)) {
            view.place_main_menu(r.x.max(0) as usize, r.y.max(0) as usize, r.width.max(1) as usize, r.height.max(1) as usize);
        }
    }

    /// Quits, and all windows with this one. The next start has them again.
    fn quit(&mut self, view: View) {
        crate::update::back::leaves(super::connection::none_came());
        super::plain::leaves();
        windows::keep_now();
        for other in windows::others(view) {
            windows::have(other, |other, view| other.wind_up(view));
        }
        self.wind_up(view);
        // Drafts let go in a list still open go now: an App that quits, also
        // for an update, closes its lists (0.29).
        super::talk::let_go_pending();
        super::line_notes::flush_waiting();
        super::shown::leaves();
        self.app.terminate();
    }

    /// What this window does last as Moonship quits. The main one installs
    /// an update that is ready: the next launch is of it, and the Terminals
    /// run on in it.
    fn wind_up(&mut self, view: View) {
        self.end_closings(view);
        self.keep_shipping_words();
        self.settle_mcp(view);
        if let Some(updater) = &self.updater {
            updater.install_ready();
        }
        view.release_private_pasteboard();
    }

    /// Shows where an update stands; once one is installed, opens the App
    /// anew from it, the Terminals already in it.
    fn follow_update(&mut self, view: View) {
        if std::mem::take(&mut self.came_back) {
            self.toast(view, Some(icons::Icon::Problem), "An error closed Moonship, and it opened again. What ran in your terminals went on.", None);
        }
        if let Some(fell) = crate::update::back::gave_back() {
            self.toast(view, Some(icons::Icon::Problem), crate::update::back::says_it_fell(fell), None);
        }
        let (Some(updater), Some(bar)) = (&self.updater, &mut self.bar) else { return };
        let stage = updater.stage();
        if bar.show_update(stage.shown()) {
            view.request_frame();
        }
        self.sync_notes(view, &stage);
        self.adopt(view);
        if !matches!(stage, Stage::Installed(_)) || self.relaunched.is_some() {
            return;
        }
        let stake = self.all_at_stake(view);
        if stake.waits || stake.asks {
            return;
        }
        let Some(updater) = &self.updater else { return };
        let bundle = updater.bundle().to_owned();
        if let Err(e) = self.open_anew(view, &bundle, None) {
            eprintln!("moonship: the update is installed, but Moonship cannot open anew: {e}; open it again to use it");
        }
    }

    /// Quits, and has a helper open the App in `bundle` once it has; before
    /// that it ends `keeper`, where one of another login is to end.
    fn open_anew(&mut self, view: View, bundle: &std::path::Path, keeper: Option<crate::bridge::Keeper>) -> std::io::Result<()> {
        let keeper = keeper.map(|keeper| [keeper.pid.to_string(), keeper.started.to_string()]);
        let words: Vec<std::ffi::OsString> = std::iter::once(bundle.into()).chain(keeper.into_iter().flatten().map(Into::into)).collect();
        self.relaunched = Some(words.clone());
        if self.control {
            return Ok(());
        }
        // Where a person works in another program, it comes back behind that.
        let behind = self.adopts.waited() && windows::front().is_none();
        crate::again::helper(bundle, behind).arg(std::process::id().to_string()).args(words).spawn()?;
        self.quit(view);
        Ok(())
    }

    /// Quits, and has the App opened with all that a plain one leaves out.
    fn open_as_before(&mut self, view: View) {
        let Some(bundle) = crate::update::running_bundle().filter(|_| self.relaunched.is_none()) else { return };
        if let Err(e) = self.open_anew(view, &bundle, None) {
            eprintln!("moonship: Moonship cannot open itself anew: {e}");
            self.relaunched = None;
            self.toast(view, Some(icons::Icon::Problem), "Moonship could not open itself anew. Quit it, and open it once more.", None);
        }
    }

    /// Makes the text of what has the keys `by` points bigger, or smaller if
    /// negative; as the settings have it with 0. A chat has them, or new
    /// work, whose field is a chat's: then it is that of the window's chats.
    fn size_text(&mut self, view: View, by: i8) {
        let chat = self.starting.writing() || self.bar.as_ref().is_some_and(|bar| self.talks.typing(&self.connection, bar));
        if !chat {
            self.zoom(view, f64::from(by));
        } else if super::talk::zoom(by) {
            view.request_frame();
        }
    }

    /// Makes the Terminals' text `by` points bigger, or smaller if negative,
    /// within the sizes the settings allow; as the settings have it with 0.
    fn zoom(&mut self, view: View, by: f64) {
        let base = self.settings.font_size;
        let zoomed = if by == 0.0 { 0.0 } else { crate::between(base + self.zoomed + by, *FONT_SIZES.start(), *FONT_SIZES.end()) - base };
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

    /// A key pressed while the find bar is open: return finds further up,
    /// with shift further down; escape closes the bar; any other edits the
    /// text looked for, as in any field.
    fn find_key(&mut self, view: View, key: &native::Key) {
        let Some(pane) = self.panes.get_mut(self.focused) else { return };
        if key.kind != Some(KeyKind::Down) {
            return;
        }
        let older = key.modifiers & modifiers::SHIFT == 0;
        match key.code {
            ESCAPE if !key.composing => pane.close_finding(view),
            RETURN | ENTER if !key.composing => {
                pane.find_further(older);
                self.chat_find(view, Some(older));
            }
            _ => {
                pane.edit_finding(view, |text| text.edit_key(view, key));
                self.chat_find(view, None);
            }
        }
    }

    /// The chat in the Pane keys go to looks for what its find bar says,
    /// and moves to the match before (`Some(true)`) or after the one shown.
    pub(super) fn chat_find(&mut self, view: View, older: Option<bool>) {
        self.tell_chat_card();
        let Some(bar) = &self.bar else { return };
        let Some(pane) = self.panes.get_mut(self.focused).filter(|pane| pane.talk) else { return };
        let Some(typed) = pane.finding().map(|finding| finding.text.value.clone()) else { return };
        // The card under the chat's name would stand under this one.
        self.talks.close_cards();
        let found = self.talks.find(&self.connection, bar, pane.id, &typed, older, self.glyphs.scale);
        pane.found_in_chat(found);
        view.request_frame();
    }

    /// Sends what the user types to the Pane keys go to, showing its screen
    /// again if its history was.
    fn type_in(&mut self, view: View, bytes: Vec<u8>) {
        if self.sleeps_through(view, self.focused) || self.meant_before() {
            return;
        }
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
            // The clock the Agents page reads, in seconds since 1970: 0 gives
            // it back to the computer.
            ["clock", at] => match at.parse() {
                Ok(at) => {
                    super::agents::limits::set_clock(at);
                    view.request_frame();
                    reply(Ok(()));
                }
                Err(_) => reply(Err(format!("not a time: {at}"))),
            },
            ["resize", width, height] => match (width.parse(), height.parse()) {
                (Ok(width), Ok(height)) => {
                    view.set_size(width, height);
                    reply(Ok(()));
                }
                _ => reply(Err(format!("not a size: {width} {height}"))),
            },
            ["browser", action] if matches!(*action, "state" | "close" | "testing-state") || action.starts_with("click-") => {
                let page = self.bar.as_ref().and_then(Bar::page_in_front).unwrap_or_default();
                match self.browser(view, &format!("{action} {page}")) {
                    Ok(value) => reply_text(&value),
                    Err(reason) => reply(Err(reason)),
                }
            }
            ["welcome", words @ ..] if self.control => match self.obey_welcome(view, words) {
                Ok(()) => reply(Ok(())),
                Err(reason) => reply(Err(reason)),
            },
            ["mcp-answers", words @ ..] if self.control => {
                self.obey_mcp(view, words);
                reply(Ok(()));
            }
            ["page", words @ ..] if self.control => match self.obey_pages(view, words) {
                Ok(value) => reply_text(&value),
                Err(reason) => reply(Err(reason)),
            },
            ["web", words @ ..] if self.control => match self.obey_drawn(view, words) {
                Ok(value) => reply_text(&value),
                Err(reason) => reply(Err(reason)),
            },
            ["look-sheet", words @ ..] => self.obey_look(view, words),
            // A window of its own goes by it alone, as by Close Window.
            ["quit"] if !self.main() => {
                self.close_own(view, false);
                reply(Ok(()));
            }
            ["quit"] => self.quit(view),
            // Answers once what was kept is on the disk, as a quit has it: a
            // test ends its window by force, which may cost what came last.
            ["kept"] => {
                super::line_notes::flush_waiting();
                reply(Ok(()));
            }
            #[cfg(target_os = "macos")]
            ["native-close" | "native-quit"] => {
                self.app.request_close(view, words[0] == "native-close");
                reply(Ok(()));
            }
            ["click", x, y, rest @ ..] => reply(click(view, x, y, rest)),
            // What is described by this name, pressed where it is now and at
            // once: a list may move before an event of the system comes. It
            // is missing still where the press did nothing, as another button
            // came to its place meanwhile.
            ["click-on", what @ ..] => {
                let (what, scene) = (what.join(" "), self.tell());
                // A row to choose from goes by its words too: its number is
                // another as soon as more rows come.
                let words = what.strip_prefix("pick named ");
                let place = scene.lines().find_map(|line| match words {
                    Some(words) => row_named(line, words),
                    None => line.strip_prefix(&what)?.strip_prefix(' '),
                });
                let place = place.map(|line| line.split(' ').map_while(|n| n.parse().ok()).collect::<Vec<i32>>());
                // The rows of that card take no press for a moment once they
                // moved, and who sent this one is to send it again.
                let moved = (what.contains("picker-") || what.starts_with("pick ")) && scene.contains("\npicker-settling\n");
                reply(match place.as_deref().filter(|_| !moved) {
                    Some(&[x, y, width, height, ..]) => {
                        let (x, y) = (f64::from(x + width / 2), f64::from(y + height / 2));
                        let press = |kind| Event::Mouse(native::Mouse { kind, button: 0, x, y, modifiers: 0, clicks: 1 });
                        self.event(view, press(MouseKind::Down));
                        let missed = self.missed;
                        self.event(view, press(MouseKind::Up));
                        if missed { Err(format!("missing {what}: another came to its place before it was pressed")) } else { Ok(()) }
                    }
                    _ => Err(format!("missing {what}: {}", scene.replace('\n', "\\n"))),
                });
            }
            ["mouse", kind, button, x, y, rest @ ..] => reply(mouse_control(view, kind, button, x, y, rest)),
            // Chooses an item of the menu a right click showed, by its title.
            ["context-choose", title @ ..] => {
                let title = title.join(" ");
                let chosen = self.context.take().into_iter().flatten().find_map(|item| match item {
                    MenuItem::Command(shown, command, ..) if shown == title => Some(command),
                    MenuItem::Choice(shown, command) | MenuItem::Chosen(shown, command)
                        if shown == title || shown_title(&shown) == title || shown.split(desktop::window::MENU_DETAIL).next() == Some(title.as_str()) =>
                    {
                        Some(command)
                    }
                    _ => None,
                });
                // The menu the test chose from is put away, as a choice does.
                self.close_menu(view);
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
            ["pasteboard"] => reply_text(&view.private_pasteboard_text().unwrap_or_default()),
            // The same with its look, as a mail takes it; nothing where it
            // has none.
            ["pasteboard", "html"] => reply_text(&view.private_pasteboard_html().unwrap_or_default()),
            // From now on it answers as the system's does, later: at
            // `pasteboard answers`.
            #[cfg(target_os = "linux")]
            ["pasteboard", "waits"] => {
                view.private_pasteboard_waits();
                reply(Ok(()));
            }
            #[cfg(target_os = "linux")]
            ["pasteboard", "answers"] => {
                view.private_pasteboard_answers();
                reply(Ok(()));
            }
            // Answered with what was copied, once Copy is handled: after this.
            ["copy"] => {
                self.copy_wanted = true;
                view.copy();
            }
            ["wheel", x, y, lines] => reply(wheel_control(view, x, y, lines)),
            // Two fingers on the trackpad: so many times as large, or a tap.
            ["pinch", x, y, by] => reply(number(x).and_then(|x| Ok((x, number(y)?, if *by == "tap" { None } else { Some(number(by)?) }))).map(|(x, y, by)| view.pinch(by, x, y))),
            // A move sideways: pixels of a trackpad, or lines of a wheel.
            ["wheel-sideways", x, y, dx, how @ ("pixels" | "lines")] => reply(number(x).and_then(|x| Ok((x, number(y)?, number(dx)?))).and_then(|(x, y, dx)| view.scroll(dx, 0, *how == "pixels", x, y))),
            ["paste", ..] => reply(view.paste(line.split_once(' ').map_or("", |(_, text)| text))),
            // Lines pasted at once, each `\n` a line's end.
            ["paste-lines", ..] => reply(view.paste(&line.split_once(' ').map_or("", |(_, text)| text).replace("\\n", "\n"))),
            // Paste, of what was copied here.
            ["paste-copied"] => {
                view.read_paste();
                reply(Ok(()));
            }
            // A picture on the pasteboard, alone, from a PNG file, and Paste.
            ["paste-picture", ..] => reply(std::fs::read(line.split_once(' ').map_or("", |(_, path)| path)).map_err(|e| e.to_string()).and_then(|png| view.paste_picture(&png))),
            ["paste-file", ..] => reply(view.paste_file(line.split_once(' ').map_or("", |(_, path)| path))),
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
            // As a screen reader hears the window: that one does, what there
            // is, what was spoken, and a press by it.
            ["reader", "on"] => {
                self.hearing.hears = true;
                view.request_frame();
                reply(Ok(()));
            }
            ["reader", "tells"] => {
                let all: Vec<String> = self.heard_now().iter().map(ToString::to_string).collect();
                reply_text(&all.join("\n"));
            }
            ["reader", "said"] => reply_text(&self.hearing.said.join("\n")),
            ["reader", "press", ..] => {
                let name = line.strip_prefix("reader press ").unwrap_or_default();
                let key = self.heard_now().into_iter().find(|heard| heard.name.starts_with(name) && self.hearing.presses(&heard.key)).map(|heard| heard.key);
                match key {
                    Some(key) => {
                        self.press_heard(view, &key);
                        reply(Ok(()));
                    }
                    None => reply(Err(format!("nothing is called {name}"))),
                }
            }
            ["visible", how @ ("on" | "off")] => {
                view.visible(*how == "on");
                reply(Ok(()));
            }
            // The window is on the screen, behind all others and without the
            // keys: what another program draws in it, as a device's screen,
            // is in the system's own pictures alone. Its number is for those.
            #[cfg(target_os = "macos")]
            ["sight"] => {
                view.show_behind(view);
                reply_text(&view.number().to_string());
            }
            ["minimized", how @ ("on" | "off")] => {
                view.pretend_minimized(*how == "on");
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
            ["tended"] => reply_text(&self.stats.tended.to_string()),
            ["measured"] => reply_text(&super::glyphs::measured().to_string()),
            ["layout", layout] => {
                view.pretend_layout(layout);
                reply(Ok(()));
            }
            ["browse-folders"] => {
                self.handle(view, Event::Command(Command::OpenFolder as isize));
                reply(Ok(()));
            }
            // As a press on the first file in the panel.
            ["review-changes"] => {
                self.open_review(view, None, None, "");
                reply(Ok(()));
            }
            ["computers"] => {
                self.handle(view, Event::Command(Command::Computers as isize));
                reply(Ok(()));
            }
            // What the picker's token of what an account starts with opens.
            // As the system's panel answers a folder the Agents page asked for.
            ["agents-folder", path] => {
                self.handle(view, Event::Folder(Some((*path).to_owned())));
                reply(Ok(()));
            }
            // As the system's panel answers where a picture is to be kept, and
            // as who closes it.
            ["picture-place", path @ ..] => {
                self.event(view, Event::Place(path.first().map(|path| (*path).to_owned())));
                reply(Ok(()));
            }
            // As the system's panel answers a program the page asked for.
            ["agents-program", path] => {
                self.handle(view, Event::Files(vec![(*path).to_owned()]));
                reply(Ok(()));
            }
            ["agents-arguments", id] => {
                self.open_agents(view, crate::app::agents::Show::Arguments((*id).to_owned()));
                reply(Ok(()));
            }
            // The agent picker as the composer of new work opens it: under
            // a rectangle, on a profile (`-` for the shell), a model and an
            // effort.
            ["choose-agent", x, y, width, height, rest @ ..] if rest.len() <= 3 => match [x, y, width, height].map(|n| n.parse::<i32>()) {
                [Ok(x), Ok(y), Ok(width), Ok(height)] => {
                    let word = |at: usize| rest.get(at).copied().filter(|word| *word != "-").unwrap_or_default().to_owned();
                    let chosen = super::agent_picker::Chosen { profile: Some(word(0)).filter(|id| !id.is_empty()), model: word(1), effort: word(2) };
                    let connection = self.connection.clone();
                    self.choose_agent(view, &connection, Rect { x, y, width, height }, &chosen);
                    reply(Ok(()));
                }
                _ => reply(Err(format!("not a place: {line}"))),
            },
            ["describe"] => reply_text(&self.tell()),
            // It draws no frame, or draws again: what is heard meanwhile is
            // on no screen yet, as on a computer that is busy.
            ["still", how @ ("on" | "off")] => {
                self.still = *how == "on";
                view.request_frame();
                reply(Ok(()));
            }
            ["menus"] => match view.menus() {
                Ok(menus) => reply_text(&menus),
                Err(reason) => reply(Err(reason)),
            },
            // Every line of the card that sets up the agents.
            ["agents"] => match &self.setting_up {
                Some(card) => reply_text(&card.read(self.size, self.glyphs.scale)),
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
            // The key that goes to the row of this name by now, ⌘1 to ⌘9: one
            // moves up as somebody writes in its project.
            ["go-to-row", name] => match self.bar.as_ref().and_then(|bar| bar.row_numbered(name)) {
                Some(at) => {
                    self.handle(view, Event::Command(Command::Terminal1 as isize + at as isize));
                    reply(Ok(()));
                }
                None => reply(Err(format!("no row {name}"))),
            },
            // What Finder, the Dock and Finder's service ask of the App.
            ["open-with", path @ ..] => reply(native::open_with_app(&[&path.join(" ")])),
            ["serve-folder", path @ ..] => reply(native::serve_through(
                &format!("com.bgnresearch.moonship.test.service.{}", std::process::id()),
                "public.file-url",
                &format!("file://{}", path.join(" ")),
            )),
            ["reopen"] => reply(native::reopen_app()),
            ["dock-menu"] => reply_text(&native::dock_titles().join("\n")),
            ["dock-choose", title @ ..] => reply(native::choose_in_dock(&title.join(" "))),
            ["menu-checked", "secure-keyboard-entry"] => reply_text(&view.checked(Command::SecureKeyboardEntry as isize).to_string()),
            ["menu-checked", "word-wrap"] => reply_text(&view.checked(Command::WordWrap as isize).to_string()),
            ["option-key"] => reply_text(settings::option_name(view.option())),
            ["secure-keyboard"] => reply_text(&format!("asked {} held {}", windows::secure(), self.secured)),
            ["menu-title", "close"] => reply_text(&view.menu_title(Command::CloseTerminal as isize).unwrap_or_default()),
            ["menu-title", "toggle-sidebar"] => reply_text(&view.menu_title(Command::ToggleSidebar as isize).unwrap_or_default()),
            ["menu-title", "read-aloud"] => reply_text(&view.menu_title(Command::ReadAloud as isize).unwrap_or_default()),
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
            ["settings", section] => self.settings_at(view, section),
            ["check-updates"] => {
                self.handle(view, Event::Command(Command::CheckForUpdates as isize));
                reply(Ok(()));
            }
            ["relaunched"] => reply_text(&self.relaunched.as_ref().map(|words| words.join(std::ffi::OsStr::new(" ")).to_string_lossy().into_owned()).unwrap_or_default()),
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
            ["untold"] => reply_text(&self.bar.as_ref().map_or("all".into(), |bar| bar.untold().to_string())),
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
            // What is told of what the pointer rests on in the list and the
            // tabs, else the tip that shows.
            ["tip"] => reply_text(&self.bar.as_ref().and_then(Bar::tip).or_else(|| view.held_tip().map(Into::into)).unwrap_or_default()),
            ["pointer"] => reply_text(match self.pointer {
                Pointer::Arrow => "arrow",
                Pointer::Text => "text",
                Pointer::ResizeAcross => "resize-across",
                Pointer::ResizeDown => "resize-down",
                Pointer::Link => "link",
                Pointer::Grab | Pointer::Grabbing => "grab",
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
                        self.paint_pages(view);
                        view.request_frame();
                        reply(Ok(()));
                    }
                    None => reply(Err(format!("no theme {name}: {}", super::theme::available_names().join(", ")))),
                }
            }
            ["windows" | "window" | "open-window" | "hold-back" | "round-trip" | "job", ..] => self.obey_windows(view, line),
            _ => reply(Err(format!("unknown control: {line}"))),
        }
    }
}

/// Where a row to choose from stands, and its words after that, if this line
/// tells of the one that reads so or begins with this name.
fn row_named<'a>(line: &'a str, words: &str) -> Option<&'a str> {
    let row = line.strip_prefix("pick ")?.split_once(' ')?.1;
    let reads = row.splitn(5, ' ').nth(4)?;
    let rest = reads.strip_prefix("chosen ").unwrap_or(reads).strip_prefix(words)?;
    (rest.is_empty() || rest.starts_with(" | ")).then_some(row)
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
        Some("option") => Ok(modifiers::OPTION),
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

/// A menu item's title as `describe` says it: the dim line under it, where
/// it has one, after a middle dot.
fn shown_title(title: &str) -> String {
    title.replace(desktop::window::MENU_DETAIL, " · ")
}

/// The command a key is the shortcut of, where the menus did not take it:
/// keys a person gave a command that the menus cannot match on their
/// keyboard, and keys told by their place on it, where a layout types
/// another character there.
fn shortcut_of(key: &native::Key) -> Option<Command> {
    super::shortcuts::now().pressed(key)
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

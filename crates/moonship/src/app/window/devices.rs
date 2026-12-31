//! The simulators and emulators in the panel at the right: the one in front,
//! live, with all that can be done to it, and a list of them all. What is
//! known of them comes by `app/devices.rs`; their screens are drawn by the
//! program that has them, over what the window draws, or where no window
//! system does that by the window itself (`desktop::glass`).
mod fingers;
mod forms;
mod keys;
mod menus;
mod over;
mod pages;
mod presses;
use super::*;
use self::fingers::Hand;
use self::forms::Slip;
pub(super) use self::menus::{Do, Grave};
use self::pages::Page;
use crate::app::card::{Paint, tint};
use crate::app::devices::{Asked, News, Side};
use crate::app::icons::Icon;
use crate::app::look;
use crate::app::theme::Rgb;
use crate::app::sidebar::list::cut_middle;
use crate::chat::js::J;
use crate::devices::device::{Device, Form, State, System};
use desktop::glass::{Glass, Place, Stand};
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;

/// How often it is looked whether any device runs, while nobody tells.
const LOOKS: Duration = Duration::from_millis(4100);
/// How long a screen that went out of sight is still drawn: a look at the
/// files and back costs nothing.
const UNSEEN: Duration = Duration::from_secs(3);
/// How long the line stays after that.
const QUIET: Duration = Duration::from_secs(20);

/// What has the keyboard here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Keys {
    #[default]
    Nobody,
    /// The device: what is typed is typed there.
    Screen,
    /// The field that is open.
    Field,
}

/// All that can be pressed here.
#[derive(Debug, Clone, PartialEq)]
enum Act {
    Chip(String),
    /// The running ones that the head has no room for.
    Rest,
    All,
    /// Whose agent uses it.
    User(u32),
    /// The film that is being made, to end it.
    Film,
    /// The button of a screen that is not there.
    Main(Main),
    Fold(usize),
    Press(&'static str),
    Rotate,
    Picture,
    More,
    // In the list of all, and on the pages.
    Row(String),
    RowMore(String),
    New(System),
    Back,
    Kind,
    Version,
    Field(usize),
    Accept,
    Cancel,
    App(String),
    AppMore(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Main {
    Start,
    Wake,
    Again,
}

/// A device's screen as it was told last.
#[derive(Debug, Clone, PartialEq)]
struct Screen {
    /// Upright, in its own pixels.
    size: (f64, f64),
    /// What draws it, as large as that is, and by how many quarters clockwise
    /// that is turned to stand upright.
    raw: (f64, f64),
    turn: u32,
    /// From the top left clockwise as it stands upright.
    corners: [f64; 4],
    context: Option<u32>,
    /// The file with its pictures, where the window draws them.
    path: Option<PathBuf>,
}

impl Screen {
    fn read(told: &J) -> Option<Self> {
        let number = |key: &str| told.num(key).filter(|&n| n > 0.);
        let raw = (number("width")?, number("height")?);
        let turn = told.num("turn").unwrap_or(0.) as u32 % 4;
        let of: Vec<f64> = told.arr("corners").iter().filter_map(J::as_num).collect();
        let corner = |i: usize| of.get((i + 4 - turn as usize) % 4).copied().unwrap_or(0.);
        Some(Self {
            size: if turn % 2 == 1 { (raw.1, raw.0) } else { raw },
            raw,
            turn,
            corners: std::array::from_fn(corner),
            context: told.num("context").map(|context| context as u32),
            path: told.str("path").map(PathBuf::from),
        })
    }

    /// What shows it, where it is a device of this computer.
    fn glass(&self, view: View) -> Option<Glass> {
        let glass = match (self.context, &self.path) {
            (Some(context), _) => Glass::hosted(view, context),
            (None, Some(path)) => Glass::mapped(path, (self.raw.0 as usize, self.raw.1 as usize)),
            (None, None) => return None,
        };
        glass.map_err(|why| eprintln!("moonship: cannot show a device: {why}")).ok()
    }
}

/// The device whose screen is watched.
struct Shown {
    id: String,
    watch: u32,
    screen: Option<Screen>,
    /// Why there is none, in one word, and what more is known of that.
    waits: Option<(String, Option<String>)>,
    glass: Option<Glass>,
    /// How large its pictures were asked for, where they come encoded.
    edge: u64,
}

/// A film that is being made.
struct Films {
    watch: u32,
    since: Instant,
}

#[derive(Default)]
pub(super) struct Devices {
    side: Side,
    page: Page,
    /// The one looked at last, for each workspace.
    chosen: HashMap<String, String>,
    /// The one in front now.
    front: Option<String>,
    shown: Option<Shown>,
    /// Since when none of this is in sight.
    unseen: Option<Instant>,
    keys: Keys,
    hover: Option<Act>,
    pressed: Option<Act>,
    hand: Hand,
    /// The keys that are down on the device, by their numbers there.
    held: Vec<u32>,
    /// How far the list is scrolled, in pixels.
    offset: f64,
    slip: Option<Slip>,
    settings: HashMap<String, J>,
    kinds: Option<Result<J, String>>,
    films: BTreeMap<String, Films>,
    /// Those that ran when this was in sight last: another one that runs is
    /// news, which the tab says with a dot.
    noticed: Option<HashSet<String>>,
    /// An agent asked for one to be looked at, and it was not yet.
    called: bool,
    /// Files are being chosen for this one.
    chooses: Option<String>,
    /// The picture or the film that was said to be kept last.
    kept: Option<PathBuf>,
    /// Whose agent uses the one in front, and what that is called.
    user: Option<(u32, String)>,
    waking: Option<Instant>,
}

/// How long something has gone on, as a clock says it.
fn clock(since: Instant) -> String {
    let seconds = since.elapsed().as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Draws what is as round at each corner of a rectangle as that says: at once
/// where they are alike, else a quarter after the other.
fn each_corner(p: &mut Paint<'_, '_>, r: Rect, round: [f64; 4], draw: impl Fn(&mut Paint<'_, '_>, f64)) {
    if round.iter().all(|one| (one - round[0]).abs() < 0.5) {
        return draw(p, round[0]);
    }
    // What is drawn round it belongs to it as well.
    let around = p.px(8.);
    let (left, top, width, height) = (r.x - around, r.y - around, r.width / 2 + around, r.height / 2 + around);
    let (right, foot) = (left + width, top + height);
    let (rest, below) = (r.width + 2 * around - width, r.height + 2 * around - height);
    let quarters = [(left, top, width, height), (right, top, rest, height), (right, foot, rest, below), (left, foot, width, below)];
    for ((x, y, width, height), round) in quarters.into_iter().zip(round) {
        p.marks.push(Mark::Clip(Some(Rect { x, y, width, height })));
        draw(p, round);
    }
    p.marks.push(Mark::Clip(None));
}

/// The sign of a device.
fn sign(form: Form) -> Icon {
    match form {
        Form::Foldable => Icon::Foldable,
        Form::Tablet => Icon::Tablet,
        Form::Watch => Icon::Watch,
        Form::Phone | Form::Other => Icon::Handset,
    }
}

/// What a device is and what it runs, where its name does not say it.
fn facts(device: &Device) -> Cow<'_, str> {
    if device.name == device.model || device.model.is_empty() { device.version.as_str().into() } else { format!("{} · {}", device.model, device.version).into() }
}

fn wide(style: Style, text: &str, scale: f64) -> i32 {
    (style.wide(text) * scale).ceil() as i32 + 1
}

/// What a person can press on every device of a kind, under its screen.
fn buttons(device: &Device) -> Vec<(Act, Icon, &'static str)> {
    let home = (Act::Press("home"), Icon::Home, "Home");
    let more = (Act::More, Icon::More, "More");
    let rotate = (Act::Rotate, Icon::Rotate, "Rotate");
    match (device.system, device.form) {
        (System::Android, _) => vec![(Act::Press("back"), Icon::Left, "Back"), home, (Act::Press("switcher"), Icon::Recents, "Recents"), rotate, more],
        (System::Ios, Form::Watch) => vec![home, (Act::Picture, Icon::Camera, "Picture"), more],
        (System::Ios, _) => vec![home, (Act::Press("lock"), Icon::Lock, "Lock"), rotate, (Act::Picture, Icon::Camera, "Picture"), more],
    }
}

const FOLDS: [(&str, &str); 3] = [("Open", "open"), ("Half", "half"), ("Closed", "closed")];

/// Where everything stands while one device is in front.
struct Layout {
    chips: Vec<(String, Rect)>,
    rest: Option<(Rect, usize)>,
    all: Rect,
    /// The line under them, and what of it can be pressed.
    facts: Rect,
    link: Option<(Act, Rect)>,
    stage: Rect,
    /// The screen itself, and the edge round it.
    screen: Rect,
    body: Rect,
    /// How round the corners of the edge are, in points, from the top left
    /// clockwise.
    round: [f64; 4],
    main: Option<(Act, Rect)>,
    fold: Option<(Rect, Vec<Rect>)>,
    buttons: Vec<(Act, Rect, Icon, &'static str)>,
    slip: Option<forms::Laid>,
}

/// The head of every page: the devices that run, how many more there are, and
/// the way to all.
type Head = (Vec<(String, Rect)>, Option<(Rect, usize)>, Rect);

/// Why nothing of a device can be seen, whether that is a failure, and the
/// button that does something about it.
type Absent = (Cow<'static, str>, bool, Option<(Main, &'static str)>);

/// How thick the edge of a device is round its screen, in points.
const BEZEL: f64 = 5.;

impl Devices {
    fn front(&self) -> Option<&Device> {
        self.side.device(self.front.as_deref()?)
    }

    /// Those that run, and the one in front also where it does not.
    fn chips(&self) -> Vec<&Device> {
        self.side.list.iter().filter(|one| one.state != State::Off || Some(&one.id) == self.front.as_ref()).collect()
    }

    /// Its head is the same on every page: what runs, and the way to all.
    fn head(&self, panel: Rect, scale: f64) -> Head {
        let px = |n: f64| (n * scale).round() as i32;
        let (y, height, gap) = (panel.y + px(6.), px(26.), px(4.));
        let width = px(8. + 15. + 5. + 8.) + wide(Style::Entry, "All", scale);
        let all = Rect { x: panel.x + panel.width - px(8.) - width, y, width, height };
        let (left, room) = (panel.x + px(6.), all.x - px(6.) - panel.x - px(6.));
        let chips = self.chips();
        let natural: Vec<i32> = chips.iter().map(|one| px(8. + 15. + 5. + 9.) + wide(Style::Entry, &one.name, scale).min(px(132.))).collect();
        let more = |count: usize| px(16.) + wide(Style::Entry, &format!("+{count}"), scale);
        // As many as there is room for, each with enough of its name to be
        // known by, and always the one in front.
        let least = px(8. + 15. + 5. + 9. + 36.);
        let front = chips.iter().position(|one| Some(&one.id) == self.front.as_ref());
        let mut shown = chips.len();
        let fits = |shown: usize| {
            let rest = chips.len() - shown;
            let taken = if rest > 0 { more(rest) + gap } else { 0 };
            shown as i32 * least + gap * (shown as i32 - 1).max(0) + taken <= room
        };
        while shown > 1 && !fits(shown) {
            shown -= 1;
        }
        let mut of: Vec<usize> = (0..shown).collect();
        if let (Some(front), Some(last)) = (front.filter(|&front| front >= shown), of.last_mut()) {
            *last = front;
        }
        let rest = chips.len() - of.len();
        let room = room - if rest > 0 { more(rest) + gap } else { 0 } - gap * (of.len() as i32 - 1).max(0);
        // The one in front has its name whole, where the others keep their
        // least beside it. What some of them do not need goes to the rest.
        let first = front.map_or(0, |front| natural[front].min(room - least * (of.len() as i32 - 1)));
        let others: Vec<i32> = of.iter().filter(|&&i| Some(i) != front).map(|&i| natural[i]).collect();
        let room = room - first;
        let mut each = room / (others.len() as i32).max(1);
        for _ in 0..others.len() {
            let (small, large): (Vec<i32>, Vec<i32>) = others.iter().partition(|&&n| n <= each);
            if large.is_empty() {
                break;
            }
            let next = (room - small.iter().sum::<i32>()) / large.len() as i32;
            if next == each {
                break;
            }
            each = next;
        }
        let mut x = left;
        let placed = of
            .iter()
            .map(|&i| {
                let r = Rect { x, y, width: if Some(i) == front { first } else { natural[i].min(each) }, height };
                x += r.width + gap;
                (chips[i].id.clone(), r)
            })
            .collect();
        (placed, (rest > 0).then(|| (Rect { x, y, width: more(rest), height }, rest)), all)
    }

    fn layout(&self, device: &Device, panel: Rect, scale: f64) -> Layout {
        let px = |n: f64| (n * scale).round() as i32;
        let (chips, rest, all) = self.head(panel, scale);
        let facts = Rect { x: panel.x + px(12.), y: panel.y + px(35.), width: panel.width - px(24.), height: px(18.) };
        let link = self.link(device).map(|(act, words)| {
            // Before the words a sign: whose agent it is, or that it records.
            let width = (wide(Style::Note, &words, scale) + px(17. + 8.)).min(facts.width * 2 / 3);
            (act, Rect { x: facts.x + facts.width - width + px(4.), width, ..facts })
        });
        let foot = panel.y + panel.height;
        let keys = buttons(device);
        let row = Rect { x: panel.x + px(6.), y: foot - px(48.), width: panel.width - px(12.), height: px(44.) };
        // No wider than thumbs would have them, in the middle of a wide panel.
        let each = (row.width / keys.len() as i32).min(px(76.));
        let start = row.x + (row.width - each * keys.len() as i32) / 2;
        let buttons = keys.into_iter().enumerate().map(|(i, (act, icon, name))| (act, Rect { x: start + i as i32 * each, width: each, ..row }, icon, name)).collect();
        let mut end = row.y - px(4.);
        let fold = (device.form == Form::Foldable).then(|| {
            let words = FOLDS.map(|(word, _)| word);
            let (whole, _) = look::segments(&words, 0, 0, scale);
            let at = look::segments(&words, panel.x + (panel.width + whole.width) / 2, end - px(4.) - whole.height / 2, scale);
            end = at.0.y - px(4.);
            at
        });
        let stage = Rect { x: panel.x, y: facts.y + facts.height + px(6.), width: panel.width, height: (end - facts.y - facts.height - px(6.)).max(0) };
        let shown = self.shown.as_ref().filter(|shown| shown.id == device.id).and_then(|shown| shown.screen.as_ref());
        let size = shown.map_or((f64::from(device.width), f64::from(device.height)), |screen| screen.size);
        let size = if size.0 > 0. && size.1 > 0. { size } else { (1080., 2340.) };
        let edge = px(BEZEL);
        let (across, down) = (f64::from((stage.width - px(24.) - 2 * edge).max(1)), f64::from((stage.height - px(8.) - 2 * edge).max(1)));
        // Never larger than sharp, or than it is in the hand where its own
        // pixels are large.
        let most = (scale / device.scale.max(0.5)).max(1.);
        let by = (across / size.0).min(down / size.1).min(most);
        let (width, height) = ((size.0 * by).round() as i32, (size.1 * by).round() as i32);
        let screen = Rect { x: stage.x + (stage.width - width) / 2, y: stage.y + (stage.height - height) / 2, width, height };
        let body = Rect { x: screen.x - edge, y: screen.y - edge, width: width + 2 * edge, height: height + 2 * edge };
        // Until it is known, as those of its kind are.
        let usual = size.0.min(size.1) * match device.form {
            Form::Phone => 0.14,
            Form::Foldable => 0.08,
            Form::Tablet => 0.03,
            Form::Watch => 0.24,
            Form::Other => 0.,
        };
        let round = shown.map_or([usual; 4], |screen| screen.corners).map(|corner| (corner * by / scale).max(2.) + BEZEL);
        let main = self.absent(device).and_then(|(_, _, button)| button).map(|(act, words)| {
            let width = look::button_wide(words, false, scale).min(screen.width - px(12.));
            (Act::Main(act), Rect { x: screen.x + (screen.width - width) / 2, y: screen.y + screen.height / 2 + px(14.), width, height: px(28.) })
        });
        let slip = self.slip.as_ref().map(|slip| slip.lay(panel, foot - px(6.), scale));
        Layout { chips, rest, all, facts, link, stage, screen, body, round, main, fold, buttons, slip }
    }

    /// Why there is nothing to be seen of the device in front, and what can
    /// be done about it.
    fn absent(&self, device: &Device) -> Option<Absent> {
        match device.state {
            State::Off => {
                return Some(match &device.broken {
                    Some(why) => (why.clone().into(), true, None),
                    None => ("It is off.".into(), false, Some((Main::Start, "Start"))),
                });
            }
            State::Stopping => return Some(("Shutting down…".into(), false, None)),
            State::Starting | State::On => {}
        }
        let shown = self.shown.as_ref().filter(|shown| shown.id == device.id);
        if let Some((why, told)) = shown.and_then(|shown| shown.waits.as_ref()) {
            return match why.as_str() {
                "dark" => Some(("The screen is off.".into(), false, Some((Main::Wake, "Wake")))),
                "stopping" => Some(("Shutting down…".into(), false, None)),
                "off" => Some(("It is off.".into(), false, Some((Main::Start, "Start")))),
                "starting" => Some(("Starting…".into(), false, None)),
                _ => Some((told.clone().map_or("Its screen does not come.".into(), Cow::Owned), true, Some((Main::Again, "Try Again")))),
            };
        }
        if let Some(why) = self.side.failed.as_ref().filter(|_| !self.side.is_open()) {
            return Some((why.clone().into(), true, Some((Main::Again, "Try Again"))));
        }
        (device.state == State::Starting && shown.is_none_or(|shown| shown.screen.is_none())).then_some(("Starting…".into(), false, None))
    }

    /// What stands at the end of the line under the head: a film that is made,
    /// or whose agent uses it.
    fn link(&self, device: &Device) -> Option<(Act, Cow<'_, str>)> {
        if let Some(films) = self.films.get(&device.id) {
            return Some((Act::Film, format!("Stop Recording {}", clock(films.since)).into()));
        }
        self.user.as_ref().filter(|(id, _)| device.users.first() == Some(id)).map(|(id, name)| (Act::User(*id), name.as_str().into()))
    }

    /// Something here turns: a device that begins or ends.
    pub(super) fn turns(&self) -> bool {
        self.side.list.iter().any(|one| matches!(one.state, State::Starting | State::Stopping)) || matches!(&self.page, Page::New(new) if new.busy) || self.slip.as_ref().is_some_and(|slip| slip.busy)
    }

    /// The pointer is not over any of this any more.
    fn forgets_pointer(&mut self) {
        self.hover = None;
    }

    fn unwatches(&mut self) {
        if let Some(shown) = self.shown.take() {
            self.side.unwatch(shown.watch);
        }
    }

    /// Wakes the window then, unless it wakes before that anyway.
    fn wakes(&mut self, view: View, after: Duration) {
        let (now, at) = (Instant::now(), Instant::now() + after);
        if self.waking.is_none_or(|due| due <= now || at + Duration::from_millis(5) < due) {
            self.waking = Some(at);
            view.waker().wake_after(after);
        }
    }

    /// The one to be in front in a workspace: the one looked at there last,
    /// else one that its agents use, else the one that runs.
    fn choose(&self, bar: &Bar) -> Option<String> {
        let ws = bar.workspace_in_front();
        let chosen = self.chosen.get(ws.map_or("", |ws| &ws.id));
        if let Some(id) = chosen.filter(|id| self.side.device(id).is_some()) {
            return Some(id.clone());
        }
        let running = || self.side.list.iter().filter(|one| one.state.runs());
        let here = |one: &&Device| ws.is_some_and(|ws| one.users.iter().any(|&id| bar.workspace_of(id).is_some_and(|of| of.id == ws.id)));
        running().find(here).or_else(|| running().max_by_key(|one| one.last)).map(|one| one.id.clone())
    }
}

impl Viewer {
    /// Where the devices stand, while the panel shows them.
    pub(super) fn devices_area(&self) -> Option<Rect> {
        self.bar.as_ref().filter(|bar| bar.panel == sidebar::Panel::Devices).and_then(Bar::panel_area)
    }

    /// How low something may reach that is said at the window's foot: not
    /// over the buttons of the device, which are pressed again and again.
    pub(super) fn over_device_buttons(&self, y: i32) -> i32 {
        let d = &self.devices;
        let (Some(panel), Some(device), Page::Screen) = (self.devices_area(), d.front(), &d.page) else { return y };
        let l = d.layout(device, panel, self.glyphs.scale);
        let top = l.fold.map(|(whole, _)| whole.y).or_else(|| l.buttons.first().map(|(_, r, ..)| r.y));
        top.map_or(y, |top| y.min(top - (6. * self.glyphs.scale).round() as i32))
    }

    /// Whether the keyboard is on a device, or in a field beside it.
    pub(super) fn devices_have_keys(&self) -> bool {
        self.devices.keys != Keys::Nobody && self.devices_area().is_some()
    }

    fn workspace_for_devices(&self) -> String {
        self.bar.as_ref().and_then(Bar::workspace_in_front).map(|ws| ws.id.clone()).unwrap_or_default()
    }

    /// Puts a device in front, of the workspace in front.
    fn show_device(&mut self, view: View, id: &str) {
        let of = self.workspace_for_devices();
        self.device_lets_go();
        let d = &mut self.devices;
        d.chosen.insert(of, id.to_owned());
        (d.page, d.slip, d.front) = (Page::Screen, None, Some(id.to_owned()));
        view.request_frame();
    }

    /// Keeps up with the devices: by a line to them while they are in sight,
    /// and with a light look now and then while they are not.
    pub(super) fn sync_devices(&mut self, view: View) {
        let seen = self.devices_area().is_some() && (self.control || view.on_screen());
        let keeps_up = self.control || self.keeps_up(view);
        if self.bar.is_none() {
            return;
        }
        if self.devices.side.is_of(&self.connection) {
            let (chosen, side) = (std::mem::take(&mut self.devices.chosen), std::mem::take(&mut self.devices.side));
            self.devices = Devices { chosen, side, ..Devices::default() };
        }
        let d = &mut self.devices;
        let waker = view.waker();
        if seen {
            d.unseen = None;
            d.side.opens(&waker);
        } else {
            let since = *d.unseen.get_or_insert_with(Instant::now);
            let runs = !d.side.running().is_empty();
            if !d.side.is_open() && d.side.kept() && runs {
                // Somebody has them in use: what they do is told at once.
                d.side.opens(&waker);
            }
            if d.shown.is_some() {
                match UNSEEN.checked_sub(since.elapsed()).filter(|left| !left.is_zero()) {
                    Some(left) => d.wakes(view, left),
                    None => d.unwatches(),
                }
            }
            if d.side.is_open() && d.films.is_empty() && !runs {
                match QUIET.checked_sub(since.elapsed()).filter(|left| !left.is_zero()) {
                    Some(left) => d.wakes(view, left),
                    None => d.side.closes(),
                }
            }
        }
        if !d.side.is_open() && keeps_up {
            if d.side.glances(&waker) {
                view.request_frame();
            }
            d.wakes(view, LOOKS);
        }
        if !d.films.is_empty() && seen {
            view.request_frame();
            d.wakes(view, Duration::from_millis(500));
        }
        for news in self.devices.side.tends(&waker) {
            self.device_news(view, news);
        }
        self.tend_screen(view);
        self.tend_fingers(view);
        let Some(bar) = &mut self.bar else { return };
        let d = &mut self.devices;
        let front = d.choose(bar);
        if d.front != front {
            (d.front, d.slip) = (front, None);
            view.request_frame();
        }
        d.user = d.front().and_then(|one| one.users.first()).map(|&id| (id, bar.name(id).into_owned()));
        d.watches(view, seen, bar, self.glyphs.scale);
        // The tab, and whether it has something to tell.
        let running: HashSet<String> = d.side.running().into_iter().collect();
        if seen {
            (d.noticed, d.called) = (Some(running), false);
        } else if d.side.known || d.side.there() {
            let noticed = d.noticed.get_or_insert_with(|| running.clone());
            noticed.retain(|id| running.contains(id));
        }
        let news = !seen && (d.called || d.noticed.as_ref().is_some_and(|noticed| d.side.running().iter().any(|id| !noticed.contains(id))));
        let there = d.side.there() || !d.side.running().is_empty();
        if bar.tell_devices(there, news) {
            view.request_frame();
        }
        if self.devices.keys == Keys::Screen && !self.device_takes_keys() {
            self.device_lets_go();
        }
    }

    /// Draws the picture that came of the device in front, where the window
    /// does that itself, and says why there will be none any more.
    fn tend_screen(&mut self, view: View) {
        let d = &mut self.devices;
        let Some(shown) = &mut d.shown else { return };
        let Some((another, failed)) = shown.glass.as_ref().map(Glass::news) else { return };
        if let Some(why) = failed {
            d.side.unwatch(shown.watch);
            (shown.glass, shown.waits) = (None, Some(("fault".into(), Some(why))));
        } else if !another {
            return;
        }
        view.request_frame();
    }

    /// Whether what is typed can go to the device in front.
    fn device_takes_keys(&self) -> bool {
        let d = &self.devices;
        matches!(d.page, Page::Screen) && d.slip.is_none() && d.front().is_some_and(|one| one.state.runs() && one.deaf.is_none()) && self.devices_area().is_some()
    }

    fn device_news(&mut self, view: View, news: News) {
        view.request_frame();
        match news {
            News::Watch(watch, told) => {
                let remote = self.devices.side.remote();
                let Some(shown) = self.devices.shown.as_mut().filter(|shown| shown.watch == watch) else {
                    return self.film_told(view, watch, &told);
                };
                match told.str("is") {
                    Some("screen") => {
                        let screen = Screen::read(&told);
                        let another = shown.screen.as_ref().map(|screen| screen.context) != screen.as_ref().map(|screen| screen.context);
                        if !remote && (another || screen.as_ref().is_some_and(|screen| screen.path.is_some())) {
                            // What went before stays until there is this.
                            shown.glass = screen.as_ref().and_then(|screen| screen.glass(view));
                        }
                        if let (Some(glass), Some(screen)) = (&shown.glass, &screen) {
                            glass.rounds(screen.corners, screen.size.0);
                        }
                        (shown.screen, shown.waits) = (screen, None);
                    }
                    Some("drew") => {
                        if let Some(glass) = &shown.glass {
                            glass.drew();
                        }
                    }
                    Some("waits") => {
                        let why = told.str("why").unwrap_or_default().to_owned();
                        if why != "dark" {
                            shown.screen = shown.screen.take().map(|screen| Screen { context: None, path: None, ..screen });
                            shown.glass = shown.glass.take().filter(|_| remote);
                        }
                        shown.waits = Some((why, told.str("told").map(str::to_owned)));
                    }
                    Some("ended") => {
                        self.devices.shown = None;
                    }
                    _ => {}
                }
            }
            News::List => {}
            News::Show(terminal, id) => self.device_called(view, terminal, &id),
            News::Answer(asked, answer) => self.device_answers(view, asked, answer),
            News::Anew => {
                let d = &mut self.devices;
                d.shown = None;
                if !std::mem::take(&mut d.films).is_empty() {
                    self.toast_failed(view, "The recording was cut off.");
                }
            }
        }
    }

    /// An agent asks that one be looked at. It never takes the panel by
    /// itself: the tab gets its dot, and the device is in front there.
    fn device_called(&mut self, view: View, terminal: Option<u32>, id: &str) {
        let of = terminal.and_then(|id| self.bar.as_ref()?.workspace_of(id)).map(|ws| ws.id.clone()).unwrap_or_default();
        let here = of == self.workspace_for_devices();
        let d = &mut self.devices;
        d.chosen.insert(of, id.to_owned());
        d.called = true;
        if here && matches!(d.page, Page::Screen | Page::All) && d.slip.is_none() {
            d.page = Page::Screen;
        }
        view.request_frame();
    }

    pub(super) fn draw_devices(&self, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let (Some(panel), Some(bar)) = (self.devices_area(), &self.bar) else { return None };
        let scale = self.glyphs.scale;
        let mut p = Paint { marks, scale };
        let d = &self.devices;
        match (&d.page, d.front()) {
            (Page::Screen, Some(device)) => {
                let l = d.layout(device, panel, scale);
                d.draw_head(&l.chips, l.rest, l.all, false, bar, &mut p, &self.theme);
                d.draw_screen(device, &l, bar, &mut p, &self.theme)
            }
            (page, _) => {
                let (chips, rest, all) = d.head(panel, scale);
                let on = matches!(page, Page::Screen | Page::All);
                d.draw_head(&chips, rest, all, on, bar, &mut p, &self.theme);
                d.draw_page(panel, bar, &mut p, &self.theme)
            }
        }
    }

    pub(super) fn describe_devices(&self, rows: &mut String) {
        let (Some(panel), Some(bar)) = (self.devices_area(), &self.bar) else { return };
        self.devices.describe(panel, self.glyphs.scale, bar, rows);
    }

    /// Has the screen stand where the frame that is about to show has it.
    pub(super) fn settle_devices(&self, over: &[Mark<'_>]) {
        let Some(shown) = &self.devices.shown else { return };
        let Some(glass) = &shown.glass else { return };
        glass.stand(shown.screen.as_ref().and_then(|screen| {
            let seen = over::seen(over)?;
            let by = f64::from(seen.at.width) / screen.size.0.max(1.);
            Some(Stand {
                at: Place { x: seen.at.x.into(), y: seen.at.y.into(), width: seen.at.width.into(), height: seen.at.height.into(), round: 0. },
                size: screen.raw,
                turn: screen.turn,
                corners: screen.corners.map(|corner| corner * by),
                cuts: seen.cuts,
                shade: seen.shade,
            })
        }));
    }

    /// The film of a device ends, and where it is is said.
    fn end_film(&mut self, view: View, id: &str) {
        let Some(films) = self.devices.films.remove(id) else { return };
        match self.devices.side.filmed(films.watch) {
            Ok(path) => self.device_kept(view, "Recording saved in Downloads", &path),
            Err(why) => self.toast_failed(view, why),
        }
        view.request_frame();
    }

    /// Something of a film came: that its device is gone.
    fn film_told(&mut self, view: View, watch: u32, told: &J) {
        let ends = told.str("is") == Some("ended") || told.str("is") == Some("waits") && matches!(told.str("why"), Some("off" | "stopping"));
        if ends && let Some(id) = self.devices.films.iter().find(|(_, films)| films.watch == watch).map(|(id, _)| id.clone()) {
            self.end_film(view, &id);
        }
    }
}

impl Devices {
    /// Watches the screen of the device in front while it is in sight, and no
    /// other one.
    fn watches(&mut self, view: View, seen: bool, bar: &Bar, scale: f64) {
        let wanted = self.front().filter(|one| seen && one.state.runs() && matches!(self.page, Page::Screen)).cloned();
        let Some(device) = wanted else {
            // It is gone, or another page is in front.
            let gone = self.shown.as_ref().is_some_and(|shown| self.side.device(&shown.id).is_none_or(|one| one.state == State::Off));
            if gone || seen && !matches!(self.page, Page::Screen) {
                self.unwatches();
            }
            return;
        };
        if !self.side.is_open() || self.shown.as_ref().is_some_and(|shown| shown.id == device.id) {
            return;
        }
        self.unwatches();
        let watch = self.side.watch();
        let told = J::obj().with("do", "watch").with("watch", u64::from(watch)).with("device", device.id.as_str());
        let mut shown = Shown { id: device.id.clone(), watch, screen: None, waits: None, glass: None, edge: 0 };
        if self.side.remote() {
            match Glass::encoded(view) {
                Ok((glass, shows)) => {
                    self.side.shows(watch, shows);
                    shown.glass = Some(glass);
                }
                Err(why) => {
                    // What cannot be shown is not asked for.
                    shown.waits = Some(("fault".into(), Some(why)));
                    self.shown = Some(shown);
                    return;
                }
            }
            // As large as it stands here, a little more for a panel that grows.
            let l = bar.panel_area().map(|panel| self.layout(&device, panel, scale));
            let edge = l.map_or(1600, |l| l.screen.width.max(l.screen.height) as u64 * 5 / 4);
            shown.edge = edge.clamp(640, 2400);
            self.side.say(&told.with("as", "h264").with("edge", shown.edge).with("rate", 60u64).with("bits", 9_000_000u64));
        } else {
            self.side.say(&told.with("as", if desktop::glass::ready() { "layer" } else { "map" }));
        }
        self.shown = Some(shown);
        if !self.settings.contains_key(&device.id) {
            self.asks_settings(&device);
        }
    }

    /// How a device is set, for the ticks of its menus.
    fn asks_settings(&mut self, device: &Device) {
        let asked = Asked::Settings(device.id.clone());
        if device.state == State::On && !self.side.asks_for(&asked) {
            let told = self.side.tell("settings", &device.id);
            self.side.ask(told, asked);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_head(&self, chips: &[(String, Rect)], rest: Option<(Rect, usize)>, all: Rect, on_all: bool, bar: &Bar, p: &mut Paint<'_, '_>, theme: &Theme) {
        let c = &theme.chrome;
        for (id, r) in chips {
            let Some(one) = self.side.device(id) else { continue };
            let front = !on_all && matches!(self.page, Page::Screen) && self.front.as_ref() == Some(id);
            let lit = look::lit(*r, self.hover == Some(Act::Chip(id.clone())));
            if front || lit {
                p.fill(*r, 7., if front { c.focus } else { c.hover });
            }
            let ink = if front || lit { c.label } else { c.secondary };
            let at = Rect { x: r.x + p.px(8.), width: p.px(15.), ..*r };
            let (icon, color) = self.sign_of(one, bar, ink, theme);
            p.sized(at, icon, 15., color);
            let words = Rect { x: at.x + p.px(20.), width: r.x + r.width - p.px(8.) - at.x - p.px(20.), ..*r };
            p.text(words, &cut_middle(Style::Entry, &one.name, words.width, p.scale), Style::Entry, Align::Start, ink);
        }
        if let Some((r, count)) = rest {
            let lit = look::lit(r, self.hover == Some(Act::Rest));
            if lit {
                p.fill(r, 7., c.hover);
            }
            p.text(r, &format!("+{count}"), Style::Entry, Align::Center, if lit { c.label } else { c.secondary });
        }
        let lit = look::lit(all, self.hover == Some(Act::All));
        if on_all || lit {
            p.fill(all, 7., if on_all { c.focus } else { c.hover });
        }
        let ink = if on_all || lit { c.label } else { c.secondary };
        p.sized(Rect { x: all.x + p.px(8.), width: p.px(15.), ..all }, Icon::Menu, 13., ink);
        p.text(Rect { x: all.x + p.px(28.), width: all.width - p.px(28.), ..all }, "All", Style::Entry, Align::Start, ink);
    }

    /// What stands before a device's name: that it begins or ends, whose agent
    /// uses it, or what it is.
    fn sign_of(&self, one: &Device, bar: &Bar, ink: Rgb, theme: &Theme) -> (Icon, Rgb) {
        if matches!(one.state, State::Starting | State::Stopping) {
            return (Icon::Spinner(bar.step()), theme.chrome.secondary);
        }
        match one.users.iter().find_map(|&id| bar.agent_in(id)) {
            Some(agent) => (Icon::agent(agent.name()), ink),
            None => (sign(one.form), ink),
        }
    }

    fn draw_screen(&self, device: &Device, l: &Layout, bar: &Bar, p: &mut Paint<'_, '_>, theme: &Theme) -> Option<Rect> {
        let c = &theme.chrome;
        // What it is, and at the end who uses it or what is made of it.
        let room = l.link.as_ref().map_or(l.facts.width, |(_, r)| r.x - l.facts.x - p.px(8.));
        let (said, ink) = match &device.deaf {
            Some(why) => (why.as_str().into(), theme.status_label("error")),
            None => (facts(device), c.tertiary),
        };
        p.text(Rect { width: room.max(0), ..l.facts }, &said, Style::Note, Align::Start, ink);
        if let Some((act, r)) = &l.link {
            let lit = look::lit(*r, self.hover.as_ref() == Some(act));
            let ink = if lit { c.label } else { c.secondary };
            match act {
                Act::Film => {
                    let dot = Rect { x: r.x + p.px(4.), y: r.y + (r.height - p.px(7.)) / 2, width: p.px(7.), height: p.px(7.) };
                    p.fill(dot, 3.5, tint(look::danger_fill(theme), 0xff));
                    p.text(Rect { x: r.x + p.px(4.), width: r.width - p.px(8.), ..*r }, &self.link(device).map(|(_, words)| words).unwrap_or_default(), Style::Note, Align::End, ink);
                }
                Act::User(id) => {
                    let name = self.user.as_ref().map_or("", |(_, name)| name);
                    let most = r.width - p.px(8. + 17.);
                    let name = cut_middle(Style::Note, name, most, p.scale).into_owned();
                    let words = wide(Style::Note, &name, p.scale);
                    let end = r.x + r.width - p.px(4.);
                    p.text(Rect { x: end - words, width: words, ..*r }, &name, Style::Note, Align::Start, ink);
                    p.sized(Rect { x: end - words - p.px(17.), width: p.px(13.), ..*r }, bar.agent_in(*id).map_or(Icon::Prompt, |agent| Icon::agent(agent.name())), 13., ink);
                }
                _ => {}
            }
        }
        // The device: an edge as dark as those are, whatever the window's
        // colors, and its screen in it.
        let keys = self.keys == Keys::Screen;
        each_corner(p, l.body, l.round, |p, round| {
            p.fill(l.body, round, if theme.is_dark() { [0x2a, 0x2a, 0x2e, 0xff] } else { [0x1d, 0x1d, 0x20, 0xff] });
            look::edge(p, l.body, round, tint([0x80, 0x80, 0x88], 0x60));
            p.fill(l.screen, round - BEZEL, [0, 0, 0, 0xff]);
            if keys {
                look::ring(p, l.body, round, theme);
            }
        });
        let shown = self.shown.as_ref().filter(|shown| shown.id == device.id && shown.screen.is_some());
        let absent = self.absent(device);
        if absent.is_none() && shown.is_some_and(|shown| shown.glass.is_some()) {
            let (x, y, width, height) = (l.screen.x, l.screen.y, l.screen.width.max(0) as u16, l.screen.height.max(0) as u16);
            p.marks.extend(shown.and_then(|shown| shown.glass.as_ref()?.picture()).map(|key| Mark::Picture { key, x, y, width, height }));
            p.marks.push(Mark::Glass { x, y, width, height });
        }
        if let Some((why, failed, button)) = absent {
            self.draw_absent(device, l, &why, failed, button, bar, p);
        }
        if let Some((whole, each)) = &l.fold {
            let at = match device.hinge {
                Some(0..=20) => Some(2),
                Some(21..=159) => Some(1),
                Some(_) => Some(0),
                None => None,
            };
            let hover = if let Some(Act::Fold(at)) = self.hover { Some(at) } else { None };
            look::segmented(p, *whole, each, &FOLDS.map(|(word, _)| word), at, hover, look::State::REST.off(!device.state.runs()), theme);
        }
        for (act, r, icon, name) in &l.buttons {
            let off = !device.state.runs() && *act != Act::More;
            let lit = look::lit(*r, self.hover.as_ref() == Some(act)) && !off;
            let face = p.inset(*r, 2., 0.);
            if lit {
                p.fill(face, 8., if self.pressed.as_ref() == Some(act) { c.focus } else { c.hover });
            }
            let ink = look::ink(if lit { c.label } else { c.secondary }, off, theme);
            p.sized(Rect { y: r.y + p.px(5.), height: p.px(20.), ..*r }, *icon, 18., ink);
            p.text(Rect { y: r.y + p.px(25.), height: p.px(15.), ..*r }, name, Style::Age, Align::Center, ink);
        }
        self.slip.as_ref().zip(l.slip.as_ref()).and_then(|(slip, at)| slip.draw(at, self.keys == Keys::Field, self.hover.as_ref(), bar.step(), p, theme))
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_absent(&self, device: &Device, l: &Layout, why: &str, failed: bool, button: Option<(Main, &'static str)>, bar: &Bar, p: &mut Paint<'_, '_>) {
        // On the dark glass, in every look of the window.
        let (label, dim) = ([0xf2, 0xf2, 0xf4], [0xa8, 0xa8, 0xb0]);
        let middle = l.screen.y + l.screen.height / 2;
        let room = Rect { x: l.screen.x + p.px(10.), width: l.screen.width - p.px(20.), ..l.screen };
        let lines = crate::app::question::even(why, Style::Quiet, f64::from(room.width) / p.scale);
        let most = lines.len().min(6);
        let top = if button.is_some() { middle + p.px(4.) - most as i32 * p.px(18.) } else { middle - p.px(14.) };
        // Over the words, however many lines they take.
        let icon = Rect { y: top - p.px(44.), height: p.px(32.), ..l.screen };
        if button.is_none() && !failed {
            p.sized(icon, Icon::Spinner(bar.step()), 22., dim);
        } else {
            p.sized(icon, if failed { Icon::Problem } else { sign(device.form) }, 28., dim);
        }
        for (n, line) in lines.into_iter().take(most).enumerate() {
            p.text(Rect { y: top + n as i32 * p.px(18.), height: p.px(18.), ..room }, &why[line], Style::Quiet, Align::Center, label);
        }
        if let (Some((_, words)), Some((act, r))) = (button, &l.main) {
            let lit = look::lit(*r, self.hover.as_ref() == Some(act));
            p.fill(*r, 7., tint([0xff; 3], if self.pressed.as_ref() == Some(act) { 0x50 } else if lit { 0x3a } else { 0x2a }));
            p.text(*r, words, Style::Heading, Align::Center, [0xff; 3]);
        }
    }

    /// What is at a place of the panel.
    fn hit(&self, panel: Rect, scale: f64, x: f64, y: f64) -> Option<(Act, Rect)> {
        let (chips, rest, all) = self.head(panel, scale);
        let head = chips.into_iter().map(|(id, r)| (Act::Chip(id), r)).chain(rest.map(|(r, _)| (Act::Rest, r))).chain([(Act::All, all)]);
        if let Some(found) = head.into_iter().find(|(_, r)| r.contains(x, y)) {
            return Some(found);
        }
        match (&self.page, self.front()) {
            (Page::Screen, Some(device)) => {
                let l = self.layout(device, panel, scale);
                if let Some(slip) = &l.slip
                    && slip.card.contains(x, y)
                {
                    return slip.parts().find(|(_, r)| r.contains(x, y));
                }
                let fold = l.fold.into_iter().flat_map(|(_, each)| each.into_iter().enumerate().map(|(at, r)| (Act::Fold(at), r)));
                l.link.into_iter().chain(l.main).chain(fold).chain(l.buttons.into_iter().map(|(act, r, ..)| (act, r))).find(|(_, r)| r.contains(x, y))
            }
            _ => self.page_parts(panel, scale).into_iter().find(|(_, r)| r.contains(x, y)),
        }
    }

    /// What its tip says of a part that says too little by itself.
    fn tip(&self, act: &Act, bar: &Bar) -> Option<String> {
        match act {
            Act::Chip(id) | Act::Row(id) => self.side.device(id).map(|one| format!("{}\n{}", one.name, facts(one))),
            Act::All => Some("All simulators and emulators".into()),
            Act::User(id) => Some(format!("Go to {}", bar.name(*id))),
            Act::RowMore(_) | Act::AppMore(_) => Some("More".into()),
            _ => None,
        }
    }

    fn describe(&self, panel: Rect, scale: f64, bar: &Bar, rows: &mut String) {
        let (chips, rest, all) = self.head(panel, scale);
        for (id, r) in chips {
            let state = self.side.device(&id).map_or("gone", |one| one.state.word());
            let _ = writeln!(rows, "devices chip {r} {id} {state}");
        }
        if let Some((r, count)) = rest {
            let _ = writeln!(rows, "devices rest {r} {count}");
        }
        let _ = writeln!(rows, "devices all {all}");
        if let (Page::Screen, Some(device)) = (&self.page, self.front()) {
            let l = self.layout(device, panel, scale);
            let shown = self.shown.as_ref().filter(|shown| shown.id == device.id);
            let live = shown.is_some_and(|shown| shown.glass.is_some() && shown.screen.is_some() && shown.waits.is_none());
            let _ = writeln!(rows, "devices screen {} {} {} {}", l.screen, device.id, if live { "live" } else { "still" }, if self.keys == Keys::Screen { "keys" } else { "-" });
            let _ = writeln!(rows, "devices stage {}", l.stage);
            if let Some((why, _, _)) = self.absent(device) {
                let _ = writeln!(rows, "devices absent {} {why}", l.screen);
            }
            if let Some((act, r)) = &l.link {
                let words = if let Act::User(id) = act { bar.name(*id).into_owned() } else { "film".into() };
                let _ = writeln!(rows, "devices link {r} {words}");
            }
            if let Some((_, r)) = &l.main {
                let _ = writeln!(rows, "devices main {r}");
            }
            for (at, r) in l.fold.iter().flat_map(|(_, each)| each.iter().enumerate()) {
                let _ = writeln!(rows, "devices fold {r} {}", FOLDS[at].1);
            }
            for (_, r, _, name) in &l.buttons {
                let _ = writeln!(rows, "devices button {r} {name}");
            }
            if let (Some(slip), Some(at)) = (&self.slip, &l.slip) {
                slip.describe(at, rows);
            }
        } else {
            self.describe_page(panel, scale, rows);
        }
    }
}

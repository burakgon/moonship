//! The bar at the bottom of the window: one quiet line, as wide as the
//! window, on its own ground under a rule, that says how the computer in
//! front is and has no navigation in it (0.30). At its start the word
//! Usage, then what each plan of that computer has left, in words; at its
//! end how many of its agents can be updated, how many development
//! servers it runs, and that it is kept awake. A piece with nothing to say
//! is not there.
use super::{
    card::Paint,
    glyphs::Style,
    icons::Icon,
    new_tab::{self, Profile, Told, Tone},
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::visible,
    theme::Theme,
};
use crate::agents::Agent;
use std::time::{Duration, Instant};

/// Its height, in points.
pub const HEIGHT: f64 = 30.;
/// The height of a piece in it.
const SQUARE: f64 = 26.;
/// The air before the first chip, after the Sidebar's edge or the
/// buttons, and after the last one at the window's edge.
const AIR: f64 = 12.;
/// Between one chip's words and the next's.
const GAP: f64 = 14.;
/// Round a chip's words, where the pointer lights it: half the gap, so
/// that the next one is lit as soon as this one is not.
const PAD: f64 = 7.;
/// An agent's tile, and the air after it; the ring, and the air after the
/// name and the ring.
const MARK: f64 = 16.;
const AFTER_MARK: f64 = 8.;
const RING: f64 = 14.;
const AFTER_RING: f64 = 6.;

/// What the bar says before the account where no agent is in front, and
/// at its end while the computer is kept awake.
const NEW_WORK: &str = "New work starts with";
const AWAKE: &str = "Kept awake";
/// The air of the dot between two pieces at its end, and a limit's clock.
const DOT: f64 = 14.;
const CLOCK: f64 = 11.;

/// How long what the window asked will do when it becomes the key window
/// again, and how often it asks while it keeps up (`Viewer::keeps_up`).
pub const FRESH: Duration = Duration::from_secs(5 * 60);
pub const EVERY: Duration = Duration::from_secs(10 * 60);
/// How often the window looks for the servers of the computer in front
/// while it keeps up.
pub const LOOK: Duration = Duration::from_secs(30);
/// How often it asks a computer that is not in front for the versions of its
/// agents: they are kept that long there.
pub const HOURLY: Duration = Duration::from_secs(60 * 60);

/// What a profile of the computer in front has left, as a chip says it.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub id: String,
    pub agent: Agent,
    /// How a person calls it, and the name it was given: none for the agent
    /// as it is installed.
    pub title: String,
    pub name: String,
    /// Who is signed in there, by the address, where its agent told it; and
    /// whether its computer has another account of the same agent (0.55).
    pub who: String,
    several: bool,
    /// What is left of the window its row on the start card shows, in whole
    /// percent, and its tone there.
    pub left: f32,
    pub tone: Tone,
    told: Told,
}

impl Plan {
    /// How the chip calls it: its own name, or its agent's where it has
    /// none, so that every chip says whose it is.
    pub fn called(&self) -> &str {
        if self.name.is_empty() { self.agent.title() } else { &self.name }
    }

    /// Whose it is, as the bar says it after the agent: its own name; of
    /// several accounts one without a name by who is signed in there.
    fn whose(&self) -> &str {
        if self.name.is_empty() && self.several { &self.who } else { &self.name }
    }
}

/// The profiles each first of a reading, in their order: one that shares
/// the reading of a profile before it, as its computer tells, has none of
/// its own. Of a computer of before 0.27 each is its own.
pub fn readings(profiles: &[Profile]) -> impl Iterator<Item = &Profile> {
    profiles.iter().filter(|profile| profile.usage_of.is_empty() || profile.usage_of == profile.id || !profiles.iter().any(|first| first.id == profile.usage_of))
}

/// The chips of a computer's profiles, in their order: one for each
/// reading that has a window to show, named by the profile it is first
/// of. One that is signed out, or whose reading is a problem, has none.
pub fn plans(profiles: &[Profile], reading: impl Fn(&str) -> Option<Told>, who: impl Fn(&Profile) -> String) -> Vec<Plan> {
    readings(profiles)
        .filter_map(|profile| {
            let told = reading(&profile.id)?;
            let (left, tone) = new_tab::left_of(new_tab::shown_window(&told)?);
            Some(Plan { id: profile.id.clone(), agent: profile.agent, title: profile.title.clone(), name: profile.name.clone(), who: who(profile), several: profile.is_one_of_several(profiles), left, tone, told })
        })
        .collect()
}

/// The cup at the bar's end, as the computer in front is kept awake
/// (0.31): held now, lit with its words; allowed but not needed now, dim;
/// never, dim and struck through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cup {
    Held,
    Allowed,
    Never,
}

/// What the bar shows, as the window last told it, and where.
#[derive(Debug, Clone, PartialEq)]
pub struct Foot {
    /// Whether the window has it, as the settings say.
    pub on: bool,
    /// The computer in front, and what its plans have left.
    computer: String,
    plans: Vec<Plan>,
    /// The account the session in the tab in front spends, by its plan's
    /// id, and whether that is the account new work starts with, as no
    /// agent is in front (0.31).
    front: Option<(String, bool)>,
    /// Whether what is said is what was used rather than what is left, as
    /// the card's Left / Used says.
    pub used: bool,
    /// What can be updated on the connected computers, each program as the
    /// tip says it: `Codex 0.178.0 → 0.179.0`.
    updates: Vec<Offered>,
    /// How those that go on stand, in the updates' place while any does.
    going: Option<Goes>,
    /// Its development servers, each its tool and port, as last looked.
    servers: Vec<(&'static str, u16)>,
    /// How the computer in front is kept awake, and whether it is this
    /// computer: the cup at the bar's end (0.31: always there).
    awake: Option<(Cup, bool)>,
    laid: Laid,
}

impl Default for Foot {
    fn default() -> Self {
        Foot { on: true, computer: String::new(), plans: Vec::new(), front: None, used: false, updates: Vec::new(), going: None, servers: Vec::new(), awake: None, laid: Laid::default() }
    }
}

/// How much of a limit the bar has room for: all of it, without when it
/// resets, or the ring and the percent alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Room {
    #[default]
    All,
    NoReset,
    Bare,
}

/// What of the bar shows, where there is not room for all of it.
#[derive(Debug, Clone, Copy)]
struct Shows {
    room: Room,
    /// The account's own name, and its agent's beside the tile.
    named: bool,
    agent: bool,
    /// "New work starts with", and "Kept awake" beside the cup.
    new_work: bool,
    awake: bool,
    updates: bool,
    servers: bool,
}

/// What goes while the rest has no room, what matters least first: when each
/// limit resets, the limits' names and the account's own; the words whose
/// matter the lit cup and the tip say too; the updates, the servers; and the
/// agent's name, which its tile says. The limits themselves go last, from
/// the end.
const GOES: [fn(&mut Shows); 8] = [
    |shows| shows.room = Room::NoReset,
    |shows| shows.room = Room::Bare,
    |shows| shows.named = false,
    |shows| shows.awake = false,
    |shows| shows.new_work = false,
    |shows| shows.updates = false,
    |shows| shows.servers = false,
    |shows| shows.agent = false,
];

/// Where its pieces are, in pixels.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Laid {
    pub bar: Rect,
    /// "New work starts with", where no agent is in front.
    pub new_work: Option<Rect>,
    /// The account: its agent's tile, the agent's name and its own, each
    /// where there is room for it.
    pub account: Option<Rect>,
    pub agent: bool,
    pub named: bool,
    /// Each limit of its plan, by its place among the windows, and how
    /// much of it shows.
    pub limits: Vec<(usize, Rect)>,
    pub room: Room,
    /// The account that can work, where the one in front is used up.
    pub can_work: Option<(Rect, usize)>,
    /// The minute it was laid out at: the times it says change with it.
    pub minute: u64,
    /// A banked reset of the account in front in its last day (0.31).
    pub reset_ends: Option<Rect>,
    /// At its end: how many updates, how many servers, and kept awake, in
    /// words where there is room for them.
    pub updates: Option<Rect>,
    pub servers: Option<Rect>,
    pub awake: Option<Rect>,
    pub awake_said: bool,
}

/// A piece of the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece {
    /// The account in front, or one of its limits: the card opens at it.
    Plan(usize),
    /// The account that can work, where the one in front is used up.
    CanWork(usize),
    Updates,
    Servers,
    Awake,
    /// The red mark of a banked reset in its last day.
    ResetEnds,
}

/// How long until `at`, short, as AI Usage says it: "6d 1h", "2h 9m",
/// "40m", "5d".
pub fn until(at: u64, now: u64) -> String {
    let left = at.saturating_sub(now);
    let (days, hours, minutes) = (left / 86_400, left % 86_400 / 3600, left % 3600 / 60);
    match (days, hours, minutes) {
        (0, 0, minutes) => format!("{}m", minutes.max(1)),
        (0, hours, 0) => format!("{hours}h"),
        (0, hours, minutes) => format!("{hours}h {minutes}m"),
        (days, 0, _) => format!("{days}d"),
        (days, hours, _) => format!("{days}d {hours}h"),
    }
}

/// When `at` is, whole: "Fri 26 Dec 22:00", by this computer's clock.
pub fn full_when(at: u64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"]; // 1970-01-01 was a Thursday.
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let local = at as i64 + crate::sys::utc_offset(at);
    let day = local.div_euclid(86_400);
    let minutes = local.rem_euclid(86_400) / 60;
    let (_, month, date) = crate::crash::civil(day.max(0) as u64);
    format!("{} {date} {} {:02}:{:02}", DAYS[day.rem_euclid(7) as usize], MONTHS[(month as usize).clamp(1, 12) - 1], minutes / 60, minutes % 60)
}

/// The day `at` is on, as a sentence says it: "24 January", by this
/// computer's clock.
pub fn day_of(at: u64) -> String {
    let local = at as i64 + crate::sys::utc_offset(at);
    let (_, month, date) = crate::crash::civil(local.div_euclid(86_400).max(0) as u64);
    format!("{date} {}", crate::tasks::schedule::MONTHS[(month as usize).clamp(1, 12) - 1])
}

/// The same where there is little room: "24 Jan".
pub fn short_day_of(at: u64) -> String {
    let day = day_of(at);
    let end = day.find(' ').map_or(day.len(), |space| (space + 4).min(day.len()));
    day[..end].to_owned()
}

impl Plan {
    /// The windows of its plan, in its plan's order; none where it told
    /// none.
    pub fn windows(&self) -> &[crate::usage::Window] {
        match &self.told {
            Told::Left(usage, _) => &usage.windows,
            Told::Problem(_) => &[],
        }
    }

    /// The plan's name as its agent calls it: "Max", "Pro".
    pub fn plan_name(&self) -> &str {
        match &self.told {
            Told::Left(usage, _) => &usage.plan,
            Told::Problem(_) => "",
        }
    }

    /// When its next banked reset ends, where that is within a day of
    /// `now`.
    pub fn reset_ends(&self, now: u64) -> Option<u64> {
        match &self.told {
            Told::Left(usage, _) => crate::app::agents::usage::last_day(usage, now),
            Told::Problem(_) => None,
        }
    }

    /// The window that holds it back, used up: its plan's shown one where
    /// nothing is left of it.
    pub fn used_up(&self) -> Option<&crate::usage::Window> {
        new_tab::shown_window(&self.told).filter(|window| window.used >= 100.0)
    }
}

/// The sentence of a banked reset in its last day: "Codex: a banked reset
/// ends today, in 18h. Use it or it is gone.", or "ends tomorrow at 09:20"
/// where that is the truth, by this computer's clock.
pub fn reset_ends_words(account: &str, ends: u64, now: u64) -> String {
    let day = |at: u64| (at as i64 + crate::sys::utc_offset(at)).div_euclid(86_400);
    let when = if day(ends) == day(now) {
        format!("today, in {}", until(ends, now))
    } else {
        let local = (ends as i64 + crate::sys::utc_offset(ends)).rem_euclid(86_400) / 60;
        format!("tomorrow at {:02}:{:02}", local / 60, local % 60)
    };
    format!("{account}: a banked reset ends {when}. Use it or it is gone.")
}

/// What a limit says in the bar: its percent, of what is left or of what
/// was used.
fn percent(window: &crate::usage::Window, used: bool) -> String {
    if used { format!("{}%", window.used.ceil().min(100.0)) } else { format!("{}%", (100.0 - window.used).floor().max(0.0)) }
}

/// A limit under a tenth left: the one thing in amber.
fn low(window: &crate::usage::Window) -> bool {
    window.used < 100.0 && 100.0 - window.used < 10.0
}

impl Foot {
    /// The account the session in front spends: its plan's id, and whether
    /// it is the one new work starts with. Whether that changes the bar.
    pub fn tell_front(&mut self, front: Option<(String, bool)>) -> bool {
        std::mem::replace(&mut self.front, front.clone()) != front
    }

    /// Who is signed in where `profile` of the computer in front runs, by the
    /// address, as its plan or the one it shares told it; nothing where that
    /// is not known.
    pub fn who(&self, profile: &Profile) -> &str {
        self.plans.iter().find(|plan| plan.id == profile.id || plan.id == profile.usage_of).map_or("", |plan| &plan.who)
    }

    /// The plan of the account in front, by its place among the plans.
    pub fn front_plan(&self) -> Option<usize> {
        let (id, _) = self.front.as_ref()?;
        self.plans.iter().position(|plan| &plan.id == id)
    }

    /// Another account of the same agent that can work, where the one in
    /// front is used up: the one with most left.
    fn can_work(&self, front: usize) -> Option<usize> {
        let plan = self.plans.get(front)?;
        plan.used_up()?;
        self.plans
            .iter()
            .enumerate()
            .filter(|(at, other)| *at != front && other.agent == plan.agent && other.used_up().is_none() && !other.windows().is_empty())
            .max_by(|(_, a), (_, b)| a.left.total_cmp(&b.left))
            .map(|(at, _)| at)
    }

    /// What the plans of the computer in front have left now: whether that
    /// changes what it shows.
    pub fn tell(&mut self, computer: &str, plans: Vec<Plan>) -> bool {
        if self.computer == computer && self.plans == plans {
            return false;
        }
        if self.computer != computer {
            self.servers.clear();
        }
        self.computer = computer.to_owned();
        self.plans = plans;
        true
    }

    /// The servers of the computer in front, and how it is kept awake, and
    /// whether it is this one: whether that changes what it shows.
    pub fn tell_end(&mut self, servers: Option<Vec<(&'static str, u16)>>, awake: Option<(Cup, bool)>) -> bool {
        let servers = servers.unwrap_or_else(|| self.servers.clone());
        if self.servers == servers && self.awake == awake {
            return false;
        }
        (self.servers, self.awake) = (servers, awake);
        true
    }

    /// What the button at the head of the Agents page would bring, on every
    /// connected computer: whether that changes what it shows.
    pub fn tell_updates(&mut self, updates: Vec<Offered>) -> bool {
        if self.updates == updates {
            return false;
        }
        self.updates = updates;
        true
    }

    /// How the updates that go on stand, while any does: whether that
    /// changes what it shows. Those that go on only where nothing is heard
    /// of them leave its place to what can be updated.
    pub fn tell_going(&mut self, going: Option<Goes>) -> bool {
        let going = going.filter(|going| !going.away || self.updates.is_empty());
        std::mem::replace(&mut self.going, going) != self.going
    }

    /// What its end says of the updates: `2 agents to update`, and of those
    /// that go on, `Updating 2 of 5…`.
    fn updates_word(&self) -> String {
        if let Some(going) = &self.going {
            return going.word.clone();
        }
        match self.to_update() {
            1 => "1 agent to update".into(),
            n => format!("{n} agents to update"),
        }
    }

    fn to_update(&self) -> usize {
        self.updates.iter().map(|offered| offered.agents.len()).sum()
    }

    /// What each update would change, the first three of a computer: `Codex
    /// 0.178.0 → 0.179.0, Pi 1.9.0 → 1.10.0`; a line for each computer.
    fn updates_tip(&self) -> String {
        if let Some(going) = &self.going {
            return going.tip.clone();
        }
        let line = |offered: &Offered| {
            let mut said: Vec<&str> = offered.agents.iter().take(3).map(String::as_str).collect();
            if offered.agents.len() > 3 {
                said.push("…");
            }
            let said = said.join(", ");
            if offered.on.is_empty() { said } else { format!("{}: {said}", offered.on) }
        };
        self.updates.iter().map(line).collect::<Vec<_>>().join("\n")
    }

    /// What its end says of the servers: `3 servers`.
    fn servers_word(&self) -> String {
        match self.servers.len() {
            1 => "1 server".into(),
            n => format!("{n} servers"),
        }
    }

    /// Whether the cup stands for this computer.
    pub fn awake_here(&self) -> bool {
        self.awake.is_some_and(|(_, here)| here)
    }

    /// How the computer in front is kept awake, as the cup says.
    pub fn cup_state(&self) -> Option<Cup> {
        self.awake.map(|(cup, _)| cup)
    }

    /// How wide the cup is, with its words where they are `said`.
    fn cup_wide(said: bool, scale: f64) -> i32 {
        let px = |n: f64| (n * scale).round() as i32;
        if said { (Style::Note.wide(AWAKE) * scale).ceil() as i32 + px(6. + 14.) } else { px(14.) }
    }

    /// What the cup's tip says, in one line.
    fn cup_tip(&self) -> String {
        let whose = if self.awake_here() { if cfg!(target_os = "linux") { "This computer".to_owned() } else { "This Mac".to_owned() } } else { self.computer.clone() };
        match self.cup_state() {
            Some(Cup::Held) => format!("{whose} is kept awake now"),
            Some(Cup::Never) => format!("{whose} is never kept awake"),
            _ => format!("{whose} is kept awake when it is needed, not now"),
        }
    }

    /// What the account in front is called in the bar: its agent, and whose
    /// it is.
    fn account_words(plan: &Plan) -> (&'static str, &str) {
        (plan.agent.title(), plan.whose())
    }

    /// How wide a limit is, as much of it as `room` lets show.
    fn limit_wide(&self, window: &crate::usage::Window, room: Room, now: u64, scale: f64) -> i32 {
        let px = |n: f64| (n * scale).round() as i32;
        let note = |text: &str| (Style::Note.wide(text) * scale).ceil() as i32;
        let figure = |text: &str| (Style::Figure.wide(text) * scale).ceil() as i32;
        let mut wide = px(RING + AFTER_RING);
        if room < Room::Bare {
            wide += note(&new_tab::window_name(window)) + px(6.);
        }
        wide += if window.used >= 100.0 { note("used up") } else { figure(&percent(window, self.used)) };
        if room == Room::All && let Some(at) = window.resets {
            wide += px(8. + CLOCK + 3.) + note(&until(at, now));
        }
        wide
    }

    /// Lays it out along the bottom of a window `size` pixels, `scale` to a
    /// point: the account in front at its start, each of its limits, and at
    /// its end the updates, the servers and kept awake (0.31). What there is
    /// no room for goes as `GOES` says, and nothing stands over another.
    pub fn lay_out(&mut self, size: (usize, usize), scale: f64, _side: Option<i32>) {
        let px = |n: f64| (n * scale).round() as i32;
        let (width, height) = (size.0 as i32, size.1 as i32);
        let bar = Rect { x: 0, y: (height - px(HEIGHT)).max(0), width, height: px(HEIGHT).min(height) };
        let now = crate::core::seconds();
        let mut shows = Shows { room: Room::All, named: true, agent: true, new_work: true, awake: true, updates: true, servers: true };
        let mut goes = GOES.iter();
        self.laid = loop {
            let mut laid = Laid { bar, minute: now / 60, ..Laid::default() };
            let whole = self.lay_out_end(shows, scale, &mut laid) & self.lay_out_account(shows, now, scale, &mut laid);
            match goes.next() {
                Some(goes) if !whole => goes(&mut shows),
                _ => break laid,
            }
        };
    }

    /// Where a piece of the bar stands from top to bottom, in pixels.
    fn row(bar: Rect, scale: f64) -> Rect {
        let square = (SQUARE * scale).round() as i32;
        Rect { y: bar.y + (bar.height - square) / 2, height: square, ..bar }
    }

    /// Puts what stands at the bar's end, from the window's edge back: kept
    /// awake, the servers, then the updates, a dot between two. Whether there
    /// was room for each that `shows`.
    fn lay_out_end(&self, shows: Shows, scale: f64, laid: &mut Laid) -> bool {
        let px = |n: f64| (n * scale).round() as i32;
        let row = Self::row(laid.bar, scale);
        let start = px(AIR);
        let mut end = laid.bar.width - px(AIR);
        let mut whole = true;
        // Its words, or the cup, `wide` pixels, up to `to`.
        let mut piece = |wide: i32, to: i32| {
            let r = Rect { x: to - wide - px(PAD), width: wide + px(2. * PAD), ..row };
            let fits = r.x + px(PAD) >= start;
            whole &= fits;
            fits.then_some(r)
        };
        let words = |text: &str| (Style::Note.wide(text) * scale).ceil() as i32;
        if self.awake.is_some() {
            laid.awake_said = shows.awake && self.cup_state() == Some(Cup::Held);
            // Its ground ends where the window's air begins.
            laid.awake = piece(Self::cup_wide(laid.awake_said, scale), end - px(PAD));
            end = laid.awake.map_or(end, |r| r.x + px(PAD) - px(DOT));
        }
        if shows.servers && !self.servers.is_empty() {
            laid.servers = piece(words(&self.servers_word()), end);
            end = laid.servers.map_or(end, |r| r.x + px(PAD) - px(DOT));
        }
        if shows.updates && (!self.updates.is_empty() || self.going.is_some()) {
            laid.updates = piece(words(&self.updates_word()), end);
        }
        whole
    }

    /// Puts the account in front at the bar's start, its limits after it,
    /// then the account that can work and a banked reset in its last day, all
    /// before what stands at the end already. Whether there was room for each.
    fn lay_out_account(&self, shows: Shows, now: u64, scale: f64, laid: &mut Laid) -> bool {
        let Some(front) = self.front_plan() else { return true };
        let px = |n: f64| (n * scale).round() as i32;
        let row = Self::row(laid.bar, scale);
        let words = |text: &str| (Style::Note.wide(text) * scale).ceil() as i32;
        let end = [laid.updates, laid.servers, laid.awake].into_iter().flatten().map(|r| r.x + px(PAD) - px(GAP)).min().unwrap_or(laid.bar.width - px(AIR));
        let plan = &self.plans[front];
        let (agent, name) = Self::account_words(plan);
        (laid.room, laid.agent, laid.named) = (shows.room, shows.agent, shows.named);
        let mut x = px(AIR);
        if shows.new_work && self.front.as_ref().is_some_and(|(_, new)| *new) {
            laid.new_work = Some(Rect { x, width: words(NEW_WORK), ..row });
            x += words(NEW_WORK) + px(8.);
        }
        let mut wide = px(MARK);
        if shows.agent {
            wide += px(AFTER_MARK) + words(agent);
        }
        if shows.named && !name.is_empty() {
            wide += px(6.) + words(name);
        }
        // Each piece ends before what stands at the bar's end: `wide` pixels,
        // or cut to the room there is where that is at `least` so much.
        let mut whole = true;
        let mut piece = |x: &mut i32, wide: i32, least: i32| {
            let room = wide.min(end - *x);
            whole &= room == wide;
            (room >= least).then(|| {
                let r = Rect { x: *x - px(PAD), width: room + px(2. * PAD), ..row };
                *x += room + px(GAP);
                r
            })
        };
        laid.account = piece(&mut x, wide, wide);
        if laid.account.is_none() {
            laid.new_work = None;
            return false;
        }
        let shown: Vec<usize> = match plan.used_up() {
            // Used up: the limit that holds it back alone.
            Some(binding) => plan.windows().iter().position(|window| window == binding).into_iter().collect(),
            None => (0..plan.windows().len()).collect(),
        };
        for at in shown {
            let wide = self.limit_wide(&plan.windows()[at], shows.room, now, scale);
            let Some(r) = piece(&mut x, wide, wide) else { break };
            laid.limits.push((at, r));
        }
        if let Some(at) = self.can_work(front) {
            laid.can_work = piece(&mut x, words(&format!("{} can work", self.plans[at].called())), px(56.)).map(|r| (r, at));
        }
        // A banked reset in its last day: after its limits, in red.
        if let Some(ends) = plan.reset_ends(now) {
            let wide = px(CLOCK + 3.) + words(&until(ends, now));
            laid.reset_ends = piece(&mut x, wide, wide);
        }
        whole
    }

    /// Whether the times it says have moved on since it was laid out:
    /// "2d" is "1d 23h" a minute later, and wider.
    pub fn stale(&self) -> bool {
        self.front.is_some() && self.laid.minute != crate::core::seconds() / 60
    }

    #[cfg(test)]
    pub fn laid(&self) -> &Laid {
        &self.laid
    }

    /// Where kept awake is, for its menu to go under.
    pub fn cup(&self) -> Option<Rect> {
        self.laid.awake.filter(|_| self.on)
    }

    /// The piece at a pixel of the window.
    pub fn at(&self, x: f64, y: f64) -> Option<Piece> {
        let laid = &self.laid;
        if !self.on || !laid.bar.contains(x, y) {
            return None;
        }
        if self.plan_button().is_some_and(|r| r.contains(x, y))
            && let Some(front) = self.front_plan()
        {
            return Some(Piece::Plan(front));
        }
        if let Some((r, at)) = laid.can_work
            && r.contains(x, y)
        {
            return Some(Piece::CanWork(at));
        }
        if laid.reset_ends.is_some_and(|r| r.contains(x, y)) {
            return Some(Piece::ResetEnds);
        }
        [(laid.updates, Piece::Updates), (laid.servers, Piece::Servers), (laid.awake, Piece::Awake)].into_iter().find_map(|(r, piece)| r.filter(|r| r.contains(x, y)).map(|_| piece))
    }

    /// What is told of a piece under the pointer: of the account, its
    /// plan and each limit with what is left and the day and hour it
    /// resets.
    pub fn tip(&self, piece: Piece) -> Option<String> {
        match piece {
            Piece::Plan(at) => {
                let plan = self.plans.get(at)?;
                let mut head = [plan.agent.title(), &plan.name, plan.plan_name()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ");
                // What the bar had no room to say.
                if self.laid.new_work.is_none() && self.front.as_ref().is_some_and(|(_, new)| *new) {
                    head = format!("{NEW_WORK} {head}");
                }
                let limits = plan
                    .windows()
                    .iter()
                    .map(|window| {
                        let left = if window.used >= 100.0 { "used up".to_owned() } else if self.used { format!("{} used", percent(window, true)) } else { format!("{} left", percent(window, false)) };
                        let resets = window.resets.map(|at| format!(" · resets {}", full_when(at))).unwrap_or_default();
                        format!("{} {left}{resets}", new_tab::window_name(window))
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                // Whose it is, whatever it is called.
                let who = if plan.who.is_empty() { String::new() } else { format!("{}\n", visible(&plan.who)) };
                Some(format!("{head}\n{who}{limits}\nPress for every account"))
            }
            Piece::CanWork(at) => Some(format!("Ask whether to go on with {}", self.plans.get(at)?.title)),
            Piece::ResetEnds => {
                let plan = self.plans.get(self.front_plan()?)?;
                let now = crate::core::seconds();
                Some(reset_ends_words(&plan.title, plan.reset_ends(now)?, now))
            }
            Piece::Updates => Some(self.updates_tip()),
            Piece::Servers => Some(self.servers.iter().map(|(tool, port)| format!("{tool} on {port}")).collect::<Vec<_>>().join(", ")),
            Piece::Awake => Some(self.cup_tip()),
        }
    }

    /// Draws it on a ground of its own under a rule, so that nothing of
    /// the window shows in it. `over` is the piece under the pointer.
    pub fn marks(&self, over: Option<Piece>, theme: &Theme, marks: &mut Vec<Mark<'_>>, scale: f64) {
        if !self.on {
            return;
        }
        let c = &theme.chrome;
        let laid = &self.laid;
        let mut p = Paint { marks, scale };
        let [r, g, b] = c.window;
        // The window's own colour, painted: nothing shows through it, and
        // the rule over it parts it from what is above.
        p.marks.push(super::card::filled(laid.bar, 0., scale, [r, g, b, 255]));
        p.marks.push(super::card::filled(Rect { height: p.px(1.).max(1), ..laid.bar }, 0., scale, c.edge));
        let note = |text: &str| (Style::Note.wide(text) * scale).ceil() as i32;
        if let (Some(front), Some(account)) = (self.front_plan(), laid.account) {
            let plan = &self.plans[front];
            // The account and its limits are one button, with one ground
            // under all of them while the pointer is on any.
            if over == Some(Piece::Plan(front))
                && let Some(r) = self.plan_button()
            {
                p.fill(r, 8., c.hover);
            }
            if let Some(r) = laid.new_work {
                p.text(r, NEW_WORK, Style::Note, Align::Start, c.tertiary);
            }
            let mut x = account.x + p.px(PAD);
            let tile = Rect { x, y: account.y + (account.height - p.px(MARK)) / 2, width: p.px(MARK), height: p.px(MARK) };
            super::marks::tile(&mut p, tile, Some(plan.agent), theme);
            x += p.px(MARK + AFTER_MARK);
            let (agent, name) = Self::account_words(plan);
            if laid.agent {
                p.text(Rect { x, width: note(agent) + 1, ..account }, agent, Style::Note, Align::Start, c.label);
                x += note(agent);
            }
            if laid.named && !name.is_empty() {
                x += p.px(6.);
                p.text(Rect { x, width: note(name) + 1, ..account }, name, Style::Note, Align::Start, c.tertiary);
            }
            let now = crate::core::seconds();
            for &(at, r) in &laid.limits {
                let Some(window) = plan.windows().get(at) else { continue };
                let mut x = r.x + p.px(PAD);
                let ring = Rect { x, y: r.y + (r.height - p.px(RING)) / 2, width: p.px(RING), height: p.px(RING) };
                let left = (100.0 - window.used).max(0.0) / 100.0;
                let tone = if low(window) { Tone::Warning } else { Tone::Plain };
                super::marks::ring(&mut p, ring, left, tone, theme);
                x += p.px(RING + AFTER_RING);
                if laid.room < Room::Bare {
                    let name = new_tab::window_name(window);
                    p.text(Rect { x, width: note(&name) + 1, ..r }, &name, Style::Note, Align::Start, c.secondary);
                    x += note(&name) + p.px(6.);
                }
                let (words, style) = if window.used >= 100.0 { ("used up".to_owned(), Style::Note) } else { (percent(window, self.used), Style::Figure) };
                let ink = if low(window) { new_tab::ink(Tone::Warning, theme) } else if window.used >= 100.0 { c.secondary } else { c.label };
                let words_wide = (style.wide(&words) * scale).ceil() as i32;
                p.text(Rect { x, width: words_wide + 1, ..r }, &words, style, Align::Start, ink);
                x += words_wide;
                if laid.room == Room::All && let Some(at) = window.resets {
                    x += p.px(8.);
                    let clock = Rect { x, y: r.y + (r.height - p.px(CLOCK)) / 2, width: p.px(CLOCK), height: p.px(CLOCK) };
                    p.sized(clock, Icon::Clock, CLOCK, c.tertiary);
                    x += p.px(CLOCK + 3.);
                    let time = until(at, now);
                    p.text(Rect { x, width: note(&time) + 1, ..r }, &time, Style::Note, Align::Start, c.tertiary);
                }
            }
            if let Some(r) = laid.reset_ends
                && let Some(ends) = plan.reset_ends(now)
            {
                let red = new_tab::ink(Tone::Error, theme);
                let x = r.x + p.px(PAD);
                p.sized(Rect { x, y: r.y + (r.height - p.px(CLOCK)) / 2, width: p.px(CLOCK), height: p.px(CLOCK) }, Icon::Refresh, CLOCK, red);
                let words = until(ends, now);
                p.text(Rect { x: x + p.px(CLOCK + 3.), width: note(&words) + 1, ..r }, &words, Style::Note, Align::Start, red);
            }
            if let Some((r, at)) = laid.can_work {
                let lit = over == Some(Piece::CanWork(at));
                if lit {
                    p.fill(r, 8., c.hover);
                }
                let words = format!("{} can work", self.plans[at].called());
                p.text(Rect { x: r.x + p.px(PAD), width: r.width - p.px(2. * PAD), ..r }, &words, Style::Note, Align::Start, if lit { c.label } else { c.secondary });
            }
        }
        let quiet = |piece: Piece| if over == Some(piece) { c.label } else { c.tertiary };
        let ends: Vec<(Rect, Piece, String)> = [(laid.updates, Piece::Updates, self.updates_word()), (laid.servers, Piece::Servers, self.servers_word()), (laid.awake, Piece::Awake, String::new())]
            .into_iter()
            .filter_map(|(r, piece, words)| Some((r?, piece, words)))
            .collect();
        for (at, (r, piece, words)) in ends.iter().enumerate() {
            if over == Some(*piece) {
                p.fill(*r, 8., c.hover);
            }
            if *piece == Piece::Awake {
                // The cup: lit with its words while it holds; else dim, and
                // struck through where it never does.
                let state = self.cup_state().unwrap_or(Cup::Allowed);
                let lit = over == Some(Piece::Awake);
                let ink = match state {
                    Cup::Held => c.label,
                    _ if lit => c.secondary,
                    _ => c.tertiary,
                };
                let icon = Rect { x: r.x + r.width - p.px(PAD) - p.px(14.), width: p.px(14.), ..*r };
                if laid.awake_said {
                    p.text(Rect { x: r.x + p.px(PAD), width: icon.x - r.x - p.px(PAD + 6.), ..*r }, AWAKE, Style::Note, Align::End, ink);
                }
                p.sized(icon, if state == Cup::Never { Icon::CupNever } else { Icon::Cup }, 14., ink);
            } else {
                // An updater that asks something waits for the person.
                let asks = *piece == Piece::Updates && self.going.as_ref().is_some_and(|going| going.asks);
                p.text(*r, words, Style::Note, Align::Center, if asks { theme.status_label("blocked") } else { quiet(*piece) });
            }
            // A dot between two.
            if at + 1 < ends.len() {
                let dot = Rect { x: r.x + r.width - p.px(PAD), width: p.px(DOT) + 2 * p.px(PAD) - r.width.min(0), ..*r };
                p.text(Rect { width: p.px(DOT), ..dot }, "·", Style::Note, Align::Center, c.tertiary);
            }
        }
    }

    /// The account in front and its limits, as the one button they are:
    /// from the account to the end of its last limit.
    fn plan_button(&self) -> Option<Rect> {
        let account = self.laid.account?;
        let end = self.laid.limits.iter().map(|(_, r)| r.x + r.width).fold(account.x + account.width, i32::max);
        Some(Rect { width: end - account.x, ..account })
    }

    /// Where the account in front stands: what the card opens over.
    pub fn more_chip(&self) -> Option<Rect> {
        self.laid.account.filter(|_| self.on)
    }
    /// Where the plan at `at` stands: the account in front's.
    pub fn chip(&self, at: usize) -> Option<Rect> {
        self.laid.account.filter(|_| self.front_plan() == Some(at))
    }
    /// Every piece of the account, its limits too.
    pub fn chips(&self) -> Vec<Rect> {
        self.laid.account.into_iter().chain(self.laid.limits.iter().map(|(_, r)| *r)).collect()
    }
    /// The id of the profile of the plan at `at`.
    pub fn plan_id(&self, at: usize) -> Option<String> {
        self.plans.get(at).map(|plan| plan.id.clone())
    }
    /// The bar's top, in pixels.
    pub fn top(&self) -> i32 {
        self.laid.bar.y
    }

    /// Where it is and what it says, a line each, as the window's tests
    /// read it.
    pub fn describe(&self, out: &mut String) {
        use std::fmt::Write as _;
        if !self.on {
            return;
        }
        let laid = &self.laid;
        let _ = writeln!(out, "foot bar {}", laid.bar);
        if let (Some(front), Some(r)) = (self.front_plan(), laid.account) {
            let plan = &self.plans[front];
            let new_work = if laid.new_work.is_some() { " new-work" } else { "" };
            let whose = if plan.whose().is_empty() { plan.called() } else { plan.whose() };
            let _ = writeln!(out, "foot-account {}.{} {r}{new_work} {whose}", self.computer, plan.id);
            let room = match laid.room {
                Room::All => "all",
                Room::NoReset => "no-reset",
                Room::Bare => "bare",
            };
            let _ = writeln!(out, "foot-room {room}{}", if laid.named { " named" } else { "" });
            // The one button the account and its limits are.
            if let Some(r) = self.plan_button() {
                let _ = writeln!(out, "foot-plan {}.{} {r}", self.computer, plan.id);
            }
            let now = crate::core::seconds();
            for &(at, r) in &laid.limits {
                let Some(window) = plan.windows().get(at) else { continue };
                let said = if window.used >= 100.0 { "used up".to_owned() } else { percent(window, self.used) };
                let when = window.resets.filter(|_| laid.room == Room::All).map(|at| format!(" {}", until(at, now))).unwrap_or_default();
                let tone = if low(window) { "low" } else { "plain" };
                let _ = writeln!(out, "foot-limit {}.{}.{at} {r} {tone} {} {said}{when}", self.computer, plan.id, new_tab::window_name(window));
            }
            if let Some((r, at)) = laid.can_work {
                let _ = writeln!(out, "foot-can-work {}.{} {r} {} can work", self.computer, self.plans[at].id, self.plans[at].called());
            }
            if let (Some(r), Some(ends)) = (laid.reset_ends, plan.reset_ends(now)) {
                let _ = writeln!(out, "foot-reset-ends {}.{} {r} red {}", self.computer, plan.id, until(ends, now));
            }
        }
        if let Some(r) = laid.updates {
            let _ = match &self.going {
                Some(going) => writeln!(out, "foot-updates updates {r} going {} | {}", going.word, going.tip.replace('\n', " ⏎ ")),
                None => writeln!(out, "foot-updates updates {r} {} {}", self.to_update(), self.updates_tip().replace('\n', " ⏎ ")),
            };
        }
        if let Some(r) = laid.servers {
            let _ = writeln!(out, "foot-servers servers {r} {}", self.servers_word());
        }
        if let Some(r) = laid.awake {
            let state = match self.cup_state() {
                Some(Cup::Held) => "held",
                Some(Cup::Never) => "never",
                _ => "allowed",
            };
            let _ = writeln!(out, "foot-awake awake {r} {state} {}", if self.awake_here() { "here" } else { &self.computer });
        }
    }
}

/// When the window last asked what the plans of the computer in front have
/// left, and of which; and when it is woken next to ask again.
#[derive(Debug, Default)]
pub struct Asking {
    last: Option<(String, Vec<String>, Instant)>,
    woken: Option<Instant>,
}

impl Asking {
    /// Whether the window asks now what these profiles of `computer` have
    /// left: never while it does not keep up, nor of no profile. It
    /// asks as it becomes the key window where it last asked more than
    /// `FRESH` ago, when another computer is in front or it has other
    /// profiles, and every `EVERY` while it keeps up. A wake
    /// may come a little early.
    pub fn due(&self, keeps_up: bool, became_key: bool, computer: &str, ids: &[String], now: Instant) -> bool {
        if !keeps_up || ids.is_empty() {
            return false;
        }
        let Some((asked_of, asked, at)) = &self.last else { return true };
        if asked_of != computer || asked != ids {
            return true;
        }
        let since = now.saturating_duration_since(*at) + Duration::from_secs(1);
        since >= if became_key { FRESH } else { EVERY }
    }

    pub fn asked(&mut self, computer: &str, ids: &[String], now: Instant) {
        self.last = Some((computer.to_owned(), ids.to_vec(), now));
    }

    /// How long until the window is to be woken to ask again, while it
    /// keeps up and no wake for that is on its way.
    pub fn wake_in(&mut self, keeps_up: bool, now: Instant) -> Option<Duration> {
        let (.., at) = self.last.as_ref().filter(|_| keeps_up)?;
        if self.woken.is_some_and(|woken| woken > now) {
            return None;
        }
        let due = *at + EVERY;
        self.woken = Some(due);
        Some(due.saturating_duration_since(now))
    }
}

/// What can be updated on one computer: its name, where the bar is to say it,
/// and each agent with its versions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offered {
    pub on: String,
    pub agents: Vec<String>,
}

/// How the updates that go on stand, on every connected computer, as the bar
/// says it: its word, what each does, and whether one asks something.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Goes {
    pub word: String,
    pub tip: String,
    pub asks: bool,
    /// All that is left goes on where nothing is heard of it now.
    pub away: bool,
}

/// One of them, for the bar.
#[derive(Debug, Clone)]
pub struct Going<'a> {
    pub entry: &'a crate::updates::Entry,
    /// Its agent, with its computer where there are several.
    pub title: String,
    /// What the page says of it.
    pub says: String,
    /// Its computer is away: how it goes there is told once it is back.
    pub away: bool,
}

impl Goes {
    /// What the bar says of updates that began by themselves and are a
    /// person's now, as they ask something or did not go through: each as
    /// `studio: Codex` with what is said of it. A press leads to all of them.
    pub fn stuck(all: &[(String, String)]) -> Option<Goes> {
        let word = match all.len() {
            0 => return None,
            1 => "1 update needs you".to_owned(),
            n => format!("{n} updates need you"),
        };
        let tip = all.iter().take(3).map(|(what, says)| format!("{what}: {says}")).collect::<Vec<_>>().join("\n");
        Some(Goes { word, tip, asks: true, away: false })
    }

    pub fn of(all: &[Going<'_>]) -> Option<Goes> {
        use crate::updates::{Kind, State};
        let left: Vec<_> = all.iter().filter(|going| !going.entry.state.over()).collect();
        let first = left.first()?;
        let (total, over) = (all.len(), all.len() - left.len());
        let asks = left.iter().any(|going| !going.away && matches!(going.entry.state, State::Asks(_)));
        let (doing, what) = if all.iter().all(|going| going.entry.kind == Kind::Install) { ("Installing", "install") } else { ("Updating", "update") };
        let word = if asks {
            format!("An {what} asks something")
        } else if left.iter().all(|going| going.away || matches!(going.entry.state, State::Waits(_))) {
            if left.len() == 1 { format!("1 {what} waits") } else { format!("{} {what}s wait", left.len()) }
        } else if total == 1 {
            format!("{doing} {}…", first.entry.title)
        } else {
            format!("{doing} {} of {total}…", over + 1)
        };
        let tip = left.iter().take(3).map(|going| format!("{}: {}", going.title, going.says)).collect::<Vec<_>>().join("\n");
        Some(Goes { word, tip, asks, away: left.iter().all(|going| going.away) })
    }
}

/// What updates agents on one computer, as the window last saw it, and what
/// ended since: each counts as still updating until the versions there were
/// asked anew and have come, so that the bar never counts again what the
/// update just brought. They are asked only while the window keeps up.
#[derive(Debug, Default)]
pub struct Updates {
    running: Vec<String>,
    /// Each that ended, and since when what was asked for it is asked.
    ended: Vec<(String, Option<Instant>)>,
    /// The update Terminals this window opened there, by number: what
    /// they update, whether a list had them yet, and since when.
    followed: Vec<(u32, String, bool, Instant)>,
}

/// How long a Terminal opened for an update is waited for in the list
/// before it is taken to have ended unseen.
const FIND_WITHIN: Duration = Duration::from_secs(30);

impl Updates {
    /// Takes the names of what is updated there now: whether the versions
    /// there are to be asked anew, which is then taken to be done.
    /// `read_since` tells whether what was asked from then on has come.
    pub fn tell(&mut self, running: Vec<String>, keeps_up: bool, now: Instant, read_since: impl Fn(Instant) -> bool) -> bool {
        self.ended.retain(|&(_, since)| !since.is_some_and(&read_since));
        let ended: Vec<String> = self.running.iter().filter(|name| !running.contains(name)).cloned().collect();
        self.ended.extend(ended.into_iter().map(|name| (name, None)));
        self.running = running;
        let due = keeps_up && self.ended.iter().any(|(_, since)| since.is_none());
        if due {
            self.ended.iter_mut().filter(|(_, since)| since.is_none()).for_each(|(_, since)| *since = Some(now));
        }
        due
    }

    /// Follows the update Terminal `id` this window opened there for `name`,
    /// by its number: it counts as running until a list says it ended,
    /// however soon that was.
    pub fn follow(&mut self, id: u32, name: String, now: Instant) {
        self.followed.push((id, name, false, now));
    }

    /// What the Terminals followed there update, while they run.
    pub fn followed(&self) -> Vec<String> {
        self.followed.iter().map(|(_, name, ..)| name.clone()).collect()
    }

    /// What those followed there update that still run, as `ended` tells
    /// each by its number (none where the list has it not yet): one the list
    /// never had counts as running for `FIND_WITHIN`. One that ended is
    /// followed no more, and counts as one that ended also where the window
    /// never saw it run.
    pub fn following(&mut self, ended: impl Fn(u32) -> Option<bool>, now: Instant) -> Vec<String> {
        let (mut running, mut over) = (Vec::new(), Vec::new());
        self.followed.retain_mut(|(id, name, seen, since)| {
            let runs = match ended(*id) {
                Some(false) => {
                    *seen = true;
                    true
                }
                Some(true) => false,
                None => !*seen && now.saturating_duration_since(*since) < FIND_WITHIN,
            };
            if runs { running.push(name.clone()) } else { over.push(name.clone()) }
            runs
        });
        for name in over {
            if !self.running.contains(&name) && !running.contains(&name) && !self.ended.iter().any(|(known, _)| *known == name) {
                self.ended.push((name, None));
            }
        }
        running
    }

    /// The names it counts as updating.
    pub fn updating(&self) -> Vec<String> {
        self.running.iter().cloned().chain(self.ended.iter().map(|(name, _)| name.clone())).collect()
    }
}

/// When the window last looked for the servers of the computer in front:
/// as it becomes the key window, and every `LOOK` while it keeps up; never
/// while it does not.
#[derive(Debug, Default)]
pub struct Looking {
    last: Option<(String, Instant)>,
    woken: Option<Instant>,
}

impl Looking {
    pub fn due(&self, keeps_up: bool, became_key: bool, computer: &str, now: Instant) -> bool {
        if !keeps_up {
            return false;
        }
        let Some((looked_at, at)) = &self.last else { return true };
        let since = now.saturating_duration_since(*at) + Duration::from_secs(1);
        looked_at != computer || became_key || since >= LOOK
    }

    pub fn looked(&mut self, computer: &str, now: Instant) {
        self.last = Some((computer.to_owned(), now));
    }

    /// How long until the window is to be woken to look again, while it
    /// keeps up and no wake for that is on its way: never at once, where a
    /// look that was due did not start, as while its computer is away, or
    /// one still goes on.
    pub fn wake_in(&mut self, keeps_up: bool, now: Instant) -> Option<Duration> {
        let (_, at) = self.last.as_ref().filter(|_| keeps_up)?;
        if self.woken.is_some_and(|woken| woken > now) {
            return None;
        }
        let due = if *at + LOOK > now { *at + LOOK } else { now + LOOK };
        self.woken = Some(due);
        Some(due.saturating_duration_since(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::{Kind, Usage, Window};

    fn profile(id: &str, agent: Agent, name: &str) -> Profile {
        let title = if name.is_empty() { agent.title().to_owned() } else { format!("{} · {name}", agent.title()) };
        Profile { id: id.into(), agent, title, name: name.into(), arguments: String::new(), home: String::new(), model: String::new(), effort: String::new(), environment: vec![], program: String::new(), sign_in: String::new(), usage_of: String::new(), ..Profile::default() }
    }

    /// What can be updated on the computer in front alone.
    fn here(agents: &[&str]) -> Vec<Offered> {
        let agents: Vec<String> = agents.iter().map(|agent| (*agent).to_owned()).collect();
        if agents.is_empty() { Vec::new() } else { vec![Offered { on: String::new(), agents }] }
    }

    fn left(windows: &[(Kind, &str, f32)], show: Option<usize>) -> Told {
        let windows = windows.iter().map(|&(kind, scope, used)| Window { kind, scope: scope.into(), used, resets: None, binds: false }).collect();
        Told::Left(Usage { plan: "Max".into(), windows, ..Default::default() }, show)
    }

    #[test]
    fn what_goes_on_stands_in_the_place_of_what_could_be_updated() {
        use crate::updates::{Entry, State};
        let entry = |title: &str, state: State| Entry { title: title.into(), profile: title.to_lowercase(), from: "1".into(), to: "2".into(), state, ..Entry::default() };
        fn all(entries: &[Entry]) -> Vec<Going<'_>> {
            entries.iter().map(|entry| Going { entry, title: entry.title.clone(), says: entry.says(), away: false }).collect()
        }
        let word = |entries: &[Entry]| Goes::of(&all(entries)).map(|going| going.word);
        assert_eq!(word(&[]), None);
        assert_eq!(word(&[entry("Codex", State::Done), entry("Pi", State::Failed("no network".into()))]), None);
        assert_eq!(word(&[entry("Codex", State::Runs)]).as_deref(), Some("Updating Codex…"));
        assert_eq!(word(&[entry("Codex", State::Done), entry("Pi", State::Runs), entry("Claude Code", State::Queued)]).as_deref(), Some("Updating 2 of 3…"));
        assert_eq!(word(&[entry("Codex", State::Done), entry("Pi", State::Waits(2))]).as_deref(), Some("1 update waits"));
        let entries = [entry("Codex", State::Asks("Password:".into())), entry("Pi", State::Queued)];
        let asks = Goes::of(&all(&entries)).unwrap();
        assert_eq!((asks.word.as_str(), asks.tip.as_str(), asks.asks), ("An update asks something", "Codex: It asks “Password:”\nPi: Waits for its turn", true));
        let install = |state: State| [Entry { kind: crate::updates::Kind::Install, ..entry("Codex", state) }];
        assert_eq!(word(&install(State::Runs)).as_deref(), Some("Installing Codex…"));
        assert_eq!(word(&install(State::Asks(String::new()))).as_deref(), Some("An install asks something"));
        let mut foot = Foot::default();
        foot.tell_updates(here(&["Pi 1 → 2"]));
        assert!(foot.tell_going(Some(asks.clone())) && !foot.tell_going(Some(asks)));
        assert_eq!(foot.updates_word(), "An update asks something");
        assert!(foot.tell_going(None));
        assert_eq!(foot.updates_word(), "1 agent to update");
        // One that goes on where nothing is heard of it neither failed nor
        // is done, and nobody can answer it now: it waits.
        let mut away = all(&entries);
        away.iter_mut().for_each(|going| going.away = true);
        let waits = Goes::of(&away).unwrap();
        assert_eq!((waits.word.as_str(), waits.asks, waits.away), ("2 updates wait", false, true));
        // What can be updated meanwhile is said before it.
        assert!(!foot.tell_going(Some(waits.clone())));
        foot.tell_updates(Vec::new());
        assert!(foot.tell_going(Some(waits)));
        assert_eq!(foot.updates_word(), "2 updates wait");
        away[1].away = false;
        assert_eq!(Goes::of(&away).unwrap().word, "Updating 1 of 2…");
    }

    #[test]
    fn the_time_to_go_is_said_in_two_units_at_most_and_never_below_a_minute() {
        let now = 1_797_508_800;
        assert_eq!(until(now + 6 * 86400 + 3600 + 59, now), "6d 1h");
        assert_eq!(until(now + 5 * 86400, now), "5d");
        assert_eq!(until(now + 2 * 3600 + 9 * 60, now), "2h 9m");
        assert_eq!(until(now + 40 * 60, now), "40m");
        assert_eq!(until(now + 20, now), "1m");
        assert_eq!(until(now - 20, now), "1m");
    }

    /// Of whom nobody told who is signed in.
    fn nobody(_: &Profile) -> String {
        String::new()
    }

    #[test]
    fn an_account_without_a_name_is_told_from_the_others_by_who_is_signed_in_there() {
        let reading = |_: &str| Some(left(&[(Kind::Week, "", 40.)], Some(0)));
        let who = |profile: &Profile| if profile.name.is_empty() { "kim@example.com" } else { "alex@example.com" }.to_owned();
        let several = [profile("claude", Agent::Claude, ""), profile("claude@work", Agent::Claude, "Work"), profile("codex", Agent::Codex, "")];
        let mut foot = Foot::default();
        foot.tell("local", plans(&several, reading, who));
        // The one with no name of its own: in the bar, and under the pointer.
        foot.tell_front(Some(("claude".into(), false)));
        foot.lay_out((1400, 800), 1., None);
        let mut said = String::new();
        foot.describe(&mut said);
        assert!(said.lines().any(|line| line.starts_with("foot-account local.claude ") && line.ends_with(" kim@example.com")), "{said}");
        assert!(foot.tip(Piece::Plan(0)).unwrap().starts_with("Claude Code · Max\nkim@example.com\nWeek "), "{:?}", foot.tip(Piece::Plan(0)));
        assert_eq!(foot.who(&several[0]), "kim@example.com");
        // One with a name keeps it, and says under the pointer whose it is.
        foot.tell_front(Some(("claude@work".into(), false)));
        foot.lay_out((1400, 800), 1., None);
        let mut said = String::new();
        foot.describe(&mut said);
        assert!(said.lines().any(|line| line.starts_with("foot-account local.claude@work ") && line.ends_with(" Work")), "{said}");
        assert!(foot.tip(Piece::Plan(1)).unwrap().starts_with("Claude Code · Work · Max\nalex@example.com\nWeek "));
        // The only one of its agent has none to be told from: the bar names
        // the agent alone.
        foot.tell_front(Some(("codex".into(), false)));
        foot.lay_out((1400, 800), 1., None);
        let mut said = String::new();
        foot.describe(&mut said);
        assert!(said.lines().any(|line| line.starts_with("foot-account local.codex ") && line.ends_with(" Codex")), "{said}");
        // One that shares the reading of another is signed in as that is.
        let shares = Profile { usage_of: "claude".into(), ..profile("claude@nightly", Agent::Claude, "Nightly") };
        assert_eq!(foot.who(&shares), "kim@example.com");
    }

    #[test]
    fn a_reading_two_profiles_share_is_one_plan_named_by_the_profile_it_is_first_of() {
        let of = |id: &str, name: &str, usage_of: &str| Profile { usage_of: usage_of.into(), ..profile(id, Agent::Claude, name) };
        let profiles = [of("claude", "", "claude"), of("claude@work", "Work", "claude@work"), of("claude@nightly", "Nightly", "claude@work"), of("claude@spare", "Spare", "claude")];
        let reading = |_: &str| Some(left(&[(Kind::Week, "", 40.)], Some(0)));
        let ids = |plans: Vec<Plan>| plans.into_iter().map(|plan| plan.id).collect::<Vec<_>>();
        assert_eq!(ids(plans(&profiles, reading, nobody)), ["claude", "claude@work"]);
        // A computer of before tells no reading's first: each is its own,
        // as is one whose first is not among those told.
        let before = [of("claude", "", ""), of("claude@work", "Work", ""), of("claude@nightly", "Nightly", "claude@gone")];
        assert_eq!(ids(plans(&before, reading, nobody)).len(), 3);
    }

    #[test]
    fn the_bar_shows_the_account_in_front_alone_and_lets_its_words_go_before_its_rings() {
        let mut foot = Foot::default();
        let profiles = [profile("claude", Agent::Claude, ""), profile("claude@third", Agent::Claude, "third")];
        let reading = |id: &str| Some(if id == "claude" { left(&[(Kind::Week, "", 100.), (Kind::Week, "Fable", 82.)], Some(0)) } else { left(&[(Kind::FiveHours, "", 62.), (Kind::Week, "", 30.), (Kind::Week, "Fable", 95.)], Some(1)) });
        foot.tell("local", plans(&profiles, reading, nobody));
        // Nothing in front: nothing of any account.
        foot.lay_out((1400, 800), 1., Some(284));
        assert!(foot.laid().account.is_none() && foot.laid().limits.is_empty());
        assert!(foot.tell_front(Some(("claude@third".into(), false))));
        assert!(!foot.tell_front(Some(("claude@third".into(), false))));
        foot.lay_out((1400, 800), 1., Some(284));
        let laid = foot.laid().clone();
        assert_eq!((laid.limits.len(), laid.named, laid.room, laid.new_work), (3, true, Room::All, None));
        assert_eq!(foot.at(f64::from(laid.limits[1].1.x + 2), 785.), Some(Piece::Plan(1)));
        assert_eq!(foot.at(f64::from(laid.account.unwrap().x + 2), 785.), Some(Piece::Plan(1)));
        // The one under a tenth is said so.
        let mut said = String::new();
        foot.describe(&mut said);
        assert!(said.contains(" low Fable week 5%"), "{said}");
        // Narrower: the times go first, then the names; every ring stays.
        let rooms: Vec<_> = (200..1400).rev().step_by(20).map(|width| {
            foot.lay_out((width, 800), 1., None);
            (foot.laid().room, foot.laid().limits.len())
        }).collect();
        let rank = |room: Room| match room { Room::All => 0, Room::NoReset => 1, Room::Bare => 2 };
        assert!(rooms.windows(2).all(|two| rank(two[0].0) <= rank(two[1].0)) && rooms.iter().any(|seen| seen.0 == Room::Bare), "{rooms:?}");
        // Down to a window of 400 points every ring stands.
        assert!(rooms[..rooms.len() - 10].iter().all(|seen| seen.1 == 3), "{rooms:?}");
        // The account in front used up: its binding limit alone, and the
        // one of the same agent with most left can work.
        foot.tell_front(Some(("claude".into(), false)));
        foot.lay_out((1400, 800), 1., Some(284));
        let laid = foot.laid().clone();
        assert_eq!(laid.limits.len(), 1);
        assert_eq!(laid.can_work.map(|(_, at)| at), Some(1));
        assert_eq!(foot.at(f64::from(laid.can_work.unwrap().0.x + 2), 785.), Some(Piece::CanWork(1)));
        // Off: nothing at all.
        foot.on = false;
        assert_eq!(foot.at(f64::from(laid.limits[0].1.x + 2), 785.), None);
    }

    #[test]
    fn the_servers_and_kept_awake_stand_at_the_bars_end_and_say_whose_they_are() {
        let mut foot = Foot::default();
        foot.tell("local", plans(&[profile("claude", Agent::Claude, "")], |_| Some(left(&[(Kind::Week, "", 40.)], Some(0))), nobody));
        foot.tell_front(Some(("claude".into(), true)));
        assert!(foot.tell_end(Some(vec![("Vite", 5173), ("Python", 8000)]), Some((Cup::Held, true))));
        assert!(!foot.tell_end(None, Some((Cup::Held, true))));
        assert!(foot.tell_updates(here(&["Codex 0.178.0 → 0.179.0", "Pi 1.9.0 → 1.10.0"])));
        foot.lay_out((1400, 800), 1., Some(284));
        let laid = foot.laid().clone();
        let (updates, servers, awake) = (laid.updates.unwrap(), laid.servers.unwrap(), laid.awake.unwrap());
        assert!(updates.x < servers.x && servers.x < awake.x && laid.new_work.is_some());
        assert_eq!(foot.at(f64::from(awake.x + 2), 785.), Some(Piece::Awake));
        assert_eq!(foot.tip(Piece::Servers).unwrap(), "Vite on 5173, Python on 8000");
        assert_eq!(foot.tip(Piece::Updates).unwrap(), "Codex 0.178.0 → 0.179.0, Pi 1.9.0 → 1.10.0");
        assert_eq!(foot.updates_word(), "2 agents to update");
        // Those of several computers together, a line for each.
        let on = |on: &str, agents: usize| Offered { on: on.into(), agents: (1..=agents).map(|n| format!("Pi 1.{n} → 2")).collect() };
        assert!(foot.tell_updates(vec![on("This Mac", 2), on("studio", 5)]));
        assert_eq!(foot.updates_word(), "7 agents to update");
        assert_eq!(foot.tip(Piece::Updates).unwrap(), "This Mac: Pi 1.1 → 2, Pi 1.2 → 2\nstudio: Pi 1.1 → 2, Pi 1.2 → 2, Pi 1.3 → 2, …");
        foot.tell("studio", Vec::new());
        foot.tell_end(None, Some((Cup::Held, false)));
        assert_eq!(foot.tip(Piece::Awake).unwrap(), "studio is kept awake now");
        foot.tell_end(None, Some((Cup::Never, false)));
        assert_eq!(foot.tip(Piece::Awake).unwrap(), "studio is never kept awake");
        // Where nothing fits, nothing stands but the small cup, and then
        // not even it.
        foot.lay_out((60, 800), 1., None);
        assert!(foot.laid().servers.is_none());
        foot.lay_out((20, 800), 1., None);
        assert!(foot.laid().awake.is_none());
    }

    /// From 320 points on nothing stands over anything else, and what
    /// matters least goes first: the bar's end stood where it was and the
    /// account was written over it.
    #[test]
    fn in_a_narrow_window_no_piece_stands_over_another_and_the_least_goes_first() {
        let now = crate::core::seconds();
        let windows = |used: [f32; 3]| {
            let of = [(Kind::FiveHours, ""), (Kind::Week, ""), (Kind::Week, "Fable")];
            let windows = of.iter().zip(used).map(|(&(kind, scope), used)| Window { kind, scope: scope.into(), used, resets: Some(now + 200_000), binds: false }).collect();
            Told::Left(Usage { plan: "Max".into(), windows, ..Default::default() }, Some(0))
        };
        let profiles = [profile("claude", Agent::Claude, ""), profile("claude@long", Agent::Claude, "Nightly builds and reviews"), profile("claude@spent", Agent::Claude, "Errands")];
        let reading = |id: &str| Some(windows(if id == "claude@spent" { [100., 40., 10.] } else { [38., 60., 95.] }));
        for (front, new) in [("claude", true), ("claude", false), ("claude@long", true), ("claude@spent", false)] {
            for awake in [Some((Cup::Held, true)), Some((Cup::Allowed, true)), None] {
                for (updates, servers) in [(1, 0), (12, 3), (0, 1), (0, 0)] {
                    let mut foot = Foot::default();
                    foot.tell("local", plans(&profiles, reading, nobody));
                    foot.tell_front(Some((front.into(), new)));
                    foot.tell_end(Some(vec![("Vite", 5173); servers]), awake);
                    foot.tell_updates(here(&vec!["Codex 0.178.0 → 0.179.0"; updates]));
                    for scale in [1., 2.] {
                        let mut before = 0;
                        for width in (320..1600).step_by(9).rev() {
                            foot.lay_out(((f64::from(width) * scale) as usize, 1000), scale, None);
                            let laid = foot.laid().clone();
                            let about = format!("{front} {new} {awake:?} {updates} {servers} at {width} @{scale}: {laid:?}");
                            let px = |n: f64| (n * scale).round() as i32;
                            let words = |r: Rect| (r.x + px(PAD), r.x + r.width - px(PAD));
                            let start = laid.new_work.map(|r| (r.x, r.x + r.width)).into_iter().chain(laid.account.map(words));
                            let end = laid.can_work.map(|(r, _)| r).into_iter().chain([laid.updates, laid.servers, laid.awake].into_iter().flatten());
                            let pieces: Vec<(i32, i32)> = start.chain(laid.limits.iter().map(|(_, r)| words(*r))).chain(end.map(words)).collect();
                            assert!(pieces.windows(2).all(|two| two[0].1 + px(8.) <= two[1].0), "{about}");
                            assert!(pieces[0].0 == px(AIR) && pieces.last().unwrap().1 <= laid.bar.width - px(AIR), "{about}");
                            // Always the account and its limits, the one that
                            // can go on, and the cup.
                            let spent = front == "claude@spent";
                            assert!(laid.account.is_some() && laid.limits.len() == if spent { 1 } else { 3 } && laid.can_work.is_some() == spent && laid.awake.is_some() == awake.is_some(), "{about}");
                            // The rest in its order, and none comes back.
                            let held = awake.is_some_and(|(cup, _)| cup == Cup::Held);
                            let there: Vec<bool> = [
                                (true, laid.room == Room::All),
                                (true, laid.room < Room::Bare),
                                (front != "claude", laid.named),
                                (held, laid.awake_said),
                                (new, laid.new_work.is_some()),
                                (updates > 0, laid.updates.is_some()),
                                (servers > 0, laid.servers.is_some()),
                                (true, laid.agent),
                            ]
                            .into_iter()
                            .filter_map(|(told, there)| told.then_some(there))
                            .collect();
                            let gone = there.iter().filter(|there| !**there).count();
                            assert!(there.is_sorted() && gone >= before, "{about}");
                            assert!(width < 1500 || gone == 0, "{about}");
                            before = gone;
                        }
                    }
                }
            }
        }
        // Without its words the bar still says what new work starts with.
        let mut foot = Foot::default();
        foot.tell("local", plans(&profiles, reading, nobody));
        foot.tell_front(Some(("claude".into(), true)));
        foot.lay_out((1400, 800), 1., None);
        assert!(foot.tip(Piece::Plan(0)).unwrap().starts_with("Claude Code · Max\n"));
        foot.lay_out((320, 800), 1., None);
        assert!(foot.laid().new_work.is_none() && foot.tip(Piece::Plan(0)).unwrap().starts_with("New work starts with Claude Code · Max\n"));
    }

    #[test]
    fn an_update_that_ended_counts_as_updating_until_its_versions_asked_anew_have_come() {
        let (start, mut updates) = (Instant::now(), Updates::default());
        let at = |ms: u64| start + Duration::from_millis(ms);
        assert!(!updates.tell(vec!["Codex".into()], true, at(0), |_| false));
        assert_eq!(updates.updating(), ["Codex"]);
        // Ended while the window is not the key window: nothing is asked
        // until it is, and it counts as updating meanwhile.
        assert!(!updates.tell(Vec::new(), false, at(10), |_| true));
        assert_eq!(updates.updating(), ["Codex"]);
        assert!(updates.tell(Vec::new(), true, at(20), |_| false));
        assert!(!updates.tell(Vec::new(), true, at(30), |_| false));
        assert_eq!(updates.updating(), ["Codex"]);
        // What was asked from then on has come: no longer.
        assert!(!updates.tell(Vec::new(), true, at(40), |since| since == at(20)));
        assert!(updates.updating().is_empty());
    }

    #[test]
    fn an_update_this_window_opened_is_followed_by_its_number_to_its_end_however_soon_that_was() {
        let (start, mut updates) = (Instant::now(), Updates::default());
        let at = |ms: u64| start + Duration::from_millis(ms);
        let step = |updates: &mut Updates, ended: Option<bool>, ms: u64, read: bool| {
            let running = updates.following(|id| if id == 7 { ended } else { None }, at(ms));
            updates.tell(running, true, at(ms), |_| read)
        };
        // Opened, and not in the list yet: it runs.
        updates.follow(7, "Codex".into(), at(0));
        assert!(!step(&mut updates, None, 10, false));
        assert_eq!(updates.updating(), ["Codex"]);
        // The first list that has it says it ended already: the versions
        // are asked anew, and it counts as updating until they have come.
        assert!(step(&mut updates, Some(true), 20, false));
        assert_eq!(updates.updating(), ["Codex"]);
        assert!(updates.followed().is_empty());
        assert!(!step(&mut updates, None, 30, true));
        assert!(updates.updating().is_empty());
        // One never seen in a list before it ended is asked anew too.
        updates.follow(8, "Pi".into(), at(40));
        let running = updates.following(|id| (id == 8).then_some(true), at(50));
        assert!(running.is_empty());
        assert!(updates.tell(running, true, at(50), |_| false));
        assert_eq!(updates.updating(), ["Pi"]);
        // One a list never had goes after a while, asked anew all the same.
        let mut updates = Updates::default();
        updates.follow(9, "Claude Code".into(), at(0));
        assert_eq!(updates.following(|_| None, at(1000)), ["Claude Code"]);
        assert!(updates.following(|_| None, start + FIND_WITHIN + Duration::from_secs(1)).is_empty());
        assert_eq!(updates.updating(), ["Claude Code"]);
    }

    #[test]
    fn the_key_window_alone_looks_for_servers_as_it_becomes_it_and_every_half_minute() {
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let mut looking = Looking::default();
        assert!(!looking.due(false, true, "local", start));
        assert!(looking.due(true, false, "local", start));
        looking.looked("local", start);
        assert_eq!(looking.wake_in(true, start), Some(LOOK));
        assert_eq!(looking.wake_in(true, at(1)), None, "one is on its way");
        assert!(!looking.due(true, false, "local", at(20)));
        assert!(looking.due(true, false, "local", at(30) - Duration::from_millis(300)));
        assert!(looking.due(true, true, "local", at(2)), "as it becomes the key window");
        assert!(looking.due(true, false, "studio", at(2)));
        assert!(!looking.due(false, true, "local", at(60)));
        assert_eq!(looking.wake_in(false, at(31)), None);
        // A look that was due and did not start is waited for a while more,
        // not at once again and again.
        assert_eq!(looking.wake_in(true, at(31)), Some(LOOK));
        assert_eq!(looking.wake_in(true, at(31)), None);
        assert_eq!(looking.wake_in(true, at(62)), Some(LOOK));
    }

    #[test]
    fn the_key_window_alone_asks_and_not_more_often_than_it_has_to() {
        let (start, ids) = (Instant::now(), vec!["claude".to_owned(), "claude@work".to_owned()]);
        let mut asking = Asking::default();
        let minutes = |n: u64| start + Duration::from_secs(n * 60);
        // Not while another window is in front, nor before there are profiles.
        assert!(!asking.due(false, false, "local", &ids, start));
        assert!(!asking.due(true, true, "local", &[], start));
        assert!(asking.due(true, false, "local", &ids, start));
        asking.asked("local", &ids, start);
        assert_eq!(asking.wake_in(true, start), Some(EVERY));
        assert_eq!(asking.wake_in(true, minutes(1)), None, "one is on its way");
        // Back in front within five minutes: what it has will do.
        assert!(!asking.due(true, true, "local", &ids, minutes(4)));
        assert!(asking.due(true, true, "local", &ids, minutes(5)));
        // While it stays in front, every ten minutes, a wake a moment early
        // too.
        assert!(!asking.due(true, false, "local", &ids, minutes(9)));
        assert!(asking.due(true, false, "local", &ids, minutes(10) - Duration::from_millis(300)));
        assert!(!asking.due(false, false, "local", &ids, minutes(30)));
        // Another computer in front, or another profile.
        assert!(asking.due(true, false, "studio", &ids, minutes(1)));
        assert!(asking.due(true, false, "local", &ids[..1], minutes(1)));
        // The wake that came was for the last asking: once it is past, the
        // next is ten minutes after that.
        assert_eq!(asking.wake_in(false, minutes(11)), None);
        asking.asked("local", &ids, minutes(11));
        assert_eq!(asking.wake_in(true, minutes(11)), Some(EVERY));
    }
}

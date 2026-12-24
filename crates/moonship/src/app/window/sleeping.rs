//! Agents asleep, in the window. The Terminal of one shows the last screen it
//! drew, faded as one whose computer is away, and over its foot a bar with
//! the moon: Return there, or its button, starts the agent again, and nothing
//! else that is typed goes to it. Here is also what the menus and commands
//! do that put agents to sleep and wake them: the question where one would
//! lose something by it, the toast that says what came of it, and its Undo.
use super::menu::{Menu, Offer};
use super::*;
use crate::app::card::{Paint, tint};
use crate::app::icons::Icon;
use crate::app::look::{self as the, State as Face};
use crate::app::question::{Question, Tone, Words};
use crate::app::sidebar::{Goes, Slept};
use crate::asleep::{self, Lost, Told};
use crate::rows::Row;

/// How high the bar is, in points; and in a Pane lower than `LOW`. One lower
/// than `LEAST` has none: its tab's moon tells it.
const HIGH: f64 = 40.;
const FLAT: f64 = 28.;
const LOW: f64 = 120.;
const LEAST: f64 = 60.;
/// In a Pane narrower than this the bar has no message; and in one narrower
/// than `BARE` its sign and its button alone.
const NARROW: f64 = 360.;
const BARE: f64 = 200.;
/// The least that is left of a message, and of the words before it, as they
/// are cut: less of them says nothing.
const SOME: f64 = 80.;
const LITTLE: f64 = 28.;
/// How long its words are lit for what was typed there and not taken.
const LIT: Duration = Duration::from_secs(1);
/// After how long without an answer a toast says what goes on.
const SAY_AFTER: Duration = Duration::from_millis(500);
/// The first command a toast's Undo gives that wakes agents: one a toast.
const UNDO_SLEEP: isize = 1 << 22;

/// What is said where there is no agent that could be put to sleep.
const NOBODY: &str = "No quiet agent here can be put to sleep.";

/// An agent, by its computer's name and its Terminal there.
pub(super) type Sleeper = (String, u32);

/// Agents by their computers.
type Parts = Vec<(Connection, Vec<u32>)>;

/// What the window knows of agents asleep beside what their Cores tell.
#[derive(Default)]
pub(super) struct Sleeping {
    /// What computers were asked and have not answered yet.
    asked: Vec<Asked>,
    /// What each toast's Undo wakes: the newest last, as many as there are
    /// toasts at most.
    undos: Vec<Undo>,
    told: isize,
    /// The Terminal whose bar's words are lit, and since when.
    lit: Option<(u32, Instant)>,
    /// Where the pointer rests on a bar, and the Terminal whose button a
    /// press began on.
    over: Option<(f64, f64)>,
    pressed: Option<u32>,
}

/// What goes to another window as this one closes: what computers have not
/// answered yet, for it to be said there.
pub(super) struct Part(Vec<Asked>);

impl Sleeping {
    pub(super) fn part(&mut self, goes: &Goes) -> Part {
        Part(if goes.all() { std::mem::take(&mut self.asked) } else { Vec::new() })
    }

    pub(super) fn join(&mut self, Part(asked): Part) {
        // Each says anew that it goes on: that stood in the other window.
        self.asked.extend(asked.into_iter().map(|asked| Asked { said: None, ..asked }));
    }
}

/// Whom a toast's Undo wakes, by the command it gives.
struct Undo {
    command: isize,
    slept: Parts,
    /// The list has shown one of them asleep since: it hears of that by a way
    /// of its own, which can be the slower one.
    shown: bool,
}

struct Asked {
    parts: Parts,
    doing: Doing,
    since: Instant,
    /// The toast that says that it goes on.
    said: Option<u32>,
    /// What each computer answered, by its place among `parts`.
    answers: Vec<(usize, Result<String, String>)>,
    hears: mpsc::Receiver<(usize, Result<String, String>)>,
}

enum Doing {
    /// To sleep. Of one alone the person is asked where it would lose more
    /// than `lost`, which they were told of; several are never asked about.
    Sleep { lost: Vec<Lost>, alone: bool },
    /// Awake, with how each slept before.
    Wake(Vec<Slept>),
}

/// What can be done now with the agents a menu or a command is for.
enum Can {
    Sleep(Vec<Sleeper>),
    Wake(Vec<Sleeper>),
    /// They wake already.
    Wakes,
    /// None of them can be put to sleep now: why the first cannot.
    Not(String),
}

/// How far an agent that sleeps is: asleep, on its way back, or asleep still
/// because it did not wake.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Asleep,
    Waking,
    NotWoken,
}

impl Phase {
    fn of(sleep: u32) -> Option<Phase> {
        Some(match sleep {
            asleep::ASLEEP => Phase::Asleep,
            asleep::WAKING => Phase::Waking,
            asleep::NOT_WOKEN => Phase::NotWoken,
            _ => return None,
        })
    }

    fn heading(self) -> &'static str {
        match self {
            Phase::Asleep => "Asleep",
            Phase::Waking => "Waking…",
            Phase::NotWoken => "It did not wake",
        }
    }

    /// What stands after that: `says` is why it did not wake.
    fn message(self, says: &str) -> &str {
        match self {
            Phase::Asleep => "Press Return to wake it",
            Phase::Waking => "",
            Phase::NotWoken => says,
        }
    }

    fn button(self) -> Option<&'static str> {
        match self {
            Phase::Asleep => Some("Wake"),
            Phase::Waking => None,
            Phase::NotWoken => Some("Try Again"),
        }
    }

    /// As tests read it.
    fn word(self) -> &'static str {
        match self {
            Phase::Asleep => "asleep",
            Phase::Waking => "waking",
            Phase::NotWoken => "not-woken",
        }
    }
}

/// Where the parts of a bar are. What it has no room for is not there.
#[derive(Debug, PartialEq, Eq)]
struct Placed {
    bar: Rect,
    icon: Rect,
    heading: Option<Rect>,
    message: Option<Rect>,
    button: Option<Rect>,
    /// It is as low as a line.
    flat: bool,
}

impl Placed {
    /// A bar over the foot of `room`, in a window of this scale. It grows
    /// with the text held: first its message is cut then, next its heading,
    /// and never its button.
    fn new(room: Rect, scale: f64, phase: Phase, says: &str) -> Option<Placed> {
        let by = Size::now().by();
        let (wide, high) = (f64::from(room.width) / scale, f64::from(room.height) / scale);
        if high < LEAST {
            return None;
        }
        let flat = high < LOW * by;
        let scale = scale * by;
        let p = |n: f64| (n * scale).round() as i32;
        let height = p(if flat { FLAT } else { HIGH });
        let bar = Rect { y: room.y + room.height - height, height, ..room };
        let button = phase.button().map(|words| {
            let (width, height) = if flat { (the::small_wide(words, scale), p(22.)) } else { (the::button_wide(words, false, scale), p(28.)) };
            Rect { x: bar.x + bar.width - p(12.) - width, y: bar.y + (bar.height - height) / 2, width, height }
        });
        let end = button.map_or(bar.x + bar.width, |button| button.x) - p(12.);
        let icon = Rect { x: bar.x + p(14.), width: p(16.), ..bar };
        // Words from `x` on, as wide as they are or as there is room.
        let words = |x: i32, text: &str, style: Style, least: f64| {
            let (whole, room) = ((style.wide(text) * scale).ceil() as i32 + p(2.), end - x);
            (whole <= room || room >= p(least)).then(|| Rect { x, width: whole.min(room), ..bar })
        };
        let x = icon.x + icon.width + p(8.);
        let heading = if wide >= BARE || button.is_none() { words(x, phase.heading(), Style::Heading, LITTLE) } else { None };
        let message = phase.message(says);
        let after = heading.filter(|_| wide >= NARROW && !message.is_empty()).map(|heading| heading.x + heading.width + p(8.));
        let message = after.and_then(|x| words(x, message, Style::Message, SOME));
        Some(Placed { bar, icon, heading, message, button, flat })
    }
}

/// What is said once agents sleep: who, by a name where it is one, or how
/// many; about how much memory is free again; and how many stay awake, as
/// they would lose something.
fn slept_words(name: &str, slept: usize, freed: u64, awake: usize) -> String {
    let who = if slept == 1 { format!("“{name}” is asleep.") } else { format!("{slept} agents are asleep.") };
    let free = asleep::memory(freed).map(|memory| format!("About {memory} is free again."));
    let awake = (awake > 0).then(|| awake_words(awake));
    [Some(who), free, awake].into_iter().flatten().collect::<Vec<_>>().join(" ")
}

fn awake_words(awake: usize) -> String {
    match awake {
        1 => "1 stays awake, because something would be lost.".into(),
        many => format!("{many} stay awake, because something would be lost."),
    }
}

/// How a line of the question weighs: what is gone for good in red, what
/// ends as a program that still runs is told of everywhere.
fn tone(lost: &Lost) -> Tone {
    match lost {
        Lost::Typed => Tone::Lost,
        Lost::Runs { .. } | Lost::Loop | Lost::Later => Tone::Busy,
        Lost::Words(_) | Lost::Unseen | Lost::Mode => Tone::Plain,
    }
}

fn numbers(ids: &[u32]) -> String {
    ids.iter().map(u32::to_string).collect::<Vec<_>>().join(",")
}

impl Viewer {
    /// The list of a computer that answers, by its name, with the way to it.
    fn list_of(&self, computer: &str) -> Option<(&Connection, &Bar)> {
        if computer == self.connection.name() {
            return self.bar.as_ref().filter(|_| !self.connection.stale()).map(|bar| (&self.connection, bar));
        }
        self.fleet.every_bar().find(|(name, _, _, answers)| *name == computer && *answers).map(|(_, route, bar, _)| (route, bar))
    }

    fn list_told(&mut self, route: &Connection) -> Option<&mut Bar> {
        if route.same(&self.connection) { self.bar.as_mut() } else { self.fleet.bar_mut(route) }
    }

    /// What an agent is called in a sentence.
    fn sleeper_name(&self, route: &Connection, id: u32) -> String {
        let bar = if route.same(&self.connection) { self.bar.as_ref() } else { self.fleet.bar(route) };
        bar.map_or_else(|| format!("Terminal {id}"), |bar| upkeep::short(&bar.name(id)))
    }

    /// How the agent of a Pane sleeps, with why it did not wake. Not where
    /// its chat is shown, which tells it itself, and not while its computer
    /// is away: that stands before it.
    fn sleeper(&self, pane: &Pane) -> Option<(Phase, &str)> {
        if pane.talk || self.is_lost() {
            return None;
        }
        let (sleep, says) = self.bar.as_ref()?.sleep(pane.id)?;
        Some((Phase::of(sleep)?, says))
    }

    /// Text on a bar is as much larger than the usual as that of the
    /// Terminals is, up to as large as a chat's can be, and never smaller.
    fn sleeping_size(&self) -> Size {
        let by = (self.settings.font_size + self.zoomed) / crate::app::FONT_SIZE;
        Size::of((14. * by).round().clamp(14., f64::from(*settings::CHAT_TEXT_SIZES.end())) as u8)
    }

    /// The bars in sight, one in every Pane whose agent sleeps, as they are
    /// at the size text is held at.
    fn sleeping_bars(&self) -> Vec<(u32, Phase, &str, Placed)> {
        if self.starting.writing() {
            return Vec::new();
        }
        let placed = |pane: &Pane| {
            let (phase, says) = self.sleeper(pane)?;
            let room = Rect { x: pane.at.0 as i32, y: pane.at.1 as i32, width: pane.room.0 as i32, height: pane.room.1 as i32 };
            Some((phase, says, Placed::new(room, self.glyphs.scale, phase, says)?))
        };
        self.panes.iter().filter_map(|pane| placed(pane).map(|(phase, says, at)| (pane.id, phase, says, at))).collect()
    }

    /// Where the bar over a Pane's foot begins, if one lies there: that of
    /// an agent asleep, or of a failed action in front.
    pub(super) fn bar_top(&self, pane: &Pane) -> Option<i32> {
        let front = self.panes.get(self.focused).is_some_and(|front| front.id == pane.id);
        let _held = self.sleeping_size().hold();
        let asleep = self.sleeping_bars().into_iter().find(|(of, ..)| *of == pane.id).map(|(.., at)| at.bar.y);
        asleep.or_else(|| self.failure_top().filter(|_| front))
    }

    /// How far down `card` goes and lies on no bar at the foot of a Pane,
    /// `gap` over what it would lie on.
    pub(super) fn over_bars(&self, card: Rect, gap: i32) -> i32 {
        let above = |pane: &Pane| {
            let (x, wide, foot) = (pane.at.0 as i32, pane.room.0 as i32, pane.at.1 as i32 + pane.room.1 as i32);
            let top = self.bar_top(pane)?;
            let meets = card.x < x + wide && x < card.x + card.width && card.y < foot + gap && top < card.y + card.height + gap;
            meets.then_some(top - gap - card.height)
        };
        self.panes.iter().filter_map(above).min().unwrap_or(card.y)
    }

    /// Whether a bar's arc turns, where no row and no tab shows one.
    pub(super) fn sleeping_turns(&self) -> bool {
        self.panes.iter().any(|pane| self.sleeper(pane).is_some_and(|(phase, _)| phase == Phase::Waking))
    }

    pub(super) fn draw_sleeping(&self, over: &mut Vec<Mark<'_>>) {
        let _held = self.sleeping_size().hold();
        let theme = &self.theme;
        let c = &theme.chrome;
        let line = (self.glyphs.scale.round() as i32).max(1);
        let mut p = Paint { marks: over, scale: self.glyphs.scale * Size::now().by() };
        for (id, phase, says, at) in self.sleeping_bars() {
            let failed = phase == Phase::NotWoken;
            let bad = theme.status_label("error");
            let lit = self.sleeping.lit.is_some_and(|(of, since)| of == id && since.elapsed() < LIT);
            if let Some(half) = self.panes.iter().find(|pane| pane.id == id).and_then(|pane| pane.half_row(at.bar)) {
                p.fill(half, 0., tint(theme.background, 0xff));
            }
            p.fill(at.bar, 0., tint(theme.plane(1), 0xff));
            if lit {
                p.fill(at.bar, 0., theme.over());
            }
            p.fill(Rect { height: line, ..at.bar }, 0., if failed { tint(bad, 0x80) } else { theme.edge() });
            let (icon, ink) = match phase {
                Phase::Asleep => (Icon::Moon, c.secondary),
                Phase::Waking => (Icon::Spinner(self.bar.as_ref().map_or(0, Bar::step)), c.secondary),
                Phase::NotWoken => (Icon::Problem, bad),
            };
            p.sized(at.icon, icon, 15., ink);
            if let Some(r) = at.heading {
                p.text(r, phase.heading(), Style::Heading, Align::Start, if failed { bad } else { c.label });
            }
            if let Some(r) = at.message {
                p.text(r, phase.message(says), Style::Message, Align::Start, if lit { c.label } else { c.secondary });
            }
            if let (Some(r), Some(words)) = (at.button, phase.button()) {
                let face = Face::hover(self.sleeping.over.is_some_and(|(x, y)| r.contains(x, y)));
                if at.flat {
                    the::small(&mut p, r, words, face, theme);
                } else {
                    the::button(&mut p, r, words, None, the::Kind::Plain, face, theme);
                }
            }
        }
    }

    /// Each bar in the window's scene, with the words it shows, and the
    /// Panes that are faded for it.
    pub(super) fn describe_sleeping(&self) -> String {
        let _held = self.sleeping_size().hold();
        let mut rows = String::new();
        for pane in self.panes.iter().filter(|pane| !self.starting.writing() && self.sleeper(pane).is_some()) {
            rows.push_str(&format!("sleeping-fade {} {} {} {} {}\n", pane.id, pane.at.0, pane.at.1, pane.room.0, pane.room.1));
        }
        for (id, phase, says, at) in self.sleeping_bars() {
            let lit = if self.sleeping.lit.is_some_and(|(of, since)| of == id && since.elapsed() < LIT) { " lit" } else { "" };
            let said = [at.heading.map(|_| phase.heading()), at.message.map(|_| phase.message(says))].into_iter().flatten().collect::<Vec<_>>().join(" | ");
            rows.push_str(&format!("sleeping-bar {id} {} {}{lit} | {said}\n", at.bar, phase.word()));
            if let (Some(r), Some(words)) = (at.button, phase.button()) {
                rows.push_str(&format!("sleeping-button {id} {r} {words}\n"));
            }
        }
        rows
    }

    /// A press on a bar. Its button acts where the press began and ended on
    /// it; elsewhere a press puts the Pane in front, as one in the grey does,
    /// and a right click has the Terminal's menu.
    pub(super) fn sleeping_input(&mut self, view: View, event: &Event) -> bool {
        let Event::Mouse(m) = event else { return false };
        // Nor is it reached where the list or the panel lies over it.
        if self.pressed.is_some() || self.held.is_some() || m.second() || self.bar.as_ref().is_some_and(Bar::over_card) {
            return false;
        }
        let held = self.sleeping_size().hold();
        let bars = self.sleeping_bars();
        let at = bars.iter().find(|(.., at)| at.bar.contains(m.x, m.y)).map(|(id, .., at)| (*id, at.button.is_some_and(|r| r.contains(m.x, m.y))));
        drop(held);
        match m.kind {
            MouseKind::Moved => {
                let over = at.map(|_| (m.x, m.y));
                if over.is_some() {
                    // What the pointer was on before is lit no more.
                    if self.sleeping.over.is_none() {
                        self.forget_pointer(view);
                    }
                    native::set_pointer(Pointer::Arrow);
                }
                if std::mem::replace(&mut self.sleeping.over, over) != over {
                    view.request_frame();
                }
            }
            MouseKind::Down if m.button == 0 => {
                self.sleeping.pressed = at.filter(|(_, button)| *button).map(|(id, _)| id);
                if let Some((id, _)) = at.filter(|(id, _)| self.panes.get(self.focused).is_none_or(|pane| pane.id != *id)) {
                    self.look_at(view, id);
                }
            }
            MouseKind::Up if m.button == 0 => {
                let Some(id) = self.sleeping.pressed.take() else { return at.is_some() };
                if at == Some((id, true)) {
                    self.wake_here(view, id);
                }
                return true;
            }
            _ => {}
        }
        at.is_some() || self.sleeping.pressed.is_some()
    }

    /// A key where the keys go to the Terminal of an agent that sleeps:
    /// Return wakes it, and is not passed on; any other lights the bar's
    /// words, so that nobody types into nothing. Whether the key was there.
    pub(super) fn sleeping_key(&mut self, view: View, key: &native::Key) -> bool {
        let Some(id) = self.panes.get(self.focused).filter(|pane| pane.asleep && !pane.talk).map(|pane| pane.id) else { return false };
        if key.kind != Some(KeyKind::Down) {
            return true;
        }
        let held = modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION | modifiers::SHIFT;
        if !matches!(key.code, RETURN | ENTER) || key.modifiers & held != 0 || key.composing {
            self.light_sleeper(view, id);
        } else if !key.repeat {
            // One held down since before it slept wakes nothing.
            self.wake_here(view, id);
        }
        true
    }

    /// Whether what was typed, pasted or dropped on a Pane is not taken, as
    /// its agent sleeps: the bar's words say so for a moment.
    pub(super) fn sleeps_through(&mut self, view: View, index: usize) -> bool {
        let Some(id) = self.panes.get(index).filter(|pane| pane.asleep && !pane.talk).map(|pane| pane.id) else { return false };
        self.light_sleeper(view, id);
        true
    }

    fn light_sleeper(&mut self, view: View, id: u32) {
        self.sleeping.lit = Some((id, Instant::now()));
        view.waker().wake_after(LIT + Duration::from_millis(1));
        view.request_frame();
    }

    /// Wakes the agent of a Terminal of the computer in front, whose screen
    /// shows again if its history was, where it sleeps and that computer
    /// answers.
    pub(super) fn wake_here(&mut self, view: View, id: u32) {
        let asleep = self.bar.as_ref().and_then(|bar| bar.sleep(id)).is_some_and(|(sleep, _)| matches!(sleep, asleep::ASLEEP | asleep::NOT_WOKEN));
        if !asleep || self.connection.stale() {
            return;
        }
        if let Some(pane) = self.panes.iter_mut().find(|pane| pane.id == id) {
            pane.leave_history(view);
        }
        self.wake_agents(view, &[(self.connection.name().to_owned(), id)]);
    }

    /// Agents by the computers they are on, those of one that is not known
    /// any more left out.
    fn by_computer(&self, agents: &[Sleeper]) -> Parts {
        let mut parts = Parts::new();
        for (computer, id) in agents {
            if let Some((_, ids)) = parts.iter_mut().find(|(route, _)| route.name() == computer) {
                ids.push(*id);
            } else if let Some(route) = self.route_of(computer) {
                parts.push((route, vec![*id]));
            }
        }
        parts
    }

    /// Puts agents to sleep, each that would lose nothing by it. Of one
    /// `alone` that would, the person is asked first.
    pub(super) fn put_to_sleep(&mut self, view: View, agents: &[Sleeper], alone: bool) {
        let parts = self.by_computer(agents);
        self.ask_asleep(view, parts, Doing::Sleep { lost: Vec::new(), alone });
    }

    /// The person was told what one loses by it, and wants it all the same.
    pub(super) fn put_to_sleep_knowing(&mut self, view: View, route: Connection, id: u32, lost: Vec<Lost>) {
        self.ask_asleep(view, vec![(route, vec![id])], Doing::Sleep { lost, alone: true });
    }

    /// Wakes agents. That they wake shows at once, before their computers
    /// say so.
    pub(super) fn wake_agents(&mut self, view: View, agents: &[Sleeper]) {
        for part in self.by_computer(agents) {
            self.wake_part(view, part);
        }
    }

    fn wake_part(&mut self, view: View, (route, ids): (Connection, Vec<u32>)) {
        let slept = self.list_told(&route).map(|bar| bar.begin_to_wake(&ids)).unwrap_or_default();
        self.ask_asleep(view, vec![(route, ids)], Doing::Wake(slept));
        self.update_groups(view);
        view.request_frame();
    }

    /// Asks each computer on a thread of its own: an agent that is to sleep
    /// keeps its conversation first, which can take a while.
    fn ask_asleep(&mut self, view: View, parts: Parts, doing: Doing) {
        if parts.is_empty() {
            return;
        }
        let (tx, hears) = mpsc::channel();
        for (at, (route, ids)) in parts.iter().enumerate() {
            let mut words = vec![if matches!(doing, Doing::Wake(_)) { "wake" } else { "sleep" }.to_owned(), numbers(ids)];
            if let Doing::Sleep { lost, .. } = &doing && !lost.is_empty() {
                words.extend(["knowing".to_owned(), lost.iter().map(Lost::kind).collect::<Vec<_>>().join(",")]);
            }
            let (tx, route, waker) = (tx.clone(), route.clone(), view.waker());
            // A thread that did not begin leaves its answer out, and is told
            // of as one that does not answer.
            let _ = std::thread::Builder::new().name("asleep".into()).spawn(move || {
                let words: Vec<&str> = words.iter().map(String::as_str).collect();
                let answer = crate::app::projects::request(&route, &words);
                // Nobody is asked whose list does not say how its agents sleep.
                let answer = answer.map_err(|reason| if reason == crate::projects::UNKNOWN { crate::app::projects::behind(&route) } else { reason });
                let _ = tx.send((at, answer));
                drop(tx);
                waker.wake();
            });
        }
        view.waker().wake_after(SAY_AFTER + Duration::from_millis(1));
        self.sleeping.asked.push(Asked { parts, doing, since: Instant::now(), said: None, answers: Vec::new(), hears });
    }

    /// Takes in what computers answered, says what goes on where that takes
    /// them a while, and lets the words of a bar go dim again.
    pub(super) fn tend_sleeping(&mut self, view: View) {
        if self.sleeping.lit.is_some_and(|(_, since)| since.elapsed() >= LIT) {
            self.sleeping.lit = None;
            view.request_frame();
        }
        self.withdraw_slept(view);
        let mut at = 0;
        while let Some(asked) = self.sleeping.asked.get_mut(at) {
            loop {
                match asked.hears.try_recv() {
                    Ok(answer) => asked.answers.push(answer),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        let left: Vec<usize> = (0..asked.parts.len()).filter(|part| !asked.answers.iter().any(|(at, _)| at == part)).collect();
                        asked.answers.extend(left.into_iter().map(|part| (part, Err("Could not ask the computer.".to_owned()))));
                        break;
                    }
                }
            }
            if asked.answers.len() >= asked.parts.len() {
                let asked = self.sleeping.asked.remove(at);
                if let Some(said) = asked.said {
                    self.meanwhile_over(said);
                }
                self.asleep_answered(view, asked);
                view.request_frame();
                continue;
            }
            if asked.said.is_none() && asked.since.elapsed() >= SAY_AFTER && matches!(asked.doing, Doing::Sleep { .. }) {
                let many: usize = asked.parts.iter().map(|(_, ids)| ids.len()).sum();
                let (route, first) = (asked.parts[0].0.clone(), asked.parts[0].1[0]);
                let words = if many == 1 { format!("Putting “{}” to sleep…", self.sleeper_name(&route, first)) } else { format!("Putting {many} agents to sleep…") };
                let said = self.toast_meanwhile(view, Some(Icon::Moon), words);
                self.sleeping.asked[at].said = Some(said);
            }
            at += 1;
        }
    }

    /// Takes away each toast that says who sleeps once none of them does any
    /// more: woken in another way, there is nothing left to undo.
    fn withdraw_slept(&mut self, view: View) {
        let sleeps = |(route, ids): &(Connection, Vec<u32>)| {
            let sleeps = |bar: &Bar, id: u32| bar.sleep(id).is_some_and(|(sleep, _)| sleep == asleep::ASLEEP);
            self.list_of(route.name()).is_some_and(|(_, bar)| ids.iter().any(|&id| sleeps(bar, id)))
        };
        let asleep: Vec<bool> = self.sleeping.undos.iter().map(|undo| undo.slept.iter().any(sleeps)).collect();
        for at in (0..asleep.len()).rev() {
            if asleep[at] {
                self.sleeping.undos[at].shown = true;
            } else if self.sleeping.undos[at].shown {
                let over = self.sleeping.undos.remove(at);
                self.withdraw(over.command);
                view.request_frame();
            }
        }
    }

    fn asleep_answered(&mut self, view: View, Asked { parts, doing, answers, .. }: Asked) {
        let (lost, alone) = match doing {
            Doing::Wake(slept) => {
                let refused = answers.into_iter().find_map(|(_, answer)| answer.err());
                if let Some(reason) = refused {
                    if let Some(bar) = self.list_told(&parts[0].0) {
                        bar.sleep_on(slept);
                    }
                    self.update_groups(view);
                    if !self.not_woken(view, &parts, &reason) {
                        self.toast_failed(view, reason);
                    }
                }
                return;
            }
            Doing::Sleep { lost, alone } => (lost, alone),
        };
        let (mut slept, mut freed, mut asks, mut stays, mut failed) = (Parts::new(), 0, Vec::new(), Vec::new(), None);
        for (at, answer) in answers {
            let route = &parts[at].0;
            let told = match answer {
                Ok(text) => Told::read(&text).unwrap_or_default(),
                Err(reason) => {
                    failed = failed.or(Some(reason));
                    continue;
                }
            };
            freed += told.slept.iter().map(|(_, bytes)| bytes).sum::<u64>();
            if !told.slept.is_empty() {
                slept.push((route.clone(), told.slept.iter().map(|(id, _)| *id).collect()));
            }
            asks.extend(told.asks.into_iter().map(|(id, more)| (route.clone(), id, more)));
            stays.extend(told.stays.into_iter().map(|(_, why)| why));
        }
        // What a later version would name and this one cannot is no question.
        if alone && let Some((route, id, more)) = asks.pop_if(|(.., more)| !more.is_empty()) {
            return self.ask_to_sleep(view, route, id, lost.into_iter().chain(more).collect());
        }
        let many: usize = slept.iter().map(|(_, ids)| ids.len()).sum();
        if many > 0 {
            let name = self.sleeper_name(&slept[0].0, slept[0].1[0]);
            self.sleeping.told = (self.sleeping.told + 1) % 1000;
            let command = UNDO_SLEEP + self.sleeping.told;
            self.sleeping.undos.push(Undo { command, slept, shown: false });
            if self.sleeping.undos.len() > 3 {
                self.sleeping.undos.remove(0);
            }
            self.toast(view, Some(Icon::Moon), slept_words(&name, many, freed, asks.len()), Some(("Undo", command)));
        } else if !asks.is_empty() {
            self.toast(view, None, awake_words(asks.len()), None);
        }
        // One alone says why it stays awake. Of several only what somebody
        // has to do something about: the list shows who began to work.
        let why = if alone { stays.first() } else { stays.iter().find(|why| [asleep::NO_ROOM, asleep::NO_TIME].contains(&why.as_str())) };
        if let Some(reason) = failed.or_else(|| why.map(|why| asleep::why_awake(why).to_owned())) {
            self.toast_failed(view, reason);
        } else if many == 0 && asks.is_empty() {
            self.toast(view, None, NOBODY, None);
        }
    }

    /// Whether a command was a toast's Undo that wakes agents.
    pub(super) fn undo_sleep(&mut self, view: View, command: isize) -> bool {
        let Some(at) = self.sleeping.undos.iter().position(|undo| undo.command == command) else { return false };
        for part in self.sleeping.undos.remove(at).slept {
            self.wake_part(view, part);
        }
        true
    }

    /// Asks before one is put to sleep that would lose something by it: what
    /// that is, and nothing else.
    fn ask_to_sleep(&mut self, view: View, route: Connection, id: u32, lost: Vec<Lost>) {
        // Another question came meanwhile, and is answered first.
        if self.confirmation.is_some() {
            return self.toast(view, None, awake_words(1), None);
        }
        let name = self.sleeper_name(&route, id);
        let lines = lost.iter().map(|lost| (tone(lost), lost.line(&name))).collect();
        let words = Words { card: "sleep card", cancel: "cancel", accept: "confirm" };
        let mut question = Question::new(words, format!("Put “{name}” to Sleep?"), lines, "Put to Sleep");
        // Words may stand there: a Return by habit loses none.
        if lost.contains(&Lost::Unseen) {
            question.hesitate();
        }
        self.set_aside();
        self.ask(view, confirm::Matter::Sleep { route, id, lost }, question);
        self.place();
    }

    /// The agents of a row of the list, by the computer it is of.
    pub(super) fn row_agents(&self, computer: &str, row: &Row) -> Vec<Sleeper> {
        let ids = match row {
            Row::Terminal(id) => vec![*id],
            Row::Workspace(workspace) => self.bar.as_ref().map(|bar| bar.agents_of(computer, workspace)).unwrap_or_default(),
        };
        ids.into_iter().map(|id| (computer.to_owned(), id)).collect()
    }

    pub(super) fn agents_in(&self, rows: &[(String, Row)]) -> Vec<Sleeper> {
        rows.iter().flat_map(|(computer, row)| self.row_agents(computer, row)).collect()
    }

    /// What can be done with agents now, and whether it is one alone. None
    /// where none of them can ever be put to sleep.
    fn can_sleep(&self, agents: &[Sleeper]) -> Option<(Can, bool)> {
        let stands = |agent: &Sleeper| Some((agent.clone(), self.list_of(&agent.0)?.1.sleep(agent.1)?));
        let stands: Vec<(Sleeper, (u32, &str))> = agents.iter().filter_map(stands).collect();
        let these = |which: &[u32]| stands.iter().filter(|(_, (sleep, _))| which.contains(sleep)).map(|(agent, _)| agent.clone()).collect::<Vec<_>>();
        let (can, asleep) = (these(&[asleep::CAN]), these(&[asleep::ASLEEP, asleep::NOT_WOKEN]));
        let why = stands.iter().find(|(_, (sleep, _))| *sleep == asleep::NOT_NOW).map(|(_, (_, why))| (*why).to_owned());
        let can = match why {
            _ if !can.is_empty() => Can::Sleep(can),
            _ if !asleep.is_empty() => Can::Wake(asleep),
            Some(why) => Can::Not(why),
            None if stands.is_empty() => return None,
            None => Can::Wakes,
        };
        Some((can, stands.len() == 1))
    }

    /// "Put to Sleep" in a menu, for the agents of `rows` rows of the list,
    /// or of a tab; "Wake" where they sleep. Where it cannot be done now the
    /// item says why, and where it never can there is none.
    pub(super) fn sleep_item(&self, menu: &mut Menu, agents: &[Sleeper], rows: usize) {
        let Some((can, alone)) = self.can_sleep(agents) else { return };
        let title = if rows > 1 { format!("Put {rows} Rows to Sleep") } else { "Put to Sleep".to_owned() };
        match can {
            Can::Sleep(agents) if rows > 1 => menu.add(title, Offer::Sleep(agents, false)),
            Can::Sleep(agents) => menu.keyed(title, Offer::Sleep(agents, alone), Command::Sleep),
            Can::Wake(agents) => menu.add(if rows > 1 && agents.len() > 1 { format!("Wake {} Agents", agents.len()) } else { "Wake".to_owned() }, Offer::Wake(agents)),
            Can::Wakes => {
                menu.add("Wake", Offer::Off);
                menu.off();
                menu.key("Waking…");
            }
            Can::Not(why) => {
                menu.add(title, Offer::Off);
                menu.off();
                if asleep::passes(&why) { menu.key(&why) } else { menu.line(&why) }
            }
        }
    }

    /// The agents of a computer that can be put to sleep, but the one in
    /// front in this window or in another: somebody is about to say something
    /// to it.
    fn quiet_agents(&self, computer: &str) -> Vec<Sleeper> {
        let Some((_, bar)) = self.list_of(computer) else { return Vec::new() };
        let front = bar.focus().filter(|_| computer == self.connection.name());
        let elsewhere = windows::fronts(computer);
        bar.quiet_agents().into_iter().filter(|id| Some(*id) != front && !elsewhere.contains(id)).map(|id| (computer.to_owned(), id)).collect()
    }

    /// "Put Quiet Agents to Sleep" in a computer's menu, where it has agents
    /// that can be: off while none of them is quiet.
    pub(super) fn quiet_item(&self, menu: &mut Menu, computer: &str) {
        if !self.list_of(computer).is_some_and(|(_, bar)| bar.knows_sleep()) {
            return;
        }
        let title = "Put Quiet Agents to Sleep";
        if self.quiet_agents(computer).is_empty() {
            menu.add(title, Offer::Off);
            menu.off();
        } else if computer == self.connection.name() {
            menu.keyed(title, Offer::SleepQuiet(computer.to_owned()), Command::SleepQuiet);
        } else {
            menu.add(title, Offer::SleepQuiet(computer.to_owned()));
        }
    }

    pub(super) fn sleep_quiet(&mut self, view: View, computer: &str) {
        let agents = self.quiet_agents(computer);
        if agents.is_empty() {
            return self.toast(view, None, NOBODY, None);
        }
        self.put_to_sleep(view, &agents, false);
    }

    /// "Put to Sleep" and "Put Quiet Agents to Sleep" of the menu bar: the
    /// first for the rows chosen, or else for the agent in front. It wakes
    /// nobody: one asleep already has its bar's words lit.
    pub(super) fn sleep_command(&mut self, view: View, command: Command) {
        if command == Command::SleepQuiet {
            let computer = self.connection.name().to_owned();
            return self.sleep_quiet(view, &computer);
        }
        let Some(bar) = &self.bar else { return };
        let rows = bar.picks().to_vec();
        let front = bar.focus();
        let agents = match &rows[..] {
            [] => front.map(|id| (self.connection.name().to_owned(), id)).into_iter().collect(),
            rows => self.agents_in(rows),
        };
        match self.can_sleep(&agents) {
            Some((Can::Sleep(agents), alone)) => {
                self.put_to_sleep(view, &agents, alone && rows.len() < 2);
                self.let_go_of_rows(view);
            }
            Some((Can::Not(why), _)) => self.toast_failed(view, asleep::why_awake(&why)),
            Some(_) if let Some(id) = front.filter(|_| rows.is_empty()) => self.light_sleeper(view, id),
            _ => self.toast(view, None, NOBODY, None),
        }
    }

    /// What was chosen for a menu's item is done, and chosen no more.
    pub(super) fn let_go_of_rows(&mut self, view: View) {
        if self.bar.as_mut().is_some_and(Bar::let_go) {
            view.request_frame();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(wide: i32, high: i32, phase: Phase, says: &str) -> Option<Placed> {
        Placed::new(Rect { x: 100, y: 50, width: wide, height: high }, 1., phase, says)
    }

    #[test]
    fn a_bar_lies_over_the_foot_and_gives_up_its_message_then_its_heading_and_never_its_button() {
        let whole = placed(900, 600, Phase::Asleep, "").unwrap();
        assert_eq!((whole.bar, whole.flat), (Rect { x: 100, y: 610, width: 900, height: 40 }, false));
        let button = whole.button.unwrap();
        assert_eq!((button.y - whole.bar.y, button.height, button.x + button.width), (6, 28, 1000 - 12));
        assert_eq!((whole.icon.x, whole.icon.width), (114, 16));
        let (heading, message) = (whole.heading.unwrap(), whole.message.unwrap());
        assert!(whole.icon.x + whole.icon.width < heading.x && heading.x + heading.width < message.x && message.x + message.width < button.x);
        // Under 360 points the message goes, under 200 the heading too.
        let narrow = placed(359, 600, Phase::Asleep, "").unwrap();
        assert!(narrow.message.is_none() && narrow.heading.is_some() && narrow.button.is_some());
        let bare = placed(199, 600, Phase::Asleep, "").unwrap();
        assert!(bare.message.is_none() && bare.heading.is_none() && bare.button.is_some_and(|r| r.x > bare.icon.x + bare.icon.width));
        // One on its way has no button, and so room for its word.
        let waking = placed(199, 600, Phase::Waking, "").unwrap();
        assert!(waking.heading.is_some() && waking.message.is_none() && waking.button.is_none());
        // A low one is as low as a line, and a lower one has none.
        let low = placed(900, 119, Phase::Asleep, "").unwrap();
        assert_eq!((low.bar.height, low.flat, low.button.unwrap().height), (28, true, 22));
        assert_eq!(placed(900, 120, Phase::Asleep, "").unwrap().bar.height, 40);
        assert!(placed(900, 60, Phase::Asleep, "").is_some() && placed(900, 59, Phase::Asleep, "").is_none());
    }

    #[test]
    fn a_bar_grows_with_the_text_and_cuts_its_message_first_and_then_its_heading() {
        let why = "Its conversation is gone, and so is all that was said in it over the last thirty days.";
        let usual = placed(500, 600, Phase::NotWoken, why).unwrap();
        let _held = Size::of(20).hold();
        let large = placed(500, 600, Phase::NotWoken, why).unwrap();
        assert_eq!(large.bar.height, 57);
        assert!(large.button.unwrap().width > usual.button.unwrap().width && large.icon.width > usual.icon.width);
        // What is left of each ends before the button.
        for bar in [&usual, &large] {
            let (heading, message, button) = (bar.heading.unwrap(), bar.message.unwrap(), bar.button.unwrap());
            assert!(heading.x + heading.width < message.x && message.x + message.width < button.x);
        }
        assert!(large.message.unwrap().width < usual.message.unwrap().width);
        // With no room for some of the message it goes, and the heading is
        // cut then: the button stays whole.
        let narrow = placed(240, 600, Phase::NotWoken, why).unwrap();
        assert!(narrow.message.is_none());
        assert_eq!(narrow.button.unwrap().width, large.button.unwrap().width);
        assert!(narrow.heading.is_none_or(|r| r.width < large.heading.unwrap().width));
    }

    #[test]
    fn what_came_of_it_is_told_in_one_sentence_or_two() {
        assert_eq!(slept_words("Fix the login", 1, 640 << 20, 0), "“Fix the login” is asleep. About 640 MB is free again.");
        assert_eq!(slept_words("", 9, (1 << 30) / 10 * 18, 3), "9 agents are asleep. About 1.8 GB is free again. 3 stay awake, because something would be lost.");
        assert_eq!(slept_words("Fix the login", 1, 0, 1), "“Fix the login” is asleep. 1 stays awake, because something would be lost.");
    }
}

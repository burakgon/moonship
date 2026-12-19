//! The bar at the bottom of the window: one quiet line, as wide as the
//! window, on its own ground, that says what is about the whole computer in
//! front and has no row in the list. At its start Computers and Settings,
//! as the Sidebar's foot had them; after the Sidebar's edge what each plan
//! of that computer has left; at its end how many of its agents can be
//! updated, how many development servers it runs, and a cup while it is
//! kept awake. A piece with nothing to say is not there.
use super::{
    card::Paint,
    glyphs::Style,
    icons::Icon,
    new_tab::{self, Profile, Told, Tone},
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::Theme,
};
use super::sidebar::foot_row::Button;
use crate::agents::Agent;
use std::time::{Duration, Instant};

/// Its height, in points.
pub const HEIGHT: f64 = 30.;
/// The side of a button in it.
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
const AFTER_NAME: f64 = 8.;
const AFTER_RING: f64 = 6.;
/// A window narrower than this, in points, has no chips at all.
const LEAST: f64 = 520.;

/// How long what the window asked will do when it becomes the key window
/// again, and how often it asks while it stays the key window.
pub const FRESH: Duration = Duration::from_secs(5 * 60);
pub const EVERY: Duration = Duration::from_secs(10 * 60);
/// How often the window looks for the servers of the computer in front
/// while it is the key window.
pub const LOOK: Duration = Duration::from_secs(30);
/// The cup's word.
const AWAKE: &str = "Awake";
/// The air round the cup's mark in its square.
const INSIDE: f64 = (SQUARE - 16.) / 2.;

/// What a profile of the computer in front has left, as a chip says it.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub id: String,
    pub agent: Agent,
    /// How a person calls it, and the name it was given: none for the agent
    /// as it is installed.
    pub title: String,
    pub name: String,
    /// What is left of the window its row on the start card shows, in whole
    /// percent, and its tone there.
    pub left: f32,
    pub tone: Tone,
    told: Told,
}

impl Plan {
    /// What it has left, in the words every place says it in, short:
    /// `12% left`, or `used up until 09:00`; when it starts anew is under
    /// the pointer.
    pub fn number(&self) -> String {
        match new_tab::shown_window(&self.told) {
            Some(window) => new_tab::left_short(window, super::agents::limits::now(), new_tab::offset()),
            None => format!("{}% left", self.left),
        }
    }

    /// How the chip calls it: its own name, or its agent's where it has
    /// none, so that every chip says whose it is.
    pub fn called(&self) -> &str {
        if self.name.is_empty() { self.agent.title() } else { &self.name }
    }

    /// Its name and what it has left, as the chip has them: `Work 12%
    /// left`, `Claude Code 80% left`.
    pub fn words(&self) -> String {
        format!("{} {}", self.called(), self.number())
    }

    /// What is told of it under the pointer: the start card's row in words,
    /// and every further window after it, each with when it starts anew.
    pub fn tip(&self, now: u64, offset: i64) -> String {
        format!("{}: {}", self.title, new_tab::tip_words(&self.told, now, offset))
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
pub fn plans(profiles: &[Profile], reading: impl Fn(&str) -> Option<Told>) -> Vec<Plan> {
    readings(profiles)
        .filter_map(|profile| {
            let told = reading(&profile.id)?;
            let (left, tone) = new_tab::left_of(new_tab::shown_window(&told)?);
            Some(Plan { id: profile.id.clone(), agent: profile.agent, title: profile.title.clone(), name: profile.name.clone(), left, tone, told })
        })
        .collect()
}

/// The word the seam says a tone in.
fn tone_word(tone: Tone) -> &'static str {
    match tone {
        Tone::Warning => "waiting",
        Tone::Error => "failed",
        Tone::Plain => "plain",
    }
}

/// Which chips stand, in the plans' order, and which go into the last one,
/// `+N`, in theirs: each is `widths` wide, `gap` from the next, and all
/// that stand, with `+N` where there is one, fit in `room`. Those with most
/// left go into `+N` first, of two alike the later one. `more` is how
/// wide `+N` is for N. Where not even `+N` fits, nothing stands.
pub fn fold(widths: &[i32], lefts: &[f32], room: i32, gap: i32, more: impl Fn(usize) -> i32) -> (Vec<usize>, Vec<usize>) {
    let mut standing: Vec<usize> = (0..widths.len()).collect();
    let mut order = standing.clone();
    order.sort_by(|&a, &b| lefts[b].total_cmp(&lefts[a]).then(b.cmp(&a)));
    let mut folded = Vec::new();
    let wide = |standing: &[usize], folded: usize| {
        let pieces = standing.len() + usize::from(folded > 0);
        let chips: i32 = standing.iter().map(|&at| widths[at]).sum::<i32>() + if folded > 0 { more(folded) } else { 0 };
        chips + gap * (pieces as i32 - 1).max(0)
    };
    for at in order {
        if wide(&standing, folded.len()) <= room {
            break;
        }
        standing.retain(|&one| one != at);
        folded.push(at);
    }
    if wide(&standing, folded.len()) > room {
        return (Vec::new(), Vec::new());
    }
    folded.sort_unstable();
    (standing, folded)
}

/// What the bar shows, as the window last told it, and where.
#[derive(Debug, Clone, PartialEq)]
pub struct Foot {
    /// Whether the window has it, as the settings say.
    pub on: bool,
    /// The computer in front, and what its plans have left.
    computer: String,
    plans: Vec<Plan>,
    /// What Update All would bring there, each program as the tip says
    /// it: `Codex 0.178.0 → 0.179.0`.
    updates: Vec<String>,
    /// Its development servers, each its tool and port, as last looked.
    servers: Vec<(&'static str, u16)>,
    /// While it is kept awake: whether it is this computer, whose cup has a
    /// menu; another's is a sign only.
    awake: Option<bool>,
    /// How many notifications of the computer in front are unread.
    unread: u32,
    laid: Laid,
}

impl Default for Foot {
    fn default() -> Self {
        Foot { on: true, computer: String::new(), plans: Vec::new(), updates: Vec::new(), servers: Vec::new(), awake: None, unread: 0, laid: Laid::default() }
    }
}

/// Where its pieces are, in pixels.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Laid {
    pub bar: Rect,
    /// Computers, with its word while the Sidebar stands beside the work
    /// and its sign alone while not, and Settings.
    pub computers: Rect,
    pub words: bool,
    pub settings: Rect,
    /// The row of buttons the list's foot has, Computers and Settings too.
    pub row: Vec<(Rect, Button)>,
    /// The chips that stand, by their place among the plans, and the last
    /// one, with those that do not.
    pub chips: Vec<(usize, Rect)>,
    pub more: Option<(Rect, Vec<usize>)>,
    /// At its end: how many updates, how many servers, and the cup.
    pub updates: Option<Rect>,
    pub servers: Option<Rect>,
    pub awake: Option<Rect>,
}

/// A piece of the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece {
    Computers,
    Settings,
    /// Another button of the list's foot: the bell, Issues, Scheduled Tasks.
    Row(Button),
    Plan(usize),
    More,
    Updates,
    Servers,
    Awake,
}

impl Foot {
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

    /// The servers of the computer in front, and whether it is kept awake,
    /// and if so whether it is this one: whether that changes what it shows.
    pub fn tell_end(&mut self, servers: Option<Vec<(&'static str, u16)>>, awake: Option<bool>) -> bool {
        let servers = servers.unwrap_or_else(|| self.servers.clone());
        if self.servers == servers && self.awake == awake {
            return false;
        }
        (self.servers, self.awake) = (servers, awake);
        true
    }

    /// How many notifications of the computer in front are unread: whether
    /// that changes what it shows.
    pub fn tell_unread(&mut self, unread: u32) -> bool {
        std::mem::replace(&mut self.unread, unread) != unread
    }

    /// What Update All would bring on the computer in front, as the Agents
    /// card counts it: whether that changes what it shows.
    pub fn tell_updates(&mut self, updates: Vec<String>) -> bool {
        if self.updates == updates {
            return false;
        }
        self.updates = updates;
        true
    }

    /// What its end says of the updates: `2 updates`.
    fn updates_word(&self) -> String {
        match self.updates.len() {
            1 => "1 update".into(),
            n => format!("{n} updates"),
        }
    }

    /// What each update would change, the first three: `Codex 0.178.0 →
    /// 0.179.0, Pi 1.9.0 → 1.10.0`.
    fn updates_tip(&self) -> String {
        let mut said: Vec<&str> = self.updates.iter().take(3).map(String::as_str).collect();
        if self.updates.len() > 3 {
            said.push("…");
        }
        said.join(", ")
    }

    /// What its end says of the servers: `3 servers`.
    fn servers_word(&self) -> String {
        match self.servers.len() {
            1 => "1 server".into(),
            n => format!("{n} servers"),
        }
    }

    /// Whether the cup is a button: this computer's, whose setting it
    /// changes.
    pub fn awake_here(&self) -> bool {
        self.awake == Some(true)
    }

    /// Lays it out along the bottom of a window `size` pixels, `scale` to a
    /// point, the Sidebar `side` pixels wide where it stands beside the
    /// work.
    pub fn lay_out(&mut self, size: (usize, usize), scale: f64, side: Option<i32>) {
        let px = |n: f64| (n * scale).round() as i32;
        let (width, height) = (size.0 as i32, size.1 as i32);
        let bar = Rect { x: 0, y: (height - px(HEIGHT)).max(0), width, height: px(HEIGHT).min(height) };
        let square = px(SQUARE);
        let y = bar.y + (bar.height - square) / 2;
        // The row of buttons of the list's foot, from where Computers' sign
        // was; Settings where the Sidebar's foot had it while that stands
        // beside the work, else after the others.
        let first = Rect { x: px(28.) - square / 2, y, width: square, height: square };
        let row = match side {
            Some(side) => super::sidebar::foot_row::lay_out(first, px(4.), Some(Rect { x: side - px(25.) - square / 2, ..first })),
            None => super::sidebar::foot_row::lay_out(first, px(4.), None),
        };
        let find = |button| row.iter().find(|(_, b)| *b == button).map_or(first, |(r, _)| *r);
        let (computers, settings) = (find(Button::Computers), find(Button::Settings));
        let start = match side {
            Some(side) => side + px(AIR),
            None => row.iter().map(|(r, _)| r.x + r.width).max().unwrap_or(0) + px(AIR),
        };
        let mut laid = Laid { bar, computers, words: side.is_some(), settings, row, chips: Vec::new(), more: None, updates: None, servers: None, awake: None };
        let wide = |text: &str| (Style::Note.wide(text) * scale).ceil() as i32;
        let number = |text: &str| (Style::Figure.wide(text) * scale).ceil() as i32;
        // From the window's edge back: the cup, the servers, then the
        // updates, each where it fits after the buttons; the chips end the
        // gap before them.
        let mut end = width - px(AIR);
        // The cup and its word, as a person reads it at a glance (0.30).
        let awake_w = wide(AWAKE);
        if self.awake.is_some() && end - awake_w - px(4.) - square + px(INSIDE) >= start {
            let x = end - awake_w - px(4.) - (square - px(INSIDE));
            let cup = Rect { x, y, width: end + px(PAD) - x, height: square };
            laid.awake = Some(cup);
            end = cup.x + px(INSIDE) - px(GAP);
        }
        if !self.servers.is_empty() && end - wide(&self.servers_word()) >= start {
            let words = wide(&self.servers_word());
            let servers = Rect { x: end - words - px(PAD), y, width: words + px(2. * PAD), height: square };
            laid.servers = Some(servers);
            end = servers.x + px(PAD) - px(GAP);
        }
        if !self.updates.is_empty() && end - wide(&self.updates_word()) >= start {
            let words = wide(&self.updates_word());
            let updates = Rect { x: end - words - px(PAD), y, width: words + px(2. * PAD), height: square };
            laid.updates = Some(updates);
            end = updates.x + px(PAD) - px(GAP);
        }
        if f64::from(width) >= LEAST * scale && !self.plans.is_empty() {
            let chip = |plan: &Plan| {
                let name = wide(plan.called()) + px(AFTER_NAME);
                px(PAD + MARK + AFTER_MARK + RING + AFTER_RING + PAD) + name + number(&plan.number())
            };
            let more = |folded: usize| px(2. * PAD) + wide(&format!("+{folded}"));
            let widths: Vec<i32> = self.plans.iter().map(chip).collect();
            let lefts: Vec<f32> = self.plans.iter().map(|plan| plan.left).collect();
            // From the first words to the last, the chips' own air outside.
            let (from, to) = (start - px(PAD), end + px(PAD));
            let (standing, folded) = fold(&widths, &lefts, to - from, px(GAP - 2. * PAD), more);
            let mut x = from;
            for at in standing {
                laid.chips.push((at, Rect { x, y, width: widths[at], height: square }));
                x += widths[at] + px(GAP - 2. * PAD);
            }
            if !folded.is_empty() {
                laid.more = Some((Rect { x, y, width: more(folded.len()), height: square }, folded));
            }
        }
        self.laid = laid;
    }

    #[cfg(test)]
    pub fn laid(&self) -> &Laid {
        &self.laid
    }

    /// Where the cup is, for its menu to go under.
    pub fn cup(&self) -> Option<Rect> {
        self.laid.awake.filter(|_| self.on)
    }

    /// The piece at a pixel of the window.
    pub fn at(&self, x: f64, y: f64) -> Option<Piece> {
        let laid = &self.laid;
        if !self.on || !laid.bar.contains(x, y) {
            return None;
        }
        let chip = laid.chips.iter().find(|(_, r)| r.contains(x, y)).map(|&(at, _)| Piece::Plan(at));
        let pieces = laid
            .row
            .iter()
            .map(|&(r, button)| {
                let piece = match button {
                    Button::Computers => Piece::Computers,
                    Button::Settings => Piece::Settings,
                    other => Piece::Row(other),
                };
                (r, piece)
            })
            .collect::<Vec<_>>()
            .into_iter()
            .chain(laid.more.as_ref().map(|(r, _)| (*r, Piece::More)))
            .chain(laid.updates.map(|r| (r, Piece::Updates)))
            .chain(laid.servers.map(|r| (r, Piece::Servers)))
            .chain(laid.awake.map(|r| (r, Piece::Awake)));
        chip.or_else(|| pieces.into_iter().find(|(r, _)| r.contains(x, y)).map(|(_, piece)| piece))
    }

    /// What is told of a chip under the pointer: the start card's row in
    /// words; and of `+N`, that of each in it, a line each.
    pub fn tip(&self, piece: Piece) -> Option<String> {
        let (now, offset) = (new_tab::now(), new_tab::offset());
        match piece {
            Piece::Plan(at) => Some(self.plans.get(at)?.tip(now, offset)),
            Piece::More => {
                let (_, folded) = self.laid.more.as_ref()?;
                Some(folded.iter().filter_map(|&at| self.plans.get(at)).map(|plan| plan.tip(now, offset)).collect::<Vec<_>>().join("\n"))
            }
            Piece::Updates => Some(self.updates_tip()),
            Piece::Servers => Some(self.servers.iter().map(|(tool, port)| format!("{tool} on {port}")).collect::<Vec<_>>().join(", ")),
            Piece::Awake if self.awake_here() => Some("Kept awake while agents work".into()),
            Piece::Awake => Some(format!("{} is kept awake while its agents work", self.computer)),
            Piece::Computers => Some(Button::Computers.tip(self.unread)),
            Piece::Settings => Some(Button::Settings.tip(self.unread)),
            Piece::Row(button) => Some(button.tip(self.unread)),
        }
    }

    /// Draws it on the window's own ground: no card, no border, no line
    /// above it. `over` is the piece under the pointer.
    pub fn marks(&self, over: Option<Piece>, theme: &Theme, marks: &mut Vec<Mark<'_>>, scale: f64) {
        if !self.on {
            return;
        }
        let c = &theme.chrome;
        let laid = &self.laid;
        let mut p = Paint { marks, scale };
        let quiet = |piece: Piece| if over == Some(piece) { c.label } else { c.secondary };
        for &(r, button) in &laid.row {
            let piece = match button {
                Button::Computers => Piece::Computers,
                Button::Settings => Piece::Settings,
                other => Piece::Row(other),
            };
            super::sidebar::foot_row::draw(&mut p, r, button, over == Some(piece), self.unread, theme);
        }
        for &(at, r) in &laid.chips {
            let Some(plan) = self.plans.get(at) else { continue };
            let piece = Piece::Plan(at);
            if over == Some(piece) {
                p.fill(r, 8., c.hover);
            }
            let ink = quiet(piece);
            let mut x = r.x + p.px(PAD);
            let tile = Rect { x, y: r.y + (r.height - p.px(MARK)) / 2, width: p.px(MARK), height: p.px(MARK) };
            super::marks::tile(&mut p, tile, Some(plan.agent), theme);
            x += p.px(MARK + AFTER_MARK);
            {
                let wide = (Style::Note.wide(plan.called()) * scale).ceil() as i32;
                p.text(Rect { x, width: wide + 1, ..r }, plan.called(), Style::Note, Align::Start, ink);
                x += wide + p.px(AFTER_NAME);
            }
            // A plan used up is no failure: in the waiting colour.
            let tone = if plan.tone == Tone::Error { Tone::Warning } else { plan.tone };
            let ring = Rect { x, y: r.y + (r.height - p.px(RING)) / 2, width: p.px(RING), height: p.px(RING) };
            super::marks::ring(&mut p, ring, plan.left / 100., tone, theme);
            x += p.px(RING + AFTER_RING);
            let number = if tone == Tone::Plain { ink } else { new_tab::ink(tone, theme) };
            p.text(Rect { x, width: r.x + r.width - x, ..r }, &plan.number(), Style::Figure, Align::Start, number);
        }
        if let Some((r, folded)) = &laid.more {
            if over == Some(Piece::More) {
                p.fill(*r, 8., c.hover);
            }
            p.text(*r, &format!("+{}", folded.len()), Style::Note, Align::Center, quiet(Piece::More));
        }
        for (r, piece, words) in [(laid.updates, Piece::Updates, self.updates_word()), (laid.servers, Piece::Servers, self.servers_word())] {
            let Some(r) = r else { continue };
            if over == Some(piece) {
                p.fill(r, 8., c.hover);
            }
            p.text(r, &words, Style::Note, Align::Center, quiet(piece));
        }
        if let Some(r) = laid.awake {
            // Another computer's is a sign, which lights for nothing.
            let lit = over == Some(Piece::Awake) && self.awake_here();
            if lit {
                p.fill(r, 8., c.hover);
            }
            let ink = if lit { c.label } else { c.secondary };
            let square = p.px(SQUARE);
            p.icon(Rect { width: square, ..r }, Icon::Cup, ink);
            let x = r.x + square - p.px(INSIDE) + p.px(4.);
            p.text(Rect { x, width: r.x + r.width - x, ..r }, AWAKE, Style::Note, Align::Start, ink);
        }
    }

    /// Where a button of its row stands.
    pub fn button(&self, button: Button) -> Option<Rect> {
        self.laid.row.iter().find(|(_, b)| *b == button).map(|(r, _)| *r).filter(|_| self.on)
    }

    /// Where the chip of the plan at `at` stands, and `+N`.
    pub fn chip(&self, at: usize) -> Option<Rect> {
        self.laid.chips.iter().find(|(plan, _)| *plan == at).map(|(_, r)| *r)
    }
    pub fn more_chip(&self) -> Option<Rect> {
        self.laid.more.as_ref().map(|(r, _)| *r)
    }
    /// Every chip, `+N` too.
    pub fn chips(&self) -> Vec<Rect> {
        self.laid.chips.iter().map(|(_, r)| *r).chain(self.more_chip()).collect()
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
    /// read it: Computers and Settings as the Sidebar's foot named them.
    pub fn describe(&self, out: &mut String) {
        use std::fmt::Write as _;
        if !self.on {
            return;
        }
        let laid = &self.laid;
        let _ = writeln!(out, "foot bar {}", laid.bar);
        for &(r, button) in &laid.row {
            let words = match button {
                Button::Bell => format!("Notifications {}", self.unread),
                Button::Computers => "Computers".to_owned(),
                other => other.tip(0).split(" (").next().unwrap_or_default().to_owned(),
            };
            let _ = writeln!(out, "button {} {r} {words}", button.word());
        }
        for &(at, r) in &laid.chips {
            if let Some(plan) = self.plans.get(at) {
                let _ = writeln!(out, "foot-plan {}.{} {r} {} {}", self.computer, plan.id, tone_word(plan.tone), plan.words());
            }
        }
        if let Some((r, folded)) = &laid.more {
            let _ = writeln!(out, "foot-more more {r} +{}", folded.len());
        }
        if let Some(r) = laid.updates {
            let _ = writeln!(out, "foot-updates updates {r} {} {}", self.updates.len(), self.updates_tip());
        }
        if let Some(r) = laid.servers {
            let _ = writeln!(out, "foot-servers servers {r} {}", self.servers_word());
        }
        if let Some(r) = laid.awake {
            let _ = writeln!(out, "foot-awake awake {r} {}", if self.awake_here() { "button" } else { "sign" });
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
    /// left: never while it is not the key window, nor of no profile. It
    /// asks as it becomes the key window where it last asked more than
    /// `FRESH` ago, when another computer is in front or it has other
    /// profiles, and every `EVERY` while it stays the key window. A wake
    /// may come a little early.
    pub fn due(&self, key: bool, became_key: bool, computer: &str, ids: &[String], now: Instant) -> bool {
        if !key || ids.is_empty() {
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

    /// How long until the window is to be woken to ask again, while it is
    /// the key window and no wake for that is on its way.
    pub fn wake_in(&mut self, key: bool, now: Instant) -> Option<Duration> {
        let (.., at) = self.last.as_ref().filter(|_| key)?;
        if self.woken.is_some_and(|woken| woken > now) {
            return None;
        }
        let due = *at + EVERY;
        self.woken = Some(due);
        Some(due.saturating_duration_since(now))
    }
}

/// The Terminals that update agents on the computer in front, as the
/// window last saw them, and those that ended since: each counts as still
/// updating until the versions there were asked anew and have come, so
/// that the bar never counts again what the update just brought. They are
/// asked only while the window is the key window.
#[derive(Debug, Default)]
pub struct Updates {
    computer: String,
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
    /// Takes the names of the update Terminals that run on `computer` now:
    /// whether the versions there are to be asked anew, which is then
    /// taken to be done. `read_since` tells whether what was asked from
    /// then on has come.
    pub fn tell(&mut self, computer: &str, running: Vec<String>, key: bool, now: Instant, read_since: impl Fn(Instant) -> bool) -> bool {
        if self.computer != computer {
            *self = Updates { computer: computer.to_owned(), ..Updates::default() };
        }
        self.ended.retain(|&(_, since)| !since.is_some_and(&read_since));
        let ended: Vec<String> = self.running.iter().filter(|name| !running.contains(name)).cloned().collect();
        self.ended.extend(ended.into_iter().map(|name| (name, None)));
        self.running = running;
        let due = key && self.ended.iter().any(|(_, since)| since.is_none());
        if due {
            self.ended.iter_mut().filter(|(_, since)| since.is_none()).for_each(|(_, since)| *since = Some(now));
        }
        due
    }

    /// Follows the update Terminal `id` this window opened on `computer`
    /// for `name`, by its number: it counts as running until a list says
    /// it ended, however soon that was.
    pub fn follow(&mut self, computer: &str, id: u32, name: String, now: Instant) {
        if self.computer != computer {
            *self = Updates { computer: computer.to_owned(), ..Updates::default() };
        }
        self.followed.push((id, name, false, now));
    }

    /// What the Terminals followed on `computer` update, while they run.
    pub fn followed(&self, computer: &str) -> Vec<String> {
        self.followed.iter().filter(|_| self.computer == computer).map(|(_, name, ..)| name.clone()).collect()
    }

    /// What those followed on `computer` update that still run, as
    /// `ended` tells each by its number (none where the list has it not
    /// yet): one the list never had counts as running for `FIND_WITHIN`.
    /// One that ended is followed no more, and counts as one that ended
    /// also where the window never saw it run.
    pub fn following(&mut self, computer: &str, ended: impl Fn(u32) -> Option<bool>, now: Instant) -> Vec<String> {
        if self.computer != computer {
            return Vec::new();
        }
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
/// as it becomes the key window, and every `LOOK` while it stays it; never
/// while it is not.
#[derive(Debug, Default)]
pub struct Looking {
    last: Option<(String, Instant)>,
    woken: Option<Instant>,
}

impl Looking {
    pub fn due(&self, key: bool, became_key: bool, computer: &str, now: Instant) -> bool {
        if !key {
            return false;
        }
        let Some((looked_at, at)) = &self.last else { return true };
        let since = now.saturating_duration_since(*at) + Duration::from_secs(1);
        looked_at != computer || became_key || since >= LOOK
    }

    pub fn looked(&mut self, computer: &str, now: Instant) {
        self.last = Some((computer.to_owned(), now));
    }

    /// How long until the window is to be woken to look again, while it is
    /// the key window and no wake for that is on its way: never at once,
    /// where a look that was due did not start, as while its computer is
    /// away, or one still goes on.
    pub fn wake_in(&mut self, key: bool, now: Instant) -> Option<Duration> {
        let (_, at) = self.last.as_ref().filter(|_| key)?;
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

    fn left(windows: &[(Kind, &str, f32)], show: Option<usize>) -> Told {
        let windows = windows.iter().map(|&(kind, scope, used)| Window { kind, scope: scope.into(), used, resets: None, binds: false }).collect();
        Told::Left(Usage { plan: "Max".into(), windows }, show)
    }

    #[test]
    fn a_chip_says_what_is_left_of_the_window_the_start_card_shows_in_its_tone() {
        let profiles = [
            profile("claude", Agent::Claude, ""),
            profile("claude@work", Agent::Claude, "Work"),
            profile("claude@away", Agent::Claude, "Away"),
            profile("codex", Agent::Codex, ""),
            profile("codex@spare", Agent::Codex, "Spare"),
            profile("agy", Agent::Antigravity, ""),
            profile("opencode", Agent::OpenCode, ""),
        ];
        let reading = |id: &str| match id {
            "claude" => Some(left(&[(Kind::Week, "", 88.2), (Kind::Week, "Opus", 41.)], Some(0))),
            "claude@work" => Some(left(&[(Kind::Week, "", 19.), (Kind::Week, "Opus", 41.)], Some(0))),
            "claude@away" => Some(Told::Problem(crate::usage::Problem::SignedOut)),
            "codex" => Some(left(&[(Kind::Week, "", 100.)], Some(0))),
            // No window to show, and nothing read yet.
            "codex@spare" => Some(left(&[(Kind::Week, "", 10.)], None)),
            "agy" => Some(Told::Problem(crate::usage::Problem::Failed("Could not read it.".into()))),
            _ => None,
        };
        let plans = plans(&profiles, reading);
        let said: Vec<_> = plans.iter().map(|plan| (plan.id.as_str(), plan.words(), tone_word(plan.tone))).collect();
        assert_eq!(said, [("claude", "Claude Code 11% left".into(), "waiting"), ("claude@work", "Work 81% left".into(), "plain"), ("codex", "Codex used up".into(), "failed")]);
        // As its row on the start card says it, every window after it.
        assert_eq!(plans[1].tip(0, 0), "Claude Code · Work: Week 81% left · Opus week 59% left");
        assert_eq!(plans[2].tip(0, 0), "Codex: Week used up");
        // When a window starts anew is told however much is left: once for
        // windows that start anew together, each where they do not.
        // Thursday 2026-12-17 12:00 UTC, in a zone three hours east.
        let (now, east) = (1_797_508_800, 3 * 3600);
        let window = |scope: &str, used: f32, resets: u64| Window { kind: Kind::Week, scope: scope.into(), used, resets: Some(now + resets * 3600), binds: false };
        let told = |windows: Vec<Window>| Told::Left(Usage { plan: "Max".into(), windows }, Some(0));
        let work = super::plans(&profiles[1..2], |_| Some(told(vec![window("", 19., 30), window("Opus", 41., 30)]))).remove(0);
        assert_eq!(work.tip(now, east), "Claude Code · Work: Week 81% left · Opus week 59% left · resets Fri 21:00");
        let apart = super::plans(&profiles[1..2], |_| Some(told(vec![window("", 19., 30), window("Opus", 41., 54)]))).remove(0);
        assert_eq!(apart.tip(now, east), "Claude Code · Work: Week 81% left · resets Fri 21:00 · Opus week 59% left · resets Sat 21:00");
        // At 25 left it is plain, under it the warning's.
        let quarter = plans_of(left(&[(Kind::Week, "", 75.)], Some(0)));
        let under = plans_of(left(&[(Kind::Week, "", 75.5)], Some(0)));
        assert_eq!((quarter.number(), quarter.tone, under.number(), under.tone), ("25% left".into(), Tone::Plain, "24% left".into(), Tone::Warning));
        // A whole window used is red, and a moment before it not yet.
        let almost = plans_of(left(&[(Kind::Week, "", 99.5)], Some(0)));
        assert_eq!((almost.number(), almost.tone), ("0% left".into(), Tone::Warning));
    }

    #[test]
    fn a_reading_two_profiles_share_is_one_chip_named_by_the_profile_it_is_first_of() {
        let of = |id: &str, name: &str, usage_of: &str| Profile { usage_of: usage_of.into(), ..profile(id, Agent::Claude, name) };
        let profiles = [of("claude", "", "claude"), of("claude@work", "Work", "claude@work"), of("claude@nightly", "Nightly", "claude@work"), of("claude@spare", "Spare", "claude")];
        let reading = |_: &str| Some(left(&[(Kind::Week, "", 40.)], Some(0)));
        let ids = |plans: Vec<Plan>| plans.into_iter().map(|plan| (plan.words(), plan.id)).map(|(words, id)| (id, words)).collect::<Vec<_>>();
        assert_eq!(ids(plans(&profiles, reading)), [("claude".into(), "Claude Code 60% left".into()), ("claude@work".into(), "Work 60% left".into())]);
        // A computer of before tells no reading's first: each is its own,
        // as is one whose first is not among those told.
        let before = [of("claude", "", ""), of("claude@work", "Work", ""), of("claude@nightly", "Nightly", "claude@gone")];
        assert_eq!(ids(plans(&before, reading)).len(), 3);
    }

    fn plans_of(told: Told) -> Plan {
        plans(&[profile("claude", Agent::Claude, "")], |_| Some(told.clone())).remove(0)
    }

    #[test]
    fn chips_that_do_not_fit_go_into_the_last_one_those_with_most_left_first() {
        let more = |n: usize| if n < 10 { 20 } else { 26 };
        // All fit.
        assert_eq!(fold(&[50, 50, 50], &[10., 80., 40.], 160, 5, more), (vec![0, 1, 2], vec![]));
        // One goes, the one with most left, and +1 takes its place.
        assert_eq!(fold(&[50, 50, 50], &[10., 80., 40.], 159, 5, more), (vec![0, 2], vec![1]));
        // Two go; those that stand keep their order.
        assert_eq!(fold(&[50, 50, 50], &[10., 80., 40.], 100, 5, more), (vec![0], vec![1, 2]));
        // Of two alike, the later one first.
        assert_eq!(fold(&[50, 50, 50], &[40., 10., 40.], 130, 5, more), (vec![0, 1], vec![2]));
        // Nothing stands but +3, and where not even that fits, nothing.
        assert_eq!(fold(&[50, 50, 50], &[10., 80., 40.], 30, 5, more), (vec![], vec![0, 1, 2]));
        assert_eq!(fold(&[50, 50, 50], &[10., 80., 40.], 10, 5, more), (vec![], vec![]));
        assert_eq!(fold(&[], &[], 0, 5, more), (vec![], vec![]));
    }

    #[test]
    fn the_buttons_stand_where_the_sidebars_foot_had_them_and_the_chips_after_its_edge() {
        let mut foot = Foot::default();
        let profiles: Vec<_> = (0..8).map(|n| profile(&format!("claude@{n}"), Agent::Claude, &format!("Account {n}"))).collect();
        assert!(foot.tell("local", plans(&profiles, |id| Some(left(&[(Kind::Week, "", if id.ends_with('3') { 90. } else { 40. })], Some(0))))));
        assert!(!foot.tell("local", foot.plans.clone()));
        foot.lay_out((1000, 800), 1., Some(284));
        let laid = foot.laid().clone();
        assert_eq!(laid.bar, Rect { x: 0, y: 770, width: 1000, height: 30 });
        // Centred on the bar's line, the square where the old one was.
        assert_eq!(laid.settings, Rect { x: 284 - 38, y: 772, width: 26, height: 26 });
        assert_eq!(laid.computers, Rect { x: 15, y: 772, width: 26, height: 26 });
        // The first words 12 points after the Sidebar's edge, the next 14
        // after the last.
        let (first, second) = (laid.chips[0].1, laid.chips[1].1);
        assert_eq!((first.x + 7, second.x + 7 - (first.x + first.width - 7)), (284 + 12, 14));
        // Not all fit: the one with least left stands, and the last chip
        // ends 12 points before the window's.
        let (more, folded) = laid.more.clone().unwrap();
        assert!(laid.chips.iter().any(|&(at, _)| at == 3) && !folded.contains(&3), "{laid:?}");
        assert!(more.x + more.width - 7 <= 1000 - 12 && laid.chips.len() + folded.len() == 8);
        assert_eq!(foot.at(f64::from(first.x + 2), 785.), Some(Piece::Plan(laid.chips[0].0)));
        assert_eq!(foot.at(f64::from(more.x + 2), 785.), Some(Piece::More));
        assert_eq!(foot.at(20., 785.), Some(Piece::Computers));
        assert_eq!(foot.at(20., 760.), None);
        assert_eq!(foot.tip(Piece::More).unwrap().lines().count(), folded.len());
        // With the Sidebar put away, Computers is its sign alone, Settings
        // after Issues, Scheduled Tasks and the bell, each 4 points from the
        // next, and the chips after them all.
        foot.lay_out((1280, 800), 1., None);
        let laid = foot.laid();
        assert!(!laid.words && laid.computers.width == 26 && laid.settings.x == laid.computers.x + 4 * 30);
        let xs: Vec<i32> = laid.row.iter().map(|(r, _)| r.x).collect();
        assert_eq!(xs, [15, 45, 75, 105, 135]);
        assert_eq!(laid.chips[0].1.x + 7, laid.settings.x + 26 + 12);
        // A narrow window has none; one that is off has nothing.
        foot.lay_out((519, 800), 1., None);
        assert!(foot.laid().chips.is_empty() && foot.laid().more.is_none());
        foot.lay_out((1040, 1600), 2., None);
        assert!(!foot.laid().chips.is_empty());
        foot.on = false;
        assert_eq!(foot.at(20., 785.), None);
        let mut said = String::new();
        foot.describe(&mut said);
        assert!(said.is_empty());
    }

    #[test]
    fn the_servers_and_the_cup_stand_at_the_bars_end_and_the_chips_end_before_them() {
        let mut foot = Foot::default();
        let profiles: Vec<_> = (0..8).map(|n| profile(&format!("claude@{n}"), Agent::Claude, &format!("Account {n}"))).collect();
        let readings = |id: &str| Some(left(&[(Kind::Week, "", if id.ends_with('3') { 90. } else { 40. })], Some(0)));
        foot.tell("local", plans(&profiles, readings));
        foot.lay_out((1000, 800), 1., Some(284));
        let before = foot.laid().clone();
        assert!(before.servers.is_none() && before.awake.is_none());
        assert!(foot.tell_end(Some(vec![("Vite", 5173), ("Python", 8000)]), Some(true)));
        // A look under way keeps the number as it was.
        assert!(!foot.tell_end(None, Some(true)));
        foot.lay_out((1000, 800), 1., Some(284));
        let laid = foot.laid().clone();
        let (servers, cup) = (laid.servers.unwrap(), laid.awake.unwrap());
        // The cup's mark ends 12 points before the window's edge, the
        // servers' words 14 before the cup's mark, and the last chip 14
        // before those.
        // Its word ends where the bar's air begins, the chip's own after it.
        assert_eq!((cup.x + cup.width, cup.y, cup.height), (1000 - 12 + 7, 772, 26));
        assert_eq!(servers.x + servers.width - 7, cup.x + 5 - 14);
        let (last, _) = laid.more.clone().unwrap();
        assert!(last.x + last.width - 7 <= servers.x + 7 - 14, "{laid:?}");
        // Chips that say what is left in words fold sooner: never more stand.
        assert!(laid.chips.len() <= before.chips.len());
        assert_eq!(foot.at(f64::from(cup.x + 2), 785.), Some(Piece::Awake));
        assert_eq!(foot.at(f64::from(servers.x + 2), 785.), Some(Piece::Servers));
        assert_eq!(foot.tip(Piece::Servers).unwrap(), "Vite on 5173, Python on 8000");
        assert_eq!(foot.tip(Piece::Awake).unwrap(), "Kept awake while agents work");
        let mut said = String::new();
        foot.describe(&mut said);
        assert!(said.contains(&format!("\nfoot-servers servers {servers} 2 servers\nfoot-awake awake {cup} button\n")), "{said}");
        // Another computer in front: none of this one's servers, and its cup
        // a sign that says whose it is.
        foot.tell("studio", Vec::new());
        assert!(foot.tell_end(None, Some(false)));
        foot.lay_out((1000, 800), 1., Some(284));
        assert!(foot.laid().servers.is_none() && !foot.awake_here());
        assert_eq!(foot.tip(Piece::Awake).unwrap(), "studio is kept awake while its agents work");
        assert!(foot.tell_end(Some(vec![("Node.js", 3000)]), Some(false)));
        foot.lay_out((1000, 800), 1., Some(284));
        let mut said = String::new();
        foot.describe(&mut said);
        assert!(said.contains(" 1 server\nfoot-awake awake ") && said.ends_with(" sign\n"), "{said}");
        // Not kept awake: the servers stand at the end.
        foot.tell_end(None, None);
        foot.lay_out((1000, 800), 1., Some(284));
        let laid = foot.laid();
        assert!(laid.awake.is_none() && laid.servers.unwrap().x + laid.servers.unwrap().width - 7 == 1000 - 12);
        // Where nothing but the buttons fits, nothing stands after them.
        foot.tell_end(None, Some(false));
        foot.lay_out((60, 800), 1., None);
        assert!(foot.laid().servers.is_none() && foot.laid().awake.is_none());
    }

    #[test]
    fn the_updates_stand_before_the_servers_and_go_before_them_as_the_window_narrows() {
        let mut foot = Foot::default();
        let profiles: Vec<_> = (0..3).map(|n| profile(&format!("claude@{n}"), Agent::Claude, &format!("Account {n}"))).collect();
        foot.tell("local", plans(&profiles, |_| Some(left(&[(Kind::Week, "", 40.)], Some(0)))));
        foot.tell_end(Some(vec![("Vite", 5173), ("Python", 8000)]), Some(true));
        assert!(foot.tell_updates(vec!["Codex 0.178.0 → 0.179.0".into(), "Pi 1.9.0 → 1.10.0".into()]));
        assert!(!foot.tell_updates(vec!["Codex 0.178.0 → 0.179.0".into(), "Pi 1.9.0 → 1.10.0".into()]));
        foot.lay_out((1400, 800), 1., Some(284));
        let laid = foot.laid().clone();
        let (updates, servers) = (laid.updates.unwrap(), laid.servers.unwrap());
        assert_eq!(foot.updates_word(), "2 updates");
        // As far before the servers' words as those are before the cup, and
        // the chips all standing before them.
        assert_eq!(updates.x + updates.width - 7, servers.x + 7 - 14);
        assert!(laid.more.is_none() && laid.chips.len() == 3);
        let (_, chip) = laid.chips[2];
        assert!(chip.x + chip.width - 7 <= updates.x + 7 - 14, "{laid:?}");
        assert_eq!(foot.at(f64::from(updates.x + 2), 785.), Some(Piece::Updates));
        assert_eq!(foot.tip(Piece::Updates).unwrap(), "Codex 0.178.0 → 0.179.0, Pi 1.9.0 → 1.10.0");
        let mut said = String::new();
        foot.describe(&mut said);
        assert!(said.contains(&format!("\nfoot-updates updates {updates} 2 Codex 0.178.0 → 0.179.0, Pi 1.9.0 → 1.10.0\nfoot-servers servers ")), "{said}");
        // One says so, and more than three are cut.
        foot.tell_updates(vec!["Codex 0.178.0 → 0.179.0".into()]);
        foot.lay_out((1400, 800), 1., Some(284));
        assert!(said_of(&foot).contains(" 1 Codex 0.178.0 → 0.179.0\n"));
        assert_eq!(foot.updates_word(), "1 update");
        let four: Vec<String> = ["A 1.0.0 → 1.0.1", "B 1.0.0 → 1.0.1", "C 1.0.0 → 1.0.1", "D 1.0.0 → 1.0.1"].map(String::from).to_vec();
        foot.tell_updates(four);
        assert_eq!(foot.tip(Piece::Updates).unwrap(), "A 1.0.0 → 1.0.1, B 1.0.0 → 1.0.1, C 1.0.0 → 1.0.1, …");
        foot.tell_updates(vec!["Codex 0.178.0 → 0.179.0".into(), "Pi 1.9.0 → 1.10.0".into()]);
        // Narrower: the chips fold first, then the updates go, then the
        // servers; the buttons and the cup stay last.
        let widths = |foot: &mut Foot, width: usize| {
            foot.lay_out((width, 800), 1., None);
            let laid = foot.laid();
            (laid.chips.len() + laid.more.as_ref().map_or(0, |_| 1), laid.updates.is_some(), laid.servers.is_some(), laid.awake.is_some())
        };
        let seen: Vec<_> = (60..1400).rev().step_by(10).map(|width| widths(&mut foot, width)).collect();
        let (chips_gone, updates_gone, servers_gone) = (seen.iter().position(|s| s.0 == 0).unwrap(), seen.iter().position(|s| !s.1).unwrap(), seen.iter().position(|s| !s.2).unwrap());
        assert!(chips_gone < updates_gone && updates_gone < servers_gone, "{seen:?}");
        assert!(seen[..servers_gone].iter().all(|s| s.3), "{seen:?}");
        assert!(seen[updates_gone..].iter().all(|s| !s.1) && seen[chips_gone..].iter().all(|s| s.0 == 0), "{seen:?}");
        // None: nothing stands for it.
        assert!(foot.tell_updates(Vec::new()));
        foot.lay_out((1400, 800), 1., Some(284));
        assert!(foot.laid().updates.is_none() && !said_of(&foot).contains("foot-updates"));
    }

    #[test]
    fn an_update_that_ended_counts_as_updating_until_its_versions_asked_anew_have_come() {
        let (start, mut updates) = (Instant::now(), Updates::default());
        let at = |ms: u64| start + Duration::from_millis(ms);
        assert!(!updates.tell("local", vec!["Codex".into()], true, at(0), |_| false));
        assert_eq!(updates.updating(), ["Codex"]);
        // Ended while the window is not the key window: nothing is asked
        // until it is, and it counts as updating meanwhile.
        assert!(!updates.tell("local", Vec::new(), false, at(10), |_| true));
        assert_eq!(updates.updating(), ["Codex"]);
        assert!(updates.tell("local", Vec::new(), true, at(20), |_| false));
        assert!(!updates.tell("local", Vec::new(), true, at(30), |_| false));
        assert_eq!(updates.updating(), ["Codex"]);
        // What was asked from then on has come: no longer.
        assert!(!updates.tell("local", Vec::new(), true, at(40), |since| since == at(20)));
        assert!(updates.updating().is_empty());
        // Another computer in front starts anew.
        updates.tell("local", vec!["Pi".into()], true, at(50), |_| false);
        assert!(!updates.tell("studio", Vec::new(), true, at(60), |_| false));
        assert!(updates.updating().is_empty());
    }

    #[test]
    fn an_update_this_window_opened_is_followed_by_its_number_to_its_end_however_soon_that_was() {
        let (start, mut updates) = (Instant::now(), Updates::default());
        let at = |ms: u64| start + Duration::from_millis(ms);
        let step = |updates: &mut Updates, ended: Option<bool>, ms: u64, read: bool| {
            let running = updates.following("local", |id| if id == 7 { ended } else { None }, at(ms));
            updates.tell("local", running, true, at(ms), |_| read)
        };
        // Opened, and not in the list yet: it runs.
        updates.follow("local", 7, "Codex".into(), at(0));
        assert!(!step(&mut updates, None, 10, false));
        assert_eq!(updates.updating(), ["Codex"]);
        // The first list that has it says it ended already: the versions
        // are asked anew, and it counts as updating until they have come.
        assert!(step(&mut updates, Some(true), 20, false));
        assert_eq!(updates.updating(), ["Codex"]);
        assert!(updates.followed("local").is_empty());
        assert!(!step(&mut updates, None, 30, true));
        assert!(updates.updating().is_empty());
        // One never seen in a list before it ended is asked anew too.
        updates.follow("local", 8, "Pi".into(), at(40));
        let running = updates.following("local", |id| (id == 8).then_some(true), at(50));
        assert!(running.is_empty());
        assert!(updates.tell("local", running, true, at(50), |_| false));
        assert_eq!(updates.updating(), ["Pi"]);
        // One a list never had goes after a while, asked anew all the same.
        let mut updates = Updates::default();
        updates.follow("local", 9, "Claude Code".into(), at(0));
        assert_eq!(updates.following("local", |_| None, at(1000)), ["Claude Code"]);
        assert!(updates.following("local", |_| None, start + FIND_WITHIN + Duration::from_secs(1)).is_empty());
        assert_eq!(updates.updating(), ["Claude Code"]);
        // Of another computer, nothing.
        assert!(updates.following("studio", |_| Some(true), at(10)).is_empty() && updates.followed("studio").is_empty());
    }

    fn said_of(foot: &Foot) -> String {
        let mut said = String::new();
        foot.describe(&mut said);
        said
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

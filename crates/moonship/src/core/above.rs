//! What is above the screen of a program that scrolls by itself, all at once
//! ([`Request::Above`]).
//!
//! Claude Code keeps its conversation to itself, and shows as much of it as
//! its screen has rows: what is above comes as the wheel is turned, a few
//! rows each time. Under a finger on a phone that is a trip to this computer
//! and back for every few rows, and wherever the line stutters the text
//! stands still. So a phone asks for hundreds of them as the finger comes
//! down. The program is given a taller screen, as by a window that a person
//! makes taller; it draws that, which is read here; and it has its own size
//! again, a few hundredths of a second later.
//!
//! Nobody sees any of it. Who looks at the Terminal hears nothing meanwhile,
//! and is sent its screen as it is then; and what is asked of this Terminal
//! or typed into it waits until then, in its order, as the place of a mouse
//! is one on the program's own screen. A program that does not draw in
//! [`MOST`], or in [`LONG`] where nothing waits, has its size back without.
use super::*;

/// The timers of the taller screens: the first is this, then one for each
/// Terminal, above the gates' and below those of sleep.
pub(super) const TIMER: usize = 3 << 40;

/// How long a program has to draw a taller screen, and its own after it.
const MOST: Duration = Duration::from_millis(150);

/// How long it has where nobody wants anything of it meanwhile: it can have
/// to measure hundreds of rows for the first time.
const LONG: Duration = Duration::from_millis(500);

/// How long one that is whole but for a gap has to fill that.
const FILLS: Duration = Duration::from_millis(45);

/// The first rows of a whole one: what is said there may begin after a blank
/// row or two.
const FIRST: usize = 4;

/// More blank rows than a conversation has among its own: after a short one,
/// or where the program has still to draw what is there.
const GAP: usize = 8;

/// One Terminal's, from when its program is given the taller screen until it
/// has drawn its own again.
#[derive(Debug)]
pub(super) struct Taller {
    /// Who asked, until they are answered.
    asked: Vec<RawFd>,
    /// The rows it had.
    own: u16,
    /// Whether it was given those back.
    back: bool,
    /// How many times it had drawn all anew when it was given the size it
    /// has, and when that was.
    anew: u64,
    since: Instant,
    /// How long it has from then on.
    most: Duration,
    /// Whether its size is to be looked at once more after: a window came or
    /// went.
    refit: bool,
    /// What was asked of the Terminal meanwhile.
    waits: Vec<(RawFd, Request)>,
}

impl Taller {
    /// Whether `client` is to be answered first, before what else it asks.
    fn holds(&self, client: RawFd) -> bool {
        self.asked.contains(&client) || self.waits.iter().any(|(by, _)| *by == client)
    }
}

/// The Terminal whose screen, size or program `request` is about, where it
/// is one that a taller screen of a moment would answer wrongly.
fn about(request: &Request) -> Option<u32> {
    match request {
        Request::Read { id, .. }
        | Request::Write { id, .. }
        | Request::WriteFor { id, .. }
        | Request::Gate { id, .. }
        | Request::Resize { id, .. }
        | Request::Present { id, .. }
        | Request::Attach { id }
        | Request::Scrollback { id, .. }
        | Request::Above { id, .. }
        | Request::Text { id }
        | Request::Find { id, .. }
        | Request::CopyMove { id, .. }
        | Request::CopyText { id, .. }
        | Request::CopyFind { id, .. }
        | Request::Clear { id } => Some(*id),
        _ => None,
    }
}

/// Whether the program drew its last rows, where its field is.
fn has_foot(screen: &vt::Screen) -> bool {
    let (cols, rows) = screen.size();
    let (cols, rows) = (usize::from(cols), usize::from(rows));
    !screen.blank_between((rows.saturating_sub(2), 0), (rows - 1, cols - 1))
}

/// Whether it drew the first rows, too, of the screen that it was given. Of a
/// taller one it begins with the rows whose height it knows, above its field,
/// and draws what goes before them a moment later.
fn is_whole(screen: &vt::Screen) -> bool {
    let (cols, rows) = screen.size();
    has_foot(screen) && !screen.blank_between((0, 0), (FIRST.min(rows.into()) - 1, usize::from(cols) - 1))
}

/// Whether many rows of it are blank: a conversation that is shorter stands
/// at the top; and one that was scrolled up is drawn from there on, the rows
/// that come after those it knows a moment later.
fn has_gap(screen: &vt::Screen) -> bool {
    let (cols, rows) = screen.size();
    let last = usize::from(cols) - 1;
    let mut blank = 0;
    (0..usize::from(rows)).any(|row| {
        blank = if screen.blank_between((row, 0), (row, last)) { blank + 1 } else { 0 };
        blank >= GAP
    })
}

impl Core {
    /// Whether the program in Terminal `id` scrolls by itself, and draws what
    /// is above where its screen is taller: Claude Code over the whole
    /// screen.
    fn scrolls_itself(&self, id: u32) -> bool {
        let Some(t) = self.terminals.get(&id).filter(|t| !t.ended && t.exit_status.is_none() && t.asleep().is_none()) else { return false };
        let modes = t.screen.modes();
        let app = agent(id, t, &self.layout).map(|told| told.app).unwrap_or_default();
        modes.alt_screen
            && modes.mouse != vt::MouseTracking::None
            && Agent::offered(&app).or(t.typed.agent).or_else(|| Agent::offered(self.layout.program(id))) == Some(Agent::Claude)
    }

    /// `client` asks what the program in Terminal `id` would show on `rows`
    /// rows: answered once it has drawn that.
    pub(super) fn above(&mut self, client: RawFd, id: u32, rows: u16) -> Option<Reply> {
        let refused = |reason: &str| Some(Reply::Failed { reason: reason.into() });
        if !self.terminals.contains_key(&id) {
            return refused(&format!("no terminal {id}"));
        }
        // Whoever shut its gate goes by its screen, and the next Core knows
        // of no taller one.
        if !self.scrolls_itself(id) || self.gates.contains_key(&id) || self.handoff.is_some() {
            return refused("what is above comes as its wheel is turned");
        }
        let t = self.terminals.get_mut(&id)?;
        let (cols, own, rows) = (t.cols, t.rows, rows.min(vt::MAX_ROWS));
        if rows <= own {
            return Some(Reply::Above { cols, rows: own, bytes: t.screen.drawn() });
        }
        if self.kq.after(TIMER + id as usize, MOST).is_err() {
            return refused("no timer");
        }
        for &fd in &t.viewers {
            if !t.stale.contains(&fd) {
                t.stale.push(fd);
            }
        }
        let taller = Taller { asked: vec![client], own, back: false, anew: t.screen.anew(), since: Instant::now(), most: MOST, refit: false, waits: Vec::new() };
        self.taller.insert(id, taller);
        self.resize(id, cols, rows, None, None);
        None
    }

    /// Whether `client` waits for a Terminal to have its own size again.
    pub(super) fn above_holds(&self, client: RawFd) -> bool {
        self.taller.values().any(|taller| taller.holds(client))
    }

    /// `request` again; or none where it is about a Terminal whose screen is
    /// a taller one now: kept, and answered after. One more who asks what is
    /// above is told with who asked first.
    pub(super) fn until_its_own(&mut self, client: RawFd, request: Request) -> Option<Request> {
        let Some(taller) = about(&request).and_then(|id| self.taller.get_mut(&id)) else { return Some(request) };
        match request {
            Request::Above { .. } if !taller.back => taller.asked.push(client),
            request => taller.waits.push((client, request)),
        }
        None
    }

    /// The size of Terminal `id` is to be looked at for a window: later,
    /// while its screen is a taller one.
    pub(super) fn fits_later(&mut self, id: u32) -> bool {
        self.taller.get_mut(&id).map(|taller| taller.refit = true).is_some()
    }

    /// The program in Terminal `id` wrote something: with that it may have
    /// drawn the screen it was given.
    pub(super) fn drew_taller(&mut self, id: u32) {
        let (Some(taller), Some(t)) = (self.taller.get(&id), self.terminals.get(&id)) else { return };
        if t.screen.anew() == taller.anew || t.screen.modes().synchronized || !is_whole(&t.screen) {
            return;
        }
        if taller.back {
            return self.own_again(id);
        }
        let left = FILLS.saturating_sub(taller.since.elapsed());
        let waits = !left.is_zero() && has_gap(&t.screen) && self.kq.after(TIMER + id as usize, left.max(Duration::from_millis(1))).is_ok();
        match self.taller.get_mut(&id) {
            Some(taller) if waits => taller.most = FILLS,
            _ => self.give_back(id),
        }
    }

    /// It had long enough, for the one or the other.
    pub(super) fn taller_timer(&mut self, id: u32) {
        let Some(taller) = self.taller.get(&id) else { return };
        let left = taller.most.saturating_sub(taller.since.elapsed());
        if !left.is_zero() && self.kq.after(TIMER + id as usize, left.max(Duration::from_millis(1))).is_ok() {
            return;
        }
        let long = !taller.back && taller.most == MOST && taller.waits.is_empty() && taller.since.elapsed() < LONG;
        if long && self.kq.after(TIMER + id as usize, Duration::from_millis(20)).is_ok() {
            return;
        }
        match taller.back {
            true => self.own_again(id),
            false => self.give_back(id),
        }
    }

    /// Whoever asked is told what the taller screen shows, and the program
    /// has its own size again.
    fn give_back(&mut self, id: u32) {
        let (Some(taller), Some(t)) = (self.taller.get_mut(&id), self.terminals.get(&id)) else { return };
        let (cols, own) = (t.cols, taller.own);
        let reply = match t.screen.anew() != taller.anew && has_foot(&t.screen) {
            true => Reply::Above { cols, rows: t.rows, bytes: t.screen.drawn() },
            false => Reply::Failed { reason: "its program did not draw a taller screen".into() },
        };
        (taller.back, taller.anew, taller.since, taller.most) = (true, t.screen.anew(), Instant::now(), MOST);
        let asked = std::mem::take(&mut taller.asked);
        for &client in &asked {
            self.send(client, &reply);
        }
        let _ = self.kq.after(TIMER + id as usize, MOST);
        self.resize(id, cols, own, None, None);
        for client in asked {
            self.serve_inbox(client);
        }
    }

    /// The program has drawn its own size again, or had long enough: who
    /// looks at it sees its screen, and what waited goes on.
    fn own_again(&mut self, id: u32) {
        let Some(taller) = self.taller.remove(&id) else { return };
        if taller.refit {
            self.fit_window(id);
        }
        // One that is owed something still has it as that is sent.
        let viewers = self.terminals.get(&id).map(|t| t.stale.clone()).unwrap_or_default();
        for fd in viewers.into_iter().filter(|&fd| self.owed(fd) == 0).collect::<Vec<_>>() {
            if let Some(t) = self.terminals.get_mut(&id) {
                t.stale.retain(|&stale| stale != fd);
            }
            self.send_screen(fd, id);
        }
        let mut waited = Vec::new();
        for (client, request) in taller.waits {
            self.answer(client, request);
            waited.push(client);
        }
        for client in waited {
            self.serve_inbox(client);
        }
    }

    /// Every program has its own size again at once: this Core is about to
    /// hand over, or to stop.
    pub(super) fn all_their_own(&mut self) {
        for id in self.taller.keys().copied().collect::<Vec<_>>() {
            self.its_own(id);
        }
    }

    /// The same for one Terminal, and whoever asked goes without.
    pub(super) fn its_own(&mut self, id: u32) {
        let drawn = self.terminals.get(&id).map(|t| t.screen.anew()).unwrap_or_default();
        if let Some(taller) = self.taller.get_mut(&id).filter(|taller| !taller.back) {
            // As if it had drawn nothing.
            taller.anew = drawn;
            self.give_back(id);
        }
        self.own_again(id);
    }

    /// The connection `client` ended: nothing waits for it.
    pub(super) fn above_left(&mut self, client: RawFd) {
        for taller in self.taller.values_mut() {
            taller.asked.retain(|&by| by != client);
            taller.waits.retain(|(by, _)| *by != client);
        }
    }
}

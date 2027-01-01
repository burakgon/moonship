//! The gate of a Terminal: while a command of Moonship's goes into the
//! prompt of an agent's own program, nothing else does ([`Request::Gate`]).
//!
//! An agent opens another conversation when its command is typed. That takes
//! it a tenth of a second, in which it draws its screen anew, and what a
//! person types then is lost, doubled, or read as part of the command. So
//! whoever types the command shuts the gate first, and what everyone else
//! writes meanwhile, a window, a phone, the console or a command, is
//! answered as ever, kept in its order here, and passed on once the gate is
//! open. Nothing else of the Terminal waits: not its output, not what its
//! program asks of the terminal itself, and no other Terminal.
//!
//! It is always opened again. By the connection that shut it, or as that
//! connection ends; [`SIGN`] after the last thing written through it, and
//! [`MOST`] after it was shut whatever is written; and before the Core stops
//! or hands over. With the Terminal's end what is kept goes with it, as what
//! is typed to a program that ended does.
use super::*;
use std::collections::VecDeque;

/// How long an agent has to do what was written through the gate last.
const SIGN: Duration = Duration::from_millis(1500);

/// [`SIGN`], as this Core takes it: in a build for tests
/// `MOONSHIP_GATE_SIGN_MS` gives it, so that one that looks at a shut gate has
/// the time for it on a busy computer; a release build has nothing that reads it.
#[cfg(debug_assertions)]
fn sign() -> Duration {
    std::env::var("MOONSHIP_GATE_SIGN_MS").ok().and_then(|ms| ms.parse().ok()).map_or(SIGN, Duration::from_millis)
}

#[cfg(not(debug_assertions))]
fn sign() -> Duration {
    SIGN
}

/// The longest it stays shut, so that nobody who shuts it, whatever goes
/// wrong there, holds a person's keys for longer.
const MOST: Duration = Duration::from_secs(5);
/// Between two writes that were kept, as they are passed on: an agent takes
/// keys that come all at once for a paste.
const APART: Duration = Duration::from_millis(15);
/// How long after it was opened, and after what was kept, a Return goes on.
/// An agent that draws reads what came meanwhile at once, however far apart
/// it came, and takes it for a paste, in which, and for a tenth of a second
/// after, Return begins a line: what is typed next would be one message with
/// the words before it.
const RETURN: Duration = Duration::from_millis(250);
/// How long after it was opened anything but a Return waits still. What is
/// typed in that time goes on in its turn; a mouse on the move writes faster
/// than [`APART`], and would never be caught up with.
const CAUGHT_UP: Duration = Duration::from_millis(600);

/// The timers of the gates: the first is this, then one for each Terminal,
/// above those that look for what one shows.
pub(super) const TIMER: usize = 1 << 41;

/// How long what was typed has to show before nobody waits for that: a
/// program may show nothing of it.
const DRAWS: Duration = Duration::from_millis(500);

/// What was typed into a Terminal last, and how soon its program drew after
/// that. Whoever shuts the gate goes by the screen, and a busy computer shows
/// a person's words late: a command went in behind them, and both were sent
/// as one message.
#[derive(Debug, Clone, Copy)]
pub(super) struct Keyed {
    at: Instant,
    drew: Option<Duration>,
}

impl Keyed {
    fn new(now: Instant) -> Keyed {
        Keyed { at: now, drew: None }
    }

    /// Its program drew something at `now`.
    pub(super) fn drew(&mut self, now: Instant) {
        self.drew.get_or_insert(now.saturating_duration_since(self.at));
    }

    /// Whether that was right before `now`: its program may not have shown it
    /// yet, nor begun what it is to begin.
    pub(super) fn just(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.at) < DRAWS
    }

    /// Whether the screen may still lack some of it at `now`. What is drawn
    /// first after it may be of what came before, and it takes a program as
    /// long once more.
    fn unseen(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.at) < self.drew.map_or(DRAWS, |drew| (drew * 2).min(DRAWS))
    }
}

/// Whether `bytes` are keys, or a paste: a window writes where the mouse is,
/// whether it is in front, and to Codex when a key is let go of, too, of
/// which a program may show nothing.
pub(super) fn keys(bytes: &[u8]) -> bool {
    let let_go = bytes.starts_with(b"\x1b[") && matches!(bytes, [.., b':', b'3', _]);
    !let_go && ![&b"\x1b[<"[..], b"\x1b[M", b"\x1b[I", b"\x1b[O"].iter().any(|told| bytes.starts_with(told))
}

/// Whether `bytes` only tell where the mouse is, or whether a window has the
/// keys, and the program did not ask for it. What a phone turned the wheel
/// for can have ended while that was on its way: the shell after it would
/// have it typed into its line.
fn unasked(bytes: &[u8], modes: vt::Modes) -> bool {
    let asked = match bytes {
        b"" => true,
        b"\x1b[I" | b"\x1b[O" => modes.focus_events,
        _ => modes.mouse != vt::MouseTracking::None,
    };
    !asked && sleep::only_points(bytes)
}

/// One Terminal's, from when it is shut until all that was kept went on, and
/// a Return need not wait for that any more.
#[derive(Debug)]
pub(super) struct Gate {
    /// The connection that has it shut: none once it is open again.
    by: Option<RawFd>,
    shut: Instant,
    /// When it opens by itself; once it is open, when all that is left goes
    /// on at once.
    until: Instant,
    kept: VecDeque<Vec<u8>>,
    /// When it was opened, or something that was kept went on after that, but
    /// for a Return.
    went: Option<Instant>,
}

fn returns(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\r")
}

impl Gate {
    fn new(by: RawFd, now: Instant) -> Gate {
        Gate { by: Some(by), shut: now, until: now + sign(), kept: VecDeque::new(), went: None }
    }

    /// Whether another connection may shut it: nobody has it shut, and all
    /// that was kept went on.
    fn free(&self) -> bool {
        self.by.is_none() && self.kept.is_empty()
    }

    /// What `client` writes at `now`: the same again where it goes in at
    /// once, and nothing where it is kept, behind all that is.
    fn write(&mut self, client: RawFd, bytes: Vec<u8>, now: Instant) -> Option<Vec<u8>> {
        if self.by == Some(client) {
            self.until = (now + sign()).min(self.shut + MOST);
            return Some(bytes);
        }
        if self.free() && !(returns(&bytes) && self.waits(now).is_some()) {
            return Some(bytes);
        }
        self.kept.push_back(bytes);
        None
    }

    fn open(&mut self, now: Instant) {
        self.by = None;
        self.until = now + CAUGHT_UP;
        self.went = Some(now);
    }

    /// How long a Return waits still at `now`.
    fn waits(&self, now: Instant) -> Option<Duration> {
        self.went.map(|at| (at + RETURN).saturating_duration_since(now)).filter(|left| !left.is_zero())
    }

    /// What goes on at `now`, once it is open: the next, or all up to a
    /// Return when it has waited long enough.
    fn next(&mut self, now: Instant) -> Vec<Vec<u8>> {
        let mut next = Vec::new();
        while let Some(bytes) = self.kept.front()
            && (next.is_empty() || now >= self.until)
            && !(returns(bytes) && self.waits(now).is_some())
        {
            if !returns(bytes) {
                self.went = Some(now);
            }
            next.extend(self.kept.pop_front());
        }
        next
    }

    /// How long until more goes on, once it is open: none when all did, and
    /// a Return typed now need not wait for it.
    fn due(&self, now: Instant) -> Option<Duration> {
        match self.kept.front() {
            Some(bytes) if !returns(bytes) => Some(APART),
            Some(_) => Some(self.waits(now).unwrap_or_default().max(APART)),
            None => self.waits(now),
        }
    }
}

impl Core {
    /// The gate of Terminal `id`, shut or opened by `client` for the agent
    /// in process `pid`.
    pub(super) fn gate(&mut self, client: RawFd, id: u32, pid: Pid, shut: bool) -> Reply {
        let has = self.gates.get(&id).is_some_and(|gate| gate.by == Some(client));
        if !shut {
            self.opened.remove(&(client, id));
            if has {
                self.open_gate(id);
            }
            return Reply::Done;
        }
        if let Err(reason) = self.reaches(id, pid) {
            return Reply::Failed { reason };
        }
        // The next Core knows of no gate: none is shut on the way to it.
        let unseen = || self.terminals.get(&id).and_then(|t| t.keyed).is_some_and(|keyed| keyed.unseen(Instant::now()));
        if self.handoff.is_some() || !has && (self.gates.get(&id).is_some_and(|gate| !gate.free()) || unseen()) {
            return Reply::Failed { reason: wire::TAKEN.into() };
        }
        if !has {
            if self.kq.after(TIMER + id as usize, sign()).is_err() {
                return Reply::Failed { reason: wire::TAKEN.into() };
            }
            self.opened.remove(&(client, id));
            let went = self.gates.get(&id).and_then(|gate| gate.went);
            self.gates.insert(id, Gate { went, ..Gate::new(client, Instant::now()) });
        }
        Reply::Done
    }

    /// Input for Terminal `id` that `client` writes: on to its program, or
    /// kept while the gate is shut, and until what was kept went on.
    pub(super) fn type_in(&mut self, client: RawFd, id: u32, bytes: Vec<u8>) -> Reply {
        // It shut the gate, which opened by itself since: what it has still
        // to write was meant to go in alone.
        if self.opened.contains(&(client, id)) {
            return Reply::Failed { reason: wire::OPENED.into() };
        }
        if let Some(reply) = self.typed_asleep(id, &bytes) {
            return reply;
        }
        let alone = self.gates.get(&id).is_some_and(|gate| gate.by == Some(client));
        let bytes = match self.gates.get_mut(&id) {
            Some(gate) => gate.write(client, bytes, Instant::now()),
            None => Some(bytes),
        };
        if let Some(bytes) = bytes {
            self.pass_on(id, &bytes);
            if !alone {
                self.keyed(id, &bytes);
            }
        }
        Reply::Done
    }

    /// Input goes to the program in Terminal `id`, however much it is, in
    /// messages the link carries.
    pub(super) fn pass_on(&mut self, id: u32, bytes: &[u8]) {
        if self.terminals.get(&id).is_some_and(|t| unasked(bytes, t.screen.modes())) {
            return;
        }
        for piece in bytes.chunks(link::PIECE) {
            self.send_keeper(&ToKeeper::Input { id, bytes: piece.to_vec() });
        }
        if let Some(t) = self.terminals.get_mut(&id) {
            t.written = Some(Instant::now());
            t.line_at = bytes.iter().any(|&b| b == b'\r' || b == b'\n').then_some(t.received);
        }
        if self.layout.infer_answered(id) {
            self.changed.insert(id);
            self.keep_layout();
        }
    }

    /// Opens the gate of Terminal `id`: what was kept goes on.
    fn open_gate(&mut self, id: u32) {
        if let Some(gate) = self.gates.get_mut(&id) {
            gate.open(Instant::now());
            self.next_kept(id);
        }
    }

    /// The next of what was kept goes on, and a moment later the one after.
    fn next_kept(&mut self, id: u32) {
        let Some(gate) = self.gates.get_mut(&id) else { return };
        let now = Instant::now();
        let mut next = gate.next(now);
        // With no timer to go by nothing waits.
        if gate.due(now).is_none_or(|due| self.kq.after(TIMER + id as usize, due.max(Duration::from_millis(1))).is_err()) {
            next.extend(gate.kept.drain(..));
            self.gates.remove(&id);
        }
        for bytes in next {
            self.pass_on(id, &bytes);
            self.keyed(id, &bytes);
        }
    }

    /// Someone typed `bytes` into Terminal `id`: they are to show.
    fn keyed(&mut self, id: u32, bytes: &[u8]) {
        if let Some(t) = self.terminals.get_mut(&id).filter(|_| keys(bytes)) {
            t.keyed = Some(Keyed::new(Instant::now()));
        }
    }

    /// The timer of Terminal `id`'s gate: it was shut for long enough, or
    /// the next of what was kept is due.
    pub(super) fn gate_timer(&mut self, id: u32) {
        let Some(gate) = self.gates.get(&id) else { return };
        let Some(client) = gate.by else { return self.next_kept(id) };
        let left = gate.until.saturating_duration_since(Instant::now());
        // Something went in through it since, and it stays shut for that.
        if !left.is_zero() && self.kq.after(TIMER + id as usize, left.max(Duration::from_millis(1))).is_ok() {
            return;
        }
        self.opened.insert((client, id));
        self.open_gate(id);
    }

    /// The connection `client` ended: the gate it had shut is open.
    pub(super) fn gate_left(&mut self, client: RawFd) {
        self.opened.retain(|(by, _)| *by != client);
        let shut: Vec<u32> = self.gates.iter().filter(|(_, gate)| gate.by == Some(client)).map(|(&id, _)| id).collect();
        for id in shut {
            self.open_gate(id);
        }
    }

    /// The next Core takes over, which knows of no gate: whoever had one
    /// shut and does not know yet that it is open is let go of, so that
    /// nothing it has still to write lands among what others type.
    pub(super) fn leave_gates(&mut self) {
        self.open_gates();
        for (client, _) in std::mem::take(&mut self.opened) {
            self.drop_client(client);
        }
    }

    /// Everything kept goes on now, and no gate is shut any more: this Core
    /// is about to stop or to hand over.
    pub(super) fn open_gates(&mut self) {
        for (id, gate) in std::mem::take(&mut self.gates) {
            if let Some(client) = gate.by {
                self.opened.insert((client, id));
            }
            for bytes in gate.kept {
                self.pass_on(id, &bytes);
            }
        }
    }

    /// Whether the agent of the conversation in Terminal `id`, process
    /// `pid`, has the Terminal in front now, which words for it need; else
    /// what the asker is told. The pty's foreground group is read here, in
    /// the turn that hands the bytes on.
    pub(super) fn agent_there(&self, id: u32, pid: Pid) -> Result<(), String> {
        if let Some(sleeper) = self.terminals.get(&id).and_then(|t| t.rest.sleeper.as_deref()) {
            return Err(crate::asleep::refusal(sleeper.agent.title(), id));
        }
        let t = self.terminals.get(&id).filter(|t| t.exit_status.is_none()).ok_or_else(|| format!("no terminal {id}"))?;
        let conversation = self.layout.conversation(id).filter(|conversation| conversation.pid == pid).ok_or(wire::ELSEWHERE)?;
        let title = crate::conversations::title(conversation.agent);
        if !agent_in_front(t.pid, pid, title, self.layout.shown_from_background(id) == Some(pid)) {
            return Err(wire::behind(if title.is_empty() { "The agent" } else { title }, id));
        }
        // Its list of sessions has a field, too, which begins another one.
        if self.layout.listed(id) {
            return Err(wire::TAKEN.into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRIVER: RawFd = 9;
    const WINDOW: RawFd = 4;
    const PHONE: RawFd = 5;

    /// What reaches the program, and when, as the Core passes it on: the
    /// gate shut by the driver, each write at its time, opened at `open`,
    /// and a turn of the timer whenever more is due after that.
    fn through(writes: &[(u64, RawFd, String)], open: u64) -> Vec<(u64, String)> {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let (mut gate, mut went, mut next, mut opened) = (Some(Gate::new(DRIVER, start)), Vec::new(), open, false);
        let mut writes = writes.iter().peekable();
        for ms in 0..20_000 {
            while let Some((_, client, words)) = writes.next_if(|(when, ..)| *when == ms) {
                let bytes = words.clone().into_bytes();
                let bytes = match gate.as_mut() {
                    Some(gate) => gate.write(*client, bytes, at(ms)),
                    None => Some(bytes),
                };
                went.extend(bytes.map(|bytes| (ms, bytes)));
            }
            if ms == next
                && let Some(shut) = gate.as_mut()
            {
                if !std::mem::replace(&mut opened, true) {
                    shut.open(at(ms));
                }
                went.extend(shut.next(at(ms)).into_iter().map(|bytes| (ms, bytes)));
                match shut.due(at(ms)) {
                    Some(due) => next = ms + due.as_millis() as u64,
                    None => gate = None,
                }
            }
        }
        assert!(gate.is_none(), "something is kept for ever");
        went.into_iter().map(|(at, bytes)| (at, String::from_utf8(bytes).unwrap())).collect()
    }

    /// Whenever the command goes in and whenever the gate is opened, what
    /// two people type comes through once each and in its order, with
    /// nothing of it in the command, and what is typed as the last of it
    /// goes on stays behind it.
    #[test]
    fn every_key_goes_on_once_and_in_its_order_and_none_into_the_command() {
        for turn in 0..2000u64 {
            let mut random = turn.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
            let mut below = |most: u64| {
                random ^= random << 13;
                random ^= random >> 7;
                random ^= random << 17;
                random % most
            };
            let open = 60 + below(200);
            let mut writes: Vec<(u64, RawFd, String)> = (0..below(60)).map(|n| (below(700), if n % 3 == 0 { PHONE } else { WINDOW }, String::new())).collect();
            writes.sort_by_key(|(at, ..)| *at);
            for (n, (.., words)) in writes.iter_mut().enumerate() {
                *words = format!("k{n}");
            }
            let typed: Vec<String> = writes.iter().map(|(.., words)| words.clone()).collect();
            let command = 40 + below(20);
            let first = writes.iter().position(|(at, ..)| *at >= command).unwrap_or(writes.len());
            writes.insert(first, (command, DRIVER, "/resume NEW\r".to_owned()));
            let went: Vec<String> = through(&writes, open).into_iter().map(|(_, words)| words).collect();
            assert_eq!(went.first().map(String::as_str), Some("/resume NEW\r"), "turn {turn}: {went:?}");
            assert_eq!(went[1..], typed, "turn {turn}");
        }
    }

    /// Return begins a line in what an agent takes for a paste: one typed
    /// behind words that were kept comes well after them, and after the
    /// opening, while the agent may draw still, whether it was kept too, came
    /// while they went on, or right after the last of them, and what is typed
    /// behind it comes behind it. One typed later waits for nothing.
    #[test]
    fn a_return_goes_on_well_after_the_opening_and_the_words_that_were_kept_before_it() {
        for apart in [5, 20, 60, 110] {
            for open in [30, 80, 200, 390] {
                let keys = "one\rtwo\r\rthree\r".chars();
                let writes: Vec<(u64, RawFd, String)> = keys.enumerate().map(|(n, key)| (20 + n as u64 * apart, WINDOW, key.to_string())).collect();
                let went = through(&writes, open);
                assert_eq!(went.iter().map(|(_, key)| key.as_str()).collect::<String>(), "one\rtwo\r\rthree\r", "{apart} {open}");
                // Those that went in at once are typed as fast as ever.
                let mut kept = open;
                for ((at, key), (typed, ..)) in went.iter().zip(&writes) {
                    if key != "\r" {
                        kept = if at > typed { *at } else { kept };
                    } else {
                        assert!(at - kept >= RETURN.as_millis() as u64, "{apart} {open}: {went:?}");
                    }
                }
                let (last, typed) = (went.last().unwrap().0, writes.last().unwrap().0);
                assert!(last <= typed.max(open) + 5 * RETURN.as_millis() as u64, "{apart} {open}: {went:?}");
            }
        }
        // All went on long ago.
        let start = Instant::now();
        let mut gate = Gate::new(DRIVER, start);
        gate.write(WINDOW, b"a".to_vec(), start);
        gate.open(start);
        assert_eq!((gate.next(start), gate.due(start)), (vec![b"a".to_vec()], Some(RETURN)));
        assert_eq!(gate.write(WINDOW, b"b".to_vec(), start + APART), Some(b"b".to_vec()));
        assert_eq!(gate.write(WINDOW, b"\r".to_vec(), start + RETURN), Some(b"\r".to_vec()));
        assert_eq!(gate.due(start + RETURN), None);
    }

    /// A mouse on the move writes more often than kept keys go on one by
    /// one: nothing waits for longer than a moment all the same.
    #[test]
    fn what_comes_faster_than_it_goes_on_is_caught_up_with() {
        let start = Instant::now();
        let mut gate = Gate::new(DRIVER, start);
        gate.write(WINDOW, b"a".to_vec(), start);
        gate.open(start);
        let mut now = start;
        for n in 0u32.. {
            now += APART;
            for _ in 0..4 {
                gate.write(WINDOW, b"moved".to_vec(), now);
            }
            gate.next(now);
            if gate.kept.is_empty() {
                break;
            }
            assert!(n < 100, "{} still wait", gate.kept.len());
        }
        assert!(now - start <= CAUGHT_UP + APART, "{:?}", now - start);
    }

    /// Something written through it keeps it shut for that, and nothing
    /// keeps it shut for ever.
    #[test]
    fn it_stays_shut_for_what_was_written_last_and_never_for_long() {
        let start = Instant::now();
        let mut gate = Gate::new(DRIVER, start);
        assert_eq!(gate.until, start + SIGN);
        let later = start + Duration::from_secs(1);
        assert_eq!(gate.write(DRIVER, b"/model\r".to_vec(), later), Some(b"/model\r".to_vec()));
        assert_eq!(gate.until, later + SIGN);
        // What others write keeps nothing shut.
        assert_eq!(gate.write(WINDOW, b"x".to_vec(), later + Duration::from_secs(1)), None);
        assert_eq!(gate.until, later + SIGN);
        gate.write(DRIVER, b"\x1b[B".to_vec(), start + Duration::from_secs(4));
        assert_eq!(gate.until, start + MOST);
    }

    /// Nobody shuts the gate before what was typed last shows. What is drawn
    /// first after it may be of what came before: as long once more. A
    /// program that shows nothing of it holds nobody up for long.
    #[test]
    fn what_was_typed_last_is_to_show_before_the_gate_is_shut() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut keyed = Keyed::new(start);
        assert!(keyed.unseen(at(0)) && keyed.unseen(at(499)) && !keyed.unseen(at(500)));
        assert!(keyed.just(at(499)) && !keyed.just(at(500)));
        keyed.drew(at(8));
        assert!(keyed.unseen(at(15)) && !keyed.unseen(at(16)));
        // What is drawn later says nothing new.
        keyed.drew(at(300));
        assert!(!keyed.unseen(at(301)));
        // On a busy computer, never longer than for one that shows nothing.
        let mut keyed = Keyed::new(start);
        keyed.drew(at(120));
        assert!(keyed.unseen(at(239)) && !keyed.unseen(at(240)));
        let mut keyed = Keyed::new(start);
        keyed.drew(at(400));
        assert!(!keyed.unseen(at(500)));
        // A window tells of the mouse, of being in front, and of a key that
        // is let go of, too.
        for bytes in ["a", "\r", "\x1b[A", "\x1b[97;1:1u", "\x1b[200~at 12:30\x1b[201~", "at 12:30", "\x1b"] {
            assert!(keys(bytes.as_bytes()), "{bytes:?}");
        }
        for bytes in ["\x1b[<35;10;4M", "\x1b[M !!", "\x1b[I", "\x1b[O", "\x1b[97;1:3u", "\x1b[1;1:3A"] {
            assert!(!keys(bytes.as_bytes()), "{bytes:?}");
        }
    }

    #[test]
    fn a_program_is_told_of_the_mouse_and_of_the_keys_only_where_it_asked() {
        let modes = |asks: &[u8]| {
            let mut screen = vt::Screen::new(20, 4);
            screen.feed(asks);
            screen.modes()
        };
        let (none, mouse, keys) = (modes(b""), modes(b"\x1b[?1002h\x1b[?1006h"), modes(b"\x1b[?1004h"));
        for bytes in [&b"\x1b[<65;3;2M"[..], b"\x1b[<65;3;2M\x1b[<65;3;2M", b"\x1b[M !!", b"\x1b[35;10;4M"] {
            assert!(unasked(bytes, none) && unasked(bytes, keys) && !unasked(bytes, mouse), "{bytes:?}");
        }
        for bytes in [&b"\x1b[I"[..], b"\x1b[O"] {
            assert!(unasked(bytes, none) && unasked(bytes, mouse) && !unasked(bytes, keys), "{bytes:?}");
        }
        for bytes in [&b""[..], b"a", b"\r", b"\x1b[A", b"\x1b", b"65;3;2M", b"\x1b[<65;3;2Ma", b"\x1b[200~\x1b[<65;3;2M\x1b[201~"] {
            assert!(!unasked(bytes, none), "{bytes:?}");
        }
    }
}

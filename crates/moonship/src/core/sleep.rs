//! What the Core does of putting an agent to sleep and waking it, one word
//! for each step: what takes a while is done by who asks (`asleep`).
//!
//! The Terminal of one asleep is as one whose program ended, so that all that
//! does not know better lets it be; what tells of an end, or forgets for one,
//! looks at its record first ([`Rest`]). The Keeper holds nothing of it: its
//! screen, its record and its conversation are files (`sleeper`).
use super::sleeper::{self, Sleeper, State};
use super::*;
use crate::asleep;
use crate::chat::js::J;

/// The timers of the sleepers, one for each Terminal, above the gates'.
pub(super) const TIMER: usize = 1 << 42;
/// Between two looks whether the programs of one are gone.
const LOOK_AGAIN: Duration = Duration::from_millis(50);
/// How long after its Terminal was hung up a program that is still there is
/// told so itself, is killed, and is waited for no more.
const HANG_UP: Duration = Duration::from_millis(1500);
const KILL: Duration = Duration::from_millis(2500);
const LEFT: Duration = Duration::from_secs(10);
/// How many are started at a time, and for how long one that wrote something
/// counts among them.
const AT_ONCE: usize = 3;
const STARTING: Duration = Duration::from_secs(3);
/// How long one that wakes may write nothing.
const SILENCE: Duration = Duration::from_secs(60);
/// How long one that has the Terminal again writes nothing, or tells of no
/// conversation, before its chat takes it for asking something.
const STILL: Duration = Duration::from_secs(3);
const UNTOLD: Duration = Duration::from_secs(15);
/// How long after it told of its conversation a chat may take to be able to
/// follow that; and how often that is looked for meanwhile.
const FOLLOWED: Duration = Duration::from_secs(10);
const LOOK_FOR: Duration = Duration::from_millis(250);
/// How long after a program that woke ended its last words may come.
const LAST_WORDS: Duration = Duration::from_millis(500);
/// A Return this soon after an agent has the Terminal again was pressed to
/// wake it.
const SECOND_RETURN: Duration = Duration::from_millis(500);
/// The most of what one said as it ended that is kept as why.
const WHY: usize = 200;

/// [`SILENCE`], as this Core takes it: in a build for tests
/// `MOONSHIP_WAKE_SILENCE_MS` gives it, so that a test need not wait a minute;
/// a release build has nothing that reads it.
#[cfg(debug_assertions)]
fn silence() -> Duration {
    std::env::var("MOONSHIP_WAKE_SILENCE_MS").ok().and_then(|ms| ms.parse().ok()).map_or(SILENCE, Duration::from_millis)
}

#[cfg(not(debug_assertions))]
fn silence() -> Duration {
    SILENCE
}

/// The agents that open a conversation again and can be put to sleep.
const SLEEP: [Agent; 5] = [Agent::Claude, Agent::Codex, Agent::OpenCode, Agent::Pi, Agent::Antigravity];

/// What is known of a Terminal for the sleep of its agent.
#[derive(Default)]
pub(super) struct Rest {
    /// The record of its agent while that sleeps, and after it woke until it
    /// is back in its conversation.
    pub sleeper: Option<Box<Sleeper>>,
    /// Its record could not be written, and is to be written again: whether
    /// the disk was full.
    unkept: Option<bool>,
    /// How often something was typed there.
    pub typed: u64,
    /// What its agent came to before it slept, which nobody has looked at:
    /// its Status and its words. Told on once it is awake, as long as that
    /// only stands at its prompt.
    pub unread: Option<(vt::Status, String)>,
    /// It came back after a restart, and is as it was before still.
    pub before: Option<super::before::Before>,
    /// The conversation of a Claude Code in which something was said.
    said: String,
    /// Since when the sleeper is as it is, as far as this Core saw it, and
    /// when its Terminal was hung up.
    at: Option<Instant>,
    hung: Option<Instant>,
    /// Which of its programs' signals were sent.
    signed: Option<std::ffi::c_int>,
    /// When it wrote last, when it told of a conversation, and until a first
    /// key was typed since it has the Terminal again.
    wrote: Option<Instant>,
    told: Option<Instant>,
    fresh: bool,
    /// How its woken program ended.
    over: Option<i32>,
    /// The number of the first row it wrote in.
    own: u64,
}

impl Rest {
    /// Whether the record of who sleeps there says what is so now.
    pub fn is_kept(&self) -> bool {
        self.unkept.is_none()
    }
}

/// By what the agent of a sleeper is woken: as it slept, or in another folder
/// that it goes on in or comes back to (`core::turn`). Its record stays as it
/// was until it is there, and it is woken by that where it does not get there.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Again {
    pub folder: String,
    pub command: Vec<String>,
    pub words: Vec<String>,
    /// It has the conversation among its own already, and is to find it.
    pub there: bool,
}

impl Again {
    pub fn json(&self) -> J {
        let words = |words: &[String]| J::Arr(words.iter().map(J::from).collect());
        J::obj().with("folder", self.folder.as_str()).with("command", words(&self.command)).with("words", words(&self.words)).with("there", self.there)
    }

    pub fn read(told: &J) -> Option<Self> {
        let words = |name: &str| told.arr(name).iter().filter_map(|word| word.as_str().map(str::to_owned)).collect::<Vec<_>>();
        let again = Self { folder: told.str("folder")?.to_owned(), command: words("command"), words: words("words"), there: told.flag("there") };
        (again.folder.starts_with('/') && !again.command.is_empty()).then_some(again)
    }
}

impl Rest {
    /// What it came to before it slept and nobody has looked at, as long as it
    /// reports no `status` but that it stands at its prompt.
    pub(super) fn unread_beside(&self, status: Option<vt::Status>) -> Option<&(vt::Status, String)> {
        self.unread.as_ref().filter(|_| matches!(status, None | Some(vt::Status::Idle)))
    }
}

impl Terminal {
    /// Its agent sleeps, or wakes and has written nothing yet: the Terminal is
    /// to be looked at, and takes no keys.
    pub(super) fn asleep(&self) -> Option<&Sleeper> {
        self.rest.sleeper.as_deref().filter(|sleeper| sleeper.sleeps())
    }
}

/// How an agent that is awake stands with sleep.
pub(super) enum Stands {
    /// There is no such thing: a shell, a chat, a Helper.
    Never,
    Not(&'static str),
    Can(Box<Way>),
}

/// The way back into an agent's conversation, as it was told.
pub(super) struct Way {
    agent: Agent,
    pid: Pid,
    started: u64,
    session: String,
    command: Vec<String>,
    folder: String,
}

/// Whether these bytes are Return alone, however a window writes it.
fn is_return(bytes: &[u8]) -> bool {
    matches!(bytes, b"\r" | b"\n" | b"\r\n" | b"\x1bOM" | b"\x1b[13u" | b"\x1b[13;1u" | b"\x1b[13;1:1u")
}

/// Whether there is a Return among these bytes, alone or behind words that
/// go in at once: none that is part of a paste, where it begins a line.
pub(super) fn returns(mut bytes: &[u8]) -> bool {
    const PASTE: [&[u8]; 2] = [b"\x1b[200~", b"\x1b[201~"];
    let find = |bytes: &[u8], what: &[u8]| bytes.windows(what.len()).position(|at| at == what);
    while let Some(start) = find(bytes, PASTE[0]) {
        if bytes[..start].contains(&b'\r') {
            return true;
        }
        let Some(end) = find(&bytes[start..], PASTE[1]) else { return false };
        bytes = &bytes[start + end + PASTE[1].len()..];
    }
    is_return(bytes) || bytes.contains(&b'\r')
}

/// Whether these bytes only tell where the mouse is, or whether the window
/// has the keys: nothing was typed.
pub(super) fn only_points(mut bytes: &[u8]) -> bool {
    while let Some(rest) = bytes.strip_prefix(b"\x1b[") {
        bytes = match rest {
            [b'I' | b'O', rest @ ..] | [b'M', _, _, _, rest @ ..] => rest,
            _ => match rest.iter().position(|b| !matches!(b, b'<' | b';' | b'0'..=b'9')) {
                Some(end) if end > 0 && matches!(rest[end], b'M' | b'm') => &rest[end + 1..],
                _ => return false,
            },
        };
    }
    bytes.is_empty()
}

/// Whether these bytes hold words: what a person would miss. A key that only
/// moves, stops or takes back has none.
fn has_words(bytes: &[u8]) -> bool {
    let mut rest = bytes.iter();
    while let Some(&byte) = rest.next() {
        match byte {
            0x1b => match rest.next() {
                Some(b'[') => {
                    let _ = rest.find(|byte| matches!(byte, b'@'..=b'~'));
                }
                Some(b'O') => {
                    let _ = rest.next();
                }
                _ => {}
            },
            _ if byte > b' ' && byte != 0x7f => return true,
            _ => {}
        }
    }
    false
}

/// The words a program said last, on `screen` from the row numbered `own` on.
fn last_words(screen: &vt::Screen, own: u64) -> Option<String> {
    // What it drew there is no word of why.
    if screen.modes().alt_screen {
        return None;
    }
    let first = own.saturating_sub(screen.history_total()) as usize;
    let rows = screen.rows();
    let said = rows.iter().skip(first).rfind(|row| !row.trim().is_empty())?;
    Some(said.trim().chars().filter(|c| !c.is_control()).take(WHY).collect())
}

impl Core {
    fn look_again(&self, id: u32, delay: Duration) {
        let _ = self.kq.after(TIMER + id as usize, delay.max(Duration::from_millis(1)));
    }

    /// The Terminal a word names.
    pub(super) fn named(&self, id: &str) -> Result<u32, String> {
        id.parse().ok().filter(|id| self.terminals.contains_key(id)).ok_or_else(|| format!("no terminal {id}"))
    }

    /// How the agent in Terminal `id` stands with sleep, if it is awake. One
    /// at work is told at once: it reports many times a second.
    pub(super) fn stands(&mut self, id: u32) -> Stands {
        self.stands_as(id, false)
    }

    /// The same; `hard` of one that is to be ended whatever it is at.
    fn stands_as(&mut self, id: u32, hard: bool) -> Stands {
        let Some(t) = self.terminals.get(&id).filter(|t| t.rest.sleeper.is_none() && !t.ended && t.exit_status.is_none()) else { return Stands::Never };
        let layout = &self.layout;
        if !self.keeper_current || layout.opener(id).is_some() || layout.consultations.latest(id).is_some() {
            return Stands::Never;
        }
        let app = agent(id, t, layout).filter(|_| !layout.gone(id)).map(|told| told.app).unwrap_or_default();
        let Some(agent) = Agent::offered(&app).or(t.typed.agent).or_else(|| Agent::offered(layout.program(id))).filter(|agent| SLEEP.contains(agent)) else { return Stands::Never };
        // Also one that was typed to a shell, or came back in front of one.
        if layout.program(id) == "moonship" || layout.resumes_by(id).any(|(_, told)| crate::chat::opened_by(&told.argv).is_some()) {
            return if self.shows_its_agent(id) { Stands::Not(asleep::A_CHAT) } else { Stands::Never };
        }
        if t.typed.stopped {
            return Stands::Not(asleep::STOPPED);
        }
        if !hard && let Some(why) = self.at_work(id) {
            return Stands::Not(why);
        }
        let way = match self.way_back(id, agent) {
            Ok(way) => way,
            Err(why) => return Stands::Not(why),
        };
        // Claude Code tells how to resume it before anything was said, and
        // finds nothing then.
        if agent == Agent::Claude && self.terminals.get(&id).is_some_and(|t| t.rest.said != way.session) {
            if crate::chat::record_there(way.pid, &way.session).is_none() {
                return Stands::Not(asleep::NOTHING_SAID);
            }
            if let Some(t) = self.terminals.get_mut(&id) {
                t.rest.said.clone_from(&way.session);
            }
        }
        Stands::Can(Box::new(way))
    }

    /// Why the agent in Terminal `id` is at something it is not to be put to
    /// sleep in, where it is.
    fn at_work(&self, id: u32) -> Option<&'static str> {
        let t = self.terminals.get(&id)?;
        let layout = &self.layout;
        let record = speaking(t.screen.records()).filter(|_| !layout.gone(id));
        if record.is_some_and(in_turn) {
            return Some(asleep::WORKING);
        }
        let blocked = record.map(|record| record.status).or_else(|| layout.inferred(id).map(|(status, _)| status)) == Some(vt::Status::Blocked);
        if blocked || layout.questions.count(id) > 0 {
            return Some(asleep::ASKS);
        }
        if list::plan_stop(t).is_some_and(|stop| stop.case == crate::plan_stop::Case::GoesOn) {
            return Some(asleep::LATER);
        }
        let works = |helper: &u32| matches!(layout.since_of(*helper), Some((Phase::Works | Phase::Asks, _)));
        let helped = layout.consultations.all().iter().any(|turn| turn.question.parent == id && (turn.open() || turn.unread)) || layout.helpers_of(id).iter().any(works);
        helped.then_some(asleep::HELPER)
    }

    /// Whether the chat in Terminal `id` has its agent's own program in front.
    fn shows_its_agent(&self, id: u32) -> bool {
        let top = self.terminals.get(&id).map_or(0, |t| t.pid);
        let front = self.chat_program(id).and_then(|chat| Some((chat, sys::process(chat)?.foreground)));
        front.is_some_and(|(chat, front)| front > 0 && front != chat && front != top)
    }

    /// How the conversation of `agent` in Terminal `id` is opened again, or
    /// why not: as the nearest of its programs that still run told, and of a
    /// Codex that tells nothing, as it was found to show.
    fn way_back(&self, id: u32, agent: Agent) -> Result<Way, &'static str> {
        let unsaid = if self.layout.marks(id) == 0 { asleep::NOTHING_SAID } else { asleep::NO_WAY_BACK };
        // One in the background goes on there.
        if self.layout.teller(id).is_some_and(|(_, own)| !own) {
            return Err(asleep::IN_BACKGROUND);
        }
        let told = || self.layout.resumes_by(id).filter(|(pid, told)| told.uid == sys::uid() && sys::process(*pid).is_some_and(|process| process.started == told.started));
        let trusted = told().filter_map(|(pid, told)| Some((pid, told, resume::trusted(&told.argv).filter(|command| command.first().is_some_and(|first| first == agent.name()))?)));
        let nearest = trusted.min_by_key(|(_, told, _)| (told.depth, std::cmp::Reverse(told.time)));
        let (pid, command, folder) = match nearest {
            // In a program of its own, as tmux, it is not this Terminal's.
            Some((_, told, _)) if told.depth == u32::MAX => return Err(asleep::KEPT_OPEN),
            Some((pid, told, command)) => (pid, command, Some(if told.cwd.is_empty() { &told.folder } else { &told.cwd }).filter(|folder| !folder.is_empty()).cloned()),
            None if agent == Agent::Pi && told().any(|(_, told)| resume::with_more(&told.argv)) => return Err(asleep::OWN_OPTIONS),
            None => {
                let shown = self.layout.conversation(id).filter(|shown| agent == Agent::Codex && shown.agent == "codex").ok_or(unsaid)?;
                (shown.pid, codex::resumed(&shown.session), shown.folder)
            }
        };
        let (session, started) = (command.get(2).cloned().ok_or(unsaid)?, sys::process(pid).ok_or(unsaid)?.started);
        // Antigravity's is kept from when it was shown last.
        if agent == Agent::Antigravity && antigravity::shows(pid).is_none_or(|(shows, _)| shows != session) {
            return Err(asleep::NOTHING_SAID);
        }
        let folder = folder.or_else(|| self.layout.folder(id).map(str::to_owned)).ok_or(asleep::FOLDER_GONE)?;
        Ok(Way { agent, pid, started, session, command, folder })
    }

    /// `sleep-look ID [knowing KINDS|hard]`: why the agent in a Terminal is not
    /// to be put to sleep now, or all that who asks has to look at first. One
    /// that heard no Stop is ended as it is, `hard`, to be started again.
    pub(super) fn sleep_look(&mut self, id: &str, hard: bool) -> Result<String, String> {
        let Ok(id) = self.named(id) else { return Ok(J::obj().with("why", asleep::NOT_ONE).text()) };
        if self.terminals.get(&id).is_some_and(|t| t.asleep().is_none()) {
            self.check_left(id);
            self.find_untold(id);
        }
        if let Some(sleeper) = self.terminals.get(&id).and_then(|t| t.rest.sleeper.as_deref()) {
            let told = J::obj();
            return Ok(if sleeper.on_its_way() { told.with("why", asleep::ON_ITS_WAY) } else { told.with("asleep", true) }.text());
        }
        let way = match self.stands_as(id, hard) {
            Stands::Never => return Ok(J::obj().with("why", asleep::NOT_ONE).text()),
            Stands::Not(why) => return Ok(J::obj().with("why", why).text()),
            Stands::Can(way) => way,
        };
        let key = sleeper::key().ok_or(asleep::NO_ROOM)?;
        let path = sleeper::conversation(&key).ok_or(asleep::NO_ROOM)?;
        let Some(t) = self.terminals.get(&id) else { return Err(format!("no terminal {id}")) };
        // Claude Code says at the end of a turn how many commands go on, or has
        // a record for each while it runs.
        let records = t.screen.records();
        let said = speaking(records).and_then(leaves).unwrap_or_default();
        let runs = records.iter().filter(|record| !record.id.is_empty() && record.status == vt::Status::Working).count().max(said);
        Ok(J::obj()
            .with("agent", way.agent.name())
            .with("pid", f64::from(way.pid))
            .with("started", way.started)
            .with("session", way.session)
            .with("folder", way.folder)
            .with("profile", self.layout.profile(id))
            .with("extras", self.layout.extras(id))
            .with("top", f64::from(t.pid))
            .with("typed", self.typed_there(id))
            .with("followed", self.layout.conversation(id).is_some())
            .with("runs", runs as f64)
            .with("key", key)
            .with("path", path.to_string_lossy().into_owned())
            .with("reports", t.screen.records_version())
            .with("keys", t.rest.typed)
            .with("just", t.keyed.is_some_and(|keyed| keyed.just(Instant::now())))
            .with("tells", self.tells(id))
            .with("drawn", t.received)
            .text())
    }

    /// Whether the agent in Terminal `id` tells its Status. Of one that does
    /// not, nobody knows but by its screen whether it works.
    fn tells(&self, id: u32) -> bool {
        !self.layout.gone(id) && self.terminals.get(&id).is_some_and(|t| speaking(t.screen.records()).is_some())
    }

    /// Whether the agent in Terminal `id` was typed to a shell, which goes on
    /// after it.
    fn typed_there(&self, id: u32) -> bool {
        SHELLS.contains(&self.layout.program(id))
    }

    /// `sleep-now ID LOOKED`: puts it to sleep as it was looked at, unless it
    /// told something or something was typed there since. `sleep-hard` of one
    /// that is ended whatever it is at: it is the same one still.
    ///
    /// Its record and its last screen are kept before its program ends, so
    /// that a full disk leaves it awake; and all is as of a sleeper in the
    /// turn that has it hung up, so that nobody finds neither.
    pub(super) fn sleep_now(&mut self, id: &str, looked: &str, hard: bool) -> Result<String, String> {
        let id = self.named(id)?;
        let looked = J::parse(looked).ok_or(asleep::BEGAN)?;
        let way = match self.stands_as(id, hard) {
            Stands::Never => return Err(asleep::NOT_ONE.into()),
            Stands::Not(why) => return Err(why.into()),
            Stands::Can(way) => way,
        };
        let followed = self.layout.conversation(id).is_some();
        let (typed, since) = (self.typed_there(id), self.layout.since_of(id));
        let Some(t) = self.terminals.get(&id) else { return Err(format!("no terminal {id}")) };
        let same = |name: &str, now: u64| looked.num(name) == Some(now as f64);
        // A message on its way into its field, paste first and Return after,
        // is neither sent nor lost.
        let quiet = !self.gates.contains_key(&id) && same("reports", t.screen.records_version()) && same("keys", t.rest.typed) && (self.tells(id) || same("drawn", t.received));
        if !(quiet || hard) || !same("pid", way.pid as u64) || !same("started", way.started) || looked.str("session") != Some(&way.session) {
            return Err(asleep::BEGAN.into());
        }
        let words = |name: &str| looked.arr(name).iter().filter_map(|word| word.as_str().map(str::to_owned)).collect::<Vec<_>>();
        let told = agent(id, t, &self.layout);
        let resting = speaking(t.screen.records()).and_then(leaves).is_some();
        let sleeper = Sleeper {
            owner: self.owner,
            terminal: id,
            key: looked.str("key").unwrap_or_default().to_owned(),
            since: seconds(),
            agent: way.agent,
            said: told.filter(|told| !told.inferred && !resting).map(|told| told.message).unwrap_or_default(),
            called: self.layout.called(id).to_owned(),
            session: way.session,
            command: way.command,
            words: words("words"),
            folder: way.folder,
            home: looked.arr("home").iter().filter_map(|one| Some((one.as_arr().first()?.as_str()?.to_owned(), one.as_arr().get(1)?.as_str().map(str::to_owned)))).collect(),
            typed,
            followed,
            there: looked.flag("there"),
            failed: matches!(since, Some((Phase::Failed, _))),
            quiet: since.map_or(0, |(_, since)| since),
            size: (t.cols, t.rows),
            programs: looked.arr("programs").iter().filter_map(|one| Some((one.as_arr().first()?.as_num()? as Pid, one.as_arr().get(1)?.as_num()? as u64))).filter(|(pid, _)| *pid > 1).collect(),
            state: State::Asleep,
        };
        let laid = laid_down(&t.screen);
        if sleeper.keep_screen(&checkpoint(&laid, t.last_checkpoint as usize)).and_then(|()| sleeper.write()).is_err() {
            sleeper.forget();
            return Err(asleep::NO_ROOM.into());
        }
        self.falls_asleep(id, sleeper, laid);
        self.flush_kept();
        self.send_keeper(&ToKeeper::Close { id });
        Ok(String::new())
    }

    /// Terminal `id` is a sleeper's from here on, with the `screen` it is
    /// looked at by. Who watches it or waits for its program stays.
    fn falls_asleep(&mut self, id: u32, sleeper: Sleeper, screen: vt::Screen) {
        let Some(t) = self.terminals.get_mut(&id) else { return };
        t.screen = screen;
        (t.ended, t.exit_status, t.paused) = (true, Some(0), false);
        (t.repaint, t.opened, t.line_at, t.typed) = (None, None, None, Typed::default());
        let typed = t.rest.typed;
        t.rest = Rest { sleeper: Some(Box::new(sleeper)), typed, at: Some(Instant::now()), hung: Some(Instant::now()), ..Rest::default() };
        let viewers: Vec<RawFd> = t.viewers.iter().filter(|fd| !t.stale.contains(fd)).copied().collect();
        self.codexes.remove(&id);
        self.antigravities.remove(&id);
        self.held.remove(&id);
        self.looks.remove(&id);
        self.gates.remove(&id);
        self.layout.sleeps(id);
        self.keep_layout_now();
        for fd in viewers {
            self.send_screen(fd, id);
        }
        self.changed.insert(id);
        self.look_again(id, LOOK_AGAIN);
    }

    /// The timer of the sleeper in Terminal `id`.
    pub(super) fn sleep_timer(&mut self, id: u32) {
        let Some(t) = self.terminals.get_mut(&id) else { return };
        let since = t.rest.at.get_or_insert_with(Instant::now).elapsed();
        let over = t.rest.over;
        match t.rest.sleeper.as_deref().map(|sleeper| sleeper.state.clone()) {
            None => {}
            Some(State::Started | State::Drawn) if over.is_some() => self.woke_and_ended(id),
            Some(State::Started) if since >= silence() => self.did_not_wake(id, asleep::SILENT.into()),
            Some(State::Started) => self.look_again(id, silence() - since),
            Some(State::Drawn) => {
                self.find_untold(id);
                // Not all tell: what those show is looked for.
                if since < FOLLOWED && self.terminals.get(&id).is_some_and(|t| t.rest.sleeper.is_some()) {
                    self.look_again(id, LOOK_FOR);
                }
                self.wake_next();
            }
            Some(State::Called) if since >= silence() && self.end_programs(id) => self.did_not_wake(id, asleep::SILENT.into()),
            Some(State::Asleep | State::Called | State::NotWoken(_)) => {
                if self.end_programs(id) {
                    self.look_again(id, LOOK_AGAIN);
                }
                self.wake_next();
            }
        }
    }

    /// Sees to it that the programs of the sleeper in Terminal `id` end, which
    /// were hung up with it: what is left of them in a session of its own is
    /// told so a moment later, and then killed. Whether any is still there.
    fn end_programs(&mut self, id: u32) -> bool {
        let Some(rest) = self.terminals.get_mut(&id).map(|t| &mut t.rest) else { return false };
        let since = rest.hung.get_or_insert_with(Instant::now).elapsed();
        let Some(sleeper) = rest.sleeper.as_deref_mut() else { return false };
        let had = sleeper.programs.len();
        // The first is the agent's own, and that one is waited for.
        if since >= LEFT {
            sleeper.programs.truncate(1);
        }
        let left = sleeper.left().to_vec();
        let sign = if since >= KILL { Some(sys::SIGKILL) } else { (since >= HANG_UP).then_some(sys::SIGHUP) };
        if rest.signed != sign
            && let Some(sign) = sign
        {
            rest.signed = Some(sign);
            for &(pid, _) in &left {
                let _ = sys::signal_process(pid, sign);
                let _ = sys::signal_process(pid, sys::SIGCONT);
            }
        }
        if left.is_empty() && had > 0 {
            self.keep_sleeper(id);
        }
        !left.is_empty()
    }

    /// Writes the record of the sleeper in Terminal `id` as it is now. One that
    /// cannot be written, as on a full disk, is as it was before, which wakes
    /// the same agent, and is written again ([`Core::keep_sleepers`]).
    fn keep_sleeper(&mut self, id: u32) {
        let Some(t) = self.terminals.get_mut(&id) else { return };
        let before = t.rest.unkept.take();
        let Some(sleeper) = t.rest.sleeper.as_deref() else { return };
        let Err(e) = sleeper.write() else { return self.flush_kept() };
        t.rest.unkept = Some(sys::is_full(&e));
        if before.is_none() {
            eprintln!("moonship: what the agent asleep in Terminal {id} came to is not kept yet: {e}");
        }
        self.keeps_again();
    }

    /// Writes the records again that could not be written: whether the disk has
    /// room for all of them. One brought back after a restart has that of the
    /// Keeper before until then.
    pub(super) fn keep_sleepers(&mut self) -> bool {
        let unkept: Vec<u32> = self.terminals.iter().filter(|(_, t)| t.rest.unkept.is_some()).map(|(&id, _)| id).collect();
        unkept.into_iter().for_each(|id| self.keep_sleeper(id));
        !self.terminals.values().any(|t| t.rest.unkept == Some(true))
    }

    /// Keeps the screen of the sleeper in Terminal `id` as it is now: nobody
    /// else has it.
    pub(super) fn keep_sleepers_screen(&mut self, id: u32) {
        let Some(t) = self.terminals.get_mut(&id) else { return };
        let (size, last) = ((t.cols, t.rows), t.last_checkpoint as usize);
        let Some(sleeper) = t.rest.sleeper.as_deref_mut().filter(|sleeper| sleeper.state != State::Drawn) else { return };
        sleeper.size = size;
        if sleeper.keep_screen(&checkpoint(&t.screen, last)).is_ok() {
            self.keep_sleeper(id);
        }
    }

    /// Notes that the sleeper in Terminal `id` is in `state` now, for all who
    /// see it.
    fn sleeper_is(&mut self, id: u32, state: State) {
        if let Some(t) = self.terminals.get_mut(&id)
            && let Some(sleeper) = t.rest.sleeper.as_deref_mut()
        {
            sleeper.state = state;
            t.rest.at = Some(Instant::now());
        }
        self.keep_sleeper(id);
        self.changed.insert(id);
        self.layout_changed = true;
    }

    /// `wake-now ID`: starts it again in its conversation, as its turn comes.
    /// It is on its way when this answers. One that is awake is.
    pub(super) fn wake_now(&mut self, id: &str) -> Result<String, String> {
        let id = self.named(id)?;
        self.call(id);
        Ok(String::new())
    }

    pub(super) fn call(&mut self, id: u32) {
        if self.terminals.get(&id).and_then(|t| t.asleep()).is_some_and(|sleeper| !sleeper.wakes()) {
            self.sleeper_is(id, State::Called);
            self.wake_next();
        }
    }

    /// Starts those that were called, in the order they were, each once its
    /// old programs are gone: two never have one conversation. Not many at a
    /// time, for what each takes as it starts; and none on the way to another
    /// version of this Core, which goes on with it.
    pub(super) fn wake_next(&mut self) {
        while self.handoff.is_none() {
            let states = || self.terminals.values().filter_map(|t| Some((&t.rest.sleeper.as_deref()?.state, t.rest.at)));
            let starting = states().filter(|(state, at)| **state == State::Started || **state == State::Drawn && at.is_some_and(|at| at.elapsed() < STARTING)).count();
            if starting >= AT_ONCE {
                return;
            }
            let called = self.terminals.iter_mut().filter_map(|(&id, t)| {
                let sleeper = t.rest.sleeper.as_deref_mut().filter(|sleeper| sleeper.state == State::Called)?;
                sleeper.left().is_empty().then_some((t.rest.at, id))
            });
            let Some((_, id)) = called.min() else { return };
            if let Err(why) = self.start_again(id) {
                self.did_not_wake(id, why);
            }
        }
    }

    /// Starts the agent that sleeps in Terminal `id` again in its
    /// conversation: in its folder and its home, through its profile, with the
    /// words it had, and behind a shell where it was typed to one that can go on
    /// after it. Never through another account. An error is why not, in a
    /// person's words.
    fn start_again(&mut self, id: u32) -> Result<(), String> {
        let Some((sleeper, size)) = self.terminals.get(&id).and_then(|t| Some((t.rest.sleeper.as_deref()?.clone(), (t.cols, t.rows)))) else { return Ok(()) };
        let own = self.layout.workspaces.get(&id).cloned();
        let (at, row) = self.wakes_elsewhere(id).unwrap_or_else(|| (sleeper.again(), own));
        // Someone opened it by hand meanwhile.
        if let Some(there) = self.open_elsewhere(id, sleeper.agent.chat_name(), &sleeper.session, sleeper.keeps().as_deref()) {
            return Err(asleep::open_in(there));
        }
        let (named, extras) = (self.layout.profile(id).to_owned(), self.layout.extras(id).to_owned());
        let profiles = crate::profiles::read();
        if let Some(why) = profiles.away(&named) {
            return Err(why);
        }
        let through = Some(crate::profiles::Through { profile: &named, extras: &extras }).filter(|through| !through.profile.is_empty());
        let profile = match through {
            Some(through) => profiles.start(&[], Some(through), "")?,
            None => None,
        };
        let failed = |e: io::Error| e.to_string();
        let exe = self.exe.to_str().ok_or("Use a UTF-8 executable path")?.to_owned();
        let (shell, env) = projects::startup("", "", None, &Default::default())?;
        let command = crate::launch::back(&exe, &at.command, &at.words, &at.folder, &sleeper.home, at.there);
        let login = env.iter().find_map(|pair| pair.strip_prefix("SHELL=")).or(shell.first().map(String::as_str)).unwrap_or_default().to_owned();
        let typed = sleeper.typed;
        let argv = if typed {
            let theirs: Vec<String> = profile.iter().flat_map(|start| &start.env).map(|(name, _)| name.clone()).collect();
            resume::woken(&login, &exe, id, &self.launch_argv(&shell, false).map_err(failed)?, command, &theirs).ok_or("Cannot start the shell. Check the settings on this computer.")?
        } else {
            command
        };
        let token = (sys::uid() != 0).then(resume::token).flatten();
        self.make_ready(profile.as_ref(), &[]);
        let mut env = self.environment(id, &at.folder, row.as_deref(), &env, token.as_deref(), profile.as_ref());
        if let Some(first) = row.as_deref().and_then(|workspace| self.projects.ports(workspace)) {
            crate::projects::ports::tell(&mut env, first);
        }
        let program = argv.first().and_then(|name| find_program(name, &env)).and_then(|path| path.to_str().map(str::to_owned)).ok_or("Moonship's own program is not there any more.")?;
        self.send_keeper(&ToKeeper::Open {
            id,
            program,
            argv,
            env: env.iter().map(|(name, value)| format!("{name}={value}")).collect(),
            cwd: at.folder,
            cols: size.0,
            rows: size.1,
        });
        if let Some(token) = token {
            self.layout.set_token(id, token);
            self.memory_changed = true;
        }
        if !typed {
            self.layout.set_program(id, sleeper.agent.name().to_owned());
        }
        let Some(t) = self.terminals.get_mut(&id) else { return Ok(()) };
        (t.pid, t.ended, t.exit_status, t.paused, t.written) = (0, false, None, false, None);
        (t.received, t.checkpointed, t.ticked) = (0, 0, 0);
        t.opened = Some(Instant::now());
        (t.rest.over, t.rest.told, t.rest.signed) = (None, None, None);
        // The Keeper has the screen as it lies, and so has the next Core.
        let (cell, screen) = (t.screen.cell_pixels().filter(|_| self.keeper_link >= 2), checkpoint(&t.screen, t.last_checkpoint as usize));
        self.send_keeper_screen(id, screen, |screen| ToKeeper::Resize { id, cols: size.0, rows: size.1, upto: 0, screen, cell });
        self.sleeper_is(id, State::Started);
        self.look_again(id, silence());
        Ok(())
    }

    /// The program that woke in Terminal `id` writes for the first time: the
    /// Terminal is its again. All who see it are told so before what it
    /// wrote, and its words begin under what stood there, with a cursor. The
    /// field of the one that slept goes: nobody types there any more, and it
    /// would be taken for that of the new one while this asks something first.
    pub(super) fn rises(&mut self, id: u32) {
        self.sleeper_is(id, State::Drawn);
        let Some(t) = self.terminals.get_mut(&id) else { return };
        let row = t.screen.cursor().row;
        let begin = match t.rest.sleeper.as_deref().and_then(|sleeper| crate::chat::field_begins(&t.screen, sleeper.agent)) {
            Some(field) => format!("\x1b[{};1H\x1b[J\x1b[?25h", field + 1),
            None if t.screen.rows().get(row).is_some_and(|row| !row.trim().is_empty()) => "\r\n\x1b[?25h".to_owned(),
            None => "\x1b[?25h".to_owned(),
        };
        let begin = begin.as_bytes();
        t.screen.forget_records();
        t.screen.feed(begin);
        t.rest.own = t.screen.history_total() + t.screen.cursor().row as u64;
        t.rest.fresh = true;
        t.rest.wrote = Some(Instant::now());
        self.wakes_unread(id);
        self.stamp();
        self.publish();
        let viewers: Vec<RawFd> = self.terminals.get(&id).map(|t| t.viewers.iter().filter(|fd| !t.stale.contains(fd)).copied().collect()).unwrap_or_default();
        for fd in viewers {
            if let Some(client) = self.clients.get_mut(&fd) {
                client.queue_output(begin);
            }
        }
        // A screen rebuilt after a crash is the same.
        self.checkpoint_now(id);
        self.look_again(id, LOOK_FOR);
    }

    /// What nobody read of the agent in Terminal `id` before it slept stays
    /// unread.
    fn wakes_unread(&mut self, id: u32) {
        let unseen = self.layout.unseen(id);
        if let Some(rest) = self.terminals.get_mut(&id).map(|t| &mut t.rest) {
            rest.unread = rest.sleeper.as_deref().filter(|_| unseen).map(|sleeper| (if sleeper.failed { vt::Status::Error } else { vt::Status::Done }, sleeper.said.clone()));
        }
        if !unseen {
            self.layout.judge(id, None);
        }
    }

    /// The Terminals where what an agent came to before it slept was looked at
    /// since it woke: from here on it is told of as any.
    pub(super) fn read_of_the_woken(&mut self) -> Vec<u32> {
        let mut read = Vec::new();
        for (&id, t) in &mut self.terminals {
            if t.rest.unread.is_some() && !self.layout.unseen(id) {
                t.rest.unread = None;
                read.push(id);
            }
        }
        read
    }

    /// Whether what the agent in Terminal `id` reports now, `status`, leaves
    /// the answer it gave before it slept waiting to be read.
    pub(super) fn waits_unread(&mut self, id: u32, status: Option<vt::Status>) -> bool {
        let waits = matches!(status, None | Some(vt::Status::Idle)) && self.layout.unseen(id);
        let Some(unread) = self.terminals.get_mut(&id).map(|t| &mut t.rest.unread) else { return false };
        if !waits {
            *unread = None;
        }
        unread.is_some()
    }

    /// Output of the program in Terminal `id`: whether the Terminal is its. A
    /// sleeper's last words come late, and are in no conversation.
    pub(super) fn writes(&mut self, id: u32) -> bool {
        let Some(t) = self.terminals.get_mut(&id) else { return false };
        match t.rest.sleeper.as_deref().map(|sleeper| &sleeper.state) {
            None => {}
            Some(State::Drawn) => t.rest.wrote = Some(Instant::now()),
            // Not before the Keeper told of its program: until then it is the
            // old one that writes.
            Some(State::Started) if t.pid != 0 => self.rises(id),
            Some(_) => return false,
        }
        true
    }

    /// Looks whether the agent that woke in Terminal `id` is back: once it
    /// tells how to open a conversation again, the one it slept in or another
    /// that a person chose in it since, or works in one. Its record goes. One
    /// that a chat can follow is told of as waking until that finds it again.
    pub(super) fn came_back(&mut self, id: u32) {
        let Some(t) = self.terminals.get(&id) else { return };
        let Some(sleeper) = t.rest.sleeper.as_deref().filter(|sleeper| !sleeper.sleeps()) else { return };
        let works = speaking(t.screen.records()).is_some_and(in_turn);
        let running = |pid: Pid, started: u64| sys::process(pid).is_some_and(|process| process.started == started);
        let tells = self.layout.resumes_by(id).any(|(pid, told)| running(pid, told.started) && resume::trusted(&told.argv).is_some_and(|command| command[0] == sleeper.command[0]));
        let shown = self.layout.conversation(id).is_some();
        if !works && !tells && !shown && t.rest.told.is_none() {
            return;
        }
        let followed = sleeper.followed;
        let Some(t) = self.terminals.get_mut(&id) else { return };
        let since = t.rest.told.get_or_insert_with(Instant::now).elapsed();
        if followed && !shown && since < FOLLOWED {
            return self.look_again(id, FOLLOWED - since);
        }
        self.is_back(id);
    }

    /// The agent in Terminal `id` was in its conversation again: it is one as
    /// any other, and its record goes.
    fn is_back(&mut self, id: u32) {
        let Some(sleeper) = self.terminals.get_mut(&id).and_then(|t| t.rest.sleeper.take()) else { return };
        sleeper.forget();
        self.flush_kept();
        // In front of a shell it is known by its name before it tells a
        // Status again, whatever its program is called.
        self.find_typed(id);
        if let Some(t) = self.terminals.get_mut(&id).filter(|t| t.typed.back) {
            t.typed.agent = Some(sleeper.agent);
        }
        self.changed.insert(id);
        (self.layout_changed, self.restore_changed) = (true, true);
        self.arrived(id);
        self.wake_next();
    }

    /// Whether the agent that woke in Terminal `id` asks something first, as
    /// far as it can be told: it has the Terminal and says nothing of its
    /// conversation, or that it waits.
    pub(super) fn asks_as_it_wakes(&self, id: u32) -> bool {
        let Some(t) = self.terminals.get(&id).filter(|t| t.rest.told.is_none() && t.rest.sleeper.as_deref().is_some_and(|sleeper| sleeper.state == State::Drawn)) else { return false };
        let still = |since: Option<Instant>, long: Duration| since.is_some_and(|at| at.elapsed() >= long);
        let blocked = || speaking(t.screen.records()).map(|record| record.status).or_else(|| self.layout.inferred(id).map(|(status, _)| status)) == Some(vt::Status::Blocked);
        blocked() || still(t.rest.wrote, STILL) || still(t.rest.at, UNTOLD)
    }

    /// `woke ID`: whether the agent that woke in a Terminal came as far as
    /// its conversation, so that its shell may follow it.
    pub(super) fn woke(&mut self, id: &str) -> Result<String, String> {
        let id = self.named(id)?;
        self.find_untold(id);
        self.came_back(id);
        let back = self.terminals.get(&id).is_some_and(|t| t.rest.sleeper.is_none() || t.rest.told.is_some());
        // It has ended, so that no chat finds it any more.
        if back {
            self.is_back(id);
        }
        Ok(if back { "yes" } else { "no" }.into())
    }

    /// The Terminal of the sleeper that was started in `id` has ended, or its
    /// program has, with `status`. True where it is a sleeper's: nobody is
    /// told of an end.
    pub(super) fn sleeper_ended(&mut self, id: u32, status: Option<i32>) -> bool {
        let Some(t) = self.terminals.get_mut(&id) else { return false };
        match t.rest.sleeper.as_deref().map(|sleeper| &sleeper.state) {
            None => return false,
            // Of the old one still.
            Some(State::Started) if t.pid == 0 => return true,
            Some(State::Started | State::Drawn) => {}
            Some(_) => return true,
        }
        // It was back, and a chat had not found it yet.
        if t.rest.told.is_some() {
            self.is_back(id);
            return false;
        }
        // Its end and that of its output come one after the other, and what
        // it wrote last before the second.
        let both = if status.is_some() { t.ended } else { t.rest.over.is_some() };
        t.ended |= status.is_none();
        t.rest.over = status.or(t.rest.over).or(Some(0));
        if both { self.woke_and_ended(id) } else { self.look_again(id, LAST_WORDS) }
        true
    }

    /// The Keeper could not start what was to wake in Terminal `id`, for
    /// `reason`. True where a sleeper was.
    pub(super) fn did_not_open(&mut self, id: u32, reason: &str) -> bool {
        let starts = self.terminals.get(&id).and_then(|t| t.rest.sleeper.as_deref()).is_some_and(|sleeper| sleeper.state == State::Started);
        if starts {
            self.did_not_wake(id, reason.to_owned());
        }
        starts
    }

    /// The program that woke in Terminal `id` ended before it was back in its
    /// conversation: it sleeps on, with why.
    fn woke_and_ended(&mut self, id: u32) {
        let Some(t) = self.terminals.get(&id) else { return };
        let Some(sleeper) = t.rest.sleeper.as_deref() else { return };
        let code = t.rest.over.and_then(crate::projects::actions::exit_code);
        let why = match sleeper.state {
            State::Drawn => last_words(&t.screen, t.rest.own),
            _ => code.and_then(|code| crate::launch::not_back(code, sleeper.agent)),
        };
        self.did_not_wake(id, why.unwrap_or_else(|| asleep::ENDED.into()));
    }

    /// The sleeper in Terminal `id` did not wake: it sleeps on as before, and
    /// says why, also in a notification. The next Return tries again.
    fn did_not_wake(&mut self, id: u32, why: String) {
        let Some(t) = self.terminals.get(&id) else { return };
        let Some(sleeper) = t.rest.sleeper.as_deref() else { return };
        let mut sleeper = Sleeper { state: State::NotWoken(why.clone()), ..sleeper.clone() };
        // One that never started has nothing to end.
        if !t.ended || t.pid != 0 && t.rest.over.is_some() {
            let top = t.pid;
            let its = |&pid: &Pid| top > 0 && sys::session(pid) == Some(top);
            sleeper.programs.extend(sys::processes().into_iter().filter(its).filter_map(|pid| Some((pid, sys::process(pid)?.started))));
        }
        let laid = laid_down(&t.screen);
        let _ = sleeper.keep_screen(&checkpoint(&laid, t.last_checkpoint as usize));
        self.falls_asleep(id, sleeper, laid);
        self.keep_sleeper(id);
        self.send_keeper(&ToKeeper::Close { id });
        // One that did not get to another place is woken in its own, and what
        // is told is why.
        if !self.did_not_arrive(id, &why) {
            self.layout.needs_again(id);
        }
        (self.layout_changed, self.memory_changed) = (true, true);
        self.wake_next();
    }

    /// What whoever writes into Terminal `id` hears while its agent sleeps, or
    /// is on its way awake: nothing goes to a program then. Return wakes it,
    /// from whichever window or phone, and those right after are taken too, as
    /// many as somebody presses who sees nothing happen. Words are refused, so
    /// that who wrote them still has them: a phone puts a message back into its
    /// field.
    pub(super) fn typed_asleep(&mut self, id: u32, bytes: &[u8]) -> Option<Reply> {
        let t = self.terminals.get_mut(&id)?;
        let points = only_points(bytes);
        if !points {
            t.rest.typed += 1;
            t.rest.before = None;
            let since = t.rest.at.map(|at| at.elapsed());
            t.rest.fresh &= is_return(bytes) && since.is_some_and(|since| since < SECOND_RETURN);
            if t.rest.fresh {
                return Some(Reply::Done);
            }
        }
        let sleeper = t.asleep()?;
        if !points && has_words(bytes) {
            return Some(Reply::Failed { reason: sleeper.stands() });
        }
        if is_return(bytes) {
            self.call(id);
        }
        Some(Reply::Done)
    }

    /// What a chat that follows the agent in Terminal `id` is told while that
    /// sleeps, and until it is found awake in its conversation: never that
    /// there is none, which would end the chat.
    pub(super) fn sleeper_talk(&mut self, id: u32) -> Option<Reply> {
        self.came_back(id);
        let t = self.terminals.get(&id)?;
        let sleeper = t.rest.sleeper.as_deref()?;
        if !sleeper.followed {
            return Some(Reply::Failed { reason: "This Terminal tells of no conversation.".into() });
        }
        let (status, message) = match &sleeper.state {
            State::Asleep => (asleep::TALK_ASLEEP, ""),
            State::Called | State::Started => (asleep::TALK_WAKING, ""),
            State::Drawn if self.asks_as_it_wakes(id) => (asleep::TALK_WAKING, asleep::ASKS),
            State::Drawn => (asleep::TALK_WAKING, ""),
            State::NotWoken(why) => (asleep::TALK_NOT_WOKEN, why.as_str()),
        };
        Some(Reply::Talk {
            session: sleeper.session.clone(),
            folder: sleeper.folder.clone(),
            pid: 0,
            status: status.into(),
            kind: sleeper.conversation().map(|path| path.to_string_lossy().into_owned()).unwrap_or_default(),
            message: message.into(),
            reports: t.screen.records_version(),
            agent: sleeper.agent.chat_name().into(),
            keys: t.rest.typed,
            cut: self.list.rows.is_cut(id),
        })
    }

    /// Every sleeper, with its Terminal.
    pub(super) fn sleepers(&self) -> impl Iterator<Item = (u32, &Sleeper)> {
        self.terminals.iter().filter_map(|(&id, t)| Some((id, t.rest.sleeper.as_deref()?)))
    }

    /// Takes up the sleepers of this Keeper's Terminals as the Core before
    /// left them, before the layout is taken, which names their tabs. The
    /// Keeper holds nothing of those that sleep: `handed` says whether that
    /// Core handed their Terminals on itself.
    pub(super) fn take_sleepers(&mut self, handed: bool) {
        for mut sleeper in sleeper::all() {
            if sleeper.owner != self.owner {
                continue;
            }
            let id = sleeper.terminal;
            let live = self.terminals.get(&id).map(|t| !t.ended && t.exit_status.is_none());
            if live == Some(true) {
                // Hung up is only what sleeps: that Core ended before it came
                // to that, and the agent is awake.
                if sleeper.sleeps() && sleeper.state != State::Started {
                    sleeper.forget();
                    continue;
                }
                let Some(t) = self.terminals.get_mut(&id) else { continue };
                if t.received > 0 && sleeper.state == State::Started {
                    t.screen.feed(b"\x1b[?25h");
                    sleeper.state = State::Drawn;
                }
                let drawn = sleeper.state == State::Drawn;
                t.rest = Rest { sleeper: Some(Box::new(sleeper)), at: Some(Instant::now()), wrote: Some(Instant::now()), ..Rest::default() };
                if drawn {
                    self.wakes_unread(id);
                }
                self.look_again(id, STARTING);
                continue;
            }
            let started = matches!(sleeper.state, State::Started | State::Drawn);
            // One that ended while it woke, and no Core was there to hear it.
            let over = (started && live.is_some()).then_some(0);
            if live.is_none() || !handed && !started {
                self.terminals.insert(id, sleeper.laid());
            }
            // Its program was not started after all.
            if started && live.is_none() {
                sleeper.state = State::Called;
            }
            let Some(t) = self.terminals.get_mut(&id) else { continue };
            (t.ended, t.exit_status) = (true, Some(0));
            t.rest = Rest { sleeper: Some(Box::new(sleeper)), at: Some(Instant::now()), over, ..Rest::default() };
            // The Keeper does not know of a number a Core gave a sleeper.
            self.next_id = self.next_id.max(id.saturating_add(1));
            if live.is_some() && !handed {
                self.send_keeper(&ToKeeper::Close { id });
            }
            self.look_again(id, Duration::ZERO);
        }
    }

    /// Removes the files of sleepers that nobody can wake any more. Those of
    /// the Terminals that wait to be brought back stay, and those of another
    /// Keeper that lives: all, while it cannot be told which wait.
    pub(super) fn clear_sleepers(&self) {
        let Some(path) = &self.restore_path else { return };
        let waits = restore::waits::waits(path, self.owner, &BTreeMap::new());
        if !waits.unread.is_empty() || !waits.damaged.is_empty() {
            return;
        }
        let here = |sleeper: &Sleeper| self.terminals.get(&sleeper.terminal).is_some_and(|t| t.rest.sleeper.is_some());
        sleeper::clear(|sleeper| {
            let owner = sleeper.owner;
            if owner == self.owner { here(sleeper) } else { waits.sessions.iter().any(|session| session.saved.owner == owner) || restore::waits::lives(owner) }
        });
    }

    /// `sleeper` of a Terminal of before a reboot sleeps on in Terminal `id`:
    /// nothing is started. Its record is written once the Keeper knows of it
    /// ([`Core::keep_sleepers`]): until then it is that of the one before.
    pub(super) fn sleeps_on(&mut self, id: u32, sleeper: Sleeper) {
        let state = match sleeper.state {
            State::NotWoken(why) => State::NotWoken(why),
            _ => State::Asleep,
        };
        let sleeper = Sleeper { owner: self.owner, terminal: id, programs: Vec::new(), state, ..sleeper };
        let t = Terminal { rest: Rest { at: Some(Instant::now()), unkept: Some(false), ..Rest::default() }, ..sleeper.laid() };
        self.terminals.entry(id).insert_entry(t).get_mut().rest.sleeper = Some(Box::new(sleeper));
        // The Keeper does not know of a number a Core gave a sleeper.
        self.next_id = self.next_id.max(id.saturating_add(1));
        self.changed.insert(id);
    }

    /// The same in a new Terminal of `workspace`. Which one.
    pub(super) fn lay_back(&mut self, sleeper: Sleeper, shell: Option<&str>, profile: (&str, &str), workspace: Option<String>) -> u32 {
        let id = self.next_id;
        self.layout.set_program(id, if sleeper.typed { shell.unwrap_or("sh") } else { sleeper.agent.name() }.to_owned());
        if !profile.0.is_empty() {
            self.layout.set_profile(id, profile.0.to_owned(), profile.1.to_owned());
        }
        self.layout.set_folder(id, sleeper.folder.clone());
        if let Some(workspace) = workspace {
            self.layout.workspaces.insert(id, workspace);
            self.projects.changed();
        }
        self.layout.add(id);
        self.layout.call(id, &sleeper.called);
        self.sleeps_on(id, sleeper);
        if let Some(sleeper) = self.terminals.get(&id).and_then(|t| t.rest.sleeper.as_deref()) {
            self.layout.stamp(id, Some(sleeper.phase()), sleeper.quiet);
        }
        id
    }

    /// The agent that `command` was to open again in Terminal `id` lies down
    /// there instead, as it did not start: for `why`. Whether it can.
    pub(super) fn lies_there(&mut self, id: u32, command: Vec<String>, folder: String, why: &str) -> bool {
        let Some(sleeper) = laid(command, folder, self.owner) else { return false };
        let Some(t) = self.terminals.get(&id) else { return false };
        let sleeper = Sleeper { terminal: id, size: (t.cols, t.rows), state: State::NotWoken(why.to_owned()), ..sleeper };
        let screen = laid_down(&t.screen);
        let _ = sleeper.keep_screen(&checkpoint(&screen, t.last_checkpoint as usize));
        self.falls_asleep(id, sleeper, screen);
        self.keep_sleeper(id);
        self.send_keeper(&ToKeeper::Close { id });
        true
    }
}

/// One that sleeps in the conversation which `command` opens, of an agent that
/// can sleep: all that is known of it is how it is opened, and where.
pub(super) fn laid(command: Vec<String>, folder: String, owner: restore::Owner) -> Option<Sleeper> {
    Some(Sleeper {
        owner,
        terminal: 0,
        key: sleeper::new_key()?,
        since: seconds(),
        agent: Agent::offered(command.first()?).filter(|agent| SLEEP.contains(agent))?,
        said: String::new(),
        called: String::new(),
        session: command.get(2)?.clone(),
        command,
        words: Vec::new(),
        folder,
        home: Vec::new(),
        typed: true,
        followed: false,
        there: false,
        failed: false,
        quiet: 0,
        size: (COLS, ROWS),
        programs: Vec::new(),
        state: State::Asleep,
    })
}

/// `screen` as it is looked at once its program is gone, in a copy: what the
/// person sees stays in its place.
fn laid_down(screen: &vt::Screen) -> vt::Screen {
    let (cols, rows) = screen.size();
    let mut laid = vt::Screen::new(cols, rows);
    laid.feed(&screen.snapshot());
    laid.number_history_from(screen.history_start());
    laid.set_cell_pixels(screen.cell_pixels());
    laid.set_colors(screen.colors());
    laid.take_events();
    laid.lay_down();
    laid
}

impl Sleeper {
    /// Its Terminal, as nothing else holds it: its last screen.
    fn laid(&self) -> Terminal {
        let (cols, rows) = self.size;
        rebuild(Held { id: self.terminal, pid: 0, cols, rows, exit_status: Some(0), ended: true, checkpoint: self.screen(), upto: 0, since: Vec::new() }).0
    }

    /// What goes on in it, as the list has it: what it came to before it fell
    /// asleep, so that its age stays.
    pub(super) fn phase(&self) -> Phase {
        match self.state {
            State::NotWoken(_) => Phase::Failed,
            _ if self.failed => Phase::Failed,
            _ => Phase::Rests,
        }
    }

    /// What a command is told of it: what it said last, or why it did not
    /// wake.
    pub(super) fn says(&self) -> String {
        match &self.state {
            State::NotWoken(why) => asleep::not_woken(why),
            _ => self.said.clone(),
        }
    }

    /// How it stands, as whoever looks at its Terminal reads it.
    fn stands(&self) -> String {
        match &self.state {
            State::NotWoken(why) => asleep::not_woken(why),
            State::Asleep => asleep::PRESS_RETURN.to_owned(),
            _ => asleep::ON_ITS_WAY.to_owned(),
        }
    }

    /// Says in `facts` how it stands. A window or a phone of before shows it
    /// as one that rests, with how to wake it.
    pub(super) fn tell(&self, facts: &mut wire::Facts, unseen: bool) {
        let rested = match (unseen, self.failed) {
            (true, true) => "error",
            (true, false) => "done",
            (false, _) => "idle",
        };
        let (status, sleep, says) = match &self.state {
            State::Asleep => (rested, asleep::ASLEEP, self.said.clone()),
            State::Called | State::Started => (rested, asleep::WAKING, String::new()),
            State::NotWoken(why) => ("error", asleep::NOT_WOKEN, why.clone()),
            // As any that is awake.
            State::Drawn => return,
        };
        (facts.status, facts.message, facts.sleep, facts.sleep_says) = (status.into(), self.stands(), sleep, says);
        (facts.exited, facts.kind, facts.inferred, facts.questions) = (None, String::new(), false, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn return_is_told_from_every_other_key_and_the_mouse_from_typing() {
        assert!([&b"\r"[..], b"\n", b"\x1b[13u", b"\x1bOM"].iter().all(|bytes| is_return(bytes)));
        assert!(![&b"y\r"[..], b" ", b"\x1b[13;2u", b"\x1b[200~\r\x1b[201~", b""].iter().any(|bytes| is_return(bytes)));
        // Behind words it is one too; in a paste it begins a line.
        assert!([&b"\r"[..], b"\x1b[13u", b"fix it\r", b"\x1b[200~two\rlines\x1b[201~\r", b"y\r\x1b[200~a\rb"].iter().all(|bytes| returns(bytes)));
        assert!(![&b"fix it"[..], b"\x1b[13;2u", b"\x1b[13;1:3u", b"\x1b[200~two\rlines\x1b[201~", b"\x1b[200~two\rlines", b""].iter().any(|bytes| returns(bytes)));
        assert!([&b"\x1b[I"[..], b"\x1b[O", b"\x1b[<35;10;4M\x1b[<0;10;4m", b"\x1b[M !!", b"\x1b[35;10;4M"].iter().all(|bytes| only_points(bytes)));
        assert!(![&b"\x1b[A"[..], b"a", b"\x1b[<35;10;4Ma", b"\x1b[M", b"\x1b[3~", b"\x1b"].iter().any(|bytes| only_points(bytes)));
    }

    #[test]
    fn words_are_told_from_keys_that_leave_nothing() {
        assert!([&b"x"[..], b"fix it\r", "ü".as_bytes(), b"\x1b[200~two\rlines\x1b[201~", b"\x1b[Ax", b"\x1b[<35;10;4Ma"].iter().all(|bytes| has_words(bytes)));
        assert!(![&b"\r"[..], b"\r\r", b" ", b"\t", b"\x03", b"\x7f", b"\x1b", b"\x1b[A", b"\x1bOP", b"\x1b[1;5D", b"\x1bb", b"\x1b[200~\r\x1b[201~"].iter().any(|bytes| has_words(bytes)));
    }

    #[test]
    fn the_last_words_are_its_own_and_not_what_stood_there() {
        let mut screen = vt::Screen::new(40, 6);
        screen.feed(b"\x1b[?1049hold words\r\n> ");
        let mut laid = laid_down(&screen);
        assert_eq!((laid.rows()[0].as_str(), laid.cursor().row), ("old words", 2));
        let own = laid.history_total() + laid.cursor().row as u64;
        assert_eq!(last_words(&laid, own), None);
        laid.feed(b"\x1b[31mNo conversation found with ID 7\x1b[0m\r\n\r\n");
        assert_eq!(last_words(&laid, own).as_deref(), Some("No conversation found with ID 7"));
        // Also once it pushed what stood there out.
        laid.feed(b"1\r\n2\r\n3\r\n4\r\n5\r\n6\r\nbye\r\n");
        assert_eq!(last_words(&laid, own).as_deref(), Some("bye"));
    }
}

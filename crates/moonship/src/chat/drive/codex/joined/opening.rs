//! Another conversation in Codex's own program, at the word of its chat
//! ([`crate::chat::drive::open`]): a copy that Codex's server makes, up to
//! before a message; the conversation before that, for Undo; a new one. The
//! program opens it as it opens any, by its own command, which goes into its
//! prompt alone ([`crate::chat::drive::alone`]).
//!
//! The server says when it did: whoever is on a conversation hears of its
//! goal, or that it has none, as a program takes it up, and everyone hears
//! of one that is begun. What the server did not tell the Core's own look at
//! the Terminal does.
//!
//! The conversation before stays whole at the server. It closes one a minute
//! after the last client left it, and what a turn of it started ends then:
//! so this stays on it for as long as something runs there.

use super::*;
use crate::chat::drive::alone::{Alone, Errand, Next, Stands, Went, unmet};
use crate::chat::drive::open::{self, Open, Refusal};
use crate::chat::drive::prompt;
use crate::chat::drive::watch::Wrote;
use vt::Screen;

/// How long before the conversation's own limit this gives up, so that it is
/// this that says why.
const SOONER: Duration = Duration::from_millis(500);
/// How long the words of a command may stand in the prompt once they went
/// in, before they are taken out of it: Codex takes them at once, or leaves
/// them there.
const TAKES: Duration = Duration::from_millis(600);
/// How long a command has to show in the prompt, on a busy computer.
const SHOWS: Duration = Duration::from_secs(1);
/// How often the Core is asked whether the Terminal shows it.
const LOOKS: Duration = Duration::from_millis(100);
/// How long the Core may tell of the conversation before, or of none: it
/// hears of a change from the program.
const CATCHES_UP: Duration = Duration::from_secs(3);
/// How often it is asked what still runs in a conversation that was left.
const RUNS: Duration = Duration::from_secs(30);
/// When one whose first turn began is asked for again: its record is on the
/// disk in a moment.
const BEGINS: Duration = Duration::from_millis(60);
/// What stands under the last answer of a copy as its program opens it.
const FORKED: &str = "Thread forked from";

/// A conversation nothing was said in yet: the server lets nobody join it
/// before its first turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Fresh {
    /// Something was said in it, and this has joined it.
    #[default]
    No,
    Empty,
    /// Its first turn runs: joined at the first of these, given up at the
    /// other.
    Begins(Instant, Instant),
}

/// What the program is asked to show, until it does.
#[derive(Debug)]
pub(super) struct Shows {
    /// The one asked for: none for a new one, until the server tells of it.
    session: Option<String>,
    /// It was made for this.
    copy: bool,
    /// What it says where the program does not.
    failed: fn(&str) -> Refusal,
    /// What the server told of it as this joined it, where it was there.
    joined: Option<J>,
    /// Its command, from the turn after the one that asked on.
    alone: Option<Alone>,
    /// The command went in, and the gate is open again.
    went: bool,
    /// What came of it before the program showed it.
    early: Vec<J>,
    until: Instant,
    looks: Instant,
}

impl Shows {
    /// Whether anything went into the prompt for it.
    fn typed(&self) -> bool {
        self.went || self.alone.as_ref().is_some_and(Alone::typed)
    }

    pub(super) fn wake(&self) -> Instant {
        let next = self.alone.as_ref().map_or(self.looks, Alone::wake);
        next.min(self.until)
    }
}

/// The hints that stand under an empty prompt of Codex's, and are gone with
/// the first letter. Where a row has no room for all it is to tell, as in
/// Plan mode in a narrow Terminal, Codex leaves out the second, and only
/// then the first.
const HINTS: [&str; 2] = ["← for agents", "? for shortcuts"];

/// What the prompt of Codex's own program holds, as Codex 0.179 draws it: a
/// row that begins with `›`, the cursor two columns on; dim words while
/// nothing is written there, and then a hint under it that is gone with the
/// first letter. A list it asks with has `›` before a choice, and no cursor.
pub(super) fn stands(screen: &Screen) -> Stands {
    let (cursor, rows) = (screen.cursor(), screen.size().1 as usize);
    let near = cursor.row.saturating_sub(4)..rows;
    if near.clone().any(|at| prompt::row(screen, at, 0).0.contains("esc to interrupt")) {
        return Stands::Works;
    }
    if !screen.modes().cursor_visible {
        return Stands::Other;
    }
    let Some(first) = begins(screen) else { return Stands::Other };
    let blank = |at: usize| prompt::row(screen, at, 2).1.trim().is_empty();
    let hint = near.clone().map(|at| prompt::row(screen, at, 0).0).any(|row| HINTS.iter().any(|hint| row.contains(hint)));
    if first == cursor.row && cursor.col == 2 && blank(first) && (hint || (first..rows).all(blank)) { Stands::Empty } else { Stands::Words }
}

/// The first row of the prompt the cursor stands in.
fn begins(screen: &Screen) -> Option<usize> {
    (0..=screen.cursor().row).rev().take(24).find(|&at| prompt::row(screen, at, 0).0.starts_with('›'))
}

/// Whether something is typed in the prompt of Codex's own program and not
/// sent, also while an answer runs. A command for the shell has `!` before
/// it. The further rows of a prompt stand two columns in: what stands under
/// an earlier message, which has `›` before it as well, does not.
pub fn unsent(screen: &Screen) -> bool {
    field_typed(screen).unwrap_or(false)
}

/// The same, and none where the cursor stands in no prompt, as in a list.
pub fn field_typed(screen: &Screen) -> Option<bool> {
    let mut typed = false;
    for at in (0..=screen.cursor().row).rev().take(24) {
        let row = prompt::row(screen, at, 0).0;
        typed |= !prompt::row(screen, at, 2).1.trim().is_empty();
        if row.starts_with(['›', '!']) {
            return screen.modes().cursor_visible.then_some(typed);
        }
        if !row.is_empty() && !row.starts_with("  ") {
            return None;
        }
    }
    None
}

/// What is typed there, a line for each row.
pub fn field_words(screen: &Screen) -> String {
    let rows = begins(screen).map_or(0..0, |first| first..screen.cursor().row + 1);
    rows.map(|at| prompt::row(screen, at, 2).1.trim().to_owned()).filter(|row| !row.is_empty()).collect::<Vec<_>>().join("\n")
}

/// The first row of the prompt on a screen that Codex left, wherever the
/// cursor stands: the rule over it, or the row in its color. Under it stand
/// what it works with and its keys, two columns in.
pub fn field_begins(screen: &Screen) -> Option<usize> {
    let empty = |at: usize| prompt::row(screen, at, 0).0.is_empty();
    let below = |at: usize| empty(at) || prompt::rule(screen, at) || prompt::row(screen, at, 0).0.starts_with("  ");
    let at = (0..screen.size().1 as usize).rev().find(|&at| !below(at)).filter(|&at| prompt::row(screen, at, 0).0.starts_with(['›', '!']))?;
    let colored = |at: usize| empty(at) && screen.line(at).first().is_some_and(|cell| cell.style.bg != vt::Color::DEFAULT);
    Some(at.checked_sub(1).filter(|&over| prompt::rule(screen, over) || colored(over)).unwrap_or(at))
}

/// `text` without its spaces: a row that is full breaks a line anywhere.
fn plain(text: &str) -> String {
    text.split_whitespace().collect()
}

/// What is written in the prompt the cursor stands in, up to the cursor.
fn written(screen: &Screen) -> Option<String> {
    begins(screen).map(|first| plain(&(first..=screen.cursor().row).map(|at| prompt::row(screen, at, 2).1).collect::<String>()))
}

/// Whether `words` stand in the prompt, and nothing else.
fn holds(screen: &Screen, words: &str) -> bool {
    written(screen).is_some_and(|there| there == plain(words))
}

/// A command of Codex's on its way into its prompt. Its Return goes in once
/// it stands there alone: a busy computer shows what a person typed right
/// before the gate was shut later than the look that found nothing, and the
/// command would be sent with their words as one message.
#[derive(Debug)]
struct Command {
    words: String,
    at: At,
    /// For a copy: how often the screen said of one that it is, before.
    forks: Option<usize>,
    /// How often it said that the command was refused, before.
    refused: usize,
}

impl Command {
    fn new(words: String, copy: bool) -> Command {
        Command { words, at: At::Looks, forks: copy.then_some(0), refused: 0 }
    }

    /// How often the screen says that Codex refused it, as it does while an
    /// answer runs: `■ '/clear' is disabled while a task is in progress.`,
    /// where nothing of a conversation ever stands. Some versions leave its
    /// words in the prompt then.
    fn refusals(&self, screen: &Screen) -> usize {
        let said = format!("■ '{}' is", self.words.split(' ').next().unwrap_or_default());
        screen.rows().iter().filter(|row| row.starts_with(&said)).count()
    }

    /// Takes its words out again, letter by letter. In an empty prompt that
    /// does nothing, as where Codex took the command after all: Ctrl+C would
    /// end it there.
    fn out(&self) -> Next {
        Next::Type(vec![0x7f; self.words.chars().count()])
    }
}

/// How far it is, and since when.
#[derive(Debug, Clone, Copy)]
enum At {
    Looks,
    /// It went in, and is to show.
    Shows(Instant),
    /// It is taken out again, from behind a person's words.
    Behind,
    /// Its Return went in.
    Went(Instant),
    /// It stood in the prompt still, and is taken out of it: Codex left it
    /// there, or takes it only now.
    Left,
}

impl Errand for Command {
    fn next(&mut self, screen: &Screen) -> Next {
        let forks = || screen.rows().iter().filter(|row| row.contains(FORKED)).count();
        let typed = match self.at {
            At::Looks => {
                if let Some(why) = stands(screen).refusal() {
                    return Next::Later(why);
                }
                self.at = At::Shows(Instant::now());
                self.forks = self.forks.map(|_| forks());
                self.refused = self.refusals(screen);
                return Next::Type(format!("\x1b[200~{}\x1b[201~", self.words).into_bytes());
            }
            At::Shows(since) => {
                let words = plain(&self.words);
                match written(screen) {
                    Some(there) if there == words => {}
                    Some(there) if there.ends_with(&words) => {
                        self.at = At::Behind;
                        return self.out();
                    }
                    _ if since.elapsed() < SHOWS => return Next::Wait,
                    // Nothing of it shows, and nothing else does.
                    Some(there) if there.is_empty() => {}
                    _ => return Next::Never(open::asks()),
                }
                self.at = At::Went(Instant::now());
                return Next::Type(b"\r".to_vec());
            }
            At::Behind => return Next::Never(open::unsent()),
            At::Went(typed) => Some(typed),
            At::Left => None,
        };
        let (there, refused) = (holds(screen, &self.words), self.refusals(screen) > self.refused);
        // What is typed next would be joined to words that were left there.
        // On a busy computer Codex may only be late with them: its sign, or
        // its word that it refused them, tells which it was.
        if there && typed.is_some_and(|typed| refused || typed.elapsed() >= TAKES) {
            self.at = At::Left;
            return self.out();
        }
        if refused && !there {
            return Next::Never(open::works());
        }
        if self.forks.is_some_and(|before| forks() > before) && stands(screen) == Stands::Empty {
            return Next::Done;
        }
        Next::Wait
    }
}

/// It did not take the command for a new conversation.
fn not_begun(_agent: &str) -> Refusal {
    open::in_the_terminal()
}

impl Joined {
    /// Whether the program can be asked for `what` now, as far as that is
    /// known at once.
    pub(super) fn may_show(&mut self, what: &Open) -> Result<(), Refusal> {
        if self.away.is_some() || self.socket.is_none() {
            return Err(GONE.into());
        }
        if self.shows.is_some() {
            return Err(open::CHANGES.into());
        }
        if self.active || self.turn.is_some() {
            return Err(open::works());
        }
        if self.asks.values().any(|ask| ask.request.is_some()) {
            return Err(open::asks());
        }
        if let Open::Before { message, .. } = what {
            let turn = self.began_with(message)?;
            // It would go on with nothing left here to stop it by.
            if self.helped_since(&turn) {
                return Err(open::works());
            }
        }
        let (session, lately) = (self.session.clone(), self.came.is_some_and(|at| at.elapsed() < CATCHES_UP));
        let Holder::Terminal { watch, pid } = &mut self.holder else { return Err(crate::chat::drive::ELSEWHERE.into()) };
        let pid = *pid;
        let mut there = || watch.front(|told| told.pid == pid && told.session == session);
        let mut wrote = there();
        // Right after it came to show this one, the program itself tells of
        // the one before for a moment.
        for _ in 0..5 {
            if wrote != Wrote::Elsewhere || !lately {
                break;
            }
            std::thread::sleep(crate::chat::drive::watch::SEEN);
            wrote = there();
        }
        if wrote != Wrote::Yes {
            return Err(unmet(wrote));
        }
        // Drawn anew now and then: what it shows more than once is so.
        let mut why = None;
        for look in 0..3 {
            if look > 0 {
                std::thread::sleep(crate::chat::drive::watch::SEEN);
            }
            let screen = crate::screen_of(&watch.terminal.to_string()).ok();
            why = screen.map_or_else(|| Some(open::asks()), |screen| stands(&screen).refusal());
            if why.is_none() {
                break;
            }
        }
        why.map_or(Ok(()), Err)
    }

    /// The turn that `message` began: one read into a turn began none, and
    /// Codex copies whole turns only.
    fn began_with(&self, message: &J) -> Result<String, Refusal> {
        let id = message.str("id").unwrap_or_default();
        self.opened.iter().find(|(_, of)| of.as_str() == id).map(|(turn, _)| turn.clone()).ok_or_else(|| "Go back to the message that began that turn.".into())
    }

    /// Has the program show `what`: what the server does for it is done
    /// here, and the command goes into the prompt from the next turn on.
    pub(super) fn show(&mut self, what: &Open) -> Result<(), Refusal> {
        let (now, until) = (Instant::now(), Instant::now() + JOIN);
        let mut shows = Shows { session: None, copy: false, failed: open::not_back, joined: None, alone: None, went: false, early: Vec::new(), until: now + open::MOST - SOONER, looks: now };
        match what {
            Open::Before { message, .. } => {
                let turn = self.began_with(message)?;
                // Before the first there is nothing to copy: a new one is
                // what comes before it.
                if let Some(before) = self.before(&turn, until)? {
                    shows.session = Some(self.copied(&before, until)?);
                }
                shows.copy = shows.session.is_some();
            }
            Open::Again { session } => {
                shows.failed = open::not_undone;
                let again = J::obj().with("threadId", session.as_str()).with("excludeTurns", true);
                let joined = self.without_others(again, until).and_then(|again| self.exchange("thread/resume", again, until));
                shows.joined = Some(joined.map_err(|_| open::not_undone("Codex"))?);
                shows.session = Some(session.clone());
            }
            Open::New => shows.failed = not_begun,
        }
        // This comes to be on it, too, which is told as the program's own
        // taking up is: heard by now, before the command goes in.
        let _ = self.exchange("thread/loaded/list", J::obj(), until);
        if let Some(copy) = shows.session.as_ref().filter(|_| shows.copy) {
            self.events.push(Event::Copied(copy.clone()));
        }
        self.shows = Some(shows);
        self.hear_early();
        Ok(())
    }

    /// The turn before `turn` in the conversation, as its server has them:
    /// none where that is the first.
    fn before(&mut self, turn: &str, until: Instant) -> Result<Option<String>, Refusal> {
        let (mut cursor, mut found) = (J::Null, false);
        loop {
            let page = self.exchange("thread/turns/list", self.newest(cursor).with("itemsView", "notLoaded"), until).map_err(|_| open::not_back("Codex"))?;
            for id in page.arr("data").iter().filter_map(|turn| turn.str("id")) {
                if found {
                    return Ok(Some(id.to_owned()));
                }
                found = id == turn;
            }
            cursor = page.get("nextCursor").cloned().unwrap_or_default();
            if cursor == J::Null {
                return if found { Ok(None) } else { Err(open::not_back("Codex")) };
            }
        }
    }

    /// A copy of the conversation up to the end of `turn`, with what was
    /// chosen here: of that Codex keeps in a copy only whether it asks, and
    /// takes the rest from its settings.
    fn copied(&mut self, turn: &str, until: Instant) -> Result<String, Refusal> {
        let failed = || open::not_back("Codex");
        let upto = self.without_others(self.thread().with("lastTurnId", turn).with("excludeTurns", true), until);
        let copy = match upto.and_then(|upto| self.exchange("thread/fork", self.with_roots(upto), until)) {
            Ok(copy) => copy,
            // One that comes after all is nobody's.
            Err(why) => {
                if why == GONE {
                    self.pending.insert(self.next, For::Unused);
                }
                return Err(failed());
            }
        };
        let copy = copy.get("thread").and_then(|thread| thread.str("id")).filter(|id| crate::resume::uuid(id) && *id != self.session).ok_or_else(failed)?.to_owned();
        let mode = if self.planning_now() { "plan" } else { "default" };
        let mut chosen = J::obj().with("threadId", copy.as_str()).with("collaborationMode", self.mode_of(mode));
        for (what, value) in [("model", &self.model), ("effort", &self.effort)] {
            if !value.is_empty() {
                chosen.set(what, value.as_str());
            }
        }
        self.chosen_again(&mut chosen);
        // One that may do more than the person chose is none to go on in.
        if self.exchange("thread/settings/update", chosen, until).is_err() {
            self.put_away(&copy);
            return Err(failed());
        }
        Ok(copy)
    }

    /// What opens a conversation for the program, whose commands the server
    /// runs then: without what it has of another project, as the program
    /// would have said it. Codex takes no word of that once it is open.
    fn without_others(&mut self, params: J, until: Instant) -> Result<J, String> {
        let Holder::Terminal { pid, .. } = &self.holder else { return Ok(params) };
        // It was started without its own project's, which are nobody else's.
        let mut mine = sys::variables(*pid);
        for (name, value) in crate::projects::settings::variables_for(&self.folder) {
            mine.entry(name).or_insert_with(|| value.into());
        }
        let apart = Apart::new(self.server(), mine, Vec::new());
        if !apart.others() {
            return Ok(params);
        }
        let config = self.exchange("config/read", J::obj().with("cwd", self.folder.as_str()), until)?;
        Ok(params.with("config", apart.names(config.get("config").unwrap_or(&J::Null))))
    }

    /// A copy that nobody opened is in no list of Codex's.
    pub(super) fn put_away(&mut self, copy: &str) {
        self.call("thread/archive", J::obj().with("threadId", copy), For::Rest);
    }

    /// The next of it, at `now`.
    pub(super) fn go_on_showing(&mut self, now: Instant) {
        let (runs, asks) = (self.active || self.turn.is_some(), self.asks.values().any(|ask| ask.request.is_some()));
        let session = self.session.clone();
        let Some(shows) = self.shows.as_mut() else { return };
        let Holder::Terminal { watch, pid } = &mut self.holder else { return };
        let pid = *pid;
        if !shows.went && shows.alone.is_none() {
            let words = shows.session.as_ref().map_or_else(|| "/clear".to_owned(), |session| format!("/resume {session}"));
            shows.alone = Some(Alone::new(Box::new(Command::new(words, shows.copy)), now));
        }
        if let Some(mut alone) = shows.alone.take() {
            // Begun or asked meanwhile, by whoever else is on it.
            if !alone.typed() && (runs || asks) {
                alone.signed(watch);
                return self.not_shown(if asks { open::asks() } else { open::works() }, true);
            }
            match alone.tick(watch, |told| told.pid == pid && told.session == session, now) {
                Went::On | Went::Now => shows.alone = Some(alone),
                Went::Unsigned => shows.went = true,
                Went::Not(why) => return self.not_shown(why, true),
                Went::Done => {
                    if let Some(session) = shows.session.clone() {
                        return self.shown(session);
                    }
                    shows.went = true;
                }
            }
        }
        if shows.typed() && now >= shows.looks {
            shows.looks = now + LOOKS;
            if let Some(Ok(told)) = watch.hear(now)
                && told.pid == pid
                && shows.session.as_ref() == Some(&told.session)
            {
                return self.shown(told.session);
            }
        }
        if now >= shows.until {
            let why = (shows.failed)("Codex");
            self.not_shown(why, false);
        }
    }

    /// Whether `message` is of what the program is to show, which is heard
    /// once it does; the server's sign that it does is among them.
    pub(super) fn of_what_shows(&mut self, thread: &str, method: &str, params: &J, message: &J) -> bool {
        let Some(shows) = self.shows.as_mut() else { return false };
        let typed = shows.typed();
        match &shows.session {
            Some(session) if session == thread => {
                shows.early.push(message.clone());
                if typed && matches!(method, "thread/goal/cleared" | "thread/goal/updated") {
                    let session = session.clone();
                    self.shown(session);
                }
                true
            }
            None if typed && method == "thread/started" => {
                let begun = params.get("thread").cloned().unwrap_or_default();
                let here = |folder: &str| std::fs::canonicalize(folder).ok();
                let its = !begun.flag("ephemeral") && parent(&begun).is_none() && begun.str("forkedFromId").is_none() && begun.str("cwd").is_some_and(|cwd| here(cwd) == here(&self.folder));
                match begun.str("id").filter(|_| its) {
                    Some(id) => {
                        self.shown(id.to_owned());
                        true
                    }
                    None => false,
                }
            }
            _ => false,
        }
    }

    /// The program shows what it showed, for `why`. A copy that was not
    /// typed there, or was taken out again, is `unused`.
    pub(super) fn not_shown(&mut self, why: Refusal, unused: bool) {
        let Some(mut shows) = self.shows.take() else { return };
        if let (Some(alone), Holder::Terminal { watch, .. }) = (shows.alone.take(), &mut self.holder) {
            alone.signed(watch);
        }
        if let Some(copy) = shows.session.filter(|_| shows.copy && unused) {
            self.put_away(&copy);
        }
        self.events.push(Event::Opened(Err(why)));
    }

    /// The program shows `session`: the keys kept for it go in, and this
    /// goes on with that one.
    fn shown(&mut self, session: String) {
        let Some(mut shows) = self.shows.take() else { return };
        let now = Instant::now();
        let folder = self.folder.clone();
        if let Holder::Terminal { watch, pid } = &mut self.holder {
            if let Some(alone) = shows.alone.take() {
                alone.signed(watch);
            }
            watch.shows(*pid, &session, &folder);
        }
        let was = std::mem::replace(&mut self.session, session.clone());
        if !was.is_empty() {
            self.holds.insert(was.clone(), now);
            self.earlier.push(was);
        }
        self.holds.remove(&session);
        self.came = Some(now);
        self.put_away_plan();
        self.planned = false;
        (self.context, self.usage) = (None, None);
        self.events.push(Event::State(J::obj().with("context", J::Null).with("usage", J::Null)));
        self.events.push(Event::Session(session.clone()));
        if shows.session.is_none() {
            // Nothing of the conversation before goes on in this one, but
            // what it started and left running.
            (self.turn, self.here, self.fresh) = (None, None, Fresh::Empty);
            self.over_turns.clear();
            self.opened.clear();
            self.open.retain(|_, open| open.item.flag("behind"));
            self.helpers_left();
        } else {
            self.fresh = Fresh::No;
            if let Some(joined) = &shows.joined {
                self.chosen(joined, joined.str("reasoningEffort"));
            }
            self.other = true;
            if self.read_in(now, now + JOIN).is_err() {
                self.lost(now);
            }
        }
        self.events.push(Event::Opened(Ok(session)));
        // The program left those at work, too, with what they are of.
        self.helpers_there();
        for message in shows.early {
            self.hear(&message);
        }
        self.hear_early();
        self.tell_state();
    }

    /// What came while an answer was waited for.
    pub(super) fn hear_early(&mut self) {
        for message in std::mem::take(&mut self.early) {
            self.hear(&message);
        }
    }

    /// What is told of a conversation with nothing said in it: that its
    /// first turn begins, and what was chosen for it.
    pub(super) fn of_fresh(&mut self, method: &str, params: &J) {
        let begins = method == "turn/started" || method == "thread/status/changed" && params.get("status").and_then(|s| s.str("type")) == Some("active");
        if begins && self.fresh == Fresh::Empty {
            self.fresh = Fresh::Begins(Instant::now(), Instant::now() + JOIN);
        } else if matches!(method, "thread/settings/updated" | "thread/name/updated") {
            self.goes_on(method, params);
        }
    }

    /// Joins the conversation whose first turn began.
    pub(super) fn join_begun(&mut self, now: Instant) {
        let Fresh::Begins(at, until) = self.fresh else { return };
        if now < at || self.away.is_some() {
            return;
        }
        match self.exchange("thread/resume", self.thread().with("excludeTurns", true), now + JOIN) {
            Ok(joined) => {
                self.fresh = Fresh::No;
                if self.taken_up(&joined, now + JOIN).and_then(|()| self.read_in(now, now + JOIN)).is_err() {
                    return self.lost(now);
                }
                self.hear_early();
                self.give(now);
            }
            Err(why) if why == GONE => self.lost(now),
            Err(_) if now < until => self.fresh = Fresh::Begins(now + BEGINS, until),
            Err(_) => self.over = true,
        }
    }

    /// Whether what the Core tells of the Terminal may be behind what this
    /// had its program show.
    pub(super) fn catches_up(&self, told: &Result<Told, String>, now: Instant) -> bool {
        if self.shows.is_some() {
            return true;
        }
        let lately = self.came.is_some_and(|at| now < at + CATCHES_UP);
        lately
            && match told {
                Ok(told) => self.earlier.last() == Some(&told.session),
                Err(why) => !Watch::closed(why),
            }
    }

    /// Asks what still runs in the conversations that were left: this stays
    /// on them for that alone.
    pub(super) fn ask_what_runs(&mut self, now: Instant) {
        let due: Vec<String> = self.holds.iter().filter(|(_, at)| now >= **at).map(|(thread, _)| thread.clone()).collect();
        if due.is_empty() || self.away.is_some() {
            return;
        }
        for thread in due {
            self.holds.insert(thread.clone(), now + RUNS);
            self.call("thread/backgroundTerminals/list", J::obj().with("threadId", thread.as_str()), For::Runs(thread));
        }
        // With nobody there the Terminal is not looked at otherwise: what
        // runs is not kept past it.
        self.look(now);
    }

    /// What runs in `thread`, one that was left: a sub-agent of it does, too.
    pub(super) fn runs(&mut self, thread: &str, listed: Option<&J>) {
        if listed.is_none_or(|listed| listed.arr("data").is_empty()) && !self.helped() {
            self.holds.remove(thread);
        }
    }
}

#[cfg(test)]
mod tests;

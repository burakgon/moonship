//! What a client asks of taking a conversation back (0.29): going back to
//! before a message, with the files or without, and undoing it until the
//! next message goes. Files are taken back on the checkpoints' thread: the
//! answer comes once they are, after what it changed.

use super::files::There;
use super::opening::What;
use super::*;
use crate::chat::checkpoint::Restored;
use crate::chat::drive::open::{self, Refusal};
use crate::chat::several::{self, Backs};
use crate::chat::talk::{BY_A_PERSON, Back, Files, Mark, Stay};
use crate::chat::went::Went;
use crate::chat::turns::{Check, Done, Start, Turns, Way};
use crate::sys::Waits as _;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};

/// Answers kept by their keys: the same request again gets the same.
const ANSWERS: usize = 64;

#[derive(Debug)]
pub(super) enum Pending {
    /// The files go back in its first repository, or not (`first`), and stay
    /// as they are in others.
    Back { back: Back, first: bool, stay: Stay },
    Undo,
    /// The files are put back as they were, as the conversation did not
    /// follow a going back or its undo (`by`) for `why`: the answer to
    /// request `key` once they are.
    Mend { key: String, why: Refusal, by: &'static str },
    /// Those of a going back cut short, found by the next program that
    /// reads the conversation.
    Cut(Went),
}

#[derive(Debug)]
pub(super) struct Later {
    pub(super) fd: RawFd,
    pub(super) key: String,
    pub(super) what: Pending,
}

/// What the program keeps of taking back.
#[derive(Debug, Default)]
pub(super) struct Taking {
    /// None where the conversation is followed in its Terminal, or played.
    turns: Option<Turns>,
    /// Those of a conversation followed in its Terminal, kept beside the
    /// Core.
    pub(super) there: Option<There>,
    pub(super) later: Option<Later>,
    /// The agent is stopped for a going back.
    pub(super) stops: Option<super::stops::Stops>,
    /// Answers to send once what they changed was told.
    pub(super) due: Vec<(RawFd, String)>,
    answers: VecDeque<(String, String)>,
    /// A message waits for the files to be kept until then, at most.
    pub(super) gate: Option<Instant>,
    /// Keeping them took long this many times in a row, the last then: no
    /// message waits for them for a while.
    slow: (u8, Option<Instant>),
    /// Files kept ahead of messages asked and not done yet: only the last
    /// one's lets its message go.
    aheads: usize,
    /// Whether the files of the turn the last message begins were kept
    /// before it went: `false` once it went without waiting for them.
    kept_first: Option<bool>,
    /// The turn a message was sent into whose files were kept for the turn
    /// it begins in the agent's record (0.29): they count for that turn
    /// alone, which begins as this one ends.
    steered: Option<String>,
}

/// After two slow checkpoints in a row, messages go without waiting for
/// one this long; then one waits again, to see.
const SLOW_REST: Duration = Duration::from_secs(5 * 60);

impl Taking {
    pub(super) fn new(talk: &mut Talk, driver: &dyn Driver) -> Taking {
        // The folder of a start that waits may not be there yet.
        if talk.begins().is_some() {
            return Taking::default();
        }
        let keeps = !talk.head.flag("play") && std::env::var_os("MOONSHIP_NO_CHECKPOINTS").is_none();
        let folder = talk.head.str("folder").unwrap_or_default().to_owned();
        // As the checkpoints' thread tells a folder in Git, without Git.
        let at = Path::new(&folder);
        talk.outside_git = !folder.is_empty() && !at.ancestors().any(|f| f.join(".git").symlink_metadata().is_ok());
        // It may have repositories in it, all the same.
        talk.outside_git = talk.outside_git && several::of(at).is_empty();
        if driver.follows() {
            talk.reads_there();
            // A Helper's are of the turn it is asked in.
            let there = (keeps && !talk.outside_git && !driver.helper()).then(|| There::new(talk.head.str("agent")?, &folder)).flatten();
            if there.is_some() {
                talk.keep_times();
            }
            return Taking { there, ..Taking::default() };
        }
        // The files as they are first, to tell whether they changed before
        // a turn whose files are kept only once it began.
        let mut turns = (keeps && !folder.is_empty()).then(|| Turns::new(&talk.chat, &folder));
        if let Some(turns) = turns.as_mut() {
            turns.quiet();
        }
        Taking { turns, ..Taking::default() }
    }

    /// Whether the folder rests from checkpoints too slow to wait for.
    fn resting(&self) -> bool {
        self.slow.0 >= 2 && self.slow.1.is_some_and(|at| at.elapsed() < SLOW_REST)
    }

    /// Whether the program should look again soon.
    pub(super) fn owed(&self) -> bool {
        self.turns.as_ref().is_some_and(Turns::owed) || self.there.as_ref().is_some_and(There::owed)
    }

    /// Whether files are being taken back now: nothing else is sent meanwhile.
    pub(super) fn busy(&self) -> bool {
        self.later.is_some()
    }

    /// Whether the thread that does it is at it, so that it will be over.
    pub(super) fn writes(&self) -> bool {
        self.busy() && self.owed()
    }

    /// Whether the files of its turns are kept here.
    pub(super) fn keeps(&self) -> bool {
        self.turns.is_some() || self.there.is_some()
    }

    /// Whether what goes on was asked with `key`: whoever asks with it now is
    /// answered once it is over.
    fn again(&mut self, key: &str, fd: RawFd) -> bool {
        if let Some(stops) = self.stops.as_mut().filter(|stops| stops.key == key) {
            stops.fd = fd;
            return true;
        }
        let asked = |later: &Later| later.key == key || matches!(&later.what, Pending::Mend { key: first, .. } if first == key);
        self.later.as_mut().filter(|later| asked(later)).map(|later| later.fd = fd).is_some()
    }

    /// The client at `fd` is gone, and its number may be another's next.
    pub(super) fn left(&mut self, fd: RawFd) {
        if let Some(later) = self.later.as_mut().filter(|later| later.fd == fd) {
            later.fd = -1;
        }
        if let Some(stops) = self.stops.as_mut().filter(|stops| stops.fd == fd) {
            stops.fd = -1;
        }
    }

    /// Before a message goes that begins a turn: the files are kept first,
    /// and the message waits for them, `AHEAD_MOST` at most.
    pub(super) fn ahead(&mut self, talk: &mut Talk) {
        if talk.working() {
            return;
        }
        self.keep_ahead(talk);
    }

    /// Before a message goes into the turn that runs where the agent takes
    /// it up as a turn of its own (0.29): its files are kept first, as for
    /// one sent while nothing runs.
    fn ahead_of_steer(&mut self, talk: &mut Talk) {
        let Some(turn) = talk.running_turn().map(str::to_owned) else { return };
        if self.keep_ahead(talk) {
            self.steered = Some(turn);
        }
    }

    fn keep_ahead(&mut self, talk: &mut Talk) -> bool {
        if talk.gate {
            return false;
        }
        let resting = self.resting();
        match (&mut self.turns, &mut self.there) {
            (Some(turns), _) => turns.ahead(),
            (None, Some(there)) => there.ahead(talk.head.str("session").unwrap_or_default()),
            (None, None) => return false,
        }
        self.aheads += 1;
        self.kept_first = Some(false);
        if !resting {
            talk.gate = true;
            self.gate = Some(Instant::now() + crate::chat::turns::AHEAD_MOST);
        }
        true
    }
}

impl Host {
    /// Before a waiting message goes by itself, the files are kept, as for
    /// one sent.
    pub(super) fn ahead_of_next(&mut self) {
        self.talk.choose_for_next(self.driver.as_mut());
        if self.talk.next_goes(self.driver.as_ref()) {
            self.taking.ahead(&mut self.talk);
        }
    }

    /// Before the message of `request` goes, whoever sends it, the files are
    /// kept that the turn it begins finds.
    pub(super) fn ahead_of(&mut self, who: &Who, request: &J) {
        if self.taking.busy() {
            return;
        }
        if !self.talk.steers(who, request) {
            self.taking.ahead(&mut self.talk);
        } else if self.driver.steers_anew() {
            self.taking.ahead_of_steer(&mut self.talk);
        }
    }

    /// A request of taking back, if `value` is one: its answer now, or none
    /// when it comes once the files are taken back.
    pub(super) fn takeback(&mut self, fd: RawFd, value: &J, who: &Who) -> Option<Option<String>> {
        let what = value.str("do")?;
        // One that is to begin another conversation in the Terminal has its
        // files kept once that is there, as whatever is sent meanwhile.
        let anew = what == "send" && value.flag("anew") && self.driver.opens() && !self.talk.says_nothing();
        if matches!(what, "send" | "now") && !anew {
            self.ahead_of(who, value);
        }
        // Another chat says it continues this one (0.29), or that it came
        // from it in any other way, and that it ends (0.52).
        if what == "continued" {
            let key = value.str("key").unwrap_or_default();
            let line = match self.talk.continued(value.str("chat").unwrap_or_default(), value.flag("ends")) {
                Ok(()) => J::obj().with("re", key).with("ok", true),
                Err(why) => J::obj().with("re", key).with("error", why),
            };
            return Some(Some(line.text()));
        }
        // Whether a copy can begin after an answer, asked before its tab
        // opens (0.29): as the copy's own program will find it.
        if what == "fork-check" {
            let key = value.str("key").unwrap_or_default();
            let line = match self.fork_check(value.str("at").unwrap_or_default(), value.str("as")) {
                Ok(()) => J::obj().with("re", key).with("ok", true),
                Err(why) => J::obj().with("re", key).with("error", why),
            };
            return Some(Some(line.text()));
        }
        // What a new chat that goes on from here begins with, for its
        // program, where this one alone can tell (`copy::of`).
        if what == "copy" {
            let from = value.num("from").unwrap_or(0.0).max(0.0) as usize;
            let part = self.talk.copy_part(value.str("at").unwrap_or_default(), from);
            return Some(Some(crate::chat::asked::line(value.str("key").unwrap_or_default(), part.map_err(Refusal::from))));
        }
        let there = self.driver.follows();
        let undo_note = what == "act" && value.str("action") == Some("undo") && value.str("id").is_some_and(|id| self.talk.is_back_note(id));
        // In a Terminal a message waits for what the conversation becomes;
        // a choice is made in it once that is there.
        let waits = self.busy() && matches!((what, there), ("send", false) | ("option" | "compact", true)) || self.taking.stops.is_some() && what == "send";
        if !matches!(what, "rewind" | "undo") && !undo_note && !waits && !anew && !(what == "clear" && self.driver.opens()) {
            return None;
        }
        let key = value.str("key").unwrap_or_default().to_owned();
        let error = |why: &str| Some(Some(J::obj().with("re", key.as_str()).with("error", why).text()));
        if !crate::chat::talk::valid_key(&key) {
            return error("A request needs a key: 1 to 96 letters, digits, dots, dashes or underscores.");
        }
        if let Some((_, answer)) = self.taking.answers.iter().find(|(k, _)| *k == key) {
            return Some(Some(answer.clone()));
        }
        // Asked again by a client that lost its line meanwhile: the one
        // answer goes to where it asks now.
        if self.taking.again(&key, fd) || self.opens.again(&key, fd) {
            return Some(None);
        }
        if self.busy() {
            return error(if there || self.taking.stops.is_some() { open::CHANGES } else { "A moment: the files are being taken back." });
        }
        if who.inside {
            return error(if anew || what == "clear" { BY_A_PERSON } else { "Moonship cannot tell a person from a program inside a Terminal, so nothing there can take a conversation back. Take it back in a window or on a phone." });
        }
        if there && value.str("for").is_some_and(|session| !self.driver.serves(session)) {
            return error(crate::chat::drive::ELSEWHERE);
        }
        // It works, and the client says that it may be stopped for this
        // (0.55); a question that no turn asks is answered first.
        let stops = what == "rewind" && value.flag("stop") && self.talk.is_still(self.driver.as_ref()).is_err_and(|why| self.talk.can_be_stopped() || why == open::works());
        let result = match (what, there) {
            ("rewind", _) if stops => self.stops_first(fd, &key, value).map(|()| None),
            ("rewind", true) => self.back_there(fd, &key, value.str("id").unwrap_or_default(), value.flag("files"), value.flag("all")).map(|()| None),
            ("clear", _) => self.new_there(fd, &key).map(|()| None),
            ("send", true) => self.anew_there(fd, &key, who, value).map(|()| None),
            (_, true) => self.undo_there(fd, &key).map(|()| None),
            ("rewind", false) => self.rewind(fd, &key, value),
            (_, false) => self.undo(fd, &key).map_err(Refusal::from),
        };
        match result {
            Ok(Some(answer)) => Some(Some(self.answered(&key, Ok(answer)))),
            Ok(None) => Some(None),
            Err(why) => Some(Some(self.answered(&key, Err(why)))),
        }
    }

    /// Whether the files are being taken back, or the agent's own program is
    /// asked for another conversation.
    pub(super) fn busy(&self) -> bool {
        self.taking.busy() || self.opens.busy() || self.taking.stops.is_some()
    }

    /// Whether a copy of this conversation can begin after item `at`.
    fn fork_check(&self, at: &str, kind: Option<&str>) -> Result<(), String> {
        if self.driver.follows() {
            return crate::chat::copy::check(&self.talk.copied(at)?, kind, self.driver.home().as_deref());
        }
        self.talk.whole(at)?;
        crate::chat::copy::check(&crate::chat::talk::up_to(&self.talk.chat, at)?, kind, None)
    }

    /// `{"do":"rewind","id":MESSAGE,"files":true}`: back to before the
    /// message, and the files back to the checkpoint of its turn as well,
    /// unless another agent works in the folder now. With `"all":true` those
    /// of every repository of the project; else, as a client asks that shows
    /// one, those of the first alone.
    pub(super) fn rewind(&mut self, fd: RawFd, key: &str, value: &J) -> Result<Option<J>, Refusal> {
        let id = value.str("id").unwrap_or_default();
        let back = self.talk.back_to(id, self.driver.as_ref())?;
        if value.flag("files") {
            let (ways, stay) = back.files(value.flag("all"))?;
            let first = ways[0].place == back.ways[0].place;
            let check = self.no_other_agent(&ways);
            let turns = self.taking.turns.as_mut().ok_or("This conversation keeps no checkpoints.")?;
            turns.back(key, ways, &format!("files as they were before going back to {id}"), check);
            self.taking.later = Some(Later { fd, key: key.to_owned(), what: Pending::Back { back, first, stay } });
            self.wait_for_it();
            return Ok(None);
        }
        Ok(self.talk.go_back(back, None, self.driver.as_mut()).map(Some)?)
    }

    /// `{"do":"undo"}`, or the note's Undo: the conversation as it was
    /// before the going back, and the files it took back, each where it is
    /// still as the going back left it.
    fn undo(&mut self, fd: RawFd, key: &str) -> Result<Option<J>, String> {
        self.talk.rewound().ok_or(open::TOO_LATE)?;
        if self.talk.working() || self.driver.busy() {
            return Err("It works now: stop it first.".into());
        }
        let ways = self.talk.ways_again()?;
        if ways.is_empty() {
            return self.talk.undo_back(self.driver.as_mut(), None).map(|()| Some(J::obj()));
        }
        let check = self.no_other_agent(&ways);
        let turns = self.taking.turns.as_mut().ok_or("This conversation keeps no checkpoints.")?;
        turns.back(key, ways, "files as they were before an undo", check);
        self.taking.later = Some(Later { fd, key: key.to_owned(), what: Pending::Undo });
        self.wait_for_it();
        Ok(None)
    }

    /// The conversation is to be another, or its files are first: a message
    /// that is let go from now on waits for that, and so does one that was
    /// to go by itself as soon as its files are kept.
    pub(super) fn wait_for_it(&mut self) {
        self.taking.gate = None;
        self.talk.changes();
    }

    /// What holds before files are written: that no agent but this
    /// conversation's works in its folder now, in a Terminal of this
    /// computer's Moonship, whether it is a chat or an agent typed into a
    /// shell. Of a project with several repositories, in none of those the
    /// files go back in. Asked of this computer's Core on the checkpoints'
    /// thread. The program that follows a conversation is in no Terminal
    /// itself: its socket has the number of the one it follows.
    pub(super) fn no_other_agent(&self, ways: &[Way]) -> Option<Check> {
        // A test of this program's parts has no Core to ask.
        if cfg!(test) {
            return None;
        }
        let folder = self.talk.head.str("folder").unwrap_or_default();
        let own = if self.driver.follows() { self.path.file_stem().and_then(|name| name.to_str()?.parse().ok()) } else { std::env::var("MOONSHIP_TERMINAL").ok().and_then(|t| t.parse::<u32>().ok()) };
        Some(other_agent_check(folders(folder, ways), own, || crate::cli::local_connection(false).ok().flatten()))
    }

    #[cfg(test)]
    pub(super) fn answer_of(&self, key: &str) -> Option<J> {
        self.taking.answers.iter().find(|(k, _)| k == key).and_then(|(_, line)| J::parse(line))
    }

    /// The answer line of request `key`, kept for the same request again.
    pub(super) fn answered(&mut self, key: &str, result: Result<J, Refusal>) -> String {
        let line = crate::chat::asked::line(key, result);
        self.taking.answers.push_back((key.to_owned(), line.clone()));
        if self.taking.answers.len() > ANSWERS {
            self.taking.answers.pop_front();
        }
        line
    }

    /// Turns that began or ended go to the checkpoints' thread; what it did
    /// comes into the turns' items, or answers the request that waited.
    /// Whether files were taken back meanwhile, or could not be: what waited
    /// for that may go.
    pub(super) fn checkpoints(&mut self) -> bool {
        let waited = self.taking.busy();
        let marks = self.talk.take_marks();
        self.files_there();
        self.marked(marks);
        // What ran in the turns that ended, where it did not come with their
        // files.
        let last = self.taking.there.as_ref().and_then(|there| there.waits(&self.talk));
        self.talk.records(last.as_deref());
        // A message that waited long enough goes without them: its turn
        // has no checkpoint of before it, and says so.
        if self.taking.gate.is_some_and(|until| Instant::now() >= until) {
            self.taking.gate = None;
            self.talk.open_gate(self.driver.as_mut());
        }
        waited && !self.taking.busy()
    }

    fn marked(&mut self, marks: Vec<Mark>) {
        let resting = self.taking.resting();
        let Some(turns) = self.taking.turns.as_mut() else { return self.talk.none_looks() };
        for (place, why) in turns.off() {
            self.talk.checkpoints_off(place.as_ref(), &why);
        }
        let mut marks = marks.into_iter().peekable();
        while let Some(mark) = marks.next() {
            match mark {
                Mark::Began { turn } => {
                    let start = match self.taking.kept_first.take() {
                        Some(true) => Start::Kept,
                        _ if resting => Start::Resting,
                        _ => Start::Late,
                    };
                    turns.began(&turn, start);
                }
                Mark::Ended { turn, checkpoint, began } => {
                    // Files kept for a message sent into this turn are the
                    // files before the turn it begins right as this one
                    // ends, and before no other.
                    if self.taking.steered.take_if(|steered| *steered == turn).is_some() && !matches!(marks.peek(), Some(Mark::Began { .. })) {
                        self.taking.kept_first = None;
                    }
                    turns.ended(&turn, checkpoint, began);
                }
            }
        }
        for done in turns.take() {
            match done {
                Done::Turn { turn, checkpoint, counts, unkept, look } => {
                    if look.is_some() {
                        self.talk.looked(&turn, look);
                    }
                    self.talk.checkpointed(&turn, checkpoint, counts);
                    for place in unkept {
                        self.talk.unkept(&turn, place.as_ref());
                    }
                }
                Done::Unrecorded { turn, place, why, end } => {
                    if end && place.is_none() {
                        self.talk.looked(&turn, None);
                    }
                    self.talk.unrecorded(&turn, place.as_ref(), &why, end);
                }
                Done::Restored { key, result } => self.restored(&key, result),
                Done::Ahead { slow } => self.kept_ahead(slow),
                Done::Nothing => {}
            }
        }
        if self.taking.turns.as_ref().is_some_and(|turns| !turns.owed()) {
            self.talk.none_looks();
        }
    }

    /// The files are kept ahead of a message, which took long or not (`slow`).
    pub(super) fn kept_ahead(&mut self, slow: bool) {
        self.taking.slow = if slow { (self.taking.slow.0.saturating_add(1), Some(Instant::now())) } else { (0, None) };
        self.taking.aheads = self.taking.aheads.saturating_sub(1);
        // The files are kept for the message that waits: it goes, and its
        // turn has them as they were before it.
        if self.taking.aheads == 0 && self.taking.gate.take().is_some() {
            self.taking.kept_first = Some(true);
            self.talk.open_gate(self.driver.as_mut());
        }
    }

    /// The files are taken back, or not, for the request `key`.
    pub(super) fn restored(&mut self, key: &str, result: Result<Backs, String>) {
        if let Some(later) = self.taking.later.take_if(|later| later.key == key) {
            self.finish(later, result);
        }
    }

    /// Turns read back from the Terminal form, which came in whole: begun
    /// and ended in the agent's own program there, where no checkpoint of
    /// their files was kept as they began. Each that has none says why
    /// under it; the files are kept as they are now, for a turn begun later
    /// to tell whether they changed since.
    pub(super) fn typed(&mut self, turns: &[String]) {
        // Where none is kept at all, that is the reason, said as such.
        let Some(kept) = self.taking.turns.as_mut().filter(|kept| !kept.none()) else { return };
        if turns.is_empty() || self.talk.outside_git {
            return;
        }
        for turn in turns {
            let before = self.talk.item(turn).is_some_and(|item| item.get(crate::chat::talk::CHECKPOINT).and_then(|c| c.str("before")).is_some());
            if !before {
                self.talk.unrecorded(turn, None, crate::chat::turns::TYPED, false);
            }
        }
        kept.quiet();
    }

    /// Files were taken back for a request that waited: the conversation
    /// follows, and the answer goes once what it changed was told.
    fn finish(&mut self, later: Later, result: Result<Backs, String>) {
        let there = self.driver.follows();
        let answer = match (later.what, result) {
            // The conversation did not follow and the files are put back:
            // its answer says how that went.
            (Pending::Mend { key, why, by }, result) => {
                let refusal = mended(why, by, result.map(|backs| backs.joined(&[])), there);
                self.stayed();
                return self.answer_there(later.fd, &key, Err(refusal));
            }
            (Pending::Cut(went), result) => return self.put_right(&went, &result),
            (_, Err(why)) => Err(why.into()),
            (Pending::Back { back, first, stay }, Ok(backs)) => {
                let again = as_they_were(&backs);
                let files = Files { backs, stay, first };
                if there {
                    return self.open_there(later.fd, &later.key, What::Back(back, Some(files)));
                }
                match self.talk.go_back(back, Some(files), self.driver.as_mut()) {
                    Ok(answer) => Ok(answer),
                    Err(why) => return self.mend(later.fd, later.key, why, again, "going back"),
                }
            }
            (Pending::Undo, Ok(backs)) if there => return self.open_there(later.fd, &later.key, What::Undo(Some(backs))),
            (Pending::Undo, Ok(backs)) => match self.talk.undo_back(self.driver.as_mut(), Some(&backs.joined(&[]))) {
                Ok(()) => Ok(J::obj()),
                Err(why) => return self.mend(later.fd, later.key, why, as_they_were(&backs), "undo"),
            },
        };
        if answer.is_ok() { self.changed(Ok(())) } else { self.stayed() }
        self.answer_there(later.fd, &later.key, answer);
    }

    /// The conversation could not follow its files (`by`), for `why`: they are
    /// put back as they were before, too, and the answer to request `key` waits
    /// for that.
    fn mend(&mut self, fd: RawFd, key: String, why: String, again: Vec<Way>, by: &'static str) {
        let Some(turns) = self.taking.turns.as_mut() else { return };
        let mend = format!("{key}-mend");
        turns.back(&mend, again, &format!("files put back after the {by} failed"), None);
        self.taking.later = Some(Later { fd, key: mend, what: Pending::Mend { key, why: why.into(), by } });
    }

    /// Sends the answers that waited for what they changed.
    pub(super) fn send_due(&mut self) {
        for (fd, line) in std::mem::take(&mut self.taking.due) {
            if let Some(client) = self.clients.get_mut(&fd) {
                client.outbox.extend_from_slice(line.as_bytes());
                client.outbox.push(b'\n');
            }
            self.flush(fd);
        }
    }
}

/// The ways to how the files were right before they went these.
fn as_they_were(backs: &Backs) -> Vec<Way> {
    backs.0.iter().map(|(place, one)| Way { place: place.clone(), to: one.before.tree.clone(), from: None, works: Vec::new() }).collect()
}

/// `why` the conversation did not follow the files, with how putting them
/// back went after it. In a Terminal (`there`) nothing is said of files that
/// are all as they were: nothing changed.
fn mended(why: Refusal, by: &str, result: Result<Restored, String>, there: bool) -> Refusal {
    let mut stayed = Vec::new();
    let said = match result {
        Ok(restored) => {
            stayed.extend(restored.changed_since);
            stayed.extend(restored.kept_as_they_are);
            stayed.extend(restored.failed);
            stayed.sort();
            stayed.dedup();
            let mut names = stayed.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
            if stayed.len() > 3 {
                names.push_str(&format!(" and {} more", stayed.len() - 3));
            }
            match stayed.len() {
                0 if there => return why,
                0 => " The files are put back as they were.".to_owned(),
                1 => format!(" The files are put back as they were, but for 1 that stays as the {by} left it: {names}."),
                n => format!(" The files are put back as they were, but for {n} that stay as the {by} left them: {names}."),
            }
        }
        Err(failed) => format!(" The files could not be put back as they were ({failed}): they stay as the {by} left them."),
    };
    let words = why.why.strip_suffix(open::NOTHING).unwrap_or(&why.why);
    Refusal { why: format!("{words}{said}"), offer: why.offer }
}

/// What a take-back with files is refused with where Moonship cannot tell
/// whether another agent works in the folder.
const UNSURE: &str = "Moonship could not tell whether another agent works in this folder now, so the files were not taken back. Try again in a moment.";

/// The folders whose files go the `ways` of a conversation in `folder`: its
/// own, and each other repository's by its name.
fn folders(folder: &str, ways: &[Way]) -> Vec<(PathBuf, Option<String>)> {
    let own = PathBuf::from(folder);
    let others = ways.iter().filter_map(|way| way.place.as_ref()).filter(|place| !place.holds(&own));
    let others: Vec<_> = others.map(|place| (place.folder.clone(), Some(place.name.clone()))).collect();
    // Above them all it is in none, nor does one of its own go back.
    let here = (ways.is_empty() || others.len() < ways.len()).then_some((own, None));
    here.into_iter().chain(others).collect()
}

/// The check that no agent but the conversation's own (in Terminal `own`)
/// works in one of the `folders` now, each with the name it is told by, asked
/// of the Core `connect` reaches: refused where that cannot be told, or a
/// folder is not a path from the root.
pub(crate) fn other_agent_check(folders: Vec<(PathBuf, Option<String>)>, own: Option<u32>, connect: impl FnOnce() -> Option<std::os::unix::net::UnixStream> + Send + 'static) -> Check {
    Check(Box::new(move || {
        if folders.is_empty() || folders.iter().any(|(folder, _)| !folder.is_absolute()) {
            return Err(UNSURE.into());
        }
        let paths: Vec<&Path> = folders.iter().map(|(folder, _)| folder.as_path()).collect();
        match others_working(connect(), &paths, own) {
            Ok(others) => match others.first() {
                None => Ok(()),
                Some((who, at)) => Err(format!("{who} works in {} now: the files can be taken back once it stops.", folders[*at].1.as_deref().unwrap_or("this folder"))),
            },
            Err(()) => Err(UNSURE.into()),
        }
    }))
}

/// The agents at work in one of `folders`, or in a folder in it or around
/// it, or whose project has it, in Terminals of this computer's Moonship
/// other than `own`, as the Sidebar names them, each with which of the
/// folders that is, told by the Core at `stream`. Not known (an error) where
/// there is no Core, or it does not tell what each of its Terminals does
/// within two seconds.
fn others_working(stream: Option<std::os::unix::net::UnixStream>, folders: &[&Path], own: Option<u32>) -> Result<Vec<(String, usize)>, ()> {
    use crate::wire::{Reply, Request};
    let mut stream = stream.ok_or(())?;
    let until = Instant::now() + Duration::from_secs(2);
    stream.writes_within(Some(Duration::from_secs(2))).map_err(drop)?;
    crate::wire::send(&mut stream, &Request::Sidebar.encode()).map_err(drop)?;
    let mut all: Option<Vec<u32>> = None;
    let mut facts: HashMap<u32, crate::wire::Facts> = HashMap::new();
    loop {
        if all.as_ref().is_some_and(|all| all.iter().all(|id| facts.contains_key(id))) {
            break;
        }
        // Each read waits as long as is left: one that ends without a
        // frame ends the two seconds.
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() || stream.reads_within(Some(left)).is_err() {
            return Err(());
        }
        let frame = crate::wire::receive(&mut stream, crate::wire::MAX_FRAME).map_err(drop)?;
        match Reply::decode(&frame) {
            Some(Reply::Sidebar(sidebar)) => {
                let mut roots = Vec::new();
                for row in &sidebar.rows {
                    row.terminals(&mut roots);
                }
                all = Some(sidebar.helpers.in_order(roots));
            }
            Some(Reply::Facts(told)) => {
                facts.insert(told.id, told);
            }
            _ => {}
        }
    }
    // Each folder as given and as the disk names it (`/tmp` is
    // `/private/tmp` on a Mac): the Core tells the latter.
    let heres: Vec<(usize, PathBuf)> = folders.iter().enumerate().flat_map(|(at, folder)| [Some(folder.to_path_buf()), std::fs::canonicalize(folder).ok()].into_iter().flatten().map(move |here| (at, here))).collect();
    let within = |a: &Path| {
        let one = heres.iter().filter(|(_, here)| here.parent().is_some()).find(|(_, here)| a.starts_with(here) || here.starts_with(a));
        one.filter(|_| a.parent().is_some()).map(|(at, _)| *at)
    };
    let works_in = |folder: &Path| within(folder).or_else(|| several::of(folder).iter().find_map(|place| within(&place.folder)));
    let mut ids: Vec<&u32> = facts.keys().collect();
    ids.sort();
    Ok(ids
        .into_iter()
        .filter_map(|id| facts.get(id))
        .filter(|f| Some(f.id) != own && f.exited.is_none() && (f.status == "blocked" || f.status == "working" && !crate::claude::left_running(&f.message)))
        .filter_map(|f| Some((f, works_in(Path::new(&f.folder))?)))
        .map(|(f, at)| {
            let agent = match f.app() {
                "claude" => "Claude Code",
                "codex" => "Codex",
                "opencode" => "OpenCode",
                "pi" => "Pi",
                "antigravity" => "Antigravity",
                _ => "Another agent",
            }
            .to_owned();
            let label = [&f.name, &f.title].into_iter().find(|t| !t.trim().is_empty()).map(|t| t.trim().chars().take(40).collect::<String>());
            let who = match label {
                Some(label) if label != agent => format!("{agent} in “{label}”"),
                _ => format!("{agent} in Terminal {}", f.id),
            };
            (who, at)
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::super::opening::tests::{Read, begun, rewind, send, undo};
    use super::*;
    use crate::chat::checkpoint::tests::Lab;
    use crate::chat::drive::{Event, Message};
    use crate::chat::several::{Place, tests::{place, tell}};
    use crate::chat::talk::STAYED;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// The next thing the checkpoints' thread did, within half a minute,
    /// but for the files kept ahead of a message.
    fn next(turns: &mut Turns) -> Done {
        let until = crate::patience::patience();
        while Instant::now() < until {
            if let Some(done) = turns.take().into_iter().find(|done| !matches!(done, Done::Ahead { .. })) {
                return done;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("the checkpoints' thread did nothing");
    }

    #[test]
    fn files_are_not_taken_back_while_moonship_cannot_tell_whether_another_agent_works_there() {
        let lab = Lab::new("silent-core");
        // A Core that takes the connection and never answers.
        let socket = lab.dir.with_extension("sock");
        let _core = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let mut turns = Turns::new("c31", lab.dir.to_str().unwrap());
        turns.began_as_kept("t1");
        let Done::Turn { checkpoint, .. } = next(&mut turns) else { panic!("no checkpoint") };
        let before = checkpoint.str("before").unwrap().to_owned();
        lab.write("src/a.rs", "fn a() { by the turn }\n");
        lab.write("src/new.rs", "fn new() {}\n");
        let check = other_agent_check(vec![(lab.dir.clone(), None)], None, move || std::os::unix::net::UnixStream::connect(&socket).ok());
        turns.restore("k1", &before, "back", Some(check));
        let Done::Restored { result, .. } = next(&mut turns) else { panic!("not answered") };
        assert_eq!(lab.read("src/a.rs").as_deref(), Some("fn a() { by the turn }\n"));
        assert_eq!(lab.read("src/new.rs").as_deref(), Some("fn new() {}\n"));
        assert_eq!(result.err().as_deref(), Some(UNSURE));
        // No Core, and a folder that is not a path from the root: the same.
        assert_eq!((other_agent_check(vec![(lab.dir.clone(), None)], None, || None).0)().err().as_deref(), Some(UNSURE));
        assert_eq!((other_agent_check(vec![("folder".into(), None)], None, || None).0)().err().as_deref(), Some(UNSURE));
    }

    /// A Core at `socket` that answers a Sidebar request with Terminals
    /// `listed` and the Facts `told`, then keeps the connection open.
    fn core(socket: &std::path::Path, listed: Vec<u32>, told: Vec<crate::wire::Facts>) {
        use crate::wire::Reply;
        let listener = std::os::unix::net::UnixListener::bind(socket).unwrap();
        std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else { return };
            let _ = crate::wire::receive(&mut stream, 1 << 20);
            let sidebar = crate::layout::Sidebar { rows: listed.into_iter().map(crate::layout::Node::Terminal).collect(), ..Default::default() };
            let _ = crate::wire::send(&mut stream, &Reply::Sidebar(Box::new(sidebar)).encode());
            for facts in told {
                let _ = crate::wire::send(&mut stream, &Reply::Facts(facts).encode());
            }
            let _ = std::io::Read::read(&mut stream, &mut [0u8; 1]);
        });
    }

    /// A turn changes a file and makes one; its files are asked back with
    /// the Core at the lab's socket telling Terminals `listed` and `told`.
    fn back_with(name: &str, listed: Vec<u32>, told: impl Fn(&str) -> Vec<crate::wire::Facts>) -> (Lab, Result<crate::chat::checkpoint::Restored, String>) {
        let lab = Lab::new(name);
        let folder = lab.dir.to_str().unwrap().to_owned();
        let socket = lab.dir.with_extension("sock");
        core(&socket, listed, told(&folder));
        let mut turns = Turns::new("c32", &folder);
        turns.began_as_kept("t1");
        let Done::Turn { checkpoint, .. } = next(&mut turns) else { panic!("no checkpoint") };
        let before = checkpoint.str("before").unwrap().to_owned();
        lab.write("src/a.rs", "fn a() { by the turn }\n");
        lab.write("src/new.rs", "fn new() {}\n");
        let check = other_agent_check(vec![(lab.dir.clone(), None)], Some(1), move || std::os::unix::net::UnixStream::connect(&socket).ok());
        turns.restore("k1", &before, "back", Some(check));
        let Done::Restored { result, .. } = next(&mut turns) else { panic!("not answered") };
        (lab, result.map(|backs| backs.joined(&[])))
    }

    fn facts(id: u32, status: &str, app: &str, folder: &str, name: &str) -> crate::wire::Facts {
        crate::wire::Facts { id, status: status.into(), app: app.into(), folder: folder.into(), name: name.into(), ..Default::default() }
    }

    #[test]
    fn files_are_taken_back_where_the_core_tells_no_other_agent_works_in_the_folder() {
        // This chat's own Terminal works there; another agent works elsewhere,
        // and one rests there.
        let (lab, result) = back_with("agents-elsewhere", vec![1, 2, 3], |folder| {
            vec![facts(1, "working", "claude", folder, ""), facts(2, "working", "codex", "/elsewhere", ""), facts(3, "idle", "codex", folder, "")]
        });
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(lab.read("src/a.rs").as_deref(), Some("fn a() {}\n"));
        assert!(!lab.dir.join("src/new.rs").exists());
    }

    #[test]
    fn files_are_not_taken_back_while_another_agent_works_in_the_folder_and_it_is_named() {
        let (lab, result) = back_with("agent-here", vec![1, 2], |folder| vec![facts(1, "idle", "claude", folder, ""), facts(2, "working", "codex", &format!("{folder}/src"), "api tests")]);
        assert_eq!(result.err().as_deref(), Some("Codex in “api tests” works in this folder now: the files can be taken back once it stops."));
        assert_eq!(lab.read("src/a.rs").as_deref(), Some("fn a() { by the turn }\n"));
        assert!(lab.dir.join("src/new.rs").exists());
    }

    #[test]
    fn files_are_not_taken_back_where_a_terminal_the_core_lists_is_never_told() {
        let (lab, result) = back_with("agent-untold", vec![1, 2, 3], |folder| vec![facts(1, "idle", "claude", folder, ""), facts(2, "idle", "codex", folder, "")]);
        assert_eq!(result.err().as_deref(), Some(UNSURE));
        assert!(UNSURE.ends_with("Try again in a moment."));
        assert_eq!(lab.read("src/a.rs").as_deref(), Some("fn a() { by the turn }\n"));
        assert!(lab.dir.join("src/new.rs").exists());
    }

    /// An agent with a program of the chat's own: a turn begins with each
    /// message, and ends once the test says so.
    #[derive(Debug, Default)]
    struct Agent {
        /// What it was given and asked, in its order.
        had: Vec<String>,
        events: Vec<Event>,
        works: bool,
        /// It knows nothing of the message it is to go back to.
        lost: bool,
        /// A file and its words: the chat has looked what came of the files,
        /// and is not done, until it reads so.
        until: Option<(std::path::PathBuf, &'static str)>,
    }

    #[derive(Debug, Clone, Default)]
    struct Own(Rc<RefCell<Agent>>);

    impl Own {
        fn goes(&self, to: String) -> Result<(), String> {
            let mut agent = self.0.borrow_mut();
            if agent.works || agent.lost {
                return Err(if agent.works { "It works: stop it first." } else { "It has no record of that message." }.into());
            }
            agent.had.push(to);
            Ok(())
        }
    }

    impl Driver for Own {
        fn busy(&self) -> bool {
            self.0.borrow().works
        }
        // Told between the two looks at the files that each round has.
        fn minds(&mut self, _at_work: bool) {
            let Some((file, words)) = self.0.borrow_mut().until.take() else { return };
            let late = crate::patience::patience();
            while std::fs::read_to_string(&file).ok().as_deref() != Some(words) {
                assert!(Instant::now() < late, "the files are never taken back");
                std::thread::sleep(Duration::from_millis(1));
            }
            // And what came of it told.
            std::thread::sleep(Duration::from_millis(200));
        }
        fn can_go_back(&self) -> bool {
            true
        }
        fn go_back(&mut self, back: &Back) -> Result<J, String> {
            self.goes(format!("back to before {}", back.message.str("text").unwrap())).map(|()| J::Null)
        }
        fn undo_back(&mut self, _was: &J) -> Result<(), String> {
            self.goes("undone".into())
        }
        fn events(&mut self) -> Vec<Event> {
            std::mem::take(&mut self.0.borrow_mut().events)
        }
        fn send(&mut self, message: &Message) -> Result<bool, String> {
            let mut agent = self.0.borrow_mut();
            agent.had.push(message.text.to_owned());
            agent.events.push(Event::Sent(message.id.to_owned()));
            agent.works = true;
            Ok(true)
        }
        fn answer(&mut self, _ask: &J, _answer: &J) -> Result<bool, String> {
            Ok(false)
        }
        fn stop(&mut self, hard: bool) -> Result<(), String> {
            let mut agent = self.0.borrow_mut();
            agent.had.push(if hard { "ended" } else { "stop" }.to_owned());
            if hard {
                agent.works = false;
                agent.events.push(Event::Ended("stopped"));
            }
            Ok(())
        }
        fn option(&mut self, _id: &str, _value: &J) -> Result<(), String> {
            Ok(())
        }
        fn act(&mut self, _item: &J, _action: &str) -> Result<(), String> {
            Ok(())
        }
        fn control(&mut self, _what: &str, _request: &J) -> Result<(), String> {
            Ok(())
        }
    }

    const TURNED: &str = "fn a() { by the turn }\n";
    const BEFORE: &str = "fn a() {}\n";
    const WENT: &str = "back to before Change it";

    impl Read<Own> {
        fn had(&self) -> Vec<String> {
            self.there.0.borrow().had.clone()
        }

        /// The turn that runs ends.
        fn ends(&mut self, how: &'static str) {
            let mut agent = self.there.0.borrow_mut();
            agent.works = false;
            agent.events.push(Event::Ended(how));
            drop(agent);
            self.host.settle();
        }
    }

    /// A chat in `lab` whose one turn changed a file and ended `how`, by
    /// itself or as the person stopped it, while a message waited for it:
    /// the message it began with, and the key of the one that waits.
    fn turned(lab: &Lab, how: &'static str) -> (Read<Own>, String, String) {
        let head = J::obj().with("agent", "claude").with("name", "Claude Code").with("folder", lab.dir.to_str().unwrap()).with("session", "one");
        let mut chat = begun(head, Own::default(), &lab.dir.with_extension("sock"));
        let key = chat.ask(send("Change it"));
        chat.files_done();
        lab.write("src/a.rs", TURNED);
        let first = chat.answer(&key).unwrap().str("id").unwrap().to_owned();
        let waits = chat.ask(send("and the docs").with("when", "after"));
        if how == "stopped" {
            chat.ask(J::obj().with("do", "stop"));
        }
        chat.ends(how);
        chat.there.0.borrow_mut().had.truncate(1);
        assert_eq!((chat.had(), chat.state_of(&waits).0.as_str()), (vec!["Change it".to_owned()], "waiting"));
        (chat, first, waits)
    }

    /// A chat in `web`, whose project has `server` beside it: its one turn
    /// changed a file in each. The message it began with.
    fn turned_in_both(web: &Lab, server: &Lab) -> (Read<Own>, String) {
        tell(&[place("a1", "web", &web.dir), place("b2", "server", &server.dir)]);
        let head = J::obj().with("agent", "claude").with("name", "Claude Code").with("folder", web.dir.to_str().unwrap()).with("session", "one");
        let mut chat = begun(head, Own::default(), &web.dir.with_extension("sock"));
        let key = chat.ask(send("Change it"));
        chat.files_done();
        web.write("src/a.rs", TURNED);
        server.write("src/a.rs", TURNED);
        let first = chat.answer(&key).unwrap().str("id").unwrap().to_owned();
        chat.ends("done");
        chat.files_done();
        (chat, first)
    }

    fn both(web: &Lab, server: &Lab) -> [String; 2] {
        [web, server].map(|lab| lab.read("src/a.rs").unwrap())
    }

    #[test]
    fn files_go_back_and_come_again_in_the_repositories_that_were_asked_for() {
        for all in [true, false] {
            let (web, server) = (Lab::new(&format!("own-web-{all}")), Lab::new(&format!("own-server-{all}")));
            let (mut chat, first) = turned_in_both(&web, &server);
            let key = chat.ask(rewind(&first).with("files", true).with("all", all));
            chat.files_done();
            assert_eq!(chat.answer(&key).unwrap().str("error"), None);
            assert_eq!(both(&web, &server), [BEFORE, if all { BEFORE } else { TURNED }], "all: {all}");
            server.write("README", "since\n");
            let key = chat.ask(undo());
            chat.files_done();
            assert_eq!(chat.answer(&key).unwrap().str("error"), None);
            assert_eq!((both(&web, &server), server.read("README").as_deref()), ([TURNED, TURNED].map(str::to_owned), Some("since\n")), "all: {all}");
        }
    }

    /// Neither the files nor the conversation go back where one repository
    /// cannot, nor the files where the conversation cannot.
    #[test]
    fn nothing_goes_back_where_one_repository_or_the_conversation_cannot() {
        let (web, server) = (Lab::new("own-none-web"), Lab::new("own-none-server"));
        let (mut chat, first) = turned_in_both(&web, &server);
        chat.there.0.borrow_mut().lost = true;
        let request = || rewind(&first).with("files", true).with("all", true);
        let key = chat.ask(request());
        chat.files_done();
        assert_eq!(chat.answer(&key).unwrap().str("error"), Some("It has no record of that message. The files are put back as they were."));
        assert_eq!(both(&web, &server), [TURNED, TURNED]);
        chat.there.0.borrow_mut().lost = false;
        std::fs::remove_dir_all(server.dir.join(".git/refs/moonship")).unwrap();
        let key = chat.ask(request());
        chat.files_done();
        let why = chat.answer(&key).unwrap().str("error").unwrap().to_owned();
        assert!(why.starts_with("server could not be taken back: ") && why.ends_with(" Nothing was changed."), "{why}");
        assert_eq!((both(&web, &server), chat.had().len(), chat.undoes()), ([TURNED, TURNED].map(str::to_owned), 1, false));
    }

    /// Nor do the files come again where the conversation cannot: both stay as
    /// the going back left them, and its undo is there still.
    #[test]
    fn files_come_again_with_their_conversation_alone() {
        let (web, server) = (Lab::new("own-undo-web"), Lab::new("own-undo-server"));
        let (mut chat, first) = turned_in_both(&web, &server);
        chat.ask(rewind(&first).with("files", true).with("all", true));
        chat.files_done();
        for (lost, why, files) in [(true, Some("It has no record of that message. The files are put back as they were."), BEFORE), (false, None, TURNED)] {
            chat.there.0.borrow_mut().lost = lost;
            let key = chat.ask(undo());
            chat.files_done();
            assert_eq!((chat.answer(&key).unwrap().str("error"), both(&web, &server), chat.undoes()), (why, [files, files].map(str::to_owned), lost));
        }
    }

    /// At work it is stopped first, and goes back once it rests: the files as
    /// well, to where the turn that is stopped found them.
    #[test]
    fn it_is_stopped_first_where_it_works_and_goes_back_once_it_rests() {
        for how in ["stops", "ended", "never"] {
            let lab = Lab::new(&format!("own-stops-{how}"));
            let head = J::obj().with("agent", "claude").with("name", "Claude Code").with("folder", lab.dir.to_str().unwrap()).with("session", "one");
            let mut chat = begun(head, Own::default(), &lab.dir.with_extension("sock"));
            let key = chat.ask(send("Change it"));
            chat.files_done();
            lab.write("src/a.rs", TURNED);
            let first = chat.answer(&key).unwrap().str("id").unwrap().to_owned();
            // One that does not say so is told that it works.
            let plain = chat.ask(rewind(&first).with("files", true));
            assert!(chat.answer(&plain).unwrap().str("error").is_some(), "{how}");
            let unknown = chat.ask(rewind("nobody").with("stop", true));
            assert!(chat.answer(&unknown).unwrap().str("error").is_some(), "{how}");
            assert_eq!(chat.had(), ["Change it"], "nothing is stopped for what cannot be");
            let key = chat.ask(rewind(&first).with("files", true).with("stop", true));
            assert!(chat.answer(&key).is_none() && lab.read("src/a.rs").as_deref() == Some(TURNED), "{how}");
            // Meanwhile nothing goes to it.
            let late = chat.ask(send("Too early"));
            assert!(chat.answer(&late).unwrap().str("error").is_some(), "{how}");
            if how == "never" {
                chat.there.0.borrow_mut().works = true;
                let stops = chat.host.taking.stops.as_mut().unwrap();
                stops.ends_now();
                chat.host.settle();
                assert_eq!(chat.answer(&key).unwrap().str("error"), Some("Claude Code did not stop, so nothing was changed."));
                assert_eq!(lab.read("src/a.rs").as_deref(), Some(TURNED));
                continue;
            }
            if how == "stops" {
                chat.ends("stopped");
            } else {
                chat.host.taking.stops.as_mut().unwrap().hard_now();
                chat.host.settle();
                chat.host.settle();
            }
            chat.files_done();
            assert_eq!(chat.answer(&key).unwrap().str("text"), Some("Change it"), "{how}");
            let had = if how == "stops" { vec!["Change it", "stop", WENT] } else { vec!["Change it", "stop", "ended", WENT] };
            assert_eq!((chat.had(), lab.read("src/a.rs").as_deref()), (had.into_iter().map(str::to_owned).collect(), Some(BEFORE)), "{how}");
        }
    }

    #[test]
    fn an_agent_at_work_in_another_repository_that_is_taken_back_is_named_with_it() {
        let own = std::path::Path::new("/dev/web/src");
        let of = |name: &str| place(name, name, &std::path::Path::new("/dev").join(name));
        let way = |place: Option<Place>| Way { place, to: String::new(), from: None, works: Vec::new() };
        let named = |ways: &[Way]| folders(own.to_str().unwrap(), ways).into_iter().map(|(at, name)| format!("{} {}", at.display(), name.as_deref().unwrap_or("-"))).collect::<Vec<_>>();
        // In a project with one, the conversation's own folder, as ever.
        assert_eq!(named(&[]), ["/dev/web/src -"]);
        assert_eq!(named(&[way(None)]), ["/dev/web/src -"]);
        assert_eq!(named(&[way(Some(of("web"))), way(Some(of("server")))]), ["/dev/web/src -", "/dev/server server"]);
        assert_eq!(named(&[way(Some(of("server")))]), ["/dev/server server"]);
        // In one inside another, that is another.
        let (web, engine) = (Lab::new("agent-around"), "engine");
        let engine = web.inside(engine);
        let ways = [way(Some(place("c", "engine", &engine.dir))), way(Some(place("a", "web", &web.dir)))];
        assert_eq!(folders(engine.dir.join("src").to_str().unwrap(), &ways), [(engine.dir.join("src"), None), (web.dir.clone(), Some("web".to_owned()))]);
        let lab = Lab::new("agent-beside");
        let (folder, socket) = (lab.dir.to_str().unwrap().to_owned(), lab.dir.with_extension("sock"));
        core(&socket, vec![1, 2], vec![facts(1, "idle", "claude", "/dev/web", ""), facts(2, "working", "codex", &format!("{folder}/src"), "")]);
        let check = other_agent_check(vec![("/dev/web".into(), None), (lab.dir.clone(), Some("server".into()))], Some(1), move || std::os::unix::net::UnixStream::connect(&socket).ok());
        let works = "Codex in Terminal 2 works in server now: the files can be taken back once it stops.";
        assert_eq!((check.0)().err().as_deref(), Some(works));
        // And one elsewhere whose project has it, which may change files there.
        for (others, refused) in [(vec![place("a1", "web", Path::new("/dev/web")), place("b2", "server", &lab.dir)], Some(works)), (Vec::new(), None)] {
            let socket = lab.dir.with_extension(format!("sock{}", others.len()));
            core(&socket, vec![1, 2], vec![facts(1, "idle", "claude", "/dev/docs", ""), facts(2, "working", "codex", "/dev/web", "")]);
            tell(&others);
            let check = other_agent_check(vec![(lab.dir.clone(), Some("server".into()))], Some(1), move || std::os::unix::net::UnixStream::connect(&socket).ok());
            assert_eq!((check.0)().err().as_deref(), refused);
        }
    }

    /// Resume; Send Now on the message sent with `key`, and its removal.
    fn goes_on(chat: &Read<Own>, how: &str, key: &str) -> J {
        let id = chat.answer(key).unwrap().str("id").unwrap().to_owned();
        match how {
            "Resume" => J::obj().with("do", "go"),
            "Send Now" => J::obj().with("do", "now").with("id", id),
            _ => J::obj().with("do", "drop").with("id", id),
        }
    }

    /// One that waited for the turn before is about to go by itself as that
    /// ends, its files just being kept. It goes once they are taken back,
    /// and the conversation with them: its turn would run on files that
    /// change under it, in a conversation that is left.
    #[test]
    fn a_message_about_to_go_by_itself_waits_for_files_that_are_taken_back() {
        let lab = Lab::new("own-next");
        let (mut chat, first, _) = turned(&lab, "done");
        let key = chat.ask(rewind(&first).with("files", true));
        chat.files_done();
        assert_eq!(chat.had(), ["Change it", WENT, "and the docs"]);
        assert_eq!((chat.answer(&key).unwrap().str("error"), lab.read("src/a.rs").as_deref()), (None, Some(BEFORE)));
    }

    /// It goes too where they are back just as the chat looked for them, with
    /// nothing else to come that would wake it.
    #[test]
    fn a_message_about_to_go_by_itself_goes_where_the_files_are_back_between_two_looks() {
        let lab = Lab::new("own-between");
        let (mut chat, first, waits) = turned(&lab, "done");
        chat.there.0.borrow_mut().until = Some((lab.dir.join("src/a.rs"), BEFORE));
        chat.ask(rewind(&first).with("files", true));
        chat.files_done();
        assert_eq!((chat.had(), chat.state_of(&waits).0.as_str()), (["Change it", WENT, "and the docs"].map(str::to_owned).to_vec(), "sent"));
    }

    /// The same as they come again with Undo.
    #[test]
    fn a_message_about_to_go_by_itself_waits_for_files_that_come_again() {
        let lab = Lab::new("own-again");
        let (mut chat, first, waits) = turned(&lab, "stopped");
        chat.ask(rewind(&first).with("files", true));
        chat.files_done();
        let resume = goes_on(&chat, "Resume", &waits);
        chat.ask(resume);
        assert_eq!(chat.had(), ["Change it", WENT], "its files are kept first");
        let key = chat.ask(undo());
        chat.files_done();
        assert_eq!(chat.had(), ["Change it", WENT, "undone", "and the docs"]);
        assert_eq!((chat.answer(&key).unwrap().str("error"), lab.read("src/a.rs").as_deref()), (None, Some(TURNED)));
    }

    /// What a person lets go while the files are taken back goes after
    /// that, too: one that waited, by Resume or Send Now, and one typed in
    /// the chat's own Terminal. It makes the going back final.
    #[test]
    fn what_is_let_go_while_files_are_taken_back_goes_once_they_are() {
        for how in ["Resume", "Send Now", "typed"] {
            let lab = Lab::new(&format!("own-while-{}", &how[..4]));
            let (mut chat, first, waits) = turned(&lab, "stopped");
            let key = chat.ask(rewind(&first).with("files", true));
            if how == "typed" {
                chat.host.say("in its place");
            } else {
                let goes = goes_on(&chat, how, &waits);
                chat.ask(goes);
            }
            chat.files_done();
            assert_eq!(chat.had(), ["Change it", WENT, if how == "typed" { "in its place" } else { "and the docs" }], "{how}");
            assert_eq!((chat.answer(&key).unwrap().str("error"), lab.read("src/a.rs").as_deref(), chat.undoes()), (None, Some(BEFORE), false), "{how}");
        }
    }

    /// Where the files cannot be taken back, or the agent does not follow
    /// them, nothing goes: what waited waits as before, and one written for
    /// what was to come is not sent and says why.
    #[test]
    fn what_is_let_go_while_files_are_not_taken_back_after_all_stays() {
        for lost in [false, true] {
            for how in ["Resume", "Send Now", "typed"] {
                let lab = Lab::new(&format!("own-stays-{}-{lost}", &how[..4]));
                let (mut chat, first, waits) = turned(&lab, "stopped");
                chat.files_done();
                let held = chat.held();
                chat.there.0.borrow_mut().lost = lost;
                if !lost {
                    let turn = chat.host.talk.recent(9).iter().find(|item| item.str("kind") == Some("turn")).and_then(|turn| turn.str("id").map(str::to_owned)).unwrap();
                    chat.host.talk.checkpointed(&turn, J::obj().with("before", "0".repeat(40)), None);
                }
                let key = chat.ask(rewind(&first).with("files", true));
                if how == "typed" {
                    chat.host.say("in its place");
                } else {
                    let goes = goes_on(&chat, how, &waits);
                    chat.ask(goes);
                }
                chat.files_done();
                let at = format!("{how}, lost: {lost}");
                assert!(chat.answer(&key).unwrap().str("error").is_some() && !chat.undoes(), "{at}");
                assert_eq!((chat.had(), lab.read("src/a.rs").as_deref()), (vec!["Change it".to_owned()], Some(TURNED)), "{at}");
                assert_eq!((chat.state_of(&waits), chat.held()), (("waiting".into(), None), held), "{at}");
                if how == "typed" {
                    let typed = chat.host.talk.recent(9).into_iter().find(|item| item.str("text") == Some("in its place")).unwrap();
                    assert_eq!((typed.str("state"), typed.str("why")), (Some("failed"), Some(STAYED)), "{at}");
                }
            }
        }
    }

    /// One whose files are being kept is on its way: nothing is gone back to
    /// meanwhile, as while the agent works, with the files or without.
    #[test]
    fn nothing_is_gone_back_to_while_a_message_is_on_its_way() {
        for files in [false, true] {
            let lab = Lab::new(&format!("own-way-{files}"));
            let (mut chat, first, waits) = turned(&lab, "stopped");
            let drop = goes_on(&chat, "Drop", &waits);
            chat.ask(drop);
            chat.files_done();
            let sent = chat.asks(send("and the tests"));
            assert_eq!(chat.had().len(), 1, "its files are kept first");
            let key = chat.ask(rewind(&first).with("files", files));
            chat.files_done();
            assert_eq!(chat.answer(&key).unwrap().str("error"), Some(open::works().why.as_str()), "files: {files}");
            assert_eq!((chat.had().len(), lab.read("src/a.rs").as_deref()), (2, Some(TURNED)), "files: {files}");
            assert!(chat.host.talk.item(&first).is_some() && chat.state_of(&sent).0 != "failed");
        }
    }

    /// What waited as the conversation went back makes that final as it
    /// goes, as one sent then does. The agent has it in the conversation it
    /// went back in: Undo would have the one before go on, which knows of
    /// neither the message nor what came of it.
    #[test]
    fn a_message_that_waited_makes_the_going_back_final_as_it_goes() {
        for (how, files) in [("Resume", false), ("Send Now", false), ("Resume", true), ("Send Now", true)] {
            let lab = Lab::new(&format!("own-final-{}-{files}", &how[..4]));
            let (mut chat, first, waits) = turned(&lab, "stopped");
            chat.ask(rewind(&first).with("files", files));
            chat.files_done();
            assert!(chat.undoes() && chat.state_of(&waits).0 == "waiting", "{how}, files: {files}");
            let goes = goes_on(&chat, how, &waits);
            chat.ask(goes);
            chat.files_done();
            assert_eq!(chat.had(), ["Change it", WENT, "and the docs"], "{how}, files: {files}");
            chat.ends("done");
            assert!(!chat.undoes(), "{how}, files: {files}: Undo though a message went");
            let key = chat.ask(undo());
            chat.files_done();
            assert_eq!((chat.answer(&key).unwrap().str("error"), chat.had().len()), (Some(open::TOO_LATE), 3), "{how}, files: {files}");
        }
    }
}

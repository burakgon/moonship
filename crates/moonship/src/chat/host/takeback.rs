//! What a client asks of taking a conversation back (0.29): going back to
//! before a message, with the files or without, and undoing it until the
//! next message goes. Files are taken back on the checkpoints' thread: the
//! answer comes once they are, after what it changed.

use super::*;
use crate::chat::talk::{Back, Files, Mark};
use crate::chat::turns::{Check, Done, Start, Turns};
use std::collections::VecDeque;

/// Answers kept by their keys: the same request again gets the same.
const ANSWERS: usize = 64;

#[derive(Debug)]
enum Pending {
    /// With the checkpoint the files go back to.
    Back(Back, String),
    Undo,
    /// The files are put back as they were after a going back failed for
    /// `why`: the answer to request `key` once they are.
    Mend { key: String, why: String },
}

#[derive(Debug)]
struct Later {
    fd: RawFd,
    key: String,
    what: Pending,
}

/// What the program keeps of taking back.
#[derive(Debug, Default)]
pub(super) struct Taking {
    /// None where the conversation is followed in its Terminal, or played:
    /// the Core keeps a Terminal's checkpoints.
    turns: Option<Turns>,
    later: Option<Later>,
    /// Answers to send once what they changed was told.
    due: Vec<(RawFd, String)>,
    answers: VecDeque<(String, String)>,
    /// A message waits for the files to be kept until then, at most.
    gate: Option<Instant>,
    /// Keeping them took long this many times in a row, the last then: no
    /// message waits for them for a while.
    slow: (u8, Option<Instant>),
    /// Why no checkpoints are kept here was told.
    off_told: bool,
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
        let keeps = !driver.follows() && !talk.head.flag("play") && std::env::var_os("MOONSHIP_NO_CHECKPOINTS").is_none();
        let folder = talk.head.str("folder").unwrap_or_default().to_owned();
        // As the checkpoints' thread tells a folder in Git, without Git.
        talk.outside_git = !folder.is_empty() && !std::path::Path::new(&folder).ancestors().any(|f| f.join(".git").symlink_metadata().is_ok());
        let folder = folder.as_str();
        // The files as they are first, to tell whether they changed before
        // a turn whose files are kept only once it began.
        let mut turns = (keeps && !folder.is_empty()).then(|| Turns::new(&talk.chat, folder));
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
        self.turns.as_ref().is_some_and(Turns::owed)
    }

    /// Whether files are being taken back now: nothing else is sent meanwhile.
    pub(super) fn busy(&self) -> bool {
        self.later.is_some()
    }

    /// Whether the files of its turns are kept here.
    pub(super) fn keeps(&self) -> bool {
        self.turns.is_some()
    }

    /// Before a message goes that begins a turn: the files are kept first,
    /// and the message waits for them, `AHEAD_MOST` at most.
    fn ahead(&mut self, talk: &mut Talk) {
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
        if self.turns.is_none() || talk.gate {
            return false;
        }
        let resting = self.resting();
        let Some(turns) = self.turns.as_mut() else { return false };
        turns.ahead();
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
        if self.talk.next_goes(self.driver.as_ref()) {
            self.taking.ahead(&mut self.talk);
        }
    }

    /// A request of taking back, if `value` is one: its answer now, or none
    /// when it comes once the files are taken back.
    pub(super) fn takeback(&mut self, fd: RawFd, value: &J, who: &Who) -> Option<Option<String>> {
        let what = value.str("do")?;
        if matches!(what, "send" | "now") && !self.taking.busy() {
            if self.talk.steers(who, value) {
                if self.driver.steers_anew() {
                    self.taking.ahead_of_steer(&mut self.talk);
                }
            } else {
                self.taking.ahead(&mut self.talk);
            }
        }
        // Another chat says it continues this one (0.29).
        if what == "continued" {
            let key = value.str("key").unwrap_or_default();
            let line = match self.talk.continued(value.str("chat").unwrap_or_default()) {
                Ok(()) => J::obj().with("re", key).with("ok", true),
                Err(why) => J::obj().with("re", key).with("error", why),
            };
            return Some(Some(line.text()));
        }
        // Whether a copy can begin after an answer, asked before its tab
        // opens (0.29): as the copy's own program will find it.
        if what == "fork-check" {
            let key = value.str("key").unwrap_or_default();
            let line = match crate::chat::copy::check(&self.talk.chat, value.str("at").unwrap_or_default(), value.str("as")) {
                Ok(()) => J::obj().with("re", key).with("ok", true),
                Err(why) => J::obj().with("re", key).with("error", why),
            };
            return Some(Some(line.text()));
        }
        let undo_note = what == "act" && value.str("action") == Some("undo") && value.str("id").is_some_and(|id| self.talk.is_back_note(id));
        let send = what == "send" && self.taking.busy();
        if !matches!(what, "rewind" | "undo") && !undo_note && !send {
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
        if self.taking.busy() {
            return error("A moment: the files are being taken back.");
        }
        if who.inside {
            return error("Moonship cannot tell a person from a program inside a Terminal, so nothing there can take a conversation back. Take it back in a window or on a phone.");
        }
        let result = if what == "rewind" { self.rewind(fd, &key, value) } else { self.undo(fd, &key) };
        match result {
            Ok(Some(answer)) => Some(Some(self.answered(&key, Ok(answer)))),
            Ok(None) => Some(None),
            Err(why) => Some(Some(self.answered(&key, Err(why)))),
        }
    }

    /// `{"do":"rewind","id":MESSAGE,"files":true}`: back to before the
    /// message, and the files back to the checkpoint of its turn as well,
    /// unless another agent works in the folder now.
    fn rewind(&mut self, fd: RawFd, key: &str, value: &J) -> Result<Option<J>, String> {
        let id = value.str("id").unwrap_or_default();
        let back = self.talk.back_to(id, self.driver.as_ref())?;
        if value.flag("files") {
            let to = back.before.clone().ok_or("This turn has no checkpoint of its files.")?;
            let check = self.no_other_agent();
            let turns = self.taking.turns.as_mut().ok_or("This conversation keeps no checkpoints.")?;
            turns.restore(key, &to, &format!("files as they were before going back to {id}"), check);
            self.taking.later = Some(Later { fd, key: key.to_owned(), what: Pending::Back(back, to) });
            return Ok(None);
        }
        self.talk.go_back(back, None, self.driver.as_mut()).map(Some)
    }

    /// `{"do":"undo"}`, or the note's Undo: the conversation as it was
    /// before the going back, and the files it took back, each where it is
    /// still as the going back left it.
    fn undo(&mut self, fd: RawFd, key: &str) -> Result<Option<J>, String> {
        let record = self.talk.rewound().cloned().ok_or("There is nothing to undo: a message went since.")?;
        if self.talk.working() || self.driver.busy() {
            return Err("It works now: stop it first.".into());
        }
        let Some(back) = record.str("files") else {
            return self.talk.undo_back(self.driver.as_mut(), None).map(|()| Some(J::obj()));
        };
        let to = record.str("to").ok_or("The files of this going back cannot be undone: go back from the message again instead.")?;
        let check = self.no_other_agent();
        let turns = self.taking.turns.as_mut().ok_or("This conversation keeps no checkpoints.")?;
        turns.undo(key, back, to, "files as they were before an undo", check);
        self.taking.later = Some(Later { fd, key: key.to_owned(), what: Pending::Undo });
        Ok(None)
    }

    /// What holds before files are written: that no agent but this
    /// conversation's works in its folder now, in a Terminal of this
    /// computer's Moonship, whether it is a chat or an agent typed into a
    /// shell. Asked of this computer's Core on the checkpoints' thread.
    fn no_other_agent(&self) -> Option<Check> {
        let folder = self.talk.head.str("folder").map(str::to_owned);
        let own = std::env::var("MOONSHIP_TERMINAL").ok().and_then(|t| t.parse::<u32>().ok());
        Some(other_agent_check(folder, own, || crate::cli::local_connection(false).ok().flatten()))
    }

    /// The answer line of request `key`, kept for the same request again.
    fn answered(&mut self, key: &str, result: Result<J, String>) -> String {
        let line = match result {
            Ok(J::Obj(members)) => {
                let mut answer = J::obj().with("re", key).with("ok", true);
                if let J::Obj(all) = &mut answer {
                    all.extend(members);
                }
                answer
            }
            Ok(_) => J::obj().with("re", key).with("ok", true),
            Err(why) => J::obj().with("re", key).with("error", why),
        }
        .text();
        self.taking.answers.push_back((key.to_owned(), line.clone()));
        if self.taking.answers.len() > ANSWERS {
            self.taking.answers.pop_front();
        }
        line
    }

    /// Turns that began or ended go to the checkpoints' thread; what it did
    /// comes into the turns' items, or answers the request that waited.
    pub(super) fn checkpoints(&mut self) {
        let marks = self.talk.take_marks();
        let resting = self.taking.resting();
        let Some(turns) = self.taking.turns.as_mut() else { return };
        if !self.taking.off_told
            && let Some(why) = turns.off()
        {
            self.taking.off_told = true;
            self.talk.checkpoints_off(why);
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
                Done::Turn { turn, checkpoint, counts, unkept } => {
                    self.talk.checkpointed(&turn, checkpoint, counts);
                    if unkept {
                        self.talk.unkept(&turn);
                    }
                }
                Done::Unrecorded { turn, why, end } => self.talk.unrecorded(&turn, &why, end),
                Done::Restored { key, result } => {
                    if let Some(later) = self.taking.later.take_if(|later| later.key == key) {
                        self.finish(later, result);
                    }
                }
                Done::Ahead { slow } => {
                    self.taking.slow = if slow { (self.taking.slow.0.saturating_add(1), Some(Instant::now())) } else { (0, None) };
                    self.taking.aheads = self.taking.aheads.saturating_sub(1);
                    // The files are kept for the message that waits: it goes,
                    // and its turn has them as they were before it.
                    if self.taking.aheads == 0 && self.taking.gate.take().is_some() {
                        self.taking.kept_first = Some(true);
                        self.talk.open_gate(self.driver.as_mut());
                    }
                }
                Done::Nothing => {}
            }
        }
        // A message that waited long enough goes without them: its turn
        // has no checkpoint of before it, and says so.
        if self.taking.gate.is_some_and(|until| Instant::now() >= until) {
            self.taking.gate = None;
            self.talk.open_gate(self.driver.as_mut());
        }
    }

    /// Turns read back from the Terminal form, which came in whole: begun
    /// and ended in the agent's own program there, where no checkpoint of
    /// their files was kept as they began. Each that has none says why
    /// under it; the files are kept as they are now, for a turn begun later
    /// to tell whether they changed since.
    pub(super) fn typed(&mut self, turns: &[String]) {
        // Where none is kept at all, that is the reason, said as such.
        let Some(kept) = self.taking.turns.as_mut().filter(|kept| kept.off().is_none()) else { return };
        if turns.is_empty() || self.talk.outside_git {
            return;
        }
        for turn in turns {
            let before = self.talk.item(turn).is_some_and(|item| item.get(crate::chat::talk::CHECKPOINT).and_then(|c| c.str("before")).is_some());
            if !before {
                self.talk.unrecorded(turn, crate::chat::turns::TYPED, false);
            }
        }
        kept.quiet();
    }

    /// Files were taken back for a request that waited: the conversation
    /// follows, and the answer goes once what it changed was told.
    fn finish(&mut self, later: Later, result: Result<crate::chat::checkpoint::Restored, String>) {
        let answer = match (later.what, result) {
            // The going back failed and the files are put back: its answer
            // says how that went.
            (Pending::Mend { key, why }, result) => {
                let text = match result {
                    Ok(mended) => {
                        let mut stayed = mended.kept_as_they_are;
                        stayed.extend(mended.failed);
                        let mut names = stayed.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
                        if stayed.len() > 3 {
                            names.push_str(&format!(" and {} more", stayed.len() - 3));
                        }
                        match stayed.len() {
                            0 => format!("{why} The files are put back as they were."),
                            1 => format!("{why} The files are put back as they were, but for 1 that stays as the going back left it: {names}."),
                            n => format!("{why} The files are put back as they were, but for {n} that stay as the going back left them: {names}."),
                        }
                    }
                    Err(failed) => format!("{why} The files could not be put back as they were ({failed}): they stay as the going back left them."),
                };
                let line = self.answered(&key, Err(text));
                self.taking.due.push((later.fd, line));
                return;
            }
            (_, Err(why)) => Err(why),
            (Pending::Back(back, to), Ok(restored)) => {
                let kept = restored.before.tree.clone();
                let files = Files { before: kept.clone(), to, stayed: restored.kept_as_they_are, failed: restored.failed, new_left: restored.new_left, left_out: restored.left_out, unnamed: restored.unnamed, gone: restored.gone };
                match self.talk.go_back(back, Some(files), self.driver.as_mut()) {
                    Ok(answer) => Ok(answer),
                    Err(why) => {
                        // The conversation could not go back: the files are
                        // put back as they were, too, and the answer waits
                        // for that.
                        let Some(turns) = self.taking.turns.as_mut() else {
                            let line = self.answered(&later.key, Err(format!("{why} The files stay as the going back left them.")));
                            self.taking.due.push((later.fd, line));
                            return;
                        };
                        let mend = format!("{}-mend", later.key);
                        turns.restore(&mend, &kept, "files put back after a going back failed", None);
                        self.taking.later = Some(Later { fd: later.fd, key: mend, what: Pending::Mend { key: later.key, why } });
                        return;
                    }
                }
            }
            (Pending::Undo, Ok(restored)) => self.talk.undo_back(self.driver.as_mut(), Some(&restored)).map(|()| J::obj()),
        };
        let line = self.answered(&later.key, answer);
        self.taking.due.push((later.fd, line));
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

/// What a take-back with files is refused with where Moonship cannot tell
/// whether another agent works in the folder.
const UNSURE: &str = "Moonship could not tell whether another agent works in this folder now, so the files were not taken back. Try again in a moment.";

/// The check that no agent but the conversation's own (in Terminal `own`)
/// works in `folder` now, asked of the Core `connect` reaches: refused where
/// that cannot be told, or the folder is not a path from the root.
pub(crate) fn other_agent_check(folder: Option<String>, own: Option<u32>, connect: impl FnOnce() -> Option<std::os::unix::net::UnixStream> + Send + 'static) -> Check {
    Check(Box::new(move || {
        let folder = folder.filter(|f| f.starts_with('/')).ok_or(UNSURE)?;
        match others_working(connect(), &folder, own) {
            Ok(others) => match others.first() {
                None => Ok(()),
                Some(who) => Err(format!("{who} works in this folder now: the files can be taken back once it stops.")),
            },
            Err(()) => Err(UNSURE.into()),
        }
    }))
}

/// The agents at work in `folder`, or in a folder in it or around it, in
/// Terminals of this computer's Moonship other than `own`, as the Sidebar
/// names them, told by the Core at `stream`. Not known (an error) where
/// there is no Core, or it does not tell what each of its Terminals does
/// within two seconds.
fn others_working(stream: Option<std::os::unix::net::UnixStream>, folder: &str, own: Option<u32>) -> Result<Vec<String>, ()> {
    use crate::wire::{Reply, Request};
    let mut stream = stream.ok_or(())?;
    let until = Instant::now() + Duration::from_secs(2);
    stream.set_write_timeout(Some(Duration::from_secs(2))).map_err(drop)?;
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
        if left.is_zero() || stream.set_read_timeout(Some(left)).is_err() {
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
    // The folder as given and as the disk names it (`/tmp` is
    // `/private/tmp` on a Mac): the Core tells the latter.
    let real = std::fs::canonicalize(folder).ok().and_then(|p| p.to_str().map(str::to_owned));
    let heres: Vec<&str> = [Some(folder), real.as_deref()].into_iter().flatten().map(|f| f.trim_end_matches('/')).filter(|f| !f.is_empty()).collect();
    let within = |a: &str| {
        let a = a.trim_end_matches('/');
        !a.is_empty() && heres.iter().any(|here| a == *here || a.starts_with(&format!("{here}/")) || here.starts_with(&format!("{a}/")))
    };
    let mut ids: Vec<&u32> = facts.keys().collect();
    ids.sort();
    Ok(ids
        .into_iter()
        .filter_map(|id| facts.get(id))
        .filter(|f| Some(f.id) != own && f.exited.is_none() && matches!(f.status.as_str(), "working" | "blocked") && within(&f.folder))
        .map(|f| {
            let agent = match f.app.as_str() {
                "claude" => "Claude Code",
                "codex" => "Codex",
                "opencode" => "OpenCode",
                "pi" => "Pi",
                "antigravity" => "Antigravity",
                _ => "Another agent",
            }
            .to_owned();
            let label = [&f.name, &f.title].into_iter().find(|t| !t.trim().is_empty()).map(|t| t.trim().chars().take(40).collect::<String>());
            match label {
                Some(label) if label != agent => format!("{agent} in “{label}”"),
                _ => format!("{agent} in Terminal {}", f.id),
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::checkpoint::tests::Lab;

    /// The next thing the checkpoints' thread did, within half a minute,
    /// but for the files kept ahead of a message.
    fn next(turns: &mut Turns) -> Done {
        let until = Instant::now() + Duration::from_secs(30);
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
        let check = other_agent_check(Some(lab.dir.to_str().unwrap().to_owned()), None, move || std::os::unix::net::UnixStream::connect(&socket).ok());
        turns.restore("k1", &before, "back", Some(check));
        let Done::Restored { result, .. } = next(&mut turns) else { panic!("not answered") };
        assert_eq!(lab.read("src/a.rs").as_deref(), Some("fn a() { by the turn }\n"));
        assert_eq!(lab.read("src/new.rs").as_deref(), Some("fn new() {}\n"));
        assert_eq!(result.err().as_deref(), Some(UNSURE));
        // No Core, and a folder that is not a path from the root: the same.
        assert_eq!((other_agent_check(Some(lab.dir.to_str().unwrap().to_owned()), None, || None).0)().err().as_deref(), Some(UNSURE));
        assert_eq!((other_agent_check(Some("folder".into()), None, || None).0)().err().as_deref(), Some(UNSURE));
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
            let _ = crate::wire::send(&mut stream, &Reply::Sidebar(sidebar).encode());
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
        let check = other_agent_check(Some(folder), Some(1), move || std::os::unix::net::UnixStream::connect(&socket).ok());
        turns.restore("k1", &before, "back", Some(check));
        let Done::Restored { result, .. } = next(&mut turns) else { panic!("not answered") };
        (lab, result)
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
}

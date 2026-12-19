//! What a client asks of taking a conversation back (0.29): going back to
//! before a message, with the files or without, and undoing it until the
//! next message goes. Files are taken back on the checkpoints' thread: the
//! answer comes once they are, after what it changed.

use super::*;
use crate::chat::talk::{Back, Files, Mark};
use crate::chat::turns::{Check, Done, Turns};
use std::collections::VecDeque;

/// Answers kept by their keys: the same request again gets the same.
const ANSWERS: usize = 64;

#[derive(Debug)]
enum Pending {
    /// With the checkpoint the files go back to.
    Back(Back, String),
    Undo,
    /// The files are put back as they were after a going back failed.
    Mend,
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
}

/// After two slow checkpoints in a row, messages go without waiting for
/// one this long; then one waits again, to see.
const SLOW_REST: Duration = Duration::from_secs(5 * 60);

impl Taking {
    pub(super) fn new(talk: &Talk, driver: &dyn Driver) -> Taking {
        let keeps = !driver.follows() && !talk.head.flag("play") && std::env::var_os("MOONSHIP_NO_CHECKPOINTS").is_none();
        let folder = talk.head.str("folder").unwrap_or_default();
        Taking { turns: (keeps && !folder.is_empty()).then(|| Turns::new(&talk.chat, folder)), ..Taking::default() }
    }

    /// Whether the program should look again soon.
    pub(super) fn owed(&self) -> bool {
        self.turns.as_ref().is_some_and(Turns::owed)
    }

    /// Whether files are being taken back now: nothing else is sent meanwhile.
    pub(super) fn busy(&self) -> bool {
        self.later.is_some()
    }

    /// Before a message goes that begins a turn: the files are kept first,
    /// and the message waits for them, `AHEAD_MOST` at most.
    fn ahead(&mut self, talk: &mut Talk) {
        let Some(turns) = self.turns.as_mut() else { return };
        if talk.gate || talk.working() {
            return;
        }
        let resting = self.slow.0 >= 2 && self.slow.1.is_some_and(|at| at.elapsed() < SLOW_REST);
        turns.ahead();
        if !resting {
            talk.gate = true;
            self.gate = Some(Instant::now() + crate::chat::turns::AHEAD_MOST);
        }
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
        if what == "send" && !self.taking.busy() {
            self.taking.ahead(&mut self.talk);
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
            return error("Only a person takes a conversation back, in a window or on a phone.");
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
    /// shell. Asked of the Core on the checkpoints' thread.
    fn no_other_agent(&self) -> Option<Check> {
        let folder = self.talk.head.str("folder").filter(|f| f.starts_with('/'))?.to_owned();
        let own = std::env::var("MOONSHIP_TERMINAL").ok().and_then(|t| t.parse::<u32>().ok());
        Some(Check(Box::new(move || match others_working(&folder, own).first() {
            None => Ok(()),
            Some(who) => Err(format!("{who} works in this folder now: the files can be taken back once it stops.")),
        })))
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
        // A message that waited for the files goes once they are kept, or
        // once it waited long enough.
        if self.taking.gate.is_some_and(|until| Instant::now() >= until) {
            self.taking.gate = None;
            self.talk.open_gate(self.driver.as_mut());
        }
        let Some(turns) = self.taking.turns.as_mut() else { return };
        if !self.taking.off_told
            && let Some(why) = turns.off()
        {
            self.taking.off_told = true;
            self.talk.checkpoints_off(why);
        }
        for mark in marks {
            match mark {
                Mark::Began { turn } => turns.began(&turn),
                Mark::Ended { turn, checkpoint, began } => turns.ended(&turn, checkpoint, began),
            }
        }
        for done in turns.take() {
            match done {
                Done::Turn { turn, checkpoint, counts } => self.talk.checkpointed(&turn, checkpoint, counts),
                Done::Restored { key, result } => {
                    if let Some(later) = self.taking.later.take_if(|later| later.key == key) {
                        self.finish(later, result);
                    }
                }
                Done::Ahead { slow } => {
                    self.taking.slow = if slow { (self.taking.slow.0.saturating_add(1), Some(Instant::now())) } else { (0, None) };
                    if self.taking.gate.take().is_some() {
                        self.talk.open_gate(self.driver.as_mut());
                    }
                }
                Done::Nothing => {}
            }
        }
    }

    /// Files were taken back for a request that waited: the conversation
    /// follows, and the answer goes once what it changed was told.
    fn finish(&mut self, later: Later, result: Result<crate::chat::checkpoint::Restored, String>) {
        let answer = match (later.what, result) {
            (Pending::Mend, _) => return,
            (_, Err(why)) => Err(why),
            (Pending::Back(back, to), Ok(restored)) => {
                let kept = restored.before.tree.clone();
                let files = Files { before: kept.clone(), to, stayed: restored.kept_as_they_are, failed: restored.failed };
                match self.talk.go_back(back, Some(files), self.driver.as_mut()) {
                    Ok(answer) => Ok(answer),
                    Err(why) => {
                        // The conversation could not go back: the files are
                        // put back as they were, too.
                        if let Some(turns) = self.taking.turns.as_mut() {
                            turns.restore(&format!("{}-mend", later.key), &kept, "files put back after a going back failed", None);
                            self.taking.later = Some(Later { fd: later.fd, key: format!("{}-mend", later.key), what: Pending::Mend });
                        }
                        Err(format!("{why} The files are put back as they were."))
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

/// The agents at work in `folder`, or in a folder in it or around it, in
/// Terminals of this computer's Moonship other than `own`, as the Sidebar
/// names them: none where its Core is not running or does not answer
/// within two seconds.
fn others_working(folder: &str, own: Option<u32>) -> Vec<String> {
    use crate::wire::{Reply, Request};
    let Ok(Some(mut stream)) = crate::cli::local_connection(false) else { return Vec::new() };
    let until = Instant::now() + Duration::from_secs(2);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    if crate::wire::send(&mut stream, &Request::Sidebar.encode()).is_err() {
        return Vec::new();
    }
    let mut all: Option<Vec<u32>> = None;
    let mut facts: HashMap<u32, crate::wire::Facts> = HashMap::new();
    while Instant::now() < until {
        let Ok(frame) = crate::wire::receive(&mut stream, crate::wire::MAX_FRAME) else { break };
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
        if all.as_ref().is_some_and(|all| all.iter().all(|id| facts.contains_key(id))) {
            break;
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
    ids.into_iter()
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
        .collect()
}

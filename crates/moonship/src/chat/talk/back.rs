//! Taking a conversation back (0.29): a checkpoint of the workspace's files
//! as each turn begins and ends, told in its `turn` item; going back to
//! before a message the person sent, with the files or without; and undoing
//! that until the next message goes. Nothing is lost by it: what goes from
//! the conversation stays in the journal, at its places, until a message
//! makes the going back final, and the files as they were are a checkpoint.

use super::*;
use crate::chat::drive::open::{self, Refusal};

/// What a turn's checkpoints are told by in its item, and what a driver's
/// own `set` of the item must not take away.
pub const CHECKPOINT: &str = "checkpoint";
/// What the head keeps for another agent to be told with the first
/// message, until it went.
pub const CARRY: &str = "carry";
/// The widest access a turn ran with, and what ran in it: told in its item.
pub const ACCESS: &str = "access";
pub const RAN: &str = "ran";
const CARRIED: [&str; 6] = [CHECKPOINT, "files", "add", "del", ACCESS, RAN];

/// A turn that began or ended, for its checkpoint.
#[derive(Debug, Clone, PartialEq)]
pub enum Mark {
    Began { turn: String },
    /// With what its item says of its checkpoints so far, and when it
    /// began (milliseconds since 1970).
    Ended { turn: String, checkpoint: J, began: f64 },
}

/// What taking the files back did, for the conversation to tell.
#[derive(Debug, Clone, Default)]
pub struct Files {
    /// The checkpoint the files were kept in just before: what an undo
    /// brings back.
    pub before: String,
    /// The checkpoint they were taken back to.
    pub to: String,
    /// Those that stayed as they are.
    pub stayed: Vec<String>,
    /// Those that could not be written or removed, and stay as they were.
    pub failed: Vec<String>,
    /// New files were too many or too large in all to keep: they stay as
    /// they are.
    pub new_left: bool,
    /// Files a checkpoint left out (over 10 MB, unreadable, not a regular
    /// file): they stay as they are.
    pub left_out: Vec<String>,
    /// Files the checkpoint of then did not hold, which may be some it left
    /// out without naming them: they stay as they are.
    pub unnamed: Vec<String>,
    /// Repositories inside at that checkpoint that are no longer there:
    /// files made since stayed as they are, as some may be theirs.
    pub gone: Vec<String>,
}

/// What a note says where new files were left out of a checkpoint.
const NEW_LEFT: &str = "there were more than 20 000 of them, or more than 200 MB in all";

/// A going back the person asked for, before it is done.
#[derive(Debug, Clone)]
pub struct Back {
    /// The message gone back to before, as it was.
    pub message: J,
    /// The turn it began, if it began one.
    pub turn: Option<String>,
    /// The checkpoint of that turn: what the files go back to.
    pub before: Option<String>,
    /// The turn before it, if one was.
    pub previous: Option<String>,
    /// It and all that came after it.
    pub gone: Vec<String>,
}

impl Talk {
    /// Turns that began or ended since the last call.
    pub fn take_marks(&mut self) -> Vec<Mark> {
        std::mem::take(&mut self.marks)
    }

    /// The members of a `turn` item a driver's own `set` leaves out, kept.
    pub(super) fn carry(&self, mut item: J) -> J {
        if item.str("kind") != Some("turn") {
            return item;
        }
        let Some(old) = item.str("id").and_then(|id| self.ids.get(id)).and_then(|&k| self.entries.get(k)).and_then(|e| e.item.clone().or_else(|| self.journal.read(e.place?))) else {
            return item;
        };
        for key in CARRIED {
            if item.get(key).is_none()
                && let Some(value) = old.get(key)
            {
                item.set(key, value.clone());
            }
        }
        item
    }

    /// A checkpoint of turn `turn` was taken: what it says goes into the
    /// turn's item, `checkpoint` merged with what it said before.
    pub fn checkpointed(&mut self, turn: &str, checkpoint: J, counts: Option<(u64, u64, u64)>) {
        let Some(mut item) = self.item(turn).filter(|i| i.str("kind") == Some("turn")) else { return };
        let mut merged = item.get(CHECKPOINT).cloned().filter(|c| matches!(c, J::Obj(_))).unwrap_or_else(J::obj);
        for (key, value) in checkpoint.members() {
            merged.set(key, value.clone());
        }
        item.set(CHECKPOINT, merged);
        if let Some((files, add, del)) = counts {
            item.set("files", files);
            item.set("add", add);
            item.set("del", del);
        }
        // What ran in it comes with them.
        if self.record_due(&item) {
            item = self.recorded(item, &self.together([turn].into_iter()));
        }
        self.put(item);
    }

    /// The going back to before message `id` is, if it can be: only while
    /// nothing runs, nothing asks and the chat has the conversation, and
    /// only to a message that began a turn. In a conversation that goes on
    /// in its Terminal, also to one typed there.
    pub fn back_to(&self, id: &str, driver: &dyn Driver) -> Result<Back, Refusal> {
        let there = driver.follows();
        if there && !driver.opens() || !there && !driver.can_go_back() {
            return Err("This agent cannot go back in a conversation.".into());
        }
        if there {
            // Known before any message is pressed, and so for every one.
            if let Some(refusal) = self.told.get(open::BACK).and_then(Refusal::told) {
                return Err(refusal);
            }
            self.at_rest()?;
        }
        // One whose files are being kept is as good as sent.
        if self.running.is_some() || self.gated.is_some() || driver.busy() {
            return Err(open::works());
        }
        if !self.asks().is_empty() {
            return Err(open::asks());
        }
        if self.in_terminal() {
            return Err("It goes on in the Terminal now: bring the chat back first.".into());
        }
        let message = self.item(id).filter(|i| i.str("kind") == Some("user")).ok_or("There is no such message.")?;
        if message.get("turn").is_some() {
            return Err("Go back to the message that began that turn.".into());
        }
        if !matches!(message.str("state"), Some("sent" | "unsure")) || message.str("key").is_none() && !there && !driver.knows_typed() {
            return Err("That message did not go to the agent.".into());
        }
        let at = message.num("at").unwrap_or(f64::MAX);
        let another = |e: &Entry| e.at > at && e.kind == "note" && self.item(&e.id).is_some_and(|note| begins(&note));
        if at < self.since || self.entries.iter().any(another) {
            return Err("That message is in the conversation before this one.".into());
        }
        // One that waits stays; so does one that was not sent, where nothing
        // but the agent's own record brings back what goes.
        let stays = |e: &Entry| e.kind == "user" && self.item(&e.id).is_some_and(|item| item.str("state") == Some("waiting") || there && item.str("state") == Some("failed"));
        let gone: Vec<String> = self.entries.iter().filter(|e| e.at >= at && !stays(e)).map(|e| e.id.clone()).collect();
        // The turn it began: the first after it.
        let turn = self.entries.iter().find(|e| e.at > at && e.kind == "turn").map(|e| e.id.clone());
        let before = turn.as_deref().and_then(|turn| self.item(turn)).and_then(|turn| turn.get(CHECKPOINT)?.str("before").map(str::to_owned));
        let previous = self.entries.iter().rev().find(|e| e.at < at && e.at >= self.since && e.kind == "turn").map(|e| e.id.clone());
        Ok(Back { message, turn, before, previous, gone })
    }

    /// Goes back to before the message of `back`: it and all that came
    /// after go from the conversation, the agent goes back as well, and a
    /// note says so with an undo. `files` is what taking the files back
    /// did, where it was asked. The message's words and files are the
    /// answer, for the field.
    pub fn go_back(&mut self, back: Back, files: Option<Files>, driver: &mut dyn Driver) -> Result<J, String> {
        let was = J::obj()
            .with("session", self.head.get("session").cloned().unwrap_or(J::Null))
            .with("begun", self.head.get("begun").cloned().unwrap_or(J::Null))
            .with("fork", self.head.get("fork").cloned().unwrap_or(J::Null))
            .with("before", self.head.get("before").cloned().unwrap_or(J::Null));
        driver.go_back(&back)?;
        // Where each is in the journal, for an undo: what is not written
        // as it is now is written first.
        self.flush_growth();
        let mut places: Vec<(String, (u64, u32))> = Vec::new();
        for id in &back.gone {
            let Some(&index) = self.ids.get(id) else { continue };
            let entry = &self.entries[index];
            let place = match (&entry.item, entry.place) {
                (Some(item), place) if entry.dirty || place.is_none() => self.journal.append(&item.text(), false).ok(),
                (_, place) => place,
            };
            if let Some(place) = place {
                places.push((id.clone(), place));
            }
        }
        // What is known of its steps stays, for an undo.
        self.take_out_of_it(&back.gone);
        let record = self
            .back_note(&back.message, files.as_ref())
            .with("items", J::Arr(places.iter().map(|(id, (at, len))| J::Arr(vec![J::from(id.as_str()), J::from(*at as f64), J::from(f64::from(*len))])).collect()))
            .with("was", was);
        self.set_head("rewound", record);
        Ok(J::obj().with("text", back.message.str("text").unwrap_or_default()).with("files", J::Arr(back.message.arr("files").to_vec())))
    }

    /// Puts the note of a going back to before `message`, with Undo, and what
    /// is kept of it for that.
    pub(super) fn back_note(&mut self, message: &J, files: Option<&Files>) -> J {
        let note = format!("back-{}", self.new_id());
        let undo = J::obj().with("id", "undo").with("name", "Undo");
        self.put(J::obj().with("id", note.as_str()).with("kind", "note").with("tone", "plain").with("text", went_text(message, files)).with("action", undo));
        let mut record = J::obj().with("message", message.str("id").unwrap_or_default()).with("note", note);
        if let Some(files) = files {
            record.set("files", files.before.as_str());
            record.set("to", files.to.as_str());
        }
        record
    }

    /// The going back that waits for the next message, if one does: its
    /// record, with the checkpoint its files were kept in (`files`).
    pub fn rewound(&self) -> Option<&J> {
        self.head.get("rewound").filter(|r| matches!(r, J::Obj(_)))
    }

    /// Undoes the going back that waits: what went comes back, the agent
    /// goes on where it was, and the note goes. The files are the host's
    /// to bring back first; `files` is what that did: a note names those
    /// it left as they are.
    pub fn undo_back(&mut self, driver: &mut dyn Driver, files: Option<&crate::chat::checkpoint::Restored>) -> Result<(), String> {
        let record = self.rewound().cloned().ok_or("There is nothing to undo: a message went since.")?;
        if self.running.is_some() || driver.busy() {
            return Err("It works now: stop it first.".into());
        }
        let was = record.get("was").cloned().unwrap_or_default();
        driver.undo_back(&was)?;
        for key in ["session", "begun", "fork", "before"] {
            if let Some(value) = was.get(key) {
                self.set_head(key, value.clone());
            }
        }
        if let Some(note) = record.str("note") {
            self.remove(&[note.to_owned()]);
        }
        let mut items: Vec<J> = record
            .arr("items")
            .iter()
            .filter_map(|entry| {
                let at = entry.as_arr().get(1)?.as_num()?;
                let len = entry.as_arr().get(2)?.as_num()?;
                (at >= 0.0 && (0.0..=f64::from(u32::MAX)).contains(&len)).then(|| self.journal.read((at as u64, len as u32))).flatten()
            })
            .collect();
        items.sort_by(|a, b| a.num("at").unwrap_or(0.0).total_cmp(&b.num("at").unwrap_or(0.0)));
        self.takes_whole(|talk| {
            for item in items {
                talk.put(item);
            }
        });
        self.set_head("rewound", J::Null);
        self.undone(files);
        Ok(())
    }

    /// Says what an undo left of the files as it is, if it left any.
    pub(super) fn undone(&mut self, files: Option<&crate::chat::checkpoint::Restored>) {
        let Some(files) = files else { return };
        let since = &files.changed_since;
        let other: Vec<String> = files.kept_as_they_are.iter().chain(&files.failed).filter(|p| !since.contains(p)).cloned().collect();
        let mut text = String::new();
        if !since.is_empty() {
            text.push_str(&format!(" {} changed since {} as {} {}: {}.", capital(&count(since.len(), "file")), if since.len() == 1 { "stays" } else { "stay" }, they(since.len()), if since.len() == 1 { "is" } else { "are" }, list(since)));
        }
        if !other.is_empty() {
            text.push_str(&format!(" {} could not be put back and {} as {} {}: {}.", capital(&count(other.len(), "file")), if other.len() == 1 { "stays" } else { "stay" }, they(other.len()), if other.len() == 1 { "is" } else { "are" }, list(&other)));
        }
        if files.new_left {
            text.push_str(&format!(" New files were not put back: {NEW_LEFT}."));
        }
        if !text.is_empty() {
            let id = format!("undone-{}", self.new_id());
            let text = format!("The going back was undone.{text}");
            self.put(J::obj().with("id", id).with("kind", "note").with("tone", "plain").with("text", text));
        }
    }

    /// Says, after turn `turn`, that its new files were not kept: going
    /// back leaves them as they are.
    pub fn unkept(&mut self, turn: &str) {
        let id = format!("unkept-{turn}");
        if self.ids.contains_key(&id) {
            return;
        }
        let text = format!("New files of this turn were not kept: {NEW_LEFT}. Taking its files back leaves new files as they are.");
        self.put(J::obj().with("id", id).with("kind", "note").with("tone", "plain").with("turn", turn).with("text", text));
    }

    /// Says once, after turn `turn`, that a checkpoint of its beginning, or
    /// of its `end`, could not be made, and `why`.
    pub fn unrecorded(&mut self, turn: &str, why: &str, end: bool) {
        let id = format!("unrecorded-{turn}");
        if self.ids.contains_key(&id) {
            return;
        }
        let why = why.trim();
        let stop = if why.ends_with(['.', '!', '?']) { "" } else { "." };
        let text = if end {
            format!("The end of this turn could not be recorded, so its changes cannot be shown, nor a fork from it take its files: {why}{stop}")
        } else {
            format!("This turn could not be recorded, so it cannot be taken back: {why}{stop}")
        };
        // In its own turn, also where the next one runs by now; why its
        // beginning was not, for the question before going back (0.29).
        let mut note = J::obj().with("id", id).with("kind", "note").with("tone", "plain").with("turn", turn).with("text", text);
        if !end {
            note.set("why", format!("{why}{stop}"));
        }
        self.put(note);
    }

    /// Says once that this conversation's turns cannot be taken back with
    /// their files, and why.
    pub fn checkpoints_off(&mut self, why: &str) {
        const NOTE: &str = "checkpoints-off";
        if self.ids.contains_key(NOTE) {
            return;
        }
        let text = format!("Turns here cannot be taken back with their files. {why}");
        self.put(J::obj().with("id", NOTE).with("kind", "note").with("tone", "plain").with("text", text));
    }

    /// A message goes after a going back: it is final, and its note says
    /// so without an undo.
    pub fn settle_back(&mut self) {
        let Some(record) = self.rewound().cloned() else { return };
        if let Some(mut note) = record.str("note").and_then(|id| self.item(id)) {
            note.remove("action");
            // It is no part of the turn that may run by now.
            self.put(note.with("turn", J::Null));
        }
        self.set_head("rewound", J::Null);
    }

    /// The text that goes to the agent for message `text`: the brief of a
    /// conversation it continues before the first that goes, kept until it
    /// went.
    pub(super) fn carried(&mut self, key: &str, text: &str) -> String {
        match self.head.str(CARRY).filter(|c| !c.is_empty()) {
            Some(carry) => {
                self.carrying = Some(key.to_owned());
                format!("{carry}\n## The person's message now\n\n{text}")
            }
            None => text.to_owned(),
        }
    }

    /// Message `id` went: the brief that went with it is not sent again.
    pub(super) fn went_with(&mut self, id: &str) {
        let key = self.memory(id).and_then(|item| item.str("key")).map(str::to_owned);
        if self.carrying.is_some() && key == self.carrying {
            self.carrying = None;
            self.set_head(CARRY, J::Null);
        }
    }

    /// A member of the head, changed and kept.
    pub(super) fn set_head(&mut self, key: &str, value: J) {
        if self.head.get(key) != Some(&value) {
            self.head.set(key, value.clone());
            let _ = self.journal.append(&J::obj().with(key, value).text(), true);
        }
    }

    /// Whether `id` is the note of a going back that waits.
    pub fn is_back_note(&self, id: &str) -> bool {
        self.rewound().and_then(|r| r.str("note")) == Some(id)
    }

    /// Chat `chat` of this computer says it continues this one: a note says
    /// so, once, where its journal's head says it does.
    pub fn continued(&mut self, chat: &str) -> Result<(), String> {
        if !journal::valid(chat) {
            return Err("There is no such chat.".into());
        }
        let head = head_of(chat).ok_or("That chat is not kept on this computer.")?;
        let from = head.get("from").filter(|from| from.str("chat") == self.head.str("chat") && from.str("as") == Some("continue"));
        if from.is_none() {
            return Err("That chat does not continue this one.".into());
        }
        let id = format!("continued-{chat}");
        if self.ids.contains_key(&id) {
            return Ok(());
        }
        let name = head.str("name").filter(|name| !name.is_empty()).unwrap_or("another agent");
        let text = format!("Continued with {name} in a chat of its own, with what was said here. What is said there does not come here.");
        self.put(J::obj().with("id", id).with("kind", "note").with("tone", "plain").with("text", text));
        Ok(())
    }
}

/// Whether `message` went to the agent, or may have.
pub(super) fn sent(message: &J) -> bool {
    matches!(message.str("state"), Some("sent" | "unsure" | "sending"))
}

/// What the note of a going back to before `message` says, and of the files
/// what taking them back did, where it was asked.
fn went_text(message: &J, files: Option<&Files>) -> String {
    let first = super::super::show::sentence(message.str("text").unwrap_or_default());
    // Cut as the question cuts it: "…" where it was, no space before.
    let quoted = match first.char_indices().nth(60) {
        _ if first.is_empty() => "your message".to_owned(),
        Some((cut, _)) => format!("“{}…”", first[..cut].trim_end()),
        None => format!("“{first}”"),
    };
    let mut text = format!("Went back to before {quoted}.");
    match files {
        Some(files) if files.stayed.is_empty() => text.push_str(" The files were taken back too."),
        Some(files) => text.push_str(&format!(" The files were taken back too, but for {} that stayed as {}: {}.", count(files.stayed.len(), "file"), if files.stayed.len() == 1 { "it is" } else { "they are" }, list(&files.stayed))),
        None => text.push_str(" The files stay as they are."),
    }
    if files.is_some_and(|f| f.new_left) {
        text.push_str(&format!(" New files were not taken back: {NEW_LEFT}."));
    }
    if let Some(files) = files {
        // Folders of a repository of their own (`x/`), and files.
        let (own, single): (Vec<String>, Vec<String>) = files.left_out.iter().filter(|p| !files.gone.contains(p)).cloned().partition(|p| p.ends_with('/'));
        if !single.is_empty() {
            let one = single.len() == 1;
            text.push_str(&format!(" {} not kept (over 10 MB, unreadable or not a regular file) and {}: {}.", if one { "1 file was".to_owned() } else { format!("{} files were", single.len()) }, if one { "stays as it is" } else { "stay as they are" }, list(&single)));
        }
        if !own.is_empty() {
            let one = own.len() == 1;
            text.push_str(&format!(" {} inside this one {} not kept and {}: {}.", if one { "1 repository".to_owned() } else { format!("{} repositories", own.len()) }, if one { "was" } else { "were" }, if one { "stays as it is" } else { "stay as they are" }, list(&own)));
        }
        if !files.gone.is_empty() {
            let one = files.gone.len() == 1;
            text.push_str(&format!(" {} inside this folder at that checkpoint, {}, {} no longer there: files made since were kept, as some may be {}.", if one { "A repository" } else { "Repositories" }, list(&files.gone), if one { "is" } else { "are" }, if one { "its own" } else { "theirs" }));
        }
    }
    if let Some(files) = files.filter(|f| !f.unnamed.is_empty()) {
        let one = files.unnamed.len() == 1;
        text.push_str(&format!(" {} the checkpoint did not hold {} as {}, as it left out more files than it could name: {}.", capital(&count(files.unnamed.len(), "file")), if one { "stays" } else { "stay" }, if one { "it is" } else { "they are" }, list(&files.unnamed)));
    }
    if let Some(files) = files.filter(|f| !f.failed.is_empty()) {
        let one = files.failed.len() == 1;
        text.push_str(&format!(" {} could not be taken back and {}: {}.", capital(&count(files.failed.len(), "file")), if one { "stays as it was" } else { "stay as they were" }, list(&files.failed)));
    }
    text
}

/// The first line of chat `chat`'s journal: its head as it was made.
fn head_of(chat: &str) -> Option<J> {
    use std::io::{BufRead, Read};
    let path = kept(chat)?;
    let mut first = String::new();
    std::io::BufReader::new(std::fs::File::open(path).ok()?.take(256 << 10)).read_line(&mut first).ok()?;
    J::parse(first.trim_end()).filter(|head| head.str("chat") == Some(chat))
}

fn count(n: usize, what: &str) -> String {
    if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") }
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// "it" for one, "they" for more.
fn they(n: usize) -> &'static str {
    if n == 1 { "it" } else { "they" }
}

/// The first few of `names`, and how many more.
pub(super) fn list(names: &[String]) -> String {
    let shown: Vec<&str> = names.iter().take(3).map(String::as_str).collect();
    match names.len().saturating_sub(3) {
        0 => shown.join(", "),
        more => format!("{} and {more} more", shown.join(", ")),
    }
}

/// What a copy of a conversation begins with: its head, its items up to
/// the end of a turn, and the key of the message that began the turn after
/// it, if one did.
#[derive(Debug)]
pub struct Copied {
    pub head: J,
    pub items: Vec<J>,
    /// The turn it ends with.
    pub turn: String,
    /// The key of the message that begins the turn after it.
    pub next: Option<String>,
    /// The id of the item that begins the turn after it: a message typed
    /// in the agent's Terminal, which has no key, or the turn.
    pub after: Option<String>,
    /// Every conversation of the agent's the journal named, in the order
    /// it named them: the chat's, and each a going back copied.
    pub sessions: Vec<String>,
    /// The one of them its last turn was told in: the agent knows the turn
    /// by its name there, whatever a copy calls it.
    pub within: Option<String>,
    /// When the turn after it began, by the clock.
    pub until: Option<f64>,
}

impl Copied {
    /// All of it but its items, as the program that reads it tells another.
    pub(super) fn rest(&self) -> J {
        let mut rest = J::obj().with("head", self.head.clone()).with("turn", self.turn.as_str()).with("sessions", J::Arr(self.sessions.iter().map(|s| J::from(s.as_str())).collect()));
        for (key, value) in [("next", &self.next), ("after", &self.after), ("within", &self.within)] {
            if let Some(value) = value {
                rest.set(key, value.as_str());
            }
        }
        if let Some(until) = self.until {
            rest.set("until", until);
        }
        rest
    }

    /// What `rest` and its `items` were told of.
    pub fn of(rest: &J, items: Vec<J>) -> Option<Copied> {
        let word = |key: &str| rest.str(key).map(str::to_owned);
        Some(Copied { head: rest.get("head")?.clone(), items, turn: word("turn")?, next: word("next"), after: word("after"), within: word("within"), sessions: rest.arr("sessions").iter().filter_map(|s| s.as_str().map(str::to_owned)).collect(), until: rest.num("until") })
    }
}

/// The items of conversation `chat` of this computer up to the end of the
/// turn item `at` belongs to (a turn, or anything in one), read as the
/// journal is now without taking it from its program: what a fork begins
/// with.
pub fn up_to(chat: &str, at: &str) -> Result<Copied, String> {
    let path = kept(chat).ok_or("That conversation is not kept on this computer.")?;
    let bytes = std::fs::read(&path).map_err(|e| format!("That conversation could not be read ({e})."))?;
    copied(&bytes, at)
}

/// As `up_to`, from the journal's bytes.
pub(crate) fn copied(bytes: &[u8], at: &str) -> Result<Copied, String> {
    let mut head: Option<J> = None;
    let mut sessions: Vec<String> = Vec::new();
    let mut items: Vec<J> = Vec::new();
    let mut places: HashMap<String, usize> = HashMap::new();
    let mut gone: std::collections::HashSet<String> = std::collections::HashSet::new();
    // The conversation each item was first told in, and before a note that
    // another began in the Terminal the one that ended there.
    let mut within: HashMap<String, String> = HashMap::new();
    let mut ended: HashMap<String, String> = HashMap::new();
    for line in bytes.split(|&b| b == b'\n').filter(|l| !l.is_empty()) {
        let Some(value) = std::str::from_utf8(line).ok().and_then(J::parse) else { continue };
        match (value.str("id").map(str::to_owned), value.str("kind")) {
            (Some(id), Some("gone")) => {
                gone.insert(id);
            }
            (Some(id), Some(_)) => {
                gone.remove(&id);
                match places.get(&id) {
                    Some(&k) => items[k] = value,
                    None => {
                        if let Some(now) = sessions.last() {
                            within.insert(id.clone(), now.clone());
                        }
                        if began(&value) {
                            // The one that began may be named already.
                            let named = id.strip_prefix("note-").filter(|named| !named.is_empty());
                            let last = sessions.last().filter(|last| named.is_none_or(|named| !last.starts_with(named) && !last.ends_with(named)));
                            let was = last.or_else(|| sessions.iter().rev().find(|session| Some(*session) != sessions.last()));
                            ended.extend(was.map(|was| (id.clone(), was.clone())));
                        }
                        places.insert(id, items.len());
                        items.push(value);
                    }
                }
            }
            (None, _) => {
                let named = [value.str("session"), value.get("fork").and_then(|fork| fork.str("from"))];
                sessions.extend(named.into_iter().flatten().filter(|s| !s.is_empty()).map(str::to_owned));
                match &mut head {
                    None => head = Some(value),
                    Some(head) => {
                        for (key, member) in value.members() {
                            head.set(key, member.clone());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    let mut head = head.ok_or("That conversation has no head.")?;
    items.sort_by(|a, b| a.num("at").unwrap_or(0.0).total_cmp(&b.num("at").unwrap_or(0.0)));
    let (gone, items): (Vec<J>, Vec<J>) = items.into_iter().partition(|i| gone.contains(i.str("id").unwrap_or_default()));
    let item = items.iter().find(|i| i.str("id") == Some(at)).ok_or("There is no such answer in that conversation.")?;
    let turn = if item.str("kind") == Some("turn") { at.to_owned() } else { item.str("turn").ok_or("Fork from an answer of the agent.")?.to_owned() };
    let turn_item = items.iter().find(|i| i.str("id") == Some(turn.as_str())).ok_or("That turn is not kept.")?;
    if turn_item.get("end").is_none() {
        return Err(NOT_WHOLE.into());
    }
    let turn_at = turn_item.num("at").ok_or("That turn is not kept.")?;
    // The next turn begins with a message of its own, or with the agent,
    // where no other conversation began before it: then this answer is the
    // last of the one that ended there.
    let is_turn = |i: &&J| i.str("kind") == Some("turn") && i.str("id") != Some(turn.as_str());
    let is_message = |i: &&J| i.str("kind") == Some("user") && i.get("turn").is_none();
    let sent = |i: &&J| !matches!(i.str("state"), Some("waiting" | "failed" | "sending"));
    let after = items.iter().filter(|i| i.num("at").is_some_and(|a| a > turn_at)).find(|i| is_message(i) || is_turn(i) || begins(i));
    let next = after.and_then(|i| i.num("at")).unwrap_or(f64::MAX);
    let other = after.filter(|i| begins(i));
    let ended = other.and_then(|note| if is_anew(note) { within.get(&turn) } else { ended.get(note.str("id")?) });
    if let Some(was) = ended {
        head.set("session", was.as_str());
        head.set("fork", J::Null);
    }
    let (after, begun) = if other.is_none() {
        (after, items.iter().filter(|i| i.num("at").is_some_and(|a| a > next)).find(is_turn))
    } else {
        // What was gone back from is in the agent's record of that one still
        // where nothing was sent before the other began: it comes next there.
        let past = gone.iter().filter(|i| i.num("at").is_some_and(|a| a > turn_at && a < next));
        let begun = past.clone().find(is_turn);
        (begun.map(|turn| past.take_while(|i| i.num("at") < turn.num("at")).filter(is_message).filter(sent).last().unwrap_or(turn)), begun)
    };
    let next_key = after.filter(|i| i.str("kind") == Some("user")).and_then(|i| i.str("key")).map(str::to_owned);
    // A message sent from a chat is in the agent's record under the turn it
    // began alone.
    let of_chat = |i: &&J| i.str("kind") == Some("user") && i.str("id").is_some_and(|id| !id.starts_with("u-"));
    let begun = begun.filter(|_| after.as_ref().is_some_and(of_chat));
    let after_id = begun.or(after).and_then(|i| i.str("id")).map(str::to_owned);
    let until = begun.or(after).and_then(|i| i.num("began"));
    let earlier: std::collections::HashSet<String> = items.iter().filter(|i| i.str("kind") == Some("turn") && i.num("at").is_some_and(|a| a <= turn_at)).filter_map(|i| i.str("id").map(str::to_owned)).collect();
    let kept = items
        .into_iter()
        .filter(|i| match i.str("turn") {
            Some(turn) => earlier.contains(turn),
            None => i.num("at").is_some_and(|a| a < next),
        })
        .filter(|i| i.str("kind") != Some("user") || sent(&i))
        // A going back from what came after this answer is none of the
        // copy's, and what can still be undone there cannot be here.
        .filter(|i| !(i.str("id").is_some_and(|id| id.starts_with("back-")) && (i.get("action").is_some() || i.num("at").is_some_and(|a| a > turn_at))))
        .collect();
    let within = within.remove(&turn);
    Ok(Copied { head, items: kept, turn, next: next_key, after: after_id, sessions, within, until })
}

/// Whether `item` is the note under which another conversation begins, as
/// the agent's own program in the Terminal went to one.
fn began(item: &J) -> bool {
    item.str("kind") == Some("note") && item.str("text") == Some(BEGAN)
}

/// What a chat of its own says as New Conversation begins another with its
/// agent.
const ANEW: &str = "A new conversation begins here: ";

pub fn anew(name: &str) -> String {
    format!("{ANEW}{name} no longer has what was said above in mind.")
}

/// Whether another conversation with the agent began at `item`.
pub fn begins(item: &J) -> bool {
    began(item) || is_anew(item)
}

fn is_anew(item: &J) -> bool {
    item.str("kind") == Some("note") && item.str("text").is_some_and(|text| text.starts_with(ANEW))
}

/// Why nothing goes on yet from an answer that is still given.
pub const NOT_WHOLE: &str = "That answer is not whole yet: wait for the turn to end.";

/// What that note says.
pub const BEGAN: &str = "A new conversation began in the Terminal.";

/// Where conversation `chat` is kept, by this program or by one in a
/// Terminal.
fn kept(chat: &str) -> Option<std::path::PathBuf> {
    journal::find(&journal::folders(), chat)
}

#[cfg(test)]
mod tests;

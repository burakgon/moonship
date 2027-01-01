//! Taking a conversation back (0.29): a checkpoint of the workspace's files
//! as each turn begins and ends, told in its `turn` item; going back to
//! before a message the person sent, with the files or without; and undoing
//! that until the next message goes. Nothing is lost by it: what goes from
//! the conversation stays in the journal, at its places, until a message
//! makes the going back final, and the files as they were are a checkpoint.

use super::*;
use crate::chat::checkpoint::{Counts, Restored, Taken, Work};
use crate::chat::drive::open::{self, Refusal};
use crate::chat::several::{self, Backs, Place, named, of_it};
use crate::chat::turns::{Way, sentence};
use crate::chat::went::Trees;

/// What a turn's checkpoints are told by in its item, and what a driver's
/// own `set` of the item must not take away.
pub const CHECKPOINT: &str = "checkpoint";
/// What the head keeps for another agent to be told with the first
/// message, until it went.
pub const CARRY: &str = "carry";
/// The widest access a turn ran with, and what ran in it: told in its item.
pub const ACCESS: &str = "access";
/// The record of its agent's that a turn began with, where its id is not
/// named by that: it was told before the agent had written it down (0.51).
pub const RECORD: &str = "record";
pub const RAN: &str = "ran";
const CARRIED: [&str; 9] = [CHECKPOINT, "files", "add", "del", "named", ACCESS, RAN, super::moved::MADE, super::pulls::PULLS];

/// A turn that began or ended, for its checkpoint.
#[derive(Debug, Clone, PartialEq)]
pub enum Mark {
    Began { turn: String },
    /// With what its item says of its checkpoints so far, and when it
    /// began (milliseconds since 1970).
    Ended { turn: String, checkpoint: J, began: f64 },
}

/// An item by its id, and where its line is in the journal.
type Stands = (String, (u64, u32));

/// How a repository's files go back.
#[derive(Debug, Clone, PartialEq)]
pub struct Goes {
    pub place: Option<Place>,
    /// To which checkpoint, or why that is not known.
    pub to: Result<String, String>,
    /// Of one beside the conversation's own, what each of the turns that go
    /// did there. Nothing else goes back in it: other agents work there too.
    pub works: Vec<Work>,
}

impl Goes {
    /// Whether not one of those turns changed a file in it.
    fn untouched(&self) -> bool {
        !self.works.is_empty() && self.works.iter().all(|work| work.before.is_some() && work.before == work.after)
    }
}

/// Repositories whose files stay as they are, each with why where it was
/// asked for too.
pub type Stay = Vec<(Place, Option<String>)>;

/// What taking the files back did, for the conversation to tell.
#[derive(Debug, Clone)]
pub struct Files {
    /// In each repository they were taken back in: the checkpoint they were
    /// kept in just before, which an undo brings back, the one they were
    /// taken to, and what stayed as it is.
    pub backs: Backs,
    pub stay: Stay,
    /// Whether the first of `backs` is the first of the conversation's.
    pub first: bool,
}

impl Files {
    /// What was taken back, as another program finds it.
    pub fn trees(&self) -> Vec<Trees> {
        self.backs.0.iter().map(|(place, one)| Trees { place: place.clone(), before: one.before.tree.clone(), back: one.to.clone().unwrap_or_default() }).collect()
    }

    /// As another program left it that went back in a conversation of
    /// `folder`: none where it left the files as they were.
    pub fn kept(trees: &[Trees], folder: &str) -> Option<Files> {
        let first = trees.first()?.place.as_ref().is_none_or(|first| several::of(std::path::Path::new(folder)).first().is_none_or(|own| own.folder == first.folder));
        // How many files changed nobody kept, only in which any did.
        let restored = |one: &Trees| Restored { before: Taken { tree: one.before.clone(), ..Taken::default() }, to: Some(one.back.clone()), changed: usize::from(one.before != one.back), ..Restored::default() };
        Some(Files { backs: Backs(trees.iter().map(|one| (one.place.clone(), restored(one))).collect()), stay: Vec::new(), first })
    }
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
    /// What the files of each repository go back to, the first first: as the
    /// first of the turns that go began, among those it is told in; or why
    /// that is not known.
    pub ways: Vec<Goes>,
    /// The turn before it, if one was; of one that was sent into a turn, that.
    pub previous: Option<String>,
    /// It and all that came after it: after it was read, where that was in the
    /// middle of a turn.
    pub gone: Vec<String>,
    /// The messages among them that the agent has, the first first (0.55).
    pub said: Vec<J>,
    /// Nobody asked for it, as it takes a message back that nothing was done
    /// for: nothing of it is told, nor undone.
    pub silent: bool,
}

impl Back {
    /// How the files go back with it: in `all` repositories in which that is
    /// known, or in the first alone, as whoever tells a person of no other
    /// asks. And those that stay as they are.
    pub fn files(&self, all: bool) -> Result<(Vec<Way>, Stay), String> {
        let (mut ways, mut stay) = (Vec::new(), Vec::new());
        for (n, goes) in self.ways.iter().enumerate() {
            match (&goes.to, &goes.place) {
                (Ok(_), Some(_)) if all && n > 0 && goes.untouched() => {}
                (Ok(to), place) if all || n == 0 => ways.push(Way { place: place.clone(), to: to.clone(), from: None, works: goes.works.clone() }),
                (to, Some(place)) => stay.push((place.clone(), to.as_ref().err().filter(|_| all).cloned())),
                (_, None) => {}
            }
        }
        let midway = self.ways.iter().any(|goes| goes.to.as_ref().is_err_and(|why| why == MIDWAY));
        if ways.is_empty() { Err(if midway { MIDWAY } else { NO_FILES }.into()) } else { Ok((ways, stay)) }
    }
}

/// Why no files go back with a turn.
pub const NO_FILES: &str = "This turn has no checkpoint of its files.";
/// Why none do with a message that was sent into one.
const MIDWAY: &str = "It was sent while the agent worked, and how the files were just then was not kept.";
/// What a message sent into a turn has once it was read (0.55): the last item
/// of what the agent had done by then, which going back to it leaves.
pub const READ: &str = "readAfter";

impl Talk {
    /// Turns that began or ended since the last call.
    pub fn take_marks(&mut self) -> Vec<Mark> {
        std::mem::take(&mut self.marks)
    }

    /// The members of a `turn` item a driver's own `set` leaves out, kept.
    pub(super) fn carry(&self, mut item: J) -> J {
        if item.str("kind") == Some("user") {
            return self.read_after(item);
        }
        if item.str("kind") != Some("turn") {
            return item;
        }
        let Some(old) = item.str("id").and_then(|id| self.ids.get(id)).and_then(|&k| self.entries.get(k)).and_then(|e| e.item.clone().or_else(|| self.journal.read(e.place?))) else {
            return item;
        };
        for key in CARRIED.into_iter().chain(super::sight::COUNTED).chain(super::joins::TOLD) {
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
    pub fn checkpointed(&mut self, turn: &str, checkpoint: J, counts: Option<Counts>) {
        let Some(mut item) = self.item(turn).filter(|i| i.str("kind") == Some("turn")) else { return };
        self.outside_git = false;
        let mut merged = item.get(CHECKPOINT).cloned().filter(|c| matches!(c, J::Obj(_))).unwrap_or_else(J::obj);
        // Its beginning was known, and does not count any more.
        if checkpoint.get("why").is_some() && checkpoint.get("before").is_none() {
            merged.remove("before");
            merged.remove("head");
        }
        for (key, value) in checkpoint.members() {
            merged.set(key, value.clone());
        }
        item.set(CHECKPOINT, merged);
        if let Some(counts) = counts {
            counts.tell(&mut item);
        }
        // What ran in it comes with them.
        if self.record_due(&item) {
            item = self.recorded(item, &self.together([turn].into_iter()));
        }
        self.put(item);
    }

    /// A message sent into a turn, with the last of what the agent had done
    /// there as it read it: marked as that is told, by the driver or here.
    fn read_after(&self, item: J) -> J {
        if item.str("turn").is_none() || item.get(READ).is_some() || super::unread::is(&item) {
            return item;
        }
        let Some(old) = item.str("id").and_then(|id| self.item(id)) else { return item };
        let read = match old.str(READ) {
            Some(read) => Some(read.to_owned()),
            None if super::unread::is(&old) => {
                // Who sent another message is none of what was done.
                let mark = |entry: &&Entry| entry.kind == "note" && entry.id.strip_suffix("-task").is_some_and(|id| self.ids.contains_key(id));
                let done = |entry: &&Entry| entry.kind != "user" && !mark(entry) && (entry.turn.is_some() || entry.kind == "turn");
                self.entries.iter().rev().find(done).map(|entry| entry.id.clone())
            }
            None => None,
        };
        read.into_iter().fold(item, |item, read| item.with(READ, read))
    }

    /// Whether the agent goes back in its conversation here at all, whatever
    /// message is pressed.
    pub fn may_go_back(&self, driver: &dyn Driver) -> Result<(), Refusal> {
        let there = driver.follows();
        if there && !driver.opens() || !there && !driver.can_go_back() {
            return Err("This agent cannot go back in a conversation.".into());
        }
        self.told.get(open::BACK).filter(|_| there).and_then(Refusal::told).map_or(Ok(()), Err)
    }

    /// Whether nothing runs and nothing asks, as going back needs it. What
    /// works in the background of an agent that goes back beside it is not in
    /// the way.
    pub fn is_still(&self, driver: &dyn Driver) -> Result<(), Refusal> {
        if driver.follows() {
            self.at_rest()?;
        }
        // One whose files are being kept is as good as sent.
        if self.running.is_some() || self.gated.is_some() || driver.busy() && !driver.only_behind() {
            return Err(open::works());
        }
        if self.asks().is_empty() { Ok(()) } else { Err(open::asks()) }
    }

    /// The going back to before message `id` is, if it can be: only while
    /// nothing runs, nothing asks and the chat has the conversation. In a
    /// conversation that goes on in its Terminal, also to one typed there.
    pub fn back_to(&self, id: &str, driver: &dyn Driver) -> Result<Back, Refusal> {
        self.may_go_back(driver)?;
        self.is_still(driver)?;
        self.back_point(id, driver, false)
    }

    /// The same, whatever runs: `soon`, as that is stopped first, also to one
    /// the agent has not said to have.
    pub fn back_point(&self, id: &str, driver: &dyn Driver, soon: bool) -> Result<Back, Refusal> {
        let there = driver.follows();
        if self.in_terminal() {
            return Err("It goes on in the Terminal now: bring the chat back first.".into());
        }
        let message = self.item(id).filter(|i| i.str("kind") == Some("user")).ok_or("There is no such message.")?;
        let midway = message.str("turn").map(str::to_owned);
        if midway.is_some() && !driver.goes_into_turns() {
            return Err("Go back to the message that began that turn.".into());
        }
        if super::unread::is(&message) {
            return Err("The agent has not read that message yet: take it back instead.".into());
        }
        let went = matches!(message.str("state"), Some("sent" | "unsure")) || soon && message.str("state") == Some("sending");
        if !went || message.str("key").is_none() && !there && !driver.knows_typed() {
            return Err("That message did not go to the agent.".into());
        }
        let at = message.num("at").unwrap_or(f64::MAX);
        let other = |e: &&Entry| e.at > at && e.kind == "note" && self.item(&e.id).is_some_and(|note| super::switched::switched(&note));
        if self.entries.iter().any(|e| other(&e)) {
            return Err("Another agent went on after that message, so it cannot go back to before it.".into());
        }
        let another = |e: &Entry| e.at > at && e.kind == "note" && self.item(&e.id).is_some_and(|note| begins(&note));
        if at < self.since || self.entries.iter().any(another) {
            return Err("That message is in the conversation before this one.".into());
        }
        // One that waits stays; so does one that was not sent, where nothing
        // but the agent's own record brings back what goes.
        let stays = |e: &Entry| e.kind == "user" && self.item(&e.id).is_some_and(|item| item.str("state") == Some("waiting") || there && item.str("state") == Some("failed"));
        let Some(within) = midway else {
            let gone: Vec<String> = self.entries.iter().filter(|e| e.at >= at && !stays(e)).map(|e| e.id.clone()).collect();
            // The turn it began: the first after it.
            let turn = self.entries.iter().find(|e| e.at > at && e.kind == "turn").map(|e| e.id.clone());
            let previous = self.entries.iter().rev().find(|e| e.at < at && e.at >= self.since && e.kind == "turn").map(|e| e.id.clone());
            let (ways, said) = (self.ways_back(&gone), self.said_among(&gone));
            return Ok(Back { message, turn, ways, previous, gone, said, silent: false });
        };
        // What the agent did before it read it stays, as it does with the
        // agent: the messages since go, with what is said of them, and all
        // that was done after that.
        let goes = |e: &&Entry| e.kind == "user" && e.at >= at && !stays(e);
        let notes: Vec<String> = self.entries.iter().filter(goes).flat_map(|e| [mark_of(&e.id), format!("bypath-{}", e.id)]).collect();
        let read = message.str(READ).and_then(|read| self.ids.get(read)).map_or(at, |&k| self.entries[k].at.max(at));
        let gone: Vec<String> = self.entries.iter().filter(|e| goes(e) || notes.contains(&e.id) || e.kind != "user" && e.at > read).map(|e| e.id.clone()).collect();
        let said = self.said_among(&gone);
        Ok(Back { message, turn: None, ways: vec![Goes { place: None, to: Err(MIDWAY.into()), works: Vec::new() }], previous: Some(within), gone, said, silent: false })
    }

    /// The messages among `gone` that the agent has, or may have.
    fn said_among(&self, gone: &[String]) -> Vec<J> {
        let entries = gone.iter().filter_map(|id| self.ids.get(id).map(|&k| &self.entries[k])).filter(|entry| entry.kind == "user");
        entries.filter_map(|entry| self.item(&entry.id)).filter(|item| matches!(item.str("state"), Some("sent" | "unsure"))).collect()
    }

    /// What the files of each repository go back to as the turns among `gone`
    /// go: to the first of them that has it. One that joined the project since
    /// goes back to where it did. Those beside the conversation's own have
    /// what each of these turns did there.
    /// None of them goes back to where it was in another folder.
    fn ways_back(&self, gone: &[String]) -> Vec<Goes> {
        if let Some(folder) = gone.first().and_then(|first| self.stood_as(first)) {
            return vec![Goes { place: None, to: Err(super::moved::files_then(folder)), works: Vec::new() }];
        }
        let folder = std::path::Path::new(self.head.str("folder").unwrap_or_default());
        // Each by its folder: none of the one the conversation is in, which
        // no name was told of while the project had it alone.
        let mut ways: Vec<(Option<std::path::PathBuf>, Goes)> = Vec::new();
        let turns = gone.iter().filter_map(|id| self.ids.get(id).map(|&k| &self.entries[k])).filter(|entry| entry.kind == "turn");
        for (id, turn) in turns.filter_map(|entry| Some((entry.id.as_str(), self.item(&entry.id)?))) {
            let checkpoint = turn.get(CHECKPOINT).cloned().unwrap_or_default();
            // Of one that a later turn tells nothing of, that it was there.
            let nothing = Work { began: turn.num("began").unwrap_or(0.0), ..Work::default() };
            for (_, goes) in ways.iter_mut().filter(|(beside, _)| beside.is_some()) {
                goes.works.push(nothing.clone());
            }
            for (n, told) in std::iter::once(&checkpoint).chain(checkpoint.arr("others")).enumerate() {
                let place = Place::of(told);
                let of = place.as_ref().map(|place| place.folder.clone()).filter(|top| n > 0 || !folder.starts_with(top));
                let tree = |key: &str| told.str(key).map(str::to_owned);
                let work = of.is_some().then(|| Work { before: tree("before"), base: tree("base"), after: tree("after"), ..nothing.clone() });
                if let Some((_, goes)) = ways.iter_mut().find(|(known, _)| *known == of) {
                    goes.place = goes.place.take().or(place);
                    if let (Some(last), Some(work)) = (goes.works.last_mut(), work) {
                        *last = work;
                    }
                    continue;
                }
                let note = || self.item(&format!("unrecorded-{id}")).filter(|_| n == 0)?.str("why").map(str::to_owned);
                let to = tree("before").ok_or_else(|| tree("why").or_else(note).unwrap_or_else(|| NO_FILES.to_owned()));
                ways.push((of, Goes { place, to, works: work.into_iter().collect() }));
            }
        }
        ways.into_iter().map(|(_, goes)| goes).collect()
    }

    /// Goes back to before the message of `back`: it and all that came
    /// after go from the conversation, the agent goes back as well, and a
    /// note says so with an undo. `files` is what taking the files back
    /// did, where it was asked. The message's words and files are the
    /// answer, for the field.
    ///
    /// One line of the journal says all of it: what went and where each of
    /// those is, and with what its agent goes on. Whoever opens the
    /// conversation does the rest where this program ends after that line
    /// (`goes_back_whole`), and nothing happened where it ends before.
    pub fn go_back(&mut self, back: Back, files: Option<Files>, driver: &mut dyn Driver) -> Result<J, String> {
        let mut was = J::obj()
            .with("session", self.head.get("session").cloned().unwrap_or(J::Null))
            .with("begun", self.head.get("begun").cloned().unwrap_or(J::Null))
            .with("fork", self.head.get("fork").cloned().unwrap_or(J::Null))
            .with("before", self.head.get("before").cloned().unwrap_or(J::Null));
        let gone = self.going(&back.gone);
        let places = self.places_of(&gone)?;
        let kept = driver.go_back(&back)?;
        if kept != J::Null {
            was.set("kept", kept);
        }
        let record = self
            .back_record(&back.message, files.as_ref())
            .with("items", J::Arr(places.iter().map(|(id, (at, len))| J::Arr(vec![J::from(id.as_str()), J::from(*at as f64), J::from(f64::from(*len))])).collect()))
            .with("was", was.clone());
        let (head, rest) = self.heads_of(driver.events());
        let head = head.with("rewound", record.clone());
        let lines: Vec<String> = std::iter::once(head.text()).chain(gone.iter().map(|id| gone_line(id))).collect();
        if self.journal.append_all(&lines, true).is_err() {
            if driver.undo_back(&was).is_ok() {
                return Err(UNKEPT.into());
            }
            // Its agent has gone back, whatever the disk takes of that now.
            self.journal.note(&lines, true);
        }
        self.takes_heads(&head);
        // What is known of its steps stays, for an undo.
        self.take_out_of_it(&gone, true);
        self.put_back_note(&record);
        self.goes_first = true;
        if head.get("session").is_some() && !driver.follows() {
            self.take_unsent_anew();
            self.let_go_unsent();
        }
        for event in rest {
            self.apply(event, driver);
        }
        Ok(J::obj().with("text", back.message.str("text").unwrap_or_default()).with("files", J::Arr(back.message.arr("files").to_vec())))
    }

    /// Where each of these is in the journal, for an undo. What is not written
    /// as it is now is written first, and all of them are on the disk.
    fn places_of(&mut self, ids: &[String]) -> Result<Vec<Stands>, String> {
        self.flush_growth();
        let mut places = Vec::new();
        for id in ids {
            let Some(&index) = self.ids.get(id) else { continue };
            let entry = &self.entries[index];
            let place = match (&entry.item, entry.place) {
                (Some(item), place) if entry.dirty || place.is_none() => Some(self.journal.append(&item.text(), false).map_err(|_| UNKEPT)?),
                (_, place) => place,
            };
            places.extend(place.map(|place| (id.clone(), place)));
        }
        self.journal.flush().map_err(|_| UNKEPT)?;
        Ok(places)
    }

    /// What these say of the head, as one change of it, and the others.
    fn heads_of(&self, events: Vec<Event>) -> (J, Vec<Event>) {
        let (mut head, mut rest) = (J::obj(), Vec::new());
        for event in events {
            match event {
                Event::Session(session) => head.set("session", session),
                Event::Chosen(id, value) => head.set(id, value),
                Event::Head(change) => self.but_its_name(change).members().iter().for_each(|(key, value)| head.set(key, value.clone())),
                event => rest.push(event),
            }
        }
        (head, rest)
    }

    /// The head has these from now on, as the journal does.
    fn takes_heads(&mut self, change: &J) {
        change.members().iter().for_each(|(key, value)| self.head.set(key, value.clone()));
    }

    /// The note of the going back that `record` tells of, with Undo.
    pub(super) fn put_back_note(&mut self, record: &J) {
        let (Some(id), Some(text)) = (record.str("note"), record.str("text")) else { return };
        let undo = J::obj().with("id", "undo").with("name", "Undo");
        self.put(J::obj().with("id", id).with("kind", "note").with("tone", "plain").with("text", text).with("action", undo));
    }

    /// What is kept of a going back to before `message` until the next one
    /// goes: its note, by its id and its words, and what an undo needs.
    pub(super) fn back_record(&mut self, message: &J, files: Option<&Files>) -> J {
        let note = format!("back-{}", self.new_id());
        let mut record = J::obj().with("message", message.str("id").unwrap_or_default()).with("note", note).with("text", went_text(message, files));
        let mut others = Vec::new();
        for (n, (place, one)) in files.iter().flat_map(|files| &files.backs.0).enumerate() {
            let mut told = place.as_ref().map_or_else(J::obj, Place::json).with("files", one.before.tree.as_str());
            if let Some(to) = &one.to {
                told.set("to", to.as_str());
            }
            if n > 0 || files.is_some_and(|files| !files.first) {
                others.push(told);
                continue;
            }
            for (key, value) in told.members() {
                record.set(key, value.clone());
            }
        }
        if !others.is_empty() {
            record.set("others", J::Arr(others));
        }
        record
    }

    /// How the files come back that the going back which waits took: in each
    /// repository it took them back in. None where it left them as they were.
    pub fn ways_again(&self) -> Result<Vec<Way>, String> {
        const NO_WAY: &str = "The files of this going back cannot be undone: go back from the message again instead.";
        let record = self.rewound().cloned().unwrap_or_default();
        let way = |told: &J| {
            let to = told.str("files")?.to_owned();
            Some(told.str("to").map(|from| Way { place: Place::of(told), to, from: Some(from.to_owned()), works: Vec::new() }).ok_or_else(|| NO_WAY.to_owned()))
        };
        std::iter::once(&record).chain(record.arr("others")).filter_map(way).collect()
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
    pub fn undo_back(&mut self, driver: &mut dyn Driver, files: Option<&Restored>) -> Result<(), String> {
        let record = self.rewound().cloned().ok_or("There is nothing to undo: a message went since.")?;
        if self.running.is_some() || driver.busy() {
            return Err("It works now: stop it first.".into());
        }
        let was = record.get("was").cloned().unwrap_or_default();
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
        // They are on the disk again before its agent hears of it, and until
        // the last line it is gone back in (`goes_back_whole`).
        let came: Vec<String> = items.iter().filter_map(|item| item.str("id").map(str::to_owned)).collect();
        self.takes_whole(|talk| {
            for item in items {
                talk.put(item);
            }
        });
        let undone = if self.is_written() { driver.undo_back(&was) } else { Err(UNKEPT.to_owned()) };
        if let Err(why) = undone {
            self.take_out_of_it(&came, false);
            return Err(why);
        }
        if let Some(note) = record.str("note") {
            self.remove(&[note.to_owned()]);
        }
        let (now, rest) = self.heads_of(driver.events());
        let mut head = J::obj();
        for key in ["session", "begun", "fork", "before"] {
            if let Some(value) = was.get(key) {
                head.set(key, value.clone());
            }
        }
        now.members().iter().for_each(|(key, value)| head.set(key, value.clone()));
        head.set("rewound", J::Null);
        self.journal.note(&[head.text()], true);
        self.takes_heads(&head);
        self.undone(files);
        for event in rest {
            self.apply(event, driver);
        }
        Ok(())
    }

    /// A going back, or its undo, that was cut short as the program ended: it
    /// is gone back in for as long as its line is there, with a note that has
    /// Undo. One that a message followed is over.
    pub(super) fn goes_back_whole(&mut self) {
        let Some(record) = self.rewound().cloned() else { return };
        let note = record.str("note").and_then(|id| self.item(id));
        if self.followed() || note.as_ref().is_some_and(|note| note.get("action").is_none()) {
            return self.settle_back();
        }
        let left: Vec<String> = record.arr("items").iter().filter_map(|item| item.as_arr().first()?.as_str()).filter(|id| self.ids.contains_key(*id)).map(str::to_owned).collect();
        self.take_out_of_it(&left, false);
        if note.is_none() {
            self.put_back_note(&record);
        }
    }

    /// Says what an undo left of the files as it is, if it left any.
    pub(super) fn undone(&mut self, files: Option<&Restored>) {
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

    /// The id of the note that says `what` of turn `turn` in the repository
    /// `place`: of the first without its name, as in a project with one.
    fn note_of(&self, what: &str, turn: &str, place: Option<&Place>) -> String {
        let first = || self.item(turn).and_then(|turn| Place::of(turn.get(CHECKPOINT)?));
        match place.filter(|place| first().is_none_or(|first| first.folder != place.folder)) {
            Some(place) => format!("{what}-{turn}-{}", place.key()),
            None => format!("{what}-{turn}"),
        }
    }

    /// Says, after turn `turn`, that its new files were not kept, in the
    /// repository `place` where there are several: going back leaves them as
    /// they are.
    pub fn unkept(&mut self, turn: &str, place: Option<&Place>) {
        let id = self.note_of("unkept", turn, place);
        if self.ids.contains_key(&id) {
            return;
        }
        let (within, there) = place.map_or_else(Default::default, |place| (format!(" in {}", place.name), " there"));
        let text = format!("New files of this turn{within} were not kept: {NEW_LEFT}. Taking its files back leaves new files{there} as they are.");
        self.put(J::obj().with("id", id).with("kind", "note").with("tone", "plain").with("turn", turn).with("text", text));
    }

    /// Says once, after turn `turn`, that a checkpoint of its beginning, or
    /// of its `end`, could not be made, and `why`: in the repository `place`,
    /// or in any.
    pub fn unrecorded(&mut self, turn: &str, place: Option<&Place>, why: &str, end: bool) {
        let id = self.note_of("unrecorded", turn, place);
        if self.ids.contains_key(&id) {
            return;
        }
        let why = place.map_or_else(|| sentence(why), |_| of_it(&sentence(why)));
        let text = match (place, end) {
            (None, true) => format!("The end of this turn could not be recorded, so its changes cannot be shown, nor a fork from it take its files: {why}"),
            (None, false) => format!("This turn could not be recorded, so it cannot be taken back: {why}"),
            (Some(place), true) => format!("The end of this turn could not be recorded in {}, so its changes there cannot be shown: {why}", place.name),
            (Some(place), false) => format!("This turn could not be recorded in {}, so its files there cannot be taken back: {why}", place.name),
        };
        // In its own turn, also where the next one runs by now; why its
        // beginning was not, for the question before going back (0.29).
        let mut note = J::obj().with("id", id).with("kind", "note").with("tone", "plain").with("turn", turn).with("text", text);
        if !end {
            note.set("why", why);
        }
        self.put(note);
    }

    /// Says once that this conversation's turns cannot be taken back with
    /// their files, in the repository `place` or in any, and why.
    pub fn checkpoints_off(&mut self, place: Option<&Place>, why: &str) {
        let id = place.map_or_else(|| "checkpoints-off".to_owned(), |place| format!("checkpoints-off-{}", place.key()));
        if self.ids.contains_key(&id) {
            return;
        }
        let text = match place {
            Some(place) => format!("Turns here cannot be taken back with their files in {}: {}", place.name, of_it(&sentence(why))),
            None => format!("Turns here cannot be taken back with their files. {why}"),
        };
        self.put(J::obj().with("id", id).with("kind", "note").with("tone", "plain").with("text", text));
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
            self.set_head(super::called::HANDED, J::Bool(true));
        }
    }

    /// A member of the head, changed and kept.
    pub(super) fn set_head(&mut self, key: &str, value: J) {
        if self.head.get(key) != Some(&value) {
            self.head.set(key, value.clone());
            self.journal.note(&[J::obj().with(key, value).text()], true);
        }
    }

    /// Whether `id` is the note of a going back that waits.
    pub fn is_back_note(&self, id: &str) -> bool {
        self.rewound().and_then(|r| r.str("note")) == Some(id)
    }

    /// Chat `chat` of this computer says it began from this one, is called
    /// otherwise since or `ends`: it is counted, and where it continues this
    /// one a note says so, once, if its journal's head says it does.
    pub fn continued(&mut self, chat: &str, ends: bool) -> Result<(), String> {
        if !journal::valid(chat) {
            return Err("There is no such chat.".into());
        }
        let head = head_of(chat).ok_or("That chat is not kept on this computer.")?;
        let Some(from) = head.get("from").filter(|from| from.str("chat") == self.head.str("chat")) else {
            return Err("That chat does not continue this one.".into());
        };
        self.looks_again_for_kin(ends.then(|| chat.to_owned()));
        if from.str("as") != Some("continue") {
            return Ok(());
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
    let Some(files) = files else {
        text.push_str(" The files stay as they are.");
        return text;
    };
    let all = files.backs.joined(&files.stay.iter().map(|(place, _)| place).collect::<Vec<_>>());
    // Named are those in which anything was to go back.
    let within = files.backs.names(|one| one.changed > 0 || !one.kept_as_they_are.is_empty() || !one.failed.is_empty()).map(|names| format!(", in {names}")).unwrap_or_default();
    let stayed = &all.kept_as_they_are;
    if stayed.is_empty() {
        text.push_str(&format!(" The files were taken back too{within}."));
    } else {
        text.push_str(&format!(" The files were taken back too{within}, but for {} that stayed as {}: {}.", count(stayed.len(), "file"), if stayed.len() == 1 { "it is" } else { "they are" }, list(stayed)));
    }
    // Of the other repositories: those nobody asked for, then each that could
    // not follow.
    let unasked: Vec<&str> = files.stay.iter().filter(|(_, why)| why.is_none()).map(|(place, _)| place.name.as_str()).collect();
    if !unasked.is_empty() {
        text.push_str(&format!(" Those in {} stay as they are.", named(unasked)));
    }
    for (place, why) in files.stay.iter().filter_map(|(place, why)| Some((place, why.as_ref()?))) {
        text.push_str(&format!(" Those in {} stay as they are: {}", place.name, sentence(why)));
    }
    if all.new_left {
        let within = files.backs.names(|one| one.new_left).map(|names| format!(" in {names}")).unwrap_or_default();
        text.push_str(&format!(" New files{within} were not taken back: {NEW_LEFT}."));
    }
    // Folders of a repository of their own (`x/`), and files.
    let (own, single): (Vec<String>, Vec<String>) = all.left_out.iter().filter(|p| !all.gone.contains(p)).cloned().partition(|p| p.ends_with('/'));
    if !single.is_empty() {
        let one = single.len() == 1;
        text.push_str(&format!(" {} not kept (over 10 MB, unreadable or not a regular file) and {}: {}.", if one { "1 file was".to_owned() } else { format!("{} files were", single.len()) }, if one { "stays as it is" } else { "stay as they are" }, list(&single)));
    }
    if !own.is_empty() {
        let one = own.len() == 1;
        text.push_str(&format!(" {} inside this one {} not kept and {}: {}.", if one { "1 repository".to_owned() } else { format!("{} repositories", own.len()) }, if one { "was" } else { "were" }, if one { "stays as it is" } else { "stay as they are" }, list(&own)));
    }
    if !all.gone.is_empty() {
        let one = all.gone.len() == 1;
        text.push_str(&format!(" {} inside this folder at that checkpoint, {}, {} no longer there: files made since were kept, as some may be {}.", if one { "A repository" } else { "Repositories" }, list(&all.gone), if one { "is" } else { "are" }, if one { "its own" } else { "theirs" }));
    }
    if !all.unnamed.is_empty() {
        let one = all.unnamed.len() == 1;
        text.push_str(&format!(" {} the checkpoint did not hold {} as {}, as it left out more files than it could name: {}.", capital(&count(all.unnamed.len(), "file")), if one { "stays" } else { "stay" }, if one { "it is" } else { "they are" }, list(&all.unnamed)));
    }
    if !all.failed.is_empty() {
        let one = all.failed.len() == 1;
        text.push_str(&format!(" {} could not be taken back and {}: {}.", capital(&count(all.failed.len(), "file")), if one { "stays as it was" } else { "stay as they were" }, list(&all.failed)));
    }
    text
}

/// The first line of chat `chat`'s journal: its head as it was made.
fn head_of(chat: &str) -> Option<J> {
    journal::head(&kept(chat)?).filter(|head| head.str("chat") == Some(chat))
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
    // The agent each item came from, where several went on in it.
    let mut agents: Vec<(String, String)> = Vec::new();
    let mut answered: HashMap<String, usize> = HashMap::new();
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
                        if agents.len() > 1 {
                            answered.insert(id.clone(), agents.len() - 1);
                        }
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
                if let Some(agent) = value.str("agent") {
                    agents.push((agent.to_owned(), value.str("name").unwrap_or(agent).to_owned()));
                }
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
    let after = items.iter().filter(|i| i.num("at").is_some_and(|a| a > turn_at)).find(|i| is_message(i) || is_turn(i) || begins(i) || super::switched::switched(i));
    let next = after.and_then(|i| i.num("at")).unwrap_or(f64::MAX);
    // Another agent went on there: what this one heard next is what was said
    // to it in the same conversation once it came back.
    let same = |i: &&J| i.str("id").is_some_and(|id| within.get(id) == within.get(&turn) && answered.get(id) != answered.get(&turn));
    let after = match after.filter(|i| super::switched::switched(i)) {
        Some(_) => items.iter().filter(|i| i.num("at").is_some_and(|a| a > next)).filter(is_message).filter(sent).find(same),
        None => after,
    };
    let other = after.filter(|i| begins(i));
    let ended = other.and_then(|note| if is_anew(note) { within.get(&turn) } else { ended.get(note.str("id")?) });
    if let Some(was) = ended {
        head.set("session", was.as_str());
        head.set("fork", J::Null);
        // It is what the one is called that goes on.
        head.set("title", J::Null);
    }
    // Another agent went on since: the answer is of the one before.
    if let Some((agent, name)) = agents.get(answered.get(&turn).copied().unwrap_or(0)).filter(|(agent, _)| Some(agent.as_str()) != head.str("agent")) {
        head.set("agent", agent.as_str());
        head.set("name", name.as_str());
        head.set("session", within.get(&turn).map_or("", String::as_str));
        ["fork", "model", "effort", "mode", "access"].into_iter().for_each(|key| head.set(key, J::Null));
    }
    let (after, begun) = if other.is_none() {
        let from = after.and_then(|i| i.num("at")).unwrap_or(next);
        (after, items.iter().filter(|i| i.num("at").is_some_and(|a| a > from)).find(is_turn))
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
    let named = |i: &J| i.str(RECORD).map(|record| format!("t-{record}")).or_else(|| i.str("id").map(str::to_owned));
    let after_id = begun.or(after).and_then(named);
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
    began(item) || is_anew(item) || item.str("kind") == Some("note") && item.str("of") == Some(super::NEW)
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

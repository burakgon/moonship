//! What became of each order, by its key, so that the same press asked twice
//! makes nothing twice: also where both ask at the same moment, where the
//! answer was lost on its way, and after Moonship here started again. Each is
//! a file of its own beside the clones', written before the first thing is
//! made and at every step, and kept for a day; one of a clone that did not end
//! for as long as that is shown, and one that waits for its person for as long,
//! since what was written is in it.
use super::super::small;
use crate::chat::journal;
use crate::chat::js::J;
use crate::store::{Store, Trouble, Why};
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// So long a record is kept, in seconds.
const KEPT: u64 = 86_400;
/// So long one that asks waits for another with the same key.
const TURN: Duration = Duration::from_secs(25);

/// Where a program in a Terminal hears what this computer's Moonship keeps its
/// orders beside, where that is elsewhere than such a program would look: only
/// as in a test, whose Core has a state of its own.
pub const BESIDE: &str = "MOONSHIP_ORDERS";

/// The file or folder `what` beside this computer's list of projects.
pub fn beside(what: &str) -> Option<PathBuf> {
    let told = std::env::var_os(BESIDE).map(PathBuf::from).filter(|path| path.is_absolute());
    let mut name = told.or_else(crate::restore::path)?.into_os_string();
    name.push(what);
    Some(name.into())
}

/// The folder of the records.
fn all() -> Option<PathBuf> {
    beside(".projects.begun")
}

pub fn now_ns() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64)
}

/// What of an order is done, in the order it is done.
pub mod step {
    /// Its folder is about to be made.
    pub const MAKING: &str = "making";
    /// The folder is there.
    pub const MADE: &str = "made";
    /// Its start is about to go: from here on it may have gone.
    pub const STARTING: &str = "starting";
    /// All of it is done.
    pub const THERE: &str = "there";
    /// A clone goes on, or a start waits for something: its file and its
    /// program say how far it is.
    pub const COMING: &str = "coming";
    /// It did not come to its end, and whoever ordered it has it back.
    pub const OVER: &str = "over";
}

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub key: String,
    j: J,
}

/// Whether nothing reads of that file any more, now or later.
pub(super) fn is_damaged(trouble: &Trouble) -> bool {
    trouble.why == Why::Unread(small::NOT_OURS.into())
}

impl Record {
    pub fn new(key: &str, order: &str) -> Record {
        Record { key: key.to_owned(), j: J::obj().with("key", key).with("began", now_ns() / 1_000_000_000).with("order", order) }
    }

    /// Changes the record of `key` as it is on the disk now.
    pub fn change(key: &str, change: impl FnOnce(&mut Record)) -> Result<(), String> {
        let _turn = Self::turn(key)?;
        let mut record = Self::known(key)?.ok_or("That start is not there any more.")?;
        change(&mut record);
        record.write()
    }

    fn path(key: &str) -> Option<PathBuf> {
        super::super::valid_id(key).then(|| all().map(|all| all.join(key)))?
    }

    /// For showing it: none also where it does not read.
    pub fn read(key: &str) -> Option<Record> {
        Self::known(key).ok().flatten()
    }

    /// What is kept of the order, or why that cannot be told. Such a one may
    /// be owed to its person still, and nothing is made a second time over it.
    pub fn known(key: &str) -> Result<Option<Record>, Trouble> {
        let Some(path) = Self::path(key) else { return Ok(None) };
        let Some(bytes) = Store::new(&path).at_most(4 << 20).read()? else { return Ok(None) };
        let j = std::str::from_utf8(&bytes).ok().and_then(J::parse).filter(|j| j.str("key") == Some(key));
        j.map(|j| Some(Record { key: key.to_owned(), j })).ok_or_else(|| small::strange(&path, small::NOT_OURS))
    }

    /// As `known`, where one that is damaged is none.
    pub fn whole(key: &str) -> Result<Option<Record>, Trouble> {
        Self::known(key).or_else(|trouble| if is_damaged(&trouble) { Ok(None) } else { Err(trouble) })
    }

    /// On the disk before anything that it says is done.
    pub fn write(&self) -> Result<(), String> {
        let no = || "Moonship could not keep the start on this computer, so nothing was made. Look at the room on its disk.".to_owned();
        super::super::tools::write_whole(&Self::path(&self.key).ok_or_else(no)?, self.j.text().as_bytes()).map_err(|_| no())
    }

    /// Held while an order is carried out, or said again.
    pub fn turn(key: &str) -> Result<Option<std::fs::File>, String> {
        let path = Self::path(key).ok_or(super::KEY)?;
        super::super::settings::hold_for(&path, "This start is still being made. Ask again in a moment.", TURN)
    }

    pub fn str(&self, key: &str) -> &str {
        self.j.str(key).unwrap_or_default()
    }

    pub fn num(&self, key: &str) -> u64 {
        self.j.num(key).map_or(0, |n| n.max(0.) as u64)
    }

    pub fn flag(&self, key: &str) -> bool {
        self.j.flag(key)
    }

    pub fn arr(&self, key: &str) -> &[J] {
        self.j.arr(key)
    }

    pub fn get(&self, key: &str) -> Option<&J> {
        self.j.get(key)
    }

    pub fn set(&mut self, key: &str, value: impl Into<J>) {
        self.j.set(key, value);
    }

    pub fn step(&self) -> &str {
        self.str("step")
    }

    /// Nothing of it is owed to anybody any more, and nothing of it is kept
    /// but that it was.
    pub fn over(&mut self) {
        for key in ["order", "came", "chat", "warning"] {
            self.j.remove(key);
        }
        self.set("words", false);
        self.set("asks", false);
        self.set("step", step::OVER);
    }

    /// The file `what` beside the record of `key`.
    pub fn beside(key: &str, what: &str) -> Option<PathBuf> {
        let mut path = Self::path(key)?.into_os_string();
        path.push(what);
        Some(path.into())
    }

    pub fn forget(key: &str) {
        // All of a conversation that its agent was told at once goes with it.
        if Self::beside(key, ".chat").is_some_and(|by| by.exists())
            && let Some(record) = Self::read(key)
        {
            journal::forget(record.str("chat"));
        }
        for path in ["", ".lock", ".chat"].iter().filter_map(|what| Self::beside(key, what)) {
            let _ = std::fs::remove_file(path);
        }
    }

    /// Whether something waits in it still, `age` seconds after it was written:
    /// for its person, or for a file. That is kept as long as words are, and as
    /// its tab is (`named`, of [`super::in_tabs`]).
    pub fn waits(&self, age: u64, named: &dyn Fn(&str) -> bool) -> bool {
        self.step() == step::COMING && !self.str("chat").is_empty() && (age <= super::coming::WORDS || named(self.str("chat")))
    }

    /// Lets go of those older than a day, but for the ones in `held`, for one
    /// that waits, and for one that cannot be read now, which may be such a one.
    pub fn sweep(held: &[String]) {
        let Some(entries) = all().and_then(|all| std::fs::read_dir(all).ok()) else { return };
        let (now, named) = (SystemTime::now(), super::in_tabs());
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(key) = name.to_str().map(|name| name.split_once('.').map_or(name, |(key, _)| key)).filter(|key| super::super::valid_id(key)) else { continue };
            // As old as what it says: what lies beside it is written once.
            let said = Self::path(key).and_then(|path| path.metadata().ok()).or_else(|| entry.metadata().ok());
            let age = said.and_then(|meta| now.duration_since(meta.modified().ok()?).ok()).map_or(0, |age| age.as_secs());
            let over = || Self::known(key).is_ok_and(|record| !record.is_some_and(|record| record.waits(age, &named)));
            if age > KEPT && !held.iter().any(|kept| kept == key) && over() {
                Self::forget(key);
            }
        }
    }
}

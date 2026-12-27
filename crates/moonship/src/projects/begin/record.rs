//! What became of each order, by its key, so that the same press asked twice
//! makes nothing twice: also where both ask at the same moment, where the
//! answer was lost on its way, and after Moonship here started again. Each is
//! a file of its own beside the clones', written before the first thing is
//! made and at every step, and kept for a day; one of a clone that did not end
//! for as long as that is shown, since what was written is in it.
use crate::chat::js::J;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// So long a record is kept, in seconds.
const KEPT: u64 = 86_400;
/// So long one that asks waits for another with the same key.
const TURN: Duration = Duration::from_secs(25);

/// The folder of the records.
fn all() -> Option<PathBuf> {
    let mut name = crate::restore::path()?.into_os_string();
    name.push(".projects.begun");
    Some(name.into())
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
}

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub key: String,
    j: J,
}

impl Record {
    pub fn new(key: &str, order: &str) -> Record {
        Record { key: key.to_owned(), j: J::obj().with("key", key).with("at", now_ns() / 1_000_000_000).with("order", order) }
    }

    fn path(key: &str) -> Option<PathBuf> {
        super::super::valid_id(key).then(|| all().map(|all| all.join(key)))?
    }

    pub fn read(key: &str) -> Option<Record> {
        let bytes = super::super::read_private(&Self::path(key)?, 4 << 20).ok()??;
        let j = J::parse(std::str::from_utf8(&bytes).ok()?).filter(|j| j.str("key") == Some(key))?;
        Some(Record { key: key.to_owned(), j })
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

    pub fn forget(key: &str) {
        let Some(path) = Self::path(key) else { return };
        let _ = std::fs::remove_file(&path);
        let mut lock = path.into_os_string();
        lock.push(".lock");
        let _ = std::fs::remove_file(PathBuf::from(lock));
    }

    /// Lets go of those older than a day, but for the ones in `held`.
    pub fn sweep(held: &[String]) {
        let Some(entries) = all().and_then(|all| std::fs::read_dir(all).ok()) else { return };
        let now = SystemTime::now();
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(key) = name.to_str().map(|name| name.strip_suffix(".lock").unwrap_or(name)).filter(|key| super::super::valid_id(key)) else { continue };
            let old = entry.metadata().and_then(|meta| meta.modified()).is_ok_and(|at| now.duration_since(at).is_ok_and(|age| age.as_secs() > KEPT));
            if old && !held.iter().any(|kept| kept == key) {
                Self::forget(key);
            }
        }
    }
}

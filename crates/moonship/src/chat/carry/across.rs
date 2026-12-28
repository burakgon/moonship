//! A conversation goes on on another computer, with its code (0.51,
//! ADR-0084): what its own program does for that on the computer it is on.
//! It says what would go ([`Leaves::look`]), and packs that into three files
//! ([`Leaves::pack`]): what is told of it, the conversation ([`parcel`]), and
//! the code in the state its folder is in (`checkpoint::far`). Whoever carries
//! them reads them from the program, a part at a time
//! (`projects::across::way`), and the other computer takes them in
//! (`projects::across`).
//!
//! No login goes along. A file with a key in it does where a person said so of
//! that very file. Nothing here is another afterwards: the conversation and its
//! folder are as they were.
use super::{along::Along, claude, parcel, record_of};
use crate::agents::Agent;
use crate::chat::js::{self, J};
use crate::chat::visuals;
use crate::projects::across::{self as projects, CODE, PARTS, TALK, TOLD};
use std::fs::{DirBuilder, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// Said where it cannot be packed.
pub const FAILED: &str = "Moonship could not pack it. Look at the room on this computer’s disk.";
/// Where what is on its way lies, in the folder of the chats.
const PLACE: &str = "across";
/// How much of one of the files goes at once.
pub const PART: usize = 600 << 10;

/// A conversation that is to go on on another computer, as its own program
/// knows it.
#[derive(Clone)]
pub struct Leaves {
    pub agent: Agent,
    pub session: String,
    pub folder: String,
    /// The folder its program keeps its own in, where that is known, and the
    /// profile it is had through.
    pub home: Option<PathBuf>,
    pub profile: String,
    pub state: J,
    /// It is a chat, and not in its agent's own program; and the Terminal it is
    /// in.
    pub chat: bool,
    pub terminal: u32,
    /// What runs in the background, by its words: it stays.
    pub behind: Vec<String>,
}

/// What the carrier asks for it to be packed by.
#[derive(Clone, Default)]
pub struct Asks {
    /// Its key, and what the person calls the other computer.
    pub way: String,
    pub to: String,
    /// What the repository there has.
    pub has: Vec<String>,
    /// The files with a key in them that go along.
    pub private: Vec<String>,
    pub first: String,
}

/// It is packed. The files go with this.
pub struct Pack {
    /// The conversation in it.
    session: String,
    folder: PathBuf,
    /// How long each of the files is.
    sizes: Vec<(&'static str, u64)>,
    /// How its work tree stood, for when it comes back.
    stood: Option<J>,
    /// When, in milliseconds since 1970: what is said later stays.
    pub at: f64,
}

impl Drop for Pack {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

impl Pack {
    pub fn json(&self) -> J {
        J::obj().with("parts", self.sizes.iter().fold(J::obj(), |all, (name, size)| all.with(name, *size))).with("at", self.at).with("session", self.session.as_str())
    }

    /// The part of the file `name` from `from` on, and how much of all of them
    /// is there with it.
    pub fn read(&self, name: &str, from: u64) -> Result<(J, f64), String> {
        const GONE: &str = "Moonship could not read what it packed.";
        let at = self.sizes.iter().position(|(one, _)| *one == name).ok_or(GONE)?;
        let mut file = std::fs::File::open(self.folder.join(name)).map_err(|_| GONE)?;
        let mut bytes = Vec::new();
        file.seek(SeekFrom::Start(from)).and_then(|_| file.take(PART as u64).read_to_end(&mut bytes)).map_err(|_| GONE)?;
        let before: u64 = self.sizes[..at].iter().map(|(_, size)| size).sum();
        let all: u64 = self.sizes.iter().map(|(_, size)| size).sum();
        let done = (before + from + bytes.len() as u64) as f64 / all.max(1) as f64;
        Ok((J::obj().with("data", crate::resume::encoded(&bytes)), done.min(1.)))
    }

    /// It is there: how its folder stood is kept for when it comes back.
    pub fn went(&self) {
        if let Some(stood) = &self.stood {
            projects::keep_stood(stood);
        }
    }
}

/// Lets go of what a program left that was ended in the middle of it.
pub fn sweep() {
    let Some(all) = place() else { return };
    for one in std::fs::read_dir(all).into_iter().flatten().flatten() {
        let old = one.metadata().and_then(|meta| meta.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|age| age.as_secs() > 24 * 60 * 60));
        if old {
            let _ = std::fs::remove_dir_all(one.path());
        }
    }
}

fn place() -> Option<PathBuf> {
    Some(crate::chat::state_folder()?.join("chats").join(PLACE))
}

impl Leaves {
    /// What would go: how, and what of its code; for a client to say it before
    /// the press.
    pub fn look(&self) -> Result<J, String> {
        let record = self.record()?;
        let mut told = J::obj().with("agent", self.agent.chat_name()).with("folder", self.folder.as_str()).with("size", record.metadata().map_or(0, |meta| meta.len())).with("behind", J::Arr(self.behind.iter().map(|name| J::from(name.as_str())).collect()));
        if let Some(code) = projects::code(&self.folder) {
            told.set("code", code);
        }
        Ok(told)
    }

    fn record(&self) -> Result<PathBuf, String> {
        let name = self.agent.title();
        record_of(self.agent, &self.session, self.home.as_deref()).ok_or_else(|| format!("{name} has nothing of this conversation on this computer’s disk yet. Send a message first."))
    }

    /// Packs all of it, with what was written in it and not sent (`along`).
    pub fn pack(&self, asks: &Asks, along: &Along) -> Result<Pack, String> {
        let at = js::now_ms();
        let folder = place().map(|all| all.join(&asks.way)).ok_or(FAILED)?;
        let _ = std::fs::remove_dir_all(&folder);
        DirBuilder::new().recursive(true).mode(0o700).create(&folder).map_err(|_| FAILED)?;
        let mut pack = Pack { session: self.session.clone(), folder, sizes: Vec::new(), stood: None, at };
        let record = self.record()?;
        let from = claude::Lies::of(&record).ok_or_else(|| format!("{} keeps this conversation where Moonship cannot copy it.", self.agent.title()))?;
        let how = super::as_it_is(&self.state, crate::chat::drive::claude::as_it_was_in(&record));
        let word = |key: &str| self.state.str(key).unwrap_or_default().to_owned();
        let mut told = J::obj()
            .with("version", 1u64)
            .with("agent", self.agent.chat_name())
            .with("session", self.session.as_str())
            .with("folder", self.folder.as_str())
            .with("chat", self.chat)
            .with("profile", self.profile.as_str())
            .with("home", std::env::var("HOME").unwrap_or_default())
            .with("title", word("title"))
            .with("how", J::obj().with("model", how.model.as_str()).with("effort", how.effort.as_str()).with("mode", how.mode.as_str()).with("first", asks.first.as_str()))
            .with("behind", J::Arr(self.behind.iter().map(|name| J::from(name.as_str())).collect()))
            .with("waited", J::Arr(along.waited.iter().map(without_files).collect()));
        if let Some(draft) = &along.draft {
            told.set("draft", draft.clone());
        }
        if let Some(called) = projects::called(self.terminal) {
            told.set("called", called);
        }
        parcel::pack(&from, &visuals::folders(self.agent.chat_name(), &self.session, &record), &pack.folder.join(TALK)).map_err(|_| FAILED)?;
        if let Some((code, stood)) = projects::pack(&self.folder, &asks.way, &asks.has, &asks.private, &pack.folder.join(CODE))? {
            told.set("code", code);
            pack.stood = Some(stood);
        }
        write(&pack.folder.join(TOLD), told.text().as_bytes()).map_err(|_| FAILED)?;
        for name in PARTS {
            if let Ok(meta) = pack.folder.join(name).metadata() {
                pack.sizes.push((name, meta.len()));
            }
        }
        Ok(pack)
    }
}

/// A message that waited, as it goes to another computer: its files stay.
fn without_files(item: &J) -> J {
    let mut item = item.clone();
    if !item.arr("files").is_empty() {
        item.remove("files");
        let why = item.str("why").unwrap_or_default().to_owned();
        item.set("why", format!("{why} {FILES}"));
    }
    item
}

/// What is said of a message that waited and had files.
const FILES: &str = "Its files stayed on the other computer.";

fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?.write_all(bytes)
}

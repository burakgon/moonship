//! The files that Moonship keeps for a person: how one is read, and the one way
//! in which it is changed (ADR-0091).
//!
//! Each place did this in a way of its own, and the same three things went
//! wrong in many of them. A file that could not be read was taken for none, and
//! the next change wrote over all that was in it. A change that the disk refused
//! was told as done. And of two that changed one file at once the change of one
//! was gone. So a file is none only where the system says that there is none.
//! Whoever changes it has it alone from the reading to the writing. What is to
//! be written is read by the same reader first. And whatever stands in the way
//! is said in words, with the file as it was.

pub mod whose;

use crate::fall;
use crate::restore::{self, beside};
use std::fmt;
use std::fs::File;
use std::io::{self, Read as _, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, FileExt as _, MetadataExt as _, OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long one that changes a file waits for another that does.
const TURN: Duration = Duration::from_secs(5);

/// How often a change is made anew where another program, which takes no turn,
/// saved the file meanwhile, as an editor does.
const TRIES: usize = 5;

/// The most a file holds unless it is said: far more than any that is read
/// whole each time.
const MOST: u64 = 16 << 20;

/// One file that is kept for a person.
#[derive(Debug, Clone)]
pub struct Store {
    path: PathBuf,
    most: u64,
    twice: bool,
    quick: bool,
    theirs: bool,
}

/// What a file is from then on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum New {
    /// What it was.
    Same,
    Bytes(Vec<u8>),
    /// There is none any more.
    Gone,
}

/// What stands in the way of reading or changing a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trouble {
    pub path: PathBuf,
    pub why: Why,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// There is one, and the system does not hand it out, for now or for good.
    Unread(String),
    /// It is a link to what is not there now, as on a disk that is away.
    Away,
    /// It is larger than any that Moonship writes, or was to be.
    Large,
    /// It is there to be read alone.
    Shut,
    /// Another one changes it all the time.
    Busy,
    /// It would not have been read again as it was meant, which is a fault of
    /// Moonship's.
    Wrong,
    /// The disk did not take it.
    Unwritten(String),
}

impl Trouble {
    fn new(path: &Path, why: Why) -> Trouble {
        Trouble { path: path.to_owned(), why }
    }

    /// Whether it may be over in a moment: then asking again is worth it.
    pub fn passes(&self) -> bool {
        !matches!(self.why, Why::Large | Why::Wrong)
    }

    /// Why alone, for a sentence that says the rest.
    pub fn reason(&self) -> String {
        match &self.why {
            Why::Unread(why) | Why::Unwritten(why) => why.clone(),
            Why::Away => "it leads to a file that is not there now".into(),
            Why::Large => "it is too large".into(),
            Why::Shut => "it can only be read".into(),
            Why::Busy => "another program is changing it".into(),
            Why::Wrong => "it would not read the same again".into(),
        }
    }
}

/// What a person reads, where a change was to be made: it was not, and the file
/// is as it was.
impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let file = crate::projects::tools::tilde(&self.path);
        match &self.why {
            Why::Unread(why) => write!(f, "Cannot read {file}: {why}. Nothing was changed."),
            Why::Away => write!(f, "{file} leads to a file that is not there now. Nothing was changed."),
            Why::Large => write!(f, "{file} would be too large to be read again. Nothing was changed."),
            Why::Shut => write!(f, "{file} can only be read. Nothing was changed."),
            Why::Busy => write!(f, "Another program is changing {file}. Try again."),
            Why::Wrong => write!(f, "Moonship could not write {file} so that it reads the same again. Nothing was changed. Please report it."),
            Why::Unwritten(why) => write!(f, "Cannot write {file}: {why}. Nothing was changed."),
        }
    }
}

impl From<Trouble> for String {
    fn from(trouble: Trouble) -> String {
        trouble.to_string()
    }
}

/// Why a change was not made and nothing else of it, for who says the rest in
/// words of their own ([`Store::change_as`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reason(pub String);

impl From<Trouble> for Reason {
    fn from(trouble: Trouble) -> Reason {
        Reason(trouble.reason())
    }
}

impl<'a> From<&'a str> for Reason {
    fn from(why: &'a str) -> Reason {
        Reason(why.to_owned())
    }
}

/// Whether nothing is at `path`. An error where that cannot be told, as where
/// what leads there is a link to a disk that is away.
pub fn absent(path: &Path) -> Result<bool, Why> {
    for part in path.ancestors() {
        match part.symlink_metadata() {
            Ok(meta) if meta.is_symlink() && part.metadata().is_err() => return Err(Why::Away),
            Ok(_) => return Ok(part != path),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(Why::Unread(words(&e))),
        }
    }
    Ok(true)
}

/// What a file of lines holds, as text: a byte that is none stands as one
/// letter, which no line of Moonship's has.
pub fn text_of(held: Option<&[u8]>) -> String {
    String::from_utf8_lossy(held.unwrap_or_default()).into_owned()
}

/// The lines of `text`, each as it is, also where it ends as on Windows.
pub fn lines_of(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text.split('\n').collect();
    lines.pop_if(|last| last.is_empty());
    lines
}

/// `text` as it is to be written over `held`: a line in which a byte is no text
/// keeps that byte where nobody changed the line.
pub fn bytes_of(text: &str, held: Option<&[u8]>) -> Vec<u8> {
    let held = held.unwrap_or_default();
    let mut odd: Vec<&[u8]> = held.split(|byte| *byte == b'\n').filter(|line| std::str::from_utf8(line).is_err()).collect();
    let lines: Vec<&[u8]> = text.split('\n').map(|line| match odd.iter().position(|odd| String::from_utf8_lossy(odd) == line) {
        Some(at) => odd.remove(at),
        None => line.as_bytes(),
    }).collect();
    lines.join(&b'\n')
}

/// Whether the file at `path` has its second name, and so is on the disk
/// ([`Store::twice`]).
fn has_both(path: &Path) -> bool {
    let this = |path: &Path| path.symlink_metadata().ok().map(|meta| (meta.dev(), meta.ino()));
    this(path).is_some_and(|file| this(&beside(path, restore::FLUSHED)) == Some(file))
}

/// The system's own words, without the number it gives them.
pub fn words(e: &io::Error) -> String {
    let said = e.to_string();
    said.split(" (os error").next().unwrap_or(&said).to_owned()
}

/// A name beside `path` that nothing has yet, for what was there and did not
/// read: none of those is ever written over.
pub fn free_aside(path: &Path) -> PathBuf {
    (1u32..).map(|n| beside(path, &format!(".aside-{n}"))).find(|to| to.symlink_metadata().is_err()).unwrap_or_default()
}

/// The one of them that what is at `path` has by now.
fn has_aside(path: &Path) -> Option<PathBuf> {
    let is = path.metadata().ok()?;
    let same = |other: &std::fs::Metadata, to: &Path| {
        let copy = || is.is_file() && other.is_file() && other.len() == is.len() && std::fs::read(path).is_ok_and(|bytes| std::fs::read(to).is_ok_and(|copy| copy == bytes));
        (other.dev(), other.ino()) == (is.dev(), is.ino()) || copy()
    };
    (1u32..).map(|n| beside(path, &format!(".aside-{n}"))).map_while(|to| to.symlink_metadata().ok().map(|other| (other, to))).find_map(|(other, to)| same(&other, &to).then_some(to))
}

impl Store {
    pub fn new(path: impl Into<PathBuf>) -> Store {
        Store { path: path.into(), most: MOST, twice: false, quick: false, theirs: false }
    }

    /// The most it holds, for the reader and for the writer alike.
    pub fn at_most(mut self, bytes: u64) -> Store {
        self.most = bytes;
        self
    }

    /// Keeps what was flushed last by a second name as well ([`restore::keep`]),
    /// for what a person has once and cannot make again.
    pub fn twice(mut self) -> Store {
        self.twice = true;
        self
    }

    /// Does not wait for the disk: for what changes with every key that
    /// somebody types, or is soon kept elsewhere. It is whole at any moment, and
    /// only a loss of power in the next seconds can take the change back.
    pub fn quick(mut self) -> Store {
        self.quick = true;
        self
    }

    /// It is one of a person's own files, as what their shell or an agent
    /// reads: where there is none yet, the new one and its folder are made as
    /// any program makes them, for whoever may look into that person's files.
    /// Any other new file is theirs alone to read.
    pub fn theirs(mut self) -> Store {
        self.theirs = true;
        self
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// What it holds. None only where there is no such file.
    pub fn read(&self) -> Result<Option<Vec<u8>>, Trouble> {
        self.read_at(&self.itself()?)
    }

    /// Changes it. `change` gets what it holds now and says what it holds from
    /// then on, with what it came to; `reads` is whether the one who reads it
    /// takes this for what was meant. An error leaves the file as it was.
    /// `change` is asked again where another program saved the file meanwhile.
    pub fn change<T>(&self, reads: impl Fn(&[u8]) -> bool, change: impl FnMut(Option<&[u8]>) -> Result<(New, T), String>) -> Result<T, String> {
        self.change_as(reads, change)
    }

    /// The same, where an error is no sentence of its own.
    pub fn change_as<T, E: From<Trouble>>(&self, reads: impl Fn(&[u8]) -> bool, mut change: impl FnMut(Option<&[u8]>) -> Result<(New, T), E>) -> Result<T, E> {
        let path = self.itself()?;
        let turn = self.take_turn(&path)?;
        for _ in 0..TRIES {
            let held = self.read_at(&path)?;
            let (new, came) = change(held.as_deref())?;
            let new = match new {
                New::Same => return Ok(came),
                New::Bytes(bytes) => Some(bytes),
                New::Gone => None,
            };
            // One that an earlier version wrote as it is now may not be on the
            // disk itself: it is written once more.
            if new == held && (!self.twice || new.is_none() || has_both(&path)) {
                return Ok(came);
            }
            if let Some(bytes) = &new {
                if bytes.len() as u64 > self.most {
                    return Err(Trouble::new(&self.path, Why::Large).into());
                }
                if !reads(bytes) {
                    eprintln!("moonship: a change of {} was not written, as it would not have been read again", self.path.display());
                    return Err(Trouble::new(&self.path, Why::Wrong).into());
                }
            }
            if self.put(&path, held.as_deref(), new.as_deref(), turn.alone)? {
                return Ok(came);
            }
        }
        Err(Trouble::new(&self.path, Why::Busy).into())
    }

    /// Puts `line` behind what it holds, without reading that or waiting for the
    /// disk: for a history, each line of which says something by itself. What was
    /// cut short before, as on a full disk, costs this one nothing, and where
    /// this one does not fit nothing of it stays.
    pub fn add_line(&self, line: &str) -> Result<(), String> {
        let path = self.itself()?;
        let _turn = self.take_turn(&path)?;
        let failed = |e: io::Error| String::from(Trouble::new(&self.path, Why::Unwritten(words(&e))));
        made_folder_of(&path).map_err(failed)?;
        let mut file = File::options().read(true).append(true).create(true).mode(0o600).open(&path).map_err(failed)?;
        let (before, mut last) = (file.metadata().map_err(failed)?.len(), *b"\n");
        if before > 0 {
            file.read_exact_at(&mut last, before - 1).map_err(failed)?;
        }
        let cut = if last == *b"\n" { "" } else { "\n" };
        fall::step("add to", &path).and_then(|()| file.write_all(format!("{cut}{line}\n").as_bytes())).map_err(|e| {
            let _ = file.set_len(before);
            failed(e)
        })
    }

    /// Whether another one is at it now: for the Core, which waits for nobody
    /// where it can leave a thing.
    pub fn is_busy(&self) -> bool {
        let turn = self.itself().map(|path| turn_of(&path, restore::path().as_deref().and_then(Path::parent)));
        turn.is_ok_and(|turn| File::open(turn).is_ok_and(|file| !crate::sys::try_lock(&file).unwrap_or(true)))
    }

    /// Gives what it holds another name beside its own, which is told: for what
    /// reads as nothing, before it is begun anew. One is enough: a disk that
    /// refuses what was to come next is asked again, some of it more than once
    /// a second, and each time for this first.
    pub fn aside(&self) -> Result<PathBuf, Trouble> {
        let path = self.itself()?;
        let mut tries = 1..TRIES;
        loop {
            if let Some(has) = has_aside(&path) {
                return Ok(has);
            }
            let free = free_aside(&path);
            match fall::step("put aside", &path).and_then(|()| restore::name_too(&path, &free)) {
                // Another one took that name meanwhile, for this very file mostly.
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists && tries.next().is_some() => {}
                named => return named.map(|()| free).map_err(|e| Trouble::new(&self.path, Why::Unwritten(words(&e)))),
            }
        }
    }

    /// The file itself: where a link leads, also one over another. A person
    /// keeps such files in a folder of their own, and a link that is written
    /// over is one they have no more.
    pub(crate) fn itself(&self) -> Result<PathBuf, Trouble> {
        match self.path.canonicalize() {
            Ok(path) => return Ok(path),
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(Trouble::new(&self.path, Why::Unread(words(&e)))),
            Err(_) => {}
        }
        absent(&self.path).map_err(|why| Trouble::new(&self.path, why))?;
        let (folder, name) = (self.path.parent(), self.path.file_name());
        let folder = folder.and_then(|folder| folder.canonicalize().ok());
        Ok(folder.zip(name).map_or_else(|| self.path.clone(), |(folder, name)| folder.join(name)))
    }

    fn read_at(&self, path: &Path) -> Result<Option<Vec<u8>>, Trouble> {
        let trouble = |why| Err(Trouble::new(&self.path, why));
        let file = match crate::sys::open_regular(path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return trouble(Why::Unread(whose::why(path, &e))),
        };
        let mut bytes = Vec::new();
        match file.take(self.most + 1).read_to_end(&mut bytes) {
            Ok(_) if bytes.len() as u64 > self.most => trouble(Why::Large),
            Ok(_) => Ok(Some(bytes)),
            Err(e) => trouble(Why::Unread(words(&e))),
        }
    }

    /// Waits until nobody else changes the file `path`. It is this one's while
    /// what is returned is there.
    fn take_turn(&self, path: &Path) -> Result<Turn, Trouble> {
        let trouble = |why| Trouble::new(&self.path, why);
        let failed = |e: io::Error| trouble(Why::Unwritten(words(&e)));
        // A test that has no state folder of its own (`crate::alone`) leaves
        // that of the person who runs it alone: the folder is its lock.
        let file = if cfg!(test) && std::env::var_os("MOONSHIP_RESTORE").is_none() {
            path.ancestors().skip(1).find_map(|folder| File::open(folder).ok()).ok_or_else(|| trouble(Why::Away))?
        } else {
            let turn = turn_of(path, restore::path().as_deref().and_then(Path::parent));
            made_folder_of(&turn).map_err(failed)?;
            File::options().read(true).write(true).create(true).truncate(false).mode(0o600).open(&turn).map_err(failed)?
        };
        let until = Instant::now() + TURN;
        loop {
            match crate::sys::try_lock(&file) {
                Ok(false) if Instant::now() >= until => return Err(trouble(Why::Busy)),
                Ok(false) => std::thread::sleep(Duration::from_millis(5)),
                // A drive of a network may know no locks at all: everybody has the
                // turn there, and whether another one changed the file meanwhile is
                // looked at before the new one gets its name.
                locked => return Ok(Turn { _held: file, alone: locked.is_ok() }),
            }
        }
    }

    /// Puts `new` in the place of `held`, which the file holds: on the disk
    /// before it has the name. False where the file is another one by now.
    fn put(&self, path: &Path, held: Option<&[u8]>, new: Option<&[u8]>, alone: bool) -> Result<bool, Trouble> {
        let trouble = |why| Trouble::new(&self.path, why);
        let failed = |e: io::Error| trouble(Why::Unwritten(words(&e)));
        // A new name in its folder needs no leave of the file: it is asked for.
        if held.is_some() && !crate::sys::writable(path) {
            return Err(trouble(Why::Shut));
        }
        let Some(new) = new else {
            if self.read_at(path)?.as_deref() != held {
                return Ok(false);
            }
            for gone in [beside(path, restore::FLUSHED), path.to_owned()] {
                match fall::step("remove", &gone).and_then(|()| std::fs::remove_file(&gone)) {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(failed(e)),
                    _ => {}
                }
            }
            self.flush_folder(path);
            return Ok(true);
        };
        let mode = path.metadata().ok().map(|meta| meta.permissions().mode() & 0o777).or((!self.theirs).then_some(0o600));
        let partial = partial_of(path, alone);
        let made = self.write(&partial, new, mode, path).map_err(failed);
        let placed = made.and_then(|()| {
            if self.read_at(path)?.as_deref() != held {
                return Ok(false);
            }
            restore::rename(&partial, path).map(|()| true).map_err(failed)
        });
        if placed != Ok(true) {
            // On a full disk it would only take more of it.
            let _ = std::fs::remove_file(&partial);
            return placed;
        }
        // It has its name for everybody, and can no more be said to be
        // unwritten.
        self.flush_folder(path);
        if self.twice {
            let _ = restore::named_twice(path);
        }
        Ok(true)
    }

    /// `mode` is none for one that the system says it for.
    fn write(&self, partial: &Path, bytes: &[u8], mode: Option<u32>, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            std::fs::DirBuilder::new().recursive(true).mode(if self.theirs { 0o777 } else { 0o700 }).create(folder)?;
        }
        // What one that ended in the middle left: where others can have the turn
        // as well, none of them writes under this name.
        let _ = std::fs::remove_file(partial);
        fall::step("begin", partial)?;
        let mut file = File::options().write(true).create_new(true).mode(mode.unwrap_or(0o666)).open(partial)?;
        // Whatever is taken off a new file by itself: it is as the one before.
        if let Some(mode) = mode {
            file.set_permissions(std::fs::Permissions::from_mode(mode))?;
        }
        fall::step("write", partial)?;
        file.write_all(bytes)?;
        if self.quick { Ok(()) } else { restore::flush_file(partial) }
    }

    fn flush_folder(&self, path: &Path) {
        if !self.quick {
            let _ = restore::flush_folder(path);
        }
    }
}

/// The folder of `path` is there from then on, for the person alone.
fn made_folder_of(path: &Path) -> io::Result<()> {
    path.parent().map_or(Ok(()), |folder| std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder))
}

/// The turn of one that changes a file, for as long as this is there.
struct Turn {
    _held: File,
    /// Whether nobody else has it too.
    alone: bool,
}

/// What is written before it gets the name of `path`: beside it, out of sight
/// where that is among a person's own files. Of who is not `alone` at it that is
/// a name of its own: under the same one each would put in the place of `path`
/// what the other only writes yet, and say that its own is there.
fn partial_of(path: &Path, alone: bool) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let mut own = [0; 8];
    if alone || crate::sys::random(&mut own).is_err() {
        return path.with_file_name(format!(".{name}.partial"));
    }
    path.with_file_name(format!(".{name}.{:016x}.partial", u64::from_le_bytes(own)))
}

/// What is locked while the file `path` is changed: beside it in `state`, the
/// folder where Moonship keeps its own, and in there too for a file that stands
/// among a person's own, as their settings do, where nobody wants to find it.
fn turn_of(path: &Path, state: Option<&Path>) -> PathBuf {
    let own = state.map(|state| state.canonicalize().unwrap_or_else(|_| state.to_owned()));
    match own {
        Some(state) if !path.starts_with(&state) => {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let mark = path.as_os_str().as_encoded_bytes().iter().fold(0xcbf2_9ce4_8422_2325_u64, |mark, byte| (mark ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3));
            state.join("turns").join(format!("{name}-{mark:016x}.lock"))
        }
        _ => beside(path, ".lock"),
    }
}

/// The files of the program below `folder` that write one in a way of their
/// own, by the words by which that is done. What is there for tests alone is not
/// among them, nor a file that is only locked.
#[cfg(test)]
pub(crate) fn writers(folder: &Path) -> Vec<String> {
    const WAYS: [&str; 8] = ["restore::write(", "fs::write(", "fs::rename(", "fs::copy(", "File::create(", ".create(true)", ".create_new(true)", ".set_len("];
    let (mut folders, mut found, mut tests) = (vec![folder.to_owned()], Vec::new(), Vec::new());
    while let Some(next) = folders.pop() {
        for path in std::fs::read_dir(next).unwrap().map(|entry| entry.unwrap().path()) {
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            if path.extension().is_none_or(|ending| ending != "rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            let mut own = vec![true; lines.len()];
            let of_it = if path.ends_with("mod.rs") || path.ends_with("main.rs") { path.parent().unwrap().to_owned() } else { path.with_extension("") };
            for at in (0..lines.len()).filter(|at| lines[*at] == "#[test]" || lines[*at].starts_with("#[cfg(") && lines[*at].contains("test")) {
                let next = lines[at + 1..].iter().find(|line| !line.starts_with("#[") && !line.starts_with("//")).copied().unwrap_or_default();
                let module = next.split_once("mod ").map(|(_, module)| module);
                // In a file of its own, or in this one up to where it ends.
                tests.extend(module.and_then(|module| module.strip_suffix(';').or(module.strip_suffix(" {"))).map(|module| of_it.join(module)));
                if lines[at] == "#[test]" || module.is_some_and(|module| module.ends_with('{')) {
                    let ends = lines[at..].iter().position(|line| *line == "}").map_or(lines.len(), |lines| at + lines);
                    own[at..ends].fill(false);
                }
            }
            let writes = |line: &str| WAYS.iter().any(|way| line.contains(way)) && !line.contains(".truncate(false)") && !line.trim_start().starts_with("//");
            if lines.iter().zip(&own).any(|(line, own)| *own && writes(line)) {
                found.push(path);
            }
        }
    }
    found.retain(|path| !tests.iter().any(|of| path.with_extension("").starts_with(of)));
    let mut names: Vec<String> = found.iter().map(|path| path.strip_prefix(folder).unwrap().to_str().unwrap().to_owned()).collect();
    names.sort_unstable();
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Whoever writes a file in a way of their own does it for a reason that
    /// stands here, and was looked at for what the next start finds where the
    /// power goes in the middle of it, or the disk is full. What a window keeps
    /// has such a list beside it (`app::kept`).
    #[test]
    fn whatever_writes_a_file_without_the_store_has_a_reason() {
        const WHY: &[(&str, &[&str])] = &[
            ("it is a way that others go", &["projects/tools.rs", "restore.rs", "road/mod.rs", "runtime.rs", "store.rs", "store/whose.rs"]),
            (
                "it is on the disk before it has its name, or before it is told as written",
                &["chat/export.rs", "chat/holds.rs", "chat/journal.rs", "chat/talk.rs", "chat/talk/plan_file.rs", "chat/unsent.rs", "hear/mod.rs", "mcp_list/apps.rs", "projects/actions.rs", "tasks/store.rs", "uploads.rs"],
            ),
            ("it is flushed a moment later, on a thread of its own, with the layout", &["core/list.rs"]),
            ("the files of a version stand beside those of the one before until it has come up, and are looked through before that", &["update.rs", "update/alone.rs", "update/back.rs", "update/delta.rs", "update/linux.rs"]),
            ("which file is whose is told by its name alone: it has another one, or the one before is there as well", &["projects/begin/place.rs", "projects/catalog/mend.rs", "review/files/manage.rs", "review/workspaces/removal.rs"]),
            (
                "it is in the runtime folder, which begins anew with the computer",
                &[
                    "again.rs",
                    "bridge/incoming.rs",
                    "bridge/through.rs",
                    "chat/host.rs",
                    "chat/secrets.rs",
                    "core.rs",
                    "devices/android/emulator.rs",
                    "devices/keep.rs",
                    "handoff.rs",
                    "launch.rs",
                    "launchd.rs",
                    "network/asks.rs",
                    "network/connection.rs",
                    "network/revision.rs",
                    "review/ship/chosen.rs",
                    "review/ship/refusal.rs",
                    "review/workspaces/include.rs",
                ],
            ),
            ("who this computer is, which is flushed, and how a link is at this moment", &["bridge/worker.rs"]),
            (
                "where it is gone or does not read it is asked for again, or made again",
                &[
                    "alerts.rs",
                    "bridge/known.rs",
                    "bridge/place.rs",
                    "chat/pictures.rs",
                    "claude/mods.rs",
                    "download.rs",
                    "projects/progress.rs",
                    "projects/pull_facts.rs",
                    "projects/shipping/merged.rs",
                    "sys/linux.rs",
                    "update/shared.rs",
                    "usage.rs",
                    "usage/alerts.rs",
                    "usage/ends.rs",
                    "versions.rs",
                ],
            ),
            (
                "it is a copy, and what it is of stays where it is",
                &[
                    "chat/carry/across.rs",
                    "chat/carry/claude.rs",
                    "chat/carry/parcel.rs",
                    "chat/checkpoint.rs",
                    "chat/drive/claude/cut.rs",
                    "chat/drive/pi/copy.rs",
                    "chat/visuals.rs",
                    "cookies/storage.rs",
                    "projects/across/comes.rs",
                    "projects/catalog.rs",
                    "projects/loose.rs",
                ],
            ),
            (
                "without it less is known, and the same is done",
                &[
                    "before.rs",
                    "chat/drive/codex/own.rs",
                    "chat/kept.rs",
                    "conversations/moved.rs",
                    "core/signing.rs",
                    "core/sleeper.rs",
                    "lives.rs",
                    "projects/catalog/temps.rs",
                    "projects/cloning.rs",
                    "projects/deletion.rs",
                    "tasks/run.rs",
                ],
            ),
            ("it is added to a list that a repository keeps of its own", &["projects/bring.rs", "review/ship/paused.rs"]),
            ("a person said where it goes, or an agent did", &["browser.rs", "chat/mod.rs", "devices/act.rs", "devices/command.rs", "devices/mp4.rs"]),
            ("another program reads it in the next moment, or it is begun from nothing for one", &["chat/holds/types.rs", "devices/android/create.rs", "devices/android/token.rs", "hearing/mod.rs"]),
            ("it is a log, or a report", &["chat/drive/process.rs", "cli.rs", "crash.rs", "devices/mod.rs", "devices/tool.rs", "fall.rs", "road/helper.rs", "scope.rs"]),
            ("it is written by what stands in for another program in a test", &["network/joining.rs"]),
            ("it is only locked", &["network/direct.rs"]),
        ];
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let found: Vec<String> = writers(&src).into_iter().filter(|name| !name.starts_with("app/")).collect();
        let listed: Vec<&str> = WHY.iter().flat_map(|(_, files)| files.iter().copied()).collect();
        let unlisted: Vec<&String> = found.iter().filter(|name| !listed.contains(&name.as_str())).collect();
        assert!(unlisted.is_empty(), "these write files in a way of their own, and nobody says why: {unlisted:#?}");
        let gone: Vec<&&str> = listed.iter().filter(|name| !found.iter().any(|found| found == **name)).collect();
        assert!(gone.is_empty(), "these do not any more: {gone:?}");
    }

    fn lab(name: &str) -> PathBuf {
        let lab = std::env::temp_dir().join(format!("moonship-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&lab);
        std::fs::create_dir_all(&lab).unwrap();
        lab.canonicalize().unwrap()
    }

    fn mode(path: &Path, mode: u32) {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    /// Adds a line, as most changes do.
    fn add(store: &Store, line: &str) -> Result<(), String> {
        store.change(
            |_| true,
            |held| {
                let mut all = held.unwrap_or_default().to_vec();
                all.extend_from_slice(line.as_bytes());
                all.push(b'\n');
                Ok((New::Bytes(all), ()))
            },
        )
    }

    fn holds(store: &Store) -> String {
        store.read().unwrap().map_or_else(|| "none".into(), |bytes| String::from_utf8(bytes).unwrap())
    }

    /// Only the file, and what is locked for it.
    fn left(lab: &Path) -> Vec<String> {
        let mut left: Vec<String> = std::fs::read_dir(lab).unwrap().flatten().map(|file| file.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        left
    }

    /// As NFS is without its lock service: a home there kept what was changed
    /// before anything was locked.
    #[cfg(target_os = "linux")]
    #[test]
    fn what_is_changed_on_a_drive_without_locks_is_kept() {
        let lab = lab("no-locks");
        let changed = std::thread::spawn(move || {
            crate::sys::has_no_locks();
            let refused = crate::sys::try_lock(&File::open(&lab).unwrap()).unwrap_err();
            let store = Store::new(lab.join("notes"));
            let told = (refused.raw_os_error(), add(&store, "one"), add(&store, "two"), store.add_line("three"), std::fs::read_to_string(store.path()).unwrap_or_default());
            std::fs::remove_dir_all(lab).unwrap();
            told
        });
        assert_eq!(changed.join().unwrap(), (Some(37), Ok(()), Ok(()), Ok(()), "one\ntwo\nthree\n".to_owned()));
    }

    /// Nobody waits for another there, and two computers can have one home: what
    /// the other writes at the same time is neither taken away nor put in place.
    #[cfg(target_os = "linux")]
    #[test]
    fn what_another_still_writes_on_a_drive_without_locks_is_left_to_it() {
        let lab = lab("no-locks-two");
        let changed = std::thread::spawn(move || {
            crate::sys::has_no_locks();
            let store = Store::new(lab.join("notes"));
            let other = super::partial_of(store.path(), true);
            std::fs::write(&other, "hal").unwrap();
            let told = (add(&store, "one"), holds(&store), std::fs::read_to_string(&other).ok(), left(&lab).len());
            std::fs::remove_dir_all(lab).unwrap();
            told
        });
        assert_eq!(changed.join().unwrap(), (Ok(()), "one\n".into(), Some("hal".into()), 2));
    }

    /// Both find one that does not read and put it aside under the same name: the
    /// second one copied it into itself, and nothing of it was left.
    #[cfg(target_os = "linux")]
    #[test]
    fn what_two_put_aside_at_once_on_a_drive_without_locks_stays() {
        let lab = lab("no-locks-aside");
        let store = Store::new(lab.join("notes"));
        let begin_anew = |start: &std::sync::Barrier| {
            crate::sys::has_no_locks();
            start.wait();
            store.change(|_| true, |held| {
                let damaged = held == Some(b"damaged");
                if damaged {
                    store.aside()?;
                }
                Ok((New::Bytes([held.filter(|_| !damaged).unwrap_or_default(), b"new\n"].concat()), ()))
            })
        };
        for _ in 0..100 {
            std::fs::write(store.path(), "damaged").unwrap();
            let start = std::sync::Barrier::new(2);
            let told = std::thread::scope(|scope| [(); 2].map(|()| scope.spawn(|| begin_anew(&start))).map(|one| one.join().unwrap()));
            assert_eq!((told, std::fs::read_to_string(lab.join("notes.aside-1")).unwrap()), ([Ok(()), Ok(())], "damaged".into()));
            std::fs::read_dir(&lab).unwrap().for_each(|entry| std::fs::remove_file(entry.unwrap().path()).unwrap());
        }
        std::fs::remove_dir_all(lab).unwrap();
    }

    #[test]
    fn a_change_is_made_of_what_is_there_and_leaves_nothing_beside_it() {
        let lab = lab("change");
        let store = Store::new(lab.join("new/folder/notes"));
        assert_eq!(store.read(), Ok(None));
        add(&store, "one").unwrap();
        add(&store, "two").unwrap();
        assert_eq!(holds(&store), "one\ntwo\n");
        assert_eq!(store.path().metadata().unwrap().permissions().mode() & 0o777, 0o600);
        // It keeps the leave that others have of it.
        mode(store.path(), 0o644);
        add(&store, "three").unwrap();
        assert_eq!(store.path().metadata().unwrap().permissions().mode() & 0o777, 0o644);
        assert_eq!(left(store.path().parent().unwrap()).iter().filter(|name| !name.ends_with(".lock")).collect::<Vec<_>>(), ["notes"]);
        // What is the same writes nothing, and what is said of it is heard.
        let (before, came) = (store.path().metadata().unwrap().modified().unwrap(), store.change(|_| false, |held| Ok((New::Bytes(held.unwrap().to_vec()), 7))));
        assert_eq!((came, store.path().metadata().unwrap().modified().unwrap()), (Ok(7), before));
        assert_eq!(store.change(|_| true, |_| Ok((New::Gone, ()))), Ok(()));
        assert_eq!(store.read(), Ok(None));
        assert_eq!(store.change(|_| true, |_| Ok((New::Gone, ()))), Ok(()));
        std::fs::remove_dir_all(lab).unwrap();
    }

    /// It only waits for no disk.
    #[test]
    fn what_changes_with_every_key_is_whole_all_the_same() {
        let lab = lab("quick");
        let store = Store::new(lab.join("notes")).quick();
        add(&store, "one").unwrap();
        add(&store, "two").unwrap();
        assert_eq!((holds(&store), left(&lab).iter().filter(|name| !name.ends_with(".lock")).count()), ("one\ntwo\n".into(), 1));
        assert_eq!(store.change(|_| true, |_| Ok((New::Gone, ()))), Ok(()));
        assert_eq!(store.read(), Ok(None));
        std::fs::remove_dir_all(lab).unwrap();
    }

    /// None of these is no file: what is in it is not written over.
    #[test]
    fn what_cannot_be_read_is_not_taken_for_none() {
        let lab = lab("unread");
        let store = Store::new(lab.join("notes")).at_most(64);
        add(&store, "one").unwrap();
        mode(store.path(), 0o000);
        assert!(add(&store, "two").unwrap_err().contains("Cannot read") && store.read().unwrap_err().reason() == "Permission denied");
        mode(store.path(), 0o600);
        assert_eq!(holds(&store), "one\n");
        // Larger than it can be, and about to be.
        let said = add(&store, &"x".repeat(64)).unwrap_err();
        assert!(said.contains("too large to be read again") && holds(&store) == "one\n", "{said}");
        std::fs::write(store.path(), "x".repeat(65)).unwrap();
        assert!(add(&store, "two").is_err() && store.path().metadata().unwrap().len() == 65);
        assert_eq!(store.read().unwrap_err().reason(), "it is too large");
        // A folder in its place, and a pipe, which nobody waits on.
        std::fs::remove_file(store.path()).unwrap();
        std::fs::create_dir(store.path()).unwrap();
        assert!(add(&store, "two").unwrap_err().contains("Cannot read"));
        std::fs::remove_dir(store.path()).unwrap();
        assert!(std::process::Command::new("mkfifo").arg(store.path()).status().unwrap().success());
        assert!(add(&store, "two").unwrap_err().contains("Cannot read"));
        std::fs::remove_dir_all(lab).unwrap();
    }

    #[test]
    fn a_file_that_can_only_be_read_stays_as_it_is() {
        let lab = lab("shut");
        let store = Store::new(lab.join("notes"));
        add(&store, "one").unwrap();
        mode(store.path(), 0o400);
        assert!(add(&store, "two").unwrap_err().contains("can only be read"));
        assert!(store.change(|_| true, |_| Ok((New::Gone, ()))).unwrap_err().contains("can only be read"));
        assert_eq!(holds(&store), "one\n");
        // Nor is anything left where the folder takes none.
        mode(store.path(), 0o600);
        mode(&lab, 0o500);
        assert!(add(&store, "two").unwrap_err().contains("Cannot write"));
        mode(&lab, 0o700);
        assert_eq!((holds(&store), left(&lab).iter().filter(|name| !name.ends_with(".lock")).count()), ("one\n".into(), 1));
        std::fs::remove_dir_all(lab).unwrap();
    }

    /// As a person has them who keeps their settings in a folder of their own.
    #[test]
    fn a_link_stays_one_and_what_it_leads_to_is_changed() {
        let lab = lab("link");
        let (own, link, over) = (lab.join("own"), lab.join("notes"), lab.join("over"));
        std::fs::create_dir(&own).unwrap();
        std::os::unix::fs::symlink("own/mine", &link).unwrap();
        std::os::unix::fs::symlink("notes", &over).unwrap();
        let store = Store::new(&over);
        // The disk it is on is away: that is not no file.
        assert!(add(&store, "one").unwrap_err().contains("leads to a file that is not there now"));
        std::fs::write(own.join("mine"), "zero\n").unwrap();
        add(&store, "one").unwrap();
        assert!(link.is_symlink() && over.is_symlink() && std::fs::read_to_string(own.join("mine")).unwrap() == "zero\none\n");
        // The same where the folder is the link, with the file away and back.
        std::os::unix::fs::symlink("own", lab.join("folder")).unwrap();
        let store = Store::new(lab.join("folder/more"));
        assert_eq!(store.read(), Ok(None));
        std::fs::rename(&own, lab.join("away")).unwrap();
        assert!(store.read().is_err() && add(&store, "one").is_err());
        std::fs::rename(lab.join("away"), &own).unwrap();
        add(&store, "one").unwrap();
        assert_eq!(std::fs::read_to_string(own.join("more")).unwrap(), "one\n");
        std::fs::remove_dir_all(lab).unwrap();
    }

    /// An editor takes no turn.
    #[test]
    fn what_another_program_saves_meanwhile_is_not_written_over() {
        let lab = lab("editor");
        let store = Store::new(lab.join("notes"));
        for first in [false, true] {
            if first {
                add(&store, "one").unwrap();
            }
            let asked = Cell::new(0);
            store
                .change(
                    |_| true,
                    |held| {
                        asked.set(asked.get() + 1);
                        let mut all = held.unwrap_or_default().to_vec();
                        if asked.get() == 1 {
                            std::fs::write(store.path(), "theirs\n").unwrap();
                        }
                        all.extend_from_slice(b"mine\n");
                        Ok((New::Bytes(all), ()))
                    },
                )
                .unwrap();
            assert_eq!((holds(&store), asked.get()), ("theirs\nmine\n".into(), 2), "{first}");
            std::fs::remove_file(store.path()).unwrap();
        }
        // One that never stops has its way, and is said.
        let n = Cell::new(0);
        let said = store.change(
            |_| true,
            |_| {
                n.set(n.get() + 1);
                std::fs::write(store.path(), format!("{}\n", n.get())).unwrap();
                Ok((New::Bytes(b"mine\n".to_vec()), ()))
            },
        );
        assert!(said.unwrap_err().contains("Another program is changing") && holds(&store) == format!("{TRIES}\n"));
        std::fs::remove_dir_all(lab).unwrap();
    }

    /// As many as there are windows, phones and commands.
    #[test]
    fn of_many_that_change_it_at_once_each_change_is_there() {
        let lab = lab("many");
        let store = Store::new(lab.join("notes")).twice();
        std::thread::scope(|scope| {
            for thread in 0..8 {
                let store = &store;
                // On a slow disk one waits longer than it has time for, and is
                // told so: whoever it is tries again.
                let one = move |n| while let Err(said) = add(store, &format!("{thread}-{n}")) {
                    assert!(said.contains("Another program is changing"), "{said}");
                };
                scope.spawn(move || (0..10).for_each(one));
            }
        });
        let held = holds(&store);
        assert_eq!(held.lines().collect::<std::collections::BTreeSet<_>>().len(), 80);
        assert_eq!(std::fs::read(beside(store.path(), restore::FLUSHED)).unwrap(), held.as_bytes());
        std::fs::remove_dir_all(lab).unwrap();
    }

    /// An earlier version wrote the same, and waited for no disk.
    #[test]
    fn what_stands_there_already_gets_its_second_name_once() {
        let lab = lab("both");
        let store = Store::new(lab.join("notes")).twice();
        std::fs::write(store.path(), "one\n").unwrap();
        let this = || store.path().metadata().unwrap().ino();
        let mut were = vec![this()];
        for _ in 0..2 {
            store.change(|_| true, |_| Ok::<_, String>((New::Bytes(b"one\n".to_vec()), ()))).unwrap();
            assert!(has_both(store.path()) && holds(&store) == "one\n");
            were.push(this());
        }
        assert!(were[0] != were[1] && were[1] == were[2], "{were:?}");
        std::fs::remove_dir_all(lab).unwrap();
    }

    #[test]
    fn a_line_that_was_cut_short_costs_the_next_one_nothing() {
        let lab = lab("lines");
        let store = Store::new(lab.join("new/history"));
        store.add_line("one").unwrap();
        store.add_line("two").unwrap();
        assert_eq!(holds(&store), "one\ntwo\n");
        std::fs::write(store.path(), "one\ntw").unwrap();
        store.add_line("three").unwrap();
        assert_eq!(holds(&store), "one\ntw\nthree\n");
        mode(store.path(), 0o400);
        assert!(store.add_line("four").unwrap_err().contains("Cannot write"));
        // As many at once as there are processes, with one that writes all of
        // it anew between them.
        mode(store.path(), 0o600);
        std::thread::scope(|scope| {
            for thread in 0..6 {
                let store = &store;
                scope.spawn(move || (0..20).for_each(|n| store.add_line(&format!("{thread}-{n}")).unwrap()));
            }
            (0..10).for_each(|_| store.change(|_| true, |held| Ok((New::Bytes([held.unwrap(), b"and\n"].concat()), ()))).unwrap());
        });
        assert_eq!(holds(&store).lines().filter(|line| line.contains('-')).count(), 120);
        std::fs::remove_dir_all(lab).unwrap();
    }

    #[test]
    fn what_would_not_be_read_again_is_not_written() {
        let lab = lab("again");
        let store = Store::new(lab.join("notes"));
        add(&store, "one").unwrap();
        let said = store.change(|bytes| bytes != b"two\n", |_| Ok((New::Bytes(b"two\n".to_vec()), ())));
        assert!(said.unwrap_err().contains("Please report it") && holds(&store) == "one\n");
        // Nor is anything where the one who changes it thinks better of it.
        assert_eq!(store.change(|_| true, |_| Err::<(New, ()), _>("No.".into())), Err("No.".into()));
        assert_eq!(holds(&store), "one\n");
        let aside = store.aside().unwrap();
        assert_eq!((aside.clone(), std::fs::read(&aside).unwrap()), (lab.join("notes.aside-1"), b"one\n".to_vec()));
        // It has that one from then on, also where that is a copy.
        assert_eq!(store.aside().unwrap(), aside);
        std::fs::remove_file(&aside).unwrap();
        std::fs::copy(store.path(), &aside).unwrap();
        assert_eq!(store.aside().unwrap(), aside);
        add(&store, "two").unwrap();
        assert_eq!(store.aside().unwrap(), lab.join("notes.aside-2"));
        assert_eq!(std::fs::read(&aside).unwrap(), b"one\n");
        std::fs::remove_dir_all(lab).unwrap();
    }

    #[test]
    fn a_new_file_among_a_persons_own_is_as_any_program_makes_one() {
        let lab = lab("theirs");
        let is = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
        std::fs::create_dir(lab.join("as")).unwrap();
        std::fs::write(lab.join("as/any"), "").unwrap();
        let theirs = Store::new(lab.join("new/one")).theirs();
        add(&theirs, "one").unwrap();
        assert_eq!((is(theirs.path()), is(&lab.join("new"))), (is(&lab.join("as/any")), is(&lab.join("as"))));
        // One that is there stays as it is, here as well.
        mode(theirs.path(), 0o640);
        add(&theirs, "two").unwrap();
        assert_eq!((is(theirs.path()), holds(&theirs)), (0o640, "one\ntwo\n".into()));
        let own = Store::new(lab.join("own/one"));
        add(&own, "one").unwrap();
        assert_eq!((is(own.path()), is(&lab.join("own"))), (0o600, 0o700));
        std::fs::remove_dir_all(lab).unwrap();
    }

    #[test]
    fn what_is_locked_stands_in_moonships_own_folder() {
        let state = Path::new("/home/ada/.local/state/moonship");
        assert_eq!(turn_of(&state.join("browser-profiles"), Some(state)), state.join("browser-profiles.lock"));
        assert_eq!(turn_of(&state.join("link/settings.json"), Some(state)), state.join("link/settings.json.lock"));
        let settings = turn_of(Path::new("/home/ada/dotfiles/settings"), Some(state));
        assert!(settings.starts_with(state.join("turns")) && settings != turn_of(Path::new("/home/ada/.config/moonship/settings"), Some(state)), "{settings:?}");
        assert_eq!(turn_of(Path::new("/tmp/notes"), None), Path::new("/tmp/notes.lock"));
    }
}

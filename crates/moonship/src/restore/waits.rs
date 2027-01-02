//! The sessions of before whose Terminals are not back yet.
//!
//! A Keeper has its Terminals in one file, and beside it stands what names one
//! of them by its number: what a person put away, the notifications, what went
//! to a project. The next Keeper has files by the same names. So before it
//! writes the first of them, what is there of another is put where it waits, in
//! a folder of its own and whole. It stays there until each of its Terminals is
//! back and the file that says so is on the disk: whatever ends in between, or
//! cannot be read for a while, costs nobody a tab, and brings none twice
//! (ADR-0093).
//!
//! Nothing of it is moved by a start alone. A Core that comes up and ends again
//! leaves all as it was.

use super::{FLUSHED, Found, Owner, Took, beside, flush_file, flush_folder, look, name_too, rename, set_aside};
use crate::fall;
use crate::store::free_aside;
use std::collections::BTreeSet;
use std::io::{self, Read as _};
use std::os::unix::fs::DirBuilderExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// The folder of those that wait, beside the file, and the file's name in the
/// folder of each.
const WAITS: &str = ".waits";
const RESTORE: &str = "restore";

/// What stands beside a Keeper's file and names its Terminals by their numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    List,
    Notifications,
    Turned,
}

impl Kept {
    const ALL: [Kept; 3] = [Kept::List, Kept::Notifications, Kept::Turned];

    fn name(self) -> &'static str {
        match self {
            Kept::List => "list",
            Kept::Notifications => "notifications",
            Kept::Turned => "turned",
        }
    }

    /// Where the Keeper that runs has it, whose file is at `path`.
    pub fn beside(self, path: &Path) -> PathBuf {
        match self {
            Kept::Turned => beside(path, ".turned"),
            Kept::List | Kept::Notifications => path.with_file_name(self.name()),
        }
    }
}

/// One session of before.
#[derive(Debug, Clone)]
pub struct Session {
    /// What it has that is not back yet.
    pub saved: super::Saved,
    /// Whether its Keeper lives, and its Terminals with it: they are where they
    /// are, and wait for nobody. Two live where the folder with the socket of
    /// one was taken away under it.
    pub lives: bool,
    /// Its own folder: none while it is where its Keeper left it.
    at: Option<PathBuf>,
    path: PathBuf,
}

impl Session {
    /// Whether it is where its Keeper left it.
    pub fn in_place(&self) -> bool {
        self.at.is_none()
    }

    /// Where that of it is. Of another Keeper where its first words say so.
    pub fn file(&self, kept: Kept) -> PathBuf {
        self.at.as_ref().map_or_else(|| kept.beside(&self.path), |folder| folder.join(kept.name()))
    }
}

/// All that waits.
#[derive(Debug, Clone, Default)]
pub struct Waits {
    /// The oldest first.
    pub sessions: Vec<Session>,
    /// What does not read now, each with why. Nothing is to be deleted for that
    /// no session names it while there is any.
    pub unread: Vec<String>,
    /// Those that tell nothing any more: nobody brings back what they had.
    pub damaged: Vec<PathBuf>,
    /// What the files say that was taken in, of those that are still there.
    pub took: Took,
}

/// What waited as a Core began.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Waited {
    these: BTreeSet<(Owner, u32)>,
    /// Those whose Keeper was seen to run here: once it has ended, all that it
    /// had by then waits.
    here: BTreeSet<Owner>,
}

impl Waits {
    /// Leaves of it what waited at `path` as a Core began, which `waited` says
    /// from its first look on. What comes to it later is open on another computer
    /// that has the same home, whose Keeper nobody here sees run: one that has
    /// ended opens nothing. Until all of it could be looked at once, as on a disk
    /// that is there a moment later, any of it may be of before.
    pub fn of_before(&mut self, path: &Path, waited: &mut Option<Waited>) {
        let first = waited.is_none();
        if first && !(self.unread.is_empty() && path.parent().is_some_and(Path::is_dir)) {
            return;
        }
        let waited = waited.get_or_insert_default();
        for session in &mut self.sessions {
            let (owner, ids) = (session.saved.owner, session.saved.layout.terminals());
            if session.lives {
                waited.here.insert(owner);
            } else if first {
                waited.these.extend(ids.into_iter().map(|id| (owner, id)));
            } else if !waited.here.contains(&owner) {
                ids.into_iter().filter(|id| !waited.these.contains(&(owner, *id))).for_each(|id| session.saved.layout.remove(id));
            }
        }
        self.sessions.retain(|session| !session.saved.layout.terminals().is_empty());
    }
}

/// What waits beside the file at `path`, for the Keeper `mine`, which took in
/// `took` by now.
pub fn waits(path: &Path, mine: Owner, took: &Took) -> Waits {
    let mut waits = Waits { took: took.clone(), ..Waits::default() };
    let mut found = Vec::new();
    let mut see = |at: Option<PathBuf>, file: &Path, says: Found| match says {
        Found::Nothing => {}
        Found::Unread(why) => waits.unread.push(format!("{}: {why}", crate::projects::tools::tilde(file))),
        Found::Damaged => waits.damaged.push(file.to_owned()),
        Found::Saved(saved) => found.push((at, *saved)),
    };
    // Of two of one Keeper the newer one is read first: that in its own place,
    // or that in the folder, where nothing but what was flushed last is left of
    // the other, as where the file there is gone or came to nothing with the
    // power.
    let mut own = Some(look(path));
    let whole = matches!(&own, Some(Found::Saved(saved)) if owner_at(path).is_ok_and(|owner| owner == saved.owner));
    if whole && let Some(own) = own.take() {
        see(None, path, own);
    }
    let folders = folders(path);
    for folder in folders.iter().flatten() {
        let file = folder.join(RESTORE);
        // While that does not read, any of them may be back.
        let says = noted(folder).map_or_else(Found::Unread, |back| {
            back.into_iter().for_each(|(owner, ids)| waits.took.entry(owner).or_default().extend(ids));
            look(&file)
        });
        see(Some(folder.clone()), &file, says);
    }
    if let Some(own) = own {
        see(None, path, own);
    }
    if let Err(e) = folders {
        waits.unread.push(format!("{}: {e}", crate::projects::tools::tilde(&beside(path, WAITS))));
    }
    for (_, saved) in &found {
        for (owner, ids) in &saved.took {
            waits.took.entry(*owner).or_default().extend(ids);
        }
    }
    // What does not read now may be of any of them, and is there yet.
    if waits.unread.is_empty() {
        waits.took.retain(|owner, _| found.iter().any(|(_, saved)| saved.owner == *owner));
    }
    let mut owners = BTreeSet::from([mine]);
    for (at, mut saved) in found {
        if !owners.insert(saved.owner) {
            continue;
        }
        for id in waits.took.get(&saved.owner).into_iter().flatten() {
            if saved.layout.contains(*id) {
                saved.layout.remove(*id);
            }
        }
        if !saved.layout.terminals().is_empty() {
            waits.sessions.push(Session { lives: lives(saved.owner), saved, at, path: path.to_owned() });
        }
    }
    waits.sessions.sort_by_key(|session| session.saved.owner.1);
    waits
}

/// The file in the folder of a session that says which of it is back, where some
/// of it waits on. The file of the Keeper that took them in says so too, but a
/// version of before that writes that one knows nothing of these folders: with
/// the next one after it all of the session would come back once more.
const BACK: &str = "back";

/// What that of `folder` says: nothing where there is none, or it is damaged. An
/// error is why it does not read now.
fn noted(folder: &Path) -> Result<Took, String> {
    let at = folder.join(BACK);
    match super::held(&at) {
        Err(e) if e.kind() != io::ErrorKind::InvalidData => Err(crate::store::whose::why(&at, &e)),
        bytes => Ok(bytes.ok().flatten().filter(|bytes| super::whole(bytes)).and_then(|bytes| {
            let mut r = crate::wire::Reader(&bytes[4..]);
            (r.u8()? == super::VERSION).then(|| super::read_took(&mut r))?
        }).unwrap_or_default()),
    }
}

/// Notes in `folder` that `ids` of `owner` are back.
fn note(folder: &Path, owner: Owner, ids: &BTreeSet<u32>) {
    let Ok(mut all) = noted(folder) else { return };
    let back = all.entry(owner).or_default();
    if ids.is_subset(back) {
        return;
    }
    back.extend(ids);
    let mut w = crate::wire::Writer::default();
    super::write_took(w.tag(super::VERSION), &all);
    let to = folder.join(BACK);
    if let Err(e) = super::write(&to, &w.finish()).and_then(|()| flush_file(&to)) {
        eprintln!("moonship: cannot note in {} what is back: {e}", folder.display());
    }
}

/// All that the files of those that wait say, and that of the one at `path`, as
/// they have it: none while one of them does not read or is not whole. Who would
/// let go of something for that no tab names it looks for it in here.
pub fn all_said(path: &Path) -> Option<Vec<u8>> {
    let waits = folders(path).ok()?.into_iter().map(|folder| folder.join(RESTORE));
    let mut all = Vec::new();
    for file in waits.chain([path.to_owned()]) {
        for file in [beside(&file, FLUSHED), file] {
            if let Some(bytes) = super::held(&file).ok()? {
                all.extend(Some(bytes).filter(|bytes| super::says_all(bytes))?);
            }
        }
    }
    Some(all)
}

/// Whether the Keeper `owner` runs: its number is another process's after a
/// while, which began at another time.
pub fn lives(owner: Owner) -> bool {
    crate::sys::process(owner.0 as crate::sys::Pid).is_some_and(|process| process.started == owner.1)
}

/// The folders of those that wait, as far as there are any.
fn folders(path: &Path) -> io::Result<Vec<PathBuf>> {
    let all = match std::fs::read_dir(beside(path, WAITS)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        all => all?,
    };
    let mut folders = all.map(|folder| folder.map(|folder| folder.path())).collect::<io::Result<Vec<_>>>()?;
    folders.retain(|folder| folder.is_dir());
    folders.sort();
    Ok(folders)
}

/// In this process one at a time puts something there or takes it away.
static TURN: Mutex<()> = Mutex::new(());

/// Writes the file `to` of the Keeper `mine`: its own at `path`, or one beside
/// it. What is there of another is put where it waits once this one is there
/// whole and lacks its name alone: on a full disk all stays where it is. And
/// whoever reads the file at `path` meanwhile finds that one's or this one's.
pub fn write(path: &Path, mine: Owner, to: &Path, bytes: &[u8]) -> io::Result<()> {
    super::put(to, bytes, |partial, to| if to == path { waits_too(path, mine).map(drop) } else { make_way(path, mine) }.and_then(|()| rename(partial, to)))
}

/// Sees to it that the Keeper `mine` may have its file at `path`, and what is
/// beside it: what is there of another is put where it waits, and so is what
/// does not read. Where that cannot be, nothing is to take its place.
pub fn make_way(path: &Path, mine: Owner) -> io::Result<()> {
    if waits_too(path, mine)? {
        fall::step("leave", path)?;
        std::fs::remove_file(path)?;
    }
    Ok(())
}

/// Whether the file at `path` was put where it waits and nothing took its place,
/// as where the Keeper that runs has a list and no tab. What was flushed last is
/// another's yet, and nobody says which of those that wait are to go.
pub fn nobodys(path: &Path) -> bool {
    beside(path, WAITS).is_dir() && !path.exists()
}

/// Puts what is another's than the Keeper `mine`'s where it waits, whole and on
/// the disk, and says whether its file is at `path` too: until something takes
/// its place.
fn waits_too(path: &Path, mine: Owner) -> io::Result<bool> {
    // Where the file itself is gone, what was flushed last can be another's yet.
    let there = match owner_at(path) {
        Ok(owner) if owner == mine => return Ok(false),
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        _ => true,
    };
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let waits = beside(path, WAITS);
    let to = match look(path) {
        Found::Nothing => return Ok(false),
        Found::Saved(saved) if saved.owner == mine => return Ok(false),
        Found::Saved(saved) => {
            // By when it began, so that they stand in that order.
            let to = waits.join(format!("{:020}-{}", saved.owner.1, saved.owner.0));
            // It waits there already: a power cut left nothing of the one after
            // it, and what was flushed last is still its own.
            let waits = to.join(RESTORE).exists() || to.join(format!("{RESTORE}{FLUSHED}")).exists();
            if waits && !owner_at(path).is_ok_and(|owner| owner == saved.owner) {
                return set_aside(path).map(|()| false);
            }
            to
        }
        Found::Unread(_) | Found::Damaged => (1u32..).map(|n| waits.join(format!("unread-{n}"))).find(|to| !to.exists()).unwrap_or_default(),
    };
    fall::step("begin", &to)?;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&to)?;
    // Whoever finds the file itself in there finds all of it.
    let files = Kept::ALL.iter().map(|kept| (kept.beside(path), kept.name())).chain([(path.to_owned(), RESTORE)]);
    for (from, name) in files.flat_map(|(from, name)| [(beside(&from, FLUSHED), format!("{name}{FLUSHED}")), (from, name.to_owned())]) {
        twice(&from, &to.join(name))?;
    }
    // One that nobody may open stands on the disk as it did.
    let shut = |e: &io::Error| matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied);
    flush_file(&to.join(RESTORE)).or_else(|e| if shut(&e) { Ok(()) } else { Err(e) })?;
    flush_folder(&to.join(RESTORE))?;
    flush_folder(&to)?;
    Ok(there)
}

/// Gives the file `from` the name `to` as well, if there is one: whoever changes
/// it puts another in its place.
fn twice(from: &Path, to: &Path) -> io::Result<()> {
    fall::step("put aside", from)?;
    let _ = std::fs::remove_file(to);
    match name_too(from, to) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        named => named,
    }
}

/// The Keeper that the file at `path` names in its first words.
fn owner_at(path: &Path) -> io::Result<Owner> {
    let mut head = [0; 17];
    crate::sys::open_regular(path)?.read_exact(&mut head)?;
    let mut r = crate::wire::Reader(&head[4..]);
    let (version, owner) = (r.u8(), r.u32().zip(r.u64()));
    owner.filter(|_| version == Some(super::VERSION)).ok_or_else(|| io::ErrorKind::InvalidData.into())
}

/// What is `damaged` waits for nobody: each of those is kept beside the file at
/// `path` from now on, and where is told.
pub fn give_up(path: &Path, damaged: &[PathBuf]) -> Vec<PathBuf> {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut kept = Vec::new();
    for file in damaged {
        let to = free_aside(path);
        if rename(file, &to).is_err() {
            continue;
        }
        kept.push(to);
        if file != path {
            let _ = file.parent().map(std::fs::remove_dir_all);
        }
    }
    let _ = std::fs::remove_dir(beside(path, WAITS));
    kept
}

/// Takes the sessions away that are back: each whose Terminals are all named in
/// what the file at `path` says it took in, as it is on the disk for sure. What
/// stands beside that is flushed before, as it has what was theirs. One that was
/// damaged in part is kept beside. Where no file is at `path`, as its Keeper has
/// no tab to keep, all of them stay: what was flushed last is then of one of them,
/// and has what was closed there since.
pub(super) fn clear(path: &Path) {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let folders = folders(path).unwrap_or_default();
    if folders.is_empty() {
        return;
    }
    let Found::Saved(own) = look(&beside(path, FLUSHED)) else { return };
    if !owner_at(path).is_ok_and(|owner| owner == own.owner) {
        return;
    }
    let sure = |kept: &Kept| match flush_file(&kept.beside(path)) {
        Err(e) => e.kind() == io::ErrorKind::NotFound,
        Ok(()) => true,
    };
    if !Kept::ALL.iter().all(sure) {
        return;
    }
    for folder in folders {
        let file = folder.join(RESTORE);
        match look(&file) {
            // Left by one that ended while it was put there, or taken away.
            Found::Nothing => {}
            Found::Saved(saved) => {
                let took = own.took.get(&saved.owner);
                if !saved.layout.terminals().iter().all(|id| took.is_some_and(|took| took.contains(id))) {
                    took.into_iter().for_each(|took| note(&folder, saved.owner, took));
                    continue;
                }
                // What was flushed last goes first: alone it would be taken for
                // all there is, and can have a tab that was closed since.
                let remove = |file: &Path| fall::step("remove", file).and_then(|()| std::fs::remove_file(file));
                let gone = remove(&beside(&file, FLUSHED)).or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) });
                let gone = gone.and_then(|()| if !file.exists() { Ok(()) } else if saved.whole { remove(&file) } else { rename(&file, &free_aside(path)) });
                if gone.is_err() {
                    continue;
                }
            }
            Found::Unread(_) | Found::Damaged => continue,
        }
        let _ = std::fs::remove_dir_all(folder);
    }
    let _ = std::fs::remove_dir(beside(path, WAITS));
    let _ = flush_folder(path);
}

#[cfg(test)]
mod tests {
    use super::super::{Each, encode, flush, says_all, write};
    use super::*;
    use crate::layout::Layout;

    /// Keepers that are no more: no process is that old.
    const MINE: Owner = (70, 900);
    const BEFORE: Owner = (50, 500);
    const LONG_AGO: Owner = (60, 300);
    const LATER: Owner = (80, 1200);

    fn lab(name: &str) -> PathBuf {
        let lab = std::env::temp_dir().join(format!("moonship-waits-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&lab);
        std::fs::create_dir_all(&lab).unwrap();
        lab.join("restore")
    }

    fn tabs(owner: Owner, ids: &[u32], took: &[(Owner, &[u32])]) -> Vec<u8> {
        let mut layout = Layout::default();
        layout.reconcile(ids);
        ids.iter().for_each(|id| layout.rename(*id, &format!("{id} of {}", owner.0)).unwrap());
        encode(owner, &layout, &[], &took.iter().map(|(owner, ids)| (*owner, ids.iter().copied().collect())).collect(), &Each::new())
    }

    /// Each session that waits with its Terminals.
    fn told(path: &Path) -> Vec<(u32, Vec<u32>)> {
        let waits = waits(path, MINE, &Took::new());
        waits.sessions.iter().map(|session| (session.saved.owner.0, session.saved.layout.terminals())).collect()
    }

    fn beside_it(path: &Path) -> Vec<String> {
        let folder = path.parent().unwrap();
        let mut all: Vec<String> = std::fs::read_dir(folder).unwrap().map(|file| file.unwrap().file_name().into_string().unwrap()).collect();
        all.sort();
        all
    }

    #[test]
    fn what_is_another_keepers_is_put_where_it_waits_before_anything_is_written() {
        let path = lab("way");
        // Nothing there, and what is its own, stay.
        make_way(&path, MINE).unwrap();
        write(&path, &tabs(MINE, &[1], &[])).unwrap();
        make_way(&path, MINE).unwrap();
        assert_eq!((beside_it(&path), told(&path)), (vec!["restore".to_owned()], vec![]));
        // Of another all of it goes together, and looking alone moves nothing.
        write(&path, &tabs(BEFORE, &[1, 2], &[])).unwrap();
        flush(&path, says_all).unwrap();
        for (kept, words) in Kept::ALL.iter().zip(["rows", "bell", "went"]) {
            std::fs::write(kept.beside(&path), words).unwrap();
        }
        let all = beside_it(&path);
        assert_eq!((told(&path), beside_it(&path)), (vec![(50, vec![1, 2])], all));
        make_way(&path, MINE).unwrap();
        assert!(!path.exists());
        let session = waits(&path, MINE, &Took::new()).sessions.remove(0);
        for (kept, words) in Kept::ALL.iter().zip(["rows", "bell", "went"]) {
            // What is written from then on in its old place is another's.
            write(&kept.beside(&path), b"mine").unwrap();
            assert_eq!(std::fs::read_to_string(session.file(*kept)).unwrap(), words);
        }
        write(&path, &tabs(MINE, &[1], &[])).unwrap();
        assert_eq!(told(&path), [(50, vec![1, 2])]);
        // One more before all of it was back: each waits, the oldest first.
        std::fs::remove_file(&path).unwrap();
        write(&path, &tabs(LONG_AGO, &[1, 7], &[])).unwrap();
        make_way(&path, MINE).unwrap();
        assert_eq!(told(&path), [(60, vec![1, 7]), (50, vec![1, 2])]);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn one_that_is_back_goes_once_that_is_on_the_disk() {
        let path = lab("back");
        write(&path, &tabs(BEFORE, &[1, 2, 3], &[])).unwrap();
        make_way(&path, MINE).unwrap();
        // Two of three are back, as 1 and 2: the third waits on.
        write(&path, &tabs(MINE, &[1, 2], &[(BEFORE, &[1, 3])])).unwrap();
        assert_eq!(told(&path), [(50, vec![2])]);
        flush(&path, says_all).unwrap();
        clear(&path);
        assert_eq!(told(&path), [(50, vec![2])]);
        // All three, in the file, which no disk has for sure yet.
        write(&path, &tabs(MINE, &[1, 2, 4], &[(BEFORE, &[1, 2, 3])])).unwrap();
        clear(&path);
        assert_eq!((told(&path), beside_it(&path).len()), (vec![], 3));
        flush(&path, says_all).unwrap();
        clear(&path);
        assert_eq!(beside_it(&path), ["restore", "restore.flushed"]);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// A person closes the last tabs and restarts at once: what was flushed last has
    /// them yet, or those of one before it where nothing of that one ever was. The
    /// next Keeper has a list, and no tab.
    #[test]
    fn what_was_closed_in_the_last_second_stays_closed_behind_one_that_keeps_no_tab() {
        let path = lab("closed");
        let list = Kept::List.beside(&path);
        for took in [&[][..], &[(LONG_AGO, &[1, 2][..])]] {
            write(&path, &tabs(took.first().map_or(BEFORE, |(owner, _)| *owner), &[1, 2], &[])).unwrap();
            flush(&path, says_all).unwrap();
            for ids in [&[1, 2][..], &[]] {
                super::write(&path, BEFORE, &path, &tabs(BEFORE, ids, took)).unwrap();
            }
            for owner in [MINE, LATER] {
                assert_eq!(told(&path), []);
                super::write(&path, owner, &list, b"mine").unwrap();
                clear(&path);
                assert!(!path.exists());
                assert_eq!(told(&path), [], "{took:?}");
            }
            // With the first tab of its own nothing of them is left.
            super::write(&path, LATER, &path, &tabs(LATER, &[1], took)).unwrap();
            flush(&path, says_all).unwrap();
            clear(&path);
            assert_eq!(beside_it(&path), ["list", "restore", "restore.flushed"], "{took:?}");
            std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        }
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// The power goes before what that next one wrote is on the disk: its file is
    /// there and has nothing in it. What it put aside is newer than what was
    /// flushed last, of the same Keeper.
    #[test]
    fn what_was_put_aside_is_read_before_what_was_flushed_where_the_power_went() {
        for (ids, comes) in [(&[][..], vec![]), (&[1, 2, 3], vec![(50, vec![1, 2, 3])])] {
            let path = lab("power");
            write(&path, &tabs(BEFORE, &[1, 2], &[])).unwrap();
            flush(&path, says_all).unwrap();
            super::write(&path, BEFORE, &path, &tabs(BEFORE, ids, &[])).unwrap();
            super::write(&path, MINE, &path, &tabs(MINE, &[], &[])).unwrap();
            std::fs::write(&path, b"").unwrap();
            assert_eq!(told(&path), comes);
            std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
        }
    }

    /// Another restart before all of it was back: what the one in between took
    /// in counts on, in the file of the third too.
    #[test]
    fn what_was_taken_in_stays_taken_over_another_restart() {
        let path = lab("again");
        write(&path, &tabs(LONG_AGO, &[1, 2, 3], &[])).unwrap();
        make_way(&path, BEFORE).unwrap();
        write(&path, &tabs(BEFORE, &[1, 2], &[(LONG_AGO, &[1, 3])])).unwrap();
        let waits = waits(&path, MINE, &Took::new());
        assert_eq!(told(&path), [(60, vec![2]), (50, vec![1, 2])]);
        assert_eq!(waits.took, Took::from([(LONG_AGO, BTreeSet::from([1, 3]))]));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn what_does_not_read_is_kept_and_said_and_read_once_it_does() {
        use std::os::unix::fs::PermissionsExt as _;
        let path = lab("unread");
        let mode = |path: &Path, mode| std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        write(&path, &tabs(BEFORE, &[1, 2], &[])).unwrap();
        mode(&path, 0o000);
        let now = waits(&path, MINE, &Took::new());
        assert!(now.sessions.is_empty() && now.unread.len() == 1, "{now:?}");
        make_way(&path, MINE).unwrap();
        write(&path, &tabs(MINE, &[1], &[])).unwrap();
        flush(&path, says_all).unwrap();
        clear(&path);
        let file = beside(&path, WAITS).join("unread-1").join(RESTORE);
        assert_eq!(waits(&path, MINE, &Took::new()).unread.len(), 1);
        mode(&file, 0o600);
        assert_eq!(told(&path), [(50, vec![1, 2])]);
        // One with nothing in it, as a power cut leaves it where nothing was
        // flushed before, is none.
        std::fs::write(&path, [0; 400]).unwrap();
        make_way(&path, MINE).unwrap();
        assert_eq!(beside_it(&path).iter().filter(|name| name.starts_with("restore.waits")).count(), 1);
        assert_eq!(std::fs::read_dir(beside(&path, WAITS)).unwrap().count(), 1);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// What is not to be read for a moment is not gone: the next file would say
    /// nothing of what was taken in of it, and all of that came back once more.
    #[test]
    fn what_was_taken_in_of_one_that_does_not_read_now_counts_on() {
        use std::os::unix::fs::PermissionsExt as _;
        let path = lab("counts");
        let mode = |path: &Path, mode| std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        write(&path, &tabs(BEFORE, &[1, 2, 3], &[])).unwrap();
        make_way(&path, MINE).unwrap();
        write(&path, &tabs(MINE, &[1, 2], &[(BEFORE, &[1, 3])])).unwrap();
        let took = waits(&path, MINE, &Took::new()).took;
        assert_eq!(took, Took::from([(BEFORE, BTreeSet::from([1, 3]))]));
        let folder = beside(&path, WAITS);
        let file = folders(&path).unwrap().remove(0).join(RESTORE);
        for (shut, was) in [(&folder, 0o700), (&file, 0o600)] {
            mode(shut, 0o000);
            let now = waits(&path, MINE, &took);
            mode(shut, was);
            assert_eq!((now.sessions.len(), now.unread.len(), &now.took), (0, 1, &took), "{}", shut.display());
        }
        assert_eq!(told(&path), [(50, vec![2])]);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// A person goes back to a version of before for a while, which writes the file
    /// as if nothing waited. One tab of three waits on all the time.
    #[test]
    fn what_is_back_is_so_also_behind_a_version_that_does_not_know_what_waits() {
        use std::os::unix::fs::PermissionsExt as _;
        let path = lab("noted");
        write(&path, &tabs(BEFORE, &[1, 2, 3], &[])).unwrap();
        make_way(&path, MINE).unwrap();
        write(&path, &tabs(MINE, &[1, 2], &[(BEFORE, &[1, 3])])).unwrap();
        flush(&path, says_all).unwrap();
        clear(&path);
        assert_eq!(told(&path), [(50, vec![2])]);
        for ids in [&[1, 2][..], &[1, 2, 4]] {
            write(&path, &tabs(MINE, ids, &[])).unwrap();
            flush(&path, says_all).unwrap();
            clear(&path);
            assert_eq!(told(&path), [(50, vec![2])]);
        }
        // While that does not read, nobody knows which of them are.
        let back = folders(&path).unwrap().remove(0).join(BACK);
        std::fs::set_permissions(&back, std::fs::Permissions::from_mode(0o000)).unwrap();
        let now = waits(&path, MINE, &Took::new());
        assert_eq!((now.sessions.len(), now.unread.len()), (0, 1));
        std::fs::set_permissions(&back, std::fs::Permissions::from_mode(0o600)).unwrap();
        // The last one is back as well.
        write(&path, &tabs(MINE, &[1, 2, 4, 5], &[(BEFORE, &[1, 2, 3])])).unwrap();
        flush(&path, says_all).unwrap();
        clear(&path);
        assert_eq!(beside_it(&path), ["restore", "restore.flushed"]);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// A power cut left the file with nothing in it, or none, and what was flushed
    /// last, which has all of it, is not to be read for a moment.
    #[test]
    fn what_was_flushed_last_and_does_not_read_now_is_not_taken_for_nothing() {
        use std::os::unix::fs::PermissionsExt as _;
        let path = lab("last");
        let mode = |path: &Path, mode| std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        for left in [Some(&[0; 90][..]), None] {
            write(&path, &tabs(BEFORE, &[1, 2, 3], &[])).unwrap();
            flush(&path, says_all).unwrap();
            std::fs::remove_file(&path).unwrap();
            left.into_iter().for_each(|left| std::fs::write(&path, left).unwrap());
            let flushed = beside(&path, FLUSHED);
            mode(&flushed, 0o000);
            let now = waits(&path, MINE, &Took::new());
            assert_eq!((now.sessions.len(), now.unread.len()), (0, 1), "{left:?}");
            super::write(&path, MINE, &path, &tabs(MINE, &[1], &[])).unwrap();
            flush(&path, says_all).unwrap();
            clear(&path);
            for folder in folders(&path).unwrap() {
                let _ = std::fs::set_permissions(folder.join("restore.flushed"), std::fs::Permissions::from_mode(0o600));
            }
            assert_eq!(told(&path), [(50, vec![1, 2, 3])], "{left:?}");
            std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        }
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// As a home on a drive of another computer may be, which answers that it
    /// flushes nothing, a folder as little as a file.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_drive_that_flushes_nothing_at_a_word_keeps_the_next_tabs_and_lets_go_of_those_that_are_back() {
        let path = lab("no-flush");
        let done = std::thread::spawn(move || {
            crate::sys::flushes_nothing();
            write(&path, &tabs(BEFORE, &[1, 2, 3], &[])).unwrap();
            let next = super::write(&path, MINE, &path, &tabs(MINE, &[1, 2], &[(BEFORE, &[1, 3])]));
            let waits = told(&path);
            let back = super::write(&path, MINE, &path, &tabs(MINE, &[1, 2, 3], &[(BEFORE, &[1, 2, 3])])).map_err(|e| e.to_string());
            let flushed = flush(&path, says_all).map_err(|e| e.to_string());
            clear(&path);
            let there = beside_it(&path);
            std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
            (next.map_err(|e| e.to_string()), waits, back, flushed, there)
        });
        let there = ["restore", "restore.flushed"].map(String::from).to_vec();
        assert_eq!(done.join().unwrap(), (Ok(()), vec![(50, vec![2])], Ok(()), Ok(()), there));
    }

    /// As many a drive of another computer gives no file two names: each restart
    /// left one more folder there.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_session_that_is_back_goes_also_where_no_file_has_two_names() {
        let path = lab("no-names");
        write(&path, &tabs(BEFORE, &[1, 2, 3], &[])).unwrap();
        make_way(&path, MINE).unwrap();
        write(&path, &tabs(MINE, &[1, 2, 3], &[(BEFORE, &[1, 2, 3])])).unwrap();
        let done = std::thread::spawn(move || {
            crate::sys::names_nothing_twice();
            let flushed = flush(&path, says_all).map_err(|e| e.to_string());
            clear(&path);
            let there = (beside_it(&path), super::super::read(&beside(&path, FLUSHED)).map(|saved| saved.layout.terminals()));
            std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
            (flushed, there)
        });
        let there = ["restore", "restore.flushed"].map(String::from).to_vec();
        assert_eq!(done.join().unwrap(), (Ok(()), (there, Some(vec![1, 2, 3]))));
    }

    /// Two computers can have one home, and neither sees what runs on the other.
    #[test]
    fn what_comes_to_it_once_a_core_looked_is_open_elsewhere_and_waits_for_nobody() {
        let path = lab("elsewhere");
        let folder = path.parent().unwrap().to_owned();
        let mut waited = None;
        let mut looks = || {
            let mut waits = waits(&path, MINE, &Took::new());
            waits.of_before(&path, &mut waited);
            waits.sessions.iter().map(|session| (session.saved.owner.0, session.saved.layout.terminals())).collect::<Vec<_>>()
        };
        // On a disk that comes a moment later, or reads then.
        std::fs::remove_dir(&folder).unwrap();
        assert_eq!(looks(), []);
        std::fs::create_dir(&folder).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert_eq!(looks(), []);
        std::fs::remove_dir(&path).unwrap();
        write(&path, &tabs(BEFORE, &[1, 2], &[])).unwrap();
        assert_eq!(looks(), [(50, vec![1, 2])]);
        // It opens one more there, and then another one begins.
        write(&path, &tabs(BEFORE, &[1, 2, 3], &[])).unwrap();
        assert_eq!(looks(), [(50, vec![1, 2])]);
        super::write(&path, LATER, &path, &tabs(LATER, &[1], &[])).unwrap();
        assert_eq!(looks(), [(50, vec![1, 2])]);
        // None of it is lost to the next Core.
        assert_eq!(told(&path), [(50, vec![1, 2, 3]), (80, vec![1])]);
        // One that ran here, whose folder with the socket was taken away, had
        // one more by its end.
        let mut keeper = std::process::Command::new("sleep").arg("60").spawn().unwrap();
        let here = (keeper.id(), crate::sys::process(keeper.id() as crate::sys::Pid).unwrap().started);
        super::write(&path, here, &path, &tabs(here, &[1], &[])).unwrap();
        assert_eq!(looks().last(), Some(&(here.0, vec![1])));
        super::write(&path, here, &path, &tabs(here, &[1, 2], &[])).unwrap();
        keeper.kill().and_then(|()| keeper.wait()).unwrap();
        assert_eq!(looks(), [(50, vec![1, 2]), (here.0, vec![1, 2])]);
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// The power goes as the next Keeper has written its first file, and nothing
    /// of that is on the disk but its name.
    #[test]
    fn a_power_cut_after_the_next_one_began_costs_those_that_wait_nothing() {
        let path = lab("cut");
        write(&path, &tabs(BEFORE, &[1, 2, 3], &[])).unwrap();
        flush(&path, says_all).unwrap();
        std::fs::write(Kept::List.beside(&path), "rows").unwrap();
        for (left, kept) in [(&b""[..], 1), (&[0; 90][..], 2), (&tabs(MINE, &[1, 2], &[(BEFORE, &[1])])[..60], 2)] {
            let of = |owner| tabs(owner, &[1, 2], &[(BEFORE, &[1])]);
            super::write(&path, MINE, &path, &of(MINE)).unwrap();
            write(&Kept::List.beside(&path), b"of the next one").unwrap();
            std::fs::write(&path, left).unwrap();
            let waits = waits(&path, LATER, &Took::new());
            let session = waits.sessions.iter().find(|session| session.saved.owner == BEFORE).unwrap();
            assert_eq!(session.saved.layout.terminals(), [1, 2, 3], "{}", left.len());
            // The one after that begins, and finds all of it as it was.
            super::write(&path, LATER, &path, &tabs(LATER, &[1], &[])).unwrap();
            let list = beside(&path, WAITS).join(format!("{:020}-{}", BEFORE.1, BEFORE.0)).join("list");
            assert_eq!(std::fs::read_to_string(list).unwrap(), "rows");
            assert!(told(&path).contains(&(BEFORE.0, vec![1, 2, 3])), "{:?}", told(&path));
            let aside = beside_it(&path).iter().filter(|name| name.contains(".aside-")).count();
            assert!(aside <= kept, "{:?}", beside_it(&path));
            std::fs::remove_file(&path).unwrap();
        }
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// Two more came back in the second before the power went, one of them of an
    /// earlier session. The file has all of its own tabs, and zeros for the end of
    /// what it says of others.
    #[test]
    fn what_a_damaged_file_says_is_back_is_so_beside_what_was_flushed_last() {
        let path = lab("either");
        for (owner, ids) in [(LONG_AGO, &[7][..]), (BEFORE, &[1, 2, 3])] {
            write(&path, &tabs(owner, ids, &[])).unwrap();
            make_way(&path, MINE).unwrap();
        }
        write(&path, &tabs(MINE, &[1], &[(BEFORE, &[1])])).unwrap();
        flush(&path, says_all).unwrap();
        let mut left = tabs(MINE, &[1, 2, 3], &[(BEFORE, &[1, 3]), (LONG_AGO, &[7])]);
        let end = left.len() - 4;
        left[end..].fill(0);
        // Another file, as each write makes: what was flushed is as it was.
        write(&path, &left).unwrap();
        assert!(says_all(&std::fs::read(beside(&path, FLUSHED)).unwrap()) && !says_all(&left));
        let waits = waits(&path, LATER, &Took::new());
        let there: Vec<(u32, Vec<u32>)> = waits.sessions.iter().map(|session| (session.saved.owner.0, session.saved.layout.terminals())).collect();
        assert_eq!(there, [(60, vec![7]), (50, vec![2]), (70, vec![1, 2, 3])]);
        // The next file says all, though this one had a tab without a number.
        assert!(says_all(&encode(LATER, &Layout::default(), &[], &waits.took, &Each::new())), "{:?}", waits.took);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// What of the next one's own tabs reads goes before those of the one
    /// before, however many that had.
    #[test]
    fn what_was_flushed_last_of_another_keeper_takes_the_place_of_no_tab() {
        let path = lab("whose");
        write(&path, &tabs(BEFORE, &[1, 2, 3, 4, 5, 6], &[])).unwrap();
        flush(&path, says_all).unwrap();
        make_way(&path, MINE).unwrap();
        let own = tabs(MINE, &[1, 2, 3], &[]);
        for cut in 0..own.len() {
            std::fs::write(&path, &own[..cut]).unwrap();
            let Found::Saved(saved) = look(&path) else { panic!("{cut}") };
            let (owner, ids) = (saved.owner, saved.layout.terminals());
            assert!(owner == MINE && !ids.is_empty() && [1, 2, 3].starts_with(&ids) || owner == BEFORE && ids.len() == 6, "{cut}: {owner:?} {ids:?}");
        }
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// The file itself is gone, and what was flushed last is there: that waits
    /// for its tabs as well, also once the next one wrote its own.
    #[test]
    fn what_only_was_flushed_waits_too() {
        let path = lab("flushed");
        write(&path, &tabs(BEFORE, &[1, 2, 3], &[])).unwrap();
        flush(&path, says_all).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(told(&path), vec![(50, vec![1, 2, 3])]);
        for ids in [&[1][..], &[1, 2], &[1, 2, 3, 4]] {
            super::write(&path, MINE, &path, &tabs(MINE, ids, &[])).unwrap();
            flush(&path, says_all).unwrap();
            assert_eq!(told(&path), vec![(50, vec![1, 2, 3])], "{ids:?}");
        }
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// Whoever looks for the file while the next one takes its place finds one
    /// of the two, and never none.
    #[test]
    fn the_file_is_there_at_every_moment_in_which_the_next_one_takes_its_place() {
        let path = lab("always");
        let ends = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|scope| {
            let looks = scope.spawn(|| {
                let mut seen = 0_u64;
                while !ends.load(std::sync::atomic::Ordering::Relaxed) {
                    seen += u64::from(path.exists());
                    assert!(path.exists() || seen == 0, "it was not there after {seen} looks");
                }
                seen
            });
            for n in 0..200_u64 {
                let owner = (50 + n as u32, 500 + n);
                super::write(&path, owner, &path, &tabs(owner, &[1, 2], &[])).unwrap();
            }
            ends.store(true, std::sync::atomic::Ordering::Relaxed);
            assert!(looks.join().unwrap() > 0);
        });
        assert_eq!(told(&path).len(), 200);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// Nobody can bring back what tells nothing: it is kept for good, each of
    /// them, and waits for nobody.
    #[test]
    fn what_is_damaged_is_kept_beside_and_waits_no_more() {
        let path = lab("damaged");
        write(&path, &tabs(BEFORE, &[1, 2], &[])).unwrap();
        make_way(&path, MINE).unwrap();
        write(&path, b"none that Moonship wrote").unwrap();
        make_way(&path, MINE).unwrap();
        write(&path, b"nor this").unwrap();
        let waits = waits(&path, MINE, &Took::new());
        assert_eq!((waits.unread.len(), waits.damaged.len(), waits.sessions.len()), (0, 2, 1));
        let kept = give_up(&path, &waits.damaged);
        let mut said: Vec<String> = kept.iter().map(|file| std::fs::read_to_string(file).unwrap()).collect();
        said.sort();
        assert_eq!(said, ["none that Moonship wrote", "nor this"]);
        assert_eq!((beside_it(&path), told(&path)), (vec!["restore.aside-1".to_owned(), "restore.aside-2".into(), "restore.waits".into()], vec![(50, vec![1, 2])]));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// Who would let go of what no tab names looks at all of them, or waits.
    #[test]
    fn all_that_the_files_say_is_told_or_nothing() {
        use std::os::unix::fs::PermissionsExt as _;
        let path = lab("said");
        let has = |words: &str| all_said(&path).map(|all| all.windows(words.len()).any(|at| at == words.as_bytes()));
        assert_eq!(has("2 of 50"), Some(false));
        write(&path, &tabs(BEFORE, &[1, 2], &[])).unwrap();
        make_way(&path, MINE).unwrap();
        write(&path, &tabs(MINE, &[3], &[])).unwrap();
        assert_eq!((has("2 of 50"), has("3 of 70"), has("3 of 50")), (Some(true), Some(true), Some(false)));
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        assert_eq!(has("2 of 50"), None);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        // As a power cut left it: what is missing may be what names it.
        let all = std::fs::read(&path).unwrap();
        std::fs::write(&path, &all[..all.len() - 1]).unwrap();
        assert_eq!(has("2 of 50"), None);
        std::fs::write(&path, all).unwrap();
        assert_eq!(has("2 of 50"), Some(true));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// As two Keepers write in turns whose socket was taken away under one.
    #[test]
    fn of_two_that_live_each_has_its_newest_kept_once() {
        let path = lab("two");
        let other = (std::process::id(), crate::sys::process(std::process::id() as crate::sys::Pid).unwrap().started);
        for n in 1..=3 {
            for owner in [other, MINE] {
                make_way(&path, owner).unwrap();
                write(&path, &tabs(owner, &(1..=n).collect::<Vec<_>>(), &[])).unwrap();
            }
        }
        let waits = waits(&path, MINE, &Took::new());
        let told: Vec<_> = waits.sessions.iter().map(|session| (session.saved.owner, session.lives, session.saved.layout.terminals().len())).collect();
        assert_eq!(told, [(other, true, 3)]);
        assert_eq!(std::fs::read_dir(beside(&path, WAITS)).unwrap().count(), 2);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}

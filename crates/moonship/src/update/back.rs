//! The way back from an update (ADR-0095). A newer version may be whole, signed
//! and right, and still not open on this one computer. Until it has come up
//! once, the one before it stays beside it, whole, under a name that says what
//! it is. Then it goes. One that does not come up gives its place back, in one
//! step as it got it, and does not come by itself a second time.
//!
//! Who sees that? The App that is replaced begins the new one and stays until
//! that has come up ([`opens`]). Where nobody is there, as after an install at
//! quit, the new one counts its own starts before it does anything that can
//! fail ([`begins`]), and the third that none came up of gives the place back.
//! Of a Core the Keeper sees it: it begins the one that was set aside, which
//! goes to its place first. What of it has to be known by the next process is
//! one file beside the layout, `exchanged`, with a note for each place.

use super::shared::{Lock, minute};
use super::Version;
use crate::before::{self, Before};
use crate::chat::js::J;
use crate::restore::{self, beside};
use crate::store::{New, Store};
use crate::{fall, sys};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// The program in an app or a package, from the folder of that.
const PROGRAM: &str = if cfg!(target_os = "macos") { "Contents/MacOS/moonship" } else { "bin/moonship" };
/// The file with the notes, beside the layout, and the most that is read of it.
const NAME: &str = "exchanged";
const MOST: u64 = 64 << 10;
/// The start of an App that none before came up of: it gives its place back.
const LAST: u32 = 3;
/// How long a program may take to say its version. A Mac looks through one it
/// does not know first.
const SAYS: Duration = Duration::from_secs(30);

/// How far the App of a version has come in its place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    /// Nobody has begun it.
    #[default]
    Waits,
    /// The same, and a Core of it has served for a while: all there is to see
    /// on a computer that nobody opens a window on.
    Serves,
    /// It was begun, and quit in good order before it was to be seen.
    Left,
    Begun,
    /// It hears what happens, and has drawn nothing: as nobody is there to see
    /// it, with the screen off, a window does not draw.
    Runs,
    /// Its window has drawn, and the Core has answered it.
    Up,
    /// It gave its place back.
    Fell,
}

const STAGES: [(Stage, &str); 7] = [
    (Stage::Waits, "waits"),
    (Stage::Serves, "serves"),
    (Stage::Left, "left"),
    (Stage::Begun, "begun"),
    (Stage::Runs, "runs"),
    (Stage::Up, "up"),
    (Stage::Fell, "fell"),
];

/// What was put in a place that had another version, and where that one is.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Note {
    /// The app, the package or the program alone.
    place: PathBuf,
    version: Version,
    /// The one before, and where it was set aside.
    before: Version,
    aside: PathBuf,
    stage: Stage,
    /// How often the App was begun without one that came up.
    starts: u32,
    /// The process that was begun last, and since when it runs.
    by: (sys::Pid, u64),
    /// Why the Core that runs did not go on as this version.
    why: String,
}

impl Note {
    fn json(&self) -> J {
        let text = |path: &Path| path.to_string_lossy().into_owned();
        let stage = STAGES.iter().find(|(stage, _)| *stage == self.stage).map_or("", |(_, word)| word);
        J::obj().with("place", text(&self.place)).with("version", self.version.to_string()).with("before", self.before.to_string()).with("aside", text(&self.aside))
            .with("stage", stage).with("starts", u64::from(self.starts)).with("process", self.by.0 as f64).with("since", self.by.1).with("why", self.why.as_str())
    }

    fn read(told: &J) -> Option<Note> {
        let path = |key: &str| told.str(key).map(PathBuf::from).filter(|path| path.is_absolute());
        let number = |key: &str| told.num(key).filter(|n| *n >= 0.).unwrap_or_default();
        Some(Note {
            place: path("place")?,
            version: Version::parse(told.str("version")?)?,
            before: Version::parse(told.str("before")?)?,
            aside: path("aside")?,
            stage: STAGES.iter().find(|(_, word)| told.str("stage") == Some(word)).map_or(Stage::Waits, |(stage, _)| *stage),
            starts: number("starts") as u32,
            by: (number("process") as sys::Pid, number("since") as u64),
            why: told.str("why").unwrap_or_default().to_owned(),
        })
    }

    /// One more start of the App in this place, by process `by` of version
    /// `me`, of which it may be known that it `fell`. This computer started at
    /// `boot`.
    fn begins(&mut self, me: Version, by: (sys::Pid, u64), fell: bool, boot: u64) -> Start {
        if self.before == me {
            return Start::Before(self.clone());
        }
        let known = self.version == me;
        // Another process of it may be beside this one, as for an address that
        // is opened: that one tells how far it came.
        if known && (self.stage == Stage::Up || self.lives()) {
            return Start::Known;
        }
        // One that ran and had no screen to draw on, as where that is off, did
        // not fail: it is none where the computer went down below it. One that
        // had not come so far may be why its person started that anew.
        let went = self.stage == Stage::Runs && self.by.1 < boot;
        // One that a person put there counts from the beginning.
        let starts = if known { self.starts.saturating_sub(u32::from(went)) + 1 } else { 1 };
        if known && (fell || self.stage == Stage::Fell || starts >= LAST) {
            return Start::Falls;
        }
        (self.version, self.starts, self.stage, self.by) = (me, starts, Stage::Begun, by);
        Start::Counted
    }

    /// Whether the process that was begun last is there still.
    fn lives(&self) -> bool {
        self.by.0 > 0 && sys::process(self.by.0).is_some_and(|process| process.started == self.by.1)
    }

    /// Whether the one before can still be begun from where it was set aside.
    fn way_back(&self) -> Result<(), String> {
        match says(&program_in(&self.aside)) {
            Ok(version) if version == self.before => Ok(()),
            Ok(version) => Err(format!("{} is Moonship {version}, and not {}", self.aside.display(), self.before)),
            Err(why) => Err(format!("Moonship {} cannot be begun from {}: {why}", self.before, self.aside.display())),
        }
    }

    /// Takes away what was set aside. Nothing but what has the name that such
    /// a one is given, beside the place it is of.
    fn clear(&self) {
        let named = self.aside.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.starts_with(&aside_name(&self.place, self.before, 1).0));
        if !named || self.aside == self.place || self.aside.parent() != self.place.parent() {
            return;
        }
        let gone = match self.aside.symlink_metadata() {
            Ok(there) if there.is_dir() => fs::remove_dir_all(&self.aside),
            Ok(_) => fs::remove_file(&self.aside),
            Err(_) => return,
        };
        if let Err(e) = gone {
            eprintln!("moonship: {} is not needed any more, and cannot be removed: {e}", self.aside.display());
        }
    }
}

/// The program of what stands at `place`, which is that itself where it is one
/// alone, as on a server.
pub(super) fn program_in(place: &Path) -> PathBuf {
    if place.is_dir() { place.join(PROGRAM) } else { place.to_owned() }
}

/// Whether `program` is of a version that was set aside for what is `own` now,
/// by where it stands and how it is called.
pub(super) fn was_set_aside(program: &Path, own: &Path) -> bool {
    let tree = |program: &Path| if program.ends_with(PROGRAM) { program.ancestors().nth(Path::new(PROGRAM).components().count()).map(Path::to_owned) } else { None };
    let beside = |aside: &Path, place: &Path| {
        let (names, name) = (aside_name(place, Version::current(), 1).0, aside.file_name().unwrap_or_default().to_string_lossy());
        let before = names.trim_end().trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
        aside.parent() == place.parent() && name.strip_prefix(before).is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
    };
    beside(program, own) || tree(program).zip(tree(own)).is_some_and(|(aside, place)| beside(&aside, &place))
}

/// The name for a version that is set aside, in two parts. In a Mac's
/// Applications folder a person finds it by it; its ending makes it one thing
/// there and no application, so that no other program offers it as a second
/// Moonship. On Linux nothing looks at it: what is offered is in a file that
/// leads to the place.
fn aside_name(place: &Path, before: Version, number: u32) -> (String, String) {
    let again = if number > 1 { format!(" {number}") } else { String::new() };
    if place.extension().is_some_and(|ending| ending == "app") {
        let name = place.file_stem().unwrap_or_default().to_string_lossy();
        return (format!("{name} {before} "), format!("(before the update){again}.bundle"));
    }
    let name = place.file_name().unwrap_or_default().to_string_lossy();
    (format!("{name}-{before}"), again.replace(' ', "-"))
}

fn free_aside(place: &Path, before: Version) -> PathBuf {
    let named = |number| {
        let (name, ending) = aside_name(place, before, number);
        place.with_file_name(name + &ending)
    };
    (1..).map(named).find(|path| path.symlink_metadata().is_err()).unwrap_or_default()
}

/// Takes away what updates that were cut off left beside `place`, each some
/// hundred megabytes: by the names that only they have, and where nothing has
/// been written there for a day. Under way is none, as whoever calls this has
/// the place, or an older version, which takes no day.
fn sweep(place: &Path) {
    let numbered = |name: &str, begins: &str| name.strip_prefix(begins).is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()));
    let whole = place.is_dir();
    let ours = |name: &str| {
        // A program alone stands in a folder of Moonship's own. An app stands
        // where a person put it, and what is called `new.1` there is theirs.
        if !whole {
            return numbered(name, "new.");
        }
        numbered(name, ".moonship-update-") || name.strip_prefix(".moonship-").is_some_and(|rest| rest.len() == 16 && rest.chars().all(|c| c.is_ascii_hexdigit()))
    };
    for left in place.parent().and_then(|beside| fs::read_dir(beside).ok()).into_iter().flatten().flatten().filter(|left| ours(&left.file_name().to_string_lossy())) {
        let Ok(meta) = left.metadata() else { continue };
        if meta.modified().ok().and_then(|at| at.elapsed().ok()).is_some_and(|since| since > Duration::from_secs(24 * 60 * 60)) {
            let _ = if meta.is_dir() { fs::remove_dir_all(left.path()) } else { fs::remove_file(left.path()) };
        }
    }
}

/// The version that `program` says it is.
pub(super) fn says(program: &Path) -> Result<Version, String> {
    let cannot = |e: io::Error| format!("it does not start on this computer: {e}");
    let until = Instant::now() + SAYS;
    let mut child = loop {
        match Command::new(program).arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() {
            // Written just now, and what another thread began meanwhile has it
            // open for a moment longer.
            Err(e) if e.kind() == io::ErrorKind::ExecutableFileBusy && Instant::now() < until => std::thread::sleep(Duration::from_millis(2)),
            began => break began.map_err(cannot)?,
        }
    };
    while child.try_wait().map_err(cannot)?.is_none() {
        if Instant::now() > until {
            let _ = child.kill();
            let _ = child.wait();
            return Err("it does not run on this computer: it did not say its version".into());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let said = child.wait_with_output().map_err(cannot)?;
    crate::versions::scan(&String::from_utf8_lossy(&said.stdout)).and_then(Version::parse).filter(|_| said.status.success()).ok_or_else(|| {
        let why = String::from_utf8_lossy(&said.stderr);
        format!("it does not run on this computer: {}", why.lines().last().unwrap_or("its system may be too old"))
    })
}

/// Puts everything under `at` on the disk. A system writes a new file there
/// half a minute later, and one that was cut off from its power before that
/// kept its name with nothing in it.
pub(super) fn flushed(at: &Path) -> io::Result<()> {
    let kind = fs::symlink_metadata(at)?.file_type();
    if kind.is_dir() {
        fs::read_dir(at)?.try_for_each(|entry| flushed(&entry?.path()))?;
    }
    if kind.is_dir() || kind.is_file() { restore::flush_file(at) } else { Ok(()) }
}

/// Has the two change places in one step, so that there is a whole Moonship at
/// `place` at any moment. A disk that cannot, as those of other computers, does
/// it for a program alone by a second name; for an app or a package not at all.
fn exchange(place: &Path, aside: &Path) -> Result<(), String> {
    let cannot = |e: io::Error| format!("cannot put the new version in place of {}: {e}", place.display());
    fall::step("exchange", place).map_err(cannot)?;
    match sys::exchange_paths(place, aside) {
        Ok(()) => {}
        Err(e) if !no_exchange(&e) => return Err(cannot(e)),
        Err(_) if place.is_dir() => {
            let folder = place.parent().unwrap_or(place).display();
            return Err(if cfg!(target_os = "macos") {
                format!("the disk of {folder} cannot put one app in the place of another in one step: move Moonship.app into Applications and open it from there to update it")
            } else {
                format!("the disk of {folder} cannot put one folder in the place of another in one step: Moonship is updated by hand there")
            });
        }
        Err(_) => by_a_second_name(place, aside).map_err(cannot)?,
    }
    let _ = restore::flush_folder(place);
    Ok(())
}

/// How a file system says that it cannot: EINVAL, ENOSYS and ENOTSUP by the
/// numbers of each system.
fn no_exchange(e: &io::Error) -> bool {
    let numbers: &[i32] = if cfg!(target_os = "macos") { &[22, 45, 78, 102] } else { &[22, 38, 95] };
    e.raw_os_error().is_some_and(|number| numbers.contains(&number))
}

fn by_a_second_name(place: &Path, aside: &Path) -> io::Result<()> {
    let new = beside(aside, ".next");
    fs::rename(aside, &new)?;
    let kept = fs::hard_link(place, aside).or_else(|_| fs::copy(place, aside).map(drop)).and_then(|()| fs::rename(&new, place));
    if kept.is_err() {
        // As it was.
        let _ = fs::rename(&new, aside);
    }
    kept
}

/// A program alone has its version in a file beside its folder, which whoever
/// looks from another computer reads.
fn tell_version(place: &Path, version: Version) {
    if !place.is_dir() && let Some(folder) = place.parent() {
        let _ = restore::write(&folder.with_file_name("VERSION"), format!("{version}\n").as_bytes());
    }
}

/// The notes of what was replaced here, and the version that fell.
#[derive(Clone, Debug)]
pub struct Notes(Store);

impl Notes {
    /// Those beside this computer's layout, also for a command in a Terminal
    /// whose Core keeps that elsewhere.
    pub fn here() -> Option<Notes> {
        Some(Notes::at(&crate::projects::begin::beside("")?))
    }

    /// Those beside the layout `restore`.
    pub(super) fn at(restore: &Path) -> Notes {
        Notes(Store::new(restore.with_file_name(NAME)).at_most(MOST))
    }

    fn parse(bytes: &[u8]) -> Option<Vec<Note>> {
        let told = J::parse(std::str::from_utf8(bytes).ok()?)?;
        Some(told.get("places")?.as_arr().iter().filter_map(Note::read).collect())
    }

    /// What nobody can read for now is no file without notes: then it is not
    /// known whether there is a way back, and why is told.
    fn all(&self) -> Result<Vec<Note>, String> {
        Ok(self.0.read()?.and_then(|bytes| Notes::parse(&bytes)).unwrap_or_default())
    }

    fn of(&self, place: &Path) -> Result<Option<Note>, String> {
        Ok(self.all()?.into_iter().find(|note| note.place == place))
    }

    fn set_aside(&self, program: &Path) -> Option<Before> {
        let note = self.all().ok()?.into_iter().find(|note| program_in(&note.place) == program)?;
        Some(Before { version: note.before.to_string(), program: program_in(&note.aside) }).filter(|before| before.program.is_file())
    }

    fn change(&self, mut with: impl FnMut(&mut Vec<Note>)) -> Result<(), String> {
        self.0.change(
            |bytes| Notes::parse(bytes).is_some(),
            |held| {
                let mut notes = match held.map(Notes::parse) {
                    Some(Some(notes)) => notes,
                    // Nothing of ours, whatever it is: it is put aside.
                    Some(None) => self.0.aside().map(|_| Vec::new())?,
                    None => Vec::new(),
                };
                with(&mut notes);
                let text = J::obj().with("places", notes.iter().map(Note::json).collect::<Vec<_>>()).text();
                Ok((if notes.is_empty() { New::Gone } else { New::Bytes(text.into_bytes()) }, ()))
            },
        )
    }

    fn change_of(&self, place: &Path, mut with: impl FnMut(&mut Note)) -> Result<(), String> {
        self.change(|notes| notes.iter_mut().filter(|note| note.place == place).for_each(&mut with))
    }

    fn forget(&self, place: &Path) -> Result<(), String> {
        self.change(|notes| notes.retain(|note| note.place != place))
    }

    fn fell_store(&self) -> Store {
        before::beside(self.0.path(), "fell")
    }

    /// The version that could not start here, as the Keeper keeps it too.
    fn fell(&self) -> Result<Option<Version>, String> {
        Ok(before::fell_in(&self.fell_store())?)
    }

    fn keep_fell(&self, version: Version) -> Result<(), String> {
        self.fell_store().change(|_| true, |_| Ok((New::Bytes(format!("{version}\n").into_bytes()), ())))
    }

    /// Forgets it, where it is none that is newer than `version`, which came up
    /// or is brought by a person.
    fn forget_fell(&self, version: Version) {
        if self.fell().is_ok_and(|fell| fell.is_some_and(|fell| fell <= version)) {
            let _ = self.fell_store().change(|_| true, |_| Ok((New::Gone, ())));
        }
    }

    /// Puts `new`, which is `version` and lies beside `place`, in the place of
    /// what stands there. All of it is on the disk first, and runs here as far
    /// as to say its version. What stood there is set aside, or, where there is
    /// a better way back than to that, is at `new` from then on. An error leaves
    /// everything as it was. Whoever calls this has the place alone by `_held`,
    /// looked at it under that, and has the Core go on as this version before
    /// that is let go ([`super::taken::follow`]).
    pub fn put(&self, _held: &Lock, new: &Path, place: &Path, version: Version) -> Result<(), String> {
        let cannot = |e: io::Error| format!("cannot put the new version in place of {}: {e}", place.display());
        // As a program that runs there finds itself.
        let folder = place.parent().ok_or(io::ErrorKind::InvalidInput.into()).and_then(Path::canonicalize).map_err(cannot)?;
        let place = &folder.join(place.file_name().unwrap_or_default());
        match says(&program_in(new)) {
            Ok(there) if there == version => {}
            Ok(there) => return Err(format!("the program of version {version} says that it is {there}")),
            Err(why) => return Err(format!("the new version cannot be used: {why}")),
        }
        flushed(new).map_err(cannot)?;
        if place.symlink_metadata().is_err() {
            restore::rename(new, place).map_err(cannot)?;
            let _ = restore::flush_folder(place);
            tell_version(place, version);
            return Ok(());
        }
        let old = says(&program_in(place)).ok();
        if let Some(old) = old.filter(|old| *old > version) {
            return Err(format!("Moonship {old} is there, which is newer than {version}"));
        }
        // Those of what is inside this place too, or around it: a package takes
        // the place of a server's program.
        let of = |note: &Note| note.place.starts_with(place) || place.starts_with(&note.place);
        let were: Vec<Note> = self.all()?.into_iter().filter(of).collect();
        let held = were.iter().find(|note| note.place == *place);
        let (note, aside) = match old.filter(|old| *old != version) {
            // What does not run, or is this version, is nothing to go back to.
            None => (held.cloned(), new.to_owned()),
            // It has not come up itself: the one before it still is the way.
            Some(old) if held.is_some_and(|held| held.version == old && !matches!(held.stage, Stage::Serves | Stage::Up) && held.way_back().is_ok()) => (held.cloned(), new.to_owned()),
            Some(before) => {
                let aside = free_aside(place, before);
                (Some(Note { place: place.to_owned(), version, before, aside: aside.clone(), stage: Stage::Waits, starts: 0, by: (0, 0), why: String::new() }), aside)
            }
        };
        let note = note.map(|note| Note { version, stage: Stage::Waits, starts: 0, by: (0, 0), why: String::new(), ..note });
        if note.as_ref().is_some_and(|note| note.aside.to_str().is_none()) {
            return Err(format!("{} cannot be written down", place.display()));
        }
        self.change(|notes| {
            notes.retain(|one| !of(one));
            notes.extend(note.clone());
        })?;
        // The new one has the name of what is set aside first: so the one step
        // is the last of it.
        let named = if aside == new { Ok(()) } else { restore::rename(new, &aside).map(|()| drop(restore::flush_folder(&aside))) };
        if let Err(why) = named.map_err(cannot).and_then(|()| exchange(place, &aside)) {
            if aside != new {
                let _ = fs::rename(&aside, new);
            }
            let _ = self.change(|notes| {
                notes.retain(|one| !of(one));
                notes.extend(were.clone());
            });
            return Err(why);
        }
        tell_version(place, version);
        sweep(place);
        self.forget_fell(version);
        were.iter().filter(|was| note.as_ref().is_none_or(|note| note.aside != was.aside)).for_each(Note::clear);
        Ok(())
    }

    /// Puts the version before in its place again, and takes `fallen` away.
    fn give_back(&self, _held: &Lock, place: &Path, fallen: Version) -> Result<Version, String> {
        let note = self.of(place)?.filter(|note| note.version == fallen).ok_or_else(|| format!("there is no version before {fallen} here"))?;
        note.way_back()?;
        // The next start of the one before tells it to the person. It goes
        // back also where this cannot be written.
        let _ = self.change_of(place, |note| note.stage = Stage::Fell);
        exchange(place, &note.aside)?;
        tell_version(place, note.before);
        note.clear();
        // Once more: a Core of it may have taken that for over meanwhile.
        let _ = self.keep_fell(fallen);
        Ok(note.before)
    }

    /// Notes one more start of the App in `place`, by process `by`, and what it
    /// is: under the lock of the file, as two may begin at once.
    fn starts(&self, place: &Path, by: (sys::Pid, u64)) -> Result<Start, String> {
        if self.of(place)?.is_none() {
            return Ok(Start::Known);
        }
        let (me, mut start) = (Version::current(), Start::Known);
        let (fell, boot) = (self.fell().is_ok_and(|fell| fell == Some(me)), sys::booted_at().unwrap_or(0));
        self.change_of(place, |note| start = note.begins(me, by, fell, boot))?;
        Ok(start)
    }

    /// The App of process `by` has come as far as `stage`.
    fn reaches(&self, place: &Path, by: (sys::Pid, u64), stage: Stage) -> Result<(), String> {
        self.change_of(place, |note| {
            if note.by == by && note.stage < stage {
                note.stage = stage;
            }
        })
    }

    /// The App of process `by` quits in good order, or cannot be told by: its
    /// start says nothing against the version.
    fn leaves(&self, place: &Path, by: (sys::Pid, u64)) -> Result<(), String> {
        self.change_of(place, |note| {
            if note.by == by && note.stage < Stage::Up {
                (note.stage, note.starts, note.by) = (Stage::Left, note.starts.saturating_sub(1), (0, 0));
            }
        })
    }

    /// What a Core of this version, which was begun from the program `own`, has
    /// to do about these notes once it has served for a while: whether it looks
    /// again.
    fn settle(&self, own: &Path) -> Result<bool, String> {
        let notes: Vec<Note> = self.all()?.into_iter().filter(|note| program_in(&note.place) == own).collect();
        let fell = self.fell()?;
        if notes.is_empty() && fell.is_none() {
            return Ok(false);
        }
        // By the file there, as a Core that refused to go on as it is of the
        // version before.
        let stands = says(own)?;
        let (me, mut waits) = (Version::current(), false);
        for note in notes {
            let Some(_held) = Lock::at_once(&note.place) else {
                waits = true;
                continue;
            };
            let whole = note.place.is_dir();
            if stands == note.before {
                // The new one never got the place, or gave it back. An App
                // tells the person, as it opens.
                note.clear();
                if !whole || note.stage != Stage::Fell {
                    self.forget(&note.place)?;
                }
            } else if stands != me || stands != note.version {
                // It waits for a Core of it.
            } else if whole && note.stage != Stage::Up {
                if note.stage == Stage::Waits {
                    self.change_of(&note.place, |note| note.stage = note.stage.max(Stage::Serves))?;
                }
                waits = true;
            } else {
                note.clear();
                self.forget(&note.place)?;
            }
        }
        if !waits && stands == me && fell.is_some_and(|fell| fell <= me) {
            self.forget_fell(me);
        }
        Ok(waits)
    }
}

/// What a start of the App is.
#[derive(Debug, PartialEq, Eq)]
enum Start {
    /// Of one that has come up before, or that nothing is known about.
    Known,
    Counted,
    /// The last that is given to it.
    Falls,
    /// Of the version that was replaced, in its place.
    Before(Note),
}

fn here() -> Option<(Notes, PathBuf)> {
    Some((Notes::here()?, super::running_bundle()?))
}

fn this_process() -> (sys::Pid, u64) {
    let pid = std::process::id() as sys::Pid;
    (pid, sys::process(pid).map_or(0, |process| process.started))
}

/// The App that has not come up yet, where this process is one.
static RISES: OnceLock<(Notes, PathBuf, (sys::Pid, u64))> = OnceLock::new();
/// Whether its start is noted nowhere yet.
static LATE: AtomicBool = AtomicBool::new(false);
/// What was seen of it, of those below.
static SEEN: AtomicU8 = AtomicU8::new(0);
const ANSWERED: u8 = 1;
const TURNED: u8 = 2;
const DREW: u8 = 4;
const LEFT: u8 = 8;
/// The version that gave its place back to this one, for the person.
static GAVE_BACK: Mutex<Option<Version>> = Mutex::new(None);

/// Called first as the program begins, before anything that can fail: counts
/// the start of an App that has not come up yet, and gives the place back where
/// none did. A Core that was begun from where it was set aside goes to its
/// place, as the Keeper begins it there only where the newer one fell.
pub fn begins(args: &[&str]) {
    match args {
        ["core"] => core_begins(),
        // One that a test drives shows no window.
        ["app", "--control", ..] => app_begins(),
        // The main window alone: one for a Terminal asks nothing of the Core
        // by which it could be told that it came up.
        [] if crate::bundled() => app_begins_at_a_screen(),
        ["app"] => app_begins_at_a_screen(),
        ["app", link] if link.contains("://") => app_begins_at_a_screen(),
        _ => {}
    }
}

/// A start where there is none says nothing of the version: no other would open
/// a window there.
fn app_begins_at_a_screen() {
    if !no_screen() {
        app_begins();
    }
}

/// Whether this process has no screen to open a window on, as where its person
/// is there over SSH: on a Mac by its login, and on Linux as it was told of no
/// display, and there is none where GTK looks then.
pub fn no_screen() -> bool {
    if cfg!(target_os = "macos") {
        return crate::login::in_the_background();
    }
    let told = |name: &str| std::env::var_os(name).filter(|told| !told.is_empty());
    let found = || told("XDG_RUNTIME_DIR").is_some_and(|run| Path::new(&run).join("wayland-0").exists());
    told("WAYLAND_DISPLAY").is_none() && told("DISPLAY").is_none() && !found()
}

fn app_begins() {
    let Some((notes, bundle)) = here() else { return };
    let (me, by) = (Version::current(), this_process());
    match notes.starts(&bundle, by) {
        Ok(Start::Counted) => drop(RISES.set((notes, bundle, by))),
        Ok(Start::Before(note)) => {
            if note.stage == Stage::Fell {
                *GAVE_BACK.lock().unwrap_or_else(PoisonError::into_inner) = Some(note.version);
            }
            if let Some(_held) = Lock::at_once(&note.place) {
                note.clear();
                let _ = notes.forget(&note.place);
            }
        }
        Ok(Start::Falls) => {
            eprintln!("moonship: Moonship {me} does not come up on this computer");
            let _ = notes.keep_fell(me);
            let back = Lock::at_once(&bundle).ok_or_else(|| "another update is under way".to_owned()).and_then(|held| notes.give_back(&held, &bundle, me));
            match back {
                Ok(before) => {
                    eprintln!("moonship: Moonship {before} is in its place again");
                    let opened = crate::again::helper(&bundle, false).arg(by.0.to_string()).arg(&bundle).spawn();
                    std::process::exit(i32::from(opened.is_err()));
                }
                Err(why) => {
                    eprintln!("moonship: the version before cannot be put back: {why}");
                    let _ = notes.change_of(&bundle, |note| (note.stage, note.by) = (Stage::Begun, by));
                    let _ = RISES.set((notes, bundle, by));
                }
            }
        }
        Ok(Start::Known) => {}
        Err(why) => {
            eprintln!("moonship: {why}");
            let _ = RISES.set((notes, bundle, by));
            LATE.store(true, Ordering::Release);
        }
    }
}

/// Nothing could be written as this App began, as on a full disk or in a folder
/// that was shut. Its start, and how far it came meanwhile, is noted once that
/// can be: whoever began it waits to read it, and takes one that says nothing
/// for one that hangs. Not before its window hears something: as it begins,
/// there is to be no other thread (`sys::prepare_desktop`).
fn begins_late() {
    std::thread::spawn(|| {
        let Some((notes, place, by)) = RISES.get() else { return };
        let noted = || {
            if notes.starts(place, *by)? == Start::Falls {
                // It did not. One that gave its place back stays so.
                notes.change_of(place, |note| {
                    if note.stage != Stage::Fell {
                        (note.stage, note.by) = (Stage::Begun, *by);
                    }
                })?;
            }
            let seen = SEEN.load(Ordering::Acquire);
            if seen & LEFT != 0 {
                notes.leaves(place, *by)?;
            }
            notes.reaches(place, *by, stage(seen))
        };
        while noted().is_err() {
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

/// Whether this is an App of a version that has not come up yet.
pub fn rises() -> bool {
    RISES.get().is_some()
}

fn core_begins() {
    let Some((notes, own)) = Notes::here().zip(own_program()) else { return };
    let Some(note) = notes.all().ok().and_then(|all| all.into_iter().find(|note| program_in(&note.aside) == own)) else { return };
    // Whoever put the new one there has it until the Core that was asked to go
    // on as it is gone.
    let back = Lock::within(&note.place, Duration::from_secs(10)).and_then(|held| {
        let _ = notes.keep_fell(note.version);
        notes.give_back(&held, &note.place, note.version)
    });
    match back {
        Ok(_) => {
            use std::os::unix::process::CommandExt;
            let e = Command::new(program_in(&note.place)).arg("core").exec();
            eprintln!("moonship: the Core cannot go on from its place: {e}");
        }
        Err(why) => eprintln!("moonship: the Core goes on from {}: {why}", note.aside.display()),
    }
}

fn own_program() -> Option<PathBuf> {
    crate::beside::own().ok()?.canonicalize().ok()
}

/// How far this App is, by what was `seen` of it.
fn stage(seen: u8) -> Stage {
    match seen & ANSWERED {
        0 => Stage::Begun,
        _ if seen & DREW != 0 => Stage::Up,
        _ if seen & TURNED != 0 => Stage::Runs,
        _ => Stage::Begun,
    }
}

fn seen(what: u8) {
    if RISES.get().is_none() || SEEN.load(Ordering::Acquire) & what != 0 {
        return;
    }
    let was = SEEN.fetch_or(what, Ordering::AcqRel);
    if LATE.swap(false, Ordering::AcqRel) {
        begins_late();
    }
    let now = stage(was | what);
    if now == stage(was) {
        return;
    }
    // Written again until it is: whoever began this App waits to read it.
    std::thread::spawn(move || {
        let Some((notes, place, by)) = RISES.get() else { return };
        while notes.reaches(place, *by, now).is_err() {
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

/// The Core told this App its list.
pub fn answered() {
    seen(ANSWERED);
}

/// The window hears what happens.
pub fn turned() {
    seen(TURNED);
}

/// It has drawn. Where `none_begins`, as on a full disk, there is no Core
/// whatever the version: nothing can be told by this start then.
pub fn drew(none_begins: bool) {
    if none_begins && RISES.get().is_some() && SEEN.fetch_or(LEFT, Ordering::AcqRel) & LEFT == 0 {
        leaves(false);
    }
    seen(DREW);
}

/// This App quits in good order, or nothing can be told by it. Where its person
/// waited before a window that said that `none_came`, no Core, its start counts
/// as one that ended by itself: it stands there whatever is wrong (ADR-0094),
/// and would be quit and opened again for ever.
pub fn leaves(none_came: bool) {
    let Some((notes, place, by)) = RISES.get() else { return };
    let _ = match stage(SEEN.load(Ordering::Acquire)) {
        Stage::Up => notes.reaches(place, *by, Stage::Up),
        _ if none_came => Ok(()),
        _ => notes.leaves(place, *by),
    };
}

/// The version that gave its place back to this one: told once.
pub fn gave_back() -> Option<Version> {
    GAVE_BACK.lock().unwrap_or_else(PoisonError::into_inner).take()
}

/// That, for a person.
pub fn says_it_fell(fell: Version) -> String {
    format!("Moonship {fell} could not start on this computer, so this is Moonship {} again. It does not come by itself a second time.", Version::current())
}

/// Whether `version` may come by itself: one that is later than what fell here,
/// and none while it is not to be read what did.
pub fn may_come(version: Version) -> bool {
    Notes::here().is_none_or(|notes| notes.fell().is_ok_and(|fell| fell.is_none_or(|fell| version > fell)))
}

/// Whether `version` could not start here.
pub(super) fn fell(version: Version) -> bool {
    Notes::here().is_some_and(|notes| notes.fell().is_ok_and(|fell| fell == Some(version)))
}

/// The version that was set aside for what `program` is now, for the Keeper. A
/// Core that goes on as another notes its own program for that (ADR-0092), and
/// there is none where no Core ran, or where all ended before it was asked to go
/// on.
pub fn set_aside(program: &Path) -> Option<Before> {
    Notes::here()?.set_aside(&program.canonicalize().ok()?)
}

/// Keeps why the Core did not go on as what `program` is now, for who asks
/// later; nothing once it did.
pub(super) fn keep_why(program: &Path, why: &str) {
    let Some(notes) = Notes::here() else { return };
    let of = |note: &Note| program_in(&note.place) == program;
    if notes.all().is_ok_and(|all| all.iter().any(|note| of(note) && note.why != why)) {
        let _ = notes.change(|notes| notes.iter_mut().filter(|note| of(note)).for_each(|note| note.why = why.to_owned()));
    }
}

/// Why that was, where it is known.
pub fn why_it_waits(program: &Path) -> Option<String> {
    let all = Notes::here()?.all().ok()?;
    all.into_iter().find(|note| program_in(&note.place) == program).map(|note| note.why).filter(|why| !why.is_empty())
}

/// The program to open the App in `bundle` with: the one that was set aside
/// while the one in its place has not come up, as of that one it is known that
/// it runs here.
pub fn opener(bundle: &Path) -> PathBuf {
    let aside = Notes::here().and_then(|notes| notes.of(bundle).ok()?).filter(|note| note.stage != Stage::Up).map(|note| program_in(&note.aside));
    aside.filter(|program| program.is_file()).unwrap_or_else(|| program_in(bundle))
}

/// Whether this process is the one that was set aside for what is in `bundle`.
#[cfg(target_os = "linux")]
pub(super) fn is_aside_of(bundle: &Path) -> bool {
    let (Some(notes), Some(own)) = (Notes::here(), own_program()) else { return false };
    notes.of(bundle).ok().flatten().is_some_and(|note| program_in(&note.aside) == own)
}

/// How long an App that could not be opened rests before it is asked for again.
/// The system may lack something for a moment, or begin anew what opens it: that
/// says nothing of the version. And no oftener, as a Mac may tell a person of
/// each.
const AGAIN: [Duration; 3] = [Duration::from_millis(500), Duration::from_secs(2), Duration::from_secs(5)];

fn opened(open: &impl Fn() -> Result<Option<Child>, String>) -> Result<Option<Child>, String> {
    for rest in AGAIN {
        match open() {
            Err(why) => eprintln!("moonship: the App could not be opened, and is asked for once more: {why}"),
            opened => return opened,
        }
        std::thread::sleep(rest);
    }
    open()
}

/// Opens the App in `bundle` by `open`. Where that is a version that has not
/// come up yet, this stays until it has, and puts the one before in its place
/// and opens that where it does not within a minute.
pub(super) fn opens(bundle: &Path, open: impl Fn() -> Result<Option<Child>, String>) -> Result<(), String> {
    let Some((notes, note)) = Notes::here().and_then(|notes| Some((notes.clone(), notes.of(bundle).ok()??))) else { return opened(&open).map(drop) };
    if note.stage == Stage::Fell {
        // The App gave the place back by itself: the Core goes on as that one
        // too, if it can.
        super::taken::take_on(None, &program_in(bundle), note.before);
        return opened(&open).map(drop);
    }
    if note.stage == Stage::Up {
        return opened(&open).map(drop);
    }
    let _ = notes.change_of(bundle, |note| (note.stage, note.by) = (Stage::Waits, (0, 0)));
    let came = opened(&open).and_then(|child| comes_up(&notes, bundle, &note, child));
    let Err(why) = came else { return Ok(()) };
    eprintln!("moonship: Moonship {} did not come up: {why}", note.version);
    let _ = notes.keep_fell(note.version);
    let back = Lock::at(bundle).and_then(|held| {
        // Another one may have been put there meanwhile.
        if !notes.of(bundle)?.is_some_and(|now| now.version == note.version && now.stage < Stage::Up) {
            return Ok(None);
        }
        notes.give_back(&held, bundle, note.version).map(Some)
    });
    match back {
        Ok(Some(before)) => {
            eprintln!("moonship: Moonship {before} is in its place again");
            super::taken::take_on(None, &program_in(bundle), before);
        }
        Ok(None) => {}
        Err(why) => eprintln!("moonship: the version before cannot be put back: {why}"),
    }
    opened(&open).map(drop)
}

/// Waits until the App that was begun in `bundle` has come up, or nothing more
/// is to be known of it. An error where it ended before, or hangs: then it is
/// ended. Its note was `before`, which is there still where nothing can be
/// written.
fn comes_up(notes: &Notes, bundle: &Path, before: &Note, mut child: Option<Child>) -> Result<(), String> {
    let (version, until) = (before.version, Instant::now() + minute());
    loop {
        let note = match notes.of(bundle) {
            // It was settled, or is another by now, or gave itself up.
            Ok(None) => return Ok(()),
            Ok(Some(note)) if note.version != version || matches!(note.stage, Stage::Left | Stage::Up | Stage::Fell) => return Ok(()),
            Ok(note) => note,
            Err(_) => None,
        };
        let ended = child.as_mut().is_some_and(|child| child.try_wait().is_ok_and(|ended| ended.is_some()));
        let begun = note.as_ref().is_some_and(|note| note.by.0 > 0 && note.by != before.by);
        if note.as_ref().is_some_and(|note| if begun { !note.lives() } else { ended }) {
            return Err("it ended".into());
        }
        if Instant::now() > until {
            // It could not say that it is up either where nothing can be
            // written, as on a full disk: then it is left as it is.
            let Some(note) = note.filter(|note| note.stage != Stage::Runs && notes.keep_fell(version).is_ok()) else { return Ok(()) };
            end(if begun { note.by.0 } else { 0 }, child);
            return Err("it hung, and was ended".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Ends a process that hangs, and waits until it is gone.
fn end(pid: sys::Pid, mut child: Option<Child>) {
    let Some(pid) = Some(pid).filter(|pid| *pid > 0).or_else(|| child.as_ref().map(|child| child.id() as sys::Pid)) else { return };
    for signal in [sys::SIGTERM, sys::SIGKILL] {
        let _ = sys::signal_process(pid, signal);
        let until = Instant::now() + Duration::from_secs(2);
        while Instant::now() < until {
            let collected = child.as_mut().is_some_and(|child| child.try_wait().is_ok_and(|ended| ended.is_some()));
            if collected || sys::signal_process(pid, 0).is_err() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// Whether there can be something to do about notes that say `all`, by what
/// they said as there was nothing yet, and for how many looks that is so. It can
/// take days until somebody opens the App: until then a file is read once a
/// minute, and a program begun once an hour.
fn worth_a_look(all: &[Note], waited: &mut Option<(Vec<Note>, u32)>) -> bool {
    match waited {
        Some((said, looks)) if *looks < 60 && *said == all => {
            *looks += 1;
            false
        }
        _ => true,
    }
}

/// In a Core: looks after the notes of its program once it has served for a
/// minute, which it is asked whether it does, and then for as long as an App of
/// it has not come up.
pub fn look_after() {
    let _ = std::thread::Builder::new().name("way-back".into()).spawn(|| {
        let Some((notes, own)) = Notes::here().zip(own_program()) else { return };
        let mut waited = None;
        loop {
            std::thread::sleep(minute());
            // What cannot be read now is asked for again.
            let Ok(all) = notes.all() else { continue };
            if all.is_empty() && notes.fell().is_ok_and(|fell| fell.is_none()) {
                return;
            }
            if !worth_a_look(&all, &mut waited) {
                continue;
            }
            if super::taken::runs(&own).is_ok_and(|runs| runs == Some(Version::current())) {
                match notes.settle(&own) {
                    // By what they said before that: an App may have come up
                    // meanwhile.
                    Ok(true) => waited = Some((all, 0)),
                    Ok(false) => return,
                    Err(why) => eprintln!("moonship: {why}"),
                }
            }
        }
    });
}

#[cfg(test)]
mod tests;

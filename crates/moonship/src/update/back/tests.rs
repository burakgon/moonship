use super::*;
use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::AtomicU32;

const OLD: Version = Version::new(0, 1, 0);
const NEXT: Version = Version::new(99, 0, 0);
const LATER: Version = Version::new(99, 0, 1);
/// A process that is not there.
const GONE: (sys::Pid, u64) = (sys::Pid::MAX - 1, 1);

/// A folder that Moonship stands in, as an app or a package where it is
/// `whole`, and else as a program alone, with a state folder of its own.
struct Lab {
    dir: PathBuf,
    place: PathBuf,
    whole: bool,
    notes: Notes,
}

impl Lab {
    fn new(whole: bool, version: Version) -> Lab {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("ms-back-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(dir.join("bin")).unwrap();
        let dir = dir.canonicalize().unwrap();
        let place = dir.join("bin").join(if whole && cfg!(target_os = "macos") { "Moonship.app" } else { "moonship" });
        let lab = Lab { notes: Notes::at(&dir.join("state/restore")), dir, place, whole };
        lab.make(&lab.place, version);
        lab
    }

    /// Makes one at `at` whose program says `version`.
    fn make(&self, at: &Path, version: Version) {
        let program = if self.whole { at.join(PROGRAM) } else { at.to_owned() };
        fs::create_dir_all(program.parent().unwrap()).unwrap();
        fs::write(&program, format!("#!/bin/sh\necho Moonship {version}\n")).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn puts(&self, version: Version) -> Result<(), String> {
        let new = self.dir.join("bin/new.1");
        self.make(&new, version);
        let put = self.notes.put(&Lock::at(&self.place).unwrap(), &new, &self.place, version);
        let _ = fs::remove_dir_all(&new);
        let _ = fs::remove_file(&new);
        put
    }

    fn note(&self) -> Option<Note> {
        self.notes.of(&self.place).unwrap()
    }

    fn stands(&self) -> Version {
        says(&program_in(&self.place)).unwrap()
    }

    /// The versions that were set aside, by what they say they are.
    fn aside(&self) -> Vec<Version> {
        let beside = fs::read_dir(self.dir.join("bin")).unwrap().map(|entry| entry.unwrap().path());
        let beside = beside.filter(|path| *path != self.place && !path.file_name().unwrap().to_string_lossy().starts_with('.'));
        let mut said: Vec<Version> = beside.map(|path| says(&program_in(&path)).unwrap()).collect();
        said.sort();
        said
    }

    fn start(&self) -> Start {
        self.notes.starts(&self.place, GONE).unwrap()
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// A system writes what is new half a minute later, and a power cut before that
/// leaves names with nothing in them.
#[test]
fn a_new_version_is_on_the_disk_before_it_has_the_name_by_which_it_takes_the_place() {
    for whole in [true, false] {
        let lab = Lab::new(whole, OLD);
        let named = format!("rename {}", free_aside(&lab.place, OLD).file_name().unwrap().to_str().unwrap());
        restore::steps::taken();
        lab.puts(NEXT).unwrap();
        let took = restore::steps::taken();
        let at = |step: &str| took.iter().position(|took| took == step).unwrap_or_else(|| panic!("no {step:?} in {took:?}"));
        let named = at(&named);
        for part in ["flush moonship", "flush new.1"].iter().skip(usize::from(!whole)) {
            assert!(at(part) < named, "{took:?}");
        }
        assert!(took[named..].contains(&"flush bin".to_owned()), "{took:?}");
    }
}

#[test]
fn a_version_takes_its_place_and_the_one_before_stays_whole_beside_it() {
    for whole in [true, false] {
        let lab = Lab::new(whole, OLD);
        lab.puts(NEXT).unwrap();
        assert_eq!((lab.stands(), lab.aside()), (NEXT, vec![OLD]));
        let note = lab.note().unwrap();
        assert_eq!((note.version, note.before, note.stage, note.starts), (NEXT, OLD, Stage::Waits, 0));
        let name = note.aside.file_name().unwrap().to_str().unwrap();
        assert_eq!(name, if whole && cfg!(target_os = "macos") { "Moonship 0.1.0 (before the update).bundle" } else { "moonship-0.1.0" });
        // By that name, and by no other, it is known again.
        assert!(was_set_aside(&program_in(&note.aside), &program_in(&lab.place)));
        assert!(!was_set_aside(&program_in(&lab.place), &program_in(&lab.place)) && !was_set_aside(&lab.dir.join("bin/moonship-old"), &program_in(&lab.place)));
        // The Keeper of what is in the place finds it, and no other one does.
        let found = Before { version: "0.1.0".into(), program: program_in(&note.aside) };
        assert_eq!((lab.notes.set_aside(&program_in(&lab.place)), lab.notes.set_aside(&found.program)), (Some(found), None));
        // A server's version is told beside its folder too.
        assert_eq!(fs::read_to_string(lab.dir.join("VERSION")).ok().as_deref(), (!whole).then_some("99.0.0\n"));
        note.clear();
        assert_eq!(lab.notes.set_aside(&program_in(&lab.place)), None);
    }
}

#[test]
fn nothing_comes_over_a_newer_one_and_what_does_not_run_here_gets_no_place() {
    for whole in [true, false] {
        let lab = Lab::new(whole, NEXT);
        let why = lab.puts(OLD).unwrap_err();
        assert!(why.contains("99.0.0 is there, which is newer than 0.1.0"), "{why}");
        let new = lab.dir.join("bin/new.1");
        lab.make(&new, NEXT);
        let held = Lock::at(&lab.place).unwrap();
        let why = lab.notes.put(&held, &new, &lab.place, LATER).unwrap_err();
        assert!(why.contains("says that it is 99.0.0"), "{why}");
        fs::write(program_in(&new), "#!/bin/sh\necho it needs a newer system >&2\nexit 1\n").unwrap();
        let why = lab.notes.put(&held, &new, &lab.place, LATER).unwrap_err();
        assert!(why.contains("it needs a newer system"), "{why}");
        assert_eq!((lab.stands(), lab.note()), (NEXT, None));
    }
}

/// A person's app never had a window of 99.0.0, and then 99.0.1 comes: what
/// opened here is still what it goes back to.
#[test]
fn what_has_not_come_up_itself_is_no_way_back() {
    for whole in [true, false] {
        let lab = Lab::new(whole, OLD);
        lab.puts(NEXT).unwrap();
        lab.puts(LATER).unwrap();
        assert_eq!((lab.stands(), lab.aside()), (LATER, vec![OLD]));
        assert_eq!(lab.note().map(|note| (note.version, note.before)), Some((LATER, OLD)));
        // One that has, is; also where that was only a Core, with nobody at a
        // window.
        for stage in [Stage::Up, Stage::Serves] {
            let lab = Lab::new(whole, OLD);
            lab.puts(NEXT).unwrap();
            lab.notes.change_of(&lab.place, |note| note.stage = stage).unwrap();
            lab.puts(LATER).unwrap();
            assert_eq!((lab.stands(), lab.aside()), (LATER, vec![NEXT]));
        }
    }
}

#[test]
fn the_third_start_that_none_came_up_of_gives_the_place_back() {
    let me = Version::current();
    for whole in [true, false] {
        let lab = Lab::new(whole, OLD);
        lab.puts(me).unwrap();
        assert_eq!((lab.start(), lab.start(), lab.start()), (Start::Counted, Start::Counted, Start::Falls));
        let held = Lock::at(&lab.place).unwrap();
        assert_eq!(lab.notes.give_back(&held, &lab.place, me), Ok(OLD));
        assert_eq!((lab.stands(), lab.aside()), (OLD, vec![]));
        // For the one before to tell it, and for what comes by itself.
        assert_eq!((lab.note().unwrap().stage, lab.notes.fell()), (Stage::Fell, Ok(Some(me))));
    }
}

#[test]
fn only_starts_that_did_not_come_up_are_counted() {
    let lab = Lab::new(true, OLD);
    lab.puts(Version::current()).unwrap();
    // It quit in good order before it was to be seen, as where the person was
    // quick, or cannot be told by, as on a full disk.
    for _ in 0..4 {
        assert_eq!(lab.start(), Start::Counted);
        lab.notes.leaves(&lab.place, GONE).unwrap();
    }
    // A second process, for an address that is opened, while the first is there.
    let this = this_process();
    assert_eq!(lab.notes.starts(&lab.place, this).unwrap(), Start::Counted);
    assert_eq!((lab.start(), lab.start(), lab.start()), (Start::Known, Start::Known, Start::Known));
    lab.notes.reaches(&lab.place, this, Stage::Up).unwrap();
    // It does not go back from there, and another process does not speak for it.
    lab.notes.reaches(&lab.place, this, Stage::Runs).unwrap();
    lab.notes.leaves(&lab.place, this).unwrap();
    assert_eq!((lab.start(), lab.note().unwrap().stage), (Start::Known, Stage::Up));
}

/// A window draws nothing while the screen is off: it has not come up then, and
/// has not failed. The power goes off below it, time and again.
#[test]
fn an_app_that_ran_without_a_screen_and_went_with_the_computer_says_nothing_against_its_version() {
    let lab = Lab::new(true, OLD);
    lab.puts(Version::current()).unwrap();
    let before = (GONE.0, sys::booted_at().unwrap() - 1);
    for _ in 0..4 {
        assert_eq!(lab.notes.starts(&lab.place, before).unwrap(), Start::Counted);
        lab.notes.reaches(&lab.place, before, Stage::Runs).unwrap();
    }
    // One that hung as it opened counts, whatever ended it: its person may have
    // started the computer anew for that.
    assert_eq!(lab.notes.starts(&lab.place, before).unwrap(), Start::Counted);
    assert_eq!(lab.notes.starts(&lab.place, before).unwrap(), Start::Counted);
    assert_eq!(lab.start(), Start::Falls);
}

/// The same that ended by itself, or that somebody had to end, does count.
#[test]
fn an_app_that_ran_and_ended_while_the_computer_went_on_counts() {
    let lab = Lab::new(true, OLD);
    lab.puts(Version::current()).unwrap();
    let since = (GONE.0, sys::booted_at().unwrap() + 1);
    for start in [Start::Counted, Start::Counted, Start::Falls] {
        assert_eq!(lab.notes.starts(&lab.place, since).unwrap(), start);
        lab.notes.reaches(&lab.place, since, Stage::Runs).unwrap();
    }
}

/// The Keeper found that no Core of it comes up: the App does not wait for a
/// third start then.
#[test]
fn an_app_whose_version_is_known_to_fall_gives_its_place_back_at_once() {
    let me = Version::current();
    let lab = Lab::new(true, OLD);
    lab.puts(me).unwrap();
    lab.notes.keep_fell(me).unwrap();
    assert_eq!(lab.start(), Start::Falls);
    // One that a person brings again is tried again.
    lab.puts(me).unwrap();
    assert_eq!((lab.notes.fell(), lab.start()), (Ok(None), Start::Counted));
}

#[test]
fn what_was_set_aside_goes_once_the_new_one_has_come_up_and_not_before() {
    let me = Version::current();
    // A server has no window: that its Core serves is all there is to see.
    let lab = Lab::new(false, OLD);
    lab.puts(me).unwrap();
    assert_eq!((lab.notes.settle(&lab.place), lab.aside(), lab.note()), (Ok(false), vec![], None));

    let lab = Lab::new(true, OLD);
    let program = program_in(&lab.place);
    lab.puts(me).unwrap();
    lab.notes.keep_fell(OLD).unwrap();
    for stage in [Stage::Waits, Stage::Begun, Stage::Runs] {
        lab.notes.change_of(&lab.place, |note| note.stage = stage).unwrap();
        assert_eq!((lab.notes.settle(&program), lab.aside()), (Ok(true), vec![OLD]));
        assert_eq!(lab.note().unwrap().stage, stage.max(Stage::Serves));
    }
    lab.notes.change_of(&lab.place, |note| note.stage = Stage::Up).unwrap();
    // While another one installs, nothing is taken away.
    let held = Lock::at(&lab.place).unwrap();
    assert_eq!((lab.notes.settle(&program), lab.aside()), (Ok(true), vec![OLD]));
    drop(held);
    assert_eq!((lab.notes.settle(&program), lab.aside(), lab.note(), lab.notes.fell()), (Ok(false), vec![], None, Ok(None)));
}

#[test]
fn while_nobody_opens_the_app_its_program_is_begun_once_an_hour_and_not_once_a_minute() {
    let lab = Lab::new(true, OLD);
    lab.puts(NEXT).unwrap();
    let said = || lab.notes.all().unwrap();
    let (mut waited, mut begun) = (None, 0);
    for _minute in 0..170 {
        if worth_a_look(&said(), &mut waited) {
            (waited, begun) = (Some((said(), 0)), begun + 1);
        }
    }
    assert_eq!(begun, 3);
    // And at once where something is new.
    assert!(!worth_a_look(&said(), &mut waited));
    assert_eq!(lab.start(), Start::Counted);
    assert!(worth_a_look(&said(), &mut waited));
}

/// The Core refused to go on as it: what it runs is what was set aside.
#[test]
fn a_core_of_the_version_before_leaves_what_was_set_aside_alone() {
    let lab = Lab::new(false, Version::current());
    lab.puts(NEXT).unwrap();
    assert_eq!((lab.notes.settle(&lab.place), lab.aside()), (Ok(false), vec![Version::current()]));
}

/// A computer that lost its power between the note and the one step: the new
/// one lies there under the other's name, and nobody needs it.
#[test]
fn an_update_that_was_cut_off_before_its_step_leaves_nothing_behind() {
    let me = Version::current();
    let lab = Lab::new(true, me);
    lab.puts(NEXT).unwrap();
    let aside = lab.note().unwrap().aside;
    sys::exchange_paths(&lab.place, &aside).unwrap();
    assert_eq!((lab.stands(), lab.aside()), (me, vec![NEXT]));
    assert!(matches!(lab.start(), Start::Before(_)));
    assert_eq!((lab.notes.settle(&program_in(&lab.place)), lab.aside(), lab.note()), (Ok(false), vec![], None));
}

/// What was cut off on its way lies there under a name that says nothing to a
/// person, and is as large as a Moonship.
#[test]
fn what_an_update_that_was_cut_off_days_ago_left_goes_with_the_next_one() {
    let today = [".moonship-update-73", "new.73"];
    // What stays is of today, or nobody knows whose. Beside an app, which can
    // stand in any folder, that is so of what is called `new.72` too.
    let app = (true, vec![".moonship-update-71", ".moonship-0123456789abcdef"], vec![today[0], "new.72", "new.txt", ".moonship-notes", ".moonship-0123", "moonship-old"]);
    let alone = (false, vec!["new.72"], vec![today[1], "new.txt", ".moonship-update-71", ".moonship-0123456789abcdef", "moonship-old"]);
    for (whole, old, stay) in [app, alone] {
        let lab = Lab::new(whole, OLD);
        let bin = lab.dir.join("bin");
        for name in old.iter().chain(&stay) {
            fs::create_dir(bin.join(name)).unwrap();
            fs::write(bin.join(name).join("part"), "half").unwrap();
            if !today.contains(name) {
                let two_days_ago = std::time::SystemTime::now() - Duration::from_secs(48 * 60 * 60);
                fs::File::open(bin.join(name)).unwrap().set_modified(two_days_ago).unwrap();
            }
        }
        lab.puts(NEXT).unwrap();
        let there = |name: &&&str| bin.join(name).exists();
        assert_eq!((old.iter().filter(there).collect::<Vec<_>>(), stay.iter().filter(|name| !there(name)).collect::<Vec<_>>()), (vec![], vec![]), "whole: {whole}");
        for name in stay {
            fs::remove_dir_all(bin.join(name)).unwrap();
        }
        assert_eq!((lab.stands(), lab.aside()), (NEXT, vec![OLD]));
    }
}

#[test]
fn a_disk_that_cannot_exchange_two_files_has_a_program_in_its_place_all_the_same() {
    let lab = Lab::new(false, OLD);
    let aside = lab.dir.join("bin/moonship-0.1.0");
    lab.make(&aside, NEXT);
    by_a_second_name(&lab.place, &aside).unwrap();
    assert_eq!((lab.stands(), lab.aside()), (NEXT, vec![OLD]));
}

#[test]
fn a_note_that_nobody_can_read_lets_nothing_be_installed_or_taken_away() {
    let lab = Lab::new(true, OLD);
    lab.puts(Version::current()).unwrap();
    let file = lab.notes.0.path().to_owned();
    let held = fs::read(&file).unwrap();
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    assert!(lab.puts(NEXT).is_err() && lab.notes.settle(&program_in(&lab.place)).is_err());
    assert_eq!((lab.stands(), lab.aside()), (Version::current(), vec![OLD]));
    // The next start of a Core has it make way for a file.
    crate::store::whose::ready(&file.with_file_name("restore"));
    fs::write(&file, held).unwrap();
    lab.puts(NEXT).unwrap();
}

#[test]
fn a_note_reads_as_it_was_written_and_one_that_does_not_costs_no_other() {
    let note = Note { place: "/a/Moonship.app".into(), version: NEXT, before: OLD, aside: "/a/b".into(), stage: Stage::Runs, starts: 2, by: (71, 1_799_000_000_123), why: "the “disk” is full".into() };
    let text = J::obj().with("places", vec![J::obj().with("place", "here"), note.json().with("later", 1_u64)]).with("more", true).text();
    assert_eq!(Notes::parse(text.as_bytes()), Some(vec![note]));
    assert_eq!((Notes::parse(b"{}"), Notes::parse(b"")), (None, None));
}

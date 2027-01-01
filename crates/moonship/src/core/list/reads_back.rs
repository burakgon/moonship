//! What a person put away and muted, and their notifications, as the next
//! Core reads them where a file could not be read, was cut short by a power
//! cut, or is a later version's.
use super::*;
use crate::notifications::New;
use crate::rows::Stands;
use std::path::Path;

const OWNER: restore::Owner = (7, 7);

/// Runs `body` in a process of its own, whose state folder, home and runtime
/// folder are this test's alone: what finds its files by the environment is
/// then tried as it is.
fn apart(module: &str, name: &str, body: impl FnOnce(&Path)) {
    const LAB: &str = "MOONSHIP_TEST_LAB";
    if let Some(lab) = std::env::var_os(LAB) {
        return body(Path::new(&lab));
    }
    let lab = std::env::temp_dir().join(format!("moonship-list-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&lab);
    for folder in ["state", "home", "run"] {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(lab.join(folder)).unwrap();
    }
    let lab = lab.canonicalize().unwrap();
    let test = format!("{}::{name}", module.split_once("::").unwrap().1);
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &test, "--nocapture", "--test-threads=1"])
        .env(LAB, &lab)
        .env("HOME", lab.join("home"))
        .env("MOONSHIP_RESTORE", lab.join("state/restore"))
        .env("MOONSHIP_RUNTIME_DIR", lab.join("run"))
        .env("MOONSHIP_SETTINGS", lab.join("state/settings"))
        .env_remove("XDG_STATE_HOME")
        .output()
        .unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let _ = std::fs::remove_dir_all(&lab);
    assert!(out.status.success() && said.contains("1 passed"), "{said}");
}

/// Has nobody read `file` while `body` runs, as where too many files are
/// open, or a disk is not awake yet.
fn unread_for_a_moment<A>(file: &Path, body: impl FnOnce() -> A) -> A {
    use std::os::unix::fs::PermissionsExt;
    let mode = |mode: u32| std::fs::set_permissions(file, std::fs::Permissions::from_mode(mode)).unwrap();
    mode(0o000);
    let said = body();
    mode(0o600);
    said
}

/// A small generator, so that a run that fell can be had again.
struct Dice(pub u64);

impl Dice {
    pub fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % sides
    }

    pub fn of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.roll(all.len())]
    }
}

/// Names, folders and words as people and programs give them.
const ODD: [&str; 20] = ["Orbit", "orbit", "ORBIT", "çalışma", "İstanbul", "a\u{301}", "á", "🚀", "👩‍👩‍👧‍👦", "-rf", "\"quoted\"", "back\\slash", "a\tb", "two\nlines", "\u{202e}x", "\u{1}", "\u{2028}", "a 'b' $HOME `c`", "</script>", "ß=SS"];

fn row(n: u32) -> Row {
    Row::Workspace(format!("{n:032x}"))
}

/// A person archived one piece of work, marked another as Done, muted a third
/// and has a notification.
fn kept() -> List {
    let mut list = List::load(OWNER);
    list.rows.put(row(1), Put::Archived, Why::Person, 100);
    list.rows.put(row(2), Put::Done, Why::Person, 100);
    list.rows.mute(row(3), true);
    list.notices.post(New::new(crate::notifications::Kind::Asks, "Claude asks"), "orbit".into(), false, 100);
    list.write();
    assert_eq!(says(&List::load(OWNER)), (true, true, true, 1));
    list
}

fn says(list: &List) -> (bool, bool, bool, usize) {
    (list.rows.mark(&row(1)).is_some(), list.rows.mark(&row(2)).is_some(), list.rows.muted(&row(3)), list.notices.unread())
}

/// What any Core does in its first minutes: something is looked at, and an
/// agent ends.
fn goes_on(list: &mut List) {
    list.rows.put(row(9), Put::Done, Why::Merged, 200);
    list.notices.post(New::new(crate::notifications::Kind::Done, "Codex finished"), "notes".into(), false, 200);
    list.write();
}

#[test]
fn what_a_person_put_away_outlives_a_moment_in_which_it_could_not_be_read() {
    apart(module_path!(), "what_a_person_put_away_outlives_a_moment_in_which_it_could_not_be_read", |_| {
        kept();
        let (rows, notices) = (Rows::path().unwrap(), Notices::path().unwrap());
        let mut list = unread_for_a_moment(&rows, || unread_for_a_moment(&notices, || List::load(OWNER)));
        goes_on(&mut list);
        let next = List::load(OWNER);
        assert_eq!(says(&next), (true, true, true, 2), "archived, done, muted, unread notifications");
    });
}

/// The state folder comes a moment after the Core.
#[test]
fn what_a_person_put_away_outlives_a_state_folder_that_comes_late() {
    apart(module_path!(), "what_a_person_put_away_outlives_a_state_folder_that_comes_late", |lab| {
        kept();
        let (state, away) = (lab.join("state"), lab.join("away"));
        std::fs::rename(&state, &away).unwrap();
        let mut list = List::load(OWNER);
        std::fs::rename(&away, &state).unwrap();
        goes_on(&mut list);
        assert_eq!(says(&List::load(OWNER)), (true, true, true, 2), "archived, done, muted, unread notifications");
    });
}

/// The power went as the files were written: they have their length, and the
/// end of each never came to the disk.
#[test]
fn a_power_cut_costs_no_more_than_the_last_change_of_what_was_put_away() {
    apart(module_path!(), "a_power_cut_costs_no_more_than_the_last_change_of_what_was_put_away", |_| {
        let mut list = kept();
        let files = [Rows::path().unwrap(), Notices::path().unwrap()];
        let sure = |file: &Path| restore::beside(file, restore::FLUSHED);
        let flusher = restore::Flusher::start(restore::path().unwrap(), || {}).unwrap();
        assert!(crate::patience::comes(|| files.iter().all(|file| sure(file).exists())));
        drop(flusher);
        goes_on(&mut list);
        for file in files {
            let whole = std::fs::read(&file).unwrap();
            std::fs::write(&file, vec![0; whole.len()]).unwrap();
        }
        let mut next = List::load(OWNER);
        assert_eq!(says(&next), (true, true, true, 1), "archived, done, muted, unread notifications");
        // And so it is kept from then on, with the file as it was beside.
        goes_on(&mut next);
        assert_eq!(says(&List::load(OWNER)), (true, true, true, 2));
        assert!(restore::beside(&Rows::path().unwrap(), ".aside-1").exists());
    });
}

/// A later Moonship has one more reason to mark a row as Done. This one runs
/// again, as a command of before or after going back to it.
#[test]
fn a_mark_of_a_later_version_costs_that_mark_alone() {
    let mut rows = Rows::new(OWNER);
    rows.put(row(1), Put::Archived, Why::Person, 100);
    rows.put(row(2), Put::Done, Why::Task, 100);
    rows.mute(row(3), true);
    let mut bytes = rows.encode();
    // The reason of the second, the last of its mark: the next one there is.
    let (mut was, mut later) = (100_u64.to_le_bytes().to_vec(), 100_u64.to_le_bytes().to_vec());
    was.extend(3_u32.to_le_bytes());
    later.extend(4_u32.to_le_bytes());
    let at = bytes.windows(was.len()).position(|part| part == was).unwrap();
    bytes[at..at + later.len()].copy_from_slice(&later);
    let (read, whole) = Rows::decode(&bytes).unwrap();
    assert_eq!((read.mark(&row(1)).is_some(), read.muted(&row(3)), whole), (true, true, false), "archived, muted");
}

/// Everything that is done to rows, in any order and for a long time: what is
/// written reads back, also for the Core of another Keeper, and never outgrows
/// what is read.
#[test]
fn whatever_is_done_to_the_rows_reads_back() {
    let mut dice = Dice(0x0dd5_eed5_1234_5678);
    let mut rows = Rows::new(OWNER);
    rows.begin_times();
    let (mut now, mut most) = (1_800_000_000_u64, 0);
    for step in 1..=60_000_usize {
        now += dice.roll(40) as u64;
        let (id, other) = (1 + dice.roll(80) as u32, 1 + dice.roll(80) as u32);
        let any = if dice.roll(4) == 0 { Row::Terminal(id) } else { row(dice.roll(12_000) as u32) };
        match dice.roll(16) {
            0..=3 => drop(rows.put(any, [Put::Done, Put::Archived, Put::Done, Put::Archived, Put::Snoozed(now + 1 + dice.roll(90_000) as u64)][dice.roll(5)], dice.of(&Why::ALL), now)),
            4 => drop(rows.restore(&any)),
            5 => drop(rows.mute(any, dice.roll(3) > 0)),
            6 => drop(rows.keep(any, dice.roll(3) > 0)),
            7 => drop(rows.stands(id, Stands { draft: dice.roll(2) == 0, agents: dice.roll(3) as u32 })),
            8 => if dice.roll(2) == 0 { rows.cut_off(id) } else { rows.went_on(id) },
            9 | 10 => drop(rows.touch(any, now)),
            11 | 12 => rows.note(Place::Project, &format!("/work/{}/{}", dice.roll(1_500), dice.of(&ODD)), now * dice.roll(2) as u64, now, now),
            13 => rows.note(Place::Workspace, &format!("{:032x}", dice.roll(6_000)), now, 0, now),
            14 => rows.note(Place::Terminal, &id.to_string(), now, now, now),
            _ => match dice.roll(3) {
                0 => rows.goes_on(id, other),
                1 => rows.moved(&format!("/work/{}", dice.roll(1_500)), &format!("/work/moved {step}")),
                _ => drop(rows.wake(now, &std::collections::BTreeSet::from([any]), |_| vec![(Going::Asks, now)])),
            },
        }
        if step % 997 != 0 && step != 60_000 {
            continue;
        }
        let bytes = rows.encode();
        most = most.max(bytes.len());
        assert!(bytes.len() < 4 << 20, "step {step}: {} bytes", bytes.len());
        let (read, whole) = Rows::decode(&bytes).unwrap_or_else(|| panic!("step {step}: does not read"));
        assert!(whole && read.encode() == bytes, "step {step}: reads as another");
        for (row, mark) in rows.marks().filter(|(row, _)| matches!(row, Row::Workspace(_))) {
            assert_eq!(read.mark(row), Some(*mark), "step {step}");
        }
        assert!(crate::json::parse(&rows.json()).is_some(), "step {step}: no JSON");
    }
    assert!(rows.marks().count() > 2_500 && most > 300_000, "{} marks, {most} bytes", rows.marks().count());
}

/// The same of the notifications, of programs as well.
#[test]
fn whatever_is_notified_reads_back() {
    use crate::notifications::{Kind, MOST};
    let mut dice = Dice(0x5eed_0f00_dead_beef);
    let long = "ö".repeat(1_024);
    let mut list = Notices::default();
    for step in 0..6_000_usize {
        let at = 1_800_000_000 + step as u64;
        let id = 1 + dice.roll(40) as u32;
        let number = 1 + dice.roll(step + 1) as u64;
        match dice.roll(9) {
            0..=3 => {
                let new = New::new(dice.of(&Kind::ALL), dice.of(&ODD)).body(if dice.roll(3) == 0 { long.as_str() } else { dice.of(&ODD) }).workspace(format!("{:032x}", dice.roll(90))).terminal(id);
                let new = if dice.roll(3) == 0 { new.key(crate::notifications::program_key(id, dice.of(&ODD))).link("https://x.test/?a=\"b\"") } else { new };
                // As the Core posts its own, or as a command asks for one.
                let new = if dice.roll(2) == 0 { Some(new) } else { New::from_words(&new.words()[1..]) };
                if let Some(new) = new {
                    list.post(new, dice.of(&ODD).to_owned(), dice.roll(4) == 0, at);
                }
            }
            4 => drop(list.mark(number, dice.roll(2) == 0)),
            5 => drop(list.read_where(|notice| notice.terminal == id)),
            6 => drop(list.reword(&crate::notifications::program_key(id, dice.of(&ODD)), dice.of(&ODD).to_owned())),
            7 => list.take_back(&crate::notifications::program_key(id, dice.of(&ODD))),
            _ => list.forget_programs(|terminal| terminal == id),
        }
        if step % 53 != 0 {
            continue;
        }
        let bytes = list.encode(OWNER);
        assert!(bytes.len() < 4 << 20, "step {step}: {} bytes", bytes.len());
        let (read, owner, whole) = Notices::decode(&bytes).unwrap_or_else(|| panic!("step {step}: does not read"));
        assert!(whole && owner == OWNER && read.encode(OWNER) == bytes, "step {step}: reads as another");
        let (_, told) = crate::notifications::parse(&list.json(MOST)).unwrap_or_else(|| panic!("step {step}: no window reads it"));
        assert_eq!(told.len(), list.all().count(), "step {step}");
    }
    assert!(list.all().count() > 150, "{}", list.all().count());
}

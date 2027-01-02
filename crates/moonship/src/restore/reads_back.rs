use super::*;
use crate::layout::{NAME_MAX, Resume, Side, Sidebar};
use crate::rows::{Put, Row, Rows, Told, Why};

const OWNER: Owner = (7, 19);

/// The live layout and the smaller one saved over a boot use the same
/// decoder. A title can change without becoming a name, so compare the
/// bytes of each, not runtime-only fields.
fn round_trip(layout: &Layout, rows: &Rows, step: u64) {
    let live = layout.encode();
    let next = Layout::decode(&live).unwrap_or_else(|| panic!("Keeper at {step}"));
    assert_eq!(next.encode(), live, "Keeper at {step}");
    let saved = encode(OWNER, &layout.restorable(), &[], &Took::new(), &Each::new());
    let back = decode(&saved).unwrap_or_else(|| panic!("restore at {step}"));
    assert_eq!(back.layout, layout.restorable(), "restore at {step}");
    // What does not say all is never what was flushed last.
    assert!(back.whole && Layout::read(&live).is_some_and(|(_, whole)| whole), "restore at {step}");
    let mut sidebar = layout.sidebar();
    sidebar.list = Told::of(rows, step);
    let mut w = Writer::default();
    sidebar.write(w.tag(13));
    let bytes = w.finish();
    let read = Sidebar::read(&mut Reader(&bytes[5..])).unwrap_or_else(|| panic!("Sidebar at {step}"));
    assert_eq!(read.rows, sidebar.rows);
    assert_eq!(read.helpers, sidebar.helpers);
    assert_eq!(read.workspaces, sidebar.workspaces);
    let written = rows.encode();
    let (rows, whole) = Rows::decode(&written).unwrap();
    assert!(rows.encode() == written && whole, "the list at {step}");
}

/// A person's tabs, changed in every way there is, by dice that fall the same
/// way each time.
struct Day {
    layout: Layout,
    rows: Rows,
    next: u32,
    seed: u64,
}

impl Day {
    fn new() -> Day {
        Day { layout: Layout::default(), rows: Rows::new(OWNER), next: 1, seed: 0x720d_b92c_8641_1a63 }
    }

    fn pick(&mut self, n: usize) -> usize {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        self.seed as usize % n
    }

    fn step(&mut self, step: u64) {
        let names = ["", "  tools  ", "読書 🦀", "a\nb", "e\u{301}", &"🌒".repeat(NAME_MAX), &"é".repeat(NAME_MAX + 1)];
        let all = self.layout.terminals();
        let n = all.len();
        if n < 2 || n < 100 && self.pick(8) == 0 {
            let next = self.next;
            if n > 0 && self.pick(3) == 0 {
                let parent = all[self.pick(n)];
                self.layout.add_helper(next, parent);
            } else {
                self.layout.add(next);
            }
            let folder = format!("/lab/work {}", self.pick(8));
            self.layout.set_folder(next, folder);
            self.next += 1;
            return;
        }
        let (a, b) = (all[self.pick(n)], all[self.pick(n)]);
        let side = [Side::Left, Side::Right, Side::Up, Side::Down][self.pick(4)];
        let row = Row::Terminal(a);
        match self.pick(18) {
            0 | 1 => {
                let Day { layout, rows, .. } = self;
                for id in layout.helpers_of(a) { layout.remove(id); }
                layout.remove(a);
                rows.forget(|_| true, |id| layout.contains(id), |_| true);
            }
            2 | 3 => { let _ = self.layout.join(a, b, side); }
            4 => { let to = self.pick(n + 1) + 1; self.layout.move_to(a, to).unwrap() }
            5 => { let to = self.pick(n) + 1; self.layout.tab(a, Some(to)).unwrap() }
            6 => { let share = self.pick(1_000_001) as u32; let _ = self.layout.divide(a, side, share); }
            7 => self.layout.pin(a, !self.layout.is_pinned(a)).unwrap(),
            8 => self.layout.focus(a).unwrap(),
            9 => { let name = names[self.pick(names.len())]; let _ = self.layout.rename(a, name); }
            10 => { let name = names[self.pick(names.len())]; self.layout.call(a, name); }
            11 => { self.rows.put(row, Put::Done, Why::Person, step); }
            12 => { self.rows.restore(&row); }
            13 => { let on = self.pick(2) == 1; self.rows.mute(row, on); }
            14 => self.layout.set_profile(a, "claude@retired".into(), "--verbose".into()),
            // As turn_moves groups the tab and its Helpers in the destination.
            15 => {
                let workspace = format!("{:032x}", self.pick(8));
                for id in std::iter::once(a).chain(self.layout.helpers_of(a)) {
                    self.layout.workspaces.insert(id, workspace.clone());
                }
            }
            16 => {
                let argv = ["claude", "--resume", &format!("{step:08}-0000-4000-8000-000000000000")].map(str::to_owned).to_vec();
                self.layout.set_resume(a, a as i32, Resume { started: step, depth: 1, uid: 501, time: step, argv, cwd: "/lab".into(), folder: String::new() });
            }
            _ => { self.layout.workspaces.remove(&a); }
        }
    }

    /// The bytes of a file as a disk, or a hand, can leave them: behind the
    /// words by which a Keeper knows its own.
    fn damaged(&mut self, whole: &[u8]) -> Vec<u8> {
        const OWN: usize = 17;
        let mut left = whole.to_vec();
        let at = OWN + self.pick(whole.len() - OWN);
        let to = at + 1 + self.pick(whole.len() - at);
        match self.pick(7) {
            0 => left[at..].fill(0),
            1 => left[at..to].fill(0),
            2 => left.truncate(at),
            3 => drop(left.drain(at..to)),
            4 => left.extend_from_within(at..to),
            5 => (0..=self.pick(8)).for_each(|_| { let at = OWN + self.pick(whole.len() - OWN); left[at] ^= 1 << self.pick(8); }),
            _ => (at..to).for_each(|at| left[at] = self.pick(256) as u8),
        }
        left
    }
}

#[test]
fn random_layout_changes_read_back_after_every_step() {
    let mut day = Day::new();
    for step in 1..=3000 {
        day.step(step);
        round_trip(&day.layout, &day.rows, step);
    }
}

/// Whatever a disk made of the file that was written last: every tab that was
/// flushed before it is there, with all that was known of it then.
#[test]
fn no_damage_costs_a_tab_that_was_flushed_or_anything_known_of_it() {
    steps::leave_unflushed();
    let dir = super::tests::folder("any-damage");
    let path = dir.join("restore");
    let of = |layout: &Layout| encode(OWNER, layout, &[], &Took::new(), &Each::new());
    let known = |layout: &Layout, ids: &[u32]| -> Vec<String> {
        let of = |id: u32| format!("{id} {:?} {:?} {:?} {:?} {} {} {}", layout.name(id), layout.folder(id), layout.workspaces.get(&id), layout.resumes(id).collect::<Vec<_>>(), layout.profile(id), layout.extras(id), layout.is_pinned(id));
        ids.iter().map(|id| of(*id)).collect()
    };
    let (mut day, mut damaged, mut since) = (Day::new(), 0, 0);
    for step in 1..=6000 {
        day.step(step);
        let flushed = day.layout.restorable();
        let more = day.pick(4);
        (0..more).for_each(|_| day.step(step));
        let left = { let now = of(&day.layout.restorable()); day.damaged(&now) };
        if says_all(&left) {
            continue;
        }
        write(&path, &of(&flushed)).unwrap();
        flush(&path, says_all).unwrap();
        write(&path, &left).unwrap();
        let Found::Saved(saved) = look(&path) else { panic!("nothing at {step}: {left:?}") };
        let ids = flushed.terminals();
        assert_eq!(known(&saved.layout, &ids), known(&flushed, &ids), "at {step}: {left:?}");
        let came: Vec<u32> = saved.layout.terminals().into_iter().filter(|id| !ids.contains(id)).collect();
        assert!(came.iter().all(|id| saved.layout.tells_of(*id)) && saved.whole == came.is_empty(), "{came:?} at {step}: {left:?}");
        let again = decode(&encode(saved.owner, &saved.layout, &saved.temps, &saved.took, &saved.tried)).unwrap();
        assert!(again.whole && again.layout == saved.layout, "at {step}: {left:?}");
        // The next Core flushes what it finds before it is asked for it.
        flush(&path, says_all).unwrap();
        assert_eq!(look(&path), Found::Saved(saved), "at {step}: {left:?}");
        (damaged, since) = (damaged + 1, since + came.len());
    }
    std::fs::remove_dir_all(dir).unwrap();
    assert!(damaged > 3000 && since > 50, "{damaged} files were damaged, and had {since} tabs that came since");
}

#[test]
fn a_thousand_tabs_with_legal_names_fit_the_file_the_core_reads() {
    let mut layout = Layout::default();
    let rows = Rows::new(OWNER);
    let dir = super::tests::folder("many-names");
    let path = dir.join("restore");
    for id in 1..=1000 {
        layout.add(id);
        layout.set_folder(id, "/lab/a project with a few folders".into());
        layout.rename(id, &"🌒".repeat(NAME_MAX)).unwrap();
        if matches!(id, 100 | 1000) {
            round_trip(&layout, &rows, id as u64);
            let bytes = encode(OWNER, &layout.restorable(), &[], &Took::new(), &Each::new());
            write(&path, &bytes).unwrap();
            flush(&path, says_all).unwrap();
            let restored = read(&path).map(|saved| saved.layout.terminals().len());
            if id == 1000 { std::fs::remove_dir_all(&dir).unwrap(); }
            assert_eq!(restored, Some(id as usize), "{} bytes written, limit {LARGEST}", bytes.len());
        }
    }
}

#[test]
fn a_failed_flush_is_tried_again_even_when_the_tabs_stay_put() {
    use std::os::unix::fs::PermissionsExt;
    use std::fs;

    let dir = super::tests::folder("retry-flush");
    let path = dir.join("restore");
    let mut layout = Layout::default();
    layout.add(1);
    write(&path, &encode(OWNER, &layout, &[], &Took::new(), &Each::new())).unwrap();
    flush(&path, says_all).unwrap();
    layout.add(2);
    let latest = encode(OWNER, &layout, &[], &Took::new(), &Each::new());
    write(&path, &latest).unwrap();

    // The rename succeeded. The new link for the background flush cannot.
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o500)).unwrap();
    let (finished, attempts) = mpsc::channel();
    let flusher = Flusher::start(path.clone(), move || { let _ = finished.send(()); }).unwrap();
    attempts.recv_timeout(FLUSH * 10).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    assert_ne!(fs::read(beside(&path, FLUSHED)).unwrap(), latest);
    let retried = attempts.recv_timeout(FLUSH * 6).is_ok();
    drop(flusher);
    assert_eq!(fs::read(&path).unwrap(), latest);
    // Model the empty primary used in the existing power-cut test. Rename
    // another file over it so the previous inode stays intact.
    write(&path, &[]).unwrap();
    let ids = read(&path).unwrap().layout.terminals();
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(ids, [1, 2], "retried after the folder was writable: {retried}");
}

// Files as versions of before wrote them, word for word and not by what writes
// them now.

const ROW: &str = "0123456789abcdef0123456789abcdef";

/// As 0.25 wrote so many tabs in one Split, each beside or under the one
/// before, so that none can be put in a row with another.
fn split_of_025(tabs: u32) -> Vec<u8> {
    let mut l = Writer::default();
    l.tag(8).u32(1);
    for id in 1..tabs {
        l.u32(if id % 2 == 1 { 1 } else { 2 }).u32(2).u32(0).u32(id).u64(1);
    }
    l.u32(0).u32(tabs);
    for _ in 1..tabs {
        l.u64(1);
    }
    // Pinned, unseen, parents, judged, focus, marks, programs, inferred,
    // fronts, gone, folders, tokens and resumes.
    for _ in 0..13 {
        l.u32(0);
    }
    l.u32(1).u32(1).str("Saved name");
    let mut saved = Writer::default();
    saved.tag(1).u32(42).u64(123).bytes(&l.finish());
    saved.finish()
}

/// Every Split that can be made reads, however deep.
#[test]
fn a_split_of_025_reads_as_deep_as_it_could_be_made() {
    let mut layout = Layout::default();
    layout.add(1);
    layout.rename(1, "Saved name").unwrap();
    for id in 2..=200 {
        layout.add(id);
        if layout.join(id, id - 1, if id % 2 == 0 { Side::Right } else { Side::Down }).is_err() {
            assert!(id > 64, "{id}");
            return;
        }
        let file = split_of_025(id);
        let saved = decode(&file).unwrap();
        assert_eq!((saved.owner, saved.whole, saved.layout.name(1)), ((42, 123), true, "Saved name"));
        assert_eq!(saved.layout.terminals(), (1..=id).collect::<Vec<_>>());
        assert_eq!(decode(&encode((42, 123), &layout, &[], &Took::new(), &Each::new())).unwrap().layout, saved.layout);
    }
}

#[test]
fn an_agent_of_025_comes_back_with_its_profile_its_name_and_its_row() {
    let mut l = Writer::default();
    l.tag(15).u32(1).u32(0).u32(7);
    for _ in 0..10 {
        l.u32(0);
    }
    l.u32(1).u32(7).str("/work/app").u32(0);
    let argv = ["claude".to_owned(), "--resume".into(), "00112233-4455-6677-8899-aabbccddeeff".into()];
    l.u32(1).u32(7).u32(1).u32(87).u64(100).u32(1).u32(501).u64(5).strs(&argv).str("").str("/work/app");
    l.u32(1).u32(7).str("Build");
    // Consultations, active and closed questions, launches.
    l.u32(0).u32(0).u32(0).u32(0);
    l.u32(1).u32(7).str(ROW).u32(0).u32(1).u32(7).str("claude@work").str("");
    let mut saved = Writer::default();
    saved.tag(1).u32(42).u64(123).bytes(&l.finish());
    let Saved { layout, whole, .. } = decode(&saved.finish()).unwrap();
    assert_eq!((whole, layout.name(7), layout.workspaces[&7].as_str(), layout.profile(7)), (true, "Build", ROW, "claude@work"));
    assert_eq!(layout.resumes(7).next().unwrap().argv, argv);
}

#[test]
fn the_list_and_the_notifications_of_029_read() {
    // One workspace put away and muted, last looked at in second 12.
    let mut list = Writer::default();
    list.tag(1).u32(42).u64(123).u32(1).u32(0).str(ROW).u32(2).u64(0).u64(14).u32(0);
    list.u32(1).str(ROW).u32(1).str(ROW).u64(12);
    let (rows, whole) = crate::rows::Rows::decode(&list.finish()).unwrap();
    let row = crate::rows::Row::Workspace(ROW.into());
    assert!(whole && rows.muted(&row) && rows.mark(&row).is_some());
    // Before it was kept which of them a person marked unread.
    let mut bell = Writer::default();
    bell.tag(1).u32(42).u64(123).u64(1).u32(1);
    bell.u64(1).u32(0).str("Finished").str("Result").str(ROW).u32(7).str("").str("").str("").u64(12).u32(0);
    let (notices, owner, whole) = crate::notifications::Notices::decode(&bell.finish()).unwrap();
    assert_eq!((owner, whole, notices.unread()), ((42, 123), true, 1));
    assert_eq!(notices.all().next().unwrap().title, "Finished");
}

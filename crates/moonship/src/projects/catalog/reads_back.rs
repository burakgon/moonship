//! What is kept of the projects, as a person's own doing leaves it, and as the
//! next Core and every client read it again.
use super::super::reads_back::Dice;
use super::temps::tests::{lab, opened};
use super::*;

type Open = BTreeMap<u32, String>;

/// A lab at its real path, as every folder of a row is kept by.
fn place(name: &str) -> PathBuf {
    lab(name).canonicalize().unwrap()
}

fn folder(lab: &Path, name: &str) -> String {
    let at = lab.join(name);
    std::fs::create_dir_all(&at).unwrap();
    at.to_str().unwrap().to_owned()
}

/// As a window, a phone or a command reads what the Core tells of the list.
fn told(catalog: &Catalog, opened: &Open) -> Option<Snapshot> {
    let mut snapshot = catalog.list(opened);
    (snapshot.titles, snapshot.temps) = (true, true);
    let mut w = Writer::default();
    snapshot.write(w.tag(1));
    Snapshot::read(&mut Reader(&w.finish()[5..]))
}

/// Thirty pieces of work a day, each closed when it is done. No list shows
/// closed work, and nothing in a window takes it out of what is kept.
#[test]
fn closed_work_that_no_list_shows_leaves_room_for_new_work() {
    let lab = place("kept-full");
    let orbit = folder(&lab, "orbit");
    let mut catalog = opened(&lab);
    let project = catalog.apply(&["add", &orbit], &Open::new()).map(|_| catalog.data.workspaces[0].id.clone()).unwrap();
    // All but the last day at once.
    let mut data = catalog.data.clone();
    data.workspaces.extend((1..MAX_WORKSPACES - 15).map(|n| Workspace { id: format!("{n:032x}"), folder: orbit.clone(), title: format!("Work {n}"), additional: true, temp: false }));
    catalog.save(data).unwrap();
    let rows: Vec<String> = catalog.data.workspaces.iter().map(|w| w.id.clone()).collect();
    catalog.seen(&rows.iter().map(|id| [id.as_str(), &orbit, &orbit]).collect::<Vec<_>>());
    for n in 1..=30 {
        // As the Core asks it, which knows what is open and what waits.
        let begun = catalog.with_room(&Open::new(), &[&project], || Some(BTreeSet::new()), |catalog, opened| catalog.share(&project, &format!("Today {n}"), None, opened));
        let of = catalog.data.workspaces.len() - 1;
        assert!(begun.is_ok(), "after {of} pieces of closed work, {} days of thirty: {begun:?}", of / 30);
    }
    std::fs::remove_dir_all(lab).unwrap();
}

/// The same for what needs no project at all.
#[test]
fn closed_work_leaves_room_for_work_without_a_project() {
    let lab = place("kept-full-temp");
    let (orbit, notes) = (folder(&lab, "orbit"), folder(&lab, "notes"));
    let mut catalog = opened(&lab);
    catalog.apply(&["add", &orbit], &Open::new()).unwrap();
    let mut data = catalog.data.clone();
    data.workspaces.extend((1..MAX_WORKSPACES).map(|n| Workspace { id: format!("{n:032x}"), folder: orbit.clone(), title: format!("Work {n}"), additional: true, temp: false }));
    catalog.save(data).unwrap();
    assert_eq!(catalog.temp(&notes).map(drop), Ok(()));
    std::fs::remove_dir_all(lab).unwrap();
}

/// Sixty-four folders without a project are open. One becomes a project, which
/// makes room for another, and then the person goes back.
#[test]
fn going_back_from_a_project_never_makes_a_list_that_nobody_can_read() {
    let lab = place("kept-back");
    let mut catalog = opened(&lab);
    let rows: Vec<String> = (0..MAX_TEMPS).map(|n| catalog.temp(&folder(&lab, &format!("f{n}"))).unwrap()).collect();
    assert_eq!(catalog.temp(&folder(&lab, "more")), Err(TEMPS_FULL.into()));
    let was = catalog.without(&rows[0]).unwrap();
    let (row, new) = catalog.becomes(&was.folder, &was.id).unwrap();
    assert!(new);
    let more = catalog.temp(&folder(&lab, "more")).unwrap();
    // As `turn-back` does: refused, with all of it as it was.
    let back = |catalog: &mut Catalog| catalog.goes_back(Some(&row), std::slice::from_ref(&was));
    assert_eq!(back(&mut catalog), Err(TEMPS_FULL.into()));
    assert!(catalog.contains(&row) && !catalog.is_temp(&row) && opened(&lab).data == catalog.data);
    // With room again it goes, and the next Core knows each of them.
    catalog.sweep(&(1..).zip(rows[2..].iter().chain([&more]).cloned()).collect());
    assert_eq!(back(&mut catalog), Ok(()));
    assert!(catalog.is_temp(&row) && catalog.data.workspaces.is_empty());
    let opened_now: Open = (1..).zip(catalog.temps.iter().map(|w| w.id.clone())).collect();
    assert_eq!((told(&catalog, &opened_now).unwrap().temp().count(), opened(&lab).temps.len()), (MAX_TEMPS, MAX_TEMPS));
    std::fs::remove_dir_all(lab).unwrap();
}

/// The folder that holds the state is on a disk that comes a moment after the
/// Core: a home on another drive, or on a server.
#[test]
fn a_state_folder_that_comes_after_the_start_keeps_its_list() {
    let lab = place("kept-late");
    let (state, away) = (lab.join("state"), lab.join("away"));
    std::fs::create_dir_all(&state).unwrap();
    let (orbit, notes) = (folder(&lab, "orbit"), folder(&lab, "notes"));
    opened(&state).apply(&["add", &orbit], &Open::new()).unwrap();
    std::fs::rename(&state, &away).unwrap();
    let mut early = opened(&state);
    std::fs::rename(&away, &state).unwrap();
    let _ = early.apply(&["add", &notes], &Open::new());
    let next = opened(&state);
    let folders: Vec<&str> = next.data.workspaces.iter().map(|w| w.folder.as_str()).collect();
    assert!(folders.contains(&orbit.as_str()), "{folders:?}");
    std::fs::remove_dir_all(lab).unwrap();
}

/// The list could not be read at the very moment the Core started, and can be
/// a moment later.
#[test]
fn a_list_that_was_not_readable_for_a_moment_is_read_once_it_is() {
    use std::os::unix::fs::PermissionsExt;
    let lab = place("kept-moment");
    let (orbit, notes) = (folder(&lab, "orbit"), folder(&lab, "notes"));
    opened(&lab).apply(&["add", &orbit], &Open::new()).unwrap();
    let list = lab.join("restore.projects");
    let mode = |mode: u32| std::fs::set_permissions(&list, std::fs::Permissions::from_mode(mode)).unwrap();
    mode(0o200);
    let mut catalog = opened(&lab);
    mode(0o600);
    assert_eq!(catalog.apply(&["add", &notes], &Open::new()).map(drop), Ok(()));
    std::fs::remove_dir_all(lab).unwrap();
}

/// The state folder was brought to another computer by something that keeps no
/// modes, as a synchronised folder or a repository of dotfiles: every file in
/// it can be read by others.
#[test]
fn a_list_that_was_copied_with_another_mode_is_read() {
    use std::os::unix::fs::PermissionsExt;
    let lab = place("kept-mode");
    let orbit = folder(&lab, "orbit");
    opened(&lab).apply(&["add", &orbit], &Open::new()).unwrap();
    for file in std::fs::read_dir(&lab).unwrap().flatten().filter(|file| file.path().is_file()) {
        std::fs::set_permissions(file.path(), std::fs::Permissions::from_mode(0o644)).unwrap();
    }
    let catalog = opened(&lab);
    assert_eq!((catalog.data.workspaces.len(), catalog.path.is_some()), (1, true), "{}", catalog.unreadable());
    std::fs::remove_dir_all(lab).unwrap();
}

/// One of these, or none where there are none.
fn one<'a, T>(dice: &mut Dice, all: &'a [T]) -> Option<&'a T> {
    if all.is_empty() { None } else { all.get(dice.roll(all.len())) }
}

/// A repository of Git's as it is found on a disk.
fn repository(at: &Path, branch: &str) {
    std::fs::create_dir_all(at.join(".git")).unwrap();
    std::fs::write(at.join(".git/HEAD"), format!("ref: refs/heads/{branch}\n")).unwrap();
}

/// A worktree of the repository in `main`, as Git leaves it on a disk.
fn worktree(main: &str, at: &Path, number: usize, branch: &str) -> String {
    let own = Path::new(main).join(format!(".git/worktrees/{number}"));
    [&own, at].iter().for_each(|dir| std::fs::create_dir_all(dir).unwrap());
    let says = [(at.join(".git"), format!("gitdir: {}", own.display())), (own.join("gitdir"), format!("{}/.git", at.display())), (own.join("commondir"), "../..".into()), (own.join("HEAD"), format!("ref: refs/heads/{branch}"))];
    says.iter().for_each(|(file, says)| std::fs::write(file, format!("{says}\n")).unwrap());
    at.to_str().unwrap().to_owned()
}

/// What a catalog says that the next one has to say as well: its rows, those
/// without a project, the order, the repositories, and the ports.
type Says = (Vec<(String, String, String, bool)>, Vec<(String, String, String)>, Vec<String>, Kept, super::super::ports::Tens);

fn says(catalog: &Catalog) -> Says {
    let mut rows: Vec<_> = catalog.data.workspaces.iter().map(|w| (w.id.clone(), w.folder.clone(), w.title.clone(), w.additional)).collect();
    rows.sort();
    let temps = catalog.temps.iter().map(|w| (w.id.clone(), w.folder.clone(), w.title.clone())).collect();
    let order = catalog.order.iter().flat_map(|order| order.by_project().map(|(root, rows)| format!("{root} {rows:?}")).collect::<Vec<_>>()).collect();
    (rows, temps, order, catalog.repositories.kept().clone(), catalog.ports.tens().clone())
}

/// The names a person gives, as they are.
const NAMES: [&str; 20] = ["Notes", "notes", "NOTES ", "Notes 2", "İstanbul", "i̇stanbul", "a\u{301}", "á", "🚀", "main", "orbit", "-rf", "\"quoted\"", "a\tb", "\u{202e}x", " ", "/", "fix/login", "ß", "SS"];
const PLACES: [&str; 12] = ["orbit", "Orbit two", "çalışma", "a\nb", "emoji 🚀", "deep/er", "web", "host", "host/api", "host/app", "host/inner/third", "general"];

/// A day of a person's with their projects, one thing after the other.
struct Day {
    lab: PathBuf,
    dice: Dice,
    folders: Vec<String>,
    catalog: Catalog,
    left: Vec<Without>,
    done: Vec<String>,
    /// The project that the last step moved, from where to where.
    moved: Option<(String, String)>,
    /// Who left in it together, where each of the two files had some of them.
    gone: Vec<String>,
}

impl Day {
    fn begins(name: &str, seed: u64) -> Self {
        let lab = place(&format!("{name}-{seed}"));
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let folders = PLACES.iter().map(|name| folder(&lab, name)).collect();
        for name in ["web", "host/api", "host/app", "host/inner/third"] {
            repository(&lab.join(name), if dice.roll(2) == 0 { "main" } else { "notes" });
        }
        let catalog = opened(&lab);
        Self { lab, dice, folders, catalog, left: Vec::new(), done: Vec::new(), moved: None, gone: Vec::new() }
    }

    /// The last of what was done, to read where it fell.
    fn trail(&self) -> String {
        self.done[self.done.len().saturating_sub(12)..].join("\n")
    }

    /// One thing more. Each piece of work in a project's own folder is open
    /// meanwhile, which is told.
    fn goes_on(&mut self) -> Open {
        let Self { lab, dice, folders, catalog, left, done, moved, gone } = self;
        *moved = None;
        gone.clear();
        let step = done.len();
        let all: Open = (1..).zip(catalog.data.workspaces.iter().filter(|w| w.additional).chain(&catalog.temps).map(|w| w.id.clone())).collect();
        let rows: Vec<(String, String)> = catalog.data.workspaces.iter().map(|w| (w.id.clone(), w.folder.clone())).collect();
        let temps: Vec<String> = catalog.temps.iter().map(|w| w.id.clone()).collect();
        let name = if dice.roll(21) == 0 { "ö".repeat(256) } else { one(dice, &NAMES).unwrap().to_string() };
        let at = one(dice, folders).unwrap().clone();
        let other = one(dice, folders).unwrap().clone();
        let row = one(dice, &rows).cloned().unwrap_or_default();
        let temp = one(dice, &temps).cloned().unwrap_or_default();
        // Its project is what gets and loses repositories, whichever of its
        // folders is named. Those beside the project's own are what a new
        // branch is made in.
        let kept = catalog.repositories.kept();
        let root = kept.project_of(&row.0, &row.1);
        let more: Vec<(String, String)> = kept.row("", &root).repositories.into_iter().filter(|one| one.folder != root && Path::new(&one.folder).join(".git").is_dir()).map(|one| (one.id, one.folder)).collect();
        let (what, came) = match dice.roll(26) {
            0 | 1 => ("add", catalog.apply(&["add", &at], &all).map(drop)),
            2..=4 => ("share", catalog.share(&row.0, &name, None, &all).map(drop)),
            5 => ("task", catalog.share(&row.0, "", Some(&name), &all).map(drop)),
            6 => ("rename", catalog.apply(&["rename", if dice.roll(3) == 0 { &temp } else { &row.0 }, &name], &all).map(drop)),
            7 => ("forget", catalog.apply(&["forget", &row.0], &Open::new()).map(drop)),
            8 | 9 => ("temp", catalog.temp(&at).map(drop)),
            10 => ("keep", catalog.apply(&["keep", &temp], &all).map(drop)),
            11 => {
                left.extend(catalog.without_in(&at, &temp).map(str::to_owned).and_then(|id| catalog.without(&id)));
                ("becomes", catalog.becomes(&at, &temp).map(drop))
            }
            12 => match one(dice, left).cloned() {
                Some(was) => ("back", catalog.goes_back(Some(&was.id), std::slice::from_ref(&was))),
                None => ("back", Ok(())),
            },
            13 => ("repository", catalog.add_repository(&root, &other).map(drop)),
            14 => {
                let ids: Vec<String> = catalog.repositories_of(&row.0).map(|of| of.repositories.into_iter().map(|one| one.id).collect()).unwrap_or_default();
                match one(dice, &ids) {
                    Some(id) if dice.roll(2) == 0 => ("tick", catalog.tick(&root, &[id])),
                    Some(id) => ("repository out", catalog.remove_repository(&root, id)),
                    None => ("repository out", Ok(())),
                }
            }
            15 => {
                let seen: Vec<[String; 3]> = rows.iter().filter_map(|(id, folder)| Some([id.clone(), folder.clone(), super::super::checkout::project(folder)?])).collect();
                let seen: Vec<[&str; 3]> = seen.iter().map(|[id, folder, root]| [id.as_str(), folder, root]).collect();
                catalog.seen(&seen);
                ("seen", Ok(()))
            }
            16 => {
                // Its folder is moved in the Finder, and the project goes on there.
                let to = format!("{at} {step}");
                let went = std::fs::rename(&at, &to).is_ok();
                if went {
                    for folder in folders.iter_mut() {
                        super::super::repositories::follow(folder, &at, &to);
                    }
                }
                if went && catalog.data.workspaces.iter().any(|w| w.folder == at && !w.additional) {
                    *moved = Some((at.clone(), to.clone()));
                    ("relocated", catalog.relocate(&at, &to).map(drop))
                } else {
                    if went {
                        catalog.moved(&at, &to);
                    }
                    ("moved", Ok(()))
                }
            }
            17 => {
                // A project is taken out with the work in its folder.
                let (more, own): (Vec<&Workspace>, Vec<&Workspace>) = catalog.data.workspaces.iter().filter(|w| w.folder == row.1).partition(|w| w.additional);
                let (both, ids) = (!more.is_empty() && !own.is_empty(), own.into_iter().chain(more).map(|w| w.id.clone()).collect::<Vec<_>>());
                ids.iter().for_each(|id| catalog.leave(id, 7));
                let out = catalog.deleted(&ids.iter().map(String::as_str).collect::<Vec<_>>(), 7);
                if both && out.is_ok() {
                    *gone = ids;
                }
                ("leaves", out)
            }
            18 if Path::new(&root).join(".git").is_dir() => {
                let title = if dice.roll(2) == 0 { name.as_str() } else { "" };
                let label = Some(crate::review::workspaces::slug(title)).filter(|label| !label.is_empty()).unwrap_or_else(|| "work".into());
                let tree = worktree(&root, &lab.join(format!("trees/{step}")).join(&label), step, &format!("ms/{label}"));
                ("branch", catalog.remember_created(&row.0, &tree, title).map(drop))
            }
            // As `remember_work` does it, which takes it in the person's own
            // folder of worktrees alone.
            19 | 20 if !row.1.is_empty() => {
                let place = lab.join(format!("works/{step}"));
                std::fs::create_dir_all(&place).unwrap();
                let others: Vec<[String; 2]> = more.iter().enumerate().filter(|_| dice.roll(4) > 0).map(|(n, (id, folder))| [id.clone(), worktree(folder, &place.join(n.to_string()), step, "ms/work")]).collect();
                let others: Vec<[&str; 2]> = others.iter().map(|one| one.each_ref().map(String::as_str)).collect();
                let start = if Path::new(&root).join(".git").is_dir() { worktree(&root, &place.join("own"), step, "ms/work") } else { place.to_str().unwrap().to_owned() };
                let id = crate::consult::receipt().unwrap();
                let laid = catalog.repositories.lay(&id, &root, [&start, place.to_str().unwrap()], &others);
                let put = laid.and_then(|_| catalog.put(id, &start, "", false, Some(root.clone())));
                if put.is_err() {
                    catalog.follow();
                }
                ("work", put)
            }
            21 => match one(dice, &more) {
                Some((id, folder)) if row.1 != root => {
                    let place = catalog.repositories_of(&row.0).ok().map(|of| of.place).filter(|place| !place.is_empty());
                    let place = place.map_or_else(|| Path::new(&row.1).parent().unwrap().to_path_buf(), PathBuf::from);
                    let into = worktree(folder, &place.join(format!("more-{step}")), step, "ms/more");
                    ("join", catalog.repositories.join(&row.0, &row.1, &root, [id, &into]).map(drop))
                }
                _ => ("join", Ok(())),
            },
            22 => {
                let inside: Vec<&str> = folders.iter().map(String::as_str).filter(|folder| Path::new(folder).parent() == Some(Path::new(&root))).collect();
                ("found", catalog.found_repositories(&root, &inside).map(drop))
            }
            23 => {
                catalog.repositories_gone(&root, &[&other]);
                ("gone", Ok(()))
            }
            24 => {
                catalog.ports(&row.0);
                ("ports", Ok(()))
            }
            25 => ("other ports", catalog.other_ports(&row.0).map(drop)),
            _ => {
                catalog.sweep(&all);
                *catalog = opened(lab);
                ("restart", Ok(()))
            }
        };
        done.push(format!("{step} {what} {came:?} row {} {:?} temp {} name {name:?} at {at:?} other {other:?}", row.0.get(..6).unwrap_or_default(), row.1, temp.get(..6).unwrap_or_default()));
        all
    }
}

fn seeds() -> u64 {
    std::env::var("MOONSHIP_TEST_SEEDS").ok().and_then(|n| n.parse().ok()).unwrap_or(12)
}

/// What a person does all day, in any order, with names and folders as they
/// are: whatever the Core keeps of it the next one reads, and every client too.
/// Work of one name beside closed work is left out, which is known.
#[test]
fn whatever_a_person_does_to_the_projects_reads_back() {
    crate::restore::steps::leave_unflushed();
    for seed in 1..=seeds() {
        let mut day = Day::begins("kept-random", seed);
        for _ in 0..120 {
            let all = day.goes_on();
            let next = opened(&day.lab);
            // What is kept of a project that left stays until the folder of each
            // row is known, and ports until the next Core starts.
            let Catalog { data, roots, moving, repositories, ports, .. } = &mut day.catalog;
            if repositories.kept() != next.repositories.kept() {
                repositories.follow(&super::rows(data, roots, moving.as_ref()));
            }
            ports.sweep(|folder| data.has(folder));
            let catalog = &day.catalog;
            assert!(next.path.is_some(), "seed {seed}: {}\n{}", next.unreadable(), day.trail());
            assert!(!next.repositories.is_unread(), "seed {seed}: the repositories do not read\n{}", day.trail());
            assert!(next.order.is_some() == catalog.order.is_some(), "seed {seed}: the order does not read\n{}", day.trail());
            let (now, then) = (says(catalog), says(&next));
            assert_eq!(now.0, then.0, "seed {seed}: the rows\n{}", day.trail());
            assert_eq!(now.1, then.1, "seed {seed}: those without a project\n{}", day.trail());
            assert_eq!(now.2, then.2, "seed {seed}: the order\n{}", day.trail());
            assert!(now.3 == then.3, "seed {seed}: the repositories\n{}\n{:?}\n{:?}", day.trail(), now.3, then.3);
            assert_eq!(now.4, then.4, "seed {seed}: the ports\n{}", day.trail());
            let snapshot = told(catalog, &all).unwrap_or_else(|| panic!("seed {seed}: no client reads the list\n{}", day.trail()));
            // Each row, as a worker has it of the Core and as a window has it of
            // the worker: none left out, and none another.
            let rows = |all: &mut dyn Iterator<Item = (&str, &str)>| all.map(|(id, folder)| (id.to_owned(), folder.to_owned())).collect::<BTreeSet<_>>();
            let here = rows(&mut catalog.data.workspaces.iter().chain(&catalog.temps).map(|w| (w.id.as_str(), w.folder.as_str())));
            assert_eq!(rows(&mut snapshot.rows.iter().map(|(w, _)| (w.id.as_str(), w.folder.as_str()))), here, "seed {seed}: the worker's rows\n{}", day.trail());
            let window = crate::app::projects::listed_as(&snapshot.json(false, true));
            assert_eq!(rows(&mut window.workspaces.iter().map(|w| (w.id.as_str(), w.folder.as_str()))), here, "seed {seed}: the window's rows\n{}", day.trail());
        }
        std::fs::remove_dir_all(&day.lab).unwrap();
    }
}

/// The files that are kept there, each with what it holds.
fn files(at: &Path) -> BTreeMap<String, Vec<u8>> {
    let all = std::fs::read_dir(at).unwrap().flatten().filter(|file| file.path().is_file());
    all.map(|file| (file.file_name().into_string().unwrap(), std::fs::read(file.path()).unwrap())).collect()
}

/// A state folder of these files, and what a Core that starts there has.
fn begun(at: &Path, files: &BTreeMap<String, Vec<u8>>) -> Catalog {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::remove_dir_all(at);
    std::fs::create_dir(at).unwrap();
    for (name, bytes) in files {
        std::fs::write(at.join(name), bytes).unwrap();
        std::fs::set_permissions(at.join(name), std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    opened(at)
}

/// Every row by its id, with what a list says of it, and the repositories
/// that it has.
fn by_id(catalog: &Catalog) -> BTreeMap<String, (String, String, BTreeSet<String>)> {
    let of = |w: &Workspace| catalog.repositories_of(&w.id).map(|of| of.repositories.into_iter().map(|one| one.id).collect()).unwrap_or_default();
    catalog.data.workspaces.iter().chain(&catalog.temps).map(|w| (w.id.clone(), (w.folder.clone(), w.title.clone(), of(w)))).collect()
}

/// What is wrong with what a Core finds in files of which some are from before
/// a step and some from after it: nothing, or what in so many words.
fn amiss(next: &Catalog, cut: &Path, was: &BTreeMap<String, (String, String, BTreeSet<String>)>, is: &BTreeMap<String, (String, String, BTreeSet<String>)>) -> Option<String> {
    if next.path.is_none() {
        return Some("the list does not read".into());
    }
    if next.repositories.is_unread() {
        return Some("the repositories do not read".into());
    }
    let there = by_id(next);
    for (id, one) in was {
        let Some(other) = is.get(id) else { continue };
        let Some((folder, title, repositories)) = there.get(id) else { return Some("a row is gone".into()) };
        if ![&one.0, &other.0].contains(&folder) {
            return Some("a row is in another folder".into());
        }
        if ![&one.1, &other.1].contains(&title) {
            return Some("a row has another name".into());
        }
        if one.2.intersection(&other.2).any(|id| !repositories.contains(id)) {
            return Some("a row has lost a repository".into());
        }
    }
    if says(next) != says(&opened(cut)) {
        return Some("the second start says another thing than the first".into());
    }
    told(next, &Open::new()).is_none().then(|| "no client reads the list".into())
}

/// As a disk damages a file: a letter is another, a part is gone or there
/// twice, and something else stands in between. Mostly as long as it says that
/// it is, so that more is read of it than its first word.
fn damaged(dice: &mut Dice, bytes: &[u8]) -> Vec<u8> {
    let mut bytes = bytes.to_vec();
    for _ in 0..1 + dice.roll(3) {
        let places = [dice.roll(bytes.len() + 1), dice.roll(bytes.len() + 1)];
        let (from, to) = (places[0].min(places[1]), places[0].max(places[1]));
        match dice.roll(6) {
            0 => bytes[from..].iter_mut().take(1).for_each(|byte| *byte ^= 1 << dice.roll(8)),
            1 => bytes[from..].fill(0),
            2 => bytes.truncate(from),
            3 => drop(bytes.drain(from..to)),
            4 => bytes.splice(to..to, bytes[from..to].to_vec()).for_each(drop),
            _ => bytes.splice(from..from, (0..1 + dice.roll(40)).map(|_| dice.roll(256) as u8)).for_each(drop),
        }
    }
    if dice.roll(4) > 0 && bytes.len() > 4 {
        let length = (bytes.len() as u32 - 4).to_le_bytes();
        bytes[..4].copy_from_slice(&length);
    }
    bytes
}

/// One file of a day is damaged, with what was flushed last beside it or
/// without. A Core that starts there has every row that is in either, and says
/// the same as the one after it. Where rows are gone the damaged file is kept.
#[test]
fn a_damaged_file_costs_no_row_that_there_is_a_copy_of() {
    crate::restore::steps::leave_unflushed();
    for seed in 1..=seeds() {
        let mut day = Day::begins("kept-damaged", seed);
        for _ in 0..40 + day.dice.roll(60) {
            day.goes_on();
        }
        let (whole, copy, more) = (files(&day.lab), day.lab.join("copy"), folder(&day.lab, "one more"));
        let was = by_id(&begun(&copy, &whole));
        // A note of what is without a project has no copy.
        for name in whole.keys().filter(|name| !name.ends_with(restore::FLUSHED) && *name != "temps") {
            let list = ["restore.projects", "restore.projects.names"].contains(&name.as_str());
            for nth in 0..12 {
                let (mut all, said) = (whole.clone(), format!("seed {seed}: {name}, the {nth}. time"));
                let bytes = damaged(&mut day.dice, &whole[name]);
                all.insert(name.clone(), bytes.clone());
                let copied = day.dice.roll(2) == 0;
                if !copied {
                    all.remove(&format!("{name}{}", restore::FLUSHED));
                }
                let mut next = begun(&copy, &all);
                if next.path.is_none() {
                    // As one of another version, which is left alone.
                    assert!(list && std::fs::read(copy.join(name)).unwrap() == bytes, "{said}");
                    continue;
                }
                // One letter for another, which nobody can see.
                let unseen = list && next.mended.is_none();
                assert!(says(&next) == says(&opened(&copy)), "{said}: the second start says something else");
                let first = by_id(&next);
                next.apply(&["add", &more], &Open::new()).unwrap();
                for there in [first, by_id(&opened(&copy))] {
                    // By its folder where a letter of its id is another.
                    let has = |id: &String, row: &(String, String, BTreeSet<String>)| there.get(id).is_some_and(|now| list || (&now.0, &now.1) == (&row.0, &row.1)) || list && there.values().any(|now| now.0 == row.0);
                    let gone: Vec<_> = was.iter().filter(|(id, row)| !has(id, row)).collect();
                    let kept = || files(&copy).into_iter().any(|(file, held)| file.contains(".aside-") && held == bytes);
                    assert!(unseen || gone.is_empty() || list && !copied && kept(), "{said}: {gone:?}");
                }
            }
        }
        std::fs::remove_dir_all(&day.lab).unwrap();
    }
}

/// The Core is killed, or the computer goes off, between any two of the files
/// that one thing a person does changes, whichever of them comes first: what
/// was there before and after is there, with one of its two names and in one
/// of its two folders, and the start after that one says the same.
#[test]
fn a_day_cut_between_any_two_files_of_one_step_costs_no_more_than_that_step() {
    crate::restore::steps::leave_unflushed();
    let (mut tried, mut found) = (0, BTreeMap::<String, (usize, String)>::new());
    for seed in 1..=seeds() {
        let mut day = Day::begins("kept-cut", seed);
        let (cut, copy) = (day.lab.join("cut"), day.lab.join("copy"));
        for _ in 0..120 {
            let before = files(&day.lab);
            day.goes_on();
            let after = files(&day.lab);
            let second = |name: &str| name.ends_with(restore::FLUSHED);
            let all: BTreeSet<&String> = before.keys().chain(after.keys()).filter(|name| !second(name)).collect();
            let changed: Vec<&String> = all.iter().copied().filter(|name| before.get(*name) != after.get(*name)).collect();
            if changed.len() < 2 {
                continue;
            }
            let (was, is) = (begun(&copy, &before), begun(&copy, &after));
            let (before_it, after_it) = (says(&was), says(&is));
            let leaves = is.data.workspaces.len() < was.data.workspaces.len();
            let (was, is) = (by_id(&was), by_id(&is));
            // It is noted first, and then it is the list that says so.
            let moved = day.moved.as_ref().map(|(from, to)| ("restore.projects.moving", format!("{from}\0{to}")));
            let gone = (!day.gone.is_empty()).then(|| ("restore.projects.leaving", day.gone.join("\n")));
            let noted = moved.as_ref().or(gone.as_ref());
            for which in u32::from(noted.is_none())..(1_u32 << changed.len()) - 1 {
                // The rows without a project are in the folder that a power
                // cut empties. Before it a Core can only be killed, and that
                // writes them after the list, and before it where one of them
                // comes back from there.
                let first = day.done.last().unwrap().split(' ').nth(1) == Some("back");
                let comes = |file: &str| changed.iter().position(|one| one.as_str() == file).map(|at| which & 1 << at != 0);
                if comes("temps") == Some(!first) && ["restore.projects", "restore.projects.names"].iter().any(|file| comes(file) == Some(first)) {
                    continue;
                }
                // A name goes after its row has, as that is on the disk.
                if leaves && comes("restore.projects") == Some(false) && comes("restore.projects.names") == Some(true) {
                    continue;
                }
                if noted.is_some() && which != 0 && comes("restore.projects") != Some(true) {
                    continue;
                }
                let mut mixed = BTreeMap::new();
                mixed.extend(noted.map(|(file, note)| ((*file).to_owned(), note.clone().into_bytes())));
                let mut new = Vec::new();
                for name in &all {
                    let comes = comes(name) == Some(true);
                    if comes {
                        new.push(name.as_str());
                    }
                    // The second name of a file is given after the first.
                    let copied = comes && day.dice.roll(2) == 0;
                    let flushed = format!("{name}{}", restore::FLUSHED);
                    for (name, of) in [(name.as_str(), comes), (flushed.as_str(), copied)] {
                        if let Some(bytes) = if of { &after } else { &before }.get(name) {
                            mixed.insert(name.to_owned(), bytes.clone());
                        }
                    }
                }
                tried += 1;
                let next = begun(&cut, &mixed);
                let (now, then) = (says(&next), if which == 0 { &before_it } else { &after_it });
                let whole = if moved.is_some() { now == *then } else { gone.is_none() || now.0 == then.0 };
                let half = (!whole).then(|| "a project that moved or left is neither here nor there".to_owned());
                if let Some(what) = half.or_else(|| amiss(&next, &cut, &was, &is)) {
                    let last = day.done.last().unwrap();
                    let step = last.split(' ').nth(1).unwrap_or_default();
                    let one = found.entry(format!("{what}: \"{step}\" changes {changed:?} and only {new:?} came")).or_insert_with(|| (0, format!("seed {seed}: {last}")));
                    one.0 += 1;
                }
            }
        }
        std::fs::remove_dir_all(&day.lab).unwrap();
    }
    let told: Vec<String> = found.iter().map(|(what, (times, first))| format!("{times} times {what}\n      {first}")).collect();
    assert!(told.is_empty(), "of {tried} tries:\n{}", told.join("\n"));
    assert!(tried > 50, "{tried} tries");
}

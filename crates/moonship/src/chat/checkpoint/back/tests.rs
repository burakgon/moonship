use super::super::tests::Lab;
use super::super::{FILE_MOST, Repo, Restored};
use super::*;
use std::path::PathBuf;

const NAME: &str = "claude-0197a4c2";

/// A conversation in a folder, each of its turns with its files as they
/// were kept before and after it.
struct Told {
    lab: Lab,
    repo: Repo,
    works: Vec<Work>,
}

impl Told {
    /// With files beside the lab's own: `docs/old.md`, `docs/plan.md` and
    /// `src/b.rs`.
    fn new(name: &str) -> Told {
        let lab = Lab::new(&format!("over-{name}"));
        for path in ["docs/old.md", "docs/plan.md", "src/b.rs"] {
            lab.write(path, &format!("{path} at first\n"));
        }
        lab.git(&["add", "-A"]);
        lab.git(&["commit", "-q", "-m", "more"]);
        let repo = Repo::of(&lab.dir).unwrap();
        Told { lab, repo, works: Vec::new() }
    }

    /// The files kept as they are now.
    fn keep(&self) -> String {
        self.repo.take(NAME, "kept").unwrap().tree
    }

    /// A turn that does `work`.
    fn turn(&mut self, work: impl FnOnce(&Lab)) {
        // Clocks tick: with room on both sides.
        let tick = || std::thread::sleep(std::time::Duration::from_millis(30));
        let before = Some(self.keep());
        tick();
        let began = crate::chat::js::now_ms();
        tick();
        work(&self.lab);
        let after = Some(self.keep());
        self.works.push(Work { began, before, after, ..Work::default() });
    }

    /// The files of turn `from` and all after it taken back.
    fn back(&self, from: usize) -> Restored {
        self.over(&self.works[from..]).unwrap()
    }

    fn over(&self, works: &[Work]) -> Result<Restored, String> {
        self.repo.back_over(NAME, works, "back", |_, _| Ok(()))
    }

    fn undo(&self, back: &Restored) -> Restored {
        self.repo.undo(NAME, &back.before.tree, back.to.as_deref().unwrap(), "undo").unwrap()
    }

    fn remove(&self, path: &str) {
        std::fs::remove_file(self.lab.dir.join(path)).unwrap();
    }

    /// File `path` as it is, `-` where there is none.
    fn read(&self, path: &str) -> String {
        self.lab.read(path).unwrap_or_else(|| "-".into())
    }

    /// Every file of the folder but Git's own, with its words.
    fn all(&self) -> Vec<(String, String)> {
        fn walk(at: &std::path::Path, top: &std::path::Path, all: &mut Vec<(String, String)>) {
            for entry in std::fs::read_dir(at).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() && entry.file_name() != ".git" {
                    walk(&path, top, all);
                } else if path.is_file() {
                    all.push((path.strip_prefix(top).unwrap().display().to_string(), std::fs::read_to_string(&path).unwrap()));
                }
            }
        }
        let mut all = Vec::new();
        walk(&self.lab.dir, &self.lab.dir, &mut all);
        all.sort();
        all
    }
}

#[test]
fn a_file_the_person_changed_since_the_turn_stays_and_is_named_and_the_others_go_back() {
    let mut told = Told::new("since");
    told.turn(|lab| {
        lab.write("src/a.rs", "by the turn\n");
        lab.write("README", "by the turn\n");
        lab.write("src/new.rs", "by the turn\n");
        lab.write("src/more.rs", "by the turn\n");
        std::fs::remove_file(lab.dir.join("docs/old.md")).unwrap();
        std::fs::remove_file(lab.dir.join("docs/plan.md")).unwrap();
    });
    // The person goes on: with a file the turn changed, one it made and one
    // it took away; takes away one it made; and writes files of their own.
    told.lab.write("README", "mine, on top of the turn's\n");
    told.lab.write("src/new.rs", "mine, on top of the turn's\n");
    told.lab.write("docs/old.md", "mine, written anew\n");
    told.remove("src/more.rs");
    told.lab.write("src/b.rs", "mine alone\n");
    told.lab.write("notes.md", "mine alone\n");
    let back = told.back(0);
    assert_eq!(told.read("README"), "mine, on top of the turn's\n");
    assert_eq!(told.read("src/new.rs"), "mine, on top of the turn's\n");
    assert_eq!(told.read("docs/old.md"), "mine, written anew\n");
    assert_eq!((told.read("src/b.rs"), told.read("notes.md")), ("mine alone\n".into(), "mine alone\n".into()));
    assert_eq!(told.read("src/more.rs"), "-");
    // What only the turn changed is as it was.
    assert_eq!(told.read("src/a.rs"), "fn a() {}\n");
    assert_eq!(told.read("docs/plan.md"), "docs/plan.md at first\n");
    // Named: those the turn had changed. The person's own are not spoken of.
    assert_eq!(back.kept_as_they_are, ["README", "docs/old.md", "src/new.rs"]);
    assert_eq!(back.changed, 2);
}

#[test]
fn a_file_the_person_took_away_since_the_turn_does_not_come_back() {
    let mut told = Told::new("taken-away");
    told.turn(|lab| {
        lab.write("README", "by the turn\n");
        lab.write("src/a.rs", "by the turn\n");
    });
    told.remove("README");
    let back = told.back(0);
    assert_eq!((told.read("README"), told.read("src/a.rs")), ("-".into(), "fn a() {}\n".into()));
    assert_eq!(back.kept_as_they_are, ["README"]);
}

#[test]
fn a_file_the_person_changed_between_two_turns_goes_back_to_what_they_made_of_it() {
    let mut told = Told::new("between");
    told.turn(|lab| lab.write("src/a.rs", "by the first turn\n"));
    // Between the two: a file no turn had changed, which the next one does;
    // one the first turn had changed; and one that is the person's alone.
    told.lab.write("README", "mine\n");
    told.lab.write("src/a.rs", "mine, on top of the first turn's\n");
    told.lab.write("docs/plan.md", "mine alone\n");
    told.turn(|lab| {
        lab.write("README", "by the second turn\n");
        lab.write("src/a.rs", "by the second turn, on top of mine\n");
        lab.write("src/b.rs", "by the second turn\n");
    });
    let back = told.back(0);
    assert_eq!(told.read("README"), "mine\n");
    assert_eq!(told.read("docs/plan.md"), "mine alone\n");
    assert_eq!(told.read("src/b.rs"), "src/b.rs at first\n");
    // The first turn's, theirs and the second's on top of each other: it
    // stays, as going back to before the first would take theirs away.
    assert_eq!(told.read("src/a.rs"), "by the second turn, on top of mine\n");
    assert_eq!(back.kept_as_they_are, ["src/a.rs"]);
    // The second turn alone gone back over leaves what stood before it.
    told.undo(&back);
    let back = told.back(1);
    assert_eq!((told.read("README"), told.read("src/a.rs")), ("mine\n".into(), "mine, on top of the first turn's\n".into()));
    assert_eq!(back.kept_as_they_are, Vec::<String>::new());
}

#[test]
fn files_of_a_turn_whose_beginning_is_not_known_stay_and_are_named() {
    let mut told = Told::new("no-beginning");
    told.turn(|lab| {
        lab.write("src/a.rs", "by the first turn\n");
        lab.write("src/b.rs", "by the first turn\n");
    });
    // The person's change and the second turn's: nobody knows which is whose.
    told.lab.write("README", "mine\n");
    told.lab.write("src/b.rs", "mine, or the turn's\n");
    told.lab.write("docs/plan.md", "by the second turn\n");
    told.works.push(Work { after: Some(told.keep()), ..Work::default() });
    told.turn(|lab| lab.write("docs/old.md", "by the third turn\n"));
    let back = told.back(0);
    assert_eq!((told.read("README"), told.read("src/b.rs"), told.read("docs/plan.md")), ("mine\n".into(), "mine, or the turn's\n".into(), "by the second turn\n".into()));
    assert_eq!((told.read("src/a.rs"), told.read("docs/old.md")), ("fn a() {}\n".into(), "docs/old.md at first\n".into()));
    assert_eq!(back.kept_as_they_are, ["README", "docs/plan.md", "src/b.rs"]);
}

#[test]
fn files_changed_since_a_turn_whose_end_is_not_known_stay_and_are_named() {
    let mut told = Told::new("no-end");
    told.turn(|lab| lab.write("src/a.rs", "by the first turn\n"));
    told.works.push(Work { before: Some(told.keep()), ..Work::default() });
    told.lab.write("README", "by the second turn, or mine\n");
    told.turn(|lab| lab.write("src/b.rs", "by the third turn\n"));
    let back = told.back(0);
    assert_eq!((told.read("README"), told.read("src/a.rs"), told.read("src/b.rs")), ("by the second turn, or mine\n".into(), "fn a() {}\n".into(), "src/b.rs at first\n".into()));
    assert_eq!(back.kept_as_they_are, ["README"]);
    // The last one's: all that changed since it began.
    told.undo(&back);
    told.works[2].after = None;
    let back = told.back(1);
    assert_eq!((told.read("README"), told.read("src/b.rs")), ("by the second turn, or mine\n".into(), "by the third turn\n".into()));
    assert_eq!(back.kept_as_they_are, ["README", "src/b.rs"]);
    // Nothing known of one between two that are.
    told.undo(&back);
    told.works[1] = Work::default();
    told.works[2].after = Some(told.keep());
    let back = told.back(0);
    assert_eq!((told.read("README"), told.read("src/a.rs"), told.read("src/b.rs")), ("by the second turn, or mine\n".into(), "fn a() {}\n".into(), "src/b.rs at first\n".into()));
    assert_eq!(back.kept_as_they_are, ["README"]);
}

#[test]
fn a_file_that_changed_right_after_a_turn_ended_stays_and_is_named() {
    let mut told = Told::new("right-after");
    told.turn(|lab| {
        lab.write("src/a.rs", "by the turn\n");
        // Written once the turn had ended, before the files were read.
        lab.write("README", "mine, right after it\n");
    });
    told.works[0].unsure = vec!["README".into()];
    let back = told.back(0);
    assert_eq!((told.read("README"), told.read("src/a.rs")), ("mine, right after it\n".into(), "fn a() {}\n".into()));
    assert_eq!(back.kept_as_they_are, ["README"]);
}

#[test]
fn a_file_that_changed_as_a_turn_had_just_begun_stays_and_is_named_whether_it_changed_again_or_not() {
    let mut told = Told::new("just-begun");
    // Kept a moment after it began: what these hold by then may be the
    // turn's already, or the person's.
    for path in ["README", "src/a.rs", "gone.md"] {
        told.lab.write(path, "mine, or the turn's\n");
    }
    told.turn(|lab| {
        lab.write("src/a.rs", "by the turn\n");
        lab.write("src/b.rs", "by the turn\n");
        std::fs::remove_file(lab.dir.join("gone.md")).unwrap();
    });
    told.works[0].unsure = ["README", "src/a.rs", "gone.md", "never.md"].map(str::to_owned).to_vec();
    let back = told.back(0);
    assert_eq!((told.read("README"), told.read("src/a.rs"), told.read("gone.md")), ("mine, or the turn's\n".into(), "by the turn\n".into(), "-".into()));
    assert_eq!(told.read("src/b.rs"), "src/b.rs at first\n");
    assert_eq!(back.kept_as_they_are, ["README", "gone.md", "src/a.rs"]);
}

#[test]
fn files_of_a_turn_that_ran_beside_another_agent_stay_and_are_named() {
    let mut told = Told::new("beside");
    told.turn(|lab| {
        lab.write("src/a.rs", "by the first turn\n");
        lab.write("src/b.rs", "by the first turn\n");
    });
    told.turn(|lab| {
        lab.write("src/b.rs", "by the second turn, or another agent\n");
        lab.write("docs/plan.md", "by the second turn, or another agent\n");
    });
    told.turn(|lab| {
        lab.write("docs/plan.md", "by the third turn\n");
        lab.write("docs/old.md", "by the third turn\n");
    });
    told.works[1].mixed = true;
    let back = told.back(0);
    assert_eq!((told.read("src/a.rs"), told.read("docs/old.md")), ("fn a() {}\n".into(), "docs/old.md at first\n".into()));
    assert_eq!((told.read("src/b.rs"), told.read("docs/plan.md")), ("by the second turn, or another agent\n".into(), "by the third turn\n".into()));
    assert_eq!(back.kept_as_they_are, ["docs/plan.md", "src/b.rs"]);
}

#[test]
fn what_a_pull_brought_in_while_a_turn_ran_stays() {
    let mut told = Told::new("pulled");
    let git = |args: &[&str]| told.lab.git(args);
    // Somebody else's commit, older than the turn that brings it in.
    git(&["checkout", "-q", "-b", "theirs"]);
    told.lab.write("src/b.rs", "theirs\n");
    told.lab.write("docs/plan.md", "theirs\n");
    git(&["-c", "user.name=Grace", "commit", "-q", "-am", "theirs"]);
    git(&["checkout", "-q", "main"]);
    // A turn that changed one of its files before, and one that pulls.
    told.turn(|lab| lab.write("docs/plan.md", "by the first turn\n"));
    told.lab.git(&["checkout", "-q", "docs/plan.md"]);
    let before = told.repo.take(NAME, "before").unwrap();
    let began = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() + 4;
    told.lab.write("src/a.rs", "by the turn\n");
    told.lab.git(&["merge", "-q", "--ff-only", "theirs"]);
    let after = told.repo.take(NAME, "after").unwrap();
    let turn = told.repo.turn(NAME, &before.tree, before.head.as_deref(), &after.tree, after.head.as_deref(), began).unwrap();
    assert_eq!((turn.files, turn.from == before.tree), (1, false));
    told.works.push(Work { before: Some(before.tree), base: Some(turn.from), after: Some(after.tree), ..Work::default() });
    let back = told.back(0);
    assert_eq!((told.read("src/a.rs"), told.read("src/b.rs"), told.read("docs/plan.md")), ("fn a() {}\n".into(), "theirs\n".into(), "theirs\n".into()));
    assert_eq!(back.kept_as_they_are, ["docs/plan.md"]);
}

#[test]
fn nothing_is_written_before_the_way_back_is_kept_nor_where_it_cannot_be() {
    let mut told = Told::new("way-back");
    told.turn(|lab| lab.write("src/a.rs", "by the turn\n"));
    let was = told.all();
    let refused = told.repo.back_over(NAME, &told.works, "back", |_, _| Err("the disk is full".into()));
    assert_eq!(refused.unwrap_err(), "The way back could not be kept, so nothing was taken back (the disk is full).");
    assert_eq!(told.all(), was);
    // Told both ends, with which an undo works though this one never ended.
    let ends = std::cell::RefCell::new((String::new(), String::new()));
    let back = told.repo.back_over(NAME, &told.works, "back", |before, to| {
        assert_eq!(told.read("src/a.rs"), "by the turn\n");
        *ends.borrow_mut() = (before.to_owned(), to.to_owned());
        Ok(())
    });
    let back = back.unwrap();
    assert_eq!((told.read("src/a.rs"), ends.into_inner()), ("fn a() {}\n".into(), (back.before.tree.clone(), back.to.clone().unwrap())));
}

thread_local! {
    /// The file written once the files as they are now were read.
    static WRITTEN: std::cell::RefCell<PathBuf> = std::cell::RefCell::default();
}

#[test]
fn a_file_the_person_changes_while_files_are_taken_back_stays_and_is_named() {
    use super::super::tests::MEDDLE;
    let mut told = Told::new("meanwhile");
    told.turn(|lab| {
        lab.write("README", "by the turn\n");
        lab.write("src/a.rs", "by the turn\n");
    });
    WRITTEN.with(|written| *written.borrow_mut() = told.lab.dir.join("README"));
    MEDDLE.with(|meddle| meddle.set(Some(|_| WRITTEN.with(|written| std::fs::write(&*written.borrow(), "mine, just now\n").unwrap()))));
    let back = told.over(&told.works);
    MEDDLE.with(|meddle| meddle.set(None));
    assert_eq!((told.read("README"), told.read("src/a.rs")), ("mine, just now\n".into(), "fn a() {}\n".into()));
    assert_eq!(back.unwrap().kept_as_they_are, ["README"]);
}

#[test]
fn an_undo_brings_back_what_went_and_leaves_what_the_person_changed_before_and_after() {
    let mut told = Told::new("undone");
    told.turn(|lab| {
        for path in ["README", "src/a.rs", "src/b.rs", "docs/plan.md", "src/new.rs"] {
            lab.write(path, "by the turn\n");
        }
    });
    told.lab.write("README", "mine, before the going back\n");
    told.lab.write("notes.md", "mine alone\n");
    let was = told.all();
    let back = told.back(0);
    // Undone at once, as where the conversation did not go back: every file
    // is as it was.
    let undone = told.undo(&back);
    assert_eq!(told.all(), was);
    assert_eq!((undone.changed_since, undone.kept_as_they_are), (Vec::new(), Vec::new()));
    // Undone later: what the person changed since stays, and is named; what
    // the going back left alone is not spoken of, however it changed.
    let back = told.back(0);
    told.lab.write("src/a.rs", "mine, after the going back\n");
    told.lab.write("src/new.rs", "mine, after the going back\n");
    told.lab.write("README", "mine, once more\n");
    told.lab.write("notes.md", "mine alone, once more\n");
    let undone = told.undo(&back);
    assert_eq!((told.read("src/a.rs"), told.read("src/new.rs")), ("mine, after the going back\n".into(), "mine, after the going back\n".into()));
    assert_eq!((told.read("README"), told.read("notes.md")), ("mine, once more\n".into(), "mine alone, once more\n".into()));
    assert_eq!((told.read("src/b.rs"), told.read("docs/plan.md")), ("by the turn\n".into(), "by the turn\n".into()));
    assert_eq!(undone.changed_since, ["src/a.rs", "src/new.rs"]);
}

#[test]
fn a_file_the_turn_gave_another_name_goes_back_and_the_persons_change_in_it_stays() {
    let mut told = Told::new("renamed");
    told.turn(|lab| {
        std::fs::rename(lab.dir.join("README"), lab.dir.join("READ.md")).unwrap();
        std::fs::rename(lab.dir.join("src/b.rs"), lab.dir.join("src/c.rs")).unwrap();
    });
    told.lab.write("READ.md", "orbit, and mine\n");
    let back = told.back(0);
    assert_eq!((told.read("README"), told.read("READ.md")), ("orbit\n".into(), "orbit, and mine\n".into()));
    assert_eq!((told.read("src/b.rs"), told.read("src/c.rs")), ("src/b.rs at first\n".into(), "-".into()));
    assert_eq!(back.kept_as_they_are, ["READ.md"]);
}

#[test]
fn files_of_a_branch_the_person_changed_to_since_stay() {
    let mut told = Told::new("branch");
    told.lab.git(&["checkout", "-q", "-b", "other"]);
    told.lab.write("README", "the other branch's\n");
    told.lab.write("docs/plan.md", "the other branch's\n");
    told.lab.git(&["commit", "-q", "-am", "other"]);
    told.lab.git(&["checkout", "-q", "main"]);
    told.turn(|lab| {
        lab.write("README", "by the turn\n");
        lab.write("src/a.rs", "by the turn\n");
    });
    told.lab.git(&["stash", "-q", "--", "README"]);
    told.lab.git(&["checkout", "-q", "other"]);
    let back = told.back(0);
    assert_eq!((told.read("README"), told.read("docs/plan.md")), ("the other branch's\n".into(), "the other branch's\n".into()));
    assert_eq!(told.read("src/a.rs"), "fn a() {}\n");
    assert_eq!(back.kept_as_they_are, ["README"]);
}

#[test]
fn a_file_git_ignores_since_or_too_large_to_keep_stays() {
    let mut told = Told::new("not-kept");
    let large = "d".repeat((FILE_MOST + 1) as usize);
    told.lab.write("data.csv", "small\n");
    told.lab.write("grown.csv", "small\n");
    told.turn(|lab| {
        lab.write("made.txt", "by the turn\n");
        lab.write("data.csv", &large);
        lab.write("grown.csv", "by the turn\n");
        lab.write("src/a.rs", "by the turn\n");
    });
    // The person has Git ignore what the turn made; a file it changed grows.
    told.lab.write(".gitignore", "target/\n*.log\nmade.txt\n");
    told.lab.write("grown.csv", &large);
    let back = told.back(0);
    assert_eq!(told.read("made.txt"), "by the turn\n");
    assert!(told.read("data.csv") == large && told.read("grown.csv") == large);
    assert_eq!(told.read(".gitignore"), "target/\n*.log\nmade.txt\n");
    assert_eq!(told.read("src/a.rs"), "fn a() {}\n");
    assert_eq!((back.kept_as_they_are, back.left_out), (vec!["grown.csv".to_owned(), "made.txt".to_owned()], vec!["data.csv".to_owned()]));
}

#[test]
fn what_a_turn_changed_and_nothing_keeps_is_named_and_what_it_left_alone_is_not() {
    let mut told = Told::new("never-kept");
    let large = |letter: &str| letter.repeat((FILE_MOST + 1) as usize);
    for path in ["film.mov", "gone.mov", "still.mov"] {
        told.lab.write(&format!("assets/{path}"), &large("a"));
    }
    told.turn(|lab| lab.write("src/b.rs", "by the first turn\n"));
    told.turn(|lab| {
        lab.write("assets/film.mov", &large("b"));
        std::fs::remove_file(lab.dir.join("assets/gone.mov")).unwrap();
        lab.write("src/a.rs", "by the turn\n");
    });
    let back = told.back(1);
    assert!(told.read("assets/film.mov") == large("b") && told.read("assets/still.mov") == large("a") && told.read("assets/gone.mov") == "-");
    assert_eq!((told.read("src/a.rs").as_str(), told.read("src/b.rs").as_str()), ("fn a() {}\n", "by the first turn\n"));
    assert_eq!((back.kept_as_they_are, back.left_out), (Vec::<String>::new(), vec!["assets/film.mov".to_owned(), "assets/gone.mov".to_owned()]));
    // A repository of its own inside: what a turn did there nobody looks for.
    std::fs::create_dir_all(told.lab.dir.join("vendor/lib")).unwrap();
    told.lab.git(&["init", "-q", "vendor/lib"]);
    told.turn(|lab| {
        lab.write("vendor/lib/x.c", "by the turn\n");
        lab.write("src/a.rs", "by the turn\n");
    });
    let back = told.back(2);
    assert_eq!((told.read("vendor/lib/x.c").as_str(), told.read("src/a.rs").as_str()), ("by the turn\n", "fn a() {}\n"));
    assert_eq!((back.kept_as_they_are, back.left_out), (Vec::<String>::new(), vec!["vendor/lib/".to_owned()]));
}

#[test]
fn a_folder_or_a_link_the_person_put_in_a_files_place_since_stays() {
    use std::os::unix::fs::symlink;
    let mut told = Told::new("in-its-place");
    told.turn(|lab| {
        lab.write("README", "by the turn\n");
        lab.write("docs/plan.md", "by the turn\n");
        lab.write("src/a.rs", "by the turn\n");
    });
    // A folder where a file was, a link where one was, and a link to another
    // folder where a file's folder was.
    told.remove("README");
    told.lab.write("README/mine.md", "mine\n");
    let away = told.lab.dir.with_extension("away");
    std::fs::create_dir_all(&away).unwrap();
    std::fs::write(away.join("plan.md"), "mine, elsewhere\n").unwrap();
    std::fs::remove_dir_all(told.lab.dir.join("docs")).unwrap();
    symlink(&away, told.lab.dir.join("docs")).unwrap();
    std::fs::write(away.join("a.rs"), "mine, elsewhere\n").unwrap();
    told.remove("src/a.rs");
    symlink(away.join("a.rs"), told.lab.dir.join("src/a.rs")).unwrap();
    let back = told.back(0);
    assert_eq!(told.read("README/mine.md"), "mine\n");
    assert_eq!(std::fs::read_link(told.lab.dir.join("docs")).unwrap(), away);
    assert_eq!(std::fs::read_link(told.lab.dir.join("src/a.rs")).unwrap(), away.join("a.rs"));
    assert_eq!((std::fs::read_to_string(away.join("plan.md")).unwrap(), std::fs::read_to_string(away.join("a.rs")).unwrap()), ("mine, elsewhere\n".into(), "mine, elsewhere\n".into()));
    assert_eq!(back.kept_as_they_are, ["README", "docs/plan.md", "src/a.rs"]);
    assert_eq!(back.changed, 0);
}

#[test]
fn a_file_the_person_made_a_program_since_stays() {
    use std::os::unix::fs::PermissionsExt;
    let mut told = Told::new("mode");
    told.turn(|lab| {
        lab.write("README", "by the turn\n");
        lab.write("src/a.rs", "by the turn\n");
    });
    std::fs::set_permissions(told.lab.dir.join("README"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let back = told.back(0);
    assert_eq!((told.read("README"), told.read("src/a.rs")), ("by the turn\n".into(), "fn a() {}\n".into()));
    assert_eq!(back.kept_as_they_are, ["README"]);
}

#[test]
fn nothing_outside_the_conversations_folder_is_touched_or_spoken_of() {
    let mut told = Told::new("one-folder");
    told.repo = Repo::of(&told.lab.dir.join("src")).unwrap();
    told.turn(|lab| {
        lab.write("src/a.rs", "by the turn\n");
        lab.write("README", "by the turn, outside its folder\n");
        lab.git(&["add", "README"]);
    });
    told.lab.write("docs/plan.md", "mine\n");
    let back = told.back(0);
    assert_eq!((told.read("src/a.rs"), told.read("README"), told.read("docs/plan.md")), ("fn a() {}\n".into(), "by the turn, outside its folder\n".into(), "mine\n".into()));
    assert_eq!(back.kept_as_they_are, Vec::<String>::new());
}

#[test]
fn nothing_is_taken_back_where_the_checkpoint_went_and_what_a_later_one_said_is_not_guessed() {
    let mut told = Told::new("went");
    told.turn(|lab| lab.write("src/a.rs", "by the first turn\n"));
    told.lab.write("README", "mine\n");
    told.turn(|lab| lab.write("src/b.rs", "by the second turn\n"));
    // The second turn's beginning is kept no longer: what changed up to its
    // end may be anyone's.
    let (first, second) = (told.works[0].clone(), told.works[1].clone());
    let lost = "0".repeat(40);
    told.works[1].before = Some(lost.clone());
    let back = told.back(0);
    assert_eq!((told.read("src/a.rs"), told.read("README"), told.read("src/b.rs")), ("fn a() {}\n".into(), "mine\n".into(), "by the second turn\n".into()));
    assert_eq!(back.kept_as_they_are, ["README", "src/b.rs"]);
    told.undo(&back);
    // The first one's: nothing is.
    let was = told.all();
    for works in [vec![Work { before: Some(lost), ..first.clone() }, second.clone()], vec![Work { before: None, ..first.clone() }], Vec::new()] {
        assert_eq!(told.over(&works).unwrap_err(), "That checkpoint is no longer kept.");
    }
    told.repo.forget(NAME).unwrap();
    assert_eq!(told.over(&[first, second]).unwrap_err(), "That checkpoint is no longer kept.");
    assert_eq!(told.all(), was);
}

/// A row of numbers, the same for the same `seed`.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }
}

/// Turns and the person change a few files in every order, and any number
/// of turns goes. Whatever the order, each file is told by who changed it:
/// it goes back to what it was before the first turn that goes changed it
/// where nobody else did after that, and otherwise stays as it is; and an
/// undo brings back every file as it was.
#[test]
fn whatever_the_order_no_change_of_the_persons_is_lost() {
    const FILES: [&str; 5] = ["README", "src/a.rs", "src/b.rs", "docs/old.md", "made/new.md"];
    let rounds = std::env::var("MOONSHIP_TEST_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(6);
    for seed in 1..=rounds {
        let mut dice = Dice(0x9e37_79b9_7f4a_7c15 ^ (seed * 7919));
        let mut told = Told::new(&format!("order-{seed}"));
        // Each change, in order: who made it (a turn's number, or nobody's)
        // and the words of every file after it.
        let now = |told: &Told| FILES.map(|path| told.read(path));
        let mut steps: Vec<(Option<usize>, [String; 5])> = vec![(None, now(&told))];
        let turns = 2 + dice.roll(3) as usize;
        for n in 0..=turns {
            let change = |told: &Lab, dice: &mut Dice, who: &str| {
                for path in FILES {
                    match dice.roll(6) {
                        0 | 1 => told.write(path, &format!("{who} {}\n", dice.roll(3))),
                        2 => drop(std::fs::remove_file(told.dir.join(path))),
                        _ => {}
                    }
                }
            };
            if dice.roll(2) == 0 {
                change(&told.lab, &mut dice, "mine");
                steps.push((None, now(&told)));
            }
            if n < turns {
                told.turn(|lab| change(lab, &mut dice, &format!("turn {n}")));
                steps.push((Some(n), now(&told)));
            }
        }
        let was = told.all();
        for from in 0..turns {
            let back = told.back(from);
            for (k, path) in FILES.into_iter().enumerate() {
                let (mut before, mut mixed): (Option<&str>, bool) = (None, false);
                for pair in steps.windows(2) {
                    let ([(_, old), (who, new)], goes) = (pair, |who: &Option<usize>| who.is_some_and(|n| n >= from)) else { unreachable!() };
                    if old[k] == new[k] {
                        continue;
                    }
                    match (goes(who), before) {
                        (true, None) => before = Some(&old[k]),
                        (false, Some(_)) => mixed = true,
                        _ => {}
                    }
                }
                let last = &steps.last().unwrap().1[k];
                let wanted = before.filter(|_| !mixed).unwrap_or(last);
                assert_eq!(told.read(path), wanted, "{path} after going back over turn {from} (seed {seed}): {steps:#?}");
                let named = mixed && before.is_some_and(|before| before != last);
                assert_eq!(back.kept_as_they_are.contains(&path.to_owned()), named, "{path} named, over turn {from} (seed {seed}): {back:?} {steps:#?}");
            }
            told.undo(&back);
            assert_eq!(told.all(), was, "undone over turn {from} (seed {seed})");
        }
    }
}

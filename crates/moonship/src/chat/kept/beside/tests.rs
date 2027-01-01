use super::*;
use crate::chat::checkpoint::Sums;
use crate::chat::checkpoint::tests::{Lab, READING};
use crate::chat::kept::{HOLD_REST, Record, hold, hold_within, path};
use crate::patience::{PATIENCE, comes};

fn read(agent: &str, session: &str) -> Record {
    crate::chat::kept::read(agent, session).unwrap()
}

/// A folder with agents at work in it, told as the Core tells of them.
struct At {
    lab: Lab,
    folder: Folder,
    session: String,
}

impl At {
    fn new(name: &str) -> At {
        let lab = Lab::new(name);
        let folder = std::fs::canonicalize(&lab.dir).unwrap().into_os_string().into_string().unwrap();
        let mut folder = Folder::new(folder, None);
        // Found by now: what Git takes for it on a busy computer is no part
        // of how soon after work began its files are looked at (`SOON`).
        folder.repo = Repo::found(Path::new(&folder.folder)).unwrap();
        At { lab, folder, session: format!("{name}-{}", std::process::id()) }
    }

    /// An agent began to work in Terminal `terminal` at `at`.
    fn told(&self, terminal: u32, at: f64) -> Told {
        Told { terminal, at, works: true, fresh: true, agent: "codex".into(), session: self.session.clone(), folder: self.folder.folder.clone(), of: Vec::new() }
    }

    fn begins(&mut self, terminal: u32, at: f64) {
        let told = self.told(terminal, at);
        self.settle(vec![begins(&told)]);
    }

    fn rests(&mut self, terminal: u32, at: f64) {
        self.settle(vec![self.rest(terminal, at)]);
    }

    /// What was told, settled by a look at the files however long the ones
    /// before it took: after two slow ones (`SLOW`) a person's folder is left
    /// alone for a while, and on a busy computer every one can be slow.
    fn settle(&mut self, asks: Vec<Ask>) {
        self.folder.slow = (0, None);
        self.folder.settle(asks);
    }

    fn rest(&self, terminal: u32, at: f64) -> Ask {
        Ask::Rests { terminal, at, agent: "codex".into(), session: self.session.clone(), open: None }
    }

    /// The files kept for a message to come, however long that takes on a busy
    /// computer: a person's own message waits no longer than `HOLD_MOST`, and
    /// has none that were looked at earlier than `HELD_BEFORE`. Nothing
    /// changes meanwhile, so they are as they were at its end.
    fn keeps_ahead(&self) {
        hold_within("codex", &self.session, &self.lab.dir, PATIENCE);
        let now = now_ms();
        change("codex", &self.session, |record| record.held.iter_mut().for_each(|held| (held.from, held.to) = (now, now))).unwrap();
    }

    fn record(&self) -> Record {
        read("codex", &self.session)
    }

    fn last(&self) -> Stretch {
        self.record().stretches.pop().unwrap()
    }

    /// File `path` as tree `tree` has it.
    fn of(&self, tree: Option<&String>, path: &str) -> String {
        self.lab.git(&["show", &format!("{}:{path}", tree.unwrap())])
    }
}

impl Drop for At {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(path("codex", &self.session).unwrap());
    }
}

#[test]
fn another_agent_worked_in_a_folder_by_the_rule_for_two_in_terminals() {
    let lab = Lab::new("among");
    let dir = std::fs::canonicalize(&lab.dir).unwrap().display().to_string();
    let folders = [format!("{dir}/web"), format!("{dir}/server")];
    folders.iter().for_each(|folder| std::fs::create_dir_all(folder).unwrap());
    let rested = |terminal: u32, folder: &str| Told { terminal, at: 5.0, folder: folder.to_owned(), ..Told::default() };
    let seen = |told: Vec<Told>| among(told, 1, 10.0, &folders);
    assert_eq!(seen(Vec::new()), [false, false]);
    // Below it, around both, and elsewhere.
    assert_eq!(seen(vec![rested(2, &format!("{dir}/server/src"))]), [false, true]);
    assert_eq!(seen(vec![rested(2, &dir)]), [true, true]);
    assert_eq!(seen(vec![rested(2, &format!("{dir}/server-2"))]), [false, false]);
    // The agent itself, and one it opened for its own work.
    assert_eq!(seen(vec![rested(1, &folders[1]), Told { of: vec![3, 1], ..rested(4, &folders[1]) }]), [false, false]);
    // One that works still did by then, unless it began only later.
    let works = |at: f64| vec![Told { works: true, at, ..rested(2, &folders[1]) }];
    assert_eq!((seen(works(9.0)), seen(works(11.0))), (vec![false, true], vec![false, false]));
}

/// An agent began to work in the one repository of its project.
fn begins(told: &Told) -> Ask {
    Ask::Begins { told: told.clone(), which: Which::Alone, shared: false, open: None }
}

/// The time now, with room on both sides for clocks that tick.
fn moment() -> f64 {
    std::thread::sleep(Duration::from_millis(30));
    let now = now_ms();
    std::thread::sleep(Duration::from_millis(30));
    now
}

/// Once the threads of the folders have looked at their files for what was
/// told, however long Git takes for it.
fn looked(beside: &Beside) {
    for (tell, _) in beside.folders.values() {
        let (over, waits) = channel();
        tell.send(Ask::Over(over)).unwrap();
        waits.recv_timeout(PATIENCE).unwrap();
    }
}

/// Long enough after what the test wrote that none of it is taken for what
/// an agent did before the Core heard of it.
fn rested() -> f64 {
    std::thread::sleep(Duration::from_millis(EARLY as u64 + 50));
    moment()
}

#[test]
fn what_an_agent_changed_is_kept_with_the_files_before_and_after_it() {
    let mut at = At::new("kept-one");
    let from = rested();
    at.begins(3, from);
    let open = at.last();
    assert_eq!((open.terminal, open.from, open.to, open.unsure.len(), open.why.clone()), (3, from, None, 0, None));
    assert_eq!(open.before, Some(at.lab.git(&["rev-parse", "HEAD^{tree}"])));
    assert!(open.still > 0.0 && open.still < from && open.head.is_some());
    at.lab.write("src/a.rs", "fn a() { by the agent }\n");
    at.lab.write("src/new.rs", "fn new() {}\n");
    // What Git ignores is no file of the project's, though a folder of it is
    // made in one that is.
    let changed = moment();
    at.lab.write(".git/info/exclude", "dist/\n");
    at.lab.write("dist/a.js", "a\n");
    let to = moment();
    at.rests(3, to);
    let whole = at.last();
    assert!(whole.look.is_some_and(|look| look.whole && look.latest > from && look.latest < changed) && whole.last > changed);
    assert_eq!((whole.to, whole.counts.sums(), whole.unsure.len(), whole.shared), (Some(to), Some((2, 2, 1)), 0, false));
    assert_eq!(at.of(whole.after.as_ref(), "src/a.rs"), "fn a() { by the agent }");
    assert!(whole.last > from && whole.last < to && whole.base.is_none());
    // Kept under the conversation's name, by which whoever reads it finds
    // them, and for each stretch anew.
    let repo = Repo::of(&at.lab.dir).unwrap();
    let name = name("codex", &at.session).unwrap();
    assert!([&whole.before, &whole.after].into_iter().all(|tree| repo.record(&name, tree.as_ref().unwrap()).is_some()));
    let next = rested();
    at.begins(3, next);
    at.rests(3, moment());
    assert_eq!((at.record().stretches.len(), at.last().before, at.last().counts.sums()), (2, whole.after, Some((0, 0, 0))));
}

#[test]
fn what_changed_before_the_files_were_kept_is_named_or_the_work_has_no_before() {
    let mut at = At::new("kept-late");
    // Heard of a moment late, and looked at a moment later still: whatever
    // changed by then may be the person's or the agent's.
    let from = rested();
    at.lab.write("README", "saved as it began\n");
    std::fs::remove_file(at.lab.dir.join("src/a.rs")).unwrap();
    at.begins(3, from);
    let began = at.last();
    assert_eq!((began.before.is_some(), &began.unsure[..]), (true, &["README".to_owned(), "src/a.rs".into()][..]));
    at.rests(3, moment());
    // Looked at long after it began, with nothing changed since.
    let from = rested();
    std::thread::sleep(Duration::from_millis(SOON as u64 + 100));
    at.begins(3, from);
    assert_eq!((at.last().before.is_some(), at.last().unsure.len()), (true, 0));
    at.rests(3, moment());
    // And with a file changed: how it was before nobody knows.
    let from = rested();
    at.lab.write("README", "by the agent, as far as is known\n");
    std::thread::sleep(Duration::from_millis(SOON as u64 + 100));
    at.begins(3, from);
    let late = at.last();
    assert_eq!((late.before, late.why.as_deref()), (None, Some(CHANGED)));
    // Its end is known all the same.
    at.rests(3, moment());
    assert!(at.last().after.is_some() && at.last().counts.is_none());
}

/// It is in the files before the work already, and would go back to that with
/// no word that it was changed.
#[test]
fn what_is_written_while_the_first_look_reads_it_is_named() {
    let mut at = At::new("kept-as-read");
    at.lab.write("README", "changed by the person\n");
    let from = rested();
    READING.with(|reading| reading.set(Some(|top: &Path| std::fs::write(top.join("README"), "by the agent\n").unwrap())));
    at.begins(3, from);
    READING.with(|reading| reading.set(None));
    at.rests(3, moment());
    let whole = at.last();
    assert_eq!(at.of(whole.before.as_ref(), "README"), "by the agent");
    assert_eq!((&whole.unsure[..], whole.counts.sums()), (&["README".to_owned()][..], Some((0, 0, 0))));
}

#[test]
fn a_file_nobody_had_kept_that_is_gone_by_the_first_look_is_no_reason_to_trust_a_late_one() {
    let mut at = At::new("kept-gone");
    at.lab.write("src/draft.md", "mine, never added\n");
    let from = rested();
    std::fs::remove_file(at.lab.dir.join("src/draft.md")).unwrap();
    std::thread::sleep(Duration::from_millis(SOON as u64 + 100));
    at.begins(3, from);
    assert_eq!((at.last().before, at.last().why.as_deref()), (None, Some(CHANGED)));
    at.rests(3, moment());
    // Once there was a look before, it is known by its name.
    at.lab.write("src/draft.md", "mine, never added\n");
    at.begins(3, rested());
    at.rests(3, moment());
    let from = rested();
    std::fs::remove_file(at.lab.dir.join("src/draft.md")).unwrap();
    at.begins(3, from);
    assert_eq!(at.last().unsure, ["src/draft.md"]);
}

#[test]
fn what_changed_after_the_end_is_not_taken_for_the_agents() {
    let mut at = At::new("kept-end");
    at.begins(3, rested());
    at.lab.write("src/a.rs", "by the agent\n");
    let to = moment();
    at.lab.write("README", "saved right after\n");
    at.lab.write("src/a.rs", "mine, on top of the agent's\n");
    at.rests(3, to);
    let end = at.last();
    assert_eq!((end.after.is_some(), &end.unsure[..]), (true, &["README".to_owned(), "src/a.rs".into()][..]));
    // Whether that one was changed last before the end or after nobody knows.
    assert!(end.look.is_some_and(|look| !look.whole && look.latest < to));
    // More than can be named: how it ended is not known.
    at.begins(3, rested());
    let to = moment();
    for n in 0..=UNSURE_MOST {
        at.lab.write(&format!("made/{n}.txt"), "after\n");
    }
    at.rests(3, to);
    assert_eq!((at.last().to, at.last().after, at.last().counts.sums()), (Some(to), None, None));
}

#[test]
fn work_begun_and_over_before_a_look_is_settled_by_the_next_one() {
    let mut at = At::new("kept-batch");
    let first = rested();
    let (began, rests) = (at.told(3, first), at.rest(3, first + 10.0));
    let other = Told { session: format!("{}-b", at.session), ..at.told(4, first + 20.0) };
    at.settle(vec![begins(&began), rests, begins(&other), Ask::Shared { terminal: 4 }]);
    let one = at.last();
    assert_eq!((one.before == one.after, one.counts.sums(), one.to), (true, Some((0, 0, 0)), Some(first + 10.0)));
    let two = read("codex", &other.session).stretches.pop().unwrap();
    assert_eq!((two.shared, two.before, two.to), (true, one.before, None));
    std::fs::remove_file(path("codex", &other.session).unwrap()).unwrap();
}

#[test]
fn a_conversation_told_late_or_changed_has_the_work_that_goes_on() {
    let mut at = At::new("kept-named");
    // Codex tells of a new conversation with its first message alone.
    let told = Told { session: String::new(), ..at.told(3, rested()) };
    at.settle(vec![begins(&told)]);
    assert_eq!(at.record(), Record::default());
    at.lab.write("src/a.rs", "by the agent\n");
    let named = |session: &str| Ask::Named { terminal: 3, agent: "codex".into(), session: session.into() };
    at.settle(vec![named(&at.session)]);
    let before = at.last().before.unwrap();
    assert_eq!(at.of(Some(&before), "src/a.rs"), "fn a() {}");
    // Another one while it works: the work is that one's.
    let other = format!("{}-b", at.session);
    at.settle(vec![named(&other)]);
    assert_eq!(at.record(), Record::default());
    let repo = Repo::of(&at.lab.dir).unwrap();
    assert!(repo.record(&name("codex", &other).unwrap(), &before).is_some());
    // Told only as it rests, too.
    at.rests(3, moment());
    assert_eq!(read("codex", &other).stretches.pop().unwrap().counts.sums(), Some((1, 1, 1)));
    std::fs::remove_file(path("codex", &other).unwrap()).unwrap();
    let told = Told { session: String::new(), ..at.told(3, rested()) };
    at.settle(vec![begins(&told)]);
    at.lab.write("src/a.rs", "again\n");
    at.rests(3, moment());
    assert_eq!((at.last().counts.sums(), at.last().before.is_some()), (Some((1, 1, 1)), true));
    // And only a while after it rested, before it works again.
    let mut beside = Beside::new(None);
    let told = Told { session: String::new(), ..at.told(3, rested()) };
    beside.told(told.clone());
    looked(&beside);
    at.lab.write("src/a.rs", "once more\n");
    beside.told(Told { works: false, at: moment(), ..told.clone() });
    looked(&beside);
    at.lab.write("src/a.rs", "mine\n");
    beside.told(Told { works: false, at: moment(), session: at.session.clone(), ..told });
    beside.end();
    let whole = at.last();
    assert_eq!((at.record().stretches.len(), whole.counts.sums(), at.of(whole.after.as_ref(), "src/a.rs")), (2, Some((1, 1, 1)), "once more".into()));
}

#[test]
fn a_program_that_comes_in_the_middle_of_a_turn_goes_on_with_what_is_kept_of_it() {
    let mut at = At::new("kept-again");
    let from = rested();
    at.begins(3, from);
    at.lab.write("src/a.rs", "by the agent, before\n");
    // The Core became a newer version: another program, told what is so.
    let mut beside = Beside::new(None);
    let told = Told { fresh: false, at: (from / 1000.0).floor() * 1000.0, ..at.told(3, 0.0) };
    beside.told(told.clone());
    at.lab.write("src/b.rs", "by the agent, after\n");
    beside.told(Told { works: false, fresh: true, at: moment(), ..told.clone() });
    beside.end();
    let whole = at.last();
    assert_eq!((at.record().stretches.len(), whole.from, whole.counts.sums()), (1, from, Some((2, 2, 1))));
    // And where it rests by then, how its files are now is how it left
    // them, but for what changed since.
    at.begins(3, rested());
    at.lab.write("src/a.rs", "by the agent again\n");
    let to = moment();
    at.lab.write("README", "mine, before anyone looked\n");
    let mut beside = Beside::new(None);
    beside.told(Told { works: false, at: to, ..told.clone() });
    // One nobody left open is not looked at.
    beside.told(Told { works: false, at: to, terminal: 9, ..told.clone() });
    assert_eq!(beside.folders.len(), 1);
    beside.end();
    let end = at.last();
    assert_eq!((at.record().stretches.len(), end.to, end.counts.sums(), &end.unsure[..]), (2, Some(to), Some((2, 2, 2)), &["README".to_owned()][..]));
    // One nobody kept the beginning of, with files changed since.
    at.lab.write("src/a.rs", "by the agent, unseen\n");
    let mut beside = Beside::new(None);
    let since = to - SOON - 1_000.0;
    beside.told(Told { at: since, ..told });
    beside.end();
    let kept = at.record().stretches;
    // In the order they began.
    assert!(kept.is_sorted_by_key(|stretch| stretch.from));
    let unseen = kept.iter().find(|stretch| stretch.from == since).unwrap();
    assert_eq!((kept.len(), unseen.before.is_some(), unseen.why.as_deref()), (3, false, Some(CHANGED)));
}

#[test]
fn agents_that_work_in_one_folder_at_once_are_told_apart_but_not_from_one_they_opened() {
    let at = At::new("kept-shared");
    let session = |n: u32| format!("{}-{n}", at.session);
    at.lab.write("sub/x.txt", "x\n");
    let clock = std::cell::Cell::new(now_ms());
    let told = |terminal: u32, of: &[u32]| {
        clock.set(clock.get() + 1.0);
        Told { session: session(terminal), of: of.to_vec(), ..at.told(terminal, clock.get()) }
    };
    let rests = |terminal: u32| Told { works: false, ..told(terminal, &[]) };
    let shared = |n: u32| read("codex", &session(n)).stretches.iter().map(|stretch| stretch.shared).collect::<Vec<_>>();
    let folder = |under: &str| format!("{}{under}", at.folder.folder);
    let mut beside = Beside::new(None);
    // One in the folder, one it opened, one below it that nobody of them did,
    // and a chat, which keeps its own files.
    beside.told(told(1, &[]));
    beside.told(told(2, &[1]));
    beside.told(rests(2));
    beside.told(rests(1));
    beside.told(told(1, &[]));
    beside.told(Told { folder: folder("/sub"), ..told(3, &[]) });
    beside.told(rests(3));
    beside.told(rests(1));
    beside.told(told(4, &[]));
    beside.told(Told { agent: String::new(), session: String::new(), ..told(5, &[]) });
    beside.told(rests(4));
    // The chat works on: one that begins has it beside it from the start.
    beside.told(told(6, &[]));
    beside.told(rests(6));
    beside.told(rests(5));
    beside.told(told(6, &[]));
    beside.told(rests(6));
    // Elsewhere, and one after another.
    let other = Lab::new("kept-shared-elsewhere");
    beside.told(told(7, &[]));
    beside.told(Told { folder: other.dir.to_str().unwrap().into(), ..told(8, &[]) });
    beside.told(rests(7));
    beside.told(rests(8));
    beside.end();
    assert_eq!([shared(1), shared(2), shared(3), shared(4), shared(6), shared(7), shared(8)], [vec![false, true], vec![true], vec![true], vec![true], vec![true, false], vec![false], vec![false]]);
    assert_eq!(read("codex", &session(5)), Record::default());
    for n in 1..9 {
        let _ = std::fs::remove_file(path("codex", &session(n)).unwrap());
    }
}

/// Says that the project has the repositories of these labs from here on.
fn project(labs: &[&Lab]) {
    use crate::chat::several::tests::{place, tell};
    let of = |(n, lab): (usize, &&Lab)| place(&format!("r{n}"), &format!("repository {n}"), Path::new(&real(&lab.dir).unwrap()));
    tell(&labs.iter().enumerate().map(of).collect::<Vec<_>>());
}

/// From the first look to the counts, also where the conversation is known
/// only in the middle of it.
#[test]
fn the_work_of_an_agent_is_kept_in_every_repository_of_its_project() {
    let (at, server) = (At::new("kept-two"), Lab::new("kept-two-server"));
    project(&[&at.lab, &server]);
    let mut beside = Beside::new(None);
    let told = Told { session: String::new(), ..at.told(3, rested()) };
    beside.told(told.clone());
    looked(&beside);
    at.lab.write("src/a.rs", "by the agent\n");
    server.write("src/a.rs", "by the agent, there\n");
    server.write("src/new.rs", "new\n");
    let named = Told { session: at.session.clone(), ..told };
    beside.told(named.clone());
    let to = moment();
    beside.told(Told { works: false, at: to, ..named.clone() });
    beside.end();
    let record = at.record();
    let [(own, None), (there, None)] = [&record.stretches, &record.others].map(|all| (all[0].clone(), all.get(1))) else { panic!("{record:?}") };
    assert_eq!((own.at(), &own.folder, own.counts.sums(), own.to), (there.at(), &at.folder.folder, Some((1, 1, 1)), Some(to)));
    assert_eq!((Some(there.folder.clone()), there.counts.sums(), there.to), (real(&server.dir), Some((2, 2, 1)), Some(to)));
    // Each under the conversation's name in its own repository.
    assert_eq!(server.git(&["show", &format!("{}:src/a.rs", there.before.as_ref().unwrap())]), "fn a() {}");
    assert!(Repo::of(&server.dir).unwrap().record(&name("codex", &at.session).unwrap(), &there.before.unwrap()).is_some());

    // An agent in the second alone is another one to it there, and only
    // there; a chat in the project is one in both.
    let mut beside = Beside::new(None);
    beside.told(Told { at: moment(), ..named.clone() });
    project(&[]);
    let alone = Told { session: format!("{}-alone", at.session), folder: server.dir.to_str().unwrap().into(), ..at.told(4, moment()) };
    beside.told(alone.clone());
    beside.told(Told { works: false, at: moment(), ..alone.clone() });
    beside.told(Told { works: false, at: moment(), ..named.clone() });
    project(&[&at.lab, &server]);
    beside.told(Told { at: moment(), ..named.clone() });
    beside.told(Told { agent: String::new(), session: String::new(), ..at.told(5, moment()) });
    beside.told(Told { works: false, at: moment(), ..named.clone() });
    beside.end();
    let (record, other) = (at.record(), read("codex", &alone.session));
    let shared = |all: &[Stretch]| all.iter().map(|one| one.shared).collect::<Vec<_>>();
    assert_eq!([shared(&record.stretches), shared(&record.others), shared(&other.stretches), shared(&other.others)], [vec![false, false, true], vec![false, true, true], vec![true], vec![]]);
    std::fs::remove_file(path("codex", &alone.session).unwrap()).unwrap();

    // Another conversation that it turned into has all of it.
    let next = format!("{}-next", at.session);
    let mut beside = Beside::new(None);
    beside.told(Told { at: moment(), ..named.clone() });
    beside.told(Told { session: next.clone(), ..named.clone() });
    beside.told(Told { works: false, at: moment(), session: next.clone(), ..named });
    beside.end();
    let (left, has) = (at.record(), read("codex", &next));
    assert_eq!([left.stretches.len(), left.others.len(), has.stretches.len(), has.others.len()], [3, 3, 1, 1]);
    std::fs::remove_file(path("codex", &next).unwrap()).unwrap();
}

/// The next program goes on with it where it was: also where a repository
/// joined the project meanwhile, whose files are kept from the next on.
#[test]
fn work_in_several_repositories_is_gone_on_with_in_each_and_one_that_joined_has_it_later() {
    let (at, server, docs) = (At::new("kept-joins"), Lab::new("kept-joins-server"), Lab::new("kept-joins-docs"));
    project(&[&at.lab, &server]);
    let told = at.told(3, rested());
    let mut beside = Beside::new(None);
    beside.told(told.clone());
    beside.end();
    server.write("src/a.rs", "by the agent\n");
    project(&[&at.lab, &server, &docs]);
    let mut beside = Beside::new(None);
    let goes_on = Told { fresh: false, at: (told.at / 1000.0).floor() * 1000.0, ..told.clone() };
    beside.told(goes_on.clone());
    beside.told(Told { works: false, fresh: true, at: moment(), ..told.clone() });
    beside.told(Told { at: moment(), ..told.clone() });
    beside.end();
    let record = at.record();
    let of = |lab: &Lab| record.others.iter().filter(|one| Some(&one.folder) == real(&lab.dir).as_ref()).map(|one| (one.from == told.at, one.to.is_some(), one.counts.sums())).collect::<Vec<_>>();
    assert_eq!((record.stretches.len(), record.stretches[0].counts.sums()), (2, Some((0, 0, 0))));
    assert_eq!([of(&server), of(&docs)], [vec![(true, true, Some((1, 1, 1))), (false, false, None)], vec![(false, false, None)]]);
    // At rest by the time the next looks: over in each.
    let mut beside = Beside::new(None);
    beside.told(Told { works: false, at: moment(), ..goes_on });
    beside.end();
    assert!(at.record().others.iter().all(|one| one.to.is_some()));
}

/// The files its agent waits for are kept in each, and each has its own as
/// those before the work; one that has no Git any more says so.
#[test]
fn a_message_has_the_files_of_every_repository_kept_before_it() {
    let (at, server, gone) = (At::new("kept-ahead-two"), Lab::new("kept-ahead-two-server"), Lab::new("kept-ahead-two-gone"));
    project(&[&at.lab, &server, &gone]);
    std::fs::rename(gone.dir.join(".git"), gone.dir.join("git")).unwrap();
    rested();
    at.keeps_ahead();
    let held = at.record().held;
    let folders: Vec<&str> = held.iter().map(|held| held.folder.as_str()).collect();
    assert_eq!(folders, [at.folder.folder.clone(), real(&server.dir).unwrap()]);
    let from = rested();
    server.write("src/a.rs", "by the agent\n");
    std::thread::sleep(Duration::from_millis(SOON as u64 + 100));
    let mut beside = Beside::new(None);
    beside.told(at.told(3, from));
    beside.told(Told { works: false, at: moment(), ..at.told(3, 0.0) });
    beside.end();
    let record = at.record();
    assert_eq!((record.stretches[0].before.as_ref(), record.held.len()), (Some(&held[0].tree), 0));
    let of = |folder: &Path| record.others.iter().find(|one| Some(&one.folder) == real(folder).as_ref()).unwrap().clone();
    assert_eq!((of(&server.dir).before.as_ref(), of(&server.dir).counts.sums()), (Some(&held[1].tree), Some((1, 1, 1))));
    assert_eq!((of(&gone.dir).why.as_deref(), of(&gone.dir).to.is_some()), (Some(NO_GIT), true));
}

#[test]
fn a_folder_with_no_repository_is_left_alone_and_one_too_large_says_so() {
    let at = At::new("kept-none");
    let plain = std::env::temp_dir().join(format!("ms-kept-plain-{}", std::process::id()));
    std::fs::create_dir_all(&plain).unwrap();
    let mut beside = Beside::new(Some(at.lab.dir.clone()));
    beside.told(Told { folder: plain.to_str().unwrap().into(), ..at.told(3, now_ms()) });
    assert!(beside.folders.is_empty());
    beside.told(Told { works: false, ..at.told(3, now_ms()) });
    // The home folder itself.
    beside.told(at.told(3, now_ms()));
    beside.told(Told { works: false, ..at.told(3, now_ms()) });
    beside.end();
    let record = at.record();
    assert!(record.off.as_deref().is_some_and(|why| why.contains("your whole home folder")), "{record:?}");
    assert_eq!((record.stretches.len(), record.stretches[0].before.is_some(), record.stretches[0].after.is_some()), (1, false, false));
    let _ = std::fs::remove_dir_all(plain);
}

#[test]
fn files_an_agent_waited_for_are_those_before_its_work_whenever_they_are_looked_at() {
    let mut at = At::new("kept-held");
    rested();
    at.keeps_ahead();
    let held = at.record().held.pop().unwrap();
    assert_eq!((held.folder.as_str(), held.tree.as_str()), (at.folder.folder.as_str(), at.lab.git(&["rev-parse", "HEAD^{tree}"]).as_str()));
    // Saved by the person just before the message went, and then the first
    // change of the agent, long before anyone looks again.
    std::thread::sleep(Duration::from_millis(20));
    at.lab.write("README", "saved by the person\n");
    let from = rested();
    at.lab.write("src/a.rs", "by the agent\n");
    std::thread::sleep(Duration::from_millis(SOON as u64 + 100));
    at.begins(3, from);
    let began = at.last();
    assert_eq!((began.before.as_ref(), &began.unsure[..], at.record().held), (Some(&held.tree), &["README".to_owned()][..], Vec::new()));
    at.rests(3, moment());
    assert_eq!(at.last().counts.sums(), Some((2, 2, 2)));
}

/// Only for the message they were kept for: files kept before one that never
/// went, before work already seen, in another folder or while it worked
/// already are none of the next one's.
#[test]
fn files_kept_for_another_message_are_not_taken_for_those_before_this_one() {
    let mut at = At::new("kept-held-else");
    at.keeps_ahead();
    let held = at.record().held.pop().unwrap();
    at.lab.write("src/a.rs", "as it is now\n");
    let from = rested();
    let not = |at: &mut At, held: Held, begins: f64| {
        let tree = held.tree.clone();
        change("codex", &at.session, |record| record.held = vec![held.clone()]).unwrap();
        at.begins(3, begins);
        assert_ne!(at.last().before, Some(tree));
        at.folder.open.clear();
    };
    not(&mut at, Held { from: from - HELD_BEFORE - 1.0, ..held.clone() }, from);
    not(&mut at, Held { folder: "/else".into(), from, ..held.clone() }, from + 1.0);
    not(&mut at, Held { from: from + 3.0, to: from + 4.0, ..held.clone() }, from + 2.0);
    // Kept before the last work had come to its end.
    let to = moment();
    at.begins(3, from + 5.0);
    at.rests(3, to);
    not(&mut at, Held { from: to - 1.0, ..held }, to + 1.0);
}

/// It holds up nobody where nothing is kept, and after one look that took
/// too long no message waits for a while.
#[test]
fn a_message_waits_for_its_files_only_where_they_are_kept_and_never_long() {
    let at = At::new("kept-hold");
    let held = |at: &At| !at.record().held.is_empty();
    hold("codex", &at.session, at.lab.dir.parent().unwrap());
    hold("codex", "../no name", &at.lab.dir);
    assert_eq!(at.record(), Record::default());
    // None are kept in this folder at all.
    change("codex", &at.session, |record| record.off = Some("too many".into())).unwrap();
    hold("codex", &at.session, &at.lab.dir);
    assert!(!held(&at));
    change("codex", &at.session, |record| record.off = None).unwrap();
    // Too slow once.
    let before = now_ms();
    hold_within("codex", &at.session, &at.lab.dir, Duration::ZERO);
    let rest = at.record().rest;
    assert!(rest >= before + HOLD_REST && rest <= now_ms() + HOLD_REST, "{rest}");
    // That look goes on, and is over before the next is asked for.
    assert!(comes(|| held(&at)));
    change("codex", &at.session, |record| record.held = Vec::new()).unwrap();
    hold("codex", &at.session, &at.lab.dir);
    assert!(!held(&at) && at.record().rest == rest);
    // And again once that is over.
    change("codex", &at.session, |record| record.rest = now_ms() - 1.0).unwrap();
    at.keeps_ahead();
    assert!(held(&at));
}

#[test]
fn what_the_core_tells_is_read_as_it_was_told() {
    let told = Told { terminal: 7, at: 1_766_500_000_123.0, works: true, fresh: true, agent: "pi".into(), session: "0197".into(), folder: "/work/“orbit”".into(), of: vec![3, 1] };
    assert_eq!(Told::of(&told.line()), Some(told));
    assert_eq!(Told::of("{\"terminal\":7}"), None);
    assert_eq!(Told::of("nonsense"), None);
}

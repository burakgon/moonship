//! A start that waits for its person, where what is kept of it cannot be read
//! for a moment.
use super::super::reads_back::{apart, unread_for_a_moment};
use super::super::cloning::{self, Job};
use super::*;
use crate::layout::{Layout, Resume};
use std::path::PathBuf;

/// A start that waits for a clone which goes on: its key, and the files that
/// tell how far that is, of which the last is the clone's own.
pub(crate) fn waits_for_a_clone(lab: &Path) -> (String, [PathBuf; 2]) {
    let (id, key) = ("c".repeat(32), "d".repeat(32));
    let mut record = Record::new(&key, r#"{"kind":"clone","folder":"/work/gum","address":"charmbracelet/gum","start":{"agent":"chat:claude","words":"Fix the login"}}"#);
    record.set("step", step::COMING);
    record.set("id", id.as_str());
    record.set("chat", "e".repeat(32));
    record.write().unwrap();
    let pid = std::process::id() as i32;
    let pid_started = crate::sys::process(pid).unwrap().started;
    let job = Job { id: id.clone(), folder: "/work/gum".into(), state: "running".into(), started: now_ns() / 1_000_000_000, pid, pid_started, whole: 40, ..Job::default() };
    assert!(job.save() && cloning::belongs(&id, &key));
    let files = [lab.join("state/restore.projects.begun").join(&key), lab.join("state/restore.projects.clones").join(&id)];
    (key, files)
}

/// A repository was cloned alone: whoever starts an agent in it first is asked
/// whether its folder is trusted. As that start comes, it cannot be read that
/// it is to ask.
#[test]
fn nothing_begins_unasked_in_a_clone_where_it_cannot_be_read_whether_it_asks() {
    apart(module_path!(), "nothing_begins_unasked_in_a_clone_where_it_cannot_be_read_whether_it_asks", |lab| {
        let (id, key) = ("c".repeat(32), "d".repeat(32));
        let mut record = Record::new(&key, r#"{"kind":"clone","folder":"/work/gum","address":"charmbracelet/gum"}"#);
        record.set("id", id.as_str());
        record.write().unwrap();
        assert!(cloning::belongs(&id, &key));
        let files = [lab.join("state/restore.projects.begun").join(&key), lab.join("state/restore.projects.clones").join(format!("{id}.key"))];
        assert!(unread_for_a_moment(&files[0], || asks_first(&key)).is_err(), "it would be in the list, and not ask");
        asks_first(&key).unwrap();
        let (mut core, _moonship) = UnixStream::pair().unwrap();
        let mut begins = |id: &str| first_start(&mut core, "share", id, "", &[]);
        for file in &files {
            assert!(matches!(unread_for_a_moment(file, || begins(&id)), Some(Err(_))), "{file:?}");
            assert!(place::asks(&id).unwrap().is_some());
        }
        assert!(begins(&"f".repeat(32)).is_none(), "any other begins as ever");
    });
}

/// The same where its order is damaged, and never reads again: its person is
/// asked, and once they answered any other begins there as ever.
#[test]
fn a_clone_whose_order_is_damaged_asks_once() {
    apart(module_path!(), "a_clone_whose_order_is_damaged_asks_once", |lab| {
        for (n, left) in [&b""[..], &[0; 90], b"{\"key\":", b"{\"key\":\"another\",\"asks\":false}", &[0xff; 9]].into_iter().enumerate() {
            let (id, key) = (format!("{:032x}", n + 1), format!("{:032x}", n + 90));
            let job = Job { id: id.clone(), folder: "/work/gum".into(), shown: "https://github.com/charmbracelet/gum".into(), state: "done".into(), started: now_ns() / 1_000_000_000 - 2 * 86_400, ..Job::default() };
            assert!(job.save() && cloning::belongs(&id, &key));
            std::fs::create_dir_all(lab.join("state/restore.projects.begun")).unwrap();
            crate::restore::write(&lab.join("state/restore.projects.begun").join(&key), left).unwrap();
            cloning::sweep();
            for _ in 0..2 {
                let asks = place::asks(&id).unwrap().unwrap_or_else(|| panic!("nobody is asked: {left:?}"));
                assert_eq!(["id", "folder", "address"].map(|word| asks.str(word).to_owned()), [&*id, "/work/gum", "github.com/charmbracelet/gum"]);
            }
            assert_eq!(std::fs::read(lab.join("state/restore.projects.begun").join(format!("{key}.aside-1"))).unwrap(), left);
            Record::change(&key, |record| record.set("asks", false)).unwrap();
            assert!(place::asks(&id).unwrap().is_none(), "{left:?}");
        }
    });
}

/// A clone did not come to its end two days ago, and a person wrote something
/// for what was to start in it: for thirty days they can have it back. As a
/// window looks through the clones, that start's own file cannot be read.
#[test]
fn a_start_that_waits_outlives_a_moment_in_which_its_file_could_not_be_read() {
    apart(module_path!(), "a_start_that_waits_outlives_a_moment_in_which_its_file_could_not_be_read", |lab| {
        let (id, key) = ("c".repeat(32), "d".repeat(32));
        let mut record = Record::new(&key, r#"{"kind":"clone","folder":"/work/gum","address":"charmbracelet/gum","start":{"agent":"chat:claude","words":"Fix the login"}}"#);
        record.set("step", step::COMING);
        record.set("chat", "e".repeat(32));
        record.set("words", true);
        record.write().unwrap();
        let job = Job { id: id.clone(), folder: "/work/gum".into(), shown: "https://github.com/charmbracelet/gum".into(), state: "failed".into(), why: "github.com did not answer.".into(), started: now_ns() / 1_000_000_000 - 2 * 86_400, ..Job::default() };
        assert!(job.save() && cloning::belongs(&id, &key));
        let told = || coming::entries(&|_| false).iter().filter(|one| one.flag("words")).count();
        cloning::sweep();
        assert_eq!(told(), 1, "before anything went wrong");
        unread_for_a_moment(&lab.join("state/restore.projects.begun").join(&key), cloning::sweep);
        assert_eq!(told(), 1);
    });
}

/// The program of a start begins again, as after a restart, and what is kept of
/// the start cannot be read in that moment. Taken for one that is over, its agent
/// would begin where the clone goes on still, in a folder nobody was asked about.
#[test]
fn a_start_whose_order_cannot_be_read_is_none_that_is_over() {
    apart(module_path!(), "a_start_whose_order_cannot_be_read_is_none_that_is_over", |lab| {
        let (key, [order, _]) = waits_for_a_clone(lab);
        let told = || format!("{:?}", place::waiting(&key));
        assert!(told().contains("Fix the login"), "{}", told());
        let unread = unread_for_a_moment(&order, told);
        assert!(unread.contains("Permission denied"), "{unread}");
    });
}

/// The program of a start ended after its conversation was there and before that
/// had what was ordered. Whoever has the start back has those words.
#[test]
fn what_was_ordered_is_given_back_where_its_conversation_does_not_have_it_yet() {
    apart(module_path!(), "what_was_ordered_is_given_back_where_its_conversation_does_not_have_it_yet", |lab| {
        let (_, [_, job]) = waits_for_a_clone(lab);
        let id = job.file_name().unwrap().to_str().unwrap().to_owned();
        assert!(Job { state: "failed".into(), ..Job::load(&id).unwrap() }.save());
        let (mut core, _moonship) = UnixStream::pair().unwrap();
        let mut said = |lines: &str| {
            let conversation = journal::path(&"e".repeat(32)).unwrap();
            std::fs::create_dir_all(conversation.parent().unwrap()).unwrap();
            std::fs::write(conversation, lines).unwrap();
            let told = J::parse(&coming::answer(&mut core, &id).unwrap()).unwrap();
            told.arr("said").iter().map(|said| said.as_str().unwrap().to_owned()).collect::<Vec<_>>().join(" ")
        };
        let (head, asked) = (r#"{"agent":"claude"}"#, r#"{"id":"i1","kind":"user","at":1,"key":"k","text":"Fix it","state":"waiting"}"#);
        assert_eq!(["".to_owned(), format!("{head}\n")].map(|lines| said(&lines)), ["Fix the login"; 2]);
        // As it says it itself from then on, also where nothing is left of it.
        assert_eq!(said(&format!("{head}\n{asked}\n")), "Fix it");
        assert_eq!(said(&format!("{head}\n{asked}\n{{\"id\":\"i1\",\"kind\":\"gone\",\"at\":-1}}\n")), "");
    });
}

/// As whoever has such a start back is told all of it, and has it put away after
/// that, its conversation cannot be read, or what stood in its field.
#[test]
fn no_part_is_given_back_for_all_that_was_written_to_a_start() {
    apart(module_path!(), "no_part_is_given_back_for_all_that_was_written_to_a_start", |lab| {
        let (_, [_, job]) = waits_for_a_clone(lab);
        let id = job.file_name().unwrap().to_str().unwrap().to_owned();
        assert!(Job { state: "failed".into(), ..Job::load(&id).unwrap() }.save());
        let conversation = journal::path(&"e".repeat(32)).unwrap();
        let draft = conversation.with_extension("").join("draft.json");
        std::fs::create_dir_all(draft.parent().unwrap()).unwrap();
        let asked = |id: &str, text: &str| format!("{{\"id\":\"{id}\",\"kind\":\"user\",\"at\":1,\"key\":\"{id}\",\"text\":\"{text}\",\"state\":\"waiting\"}}\n");
        std::fs::write(&conversation, [r#"{"agent":"claude"}"#, "\n", &asked("i1", "Fix the login"), &asked("i2", "And its test")].concat()).unwrap();
        std::fs::write(&draft, r#"{"text":"And then"}"#).unwrap();
        let (mut core, _moonship) = UnixStream::pair().unwrap();
        for file in [&conversation, &draft] {
            let told = unread_for_a_moment(file, || coming::answer(&mut core, &id));
            assert!(told.is_err(), "{}: {told:?}", file.display());
        }
        let told = J::parse(&coming::answer(&mut core, &id).unwrap()).unwrap();
        assert_eq!((told.arr("said").len(), told.get("draft").and_then(|draft| draft.str("text"))), (2, Some("And then")));
    });
}

/// A start was ordered without a word, and its person wrote one since, in its
/// chat or in the field of that: whoever sees that it failed puts one away for
/// which nothing was written.
#[test]
fn a_start_says_that_something_was_written_for_it_also_where_that_cannot_be_read() {
    apart(module_path!(), "a_start_says_that_something_was_written_for_it_also_where_that_cannot_be_read", |lab| {
        let (_, [_, job]) = waits_for_a_clone(lab);
        let id = job.file_name().unwrap().to_str().unwrap().to_owned();
        assert!(Job { state: "failed".into(), ..Job::load(&id).unwrap() }.save());
        let conversation = journal::path(&"e".repeat(32)).unwrap();
        let draft = conversation.with_extension("").join("draft.json");
        std::fs::create_dir_all(draft.parent().unwrap()).unwrap();
        let wrote = || coming::entries(&|_| false).iter().map(|one| one.flag("words")).collect::<Vec<_>>();
        let head = "{\"agent\":\"claude\"}\n";
        for (said, field, has) in [
            ("", r#"{"text":" "}"#, false),
            ("", r#"{"text":"And then"}"#, true),
            ("{\"id\":\"i1\",\"kind\":\"user\",\"at\":1,\"text\":\"Fix it\",\"state\":\"waiting\"}\n", "{}", true),
        ] {
            std::fs::write(&conversation, [head, said].concat()).unwrap();
            std::fs::write(&draft, field).unwrap();
            assert_eq!(wrote(), [has], "{said}{field}");
            for file in [&conversation, &draft] {
                assert_eq!(unread_for_a_moment(file, wrote), [true], "{said}{field}: {}", file.display());
            }
        }
    });
}

/// Writes what comes back after a restart with one tab alone, which has the chat
/// `chat`.
fn a_tab_of(lab: &Path, chat: &str) -> PathBuf {
    let waits = lab.join("state/restore.waits/1/restore");
    std::fs::create_dir_all(waits.parent().unwrap()).unwrap();
    let mut layout = Layout::default();
    layout.add(1);
    let argv = ["moonship", "chat", "--open", chat].map(str::to_owned).to_vec();
    layout.set_resume(1, 9, Resume { started: 1, depth: 1, uid: 501, time: 1, argv, cwd: "/work".into(), folder: String::new() });
    crate::restore::write(&waits, &crate::restore::encode((7, 50), &layout, &[], &Default::default(), &Default::default())).unwrap();
    waits
}

/// While Moonship is closed no program has the conversation of a start that
/// waits for its clone, which goes on all the same. It was stopped a second
/// later, and what it had brought was taken away.
#[test]
fn nothing_was_left_whose_tab_may_come_back() {
    apart(module_path!(), "nothing_was_left_whose_tab_may_come_back", |lab| {
        let (key, _) = waits_for_a_clone(lab);
        let waits = a_tab_of(lab, &"e".repeat(32));
        assert!(!abandoned(&key));
        assert!(!unread_for_a_moment(&waits, || abandoned(&key)), "nobody knows which tabs come back");
        std::fs::remove_dir_all(lab.join("state/restore.waits")).unwrap();
        assert!(abandoned(&key));
    });
}

/// Two starts wait for their clones, and nobody came back to them for a month.
/// The tab of one is among those that come back after a restart.
#[test]
fn what_a_tab_waits_for_is_there_for_as_long_as_that_may_come_back() {
    apart(module_path!(), "what_a_tab_waits_for_is_there_for_as_long_as_that_may_come_back", |lab| {
        let month = 31 * 86_400;
        let (named, other) = ("d".repeat(32), "e".repeat(32));
        for (id, key, chat) in [("a".repeat(32), &named, "1".repeat(32)), ("b".repeat(32), &other, "2".repeat(32))] {
            let mut record = Record::new(key, r#"{"kind":"clone","folder":"/work/gum","address":"charmbracelet/gum","start":{"agent":"chat:claude","words":"Fix the login"}}"#);
            record.set("step", step::COMING);
            record.set("chat", chat);
            record.write().unwrap();
            let file = std::fs::File::options().append(true).open(lab.join("state/restore.projects.begun").join(key)).unwrap();
            file.set_modified(std::time::SystemTime::now() - Duration::from_secs(month)).unwrap();
            assert!(Job { id: id.clone(), folder: "/work/gum".into(), state: "failed".into(), started: now_ns() / 1_000_000_000 - month, ..Job::default() }.save() && cloning::belongs(&id, key));
        }
        let waits = a_tab_of(lab, &"1".repeat(32));
        let sweep = || {
            cloning::sweep();
            Record::sweep(&[]);
        };
        let there = || [&named, &other].map(|key| (Record::read(key).is_some(), cloning::list_jobs().iter().any(|job| cloning::key_of(&job.id).as_ref() == Some(key))));
        unread_for_a_moment(&waits, sweep);
        assert_eq!(there(), [(true, true); 2], "nobody knows which are named");
        sweep();
        assert_eq!(there(), [(true, true), (false, false)]);
        std::fs::remove_file(&waits).unwrap();
        sweep();
        assert_eq!(there(), [(false, false); 2]);
    });
}

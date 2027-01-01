use super::*;

fn asked(profile: &str, profiles: &[&str]) -> Entry {
    let title = profile.to_uppercase();
    Entry { profile: profile.into(), profiles: profiles.iter().map(|id| (*id).to_owned()).collect(), title, from: "1.0.0".into(), to: "1.1.0".into(), ..Entry::default() }
}

fn states(book: &Book) -> Vec<String> {
    book.entries.iter().map(|entry| format!("{} {:?}", entry.profile, entry.state)).collect()
}

/// A book where `codex` runs, `pi` waits for two at work and `claude`, laid
/// beside the old one, waits for its turn.
fn three() -> Book {
    let mut book = Book::default();
    let claude = Entry { beside: true, ..asked("claude", &["claude"]) };
    assert!(book.start(vec![asked("codex", &["codex", "codex@work"]), asked("pi", &["pi"]), claude]).is_empty());
    let first = book.next(|entry| if entry.profile == "pi" { 2 } else { 0 }).unwrap();
    let entry = book.get_mut(first).unwrap();
    (entry.state, entry.terminal) = (State::Runs, Some(7));
    assert_eq!(book.next(|entry| if entry.profile == "codex" { 0 } else { 2 }), None);
    book
}

#[test]
fn one_runs_at_a_time_and_one_that_waits_for_agents_holds_up_no_other() {
    let mut book = three();
    assert_eq!(states(&book), ["codex Runs", "pi Waits(2)", "claude Queued"]);
    book.get_mut(1).unwrap().state = State::Done;
    // Agents of Claude Code are at work too: it does not matter to it.
    assert_eq!(book.next(|_| 2), Some(3));
    let claude = book.get_mut(3).unwrap();
    claude.state = State::Runs;
    // Its agents came to rest while another runs: its turn comes.
    assert_eq!(book.next(|_| 0), None);
    assert_eq!(states(&book), ["codex Done", "pi Queued", "claude Runs"]);
    book.get_mut(3).unwrap().state = State::Failed("The disk is full".into());
    assert_eq!(book.next(|_| 1), None);
    // The person will not wait.
    book.get_mut(2).unwrap().now = true;
    assert_eq!(book.next(|_| 1), Some(2));
}

/// `moonship agents update pi --anyway`, while the page has it wait.
#[test]
fn one_that_waits_begins_once_it_is_asked_for_without_a_wait() {
    let mut book = three();
    book.get_mut(1).unwrap().state = State::Done;
    assert_eq!(book.next(|entry| if entry.profile == "pi" { 2 } else { 0 }), Some(3));
    book.get_mut(3).unwrap().state = State::Done;
    assert!(book.start(vec![asked("pi", &["pi"])]).is_empty());
    assert_eq!(book.next(|_| 2), None);
    assert!(book.start(vec![Entry { now: true, ..asked("pi", &["pi"]) }]).is_empty());
    assert_eq!(book.next(|_| 2), Some(2));
    assert_eq!(book.entries.len(), 3);
}

#[test]
fn a_program_under_way_is_not_taken_in_twice_and_the_next_begin_with_an_empty_book() {
    let mut book = three();
    // Another window, or another profile of the same program.
    assert!(book.start(vec![asked("codex@work", &["codex@work", "codex"]), asked("pi", &["pi"]), asked("agy", &["agy"])]).is_empty());
    assert_eq!(book.entries.iter().map(|entry| (entry.id, entry.profile.as_str())).collect::<Vec<_>>(), [(1, "codex"), (2, "pi"), (3, "claude"), (4, "agy")]);
    for entry in &mut book.entries {
        entry.state = State::Failed("The disk is full".into());
    }
    // What it printed goes with it, where nobody sees its Terminal.
    book.entries[1].terminal = Some(8);
    book.entries[1].shown = true;
    assert_eq!(book.start(vec![asked("pi", &["pi"])]), [7]);
    assert_eq!(states(&book), ["pi Queued"]);
    assert_eq!(book.entries[0].id, 5);
    assert!(book.start(Vec::new()).is_empty() && book.under_way());
}

#[test]
fn one_that_did_not_begin_can_be_taken_out_and_one_that_failed_tried_again() {
    let mut book = three();
    assert!(book.out(1).is_err() && book.out(9).is_err());
    book.out(2).unwrap();
    assert_eq!(states(&book), ["codex Runs", "claude Queued"]);
    assert!(book.again(1).is_err());
    book.get_mut(1).unwrap().state = State::Failed("The network could not be reached".into());
    assert_eq!(book.again(1), Ok(Some(7)));
    assert_eq!((states(&book)[0].as_str(), book.entries[0].terminal), ("codex Queued", None));
    // What is over goes, one or all, and what is under way stays.
    book.entries[0].state = State::Done;
    assert!(book.away(Some(3)).is_empty() && book.entries.len() == 2);
    assert!(book.away(None).is_empty());
    assert_eq!(states(&book), ["claude Queued"]);
}

#[test]
fn what_is_told_is_read_back_and_a_word_of_a_later_version_goes_on() {
    let mut book = three();
    book.entries[2].state = State::Asks("Update now? [y/N]".into());
    book.entries[1].state = State::Quiet(3);
    book.entries.push(Entry { id: 9, state: State::Failed("“/opt” is not yours".into()), kept: 2, shown: true, terminal: Some(4), ..asked("agy", &["agy"]) });
    book.entries.push(Entry { id: 10, kind: Kind::Install, state: State::Cut(RESTARTED.into()), now: true, from: String::new(), to: String::new(), ..asked("kimi", &["kimi"]) });
    assert_eq!(read(&told(&book.entries)), book.entries);
    assert!(told(&[]).is_empty() && read("").is_empty() && read("[{\"id\":1}]").is_empty());
    assert_eq!(read(r#"[{"id":1,"profile":"pi","state":"dreams"}]"#)[0].state, State::Runs);
    // What asks for one says nothing that only its computer knows.
    let word = book.entries[3].asked();
    assert!(!word.contains("\"id\"") && !word.contains("terminal") && !word.contains("state"), "{word}");
    assert_eq!(Entry::from_asked(&word), Some(asked("agy", &["agy"])));
    assert!(Entry::from_asked("{}").is_none() && Entry::from_asked("codex").is_none());
}

#[test]
fn a_restart_cuts_what_was_under_way_and_says_by_what() {
    let mut book = three();
    book.entries[2].state = State::Done;
    let (mine, boot) = ((40, 1_000_000), 5_000_000_000);
    let text = book.text(mine, boot);
    // The Core alone was replaced: all goes on.
    assert_eq!(Book::of_text(&text, mine, boot), Some(book.clone()));
    // The computer restarted, a day later: nothing runs, and what went well
    // is not told of any more.
    let after = Book::of_text(&text, (41, 9), boot + 86_400_000_000).unwrap();
    assert_eq!(states(&after), ["codex Cut(\"the computer restarted\")", "pi Cut(\"the computer restarted\")"]);
    assert!(after.entries.iter().all(|entry| entry.terminal.is_none() && !entry.shown));
    // Moonship alone was closed; the clock was put right by a second.
    let closed = Book::of_text(&text, (41, 9), boot + 1_000_000).unwrap();
    assert_eq!(states(&closed)[0], "codex Cut(\"Moonship ended\")");
    // As 0.42.2 kept it on a Mac, which knew no start of the computer.
    let unknown = Book::of_text(&book.text(mine, 0), (41, 9), boot).unwrap();
    assert_eq!(states(&unknown)[0], "codex Cut(\"Moonship ended\")");
    // Its numbers go on, so that no window mistakes one for another.
    let mut closed = closed;
    closed.start(vec![asked("pi", &["pi"])]);
    assert_eq!(closed.entries[0].id, 4);
    assert_eq!(Book::of_text("not JSON", mine, boot), None);
}

#[test]
fn an_empty_book_leaves_no_file() {
    let folder = std::env::temp_dir().join(format!("moonship-updates-{}", std::process::id()));
    let file = Store::new(folder.join("updates"));
    let book = three();
    book.keep(&file, (1, 2), 3).unwrap();
    assert_eq!(Book::load(&file, (1, 2), 3), Ok(book));
    Book::default().keep(&file, (1, 2), 3).unwrap();
    assert!(!file.path().exists() && Book::default().keep(&file, (1, 2), 3).is_ok());
    assert_eq!(Book::load(&file, (1, 2), 3), Ok(Book::default()));
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_book_that_cannot_be_read_is_not_an_empty_one_and_is_not_written_over() {
    use std::os::unix::fs::PermissionsExt;
    let folder = std::env::temp_dir().join(format!("moonship-updates-unread-{}", std::process::id()));
    let (file, book) = (Store::new(folder.join("updates")), three());
    let mode = |mode| std::fs::set_permissions(file.path(), std::fs::Permissions::from_mode(mode)).unwrap();
    book.keep(&file, (1, 2), 3).unwrap();
    mode(0o000);
    let said = Book::load(&file, (1, 2), 3).unwrap_err().to_string();
    assert!(said.starts_with("Cannot read ") && said.ends_with("Nothing was changed."), "{said}");
    assert!(Book::default().keep(&file, (1, 2), 3).is_err());
    mode(0o600);
    assert_eq!(Book::load(&file, (1, 2), 3), Ok(book));
    // What reads as nothing is kept under another name.
    std::fs::write(file.path(), "{\"updates\":[").unwrap();
    assert_eq!(Book::load(&file, (1, 2), 3), Ok(Book::default()));
    assert_eq!(std::fs::read_to_string(folder.join("updates.aside-1")).unwrap(), "{\"updates\":[");
    std::fs::remove_dir_all(&folder).unwrap();
}

/// As 0.42.2 and 0.47.0 wrote it: before and after what comes by itself.
#[test]
fn what_an_older_version_kept_of_its_updates_reads_as_it_was_meant() {
    let first = r#"{"keeper":42,"since":"123","boot":"0","last":1,"updates":[{"id":1,"kind":"update","profile":"pi","title":"Pi","from":"1.0.0","to":"1.1.0","state":"runs","terminal":7}]}"#;
    assert_eq!(Book::of_text(first, (42, 123), 0).unwrap().running().unwrap().terminal, Some(7));
    let after = Book::of_text(first, (43, 124), 0).unwrap();
    assert_eq!((after.entries[0].terminal, after.entries[0].state.clone()), (None, State::Cut(STOPPED.into())));
    let later = r#"{"keeper":42,"since":"123","boot":"1000000","last":3,"updates":[{"id":3,"kind":"moonship","profile":"moonship","title":"Moonship","from":"0.47.0","to":"0.48.0","state":"failed","says":"Offline","by_itself":true,"at":99}],"tried":[{"kind":"moonship","profile":"moonship","on":"","to":"0.48.0","times":3}],"looked":95}"#;
    let mut after = Book::of_text(later, (43, 124), 500_000_000).unwrap();
    assert_eq!(after.looked, 95);
    // It was tried often enough, and the next one was not.
    let entry = after.entries[0].clone();
    assert!(!after.found(vec![entry.clone()]).0 && after.found(vec![Entry { to: "0.49.0".into(), ..entry }]).0);
}

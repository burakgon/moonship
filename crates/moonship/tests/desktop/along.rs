//! What a workspace has in its window goes along to another one, and back as
//! that closes: what was written and not sent, saved or committed, what can
//! be undone yet, what is open, and what is on its way. One goes on there
//! where one was here.
use super::closing::{lives, press_offer, shell, toasts};
use super::own_window::{kept_tabs, listed, main_window, numbers, open, project, within};
use super::pages::{done, opens, page_tabs, pages, tabs};
use super::shipping::{git_in, repository, shell_in};
use super::talking::{COMMAND, OPTION, RUNNING, SHIFT, composer, first_in_view, one_question, play, press};
use super::*;

/// All that a window shows, but for how long ago something was: a minute goes
/// by while a slow computer still puts it there. Nor what it keeps of chats
/// behind others, which it lets go of by itself.
fn shows(app: &mut App) -> Vec<String> {
    let ago = |word: &str| word == "now" || word.strip_suffix('m').is_some_and(|minutes| minutes.parse::<u8>().is_ok());
    app.scene().trim_start_matches("ok ").lines().filter(|line| !line.starts_with("talks-held ")).map(|line| line.split(' ').map(|word| if ago(word) { "ago" } else { word }).collect::<Vec<_>>().join(" ")).collect()
}

/// Waits until a window shows what it did, and tells what differs else.
#[track_caller]
fn same(app: &mut App, before: &[String]) {
    let deadline = patience();
    loop {
        let now = shows(app);
        if now == before {
            return;
        }
        if std::time::Instant::now() > deadline {
            let gone: Vec<_> = before.iter().filter(|line| !now.contains(line)).collect();
            let new: Vec<_> = now.iter().filter(|line| !before.contains(line)).collect();
            panic!("gone: {gone:#?}\nnew: {new:#?}");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// What a window shows once nothing moves in it any more. The panel at its
/// right says nothing of its folder until it has read that, on another
/// computer after a while, and then that it reads; so do the page of New
/// Work of the project's branches and the page of changes of its lines.
#[track_caller]
fn at_rest(app: &mut App) -> Vec<String> {
    let reads = |line: &String| [" Reading changes…", " Reading…", " · …"].iter().any(|end| line.ends_with(end)) || line.starts_with("new-workspace page ") && line.ends_with(" reading");
    let read = |now: &[String]| now.iter().filter(|line| line.starts_with("ship")).count() != 1 && !now.iter().any(reads);
    let mut before = shows(app);
    until(|| {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let now = shows(app);
        // The bar one scrolled goes by itself a moment later.
        let rests = now == before && read(&now) && !now.iter().any(|line| line.starts_with("scroller "));
        before = now;
        rests
    });
    before
}

/// Takes a project or a workspace out of the window and puts it in again:
/// the window shows what it did.
#[track_caller]
pub(super) fn round_trip(app: &mut App, holds: &str) {
    let before = at_rest(app);
    app.ask(&format!("round-trip {holds}"));
    same(app, &before);
}

/// Closes a window of its own. The main one has all of it then, and shows
/// what it did: one goes back to it there.
#[track_caller]
pub(super) fn give_back(app: &mut App, own: u32, back: impl FnOnce(&mut App)) {
    let before = tabs(app);
    assert_eq!(within(app, own, |app| app.ask("quit")).trim(), "ok");
    until(|| numbers(app) == [1]);
    assert_eq!(tabs(app), before);
    back(app);
    until(|| tabs(app) != before);
}

/// The same as the next thing the window does, after the input of the same
/// turn: a line of the control channel is obeyed at once, and what it presses
/// or types is an event that comes after all of them.
pub(super) fn then_round_trip(holds: &str) -> String {
    format!("window 1 round-trip {holds}")
}

fn to_orbit(app: &mut App) {
    app.back_to("local.Orbit");
}

/// Opens a window whose things are held back on their way to it: it knows
/// its computer's list, and waits for them.
#[track_caller]
pub(super) fn begin(app: &mut App, holds: &str) -> u32 {
    let own = app.ask(&format!("open-window {holds}")).trim().trim_start_matches("ok ").parse().unwrap();
    within(app, own, |app| {
        app.ask("resize 1280 800");
        see(app, "\nprojects-ready");
    });
    assert!(app.ask("windows").contains(" awaits "));
    own
}

pub(super) fn workspace(host: &Client, folder: &str) -> String {
    format!("workspace {}", listed(host, folder, "id"))
}

/// Opens a file from the panel and waits for its text.
#[track_caller]
pub(super) fn open_file(app: &mut App, name: &str) {
    app.show_files(&format!("file {name}"));
    app.click(&format!("explorer-file {name}"));
    until(|| app.scene().contains("\nfiles-lines ") && app.scene().contains(&format!("\nfile-tab {name} ")));
}

/// What the file in front says.
pub(super) fn text(app: &mut App) -> String {
    app.ask("select-all");
    app.ask("copy").trim_start_matches("ok ").trim_end().trim_end_matches("\\n").to_owned()
}

pub(super) const PRIMARY: usize = if cfg!(target_os = "macos") { 1 << 20 } else { 1 << 18 };

fn undo(app: &mut App) {
    press(app, 0x06, PRIMARY, ["z", "z", "Z"]);
}

fn redo(app: &mut App) {
    press(app, 0x06, PRIMARY | SHIFT, ["z", "z", "Z"]);
}

/// A file with words in it that are not saved is the same one in the window
/// it goes to: what was written there is there, and each Undo takes back
/// what was written before it went. So it is back in the main window.
#[test]
fn a_file_not_saved_goes_along_and_back_with_its_undo() {
    let host = Client::new();
    let there = terminal_in(&host, "Orbit", "Shell");
    std::fs::write(host.0.join("Orbit/notes.txt"), "Original\n").unwrap();
    let beside = terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &there);
    app.ask("focus in");
    open_file(&mut app, "notes.txt");
    app.ask("select-all");
    app.ask("commit one");
    type_keys(&mut app, " two");
    assert_eq!(text(&mut app), "one two");
    round_trip(&mut app, &workspace(&host, "Orbit"));
    undo(&mut app);
    assert_eq!(text(&mut app), "one");
    redo(&mut app);

    let own = open(&mut app, &workspace(&host, "Orbit"));
    // The place before it is in front in the main window, and nothing asks
    // there about a file it does not have.
    see(&mut app, &format!("\npane {beside} "));
    assert!(!app.scene().contains("\nfile-tab "), "{}", app.scene());
    within(&mut app, own, |app| {
        app.ask("focus in");
        see(app, "\nfile-tab notes.txt ");
        assert_eq!(text(app), "one two");
        undo(app);
        assert_eq!(text(app), "one");
        redo(app);
        type_keys(app, " three");
        assert_eq!(text(app), "one two three");
    });
    assert_eq!(std::fs::read_to_string(host.0.join("Orbit/notes.txt")).unwrap(), "Original\n");
    give_back(&mut app, own, to_orbit);
    app.click("file-tab notes.txt");
    until(|| app.scene().contains("\nfiles-lines "));
    assert_eq!(text(&mut app), "one two three");
    for says in ["one two", "one", "Original"] {
        undo(&mut app);
        assert_eq!(text(&mut app), says);
    }
}

/// A conversation long enough to scroll.
fn long() -> String {
    let mut set = Vec::new();
    for k in 0..14 {
        set.push(format!(r#"{{"id":"u{k}","kind":"user","text":"Question {k}","files":[],"state":"sent"}}"#));
        set.push(format!(r#"{{"id":"t{k}","kind":"turn","began":-60000,"ms":4000,"end":"done"}}"#));
        set.push(format!(r#"{{"id":"x{k}","kind":"text","turn":"t{k}","text":"Answer {k}."}}"#));
    }
    format!("{}\n{}\n", r#"{"agent":"claude","name":"Claude Code"}"#, format_args!(r#"{{"after":0,"state":{{"can":["stop","queue"],"form":"chat"}},"set":[{}]}}"#, set.join(",")))
}

/// What is chosen on the card of a question, without its place.
fn chosen(app: &mut App) -> Option<String> {
    let scene = app.scene();
    let line = scene.lines().find(|line| line.starts_with("talk-ask "))?;
    line.split_once(" at ").map(|(_, says)| says.split(" guarded ").next().unwrap().to_owned())
}

/// A chat is the same one in the window it goes to: the words in its field
/// and where they go on, the row one was reading, and the choice made on its
/// card and not sent yet.
#[test]
fn a_chat_goes_along_with_its_field_its_card_and_the_place_one_was_reading() {
    let host = Client::new();
    let there = play(&host, &long());
    let beside = terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &there);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("commit half thought");
    for _ in 0.."thought".len() {
        send_key(&mut app, 0x7b, 0);
    }
    // A chat that has nothing in it yet does not move.
    see(&mut app, "\ntalk-text ");
    let [x, y, w, h] = rect_of(&app.scene(), "talk-column ");
    app.ask(&format!("wheel {} {} 9", x + w / 2, y + h / 3));
    see(&mut app, "follow false");
    let read = first_in_view(&mut app);
    round_trip(&mut app, &workspace(&host, "Orbit"));

    let own = open(&mut app, &workspace(&host, "Orbit"));
    see(&mut app, &format!("\npane {beside} "));
    within(&mut app, own, |app| {
        app.ask("focus in");
        assert_eq!(composer(app), "half thought");
        assert_eq!(first_in_view(app), read);
        app.ask("commit a ");
        assert_eq!(composer(app), "half a thought");
    });
    give_back(&mut app, own, |app| app.click(&format!("agent local.{there}")));
    assert_eq!(composer(&mut app), "half a thought");
    assert_eq!(first_in_view(&mut app), read);
    app.ask("commit good ");
    assert_eq!(composer(&mut app), "half a good thought");
    drop(app);

    let host = Client::new();
    let (mut app, there) = one_question(&host);
    let beside = terminal_in(&host, "Atlas", "Notes");
    host.ok(&["write", &there, "ask one\r"]);
    see(&mut app, "\ntalk-ask ");
    until(|| app.scene().contains(" guarded false"));
    // None is lit before the keys go to one: the first press is for the first.
    for _ in 0..2 {
        press(&mut app, 0x7d, 0, ["\u{f701}"; 3]);
    }
    let choice = chosen(&mut app).unwrap();
    assert!(choice.starts_with("1 "), "{choice}");
    let own = open(&mut app, &workspace(&host, "Orbit"));
    see(&mut app, &format!("\npane {beside} "));
    within(&mut app, own, |app| {
        app.ask("focus in");
        assert_eq!(chosen(app), Some(choice.clone()));
        press(app, 0x7e, 0, ["\u{f700}"; 3]);
        assert!(chosen(app).unwrap().starts_with("0 "));
    });
    give_back(&mut app, own, |app| app.click(&format!("agent local.{there}")));
    assert!(chosen(&mut app).unwrap().starts_with("0 "));
    app.ask("focus in");
    press(&mut app, 0x24, COMMAND, ["\r"; 3]);
    until(|| std::fs::read_to_string(host.0.join("claude.log")).unwrap().contains("answers Tea or coffee? = Tea"));
}

/// A message that waits in a chat and is being changed is changed in the
/// other window too: Return puts it back into its place in the queue.
#[test]
fn a_waiting_message_that_is_being_changed_goes_along() {
    let host = Client::new();
    let there = play(&host, RUNNING);
    let mut app = main_window(&host, &there);
    app.ask("focus in");
    see(&mut app, "\ntalk-step i3 ");
    // Their words, without who sent them.
    let order = |app: &mut App| {
        let words = |line: &str| line.strip_prefix("talk-waiting ")?.splitn(6, ' ').nth(5)?.rsplit(": ").next().map(str::to_owned);
        app.scene().lines().filter_map(words).collect::<Vec<_>>()
    };
    for words in ["Then the changelog", "And the old numbers"] {
        host.ok(&["chat", "give", &there, words]);
    }
    until(|| order(&mut app).len() == 2);
    press(&mut app, 0x7e, OPTION, ["\u{f700}"; 3]);
    until(|| composer(&mut app) == "And the old numbers" && order(&mut app) == ["Then the changelog"]);
    let own = open(&mut app, &workspace(&host, "Orbit"));
    within(&mut app, own, |app| {
        app.ask("focus in");
        assert_eq!((composer(app), order(app)), ("And the old numbers".into(), vec!["Then the changelog".to_owned()]));
        app.ask("commit  too");
        press(app, 0x24, 0, ["\r"; 3]);
        until(|| composer(app).is_empty() && order(app) == ["Then the changelog", "And the old numbers too"]);
    });
    assert_eq!(host.ok(&["chat", "read", &there, "--json"]).matches("And the old numbers").count(), 1);
}

/// What is typed right before a Terminal goes to another window gets to it,
/// and one types on there in the same line; on another computer, too.
#[test]
fn a_line_begun_in_a_terminal_goes_on_in_the_other_window() {
    let pair = Pair::new();
    for host in [&pair.here, &pair.there] {
        let there = terminal_in(host, "Orbit", "Shell");
        let beside = terminal_in(host, "Atlas", "Notes");
        host.ok(&["focus", &there]);
        let on: &[&str] = if std::ptr::eq(host, &pair.here) { &["app", "--control"] } else { &["--on", "studio", "app", "--control"] };
        let mut app = App::start(&pair.here, on);
        app.ask("resize 1280 800");
        see(&mut app, &format!("\npane {there} "));
        see(&mut app, "\nprojects-ready");
        let before = at_rest(&mut app);
        let holds = workspace(host, "Orbit");
        let trip = format!("round-trip {holds}");
        // Twice: what is typed after the first trip still waits for the
        // screen of a Terminal far away as the second one begins.
        let held = std::ptr::eq(host, &pair.there).then(|| pause_bridge(&pair));
        for line in ["commit begun ", &trip, "commit here ", &trip, "commit still "] {
            app.ask(line);
        }
        drop(held);
        until(|| rows_of(host, &there).contains("begunherestill"));
        same(&mut app, &before);
        app.at_once(&["commit and ".into(), format!("open-window {holds}")]);
        until(|| numbers(&mut app).len() == 2);
        let own = numbers(&mut app)[1];
        within(&mut app, own, |app| {
            app.ask("resize 1280 800");
            app.ask("focus in");
            see(app, &format!("\npane {there} "));
            app.ask("commit there");
        });
        until(|| rows_of(host, &there).contains("begunherestillandthere"));
        assert!(!rows_of(host, &beside).contains("there"));
    }
}

/// Lines one is asked about before they are pasted are pasted nowhere once
/// their Terminal is in another window: that one says so.
#[test]
fn lines_asked_about_are_pasted_nowhere_once_their_terminal_is_elsewhere() {
    let host = Client::new();
    let there = terminal_in(&host, "Orbit", "Shell");
    let beside = terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &there);
    app.ask("focus in");
    app.ask("paste one\rtwo");
    see(&mut app, "\npaste review ");
    let own = open(&mut app, &workspace(&host, "Orbit"));
    see(&mut app, &format!("\npane {beside} "));
    assert!(!app.scene().contains("\npaste review "), "{}", app.scene());
    within(&mut app, own, |app| see(app, "Window changed · nothing pasted"));
    for id in [&there, &beside] {
        assert_eq!(rows_of(&host, id), "");
    }
}

/// Where one read back in a Terminal, in front or behind another tab, one
/// reads on in the window it goes to; and each tab is in front there as it
/// was here.
#[test]
fn the_place_one_was_reading_in_a_terminal_goes_along() {
    use super::reading::{first_row, logs, read_earlier};
    let host = Client::new();
    assert_eq!(logs(&host, "local"), "1");
    let other = terminal_in(&host, "Orbit", "Editor");
    let beside = terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, "1");
    let holds = workspace(&host, "Orbit");
    let row = read_earlier(&mut app, &host, "local", 194);
    round_trip(&mut app, &holds);
    until(|| first_row(&mut app) == row);
    app.click(&format!("tab {other}"));
    see(&mut app, &format!("\npane {other} "));
    let own = open(&mut app, &holds);
    see(&mut app, &format!("\npane {beside} "));
    within(&mut app, own, |app| {
        app.ask("focus in");
        assert_eq!(tabs(app).1, other);
        app.click("tab 1");
        until(|| app.scene().contains("\npane 1 ") && first_row(app) == row);
    });
    give_back(&mut app, own, to_orbit);
    assert_eq!(tabs(&mut app).1, "1");
    until(|| app.scene().contains("\npane 1 ") && first_row(&mut app) == row);
}

/// What a window began for a workspace goes on as that closes: the main one
/// says there how it ended. Here a deletion that the project's own action
/// does not let go on.
#[test]
fn what_was_begun_in_a_window_that_closes_ends_in_the_main_one() {
    let host = Client::new();
    let folder = super::upkeep::searched(&host);
    let may = host.0.join("may");
    let command = format!("while [ ! -e '{}' ]; do sleep 0.05; done; echo Not yet; exit 3", may.display());
    host.ok(&["projects", "actions", host.0.join("Orbit").to_str().unwrap(), "add", "Archive", &command, "--when", "deleting"]);
    let beside = terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &beside);
    let own = open(&mut app, &project(&host, "Orbit"));
    within(&mut app, own, |app| {
        app.ask("focus in");
        super::upkeep::ask(app, "local.Search", "Delete…");
        app.click("delete confirm");
        until(|| app.row("local.Search").is_some_and(|row| row.says == "Deleting…"));
        app.ask("quit");
    });
    until(|| numbers(&mut app) == [1]);
    until(|| app.row("local.Search").is_some_and(|row| row.says == "Deleting…"));
    std::fs::write(&may, "").unwrap();
    see(&mut app, "“Search” is still there");
    see(&mut app, "Archive ended with 3, so nothing was deleted. It said: Not yet");
    assert!(folder.is_dir());
    assert!(app.row("local.Search").is_some_and(|row| row.says != "Deleting…"));
}

/// The notes on the lines of a file, one of them written yet, and what is
/// written for a commit. In the main window another workspace has its own.
#[test]
fn notes_on_lines_and_the_words_of_a_commit_go_along() {
    let host = Client::new();
    let folder = repository(&host, "Orbit");
    std::fs::write(folder.join("README.md"), "one\ntwo\nthree\n").unwrap();
    let there = shell_in(&host, &folder);
    let beside = shell_in(&host, &repository(&host, "Atlas"));
    std::fs::write(host.0.join("Atlas/README.md"), "two\n").unwrap();
    let mut app = main_window(&host, &beside);
    app.ask("focus in");
    see(&mut app, "\nship message ");
    app.click("ship message");
    app.ask("commit Of Atlas");
    host.ok(&["focus", &there]);
    see(&mut app, &format!("\npane {there} "));
    until(|| !message(&mut app).contains("Of Atlas"));
    app.click("ship message");
    app.ask("commit Half a thought");
    open_file(&mut app, "README.md");
    super::handing::file_note(&mut app, 1, "Why this line?");
    super::handing::choose_line(&mut app, 3);
    app.click("file addnote");
    see(&mut app, "\nfile-note-writing ");
    app.ask("commit And this");
    let notes = super::handing::file_notes(&mut app);
    round_trip(&mut app, &workspace(&host, "Orbit"));

    let own = open(&mut app, &workspace(&host, "Orbit"));
    see(&mut app, &format!("\npane {beside} "));
    app.click("button changes");
    until(|| message(&mut app) == "Of Atlas");
    within(&mut app, own, |app| {
        app.ask("focus in");
        assert_eq!(super::handing::file_notes(app), notes);
        see(app, "\nfile-note-writing ");
        app.ask("commit  one?");
        app.click("file savenote");
        see(app, "\nfile-note 3-3 ");
        app.click("button changes");
        until(|| message(app) == "Half a thought");
        app.click("ship message");
        app.ask("commit , finished");
        assert_eq!(message(app), "Half a thought, finished");
    });
    give_back(&mut app, own, to_orbit);
    app.click("file-tab README.md");
    until(|| message(&mut app) == "Half a thought, finished");
    let notes = super::handing::file_notes(&mut app);
    assert!(notes.len() == 2 && notes[0].ends_with("Why this line?") && notes[1].ends_with("And this one?"), "{notes:?}");
    host.ok(&["focus", &beside]);
    until(|| message(&mut app) == "Of Atlas");
}

/// What is written for a commit.
pub(super) fn message(app: &mut App) -> String {
    let scene = app.scene();
    let line = scene.lines().find_map(|line| line.strip_prefix("ship message ")).unwrap_or_default();
    let text = line.split_once("text").map_or("", |(_, text)| text).trim();
    text.rfind("| ").map_or(text, |at| &text[..at]).trim().to_owned()
}

/// A tab closed a moment ago is offered back in the window its workspace
/// goes to, and its program runs on until then.
#[test]
fn a_tab_closed_a_moment_ago_can_be_brought_back_after_the_move() {
    let host = Client::new();
    let [one, two] = ["Editor", "Server"].map(|title| shell(&host, title));
    let beside = terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &two);
    app.ask("focus in");
    let holds = workspace(&host, "Orbit");
    app.ask("command 7");
    until(|| tabs(&mut app).0 == [one.clone()]);
    assert_eq!(toasts(&mut app), ["Closed “Server” | Undo"]);
    round_trip(&mut app, &holds);
    let own = open(&mut app, &holds);
    see(&mut app, &format!("\npane {beside} "));
    assert!(toasts(&mut app).is_empty(), "{}", app.scene());
    within(&mut app, own, |app| {
        app.ask("focus in");
        assert_eq!((tabs(app).0, toasts(app)), (vec![one.clone()], vec!["Closed “Server” | Undo".to_owned()]));
        assert!(lives(&host, &two));
        press_offer(app);
        until(|| tabs(app) == (vec![one.clone(), two.clone()], two.clone()));
        app.ask("command 7");
        until(|| tabs(app).0 == [one.clone()]);
    });
    // Its window closes: the main one offers it now, and ends it once
    // nobody took it back.
    within(&mut app, own, |app| app.ask("quit"));
    until(|| numbers(&mut app) == [1]);
    assert_eq!(toasts(&mut app), ["Closed “Server” | Undo"]);
    press_offer(&mut app);
    until(|| tabs(&mut app) == (vec![one.clone(), two.clone()], two.clone()));
    app.ask("command 7");
    until(|| tabs(&mut app).0 == [one.clone()] && lives(&host, &two));
    open(&mut app, &holds);
    until(|| !lives(&host, &two));
    assert!(lives(&host, &one));
}

/// Several closed in a row come back one after the other there too, the last
/// one first; and what was closed of another workspace is offered where that
/// is.
#[test]
fn tabs_closed_in_a_row_come_back_where_their_workspace_goes() {
    let host = Client::new();
    let [one, two, three] = ["Editor", "Server", "Tests"].map(|title| shell(&host, title));
    std::fs::create_dir_all(host.0.join("Atlas")).unwrap();
    let [notes, plans] = ["Notes", "Plans"].map(|title| {
        let id = shell_in(&host, &host.0.join("Atlas"));
        host.ok(&["rename", &id, title]);
        id
    });
    let mut app = main_window(&host, &plans);
    app.ask("focus in");
    app.ask("command 7");
    until(|| tabs(&mut app).0 == [notes.clone()]);
    to_orbit(&mut app);
    for left in [vec![one.clone(), two.clone()], vec![one.clone()]] {
        let last = tabs(&mut app).0.pop().unwrap();
        app.click(&format!("button {last}.close"));
        until(|| tabs(&mut app).0 == left);
    }
    assert_eq!(toasts(&mut app), ["Closed “Server” | Undo"]);
    let holds = workspace(&host, "Orbit");
    app.ask(&format!("round-trip {holds}"));
    assert_eq!(toasts(&mut app), ["Closed “Server” | Undo"]);
    let own = open(&mut app, &holds);
    until(|| toasts(&mut app) == ["Closed “Plans” | Undo"]);
    let all = [one.clone(), two.clone(), three.clone()];
    within(&mut app, own, |app| {
        app.ask("focus in");
        assert_eq!((tabs(app).0, toasts(app)), (vec![one.clone()], vec!["Closed “Server” | Undo".to_owned()]));
        press_offer(app);
        until(|| tabs(app).0 == [one.clone(), two.clone()] && toasts(app) == ["Closed “Tests” | Undo"]);
        press_offer(app);
        until(|| tabs(app).0 == all && toasts(app).is_empty());
        for left in [2, 1] {
            let last = tabs(app).0.pop().unwrap();
            app.click(&format!("button {last}.close"));
            until(|| tabs(app).0.len() == left);
        }
        app.ask("quit");
    });
    // What comes is offered before what was closed here.
    until(|| numbers(&mut app) == [1]);
    for (offers, then) in [("Closed “Server” | Undo", Some("Closed “Tests” | Undo")), ("Closed “Tests” | Undo", Some("Closed “Plans” | Undo")), ("Closed “Plans” | Undo", None)] {
        assert_eq!(toasts(&mut app), [offers]);
        press_offer(&mut app);
        until(|| toasts(&mut app).first().map(String::as_str) == then);
    }
    assert!([&one, &two, &three, &notes, &plans].iter().all(|id| lives(&host, id)));
    to_orbit(&mut app);
    assert_eq!(tabs(&mut app).0, all);
}

/// Words given to an agent that sleeps wait for it in the window that has it,
/// through every move, and go in once it is awake: also where one turned to
/// another tab meanwhile.
#[test]
fn what_was_sent_to_a_sleeper_goes_in_where_its_workspace_goes() {
    use super::sleeping::{bar_says, beside_a_shell, computer, hold, let_go_on};
    const WAITS: &str = "What you sent goes to the agent";
    for (turned_away, closes) in [(false, false), (false, true), (true, false), (true, true)] {
        let host = computer();
        let (mut app, login) = beside_a_shell(&host);
        terminal_in(&host, "Atlas", "Notes");
        super::handing::note(&mut app, "Why this line?");
        hold(&host);
        app.click("notes-head send");
        bar_says(&mut app, &login, "waking | Waking…");
        see(&mut app, WAITS);
        if turned_away {
            app.click("tab 1");
            see(&mut app, "\npane-keys 1 ");
        }
        let holds = workspace(&host, "Orbit");
        app.ask(&format!("round-trip {holds}"));
        assert_eq!(app.scene().contains(WAITS), !turned_away, "{}", app.scene());
        let own = open(&mut app, &holds);
        within(&mut app, own, |app| {
            app.ask("focus in");
            until(|| app.scene().contains(WAITS) != turned_away);
        });
        assert!(!app.scene().contains(WAITS), "{}", app.scene());
        let has = if closes {
            within(&mut app, own, |app| app.ask("quit"));
            until(|| numbers(&mut app) == [1]);
            to_orbit(&mut app);
            1
        } else {
            own
        };
        within(&mut app, has, |app| {
            if turned_away {
                app.click(&format!("tab {login}"));
            }
            see(app, WAITS);
            assert!(!rows_of(&host, &login).contains("Whythisline?"));
            let_go_on(&host);
            until(|| rows_of(&host, &login).contains("Whythisline?"));
            until(|| !app.scene().contains(WAITS));
        });
    }
}

/// An agent that is put to sleep in a window that closes then: the main one
/// says that it sleeps, and its Undo there wakes it.
#[test]
fn an_agent_put_to_sleep_as_its_window_closes_is_told_of_in_the_main_one() {
    use super::sleeping::{SLEEP, agent, computer, until_offered};
    let host = computer();
    let login = agent(&host, "Orbit", "Fix the login", "Fixed the login test.", "");
    let beside = terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &beside);
    let own = open(&mut app, &workspace(&host, "Orbit"));
    within(&mut app, own, |app| {
        app.click(&format!("tab {login}"));
        see(app, &format!("\npane-keys {login} "));
        until_offered(app, &format!("tab {login}"), "Put to Sleep");
    });
    app.at_once(&[format!("window {own} {SLEEP}"), format!("window {own} quit")]);
    until(|| numbers(&mut app) == [1]);
    until(|| toasts(&mut app) == ["“Fix the login” is asleep. | Undo"]);
    let state = |app: &mut App| agent_row(app, &format!("local.{login}")).and_then(|row| row.split(' ').next().map(str::to_owned));
    until(|| state(&mut app).as_deref() == Some("asleep"));
    press_offer(&mut app);
    until(|| state(&mut app).as_deref() == Some("quiet"));
}

/// What is written for a new workspace is where its project is: in a window
/// of the project's own, and in the main one as that closes. What is started
/// in the project's window is in that.
#[test]
fn new_work_written_for_a_project_is_in_the_window_that_has_it() {
    use super::starting::{RETURN, new_card, orbit, words};
    let host = Client::new();
    let mut app = orbit(&host);
    let beside = terminal_in(&host, "Atlas", "Notes");
    host.ok(&["focus", "1"]);
    until(|| app.row("local.Orbit").is_some_and(|row| row.front) && app.row("local.Atlas").is_some());
    app.ask("focus in");
    new_card(&mut app);
    app.ask("commit Fix the");
    round_trip(&mut app, &project(&host, "Orbit"));
    // A window of the project's folder alone does not take it.
    let own = open(&mut app, &workspace(&host, "Orbit"));
    assert_eq!(words(&mut app), "Fix the");
    within(&mut app, own, |app| app.ask("quit"));
    until(|| numbers(&mut app) == [1]);

    let own = open(&mut app, &project(&host, "Orbit"));
    see(&mut app, &format!("\npane {beside} "));
    assert!(!app.scene().contains("new-workspace page "));
    within(&mut app, own, |app| {
        app.ask("focus in");
        assert_eq!(words(app), "Fix the");
        app.ask("commit  build");
    });
    within(&mut app, own, |app| app.ask("quit"));
    until(|| numbers(&mut app) == [1]);
    assert!(!app.scene().contains("new-workspace page "));
    app.click("project-new local.Orbit");
    until(|| page_of(&mut app).as_deref() == Some("Orbit"));
    assert_eq!(words(&mut app), "Fix the build");

    let own = open(&mut app, &project(&host, "Orbit"));
    within(&mut app, own, |app| {
        app.ask("focus in");
        assert_eq!(words(app), "Fix the build");
        app.ask(RETURN);
        until(|| app.row("local.Fix_the_build").is_some_and(|row| row.front));
    });
    until(|| app.row("local.Fix_the_build").is_some_and(|row| !row.front));
    see(&mut app, &format!("\npane {beside} "));
}

/// Pages of the browser go to another window as they are: none is closed or
/// opened anew, one stands beside its Terminal there, and a note begun on an
/// element is written on. So they come back. A page that an agent opens is
/// in the window that has the agent.
#[test]
fn pages_of_the_browser_go_along_and_an_agents_opens_where_the_agent_is() {
    let host = Client::new();
    let mut app = super::pages::two(&host);
    let beside = terminal_in(&host, "Atlas", "Notes");
    until(|| app.row("local.Atlas").is_some());
    app.ask("focus in");
    opens(&mut app, "agent 1 http://localhost:5173/docs");
    app.add_tab("Browser");
    until(|| pages(&mut app).len() == 2 && page_tabs(&mut app).0.len() == 2);
    // Beside the session, where it stands in the other window, too.
    app.click("button browser.beside");
    until(|| pages(&mut app).iter().all(|(.., place)| place == "beside |"));
    let front = page_tabs(&mut app).1;
    let number = pages(&mut app).into_iter().find(|(key, ..)| *key == front).unwrap().1;
    app.ask(&format!("page point {number} 2"));
    see(&mut app, "\nbrowser-elements ");
    app.click("browser-elements-button note-1");
    app.ask("commit Make it");
    let note = |app: &mut App| app.scene().lines().find(|line| line.starts_with("browser-element 1 ")).and_then(|line| line.split_once("note=")).map(|(_, note)| note.to_owned());
    let was = (pages(&mut app), page_tabs(&mut app), tabs(&mut app));
    round_trip(&mut app, &project(&host, "Orbit"));

    let own = open(&mut app, &project(&host, "Orbit"));
    see(&mut app, &format!("\npane {beside} "));
    assert!(pages(&mut app).is_empty(), "{}", app.scene());
    within(&mut app, own, |app| app.ask("resize 1600 900"));
    let agents = app.ask("page agent 2 http://localhost:5173/more").trim_start_matches("ok").trim().to_owned();
    within(&mut app, own, |app| {
        app.ask("focus in");
        assert_eq!(note(app).as_deref(), Some("Make it"));
        app.ask("commit  blue");
        assert_eq!(note(app).as_deref(), Some("Make it blue"));
        until(|| pages(app).iter().any(|(_, page, place)| *page == agents && place == "beside |"));
        assert_eq!((pages(app).into_iter().filter(|(_, page, _)| *page != agents).collect::<Vec<_>>(), tabs(app)), (was.0.clone(), was.2.clone()));
        assert_eq!((page_tabs(app).0[..2].to_vec(), page_tabs(app).1), was.1);
        see(app, &format!("\nbrowser-pane {number} "));
        // The browser tells the window that has a page what becomes of it.
        app.ask(&format!("page title {number} Flight control"));
        see(app, " front Flight control\n");
    });
    assert!(pages(&mut app).is_empty(), "{}", app.scene());

    within(&mut app, own, |app| app.ask("quit"));
    until(|| numbers(&mut app) == [1]);
    // What was over the page is over nothing else here.
    assert!(!app.scene().contains("\nbrowser-pane ") && note(&mut app).is_none(), "{}", app.scene());
    app.back_to("local.Orbit");
    see(&mut app, &format!("\nbrowser-pane {number} "));
    until(|| note(&mut app).as_deref() == Some("Make it blue"));
    assert_eq!(pages(&mut app).into_iter().filter(|(_, page, _)| *page != agents).collect::<Vec<_>>(), was.0);
    let done = done(&mut app);
    assert!(!done.contains("close ") && done.matches("new ").count() == 1, "{done}");
}

/// A page opened in a window of its own beside one that came along there is a
/// tab of its own in the main window too, once that window closes and what it
/// has comes where another workspace has a page.
#[test]
fn a_page_opened_in_a_window_of_its_own_is_a_tab_of_its_own_once_that_closes() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Editor");
    let notes = terminal_in(&host, "Atlas", "Notes");
    host.ok(&["focus", &notes]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("page on");
    app.ask("focus in");
    for (row, count) in [("local.Atlas", 1), ("local.Orbit", 2)] {
        app.back_to(row);
        app.add_tab("Browser");
        until(|| pages(&mut app).len() == count);
    }
    let own = open(&mut app, &workspace(&host, "Orbit"));
    let numbers_of = |app: &mut App| pages(app).into_iter().map(|(_, page, _)| page).collect::<Vec<_>>();
    within(&mut app, own, |app| {
        app.ask("focus in");
        app.add_tab("Browser");
        until(|| numbers_of(app) == ["500002", "500003"]);
        app.ask("quit");
    });
    until(|| numbers(&mut app) == [1]);
    until(|| numbers_of(&mut app) == ["500001", "500002", "500003"]);
    let mut keys: Vec<String> = pages(&mut app).into_iter().map(|(key, ..)| key).collect();
    keys.dedup();
    assert_eq!(keys.len(), 3, "{}", app.scene());
}

/// Another chat with the same words behind it, in a folder of its own.
fn chat_in(host: &Client, folder: &str) -> String {
    let path = host.0.join(folder);
    std::fs::create_dir_all(&path).unwrap();
    let script = host.0.join("chat.jsonl");
    let out = host.command(&["open", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--play", script.to_str().unwrap()]).current_dir(path).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// Whether a window hears someone say these words.
fn listens(app: &mut App, words: &str) -> bool {
    app.scene().lines().any(|line| line.starts_with("voice listening ") && line.contains(words))
}

/// Whether a chat was told them.
fn said(host: &Client, chat: &str, words: &str) -> bool {
    host.ok(&["chat", "read", chat]).contains(words)
}

/// What one says goes on being heard as the chat it is said to goes to
/// another window, and lands in it.
#[test]
fn what_one_says_is_heard_on_in_the_window_its_chat_goes_to() {
    const WORDS: &str = "Read the notes too";
    let host = Client::new();
    let (mut app, there) = super::talking::a_chat_that_hears(&host, super::talking::DONE, WORDS);
    let beside = chat_in(&host, "Atlas");
    until(|| app.row("local.Atlas").is_some_and(|row| row.state == "done"));
    app.ask("command 390");
    until(|| listens(&mut app, WORDS));
    round_trip(&mut app, &workspace(&host, "Orbit"));
    let own = open(&mut app, &workspace(&host, "Orbit"));
    see(&mut app, "\nvoice idle ");
    within(&mut app, own, |app| {
        app.ask("focus in");
        assert!(listens(app, WORDS), "{}", app.scene());
        app.ask("command 390");
        see(app, "\nvoice idle ");
    });
    until(|| said(&host, &there, WORDS));
    assert!(!said(&host, &beside, WORDS));
}

/// There is one microphone. Whoever talks in a second window is heard there,
/// and what was said in the first lands where it was said.
#[test]
fn talking_in_one_window_ends_it_in_the_other() {
    const WORDS: &str = "Read the notes too";
    let host = Client::new();
    let (mut app, there) = super::talking::a_chat_that_hears(&host, super::talking::DONE, WORDS);
    let beside = chat_in(&host, "Atlas");
    let own = open(&mut app, &workspace(&host, "Orbit"));
    until(|| tabs(&mut app).1 == beside);
    see(&mut app, "\ntalk-composer ");
    for (first, second, chat) in [(1, own, &beside), (own, 1, &there)] {
        within(&mut app, first, |app| {
            app.ask("command 390");
            until(|| listens(app, WORDS));
        });
        assert!(!said(&host, chat, WORDS));
        within(&mut app, second, |app| {
            app.ask("command 390");
            until(|| listens(app, WORDS));
        });
        until(|| said(&host, chat, WORDS));
        let hears = [first, second].map(|window| within(&mut app, window, |app| listens(app, WORDS)));
        assert_eq!(hears, [false, true]);
        within(&mut app, second, |app| press(app, 0x35, 0, ["\u{1b}"; 3]));
        within(&mut app, second, |app| see(app, "\nvoice idle "));
    }
}

/// Files on their way to a Terminal of another computer are written there by
/// the window that has it by then, also as one closes.
#[test]
fn files_on_their_way_to_another_computer_go_along_with_their_terminal() {
    let (pair, hold) = super::dropping::holding(super::dropping::PART, Default::default());
    terminal_in(&pair.there, "Atlas", "There");
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\npane 1 ");
    see(&mut app, "\nprojects-ready");
    let notes = pair.here.0.join("notes.txt");
    std::fs::write(&notes, "the steps\n").unwrap();
    let drop_there = |app: &mut App| {
        let [x, y, w, h] = super::dropping::pane(app);
        app.ask(&format!("drop {} {}\tfile:{}", x + w / 2, y + h / 2, notes.display()));
    };
    let sends = "\npane-sending 1 Sending a file to studio… ";
    let written = |times: usize| {
        let taken = super::dropping::taken(&pair.there);
        let rows = rows_of(&pair.there, "1");
        taken.len() == times && taken.iter().all(|path| rows.matches(&dropped(path).replace(' ', "")).count() == 1)
    };
    // What goes over holds up all behind it: the window is there before.
    let given = pair.here.0.join("given");
    std::fs::write(&given, "").unwrap();
    app.ask(&format!("hold-back give {}", given.display()));
    let own = begin(&mut app, &format!("workspace {}", listed(&pair.there, "Atlas", "id")));
    drop_there(&mut app);
    see(&mut app, sends);
    std::fs::remove_file(&given).unwrap();
    within(&mut app, own, |app| see(app, sends));
    assert!(!app.scene().contains("\npane-sending "), "{}", app.scene());
    std::fs::remove_file(&hold).unwrap();
    until(|| written(1));

    std::fs::write(&hold, "").unwrap();
    within(&mut app, own, |app| {
        app.ask("focus in");
        drop_there(app);
        see(app, sends);
        app.ask("quit");
    });
    until(|| numbers(&mut app) == [1]);
    app.back_to("studio.Atlas");
    see(&mut app, sends);
    std::fs::remove_file(&hold).unwrap();
    until(|| written(2));
}

/// All a window can have of a project at once, taken out and put in again:
/// a split with one Pane zoomed, a file not saved, a chat with words in its
/// field, a page beside a Terminal, the panel with a commit's words, a tab
/// closed a moment ago, and where one was before.
#[test]
fn a_round_trip_leaves_the_window_as_it_was() {
    let host = Client::new();
    let folder = repository(&host, "Orbit");
    std::fs::write(folder.join("README.md"), "two\n").unwrap();
    let chat = play(&host, &long());
    let [one, two, three] = ["Editor", "Server", "Logs"].map(|title| shell(&host, title));
    host.ok(&["join", &two, &one, "right"]);
    let beside = terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &chat);
    app.ask("resize 1600 900");
    app.ask("page on");
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("commit half a thought");
    app.ask(&format!("page agent {three} http://localhost:5173/docs"));
    until(|| pages(&mut app).len() == 1);
    see(&mut app, "\nship message ");
    app.click("ship message");
    app.ask("commit Draw less");
    open_file(&mut app, "README.md");
    app.ask("select-all");
    app.ask("commit three");
    app.click(&format!("tab {three}"));
    see(&mut app, &format!("\npane {three} "));
    app.click(&format!("tab {one}"));
    see(&mut app, &format!("\npane {one} "));
    app.ask("command 40");
    see(&mut app, &format!("\nzoomed {one} "));
    // That something is half written in the chat its row says a moment later.
    see(&mut app, &format!("\nrow-draft local.{chat} "));
    let holds = [project(&host, "Orbit"), workspace(&host, "Orbit")];
    for holds in &holds {
        round_trip(&mut app, holds);
    }
    // Behind the file in front, and with a tab closed a moment ago.
    app.click("file-tab README.md");
    until(|| app.scene().contains("\nfiles-lines "));
    for holds in &holds {
        round_trip(&mut app, holds);
    }
    app.click(&format!("tab {chat}"));
    see(&mut app, "\ntalk-composer ");
    for holds in &holds {
        round_trip(&mut app, holds);
    }
    // Between two windows, and back: what the main one said before, as one
    // comes there from another workspace.
    app.back_to("local.Atlas");
    see(&mut app, &format!("\npane {beside} "));
    app.click(&format!("agent local.{chat}"));
    see(&mut app, "\ntalk-composer ");
    let before = at_rest(&mut app);
    for holds in &holds {
        let own = open(&mut app, holds);
        see(&mut app, &format!("\npane {beside} "));
        within(&mut app, own, |app| app.ask("quit"));
        until(|| numbers(&mut app) == [1]);
        app.click(&format!("agent local.{chat}"));
        same(&mut app, &before);
    }
    // A Pane that is zoomed is so in the window it goes to.
    app.click(&format!("tab {one}"));
    see(&mut app, &format!("\npane {one} "));
    if !app.scene().contains("\nzoomed ") {
        app.ask("command 40");
    }
    see(&mut app, &format!("\nzoomed {one} "));
    let own = open(&mut app, &holds[1]);
    within(&mut app, own, |app| see(app, &format!("\nzoomed {one} ")));
}

/// Where what was in front has gone to a window of its own, one looks at what
/// was in front before it, and not at the next of the list: also at the file
/// that was open there.
#[test]
fn where_the_one_in_front_went_what_was_there_before_is_in_front() {
    let host = Client::new();
    let there = ["Atlas", "Borealis", "Comet", "Delta"].map(|name| terminal_in(&host, name, "Shell"));
    std::fs::write(host.0.join("Atlas/notes.txt"), "Original\n").unwrap();
    let mut app = main_window(&host, &there[0]);
    app.ask("focus in");
    open_file(&mut app, "notes.txt");
    app.back_to("local.Comet");
    see(&mut app, &format!("\npane {} ", there[2]));
    assert!(!app.scene().contains("\nfiles-lines "));
    open(&mut app, &workspace(&host, "Comet"));
    until(|| app.row("local.Atlas").is_some_and(|row| row.front));
    see(&mut app, "\nfiles-lines ");
    assert_eq!(text(&mut app), "Original");
}

/// A name that is written as its tab goes to another window is the new one:
/// the field for it stays with neither.
#[test]
fn a_name_that_is_being_written_is_kept_as_its_tab_goes() {
    let host = Client::new();
    let there = terminal_in(&host, "Orbit", "Shell");
    terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &there);
    app.ask("focus in");
    app.ask("command 44");
    see(&mut app, "\nrename card ");
    app.ask("commit Logs");
    let own = open(&mut app, &workspace(&host, "Orbit"));
    assert!(!app.scene().contains("\nrename card "), "{}", app.scene());
    within(&mut app, own, |app| {
        until(|| app.scene().lines().any(|line| line.starts_with(&format!("tab {there} ")) && line.ends_with(" Logs")));
        assert!(!app.scene().contains("\nrename card "), "{}", app.scene());
    });
}

/// What comes back to a window that shows nothing is in front there, as it was
/// in the one that closed.
#[test]
fn what_comes_back_to_a_window_that_shows_nothing_is_in_front_there() {
    let host = Client::new();
    let there = terminal_in(&host, "Orbit", "Shell");
    std::fs::write(host.0.join("Orbit/notes.txt"), "Original\n").unwrap();
    let mut app = main_window(&host, &there);
    let shared = open(&mut app, &project(&host, "Orbit"));
    let own = open(&mut app, &workspace(&host, "Orbit"));
    within(&mut app, own, |app| {
        app.ask("focus in");
        open_file(app, "notes.txt");
        app.ask("select-all");
        app.ask("commit one");
    });
    within(&mut app, shared, |app| assert!(!app.scene().contains("\npane ") && !app.scene().contains("\nfile-tab "), "{}", app.scene()));
    within(&mut app, own, |app| app.ask("quit"));
    until(|| numbers(&mut app) == [1, shared]);
    within(&mut app, shared, |app| {
        see(app, "\nfiles-lines ");
        assert_eq!(text(app), "one");
    });
}

/// A window that closes before it was given anything, or before it took what
/// is on its way to it, leaves all of it where it was, and in front.
#[test]
fn a_window_that_closes_too_early_leaves_everything_where_it_was() {
    for held in ["give", "part"] {
        let host = Client::new();
        let there = terminal_in(&host, "Orbit", "Shell");
        std::fs::write(host.0.join("Orbit/notes.txt"), "Original\n").unwrap();
        let beside = terminal_in(&host, "Atlas", "Notes");
        let mut app = main_window(&host, &beside);
        host.ok(&["focus", &there]);
        see(&mut app, &format!("\npane {there} "));
        app.ask("focus in");
        open_file(&mut app, "notes.txt");
        app.ask("select-all");
        app.ask("commit one");
        type_keys(&mut app, " two");
        let before = at_rest(&mut app);
        let hold = host.0.join("hold");
        std::fs::write(&hold, "").unwrap();
        app.ask(&format!("hold-back {held} {}", hold.display()));
        let own = begin(&mut app, &workspace(&host, "Orbit"));
        if held == "give" {
            std::thread::sleep(std::time::Duration::from_millis(200));
            same(&mut app, &before);
        } else {
            see(&mut app, &format!("\npane {beside} "));
        }
        within(&mut app, own, |app| {
            assert!(!app.scene().contains("\npane ") && !app.scene().contains("\nfile-tab "), "{}", app.scene());
            app.ask("quit");
        });
        std::fs::remove_file(&hold).unwrap();
        until(|| numbers(&mut app) == [1]);
        same(&mut app, &before);
        undo(&mut app);
        assert_eq!(text(&mut app), "one");
    }
}

/// The window that has a workspace closes as another opens for that, before
/// it gave it: the one that has everything then gives it.
#[test]
fn a_window_that_closes_before_it_gave_has_the_next_one_give() {
    let host = Client::new();
    let there = terminal_in(&host, "Orbit", "Shell");
    std::fs::write(host.0.join("Orbit/notes.txt"), "Original\n").unwrap();
    let beside = terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &there);
    let shared = open(&mut app, &project(&host, "Orbit"));
    within(&mut app, shared, |app| {
        app.ask("focus in");
        open_file(app, "notes.txt");
        app.ask("select-all");
        app.ask("commit one");
    });
    let hold = host.0.join("hold");
    std::fs::write(&hold, "").unwrap();
    app.ask(&format!("hold-back give {}", hold.display()));
    let own = begin(&mut app, &workspace(&host, "Orbit"));
    within(&mut app, shared, |app| app.ask("quit"));
    std::fs::remove_file(&hold).unwrap();
    until(|| numbers(&mut app) == [1, own]);
    within(&mut app, own, |app| {
        app.ask("focus in");
        see(app, "\nfile-tab notes.txt ");
        app.click("file-tab notes.txt");
        until(|| app.scene().contains("\nfiles-lines "));
        assert_eq!(text(app), "one");
    });
    see(&mut app, &format!("\npane {beside} "));
    assert!(!app.scene().contains("\nfile-tab "), "{}", app.scene());
}

/// A window of a workspace closes before it took what is on its way to it,
/// and that of its project, which opened meanwhile, has it from then on:
/// behind what it has in front.
#[test]
fn what_a_window_did_not_take_moves_nothing_that_is_in_front_where_it_goes() {
    let host = Client::new();
    let orbit = repository(&host, "Orbit");
    git_in(&orbit, &host.0, &["worktree", "add", "-q", "-b", "fix", "../fix"]);
    let [there, fix, beside] = [("Orbit", "Shell"), ("fix", "Fix"), ("Atlas", "Notes")].map(|(folder, name)| terminal_in(&host, folder, name));
    let mut app = main_window(&host, &beside);
    for id in [&fix, &there] {
        host.ok(&["focus", id]);
        see(&mut app, &format!("\npane {id} "));
    }
    app.ask("focus in");
    open_file(&mut app, "README.md");
    app.ask("select-all");
    app.ask("commit one");
    let hold = host.0.join("hold");
    std::fs::write(&hold, "").unwrap();
    app.ask(&format!("hold-back part {}", hold.display()));
    let own = begin(&mut app, &workspace(&host, "Orbit"));
    see(&mut app, &format!("\npane {fix} "));
    let shared = begin(&mut app, &project(&host, "Orbit"));
    see(&mut app, &format!("\npane {beside} "));
    within(&mut app, own, |app| app.ask("quit"));
    std::fs::remove_file(&hold).unwrap();
    until(|| numbers(&mut app) == [1, shared]);
    within(&mut app, shared, |app| {
        see(app, &format!("\npane {fix} "));
        at_rest(app);
        see(app, &format!("\npane {fix} "));
        app.back_to("local.Orbit");
        app.click("file-tab README.md");
        see(app, "\nfiles-lines ");
        assert_eq!(text(app), "one");
    });
}

/// A press that leads to a window before that has what it opened for is done
/// there once it has it: what was pressed last is in front.
#[test]
fn a_press_that_leads_to_a_window_on_its_way_is_done_once_it_has_its_own() {
    let host = Client::new();
    repository(&host, "Orbit");
    let chat = play(&host, &long());
    let shell = shell(&host, "Shell");
    let beside = terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &shell);
    let hold = host.0.join("hold");
    std::fs::write(&hold, "").unwrap();
    app.ask(&format!("hold-back part {}", hold.display()));
    let own = begin(&mut app, &workspace(&host, "Orbit"));
    see(&mut app, &format!("\npane {beside} "));
    app.click(&format!("agent local.{chat}"));
    app.still();
    std::fs::remove_file(&hold).unwrap();
    within(&mut app, own, |app| {
        see(app, "\ntalk-composer ");
        at_rest(app);
        see(app, "\ntalk-composer ");
    });
    see(&mut app, &format!("\npane {beside} "));
}

/// The background program ends while what a window opened for is on its way
/// to it, and with that every Terminal: what was written is there still as
/// the window closes, also where the main one has gone over to the next
/// background program by then.
#[test]
fn what_is_on_its_way_as_the_background_program_ends_is_not_lost() {
    for gone_over in [false, true] {
        let host = Client::new();
        let there = terminal_in(&host, "Orbit", "Shell");
        std::fs::write(host.0.join("Orbit/notes.txt"), "Original\n").unwrap();
        let beside = terminal_in(&host, "Atlas", "Notes");
        let mut app = main_window(&host, &beside);
        host.ok(&["focus", &there]);
        see(&mut app, &format!("\npane {there} "));
        app.ask("focus in");
        open_file(&mut app, "notes.txt");
        app.ask("select-all");
        app.ask("commit one");
        let hold = host.0.join("hold");
        std::fs::write(&hold, "").unwrap();
        app.ask(&format!("hold-back part {}", hold.display()));
        let own = begin(&mut app, &workspace(&host, "Orbit"));
        see(&mut app, &format!("\npane {beside} "));
        super::keeper_ended::kill_keeper(&host);
        see(&mut app, "\nended card ");
        app.click("ended ok");
        if gone_over {
            super::going_over::works(&mut app, &host, "Notes", "after");
        }
        std::fs::remove_file(&hold).unwrap();
        within(&mut app, own, |app| app.ask("quit"));
        until(|| numbers(&mut app) == [1]);
        until(|| app.row("local.Orbit").is_some_and(|row| row.terminal != "0"));
        app.back_to("local.Orbit");
        app.click("file-tab notes.txt");
        until(|| app.scene().contains("\nfiles-lines "));
        assert_eq!(text(&mut app), "one");
        assert_eq!(std::fs::read_to_string(host.0.join("Orbit/notes.txt")).unwrap(), "Original\n");
    }
}

/// The page of a pull request with a reply written and not sent. The tabs of
/// all windows are kept in one list: none is lost as another changes its
/// own.
#[test]
fn a_pull_request_goes_along_with_the_reply_written_there() {
    use super::pull_page::{a_reply_begun, front, reply};
    let host = Client::new();
    let mut app = a_reply_begun(&host, "1280 800");
    let beside = terminal_in(&host, "Atlas", "Notes");
    until(|| app.row("local.Atlas").is_some());
    // The list asks for its pull requests by itself, every twenty seconds:
    // what the window shows changes once more when it has them.
    see(&mut app, "\npr-mark ");
    let pull = front(&app.scene());
    for holds in [project(&host, "Orbit"), workspace(&host, "Orbit")] {
        round_trip(&mut app, &holds);
        let own = open(&mut app, &holds);
        see(&mut app, &format!("\npane {beside} "));
        assert!(!app.scene().contains("\npr page ") && !app.scene().contains("\npull-tab "), "{}", app.scene());
        within(&mut app, own, |app| {
            app.ask("focus in");
            until(|| reply(app).0 == "Half a thought");
            app.ask("commit , finished");
            assert_eq!(reply(app).0, "Half a thought, finished");
            press(app, 0x33, OPTION, ["\u{7f}"; 3]);
            press(app, 0x33, 0, ["\u{7f}"; 3]);
            press(app, 0x33, 0, ["\u{7f}"; 3]);
            assert_eq!(reply(app).0, "Half a thought");
        });
        assert_eq!(kept_tabs(&host).len(), 1);
        give_back(&mut app, own, to_orbit);
        until(|| front(&app.scene()) == pull && reply(&mut app).0 == "Half a thought");
        assert_eq!(kept_tabs(&host).len(), 1);
    }
}

/// The name and command of an action that is not added yet are its
/// project's: the window that has that goes on with them, also where the page
/// they stand on is open as they go.
#[test]
fn an_action_that_is_not_added_yet_goes_along_with_its_project() {
    let host = Client::new();
    let there = shell_in(&host, &repository(&host, "Orbit"));
    let beside = terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &there);
    app.ask("focus in");
    let written = |app: &mut App| {
        let scene = app.scene();
        let of = |name: &str| scene.lines().find(|line| line.starts_with(&format!("actions-field {name} "))).and_then(|line| line.rsplit(" | ").next()).unwrap_or_default().to_owned();
        (of("name"), of("command"))
    };
    app.ask("command 212");
    app.click("actions-field name");
    app.ask("commit Check");
    app.click("actions-field command");
    app.ask("commit make check");
    let words = ("Check".to_owned(), "make check".to_owned());
    assert_eq!(written(&mut app), words);
    let own = open(&mut app, &project(&host, "Orbit"));
    see(&mut app, &format!("\npane {beside} "));
    assert!(!app.scene().contains("\nactions-page sheet "), "{}", app.scene());
    within(&mut app, own, |app| {
        app.ask("focus in");
        app.ask("command 212");
        until(|| written(app) == words);
    });
    give_back(&mut app, own, to_orbit);
    app.ask("command 212");
    until(|| written(&mut app) == words);
}

/// The card about notes an agent was just given stands over it in the other
/// window too, and its Undo has them wait again.
#[test]
fn notes_just_given_can_be_taken_back_where_the_agent_goes() {
    use super::handing::{agent, file_note, file_notes, sent_card, window};
    let host = Client::new();
    super::handing::project(&host);
    agent(&host, "Codex", "idle");
    let mut app = window(&host, "quiet");
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    see(&mut app, "file-line 3 ");
    file_note(&mut app, 2, "Why second?");
    app.click("file notessend");
    let given = Some("1 note added to the message");
    until(|| sent_card(&mut app).as_deref() == given);
    app.ask(&format!("round-trip {}", workspace(&host, "Orbit")));
    assert_eq!(sent_card(&mut app).as_deref(), given);
    app.click("button notes-sent-undo");
    assert_eq!(sent_card(&mut app), None);
    app.click("file-tab notes.txt");
    until(|| file_notes(&mut app) == ["2-2 open Why second?"]);
}

/// A start that goes to another account, as the plan of the one chosen is
/// used up, is said over its Terminal: also where that is on its way as its
/// workspace goes, and once it is there.
#[test]
fn what_is_said_of_a_start_on_another_account_goes_along() {
    use super::carrying_on::{says, starts, used_up};
    use super::new_tab::{column_is, press_value, widen_on};
    let host = Client::new();
    let mut app = used_up(&host);
    let holds = workspace(&host, "Orbit");
    app.new_tab();
    widen_on(&mut app, "Claude Code · Work");
    column_is(&mut app, "model", &["*Default", "Haiku 5.5"]);
    press_value(&mut app, "model", "Haiku 5.5");
    app.at_once(&["key down 24 0 - - -".into(), then_round_trip(&holds)]);
    until(|| starts(&host).len() > 1);
    says(&mut app);
    app.ask(&format!("round-trip {holds}"));
    says(&mut app);
}

/// An agent told to stop, to go on as a chat, does so in the window it goes
/// to; and a copy of a conversation begins there.
#[test]
fn what_an_agent_was_just_asked_for_is_done_where_it_goes() {
    use super::talking::{show_chat, told, typed, typed_claude};
    let host = Client::new();
    let (id, say) = typed_claude(&host);
    say("status done", "told");
    told(&host, &id, "done");
    let chat = host.ok(&["chat", "continue", &id]).trim().to_owned();
    until(|| host.run(&["chat", "form", &chat, "terminal"]).status.success());
    until(|| host.ok(&["read", &chat]).contains("Stand-in Claude Code in a terminal"));
    host.ok(&["write", &chat, "status working\r"]);
    until(|| host.ok(&["agents"]).lines().any(|line| line.starts_with(&format!("live\t{chat}\t")) && line.contains("\tworking\t")));
    let mut app = super::talking::open(&host);
    until(|| app.menu_of(&format!("tab {chat}")).first().is_some_and(|item| item == "Show as Chat"));
    app.choose("Show as Chat");
    see(&mut app, "\nform question ");
    app.at_once(&["click-on form confirm".into(), then_round_trip(&workspace(&host, "Orbit"))]);
    see(&mut app, "\ntalk-composer ");
    drop(app);

    let host = Client::new();
    install_in(&host, "pi-rpc", include_str!("../chat/pi.pl"));
    let (_, say) = typed(&host, "pi", include_str!("../chat/pi-tui.pl"));
    say("pi", "pi stand-in");
    say("one", "You said: one");
    let mut app = super::talking::open(&host);
    app.ask("focus in");
    show_chat(&mut app, "You said: one");
    let scene = app.scene();
    let answer = scene.lines().find(|line| line.starts_with("talk-text ") && line.ends_with(" You said: one")).and_then(|line| line.split(' ').nth(1)).unwrap();
    let [x, y, w, h] = rect_of(&scene, &format!("talk-text {answer} "));
    app.ask(&format!("mouse move 0 {} {}", x + w / 2, y + h / 2));
    see(&mut app, &format!("\ntalk-under {answer}/fork "));
    app.at_once(&[format!("click-on talk-under {answer}/fork"), then_round_trip(&workspace(&host, "Orbit"))]);
    see(&mut app, " Forked from one\n");
}

/// Rows of a Terminal that are not in sight, on their way into a chat's field
/// as a quote, get there.
#[test]
fn rows_on_their_way_into_a_message_get_there() {
    use super::reading::{logs, read_earlier};
    let host = Client::new();
    assert_eq!(logs(&host, "local"), "1");
    play(&host, super::closing::ANSWERED);
    let mut app = main_window(&host, "1");
    app.ask("focus in");
    read_earlier(&mut app, &host, "local", 194);
    // Down again: the row that is chosen is above what is in sight.
    let [x, y, w, h] = rect_of(&app.scene(), "pane 1 ");
    app.ask(&format!("wheel {} {} -194", x + w / 2, y + h / 2));
    app.at_once(&["command 160".into(), format!("round-trip {}", workspace(&host, "Orbit"))]);
    see(&mut app, "\nwrite-quote ");
}

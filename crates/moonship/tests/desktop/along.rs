//! What a workspace has in its window goes along to another one, and back as
//! that closes: what was written and not sent, saved or committed, what can
//! be undone yet, what is open, and what is on its way. One goes on there
//! where one was here.
use super::closing::{lives, press_offer, shell, toasts};
use super::own_window::{kept_tabs, listed, main_window, numbers, open, project, within};
use super::pages::{done, pages, tabs};
use super::shipping::{repository, shell_in};
use super::talking::{COMMAND, OPTION, RUNNING, SHIFT, composer, first_in_view, one_question, play, press};
use super::*;

fn shows(app: &mut App) -> Vec<String> {
    app.scene().trim_start_matches("ok ").lines().map(str::to_owned).collect()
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

/// What a window shows once nothing moves in it any more.
#[track_caller]
fn at_rest(app: &mut App) -> Vec<String> {
    let mut before = shows(app);
    until(|| {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let now = shows(app);
        // The bar one scrolled goes by itself a moment later.
        let rests = now == before && !now.iter().any(|line| line.starts_with("scroller "));
        before = now;
        rests
    });
    before
}

/// Takes a project or a workspace out of the window and puts it in again:
/// the window shows what it did.
#[track_caller]
fn round_trip(app: &mut App, holds: &str) {
    let before = at_rest(app);
    app.ask(&format!("round-trip {holds}"));
    same(app, &before);
}

/// Closes a window of its own. The main one has all of it then, and shows
/// what it did: one goes back to it there.
#[track_caller]
fn give_back(app: &mut App, own: u32, back: impl FnOnce(&mut App)) {
    let before = tabs(app);
    assert_eq!(within(app, own, |app| app.ask("quit")).trim(), "ok");
    until(|| numbers(app) == [1]);
    assert_eq!(tabs(app), before);
    back(app);
    until(|| tabs(app) != before);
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

const PRIMARY: usize = if cfg!(target_os = "macos") { 1 << 20 } else { 1 << 18 };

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
    press(&mut app, 0x7d, 0, ["\u{f701}"; 3]);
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
        app.at_once(&["commit begun ".into(), format!("round-trip {holds}"), "commit here ".into()]);
        until(|| rows_of(host, &there).contains("begunhere"));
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
        until(|| rows_of(host, &there).contains("begunhereandthere"));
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
    app.click("workspace local.Orbit");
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
    app.ask("page agent 1 http://localhost:5173/docs");
    until(|| pages(&mut app).iter().any(|(.., place)| place == "beside 1 |"));
    app.add_tab("Browser");
    until(|| pages(&mut app).len() == 2);
    let front = tabs(&mut app).1;
    let number = pages(&mut app).into_iter().find(|(key, ..)| *key == front).unwrap().1;
    app.ask(&format!("page point {number} 2"));
    see(&mut app, "\nbrowser-elements ");
    app.click("browser-elements-button note-1");
    app.ask("commit Make it");
    let note = |app: &mut App| app.scene().lines().find(|line| line.starts_with("browser-element 1 ")).and_then(|line| line.split_once("note=")).map(|(_, note)| note.to_owned());
    let was = (pages(&mut app), tabs(&mut app));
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
        until(|| pages(app).iter().any(|(_, page, place)| *page == agents && place == "beside 2 |"));
        assert_eq!((pages(app).into_iter().filter(|(_, page, _)| *page != agents).collect::<Vec<_>>(), tabs(app)), was);
        see(app, &format!("\nbrowser-pane {number} "));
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

/// The background program ends while what a window opened for is on its way
/// to it, and with that every Terminal: what was written is there still as
/// the window closes.
#[test]
fn what_is_on_its_way_as_the_background_program_ends_is_not_lost() {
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

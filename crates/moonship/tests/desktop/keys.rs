//! The keys of each place on the Shortcuts page (0.29, part `keys`): a
//! search finds them by their place and opens its fold, and a place that
//! reads its keys from the table does on a key what its row says.
use super::*;

const SHIFT: usize = 1 << 17;
const CONTROL: usize = 1 << 18;
const OPTION: usize = 1 << 19;
const COMMAND: usize = 1 << 20;

/// A key as a keyboard sends it, down and up: its code, what is held, and
/// what it types alone.
pub(super) fn key(app: &mut App, code: u16, held: usize, alone: &str) {
    let hex = |s: &str| s.bytes().map(|b| format!("{b:02x}")).collect::<String>();
    let (typed, shifted) = (hex(alone), hex(&alone.to_uppercase()));
    for kind in ["down", "up"] {
        app.ask(&format!("key {kind} {code:x} {held:x} {typed} {typed} {shifted}"));
    }
}

/// The line of the window's scene that begins so.
fn line(app: &mut App, start: &str) -> String {
    app.scene().lines().find(|line| line.starts_with(start)).unwrap_or_default().to_owned()
}

/// The window over a Terminal in a folder of its own, a project.
fn window(host: &Client) -> App {
    terminal_in(host, "Orbit", "Shell");
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 900");
    until(|| app.scene().contains("\npane 1 "));
    app
}

/// A command that nothing in front is for says in one sentence what it
/// needs. It did nothing, and said nothing.
#[test]
fn a_command_that_nothing_in_front_is_for_says_what_it_needs() {
    let host = Client::new();
    let mut app = window(&host);
    let file = [322, 323, 326, 327, 328, 330, 331].map(|command| (command, "Open a file first."));
    let chat = [180, 181, 182].map(|command| (command, "Show a chat first."));
    let others = [(329, "Open a file or a chat first."), (82, "This Terminal has no chat to show."), (24, "No agent waits."), (45, "There is nothing to go back to."), (46, "There is nothing to go forward to.")];
    let said = |app: &mut App| -> Vec<String> {
        let scene = app.scene();
        scene.lines().filter(|line| line.starts_with("toast ")).map(|line| line.splitn(7, ' ').nth(6).unwrap().to_owned()).collect()
    };
    for (command, says) in file.into_iter().chain(chat).chain(others) {
        // Another notice first, so that each command is seen to say its own.
        app.ask("command 302");
        until(|| said(&mut app).last().is_some_and(|last| last.starts_with("Choose a workspace ")));
        app.ask(&format!("command {command}"));
        // The same said again stands once.
        until(|| said(&mut app).last().is_some_and(|last| last == says));
        assert_eq!(said(&mut app).iter().filter(|words| *words == says).count(), 1, "{command}: {}", app.scene());
        // It is a sentence and no more: what was in front keeps the keys.
        app.ask(&format!("commit {command}-"));
        until(|| host.ok(&["read", "1"]).contains(&format!("{command}-")));
    }
}

/// On a picture, which has no lines, those of a file's lines say so, from
/// the menu and with the file's own key.
#[test]
fn what_is_done_with_a_files_lines_says_on_a_picture_that_it_needs_a_text_file() {
    let host = Client::new();
    let mut app = window(&host);
    std::fs::write(host.0.join("Orbit/shot.png"), super::talking::png(8, 8)).unwrap();
    app.show_files("file shot.png");
    app.click("explorer-file shot.png");
    see(&mut app, "\nfile-tab shot.png ");
    // What was said last: a notice before it can stand there still.
    let says = |app: &mut App, words: &str| app.scene().lines().rfind(|line| line.starts_with("toast ")).is_some_and(|line| line.contains(words));
    for command in [322, 323, 326, 327, 328, 329, 331] {
        app.ask(&format!("command {command}"));
        until(|| says(&mut app, " Open a text file first."));
        app.ask("command 302");
        until(|| says(&mut app, " Choose a workspace "));
    }
    key(&mut app, 0x05, CONTROL, "g");
    until(|| says(&mut app, " Open a text file first."));
    assert!(app.scene().contains("\nfile-tab shot.png "), "{}", app.scene());
}

#[test]
fn a_search_on_the_shortcuts_page_finds_a_places_keys_and_opens_its_fold() {
    let host = Client::new();
    let mut app = window(&host);
    app.ask("command 230");
    see(&mut app, "\nkeys page ");
    // The places are under the commands, each fold closed: none of their
    // keys shows before a search.
    assert!(!app.scene().contains("\nkeys-key "), "{}", app.scene());
    // "draft" finds the drafts put aside by their name, and opens them.
    app.ask("commit draft");
    see(&mut app, "\nkeys-places ");
    until(|| line(&mut app, "keys-fold drafts ").contains(" open "));
    let lets_go = if cfg!(target_os = "linux") { "Ctrl+Backspace or Ctrl+Delete" } else { "⌘⌫ or ⌘⌦" };
    assert!(line(&mut app, "keys-fold drafts ").ends_with(" copied | Drafts put aside"), "{}", app.scene());
    let row = line(&mut app, "keys-key drafts:3 ");
    assert!(row.ends_with(&format!(" Let the chosen draft go | {lets_go} | While the field is empty")), "{}", app.scene());
    // A place none of whose keys is about drafts is not there.
    assert!(!app.scene().contains("\nkeys-fold copy-mode "), "{}", app.scene());
    // Closed by a click, its keys go; the search is as it was.
    app.click("keys-fold drafts");
    until(|| line(&mut app, "keys-fold drafts ").contains(" closed "));
    assert!(!app.scene().contains("\nkeys-key drafts:"), "{}", app.scene());
    assert!(line(&mut app, "keys find ").ends_with(" text draft"), "{}", app.scene());
    // Escape empties the search: the folds are closed again.
    key(&mut app, 0x35, 0, "\u{1b}");
    until(|| line(&mut app, "keys find ").ends_with(" text "));
    assert!(!app.scene().contains("\nkeys-key "), "{}", app.scene());
}

#[test]
fn welcome_does_on_a_key_what_its_rows_on_the_shortcuts_page_say() {
    let host = Client::new();
    let mut app = window(&host);
    let steps = if cfg!(target_os = "linux") { "Up or Down" } else { "↑ or ↓" };
    // What the page says of it.
    app.ask("command 230");
    see(&mut app, "\nkeys page ");
    app.ask("commit welcome");
    see(&mut app, "\nkeys-key welcome:0 ");
    assert!(line(&mut app, "keys-key welcome:0 ").contains(&format!(" Go to the step before, or after | {steps} |")), "{}", app.scene());
    assert!(line(&mut app, "keys-key welcome:5 ").contains(" Close Welcome | Esc |"), "{}", app.scene());
    assert!(line(&mut app, "keys-fold welcome ").contains(" reads | "), "{}", app.scene());
    key(&mut app, 0x35, 0, "\u{1b}");
    key(&mut app, 0x35, 0, "\u{1b}");
    until(|| !app.scene().contains("\nkeys page "));
    // Down goes to the step after, Up back, Escape closes it.
    app.ask("command 360");
    see(&mut app, "\nwelcome-page ");
    let words = ["agents", "open-as", "look", "alerts", "command", "project", "devices"];
    let shown = |app: &mut App| app.scene().lines().find(|line| line.starts_with("welcome-step ") && line.ends_with(" shown")).and_then(|line| line.split(' ').nth(1)).map(str::to_owned);
    until(|| shown(&mut app).is_some());
    let first = shown(&mut app);
    let mut at = words.iter().position(|word| first.as_deref() == Some(*word)).unwrap_or(0);
    if at + 1 == words.len() {
        key(&mut app, 0x7e, 0, "");
        at -= 1;
        until(|| shown(&mut app).as_deref() == Some(words[at]));
    }
    key(&mut app, 0x7d, 0, "");
    until(|| shown(&mut app).as_deref() == Some(words[at + 1]));
    key(&mut app, 0x7e, 0, "");
    until(|| shown(&mut app).as_deref() == Some(words[at]));
    key(&mut app, 0x35, 0, "\u{1b}");
    until(|| !app.scene().contains("\nwelcome-page "));
}

/// The four numbers of a rectangle that follow the first `skip` words of a
/// line of the scene.
fn rect_of(line: &str, skip: usize) -> [i32; 4] {
    let words: Vec<&str> = line.split(' ').collect();
    [0, 1, 2, 3].map(|i| words.get(skip + i).and_then(|word| word.parse().ok()).unwrap_or_else(|| panic!("no rectangle in {line:?}")))
}

#[test]
fn the_shortcuts_head_holds_the_find_field_and_its_menu_asks_before_every_key_is_reset() {
    let host = Client::new();
    let mut app = window(&host);
    app.ask("command 230");
    see(&mut app, "\nkeys page ");
    // The find field and "…" stand in Settings' head, over the page; the
    // filters are tabs under it, All chosen.
    let page = rect_of(&line(&mut app, "keys page "), 2);
    for part in ["keys find ", "keys more "] {
        let r = rect_of(&line(&mut app, part), 2);
        assert!(r[1] + r[3] <= page[1], "{part}{r:?} over {page:?}: {}", app.scene());
    }
    assert!(line(&mut app, "keys-filter all ").ends_with(" on"), "{}", app.scene());
    app.click("keys-filter keyless");
    until(|| line(&mut app, "keys-filter keyless ").ends_with(" on"));
    app.click("keys-filter all");
    until(|| line(&mut app, "keys-filter all ").ends_with(" on"));
    // Ghostty's keys on one line at the foot.
    assert!(line(&mut app, "keys ghostty ").contains(" off | "), "{}", app.scene());
    app.click("keys ghostty");
    until(|| line(&mut app, "keys ghostty ").contains(" on | "));
    // "…": the settings file, and Reset All Keys…, which asks first over
    // Settings; Esc and Cancel leave the page as it was.
    for answer in ["esc", "cancel"] {
        assert_eq!(app.menu_from("keys more"), ["Open Settings File", "Reset All Keys…"]);
        app.choose("Reset All Keys…");
        see(&mut app, "\nreset-keys ");
        assert!(app.scene().contains("Reset every key?"), "{}", app.scene());
        assert!(app.scene().contains("\nsetting-page keyboard-shortcuts "), "{}", app.scene());
        match answer {
            "esc" => key(&mut app, 0x35, 0, "\u{1b}"),
            _ => app.click("reset-keys cancel"),
        }
        until(|| !app.scene().contains("\nreset-keys "));
        see(&mut app, "\nkeys page ");
        assert!(line(&mut app, "keys ghostty ").contains(" on | "), "{}", app.scene());
    }
    // Answered, the keys the settings file sets go, and the page stays.
    let file = host.0.join("config/settings");
    let had = std::fs::read_to_string(&file).unwrap_or_default();
    std::fs::write(&file, format!("{had}keybind = super+shift+k=new_split:right\n")).unwrap();
    until(|| line(&mut app, "keys-filter changed ").ends_with(" 1"));
    app.click("keys more");
    until(|| !app.menu().is_empty());
    app.choose("Reset All Keys…");
    see(&mut app, "\nreset-keys ");
    app.click("reset-keys reset");
    until(|| !app.scene().contains("\nreset-keys "));
    until(|| !std::fs::read_to_string(&file).unwrap_or_default().contains("keybind"));
    until(|| line(&mut app, "keys-filter changed ").ends_with(" 0"));
    assert!(app.scene().contains("\nsetting-page keyboard-shortcuts "), "{}", app.scene());
}

/// A line of keys for a command there is no more, as Find in Files, is told
/// where keys are set and does no more than that: the lines after it are
/// read, and the keys that command came with are the command's a person gives
/// them to.
#[test]
fn a_line_for_a_command_that_went_is_told_and_the_lines_after_it_give_their_keys() {
    let host = Client::new();
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/settings"), "keybind = super+shift+j=find_in_files\nkeybind = super+shift+f=keyboard_shortcuts\n").unwrap();
    let mut app = window(&host);
    // Pressed as the menus show it: on Linux Ctrl+Shift+F is Find.
    let (held, shown) = if cfg!(target_os = "linux") { (CONTROL | SHIFT | OPTION, "Ctrl+Alt+Shift+F") } else { (COMMAND | SHIFT, "⇧⌘F") };
    key(&mut app, 0x3, held, "f");
    see(&mut app, "\nkeys page ");
    let told = line(&mut app, "keys problem ");
    assert!(told.contains(" Line 1 of the settings file was skipped: ") && told.contains("find_in_files"), "{}", app.scene());
    app.ask("commit keyboard shortcuts");
    until(|| line(&mut app, "keys-row keyboard_shortcuts ").contains(shown));
}

/// A command that gets other keys leaves what the menus say as it was: that
/// the long lines of the file in front wrap, that the list is hidden, and
/// that the file moves to a split.
#[test]
fn what_the_menus_say_stays_as_a_command_gets_other_keys() {
    let host = Client::new();
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::create_dir_all(host.0.join("Orbit")).unwrap();
    std::fs::write(host.0.join("Orbit/notes.txt"), "Kept\n").unwrap();
    let mut app = window(&host);
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    see(&mut app, "\nfiles-lines ");
    app.ask("command 26"); // Hide Sidebar
    // The menus say it once the file is drawn.
    until(|| app.ask("menu-checked word-wrap").trim() == "ok true" && app.ask("menus").contains("item Move to Right Split\t"));
    let mut says = |keys: &str| {
        until(|| app.ask("menus").contains(&format!("item New Tab\tcommand:\t{keys}\t")));
        let splits = app.ask("menus").contains("item Move to Right Split\t");
        (app.ask("menu-checked word-wrap"), app.ask("menu-title toggle-sidebar"), splits)
    };
    // The menus hear of the file as it is drawn, not as it is read.
    until(|| {
        let (ticked, _, splits) = says("t\t100000");
        ticked.trim() == "ok true" && splits
    });
    let said = says("t\t100000");
    assert_eq!((said.0.trim(), said.1.trim(), said.2), ("ok true", "ok Show Sidebar", true));
    std::fs::write(host.0.join("config/settings"), "keybind = super+shift+j=new_tab\n").unwrap();
    assert_eq!(says("j\t120000"), said);
}

/// A right press on a command's row offers what can be done with its keys:
/// others in their place, more, none; and those it came with, once they are
/// others.
#[test]
fn a_right_press_on_a_commands_row_offers_what_can_be_done_with_its_keys() {
    let host = Client::new();
    let mut app = window(&host);
    app.ask("command 230");
    see(&mut app, "\nkeys page ");
    let row = "keys-row new_tab";
    let keys = |app: &mut App| line(app, &format!("{row} ")).rsplit(" | ").next().unwrap_or_default().to_owned();
    let had = keys(&mut app);
    let (change, remove) = (format!("Change {had}…"), format!("Remove {had}"));
    assert_eq!(app.menu_of(row), [change.as_str(), "Add Keys…", &remove], "{}", app.scene());
    app.choose(&change);
    until(|| line(&mut app, &format!("{row} ")).contains(" recording "));
    key(&mut app, 0x2, COMMAND | OPTION | CONTROL, "d");
    until(|| !line(&mut app, &format!("{row} ")).contains(" recording ") && keys(&mut app) != had);
    let now = keys(&mut app);
    assert_eq!(app.menu_of(row), [&format!("Change {now}…"), "Add Keys…", &format!("Remove {now}"), "Reset"]);
    app.choose(&format!("Remove {now}"));
    until(|| line(&mut app, &format!("{row} ")).ends_with(" | "));
    assert_eq!(app.menu_of(row), ["Add Keys…", "Reset"]);
    app.choose("Add Keys…");
    until(|| line(&mut app, &format!("{row} ")).contains(" recording "));
    // Asked of another row, the keys being recorded are let go.
    app.menu_of("keys-row new_work");
    assert!(!app.scene().contains(" recording "), "{}", app.scene());
    app.menu_of(row);
    app.choose("Reset");
    until(|| keys(&mut app) == had);
}

/// Keys being set are let go by a press on what is Settings' own, its search
/// or another section, as by one elsewhere on the page. What is pressed then
/// is a command's again, or the search's, and no command gets it for its own.
#[test]
fn keys_being_set_are_let_go_by_a_press_on_settings_own() {
    let host = Client::new();
    let mut app = window(&host);
    let row = "keys-row new_tab";
    for elsewhere in ["setting search", "setting section-general"] {
        app.ask("command 230");
        see(&mut app, "\nkeys page ");
        let had = line(&mut app, &format!("{row} "));
        app.click(row);
        until(|| line(&mut app, &format!("{row} ")).contains(" recording "));
        app.click(elsewhere);
        if elsewhere == "setting search" {
            until(|| line(&mut app, "setting search ").contains(" focus"));
            assert_eq!(line(&mut app, &format!("{row} ")).replace(" chosen", ""), had.replace(" chosen", ""), "{}", app.scene());
        } else {
            until(|| !app.scene().contains("\nkeys page "));
        }
        // The keys of Settings close it, wherever its own keys are.
        key(&mut app, 0x2b, COMMAND, ",");
        until(|| !app.scene().contains("\nsetting card "));
    }
}

/// The find field is typed in again once keys pressed in it found a command:
/// what is typed takes their place there, after a press in the field and
/// after the command was given others.
#[test]
fn the_find_field_is_typed_in_again_after_it_found_who_has_keys() {
    let host = Client::new();
    let mut app = window(&host);
    app.ask("command 230");
    see(&mut app, "\nkeys page ");
    let finds = |app: &mut App| line(app, "keys find ").split(" text ").nth(1).unwrap_or_default().to_owned();
    let rows = |app: &mut App| app.scene().lines().filter_map(|line| line.strip_prefix("keys-row ")).map(|line| line.split(' ').next().unwrap_or_default().to_owned()).collect::<Vec<_>>();
    let find_new_tab = |app: &mut App| {
        app.click("keys find-keys");
        until(|| line(app, "keys find-keys ").ends_with(" on"));
        key(app, 0x11, COMMAND, "t");
        until(|| rows(app) == ["new_tab"]);
        assert!(!finds(app).is_empty(), "{}", app.scene());
    };
    // Pressed in, and typed in.
    find_new_tab(&mut app);
    app.click("keys find");
    until(|| line(&mut app, "keys find-keys ").split(' ').count() == 6);
    app.ask("commit find");
    until(|| finds(&mut app) == "find");
    until(|| rows(&mut app).iter().any(|row| row == "start_search"));
    key(&mut app, 0x35, 0, "\u{1b}");
    until(|| finds(&mut app).is_empty());
    // The keys of the command found are changed: the list is of who has
    // those looked for, and what is typed next is looked for instead.
    find_new_tab(&mut app);
    app.click("keys-row new_tab");
    until(|| line(&mut app, "keys-row new_tab ").contains(" recording "));
    key(&mut app, 0x2, COMMAND | OPTION | CONTROL, "d");
    until(|| rows(&mut app).is_empty());
    app.ask("commit new t");
    until(|| finds(&mut app) == "new t");
    until(|| rows(&mut app).iter().any(|row| row == "new_tab"));
}

/// A double click on a command's keys sets them, as one click does, and does
/// not let go at once of what it began.
#[test]
fn a_double_click_on_a_commands_keys_sets_them() {
    let host = Client::new();
    let mut app = window(&host);
    app.ask("command 230");
    see(&mut app, "\nkeys page ");
    for what in ["keys-row new_tab", "keys-caps new_tab:0"] {
        let (x, y) = app.center_of(what);
        app.at_once(&[format!("click {x} {y} 0"), format!("mouse down 0 {x} {y} 2"), format!("mouse up 0 {x} {y} 2")]);
        app.still();
        assert!(line(&mut app, "keys-row new_tab ").contains(" recording "), "{what}: {}", app.scene());
        // One click more lets go.
        app.click("keys-row new_tab");
        until(|| !line(&mut app, "keys-row new_tab ").contains(" recording "));
    }
}

/// A press on a page of Settings counts also where the search of Settings had
/// the keys: it takes them from it and is not lost.
#[test]
fn a_press_on_a_page_of_settings_counts_while_the_search_has_the_keys() {
    let host = Client::new();
    let mut app = window(&host);
    app.ask("command 230");
    see(&mut app, "\nkeys page ");
    app.click("setting search");
    until(|| line(&mut app, "setting search ").contains(" focus"));
    app.click("keys-filter keyless");
    until(|| line(&mut app, "keys-filter keyless ").ends_with(" on"));
    assert!(!line(&mut app, "setting search ").contains(" focus"), "{}", app.scene());
    // What is typed then is the page's.
    app.ask("commit pane");
    until(|| line(&mut app, "keys find ").ends_with(" text pane"));
}

#[test]
fn tabs_with_no_room_go_into_the_rows_more_and_one_chosen_there_stands_in_the_row() {
    let host = Client::new();
    let mut app = window(&host);
    app.ask("command 230");
    see(&mut app, "\nkeys page ");
    // Narrower and narrower, until the tabs from the last go into the
    // row's "…"; the chosen one stays in the row.
    let folded = (0..10).map(|i| 400 - 20 * i).any(|width| {
        app.ask(&format!("resize {width} 700"));
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(600);
        loop {
            if app.scene().contains("\nkeys more-tabs ") {
                return true;
            }
            if std::time::Instant::now() > deadline {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    });
    assert!(folded, "{}", app.scene());
    assert!(line(&mut app, "keys-filter all ").ends_with(" on"), "{}", app.scene());
    assert!(!app.scene().contains("\nkeys-filter keyless "), "{}", app.scene());
    let menu = app.menu_from("keys more-tabs");
    assert!(menu.iter().any(|item| item == "Without Keys"), "{menu:?}");
    app.choose("Without Keys");
    until(|| line(&mut app, "keys-filter keyless ").ends_with(" on"));
    assert!(app.scene().contains("\nsetting-page keyboard-shortcuts "), "{}", app.scene());
}

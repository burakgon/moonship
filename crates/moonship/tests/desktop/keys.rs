//! The keys of each place on the Shortcuts page (0.29, part `keys`): a
//! search finds them by their place and opens its fold, and a place that
//! reads its keys from the table does on a key what its row says.
use super::*;

const CONTROL: usize = 1 << 18;
const OPTION: usize = 1 << 19;
const COMMAND: usize = 1 << 20;

/// A key as a keyboard sends it, down and up: its code, what is held, and
/// what it types alone.
fn key(app: &mut App, code: u16, held: usize, alone: &str) {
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
    assert!(row.ends_with(&format!(" Lets the chosen draft go | {lets_go} | While the field is empty")), "{}", app.scene());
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
fn find_in_project_and_welcome_do_on_a_key_what_their_rows_on_the_shortcuts_page_say() {
    let host = Client::new();
    let mut app = window(&host);
    let linux = cfg!(target_os = "linux");
    let (case, case_held) = if linux { ("Ctrl+Alt+C", CONTROL | OPTION) } else { ("⌥⌘C", OPTION | COMMAND) };
    let steps = if linux { "Up or Down" } else { "↑ or ↓" };
    // What the page says of the two.
    app.ask("command 230");
    see(&mut app, "\nkeys page ");
    app.ask("commit match case");
    see(&mut app, "\nkeys-key find-in-project:5 ");
    assert!(line(&mut app, "keys-key find-in-project:5 ").contains(&format!(" Match Case on or off | {case} |")), "{}", app.scene());
    assert!(line(&mut app, "keys-fold find-in-project ").contains(" reads | "), "{}", app.scene());
    key(&mut app, 0x35, 0, "\u{1b}");
    until(|| line(&mut app, "keys find ").ends_with(" text "));
    app.ask("commit welcome");
    see(&mut app, "\nkeys-key welcome:0 ");
    assert!(line(&mut app, "keys-key welcome:0 ").contains(&format!(" The step before, or after | {steps} |")), "{}", app.scene());
    let escape = if linux { "Esc" } else { "⎋" };
    assert!(line(&mut app, "keys-key welcome:5 ").contains(&format!(" Closes Welcome | {escape} |")), "{}", app.scene());
    key(&mut app, 0x35, 0, "\u{1b}");
    key(&mut app, 0x35, 0, "\u{1b}");
    until(|| !app.scene().contains("\nkeys page "));
    // Find in Project: its case goes on and off by the key, and Escape
    // closes it.
    app.ask("command 231");
    see(&mut app, "\nfind-in-project case ");
    assert!(!line(&mut app, "find-in-project case ").ends_with(" on"), "{}", app.scene());
    key(&mut app, 0x08, case_held, "c");
    until(|| line(&mut app, "find-in-project case ").ends_with(" on"));
    key(&mut app, 0x08, case_held, "c");
    until(|| !line(&mut app, "find-in-project case ").ends_with(" on"));
    key(&mut app, 0x35, 0, "\u{1b}");
    until(|| !app.scene().contains("\nfind-in-project card "));
    // Welcome: Down goes to the step after, Up back, Escape closes it.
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

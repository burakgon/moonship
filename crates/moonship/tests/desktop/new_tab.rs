//! The agent picker "+" opens: what a new tab can be, then each profile of
//! the computer in front with what its plan has left, one opened as it
//! starts with a press; wide, with the model, the effort and the arguments
//! of one start; and a computer of before profiles, whose agents start as
//! they always did. Stand-ins take the agents' places.
use super::*;
use crate::made_up::{agent, claude, started};

const TAB: u16 = 0x30;
const RETURN: u16 = 0x24;
const ESCAPE: u16 = 0x35;
const DELETE: u16 = 0x33;
const LEFT: u16 = 0x7b;
const RIGHT: u16 = 0x7c;
const DOWN: u16 = 0x7d;

/// A window on this computer, which has Claude Code with a second profile,
/// Work, signed in in a folder of its own, whose program tells what its
/// plan has left, and Codex.
fn window(host: &Client) -> App {
    claude(&host.0);
    agent(&host.0, "codex");
    install_in(host, "usage-claude", include_str!("../usage/claude.sh"));
    let work = format!("[claude@work]\nname = Work\nhome = ~/.claude-work\nprogram = {}\nmodel = claude-haiku-5-5\neffort = high\n", host.0.join("usage-claude").display());
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::create_dir_all(host.0.join(".claude-work")).unwrap();
    std::fs::write(host.0.join("config/profiles"), work).unwrap();
    terminal_in(host, "Orbit", "Shell");
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front) && app.scene().contains("\npane 1 "));
    app
}

/// The rows of the picker, or of what typing found, by their names, a star
/// before the highlighted one.
fn rows(app: &mut App) -> Vec<String> {
    app.picks().into_iter().map(|row| row.split(" | ").next().unwrap_or_default().to_owned()).collect()
}

/// Its rows but the browser's, which a window has where it can show pages.
fn rows_but_browser(app: &mut App) -> Vec<String> {
    app.new_tab().into_iter().filter(|row| row != "Browser").collect()
}

/// The place of the row of that name.
#[track_caller]
fn at_of(app: &mut App, name: &str) -> usize {
    rows(app).iter().position(|row| row.trim_start_matches('*') == name).unwrap_or_else(|| panic!("no {name}: {}", app.scene()))
}

/// The line of the window's scene that begins so.
fn line(app: &mut App, start: &str) -> String {
    app.scene().lines().find(|line| line.starts_with(start)).unwrap_or_default().to_owned()
}

/// Waits for the line that begins so to end so: as long as an agent may
/// take to list its models, under a whole suite's load.
#[track_caller]
fn reads(app: &mut App, start: &str, end: &str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    while !line(app, start).ends_with(end) {
        assert!(std::time::Instant::now() < deadline, "{start}… never ends with {end:?}: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// The values of the model or effort column, a star before the one that
/// holds.
fn column(app: &mut App, name: &str) -> Vec<String> {
    let start = format!("picker-{name} ");
    app.scene()
        .lines()
        .filter_map(|line| line.strip_prefix(&start))
        .map(|line| {
            let said = line.splitn(6, ' ').nth(5).unwrap_or_default();
            said.strip_prefix("chosen ").map_or_else(|| said.to_owned(), |said| format!("*{said}"))
        })
        .collect()
}

/// Waits for a column to say so.
#[track_caller]
fn column_is(app: &mut App, name: &str, wanted: &[&str]) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    while column(app, name) != wanted {
        assert!(std::time::Instant::now() < deadline, "{name} {:?}, not {wanted:?}: {}", column(app, name), app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Presses a value of the model or effort column.
#[track_caller]
fn press_value(app: &mut App, name: &str, value: &str) {
    let start = format!("picker-{name} ");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    let found = loop {
        let scene = app.scene();
        let found = scene.lines().filter_map(|line| line.strip_prefix(&start)).find(|line| line.ends_with(&format!(" {value}"))).map(str::to_owned);
        if let Some(found) = found {
            break found;
        }
        assert!(std::time::Instant::now() < deadline, "no {value} among the {name}s: {scene}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let r: Vec<i32> = found.split(' ').skip(1).take(4).map(|n| n.parse().unwrap()).collect();
    app.ask(&format!("click {} {}", r[0] + r[2] / 2, r[1] + r[3] / 2));
}

/// Widens the picker on the row of that name, as a right press does.
#[track_caller]
fn widen_on(app: &mut App, name: &str) {
    let at = at_of(app, name);
    app.right_click(&format!("pick {at}"));
    see(app, "\nagent-picker open wide ");
    until(|| line(app, &format!("pick {at} ")).contains(" chosen "));
}

fn erase(app: &mut App, characters: usize) {
    for _ in 0..characters {
        send_key(app, DELETE, 0);
    }
}

/// What Claude Code's stand-in was last started with: not a question of
/// the window's.
fn claude_started(host: &Client) -> String {
    let log = std::fs::read_to_string(host.0.join("claude.log")).unwrap_or_default();
    log.lines().rev().filter_map(|line| line.strip_prefix("argv")).find(|argv| !argv.contains("--no-session-persistence")).unwrap_or("none").trim().to_owned()
}

/// Waits until Claude Code's stand-in is started with `argv`.
#[track_caller]
fn claude_starts(host: &Client, argv: &str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
    while claude_started(host) != argv {
        assert!(std::time::Instant::now() < deadline, "started with {:?}, not {argv:?}", claude_started(host));
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

fn tabs(host: &Client) -> usize {
    host.ok(&["layout"]).lines().filter(|line| line.starts_with("tab ")).count()
}

/// The profile each Terminal runs in, as its computer tells.
fn profiles_of(host: &Client) -> Vec<String> {
    host.ok(&["layout"]).lines().filter_map(|line| line.strip_prefix("profile ")).map(str::to_owned).collect()
}

#[test]
fn the_plus_opens_the_picker_on_the_account_started_last_and_a_press_opens_one_as_it_starts() {
    let host = Client::new();
    let mut app = window(&host);
    let orbit = host.0.join("Orbit").canonicalize().unwrap();
    // What else a tab can be first, then each account in the computer's
    // order; with none started yet, the first account is highlighted.
    until(|| rows_but_browser(&mut app) == ["Terminal", "Resume a conversation…", "Claude Code", "Claude Code · Work", "Codex"]);
    let (own, work, codex) = (at_of(&mut app, "Claude Code"), at_of(&mut app, "Claude Code · Work"), at_of(&mut app, "Codex"));
    reads(&mut app, &format!("pick {own} "), " chosen Claude Code | Sign in");
    // Their keys, as each system writes them.
    let (terminal, resume) = if cfg!(target_os = "macos") { ("⌘T", "⌘Y") } else { ("Ctrl+Shift+T", "Ctrl+Shift+Y") };
    assert!(line(&mut app, "pick 0 ").ends_with(&format!(" Terminal | {terminal}")) && line(&mut app, "pick 1 ").ends_with(&format!(" Resume a conversation… | {resume}")), "{}", app.scene());
    // Its › on the row highlighted; what each plan has left: Work little,
    // so in the warning colour; the agent as it is installed is signed out;
    // Codex tells nothing.
    see(&mut app, &format!("\npicker-go {own} "));
    reads(&mut app, &format!("pick {work} "), " Claude Code · Work | 24% left");
    see(&mut app, &format!("\npicker-left {work} warning\n"));
    assert!(line(&mut app, &format!("pick {codex} ")).ends_with(" Codex"), "{}", app.scene());
    // Slim, 316 points wide, under the "+" and flush with it; the "+" lit
    // while it stands.
    assert!(line(&mut app, "button new-tab ").ends_with(" open"), "{}", app.scene());
    let card: Vec<i32> = line(&mut app, "agent-picker open ").split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
    let plus: Vec<i32> = line(&mut app, "button new-tab ").split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
    assert_eq!((card[0], card[1], card[2]), (plus[0], plus[1] + plus[3] + 12, 632), "{card:?} {plus:?}");
    // Typing narrows to what has its letters, best first: a name it begins.
    app.ask("commit co");
    until(|| rows(&mut app) == ["*Codex", "Resume a conversation…", "Claude Code", "Claude Code · Work"]);
    erase(&mut app, 2);
    app.ask("commit work");
    until(|| rows(&mut app) == ["*Claude Code · Work"]);
    app.ask("commit zz");
    see(&mut app, "\npicker-note ");
    assert!(line(&mut app, "picker-note ").ends_with(" Nothing called “workzz”") && rows(&mut app).is_empty(), "{}", app.scene());
    erase(&mut app, 2);
    // Return opens it as it is set up, in the workspace in front.
    send_key(&mut app, RETURN, 0);
    until(|| tabs(&host) == 2 && !app.scene().contains("\nagent-picker "));
    assert!(!line(&mut app, "button new-tab ").ends_with(" open"), "{}", app.scene());
    until(|| profiles_of(&host).iter().any(|profile| profile.ends_with(" claude@work")));
    // The picker opens on it next time: "+" and Return opens it again.
    until(|| app.new_tab().len() > 3);
    assert_eq!(rows(&mut app)[work], "*Claude Code · Work");
    // A press on a row opens it too.
    app.pick("Codex");
    until(|| started(&host.0).lines().any(|line| line.starts_with("codex ") && line.ends_with(&format!(" in {}", orbit.display()))));
    until(|| tabs(&host) == 3);
    // Once its computer said yes the window knows what it started itself,
    // before a listing says so.
    until(|| {
        app.new_tab();
        rows(&mut app)[codex] == "*Codex"
    });
    // One its computer refuses is not the one started last: here it is gone
    // from the file since the picker was shown.
    std::fs::write(host.0.join("config/profiles"), "").unwrap();
    app.pick("Claude Code · Work");
    see(&mut app, "\nopening failed ");
    assert!(line(&mut app, "opening failed ").contains("There is no profile called claude@work"), "{}", app.scene());
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nopening "));
    app.new_tab();
    assert_eq!(rows(&mut app).iter().find(|row| row.starts_with('*')).map(String::as_str), Some("*Codex"));
    // A Terminal, and Esc puts it away.
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagent-picker "));
    app.add_tab("Terminal");
    until(|| tabs(&host) == 4);
    assert_eq!(profiles_of(&host).len(), 1, "a Terminal runs in no profile: {:?}", profiles_of(&host));
}

#[test]
fn wide_it_opens_a_profile_with_another_model_and_effort_and_the_arguments_it_says_it_starts_with() {
    let host = Client::new();
    let mut app = window(&host);
    // Claude Code and Codex as they are installed start with arguments of
    // their own, which a computer splits as a shell does, ~ its home.
    let mut file = profiles_file(&host);
    file.push_str("\n[claude]\narguments = --add-dir \"/a b\" ~/x\n\n[codex]\narguments = --search\n");
    std::fs::write(host.0.join("config/profiles"), file).unwrap();
    until(|| {
        app.new_tab();
        rows(&mut app).iter().any(|row| row == "*Claude Code")
    });
    // → widens it onto the models of the account highlighted; a profile
    // that names none leaves it to the agent.
    send_key(&mut app, RIGHT, 0);
    see(&mut app, "\nagent-picker open wide ");
    column_is(&mut app, "model", &["*Default", "Haiku 5.5"]);
    while !app.scene().contains("\npicker-keys model\n") {
        send_key(&mut app, RIGHT, 0);
    }
    // ↓ chooses the next model; → goes to its efforts, where ↓ chooses too.
    send_key(&mut app, DOWN, 0);
    reads(&mut app, "picker-chosen ", "picker-chosen claude claude-haiku-5-5 -");
    column_is(&mut app, "effort", &["*Default", "Low", "High"]);
    send_key(&mut app, RIGHT, 0);
    see(&mut app, "\npicker-keys effort\n");
    send_key(&mut app, DOWN, 0);
    reads(&mut app, "picker-chosen ", "picker-chosen claude claude-haiku-5-5 low");
    // Under them what it starts with besides, which is nothing to type:
    // Tab leaves the keys where they are.
    reads(&mut app, "picker-starts line ", " whole | --add-dir \"/a b\" ~/x |  | --add-dir \"/a b\" ~/x");
    send_key(&mut app, TAB, 0);
    see(&mut app, "\npicker-keys effort\n");
    send_key(&mut app, RETURN, 0);
    claude_starts(&host, &format!("--add-dir /a b {}/x --model claude-haiku-5-5 --effort low", host.0.display()));
    until(|| tabs(&host) == 2 && !app.scene().contains("\nagent-picker "));

    // What a start chose is the profile's from then on: the next one
    // starts as this one did.
    app.new_tab();
    send_key(&mut app, RIGHT, 0);
    column_is(&mut app, "model", &["Default", "*Haiku 5.5"]);
    column_is(&mut app, "effort", &["Default", "*Low", "High"]);
    // A chat with another agent than Claude Code starts without its
    // arguments, and the line says so; one with it starts with them.
    app.click("picker-open-as chat");
    until(|| line(&mut app, "picker-open-as chat ").ends_with(" chosen"));
    app.pick("Codex");
    reads(&mut app, "picker-chosen ", "picker-chosen codex - -");
    reads(&mut app, "picker-starts line ", " whole | --search | · not in a chat | --search / A chat with Codex takes no arguments: open it in a Terminal to use them.");
    app.pick("Claude Code");
    reads(&mut app, "picker-starts line ", " whole | --add-dir \"/a b\" ~/x |  | --add-dir \"/a b\" ~/x");
    app.click("picker-open-as terminal");
    until(|| std::fs::read_to_string(host.0.join("config/settings")).is_ok_and(|t| t.contains("agents-open-as = terminal")));
    // ← from the models narrows it again; Esc puts it away.
    send_key(&mut app, RIGHT, 0);
    see(&mut app, "\npicker-keys model\n");
    send_key(&mut app, LEFT, 0);
    see(&mut app, "\nagent-picker open ");
    assert!(!app.scene().contains("\nagent-picker open wide ") && !app.scene().contains("\npicker-model ") && !app.scene().contains("\npicker-starts "), "{}", app.scene());
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagent-picker "));
    assert_eq!(tabs(&host), 2);
}

#[test]
fn wide_it_names_what_each_window_of_a_plan_has_left_and_a_model_found_opens_with_its_account() {
    let host = Client::new();
    let mut app = window(&host);
    until(|| app.new_tab().len() > 3);
    let work = at_of(&mut app, "Claude Code · Work");
    see(&mut app, &format!("\npicker-left {work} warning\n"));
    // A right press on the row widens it there: what it starts with, and
    // every window of its plan at the foot, little left in its tone.
    widen_on(&mut app, "Claude Code · Work");
    column_is(&mut app, "model", &["Default", "*Haiku 5.5"]);
    column_is(&mut app, "effort", &["Default", "Low", "*High"]);
    see(&mut app, "\npicker-meter Week 24% warning\n");
    see(&mut app, "\npicker-meter Fable 14% warning\n");
    see(&mut app, "\nbutton picker-open ");
    assert!(!app.scene().contains("\nbutton picker-agents "), "{}", app.scene());
    // 682 points wide, or as wide as the main area less eight points of
    // air on each side where that is narrower: never over the panel beside
    // it.
    let wide: Vec<i32> = line(&mut app, "agent-picker open wide ").split(' ').skip(3).take(4).map(|n| n.parse().unwrap()).collect();
    let main: Vec<i32> = line(&mut app, "card window ").split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
    assert_eq!(wide[2], 1364.min(main[2] - 32), "{wide:?} in {main:?}");
    assert!(wide[0] >= main[0] + 16 && wide[0] + wide[2] <= main[0] + main[2] - 16, "{wide:?} in {main:?}: {}", app.scene());
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagent-picker "));
    // Its key, ⌃⌘T, opens it under "+" too, and puts it away.
    app.ask("command 84");
    see(&mut app, "\nagent-picker open ");
    app.ask("command 84");
    until(|| !app.scene().contains("\nagent-picker "));
    // A model found opens with the account it was found with, at the
    // effort it had.
    app.new_tab();
    app.ask("commit haiku wo");
    until(|| rows(&mut app).first().is_some_and(|row| row == "*Haiku 5.5 · Claude Code · Work"));
    send_key(&mut app, RETURN, 0);
    until(|| tabs(&host) == 2 && !app.scene().contains("\nagent-picker "));
    until(|| profiles_of(&host).iter().any(|profile| profile.ends_with(" claude@work")));
}

#[test]
fn an_account_tells_its_plan_once_read_and_says_so_when_it_has_no_reading_or_nobody_signed_in() {
    let host = Client::new();
    // Work's plan answers once `hold` is gone; Pi runs on a key of its own;
    // nobody is signed in to Antigravity; Codex's answer is no answer.
    let held = include_str!("../usage/claude.sh").replace("    *'\"get_usage\"'*)\n", "    *'\"get_usage\"'*)\n      while [ -e \"$HOME/hold\" ]; do sleep 0.05; done\n");
    assert_ne!(held, include_str!("../usage/claude.sh"));
    std::fs::write(host.0.join("hold"), "").unwrap();
    claude(&host.0);
    install_in(&host, "usage-claude", &held);
    agent(&host.0, "pi");
    agent(&host.0, "codex");
    install_in(&host, ".local/bin/agy", "#!/bin/sh\ncase \"$1\" in models) exit 0;; usage) echo 'Error: Please sign in to view account usage. Launch the CLI without arguments to sign in.' >&2; exit 1;; esac\nexec cat\n");
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::create_dir_all(host.0.join(".claude-work")).unwrap();
    std::fs::write(host.0.join("config/profiles"), format!("[claude@work]\nname = Work\nhome = ~/.claude-work\nprogram = {}\n", host.0.join("usage-claude").display())).unwrap();
    terminal_in(&host, "Orbit", "Shell");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front) && app.scene().contains("\npane 1 "));
    until(|| ["Claude Code · Work", "Pi", "Antigravity", "Codex"].iter().all(|name| app.new_tab().iter().any(|row| row == name)));
    // Asked, and not told yet: the ring's track alone, no number.
    let work = at_of(&mut app, "Claude Code · Work");
    see(&mut app, &format!("\npicker-left {work} asking\n"));
    assert!(line(&mut app, &format!("pick {work} ")).ends_with(" Claude Code · Work"), "{}", app.scene());
    std::fs::remove_file(host.0.join("hold")).unwrap();
    see(&mut app, &format!("\npicker-left {work} warning\n"));
    reads(&mut app, &format!("pick {work} "), " Claude Code · Work | 24% left");
    let (pi, agy, codex) = (at_of(&mut app, "Pi"), at_of(&mut app, "Antigravity"), at_of(&mut app, "Codex"));
    reads(&mut app, &format!("pick {pi} "), " Pi | Its own key");
    see(&mut app, &format!("\npicker-left {pi} own-key\n"));
    reads(&mut app, &format!("pick {agy} "), " Antigravity | Sign in");
    see(&mut app, &format!("\npicker-left {agy} sign-in\n"));
    // A reading that failed: nothing, once it is no longer asked.
    see(&mut app, &format!("\npicker-left {codex} nothing\n"));
    assert!(line(&mut app, &format!("pick {codex} ")).ends_with(" Codex"), "{}", app.scene());
    maybe_save_frame(&mut app, &host.0, "plus-readings");
}

/// The rectangle a line of the scene that begins so tells first.
fn rect_after(app: &mut App, start: &str) -> [i32; 4] {
    let line = line(app, start);
    let mut numbers = line[start.len()..].split(' ').map(|n| n.parse().unwrap_or_else(|_| panic!("{line}")));
    std::array::from_fn(|_| numbers.next().unwrap())
}

#[test]
fn a_computer_without_an_agent_says_so_under_the_rows_while_nothing_is_typed() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front) && app.scene().contains("\npane 1 "));
    assert_eq!(rows_but_browser(&mut app), ["Terminal"]);
    let here = if cfg!(target_os = "macos") { "this Mac" } else { "this computer" };
    see(&mut app, &format!(" No agent was found on {here}\n"));
    // Under the rows, as tall as one, and the foot's "Agents…" stays.
    let last = app.picks().len() - 1;
    let [x, y, width, height] = rect_after(&mut app, &format!("pick {last} "));
    let note = rect_after(&mut app, "picker-note ");
    assert!(note[0] == x && note[2] == width && note[3] == height && note[1] > y, "{note:?}");
    assert!(app.scene().contains("\nbutton picker-agents "), "{}", app.scene());
    // Typed, the row it finds is all.
    app.ask("commit term");
    until(|| rows(&mut app) == ["*Terminal"]);
    assert!(!app.scene().contains("No agent"), "{}", app.scene());
    erase(&mut app, 4);
    see(&mut app, &format!(" No agent was found on {here}\n"));
    // Once there is one, the picker has its row and says nothing of it.
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagent-picker "));
    claude(&host.0);
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/profiles"), "").unwrap();
    until(|| app.new_tab().iter().any(|row| row == "Claude Code"));
    assert!(!app.scene().contains("No agent was found"), "{}", app.scene());
}

#[test]
fn another_computer_without_an_agent_is_named_where_none_was_found() {
    let pair = Pair::new();
    terminal_in(&pair.there, "Orbit", "Shell");
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    assert_eq!(app.new_tab(), ["Terminal"]);
    see(&mut app, " No agent was found on studio\n");
}

#[test]
fn another_computer_tells_what_its_plans_have_left() {
    let pair = Pair::new();
    install_in(&pair.there, ".local/bin/claude", include_str!("../usage/claude.sh"));
    terminal_in(&pair.there, "Orbit", "Shell");
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    until(|| app.new_tab().iter().any(|row| row == "Claude Code"));
    // Asked of its own program there, over the bridge.
    let own = at_of(&mut app, "Claude Code");
    see(&mut app, &format!("\npicker-left {own} warning\n"));
    assert!(line(&mut app, &format!("pick {own} ")).ends_with(" Claude Code | 24% left"), "{}", app.scene());
    assert!(pair.there.0.join("claude.args").exists() && !pair.here.0.join("claude.args").exists());
    // A page of the browser is one of this computer's.
    assert!(!app.new_tab().iter().any(|row| row == "Browser"), "{}", app.scene());
}

/// The row "+" opens on, by its name, once it is opened anew.
fn opens_on(app: &mut App) -> String {
    app.new_tab();
    rows(app).into_iter().find_map(|row| row.strip_prefix('*').map(str::to_owned)).unwrap_or_default()
}

#[test]
fn the_plus_opens_on_the_profile_its_project_was_last_started_with_also_from_another_window() {
    let host = Client::new();
    let mut first = window(&host);
    // Nothing started yet: the first profile. A press opens Work, and "+"
    // opens on it next.
    until(|| opens_on(&mut first) == "Claude Code");
    first.pick("Claude Code · Work");
    until(|| tabs(&host) == 2);
    until(|| opens_on(&mut first) == "Claude Code · Work");
    send_key(&mut first, ESCAPE, 0);
    // A second window opens Codex in the same project. Its computer notes
    // it, and once the first window's list has come, its "+" opens on
    // Codex, though Work was the one started from it; Return opens it.
    let mut second = App::start(&host, &["app", "--control"]);
    second.ask("resize 1280 800");
    until(|| second.row("local.Orbit").is_some_and(|row| row.front) && second.scene().contains("\nbutton new-tab "));
    until(|| second.new_tab().iter().any(|row| row == "Codex"));
    second.pick("Codex");
    until(|| tabs(&host) == 3);
    until(|| host.ok(&["projects", "list"]).contains(r#""lastStart":{"profile":"codex"}}"#));
    until(|| opens_on(&mut first) == "Codex");
    send_key(&mut first, RETURN, 0);
    until(|| tabs(&host) == 4);
    until(|| started(&host.0).lines().filter(|line| line.starts_with("codex ")).count() == 2);
}

#[test]
fn under_the_plus_a_computer_of_before_its_notes_opens_on_the_profile_started_last_from_this_window() {
    let pair = Pair::earlier("0.26");
    let there = &pair.there;
    claude(&there.0);
    agent(&there.0, "codex");
    std::fs::create_dir_all(there.0.join("config")).unwrap();
    std::fs::write(there.0.join("config/profiles"), "[claude@work]\nname = Work\n").unwrap();
    terminal_in(there, "Orbit", "Shell");
    let tabs = || there.ok(&["layout"]).lines().filter(|line| line.starts_with("tab ")).count();
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    // It tells nothing of what was started there: the first profile, then
    // the one this window started last.
    until(|| opens_on(&mut app) == "Claude Code");
    app.pick("Claude Code · Work");
    until(|| tabs() == 2);
    until(|| opens_on(&mut app) == "Claude Code · Work");
    send_key(&mut app, ESCAPE, 0);
    // A start of Codex made there, in a window of its own, is not one this
    // window is told of.
    let mut own = App::start(there, &["app", "--control"]);
    own.ask("resize 1280 800");
    until(|| own.row("local.Orbit").is_some_and(|row| row.front) && own.scene().contains("\nbutton new-tab "));
    until(|| own.new_tab().iter().any(|row| row == "Codex"));
    own.pick("Codex");
    until(|| tabs() == 3);
    assert!(there.ok(&["projects", "list"]).contains(r#""lastStart":{"profile":"codex"}}"#));
    // Once this window shows the third tab, its list is of after it.
    until(|| app.scene().lines().filter(|line| line.starts_with("tab ")).count() == 3);
    assert_eq!(opens_on(&mut app), "Claude Code · Work");
}

#[test]
fn a_computer_of_before_profiles_starts_its_agents_as_it_always_did() {
    let pair = Pair::earlier("0.24");
    agent(&pair.there.0, "codex");
    terminal_in(&pair.there, "Orbit", "Shell");
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    until(|| app.new_tab().iter().any(|row| row == "Codex"));
    // A plain row for each agent: nothing of its plan, no › and no columns.
    let scene = app.scene();
    assert!(!scene.contains("\npicker-go ") && !scene.contains("\npicker-left ") && !scene.contains("\nbutton picker-agents "), "{scene}");
    send_key(&mut app, RIGHT, 0);
    send_key(&mut app, TAB, 0);
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(!app.scene().contains("\nagent-picker open wide ") && !app.scene().contains("\npicker-model "), "{}", app.scene());
    app.pick("Codex");
    let orbit = pair.there.0.join("Orbit").canonicalize().unwrap();
    until(|| started(&pair.there.0).lines().any(|line| line.starts_with("codex ") && line.ends_with(&format!(" in {}", orbit.display()))));
    // The Agents page names it and says why it shows nothing more.
    app.ask("settings");
    app.settings_to_agents();
    until(|| app.scene().contains("setting agent-profiles "));
    app.click("setting agent-profiles");
    see(&mut app, "\nagents page ");
    reads(&mut app, "agents-earlier studio ", " | An earlier Moonship: update it to set up agents there");
    assert!(!app.scene().contains("agents-account studio.") && !app.scene().contains("button agents-add studio"), "{}", app.scene());
    // It was asked nothing of profiles or plans.
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(!pair.here.0.join("asked-of-earlier").exists(), "{:?}", std::fs::read_to_string(pair.here.0.join("asked-of-earlier")));
    // As a command asking it would be told.
    let _ = pair.here.command(&["--on", "studio", "profiles"]).env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())).output();
    until(|| std::fs::read_to_string(pair.here.0.join("asked-of-earlier")).is_ok_and(|asked| asked == "62\n"));
}

#[test]
fn a_row_of_an_agent_in_a_profile_says_the_profiles_title_where_it_says_the_agents() {
    let host = Client::new();
    let mut app = window(&host);
    let out = host.command(&["open", "--", "agent:claude@work"]).current_dir(host.0.join("Orbit")).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let id = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    let row = |app: &mut App| line(app, &format!("agent local.{id} "));
    // Told nothing yet, it goes by the profile's title.
    until(|| row(&mut app).ends_with(" Claude Code · Work | "));
    // Named, its second line says the profile, and so does what is told of
    // the row and of its tab under the pointer.
    host.ok(&["rename", &id, "Fix"]);
    until(|| row(&mut app).ends_with(" Fix | Claude Code · Work"));
    let place = row(&mut app);
    let at: Vec<i32> = place.split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
    app.ask(&format!("mouse move 0 {} {}", at[0] + at[2] / 2, at[1] + at[3] / 2));
    assert_eq!(app.ask("tip").trim(), "ok Fix · Claude Code · Work");
    // An agent in its own profile is told of as it always was.
    let own = host.command(&["open", "--", "agent:codex"]).current_dir(host.0.join("Orbit")).output().unwrap();
    let own = String::from_utf8(own.stdout).unwrap().trim().to_owned();
    host.ok(&["rename", &own, "Plan"]);
    until(|| line(&mut app, &format!("agent local.{own} ")).ends_with(" Plan | Codex"));
    maybe_save_frame(&mut app, &host.0, "sidebar-profile");
}

/// The profiles file of the window's computer.
fn profiles_file(host: &Client) -> String {
    std::fs::read_to_string(host.0.join("config/profiles")).unwrap_or_default()
}

/// How often Work's program was asked what its plan has left.
fn asked(host: &Client) -> usize {
    std::fs::read_to_string(host.0.join("claude.homes")).unwrap_or_default().lines().count()
}

/// Chooses the row of `profile` on the page, and waits for its detail.
#[track_caller]
fn choose(app: &mut App, profile: &str) {
    app.click(&format!("agents-account {profile}"));
    see(app, &format!("\nagents-detail {profile} "));
    settled(app);
}

/// Waits until no change of the page is on its way: while one is, its
/// account's controls take none.
#[track_caller]
fn settled(app: &mut App) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    let busy = |line: &str| (line.starts_with("agents-") || line.starts_with("button agents-")) && (line.contains(" sending") || line.contains(" held"));
    while app.scene().lines().any(busy) {
        assert!(std::time::Instant::now() < deadline, "a change never arrives: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Writes `value` in place of what the page's field `field` has, and keeps
/// it with Return.
#[track_caller]
fn keep(app: &mut App, field: &str, value: &str) {
    settled(app);
    app.click(&format!("agents-field {field}"));
    app.ask("command 21");
    app.ask(&format!("commit {value}"));
    send_key(app, RETURN, 0);
}

#[test]
fn the_agents_page_lists_each_account_with_its_plan_and_changes_them_on_their_computer() {
    let host = Client::new();
    let mut app = window(&host);
    // From the foot of the picker "+" opens.
    until(|| app.new_tab().len() > 3);
    app.click("button picker-agents");
    see(&mut app, "\nagents page ");
    assert!(!app.scene().contains("\nagent-picker "));
    // One computer: no tabs.
    assert!(!app.scene().contains("\nagents-tab "), "{}", app.scene());
    // The plan and every window, in the same words as the start card's.
    until(|| line(&mut app, "agents-account local.claude@work ").contains(" | Claude Code · Work | Max"));
    choose(&mut app, "local.claude@work");
    until(|| line(&mut app, "agents-window local.claude@work ").contains(" | Week | 24% left | resets "));
    assert!(app.scene().lines().any(|line| line.starts_with("agents-window local.claude@work ") && line.contains(" | Fable week | 14% left | resets ")), "{}", app.scene());
    assert!(line(&mut app, "agents-account local.claude@work ").ends_with(" 24% left"), "{}", app.scene());
    reads(&mut app, "agents-account local.claude ", " | sign-in");
    see(&mut app, "\nbutton agents-row-sign-in local.claude ");
    assert!(line(&mut app, "agents-account local.codex ").ends_with(" | "), "{}", app.scene());
    assert!(!app.scene().contains("agents-row-sign-in local.claude@work"), "{}", app.scene());
    maybe_save_frame(&mut app, &host.0, "agents");

    // Opened again, it asks what was read lately no more; Refresh asks anew.
    let before = asked(&host);
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagents page "));
    app.ask("settings");
    app.settings_to_agents();
    until(|| app.scene().contains("setting agent-profiles "));
    app.click("setting agent-profiles");
    see(&mut app, "\nagents page ");
    std::thread::sleep(std::time::Duration::from_millis(600));
    assert_eq!(asked(&host), before);
    app.click("button agents-refresh");
    until(|| asked(&host) == before + 1);

    // A new profile: the agents there, its name in the field that has the
    // focus, then whose sign-in it uses: one under the other.
    app.click("button agents-add local");
    see(&mut app, "\nagents-form add ");
    let agents: Vec<String> = app.scene().lines().filter(|line| line.starts_with("button agents-new-agent ")).map(|line| line.rsplit(" | ").next().unwrap_or_default().to_owned()).collect();
    assert_eq!(agents, ["Claude Code", "Codex"], "{}", app.scene());
    holds_line(&mut app, "button agents-new-agent local.claude ", " chosen ");
    let top = |app: &mut App, start: &str, at: usize| line(app, start).split(' ').nth(at).and_then(|y| y.parse::<i32>().ok()).unwrap();
    assert!(line(&mut app, "agents-field add ").contains(" focused"), "{}", app.scene());
    assert!(top(&mut app, "button agents-new-agent local.claude ", 4) < top(&mut app, "agents-field add ", 3) && top(&mut app, "agents-field add ", 3) < top(&mut app, "button agents-new-sign-in local.claude ", 4), "{}", app.scene());
    // Each way to sign in is said in words since 0.28.
    holds_line(&mut app, "button agents-new-sign-in local.claude ", " chosen | Share Claude Code's sign-in | ");
    app.ask("commit Office");
    maybe_save_frame(&mut app, &host.0, "agents-add");
    // Return goes on through its fields, and adds from the last.
    for _ in 0..3 {
        send_key(&mut app, RETURN, 0);
    }
    until(|| line(&mut app, "agents-account local.claude@office ").contains(" chosen") && line(&mut app, "agents-account local.claude@office ").contains(" | Claude Code · Office | "));
    assert!(profiles_file(&host).ends_with("\n[claude@office]\nname = Office\n"), "{}", profiles_file(&host));

    // A name: not for an agent's own profile, which keeps its arguments,
    // its own sign-in and Sign In.
    choose(&mut app, "local.claude");
    assert!(!app.scene().contains("\nagents-field name "), "{}", app.scene());
    for part in ["\nagents-field arguments ", "\nbutton agents-own-login local.claude ", "\nbutton agents-sign-in local.claude "] {
        assert!(app.scene().contains(part), "{part} {}", app.scene());
    }
    choose(&mut app, "local.claude@office");
    reads(&mut app, "agents-field name ", " | Office");
    keep(&mut app, "name", "Ofis");
    until(|| line(&mut app, "agents-account local.claude@office ").contains(" | Claude Code · Ofis | "));
    assert!(profiles_file(&host).contains("\n[claude@office]\nname = Ofis\n"), "{}", profiles_file(&host));

    // Arguments: what its computer refuses stands under the field, in its
    // words, nothing is written, and (since 0.28) the field keeps what was
    // typed, to be put right.
    keep(&mut app, "arguments", "--resume abc");
    until(|| line(&mut app, "agents-refused local.claude@office ").contains("--resume"));
    reads(&mut app, "agents-field arguments ", " | --resume abc");
    assert!(!profiles_file(&host).contains("--resume"));
    maybe_save_frame(&mut app, &host.0, "agents-refused");
    keep(&mut app, "arguments", "--add-dir '~/x y'");
    until(|| profiles_file(&host).contains("\narguments = --add-dir '~/x y'\n"));
    reads(&mut app, "agents-field arguments ", " | --add-dir '~/x y'");
    assert!(!app.scene().contains("\nagents-refused "), "{}", app.scene());

    // The agent's usual sign-in, then one of its own again. Its folder
    // shows while it has one. (Work begins in one of its own: two profiles
    // of one folder are one sign-in, and one plan read once.)
    choose(&mut app, "local.claude@work");
    holds_line(&mut app, "agents-says local.claude@work ", " | ~/.claude-work");
    settled(&mut app);
    app.click("button agents-shared-login local.claude@work");
    until(|| !profiles_file(&host).contains(".claude-work"));
    see(&mut app, "\nbutton agents-own-login local.claude@work ");
    assert!(!app.scene().contains("homes/claude-work"), "{}", app.scene());
    settled(&mut app);
    app.click("button agents-own-login local.claude@work");
    until(|| profiles_file(&host).contains("\nhome = ~/.config/moonship/homes/claude-work\n"));
    see(&mut app, "\nbutton agents-shared-login local.claude@work ");
    // Beside the longer words of its button since 0.28, cut at its front.
    holds_line(&mut app, "agents-says local.claude@work ", "/moonship/homes/claude-work");

    // Remove asks first.
    choose(&mut app, "local.claude@office");
    app.click("button agents-remove local.claude@office");
    reads(&mut app, "agents-question remove local.claude@office ", " | Remove Claude Code · Ofis?");
    assert!(profiles_file(&host).contains("[claude@office]"));
    app.click("button agents-remove-yes local.claude@office");
    until(|| !app.scene().contains("agents-account local.claude@office "));
    assert!(!profiles_file(&host).contains("[claude@office]"), "{}", profiles_file(&host));

    // The file, in the editor the system has for text.
    app.click("button agents-more local");
    assert_eq!(app.menu(), ["Open Profiles File"]);
    app.choose("Open Profiles File");
    assert_eq!(app.ask("opened").trim(), format!("ok {}", host.0.join("config/profiles").display()));

    // Sign In starts it in a Terminal of its own, and the page goes.
    let before = tabs(&host);
    app.click("button agents-row-sign-in local.claude");
    until(|| !app.scene().contains("\nagents page ") && tabs(&host) == before + 1);
}

/// Waits for a line that begins so and has `has` in it.
#[track_caller]
fn holds_line(app: &mut App, start: &str, has: &str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    while !app.scene().lines().any(|line| line.starts_with(start) && line.contains(has)) {
        assert!(std::time::Instant::now() < deadline, "{start}… never holds {has:?}: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn the_agents_page_has_a_tab_for_another_computer_whose_changes_go_there() {
    let pair = Pair::new();
    install_in(&pair.there, ".local/bin/claude", include_str!("../usage/claude.sh"));
    terminal_in(&pair.there, "Orbit", "Shell");
    terminal_in(&pair.here, "Orbit", "Shell");
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some());
    app.click("workspace studio.Orbit");
    see(&mut app, "active-computer studio ");
    until(|| app.new_tab().iter().any(|row| row == "Claude Code"));
    app.click("button picker-agents");
    see(&mut app, "\nagents page ");
    // A tab for each computer, the one in front first, and chosen.
    holds_line(&mut app, "agents-tab studio ", " chosen | studio");
    let tabs: Vec<String> = app.scene().lines().filter_map(|line| line.strip_prefix("agents-tab ")).map(|line| line.split(' ').next().unwrap().to_owned()).collect();
    assert_eq!(tabs, ["studio", "local"], "{}", app.scene());
    until(|| line(&mut app, "agents-account studio.claude ").contains(" | Claude Code | Max"));
    // No file of another computer is opened here.
    assert!(!app.scene().contains("\nbutton agents-more "), "{}", app.scene());
    app.click("button agents-add studio");
    see(&mut app, "\nagents-form add studio ");
    app.ask("commit Remote");
    // Return goes on through its fields, and adds from the last.
    for _ in 0..3 {
        send_key(&mut app, RETURN, 0);
    }
    until(|| line(&mut app, "agents-account studio.claude@remote ").contains(" | Claude Code · Remote | "));
    let there = std::fs::read_to_string(pair.there.0.join("config/profiles")).unwrap();
    assert!(there.ends_with("[claude@remote]\nname = Remote\n"), "{there}");
    assert!(!pair.here.0.join("config/profiles").exists());
    // This computer's tab shows its own, and its file.
    app.click("agents-tab local");
    holds_line(&mut app, "agents-tab local ", " chosen | ");
    see(&mut app, "\nbutton agents-more local ");
    assert!(!app.scene().contains("\nagents-account studio."), "{}", app.scene());
}

/// Antigravity, which lists a model at each of its levels, tells nothing of
/// its plan, and says what it was started with.
const AGY: &str = "#!/bin/sh\ncase \"$1\" in models) printf 'flash-low\\tGemini 4 Flash (Low)\\nflash-high\\tGemini 4 Flash (High)\\n'; exit 0;; usage) exit 1;; esac\necho \"$*\" >> \"$HOME/agy.args\"\nexec cat\n";

#[test]
fn wide_it_opens_antigravity_at_a_level_chats_as_chosen_and_a_profile_back_at_default() {
    let host = Client::new();
    install_in(&host, ".local/bin/agy", AGY);
    let mut app = window(&host);
    // Antigravity at a level of its model: a level is chosen, never none.
    until(|| app.new_tab().iter().any(|row| row == "Antigravity"));
    widen_on(&mut app, "Antigravity");
    press_value(&mut app, "model", "Gemini 4 Flash");
    column_is(&mut app, "effort", &["*Low", "High"]);
    press_value(&mut app, "effort", "High");
    reads(&mut app, "picker-chosen ", "picker-chosen agy flash high");
    app.click("button picker-open");
    until(|| !app.scene().contains("\nagent-picker "));
    let agy = || std::fs::read_to_string(host.0.join("agy.args")).unwrap_or_default();
    until(|| !agy().is_empty());
    assert!(agy().contains("flash") && agy().contains("high"), "{}", agy());
    until(|| profiles_file(&host).contains("\n[agy]\nmodel = flash\neffort = high\n"));
    // As chats, from now on: it, and one of its profiles; an Antigravity
    // in a Terminal is its chat.
    let mut file = profiles_file(&host);
    file.push_str("\n[agy@fast]\nname = Fast\n");
    std::fs::write(host.0.join("config/profiles"), file).unwrap();
    until(|| app.new_tab().iter().any(|row| row == "Antigravity · Fast"));
    app.click("picker-open-as chat");
    until(|| std::fs::read_to_string(host.0.join("config/settings")).is_ok_and(|t| t.contains("agents-open-as = chat")));
    for row in ["Antigravity", "Antigravity · Fast"] {
        let before = tabs(&host);
        until(|| app.new_tab().iter().any(|listed| listed == "Antigravity · Fast"));
        app.pick(row);
        until(|| !app.scene().contains("\nagent-picker "));
        until(|| tabs(&host) == before + 1);
        // Its tab is there a moment before it is known to hold a chat.
        until(|| host.ok(&["layout"]).lines().any(|line| line.starts_with(&format!("chat {} ", before + 1))));
        let layout = host.ok(&["layout"]);
        assert_eq!(layout.contains(&format!("profile {} agy@fast", before + 1)), row.ends_with("Fast"), "{layout}");
    }
    // Claude Code as a chat.
    until(|| app.new_tab().iter().any(|row| row == "Claude Code"));
    app.pick("Claude Code");
    until(|| host.ok(&["layout"]).lines().filter(|line| line.starts_with("chat ")).count() == 3);

    // Work's model taken back to the agent's default: its effort goes with
    // it, and it starts with neither.
    app.new_tab();
    app.click("picker-open-as terminal");
    widen_on(&mut app, "Claude Code · Work");
    column_is(&mut app, "model", &["Default", "*Haiku 5.5"]);
    press_value(&mut app, "model", "Default");
    reads(&mut app, "picker-chosen ", "picker-chosen claude@work - -");
    column_is(&mut app, "effort", &["*Default"]);
    assert!(profiles_file(&host).contains("model = claude-haiku-5-5\neffort = high\n"), "{}", profiles_file(&host));
    let before = tabs(&host);
    send_key(&mut app, RETURN, 0);
    until(|| tabs(&host) == before + 1);
    until(|| {
        let file = profiles_file(&host);
        let work = file.split("\n\n").find(|part| part.starts_with("[claude@work]")).unwrap_or_default().to_owned();
        work.starts_with("[claude@work]\nname = Work\nhome = ~/.claude-work\nprogram = ") && !work.contains("model") && !work.contains("effort")
    });
    until(|| app.new_tab().len() > 3);
    widen_on(&mut app, "Claude Code · Work");
    column_is(&mut app, "model", &["*Default", "Haiku 5.5"]);
}

/// On the way to the computer over there: what it is asked of its
/// profiles, written down here; and, once `refuse-start` is here, one start
/// of Work made one of a profile it does not have.
const LOGGED: &str = r#"
use strict; binmode STDIN; binmode STDOUT; $| = 1;
sub take { my $n = shift; my $all = ""; $n && (read(STDIN, $all, $n) // 0) != $n and exit; $all }
while (1) {
    my $head = take(9); my $data = take(unpack "x5V", $head);
    if ($data =~ /^.{4}\x3e/s) { (my $text = substr($data, 5)) =~ s/[^\x20-\x7e]+/ /g; if (open(my $log, ">>", "$ENV{HOME}/profiles-asked")) { print $log "$text\n" } }
    elsif (-e "$ENV{HOME}/refuse-start" && $data =~ s/agent:claude\@work/agent:claude\@wurk/) { unlink "$ENV{HOME}/refuse-start" }
    print $head, $data;
}
"#;

#[test]
fn a_start_from_the_wide_picker_changes_nothing_of_its_profile_and_what_its_computer_refuses_is_said_where_the_tab_was_to_be() {
    let pair = Pair::through(&format!("/usr/bin/perl -e '{}' | ", LOGGED.replace('\'', r"'\''")), "");
    let (here, there) = (&pair.here, &pair.there);
    claude(&there.0);
    install_in(there, "usage-claude", include_str!("../usage/claude.sh"));
    let file = there.0.join("config/profiles");
    std::fs::create_dir_all(there.0.join("config")).unwrap();
    std::fs::write(&file, format!("[claude@work]\nname = Work\nprogram = {}\narguments = --verbose\nmodel = claude-haiku-5-5\neffort = high\n", there.0.join("usage-claude").display())).unwrap();
    terminal_in(there, "Orbit", "Shell");
    let mut app = App::start(here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    let open = |app: &mut App| {
        until(|| app.new_tab().iter().any(|row| row == "Claude Code · Work"));
        widen_on(app, "Claude Code · Work");
    };
    // What the agent was started with, not a reading of its plan after it.
    let args = || std::fs::read_to_string(there.0.join("claude.started")).unwrap_or_default();

    // Default: it starts with neither and with its own arguments, as the
    // line said, and the profile names neither once it is there.
    open(&mut app);
    column_is(&mut app, "model", &["Default", "*Haiku 5.5"]);
    press_value(&mut app, "model", "Default");
    reads(&mut app, "picker-starts line ", " whole | --verbose |  | --verbose");
    send_key(&mut app, RETURN, 0);
    until(|| args().trim() == "--verbose");
    until(|| !std::fs::read_to_string(&file).unwrap().contains("model"));
    assert!(!std::fs::read_to_string(&file).unwrap().contains("effort"));

    // Refused only at the start: the picker is gone, and its computer's
    // words are said where the tab was to be.
    open(&mut app);
    std::fs::write(here.0.join("refuse-start"), "").unwrap();
    send_key(&mut app, RETURN, 0);
    see(&mut app, "\nopening failed ");
    assert!(line(&mut app, "opening failed ").contains("There is no profile called claude@wurk"), "{}", app.scene());
    assert!(!app.scene().contains("\nagent-picker "), "{}", app.scene());

    // Of the profile, the window asked its list alone: never to change it.
    let asked = std::fs::read_to_string(here.0.join("profiles-asked")).unwrap_or_default();
    assert!(!asked.lines().any(|line| line.split(' ').any(|word| word == "set")), "{asked}");
}

/// The picker hangs from the "+" also where the strip moves it while it is
/// open: a title that changes makes its tab wider.
#[test]
fn the_picker_hangs_from_the_plus_where_a_longer_title_moved_it() {
    let host = Client::new();
    let mut app = window(&host);
    until(|| app.new_tab().len() > 3);
    let plus = line(&mut app, "button new-tab ");
    let opened = line(&mut app, "agent-picker open ");
    host.ok(&["rename", "1", "A title much longer than Shell"]);
    until(|| line(&mut app, "button new-tab ") != plus);
    let x = |line: &str| line.split(' ').nth(2).unwrap().parse::<i32>().unwrap();
    let (under, moved) = (line(&mut app, "agent-picker open "), line(&mut app, "button new-tab "));
    assert_eq!(x(&under), x(&moved), "opened {opened} under {plus}; now {under} / {moved}");
}

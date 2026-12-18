//! The card "+" opens: each profile of the computer in front, started as
//! last time with a press, or with the options of one start; what each
//! plan has left; and a computer of before profiles, whose agents start as
//! they always did. Stand-ins take the agents' places.
use super::*;
use crate::made_up::{agent, claude, started};

const TAB: u16 = 0x30;
const RETURN: u16 = 0x24;
const ESCAPE: u16 = 0x35;
const DELETE: u16 = 0x33;
const DOWN: u16 = 0x7d;
const RIGHT: u16 = 0x7c;

/// A window on this computer, which has Claude Code with a second profile,
/// Work, whose program tells what its plan has left, and Codex.
fn window(host: &Client) -> App {
    claude(&host.0);
    agent(&host.0, "codex");
    install_in(host, "usage-claude", include_str!("../usage/claude.sh"));
    let work = format!("[claude@work]\nname = Work\nprogram = {}\nmodel = claude-haiku-5-5\neffort = high\n", host.0.join("usage-claude").display());
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/profiles"), work).unwrap();
    terminal_in(host, "Orbit", "Shell");
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front) && app.scene().contains("\npane 1 "));
    app
}

/// The rows of the card by their names, a star before the chosen one.
fn rows(app: &mut App) -> Vec<String> {
    app.picks().into_iter().map(|row| row.split(" | ").next().unwrap_or_default().to_owned()).collect()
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

#[test]
fn the_plus_opens_a_card_that_starts_a_profile_as_last_time_and_narrows_as_one_types() {
    let host = Client::new();
    let mut app = window(&host);
    let orbit = host.0.join("Orbit").canonicalize().unwrap();
    // Each profile in the computer's order, then what else a tab can be;
    // the first is chosen.
    until(|| app.new_tab().starts_with(&["Claude Code".to_owned(), "Claude Code · Work".to_owned(), "Codex".to_owned(), "Terminal".to_owned()]));
    assert_eq!(rows(&mut app)[0], "*Claude Code");
    assert_eq!(app.scene().matches("\nnew-tab-more ").count(), 3, "a › on each profile: {}", app.scene());
    // What a profile starts with, as the models list calls it, and what its
    // plan has left: little, so when it starts anew, in the warning colour.
    // The agent as it is installed names neither, and its stand-in tells of
    // no account: signed out, dim. Codex tells nothing.
    see(&mut app, "\nnew-tab-left 1 warning\n");
    let work = line(&mut app, "pick 1 ");
    assert!(work.contains(" Claude Code · Work | ") && work.contains(" | Week 24% left · resets "), "{work}");
    // Its model as the list calls it, once the agent told it.
    let resets = work.rsplit(" | ").next().unwrap().to_owned();
    reads(&mut app, "pick 1 ", &format!(" Claude Code · Work | Haiku 5.5 · High | {resets}"));
    reads(&mut app, "pick 0 ", " chosen Claude Code | signed out");
    see(&mut app, "\nnew-tab-left 0 dim\n");
    assert!(line(&mut app, "pick 2 ").ends_with(" Codex"), "{}", app.scene());
    // Typing narrows by a word of the title or the id, and chooses the first
    // it begins.
    app.ask("commit co");
    until(|| rows(&mut app) == ["Claude Code", "Claude Code · Work", "*Codex", "Resume a Conversation…"]);
    erase(&mut app, 2);
    app.ask("commit work");
    until(|| rows(&mut app) == ["*Claude Code · Work"]);
    app.ask("commit zz");
    see(&mut app, "\nnew-tab-note 0 0 0 0 Nothing called “workzz”\n");
    assert!(rows(&mut app).is_empty());
    erase(&mut app, 2);
    // Return starts it as it is set up, in the workspace in front.
    send_key(&mut app, RETURN, 0);
    until(|| tabs(&host) == 2 && !app.scene().contains("\nnew-tab "));
    // The card opens on it next time.
    until(|| app.new_tab().len() > 3);
    assert_eq!(rows(&mut app)[1], "*Claude Code · Work");
    // A press on a row starts it too.
    app.pick("Codex");
    until(|| started(&host.0).lines().any(|line| line.starts_with("codex ") && line.ends_with(&format!(" in {}", orbit.display()))));
    until(|| tabs(&host) == 3);
    app.new_tab();
    assert_eq!(rows(&mut app)[2], "*Codex");
    // One its computer refuses is not the one started last: here it is gone
    // from the file since the card was shown.
    std::fs::write(host.0.join("config/profiles"), "").unwrap();
    app.pick("Claude Code · Work");
    see(&mut app, "\nopening failed ");
    assert!(line(&mut app, "opening failed ").contains("There is no profile called claude@work"), "{}", app.scene());
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nopening "));
    app.new_tab();
    assert_eq!(rows(&mut app).iter().find(|row| row.starts_with('*')).map(String::as_str), Some("*Codex"));
    // Esc puts it away.
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nnew-tab "));
}

#[test]
fn the_options_start_one_with_its_own_model_effort_and_arguments_and_say_what_was_refused() {
    let host = Client::new();
    let mut app = window(&host);
    until(|| app.new_tab().first().is_some_and(|row| row == "Claude Code"));
    // Tab, →, a right press or the › lead to the options of the row.
    send_key(&mut app, TAB, 0);
    see(&mut app, "\nnew-tab options ");
    see(&mut app, "\nnew-tab-head back ");
    assert!(line(&mut app, "new-tab-head back ").ends_with(" Claude Code | "), "{}", app.scene());
    // A profile that names no model leaves it to the agent: so does the effort.
    reads(&mut app, "new-tab-line model ", "focused | Default");
    reads(&mut app, "new-tab-line effort ", " off | Default");
    assert!(line(&mut app, "new-tab-arguments field ").contains(" | "), "{}", app.scene());
    // The models of the agent's list, under the value.
    app.click("new-tab-line model");
    assert_eq!(app.menu(), ["Default", "Haiku 5.5"]);
    app.choose("Haiku 5.5");
    reads(&mut app, "new-tab-line model ", "| Haiku 5.5");
    reads(&mut app, "new-tab-line effort ", " | Default");
    // ↓ goes to the effort, → to its next level.
    send_key(&mut app, DOWN, 0);
    send_key(&mut app, RIGHT, 0);
    reads(&mut app, "new-tab-line effort ", "focused | Low");
    // What is typed is the arguments of this start, which its computer
    // splits as a shell does, ~ its home.
    app.ask("commit --add-dir \"/a b\" ~/x");
    reads(&mut app, "new-tab-arguments field ", "| --add-dir \"/a b\" ~/x");
    send_key(&mut app, RETURN, 0);
    claude_starts(&host, &format!("--add-dir /a b {}/x --model claude-haiku-5-5 --effort low", host.0.display()));
    until(|| tabs(&host) == 2 && !app.scene().contains("\nnew-tab "));

    // What a start chose is the profile's from then on: the next one
    // starts as this one did.
    app.new_tab();
    reads(&mut app, "pick 0 ", " chosen Claude Code | Haiku 5.5 · Low | signed out");
    send_key(&mut app, TAB, 0);
    reads(&mut app, "new-tab-line model ", "focused | Haiku 5.5");
    reads(&mut app, "new-tab-line effort ", " | Low");
    // What the computer refuses is said on the card, which stays.
    app.ask("commit --resume x");
    send_key(&mut app, RETURN, 0);
    until(|| line(&mut app, "new-tab-says ").starts_with("new-tab-says problem "));
    let said = line(&mut app, "new-tab-says ");
    assert!(said.contains("--resume"), "{said}");
    assert_eq!(tabs(&host), 2);
    // An open quote is said before, and keeps Start off.
    erase(&mut app, "--resume x".len());
    app.ask("commit \"half");
    reads(&mut app, "new-tab-says ", "problem A quote is left open.");
    assert!(line(&mut app, "button new-tab-start ").ends_with(" off"), "{}", app.scene());
    send_key(&mut app, RETURN, 0);
    assert_eq!(tabs(&host), 2);

    // Always adds them to the profile's own first, and the start says none.
    send_key(&mut app, ESCAPE, 0);
    see(&mut app, "\nnew-tab list ");
    send_key(&mut app, TAB, 0);
    app.ask("commit --verbose");
    app.click("new-tab-always check");
    reads(&mut app, "new-tab-always check ", " on");
    send_key(&mut app, RETURN, 0);
    claude_starts(&host, "--verbose --model claude-haiku-5-5 --effort low");
    let profiles = std::fs::read_to_string(host.0.join("config/profiles")).unwrap();
    assert!(profiles.contains("\narguments = --verbose\n"), "{profiles}");
    // Under the field, the next time: what the profile adds already.
    until(|| tabs(&host) == 3);
    app.new_tab();
    send_key(&mut app, TAB, 0);
    reads(&mut app, "new-tab-says ", "note After the profile's own: --verbose");

    // A chat with another agent than Claude Code takes no arguments.
    send_key(&mut app, ESCAPE, 0);
    app.ask("commit codex");
    until(|| rows(&mut app) == ["*Codex"]);
    send_key(&mut app, TAB, 0);
    see(&mut app, "\nnew-tab-form chat ");
    app.click("new-tab-form chat");
    reads(&mut app, "new-tab-says ", "note A chat with Codex takes no arguments");
    assert!(line(&mut app, "new-tab-arguments field ").contains(" off"), "{}", app.scene());
    // ← on the head, or Esc, goes back.
    send_key(&mut app, ESCAPE, 0);
    see(&mut app, "\nnew-tab list ");
}

#[test]
fn what_each_plan_has_left_is_named_window_by_window_on_its_options() {
    let host = Client::new();
    let mut app = window(&host);
    until(|| app.new_tab().len() > 3);
    see(&mut app, "\nnew-tab-left 1 warning\n");
    let left = format!("Haiku 5.5 · High | {}", line(&mut app, "pick 1 ").rsplit(" | ").next().unwrap());
    reads(&mut app, "pick 1 ", &left);
    // A right press on the row leads to its options.
    let (x, y) = app.center_of("pick 1");
    app.ask(&format!("mouse down 1 {x} {y}"));
    app.ask(&format!("mouse up 1 {x} {y}"));
    see(&mut app, "\nnew-tab options ");
    // In the same words as its row, every window.
    let head = format!(" Claude Code · Work | Week 24% left · Fable week 14% left · resets {}", left.rsplit(" · resets ").next().unwrap());
    reads(&mut app, "new-tab-head back ", &head);
    reads(&mut app, "new-tab-line model ", "focused | Haiku 5.5");
    reads(&mut app, "new-tab-line effort ", "| High");
    // ← on the head goes back to the list; Esc there puts it away.
    send_key(&mut app, 0x7e, 0);
    see(&mut app, "\nnew-tab-focus head\n");
    send_key(&mut app, 0x7b, 0);
    see(&mut app, "\nnew-tab list ");
    let under = line(&mut app, "new-tab list ");
    // It hangs from the + as a menu does, off the sidebar.
    let x = |line: &str| line.split(' ').nth(2).unwrap().parse::<i32>().unwrap();
    let plus = line(&mut app, "button new-tab ");
    assert_eq!(x(&under), plus.split(' ').nth(2).unwrap().parse::<i32>().unwrap(), "{under} / {plus}");
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nnew-tab "));
    // Its key, ⌃⌘T, opens it in the middle of the window, and puts it away.
    app.ask("command 84");
    see(&mut app, "\nnew-tab list ");
    let middle = line(&mut app, "new-tab list ");
    assert_ne!(x(&middle), x(&under), "{under} / {middle}");
    app.ask("command 84");
    until(|| !app.scene().contains("\nnew-tab "));
}

#[test]
fn another_computer_tells_what_its_plans_have_left() {
    let pair = Pair::new();
    install_in(&pair.there, ".local/bin/claude", include_str!("../usage/claude.sh"));
    terminal_in(&pair.there, "Orbit", "Shell");
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    until(|| app.new_tab().first().is_some_and(|row| row == "Claude Code"));
    // Asked of its own program there, over the bridge.
    see(&mut app, "\nnew-tab-left 0 warning\n");
    assert!(line(&mut app, "pick 0 ").contains(" Claude Code | Week 24% left · resets "), "{}", app.scene());
    assert!(pair.there.0.join("claude.args").exists() && !pair.here.0.join("claude.args").exists());
}

#[test]
fn a_computer_of_before_profiles_starts_its_agents_as_it_always_did() {
    let pair = Pair::earlier("0.24");
    agent(&pair.there.0, "codex");
    terminal_in(&pair.there, "Orbit", "Shell");
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    until(|| app.new_tab().first().is_some_and(|row| row == "Codex"));
    // A row for each agent, with no options and nothing of its plan.
    let scene = app.scene();
    assert!(!scene.contains("\nnew-tab-more ") && !scene.contains("\nnew-tab-left "), "{scene}");
    send_key(&mut app, TAB, 0);
    assert!(!app.scene().contains("\nnew-tab options "));
    app.pick("Codex");
    let orbit = pair.there.0.join("Orbit").canonicalize().unwrap();
    until(|| started(&pair.there.0).lines().any(|line| line.starts_with("codex ") && line.ends_with(&format!(" in {}", orbit.display()))));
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

//! The agent picker: every account of every agent of a computer, with what
//! each has left, the models of the one highlighted and the efforts of its
//! model; as the composer of new work opens it, and as "+" and a chat's
//! model chip do. Stand-ins take the agents' places.
use super::*;
use crate::made_up::{agent, claude};

const TAB: u16 = 0x30;
const RETURN: u16 = 0x24;
const ESCAPE: u16 = 0x35;
const DELETE: u16 = 0x33;
const LEFT: u16 = 0x7b;
const RIGHT: u16 = 0x7c;
const DOWN: u16 = 0x7d;
const UP: u16 = 0x7e;

/// A window on this computer, which has Claude Code with a second profile,
/// Work, whose program tells what its plan has left and which adds an
/// argument of its own, and Codex.
fn window(host: &Client) -> App {
    claude(&host.0);
    agent(&host.0, "codex");
    install_in(host, "usage-claude", include_str!("../usage/claude.sh"));
    let work = format!("[claude@work]\nname = Work\nprogram = {}\narguments = --chrome\nmodel = claude-haiku-5-5\neffort = high\n", host.0.join("usage-claude").display());
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/profiles"), work).unwrap();
    terminal_in(host, "Orbit", "Shell");
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front) && app.scene().contains("\npane 1 "));
    app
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

/// What is chosen, as the picker says it: a profile, a model, an effort,
/// `-` for none, and the arguments.
#[track_caller]
fn chosen(app: &mut App, said: &str) {
    reads(app, "picker-chosen ", &format!("picker-chosen {said}"));
}

/// The values of a column, a star before the one that holds.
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

/// The rows of the agent column or of what is found, by their names, a
/// star before the highlighted one.
fn rows(app: &mut App) -> Vec<String> {
    app.picks().into_iter().map(|row| row.split(" | ").next().unwrap_or_default().to_owned()).collect()
}

/// Waits for the rows to be these.
#[track_caller]
fn rows_are(app: &mut App, wanted: &[&str]) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
    while rows(app) != wanted {
        assert!(std::time::Instant::now() < deadline, "rows {:?}, not {wanted:?}: {}", rows(app), app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Opens it as the composer of new work does, under a chip at 300, 200.
fn choose(app: &mut App, chosen: &str) {
    app.ask(&format!("choose-agent 300 200 120 28 {chosen}"));
    see(app, "\nagent-picker choose ");
}

#[test]
fn choosing_an_account_its_model_and_effort_and_this_starts_arguments_with_keys_and_presses() {
    let host = Client::new();
    let mut app = window(&host);
    choose(&mut app, "claude@work claude-haiku-5-5 high");
    // Each account in the computer's order, and the shell alone after a
    // rule; the one chosen highlighted, with what its plan has left.
    rows_are(&mut app, &["Claude Code", "*Claude Code · Work", "Codex", "Terminal only"]);
    reads(&mut app, "pick 1 ", " chosen Claude Code · Work | 24%");
    see(&mut app, "\npicker-left 1 warning\n");
    // Flush with the chip's left edge, 6 points under it, 640 wide: in
    // pixels, two to a point.
    let card: Vec<i32> = line(&mut app, "agent-picker choose ").split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
    assert_eq!(card[..3], [300, 240, 1280], "{card:?}");
    // Its model and effort columns, from what is chosen; this start's
    // arguments follow its own.
    until(|| column(&mut app, "model").first().map(String::as_str) == Some("Default"));
    assert!(column(&mut app, "model").contains(&"*Haiku 5.5".to_owned()), "{:?}", column(&mut app, "model"));
    assert!(column(&mut app, "effort").contains(&"*High".to_owned()), "{:?}", column(&mut app, "effort"));
    reads(&mut app, "picker-arguments field ", " |  | after --chrome");
    chosen(&mut app, "claude@work claude-haiku-5-5 high | ");
    // ↓ highlights the next account, which starts as it is set up; ↑ comes
    // back to Work as it is set up.
    send_key(&mut app, DOWN, 0);
    chosen(&mut app, "codex - - | ");
    send_key(&mut app, UP, 0);
    chosen(&mut app, "claude@work claude-haiku-5-5 high | ");
    // → moves to the models, where ↑ chooses the one above; ← goes back.
    send_key(&mut app, RIGHT, 0);
    see(&mut app, "\npicker-keys model\n");
    let models = column(&mut app, "model");
    let above = models[models.iter().position(|model| model == "*Haiku 5.5").expect("Haiku holds") - 1].clone();
    send_key(&mut app, UP, 0);
    until(|| column(&mut app, "model").contains(&format!("*{above}")));
    assert!(!line(&mut app, "picker-chosen ").contains(" claude-haiku-5-5 "), "{}", app.scene());
    send_key(&mut app, LEFT, 0);
    see(&mut app, "\npicker-keys agent\n");
    // Tab goes to the arguments, where what is typed is this start's; Esc
    // goes back to the list, and Tab and Tab there and back.
    send_key(&mut app, TAB, 0);
    see(&mut app, "\npicker-keys arguments\n");
    app.ask("commit --verbose");
    reads(&mut app, "picker-chosen ", " | --verbose");
    send_key(&mut app, ESCAPE, 0);
    see(&mut app, "\npicker-keys agent\n");
    send_key(&mut app, TAB, 0);
    send_key(&mut app, TAB, 0);
    see(&mut app, "\npicker-keys agent\n");
    // A press on a row chooses it and stays; on the shell, the other
    // columns are empty.
    app.pick("Terminal only");
    chosen(&mut app, "- - - | ");
    assert!(column(&mut app, "model").is_empty() && !app.scene().contains("\npicker-arguments "), "{}", app.scene());
    // What was typed for this start stays in its field for the account
    // chosen next.
    app.pick("Claude Code · Work");
    chosen(&mut app, "claude@work claude-haiku-5-5 high | --verbose");
    // A press on an effort chooses it, and stays.
    let low = app.scene().lines().find(|line| line.starts_with("picker-effort ") && line.ends_with(" Low")).unwrap_or_default().to_owned();
    let r: Vec<i32> = low.split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
    assert_eq!(r.len(), 4, "{}", app.scene());
    app.ask(&format!("click {} {}", r[0] + r[2] / 2, r[1] + r[3] / 2));
    chosen(&mut app, "claude@work claude-haiku-5-5 low | --verbose");
    see(&mut app, "\nagent-picker choose ");
    // Return closes it, Esc too, and a press outside it.
    send_key(&mut app, RETURN, 0);
    until(|| !app.scene().contains("\nagent-picker "));
    choose(&mut app, "codex - -");
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagent-picker "));
    choose(&mut app, "-");
    chosen(&mut app, "- - - | ");
    app.ask("click 20 780");
    until(|| !app.scene().contains("\nagent-picker "));
}

#[test]
fn typing_finds_accounts_and_models_by_letters_in_order_and_return_chooses_the_first() {
    let host = Client::new();
    let mut app = window(&host);
    choose(&mut app, "codex - -");
    rows_are(&mut app, &["Claude Code", "Claude Code · Work", "*Codex", "Terminal only"]);
    // Letters in order find an account by its agent and its name, as the
    // Sidebar's search does.
    app.ask("commit ccwo");
    rows_are(&mut app, &["*Claude Code · Work"]);
    for _ in 0.."ccwo".len() {
        send_key(&mut app, DELETE, 0);
    }
    until(|| rows(&mut app).len() == 4);
    // A model, with each account that has it, after the accounts that
    // match, as a Turkish keyboard may write it.
    app.ask("commit haıku");
    until(|| rows(&mut app).first().is_some_and(|row| row.starts_with("*Haiku 5.5 · Claude Code")));
    assert!(rows(&mut app).iter().all(|row| row.starts_with("Haiku 5.5 · ") || row.starts_with("*Haiku 5.5 · ")), "{:?}", rows(&mut app));
    send_key(&mut app, DOWN, 0);
    until(|| rows(&mut app).get(1).is_some_and(|row| row.starts_with('*')));
    // Return chooses it, and the columns show again, the field empty.
    send_key(&mut app, RETURN, 0);
    chosen(&mut app, "claude@work claude-haiku-5-5 high | ");
    rows_are(&mut app, &["Claude Code", "*Claude Code · Work", "Codex", "Terminal only"]);
    see(&mut app, "\npicker-keys model\n");
    reads(&mut app, "picker-find field ", " focused | ");
    // Nothing found says so; Esc empties the field before it closes.
    app.ask("commit zzz");
    see(&mut app, "\npicker-note ");
    send_key(&mut app, ESCAPE, 0);
    until(|| rows(&mut app).len() == 4);
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagent-picker "));
}

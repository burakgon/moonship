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
/// Work, signed in in a folder of its own, whose program tells what its
/// plan has left and which adds an argument of its own, and Codex.
fn window(host: &Client) -> App {
    set_up(host);
    start(host)
}

/// The computer of `window`: Claude Code with Work, Codex, a Terminal.
fn set_up(host: &Client) {
    claude(&host.0);
    agent(&host.0, "codex");
    install_in(host, "usage-claude", include_str!("../usage/claude.sh"));
    let work = format!("[claude@work]\nname = Work\nhome = ~/.claude-work\nprogram = {}\narguments = --chrome\nmodel = claude-haiku-5-5\neffort = high\n", host.0.join("usage-claude").display());
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::create_dir_all(host.0.join(".claude-work")).unwrap();
    std::fs::write(host.0.join("config/profiles"), work).unwrap();
    terminal_in(host, "Orbit", "Shell");
}

fn start(host: &Client) -> App {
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
    let deadline = patience();
    while !line(app, start).ends_with(end) {
        assert!(std::time::Instant::now() < deadline, "{start}… never ends with {end:?}: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// What is chosen, as the picker says it: a profile, a model, an effort,
/// `-` for none.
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
    let deadline = patience();
    while rows(app) != wanted {
        assert!(std::time::Instant::now() < deadline, "rows {:?}, not {wanted:?}: {}", rows(app), app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Opens it as the composer of new work does, under a composer 640 points
/// wide and 120 high at 150, 100.
fn choose(app: &mut App, chosen: &str) {
    app.ask(&format!("choose-agent 300 200 1280 240 {chosen}"));
    see(app, "\nagent-picker choose ");
}

#[test]
fn choosing_a_profile_its_model_and_effort_with_keys_and_presses() {
    let host = Client::new();
    let mut app = window(&host);
    choose(&mut app, "claude@work claude-haiku-5-5 high");
    // Each account in the computer's order, and the shell alone after a
    // rule; the one chosen highlighted, with what its plan has left.
    rows_are(&mut app, &["Claude Code", "*Claude Code · Work", "Codex", "Terminal Only"]);
    reads(&mut app, "pick 1 ", " chosen Claude Code · Work | 24% left");
    see(&mut app, "\npicker-left 1 warning\n");
    // Flush with the composer, 6 points under it and as wide: in pixels,
    // two to a point. It has no Agents…: Edit Profile… and New Profile…
    // are its doors there.
    let card: Vec<i32> = line(&mut app, "agent-picker choose ").split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
    assert_eq!(card[..3], [300, 452, 1280], "{card:?}");
    see(&mut app, "\npicker-meter ");
    assert!(!app.scene().contains("\nbutton picker-agents "), "{}", app.scene());
    // Its model and effort columns, from what is chosen; under them what
    // it starts with besides.
    until(|| column(&mut app, "model").first().map(String::as_str) == Some("Default"));
    assert!(column(&mut app, "model").contains(&"*Haiku 5.5".to_owned()), "{:?}", column(&mut app, "model"));
    assert!(column(&mut app, "effort").contains(&"*High".to_owned()), "{:?}", column(&mut app, "effort"));
    reads(&mut app, "picker-starts line ", " whole | --chrome |  | --chrome");
    chosen(&mut app, "claude@work claude-haiku-5-5 high");
    // ↓ highlights the next account, which starts as it is set up; ↑ comes
    // back to Work as it is set up.
    send_key(&mut app, DOWN, 0);
    chosen(&mut app, "codex - -");
    send_key(&mut app, UP, 0);
    chosen(&mut app, "claude@work claude-haiku-5-5 high");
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
    // Nothing is typed but what is looked for: Tab leaves the keys where
    // they are.
    send_key(&mut app, TAB, 0);
    see(&mut app, "\npicker-keys agent\n");
    assert!(line(&mut app, "picker-find field ").ends_with(" focused | "), "{}", app.scene());
    // A press on a row chooses it and stays; on the shell, the other
    // columns are empty, and so is the line under them.
    app.pick("Terminal Only");
    chosen(&mut app, "- - -");
    assert!(column(&mut app, "model").is_empty() && !app.scene().contains("\npicker-starts ") && !app.scene().contains("\nbutton picker-edit "), "{}", app.scene());
    app.pick("Claude Code · Work");
    chosen(&mut app, "claude@work claude-haiku-5-5 high");
    // A press on an effort chooses it, and stays.
    let low = app.scene().lines().find(|line| line.starts_with("picker-effort ") && line.ends_with(" Low")).unwrap_or_default().to_owned();
    let r: Vec<i32> = low.split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
    assert_eq!(r.len(), 4, "{}", app.scene());
    app.ask(&format!("click {} {}", r[0] + r[2] / 2, r[1] + r[3] / 2));
    chosen(&mut app, "claude@work claude-haiku-5-5 low");
    see(&mut app, "\nagent-picker choose ");
    // Return closes it, Esc too, and a press outside it.
    send_key(&mut app, RETURN, 0);
    until(|| !app.scene().contains("\nagent-picker "));
    choose(&mut app, "codex - -");
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagent-picker "));
    choose(&mut app, "-");
    chosen(&mut app, "- - -");
    app.ask("click 20 780");
    until(|| !app.scene().contains("\nagent-picker "));
}

/// Two more profiles: Long, whose arguments are longer than the line has
/// room for, with two variables; and Keys, with a variable alone.
const LONG: &str = "--add-dir '/a b' --add-dir /srv/shared/projects/orbit --append-system-prompt 'keep every answer short' --verbose";

fn long_and_keys(host: &Client) {
    let mut file = std::fs::read_to_string(host.0.join("config/profiles")).unwrap();
    file.push_str(&format!("\n[claude@long]\nname = Long\narguments = {LONG}\nenvironment = HTTPS_PROXY=http://proxy:8080 NOTE=x\n\n[codex@keys]\nname = Keys\nenvironment = OPENAI_BASE_URL=http://localhost:1234\n"));
    std::fs::write(host.0.join("config/profiles"), file).unwrap();
}

#[test]
fn under_its_model_and_effort_it_says_what_a_profile_starts_with_and_its_two_doors_open_agents_on_it() {
    let host = Client::new();
    // Written before the window lists its computer's profiles: an open
    // picker is told them anew only with the list, which nothing here asks.
    set_up(&host);
    long_and_keys(&host);
    let mut app = start(&host);
    choose(&mut app, "claude@work claude-haiku-5-5 high");
    until(|| rows(&mut app).iter().any(|row| row == "Codex · Keys"));
    // Work: its arguments in a word, whole; at the end of the line Edit
    // profile…, and the agent column ends in New Profile….
    reads(&mut app, "picker-starts line ", " whole | --chrome |  | --chrome");
    assert!(line(&mut app, "button picker-edit ").ends_with(" Edit Profile…"), "{}", app.scene());
    assert!(line(&mut app, "button picker-add ").ends_with(" New Profile…"), "{}", app.scene());
    // Long: its arguments cut where the line ends, quietly two variables
    // after them; the tip says all of it.
    app.pick("Claude Code · Long");
    reads(&mut app, "picker-starts line ", &format!(" | · 2 variables | {LONG} / Variables: HTTPS_PROXY, NOTE"));
    assert!(line(&mut app, "picker-starts line ").contains(&format!(" cut | {LONG} | ")), "{}", app.scene());
    let starts = rect_after_words(&line(&mut app, "picker-starts line "), 2);
    let edit = rect_after_words(&line(&mut app, "button picker-edit "), 2);
    assert!(inside(edit, starts) && edit[0] + edit[2] > starts[0] + starts[2] - 2 * 16, "{edit:?} at the end of {starts:?}");
    // Codex: no extra arguments; Keys: one variable and no arguments.
    app.pick("Codex");
    reads(&mut app, "picker-starts line ", " none |  | no extra arguments | ");
    app.pick("Codex · Keys");
    reads(&mut app, "picker-starts line ", " none |  | 1 variable | Variables: OPENAI_BASE_URL");
    // Over the words the pointer stays an arrow; over Edit Profile… it is
    // a hand. Nothing in the line takes a key.
    app.pick("Claude Code · Long");
    reads(&mut app, "picker-starts line ", " NOTE");
    let [x, y, _, h] = rect_after_words(&line(&mut app, "picker-starts line "), 2);
    app.ask(&format!("mouse move 0 {} {}", x + 2 * 40, y + h / 2));
    assert_eq!(app.ask("pointer").trim(), "ok arrow");
    let [x, y, w, h] = rect_after_words(&line(&mut app, "button picker-edit "), 2);
    app.ask(&format!("mouse move 0 {} {}", x + w / 2, y + h / 2));
    assert_eq!(app.ask("pointer").trim(), "ok link");
    // Edit Profile… opens the Agents page on Long, the caret at the end of
    // its Arguments, the picker gone.
    app.click("button picker-edit");
    see(&mut app, "\nagents page ");
    until(|| line(&mut app, "agents-account local.claude@long ").contains(" chosen | "));
    let field = line(&mut app, "agents-field arguments ");
    assert!(field.contains(" focused") && field.ends_with(&format!(" | {LONG}")), "{}", app.scene());
    assert!(!app.scene().contains("\nagent-picker "), "{}", app.scene());
    // Esc leaves the field, and then the page.
    until(|| {
        send_key(&mut app, ESCAPE, 0);
        !app.scene().contains("\nagents page ")
    });
    // New Profile… opens its form for the agent of the profile the picker
    // opened on: Codex.
    choose(&mut app, "codex@keys - -");
    app.click("button picker-add");
    see(&mut app, "\nagents page ");
    reads(&mut app, "button agents-new-agent local.codex ", " chosen | Codex");
}

/// Presses ↓ until the keys are where `keys` says, a dozen times at most.
#[track_caller]
fn down_to(app: &mut App, keys: &str) {
    for _ in 0..12 {
        if app.scene().contains(&format!("\npicker-keys {keys}\n")) {
            return;
        }
        send_key(app, DOWN, 0);
    }
    see(app, &format!("\npicker-keys {keys}\n"));
}

#[test]
fn the_arrows_reach_new_profile_and_edit_profile_past_the_last_row_and_return_goes_through_them() {
    let host = Client::new();
    let mut app = window(&host);
    // Under the composer: ↓ past Terminal only is New Profile…, which
    // chooses nothing; ↑ goes back to the row. On either, no profile is
    // lit: the right side is one pane with nothing in it, and no foot
    // under it.
    choose(&mut app, "codex - -");
    rows_are(&mut app, &["Claude Code", "Claude Code · Work", "*Codex", "Terminal Only"]);
    down_to(&mut app, "new-profile");
    chosen(&mut app, "- - -");
    let pane = line(&mut app, "picker-pane ");
    assert_eq!(pane.split(' ').count(), 5, "nothing said: {pane}");
    send_key(&mut app, UP, 0);
    see(&mut app, "\npicker-keys agent\n");
    chosen(&mut app, "- - -");
    rows_are(&mut app, &["Claude Code", "Claude Code · Work", "Codex", "*Terminal Only"]);
    let card: Vec<i32> = line(&mut app, "agent-picker choose ").split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
    let pane: Vec<i32> = line(&mut app, "picker-pane ").split(' ').skip(1).take(4).map(|n| n.parse().unwrap()).collect();
    assert_eq!(pane[1] + pane[3], card[1] + card[3], "{pane:?} {card:?}");
    assert!(column(&mut app, "model").is_empty() && !app.scene().contains("\npicker-starts ") && !app.scene().contains("\nbutton picker-edit "), "{}", app.scene());
    // Return on it opens the form of a new profile, for the agent of the
    // profile the picker opened on: Codex, though the keys came from
    // Terminal only.
    send_key(&mut app, DOWN, 0);
    see(&mut app, "\npicker-keys new-profile\n");
    send_key(&mut app, RETURN, 0);
    see(&mut app, "\nagents page ");
    see(&mut app, "\nagents-field add ");
    reads(&mut app, "button agents-new-agent local.codex ", " chosen | Codex");
    assert!(!app.scene().contains("\nagent-picker "), "{}", app.scene());
    until(|| {
        send_key(&mut app, ESCAPE, 0);
        !app.scene().contains("\nagents page ")
    });
    // ↓ past the last model is the tick that makes what is chosen the
    // account's own, then Edit Profile…, the model chosen held; ↑ goes back
    // to them, and Return on the last opens Work on the Agents page, the
    // caret in its Arguments.
    choose(&mut app, "claude@work claude-haiku-5-5 high");
    until(|| !column(&mut app, "model").is_empty());
    send_key(&mut app, RIGHT, 0);
    see(&mut app, "\npicker-keys model\n");
    down_to(&mut app, "edit-profile");
    let last = column(&mut app, "model").last().cloned().unwrap_or_default();
    assert!(last.starts_with('*'), "the last model holds: {:?}", column(&mut app, "model"));
    send_key(&mut app, UP, 0);
    see(&mut app, "\npicker-keys default\n");
    send_key(&mut app, UP, 0);
    see(&mut app, "\npicker-keys model\n");
    assert_eq!(column(&mut app, "model").last(), Some(&last));
    send_key(&mut app, DOWN, 0);
    see(&mut app, "\npicker-keys default\n");
    send_key(&mut app, DOWN, 0);
    see(&mut app, "\npicker-keys edit-profile\n");
    send_key(&mut app, RETURN, 0);
    see(&mut app, "\nagents page ");
    until(|| line(&mut app, "agents-account local.claude@work ").contains(" chosen | "));
    let field = line(&mut app, "agents-field arguments ");
    assert!(field.contains(" focused") && field.ends_with(" | --chrome"), "{}", app.scene());
    until(|| {
        send_key(&mut app, ESCAPE, 0);
        !app.scene().contains("\nagents page ")
    });
    // From the efforts too; ← leaves the door for the column it is in.
    choose(&mut app, "claude@work claude-haiku-5-5 high");
    until(|| !column(&mut app, "effort").is_empty());
    send_key(&mut app, RIGHT, 0);
    send_key(&mut app, RIGHT, 0);
    see(&mut app, "\npicker-keys effort\n");
    down_to(&mut app, "edit-profile");
    send_key(&mut app, LEFT, 0);
    see(&mut app, "\npicker-keys effort\n");
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagent-picker "));
    // Under "+": ↓ past the last profile is New Profile…, whose form is
    // for the agent of the profile "+" opened on, not of the row the keys
    // came from; ↓ once more Agents…, the list's last row, and ↑ back.
    app.new_tab();
    see(&mut app, "\nagent-picker open ");
    until(|| app.scene().contains("\nbutton picker-add "));
    assert!(app.picks().iter().any(|row| row.starts_with("*Claude Code | ")), "{:?}", app.picks());
    down_to(&mut app, "new-profile");
    assert!(app.picks().last().is_some_and(|row| row == "*Codex"), "{:?}", app.picks());
    send_key(&mut app, DOWN, 0);
    see(&mut app, "\npicker-keys agents\n");
    send_key(&mut app, DOWN, 0);
    see(&mut app, "\npicker-keys agents\n");
    send_key(&mut app, UP, 0);
    see(&mut app, "\npicker-keys new-profile\n");
    send_key(&mut app, RETURN, 0);
    see(&mut app, "\nagents page ");
    reads(&mut app, "button agents-new-agent local.claude ", " chosen | Claude Code");
    until(|| {
        send_key(&mut app, ESCAPE, 0);
        !app.scene().contains("\nagents page ")
    });
    // Return on Agents… opens the Agents page, the picker gone.
    app.new_tab();
    until(|| app.scene().contains("\nbutton picker-agents "));
    down_to(&mut app, "agents");
    send_key(&mut app, RETURN, 0);
    see(&mut app, "\nagents page ");
    assert!(!app.scene().contains("\nagent-picker "), "{}", app.scene());
    until(|| {
        send_key(&mut app, ESCAPE, 0);
        !app.scene().contains("\nagents page ")
    });
    // Wide, a row that is no profile makes it slim again: ↑ from Claude
    // Code to the Browser (its stand-in here), and ↓ past the last profile
    // to New Profile….
    assert!(app.ask("page on").starts_with("ok"));
    app.new_tab();
    until(|| app.scene().contains("\nbutton picker-add "));
    let wide = |app: &mut App| {
        let at = rows(app).iter().position(|row| row.trim_start_matches('*') == "Claude Code").unwrap();
        app.right_click(&format!("pick {at}"));
        see(app, "\nagent-picker open wide ");
    };
    wide(&mut app);
    until(|| rows(&mut app).iter().any(|name| name == "*Browser") || {
        send_key(&mut app, UP, 0);
        false
    });
    see(&mut app, "\nagent-picker open ");
    assert!(!app.scene().contains("\nagent-picker open wide ") && !app.scene().contains("\npicker-pane ") && column(&mut app, "model").is_empty(), "{}", app.scene());
    wide(&mut app);
    down_to(&mut app, "new-profile");
    assert!(!app.scene().contains("\nagent-picker open wide ") && !app.scene().contains("\npicker-model "), "{}", app.scene());
}

#[test]
fn where_the_model_chosen_offers_no_efforts_its_column_holds_the_one_default_sent_and_nothing_to_press() {
    let host = Client::new();
    let mut app = window(&host);
    choose(&mut app, "claude@work - -");
    until(|| !column(&mut app, "model").is_empty());
    // Default for the model: the effort is the model's own, said once.
    assert_eq!(column(&mut app, "model").first().map(String::as_str), Some("*Default"));
    assert_eq!(column(&mut app, "effort"), ["*Default"]);
    see(&mut app, "\npicker-effort 0 ");
    // The arrows do not reach it, and a press on it does nothing.
    send_key(&mut app, RIGHT, 0);
    send_key(&mut app, RIGHT, 0);
    see(&mut app, "\npicker-keys model\n");
    let [x, y, w, h] = rect_after_words(&line(&mut app, "picker-effort 0 "), 2);
    app.ask(&format!("mouse move 0 {} {}", x + w / 2, y + h / 2));
    assert_eq!(app.ask("pointer").trim(), "ok arrow");
    app.ask(&format!("click {} {}", x + w / 2, y + h / 2));
    see(&mut app, "\npicker-keys model\n");
    chosen(&mut app, "claude@work - -");
    // The next model offers its efforts again, to be pressed.
    send_key(&mut app, DOWN, 0);
    until(|| column(&mut app, "effort").len() > 1 && column(&mut app, "effort")[0] == "*Default");
    send_key(&mut app, RIGHT, 0);
    see(&mut app, "\npicker-keys effort\n");
}

#[test]
fn typing_finds_accounts_and_models_by_letters_in_order_and_return_chooses_the_first() {
    let host = Client::new();
    let mut app = window(&host);
    choose(&mut app, "codex - -");
    rows_are(&mut app, &["Claude Code", "Claude Code · Work", "*Codex", "Terminal Only"]);
    let card = |app: &mut App| -> Vec<i32> { line(app, "agent-picker choose ").split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect() };
    let whole = card(&mut app);
    // Letters in order find an account by its agent and its name, as the
    // Sidebar's search does; the card is as high as what it found, the
    // field, a row and the foot, its top where it was.
    app.ask("commit ccwo");
    rows_are(&mut app, &["*Claude Code · Work"]);
    assert_eq!(card(&mut app), [whole[0], whole[1], whole[2], 2 * (40 + 6 + 34 + 6 + 40)], "{whole:?}");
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
    chosen(&mut app, "claude@work claude-haiku-5-5 high");
    rows_are(&mut app, &["Claude Code", "*Claude Code · Work", "Codex", "Terminal Only"]);
    see(&mut app, "\npicker-keys model\n");
    reads(&mut app, "picker-find field ", " focused | ");
    // Nothing found says so, in a card as high as a row; Esc empties the
    // field before it closes. What is looked for is chosen by the pointer
    // held over it, and typed over.
    app.ask("commit alpha");
    reads(&mut app, "picker-find field ", " | alpha");
    until(|| !app.settling());
    app.drag_and_type("picker-find field", 24, "zzz");
    reads(&mut app, "picker-find field ", " | zzz");
    see(&mut app, "\npicker-note ");
    assert_eq!(card(&mut app), [whole[0], whole[1], whole[2], 2 * (40 + 6 + 34 + 6 + 40)], "{whole:?}");
    send_key(&mut app, ESCAPE, 0);
    until(|| rows(&mut app).len() == 4);
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagent-picker "));
}

/// Claude Code on this computer as its chat stand-in, and Work, whose
/// program is the chat stand-in for a chat and the plan's for what the
/// window asks of its plan; a Terminal in Orbit, a folder Claude Code
/// trusts.
fn work_chat(host: &Client) -> App {
    install_in(host, ".local/bin/claude", include_str!("../chat/claude.pl"));
    install_in(host, "usage-claude", include_str!("../usage/claude.sh"));
    let (usage, chat) = (host.0.join("usage-claude"), host.0.join(".local/bin/claude"));
    let wrapper = format!("#!/bin/sh\ncase \" $* \" in *' --no-session-persistence '*) exec '{}' \"$@\";; esac\nexec '{}' \"$@\"\n", usage.display(), chat.display());
    install_in(host, "work-claude", &wrapper);
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    // Work signs in in a folder of its own: its plan is not the agent's.
    std::fs::create_dir_all(host.0.join(".claude-work")).unwrap();
    std::fs::write(host.0.join("config/profiles"), format!("[claude@work]\nname = Work\nhome = ~/.claude-work\nprogram = {}\n", host.0.join("work-claude").display())).unwrap();
    terminal_in(host, "Orbit", "Shell");
    let orbit = host.0.join("Orbit").canonicalize().unwrap();
    let trusted = format!(r#"{{"projects":{{"{}":{{"hasTrustDialogAccepted":true}}}}}}"#, orbit.display());
    std::fs::write(host.0.join(".claude.json"), &trusted).unwrap();
    std::fs::write(host.0.join(".claude-work/.claude.json"), &trusted).unwrap();
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front) && app.scene().contains("\npane 1 "));
    app.ask("focus in");
    app
}

/// What the model chip of the chat in front says: its model, its effort,
/// who holds it and what that plan has left, as the chat and the window
/// know them.
fn model_chip(app: &mut App) -> String {
    line(app, "talk-dock model ").splitn(7, ' ').nth(6).unwrap_or_default().to_owned()
}

#[test]
fn a_chats_model_chip_names_its_account_and_opens_the_picker_on_the_chats_own_models_efforts_and_plan() {
    let host = Client::new();
    let mut app = work_chat(&host);
    // Work, opened from "+" as a chat.
    until(|| app.new_tab().iter().any(|row| row == "Claude Code · Work"));
    app.click("picker-open-as chat");
    until(|| line(&mut app, "picker-open-as chat ").ends_with(" chosen"));
    app.pick("Claude Code · Work");
    see(&mut app, "\ntalk-dock model ");
    let id = line(&mut app, "talk-composer ").split(' ').nth(1).unwrap_or_default().to_owned();
    until(|| host.ok(&["layout"]).lines().any(|line| line == format!("profile {id} claude@work")));
    // Its chip: the model, its effort, the account and what its plan has
    // left, in its tone.
    until(|| model_chip(&mut app).contains(" | Claude Code · Work | ") && !model_chip(&mut app).ends_with(" | -"));
    let chip = model_chip(&mut app);
    assert!(chip.ends_with("% warning") || chip.ends_with("% plain"), "{chip}");
    // Its picker: whose chat and its plan; the chat's own models and
    // efforts, the one it holds ticked; what each window has left.
    app.click("talk-dock model");
    see(&mut app, "\nagent-picker fixed ");
    reads(&mut app, "picker-held ", &format!("picker-held {id} Claude Code | Work | Max plan"));
    see(&mut app, "\npicker-meter Week ");
    see(&mut app, "\npicker-keys model\n");
    // What the agent says of a model follows its name.
    assert_eq!(column(&mut app, "model"), ["*Default (recommended) | Opus 5.5 · For complex work and everyday tasks", "Haiku 5.5 | Fastest for quick answers"]);
    assert!(column(&mut app, "effort").iter().any(|effort| effort == "Max"), "{:?}", column(&mut app, "effort"));
    // Which do not fit beside the names: each under its name, whole, in
    // one or two lines of their own; the efforts, which say nothing, one
    // line each. Every row inside the card.
    let high = |app: &mut App, start: &str| -> Vec<i32> { app.scene().lines().filter(|l| l.starts_with(start)).map(|l| l.split(' ').nth(5).unwrap().parse().unwrap()).collect() };
    assert!(high(&mut app, "picker-model ").iter().all(|h| [2 * (31 + 15), 2 * (31 + 30)].contains(h)), "{}", app.scene());
    assert!(high(&mut app, "picker-effort ").iter().all(|h| *h == 2 * 32), "{}", app.scene());
    let card: Vec<i32> = line(&mut app, "agent-picker fixed ").split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
    for row in app.scene().lines().filter(|l| l.starts_with("picker-model ") || l.starts_with("picker-effort ")) {
        let r: Vec<i32> = row.split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
        assert!(r[1] >= card[1] && r[1] + r[3] <= card[1] + card[3], "{row} out of {card:?}");
    }
    maybe_save_frame(&mut app, &host.0, "fixed");
    // ↓ only shows the next model: the chat keeps the one it has, and Esc
    // leaves it so.
    let (held, had) = (column(&mut app, "model"), chip.split(" | ").next().unwrap_or_default().to_owned());
    send_key(&mut app, DOWN, 0);
    app.still();
    assert_eq!(column(&mut app, "model"), held, "{}", app.scene());
    assert!(model_chip(&mut app).starts_with(&had), "{had}: {}", model_chip(&mut app));
    see(&mut app, "\npicker-lit model Haiku 5.5\n");
    maybe_save_frame(&mut app, &host.0, "fixed-shown");
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagent-picker "));
    app.still();
    assert!(model_chip(&mut app).starts_with(&had), "{had}: {}", model_chip(&mut app));
    // Return takes the one shown, and the picker goes.
    app.click("talk-dock model");
    see(&mut app, "\nagent-picker fixed ");
    assert_eq!(column(&mut app, "model"), held);
    send_key(&mut app, DOWN, 0);
    see(&mut app, "\npicker-lit model Haiku 5.5\n");
    send_key(&mut app, RETURN, 0);
    until(|| !app.scene().contains("\nagent-picker "));
    until(|| model_chip(&mut app).starts_with("Haiku 5.5 | "));
    // A press on a model is the first step: the chat takes it, and the
    // picker stays, with the efforts of that model as the chat tells them.
    app.click("talk-dock model");
    see(&mut app, "\nagent-picker fixed ");
    let most = |app: &mut App| column(app, "effort").iter().any(|effort| effort.trim_start_matches('*') == "Max");
    until(|| !most(&mut app));
    app.click("picker-model 0");
    until(|| most(&mut app));
    app.click("picker-model 1");
    until(|| model_chip(&mut app).starts_with("Haiku 5.5 | ") && !most(&mut app));
    see(&mut app, "\nagent-picker fixed ");
    // → goes to the efforts, ← back, and what was shown in the column left
    // is shown no more; a press on an effort is the last step: the chat
    // takes it, and the picker goes.
    send_key(&mut app, RIGHT, 0);
    see(&mut app, "\npicker-keys effort\n");
    send_key(&mut app, DOWN, 0);
    see(&mut app, "\npicker-lit effort ");
    send_key(&mut app, LEFT, 0);
    see(&mut app, "\npicker-keys model\n");
    assert!(!app.scene().contains("\npicker-lit "), "{}", app.scene());
    let high = column(&mut app, "effort").iter().position(|effort| effort.trim_start_matches('*') == "High").unwrap_or_else(|| panic!("{}", app.scene()));
    app.click(&format!("picker-effort {high}"));
    until(|| !app.scene().contains("\nagent-picker "));
    until(|| model_chip(&mut app).starts_with("Haiku 5.5 | High | "));
    // Esc and Return put it away and choose nothing.
    for key in [ESCAPE, RETURN] {
        app.click("talk-dock model");
        see(&mut app, "\nagent-picker fixed ");
        send_key(&mut app, key, 0);
        until(|| !app.scene().contains("\nagent-picker "));
    }
    assert!(model_chip(&mut app).starts_with("Haiku 5.5 | High | "), "{}", model_chip(&mut app));
}

/// How many pickers the window shows: one at most, whichever opened it.
fn pickers(app: &mut App) -> usize {
    app.scene().lines().filter(|line| line.starts_with("agent-picker ")).count()
}

#[test]
fn the_pages_chip_the_plus_and_a_chats_chip_open_the_one_picker_each_in_its_use() {
    let host = Client::new();
    let mut app = work_chat(&host);
    // The chip of the page new work is written on chooses: the accounts in
    // their column, nothing opened by a press.
    app.click("button new-workspace");
    see(&mut app, "new-workspace page ");
    app.click("chip agent");
    see(&mut app, "\nagent-picker choose ");
    until(|| rows(&mut app).iter().any(|row| row.trim_start_matches('*') == "Claude Code · Work"));
    assert_eq!(pickers(&mut app), 1, "{}", app.scene());
    send_key(&mut app, ESCAPE, 0);
    until(|| pickers(&mut app) == 0);
    // Esc again gives the workspace back.
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("new-workspace page "));
    // "+" in the workspace opens: a tab of what is pressed. The Terminal
    // in front has the keys until then, and its cursor is not the one that
    // has them while the picker stands.
    see(&mut app, "\npane-keys 1 ");
    until(|| app.new_tab().iter().any(|row| row == "Claude Code · Work"));
    see(&mut app, "\nagent-picker open ");
    assert_eq!(pickers(&mut app), 1, "{}", app.scene());
    assert!(!app.scene().contains("\npane-keys "), "{}", app.scene());
    app.click("picker-open-as chat");
    until(|| line(&mut app, "picker-open-as chat ").ends_with(" chosen"));
    app.pick("Claude Code · Work");
    until(|| pickers(&mut app) == 0);
    // The chip of the chat that came holds that chat's model and effort.
    until(|| model_chip(&mut app).contains(" | Claude Code · Work | "));
    let id = line(&mut app, "talk-composer ").split(' ').nth(1).unwrap_or_default().to_owned();
    see(&mut app, &format!("\ntalk-caret {id} "));
    talking::stands(&mut app);
    app.click("talk-dock model");
    see(&mut app, "\nagent-picker fixed ");
    assert_eq!(pickers(&mut app), 1, "{}", app.scene());
    reads(&mut app, "picker-held ", &format!("picker-held {id} Claude Code | Work | Max plan"));
    // One caret: while a picker stands, the chat's composer shows none,
    // under "+" too, from the frame after the picker came.
    until(|| !app.scene().contains("\ntalk-caret "));
    send_key(&mut app, ESCAPE, 0);
    until(|| pickers(&mut app) == 0);
    see(&mut app, &format!("\ntalk-caret {id} "));
    app.new_tab();
    until(|| !app.scene().contains("\ntalk-caret "));
    send_key(&mut app, ESCAPE, 0);
    until(|| pickers(&mut app) == 0);
    see(&mut app, &format!("\ntalk-caret {id} "));
}

#[test]
fn the_chips_picker_goes_for_good_when_another_tab_comes_in_front_or_its_chat_closes_with_nothing_pressed() {
    let host = Client::new();
    let mut app = work_chat(&host);
    until(|| app.new_tab().iter().any(|row| row == "Claude Code · Work"));
    app.click("picker-open-as chat");
    until(|| line(&mut app, "picker-open-as chat ").ends_with(" chosen"));
    app.pick("Claude Code · Work");
    until(|| model_chip(&mut app).contains(" | Claude Code · Work | "));
    let id = line(&mut app, "talk-composer ").split(' ').nth(1).unwrap_or_default().to_owned();
    // Another tab in front, from the command line: the picker goes, and
    // does not come back with the chat.
    talking::stands(&mut app);
    app.click("talk-dock model");
    see(&mut app, "\nagent-picker fixed ");
    host.ok(&["focus", "1"]);
    until(|| pickers(&mut app) == 0);
    host.ok(&["focus", &id]);
    see(&mut app, &format!("\ntalk-caret {id} "));
    assert_eq!(pickers(&mut app), 0, "{}", app.scene());
    // Its chat closed: it goes.
    app.click("talk-dock model");
    see(&mut app, "\nagent-picker fixed ");
    host.ok(&["close", &id]);
    until(|| pickers(&mut app) == 0 && !app.scene().contains("\ntalk-composer "));
}

/// The rectangle in a line of the scene after its first `words` words.
#[track_caller]
fn rect_after_words(line: &str, words: usize) -> [i32; 4] {
    let v: Vec<i32> = line.split(' ').skip(words).take(4).map(|n| n.parse().unwrap_or_else(|_| panic!("{line}"))).collect();
    [v[0], v[1], v[2], v[3]]
}

fn inside(r: [i32; 4], within: [i32; 4]) -> bool {
    r[0] >= within[0] && r[1] >= within[1] && r[0] + r[2] <= within[0] + within[2] && r[1] + r[3] <= within[1] + within[3]
}

/// What the picker tells of its middle, each part without where it is:
/// scrolled through from its top to its end a line of the wheel at a time
/// where it scrolls; and whether it did. All the while the card lies
/// inside the window of `size` pixels, every part it tells whole inside
/// the card, and each of its middle inside what scrolls.
#[track_caller]
fn told_through(app: &mut App, size: [i32; 2]) -> (std::collections::BTreeSet<String>, bool) {
    const MIDDLE: [&str; 7] = ["pick ", "picker-model ", "picker-effort ", "button picker-add ", "button picker-agents ", "picker-starts line ", "button picker-edit "];
    const FOOT: [&str; 3] = ["button picker-open ", "picker-open-as ", "picker-find field "];
    let mut told = std::collections::BTreeSet::new();
    let mut scrolled = false;
    loop {
        let scene = app.scene();
        let head = scene.lines().find(|l| l.starts_with("agent-picker ")).unwrap_or_else(|| panic!("no picker: {scene}"));
        let card = rect_after_words(head, if head.starts_with("agent-picker open wide ") { 3 } else { 2 });
        assert!(inside(card, [0, 0, size[0], size[1]]), "{card:?} out of {size:?}: {scene}");
        let scroll = scene.lines().find(|l| l.starts_with("picker-scroll ")).map(|l| (rect_after_words(l, 2), l.split(' ').nth(1).unwrap().to_owned(), l.split(' ').nth(7).unwrap().to_owned()));
        for line in scene.lines() {
            let middle = MIDDLE.iter().any(|start| line.starts_with(start));
            if !middle && !FOOT.iter().any(|start| line.starts_with(start)) {
                continue;
            }
            let r = rect_after_words(line, 2);
            assert!(inside(r, card), "{line} out of {card:?}: {scene}");
            if middle {
                if let Some((band, ..)) = &scroll {
                    assert!(inside(r, *band), "{line} out of {band:?}: {scene}");
                }
                let words: Vec<&str> = line.split(' ').collect();
                told.insert(format!("{} {}", words[..2].join(" "), words[6..].join(" ")));
            }
        }
        let Some((band, now, most)) = scroll else { return (told, scrolled) };
        if now == most {
            return (told, true);
        }
        scrolled = true;
        app.ask(&format!("wheel {} {} -1", band[0] + band[2] / 2, band[1] + band[3] / 2));
        // Until the wheel moved it: what a reading told can move the card
        // between the scene read and the wheel.
        until(|| app.scene().lines().find(|l| l.starts_with("picker-scroll ")).is_none_or(|l| l.split(' ').nth(1) != Some(now.as_str())));
    }
}

/// Opens each use of the picker on Work's chat: its chip, "+" widened on
/// Work, and the page of new work's chip.
fn open_use(app: &mut App, use_: &str) {
    match use_ {
        "fixed" => app.click("talk-dock model"),
        "open wide" => {
            until(|| app.new_tab().iter().any(|row| row == "Claude Code · Work"));
            let at = rows(app).iter().position(|row| row.trim_start_matches('*') == "Claude Code · Work").unwrap();
            app.right_click(&format!("pick {at}"));
        }
        _ => {
            app.click("button new-workspace");
            see(app, "new-workspace page ");
            app.click("chip agent");
        }
    }
    see(app, &format!("\nagent-picker {use_} "));
    // Once what the plans have left is told.
    until(|| line(app, "agent-picker ").is_empty() || !app.scene().contains(" asking\n"));
}

fn close_use(app: &mut App, use_: &str) {
    send_key(app, ESCAPE, 0);
    until(|| pickers(app) == 0);
    if use_ == "choose" {
        send_key(app, ESCAPE, 0);
        until(|| !app.scene().contains("new-workspace page "));
    }
}

/// The edges the picker says its list goes on past, each with its
/// rectangle.
fn more_edges(app: &mut App) -> Vec<(String, [i32; 4])> {
    let scene = app.scene();
    scene.lines().filter(|l| l.starts_with("picker-more ")).map(|l| (l.split(' ').nth(1).unwrap().to_owned(), rect_after_words(l, 2))).collect()
}

#[test]
fn a_list_too_long_for_the_picker_says_at_its_edge_that_it_goes_on() {
    let host = Client::new();
    let mut app = work_chat(&host);
    app.ask("resize 1280 340");
    open_use(&mut app, "choose");
    // At its top: a mark at the bottom of what scrolls, none at its top.
    let band = rect_after_words(&line(&mut app, "picker-scroll "), 2);
    let edges = more_edges(&mut app);
    assert!(edges.len() == 1 && edges[0].0 == "below", "{edges:?}");
    let below = edges[0].1;
    assert!(below[0] == band[0] && below[2] == band[2] && below[1] + below[3] == band[1] + band[3] && below[3] > 0, "{below:?} {band:?}");
    // A line of the wheel down: at both edges.
    app.ask(&format!("wheel {} {} -1", band[0] + band[2] / 2, band[1] + band[3] / 2));
    until(|| more_edges(&mut app).len() == 2);
    assert_eq!(more_edges(&mut app)[0], ("above".to_owned(), [band[0], band[1], band[2], below[3]]));
    // At its end: at its top alone.
    app.ask(&format!("wheel {} {} -50", band[0] + band[2] / 2, band[1] + band[3] / 2));
    until(|| more_edges(&mut app).iter().map(|(edge, _)| edge.as_str()).collect::<Vec<_>>() == ["above"]);
    close_use(&mut app, "choose");
    // With room for all of it, no mark.
    app.ask("resize 1280 800");
    open_use(&mut app, "choose");
    assert!(more_edges(&mut app).is_empty(), "{}", app.scene());
}

#[test]
fn in_a_window_700_wide_or_500_high_or_lower_the_picker_lies_inside_it_in_each_use_and_scrolls_to_all_it_holds() {
    let host = Client::new();
    let mut app = work_chat(&host);
    until(|| app.new_tab().iter().any(|row| row == "Claude Code · Work"));
    app.click("picker-open-as chat");
    until(|| line(&mut app, "picker-open-as chat ").ends_with(" chosen"));
    app.pick("Claude Code · Work");
    until(|| model_chip(&mut app).contains(" | Claude Code · Work | ") && !model_chip(&mut app).ends_with(" | -"));
    talking::stands(&mut app);
    // What each use holds where the window has room for all of it.
    let uses = ["fixed", "open wide", "choose"];
    let mut all = vec![];
    for use_ in uses {
        open_use(&mut app, use_);
        assert!(!app.scene().contains("\npicker-scroll "), "{}", app.scene());
        all.push(told_through(&mut app, [2560, 1600]).0);
        close_use(&mut app, use_);
    }
    // In a window too narrow or too low for it, all of it still, inside
    // the window, scrolled to where it does not fit: in one 340 points
    // high, in every use.
    for (wide, high) in [(700, 800), (1280, 500), (700, 500), (1280, 340)] {
        app.ask(&format!("resize {wide} {high}"));
        for (use_, all) in uses.iter().zip(&all) {
            open_use(&mut app, use_);
            let (told, scrolled) = told_through(&mut app, [2 * wide, 2 * high]);
            assert_eq!(&told, all, "{use_} in {wide}×{high}");
            assert!(scrolled || high > 340, "{use_} in {wide}×{high}");
            // Scrolled to its end, past the row highlighted, the arrows
            // bring the row they reach in sight.
            if *use_ == "choose" && scrolled {
                let band = rect_after_words(&line(&mut app, "picker-scroll "), 2);
                app.ask(&format!("wheel {} {} -50", band[0] + band[2] / 2, band[1] + band[3] / 2));
                until(|| {
                    let scroll = line(&mut app, "picker-scroll ");
                    scroll.split(' ').nth(1) == scroll.split(' ').nth(7) && app.scene().contains("\npicker-starts ")
                });
                if !rows(&mut app).iter().any(|row| row.starts_with('*')) {
                    send_key(&mut app, DOWN, 0);
                    send_key(&mut app, UP, 0);
                    see(&mut app, "\npicker-keys agent\n");
                    until(|| rows(&mut app).iter().any(|row| row.starts_with('*')));
                }
            }
            maybe_save_frame(&mut app, &host.0, &format!("small-{}-{wide}x{high}", use_.replace(' ', "-")));
            close_use(&mut app, use_);
        }
    }
}


//! The cards and menus that say what each field and choice does before it
//! is used: the settings' lines and the state of Moonship's skill, the
//! captions of the form of a computer and of a phone's network, the place
//! of new work, and the picker's list that goes on below.
use super::*;

/// The rectangle a line of the scene that starts with `prefix` names.
#[track_caller]
fn rect_of(scene: &str, prefix: &str) -> [i32; 4] {
    let line = scene.lines().find_map(|line| line.strip_prefix(prefix)).unwrap_or_else(|| panic!("no {prefix:?} in\n{scene}"));
    let mut numbers = line.split(' ').map(|n| n.parse().unwrap());
    std::array::from_fn(|_| numbers.next().unwrap())
}

/// What a line of the scene that starts with `prefix` says after its
/// rectangle.
fn says(scene: &str, prefix: &str) -> Option<String> {
    let line = scene.lines().find_map(|line| line.strip_prefix(prefix))?;
    Some(line.splitn(5, ' ').nth(4).unwrap_or_default().to_owned())
}

#[test]
fn a_setting_whose_title_cannot_say_it_all_says_it_under_it_by_the_choice() {
    let host = Client::new();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("settings");
    see(&mut app, "\nsetting-line new-terminals-run ");
    let scene = app.scene();
    assert_eq!(says(&scene, "setting-line new-terminals-run ").as_deref(), Some("A program with its arguments, such as /bin/zsh -l. Empty runs your login shell."));
    assert_eq!(says(&scene, "setting-line new-terminals-open-in ").as_deref(), Some("The folder of a Terminal that belongs to no workspace."));
    // The rows whose titles say it all stand bare.
    for bare in ["theme", "when-light", "when-dark", "font", "text-size"] {
        assert!(!scene.contains(&format!("\nsetting-line {bare} ")), "{scene}");
    }
    // The line is under its title, left of its control.
    let (line, field) = (rect_of(&scene, "setting-line new-terminals-run "), rect_of(&scene, "setting command "));
    assert!(line[0] + line[2] < field[0] && line[1] + line[3] / 2 > field[1] + field[3] / 2, "{scene}");
    // It changes with the choice.
    app.click("setting updates");
    app.choose("Never");
    until(|| says(&app.scene(), "setting-line updates ").as_deref() == Some("Moonship looks for a new version only when you choose Check for Updates."));
    app.settings_to_end();
    see(&mut app, "\nsetting agents-open-as ");
    app.click("setting agents-open-as");
    app.choose("Chat");
    until(|| says(&app.scene(), "setting-line agents-open-as ").is_some_and(|line| line.starts_with("A chat: the conversation as messages")));
    #[cfg(target_os = "macos")]
    {
        app.ask("command 1");
        app.ask("settings");
        see(&mut app, "\nsetting option ");
        app.click("setting option");
        app.choose("Works as Alt");
        until(|| says(&app.scene(), "setting-line option-key ").as_deref() == Some("Option is Alt on every layout."));
    }
}

#[test]
fn in_a_short_window_the_settings_scroll_and_the_row_with_the_keyboard_comes_into_sight() {
    let host = Client::new();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 560");
    app.ask("settings");
    see(&mut app, "\nsetting card ");
    let scene = app.scene();
    assert!(scene.lines().any(|line| line.starts_with("setting card ") && line.ends_with(" scrolls")), "{scene}");
    assert!(!scene.contains("\nsetting agents "), "{scene}");
    // Tab goes down to the last row, which comes into sight whole, its
    // line with it.
    for _ in 0..40 {
        if app.scene().lines().any(|line| line.starts_with("setting agents ") && line.contains(" focus ")) {
            break;
        }
        send_key(&mut app, 0x30, 0);
    }
    let scene = app.scene();
    let (card, button) = (rect_of(&scene, "setting card "), rect_of(&scene, "setting agents "));
    assert!(button[1] >= card[1] && button[1] + button[3] <= card[1] + card[3], "{scene}");
    assert!(scene.contains("\nsetting-line moonships-skill-and-hook "), "{scene}");
    // The wheel takes it back to its top.
    app.ask(&format!("wheel {} {} 60", card[0] + card[2] / 2, card[1] + card[3] / 2));
    see(&mut app, "\nsetting theme-auto ");
}

#[test]
fn the_row_of_moonships_skill_says_for_which_agents_it_is_set_up() {
    let host = Client::new();
    // Claude Code and Codex are on this computer: their folders are.
    for folder in [".claude", ".codex"] {
        std::fs::create_dir_all(host.0.join(folder)).unwrap();
    }
    let mut app = App::start(&host, &["app", "--control"]);
    let open = |app: &mut App| {
        app.ask("settings");
        app.settings_to_end();
        see(app, "\nsetting-skill ");
        app.scene()
    };
    let close = |app: &mut App| {
        app.ask("command 1");
        until(|| !app.scene().contains("\nsetting card "));
    };
    let scene = open(&mut app);
    assert_eq!(says(&scene, "setting-skill ").as_deref(), Some("Not set up"));
    assert!(scene.lines().any(|line| line.starts_with("setting agents ") && line.ends_with(" Set Up…")), "{scene}");
    assert_eq!(says(&scene, "setting-line moonships-skill-and-hook ").as_deref(), Some("Tells Claude Code and Codex how to use Moonship from a Terminal."));
    // The state stands left of the button, in the row's middle.
    let (state, button) = (rect_of(&scene, "setting-skill "), rect_of(&scene, "setting agents "));
    assert!(state[0] + state[2] <= button[0] && (state[1] + state[3] / 2 - (button[1] + button[3] / 2)).abs() <= 1, "{scene}");
    close(&mut app);
    host.ok(&["skill", "setup", "--agent", "claude"]);
    let scene = open(&mut app);
    assert_eq!(says(&scene, "setting-skill ").as_deref(), Some("Set up for Claude Code"));
    assert!(scene.lines().any(|line| line.starts_with("setting agents ") && line.ends_with(" Set Up…")), "{scene}");
    close(&mut app);
    host.ok(&["skill", "setup"]);
    let scene = open(&mut app);
    assert_eq!(says(&scene, "setting-skill ").as_deref(), Some("✓ Set up"));
    assert!(scene.lines().any(|line| line.starts_with("setting agents ") && line.ends_with(" Set Up Again…")), "{scene}");
    // The other row opens the Agents page, as Profiles… did.
    assert!(scene.lines().any(|line| line.starts_with("setting agent-profiles ") && line.ends_with(" Open Agents")), "{scene}");
    app.click("setting agent-profiles");
    see(&mut app, "\nagents page ");
}

#[test]
fn a_typed_setting_says_saved_a_moment_once_it_is_kept() {
    let host = Client::new();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("settings");
    see(&mut app, "\nsetting folder ");
    app.click("setting folder");
    see(&mut app, "\nfield folder ");
    app.ask("commit /usr/bin");
    // Nothing is said while it is typed in.
    assert!(!app.scene().contains("\nsetting-saved "));
    send_key(&mut app, 0x30, 0);
    see(&mut app, "\nsetting-saved folder ");
    let scene = app.scene();
    assert_eq!(says(&scene, "setting-saved folder ").as_deref(), Some("Saved"));
    assert_eq!(rect_of(&scene, "setting-saved folder "), rect_of(&scene, "setting folder "));
    assert!(std::fs::read_to_string(host.0.join("config/settings")).unwrap().contains("folder = /usr/bin"));
    // A moment later it is gone.
    until(|| !app.scene().contains("\nsetting-saved "));
    // What could not be kept says why, and no Saved.
    app.click("setting command");
    app.ask("commit /nowhere/at/all");
    send_key(&mut app, 0x24, 0);
    see(&mut app, "setting-says new-terminals-run ");
    assert!(!app.scene().contains("\nsetting-saved "));
}

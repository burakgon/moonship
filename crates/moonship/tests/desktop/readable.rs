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
    // Every part's rows come after it now, so the card's end is past it:
    // the wheel goes down a little at a time until its control is in sight
    // whole, as a person scrolls to it.
    let card = rect_of(&app.scene(), "setting card ");
    let in_sight = |scene: &str| {
        scene.contains("\nsetting agents-open-as ") && {
            let r = rect_of(scene, "setting agents-open-as ");
            r[1] >= card[1] && r[1] + r[3] <= card[1] + card[3]
        }
    };
    for _ in 0..40 {
        if in_sight(&app.scene()) {
            break;
        }
        app.ask(&format!("wheel {} {} -2", card[0] + card[2] / 2, card[1] + card[3] / 2));
    }
    assert!(in_sight(&app.scene()), "{}", app.scene());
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
        see(app, "\nsetting-skill state ");
        app.scene()
    };
    let close = |app: &mut App| {
        app.ask("command 1");
        until(|| !app.scene().contains("\nsetting card "));
    };
    let scene = open(&mut app);
    assert_eq!(says(&scene, "setting-skill state ").as_deref(), Some("Not set up"));
    assert!(scene.lines().any(|line| line.starts_with("setting agents ") && line.ends_with(" Set Up…")), "{scene}");
    assert_eq!(says(&scene, "setting-line moonships-skill-and-hook ").as_deref(), Some("Tells Claude Code and Codex how to use Moonship from a Terminal."));
    // The state stands left of the button, in the row's middle.
    let (state, button) = (rect_of(&scene, "setting-skill state "), rect_of(&scene, "setting agents "));
    assert!(state[0] + state[2] <= button[0] && (state[1] + state[3] / 2 - (button[1] + button[3] / 2)).abs() <= 1, "{scene}");
    close(&mut app);
    host.ok(&["skill", "setup", "--agent", "claude"]);
    let scene = open(&mut app);
    assert_eq!(says(&scene, "setting-skill state ").as_deref(), Some("Set up for Claude Code"));
    assert!(scene.lines().any(|line| line.starts_with("setting agents ") && line.ends_with(" Set Up…")), "{scene}");
    close(&mut app);
    host.ok(&["skill", "setup"]);
    let scene = open(&mut app);
    assert_eq!(says(&scene, "setting-skill state ").as_deref(), Some("✓ Set up"));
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

#[test]
fn the_fields_of_a_computer_keep_their_captions_while_they_are_typed_in_when_added_and_when_edited() {
    let host = Client::new();
    host.ok(&["bridge", "add", "build", "dev@build.example"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("computers");
    see(&mut app, "\ncomputers-add ");
    app.click("computers-add");
    see(&mut app, "\ncomputers-caption address ");
    let scene = app.scene();
    assert_eq!(says(&scene, "computers-caption address ").as_deref(), Some("SSH ADDRESS"));
    assert_eq!(says(&scene, "computers-caption name ").as_deref(), Some("NAME IN THE LIST"));
    assert_eq!(says(&scene, "computers-example address ").as_deref(), Some("dev@studio.local, or a name from ~/.ssh/config"));
    assert_eq!(says(&scene, "computers-hint plain ").as_deref(), Some("Moonship signs in with your own SSH; your keys stay where they are. If Moonship is not on that computer yet, it asks before it installs it there."));
    // Typed in, each caption stays over its field; the example goes.
    app.ask("commit dev@studio.local");
    see(&mut app, "text dev@studio.local");
    let scene = app.scene();
    for (caption, field) in [("computers-caption address ", "computers-field address "), ("computers-caption name ", "computers-field name ")] {
        let (over, under) = (rect_of(&scene, caption), rect_of(&scene, field));
        assert!(over[1] + over[3] <= under[1] && over[0] >= under[0], "{scene}");
    }
    assert!(!scene.contains("\ncomputers-example ") && scene.contains(" follows text studio"), "{scene}");
    // What it refuses is said as it was, under the captions and fields.
    app.ask("command 21");
    app.ask("paste ssh dev@studio.local");
    app.click("computers-main");
    see(&mut app, "\ncomputers-hint wrong ");
    let scene = app.scene();
    assert_eq!(says(&scene, "computers-hint wrong ").as_deref(), Some("Leave out “ssh”: dev@studio.local is enough."));
    assert!(scene.contains("\ncomputers-caption address ") && scene.contains("\ncomputers-caption name "), "{scene}");
    // Edit has them too, its name fixed.
    send_key(&mut app, 0x35, 0);
    see(&mut app, "\ncomputers-more build ");
    app.click("computers-more build");
    app.choose("Edit…");
    see(&mut app, " edit\n");
    let scene = app.scene();
    assert_eq!(says(&scene, "computers-caption address ").as_deref(), Some("SSH ADDRESS"));
    assert_eq!(says(&scene, "computers-caption name ").as_deref(), Some("NAME IN THE LIST"));
    assert!(scene.contains(" fixed text build"), "{scene}");
    assert_eq!(says(&scene, "computers-hint plain ").as_deref(), Some("Moonship signs in with your own SSH; your keys stay where they are."));
}

#[cfg(debug_assertions)]
#[test]
fn a_phones_card_says_over_which_network_the_phone_reaches_this_computer_and_what_that_takes() {
    let here = if cfg!(target_os = "linux") { "THIS COMPUTER" } else { "THIS MAC" };
    let near = if cfg!(target_os = "linux") { "this computer" } else { "this Mac" };
    for sample in ["example", "one"] {
        let host = Client::new();
        let mut app = App::launch(host.command(&["app", "--control"]).env("MOONSHIP_TEST_PHONE_CARD", sample));
        app.ask("computers");
        see(&mut app, "\ncomputers-phone ");
        app.click("computers-phone");
        see(&mut app, "\ncomputers-code ");
        let scene = app.scene();
        assert_eq!(says(&scene, "computers-way-caption network ").as_deref(), Some(format!("THE PHONE REACHES {here} OVER").as_str()));
        assert_eq!(says(&scene, "computers-way-line network ").as_deref(), Some(format!("Works while the phone is on the same network as {near}.").as_str()));
        let (caption, line) = (rect_of(&scene, "computers-way-caption network "), rect_of(&scene, "computers-way-line network "));
        if sample == "one" {
            // One way: its name in plain words, between the caption and the
            // line.
            assert!(!scene.contains("\ncomputers-network "), "{scene}");
            assert_eq!(says(&scene, "computers-way network ").as_deref(), Some("Local network"));
            let way = rect_of(&scene, "computers-way network ");
            assert!(caption[1] + caption[3] <= way[1] && way[1] + way[3] <= line[1], "{scene}");
            continue;
        }
        let choice = rect_of(&scene, "computers-network ");
        assert!(caption[1] + caption[3] <= choice[1] && choice[1] + choice[3] <= line[1], "{scene}");
        // The line follows the choice.
        app.click("computers-network");
        app.choose("Tailscale");
        until(|| says(&app.scene(), "computers-way-line network ").as_deref() == Some("Works from anywhere both are signed in to Tailscale."));
        app.click("computers-network");
        app.choose("Local network and Tailscale");
        until(|| says(&app.scene(), "computers-way-line network ").is_some_and(|line| line.ends_with(", and from anywhere both are signed in to Tailscale.")));
    }
}

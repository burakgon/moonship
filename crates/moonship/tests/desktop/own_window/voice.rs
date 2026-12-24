//! Talking where there is more than one window: who hears is said once, in
//! Settings, and is so in each of them.
use super::super::along::workspace;
use super::super::heard_by::{type_in, voice, who_hears};
use super::super::send_key::set;
use super::super::talking::{DONE, play, press};
use super::*;

/// What a window says as one begins to talk in it: that it listens, and in
/// which language where who hears asks for one, or why not. It is over then.
fn talks(app: &mut App) -> String {
    app.ask("command 390");
    let says = |app: &mut App| app.scene().lines().find_map(|line| line.strip_prefix("voice listening ").map(|_| line.to_owned()).or_else(|| line.strip_prefix("voice-note 0 0 0 0 ").map(str::to_owned)));
    until(|| says(app).is_some());
    let said = says(app).unwrap();
    press(app, 0x35, 0, ["\u{1b}"; 3]);
    match said.strip_prefix("voice listening ") {
        Some(rest) if rest.contains(" en-US ") => "listens in English".into(),
        Some(_) => "listens".into(),
        None => said,
    }
}

/// A key is kept, or forgotten, for every window: one that was open before
/// hears by it from then on, and says that there is none once it is gone.
#[test]
fn a_key_kept_or_forgotten_in_settings_is_so_in_every_window() {
    let host = Client::new();
    set(&host, "voice-hears = apple\n");
    play(&host, DONE);
    let mut app = voice(&host, true);
    let own = open(&mut app, &workspace(&host, "Orbit"));
    keys_to(&mut app, Some(own));
    within(&mut app, own, |app| {
        see(app, "\nvoice-mic mic ");
        assert_eq!(talks(app), "listens in English");
    });

    keys_to(&mut app, Some(1));
    who_hears(&mut app);
    app.choose("Groq");
    see(&mut app, "\nsetting voice-key-field.groq ");
    type_in(&mut app, "right");
    until(|| std::fs::read_to_string(host.0.join("config/settings")).unwrap() == "voice-hears = groq\n");
    keys_to(&mut app, Some(own));
    within(&mut app, own, |app| until(|| talks(app) == "listens"));

    keys_to(&mut app, Some(1));
    until(|| {
        app.ask("wheel 700 400 -3");
        app.scene().contains("\nsetting voice-key.groq ")
    });
    app.click("setting voice-key.groq");
    see(&mut app, "\nsetting voice-forget.groq ");
    app.click("setting voice-forget.groq");
    see(&mut app, "\nforget-key forget ");
    app.click("forget-key forget");
    keys_to(&mut app, Some(own));
    within(&mut app, own, |app| until(|| talks(app) == "Add your Groq key in Settings, Voice."));
}

/// Another computer that hears does so for every window, and for the main one
/// also while that very computer is in front there. Once it is away, each says
/// so.
#[test]
fn another_computer_hears_in_every_window_and_while_it_is_in_front() {
    let pair = Pair::new();
    let host = &pair.here;
    set(host, "voice-hears = computer studio\nvoice-models = @studio=groq whisper-1\n");
    terminal_in(host, "Orbit", "Here");
    terminal_in(&pair.there, "Comet", "There");
    let mut app = voice(host, true);
    app.ask("command 1");
    let own = [("local.Orbit", host), ("studio.Comet", &pair.there)].map(|(row, computer)| {
        keys_to(&mut app, Some(1));
        app.back_to(row);
        until(|| app.row(row).is_some_and(|row| row.front));
        until(|| talks(&mut app) == "listens");
        let own = open(&mut app, &workspace(computer, row.split_once('.').unwrap().1));
        keys_to(&mut app, Some(own));
        within(&mut app, own, |app| until(|| talks(app) == "listens"));
        own
    });
    pair.run(&["bridge", "disconnect", "studio"]);
    keys_to(&mut app, Some(own[0]));
    within(&mut app, own[0], |app| until(|| talks(app) == "studio is not connected. Connect it, or choose who hears your words."));
}

/// Settings say and offer what their own window found, whatever another one
/// draws meanwhile: that one has looked for no microphone.
#[test]
fn settings_offer_the_microphones_while_another_window_draws() {
    let host = Client::new();
    play(&host, DONE);
    let mut app = voice(&host, true);
    let own = open(&mut app, &workspace(&host, "Orbit"));
    keys_to(&mut app, Some(1));
    until(|| {
        let rows = app.menu_from("setting voice-microphone");
        app.answer("context-choose The system's own");
        rows.iter().any(|row| row.ends_with("Desk Microphone"))
    });
    let drawn = host.0.join("own.png");
    within(&mut app, own, |app| app.ask(&format!("frame {}", drawn.display())));
    let rows = app.menu_from("setting voice-microphone");
    assert!(rows.iter().any(|row| row.ends_with("Desk Microphone")), "{rows:?}");
}

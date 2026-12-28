//! Who hears the person's words: one row of Settings › Voice, whose menu says
//! what each of them wants first, and leads to it.
use super::send_key::set;
use super::talking::press;
use super::*;
use std::io::{BufRead, BufReader, Write};

/// Stands in for every service, on this computer: each lists a model that
/// hears to who brings the key `right`, and refuses any other.
fn services() -> String {
    let at = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", at.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in at.incoming().map_while(Result::ok) {
            let head = BufReader::new(&stream).lines().map_while(Result::ok).take_while(|line| !line.is_empty());
            let known = head.filter(|line| line.ends_with(" right")).count() > 0;
            let (status, body) = if known { ("200 OK", r#"{"data":[{"id":"whisper-1"}]}"#) } else { ("401 Unauthorized", "{}") };
            let mut out = &stream;
            let _ = write!(out, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    });
    address
}

/// Settings › Voice on a computer with a microphone, a program for models and
/// no model yet; with a recognizer of its own where `recognizes`, as a Mac.
pub(super) fn voice(host: &Client, recognizes: bool) -> App {
    let script = host.0.join("voice.txt");
    let recognition = if recognizes { "recognition allowed\nlanguage en-US English (United States)\n" } else { "recognition none\n" };
    std::fs::write(&script, format!("microphone allowed\n{recognition}microphones Desk Microphone\nkeyboard en\npreferred en-US\nregion US\n")).unwrap();
    let mut command = host.command(&["app", "--control"]);
    command.env("PATH", format!("{}:/usr/bin:/bin", host.0.display()));
    command.env("MOONSHIP_VOICE_SCRIPT", script).env("MOONSHIP_HEARING_AT", services());
    command.env("MOONSHIP_HEAR", "/bin/sh").env("MOONSHIP_MODELS", host.0.join("models"));
    let mut app = App::launch(&mut command);
    app.ask("resize 1280 800");
    // Its section is there once the window knows that this computer can hear.
    until(|| app.answer("settings voice").starts_with("ok"));
    see(&mut app, "\nsetting voice-heard-by ");
    app
}

/// What the lines of the scene that start with `kind` say after their name
/// or place and their rectangle.
fn said(app: &mut App, kind: &str) -> Vec<String> {
    app.scene().lines().filter_map(|line| line.strip_prefix(kind)).map(|rest| rest.splitn(6, ' ').nth(5).unwrap_or_default().to_owned()).collect()
}

/// Opens the menu of who hears once it knows them all: what this computer
/// has to hear with, and which services have a key, are read beside the
/// window.
pub(super) fn who_hears(app: &mut App) {
    until(|| {
        // The menu may go by itself as more is known, and Escape then puts
        // the settings away.
        if !app.scene().contains("\nsetting voice-heard-by ") {
            app.ask("settings voice");
            return false;
        }
        app.menu_from("setting voice-heard-by");
        let rows = said(app, "menu-row ");
        let whole = rows.iter().any(|row| row.starts_with("Whisper")) && rows.iter().any(|row| row.ends_with("Add Key…"));
        if !whole {
            press(app, 0x35, 0, ["\u{1b}"; 3]);
        }
        whole
    });
}

/// The rows of the page in sight, from its top.
fn rows(app: &mut App) -> Vec<String> {
    app.scene().lines().filter_map(|line| line.strip_prefix("setting-row ")).filter_map(|rest| rest.split(' ').next()).map(str::to_owned).collect()
}

pub(super) fn type_in(app: &mut App, words: &str) {
    app.ask(&format!("commit {words}"));
    press(app, 0x24, 0, ["\r"; 3]);
}

/// The page back at its top, where who hears stands.
fn to_the_top(app: &mut App) {
    until(|| {
        app.ask("wheel 700 400 40");
        app.scene().contains("\nsetting-row heard-by ")
    });
}

/// A service without a key is chosen by giving it one: its field opens under
/// Advanced and has the keyboard. That the key was refused is said where one
/// looks who hears, and no longer once another is right.
#[test]
fn a_service_is_chosen_to_hear_by_its_key_and_the_row_says_that_it_was_refused() {
    let host = Client::new();
    set(&host, "voice-hears = apple\n");
    let mut app = voice(&host, true);
    assert_eq!(rows(&mut app), ["talk-instead-of-typing", "heard-by", "talk-key", "language", "translate-to-english", "microphone", "advanced"]);
    assert_eq!(said(&mut app, "setting voice-heard-by"), ["Apple Speech"]);
    who_hears(&mut app);
    let key = ["OpenRouter", "OpenAI", "Groq", "Mistral", "ElevenLabs", "Grok"].map(|name| format!("{name} | Add Key…"));
    let want = [&["ticked Apple Speech".into(), "Whisper | Choose a Model…".into()], &key[..], &["Your own server | Address…".into()]].concat();
    assert_eq!(said(&mut app, "menu-row "), want);
    let here = if cfg!(target_os = "linux") { "On This Computer" } else { "On This Mac" };
    assert_eq!(said(&mut app, "menu-caption "), [here, "With Your Key"]);
    app.choose("Groq");
    see(&mut app, "\nsetting voice-key-field.groq ");
    assert!(rows(&mut app).contains(&"groq".to_owned()), "{}", app.scene());
    // Nothing is chosen before it has a key.
    let file = || std::fs::read_to_string(host.0.join("config/settings")).unwrap();
    assert_eq!(file(), "voice-hears = apple\n");
    type_in(&mut app, "wrong");
    until(|| file() == "voice-hears = groq\n");
    to_the_top(&mut app);
    until(|| said(&mut app, "setting-line heard-by") == ["Groq: the key was refused."]);
    assert_eq!(said(&mut app, "setting voice-heard-by"), ["Groq"]);
    // In its own row the key is given again.
    until(|| {
        app.ask("wheel 700 400 -3");
        app.scene().contains("\nsetting voice-key.groq ")
    });
    app.click("setting voice-key.groq");
    see(&mut app, "\nsetting voice-key-field.groq ");
    type_in(&mut app, "right");
    until(|| said(&mut app, "setting-line groq").iter().any(|line| line.contains("Connected: 1 model that hears.")));
    to_the_top(&mut app);
    assert!(said(&mut app, "setting-line heard-by").is_empty() && !app.scene().contains("\nsetting voice-wants "), "{}", app.scene());
}

/// With nobody chosen the row asks for one. A model chosen there hears once
/// it is downloaded, which the row offers; an address given for one's own
/// server makes that hear.
#[test]
fn nobody_hears_at_first_and_a_model_or_an_address_is_asked_for_from_the_menu() {
    let host = Client::new();
    set(&host, "voice-hears =\n");
    let mut app = voice(&host, false);
    assert_eq!(said(&mut app, "setting voice-heard-by"), ["Choose…"]);
    assert_eq!(said(&mut app, "setting-line heard-by"), ["Choose who hears your words."]);
    who_hears(&mut app);
    assert_eq!(said(&mut app, "menu-row ")[0], "Whisper | Choose a Model…");
    app.choose("Whisper");
    until(|| said(&mut app, "menu-row ").iter().any(|row| row == "Small · 487 MB"));
    app.choose("Small · 487 MB");
    until(|| said(&mut app, "setting-line heard-by") == ["Not downloaded yet: 487 MB."]);
    assert_eq!((said(&mut app, "setting voice-heard-by"), said(&mut app, "setting voice-wants")), (vec!["Whisper".to_owned()], vec!["Download".to_owned()]));
    let file = || std::fs::read_to_string(host.0.join("config/settings")).unwrap();
    assert!(file().contains("voice-hears = model\n") && file().contains("voice-models = model=small\n"), "{}", file());
    app.menu_from("setting voice-heard-by");
    app.choose("Your own server");
    see(&mut app, "\nsetting voice-server ");
    type_in(&mut app, "http://127.0.0.1:8000/v1");
    until(|| file().contains("voice-hears = server\n") && file().contains("voice-server = http://127.0.0.1:8000/v1\n"));
    to_the_top(&mut app);
    assert_eq!(said(&mut app, "setting voice-heard-by"), ["Your own server"]);
}

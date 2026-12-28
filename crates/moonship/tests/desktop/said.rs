//! Talking instead of typing, from what is said to what stands: as a person
//! and their project write it, and wherever they write.
use super::send_key::set;
use super::shipping::git_in;
use super::talking::{COMMAND, CONTROL, DONE, composer, play, press};
use super::*;

/// The key that says "this one" with Return.
const HELD: usize = if cfg!(target_os = "linux") { CONTROL } else { COMMAND };

/// The window of `host` with a stand-in for its microphone, which hears what
/// `script` says each time one talks.
fn hearing(host: &Client, script: &str) -> App {
    std::fs::write(host.0.join("voice.txt"), format!("microphone allowed\nrecognition allowed\nkeyboard en\npreferred en-US tr-TR\nregion US\nlanguage en-US English (United States)\nlanguage tr-TR Turkish (Türkiye)\n{script}")).unwrap();
    let path = format!("{}:/usr/bin:/bin", host.0.display());
    let mut app = App::launch(host.command(&["app", "--control"]).env("PATH", path).env("MOONSHIP_VOICE_SCRIPT", host.0.join("voice.txt")));
    app.ask("resize 1280 800");
    app.ask("focus in");
    app
}

/// Talks until `heard` is shown among the words being said, and stops.
#[track_caller]
fn say(app: &mut App, heard: &str) {
    app.ask("command 390");
    until(|| app.scene().lines().any(|line| line.starts_with("voice listening ") && line.contains(heard)));
    app.ask("command 390");
    see(app, "\nvoice idle ");
}

/// A name is written as its person writes it, however it was misheard, and in
/// capitals of Turkish or not; what a project calls something goes before.
#[test]
fn what_is_misheard_stands_as_the_person_and_their_project_write_it() {
    let host = Client::new();
    set(&host, "voice-hears = apple\nvoice-language = tr-TR\nvoice-words = Moonship = mun şip, moon ship\nvoice-words = Hava Raporu = hava durumu\n");
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    git_in(&folder, &host.0, &["init", "-q", "-b", "main"]);
    play(&host, DONE);
    let mut app = hearing(&host, "0 level 0.2 0.3\n0 partial MUN ŞİP için hava durumu ILIK\n");
    see(&mut app, "\nvoice-mic mic ");
    say(&mut app, "Moonship için Hava Raporu ILIK");
    assert_eq!(composer(&mut app).trim(), "Moonship için Hava Raporu ILIK", "{}", app.scene());
    app.ask("select-all");
    send_key(&mut app, 0x33, 0);
    // The project says it otherwise: as it is written there, from now on.
    let folder = folder.canonicalize().unwrap();
    host.ok(&["projects", "settings", folder.to_str().unwrap(), "words", "hava-durumu = hava durumu\nılık = ılık"]);
    until(|| {
        app.ask("select-all");
        send_key(&mut app, 0x33, 0);
        say(&mut app, "Moonship için ");
        composer(&mut app).trim() == "Moonship için hava-durumu ılık"
    });
}

/// One's own words are typed a line each, in Settings and for a project, and
/// kept as they were written.
#[test]
fn words_are_typed_a_line_each_and_kept_by_the_person_and_by_their_project() {
    let host = Client::new();
    set(&host, "# mine\nvoice-hears = apple\nvoice-words = GitHub, Claude Code\n");
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    git_in(&folder, &host.0, &["init", "-q", "-b", "main"]);
    host.ok(&["projects", "add", folder.to_str().unwrap()]);
    let mut app = hearing(&host, "");
    until(|| app.answer("settings voice").starts_with("ok"));
    see(&mut app, "\nsetting voice-advanced ");
    app.click("setting voice-advanced");
    until(|| {
        app.ask("wheel 700 400 -40");
        app.scene().contains("\nsetting voice-words ")
    });
    let file = || std::fs::read_to_string(host.0.join("config/settings")).unwrap();
    let lone = rect_of(&app.scene(), "setting voice-words ");
    app.click("setting voice-words");
    see(&mut app, "\nfield voice-words ");
    // Its Return is the next line, and what stands is not selected.
    send_key(&mut app, 0x7d, 0);
    press(&mut app, 0x24, 0, ["\r"; 3]);
    app.ask("commit Moonship = mun şip, moon ship");
    until(|| app.scene().lines().any(|line| line.starts_with("field voice-words ") && line.ends_with("GitHub, Claude Code⏎Moonship = mun şip, moon ship")));
    assert_eq!(file(), "# mine\nvoice-hears = apple\nvoice-words = GitHub, Claude Code\n", "nothing is kept while one types");
    press(&mut app, 0x24, HELD, ["\r"; 3]);
    until(|| file() == "# mine\nvoice-hears = apple\nvoice-words = GitHub, Claude Code\nvoice-words = Moonship = mun şip, moon ship\n");
    see(&mut app, "\nsetting-saved voice-words ");
    // Of three lines at least, it grows by the ones that are more.
    assert_eq!(rect_of(&app.scene(), "setting voice-words ")[3], lone[3]);
    app.click("setting voice-words");
    see(&mut app, "\nfield voice-words ");
    for word in ["Işık", "Codex"] {
        send_key(&mut app, 0x7d, 0);
        press(&mut app, 0x24, 0, ["\r"; 3]);
        app.ask(&format!("commit {word}"));
    }
    until(|| rect_of(&app.scene(), "setting voice-words ")[3] > lone[3]);
    // Left by Esc it says what it said.
    send_key(&mut app, 0x35, 0);
    until(|| rect_of(&app.scene(), "setting voice-words ")[3] == lone[3]);
    assert!(!file().contains("Codex"), "{}", file());
    // A line that says nothing is not kept, and why is said under it.
    app.click("setting voice-words");
    app.ask("select-all");
    app.ask("commit = mun şip");
    press(&mut app, 0x24, HELD, ["\r"; 3]);
    until(|| app.scene().lines().any(|line| line.starts_with("setting-says words ") && line.contains("begins with a word")));
    send_key(&mut app, 0x35, 0);

    // The project's, on its page.
    app.ask("settings projects");
    see(&mut app, "\nprojects-row Orbit ");
    app.click("projects-row Orbit");
    see(&mut app, "\nprojects-part name-and-mark ");
    app.click("projects-part name-and-mark");
    see(&mut app, "\nprojects-field words ");
    app.click("projects-field words");
    app.ask("commit hava-durumu = hava durumu");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    app.ask("commit Işık = ışık");
    app.click("projects-field mark");
    let folder = folder.canonicalize().unwrap();
    until(|| host.ok(&["projects", "settings", folder.to_str().unwrap()]).contains(r#""words":["hava-durumu = hava durumu","Işık = ışık"]"#));
    until(|| app.scene().lines().any(|line| line.starts_with("projects-field words ") && line.contains("| hava-durumu = hava durumu⏎Işık = ışık |")));
}

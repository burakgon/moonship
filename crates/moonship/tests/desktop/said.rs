//! Talking instead of typing, from what is said to what stands: as a person
//! and their project write it, and wherever they write.
use super::send_key::set;
use super::shipping::git_in;
use super::talking::{COMMAND, CONTROL, DONE, composer, play, press};
use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::{Arc, Mutex};

/// The key that says "this one" with Return.
const HELD: usize = if cfg!(target_os = "linux") { CONTROL } else { COMMAND };

/// What a stand-in for the services was asked: a path, and what was sent.
type Asked = Arc<Mutex<Vec<(String, String)>>>;

/// A stand-in for every service on this computer, `openai` at `/openai`: it
/// answers what `answer` says of a path and what was sent there.
fn services(answer: impl Fn(&str, &str) -> (&'static str, String) + Send + 'static) -> (String, Asked) {
    let at = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", at.local_addr().unwrap());
    let asked = Asked::default();
    let keeps = asked.clone();
    std::thread::spawn(move || {
        for stream in at.incoming().map_while(Result::ok) {
            let mut read = BufReader::new(&stream);
            let head: Vec<String> = read.by_ref().lines().map_while(Result::ok).take_while(|line| !line.is_empty()).collect();
            let length = head.iter().filter_map(|line| line.split_once(": ")).find(|(name, _)| name.eq_ignore_ascii_case("content-length")).and_then(|(_, length)| length.parse().ok()).unwrap_or(0);
            let mut sent = vec![0; length];
            let _ = read.read_exact(&mut sent);
            let path = head.first().and_then(|line| line.split(' ').nth(1)).unwrap_or_default().to_owned();
            let sent = String::from_utf8_lossy(&sent).into_owned();
            let (status, body) = answer(&path, &sent);
            keeps.lock().unwrap().push((path, sent));
            let _ = write!(&stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    });
    (address, asked)
}

/// Writes what the stand-in for the microphone hears each time one talks.
fn hears(host: &Client, script: &str) {
    std::fs::write(host.0.join("voice.txt"), format!("microphone allowed\nrecognition allowed\nkeyboard en\npreferred en-US tr-TR\nregion US\nlanguage en-US English (United States)\nlanguage tr-TR Turkish (Türkiye)\n{script}")).unwrap();
}

/// The window of `host` with a stand-in for its microphone, which hears what
/// `script` says; `services` are at an address of this computer.
fn hearing_at(host: &Client, script: &str, services: &str) -> App {
    hears(host, script);
    let path = format!("{}:/usr/bin:/bin", host.0.display());
    let mut command = host.command(&["app", "--control"]);
    command.env("PATH", path).env("MOONSHIP_VOICE_SCRIPT", host.0.join("voice.txt"));
    if !services.is_empty() {
        command.env("MOONSHIP_HEARING_AT", services);
    }
    let mut app = App::launch(&mut command);
    app.ask("resize 1280 800");
    app.ask("focus in");
    app
}

/// The same with no service there.
fn hearing(host: &Client, script: &str) -> App {
    hearing_at(host, script, "")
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

/// What is said in Turkish stands in English: by the model that tidies it
/// where who hears writes the language it hears, and by who hears where that
/// can. As it was heard it is put back by a press, and stands where English
/// could not be made of it.
#[test]
fn what_is_said_in_turkish_stands_in_english() {
    let host = Client::new();
    let (at, asked) = services(|path, sent| match path {
        "/openai/chat/completions" if sent.contains("Hava") => ("500 Internal Server Error", "{}".into()),
        "/openai/chat/completions" => ("200 OK", r#"{"choices":[{"message":{"content":"Fix this bug."}}]}"#.into()),
        "/openai/audio/translations" => ("200 OK", r#"{"text":"And that one."}"#.into()),
        _ => ("404 Not Found", "{}".into()),
    });
    let settings = "voice-hears = apple\nvoice-language = tr-TR\n";
    set(&host, settings);
    std::fs::write(host.0.join("config/voice-keys"), "openai = right\n").unwrap();
    std::fs::create_dir_all(host.0.join("Orbit")).unwrap();
    play(&host, DONE);
    let mut app = hearing_at(&host, "0 level 0.2 0.3\n0 partial Şu hatayı düzelt\n", &at);
    let file = || std::fs::read_to_string(host.0.join("config/settings")).unwrap();

    // Shut, with why, where nobody can; there once a model tidies the words.
    until(|| app.answer("settings voice").starts_with("ok"));
    until(|| app.scene().contains("\nsetting-line translate-to-english ") && app.scene().contains("Apple Speech writes the language it hears."));
    app.click("setting voice-english");
    assert_eq!(file(), settings, "it is shut");
    let settings = format!("{settings}voice-tidy = openai gpt-6-luna\n");
    set(&host, &settings);
    until(|| {
        app.ask("settings voice");
        !app.scene().contains("\nsetting-line translate-to-english ")
    });
    until(|| {
        app.click("setting voice-english");
        comes(|| file().contains("voice-english = on\n"))
    });
    send_key(&mut app, 0x35, 0);
    see(&mut app, "\nvoice-mic mic ");

    say(&mut app, "Şu hatayı düzelt");
    assert_eq!(composer(&mut app).trim(), "Fix this bug.", "{}", app.scene());
    see(&mut app, "\nvoice-note 0 0 0 0 Put into English by OpenAI.");
    let (_, sent) = asked.lock().unwrap().last().cloned().unwrap();
    assert!(sent.contains("Write it in English") && sent.contains("Şu hatayı düzelt"), "{sent}");
    app.click("voice-act act");
    until(|| composer(&mut app).trim() == "Şu hatayı düzelt");

    // No English to be had: the words are here all the same.
    app.ask("select-all");
    send_key(&mut app, 0x33, 0);
    hears(&host, "0 level 0.2 0.3\n0 partial Hava güzel\n");
    say(&mut app, "Hava güzel");
    assert_eq!(composer(&mut app).trim(), "Hava güzel", "{}", app.scene());
    see(&mut app, "\nvoice-note 0 0 0 0 Could not put the words into English (");

    // Who hears writes it in English itself, and guesses what is spoken.
    set(&host, "voice-hears = openai\nvoice-models = openai=whisper-1\nvoice-language = tr\nvoice-english = on\n");
    let until_heard = |app: &mut App| {
        // Until the window has read who hears, another does.
        app.ask("select-all");
        send_key(app, 0x33, 0);
        app.ask("command 390");
        until(|| app.scene().lines().any(|line| line.starts_with("voice listening ")));
        std::thread::sleep(std::time::Duration::from_millis(900));
        app.ask("command 390");
        see(app, "\nvoice idle ");
        composer(app).trim() == "And that one."
    };
    until(|| until_heard(&mut app));
    let (path, sent) = asked.lock().unwrap().last().cloned().unwrap();
    assert!(path == "/openai/audio/translations" && sent.contains("whisper-1") && !sent.contains("name=\"language\""), "{path} {sent}");
}

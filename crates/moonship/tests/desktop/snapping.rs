//! A picture of the window in front, whichever app it is of, into one's
//! message: where it goes and what stands there already, that nothing is sent
//! by it, and what is said where there is none. What gives the picture is a
//! stand-in: no window takes one of the screen a test runs on.
use super::closing::toasts;
use super::dropping::taken;
use super::handing::{agent, takes};
use super::own_window::{main_window, within};
use super::starting::{new_card, words};
use super::talking::{composer, play, play_in, png, press, DONE};
use super::*;
use std::path::PathBuf;

const ADD_WINDOW: &str = "command 410";

/// What stands for the system: the window in front, and its picture.
struct Front(PathBuf);

impl Front {
    fn new(host: &Client, window: &str) -> Self {
        let front = Self(host.0.join("front"));
        std::fs::create_dir_all(&front.0).unwrap();
        front.has("window.png", &png(64, 48));
        front.has("window", window.as_bytes());
        front
    }

    fn has(&self, name: &str, what: &[u8]) {
        std::fs::write(self.0.join(name), what).unwrap();
    }

    /// How often one was taken, and whether with the words of its window.
    fn asked(&self) -> String {
        std::fs::read_to_string(self.0.join("asked")).unwrap_or_default()
    }

    /// A window of Moonship's that takes its pictures here.
    fn app(&self, host: &Client) -> App {
        let mut app = App::launch(host.command(&["app", "--control"]).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).env("MOONSHIP_TEST_SNAP", &self.0));
        app.ask("resize 1280 800");
        app
    }
}

fn forwarded(app: &mut App) -> String {
    app.ask("forwarded").trim().trim_start_matches("ok ").to_owned()
}

/// Asks for a picture, once none is being taken, and waits until the window
/// has what came of it.
#[track_caller]
fn add_window(app: &mut App) {
    app.ask(ADD_WINDOW);
    until(|| !app.scene().contains("\nwindow-picture taking\n"));
}

/// The names of the files in the field of the chat in front, behind the
/// words in it.
fn field(app: &mut App) -> String {
    composer(app).trim_start().to_owned()
}

/// Presses the row of a conversation, and waits for what it says.
#[track_caller]
fn to(app: &mut App, row: &str, shows: &str) {
    app.click(&format!("agent {row}"));
    see(app, shows);
}

/// The pictures kept among the drafts, by their names.
fn kept(host: &Client) -> Vec<PathBuf> {
    let folders = std::fs::read_dir(host.0.join("state/drafts/window")).into_iter().flatten().flatten();
    let mut files: Vec<PathBuf> = folders.flat_map(|folder| std::fs::read_dir(folder.path()).into_iter().flatten().flatten()).map(|file| file.path()).collect();
    files.sort();
    files
}

#[test]
fn a_picture_of_the_window_in_front_stands_beside_what_is_written_in_the_chat_and_goes_with_it() {
    let host = Client::new();
    let front = Front::new(&host, "Safari\nGroceries — Safari");
    let id = play(&host, DONE);
    let mut app = front.app(&host);
    see(&mut app, "\ntalk-said i1 ");
    app.ask("focus in");
    app.ask("commit What is missing here?");
    assert_eq!(forwarded(&mut app), "0");
    app.ask(ADD_WINDOW);
    until(|| composer(&mut app).starts_with("What is missing here? [Safari · Groceries.png]"));
    assert_eq!((forwarded(&mut app).as_str(), front.asked().as_str()), ("1", "picture\n"));
    // It is as it was taken, in a folder nobody else looks into.
    let pictures = kept(&host);
    assert_eq!(pictures.len(), 1, "{pictures:?}");
    assert_eq!(std::fs::read(&pictures[0]).unwrap(), png(64, 48));
    use std::os::unix::fs::PermissionsExt;
    for (path, mode) in [(pictures[0].as_path(), 0o600), (pictures[0].parent().unwrap(), 0o700)] {
        assert_eq!(std::fs::metadata(path).unwrap().permissions().mode() & 0o777, mode, "{}", path.display());
    }
    // One goes on writing where it stands: nothing was sent.
    app.ask("commit  And here?");
    // It is on its way to the chat for a moment.
    until(|| composer(&mut app) == "What is missing here? [Safari · Groceries.png]  And here? | files Safari · Groceries.png");
    let said = || host.ok(&["chat", "read", &id, "--json"]).lines().filter(|line| line.contains(r#""kind":"user""#) && line.contains("What is missing here?")).map(str::to_owned).collect::<Vec<_>>();
    assert_eq!(said(), Vec::<String>::new());
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| !said().is_empty());
    let sent = said();
    assert!(sent.len() == 1 && sent[0].contains("What is missing here? [Safari · Groceries.png]  And here?") && sent[0].contains("Safari · Groceries.png"), "{sent:?}");
    until(|| composer(&mut app).is_empty());
}

/// Two windows of one app and one title: each is a file of its own. With the
/// words, where Settings has them wanted; an app that tells none has its
/// picture alone.
#[test]
fn the_words_of_a_window_go_along_as_a_file_only_where_settings_says_so() {
    let host = Client::new();
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/settings"), "window-picture-words = on\n").unwrap();
    let front = Front::new(&host, "Notes\nShopping");
    play(&host, DONE);
    let mut app = front.app(&host);
    see(&mut app, "\ntalk-said i1 ");
    add_window(&mut app);
    until(|| field(&mut app) == "| files Notes · Shopping.png");
    front.has("words", "Shopping\nMilk\nBread".as_bytes());
    add_window(&mut app);
    until(|| field(&mut app) == "| files Notes · Shopping.png, Notes · Shopping.png, Notes · Shopping.txt");
    assert_eq!(front.asked(), "with words\nwith words\n");
    let texts: Vec<PathBuf> = kept(&host).into_iter().filter(|path| path.extension().is_some_and(|end| end == "txt")).collect();
    assert_eq!(texts.iter().map(|path| std::fs::read_to_string(path).unwrap()).collect::<Vec<_>>(), ["Shopping\nMilk\nBread"]);
}

/// A picture nobody came back to for three months goes as the next one is
/// kept, and its folder with it; one that a message not yet sent still names
/// stays.
#[test]
fn pictures_nobody_came_back_to_for_three_months_go_but_not_one_a_message_still_names() {
    let host = Client::new();
    let front = Front::new(&host, "Safari\nGroceries");
    play(&host, DONE);
    let drafts = host.0.join("state/drafts");
    let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(91 * 86_400);
    let picture = |mark: &str, ages: &[&str]| {
        let folder = drafts.join("window").join(mark);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("Notes.png"), png(8, 8)).unwrap();
        for of in ages {
            std::fs::File::open(folder.join(of)).unwrap().set_modified(long_ago).unwrap();
        }
        folder.join("Notes.png")
    };
    let (gone, named, back) = (picture("00000000000000a1", &["Notes.png", "."]), picture("00000000000000a2", &["Notes.png", "."]), picture("00000000000000a3", &["."]));
    std::fs::write(drafts.join("another-9.json"), format!(r#"{{"text":"","files":[{{"local":"{}","name":"Notes.png"}}]}}"#, named.display())).unwrap();
    let mut app = front.app(&host);
    see(&mut app, "\ntalk-said i1 ");
    add_window(&mut app);
    until(|| field(&mut app) == "| files Safari · Groceries.png");
    let kept = kept(&host);
    assert!(!gone.parent().unwrap().exists() && kept.len() == 3 && kept.contains(&named) && kept.contains(&back), "{kept:?}");
}

/// Into the prompt of an agent in its Terminal go the paths, as a drop
/// writes them, and no Return that would send them.
#[test]
fn an_agent_in_its_terminal_has_the_path_of_the_picture_in_its_prompt() {
    let host = Client::new();
    super::handing::project(&host);
    let front = Front::new(&host, "Safari\nGroceries");
    let codex = agent(&host, "Codex", "idle");
    host.ok(&["focus", &codex]);
    let mut app = front.app(&host);
    see(&mut app, &format!("\npane {codex} "));
    app.ask(ADD_WINDOW);
    takes(&mut app, &host, &codex, &["/drafts/window/", "Groceries.png"]);
    assert_eq!(forwarded(&mut app), "1");
}

/// One that asks something there would take a word for the answer: the
/// picture waits until that was given, and takes nobody away from what they
/// went on to meanwhile.
#[test]
fn an_agent_that_asks_something_in_its_terminal_has_the_picture_once_it_was_answered() {
    const ASKS: &str = r#"#!/bin/sh
stty raw -echo
printf '\033]2;Codex\007\033]7501;state=blocked:kind=permission:app=codex\007\033[?2004h'
(until [ -e "$HOME/answered" ]; do sleep .1; done; printf '\033]7501;state=idle:app=codex\007') &
exec cat > "$HOME/given-$MOONSHIP_TERMINAL"
"#;
    let host = Client::new();
    super::handing::project(&host);
    install_in(&host, ".local/bin/codex", ASKS);
    let front = Front::new(&host, "Safari\nGroceries");
    let codex = agent(&host, "Codex", "idle");
    host.ok(&["focus", &codex]);
    let mut app = front.app(&host);
    see(&mut app, &format!("\npane {codex} "));
    let row = format!("agent local.{codex} ");
    let asks = |app: &mut App| app.scene().lines().any(|line| line.starts_with(&row) && line.contains(" waiting "));
    until(|| asks(&mut app));
    app.ask(ADD_WINDOW);
    until(|| toasts(&mut app).iter().any(|said| said.contains("Answer the agent first. The picture goes into its prompt then.")));
    let given = || std::fs::read_to_string(host.0.join(format!("given-{codex}"))).unwrap_or_default();
    assert_eq!(given(), "");
    // Somewhere else as the answer comes, one stays there.
    host.ok(&["focus", "1"]);
    see(&mut app, "\npane 1 ");
    std::fs::write(host.0.join("answered"), "").unwrap();
    until(|| !asks(&mut app));
    assert!(app.scene().contains("\npane 1 "), "{}", app.scene());
    assert_eq!(given(), "");
    app.click(row.trim());
    takes(&mut app, &host, &codex, &["/drafts/window/", "Groceries.png"]);
}

/// With a shell in front it goes into the conversation the person last wrote
/// in, wherever that is; where they wrote in none yet and none is open, onto
/// the page of new work.
#[test]
fn from_a_shell_it_goes_to_the_conversation_last_written_in_and_with_none_to_new_work() {
    let host = Client::new();
    let front = Front::new(&host, "Safari\nGroceries");
    let shell = terminal_in(&host, "Comet", "Shell");
    host.ok(&["focus", &shell]);
    let mut app = front.app(&host);
    see(&mut app, &format!("\npane {shell} "));
    app.ask(ADD_WINDOW);
    see(&mut app, "\nnew-file 0 ");
    assert!(app.scene().lines().any(|line| line.starts_with("new-file 0 ") && line.contains(" Safari · Groceries.png | ")), "{}", app.scene());
    let folder = |name: &str| {
        let folder = host.0.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    };
    let (atlas, orbit) = (play_in(&host, &folder("Atlas"), DONE), play_in(&host, &folder("Orbit"), DONE));
    for id in [&orbit, &atlas] {
        to(&mut app, &format!("local.{id}"), &format!("\ntalk-feed {id} "));
        super::list::a_second_later();
        app.ask("commit Go on");
        press(&mut app, 0x24, 0, ["\r"; 3]);
        until(|| host.ok(&["chat", "read", id, "--json"]).contains("Go on"));
    }
    // Looked at later, and not written in.
    to(&mut app, &format!("local.{orbit}"), &format!("\ntalk-feed {orbit} "));
    host.ok(&["focus", &shell]);
    see(&mut app, &format!("\npane {shell} "));
    app.ask(ADD_WINDOW);
    see(&mut app, &format!("\ntalk-feed {atlas} "));
    until(|| field(&mut app) == "| files Safari · Groceries.png");
}

/// What it goes into is settled as it is asked for. A look at another
/// conversation meanwhile changes nothing of that, and neither does a second
/// press: there is one picture, in the one.
#[test]
fn it_goes_where_one_was_as_it_was_asked_for_and_a_second_press_meanwhile_takes_none() {
    let host = Client::new();
    let front = Front::new(&host, "Safari\nGroceries");
    front.has("hold", b"");
    let folder = |name: &str| {
        let folder = host.0.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    };
    let (atlas, orbit) = (play_in(&host, &folder("Atlas"), DONE), play_in(&host, &folder("Orbit"), DONE));
    host.ok(&["focus", &atlas]);
    let mut app = front.app(&host);
    see(&mut app, &format!("\ntalk-feed {atlas} "));
    app.ask(ADD_WINDOW);
    until(|| front.asked() == "picture\n");
    to(&mut app, &format!("local.{orbit}"), &format!("\ntalk-feed {orbit} "));
    app.ask(ADD_WINDOW);
    assert_eq!((forwarded(&mut app).as_str(), field(&mut app).as_str()), ("0", ""));
    std::fs::remove_file(front.0.join("hold")).unwrap();
    see(&mut app, &format!("\ntalk-feed {atlas} "));
    until(|| field(&mut app) == "| files Safari · Groceries.png");
    assert_eq!((forwarded(&mut app).as_str(), front.asked().as_str()), ("1", "picture\n"));
    to(&mut app, &format!("local.{orbit}"), &format!("\ntalk-feed {orbit} "));
    assert_eq!(composer(&mut app), "");
    // The conversation it was for closes meanwhile: it is not lost with it.
    front.has("hold", b"");
    app.ask(ADD_WINDOW);
    until(|| front.asked() == "picture\npicture\n");
    host.ok(&["close", &orbit]);
    until(|| agent_row(&mut app, &format!("local.{orbit}")).is_none());
    std::fs::remove_file(front.0.join("hold")).unwrap();
    see(&mut app, "\nnew-file 0 ");
}

/// The page new work is written on, where one writes on it, comes before
/// every conversation, and its words stay.
#[test]
fn on_the_page_of_new_work_it_stands_under_what_is_written_there() {
    let host = Client::new();
    install_in(&host, ".local/bin/claude", super::starting::AGENT);
    github_fixture(&host);
    super::starting::git(&host, &["commit", "-qm", "First", "--allow-empty"]);
    let chat = play(&host, DONE);
    host.ok(&["focus", &chat]);
    let front = Front::new(&host, "Safari\nGroceries");
    let mut app = front.app(&host);
    see(&mut app, "\ntalk-said i1 ");
    new_card(&mut app);
    app.ask("commit Make it look like this");
    app.ask(ADD_WINDOW);
    see(&mut app, "\nnew-file 0 ");
    assert_eq!(words(&mut app).trim_end(), "Make it look like this [Safari · Groceries.png]");
    assert_eq!(forwarded(&mut app), "1");
}

/// A conversation on another computer has it too: in its chat as a file that
/// goes over with the message, in its Terminal by the path it has there.
#[test]
fn a_conversation_on_another_computer_has_it_there() {
    let pair = Pair::new();
    let front = Front::new(&pair.here, "Safari\nGroceries");
    super::handing::project(&pair.there);
    let (chat, codex) = (play(&pair.there, DONE), agent(&pair.there, "Codex", "idle"));
    let mut app = front.app(&pair.here);
    until(|| agent_row(&mut app, &format!("studio.{chat}")).is_some() && agent_row(&mut app, &format!("studio.{codex}")).is_some());
    to(&mut app, &format!("studio.{chat}"), "\ntalk-said i1 ");
    app.ask(ADD_WINDOW);
    until(|| field(&mut app) == "| files Safari · Groceries.png");
    assert!(taken(&pair.there).is_empty());
    to(&mut app, &format!("studio.{codex}"), &format!("\npane {codex} "));
    app.ask(ADD_WINDOW);
    takes(&mut app, &pair.there, &codex, &["Groceries.png"]);
    let there = taken(&pair.there);
    assert!(there.len() == 1 && there[0].ends_with("Safari · Groceries.png") && std::fs::read(&there[0]).unwrap() == png(64, 48), "{there:?}");
}

/// A conversation in a window of its own has it there, though the main one
/// was asked.
#[test]
fn a_conversation_in_its_own_window_has_it_in_that_window() {
    let host = Client::new();
    let front = Front::new(&host, "Safari\nGroceries");
    let id = play(&host, DONE);
    let shell = terminal_in(&host, "Comet", "Shell");
    drop(main_window(&host, &shell));
    let mut app = front.app(&host);
    see(&mut app, &format!("\npane {shell} "));
    let own = super::own_window::open(&mut app, &super::own_window::project(&host, "Orbit"));
    within(&mut app, own, |app| see(app, &format!("\ntalk-feed {id} ")));
    host.ok(&["focus", &shell]);
    see(&mut app, &format!("\npane {shell} "));
    app.ask(ADD_WINDOW);
    within(&mut app, own, |app| until(|| field(app) == "| files Safari · Groceries.png"));
    assert!(app.scene().contains(&format!("\npane {shell} ")), "{}", app.scene());
}

/// Why there is none is said in front of what was in front, in words of what
/// the person sees; where they thought better of it, nothing.
#[test]
fn why_there_is_no_picture_is_said_and_nothing_where_its_person_called_it_off() {
    let host = Client::new();
    let front = Front::new(&host, "!called-off\n");
    play(&host, DONE);
    let mut app = front.app(&host);
    see(&mut app, "\ntalk-said i1 ");
    add_window(&mut app);
    assert_eq!((front.asked().as_str(), forwarded(&mut app).as_str()), ("picture\n", "0"));
    assert_eq!(toasts(&mut app), Vec::<String>::new());
    let said = [
        ("!no-window\nNotes", "Notes has no window to take a picture of."),
        ("!no-window", "No other app has a window to take a picture of."),
        ("!kept\nVault", "Vault keeps this window out of every picture."),
        ("!failed\nit did not answer", "The picture could not be taken: it did not answer."),
    ];
    for (at, (window, why)) in said.into_iter().enumerate() {
        front.has("window", window.as_bytes());
        add_window(&mut app);
        until(|| toasts(&mut app).iter().any(|toast| toast.starts_with(why)));
        assert_eq!(forwarded(&mut app), (at + 1).to_string());
    }
    assert_eq!(field(&mut app), "");
    assert_eq!(kept(&host), Vec::<PathBuf>::new());
}

/// A desktop of Linux's gives a key of its person's to a command: this one.
#[cfg(target_os = "linux")]
#[test]
fn moonship_picture_has_the_window_that_runs_take_one_and_says_where_none_does() {
    let host = Client::new();
    let front = Front::new(&host, "Files\nGroceries");
    play(&host, DONE);
    let refused = host.run(&["picture"]);
    assert!(!refused.status.success() && String::from_utf8_lossy(&refused.stderr).contains("Moonship is not open. Open it, and this puts a picture of a window into your message."), "{refused:?}");
    let mut app = front.app(&host);
    see(&mut app, "\ntalk-said i1 ");
    assert_eq!(host.ok(&["picture"]), "");
    until(|| field(&mut app) == "| files Files · Groceries.png");
    assert_eq!(forwarded(&mut app), "1");
}

/// On a Mac its keys do it in every app: the command says where they are,
/// and takes nothing.
#[cfg(target_os = "macos")]
#[test]
fn moonship_picture_leads_to_the_keys_of_a_mac() {
    let host = Client::new();
    let refused = host.run(&["picture"]);
    assert!(!refused.status.success() && String::from_utf8_lossy(&refused.stderr).contains("“Add a window from every app” in Settings › Chat"), "{refused:?}");
}

/// What macOS has still to allow stands beside the switch it is for, once
/// that is on, and a press that finds it is not allowed leads there.
#[cfg(target_os = "macos")]
#[test]
fn settings_says_what_macos_has_still_to_allow_for_a_picture_of_a_window() {
    let host = Client::new();
    let front = Front::new(&host, "!not-allowed\n");
    let direct = host.0.join("direct");
    std::fs::create_dir_all(&direct).unwrap();
    let told = |pictures: &str, words: &str| {
        let settings = format!(r#"{{"on":true,"elsewhere":false,"port":47761,"networks":[],"announce":true,"screens":false,"screens_allowed":"{pictures}","input":false,"input_allowed":"{words}","web":true,"tailscale_list":true}}"#);
        std::fs::write(direct.join("settings"), settings).unwrap();
    };
    told("unasked", "unasked");
    play(&host, DONE);
    let mut app = App::launch(host.command(&["app", "--control"]).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).env("MOONSHIP_TEST_SNAP", &front.0).env("MOONSHIP_TEST_DIRECT", &direct));
    app.ask("resize 1280 800");
    see(&mut app, "\ntalk-said i1 ");
    // Not allowed: Settings opens at what is to be done, and takes nothing.
    app.ask(ADD_WINDOW);
    see(&mut app, "\nsetting window-picture ");
    assert_eq!((front.asked().as_str(), forwarded(&mut app).as_str()), ("", "1"));
    // Off, it wants nothing.
    assert!(!app.scene().contains("\nsetting allow-pictures "), "{}", app.scene());
    // Each row gets two lines more than it has now: with room under it for them.
    let card = rect_of(&app.scene(), "setting card ");
    app.ask(&format!("wheel {} {} -16", card[0] + card[2] * 3 / 4, card[1] + card[3] / 2));
    app.click("setting window-picture");
    until(|| app.scene().lines().any(|line| line.starts_with("setting allow-pictures ") && line.ends_with(" Allow…")));
    assert!(!app.scene().contains("\nsetting allow-words "), "{}", app.scene());
    app.click("setting allow-pictures");
    until(|| app.scene().lines().any(|line| line.starts_with("setting allow-pictures ") && line.ends_with(" System Settings…")));
    assert_eq!(std::fs::read_to_string(direct.join("asked")).unwrap().trim(), r#"{"do":"allow","access":"screens"}"#);
    app.click("setting window-picture-words");
    until(|| app.scene().lines().any(|line| line.starts_with("setting allow-words ") && line.ends_with(" Allow…")));
    // Allowed, there is no button any more as one comes back to the window.
    app.ask("focus out");
    told("yes", "yes");
    std::thread::sleep(std::time::Duration::from_secs(1));
    app.ask("focus in");
    until(|| !app.scene().contains("\nsetting allow-"));
}

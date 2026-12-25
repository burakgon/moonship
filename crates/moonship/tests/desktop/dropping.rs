//! Files dropped on a Terminal, or a picture pasted in one: written as a
//! drop writes them. In a Terminal of another computer they go over first,
//! and their paths there are written.
use super::*;

/// Passes on what the window sends to the other computer, what it is to hold
/// only once the file `hold` is gone.
const HOLD: &str = r#"
use strict; my ($hold, $what) = @ARGV; binmode STDIN; binmode STDOUT; $| = 1;
sub take { my $n = shift; my $all = ""; $n && (read(STDIN, $all, $n) // 0) != $n and exit; $all }
while (1) {
    my $head = take(9); my $data = take(unpack "x5V", $head);
    if ($data =~ /$what/s) { select(undef, undef, undef, 0.02) while -e $hold }
    print $head, $data;
}
"#;

/// What the window sends: each part of a file, that it asks for a Terminal's
/// screen, and for the computer's projects.
pub(super) const PART: &str = r"^.{4}\x38.{8}upload-part";
const ATTACH: &str = r"^.{4}\x09";
const PROJECTS: &str = r"^.{4}\x38.*list$";

/// Two computers, and the file that holds back `what` goes over while it is
/// there.
pub(super) fn holding(what: &str, [ask, tell]: [String; 2]) -> (Pair, std::path::PathBuf) {
    let hold = std::env::temp_dir().join(format!("ms-hold-{}-{:?}", std::process::id(), std::thread::current().id()));
    std::fs::write(&hold, "").unwrap();
    (Pair::through(&format!("/usr/bin/perl -e '{}' '{}' '{what}' | {ask}", HOLD.replace('\'', r"'\''"), hold.display()), &tell), hold)
}

/// The Pane of Terminal 1 as the scene has it.
pub(super) fn pane(app: &mut App) -> [i32; 4] {
    let scene = app.scene();
    let line = scene.lines().find_map(|l| l.strip_prefix("pane 1 ")).unwrap_or_else(|| panic!("{scene}"));
    let n: Vec<i32> = line.split(' ').take(4).map(|v| v.parse().unwrap()).collect();
    [n[0], n[1], n[2], n[3]]
}

/// The files another computer took.
pub(super) fn taken(there: &Client) -> Vec<std::path::PathBuf> {
    let Ok(folders) = std::fs::read_dir(there.0.join("state/files")) else { return vec![] };
    let mut files: Vec<_> = folders.flatten().flat_map(|f| std::fs::read_dir(f.path()).into_iter().flatten().flatten().map(|f| f.path())).collect();
    files.sort();
    files
}

#[test]
fn files_dropped_on_a_terminal_of_another_computer_go_over_and_their_paths_there_are_written() {
    let (pair, hold) = holding(PART, Default::default());
    terminal_in(&pair.there, "Atlas", "There");
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\npane 1 ");
    let shots = pair.here.0.join("Screen Shots");
    std::fs::create_dir_all(&shots).unwrap();
    let (picture, notes) = (shots.join("login (1).png"), shots.join("notes.txt"));
    std::fs::write(&picture, super::talking::png(64, 48)).unwrap();
    std::fs::write(&notes, "the steps\n").unwrap();
    let [x, y, w, h] = pane(&mut app);
    app.ask(&format!("drop {} {}\tfile:{}\ttext:and\tfile:{}", x + w / 2, y + h / 2, picture.display(), notes.display()));
    // One quiet line in the Pane while they go.
    see(&mut app, "\npane-sending 1 Sending 2 files to studio… ");
    std::fs::remove_file(&hold).unwrap();
    until(|| !app.scene().contains("\npane-sending "));
    let there = taken(&pair.there);
    assert_eq!(there.len(), 2, "{there:?}");
    let (there_picture, there_notes) = (there.iter().find(|p| p.ends_with("login (1).png")).unwrap(), there.iter().find(|p| p.ends_with("notes.txt")).unwrap());
    assert_eq!(std::fs::read(there_picture).unwrap(), std::fs::read(&picture).unwrap());
    until_written(&pair.there, "1", &format!("{} and {}", dropped(there_picture), dropped(there_notes)));
    assert!(!rows_of(&pair.there, "1").contains(&dropped(&picture).replace(' ', "")), "{}", rows_of(&pair.there, "1"));
    // A picture pasted there goes over so too.
    app.ask(&format!("paste-picture {}", picture.display()));
    until(|| taken(&pair.there).iter().any(|p| p.ends_with("Pasted Picture 1.png")));
    let pasted = taken(&pair.there).into_iter().find(|p| p.ends_with("Pasted Picture 1.png")).unwrap();
    until_written(&pair.there, "1", &dropped(&pasted));
}

/// An agent over there copies what is selected in it by telling its terminal,
/// and nothing of it came to the clipboard here; and at Ctrl+V it would look
/// at the clipboard of its own computer, which has nothing of this person's.
#[test]
fn an_agent_on_another_computer_copies_to_the_clipboard_here_and_pastes_from_it() {
    let pair = Pair::new();
    let folder = pair.there.0.join("Atlas");
    std::fs::create_dir_all(&folder).unwrap();
    let script = r"printf '\033]7501;state=idle:app=claude-code\033\\ready\r\n'; read go; printf '\033]52;c;Y29waWVkIHRoZXJl\007'; exec cat";
    assert!(pair.there.command(&["open", "--", "sh", "-c", script]).current_dir(folder).status().unwrap().success());
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\npane 1 ");
    until_written(&pair.there, "1", "ready");
    pair.there.ok(&["write", "1", "\r"]);
    until(|| app.ask("pasteboard").contains("copied there"));
    for kind in ["down", "up"] {
        app.ask(&format!("key {kind} 9 40000 16 76 76"));
    }
    until_written(&pair.there, "1", "copied there");
}

/// On this computer the path of a picture from the clipboard is written, as
/// a dropped file's, for every agent and the shell; so is that of a file
/// copied in the Finder, whose name alone the clipboard has as text.
#[test]
fn a_picture_and_a_copied_file_are_pasted_into_a_terminal_here_by_their_paths() {
    let host = Client::new();
    assert_eq!(terminal_in(&host, "Orbit", "Here"), "1");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\npane 1 ");
    let picture = host.0.join("shot.png");
    std::fs::write(&picture, super::talking::png(40, 30)).unwrap();
    app.ask(&format!("paste-picture {}", picture.display()));
    // In the window's temporary folder, the test's own.
    let there = crate::sealed::temporary(&host.lab()).join(format!("moonship-pictures-{}", app.child.id())).join("Pasted Picture 1.png");
    until_written(&host, "1", &dropped(&there));
    assert_eq!(std::fs::read(&there).unwrap(), std::fs::read(&picture).unwrap());
    // Under a card it is not the Terminal that is pasted into.
    for (open, card) in [("key down 23 100000 70 70 70", "\nsearch everything "), ("command 1", "\nsetting card ")] {
        app.ask(open);
        see(&mut app, card);
        app.ask(&format!("paste-picture {}", picture.display()));
        std::thread::sleep(std::time::Duration::from_millis(300));
        app.ask("key down 35 0 1b 1b 1b");
        until(|| !app.scene().contains(card));
    }
    assert!(!rows_of(&host, "1").contains("2.png") && !rows_of(&host, "1").contains("3.png"), "{}", rows_of(&host, "1"));
    #[cfg(target_os = "macos")]
    {
        let shots = host.0.join("Screen Shots");
        std::fs::create_dir_all(&shots).unwrap();
        let notes = shots.join("çizim (1).txt");
        std::fs::write(&notes, "the steps\n").unwrap();
        app.ask(&format!("paste-file {}", notes.display()));
        until_written(&host, "1", &dropped(&notes));
        // Text is text, as before.
        app.ask("paste plain words");
        until_written(&host, "1", "plain words");
    }
}

/// Has the clipboard answer as the system's does: on Linux later than it is
/// asked, at `clipboard_answers`.
pub(super) fn clipboard_waits(app: &mut App) {
    if cfg!(target_os = "linux") {
        assert_eq!(app.ask("pasteboard waits").trim(), "ok");
    }
}

pub(super) fn clipboard_answers(app: &mut App) {
    if cfg!(target_os = "linux") {
        assert_eq!(app.ask("pasteboard answers").trim(), "ok");
    }
}

/// Presses the key of Paste and types, by turns and faster than the
/// clipboard of Linux answers. In a field it is Ctrl+V there. On a Mac the
/// menu bar has the key, and no part in a window that is not shown: there
/// Paste is chosen as that does, with the same words.
pub(super) fn paste_and_type_by_turns(app: &mut App, field: bool) {
    use super::talking::{CONTROL, SHIFT, press};
    clipboard_waits(app);
    for typed in ["a,", "b,"] {
        if cfg!(target_os = "linux") {
            press(app, 0x9, if field { CONTROL } else { CONTROL | SHIFT }, ["\u{16}", "v", "V"]);
        } else {
            app.ask("paste paste,");
        }
        app.ask(&format!("commit {typed}"));
    }
    clipboard_answers(app);
    clipboard_answers(app);
}

/// On Linux the second was gone where the clipboard had not answered the
/// first yet.
#[test]
fn pastes_and_what_is_typed_between_them_come_into_a_terminal_in_their_order() {
    let host = Client::new();
    assert_eq!(terminal_in(&host, "Orbit", "Here"), "1");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\npane 1 ");
    app.ask("paste paste,");
    until_written(&host, "1", "paste,");
    paste_and_type_by_turns(&mut app, false);
    until_written(&host, "1", "paste,paste,a,paste,b,");
}

/// The clipboard of Linux answers later than it is asked: Paste in a menu
/// there found nothing on it. A Mac's found no picture.
#[test]
fn the_menu_of_a_terminal_pastes_what_is_on_the_clipboard() {
    let host = Client::new();
    assert_eq!(terminal_in(&host, "Orbit", "Here"), "1");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\npane 1 ");
    app.ask("paste once,");
    until_written(&host, "1", "once,");
    clipboard_waits(&mut app);
    assert_eq!(app.menu_of("pane 1")[0], "Paste");
    super::links::press_row(&mut app, "", "Paste");
    clipboard_answers(&mut app);
    until_written(&host, "1", "once,once,");
    #[cfg(target_os = "macos")]
    {
        let (notes, picture) = (host.0.join("notes.txt"), host.0.join("shot.png"));
        std::fs::write(&notes, "the steps\n").unwrap();
        std::fs::write(&picture, super::talking::png(40, 30)).unwrap();
        for (put, times) in [(format!("paste-file {}", notes.display()), dropped(&notes)), (format!("paste-picture {}", picture.display()), "Pasted\\ Picture\\ ".to_owned())] {
            app.ask(&put);
            until_written(&host, "1", &times);
            app.menu_of("pane 1");
            super::links::press_row(&mut app, "", "Paste");
            until(|| rows_of(&host, "1").matches(&times.replace(' ', "")).count() == 2);
        }
    }
}

#[test]
fn files_that_came_while_another_terminal_was_in_view_are_named_in_their_own_once_it_is_back() {
    let (pair, hold) = holding(PART, Default::default());
    terminal_in(&pair.there, "Atlas", "There");
    // The same number, on this computer.
    assert_eq!(terminal_in(&pair.here, "Orbit", "Here"), "1");
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\npane 1 ");
    let notes = pair.here.0.join("notes.txt");
    std::fs::write(&notes, "the steps\n").unwrap();
    let [x, y, w, h] = pane(&mut app);
    app.ask(&format!("drop {} {}\tfile:{}", x + w / 2, y + h / 2, notes.display()));
    see(&mut app, "\npane-sending 1 Sending a file to studio… ");
    see(&mut app, "\nworkspace local.Orbit ");
    app.back_to("local.Orbit");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front));
    assert!(!app.scene().contains("\npane-sending "), "{}", app.scene());
    std::fs::remove_file(&hold).unwrap();
    until(|| taken(&pair.there).iter().any(|p| p.ends_with("notes.txt")));
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert!(!rows_of(&pair.here, "1").contains("notes.txt") && !rows_of(&pair.there, "1").contains("notes.txt"));
    app.back_to("studio.Atlas");
    until_written(&pair.there, "1", &dropped(&taken(&pair.there)[0]));
    assert!(!rows_of(&pair.here, "1").contains("notes.txt"));
}

#[test]
fn what_is_dropped_on_a_terminal_that_is_still_coming_is_written_once_it_is_here() {
    let (pair, hold) = holding(ATTACH, Default::default());
    terminal_in(&pair.there, "Atlas", "There");
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\npane 1 ");
    let [x, y, w, h] = pane(&mut app);
    app.ask(&format!("drop {} {}\ttext:dropped early", x + w / 2, y + h / 2));
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!rows_of(&pair.there, "1").contains("droppedearly"));
    std::fs::remove_file(&hold).unwrap();
    until_written(&pair.there, "1", "dropped early");
}

/// Also where it was not heard of yet what that computer can do.
#[test]
fn on_a_computer_before_0_19_a_drop_writes_the_paths_of_this_one_as_before() {
    let (pair, hold) = holding(PROJECTS, Pair::as_of("0.18"));
    terminal_in(&pair.there, "Atlas", "There");
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\npane 1 ");
    let notes = pair.here.0.join("notes.txt");
    std::fs::write(&notes, "the steps\n").unwrap();
    let [x, y, w, h] = pane(&mut app);
    app.ask(&format!("drop {} {}\tfile:{}", x + w / 2, y + h / 2, notes.display()));
    std::fs::remove_file(&hold).unwrap();
    until_written(&pair.there, "1", &dropped(&notes));
    see(&mut app, "\nworkspace studio.Atlas ");
    app.ask(&format!("drop {} {}\tfile:{}", x + w / 2, y + h / 2, notes.display()));
    until(|| rows_of(&pair.there, "1").matches(&dropped(&notes).replace(' ', "")).count() == 2);
    assert!(taken(&pair.there).is_empty() && !app.scene().contains("pane-sending"));
}

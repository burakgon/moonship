//! Files dropped on a Terminal, or a picture pasted in one: written as a
//! drop writes them. In a Terminal of another computer they go over first,
//! and their paths there are written.
use super::*;

/// Passes on what the window sends to the other computer, each part of a
/// file a little late: long enough to see that it goes.
const SLOW: &str = r#"
use strict; binmode STDIN; binmode STDOUT; $| = 1;
sub take { my $n = shift; my $all = ""; $n && (read(STDIN, $all, $n) // 0) != $n and exit; $all }
while (1) {
    my $head = take(9); my $data = take(unpack "x5V", $head);
    select(undef, undef, undef, 0.4) if $data =~ /^.{4}\x38.{8}upload-part/s;
    print $head, $data;
}
"#;

/// The Pane of Terminal 1 as the scene has it, and what that Terminal shows
/// over there, its rows put together.
fn pane(app: &mut App) -> [i32; 4] {
    let scene = app.scene();
    let line = scene.lines().find_map(|l| l.strip_prefix("pane 1 ")).unwrap_or_else(|| panic!("{scene}"));
    let n: Vec<i32> = line.split(' ').take(4).map(|v| v.parse().unwrap()).collect();
    [n[0], n[1], n[2], n[3]]
}

fn shown(there: &Client) -> String {
    there.ok(&["read", "1"]).replace('\n', "")
}

/// Waits until Terminal 1 over there shows `words`, and tells what it
/// showed instead.
#[track_caller]
fn until_shown(there: &Client, words: &str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
    loop {
        let screen = shown(there);
        if screen.contains(words) {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "{words:?} is not in {screen:?}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// The files another computer took.
fn taken(there: &Client) -> Vec<std::path::PathBuf> {
    let Ok(folders) = std::fs::read_dir(there.0.join("state/files")) else { return vec![] };
    let mut files: Vec<_> = folders.flatten().flat_map(|f| std::fs::read_dir(f.path()).into_iter().flatten().flatten().map(|f| f.path())).collect();
    files.sort();
    files
}

fn quoted(path: &std::path::Path) -> String {
    path.display().to_string().replace(' ', "\\ ").replace('(', "\\(").replace(')', "\\)")
}

#[test]
fn files_dropped_on_a_terminal_of_another_computer_go_over_and_their_paths_there_are_written() {
    let pair = Pair::through(&format!("/usr/bin/perl -e '{}' | ", SLOW.replace('\'', r"'\''")), "");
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
    until(|| !app.scene().contains("\npane-sending "));
    let there = taken(&pair.there);
    assert_eq!(there.len(), 2, "{there:?}");
    let (there_picture, there_notes) = (there.iter().find(|p| p.ends_with("login (1).png")).unwrap(), there.iter().find(|p| p.ends_with("notes.txt")).unwrap());
    assert_eq!(std::fs::read(there_picture).unwrap(), std::fs::read(&picture).unwrap());
    let written = format!("{} and {}", quoted(there_picture), quoted(there_notes));
    until_shown(&pair.there, &written);
    assert!(!shown(&pair.there).contains(&quoted(&picture)), "{}", shown(&pair.there));
    // A picture pasted there goes over so too.
    app.ask(&format!("paste-picture {}", picture.display()));
    until(|| taken(&pair.there).iter().any(|p| p.ends_with("Pasted Picture 1.png")));
    let pasted = taken(&pair.there).into_iter().find(|p| p.ends_with("Pasted Picture 1.png")).unwrap();
    until_shown(&pair.there, &quoted(&pasted));
}

#[test]
fn files_that_came_while_another_terminal_was_in_view_are_named_in_their_own_once_it_is_back() {
    let pair = Pair::through(&format!("/usr/bin/perl -e '{}' | ", SLOW.replace('\'', r"'\''")), "");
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
    app.click("workspace local.Orbit");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front));
    assert!(!app.scene().contains("\npane-sending "), "{}", app.scene());
    until(|| taken(&pair.there).iter().any(|p| p.ends_with("notes.txt")));
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert!(!shown(&pair.here).contains("notes.txt") && !shown(&pair.there).contains("notes.txt"));
    app.click("workspace studio.Atlas");
    until_shown(&pair.there, &quoted(&taken(&pair.there)[0]));
    assert!(!shown(&pair.here).contains("notes.txt"));
}

#[test]
fn on_a_computer_before_0_19_a_drop_writes_the_paths_of_this_one_as_before() {
    let pair = Pair::earlier("0.18");
    terminal_in(&pair.there, "Atlas", "There");
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\npane 1 ");
    let notes = pair.here.0.join("notes.txt");
    std::fs::write(&notes, "the steps\n").unwrap();
    let [x, y, w, h] = pane(&mut app);
    app.ask(&format!("drop {} {}\tfile:{}", x + w / 2, y + h / 2, notes.display()));
    until(|| shown(&pair.there).contains(&quoted(&notes)));
    assert!(taken(&pair.there).is_empty() && !app.scene().contains("pane-sending"));
}

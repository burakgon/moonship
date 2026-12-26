//! What it costs to have the window open while an agent works: a frame that
//! shows what the one before showed measures nothing anew, and a Terminal
//! that a chat covers asks for no frame.
use super::shipping::{git_in, repository};
use super::talking::{RUNNING, open, play_in};
use super::*;

/// How many frames the window drew.
fn frames(app: &mut App) -> usize {
    app.ask("stats").split(' ').nth(2).unwrap_or_default().split(',').filter(|time| !time.is_empty()).count()
}

fn measured(app: &mut App) -> u64 {
    app.ask("measured").split_whitespace().last().unwrap().parse().unwrap()
}

/// Beside a chat stands what was committed last, fifty titles that the panel
/// has no room for. They were cut to it by measuring them again and again in
/// every frame of the ring that turns, and at every line the agent wrote: a
/// third of each second.
#[test]
fn a_frame_that_shows_the_same_measures_none_of_it_again() {
    let host = Client::new();
    let folder = repository(&host, "Orbit");
    for n in 0..60 {
        git_in(&folder, &host.0, &["commit", "-q", "--allow-empty", "-m", &format!("Change {n} of many, with a title that is far too long for the panel beside a chat")]);
    }
    play_in(&host, &folder, RUNNING);
    let mut app = open(&host);
    see(&mut app, "\ntalk-said i1 ");
    see(&mut app, "Change 57 of many");
    app.ask("animate on");
    let drawn = frames(&mut app);
    until(|| frames(&mut app) > drawn + 10);
    let (before, drawn) = (measured(&mut app), frames(&mut app));
    until(|| frames(&mut app) > drawn + 24);
    // The time that the turn takes is another word each second.
    let anew = measured(&mut app) - before;
    assert!(anew < 24, "{anew} texts were measured in {} frames that show the same", frames(&mut app) - drawn);
}

/// An agent draws its own screen many times a second. While its chat is in
/// front nothing of that is seen, and the window rests.
#[test]
fn a_terminal_under_its_chat_asks_for_no_frame() {
    let host = Client::new();
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(host.0.join("chat.jsonl"), super::talking::DONE).unwrap();
    let play = format!("tty > tty; exec '{}' chat --play ../chat.jsonl", env!("CARGO_BIN_EXE_moonship"));
    let out = host.command(&["open", "--", "/bin/sh", "-c", &play]).current_dir(&folder).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let id = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    let mut app = open(&host);
    see(&mut app, "\ntalk-said i1 ");
    // It rests: no frame for a while.
    let mut drawn = frames(&mut app);
    until(|| {
        std::thread::sleep(std::time::Duration::from_millis(300));
        std::mem::replace(&mut drawn, frames(&mut app)) == drawn
    });
    let mut screen = std::fs::OpenOptions::new().write(true).open(std::fs::read_to_string(folder.join("tty")).unwrap().trim()).unwrap();
    for n in 1..=40 {
        use std::io::Write;
        write!(screen, "\x1b[HDrawn {n} times").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    until(|| host.ok(&["read", &id]).contains("Drawn 40 times"));
    let more = frames(&mut app) - drawn;
    assert!(more <= 3, "{more} frames for what nobody sees");
}

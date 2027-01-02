//! How large the text of the chats is: 11 to 20 points, as Settings keep it,
//! and ⌘+, ⌘− and ⌘0, which act on what has the keys, a chat or a Terminal.
use super::send_key::set;
use super::talking::{DONE, composer, play};
use super::*;

/// How many pixels a point of the text of the chat `id` is.
fn point(app: &mut App, id: &str) -> f64 {
    let scene = app.scene();
    let feed = scene.lines().find(|line| line.starts_with(&format!("talk-feed {id} "))).unwrap_or_else(|| panic!("no chat {id} in {scene}"));
    let points: f64 = feed.split(" points ").nth(1).and_then(|rest| rest.split(' ').next()).unwrap().parse().unwrap();
    f64::from(rect_of(&scene, &format!("talk-column {id} "))[2]) / points
}

/// Waits until the chat's text is `size` points large, where a point was
/// `usual` pixels at 14.
#[track_caller]
fn is_large(app: &mut App, id: &str, usual: f64, size: f64) {
    until(|| (point(app, id) / usual * 14. - size).abs() < 0.1);
}

fn opened(host: &Client) -> App {
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1400 800");
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    app
}

/// Goes down the page of Settings until `what` is in sight: on a Mac it has more
/// rows than elsewhere.
#[track_caller]
fn down_to(app: &mut App, what: &str) {
    until(|| {
        let scene = app.scene();
        let there = scene.contains(&format!("\n{what} "));
        if !there {
            let card = rect_of(&scene, "setting card ");
            app.ask(&format!("wheel {} {} -2", card[0] + card[2] * 3 / 4, card[1] + card[3] / 2));
        }
        there
    });
}

/// The rows and columns the program of a Terminal is told, once it is told
/// the same twice and `wanted` likes it.
#[track_caller]
fn told(host: &Client, id: &str, wanted: impl Fn((u32, u32)) -> bool) -> (u32, u32) {
    let mut last = None;
    let mut size = None;
    until(|| {
        host.ok(&["write", id, "\r"]);
        std::thread::sleep(std::time::Duration::from_millis(50));
        let screen = host.ok(&["read", id]);
        last = std::mem::replace(&mut size, screen.lines().rfind(|row| !row.is_empty()).and_then(|row| row.split_once(' ')).and_then(|(rows, columns)| Some((rows.trim().parse().ok()?, columns.trim().parse().ok()?))));
        size.is_some_and(&wanted) && size == last
    });
    size.unwrap()
}

/// ⌘+ in a chat makes the chats' text larger and leaves the Terminal beside
/// it, and in the Terminal the other way round; each goes back by ⌘0 where
/// the keys are. The lines at the top of the Panes stay side by side.
#[test]
fn larger_text_is_of_what_has_the_keys_a_chat_or_a_terminal() {
    let host = Client::new();
    let id = play(&host, DONE);
    let out = host.command(&["open", "--", "sh", "-c", "while read x; do stty size; done"]).current_dir(host.0.join("Orbit")).output().unwrap();
    let beside = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    host.ok(&["join", &beside, &id, "right"]);
    host.ok(&["focus", &id]);
    let mut app = opened(&host);
    see(&mut app, &format!("\nheader {beside} "));
    let usual = point(&mut app, &id);
    let first = told(&host, &beside, |_| true);
    // The lines whole, and how high the buttons on the chat's stand: along
    // it they keep to the ends of its column.
    let lines = |app: &mut App| {
        let scene = app.scene();
        let whole = [&id, &beside].map(|id| rect_of(&scene, &format!("header {id} ")));
        let buttons = [format!("talk-more {id} "), format!("button {id}.close ")].map(|button| rect_of(&scene, &button)[1..].to_vec());
        (whole, buttons)
    };
    let at_first = lines(&mut app);
    app.ask("bigger");
    app.ask("bigger");
    is_large(&mut app, &id, usual, 16.);
    assert_eq!(lines(&mut app), at_first);
    assert_eq!(told(&host, &beside, |_| true), first);
    // The Terminal's turn: the chat stays as large as it is.
    app.click(&format!("pane {beside}"));
    see(&mut app, &format!("\npane-keys {beside} "));
    app.ask("bigger");
    let bigger = told(&host, &beside, |(rows, columns)| rows < first.0 && columns < first.1);
    is_large(&mut app, &id, usual, 16.);
    // And back, where the keys are: first the chat, then the Terminal.
    app.click("talk-composer");
    see(&mut app, &format!("\npane-keys {id} "));
    app.ask("actual-size");
    is_large(&mut app, &id, usual, 14.);
    assert_eq!(told(&host, &beside, |_| true), bigger);
    app.ask("smaller");
    is_large(&mut app, &id, usual, 13.);
    app.click(&format!("pane {beside}"));
    see(&mut app, &format!("\npane-keys {beside} "));
    app.ask("actual-size");
    told(&host, &beside, |size| size == first);
    is_large(&mut app, &id, usual, 13.);
    // None of it is written to the settings.
    assert!(!host.0.join("config/settings").exists());
}

/// The size Settings keep is that of every chat, at once as it is changed
/// there or in the file; ⌘+ goes on from it to the largest there is and
/// writes nothing. Appearance has the Terminals' beside its own name.
#[test]
fn the_chats_text_is_as_large_as_settings_say_and_ends_at_twenty() {
    let host = Client::new();
    set(&host, "chat-text-size = 14\n");
    let id = play(&host, DONE);
    let mut app = opened(&host);
    let file = || std::fs::read_to_string(host.0.join("config/settings")).unwrap();
    let usual = point(&mut app, &id);
    set(&host, "chat-text-size = 19\n");
    is_large(&mut app, &id, usual, 19.);
    app.ask("bigger");
    is_large(&mut app, &id, usual, 20.);
    app.ask("bigger");
    app.still();
    is_large(&mut app, &id, usual, 20.);
    assert_eq!(file(), "chat-text-size = 19\n");
    // Settings go on from what they keep, not from the window's.
    app.ask("settings chat");
    down_to(&mut app, "setting chat-larger");
    app.click("setting chat-larger");
    until(|| file() == "chat-text-size = 20\n");
    is_large(&mut app, &id, usual, 20.);
    app.click("setting chat-larger");
    app.click("setting chat-smaller");
    until(|| file() == "chat-text-size = 19\n");
    is_large(&mut app, &id, usual, 19.);
    // One there is not is said under its row, and the text stays.
    set(&host, "chat-text-size = 40\n");
    see(&mut app, "\nsetting-says text-size ");
    assert!(app.scene().contains("Line 1: chat-text-size is a whole number of points from 11 to 20"), "{}", app.scene());
    is_large(&mut app, &id, usual, 19.);
    app.ask("settings appearance");
    see(&mut app, "\nsetting-row terminal-text-size ");
    set(&host, "chat-text-size = 11\n");
    is_large(&mut app, &id, usual, 11.);
}

/// How the chats read is set beside how large they are: with each press the
/// lines, the words' contrast and the code of a chat that is open are others
/// at once.
#[test]
fn lines_contrast_and_code_of_the_chats_are_set_beside_the_texts_size() {
    let host = Client::new();
    set(&host, "chat-text-size = 14\n");
    play(&host, DONE);
    let mut app = opened(&host);
    // High enough for all of these rows at once.
    app.ask("resize 1400 1200");
    let file = || std::fs::read_to_string(host.0.join("config/settings")).unwrap();
    app.click("talk-fold i2");
    app.click("talk-step i4");
    see(&mut app, "\ntalk-box i4 ");
    let high = |app: &mut App, name: &str| rect_of(&app.scene(), &format!("{name} "))[3];
    let (words, code) = (high(&mut app, "talk-text i5"), high(&mut app, "talk-box i4"));
    app.ask("settings chat");
    down_to(&mut app, "setting chat-code-size-more");
    for (name, value) in [("chat-line-height", "1.6"), ("chat-contrast", "100%"), ("chat-code-size", "12.5")] {
        see(&mut app, &format!("\nsetting-row {} ", name.trim_start_matches("chat-")));
        assert!(app.scene().contains(value), "{value} of {name} in {}", app.scene());
    }
    app.click("setting chat-line-height-more");
    until(|| file().ends_with("\nchat-line-height = 1.7\n"));
    until(|| high(&mut app, "talk-text i5") > words);
    app.click("setting chat-line-height-less");
    until(|| file().ends_with("\nchat-line-height = 1.6\n"));
    until(|| high(&mut app, "talk-text i5") == words && high(&mut app, "talk-box i4") == code);
    app.click("setting chat-code-size-more");
    until(|| file().ends_with("\nchat-code-size = 13\n"));
    until(|| high(&mut app, "talk-box i4") > code);
    // As large as is usual beside the words it grows with them again.
    app.click("setting chat-code-size-less");
    until(|| file().ends_with("\nchat-code-size = automatic\n"));
    until(|| high(&mut app, "talk-box i4") == code);
    app.click("setting chat-contrast-less");
    until(|| file().ends_with("\nchat-contrast = 90\n"));
    see(&mut app, "90%");
    app.click("setting chat-code-font");
    see(&mut app, "Same as Terminal");
    send_key(&mut app, 0x35, 0);
    // One there is not is said under its row, and nothing changes.
    set(&host, "chat-text-size = 14\nchat-line-height = 9\n");
    app.ask("settings chat");
    see(&mut app, "\nsetting-says line-height ");
    assert!(app.scene().contains("chat-line-height is a number from 1.3 to 2.2"), "{}", app.scene());
    assert_eq!(high(&mut app, "talk-text i5"), words);
}

/// A press falls on what is drawn there at the smallest and the largest
/// size: a word of an answer, found where the scene says it stands, and the
/// message's field.
#[test]
fn a_press_falls_on_the_word_drawn_there_at_any_size() {
    for size in [11, 20] {
        let host = Client::new();
        set(&host, &format!("chat-text-size = {size}\n"));
        play(&host, DONE);
        let mut app = opened(&host);
        see(&mut app, "\ntalk-text i5 ");
        app.ask("commit alpha beta");
        until(|| composer(&mut app) == "alpha beta");
        for word in ["frames", "nothing", "dirty", "flag"] {
            app.ask("find");
            see(&mut app, "\nfind bar ");
            app.ask("select-all");
            app.ask(&format!("commit {word}"));
            see(&mut app, "\ntalk-found ");
            until(|| app.scene().lines().any(|line| line.starts_with("talk-find ") && line.contains(" 1 of 1 ")) || ["frames", "nothing", "dirty"].contains(&word));
            let [x, y, w, h] = rect_of(&app.scene(), "talk-found ");
            let (x, y) = (x + w / 2, y + h / 2);
            app.at_once(&[1, 2].map(|n| [format!("mouse down 0 {x} {y} {n}"), format!("mouse up 0 {x} {y} {n}")]).concat());
            assert_eq!(app.ask("copy").trim(), format!("ok {word}"), "at {size}");
        }
        // In the field the last letters are at its words' end.
        super::talking::stands(&mut app);
        let field = rect_of(&app.scene(), "talk-composer ");
        let y = field[1] + field[3] / 2;
        app.at_once(&[1, 2].map(|n| [format!("mouse down 0 {} {y} {n}", field[0] + 4), format!("mouse up 0 {} {y} {n}", field[0] + 4)]).concat());
        assert_eq!(app.ask("copy").trim(), "ok alpha", "at {size}");
        // The turn's steps open by a press on its line, where what was found
        // in them has not opened it already.
        if app.scene().contains("\ntalk-fold i2 ") {
            app.click("talk-fold i2");
        }
        see(&mut app, "\ntalk-step i4 ");
    }
}

/// At the largest size a table and a long diff stand in a Pane as narrow as
/// three beside each other leave one, and so do the field and its buttons.
#[test]
fn a_table_and_a_long_diff_stand_in_a_narrow_pane_at_the_largest_size() {
    const LONG: &str = "let frame = self.compose_every_pane_that_changed_since_the_last_one(&mut dirty, previous.clone());";
    const TABLE: &str = "| Pane | Before | After | What changed in it |\\n|---|---|---|---|\\n| `src/render.rs` | 412 ms | 38 ms | Skips the frames nothing changed in |";
    let host = Client::new();
    set(&host, "chat-text-size = 20\n");
    let script = DONE.replace("let mut dirty = false;", LONG).replace("See [the notes]", &format!("{TABLE}\\n\\nSee [the notes]"));
    let id = play(&host, &script);
    let mut app = opened(&host);
    app.click("talk-fold i2");
    app.click("talk-step i4");
    see(&mut app, "\ntalk-box i4 ");
    app.ask("resize 980 800");
    app.ask("command 19");
    until(|| app.scene().lines().filter(|line| line.starts_with("pane ")).count() == 2);
    app.ask("command 19");
    until(|| app.scene().lines().filter(|line| line.starts_with("pane ")).count() == 3);
    app.click("talk-composer");
    app.ask("commit not yet");
    until(|| composer(&mut app) == "not yet");
    let mut seen = std::collections::BTreeMap::new();
    let feed = rect_of(&app.scene(), &format!("talk-feed {id} "));
    // What was opened stays under the pointer: to the end from there.
    app.ask(&format!("wheel {} {} -200", feed[0] + feed[2] / 2, feed[1] + feed[3] / 2));
    until(|| app.scene().contains(" follow true "));
    // From the end of the conversation up to its start.
    for _ in 0..40 {
        app.still();
        let scene = app.scene();
        let names = ["talk-box i4 ", "talk-text i5 ", "talk-table-copy i5 ", "talk-changes i2 ", "talk-under i5/copy ", "talk-under i5/reply ", "talk-composer ", "talk-dock plus ", "talk-dock send "];
        seen.extend(names.into_iter().filter(|name| scene.contains(&format!("\n{name}"))).map(|name| (name, rect_of(&scene, name))));
        app.ask(&format!("wheel {} {} 3", feed[0] + feed[2] / 2, feed[1] + feed[3] / 2));
    }
    assert_eq!(seen.len(), 9, "{seen:?}");
    for (name, r) in &seen {
        assert!(r[0] >= feed[0] && r[0] + r[2] <= feed[0] + feed[2], "{name}{r:?} in {feed:?}");
    }
    let [plus, send] = ["talk-dock plus ", "talk-dock send "].map(|name| seen[name]);
    assert!(plus[0] + plus[2] <= send[0], "{seen:?}");
}

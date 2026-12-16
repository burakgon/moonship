//! The chat of `moonship chat`, drawn by the window in place of its
//! Terminal: its stream, turns that fold and open, text selected and copied
//! as it was written, keys that never reach the Terminal under it, and a
//! computer that is lost keeping what was seen. The agent is a script.
use super::*;

/// A conversation with one finished turn: steps, a diff and an answer in
/// Markdown.
const DONE: &str = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue","steer"],"form":"chat"}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Skip the frames nothing changed in","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":-80000,"ms":72000,"end":"done","files":4,"add":42,"del":7},{"id":"i3","kind":"step","turn":"i2","verb":"read","title":"Read","what":"src/render.rs","state":"done"},{"id":"i4","kind":"step","turn":"i2","verb":"edit","title":"Edited","what":"src/render.rs","state":"done","add":14,"del":3,"diff":"--- a/src/render.rs\n+++ b/src/render.rs\n@@ -114,3 +114,5 @@\n     pub fn draw(&mut self) -> Frame {\n+        let mut dirty = false;\n+        if !dirty { return self.last.clone(); }\n         let frame = self.compose();\n"},{"id":"i5","kind":"text","turn":"i2","text":"Idle frames cost **nothing** now. Each pane keeps a `dirty` flag.\n\nSee [the notes](https://example.com/notes)."}]}
"#;

fn play(host: &Client, script: &str) -> String {
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    let path = host.0.join("chat.jsonl");
    std::fs::write(&path, script).unwrap();
    let out = host
        .command(&["open", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--play", path.to_str().unwrap()])
        .current_dir(folder)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn open(host: &Client) -> App {
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app
}

#[test]
fn a_chat_reads_in_place_of_its_terminal_and_its_turns_open() {
    let host = Client::new();
    let id = play(&host, DONE);
    let mut app = open(&host);
    see(&mut app, "\ntalk-said i1 ");
    let scene = app.scene();
    // The finished turn folds to its time and its last words; what it
    // changed is a button.
    assert!(scene.contains("talk-fold i2 ") && scene.contains("Worked for 1 m 12 s"), "{scene}");
    assert!(scene.contains("\ntalk-text i5 ") && scene.contains("Idle frames cost nothing now. Each pane keeps a dirty flag."), "{scene}");
    assert!(scene.contains("\ntalk-changes i2 ") && scene.contains("4 files +42 −7"), "{scene}");
    assert!(!scene.contains("talk-step i3 "), "{scene}");
    app.click("talk-fold i2");
    see(&mut app, "\ntalk-fold-open i2 ");
    see(&mut app, "\ntalk-step i3 ");
    assert!(app.scene().contains("Edited src/render.rs +14 −3"));
    // A step opens to its diff, numbered as the file is.
    app.click("talk-step i4");
    see(&mut app, "\ntalk-box i4 ");
    assert!(app.scene().contains("115"), "{}", app.scene());
    app.click("talk-fold-open i2");
    see(&mut app, "\ntalk-fold i2 ");
    assert!(!app.scene().contains("talk-step i3 "));
    // The Terminal under it is not drawn over its words: the chat is.
    assert!(host.ok(&["layout"]).contains(&format!("chat {id} ")), "{}", host.ok(&["layout"]));
}

#[test]
fn keys_typed_over_a_chat_never_reach_the_terminal_under_it() {
    let host = Client::new();
    let id = play(&host, DONE);
    let mut app = open(&host);
    see(&mut app, "\ntalk-said i1 ");
    app.ask("commit hello from the keys");
    send_key(&mut app, 0x24, 0);
    app.ask("paste pasted words");
    std::thread::sleep(std::time::Duration::from_millis(600));
    let read = host.ok(&["chat", "read", &id]);
    assert!(!read.contains("hello from the keys") && !read.contains("pasted words"), "{read}");
    assert!(!host.ok(&["read", &id]).contains("hello from the keys"));
}

#[test]
fn a_selection_is_copied_as_it_was_written() {
    let host = Client::new();
    play(&host, DONE);
    let mut app = open(&host);
    see(&mut app, "\ntalk-text i5 ");
    let [x, y, w, h] = rect_of(&app.scene(), "talk-text i5 ");
    app.ask(&format!("mouse down 0 {} {}", x + 2, y + 12));
    app.ask(&format!("mouse drag 0 {} {}", x + w / 2, y + h / 2));
    app.ask(&format!("mouse up 0 {} {}", x + w - 2, y + h - 6));
    let copied = app.ask("copy");
    assert!(copied.contains("Idle frames cost **nothing** now. Each pane keeps a `dirty` flag."), "{copied}");
    // A link is a link, opened where links open.
    app.ask("select-all");
    let copied = app.ask("copy");
    assert!(copied.contains("Skip the frames nothing changed in") && copied.contains("[the notes](https://example.com/notes)"), "{copied}");
}

#[test]
fn a_chat_on_another_computer_keeps_what_was_seen_while_it_is_lost() {
    let pair = Pair::new();
    let id = play(&pair.there, DONE);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\ntalk-said i1 ");
    see(&mut app, "\ntalk-text i5 ");
    pause_bridge(&pair).disconnect();
    see(&mut app, "lost The connection to the chat was lost.");
    let scene = app.scene();
    assert!(scene.contains("\ntalk-said i1 ") && scene.contains("\ntalk-text i5 "), "{scene}");
    // Back again, it is told only what changed, and shows each item once.
    until(|| app.scene().contains("lost no"));
    pair.there.ok(&["chat", "send", &id, "Measure it"]);
    see(&mut app, "Measure it");
    let scene = app.scene();
    assert_eq!(scene.matches("\ntalk-said i1 ").count(), 1, "{scene}");
}

/// A conversation long enough to scroll, and a turn whose answer streams
/// for some seconds.
fn streaming() -> String {
    let mut lines = vec![r#"{"agent":"claude","name":"Claude Code"}"#.to_owned()];
    let mut set = vec![];
    for k in 0..12 {
        set.push(format!(r#"{{"id":"u{k}","kind":"user","text":"Question {k}","files":[],"state":"sent"}}"#));
        set.push(format!(r#"{{"id":"t{k}","kind":"turn","began":-60000,"ms":4000,"end":"done"}}"#));
        set.push(format!(r#"{{"id":"x{k}","kind":"text","turn":"t{k}","text":"Answer {k}: a paragraph long enough to wrap onto a second line in a narrower column, so that its height changes with the width of the window and of the panel beside it."}}"#));
    }
    lines.push(format!(r#"{{"after":0,"set":[{}]}}"#, set.join(",")));
    lines.push(r#"{"after":0,"set":[{"id":"u99","kind":"user","text":"Go on","files":[],"state":"sent"},{"id":"t99","kind":"turn","began":0},{"id":"x99","kind":"text","turn":"t99","text":"","open":true}]}"#.into());
    for k in 0..120 {
        lines.push(format!(r#"{{"after":60,"grow":{{"id":"x99","text":"Word {k} of the stream, "}}}}"#));
    }
    lines.join("\n") + "\n"
}

/// The first row that begins in the feed, and where.
fn first_in_view(app: &mut App) -> (String, i32) {
    let scene = app.scene();
    let top = rect_of(&scene, "talk-column ")[1];
    scene
        .lines()
        .filter(|l| l.starts_with("talk-") && !l.starts_with("talk-column") && !l.starts_with("talk-state") && !l.starts_with("talk-jump") && !l.starts_with("talks-held"))
        .filter_map(|l| {
            let w: Vec<&str> = l.split(' ').collect();
            let y: i32 = w[3].parse().ok()?;
            (y >= top).then(|| (format!("{} {}", w[0], w[1]), y))
        })
        .next()
        .unwrap_or_else(|| panic!("nothing in view: {scene}"))
}

#[test]
fn what_is_in_view_stays_while_the_panel_opens_and_the_window_narrows_as_an_answer_streams() {
    let host = Client::new();
    play(&host, &streaming());
    let mut app = open(&host);
    see(&mut app, "Word 3 of the stream");
    let [x, y, w, h] = rect_of(&app.scene(), "talk-column ");
    app.ask(&format!("wheel {} {} 12", x + w / 2, y + h / 3));
    see(&mut app, "follow false");
    let (row, at) = first_in_view(&mut app);
    for change in ["panel", "resize 1100 800", "panel"] {
        if change == "panel" {
            app.click("button panel");
        } else {
            app.ask(change);
        }
        std::thread::sleep(std::time::Duration::from_millis(400));
        let scene = app.scene();
        let line = scene.lines().find(|l| l.starts_with(&format!("{row} "))).unwrap_or_else(|| panic!("{row} left the view after {change}: {scene}"));
        let now: i32 = line.split(' ').nth(3).unwrap().parse().unwrap();
        assert!((now - at).abs() <= 2, "{row} moved from {at} to {now} after {change}");
    }
    assert!(app.scene().contains("follow false"));
}

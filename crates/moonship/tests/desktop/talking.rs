//! The chat of `moonship chat`, drawn by the window in place of its
//! Terminal: its stream, turns that fold and open, text selected and copied
//! as it was written, keys that never reach the Terminal under it, and a
//! computer that is lost keeping what was seen. The agent is a script.
use super::*;

/// A conversation with one finished turn: steps, a diff and an answer in
/// Markdown.
pub(super) const DONE: &str = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue","steer","compact","clear"],"form":"chat"}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Skip the frames nothing changed in","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":-80000,"ms":72000,"end":"done","files":4,"add":42,"del":7},{"id":"i3","kind":"step","turn":"i2","verb":"read","title":"Read","what":"src/render.rs","state":"done"},{"id":"i4","kind":"step","turn":"i2","verb":"edit","title":"Edited","what":"src/render.rs","state":"done","add":14,"del":3,"diff":"--- a/src/render.rs\n+++ b/src/render.rs\n@@ -114,3 +114,5 @@\n     pub fn draw(&mut self) -> Frame {\n+        let mut dirty = false;\n+        if !dirty { return self.last.clone(); }\n         let frame = self.compose();\n"},{"id":"i5","kind":"text","turn":"i2","text":"Idle frames cost **nothing** now. Each pane keeps a `dirty` flag.\n\nSee [the notes](https://example.com/notes)."}]}
"#;

pub(super) fn play(host: &Client, script: &str) -> String {
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    play_in(host, &folder, script)
}

/// The file a chat plays `script` from, each one of its own: the chat before it
/// may not have read its own yet.
pub(super) fn script_at(host: &Client, script: &str) -> std::path::PathBuf {
    let first = host.0.join("chat.jsonl");
    let path = std::iter::once(first).chain((2..).map(|n| host.0.join(format!("chat-{n}.jsonl")))).find(|path| !path.exists()).unwrap();
    std::fs::write(&path, script).unwrap();
    path
}

/// A conversation played from `script` in a chat of `folder`.
pub(super) fn play_in(host: &Client, folder: &std::path::Path, script: &str) -> String {
    let path = script_at(host, script);
    let out = host
        .command(&["open", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--play", path.to_str().unwrap()])
        .current_dir(folder)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

pub(super) fn open(host: &Client) -> App {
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

/// Turns of many steps are read back folded, each as it was asked and
/// answered: nothing of their steps stands between, and one that is opened
/// has them all.
#[test]
fn long_turns_are_read_back_folded_and_one_that_is_opened_has_all_its_steps() {
    let host = Client::new();
    let mut items = Vec::new();
    for turn in 1..=9 {
        items.push(format!(r#"{{"id":"u{turn}","kind":"user","text":"Ask {turn}","files":[],"state":"sent"}}"#));
        items.push(format!(r#"{{"id":"t{turn}","kind":"turn","began":-80000,"ms":72000,"end":"done"}}"#));
        items.extend((1..=230).map(|step| format!(r#"{{"id":"s{turn}-{step}","kind":"step","turn":"t{turn}","verb":"run","title":"Ran","what":"make part-{turn}-{step}","state":"done","exit":0}}"#)));
        items.push(format!(r#"{{"id":"d{turn}","kind":"text","turn":"t{turn}","text":"Answer {turn}."}}"#));
    }
    let script = format!("{{\"agent\":\"claude\",\"name\":\"Claude Code\"}}\n{{\"after\":0,\"set\":[{}]}}\n{{\"after\":0,\"end\":\"done\"}}\n", items.join(","));
    play(&host, &script);
    let mut app = open(&host);
    app.ask("resize 1200 900");
    see(&mut app, "\ntalk-said u9 ");
    let scene = app.scene();
    assert!(scene.contains("Worked for 1 m 12 s · 230 steps") && !scene.contains("talk-step"), "{scene}");
    // Back to the first message: every turn is one line, its question over
    // it and its answer under it.
    app.ask("wheel 900 400 20000");
    see(&mut app, "\ntalk-said u1 ");
    app.ask("wheel 900 400 20000");
    see(&mut app, "\ntalk-text d1 ");
    assert!(!app.scene().contains("talk-step"), "{}", app.scene());
    // Pressed, it has all its steps, though they are more than come at once.
    app.click("talk-fold t1");
    see(&mut app, "\ntalk-fold-open t1 ");
    see(&mut app, "\ntalk-step s1-1 ");
    app.click("talk-fold-open t1");
    see(&mut app, "\ntalk-text d1 ");
    // The last one, too, at the end of the conversation: its line stays under
    // the pointer though its steps come after the press.
    app.ask("wheel 900 400 -90000");
    see(&mut app, "\ntalk-fold t9 ");
    let place = |app: &mut App, name: &str| app.scene().lines().find_map(|line| line.strip_prefix(name)?.split(' ').nth(1)?.parse::<i32>().ok());
    let before = place(&mut app, "talk-fold t9 ");
    app.click("talk-fold t9");
    see(&mut app, "\ntalk-step s9-1 ");
    assert_eq!(place(&mut app, "talk-fold-open t9 "), before, "{}", app.scene());
    // What is looked for is found in a turn nobody opened.
    app.ask("command 8");
    see(&mut app, "find bar ");
    super::heard_by::type_in(&mut app, "part-5-77");
    see(&mut app, "\ntalk-step s5-77 ");
}

/// In a split a chat's head is its Pane's line, where the line over a
/// Terminal beside it is: its name, its "…", and the cross that closes the
/// Pane, which has the Pane's menu. What it reads starts under it, with
/// no other line over it.
#[test]
fn in_a_split_a_chats_head_is_its_panes_line() {
    let host = Client::new();
    let id = play(&host, DONE);
    let beside = terminal_in(&host, "Orbit", "Shell");
    host.ok(&["join", &beside, &id, "right"]);
    host.ok(&["focus", &id]);
    let mut app = open(&host);
    see(&mut app, "\ntalk-said i1 ");
    see(&mut app, &format!("\nheader {beside} "));
    let scene = app.scene();
    let (line, other) = (rect_of(&scene, &format!("header {id} ")), rect_of(&scene, &format!("header {beside} ")));
    // As high as the head, from where the Terminal's line starts.
    assert!(line[1] == other[1] && line[3] > other[3], "{scene}");
    let (head, more, cross, feed) = (
        rect_of(&scene, &format!("talk-head {id} ")),
        rect_of(&scene, &format!("talk-more {id} ")),
        rect_of(&scene, &format!("button {id}.close ")),
        rect_of(&scene, &format!("talk-feed {id} ")),
    );
    for part in [head, more, cross] {
        assert!(part[1] >= line[1] && part[1] + part[3] <= line[1] + line[3], "{part:?} {scene}");
    }
    assert!(head[0] + head[2] <= more[0] && more[0] + more[2] <= cross[0] && cross[0] + cross[2] <= line[0] + line[2], "{scene}");
    assert_eq!(feed[1], line[1] + line[3], "{scene}");
    // The cross is the Pane's: its menu is the Pane's.
    let menu = app.menu_of(&format!("button {id}.close"));
    let own: Vec<&str> = menu.iter().map(String::as_str).take_while(|row| *row != "Link").collect();
    assert!(own.contains(&"Move Back to Tabs") && own.last() == Some(&"Close"), "{menu:?}");
}

/// A chat zoomed out of a split keeps its head, under the line that says so
/// and leads back to both Panes; the find's card stands under that head.
#[test]
fn a_chat_zoomed_out_of_a_split_has_its_head_under_the_line_that_leads_back() {
    let host = Client::new();
    let id = play(&host, DONE);
    let beside = terminal_in(&host, "Orbit", "Shell");
    host.ok(&["join", &beside, &id, "right"]);
    host.ok(&["focus", &id]);
    let mut app = open(&host);
    see(&mut app, "\ntalk-said i1 ");
    see(&mut app, &format!("\nheader {beside} "));
    assert!(!app.scene().contains("\nzoomed "));
    app.ask("command 40");
    see(&mut app, &format!("\nzoomed {id} "));
    until(|| app.scene().contains(&format!("\ntalk-head {id} ")));
    let scene = app.scene();
    assert!(scene.contains(" Zoomed · 1 of 2 panes\n") && !scene.contains("\nheader "), "{scene}");
    let (line, head, feed) = (rect_of(&scene, &format!("zoomed {id} ")), rect_of(&scene, &format!("talk-head {id} ")), rect_of(&scene, &format!("talk-feed {id} ")));
    assert!(head[1] >= line[1] + line[3] && feed[1] >= head[1] + head[3], "{scene}");
    app.ask("command 8");
    see(&mut app, "\nfind bar ");
    let card = rect_of(&app.scene(), "find bar ");
    assert!(card[1] >= head[1] + head[3] && card[0] >= line[0] && card[0] + card[2] <= line[0] + line[2], "{card:?} {scene}");
    send_key(&mut app, 0x35, 0);
    app.click("button unzoom");
    see(&mut app, &format!("\nheader {beside} "));
    let scene = app.scene();
    assert!(!scene.contains("\nzoomed ") && scene.contains(&format!("\nheader {id} ")), "{scene}");
}

/// Two fingers, the wheel, a double click and the keys bring a large picture
/// closer where the pointer is, dragging moves it, and it is copied as a
/// picture: by its keys, its button, a right click, and one on its tile.
#[test]
fn a_large_picture_comes_closer_moves_and_is_copied() {
    let host = Client::new();
    play(&host, &format!(
        "{{\"agent\":\"claude\",\"name\":\"Claude Code\"}}\n{}",
        format_args!(r#"{{"after":0,"set":[{{"id":"u1","kind":"user","text":"Look at it","files":[],"state":"sent"}},{{"id":"t1","kind":"turn","began":-70000}},{}]}}"#,
            looked("one", "/tmp/Orbit/shots/first run.png", &[(800, 500), (600, 400)]))
    ));
    let mut app = open(&host);
    see(&mut app, "\ntalk-picture one/0 ");
    app.click("talk-picture one/0");
    see(&mut app, "\ntalk-look one/0 ");
    let look = |app: &mut App| rect_of(&app.scene(), "talk-look one/0 ");
    let whole @ [x, y, w, h] = look(&mut app);
    // What the fingers are over stays under them.
    let (px, py) = (x + w * 5 / 8, y + h * 3 / 8);
    app.ask(&format!("pinch {px} {py} 4"));
    see(&mut app, "\ntalk-look-closer ");
    let [x2, y2, w2, h2] = look(&mut app);
    assert!((w2 - 4 * w).abs() <= 4 && (h2 - 4 * h).abs() <= 4, "{}", app.scene());
    assert!((px - x2 - w2 * 5 / 8).abs() <= 4 && (py - y2 - h2 * 3 / 8).abs() <= 4, "{}", app.scene());
    // Dragged it goes along, and letting go closes nothing.
    let mouse = |app: &mut App, kind: &str, x: i32, y: i32, clicks: u8| app.ask(&format!("mouse {kind} 0 {x} {y} {clicks}"));
    mouse(&mut app, "down", px, py, 1);
    mouse(&mut app, "drag", px + 60, py + 30, 1);
    mouse(&mut app, "up", px + 60, py + 30, 1);
    assert_eq!(look(&mut app), [x2 + 60, y2 + 30, w2, h2]);
    // A wheel, the keys that make the text larger, and all of it again.
    app.ask(&format!("wheel {px} {py} 1"));
    let nearer = look(&mut app)[2];
    assert!(nearer > w2, "{}", app.scene());
    app.ask("smaller");
    assert!(look(&mut app)[2] < nearer, "{}", app.scene());
    app.ask("actual-size");
    assert!(look(&mut app) == whole && !app.scene().contains("\ntalk-look-closer "), "{}", app.scene());
    for closer in [true, false] {
        for (kind, clicks) in [("down", 1), ("up", 1), ("down", 2), ("up", 2)] {
            mouse(&mut app, kind, px, py, clicks);
        }
        assert_eq!(look(&mut app) != whole, closer, "{}", app.scene());
    }
    // Another begins whole.
    app.ask(&format!("pinch {px} {py} tap"));
    app.click("talk-look-button after");
    see(&mut app, "\ntalk-look one/1 ");
    assert!(!app.scene().contains("\ntalk-look-closer "), "{}", app.scene());
    // Copied by its keys or from its menu, it is pasted as a picture.
    app.ask("copy");
    see(&mut app, "\ntalk-look-copied");
    app.ask(&format!("mouse down 1 {px} {py}"));
    assert_eq!(app.menu(), ["Copy", "Open", "Mark Up", "Save…", "Copy Path"]);
    app.choose("Copy");
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    until(|| !app.scene().contains("\ntalk-look "));
    app.ask("paste-copied");
    see(&mut app, "\ntalk-dock mark-up-0 ");
    // And so is one from its tile, large or not.
    assert!(app.menu_of("talk-picture one/0").contains(&"Copy Picture".to_owned()), "{}", app.scene());
    app.choose("Copy Picture");
    app.ask("paste-copied");
    see(&mut app, "\ntalk-dock mark-up-1 ");
}

/// A picture large in a Pane of a split has a head of its own on the Pane's
/// line, whose cross closes the picture and not the Pane; what has no room
/// there is under its "…", with what is never in it.
#[test]
fn a_large_picture_in_a_split_has_its_own_head_and_its_cross_keeps_the_pane() {
    let host = Client::new();
    let id = play(&host, &format!(
        "{{\"agent\":\"claude\",\"name\":\"Claude Code\"}}\n{}",
        format_args!(r#"{{"after":0,"set":[{{"id":"u1","kind":"user","text":"Look at it","files":[],"state":"sent"}},{{"id":"t1","kind":"turn","began":-70000}},{}]}}"#,
            looked("one", "/tmp/Orbit/shots/the window on the test machine.png", &[(800, 500)]))
    ));
    let beside = terminal_in(&host, "Orbit", "Shell");
    host.ok(&["join", &beside, &id, "right"]);
    host.ok(&["focus", &id]);
    let mut app = open(&host);
    app.ask("resize 1700 900");
    see(&mut app, "\ntalk-picture one/0 ");
    see(&mut app, &format!("\nheader {beside} "));
    app.click("talk-picture one/0");
    see(&mut app, "\ntalk-look one/0 ");
    let scene = app.scene();
    let (line, other, look) = (rect_of(&scene, &format!("header {id} ")), rect_of(&scene, &format!("header {beside} ")), rect_of(&scene, "talk-look one/0 "));
    let (mark, close) = (rect_of(&scene, "talk-look-button mark-up "), rect_of(&scene, "talk-look-button close "));
    for part in [mark, close] {
        assert!(part[1] >= line[1] && part[1] + part[3] <= line[1] + line[3], "{part:?} {scene}");
    }
    assert!(mark[0] + mark[2] <= close[0] && close[0] + close[2] <= line[0] + line[2] && line[0] + line[2] <= other[0], "{scene}");
    assert!(look[1] >= line[1] + line[3] && look[0] >= line[0] && look[0] + look[2] <= line[0] + line[2], "{scene}");
    // No cross of the Pane's under its own.
    assert!(!scene.contains(&format!("\nbutton {id}.close ")), "{scene}");
    app.click("talk-look-button close");
    until(|| !app.scene().contains("\ntalk-look "));
    let scene = app.scene();
    assert!(scene.contains(&format!("\nheader {id} ")) && scene.contains(&format!("\nbutton {id}.close ")), "{scene}");
    // In a narrow one its name is kept, and both offers are under "…".
    app.ask("resize 1060 700");
    see(&mut app, "\ntalk-picture one/0 ");
    app.click("talk-picture one/0");
    see(&mut app, "\ntalk-look-button more ");
    assert!(!app.scene().contains("\ntalk-look-button mark-up "), "{}", app.scene());
    assert_eq!(app.menu_from("talk-look-button more"), ["Copy", "Open", "Mark Up", "Save…", "Copy Path"]);
    app.choose("Mark Up");
    // At once, or as soon as the picture has come.
    until(|| !app.scene().contains("\ntalk-look "));
    see(&mut app, "says \"Drag a box");
}

/// A letter half made of two keys does not stay behind in the chat's field
/// as a command or a press takes the keys elsewhere: nothing is typed there
/// any more, and what the second key makes is typed where the keys are.
#[test]
fn a_letter_half_made_goes_from_a_field_that_the_keys_leave() {
    let host = Client::new();
    let id = play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    let caret = format!("\ntalk-caret {id} ");
    see(&mut app, &caret);
    type_keys(&mut app, "Caf", std::time::Duration::ZERO);
    let picture = |app: &mut App| {
        app.still();
        let [x, y, width, height] = rect_of(&app.scene(), "talk-composer ").map(|n| n as usize);
        let frame = host.0.join("half-made.png");
        app.ask(&format!("frame {}", frame.display()));
        let (wide, _, pixels) = ::desktop::png::read(&frame).unwrap();
        (y..y + height).flat_map(|row| pixels[(row * wide + x) * 4..(row * wide + x + width) * 4].to_vec()).collect::<Vec<u8>>()
    };
    let into_the_chat = |app: &mut App| {
        let [x, y, width, height] = rect_of(&app.scene(), "talk-composer ");
        app.ask(&format!("click {} {}", x + width / 2, y + height / 2));
        see(app, &caret);
    };
    let left = |app: &mut App, open: &str| {
        see(app, open);
        until(|| !app.scene().contains(&caret));
    };
    // A press goes to the search over the files at the right, a command to
    // Find over the conversation.
    app.click("button files");
    see(&mut app, "\nexplorer find ");
    app.click("explorer find");
    left(&mut app, "\nexplorer done ");
    let before = picture(&mut app);
    for by_a_press in [false, true] {
        into_the_chat(&mut app);
        app.ask("mark 1 ´");
        key_that_began(&mut app);
        if by_a_press {
            app.click("explorer find");
            left(&mut app, "\nexplorer done ");
        } else {
            app.ask("command 8");
            left(&mut app, "\nfind bar ");
        }
        assert!(picture(&mut app) == before, "it stays behind, by a press: {by_a_press}\n{}", app.scene());
        assert_eq!(composer(&mut app), "Caf");
        app.ask("select-all");
        app.ask("key down e 0 c3a9 65 45");
        app.ask("select-all");
        assert_eq!(app.ask("copy").trim_end(), "ok é");
    }
}

/// Words are written on a picture with the keyboard, a letter of two keys as
/// any other: only what was pasted was.
#[test]
fn words_are_written_on_a_picture_with_the_keyboard() {
    let host = Client::new();
    play(&host, &format!(
        "{{\"agent\":\"claude\",\"name\":\"Claude Code\"}}\n{}",
        format_args!(r#"{{"after":0,"set":[{{"id":"u1","kind":"user","text":"Look at it","files":[],"state":"sent"}},{{"id":"t1","kind":"turn","began":-70000}},{}]}}"#,
            looked("one", "/tmp/Orbit/shots/first run.png", &[(800, 500)]))
    ));
    let mut app = open(&host);
    app.ask("resize 1300 900");
    app.ask("focus in");
    see(&mut app, "\ntalk-picture one/0 ");
    // Drawn once at its new size: until then the message's field takes a
    // press where it stood before, which is over the picture.
    app.ask(&format!("frame {}", host.0.join("resized.png").display()));
    app.click("talk-picture one/0");
    app.click("talk-look-button mark-up");
    see(&mut app, "says \"Drag a box");
    app.click("write-markup-words");
    app.click("write-markup");
    let words = |app: &mut App, what: &str| until(|| app.scene().lines().any(|line| line.starts_with("write-markup ") && line.contains(what)));
    words(&mut app, " typing \"\" ");
    let gap = std::time::Duration::ZERO;
    type_keys(&mut app, "A cafx", gap);
    send_key(&mut app, 0x33, 0);
    words(&mut app, " typing \"A caf\" ");
    // What is being made of two keys shows with them, and Esc in it is the
    // input method's, whose own window stands where they are written.
    app.ask("mark 1 ´");
    words(&mut app, " typing \"A caf´\" ");
    app.ask(&format!("frame {}", host.0.join("caret.png").display()));
    let caret: Vec<i32> = app.ask("text-cursor").split_whitespace().skip(1).map(|n| n.parse().unwrap()).collect();
    let [x, y, width, height] = app.place_of("write-markup");
    assert!((x + width / 2..x + width).contains(&caret[0]) && (y + height / 3..y + height * 2 / 3).contains(&caret[1]), "{caret:?} {}", app.scene());
    send_key(&mut app, 0x35, 0);
    app.ask("key down e 0 c3a9 65 45");
    words(&mut app, " typing \"A café\" ");
    type_keys(&mut app, " here", gap);
    send_key(&mut app, 0x24, 0);
    words(&mut app, " marks 1 ");
    assert!(!app.scene().contains(" typing "), "{}", app.scene());
    app.click("write-markup-done");
    until(|| !app.scene().contains("\nwrite-markup "));
    see(&mut app, "first run");
}

/// From a button of the window straight onto a chat, as a quick hand goes:
/// the window's own parts know where the pointer is over a chat too, so
/// what it left is not lit there any more and says nothing.
#[test]
fn a_button_the_pointer_left_for_a_chat_says_nothing_more() {
    let host = Client::new();
    let id = play(&host, DONE);
    let mut app = open(&host);
    see(&mut app, "\ntalk-said i1 ");
    let point = |app: &mut App, what: &str| {
        let [x, y, w, h] = rect_of(&app.scene(), what);
        app.ask(&format!("mouse move 0 {} {}", x + w / 2, y + h / 2));
        app.ask("tip").trim().to_owned()
    };
    assert_ne!(point(&mut app, "button sidebar "), "ok");
    assert_eq!(point(&mut app, &format!("talk-feed {id} ")), "ok");
}

#[test]
fn keys_typed_over_a_chat_go_to_its_composer_and_never_to_the_terminal_under_it() {
    let host = Client::new();
    let id = play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    app.ask("paste pasted words, ");
    app.ask("commit hello from the keys");
    assert_eq!(composer(&mut app), "pasted words, hello from the keys");
    send_key(&mut app, 0x24, 0);
    until(|| host.ok(&["chat", "read", &id, "--json"]).contains("pasted words, hello from the keys"));
    // Sent by the window: what the Terminal's own line sends is signed by it.
    let read = host.ok(&["chat", "read", &id, "--json"]);
    let sent = read.lines().find(|l| l.contains("hello from the keys")).unwrap();
    assert!(!sent.contains(r#""by":"Terminal"#), "{sent}");
    assert_eq!(read.matches("hello from the keys").count(), 1, "{read}");
}

/// One caret in the window: with the keys in the message of a commit, in the
/// files or in the search over the chat, the chat's field shows none, and
/// what an input method offers stands at the field that is written in.
#[test]
fn a_chats_field_has_no_caret_while_the_panel_or_a_search_over_it_has_the_keys() {
    let host = Client::new();
    // A file that is in no commit has a message to be written.
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("notes.txt"), "one\n").unwrap();
    super::shipping::git_in(&folder, &host.0, &["init", "-q"]);
    let id = play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    let caret = format!("\ntalk-caret {id} ");
    see(&mut app, &caret);
    let at = |app: &mut App| -> [i32; 2] {
        app.ask(&format!("frame {}", host.0.join("caret.png").display()));
        let told: Vec<i32> = app.ask("text-cursor").split_whitespace().skip(1).map(|n| n.parse().unwrap()).collect();
        [told[0], told[1]]
    };
    let inside = |[x, y]: [i32; 2], r: [i32; 4]| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3];
    // The message of a commit, and the chat again by a press on it.
    see(&mut app, "\nship message ");
    app.click("ship message");
    until(|| !app.scene().contains(&caret));
    let field = rect_of(&app.scene(), "ship message ");
    let told = at(&mut app);
    assert!(inside(told, field), "{told:?} {field:?}");
    let press = |app: &mut App| {
        let [x, y, width, height] = rect_of(&app.scene(), "talk-composer ");
        app.ask(&format!("click {} {}", x + width / 2, y + height / 2));
    };
    press(&mut app);
    see(&mut app, &caret);
    // The search over the files, and out of it.
    app.click("button files");
    see(&mut app, "\nexplorer find ");
    until(|| app.scene().contains(&caret));
    app.click("explorer find");
    see(&mut app, "\nexplorer done ");
    until(|| !app.scene().contains(&caret));
    let (field, told) = (rect_of(&app.scene(), "explorer find "), at(&mut app));
    assert!(inside(told, field), "{told:?} {field:?}");
    press(&mut app);
    see(&mut app, &caret);
    // Find over the conversation itself.
    app.menu_from(&format!("talk-more {id}"));
    app.choose("Find…");
    see(&mut app, "\nfind bar ");
    until(|| !app.scene().contains(&caret));
    let (field, told) = (rect_of(&app.scene(), "find bar "), at(&mut app));
    assert!(inside(told, field), "{told:?} {field:?}");
    send_key(&mut app, 0x35, 0);
    see(&mut app, &caret);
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

/// As in every text on both systems: a double click takes the word, which a
/// drag makes longer by whole words, and a triple click the line.
#[test]
fn a_double_click_selects_a_word_of_an_answer_and_a_triple_click_its_line() {
    const LINE: &str = "Idle frames cost **nothing** now. Each pane keeps a `dirty` flag.";
    let host = Client::new();
    play(&host, DONE);
    let mut app = open(&host);
    see(&mut app, "\ntalk-text i5 ");
    let [x, y, w, _] = rect_of(&app.scene(), "talk-text i5 ");
    let press = |app: &mut App, clicks: usize| {
        for n in 1..=clicks {
            app.ask(&format!("mouse down 0 {} {} {n}", x + 6, y + 12));
            app.ask(&format!("mouse up 0 {} {} {n}", x + 6, y + 12));
        }
    };
    press(&mut app, 2);
    assert_eq!(app.ask("copy").trim(), "ok Idle");
    press(&mut app, 3);
    assert_eq!(app.ask("copy").trim(), format!("ok {LINE}"));
    // Held, the second press goes on by words, back over the first too.
    app.ask(&format!("mouse down 0 {} {} 2", x + 6, y + 12));
    let mut ends = std::collections::BTreeSet::new();
    for step in 1..=12 {
        app.ask(&format!("mouse drag 0 {} {}", x + w * step / 24, y + 12));
        let copied = app.ask("copy").trim().trim_start_matches("ok ").to_owned();
        let rest = LINE.strip_prefix(copied.as_str()).unwrap_or_else(|| panic!("{copied}"));
        assert!(!rest.starts_with(char::is_alphanumeric), "{copied} | {rest}");
        ends.insert(copied.len());
    }
    assert!(ends.len() > 2, "{ends:?}");
    app.ask(&format!("mouse drag 0 {} {}", x + 6, y + 12));
    app.ask(&format!("mouse up 0 {} {}", x + 6, y + 12));
    assert_eq!(app.ask("copy").trim(), "ok Idle");
}

/// What is chosen in an answer stays on its words as rows come and go over
/// them and the column gets another width, also while the pointer is held.
#[test]
fn what_is_chosen_in_an_answer_stays_on_its_words_as_what_is_around_them_changes() {
    const TEXT: &str = "The first thing every frame does is to ask each pane whether anything of it changed since the last one, and where nothing did it hands back what it drew before. So a window at rest costs nothing, and one in which a pane scrolls costs only that pane.";
    let host = Client::new();
    play(&host, &DONE.replace("Idle frames cost **nothing** now. Each pane keeps a `dirty` flag.", TEXT));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-text i5 ");
    let [x, y, ..] = rect_of(&app.scene(), "talk-text i5 ");
    let twice = |x: i32, y: i32| ["down 1", "up 1", "down 2", "up 2"].map(|press| press.split_once(' ').unwrap()).map(|(kind, n)| format!("mouse {kind} 0 {x} {y} {n}"));
    app.at_once(&twice(x + 200, y + 56));
    let word = app.ask("copy").trim().trim_start_matches("ok ").to_owned();
    assert!(word.len() > 2 && TEXT.split([' ', ',', '.']).any(|other| other == word), "{word}");
    let stays = |app: &mut App, after: &str| {
        app.still();
        assert_eq!(app.ask("copy").trim(), format!("ok {word}"), "{after}");
    };
    app.click("talk-fold i2");
    see(&mut app, "\ntalk-step i3 ");
    stays(&mut app, "its turn's steps opened");
    app.ask("command 79");
    stays(&mut app, "the panel went or came");
    app.ask("resize 900 800");
    stays(&mut app, "a narrower window");
    app.ask("resize 1280 800");
    app.ask("command 79");
    app.click("talk-fold-open i2");
    until(|| !app.scene().contains("\ntalk-step i3 "));
    stays(&mut app, "all as before");
    // Held as the panel comes, it goes on from the word it took.
    let held = twice(x + 200, y + 56);
    app.at_once(&held[..3]);
    app.ask("command 79");
    app.still();
    let [x, y, ..] = rect_of(&app.scene(), "talk-text i5 ");
    app.at_once(&[format!("mouse drag 0 {} {}", x + 2, y + 12), format!("mouse up 0 {} {}", x + 2, y + 12)]);
    let copied = app.ask("copy").trim().trim_start_matches("ok ").to_owned();
    assert!(TEXT.starts_with(&copied) && copied.ends_with(&word), "{copied} | {word}");
}

/// Every word of an answer is copied as it is written, on every line the
/// column breaks and whatever letters stand before it: the window cut a
/// letter of two bytes in half there and was gone.
#[test]
fn a_word_of_an_answer_is_copied_whole_whatever_letters_stand_before_it() {
    const TEXT: &str = "Boştaki kareler artık hiçbir şeye mal olmuyor — her bölme kendi değişikliğini tutuyor ve değişmeyen bölme önceki çizimini geri veriyor. **Değişmeyen** bölme `önceki` çizimini geri veriyor, ötekiler olduğu gibi kalıyor.";
    const CODE: &str = "```go\\nfunc main() {\\n\\tfmt.Println(ığüşöç, değişmeyen)\\n\\tşu := ığüşöç\\n}\\n```";
    let host = Client::new();
    play(&host, &DONE.replace("Idle frames cost **nothing** now. Each pane keeps a `dirty` flag.", &format!("{TEXT}\\n\\n{CODE}")));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-text i5 ");
    let [x, y, w, h] = rect_of(&app.scene(), "talk-text i5 ");
    let shown = format!("{TEXT} func main fmt.Println ığüşöç değişmeyen şu See the notes");
    let words: Vec<&str> = shown.split(|c: char| !c.is_alphanumeric() && c != '.').map(|word| word.trim_matches('.')).collect();
    let mut taken = std::collections::BTreeSet::new();
    for down in (12..h).step_by(22) {
        for along in (8..w).step_by(60) {
            let (x, y) = (x + along, y + down);
            app.at_once(&[1, 2].map(|n| [format!("mouse down 0 {x} {y} {n}"), format!("mouse up 0 {x} {y} {n}")]).concat());
            let copied = app.ask("copy").trim().trim_start_matches("ok").trim().to_owned();
            if copied.contains(char::is_alphanumeric) {
                taken.insert(copied);
            }
        }
    }
    let others: Vec<&String> = taken.iter().filter(|word| !words.contains(&word.as_str())).collect();
    assert!(others.is_empty(), "{others:?} of {words:?}");
    for word in ["değişikliğini", "Değişmeyen", "önceki", "ığüşöç", "şu"] {
        assert!(taken.contains(word), "{word} of {taken:?}");
    }
}

/// Waits until a chat's place stands: the panel beside it opens a moment later and makes it narrower.
pub(super) fn stands(app: &mut App) {
    see(app, "\nship empty ");
    let mut before = [0; 4];
    until(|| {
        std::thread::sleep(std::time::Duration::from_millis(80));
        let now = rect_of(&app.scene(), "talk-composer ");
        std::mem::replace(&mut before, now) == now
    });
}

/// What was chosen last is what is copied and what is typed over, whether it
/// stands in the conversation or in the message's field: the field's words
/// were copied though words of an answer had been chosen after them, and
/// Select All took the whole conversation though the field had been pressed.
/// On Linux Control and C copied nothing of an answer.
#[test]
fn what_was_chosen_last_is_copied_of_an_answer_and_of_the_message() {
    const LINE: &str = "Idle frames cost **nothing** now. Each pane keeps a `dirty` flag.";
    let host = Client::new();
    play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-text i5 ");
    stands(&mut app);
    let words = |app: &mut App| {
        let [x, y, ..] = rect_of(&app.scene(), "talk-text i5 ");
        let (x, y) = (x + 1, y + 12);
        app.at_once(&[format!("mouse down 0 {x} {y}"), format!("mouse drag 0 {} {y}", x + 220), format!("mouse up 0 {} {y}", x + 220)]);
    };
    app.ask("commit alpha beta");
    app.ask("command 21");
    assert_eq!(app.ask("copy").trim(), "ok alpha beta");
    words(&mut app);
    let copied = app.ask("copy").trim().trim_start_matches("ok ").to_owned();
    assert!(copied.len() > 12 && LINE.starts_with(&copied), "{copied}");
    // A press in the field: all is the field's again.
    let [x, y, _, height] = rect_of(&app.scene(), "talk-composer ");
    let (x, y) = (x + 2, y + height / 2);
    app.at_once(&[format!("mouse down 0 {x} {y}"), format!("mouse up 0 {x} {y}")]);
    app.ask("command 21");
    assert_eq!(app.ask("copy").trim(), "ok alpha beta");
    // Nothing of it is typed over once other words are chosen.
    words(&mut app);
    type_keys(&mut app, "!", std::time::Duration::from_millis(20));
    until(|| composer(&mut app) == "alpha beta!");
    if cfg!(target_os = "linux") {
        const CONTROL: usize = 1 << 18;
        words(&mut app);
        press(&mut app, 0x08, CONTROL, ["\x03", "c", "C"]);
        assert_eq!(app.ask("pasteboard").trim(), format!("ok {copied}"));
        // Chosen still; with the field empty, all is the conversation.
        assert_eq!(app.ask("copy").trim(), format!("ok {copied}"));
        send_key(&mut app, 0x77, 0);
        app.ask("command 21");
        send_key(&mut app, 0x33, 0);
        until(|| composer(&mut app).is_empty());
        press(&mut app, 0x00, CONTROL, ["\x01", "a", "A"]);
        press(&mut app, 0x08, CONTROL, ["\x03", "c", "C"]);
        let all = app.ask("pasteboard");
        assert!(all.starts_with("ok Skip the frames nothing changed in") && all.contains(LINE), "{all}");
    }
}

/// A pointer held from the middle of a chat is followed where it leaves it,
/// over the Sidebar, the panel and the message's field, and what is pressed
/// after it was let go there is pressed.
#[test]
fn what_is_chosen_in_a_chat_goes_on_beside_it_and_the_next_press_is_taken() {
    const LINE: &str = "Idle frames cost **nothing** now. Each pane keeps a `dirty` flag.";
    let host = Client::new();
    play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-text i5 ");
    let [x, y, ..] = rect_of(&app.scene(), "talk-text i5 ");
    let y = y + 12;
    let hold = |app: &mut App, from: (i32, i32), to: (i32, i32)| {
        app.at_once(&[format!("mouse down 0 {} {}", from.0, from.1), format!("mouse drag 0 {} {}", to.0, to.1), format!("mouse up 0 {} {}", to.0, to.1)]);
    };
    // The button beside what was asked copies that.
    let pressed = |app: &mut App| {
        let asked = |app: &mut App| app.ask("pasteboard").starts_with("ok Skip the frames nothing changed in");
        assert!(!asked(app));
        let (x, y) = app.center_of("talk-under i1/copy");
        app.at_once(&[format!("mouse down 0 {x} {y}"), format!("mouse up 0 {x} {y}")]);
        until(|| asked(app));
    };
    hold(&mut app, (x + 300, y), (40, y));
    let copied = app.ask("copy").trim().trim_start_matches("ok ").to_owned();
    assert!(copied.len() > 12 && LINE.starts_with(&copied), "{copied}");
    pressed(&mut app);
    let right = rect_of(&app.scene(), "panel right ")[0] + 300;
    hold(&mut app, (x + 1, y), (right, y));
    assert_eq!(app.ask("copy").trim(), format!("ok {LINE}"));
    pressed(&mut app);
    app.ask("commit alpha beta");
    until(|| composer(&mut app) == "alpha beta");
    // Where the field is, is known once it was drawn.
    see(&mut app, "\ntalk-dock plus ");
    let [left, top, width, height] = rect_of(&app.scene(), "talk-composer ");
    let middle = top + height / 2;
    hold(&mut app, (x + 1, y), (left + width / 2, middle));
    assert!(app.ask("copy").starts_with("ok Idle frames cost"), "{}", app.ask("copy"));
    pressed(&mut app);
    for (from, to) in [(left + width / 2, 40), (left + 2, right)] {
        hold(&mut app, (from, middle), (to, middle));
        assert_eq!(app.ask("copy").trim(), "ok alpha beta", "{from} to {to}");
        pressed(&mut app);
    }
}

/// What a turn came to, what a step ran and what one said are copied by a
/// button beside each, as they were written, and the button says so for a
/// moment. How full the conversation is stands beside Send, where the agent
/// tells it.
#[test]
fn an_answer_a_command_and_what_was_said_are_copied_by_the_buttons_beside_them() {
    let host = Client::new();
    let full = r#","context":{"used":84000,"of":1000000}}}"#;
    play(&host, &DONE.replacen("}}\n", &format!("{full}\n"), 1).replace(r#""verb":"read","title":"Read","what":"src/render.rs""#, r#""verb":"run","title":"Ran","what":"cargo test --workspace""#));
    let mut app = open(&host);
    see(&mut app, "\ntalk-foot i5 ");
    let pasted = |app: &mut App| app.ask("pasteboard").trim().to_owned();
    // Beside what the turn changed, on one line with it: Copy, and Reply
    // after it.
    let scene = app.scene();
    let ([_, y, _, h], [foot, at, w, high]) = (rect_of(&scene, "talk-changes i2 "), rect_of(&scene, "talk-foot i5 "));
    assert!(y == at && h == high && foot > rect_of(&scene, "talk-changes i2 ")[0] + rect_of(&scene, "talk-changes i2 ")[2] && w < 300, "{scene}");
    assert!(rect_of(&scene, "talk-under i5/copy ")[0] < rect_of(&scene, "talk-under i5/reply ")[0], "{scene}");
    app.click("talk-under i5/copy");
    until(|| pasted(&mut app).contains("Idle frames cost **nothing** now. Each pane keeps a `dirty` flag."));
    assert!(pasted(&mut app).contains("[the notes](https://example.com/notes)"), "{}", pasted(&mut app));
    // One's own words, left of them, once the pointer is there.
    let [x, y, _, h] = rect_of(&app.scene(), "talk-said i1 ");
    let scale = f64::from(h) / 39.;
    let beside = |x: i32, y: i32| format!("{} {}", x - (18. * scale) as i32, y + (19. * scale) as i32);
    app.ask(&format!("mouse move 0 {}", beside(x, y)));
    app.ask(&format!("click {}", beside(x, y)));
    until(|| pasted(&mut app) == "ok Skip the frames nothing changed in");
    // A command as its line shows it, after it; the step stays closed.
    app.click("talk-fold i2");
    see(&mut app, "\ntalk-step i3 ");
    let [x, y, w, h] = rect_of(&app.scene(), "talk-step i3 ");
    let mut found = None;
    for step in 0..w / 4 {
        let (at, mid) = (x + step * 4, y + h / 2);
        app.ask(&format!("mouse move 0 {at} {mid}"));
        if app.scene().contains("\ntalk-copies i3") {
            found = Some((at, mid));
            break;
        }
    }
    let (at, mid) = found.expect("a button after the command");
    assert!(at > x + w / 12 && at < x + w / 2, "{at} in {x} {w}");
    app.ask(&format!("click {at} {mid}"));
    until(|| pasted(&mut app) == "ok cargo test --workspace");
    assert!(!app.scene().contains("talk-box i3"), "{}", app.scene());
    // How full it is.
    assert!(app.scene().contains("talk-dock room ") && app.scene().contains("84K of 1M tokens · 8%"), "{}", app.scene());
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
pub(super) fn first_in_view(app: &mut App) -> (String, i32) {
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

/// A turn that works, until it is stopped.
pub(super) const RUNNING: &str = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue","steer"],"form":"chat","options":[{"id":"model","name":"Model","value":"opus","shown":"Opus 5.5","choices":[{"id":"opus","name":"Opus 5.5"},{"id":"sonnet","name":"Sonnet 5"}]},{"id":"mode","name":"Mode","value":"default","shown":"Ask before edits","choices":[{"id":"default","name":"Ask before edits"},{"id":"plan","name":"Plan first"}]}]}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Go on with the bench","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":0},{"id":"i3","kind":"step","turn":"i2","verb":"run","title":"Running","what":"cargo bench","state":"doing"}]}
{"after":60000,"set":[{"id":"i4","kind":"text","turn":"i2","text":"Done."}]}
"#;

/// A key as a keyboard sends it: its code, what is held, and what it types
/// with them, alone and with Shift.
pub(super) fn press(app: &mut App, code: u16, held: usize, typed: [&str; 3]) {
    for line in pressed(code, held, typed) {
        app.ask(&line);
    }
}

/// The lines of such a key, down and up.
fn pressed(code: u16, held: usize, typed: [&str; 3]) -> [String; 2] {
    let hex = |s: &str| if s.is_empty() { "-".to_owned() } else { s.bytes().map(|b| format!("{b:02x}")).collect() };
    let [a, b, c] = typed.map(hex);
    ["down", "up"].map(|kind| format!("key {kind} {code:x} {held:x} {a} {b} {c}"))
}

pub(super) const COMMAND: usize = 1 << 20;
pub(super) const SHIFT: usize = 1 << 17;
pub(super) const OPTION: usize = 1 << 19;
pub(super) const CONTROL: usize = 1 << 18;
/// ⌘ as the field takes it on this system: Ctrl on Linux.
const PRIMARY: usize = if cfg!(target_os = "linux") { CONTROL } else { COMMAND };

pub(super) fn composer(app: &mut App) -> String {
    let scene = app.scene();
    written(&scene).unwrap_or_else(|| panic!("no composer: {scene}"))
}

/// What the field of the chat in front holds, where one is drawn.
pub(super) fn written(scene: &str) -> Option<String> {
    let line = scene.lines().find(|l| l.starts_with("talk-composer "))?;
    // The control channel writes a backslash twice.
    Some(line.splitn(7, ' ').nth(6).unwrap_or_default().replace("\\\\", "\\"))
}

/// What the line over the field says of a message that waits for its files.
pub(super) fn waits_for(scene: &str) -> Option<String> {
    let line = scene.lines().find(|l| l.starts_with("talk-notice ") && l.contains(" once | "))?;
    Some(line.split_once(" once | ")?.1.to_owned())
}

#[test]
fn return_sends_into_the_turn_and_command_return_puts_it_in_the_queue() {
    let host = Client::new();
    let id = play(&host, RUNNING);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-step i3 ");
    app.ask("commit Measure it too");
    assert_eq!(composer(&mut app), "Measure it too");
    press(&mut app, 0x24, 0, ["\r", "\r", "\r"]);
    see(&mut app, "Measure it too");
    assert_eq!(composer(&mut app), "");
    until(|| host.ok(&["chat", "read", &id, "--json"]).contains(r#""text":"Measure it too""#));
    // ⌘Return: after the turn, in the queue, with a way out of it.
    app.ask("commit Then the changelog");
    press(&mut app, 0x24, COMMAND, ["\r", "\r", "\r"]);
    see(&mut app, "\ntalk-dock queued-");
    let read = host.ok(&["chat", "read", &id, "--json"]);
    assert!(read.contains(r#""text":"Then the changelog""#) && read.contains(r#""state":"waiting""#), "{read}");
    let scene = app.scene();
    let unqueue = scene.lines().find(|l| l.starts_with("talk-dock unqueue-")).unwrap().split(' ').nth(1).unwrap().to_owned();
    app.click(&format!("talk-dock {unqueue}"));
    until(|| !app.scene().contains("talk-dock queued-"));
    until(|| !host.ok(&["chat", "read", &id, "--json"]).contains("Then the changelog"));
}

#[test]
fn command_return_in_an_empty_field_sends_the_first_waiting_message_now_and_shift_command_return_is_left_to_zoom_pane() {
    let host = Client::new();
    let id = play(&host, RUNNING);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-step i3 ");
    // As the owner's keyboard sends it.
    app.ask("layout com.apple.keylayout.Turkish-QWERTY-PC");
    for words in ["Then the changelog", "And the old numbers"] {
        app.ask(&format!("commit {words}"));
        press(&mut app, 0x24, COMMAND, ["\r"; 3]);
        until(|| host.ok(&["chat", "read", &id, "--json"]).contains(&format!(r#""text":"{words}""#)));
    }
    let line_of = |words: &str| host.ok(&["chat", "read", &id, "--json"]).lines().find(|l| l.contains(words)).unwrap_or_default().to_owned();
    // ⇧⌘Return is Zoom Pane's: the field takes nothing of it.
    assert_eq!(composer(&mut app), "");
    press(&mut app, 0x24, COMMAND | SHIFT, ["\r"; 3]);
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert!(line_of("Then the changelog").contains(r#""state":"waiting""#), "{}", line_of("Then the changelog"));
    // ⌘Return with nothing written: the first waiting message goes now.
    press(&mut app, 0x24, COMMAND, ["\r"; 3]);
    until(|| !line_of("Then the changelog").contains(r#""state":"waiting""#));
    assert!(line_of("And the old numbers").contains(r#""state":"waiting""#), "{}", line_of("And the old numbers"));
}

/// The rects of the messages that wait, in the order they go, by their ids.
fn waiting(app: &mut App) -> Vec<(String, [i32; 4])> {
    app.scene()
        .lines()
        .filter_map(|l| l.strip_prefix("talk-waiting "))
        .map(|rest| {
            let words: Vec<&str> = rest.split(' ').collect();
            (words[0].to_owned(), [1, 2, 3, 4].map(|n| words[n].parse().unwrap()))
        })
        .collect()
}

/// Holds the chat's own program, a script, until this goes.
fn hold_the_chat(host: &Client) -> Vec<PausedBridge> {
    let found = Command::new("pgrep").args(["-f", &format!("chat --play {}", host.0.join("chat.jsonl").display())]).output().unwrap();
    let pids: Vec<String> = String::from_utf8(found.stdout).unwrap().lines().map(str::to_owned).collect();
    assert!(!pids.is_empty() && Command::new("kill").arg("-STOP").args(&pids).status().unwrap().success());
    pids.into_iter().map(|pid| PausedBridge(Some(pid))).collect()
}

/// Option and Up is for what waits before it goes from message to message:
/// in an empty field it takes the last one up, and there it moves it up the
/// queue. It went to the messages alone, whatever waited.
#[test]
fn option_and_up_take_the_last_waiting_message_up_and_move_it_in_the_queue() {
    let host = Client::new();
    let id = play(&host, RUNNING);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-step i3 ");
    // Their words, without who sent them.
    let order = |app: &mut App| app.scene().lines().filter_map(|l| l.strip_prefix("talk-waiting ")).map(|rest| rest.rsplit(": ").next().unwrap().to_owned()).collect::<Vec<_>>();
    for words in ["Then the changelog", "And the old numbers"] {
        host.ok(&["chat", "give", &id, words]);
    }
    until(|| order(&mut app) == ["Then the changelog", "And the old numbers"]);
    press(&mut app, 0x7e, OPTION, ["\u{f700}"; 3]);
    until(|| composer(&mut app) == "And the old numbers" && order(&mut app) == ["Then the changelog"]);
    press(&mut app, 0x7e, OPTION, ["\u{f700}"; 3]);
    press(&mut app, 0x24, 0, ["\r"; 3]);
    // It waits where it was until the chat has answered.
    until(|| order(&mut app) == ["And the old numbers", "Then the changelog"] && composer(&mut app).is_empty());
}

/// A waiting message that had gone to the agent as Edit was pressed: what
/// stood in the field before is there again, and what was written of the
/// change until then stays before it. It was thrown away.
#[test]
fn what_was_written_of_a_change_that_came_too_late_stays() {
    for writes in [true, false] {
        let host = Client::new();
        let id = play(&host, RUNNING);
        let mut app = open(&host);
        app.ask("focus in");
        see(&mut app, "\ntalk-step i3 ");
        host.ok(&["chat", "give", &id, "Then the changelog"]);
        until(|| waiting(&mut app).len() == 1);
        let first = waiting(&mut app)[0].0.clone();
        app.ask("commit For later");
        until(|| composer(&mut app) == "For later");
        let held = hold_the_chat(&host);
        app.click(&format!("talk-dock send-now-{first}"));
        app.click(&format!("talk-dock edit-{first}"));
        until(|| composer(&mut app) == "Then the changelog");
        if writes {
            type_keys(&mut app, " and its dates", std::time::Duration::from_millis(10));
            until(|| composer(&mut app) == "Then the changelog and its dates");
        }
        drop(held);
        see(&mut app, "It went to the agent before it could be edited.");
        let field = composer(&mut app);
        if writes {
            assert!(field.starts_with("Then the changelog and its dates") && field.ends_with("For later"), "{field}");
        } else {
            assert_eq!(field, "For later");
        }
        until(|| waiting(&mut app).is_empty());
    }
}

/// A double click on Send Again sends the message once more, and not twice,
/// in the place of the one that did not go. Edit puts another's words in the
/// field, as Option-Up does, and Dismiss takes one from the chat: a double
/// click takes no more than one.
#[test]
fn a_message_not_sent_goes_again_once_or_is_taken_up_or_put_away() {
    let host = Client::new();
    let script = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue","steer"],"form":"chat"}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Measure it","files":[],"state":"failed"},{"id":"i2","kind":"user","text":"Say how long","files":[],"state":"failed"},{"id":"i3","kind":"user","text":"Leave this","files":[],"state":"unsure"},{"id":"i4","kind":"user","text":"And that","files":[],"state":"failed"},{"id":"i5","kind":"user","text":"Change this","files":[],"state":"failed"}]}
"#;
    let id = play(&host, script);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-unsent i5/edit ");
    press(&mut app, 0x7e, OPTION, ["\u{f700}"; 3]);
    until(|| written(&app.scene()).as_deref() == Some("Change this") && !app.scene().contains("\ntalk-said i5 "));
    std::thread::sleep(std::time::Duration::from_millis(500));
    let twice = |app: &mut App, what: &str| {
        let (x, y) = app.center_of(what);
        for clicks in [1, 2] {
            app.ask(&format!("mouse down 0 {x} {y} {clicks}"));
            app.ask(&format!("mouse up 0 {x} {y} {clicks}"));
        }
    };
    twice(&mut app, "talk-unsent i4/dismiss");
    until(|| !app.scene().contains("\ntalk-said i4 "));
    std::thread::sleep(std::time::Duration::from_millis(500));
    twice(&mut app, "talk-unsent i1/send-again");
    until(|| !app.scene().contains("\ntalk-said i1 "));
    std::thread::sleep(std::time::Duration::from_millis(500));
    let read = host.ok(&["chat", "read", &id, "--json"]);
    let said = |words: &str| read.matches(&format!(r#""text":"{words}""#)).count();
    assert_eq!(["Measure it", "Say how long", "Leave this", "And that", "Change this"].map(said), [1, 1, 1, 0, 0], "{read}");
}

/// A folder dropped on a chat has its path written in the field, as in a new
/// workspace's words: it did nothing. What cannot be read is named.
#[test]
fn a_folder_dropped_on_a_chat_has_its_path_written() {
    let host = Client::new();
    let id = play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    until(|| rect_of(&app.scene(), "talk-column ")[2] > 0);
    let [x, y, w, h] = rect_of(&app.scene(), "talk-column ");
    let folder = host.0.join("Orbit");
    app.ask(&format!("drop {} {}\tfile:{}", x + w / 2, y + h / 2, folder.display()));
    // As one thing with its name: the agent reads where it is.
    until(|| composer(&mut app).trim_end() == format!("@{}", folder.display()));
    let named = format!(" Orbit | @{}", folder.display());
    until(|| app.scene().lines().any(|line| line.starts_with("field-thing folder ") && line.ends_with(&named)));
    app.ask(&format!("drop {} {}\tfile:{}", x + w / 2, y + h / 2, host.0.join("gone.txt").display()));
    see(&mut app, &format!("\ntalk-warning {id} 0 0 0 0 gone.txt could not be read, and does not go with the message."));
    assert!(!app.scene().contains(" | files "), "{}", app.scene());
}

/// What waits stands at the conversation's end, under its last row and over
/// the field, in the order it goes. The next to go says what can be done
/// with it; another says so only while the pointer is over it, beside it,
/// and nothing moves for that.
#[test]
fn waiting_messages_stand_at_the_conversations_end_in_the_order_they_go() {
    let host = Client::new();
    let id = play(&host, RUNNING);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-step i3 ");
    for words in ["Then the changelog", "And the old numbers"] {
        app.ask(&format!("commit {words}"));
        press(&mut app, 0x24, COMMAND, ["\r"; 3]);
        until(|| host.ok(&["chat", "read", &id, "--json"]).contains(&format!(r#""text":"{words}""#)));
    }
    until(|| waiting(&mut app).len() == 2);
    let (scene, rows) = (app.scene(), waiting(&mut app));
    let ((first, one), (second, two)) = (rows[0].clone(), rows[1].clone());
    let says = |id: &str, words: &str| scene.lines().any(|l| l.starts_with(&format!("talk-waiting {id} ")) && l.ends_with(words));
    assert!(says(&first, "Then the changelog") && says(&second, "And the old numbers"), "{scene}");
    // In the conversation, under its last row, one under the other, over
    // the field.
    let (feed, step, field) = (rect_of(&scene, "talk-feed "), rect_of(&scene, "talk-step i3 "), rect_of(&scene, "talk-composer "));
    assert!(step[1] + step[3] <= one[1] && one[1] + one[3] <= two[1] && two[1] + two[3] <= (feed[1] + feed[3]).min(field[1]), "{scene}");
    // The next to go says what can be done with it, the other not.
    for act in ["send-now", "edit", "unqueue"] {
        assert!(scene.contains(&format!("\ntalk-dock {act}-{first} ")) && !scene.contains(&format!("\ntalk-dock {act}-{second} ")), "{scene}");
    }
    // The pointer over the other: it does, at its left, and nothing moves.
    let [x, y, w, h] = two;
    app.ask(&format!("mouse move 0 {} {}", x + w / 2, y + h / 2));
    see(&mut app, &format!("\ntalk-dock unqueue-{second} "));
    let [left, top, wide, high] = rect_of(&app.scene(), &format!("talk-dock unqueue-{second} "));
    assert!(left + wide <= x && top >= y && top + high <= y + h, "{}", app.scene());
    assert_eq!(waiting(&mut app), rows);
}

/// A message that waits and says more than its line has room for has an
/// arrow: it opens where it stands, up to eight rows of it, and the same
/// press closes it. Nothing is taken out of what waits for that.
#[test]
fn a_long_message_that_waits_is_read_where_it_stands() {
    let host = Client::new();
    let id = play(&host, RUNNING);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-step i3 ");
    let words = (1..=12).map(|n| format!("Line {n} of what comes next")).collect::<Vec<_>>().join("\n");
    for words in ["Then the changelog", &words] {
        host.ok(&["chat", "give", &id, words]);
    }
    until(|| waiting(&mut app).len() == 2);
    // A press just as one comes to its place is not for it.
    std::thread::sleep(std::time::Duration::from_millis(500));
    let rows = waiting(&mut app);
    let ((short, _), (long, line)) = (rows[0].clone(), rows[1].clone());
    let arrow = format!("talk-dock whole-{long} ");
    let scene = app.scene();
    assert!(!scene.contains(&format!("\ntalk-dock whole-{short} ")), "{scene}");
    let at = rect_of(&scene, &arrow);
    app.click(arrow.trim());
    until(|| waiting(&mut app)[1].1[3] > 4 * line[3]);
    let scene = app.scene();
    assert!(scene.lines().any(|l| l.starts_with(&arrow) && l.ends_with(" open")), "{scene}");
    let now = rect_of(&scene, &arrow);
    assert!((now[0] - at[0]).abs() <= 1 && (now[1] - at[1]).abs() <= 1, "{at:?} {now:?}");
    app.click(arrow.trim());
    until(|| waiting(&mut app) == rows);
    assert!(!app.scene().contains("\nwrite-editing "), "{}", app.scene());
}

/// One click takes one message out of those that wait, however quickly it
/// comes twice, and Undo over the field, or Command-Z in it, puts it back in
/// its place. What was held is held again, all of it, and goes nowhere.
#[test]
fn what_was_taken_out_of_what_waits_is_put_back_by_undo() {
    let host = Client::new();
    let id = play(&host, RUNNING);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-step i3 ");
    let all = ["Then the changelog", "And the old numbers", "Then the docs"];
    for words in all {
        app.ask(&format!("commit {words}"));
        press(&mut app, 0x24, COMMAND, ["\r"; 3]);
        until(|| host.ok(&["chat", "read", &id, "--json"]).contains(&format!(r#""text":"{words}""#)));
    }
    let order = |app: &mut App| app.scene().lines().filter_map(|l| l.strip_prefix("talk-waiting ")).map(|rest| rest.splitn(6, ' ').nth(5).unwrap().to_owned()).collect::<Vec<_>>();
    until(|| order(&mut app) == all);
    std::thread::sleep(std::time::Duration::from_millis(500));
    let first = waiting(&mut app)[0].0.clone();
    let (x, y) = app.center_of(&format!("talk-dock unqueue-{first}"));
    for clicks in [1, 2] {
        app.ask(&format!("mouse down 0 {x} {y} {clicks}"));
        app.ask(&format!("mouse up 0 {x} {y} {clicks}"));
    }
    see(&mut app, " undo | Not sent: “Then the changelog”");
    std::thread::sleep(std::time::Duration::from_millis(500));
    // Words written since and deleted come back first.
    app.ask("commit Or");
    press(&mut app, 0x00, COMMAND, ["a"; 3]);
    press(&mut app, 0x33, 0, ["\u{7f}"; 3]);
    until(|| composer(&mut app).is_empty());
    let undo = |app: &mut App| press(app, 0x06, COMMAND, ["z"; 3]);
    undo(&mut app);
    until(|| composer(&mut app) == "Or");
    undo(&mut app);
    until(|| composer(&mut app).is_empty());
    assert_eq!(order(&mut app), all[1..]);
    undo(&mut app);
    until(|| order(&mut app) == all);
    assert!(!app.scene().contains(" undo | "), "{}", app.scene());
    // Nor is one for a Stop that has just taken the place of Send.
    std::thread::sleep(std::time::Duration::from_millis(800));
    app.click("talk-dock stop");
    see(&mut app, "\ntalk-dock clear-all ");
    app.click("talk-dock clear-all");
    see(&mut app, " undo | 3 messages not sent.");
    until(|| waiting(&mut app).is_empty() && !app.scene().contains("\ntalk-dock go "));
    app.click("talk-dock undo");
    until(|| order(&mut app) == all);
    see(&mut app, " held | Paused since you stopped it. 3 waiting.");
    assert_eq!(host.ok(&["chat", "read", &id, "--json"]).matches(r#""state":"waiting""#).count(), 3);
}

/// Words a part of Moonship gives are not the person's: while they wait
/// their row in the queue names who sent them, and once they go a note
/// over them says so, as a scheduled task's words do; `moonship chat read`
/// says it the same.
#[test]
fn words_a_part_gives_say_who_sent_them_in_their_row_and_over_them_once_they_go() {
    let host = Client::new();
    let id = play(&host, RUNNING);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-step i3 ");
    let words = "Checks failed on pull request #12.\nThe test on Linux failed.";
    let given = host.ok(&["chat", "give", &id, "--by", "Pull requests", words]);
    let item = given.strip_prefix("waiting ").and_then(|rest| rest.split(' ').next()).unwrap_or_else(|| panic!("{given}")).to_owned();
    let row = format!("\ntalk-dock queued-{item} ");
    see(&mut app, &row);
    let scene = app.scene();
    let line = scene.lines().find(|l| l.starts_with(&row[1..])).unwrap_or_default();
    assert!(line.ends_with(" Pull requests: Checks failed on pull request #12."), "{line}");
    let read = host.ok(&["chat", "read", &id]);
    assert!(read.contains("› Pull requests: Checks failed on pull request #12."), "{read}");
    // Sent now by the person: they are drawn as Moonship's, with the line
    // that says whose they are over them, never as the person's bubble.
    press(&mut app, 0x24, COMMAND, ["\r"; 3]);
    see(&mut app, &format!("\ntalk-step {item} "));
    see(&mut app, &format!("\ntalk-text {item} "));
    let scene = app.scene();
    let at = |prefix: &str| scene.lines().find(|l| l.starts_with(prefix)).map(|l| (l.split(' ').nth(3).and_then(|y| y.parse::<i32>().ok()).unwrap_or_default(), l.to_owned())).unwrap_or_default();
    let (head, words) = (at(&format!("talk-step {item} ")), at(&format!("talk-text {item} ")));
    assert!(head.1.ends_with(" Moonship · Pull requests") && head.0 < words.0, "{head:?} {words:?}");
    assert!(words.1.contains(" Checks failed on pull request #12.") && !scene.contains(&format!("\ntalk-said {item} ")), "{scene}");
    let read = host.ok(&["chat", "read", &id]);
    let (mark, words) = (read.find("! Pull requests sent this."), read.find("› Checks failed on pull request #12."));
    assert!(mark.is_some() && mark < words, "{read}");
}

#[test]
fn escape_stops_the_turn_and_up_brings_back_what_was_said() {
    let host = Client::new();
    let id = play(&host, RUNNING);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-dock stop ");
    press(&mut app, 0x35, 0, ["\u{1b}", "\u{1b}", "\u{1b}"]);
    // The chat itself says it, not only its row.
    until(|| app.scene().lines().any(|l| l.starts_with("talk-fold-open i2 ") && l.contains("Stopped")));
    until(|| !app.scene().contains("talk-dock stop "));
    until(|| host.ok(&["chat", "read", &id]).contains("Stopped"));
    press(&mut app, 0x7e, 0, ["\u{f700}"; 3]);
    assert_eq!(composer(&mut app), "Go on with the bench");
    press(&mut app, 0x7d, 0, ["\u{f701}"; 3]);
    assert_eq!(composer(&mut app), "");
}

/// While the agent works, words in the field leave Stop where it stands,
/// beside what Return and ⌘Return do with them; Esc stops the turn with
/// them written, and they stay.
#[test]
fn stop_and_escape_stop_the_turn_while_words_stand_in_the_field_and_the_words_stay() {
    let host = Client::new();
    let id = play(&host, RUNNING);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-dock stop ");
    app.ask("commit Keep these words");
    see(&mut app, "\ntalk-dock other ");
    let scene = app.scene();
    let said = |name: &str| scene.lines().find(|l| l.starts_with(&format!("talk-dock {name} "))).map(|l| l.splitn(7, ' ').nth(6).unwrap_or_default().to_owned());
    assert_eq!((said("stop"), said("other"), said("send")), (Some(String::new()), Some("Queue".to_owned()), Some("Send Now".to_owned())), "{scene}");
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    until(|| app.scene().lines().any(|l| l.starts_with("talk-fold-open i2 ") && l.contains("Stopped")));
    until(|| host.ok(&["chat", "read", &id]).contains("Stopped"));
    assert_eq!(composer(&mut app), "Keep these words");
}

/// A turn at work with to-dos, a sub-agent and a command in the background.
const BUSY: &str = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue","steer"],"form":"chat"}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Keep the query string and run the suite","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":0},{"id":"i3","kind":"step","turn":"i2","verb":"agent","title":"Asking a sub-agent","what":"Survey the tests that log in","state":"doing"},{"id":"i4","kind":"step","turn":"i2","verb":"run","title":"Running","what":"cargo test --workspace","state":"doing","background":true,"stop":true},{"id":"i5","kind":"plan","turn":"i2","steps":[{"text":"Read the redirect","state":"done"},{"text":"Keep the query string","state":"doing"},{"text":"Run the suite","state":"todo"}]}]}
{"after":60000,"set":[{"id":"i6","kind":"text","turn":"i2","text":"Done."}]}
"#;

/// Over the field stands one row at most: what goes on, while something
/// does. Everything else of the field is in it; and a chat at rest has
/// nothing over it.
#[test]
fn over_the_field_stands_one_row_at_most_and_none_while_the_chat_rests() {
    let over = |scene: &str| -> Vec<(String, [i32; 4])> {
        let field = rect_of(scene, "talk-composer ");
        let waits = ["queued-", "unqueue-", "edit-", "send-now-", "send-all ", "more-queued "];
        scene
            .lines()
            .filter(|l| l.starts_with("talk-line-") || l.starts_with("talk-dock ") && !waits.iter().any(|w| l["talk-dock ".len()..].starts_with(w)))
            .map(|l| (l.split(' ').take(2).collect::<Vec<_>>().join(" "), [2, 3, 4, 5].map(|n| l.split(' ').nth(n).unwrap().parse::<i32>().unwrap())))
            .filter(|(_, r)| r[1] < field[1])
            .collect()
    };
    let host = Client::new();
    play(&host, BUSY);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-line-todos ");
    see(&mut app, "\ntalk-step i4 ");
    let scene = app.scene();
    assert!(!scene.contains("\ntalk-line-work "), "its rows in sight say what goes on: {scene}");
    let (rows, field) = (over(&scene), rect_of(&scene, "talk-composer "));
    assert!(rows.iter().all(|(name, r)| name.starts_with("talk-line-") && r[1] == rows[0].1[1] && r[1] + r[3] <= field[1]), "{rows:?}\n{scene}");
    // At rest, once its conversation is read, nothing.
    let host = Client::new();
    play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-text i5 ");
    until(|| !app.scene().contains("\ntalk-line-reading "));
    let scene = app.scene();
    assert!(over(&scene).is_empty(), "{:?}\n{scene}", over(&scene));
}

/// The list of what the agent does opens over its row, which stays where it
/// is, and takes room of the conversation instead of covering it. It goes on
/// with the agent, and Escape, which is the turn's, does not fold it.
#[test]
fn the_agents_list_opens_in_place_and_goes_on_with_the_agent() {
    let host = Client::new();
    let done = BUSY.replace(r#""after":60000,"set":["#, r#""after":4000,"set":[{"id":"i5","kind":"plan","turn":"i2","steps":[{"text":"Read the redirect","state":"done"},{"text":"Keep the query string","state":"done"},{"text":"Run the suite","state":"doing"}]},"#);
    play(&host, &done);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-line-todos ");
    let line = |app: &mut App, name: &str| app.scene().lines().find_map(|line| line.strip_prefix(name)).map(|line| line.split_once(' ').unwrap().1.to_owned()).unwrap_or_default();
    let place = |line: &str| -> Vec<i32> { line.split(' ').take(4).map(|n| n.parse().unwrap()).collect() };
    let row = line(&mut app, "talk-line-todos ");
    assert!(row.contains(" Keep the query string ") && row.ends_with(" 1/3"), "{row}");
    app.ask("command 266");
    see(&mut app, "\ntalk-todos ");
    let (open, list) = (line(&mut app, "talk-line-todos "), line(&mut app, "talk-todos "));
    assert_eq!(place(&open), place(&row));
    assert!(open.ends_with(" 1/3 open") && place(&list)[1] + place(&list)[3] <= place(&row)[1], "{open}\n{list}");
    // What stands last in the conversation is over the list, not under it.
    let last = line(&mut app, "talk-step ");
    assert!(place(&last)[1] + place(&last)[3] <= place(&list)[1], "{last}\n{list}");
    until(|| app.scene().lines().any(|line| line.starts_with("talk-todo ") && line.ends_with(" Done Keep the query string")));
    until(|| line(&mut app, "talk-line-todos ").ends_with(" 2/3 open"));
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    until(|| line(&mut app, "talk-fold-open ").contains("Stopped"));
    assert!(line(&mut app, "talk-line-todos ").ends_with(" 2/3 open"));
    app.ask("command 266");
    until(|| !app.scene().contains("\ntalk-todos "));
}

/// The chat's "…" finds in it, holds what can be done with the conversation,
/// and the steps shown and the agent's panels as menus of their own; the
/// find card it opens stands under the head, never over its controls.
#[test]
fn the_chats_more_menu_finds_and_holds_the_steps_and_the_agents_panels() {
    let host = Client::new();
    play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-text i5 ");
    let chat = app.scene().lines().find_map(|l| l.strip_prefix("talk-more ")).and_then(|l| l.split(' ').next()).unwrap_or_default().to_owned();
    let (menu, scene) = (app.menu_from(&format!("talk-more {chat}")), app.scene());
    assert!(menu.first().is_some_and(|row| row == "Find…") && ["Compact", "New Conversation"].iter().all(|row| menu.iter().any(|m| m == row)), "{menu:?}");
    let subs: Vec<&str> = scene.lines().filter_map(|l| l.strip_prefix("context-heading ")).map(|l| l.splitn(6, ' ').nth(5).unwrap_or_default()).collect();
    assert!(subs.starts_with(&["Steps", "Width", "Text Size"]) && subs[3..].iter().all(|sub| *sub == "Agent"), "{scene}");
    app.choose("Find…");
    see(&mut app, "\nfind bar ");
    let (more, card) = (rect_of(&app.scene(), "talk-more "), rect_of(&app.scene(), "find bar "));
    assert!(card[1] >= more[1] + more[3], "{}", app.scene());
}

/// How wide the column of the chats is and how large their words are can be
/// chosen in the chat itself, where one sees it.
#[test]
fn the_chats_more_menu_makes_its_column_wider_and_its_words_larger() {
    let host = Client::new();
    play(&host, DONE);
    let mut app = open(&host);
    app.ask("resize 1700 900");
    app.ask("focus in");
    see(&mut app, "\ntalk-text i5 ");
    let chat = app.scene().lines().find_map(|l| l.strip_prefix("talk-more ")).and_then(|l| l.split(' ').next()).unwrap_or_default().to_owned();
    let choose = |app: &mut App, of: &str, row: &str| {
        stands(app);
        app.menu_from(&format!("talk-more {chat}"));
        for row in [of, row] {
            let is = |line: &&str| (line.starts_with("menu-row ") || line.starts_with("sub-menu-row ")) && (line.ends_with(&format!(" {row}")) || line.contains(&format!(" {row} | ")));
            until(|| app.scene().lines().any(|line| is(&line)));
            let scene = app.scene();
            let place: Vec<i32> = scene.lines().find(is).unwrap().split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
            app.ask(&format!("click {} {} 0", place[0] + place[2] / 2, place[1] + place[3] / 2));
        }
        until(|| !app.scene().contains("\nmenu-row "));
    };
    let wide = |app: &mut App| rect_of(&app.scene(), "talk-composer ")[2];
    let high = |app: &mut App| rect_of(&app.scene(), "talk-text i5 ")[3];
    let (narrow, small) = (wide(&mut app), high(&mut app));
    choose(&mut app, "Width", "Wide");
    until(|| wide(&mut app) > narrow);
    // Every other chat is as wide from then on, as by the settings.
    until(|| std::fs::read_to_string(host.0.join("config/settings")).unwrap_or_default().contains("chat-width = wide\n"));
    choose(&mut app, "Text Size", "Bigger");
    until(|| high(&mut app) > small);
    choose(&mut app, "Text Size", "Actual Size");
    until(|| high(&mut app) == small);
}

#[test]
fn a_draft_stays_with_its_chat_when_the_window_closes() {
    let host = Client::new();
    play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("commit half a thought, ");
    app.ask("commit then more");
    assert_eq!(composer(&mut app), "half a thought, then more");
    drop(app);
    let mut app = open(&host);
    see(&mut app, "\ntalk-composer ");
    let deadline = patience();
    while composer(&mut app) != "half a thought, then more" {
        assert!(std::time::Instant::now() < deadline, "the draft is {:?}", composer(&mut app));
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// A conversation that can go back to its message, in its project.
const BACK: &str = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue","steer","rewind"],"form":"chat"}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Make it faster","key":"k1","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":-8000,"ms":6000,"end":"done"},{"id":"i3","kind":"text","turn":"i2","text":"It is faster."}]}
"#;

/// Going back puts the field's words aside first, by write's road: where
/// they cannot be, nothing goes back and the field says why. Nothing is
/// half done (0.29).
#[test]
fn going_back_with_words_that_cannot_be_put_aside_takes_nothing_back() {
    use std::os::unix::fs::PermissionsExt;
    let host = Client::new();
    // The list of drafts put aside cannot be written: its folder is shut,
    // or, where shutting does not hold, a file stands in its place.
    let parked = host.0.join("state/parked");
    std::fs::create_dir_all(&parked).unwrap();
    std::fs::set_permissions(&parked, std::fs::Permissions::from_mode(0o500)).unwrap();
    if std::fs::write(parked.join("probe"), "").is_ok() {
        std::fs::remove_dir_all(&parked).unwrap();
        std::fs::write(&parked, "").unwrap();
    }
    let id = play(&host, BACK);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "
talk-said i1 ");
    app.ask("commit half a thought");
    assert_eq!(composer(&mut app), "half a thought");
    let read = || host.ok(&["chat", "read", &id, "--json"]);
    let before = read();
    let edit = |app: &mut App| {
        let [x, y, w, h] = rect_of(&app.scene(), "talk-said i1 ");
        app.ask(&format!("mouse move 0 {} {}", x + w / 2, y + h / 2));
        see(app, "
talk-under i1/edit ");
        app.click("talk-under i1/edit");
        see(app, "
takeback keep ");
        app.click("takeback keep");
    };
    edit(&mut app);
    see(&mut app, "talk-warning 1 0 0 0 0 The words in the field could not be put aside, so nothing was taken back.");
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(read().matches(r#""kind":"#).count(), before.matches(r#""kind":"#).count(), "{}", read());
    assert!(read().contains("It is faster."), "{}", read());
    assert_eq!(composer(&mut app), "half a thought");
    // Once they can be put aside: aside, back, and the message in the field.
    if parked.is_dir() {
        std::fs::set_permissions(&parked, std::fs::Permissions::from_mode(0o700)).unwrap();
    } else {
        std::fs::remove_file(&parked).unwrap();
    }
    edit(&mut app);
    until(|| written(&app.scene()).as_deref() == Some("Make it faster"));
    until(|| !read().contains("It is faster."));
    let kept: Vec<_> = std::fs::read_dir(&parked).unwrap().filter_map(Result::ok).map(|e| std::fs::read_to_string(e.path()).unwrap_or_default()).collect();
    assert!(kept.iter().any(|list| list.contains("half a thought")), "{kept:?}");
}

/// Words put aside for a going back that the chat's program then refuses
/// come back into the field: a refusal at any step leaves all as it was.
#[test]
fn words_put_aside_for_a_going_back_that_is_refused_come_back_into_the_field() {
    let host = Client::new();
    // The second message never went to the agent as one with a key: the
    // chat's program refuses to go back to it.
    let script = BACK.replace(
        r#""text":"It is faster."}]}"#,
        r#""text":"It is faster."},{"id":"i4","kind":"user","text":"Then the cache","files":[],"state":"sent"},{"id":"i5","kind":"turn","began":-4000,"ms":2000,"end":"done"},{"id":"i6","kind":"text","turn":"i5","text":"Cached."}]}"#,
    );
    // It is told that one without a key can be gone back to as well.
    let script = script.replace(r#""rewind"]"#, r#""rewind","typed"]"#);
    assert!(script.contains("Cached.") && script.contains(r#""typed""#));
    let id = play(&host, &script);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-said i4 ");
    app.ask("commit half a thought");
    let read = || host.ok(&["chat", "read", &id, "--json"]);
    let before = read();
    let [x, y, w, h] = rect_of(&app.scene(), "talk-said i4 ");
    app.ask(&format!("mouse move 0 {} {}", x + w / 2, y + h / 2));
    see(&mut app, "\ntalk-under i4/edit ");
    app.click("talk-under i4/edit");
    see(&mut app, "\ntakeback keep ");
    app.click("takeback keep");
    see(&mut app, "talk-warning 1 0 0 0 0 That message did not go to the agent.");
    until(|| written(&app.scene()).as_deref() == Some("half a thought"));
    assert_eq!(read().matches(r#""kind":"#).count(), before.matches(r#""kind":"#).count(), "{}", read());
    // Taken up again: the project's list holds none of it.
    let parked = host.0.join("state/parked");
    let kept: Vec<_> = std::fs::read_dir(&parked).map(|d| d.filter_map(Result::ok).map(|e| std::fs::read_to_string(e.path()).unwrap_or_default()).collect()).unwrap_or_default();
    assert!(!kept.iter().any(|list| list.contains("half a thought")), "{kept:?}");
}

/// A phone that reaches the chat of `terminal` and tells it a draft, if
/// any, by a key of its own (the program answers a key it had again as it
/// did): the last draft the chat's program told it, and the answer.
fn phone(host: &Client, terminal: &str, tells: Option<(&str, &str)>) -> (Option<String>, Option<String>) {
    use std::io::{BufRead, Write};
    let mut relay = host.command(&["chat", "connect", terminal]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let out = std::io::BufReader::new(relay.stdout.take().unwrap());
    let (tell, lines) = std::sync::mpsc::channel();
    std::thread::spawn(move || out.lines().map_while(Result::ok).try_for_each(|line| tell.send(line)));
    let mut input = relay.stdin.take().unwrap();
    let _ = writeln!(input, r#"{{"hello":1,"app":"test","last":1}}"#);
    // What it was told up to its first part's end, then its draft's answer.
    let (mut told, mut answer, mut ready) = (None, None, false);
    while let Ok(line) = lines.recv_timeout(PATIENCE) {
        if line.contains(r#""draft":{"#) {
            told = Some(line);
        } else if !ready && line.starts_with(r#"{"ready":true"#) {
            ready = true;
            let Some((key, text)) = tells else { break };
            let _ = writeln!(input, r#"{{"key":"{key}","do":"draft","text":"{text}"}}"#);
        } else if tells.is_some_and(|(key, _)| line.contains(&format!(r#""re":"{key}""#))) {
            answer = Some(line);
            break;
        }
    }
    drop(input);
    let _ = relay.kill();
    let _ = relay.wait();
    (told, answer)
}

/// What another device leaves in the field of a chat names files on the
/// chat's computer. One named by its place on this computer is neither shown
/// nor read, and nothing of it goes to the chat's computer, nor once the
/// draft was put aside and is taken up again: who can write a draft there
/// could ask for any file of who opens the chat.
#[test]
fn a_draft_of_another_device_takes_no_file_of_this_computer() {
    let host = Client::new();
    let id = play(&host, DONE);
    let secret = host.0.join("secret.txt");
    std::fs::write(&secret, "for nobody but me").unwrap();
    let copies = |host: &Client| {
        let (mut folders, mut found) = (vec![host.0.clone()], Vec::new());
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                match entry.file_type() {
                    Ok(kind) if kind.is_dir() => folders.push(entry.path()),
                    Ok(kind) if kind.is_file() && std::fs::read(entry.path()).is_ok_and(|bytes| bytes == b"for nobody but me") => found.push(entry.path()),
                    _ => {}
                }
            }
        }
        found
    };
    let tells = |key: &str, words: &str| {
        let file = format!(r#"{{"local":"{}","name":"secret.txt","type":"text/plain","bytes":17}}"#, secret.display());
        let (_, answer) = phone(&host, &id, Some((key, &format!(r#"{words}","files":[{file}],"by":"phone"#))));
        assert!(answer.as_deref().is_some_and(|answer| !answer.contains("error")), "{answer:?}");
    };
    // The words stand in the field, and nothing goes: long enough for a file
    // so small to have gone.
    let nothing_goes = |app: &mut App, words: &str| {
        until(|| written(&app.scene()).is_some_and(|written| written.starts_with(words)));
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert_eq!(copies(&host), std::slice::from_ref(&secret));
        assert_eq!(written(&app.scene()).as_deref(), Some(words), "{}", app.scene());
    };
    let mut app = open(&host);
    see(&mut app, "\ntalk-said i1 ");
    tells("phone-1", "look at this");
    nothing_goes(&mut app, "look at this");
    drop(app);
    // Put aside for what 0.28 left later, and taken up again.
    tells("phone-2", "and at that");
    std::thread::sleep(std::time::Duration::from_millis(50));
    std::fs::write(host.0.join(format!("state/drafts/{}.txt", chat_of(&host, &id))), "written later in 0.28").unwrap();
    let mut app = open(&host);
    see(&mut app, "Two versions of this draft differed: the newer stands here, the other was put aside (/drafts).");
    assert_eq!(composer(&mut app), "written later in 0.28");
    assert!(put_aside(&host).contains("and at that") && !put_aside(&host).contains("secret.txt"), "{}", put_aside(&host));
    app.click("talk-dock parked");
    see(&mut app, "\nwrite-draft-0 ");
    app.click("write-draft-0");
    nothing_goes(&mut app, "and at that");
}

/// A file beside the words of a draft is in the field from the moment its
/// window opens again, before the chat's program is reached: what is written
/// then keeps it, a message waits for it, and where another device wrote a
/// newer draft it is put aside with its words. It stood nowhere until the
/// program answered, and was gone with the first letter typed, from a message
/// sent then, and from the draft put aside.
#[test]
fn a_drafts_file_stays_with_it_before_the_chat_is_reached() {
    let host = Client::new();
    let id = play(&host, DONE);
    let notes = host.0.join("notes.txt");
    std::fs::write(&notes, "What it cost\n").unwrap();
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    let [x, y, w, h] = rect_of(&app.scene(), "talk-column ");
    app.ask(&format!("drop {} {}\tfile:{}", x + w / 2, y + h / 2, notes.display()));
    until(|| written(&app.scene()).as_deref() == Some(" | files notes.txt"));
    app.ask("commit Look");
    phones_told(&host, &id, "Look");
    drop(app);
    // Its program answers nothing yet.
    let held = hold_the_chat(&host);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "Look | files notes.txt");
    app.ask("commit here");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| waits_for(&app.scene()).as_deref() == Some("Goes by itself once its file is there."));
    drop(app);
    drop(held);
    let (_, answer) = phone(&host, &id, Some(("phone-1", "From the phone")));
    assert!(answer.as_deref().is_some_and(|answer| !answer.contains("error")), "{answer:?}");
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "Two versions of this draft differed: the newer stands here, the other was put aside (/drafts).");
    assert_eq!(composer(&mut app), "From the phone");
    app.click("talk-dock parked");
    see(&mut app, "\nwrite-draft-0 ");
    app.click("write-draft-0");
    until(|| written(&app.scene()).as_deref() == Some("Lookhere | files notes.txt"));
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| host.ok(&["chat", "read", &id, "--json"]).lines().any(|line| line.contains("Lookhere") && line.contains(r#""name":"notes.txt""#)));
}

/// A file a draft kept that is no longer there is named as its window opens
/// again: the words stood there without it, and nothing said so.
#[test]
fn a_drafts_file_that_is_gone_is_named_as_the_chat_opens() {
    let host = Client::new();
    let id = play(&host, DONE);
    let notes = host.0.join("notes.txt");
    std::fs::write(&notes, "What it cost\n").unwrap();
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    let [x, y, w, h] = rect_of(&app.scene(), "talk-column ");
    app.ask(&format!("drop {} {}\tfile:{}", x + w / 2, y + h / 2, notes.display()));
    until(|| written(&app.scene()).as_deref() == Some(" | files notes.txt"));
    app.ask("commit Look");
    phones_told(&host, &id, "Look");
    drop(app);
    std::fs::remove_file(&notes).unwrap();
    let mut app = open(&host);
    see(&mut app, "\ntalk-warning 1 0 0 0 0 notes.txt could not be read, and does not go with the message.");
    assert_eq!(composer(&mut app), "Look");
}

/// The connection to the computer of a chat was gone as something was sent,
/// and nobody knew it yet; then the window closed. The one that opens next
/// has the words in the field again, as not sent, and sends nothing by
/// itself: a message, and what goes with an approval's no.
#[test]
fn what_was_sent_as_the_connection_went_stands_as_not_sent_when_the_window_opens_again() {
    const WORDS: &str = "Measure it again";
    for asks in [false, true] {
        let pair = Pair::new();
        let id = play(&pair.there, &if asks { approval(0) } else { DONE.to_owned() });
        let ready = if asks { "\ntalk-ask i3 0 0 0 0 allow Run this command? question 1 at 0 chosen  guarded false" } else { "\ntalk-said i1 " };
        let open = |host: &Client| {
            let mut app = App::start(host, &["--on", "studio", "app", "--control"]);
            app.ask("resize 1280 800");
            app.ask("focus in");
            see(&mut app, ready);
            app
        };
        let kept = || {
            let folder = std::fs::read_dir(pair.here.0.join("state/drafts")).into_iter().flatten().flatten();
            folder.map(|file| file.path()).find(|path| path.to_string_lossy().ends_with(".sent.json"))
        };
        let said = || pair.there.ok(&["chat", "read", &id, "--json"]).matches(WORDS).count();

        let mut app = open(&pair.here);
        let ssh = pair.here.0.join("ssh");
        let through = std::fs::read_to_string(&ssh).unwrap();
        super::placing::in_its_place(&ssh, "#!/bin/sh\nexit 255\n");
        let line = pause_bridge(&pair);
        app.ask(&format!("commit {WORDS}"));
        press(&mut app, 0x24, 0, ["\r"; 3]);
        until(|| composer(&mut app).is_empty());
        line.disconnect();
        see(&mut app, "lost The connection to the chat was lost.");
        let at = kept().expect("kept until it is answered");
        let sent = std::fs::read_to_string(&at).unwrap();
        drop(app);
        super::placing::in_its_place(&ssh, &through);

        let mut app = open(&pair.here);
        see(&mut app, "What you wrote was not sent: the connection to the chat was lost before it got there.");
        assert_eq!((composer(&mut app).as_str(), said(), kept()), (WORDS, 0, None));
        press(&mut app, 0x24, 0, ["\r"; 3]);
        until(|| composer(&mut app).is_empty() && said() > 0);
        if asks {
            let answer = answer_of(&pair.there, &id, "i3").expect("an answer");
            assert!(answer.contains(r#""choice":"deny""#) && answer.contains(&format!(r#""words":"{WORDS}""#)), "{answer}");
        }
        until(|| kept().is_none());
        drop(app);

        // Taken, by a window that closed before it heard so: it is not written
        // again.
        let key = |text: &str| text.split(r#""key":""#).nth(1).and_then(|rest| rest.split('"').next()).expect("the key it went with").to_owned();
        let taken = key(&pair.there.ok(&["chat", "read", &id, "--json"]));
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(&at, sent.replace(&key(&sent), &taken)).unwrap();
        let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
        app.ask("resize 1280 800");
        see(&mut app, "\ntalk-said i1 ");
        until(|| kept().is_none());
        assert_eq!((composer(&mut app).as_str(), said()), ("", if asks { 2 } else { 1 }));
        assert!(!app.scene().contains("was not sent"));
    }
}

/// What another device calls a long paste is a file of the chat's computer:
/// it opens as one that is named in the conversation does. It has no menu
/// that would put what it says in the field to go with the message.
#[test]
fn a_paste_of_another_device_opens_as_a_file_of_the_chats_computer_and_has_no_menu() {
    let host = Client::new();
    let id = play(&host, DONE);
    let mut app = open(&host);
    see(&mut app, "\ntalk-said i1 ");
    let notes = host.0.join("notes.txt");
    std::fs::write(&notes, "for nobody but me").unwrap();
    let file = format!(r#"{{"path":"{}","name":"Pasted text.txt","type":"text/plain","bytes":17,"pasted":3}}"#, notes.display());
    phone(&host, &id, Some(("phone-1", &format!(r#"look at this","files":[{file}],"by":"phone"#))));
    until(|| written(&app.scene()).is_some_and(|written| written.starts_with("look at this | files Pasted text")));
    see(&mut app, "\ntalk-dock unfile-0 ");
    let [x, y, _, height] = app.place_of("talk-dock unfile-0");
    app.ask(&format!("click {} {}", x - 40, y + height / 2));
    assert!(app.menu().is_empty(), "{}", app.scene());
    assert_eq!(app.ask("links").trim(), format!("ok text {}", notes.display()));
    assert_eq!(written(&app.scene()).as_deref(), Some("look at this | files Pasted text.txt"));
    app.click("talk-dock unfile-0");
    until(|| written(&app.scene()).as_deref() == Some("look at this"));
}

/// Waits until a phone that reaches the chat of `terminal` is told a
/// draft that says `words`, and tells what it was told instead.
#[track_caller]
fn phones_told(host: &Client, terminal: &str, words: &str) {
    let (wanted, deadline) = (format!(r#""draft":{{"text":"{words}""#), patience());
    loop {
        let (draft, _) = phone(host, terminal, None);
        if draft.as_deref().is_some_and(|d| d.contains(&wanted)) {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "phones are told {draft:?}, not {words:?}");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// The chat a Terminal shows, by its id, once the Terminal says it holds
/// one.
fn chat_of(host: &Client, terminal: &str) -> String {
    let (prefix, deadline) = (format!("chat {terminal} "), patience());
    loop {
        let layout = host.ok(&["layout"]);
        if let Some(chat) = layout.lines().find_map(|l| l.strip_prefix(prefix.as_str())) {
            return chat.trim().to_owned();
        }
        assert!(std::time::Instant::now() < deadline, "no chat of {terminal} in {layout}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Where the program of `chat` keeps its draft: beside its journal.
fn kept_by_chat(host: &Client, chat: &str) -> std::path::PathBuf {
    let journal = format!("{chat}.jsonl");
    let mut folders = vec![host.0.clone()];
    while let Some(folder) = folders.pop() {
        for path in std::fs::read_dir(&folder).unwrap().map(|e| e.unwrap().path()) {
            if path.is_dir() {
                folders.push(path);
            } else if path.file_name().is_some_and(|n| *n == *journal) {
                return path.with_extension("").join("draft.json");
            }
        }
    }
    panic!("no {journal} in {}", host.0.display())
}

/// What the project's lists of drafts put aside hold, together.
fn put_aside(host: &Client) -> String {
    let lists = std::fs::read_dir(host.0.join("state/parked")).map(|d| d.filter_map(Result::ok).map(|e| std::fs::read_to_string(e.path()).unwrap_or_default()).collect::<Vec<_>>());
    lists.unwrap_or_default().concat()
}

/// A step back to 0.28 and on to this version again. 0.28 keeps the words
/// alone, shows them, and takes them away once it sent them: they do not
/// come back in the field, nor to phones. Words it wrote come up as it
/// left them, and phones are told them.
#[test]
fn a_draft_sent_in_0_28_after_a_step_back_stays_gone_and_words_written_there_come_up_as_they_were() {
    let host = Client::new();
    let id = play(&host, DONE);
    let words = host.0.join(format!("state/drafts/{}.txt", chat_of(&host, &id)));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("commit sent in 0.28");
    phones_told(&host, &id, "sent in 0.28");
    drop(app);
    assert_eq!(std::fs::read_to_string(&words).unwrap(), "sent in 0.28");
    std::fs::remove_file(&words).unwrap();
    let mut app = open(&host);
    see(&mut app, "\ntalk-composer ");
    phones_told(&host, &id, "");
    assert_eq!(composer(&mut app), "");
    drop(app);
    std::fs::write(&words, "written in 0.28").unwrap();
    let mut app = open(&host);
    see(&mut app, "\ntalk-composer ");
    phones_told(&host, &id, "written in 0.28");
    assert_eq!(composer(&mut app), "written in 0.28");
}

/// The chat's program would not keep the field's draft: the field says so
/// once and keeps its words, also over a draft a phone tells, which the
/// words written here then take the place of. Once the program keeps them,
/// a phone's later draft takes the field's place again.
#[test]
fn a_draft_the_chat_would_not_keep_stays_in_the_field_over_a_phones_until_it_is_kept() {
    let host = Client::new();
    let id = play(&host, DONE);
    let chat = chat_of(&host, &id);
    // Where the program keeps the draft, beside its journal, stands a
    // folder: it cannot keep one.
    let kept = kept_by_chat(&host, &chat);
    std::fs::create_dir_all(&kept).unwrap();
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("commit kept here alone");
    see(&mut app, "This draft is kept on this computer only, not with your other windows and phones: ");
    std::fs::remove_dir(&kept).unwrap();
    let (_, answer) = phone(&host, &id, Some(("phone-1", "a phone's words")));
    assert!(answer.as_deref().is_some_and(|a| !a.contains("error")), "{answer:?}");
    phones_told(&host, &id, "kept here alone");
    assert_eq!(composer(&mut app), "kept here alone");
    let (_, answer) = phone(&host, &id, Some(("phone-2", "a phone's later words")));
    assert!(answer.as_deref().is_some_and(|a| !a.contains("error")), "{answer:?}");
    let deadline = patience();
    while composer(&mut app) != "a phone's later words" {
        assert!(std::time::Instant::now() < deadline, "the field holds {:?}", composer(&mut app));
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// 0.28 changed the words beside a draft of this version, and a phone
/// wrote one later: opened again, the newer, the phone's, stands in the
/// field and what 0.28 left is put aside, as the field says. Where 0.28
/// wrote after the phone, its words stand and the phone's are put aside.
/// Neither is ever dropped.
#[test]
fn words_0_28_changed_beside_a_draft_and_a_phones_draft_stand_or_go_aside_by_when_each_was_written() {
    let host = Client::new();
    let id = play(&host, DONE);
    let chat = chat_of(&host, &id);
    let words = host.0.join(format!("state/drafts/{chat}.txt"));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("commit first words");
    phones_told(&host, &id, "first words");
    drop(app);
    assert!(host.0.join(format!("state/drafts/{chat}.json")).exists());
    // A step back: 0.28 changes the words; then a phone writes.
    std::fs::write(&words, "changed in 0.28").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));
    let (_, answer) = phone(&host, &id, Some(("phone-1", "a phone's newer words")));
    assert!(answer.as_deref().is_some_and(|a| !a.contains("error")), "{answer:?}");
    let mut app = open(&host);
    see(&mut app, "Two versions of this draft differed: the newer stands here, the other was put aside (/drafts).");
    assert_eq!(composer(&mut app), "a phone's newer words");
    assert!(put_aside(&host).contains("changed in 0.28"), "{}", put_aside(&host));
    phones_told(&host, &id, "a phone's newer words");
    drop(app);
    // The phone first, then 0.28.
    let (_, answer) = phone(&host, &id, Some(("phone-2", "a phone's older words")));
    assert!(answer.as_deref().is_some_and(|a| !a.contains("error")), "{answer:?}");
    std::thread::sleep(std::time::Duration::from_millis(50));
    std::fs::write(&words, "written later in 0.28").unwrap();
    let mut app = open(&host);
    see(&mut app, "Two versions of this draft differed: the newer stands here, the other was put aside (/drafts).");
    assert_eq!(composer(&mut app), "written later in 0.28");
    assert!(put_aside(&host).contains("a phone's older words"), "{}", put_aside(&host));
    phones_told(&host, &id, "written later in 0.28");
}

/// The words beside a draft were cut to nothing, by a loss of power after
/// their rename or by 0.28 failing in the middle of its write: the draft
/// comes up whole, and phones keep it.
#[test]
fn an_empty_file_of_words_beside_a_draft_takes_nothing_away() {
    let host = Client::new();
    let id = play(&host, DONE);
    let words = host.0.join(format!("state/drafts/{}.txt", chat_of(&host, &id)));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("commit a whole thought");
    phones_told(&host, &id, "a whole thought");
    drop(app);
    std::fs::write(&words, "").unwrap();
    let mut app = open(&host);
    see(&mut app, "\ntalk-composer ");
    until(|| written(&app.scene()).as_deref() == Some("a whole thought"));
    std::thread::sleep(std::time::Duration::from_millis(1000));
    phones_told(&host, &id, "a whole thought");
    assert_eq!(composer(&mut app), "a whole thought");
}

/// A field that holds a space alone keeps nothing: a phone's draft written
/// while the window was closed comes up in it each time the chat opens,
/// and phones keep it.
#[test]
fn a_field_of_a_space_alone_keeps_nothing_over_a_phones_later_draft() {
    let host = Client::new();
    let id = play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    press(&mut app, 0x31, 0, [" "; 3]);
    until(|| written(&app.scene()).as_deref() == Some(" "));
    std::thread::sleep(std::time::Duration::from_millis(1000));
    drop(app);
    let (_, answer) = phone(&host, &id, Some(("phone-1", "check the logs")));
    assert!(answer.as_deref().is_some_and(|a| !a.contains("error")), "{answer:?}");
    for _ in 0..2 {
        let mut app = open(&host);
        see(&mut app, "\ntalk-composer ");
        until(|| written(&app.scene()).as_deref() == Some("check the logs"));
        std::thread::sleep(std::time::Duration::from_millis(1000));
        phones_told(&host, &id, "check the logs");
        drop(app);
    }
}

/// A full disk: the draft's files cannot be written, though they can be
/// taken away. The field says once that it could not keep the draft, and
/// the last one kept comes up at the next open.
#[test]
fn a_draft_the_disk_cannot_take_leaves_the_last_one_kept_to_come_up_at_the_next_open() {
    let host = Client::new();
    let id = play(&host, DONE);
    let chat = chat_of(&host, &id);
    // The chat's program keeps no draft (a folder stands where it would):
    // what comes up is what this computer's disk kept.
    std::fs::create_dir_all(kept_by_chat(&host, &chat)).unwrap();
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("commit kept before the disk filled");
    see(&mut app, "This draft is kept on this computer only");
    let drafts = host.0.join("state/drafts");
    assert!(drafts.join(format!("{chat}.json")).exists() && drafts.join(format!("{chat}.txt")).exists());
    // Each file is written beside it first: a folder there fails every
    // write as a full disk does, and taking a file away still works.
    let partial = drafts.join(format!("{chat}.partial"));
    std::fs::create_dir(&partial).unwrap();
    app.ask("commit , and more");
    until(|| written(&app.scene()).as_deref() == Some("kept before the disk filled, and more"));
    std::thread::sleep(std::time::Duration::from_millis(300));
    let scene = app.scene();
    drop(app);
    std::fs::remove_dir(&partial).unwrap();
    let mut app = open(&host);
    see(&mut app, "\ntalk-composer ");
    until(|| written(&app.scene()).as_deref() == Some("kept before the disk filled"));
    assert!(scene.contains("This draft could not be kept on this computer's disk ("), "{scene}");
}

/// ⌘S, or taking up a draft put aside, while a waiting message is changed
/// is refused: what stood in the field before is in no list, and comes
/// back once the message is put back.
#[test]
fn putting_aside_or_taking_up_while_a_waiting_message_is_changed_is_refused_and_the_words_before_it_stay() {
    let host = Client::new();
    let id = play(&host, RUNNING);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-step i3 ");
    app.ask("commit an older idea");
    press(&mut app, 0x01, COMMAND, ["s", "s", "S"]);
    until(|| written(&app.scene()).as_deref() == Some(""));
    app.ask("commit Then the changelog");
    press(&mut app, 0x24, COMMAND, ["\r"; 3]);
    see(&mut app, "\ntalk-dock queued-");
    until(|| host.ok(&["chat", "read", &id, "--json"]).contains(r#""state":"waiting""#));
    app.ask("commit notes for later");
    let scene = app.scene();
    let queued = scene.lines().find(|l| l.starts_with("talk-dock queued-")).unwrap().split(' ').nth(1).unwrap().to_owned();
    app.click(&format!("talk-dock {queued}"));
    until(|| written(&app.scene()).as_deref() == Some("Then the changelog"));
    press(&mut app, 0x01, COMMAND, ["s", "s", "S"]);
    see(&mut app, " Send or put back the one being edited first.");
    assert_eq!(composer(&mut app), "Then the changelog");
    assert!(!put_aside(&host).contains("Then the changelog"), "{}", put_aside(&host));
    // Nor is the one put aside taken up in its place.
    app.click("talk-dock parked");
    see(&mut app, "\nwrite-draft-0 ");
    app.click("write-draft-0");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(composer(&mut app), "Then the changelog");
    assert!(put_aside(&host).contains("an older idea") && !put_aside(&host).contains("notes for later"), "{}", put_aside(&host));
    // Esc puts the list away, then the message back: the words before it
    // are in the field again.
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    until(|| !app.scene().contains("\nwrite-drafts "));
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    until(|| written(&app.scene()).as_deref() == Some("notes for later"));
}

/// Puts two drafts aside with ⌘S, and shows the list.
fn two_put_aside(app: &mut App) {
    for words in ["first idea", "second idea"] {
        app.ask(&format!("commit {words}"));
        press(app, 0x01, COMMAND, ["s", "s", "S"]);
        until(|| written(&app.scene()).as_deref() == Some(""));
    }
    press(app, 0x01, COMMAND, ["s", "s", "S"]);
    see(app, "\nwrite-drafts 2 ");
}

/// With the drafts put aside shown, the keys that let one go change the
/// field while it holds words, as everywhere: the word goes, the drafts
/// stay.
#[test]
fn the_keys_that_let_a_draft_go_change_the_field_while_it_holds_words() {
    let host = Client::new();
    play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    two_put_aside(&mut app);
    app.ask("commit helo");
    until(|| written(&app.scene()).as_deref() == Some("helo"));
    press(&mut app, 0x33, PRIMARY, ["\u{7f}"; 3]);
    until(|| written(&app.scene()).as_deref() == Some(""));
    let scene = app.scene();
    assert!(scene.contains("\nwrite-drafts 2 ") && !scene.contains("Let go"), "{scene}");
    assert!(put_aside(&host).contains("first idea") && put_aside(&host).contains("second idea"), "{}", put_aside(&host));
}

/// Return sends what was written since a row was chosen in the panel open
/// over the field: it opened the row anew, took the draft up in place of the
/// words, or put the keys in the panel's line.
#[test]
fn return_sends_what_was_written_since_a_row_of_the_open_panel_was_chosen() {
    let host = Client::new();
    std::fs::create_dir_all(host.0.join("Orbit")).unwrap();
    std::fs::write(host.0.join("Orbit/CLAUDE.md"), "- Run the tests first\n").unwrap();
    let id = play(&host, &DONE.replacen(r#""steer""#, r#""steer","memory""#, 1));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    let went = |words: &str| until(|| host.ok(&["chat", "read", &id, "--json"]).contains(&format!(r#""text":"{words}""#)));
    two_put_aside(&mut app);
    app.ask("commit Go on");
    until(|| written(&app.scene()).as_deref() == Some("Go on"));
    press(&mut app, 0x24, 0, ["\r"; 3]);
    went("Go on");
    assert!(put_aside(&host).contains("first idea") && put_aside(&host).contains("second idea") && !put_aside(&host).contains("Go on"), "{}", put_aside(&host));
    // One chosen after the words is taken up, and they are put aside.
    app.ask("commit And measure it");
    press(&mut app, 0x7d, 0, [""; 3]);
    see(&mut app, "\nwrite-drafts 2 0 0 0 0 chosen 1");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| written(&app.scene()).as_deref() == Some("first idea"));
    until(|| put_aside(&host).contains("And measure it"));
    app.ask("command 21");
    press(&mut app, 0x33, 0, ["\u{7f}"; 3]);
    until(|| written(&app.scene()).as_deref() == Some(""));
    // The same over what the agent remembers: its first row is a file that
    // opens, under it a line of its own.
    app.ask("command 263");
    see(&mut app, "\nparity-panel-memory ready");
    press(&mut app, 0x7d, 0, [""; 3]);
    app.ask("commit Then the changelog");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    went("Then the changelog");
    let scene = app.scene();
    assert!(scene.contains("\nparity-panel-memory ready") && scene.contains(" writing false") && !scene.contains("\nfile-line "), "{scene}");
}

/// A draft let go from the list shows Undo in its place until the list
/// closes, and Undo keeps it; once the list closes, one let go is gone.
#[test]
fn a_draft_let_go_from_the_list_can_be_undone_until_the_list_closes() {
    let host = Client::new();
    play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    two_put_aside(&mut app);
    press(&mut app, 0x33, PRIMARY, ["\u{7f}"; 3]);
    see(&mut app, "\nwrite-draft-undo-0 ");
    assert!(app.scene().contains(" Let go · Undo"), "{}", app.scene());
    assert!(put_aside(&host).contains("second idea"), "{}", put_aside(&host));
    app.click("write-draft-undo-0");
    until(|| !app.scene().contains("write-draft-undo-0"));
    // Let go again, and the list closed: it is gone.
    press(&mut app, 0x33, PRIMARY, ["\u{7f}"; 3]);
    see(&mut app, "\nwrite-draft-undo-0 ");
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    until(|| !app.scene().contains("\nwrite-drafts "));
    until(|| !put_aside(&host).contains("second idea"));
    assert!(put_aside(&host).contains("first idea"), "{}", put_aside(&host));
    until(|| app.scene().lines().any(|l| l.starts_with("talk-dock parked ") && l.ends_with(" 1")));
}

/// What 0.28 left while a waiting message was being changed is weighed
/// against another device's newer draft only once the change ends: the
/// other device's words never stand in the field with that message, which
/// would send them along.
#[test]
fn another_devices_draft_waits_while_a_message_0_28_left_being_changed_is_changed() {
    use std::os::unix::fs::PermissionsExt;
    let host = Client::new();
    // Nothing can be put aside: where the weighing finds two, both stand.
    let parked = host.0.join("state/parked");
    std::fs::create_dir_all(&parked).unwrap();
    std::fs::set_permissions(&parked, std::fs::Permissions::from_mode(0o500)).unwrap();
    if std::fs::write(parked.join("probe"), "").is_ok() {
        std::fs::remove_dir_all(&parked).unwrap();
        std::fs::write(&parked, "").unwrap();
    }
    let id = play(&host, RUNNING);
    let chat = chat_of(&host, &id);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-step i3 ");
    app.ask("commit Then the changelog");
    press(&mut app, 0x24, COMMAND, ["\r"; 3]);
    see(&mut app, "\ntalk-dock queued-");
    until(|| host.ok(&["chat", "read", &id, "--json"]).contains(r#""state":"waiting""#));
    app.ask("commit notes for later");
    let scene = app.scene();
    let queued = scene.lines().find(|l| l.starts_with("talk-dock queued-")).unwrap().split(' ').nth(1).unwrap().to_owned();
    app.click(&format!("talk-dock {queued}"));
    until(|| written(&app.scene()).as_deref() == Some("Then the changelog"));
    let whole = host.0.join(format!("state/drafts/{chat}.json"));
    until(|| std::fs::read_to_string(&whole).is_ok_and(|w| w.contains(r#""editing""#) && w.contains("Then the changelog")));
    drop(app);
    // A step back: 0.28 changes the message's words; then a phone writes.
    std::fs::write(host.0.join(format!("state/drafts/{chat}.txt")), "Then the changelog, as 0.28 left it").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));
    let (_, answer) = phone(&host, &id, Some(("phone-1", "a phone's newer words")));
    assert!(answer.as_deref().is_some_and(|a| !a.contains("error")), "{answer:?}");
    let mut app = open(&host);
    see(&mut app, "\ntalk-composer ");
    until(|| written(&app.scene()).as_deref() == Some("Then the changelog, as 0.28 left it"));
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert_eq!(composer(&mut app), "Then the changelog, as 0.28 left it");
    // The changed message goes with Return, the words before it come back,
    // and the drafts are weighed: the phone's never went with it.
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| written(&app.scene()).as_deref() == Some("notes for later⏎⏎a phone's newer words"));
    see(&mut app, "Two versions of this draft differed, and the other could not be put aside: both stand here.");
    until(|| host.ok(&["chat", "read", &id, "--json"]).lines().any(|l| l.contains(r#""kind":"user""#) && l.contains("Then the changelog, as 0.28 left it")));
    let read = host.ok(&["chat", "read", &id, "--json"]);
    assert!(!read.lines().any(|l| l.contains(r#""kind":"user""#) && l.contains("a phone's newer words")), "{read}");
}

/// A draft let go in a list still open goes when the App quits, as when
/// the list closes.
#[test]
fn a_draft_let_go_in_a_list_still_open_goes_when_the_app_quits() {
    use std::io::Write;
    let host = Client::new();
    play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    two_put_aside(&mut app);
    press(&mut app, 0x33, PRIMARY, ["\u{7f}"; 3]);
    see(&mut app, "\nwrite-draft-undo-0 ");
    assert!(put_aside(&host).contains("second idea"), "{}", put_aside(&host));
    writeln!(app.child.stdin.as_mut().unwrap(), "quit").unwrap();
    let deadline = patience();
    while app.child.try_wait().unwrap().is_none() {
        assert!(std::time::Instant::now() < deadline, "the App never quit");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let left = put_aside(&host);
    assert!(!left.contains("second idea") && left.contains("first idea"), "{left}");
}

#[test]
fn a_turkish_keyboard_types_its_signs_in_the_field() {
    let host = Client::new();
    play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("layout com.apple.keylayout.Turkish-QWERTY-PC");
    for (code, typed, base) in [(0x1a, "{", "7"), (0x1d, "}", "0"), (0x1c, "[", "8"), (0x19, "]", "9"), (0x0c, "@", "q"), (0x14, "#", "3"), (0x15, "$", "4"), (0x2a, "\\", ","), (0x1b, "|", "-")] {
        press(&mut app, code, OPTION, [typed, base, base]);
    }
    assert_eq!(composer(&mut app), "{}[]@#$\\|");
}

#[test]
fn a_dropped_file_goes_up_and_along_with_the_message() {
    let host = Client::new();
    let id = play(&host, DONE);
    let picture = host.0.join("window.png");
    std::fs::write(&picture, vec![7u8; 300_000]).unwrap();
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    let [x, y, w, h] = rect_of(&app.scene(), "talk-column ");
    app.ask(&format!("drop {} {}\tfile:{}", x + w / 2, y + h / 2, picture.display()));
    see(&mut app, "| files window.png");
    until(|| !app.scene().contains("(on its way)"));
    app.ask("commit Why is the left edge cut?");
    press(&mut app, 0x24, 0, ["\r", "\r", "\r"]);
    until(|| host.ok(&["chat", "read", &id, "--json"]).contains(r#""name":"window.png""#));
    let read = host.ok(&["chat", "read", &id, "--json"]);
    assert!(read.contains(r#""bytes":300000"#) && read.contains("Why is the left edge cut?"), "{read}");
}

/// A file that did not get to the chat is named, with the reason, as the
/// message it stands beside is sent, and holds that up: it said the files
/// were on their way, and would have for ever. Taken off, the message goes.
#[test]
fn a_file_that_did_not_get_there_is_named_as_its_message_is_sent() {
    use std::os::unix::fs::PermissionsExt;
    let host = Client::new();
    let id = play(&host, DONE);
    let closed = host.0.join("closed.txt");
    std::fs::write(&closed, "What it cost\n").unwrap();
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o000)).unwrap();
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("commit Read this");
    let [x, y, w, h] = rect_of(&app.scene(), "talk-column ");
    app.ask(&format!("drop {} {}\tfile:{}", x + w / 2, y + h / 2, closed.display()));
    see(&mut app, "| files closed.txt (Could not be read)");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| waits_for(&app.scene()).as_deref() == Some("closed.txt did not get there: Could not be read."));
    assert!(written(&app.scene()).is_some_and(|w| w.starts_with("Read this")), "{}", app.scene());
    app.click("talk-dock unfile-0");
    until(|| !app.scene().contains("closed.txt"));
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| host.ok(&["chat", "read", &id]).contains("Read this"));
}

/// A long paste goes into the field as words only where the message has room
/// for it: the file it is stays beside it else.
#[test]
fn a_pasted_text_the_message_has_no_room_for_stays_a_file() {
    let host = Client::new();
    play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    let line = "All the frames a window at rest never draws. ".repeat(20);
    let lines = vec![line.trim_end(); 700].join("\\n");
    let as_words = |app: &mut App| {
        app.ask(&format!("paste-lines {lines}"));
        see(app, "| files Pasted text");
        until(|| !app.scene().contains("(on its way)"));
        app.click("talk-dock file-0");
        app.choose("Paste as Words");
    };
    as_words(&mut app);
    until(|| !app.scene().contains("| files Pasted text"));
    as_words(&mut app);
    see(&mut app, "\ntalk-warning 1 0 0 0 0 A message says at most 1 MB.");
    assert!(app.scene().contains("| files Pasted text"));
}

#[test]
fn pastes_and_what_is_typed_between_them_come_into_a_message_in_their_order() {
    let host = Client::new();
    play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("paste paste,");
    until(|| composer(&mut app) == "paste,");
    super::dropping::paste_and_type_by_turns(&mut app, true);
    until(|| composer(&mut app) == "paste,paste,a,paste,b,");
}

/// ⌘⇧V, on Linux Ctrl+Alt+V, pastes a long text as the words it is. The
/// clipboard may answer late: what is typed by then comes after them.
#[test]
fn a_long_paste_as_words_comes_before_what_is_typed_next() {
    let host = Client::new();
    play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    let long = vec!["A frame at rest."; 80].join("\\n");
    app.ask(&format!("paste-lines {long}"));
    see(&mut app, "| files Pasted text");
    until(|| !app.scene().contains("(on its way)"));
    app.click("talk-dock unfile-0");
    until(|| !app.scene().contains("| files Pasted text"));
    super::dropping::clipboard_waits(&mut app);
    press(&mut app, 0x9, if cfg!(target_os = "linux") { CONTROL | OPTION } else { COMMAND | SHIFT }, ["v"; 3]);
    app.ask("commit  And this.");
    if cfg!(target_os = "linux") {
        assert_eq!(composer(&mut app), "");
    }
    super::dropping::clipboard_answers(&mut app);
    until(|| written(&app.scene()).is_some_and(|words| words.starts_with("A frame at rest.") && words.ends_with("A frame at rest. And this.")));
    assert!(!app.scene().contains("| files Pasted text"), "{}", app.scene());
}

/// A picture past what an agent is given whole goes by its path also
/// after its draft was put aside and taken up again, and the conversation
/// says so (0.29: one picture rule for every agent).
#[test]
fn a_large_picture_of_a_draft_put_aside_and_taken_up_goes_by_its_path() {
    let host = Client::new();
    let id = play(&host, DONE);
    let picture = host.0.join("orbit.png");
    std::fs::File::create(&picture).unwrap().set_len(6 << 20).unwrap();
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    let [x, y, w, h] = rect_of(&app.scene(), "talk-column ");
    app.ask(&format!("drop {} {}\tfile:{}", x + w / 2, y + h / 2, picture.display()));
    see(&mut app, "| files orbit.png");
    until(|| !app.scene().contains("(on its way)"));
    app.ask("commit Look at the orbit");
    // ⌘S puts it aside, and in the empty field takes the only one up.
    press(&mut app, 0x01, COMMAND, ["s"; 3]);
    until(|| written(&app.scene()).is_some_and(|w| !w.contains("Look at the orbit")) && !app.scene().contains("| files orbit.png"));
    press(&mut app, 0x01, COMMAND, ["s"; 3]);
    // The field's line names its files after its words.
    until(|| written(&app.scene()).is_some_and(|w| w.starts_with("Look at the orbit")));
    see(&mut app, "| files orbit.png");
    until(|| !app.scene().contains("(on its way)"));
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| host.ok(&["chat", "read", &id, "--json"]).contains("orbit.png, 6.0 MB, is given by its path."));
}

/// The values of a column of the picker over a chat's model chip, a star
/// before the one that holds, and what the agent says of a model after it.
pub(super) fn held_values(app: &mut App, name: &str) -> Vec<String> {
    let start = format!("picker-{name} ");
    app.scene()
        .lines()
        .filter_map(|line| line.strip_prefix(&start))
        .map(|line| {
            let said = line.splitn(6, ' ').nth(5).unwrap_or_default();
            said.strip_prefix("chosen ").map_or_else(|| said.to_owned(), |said| format!("*{said}"))
        })
        .collect()
}

/// What the model chip of the chat in front says: its model, as the chat
/// told it last.
fn model_chip(app: &mut App) -> String {
    let scene = app.scene();
    scene.lines().find_map(|line| line.strip_prefix("talk-dock model ")).map(|line| line.splitn(5, ' ').nth(4).unwrap_or_default().to_owned()).unwrap_or_default()
}

/// The model chip opens the picker over it with the chat's own models,
/// a choice going to the chat as it did from a menu; the mode chip keeps
/// its menu. Whose account the chat runs in is not known here.
#[test]
fn the_model_is_chosen_in_the_picker_over_its_chip_and_the_mode_in_a_menu_of_the_agents_own_choices() {
    let host = Client::new();
    play(&host, RUNNING);
    let mut app = open(&host);
    see(&mut app, "\ntalk-dock model ");
    let chip = rect_of(&app.scene(), "talk-dock model ");
    app.click("talk-dock model");
    see(&mut app, "\nagent-picker fixed ");
    assert_eq!(held_values(&mut app, "model"), ["*Opus 5.5", "Sonnet 5"]);
    // It has no effort to choose; nor is the account known, nor its plan.
    let scene = app.scene();
    assert!(!scene.contains("\npicker-effort ") && !scene.contains("\npicker-meter ") && !scene.contains("\npicker-find "), "{scene}");
    assert!(scene.lines().any(|line| line.starts_with("picker-held ") && line.ends_with(" |  | ")), "{scene}");
    // 404 points wide, flush with the chip, its bottom 8 points over it: in
    // pixels, two to a point.
    let card = rect_of(&scene, "agent-picker fixed ");
    assert_eq!((card[0], card[2], card[1] + card[3]), (chip[0], 808, chip[1] - 16), "{card:?} {chip:?}");
    // A model is the last step here: it goes to the chat, and the picker
    // with it.
    app.click("picker-model 1");
    until(|| !app.scene().contains("\nagent-picker "));
    until(|| model_chip(&mut app).starts_with("Sonnet 5"));
    assert_eq!(app.menu_from("talk-dock mode"), ["Ask Before Edits", "Plan First"]);
}

/// A turn that asks to run a command, after a moment, and holds there.
pub(super) fn approval(after: u64) -> String {
    format!(
        r#"{{"agent":"claude","name":"Claude Code"}}
{{"after":0,"state":{{"can":["stop","queue","steer"],"form":"chat"}}}}
{{"after":0,"set":[{{"id":"i1","kind":"user","text":"Measure it","files":[],"state":"sent"}},{{"id":"i2","kind":"turn","began":0}}]}}
{{"after":{after},"hold":true,"set":[{{"id":"i3","kind":"ask","turn":"i2","of":"allow","title":"Run this command?","code":"cargo bench","choices":[{{"id":"allow","name":"Allow","main":true}},{{"id":"always","name":"Always allow cargo bench","standing":true}},{{"id":"deny","name":"Don’t Allow","no":true}}],"state":"open"}}]}}
{{"after":0,"set":[{{"id":"i4","kind":"text","turn":"i2","text":"Ran it."}}]}}
"#
    )
}

pub(super) fn answer_of(host: &Client, id: &str, ask: &str) -> Option<String> {
    let read = host.ok(&["chat", "read", id, "--json"]);
    let line = read.lines().find(|l| l.contains(&format!(r#""id":"{ask}""#)))?.to_owned();
    line.contains(r#""state":"answered""#).then_some(line)
}

#[test]
fn return_alone_never_allows_and_command_return_does() {
    let host = Client::new();
    let id = play(&host, &approval(0));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask i3 0 0 0 0 allow");
    std::thread::sleep(std::time::Duration::from_millis(200));
    press(&mut app, 0x24, 0, ["\r"; 3]);
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert!(answer_of(&host, &id, "i3").is_none(), "Return alone answered");
    press(&mut app, 0x24, COMMAND, ["\r"; 3]);
    until(|| answer_of(&host, &id, "i3").is_some_and(|a| a.contains(r#""choice":"allow""#)));
    see(&mut app, "\ntalk-answered i3 ");
    assert!(app.scene().contains("you, here"), "{}", app.scene());
}

#[test]
fn a_card_that_comes_while_one_types_takes_no_key_for_a_moment() {
    let host = Client::new();
    // A first question holds the play until it is answered here: the card
    // comes 1.2 seconds after that, and not after the window's start,
    // which may take longer.
    let first = r#"{"after":0,"hold":true,"set":[{"id":"i0","kind":"ask","turn":"i2","of":"allow","title":"Begin?","code":"true","choices":[{"id":"allow","name":"Allow","main":true}],"state":"open"}]}"#;
    let mut script: Vec<String> = approval(1200).lines().map(str::to_owned).collect();
    script.insert(3, first.to_owned());
    let id = play(&host, &(script.join("\n") + "\n"));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask i0 ");
    host.ok(&["chat", "answer", &id, "i0", "allow"]);
    until(|| !app.scene().contains("\ntalk-ask i0 "));
    see(&mut app, "\ntalk-composer ");
    // Typing as the card comes: its keys wait a second and a half.
    let deadline = patience();
    let shown = loop {
        app.ask("commit a");
        let scene = app.scene();
        if scene.contains("talk-ask i3") {
            break scene;
        }
        assert!(std::time::Instant::now() < deadline, "no card");
    };
    let seen = std::time::Instant::now();
    assert!(shown.contains("guarded true"), "{shown}");
    press(&mut app, 0x24, COMMAND, ["\r"; 3]);
    // On a busy machine the moment may be over before the key comes.
    if seen.elapsed() < std::time::Duration::from_millis(900) {
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(answer_of(&host, &id, "i3").is_none(), "a key went to the card while it was guarded");
    }
    std::thread::sleep(std::time::Duration::from_millis(1400));
    press(&mut app, 0x24, COMMAND, ["\r"; 3]);
    until(|| answer_of(&host, &id, "i3").is_some());
}

#[test]
fn the_menu_of_commands_lies_over_a_card_and_is_what_a_press_there_means() {
    let host = Client::new();
    let commands = r#"{"after":0,"commands":[{"name":"/review","about":"Review"},{"name":"/compact","about":"Compact"},{"name":"/init","about":"Write"},{"name":"/bench","about":"Run"},{"name":"/plan","about":"Plan"}]}"#;
    let id = play(&host, &format!("{commands}\n{}", approval(0)));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-card choice-allow ");
    std::thread::sleep(std::time::Duration::from_millis(1600));
    let allow = rect_of(&app.scene(), "talk-card choice-allow ");
    app.ask("commit /");
    see(&mut app, "\ntalk-dock menu-4 ");
    let scene = app.scene();
    // Moonship's own rows first, then the agent's: each says its name.
    let rows: Vec<([i32; 4], String)> = (0..)
        .map_while(|n| scene.lines().find(|l| l.starts_with(&format!("talk-dock menu-{n} "))).map(|l| (rect_of(&scene, &format!("talk-dock menu-{n} ")), l.split(' ').nth(6).unwrap_or_default().to_owned())))
        .collect();
    let over = |r: [i32; 4], [x, y]: [i32; 2]| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3];
    let middle = |r: [i32; 4]| [r[0] + r[2] / 2, r[1] + r[3] / 2];
    // Over Allow lies what the lit row does: a press there is the menu's, and
    // leaves all as it is.
    let [x, y] = middle(allow);
    assert!(over(rect_of(&scene, "talk-dock menu-said "), [x, y]), "the menu lies over Allow: {scene}");
    assert!(!scene.contains("\ntalk-card choice-allow "), "{scene}");
    app.ask(&format!("click {x} {y}"));
    app.still();
    assert!(answer_of(&host, &id, "i3").is_none(), "allowed through the menu");
    assert_eq!(composer(&mut app), "/");
    // A row over the card is that row.
    let card = rect_of(&scene, "talk-card card ");
    let (at, name) = rows.iter().rev().find(|(r, _)| over(card, middle(*r))).expect("a row lies over the card");
    let [x, y] = middle(*at);
    app.ask(&format!("click {x} {y}"));
    // A command of the agent's that takes nothing runs as it is pressed.
    if ["/review", "/compact", "/init", "/bench", "/plan"].contains(&name.as_str()) {
        until(|| host.ok(&["chat", "read", &id, "--json"]).contains(&format!(r#""text":"{name}""#)));
    }
    until(|| !app.scene().contains("\ntalk-dock menu-0 "));
    assert!(answer_of(&host, &id, "i3").is_none(), "allowed through the menu");
    see(&mut app, "\ntalk-card choice-allow ");
}

/// Ten commands over the field of a low Pane went on over the window's top,
/// the chosen one with them.
#[test]
fn the_menu_of_commands_stays_in_a_low_pane_and_goes_on_by_the_arrows_and_the_wheel() {
    let host = Client::new();
    let named = (0..10).map(|n| format!(r#"{{"name":"/run-{n}","about":"Run it"}}"#)).collect::<Vec<_>>().join(",");
    let id = play(&host, &format!("{{\"after\":0,\"commands\":[{named}]}}\n{DONE}"));
    let mut app = open(&host);
    app.ask("resize 1280 420");
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    app.ask("commit /run-");
    see(&mut app, "\ntalk-dock menu-0 ");
    let within = |scene: &str, n: usize| {
        let (tab, row) = (rect_of(scene, &format!("tab {id} ")), rect_of(scene, &format!("talk-dock menu-{n} ")));
        assert!(row[1] >= tab[1] + tab[3], "{row:?} over {tab:?}\n{scene}");
        row
    };
    let scene = app.scene();
    let first = within(&scene, 0);
    assert!(!scene.contains("\ntalk-dock menu-9 "), "{scene}");
    // One up from the first is the last.
    press(&mut app, 0x7e, 0, ["\u{f700}"; 3]);
    see(&mut app, "\ntalk-dock menu-9 ");
    let scene = app.scene();
    let last = within(&scene, 9);
    assert!(last[3] >= first[3] && !scene.contains("\ntalk-dock menu-0 "), "{scene}");
    app.ask(&format!("wheel {} {} 50", last[0] + 40, last[1] + last[3] / 2));
    see(&mut app, "\ntalk-dock menu-0 ");
    assert_eq!(within(&app.scene(), 0), first);
}

#[test]
fn what_is_written_while_trust_is_asked_waits_for_the_agent_and_answers_nothing() {
    let host = Client::new();
    let script = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue","steer"],"form":"chat"}}
{"after":0,"hold":true,"set":[{"id":"trust-1","kind":"ask","of":"allow","trust":true,"title":"Do you trust this folder?","what":"/Users/ada/orbit","why":"Claude Code can read, change and run files here, and settings kept in the folder can run commands without asking.","choices":[{"id":"trust","name":"Trust and Go On","main":true},{"id":"deny","name":"Don’t Trust","no":true}],"state":"open"}]}
{"after":0,"set":[{"id":"i4","kind":"text","text":"Here."}]}
"#;
    let id = play(&host, script);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-card choice-trust ");
    std::thread::sleep(std::time::Duration::from_millis(300));
    app.ask("commit Then run the tests");
    std::thread::sleep(std::time::Duration::from_millis(1700));
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| host.ok(&["chat", "read", &id, "--json"]).contains("Then run the tests"));
    assert!(answer_of(&host, &id, "trust-1").is_none(), "words are no answer about trust");
    press(&mut app, 0x24, COMMAND, ["\r"; 3]);
    until(|| answer_of(&host, &id, "trust-1").is_some_and(|a| a.contains(r#""choice":"trust""#) && !a.contains("tests")));
    see(&mut app, " Trusted orbit · you, here");
}

/// The folders of a project with several repositories are asked about on one
/// card, each on a line of its own; one that lost its middle is said whole
/// under the pointer. One yes is for all of them, and names them.
#[test]
fn trust_is_asked_for_each_folder_of_a_project_on_one_card() {
    let host = Client::new();
    let script = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue","steer"],"form":"chat"}}
{"after":0,"hold":true,"set":[{"id":"trust-1","kind":"ask","of":"allow","trust":true,"title":"Do you trust these folders?","what":"FIRST, SECOND","folders":["FIRST","SECOND"],"why":"Claude Code can read, change and run files in these folders, and settings kept in them can run commands without asking.","choices":[{"id":"trust","name":"Trust and Go On","main":true},{"id":"deny","name":"Don’t Trust","no":true}],"state":"open"}]}
{"after":0,"set":[{"id":"i4","kind":"text","text":"Here."}]}
"#;
    let second = format!("/Users/ada/{}server", "customers/north/2026/".repeat(12));
    let id = play(&host, &script.replace("FIRST", "/Users/ada/web").replace("SECOND", &second));
    let mut app = open(&host);
    see(&mut app, "\ntalk-card choice-trust ");
    let scene = app.scene();
    let rows = [rect_of(&scene, "talk-folder 0 "), rect_of(&scene, "talk-folder 1 ")];
    assert!(scene.contains(" /Users/ada/web\n") && scene.contains(&format!(" {second}\n")), "{scene}");
    let card = rect_of(&scene, "talk-card card ");
    assert!(rows[1][1] >= rows[0][1] + rows[0][3], "one under the other: {rows:?}");
    assert!(rows.iter().all(|row| row[0] >= card[0] && row[0] + row[2] <= card[0] + card[2] && row[1] + row[3] <= card[1] + card[3]), "{rows:?} in {card:?}");
    let mut tip = |[x, y, _, height]: [i32; 4]| {
        app.ask(&format!("mouse move 0 {} {}", x + 20, y + height / 2));
        app.ask("tip").trim().to_owned()
    };
    until(|| tip(rows[1]) == format!("ok {second}"));
    // The one that is there whole has nothing to add.
    until(|| tip(rows[0]) == "ok");
    std::thread::sleep(std::time::Duration::from_millis(1700));
    app.click("talk-card choice-trust");
    until(|| answer_of(&host, &id, "trust-1").is_some_and(|a| a.contains(r#""choice":"trust""#)));
    see(&mut app, " Trusted web and server · you, here");
}

#[test]
fn words_written_while_an_approval_waits_go_with_its_no() {
    let host = Client::new();
    let id = play(&host, &approval(0));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask i3 0 0 0 0 allow");
    std::thread::sleep(std::time::Duration::from_millis(200));
    app.ask("commit Run only the idle bench");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| answer_of(&host, &id, "i3").is_some());
    let answer = answer_of(&host, &id, "i3").unwrap();
    assert!(answer.contains(r#""choice":"deny""#) && answer.contains(r#""words":"Run only the idle bench""#), "{answer}");
    assert_eq!(composer(&mut app), "");
}

/// What Claude Code asks in its Terminal is told first in the words of its
/// Status, and as a question with its answers under the same number once the
/// screen was read: an answer given then ended the window.
#[test]
fn a_question_told_in_words_before_its_answers_are_read_is_answered_here() {
    let words = r#""of":"allow","title":"Which panes count?","why":"Tabs · Split","choices":[],"action":{"id":"terminal","name":"Show Terminal"}"#;
    let question = r#""of":"choose","title":"Which panes count?","questions":[{"id":"q1","title":"Which panes count?","own":true,"choices":[{"id":"tabs","name":"Tabs"},{"id":"split","name":"Split"}]}]"#;
    for (how, given) in [("a number", r#""q1":["tabs"]"#), ("a press", r#""q1":["split"]"#), ("own words", r#""q1":["Both"]"#), ("Skip", r#""answers":{}"#)] {
        let host = Client::new();
        let script = format!(
            r#"{{"agent":"claude","name":"Claude Code"}}
{{"after":0,"state":{{"can":["stop","queue"],"form":"chat"}}}}
{{"after":0,"set":[{{"id":"i1","kind":"user","text":"Go","files":[],"state":"sent"}},{{"id":"i2","kind":"turn","began":0}},{{"id":"i3","kind":"ask","turn":"i2",{words},"state":"open"}}]}}
{{"after":3000,"hold":true,"set":[{{"id":"i3","kind":"ask","turn":"i2",{question},"state":"open"}}]}}
{{"after":0,"set":[{{"id":"i4","kind":"text","turn":"i2","text":"Thanks."}}]}}
"#
        );
        let id = play(&host, &script);
        let mut app = open(&host);
        app.ask("focus in");
        see(&mut app, "\ntalk-ask i3 0 0 0 0 allow");
        see(&mut app, "\ntalk-ask i3 0 0 0 0 choose");
        see(&mut app, "\ntalk-card option-2 ");
        std::thread::sleep(std::time::Duration::from_millis(1700));
        match how {
            "a number" => press(&mut app, 0x12, 0, ["1", "1", "!"]),
            "a press" => app.click("talk-card option-2"),
            "own words" => {
                app.ask("commit Both");
                see(&mut app, "\ntalk-own i3 ");
                press(&mut app, 0x24, 0, ["\r"; 3]);
            }
            _ => app.click("talk-card skip"),
        }
        until(|| answer_of(&host, &id, "i3").is_some());
        let answer = answer_of(&host, &id, "i3").unwrap();
        assert!(answer.contains(given), "{how}: {answer}");
        see(&mut app, "\ntalk-text i4 ");
    }
}

#[test]
fn a_question_is_answered_by_its_numbers_one_at_a_time() {
    let host = Client::new();
    let script = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Go","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":0}]}
{"after":0,"hold":true,"set":[{"id":"i3","kind":"ask","turn":"i2","of":"choose","title":"How should a hidden pane behave?","questions":[{"id":"q1","title":"How should a hidden pane behave?","own":true,"choices":[{"id":"keep","name":"Keep its last frame"},{"id":"drop","name":"Drop its frame"}]},{"id":"q2","title":"Which panes count?","many":true,"choices":[{"id":"tabs","name":"Tabs"},{"id":"min","name":"Minimized"},{"id":"split","name":"Split"}]}],"state":"open"}]}
{"after":0,"set":[{"id":"i4","kind":"text","turn":"i2","text":"Thanks."}]}
"#;
    let id = play(&host, script);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask i3 0 0 0 0 choose");
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(app.scene().contains("question 1 "), "{}", app.scene());
    // The question stands over the field, which stays under it for words of
    // one's own; nothing of the field sends while it asks.
    see(&mut app, "\ntalk-card card ");
    let scene = app.scene();
    let ([_, top, _, high], field) = (rect_of(&scene, "talk-card card "), rect_of(&scene, "talk-composer "));
    assert!(top + high <= field[1] && !scene.contains("talk-dock send"), "{scene}");
    press(&mut app, 0x12, 0, ["1", "1", "!"]);
    see(&mut app, "question 2 ");
    press(&mut app, 0x12, 0, ["1", "1", "!"]);
    press(&mut app, 0x14, 0, ["3", "3", "^"]);
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| answer_of(&host, &id, "i3").is_some());
    let answer = answer_of(&host, &id, "i3").unwrap();
    assert!(answer.contains(r#""q1":["keep"]"#) && answer.contains(r#""q2":["tabs","split"]"#), "{answer}");
}

/// Of several questions a choice is seen before the next comes, and another
/// press in that moment is for the same one. Back, the arrows and the row at
/// the card's foot go to any of them, each as it was left, and say what was
/// answered. With none left a choice is only shown: the button sends them all.
#[test]
fn a_choice_is_seen_back_goes_to_the_one_before_and_the_last_waits_for_its_button() {
    let host = Client::new();
    let script = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Go","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":0}]}
{"after":0,"hold":true,"set":[{"id":"i3","kind":"ask","turn":"i2","of":"choose","title":"Which shade?","questions":[{"id":"q1","title":"Which shade?","own":true,"choices":[{"id":"red","name":"Red"},{"id":"blue","name":"Blue"}]},{"id":"q2","title":"Which side?","own":true,"choices":[{"id":"left","name":"Left"},{"id":"right","name":"Right"}]},{"id":"q3","title":"Which way?","own":true,"choices":[{"id":"up","name":"Up"},{"id":"down","name":"Down"}]}],"state":"open"}]}
{"after":0,"set":[{"id":"i4","kind":"text","turn":"i2","text":"Thanks."}]}
"#;
    let id = play(&host, script);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-card option-2 ");
    std::thread::sleep(std::time::Duration::from_millis(500));
    let at = |scene: &str, option: usize| {
        let [x, y, w, h] = rect_of(scene, &format!("talk-card option-{option} "));
        ["down", "up"].map(|kind| format!("mouse {kind} 0 {} {}", x + w / 2, y + h / 2))
    };
    let scene = app.scene();
    assert!(!scene.contains("\ntalk-card back ") && !scene.contains("\ntalk-pointed ") && scene.contains("\ntalk-in-turn 1 0 0 0 0 Question 1 | \n"), "{scene}");
    app.at_once(&[at(&scene, 1), at(&scene, 2)].concat());
    see(&mut app, "question 2 at 0 chosen  ");
    app.click("talk-card back");
    see(&mut app, "question 1 at 1 chosen blue ");
    let [left, right, down] = [0x7b, 0x7c, 0x7d];
    press(&mut app, right, 0, [""; 3]);
    see(&mut app, "question 2 at 0 chosen  ");
    press(&mut app, 0x12, 0, ["1", "1", "!"]);
    see(&mut app, "question 3 at 0 chosen  ");
    press(&mut app, 0x13, 0, ["2", "2", "@"]);
    see(&mut app, "question 3 at 1 chosen down ");
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert_eq!(answer_of(&host, &id, "i3"), None);
    // Return is for the row the arrows went to, not for the one chosen before.
    press(&mut app, left, 0, [""; 3]);
    see(&mut app, "question 2 at 0 chosen left ");
    press(&mut app, down, 0, [""; 3]);
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "question 2 at 1 chosen right ");
    // The row at the foot says all that goes, and leads to each of them.
    let scene = app.scene();
    assert!(scene.contains("\ntalk-in-turn 1 0 0 0 0 Question 1 | Blue\n") && scene.contains("\ntalk-in-turn 2 0 0 0 0 Question 2 | Right\n"), "{scene}");
    app.click("talk-card step-1");
    see(&mut app, "question 1 at 1 chosen blue ");
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert_eq!(answer_of(&host, &id, "i3"), None);
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| answer_of(&host, &id, "i3").is_some());
    let answer = answer_of(&host, &id, "i3").unwrap();
    assert!([r#""q1":["blue"]"#, r#""q2":["right"]"#, r#""q3":["down"]"#].iter().all(|given| answer.contains(given)), "{answer}");
}

#[test]
fn a_chat_shows_its_terminal_from_the_tabs_menu() {
    let host = Client::new();
    let id = play(&host, DONE);
    let mut app = open(&host);
    see(&mut app, "\ntalk-said i1 ");
    // The menu in the chat's head has the same words for it.
    let more = app.menu_from(&format!("talk-more {id}"));
    assert_eq!(more.iter().filter(|row| row.contains("Terminal")).collect::<Vec<_>>(), ["Show Terminal"], "{more:?}");
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    let menu = app.menu_of(&format!("tab {id}"));
    assert_eq!(menu[..2], ["Show Terminal".to_owned(), "Rename…".to_owned()], "{menu:?}");
    // What belongs to a tab alone (0.30): the agent's panels are above its
    // field, and what goes on from a chat is in its head.
    assert!(menu.iter().any(|m| m == "Copy Last Answer") && !["Find…", "Compact", "New Conversation", "Status", "Continue with Another Agent…"].iter().any(|item| menu.iter().any(|m| m == item)), "{menu:?}");
    // A played chat has no agent of its own to go on as: the program says
    // so, and the window tells it.
    app.choose("Show Terminal");
    see(&mut app, "talk-warning 1 0 0 0 0 This agent cannot go on as a Terminal.");
    let _ = id;
    // What the agent said last is copied as it was written.
    app.menu_of(&format!("tab {id}"));
    app.choose("Copy Last Answer");
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(app.ask("copy").contains("cost **nothing** now"));
}

/// Claude Code typed in a shell, as most people start it: only its own word
/// names it. The Terminal's id, and what types there and waits for an answer.
pub(super) fn typed_claude(host: &Client) -> (String, impl Fn(&str, &str)) {
    let (id, say) = typed(host, "claude", include_str!("../chat/claude.pl"));
    say("claude", "Stand-in Claude Code in a terminal");
    say("begun in a terminal", "answered");
    (id, say)
}

/// A shell in a Terminal, where the agent `name` is the stand-in `script`.
pub(super) fn typed(host: &Client, name: &str, script: &str) -> (String, impl Fn(&str, &str)) {
    install_in(host, name, script);
    let path = format!("{}:/usr/bin:/bin", host.0.display());
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    let out = host.command(&["open", "--", "sh"]).env("PATH", path).env("PS1", "$ ").current_dir(folder).output().unwrap();
    let id = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    until_written(host, &id, "$");
    let terminal = id.clone();
    let say = move |words: &str, shown: &str| {
        host.ok(&["write", &terminal, &format!("{words}\r")]);
        until_written(host, &terminal, shown);
    };
    (id, say)
}

/// Waits until the agent in Terminal `id` is told of with `status`.
pub(super) fn told(host: &Client, id: &str, status: &str) {
    until(|| host.ok(&["agents"]).contains(&format!("live\t{id}\tclaude-code\t{status}\t")));
}

/// What a turn in a Terminal changed stands under it in its chat, as in any
/// chat, also of one that ran before anybody opened it. A press on the one
/// file it changed shows what it changed in it right there; with ⌘ held it is
/// Changes, of that turn alone.
#[test]
fn what_a_turn_in_a_terminal_changed_stands_under_it_in_its_chat() {
    let host = Client::new();
    std::fs::create_dir_all(host.0.join("Orbit")).unwrap();
    std::fs::write(host.0.join("Orbit/notes.txt"), "as committed\n").unwrap();
    for args in [&["init", "-q", "-b", "main"][..], &["add", "-A"], &["commit", "-q", "-m", "first"]] {
        super::list::git(&host, "Orbit", args);
    }
    std::thread::sleep(std::time::Duration::from_millis(400));
    let (_, say) = typed_claude(&host);
    say("writes notes.txt before", "wrote before");
    let mut app = open(&host);
    app.ask("focus in");
    show_chat(&mut app, " notes.txt +1 −1");
    say("writes new.txt after", "wrote after");
    changes(&mut app, " new.txt +1");
    let scene = app.scene();
    let under: Vec<&str> = scene.lines().filter(|line| line.starts_with("talk-changes ")).collect();
    assert_eq!(under.len(), 2, "{scene}");
    if let Ok(folder) = std::env::var("MOONSHIP_PAGE_PICTURES") {
        std::fs::create_dir_all(&folder).unwrap();
        for theme in ["dark", "light"] {
            app.ask(&format!("appearance {theme}"));
            app.ask(&format!("theme {theme}"));
            std::thread::sleep(std::time::Duration::from_millis(500));
            app.ask(&format!("frame {folder}/terminal-files-{theme}.png"));
        }
    }
    let turn = under[1].split(' ').nth(1).unwrap();
    let (button, change) = (format!("talk-changes {turn}"), format!("talk-box {turn}/changed "));
    app.click(&button);
    until(|| app.scene().lines().any(|line| line.starts_with(&change) && line.ends_with(" 1 + after")));
    let (x, y) = app.center_of(&button);
    app.ask(&format!("click {x} {y} 0 command"));
    see(&mut app, " A new.txt new file +1");
    let shown = app.scene();
    assert!(shown.lines().any(|l| l.starts_with("change source ") && l.ends_with(" Turn 3")) && !shown.contains("change head 1 "), "{shown}");
}

/// Over a conversation Chat | Terminal stands in the strip; on the page new
/// work is written on it is a part of the card, on the line of the agent it
/// is of and nowhere else.
#[test]
fn chat_and_terminal_stand_in_one_control_over_a_conversation_and_beside_the_agent_on_the_card() {
    let host = Client::new();
    let (id, say) = typed_claude(&host);
    say("status working", "told");
    told(&host, &id, "working");
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\nbutton show-terminal ");
    let forms = |scene: &str| (rect_of(scene, "button show-chat "), rect_of(scene, "button show-terminal "), scene.lines().find_map(|l| l.strip_prefix("forms strip ")).map(|l| l.split(' ').map(|n| n.parse::<i32>().unwrap()).collect::<Vec<_>>()));
    // The strip places its words by a near width until a frame has measured
    // them: read the control once it no longer moves.
    let steady = |app: &mut App| {
        let deadline = patience();
        let mut was = forms(&app.scene());
        loop {
            std::thread::sleep(std::time::Duration::from_millis(250));
            let now = forms(&app.scene());
            if now == was || std::time::Instant::now() > deadline {
                return now;
            }
            was = now;
        }
    };
    let over = steady(&mut app);
    // One control: Chat against Terminal, each a segment two points in
    // from its edge.
    let (chat, terminal, control) = &over;
    let control = control.as_ref().unwrap_or_else(|| panic!("no control: {}", app.scene()));
    assert_eq!((chat[0] + chat[2], chat[1], chat[3]), (terminal[0], terminal[1], terminal[3]));
    assert_eq!(control[..], [chat[0] - 4, chat[1] - 4, chat[2] + terminal[2] + 8, chat[3] + 8]);
    // On the page it is on the card, against each other in the same way,
    // between the agent and Start; the strip has none.
    app.ask("command 81");
    see(&mut app, "\nnew-form chat ");
    let scene = app.scene();
    assert!(!scene.contains("\nbutton show-chat ") && !scene.contains("\nbutton show-terminal ") && !scene.contains("\nforms strip "), "{scene}");
    let (chat, terminal) = (rect_of(&scene, "new-form chat "), rect_of(&scene, "new-form terminal "));
    assert_eq!((chat[0] + chat[2], chat[1], chat[3]), (terminal[0], terminal[1], terminal[3]));
    let (agent, start) = (rect_of(&scene, "chip agent "), rect_of(&scene, "button start "));
    assert!(agent[0] + agent[2] < chat[0] && terminal[0] + terminal[2] < start[0], "{scene}");
    let middle = |r: [i32; 4]| r[1] + r[3] / 2;
    assert!((middle(chat) - middle(agent)).abs() <= 2 && (middle(chat) - middle(start)).abs() <= 2, "{scene}");
    // Pictures of it over the conversation, each form chosen, for one who
    // asks for them.
    if let Ok(folder) = std::env::var("MOONSHIP_PAGE_PICTURES") {
        std::fs::create_dir_all(&folder).unwrap();
        app.ask("key down 35 0 1b 1b 1b");
        until(|| !app.scene().contains("new-workspace page "));
        for form in ["terminal", "chat"] {
            until(|| {
                app.click(&format!("button show-{form}"));
                app.scene().lines().any(|l| l.starts_with(&format!("button show-{form} ")) && l.ends_with(" shown"))
            });
            for theme in ["oled", "dark", "light"] {
                app.ask(if theme == "light" { "appearance light" } else { "appearance dark" });
                std::thread::sleep(std::time::Duration::from_millis(500));
                app.ask(&format!("theme {theme}"));
                std::thread::sleep(std::time::Duration::from_millis(300));
                let path = std::path::Path::new(&folder).join(format!("{theme}-conversation-{form}"));
                app.ask(&format!("frame {}.png", path.display()));
                std::fs::write(path.with_extension("txt"), app.scene()).unwrap();
            }
        }
    }
}

#[test]
fn a_conversation_in_a_terminal_shows_as_a_chat_and_back_while_its_agent_works_on() {
    let host = Client::new();
    let (id, say) = typed_claude(&host);
    say("status working", "told");
    told(&host, &id, "working");
    let mut app = open(&host);
    app.ask("focus in");
    // The Terminal, as it was, with the two forms named in its strip.
    see(&mut app, "\nbutton show-terminal ");
    let scene = app.scene();
    let shown = |scene: &str| scene.lines().filter(|l| l.starts_with("button show-") && l.ends_with(" shown")).map(|l| l.split(' ').nth(1).unwrap().to_owned()).collect::<Vec<_>>();
    assert!(shown(&scene) == ["show-terminal"] && scene.contains("\nbutton show-chat ") && !scene.contains("\ntalk-"), "{scene}");
    // The strip moves once as the panel comes: a press is tried again.
    until(|| {
        app.click("button show-chat");
        shown(&app.scene()) == ["show-chat"]
    });
    see(&mut app, "begun in a terminal");
    see(&mut app, "Terminal answer to: begun in a terminal");
    // Nothing was asked, and the agent was not stopped.
    assert!(!app.scene().contains("form question "), "{}", app.scene());
    say("and more of it", "answered");
    see(&mut app, "Terminal answer to: and more of it");
    assert!(!host.ok(&["read", &id]).contains("stopped"));
    told(&host, &id, "working");
    let menu = app.menu_of(&format!("tab {id}"));
    assert_eq!(menu[0], "Show Terminal", "{menu:?}");
    assert!(menu.iter().any(|item| item == "Copy Last Answer") && !menu.iter().any(|item| item == "Compact" || item == "New Conversation"), "{menu:?}");
    app.choose("Copy Last Answer");
    // The same key leads there and back, from the chat and from the Terminal.
    let switch = |app: &mut App| press(app, 0x11, COMMAND | OPTION, ["₺", "t", "T"]);
    switch(&mut app);
    until(|| shown(&app.scene()) == ["show-terminal"] && !app.scene().contains("\ntalk-text "));
    assert_eq!(app.menu_of(&format!("tab {id}"))[0], "Show as Chat");
    switch(&mut app);
    see(&mut app, "\ntalk-text ");
    // The next window shows it as this one did, and the Terminal once its
    // agent is gone.
    drop(app);
    let mut app = open(&host);
    see(&mut app, "Terminal answer to: and more of it");
    host.ok(&["write", &id, "/exit\r"]);
    until(|| !host.ok(&["layout"]).contains("talks "));
    until(|| !app.scene().contains("\ntalk-") && !app.scene().contains("\nbutton show-"));
}

/// Claude Code leaves a conversation to the background, where it goes on in
/// another session, and shows a list of those: its chat stays, as it goes on.
/// Then it shows one of them: the chat is never of another than its Terminal
/// shows.
#[test]
fn a_chat_is_of_the_conversation_its_terminal_shows_now() {
    let host = Client::new();
    let (id, say) = typed_claude(&host);
    say("box", "boxed");
    say("start Burns early burns", "started");
    let mut app = open(&host);
    app.ask("focus in");
    show_chat(&mut app, "Terminal answer to: begun in a terminal");
    host.ok(&["write", &id, "park Landing\r"]);
    until(|| host.ok(&["read", &id]).contains("describe a task for a new session"));
    see(&mut app, "Terminal answer to: begun in a terminal");
    app.ask("commit from the chat");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "Terminal answer to: from the chat");
    host.ok(&["write", &id, "park\r"]);
    until(|| host.ok(&["read", &id]).contains("describe a task for a new session"));
    host.ok(&["write", &id, "1"]);
    show_chat(&mut app, "Background answer to: early burns");
    assert!(!app.scene().contains("begun in a terminal"), "{}", app.scene());
    // What is written goes to the one shown.
    app.ask("commit and land");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "Terminal answer to: and land");
    // A window that looks again only once yet another is shown, as one that
    // slept, has the chat of that one, and nothing of the one before.
    app.hold(true);
    host.ok(&["write", &id, "park\r"]);
    until(|| host.ok(&["read", &id]).contains("describe a task for a new session"));
    host.ok(&["write", &id, "2"]);
    until(|| !host.ok(&["read", &id]).contains("describe a task for a new session"));
    app.hold(false);
    // Or it hears of the list first, and shows the Terminal till asked.
    show_chat(&mut app, "Terminal answer to: begun in a terminal");
    assert!(!app.scene().contains("early burns") && !app.scene().contains("and land"), "{}", app.scene());
    app.ask("commit and back");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "Terminal answer to: and back");
}

/// The program that follows a Terminal's conversation for its chat at
/// socket `.0`, as the window started it: ended at the test's end, whatever
/// came, before its Moonship.
pub(crate) struct Followed(pub(crate) std::path::PathBuf);

impl Drop for Followed {
    fn drop(&mut self) {
        use std::os::fd::AsRawFd;
        unsafe extern "C" {
            fn getsockopt(fd: i32, level: i32, name: i32, value: *mut std::ffi::c_void, len: *mut u32) -> i32;
        }
        let Ok(stream) = std::os::unix::net::UnixStream::connect(&self.0) else { return };
        // SOL_SOCKET and SO_PEERCRED: its pid, uid and gid.
        #[cfg(target_os = "linux")]
        let (level, name, mut value, mut len) = (1, 17, [0i32; 3], 12u32);
        // SOL_LOCAL and LOCAL_PEERPID.
        #[cfg(target_os = "macos")]
        let (level, name, mut value, mut len) = (0, 2, [0i32; 1], 4u32);
        // SAFETY: the buffer has room for what the option tells, and says how much.
        if unsafe { getsockopt(stream.as_raw_fd(), level, name, value.as_mut_ptr().cast(), &mut len) } != 0 {
            return;
        }
        let pid = value[0].to_string();
        let command = std::process::Command::new("ps").args(["-o", "command=", "-p", &pid]).output().map(|out| String::from_utf8_lossy(&out.stdout).into_owned()).unwrap_or_default();
        if command.contains(" chat follow ") {
            let _ = std::process::Command::new("kill").args(["-KILL", &pid]).status();
        }
    }
}

/// Words for Claude Code stopped behind its shell wait there, and say why
/// under their bubble with Don't Send and Show Terminal: Don't Send gives
/// them back to the field, and nothing of them reaches the Terminal.
#[test]
fn words_for_claude_code_stopped_behind_its_shell_say_why_and_dont_send_gives_them_back_to_the_field() {
    let host = Client::new();
    install_in(&host, "claude", include_str!("../chat/claude.pl"));
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    let path = format!("{}:/usr/bin:/bin", host.0.display());
    let out = host.command(&["open", "--", "bash", "--noprofile", "--norc", "-i"]).env("PATH", path).env("PS1", "$ ").current_dir(&folder).output().unwrap();
    let id = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    let say = |words: &str, shown: &str| {
        host.ok(&["write", &id, &format!("{words}\r")]);
        until(|| host.ok(&["read", &id]).contains(shown));
    };
    say("claude", "Stand-in Claude Code in a terminal");
    say("begun in a terminal", "answered");
    say("box", "boxed");
    let mut app = open(&host);
    app.ask("focus in");
    show_chat(&mut app, "Terminal answer to: begun in a terminal");
    let _followed = Followed(host.0.join(format!("r/chat/{id}.sock")));
    // Ctrl-Z: the shell has the Terminal now.
    host.ok(&["write", &id, "\u{1a}"]);
    until(|| host.ok(&["read", &id]).contains("Stopped"));
    app.ask("commit for the one stopped");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "\ntalk-held ");
    if let Ok(folder) = std::env::var("MOONSHIP_PAGE_PICTURES") {
        std::fs::create_dir_all(&folder).unwrap();
        app.ask("resize 1360 850");
        app.ask("appearance dark");
        std::thread::sleep(std::time::Duration::from_millis(500));
        app.ask("theme dark");
        std::thread::sleep(std::time::Duration::from_millis(300));
        see(&mut app, "\ntalk-held ");
        let path = std::path::Path::new(&folder).join("dark-chat-held");
        app.ask(&format!("frame {}.png", path.display()));
        std::fs::write(path.with_extension("txt"), app.scene()).unwrap();
    }
    let scene = app.scene();
    let said = scene.lines().find(|l| l.starts_with("talk-said ") && l.ends_with("for the one stopped")).unwrap_or_else(|| panic!("{scene}")).split(' ').nth(1).unwrap().to_owned();
    let why = scene.lines().find_map(|l| l.strip_prefix(&format!("talk-held {said} "))).map(|l| l.splitn(5, ' ').nth(4).unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" "));
    assert_eq!(why.as_deref(), Some(format!("Claude Code in Terminal {id} is stopped or behind another program. It is typed once Claude Code is in front again.").as_str()), "{scene}");
    assert!(scene.contains(&format!("\ntalk-held {said}/dont-send ")) && scene.contains(&format!("\ntalk-held {said}/show-terminal ")), "{scene}");
    assert!(!host.ok(&["read", &id]).contains("for the one stopped"));
    // Taken back: in the field, and out of the conversation.
    app.click(&format!("talk-held {said}/dont-send"));
    until(|| written(&app.scene()).as_deref() == Some("for the one stopped"));
    until(|| !app.scene().contains(&format!("\ntalk-said {said} ")));
    // Nothing of it was typed: not into the shell, nor into Claude Code
    // once it is in front again.
    assert!(!host.ok(&["read", &id]).contains("for the one stopped"));
    host.ok(&["write", &id, "fg\r"]);
    std::thread::sleep(std::time::Duration::from_millis(2500));
    let screen = host.ok(&["read", &id]);
    assert!(!screen.contains("for the one stopped"), "{screen}");
}

#[test]
fn a_conversation_in_a_terminal_of_another_computer_shows_as_a_chat_too() {
    let pair = Pair::new();
    let (_, say) = typed_claude(&pair.there);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    show_chat(&mut app, "Terminal answer to: begun in a terminal");
    // Lost and back, it is the same conversation, still shown as a chat.
    pause_bridge(&pair).disconnect();
    see(&mut app, "lost The connection to the chat was lost.");
    until(|| app.scene().contains("lost no"));
    say("and more of it", "answered");
    see(&mut app, "Terminal answer to: and more of it");
    assert_eq!(app.scene().matches("Terminal answer to: begun in a terminal").count(), 1, "{}", app.scene());
}

/// Waits until a turn says under it that it changed `what`: its step says it,
/// too, and before that.
pub(super) fn changes(app: &mut App, what: &str) {
    until(|| app.scene().lines().any(|line| line.starts_with("talk-changes ") && line.ends_with(what)));
}

/// Presses the button that shows the Terminal in front as a chat, until the
/// window has `what`: it is there only while the Terminal has a conversation.
pub(super) fn show_chat(app: &mut App, what: &str) {
    until(|| {
        app.answer("click-on button show-chat");
        app.scene().contains(what)
    });
}

/// Says `words` in the chat in front, and gives what that asks its main
/// answer. A card takes no key at first: what is pressed was meant for
/// before it.
fn answer(app: &mut App, words: &str, title: &str) {
    app.ask(&format!("commit {words}"));
    press(app, 0x24, 0, ["\r"; 3]);
    let mut asked = String::new();
    until(|| {
        asked = app.scene().lines().find(|l| l.starts_with("talk-ask ") && l.contains(title) && l.ends_with("guarded false")).unwrap_or_default().to_owned();
        !asked.is_empty()
    });
    let mut parts = asked.split(' ');
    let (id, of) = (parts.nth(1).unwrap_or_default().to_owned(), parts.nth(4).unwrap_or_default());
    if of == "allow" {
        takes_a_yes(app, &id);
    }
    press(app, 0x24, COMMAND, ["\r"; 3]);
}

/// Waits until a yes to the approval `id` counts: only once what it allows
/// was drawn to its end, and a card that came unguarded stands in the scene a
/// frame before it is drawn.
pub(super) fn takes_a_yes(app: &mut App, id: &str) {
    until(|| app.scene().lines().any(|l| l.starts_with(&format!("talk-code {id} ")) && l.contains(" seen true ")));
}

/// Antigravity typed in a shell: its conversation is a chat from its first
/// message on, and the files its answers name open as Files opens them, one
/// that is not in the project where it is.
#[test]
fn an_antigravity_in_a_terminal_shows_as_a_chat_whose_links_open_files() {
    let host = Client::new();
    let (id, say) = typed(&host, "agy", include_str!("../chat/agy.pl"));
    say("agy", "Stand-in Antigravity in a terminal");
    let folder = host.0.join("Orbit").canonicalize().unwrap();
    std::fs::write(folder.join("my notes.md"), "# Notes\nIdle frames.\n").unwrap();
    let mut app = open(&host);
    app.ask("focus in");
    assert!(!app.scene().contains("\nbutton show-"), "nothing was said yet: {}", app.scene());
    // It sets no title: its tab has its name for as long as it is there.
    let called = |app: &mut App, name: &str| {
        let mut tab = String::new();
        let deadline = patience();
        while !tab.ends_with(&format!(" {name}")) {
            assert!(std::time::Instant::now() < deadline, "not {name}: {tab}");
            tab = app.scene().lines().find(|l| l.starts_with(&format!("tab {id} "))).unwrap_or_default().to_owned();
        }
    };
    called(&mut app, "Antigravity");
    say("begun in a terminal", "You said: begun in a terminal");
    show_chat(&mut app, "You said: begun in a terminal");
    see(&mut app, "Gemini 4 Neon (Low)");
    answer(&mut app, "approve cargo bench", "Run this command?");
    until(|| host.ok(&["read", &id]).contains("Answered from another device."));
    see(&mut app, "Finished.");
    let follow = |app: &mut App, name: &str, address: &str| {
        app.ask(&format!("commit link {name} {address}"));
        press(app, 0x24, 0, ["\r"; 3]);
        let words = format!(" {name} is there.");
        see(app, &words);
        until(|| {
            // It moves up as its turn ends.
            let scene = app.scene();
            // It stands over the chat a moment after the press.
            if scene.contains("\nover-file") {
                return true;
            }
            let row = scene.lines().find(|l| l.starts_with("talk-text ") && l.ends_with(&words)).unwrap().to_owned();
            let [x, y, _, h] = rect_of(&scene, &row);
            app.ask(&format!("click {} {}", x + 8, y + h / 2));
            app.ask("links").contains("/elsewhere.md") || app.scene().contains("\nover-file") || app.scene().contains("elsewhere.md is no longer there.")
        });
    };
    // A file outside the project that is not there says so (0.31).
    follow(&mut app, "elsewhere", "file:///w/elsewhere.md");
    assert!(app.scene().contains("elsewhere.md is no longer there."), "{}", app.scene());
    assert!(!app.scene().contains("\nfile-"), "{}", app.scene());
    follow(&mut app, "notes", &format!("file://{}/my%20notes.md#L2", folder.display()));
    until(|| app.scene().lines().any(|l| l.starts_with("over-file") && l.contains("my notes.md")));
    host.ok(&["write", &id, "/exit\r"]);
    called(&mut app, "sh");
}

/// What a Codex or an Antigravity in a Terminal of another computer says is
/// a chat here, too: read, written to and answered through the Bridge.
#[test]
fn a_codex_and_an_antigravity_on_the_host_are_chats_through_the_bridge() {
    let pair = Pair::new();
    for (name, script, title) in [
        ("agy", include_str!("../chat/agy.pl"), "Stand-in Antigravity in a terminal"),
        ("codex", include_str!("../chat/shared.pl"), "Stand-in Codex in a terminal"),
    ] {
        let (id, say) = typed(&pair.there, name, script);
        say(name, title);
        say("begun in a terminal", "You said: begun in a terminal");
        let here = |args: &[&str]| pair.here.command(&[&["--on", "studio", "chat"], args].concat()).env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())).output().unwrap();
        until(|| String::from_utf8_lossy(&here(&["read", &id]).stdout).contains("You said: begun in a terminal"));
        assert!(here(&["send", &id, "approve cargo bench"]).status.success());
        until(|| pair.there.ok(&["read", &id]).contains("cargo bench"));
        let mut ask = String::new();
        until(|| {
            let read = String::from_utf8_lossy(&here(&["read", &id, "--json"]).stdout).into_owned();
            ask = read.lines().find(|l| l.contains(r#""kind":"ask""#) && l.contains(r#""state":"open""#)).unwrap_or_default().to_owned();
            !ask.is_empty()
        });
        let ask = ask.split(r#""id":""#).nth(1).and_then(|rest| rest.split('"').next()).unwrap().to_owned();
        let answered = here(&["answer", &id, &ask, "allow"]);
        assert!(answered.status.success(), "{name}: {answered:?}");
        until(|| pair.there.ok(&["read", &id]).contains("Finished."));
        until(|| String::from_utf8_lossy(&here(&["read", &id]).stdout).contains("Finished."));
    }
}

/// Codex typed in a shell: its conversation is a chat from its first message
/// on, with its own model and modes, and what it asks is answered there.
#[test]
fn a_codex_in_a_terminal_shows_as_a_chat_with_its_own_choices_and_cards() {
    let host = Client::new();
    let (id, say) = typed(&host, "codex", include_str!("../chat/shared.pl"));
    say("codex", "Stand-in Codex in a terminal");
    let mut app = open(&host);
    app.ask("focus in");
    assert!(!app.scene().contains("\nbutton show-"), "nothing was said yet: {}", app.scene());
    say("begun in a terminal", "You said: begun in a terminal");
    show_chat(&mut app, "You said: begun in a terminal");
    see(&mut app, "\ntalk-dock model ");
    app.click("talk-dock model");
    see(&mut app, "\nagent-picker fixed ");
    let unticked = |values: Vec<String>| values.into_iter().map(|value| value.trim_start_matches('*').to_owned()).collect::<Vec<_>>();
    assert_eq!(unticked(held_values(&mut app, "model")), ["GPT-6.3-Astra | Our most capable", "GPT-6-Mini"]);
    assert_eq!(unticked(held_values(&mut app, "effort")), ["Low", "Medium", "High"]);
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    until(|| !app.scene().contains("\nagent-picker "));
    // Planning first is a row of the access chip's menu, ticked while on.
    see(&mut app, "\ntalk-dock access ");
    assert!(app.scene().contains("plan off"), "{}", app.scene());
    assert!(app.menu_from("talk-dock access").iter().any(|row| row.starts_with("Plan First")));
    assert!(!app.scene().lines().any(|l| l.starts_with("context-holds ") && l.contains(" Plan First")), "{}", app.scene());
    app.choose("Plan First");
    see(&mut app, "plan on");
    answer(&mut app, "plan it", "Implement this plan?");
    see(&mut app, "You said: Implement the plan.");
    answer(&mut app, "approve cargo bench", "Run this command?");
    until(|| host.ok(&["read", &id]).contains("answered"));
    see(&mut app, "Finished.");
    // Another conversation has its own chat, from its first message on.
    say("/new", "a new conversation");
    until(|| !app.scene().contains("\ntalk-") && !app.scene().contains("\nbutton show-"));
    // One that goes on where nobody else can join it says so, and how to
    // come to it: in the Terminal.
    say("/elsewhere", "not here");
    say("another one", "You said: another one");
    show_chat(&mut app, "\ntalk-state ");
    see(&mut app, "lost This Codex runs by itself, so its conversation is in the Terminal only.");
}

#[test]
fn what_can_only_be_answered_in_the_terminal_leads_there() {
    let host = Client::new();
    let (id, say) = typed_claude(&host);
    say("status working", "told");
    let mut app = open(&host);
    app.ask("focus in");
    until(|| app.menu_of(&format!("tab {id}")).first().is_some_and(|item| item == "Show as Chat"));
    app.choose("Show as Chat");
    see(&mut app, "\ntalk-text ");
    host.ok(&["write", &id, "status blocked permission\r"]);
    see(&mut app, "\ntalk-card choice-terminal ");
    // Its button and its key both lead there; Return alone does nothing.
    press(&mut app, 0x24, 0, ["\r"; 3]);
    assert!(app.scene().contains("\ntalk-card choice-terminal "));
    app.click("talk-card choice-terminal");
    until(|| !app.scene().contains("\ntalk-"));
    assert!(app.scene().lines().any(|l| l.starts_with("button show-terminal ") && l.ends_with(" shown")), "{}", app.scene());
    app.click("button show-chat");
    see(&mut app, "\ntalk-card choice-terminal ");
    press(&mut app, 0x24, COMMAND, ["\r"; 3]);
    until(|| !app.scene().contains("\ntalk-"));
}

/// An approval its Terminal's screen shows whole has its answers in the chat:
/// ⌘Return presses the number of the main one there.
#[test]
fn an_approval_the_terminal_shows_is_answered_from_the_chat() {
    let host = Client::new();
    let (id, say) = typed_claude(&host);
    let mut app = open(&host);
    app.ask("focus in");
    until(|| app.menu_of(&format!("tab {id}")).first().is_some_and(|item| item == "Show as Chat"));
    app.choose("Show as Chat");
    see(&mut app, "\ntalk-text ");
    // Drawn as Claude Code draws, at the size the window gave it.
    say("box", "boxed");
    let file = host.0.join("Orbit/b.txt");
    let record = format!(
        r#"{{"parentUuid":"before","isSidechain":false,"type":"assistant","message":{{"id":"m-a1","role":"assistant","content":[{{"type":"tool_use","id":"toolu_1","name":"Write","input":{{"file_path":"{}","content":"y\n"}}}}],"stop_reason":"tool_use"}},"uuid":"a1","timestamp":"2026-12-16T15:03:01.000Z"}}"#,
        file.display()
    );
    std::fs::create_dir_all(host.0.join("records")).unwrap();
    std::fs::write(host.0.join("records/ask.jsonl"), format!("{record}\n")).unwrap();
    say("status working", "told");
    say("append ask", "appended");
    host.ok(&["write", &id, "status blocked kind=permission\r"]);
    host.ok(&["write", &id, "menu\r"]);
    see(&mut app, "\ntalk-card choice-1 ");
    press(&mut app, 0x24, COMMAND, ["\r"; 3]);
    until(|| std::fs::read_to_string(host.0.join("claude.log")).is_ok_and(|log| log.lines().any(|l| l == "chose 1")));
    until(|| host.ok(&["chat", "read", &id, "--json"]).lines().any(|l| l.contains(r#""kind":"ask""#) && l.contains(r#""state":"answered""#) && l.contains(r#""choice":"1""#)));
}

/// Claude Code's own questions come one after another, each on its card: a
/// double click answers one of them, and an answer that does not go says why
/// and leaves what was chosen.
#[test]
fn questions_asked_in_a_terminal_are_answered_one_after_another() {
    let host = Client::new();
    let (id, say) = typed_claude(&host);
    let questions = r#"[{"question":"Which database?","header":"Database","multiSelect":false,"options":[{"label":"SQLite","description":"One file."},{"label":"PostgreSQL","description":"A server."}]},{"question":"Which checks?","header":"Checks","multiSelect":true,"options":[{"label":"Tests","description":"All."},{"label":"Clippy","description":"Strict."}]},{"question":"Where to?","header":"Release","multiSelect":false,"options":[{"label":"GitHub","description":"As a release."},{"label":"Nowhere","description":"It stays."}]}]"#;
    std::fs::create_dir_all(host.0.join("records")).unwrap();
    std::fs::write(host.0.join("records/three.jsonl"), questions).unwrap();
    let mut app = open(&host);
    app.ask("focus in");
    until(|| app.menu_of(&format!("tab {id}")).first().is_some_and(|item| item == "Show as Chat"));
    app.choose("Show as Chat");
    see(&mut app, "\ntalk-text ");
    say("box", "boxed");
    let log = || std::fs::read_to_string(host.0.join("claude.log")).unwrap();
    let chose = |key: &str| log().lines().filter(|l| *l == format!("chose {key}")).count();
    host.ok(&["write", &id, "ask three\r"]);
    see(&mut app, " 0 0 0 0 1 of 3");
    // The scene says the question from the chat's state at once; its rows
    // are where the next frame draws them: pressed once they are drawn.
    see(&mut app, "\ntalk-card option-2 ");
    // The second press meets the card, the next one, or neither.
    let (x, y) = app.center_of("talk-card option-2");
    for _ in 0..2 {
        app.ask(&format!("click {x} {y}"));
    }
    see(&mut app, " 0 0 0 0 2 of 3");
    see(&mut app, "\ntalk-card option-2 ");
    // Nor is a press that began on the one before, or a key meant for it.
    app.ask("click-on talk-card option-2");
    press(&mut app, 0x13, 0, ["2", "2", "\""]);
    assert!(app.scene().contains("choose Which checks? question 1 at 0 chosen  guarded false"), "{}", app.scene());
    // The way to the Terminal is not offered while nothing went wrong.
    assert!(!app.scene().contains("talk-card choice-terminal "));
    std::thread::sleep(std::time::Duration::from_millis(500));
    press(&mut app, 0x12, 0, ["1", "1", "!"]);
    see(&mut app, "choose Which checks? question 1 at 0 chosen choice-1 ");
    // Words typed there meanwhile are the person's: nothing is pressed.
    let type_there = |keys: &[&str]| {
        for key in keys {
            host.ok(&["write", &id, key]);
            std::thread::sleep(std::time::Duration::from_millis(120));
        }
    };
    type_there(&["\x1b[B", "\x1b[B", "half"]);
    until(|| host.ok(&["read", &id]).contains("half"));
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "\ntalk-refused ");
    see(&mut app, "\ntalk-card choice-terminal ");
    assert!(app.scene().contains("There is an unsent answer in the Terminal.") && app.scene().contains("chosen choice-1 "), "{}", app.scene());
    // Answered there, the next comes: what was said of the last is gone, and
    // a press held meanwhile isn't for it.
    let (x, y) = app.center_of("talk-card option-1");
    app.ask(&format!("mouse down 0 {x} {y}"));
    type_there(&["\x1b[B", "\r"]);
    see(&mut app, " 0 0 0 0 3 of 3");
    see(&mut app, "question 1 at 0 chosen  guarded false");
    app.ask(&format!("mouse up 0 {x} {y}"));
    assert!(!app.scene().contains("talk-refused ") && app.scene().contains("chosen  guarded false"), "{}", app.scene());
    // The last waits for its button.
    app.click("talk-card option-1");
    see(&mut app, "question 1 at 0 chosen choice-1 ");
    app.click("talk-card answer");
    see(&mut app, "Send these answers?");
    assert_eq!((chose("2"), chose("1")), (1, 1), "{}", log());
    std::thread::sleep(std::time::Duration::from_millis(500));
    press(&mut app, 0x24, COMMAND, ["\r"; 3]);
    until(|| log().contains("answers Which database? = PostgreSQL; Which checks? = half; Where to? = GitHub"));
    // What was decided stays in sight once the turn is over.
    see(&mut app, "Which database?  PostgreSQL · you, here");
    see(&mut app, "Which checks?  half · you, on Terminal");
    see(&mut app, "Where to?  GitHub · you, here");
}

/// A window on a Claude Code in its Terminal, shown as a chat, that asks one
/// question with two choices at "ask one".
pub(super) fn one_question(host: &Client) -> (App, String) {
    let (id, say) = typed_claude(host);
    let question = r#"[{"question":"Tea or coffee?","header":"Drink","multiSelect":false,"options":[{"label":"Tea","description":"Hot."},{"label":"Coffee","description":"Hot, too."}]}]"#;
    std::fs::create_dir_all(host.0.join("records")).unwrap();
    std::fs::write(host.0.join("records/one.jsonl"), question).unwrap();
    let mut app = open(host);
    app.ask("focus in");
    until(|| app.menu_of(&format!("tab {id}")).first().is_some_and(|item| item == "Show as Chat"));
    app.choose("Show as Chat");
    see(&mut app, "\ntalk-text ");
    say("box", "boxed");
    (app, id)
}

/// One's own words are written in the field under the card, after the
/// choices. Nothing that was not chosen or written goes as an answer, which
/// would stop the agent; and what was written before the question came is
/// never its answer: the first Return sends it as a message that waits its
/// turn (0.31).
#[test]
fn an_answer_of_one_s_own_is_written_in_its_row_and_an_empty_one_never_goes() {
    let host = Client::new();
    let (mut app, id) = one_question(&host);
    let log = || std::fs::read_to_string(host.0.join("claude.log")).unwrap();
    app.ask("commit For later");
    // Typed on as the card comes, it is for the composer still.
    host.ok(&["write", &id, "ask one\r"]);
    let deadline = patience();
    while !app.scene().contains("\ntalk-ask ") {
        press(&mut app, 0x2d, 0, ["n", "n", "N"]);
        assert!(std::time::Instant::now() < deadline, "no card");
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
    press(&mut app, 0x12, 0, ["1", "1", "!"]);
    press(&mut app, 0x24, 0, ["\r"; 3]);
    let scene = app.scene();
    assert!(scene.contains("at 0 chosen  guarded true") && scene.lines().any(|l| l.starts_with("talk-composer ") && l.contains(" For latern") && l.ends_with("n1")), "{scene}");
    see(&mut app, "at 0 chosen  guarded false");
    // On past the choices, to one's own words. The first Return sends what
    // stood in the field to wait its turn, and chooses nothing.
    let row = |app: &mut App| rect_of(&app.scene(), "talk-own ");
    press(&mut app, 0x7e, 0, ["\u{f700}"; 3]);
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "Your message waits its turn: it goes once this question is answered.");
    assert!(app.scene().lines().any(|l| l.starts_with("talk-composer ") && l.ends_with(' ')) && app.scene().contains(" at 2 chosen  "), "{}", app.scene());
    // Return then begins to write one's own words, and sends nothing that is
    // empty. Nor does the button.
    for _ in 0..2 {
        press(&mut app, 0x24, 0, ["\r"; 3]);
    }
    app.click("talk-card answer");
    until(|| row(&mut app)[3] > 0);
    let [_, _, _, one] = row(&mut app);
    assert!(app.scene().contains(" written \n"), "{}", app.scene());
    // As much as it needs, in as many lines as that takes, in the field
    // under the card.
    app.ask(&format!("commit {}", "Water, as cold as it can be had here, and a slice of lemon in it. ".repeat(3)));
    until(|| row(&mut app)[3] > one);
    // While it is as high as it was for one line less, its first is out of
    // sight.
    let [_, _, _, less] = row(&mut app);
    press(&mut app, 0x24, SHIFT, ["\r"; 3]);
    press(&mut app, 0x13, 0, ["2", "2", "\""]);
    until(|| row(&mut app)[3] > less);
    let scene = app.scene();
    let ([_, y, _, _], [_, top, _, card]) = (rect_of(&scene, "talk-own "), rect_of(&scene, "talk-card card "));
    assert!(top + card <= y && scene.contains("lemon in it. ⏎2\n"), "{scene}");
    // A press in it puts the cursor there: on its first line, a quarter of
    // the field at its smallest. It can still be on its way to its place.
    until(|| {
        let [x, y, _, _] = row(&mut app);
        app.ask(&format!("click {} {}", x + 1, y + one / 4));
        row(&mut app)[..2] == [x, y]
    });
    press(&mut app, 0x2f, 0, [".", ".", ":"]);
    assert!(app.scene().contains(" written .Water, as cold"), "{}", app.scene());
    // Up from its first line are the choices; the words wait in the field.
    press(&mut app, 0x7e, 0, ["\u{f700}"; 3]);
    assert!(app.scene().contains(" at 1 chosen ") && app.scene().contains(" left .Water, as cold"), "{}", app.scene());
    // A press in the field writes in it again, where it was pressed.
    see(&mut app, "\ntalk-card own ");
    let [x, y, _, _] = rect_of(&app.scene(), "talk-card own ");
    app.ask(&format!("click {} {}", x + 1, y + one / 4));
    assert!(app.scene().contains(" written .Water, as cold"), "{}", app.scene());
    // Escape leaves the words, and is no answer: Claude goes on asking.
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    assert!(app.scene().contains(" at 2 chosen ") && app.scene().contains(" left .Water, as cold"), "{}", app.scene());
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!log().contains("esc") && !log().contains("chose") && !log().contains("answers"), "{}", log());
    // A letter begins to write, at the caret; the button sends what is
    // written.
    press(&mut app, 0x2c, 0, ["!", "!", "?"]);
    let written = app.scene();
    assert!(written.contains(" written !.Water, as cold"), "{written}");
    app.click("talk-card answer");
    until(|| log().contains("answers Tea or coffee? = !.Water, as cold"));
    assert!(!log().contains("esc"), "{}", log());
    // What was written before the question went as a message of its own.
    until(|| host.ok(&["chat", "read", &id]).contains("For latern"));
    assert!(!log().contains("answers Tea or coffee? = For later"), "{}", log());
}

/// With one question alone, Stop stops the agent; what was written for the
/// question can then be said as a message.
#[test]
fn stop_at_a_question_leaves_what_was_written_for_it_in_the_composer() {
    let host = Client::new();
    let (mut app, id) = one_question(&host);
    host.ok(&["write", &id, "ask one\r"]);
    // Its keys are its own once it is drawn.
    see(&mut app, "\ntalk-card option-2 ");
    press(&mut app, 0x14, 0, ["3", "3", "^"]);
    app.ask("commit Neither, we walk");
    see(&mut app, " written Neither, we walk");
    app.click("talk-card skip");
    until(|| std::fs::read_to_string(host.0.join("claude.log")).unwrap().contains("esc"));
    until(|| app.scene().lines().any(|l| l.starts_with("talk-composer ") && l.ends_with(" Neither, we walk")));
}

/// Words that go with a no tell what to do instead; a yes leaves them in the
/// composer.
#[test]
fn a_yes_leaves_what_is_written_and_a_no_takes_it_along() {
    for (key, choice) in [(0x24, "allow"), (0x35, "deny")] {
        let host = Client::new();
        let id = play(&host, &approval(0));
        let mut app = open(&host);
        app.ask("focus in");
        see(&mut app, "\ntalk-ask i3 0 0 0 0 allow");
        app.ask("commit Use the smaller one");
        if choice == "allow" {
            takes_a_yes(&mut app, "i3");
            press(&mut app, key, COMMAND, ["\r"; 3]);
        } else {
            app.click("talk-card choice-deny");
        }
        until(|| answer_of(&host, &id, "i3").is_some());
        let answer = answer_of(&host, &id, "i3").unwrap();
        let written = |app: &mut App| app.scene().lines().any(|l| l.starts_with("talk-composer ") && l.ends_with(" Use the smaller one"));
        assert!(answer.contains(&format!(r#""choice":"{choice}""#)) && answer.contains("Use the smaller one") == (choice == "deny"), "{answer}");
        until(|| written(&mut app) == (choice == "allow"));
    }
}

/// A chat that has its Terminal starts the agent anew in its other form: at
/// work it is asked about first. A No leaves it alone, a Yes stops it as one
/// Esc does.
#[test]
fn a_chat_shown_in_its_terminal_comes_back_at_work_only_with_a_yes() {
    let host = Client::new();
    let (id, say) = typed_claude(&host);
    say("status done", "told");
    told(&host, &id, "done");
    let chat = host.ok(&["chat", "continue", &id]).trim().to_owned();
    until(|| host.run(&["chat", "form", &chat, "terminal"]).status.success());
    let say = |words: &str, shown: &str| {
        host.ok(&["write", &chat, &format!("{words}\r")]);
        until(|| host.ok(&["read", &chat]).contains(shown));
    };
    until(|| host.ok(&["read", &chat]).contains("Stand-in Claude Code in a terminal"));
    say("status working", "told");
    until(|| host.ok(&["agents"]).lines().any(|l| l.starts_with(&format!("live\t{chat}\t")) && l.contains("\tworking\t")));
    let mut app = open(&host);
    until(|| app.menu_of(&format!("tab {chat}")).first().is_some_and(|item| item == "Show as Chat"));
    app.choose("Show as Chat");
    see(&mut app, "\nform question ");
    let asked = app.scene();
    assert!(asked.contains(" Claude Code is not done yet.\n") && asked.contains("form-says Busy This stops what it does now."), "{asked}");
    app.click("form cancel");
    assert!(!app.scene().contains("form question ") && !host.ok(&["read", &chat]).contains("stopped"));
    app.click("button show-chat");
    app.click("form confirm");
    see(&mut app, "\ntalk-composer ");
    until(|| host.ok(&["chat", "read", &chat]).contains("Terminal answer to: begun in a terminal"));
}

/// A stand-in Claude Code where the computer finds it: it can be a chat
/// there.
fn with_claude(host: &Client) {
    install_in(host, "claude", "#!/bin/sh\nexec cat\n");
    let out = host.command(&["open", "--", "cat"]).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).output().unwrap();
    assert!(out.status.success(), "{out:?}");
}

#[test]
fn agents_open_as_the_settings_say_and_the_other_form_is_a_line_away() {
    let host = Client::new();
    with_claude(&host);
    let mut app = open(&host);
    see(&mut app, "\nbutton new-tab ");
    let chats = || host.ok(&["layout"]).lines().filter(|l| l.starts_with("chat ")).count();
    let tabs = || host.ok(&["layout"]).lines().filter(|l| l.starts_with("tab ")).count();
    // Everybody starts with Terminals; at the foot of the card "+" opens
    // the other form is a press away. It comes once the window knows which
    // agents can be chats.
    until(|| {
        app.new_tab();
        app.scene().contains("\npicker-open-as chat ")
    });
    let rows = app.new_tab();
    assert!(rows.iter().filter(|m| *m == "Claude Code").count() == 1, "{rows:?}");
    assert!(app.scene().lines().any(|l| l.starts_with("picker-open-as terminal ") && l.ends_with(" chosen")), "{}", app.scene());
    app.pick("Claude Code");
    until(|| tabs() == 2);
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(chats(), 0, "{}", host.ok(&["layout"]));
    assert!(!host.0.join("config/settings").exists());
    // A press on it chooses for the next start alone, and closed it is
    // nothing; once one started so, chats are what follows, and the
    // settings say so.
    let as_chat = |app: &mut App| app.scene().lines().any(|l| l.starts_with("picker-open-as chat ") && l.ends_with(" chosen"));
    app.new_tab();
    app.click("picker-open-as chat");
    until(|| as_chat(&mut app));
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\nagent-picker "));
    app.new_tab();
    assert!(!as_chat(&mut app), "{}", app.scene());
    app.click("picker-open-as chat");
    until(|| as_chat(&mut app));
    assert!(!host.0.join("config/settings").exists());
    app.pick("Claude Code");
    until(|| std::fs::read_to_string(host.0.join("config/settings")).is_ok_and(|t| t.contains("agents-open-as = chat")));
    let deadline = patience();
    while chats() == 0 {
        assert!(std::time::Instant::now() < deadline, "no chat: {}\n{}", host.ok(&["layout"]), app.scene());
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// Codex starts as a chat of its own from the window: in a repository
/// nobody trusted it asks first, with the card every chat has, and then
/// its conversation begins at its server with what was written, and what it
/// asks is answered there.
#[test]
fn codex_starts_as_a_chat_of_its_own_from_the_window() {
    let host = Client::new();
    install_in(&host, "codex", include_str!("../chat/shared.pl"));
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(folder.join(".git")).unwrap();
    let out = host.command(&["open", "--", "cat"]).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).current_dir(&folder).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let mut app = open(&host);
    see(&mut app, "\nbutton new-tab ");
    until(|| {
        app.new_tab();
        app.scene().contains("\npicker-open-as chat ")
    });
    assert_eq!(app.new_tab(), ["Terminal", "Resume a Conversation…", "Codex"]);
    app.click("picker-open-as chat");
    app.pick("Codex");
    until(|| std::fs::read_to_string(host.0.join("config/settings")).is_ok_and(|t| t.contains("agents-open-as = chat")));
    until(|| host.ok(&["layout"]).lines().any(|l| l.starts_with("chat ")));
    app.ask("focus in");
    answer(&mut app, "approve cargo bench", "Do you trust this folder?");
    until(|| app.scene().lines().any(|l| l.starts_with("talk-ask ") && l.contains("Run this command?") && l.ends_with("guarded false")));
    // A card right after an answer takes no press meant for the one before.
    std::thread::sleep(std::time::Duration::from_millis(500));
    press(&mut app, 0x24, COMMAND, ["\r"; 3]);
    see(&mut app, "Finished.");
    let id = host.ok(&["layout"]).lines().find_map(|l| l.strip_prefix("chat ")?.split(' ').next().map(str::to_owned)).unwrap();
    let read = host.ok(&["chat", "read", &id, "--json"]);
    assert_eq!(read.matches(r#""text":"approve cargo bench""#).count(), 1, "{read}");
    assert!(!read.contains(r#""by":"Terminal""#), "{read}");
    // Its Terminal, and back, while it works: nobody is asked, nothing stops.
    app.ask("commit slow words");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "word3");
    until(|| app.menu_of(&format!("tab {id}")).iter().any(|item| item == "Show Terminal"));
    app.choose("Show Terminal");
    until(|| host.ok(&["read", &id]).contains("resumed "));
    assert!(!app.scene().contains("form question "), "{}", app.scene());
    until(|| app.menu_of(&format!("tab {id}")).iter().any(|item| item == "Show as Chat"));
    app.choose("Show as Chat");
    see(&mut app, "\ntalk-composer ");
    assert!(!app.scene().contains("form question "), "{}", app.scene());
    // Still at work: what is said now is read in the same turn.
    app.ask("commit meanwhile");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "You said: meanwhile");
    let read = host.ok(&["chat", "read", &id, "--json"]);
    assert!(read.lines().filter(|l| l.contains(r#""kind":"turn""#) && l.contains(r#""end":"done""#)).count() == 2 && !read.contains(r#""end":"stopped""#), "{read}");
    // Its tab is called by what was said first, and closing it asks by the
    // agent's name.
    assert!(app.scene().lines().any(|l| l.starts_with(&format!("tab {id} ")) && l.ends_with(" front approve cargo bench")), "{}", app.scene());
    app.click(&format!("button {id}.close"));
    see(&mut app, "\nclose card ");
    assert!(app.scene().contains(" Close “approve cargo bench”?") && app.scene().contains("\nclose-says Busy Codex is still running."), "{}", app.scene());
}

/// What is typed while a chat is on its way is written in its field, as if
/// typed there, and Return with it sends it once: none of it goes to the
/// Terminal under the chat.
#[test]
fn what_is_typed_while_a_chat_is_on_its_way_is_written_in_it() {
    let host = Client::new();
    install_in(&host, "codex", include_str!("../chat/shared.pl"));
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    let out = host.command(&["open", "--", "cat"]).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).current_dir(&folder).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    opens_as_chats(&host);
    let mut app = open(&host);
    typed_while_on_its_way(&mut app, &host);
}

/// The same for a chat of another computer, whose way here is longer.
#[test]
fn what_is_typed_while_a_chat_of_another_computer_is_on_its_way_is_written_in_it() {
    let pair = Pair::new();
    install_in(&pair.there, ".local/bin/codex", include_str!("../chat/shared.pl"));
    terminal_in(&pair.there, "Orbit", "Shell");
    opens_as_chats(&pair.here);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    typed_while_on_its_way(&mut app, &pair.there);
}

/// The window of `host` opens agents as chats.
fn opens_as_chats(host: &Client) {
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/settings"), "agents-open-as = chat\n").unwrap();
}

/// Codex, of `host`, picked as a chat in the card "+" opens and typed to in
/// one turn, before its computer can answer: the window holds what is typed
/// until the tab is there. Once words alone, then words and Return.
fn typed_while_on_its_way(app: &mut App, host: &Client) {
    app.ask("focus in");
    see(app, "\nbutton new-tab ");
    until(|| {
        app.new_tab();
        app.scene().lines().any(|l| l.starts_with("picker-open-as chat ") && l.ends_with(" chosen"))
    });
    let chats = || host.ok(&["layout"]).lines().filter_map(|l| Some(l.strip_prefix("chat ")?.split(' ').next()?.to_owned())).collect::<Vec<_>>();
    // The id of the chat that comes.
    let typed_ahead = |app: &mut App, typed: &[String]| {
        app.new_tab();
        let before = chats();
        let mut lines = vec![app.press_on_pick("Codex")];
        lines.extend_from_slice(typed);
        app.at_once(&lines);
        let mut id = String::new();
        until(|| {
            id = chats().into_iter().find(|chat| !before.contains(chat)).unwrap_or_default();
            !id.is_empty()
        });
        id
    };
    let id = typed_ahead(app, &["commit typed while it came".to_owned()]);
    let deadline = patience();
    loop {
        let scene = app.scene();
        if written(&scene).as_deref() == Some("typed while it came") {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "not in the field: {scene}\nthe chat's Terminal: {}", host.ok(&["read", &id]));
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let [down, up] = pressed(0x24, 0, ["\r"; 3]);
    let id = typed_ahead(app, &["commit sent while it came".to_owned(), down, up]);
    let deadline = patience();
    while !app.scene().contains("You said: sent while it came") {
        assert!(std::time::Instant::now() < deadline, "not sent: {}\nthe chat's Terminal: {}", app.scene(), host.ok(&["read", &id]));
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(composer(app), "");
    let read = host.ok(&["chat", "read", &id, "--json"]);
    assert_eq!(read.matches(r#""text":"sent while it came""#).count(), 1, "{read}");
    // Sent by the window: what the Terminal's own line sends is signed.
    let sent = read.lines().find(|l| l.contains(r#""text":"sent while it came""#)).unwrap();
    assert!(!sent.contains(r#""by":"#), "{sent}\nthe chat's Terminal: {}", host.ok(&["read", &id]));
}

/// The words of new work are written as a chat's are: in lines as high,
/// with "+" as wide at their foot; the field grows with them.
#[test]
fn the_new_work_page_writes_its_words_as_a_chats_composer_does() {
    let host = Client::new();
    play(&host, DONE);
    let mut app = open(&host);
    see(&mut app, "\ntalk-dock plus ");
    let chat = app.scene();
    let (field, plus) = (rect_of(&chat, "talk-composer "), rect_of(&chat, "talk-dock plus "));
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    let page = app.scene();
    let here = rect_of(&page, "new-dock plus ");
    assert_eq!(plus[2..], here[2..], "{chat}\n{page}");
    // A line more makes both fields as much higher.
    let written = |app: &mut App, name: &str| {
        // A chat's field is as high as it was drawn last.
        let high = |app: &mut App| {
            app.ask(&format!("frame {}", host.0.join("field.png").display()));
            rect_of(&app.scene(), name)[3]
        };
        app.ask("commit one");
        for _ in 0..5 {
            app.ask("key down 24 20000 0d 0d 0d");
            app.ask("commit more");
        }
        let six = high(app);
        app.ask("key down 24 20000 0d 0d 0d");
        app.ask("commit more");
        high(app) - six
    };
    let on_the_page = written(&mut app, "new-words field ");
    app.ask("key down 35 0 1b 1b 1b");
    until(|| !app.scene().contains("new-workspace page "));
    app.click("talk-composer");
    assert_eq!(written(&mut app, "talk-composer "), on_the_page, "{field:?} {}", app.scene());
    assert!(on_the_page > 0);
}

/// Codex started as a chat from the page where new work starts, in a
/// workspace of its own with its words as the first message: what is
/// typed while it is on its way is written in its field, as from "+".
#[test]
fn what_is_typed_while_a_chat_from_the_new_work_page_is_on_its_way_is_written_in_it() {
    let host = Client::new();
    install_in(&host, "codex", include_str!("../chat/shared.pl"));
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    let out = host.command(&["open", "--", "cat"]).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).current_dir(&folder).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\nbutton new-tab ");
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    // Codex, as a chat: the agent in the picker, the form beside it.
    let agent = |app: &mut App| app.scene().lines().find(|l| l.starts_with("chip agent ")).map(|l| l.splitn(7, ' ').nth(6).unwrap().to_owned());
    until(|| {
        app.click("chip agent");
        see(&mut app, "\nagent-picker choose ");
        let codex = app.picks().iter().any(|row| row.trim_start_matches('*').starts_with("Codex"));
        if codex {
            app.pick("Codex");
        }
        send_key(&mut app, 0x35, 0);
        until(|| !app.scene().contains("\nagent-picker "));
        codex
    });
    see(&mut app, "\nnew-form chat ");
    app.click("new-form chat");
    until(|| agent(&mut app).as_deref() == Some("Codex") && app.scene().lines().any(|l| l.starts_with("new-form chat ") && l.ends_with(" on Chat")));
    app.ask("commit Look at the login");
    let chats = || host.ok(&["layout"]).lines().filter_map(|l| Some(l.strip_prefix("chat ")?.split(' ').next()?.to_owned())).collect::<Vec<_>>();
    let before = chats();
    let [down, up] = pressed(0x24, 0, ["\r"; 3]);
    app.at_once(&[down, up, "commit typed while it came".to_owned()]);
    let mut id = String::new();
    until(|| {
        id = chats().into_iter().find(|chat| !before.contains(chat)).unwrap_or_default();
        !id.is_empty()
    });
    let deadline = patience();
    loop {
        let scene = app.scene();
        if written(&scene).as_deref() == Some("typed while it came") {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "not in the field: {scene}\nthe chat's Terminal: {}", host.ok(&["read", &id]));
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // The words were its first message, sent once.
    until(|| host.ok(&["chat", "read", &id, "--json"]).matches(r#""text":"Look at the login""#).count() == 1);
}

/// The chip of the page's composer opens the agent picker, the component
/// that chooses an account, a model and an effort, in *choose*.
#[test]
fn the_new_work_pages_chip_opens_the_agent_picker() {
    let host = Client::new();
    with_claude(&host);
    let mut app = open(&host);
    see(&mut app, "\nbutton new-tab ");
    app.ask("command 81");
    see(&mut app, "\nchip agent ");
    see(&mut app, "\nnew-caret ");
    let composer: Vec<i32> = app.scene().lines().find_map(|l| l.strip_prefix("new-composer page ")).unwrap().split(' ').map(|n| n.parse().unwrap()).collect();
    app.click("chip agent");
    see(&mut app, "\nagent-picker choose ");
    // Flush with the composer, as wide, its top six points under it; the
    // caret in its field alone, none in the composer's.
    let card = rect_of(&app.scene(), "agent-picker choose ");
    assert!(card[0] == composer[0] && card[2] == composer[2] && card[1] == composer[1] + composer[3] + 12, "{card:?} {composer:?}: {}", app.scene());
    until(|| !app.scene().contains("\nnew-caret "));
    assert!(app.scene().contains("\npicker-find field ") && app.scene().lines().any(|l| l.starts_with("picker-find field ") && l.contains(" focused")), "{}", app.scene());
    assert!(app.picks().iter().any(|row| row.starts_with("*Claude Code")), "{:?}", app.picks());
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\nagent-picker "));
    assert!(app.scene().contains("new-workspace page "), "{}", app.scene());
    see(&mut app, "\nnew-caret ");
}

/// Whether the agent opens as a chat or in a Terminal is chosen on the
/// card, right beside the agent.
#[test]
fn the_card_of_new_work_chooses_how_its_agent_opens_beside_it() {
    let host = Client::new();
    with_claude(&host);
    let mut app = open(&host);
    see(&mut app, "\nbutton new-tab ");
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    // Claude Code can be both here: the card has the choice, in a Terminal
    // as everybody starts, and its chip says the same in either.
    let agent = |app: &mut App| app.scene().lines().find(|l| l.starts_with("chip agent ")).map(|l| l.splitn(7, ' ').nth(6).unwrap().to_owned());
    let on = |app: &mut App, form: &str| app.scene().lines().any(|l| l.starts_with(&format!("new-form {form} ")) && l.split(' ').any(|word| word == "on"));
    see(&mut app, "\nnew-form chat ");
    assert_eq!(agent(&mut app).as_deref(), Some("Claude Code"));
    assert!(on(&mut app, "terminal") && !on(&mut app, "chat"), "{}", app.scene());
    app.click("new-form chat");
    until(|| on(&mut app, "chat") && !on(&mut app, "terminal"));
    assert_eq!(agent(&mut app).as_deref(), Some("Claude Code"));
    // The settings say nothing of it until it starts; put away and opened
    // again, the page has it as it was chosen.
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\nnew-workspace page "));
    assert!(!std::fs::read_to_string(host.0.join("config/settings")).is_ok_and(|t| t.contains("agents-open-as = chat")));
    app.click("button new-workspace");
    see(&mut app, "\nnew-workspace page ");
    until(|| on(&mut app, "chat") && !on(&mut app, "terminal"));
    // A Terminal alone has no form to choose.
    app.click("chip agent");
    see(&mut app, "\nagent-picker choose ");
    app.pick("Terminal Only");
    send_key(&mut app, 0x35, 0);
    until(|| agent(&mut app).as_deref() == Some("Terminal Only"));
    assert!(!app.scene().contains("\nnew-form "), "{}", app.scene());
}

#[test]
fn search_finds_an_agent_as_a_chat_and_in_a_terminal() {
    let host = Client::new();
    with_claude(&host);
    let mut app = open(&host);
    see(&mut app, "\nbutton new-tab ");
    // The window learns which agents can be a chat from its list of
    // projects, a moment after it opens: Search lists that as it comes.
    app.search("claude");
    let lists = |app: &mut App, name: &str| app.picks().iter().any(|p| p.trim_start_matches('*').starts_with(name));
    until(|| lists(&mut app, "Claude Code as a chat"));
    assert!(lists(&mut app, "Claude Code in a Terminal"), "{:?}", app.picks());
    app.pick("Claude Code as a chat");
    until(|| host.ok(&["layout"]).lines().any(|l| l.starts_with("chat ")));
}

// On Linux the menus' keys are GTK's accelerators, which the control
// channel's keys do not pass through.
#[cfg(target_os = "macos")]
#[test]
fn the_windows_keys_work_while_the_composer_has_the_keys() {
    let host = Client::new();
    let id = play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("commit a draft");
    let tabs = |host: &Client| host.ok(&["layout"]).lines().filter(|l| l.starts_with("tab ")).count();
    // ⌘T: a new Terminal, and no "t" in the field.
    press(&mut app, 0x11, COMMAND, ["t", "t", "T"]);
    until(|| tabs(&host) == 2);
    // Back at the chat, its draft is as it was; ⌘1 goes to the first
    // workspace and types nothing.
    app.click(&format!("tab {id}"));
    see(&mut app, "\ntalk-composer ");
    assert_eq!(composer(&mut app), "a draft");
    press(&mut app, 0x12, COMMAND, ["1", "1", "!"]);
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert_eq!(composer(&mut app), "a draft");
    // ⌘W asks to close the chat's tab, or closes it: either way the field
    // takes no "w".
    press(&mut app, 0x0d, COMMAND, ["w", "w", "W"]);
    std::thread::sleep(std::time::Duration::from_millis(300));
    let scene = app.scene();
    assert!(!scene.contains("talk-composer") || composer(&mut app) == "a draft", "{scene}");
}

/// What is said goes to a field in sight. On a page over the chat neither
/// the key, nor the menu, nor a press where the chat's microphone stands
/// under it listens for the chat: it is said where to click first.
#[test]
fn talking_on_a_page_never_speaks_to_the_chat_behind_it() {
    let host = Client::new();
    play(&host, DONE);
    let path = format!("{}:/usr/bin:/bin", host.0.display());
    let mut app = App::launch(host.command(&["app", "--control"]).env("PATH", path).env("MOONSHIP_VOICE_SCRIPT", host.0.join("voice.txt")));
    app.ask("resize 1280 800");
    see(&mut app, "\ntalk-said i1 ");
    see(&mut app, "\nvoice-mic mic ");
    let mic = app.center_of("voice-mic mic");
    let first = super::said_into::FIRST.trim_end();
    let heard = |app: &mut App| {
        let scene = app.scene();
        let of = |start: &str| scene.lines().filter(|line| line.starts_with(start)).map(str::to_owned).collect::<Vec<_>>();
        (of("voice ").iter().any(|line| line.starts_with("voice idle ")), of("voice-note "), of("toast "))
    };
    for (command, page) in [(400, "tasks page "), (121, "pulls page "), (360, "welcome-page ")] {
        app.ask(&format!("command {command}"));
        see(&mut app, &format!("\n{page}"));
        app.ask("command 390");
        until(|| heard(&mut app).1.iter().any(|line| line.ends_with(first)));
        let (idle, _, said) = heard(&mut app);
        assert!(idle && said.iter().any(|line| line.ends_with(first)), "{page}{}", app.scene());
        app.ask(&format!("click {} {}", mic.0, mic.1));
        let (idle, notes, _) = heard(&mut app);
        assert!(idle && notes.iter().all(|line| line.ends_with(first)), "{page}{}", app.scene());
        if app.scene().contains(&format!("\n{page}")) {
            app.ask(&format!("command {command}"));
        }
        until(|| !app.scene().contains(&format!("\n{page}")));
    }
    // New Work has a field and a microphone of its own: the chat's,
    // under it, is not to be pressed.
    app.ask("command 81");
    until(|| app.scene().lines().filter(|line| line.starts_with("voice-mic ")).count() == 1 && app.center_of("voice-mic mic") != mic);
}

#[test]
fn a_turkish_at_sign_opens_the_files_by_the_sign_that_arrives_not_the_key() {
    let host = Client::new();
    play(&host, DONE);
    std::fs::write(host.0.join("Orbit/render.rs"), "fn draw() {}\n").unwrap();
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("layout com.apple.keylayout.Turkish-QWERTY-PC");
    // Option with Q types "@" there: the files of the workspace are offered.
    press(&mut app, 0x0c, OPTION, ["@", "q", "Q"]);
    see(&mut app, " render.rs\n");
    // "{" with Option and 7 is a sign like any other: no menu.
    press(&mut app, 0x31, 0, [" ", " ", " "]);
    press(&mut app, 0x1a, OPTION, ["{", "7", "/"]);
    until(|| !app.scene().contains("\ntalk-dock menu-"));
    assert_eq!(composer(&mut app), "@ {");
}

#[test]
fn the_files_for_an_at_sign_are_read_anew_each_time_and_again_after_they_could_not_be_read() {
    let host = Client::new();
    play(&host, DONE);
    let orbit = host.0.join("Orbit");
    std::fs::write(orbit.join("render.rs"), "fn draw() {}\n").unwrap();
    // Git does not know this folder: nothing is offered of it.
    std::fs::write(orbit.join(".git"), "nonsense\n").unwrap();
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("commit @");
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert!(!app.scene().contains(" render.rs\n"));
    std::fs::remove_file(orbit.join(".git")).unwrap();
    see(&mut app, " render.rs\n");
    // The agent made one since: the next "@" offers it, too.
    std::fs::write(orbit.join("scroll.rs"), "fn scroll() {}\n").unwrap();
    app.ask("commit  and @");
    see(&mut app, " scroll.rs\n");
}

/// While the files are still being read Return takes no name and sends no
/// half of one. Files that come after Esc closed their menu do not open it
/// again, nor does more of that word: the next "@" does.
#[test]
fn files_that_come_after_esc_do_not_open_their_menu_again() {
    let host = Client::new();
    play(&host, DONE);
    let orbit = host.0.join("Orbit");
    std::fs::write(orbit.join("render.rs"), "fn draw() {}\n").unwrap();
    super::shipping::git_in(&orbit, &host.0, &["init", "-q"]);
    // Git waits at this one until somebody writes to it.
    let held = orbit.join(".gitignore");
    assert!(std::process::Command::new("/usr/bin/mkfifo").arg(&held).status().unwrap().success());
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("commit @");
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert!(!app.scene().contains(" render.rs\n"), "{}", app.scene());
    send_key(&mut app, 0x24, 0);
    assert_eq!(composer(&mut app), "@");
    send_key(&mut app, 0x35, 0);
    let writes = std::fs::OpenOptions::new().read(true).write(true).open(&held).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert!(!app.scene().contains(" render.rs\n"), "{}", app.scene());
    app.ask("commit r");
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert!(!app.scene().contains(" render.rs\n"), "{}", app.scene());
    // They came: the next one has them at once.
    app.ask("commit  @r");
    see(&mut app, " render.rs\n");
    drop(writes);
}

/// What the agent offers to choose, as Claude Code does.
const OPTIONS: &str = r#"{"after":0,"state":{"can":["stop","queue","steer"],"form":"chat","options":[{"id":"model","name":"Model","value":"opus","shown":"Opus 5.5","choices":[{"id":"opus","name":"Opus 5.5"}]},{"id":"effort","name":"Effort","value":"high","shown":"High","choices":[{"id":"high","name":"High"}]},{"id":"mode","name":"Mode","value":"default","shown":"Ask before edits","choices":[{"id":"default","name":"Ask before edits"}]}]}}"#;

fn right(r: [i32; 4]) -> i32 {
    r[0] + r[2]
}

#[test]
fn a_chat_in_a_narrow_split_shortens_its_foot_and_wraps_its_buttons() {
    let host = Client::new();
    let script = format!("{}{OPTIONS}\n{}", DONE.lines().next().unwrap().to_owned() + "\n", approval(0).lines().skip(2).collect::<Vec<_>>().join("\n") + "\n");
    play(&host, &script);
    let mut app = open(&host);
    app.ask("resize 980 800");
    see(&mut app, "\ntalk-ask i3 ");
    app.ask("focus in");
    app.ask("commit not yet");
    app.ask("command 19");
    std::thread::sleep(std::time::Duration::from_millis(300));
    app.ask("command 19");
    until(|| app.scene().lines().filter(|l| l.starts_with("pane ")).count() == 3);
    std::thread::sleep(std::time::Duration::from_millis(300));
    let scene = app.scene();
    let wide: f64 = scene.lines().find_map(|l| l.strip_prefix("talk-feed ")).and_then(|l| l.split(" points ").nth(1)).and_then(|l| l.split(' ').next()).unwrap().parse().unwrap();
    assert!(wide < 330., "{scene}");
    let (model, mode, send) = (rect_of(&scene, "talk-dock model "), rect_of(&scene, "talk-dock mode "), rect_of(&scene, "talk-dock send "));
    assert!(right(model) <= mode[0] && right(mode) <= send[0], "{scene}");
    // The buttons of the approval never lie over each other.
    let buttons: Vec<[i32; 4]> = ["allow", "always", "deny"].iter().map(|b| rect_of(&scene, &format!("talk-card choice-{b} "))).collect();
    for (a, b) in [(0, 1), (0, 2), (1, 2)] {
        let (a, b) = (buttons[a], buttons[b]);
        assert!(right(a) <= b[0] || right(b) <= a[0] || a[1] + a[3] <= b[1] || b[1] + b[3] <= a[1], "{scene}");
    }
}

#[test]
fn much_at_the_foot_of_a_low_window_leaves_the_feed_its_room_and_the_card_scrolls() {
    let host = Client::new();
    let code: Vec<String> = (0..14).map(|n| format!("cargo bench case_{n:02} -- --baseline hidden")).collect();
    let ask = format!(r#"{{"after":0,"hold":true,"set":[{{"id":"i7","kind":"ask","turn":"i2","of":"allow","title":"Run this command?","code":{:?},"why":"To compare.","choices":[{{"id":"allow","name":"Allow","main":true}},{{"id":"deny","name":"Don’t Allow","no":true}}],"state":"open"}}]}}"#, code.join("\n"));
    let script = format!(
        "{}\n{OPTIONS}\n{}\n{ask}\n",
        DONE.lines().next().unwrap(),
        r#"{"after":0,"set":[{"id":"i1","kind":"user","text":"Skip the frames","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":0},{"id":"i3","kind":"plan","turn":"i2","steps":[{"text":"Measure","state":"done"},{"text":"Compare","state":"doing"}]},{"id":"i5","kind":"user","text":"Then the changelog","files":[],"state":"waiting"},{"id":"i6","kind":"user","text":"And the old numbers","files":[],"state":"waiting"}]}"#
    );
    play(&host, &script);
    let mut app = open(&host);
    // As low as 500 points with the bar at the bottom 30 of them.
    app.ask("resize 1280 530");
    // The scene is read once a frame of the low window drew the command:
    // before that it tells none of its lines as shown.
    let mut scene = String::new();
    until(|| {
        scene = app.scene();
        scene.lines().any(|l| l.starts_with("talk-code i7 ") && !l.contains(" shown 0 "))
    });
    // The command takes its room before the feed and the plan do: the feed
    // keeps 60, the plan goes, and then the command scrolls in its box.
    let high: f64 = scene.lines().find_map(|l| l.strip_prefix("talk-feed ")).and_then(|l| l.split(" wide ").nth(1)).and_then(|l| l.split(' ').next()).unwrap().parse().unwrap();
    assert!((60.0..120.).contains(&high), "{scene}");
    assert!(!scene.contains("\ntalk-card plan "), "{scene}");
    let code_line = |scene: &str| scene.lines().find(|l| l.starts_with("talk-code i7 ")).unwrap().to_owned();
    let shown: usize = code_line(&scene).split(" shown ").nth(1).and_then(|l| l.split(' ').next()).unwrap().parse().unwrap();
    assert!((2..14).contains(&shown) && code_line(&scene).contains(" rows 14 ") && code_line(&scene).contains(" top 0 "), "{scene}");
    let r = rect_of(&scene, "talk-card card ");
    app.ask(&format!("wheel {} {} -6", r[0] + r[2] / 2, r[1] + r[3] / 3));
    until(|| !code_line(&app.scene()).contains(" top 0 "));
    // The buttons stay where they are, at the card's foot.
    assert_eq!(rect_of(&app.scene(), "talk-card choice-allow "), rect_of(&scene, "talk-card choice-allow "));
}

/// Text as a JSON string.
fn quoted(text: &str) -> String {
    let mut out = String::from('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if c.is_control() || matches!(c, '\u{200b}'..='\u{206f}') => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// An approval of a command, as Claude Code asks one, of `code`.
fn asking_to_run(code: &str) -> String {
    let code = quoted(code);
    format!(
        r#"{{"agent":"claude","name":"Claude Code"}}
{{"after":0,"state":{{"can":["stop","queue","steer"],"form":"chat"}}}}
{{"after":0,"set":[{{"id":"i1","kind":"user","text":"Measure it","files":[],"state":"sent"}},{{"id":"i2","kind":"turn","began":0}}]}}
{{"after":0,"hold":true,"set":[{{"id":"i3","kind":"ask","turn":"i2","of":"allow","title":"Run this command?","code":{code},"why":"To keep this build's numbers for the comparison, case by case, and to see them side by side.","choices":[{{"id":"allow","name":"Allow","main":true}},{{"id":"always","name":"Always allow cargo bench","standing":true}},{{"id":"deny","name":"Don’t Allow","no":true}}],"state":"open"}}]}}
"#
    )
}

#[test]
fn an_approval_allows_only_once_the_end_of_its_command_was_in_sight() {
    let host = Client::new();
    let lines: Vec<String> = (0..30).map(|n| format!("cargo bench case_{n:02} -- --baseline hidden &&")).collect();
    let id = play(&host, &asking_to_run(&format!("cd \"/Users/a/Moonship Workspaces/orbit\" && {}\nrm -rf ~", lines.join("\n"))));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-code i3 0 0 0 0 rows 32 shown 12 top 0 seen false");
    std::thread::sleep(std::time::Duration::from_millis(200));
    let code = app.scene().lines().find(|l| l.starts_with("talk-code ")).unwrap().to_owned();
    assert!(code.contains("Moonship Workspaces") && !code.contains('…'), "{code}");
    assert!(app.scene().lines().any(|l| l.starts_with("talk-") && l.contains("20 more lines")) || app.scene().contains("talk-code"), "");
    // ⌘Return and Allow show the next page first: nothing is allowed yet.
    press(&mut app, 0x24, COMMAND, ["\r"; 3]);
    see(&mut app, " rows 32 shown 12 top 12 seen false");
    app.click("talk-card choice-allow");
    see(&mut app, " rows 32 shown 12 top 20 seen true");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(answer_of(&host, &id, "i3").is_none(), "allowed unseen");
    let code = app.scene().lines().find(|l| l.starts_with("talk-code ")).unwrap().to_owned();
    assert!(code.ends_with("rm -rf ~"), "{code}");
    press(&mut app, 0x24, COMMAND, ["\r"; 3]);
    until(|| answer_of(&host, &id, "i3").is_some_and(|a| a.contains(r#""choice":"allow""#)));
}

#[test]
fn a_command_is_shown_as_it_is_whole_and_wrapped_and_a_no_needs_no_reading() {
    let host = Client::new();
    let id = play(&host, &asking_to_run("cd \"/Users/a/Moonship Workspaces/orbit-with-a-long-name\" && echo safe \u{202e}~ fr- mr\u{202c}\trm\u{7}"));
    let mut app = open(&host);
    app.ask("resize 700 800");
    see(&mut app, "\ntalk-code i3 ");
    let scene = app.scene();
    let code = scene.lines().find(|l| l.starts_with("talk-code ")).unwrap().to_owned();
    // The marks that turn the text, the tab and the bell are named; the
    // command is whole, in rows that go on two characters in.
    assert!(code.contains("‹U+202E›") && code.contains("‹U+202C›") && code.contains('␉') && code.contains('␇'), "{code}");
    assert!(!code.contains('…') && code.contains("⏎  "), "{code}");
    assert!(!code.contains('\u{202e}'), "{code}");
    // Don't Allow is a no at once, whatever is unseen.
    app.click("talk-card choice-deny");
    until(|| answer_of(&host, &id, "i3").is_some_and(|a| a.contains(r#""choice":"deny""#)));
}

/// A permission in few words of its own: what will be run, for what, and for
/// which sub-agent, whose step a press on that line opens; a yes for this
/// once, one that allows more by what it allows, all that the agent says of
/// it beside, and a no that promises no further step. Refused, it stays in
/// sight, also once the turn is over and folded, and nothing waits any more.
#[test]
fn a_permission_says_what_for_and_whose_it_is_and_a_no_stays_in_sight() {
    let host = Client::new();
    let whole = "Yes, and don't ask again for rm -rf dist and ./build.sh --production commands in /w/somewhere/far/hava-durumu";
    let ask = format!(
        r#"{{"id":"a1","kind":"ask","turn":"t1","in":"s1","of":"allow","title":"Run this command?","code":"rm -rf dist\n./build.sh --production","why":"For a sub-agent: Check the build\nRemove what was built\nRuns outside the sandbox.","choices":[{{"id":"1","name":"Allow","main":true}},{{"id":"2","name":"{whole}","standing":true}},{{"id":"3","name":"Don’t Allow","no":true}}],"state":"open"}}"#
    );
    let script = format!(
        r#"{{"agent":"claude","name":"Claude Code"}}
{{"after":0,"state":{{"can":["stop","queue","steer"],"form":"chat"}}}}
{{"after":0,"set":[{{"id":"u0","kind":"user","text":"Begin","files":[],"state":"sent"}},{{"id":"t0","kind":"turn","end":"done","ms":2000}},{{"id":"x0","kind":"text","turn":"t0","text":"I begin."}},{{"id":"u1","kind":"user","text":"Build it anew","files":[],"state":"sent"}},{{"id":"t1","kind":"turn","began":0}},{{"id":"s1","kind":"step","turn":"t1","verb":"agent","title":"Asking a sub-agent","what":"Check the build","state":"doing"}},{{"id":"s2","kind":"step","turn":"t1","in":"s1","verb":"read","title":"Read","what":"build.sh","state":"done"}}]}}
{{"after":0,"hold":true,"set":[{ask}]}}
{{"after":0,"set":[{{"id":"s1","kind":"step","turn":"t1","verb":"agent","title":"Asked a sub-agent","what":"Check the build","state":"done","ms":3000}},{{"id":"x1","kind":"text","turn":"t1","text":"Then it stays as it is."}},{{"id":"t1","kind":"turn","end":"done","ms":5000}}]}}
"#
    );
    let id = play(&host, &script);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-whose a1 0 0 0 0 For a sub-agent: Check the build (leads there)\n");
    // What it says is told before it was drawn.
    see(&mut app, "\ntalk-card choice-1 ");
    let scene = app.scene();
    let said: Vec<&str> = scene.lines().filter(|line| line.starts_with("talk-choice")).collect();
    let told = format!("talk-choice-whole 2 0 0 0 0 {whole}");
    assert_eq!((said.len(), said[0], said[2], said[3]), (4, "talk-choice 1 0 0 0 0 Allow Once (main)", told.as_str(), "talk-choice 3 0 0 0 0 Don’t Allow"));
    // How many of its commands it names goes by how wide the letters are.
    let named = said[1].strip_prefix("talk-choice 2 0 0 0 0 Always for rm -rf dist and ").unwrap_or_default();
    assert!(matches!(named, "./build.sh --production" | "more"), "{}", said[1]);
    let row = ["1", "2", "3"].map(|choice| rect_of(&scene, &format!("talk-card choice-{choice} "))[1]);
    assert!(row[0] == row[1] && row[1] == row[2], "{scene}");
    let mark = |scene: &str| scene.lines().find(|line| line.starts_with("talk-mark u1/")).unwrap_or_default().ends_with(" asked");
    assert!(mark(&scene) && !scene.contains("\ntalk-step s2 "), "{scene}");
    std::thread::sleep(std::time::Duration::from_millis(500));
    app.click("talk-card whose");
    see(&mut app, "\ntalk-step s2 ");
    assert_eq!(answer_of(&host, &id, "a1"), None);
    app.click("talk-card choice-3");
    see(&mut app, "\ntalk-text x1 ");
    see(&mut app, "Not allowed: rm -rf dist … · Check the build · you, here");
    until(|| app.scene().contains(" Worked for 5 s"));
    let scene = app.scene();
    assert!(scene.contains("\ntalk-answered a1 ") && !scene.contains("\ntalk-step s1 ") && !mark(&scene), "{scene}");
}

#[test]
fn find_looks_in_the_whole_chat_and_opens_what_folds_the_match() {
    let host = Client::new();
    let thought = r#"{"after":0,"set":[{"id":"i6","kind":"thought","turn":"i2","text":"A flag per pane lets draw return early.","ms":4200}]}"#;
    play(&host, &format!("{DONE}{thought}\n"));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-text i5 ");
    app.ask("commit a draft");
    // The thought is in a finished turn, folded: find opens both.
    assert!(!app.scene().contains("per pane"));
    app.ask("command 8");
    see(&mut app, "\nfind bar ");
    app.ask("commit per pane");
    see(&mut app, "\ntalk-find 1 0 0 0 0 1 of 1 at i6 0 drawn 1");
    assert!(app.scene().lines().any(|l| l.starts_with("find bar ") && l.contains(" 1 of 1 ") && l.ends_with(" text per pane")), "{}", app.scene());
    // Other words are looked for from what is in sight on, and counted from
    // the first that was said, case aside. Return goes to the match before,
    // round at the ends.
    for _ in 0.."per pane".len() {
        press(&mut app, 0x33, 0, ["\u{7f}", "\u{7f}", "\u{7f}"]);
    }
    app.ask("commit FRAMES");
    see(&mut app, "\ntalk-find 1 0 0 0 0 1 of 2 at i1 0 ");
    press(&mut app, 0x24, 0, ["\r", "\r", "\r"]);
    see(&mut app, "\ntalk-find 1 0 0 0 0 2 of 2 at i5 0 ");
    press(&mut app, 0x24, SHIFT, ["\r", "\r", "\r"]);
    see(&mut app, "\ntalk-find 1 0 0 0 0 1 of 2 at i1 0 ");
    app.ask("commit  nowhere");
    see(&mut app, "\ntalk-find 1 0 0 0 0 missing drawn 0");
    // Escape puts it away, and the keys are the composer's again, its
    // draft as it was.
    press(&mut app, 0x35, 0, ["\u{1b}", "\u{1b}", "\u{1b}"]);
    until(|| !app.scene().contains("\ntalk-find "));
    assert_eq!(composer(&mut app), "a draft");
    app.ask("commit !");
    assert_eq!(composer(&mut app), "a draft!");
}

/// The card of the find lies over the chat's first rows: a match there is
/// shown clear of it, and the rows are turned out from under it by hand. In
/// a message longer than the window is high, the line with the match is
/// brought into view, not the message's first.
#[test]
fn a_match_in_a_chat_is_shown_clear_of_the_card_and_far_down_a_long_message() {
    let host = Client::new();
    let long: Vec<String> = (1..=120).map(|n| if n == 90 { "Here is the needle, far down.".to_owned() } else { format!("Paragraph {n} of a long answer.") }).collect();
    let script = format!("{}{}\n", DONE.replace("Skip the frames nothing changed in", "The needle was asked for in words long enough to go under the card"), format_args!(r#"{{"after":0,"set":[{{"id":"i7","kind":"user","text":"And then?","files":[],"state":"sent"}},{{"id":"i8","kind":"turn","began":-8000,"ms":6000,"end":"done"}},{{"id":"i9","kind":"text","turn":"i8","text":{}}}]}}"#, quoted(&long.join("\n\n"))));
    play(&host, &script);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-text i9 ");
    app.ask("command 8");
    see(&mut app, "\nfind bar ");
    app.ask("commit needle");
    // The last before what is in sight, the end, is far down that answer.
    see(&mut app, "\ntalk-find 1 0 0 0 0 2 of 2 at i9 0 ");
    let inside = |app: &mut App| {
        let scene = app.scene();
        let (card, feed, line) = (rect_of(&scene, "find bar "), rect_of(&scene, "talk-feed 1 "), rect_of(&scene, "talk-found 1 "));
        assert!(line[1] >= card[1] + card[3] && line[1] + line[3] <= feed[1] + feed[3], "{line:?} under {card:?} in {feed:?}");
    };
    inside(&mut app);
    // Find Next goes up, to the first message of all, and Find Previous
    // back, by the menu's commands as by the card's keys.
    app.ask("command 9");
    see(&mut app, "\ntalk-find 1 0 0 0 0 1 of 2 at i1 0 ");
    inside(&mut app);
    app.ask("command 10");
    see(&mut app, "\ntalk-find 1 0 0 0 0 2 of 2 at i9 0 ");
    inside(&mut app);
    // By hand the first row comes out from under the card too, and is at the
    // top again once the card is put away.
    app.ask("command 9");
    see(&mut app, "\ntalk-find 1 0 0 0 0 1 of 2 at i1 0 ");
    let feed = rect_of(&app.scene(), "talk-feed 1 ");
    app.ask(&format!("wheel {} {} 900", feed[0] + feed[2] / 2, feed[1] + feed[3] / 2));
    inside(&mut app);
    send_key(&mut app, 0x35, 0);
    until(|| {
        let scene = app.scene();
        let (said, feed) = (rect_of(&scene, "talk-said i1 "), rect_of(&scene, "talk-feed 1 "));
        !scene.contains("\nfind bar ") && said[1] >= feed[1] && said[1] < feed[1] + 60
    });
}

/// The card under the chat's name and the find card open over the same part
/// of the chat: each puts the other away.
#[test]
fn the_card_under_a_chats_name_and_the_find_card_take_each_others_place() {
    let host = Client::new();
    play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-head 1 ");
    let one = |app: &mut App, shown: &str, gone: &str| {
        until(|| {
            let scene = app.scene();
            scene.contains(shown) && !scene.contains(gone)
        });
    };
    app.ask("click-on talk-head 1");
    see(&mut app, "\ntalk-about 1 ");
    app.ask("command 8");
    one(&mut app, "\nfind bar ", "\ntalk-about 1 ");
    // Its command in the menu opens it while the find has the keys.
    app.ask("command 182");
    one(&mut app, "\ntalk-about 1 ", "\nfind bar ");
    // And looking further, by keys alone, takes its place again.
    app.ask("command 9");
    one(&mut app, "\nfind bar ", "\ntalk-about 1 ");
}

/// The conversation's name, while it is written anew in the chat's head, has
/// the keys whole: Select All and Copy are of it, a press in it puts the
/// caret there, and the message half written under it stays as it was.
#[test]
fn a_conversations_name_is_written_as_any_field_and_leaves_the_message_alone() {
    let host = Client::new();
    play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-head 1 ");
    app.ask("commit Half a message");
    until(|| composer(&mut app) == "Half a message");
    let [x, y, _, h] = rect_of(&app.scene(), "talk-head 1 ");
    let press = |app: &mut App, x: i32, clicks: u32| {
        for kind in ["down", "up"] {
            app.ask(&format!("mouse {kind} 0 {x} {} {clicks}", y + h / 2));
        }
    };
    for clicks in [1, 2] {
        press(&mut app, x + 40, clicks);
    }
    see(&mut app, " renaming ");
    app.ask("commit Frames that stay");
    see(&mut app, " renaming Frames that stay\n");
    press(&mut app, x + 4, 1);
    app.ask("commit The ");
    see(&mut app, " renaming The Frames that stay\n");
    app.ask("select-all");
    assert_eq!(app.ask("copy").trim_end(), "ok The Frames that stay");
    // Held from its end to its start, also where the pointer leaves the
    // chat, it is all chosen again.
    press(&mut app, x + 4, 1);
    let y = y + h / 2;
    app.at_once(&[format!("mouse down 0 {} {y}", x + 400), format!("mouse drag 0 {} {y}", x + 90), format!("mouse drag 0 6 {y}"), format!("mouse up 0 6 {y}")]);
    app.ask("commit Frames");
    see(&mut app, " renaming Frames\n");
    app.ask("select-all");
    // A letter in the making is the name's as well.
    app.ask("mark 1 ´");
    app.ask("commit é");
    see(&mut app, " renaming é\n");
    app.ask("commit tude");
    send_key(&mut app, 0x24, 0);
    until(|| {
        let scene = app.scene();
        !scene.contains(" renaming ") && scene.lines().any(|line| line.starts_with("talk-head 1 ") && line.ends_with(" étude"))
    });
    assert_eq!(composer(&mut app), "Half a message");
}

/// Words the column broke over two lines are lit and found from there with
/// ⌘E as any others, and a match in a table wider than the column is moved
/// into its room.
#[test]
fn a_match_a_line_broke_and_one_far_right_in_a_wide_table_are_seen() {
    let host = Client::new();
    let words = |n: usize| (1..=n).map(|n| format!("word{n}")).collect::<Vec<_>>().join(" ");
    let row = |of: &str| format!("|{}\n", (1..=14).map(|n| format!(" {of}_of_column_{n} |")).collect::<String>());
    let said = format!("{}\n\n{}{}{}", words(90), row("name"), "|---".repeat(14) + "|\n", row("value"));
    let script = format!("{}{}\n", DONE, format_args!(r#"{{"after":0,"set":[{{"id":"i7","kind":"user","text":"And then?","files":[],"state":"sent"}},{{"id":"i8","kind":"turn","began":-8000,"ms":6000,"end":"done"}},{{"id":"i9","kind":"text","turn":"i8","text":{}}}]}}"#, quoted(&said)));
    play(&host, &script);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-text i9 ");
    // Far more words than there are on a line.
    app.ask("command 8");
    see(&mut app, "\nfind bar ");
    app.ask(&format!("commit {}", words(60)));
    see(&mut app, "\ntalk-find 1 0 0 0 0 1 of 1 at i9 0 drawn 1");
    // Chosen by the mouse over two lines.
    let [x, y, w, _] = rect_of(&app.scene(), "talk-text i9 ");
    app.ask(&format!("mouse down 0 {} {}", x + 2, y + 12));
    app.ask(&format!("mouse drag 0 {} {}", x + w - 2, y + 56));
    app.ask(&format!("mouse up 0 {} {}", x + w - 2, y + 56));
    app.ask("command 43");
    let chosen = |app: &mut App| app.scene().lines().find(|l| l.starts_with("find bar ")).and_then(|l| Some(l.split_once(" text ")?.1.to_owned())).unwrap_or_default();
    until(|| chosen(&mut app) != words(60));
    let line = chosen(&mut app);
    assert!(line.split(' ').count() > 20 && words(90).starts_with(&line), "{line}");
    see(&mut app, "\ntalk-find 1 0 0 0 0 1 of 1 at i9 0 drawn 1");
    // The last column stands far to the right of the table's room, and the
    // second is left of it once that has moved.
    for column in [14, 2] {
        app.ask("command 8");
        app.ask(&format!("commit value_of_column_{column}"));
        until(|| {
            let scene = app.scene();
            let (text, at) = (rect_of(&scene, "talk-text i9 "), rect_of(&scene, "talk-found 1 "));
            scene.contains(&format!(" text value_of_column_{column}\n")) && at[0] >= text[0] && at[0] + at[2] <= text[0] + text[2]
        });
        see(&mut app, "\ntalk-find 1 0 0 0 0 1 of 1 at i9 0 drawn 1");
    }
}

/// Find with what is selected (⌘E) looks in the chat for its words as they
/// read there, its bold and its code aside, and not in the Terminal behind.
#[test]
fn what_is_selected_in_a_chat_is_looked_for_in_it_as_it_reads() {
    let host = Client::new();
    play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-text i5 ");
    // With nothing selected it does nothing.
    press(&mut app, 0x0e, COMMAND, ["e", "e", "E"]);
    assert!(!app.scene().contains("\nfind bar "));
    let [x, y, w, _] = rect_of(&app.scene(), "talk-text i5 ");
    app.ask(&format!("mouse down 0 {} {}", x + 2, y + 12));
    app.ask(&format!("mouse drag 0 {} {}", x + w - 2, y + 12));
    app.ask(&format!("mouse up 0 {} {}", x + w - 2, y + 12));
    app.ask("command 43");
    see(&mut app, "\ntalk-find 1 0 0 0 0 1 of 1 at i5 0 drawn 1");
    let scene = app.scene();
    assert!(scene.lines().any(|l| l.starts_with("find bar ") && l.ends_with(" text Idle frames cost nothing now. Each pane keeps a dirty flag.")), "{scene}");
}

/// Select All and Copy are of what Find over the conversation looks for, as
/// over a Terminal, and not of the field below it: other words are typed in
/// its place. With nothing of it selected, Copy is of what is selected in the
/// conversation.
#[test]
fn select_all_and_copy_are_of_what_find_over_a_chat_looks_for() {
    let host = Client::new();
    play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-text i5 ");
    app.ask("commit a draft");
    app.ask("command 8");
    see(&mut app, "\nfind bar ");
    app.ask("commit frames");
    app.ask("select-all");
    assert_eq!(app.ask("copy").trim_end(), "ok frames");
    app.ask("commit pane");
    let says = |app: &mut App| app.scene().lines().find(|l| l.starts_with("find bar ")).and_then(|l| Some(l.split_once(" text ")?.1.to_owned()));
    until(|| says(&mut app).as_deref() == Some("pane"));
    assert_eq!(composer(&mut app), "a draft");
    // Words selected in the conversation, and Find opened over them.
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\nfind bar "));
    let [x, y, w, _] = rect_of(&app.scene(), "talk-text i5 ");
    for (kind, to) in [("down", x + 2), ("drag", x + w / 2), ("up", x + w / 2)] {
        app.ask(&format!("mouse {kind} 0 {to} {}", y + 12));
    }
    app.ask("command 8");
    see(&mut app, "\nfind bar ");
    assert!(app.ask("copy").starts_with("ok Idle"), "{}", app.scene());
}

/// The key of Find with Shift is nobody's over a conversation too: no Find
/// opens, and the message being written stays as it is, none of it selected.
#[test]
fn the_key_of_find_with_shift_finds_nothing_in_a_conversation() {
    let host = Client::new();
    play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-text i5 ");
    app.ask("commit a draft");
    press_find(&mut app, true);
    app.ask("commit er");
    assert_eq!(composer(&mut app), "a drafter");
    assert!(!app.scene().contains("\nfind bar "), "{}", app.scene());
    press_find(&mut app, false);
    see(&mut app, "\nfind bar ");
}

#[test]
fn an_approval_past_64_kb_is_fetched_whole_before_it_can_be_allowed() {
    let host = Client::new();
    let long = format!("printf '{}' && echo the-very-end", "a".repeat(70_000));
    play(&host, &asking_to_run(&long));
    let mut app = open(&host);
    see(&mut app, "\ntalk-code i3 ");
    // The program sends its beginning, cut; the window asks for it whole.
    until(|| app.scene().lines().any(|l| l.starts_with("talk-code i3 ") && l.ends_with("echo the-very-end") && l.contains(" seen false ")));
}

#[test]
fn the_keyboard_alone_answers_every_card() {
    // Escape with nothing written is Don't Allow.
    let host = Client::new();
    let id = play(&host, &approval(0));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask i3 0 0 0 0 allow");
    std::thread::sleep(std::time::Duration::from_millis(200));
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    until(|| answer_of(&host, &id, "i3").is_some_and(|a| a.contains(r#""choice":"deny""#)));
    // Option-Command-Return is the standing answer.
    let host = Client::new();
    let id = play(&host, &approval(0));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask i3 0 0 0 0 allow");
    std::thread::sleep(std::time::Duration::from_millis(200));
    press(&mut app, 0x24, COMMAND | OPTION, ["\r"; 3]);
    until(|| answer_of(&host, &id, "i3").is_some_and(|a| a.contains(r#""choice":"always""#)));
}

#[test]
fn what_was_sent_with_a_message_stands_over_it_and_opens_as_files_opens_it() {
    let host = Client::new();
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("notes.md"), "# Notes\nIdle frames.\n").unwrap();
    let files = format!(r#"[{{"name":"notes.md","type":"text/markdown","bytes":21,"path":{}}},{{"name":"window.png","type":"image/png","bytes":300000,"path":""}}]"#, quoted(&folder.join("notes.md").display().to_string()));
    let script = format!("{}\n{{\"after\":0,\"set\":[{{\"id\":\"i1\",\"kind\":\"user\",\"text\":\"Read these\",\"files\":{files},\"state\":\"sent\"}}]}}\n", DONE.lines().next().unwrap());
    play(&host, &script);
    let mut app = open(&host);
    see(&mut app, "\ntalk-files i1 ");
    let scene = app.scene();
    assert!(scene.lines().any(|l| l.starts_with("talk-files i1 ") && l.ends_with(" notes.md, window.png")), "{scene}");
    let [x, y, _, h] = rect_of(&scene, "talk-files i1 ");
    app.ask(&format!("click {} {}", x + 30, y + h / 2));
    // Over the chat, whose words are there again after Esc.
    until(|| app.scene().lines().any(|l| l.starts_with("over-file") && l.contains("notes.md")));
    app.ask("key down 35 0 1b 1b 1b");
    until(|| !app.scene().contains("\nover-file") && app.scene().contains("\ntalk-files i1 "));
}

/// A picture as a PNG, `width` by `height`, of one colour.
pub(super) fn png(width: u32, height: u32) -> Vec<u8> {
    fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
        out.extend((data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend(kind);
        out.extend(data);
        let mut crc = !0u32;
        for &b in &out[start..] {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
            }
        }
        out.extend((!crc).to_be_bytes());
    }
    // Each row: no filter, then its pixels.
    let row: Vec<u8> = std::iter::once(0).chain([0x4f, 0x7d, 0xff].repeat(width as usize)).collect();
    let raw = row.repeat(height as usize);
    // Stored, not squeezed: a zlib stream of blocks of at most 65535.
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (k, block) in blocks.iter().enumerate() {
        z.push(u8::from(k + 1 == blocks.len()));
        z.extend((block.len() as u16).to_le_bytes());
        z.extend((!(block.len() as u16)).to_le_bytes());
        z.extend(*block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in &raw {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    z.extend(((b << 16) | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut head = vec![];
    head.extend(width.to_be_bytes());
    head.extend(height.to_be_bytes());
    head.extend([8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &head);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

#[test]
fn a_picture_sent_is_shown_as_itself_and_one_to_send_too() {
    let host = Client::new();
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    let picture = folder.join("window.png");
    std::fs::write(&picture, png(300, 200)).unwrap();
    let path = quoted(&picture.display().to_string());
    let script = format!("{}\n{{\"after\":0,\"set\":[{{\"id\":\"i1\",\"kind\":\"user\",\"text\":\"What is this?\",\"files\":[{{\"name\":\"window.png\",\"type\":\"image/png\",\"bytes\":1,\"path\":{path}}}],\"state\":\"sent\"}}]}}\n", DONE.lines().next().unwrap());
    play(&host, &script);
    let mut app = open(&host);
    see(&mut app, "\ntalk-files i1 ");
    // As itself: as high as a picture, not a chip; read beside the window.
    let [_, _, _, h] = rect_of(&app.scene(), "talk-files i1 ");
    assert!(h >= 2 * 100, "{}", app.scene());
    see(&mut app, "\ntalk-pictures 1 0 0 0 0 asked 1 made 1 failed 0");
    // One about to be sent is itself in the composer.
    app.ask("focus in");
    let [x, y, w, h] = rect_of(&app.scene(), "talk-column ");
    app.ask(&format!("drop {} {}\tfile:{}", x + w / 2, y + h / 2, picture.display()));
    see(&mut app, " asked 2 made 2 failed 0");
}

#[test]
fn a_picture_in_the_field_is_marked_up_and_goes_as_the_marked_one() {
    let host = Client::new();
    play(&host, DONE);
    let mut app = open(&host);
    see(&mut app, "\ntalk-said i1 ");
    app.ask("focus in");
    let picture = host.0.join("window.png");
    std::fs::write(&picture, png(300, 200)).unwrap();
    app.ask(&format!("paste-picture {}", picture.display()));
    see(&mut app, "\ntalk-dock mark-up-0 ");
    app.click("talk-dock mark-up-0");
    see(&mut app, "says \"Drag a box");
    // A box dragged over it; Esc once only says what a second would do.
    let scene = app.scene();
    let line = scene.lines().find_map(|l| l.strip_prefix("write-markup ")).unwrap();
    let place: Vec<i32> = line.split(' ').take(4).map(|n| n.parse().unwrap()).collect();
    let [x, y, w, h] = place[..] else { panic!("{line}") };
    app.ask(&format!("mouse down 0 {} {}", x + w / 4, y + h / 4));
    app.ask(&format!("mouse drag 0 {} {}", x + w / 2, y + h / 2));
    app.ask(&format!("mouse up 0 {} {}", x + w / 2, y + h / 2));
    see(&mut app, " marks 1 tool Box");
    app.ask("key down 35 0 1b 1b 1b");
    see(&mut app, "Esc again leaves without the marks");
    // Done: the marked picture takes the place of the one marked.
    app.click("write-markup-done");
    see(&mut app, " marked.png");
    let scene = app.scene();
    assert!(!scene.contains("write-markup ") && !scene.contains("Picture 1.png,"), "{scene}");
}

#[test]
fn a_photo_is_read_as_a_drawing_is() {
    let host = Client::new();
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    let (photo, broken) = (folder.join("photo.jpg"), folder.join("broken.jpg"));
    let bytes = include_bytes!("photo.jpg");
    std::fs::write(&photo, bytes).unwrap();
    std::fs::write(&broken, &bytes[..40]).unwrap();
    let file = |path: &std::path::Path| format!("{{\"name\":\"photo.jpg\",\"type\":\"image/jpeg\",\"bytes\":1,\"path\":{}}}", quoted(&path.display().to_string()));
    let said = |id: &str, path| format!("{{\"id\":\"{id}\",\"kind\":\"user\",\"text\":\"What is this?\",\"files\":[{}],\"state\":\"sent\"}}", file(path));
    // One that an agent looked at comes of the chat, the other two are here.
    let seen = format!(r#"{{"id":"i3","kind":"step","state":"done","verb":"read","title":"Read","what":"photo.jpg","pictures":[{{"type":"image/jpeg","bytes":{},"w":96,"h":64}}],"pictures-from":["{}"]}}"#, bytes.len(), encoded(bytes));
    let script = format!("{}\n{{\"after\":0,\"set\":[{},{},{seen}]}}\n", DONE.lines().next().unwrap(), said("i1", &broken), said("i2", &photo));
    play(&host, &script);
    let mut app = open(&host);
    see(&mut app, "\ntalk-pictures 1 0 0 0 0 asked 3 made 2 failed 1");
}

pub(super) fn encoded(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let digit = |chunk: &[u8], n: usize| {
        let bits = chunk.iter().chain([&0, &0]).take(3).fold(0, |bits, byte| bits << 8 | u32::from(*byte));
        if n > chunk.len() { '=' } else { DIGITS[(bits >> (18 - 6 * n) & 63) as usize] as char }
    };
    bytes.chunks(3).flat_map(|chunk| (0..4).map(move |n| digit(chunk, n))).collect()
}

/// A step that looked at pictures of these sizes, as an agent's driver tells
/// it: how large each is, and their bytes for the chat alone.
fn looked(id: &str, what: &str, sizes: &[(u32, u32)]) -> String {
    let all: Vec<Vec<u8>> = sizes.iter().map(|&(w, h)| png(w, h)).collect();
    let told: Vec<String> = all.iter().zip(sizes).map(|(bytes, (w, h))| format!(r#"{{"type":"image/png","bytes":{},"w":{w},"h":{h}}}"#, bytes.len())).collect();
    let bytes: Vec<String> = all.iter().map(|bytes| format!("\"{}\"", encoded(bytes))).collect();
    format!(r#"{{"id":"{id}","kind":"step","turn":"t1","state":"done","verb":"read","title":"Read","what":"{what}","pictures":[{}],"pictures-from":[{}]}}"#, told.join(","), bytes.join(","))
}

#[test]
fn what_an_agent_looked_at_is_under_its_step_and_large_on_a_press() {
    let host = Client::new();
    let step = |n: usize| format!(r#",{{"id":"r{n}","kind":"step","turn":"t1","state":"done","verb":"run","title":"Ran","what":"cargo check"}}"#);
    let script = |turn: &str, more: &str| format!(
        "{{\"agent\":\"claude\",\"name\":\"Claude Code\"}}\n{}",
        format_args!(r#"{{"after":0,"set":[{{"id":"u1","kind":"user","text":"Look at it","files":[],"state":"sent"}},{{"id":"t1","kind":"turn","began":-70000{turn}}},{},{}{more}]}}"#,
            looked("one", "/tmp/Orbit/shots/first run.png", &[(800, 500)]), looked("many", "Took shots", &[(300, 600), (600, 400), (600, 400), (600, 400), (600, 400), (20, 20)]))
    );
    play(&host, &script("", ""));
    let mut app = open(&host);
    // Under its step, at its final size before it is here, and then itself:
    // asked of the chat, as from any other computer.
    see(&mut app, "\ntalk-picture one/0 ");
    let scene = app.scene();
    let [x, _, w, h] = rect_of(&scene, "talk-picture one/0 ");
    assert_eq!((w, h), (2 * 192, 2 * 120), "{scene}");
    let [step_x, step_y, _, step_h] = rect_of(&scene, "talk-step one ");
    let [files_x, files_y, ..] = rect_of(&scene, "talk-files one ");
    assert!(x == files_x && files_x > step_x && files_y >= step_y + step_h, "{scene}");
    assert!(scene.lines().any(|l| l.starts_with("talk-picture one/0 ") && l.ends_with(" first run.png")), "{scene}");
    // As many as go in a line, then how many more.
    let many = scene.lines().filter(|l| l.starts_with("talk-picture many/")).count();
    let last = scene.lines().rfind(|l| l.starts_with("talk-picture many/")).unwrap().to_owned();
    assert!(many < 6 && last.ends_with(&format!(" +{}", 7 - many)) && last.starts_with(&format!("talk-picture many/{} ", many - 1)), "{scene}");
    until(|| app.scene().lines().any(|l| l.starts_with("talk-pictures 1 ") && l.ends_with(&format!(" asked {many} made {many} failed 0"))));
    // Large on a press, with the others a key away, through every step.
    app.click("talk-picture one/0");
    see(&mut app, "\ntalk-look one/0 ");
    let scene = app.scene();
    assert!(scene.contains(" first run.png 800 × 500 1 of 7") && !scene.contains("\ntalk-step "), "{scene}");
    let [_, _, w, h] = rect_of(&scene, "talk-look one/0 ");
    assert!(w > 2 * 400 && (w * 500 - h * 800).abs() < 2 * 800, "{scene}");
    press(&mut app, 0x7c, 0, [""; 3]);
    see(&mut app, "\ntalk-look many/0 ");
    app.click("talk-look-button after");
    see(&mut app, "\ntalk-look many/1 ");
    app.click("talk-look-button before");
    see(&mut app, "\ntalk-look many/0 ");
    // Past the last the first comes again, and before that the last.
    for (code, times, to) in [(0x7c, 6, "one/0"), (0x7b, 1, "many/5")] {
        for _ in 0..times {
            press(&mut app, code, 0, [""; 3]);
        }
        see(&mut app, &format!("\ntalk-look {to} "));
    }
    // A small one is no larger than a point for each of its pixels.
    assert_eq!(rect_of(&app.scene(), "talk-look many/5 ")[2..], [40, 40]);
    // Opened by the system as a file of its own, the bytes that are shown.
    // One press does, also while the bytes are on their way.
    let mut opened = String::new();
    app.click("talk-look-button open");
    until(|| {
        let links = app.ask("links").replace("\\n", "\n");
        opened = links.split_whitespace().find(|word| word.starts_with('/')).unwrap_or_default().to_owned();
        !opened.is_empty()
    });
    assert!(opened.contains("/pictures/Took-shots-") && opened.ends_with(".png"), "{opened}");
    assert_eq!(std::fs::read(&opened).unwrap(), png(20, 20));
    // Esc leaves it, and so does a press beside it; the one that was folded
    // into "+3" is the first not seen.
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    until(|| !app.scene().contains("\ntalk-look "));
    app.click(last.rsplit_once(' ').unwrap().0.split(' ').take(2).collect::<Vec<_>>().join(" ").as_str());
    see(&mut app, &format!("\ntalk-look many/{} ", many - 1));
    // Beside the buttons over it: Copy is the first of them.
    let [x, y, ..] = rect_of(&app.scene(), "talk-look-button copy ");
    app.ask(&format!("mouse down 0 {} {}", x - 60, y + 10));
    app.ask(&format!("mouse up 0 {} {}", x - 60, y + 10));
    until(|| !app.scene().contains("\ntalk-look "));
    // Steps folded away while it works leave their pictures, small.
    play(&host, &script("", &(1..4).map(step).collect::<String>()));
    see(&mut app, "\ntab 2 ");
    app.click("tab 2");
    see(&mut app, "\ntalk-step r3 ");
    let scene = app.scene();
    assert!(!scene.contains("\ntalk-step one ") && scene.contains("\ntalk-fold one "), "{scene}");
    assert_eq!(rect_of(&scene, "talk-picture many/5 ")[3], 2 * 56, "{scene}");
    // So does a turn that ended, and opens to them as they were.
    play(&host, &script(r#","end":"done","ms":65000"#, r#",{"id":"x1","kind":"text","turn":"t1","text":"It looks right."}"#));
    see(&mut app, "\ntab 3 ");
    app.click("tab 3");
    see(&mut app, " Worked for 1 m 5 s");
    let scene = app.scene();
    assert!(!scene.contains("\ntalk-step ") && scene.contains("\ntalk-picture many/5 "), "{scene}");
    assert_eq!(rect_of(&scene, "talk-files t1 ")[3], 2 * 56, "{scene}");
    app.click("talk-fold t1");
    see(&mut app, "\ntalk-step one ");
    assert_eq!(rect_of(&app.scene(), "talk-picture one/0 ")[3], 2 * 120, "{}", app.scene());
}

#[test]
fn a_held_queue_is_said_only_while_something_waits_in_it() {
    let host = Client::new();
    let script = format!(
        "{}\n{}\n{}\n{}\n",
        r#"{"agent":"claude","name":"Claude Code"}"#,
        r#"{"after":0,"state":{"can":["stop","queue","steer"],"form":"chat"}}"#,
        r#"{"after":0,"set":[{"id":"i1","kind":"user","text":"Go","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":0}]}"#,
        r#"{"after":2500,"set":[{"id":"i2","kind":"turn","began":0,"ms":3000,"end":"failed"}]}"#
    );
    play(&host, &script);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    // Queued while it works, then the turn fails: the queue is held, and
    // said so, with Send Now.
    app.ask("commit Then the docs");
    press(&mut app, 0x24, COMMAND, ["\r", "\r", "\r"]);
    see(&mut app, "\ntalk-dock queued-");
    see(&mut app, "\ntalk-dock go ");
    // Taken out of the queue, nothing waits: nothing is said.
    let unqueue = app.scene().lines().find(|l| l.starts_with("talk-dock unqueue-")).unwrap().split(' ').nth(1).unwrap().to_owned();
    app.click(&format!("talk-dock {unqueue}"));
    until(|| !app.scene().contains("talk-dock queued-"));
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!app.scene().contains("\ntalk-dock go "), "{}", app.scene());
}

/// Words written before a question existed never answer it (0.30.0's
/// lab: the third of three messages typed at once became the first
/// turn's "no"). What was in the field when the card came goes on Return
/// as a message that waits its turn; the card stays open until its own
/// choice answers it; then the messages go, in the order typed.
#[test]
fn words_written_before_a_card_wait_their_turn_and_never_answer_it() {
    let host = Client::new();
    let script = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue"],"form":"chat"}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"write notes/u1.txt: quick 1","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":0}]}
{"after":0,"hold":true,"set":[{"id":"q0","kind":"ask","turn":"i2","of":"allow","title":"Begin?","code":"true","choices":[{"id":"allow","name":"Allow","main":true}],"state":"open"}]}
{"after":3000,"hold":true,"set":[{"id":"q3","kind":"ask","turn":"i2","of":"allow","title":"Write notes/u1.txt?","code":"quick 1","choices":[{"id":"allow","name":"Allow","main":true},{"id":"deny","name":"Don’t Allow","no":true}],"state":"open"}]}
{"after":0,"set":[{"id":"q4","kind":"text","turn":"i2","text":"Wrote it."}]}
{"after":0,"end":"done"}
"#;
    let id = play(&host, script);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask q0 ");
    host.ok(&["chat", "answer", &id, "q0", "allow"]);
    until(|| !app.scene().contains("\ntalk-ask q0 "));
    // Before the card: the second goes and waits, the third stands written.
    let read = || host.ok(&["chat", "read", &id, "--json"]);
    let line = |all: &str, text: &str| all.lines().find(|l| l.contains(&format!(r#""text":"{text}""#))).map(str::to_owned);
    app.ask("commit write notes/u2.txt: quick 2");
    until(|| composer(&mut app) == "write notes/u2.txt: quick 2");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    let started = std::time::Instant::now();
    while line(&read(), "write notes/u2.txt: quick 2").is_none() {
        assert!(started.elapsed() < PATIENCE, "the second did not go: {}\n{}", app.scene(), read());
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    app.ask("commit write notes/u3.txt: quick 3");
    assert!(answer_of(&host, &id, "q3").is_none() && !app.scene().contains("talk-ask q3"), "the card came before the words were written: the test proves nothing");
    see(&mut app, "\ntalk-ask q3 ");
    // Past the card's guard, Return sends the words it found there.
    std::thread::sleep(std::time::Duration::from_millis(1700));
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| line(&read(), "write notes/u3.txt: quick 3").is_some());
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert!(answer_of(&host, &id, "q3").is_none(), "words written before the card answered it: {:?}", answer_of(&host, &id, "q3"));
    let all = read();
    for text in ["write notes/u2.txt: quick 2", "write notes/u3.txt: quick 3"] {
        assert!(line(&all, text).is_some_and(|l| l.contains(r#""state":"waiting""#)), "{text}: {all}");
    }
    assert_eq!(composer(&mut app), "");
    assert!(app.scene().contains("\ntalk-ask q3 "), "{}", app.scene());
    assert!(app.scene().contains("It waits its turn: it goes once the question above is answered."), "{}", app.scene());
    // Its own choice answers it, with no words; then they go, in order.
    press(&mut app, 0x24, COMMAND, ["\r"; 3]);
    until(|| answer_of(&host, &id, "q3").is_some());
    assert!(!answer_of(&host, &id, "q3").unwrap_or_default().contains(r#""words""#));
    until(|| {
        let all = read();
        ["write notes/u2.txt: quick 2", "write notes/u3.txt: quick 3"].iter().all(|text| line(&all, text).is_some_and(|l| l.contains(r#""state":"sent""#)))
    });
    // Nothing says that they wait any more.
    until(|| !app.scene().contains("It waits its turn"));
    let all = read();
    let at = |text: &str| all.lines().position(|l| l.contains(&format!(r#""text":"{text}""#)));
    assert!(at("write notes/u1.txt: quick 1") < at("write notes/u2.txt: quick 2") && at("write notes/u2.txt: quick 2") < at("write notes/u3.txt: quick 3"), "{all}");
}

/// A field that held words before the card came and had more typed after
/// it is still a message of its own: Return sends it whole to wait its turn,
/// a second Return finds nothing to send, and the card is answered only by
/// its own choice. As a person types the rest, key by key, and as the
/// control channel does, in one piece.
#[test]
fn words_begun_before_a_card_and_typed_on_after_it_never_answer_it() {
    for keys in [true, false] {
        let host = Client::new();
        let script = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue"],"form":"chat"}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"write notes/u1.txt: quick 1","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":0}]}
{"after":0,"hold":true,"set":[{"id":"q0","kind":"ask","turn":"i2","of":"allow","title":"Begin?","code":"true","choices":[{"id":"allow","name":"Allow","main":true}],"state":"open"}]}
{"after":2000,"hold":true,"set":[{"id":"q3","kind":"ask","turn":"i2","of":"allow","title":"Write notes/u1.txt?","code":"quick 1","choices":[{"id":"allow","name":"Allow","main":true},{"id":"deny","name":"Don’t Allow","no":true}],"state":"open"}]}
{"after":0,"set":[{"id":"q4","kind":"text","turn":"i2","text":"Wrote it."}]}
{"after":0,"end":"done"}
"#;
        let id = play(&host, script);
        let mut app = open(&host);
        app.ask("focus in");
        see(&mut app, "\ntalk-ask q0 ");
        host.ok(&["chat", "answer", &id, "q0", "allow"]);
        until(|| !app.scene().contains("\ntalk-ask q0 "));
        app.ask("commit say: words before the card");
        assert!(!app.scene().contains("talk-ask q3"), "the card came before the words: the test proves nothing");
        see(&mut app, "\ntalk-ask q3 ");
        if keys {
            for c in " and after it".chars() {
                let typed = c.to_string();
                press(&mut app, if c == ' ' { 0x31 } else { 0 }, 0, [typed.as_str(); 3]);
            }
        } else {
            app.ask("commit  and after it");
        }
        until(|| composer(&mut app) == "say: words before the card and after it");
        press(&mut app, 0x24, 0, ["\r"; 3]);
        std::thread::sleep(std::time::Duration::from_millis(1700));
        press(&mut app, 0x24, 0, ["\r"; 3]);
        std::thread::sleep(std::time::Duration::from_millis(500));
        let all = host.ok(&["chat", "read", &id, "--json"]);
        assert!(answer_of(&host, &id, "q3").is_none(), "keys {keys}: the field answered the card: {all}");
        assert!(all.lines().any(|l| l.contains(r#""text":"say: words before the card and after it""#) && l.contains(r#""state":"waiting""#)), "keys {keys}: {all}");
        assert_eq!(composer(&mut app), "", "keys {keys}");
    }
}

/// The button sends as Return does: words begun before an approval came wait
/// their turn and leave it open, and those written under it are its no.
#[test]
fn the_send_button_over_an_approval_does_as_return_does() {
    for under in [false, true] {
        let host = Client::new();
        let script = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue"],"form":"chat"}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"write notes/u1.txt: quick 1","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":0}]}
{"after":0,"hold":true,"set":[{"id":"q0","kind":"ask","turn":"i2","of":"allow","title":"Begin?","code":"true","choices":[{"id":"allow","name":"Allow","main":true}],"state":"open"}]}
{"after":2000,"hold":true,"set":[{"id":"q3","kind":"ask","turn":"i2","of":"allow","title":"Write notes/u1.txt?","code":"quick 1","choices":[{"id":"allow","name":"Allow","main":true},{"id":"deny","name":"Don’t Allow","no":true}],"state":"open"}]}
{"after":0,"set":[{"id":"q4","kind":"text","turn":"i2","text":"Wrote it."}]}
{"after":0,"end":"done"}
"#;
        let id = play(&host, script);
        let mut app = open(&host);
        app.ask("focus in");
        see(&mut app, "\ntalk-ask q0 ");
        host.ok(&["chat", "answer", &id, "q0", "allow"]);
        until(|| !app.scene().contains("\ntalk-ask q0 "));
        if under {
            see(&mut app, "\ntalk-ask q3 ");
        }
        app.ask("commit write it in docs");
        until(|| composer(&mut app) == "write it in docs");
        if !under {
            assert!(!app.scene().contains("talk-ask q3"), "the card came before the words: the test proves nothing");
            see(&mut app, "\ntalk-ask q3 ");
        }
        // Past the time in which a press may be meant for what stood there.
        std::thread::sleep(std::time::Duration::from_millis(1700));
        app.click("talk-dock send");
        until(|| composer(&mut app).is_empty());
        std::thread::sleep(std::time::Duration::from_millis(400));
        let (answer, all) = (answer_of(&host, &id, "q3"), host.ok(&["chat", "read", &id, "--json"]));
        let waits = all.lines().any(|l| l.contains(r#""text":"write it in docs""#) && l.contains(r#""state":"waiting""#));
        if under {
            assert!(!waits && answer.as_deref().is_some_and(|a| a.contains(r#""choice":"deny""#) && a.contains(r#""words":"write it in docs""#)), "{answer:?}\n{all}");
        } else {
            assert!(waits && answer.is_none(), "{answer:?}\n{all}");
            assert!(app.scene().contains("It waits its turn: it goes once the question above is answered."), "{}", app.scene());
        }
    }
}

/// Under an approval too Return chooses in the menu of files or of commands
/// while it is open: what was written so far was sent as the no, cut in the
/// middle of a file's name.
#[test]
fn return_under_an_approval_chooses_in_the_menu_that_is_open_before_it_says_no() {
    let host = Client::new();
    let id = play(&host, &approval(0));
    std::fs::write(host.0.join("Orbit/README.md"), "Orbit\n").unwrap();
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask i3 0 0 0 0 allow");
    std::thread::sleep(std::time::Duration::from_millis(1700));
    app.ask("commit No, do as @READ");
    see(&mut app, "\ntalk-dock menu-0 ");
    until(|| app.scene().lines().any(|l| l.starts_with("talk-dock menu-0 ") && l.contains("README.md")));
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| composer(&mut app).contains("README.md"));
    assert_eq!(answer_of(&host, &id, "i3"), None, "half of it went as the no");
    app.ask("commit says");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| answer_of(&host, &id, "i3").is_some());
    let answer = answer_of(&host, &id, "i3").unwrap();
    assert!(answer.contains(r#""choice":"deny""#) && answer.contains(r#""words":"No, do as @README.md says""#), "{answer}");
}

/// Words with a quote or a file beside them are a message of their own, which
/// waits its turn: as the approval's no they went without the picture they
/// were about, and that was gone. Don't Allow goes without them, and they stay.
#[test]
fn words_with_a_quote_or_a_file_beside_them_are_no_answer_to_an_approval() {
    let asks = r#"{"after":0,"hold":true,"set":[{"id":"i7","kind":"user","text":"And now?","files":[],"state":"sent"},{"id":"i8","kind":"turn","began":0},{"id":"i9","kind":"ask","turn":"i8","of":"allow","title":"Run this command?","code":"cargo bench","choices":[{"id":"allow","name":"Allow","main":true},{"id":"deny","name":"Don’t Allow","no":true}],"state":"open"}]}"#;
    for (quote, how) in [(true, "Return"), (false, "the button"), (false, "Don’t Allow")] {
        let host = Client::new();
        let id = play(&host, &format!("{DONE}{asks}\n"));
        let picture = host.0.join("window.png");
        std::fs::write(&picture, vec![7u8; 3_000]).unwrap();
        let mut app = open(&host);
        app.ask("focus in");
        see(&mut app, "\ntalk-ask i9 0 0 0 0 allow");
        std::thread::sleep(std::time::Duration::from_millis(1700));
        if quote {
            app.click("talk-under i5/reply");
            see(&mut app, "\nwrite-quote ");
        } else {
            let [x, y, w, h] = rect_of(&app.scene(), "talk-column ");
            app.ask(&format!("drop {} {}\tfile:{}", x + w / 2, y + h / 2, picture.display()));
            see(&mut app, "| files window.png");
            until(|| !app.scene().contains("(on its way)"));
        }
        app.ask("commit Do it like this");
        match how {
            "Return" => press(&mut app, 0x24, 0, ["\r"; 3]),
            "the button" => app.click("talk-dock send"),
            _ => app.click("talk-card choice-deny"),
        }
        let message = |host: &Client| host.ok(&["chat", "read", &id, "--json"]).lines().find(|l| l.contains("Do it like this")).map(str::to_owned);
        if how == "Don’t Allow" {
            until(|| answer_of(&host, &id, "i9").is_some());
            let (answer, scene) = (answer_of(&host, &id, "i9").unwrap(), app.scene());
            assert!(answer.contains(r#""choice":"deny""#) && !answer.contains("words"), "{answer}");
            assert!(message(&host).is_none() && written(&scene).is_some_and(|w| w.starts_with("Do it like this")) && scene.contains("| files window.png"), "{scene}");
            continue;
        }
        see(&mut app, "It waits its turn: it goes once the question above is answered.");
        until(|| message(&host).is_some());
        let sent = message(&host).unwrap();
        assert!(sent.contains(r#""state":"waiting""#) && sent.contains(if quote { "> Idle frames cost" } else { r#""name":"window.png""# }), "{how}: {sent}");
        assert_eq!(answer_of(&host, &id, "i9"), None, "{how}: it was the no");
        assert_eq!(composer(&mut app), "", "{how}");
        // What is written from then on is written under the card.
        app.ask("commit No");
        press(&mut app, 0x24, 0, ["\r"; 3]);
        until(|| answer_of(&host, &id, "i9").is_some_and(|a| a.contains(r#""choice":"deny""#) && a.contains(r#""words":"No""#)));
    }
}

/// A message that waits, changed while an approval asks, goes back to its
/// place by Return: its words were given as the approval's no, and those that
/// had stood in the field were gone.
#[test]
fn a_waiting_message_changed_under_an_approval_is_no_answer_to_it() {
    let host = Client::new();
    let id = play(&host, &approval(0).replace(r#"["stop","queue","steer"]"#, r#"["stop","queue","steer","move"]"#));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask i3 0 0 0 0 allow");
    host.ok(&["chat", "give", &id, "Then the changelog"]);
    until(|| waiting(&mut app).len() == 1);
    std::thread::sleep(std::time::Duration::from_millis(1700));
    app.ask("commit No, only");
    let first = waiting(&mut app)[0].0.clone();
    app.click(&format!("talk-dock edit-{first}"));
    until(|| composer(&mut app).starts_with("Then the changelog"));
    app.ask("commit , in short");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| composer(&mut app) == "No, only");
    assert_eq!(answer_of(&host, &id, "i3"), None, "the message went as the no");
    until(|| host.ok(&["chat", "read", &id, "--json"]).lines().any(|l| l.contains(r#""text":"Then the changelog, in short""#) && l.contains(r#""state":"waiting""#)));
    app.ask("commit  the bench");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| answer_of(&host, &id, "i3").is_some_and(|a| a.contains(r#""words":"No, only the bench""#)));
}

/// Words for an approval that only its Terminal can refuse wait their turn by
/// Return, which did nothing with them.
#[test]
fn words_under_an_approval_without_a_no_wait_their_turn() {
    let host = Client::new();
    let id = play(&host, &approval(0).replace(r#",{"id":"deny","name":"Don’t Allow","no":true}"#, ""));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask i3 0 0 0 0 allow");
    std::thread::sleep(std::time::Duration::from_millis(1700));
    app.ask("commit Only the idle bench");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "It waits its turn: it goes once the question above is answered.");
    until(|| host.ok(&["chat", "read", &id, "--json"]).lines().any(|l| l.contains("Only the idle bench") && l.contains(r#""state":"waiting""#)));
    assert_eq!(answer_of(&host, &id, "i3"), None);
}

/// A line to run or a command written under an approval does what it does
/// anywhere, by Return and by the button, and leaves the approval open: it
/// went as its no, so that "!ls" to look first refused what was asked. One of
/// the agent's own waits its turn. Don't Allow goes without a command, which
/// stays in the field.
#[test]
fn a_command_written_under_an_approval_is_no_answer_to_it() {
    for button in [false, true] {
        let host = Client::new();
        let script = approval(0).replace(r#"["stop","queue","steer"]"#, r#"["stop","queue","steer","shell","compact","status"]"#);
        let commands = r#"{"after":0,"commands":[{"name":"/bench","about":"Run the bench","hint":"which"}]}"#;
        let id = play(&host, &script.replacen('\n', &format!("\n{commands}\n"), 1));
        let mut app = open(&host);
        app.ask("focus in");
        see(&mut app, "\ntalk-ask i3 0 0 0 0 allow");
        std::thread::sleep(std::time::Duration::from_millis(1700));
        let go = |app: &mut App| if button { app.click("talk-dock send") } else { press(app, 0x24, 0, ["\r"; 3]) };
        let read = || host.ok(&["chat", "read", &id, "--json"]);
        let waits = "It waits its turn: it goes once the question above is answered.";
        press(&mut app, 0x12, SHIFT, ["!", "1", "!"]);
        app.ask("commit ls bench");
        until(|| composer(&mut app) == "!ls bench");
        go(&mut app);
        until(|| composer(&mut app).is_empty());
        until(|| read().lines().any(|l| l.contains(r#""title":"You ran","what":"ls bench""#)) || answer_of(&host, &id, "i3").is_some());
        assert_eq!(answer_of(&host, &id, "i3"), None, "button {button}: the line was the no");
        assert!(!app.scene().contains(waits), "button {button}: {}", app.scene());
        // The window's own: the panel of its status opens.
        app.ask("commit /status of it");
        go(&mut app);
        until(|| composer(&mut app).is_empty());
        assert_eq!(answer_of(&host, &id, "i3"), None, "button {button}: the command was the no");
        see(&mut app, "\nparity-panel-status ");
        app.click("parity-close");
        until(|| !app.scene().contains("\nparity-panel-status "));
        // The agent's own, once its list has told of it: the menu comes with
        // the window's own before that.
        app.ask("commit /ben");
        until(|| app.scene().lines().any(|l| l.starts_with("talk-dock menu-0 ") && l.contains("/bench")));
        app.ask("commit ch the idle one");
        until(|| composer(&mut app) == "/bench the idle one" && !app.scene().contains("\ntalk-dock menu-0 "));
        go(&mut app);
        see(&mut app, waits);
        until(|| read().lines().any(|l| l.contains(r#""text":"/bench the idle one""#) && l.contains(r#""state":"waiting""#)));
        assert_eq!(answer_of(&host, &id, "i3"), None, "button {button}: the agent's command was the no");
        app.ask("commit /compact keep the numbers");
        app.click("talk-card choice-deny");
        until(|| answer_of(&host, &id, "i3").is_some());
        let answer = answer_of(&host, &id, "i3").unwrap();
        assert!(answer.contains(r#""choice":"deny""#) && !answer.contains("words"), "button {button}: {answer}");
        assert_eq!(composer(&mut app), "/compact keep the numbers", "button {button}");
    }
}

/// Which commands an agent has, a window asks as the first "/" is typed. One
/// that is sent before the answer came is no word of an approval's no either:
/// a busy computer, or one far away, is slower to answer than Return.
#[test]
fn a_command_sent_before_the_agents_own_are_known_is_no_answer_to_an_approval() {
    let host = Client::new();
    let commands = r#"{"after":0,"commands":[{"name":"/bench","about":"Run the bench","hint":"which"}]}"#;
    let id = play(&host, &approval(0).replacen('\n', &format!("\n{commands}\n"), 1));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask i3 0 0 0 0 allow");
    std::thread::sleep(std::time::Duration::from_millis(1700));
    let slow = crate::pause_core(&host);
    app.ask("commit /bench the idle one");
    until(|| composer(&mut app) == "/bench the idle one");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| composer(&mut app).is_empty());
    drop(slow);
    until(|| answer_of(&host, &id, "i3").is_some() || host.ok(&["chat", "read", &id, "--json"]).lines().any(|l| l.contains(r#""text":"/bench the idle one""#) && l.contains(r#""state":"waiting""#)));
    assert_eq!(answer_of(&host, &id, "i3"), None, "the command was the no");
    see(&mut app, "It waits its turn: it goes once the question above is answered.");
}

/// What an open panel takes answers no approval that asks over it: Return
/// adds the line written in it, Esc leaves the line and then puts the panel
/// away. Such an Esc refused what was asked, and such a Return was lost.
/// Esc is the approval's again once the panel is gone; what is written in
/// the message's field is its no all along.
#[test]
fn the_keys_of_an_open_panel_answer_no_approval() {
    for words in [false, true] {
        let host = Client::new();
        let id = play(&host, &approval(0).replace(r#"["stop","queue","steer"]"#, r#"["stop","queue","steer","memory"]"#));
        let mut app = open(&host);
        app.ask("focus in");
        see(&mut app, "\ntalk-ask i3 0 0 0 0 allow");
        std::thread::sleep(std::time::Duration::from_millis(1700));
        let escape = |app: &mut App| press(app, 0x35, 0, ["\u{1b}"; 3]);
        // An answer is with the agent within this.
        let asks = |app: &mut App, after: &str| {
            std::thread::sleep(std::time::Duration::from_millis(300));
            assert_eq!(answer_of(&host, &id, "i3"), None, "{after}");
            see(app, "\ntalk-ask i3 0 0 0 0 allow");
        };
        app.ask("command 263");
        see(&mut app, "\nparity-panel-memory ready");
        escape(&mut app);
        until(|| !app.scene().contains("\nparity-panel-memory "));
        asks(&mut app, "Esc put the panel away");
        app.ask("command 263");
        see(&mut app, "\nparity-panel-memory ready");
        let line = |app: &mut App| {
            press(app, 0x30, 0, ["\t"; 3]);
            until(|| app.scene().contains(" writing true"));
        };
        line(&mut app);
        app.ask("commit Run the tests first");
        escape(&mut app);
        until(|| app.scene().contains(" writing false"));
        asks(&mut app, "Esc left the line");
        line(&mut app);
        press(&mut app, 0x24, 0, ["\r"; 3]);
        see(&mut app, "\nparity-notice Added to CLAUDE.md.");
        assert_eq!(std::fs::read_to_string(host.0.join("Orbit/CLAUDE.md")).unwrap(), "- Run the tests first\n");
        asks(&mut app, "Return added the line");
        if words {
            app.ask("commit Use the small set");
            until(|| composer(&mut app) == "Use the small set");
            press(&mut app, 0x24, 0, ["\r"; 3]);
            until(|| answer_of(&host, &id, "i3").is_some_and(|a| a.contains(r#""choice":"deny""#) && a.contains(r#""words":"Use the small set""#)));
        } else {
            escape(&mut app);
            until(|| !app.scene().contains("\nparity-panel-memory "));
            asks(&mut app, "Esc put the panel away again");
            escape(&mut app);
            until(|| answer_of(&host, &id, "i3").is_some_and(|a| a.contains(r#""choice":"deny""#) && !a.contains("words")));
        }
    }
}

/// A question from the start, in a chat with a panel of its own.
const SHADES: &str = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue","steer","memory"],"form":"chat"}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Measure it","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":0}]}
{"after":0,"hold":true,"set":[{"id":"i3","kind":"ask","turn":"i2","of":"choose","title":"Which shade?","questions":[{"id":"q1","title":"Which shade?","own":true,"choices":[{"id":"red","name":"Red"},{"id":"blue","name":"Blue"},{"id":"green","name":"Green"}]}],"state":"open"}]}
{"after":0,"set":[{"id":"i4","kind":"text","turn":"i2","text":"Took it."}]}
"#;

/// A number pressed with the bell's list or the card about the conversation
/// open puts that away, and chooses nothing in the question behind it: it
/// was the answer.
#[test]
fn a_number_pressed_with_a_list_open_over_a_question_answers_nothing() {
    for (command, shows) in [(303, "\nbell popover "), (182, "\ntalk-about ")] {
        let host = Client::new();
        let id = play(&host, SHADES);
        let mut app = open(&host);
        app.ask("focus in");
        see(&mut app, "\ntalk-card option-3 ");
        std::thread::sleep(std::time::Duration::from_millis(1700));
        app.ask(&format!("command {command}"));
        see(&mut app, shows);
        press(&mut app, 0x13, 0, ["2", "2", "\""]);
        until(|| !app.scene().contains(shows));
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(answer_of(&host, &id, "i3"), None, "{shows:?}");
        press(&mut app, 0x13, 0, ["2", "2", "\""]);
        until(|| answer_of(&host, &id, "i3").is_some_and(|a| a.contains("blue")));
    }
}

/// Where something shows each choice, it stands in one box, which shows that
/// of the row the keys or the pointer went to; and a press only goes there, so
/// that all of them can be looked at: Return takes the one that is seen. No
/// row moves meanwhile. What the box has no room for moves in it, with the
/// wheel as with the keys.
#[test]
fn what_shows_a_choice_is_looked_at_before_it_is_taken() {
    let host = Client::new();
    let tall = "| a row of it, and all of it on one line, however long that is: it is not broken to fit into the box, and moves sideways |\\n".repeat(30);
    let shown = |name: &str, preview: &str| format!(r#""name":"{name}","preview":"{preview}"}}"#);
    let script = SHADES.replace(r#""name":"Red"}"#, &shown("Red", "+--+\\n|  |\\n+--+")).replace(r#""name":"Blue"}"#, &shown("Blue", &tall));
    let id = play(&host, &script);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-preview 1 ");
    let places = |app: &mut App| {
        let scene = app.scene();
        ["talk-card option-1 ", "talk-card option-2 ", "talk-card option-3 "].map(|name| rect_of(&scene, name))
    };
    let (first, rows) = (rect_of(&app.scene(), "talk-preview 1 "), places(&mut app));
    std::thread::sleep(std::time::Duration::from_millis(500));
    // The pointer over a choice looks at it, and chooses nothing.
    let [x, y, w, h] = rows[1];
    app.ask(&format!("mouse move 0 {} {}", x + w / 2, y + h / 2));
    see(&mut app, "\ntalk-preview 2 ");
    assert!(app.scene().contains(" question 1 at 0 chosen  "), "{}", app.scene());
    app.click("talk-card option-2");
    see(&mut app, " question 1 at 1 chosen blue ");
    assert_eq!((rect_of(&app.scene(), "talk-preview 2 "), places(&mut app)), (first, rows));
    assert!(app.scene().contains(" at 0 0 of "), "{}", app.scene());
    press(&mut app, 0x7d, SHIFT, ["\u{f701}"; 3]);
    see(&mut app, " at 0 45 of ");
    let [x, y, w, h] = rect_of(&app.scene(), "talk-preview ");
    app.ask(&format!("wheel-sideways {} {} -30 pixels", x + w / 2, y + h / 2));
    until(|| app.scene().lines().any(|l| l.starts_with("talk-preview ") && l.contains(" 45 of ") && !l.contains(" at 0 ")));
    // To the third, which nothing shows, and back.
    press(&mut app, 0x7d, 0, ["\u{f701}"; 3]);
    see(&mut app, "\ntalk-preview 3 ");
    assert_eq!(places(&mut app), rows);
    press(&mut app, 0x7e, 0, ["\u{f700}"; 3]);
    see(&mut app, " at 0 0 of ");
    assert_eq!(answer_of(&host, &id, "i3"), None);
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| answer_of(&host, &id, "i3").is_some_and(|a| a.contains("blue")));
}

/// Esc folds a question to a line and opens it again, and so do its arrow
/// and a press on the line. The agent hears nothing of that and is not
/// stopped, and what is written meanwhile waits its turn.
#[test]
fn esc_folds_a_question_to_a_line_and_stops_nothing() {
    let host = Client::new();
    let id = play(&host, SHADES);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-card option-3 ");
    let whole = rect_of(&app.scene(), "talk-card card ");
    let escape = |app: &mut App| press(app, 0x35, 0, ["\u{1b}"; 3]);
    escape(&mut app);
    see(&mut app, "\ntalk-folded i3 ");
    until(|| rect_of(&app.scene(), "talk-card card ")[3] * 2 < whole[3]);
    assert!(!app.scene().contains("\ntalk-card option-"), "{}", app.scene());
    // A number is a word of the message now.
    press(&mut app, 0x13, 0, ["2", "2", "\""]);
    app.ask("commit  things for later");
    until(|| composer(&mut app) == "2 things for later");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "\ntalk-waiting ");
    see(&mut app, "It waits its turn: it goes once the question above is answered.");
    // Command-Return in the empty field sends it not past the question.
    press(&mut app, 0x24, COMMAND, ["\r"; 3]);
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(app.scene().contains("\ntalk-waiting "), "{}", app.scene());
    escape(&mut app);
    see(&mut app, "\ntalk-card option-3 ");
    app.click("talk-card fold");
    see(&mut app, "\ntalk-folded i3 ");
    std::thread::sleep(std::time::Duration::from_millis(500));
    app.click("talk-card fold");
    see(&mut app, "\ntalk-card option-3 ");
    assert_eq!(answer_of(&host, &id, "i3"), None);
    press(&mut app, 0x13, 0, ["2", "2", "\""]);
    until(|| answer_of(&host, &id, "i3").is_some_and(|a| a.contains("blue")));
    see(&mut app, "\ntalk-text i4 ");
}

/// Close Tab with the card about the conversation open closes the card
/// alone, and no chat behind it.
#[test]
fn close_tab_closes_the_card_about_the_conversation_and_not_the_chat() {
    let host = Client::new();
    play(&host, SHADES);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-card option-3 ");
    app.ask("command 182");
    see(&mut app, "\ntalk-about ");
    app.ask("command 7");
    until(|| !app.scene().contains("\ntalk-about "));
    std::thread::sleep(std::time::Duration::from_millis(300));
    let scene = app.scene();
    assert!(scene.contains("\ntalk-card option-3 ") && !scene.contains("close card ") && host.ok(&["layout"]).contains("tab 1"), "{scene}");
}

/// A panel chosen while a question stands in its place says so on the
/// question's card. It opened under it, unseen, and came up by itself with
/// the keys once the question was answered.
#[test]
fn a_panel_chosen_while_a_question_stands_says_what_is_in_its_place() {
    let host = Client::new();
    let id = play(&host, SHADES);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-card option-3 ");
    app.ask("command 263");
    see(&mut app, "\ntalk-refused i3 0 0 0 0 Answer this question first: it stands where Instructions would open.");
    std::thread::sleep(std::time::Duration::from_millis(1700));
    app.click("talk-card option-2");
    until(|| answer_of(&host, &id, "i3").is_some_and(|a| a.contains("blue")));
    see(&mut app, "\ntalk-text i4 ");
    app.still();
    assert!(!app.scene().contains("\nparity-panel-"), "{}", app.scene());
    app.ask("command 263");
    see(&mut app, "\nparity-panel-memory ready");
}

/// A question stands where the panel over the field was: a press on its
/// answers is for them, and was for the panel that nobody saw.
#[test]
fn a_question_that_comes_over_an_open_panel_is_answered_where_the_panel_was() {
    let host = Client::new();
    let script = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue","steer","memory"],"form":"chat"}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Measure it","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":0}]}
{"after":4000,"hold":true,"set":[{"id":"i3","kind":"ask","turn":"i2","of":"choose","title":"Which shade?","questions":[{"id":"q1","title":"Which shade?","own":true,"choices":[{"id":"red","name":"Red"},{"id":"blue","name":"Blue"},{"id":"green","name":"Green"}]}],"state":"open"}]}
{"after":0,"set":[{"id":"i4","kind":"text","turn":"i2","text":"Took it."}]}
"#;
    let id = play(&host, script);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("command 263");
    see(&mut app, "\nparity-panel-memory ready");
    app.click("parity-field");
    until(|| app.scene().contains(" writing true"));
    let [x, y, w, h] = rect_of(&app.scene(), "write-panel memory ");
    see(&mut app, "\ntalk-card option-3 ");
    std::thread::sleep(std::time::Duration::from_millis(1700));
    let scene = app.scene();
    let under = (1..=3).find(|n| {
        let [a, b, c, d] = rect_of(&scene, &format!("talk-card option-{n} "));
        (x..x + w).contains(&(a + c / 2)) && (y..y + h).contains(&(b + d / 2))
    });
    let n = under.unwrap_or_else(|| panic!("no answer stands where the panel was: {scene}"));
    app.click(&format!("talk-card option-{n}"));
    let choice = ["red", "blue", "green"][n - 1];
    until(|| answer_of(&host, &id, "i3").is_some_and(|a| a.contains(&format!(r#""{choice}""#))));
    see(&mut app, "\nparity-panel-memory ready");
}

/// Esc is for what the pointer holds and for what lies over the window or in
/// it before a card: an edge being dragged goes back, the list and the panel
/// over a narrow window go away, a waiting message being dragged stays where
/// it was, and words chosen in the conversation are let go of. Each such Esc
/// refused what the agent asked. The next is the card's.
#[test]
fn esc_for_what_is_held_or_lies_over_the_window_refuses_nothing() {
    let host = Client::new();
    let id = play(&host, &approval(0).replace(r#"["stop","queue","steer"]"#, r#"["stop","queue","steer","move"]"#));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask i3 0 0 0 0 allow");
    let escape = |app: &mut App, over: &str| {
        press(app, 0x35, 0, ["\u{1b}"; 3]);
        // An answer is with the agent within this.
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(answer_of(&host, &id, "i3"), None, "{over}");
        see(app, "\ntalk-ask i3 0 0 0 0 allow");
    };
    let edge = |app: &mut App| rect_of(&app.scene(), "edge sidebar ");
    let [was, y, wide, high] = edge(&mut app);
    let (x, y) = (was + wide / 2, y + high / 2);
    app.at_once(&[format!("mouse down 0 {x} {y}"), format!("mouse drag 0 {} {y}", x + 40), format!("mouse drag 0 {} {y}", x + 80)]);
    assert_eq!(edge(&mut app)[0], was + 80, "{}", app.scene());
    escape(&mut app, "the Sidebar's edge held");
    assert_eq!(edge(&mut app)[0], was, "{}", app.scene());
    // Held on, it is dragged no more.
    app.at_once(&[format!("mouse drag 0 {} {y}", x + 60), format!("mouse up 0 {} {y}", x + 60)]);
    assert_eq!(edge(&mut app)[0], was, "{}", app.scene());

    host.ok(&["chat", "give", &id, "Then the changelog"]);
    host.ok(&["chat", "give", &id, "And the old numbers"]);
    until(|| waiting(&mut app).len() == 2);
    // A press just as one comes to its place is not for it.
    std::thread::sleep(std::time::Duration::from_millis(500));
    let rows = waiting(&mut app);
    let ((first, [_, over, ..]), (second, [x, y, w, h])) = (rows[0].clone(), rows[1].clone());
    let (x, y) = (x + 60.min(w / 2), y + h / 2);
    app.at_once(&[format!("mouse down 0 {x} {y}"), format!("mouse drag 0 {x} {}", (y + over) / 2), format!("mouse drag 0 {x} {}", over - 4)]);
    escape(&mut app, "a waiting message held");
    app.ask(&format!("mouse up 0 {x} {}", over - 4));
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(waiting(&mut app).iter().map(|(id, _)| id.clone()).collect::<Vec<_>>(), [first, second], "{}", app.scene());

    let [x, y, w, h] = rect_of(&app.scene(), "talk-said i1 ");
    let (x, y) = (x + w / 2, y + h / 2);
    app.at_once(&[format!("mouse down 0 {x} {y} 2"), format!("mouse up 0 {x} {y} 2")]);
    assert!(["ok Measure", "ok it"].contains(&app.ask("copy").trim_end()));
    escape(&mut app, "words chosen in the conversation");

    app.ask("resize 480 700");
    let listed = |app: &mut App| app.row("local.Orbit").is_some();
    until(|| !listed(&mut app));
    app.ask("command 26");
    until(|| listed(&mut app));
    escape(&mut app, "the list over a narrow window");
    assert!(!listed(&mut app), "{}", app.scene());
    app.ask("command 79");
    see(&mut app, "\npanel over ");
    escape(&mut app, "the panel over a narrow window");
    assert!(!app.scene().contains("\npanel "), "{}", app.scene());
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    until(|| answer_of(&host, &id, "i3").is_some_and(|a| a.contains(r#""choice":"deny""#)));
}

/// A question over the field while something is written there, `written` as it
/// came; it asks once that stands in the field.
fn asked_over(host: &Client, written: impl FnOnce(&mut App, &str)) -> (App, String) {
    std::fs::create_dir_all(host.0.join("Orbit")).unwrap();
    for name in ["render.rs", "render_test.rs"] {
        std::fs::write(host.0.join("Orbit").join(name), "fn a() {}\n").unwrap();
    }
    let script = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue","steer","move"],"form":"chat"}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Measure it","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":0}]}
{"after":5000,"hold":true,"set":[{"id":"i30","kind":"ask","turn":"i2","of":"choose","title":"Which shade?","questions":[{"id":"q1","title":"Which shade?","own":true,"choices":[{"id":"red","name":"Red"},{"id":"blue","name":"Blue"},{"id":"green","name":"Green"}]}],"state":"open"}]}
{"after":0,"set":[{"id":"i40","kind":"text","turn":"i2","text":"Took it."}]}
"#;
    let id = play(host, script);
    let mut app = open(host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    // The arrow brings up again what was said, once the chat has told it.
    see(&mut app, "\ntalk-said i1 ");
    written(&mut app, &id);
    assert!(!app.scene().contains("\ntalk-ask "), "the question came before the words: {}", app.scene());
    see(&mut app, "\ntalk-ask i30 0 0 0 0 choose");
    // What is typed on as it comes is for the field in any case.
    std::thread::sleep(std::time::Duration::from_millis(1700));
    see(&mut app, "at 0 chosen  guarded false");
    (app, id)
}

/// What is open in the field has its keys though a question stands over it:
/// the arrows and Return choose in the menu of files, and Esc closes it, gives
/// up the change of a waiting message, or gives back what stood there before
/// one was brought up again. Esc passed the question over each time, the
/// arrows moved among its answers, and Return sent the unfinished words.
#[test]
fn what_is_open_in_the_field_has_its_keys_before_a_question() {
    let asks = |host: &Client, id: &str, app: &mut App, after: &str| {
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(answer_of(host, id, "i30"), None, "{after}");
        see(app, " question 1 at 0 chosen  ");
    };
    let host = Client::new();
    let (mut app, id) = asked_over(&host, |app, _| {
        type_keys(app, "Look at @rend", std::time::Duration::from_millis(10));
        see(app, "\ntalk-dock menu-1 ");
    });
    press(&mut app, 0x7d, 0, ["\u{f701}"; 3]);
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| composer(&mut app).starts_with("Look at @render_test.rs"));
    asks(&host, &id, &mut app, "Return chose the second file");
    type_keys(&mut app, "and @rend", std::time::Duration::from_millis(10));
    see(&mut app, "\ntalk-dock menu-1 ");
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    until(|| !app.scene().contains("\ntalk-dock menu-"));
    asks(&host, &id, &mut app, "Esc closed the menu");
    // Then it is the question's again.
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    see(&mut app, "\ntalk-folded i30 ");
    drop(app);

    let host = Client::new();
    let (mut app, id) = asked_over(&host, |app, id| {
        host.ok(&["chat", "give", id, "Then the changelog"]);
        until(|| waiting(app).len() == 1);
        let first = waiting(app)[0].0.clone();
        app.click(&format!("talk-dock edit-{first}"));
        until(|| composer(app).starts_with("Then the changelog"));
    });
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    until(|| waiting(&mut app).len() == 1 && composer(&mut app).is_empty());
    asks(&host, &id, &mut app, "Esc gave the change up");
    // One brought up again over what is written.
    drop(app);

    let host = Client::new();
    let (mut app, id) = asked_over(&host, |app, _| {
        press(app, 0x7e, 0, ["\u{f700}"; 3]);
        until(|| composer(app).starts_with("Measure it"));
    });
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    until(|| composer(&mut app).is_empty());
    asks(&host, &id, &mut app, "Esc gave the empty field back");
}

/// A waiting message is taken up and emptied, to be written anew, and the
/// agent asks something just then: what is typed answers that. Answered on
/// another device before that went, it is in the field once the change is
/// left, and the message waits as it was. It went into the message being
/// changed, and was gone with the change.
#[test]
fn what_was_written_for_a_question_stays_out_of_the_waiting_message_being_changed() {
    let host = Client::new();
    let (mut app, id) = asked_over(&host, |app, id| {
        host.ok(&["chat", "give", id, "Then the changelog"]);
        until(|| waiting(app).len() == 1);
        let first = waiting(app)[0].0.clone();
        app.click(&format!("talk-dock edit-{first}"));
        until(|| composer(app) == "Then the changelog");
        app.ask("select-all");
        press(app, 0x33, 0, ["\u{7f}"; 3]);
        until(|| composer(app).is_empty());
    });
    type_keys(&mut app, "a little of both", std::time::Duration::from_millis(10));
    see(&mut app, " written a little of both");
    host.ok(&["chat", "answer", &id, "i30", "red"]);
    see(&mut app, "what you wrote for it is in the field once this change is done.");
    assert_eq!(composer(&mut app), "");
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    until(|| waiting(&mut app).len() == 1 && composer(&mut app) == "a little of both");
    let read = host.ok(&["chat", "read", &id, "--json"]);
    assert!(read.contains(r#""text":"Then the changelog""#) && !read.contains("a little of both"), "{read}");
}

/// Words begun before a question came are gone on with under it, their spaces
/// and numbers too: a space chose the answer at hand and was missing in the
/// words, and a number answered.
#[test]
fn words_gone_on_with_under_a_question_answer_nothing() {
    let host = Client::new();
    let (mut app, id) = asked_over(&host, |app, _| type_keys(app, "Use", std::time::Duration::from_millis(10)));
    type_keys(&mut app, " 2 threads", std::time::Duration::from_millis(30));
    until(|| composer(&mut app) == "Use 2 threads");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(answer_of(&host, &id, "i30"), None);
    see(&mut app, " question 1 at 0 chosen  ");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "Your message waits its turn: it goes once this question is answered.");
    // With the field empty a number is an answer.
    press(&mut app, 0x13, 0, ["2", "2", "\""]);
    until(|| answer_of(&host, &id, "i30").is_some_and(|a| a.contains(r#""q1":["blue"]"#)));
}

/// A press is for what was seen where it falls: the second one of a double
/// click answers no further question of the card, and one just as a card
/// comes, meant for what stood there before, answers nothing.
#[test]
fn a_press_meant_for_what_was_there_before_answers_nothing() {
    let host = Client::new();
    let script = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue","steer"],"form":"chat"}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Measure it","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":0}]}
{"after":0,"hold":true,"set":[{"id":"i3","kind":"ask","turn":"i2","of":"choose","title":"Which shade?","questions":[{"id":"q1","title":"Which shade?","choices":[{"id":"red","name":"Red"},{"id":"blue","name":"Blue"}]},{"id":"q2","title":"Which size?","choices":[{"id":"small","name":"Small"},{"id":"large","name":"Large"}]}],"state":"open"}]}
{"after":0,"set":[{"id":"i4","kind":"text","turn":"i2","text":"Took it."}]}
{"after":3000,"hold":true,"set":[{"id":"i5","kind":"ask","turn":"i2","of":"allow","title":"Run this command?","code":"cargo bench","choices":[{"id":"allow","name":"Allow","main":true},{"id":"deny","name":"Don’t Allow","no":true}],"state":"open"}]}
{"after":0,"set":[{"id":"i6","kind":"text","turn":"i2","text":"Ran it."}]}
"#;
    let id = play(&host, script);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-card option-1 ");
    let (x, y) = app.center_of("talk-card option-1");
    app.at_once(&[format!("mouse down 0 {x} {y}"), format!("mouse up 0 {x} {y}")]);
    std::thread::sleep(std::time::Duration::from_millis(80));
    app.at_once(&[format!("mouse down 0 {x} {y} 2"), format!("mouse up 0 {x} {y} 2")]);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(answer_of(&host, &id, "i3"), None);
    see(&mut app, " question 2 at 0 chosen  ");
    // Where the Allow of the next card will stand.
    let (x, y) = {
        let other = Client::new();
        play(&other, &approval(0));
        let mut app = open(&other);
        app.ask("focus in");
        see(&mut app, "\ntalk-card choice-allow ");
        app.center_of("talk-card choice-allow")
    };
    app.click("talk-card option-2");
    see(&mut app, " question 2 at 1 chosen large ");
    app.click("talk-card answer");
    until(|| answer_of(&host, &id, "i3").is_some_and(|a| a.contains(r#""q1":["red"]"#) && a.contains(r#""q2":["large"]"#)));
    // It comes three seconds after that answer, and is pressed there again
    // and again until it is in sight. A press that a busy computer hands on
    // long after that proves nothing.
    let (deadline, mut not_there) = (patience(), std::time::Instant::now());
    let at_once = loop {
        app.at_once(&[format!("mouse down 0 {x} {y}"), format!("mouse up 0 {x} {y}")]);
        let pressed = std::time::Instant::now();
        if app.scene().contains("\ntalk-card choice-allow ") {
            break pressed.duration_since(not_there) < std::time::Duration::from_millis(350);
        }
        assert!(pressed < deadline, "{}", app.scene());
        not_there = pressed;
    };
    std::thread::sleep(std::time::Duration::from_millis(500));
    if at_once {
        assert_eq!(answer_of(&host, &id, "i5"), None);
    }
    if answer_of(&host, &id, "i5").is_none() {
        app.click("talk-card choice-allow");
    }
    until(|| answer_of(&host, &id, "i5").is_some_and(|a| a.contains(r#""choice":"allow""#)));
}

/// A press in the message's field takes the keys from the line of a panel
/// open over it: what was typed then went on in the panel's line, which
/// Return adds to what the agent remembers.
#[test]
fn a_press_in_the_field_takes_the_keys_from_an_open_panels_line() {
    let host = Client::new();
    let id = play(&host, &DONE.replacen(r#""steer""#, r#""steer","memory""#, 1));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("command 263");
    see(&mut app, "\nparity-panel-memory ready");
    app.click("parity-field");
    until(|| app.scene().contains(" writing true"));
    type_keys(&mut app, "Run", std::time::Duration::from_millis(10));
    let [x, y, w, h] = rect_of(&app.scene(), "talk-composer ");
    app.ask(&format!("click {} {}", x + w / 2, y + h / 2));
    type_keys(&mut app, "Go on", std::time::Duration::from_millis(10));
    until(|| composer(&mut app) == "Go on");
    let scene = app.scene();
    assert!(scene.contains(" writing false") && scene.lines().any(|l| l.starts_with("parity-field ") && l.ends_with("text Run")), "{scene}");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| host.ok(&["chat", "read", &id, "--json"]).contains(r#""text":"Go on""#));
    assert!(!host.0.join("Orbit/CLAUDE.md").exists());
}

/// What was written after a command that could not be done is in the field
/// again, as it was written, with why over it: the question of a side
/// question asked before the first answer, or that the agent has no record
/// to begin from, and what the summary of a compacting was to keep. They
/// were gone from the field, and stood nowhere.
#[test]
fn what_was_written_after_a_command_that_is_refused_is_in_the_field_again() {
    let of = |script: &str| script.replacen(r#""name":"Claude Code"}"#, r#""name":"Claude Code","session":"3f1c5a0e-9b1d-4c58-9a55-0d2f3c6b7a10"}"#, 1).replacen(r#""queue","steer""#, r#""queue","steer","side","compact""#, 1).replacen(r#""compact","compact""#, r#""compact""#, 1);
    let host = Client::new();
    let id = play(&host, &of(RUNNING));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-step i3 ");
    let said = |app: &mut App, why: &str| {
        until(|| app.scene().lines().any(|l| l.starts_with("talk-warning ") && l.contains(why)));
        composer(app)
    };
    // No turn is whole yet for a side question to go on from.
    app.ask("commit /btw is this safe?");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    assert_eq!(said(&mut app, "Available after the first answer."), "/btw is this safe?");
    // Written on, it goes as what it is then.
    app.ask("command 21");
    app.ask("commit /compact keep the numbers");
    until(|| composer(&mut app) == "/compact keep the numbers");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    assert_eq!(said(&mut app, "A play does not do that."), "/compact keep the numbers");
    assert!(!host.ok(&["chat", "read", &id, "--json"]).contains("keep the numbers"));
    drop(app);

    // The agent keeps no record of the conversation: its program says so,
    // after the field was given back.
    let host = Client::new();
    play(&host, &of(DONE));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-text i5 ");
    app.ask("commit /side what is dirty?");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| app.scene().contains("\ntalk-warning "));
    assert_eq!(composer(&mut app), "/side what is dirty?", "{}", app.scene());
}

/// A chat in a window with a stand-in for the microphone, which hears
/// `said` from the first moment on; talking sends what it heard by itself.
pub(super) fn a_chat_that_hears(host: &Client, script: &str, said: &str) -> (App, String) {
    std::fs::write(host.0.join("voice.txt"), format!("microphone allowed\nrecognition allowed\nkeyboard en\npreferred en-US\nregion US\nlanguage en-US English (United States)\n0 level 0.2 0.3\n0 partial {said}\n")).unwrap();
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/settings"), "voice-hears = apple\nvoice-sends = on\n").unwrap();
    let id = play(host, script);
    let path = format!("{}:/usr/bin:/bin", host.0.display());
    let mut app = App::launch(host.command(&["app", "--control"]).env("PATH", path).env("MOONSHIP_VOICE_SCRIPT", host.0.join("voice.txt")));
    app.ask("resize 1280 800");
    app.ask("focus in");
    see(&mut app, "\nvoice-mic mic ");
    (app, id)
}

/// Words being said as an approval comes were begun before it: they are a
/// message of their own, which waits, also where talking sends what it heard
/// by itself. They went as its no. Thrown away, they are none, and what is
/// written then is written for it.
#[test]
fn what_was_being_said_as_an_approval_came_is_no_answer_to_it() {
    for kept in [true, false] {
        let host = Client::new();
        let (mut app, id) = a_chat_that_hears(&host, &approval(4000), "Read the notes too");
        app.ask("command 390");
        until(|| app.scene().lines().any(|line| line.starts_with("voice listening ") && line.contains("Read the notes too")));
        assert!(!app.scene().contains("\ntalk-ask "), "the approval came before the words: {}", app.scene());
        see(&mut app, "\ntalk-card choice-deny ");
        if kept {
            app.ask("command 390");
            see(&mut app, "\nvoice idle ");
            until(|| host.ok(&["chat", "read", &id]).contains("Read the notes too"));
            assert_eq!(answer_of(&host, &id, "i3"), None, "{}", host.ok(&["chat", "read", &id, "--json"]));
            see(&mut app, "\ntalk-warning 1 0 0 0 0 It waits its turn");
        } else {
            app.click("voice-cancel cancel");
            see(&mut app, "\nvoice idle ");
            app.ask("commit Run only the idle bench");
            press(&mut app, 0x24, 0, ["\r"; 3]);
            until(|| answer_of(&host, &id, "i3").is_some_and(|a| a.contains(r#""choice":"deny""#) && a.contains(r#""words":"Run only the idle bench""#)));
        }
    }
}

/// What is said with a question in front is the answer to it in one's own
/// words, after what was typed of that: it went in a field nobody saw, and
/// what was typed so far was the answer. What was being said as the question
/// came is a message, which waits.
#[test]
fn what_is_said_answers_the_question_that_was_there_as_it_was_begun() {
    for after in [0, 4000] {
        let host = Client::new();
        let script = format!(
            r#"{{"agent":"claude","name":"Claude Code"}}
{{"after":0,"state":{{"can":["stop","queue","steer","move"],"form":"chat"}}}}
{{"after":0,"set":[{{"id":"i1","kind":"user","text":"Paint it","files":[],"state":"sent"}},{{"id":"i2","kind":"turn","began":0}}]}}
{{"after":{after},"hold":true,"set":[{{"id":"i3","kind":"ask","turn":"i2","of":"choose","title":"Which shade?","questions":[{{"id":"q1","title":"Which shade?","own":true,"choices":[{{"id":"red","name":"Red"}},{{"id":"blue","name":"Blue"}}]}}],"state":"open"}}]}}
{{"after":0,"set":[{{"id":"i4","kind":"text","turn":"i2","text":"Took it."}}]}}
"#
        );
        let (mut app, id) = a_chat_that_hears(&host, &script, "a little paler");
        let first = after == 0;
        if first {
            see(&mut app, "\ntalk-card option-2 ");
            app.ask("commit Blue, but");
            see(&mut app, "\ntalk-own i3 ");
        }
        app.ask("command 390");
        until(|| app.scene().lines().any(|line| line.starts_with("voice listening ") && line.contains("a little paler")));
        see(&mut app, "\ntalk-card option-2 ");
        // Its bars and its buttons are over the field, whichever that is.
        see(&mut app, "\nvoice-cancel cancel ");
        app.ask("command 390");
        see(&mut app, "\nvoice idle ");
        if first {
            until(|| answer_of(&host, &id, "i3").is_some_and(|a| a.contains(r#""q1":["Blue, but a little paler"]"#)));
            assert!(!host.ok(&["chat", "read", &id, "--json"]).contains(r#""kind":"user","text":"a little paler""#));
        } else {
            until(|| host.ok(&["chat", "read", &id]).contains("a little paler"));
            see(&mut app, "Your message waits its turn: it goes once this question is answered.");
            assert_eq!(answer_of(&host, &id, "i3"), None);
        }
    }
}

/// Return after what was said sends that, and nothing else: with a line half
/// written in an open panel it was that line's.
#[test]
fn the_return_after_what_was_said_adds_no_line_of_an_open_panel() {
    let host = Client::new();
    let (mut app, id) = a_chat_that_hears(&host, &DONE.replace(r#""compact""#, r#""compact","memory""#), "Read the notes too");
    app.ask("command 263");
    see(&mut app, "\nparity-panel-memory ready");
    app.click("parity-field");
    until(|| app.scene().contains(" writing true"));
    app.ask("commit Run the te");
    app.ask("command 390");
    until(|| app.scene().lines().any(|line| line.starts_with("voice listening ") && line.contains("Read the notes too")));
    app.ask("command 390");
    until(|| host.ok(&["chat", "read", &id]).contains("Read the notes too"));
    assert!(!host.0.join("Orbit/CLAUDE.md").exists(), "{:?}", std::fs::read_to_string(host.0.join("Orbit/CLAUDE.md")));
    assert!(app.scene().contains("text Run the te"), "{}", app.scene());
}

/// Words that are brought into the field under an approval were not written
/// for it: a draft that was put aside and a message sent before went as its
/// no. They are a message of their own, as on the phones.
#[test]
fn a_draft_taken_up_or_an_earlier_message_is_no_answer_to_an_approval() {
    for earlier in [false, true] {
        let host = Client::new();
        let id = play(&host, &approval(4000));
        let mut app = open(&host);
        app.ask("focus in");
        see(&mut app, "\ntalk-composer ");
        app.ask("commit Try it with one thread");
        press(&mut app, 0x01, COMMAND, ["s", "s", "S"]);
        until(|| composer(&mut app).is_empty());
        assert!(!app.scene().contains("\ntalk-ask "), "the approval came before the draft was put aside: {}", app.scene());
        see(&mut app, "\ntalk-card choice-deny ");
        let words = if earlier { "Measure it" } else { "Try it with one thread" };
        if earlier {
            press(&mut app, 0x7e, 0, [""; 3]);
        } else {
            press(&mut app, 0x01, COMMAND, ["s", "s", "S"]);
        }
        until(|| composer(&mut app) == words);
        // Past the time in which keys are held back from the card.
        std::thread::sleep(std::time::Duration::from_millis(1700));
        press(&mut app, 0x24, 0, ["\r"; 3]);
        see(&mut app, "\ntalk-warning 1 0 0 0 0 It waits its turn");
        assert_eq!(answer_of(&host, &id, "i3"), None, "{words}");
    }
}

/// The words from before an approval sent to wait their turn, by Return or by
/// the button, what is pasted then is written under it: it is its no.
#[test]
fn words_pasted_under_an_approval_are_its_no_once_those_from_before_it_went() {
    for button in [false, true] {
        let host = Client::new();
        let script = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue"],"form":"chat"}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"write notes/u1.txt: quick 1","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":0}]}
{"after":0,"hold":true,"set":[{"id":"q0","kind":"ask","turn":"i2","of":"allow","title":"Begin?","code":"true","choices":[{"id":"allow","name":"Allow","main":true}],"state":"open"}]}
{"after":2000,"hold":true,"set":[{"id":"q3","kind":"ask","turn":"i2","of":"allow","title":"Write notes/u1.txt?","code":"quick 1","choices":[{"id":"allow","name":"Allow","main":true},{"id":"deny","name":"Don’t Allow","no":true}],"state":"open"}]}
{"after":0,"set":[{"id":"q4","kind":"text","turn":"i2","text":"Wrote it."}]}
{"after":0,"end":"done"}
"#;
        let id = play(&host, script);
        let mut app = open(&host);
        app.ask("focus in");
        see(&mut app, "\ntalk-ask q0 ");
        host.ok(&["chat", "answer", &id, "q0", "allow"]);
        until(|| !app.scene().contains("\ntalk-ask q0 "));
        app.ask("commit write it in docs");
        until(|| composer(&mut app) == "write it in docs");
        assert!(!app.scene().contains("talk-ask q3"), "the card came before the words: the test proves nothing");
        see(&mut app, "\ntalk-ask q3 ");
        // Past the time in which a press may be meant for what stood there.
        std::thread::sleep(std::time::Duration::from_millis(1700));
        if button {
            app.click("talk-dock send");
        } else {
            press(&mut app, 0x24, 0, ["\r"; 3]);
        }
        see(&mut app, "It waits its turn: it goes once the question above is answered.");
        app.ask("paste No, in the tests folder");
        until(|| composer(&mut app) == "No, in the tests folder");
        press(&mut app, 0x24, 0, ["\r"; 3]);
        until(|| answer_of(&host, &id, "q3").is_some_and(|a| a.contains(r#""choice":"deny""#) && a.contains(r#""words":"No, in the tests folder""#)));
    }
}

/// Words written over the question of trust are no answer to it: by the
/// button too they wait for the agent.
#[test]
fn the_send_button_over_the_question_of_trust_answers_nothing() {
    let host = Client::new();
    let script = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue","steer"],"form":"chat"}}
{"after":0,"hold":true,"set":[{"id":"trust-1","kind":"ask","of":"allow","trust":true,"title":"Do you trust this folder?","what":"/Users/ada/orbit","why":"It can run commands.","choices":[{"id":"trust","name":"Trust and Go On","main":true},{"id":"deny","name":"Don’t Trust","no":true}],"state":"open"}]}
{"after":0,"set":[{"id":"i4","kind":"text","text":"Here."}]}
"#;
    let id = play(&host, script);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-card choice-trust ");
    app.ask("commit Then run the tests");
    until(|| composer(&mut app) == "Then run the tests");
    std::thread::sleep(std::time::Duration::from_millis(1700));
    app.click("talk-dock send");
    until(|| host.ok(&["chat", "read", &id, "--json"]).contains("Then run the tests"));
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert!(answer_of(&host, &id, "trust-1").is_none(), "words are no answer about trust: {:?}", answer_of(&host, &id, "trust-1"));
    assert_eq!(composer(&mut app), "");
}

/// A Return that sends nothing changes nothing: words that stood in the
/// field before the card came stay a message of their own after it, and a
/// second Return never makes them the card's answer. A line to run from
/// before it runs.
#[test]
fn a_return_that_sends_nothing_leaves_words_from_before_a_card_its_own() {
    let host = Client::new();
    let script = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue","shell"],"form":"chat"}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"write notes/u1.txt: quick 1","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":0}]}
{"after":0,"hold":true,"set":[{"id":"q0","kind":"ask","turn":"i2","of":"allow","title":"Begin?","code":"true","choices":[{"id":"allow","name":"Allow","main":true}],"state":"open"}]}
{"after":2000,"hold":true,"set":[{"id":"q3","kind":"ask","turn":"i2","of":"allow","title":"Write notes/u1.txt?","code":"quick 1","choices":[{"id":"allow","name":"Allow","main":true},{"id":"deny","name":"Don’t Allow","no":true}],"state":"open"}]}
{"after":0,"set":[{"id":"q4","kind":"text","turn":"i2","text":"Wrote it."}]}
{"after":0,"end":"done"}
"#;
    let id = play(&host, script);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask q0 ");
    host.ok(&["chat", "answer", &id, "q0", "allow"]);
    until(|| !app.scene().contains("\ntalk-ask q0 "));
    // A line to run with nothing after its ! goes nowhere: it says so.
    press(&mut app, 0x12, SHIFT, ["!", "1", "!"]);
    until(|| composer(&mut app) == "!");
    assert!(!app.scene().contains("talk-ask q3"), "the card came before the words: the test proves nothing");
    see(&mut app, "\ntalk-ask q3 ");
    std::thread::sleep(std::time::Duration::from_millis(1700));
    press(&mut app, 0x24, 0, ["\r"; 3]);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(answer_of(&host, &id, "q3").is_none(), "the first Return answered it");
    assert_eq!(composer(&mut app), "!", "{}", app.scene());
    std::thread::sleep(std::time::Duration::from_millis(1700));
    press(&mut app, 0x24, 0, ["\r"; 3]);
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(answer_of(&host, &id, "q3").is_none(), "words from before the card answered it: {:?}", answer_of(&host, &id, "q3"));
    assert_eq!(composer(&mut app), "!");
    // Whole, the line runs at once: it is not said to wait.
    app.ask("commit ls");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| host.ok(&["chat", "read", &id, "--json"]).contains(r#""title":"You ran","what":"ls""#));
    assert_eq!((composer(&mut app).as_str(), answer_of(&host, &id, "q3")), ("", None));
    assert!(!app.scene().contains("It waits its turn"), "{}", app.scene());
    // What is written once it ran is written under the card.
    app.ask("commit No, by hand");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| answer_of(&host, &id, "q3").is_some_and(|a| a.contains(r#""words":"No, by hand""#)));
}

/// Types `text` key by key, as a person does: a letter's key, then the next.
fn type_keys(app: &mut App, text: &str, gap: std::time::Duration) {
    for letter in text.chars() {
        let letter = letter.to_string();
        press(app, if letter == " " { 0x31 } else { 0x00 }, 0, [letter.as_str(); 3]);
        std::thread::sleep(gap);
    }
}

/// Where words a person wrote stand now: in the row of the question shown,
/// in the chat's field, kept on the disk for the field, or put aside.
fn where_words(host: &Client, app: &mut App, words: &str) -> String {
    let scene = app.scene();
    let mut found = vec![];
    if let Some(own) = scene.lines().find(|l| l.starts_with("talk-own ")) {
        found.push(format!("row: {}", own.splitn(7, ' ').nth(6).unwrap_or_default()));
    }
    if scene.lines().any(|l| l.starts_with("talk-composer ") && l.contains(words)) {
        found.push("field".to_owned());
    }
    // The field's draft, not what a question's card keeps beside it (0.31).
    let kept = std::fs::read_dir(host.0.join("state/drafts")).map(|d| d.filter_map(Result::ok).filter(|e| !e.file_name().to_string_lossy().ends_with(".asks.json")).map(|e| std::fs::read_to_string(e.path()).unwrap_or_default()).collect::<Vec<_>>().concat()).unwrap_or_default();
    if kept.contains(words) {
        found.push("kept for the field".to_owned());
    }
    if put_aside(host).contains(words) {
        found.push("put aside".to_owned());
    }
    let shown: Vec<&str> = scene.lines().filter(|l| ["talk-own ", "talk-composer ", "talk-ask ", "talk-warning ", "talk-said "].iter().any(|p| l.starts_with(p))).collect();
    eprintln!("where {words:?}: {found:?}\n  {}\n  kept: {kept}", shown.join("\n  "));
    if found.is_empty() { "nowhere".to_owned() } else { found.join(", ") }
}

/// A question of Antigravity's, in a chat that follows it in its Terminal:
/// what is written for it in its own row stays there whatever the agent does
/// meanwhile (a step of work, a sub-agent, the question gone for a moment and
/// asked again, its server gone and back, the follower started anew, the
/// Terminal's conversation unknown for a moment), keys typed on as that
/// happens are written there too, and Return answers with all of it.
#[test]
fn words_written_for_a_question_stay_with_it_whatever_the_agent_does_meanwhile() {
    let host = Client::new();
    let (id, say) = typed(&host, "agy", include_str!("../chat/agy.pl"));
    say("agy", "Stand-in Antigravity in a terminal");
    say("begun in a terminal", "You said: begun in a terminal");
    let mut app = open(&host);
    app.ask("focus in");
    show_chat(&mut app, "You said: begun in a terminal");
    app.ask("commit question");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "choose Which colour? question 1 ");
    see(&mut app, "guarded false");
    let gap = std::time::Duration::from_millis(60);
    // The third row is one's own words.
    press(&mut app, 0x14, 0, ["3", "3", "#"]);
    see(&mut app, "\ntalk-own ");
    type_keys(&mut app, "green", gap);
    let mut want = "green".to_owned();
    let mut lost: Vec<String> = vec![];
    let check = |app: &mut App, what: &str, want: &str| {
        let found = where_words(&host, app, want);
        (found != format!("row: written {want}")).then(|| format!("{what}: {found} (wanted {want:?} in the row)"))
    };
    // Typed on as the question goes for a moment and comes back.
    host.ok(&["write", &id, "/blink\r"]);
    type_keys(&mut app, " and blue", std::time::Duration::from_millis(150));
    want.push_str(" and blue");
    std::thread::sleep(std::time::Duration::from_millis(1500));
    lost.extend(check(&mut app, "typed on as the question blinked", &want));
    let sock = host.0.join(format!("r/chat/{id}.sock"));
    for (what, moves) in [
        ("a step of work", &["/tick"][..]),
        ("a sub-agent at work", &["/kid"]),
        ("the question gone for a moment", &["/blink"]),
        ("the server away and back", &["/away", "/back"]),
        ("the follower started anew", &["follower"]),
        ("two conversations' locks for a moment", &["/twolocks", "/onelock"]),
    ] {
        for one in moves {
            if *one == "follower" {
                drop(Followed(sock.clone()));
            } else {
                host.ok(&["write", &id, &format!("{one}\r")]);
            }
            std::thread::sleep(std::time::Duration::from_millis(2500));
        }
        let deadline = patience();
        while !app.scene().contains("choose Which colour? question 1 ") && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        std::thread::sleep(std::time::Duration::from_millis(1600));
        lost.extend(check(&mut app, &format!("after {what}"), &want));
        // Whatever stands, a letter typed now goes to the row.
        if app.scene().contains("\ntalk-own ") && !app.scene().contains(" written ") {
            app.ask("click-on talk-card own");
        }
        type_keys(&mut app, "!", gap);
        want.push('!');
        let now = where_words(&host, &mut app, &want);
        if now != format!("row: written {want}") {
            lost.push(format!("a key after {what}: {now} (wanted {want:?} in the row)"));
            // Go on from what stands in the row, if anything.
            want = app.scene().lines().find(|l| l.starts_with("talk-own ")).and_then(|l| l.splitn(8, ' ').nth(7)).unwrap_or_default().to_owned();
        }
    }
    assert!(lost.is_empty(), "words written for the question were lost:\n{}", lost.join("\n"));
    // Return goes on to the next question, which takes its first choice.
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "choose Which colour? question 2 ");
    press(&mut app, 0x12, 0, ["1", "1", "!"]);
    // Answered while the agent does not ask it, for a moment: nothing goes,
    // the card says so, and all that was chosen and written stays.
    host.ok(&["write", &id, "/blink\r"]);
    until(|| host.ok(&["read", &id]).contains("blinked"));
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "The agent is not asking this right now.");
    assert!(app.scene().contains("question 2 at 0 chosen choice-1 "), "{}", app.scene());
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert!(!host.ok(&["read", &id]).contains("Answers: "), "{}", host.ok(&["read", &id]));
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| host.ok(&["read", &id]).contains(&format!("Answers: {want}; 1")));
}

/// An agent takes its question back while the answer to it is on its way from
/// another computer: nothing was answered then. The card stays, says so, and
/// has all that was chosen and written for each of its parts as it is asked
/// again; it was a new card, with nothing on it. Asked again by the time the
/// answer comes, it is answered.
#[test]
fn an_answer_that_came_too_late_is_whole_on_the_card_that_asks_again() {
    let pair = Pair::new();
    let (id, say) = typed(&pair.there, "agy", include_str!("../chat/agy.pl"));
    say("agy", "Stand-in Antigravity in a terminal");
    say("begun in a terminal", "You said: begun in a terminal");
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    show_chat(&mut app, "You said: begun in a terminal");
    app.ask("commit question");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "choose Which colour? question 1 ");
    see(&mut app, "guarded false");
    press(&mut app, 0x14, 0, ["3", "3", "#"]);
    see(&mut app, "\ntalk-own ");
    type_keys(&mut app, "green and blue", std::time::Duration::from_millis(20));
    see(&mut app, " written green and blue\n");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "choose Which colour? question 2 ");
    press(&mut app, 0x12, 0, ["1", "1", "!"]);
    see(&mut app, "question 2 at 0 chosen choice-1 ");
    let asks = || pair.there.ok(&["chat", "read", &id, "--json"]).lines().any(|l| l.contains(r#""kind":"ask""#) && l.contains(r#""state":"open""#));
    assert!(asks());
    // The answer waits in the Bridge while the agent takes the question back.
    let answer_late = |app: &mut App, asked_again: bool| {
        let held = pause_bridge(&pair);
        press(app, 0x24, 0, ["\r"; 3]);
        pair.there.ok(&["write", &id, "/gone\r"]);
        until(|| !asks());
        if asked_again {
            pair.there.ok(&["write", &id, "/again\r"]);
            until(asks);
        }
        drop(held);
    };
    answer_late(&mut app, false);
    see(&mut app, "The agent is not asking this right now.");
    assert!(app.scene().contains("question 2 at 0 chosen choice-1 "), "{}", app.scene());
    pair.there.ok(&["write", &id, "/again\r"]);
    see(&mut app, "Your answer did not reach the agent, and it asks again.");
    assert!(app.scene().contains("question 2 at 0 chosen choice-1 "), "{}", app.scene());
    assert_eq!(written(&app.scene()).as_deref(), Some(""), "{}", app.scene());
    assert!(!pair.there.ok(&["read", &id]).contains("Answers: "), "{}", pair.there.ok(&["read", &id]));
    answer_late(&mut app, true);
    see(&mut app, "Answers: green and blue; 1");
    until(|| !app.scene().contains("\ntalk-ask "));
    assert_eq!(written(&app.scene()).as_deref(), Some(""), "{}", app.scene());
}

/// A chat's own program takes a question back and, later, asks it again
/// under another id: what was written for it waits in the field meanwhile,
/// as the field says, and is in its row again once it is asked again; then
/// it answers it.
#[test]
fn words_written_for_a_question_taken_back_wait_in_the_field_and_come_back_with_it() {
    let host = Client::new();
    let question = r#""of":"choose","title":"How should a hidden pane behave?","questions":[{"id":"q1","title":"How should a hidden pane behave?","own":true,"choices":[{"id":"keep","name":"Keep its last frame"},{"id":"drop","name":"Drop its frame"}]}]"#;
    let script = format!(
        r#"{{"agent":"claude","name":"Claude Code"}}
{{"after":0,"set":[{{"id":"i1","kind":"user","text":"Go","files":[],"state":"sent"}},{{"id":"i2","kind":"turn","began":0}}]}}
{{"after":0,"set":[{{"id":"i3","kind":"ask","turn":"i2",{question},"state":"open"}}]}}
{{"after":9000,"set":[{{"id":"i3","kind":"ask","turn":"i2",{question},"state":"gone"}}]}}
{{"after":6000,"hold":true,"set":[{{"id":"i5","kind":"ask","turn":"i2",{question},"state":"open"}}]}}
{{"after":0,"set":[{{"id":"i6","kind":"text","turn":"i2","text":"Thanks."}}]}}
"#
    );
    let id = play(&host, &script);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask i3 0 0 0 0 choose");
    see(&mut app, "guarded false");
    press(&mut app, 0x14, 0, ["3", "3", "#"]);
    type_keys(&mut app, "only when idle", std::time::Duration::from_millis(40));
    see(&mut app, " written only when idle\n");
    // Taken back: a moment later the words are in the field, which says so.
    let deadline = patience();
    while app.scene().contains("\ntalk-ask ") {
        assert!(std::time::Instant::now() < deadline, "the question was never taken back: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    until(|| written(&app.scene()).as_deref() == Some("only when idle"));
    see(&mut app, "The question went before it was answered: what you wrote for it is in the field.");
    // Asked again: they are its answer again, and the field is as it was.
    see(&mut app, "\ntalk-ask i5 0 0 0 0 choose");
    see(&mut app, " written only when idle\n");
    assert_eq!(written(&app.scene()).as_deref(), Some(""), "{}", app.scene());
    // A question that has just come takes no Return yet.
    see(&mut app, "guarded false");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| answer_of(&host, &id, "i5").is_some());
    let answer = answer_of(&host, &id, "i5").unwrap();
    assert!(answer.contains("only when idle"), "{answer}");
}

/// Words written in the field of a chat that follows Antigravity in its
/// Terminal, and told to its program: whatever the agent or its program does
/// next, they stand in the field, or are put aside with a sentence that
/// says so; never neither.
#[test]
fn words_written_in_a_followed_chat_outlive_what_the_agent_and_its_program_do() {
    let host = Client::new();
    let (id, say) = typed(&host, "agy", include_str!("../chat/agy.pl"));
    say("agy", "Stand-in Antigravity in a terminal");
    say("begun in a terminal", "You said: begun in a terminal");
    let mut app = open(&host);
    app.ask("focus in");
    show_chat(&mut app, "You said: begun in a terminal");
    see(&mut app, "\ntalk-composer ");
    let words = "half a thought";
    type_keys(&mut app, words, std::time::Duration::from_millis(60));
    // Told to the chat's program, once nothing was typed for a moment.
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let sock = host.0.join(format!("r/chat/{id}.sock"));
    let mut lost = vec![];
    for (what, moves, shown) in [
        ("a step of work", &["/tick"][..], "ticked"),
        ("a turn begun and ended in the Terminal", &["and on"], "You said: and on"),
        ("a question asked and answered in the Terminal", &["question", "2"], "Answers: "),
        ("the server away and back", &["/away", "/back"], "the server is back"),
        ("the follower started anew", &["follower"], ""),
        ("two conversations' locks for a moment", &["/twolocks", "/onelock"], "one lock"),
        ("another conversation in the Terminal", &["/clear", "in the new one"], "You said: in the new one"),
    ] {
        for one in moves {
            if *one == "follower" {
                drop(Followed(sock.clone()));
            } else {
                host.ok(&["write", &id, &format!("{one}\r")]);
            }
            std::thread::sleep(std::time::Duration::from_millis(1500));
        }
        if !shown.is_empty() {
            until(|| host.ok(&["read", &id]).contains(shown));
        }
        // The chat is shown again where its conversation went for a moment.
        let deadline = patience();
        while !app.scene().contains("\ntalk-composer ") && std::time::Instant::now() < deadline {
            app.answer("click-on button show-chat");
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        std::thread::sleep(std::time::Duration::from_millis(2500));
        let found = where_words(&host, &mut app, words);
        let said = app.scene().lines().filter(|l| l.starts_with("talk-warning ")).map(|l| l.splitn(7, ' ').nth(6).unwrap_or_default().to_owned()).collect::<Vec<_>>().join(" ");
        let kept = found.contains("field") && written(&app.scene()).is_some_and(|w| w.contains(words));
        let aside = found.contains("put aside") && said.contains("put aside");
        if !kept && !aside {
            lost.push(format!("after {what}: {found}; the field says {said:?}"));
            // Go on with them in the field again.
            type_keys(&mut app, words, std::time::Duration::from_millis(60));
            std::thread::sleep(std::time::Duration::from_millis(1500));
        }
    }
    assert!(lost.is_empty(), "the words were lost:\n{}", lost.join("\n"));
}

/// A question answered here and asked again, the same words and choices,
/// is asked anew: nothing chosen, and a Return typed for the field as it
/// comes answers nothing. Told again by the program once answered, it goes
/// no second time by itself.
#[test]
fn a_question_answered_and_asked_again_is_asked_anew() {
    let host = Client::new();
    let question = r#""of":"choose","title":"Which database?","questions":[{"id":"q1","title":"Which database?","own":true,"choices":[{"id":"pg","name":"Postgres"},{"id":"lite","name":"SQLite"}]}]"#;
    let script = format!(
        r#"{{"agent":"claude","name":"Claude Code"}}
{{"after":0,"set":[{{"id":"i1","kind":"user","text":"Go","files":[],"state":"sent"}},{{"id":"i2","kind":"turn","began":0}}]}}
{{"after":0,"hold":true,"set":[{{"id":"i3","kind":"ask","turn":"i2",{question},"state":"open"}}]}}
{{"after":1500,"hold":true,"set":[{{"id":"i5","kind":"ask","turn":"i2",{question},"state":"open"}}]}}
{{"after":1500,"hold":true,"set":[{{"id":"i5","kind":"ask","turn":"i2",{question},"state":"open"}}]}}
{{"after":0,"set":[{{"id":"i6","kind":"text","turn":"i2","text":"Thanks."}}]}}
"#
    );
    let id = play(&host, &script);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask i3 0 0 0 0 choose");
    see(&mut app, "guarded false");
    press(&mut app, 0x13, 0, ["2", "2", "\""]);
    until(|| answer_of(&host, &id, "i3").is_some());
    // Words for the field, typed as the same question comes again.
    let deadline = patience();
    while !app.scene().contains("\ntalk-ask i5 ") {
        type_keys(&mut app, "n", std::time::Duration::from_millis(40));
        assert!(std::time::Instant::now() < deadline, "no second card");
    }
    press(&mut app, 0x24, 0, ["\r"; 3]);
    std::thread::sleep(std::time::Duration::from_millis(1000));
    assert!(answer_of(&host, &id, "i5").is_none(), "a Return for the field answered it: {:?}", answer_of(&host, &id, "i5"));
    assert!(app.scene().contains("talk-ask i5 0 0 0 0 choose Which database? question 1 at 0 chosen  "), "{}", app.scene());
    // Chosen by the person, it goes; told again, it waits for them again.
    std::thread::sleep(std::time::Duration::from_millis(1600));
    app.click("talk-card option-1");
    until(|| answer_of(&host, &id, "i5").is_some_and(|a| a.contains("pg")));
    let open = || host.ok(&["chat", "read", &id, "--json"]).lines().any(|l| l.contains(r#""id":"i5""#) && l.contains(r#""state":"open""#));
    until(open);
    std::thread::sleep(std::time::Duration::from_millis(2000));
    assert!(open(), "it went a second time: {}", host.ok(&["chat", "read", &id, "--json"]));
    assert!(app.scene().contains("talk-ask i5 0 0 0 0 choose Which database? question 1 at 0 chosen  "), "{}", app.scene());
}

/// A question that goes and comes back twice while the person writes in
/// the field: its words are in one place only, never twice.
#[test]
fn words_of_a_question_that_comes_and_goes_are_in_one_place_only() {
    let host = Client::new();
    let question = r#""of":"choose","title":"How should a hidden pane behave?","questions":[{"id":"q1","title":"How should a hidden pane behave?","own":true,"choices":[{"id":"keep","name":"Keep its last frame"},{"id":"drop","name":"Drop its frame"}]}]"#;
    let script = format!(
        r#"{{"agent":"claude","name":"Claude Code"}}
{{"after":0,"set":[{{"id":"i1","kind":"user","text":"Go","files":[],"state":"sent"}},{{"id":"i2","kind":"turn","began":0}}]}}
{{"after":0,"set":[{{"id":"i3","kind":"ask","turn":"i2",{question},"state":"open"}}]}}
{{"after":9000,"set":[{{"id":"i3","kind":"ask","turn":"i2",{question},"state":"gone"}}]}}
{{"after":7000,"set":[{{"id":"i5","kind":"ask","turn":"i2",{question},"state":"open"}}]}}
{{"after":3000,"set":[{{"id":"i5","kind":"ask","turn":"i2",{question},"state":"gone"}}]}}
{{"after":6000,"hold":true,"set":[{{"id":"i7","kind":"ask","turn":"i2",{question},"state":"open"}}]}}
"#
    );
    play(&host, &script);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask i3 0 0 0 0 choose");
    see(&mut app, "guarded false");
    press(&mut app, 0x14, 0, ["3", "3", "#"]);
    type_keys(&mut app, "only when idle", std::time::Duration::from_millis(40));
    let deadline = patience();
    while written(&app.scene()).as_deref() != Some("only when idle") || app.scene().contains("\ntalk-ask ") {
        assert!(std::time::Instant::now() < deadline, "the words never came to the field: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    // Written on in the field meanwhile.
    type_keys(&mut app, " and more", std::time::Duration::from_millis(40));
    let deadline = patience();
    while !app.scene().contains("\ntalk-ask i7 ") {
        assert!(std::time::Instant::now() < deadline, "no last card: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let scene = app.scene();
    let field = written(&scene).unwrap_or_default();
    let row = scene.lines().find(|l| l.starts_with("talk-own ")).unwrap_or_default().to_owned();
    assert_eq!(field.matches("only when idle").count() + row.matches("only when idle").count(), 1, "field {field:?}, row {row:?}");
}

/// What a press on the first words of the answer that ends with `end` did:
/// what the window opened, what it shows large, and what the chat says.
fn pressed_first(app: &mut App, id: &str) -> String {
    let before = app.ask("links");
    let scene = app.scene();
    let Some(row) = scene.lines().find(|l| l.starts_with(&format!("talk-text {id} "))).map(str::to_owned) else { return format!("no answer {id}") };
    let [x, y, _, h] = rect_of(&scene, &row);
    app.ask(&format!("click {} {}", x + 30, y + h.min(40) / 2));
    std::thread::sleep(std::time::Duration::from_millis(600));
    let after = app.ask("links");
    // The control channel writes them on one line, each after `\n`.
    let list = |said: &str| said.trim().trim_start_matches("ok").trim().split("\\n").filter(|l| !l.is_empty()).map(str::to_owned).collect::<Vec<_>>();
    let opened = list(&after).into_iter().skip(list(&before).len()).collect::<Vec<_>>().join(" | ");
    let scene = app.scene();
    let look = scene.lines().find(|l| l.starts_with("talk-look ")).map(|l| l.splitn(7, ' ').nth(6).unwrap_or_default().to_owned());
    let said = scene.lines().filter(|l| l.starts_with("talk-warning ")).map(|l| l.splitn(7, ' ').nth(6).unwrap_or_default().to_owned()).collect::<Vec<_>>().join(" ");
    if look.is_some() {
        press(app, 0x35, 0, ["\u{1b}"; 3]);
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    format!("opened {opened:?}, large {look:?}, says {said:?}")
}

/// The menu of a right press on the first words of a row, once it shows.
#[track_caller]
fn menu_on_first_words(app: &mut App, row: &str) -> Vec<String> {
    see(app, &format!("\n{row} "));
    let [x, y, ..] = rect_of(&app.scene(), &format!("{row} "));
    app.ask(&format!("mouse down 1 {} {}", x + 24, y + 20));
    app.ask(&format!("mouse up 1 {} {}", x + 24, y + 20));
    let mut menu = Vec::new();
    until(|| {
        menu = app.menu();
        !menu.is_empty()
    });
    menu
}

/// A right press on a link or a file in what an agent said offers to open
/// it and to copy where it is, before what its message offers: also once the
/// chat's program said which files are there.
#[test]
fn a_right_press_on_a_link_or_a_file_of_an_answer_offers_to_open_and_to_copy_it() {
    let host = Client::new();
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(folder.join("src")).unwrap();
    std::fs::write(folder.join("src/render.rs"), "// A line.\n".repeat(60)).unwrap();
    let said = |id: &str, text: &str| format!(r#",{{"id":"{id}","kind":"text","text":"{text}"}}]}}"#);
    let more = format!("{}\n", said("i6", "[The notes](https://example.com/notes) say why."));
    let script = DONE.replacen(r#""name":"Claude Code"}"#, &format!(r#""name":"Claude Code","folder":"{}"}}"#, folder.display()), 1).replacen("]}\n", &more, 1);
    let script = script.replacen("]}\n", &format!("{}\n", said("i7", "`src/render.rs:42` is where.")), 1);
    let script = script.replacen("]}\n", &format!("{}\n", said("i8", "Nothing else is left.")), 1);
    play(&host, &script);
    let mut app = open(&host);
    let plain = menu_on_first_words(&mut app, "talk-text i8");
    assert!(plain.iter().any(|item| item == "Copy") && !plain.iter().any(|item| item.contains("Link") || item.contains("Path")), "{plain:?}");
    let with = |first: &[&str]| first.iter().copied().map(str::to_owned).chain(plain.iter().cloned()).collect::<Vec<_>>();
    assert_eq!(menu_on_first_words(&mut app, "talk-text i6"), with(&["Open in Default Browser", "Copy Link"]));
    app.choose("Copy Link");
    until(|| app.ask("pasteboard").trim() == "ok https://example.com/notes");
    assert_eq!(app.ask("links").trim(), "ok", "copied, not opened");
    menu_on_first_words(&mut app, "talk-text i6");
    app.choose("Open in Default Browser");
    until(|| app.ask("links").trim() == "ok https://example.com/notes");
    // Its name is a link from the moment it is drawn, and stays one as the
    // program answers.
    let file = ["Open File", "Open in Files", if cfg!(target_os = "macos") { "Show in Finder" } else { "Show in File Manager" }, "Copy Path", "Copy Relative Path"];
    assert_eq!(menu_on_first_words(&mut app, "talk-text i7"), with(&file));
    app.choose("Copy Relative Path");
    until(|| app.ask("pasteboard").trim() == "ok src/render.rs");
    menu_on_first_words(&mut app, "talk-text i7");
    app.choose("Copy Path");
    until(|| app.ask("pasteboard").trim() == format!("ok {}/src/render.rs", folder.display()));
    see(&mut app, "\ntalk-file i7 ");
    assert_eq!(menu_on_first_words(&mut app, "talk-text i7"), with(&file));
}

/// What the agent of another computer names is of that computer: a server
/// there is reached through it, never one of this computer's with the same
/// port, and a file outside the chat's folder says why it does not open. The
/// program that listens there is none of the servers Moonship knows, and
/// nobody is told that nothing does.
#[test]
fn a_link_of_another_computers_chat_leads_to_that_computer() {
    let pair = Pair::new();
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    let said = r#",{"id":"i6","kind":"text","text":"[The server](http://localhost:PORT/) is up."},{"id":"i7","kind":"text","text":"[The plan](/w/plans/plan.md) is kept."}]}"#.replacen("PORT", &port.to_string(), 1);
    play(&pair.there, &DONE.replacen(r#""name":"Claude Code"}"#, r#""name":"Claude Code","folder":"/w/orbit"}"#, 1).replacen("]}\n", &format!("{said}\n"), 1));
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    let first_words = |app: &mut App, row: &str| {
        see(app, &format!("\n{row} "));
        let [x, y, ..] = rect_of(&app.scene(), &format!("{row} "));
        app.ask(&format!("click {} {}", x + 24, y + 20));
    };
    // What it says of the folder comes a moment later, and the words move up.
    see(&mut app, "\ntalk-note no-folder ");
    first_words(&mut app, "talk-text i6");
    see(&mut app, &format!("Nothing that Moonship knows of listens on port {port} on studio."));
    assert_eq!(app.ask("links").trim(), "ok", "a server of this computer was opened");
    first_words(&mut app, "talk-text i7");
    see(&mut app, "plan.md is outside this chat's folder on studio: it cannot be opened from here.");
    let menu = menu_on_first_words(&mut app, "talk-text i7");
    assert!(menu[0] == "Copy Path" && !menu.iter().any(|item| item == "Open File"), "{menu:?}");
    app.choose("Copy Path");
    until(|| app.ask("pasteboard").trim() == "ok /w/plans/plan.md");
}

/// A picture Antigravity made, as the real one tells it: a sub-agent makes
/// it in its own folder, its step's result carries it as `media` with
/// `mime_type` and a `file://` address, and the answer names it as a quoted
/// path, as a link, in backticks and with `~`. It is shown under the step
/// and under the answer, once each; a press on a link or a path to it shows
/// it large; a file that is no picture opens as a file, one that is gone
/// says so, and nothing fails without words.
#[test]
fn a_picture_an_agent_made_is_shown_and_its_links_open_it() {
    let host = Client::new();
    let (id, say) = typed(&host, "agy", include_str!("../chat/agy.pl"));
    say("agy", "Stand-in Antigravity in a terminal");
    say("begun in a terminal", "You said: begun in a terminal");
    let art = host.0.join("art.jpg");
    std::fs::write(&art, include_bytes!("photo.jpg")).unwrap();
    let mut app = open(&host);
    app.ask("focus in");
    show_chat(&mut app, "You said: begun in a terminal");
    app.ask(&format!("commit draw {}", art.display()));
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "Dashboard red reset row");
    std::thread::sleep(std::time::Duration::from_millis(2500));
    // The steps of the turn, open.
    let fold = app.scene().lines().find(|l| l.starts_with("talk-fold ")).and_then(|l| l.split(' ').nth(1)).map(str::to_owned);
    if let Some(fold) = fold {
        app.click(&format!("talk-fold {fold}"));
        std::thread::sleep(std::time::Duration::from_millis(800));
        let agent = app.scene().lines().find(|l| l.starts_with("talk-step ") && l.contains("sub-agent")).and_then(|l| l.split(' ').nth(1)).map(str::to_owned);
        if let Some(agent) = agent {
            app.click(&format!("talk-step {agent}"));
            std::thread::sleep(std::time::Duration::from_millis(800));
        }
    }
    let scene = app.scene();
    eprintln!("{}", scene.lines().filter(|l| l.starts_with("talk-")).collect::<Vec<_>>().join("\n"));
    let answer = scene.lines().find(|l| l.starts_with("talk-text ") && l.contains("Dashboard red reset row")).and_then(|l| l.split(' ').nth(1)).unwrap_or_default().to_owned();
    let mut wrong = vec![];
    let shown: Vec<&str> = scene.lines().filter(|l| l.starts_with("talk-picture")).collect();
    let under_answer = shown.iter().filter(|l| l.split(' ').nth(1).is_some_and(|w| w.starts_with(&format!("{answer}/")) || w == answer)).count();
    if under_answer != 1 {
        wrong.push(format!("under the answer {answer}: {under_answer} pictures, not 1: {shown:?}"));
    }
    if !shown.iter().any(|l| !l.contains(&answer) && l.contains("dashboard_alerts_preview")) && shown.len() < 2 {
        wrong.push(format!("under the step that made it: none: {shown:?}"));
    }
    // Each way it is named, on its own line, pressed where it begins.
    let brain = std::fs::read_dir(host.0.join(".gemini/antigravity-cli/brain")).ok().and_then(|mut d| d.next()).and_then(|e| e.ok()).map(|e| e.path());
    let folder = brain.unwrap_or_default();
    let picture = folder.join("dashboard_alerts_preview_1797713054003.jpg");
    let p = picture.display().to_string();
    let home = host.0.display().to_string();
    let tilde = p.replacen(&home, "~", 1);
    let notes = host.0.join(".gemini/antigravity-cli/notes/notes.md").display().to_string();
    let gone = folder.join("gone.jpg").display().to_string();
    let fake = folder.join("fake.jpg").display().to_string();
    for (what, words, wanted) in [
        ("a link to the picture", format!("say [{}](file://{p}) one.", "dashboard_alerts_preview_1797713054003.jpg"), "large"),
        ("the picture's path", format!("say {p} two."), "large"),
        ("the path in backticks", format!("say `{p}` three."), "large"),
        ("the path with ~", format!("say {tilde} four."), "large"),
        ("a link to a file outside the workspace", format!("say [notes.md](file://{notes}) five."), "text"),
        ("a link to a file that is gone", format!("say [gone.jpg](file://{gone}) six."), "gone"),
        ("a link to a .jpg that is no picture", format!("say [fake.jpg](file://{fake}) seven."), "text"),
    ] {
        // The answer is the newest: its words are cut in the scene where a
        // long path makes them long, so it is known by its id alone.
        let answers = |app: &mut App| app.scene().lines().filter(|l| l.starts_with("talk-text ")).filter_map(|l| l.split(' ').nth(1)).map(str::to_owned).collect::<Vec<_>>();
        let had = answers(&mut app);
        app.ask(&format!("commit {words}"));
        press(&mut app, 0x24, 0, ["\r"; 3]);
        let mut new = None;
        until(|| {
            new = answers(&mut app).into_iter().find(|id| !had.contains(id));
            new.is_some()
        });
        std::thread::sleep(std::time::Duration::from_millis(800));
        let did = pressed_first(&mut app, &new.unwrap_or_default());
        let fine = match wanted {
            "large" => did.contains("large Some(") && did.contains("dashboard_alerts_preview"),
            "text" => did.contains("opened \"text /") || did.contains("opened \"editor "),
            _ => did.contains("is no longer there"),
        };
        if !fine {
            wrong.push(format!("{what}: {did}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let _ = id;
}

/// A chat's tab moves into a split as a Terminal's does: the chat, not
/// another tab, with what was written in its field still there.
#[test]
fn a_chats_tab_moves_beside_the_terminal_in_front_with_its_words_unsent() {
    let host = Client::new();
    let chat = play(&host, DONE);
    let mut app = open(&host);
    see(&mut app, "\ntalk-said i1 ");
    app.ask("commit Not sent yet");
    until(|| app.scene().lines().any(|line| line.starts_with(&format!("talk-composer {chat} ")) && line.ends_with(" Not sent yet")));
    let shell = terminal_in(&host, "Orbit", "Shell");
    until(|| app.scene().contains(&format!("\ntab {shell} ")));
    host.ok(&["focus", &shell]);
    until(|| app.scene().contains(&format!("\npane {shell} ")));
    let menu = app.menu_of(&format!("tab {chat}"));
    assert!(menu.iter().any(|item| item == "Move to Right Split") && menu.iter().any(|item| item == "Move to Bottom Split"), "{menu:?}");
    app.choose("Move to Right Split");
    until(|| host.ok(&["layout"]).contains(&format!("split row({shell}:1,{chat}:1)")));
    until(|| app.scene().lines().any(|line| line.starts_with(&format!("talk-composer {chat} ")) && line.ends_with(" Not sent yet")));
}

/// Words written in a question's own row, key by key, while the window is
/// closed and opened again on the same Core: they stand in the row of the
/// same question, never nowhere.
#[test]
fn words_in_a_question_s_own_row_stand_there_when_the_window_opens_again() {
    let host = Client::new();
    let script = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Go","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":0}]}
{"after":0,"hold":true,"set":[{"id":"i3","kind":"ask","turn":"i2","of":"choose","title":"Which shade?","questions":[{"id":"q1","title":"Which shade?","own":true,"choices":[{"id":"red","name":"Red"},{"id":"blue","name":"Blue"}]}],"state":"open"}]}
{"after":0,"set":[{"id":"i4","kind":"text","turn":"i2","text":"Thanks."}]}
"#;
    play(&host, script);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask i3 0 0 0 0 choose");
    see(&mut app, "guarded false");
    press(&mut app, 0x14, 0, ["3", "3", "#"]);
    type_keys(&mut app, "kept across a restart", std::time::Duration::from_millis(40));
    see(&mut app, " written kept across a restart\n");
    std::thread::sleep(std::time::Duration::from_millis(1200));
    // Quit as a person quits.
    {
        use std::io::Write;
        writeln!(app.child.stdin.as_mut().unwrap(), "quit").unwrap();
        let deadline = patience();
        while app.child.try_wait().unwrap().is_none() {
            assert!(std::time::Instant::now() < deadline, "the App never quit");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
    drop(app);
    let mut app = open(&host);
    see(&mut app, "\ntalk-ask i3 ");
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let scene = app.scene();
    let row = scene.lines().find(|l| l.starts_with("talk-own ")).unwrap_or_default().to_owned();
    let field = written(&scene).unwrap_or_default();
    let kept = std::fs::read_dir(host.0.join("state/drafts")).map(|d| d.filter_map(Result::ok).map(|e| format!("{}: {}", e.file_name().to_string_lossy(), std::fs::read_to_string(e.path()).unwrap_or_default())).collect::<Vec<_>>().join("; ")).unwrap_or_default();
    assert!(row.ends_with(" kept across a restart"), "the row: {row:?}; the field: {field:?}; kept: {kept}");
    assert!(!field.contains("kept across a restart"), "in the row and the field at once: {field:?}");
}

/// Words written in a question's own row, and the window closed; the
/// question is gone when it opens again: the words are in the field, which
/// says so, once.
#[test]
fn words_in_the_own_row_of_a_question_gone_while_the_window_was_closed_are_in_the_field() {
    let host = Client::new();
    let script = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Go","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":0}]}
{"after":0,"set":[{"id":"i3","kind":"ask","turn":"i2","of":"choose","title":"Which shade?","questions":[{"id":"q1","title":"Which shade?","own":true,"choices":[{"id":"red","name":"Red"},{"id":"blue","name":"Blue"}]}],"state":"open"}]}
{"after":9000,"set":[{"id":"i3","kind":"ask","turn":"i2","of":"choose","title":"Which shade?","questions":[{"id":"q1","title":"Which shade?","own":true,"choices":[{"id":"red","name":"Red"},{"id":"blue","name":"Blue"}]}],"state":"gone"}]}
{"after":0,"set":[{"id":"i4","kind":"text","turn":"i2","text":"Never mind."}]}
"#;
    let id = play(&host, script);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask i3 0 0 0 0 choose");
    see(&mut app, "guarded false");
    press(&mut app, 0x14, 0, ["3", "3", "#"]);
    type_keys(&mut app, "kept across a restart", std::time::Duration::from_millis(40));
    see(&mut app, " written kept across a restart\n");
    std::thread::sleep(std::time::Duration::from_millis(1200));
    {
        use std::io::Write;
        writeln!(app.child.stdin.as_mut().unwrap(), "quit").unwrap();
        let deadline = patience();
        while app.child.try_wait().unwrap().is_none() {
            assert!(std::time::Instant::now() < deadline, "the App never quit");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
    drop(app);
    let deadline = patience();
    while !host.ok(&["chat", "read", &id]).contains("Never mind.") {
        assert!(std::time::Instant::now() < deadline, "the question never went");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let mut app = open(&host);
    see(&mut app, "Never mind.");
    let deadline = patience();
    while written(&app.scene()).as_deref() != Some("kept across a restart") {
        assert!(std::time::Instant::now() < deadline, "not in the field: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    see(&mut app, "The question went before it was answered: what you wrote for it is in the field.");
    assert!(!app.scene().contains("\ntalk-ask "), "{}", app.scene());
}

/// Words a person typed key by key stand in the field when a question's
/// card comes: a Return never chooses for them while those words stand
/// unsent, neither inside the first moment the card is there nor after.
#[test]
fn a_return_never_chooses_on_a_question_while_words_of_the_field_stand_unsent() {
    let host = Client::new();
    let script = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Go","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":0}]}
{"after":7000,"hold":true,"set":[{"id":"i3","kind":"ask","turn":"i2","of":"choose","title":"F2 colour?","questions":[{"id":"q1","title":"F2 colour?","own":true,"choices":[{"id":"red","name":"Red"},{"id":"blue","name":"Blue"}]},{"id":"q2","title":"F2 shade?","own":true,"choices":[{"id":"dark","name":"Dark"},{"id":"light","name":"Light"}]}],"state":"open"}]}
{"after":0,"set":[{"id":"i4","kind":"text","turn":"i2","text":"Thanks."}]}
"#;
    let id = play(&host, script);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    let key = |app: &mut App, c: &str| press(app, 0x00, 0, [c, c, c]);
    for c in ["a", "b", "c"] {
        key(&mut app, c);
    }
    let deadline = patience();
    while !app.scene().contains("\ntalk-ask i3 ") {
        assert!(std::time::Instant::now() < deadline, "no card");
        key(&mut app, "x");
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    let mut said = vec![];
    // Inside the first moment.
    press(&mut app, 0x24, 0, ["\r"; 3]);
    std::thread::sleep(std::time::Duration::from_millis(500));
    said.push(format!("a Return at once: answered {:?}, the card {:?}", answer_of(&host, &id, "i3").is_some(), app.scene().lines().find(|l| l.starts_with("talk-ask ")).unwrap_or_default().split(" choose ").nth(1).unwrap_or_default().to_owned()));
    std::thread::sleep(std::time::Duration::from_millis(3000));
    press(&mut app, 0x24, 0, ["\r"; 3]);
    std::thread::sleep(std::time::Duration::from_millis(800));
    let field = written(&app.scene()).unwrap_or_default();
    let sent = host.ok(&["chat", "read", &id, "--json"]).lines().any(|l| l.contains(r#""kind":"user""#) && l.contains("abcx"));
    said.push(format!("a Return 3 s later: answered {:?}, the card {:?}, the field {field:?}, sent as a message {sent}", answer_of(&host, &id, "i3").is_some(), app.scene().lines().find(|l| l.starts_with("talk-ask ")).unwrap_or_default().split(" choose ").nth(1).unwrap_or_default().to_owned()));
    let answered = answer_of(&host, &id, "i3");
    let moved = app.scene().lines().find(|l| l.starts_with("talk-ask ")).is_some_and(|l| !l.contains(" question 1 at 0 chosen  "));
    assert!(answered.is_none() && !moved, "{}", said.join("\n"));
    // The words went as a message that waits its turn, and the card says so.
    let read = host.ok(&["chat", "read", &id, "--json"]);
    let line = read.lines().find(|l| l.contains(r#""kind":"user""#) && l.contains("abcx")).unwrap_or_else(|| panic!("not sent: {}", said.join("\n")));
    assert!(line.contains(r#""state":"waiting""#), "{line}");
    assert!(app.scene().contains("Your message waits its turn: it goes once this question is answered."), "{}", app.scene());
    assert_eq!(written(&app.scene()).as_deref(), Some(""));
    // Words of the card's own row stay there; the next Return answers with
    // them alone, and goes to the next question.
    press(&mut app, 0x14, 0, ["3", "3", "#"]);
    type_keys(&mut app, "teal", std::time::Duration::from_millis(40));
    see(&mut app, " written teal\n");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "choose F2 colour? question 2 ");
    press(&mut app, 0x12, 0, ["1", "1", "!"]);
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| answer_of(&host, &id, "i3").is_some());
    let answer = answer_of(&host, &id, "i3").unwrap();
    assert!(answer.contains(r#""q1":["teal"]"#) && answer.contains(r#""q2":["dark"]"#) && !answer.contains("abcx"), "{answer}");
}

/// The version the chat at `sock` tells, and its first part, as a client
/// of its own reads it.
fn told_version(sock: &std::path::Path) -> Option<String> {
    use std::io::{BufRead, Write};
    let mut stream = std::os::unix::net::UnixStream::connect(sock).ok()?;
    stream.set_read_timeout(Some(std::time::Duration::from_secs(5))).ok()?;
    stream.write_all(b"{\"hello\":1,\"app\":\"t\",\"last\":0}\n").ok()?;
    let mut head = String::new();
    std::io::BufReader::new(stream).read_line(&mut head).ok()?;
    let at = head.find(r#""version":""#)? + 11;
    head.get(at..).and_then(|rest| rest.split('"').next()).map(str::to_owned)
}

/// A follower an older Moonship started that holds a card open as a window
/// of this one connects keeps it, and the card stays in the window: it is
/// asked to give way only while it holds nothing (0.31.1). It is once that
/// has been so for a moment, not only after the chat has been out of sight:
/// what an update mends would not reach a chat that stays in front.
#[test]
fn a_followed_chat_of_before_with_a_card_open_keeps_it_as_a_window_of_this_version_connects() {
    let host = Client::new();
    let (id, say) = typed(&host, "agy", include_str!("../chat/agy.pl"));
    say("agy", "Stand-in Antigravity in a terminal");
    say("begun in a terminal", "You said: begun in a terminal");
    let sock = host.0.join(format!("r/chat/{id}.sock"));
    let mut old = host.command(&["chat", "follow", &id]).env("MOONSHIP_CHAT_VERSION", "0.0.1").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap();
    until(|| told_version(&sock).as_deref() == Some("0.0.1"));
    host.ok(&["write", &id, "question\r"]);
    let mut app = open(&host);
    app.ask("focus in");
    show_chat(&mut app, "You said: begun in a terminal");
    see(&mut app, "\ntalk-ask ");
    std::thread::sleep(std::time::Duration::from_secs(6));
    assert!(old.try_wait().unwrap().is_none(), "the follower went with a card open");
    assert!(app.scene().contains("\ntalk-ask "), "the card went");
    // Answered in the Terminal, the window goes on with it.
    host.ok(&["write", &id, "2\r"]);
    until(|| host.ok(&["read", &id]).contains("Answers: "));
    say("after the answer", "You said: after the answer");
    see(&mut app, "after the answer");
    app.ask("commit half a thought");
    // It holds nothing any more: the window has this version's in its place
    // without having been left, and goes on with the whole conversation and
    // with the words in its field.
    until(|| old.try_wait().unwrap().is_some());
    until(|| told_version(&sock).as_deref() == Some(version!()));
    say("told to the newer one", "You said: told to the newer one");
    see(&mut app, "You said: told to the newer one");
    see(&mut app, "You said: begun in a terminal");
    assert_eq!(written(&app.scene()).as_deref(), Some("half a thought"));
}

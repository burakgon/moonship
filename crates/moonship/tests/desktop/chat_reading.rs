//! How a chat is read: what a press opens stays under the pointer.
use super::talking::{open, play};
use super::*;

/// A conversation of twelve short turns, and one of thirty steps at its end.
fn long() -> String {
    let mut set = vec![];
    for k in 0..12 {
        set.push(format!(r#"{{"id":"u{k}","kind":"user","text":"Question {k}","files":[],"state":"sent"}}"#));
        set.push(format!(r#"{{"id":"t{k}","kind":"turn","began":-60000,"ms":4000,"end":"done"}}"#));
        set.push(format!(r#"{{"id":"x{k}","kind":"text","turn":"t{k}","text":"Answer {k}."}}"#));
    }
    set.push(r#"{"id":"u99","kind":"user","text":"Look at them all","files":[],"state":"sent"},{"id":"t99","kind":"turn","began":-60000,"ms":50000,"end":"done"}"#.into());
    for k in 0..30 {
        set.push(format!(r#"{{"id":"s{k}","kind":"step","turn":"t99","verb":"read","title":"Read","what":"src/part{k}.rs","state":"done"}}"#));
    }
    set.push(r#"{"id":"x99","kind":"text","turn":"t99","text":"All of them are right."}"#.into());
    format!("{{\"agent\":\"claude\",\"name\":\"Claude Code\"}}\n{{\"after\":0,\"set\":[{}]}}\n", set.join(","))
}

#[test]
fn what_a_press_opens_at_the_end_of_a_chat_stays_under_the_pointer() {
    let host = Client::new();
    play(&host, &long());
    let mut app = open(&host);
    see(&mut app, "\ntalk-fold t99 ");
    let at = rect_of(&app.scene(), "talk-fold t99 ")[1];
    app.click("talk-fold t99");
    see(&mut app, "\ntalk-fold-open t99 ");
    let scene = app.scene();
    assert!((rect_of(&scene, "talk-fold-open t99 ")[1] - at).abs() <= 2, "from {at}: {scene}");
    assert!(scene.contains("follow false") && scene.contains("\ntalk-jump "), "{scene}");
    assert!(!scene.contains("Jump to Latest"), "nothing new was said: {scene}");
    // Folded again it is where it was, and the end is followed.
    app.click("talk-fold-open t99");
    see(&mut app, "\ntalk-fold t99 ");
    let scene = app.scene();
    assert!((rect_of(&scene, "talk-fold t99 ")[1] - at).abs() <= 2 && scene.contains("follow true"), "from {at}: {scene}");
}

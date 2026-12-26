//! How a chat is read: what a press opens stays under the pointer, and a line
//! stands over what was said while nobody looked.
use super::talking::{approval, open, play, press};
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
    // Its steps come a moment after it.
    see(&mut app, "\ntalk-step s0 ");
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

#[test]
fn what_was_said_while_another_program_was_in_front_stands_under_a_line() {
    let host = Client::new();
    let id = play(&host, &approval(0));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask i3 ");
    app.ask("focus out");
    host.ok(&["chat", "answer", &id, "i3", "allow"]);
    see(&mut app, " Ran it.");
    assert!(!app.scene().contains("\ntalk-new "));
    app.ask("focus in");
    see(&mut app, "\ntalk-new new ");
    let scene = app.scene();
    let [said, line, text] = ["talk-said i1 ", "talk-new new ", "talk-text i4 "].map(|row| rect_of(&scene, row)[1]);
    assert!(said < line && line < text, "{scene}");
    // It stays as they look away and back, and goes as they write.
    app.ask("focus out");
    app.ask("focus in");
    assert!(app.scene().contains("\ntalk-new new "));
    app.ask("commit Thanks");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| !app.scene().contains("\ntalk-new "));
}

#[test]
fn the_end_of_a_chat_says_what_the_agent_does_now_and_for_how_long() {
    let host = Client::new();
    let script = [
        r#"{"agent":"claude","name":"Claude Code"}"#,
        r#"{"after":0,"set":[{"id":"u1","kind":"user","text":"Test it","files":[],"state":"sent"},{"id":"t1","kind":"turn","began":-1000}]}"#,
        r#"{"after":4000,"set":[{"id":"s1","kind":"step","turn":"t1","verb":"run","title":"Running","what":"make test","about":"Run the tests","state":"doing"}]}"#,
        r#"{"after":3000,"set":[{"id":"s1","kind":"step","turn":"t1","verb":"run","title":"Ran","what":"make test","about":"Run the tests","state":"done"}]}"#,
        r#"{"after":0,"set":[{"id":"a1","kind":"step","turn":"t1","verb":"agent","title":"Asking a sub-agent","what":"Look around","state":"doing","background":true}]}"#,
        r#"{"after":2500,"end":"done"}"#,
    ];
    play(&host, &script.join("\n"));
    let mut app = open(&host);
    app.ask("animate on");
    see(&mut app, "Waiting for Claude 2 s");
    // The step's own row is the line, and what was worked stands over it.
    see(&mut app, "Run the tests 1 s");
    let scene = app.scene();
    assert!(scene.contains("Working for ") && !scene.contains("\ntalk-now "), "{scene}");
    see(&mut app, "\ntalk-now now ");
    assert!(app.scene().contains("Thinking"));
    // At rest the chip over the field says for whom it waits.
    see(&mut app, "Waiting for 1 agent ");
    let scene = app.scene();
    assert!(scene.contains("Worked for ") && scene.contains("\ntalk-line-work ") && !scene.contains("\ntalk-now "), "{scene}");
}

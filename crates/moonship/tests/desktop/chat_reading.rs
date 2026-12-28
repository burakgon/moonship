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
fn a_ring_stands_for_a_moment_around_the_message_a_jump_led_to() {
    let host = Client::new();
    play(&host, &long());
    let mut app = open(&host);
    see(&mut app, "\ntalk-mark u3/3 ");
    app.click("talk-mark u3/3");
    see(&mut app, "\ntalk-landed u3 ");
    until(|| !app.scene().contains("\ntalk-landed "));
    assert!(app.scene().contains("\ntalk-said u3 "), "{}", app.scene());
}

/// A chat holds its last part, and the rail and the find know all of it: what
/// is far back is gone to with one press.
#[test]
fn a_message_and_a_word_from_far_before_the_part_that_is_held_are_gone_to() {
    let host = Client::new();
    let mut set = vec![];
    for k in 0..400 {
        set.push(format!(r#"{{"id":"u{k}","kind":"user","text":"Question {k}","files":[],"state":"sent"}}"#));
        set.push(format!(r#"{{"id":"t{k}","kind":"turn","began":-60000,"ms":4000,"end":"done"}}"#));
        set.push(format!(r#"{{"id":"s{k}","kind":"step","turn":"t{k}","verb":"run","title":"Ran","about":"Look at it","what":"cat src/part{k}.rs","state":"done"}}"#));
        set.push(format!(r#"{{"id":"x{k}","kind":"text","turn":"t{k}","text":"Answer {k}."}}"#));
    }
    play(&host, &format!("{{\"agent\":\"claude\",\"name\":\"Claude Code\"}}\n{{\"after\":0,\"set\":[{}]}}\n", set.join(",")));
    let mut app = open(&host);
    see(&mut app, " 400 messages 12 marks ");
    assert!(app.scene().contains("\ntalk-mark u0/0 "), "{}", app.scene());
    app.click("talk-mark u0/0");
    see(&mut app, "\ntalk-landed u0 ");
    assert!(app.scene().contains("\ntalk-said u0 "), "{}", app.scene());
    // A step of a turn that is folded, far from both ends; its line does not
    // say the words: it opens, and what it ran has them.
    app.ask("command 8");
    app.ask("commit part200.rs");
    see(&mut app, "\ntalk-step s200 ");
    see(&mut app, "\ntalk-box s200 ");
    see(&mut app, " drawn 1");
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

/// The window on a chat whose first turn has `items`, once it says `words`
/// and for how long; and all it shows then.
fn timed(items: &str, words: &str) -> String {
    let host = Client::new();
    let set = r#"{"id":"u1","kind":"user","text":"Test it","files":[],"state":"sent"},{"id":"t1","kind":"turn","began":-1000"#;
    play(&host, &format!("{{\"agent\":\"claude\",\"name\":\"Claude Code\"}}\n{{\"after\":0,\"set\":[{set}{items}]}}\n"));
    let mut app = open(&host);
    app.ask("animate on");
    let mut scene = String::new();
    until(|| {
        scene = app.scene();
        scene.split(words).skip(1).any(|after| after.starts_with(|c: char| c.is_ascii_digit()))
    });
    scene
}

#[test]
fn the_end_of_a_chat_says_what_the_agent_does_now_and_for_how_long() {
    let scene = timed("}", "Waiting for Claude ");
    assert!(scene.contains("\ntalk-now now "), "{scene}");
    // The step's own row is the line, and what was worked stands over it.
    let step = r#"{"id":"s1","kind":"step","turn":"t1","verb":"run","title":"Running","what":"make test","about":"Run the tests","state":"doing"}"#;
    let scene = timed(&format!("}},{step}"), "Run the tests ");
    assert!(scene.contains("Working for ") && !scene.contains("\ntalk-now "), "{scene}");
    let agent = r#"{"id":"a1","kind":"step","turn":"t1","verb":"agent","title":"Asking a sub-agent","what":"Look around","state":"doing","background":true}"#;
    let scene = timed(&format!("}},{},{agent}", step.replace("doing", "done")), "Thinking ");
    assert!(scene.contains("\ntalk-now now "), "{scene}");
    // At rest the chip over the field says for whom it waits, and the turn's
    // line goes on: it is not over for its person.
    let scene = timed(&format!(",\"end\":\"done\",\"ms\":3000}},{agent}"), "Waiting for 1 agent ");
    assert!(scene.contains("Working for ") && scene.contains("\ntalk-line-work ") && !scene.contains("\ntalk-now "), "{scene}");
}

/// However long before what the window holds a sub-agent began, the line over
/// the field counts it from the start, and a press on it in the list goes to
/// its step.
#[test]
fn sub_agents_that_began_long_ago_are_counted_as_the_chat_opens_and_can_be_gone_to() {
    let host = Client::new();
    let mut set = vec![r#"{"id":"u0","kind":"user","text":"Look at all of it","files":[],"state":"sent"},{"id":"t0","kind":"turn","began":-900000,"end":"done","ms":3000}"#.to_owned()];
    set.extend((1..=2).map(|k| format!(r#"{{"id":"a{k}","kind":"step","turn":"t0","verb":"agent","title":"Asking a sub-agent","what":"Look at part {k}","state":"doing","background":true}}"#)));
    let turn = |n: u32| format!(r#"{{"id":"u{n}","kind":"user","text":"Ask {n}","files":[],"state":"sent"}},{{"id":"t{n}","kind":"turn","began":-9000,"end":"done","ms":2000}},{{"id":"w{n}","kind":"text","turn":"t{n}","text":"Answer {n}."}}"#);
    set.extend((1..=150).map(turn));
    let id = play(&host, &format!("{{\"agent\":\"claude\",\"name\":\"Claude Code\"}}\n{{\"after\":0,\"set\":[{}]}}\n", set.join(",")));
    let mut app = open(&host);
    see(&mut app, "Waiting for 2 agents");
    see(&mut app, "Answer 150.");
    assert!(app.scene().contains(" more true ") && !app.scene().contains("Look at part 1"), "{}", app.scene());
    app.click(&format!("talk-line-work {id}"));
    see(&mut app, "\ntalk-work a1 ");
    app.click("talk-work a1");
    see(&mut app, "\ntalk-step a1 ");
    assert!(app.scene().contains("Look at all of it"), "{}", app.scene());
}

/// What goes on by itself is said once: by its rows in the conversation, and
/// over the field while one of them is out of sight. Nothing moves as that
/// comes and goes.
#[test]
fn the_line_over_the_field_says_what_goes_on_while_its_rows_are_out_of_sight() {
    let host = Client::new();
    let step = |id: &str, more: &str| format!(r#"{{"id":"{id}","kind":"step","turn":"t1","state":"doing","background":true,"stop":true,{more}}}"#);
    let mut set = vec![r#"{"id":"u1","kind":"user","text":"Look at all of it","files":[],"state":"sent"},{"id":"t1","kind":"turn","began":-5000}"#.to_owned()];
    set.push(format!(r#"{{"id":"x1","kind":"text","turn":"t1","text":"{}"}}"#, (1..=60).map(|k| format!("Point {k} of what I found.")).collect::<Vec<_>>().join("\\n\\n")));
    set.extend((1..=3).map(|k| step(&format!("a{k}"), &format!(r#""verb":"agent","title":"Asking a sub-agent","what":"Look at part {k}""#))));
    set.push(step("c1", r#""verb":"run","title":"Running","what":"npm run dev""#));
    let id = play(&host, &format!("{{\"agent\":\"claude\",\"name\":\"Claude Code\"}}\n{{\"after\":0,\"set\":[{}]}}\n", set.join(",")));
    let mut app = open(&host);
    see(&mut app, "Look at part 3");
    see(&mut app, "\ntalk-step c1 ");
    let scene = app.scene();
    assert!(!scene.contains("\ntalk-line-work "), "{scene}");
    let stood = ["talk-feed ", "talk-composer "].map(|part| rect_of(&scene, part));
    let wheel = |app: &mut App, lines: i32| app.ask(&format!("wheel {} {} {lines}", stood[0][0] + stood[0][2] / 2, stood[0][1] + stood[0][3] / 2));
    wheel(&mut app, 60);
    let line = format!("talk-line-work {id} ");
    let chips = |scene: &str| scene.lines().filter_map(|l| l.strip_prefix(&line)).map(|l| l.splitn(5, ' ').nth(4).unwrap_or_default().to_owned()).collect::<Vec<_>>();
    until(|| chips(&app.scene()).len() == 2);
    let scene = app.scene();
    let said = chips(&scene);
    assert!(said[0] == "3 sub-agents working" && said[1].starts_with("npm run dev"), "{said:?}");
    assert_eq!(["talk-feed ", "talk-composer "].map(|part| rect_of(&scene, part)), stood, "{scene}");
    // Its list stands over it until it is shut, whatever comes into sight.
    app.click(&format!("talk-line-work {id}"));
    see(&mut app, "\ntalk-works ");
    wheel(&mut app, -200);
    see(&mut app, "\ntalk-step c1 ");
    assert!(app.scene().contains("\ntalk-line-work ") && app.scene().contains("\ntalk-works "), "{}", app.scene());
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    until(|| !app.scene().contains("\ntalk-works ") && !app.scene().contains("\ntalk-line-work "));
    let scene = app.scene();
    assert_eq!(["talk-feed ", "talk-composer "].map(|part| rect_of(&scene, part)), stood, "{scene}");
}

/// It has room of its own between the chat and its line, which stays where it
/// is, and goes when that is pressed again or with Escape; not as one of its
/// rows, or the chat, is pressed.
#[test]
fn the_list_over_the_field_says_what_each_sub_agent_does_now_and_how_others_ended() {
    let host = Client::new();
    let agent = |id: &str, more: &str| format!(r#"{{"id":"{id}","kind":"step","turn":"t1","verb":"agent","title":"Asking a sub-agent","what":"Look at {id}","background":true,{more}}}"#);
    let mut set = vec![r#"{"id":"u1","kind":"user","text":"Look at all of it","files":[],"state":"sent"},{"id":"t1","kind":"turn","began":-5000}"#.to_owned()];
    set.push(agent("e1", r#""state":"done","ms":4000,"out":"Nothing is wrong there. It is well tested.""#));
    set.push(agent("e2", r#""state":"failed","ms":3000,"why":"You’ve hit your weekly limit""#));
    set.extend((1..=10).map(|k| agent(&format!("a{k}"), r#""state":"doing""#)));
    set.push(r#"{"id":"s1","kind":"step","turn":"t1","in":"a1","verb":"run","title":"Running","what":"make test","about":"Run the tests","state":"doing"}"#.into());
    // Its rows are out of sight, else the line does not say it.
    set.push(format!(r#"{{"id":"x1","kind":"text","turn":"t1","text":"{}"}}"#, vec!["More of what I found."; 40].join("\\n\\n")));
    let id = play(&host, &format!("{{\"agent\":\"claude\",\"name\":\"Claude Code\"}}\n{{\"after\":0,\"set\":[{}]}}\n", set.join(",")));
    let mut app = open(&host);
    see(&mut app, "10 sub-agents working");
    let stood = rect_of(&app.scene(), "talk-line-work ");
    app.click(&format!("talk-line-work {id}"));
    see(&mut app, "\ntalk-works ");
    let scene = app.scene();
    let [feed, list, line] = ["talk-feed ", "talk-works ", "talk-line-work "].map(|part| rect_of(&scene, part));
    assert!(feed[1] + feed[3] <= list[1] && list[1] + list[3] <= line[1] && line == stood, "{scene}");
    assert!(scene.contains("Look at a1 · Run the tests") && scene.contains("Look at a2 · Sub-agent"), "{scene}");
    assert!(!scene.contains("\ntalk-work a10 "), "more than are seen at once: {scene}");
    // The wheel over it moves it to those that ended, the worst first.
    let list = rect_of(&scene, "talk-works ");
    app.ask(&format!("wheel {} {} -60", list[0] + list[2] / 2, list[1] + list[3] / 2));
    see(&mut app, "\ntalk-work e1 ");
    let scene = app.scene();
    assert!(scene.contains("Look at a10 · Sub-agent") && scene.contains("Look at e2 · You’ve hit your weekly limit ended Failed") && scene.contains("Look at e1 · Nothing is wrong there. ended Done"), "{scene}");
    assert!(rect_of(&scene, "talk-work e2 ")[1] < rect_of(&scene, "talk-work e1 ")[1], "{scene}");
    assert!(scene.contains("follow true"), "the chat over it stays: {scene}");
    app.click("talk-work e1");
    app.click("talk-said u1");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(app.scene().contains("\ntalk-work e1 "), "{}", app.scene());
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    until(|| !app.scene().contains("\ntalk-works "));
    // Away from its rows the line says it again, where it stood.
    app.ask(&format!("wheel {} {} -200", feed[0] + feed[2] / 2, feed[1] + 40));
    see(&mut app, "\ntalk-line-work ");
    assert_eq!(rect_of(&app.scene(), "talk-line-work "), stood);
}

/// The conversation of a sub-agent beside the chat: its button in the step
/// opens it, wide enough beside and else over the chat, and Esc leads back.
#[test]
fn what_a_sub_agent_says_is_read_beside_the_chat() {
    let host = Client::new();
    let set = [
        r#"{"id":"u1","kind":"user","text":"Look at the cache","state":"sent"}"#,
        r#"{"id":"t1","kind":"turn","began":-9000}"#,
        r#"{"id":"s1","kind":"step","turn":"t1","verb":"agent","title":"Asking a sub-agent","what":"Read the cache","state":"doing","agent":{"task":"Read all of the cache.","opens":true}}"#,
        r#"{"id":"w1","kind":"text","turn":"t1","in":"s1","text":"It keeps every page twice."}"#,
    ];
    let id = play(&host, &format!("{{\"agent\":\"claude\",\"name\":\"Claude Code\"}}\n{{\"after\":0,\"set\":[{}]}}\n", set.join(",")));
    let mut app = open(&host);
    app.ask("resize 1800 900");
    app.ask("reader on");
    until(|| app.ask("reader tells").contains(" Open Conversation"));
    app.ask("reader press Open Conversation");
    see(&mut app, &format!("\nside {id} "));
    see(&mut app, "\nside-text w1 ");
    let scene = app.scene();
    let ([left, ..], [from, _, wide, _]) = (rect_of(&scene, &format!("talk-feed {id} ")), rect_of(&scene, &format!("side {id} ")));
    assert!(left < from && wide >= 420 && !scene.lines().any(|line| line.starts_with("side ") && line.contains(" over ")), "{scene}");
    // Too narrow for both it lies over the chat; Esc leads back.
    app.ask("resize 900 800");
    until(|| app.scene().lines().any(|line| line.starts_with("side ") && line.contains(" over ")));
    super::talking::press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    until(|| !app.scene().contains("\nside "));
}

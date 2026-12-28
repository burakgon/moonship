//! The blocks of code in a chat's answers: a command goes to the prompt of a
//! new Terminal and is not run there, and the head of a long block stays in
//! sight, with what it does.
use super::talking::{open, play, press};
use super::*;

/// A conversation with one answer.
fn answer(text: &str) -> String {
    let text = text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
    format!(
        "{{\"agent\":\"claude\",\"name\":\"Claude Code\"}}\n{{\"after\":0,\"set\":[{}]}}\n",
        format_args!(r#"{{"id":"u1","kind":"user","text":"How do I run it?","files":[],"state":"sent"}},{{"id":"t1","kind":"turn","began":-60000,"ms":4000,"end":"done"}},{{"id":"x1","kind":"text","turn":"t1","text":"{text}"}}"#)
    )
}

#[test]
fn a_command_of_an_answer_stands_at_the_prompt_of_a_new_terminal_until_its_person_runs_it() {
    let host = Client::new();
    play(&host, &answer("Once:\n\n```sh\n# In the project's folder\n$ touch by-hand\n```\n"));
    let mut app = open(&host);
    see(&mut app, "\ntalk-code-run x1 ");
    app.click("talk-code-run x1");
    see(&mut app, "\npane 2 ");
    let read = || host.ok(&["read", "2"]);
    until(|| read().contains("touch by-hand"));
    assert!(!read().contains("In the project"), "{}", read());
    // It is theirs to change, and to run.
    app.ask("commit -too");
    until(|| read().contains("touch by-hand-too"));
    let [made, changed] = ["Orbit/by-hand", "Orbit/by-hand-too"].map(|file| host.0.join(file));
    assert!(!made.exists() && !changed.exists());
    press(&mut app, 0x24, 0, ["\r"; 3]);
    for _ in 0..100 {
        if changed.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(changed.exists() && !made.exists(), "{}\n{:?}\n{:?}", read(), std::fs::read_dir(host.0.join("Orbit")).unwrap().flatten().map(|f| f.file_name()).collect::<Vec<_>>(), std::fs::read_dir(&host.0).unwrap().flatten().map(|f| f.file_name()).collect::<Vec<_>>());
}

#[test]
fn the_head_of_a_long_block_stays_in_sight_and_does_there_what_it_does() {
    let host = Client::new();
    let long = "let every_pane = self.panes.iter().filter(|pane| pane.dirty).map(|pane| pane.number).chain(self.hidden.iter().map(|pane| pane.number)).collect::<Vec<_>>();";
    let code: String = (0..60).map(|n| format!("let a{n} = {n};\n{}", if n % 10 == 0 { format!("{long}\n") } else { String::new() })).collect();
    play(&host, &answer(&format!("Here it is:\n\n```rust\n{code}```\n\nThat is all.")));
    let mut app = open(&host);
    see(&mut app, "\ntalk-code-whole x1 ");
    let feed = rect_of(&app.scene(), "talk-feed ");
    let turn = |app: &mut App, by: i32| {
        app.ask(&format!("wheel {} {} {by}", feed[0] + feed[2] / 2, feed[1] + feed[3] / 2));
    };
    // Its end is in sight, and so is its head, at the edge.
    see(&mut app, "\ntalk-code-head x1 ");
    let head = |app: &mut App| rect_of(&app.scene(), "talk-code-head x1 ");
    assert_eq!(head(&mut app)[1], feed[1]);
    // A press there keeps its lines whole; what is under the pointer stays,
    // and so does the head.
    let at = rect_of(&app.scene(), "talk-code-whole x1 ");
    let within = head(&mut app);
    assert!(at[1] >= within[1] && at[1] + at[3] <= within[1] + within[3], "{at:?} in {within:?}");
    app.click("talk-code-whole x1");
    see(&mut app, "\ntalk-code-wrap x1 ");
    assert_eq!(rect_of(&app.scene(), "talk-code-wrap x1 ")[..2], at[..2], "{}", app.scene());
    app.click("talk-code-wrap x1");
    see(&mut app, "\ntalk-code-whole x1 ");
    // At its beginning the head is where it was written.
    turn(&mut app, 90_000);
    until(|| !app.scene().contains("\ntalk-code-head "));
    assert!(rect_of(&app.scene(), "talk-code-whole x1 ")[1] > feed[1]);
}

//! The parts of a chat's answers that are pressed: a command goes to the
//! prompt of a new Terminal and is not run there, the head of a long block of
//! code stays in sight, with what it does, what is folded opens, and a link
//! leads to another part of the same answer; and what is copied of them.
use super::talking::{open, play, press};
use super::*;

/// A conversation with one answer.
fn answer(text: &str) -> String {
    talk("How do I run it?", text)
}

/// The same after a question.
fn talk(asked: &str, text: &str) -> String {
    let [asked, text] = [asked, text].map(|text| text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n"));
    format!(
        "{{\"agent\":\"claude\",\"name\":\"Claude Code\"}}\n{{\"after\":0,\"set\":[{}]}}\n",
        format_args!(r#"{{"id":"u1","kind":"user","text":"{asked}","files":[],"state":"sent"}},{{"id":"t1","kind":"turn","began":-60000,"ms":4000,"end":"done"}},{{"id":"x1","kind":"text","turn":"t1","text":"{text}"}}"#)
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

#[test]
fn a_part_that_folds_opens_with_a_press_and_for_a_word_that_is_found_in_it() {
    let host = Client::new();
    // Longer than the window is high: what is pressed stays under the pointer.
    let before = "It is built.\n\n".repeat(40);
    play(&host, &answer(&format!("{before}<details>\n<summary>The log</summary>\n\nCompiling orbit. I run it twice.\n\n</details>\n\nAll of it is green.")));
    let mut app = open(&host);
    see(&mut app, "\ntalk-part-open x1 ");
    let part = |app: &mut App, state: &str| rect_of(&app.scene(), &format!("talk-part-{state} x1 "));
    let high = |app: &mut App| rect_of(&app.scene(), "talk-text x1 ")[3];
    let (at, shut) = (part(&mut app, "open"), high(&mut app));
    assert!(app.scene().lines().any(|line| line.starts_with("talk-part-open x1 ") && line.ends_with(" The log")), "{}", app.scene());
    app.click("talk-part-open x1");
    see(&mut app, "\ntalk-part-shut x1 ");
    assert_eq!(part(&mut app, "shut"), at, "it left the pointer: {}", app.scene());
    assert!(high(&mut app) > shut + 20);
    app.click("talk-part-shut x1");
    see(&mut app, "\ntalk-part-open x1 ");
    assert_eq!(high(&mut app), shut);
    // A word in it is found, and it opens for that; as the one before is gone
    // to, in the question, it folds again.
    app.ask("command 8");
    app.ask("commit run it");
    see(&mut app, "\ntalk-part-shut x1 ");
    see(&mut app, " drawn 1");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "\ntalk-part-open x1 ");
}

#[test]
fn a_link_leads_to_a_part_of_the_same_answer_and_the_name_of_a_note_there_and_back() {
    let host = Client::new();
    let long = "A line of it.\n\n".repeat(80);
    let text = format!("See [why](#why-not), [more](#nowhere), [the page](https://example.com/orbit) and what is said[^1].\n\n{long}<details>\n<summary>More</summary>\n\n## Why not?\n\nBecause.\n\n</details>\n\n{long}[^1]: With **cargo**.");
    play(&host, &answer(&text));
    let mut app = open(&host);
    see(&mut app, "\ntalk-part-back x1 ");
    let feed = rect_of(&app.scene(), "talk-feed ");
    let row = |app: &mut App, name: &str| app.scene().lines().find(|line| line.starts_with(name)).map(str::to_owned);
    let y_of = |line: &str| line.split(' ').nth(3).and_then(|y| y.parse::<i32>().ok()).unwrap();
    let in_sight = |line: &str| (feed[1]..feed[1] + feed[3]).contains(&y_of(line));
    let link = |app: &mut App, to: &str| app.scene().lines().find(|line| line.starts_with("talk-part-go x1 ") && line.ends_with(&format!(" {to}"))).map(str::to_owned);
    let middle = |line: &str| {
        let at: Vec<i32> = line.split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
        (at[0] + at[2] / 2, at[1] + at[3] / 2)
    };
    let tips = |app: &mut App, line: &str, what: &str| {
        let (x, y) = middle(line);
        app.ask(&format!("mouse move 0 {x} {y}"));
        until(|| app.ask("tip").trim() == format!("ok {what}"));
    };
    // From the note at the end to where it is mentioned, far above.
    let note = row(&mut app, "talk-part-back x1 ").unwrap();
    assert!(in_sight(&note), "{note}");
    tips(&mut app, &note, "Go to where it is mentioned");
    app.click("talk-part-back x1");
    until(|| link(&mut app, "#^1").is_some_and(|line| in_sight(&line)));
    see(&mut app, "\ntalk-landed x1 ");
    // What each says before it is pressed.
    let mention = link(&mut app, "#^1").unwrap();
    tips(&mut app, &mention, "With cargo.");
    let why = link(&mut app, "#why-not").unwrap();
    tips(&mut app, &why, "Go to “Why not?”");
    let nowhere = link(&mut app, "#nowhere").unwrap();
    tips(&mut app, &nowhere, "This answer has no part “nowhere”");
    // To the heading, at the top of the view, and what it is folded in opens.
    let (x, y) = middle(&why);
    app.ask(&format!("click {x} {y}"));
    see(&mut app, "\ntalk-part-shut x1 ");
    until(|| row(&mut app, "talk-part-shut x1 ").is_some_and(|line| (feed[1] - 60..feed[1] + 60).contains(&y_of(&line))));
    // And back to the end by the name of the note.
    app.ask(&format!("wheel {} {} 90000", feed[0] + feed[2] / 2, feed[1] + feed[3] / 2));
    until(|| link(&mut app, "#^1").is_some_and(|line| in_sight(&line)));
    let (x, y) = middle(&link(&mut app, "#^1").unwrap());
    app.ask(&format!("click {x} {y}"));
    until(|| row(&mut app, "talk-part-back x1 ").is_some_and(|line| in_sight(&line)));
}

#[test]
fn ones_own_message_reads_as_it_was_meant_and_is_copied_as_it_was_typed() {
    let host = Client::new();
    let typed = "Look at **this**, please:\n```sh\nmake test\n```\n3. run it\n5. see [the page](https://example.com/orbit)";
    play(&host, &talk(typed, "It is green."));
    let mut app = open(&host);
    see(&mut app, "\ntalk-said u1 ");
    let said = app.scene().lines().find(|line| line.starts_with("talk-said u1 ")).unwrap().to_owned();
    assert!(said.ends_with(" Look at this, please:⏎make test⏎run it⏎see the page"), "{said}");
    // No wider than it has to be, in a column that has room for more.
    let ([_, _, wide, _], [_, _, column, _]) = (rect_of(&app.scene(), "talk-said u1 "), rect_of(&app.scene(), "talk-column "));
    assert!(wide * 2 < column, "{wide} in {column}");
    // Its code is a block as in an answer, whose command can be run.
    let run = rect_of(&app.scene(), "talk-code-run u1 ");
    let bubble = rect_of(&app.scene(), "talk-said u1 ");
    assert!(run[0] > bubble[0] && run[0] + run[2] < bubble[0] + bubble[2] && run[1] > bubble[1], "{run:?} in {bubble:?}");
    // Copied it is what was typed.
    app.click("talk-under u1/copy");
    until(|| app.ask("pasteboard").trim() == format!("ok {}", typed.replace('\n', "\\n")));
    // It is found by its words as they read.
    app.ask("command 8");
    app.ask("commit this, please");
    see(&mut app, "\ntalk-find ");
    see(&mut app, " drawn 1");
}

/// An answer goes into a mail with its looks and its lists, and into whatever
/// takes only text as it was written; and a table goes there in every form,
/// as a picture too.
#[test]
fn an_answer_is_copied_with_its_looks_and_its_table_in_every_form() {
    let host = Client::new();
    let said = "It is **ready**:\n\n- see [the notes](https://example.com/orbit)\n\n| City | Degrees |\n|---|--:|\n| Izmir | **31** |\n| Erzurum | -4 |";
    play(&host, &answer(said));
    let mut app = open(&host);
    let holds = |app: &mut App, text: &str| until(|| app.ask("pasteboard").trim() == format!("ok {}", text.replace('\n', "\\n")));
    see(&mut app, "\ntalk-under x1/copy ");
    app.click("talk-under x1/copy");
    holds(&mut app, said);
    let html = app.ask("pasteboard html");
    for part in ["It is <strong>ready</strong>:", "<ul><li>see <a href=\"https://example.com/orbit\">the notes</a></li></ul>", ">City</th>", "<strong>31</strong></td>"] {
        assert!(html.contains(part), "{part} in {html}");
    }
    // What is chosen of it has its looks, too.
    app.ask("command 21");
    app.ask("copy");
    holds(&mut app, &format!("How do I run it?\n\n{said}"));
    let html = app.ask("pasteboard html");
    assert!(html.contains("<p>How do I run it?</p><p>It is <strong>ready</strong>:</p><ul>"), "{html}");
    app.click("talk-table-copy x1");
    until(|| app.menu() == ["Copy as Markdown", "Copy as CSV", "Copy for a Spreadsheet", "Copy for Mail and Documents", "Copy for Chat Apps", "Copy as Picture"]);
    app.choose("Copy as CSV");
    holds(&mut app, "City,Degrees\r\nIzmir,31\r\nErzurum,-4\r\n");
    assert_eq!(app.ask("pasteboard html").trim(), "ok");
    app.click("talk-table-copy x1");
    app.choose("Copy for Chat Apps");
    holds(&mut app, "```\nCity     Degrees\n-------  -------\nIzmir         31\nErzurum       -4\n```");
    app.click("talk-table-copy x1");
    app.choose("Copy for Mail and Documents");
    until(|| app.ask("pasteboard html").contains("<table "));
    // Its picture goes with the next message as one that was copied does.
    app.click("talk-table-copy x1");
    app.choose("Copy as Picture");
    until(|| app.ask("pasteboard").trim() == "ok");
    app.ask("paste-copied");
    see(&mut app, "\ntalk-dock mark-up-0 ");
}

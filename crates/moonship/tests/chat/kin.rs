//! What a conversation has to do with others: a fork of it, a side question
//! beside it and another agent that went on with it say which one they are of,
//! and that one what came from it; and what is made of all of it at once, for
//! another agent or for a person to keep.
use super::copies::{answer, answered, goes_on};
use super::follow::{boxed, claude_terminal};
use super::pi_copies::chat_of;
use super::*;

/// What came from the conversation of `client` once `wanted` is told of it: a
/// name changes as soon as something is said there.
pub(super) fn kin(client: &mut Client, wanted: &str) -> String {
    let deadline = patience();
    loop {
        let told = client.ask(r#"{"do":"kin"}"#);
        if told.contains(wanted) {
            return told;
        }
        assert!(Instant::now() < deadline, "no {wanted}: {told}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// What is told of `chat` among those.
fn row<'a>(told: &'a str, chat: &str) -> &'a str {
    let from = told.find(&format!(r#"{{"chat":"{chat}""#)).unwrap_or_else(|| panic!("no {chat}: {told}"));
    let rest = &told[from + 1..];
    &told[from..from + 1 + rest.find(r#"{"chat":""#).unwrap_or(rest.len())]
}

#[test]
fn a_conversation_in_a_terminal_says_what_came_from_it_and_each_of_those_which_it_is_of() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    assert!(!first.contains(r#""came":"#), "{first}");
    let (chat, at) = (field(&first, "chat").unwrap(), answer(&first, "Terminal answer to: begun in the terminal"));
    let none = client.ask(r#"{"do":"kin"}"#);
    assert!(none.contains(r#""came":[]"#) && !none.contains(r#""from":"#), "{none}");

    // The note over what is said there leads to it.
    let (mut fork, told) = goes_on(&ms, "chat:claude", &chat, &at, &[]);
    assert!(told.contains(&format!(r#""of":"from","as":"fork","chat":"{chat}","session":""#)) && told.contains(r#""agent":"claude","name":"begun in the terminal""#), "{told}");
    client.until(|l| l.contains(r#""came":{"fork":1,"rev":"#));
    let (fork_chat, fork_terminal) = (field(&told, "chat").unwrap(), chat_of(&ms, &told));
    let of = fork.ask(r#"{"do":"kin"}"#);
    assert!(of.contains(&format!(r#""from":{{"chat":"{chat}","as":"fork","at":"{at}","agent":"claude","name":"begun in the terminal""#)) && of.contains(&format!(r#""terminal":{id},"#)), "{of}");

    // One beside it is called by what is said there.
    let (mut side, mut told) = goes_on(&ms, "chat:claude", &chat, &at, &["--as", "side", "--first", "and on the side"]);
    if !told.contains("You said: and on the side") {
        told += &side.until(|l| l.contains("You said: and on the side")).join("\n");
    }
    let (side_chat, side_terminal) = (field(&told, "chat").unwrap(), chat_of(&ms, &told));
    let both = kin(&mut client, "Side: and on the side");
    let (one, other) = (row(&both, &side_chat), row(&both, &fork_chat));
    assert!(one.contains(r#""as":"side""#) && one.contains(&format!(r#""terminal":{side_terminal},"#)) && !one.contains(r#""ended""#), "{both}");
    assert!(other.contains(r#""as":"fork""#) && other.contains(r#""name":"Fork of begun in the terminal""#) && other.contains(&format!(r#""terminal":{fork_terminal},"#)), "{both}");

    // Shut again with nothing said in it, the fork is nothing to go back to;
    // the other one ended, and is there still.
    drop(fork);
    ms.ok(&["close", &fork_terminal]);
    client.until(|l| l.contains(r#""came":{"side":1,"rev":"#));
    drop(side);
    ms.ok(&["close", &side_terminal]);
    let left = kin(&mut client, r#""ended":true"#);
    assert!(!left.contains(&fork_chat) && !row(&left, &side_chat).contains(r#""terminal""#), "{left}");
    // What was said there comes here in the words of whoever asks for it.
    let brief = client.ask(&format!(r#"{{"do":"brief","since":true,"of":"{side_chat}"}}"#));
    assert!(brief.contains(r#""turns":1,"name":"Side: and on the side""#), "{brief}");
    assert!(brief.contains("The person asked a side question about this conversation, after the answer that says “Terminal answer to: begun in the terminal”") && brief.contains(r"The person:\n\nand on the side\n\nClaude Code:\n\nYou said: and on the side"), "{brief}");
    let refused = client.ask(&format!(r#"{{"do":"brief","since":true,"of":"{fork_chat}"}}"#));
    assert!(refused.contains(r#""error":"Nothing was said in it yet.""#), "{refused}");
    let not_ours = client.ask(&format!(r#"{{"do":"brief","of":"{}"}}"#, "0".repeat(32)));
    assert!(not_ours.contains(r#""error":"That conversation is not there any more.""#), "{not_ours}");
}

/// A conversation as a brief and as a file: in pieces from a client, and from
/// the command line into the folder it is asked in, never over another file.
#[test]
fn a_conversation_goes_into_a_file_and_into_a_brief() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    let at = answer(&first.join("\n"), "Terminal answer to: begun in the terminal");
    let brief = ms.ok(&["chat", "brief", &id]);
    assert!(brief.starts_with("You are taking over a conversation the person had with Claude Code in this folder (") && brief.contains("The person:\n\nbegun in the terminal\n\nClaude Code:\n\nTerminal answer to: begun in the terminal\n"), "{brief}");
    let refused = ms.run(&["chat", "brief", &id, "--since"]);
    assert!(!refused.status.success() && String::from_utf8_lossy(&refused.stderr).contains("This conversation did not begin from another one."), "{refused:?}");

    let markdown = ms.ok(&["chat", "export", &id, "--as", "markdown", "-"]);
    assert!(markdown.starts_with("# begun in the terminal\n\nClaude Code · ") && markdown.contains("\nbegun in the terminal\n\n## Claude Code") && markdown.contains("\nTerminal answer to: begun in the terminal\n"), "{markdown}");
    let folder = ms.dir.join("exports");
    std::fs::create_dir_all(&folder).unwrap();
    let export = |arguments: &[&str]| {
        let out = ms.command(&[&["chat", "export", id.as_str()], arguments].concat()).current_dir(&folder).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim_end().to_owned()
    };
    assert_eq!([export(&[]), export(&[]), export(&["notes.md"])], ["begun in the terminal.html", "begun in the terminal 2.html", "notes.md"]);
    let page = std::fs::read_to_string(folder.join("begun in the terminal.html")).unwrap();
    assert!(page.starts_with("<!doctype html>") && page.contains("<p>Terminal answer to: begun in the terminal</p>") && !page.contains("<script"), "{page}");
    assert_eq!(std::fs::read_to_string(folder.join("notes.md")).unwrap(), markdown);

    // A client gets it in parts, by a name of its own.
    let part = client.ask(r#"{"do":"export","as":"page","from":0}"#);
    assert!(part.contains(r#""name":"begun in the terminal.html","type":"text/html","bytes":"#) && part.contains(r#""from":0,"data":""#) && field(&part, "stamp").is_some(), "{part}");
    let refused = client.ask(r#"{"do":"export","as":"word"}"#);
    assert!(refused.contains(r#""error":"A conversation goes into a file as markdown or as a page.""#), "{refused}");

    // A copy says what was said in it alone.
    let (mut copy, told) = goes_on(&ms, "chat:claude", &field(&first.join("\n"), "chat").unwrap(), &at, &[]);
    answered(&mut copy, "and on");
    let since = ms.ok(&["chat", "brief", &chat_of(&ms, &told), "--since"]);
    assert!(since.starts_with("The person went on in a copy of this conversation, after the answer that says “Terminal answer to: begun in the terminal”, “Fork of begun in the terminal”.") && since.contains("The person:\n\nand on\n") && !since.contains("\nbegun in the terminal\n"), "{since}");
}

/// In the window the first one has its side question over the field, whose
/// line leads back; what was said there comes into the first one's field, and
/// nothing is sent; and all of it is kept as a file where its person says.
#[test]
fn a_side_question_and_its_chat_lead_to_each_other_and_its_words_come_into_the_field() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), super::claude::STAND_IN.as_bytes());
    let first = ms.open(&["chat:claude"]);
    let (mut client, begun) = Client::hello(&ms, &first, r#"{"hello":1,"app":"test","last":40}"#);
    let chat = field(&begun.join("\n"), "chat").unwrap();
    super::claude::send(&mut client, "hello there");
    let said = super::joined::turn(&mut client, "done");
    // The answer, as Claude Code keeps it in its own record: what a copy goes
    // on from.
    let session = super::claude::log(&ms).split("--session-id ").nth(1).and_then(|rest| rest.split_whitespace().next()).unwrap().to_owned();
    let record = ms.dir.join(format!("home/.claude/projects/stand-in/{session}.jsonl"));
    let kept = std::fs::read_to_string(&record).unwrap();
    std::fs::write(&record, format!("{kept}{{\"type\":\"assistant\",\"uuid\":\"a-1\",\"message\":{{\"content\":[]}}}}\n")).unwrap();
    let (mut side, mut told) = goes_on(&ms, "chat:claude", &chat, &answer(&said, "You said: hello there"), &["--as", "side", "--first", "is it safe"]);
    if !told.contains("You said: is it safe") {
        told += &side.until(|l| l.contains("You said: is it safe")).join("\n");
    }
    kin(&mut client, "Side: is it safe");
    let side_terminal = chat_of(&ms, &told);
    let mut app = AppWindow::open_app(&ms);
    app.ask("resize 1280 800");
    let shows = |app: &mut AppWindow, wanted: &dyn Fn(&str) -> bool| {
        let deadline = patience();
        loop {
            let scene = app.ask("describe").replace("\\n", "\n");
            if wanted(&scene) {
                return scene;
            }
            assert!(Instant::now() < deadline, "{scene}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let row = |kind: &str, words: &str| {
        let (kind, words) = (format!("{kind} "), words.to_owned());
        move |scene: &str| scene.lines().any(|line| line.starts_with(&kind) && line.contains(&words))
    };
    app.describe_until(|shown| shown.find("tab", &side_terminal).is_some());
    assert_eq!(app.ask(&format!("click-on tab {side_terminal}")), "ok");
    let scene = shows(&mut app, &row("talk-from", "Asked beside hello there"));
    let line = scene.lines().find(|line| line.starts_with("talk-from ")).unwrap().split(' ').take(2).collect::<Vec<_>>().join(" ");
    assert_eq!(app.ask(&format!("click-on {line}")), "ok");
    shows(&mut app, &row("talk-line-aside", "1 side question"));
    assert_eq!(app.ask(&format!("click-on talk-line-aside {first}")), "ok");
    assert_eq!(app.ask("context-choose is it safe"), "ok");
    shows(&mut app, &row("talk-from", "Asked beside hello there"));
    // Its words go where it came from, and wait there.
    assert_eq!(app.ask(&format!("click-on talk-more {side_terminal}")), "ok");
    assert_eq!(app.ask("context-choose Bring Back to the First Chat"), "ok");
    shows(&mut app, &|scene| scene.contains("Side question “is it safe”") && scene.contains(&format!("\ntalk-more {first} ")));
    assert_eq!(super::claude::log(&ms).lines().filter(|line| line.starts_with("turn ")).count(), 2, "{}", super::claude::log(&ms));
    // And all of it into a file.
    assert_eq!(app.ask(&format!("click-on talk-more {first}")), "ok");
    assert_eq!(app.ask("context-choose Save as Markdown…"), "ok");
    let deadline = patience();
    while !app.ask("links").contains("save hello there.md") {
        assert!(Instant::now() < deadline, "{}", app.ask("describe"));
        std::thread::sleep(Duration::from_millis(20));
    }
    let place = ms.dir.join("kept.md");
    app.ask(&format!("picture-place {}", place.display()));
    while !std::fs::read_to_string(&place).is_ok_and(|kept| kept.starts_with("# hello there\n") && kept.contains("You said: hello there")) {
        assert!(Instant::now() < deadline, "{:?}", std::fs::read_to_string(&place));
        std::thread::sleep(Duration::from_millis(20));
    }
}

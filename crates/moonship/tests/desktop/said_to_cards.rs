//! What is said belongs to what stood in front as one began to talk, and what
//! is pressed there while one talks waits for the last of it.
use super::said::{hearing, hears};
use super::send_key::set;
use super::starting::{orbit, words};
use super::talking::{DONE, a_chat_that_hears, answer_of, approval, composer, play};
use super::*;

const WORDS: &str = "Read the notes too";

/// Talks until all of it is heard.
#[track_caller]
fn talks(app: &mut App) {
    app.ask("command 390");
    until(|| app.scene().lines().any(|line| line.starts_with("voice listening ") && line.contains(WORDS)));
}

fn choose(many: usize) -> String {
    let questions: Vec<String> = (1..=many).map(|n| format!(r#"{{"id":"q{n}","title":"Which shade {n}?","own":true,"choices":[{{"id":"red","name":"Red"}},{{"id":"blue","name":"Blue"}}]}}"#)).collect();
    format!(
        r#"{{"agent":"claude","name":"Claude Code"}}
{{"after":0,"state":{{"can":["stop","queue","steer","move"],"form":"chat"}}}}
{{"after":0,"set":[{{"id":"i1","kind":"user","text":"Paint it","files":[],"state":"sent"}},{{"id":"i2","kind":"turn","began":0}}]}}
{{"after":0,"hold":true,"set":[{{"id":"i3","kind":"ask","turn":"i2","of":"choose","title":"Which shades?","questions":[{}],"state":"open"}}]}}
{{"after":0,"set":[{{"id":"i4","kind":"text","turn":"i2","text":"Took it."}}]}}
"#,
        questions.join(",")
    )
}

/// Don't Allow went without the reason one was saying, which stood in the
/// field afterwards as the beginning of a message; and Answer and Next could
/// not be pressed at all while one's own answer was only being said.
#[test]
fn the_buttons_of_a_card_wait_for_the_last_of_what_is_said_to_it() {
    let host = Client::new();
    let (mut app, id) = a_chat_that_hears(&host, &approval(0), WORDS);
    see(&mut app, "\ntalk-card choice-deny ");
    talks(&mut app);
    app.click("talk-card choice-deny");
    until(|| answer_of(&host, &id, "i3").is_some());
    let answer = answer_of(&host, &id, "i3").unwrap();
    assert!(answer.contains(r#""choice":"deny""#) && answer.contains(r#""words":"Read the notes too""#), "{answer}");
    see(&mut app, "\nvoice idle ");
    assert_eq!(composer(&mut app), "");

    let host = Client::new();
    let (mut app, id) = a_chat_that_hears(&host, &choose(2), WORDS);
    see(&mut app, "\ntalk-card option-2 ");
    talks(&mut app);
    app.click("talk-card answer");
    see(&mut app, " question 2 at ");
    assert_eq!(answer_of(&host, &id, "i3"), None);
    see(&mut app, "\nvoice idle ");
    std::thread::sleep(std::time::Duration::from_millis(400));
    app.click("talk-card option-1");
    app.click("talk-card answer");
    until(|| answer_of(&host, &id, "i3").is_some_and(|answer| answer.contains(r#""q1":["Read the notes too"]"#) && answer.contains(r#""q2":["red"]"#)));
}

/// Send, pressed while one talks, sent what was typed before and left what
/// was said in the field.
#[test]
fn send_pressed_while_one_talks_sends_what_is_said_too() {
    for typed in ["", "Measure it."] {
        let host = Client::new();
        set(&host, "voice-hears = apple\n");
        let id = play(&host, DONE);
        let mut app = hearing(&host, "0 level 0.2 0.3\n0 partial Read the notes too\n");
        see(&mut app, "\nvoice-mic mic ");
        if !typed.is_empty() {
            app.ask(&format!("commit {typed}"));
        }
        talks(&mut app);
        app.click("talk-dock send");
        let whole = format!("{typed} {WORDS}").trim().to_owned();
        until(|| host.ok(&["chat", "read", &id]).contains(&whole));
        see(&mut app, "\nvoice idle ");
        until(|| composer(&mut app).is_empty());
    }
}

/// Work began without the end of what one was saying it should do, which was
/// in the draft of the next.
#[test]
fn work_started_while_one_talks_is_told_all_that_is_said() {
    let host = Client::new();
    set(&host, "voice-hears = apple\n");
    drop(orbit(&host));
    let mut app = hearing(&host, "0 level 0.2 0.3\n0 partial Read the notes too\n");
    until(|| app.row("local.Orbit").is_some());
    app.ask("command 81");
    see(&mut app, "\nnew-workspace page ");
    app.click("new-form terminal");
    app.ask("commit Fix the login,");
    until(|| words(&mut app) == "Fix the login,");
    talks(&mut app);
    app.click("button start");
    until(|| app.row("local.Fix_the_login,_Read_the_notes_too").is_some_and(|row| host.ok(&["read", &row.terminal]).contains("told Fix the login, Read the notes too")));
    app.ask("command 81");
    see(&mut app, "\nnew-workspace page ");
    assert_eq!(words(&mut app), "");
}

/// What one was saying to an agent in its Terminal came into the question it
/// asked meanwhile, as an answer nobody gave, or was lost there.
#[test]
fn what_an_agent_asks_in_its_terminal_meanwhile_is_not_answered_by_what_one_says() {
    let host = Client::new();
    set(&host, "voice-hears = apple\n");
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    let agent = r"printf '\033]7501;state=working:app=codex\007'; read x; printf '\033]7501;state=blocked:kind=question:app=codex:msg=V2hpY2ggb25lPw\007'; exec cat";
    let out = host.command(&["open", "--", "sh", "-c", agent]).current_dir(&folder).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let id = String::from_utf8_lossy(&out.stdout).chars().filter(char::is_ascii_digit).collect::<String>();
    let mut app = hearing(&host, "0 level 0.2 0.3\n0 partial Read the notes too\n");
    until(|| app.row("local.Orbit").is_some_and(|row| row.state == "working"));
    talks(&mut app);
    host.ok(&["write", &id, "\r"]);
    until(|| app.row("local.Orbit").is_some_and(|row| row.state != "working"));
    app.ask("command 390");
    see(&mut app, "What you said is on the clipboard: the agent asks something now.");
    assert_eq!(app.ask("pasteboard").trim_end(), format!("ok {WORDS}"));
    assert!(!host.ok(&["read", &id]).contains(WORDS));
    // Said with the question in front, it is for that.
    hears(&host, "0 level 0.2 0.3\n0 partial Read the notes too\n");
    talks(&mut app);
    app.ask("command 390");
    until(|| host.ok(&["read", &id]).contains(WORDS));
}

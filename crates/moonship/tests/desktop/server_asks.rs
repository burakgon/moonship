//! What an MCP server that the agent works with asks of the person, on a card
//! of the window: a yes or a no, a page of its own to open, and a form.
use super::talking::{answer_of, open, play, press};
use super::*;

/// A conversation in which the server notes asks `ask`, and that goes on once
/// it was answered.
fn asks(ask: &str) -> String {
    format!(
        r#"{{"agent":"claude","name":"Claude Code"}}
{{"after":0,"state":{{"can":["stop","queue","steer"],"form":"chat"}}}}
{{"after":0,"set":[{{"id":"u1","kind":"user","text":"Put the page up","files":[],"state":"sent"}},{{"id":"t1","kind":"turn","began":-4000}},{{"id":"s1","kind":"step","turn":"t1","verb":"mcp","title":"Using notes","what":"publish","state":"doing"}}]}}
{{"after":0,"hold":true,"set":[{{"id":"q1","kind":"ask","turn":"t1","server":"notes",{ask},"state":"open"}}]}}
{{"after":0,"set":[{{"id":"s1","kind":"step","turn":"t1","verb":"mcp","title":"Used notes","what":"publish","state":"done","ms":3000}},{{"id":"x1","kind":"text","turn":"t1","text":"So it is."}}]}}
"#
    )
}

/// The names on the buttons of the card, as they are written there.
fn choices(scene: &str) -> Vec<String> {
    scene.lines().filter_map(|line| line.strip_prefix("talk-choice ")).map(|line| line.splitn(6, ' ').nth(5).unwrap_or_default().to_owned()).collect()
}

/// What the conversation says of what was answered, a line each.
fn answered(scene: &str) -> Vec<String> {
    scene.lines().filter_map(|line| line.strip_prefix("talk-answered q1 ")).map(|line| line.splitn(5, ' ').nth(4).unwrap_or_default().to_owned()).collect()
}

/// A yes or a no stands in the server's own words with its name under them.
/// Return alone gives none, its step stays in sight, and a no is said in the
/// conversation.
#[test]
fn a_server_s_yes_or_no_stands_on_a_card_with_its_name() {
    let host = Client::new();
    let id = play(&host, &asks(r#""of":"form","title":"Publish “Orbit in winter” now?","fields":[],"choices":[{"id":"accept","name":"Accept","main":true},{"id":"decline","name":"Decline","no":true}]"#));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-card choice-decline ");
    let scene = app.scene();
    assert!(scene.contains("\ntalk-whose q1 0 0 0 0 MCP server notes\n") && scene.contains("\ntalk-step s1 "), "{scene}");
    assert_eq!(choices(&scene), ["Accept (main)", "Decline"]);
    std::thread::sleep(std::time::Duration::from_millis(500));
    press(&mut app, 0x24, 0, ["\r"; 3]);
    app.still();
    assert_eq!(answer_of(&host, &id, "q1"), None);
    app.click("talk-card choice-decline");
    until(|| answered(&app.scene()) == ["Declined: Publish “Orbit in winter” now?  · you, here"]);
    let answer = answer_of(&host, &id, "q1").unwrap_or_default();
    assert!(answer.contains(r#""choice":"decline""#), "{answer}");
}

/// A page is opened by a press alone, in the person's own browser, with its
/// whole address in sight and where it is before that; opening it is no
/// answer, and it can be opened once more until it is said to be done.
#[test]
fn a_page_a_server_wants_opened_opens_by_a_press_and_is_done_by_another() {
    let host = Client::new();
    let url = "https://notes.example@sign-in.example/orbit?state=8f21";
    let id = play(&host, &asks(&format!(r#""of":"link","title":"Sign in to notes to go on.","url":"{url}","what":"{url}","choices":[{{"id":"done","name":"Done","main":true}},{{"id":"decline","name":"Decline","no":true}}]"#)));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-card choice-open-page ");
    let scene = app.scene();
    assert_eq!(choices(&scene), ["Open Page (main)", "Decline"]);
    let code = scene.lines().find(|line| line.starts_with("talk-code q1 ")).unwrap_or_default();
    assert!(code.ends_with(&format!(" title Sign in to notes to go on. | {url}")), "{code}");
    assert_eq!(app.ask("links").trim(), "ok");
    std::thread::sleep(std::time::Duration::from_millis(500));
    app.click("talk-card choice-open-page");
    until(|| choices(&app.scene()) == ["Done (main)", "Open Again", "Decline"]);
    assert_eq!(app.ask("links").trim(), format!("ok {url}"));
    assert_eq!(answer_of(&host, &id, "q1"), None);
    app.click("talk-card choice-done");
    until(|| answered(&app.scene()) == [format!("Opened: {url} · you, here")]);
    see(&mut app, "\ntalk-text x1 ");
    let answer = answer_of(&host, &id, "q1").unwrap_or_default();
    assert!(answer.contains(r#""choice":"done""#), "{answer}");
}

/// The server notes asks for three things at once.
const FORM: &str = r#""of":"form","title":"What should the release be called?","what":"Update Moonship on this device to fill it in here.","fields":[{"id":"name","name":"Name","about":"As people read it","type":"text","needed":true,"most":20},{"id":"count","name":"How many","type":"whole","min":1,"max":9,"value":3},{"id":"loud","name":"Tell everybody","type":"yes","needed":true}],"choices":[{"id":"decline","name":"Decline","no":true}]"#;

/// The fields of the form as they stand in a row at the card's foot, each with
/// what is in it; and what stands over the buttons.
fn fields(scene: &str) -> (Vec<String>, String) {
    let of = |start: &str| scene.lines().filter_map(|line| line.strip_prefix(start)).map(|line| line.splitn(6, ' ').nth(5).unwrap_or_default().to_owned()).collect::<Vec<_>>();
    (of("talk-in-turn "), of("talk-field-line ").concat())
}

/// A form stands on one card, a field at a time, and is filled in with the
/// keys alone: what does not fit is said while it is written, what the server
/// put in goes once it was seen, and what was sent stays in the conversation.
#[test]
fn a_form_of_a_server_is_filled_in_with_the_keys_alone() {
    let host = Client::new();
    let id = play(&host, &asks(FORM));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-card decline ");
    let scene = app.scene();
    assert_eq!(fields(&scene), (vec!["Name | ".into(), "How many | 3 (not yet)".into(), "Tell everybody | ".into()], "At most 20 letters.".into()));
    assert!(scene.contains("\ntalk-whose q1 0 0 0 0 MCP server notes\n") && !scene.contains("Update Moonship"), "{scene}");
    std::thread::sleep(std::time::Duration::from_millis(500));
    let enter = |app: &mut App| press(app, 0x24, 0, ["\r"; 3]);
    enter(&mut app);
    until(|| fields(&app.scene()).1 == "wrong: This is needed.");
    app.ask("commit Orbit 2");
    until(|| fields(&app.scene()).1 == "At most 20 letters.");
    enter(&mut app);
    // The next field has the keys at once, with what the server put in.
    until(|| fields(&app.scene()) == (vec!["Name | Orbit 2".into(), "How many | 3".into(), "Tell everybody | ".into()], "A whole number from 1 to 9.".into()));
    app.ask("commit 5");
    until(|| fields(&app.scene()).1 == "wrong: At most 9.");
    press(&mut app, 0x33, 0, ["\u{7f}"; 3]);
    press(&mut app, 0x33, 0, ["\u{7f}"; 3]);
    app.ask("commit 5");
    press(&mut app, 0x30, 0, ["\t"; 3]);
    until(|| fields(&app.scene()).0[1] == "How many | 5" && app.scene().contains(" question 3 at 0 "));
    press(&mut app, 0x12, 0, ["1"; 3]);
    until(|| fields(&app.scene()).0[2] == "Tell everybody | Yes");
    assert_eq!(answer_of(&host, &id, "q1"), None);
    enter(&mut app);
    see(&mut app, "\ntalk-text x1 ");
    assert_eq!(answered(&app.scene()), ["Filled in: What should the release be called? · you, here⏎Name  Orbit 2⏎How many  5⏎Tell everybody  Yes"]);
    let answer = answer_of(&host, &id, "q1").unwrap_or_default();
    assert!(answer.contains(r#""form":{"name":"Orbit 2","count":5,"loud":true}"#), "{answer}");
}

/// Decline is at the card's other end, and what was filled in goes only with
/// a second press on it.
#[test]
fn a_form_of_a_server_is_declined_over_what_was_filled_in_by_a_second_press() {
    let host = Client::new();
    let id = play(&host, &asks(FORM));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-card decline ");
    std::thread::sleep(std::time::Duration::from_millis(500));
    app.click("talk-card step-3");
    until(|| app.scene().contains(" question 3 at 0 "));
    std::thread::sleep(std::time::Duration::from_millis(500));
    app.click("talk-card option-2");
    until(|| fields(&app.scene()).0[2] == "Tell everybody | No");
    see(&mut app, " question 1 at 0 ");
    std::thread::sleep(std::time::Duration::from_millis(500));
    app.click("talk-card decline");
    see(&mut app, "\ntalk-refused q1 0 0 0 0 Press Decline once more: what you filled in is gone with it.\n");
    assert_eq!(answer_of(&host, &id, "q1"), None);
    std::thread::sleep(std::time::Duration::from_millis(600));
    app.click("talk-card decline");
    until(|| answered(&app.scene()) == ["Declined: What should the release be called?  · you, here"]);
}

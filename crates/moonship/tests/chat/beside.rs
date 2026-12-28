//! What a person gives beside the choices of a question: notes, and files.
use super::claude::{claude_chat, quiet, send};
use super::*;

const PICTURE: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x04\0\0\0\x02\x08\x02\0\0\0";

fn upload(client: &mut Client) -> String {
    let file = field(&client.ask(&format!(r#"{{"do":"file","name":"my sketch.png","type":"image/png","bytes":{}}}"#, PICTURE.len())), "file").unwrap();
    client.ask(&format!(r#"{{"do":"part","file":"{file}","data":"iVBORw0KGgoAAAANSUhEUgAAAAQAAAACCAIAAAA="}}"#));
    file
}

fn card(client: &mut Client) -> String {
    send(client, "question");
    client.until(|line| line.contains(r#""of":"choose""#) && line.contains(r#""state":"open""#)).pop().unwrap()
}

/// Claude is given the choice as it was ticked, and beside it the notes with
/// where each file lies; the card keeps both as they were written.
#[test]
fn notes_and_a_picture_go_beside_the_choice_of_a_question() {
    let (_ms, _, mut client) = claude_chat();
    let shown = card(&mut client);
    assert!(shown.contains(r#""notes":true"#), "{shown}");
    let (ask, file) = (card_id(&shown), upload(&mut client));
    let mut lines = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{ask}","answers":{{"q1":["choice-2"],"q2":[]}},"notes":{{"q1":"a deep one","q2":"as you like"}},"files":["{file}"]}}"#));
    lines.push(quiet(&mut client));
    let told = lines.concat();
    assert!(told.contains(r#""answers":{"q1":["choice-2"],"q2":[]},"notes":{"q1":"a deep one","q2":"as you like"},"files":{"q1":[{"name":"my sketch.png","type":"image/png""#), "{told}");
    let read = r#"Answers: {\"Which color?\":\"Blue\"} Notes: {\"Which color?\":{\"notes\":\"a deep one\\n\\nAttached image: \\\"/"#;
    assert!(told.contains(read) && told.contains(r#"my sketch.png\\\"\"},\"Which sizes?\":{\"notes\":\"as you like\"}}"#), "{told}");
    let picture = client.ask(&format!(r#"{{"do":"picture","id":"{ask}","n":0,"from":0}}"#));
    assert!(picture.contains(r#""type":"image/png","bytes":29"#), "{picture}");

    // Notes alone are an answer; notes to a question nobody asked are none.
    let ask = card_id(&card(&mut client));
    let refused = client.ask(&format!(r#"{{"do":"answer","ask":"{ask}","answers":{{}},"notes":{{"q7":"x"}}}}"#));
    assert!(refused.contains("There is no such question."), "{refused}");
    client.ask(&format!(r#"{{"do":"answer","ask":"{ask}","answers":{{}},"notes":{{"q1":"neither, a pale one"}}}}"#));
    let told = quiet(&mut client);
    assert!(told.contains(r#"Answers: {} Notes: {\"Which color?\":{\"notes\":\"neither, a pale one\"}}"#), "{told}");
}

/// Codex has notes of its own beside a choice, and gets them as those.
#[test]
fn notes_go_beside_the_choice_of_a_question_of_codex_too() {
    let ms = agents();
    own::stand_in(&ms);
    let (_, mut client, _) = own::chat(&ms, &[]);
    let shown = card(&mut client);
    assert!(shown.contains(r#""notes":true"#), "{shown}");
    let said = |line: &String| line.contains("Answers: ");
    let mut lines = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{}","answers":{{"q1":["Blue"]}},"notes":{{"q1":"a deep one"}}}}"#, card_id(&shown)));
    if !lines.iter().any(said) {
        lines.extend(client.until(|line| line.contains("Answers: ")));
    }
    let told = lines.concat();
    assert!(told.contains(r#"Answers: {\"q1\":{\"answers\":[\"Blue\",\"user_note: a deep one\"]}}"#), "{told}");
}

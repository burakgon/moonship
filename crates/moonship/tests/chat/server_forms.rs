//! What an MCP server asks of the person in a chat of our own: a form of a
//! few fields, a yes or a no, and a page of the server's to open.
use super::claude::{claude_chat, logged, quiet, send};
use super::*;

/// The open card's id, and the lines that told it.
fn asked(client: &mut Client, words: &str) -> (String, String) {
    send(client, words);
    let lines = client.until(|line| line.contains(r#""kind":"ask""#) && line.contains(r#""state":"open""#)).concat();
    (card_id(&lines), lines)
}

/// Claude Code looks at no answer: what does not fit is said to who answers,
/// with the name of its field, and the server gets what fits once.
#[test]
fn a_servers_form_is_filled_in_from_the_chat_and_only_what_fits_goes_to_the_server() {
    let (ms, id, mut client) = claude_chat();
    let (ask, card) = asked(&mut client, "server form");
    let fields = r#""fields":[{"id":"name","name":"Name","type":"text","needed":true,"least":2},{"id":"count","name":"How many","type":"whole","min":1,"max":9,"value":3},{"id":"color","name":"color","type":"one","choices":[{"id":"red","name":"Red"},{"id":"blue","name":"Blue"}]}]"#;
    for told in [r#""of":"form""#, r#""title":"Who is it for?""#, r#""server":"asker""#, r#""step":"toolu_ask""#, fields] {
        assert!(card.contains(told), "{told} in {card}");
    }
    let given = |form: &str| format!(r#"{{"do":"answer","ask":"{ask}","form":{form}}}"#);
    for (form, why) in [(r#"{"count":2}"#, "Name: This is needed."), (r#"{"name":"Ada","count":12}"#, "How many: At most 9."), (r#"{"name":"Ada","size":"l"}"#, "The form has no field “size”.")] {
        let refused = client.ask(&given(form));
        assert!(refused.contains(why), "{form}: {refused}");
    }
    let mut lines = client.ask_lines(&given(r#"{"name":"Ada","count":2,"color":""}"#));
    lines.push(quiet(&mut client));
    let told = lines.concat();
    assert!(told.contains(r#""form":{"name":"Ada","count":2}"#) && told.contains("The server heard: accept."), "{told}");
    assert!(logged(&ms, "answer ").contains(r#"{"action":"accept","content":{"count":2,"name":"Ada"}}"#), "{}", logged(&ms, "answer "));
    let late = client.ask(&given(r#"{"name":"Bo"}"#));
    assert!(late.contains("answered it already"), "{late}");

    // From a shell as well: as an object, or by a word.
    let (ask, _) = asked(&mut client, "server form");
    ms.ok(&["chat", "answer", &id, &ask, r#"{"name":"Bo"}"#]);
    assert!(quiet(&mut client).contains("The server heard: accept."));
    let (ask, card) = asked(&mut client, "server yes");
    assert!(card.contains(r#""fields":[]"#), "{card}");
    ms.ok(&["chat", "answer", &id, &ask, "decline"]);
    assert!(quiet(&mut client).contains("The server heard: decline."));
}

#[test]
fn a_servers_page_is_opened_by_who_reads_the_chat_and_its_end_is_told_and_a_form_no_chat_can_show_is_declined_and_said() {
    let (_ms, _, mut client) = claude_chat();
    let (ask, card) = asked(&mut client, "server page");
    assert!(card.contains(r#""of":"link""#) && card.contains(r#""url":"https://lab.example.com/in?a=b""#), "{card}");
    let mut lines = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"done"}}"#));
    lines.push(quiet(&mut client));
    let told = lines.concat();
    assert!(told.contains("The server heard: accept.") && told.contains("Finished on the page of asker: Sign in at the lab"), "{told}");

    send(&mut client, "server odd");
    let told = quiet(&mut client);
    assert!(told.contains("asker asked for a form that a chat cannot show. It was declined.") && told.contains("The server heard: decline."), "{told}");
    assert!(!told.contains(r#""kind":"ask""#), "{told}");
}

/// Codex hands the same on in its own spelling.
#[test]
fn a_servers_form_is_filled_in_in_a_chat_with_codex_too() {
    let ms = agents();
    own::stand_in(&ms);
    let (_, mut client, _) = own::chat(&ms, &[]);
    let (ask, card) = asked(&mut client, "server form");
    assert!(card.contains(r#""of":"form""#) && card.contains(r#""server":"asker""#), "{card}");
    let refused = client.ask(&format!(r#"{{"do":"answer","ask":"{ask}","form":{{}}}}"#));
    assert!(refused.contains("Name: This is needed."), "{refused}");
    let mut lines = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{ask}","form":{{"name":"Ada"}}}}"#));
    let heard = |line: &String| line.contains("The server heard: accept");
    if !lines.iter().any(heard) {
        lines.extend(client.until(|line| line.contains("The server heard: accept")));
    }
    own::logs(&ms, r#"{"action":"accept","content":{"name":"Ada"}}"#);
    send(&mut client, "server nested");
    let told = client.until(|line| line.contains("The server heard: decline")).concat();
    assert!(told.contains("asker asked for a form that a chat cannot show. It was declined."), "{told}");
}

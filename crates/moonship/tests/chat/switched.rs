//! Another agent goes on in a chat in the place of the one before (0.54),
//! under the chat's name, and that one comes back to its own conversation.
use super::claude::{claude_chat, log, logged, quiet, send};
use super::joined::turn;
use super::{own, *};

const HELLO: &str = r#"{"hello":1,"app":"test","last":100}"#;

/// Has `to` go on in the chat of Terminal `id`: a client of it from then on,
/// and what that is told first.
fn goes_to(ms: &Moonship, id: &str, client: &mut Client, to: &str) -> (Client, String) {
    let said = client.ask(&format!(r#"{{"do":"agent","to":"{to}"}}"#));
    assert!(said.contains(r#""ok":true"#) && said.contains(&format!(r#""agent":"{to}""#)), "{said}");
    // The chat's program begins itself anew then.
    let deadline = patience();
    let is_there = |told: &[String]| told.first().is_some_and(|hello| hello.contains(&format!(r#""agent":"{to}""#)));
    while !Client::greets(ms, id, HELLO).is_some_and(|told| is_there(&told)) {
        assert!(Instant::now() < deadline, "{to} did not go on: {}", ms.ok(&["read", id]));
        std::thread::sleep(Duration::from_millis(20));
    }
    let (next, first) = Client::hello(ms, id, HELLO);
    (next, first.join("\n"))
}

#[test]
fn another_agent_goes_on_under_the_chats_name_and_the_first_comes_back_to_its_own_conversation() {
    let (ms, id, mut client) = claude_chat();
    own::stand_in(&ms);
    send(&mut client, "Mend the parser");
    quiet(&mut client);
    let named = r#""title":"Mend the parser""#;
    let (mut next, first) = goes_to(&ms, &id, &mut client, "codex");
    assert!(first.contains("Codex goes on from here.") && first.contains(r#""id":"undo-agent""#) && first.contains("You said: Mend the parser"), "{first}");
    assert!(first.contains(r#""had":[{"agent":"claude","name":"Claude Code"}]"#) && first.contains(named), "{first}");
    send(&mut next, "And its tests");
    turn(&mut next, "done");
    // What was said went along with that message, and with its own agent, too,
    // the conversation is called as the chat is.
    own::logs(&ms, "name=Mend the parser");
    let had = own::log(&ms);
    assert!(had.lines().any(|line| line.contains("And its tests") && line.contains("Mend the parser") && line.contains("Claude Code")), "{had}");
    let (_, first) = Client::hello(&ms, &id, HELLO);
    let first = first.join("\n");
    assert!(first.contains(named) && !first.contains("undo-agent"), "{first}");
    // Claude Code takes up its own again, and hears what was said meanwhile.
    let (mut back, first) = goes_to(&ms, &id, &mut next, "claude");
    assert!(first.contains("Claude Code goes on from here.") && first.contains(r#""had":[{"agent":"codex","name":"Codex"}]"#), "{first}");
    send(&mut back, "What is left?");
    quiet(&mut back);
    let begun = logged(&ms, "--resume ");
    let session = log(&ms).lines().find_map(|line| line.split_once("--session-id ").and_then(|(_, rest)| rest.split(' ').next()).map(str::to_owned)).unwrap();
    assert!(begun.contains(&session), "{session}: {begun}");
    let (_, first) = Client::hello(&ms, &id, HELLO);
    let first = first.join("\n");
    assert!(first.contains(named) && first.contains("What is left?") && first.contains("And its tests"), "{first}");
    let all = log(&ms);
    let heard = &all[all.rfind("\nturn ").unwrap_or_else(|| panic!("{all}"))..];
    assert!(heard.starts_with("\nturn You take up this conversation again. The person went on in it with Codex since your last answer"), "{heard}");
    assert!(heard.contains("What is left?") && heard.contains("And its tests"), "{heard}");
}

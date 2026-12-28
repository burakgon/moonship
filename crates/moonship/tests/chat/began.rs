//! What an agent asks that another one began with `moonship ask`: told in the
//! chat of the one that began it, and answered there.
use super::claude::{STAND_IN, send};
use super::follow::say;
use super::joined::turn;
use super::own::{chat, stand_in};
use super::*;

/// A Helper that asks one thing before it answers: `answer` prints what it
/// says as its program does.
fn asks_first(said: &str, asked: &str) -> String {
    format!(
        r#"#!/bin/sh
input=$(cat)
case "$input" in
  *"Which colour?"*) {said};;
  *) token=$(printf '%s' "$input" | sed -n 's/.*"moonship":"\([0-9a-f]*\)".*/\1/p' | head -1)
     {asked};;
esac
"#
    )
}

const CLAUDE: [&str; 2] = [
    r#"echo '{"type":"result","subtype":"success","is_error":false,"result":"Painted it."}'"#,
    r#"echo '{"type":"result","subtype":"success","is_error":false,"result":"{\"moonship\":\"'"$token"'\",\"clarify\":\"Which colour?\"}"}'"#,
];
const CODEX: [&str; 2] = [r#"echo "Painted it.""#, r#"printf '{"moonship":"%s","clarify":"Which colour?"}\n' "$token""#];

/// The next state that says how the agents stand that were begun here.
fn helpers(client: &mut Client, wanted: &str) -> String {
    client.until(|line| line.find(r#""helpers":"#).is_some_and(|at| line[at..].contains(wanted))).pop().unwrap()
}

#[test]
fn what_a_helper_asks_is_answered_in_the_chat_whose_agent_began_it() {
    let ms = agents();
    stand_in(&ms);
    write_program(&ms.dir.join("bin/claude"), asks_first(CLAUDE[0], CLAUDE[1]).as_bytes());
    let (id, mut client, _) = chat(&ms, &[]);
    send(&mut client, "hello");
    turn(&mut client, "done");
    let receipt = ms.ok(&["ask", "--async", "--parent", &id, "claude", "Paint the door"]);
    let receipt = receipt.trim();
    let told = helpers(&mut client, r#""at":"asks""#);
    for wanted in [r#""agent":"claude","name":"Claude Code","about":"Paint the door","at":"asks","says":"Which colour?""#, &format!(r#""ask":"{receipt}""#), r#""phase":"quiet""#] {
        assert!(told.contains(wanted), "{wanted}: {told}");
    }
    assert!(told.contains(r#""asks":[]"#), "{told}");
    // One notification, of the conversation that began it.
    let listed = || ms.ok(&["notifications", "--json"]);
    let rung = listed();
    assert!(rung.contains(r#""title":"Claude Code asks you","body":"Which colour?""#) && rung.contains(&format!(r#""terminal":{id},"#)) && rung.matches("asks you").count() == 1, "{rung}");
    // Another device that comes now is told too. What no person says is no
    // answer: an agent answers its Helper by a command of its own.
    let hello = r#"{"hello":1,"app":"test","last":0}"#;
    let (mut other, first) = Client::hello(&ms, &id, hello);
    assert!(first.join("\n").contains(receipt));
    let line = format!("{{ printf '%s\\n' '{hello}' '{{\"key\":\"k1\",\"do\":\"answer\",\"ask\":\"{receipt}\",\"answers\":{{\"q1\":[\"Red\"]}}}}'; sleep 2; }} | moonship chat connect {id} | grep -o '\"re\":\"k1\",\"error\":\"[^\"]*'; echo over; sleep 300");
    let elsewhere = ms.open(&["sh", "-c", &line]);
    ms.wait_for_screen(&elsewhere, |rows| rows.contains(&"over"));
    assert!(ms.ok(&["read", &elsewhere]).replace('\n', "").contains("may read, send and stop"));
    assert!(client.ask(&format!(r#"{{"do":"answer","ask":"{receipt}","answers":{{"q1":["  "]}}}}"#)).contains("Write an answer."));

    let answered = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{receipt}","answers":{{"q1":["Blue"]}}}}"#)).join("\n");
    for wanted in [r#""ok":true"#, r#""title":"Claude Code asks: Which colour?""#, r#""answers":{"q1":["Blue"]}"#] {
        assert!(answered.contains(wanted), "{wanted}: {answered}");
    }
    // The first answer counts.
    assert!(other.ask(&format!(r#"{{"do":"answer","ask":"{receipt}","answers":{{"q1":["Red"]}}}}"#)).contains("answered it already."));
    helpers(&mut client, r#""at":"done","says":"Painted it.""#);
    // What came of it is its next turn, and in the inbox of the agent that
    // began it, as after an answer in the Helper's own chat.
    let inbox = ms.ok(&["inbox", "--parent", &id, "--json"]);
    assert!(inbox.contains("Painted it.") && !inbox.contains(receipt), "{inbox}");
    assert!(listed().contains(r#""read":true"#), "{}", listed());
}

/// The conversation of an agent's own program in its Terminal tells of them
/// too, and one who passes the question over ends what asked it.
#[test]
fn the_chat_over_an_agents_own_program_has_what_its_helpers_ask() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    write_program(&ms.dir.join("bin/codex"), asks_first(CODEX[0], CODEX[1]).as_bytes());
    let id = ms.open(&["claude"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    say(&ms, &id, "begun in the terminal", "answered", 1);
    let receipt = ms.ok(&["ask", "--async", "--parent", &id, "codex", "Paint the door"]);
    let receipt = receipt.trim();
    // Nobody looked at the chat when it was asked: whoever comes later is told.
    assert_eq!(ms.run(&["answer", receipt, "--timeout", "60"]).status.code(), Some(3));
    let (mut client, first) = Client::reach(&ms, &id);
    let mut told = first.join("\n");
    if !told.contains(receipt) {
        told = helpers(&mut client, receipt);
    }
    assert!(told.contains(r#""agent":"codex","name":"Codex","about":"Paint the door","at":"asks","says":"Which colour?""#), "{told}");
    assert!(client.ask(&format!(r#"{{"do":"answer","ask":"{receipt}","answers":{{}}}}"#)).contains(r#""ok":true"#));
    helpers(&mut client, r#""at":"stopped""#);
    let ended = ms.run(&["answer", receipt, "--json", "--timeout", "60"]);
    assert!(String::from_utf8_lossy(&ended.stdout).contains(r#""state":"cancelled""#), "{ended:?}");
    // Its Terminal is closed: nothing is told of it any more.
    let helper = ms.ok(&["layout"]).lines().find_map(|line| line.strip_prefix("helper ")?.split(' ').next().map(str::to_owned)).unwrap();
    ms.ok(&["close", &helper]);
    client.until(|line| line.contains(r#""helpers":null"#) || line.contains(r#""state":{"#) && !line.contains(r#""helpers":"#));
}

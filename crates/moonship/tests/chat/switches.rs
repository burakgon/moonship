//! What Claude Code guesses the person says next, and its switches for Fast
//! Mode and Ultracode, in a chat of our own.
use super::claude::{STAND_IN, log, logged, quiet, send};
use super::*;

/// A chat with a stand-in that has `files` in its home, and its first lines.
fn chat(files: &[(&str, &str)]) -> (Moonship, String, Client) {
    let ms = agents();
    for (name, words) in files {
        std::fs::write(ms.dir.join("home").join(name), words).unwrap();
    }
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let id = ms.open(&["chat:claude"]);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    if !first.iter().any(|l| l.contains(r#""id":"model""#)) {
        client.until(|l| l.contains(r#""id":"model""#));
    }
    (ms, id, client)
}

/// It stands there once the turn is over, for whoever opens the chat too, and
/// goes with the next word.
#[test]
fn what_claude_guesses_comes_next_is_told_until_something_is_said() {
    let (ms, id, mut client) = chat(&[("guess", "run the tests")]);
    let proposes = |line: &str| line.contains(r#""proposes":"run the tests""#);
    send(&mut client, "hello there");
    client.until(proposes);
    let (_, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    assert!(first.iter().any(|line| proposes(line)), "{first:#?}");
    // No turn shows the one before.
    let sent = client.ask_lines(r#"{"do":"send","text":"slow and more","when":"now"}"#);
    let rest = client.until(proposes);
    let lines: Vec<&String> = sent.iter().chain(&rest).filter(|line| line.contains(r#""phase":"#)).collect();
    let (last, before) = lines.split_last().unwrap();
    assert!(proposes(last) && !before.is_empty() && before.iter().all(|line| !line.contains("proposes")), "{lines:#?}");
    assert_eq!(log(&ms).matches(r#""promptSuggestions":true"#).count(), 1, "{}", log(&ms));
}

/// Chosen in the chat they hold for its conversation, also for the program
/// that begins after the chat's own ended; where Claude Code has none of them
/// none is offered.
#[test]
fn fast_mode_and_ultracode_are_switched_for_one_conversation() {
    let (ms, _, mut client) = chat(&[("switches", "")]);
    let turned = |fast: &str, ultracode: &str| {
        let is = |id: &str, on: &str| format!(r#"{{"id":"{id}","name":"{}","value":"{on}""#, if id == "fast" { "Fast Mode" } else { "Ultracode" });
        let (fast, ultracode) = (is("fast", fast), is("ultracode", ultracode));
        move |line: &str| line.contains(&fast) && line.contains(&ultracode)
    };
    send(&mut client, "hello there");
    quiet(&mut client);
    let mut lines = Vec::new();
    for id in ["fast", "ultracode"] {
        lines.extend(client.ask_lines(&format!(r#"{{"do":"option","id":"{id}","value":"on"}}"#)));
        assert!(lines.last().unwrap().contains(r#""ok":true"#), "{lines:#?}");
    }
    client.told(&lines, turned("on", "on"));
    logged(&ms, r#"control apply_flag_settings {"settings":{"ultracode":true},"subtype":"apply_flag_settings"}"#);
    assert_eq!(log(&ms).matches(r#"control apply_flag_settings {"settings":{"fastMode":true},"subtype":"apply_flag_settings"}"#).count(), 1, "{}", log(&ms));
    // A model without Fast Mode.
    let lines = client.ask_lines(r#"{"do":"option","id":"model","value":"haiku"}"#);
    let haiku = |line: &str| line.contains(r#""id":"model","name":"Model","value":"haiku""#);
    let shown = client.told(&lines, haiku);
    assert!(lines.iter().chain(&shown).rfind(|line| haiku(line)).is_some_and(|line| !line.contains(r#""id":"fast""#)), "{lines:#?} {shown:#?}");
    // Its program ends: the next begins with what was chosen.
    send(&mut client, "wait and then gone");
    logged(&ms, "turn wait and then gone");
    let pid = log(&ms).lines().rev().find_map(|line| line.strip_prefix("pid ")).unwrap().to_owned();
    assert!(Command::new("kill").args(["-9", &pid]).status().unwrap().success());
    client.until(|line| line.contains("ended unexpectedly"));
    send(&mut client, "and now");
    logged(&ms, "turn and now");
    let both = r#"control apply_flag_settings {"settings":{"fastMode":true,"ultracode":true},"subtype":"apply_flag_settings"}"#;
    assert!(log(&ms).contains(both), "{}", log(&ms));
    // One that has none of them.
    let (_other, _, mut client) = chat(&[]);
    send(&mut client, "hello there");
    let told = quiet(&mut client);
    assert!(!told.contains(r#""id":"fast""#) && !told.contains(r#""id":"ultracode""#), "{told}");
}

/// Codex names the speed; chosen before anything was said it is taken as the
/// conversation begins, and it stays no choice of a model that has none.
#[test]
fn codex_answers_faster_where_its_model_can() {
    let ms = agents();
    own::stand_in(&ms);
    std::fs::write(ms.dir.join("home/switches"), "").unwrap();
    let (_, mut client, first) = own::chat(&ms, &[]);
    let fast = |on: &str| format!(r#"{{"id":"fast","name":"Fast Mode","value":"{on}""#);
    client.told(&first, |line| line.contains(&fast("off")));
    let turned = client.ask_lines(r#"{"do":"option","id":"fast","value":"on"}"#);
    client.told(&turned, |line| line.contains(&fast("on")));
    send(&mut client, "hello codex");
    client.until(|line| line.contains("You said: hello codex"));
    own::logs(&ms, "serviceTier=priority");
    let turned = client.ask_lines(r#"{"do":"option","id":"fast","value":"off"}"#);
    client.told(&turned, |line| line.contains(&fast("off")));
    own::logs(&ms, "serviceTier=default");
    client.ask(r#"{"do":"option","id":"fast","value":"on"}"#);
    let chosen = client.ask_lines(r#"{"do":"option","id":"model","value":"gpt-6-mini"}"#);
    let shown = client.told(&chosen, |line| line.contains(r#""shown":"GPT-6-Mini""#));
    assert!(!shown.last().unwrap_or(chosen.last().unwrap()).contains(r#""id":"fast""#), "{shown:?}");
    own::logs(&ms, "model=gpt-6-mini");
    let log = std::fs::read_to_string(ms.dir.join("home/codex.log")).unwrap();
    assert!(log.lines().any(|line| line.contains("model=gpt-6-mini") && line.contains("serviceTier=default")), "{log}");
}

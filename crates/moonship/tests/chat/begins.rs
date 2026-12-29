//! What an agent may do unasked as a chat with it begins: what its profile
//! says, for every agent that is told it, until another is chosen there. And
//! a profile that is told it from a chat.
use super::claude::{STAND_IN, logged, quiet, send};
use super::*;

/// The accounts of the computer, as its file says them.
fn accounts(ms: &Moonship, text: &str) -> std::path::PathBuf {
    let file = ms.dir.join("config/profiles");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, text).unwrap();
    file
}

/// A new chat with `agent`, once it told its modes, and all it told until then.
fn begun(ms: &Moonship, agent: &str) -> (String, Client, Vec<String>) {
    let id = ms.open(&[agent]);
    let (mut client, mut said) = Client::hello(ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    said.extend(client.told(&said, |l| l.contains(r#""begins":"#)));
    (id, client, said)
}

/// Its choice of the mode, as it told it last.
fn mode(said: &[String]) -> String {
    let line = said.iter().rfind(|l| l.contains(r#""id":"mode""#)).unwrap_or_else(|| panic!("no mode: {said:?}"));
    line[line.rfind(r#"{"id":"mode""#).unwrap()..].to_owned()
}

fn starts(ms: &Moonship) -> Vec<String> {
    super::claude::log(ms).lines().filter_map(|l| l.strip_prefix("argv ")).map(str::to_owned).collect()
}

/// As the owner has it, 29 December 2026: "Dangerously skip permissions" in
/// the profile, and chats that asked before each edit after their first plan.
#[test]
fn a_chat_with_claude_begins_in_its_profiles_mode_goes_back_to_it_after_a_plan_and_can_tell_its_profile_another() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let file = accounts(&ms, "[claude]\narguments = --chrome --dangerously-skip-permissions\n");
    let (id, mut client, said) = begun(&ms, "chat:claude");
    let told = mode(&said);
    assert!(told.contains(r#""value":"bypassPermissions","shown":"Full Access""#) && told.contains(r#""begins":{"access":"full","of":"Claude Code"}"#), "{told}");
    send(&mut client, "hello there");
    quiet(&mut client);
    let start = starts(&ms).pop().unwrap();
    // As its mode: the flag alone would stand over every other chosen here.
    assert!(start.starts_with("--chrome -p ") && start.contains(" --permission-mode bypassPermissions ") && !start.contains(" --dangerously-skip-permissions"), "{start}");
    // An agreed plan leads back to it.
    let plans = client.ask_lines(r#"{"do":"option","id":"mode","value":"plan"}"#);
    client.told(&plans, |l| l.contains(r#""before":"bypassPermissions""#));
    send(&mut client, "plan it");
    let card = card_id(&client.until(|l| l.contains(r#""kind":"ask""#)).join("\n"));
    client.ask(&format!(r#"{{"do":"answer","ask":"{card}","choice":"allow"}}"#));
    let log = logged(&ms, r#""toolUseID":"toolu_p""#);
    let back = log.rfind(r#""mode":"bypassPermissions""#).unwrap_or_else(|| panic!("not back in it: {log}"));
    assert!(log.rfind(r#""mode":"plan""#).unwrap() < back && !log.contains(r#""mode":"default""#), "{log}");
    quiet(&mut client);
    // New ones begin as it is told here; this one stays as it is.
    let mut said = client.ask_lines(r#"{"do":"begins","access":"edits"}"#);
    assert!(said.last().unwrap().contains(r#""ok":true"#), "{said:?}");
    said.extend(client.told(&said, |l| l.contains(r#""begins":{"access":"edits""#)));
    assert!(mode(&said).contains(r#""value":"bypassPermissions""#), "{said:?}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "[claude]\narguments = --permission-mode acceptEdits --chrome\n");
    let (.., said) = begun(&ms, "chat:claude");
    assert!(mode(&said).contains(r#""value":"acceptEdits","shown":"Accept Edits""#), "{said:?}");
    let refused = client.ask(r#"{"do":"begins","access":"all"}"#);
    assert!(refused.contains("one of ask, edits, auto, full"), "{refused}");
    // What is chosen here stands over the profile in a Terminal, too.
    ms.ok(&["profiles", "set", "claude", "access", "full"]);
    assert!(ms.ok(&["profiles", "--json"]).contains(r#""access":"full""#));
    client.ask(r#"{"do":"option","id":"mode","value":"acceptEdits"}"#);
    ms.ok(&["chat", "form", &id, "terminal"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    let there = starts(&ms).into_iter().rfind(|line| !line.contains("-p ")).unwrap();
    assert!(there.contains("--permission-mode acceptEdits") && !there.contains(" --dangerously-skip-permissions") && !there.starts_with("--dangerously"), "{there}");
}

#[test]
fn a_new_conversation_with_codex_has_what_its_profile_says_and_goes_on_with_what_it_has_after_a_clear() {
    let ms = agents();
    super::own::stand_in(&ms);
    accounts(&ms, "[codex]\narguments = --search -a never -s danger-full-access\n");
    let (_, mut client, said) = begun(&ms, "chat:codex");
    let told = mode(&said);
    assert!(told.contains(r#""value":"full","shown":"Full Access""#) && told.contains(r#""begins":{"access":"full","of":"Codex"}"#), "{told}");
    let turns = || super::own::log(&ms).lines().filter(|line| line.starts_with("turn/start ")).map(str::to_owned).collect::<Vec<_>>();
    let full = |turn: &str| turn.contains("approvalPolicy=never") && turn.contains(r#"sandboxPolicy={"type":"dangerFullAccess"}"#);
    send(&mut client, "hello there");
    super::joined::turn(&mut client, "done");
    assert!(full(&turns()[0]), "{:?}", turns());
    // Chosen here, it holds for the conversation, and for the one that is
    // begun in its place.
    client.ask(r#"{"do":"option","id":"mode","value":"edits"}"#);
    send(&mut client, "go on");
    super::joined::turn(&mut client, "done");
    assert!(client.ask(r#"{"do":"clear"}"#).contains(r#""ok":true"#));
    send(&mut client, "anew");
    super::joined::turn(&mut client, "done");
    let turns = turns();
    assert!(turns.len() == 3 && !full(&turns[1]) && !full(&turns[2]) && turns[2].contains(r#""type":"workspaceWrite""#), "{turns:?}");
}

#[test]
fn a_chat_with_antigravity_is_put_into_its_profiles_mode_and_into_one_chosen_there() {
    let ms = agents();
    write_program(&ms.dir.join("bin/agy"), include_str!("acp.pl").as_bytes());
    let file = accounts(&ms, "[agy]\narguments = --mode accept-edits\n");
    let (_, mut client, mut said) = begun(&ms, "chat:antigravity");
    said.extend(client.told(&said, |l| l.contains(r#""value":"accept-edits""#)));
    let told = mode(&said);
    assert!(told.contains(r#""shown":"Accept Edits""#) && told.contains(r#""begins":{"access":"edits","of":"Antigravity"}"#), "{told}");
    send(&mut client, "hello");
    quiet(&mut client);
    let modes = || std::fs::read_to_string(ms.dir.join("home/acp.log")).unwrap().lines().filter_map(|l| l.strip_prefix("mode ")).map(str::to_owned).collect::<Vec<_>>();
    assert_eq!(modes(), ["accept-edits"]);
    // It asks where it is told nothing.
    assert!(client.ask(r#"{"do":"begins","access":"ask"}"#).contains(r#""ok":true"#));
    assert_eq!(std::fs::read_to_string(&file).unwrap().trim(), "[agy]");
    let (.., said) = begun(&ms, "chat:antigravity");
    assert!(mode(&said).contains(r#""value":"default""#) && mode(&said).contains(r#""begins":{"access":"ask""#), "{said:?}");
}

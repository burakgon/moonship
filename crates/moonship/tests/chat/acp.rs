//! A chat with an ACP agent, Antigravity's `agy acp`, through a stand-in that
//! speaks the protocol as agy did on this Mac (`acp.pl`).
use super::claude::{quiet, send};
use super::survives::{wait, wanted};
use super::*;

pub(super) fn acp_chat() -> (Moonship, Client) {
    let ms = agents();
    write_program(&ms.dir.join("bin/agy"), include_str!("acp.pl").as_bytes());
    let exe = ms.dir.join("moonship");
    let id = ms.open(&[exe.to_str().unwrap(), "chat", "--agent", "antigravity"]);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    if !first.iter().any(|l| l.contains(r#""id":"mode""#)) {
        client.until(|l| l.contains(r#""id":"mode""#));
    }
    (ms, client)
}

/// A chat with `agent`, one of those that are chats by ACP alone, and its
/// Terminal.
fn spoken_chat(agent: &str) -> (Moonship, String, Client) {
    let ms = agents();
    write_program(&ms.dir.join("bin").join(agent), include_str!("acp.pl").as_bytes());
    // Its own record of trusted folders is not read: Moonship's yes stands.
    let kept = ms.dir.join("home/.local/state/moonship");
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(kept.join("trusted"), format!("{}\n", ms.dir.join("folder").canonicalize().unwrap().display())).unwrap();
    let exe = ms.dir.join("moonship");
    let id = ms.open(&[exe.to_str().unwrap(), "chat", "--agent", agent]);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    if !first.iter().any(|l| l.contains(r#""id":"mode""#)) {
        client.until(|l| l.contains(r#""id":"mode""#));
    }
    (ms, id, client)
}

fn log(ms: &Moonship) -> String {
    std::fs::read_to_string(ms.dir.join("home/acp.log")).unwrap_or_default()
}

/// Qwen Code and Kimi Code give their plan with the question, Gemini CLI
/// only where it is kept: it stands whole in the conversation, over a card
/// with the agent's own answers. What is said with a no, and with a yes, is
/// the next message.
#[test]
fn a_plan_of_an_acp_agent_stands_whole_over_its_card_and_what_is_said_of_it_goes_after_the_answer() {
    let plan = "# Retries\n\n- Only on 5xx\n- Five at most";
    for (agent, yes, no) in [("qwen", "restore_previous", "cancel"), ("kimi", "plan_approve", "plan_revise"), ("gemini", "proceed_once", "cancel")] {
        let (ms, _, mut client) = spoken_chat(agent);
        std::fs::create_dir_all(ms.dir.join("home/plans")).unwrap();
        std::fs::write(ms.dir.join("home/plans/plan.md"), format!("{plan}\n")).unwrap();
        let mut plans = Vec::new();
        for (choice, words) in [(no, "Four at most"), (yes, "And log each")] {
            send(&mut client, &format!("plan {plan}"));
            let told = client.until(|l| l.contains(r#""kind":"ask""#)).join("\n");
            // In this order: the plan, then the question about it.
            let (before, card) = told.rsplit_once(r#"{"id":"ask-"#).unwrap();
            let at = before.rfind(r#"{"id":"planned-"#).unwrap_or_else(|| panic!("{agent}: no plan before its card: {told}"));
            let id = field(&before[at..], "id").unwrap();
            assert!(before[at..].contains(&format!(r#""text":"{}","plan":true"#, plan.replace('\n', "\\n"))), "{agent}: {told}");
            assert!(card.contains(r#""title":"Start on this plan?""#) && card.contains(&format!(r#""plan":"{id}""#)) && card.contains(r#"call_p""#), "{agent}: {card}");
            assert!(!card.contains(r#""code""#) && !card.contains(r#""what""#) && !card.contains("partial"), "{agent}: {card}");
            assert!(card.contains(&format!(r#"{{"id":"{yes}","name":""#)) && card.contains(&format!(r#"{{"id":"{no}","name":""#)), "{agent}: {card}");
            let ask = format!("ask-{}", card.split('"').next().unwrap());
            client.ask(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"{choice}","words":"{words}"}}"#));
            let rest = client.until(|l| l.contains(&format!("You said: {words}"))).join("\n");
            assert!(rest.contains(r#""end":"done""#), "{agent}: {rest}");
            quiet(&mut client);
            assert!(log(&ms).contains(&format!(r#""optionId":"{choice}""#)), "{agent}: {}", log(&ms));
            assert_eq!(log(&ms).matches(&format!("prompt {words}")).count(), 1, "{agent}: {}", log(&ms));
            plans.push(id);
        }
        // The next plan is one of its own, beside the first.
        assert_ne!(plans[0], plans[1]);
    }
}

/// A plan file that cannot be shown: the card says where it is, and that
/// this is all there is.
#[test]
fn a_plan_that_cannot_be_read_leaves_its_question_with_the_way_to_it() {
    let (ms, _, mut client) = spoken_chat("gemini");
    let file = ms.dir.join("home/plans/plan.md");
    for made in [None, Some(256 * 1024 + 1)] {
        if let Some(bytes) = made {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, "a".repeat(bytes)).unwrap();
        }
        send(&mut client, "plan it");
        let told = client.until(|l| l.contains(r#""kind":"ask""#)).join("\n");
        // No plan stands there, and the card names none; the modes of a state told meanwhile have one called so.
        assert!(!told.contains("planned-") && !told.contains(r#""plan":""#), "{told}");
        assert!(told.contains(r#""title":"Start on this plan?""#) && told.contains(&format!(r#""what":"{}""#, file.display())) && told.contains(r#""partial":"The agent does not say more.""#), "{told}");
        client.ask(&format!(r#"{{"do":"answer","ask":"ask-{}","choice":"proceed_once"}}"#, told.rsplit_once(r#"{"id":"ask-"#).unwrap().1.split('"').next().unwrap()));
        quiet(&mut client);
    }
}

#[test]
fn an_acp_agent_streams_asks_in_its_own_words_and_a_stop_cancels_every_request_left_open() {
    let (ms, mut client) = acp_chat();
    let id = send(&mut client, "hello agy");
    let turn = quiet(&mut client);
    assert!(turn.contains(&format!(r#""id":"{id}""#)) && turn.contains(r#""state":"sent""#), "{turn}");
    assert!(turn.contains(r#""kind":"thought""#) && turn.contains(r#""text":"You said: hello agy""#) && turn.contains(r#""end":"done""#), "{turn}");
    assert!(turn.contains(r#""name":"Accept Edits","about":"Accept edits","access":"edits""#), "{turn}");
    // The command itself, the agent's own answers, their ids unchanged.
    send(&mut client, "approve the bench");
    let card = client.until(|l| l.contains(r#""kind":"ask""#)).pop().unwrap();
    assert!(card.contains(r#""code":"cargo bench""#) && card.contains(r#""why":"Measure it""#), "{card}");
    assert!(card.contains(r#"{"id":"allow","name":"Allow","main":true}"#) && card.contains(r#"{"id":"deny","name":"Deny","no":true}"#), "{card}");
    let ask = card_id(&card);
    client.ask(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"allow"}}"#));
    let turn = quiet(&mut client);
    assert!(log(&ms).contains(r#"answer {"outcome":{"optionId":"allow","outcome":"selected"}}"#), "{}", log(&ms));
    assert!(turn.contains(r#""title":"Ran""#) && turn.contains("bench ok"), "{turn}");
    assert!(turn.contains(r#""diff":"--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,1 +1,2 @@\n-a\n+b\n+c\n""#), "{turn}");
    // Whole: what the agent gives of a card goes as it is, and where it
    // names a command only in a title, the card says that is all.
    assert!(!card.contains("partial"), "{card}");
    send(&mut client, "titled");
    let titled = client.until(|l| l.contains(r#""kind":"ask""#)).pop().unwrap();
    assert!(titled.contains(r#""code":"cargo bench --quick""#) && titled.contains(r#""partial":"The agent does not say more.""#), "{titled}");
    client.ask(&format!(r#"{{"do":"answer","ask":"{}","choice":"deny"}}"#, card_id(&titled)));
    quiet(&mut client);
    send(&mut client, "edits");
    let edits = client.until(|l| l.contains(r#""kind":"ask""#)).pop().unwrap();
    assert!(edits.contains(r#""code":"--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,1 +1,1 @@\n-a\n+b\n""#) && !edits.contains("partial"), "{edits}");
    assert!(edits.contains(r#""diff":"--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,1 +1,1 @@\n-a\n+b\n""#) && edits.contains(r#""step":"call_e""#), "{edits}");
    // It has no way to take words with an answer: they are the next message.
    client.ask(&format!(r#"{{"do":"answer","ask":"{}","choice":"deny","words":"Leave a.rs alone"}}"#, card_id(&edits)));
    client.until(|l| l.contains("You said: Leave a.rs alone"));
    quiet(&mut client);
    // A stop while a card waits: the card is answered cancelled, the turn
    // ends when the agent says so.
    send(&mut client, "wait for it");
    client.until(|l| l.contains(r#""kind":"ask""#));
    let stopped = client.ask_lines(r#"{"do":"stop"}"#).join("\n") + &quiet(&mut client);
    assert!(stopped.contains(r#""state":"gone""#) && stopped.contains(r#""end":"stopped""#), "{stopped}");
    assert!(log(&ms).contains("outcome cancelled"), "{}", log(&ms));
}

#[test]
fn a_lost_acp_agent_is_said_and_its_message_is_unsure() {
    let (ms, mut client) = acp_chat();
    let id = send(&mut client, "unsure of it");
    let lost = quiet(&mut client);
    assert!(lost.contains(&format!(r#""id":"{id}","kind":"user""#)) && lost.contains(r#""state":"unsure""#), "{lost}");
    // What it tells of its commands or mode does not say it read a message.
    client.ask(r#"{"do":"go"}"#);
    let told = send(&mut client, "commands then gone");
    let lost = quiet(&mut client);
    assert!(lost.contains(&format!(r#""id":"{told}","kind":"user""#)) && lost.contains(r#""state":"unsure""#) && !lost.contains(r#""state":"sent""#), "{lost}");
    assert!(lost.contains("Antigravity ended unexpectedly (exit status 4)") && lost.contains(r#""end":"failed""#), "{lost}");
    client.ask(r#"{"do":"go"}"#);
    send(&mut client, "after that");
    let back = quiet(&mut client);
    assert!(back.contains("You said: after that"), "{back}");
    assert!(log(&ms).contains("session session/resume"), "{}", log(&ms));
}

/// Gemini CLI, whose own records are not read: what was said in a chat had
/// here is found in Moonship's journal of it once its tab is gone, and the
/// chat opens again as itself.
#[test]
fn a_chat_whose_tab_is_gone_is_found_by_its_words_and_goes_on_where_it_was() {
    let (ms, id, mut client) = spoken_chat("gemini");
    send(&mut client, "hello jitter");
    quiet(&mut client);
    let begun = log(&ms).lines().find_map(|line| line.strip_prefix("session session/new ").map(str::to_owned)).unwrap();
    // Open here, it is found with the tab it is in.
    let search = || ms.ok(&["projects", "conversations", "--with", "jitter"]);
    assert!(search().contains(&format!(r#""terminal":{id}"#)), "{}", search());
    drop(client);
    ms.ok(&["close", &id]);
    let end = patience();
    while search().contains(r#""running":true"#) {
        assert!(Instant::now() < end, "{}", search());
        std::thread::sleep(Duration::from_millis(20));
    }
    let found = search();
    assert!(found.contains(r#""agent":"gemini""#) && found.contains(r#""chat":true,"journal":true,"hits""#) && !found.contains(r#""terminal""#), "{found}");
    assert!(found.contains(r#""you":true,"at":0,"line":"hello jitter""#) && found.contains(r#""you":false,"at":1,"line":"You said: hello jitter""#), "{found}");
    let chat = field(&found, "id").unwrap();
    // To be read: its agent is not started for that.
    let starts = || log(&ms).lines().filter(|line| line.starts_with("argv")).count();
    let before = starts();
    let again = ms.ok(&["projects", "resume", "gemini", &chat]);
    let again = number(&again, "terminal").unwrap().to_string();
    let (mut client, told) = Client::reach(&ms, &again);
    let told = told.join("\n");
    assert!(told.contains(&chat) && told.contains(r#""text":"hello jitter""#) && told.contains(r#""text":"You said: hello jitter""#), "{told}");
    assert_eq!(starts(), before);
    // The next message goes on in the conversation it was.
    send(&mut client, "and now");
    let turn = quiet(&mut client);
    assert!(turn.contains(r#""text":"You said: and now""#), "{turn}");
    assert!(log(&ms).contains(&format!("session session/resume {begun}")), "{}", log(&ms));
    // A scheduled task goes on in it as in any other, closed or open.
    drop(client);
    ms.ok(&["close", &again]);
    let made = ms.ok(&["tasks", "add", "Nightly", "--when", "daily 03:00", "--words", "once more", "--conversation", "gemini", &chat]);
    let run = super::tasks::run_now(&ms, &field(&made, "id").unwrap());
    assert!(run.contains(r#""end":"done""#), "{run}");
    assert!(search().contains(r#""terminal":"#), "{}", search());
}

/// A computer that is only starting takes seconds for the program of a chat,
/// which was open there or opens now. A phone that came in that time was told
/// that there is no chat.
#[test]
fn a_chat_that_only_begins_is_waited_for_by_whoever_comes() {
    let ms = agents();
    write_program(&ms.dir.join("bin/gemini"), include_str!("acp.pl").as_bytes());
    ms.ok(&["layout"]);
    let built = std::path::Path::new(env!("CARGO_BIN_EXE_moonship"));
    ms.install(format!("#!/bin/sh\nif [ \"$1\" = chat ]; then echo >> \"$HOME/begins\"; sleep 2; fi\nexec '{}' \"$@\"\n", built.display()).as_bytes());
    let out = ms.build_command(&["open", "--", "chat:gemini"]).output().unwrap();
    let id = String::from_utf8(out.stdout).unwrap();
    let reads = |id: &str| {
        let (_client, first) = Client::reach_from(&ms, built, id.trim());
        assert!(first.iter().any(|line| line.contains(r#""agent":"gemini""#)), "{first:?}");
    };
    reads(&id);
    assert_eq!(std::fs::read_to_string(ms.dir.join("home/begins")).unwrap(), "\n");
    // And after a restart, where all of them come back at once: this one waits
    // for its conversation, which the program before it has for a while yet.
    wait("its tab to be kept", || wanted(std::fs::read(ms.dir.join("state/restore")).is_ok_and(|kept| String::from_utf8_lossy(&kept).contains("--open")), String::new));
    ms.reboot();
    let mut kept = std::fs::read_dir(ms.dir.join("home/.local/state/moonship/chats")).unwrap().map(|one| one.unwrap().path());
    let held = std::fs::File::open(kept.find(|path| path.extension().is_some_and(|end| end == "jsonl")).unwrap()).unwrap();
    wait("its program to be gone", || wanted(held.try_lock().is_ok(), String::new));
    let again = ms.ok(&["restore"]);
    let goes = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(2));
        drop(held);
    });
    reads(&again);
    goes.join().unwrap();
}

/// A chat whose profile was removed is there to be read, says which one is gone
/// and sends nothing to another account, also after a restart. What was
/// written meanwhile goes once the profile is there again and a person says so,
/// or to another agent of their choice.
#[test]
fn a_chat_whose_profile_was_removed_can_be_read_and_sends_nothing_until_that_is_there_again() {
    let ms = agents();
    let stand_in = include_str!("acp.pl").replace("logged('prompt', $text);", "logged('prompt', $text, $ENV{WHOSE} // 'default');");
    write_program(&ms.dir.join("bin/gemini"), stand_in.as_bytes());
    let kept = ms.dir.join("home/.local/state/moonship");
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(kept.join("trusted"), format!("{}\n", ms.dir.join("folder").canonicalize().unwrap().display())).unwrap();
    // Whole at once, as the App makes one: a chat that waits for it looks every
    // two seconds, and begins with what it finds then.
    let work = || assert_eq!(ms.ok(&["profiles", "add", "gemini", "Work", "environment", "WHOSE=work"]), "gemini@work\n");
    let prompts = || log(&ms).lines().filter_map(|line| line.strip_prefix("prompt ").map(str::to_owned)).collect::<Vec<_>>();
    work();
    let id = ms.open(&["chat:gemini@work"]);
    let (mut client, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    send(&mut client, "first");
    quiet(&mut client);
    assert_eq!(prompts(), ["first work"]);
    drop(client);
    ms.ok(&["close", &id]);
    let list = || ms.ok(&["projects", "conversations", "--with", "first"]);
    wait("its program to be gone", || {
        let list = list();
        wanted(!list.contains(r#""running":true"#), || list)
    });
    let found = list();
    assert!(found.contains("gemini@work"), "{found}");
    let chat = field(&found, "id").unwrap();
    ms.ok(&["profiles", "remove", "gemini@work"]);
    let again = number(&ms.ok(&["projects", "resume", "gemini", &chat]), "terminal").unwrap().to_string();
    // It is there to be read, and says which profile is gone.
    let reads = |first: &[String]| {
        let first = first.join("\n");
        assert!(first.contains(r#""text":"You said: first""#), "{first}");
        assert!(first.contains(r#""text":"Its profile gemini@work was removed. Nothing is sent until it is there again, or until you continue with another agent.""#), "{first}");
        assert!(first.contains(r#""id":"other-account""#), "{first}");
        first
    };
    let (mut client, first) = Client::reach(&ms, &again);
    reads(&first);
    let sent = client.ask_lines(r#"{"do":"send","text":"second","when":"now"}"#).join("\n");
    assert!(sent.contains(r#""state":"waiting""#) && sent.contains(r#""held":"They wait until its profile gemini@work is there again.""#), "{sent}");
    let now = client.ask(&format!(r#"{{"do":"now","id":"{}"}}"#, field(sent.lines().last().unwrap(), "id").unwrap()));
    assert!(now.contains(r#""error":"Its profile gemini@work was removed.""#), "{now}");
    // Nor does it after a restart of the computer.
    wait("its tab to be kept", || wanted(std::fs::read(ms.dir.join("state/restore")).is_ok_and(|kept| String::from_utf8_lossy(&kept).contains(&chat)), String::new));
    drop(client);
    ms.reboot();
    // One of before did not say which profile it goes through, and does from
    // then on.
    let journal = kept.join(format!("chats/{chat}.jsonl"));
    let said = std::fs::read_to_string(&journal).unwrap();
    std::fs::write(&journal, said.replacen(r#","through":"gemini@work""#, "", 1)).unwrap();
    let again = ms.ok(&["restore"]).trim().to_owned();
    let (mut client, first) = Client::reach(&ms, &again);
    let first = reads(&first);
    assert!(said.contains(r#","through":"gemini@work""#) && std::fs::read_to_string(&journal).unwrap().contains(r#"{"through":"gemini@work"}"#), "{said}");
    assert!(first.contains(r#""held":"They wait until its profile gemini@work is there again.""#), "{first}");
    client.ask(r#"{"do":"go"}"#);
    client.ask(r#"{"do":"draft","text":"Something else"}"#);
    assert_eq!(prompts(), ["first work"]);
    // Once it is there again the chat goes on through it.
    work();
    // It starts itself anew for that, which ends its connections.
    wait("the chat to have its profile again", || {
        let first = Client::greets(&ms, &again, r#"{"hello":1,"app":"test","last":40}"#).unwrap_or_default();
        wanted(!first.is_empty() && !first.iter().any(|line| line.contains("was removed")), || first.join("\n"))
    });
    let (mut client, _) = Client::reach(&ms, &again);
    client.ask(r#"{"do":"go"}"#);
    client.until(|line| line.contains(r#""text":"You said: second""#));
    assert_eq!(prompts(), ["first work", "second work"]);
}

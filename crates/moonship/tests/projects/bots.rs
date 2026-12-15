use super::*;

#[test]
fn saving_a_named_bot_keeps_its_instructions_private_to_the_host_and_does_not_start_it() {
    let host = Host::new();
    host.install(".config/moonship/agents/local", "#!/bin/sh\necho unexpected > \"$HOME/ran\"\n");
    let list = host.ok(&["projects", "add", host.0.to_str().unwrap()]);
    let workspace = field(&list, "id");
    for (name, agent, instructions) in [
        ("", "local", "Ask"),
        ("Scout", "outside", "Ask"),
        ("Scout", "../local", "Ask"),
        ("Scout", "local", " "),
        ("Bad\nname", "local", "Ask"),
    ] {
        host.fails(&["projects", "bot-add", workspace, name, agent, instructions]);
    }
    let saved = host.ok(&["projects", "bot-add", workspace, "Scout", "local", "Check \"Orbit\".\nGive advice."]);
    let id = bot_id(&saved);
    let revision = field(&saved, "revision");
    assert_ne!(id, workspace);
    let expected = format!(
        r#""bots":[{{"id":"{id}","name":"Scout","workspace":"{workspace}","agent":"local","instructions":"Check \"Orbit\".\u000aGive advice.","minutes":0,"next":0,"terminal":0,"status":"","revision":"{revision}"}}],"agents":["local"]"#
    );
    assert!(saved.contains(&expected), "{saved}");
    host.fails(&["projects", "forget", workspace]);
    host.ok(&["shutdown"]);
    assert_only_bot_revision_changed(&saved, &host.ok(&["projects", "list"]));
    assert_eq!(host.ok(&["projects", "bot-history", id]), r#"{"version":1,"messages":[]}"#);
    assert_eq!(host.ok(&["layout"]), "");
    assert!(!host.0.join("ran").exists());
}

#[test]
fn running_a_bot_from_a_bridge_opens_the_exact_ask_in_its_saved_folder() {
    let (there, here) = (Host::new(), Host::new());
    let (_, bot) = there.with_bot();
    here.bridge_to(&there);
    let result = here.ok(&["--on", "studio", "projects", "bot-run", &bot, "Which folder?"]);
    assert_eq!(result, r#"{"version":1,"terminal":1}"#);
    there.wait_status("answered");
    let list = there.ok(&["projects", "list"]);
    assert!(list.contains(r#""terminal":1,"status":"answered""#), "{list}");
    assert!(list.contains(r#""terminals":[1]"#), "{list}");
    assert_eq!(here.ok(&["layout"]), "");
    let transcript = here.ok(&["--on", "studio", "projects", "bot-history", &bot]);
    assert_eq!(
        transcript,
        r#"{"version":1,"messages":[{"role":"user","text":"Which folder?"},{"role":"assistant","text":"Reading Orbit in ask mode."}]}"#
    );
    until(|| there.ok(&["read", "1"]).contains("Reading Orbit in ask mode."));
}

#[test]
fn running_again_uses_one_conversation_and_never_overlaps_or_promotes_to_task() {
    let host = Host::new();
    let (_, bot) = host.with_bot();
    host.install(
        ".config/moonship/agents/local",
        r#"#!/bin/sh
set -eu
[ "$MOONSHIP_MODE" = ask ] || exit 1
prompt=$(cat)
case "$prompt" in
    *"Read the local notes."*"First reply."*"Continue"*) echo "Continued in Ask." ;;
    *"Read the local notes."*)
        while [ ! -f "$HOME/ready" ]; do sleep 0.02; done
        echo "First reply."
        ;;
    *) exit 1 ;;
esac
"#,
    );
    let first = host.ok(&["projects", "bot-run", &bot, ""]);
    host.wait_status("running");
    assert_eq!(
        host.ok(&["projects", "bot-history", &bot]),
        r#"{"version":1,"messages":[{"role":"user","text":"Read the local notes."}]}"#
    );
    host.fails(&["projects", "bot-run", &bot, "An overlapping turn"]);
    std::fs::write(host.0.join("ready"), "").unwrap();
    host.wait_status("answered");
    assert_eq!(host.ok(&["projects", "bot-run", &bot, "Continue"]), first);
    host.wait_status("answered");
    assert!(host.ok(&["projects", "bot-history", &bot]).contains("Continued in Ask."));
    host.ok(&["write", "1", "\tContinue from the Terminal\r"]);
    until(|| host.ok(&["projects", "bot-history", &bot]).matches("Continued in Ask.").count() == 2);
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 1);
}

#[test]
fn a_bot_can_ask_for_input_and_only_a_reply_continues_the_turn() {
    let host = Host::new();
    let bot = clarifying_bot(&host);
    let first = host.ok(&["projects", "bot-run", &bot, ""]);
    host.wait_status("needs_input");
    let pending = host.ok(&["projects", "bot-history", &bot]);
    assert!(pending.contains("Which file?"));
    assert!(host.fails(&["projects", "bot-run", &bot, " "]).contains("Reply"));
    assert_eq!(host.ok(&["projects", "bot-history", &bot]), pending);
    assert_eq!(host.ok(&["projects", "bot-run", &bot, "notes.txt"]), first);
    host.wait_status("answered");
    let result = host.ok(&["projects", "bot-history", &bot]);
    assert!(
        result.contains(r#"{"role":"user","text":"notes.txt"},{"role":"assistant","text":"Checked the notes."}"#),
        "{result}"
    );
}

#[test]
fn closing_a_waiting_bot_keeps_the_question_in_its_saved_conversation() {
    let host = Host::new();
    let bot = clarifying_bot(&host);
    host.ok(&["projects", "bot-run", &bot, ""]);
    host.wait_status("needs_input");
    host.ok(&["close", "1"]);
    host.wait_status("cancelled");
    let history = host.ok(&["projects", "bot-history", &bot]);
    assert!(history.contains("Which file?"), "{history}");
    host.ok(&["shutdown"]);
    assert_eq!(host.ok(&["projects", "bot-history", &bot]), history);
}

#[test]
fn restore_does_not_turn_an_ask_bot_into_a_shell_with_the_same_name() {
    let host = Host::new();
    let (workspace, bot) = host.with_bot();
    host.ok(&["projects", "open", &workspace]);
    host.ok(&["projects", "bot-run", &bot, ""]);
    host.wait_status("answered");
    host.ok(&["join", "2", "1", "right"]);
    host.ok(&["focus", "2"]);
    let history = host.ok(&["projects", "bot-history", &bot]);
    let layout = host.ok(&["layout"]);
    host.ok(&["handoff"]);
    assert_eq!(host.ok(&["layout"]), layout);
    host.ok(&["shutdown"]);
    assert_eq!(host.ok(&["restore"]), "1");
    let restored = host.ok(&["projects", "list"]);
    assert!(restored.contains(r#""terminals":[1]"#));
    assert!(restored.contains(r#""terminal":0,"status":"answered""#));
    assert_eq!(host.ok(&["projects", "bot-history", &bot]), history);
    assert_eq!(host.ok(&["projects", "bot-run", &bot, "Continue"]), r#"{"version":1,"terminal":2}"#);
    host.wait_status("answered");
}

#[test]
fn editing_pauses_a_schedule_and_keeps_the_same_agents_conversation() {
    let host = Host::new();
    let (_, bot) = host.with_bot();
    host.install(
        ".config/moonship/agents/local",
        r#"#!/bin/sh
set -eu
prompt=$(cat)
case "$prompt" in
    *"Old answer."*"Check the list."*"Continue"*) echo "Same conversation." ;;
    *"Read the local notes."*) echo "Old answer." ;;
    *) exit 1 ;;
esac
"#,
    );
    let first = host.ok(&["projects", "bot-run", &bot, ""]);
    host.wait_status("answered");
    let scheduled = host.ok(&["projects", "bot-schedule", &bot, "1440"]);
    assert_eq!(integer(&scheduled, "minutes"), 1440);
    assert!(integer(&scheduled, "next") >= unix_time() + 86_398);
    for invalid in ["1", "59", "3600", "daily", "-1", "0.1"] {
        host.fails(&["projects", "bot-schedule", &bot, invalid]);
    }
    host.fails(&["projects", "bot-edit", &bot, "Renamed", "local", ""]);
    assert_eq!(host.ok(&["projects", "list"]), scheduled);
    let edited = host.ok(&["projects", "bot-edit", &bot, "Renamed", "local", "Check the list."]);
    assert_eq!(bot_id(&edited), bot);
    assert!(
        edited.contains(r#""instructions":"Check the list.","minutes":0,"next":0,"terminal":1,"status":"answered""#)
    );
    assert!(edited.contains(r#""name":"Renamed""#));
    assert_eq!(host.ok(&["projects", "bot-run", &bot, "Continue"]), first);
    host.wait_status("answered");
    assert!(host.ok(&["projects", "bot-history", &bot]).contains("Same conversation."));
    host.ok(&["close", "1"]);
    let retained = host.ok(&["projects", "list"]);
    host.ok(&["shutdown"]);
    assert_only_bot_revision_changed(&retained, &host.ok(&["projects", "list"]));
    let weekly = host.ok(&["projects", "bot-schedule", &bot, "10080"]);
    assert_eq!(integer(&weekly, "minutes"), 10080);
    assert_only_bot_revision_changed(&retained, &host.ok(&["projects", "bot-schedule", &bot, "0"]));
}

#[test]
fn changing_agent_keeps_the_history_private_and_detaches_the_old_ask() {
    let host = Host::new();
    let (_, bot) = host.with_bot();
    let old = host.ok(&["projects", "bot-run", &bot, "Private question. Read the local notes."]);
    host.wait_status("answered");
    let history = host.ok(&["projects", "bot-history", &bot]);
    host.install(
        ".config/moonship/agents/other",
        r#"#!/bin/sh
set -eu
prompt=$(cat)
case "$prompt" in
    *"Private question"*|*"The notes are ready."*) echo "Leaked old question." ;;
    *"Browse headings."*) echo "Other agent." ;;
    *) exit 1 ;;
esac
"#,
    );
    let changed = host.ok(&["projects", "bot-edit", &bot, "Reader", "other", "Browse headings."]);
    assert!(changed.contains(r#""terminal":0,"status":"""#), "{changed}");
    assert_eq!(host.ok(&["projects", "bot-history", &bot]), history);
    let next = host.ok(&["projects", "bot-run", &bot, ""]);
    assert_ne!(old, next);
    host.wait_status("answered");
    let updated = host.ok(&["projects", "bot-history", &bot]);
    assert!(updated.contains("Private question") && updated.contains("Other agent."), "{updated}");
    host.ok(&["write", "1", "This stays separate.\r"]);
    until(|| host.ok(&["read", "1"]).matches("The notes are ready.").count() >= 2);
    assert_eq!(host.ok(&["projects", "bot-history", &bot]), updated);
    host.ok(&["projects", "bot-edit", &bot, "Scout", "local", "Read the local notes."]);
    host.ok(&["handoff"]);
    assert!(host.ok(&["projects", "list"]).contains(r#""terminal":0,"status":"""#));
    assert_eq!(host.ok(&["projects", "bot-run", &bot, ""]), r#"{"version":1,"terminal":3}"#);
    host.wait_status("answered");
}

#[test]
fn removing_a_scheduled_bot_keeps_the_ask_open_and_retires_its_private_history() {
    let host = Host::new();
    let (workspace, bot) = host.with_bot();
    host.ok(&["projects", "bot-run", &bot, ""]);
    host.wait_status("answered");
    host.ok(&["projects", "bot-schedule", &bot, "60"]);
    let removed = host.ok(&["projects", "bot-remove", &bot]);
    assert!(removed.contains(r#""bots":[]"#));
    assert!(removed.contains(r#""terminals":[1]"#));
    assert!(host.ok(&["read", "1"]).contains("The notes are ready."));
    for op in ["bot-history", "bot-remove"] {
        host.fails(&["projects", op, &bot]);
    }
    host.fails(&["projects", "bot-run", &bot, ""]);
    host.fails(&["projects", "bot-schedule", &bot, "60"]);
    host.ok(&["close", "1"]);
    host.ok(&["shutdown"]);
    let restored = host.ok(&["projects", "list"]);
    assert!(!restored.contains(&bot));
    let fresh = host.ok(&["projects", "bot-add", &workspace, "Scout", "local", "Read the local notes."]);
    assert_ne!(bot_id(&fresh), bot);
    assert_eq!(host.ok(&["projects", "bot-history", bot_id(&fresh)]), r#"{"version":1,"messages":[]}"#);
    host.ok(&["projects", "bot-remove", bot_id(&fresh)]);
    host.ok(&["projects", "forget", &workspace]);
}

#[test]
fn conflicting_saved_bot_receipts_block_delivery_without_disabling_the_board() {
    let host = Host::new();
    let (workspace, bot) = host.with_bot();
    host.install(
        ".config/moonship/agents/local",
        r#"#!/bin/sh
set -eu
cat >/dev/null
echo "$MOONSHIP_TURN" >> "$HOME/receipts"
echo "Saved."
"#,
    );
    for request in ["First", "Second"] {
        host.ok(&["projects", "bot-run", &bot, request]);
        host.wait_status("answered");
    }
    let history = host.ok(&["projects", "bot-history", &bot]);
    host.ok(&["close", "1"]);
    host.ok(&["shutdown"]);
    let receipts = std::fs::read_to_string(host.0.join("receipts")).unwrap();
    let ids = receipts.lines().collect::<Vec<_>>();
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);
    let path = host.0.join(format!("state/restore.projects.{bot}.history"));
    let original = std::fs::read(&path).unwrap();
    let mut damaged = original.clone();
    let at = damaged.windows(ids[1].len()).position(|chunk| chunk == ids[1].as_bytes()).unwrap();
    damaged[at..at + ids[0].len()].copy_from_slice(ids[0].as_bytes());
    std::fs::write(&path, &damaged).unwrap();
    assert!(host.fails(&["projects", "bot-history", &bot]).contains("history"));
    host.fails(&["projects", "bot-schedule", &bot, "60"]);
    host.fails(&["projects", "bot-run", &bot, "No delivery"]);
    let moved = host.ok(&["projects", "move", &workspace, "review"]);
    assert!(moved.contains(r#""status":"failed""#));
    assert_eq!(host.ok(&["layout"]), "");
    host.ok(&["shutdown"]);
    assert_eq!(std::fs::read_to_string(host.0.join("receipts")).unwrap(), receipts);
    assert_eq!(std::fs::read(&path).unwrap(), damaged);
    std::fs::write(&path, original).unwrap();
    assert_eq!(host.ok(&["projects", "bot-history", &bot]), history);
}

#[test]
fn cancelling_a_question_from_the_terminal_updates_the_bot_and_allows_editing_again() {
    let host = Host::new();
    let bot = clarifying_bot(&host);
    host.ok(&["projects", "bot-run", &bot, ""]);
    host.wait_status("needs_input");
    let rename = ["projects", "bot-edit", &bot, "Reader", "local", "Review notes."];
    host.fails(&rename);
    host.fails(&["projects", "bot-remove", &bot]);
    until(|| host.ok(&["read", "1"]).contains("Which file?"));
    host.ok(&["write", "1", "\x03"]);
    host.wait_status("cancelled");
    assert!(host.ok(&["projects", "bot-history", &bot]).contains("question dismissed"));
    host.ok(&rename);
    host.ok(&["projects", "bot-remove", &bot]);
}

#[test]
fn a_provider_cannot_use_its_ask_to_read_or_change_unrelated_projects() {
    let host = Host::new();
    let (_, bot) = host.with_bot();
    host.install(
        ".config/moonship/agents/local",
        r#"#!/bin/sh
set -eu
cat >/dev/null
unset MOONSHIP_TURN MOONSHIP_TERMINAL
if "$MOONSHIP_EXE" projects list >/dev/null 2>&1; then
    echo "Provider saw Projects."
elif "$MOONSHIP_EXE" projects add "$HOME" >/dev/null 2>&1; then
    echo "Provider changed Projects."
else
    echo "Ask stayed private."
fi
"#,
    );
    host.ok(&["projects", "bot-run", &bot, ""]);
    host.wait_status("answered");
    let messages = host.ok(&["projects", "bot-history", &bot]);
    assert!(messages.contains("Ask stayed private."), "{messages}");
    assert_eq!(host.ok(&["projects", "list"]).matches(r#""folder":"#).count(), 1);
    host.ok(&["open", "--", "sh"]);
    host.ok(&["write", "2", "\"$MOONSHIP_EXE\" projects list | grep -q 'Orbit' && echo shell-''can-list\r"]);
    until(|| host.ok(&["read", "2"]).contains("shell-can-list"));
}

#[test]
fn saving_one_bot_does_not_authorize_a_second_agent_to_receive_its_prompt() {
    let host = Host::new();
    let (_, bot) = host.with_bot();
    host.install(
        ".config/moonship/agents/other",
        r#"#!/bin/sh
set -eu
cat >/dev/null
echo "Invoked" >"$HOME/unexpected"
echo "Other answered."
"#,
    );
    host.install(
        ".config/moonship/agents/local",
        r#"#!/bin/sh
set -eu
prompt=$(cat)
if "$MOONSHIP_EXE" ask --async other "Outside this bot" >/dev/null 2>&1; then
    echo "Delegated through CLI."
    exit 0
fi
token=$(printf '%s' "$prompt" | sed -n 's/.*"moonship":"\([0-9a-f]*\)".*/\1/p' | head -1)
printf '{"moonship":"%s","ask":"other","message":"Outside this bot"}\n' "$token"
"#,
    );
    host.ok(&["projects", "bot-run", &bot, ""]);
    until(|| !host.ok(&["projects", "list"]).contains(r#""status":"running""#));
    let history = host.ok(&["projects", "bot-history", &bot]);
    assert!(history.contains("cannot delegate"), "{history}");
    assert!(!host.0.join("unexpected").exists());
    assert!(host.ok(&["projects", "list"]).contains(r#""terminals":[1]"#));
}

#[test]
fn a_cli_sender_can_keep_bot_instructions_and_messages_out_of_process_arguments() {
    use std::io::Write;
    use std::process::Stdio;
    let host = Host::new();
    let (_, bot) = host.with_bot();
    let send = |args: &[&str], text: &str| {
        let mut child = host.command(args).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap()
    };
    let saved = send(&["projects", "bot-edit", &bot, "Scout", "local", "-"], "Read the local notes.\nBe brief.");
    assert!(saved.contains(r#""instructions":"Read the local notes.\u000aBe brief.""#));
    send(&["projects", "bot-run", &bot, "-"], "Which folder?");
    host.wait_status("answered");
    assert!(host.ok(&["projects", "bot-history", &bot]).contains("Reading Orbit in ask mode."));
    let before = host.ok(&["projects", "list"]);
    let saved = send(
        &["projects", "bot-edit", &bot, "Reader", "local", "-", field(&before, "revision")],
        "Read the local notes. Include changes.",
    );
    assert!(saved.contains("Include changes."));
    send(&["projects", "bot-run", &bot, "-", field(&saved, "revision")], "What changed?");
    host.wait_status("answered");
    assert!(host.ok(&["projects", "bot-history", &bot]).contains("What changed?"));
}

#[test]
fn stop_over_a_bridge_can_only_reach_the_exact_active_bot_turn() {
    let (there, here) = (Host::new(), Host::new());
    let (_, bot) = there.with_bot();
    there.install(
        ".config/moonship/agents/local",
        r#"#!/bin/sh
set -eu
cat >/dev/null
: > "$HOME/started"
while [ ! -f "$HOME/finish" ]; do sleep 0.05; done
echo "Completed."
"#,
    );
    here.bridge_to(&there);
    let run = ["--on", "studio", "projects", "bot-run", &bot, ""];
    let stop = |id: &str| here.run(&["--on", "studio", "projects", "bot-stop", &bot, id]);
    let active = || here.ok(&["--on", "studio", "projects", "list"]);
    here.ok(&run);
    until(|| there.0.join("started").exists());
    let live = active();
    let receipt = field(&live, "turn");
    assert!(!receipt.is_empty());
    assert!(!stop("stale").status.success());
    assert_eq!(active(), live);
    let stopped = stop(receipt);
    assert!(stopped.status.success(), "{stopped:?}");
    assert!(String::from_utf8(stopped.stdout).unwrap().contains(r#""status":"stopping""#));
    there.wait_status("cancelled");
    assert!(!active().contains(r#""turn":"#));
    std::fs::remove_file(there.0.join("started")).unwrap();
    here.ok(&run);
    until(|| there.0.join("started").exists());
    assert_ne!(field(&active(), "turn"), receipt);
    assert!(!stop(receipt).status.success());
    there.wait_status("running");
    std::fs::write(there.0.join("finish"), "").unwrap();
    there.wait_status("answered");
    assert!(there.ok(&["projects", "bot-history", &bot]).contains("Completed."));
}

#[test]
fn renaming_a_bot_updates_its_live_title_but_preserves_a_custom_terminal_name() {
    let (there, here) = (Host::new(), Host::new());
    let (_, bot) = there.with_bot();
    here.bridge_to(&there);
    there.ok(&["projects", "bot-run", &bot, ""]);
    there.wait_status("answered");
    let name = |name: &str| {
        let mut client = here.client(19, &[]);
        assert_eq!(client.read()[0], 13);
        assert!(client.read().ends_with(name.as_bytes()), "expected {name}");
    };
    name("Scout");
    there.ok(&["projects", "bot-edit", &bot, "Reader", "local", "Read the local notes."]);
    name("Reader");
    there.ok(&["rename", "1", "Keep my title"]);
    there.ok(&["projects", "bot-edit", &bot, "Bot v2", "local", "Read the local notes."]);
    name("Keep my title");
}

#[test]
fn a_bot_run_never_reaches_the_agent_if_its_question_cannot_be_saved() {
    let host = Host::new();
    let (_, bot) = host.with_bot();
    host.install(
        ".config/moonship/agents/local",
        "#!/bin/sh\ncat >/dev/null\necho touched > \"$HOME/unexpected\"\necho answer\n",
    );
    let state = host.0.join("state");
    let archived = host.0.join("archived");
    std::fs::rename(&state, &archived).unwrap();
    std::fs::write(&state, "blocked").unwrap();
    let rejected = host.run(&["projects", "bot-run", &bot, "Do not deliver."]);
    std::fs::remove_file(&state).unwrap();
    std::fs::rename(&archived, &state).unwrap();
    assert!(!rejected.status.success() && String::from_utf8_lossy(&rejected.stderr).contains("history"));
    assert_eq!(host.ok(&["layout"]), "");
    host.ok(&["shutdown"]);
    assert_eq!(host.ok(&["projects", "bot-history", &bot]), r#"{"version":1,"messages":[]}"#);
    assert!(!host.0.join("unexpected").exists());
}

#[test]
fn a_long_saved_conversation_keeps_recent_turns_and_tells_the_agent_when_context_was_trimmed() {
    let host = Host::new();
    let (_, bot) = host.with_bot();
    host.install(
        ".config/moonship/agents/local",
        r#"#!/bin/sh
set -eu
prompt=$(cat)
case "$prompt" in
    *"Conversation history shortened."*"Summarize"*) echo "I can see recent messages." ;;
    *"Summarize"*) echo "No notice." ;;
    *) awk 'BEGIN { for(i=0; i<6000; i++) printf "0123456789"; print "" }' ;;
esac
"#,
    );
    for n in 1..=6 {
        host.ok(&["projects", "bot-run", &bot, &format!("Message {n}")]);
        host.wait_status("answered");
    }
    let transcript = host.ok(&["projects", "bot-history", &bot]);
    assert!(transcript.len() < 256 * 1024);
    assert!(!transcript.contains("Message 1"));
    assert!(transcript.contains("Message 6"));
    host.ok(&["close", "1"]);
    host.ok(&["shutdown"]);
    assert_eq!(host.ok(&["projects", "bot-history", &bot]), transcript);
    host.ok(&["projects", "bot-run", &bot, "Summarize"]);
    host.wait_status("answered");
    assert!(host.ok(&["projects", "bot-history", &bot]).contains("I can see recent messages."));
}

#[test]
fn a_pending_bot_question_can_be_dismissed_by_receipt_and_cannot_be_stopped_again() {
    let host = Host::new();
    let bot = clarifying_bot(&host);
    host.ok(&["projects", "bot-run", &bot, ""]);
    host.wait_status("needs_input");
    let active = host.ok(&["projects", "list"]);
    let stop = ["projects", "bot-stop", &bot, field(&active, "turn")];
    let stopped = host.ok(&stop);
    assert!(stopped.contains(r#""status":"cancelled""#));
    assert!(!stopped.contains(r#""turn":"#));
    host.fails(&stop);
    let history = host.ok(&["projects", "bot-history", &bot]);
    assert!(history.contains("question dismissed"));
    assert!(history.contains("Which file?"));
    host.ok(&["handoff"]);
    assert_eq!(host.ok(&["projects", "bot-history", &bot]), history);
}

#[test]
fn bot_history_outlives_a_closed_ask_and_terminal_number_reuse_after_restart() {
    let host = Host::new();
    let (_, bot) = host.with_bot();
    host.install(
        ".config/moonship/agents/local",
        r#"#!/bin/sh
set -eu
prompt=$(cat)
case "$prompt" in
    *"The color is cyan."*"Which color?"*) echo "Still cyan." ;;
    *"Choose a color."*) echo "The color is cyan." ;;
    *) exit 1 ;;
esac
"#,
    );
    let first = host.ok(&["projects", "bot-run", &bot, "Choose a color."]);
    host.wait_status("answered");
    let live = host.ok(&["projects", "list"]);
    host.ok(&["handoff"]);
    assert_only_bot_revision_changed(&live, &host.ok(&["projects", "list"]));
    assert!(
        host.fails(&["projects", "bot-run", &bot, "Which color?", field(&live, "revision")])
            .contains("This bot has changed")
    );
    assert_eq!(host.ok(&["projects", "bot-run", &bot, "Which color?"]), first);
    host.wait_status("answered");
    host.ok(&["close", "1"]);
    let retained = host.ok(&["projects", "bot-history", &bot]);
    assert!(retained.contains("Still cyan."), "{retained}");
    assert!(host.ok(&["projects", "list"]).contains(r#""terminal":0,"status":"answered""#));
    host.ok(&["shutdown"]);
    assert_eq!(host.ok(&["open", "--", "sh"]), "1");
    assert_eq!(host.ok(&["projects", "bot-history", &bot]), retained);
    assert_eq!(host.ok(&["projects", "bot-run", &bot, "Which color?"]), r#"{"version":1,"terminal":2}"#);
    host.wait_status("answered");
    assert_eq!(host.ok(&["projects", "bot-history", &bot]).matches("Still cyan.").count(), 2);
    assert!(!host.ok(&["read", "1"]).contains("cyan"));
}

#[test]
fn bot_names_are_single_line_and_limits_count_utf8_bytes_without_truncation() {
    let host = Host::new();
    let (_, bot) = host.with_bot();
    let before = host.ok(&["projects", "list"]);
    for invalid in ["label\n", "misleading\u{202e}label", "hidden\u{2028}line", &"ü".repeat(65)] {
        host.fails(&["projects", "bot-edit", &bot, invalid, "local", "Unchanged"]);
    }
    host.fails(&["projects", "bot-edit", &bot, "Scout", "local", &"π".repeat(2049)]);
    host.fails(&["projects", "bot-run", &bot, &"π".repeat(4097)]);
    assert_eq!(host.ok(&["projects", "list"]), before);
    let name = "ü".repeat(64);
    let text = "π".repeat(2048);
    let saved = host.ok(&["projects", "bot-edit", &bot, &name, "local", &text]);
    assert!(saved.contains(&name) && saved.contains(&text));
    host.ok(&["shutdown"]);
    assert_only_bot_revision_changed(&saved, &host.ok(&["projects", "list"]));
}

#[test]
fn confirming_one_bot_change_uses_its_own_revision_even_when_another_bot_or_project_changes() {
    let host = Host::new();
    let (workspace, bot) = host.with_bot();
    let initial = host.ok(&["projects", "list"]);
    let first = field(&initial, "revision");
    let other = host.ok(&["projects", "bot-add", &workspace, "Reader", "local", "Read the local notes."]);
    let second = field(other.split_once(r#""revision":"#).unwrap().1, "revision");
    assert_ne!(first, second);
    let other_id = field(other.split_once(r#""revision":"#).unwrap().1, "id");
    host.ok(&["projects", "bot-run", other_id, "", second]);
    host.wait_status("answered");
    let moved = host.ok(&["projects", "move", &workspace, "review"]);
    assert_eq!(field(&moved, "revision"), first);
    for invalid in ["", second, "incorrect"] {
        assert!(host.fails(&["projects", "bot-schedule", &bot, "60", invalid]).contains("This bot has changed"));
    }
    let scheduled = host.ok(&["projects", "bot-schedule", &bot, "60", first]);
    let active = field(&scheduled, "revision");
    assert_ne!(first, active);
    assert!(host.fails(&["projects", "bot-schedule", &bot, "0", first]).contains("This bot has changed"));
    let edit = |r| ["projects", "bot-edit", &bot, "Scout", "local", "Check headings.", r];
    assert!(host.fails(&edit(first)).contains("This bot has changed"));
    assert_eq!(host.ok(&["projects", "list"]), scheduled);
    let paused = host.ok(&edit(active));
    assert_eq!(integer(&paused, "minutes"), 0);
    let reviewed = field(&paused, "revision");
    assert_ne!(active, reviewed);
    assert!(host.fails(&["projects", "bot-remove", &bot, active]).contains("This bot has changed"));
    assert_eq!(host.ok(&["projects", "list"]), paused);
    let remaining = host.ok(&["projects", "bot-remove", &bot, reviewed]);
    assert_eq!(bot_id(&remaining), other_id);
}

#[test]
fn a_crashed_bot_invalidates_a_draft_even_if_a_child_still_has_the_terminal_open() {
    let host = Host::new();
    let (_, bot) = host.with_bot();
    // The provider keeps its controlling terminal open past the Helper's
    // exit. It releases it when the test's private home goes away.
    host.install(
        ".config/moonship/agents/local",
        r#"#!/bin/sh
set -eu
cat >/dev/null
trap '' HUP
exec 3<>/dev/tty
echo "$PPID" > "$HOME/helper-pid"
i=0
while [ -d "$HOME" ] && [ "$i" -lt 200 ]; do sleep 0.05; i=$((i+1)); done
"#,
    );
    host.ok(&["projects", "bot-run", &bot, ""]);
    let helper = host.0.join("helper-pid");
    until(|| std::fs::read_to_string(&helper).is_ok_and(|s| !s.is_empty()));
    let before = host.ok(&["projects", "list"]);
    assert_eq!(field(&before, "status"), "running");
    let pid = std::fs::read_to_string(helper).unwrap();
    let keeper = std::fs::read_to_string(host.0.join("r/keeper.pid")).unwrap();
    assert!(pid.trim().parse::<u32>().unwrap() > 1);
    let details = Command::new("ps").args(["-ww", "-p", pid.trim(), "-o", "ppid=", "-o", "command="]).output().unwrap();
    let process = String::from_utf8(details.stdout).unwrap();
    assert_eq!(process.split_whitespace().next(), Some(keeper.trim()));
    assert!(process.trim_end().ends_with(" consult-helper"));
    assert!(Command::new("kill").args(["-9", pid.trim()]).status().unwrap().success());
    assert_eq!(host.run(&["wait", "1"]).status.code(), Some(137));
    let after = host.ok(&["projects", "list"]);
    assert_eq!(integer(&after, "terminal"), 0);
    assert_eq!(field(&after, "status"), "failed");
    assert!(
        host.fails(&["projects", "bot-run", &bot, "Continue", field(&before, "revision")])
            .contains("This bot has changed")
    );
    assert!(host.ok(&["projects", "bot-history", &bot]).contains("Helper ended"));
}

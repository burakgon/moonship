//! Run the public commands with real Terminals under an isolated Keeper.
use super::*;

#[test]
fn discovery_separates_executables_from_settings_reports_and_finished_work() {
    let ms = Moonship::with_agents();
    std::fs::remove_file(ms.dir.join("bin/claude")).unwrap();
    std::fs::create_dir_all(ms.dir.join("home/.claude")).unwrap();
    std::fs::remove_file(ms.dir.join("bin/opencode")).unwrap();
    std::fs::write(ms.dir.join("bin/opencode"), "not executable").unwrap();
    let programs = "program\tclaude\tconfig-only\nprogram\tcodex\tavailable\nprogram\topencode\tmissing\nprogram\tpi\tavailable\n";
    assert_eq!(ms.ok(&["agents"]), programs);
    assert!(!ms.dir.join("run/core.pid").exists());
    let id = open_agent(&ms);
    let ended = ms.open(&["sh", "-c", r"printf '\033]7501;state=done:app=old\007'"]);
    assert_eq!(ms.exit_code(&ended), Some(0));
    assert_eq!(ms.ok(&["agents"]), format!("{programs}live\t{id}\ttest-agent\tworking\treported\tstatus-only\n"));
    let json = ms.ok(&["agents", "--json"]);
    assert!(json.contains(r#"{"name":"codex","availability":"available"}"#) && !json.contains("old"), "{json}");
    assert!(
        json.contains(&format!(r#""terminal":{id},"app":"test-agent","status":"working","inferred":false,"accepting":false"#)),
        "{json}"
    );
}

#[test]
fn asking_opens_one_unfocused_helper_and_the_final_answer_survives_its_close() {
    let ms = Moonship::with_agents();
    std::fs::write(
        ms.dir.join("bin/codex"),
        r#"#!/bin/sh
test "$1" = exec || exit 21
case "$*" in *PRIVATE*) exit 22;; esac
grep -q 'PRIVATE draft' || exit 23
echo "running a tool" >&2
echo "Use a single transaction."
"#,
    )
    .unwrap();
    let parent = open_agent(&ms);
    let other = ms.open(&["sleep", "120"]);
    ms.ok(&["focus", &other]);
    let call = ["ask", "--parent", &parent, "--async", "--key", "review-7", "codex", "PRIVATE draft"];
    let id = ms.ok(&call).trim().to_owned();
    assert!(!id.is_empty());
    assert_eq!(ms.ok(&call).trim(), id);
    assert_eq!(ms.ok(&["answer", &id]), "Use a single transaction.\n");
    let layout = ms.ok(&["layout"]);
    assert!(layout.contains(&format!("focus {other}\n")), "{layout}");
    let helpers: Vec<_> = layout.lines().filter(|line| line.starts_with("helper ")).collect();
    assert_eq!(helpers.len(), 1);
    assert!(helpers[0].ends_with(&format!(" {parent}")));
    let helper = helpers[0].split_whitespace().nth(1).unwrap();
    ms.wait_for_screen(helper, |rows| rows.iter().any(|line| line.contains("Use a single transaction.")));
    let screen = ms.ok(&["read", helper, "--all"]);
    assert!(
        screen.contains("PRIVATE draft") && screen.contains("Use a single transaction.") && !screen.contains("running a tool"),
        "{screen}"
    );
    assert!(!ms.run(&["ask", "--parent", &parent, "--key", "review-7", "codex", "different"]).status.success());
    ms.ok(&["close", helper]);
    assert_eq!(ms.ok(&["answer", &id]), "Use a single transaction.\n");
}

#[test]
fn a_task_can_take_many_turns_with_both_the_opener_and_the_user_in_one_helper() {
    let ms = Moonship::with_agents();
    std::fs::write(
        ms.dir.join("bin/codex"),
        r#"#!/bin/sh
input=$(cat)
case "$*" in
  *workspace-write*) echo "Which name should I use?";;
  *read-only*)
    case "$input" in
      *"Which name should I use?"*"Use Kayak"*"A palindrome"*"Confirm?"*) echo "Confirmed.";;
      *"Which name should I use?"*"Use Kayak"*) echo "A palindrome.";;
      *) exit 31;;
    esac;;
  *) exit 32;;
esac
"#,
    )
    .unwrap();
    let parent = open_agent(&ms);
    let id = ms.ok(&["assign", "--async", "--parent", &parent, "codex", "Name the file."]);
    let id = id.trim();
    assert_eq!(ms.ok(&["answer", id]), "Which name should I use?\n");
    let layout = ms.ok(&["layout"]);
    let helper = layout.lines().find_map(|s| s.strip_prefix("helper ")).unwrap().split_whitespace().next().unwrap();
    assert_eq!(ms.ok(&["ask", "--parent", &parent, &format!("@{helper}"), "Use Kayak"]), "A palindrome.\n");
    ms.ok(&["write", helper, "Confirm?\r"]);
    ms.wait_for_screen(helper, |rows| rows.iter().any(|row| row.contains("Confirmed.")));
    let history = ms.ok(&["history", id, "--json"]);
    for text in ["Name the file.", "Which name should I use?", "Use Kayak", "A palindrome.", "Confirm?", "Confirmed."] {
        assert_eq!(history.matches(text).count(), 1, "{history}");
    }
    assert_eq!(ms.ok(&["layout"]).matches("helper ").count(), 1);
    assert_eq!(ms.ok(&["answer", id]), "Which name should I use?\n");
}

fn delayed() -> (Moonship, String, String, String) {
    let ms = Moonship::with_agents();
    std::fs::write(
        ms.dir.join("bin/pi"),
        r#"#!/bin/sh
cat > "$HOME/request"
while ! test -f "$HOME/go"; do test ! -f "$HOME/fail" || exit 38; /bin/sleep 0.05; done
case "$(tail -1 "$HOME/request")" in
   second) answer="two" ;;
   third) answer="three" ;;
   *) answer="one" ;;
esac
printf '{"type":"message_end","message":{"role":"assistant","stopReason":"stop","content":[{"type":"text","text":"%s"}]}}\n' "$answer"
echo '{"type":"agent_settled","aborted":false}'
"#,
    )
    .unwrap();
    let parent = open_agent(&ms);
    let id = ms.ok(&["ask", "--parent", &parent, "--async", "pi", "first"]).trim().to_owned();
    let layout = ms.ok(&["layout"]);
    let helper = layout.lines().find_map(|s| s.strip_prefix("helper ")).unwrap().split_whitespace().next().unwrap().to_owned();
    ms.wait_for_screen(&helper, |rows| rows.iter().any(|r| r.contains("Working")));
    (ms, parent, id, helper)
}

#[test]
fn busy_messages_wait_in_order_and_keep_their_receipts_through_a_crash_and_an_update() {
    let (ms, parent, id, helper) = delayed();
    let target = format!("@{helper}");
    let second = ms.ok(&["ask", "--async", "--parent", &parent, &target, "second"]);
    let second = second.trim();
    let status = ms.ok(&["status"]);
    assert!(status.contains("Chat · Working · 1 queued"), "{status}");
    let waiting = ms.run(&["answer", second, "--json", "--timeout", "0"]);
    assert_eq!(waiting.status.code(), Some(2));
    assert!(String::from_utf8(waiting.stdout).unwrap().contains(r#""state":"queued""#));
    ms.crash_core();
    ms.install_update();
    ms.ok(&["handoff"]);
    std::fs::write(ms.dir.join("home/go"), "").unwrap();
    assert_eq!(ms.ok(&["answer", second, "--timeout", "10"]), "two\n");
    assert_eq!(ms.ok(&["answer", &id]), "one\n");
    ms.crash_core();
    ms.install_update();
    ms.ok(&["handoff"]);
    assert_eq!(ms.ok(&["ask", "--parent", &parent, "--timeout", "10", &target, "third"]), "three\n");
    let log = std::fs::read_to_string(ms.dir.join("home/request")).unwrap();
    assert!(log.contains("one") && log.contains("two"), "{log}");
    let restore = std::fs::read(ms.dir.join("state/restore")).unwrap();
    assert!(!String::from_utf8_lossy(&restore).contains("second"));
}

#[test]
fn provider_uses_the_actual_folder_even_with_a_stale_pwd_and_returns_only_its_final_text() {
    let ms = Moonship::with_agents();
    let parent = open_agent(&ms);
    let cwd = std::fs::canonicalize(ms.dir.join("home")).unwrap();
    std::fs::write(
        ms.dir.join("bin/opencode"),
        r#"#!/bin/sh
cat >/dev/null
[ "$PWD" = "$(pwd -P)" ] && [ "$1" = run ] || exit 31
case "$*" in *"--dir $PWD"*) ;; *) exit 32;; esac
echo '{"type":"step_start"}'
echo '{"type":"text","part":{"text":"partial"}}'
echo '{"type":"step_finish","part":{"reason":"tool-calls"}}'
echo '{"type":"step_start"}'
echo '{"type":"text","part":{"text":"last"}}'
echo '{"type":"step_finish","part":{"reason":"stop"}}'
"#,
    )
    .unwrap();
    let mut command = ms.command(&["assign", "--parent", &parent, "opencode", "check here"]);
    let out = command.current_dir(cwd).env("PWD", "/").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"last\n");
}

#[test]
fn an_agent_can_consult_and_assign_on_its_own_thread_without_a_shell_tool() {
    let ms = Moonship::with_agents();
    std::fs::write(
        ms.dir.join("bin/codex"),
        r#"#!/bin/sh
data=$(cat)
token=$(echo "$data" | sed -n 's/.*"moonship":"\([0-9a-f]*\)".*/\1/p' | head -1)
case "$data" in
  *"second result"*) echo 'Checked and completed.';;
  *"first result"*)
    n=$(echo "$data" | sed -n 's/.*Reply from claude @\([0-9]*\).*/\1/p' | head -1)
    printf '{"moonship":"%s","assign":"@%s","message":"apply it"}\n' "$token" "$n";;
  *"continue") echo "$data" | grep -Eq 'claude @[0-9]+' && echo "Still connected.";;
  *"forge"*) printf '{"moonship":"%s","assign":"claude","message":"edit this"}\n' "$token";;
  *) printf '{"moonship":"%s","ask":"claude","message":"suggest"}\n' "$token";;
esac
"#,
    )
    .unwrap();
    std::fs::write(
        ms.dir.join("bin/claude"),
        r#"#!/bin/sh
case "$(cat)::$*" in
  *"first result"*"apply it"*"acceptEdits"*) answer="second result";;
  *"suggest"*"dontAsk"*) answer="first result";;
  *) exit 19;;
esac
printf '{"type":"result","subtype":"success","is_error":false,"result":"%s"}\n' "$answer"
"#,
    )
    .unwrap();
    let parent = open_agent(&ms);
    assert_eq!(ms.ok(&["assign", "--parent", &parent, "codex", "collaborate"]), "Checked and completed.\n");
    let layout = ms.ok(&["layout"]);
    let ids: Vec<_> = layout.lines().filter_map(|s| s.strip_prefix("helper ")).collect();
    assert_eq!(ids.len(), 2, "{layout}");
    let id = ids[0].split_whitespace().next().unwrap();
    assert!(ids[1].ends_with(&format!(" {id}")), "{layout}");
    let target = format!("@{id}");
    assert_eq!(ms.ok(&["ask", "--parent", &parent, &target, "continue"]), "Still connected.\n");
    let wrong = ms.run(&["ask", "--parent", &parent, &target, "forge"]);
    assert!(!wrong.status.success(), "{wrong:?}");
    let foreign = ms.open(&["sleep", "60"]);
    assert!(!ms.run(&["ask", "--parent", &foreign, &target, "a different owner"]).status.success());
    assert_eq!(ms.ok(&["layout"]).matches("helper ").count(), 2);
}

#[test]
fn the_header_starts_a_conversation_and_the_same_card_takes_follow_ups() {
    let ms = Moonship::with_agents();
    std::fs::write(
        ms.dir.join("bin/codex"),
        r#"#!/bin/sh
data=$(cat)
case "$*::$data" in
 *workspace-write*"Prepare example"*) echo 'Example ready.';;
 *read-only*"Example ready."*"Why here?"*) echo 'Because this is your folder.';;
 *) exit 97;;
esac
"#,
    )
    .unwrap();
    let parent = ms.open(&["cat"]);
    let mut app = AppWindow::open_app(&ms);
    let button = format!("{parent}.new-helper");
    let shown = app.describe_until(|d| d.find("button", &button).is_some());
    right_click(&mut app, shown.center("button", &button), "");
    assert!(context_shown(&mut app).contains(&"Ask Codex…".to_owned()));
    assert_eq!(app.ask("context-choose Ask Codex…"), "ok");
    assert!(described_text(&mut app).contains("ask card"));
    assert_eq!(app.ask("paste Prepare example"), "ok");
    key(&mut app, "down", 0x30, 0, ["\t"; 3]);
    assert!(described_text(&mut app).contains("assign card"));
    key(&mut app, "down", 0x24, 0, RETURN);
    let shown = app.describe_until(|d| rows(d).len() == 2 && d.0.iter().any(|(kind, _, _)| kind == "popup"));
    let helper = rows(&shown)[1].clone();
    ms.wait_for_screen(&helper, |rows| rows.iter().any(|s| s.contains("Example ready.")));
    assert_eq!(app.ask("paste Why here?"), "ok");
    key(&mut app, "down", 0x24, 0, RETURN);
    ms.wait_for_screen(&helper, |rows| rows.iter().any(|s| s.contains("Because this is your folder.")));
    let mode = format!("{helper}.mode");
    let shown = app.describe_until(|d| d.find("button", &mode).is_some());
    app.click_at(shown.center("button", &mode));
    ms.wait_for_screen(&helper, |rows| rows.iter().any(|s| s.contains("Task ›")));
    let transcript = ms.ok(&["read", &helper, "--all"]);
    assert_eq!(transcript.matches("Why here?").count(), 1, "{transcript}");
    assert!(transcript.contains("You") && transcript.contains("Task") && transcript.contains("Ask"), "{transcript}");
    assert!(!ms.ok(&["read", &parent]).contains("Why here?"));
}

#[test]
fn a_reply_does_not_discard_a_draft_and_paste_never_auto_submits() {
    let (ms, _, id, helper) = delayed();
    ms.ok(&["write", &helper, "\x1b[200~two\nlines\x1b[201~"]);
    ms.wait_for_screen(&helper, |rows| rows.iter().any(|row| row.contains("lines")));
    std::fs::write(ms.dir.join("home/go"), "").unwrap();
    assert_eq!(ms.ok(&["answer", &id]), "one\n");
    let history = ms.ok(&["history", &id, "--json"]);
    assert_eq!(history.matches("\"turn\":").count(), 1, "{history}");
    let text = ms.ok(&["read", &helper, "--all"]);
    assert!(text.rfind("lines") > text.find("one"), "{text}");
    ms.ok(&["write", &helper, "\r"]);
    ms.wait_for_screen(&helper, |rows| rows.iter().any(|row| row.contains("Turn 2")));
    let history = ms.ok(&["history", &id, "--json"]);
    assert!(history.contains("two\\u000alines"), "{history}");
}

#[test]
fn closing_a_helper_releases_waiters_and_never_runs_a_queued_assignment() {
    let (ms, parent, id, helper) = delayed();
    let target = format!("@{helper}");
    let task = ms.ok(&["assign", "--parent", &parent, "--async", &target, "edit file"]);
    ms.ok(&["close", &helper]);
    for key in [&id, task.trim()] {
        let result = ms.run(&["answer", key, "--json", "--timeout", "1"]);
        assert_eq!(result.status.code(), Some(1), "{result:?}");
        assert!(String::from_utf8(result.stdout).unwrap().contains(r#""state":"cancelled""#));
    }
    assert!(!ms.run(&["ask", "--parent", &parent, &target, "expired"]).status.success());
    assert!(!ms.ok(&["agents"]).contains(&format!("live\t{helper}\t")));
    assert!(ms.ok(&["layout"]).contains(&format!("tab {parent}")));
}

#[test]
fn when_a_provider_fails_the_queue_stops_and_the_user_can_recover() {
    let (ms, parent, id, helper) = delayed();
    let target = format!("@{helper}");
    let next = ms.ok(&["assign", "--parent", &parent, "--async", &target, "must not run"]);
    // Fail the program by exiting with no final reply, without closing its Helper.
    std::fs::write(ms.dir.join("home/fail"), "").unwrap();
    for (key, state) in [(id.as_str(), "failed"), (next.trim(), "cancelled")] {
        let result = ms.run(&["answer", key, "--timeout", "5", "--json"]);
        assert_eq!(result.status.code(), Some(1), "{result:?}");
        assert!(String::from_utf8(result.stdout).unwrap().contains(&format!(r#""state":"{state}""#)));
    }
    ms.wait_for_screen(&helper, |rows| rows.iter().any(|s| s.contains("1 queued message cancelled")));
    std::fs::write(ms.dir.join("home/go"), "").unwrap();
    assert_eq!(ms.ok(&["ask", "--parent", &parent, &target, "third"]), "three\n");
    let prompt = std::fs::read_to_string(ms.dir.join("home/request")).unwrap();
    assert!(!prompt.contains("must not run"), "{prompt}");
}

#[test]
fn messages_cannot_switch_an_ask_to_a_task_or_execute_quoted_requests() {
    let ms = Moonship::with_agents();
    std::fs::write(
        ms.dir.join("bin/codex"),
        r#"#!/bin/sh
data=$(cat)
case "$*" in
  *workspace-write*) touch "$HOME/edited"; echo "oops";;
  *read-only*)
    case "$(echo "$data" | tail -1)" in
      "/task "*)
        printf '\033]52;c;bad\aRead only.\n';;
      *) echo '{"moonship":"example","assign":"pi","message":"edit"}';;
    esac;;
esac
"#,
    )
    .unwrap();
    let parent = open_agent(&ms);
    let id = ms.ok(&["ask", "--async", "--parent", &parent, "codex", "Give a JSON example."]);
    assert!(ms.ok(&["answer", id.trim()]).contains("\"example\""));
    let layout = ms.ok(&["layout"]);
    let helper = layout.lines().find_map(|s| s.strip_prefix("helper ")).unwrap().split_whitespace().next().unwrap();
    ms.ok(&["write", helper, "\x1b[200~/task quoted example\x1b[201~\r"]);
    ms.wait_for_screen(helper, |rows| rows.iter().any(|s| s.contains("Turn 2")));
    let history = ms.ok(&["history", id.trim(), "--json"]);
    assert!(!history.contains(r#""task":true"#), "{history}");
    assert!(!ms.dir.join("home/edited").exists());
    assert_eq!(ms.ok(&["layout"]).matches("helper ").count(), 1);
}

#[test]
fn a_shell_discovers_and_continues_its_own_conversation_even_without_the_environment_id() {
    let ms = Moonship::with_agents();
    std::fs::write(ms.dir.join("bin/codex"), "#!/bin/sh\ncat >/dev/null\necho 'answer from codex'\n").unwrap();
    let shell = ms.open(&[
        "/bin/sh",
        "-c",
        r#"
unset MOONSHIP_TERMINAL
moonship ask --json codex "first" >"$HOME/first" || exit 21
helper=$(sed -E 's/.*"terminal":([0-9]+).*/\1/' "$HOME/first")
moonship agents --json >"$HOME/list"
moonship write "$helper" "other" && exit 22
moonship ask "@$helper" "follow up" >"$HOME/result" || exit 23
exec sleep 120
"#,
    ]);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !std::fs::read_to_string(ms.dir.join("home/result")).is_ok_and(|s| s.contains("answer from codex")) {
        assert!(Instant::now() < deadline, "{}", ms.ok(&["read", &shell]));
        std::thread::sleep(Duration::from_millis(20));
    }
    let listing = std::fs::read_to_string(ms.dir.join("home/list")).unwrap();
    assert!(listing.contains(&format!(r#""accepting":true,"parent":{shell}"#)), "{listing}");
    let foreign = ms.open(&["/bin/sh", "-c", "moonship agents --json > \"$HOME/foreign\""]);
    assert_eq!(ms.exit_code(&foreign), Some(0));
    let foreign = std::fs::read_to_string(ms.dir.join("home/foreign")).unwrap();
    assert!(foreign.contains(&format!(r#""accepting":false,"parent":{shell}"#)), "{foreign}");
}

#[test]
fn permission_errors_malformed_events_and_missing_results_never_count_as_success() {
    let ms = Moonship::with_agents();
    let parent = open_agent(&ms);
    for (name, output) in [
        ("claude", r#"{"type":"result","subtype":"success","is_error":false,"permission_denials":[{}],"result":"wrong"}"#),
        (
            "pi",
            r#"{"type":"message_end","message":{"role":"assistant","stopReason":"stop","content":[{"type":"text","text":"wrong"}]}}"#,
        ),
        ("opencode", r#"{"type":"error"}"#),
        ("opencode", "{not json}"),
        ("codex", ""),
    ] {
        std::fs::write(ms.dir.join("bin").join(name), format!("#!/bin/sh\ncat >/dev/null\necho '{output}'\n")).unwrap();
        let response = ms.run(&["ask", "--json", "--parent", &parent, name, "help"]);
        assert_eq!(response.status.code(), Some(1), "{response:?}");
        let answer = String::from_utf8(response.stdout).unwrap();
        assert!(answer.contains(r#""state":"failed""#) && !answer.contains("wrong"), "{answer}");
    }
}

#[test]
fn two_helpers_reply_in_reverse_order_without_stealing_focus_or_swapping_results() {
    let (ms, parent, first, helper) = delayed();
    let unrelated = ms.open(&["sleep", "120"]);
    ms.ok(&["focus", &unrelated]);
    std::fs::write(ms.dir.join("bin/codex"), "#!/bin/sh\ncat >/dev/null\necho 'fast answer'\n").unwrap();
    let second = ms.ok(&["ask", "--async", "--parent", &parent, "codex", "quick review"]);
    assert_eq!(ms.ok(&["answer", second.trim(), "--timeout", "10"]), "fast answer\n");
    assert_eq!(ms.run(&["answer", &first, "--timeout", "0"]).status.code(), Some(2));
    let layout = ms.ok(&["layout"]);
    let open: Vec<_> = layout.lines().filter(|row| row.starts_with("helper ")).collect();
    assert_eq!(open.len(), 2);
    assert_eq!(open[0], format!("helper {helper} {parent}"));
    assert!(open[1].ends_with(&format!(" {parent}")) && layout.contains(&format!("focus {unrelated}")));
    std::fs::write(ms.dir.join("home/go"), "").unwrap();
    assert_eq!(ms.ok(&["answer", &first]), "one\n");
    assert_eq!(ms.ok(&["answer", second.trim()]), "fast answer\n");
}

#[test]
fn all_providers_reject_oversized_empty_and_unsuccessful_replies_and_strip_controls() {
    let ms = Moonship::with_agents();
    let parent = open_agent(&ms);
    for (name, prefix, suffix) in [
        ("claude", r#"{"type":"result","subtype":"success","is_error":false,"result":""#, r#""}"#),
        ("opencode", r#"{"type":"text","part":{"text":""#, "\"}}\n{\"type\":\"step_finish\",\"part\":{\"reason\":\"stop\"}}"),
        (
            "pi",
            r#"{"type":"message_end","message":{"role":"assistant","stopReason":"stop","content":[{"type":"text","text":""#,
            "\"}]}}\n{\"type\":\"agent_settled\",\"aborted\":false}",
        ),
        ("codex", "", ""),
    ] {
        let esc = if prefix.is_empty() { r"\033" } else { r"\\u001b" };
        let script = format!(
            r#"#!/bin/sh
mode=$(tail -1)
[ "$mode" = fail ] && {{ echo "private detail" >&2; exit 9; }}
printf '%s' '{prefix}'
case "$mode" in
    big) printf '%065537d' 1;;
    safe) printf 'Hello{esc}world';;
esac
printf '%s\n' '{suffix}'
"#
        );
        std::fs::write(ms.dir.join("bin").join(name), script).unwrap();
        let mut target = name.to_owned();
        for mode in ["big", "empty", "fail", "safe"] {
            let out = ms.run(&["ask", "--json", "--parent", &parent, &target, mode]);
            let reply = String::from_utf8(out.stdout).unwrap();
            let code = i32::from(mode != "safe");
            assert_eq!(out.status.code(), Some(code), "{name} {mode} {}", &reply[..reply.len().min(260)]);
            assert!(!reply.contains("private detail"), "{reply}");
            if mode == "safe" {
                assert!(reply.contains("Helloworld"), "{name} {reply}");
            }
            let id = reply.split_once("\"terminal\":").unwrap().1.split(',').next().unwrap();
            target = format!("@{id}");
        }
    }
}

#[test]
fn rejected_first_message_stays_in_the_card_with_the_reason() {
    let ms = Moonship::with_agents();
    let parent = ms.open(&["/usr/bin/true"]);
    assert_eq!(ms.exit_code(&parent), Some(0));
    let mut app = AppWindow::open_app(&ms);
    let button = format!("{parent}.new-helper");
    let shown = app.describe_until(|d| d.find("button", &button).is_some());
    right_click(&mut app, shown.center("button", &button), "");
    assert_eq!(app.ask("context-choose Ask Codex…"), "ok");
    assert_eq!(app.ask("paste my draft"), "ok");
    key(&mut app, "down", 0x24, 0, RETURN);
    let deadline = Instant::now() + Duration::from_secs(6);
    loop {
        let text = described_text(&mut app);
        if text.contains("running Terminal") {
            assert!(text.contains("my draft"), "{text}");
            break;
        }
        assert!(Instant::now() < deadline, "{text}");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!ms.ok(&["layout"]).contains("helper "));
}

#[test]
fn an_open_helper_keeps_its_address_after_old_receipts_expire() {
    let ms = Moonship::with_agents();
    let parent = open_agent(&ms);
    std::fs::write(ms.dir.join("bin/codex"), "#!/bin/sh\ntail -1\n").unwrap();
    let receipt = ms.ok(&["ask", "--async", "--parent", &parent, "codex", "start"]);
    assert_eq!(ms.ok(&["answer", receipt.trim()]), "start\n");
    let layout = ms.ok(&["layout"]);
    let id = layout.lines().find_map(|s| s.strip_prefix("helper ")).unwrap().split_whitespace().next().unwrap();
    let mut last = String::new();
    for n in 2..=66 {
        let message = format!("question {n}");
        last = ms.ok(&["ask", "--async", "--parent", &parent, &format!("@{id}"), &message]);
        assert_eq!(ms.ok(&["answer", last.trim()]).trim(), message);
    }
    assert!(!ms.run(&["answer", receipt.trim()]).status.success());
    let history = ms.ok(&["history", last.trim(), "--json"]);
    assert_eq!(history.matches("\"turn\":").count(), 64);
    assert!(history.contains("\"turn\":66"));
    assert_eq!(ms.ok(&["layout"]).matches("helper ").count(), 1);
}

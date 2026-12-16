//! Run the public commands with real Terminals under an isolated Keeper.
use super::*;

mod capabilities;
mod coordination;
mod mcp;
mod launch;
mod signals;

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
echo $$ > "$HOME/provider-pid"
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
    assert!(status.contains("Ask · Working · 1 queued"), "{status}");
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
fn pi_thinking_levels_follow_the_model_including_unsupported_and_extended_levels() {
    let ms = Moonship::with_agents();
    std::fs::write(ms.dir.join("bin/pi"), r#"#!/bin/sh
case "$*" in
  *"--mode rpc"*)
    read -r request
    echo '{"type":"response","command":"get_available_models","success":true,"data":{"models":[{"id":"simple","provider":"example","reasoning":false},{"id":"deep","provider":"example","reasoning":true,"thinkingLevelMap":{"low":null,"max":"max"}}]}}'
    exit;;
  *"--model example/deep --thinking max"*) ;;
  *) exit 93;;
esac
cat >/dev/null
echo '{"type":"message_end","message":{"role":"assistant","stopReason":"stop","content":[{"type":"text","text":"Pi answered."}]}}'
echo '{"type":"agent_settled","aborted":false}'
"#).unwrap();
    let parent = ms.open(&["cat"]);
    let mut app = AppWindow::open_app(&ms);
    let button = "nav-new-task";
    let scene = app.describe_until(|s| s.find("pane", &parent).is_some() && s.find("button", button).is_some());
    right_click(&mut app, scene.center("button", button), "");
    assert_eq!(app.ask("context-choose Message Pi…"), "ok");
    assert_eq!(app.ask("paste Query"), "ok");
    app.describe_until(|s| s.find("composer", "model").is_some() || s.find("composer", "retry").is_some());
    let scene = described_text(&mut app);
    assert!(scene.contains("pi example/simple") && !scene.contains("composer effort"), "{scene}");
    let click = |app: &mut AppWindow, kind, name| {
        let scene = app.describe_until(|s| s.find(kind, name).is_some());
        app.click_at(scene.center(kind, name));
    };
    click(&mut app, "composer", "model");
    click(&mut app, "option", "example/deep");
    click(&mut app, "composer", "effort");
    let levels = described_text(&mut app);
    assert!(levels.contains("option max ") && !levels.contains("option low ") && !levels.contains("option xhigh "), "{levels}");
    click(&mut app, "option", "max");
    click(&mut app, "composer", "send");
    let shown = app.describe_until(|d| tabs(d).len() == 2);
    ms.wait_for_screen(&tabs(&shown)[1], |rows| rows.iter().any(|s| s.contains("Pi answered.")));
}

#[test]
fn a_model_and_its_effort_reach_codex_and_the_same_conversation() {
    let ms = Moonship::with_agents();
    std::fs::write(ms.dir.join("bin/codex"), r#"#!/bin/sh
if [ "$1" = app-server ]; then
    read -r init; read -r ready; read -r list
    while [ ! -f "$HOME/release-list" ]; do sleep .05; done
    echo '{"id":2,"result":{"data":[{"model":"first","displayName":"First","supportedReasoningEfforts":[{"reasoningEffort":"low"}]},{"model":"second","displayName":"Second","supportedReasoningEfforts":[{"reasoningEffort":"medium"},{"reasoningEffort":"high"}],"defaultReasoningEffort":"medium"}]}}'
    exit
fi
data=$(cat)
case "$*::$data" in
 *"--model second"*"model_reasoning_effort"*"high"*"Explain the error"*) echo "Selected model answered.";;
 *) exit 93;;
esac
"#).unwrap();
    let parent = ms.open(&["cat"]);
    let mut app = AppWindow::open_app(&ms);
    let button = "nav-new-task";
    let scene = app.describe_until(|s| s.find("pane", &parent).is_some() && s.find("button", button).is_some());
    right_click(&mut app, scene.center("button", button), "");
    assert_eq!(app.ask("context-choose Message Codex…"), "ok");
    assert_eq!(app.ask("paste Explain the errr"), "ok");
    key(&mut app, "down", 0x7b, 0, LEFT);
    assert_eq!(app.ask("paste o"), "ok");
    key(&mut app, "down", 0x24, 0, RETURN);
    assert!(described_text(&mut app).contains("ask card"), "a pending model list sent the draft");
    std::fs::write(ms.dir.join("home/release-list"), "").unwrap();
    let mut click = |kind, name| {
        let scene = app.describe_until(|s| s.find(kind, name).is_some());
        app.click_at(scene.center(kind, name));
    };
    click("composer", "model");
    click("option", "second");
    click("composer", "effort");
    click("option", "high");
    click("composer", "send");
    let shown = app.describe_until(|d| tabs(d).len() == 2);
    let helper = tabs(&shown)[1].clone();
    ms.wait_for_screen(&helper, |rows| rows.iter().any(|s| s.contains("Selected model answered.")));
    assert!(ms.ok(&["read", &helper, "--all"]).contains("Advice only"));
    assert_eq!(ms.ok(&["ask", "--parent", &parent, &format!("@{helper}"), "Continue"]), "Selected model answered.\n");
    assert!(ms.ok(&["read", &parent]).trim().is_empty());
    let hide = format!("{helper}.hide");
    let shown = app.describe_until(|s| s.find("button", &hide).is_some());
    app.click_at(shown.center("button", &hide));
    let shown = app.describe_until(|s| s.find("button", button).is_some());
    right_click(&mut app, shown.center("button", button), "");
    assert_eq!(app.ask("context-choose Message Codex…"), "ok");
    app.describe_until(|s| s.find("composer", "model").is_some());
    assert!(described_text(&mut app).contains("codex second@high"));
    assert!(described_text(&mut app).contains("ask card"));
}

#[test]
fn the_header_starts_a_conversation_and_the_same_card_takes_follow_ups() {
    let ms = Moonship::with_agents();
    std::fs::write(
        ms.dir.join("bin/codex"),
        r#"#!/bin/sh
[ "$1" = app-server ] && exit 1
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
    assert!(context_shown(&mut app).contains(&"Message Codex…".to_owned()));
    assert_eq!(app.ask("context-choose Message Codex…"), "ok");
    assert!(described_text(&mut app).contains("ask card"));
    assert_eq!(app.ask("paste Prepare example"), "ok");
    app.describe_until(|s| s.find("composer", "retry").is_some());
    key(&mut app, "down", 0x30, 0, ["\t"; 3]);
    assert!(described_text(&mut app).contains("assign card"));
    key(&mut app, "down", 0x24, 0, RETURN);
    let shown = app.describe_until(|d| tabs(d).len() == 2 && d.0.iter().any(|(kind, _, _)| kind == "popup"));
    let helper = tabs(&shown)[1].clone();
    ms.wait_for_screen(&helper, |rows| rows.iter().any(|s| s.contains("Example ready.")));
    assert_eq!(app.ask("paste Why here?"), "ok");
    let send = format!("{helper}.send");
    let scene = app.describe_until(|s| s.find("button", &send).is_some());
    app.click_at(scene.center("button", &send));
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

fn provider_pid(ms: &Moonship) -> String {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(pid) = std::fs::read_to_string(ms.dir.join("home/provider-pid"))
            && pid.trim().parse::<u32>().is_ok()
        {
            return pid.trim().to_owned();
        }
        assert!(Instant::now() < deadline, "the provider never started");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn assert_provider_exited(pid: &str) {
    let deadline = Instant::now() + Duration::from_secs(4);
    while Command::new("kill").args(["-0", pid]).stderr(Stdio::null()).status().unwrap().success() {
        assert!(Instant::now() < deadline, "the provider is still running");
        std::thread::sleep(Duration::from_millis(30));
    }
}

#[test]
fn closing_a_helper_releases_waiters_and_never_runs_a_queued_assignment() {
    let (ms, parent, id, helper) = delayed();
    let pid = provider_pid(&ms);
    let target = format!("@{helper}");
    let task = ms.ok(&["assign", "--parent", &parent, "--async", &target, "edit file"]);
    ms.ok(&["close", &helper]);
    assert_provider_exited(&pid);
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
    for (key, state, code) in [(id.as_str(), "failed", 1), (next.trim(), "paused", 3)] {
        let result = ms.run(&["answer", key, "--timeout", "5", "--json"]);
        assert_eq!(result.status.code(), Some(code), "{result:?}");
        assert!(String::from_utf8(result.stdout).unwrap().contains(&format!(r#""state":"{state}""#)));
    }
    ms.wait_for_screen(&helper, |rows| rows.iter().any(|s| s.contains("Paused") && s.contains("must not run")));
    ms.ok(&["unqueue", "--parent", &parent, next.trim()]);
    std::fs::write(ms.dir.join("home/go"), "").unwrap();
    assert_eq!(ms.ok(&["ask", "--parent", &parent, &target, "third"]), "three\n");
    let prompt = std::fs::read_to_string(ms.dir.join("home/request")).unwrap();
    assert!(!prompt.contains("must not run"), "{prompt}");
    assert!(prompt.contains("Sender: first") && prompt.contains("failed") && prompt.contains("partial changes"), "{prompt}");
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
        ("pi", r#"{"type":"message_end","message":{"role":"assistant","stopReason":"stop","content":[{"type":"text","text":"wrong"}]}}"#),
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
    std::fs::write(ms.dir.join("bin/codex"), "#!/bin/sh\nexit 1\n").unwrap();
    let parent = ms.open(&["/usr/bin/true"]);
    assert_eq!(ms.exit_code(&parent), Some(0));
    let mut app = AppWindow::open_app(&ms);
    let button = format!("{parent}.new-helper");
    let shown = app.describe_until(|d| d.find("button", &button).is_some());
    right_click(&mut app, shown.center("button", &button), "");
    assert_eq!(app.ask("context-choose Message Codex…"), "ok");
    assert_eq!(app.ask("paste my draft"), "ok");
    app.describe_until(|s| s.find("composer", "retry").is_some());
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
    let mut second = String::new();
    for n in 2..=66 {
        let message = format!("question {n}");
        last = ms.ok(&["ask", "--async", "--parent", &parent, &format!("@{id}"), &message]);
        if n == 2 {
            second.clone_from(&last);
        }
        assert_eq!(ms.ok(&["answer", last.trim()]).trim(), message);
    }
    assert_eq!(ms.ok(&["answer", receipt.trim()]), "start\n");
    assert!(!ms.run(&["answer", second.trim()]).status.success());
    let history = ms.ok(&["history", last.trim(), "--json"]);
    assert_eq!(history.matches("\"turn\":").count(), 64);
    assert!(history.contains("\"turn\":66"));
    assert_eq!(ms.ok(&["layout"]).matches("helper ").count(), 1);
}

#[test]
fn clarification_blocks_edits_until_the_correct_question_is_answered() {
    let ms = Moonship::with_agents();
    std::fs::write(
        ms.dir.join("bin/codex"),
        r#"#!/bin/sh
data=$(cat)
case "$data" in
    *"edit now") echo "Edited.";;
    *"Which file?"*"only lib.rs") echo "Understood.";;
    *) while ! test -f "$HOME/go"; do sleep .05; done
       token=$(printf '%s' "$data" | sed -n 's/.*"moonship":"\([0-9a-f]*\)".*/\1/p' | head -1)
       printf '{"moonship":"%s","clarify":"Which file?"}\n' "$token";;
esac
"#,
    )
    .unwrap();
    let parent = open_agent(&ms);
    let first = ms.ok(&["ask", "--parent", &parent, "--async", "codex", "review"]);
    let first = first.trim();
    let layout = ms.ok(&["layout"]);
    let helper = layout.lines().find_map(|s| s.strip_prefix("helper ")).unwrap().split_whitespace().next().unwrap();
    let task = ms.ok(&["assign", "--async", "--parent", &parent, &format!("@{helper}"), "edit now"]);
    std::fs::write(ms.dir.join("home/go"), "").unwrap();
    let question = ms.run(&["answer", first, "--json", "--timeout", "5"]);
    assert_eq!(question.status.code(), Some(3), "{question:?}");
    let text = String::from_utf8(question.stdout).unwrap();
    assert!(text.contains(r#""state":"needs_input""#) && text.contains("Which file?"), "{text}");
    assert!(text.contains(&format!("moonship reply --parent {parent} {first}")), "{text}");
    ms.wait_for_screen(helper, |lines| lines.iter().any(|line| line.contains("Which file?")));
    ms.crash_core();
    let paused = ms.run(&["answer", task.trim(), "--json", "--timeout", "0"]);
    assert!(String::from_utf8(paused.stdout).unwrap().contains(r#""state":"paused""#));
    assert!(!ms.run(&["resume-queue", "--parent", &parent, task.trim()]).status.success());
    assert_eq!(ms.ok(&["reply", "--parent", &parent, first, "only lib.rs"]), "Understood.\n");
    assert!(!ms.run(&["reply", "--parent", &parent, first, "a different file"]).status.success());
    ms.ok(&["resume-queue", "--parent", &parent, task.trim()]);
    assert_eq!(ms.ok(&["answer", task.trim(), "--timeout", "5"]), "Edited.\n");
}

#[test]
fn stopping_one_turn_preserves_the_helper_draft_and_pauses_later_work() {
    let (ms, parent, id, helper) = delayed();
    let pid = provider_pid(&ms);
    let next = ms.ok(&["assign", "--async", "--parent", &parent, &format!("@{helper}"), "second"]);
    ms.ok(&["write", &helper, "unfinished draft"]);
    let stopped = ms.run(&["cancel", "--parent", &parent, &id, "--json", "--timeout", "3"]);
    let json = String::from_utf8_lossy(&stopped.stdout);
    assert!(stopped.status.success() && json.contains(r#""state":"cancelled""#), "{stopped:?}");
    assert_provider_exited(&pid);
    let paused = ms.run(&["answer", next.trim(), "--json", "--timeout", "0"]);
    assert!(String::from_utf8(paused.stdout).unwrap().contains(r#""state":"paused""#));
    ms.wait_for_screen(&helper, |lines| lines.iter().any(|line| line.contains("Stopped")));
    assert!(ms.ok(&["read", &helper]).contains("unfinished draft"));
    std::fs::write(ms.dir.join("home/go"), "").unwrap();
    ms.ok(&["resume-queue", "--parent", &parent, next.trim()]);
    assert_eq!(ms.ok(&["answer", next.trim(), "--timeout", "5"]), "two\n");
    let prompt = std::fs::read_to_string(ms.dir.join("home/request")).unwrap();
    assert!(prompt.contains("Sender: first") && prompt.contains("stopped") && prompt.contains("partial changes"), "{prompt}");
    assert_eq!(ms.ok(&["ask", "--parent", &parent, &format!("@{helper}"), "third"]), "three\n");
}

#[test]
fn queued_edits_are_visible_and_can_be_removed_without_losing_a_question_or_draft() {
    let (ms, parent, id, helper) = delayed();
    let target = format!("@{helper}");
    let task = ms.ok(&["assign", "--parent", &parent, "--async", &target, "edit lib.rs"]);
    ms.ok(&["write", &helper, "third\rdraft to keep"]);
    let shows = |line: &str| line.contains("Edits allowed") && line.contains("edit lib.rs");
    let mut visible = String::new();
    for _ in 0..40 {
        visible = ms.ok(&["read", &helper]);
        if visible.lines().any(shows) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    assert!(visible.lines().any(shows), "{visible}");
    assert!(visible.lines().any(|s| s.contains("Ask") && s.contains("third")), "{visible}");
    assert!(visible.lines().all(|s| !s.contains("Working") || !s.contains("draft to keep")));
    ms.ok(&["write", &helper, "\x18"]); // Ctrl-X withdraws the selected pending message.
    let cancelled = ms.run(&["answer", task.trim(), "--json", "--timeout", "2"]);
    assert!(String::from_utf8(cancelled.stdout).unwrap().contains(r#""state":"cancelled""#));
    std::fs::write(ms.dir.join("home/go"), "").unwrap();
    assert_eq!(ms.ok(&["answer", &id]), "one\n");
    ms.wait_for_screen(&helper, |lines| lines.iter().any(|line| line.contains("three")));
    let transcript = ms.ok(&["read", &helper, "--all"]);
    assert!(transcript.contains("draft to keep") && transcript.contains("Replied · Turn 3"), "{transcript}");
    assert!(transcript.contains("Removed Turn 2"), "{transcript}");
}

#[test]
fn a_busy_helper_does_not_evict_another_conversations_instructions() {
    let ms = Moonship::with_agents();
    let parent = open_agent(&ms);
    std::fs::write(
        ms.dir.join("bin/codex"),
        r#"#!/bin/sh
data=$(cat)
case "$data" in
  *"anchor"*"check now") echo "remembered";;
  *"check now") echo "forgot";;
  *"history shortened"*"report gap") echo "shortened";;
  *) echo "OK";;
esac
"#,
    )
    .unwrap();
    let ask = |target: &str, text: &str| ms.ok(&["ask", "--parent", &parent, target, text]);
    let first = ms.ok(&["ask", "--async", "--parent", &parent, "codex", "anchor"]);
    ms.ok(&["answer", first.trim()]);
    let layout = ms.ok(&["layout"]);
    let a = layout.lines().find_map(|s| s.strip_prefix("helper ")).unwrap().split_whitespace().next().unwrap();
    ask(&format!("@{a}"), "another");
    ask("codex", "begin");
    let layout = ms.ok(&["layout"]);
    let b =
        layout.lines().filter_map(|s| s.strip_prefix("helper ")).map(|s| s.split_whitespace().next().unwrap()).find(|&id| id != a).unwrap();
    for _ in 0..64 {
        ask(&format!("@{b}"), "noise");
    }
    assert_eq!(ask(&format!("@{a}"), "check now"), "remembered\n");
    assert_eq!(ask(&format!("@{b}"), "report gap"), "shortened\n");
}

#[test]
fn antigravity_is_discovered_and_reads_one_private_message_from_stdin() {
    use std::os::unix::fs::PermissionsExt;
    let ms = Moonship::with_agents();
    let agy = ms.dir.join("home/.local/bin/agy");
    std::fs::create_dir_all(agy.parent().unwrap()).unwrap();
    std::fs::write(
        &agy,
        r#"#!/bin/sh
case "$*" in *PRIVATE*|*dangerously*) exit 30;; esac
case "$*" in *"--input-format stream-json"*"--output-format stream-json"*) ;; *) exit 31;; esac
case "$*" in *"--model gemini-4-neon-xhigh --effort xhigh"*) ;; *) exit 32;; esac
case "$*" in *"--mode plan"*"write_file(*)"*) ;; *) exit 33;; esac
IFS= read -r data || exit 34
case "$data" in
 *'"event":"user"'*'PRIVATE'*'fail'*) echo '{"event":"result","result":{"status":"ERROR","response":"do not return"}}';;
 *'"event":"user"'*'PRIVATE'*) echo '{"event":"result","result":{"status":"SUCCESS","response":"received"}}';;
 *) exit 35;;
esac
"#,
    )
    .unwrap();
    std::fs::set_permissions(&agy, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(ms.ok(&["agents"]).contains("program\tagy\tavailable"));
    let parent = open_agent(&ms);
    let ask = |body| ms.run(&["ask", "--parent", &parent, "--model", "gemini-4-neon-xhigh@xhigh", "agy", body]);
    let success = ask("PRIVATE\nquestion");
    assert!(success.status.success(), "{success:?}");
    assert_eq!(success.stdout, b"received\n");
    let layout = ms.ok(&["layout"]);
    let helper = layout.lines().find_map(|s| s.strip_prefix("helper ")).unwrap().split_whitespace().next().unwrap();
    assert!(facts_line(&ms, helper).contains(&format!("Gemini 4 Neon · XHigh @{helper} · Ask")));
    assert!(!ask("PRIVATE fail").status.success());
}

#[test]
fn agents_button_opens_installed_and_custom_providers_without_a_right_click() {
    use std::os::unix::fs::PermissionsExt;
    let ms = Moonship::with_agents();
    let extra = ms.dir.join("home/.config/moonship/agents/local-review");
    std::fs::create_dir_all(extra.parent().unwrap()).unwrap();
    for p in [&extra, &ms.dir.join("bin/agy")] {
        std::fs::write(p, "#!/bin/sh\ncat >/dev/null\necho 'Local reply'\n").unwrap();
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let parent = ms.open(&["cat"]);
    let mut app = AppWindow::open_app(&ms);
    let button = "nav-new-task";
    let shown = app.describe_until(|d| d.find("button", &format!("{parent}.new-helper")).is_some());
    assert!(shown.find("button", button).is_some(), "agent discovery requires a right click");
    app.click_at(shown.center("button", button));
    for provider in ["codex", "claude", "local-review", "agy"] {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let text=described_text(&mut app);
            if text.contains(&format!("inbox provider {provider} ")) { break; }
            assert!(Instant::now()<deadline,"missing {provider} in {text}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    key(&mut app,"down",0x35,0,["\u{1b}";3]);
    key(&mut app,"down",0x35,0,["\u{1b}";3]);
    // A quick-action menu still works from the same rail control.
    right_click(&mut app, shown.center("button", button), "");
    let menu = context_shown(&mut app);
    for label in ["Message Codex…", "Message local-review…", "Message Gemini · Antigravity…", "Message Claude Code…"] {
        assert!(menu.contains(&label.to_owned()), "{menu:?}");
    }
    assert_eq!(app.ask("context-choose Message local-review…"), "ok");
    assert!(described_text(&mut app).contains("ask card"));
    assert_eq!(app.ask("paste Try it"), "ok");
    key(&mut app, "down", 0x24, 0, RETURN);
    let shown = app.describe_until(|d| tabs(d).len() == 2);
    let helper = tabs(&shown)[1].clone();
    ms.wait_for_screen(&helper, |lines| lines.iter().any(|line| line.contains("Local reply")));
    assert!(ms.ok(&["read", &helper]).contains("Runs with your account permissions"));
    let hide = format!("{helper}.hide");
    let visible = app.describe_until(|d| d.find("button", &hide).is_some());
    app.click_at(visible.center("button", &hide));
    let shown = app.describe_until(|d| d.find("button", button).is_some() && d.find("popup", &helper).is_none());
    right_click(&mut app, shown.center("button", button), "");
    let resume = format!("Continue local-review @{helper}");
    let items = context_shown(&mut app);
    assert!(items.contains(&resume), "{items:?}");
    assert_eq!(app.ask(&format!("context-choose {resume}")), "ok");
    app.describe_until(|d| d.find("popup", &helper).is_some());
    assert_eq!(ms.ok(&["layout"]).matches("helper ").count(), 1);
}

#[test]
fn helper_reports_its_draft_mode_and_stops_with_ctrl_c_without_losing_the_conversation() {
    let (ms, _, id, helper) = delayed();
    ms.ok(&["write", &helper, "\tconsider edits"]);
    ms.wait_for_screen(&helper, |lines| lines.iter().any(|s| s.contains("Task › consider edits")));
    let task = facts_line(&ms, &helper);
    assert!(task.contains(&format!("Pi @{helper} · Task")), "{task}");
    ms.ok(&["write", &helper, "\x03"]);
    let result = ms.run(&["answer", &id, "--json", "--timeout", "4"]);
    assert!(String::from_utf8(result.stdout).unwrap().contains(r#""state":"cancelled""#));
    assert!(ms.ok(&["read", &helper]).contains("Task › consider edits"));
    std::fs::write(ms.dir.join("home/go"), "").unwrap();
    ms.ok(&["write", &helper, "\r"]);
    ms.wait_for_screen(&helper, |lines| lines.iter().any(|s| s.contains("Done · Turn 2")));
    let after = facts_line(&ms, &helper);
    assert!(after.contains(&format!("Pi @{helper} · Ask")), "{after}");
    assert!(ms.ok(&["status"]).contains("Task · Done · Turn 2"));
    assert!(ms.ok(&["read", &helper]).contains("Verify changes and tests"));
}

#[test]
fn an_async_result_waits_in_the_openers_inbox_until_it_is_collected() {
    let ms = Moonship::with_agents();
    std::fs::write(ms.dir.join("bin/codex"), "#!/bin/sh\ncat >/dev/null\necho 'Ready for review'\n").unwrap();
    let parent = ms.open(&[
        "sh",
        "-c",
        r#"
id=$(moonship ask --async codex review) || exit 1
for i in {1..30}; do
  moonship inbox --json | grep -q 'Ready for review' && break
  sleep .08
done
moonship history "$id" >/dev/null || exit 2
moonship inbox --json | grep -q "$id" || exit 3
echo 'inbox ready'
while [ ! -f "$HOME/collect" ]; do sleep .05; done
moonship answer "$id" || exit 4
test "$(moonship inbox --json)" = '[]' || exit 5
echo 'collected once'
"#,
    ]);
    ms.wait_for_screen(&parent, |lines| lines.iter().any(|l| l.contains("inbox ready")));
    ms.crash_core();
    let other = ms.open(&["sh", "-c", "moonship inbox --json"]);
    ms.wait_for_screen(&other, |lines| lines.contains(&"[]"));
    std::fs::write(ms.dir.join("home/collect"), "").unwrap();
    ms.wait_for_screen(&parent, |lines| lines.iter().any(|l| l.contains("collected once")));
    assert_eq!(ms.exit_code(&parent), Some(0));
}

#[test]
fn recalling_a_message_restores_the_draft_and_never_runs_the_old_edits() {
    let (ms, parent, _, helper) = delayed();
    let task = ms.ok(&[
        "assign",
        "--async",
        "--parent",
        &parent,
        &format!("@{helper}"),
        "revise this file after carefully checking every very long sentence in the current workspace",
    ]);
    ms.wait_for_screen(&helper, |lines| lines.iter().any(|l| l.contains("revise this")));
    let shown = ms.ok(&["read", &helper]);
    assert!(shown.contains("…") && shown.contains("Ctrl-E"), "{shown}");
    ms.ok(&["write", &helper, "unsent draft\x05"]);
    ms.wait_for_screen(&helper, |lines| lines.iter().any(|l| l.contains("workspace")));
    ms.ok(&["write", &helper, "!\r"]);
    ms.wait_for_screen(&helper, |lines| lines.iter().any(|l| l.contains("Ask › unsent draft")));
    let result = ms.run(&["answer", task.trim(), "--json", "--timeout", "0"]);
    assert!(String::from_utf8(result.stdout).unwrap().contains(r#""state":"cancelled""#));
    let history = ms.ok(&["history", task.trim(), "--json"]);
    assert!(history.contains(r#""task":true,"state":"queued","message":"revise"#) && history.contains("workspace!"), "{history}");
}

#[test]
fn a_helper_can_ask_its_sender_for_clarification_without_reverse_delegation() {
    let ms = Moonship::with_agents();
    std::fs::write(
        ms.dir.join("bin/codex"),
        r#"#!/bin/sh
input=$(cat)
token=$(printf '%s' "$input" | sed -n 's/.*"moonship":"\([0-9a-f]*\)".*/\1/p' | head -1)
case "$input" in
 *"Checked both files"*) echo "Review complete.";;
 *"Which files?"*)
   n=$(printf '%s' "$input" | sed -n 's/.*Question from claude @\([0-9]*\).*/\1/p' | head -1)
   printf '{"moonship":"%s","reply":"@%s","message":"both files"}\n' "$token" "$n";;
 *) printf '{"moonship":"%s","ask":"claude","message":"review the patch"}\n' "$token";;
esac
"#,
    )
    .unwrap();
    std::fs::write(
        ms.dir.join("bin/claude"),
        r#"#!/bin/sh
input=$(cat)
case "$input" in
  *"Which files?"*"both files"*) echo '{"type":"result","subtype":"success","is_error":false,"result":"Checked both files"}';;
  *) token=$(printf '%s' "$input" | sed -n 's/.*"moonship":"\([0-9a-f]*\)".*/\1/p' | head -1)
     echo '{"type":"result","subtype":"success","is_error":false,"result":"{\"moonship\":\"'"$token"'\",\"clarify\":\"Which files?\"}"}';;
esac
"#,
    )
    .unwrap();
    let parent = open_agent(&ms);
    assert_eq!(ms.ok(&["ask", "--parent", &parent, "--timeout", "8", "codex", "please review both files"]), "Review complete.\n");
    assert_eq!(ms.ok(&["layout"]).matches("helper ").count(), 2);
}

#[test]
fn clicking_the_delegation_opens_the_specific_child_and_preserves_the_senders_draft() {
    let ms = Moonship::with_agents();
    std::fs::write(
        ms.dir.join("bin/codex"),
        r#"#!/bin/sh
input=$(cat)
case "$input" in
 *"Reply from claude"*) echo "Reviewed";;
 *) token=$(printf '%s' "$input" | sed -n 's/.*"moonship":"\([0-9a-f]*\)".*/\1/p' | head -1)
    printf '{"moonship":"%s","ask":"claude","message":"review a file"}\n' "$token";;
esac
"#,
    )
    .unwrap();
    std::fs::write(
        ms.dir.join("bin/claude"),
        r#"#!/bin/sh
cat >/dev/null
echo '{"type":"result","subtype":"success","is_error":false,"result":"Review result"}'
"#,
    )
    .unwrap();
    let parent = open_agent(&ms);
    ms.ok(&["ask", "--parent", &parent, "codex", "review"]);
    let layout = ms.ok(&["layout"]);
    let helpers: Vec<_> =
        layout.lines().filter_map(|line| line.strip_prefix("helper ")).map(|s| s.split_whitespace().next().unwrap()).collect();
    let (a, b) = (helpers[0], helpers[1]);
    let (cw, ch) = Picture::render(&ms, a, 80, 24).cell;
    ms.ok(&["focus", a]);
    let mut app = AppWindow::open_app(&ms);
    let shown = app.describe_until(|d| d.find("popup", a).is_some());
    let [x, y, ..] = shown.find("pane", a).unwrap();
    assert_eq!(app.ask("paste keep my draft"), "ok");
    ms.wait_for_screen(a, |lines| lines.iter().any(|row| row.contains("keep my draft")));
    let screen = ms.ok(&["read", a]);
    let (row, line) = screen.lines().enumerate().find(|(_, l)| l.contains("Asked ")).unwrap();
    let col = line.chars().position(|c| c == '@').unwrap();
    app.click_at((x + col * cw + cw / 2, y + row * ch + ch / 2));
    app.describe_until(|d| d.find("popup", b).is_some());
    assert!(ms.ok(&["read", a]).contains("keep my draft"));
    assert!(!ms.ok(&["read", b]).contains("keep my draft"));
}

#[test]
fn while_waiting_the_card_keeps_up_with_external_queue_changes_and_the_previous_draft() {
    let ms = Moonship::with_agents();
    std::fs::write(
        ms.dir.join("bin/codex"),
        r#"#!/bin/sh
input=$(cat)
while ! test -f "$HOME/ready"; do sleep .05; done
token=$(printf '%s' "$input" | sed -n 's/.*"moonship":"\([0-9a-f]*\)".*/\1/p' | head -1)
printf '{"moonship":"%s","clarify":"Which account?"}\n' "$token"
"#,
    )
    .unwrap();
    let parent = open_agent(&ms);
    let first = ms.ok(&["ask", "--async", "--parent", &parent, "codex", "review"]);
    let layout = ms.ok(&["layout"]);
    let helper = layout.lines().find_map(|s| s.strip_prefix("helper ")).unwrap().split_whitespace().next().unwrap();
    ms.wait_for_screen(helper, |rows| rows.iter().any(|s| s.contains("Working")));
    ms.ok(&["write", helper, "later draft"]);
    std::fs::write(ms.dir.join("home/ready"), "").unwrap();
    ms.wait_for_screen(helper, |rows| rows.iter().any(|s| s.contains("Reply ›")));
    let task = ms.ok(&["assign", "--async", "--parent", &parent, &format!("@{helper}"), "check scopes"]);
    ms.wait_for_screen(helper, |rows| rows.iter().any(|s| s.contains("Paused") && s.contains("check scopes")));
    ms.ok(&["unqueue", "--parent", &parent, task.trim()]);
    ms.ok(&["cancel", "--parent", &parent, first.trim()]);
    ms.wait_for_screen(helper, |rows| rows.iter().any(|s| s.contains("Ask › later draft")) && rows.iter().all(|s| !s.contains("Paused")));
    assert!(!ms.ok(&["status"]).contains("blocked"));
}

#[test]
fn resuming_checks_the_opener_and_every_paused_task_against_its_current_permission() {
    let (ms, parent, id, helper) = delayed();
    std::fs::write(ms.dir.join("home/go"), "").unwrap();
    ms.ok(&["answer", &id]);
    std::fs::remove_file(ms.dir.join("home/go")).unwrap();
    let first = ms.ok(&["assign", "--async", "--parent", &parent, &format!("@{helper}"), "first"]);
    let active = ms.ok(&["ask", "--async", "--parent", &helper, "pi", "first"]);
    let layout = ms.ok(&["layout"]);
    let child = layout.lines().filter_map(|s| s.strip_prefix("helper ")).next_back().unwrap().split_whitespace().next().unwrap();
    let target = format!("@{child}");
    let queued = ms.ok(&["ask", "--async", "--parent", &helper, &target, "second"]);
    let task = ms.ok(&["assign", "--async", "--parent", &helper, &target, "third"]);
    assert!(!ms.run(&["cancel", active.trim()]).status.success(), "a receipt alone cannot change the queue");
    assert!(!ms.run(&["cancel", "--parent", &parent, active.trim()]).status.success());
    ms.ok(&["cancel", "--parent", &helper, active.trim(), "--timeout", "5"]);
    std::fs::write(ms.dir.join("home/go"), "").unwrap();
    ms.ok(&["answer", first.trim(), "--timeout", "5"]);
    std::fs::remove_file(ms.dir.join("home/go")).unwrap();
    ms.ok(&["ask", "--async", "--parent", &parent, &format!("@{helper}"), "advice"]);
    assert!(!ms.run(&["resume-queue", "--parent", &helper, queued.trim()]).status.success());
    assert!(ms.ok(&["history", task.trim(), "--json"]).matches(r#""state":"paused""#).count() == 2);
    std::fs::write(ms.dir.join("home/go"), "").unwrap();
    ms.ok(&["write", child, "\x12"]);
    assert_eq!(ms.ok(&["answer", task.trim(), "--timeout", "5"]), "three\n");
}

fn clarification() -> (Moonship, String, String, String) {
    let ms = Moonship::with_agents();
    std::fs::write(
        ms.dir.join("bin/codex"),
        r#"#!/bin/sh
input=$(cat)
case "$input" in
 *"Which file?"*) echo 'Reviewed lib.rs';;
 *) while ! test -f "$HOME/ready"; do sleep .04; done
    token=$(printf '%s' "$input" | sed -n 's/.*"moonship":"\([0-9a-f]*\)".*/\1/p' | head -1)
    printf '{"moonship":"%s","clarify":"Which file?"}\n' "$token";;
esac
"#,
    )
    .unwrap();
    let parent = ms.open(&[
        "sh",
        "-c",
        r#"
while ! test -f "$HOME/check"; do sleep .05; done
moonship inbox --json
"#,
    ]);
    let id = ms.ok(&["ask", "--async", "--parent", &parent, "codex", "review"]).trim().to_owned();
    let layout = ms.ok(&["layout"]);
    let helper = layout.lines().find_map(|s| s.strip_prefix("helper ")).unwrap().split_whitespace().next().unwrap().to_owned();
    ms.wait_for_screen(&helper, |lines| lines.iter().any(|l| l.contains("Working")));
    ms.ok(&["write", &helper, "\tedit later"]);
    std::fs::write(ms.dir.join("home/ready"), "").unwrap();
    ms.wait_for_screen(&helper, |lines| lines.iter().any(|l| l.contains("Reply ›")));
    (ms, parent, id, helper)
}

#[test]
fn a_user_clarification_delivers_the_answer_to_the_original_opener() {
    let (ms, parent, _, helper) = clarification();
    ms.ok(&["write", &helper, "lib.rs\r"]);
    ms.wait_for_screen(&helper, |rows| rows.iter().any(|s| s.contains("Reviewed lib.rs")));
    assert!(ms.ok(&["read", &helper]).contains("Task › edit later"));
    std::fs::write(ms.dir.join("home/check"), "").unwrap();
    assert_eq!(ms.exit_code(&parent), Some(0));
    let inbox = ms.ok(&["read", &parent, "--all"]);
    assert_eq!(inbox.matches("Reviewed lib.rs").count(), 1, "{inbox}");
    assert!(!inbox.contains("Which file?"), "{inbox}");
}

#[test]
fn a_reply_overtaken_by_an_agent_keeps_both_drafts_and_no_edit_permission() {
    let (ms, parent, id, helper) = clarification();
    ms.ok(&["write", &helper, "half reply"]);
    ms.wait_for_screen(&helper, |lines| lines.iter().any(|l| l.contains("Reply › half reply")));
    ms.ok(&["reply", "--parent", &parent, &id, "lib.rs"]);
    ms.wait_for_screen(&helper, |lines| lines.iter().any(|l| l.contains("Reviewed lib.rs")));
    assert!(ms.ok(&["read", &helper]).contains("Ask › half reply"));
    ms.ok(&["write", &helper, "\x15"]);
    ms.wait_for_screen(&helper, |lines| lines.iter().any(|l| l.contains("Task › edit later")));
    let history = ms.ok(&["history", &id, "--json"]);
    assert!(!history.contains("edit later") && !history.contains("half reply"), "{history}");
}

#[test]
#[ignore = "builds 0.1.14 for a Handoff with a running Helper"]
fn a_previous_version_helper_still_distinguishes_the_agent_from_the_user() {
    check_helper_handoff("v0.1.14");
}

#[test]
#[ignore = "builds 0.2.1 for a Handoff with a running Helper"]
fn a_previous_version_bridge_release_preserves_its_live_helper() {
    check_helper_handoff("v0.2.1");
}

fn check_helper_handoff(version: &str) {
    let ms = Moonship::with_agents();
    ms.install(&std::fs::read(version_at(version)).unwrap());
    std::fs::write(
        ms.dir.join("bin/codex"),
        r#"#!/bin/sh
cat >/dev/null
while ! test -f "$HOME/ready"; do sleep .05; done
echo "Reply from Codex"
"#,
    )
    .unwrap();
    let parent = open_agent(&ms);
    let first = ms.ok(&["ask", "--async", "--parent", &parent, "codex", "before update"]);
    let layout = ms.ok(&["layout"]);
    let helper = layout.lines().find_map(|s| s.strip_prefix("helper ")).unwrap().split_whitespace().next().unwrap();
    ms.wait_for_screen(helper, |rows| rows.iter().any(|l| l.contains("before update")));
    ms.install_update();
    ms.ok(&["handoff"]);
    std::fs::write(ms.dir.join("home/ready"), "").unwrap();
    assert_eq!(ms.ok(&["answer", first.trim(), "--timeout", "10"]), "Reply from Codex\n");
    assert_eq!(ms.ok(&["ask", "--parent", &parent, "--timeout", "10", &format!("@{helper}"), "after update"]), "Reply from Codex\n");
    let shown = ms.ok(&["read", helper, "--all"]);
    assert!(shown.contains("after update") && !shown.contains("You "), "{shown}");
}

/// Bots left in 0.17. What one has open stays a conversation.
#[test]
#[ignore = "builds 0.16.0 for a Handoff with the open question of a bot"]
fn a_previous_version_bot_keeps_its_open_conversation_as_an_ordinary_one() {
    let ms = Moonship::with_agents();
    ms.install(&std::fs::read(version_at("v0.16.0")).unwrap());
    std::fs::write(
        ms.dir.join("bin/codex"),
        r#"#!/bin/sh
input=$(cat)
case "$input" in
 *"Which file?"*"notes.txt"*"And the second?"*) echo "The second is empty";;
 *"Which file?"*"notes.txt"*) echo "The notes are short";;
 *) token=$(printf '%s' "$input" | sed -n 's/.*"moonship":"\([0-9a-f]*\)".*/\1/p' | head -1)
    printf '{"moonship":"%s","clarify":"Which file?"}\n' "$token";;
esac
"#,
    )
    .unwrap();
    let shell = ms.open(&["cat"]);
    let id = |list: &str, of: &str| {
        let (_, list) = list.split_once(&format!(r#""{of}":[{{"id":""#)).unwrap();
        list.split('"').next().unwrap().to_owned()
    };
    let list = ms.ok(&["projects", "list"]);
    let added = ms.ok(&["projects", "bot-add", &id(&list, "workspaces"), "Scout", "codex", "Read one file."]);
    let bot = id(&added, "bots");
    ms.ok(&["projects", "bot-run", &bot, ""]);
    let says = |text: &str| ms.wait_for_screen("2", |rows| rows.iter().any(|row| row.contains(text)));
    says("Reply ›");

    ms.install_update();
    ms.ok(&["handoff"]);
    let left = ms.run(&["projects", "bot-run", &bot, "notes.txt"]);
    assert!(String::from_utf8_lossy(&left.stderr).contains("left Moonship in 0.17"));
    ms.ok(&["write", "2", "notes.txt\r"]);
    says("The notes are short");
    ms.ok(&["write", "2", "And the second?\r"]);
    says("The second is empty");
    let now = ms.ok(&["projects", "list"]);
    assert!(now.contains(r#""bots":[]"#) && now.contains(r#""terminals":[1,2]"#), "{now}");
    ms.ok(&["shutdown"]);
    assert_eq!(ms.ok(&["restore"]).trim(), shell, "the conversation is no shell");
    assert_eq!(id(&ms.ok(&["projects", "list"]), "workspaces"), id(&list, "workspaces"));
}

#[test]
fn a_task_clarification_continues_only_the_original_scope_and_reports_paused_work() {
    let ms = Moonship::with_agents();
    let parent = open_agent(&ms);
    std::fs::write(
        ms.dir.join("bin/codex"),
        r#"#!/bin/sh
input=$(cat)
case "$*::$input" in
 *"history shortened"*"only lib.rs") exit 82;;
 *workspace-write*"only lib.rs") echo "Approved task continued";;
 *"only lib.rs") exit 81;;
 *"later") echo "Later answer";;
 *"Approved task continued"*"Later answer"*"order") echo "Correct order";;
 *"order") echo "Wrong order";;
 *) token=$(printf '%s' "$input" | sed -n 's/.*"moonship":"\([0-9a-f]*\)".*/\1/p' | head -1)
    printf '{"moonship":"%s","clarify":"Which file?"}\n' "$token";;
esac
"#,
    )
    .unwrap();
    let first = ms.ok(&["assign", "--async", "--parent", &parent, "codex", "edit one file"]);
    let first = first.trim();
    assert_eq!(ms.run(&["answer", first, "--timeout", "5"]).status.code(), Some(3));
    let layout = ms.ok(&["layout"]);
    let helper = layout.lines().find_map(|s| s.strip_prefix("helper ")).unwrap().split_whitespace().next().unwrap();
    let queued = ms.ok(&["ask", "--async", "--parent", &parent, &format!("@{helper}"), "later"]);
    ms.wait_for_screen(helper, |rows| rows.iter().any(|s| s.contains("Reply ›")));
    ms.ok(&["write", helper, "wrong\x15\t"]);
    ms.wait_for_screen(helper, |rows| rows.iter().all(|s| !s.contains("wrong")));
    let screen = ms.ok(&["read", helper]);
    assert!(screen.contains("Reply") && screen.contains("Continue Task") && screen.contains("Edits allowed"), "{screen}");
    assert!(ms.ok(&["status"]).contains("1 paused"));
    let inbox = ms.ok(&["inbox", "--parent", &parent, "--json"]);
    assert!(inbox.contains(first) && inbox.contains("Which file?"), "{inbox}");
    assert_eq!(ms.ok(&["reply", "--parent", &parent, first, "only lib.rs"]), "Approved task continued\n");
    assert!(ms.ok(&["status"]).contains("1 paused"));
    let pending = ms.ok(&["inbox", "--parent", &parent, "--json"]);
    assert!(
        pending.contains(queued.trim())
            && pending.contains("paused")
            && !pending.contains(first)
            && !pending.contains("Approved task continued"),
        "{pending}"
    );
    ms.ok(&["resume-queue", "--parent", &parent, queued.trim()]);
    assert_eq!(ms.ok(&["answer", queued.trim()]), "Later answer\n");
    assert_eq!(ms.ok(&["ask", "--parent", &parent, &format!("@{helper}"), "order"]), "Correct order\n");
    assert!(ms.ok(&["history", first, "--json"]).contains(r#""turn":4"#));
}

#[test]
fn cancelling_a_delegation_also_unblocks_the_card_waiting_for_its_answer() {
    for blocked in [false, true] {
        let ms = Moonship::with_agents();
        std::fs::write(
            ms.dir.join("bin/codex"),
            r#"#!/bin/sh
input=$(cat)
token=$(printf '%s' "$input" | sed -n 's/.*"moonship":"\([0-9a-f]*\)".*/\1/p' | head -1)
case "$input" in
 *"Which file?"*"relay") printf '{"moonship":"%s","clarify":"Which file for this task?"}\n' "$token";;
 *"Which file?"*) touch "$HOME/waiting"; sleep 45;;
 *"nested") printf '{"moonship":"%s","clarify":"Which file?"}\n' "$token";;
 *) printf '{"moonship":"%s","ask":"codex","message":"nested"}\n' "$token";;
esac
"#,
        )
        .unwrap();
        let parent = open_agent(&ms);
        let first = ms.ok(&["ask", "--async", "--parent", &parent, "codex", if blocked { "relay" } else { "review" }]);
        if blocked {
            assert_eq!(ms.run(&["answer", first.trim(), "--timeout", "6"]).status.code(), Some(3));
        } else {
            for _ in 0..100 {
                if ms.dir.join("home/waiting").exists() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
        }
        let layout = ms.ok(&["layout"]);
        let child = layout.lines().filter_map(|s| s.strip_prefix("helper ")).next_back().unwrap().split_whitespace().next().unwrap();
        ms.wait_for_screen(child, |lines| lines.iter().any(|l| l.contains("Reply ›")));
        ms.ok(&["cancel", "--parent", &parent, first.trim(), "--timeout", "6"]);
        ms.wait_for_screen(child, |lines| lines.iter().any(|l| l.contains("Question dismissed")));
        assert!(!ms.ok(&["status"]).contains("blocked"));
    }
}

#[test]
fn the_cli_and_agent_guide_explain_how_to_continue_and_stop_a_turn() {
    let ms = Moonship::with_agents();
    for guide in [ms.ok(&["help"]), ms.ok(&["skill", "show"])] {
        for term in ["inbox", "reply", "unqueue", "resume-queue", "cancel", "exit 3", "--parent"] {
            assert!(guide.to_lowercase().contains(term), "missing {term}");
        }
    }
}

#[test]
fn a_narrow_helper_wraps_prose_without_changing_the_collected_reply_or_code() {
    let ms = Moonship::with_agents();
    let parent = open_agent(&ms);
    let reply = "Dosya 23.58 ile 00.03 arasındaki dakika farkını doğru hesaplıyor. Gecenin sonunda beklenen sonuç 5 dakika.";
    std::fs::write(
        ms.dir.join("bin/codex"),
        format!("#!/bin/sh\ncat >/dev/null\nwhile ! test -f \"$HOME/go\"; do sleep .04; done\nprintf '%s\\n' '{reply}'\n"),
    )
    .unwrap();
    let id = ms.ok(&["ask", "--parent", &parent, "--async", "codex", "check"]);
    let layout = ms.ok(&["layout"]);
    let helper = layout.lines().find_map(|s| s.strip_prefix("helper ")).unwrap().split_whitespace().next().unwrap();
    ms.ok(&["resize", helper, "44", "32"]);
    std::fs::write(ms.dir.join("home/go"), "").unwrap();
    assert_eq!(ms.ok(&["answer", id.trim(), "--timeout", "5"]).trim(), reply);
    let screen = ms.ok(&["read", helper]);
    assert!(reply.split_whitespace().all(|word| screen.lines().any(|row| row.contains(word))), "{screen}");
}

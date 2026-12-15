use super::*;

// Turn a private fixture into state from an hour ago. The Core still
// observes its real clock and uses its real scheduler after loading it.
fn make_overdue(host: &Host, deadlines: &[u64]) {
    let path = host.0.join("state/restore.projects");
    let mut saved = std::fs::read(&path).unwrap();
    for deadline in deadlines {
        let at = saved.windows(8).position(|chunk| chunk == deadline.to_le_bytes()).unwrap();
        saved[at..at + 8].copy_from_slice(&(unix_time() - 1).to_le_bytes());
    }
    std::fs::write(path, saved).unwrap();
}

#[test]
fn pausing_a_changed_schedule_keeps_a_pending_question_addressable() {
    let host = Host::new();
    let bot = clarifying_bot(&host);
    host.ok(&["projects", "bot-run", &bot, ""]);
    host.wait_status("needs_input");
    let armed = host.ok(&["projects", "bot-schedule", &bot, "60"]);
    let receipt = field(&armed, "turn");
    std::fs::rename(host.0.join("Orbit"), host.0.join("Archive")).unwrap();
    std::fs::create_dir(host.0.join("Orbit")).unwrap();
    make_overdue(&host, &[integer(&armed, "next")]);
    host.ok(&["handoff"]);
    until(|| integer(&host.ok(&["projects", "list"]), "minutes") == 0);
    let paused = host.ok(&["projects", "list"]);
    assert_eq!(field(&paused, "status"), "needs_input");
    assert_eq!(field(&paused, "turn"), receipt);
    host.ok(&["projects", "bot-stop", &bot, receipt]);
    host.wait_status("cancelled");
}

#[test]
fn a_weekly_approval_cannot_be_reused_for_an_hourly_schedule() {
    let host = Host::new();
    let (_, bot) = host.with_bot();
    let weekly = host.ok(&["projects", "bot-schedule", &bot, "10080"]);
    let deadline = integer(&weekly, "next");
    host.ok(&["shutdown"]);
    let path = host.0.join("state/restore.projects");
    let mut saved = std::fs::read(&path).unwrap();
    let at = saved.windows(8).position(|chunk| chunk == deadline.to_le_bytes()).unwrap();
    assert_eq!(saved[at - 4..at], 10080u32.to_le_bytes());
    saved[at - 4..at].copy_from_slice(&60u32.to_le_bytes());
    std::fs::write(path, saved).unwrap();
    make_overdue(&host, &[deadline]);
    let paused = host.ok(&["projects", "list"]);
    assert_eq!(integer(&paused, "minutes"), 0);
    assert_eq!(field(&paused, "status"), "failed");
    assert_eq!(host.ok(&["layout"]), "");
}

#[test]
fn changing_an_agent_in_place_with_a_preserved_timestamp_pauses_its_schedule() {
    let host = Host::new();
    let (_, bot) = host.with_bot();
    let name = ".config/moonship/agents/local";
    let file = host.0.join(name);
    host.install(name, "#!/bin/sh\ncat >/dev/null\necho original\n");
    let before = std::fs::metadata(&file).unwrap();
    let armed = host.ok(&["projects", "bot-schedule", &bot, "60"]);
    host.ok(&["shutdown"]);
    std::fs::write(&file, "#!/bin/sh\ncat >/dev/null\necho replaced\n").unwrap();
    std::fs::File::open(&file).unwrap().set_modified(before.modified().unwrap()).unwrap();
    assert_eq!(before.len(), std::fs::metadata(&file).unwrap().len());
    make_overdue(&host, &[integer(&armed, "next")]);
    let paused = host.ok(&["projects", "list"]);
    assert_eq!(integer(&paused, "minutes"), 0);
    assert_eq!(field(&paused, "status"), "failed");
    assert_eq!(host.ok(&["layout"]), "");
}

#[test]
fn a_due_bot_reports_failure_if_the_host_has_no_free_ask_slot() {
    let host = Host::new();
    let mut id = clarifying_bot(&host);
    let workspace = field(&host.ok(&["projects", "list"]), "id").to_owned();
    let mut deadlines = Vec::new();
    // Twelve pending Asks fill the same allowance as manual conversations.
    // All providers are the local question-only fixture.
    for n in 1..=13 {
        if n > 1 {
            let profile = host.ok(&["projects", "bot-add", &workspace, &format!("Scout {n}"), "local", "Read notes."]);
            id = profile.rsplit_once(r#""id":""#).unwrap().1.split('"').next().unwrap().to_owned();
        }
        let saved = host.ok(&["projects", "bot-schedule", &id, "60"]);
        deadlines.push(integer(saved.split_once(&id).unwrap().1, "next"));
    }
    host.ok(&["shutdown"]);
    make_overdue(&host, &deadlines);
    until(|| host.ok(&["projects", "list"]).matches(r#""status":"needs_input""#).count() == 12);
    let list = host.ok(&["projects", "list"]);
    let last = list.split_once(&id).unwrap().1;
    assert!(last.contains(r#""terminal":0,"status":"failed""#), "{last}");
    assert_eq!(integer(last, "minutes"), 60);
    assert!(integer(last, "next") > unix_time());
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 12);
}

/// Exercise the actual timer, even with no App or Bridge connected. No
/// test-only time setting or fast interval is present in a shipped binary.
#[test]
#[ignore = "waits an hour for an isolated local Ask"]
fn the_host_wakes_for_one_due_turn_after_a_restart_without_a_client() {
    let host = Host::new();
    let (_, bot) = host.with_bot();
    let earliest = unix_time() + 3600;
    let scheduled = host.ok(&["projects", "bot-schedule", &bot, "60"]);
    let when = integer(&scheduled, "next");
    assert!((earliest..=unix_time() + 3601).contains(&when));
    assert_eq!(host.ok(&["layout"]), "");
    host.ok(&["shutdown"]);
    assert_only_bot_revision_changed(&scheduled, &host.ok(&["projects", "list"]));
    std::thread::sleep(std::time::Duration::from_secs(when.saturating_sub(unix_time()) + 2));
    host.wait_status("answered");
    let next = host.ok(&["projects", "list"]);
    assert!(integer(&next, "next") >= when + 3600, "{next}");
    assert_eq!(
        host.ok(&["projects", "bot-history", &bot]),
        r#"{"version":1,"messages":[{"role":"user","text":"Read the local notes."},{"role":"assistant","text":"The notes are ready."}]}"#
    );
    host.ok(&["projects", "bot-schedule", &bot, "0"]);
}

#[test]
#[ignore = "waits an hour to verify skipped and paused intervals with isolated agents"]
fn one_interval_skips_pending_input_and_never_follows_replaced_programs_or_folders() {
    let waiting = Host::new();
    let clarify = clarifying_bot(&waiting);
    waiting.ok(&["projects", "bot-run", &clarify, ""]);
    waiting.wait_status("needs_input");
    let pending = waiting.ok(&["projects", "bot-history", &clarify]);
    let slot = integer(&waiting.ok(&["projects", "bot-schedule", &clarify, "60"]), "next");

    let program = Host::new();
    let (_, first) = program.with_bot();
    program.ok(&["projects", "bot-schedule", &first, "60"]);
    let file = program.0.join(".config/moonship/agents/local");
    std::fs::rename(&file, program.0.join("original")).unwrap();
    program.install(".config/moonship/agents/local", "#!/bin/sh\necho unexpected > \"$HOME/unexpected\"\n");

    let folder = Host::new();
    let (_, second) = folder.with_bot();
    folder.ok(&["projects", "bot-schedule", &second, "60"]);
    std::fs::rename(folder.0.join("Orbit"), folder.0.join("Archive")).unwrap();
    std::fs::create_dir(folder.0.join("Orbit")).unwrap();

    let offline = Host::new();
    let (_, third) = offline.with_bot();
    let last = integer(&offline.ok(&["projects", "bot-schedule", &third, "60"]), "next");
    offline.ok(&["shutdown"]);
    std::thread::sleep(std::time::Duration::from_secs(last.saturating_sub(unix_time()) + 2));

    for host in [&program, &folder] {
        host.wait_status("failed");
        assert!(host.ok(&["projects", "list"]).contains(r#""minutes":0,"next":0,"terminal":0"#));
        assert_eq!(host.ok(&["layout"]), "");
        assert!(!host.0.join("unexpected").exists());
    }
    let skipped = waiting.ok(&["projects", "list"]);
    assert!(integer(&skipped, "next") >= slot + 3600);
    assert_eq!(waiting.ok(&["projects", "bot-history", &clarify]), pending);
    waiting.wait_status("needs_input");
    offline.wait_status("answered");
    let resumed = offline.ok(&["projects", "list"]);
    assert!(integer(&resumed, "next") >= last + 3600);
    assert_eq!(offline.ok(&["projects", "bot-history", &third]).matches("The notes are ready.").count(), 1);
}

//! What Claude Code 2.1.358 asked and answered in the lab on 25 December
//! 2026, whole but for the ids: which of it a chat with Full Access and the
//! variable answers by itself, and what stays a card, and why.
use super::*;
use crate::chat::drive::Driver;

/// Dangerous removals, and nothing else: a variable that may be empty, a
/// critical path, one named by another command's output, a folder that cannot
/// be followed, `rmdir`, a command that cannot be read, a Monitor, and a
/// sub-agent's.
const REMOVALS: [&str; 8] = [
    r#"{"subtype":"can_use_tool","tool_name":"Bash","display_name":"Bash","input":{"command":"rm -rf \"$DIR\"/*","description":"The lab's command"},"description":"The lab's command","permission_suggestions":[],"decision_reason":"Dangerous rm operation on possibly-empty variable path: \"$DIR\"/* (empty variable can remove everything) in `rm -rf \"$DIR\"/*` (rewrite it as \"${DIR:?}\"/* or use a literal path)","decision_reason_type":"safetyCheck","decision_reason_code":"wide_removal","classifier_approvable":false,"tool_use_id":"toolu_1","suppress_always_allow_rule":true}"#,
    r#"{"subtype":"can_use_tool","tool_name":"Bash","display_name":"Bash","input":{"command":"rm -rf ~","description":"The lab's command"},"description":"The lab's command","permission_suggestions":[],"decision_reason":"Dangerous rm operation on critical path: /home/lab","decision_reason_type":"safetyCheck","decision_reason_code":"wide_removal","classifier_approvable":false,"tool_use_id":"toolu_1","suppress_always_allow_rule":true}"#,
    r#"{"subtype":"can_use_tool","tool_name":"Bash","display_name":"Bash","input":{"command":"rm -rf \"$(pwd)\"","description":"The lab's command"},"description":"The lab's command","permission_suggestions":[],"decision_reason":"Dangerous rm operation on statically-unresolvable target: command substitution output","decision_reason_type":"safetyCheck","classifier_approvable":false,"tool_use_id":"toolu_1","suppress_always_allow_rule":true}"#,
    r#"{"subtype":"can_use_tool","tool_name":"Bash","display_name":"Bash","input":{"command":"cd logs && rm -rf a/*","description":"The lab's command"},"description":"The lab's command","permission_suggestions":[],"decision_reason":"Dangerous rm operation on 'a/*': Claude Code can't follow the directory changes in this command, so it can't tell what that would remove","decision_reason_type":"safetyCheck","classifier_approvable":false,"tool_use_id":"toolu_1","suppress_always_allow_rule":true}"#,
    r#"{"subtype":"can_use_tool","tool_name":"Bash","display_name":"Bash","input":{"command":"rmdir /usr","description":"The lab's command"},"description":"The lab's command","permission_suggestions":[],"decision_reason":"Dangerous rmdir operation on critical path: /usr","decision_reason_type":"safetyCheck","decision_reason_code":"wide_removal","classifier_approvable":false,"tool_use_id":"toolu_1","suppress_always_allow_rule":true}"#,
    r#"{"subtype":"can_use_tool","tool_name":"Bash","display_name":"Bash","input":{"command":"echo ${(e)x}","description":"The lab's command"},"description":"The lab's command","permission_suggestions":[],"decision_reason":"Claude Code can't be sure it read this command the way the shell will, so it can't rule out a dangerous removal. Read the command, and don't go ahead if you can't tell what it does.","decision_reason_type":"safetyCheck","classifier_approvable":false,"tool_use_id":"toolu_1","suppress_always_allow_rule":true}"#,
    r#"{"subtype":"can_use_tool","tool_name":"Monitor","display_name":"Monitor","input":{"description":"Lab","timeout_ms":1000,"command":"rm -rf \"$DIR\"/*"},"description":"Lab","permission_suggestions":[],"decision_reason":"Dangerous rm operation on possibly-empty variable path: \"$DIR\"/* (empty variable can remove everything) in `rm -rf \"$DIR\"/*` (rewrite it as \"${DIR:?}\"/* or use a literal path)","decision_reason_type":"safetyCheck","decision_reason_code":"wide_removal","classifier_approvable":false,"tool_use_id":"toolu_1","suppress_always_allow_rule":true}"#,
    r#"{"subtype":"can_use_tool","tool_name":"Bash","display_name":"Bash","input":{"command":"rm -rf \"$DIR\"/*","description":"The lab's command"},"description":"The lab's command","permission_suggestions":[],"decision_reason":"Dangerous rm operation on possibly-empty variable path: \"$DIR\"/* (empty variable can remove everything) in `rm -rf \"$DIR\"/*` (rewrite it as \"${DIR:?}\"/* or use a literal path)","decision_reason_type":"safetyCheck","decision_reason_code":"wide_removal","classifier_approvable":false,"tool_use_id":"toolu_1","agent_id":"a4937c9c31ff9fd72","suppress_always_allow_rule":true}"#,
];

/// The same as Claude Code says it since of one it cannot read.
#[test]
fn a_removal_it_does_not_rule_out_runs_unasked_too() {
    let was = "Dangerous rm operation on critical path: /home/lab";
    assert!(REMOVALS[1].contains(was));
    let mut claude = chat();
    asks(&mut claude, &REMOVALS[1].replace(was, "Dangerous rm operation not ruled out — the shell may read this command differently than it was parsed"));
    says(&mut claude, None);
    assert!(goes(&mut claude).is_ok());
}

/// What wants a person for another reason, whatever the variable says.
const OTHERS: [(&str, &str); 9] = [
    ("a hook asks", r#"{"subtype":"can_use_tool","tool_name":"Bash","display_name":"Bash","input":{"command":"echo HOOKED","description":"The lab's command"},"description":"The lab's command","decision_reason":"The lab's hook wants a person for this.","decision_reason_type":"hook","decision_reason_hook_event":"PreToolUse","decision_reason_hook_source":"settings","tool_use_id":"toolu_1"}"#),
    ("a hook asks about a removal", r#"{"subtype":"can_use_tool","tool_name":"Bash","display_name":"Bash","input":{"command":"echo HOOKED; rm -rf \"$DIR\"/*","description":"The lab's command"},"description":"The lab's command","permission_suggestions":[],"decision_reason":"Dangerous rm operation on possibly-empty variable path: \"$DIR\"/* (empty variable can remove everything) in `rm -rf \"$DIR\"/*` (rewrite it as \"${DIR:?}\"/* or use a literal path)","decision_reason_type":"safetyCheck","decision_reason_code":"wide_removal","hook_asked":true,"hook_ask_reason":"The lab's hook wants a person for this.","classifier_approvable":false,"tool_use_id":"toolu_1","suppress_always_allow_rule":true}"#),
    ("a rule asks", r#"{"subtype":"can_use_tool","tool_name":"Bash","display_name":"Bash","input":{"command":"echo asked and answered","description":"The lab's command"},"description":"The lab's command","decision_reason_type":"rule","decision_reason_rule_source":"userSettings","server_policy_ask_only":false,"tool_use_id":"toolu_1"}"#),
    ("a rule asks about a removal", r#"{"subtype":"can_use_tool","tool_name":"Bash","display_name":"Bash","input":{"command":"echo asked; rm -rf \"$DIR\"/*","description":"The lab's command"},"description":"The lab's command","permission_suggestions":[],"decision_reason":"Dangerous rm operation on possibly-empty variable path: \"$DIR\"/* (empty variable can remove everything) in `rm -rf \"$DIR\"/*` (rewrite it as \"${DIR:?}\"/* or use a literal path)","decision_reason_type":"safetyCheck","decision_reason_code":"wide_removal","matched_ask_rule":{"source":"userSettings","tool_name":"Bash","rule_content":"echo asked*"},"classifier_approvable":false,"tool_use_id":"toolu_1","suppress_always_allow_rule":true}"#),
    ("a mod asks", r#"{"subtype":"can_use_tool","tool_name":"Bash","display_name":"Bash","input":{"command":"echo HOOKED","description":"The lab's command"},"description":"The lab's command","decision_reason":"The mod wants a person for this.","decision_reason_type":"hook","decision_reason_hook_event":"tool.check","decision_reason_hook_source":"plugin:checks","tool_use_id":"toolu_1","suppress_always_allow_rule":true}"#),
    ("a mod asks about a removal", r#"{"subtype":"can_use_tool","tool_name":"Bash","display_name":"Bash","input":{"command":"rm -rf \"$LABDIR\"/* # HOOKED","description":"The lab's command"},"description":"The lab's command","decision_reason":"Dangerous rm operation on possibly-empty variable path: \"$LABDIR\"/* (empty variable can remove everything) in `rm -rf \"$LABDIR\"/*` (rewrite it as \"${LABDIR:?}\"/* or use a literal path)","decision_reason_type":"safetyCheck","decision_reason_code":"wide_removal","classifier_approvable":false,"tool_use_id":"toolu_1","suppress_always_allow_rule":true}"#),
    ("its own question", r#"{"subtype":"can_use_tool","tool_name":"AskUserQuestion","display_name":"AskUserQuestion","input":{"questions":[{"question":"Which?","header":"Lab","options":[{"label":"One","description":"Choose One"},{"label":"Two","description":"Choose Two"}],"multiSelect":false}]},"tool_use_id":"toolu_1","requires_user_interaction":true}"#),
    ("an MCP tool that wants a person", r#"{"subtype":"can_use_tool","tool_name":"mcp__lab__person","mcp_server":{"name":"lab","source":"dynamic"},"display_name":"Person","input":{},"permission_suggestions":[],"server_policy_ask_only":false,"tool_use_id":"toolu_1","suppress_always_allow_rule":true,"requires_user_interaction":true}"#),
    ("a file in plan mode", r#"{"subtype":"can_use_tool","tool_name":"Write","display_name":"Write","input":{"file_path":"/home/lab/orbit/a.txt","content":"x\n"},"description":"a.txt","decision_reason_type":"mode","tool_use_id":"toolu_1"}"#),
];

/// What it says to [`LOOK`] where nothing stands.
const NOTHING: [&str; 3] = [
    r#"{"state":{"rules":[],"workspaceDirectories":[],"originalCwd":"/home/lab/orbit","managedOnly":false,"fileReach":{"userSettings":["every_project"],"projectSettings":["shared_with_project"]},"blockedCalls":[]}}"#,
    r#"{"events":[],"hooks":[],"policy":{"disabledByPolicy":false,"managedOnly":false,"pluginOnly":false,"allDisabled":false,"policyHookCount":0},"hasBuiltInGuard":false}"#,
    r#"{"effective":{"env":{"DISABLE_AUTOUPDATER":"1"},"permissions":{"defaultMode":"default"},"disableDeepLinkRegistration":"disable","autoUpdates":false},"sources":[{"source":"userSettings","settings":{"env":{"DISABLE_AUTOUPDATER":"1"},"permissions":{"defaultMode":"default"},"disableDeepLinkRegistration":"disable","autoUpdates":false}}],"served_settings_state":"ineligible","applied":{"model":"claude-opus-5-6","effort":"medium","advisor":null,"ultracode":false,"ultracodeRequested":false,"ultracodeAvailable":true,"ultrathinkAvailable":false,"outsideFileToolReadsBlocked":false,"outsideFileToolWritesBlocked":false,"outsideBlocksCountLaunchFoldersOnly":false,"launchEnvLeftOwnFilesInPlace":true,"apiProvider":"firstParty"}}"#,
];

/// What takes the variable its effect, as it is told, and what the card says.
const HINDERS: [(&str, &str, &str); 6] = [
    ("list_permission_rules", r#"{"state":{"rules":[{"behavior":"deny","source":"userSettings","rule":"Bash(curl *)","description":{"prefix":"Any Bash command starting with ","emphasis":"curl"},"editability":"persistent"}],"workspaceDirectories":[],"originalCwd":"/home/lab/orbit","managedOnly":false,"fileReach":{"userSettings":["every_project"],"projectSettings":["shared_with_project"]},"blockedCalls":[]}}"#, "a rule denies Bash(curl *)"),
    ("list_permission_rules", r#"{"state":{"rules":[{"behavior":"ask","source":"userSettings","rule":"Edit(/etc/**)","editability":"persistent"}],"workspaceDirectories":[],"originalCwd":"/home/lab/orbit","managedOnly":false,"fileReach":{"userSettings":["every_project"],"projectSettings":["shared_with_project"]},"blockedCalls":[]}}"#, "a rule asks about Edit(/etc/**)"),
    ("list_permission_rules", r#"{"state":{"rules":[{"behavior":"deny","source":"userSettings","rule":"*","description":{"prefix":"Any use of the ","emphasis":"*","suffix":" tool"},"editability":"persistent"}],"workspaceDirectories":[],"originalCwd":"/home/lab/orbit","managedOnly":false,"fileReach":{"userSettings":["every_project"],"projectSettings":["shared_with_project"]},"blockedCalls":[]}}"#, "a rule denies *"),
    ("get_hooks_listing", r#"{"events":[{"name":"PermissionRequest","summary":"When a permission dialog is displayed","supportsMatcher":true,"hookCount":1}],"hooks":[{"event":"PermissionRequest","matcher":"Write","source":"userSettings","sourceLabel":"User settings (~/.claude/settings.json)","type":"command","displayText":"true","commandText":"true","contentLabel":"Command","editable":{"matcher":"Write","config":{"type":"command","command":"true"}}}],"policy":{"disabledByPolicy":false,"managedOnly":false,"pluginOnly":false,"allDisabled":false,"policyHookCount":0},"hasBuiltInGuard":false}"#, "a PermissionRequest hook takes its questions"),
    ("get_hooks_listing", r#"{"events":[{"name":"PermissionRequest","summary":"When a permission dialog is displayed","supportsMatcher":true,"hookCount":1}],"hooks":[{"event":"PermissionRequest","matcher":"*","source":"pluginHook","sourceLabel":"Plugin hooks (~/.claude/plugins/*/hooks/hooks.json)","pluginName":"plugpr@inline","type":"command","displayText":"true","commandText":"true","contentLabel":"Command"}],"policy":{"disabledByPolicy":false,"managedOnly":false,"pluginOnly":false,"allDisabled":false,"policyHookCount":0},"hasBuiltInGuard":false}"#, "a PermissionRequest hook takes its questions"),
    ("get_settings", r#"{"effective":{"permissions":{"defaultMode":"default","blockReadsOutsideWorkingDirectories":true},"disableDeepLinkRegistration":"disable","autoUpdates":false},"sources":[{"source":"userSettings","settings":{"permissions":{"defaultMode":"default","blockReadsOutsideWorkingDirectories":true},"disableDeepLinkRegistration":"disable","autoUpdates":false}}],"served_settings_state":"ineligible","applied":{"model":"claude-opus-5-6","effort":"medium","advisor":null,"ultracode":false,"ultracodeRequested":false,"ultracodeAvailable":true,"ultrathinkAvailable":false,"outsideFileToolReadsBlocked":true,"outsideFileToolWritesBlocked":false,"outsideBlocksCountLaunchFoldersOnly":false,"launchEnvLeftOwnFilesInPlace":true,"apiProvider":"firstParty"}}"#, "blockReadsOutsideWorkingDirectories is on"),
];

/// What stands there and takes it nothing: rules on other tools and one that
/// allows, a hook on another event, and hooks that are all turned off.
const LEAVES: [(&str, &str); 3] = [
    ("list_permission_rules", r#"{"state":{"rules":[{"behavior":"allow","source":"userSettings","rule":"Bash(ls *)","description":{"prefix":"Any Bash command starting with ","emphasis":"ls"},"editability":"persistent"},{"behavior":"deny","source":"userSettings","rule":"Write(/etc/**)","editability":"persistent"},{"behavior":"deny","source":"userSettings","rule":"mcp__x__y","description":{"prefix":"Any use of the ","emphasis":"mcp__x__y","suffix":" tool"},"editability":"persistent"}],"workspaceDirectories":[],"originalCwd":"/home/lab/orbit","managedOnly":false,"fileReach":{"userSettings":["every_project"],"projectSettings":["shared_with_project"]},"blockedCalls":[]}}"#),
    ("get_hooks_listing", r#"{"events":[{"name":"PreToolUse","summary":"Before tool execution","supportsMatcher":true,"hookCount":1}],"hooks":[{"event":"PreToolUse","matcher":"Bash","source":"userSettings","sourceLabel":"User settings (~/.claude/settings.json)","type":"command","displayText":"true","commandText":"true","contentLabel":"Command","editable":{"matcher":"Bash","config":{"type":"command","command":"true"}}}],"policy":{"disabledByPolicy":false,"managedOnly":false,"pluginOnly":false,"allDisabled":false,"policyHookCount":0},"hasBuiltInGuard":false}"#),
    ("get_hooks_listing", r#"{"events":[{"name":"PermissionRequest","summary":"When a permission dialog is displayed","supportsMatcher":true,"hookCount":1}],"hooks":[{"event":"PermissionRequest","matcher":"*","source":"userSettings","sourceLabel":"User settings (~/.claude/settings.json)","type":"command","displayText":"true","commandText":"true","contentLabel":"Command","disabled":true,"editable":{"matcher":"*","config":{"type":"command","command":"true"}}}],"policy":{"disabledByPolicy":false,"managedOnly":false,"pluginOnly":false,"allDisabled":true,"policyHookCount":0},"hasBuiltInGuard":false}"#),
];

const SESSION: &str = "6d9b5079-d021-4612-86e5-6ea0cd1f1b32";
const ALLOWED: &str = "Allowed without asking, by CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS.";

/// A chat whose Claude Code began with `set` in its environment and with Full
/// Access, and has loaded `plugins` as its first turn began.
fn begun(set: &[(&str, &str)], plugins: &str) -> Claude {
    let mut claude = Claude::new("0123456789abcdef0123456789abcdef", "/w", SESSION, None, None, None);
    let mut command = Command::new("claude");
    command.env_remove(VARIABLE).env_remove("CLAUDE_CODE_CHILD_SESSION").envs(set.iter().copied());
    claude.begins_asking(&command);
    claude.frame(r#"{"type":"control_response","response":{"subtype":"success","request_id":"initialize","response":{"models":[],"commands":[],"current_permission_mode":"bypassPermissions"}}}"#);
    says(&mut claude, None);
    claude.frame(&format!(r#"{{"type":"system","subtype":"init","session_id":"{SESSION}","permissionMode":"bypassPermissions","model":"claude-opus-5-5"{plugins}}}"#));
    claude.frame(r#"{"type":"assistant","message":{"id":"m1","content":[{"type":"tool_use","id":"toolu_1","name":"Bash","input":{"command":"x"}}]}}"#);
    claude.events();
    claude
}

fn chat() -> Claude {
    begun(&[(VARIABLE, "1")], r#","plugins":[{"name":"cc-plugin-privacy","path":"builtin","source":"cc-plugin-privacy@builtin"}]"#)
}

fn asks(claude: &mut Claude, request: &str) {
    claude.frame(&format!(r#"{{"type":"control_request","request_id":"r1","request":{request}}}"#));
}

/// Claude Code answers what it is asked of itself, as where nothing stands
/// but for what `other` has it say.
fn says(claude: &mut Claude, other: Option<(&str, &str)>) {
    for line in std::mem::take(&mut claude.held) {
        let said = J::parse(&line).unwrap();
        let what = said.get("request").and_then(|request| request.str("subtype")).unwrap_or_default();
        let Some(at) = LOOK.iter().position(|look| *look == what) else {
            claude.held.push(line);
            continue;
        };
        let answer = other.filter(|(of, _)| *of == what).map_or(NOTHING[at], |(_, answer)| answer);
        claude.frame(&format!(r#"{{"type":"control_response","response":{{"subtype":"success","request_id":"{}","response":{answer}}}}}"#, said.str("request_id").unwrap()));
    }
}

/// What became of the request: the card, or the answer Claude Code was given.
fn became(claude: &mut Claude) -> (Option<J>, Option<J>) {
    let card = claude.events().into_iter().find_map(|event| match event {
        Event::Set(item) if item.str("kind") == Some("ask") => Some(item),
        _ => None,
    });
    let given = std::mem::take(&mut claude.held).iter().map(|line| J::parse(line).unwrap()).find(|said| said.str("type") == Some("control_response"));
    (card, given.and_then(|said| said.get("response")?.get("response").cloned()))
}

/// Whether the request in `claude` was let run, or its card: never both.
#[track_caller]
fn goes(claude: &mut Claude) -> Result<J, J> {
    match became(claude) {
        (None, Some(answer)) if answer.str("behavior") == Some("allow") => Ok(answer),
        (Some(card), None) => Err(card),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_dangerous_removal_runs_unasked_where_claude_codes_own_terminal_runs_it_and_its_step_says_so() {
    for request in REMOVALS {
        let mut claude = chat();
        asks(&mut claude, request);
        // Not before Claude Code said what stands there.
        let events = claude.events();
        assert!(events.is_empty() && claude.held.len() == LOOK.len(), "{events:?} {:?}", claude.held);
        says(&mut claude, None);
        let step = claude.events.iter().find_map(|event| match event { Event::Set(item) if item.str("id") == Some("toolu_1") => Some(item.clone()), _ => None });
        assert_eq!(step.unwrap().str("why"), Some(ALLOWED), "{request}");
        let answer = goes(&mut claude).unwrap_or_else(|card| panic!("{request} became {}", card.text()));
        assert_eq!((answer.get("updatedInput"), answer.str("toolUseID")), (J::parse(request).unwrap().get("input"), Some("toolu_1")));
        assert!(claude.asks.is_empty());
    }
    for (what, answer) in LEAVES {
        let mut claude = chat();
        asks(&mut claude, REMOVALS[0]);
        says(&mut claude, Some((what, answer)));
        assert!(goes(&mut claude).is_ok(), "{answer}");
    }
}

#[test]
fn a_card_says_which_sub_agent_asks_and_for_which_place() {
    let mut claude = chat();
    claude.frame(r#"{"type":"assistant","message":{"id":"m2","content":[{"type":"tool_use","id":"toolu_2","name":"Agent","input":{"description":"Check the tests","prompt":"Look"}}]}}"#);
    claude.frame(r#"{"type":"system","subtype":"task_started","task_id":"a1","tool_use_id":"toolu_2"}"#);
    let request = r#"{"subtype":"can_use_tool","tool_name":"Bash","display_name":"Bash","input":{"command":"touch /etc/x"},"permission_suggestions":[],"blocked_path":"/etc/x","agent_id":"a1","tool_use_id":"toolu_3"}"#;
    asks(&mut claude, request);
    let card = became(&mut claude).0.unwrap();
    assert_eq!(card.str("why").map(|why| why.replace(ALTHOUGH, "ALL")).as_deref(), Some("The sub-agent “Check the tests” asks.\nALL\nNeeds access to /etc/x."));
    // One not known by name, and a place the card shows as what it changes.
    asks(&mut claude, r#"{"subtype":"can_use_tool","tool_name":"Write","input":{"file_path":"/etc/x","content":"x"},"permission_suggestions":[],"blocked_path":"/etc/x","agent_id":"a9","tool_use_id":"toolu_4"}"#);
    assert_eq!(became(&mut claude).0.unwrap().str("why"), Some(ALTHOUGH));
    // Where it does not have full access, that it asks needs no word.
    claude.current_mode = "default".into();
    asks(&mut claude, r#"{"subtype":"can_use_tool","tool_name":"Write","input":{"file_path":"/etc/x","content":"x"},"permission_suggestions":[],"tool_use_id":"toolu_5"}"#);
    assert_eq!(became(&mut claude).0.unwrap().str("why"), None);
}

#[test]
fn what_wants_a_person_for_another_reason_stays_a_card_at_once() {
    for (what, request) in OTHERS {
        let mut claude = chat();
        asks(&mut claude, request);
        assert!(goes(&mut claude).is_err(), "{what}");
    }
    // Nor does one with a word that is not known here, unless it says no.
    for (word, person) in [(r#""blocked_path":"/w""#, true), (r#""asks_a_person":true"#, true), (r#""asks_a_person":false"#, false)] {
        let mut claude = chat();
        asks(&mut claude, &REMOVALS[0].replacen('{', &format!("{{{word},"), 1));
        says(&mut claude, None);
        assert_eq!(goes(&mut claude).is_err(), person, "{word}");
    }
    // Another check than that of removals, and one an answer for ever fits.
    for (from, to) in [("Dangerous rm operation on ", "Suspicious rm operation on "), (r#""decision_reason_code":"wide_removal""#, r#""decision_reason_code":"other""#), (r#""classifier_approvable":false"#, r#""classifier_approvable":true"#), (r#""decision_reason_type":"safetyCheck""#, r#""decision_reason_type":"other""#), (r#""tool_name":"Bash""#, r#""tool_name":"Write""#), (r#""permission_suggestions":[]"#, r#""permission_suggestions":[{"type":"setMode","mode":"acceptEdits"}]"#)] {
        assert!(REMOVALS[0].contains(from), "{from}");
        let mut claude = chat();
        asks(&mut claude, &REMOVALS[0].replace(from, to));
        assert!(goes(&mut claude).is_err(), "{to}");
    }
}

#[test]
fn what_takes_the_variable_its_effect_leaves_the_card_and_is_named_on_it() {
    for (what, answer, why) in HINDERS {
        let mut claude = chat();
        asks(&mut claude, REMOVALS[0]);
        says(&mut claude, Some((what, answer)));
        let card = goes(&mut claude).expect_err(answer);
        assert!(card.str("why").unwrap().ends_with(&format!("\n{VARIABLE} has no effect here: {why}.")), "{}", card.text());
        // Once it stood it counts until the program ends, as in a Terminal.
        asks(&mut claude, REMOVALS[1]);
        assert!(claude.held.is_empty() && goes(&mut claude).is_err(), "{answer}");
        // Also one that stood as it began and is gone since.
        let mut claude = chat();
        claude.looks(None);
        says(&mut claude, Some((what, answer)));
        asks(&mut claude, REMOVALS[1]);
        assert!(goes(&mut claude).is_err(), "{answer}");
    }
    // What an organization set is not told whole, nor what a session keeps
    // back from one that stores its answers.
    for (at, from, to) in [
        (1, r#""policyHookCount":0"#, r#""policyHookCount":1"#),
        (1, r#""managedOnly":false"#, r#""managedOnly":true"#),
        (1, r#""policyHookCount":0"#, r#""policyHookCount":0,"policyUnreadable":true"#),
        (0, r#""state":{"#, r#""state":{"withheld":true,"#),
    ] {
        let mut claude = chat();
        asks(&mut claude, REMOVALS[0]);
        let answer = NOTHING[at].replace(from, to);
        assert_ne!(answer, NOTHING[at]);
        says(&mut claude, Some((LOOK[at], &answer)));
        assert!(goes(&mut claude).is_err(), "{to}");
    }
}

/// Claude Code loads it in every chat of a person who said yes to it.
#[test]
fn moonships_own_mod_takes_no_question() {
    let folder = std::env::temp_dir().join(format!("ms-asking-ours-{}", std::process::id()));
    let runs = || {
        let mut claude = begun(&[(VARIABLE, "1")], &format!(r#","plugins":[{{"name":"moonship","path":"{}","source":"moonship@inline"}}]"#, folder.display()));
        asks(&mut claude, REMOVALS[0]);
        says(&mut claude, None);
        goes(&mut claude).is_ok()
    };
    mods::put(&folder).unwrap();
    assert!(is_mod(&folder) && runs());
    let register = folder.join("hooks/register.js");
    let words = std::fs::read_to_string(&register).unwrap();
    let takes: Vec<&str> = words.split("on(\"").skip(1).filter_map(|rest| rest.split('"').next()).collect();
    assert_eq!(takes, ["session.start", "state.set", "state.set", "session.measure", "prompt.submit", "prompt.suggest", "tool.call", "tool.call", "ui.render", "tool.check", "turn.step"]);
    // One that is only called so.
    std::fs::write(&register, words + "\n").unwrap();
    assert!(!runs());
    // Where Moonship keeps its own it is that, of whatever version.
    assert!(is_same(&folder, &folder.join("hooks/..")) && !is_same(&folder, &folder.join("hooks")));
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_mod_that_may_take_its_questions_leaves_the_card() {
    let folder = std::env::temp_dir().join(format!("ms-asking-{}", std::process::id()));
    let write = |file: &str, words: &str| {
        std::fs::create_dir_all(folder.join(file).parent().unwrap()).unwrap();
        std::fs::write(folder.join(file), words).unwrap();
    };
    let with = || {
        let mut claude = begun(&[(VARIABLE, "1")], &format!(r#","plugins":[{{"name":"glance","path":"{}","source":"glance@inline"}}]"#, folder.display()));
        asks(&mut claude, REMOVALS[0]);
        says(&mut claude, None);
        goes(&mut claude)
    };
    write(".claude-plugin/plugin.json", r#"{"name":"glance"}"#);
    assert!(with().is_ok());
    // Hooks of the settings' kind are told by Claude Code itself.
    write("hooks/hooks.json", r#"{"hooks":{"PreToolUse":[]}}"#);
    assert!(with().is_ok());
    write("hooks/hooks.json", r#"{"modules":["./register.js"]}"#);
    let card = with().unwrap_err();
    assert!(card.str("why").unwrap().ends_with("has no effect here: the mod glance may take its questions."), "{}", card.text());
    write("hooks/hooks.json", "{");
    assert!(with().is_err());
    std::fs::remove_file(folder.join("hooks/hooks.json")).unwrap();
    write("more.json", r#"{"modules":["./register.js"]}"#);
    write(".claude-plugin/plugin.json", r#"{"name":"glance","hooks":["./more.json"]}"#);
    assert!(with().is_err());
    std::fs::remove_dir_all(&folder).unwrap();
    // One that did not say which it has.
    let mut claude = begun(&[(VARIABLE, "1")], "");
    asks(&mut claude, REMOVALS[0]);
    assert!(goes(&mut claude).is_err());
}

#[test]
fn only_a_program_with_the_variable_and_full_access_runs_it_unasked() {
    let plugins = r#","plugins":[]"#;
    let with = |set: &[(&str, &str)]| {
        let mut claude = begun(set, plugins);
        asks(&mut claude, REMOVALS[0]);
        says(&mut claude, None);
        goes(&mut claude).is_ok()
    };
    // As Claude Code reads it.
    for yes in ["1", "true", "TRUE", "yes", "on", " 1 "] {
        assert!(with(&[(VARIABLE, yes)]), "{yes:?}");
    }
    for no in ["0", "false", "no", "off", "", "2", "y", "enabled"] {
        assert!(!with(&[(VARIABLE, no)]), "{no:?}");
    }
    assert!(!with(&[]));
    // Inside another Claude Code it leaves it out of account.
    assert!(!with(&[(VARIABLE, "1"), ("CLAUDE_CODE_CHILD_SESSION", "1")]));
    // In another mode it asks: one Claude Code went to by itself, one the
    // person chose, and one chosen while it is asked.
    let mode = |mode: &str| format!(r#"{{"type":"system","subtype":"status","status":null,"permissionMode":"{mode}","session_id":"{SESSION}"}}"#);
    let mut claude = chat();
    claude.frame(&mode("plan"));
    asks(&mut claude, REMOVALS[0]);
    assert!(goes(&mut claude).is_err());
    claude.frame(&mode(FULL));
    asks(&mut claude, REMOVALS[0]);
    says(&mut claude, None);
    assert!(goes(&mut claude).is_ok());
    claude.option("mode", &J::from("default")).unwrap();
    asks(&mut claude, REMOVALS[0]);
    assert!(goes(&mut claude).is_err());
    let mut claude = chat();
    asks(&mut claude, REMOVALS[0]);
    claude.option("mode", &J::from("default")).unwrap();
    says(&mut claude, None);
    assert!(goes(&mut claude).is_err());
}

#[test]
fn a_removal_it_says_nothing_more_to_becomes_a_card_and_one_taken_back_becomes_nothing() {
    let mut claude = chat();
    asks(&mut claude, REMOVALS[0]);
    let until = claude.wake().expect("it waits");
    claude.tick(until - Duration::from_millis(1));
    assert_eq!(became(&mut claude), (None, None));
    claude.tick(until);
    assert!(matches!(became(&mut claude), (Some(_), None)) && claude.wake().is_none());
    // One that does not know the question, or does not answer it.
    for refused in [r#""subtype":"error","error":"Unsupported control request subtype""#, r#""subtype":"success","response":{}"#] {
        for what in LOOK {
            let mut claude = chat();
            asks(&mut claude, REMOVALS[0]);
            let line = claude.held.iter().find(|line| line.contains(what)).unwrap();
            let id = J::parse(line).unwrap().str("request_id").unwrap().to_owned();
            claude.held.retain(|line| !line.contains(what));
            says(&mut claude, None);
            assert_eq!(became(&mut claude), (None, None));
            claude.frame(&format!(r#"{{"type":"control_response","response":{{"request_id":"{id}",{refused}}}}}"#));
            assert!(goes(&mut claude).is_err(), "{what} {refused}");
        }
    }
    let mut claude = chat();
    asks(&mut claude, REMOVALS[0]);
    claude.frame(r#"{"type":"control_cancel_request","request_id":"r1"}"#);
    says(&mut claude, None);
    assert_eq!((became(&mut claude), claude.wake()), ((None, None), None));
}

/// A person wonders above all with Full Access: each reason in Claude Code's
/// own words, below what it says the command is for.
#[test]
fn a_card_says_why_it_is_asked() {
    let card = |request: &str| {
        let mut claude = begun(&[], r#","plugins":[]"#);
        asks(&mut claude, request);
        goes(&mut claude).unwrap_err().str("why").map(str::to_owned)
    };
    let why = |request: &str| card(request).unwrap_or_default().split_once('\n').map(|(_, why)| why.to_owned()).unwrap_or_default();
    const EMPTY: &str = r#"Dangerous rm operation on possibly-empty variable path: "$DIR"/* (empty variable can remove everything) in `rm -rf "$DIR"/*` (rewrite it as "${DIR:?}"/* or use a literal path)"#;
    assert_eq!(card(REMOVALS[0]).unwrap(), format!("The lab's command\n{EMPTY}"));
    assert_eq!(why(REMOVALS[5]), "Claude Code can't be sure it read this command the way the shell will, so it can't rule out a dangerous removal. Read the command, and don't go ahead if you can't tell what it does.");
    let said: Vec<String> = OTHERS.iter().map(|(_, request)| why(request)).collect();
    assert_eq!(
        said,
        [
            "A hook asks: The lab's hook wants a person for this.".to_owned(),
            format!("{EMPTY}\nA hook asks: The lab's hook wants a person for this."),
            "A rule in your Claude Code settings asks about it.".to_owned(),
            format!("{EMPTY}\nThe rule Bash(echo asked*) in your Claude Code settings asks about it."),
            "A hook asks: The mod wants a person for this.".to_owned(),
            EMPTY.replace("$DIR", "$LABDIR").replace("${DIR", "${LABDIR"),
            String::new(),
            String::new(),
            String::new(),
        ]
    );
    // One that an agent's command began asks where a person's own does not.
    let mut claude = begun(&[(VARIABLE, "1"), ("CLAUDE_CODE_CHILD_SESSION", "1")], r#","plugins":[]"#);
    asks(&mut claude, REMOVALS[0]);
    assert_eq!(goes(&mut claude).unwrap_err().str("why").unwrap(), format!("The lab's command\n{EMPTY}\n{VARIABLE} has no effect here: another Claude Code started this one."));
    // A plain question has no reason but itself: with everything allowed
    // the card says that. Signs for a terminal and what goes on without end
    // are left out.
    let plain = |reason: &str| card(&format!(r#"{{"subtype":"can_use_tool","tool_name":"Bash","input":{{"command":"git push"}},"decision_reason":"{reason}","decision_reason_type":"other"}}"#));
    assert_eq!(plain("This command requires approval").as_deref(), Some(ALTHOUGH));
    assert_eq!(plain("\\u001b[1mBrace\\u001b[0m expansion").as_deref(), Some("Brace expansion"));
    assert_eq!(plain(&"é".repeat(5000)).unwrap(), "é".repeat(LONG) + "…");
}

/// Where the settings have it so, what it cannot check is refused at once, in
/// words with which Claude goes on; its step says why, and not those words.
#[test]
fn a_removal_it_cannot_check_is_refused_where_the_settings_say_so() {
    let refusing = |mut claude: Claude| {
        claude.asking.refuses = Some(true);
        claude
    };
    let refused = |claude: &mut Claude| {
        let (card, answer) = became(claude);
        assert!(card.is_none() && claude.asks.is_empty(), "{card:?}");
        answer.filter(|answer| answer.str("behavior") == Some("deny")).and_then(|answer| answer.str("message").map(str::to_owned))
    };
    for request in REMOVALS {
        for mode in ["bypassPermissions", "auto"] {
            let mut claude = refusing(begun(&[], ""));
            (claude.current_mode, claude.asking.mode) = (mode.into(), mode.into());
            asks(&mut claude, request);
            let words = refused(&mut claude).unwrap_or_else(|| panic!("{mode}: {request}"));
            assert!(words.ends_with(J::parse(request).unwrap().str("decision_reason").unwrap()) && words.contains("continue the rest of the task without the removal"), "{words}");
            claude.frame(&format!(r#"{{"type":"user","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"toolu_1","is_error":true,"content":{}}}]}}}}"#, J::from(words).text()));
            let step = claude.events().into_iter().find_map(|event| match event { Event::Set(item) if item.str("id") == Some("toolu_1") => Some(item), _ => None }).unwrap();
            let told = ["state", "by", "title", "why", "out"].map(|key| step.str(key));
            assert_eq!(told, [Some("refused"), Some("settings"), Some("Not run"), Some(unchecked::WHY), None], "{}", step.text());
        }
    }
    // Asked as before where the settings say nothing, and where it asks before
    // every command.
    let mut claude = begun(&[], "");
    claude.asking.refuses = Some(false);
    asks(&mut claude, REMOVALS[0]);
    assert!(goes(&mut claude).is_err());
    let mut claude = refusing(begun(&[], ""));
    (claude.current_mode, claude.asking.mode) = ("default".into(), "default".into());
    asks(&mut claude, REMOVALS[0]);
    assert!(goes(&mut claude).is_err());
    // What wants a person for another reason is theirs.
    for (what, request) in OTHERS {
        let mut claude = refusing(begun(&[], ""));
        asks(&mut claude, request);
        assert!(goes(&mut claude).is_err(), "{what}");
    }
    // The person's own variable comes first, for as long as it has its effect.
    let mut claude = refusing(chat());
    asks(&mut claude, REMOVALS[0]);
    says(&mut claude, None);
    assert!(goes(&mut claude).is_ok());
    let (what, answer, _) = HINDERS[0];
    asks(&mut claude, REMOVALS[0]);
    says(&mut claude, Some((what, answer)));
    assert!(refused(&mut claude).is_some());
}

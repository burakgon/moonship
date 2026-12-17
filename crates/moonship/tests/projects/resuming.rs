//! The conversations the agents keep on a computer: listed newest first,
//! and resumed in their own folder by each agent's own command, never
//! twice. Stand-ins take the agents' places, with homes made up here.
use super::*;
use std::fs;
use std::time::{Duration, UNIX_EPOCH};

const ONE: &str = "6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d";
const TWO: &str = "7a2e4d3b-9c5f-4a6b-8d8e-1f2a3b4c5d6e";
const GONE: &str = "8b3f5e4c-ad60-4b7c-9e9f-2a3b4c5d6e7f";
const HELD: &str = "9c4a6f5d-be71-4c8d-8fa0-3b4c5d6e7f80";
/// Begun on 2026-12-17, its id says.
const CODEX: &str = "01a285bf-0c60-7511-a102-89437ce62cbb";
const AGY: &str = "1d2c3b4a-5f6e-4d7c-8b9a-0f1e2d3c4b5a";

/// Tells, signed with the Terminal's secret, how to resume its program:
/// the words after the process and the time.
const OSC7577: &str = r#"#!/bin/sh
pid=$1 time=$2
shift 2
body="pid=$pid:time=$time"
for pair in "$@"; do body="$body:$pair"; done
mac=$(printf '%s:%s' "$body" "$OSC7577_TOKEN" | (if command -v sha256sum >/dev/null; then sha256sum; else shasum -a 256; fi) | cut -c1-64)
printf '\033]7577;%s:mac=%s\033\\' "$body" "$mac"
"#;

/// Codex or Antigravity in a Terminal, as far as Moonship can tell: says
/// what it resumes, and where, tells how to resume it, and waits.
const AGENT: &str = r#"#!/bin/sh
name=${0##*/}
b64() { printf %s "$1" | base64 | tr -d '\n'; }
echo "$name $* in $(pwd -P)" >> "$HOME/started"
echo "resumed $name $2"
"$HOME/bin/osc7577" $$ "$(date +%s)" "argv=$(b64 "$name"),$(b64 "$1"),$(b64 "$2")"
read line
"#;

/// Claude Code: the chat's stand-in, which also runs in a Terminal, told
/// first what it was asked and where.
fn claude(host: &Host) {
    host.install("claude.pl", include_str!("../chat/claude.pl"));
    host.install("bin/claude", "#!/bin/sh\necho \"claude $* in $(pwd -P)\" >> \"$HOME/started\"\nexec /usr/bin/perl \"$HOME/claude.pl\" \"$@\"\n");
}

/// What the stand-ins were started with, and where.
fn started(host: &Host) -> String {
    fs::read_to_string(host.0.join("started")).unwrap_or_default()
}

/// Claude Code's name for the folder of `folder`.
fn turned(folder: &str) -> String {
    folder.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_string() } else { "-".repeat(c.len_utf16()) }).collect()
}

/// A conversation as Claude Code keeps it, last written at `used`: also
/// where the stand-in looks for it, a copy that names no folder of its own.
fn claude_conversation(host: &Host, folder: &str, id: &str, said: &str, title: &str, used: u64) {
    let lines = [
        format!(r#"{{"type":"user","uuid":"u1","timestamp":"2026-12-17T10:00:00.000Z","cwd":{folder:?},"sessionId":"{id}","entrypoint":"cli","message":{{"role":"user","content":{said:?}}}}}"#),
        format!(r#"{{"type":"assistant","uuid":"a1","timestamp":"2026-12-17T10:00:02.000Z","cwd":{folder:?},"sessionId":"{id}","message":{{"id":"m1","content":[{{"type":"text","text":"Done."}}],"stop_reason":"end_turn"}}}}"#),
        format!(r#"{{"type":"ai-title","aiTitle":{title:?},"sessionId":"{id}"}}"#),
    ];
    for name in [turned(folder), "stand-in".into()] {
        let path = host.0.join(".claude/projects").join(name).join(format!("{id}.jsonl"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, lines.join("\n") + "\n").unwrap();
        fs::File::options().write(true).open(&path).unwrap().set_modified(UNIX_EPOCH + Duration::from_millis(used)).unwrap();
    }
}

/// A made-up home: conversations of Claude Code in two folders and in one
/// gone, of Codex and of Antigravity.
fn made_up(host: &Host) -> (String, String) {
    let orbit = host.0.join("Orbit");
    let atlas = host.0.join("Çalışma atlas");
    for folder in [&orbit, &atlas, &host.0.join("Gone")] {
        fs::create_dir(folder).unwrap();
    }
    let (orbit, atlas) = (orbit.to_str().unwrap().to_owned(), atlas.to_str().unwrap().to_owned());
    claude_conversation(host, &orbit, ONE, "Fix the flaky bridge test", "Flaky bridge test", 1_797_000_400_000);
    claude_conversation(host, &atlas, TWO, "Çiz yeni seçiciyi 🎨", "Yeni seçici 🎨", 1_797_000_100_000);
    claude_conversation(host, host.0.join("Gone").to_str().unwrap(), GONE, "Gone", "Gone", 1_797_000_500_000);
    fs::remove_dir(host.0.join("Gone")).unwrap();
    // Trusted already, as a folder Claude Code was used in.
    fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{{orbit:?}:{{"hasTrustDialogAccepted":true}},{atlas:?}:{{"hasTrustDialogAccepted":true}}}}}}"#)).unwrap();
    let record = host.0.join(format!(".codex/sessions/2026/12/17/rollout-2026-12-17T23-43-40-{CODEX}.jsonl"));
    fs::create_dir_all(record.parent().unwrap()).unwrap();
    fs::write(&record, format!(r#"{{"timestamp":"2026-12-17T20:43:40.000Z","type":"session_meta","payload":{{"id":"{CODEX}","cwd":{atlas:?},"originator":"codex_cli_rs","source":"cli"}}}}"#) + "\n").unwrap();
    fs::File::options().write(true).open(&record).unwrap().set_modified(UNIX_EPOCH + Duration::from_millis(1_797_000_300_000)).unwrap();
    fs::write(host.0.join(".codex/session_index.jsonl"), format!(r#"{{"id":"{CODEX}","thread_name":"Rename the socket","updated_at":"2026-12-17T20:43:45.000Z"}}"#) + "\n").unwrap();
    let history = host.0.join(".gemini/antigravity-cli/history.jsonl");
    fs::create_dir_all(history.parent().unwrap()).unwrap();
    fs::write(&history, [
        format!(r#"{{"display":"Draw the picker\nwith a field","timestamp":1797000000000,"workspace":{orbit:?},"conversationId":"{AGY}"}}"#),
        format!(r#"{{"display":"/help","timestamp":1797000100000,"workspace":{orbit:?}}}"#),
        format!(r#"{{"display":"Smaller","timestamp":1797000200000,"workspace":{orbit:?},"conversationId":"{AGY}"}}"#),
    ].join("\n") + "\n").unwrap();
    (orbit, atlas)
}

fn listed(agent: &str, id: &str, title: &str, folder: &str, used: u64, more: &str) -> String {
    format!(r#"{{"agent":"{agent}","id":"{id}","title":{title:?},"folder":{folder:?},"used":{used}{more}}}"#)
}

#[test]
fn conversations_are_listed_newest_first_and_resumed_in_their_own_folder_never_twice() {
    let host = Host::new();
    claude(&host);
    host.install("bin/osc7577", OSC7577);
    host.install("bin/codex", AGENT);
    let (orbit, atlas) = made_up(&host);
    let all = |terminals: [&str; 4]| -> String {
        format!(
            r#"{{"version":1,"conversations":[{},{},{},{}]}}"#,
            listed("claude", ONE, "Flaky bridge test", &orbit, 1_797_000_400_000, terminals[0]),
            listed("codex", CODEX, "Rename the socket", &atlas, 1_797_000_300_000, terminals[1]),
            listed("antigravity", AGY, "Draw the picker", &orbit, 1_797_000_200_000, terminals[2]),
            listed("claude", TWO, "Yeni seçici 🎨", &atlas, 1_797_000_100_000, terminals[3]),
        )
    };
    assert_eq!(host.ok(&["projects", "conversations"]), all(["", "", "", ""]));
    // In a Terminal, in its folder, by its agent's own command.
    let one = integer(&host.ok(&["projects", "resume", "claude", ONE]), "terminal");
    until(|| started(&host).contains(&format!("claude --resume {ONE} in {orbit}\n")));
    until(|| host.ok(&["read", &one.to_string()]).contains("Stand-in Claude Code in a terminal"));
    // Asked again, by any client: the Terminal that has it.
    let at = |terminal: u64| format!(r#","terminal":{terminal}"#);
    until(|| host.ok(&["projects", "conversations"]) == all([&at(one), "", "", ""]));
    assert_eq!(host.ok(&["projects", "resume", "claude", ONE]), format!(r#"{{"version":1,"terminal":{one},"open":true}}"#));
    // It opened as a project, as Open Folder… does.
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(&format!(r#""folder":{orbit:?},"git":false,"branch":"","stage":"doing","terminals":[{one}]"#)), "{list}");
    // Only Claude Code goes on as a chat yet; Codex in a Terminal.
    assert_eq!(host.fails(&["projects", "resume", "codex", CODEX, "chat"]), "moonship: Codex cannot go on as a chat yet. Resume it in a Terminal.\n");
    let codex = integer(&host.ok(&["projects", "resume", "codex", CODEX]), "terminal");
    until(|| host.ok(&["read", &codex.to_string()]).contains(&format!("resumed codex {CODEX}")));
    assert!(started(&host).contains(&format!("codex resume {CODEX} in {atlas}\n")), "{}", started(&host));
    // One whose agent is not here.
    assert_eq!(host.fails(&["projects", "resume", "antigravity", AGY]), "moonship: Antigravity is not installed on this computer.\n");
    host.install("bin/agy", AGENT);
    let agy = integer(&host.ok(&["projects", "resume", "antigravity", AGY]), "terminal");
    until(|| host.ok(&["read", &agy.to_string()]).contains(&format!("resumed agy {AGY}")));
    assert!(started(&host).contains(&format!("agy --conversation {AGY} in {orbit}\n")), "{}", started(&host));
    // As a chat: what was said is there, and Claude Code starts with the
    // next message.
    let chat = integer(&host.ok(&["projects", "resume", "claude", TWO, "chat"]), "terminal");
    let read = || String::from_utf8_lossy(&host.run(&["chat", "read", &chat.to_string(), "--json"]).stdout).into_owned();
    until(|| read().contains("Çiz yeni seçiciyi 🎨"));
    assert!(!started(&host).contains(TWO), "{}", started(&host));
    until(|| host.ok(&["projects", "conversations"]) == all([&at(one), &at(codex), &at(agy), &at(chat)]));
    assert_eq!(host.ok(&["projects", "resume", "claude", TWO]), format!(r#"{{"version":1,"terminal":{chat},"open":true}}"#));
    assert_eq!(started(&host).lines().count(), 3, "{}", started(&host));
}

#[test]
fn a_conversation_that_cannot_be_resumed_says_why_in_plain_words() {
    let host = Host::new();
    claude(&host);
    let (orbit, _) = made_up(&host);
    let refused = |args: &[&str]| host.fails(&[&["projects", "resume"], args].concat()).trim_end().strip_prefix("moonship: ").unwrap().to_owned();
    assert_eq!(refused(&["claude", "00000000-0000-4000-8000-000000000000"]), "That conversation is no longer there.");
    assert_eq!(refused(&["claude", "--dangerously-skip-permissions"]), "That conversation is no longer there.");
    assert_eq!(refused(&["claude", GONE]), format!("Its folder is gone: {}", host.0.join("Gone").display()));
    assert_eq!(refused(&["pi", ONE]), "Name claude, codex or antigravity, and the id of one of its conversations.");
    assert_eq!(refused(&["codex", CODEX]), "Codex is not installed on this computer.");
    // Asked only of its own Core, by this program.
    for internal in [&["projects", "holding"][..], &["projects", "resumed", "claude", ONE, orbit.as_str()]] {
        assert_eq!(host.fails(internal), "moonship: Unknown Projects command.\n");
    }
    // A conversation a Claude Code outside Moonship has: one that runs, as
    // its file of sessions says.
    claude_conversation(&host, &orbit, HELD, "Held elsewhere", "Held elsewhere", 1_797_000_600_000);
    let mut elsewhere = Command::new("/bin/sleep").arg("60").spawn().unwrap();
    fs::create_dir_all(host.0.join(".claude/sessions")).unwrap();
    fs::write(host.0.join(format!(".claude/sessions/{}.json", elsewhere.id())), format!(r#"{{"pid":{},"sessionId":"{HELD}","cwd":{orbit:?},"kind":"interactive"}}"#, elsewhere.id())).unwrap();
    let list = host.ok(&["projects", "conversations"]);
    assert!(list.starts_with(&format!(r#"{{"version":1,"conversations":[{}"#, listed("claude", HELD, "Held elsewhere", &orbit, 1_797_000_600_000, r#","running":true"#))), "{list}");
    assert_eq!(refused(&["claude", HELD]), "This conversation is running outside Moonship. Resume it once it has ended there.");
    assert_eq!(refused(&["claude", HELD, "chat"]), "This conversation is running outside Moonship. Resume it once it has ended there.");
    elsewhere.kill().unwrap();
    elsewhere.wait().unwrap();
    assert!(host.ok(&["projects", "conversations"]).starts_with(&format!(r#"{{"version":1,"conversations":[{}"#, listed("claude", HELD, "Held elsewhere", &orbit, 1_797_000_600_000, ""))));
    assert!(started(&host).is_empty(), "{}", started(&host));
}

#[test]
fn another_computer_lists_and_resumes_its_own() {
    let (here, there) = (Host::new(), Host::new());
    claude(&there);
    let (orbit, _) = made_up(&there);
    here.bridge_to(&there);
    // Nothing of this computer's own.
    assert_eq!(here.ok(&["projects", "conversations"]), r#"{"version":1,"conversations":[]}"#);
    let list = here.ok(&["--on", "studio", "projects", "conversations"]);
    assert_eq!(list, there.ok(&["projects", "conversations"]));
    let one = integer(&here.ok(&["--on", "studio", "projects", "resume", "claude", ONE]), "terminal");
    until(|| started(&there).contains(&format!("claude --resume {ONE} in {orbit}\n")));
    until(|| there.ok(&["projects", "conversations"]).contains(&format!(r#","terminal":{one}}}"#)));
    assert_eq!(here.ok(&["--on", "studio", "projects", "resume", "claude", ONE]), format!(r#"{{"version":1,"terminal":{one},"open":true}}"#));
    assert!(started(&here).is_empty());
}

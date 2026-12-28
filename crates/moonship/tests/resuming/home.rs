//! A made-up home with the conversations Claude Code, Codex, Pi and
//! Antigravity keep, as they keep them (OpenCode's database is made by
//! `harness/opencode.rs`), the journals of chats had here, and stand-ins for
//! Claude Code, Codex and Antigravity in its `.local/bin`, where Moonship
//! finds an agent: each writes down in `started` what it was asked and
//! where, and tells its Terminal how to resume it.
#![allow(dead_code)]
use std::fs;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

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
/// what it resumes, tells how to resume it, and waits.
const AGENT: &str = r#"#!/bin/sh
name=${0##*/}
b64() { printf %s "$1" | base64 | tr -d '\n'; }
echo "$name $* in $(pwd -P)" >> "$HOME/started"
echo "resumed $name $2"
[ -n "$2" ] && "$(dirname "$0")/osc7577" $$ "$(date +%s)" "argv=$(b64 "$name"),$(b64 "$1"),$(b64 "$2")"
read line
"#;

fn install(home: &Path, name: &str, script: &str) {
    use std::os::unix::fs::PermissionsExt;
    let path = home.join(name);
    // One that is there already may be starting in a Terminal just now, and
    // is not written then.
    if fs::read_to_string(&path).is_ok_and(|had| had == script) {
        return;
    }
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, script).unwrap();
    crate::stand_ins::ready_to_run(&path);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
}

/// Claude Code: the chat's stand-in, which also runs in a Terminal.
pub fn claude(home: &Path) {
    install(home, "claude.pl", include_str!("../chat/claude.pl"));
    install(home, ".local/bin/claude", "#!/bin/sh\necho \"claude $* in $(pwd -P)\" >> \"$HOME/started\"\nexec /usr/bin/perl \"$HOME/claude.pl\" \"$@\"\n");
}

/// Codex, or Antigravity (`agy`).
pub fn agent(home: &Path, name: &str) {
    install(home, ".local/bin/osc7577", OSC7577);
    install(home, &format!(".local/bin/{name}"), AGENT);
}

/// What the stand-ins were started with, and where: not what a window asks
/// of them, their models and what their plans have left, known by the
/// words those asks are made with, wherever they ran.
pub fn started(home: &Path) -> String {
    asked_out(&fs::read_to_string(home.join("started")).unwrap_or_default())
}

/// The lines of `started` but those of the window's asks, by their very
/// words (`models.rs`, `usage/`, `versions.rs`).
fn asked_out(all: &str) -> String {
    const ASKS: [&str; 9] = [
        "claude -p --verbose --input-format stream-json --output-format stream-json --no-session-persistence --tools ",
        "claude -p --input-format stream-json --output-format stream-json --verbose --no-session-persistence --setting-sources ",
        "codex app-server --listen stdio:// in ",
        "codex app-server in ",
        "agy models in ",
        "agy usage --json in ",
        "claude --version in ",
        "codex --version in ",
        "agy --version in ",
    ];
    all.lines().filter(|line| !ASKS.iter().any(|ask| line.starts_with(ask))).map(|line| format!("{line}\n")).collect()
}

#[test]
fn what_the_stand_ins_were_started_with_hides_the_windows_asks_alone() {
    let kept = "codex app-server daemon start in /h/Orbit\nclaude -p --output-format json --no-session-persistence --model x in /h\nclaude --resume 7a in /h/Atlas\n";
    let asks = "claude -p --verbose --input-format stream-json --output-format stream-json --no-session-persistence --tools  --strict-mcp-config in /\nclaude -p --input-format stream-json --output-format stream-json --verbose --no-session-persistence --setting-sources  --strict-mcp-config in /\ncodex app-server --listen stdio:// in /\ncodex app-server in /\nagy models in /\nagy usage --json in /\n";
    assert_eq!(asked_out(&format!("{asks}{kept}")), kept);
}

fn last_written(path: &Path, ms: u64) {
    fs::File::options().write(true).open(path).unwrap().set_modified(UNIX_EPOCH + Duration::from_millis(ms)).unwrap();
}

/// Claude Code's name for the folder of `folder`.
fn turned(folder: &str) -> String {
    folder.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_string() } else { "-".repeat(c.len_utf16()) }).collect()
}

/// A conversation as Claude Code keeps it, last written at `used`: also
/// where the stand-in looks for it, a copy that names no folder of its own.
pub fn claude_conversation(home: &Path, folder: &str, id: &str, said: &str, title: &str, used: u64) {
    let lines = [
        format!(r#"{{"type":"user","uuid":"u1","timestamp":"2026-12-17T10:00:00.000Z","cwd":{folder:?},"sessionId":"{id}","entrypoint":"cli","message":{{"role":"user","content":{said:?}}}}}"#),
        format!(r#"{{"type":"assistant","uuid":"a1","timestamp":"2026-12-17T10:00:02.000Z","cwd":{folder:?},"sessionId":"{id}","message":{{"id":"m1","content":[{{"type":"text","text":"Done."}}],"stop_reason":"end_turn"}}}}"#),
        format!(r#"{{"type":"ai-title","aiTitle":{title:?},"sessionId":"{id}"}}"#),
    ];
    for name in [turned(folder), "stand-in".into()] {
        let path = home.join(".claude/projects").join(name).join(format!("{id}.jsonl"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, lines.join("\n") + "\n").unwrap();
        last_written(&path, used);
    }
}

/// The year, month and day of a day since 1970 (Howard Hinnant's
/// `civil_from_days`).
fn civil(days: u64) -> (u64, u64, u64) {
    let z = days + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    (yoe + era * 400 + u64::from(month <= 2), month, day)
}

/// A conversation as Codex keeps it, begun and last used at `used`: its id,
/// which tells when it was begun.
pub fn codex_conversation(home: &Path, folder: &str, name: &str, used: u64, n: u64) -> String {
    let id = format!("{:08x}-{:04x}-7{:03x}-a102-{:012x}", used >> 16, used & 0xffff, n & 0xfff, n);
    let (year, month, day) = civil(used / 86_400_000);
    let record = home.join(format!(".codex/sessions/{year:04}/{month:02}/{day:02}/rollout-{year:04}-{month:02}-{day:02}T00-00-00-{id}.jsonl"));
    fs::create_dir_all(record.parent().unwrap()).unwrap();
    fs::write(&record, format!(r#"{{"timestamp":"2026-12-17T20:43:40.000Z","type":"session_meta","payload":{{"id":"{id}","cwd":{folder:?},"originator":"codex_cli_rs","source":"cli"}}}}"#) + "\n").unwrap();
    last_written(&record, used);
    let index = home.join(".codex/session_index.jsonl");
    let line = format!(r#"{{"id":"{id}","thread_name":{name:?},"updated_at":"2026-12-17T20:43:45.000Z"}}"#);
    fs::write(&index, fs::read_to_string(&index).unwrap_or_default() + &line + "\n").unwrap();
    id
}

/// A conversation as Antigravity keeps it: a line for each message typed.
pub fn agy_conversation(home: &Path, folder: &str, id: &str, said: &[(&str, u64)]) {
    let history = home.join(".gemini/antigravity-cli/history.jsonl");
    fs::create_dir_all(history.parent().unwrap()).unwrap();
    let mut text = fs::read_to_string(&history).unwrap_or_default();
    for (words, at) in said {
        text += &format!(r#"{{"display":{words:?},"timestamp":{at},"workspace":{folder:?},"conversationId":"{id}"}}"#);
        text.push('\n');
    }
    fs::write(&history, text).unwrap();
}

/// A conversation as Pi keeps it, last written at `used`: what was said, by
/// the person or by Pi, and what its tool gave back.
pub fn pi_conversation(home: &Path, folder: &str, id: &str, said: &[(bool, &str)], used: u64) {
    let mut lines = vec![format!(r#"{{"type":"session","version":3,"id":"{id}","timestamp":"2026-12-17T10:00:00.000Z","cwd":{folder:?}}}"#)];
    // Each behind the one before it, as Pi keeps them: what no last one leads
    // back to was left behind.
    let mut before = "null".to_owned();
    for (n, (you, words)) in said.iter().enumerate() {
        let mut entry = |id: String, message: String| {
            let parent = std::mem::replace(&mut before, format!("{id:?}"));
            format!(r#"{{"type":"message","id":"{id}","parentId":{parent},"timestamp":"2026-12-17T10:00:01.000Z","message":{message}}}"#)
        };
        if *you {
            lines.push(entry(format!("a{n:07}"), format!(r#"{{"role":"user","content":{words:?},"timestamp":1}}"#)));
        } else {
            lines.push(entry(format!("b{n:07}"), r#"{"role":"toolResult","toolCallId":"c","toolName":"bash","content":[{"type":"text","text":"a tool printed this"}],"isError":false}"#.into()));
            lines.push(entry(format!("c{n:07}"), format!(r#"{{"role":"assistant","content":[{{"type":"thinking","thinking":"thought aloud"}},{{"type":"text","text":{words:?}}}],"stopReason":"stop"}}"#)));
        }
    }
    let path = home.join(".pi/agent/sessions").join(format!("--{}--", folder.trim_start_matches('/').replace('/', "-"))).join(format!("2026-12-17T10-00-00-000Z_{id}.jsonl"));
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, lines.join("\n") + "\n").unwrap();
    last_written(&path, used);
}

/// Where a chat's program in a Terminal keeps its journal: in the user's
/// own state folder, wherever a test has its Core keep its own.
pub const CHATS: &str = ".local/state/moonship/chats";

/// The journal of a chat had here with `agent`, whose tab is gone, as the
/// chat's program wrote it: last at `used`. `head` is what its first line
/// says besides, as `,"through":"gemini@work"`.
#[allow(clippy::too_many_arguments)]
pub fn chat_journal(home: &Path, folder: &str, chat: &str, agent: &str, session: &str, said: &[(bool, &str)], used: u64, head: &str) {
    let mut lines = vec![
        format!(r#"{{"chat":"{chat}","agent":"{agent}","name":"{agent}","folder":{folder:?},"session":"","version":"0.36.1","created":{used}{head}}}"#),
        format!(r#"{{"session":"{session}"}}"#),
    ];
    for (n, (you, words)) in said.iter().enumerate() {
        let (kind, more) = if *you { ("user", r#","files":[],"state":"sent""#) } else { ("text", r#","turn":"t0""#) };
        lines.push(format!(r#"{{"id":"i{n}","kind":"{kind}","at":{}{more},"text":{words:?}}}"#, n + 1));
    }
    let path = home.join(CHATS).join(format!("{chat}.jsonl"));
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, lines.join("\n") + "\n").unwrap();
    last_written(&path, used);
}

/// Now, in milliseconds since 1970.
pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64
}

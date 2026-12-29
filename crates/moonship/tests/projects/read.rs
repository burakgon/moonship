//! Any conversation of a computer is read by its name, `AGENT:SESSION`, as a
//! message names one to an agent: open or closed, whoever its agent was, here
//! or over a Bridge.
use super::made_up::{agy_conversation, chat_journal, claude, claude_conversation, codex_conversation, pi_conversation, started};
use super::opencode_made::{self, SECOND};
use super::*;
use std::fs;

const ONE: &str = "6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d";
/// Begins as that one does.
const ALIKE: &str = "6f1d3c2a-9c5f-4a6b-8d8e-1f2a3b4c5d6e";
const PI: &str = "2e3d4c5b-6a7f-4e8d-9cab-1a2f3e4d5c6b";
const OPENCODE: &str = "ses_4f2a9c1e7b3dFfKq2LmN8pQrS1";
const AGY: &str = "1d2c3b4a-5f6e-4d7c-8b9a-0f1e2d3c4b5a";
/// Chats had here, by the names their journals have.
const GEMINI: &str = "00112233445566778899aabbccddeeff";
const LARGE: &str = "ffeeddccbbaa99887766554433221100";

fn orbit(host: &Host) -> String {
    let orbit = host.0.join("Orbit");
    fs::create_dir(&orbit).unwrap();
    orbit.to_str().unwrap().to_owned()
}

#[test]
fn what_was_said_in_a_closed_conversation_is_read_by_its_name_whoever_the_agent_was() {
    let host = Host::new();
    let orbit = &orbit(&host);
    claude_conversation(&host.0, orbit, ONE, "Which backoff for the bridge?", "The bridge", 1_797_000_900_000);
    pi_conversation(&host.0, orbit, PI, &[(true, "Which one for the upload?"), (false, "A backoff with full jitter.")], 1_797_000_800_000);
    let said = opencode_made::second(OPENCODE, orbit, Some("Retry the import"), 1_797_000_700_000, &[(true, "It fails"), (false, "The Backoff starts at 0.")], false);
    opencode_made::run(&host.0.join(".local/share/opencode"), &(SECOND.to_owned() + &said));
    agy_conversation(&host.0, orbit, AGY, &[("Load test of the status page", 1_797_000_600_000)]);
    chat_journal(&host.0, orbit, GEMINI, "gemini", "g-1", &[(true, "Review the retry change"), (false, "The backoff doubles.")], 1_797_000_500_000, "");
    let codex = codex_conversation(&host.0, orbit, "Rename the socket", 1_797_000_300_000, 1);
    let read = |name: String| host.ok(&["chat", "read", &name]);
    let bridge = read(format!("claude:{ONE}"));
    assert!(bridge.starts_with(&format!("The bridge · Claude Code · {orbit} · closed\n\n› Which backoff for the bridge?\n")) && bridge.ends_with("\nDone."), "{bridge}");
    // The first letters are enough, where they are those of one alone.
    assert_eq!(read(format!("claude:{}", &ONE[..8])), bridge);
    let pi = read(format!("pi:{}", &PI[..8]));
    assert!(pi.starts_with(&format!("Which one for the upload? · Pi · {orbit} · closed\n\n› Which one for the upload?\n")) && pi.contains("\nA backoff with full jitter."), "{pi}");
    // Of others the words alone are read, and what is printed says so.
    assert_eq!(read(format!("opencode:{OPENCODE}")), format!("Retry the import · OpenCode · {orbit} · closed\n! Only what was said is told here, not what OpenCode did.\n\n› It fails\n\nThe Backoff starts at 0."));
    assert_eq!(read(format!("agy:{AGY}")), format!("Load test of the status page · Antigravity · {orbit} · closed\n! Only what was said to Antigravity is told here, not its answers.\n\n› Load test of the status page"));
    assert_eq!(read(format!("gemini:{}", &GEMINI[..8])), format!("Review the retry change · Gemini CLI · {orbit} · closed\n\n› Review the retry change\n\nThe backoff doubles."));
    assert_eq!(host.fails(&["chat", "read", &format!("codex:{codex}")]), "moonship: Nothing was said in this conversation yet.\n");

    // One that is not named well enough.
    assert_eq!(host.fails(&["chat", "read", "claude:6f1d"]), "moonship: Name it by at least the first 8 letters of its id: claude:3f2a9c1e.\n");
    assert_eq!(host.fails(&["chat", "read", "claude:7a2e4d3b"]), "moonship: No conversation of Claude Code begins with 7a2e4d3b.\n");
    claude_conversation(&host.0, orbit, ALIKE, "And the lexer?", "The lexer", 1_797_000_950_000);
    assert_eq!(host.fails(&["chat", "read", &format!("claude:{}", &ONE[..8])]), format!("moonship: 2 conversations of Claude Code begin so: “The lexer” (claude:{ALIKE}), “The bridge” (claude:{ONE}). Name one whole.\n"));
    // What is to be done in one needs it open, and says how that is had.
    assert_eq!(host.fails(&["chat", "send", &format!("claude:{ONE}"), "Go on"]), format!("moonship: “The bridge” is closed. `moonship projects resume claude {ONE} chat` opens it again.\n"));
    // It was only read.
    assert!(started(&host.0).is_empty(), "{}", started(&host.0));
}

/// Open, it is read as its chat has it, also by an agent in a Terminal, and
/// takes a message by its name.
#[test]
fn an_open_conversation_is_read_where_it_stands_and_takes_a_message_by_its_name() {
    let host = Host::new();
    claude(&host.0);
    let orbit = &orbit(&host);
    claude_conversation(&host.0, orbit, ONE, "Which backoff for the bridge?", "The bridge", 1_797_000_900_000);
    fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{{orbit:?}:{{"hasTrustDialogAccepted":true}}}}}}"#)).unwrap();
    let terminal = integer(&host.ok(&["projects", "resume", "claude", ONE, "chat"]), "terminal");
    let name = format!("claude:{}", &ONE[..8]);
    let read = || String::from_utf8_lossy(&host.run(&["chat", "read", &name]).stdout).into_owned();
    // Its Terminal is told of a moment before its chat has what was said.
    until(|| {
        let read = read();
        read.lines().next().is_some_and(|over| over.ends_with(&format!(" · Claude Code · {orbit} · open in Terminal {terminal}"))) && ["\n› Which backoff for the bridge?\n", "\nDone.\n"].iter().all(|said| read.contains(said))
    });
    // Its Terminal is there a moment before its chat takes a message.
    let mut said = String::new();
    until(|| {
        let sent = host.run(&["chat", "send", &name, "--wait", "and the upload?"]);
        said = String::from_utf8_lossy(if sent.status.success() { &sent.stdout } else { &sent.stderr }).trim().to_owned();
        !said.ends_with("there is no chat in 1")
    });
    assert_eq!(said, "You said: and the upload?");
    until(|| {
        let read = read();
        read.contains("\n› and the upload?\n") && read.contains("\nYou said: and the upload?\n")
    });
    // An agent reads it as well, and it is told what was said in it alone.
    let said = host.0.join("said");
    let line = format!("{} chat read {name} --json > '{}' 2>&1; echo done >> '{1}'; exec cat", super::list::inside(&host), said.display());
    host.ok(&["open", "--", "sh", "-c", &line]);
    until(|| fs::read_to_string(&said).is_ok_and(|said| said.ends_with("done\n")));
    let said = fs::read_to_string(&said).unwrap();
    assert!(said.contains(r#""kind":"text""#) && said.contains("You said: and the upload?") && !said.contains("open in Terminal"), "{said}");
}

/// One of another computer is read there, a long one from its end, with how all
/// of it is read as whoever asks would ask for it.
#[test]
fn one_of_another_computer_is_read_there_and_a_long_one_from_its_end() {
    let (here, there) = (Host::new(), Host::new());
    let orbit = &orbit(&there);
    let journal = |chat: &str, turns: usize, words: usize, used: u64| {
        let said: Vec<(bool, String)> = (0..turns).flat_map(|n| [(true, format!("Question {n}")), (false, format!("Answer {n}{}", " word".repeat(words)))]).collect();
        let said: Vec<(bool, &str)> = said.iter().map(|(you, words)| (*you, words.as_str())).collect();
        chat_journal(&there.0, orbit, chat, "gemini", chat, &said, used, "");
    };
    journal(GEMINI, 200, 60, 1_797_000_500_000);
    here.bridge_to(&there);
    let name = format!("gemini:{}", &GEMINI[..8]);
    let own = there.ok(&["chat", "read", &name]);
    let mut lines = own.lines();
    assert_eq!(lines.next(), Some(format!("Question 0 · Gemini CLI · {orbit} · closed").as_str()));
    let left = lines.next().unwrap_or_default();
    assert!(left.starts_with("! What was said before this is left out: ") && left.ends_with(&format!(" messages. `moonship chat read --all {name}` prints all of it.")), "{left}");
    assert!(own.len() < 25 << 10 && lines.nth(1).is_some_and(|line| line.starts_with("› Question ")) && own.contains("\nAnswer 199 word"), "{own}");
    let all = there.ok(&["chat", "read", "--all", &name]);
    assert!(all.matches("\n› Question ").count() == 200 && !all.contains("left out"), "{}", all.len());

    let on = |args: &[&str]| here.ok(&[&["--on", "studio", "chat", "read"], args].concat());
    assert_eq!(on(&[&name]), own.replace("`moonship chat", "`moonship --on studio chat"));
    assert_eq!(on(&["--all", &name]), all);
    // More than one answer holds comes in parts, and is all of it.
    journal(LARGE, 300, 1600, 1_797_000_600_000);
    let name = format!("gemini:{LARGE}");
    let all = there.ok(&["chat", "read", "--all", "--json", &name]);
    assert!(all.len() > 2 << 20, "{}", all.len());
    assert!(on(&["--all", "--json", &name]) == all);
    // Why not is said there.
    assert_eq!(here.fails(&["--on", "studio", "chat", "read", "gemini:99999999"]), "moonship: No conversation of Gemini CLI begins with 99999999.\n");
    assert_eq!(here.fails(&["chat", "read", &name]), format!("moonship: No conversation of Gemini CLI begins with {LARGE}.\n"));
}

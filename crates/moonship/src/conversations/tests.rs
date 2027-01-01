use super::*;
use crate::chat::journal::Journal;
use crate::chat::js::J;
use std::io::{BufRead, Seek, SeekFrom, Write};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const ONE: &str = "6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d";
const TWO: &str = "7a2e4d3b-9c5f-4a6b-8d8e-1f2a3b4c5d6e";
const THREE: &str = "8b3f5e4c-ad60-4b7c-9e9f-2a3b4c5d6e7f";
const FOUR: &str = "9c406f5d-be71-4c8d-8fa0-3b4c5d6e7f80";

/// A made-up home, gone with the test.
struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Home {
        let home = std::env::temp_dir().join(format!("ms-talks-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        Home(home.canonicalize().unwrap())
    }

    /// A folder that is there, in the home.
    fn folder(&self, name: &str) -> String {
        let folder = self.0.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder.to_str().unwrap().to_owned()
    }

    fn write(&self, path: &str, text: &str) -> PathBuf {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }

    /// Claude Code's folder name for `folder`.
    fn claude(&self, folder: &str, id: &str, lines: &[String]) -> PathBuf {
        let name: String = folder.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_string() } else { "-".repeat(c.len_utf16()) }).collect();
        self.write(&format!("claude/projects/{name}/{id}.jsonl"), &(lines.join("\n") + "\n"))
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn agent(name: &str) -> &'static Agent {
    super::agent(name).unwrap()
}

fn read(name: &str, home: &Path) -> Vec<Conversation> {
    let mut found = (agent(name).read)(home, &mut Memo::default(), None);
    found.sort_by(|a, b| a.id.cmp(&b.id));
    found
}

fn titles(found: &[Conversation]) -> Vec<(&str, &str)> {
    found.iter().map(|c| (c.id.as_str(), c.title.as_str())).collect()
}

/// Records as Claude Code writes them.
fn record(kind: &str, cwd: &str, more: &str) -> String {
    format!(r#"{{"parentUuid":null,"isSidechain":false,"type":"{kind}","cwd":{},"sessionId":"x","entrypoint":"cli"{more}}}"#, quoted(cwd))
}

fn person(cwd: &str, words: &str) -> String {
    record("user", cwd, &format!(r#","message":{{"role":"user","content":{}}}"#, quoted(words)))
}

fn titled_line(kind: &str, key: &str, text: &str) -> String {
    format!(r#"{{"type":"{kind}","{key}":{},"sessionId":"x"}}"#, quoted(text))
}

#[test]
fn claude_codes_title_is_the_last_it_gave_and_its_folder_the_first_named_as_its_folder_is() {
    let home = Home::new("claude");
    let (orbit, atlas) = (home.folder("Orbit"), home.folder("Çalışma 🚀 atlas"));
    let claude = home.0.join("claude");
    home.claude(&orbit, ONE, &[
        // Moved on since: the folder is where it was begun.
        r#"{"type":"queue-operation","operation":"enqueue"}"#.into(),
        person(&orbit, "Fix the flaky bridge test\nIt fails one run in ten"),
        record("assistant", &format!("{orbit}/deep"), ""),
        titled_line("ai-title", "aiTitle", "Flaky bridge"),
        titled_line("ai-title", "aiTitle", "Fix the flaky bridge test"),
        titled_line("last-prompt", "lastPrompt", "and now the other one"),
    ]);
    home.claude(&atlas, TWO, &[
        // A command and what Claude Code says for itself come first.
        person(&atlas, "<command-name>/model</command-name>"),
        record("user", &atlas, r#","isMeta":true,"message":{"role":"user","content":"Caveat: the messages below"}"#),
        record("user", &atlas, r#","message":{"role":"user","content":[{"type":"image","source":{}},{"type":"text","text":"Çiz yeni seçiciyi 🎨\nayrıntılar"}]}"#),
        titled_line("last-prompt", "lastPrompt", "Çiz yeni seçiciyi"),
        titled_line("custom-title", "customTitle", "Yeni seçici 🎨 çizimi"),
        titled_line("agent-name", "agentName", "designer"),
    ]);
    // Short, with no title near its end: its first message.
    home.claude(&orbit, THREE, &[person(&orbit, "  \n  Rename the   Keeper's socket\u{7}  "), record("assistant", &orbit, "")]);
    let found = read("claude", &claude);
    assert_eq!(titles(&found), [(ONE, "Fix the flaky bridge test"), (TWO, "Yeni seçici 🎨 çizimi"), (THREE, "Rename the Keeper's socket")]);
    assert_eq!(found.iter().map(|c| c.folder.as_str()).collect::<Vec<_>>(), [orbit.as_str(), atlas.as_str(), orbit.as_str()]);
    assert!(found.iter().all(|c| c.agent == "claude" && c.used > 0 && !c.running));
    // Of what it found, only the one asked for.
    assert_eq!(titles(&(agent("claude").read)(&claude, &mut Memo::default(), Some(TWO))), [(TWO, "Yeni seçici 🎨 çizimi")]);
}

#[test]
fn a_conversation_says_the_branch_it_was_on_where_its_agent_writes_it_down() {
    let home = Home::new("branch");
    let orbit = home.folder("Orbit");
    let claude = home.0.join("claude");
    let on = |branch: &str, line: String| line.replacen(r#""type":"#, &format!(r#""gitBranch":{},"type":"#, quoted(branch)), 1);
    // The last it was on, whatever was said about others.
    home.claude(&orbit, ONE, &[
        on("main", person(&orbit, "Fix the flaky bridge test")),
        on("fix/köprü", record("assistant", &orbit, r#","message":{"content":[{"type":"text","text":"It says \"gitBranch\":\"wrong\" there."}]}"#)),
        titled_line("ai-title", "aiTitle", "Flaky bridge"),
    ]);
    // Between two branches, and in no repository, there is none.
    home.claude(&orbit, TWO, &[on("main", person(&orbit, "Look at the tag")), on("HEAD", record("assistant", &orbit, ""))]);
    home.claude(&orbit, THREE, &[person(&orbit, "Sort the notes")]);
    let branches = |found: &[Conversation]| found.iter().map(|c| c.branch.clone()).collect::<Vec<_>>();
    assert_eq!(branches(&read("claude", &claude)), ["fix/köprü", "", ""]);
    // Codex says where it began, behind what it was told to be.
    let codex = home.0.join("codex");
    let ids = ["01a285bf-0c60-7511-a102-89437ce62cbb", "01a285da-3580-7511-a102-89437ce62cbd"];
    let long = "\\\"branch\\\":\\\"wrong\\\" ".repeat(4000);
    for (id, git) in [(ids[0], r#","git":{"commit_hash":"0a1b","branch":"rename-socket","repository_url":"https://example.com/o.git"}"#), (ids[1], "")] {
        let first = format!(r#"{{"type":"session_meta","payload":{{"id":"{id}","cwd":{},"base_instructions":{{"text":"{long}"}}{git}}}}}"#, quoted(&orbit));
        assert!(first.len() > 64 << 10);
        home.write(&format!("codex/sessions/2026/12/17/rollout-2026-12-17T23-43-40-{id}.jsonl"), &format!("{first}\n{{}}\n"));
    }
    home.write("codex/session_index.jsonl", &ids.map(|id| format!(r#"{{"id":"{id}","thread_name":"Named","updated_at":"2026-12-17T17:43:45.411739Z"}}"#)).join("\n"));
    assert_eq!(branches(&read("codex", &codex)), ["rename-socket", ""]);
    // It is told last, for a reader that knows it.
    let told = J::parse(&read("claude", &claude)[0].json(true, None)).unwrap();
    assert_eq!(told.str("branch"), Some("fix/köprü"));
}

#[test]
fn what_no_person_said_and_what_a_program_ran_are_not_offered() {
    let home = Home::new("left-out");
    let orbit = home.folder("Orbit");
    let claude = home.0.join("claude");
    // `claude -p`.
    let program = |cwd: &str, words: &str| person(cwd, words).replace(r#""entrypoint":"cli""#, r#""entrypoint":"sdk-cli""#);
    home.claude(&orbit, ONE, &[program(&orbit, "Summarize the log"), titled_line("ai-title", "aiTitle", "Log summary")]);
    // Named, but nobody said anything.
    home.claude(&orbit, TWO, &[record("system", &orbit, ""), titled_line("custom-title", "customTitle", "Empty")]);
    // A sub-agent's own, deeper.
    let path = home.claude(&orbit, THREE, &[person(&orbit, "Survey the repository")]);
    std::fs::create_dir_all(path.with_extension("").join("subagents")).unwrap();
    std::fs::rename(&path, path.with_extension("").join("subagents").join(format!("{THREE}.jsonl"))).unwrap();
    // One whose records never name its folder.
    let other = home.folder("Other");
    let wrong = home.claude(&orbit, THREE, &[person(&other, "Elsewhere")]);
    assert!(read("claude", &claude).is_empty(), "{:?}", read("claude", &claude));
    // Its folder named, in a line cut off where its beginning is read.
    std::fs::write(&wrong, format!("{}\n{}", person(&orbit, "Found at last"), record("user", &orbit, &format!(r#","message":{{"content":"{}"#, "x".repeat(300 << 10))))).unwrap();
    assert_eq!(titles(&read("claude", &claude)), [(THREE, "Found at last")]);
    // One begun in a Moonship chat is a person's, and offered.
    let chat = |cwd: &str, words: &str| person(cwd, words).replace(r#""entrypoint":"cli""#, r#""entrypoint":"moonship""#);
    home.claude(&orbit, TWO, &[chat(&orbit, "Draw the chat")]);
    assert_eq!(titles(&read("claude", &claude)), [(TWO, "Draw the chat"), (THREE, "Found at last")]);
}

#[test]
fn a_folder_of_conversations_that_is_a_link_is_read_as_claude_code_reads_it() {
    let home = Home::new("linked");
    let orbit = home.folder("Orbit");
    let path = home.claude(&orbit, ONE, &[person(&orbit, "Kept elsewhere")]);
    let (kept, at) = (home.0.join("kept"), path.parent().unwrap().to_owned());
    std::fs::rename(&at, &kept).unwrap();
    std::os::unix::fs::symlink(&kept, &at).unwrap();
    assert_eq!(titles(&read("claude", &home.0.join("claude"))), [(ONE, "Kept elsewhere")]);
}

#[test]
fn a_very_large_conversation_is_read_at_its_two_ends_only() {
    let home = Home::new("large");
    let orbit = home.folder("Orbit");
    let claude = home.0.join("claude");
    let path = home.claude(&orbit, ONE, &[person(&orbit, "Profile the renderer")]);
    // 300 MB, all but its ends never written: sparse, so reading it whole
    // would take a long time and give nothing.
    let mut file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    file.set_len(300 << 20).unwrap();
    // A name given to it 1 MB before its end: further back than its
    // titles are looked for.
    file.seek(SeekFrom::Start((300 << 20) - (1 << 20))).unwrap();
    writeln!(file, "\n{}", titled_line("custom-title", "customTitle", "Read whole")).unwrap();
    let mut file = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
    writeln!(file, "\n{}", titled_line("ai-title", "aiTitle", "Renderer profile")).unwrap();
    let began = crate::sys::worked();
    assert_eq!(titles(&read("claude", &claude)), [(ONE, "Renderer profile")]);
    let worked = crate::sys::worked() - began;
    assert!(worked < Duration::from_secs(2), "{worked:?}");
}

#[test]
fn a_list_asked_for_again_reads_only_what_changed_and_leaves_out_what_has_no_folder() {
    let home = Home::new("memo");
    let (orbit, gone) = (home.folder("Orbit"), home.folder("Gone"));
    let claude = home.0.join("claude");
    let first = home.claude(&orbit, ONE, &[person(&orbit, "First words")]);
    home.claude(&gone, TWO, &[person(&gone, "Its folder goes")]);
    std::fs::remove_dir(&gone).unwrap();
    let homes = [(agent("claude"), Some(claude.clone()), String::new())];
    let mut memo = Memo::default();
    assert_eq!(titles(&list_in(&homes, &[], &mut memo)), [(ONE, "First words")]);
    // Unreadable now, but as long and as old as it was: not read again.
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&first, std::fs::Permissions::from_mode(0o000)).unwrap();
    assert_eq!(titles(&list_in(&homes, &[], &mut memo)), [(ONE, "First words")]);
    assert!(list_in(&homes, &[], &mut Memo::default()).is_empty(), "a new reader reads it");
    // Changed, it is read again.
    std::fs::set_permissions(&first, std::fs::Permissions::from_mode(0o600)).unwrap();
    let mut file = std::fs::OpenOptions::new().append(true).open(&first).unwrap();
    writeln!(file, "{}", titled_line("custom-title", "customTitle", "Named")).unwrap();
    assert_eq!(titles(&list_in(&homes, &[], &mut memo)), [(ONE, "Named")]);
    // And forgotten once it is gone.
    std::fs::remove_file(&first).unwrap();
    assert!(list_in(&homes, &[], &mut memo).is_empty());
    assert!(!memo.files.kept.contains_key(&first) && memo.files.kept.len() == 1, "{:?}", memo.files.kept.keys().collect::<Vec<_>>());
}

#[test]
fn codex_offers_what_its_index_names_where_its_record_says_it_works() {
    let home = Home::new("codex");
    let (orbit, atlas) = (home.folder("Orbit"), home.folder("Atlas"));
    let codex = home.0.join("codex");
    // Begun on 2026-12-17 around 20:43 UTC: its id says so.
    let ids = ["01a285bf-0c60-7511-a102-89437ce62cbb", "01a2860e-16c0-7511-a102-89437ce62cbc", "01a285da-3580-7511-a102-89437ce62cbd", "01a285c0-0c60-7511-a102-89437ce62cbe"];
    let session = |id: &str, cwd: &str| format!(r#"{{"timestamp":"2026-12-17T20:43:40.000Z","type":"session_meta","payload":{{"id":"{id}","timestamp":"2026-12-17T20:43:40.000Z","cwd":{},"originator":"codex_cli_rs","cli_version":"0.160.0","instructions":"{}","source":"cli"}}}}"#, quoted(cwd), "\\\"cwd\\\":\\\"/not/this\\\" ".repeat(2000));
    home.write(&format!("codex/sessions/2026/12/17/rollout-2026-12-17T23-43-40-{}.jsonl", ids[0]), &format!("{}\n{{}}\n", session(ids[0], &orbit)));
    // Kept on the next day by the clock of a computer east of there, and
    // edited: its first record counts.
    home.write(&format!("codex/sessions/2026/12/18/rollout-2026-12-18T00-10-00-{}.jsonl", ids[1]), &format!("{}\n", session(ids[1], &atlas)));
    home.write(&format!("codex/sessions/2026/12/18/rollout-2026-12-18T00-10-00-{}_{ONE}.jsonl", ids[1]), &format!("{}\n", session(ids[1], &orbit)));
    // One Codex made for its own reviewer, named as one of the person's
    // could be: its record says whose it is, before its instructions, as
    // Codex writes it.
    let reviewer = format!(r#""cli_version":"0.160.0","source":{{"subagent":{{"other":"guardian"}}}},"thread_source":"guardian_review","parent_thread_id":"{}","#, ids[0]);
    let review = session(ids[3], &orbit).replace(r#""cli_version":"0.160.0","#, &reviewer).replace(r#","source":"cli""#, "");
    home.write(&format!("codex/sessions/2026/12/17/rollout-2026-12-17T23-43-41-{}.jsonl", ids[3]), &format!("{review}\n"));
    let line = |id: &str, name: &str| format!(r#"{{"id":"{id}","thread_name":{},"updated_at":"2026-12-17T17:43:45.411739Z"}}"#, quoted(name));
    home.write("codex/session_index.jsonl", &[
        line(ids[0], "Rename the Keeper's socket"),
        line(ids[1], "Draw the picker"),
        // Named again: the last counts.
        line(ids[0], "Rename the Keeper’s socket ✨"),
        line(ids[3], "Guardian review"),
        // Named, with no record: not offered.
        line(ids[2], "Nowhere"),
        "{not json".into(),
    ].join("\n"));
    let found = read("codex", &codex);
    assert_eq!(titles(&found), [(ids[0], "Rename the Keeper’s socket ✨"), (ids[1], "Draw the picker")]);
    assert_eq!(found.iter().map(|c| c.folder.as_str()).collect::<Vec<_>>(), [orbit.as_str(), atlas.as_str()]);
    assert!(found.iter().all(|c| c.agent == "codex" && c.used > 0));
    assert_eq!(command("codex", ids[0]), Some(vec!["codex".into(), "resume".into(), ids[0].into()]));
}

#[test]
fn antigravity_offers_each_conversation_a_person_typed_in() {
    let home = Home::new("agy");
    let (orbit, atlas) = (home.folder("Orbit"), home.folder("Atlas"));
    let agy = home.0.join("agy");
    let line = |words: &str, at: u64, folder: &str, id: Option<&str>| {
        let id = id.map(|id| format!(r#","conversationId":"{id}""#)).unwrap_or_default();
        format!(r#"{{"display":{},"timestamp":{at},"workspace":{}{id}}}"#, quoted(words), quoted(folder))
    };
    home.write("agy/history.jsonl", &[
        line("Draw the new picker\nwith a search field", 1_797_000_000_000, &orbit, Some(ONE)),
        // Typed outside a conversation.
        line("/help", 1_797_000_001_000, &orbit, None),
        line("Make it smaller", 1_797_000_002_000, &atlas, Some(ONE)),
        // Its own commands say nothing: one opened and left is none.
        line("/model", 1_797_000_002_500, &orbit, Some(TWO)),
        line("Önizlemeyi düzelt 🔧", 1_797_000_003_000, &orbit, Some(TWO)),
        line("/exit", 1_797_000_004_000, &atlas, Some(TWO)),
        line("/resume", 1_797_000_005_000, &orbit, Some(THREE)),
        // Another is a message, as is a path.
        line("/review the picker", 1_797_000_001_500, &orbit, Some(FOUR)),
    ].join("\n"));
    let found = read("antigravity", &agy);
    assert_eq!(titles(&found), [(ONE, "Draw the new picker"), (TWO, "Önizlemeyi düzelt 🔧"), (FOUR, "/review the picker")]);
    assert_eq!((found[1].used, found[1].folder.as_str()), (1_797_000_003_000, orbit.as_str()));
    assert_eq!((found[0].used, found[0].folder.as_str()), (1_797_000_002_000, atlas.as_str()));
    assert_eq!(command("antigravity", ONE), Some(vec!["agy".into(), "--conversation".into(), ONE.into()]));
}

/// OpenCode's names for conversations.
const SES: [&str; 7] = [
    "ses_4f2a9c1e7b3dFfKq2LmN8pQrS1",
    "ses_4f2a9c1e7b3cAbKq2LmN8pQrS2",
    "ses_4f2a9c1e7b3bXyKq2LmN8pQrS3",
    "ses_4f2a9c1e7b3aZzKq2LmN8pQrS4",
    "ses_4f2a9c1e7b39QqKq2LmN8pQrS5",
    "ses_4f2a9c1e7b38WwKq2LmN8pQrS6",
    "ses_4f2a9c1e7b37EeKq2LmN8pQrS7",
];

/// OpenCode's conversations as they are told, the newest first.
fn opencode(data: &Path) -> Vec<(String, String, String, u64)> {
    (agent("opencode").read)(data, &mut Memo::default(), None).into_iter().map(|c| (c.id, c.title, c.folder, c.used)).collect()
}

#[test]
fn opencode_offers_what_its_first_layout_and_its_second_keep() {
    use crate::opencode_made::{self as made, FIRST, PARTS, SECOND};
    let home = Home::new("opencode");
    let (orbit, atlas) = (home.folder("Orbit"), home.folder("It's atlas ş"));
    let told = |id: &str, title: &str, folder: &str, used: u64| (id.to_owned(), title.to_owned(), folder.to_owned(), used);
    let data = home.0.join("one/opencode");
    // OpenCode 1: not a sub-agent's, nor one put away; one it has not named
    // is called by the first words of the person.
    made::run(&data, &[
        FIRST.to_owned(),
        made::first(SES[0], &orbit, "Why does the queue stall?", 5_000, &[(true, "Why?"), (false, "It waits.")]),
        made::first(SES[1], &atlas, "Çiz ve \"boya\"", 7_000, &[(true, "Çiz")]),
        made::first(SES[2], &orbit, "A sub-agent's", 8_000, &[(true, "Look")]),
        made::first(SES[3], &orbit, "Put away", 9_000, &[(true, "Old")]),
        made::first(SES[4], &orbit, "New session - 2026-12-17T10:00:00.000Z", 6_000, &[(true, "Draw the picker\nwith a field")]),
        format!("UPDATE session SET parent_id = '{}' WHERE id = '{}'; UPDATE session SET time_archived = 1 WHERE id = '{}';", SES[0], SES[2], SES[3]),
    ].concat());
    let one = [told(SES[1], "Çiz ve \"boya\"", &atlas, 7_000), told(SES[4], "Draw the picker", &orbit, 6_000), told(SES[0], "Why does the queue stall?", &orbit, 5_000)];
    assert_eq!(opencode(&data), one);
    // OpenCode 2 took them over at 10 000 and left the old rows: what it
    // renamed, deleted and put away since is told as it has it, and what an
    // OpenCode 1 began since is there too.
    let since = [
        SECOND.to_owned(),
        PARTS.to_owned(),
        made::second(SES[0], &orbit, Some("The queue, found"), 12_000, &[(true, "Why?"), (false, "It waits.")], false),
        made::second(SES[4], &orbit, Some("New session - 2026-12-17T10:00:00.000Z"), 6_000, &[(true, "Draw the picker\nwith a field")], false),
        made::second(SES[5], &atlas, None, 13_000, &[(true, "  \nKuyruğu say"), (false, "Üç.")], true),
        made::moved(10_000),
        made::first(SES[6], &orbit, "Begun with the first again", 11_000, &[(true, "Again")]),
    ].concat();
    made::run(&data, &since);
    let two = [
        told(SES[5], "Kuyruğu say", &atlas, 13_000),
        told(SES[0], "The queue, found", &orbit, 12_000),
        told(SES[6], "Begun with the first again", &orbit, 11_000),
        told(SES[4], "Draw the picker", &orbit, 6_000),
    ];
    assert_eq!(opencode(&data), two);
    // Each is found by its id alone, but one that is gone.
    let found = |id: &str| find_in(agent("opencode"), &data, "", id).unwrap().map(|c| c.title);
    assert_eq!((found(SES[0]).as_deref(), found(SES[1]), found(SES[6]).as_deref()), (Some("The queue, found"), None, Some("Begun with the first again")));
    // An OpenCode 2 that found nothing there has its own tables alone, and
    // before it had one for the parts of an answer, not that either.
    let data = home.0.join("two/opencode");
    made::run(&data, &[SECOND.to_owned(), made::second(SES[0], &orbit, Some("A new one"), 1_000, &[(true, "New")], false)].concat());
    assert_eq!(opencode(&data), [told(SES[0], "A new one", &orbit, 1_000)]);
}

/// The journal of a chat, as its program writes it: its head, then these
/// lines, last written at `used`.
fn journal(home: &Home, chat: &str, head: J, lines: &[&str], used: u64) -> PathBuf {
    let path = home.0.join(format!("chats/{chat}.jsonl"));
    let mut journal = Journal::create(&path, &head.with("chat", chat).with("session", "").with("version", "0.37.2").with("created", 5.0)).unwrap();
    for line in lines {
        journal.append(line, false).unwrap();
    }
    drop(journal);
    std::fs::File::options().append(true).open(&path).unwrap().set_modified(UNIX_EPOCH + Duration::from_millis(used)).unwrap();
    path
}

#[test]
fn a_chat_no_agent_lists_itself_is_offered_by_its_journal_and_none_is_twice() {
    let home = Home::new("journals");
    let orbit = home.folder("Orbit");
    let head = |agent: &str| J::obj().with("agent", agent).with("folder", orbit.as_str());
    let id = |n: u8| format!("{n:032x}");
    let hello = r#"{"id":"u1","kind":"user","at":1,"text":"Hello there\nand more","state":"sent"}"#;
    // Named by its agent; named by nobody; through a profile.
    journal(&home, &id(1), head("gemini"), &[r#"{"session":"g-1"}"#, hello, r#"{"title":"Review the retry"}"#], 9_000);
    journal(&home, &id(2), head("qwen"), &[hello], 8_000);
    journal(&home, &id(3), head("kimi").with("through", "kimi@work"), &[hello], 7_000);
    // Nothing was said in it, or all of it was taken back; it was played;
    // its folder is gone; its agent has nothing of it.
    journal(&home, &id(4), head("cline"), &[r#"{"title":"Empty"}"#], 6_000);
    journal(&home, &id(5), head("cline"), &[hello, r#"{"id":"u1","kind":"gone","at":-1}"#], 6_000);
    journal(&home, &id(6), head("droid").with("play", true), &[hello], 6_000);
    journal(&home, &id(7), J::obj().with("agent", "auggie").with("folder", "/nowhere/at all"), &[hello], 6_000);
    journal(&home, &id(8), head("claude"), &[hello], 6_000);
    // One conversation opened as a chat twice is the newer one.
    let same = r#"{"session":"d-1"}"#;
    journal(&home, &id(9), head("droid"), &[same, hello], 5_000);
    journal(&home, &id(10), head("droid"), &[same, hello], 5_500);
    // Antigravity lists the first itself, and knows nothing of the second.
    home.write("agy/history.jsonl", &format!(r#"{{"display":"Load test","timestamp":3000,"workspace":{},"conversationId":"{ONE}"}}"#, quoted(&orbit)));
    let both = journal(&home, &id(11), head("antigravity"), &[&format!(r#"{{"session":"{ONE}"}}"#), hello], 4_000);
    journal(&home, &id(12), head("antigravity"), &[&format!(r#"{{"session":"{TWO}"}}"#), hello], 2_000);
    home.write("chats/notes.jsonl", "not a chat's\n");
    let homes: Vec<Place> = vec![(agent("antigravity"), Some(home.0.join("agy")), String::new())];
    let chats = [home.0.join("nowhere"), home.0.join("chats")];
    let mut memo = Memo::default();
    // A journal nobody has open is not running. What another test starts at
    // that moment holds one written just before open until its program runs.
    let let_go = |memo: &mut Memo| {
        let until = crate::patience::patience();
        loop {
            let found = list_in(&homes, &chats, memo);
            let open: Vec<_> = found.iter().filter(|c| c.running).map(|c| &c.id).collect();
            if open.is_empty() {
                return found;
            }
            assert!(Instant::now() < until, "nobody has these open, and they still count as open: {open:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let found = let_go(&mut memo);
    assert_eq!(found.iter().map(|c| (c.agent, c.id.clone(), c.title.as_str(), c.used)).collect::<Vec<_>>(), [
        ("gemini", id(1), "Review the retry", 9_000),
        ("qwen", id(2), "Hello there", 8_000),
        ("kimi", id(3), "Hello there", 7_000),
        ("claude", id(8), "Hello there", 6_000),
        ("droid", id(10), "Hello there", 5_500),
        ("antigravity", ONE.to_owned(), "Load test", 4_000),
        ("antigravity", id(12), "Hello there", 2_000),
    ]);
    assert_eq!(found[5].journal.as_ref(), Some(&both));
    assert_eq!(found.iter().map(|c| (c.only_here(), c.running)).collect::<Vec<_>>(), [(true, false), (true, false), (true, false), (true, false), (true, false), (false, false), (true, false)]);
    // It is told as a chat, by the name the chat has.
    assert_eq!(found[2].json(false, Some(4)), format!(r#"{{"agent":"kimi","id":"{}","title":"Hello there","folder":{},"used":7000,"chat":true,"journal":true,"terminal":4,"profile":"kimi@work"}}"#, id(3), quoted(&orbit)));
    // One whose program has it open is running; and it is looked up by its
    // name, with its agent's.
    let open = Journal::open(found[0].journal.as_ref().unwrap()).unwrap();
    assert!(list_in(&homes, &chats, &mut memo)[0].running);
    drop(open);
    let_go(&mut memo);
    let found = |agent: &str, id: &str| journals::find(agent, id, &chats).unwrap().map(|c| c.title);
    assert_eq!((found("gemini", &id(1)).as_deref(), found("qwen", &id(1)), found("gemini", &id(99)), found("claude", &id(8)).as_deref()), (Some("Review the retry"), None, None, Some("Hello there")));
}

/// A program that holds `path` open, called `name`, until it is dropped.
struct Holder(Child);

impl Holder {
    fn of(path: &Path, name: &str) -> Holder {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut child = Command::new("/bin/sh").args(["-c", "exec 9>\"$1\"; echo held; read x", name]).arg(path).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let mut line = String::new();
        std::io::BufReader::new(child.stdout.as_mut().unwrap()).read_line(&mut line).unwrap();
        assert_eq!(line, "held\n");
        Holder(child)
    }
}

impl Drop for Holder {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn one_a_live_program_holds_is_running_by_each_agents_own_sign() {
    let home = Home::new("running");
    let (claude, codex, agy) = (home.0.join("claude"), home.0.join("codex"), home.0.join("agy"));
    let running = |name: &str, home: &Path| {
        let folders: Vec<PathBuf> = (agent(name).locks)(home).into_iter().collect();
        let mut ids: Vec<String> = (agent(name).running)(home, &Held::look(&folders)).into_iter().collect();
        ids.sort();
        ids
    };
    // Claude Code writes down each session that runs under its process.
    let own = std::process::id();
    home.write(&format!("claude/sessions/{own}.json"), &format!(r#"{{"pid":{own},"sessionId":"{ONE}","cwd":"/w","kind":"interactive","name":"x"}}"#));
    home.write("claude/sessions/999999.json", &format!(r#"{{"pid":999999,"sessionId":"{TWO}","cwd":"/w"}}"#));
    assert_eq!(running("claude", &claude), [ONE]);
    // Its number given since to a process begun after the file was written.
    let mut later = Command::new("/bin/sleep").arg("30").spawn().unwrap();
    let file = home.write(&format!("claude/sessions/{}.json", later.id()), &format!(r#"{{"pid":{},"sessionId":"{THREE}","cwd":"/w"}}"#, later.id()));
    std::fs::File::options().write(true).open(&file).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(3600)).unwrap();
    assert_eq!(running("claude", &claude), [ONE]);
    std::fs::File::options().write(true).open(&file).unwrap().set_modified(std::time::SystemTime::now()).unwrap();
    assert_eq!(running("claude", &claude), [ONE, THREE]);
    let _ = (later.kill(), later.wait());
    std::fs::remove_file(&file).unwrap();
    // A Codex that runs by itself holds the lock of its conversation; the
    // server all of them share is joined, not run twice.
    std::fs::create_dir_all(codex.join("thread-writer-locks")).unwrap();
    home.write(&format!("codex/thread-writer-locks/{THREE}.lock"), "");
    assert!(running("codex", &codex).is_empty());
    let alone = Holder::of(&codex.join(format!("thread-writer-locks/{ONE}.lock")), "codex");
    let shared = Holder::of(&codex.join(format!("thread-writer-locks/{TWO}.lock")), "app-server");
    assert_eq!(running("codex", &codex), [ONE]);
    drop((alone, shared));
    assert!(running("codex", &codex).is_empty());
    // Antigravity holds the lock of what it shows; those it left stay.
    home.write(&format!("agy/presence/{ONE}.lock"), "");
    let shows = Holder::of(&agy.join(format!("presence/{TWO}.lock")), "agy");
    assert_eq!(running("antigravity", &agy), [TWO]);
    drop(shows);
    assert!(running("antigravity", &agy).is_empty());
}

#[test]
fn two_accounts_have_two_of_one_name_unless_a_link_makes_them_one() {
    let home = Home::new("one-name");
    let kept = |account: &str| home.write(&format!("{account}/projects/-w-orbit/{ONE}.jsonl"), &(person("/w/orbit", "A game studio") + "\n"));
    let folder = |account: &str| home.0.join(account);
    kept("work");
    kept("copy");
    let two = |one: &str, other: &str| two_of_one_name("claude", ONE, &folder(one), &folder(other));
    assert!(two("work", "copy") && two("copy", "work"));
    // One account is one, also by another way to its folder.
    std::os::unix::fs::symlink(folder("work"), folder("work-too")).unwrap();
    assert!(!two("work", "work") && !two("work", "work-too"));
    // Two that keep their conversations in one place, all or this one, which
    // is not listed of the account that has a link to it alone.
    std::fs::create_dir_all(folder("all")).unwrap();
    std::os::unix::fs::symlink(folder("work").join("projects"), folder("all/projects")).unwrap();
    std::fs::create_dir_all(folder("this/projects/-w-orbit")).unwrap();
    std::os::unix::fs::symlink(folder(&format!("work/projects/-w-orbit/{ONE}.jsonl")), folder(&format!("this/projects/-w-orbit/{ONE}.jsonl"))).unwrap();
    assert!(!two("work", "all") && two("copy", "all") && !two("work", "this"));
    // Where one has none by that name nobody can tell, and it may be the same.
    std::fs::create_dir_all(folder("empty/projects")).unwrap();
    assert!(!two("work", "empty") && !two("empty", "work") && !two("work", "gone"));
    let other = |profile: &str, account: &str| Elsewhere { profile: profile.into(), agent: "claude".into(), folder: folder(account) };
    let others = [other("claude@work", "work"), other("claude@copy", "copy"), other("claude@all", "all"), other("claude@empty", "empty")];
    assert_eq!(others_by_that_name("claude", ONE, &folder("work"), &others), ["claude@copy"]);
    assert_eq!(others_by_that_name("claude", ONE, &folder("copy"), &others), ["claude@work", "claude@all"]);
    // By its account it is that one's, and by none the first.
    let whose = |folder: Option<&str>| find_kept_in("claude", ONE, &others, folder.map(|account| home.0.join(account)).as_deref()).unwrap().map(|c| c.profile);
    assert_eq!((whose(Some("work")).as_deref(), whose(Some("copy")).as_deref(), whose(Some("empty")), whose(None)), (Some("claude@work"), Some("claude@copy"), None, None));
    assert_eq!(find("claude", ONE, &others).unwrap().map(|c| (home_of(&c, &others), c.profile)), Some((Some(folder("work")), "claude@work".to_owned())));
}

#[test]
fn a_title_is_one_line_of_at_most_120_characters_that_shows() {
    assert_eq!(titled("\n\n  first\u{1b}[31m line \u{202e}here\nsecond").as_deref(), Some("first[31m line here"));
    let long = "ğ".repeat(119) + "👩‍💻 and more";
    assert_eq!(titled(&long).map(|t| t.chars().count()), Some(119), "a cluster drawn as one is not cut");
    assert_eq!(titled(&"a".repeat(130)).map(|t| t.len()), Some(120));
    assert_eq!(titled(" \n\t "), None);
    // Not by what the first message quotes, and a file in it by its name.
    assert_eq!(titled("> **[a.rs, line 4]: src/a.rs:4**\n> let a = 1;\n\nWhy [a.rs, line 4], and [Pasted Picture 1.png]?").as_deref(), Some("Why a.rs, and ?"));
    assert_eq!(titled("> **Terminal 2**\n> error").as_deref(), Some("> **Terminal 2**"));
}

#[test]
fn another_accounts_conversations_are_listed_with_the_profile_that_keeps_them_and_found_through_it() {
    let home = Home::new("accounts");
    let orbit = home.folder("Orbit");
    let (usual, work) = (home.0.join("claude"), home.0.join("work"));
    home.claude(&orbit, ONE, &[person(&orbit, "Mine")]);
    // Another account's folder, as a profile has Claude Code keep its own.
    let theirs = home.claude(&orbit, TWO, &[person(&orbit, "Theirs")]);
    let moved = work.join("projects").join(theirs.parent().unwrap().file_name().unwrap());
    std::fs::create_dir_all(&moved).unwrap();
    std::fs::rename(&theirs, moved.join(format!("{TWO}.jsonl"))).unwrap();
    let other = |profile: &str, agent: &str, folder: &Path| Elsewhere { profile: profile.into(), agent: agent.into(), folder: folder.to_owned() };
    // A folder is read once: not again for a second profile that keeps its
    // agent there, nor where it is the usual one, nor for an agent that is
    // none.
    let others = [other("claude@work", "claude", &work), other("claude@fast", "claude", &work), other("claude@same", "claude", &usual), other("gpt@x", "gpt", &work)];
    let places = with_others(vec![(agent("claude"), Some(usual.clone()), String::new())], &others);
    assert_eq!(places.iter().map(|(_, folder, profile)| (folder.clone().unwrap(), profile.as_str())).collect::<Vec<_>>(), [(usual.clone(), ""), (work.clone(), "claude@work")]);
    let listed = || {
        let mut all = list_in(&places, &[], &mut Memo::default());
        all.sort_by(|a, b| a.id.cmp(&b.id));
        all
    };
    assert_eq!(listed().iter().map(|c| (c.id.as_str(), c.title.as_str(), c.profile.as_str())).collect::<Vec<_>>(), [(ONE, "Mine", ""), (TWO, "Theirs", "claude@work")]);
    // What runs is said by each account's own folder, of its own alone.
    let own = std::process::id();
    home.write(&format!("work/sessions/{own}.json"), &format!(r#"{{"pid":{own},"sessionId":"{TWO}","cwd":"/w","kind":"interactive","name":"x"}}"#));
    assert_eq!(listed().iter().map(|c| c.running).collect::<Vec<_>>(), [false, true]);
    // Both run, each in its own account: neither folder unsays the other.
    home.write(&format!("claude/sessions/{own}.json"), &format!(r#"{{"pid":{own},"sessionId":"{ONE}","cwd":"/w","kind":"interactive","name":"x"}}"#));
    assert_eq!(listed().iter().map(|c| c.running).collect::<Vec<_>>(), [true, true]);
    // One account naming the other's conversation says nothing of it.
    home.write(&format!("claude/sessions/{own}.json"), &format!(r#"{{"pid":{own},"sessionId":"{TWO}","cwd":"/w","kind":"interactive","name":"x"}}"#));
    std::fs::remove_file(work.join(format!("sessions/{own}.json"))).unwrap();
    assert_eq!(listed().iter().map(|c| c.running).collect::<Vec<_>>(), [false, false]);
    // Looked up anew, it is found where it is kept, with the profile it
    // goes on through, and told so in a key a reader of before leaves.
    let found = |id: &str| places.iter().find_map(|(agent, folder, profile)| find_in(agent, folder.as_deref()?, profile, id).unwrap());
    assert_eq!(found(ONE).map(|c| c.profile), Some(String::new()));
    assert_eq!(found(THREE), None);
    let theirs = found(TWO).unwrap();
    assert_eq!(theirs.profile, "claude@work");
    assert!(theirs.json(true, Some(7)).ends_with(r#","chat":true,"terminal":7,"profile":"claude@work"}"#), "{}", theirs.json(true, Some(7)));
}

/// Going back in a Terminal has its agent go on in a copy: each time the list
/// had one more row of the same name.
#[test]
fn one_that_was_gone_back_in_is_listed_once_where_it_goes_on() {
    let id = |name: &str| format!("{name}-{}", std::process::id());
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    let one = |agent: &'static str, name: &str, used: u64| Conversation { agent, id: id(name), title: "Fix it".into(), folder: "/w/o".into(), used, branch: String::new(), running: false, profile: String::new(), file: PathBuf::new(), journal: None };
    let listed = |mut all: Vec<Conversation>| {
        once(&mut all);
        all.into_iter().map(|c| c.id).collect::<Vec<_>>()
    };
    crate::chat::left::note("claude", &id("first"), &id("second"));
    crate::chat::left::note("claude", &id("second"), &id("third"));
    let all = || vec![one("claude", "third", now + 90_000), one("claude", "second", now), one("codex", "first", now), one("claude", "first", now - 90_000)];
    assert_eq!(listed(all()), [id("third"), id("first")]);
    // Nothing was said in the copy yet, so that there is none.
    assert_eq!(listed(all().split_off(1)), [id("second"), id("first")]);
    // One a program has open, and one that something was said in since.
    let (mut open, mut said) = (all(), all());
    open[1].running = true;
    said[3].used = now + 300_000;
    assert_eq!(listed(open), [id("third"), id("second"), id("first")]);
    assert_eq!(listed(said), [id("third"), id("first"), id("first")]);
    [id("first"), id("second")].iter().for_each(|one| crate::chat::left::back("claude", one));
}

#[test]
fn a_conversation_is_told_with_where_it_is_open() {
    let c = Conversation { agent: "claude", id: ONE.into(), title: "Fix \"it\" 🚀".into(), folder: "/w/o".into(), used: 1_797_000_000_000, branch: String::new(), running: true, profile: String::new(), file: PathBuf::new(), journal: None };
    assert_eq!(c.json(true, Some(4)), format!(r#"{{"agent":"claude","id":"{ONE}","title":"Fix \"it\" 🚀","folder":"/w/o","used":1797000000000,"chat":true,"running":true,"terminal":4}}"#));
    assert_eq!(Conversation { running: false, ..c.clone() }.json(false, None), format!(r#"{{"agent":"claude","id":"{ONE}","title":"Fix \"it\" 🚀","folder":"/w/o","used":1797000000000}}"#));
    // It went on under another account: said for as long as nothing was said here since.
    let kept = crate::chat::carry::kept::Carried { to: "Work".into(), of: "account".into(), profile: "claude@work".into(), session: TWO.into(), at: 1_797_000_000_000.0, said: String::new() };
    let own = format!("0b1c2d3e-{:04x}-4a5b-8c6d-7e8f90a1b2c3", std::process::id() & 0xffff);
    crate::chat::carry::kept::note("claude", &crate::chat::carry::kept::Carried { session: own.clone(), ..kept.clone() }, &kept).unwrap();
    let went = Conversation { id: own, running: false, ..c.clone() };
    assert!(went.json(false, None).ends_with(r#","wentOn":{"to":"Work","of":"account"}}"#), "{}", went.json(false, None));
    assert!(!Conversation { used: went.used + 120_000, ..went }.json(false, None).contains("wentOn"));
    assert_eq!(command("claude", ONE), Some(vec!["claude".into(), "--resume".into(), ONE.into()]));
    assert_eq!(command("claude", "--dangerously-skip-permissions"), None);
    // Pi's and OpenCode's are resumed since 0.29, each as its program does.
    assert_eq!(command("pi", ONE), Some(vec!["pi".into(), "--session".into(), ONE.into()]));
    assert_eq!(command("pi", "--yolo"), None);
    assert_eq!(command("opencode", "ses_4f2a9c1e7b3dFfKq2LmN8pQrS1"), Some(vec!["opencode".into(), "--session".into(), "ses_4f2a9c1e7b3dFfKq2LmN8pQrS1".into()]));
    assert_eq!(command("gemini", ONE), None);
}

/// What a look at the only conversation `agent` keeps in `home` tells.
fn looked(name: &str, home: &Path) -> look::Look {
    look::look(&read(name, home)[0]).unwrap()
}

/// Who said each of the last messages, and what.
fn last(look: &look::Look) -> Vec<(bool, &str)> {
    look.last.iter().map(|said| (said.you, said.text.as_str())).collect()
}

/// Claude Code's answer, with what it does beside it.
fn answered(cwd: &str, words: &str, steps: &[(&str, &str, &str)]) -> String {
    let steps: String = steps.iter().map(|(id, tool, input)| format!(r#",{{"type":"tool_use","id":"{id}","name":"{tool}","input":{input}}}"#)).collect();
    record("assistant", cwd, &format!(r#","message":{{"role":"assistant","content":[{{"type":"text","text":{}}}{steps}]}},"timestamp":"2026-12-20T03:40:00.000Z""#, quoted(words)))
}

/// What a tool gave back.
fn gave(cwd: &str, id: &str, more: &str) -> String {
    record("user", cwd, &format!(r#","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"{id}","content":"x"{more}}}]}}"#))
}

#[test]
fn a_look_at_one_of_claude_codes_tells_its_first_and_last_messages_and_the_files_it_changed() {
    let home = Home::new("look-claude");
    let orbit = home.folder("Orbit");
    let file = |name: &str| format!(r#"{{"file_path":{}}}"#, quoted(&format!("{orbit}/{name}")));
    home.claude(&orbit, ONE, &[
        record("user", &orbit, r#","message":{"role":"user","content":"Mend the parser\nIt drops the last row"},"timestamp":"2026-12-20T03:37:45.120Z""#),
        answered(&orbit, "I look for it.", &[("t1", "Read", &file("src/read_only.rs")), ("t2", "Edit", &file("src/parse.rs"))]),
        gave(&orbit, "t2", ""),
        person(&orbit, "go on"),
        // One was refused, one is made in another folder, one by a sub-agent.
        answered(&orbit, "Now its tests.", &[("t3", "Write", &file("tests/rows.rs")), ("t4", "Write", r#"{"file_path":"/etc/hosts"}"#), ("t5", "NotebookEdit", r#"{"notebook_path":"/w/plot.ipynb"}"#), ("t6", "MultiEdit", &file("src/parse.rs"))]),
        gave(&orbit, "t4", r#","is_error":true"#),
        answered(&orbit, "A sub-agent's words", &[("t7", "Write", &file("by_another.rs"))]).replace(r#""isSidechain":false"#, r#""isSidechain":true"#),
        person(&orbit, "go on"),
        person(&orbit, "<command-name>/compact</command-name>"),
        answered(&orbit, "All rows are read.\n\n::moonship-visual{file=\"rows-7c1e.html\" title=\"Rows\"}", &[]),
    ]);
    let look = looked("claude", &home.0.join("claude"));
    assert_eq!(look.first, "Mend the parser\nIt drops the last row");
    // The same words said twice are two messages.
    assert_eq!(last(&look), [(true, "go on"), (false, "Now its tests."), (true, "go on"), (false, "All rows are read.\n\n[Page: Rows]")]);
    assert_eq!(look.said, Some((3, 3)));
    assert_eq!(look.began, 1_797_737_865_000);
    // The one changed last is first, each once, from its own folder.
    assert_eq!((look.files.iter().map(String::as_str).collect::<Vec<_>>(), look.changed), (vec!["src/parse.rs", "/w/plot.ipynb", "tests/rows.rs"], 3));
}

#[test]
fn a_look_at_one_of_codexs_has_each_message_once_and_the_files_of_the_patches_that_went_in() {
    let home = Home::new("look-codex");
    let orbit = home.folder("Orbit");
    let event = |kind: &str, words: &str| format!(r#"{{"timestamp":"2026-12-20T03:37:45Z","type":"event_msg","payload":{{"type":"{kind}","message":{}}}}}"#, quoted(words));
    let sent = |role: &str, part: &str, words: &str| format!(r#"{{"type":"response_item","payload":{{"type":"message","role":"{role}","content":[{{"type":"{part}","text":{}}}]}}}}"#, quoted(words));
    let patch = |call: &str, files: &[&str]| {
        let body = files.iter().map(|file| format!("*** Update File: {file}\n@@\n-a\n+b\n")).collect::<String>();
        format!(r#"{{"type":"response_item","payload":{{"type":"custom_tool_call","call_id":"{call}","name":"apply_patch","input":{}}}}}"#, quoted(&format!("*** Begin Patch\n{body}*** End Patch")))
    };
    let came = |call: &str, words: &str| format!(r#"{{"type":"response_item","payload":{{"type":"custom_tool_call_output","call_id":"{call}","output":{}}}}}"#, quoted(words));
    let lines = [
        format!(r#"{{"timestamp":"2026-12-20T03:37:44Z","type":"session_meta","payload":{{"id":"{ONE}","cwd":{}}}}}"#, quoted(&orbit)),
        sent("user", "input_text", "<environment_context>x</environment_context>"),
        sent("user", "input_text", "Mend the parser"),
        event("user_message", "Mend the parser"),
        patch("c1", &["src/parse.rs", "src/rows.rs"]),
        came("c1", "Exit code: 0\nSuccess. Updated the following files:\nM src/parse.rs"),
        patch("c2", &["src/refused.rs"]),
        came("c2", "patch rejected by user"),
        event("agent_message", "Done."),
        sent("assistant", "output_text", "Done."),
        event("user_message", "yes"),
        event("agent_message", "Done."),
    ];
    let file = home.write("rollout.jsonl", &(lines.join("\n") + "\n"));
    let one = Conversation { agent: "codex", id: ONE.into(), title: "T".into(), folder: orbit.clone(), branch: String::new(), used: 5, running: false, profile: String::new(), file, journal: None };
    let look = look::look(&one).unwrap();
    assert_eq!((look.first.as_str(), look.said), ("Mend the parser", Some((2, 2))));
    assert_eq!(last(&look), [(true, "Mend the parser"), (false, "Done."), (true, "yes"), (false, "Done.")]);
    assert_eq!((look.files, look.began), (vec!["src/rows.rs".to_owned(), "src/parse.rs".to_owned()], 1_797_737_864_000));
}

#[test]
fn a_look_at_one_of_pis_and_at_a_chat_that_no_agent_lists() {
    let home = Home::new("look-others");
    let orbit = home.folder("Orbit");
    let message = |role: &str, more: &str| format!(r#"{{"type":"message","id":"a","timestamp":"2026-12-20T03:37:45Z","message":{{"role":"{role}",{more}}}}}"#);
    let lines = [
        message("user", r#""content":[{"type":"text","text":"Which one?"}]"#),
        message("assistant", r#""content":[{"type":"text","text":"This one."},{"type":"toolCall","id":"p1","name":"edit","arguments":{"path":"src/one.rs"}},{"type":"toolCall","id":"p2","name":"write","arguments":{"path":"src/two.rs"}},{"type":"toolCall","id":"p3","name":"read","arguments":{"path":"src/three.rs"}}]"#),
        message("toolResult", r#""toolCallId":"p1","isError":true,"content":[]"#),
        message("toolResult", r#""toolCallId":"p2","isError":false,"content":[]"#),
    ];
    let file = home.write("pi.jsonl", &(lines.join("\n") + "\n"));
    let one = Conversation { agent: "pi", id: ONE.into(), title: "T".into(), folder: orbit.clone(), branch: String::new(), used: 5, running: false, profile: String::new(), file, journal: None };
    let look = look::look(&one).unwrap();
    assert_eq!((last(&look), look.said), (vec![(true, "Which one?"), (false, "This one.")], Some((1, 1))));
    assert_eq!((look.files.as_slice(), look.changed), (["src/two.rs".to_owned()].as_slice(), 1));
    // Of a chat known from its journal alone: its edits that went in.
    let chat = format!("{:032x}", 1);
    let path = journal(&home, &chat, J::obj().with("agent", "gemini").with("folder", orbit.as_str()), &[
        r#"{"id":"u1","kind":"user","at":1,"text":"Hello there","state":"sent"}"#,
        r#"{"id":"s1","kind":"step","at":2,"verb":"edit","title":"Editing","what":"src/a.rs","state":"doing"}"#,
        r#"{"id":"s1","kind":"step","at":2,"verb":"edit","title":"Edited","what":"src/a.rs, src/b.rs","state":"done"}"#,
        r#"{"id":"s2","kind":"step","at":3,"verb":"edit","title":"Edit","what":"src/c.rs","state":"refused"}"#,
        r#"{"id":"s3","kind":"step","at":4,"verb":"run","title":"Ran","what":"make","state":"done"}"#,
        r#"{"id":"t1","kind":"text","at":5,"text":"All is there."}"#,
    ], 9_000);
    let known = Conversation { agent: "gemini", id: chat, title: "T".into(), folder: orbit, branch: String::new(), used: 9_000, running: false, profile: String::new(), file: PathBuf::new(), journal: Some(path.clone()) };
    let look = look::look(&known).unwrap();
    assert_eq!((last(&look), look.said, look.began), (vec![(true, "Hello there"), (false, "All is there.")], Some((1, 1)), 5));
    assert_eq!(look.files, ["src/b.rs", "src/a.rs"]);
    // It is that file's alone, and no program resumes it in a terminal.
    assert_eq!((look::record(&known), look::resume(&known, &[])), (Some(path.as_path()), None));
}

#[test]
fn a_look_at_a_very_large_one_reads_its_two_ends_and_counts_nothing() {
    let home = Home::new("look-large");
    let orbit = home.folder("Orbit");
    let path = home.claude(&orbit, ONE, &[person(&orbit, "Profile the renderer")]);
    let mut file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    file.set_len(300 << 20).unwrap();
    file.seek(SeekFrom::Start(100 << 20)).unwrap();
    writeln!(file, "\n{}", person(&orbit, "In the middle of it")).unwrap();
    let mut file = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
    writeln!(file, "\n{}", answered(&orbit, "The glyphs take most of it.", &[("t1", "Edit", &format!(r#"{{"file_path":"{orbit}/glyphs.rs"}}"#))])).unwrap();
    let look = looked("claude", &home.0.join("claude"));
    assert_eq!((look.first.as_str(), last(&look), look.said), ("Profile the renderer", vec![(true, "Profile the renderer"), (false, "The glyphs take most of it.")], None));
    assert_eq!(look.files, ["glyphs.rs"]);
}

#[test]
fn a_look_says_the_command_that_resumes_it_in_any_terminal_and_the_file_that_is_its_own() {
    let home = Home::new("look-resume");
    let place = "/w/Ayşe's orbit";
    let one = |agent: &'static str, id: &str, profile: &str| Conversation { agent, id: id.into(), title: "T".into(), folder: place.into(), branch: String::new(), used: 5, running: false, profile: profile.into(), file: home.0.join("file"), journal: None };
    let other = |profile: &str, agent: &str, folder: &str| Elsewhere { profile: profile.into(), agent: agent.into(), folder: folder.into() };
    let others = [other("claude@work", "claude", "/w/of work"), other("codex@work", "codex", "/w/codex"), other("pi@work", "pi", "/w/pi")];
    let line = |c: &Conversation| look::resume(c, &others);
    let there = r"cd '/w/Ayşe'\''s orbit' && ";
    assert_eq!(line(&one("claude", ONE, "")), Some(format!("{there}claude --resume {ONE}")));
    assert_eq!(line(&one("claude", ONE, "claude@work")), Some(format!("{there}CLAUDE_CONFIG_DIR='/w/of work' claude --resume {ONE}")));
    assert_eq!(line(&one("codex", ONE, "codex@work")), Some(format!("{there}CODEX_HOME=/w/codex codex resume {ONE}")));
    assert_eq!(line(&one("pi", ONE, "pi@work")), Some(format!("{there}PI_CODING_AGENT_DIR=/w/pi pi --session {ONE}")));
    // Of a profile that is there no more nothing is said that would resume
    // another.
    assert_eq!(line(&one("claude", ONE, "claude@gone")), None);
    // The file is told where it is that conversation's alone.
    let mine = |c: &Conversation| look::record(c).map(Path::to_owned);
    assert_eq!((mine(&one("claude", ONE, "")), mine(&one("antigravity", ONE, "")), mine(&one("opencode", "ses_4f2a9c1e7b3dFfKq2LmN8pQrS1", ""))), (Some(home.0.join("file")), None, None));
    let look = look::Look { first: "Say \"hi\"".into(), last: vec![said::Said { you: false, text: "Hi".into(), of: String::new() }], said: Some((1, 1)), began: 7, files: vec!["a.rs".into()], changed: 41 };
    assert_eq!(
        look.json(&one("claude", ONE, ""), &others),
        format!(r#"{{"version":1,"agent":"claude","id":"{ONE}","title":"T","first":"Say \"hi\"","last":[{{"you":false,"text":"Hi"}}],"files":["a.rs"],"changed":41,"said":[1,1],"began":7,"record":{},"resume":{}}}"#, quoted(home.0.join("file").to_str().unwrap()), quoted(&format!("{there}claude --resume {ONE}")))
    );
    // Of nothing said, nothing is told but where it is.
    let nothing = format!(r#"{{"version":1,"agent":"antigravity","id":"{ONE}","title":"T","first":"","last":[],"files":[],"changed":0}}"#);
    assert_eq!(look::Look::default().json(&one("antigravity", ONE, "antigravity@x"), &others), nothing);
}

/// The chat went on with Antigravity, which writes down only what its person
/// said: the answers are in the journal alone.
#[test]
fn a_chat_that_went_on_with_another_agent_is_listed_as_that_ones_with_its_answers() {
    let home = Home::new("went-on");
    let folder = home.folder("project");
    let head = J::obj().with("agent", "claude").with("folder", folder.as_str());
    let change = J::obj().with("agent", "antigravity").with("as", "antigravity").with("through", "antigravity").with("session", J::Null);
    let start = r#"{"id":"i1","kind":"user","at":1,"text":"Start","state":"sent"}"#;
    let path = journal(&home, &"2".repeat(32), head.clone(), &[
        start,
        &change.text(),
        &J::obj().with("session", ONE).text(),
        r#"{"id":"i3","kind":"user","at":3,"text":"Continue","state":"sent"}"#,
        r#"{"id":"i4","kind":"text","at":4,"text":"Here is the result"}"#,
    ], 9000);
    home.write("agy/history.jsonl", &format!(r#"{{"display":"Continue","timestamp":3000,"workspace":{},"conversationId":"{ONE}"}}"#, quoted(&folder)));
    let homes = [(agent("antigravity"), Some(home.0.join("agy")), String::new())];
    let chats = [home.0.join("chats")];
    let found = list_in(&homes, &chats, &mut Memo::default());
    assert_eq!(found.iter().map(|c| (c.agent, c.id.as_str(), c.profile.as_str(), c.journal.as_ref())).collect::<Vec<_>>(), [("antigravity", ONE, "", Some(&path))]);
    assert!(said::all(&found[0]).unwrap().iter().any(|said| said.text == "Here is the result"));
    // Before anything was said to that one it has no name for it: what was
    // said before is not one of Claude Code's that is here.
    let path = journal(&home, &format!("{}3", "2".repeat(31)), head, &[&J::obj().with("session", TWO).text(), start, &change.text()], 9500);
    let found = list_in(&homes, &chats, &mut Memo::default());
    assert_eq!((found.len(), found[0].agent, found[0].only_here(), found[0].journal.as_ref()), (2, "antigravity", true, Some(&path)));
}

/// What was changed at the end of a long chat counts, and its last words are
/// there as its first ones are.
#[test]
fn what_was_said_in_a_chat_is_told_as_it_is_by_now_however_long_it_is() {
    let home = Home::new("long-chat");
    let head = J::obj().with("agent", "gemini").with("folder", home.folder("project"));
    let path = journal(&home, &"3".repeat(32), head, &[r#"{"id":"i1","kind":"user","at":1,"text":"old wording","state":"waiting"}"#], 1000);
    let mut j = Journal::open(&path).unwrap().0;
    for n in 2..=12 {
        let item = J::obj().with("id", format!("i{n}")).with("kind", "text").with("at", f64::from(n)).with("text", "x".repeat(512 << 10));
        j.append(&item.text(), false).unwrap();
    }
    j.append(r#"{"id":"i13","kind":"user","at":13,"text":"The last one","state":"sent"}"#, false).unwrap();
    j.append(r#"{"id":"i1","kind":"user","at":1,"text":"corrected wording","state":"sent"}"#, true).unwrap();
    drop(j);
    let found = list_in(&[], &[home.0.join("chats")], &mut Memo::default());
    let said = said::all(&found[0]).unwrap();
    assert_eq!(said.iter().filter(|said| said.you).map(|said| said.text.as_str()).collect::<Vec<_>>(), ["corrected wording", "The last one"]);
}

/// Its agent's file is gone, which Claude Code deletes after a month, or it is
/// of another account that is not read any more: what was said is here still.
#[test]
fn a_chat_whose_agent_has_nothing_of_it_any_more_is_found_by_its_journal() {
    let home = Home::new("only-here");
    let folder = home.folder("project");
    let hello = r#"{"id":"i1","kind":"user","at":1,"text":"Review the retry change","state":"sent"}"#;
    let chat = |n: u8, agent: &str, session: &str, used: u64| {
        let head = J::obj().with("agent", agent).with("folder", folder.as_str());
        journal(&home, &format!("{n:032x}"), head, &[&J::obj().with("session", session).text(), hello, r#"{"id":"i2","kind":"text","at":2,"text":"The backoff doubles."}"#], used)
    };
    let file = home.claude(&folder, ONE, &[person(&folder, "Review the retry change")]);
    let mut journals = vec![chat(1, "claude", ONE, 9_000)];
    journals.push(chat(2, "codex", TWO, 8_000));
    journals.push(chat(3, "pi", THREE, 7_000));
    // The same one, opened as a chat before.
    chat(4, "pi", THREE, 6_000);
    let places = [(agent("claude"), Some(home.0.join("claude")), String::new()), (agent("codex"), Some(home.0.join("codex")), String::new()), (agent("pi"), Some(home.0.join("pi")), String::new())];
    let chats = [home.0.join("chats")];
    let mut memo = Memo::default();
    let listed = |memo: &mut Memo| list_in(&places, &chats, memo).into_iter().map(|c| (c.agent, c.only_here(), c.title, c.journal)).collect::<Vec<_>>();
    let by_journal = |at: usize| (["claude", "codex", "pi"][at], true, "Review the retry change".to_owned(), Some(journals[at].clone()));
    let all = listed(&mut memo);
    // Claude Code lists its own, and nothing more of that journal is read.
    assert_eq!(all, [("claude", false, "Review the retry change".to_owned(), None), by_journal(1), by_journal(2)]);
    assert!(memo.chats.kept.contains_key(&journals[0]) && !memo.firsts.kept.contains_key(&journals[0]));
    let found = |agent: &str, id: &str| find_among(agent, id, &places, &chats, |_| true).unwrap();
    assert_eq!(found("claude", ONE).map(|c| (c.file, c.journal)), Some((file.clone(), None)));
    std::fs::remove_file(&file).unwrap();
    assert_eq!(listed(&mut memo), [by_journal(0), by_journal(1), by_journal(2)]);
    for (at, (agent, session)) in [("claude", ONE), ("codex", TWO), ("pi", THREE)].into_iter().enumerate() {
        let chat = format!("{:032x}", at + 1);
        for id in [session, &chat] {
            assert_eq!(found(agent, id).map(|c| (c.id, c.journal)), Some((chat.clone(), Some(journals[at].clone()))), "{agent} {id}");
        }
    }
    // Of another account it is none, whatever that calls it.
    assert_eq!(find_among("claude", ONE, &places, &chats, |profile| profile == "claude@work").unwrap(), None);
    assert_eq!(found("codex", ONE), None);
}

/// Not being able to read it is not that it is not there: it is said, and asked
/// again the next time.
#[test]
fn what_cannot_be_read_is_said_and_is_there_once_it_can() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::new("unread");
    let folder = home.folder("project");
    let shut = |path: &Path, shut: bool| std::fs::set_permissions(path, std::fs::Permissions::from_mode(if shut { 0o000 } else if path.is_dir() { 0o700 } else { 0o600 })).unwrap();
    let id = "5".repeat(32);
    let of_chat = journal(&home, &id, J::obj().with("agent", "gemini").with("folder", folder.as_str()), &[r#"{"id":"i1","kind":"user","at":1,"text":"Start","state":"sent"}"#], 9000);
    let file = home.claude(&folder, ONE, &[person(&folder, "Mend the parser")]);
    let history = home.write("agy/history.jsonl", &format!(r#"{{"display":"Load test","timestamp":3000,"workspace":{},"conversationId":"{TWO}"}}"#, quoted(&folder)));
    let places = [(agent("claude"), Some(home.0.join("claude")), String::new()), (agent("antigravity"), Some(home.0.join("agy")), String::new())];
    let chats = [home.0.join("chats")];
    let find = |agent: &str, id: &str| find_among(agent, id, &places, &chats, |_| true);
    for (path, whose, asked) in [
        (&of_chat, "", ("gemini", id.as_str())),
        (&chats[0], "", ("gemini", id.as_str())),
        (&file, "claude", ("claude", ONE)),
        (&file.parent().unwrap().to_owned(), "claude", ("claude", ONE)),
        (&home.0.join("claude/projects"), "claude", ("claude", ONE)),
        (&history, "antigravity", ("antigravity", TWO)),
    ] {
        let mut memo = Memo::default();
        shut(path, true);
        let (listed, unread) = (list_in(&places, &chats, &mut memo).len(), memo.unread.keys().copied().collect::<Vec<_>>());
        let why = find(asked.0, asked.1);
        shut(path, false);
        assert_eq!((listed, unread, why), (2, vec![whose], Err("That conversation could not be read (Permission denied).".into())), "{}", path.display());
        // The same list asks for it again.
        assert_eq!((list_in(&places, &chats, &mut memo).len(), memo.unread.len()), (3, 0), "{}", path.display());
        assert!(find(asked.0, asked.1).unwrap().is_some());
    }
    // What is gone is gone.
    std::fs::remove_file(&file).unwrap();
    let mut memo = Memo::default();
    assert_eq!((find("claude", ONE), list_in(&places, &chats, &mut memo).len(), memo.unread.len()), (Ok(None), 2, 0));
}

/// As `projects conversations` tells it: a reader of before leaves it, and does
/// not take that agent's for read.
#[test]
fn of_whom_something_could_not_be_read_is_told_beside_whose_were() {
    let told = |unread: &[&'static str]| {
        let unread: Unread = unread.iter().map(|name| (*name, "Permission denied".to_owned())).collect();
        let agents = looked_through(&[], &unread);
        (unread_told(&unread, &agents), agents.as_arr().iter().filter_map(|agent| agent.str("name").map(str::to_owned)).collect::<Vec<_>>())
    };
    let (nothing, all) = told(&[]);
    assert!(nothing.is_empty() && all.iter().any(|name| name == "claude"));
    let (unread, others) = told(&["claude", ""]);
    assert_eq!(unread, r#","unread":[{"chats":true},{"name":"claude","title":"Claude Code"}]"#);
    assert_eq!(others, all.iter().filter(|name| *name != "claude").cloned().collect::<Vec<_>>());
}

#[test]
#[ignore = "creates 1,000 synthetic chat journals"]
fn large_conversation_list_time() {
    let home = Home::new("large-list");
    let folder = home.folder("project");
    let line = J::obj().with("id", "t").with("kind", "text").with("at", 2.).with("text", "x".repeat(128 << 10)).text();
    let start = r#"{"id":"i1","kind":"user","at":1,"text":"Start","state":"sent"}"#;
    for n in 1..=500 {
        journal(&home, &format!("{n:032x}"), J::obj().with("agent", "gemini").with("folder", folder.as_str()), &[start, &line], n);
    }
    // Those that Claude Code lists itself have 4,000 steps each: 2 GB in all.
    let step = J::obj().with("id", "s").with("kind", "step").with("at", 3.).with("verb", "run").with("out", "x".repeat(1 << 10)).text();
    let steps = format!("{start}\n{}", format!("{step}\n").repeat(4_000));
    for n in 501..=1000 {
        let session = format!("{n:08x}-8b4e-4f5a-9c7d-0e1f2a3b4c5d");
        home.claude(&folder, &session, &[person(&folder, "Start")]);
        let head = J::obj().with("agent", "claude").with("folder", folder.as_str()).with("session", session.as_str());
        home.write(&format!("chats/{n:032x}.jsonl"), &format!("{}\n{steps}", head.text()));
    }
    let (claude, folders) = ([(agent("claude"), Some(home.0.join("claude")), String::new())], [home.0.join("chats")]);
    for (places, what) in [(&[][..], "500 known by their journals, and 500 more"), (&claude[..], "500 known by their journals, and 500 that Claude Code lists")] {
        let mut memo = Memo::default();
        for pass in 1..=2 {
            let now = Instant::now();
            let found = list_in(places, &folders, &mut memo);
            eprintln!("list {pass} of {what}: {:?}, {} told", now.elapsed(), found.len());
            assert_eq!((found.len(), memo.chats.kept.len()), (MOST, 1000));
        }
    }
    let mut memo = Memo::default();
    for pass in 1..=2 {
        let now = Instant::now();
        assert!(journals::of_session("claude", "none", &folders, |_| true, &mut memo).unwrap().is_none());
        eprintln!("look {pass} for one that no journal goes on with: {:?}", now.elapsed());
    }
}

/// Its first message is longer than the beginning of a file that is read, and
/// what else names it went out of the end that is.
#[test]
fn a_conversation_of_claude_code_is_found_however_long_its_first_message_is() {
    let home = Home::new("long-claude");
    let folder = home.folder("project");
    let long = |words: &str| format!("{words}\n{}", "x".repeat(300 << 10));
    let add = |path: &Path, lines: &[String]| {
        let mut file = std::fs::OpenOptions::new().append(true).open(path).unwrap();
        lines.iter().for_each(|line| writeln!(file, "{line}").unwrap());
    };
    let find = |id: &str| find_in(agent("claude"), &home.0.join("claude"), "", id).unwrap().map(|c| (c.title, c.folder));
    let path = home.claude(&folder, ONE, &[person(&folder, &long("Read this log")), titled_line("last-prompt", "lastPrompt", "Investigate this log")]);
    assert_eq!(find(ONE), Some(("Investigate this log".to_owned(), folder.clone())));
    add(&path, &[answered(&folder, &"y".repeat(70 << 10), &[])]);
    assert_eq!(find(ONE), Some(("Read this log".to_owned(), folder.clone())), "the reply hid the whole conversation");
    // By its name, once it has one.
    add(&path, &[titled_line("custom-title", "customTitle", "The log")]);
    assert_eq!(find(ONE).map(|(title, _)| title).as_deref(), Some("The log"));
    // What a program ran for itself is none still, and nor is one in which
    // nobody said anything.
    let program = person(&folder, &long("Sum this up")).replace(r#""entrypoint":"cli""#, r#""entrypoint":"sdk-cli""#);
    home.claude(&folder, TWO, &[program, answered(&folder, &"y".repeat(70 << 10), &[])]);
    home.claude(&folder, THREE, &[answered(&folder, &"y".repeat(400 << 10), &[])]);
    assert_eq!((find(TWO), find(THREE)), (None, None));
}

#[test]
fn a_conversation_of_pi_is_found_however_long_its_first_message_is() {
    let home = Home::new("long-pi");
    let folder = home.folder("project");
    let line = |role: &str| format!(r#"{{"type":"message","message":{{"role":"{role}","content":[{{"type":"text","text":"{role} {}"}}]}}}}"#, "x".repeat(300 << 10));
    let header = format!(r#"{{"type":"session","id":"{ONE}","cwd":{}}}"#, quoted(&folder));
    let path = home.write(&format!("pi/sessions/project/date_{ONE}.jsonl"), &format!("{header}\n"));
    let find = || find_in(agent("pi"), &home.0.join("pi"), "", ONE).unwrap().map(|c| c.title);
    let add = |line: String| writeln!(std::fs::OpenOptions::new().append(true).open(&path).unwrap(), "{line}").unwrap();
    // Nothing was said in it yet.
    assert_eq!(find(), None);
    add(line("user"));
    assert!(find().is_some_and(|title| title.starts_with("user xxx")));
    add(r#"{"type":"session_info","name":"Log"}"#.into());
    assert_eq!(find().as_deref(), Some("Log"));
    add(line("assistant"));
    assert!(find().is_some_and(|title| title.starts_with("user xxx")), "the reply hid the whole conversation");
}

/// The newest lines are of one conversation alone, which was named over and
/// over: the others are listed, and found.
#[test]
fn a_conversation_of_codex_is_found_however_long_its_index_is() {
    let home = Home::new("long-codex");
    let folder = home.folder("project");
    let ids = ["01a285bf-0c60-7511-a102-89437ce62cbb", "01a2860e-16c0-7511-a102-89437ce62cbc"];
    for id in ids {
        let head = format!(r#"{{"type":"session_meta","payload":{{"id":"{id}","cwd":{}}}}}"#, quoted(&folder));
        home.write(&format!("codex/sessions/2026/12/17/rollout-2026-12-17T23-43-40-{id}.jsonl"), &format!("{head}\n"));
    }
    let path = home.write("codex/session_index.jsonl", &format!("{{\"id\":\"{}\",\"thread_name\":\"Original\"}}\n", ids[0]));
    let mut file = std::io::BufWriter::new(std::fs::OpenOptions::new().append(true).open(path).unwrap());
    for n in 1..=20_000 {
        writeln!(file, r#"{{"id":"{}","thread_name":"Revision {n}","updated_at":"2026-12-17T17:43:45.411739Z"}}"#, ids[1]).unwrap();
    }
    file.flush().unwrap();
    assert!(file.get_ref().metadata().unwrap().len() > 2 << 20);
    let find = |id: &str| find_in(agent("codex"), &home.0.join("codex"), "", id).unwrap().map(|c| c.title);
    assert_eq!(ids.map(find), [Some("Original".to_owned()), Some("Revision 20000".to_owned())]);
    let mut titles: Vec<String> = read("codex", &home.0.join("codex")).into_iter().map(|c| c.title).collect();
    titles.sort();
    assert_eq!(titles, ["Original", "Revision 20000"]);
}

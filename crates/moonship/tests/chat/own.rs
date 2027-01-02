//! A chat of its own with Codex: begun at the server in the background that
//! every Codex of the person shares, started for it where none runs, and the
//! same conversation as `codex resume` shows in a Terminal (ADR 0023).
//! `shared.pl` stands in for Codex, its program and its server.
use super::claude::send;
use super::joined::{answer, card, turn};
use super::setup::process;
use super::*;

pub(super) fn stand_in(ms: &Moonship) {
    write_program(&ms.dir.join("bin/codex"), include_str!("shared.pl").as_bytes());
}

pub(super) fn log(ms: &Moonship) -> String {
    std::fs::read_to_string(ms.dir.join("home/codex.log")).unwrap_or_default()
}

/// Waits until the stand-in logged a line with `wanted` in it.
pub(super) fn logs(ms: &Moonship, wanted: &str) {
    let deadline = patience();
    while !log(ms).lines().any(|line| line.contains(wanted)) {
        assert!(Instant::now() < deadline, "no {wanted}:\n{}", log(ms));
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn folder(ms: &Moonship) -> std::path::PathBuf {
    ms.dir.join("folder").canonicalize().unwrap()
}

/// The program of a chat with Codex in `folder`, begun with `args`.
pub(super) fn program(ms: &Moonship, args: &[&str]) -> Vec<String> {
    let exe = ms.dir.join("moonship");
    [exe.to_str().unwrap(), "chat", "--agent", "codex"].iter().chain(args).map(|word| word.to_string()).collect()
}

/// A chat with Codex in `folder`, begun with `args`, and a client of it.
fn chat_in(ms: &Moonship, folder: &std::path::Path, args: &[&str]) -> (String, Client, Vec<String>) {
    let words: Vec<String> = program(ms, args).iter().map(|word| format!("'{word}'")).collect();
    let id = ms.open(&["sh", "-c", &format!("cd '{}' && exec {}", folder.display(), words.join(" "))]);
    let (mut client, lines) = Client::hello(ms, &id, r#"{"hello":1,"app":"test","last":100}"#);
    // A busy computer may be through with its first words before the client is
    // there: what came of them is read again, as if it came now.
    if args.contains(&"--first") {
        client.again.extend(lines.iter().cloned());
    }
    (id, client, lines)
}

pub(super) fn chat(ms: &Moonship, args: &[&str]) -> (String, Client, Vec<String>) {
    chat_in(ms, &folder(ms), args)
}

/// A chat that is begun with `words`, once it said what `wanted` takes: it may
/// have before it was greeted, and nothing says it again then. Its id, and all
/// that it said.
fn begun(ms: &Moonship, words: &str, wanted: impl Fn(&str) -> bool) -> (String, Client, Vec<String>) {
    let (id, mut client, mut said) = chat(ms, &["--first", words]);
    said.extend(client.told(&said, wanted));
    (id, client, said)
}

/// Whether a line says that a turn is done.
fn is_done(line: &str) -> bool {
    line.contains(r#""kind":"turn""#) && line.contains(r#""end":"done""#)
}

/// The conversation of Codex's that a chat's messages went to.
fn thread(ms: &Moonship) -> String {
    logs(ms, "turn/start ");
    log(ms).lines().rev().find_map(|line| line.strip_prefix("turn/start ")?.split(' ').next().map(str::to_owned)).unwrap()
}

/// Sends `text` now, which waits: its id, and the state that says why,
/// told with the answer or after it.
fn send_held(client: &mut Client, text: &str, why: &str) -> (String, String) {
    let lines = client.ask_lines(&format!(r#"{{"do":"send","text":{text:?},"when":"now"}}"#));
    let id = lines.last().and_then(|answer| field(answer, "id")).unwrap_or_else(|| panic!("not sent: {lines:?}"));
    (id.clone(), state(client, &lines, why))
}

/// What a chat's journal says, every line of it.
fn journal(ms: &Moonship, chat: &str) -> String {
    std::fs::read_to_string(ms.dir.join(format!("home/.local/state/moonship/chats/{chat}.jsonl"))).unwrap()
}

/// What a client that comes now is told of the chat in Terminal `id`.
fn shown(ms: &Moonship, id: &str) -> String {
    Client::hello(ms, id, r#"{"hello":1,"app":"test","last":200}"#).1.join("\n")
}

/// Lines until the state says `wanted`, from those read already on.
fn state(client: &mut Client, lines: &[String], wanted: &str) -> String {
    match lines.iter().rev().find(|l| l.contains(r#""state":{"#) && l.contains(wanted)) {
        Some(line) => line.clone(),
        None => client.until(|l| l.contains(r#""state":{"#) && l.contains(wanted)).pop().unwrap(),
    }
}

/// The server the stand-in started in the background: its number.
pub(super) fn server(ms: &Moonship) -> String {
    std::fs::read_to_string(ms.dir.join("home/.codex/stand-in-server.pid")).unwrap().trim().to_owned()
}

#[test]
fn codex_is_offered_as_a_chat_where_it_is_installed() {
    let ms = agents();
    let list = ms.ok(&["projects", "list"]);
    // Pi and OpenCode are chats too since 0.29, and their stand-ins are installed.
    assert!(list.contains(r#""chatAgents":["claude","codex","pi","opencode"]"#), "{list}");
    std::fs::remove_file(ms.dir.join("bin/codex")).unwrap();
    let list = ms.ok(&["projects", "list"]);
    assert!(list.contains(r#""chatAgents":["claude","pi","opencode"]"#), "{list}");
}

#[test]
fn a_chat_with_codex_begins_its_conversation_at_the_server_it_starts_with_the_first_words_or_the_next() {
    let ms = agents();
    stand_in(&ms);
    let (_, mut client, first) = chat(&ms, &["--first", "hello codex"]);
    let said = first.join("\n") + &turn(&mut client, "done");
    assert!(said.contains(r#""text":"hello codex""#) && said.contains("You said: hello codex"), "{said}");
    assert!(!said.contains(r#""by":"Terminal""#), "the chat's own: {said}");
    let quiet = state(&mut client, &[], r#""compact""#);
    assert!(but_options(&quiet).contains(r#""can":["images","queue","steer","terminal","typed","unsend","rewind","fork","side","mcp","shell","review","clear","compact","anew","move","change","together","draft","media","anytime","recall","task","secrets","instead","fork-check","status","kin","brief","export","save-plan","memory","room","agents","rules","name","agent"]"#) && !(said + &quiet).contains(r#""follows""#), "{quiet}");
    // Started in the background, in the chat's folder, with nothing chosen
    // for it: Codex's own settings say how it may work.
    let folder = folder(&ms);
    assert_eq!(log(&ms).matches("argv app-server daemon start").count(), 1, "{}", log(&ms));
    logs(&ms, &format!("thread/start  cwd={}", folder.display()));
    assert!(!log(&ms).contains("approvalPolicy=") && !log(&ms).contains("sandbox=") && !log(&ms).contains("model="), "{}", log(&ms));
    let first_thread = thread(&ms);
    let kept = field(&first[0], "chat").unwrap();
    assert!(journal(&ms, &kept).contains(&format!(r#"{{"session":"{first_thread}"}}"#)), "{}", journal(&ms, &kept));
    // Another, begun empty, joins the server that runs; its conversation
    // begins with the first message.
    let (_, mut client, first) = chat(&ms, &[]);
    let options = state(&mut client, &first, r#""shown":"GPT-6.3-Astra""#);
    assert!(options.contains(r#""value":"gpt-6.3-astra","shown":"GPT-6.3-Astra""#) && options.contains(r#""id":"effort","name":"Effort","value":"high""#), "{options}");
    assert!(options.contains(r#""id":"mode","name":"Mode","value":"default""#), "{options}");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(log(&ms).matches("thread/start").count(), 1, "nothing begins before a message: {}", log(&ms));
    assert_eq!(log(&ms).matches("argv app-server daemon start").count(), 2, "{}", log(&ms));
    send(&mut client, "and then");
    assert!(turn(&mut client, "done").contains("You said: and then"));
    assert_eq!(log(&ms).matches("thread/start").count(), 2, "{}", log(&ms));
    assert_ne!(thread(&ms), first_thread);
}

#[test]
fn what_was_chosen_before_the_first_message_is_codexs_from_the_start_of_the_conversation() {
    let ms = agents();
    stand_in(&ms);
    let (_, mut client, first) = chat(&ms, &["--model", "gpt-6-mini", "--effort", "low"]);
    let options = state(&mut client, &first, r#""shown":"GPT-6-Mini""#);
    assert!(options.contains(r#""id":"effort","name":"Effort","value":"low""#), "{options}");
    // Chosen while nothing has begun: kept for the start.
    let chose = client.ask_lines(r#"{"do":"option","id":"mode","value":"plan"}"#);
    assert!(chose.last().unwrap().contains(r#""ok":true"#), "{chose:?}");
    state(&mut client, &chose, r#""value":"plan","shown":"Plan First""#);
    send(&mut client, "plan the frames");
    turn(&mut client, "done");
    logs(&ms, "thread/start  model=gpt-6-mini cwd=");
    let settings = log(&ms).lines().find(|line| line.starts_with("thread/settings/update ")).map(str::to_owned).unwrap_or_default();
    assert!(settings.contains(r#"collaborationMode={"mode":"plan","settings":{"developer_instructions":null,"model":"gpt-6-mini","reasoning_effort":"low"}}"#) && settings.contains("effort=low"), "{}", log(&ms));
    // Then it is the conversation's, as Codex's server tells it.
    assert!(client.ask(r#"{"do":"option","id":"model","value":"gpt-6.3-astra"}"#).contains(r#""ok":true"#));
    logs(&ms, "model=gpt-6.3-astra");
}

/// A model holds from the moment it is chosen: planning first, chosen right
/// after it, names that one, also where Codex is late to tell that it has it.
#[test]
fn a_model_chosen_right_before_planning_first_stays_the_one_chosen() {
    let ms = agents();
    stand_in(&ms);
    let (_, mut client, _) = chat(&ms, &[]);
    send(&mut client, "draw the frames");
    turn(&mut client, "done");
    std::fs::write(ms.dir.join("home/codex-settings-late"), "").unwrap();
    let mut told = Vec::new();
    for (option, value) in [("model", "gpt-6-mini"), ("mode", "plan")] {
        told.extend(client.ask_lines(&format!(r#"{{"do":"option","id":"{option}","value":"{value}"}}"#)));
        assert!(told.last().unwrap().contains(r#""ok":true"#), "{told:?}");
    }
    assert!(told.iter().any(|line| line.contains(r#""shown":"GPT-6-Mini""#)), "{told:?}");
    logs(&ms, r#"collaborationMode={"mode":"plan","settings":{"developer_instructions":null,"model":"gpt-6-mini","reasoning_effort":"low"}}"#);
}

#[test]
fn a_copy_of_a_chat_with_codex_begins_with_the_model_and_effort_chosen_there() {
    let ms = agents();
    stand_in(&ms);
    let (_, mut client, first) = chat(&ms, &["--model", "gpt-6.3-astra", "--effort", "high"]);
    let from = field(&first.join("\n"), "chat").unwrap();
    state(&mut client, &first, r#""shown":"GPT-6.3-Astra""#);
    send(&mut client, "draw the frames");
    let of = super::claude::turn_of(&turn(&mut client, "done"));
    for (option, value) in [("model", "gpt-6-mini"), ("effort", "low")] {
        assert!(client.ask(&format!(r#"{{"do":"option","id":"{option}","value":"{value}"}}"#)).contains(r#""ok":true"#));
    }
    let (_, mut copy, _) = chat(&ms, &["--from", &from, "--at", &of, "--as", "side"]);
    send(&mut copy, "and these");
    logs(&ms, "thread/fork ");
    logs(&ms, r#""text":"and these""#);
    let log = log(&ms);
    let forked = log.split_once("thread/fork ").unwrap().1;
    assert!(forked.lines().next().unwrap().contains("model=gpt-6-mini"), "{log}");
    assert!(forked.lines().any(|line| line.starts_with("thread/settings/update ") && line.contains("effort=low")), "{log}");
}

#[test]
fn a_conversation_begun_anew_after_a_going_back_is_no_copy_of_the_one_before() {
    let ms = agents();
    stand_in(&ms);
    let (_, mut client, _) = chat(&ms, &[]);
    let mut second = String::new();
    for words in ["draw the frames", "and these"] {
        second = send(&mut client, words);
        turn(&mut client, "done");
    }
    assert!(client.ask(&format!(r#"{{"do":"rewind","id":"{second}"}}"#)).contains(r#""ok":true"#));
    assert!(client.ask(r#"{"do":"clear"}"#).contains(r#""ok":true"#));
    send(&mut client, "something else");
    logs(&ms, r#""text":"something else""#);
    assert!(!log(&ms).contains("thread/fork ") && log(&ms).matches("thread/start ").count() == 2, "{}", log(&ms));
}

#[test]
fn what_codex_may_do_unasked_is_chosen_in_the_words_of_every_agent_and_goes_with_the_next_turn() {
    let ms = agents();
    stand_in(&ms);
    let (_, mut client, first) = chat(&ms, &[]);
    let options = state(&mut client, &first, r#""id":"mode""#);
    for (id, name) in [("ask", "Ask Before Edits"), ("edits", "Accept Edits"), ("auto", "Auto"), ("full", "Full Access")] {
        assert!(options.contains(&format!(r#""id":"{id}","name":"{name}","#)) && options.contains(&format!(r#""access":"{id}""#)), "{options}");
    }
    assert!(options.contains(r#""id":"plan","name":"Plan First""#) && options.contains(r#""plan":true"#), "{options}");
    let chose = client.ask_lines(r#"{"do":"option","id":"mode","value":"full"}"#);
    state(&mut client, &chose, r#""value":"full","shown":"Full Access""#);
    send(&mut client, "go on");
    turn(&mut client, "done");
    logs(&ms, "approvalPolicy=never approvalsReviewer=user");
    let started = log(&ms).lines().find(|line| line.starts_with("turn/start ")).map(str::to_owned).unwrap_or_default();
    assert!(started.contains("approvalsReviewer=user") && started.contains(r#"sandboxPolicy={"type":"dangerFullAccess"}"#), "{}", log(&ms));
    // Planning holds by what the person chose, from the moment they chose
    // it, whatever Codex told back by then: here it tells it late, after
    // the message went. Its turns run where nothing can be written,
    // whatever the model does: Codex's own Plan mode is words to the model
    // alone.
    std::fs::write(ms.dir.join("home/codex-settings-late"), "").unwrap();
    let planned = client.ask_lines(r#"{"do":"option","id":"mode","value":"plan"}"#);
    assert!(planned.last().unwrap().contains(r#""ok":true"#), "{planned:?}");
    let full = r#"sandboxPolicy={"type":"dangerFullAccess"}"#;
    let (read_only, never) = (r#"sandboxPolicy={"type":"readOnly"}"#, "approvalPolicy=never approvalsReviewer=user");
    let lines = |of: &str| log(&ms).lines().filter(|line| line.starts_with(of)).map(str::to_owned).collect::<Vec<_>>();
    let last_turn = || lines("turn/start ").last().cloned().unwrap_or_default();
    send(&mut client, "sketch the frames");
    turn(&mut client, "done");
    // The mode goes with it too, as Codex has not told it yet.
    assert!(last_turn().contains(never) && last_turn().contains(read_only) && last_turn().contains(r#"collaborationMode={"mode":"plan""#), "{}", log(&ms));
    // Another at once: no access given back in between.
    send(&mut client, "sketch the rest");
    turn(&mut client, "done");
    assert!(last_turn().contains("sketch the rest") && last_turn().contains(read_only), "{}", log(&ms));
    // Once planning is over the thread takes back what was chosen.
    let deadline = patience();
    while !lines("thread/settings/update ").iter().any(|line| line.contains(full)) {
        assert!(Instant::now() < deadline, "nothing given back:\n{}", log(&ms));
        std::thread::sleep(Duration::from_millis(20));
    }
    // Switched off, a message at once: the access chosen, not read-only.
    let off = client.ask_lines(r#"{"do":"option","id":"mode","value":"full"}"#);
    assert!(off.last().unwrap().contains(r#""ok":true"#), "{off:?}");
    send(&mut client, "go on drawing");
    turn(&mut client, "done");
    assert!(last_turn().contains("go on drawing") && last_turn().contains(full) && !last_turn().contains(read_only) && last_turn().contains(r#"collaborationMode={"mode":"default""#), "{}", log(&ms));
}

/// The name of an access alone would take it away, and Codex would have no
/// network, or ask about a folder it was given.
#[test]
fn what_a_persons_settings_add_to_codexs_sandbox_stays_with_the_access_they_choose() {
    let ms = agents();
    stand_in(&ms);
    std::fs::write(ms.dir.join("home/codex-folders"), r#"{"networkAccess":true,"writableRoots":["/srv/shared"]}"#).unwrap();
    let (_, mut client, first) = chat(&ms, &[]);
    state(&mut client, &first, r#""id":"mode""#);
    let kept = r#" sandboxPolicy={"networkAccess":true,"type":"workspaceWrite","writableRoots":["/srv/shared"]}"#;
    for (mode, asks) in [("edits", kept), ("auto", kept), ("ask", r#" sandboxPolicy={"type":"readOnly"}"#), ("edits", kept)] {
        client.ask(&format!(r#"{{"do":"option","id":"mode","value":"{mode}"}}"#));
        send(&mut client, "go on");
        turn(&mut client, "done");
        let log = log(&ms);
        assert!(log.lines().rfind(|line| line.starts_with("turn/start ")).unwrap().contains(asks), "{mode}: {log}");
    }
}

#[test]
fn codex_asks_about_a_repository_nobody_trusted_and_reads_its_own_record_as_strictly_as_it_does() {
    let ms = agents();
    stand_in(&ms);
    let git = |at: &std::path::Path, args: &[&str]| {
        let done = Command::new("git").args(["-c", "user.name=a", "-c", "user.email=a@example.com"]).args(args).current_dir(at).output().unwrap();
        assert!(done.status.success(), "{args:?}: {}", String::from_utf8_lossy(&done.stderr));
    };
    let repo = ms.dir.join("orbit");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    git(&repo, &["init", "-q"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "Start"]);
    let repo = repo.canonicalize().unwrap();
    // Asked first; a no starts nothing.
    let (_, mut client, first) = chat_in(&ms, &repo.join("src"), &["--first", "first words"]);
    let asked = state(&mut client, &first, r#""asks":["trust-"#);
    assert!(asked.contains(r#""queue":["#), "the words wait: {asked}");
    assert!(!asked.contains(r#""id":"model""#), "a model nobody knows yet: {asked}");
    assert!(client.ask(r#"{"do":"look","at":"mcp"}"#).contains("Codex has not started here: its folder is not trusted yet."));
    let shown = first.join("\n");
    assert!(shown.contains(&format!(r#""what":"{}""#, repo.display())) && shown.contains("Codex can read, change and run files here"), "{shown}");
    let ask = asked.split(r#""asks":[""#).nth(1).unwrap().split('"').next().unwrap().to_owned();
    let refused = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"deny"}}"#)).join("\n");
    assert!(refused.contains("Codex was not started. Its folder is not trusted.") && refused.contains(r#""state":"failed""#) && refused.contains(r#""why":"It was not sent.""#), "{refused}");
    std::thread::sleep(Duration::from_millis(300));
    assert!(!log(&ms).contains("thread/start"), "{}", log(&ms));
    // A yes lets them go once.
    let (_, mut client, first) = chat_in(&ms, &repo, &["--first", "now trusted"]);
    let asked = state(&mut client, &first, r#""asks":["trust-"#);
    let ask = asked.split(r#""asks":[""#).nth(1).unwrap().split('"').next().unwrap().to_owned();
    client.ask(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"trust"}}"#));
    assert!(turn(&mut client, "done").contains("You said: now trusted"));
    assert_eq!(log(&ms).matches("thread/start").count(), 1, "{}", log(&ms));
    // Codex's own yes for the repository is for all of it and its
    // worktrees; one for a folder inside it, for that folder alone.
    std::fs::remove_file(ms.dir.join("home/.local/state/moonship/trusted")).unwrap();
    let tree = ms.dir.join("trees/idle");
    git(&repo, &["worktree", "add", "-q", "-b", "idle", tree.to_str().unwrap()]);
    std::fs::create_dir_all(tree.join("deep")).unwrap();
    let config = ms.dir.join("home/.codex/config.toml");
    let records = |text: String| std::fs::write(&config, text).unwrap();
    records(format!("model = \"gpt-6.3-astra\"\n\n[projects.\"{}\"]\ntrust_level = \"trusted\"\n", repo.join("src").display()));
    let asks = |folder: &std::path::Path| {
        let (_, mut client, first) = chat_in(&ms, folder, &["--first", "hi"]);
        let found = |l: &str| l.contains(r#""asks":["trust-"#) || l.contains(r#""end":"done""#);
        let last = first.iter().find(|l| found(l)).cloned().unwrap_or_else(|| client.until(found).pop().unwrap());
        last.contains(r#""asks":["trust-"#)
    };
    assert!(!asks(&repo.join("src")));
    assert!(asks(&repo));
    records(format!("[projects.\"{}\"]\ntrust_level = \"trusted\"\n", repo.display()));
    assert!(!asks(&repo.join("src")) && !asks(&tree.join("deep")) && !asks(&repo));
    records(format!("[projects.\"{}\"]\ntrust_level = \"untrusted\"\n", repo.display()));
    assert!(asks(&repo));
    // Outside a repository Codex asks nothing, nor does the chat.
    assert!(!asks(&folder(&ms)));
    assert_eq!(std::fs::read_to_string(&config).unwrap(), format!("[projects.\"{}\"]\ntrust_level = \"untrusted\"\n", repo.display()), "never written here");
}

#[test]
fn a_chat_killed_in_the_middle_of_a_turn_opens_again_with_nothing_twice_and_nothing_lost() {
    let ms = agents();
    stand_in(&ms);
    let (_, mut client, first) = chat(&ms, &["--first", "approve cargo bench"]);
    let chat = field(&first[0], "chat").unwrap();
    let (_, before) = card(&mut client);
    assert!(before.contains(r#""code":"cargo bench""#), "{before}");
    let pid = process(&program(&ms, &["--first", "approve cargo bench"]).join(" ")).expect("the chat's program");
    Command::new("kill").args(["-9", &pid]).status().unwrap();
    drop(client);
    let exe = ms.dir.join("moonship");
    let again = ms.open(&[exe.to_str().unwrap(), "chat", "--open", &chat]);
    let (mut client, first) = Client::hello(&ms, &again, r#"{"hello":1,"app":"test","last":100}"#);
    // What Codex still asks is asked again, and the turn goes on.
    let open = |l: &str| l.contains(r#""kind":"ask""#) && l.contains(r#""state":"open""#) && l.contains("cargo bench");
    let mut lines = first;
    if !lines.iter().any(|l| open(l)) {
        lines.extend(client.until(open));
    }
    let (ask, _) = card_in(&lines);
    assert!(answer(&mut client, &ask, r#""choice":"allow""#).contains(r#""ok":true"#));
    let ran = turn(&mut client, "done");
    assert!(ran.contains(r#""out":"ran cargo bench\n""#) && ran.contains("Finished."), "{ran}");
    logs(&ms, r#"answer chat {"decision":"accept"}"#);
    // Nothing twice: the message is the chat's own, and once; one turn.
    let all = shown(&ms, &again);
    assert_eq!(all.matches(r#""text":"approve cargo bench""#).count(), 1, "{all}");
    assert!(!all.contains(r#""by":"Terminal""#) && all.contains(r#""state":"sent""#), "{all}");
    assert_eq!(all.matches(r#""kind":"turn""#).count(), 1, "{all}");
    assert_eq!(all.matches("Finished.").count(), 1, "{all}");
    // And it goes on in the same conversation. The turn of before may be
    // told once more meanwhile, with what ran in it.
    let thread = thread(&ms);
    send(&mut client, "after that");
    client.until(|l| l.contains("You said: after that"));
    assert_eq!(log(&ms).matches("thread/start").count(), 1, "{}", log(&ms));
    assert!(log(&ms).contains(&format!("thread/resume {thread}")), "{}", log(&ms));
}

/// The open card among `lines`: its id and line.
fn card_in(lines: &[String]) -> (String, String) {
    let line = lines.iter().rev().find(|l| l.contains(r#""kind":"ask""#) && l.contains(r#""state":"open""#)).unwrap().clone();
    (card_id(&line), line)
}

#[test]
fn a_server_that_went_is_started_again_and_the_conversation_goes_on_where_it_was() {
    let ms = agents();
    stand_in(&ms);
    let (_, mut client, _) = begun(&ms, "slow words", |l| l.contains("word3"));
    let first = server(&ms);
    Command::new("kill").args(["-9", &first]).status().unwrap();
    // The turn it ran is over, and nobody stopped it: it says so. The
    // server is there again.
    let mut ended = turn(&mut client, "failed");
    // As long as it ran, though Codex does not say.
    assert!(!ended.contains(r#""end":"failed","ms":0"#), "{ended}");
    if !ended.contains("Codex’s server stopped") {
        ended = client.until(|l| l.contains("Codex’s server stopped")).join("\n");
    }
    assert!(ended.contains("Codex’s server stopped in the middle of this turn."), "{ended}");
    let deadline = patience();
    while server(&ms) == first {
        assert!(Instant::now() < deadline, "started again: {}", log(&ms));
        std::thread::sleep(Duration::from_millis(20));
    }
    send(&mut client, "after that");
    assert!(turn(&mut client, "done").contains("You said: after that"));
    assert_eq!(log(&ms).matches("thread/start").count(), 1, "{}", log(&ms));
}

/// Gone with the server, as after a restart of the computer: opened again,
/// the turn it ran was cut, which Codex's record shows by no end.
#[test]
fn a_chat_and_its_server_gone_together_say_what_cut_the_turn() {
    let ms = agents();
    stand_in(&ms);
    let (_, mut client, first) = chat(&ms, &["--first", "slow words"]);
    let kept = field(&first[0], "chat").unwrap();
    client.until(|l| l.contains("word3"));
    let pid = process(&program(&ms, &["--first", "slow words"]).join(" ")).expect("the chat's program");
    Command::new("kill").args(["-9", &pid, &server(&ms)]).status().unwrap();
    drop(client);
    let exe = ms.dir.join("moonship");
    let again = ms.open(&[exe.to_str().unwrap(), "chat", "--open", &kept]);
    let (mut client, lines) = Client::hello(&ms, &again, r#"{"hello":1,"app":"test","last":100}"#);
    let mut all = lines.join("\n");
    if !all.contains("Codex’s server stopped") {
        all += &client.until(|l| l.contains("Codex’s server stopped")).join("\n");
    }
    assert!(all.contains(r#""end":"failed""#) && all.contains("Codex’s server stopped in the middle of this turn."), "{all}");
    // One a person stopped stays stopped. Codex keeps none of an answer it
    // was stopped in: the chat keeps what it drew, and says so under it.
    send(&mut client, "slow again");
    client.until(|l| l.contains("word3"));
    assert!(client.ask(r#"{"do":"stop"}"#).contains(r#""ok":true"#));
    let stopped = turn(&mut client, "stopped");
    assert!(stopped.contains(r#""tone":"plain","of":"cut","text":"Codex kept none of this answer, and will not know these words.""#), "{stopped}");
}

#[test]
fn the_terminal_takes_the_conversation_over_while_codex_works_and_gives_it_back() {
    let ms = agents();
    stand_in(&ms);
    // Before a message: Codex's own program as it was chosen.
    let (id, mut client, first) = chat(&ms, &["--model", "gpt-6-mini"]);
    let options = state(&mut client, &first, r#""shown":"GPT-6-Mini""#);
    assert!(but_options(&options).contains(r#""can":["images","queue","steer","terminal","typed","unsend","rewind","mcp","shell","review","move","change","together","draft","media","anytime","recall","task","secrets","instead","status","kin","brief","export","save-plan","memory","room","agents","rules","agent"]"#), "{options}");
    assert!(client.ask(r#"{"do":"form","form":"terminal"}"#).contains(r#""ok":true"#));
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Codex in a terminal")));
    logs(&ms, "argv -m gpt-6-mini");
    assert!(client.ask(r#"{"do":"form","form":"chat"}"#).contains(r#""ok":true"#));
    state(&mut client, &[], r#""form":"chat""#);
    // While it works: nobody is asked to stop it, and it goes on.
    send(&mut client, "slow words");
    client.until(|l| l.contains("word3"));
    let thread = thread(&ms);
    let went = client.ask(r#"{"do":"form","form":"terminal"}"#);
    assert!(went.contains(r#""ok":true"#), "{went}");
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains(&format!("resumed {thread}"))));
    logs(&ms, &format!("argv resume {thread}"));
    logs(&ms, &format!("cwd {}", folder(&ms).display()));
    client.until(|l| l.contains("word40"));
    // What is said meanwhile waits, and says why: the Terminal may hold
    // another conversation by the time the chat is back.
    let (waiting, held) = send_held(&mut client, "meanwhile", "They go once the chat is back from the Terminal and the turn under way is over.");
    assert!(held.contains(&format!(r#""queue":["{waiting}"]"#)), "{held}");
    std::thread::sleep(Duration::from_millis(300));
    assert!(!log(&ms).contains("meanwhile"), "{}", log(&ms));
    assert!(client.ask(r#"{"do":"form","form":"chat"}"#).contains(r#""ok":true"#));
    // Back, it waits as any message does while Codex works: one stopped
    // by a person goes on with Resume.
    assert!(client.ask(r#"{"do":"stop"}"#).contains(r#""ok":true"#));
    turn(&mut client, "stopped");
    assert!(client.ask(r#"{"do":"go"}"#).contains(r#""ok":true"#));
    assert!(turn(&mut client, "done").contains("You said: meanwhile"));
    // Back while it works, in the same conversation: it goes on.
    send(&mut client, "slow again");
    client.until(|l| l.contains("word3"));
    assert!(client.ask(r#"{"do":"form","form":"terminal"}"#).contains(r#""ok":true"#));
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains(&format!("resumed {thread}"))));
    assert!(client.ask(r#"{"do":"form","form":"chat"}"#).contains(r#""ok":true"#));
    client.until(|l| l.contains("word40"));
    assert!(client.ask(r#"{"do":"stop"}"#).contains(r#""ok":true"#));
    turn(&mut client, "stopped");
    assert_eq!(log(&ms).matches("thread/start").count(), 1, "{}", log(&ms));
}

/// Codex works on while its Terminal is shown, but a message whose files are
/// being kept has not reached it, and may be the one that begins its
/// conversation: the Terminal waits for that.
#[test]
fn its_terminal_waits_for_a_message_whose_files_are_being_kept() {
    let ms = agents();
    stand_in(&ms);
    let folder = repository(&ms.dir.join("folder"));
    std::fs::create_dir_all(ms.dir.join("home/.codex")).unwrap();
    std::fs::write(ms.dir.join("home/.codex/config.toml"), format!("[projects.{folder:?}]\ntrust_level = \"trusted\"\n")).unwrap();
    let (id, mut client, first) = chat(&ms, &[]);
    state(&mut client, &first, r#""shown":"GPT-6.3-Astra""#);
    let held = Held::of(&folder);
    client.sends("on its way", "sending");
    let form = r#"{"do":"form","form":"terminal"}"#;
    let refused = client.ask(form);
    assert!(refused.contains(r#""error":"A moment: the files are being kept for the message before it.""#), "{refused}");
    let _on = held.goes_on();
    assert!(turn(&mut client, "done").contains("You said: on its way"));
    assert!(client.ask(form).contains(r#""ok":true"#));
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains(&format!("resumed {}", thread(&ms)))));
}

/// Its Terminal is left again before Codex told anything there. It held the
/// chat's own conversation, and the chat says no more of it, unless somebody
/// typed there, who may have begun another.
#[test]
fn a_terminal_left_at_once_held_the_chats_conversation_unless_somebody_typed_there() {
    let ms = agents();
    stand_in(&ms);
    let (id, mut client, _) = chat(&ms, &[]);
    send(&mut client, "hello");
    turn(&mut client, "done");
    let thread = thread(&ms);
    std::fs::write(ms.dir.join("home/codex-waits"), "").unwrap();
    for (before, typed) in [(0, false), (1, true)] {
        assert!(client.ask(r#"{"do":"form","form":"terminal"}"#).contains(r#""ok":true"#));
        assert!(comes(|| log(&ms).matches(&format!("argv resume {thread}")).count() > before), "{}", log(&ms));
        if typed {
            ms.ok(&["write", &id, "x"]);
        }
        assert!(client.ask(r#"{"do":"form","form":"chat"}"#).contains(r#""ok":true"#));
        let back = client.until(|line| line.contains(r#""form":"chat""#)).join("\n");
        send(&mut client, "go on");
        let back = back + &turn(&mut client, "done");
        assert!(back.contains("You said: go on") && !back.contains("A new conversation began"), "{back}");
        assert_eq!(back.contains("does not say which conversation its Terminal holds"), typed, "{back}");
    }
}

/// Said in its Terminal before the chat's first message, it begins the
/// chat's conversation as well: the chat goes on in it.
#[test]
fn a_conversation_its_terminal_begins_before_the_first_message_is_the_chats() {
    let ms = agents();
    stand_in(&ms);
    let (id, mut client, first) = chat(&ms, &[]);
    // Once the server is there, which its program joins.
    state(&mut client, &first, r#""shown":"GPT-6.3-Astra""#);
    assert!(client.ask(r#"{"do":"form","form":"terminal"}"#).contains(r#""ok":true"#));
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Codex in a terminal")));
    ms.ok(&["write", &id, "typed there\r"]);
    let said = client.until(|l| l.contains("You said: typed there")).join("\n");
    assert!(said.contains(r#""text":"typed there""#) && said.contains(r#""by":"Terminal""#), "{said}");
    assert!(client.ask(r#"{"do":"form","form":"chat"}"#).contains(r#""ok":true"#));
    send(&mut client, "from the chat");
    assert!(turn(&mut client, "done").contains("You said: from the chat"));
    assert!(!log(&ms).contains("thread/start "), "{}", log(&ms));
    assert_eq!(shown(&ms, &id).matches(r#""text":"typed there""#).count(), 1);
}

/// A new conversation begun by hand in Codex's own program, as /new begins
/// one, is the chat's once it comes back: shown from its start after a note,
/// and the next message goes on in it.
#[test]
fn a_conversation_begun_anew_in_its_terminal_is_the_chats_once_it_comes_back() {
    let ms = agents();
    stand_in(&ms);
    let (id, mut client, first) = chat(&ms, &[]);
    state(&mut client, &first, r#""shown":"GPT-6.3-Astra""#);
    send(&mut client, "first in the chat");
    assert!(turn(&mut client, "done").contains("You said: first in the chat"));
    let before = thread(&ms);
    assert!(client.ask(r#"{"do":"form","form":"terminal"}"#).contains(r#""ok":true"#));
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains(&format!("resumed {before}"))));
    ms.ok(&["write", &id, "/new\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("a new conversation")));
    ms.ok(&["write", &id, "typed in the new one\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("typed: typed in the new one")));
    assert!(client.ask(r#"{"do":"form","form":"chat"}"#).contains(r#""ok":true"#));
    let back = client.until(|l| l.contains("You said: typed in the new one")).join("\n");
    assert!(back.contains("A new conversation began in the Terminal."), "{back}");
    send(&mut client, "from the chat");
    assert!(turn(&mut client, "done").contains("You said: from the chat"));
    let after = thread(&ms);
    assert_ne!(after, before);
    // The chat holds it under its id.
    let chats = std::fs::read_dir(ms.dir.join("home/.local/state/moonship/chats")).unwrap();
    let held = chats.flatten().any(|file| std::fs::read_to_string(file.path()).unwrap_or_default().contains(&format!(r#"{{"session":"{after}"}}"#)));
    assert!(held, "no chat holds {after}");
}

/// Back from its Terminal, which began another conversation while the
/// chat's turn still ran there: the chat goes on in that one once the turn
/// is over, and what is sent meanwhile waits for it, then goes there.
#[test]
fn a_conversation_begun_in_its_terminal_while_codex_works_is_the_chats_once_the_turn_is_over() {
    let ms = agents();
    stand_in(&ms);
    let (id, mut client, first) = chat(&ms, &[]);
    state(&mut client, &first, r#""shown":"GPT-6.3-Astra""#);
    send(&mut client, "slow words");
    client.until(|l| l.contains("word3"));
    let before = thread(&ms);
    assert!(client.ask(r#"{"do":"form","form":"terminal"}"#).contains(r#""ok":true"#));
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains(&format!("resumed {before}"))));
    ms.ok(&["write", &id, "/new\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("a new conversation")));
    ms.ok(&["write", &id, "typed in the new one\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("typed: typed in the new one")));
    assert!(client.ask(r#"{"do":"form","form":"chat"}"#).contains(r#""ok":true"#));
    let (waiting, held) = send_held(&mut client, "after the return", "They go once the turn under way is over and the chat goes on in the conversation the Terminal began.");
    assert!(held.contains(&format!(r#""queue":["{waiting}"]"#)), "{held}");
    // The turn before ends by itself, with nothing else to come.
    std::fs::write(ms.dir.join("home/.codex/stand-in-end"), "").unwrap();
    let back = client.until(|l| l.contains("You said: after the return")).join("\n");
    assert!(back.contains("A new conversation began in the Terminal.") && back.contains("You said: typed in the new one"), "{back}");
    assert_ne!(thread(&ms), before);
}

/// Taken back in its Terminal, a message is gone from the chat with all that
/// came of it, also after the chat was closed and opened again, and the
/// chat goes on in the same conversation.
#[test]
fn what_its_terminal_takes_back_is_gone_from_a_chat_of_its_own_which_goes_on() {
    let ms = agents();
    stand_in(&ms);
    let (id, mut client, first) = chat(&ms, &["--first", "one"]);
    let kept = field(&first[0], "chat").unwrap();
    turn(&mut client, "done");
    let two = send(&mut client, "two");
    turn(&mut client, "done");
    let thread = thread(&ms);
    assert!(client.ask(r#"{"do":"form","form":"terminal"}"#).contains(r#""ok":true"#));
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains(&format!("resumed {thread}"))));
    ms.ok(&["write", &id, "/rewind\r"]);
    let gone = client.until(|l| l.contains(r#""gone":"#)).pop().unwrap();
    assert!(gone.contains(&format!(r#""{two}""#)) && gone.contains(r#""t-"#), "{gone}");
    assert!(client.ask(r#"{"do":"form","form":"chat"}"#).contains(r#""ok":true"#));
    send(&mut client, "three");
    assert!(turn(&mut client, "done").contains("You said: three"));
    let all = shown(&ms, &id);
    assert!(all.contains(r#""text":"one""#) && !all.contains(r#""text":"two""#) && !all.contains("You said: two"), "{all}");
    // Opened again, it is still gone.
    let pid = process(&program(&ms, &["--first", "one"]).join(" ")).expect("the chat's program");
    Command::new("kill").args(["-9", &pid]).status().unwrap();
    drop(client);
    let exe = ms.dir.join("moonship");
    let again = ms.open(&[exe.to_str().unwrap(), "chat", "--open", &kept]);
    let (_, lines) = Client::hello(&ms, &again, r#"{"hello":1,"app":"test","last":100}"#);
    let all = lines.join("\n");
    assert!(all.contains("You said: three") && !all.contains(r#""text":"two""#), "{all}");
    assert_eq!(log(&ms).matches("thread/start").count(), 1, "{}", log(&ms));
}

/// The server goes on with a turn whoever leaves. A chat that is closed ends
/// what it asked for, as with an agent whose process is its own.
#[test]
fn closing_a_chat_stops_codex_there_and_the_sub_agents_that_still_work_for_it() {
    let ms = agents();
    stand_in(&ms);
    let stops = || log(&ms).lines().filter(|line| line.starts_with("turn/interrupt ")).count();
    // At work, as a chat and with Codex's own program in its Terminal.
    for form in ["chat", "terminal"] {
        let (id, mut client, _) = begun(&ms, "slow words", |l| l.contains("word3"));
        let thread = thread(&ms);
        if form == "terminal" {
            assert!(client.ask(r#"{"do":"form","form":"terminal"}"#).contains(r#""ok":true"#));
            ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains(&format!("resumed {thread}"))));
        }
        ms.ok(&["close", &id]);
        logs(&ms, &format!("turn/interrupt {thread} turnId="));
    }
    assert_eq!(stops(), 2);
    // Its own turn is over, and a sub-agent's is not.
    let (id, _client, _) = begun(&ms, "spawn slow words", is_done);
    ms.ok(&["close", &id]);
    let deadline = patience();
    while stops() < 3 {
        assert!(Instant::now() < deadline, "{}", log(&ms));
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!log(&ms).contains(&format!("turn/interrupt {} ", thread(&ms))), "its own is over: {}", log(&ms));
    // So does what a command left running.
    let (id, _client, _) = begun(&ms, "behind pnpm dev", is_done);
    ms.ok(&["close", &id]);
    logs(&ms, &format!("thread/backgroundTerminals/clean {} open=behind-1", thread(&ms)));
    // One with nothing to stop stops nothing; nor does one that is killed,
    // which goes on where it was once it is opened again.
    let (id, _client, _) = begun(&ms, "hello", is_done);
    ms.ok(&["close", &id]);
    let (_, _client, _) = begun(&ms, "slow end", |l| l.contains("word3"));
    let pid = process(&program(&ms, &["--first", "slow end"]).join(" ")).expect("the chat's program");
    Command::new("kill").args(["-9", &pid]).status().unwrap();
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(stops(), 3, "{}", log(&ms));
}

#[test]
fn what_a_sub_agent_asks_is_answered_in_a_chat_of_its_own() {
    let ms = agents();
    stand_in(&ms);
    let (_, mut client, said) = begun(&ms, "spawn approve cargo bench", |l| l.contains(r#""kind":"ask""#) && l.contains(r#""state":"open""#));
    let (ask, shown) = card_in(&said);
    assert!(shown.contains(r#""why":"For a sub-agent: Turing\nTo measure it""#) && shown.contains(r#"{"id":"allow","name":"Allow","main":true}"#), "{shown}");
    assert!(!shown.contains(r#""action":{"id":"terminal""#), "{shown}");
    assert!(answer(&mut client, &ask, r#""choice":"allow""#).contains(r#""ok":true"#));
    logs(&ms, r#"answer chat {"decision":"accept"}"#);
}

#[test]
fn a_codex_that_cannot_begin_says_why_in_one_sentence_and_the_next_message_tries_again() {
    let ms = agents();
    let home = ms.dir.join("home");
    let fails = |client: &mut Client, words: &str, says: &str| {
        let lines = client.ask_lines(&format!(r#"{{"do":"send","text":"{words}","when":"now"}}"#));
        let failed = lines.join("\n") + &client.until(|l| l.contains(r#""state":"failed""#)).join("\n");
        assert!(failed.contains(says), "{failed}");
    };
    let why = |why: &str| format!(r#""why":"{why}""#);
    std::fs::remove_file(ms.dir.join("bin/codex")).unwrap();
    let (_, mut client, _) = chat(&ms, &[]);
    fails(&mut client, "one", &why("Codex is not installed on this computer."));
    stand_in(&ms);
    std::fs::write(home.join("codex-old"), "").unwrap();
    fails(&mut client, "two", &why("This Codex is too old to start as a chat. Update Codex, or start it as a Terminal."));
    std::fs::remove_file(home.join("codex-old")).unwrap();
    std::fs::write(home.join("codex-down"), "").unwrap();
    fails(&mut client, "three", &why("Codex’s server did not start. Start Codex as a Terminal."));
    std::fs::remove_file(home.join("codex-down")).unwrap();
    std::fs::write(home.join("codex-signed-out"), "").unwrap();
    // Why, a note under it says.
    fails(&mut client, "four", r#""refused":"signin""#);
    state(&mut client, &[], r#""signin":true"#);
    assert!(!log(&ms).contains("thread/start"), "{}", log(&ms));
    std::fs::remove_file(home.join("codex-signed-out")).unwrap();
    send(&mut client, "five");
    let done = turn(&mut client, "done");
    assert!(done.contains("You said: five") && !done.contains("You said: four"), "{done}");
}

/// Codex takes no message while nobody is signed in. Its own server signs in
/// with the code that the chat shows, and what was said goes by itself (0.57).
#[test]
fn a_signed_out_codex_signs_in_with_the_code_its_chat_shows_and_what_was_said_goes_by_itself() {
    use super::claude::{failure, presses, signs};
    let ms = agents();
    let home = ms.dir.join("home");
    stand_in(&ms);
    std::fs::write(home.join("codex-signed-out"), "").unwrap();
    let (id, mut client, _) = chat(&ms, &[]);
    let refused = |client: &mut Client, words: &str| {
        let lines = client.ask_lines(&format!(r#"{{"do":"send","text":"{words}","when":"now"}}"#));
        let rest = client.told(&lines, |l| l.contains(r#""failure":{"kind":"signin"}"#));
        [lines, rest].concat().join("\n")
    };
    let first = refused(&mut client, "one");
    assert!(first.contains(r#""refused":"signin""#) && first.contains(r#""text":"Codex is not signed in on this computer.""#) && !first.contains(r#""why":"Codex"#), "{first}");
    assert!(first.contains(r#""actions":[{"id":"sign-in-here","name":"Sign In"},"#), "{first}");
    let note = failure(&refused(&mut client, "two"));
    // Taken back, Codex hears of it.
    let shown = presses(&mut client, &note, "sign-in-here", signs);
    assert!(shown.contains(r#""of":"link","title":"Sign in to Codex with the code LAB1-23456: "#) && shown.contains(r#""types":"LAB1-23456""#) && shown.contains(r#""url":"https://auth.openai.com/codex/device""#), "{shown}");
    assert!(answer(&mut client, &card_id(&shown), r#""choice":"decline""#).contains(r#""ok":true"#));
    logs(&ms, "account/login/cancel");
    // What it says where that fails stands at the message, to press again.
    presses(&mut client, &note, "sign-in-here", signs);
    std::fs::write(home.join("codex-typed"), "device auth timed out after 15 minutes").unwrap();
    client.until(|l| l.contains(r#""more":"device auth timed out after 15 minutes""#));
    presses(&mut client, &note, "sign-in-here", signs);
    std::fs::write(home.join("codex-typed"), "").unwrap();
    client.until(|l| l.contains("You said: one"));
    // Each once, whether the second went into the turn of the first or after.
    logs(&ms, r#""text":"two""#);
    let given = log(&ms);
    assert_eq!((given.matches(r#""text":"one""#).count(), given.matches(r#""text":"two""#).count()), (1, 1), "{given}");
    let all = self::shown(&ms, &id);
    let of = |what: &str| all.matches(what).count();
    assert_eq!((of(r#""text":"one""#), of(r#""text":"two""#), of(r#""kind":"ask""#), of(r#""failure""#), of(r#""refused""#), of(r#""signs""#), of(r#""signin":true"#)), (1, 1, 0, 0, 0, 0, 0), "{all}");
}

#[test]
fn a_conversation_of_codexs_found_again_goes_on_as_a_chat_of_its_own() {
    let ms = agents();
    stand_in(&ms);
    // Begun in Codex's own program, which serves it.
    let id = ms.open(&["codex"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Codex in a terminal")));
    super::follow::say(&ms, &id, "from there", "• You said: from there", 1);
    let session = records(&ms);
    let (_, mut client, first) = chat(&ms, &["--resume", &session]);
    let mut said = first.join("\n");
    if !said.contains("You said: from there") {
        said += &client.until(|l| l.contains("You said: from there")).join("\n");
    }
    assert_eq!(said.matches(r#""text":"from there""#).count(), 1, "{said}");
    // Where it was said is not known here: in this chat's Terminal it was not.
    assert!(!said.contains(r#""by":"Terminal""#), "{said}");
    send(&mut client, "from the chat");
    assert!(turn(&mut client, "done").contains("You said: from the chat"));
    assert!(log(&ms).contains(&format!("turn/start {session} ")), "{}", log(&ms));
    assert!(!log(&ms).contains("thread/start"), "{}", log(&ms));
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "› from the chat"));
    // One Codex no longer has: said, and the next message begins anew.
    let (_, mut client, first) = chat(&ms, &["--resume", "01a28565-0000-7000-8000-000000000000"]);
    let mut said = first.join("\n");
    if !said.contains("Codex no longer has this conversation.") {
        said += &client.until(|l| l.contains("Codex no longer has this conversation.")).join("\n");
    }
    assert!(said.contains("Codex no longer has this conversation. What was said stays here; the next message begins a new one."), "{said}");
    send(&mut client, "anew");
    assert!(turn(&mut client, "done").contains("You said: anew"));
    assert_eq!(log(&ms).matches("thread/start").count(), 1, "{}", log(&ms));
}

/// The id of the one conversation Codex keeps on the disk.
fn records(ms: &Moonship) -> String {
    let mut at = ms.dir.join("home/.codex/sessions");
    for _ in 0..3 {
        at = std::fs::read_dir(&at).unwrap().flatten().next().unwrap().path();
    }
    let name = std::fs::read_dir(&at).unwrap().flatten().next().unwrap().file_name().into_string().unwrap();
    name.trim_end_matches(".jsonl").rsplit('-').take(5).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("-")
}

/// What `line`, run for real by Codex for the chat of `client`, says.
fn runs(client: &mut Client, line: &str) -> String {
    send(client, &format!("really {line}"));
    let said = turn(client, "done");
    said.rsplit_once("It said: ").unwrap_or_else(|| panic!("{said}")).1.to_owned()
}

#[test]
fn what_codex_runs_knows_the_terminal_that_shows_its_conversation_whoever_started_its_server() {
    let ms = agents();
    stand_in(&ms);
    // The server is started for the first, and has its number for ever.
    let (first, mut one, _) = begun(&ms, "hello", is_done);
    let (second, mut other, _) = chat(&ms, &[]);
    // A Codex has its model's answer to wait for before it runs anything: by
    // then the chat has said which conversation it has.
    runs(&mut other, "true");
    let place = "echo \"it has $MOONSHIP_TERMINAL\"; moonship capabilities --json | tr ',' '\\n' | grep '\"terminal\":[0-9n]'";
    let said = runs(&mut other, place);
    assert!(said.contains(&format!("it has {first}")) && said.contains(&format!(r#"\"terminal\":{second}"#)), "{said}");
    // What it opens is its own Terminal's Helper, and runs for no one else.
    let said = runs(&mut other, "id=$(moonship open -- /bin/sh -c 'echo \"for [$CODEX_THREAD_ID] in $MOONSHIP_TERMINAL\"; sleep 300'); echo \"opened $id.\"; moonship open --tab -- /bin/sleep 300");
    let helper = said.strip_prefix("opened ").unwrap().split('.').next().unwrap().to_owned();
    let layout = ms.ok(&["layout"]);
    assert!(layout.contains(&format!("helper {helper} {second}\n")) && layout.matches("helper ").count() == 1, "{layout}");
    ms.wait_for_screen(&helper, |rows| rows.iter().any(|row| *row == format!("for [] in {helper}")));
    // It sends as its Terminal, and answers for nobody.
    runs(&mut other, &format!("moonship chat send {first} 'from the other'"));
    let heard = one.until(|l| l.contains(r#""text":"from the other""#)).pop().unwrap();
    assert!(heard.contains(&format!(r#""by":"Terminal {second}""#)), "{heard}");
    let asking = play(&ms, CARD);
    Client::hello(&ms, &asking, r#"{"hello":1,"app":"t","last":0}"#).0.until(|l| l.contains(r#""asks":["i4"]"#));
    let said = runs(&mut other, &format!("env -u MOONSHIP_TERMINAL moonship chat answer {asking} i4 allow"));
    assert!(said.contains("so nothing there can answer this. Answer in a window or on a phone."), "{said}");
    // The same conversation in Codex's own program, one more client of that
    // server; and in none, once that is closed.
    let session = thread(&ms);
    ms.ok(&["close", &second]);
    let there = ms.open(&["codex", "resume", &session]);
    ms.wait_for_screen(&there, |rows| rows.iter().any(|r| r.contains(&format!("resumed {session}"))));
    let told = |file: &str, wanted: &str| {
        let (path, deadline) = (ms.dir.join(file), patience());
        loop {
            let said = std::fs::read_to_string(&path).unwrap_or_default();
            if said.contains("\n") {
                assert!(said.contains(&format!(r#""terminal":{wanted}"#)), "{said}");
                return;
            }
            assert!(Instant::now() < deadline, "nothing in {file}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    ms.ok(&["write", &there, &format!("really moonship capabilities --json > '{}'\r", ms.dir.join("open").display())]);
    told("open", &there);
    ms.ok(&["write", &there, &format!("really sleep 1; moonship capabilities --json > '{}'\r", ms.dir.join("closed").display())]);
    ms.wait_for_screen(&there, |rows| rows.iter().any(|r| r.starts_with("typed: really sleep 1")));
    ms.ok(&["close", &there]);
    told("closed", "null");
}

/// A Mac takes away each night what nobody has written for three days in its
/// folder for temporary files, and there it is noted beside a chat which
/// conversation that has. What Codex runs for it is its agent's all the same,
/// and no person's, who may change what an agent may not.
#[test]
fn what_codex_runs_for_a_chat_is_its_agents_also_once_the_folder_for_temporary_files_was_cleared() {
    let ms = agents();
    stand_in(&ms);
    let (id, mut client, _) = begun(&ms, "hello", is_done);
    runs(&mut client, "true");
    let noted = ms.dir.join(format!("run/chat/{id}.session"));
    for _ in 0..2 {
        std::fs::remove_file(&noted).unwrap();
        let said = runs(&mut client, "moonship capabilities --json | tr ',' '\\n' | grep '\"terminal\":[0-9n]'; moonship link relay https://relay.example 2>&1");
        assert!(said.contains(&format!(r#"\"terminal\":{id}"#)), "{said}");
        assert!(said.contains("so nothing there can change how the computers and phones here are connected."), "{said}");
    }
}

#[test]
fn a_conversation_begun_in_a_chat_has_a_name_by_which_it_is_found_and_resumed_once_its_tab_is_closed() {
    let ms = agents();
    stand_in(&ms);
    let (id, mut client, _) = chat(&ms, &[]);
    send(&mut client, "\n  Rename  the socket\nin every place, please");
    turn(&mut client, "done");
    let session = thread(&ms);
    logs(&ms, &format!("thread/name/set {session} name=Rename the socket"));
    send(&mut client, "and its lock");
    turn(&mut client, "done");
    assert_eq!(log(&ms).matches("thread/name/set").count(), 1, "named once: {}", log(&ms));
    let row = |more: &str| format!(r#""id":"{session}","title":"Rename the socket","folder":"{}","#, folder(&ms).display()) + more;
    let list = ms.ok(&["projects", "conversations"]);
    assert!(list.contains(&row("")) && list.contains(&format!(r#","chat":true,"terminal":{id}}}"#)), "{list}");
    // Asked for while it is open, it is shown; once closed, it goes on.
    let resumed = || ms.ok(&["projects", "resume", "codex", &session, "chat"]).trim().to_owned();
    assert_eq!(resumed(), format!(r#"{{"version":1,"terminal":{id},"open":true}}"#));
    ms.ok(&["close", &id]);
    let opened = resumed();
    let again = opened.strip_prefix(r#"{"version":1,"terminal":"#).and_then(|rest| rest.strip_suffix('}')).unwrap_or_else(|| panic!("{opened}")).to_owned();
    assert_ne!(again, id);
    let (mut client, first) = Client::hello(&ms, &again, r#"{"hello":1,"app":"test","last":100}"#);
    let mut said = first.join("\n");
    if !said.contains("You said: and its lock") {
        said += &client.until(|l| l.contains("You said: and its lock")).join("\n");
    }
    assert!(said.contains("in every place, please"), "{said}");
    send(&mut client, "go on");
    assert!(turn(&mut client, "done").contains("You said: go on"));
    assert!(log(&ms).contains(&format!("turn/start {session} ")) && log(&ms).matches("thread/start").count() == 1, "{}", log(&ms));
    let list = ms.ok(&["projects", "conversations"]);
    assert_eq!(list.matches(&row("")).count(), 1, "{list}");
    assert!(list.contains(&format!(r#","chat":true,"terminal":{again}}}"#)), "{list}");
}

/// A signal may wake the chat while it waits for the server's greeting,
/// which says nothing of the server: the first message goes all the same.
#[test]
fn a_first_message_goes_also_where_a_signal_comes_as_the_chat_joins_the_server() {
    let ms = agents();
    stand_in(&ms);
    std::fs::create_dir_all(ms.dir.join("home")).unwrap();
    std::fs::write(ms.dir.join("home/codex-hello-late"), "0.6").unwrap();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            logs(&ms, "joins");
            let program = Command::new("pgrep").args(["-f", &format!("^{} chat --agent codex", ms.dir.join("moonship").display())]).output().unwrap();
            let pid = String::from_utf8(program.stdout).unwrap().trim().to_owned();
            for signal in ["-STOP", "-CONT"] {
                assert!(Command::new("kill").args([signal, &pid]).status().unwrap().success(), "{pid:?}");
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        let (_, mut client, _) = chat(&ms, &[]);
        send(&mut client, "hello");
        let said = turn(&mut client, "done");
        assert!(said.contains("You said: hello"), "{said}");
    });
}

/// Codex's server runs the commands of every conversation in its own
/// environment: a chat says to it what those of its workspace are given.
#[test]
fn a_chats_own_conversation_is_given_the_ports_of_its_workspace_and_the_variables_of_its_project() {
    let ms = agents();
    stand_in(&ms);
    let repo = ms.dir.join("orbit");
    std::fs::create_dir_all(&repo).unwrap();
    let git = |args: &[&str]| assert!(Command::new("git").args(["-c", "user.name=a", "-c", "user.email=a@example.com"]).args(args).current_dir(&repo).output().unwrap().status.success(), "{args:?}");
    git(&["init", "-q"]);
    git(&["commit", "-q", "--allow-empty", "-m", "Start"]);
    let root = repo.canonicalize().unwrap().display().to_string();
    std::fs::create_dir_all(ms.dir.join("home/.codex")).unwrap();
    std::fs::write(ms.dir.join("home/.codex/config.toml"), format!("[projects.{root:?}]\ntrust_level = \"trusted\"\n")).unwrap();
    let main = field(&ms.ok(&["projects", "add", &root]), "id").unwrap();
    ms.ok(&["projects", "settings", &root, "variable", "API_URL=https://x.test"]);
    // The lab keeps its files elsewhere than a person's Moonship does, and
    // tells no Terminal where: the chat finds them at the usual place.
    let usual = ms.dir.join("home/.local/state/moonship");
    std::fs::create_dir_all(&usual).unwrap();
    std::fs::copy(ms.dir.join("state/restore.projects.settings"), usual.join("restore.projects.settings")).unwrap();
    let started = |begun: &str, n: usize| {
        let deadline = patience();
        loop {
            let lines: Vec<String> = log(&ms).lines().filter(|line| line.starts_with(begun)).map(str::to_owned).collect();
            if lines.len() >= n {
                return lines[n - 1].clone();
            }
            assert!(Instant::now() < deadline, "no {begun}:\n{}", log(&ms));
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    // In the project's own folder there are no ports to say.
    ms.ok(&["projects", "share", &main, "Own", "--agent", "chat:codex", "--task", "hello"]);
    let own = started("thread/start ", 1);
    assert!(own.ends_with(r#" config={"shell_environment_policy.set.API_URL":"https://x.test","shell_environment_policy.set.MOONSHIP_PROJECT_VARIABLES":"API_URL"}"#), "{own}");
    ms.ok(&["projects", "create", &main, "Ports", "--agent", "chat:codex", "--task", "hello"]);
    let list = ms.ok(&["projects", "list"]);
    let first = number(&list, "port").unwrap_or_else(|| panic!("{list}"));
    let given = format!(
        r#" config={{"shell_environment_policy.set.API_URL":"https://x.test","shell_environment_policy.set.CONDUCTOR_PORT":"{first}","shell_environment_policy.set.MOONSHIP_PORT":"{first}","shell_environment_policy.set.MOONSHIP_PROJECT_VARIABLES":"API_URL","shell_environment_policy.set.PORT":"{first}"}}"#
    );
    let there = started("thread/start ", 2);
    assert!(there.ends_with(&given), "{there}");
    // The server goes on for the others: it was told nobody's.
    let ports: Vec<String> = log(&ms).lines().filter(|line| line.starts_with("ports ")).map(str::to_owned).collect();
    assert!(ports.len() >= 2 && ports.iter().all(|line| line == "ports PORT= MOONSHIP_PORT= CONDUCTOR_PORT="), "{ports:?}");
    // A PORT of the project's variables wins, as in a Terminal.
    let variables = |port: &str| {
        ms.ok(&["projects", "settings", &root, "variable", port]);
        std::fs::copy(ms.dir.join("state/restore.projects.settings"), usual.join("restore.projects.settings")).unwrap();
    };
    variables("PORT=3000");
    ms.ok(&["projects", "create", &main, "Fixed", "--agent", "chat:codex", "--task", "hello"]);
    let fixed = started("thread/start ", 3);
    assert!(fixed.ends_with(r#","shell_environment_policy.set.PORT":"3000"}"#) && fixed.contains(r#""shell_environment_policy.set.MOONSHIP_PORT":""#), "{fixed}");
    variables("PORT");
    // One that takes no settings for a conversation still begins it.
    let refuses = ms.dir.join("home/codex-no-config");
    std::fs::write(&refuses, "").unwrap();
    ms.ok(&["projects", "create", &main, "Older", "--agent", "chat:codex", "--task", "hello again"]);
    assert!(started("thread/start ", 4).contains(" config="));
    let without = started("thread/start ", 5);
    assert!(!without.contains(" config="), "{without}");
    started("turn/start ", 4);
    std::fs::remove_file(refuses).unwrap();
    // One a person started from a workspace's shell has that one's ports: a
    // chat in the project's own folder goes without them. A Mac tells
    // nothing of the environment of the system's own programs, as this
    // stand-in is one.
    if cfg!(target_os = "macos") {
        return;
    }
    Command::new("kill").args(["-9", &server(&ms)]).status().unwrap();
    let daemon = ms.dir.join("bin/codex");
    let up = ms.command_from(&daemon, &["app-server", "daemon", "start"]).env("PORT", "20000").env("MOONSHIP_PORT", "20000").output().unwrap();
    assert!(up.status.success(), "{up:?}");
    ms.ok(&["projects", "share", &main, "Again", "--agent", "chat:codex", "--task", "hello"]);
    let own = started("thread/start ", 6);
    assert!(own.contains(r#" config={"shell_environment_policy.exclude":["MOONSHIP_PORT","PORT"],"shell_environment_policy.set.API_URL":"https://x.test","#), "{own}");
}

/// After a log-out of a Mac the server goes on in the login that has ended,
/// where what it runs has no account. A test says of which login one is,
/// but on a Mac, which tells nothing of the system's own programs.
#[cfg(target_os = "linux")]
#[test]
fn a_chat_joins_a_server_begun_anew_in_its_own_login_and_one_at_work_as_it_is() {
    let ms = agents();
    stand_in(&ms);
    assert!(ms.command(&["open", "--", "cat"]).env("MOONSHIP_TEST_LOGIN", "2").output().unwrap().status.success());
    let begin = || {
        let begun = ms.command_from(&ms.dir.join("bin/codex"), &["app-server", "daemon", "start"]).env("MOONSHIP_TEST_LOGIN", "1").output().unwrap();
        assert!(String::from_utf8_lossy(&begun.stdout).contains(r#""started""#), "{begun:?}");
        let deadline = patience();
        while !std::fs::read_to_string(ms.dir.join("home/.codex/stand-in-server.pid")).is_ok_and(|pid| process_runs(&pid)) {
            assert!(Instant::now() < deadline, "the stand-in server told no pid");
            std::thread::sleep(Duration::from_millis(20));
        }
        server(&ms)
    };
    let before = begin();
    let (_, client, said) = begun(&ms, "hello codex", is_done);
    assert!(said.concat().contains("You said: hello codex"), "{said:?}");
    assert_ne!(server(&ms), before);
    assert_eq!(log(&ms).matches("argv app-server daemon restart").count(), 1, "{}", log(&ms));
    // The next finds it in its login.
    let now = server(&ms);
    let (_, second, said) = begun(&ms, "and hello", is_done);
    assert!(said.concat().contains("You said: and hello"), "{said:?}");
    assert_eq!((server(&ms), log(&ms).matches("argv app-server daemon restart").count()), (now.clone(), 1));
    // One where a turn runs is joined as it is: nothing is cut for a chat.
    drop((client, second));
    ms.ok(&["shutdown"]);
    Command::new("kill").args(["-9", &now]).status().unwrap();
    assert!(ms.command(&["open", "--", "cat"]).env("MOONSHIP_TEST_LOGIN", "2").output().unwrap().status.success());
    let before = begin();
    let codex = ms.dir.join("home/.codex");
    std::fs::write(codex.join("begin.new"), format!("{}\n01a2a4a8-428e-7a52-916b-710767ec0d72\nslow words", folder(&ms).display())).unwrap();
    std::fs::rename(codex.join("begin.new"), codex.join("stand-in-begin")).unwrap();
    let deadline = patience();
    while !std::fs::read_to_string(codex.join("stand-in-threads.json")).is_ok_and(|kept| kept.contains("01a2a4a8")) {
        assert!(Instant::now() < deadline, "no turn began");
        std::thread::sleep(Duration::from_millis(20));
    }
    let (_, _client, said) = begun(&ms, "hello again", is_done);
    assert!(said.concat().contains("You said: hello again"), "{said:?}");
    assert_eq!((server(&ms), log(&ms).matches("argv app-server daemon restart").count()), (before, 1));
}

#[cfg(target_os = "linux")]
fn process_runs(pid: &str) -> bool {
    !pid.is_empty() && std::path::Path::new(&format!("/proc/{pid}")).exists()
}

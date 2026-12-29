//! The conversation a Codex in a Terminal has, shown as a chat: joined at
//! the server in the background that Codex shares (ADR 0023). `shared.pl`
//! stands in for both.
use super::claude::send;
use super::follow::say;
use super::*;

/// A Terminal running Codex's own program, the stand-in.
pub(super) fn codex_terminal(ms: &Moonship, arguments: &[&str]) -> String {
    write_program(&ms.dir.join("bin/codex"), include_str!("shared.pl").as_bytes());
    let id = ms.open(&[&["codex"], arguments].concat());
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Codex in a terminal")));
    id
}

/// Its title has the name before Codex writes that down. On a busy computer
/// that comes late, and nothing from its program after it.
#[test]
fn a_conversation_is_found_by_its_name_though_that_is_written_down_late() {
    let ms = agents();
    // Started with options of its own it does not tell which one it shows,
    // and of one begun so only the name does.
    let id = codex_terminal(&ms, &["--yolo"]);
    say(&ms, &id, "/new", "a new conversation", 1);
    std::fs::write(ms.dir.join("home/codex-names"), "2.5").unwrap();
    say(&ms, &id, "hello", "• You said: hello", 1);
    talks(&ms, &id);
}

/// One that said something already, and a client of its chat.
pub(super) fn joined(ms: &Moonship) -> (String, Client) {
    let id = codex_terminal(ms, &[]);
    say(ms, &id, "hello", "• You said: hello", 1);
    talks(ms, &id);
    let (client, _) = Client::reach(ms, &id);
    (id, client)
}

pub(super) fn listed(ms: &Moonship, id: &str) -> bool {
    ms.ok(&["layout"]).lines().filter_map(|line| line.strip_prefix("talks ")).any(|ids| ids.split(' ').any(|of| of == id))
}

/// Ends the program that shows the conversation in Terminal `id`, to whom
/// `client` speaks: a client of the one that comes then, and its first part.
pub(super) fn anew(ms: &Moonship, id: &str, mut client: Client) -> (Client, Vec<String>) {
    let follower = || {
        let found = Command::new("pgrep").args(["-f", &format!("^{} chat follow {id}$", ms.dir.join("moonship").display())]).output().unwrap();
        String::from_utf8_lossy(&found.stdout).split_whitespace().map(str::to_owned).collect::<Vec<_>>()
    };
    for pid in follower() {
        assert!(Command::new("kill").args(["-9", &pid]).status().unwrap().success());
    }
    assert!(client.ends());
    // A busy computer closes the socket of a program that was killed a while
    // after it left the list of processes and its client was let go: whoever
    // comes meanwhile is taken, and answered nothing.
    let socket = ms.dir.join(format!("run/chat/{id}.sock"));
    while !follower().is_empty() || UnixStream::connect(&socket).is_ok() {
        std::thread::sleep(Duration::from_millis(10));
    }
    Client::reach(ms, id)
}

/// Waits until the Sidebar names Terminal `id` as one whose conversation a
/// chat shows.
pub(super) fn talks(ms: &Moonship, id: &str) {
    listed_is(ms, id, true);
}

/// Waits until it names it as one that shows no conversation.
pub(super) fn silent(ms: &Moonship, id: &str) {
    listed_is(ms, id, false);
}

fn listed_is(ms: &Moonship, id: &str, is: bool) {
    let deadline = patience();
    while listed(ms, id) != is {
        assert!(Instant::now() < deadline, "{}", ms.ok(&["layout"]));
        std::thread::sleep(Duration::from_millis(20));
    }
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

/// Every line through the end of a turn.
pub(super) fn turn(client: &mut Client, end: &str) -> String {
    let end = format!(r#""end":"{end}""#);
    client.until(|l| l.contains(r#""kind":"turn""#) && l.contains(&end)).join("\n")
}

pub(super) fn card(client: &mut Client) -> (String, String) {
    let card = client.until(|l| l.contains(r#""kind":"ask""#) && l.contains(r#""state":"open""#)).pop().unwrap();
    (card_id(&card), card)
}

pub(super) fn answer(client: &mut Client, ask: &str, how: &str) -> String {
    client.ask(&format!(r#"{{"do":"answer","ask":"{ask}",{how}}}"#))
}

#[test]
fn a_codex_in_a_terminal_is_a_chat_from_its_first_message_and_takes_what_is_said_here() {
    let ms = agents();
    let id = codex_terminal(&ms, &[]);
    assert!(!listed(&ms, &id), "nothing was said yet");
    say(&ms, &id, "hello from there", "• You said: hello from there", 1);
    talks(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    assert!(first.contains(r#""agent":"codex","name":"Codex","folder":"/"#), "{first}");
    assert!(first.contains(r#""text":"hello from there","files":[],"state":"sent","by":"Terminal""#), "{first}");
    assert!(first.contains(r#""text":"You said: hello from there""#) && first.contains(r#""end":"done""#), "{first}");
    assert!(first.contains(r#""follows":true"#) && but_options(&first).contains(r#""can":["images","queue","steer","unsend","back","fork","side","mcp","shell","review","clear","compact","anew","move","change","together","draft","media","anytime","recall","task","secrets","instead","fork-check","status","kin","brief","export","save-plan","memory","room","agents","rules","name","agent"]"#), "{first}");
    // What is said there comes as it is said, word by word.
    ms.ok(&["write", &id, "and more\r"]);
    let more = turn(&mut client, "done");
    assert!(more.contains(r#""text":"and more","files":[],"state":"sent","by":"Terminal""#) && more.contains(r#""grow":{"#), "{more}");
    // It opened its turn: it stands before it, in none, also once Codex
    // told it done.
    for line in more.lines().filter(|l| l.contains(r#""text":"and more","files""#)) {
        let at = line.find(r#""text":"and more","files""#).unwrap();
        let item = &line[line[..at].rfind(r#"{"id":"#).unwrap()..at];
        assert!(!item.contains(r#""turn":"#), "{line}");
    }
    assert!(more.contains(r#""text":"You said: and more"}"#), "{more}");
    // What is said here is there, too, and is this chat's own.
    let sent = send(&mut client, "from the chat");
    let ours = turn(&mut client, "done");
    assert!(ours.contains(&format!(r#""id":"{sent}","kind":"user""#)) && ours.contains(r#""state":"sent""#) && !ours.contains(r#""by":"Terminal""#), "{ours}");
    assert!(ours.contains("You said: from the chat"), "{ours}");
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "› from the chat"));
    // Into an answer that runs: one turn, and what it left unsaid goes.
    send(&mut client, "slow one");
    let begun = client.until(|l| l.contains("word3")).join("\n");
    send(&mut client, "and this");
    let turned = begun + &turn(&mut client, "done");
    assert!(turned.contains("You said: and this") && turned.contains(r#""gone":[""#), "{turned}");
    // Where the words it left went, the turn says that it began again.
    let again = turned.find(r#""of":"again""#).unwrap_or_else(|| panic!("{turned}"));
    assert!(turned.contains("Codex began its answer again after the message you sent.") && again < turned.find("You said: and this").unwrap_or(0), "{turned}");
    assert_eq!(turned.matches(r#""kind":"turn""#).count(), 2, "begun and ended once: {turned}");
    // Stopped, what it said stays.
    send(&mut client, "slow two");
    client.until(|l| l.contains("word3"));
    assert!(client.ask(r#"{"do":"stop"}"#).contains(r#""ok":true"#));
    let stopped = turn(&mut client, "stopped");
    assert!(!stopped.contains(r#""gone""#), "{stopped}");
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "interrupted"));
    // Commands of Codex's own program are not the server's.
    let refused = client.ask_lines(r#"{"do":"send","text":"/status"}"#).join("\n");
    assert!(refused.contains(r#""state":"failed","why":"Codex takes /status in the Terminal only.""#), "{refused}");
    send(&mut client, "/compact");
    let compacted = client.until(|l| l.contains("The conversation was compacted.")).join("\n");
    assert!(compacted.contains(r#""phase":"compacting""#), "{compacted}");
    turn(&mut client, "done");
    send(&mut client, "fail now");
    assert!(turn(&mut client, "failed").contains(r#""tone":"bad","text":"Codex could not finish this turn: The model is at capacity.","failure":{"kind":"other"}"#));
    // A picture goes by where it is, and one it looked at comes back.
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x04\0\0\0\x02\x08\x02\0\0\0";
    let file = field(&client.ask(&format!(r#"{{"do":"file","name":"shot.png","type":"image/png","bytes":{}}}"#, png.len())), "file").unwrap();
    client.ask(&format!(r#"{{"do":"part","file":"{file}","data":"iVBORw0KGgoAAAANSUhEUgAAAAQAAAACCAIAAAA="}}"#));
    client.ask(&format!(r#"{{"do":"send","text":"look /nowhere.png","files":["{file}"]}}"#));
    let looked = turn(&mut client, "done");
    assert!(looked.contains(r#""title":"Looked at","what":"/nowhere.png""#), "{looked}");
    logs(&ms, r#""type":"localImage""#);
    // Closed, it ends, and nothing of it stays.
    ms.ok(&["close", &id]);
    assert!(client.ends());
}

#[test]
fn what_codex_asks_is_answered_here_or_in_its_terminal_whichever_comes_first() {
    let ms = agents();
    let (id, mut client) = joined(&ms);
    send(&mut client, "approve cargo bench");
    let (ask, shown) = card(&mut client);
    assert!(shown.contains(r#""title":"Run this command?","code":"cargo bench","why":"To measure it""#), "{shown}");
    assert!(shown.contains(r#""name":"Always allow commands that begin with cargo bench""#) && shown.contains(r#"{"id":"cancel","name":"Don’t Allow","no":true}"#), "{shown}");
    assert!(answer(&mut client, &ask, r#""choice":"allow""#).contains(r#""ok":true"#));
    let ran = turn(&mut client, "done");
    assert!(ran.contains(r#""verb":"run","title":"Ran","what":"cargo bench","state":"done","out":"ran cargo bench\n","exit":0,"ms":1200"#), "{ran}");
    logs(&ms, r#"answer chat {"decision":"accept"}"#);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "answered"));
    // There.
    send(&mut client, "approve cargo doc");
    card(&mut client);
    ms.ok(&["write", &id, "y"]);
    let there = turn(&mut client, "done");
    assert!(there.contains(r#""state":"answered""#) && there.contains(r#""answer":{"by":"Terminal"}"#), "{there}");
    // A no ends the turn; what is said with it begins the next.
    send(&mut client, "approve rm -rf build");
    let (ask, _) = card(&mut client);
    answer(&mut client, &ask, r#""choice":"cancel","words":"Use the trash""#);
    let ended = turn(&mut client, "stopped");
    assert!(ended.contains(r#""what":"rm -rf build","state":"refused""#), "{ended}");
    assert!(turn(&mut client, "done").contains("You said: Use the trash"));
    // A question: one of its choices, or words of one's own.
    for (given, told) in [("Blue", "Blue"), ("Teal, please", "user_note: Teal, please")] {
        send(&mut client, "question");
        let (ask, shown) = card(&mut client);
        assert!(shown.contains(r#""of":"choose","step":""#) && shown.contains(r#"{"id":"q1","title":"Which colour?","own":true,"choices":[{"id":"Red","name":"Red","about":"Warm"}"#), "{shown}");
        answer(&mut client, &ask, &format!(r#""answers":{{"q1":["{given}"]}}"#));
        let turn = turn(&mut client, "done");
        assert!(turn.contains(&format!(r#"Answers: {{\"q1\":{{\"answers\":[\"{told}\"]}}}}"#)), "{turn}");
    }
    // What is secret is typed there, where it does not show.
    send(&mut client, "question secret");
    let (ask, shown) = card(&mut client);
    assert!(shown.contains(r#""title":"Which colour?","choices":[],"action":{"id":"terminal","name":"Show Terminal"}"#), "{shown}");
    assert!(answer(&mut client, &ask, r#""choice":"allow""#).contains("error"));
    ms.ok(&["write", &id, "y"]);
    turn(&mut client, "done");
    // An edit, with what it changes.
    send(&mut client, "edit");
    let (ask, shown) = card(&mut client);
    assert!(shown.contains(r#""title":"Make these edits?","what":"notes.txt""#) && shown.contains(r#""diff":"--- /dev/null\n+++ b/notes.txt\n@@ -0,0 +1,2 @@\n+Hello\n+there\n""#), "{shown}");
    answer(&mut client, &ask, r#""choice":"always""#);
    let edited = turn(&mut client, "done");
    assert!(edited.contains(r#""title":"Wrote","what":"notes.txt","state":"done","add":2,"del":0"#), "{edited}");
    logs(&ms, r#"answer chat {"decision":"acceptForSession"}"#);
    // Asked in the Terminal by what this chat knows nothing of.
    ms.ok(&["write", &id, "/blocked on\r"]);
    let (_, shown) = card(&mut client);
    assert!(shown.contains("Codex asks something in the Terminal."), "{shown}");
    ms.ok(&["write", &id, "/blocked off\r"]);
    client.until(|l| l.contains(r#""kind":"ask""#) && l.contains(r#""state":"gone""#));
}

#[test]
fn what_a_sub_agent_asks_is_told_here_and_answered_in_the_terminal() {
    let ms = agents();
    let (id, mut client) = joined(&ms);
    let told = r#""why":"For a sub-agent: Turing\nTo measure it","choices":[],"action":{"id":"terminal","name":"Show Terminal"}"#;
    send(&mut client, "spawn approve cargo bench");
    let (ask, shown) = card(&mut client);
    assert!(shown.contains(r#""title":"Run this command?","code":"cargo bench""#) && shown.contains(told) && !shown.contains(r#""step""#), "{shown}");
    assert!(answer(&mut client, &ask, r#""choice":"allow""#).contains("error"));
    // One that comes while it asks is told, too.
    let (mut client, first) = anew(&ms, &id, client);
    let first = first.join("\n");
    let first = if first.contains(told) { first } else { card(&mut client).1 };
    assert!(first.contains(told), "{first}");
    ms.ok(&["write", &id, "y"]);
    let answered = client.until(|l| l.contains(r#""state":"answered""#)).pop().unwrap();
    assert!(answered.contains(r#""answer":{"by":"Terminal"}"#), "{answered}");
    logs(&ms, r#"answer Terminal {"decision":"accept"}"#);
}

/// The browser is on another computer than Codex, and ended on a page that
/// does not open there: its address, pasted, ends the sign-in, and the panel
/// is told how Codex says it ended.
#[test]
fn where_a_sign_ins_browser_ended_is_handed_on_to_codex() {
    let ms = agents();
    std::fs::write(ms.dir.join("home/codex-mcp"), "").unwrap();
    let (_, mut client) = joined(&ms);
    let finish = |client: &mut Client, address: &str| client.ask(&format!(r#"{{"do":"mcp","server":"linear","act":"finish","address":"{address}"}}"#));
    assert!(client.ask(r#"{"do":"look","at":"mcp"}"#).contains(r#""name":"linear","state":"signin""#));
    // Nobody signs in yet.
    assert!(finish(&mut client, "http://127.0.0.1:9/callback/k1?code=c&state=s1").contains("The sign-in was not finished."));
    let begins = |client: &mut Client| {
        let told = client.ask(r#"{"do":"mcp","server":"linear","act":"signin"}"#);
        assert!(told.contains(r#""url":"https://login.example/authorize?"#) && told.contains(r#""waits":true,"finish":true"#), "{told}");
        let port = told.split("%3A").find_map(|part| part.split_once("%2Fcallback")?.0.parse::<u16>().ok()).unwrap();
        format!("http://127.0.0.1:{port}/callback/k1")
    };
    let at = begins(&mut client);
    // Another address than the one it waits at is told apart here, and so is
    // one that says nothing of a sign-in.
    let (another, not_whole) = ("This is not the address of this sign-in.", "Paste the whole address the browser ended on.");
    for (wrong, says) in [("https://login.example/done?code=c0de&state=s1".to_owned(), another), (at.clone(), not_whole), (format!("{at}/more?code=c0de&state=s1"), another)] {
        let told = finish(&mut client, &wrong);
        assert!(told.contains(says), "{wrong}: {told}");
    }
    let told = finish(&mut client, &format!("{at}?code=c0de&state=s1"));
    assert!(told.contains(r#""name":"linear","state":"on""#) && told.contains(r#""name":"find""#), "{told}");
    // The person said no there.
    let at = begins(&mut client);
    let told = finish(&mut client, &format!("{at}?error=access_denied&state=s1"));
    assert!(told.contains("Codex says: access_denied"), "{told}");
    assert!(!log(&ms).contains("returned elsewhere"), "{}", log(&ms));
}

#[test]
fn a_plan_is_begun_from_here_and_a_mode_keeps_how_much_codex_thinks() {
    let ms = agents();
    let (id, mut client) = joined(&ms);
    // A mode chosen holds, and is shown, at once: its state may come
    // before the answer.
    let mode = |client: &mut Client, value: &str| {
        let shown = format!(r#""id":"mode","name":"Mode","value":"{value}""#);
        let lines = client.ask_lines(&format!(r#"{{"do":"option","id":"mode","value":"{value}"}}"#));
        assert!(lines.last().unwrap().contains(r#""ok":true"#), "{lines:?}");
        if !lines.iter().any(|l| l.contains(&shown)) {
            client.until(|l| l.contains(&shown));
        }
    };
    mode(&mut client, "plan");
    logs(&ms, r#"collaborationMode={"mode":"plan","settings":{"developer_instructions":null,"model":"gpt-6.3-astra","reasoning_effort":"high"}}"#);
    // Kept, with words: they go on with the plan, and its question in the
    // Terminal closes with one Esc.
    send(&mut client, "plan it");
    let told = client.until(|l| l.contains(r#""kind":"ask""#)).join("\n");
    // The card names the plan it asks about, which says that it is one.
    let (ask, shown) = told.rsplit_once(r#"{"id":"implement-"#).map(|(_, card)| (format!("implement-{}", card.split('"').next().unwrap()), card)).unwrap();
    let plan = told.split(r#"{"id":""#).find(|item| item.contains(r##""text":"# Plan\n- One\n- Two\n","plan":true"##)).and_then(|item| item.split('"').next()).unwrap_or_else(|| panic!("{told}"));
    let choices = r#""choices":[{"id":"implement","name":"Implement","main":true},{"id":"keep","name":"Keep Planning","no":true}]"#;
    assert!(shown.contains(&format!(r#""title":"Implement this plan?","plan":"{plan}",{choices}"#)), "{shown}");
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "Implement this plan?"));
    answer(&mut client, &ask, r#""choice":"keep","words":"Shorter""#);
    assert!(turn(&mut client, "done").contains("You said: Shorter"));
    assert_eq!(log(&ms).lines().filter(|l| l.starts_with("esc")).collect::<Vec<_>>(), ["esc plan"], "{}", log(&ms));
    // Begun, one with words around it too: in the mode that does it,
    // thinking as much as before.
    send(&mut client, "plan with words");
    let (ask, _) = card(&mut client);
    answer(&mut client, &ask, r#""choice":"implement""#);
    let begun = turn(&mut client, "done");
    assert!(begun.contains("You said: Implement the plan.") && begun.contains(r#""id":"mode","name":"Mode","value":"default""#), "{begun}");
    logs(&ms, r#"collaborationMode={"mode":"default","settings":{"developer_instructions":null,"model":"gpt-6.3-astra","reasoning_effort":"high"}}"#);
    // The Terminal's own Plan mode thinks less: not so once it is left here.
    ms.ok(&["write", &id, "/mode plan medium\r"]);
    client.until(|l| l.contains(r#""shown":"Medium""#) && l.contains(r#""value":"plan""#));
    send(&mut client, "plan once more");
    card(&mut client);
    // It went on without an answer here.
    mode(&mut client, "default");
    let high = client.ask(r#"{"do":"option","id":"model","value":"gpt-6-mini"}"#);
    assert!(high.contains(r#""ok":true"#), "{high}");
    logs(&ms, "model=gpt-6-mini effort=low");
    let modes: Vec<String> = log(&ms).lines().filter(|l| l.starts_with("thread/settings/update") && l.contains(r#""mode":"default""#)).map(str::to_owned).collect();
    assert!(modes.last().is_some_and(|l| l.contains(r#""reasoning_effort":"high""#)), "{modes:#?}");
}

/// Codex takes back how to resume it until the end of a turn that may do other
/// things than the one before, and for as long as it may do everything. It
/// shows its conversation all the same, and so does its chat.
#[test]
fn a_codex_that_takes_back_how_to_resume_it_is_a_chat_while_it_shows_the_conversation() {
    let ms = agents();
    let (id, mut client) = joined(&ms);
    for access in ["plan", "full", "edits"] {
        let chosen = client.ask(&format!(r#"{{"do":"option","id":"mode","value":"{access}"}}"#));
        assert!(chosen.contains(r#""ok":true"#), "{access}: {chosen}");
        send(&mut client, "approve cargo doc");
        let (ask, _) = card(&mut client);
        // Long enough for its program to have asked the Core what is shown.
        std::thread::sleep(Duration::from_millis(700));
        assert!(listed(&ms, &id), "{access}: {}", ms.ok(&["layout"]));
        answer(&mut client, &ask, r#""choice":"allow""#);
        turn(&mut client, "done");
    }
    // Another conversation is another chat's all the same.
    ms.ok(&["write", &id, "/new\r"]);
    assert!(client.ends());
    silent(&ms, &id);
}

#[test]
fn a_server_that_went_is_joined_again_and_nothing_is_told_twice_or_lost() {
    let ms = agents();
    let (id, mut client) = joined(&ms);
    send(&mut client, "behind pnpm dev");
    let behind = turn(&mut client, "done");
    assert!(behind.contains(r#""id":"behind-1""#) && behind.contains(r#""background":true"#), "{behind}");
    ms.ok(&["write", &id, "/away\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "the server is away"));
    let deadline = patience();
    while !client.ask(r#"{"do":"option","id":"mode","value":"plan"}"#).contains("server does not answer") {
        assert!(Instant::now() < deadline);
    }
    // Said there meanwhile, and ended; one in the background, too.
    ms.ok(&["write", &id, "said meanwhile\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "• You said: said meanwhile"));
    ms.ok(&["write", &id, "/ends\r"]);
    ms.ok(&["write", &id, "/back\r"]);
    let back = client.until(|l| l.contains(r#""out":"served"#)).join("\n");
    assert!(back.contains("You said: said meanwhile") && back.contains(r#""end":"done""#), "{back}");
    assert!(back.contains(r#""text":"said meanwhile","files":[],"state":"sent","by":"Terminal""#), "{back}");
    assert!(back.contains(r#""title":"Ran","what":"pnpm dev","state":"done""#), "{back}");
    assert!(!back.contains("You said: hello"), "told twice: {back}");
    // It went with a message it had taken: that is found there.
    let sent = send(&mut client, "lost on the way");
    client.until(|l| l.contains(&sent) && l.contains(r#""state":"unsure""#));
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "• You said: lost on the way"));
    ms.ok(&["write", &id, "/back\r"]);
    let found = client.until(|l| l.contains("You said: lost on the way")).join("\n");
    assert!(found.contains(&format!(r#""id":"{sent}","kind":"user""#)) && found.contains(r#""state":"sent""#) && !found.contains(r#""by":"Terminal""#), "{found}");
    // And it goes on.
    send(&mut client, "after all that");
    assert!(turn(&mut client, "done").contains("You said: after all that"));
    assert_eq!(log(&ms).lines().filter(|l| l.contains("lost on the way")).count(), 1, "sent once: {}", log(&ms));
}

#[test]
fn the_chat_of_a_codex_is_of_what_its_terminal_shows_and_of_nothing_it_does_not_share() {
    let ms = agents();
    let (id, mut client) = joined(&ms);
    ms.ok(&["handoff"]);
    ms.ok(&["write", &id, "after the handoff\r"]);
    client.until(|l| l.contains("You said: after the handoff"));
    assert!(listed(&ms, &id));
    // A message taken back there is gone here, with what it was answered.
    ms.ok(&["write", &id, "/rewind\r"]);
    assert!(client.ends());
    let (mut client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    assert!(first.contains("You said: hello") && !first.contains("after the handoff"), "{first}");
    // Another conversation is another chat's; none before its first message.
    ms.ok(&["write", &id, "/new\r"]);
    assert!(client.ends());
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "a new conversation"));
    assert!(!listed(&ms, &id));
    say(&ms, &id, "another one", "• You said: another one", 1);
    talks(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    assert!(first.contains("You said: another one") && !first.contains("You said: hello"), "{first}");
    ms.ok(&["write", &id, "/open 0\r"]);
    assert!(client.ends());
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "opened"));
    let (mut client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    assert!(first.contains("You said: hello") && !first.contains("another one"), "{first}");
    // One the server has not open, and a Codex that cannot tell what was
    // said, are said so; nothing is opened a second time.
    for (line, words, why) in [("/old", "older", "This version of Codex shows its conversation in the Terminal only."), ("/elsewhere", "not here", "This Codex runs by itself")] {
        ms.ok(&["write", &id, "/new\r"]);
        assert!(client.ends());
        ms.ok(&["write", &id, "/open 0\r"]);
        ms.ok(&["write", &id, &format!("{line}\r")]);
        ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == words));
        talks(&ms, &id);
        let opened = log(&ms).matches("thread/resume").count();
        let out = ms.run(&["chat", "connect", &id]);
        assert!(String::from_utf8_lossy(&out.stdout).contains(&format!(r#"{{"error":"{why}"#)), "{out:?}");
        assert!(log(&ms).matches("thread/resume").count() == opened + usize::from(line == "/old"), "{}", log(&ms));
    }
    // One without the server tells so itself.
    let alone = codex_terminal(&ms, &["--no-daemon"]);
    say(&ms, &alone, "by myself", "• You said: by myself", 1);
    assert!(!listed(&ms, &alone));
}

#[test]
fn a_codex_started_with_options_is_a_chat_too_though_it_does_not_tell_what_it_shows() {
    let ms = agents();
    let id = codex_terminal(&ms, &["--yolo", "-m", "gpt-6.3-astra"]);
    assert!(!listed(&ms, &id), "nothing was said yet");
    say(&ms, &id, "hello there", "• You said: hello there", 1);
    talks(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    assert!(first.contains(r#""agent":"codex","name":"Codex","folder":"/"#) && first.contains("You said: hello there"), "{first}");
    let session = log(&ms).lines().find_map(|line| line.strip_prefix("thread/resume ")?.split(' ').next().map(str::to_owned)).unwrap();
    send(&mut client, "approve cargo doc");
    let (ask, _) = card(&mut client);
    answer(&mut client, &ask, r#""choice":"allow""#);
    turn(&mut client, "done");
    // Given another name it is the same conversation, and so it is for the
    // next Core.
    ms.ok(&["write", &id, "/rename my own name\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "renamed"));
    ms.ok(&["handoff"]);
    send(&mut client, "and after");
    assert!(turn(&mut client, "done").contains("You said: and after"));
    // Another one is another chat's: none before its first message, and what
    // was meant for the one before does not reach it any more. Nobody goes
    // on to another within a second, by which the one just begun is known.
    let a_second = || std::thread::sleep(Duration::from_millis(1100));
    a_second();
    ms.ok(&["write", &id, "/new\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "a new conversation"));
    client.say_late(&format!(r#"{{"key":"late","do":"send","text":"for the one before","for":"{session}"}}"#));
    assert!(client.ends());
    silent(&ms, &id);
    assert!(!log(&ms).contains("for the one before"), "{}", log(&ms));
    // Begun with the very name of the one before, it is told from that.
    say(&ms, &id, "my own name", "• You said: my own name", 1);
    talks(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    assert!(first.contains("You said: my own name") && !first.contains("You said: hello there"), "{first}");
    // Back in the one before, the title is the same: nobody knows which it
    // is, until that has a name of its own.
    a_second();
    ms.ok(&["write", &id, "/open 0\r"]);
    assert!(client.ends());
    silent(&ms, &id);
    ms.ok(&["write", &id, "/rename the first\r"]);
    talks(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    assert!(first.join("\n").contains("You said: hello there"), "{first:?}");
    // A fork of it has its name, and is known by when it was begun.
    ms.ok(&["write", &id, "/fork\r"]);
    assert!(client.ends());
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "forked"));
    talks(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    assert!(first.join("\n").contains("You said: hello there"), "{first:?}");
    send(&mut client, "in the fork");
    turn(&mut client, "done");
    let went = log(&ms).lines().find(|line| line.starts_with("turn/start ") && line.contains("in the fork")).unwrap().to_owned();
    assert!(!went.contains(&session), "{went}");
    // It ends with its Codex.
    ms.ok(&["write", &id, "/quit\r"]);
    assert!(client.ends());
}

#[test]
fn a_codex_that_does_not_tell_has_a_chat_only_where_it_is_certain_what_it_shows() {
    let ms = agents();
    // Its server is another's by now: the Sidebar says what there is.
    let [one, two] = [(); 2].map(|()| codex_terminal(&ms, &["--yolo"]));
    say(&ms, &one, "hello", "• You said: hello", 1);
    talks(&ms, &one);
    // The same words in the same folder: the first is shown already.
    say(&ms, &two, "hello", "• You said: hello", 1);
    talks(&ms, &two);
    assert!(listed(&ms, &one));
    // A Core that finds both at once cannot say which is which, once each
    // has its name: that is written a moment after the answer.
    let names = || std::fs::read_to_string(ms.dir.join("home/.codex/session_index.jsonl")).unwrap_or_default();
    assert!(crate::patience::comes(|| names().lines().count() > 1), "{}", names());
    ms.ok(&["handoff"]);
    silent(&ms, &one);
    silent(&ms, &two);
    ms.ok(&["write", &two, "/rename the second\r"]);
    talks(&ms, &two);
    ms.ok(&["write", &one, "and more\r"]);
    talks(&ms, &one);
    // One that runs by itself, and one whose shell goes on without it.
    let alone = codex_terminal(&ms, &["--yolo", "--no-daemon"]);
    say(&ms, &alone, "by myself", "• You said: by myself", 1);
    let shell = ms.open(&["sh", "-c", "codex --yolo; echo it left; exec cat"]);
    ms.wait_for_screen(&shell, |rows| rows.iter().any(|r| r.contains("Stand-in Codex in a terminal")));
    say(&ms, &shell, "from a shell", "• You said: from a shell", 1);
    talks(&ms, &shell);
    assert!(!listed(&ms, &alone));
    ms.ok(&["write", &shell, "/quit\r"]);
    ms.wait_for_screen(&shell, |rows| rows.iter().any(|r| r.trim() == "it left"));
    silent(&ms, &shell);
}

/// Whoever opens a conversation reads how it went, and finds a button where
/// one is of use: not under what failed last week.
#[test]
fn of_the_failures_a_conversation_is_read_in_with_only_the_last_offers_what_helps() {
    let ms = agents();
    let (id, mut client) = joined(&ms);
    for words in ["fail now", "fail again", "fail once more"] {
        send(&mut client, words);
        turn(&mut client, "failed");
    }
    let counts = |lines: Vec<String>| {
        let told = lines.concat();
        let after = told.split(r#""text":"fail once more""#).nth(1).unwrap_or_default().to_owned();
        (told.matches(r#""failure":{"kind":"other"}"#).count(), told.matches(r#""actions":["#).count(), after.matches(r#""actions":[{"id":"carry-on""#).count())
    };
    let (mut client, first) = anew(&ms, &id, client);
    assert_eq!(counts(first), (3, 1, 1));
    send(&mut client, "hello again");
    turn(&mut client, "done");
    let (_client, first) = anew(&ms, &id, client);
    assert_eq!(counts(first), (3, 0, 0));
}

#[test]
fn a_long_conversation_with_codex_is_told_from_its_end() {
    let ms = agents();
    let id = codex_terminal(&ms, &[]);
    say(&ms, &id, "hello", "• You said: hello", 1);
    say(&ms, &id, "/many 900", "many", 1);
    talks(&ms, &id);
    let began = Instant::now();
    let (mut client, first) = Client::reach(&ms, &id);
    // At once by itself; the rest is a busy computer's.
    assert!(began.elapsed() < Duration::from_secs(20), "{:?}", began.elapsed());
    let first = first.join("\n");
    assert!(first.contains(r#""text":"answer 900""#) && first.contains(r#""end":"done","ms":1900"#), "{first}");
    // Back to where it begins here: how even the first turn ended is known.
    let (mut before, mut all) = (String::new(), String::new());
    for _ in 0..40 {
        let more = if before.is_empty() { String::new() } else { format!(r#","before":"{before}""#) };
        let page = client.ask(&format!(r#"{{"do":"page","count":200{more}}}"#));
        let Some(oldest) = field(&page, "id") else { break };
        if oldest == before {
            break;
        }
        before = oldest;
        all += &page;
    }
    assert!(all.contains("What was said before this is in the Terminal."), "{}", &all[..all.len().min(2000)]);
    assert!(all.contains(r#""text":"answer 152""#) && !all.contains(r#""text":"answer 140""#) && !all.contains(r#""end":"unknown""#));
}

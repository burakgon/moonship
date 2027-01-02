//! What a person started survives: the tests behind `docs/survives.md` that
//! stand in no other file. `tools/survives.sh` runs them with the others, and
//! `tools/test-restart.py` those that need a computer of their own.
use super::claude::{log, send, STAND_IN};
use super::follow::{claude_terminal, records, say, told_of, tool, user};
use super::pi::pi_terminal;
use super::*;
use crate::asleep::{files, state, Claude};

/// Said to the chat while Claude Code works, for when it is done.
const WAITS: &str = "then run the tests";
/// Typed in the chat's field, and not sent.
const FIELD: &str = "half a thought";

/// Asks until there is an answer, as long as a busy computer may take, and
/// says how long it waited for what where none came.
#[track_caller]
pub(super) fn wait<T>(what: &str, mut ask: impl FnMut() -> Result<T, String>) -> T {
    let began = Instant::now();
    loop {
        match ask() {
            Ok(found) => return found,
            Err(seen) => assert!(began.elapsed() < Duration::from_secs(120), "waited {:.1?} for {what}: {seen}", began.elapsed()),
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

pub(super) fn wanted(there: bool, seen: impl FnOnce() -> String) -> Result<(), String> {
    if there { Ok(()) } else { Err(seen()) }
}

/// Waits until the window shows what is `wanted`, and gives what it shows.
#[track_caller]
fn shows(app: &mut AppWindow, what: &str, wanted: impl Fn(&str) -> bool) -> String {
    wait(what, || {
        let scene = app.ask("describe").replace("\\n", "\n");
        if wanted(&scene) { Ok(scene) } else { Err(scene) }
    })
}

/// What the field of the chat in front holds.
fn field_of(scene: &str) -> Option<&str> {
    scene.lines().find(|line| line.starts_with("talk-composer "))?.splitn(7, ' ').nth(6)
}

fn waits_there(scene: &str) -> bool {
    scene.lines().any(|line| line.starts_with("talk-waiting ") && line.ends_with(WAITS))
}

/// A Moonship whose Claude Code is the stand-in that talks as a chat.
fn person() -> Moonship {
    talking(agents())
}

fn talking(ms: Moonship) -> Moonship {
    std::fs::create_dir_all(ms.dir.join("bin")).unwrap();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    ms
}

fn pid_of(ms: &Moonship, process: &str) -> String {
    std::fs::read_to_string(ms.dir.join(format!("run/{process}.pid"))).unwrap().trim().to_owned()
}

fn kill(pid: &str) {
    assert!(Command::new("kill").args(["-9", pid]).status().unwrap().success());
}

/// One that keeps all it writes in `dir`, but for its own program.
fn lives_in(dir: PathBuf) -> Moonship {
    std::fs::create_dir_all(&dir).unwrap();
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_moonship"), dir.join("moonship")).unwrap();
    let ms = Moonship { dir, agents: true, shell: None, updates: Default::default() };
    ms.stand_ins();
    trust_in_records(&ms, &ms.dir.join("folder"));
    talking(ms)
}

/// What a person has begun: a program in a Terminal of a folder, a chat in
/// which Claude Code works, a message there that waits until it is done, and
/// words in the chat's field that were not sent.
struct Begun {
    ms: Moonship,
    app: Option<AppWindow>,
    /// How often Claude Code was started for the chat as the window opened.
    agents: usize,
    /// The Terminal of the program, and its process.
    server: String,
    program: String,
    chat: String,
}

impl Begun {
    fn new() -> Begun {
        Begun::at(person())
    }

    fn at(ms: Moonship) -> Begun {
        std::fs::create_dir_all(ms.dir.join("folder/server")).unwrap();
        let shell = ms.command(&["open", "sh", "-c", "echo $$ > ~/program; echo it listens; while read line; do echo heard $line; done"]).current_dir(ms.dir.join("folder/server")).output().unwrap();
        assert!(shell.status.success(), "{shell:?}");
        let server = String::from_utf8(shell.stdout).unwrap().trim().to_owned();
        let program = wait("the program", || std::fs::read_to_string(ms.dir.join("home/program")).ok().filter(|pid| pid.ends_with('\n')).ok_or_else(String::new)).trim().to_owned();
        let exe = ms.dir.join("moonship");
        let chat = ms.open(&[exe.to_str().unwrap(), "chat", "--agent", "claude"]);
        let (mut client, _) = Client::hello(&ms, &chat, r#"{"hello":1,"app":"test","last":40}"#);
        send(&mut client, "wait for me");
        client.until(|l| l.contains(r#""text":"Working""#));
        let waits = client.ask(&format!(r#"{{"do":"send","text":"{WAITS}","when":"after"}}"#));
        assert!(waits.contains(r#""ok":true"#), "{waits}");
        drop(client);
        ms.ok(&["focus", &chat]);
        let mut begun = Begun { ms, app: None, agents: 0, server, program, chat };
        begun.opens();
        let app = begun.app.as_mut().unwrap();
        app.ask("focus in");
        shows(app, "the message that waits", waits_there);
        assert_eq!(app.ask(&format!("commit {FIELD}")), "ok");
        begun.stands();
        begun
    }

    fn opens(&mut self) {
        self.agents = self.started();
        let mut app = AppWindow::open_app(&self.ms);
        app.ask("resize 1280 800");
        self.app = Some(app);
    }

    /// Whether the words typed in the field and the message that waits are
    /// there as they were, and nothing was sent.
    #[track_caller]
    fn stands(&mut self) {
        shows(self.app.as_mut().unwrap(), "the words not sent and the message that waits", |scene| field_of(scene) == Some(FIELD) && waits_there(scene));
        assert_eq!(self.went(), 0, "{}", log(&self.ms));
    }

    /// How often Claude Code was started for the chat: the window asks it
    /// for its plan too.
    fn started(&self) -> usize {
        log(&self.ms).lines().filter(|line| line.starts_with("argv ") && line.contains(" --replay-user-messages ")).count()
    }

    /// How often the agent was given the message that waited.
    fn went(&self) -> usize {
        log(&self.ms).lines().filter(|line| *line == format!("turn {WAITS}")).count()
    }

    /// The program is the process it was, with what it said, and hears more.
    #[track_caller]
    fn program_goes_on(&self) {
        assert!(still_running(&self.program));
        self.ms.ok(&["write", &self.server, "me\r"]);
        wait("the program's answer", || {
            let screen = self.ms.ok(&["read", &self.server]);
            wanted(screen.contains("it listens") && screen.contains("heard me"), || screen)
        });
    }

    /// Once the agent is done the message goes by itself, once, and the
    /// words in the field stay.
    #[track_caller]
    fn goes_once_the_agent_is_free(&mut self) {
        assert_eq!(log(&self.ms).lines().filter(|line| *line == "turn wait for me").count(), 1);
        let (mut client, _) = Client::hello(&self.ms, &self.chat, r#"{"hello":1,"app":"test","last":40}"#);
        send(&mut client, "that will do");
        self.has_gone();
    }

    #[track_caller]
    fn has_gone(&mut self) {
        wait("the message to go", || wanted(self.went() > 0, || log(&self.ms)));
        let answer = format!("You said: {WAITS}");
        shows(self.app.as_mut().unwrap(), "its answer", |scene| scene.contains(&answer) && !waits_there(scene) && field_of(scene) == Some(FIELD));
        assert_eq!(self.went(), 1, "{}", log(&self.ms));
    }

    /// The programs ended: the tabs are back, the one in its folder, and the
    /// chat with all that was said. Its turn was cut, nothing began by
    /// itself, and what waited goes at a press of Resume, once. An agent
    /// that slept is not looked at.
    #[track_caller]
    fn came_back_after_an_end(&mut self) {
        self.stands();
        assert!(!still_running(&self.program));
        let layout = self.ms.ok(&["layout"]);
        let mut tabs: Vec<&str> = layout.lines().filter_map(|line| line.strip_prefix("tab ")).collect();
        // An agent is neither, asleep or back in its Terminal.
        tabs.retain(|tab| !talks(&layout).contains(tab) && !layout.contains(&format!("asleep {tab}\n")));
        assert_eq!(tabs.len(), 2, "{layout}");
        let there = self.ms.dir.join("folder/server").canonicalize().unwrap();
        self.ms.ok(&["write", tabs[0], "pwd\r"]);
        wait("a shell in the folder", || {
            let screen: String = self.ms.ok(&["read", tabs[0]]).lines().collect();
            wanted(screen.contains(there.to_str().unwrap()), || screen)
        });
        self.chat = tabs[1].to_owned();
        let (mut client, first) = Client::hello(&self.ms, &self.chat, r#"{"hello":1,"app":"test","last":40}"#);
        let first = first.join("\n");
        assert!(first.contains("wait for me") && first.contains(r#""end":"unknown""#) && first.contains(r#""held":"Moonship was restarted.""#), "{first}");
        std::thread::sleep(Duration::from_secs(1));
        assert_eq!((self.went(), self.started()), (0, self.agents), "something began by itself: {}", log(&self.ms));
        let went = client.ask(r#"{"do":"go"}"#);
        assert!(went.contains(r#""ok":true"#), "{went}");
        self.has_gone();
    }
}

#[test]
fn a_quit_leaves_the_programs_the_words_not_sent_and_the_message_that_waits() {
    let mut begun = Begun::new();
    let mut app = begun.app.take().unwrap();
    app.ask("quit");
    app.child.wait().unwrap();
    begun.program_goes_on();
    begun.opens();
    begun.stands();
    begun.goes_once_the_agent_is_free();
}

#[test]
fn a_kill_of_the_window_leaves_the_programs_the_words_not_sent_and_the_message_that_waits() {
    let mut begun = Begun::new();
    let mut app = begun.app.take().unwrap();
    kill(&app.child.id().to_string());
    app.child.wait().unwrap();
    begun.program_goes_on();
    begun.opens();
    begun.stands();
    begun.goes_once_the_agent_is_free();
}

#[test]
fn an_update_leaves_the_programs_the_words_not_sent_and_the_message_that_waits() {
    let mut begun = Begun::new();
    begun.ms.install_update();
    begun.ms.ok(&["handoff"]);
    begun.program_goes_on();
    // The window opens itself anew.
    drop(begun.app.take());
    begun.opens();
    begun.stands();
    begun.goes_once_the_agent_is_free();
}

#[test]
fn a_kill_of_the_engine_leaves_the_programs_the_words_not_sent_and_the_message_that_waits() {
    let mut begun = Begun::new();
    begun.ms.crash_core();
    begun.stands();
    begun.program_goes_on();
    drop(begun.app.take());
    begun.opens();
    begun.stands();
    begun.goes_once_the_agent_is_free();
}

#[test]
fn a_kill_of_the_keeper_brings_back_the_tabs_the_chat_the_words_not_sent_and_the_message_that_waits() {
    let mut begun = Begun::new();
    kill(&pid_of(&begun.ms, "keeper"));
    shows(begun.app.as_mut().unwrap(), "the card that says what happened", |scene| scene.contains("\nended card "));
    begun.app.as_mut().unwrap().ask("click-on ended ok");
    begun.came_back_after_an_end();
}

#[test]
fn a_restart_brings_back_the_tabs_the_chat_the_words_not_sent_and_the_message_that_waits() {
    let mut begun = Begun::new();
    drop(begun.app.take());
    begun.ms.reboot();
    begun.opens();
    begun.came_back_after_an_end();
}

/// A Mac that goes down ends the agents first, and Moonship up to three seconds
/// after them (ADR-0096). In 0.61 the chat said then that Claude Code had ended
/// unexpectedly, and the message that waited had failed.
#[test]
fn a_mac_that_goes_down_brings_back_the_tabs_the_chat_the_words_not_sent_and_the_message_that_waits() {
    let ms = person();
    std::fs::create_dir_all(ms.dir.join("home")).unwrap();
    std::fs::write(ms.dir.join("home/hears-term"), "").unwrap();
    let mut begun = Begun::at(ms);
    drop(begun.app.take());
    goes_down::as_a_mac_does(&begun.ms);
    begun.opens();
    begun.came_back_after_an_end();
}

/// As a computer goes down its programs end one after the other, and nobody
/// says in which order. Where the Core is among the first the Keeper begins
/// another, which finds the others gone: no person closed them.
#[test]
fn what_ended_before_the_keeper_as_the_computer_went_down_comes_back() {
    let mut begun = Begun::new();
    drop(begun.app.take());
    let (keeper, core) = (pid_of(&begun.ms, "keeper"), pid_of(&begun.ms, "core"));
    let signal = |signal: &str, pids: &[&str]| assert!(Command::new("kill").arg(signal).args(pids).status().unwrap().success());
    signal("-STOP", &[&keeper]);
    let children = Command::new("pgrep").args(["-P", &keeper]).output().unwrap();
    let children = String::from_utf8(children.stdout).unwrap();
    let children: Vec<&str> = children.split_whitespace().collect();
    assert!(children.len() == 3 && children.contains(&core.as_str()), "{children:?}");
    signal("-TERM", &children);
    wait("them to end", || {
        let left = children.iter().filter(|pid| still_running(pid)).collect::<Vec<_>>();
        wanted(left.is_empty(), || format!("{left:?}"))
    });
    signal("-CONT", &[&keeper]);
    wait("the next Core", || wanted(pid_of(&begun.ms, "core") != core, String::new));
    begun.ms.ok(&["layout"]);
    // It has written what it found by then.
    std::thread::sleep(Duration::from_millis(700));
    begun.ms.reboot();
    begun.opens();
    begun.came_back_after_an_end();
}

/// What Claude Code writes by itself as it opens a conversation again that was
/// cut off with `step` under way and two commands in the background, as 2.1.358
/// did: how those ended, and that no answer was wanted.
fn comes_back(step: &str) -> String {
    let notice = r"<task-notification>\n<task-id>b1</task-id>\n<task-id>b2</task-id>\n<task-id>__orphan_summary__:shell</task-id>\n<status>stopped</status>\n<summary>2 background shell command tasks didn't finish before the previous session ended. Task ids: b1, b2.</summary>\n</task-notification>";
    let unknown = "[Tool call interrupted: the session ended before this call's result was recorded, so its outcome is unknown.]";
    [
        format!(r#"{{"type":"queue-operation","operation":"enqueue","timestamp":"NOW","content":"{notice}"}}"#),
        r#"{"type":"queue-operation","operation":"dequeue","timestamp":"NOW"}"#.to_owned(),
        format!(r#"{{"parentUuid":"a-run","isSidechain":false,"type":"user","message":{{"role":"user","content":[{{"type":"tool_result","content":"{unknown}","is_error":true,"tool_use_id":"{step}"}}]}},"uuid":"back-1","timestamp":"NOW","toolUseResult":"{unknown}","toolDenialKind":"interrupted","toolCallEnded":"end_unknown"}}"#),
        r#"{"parentUuid":"back-1","isSidechain":false,"type":"assistant","uuid":"back-2","timestamp":"NOW","message":{"id":"m-back","model":"<synthetic>","role":"assistant","stop_reason":"stop_sequence","content":[{"type":"text","text":"No response requested."}]},"isApiErrorMessage":false,"madeBy":"other"}"#.to_owned(),
        format!(r#"{{"parentUuid":"back-2","isSidechain":false,"type":"user","message":{{"role":"user","content":"{notice}"}},"uuid":"back-3","timestamp":"NOW","origin":{{"kind":"task-notification"}},"promptSource":"system","queueTranscriptOnly":true}}"#),
    ]
    .join("\n") + "\n"
}

/// Three at work as the computer restarted, and one that was not: a chat, one in
/// which a message waited, and Claude Code in its Terminal. Nothing goes on
/// before the press in the list, and by that each does once.
#[test]
fn what_was_at_work_before_a_restart_goes_on_with_one_press_in_the_list() {
    const GO_ON: &str = "Go on where you left off.";
    let ms = person();
    let beside = claude_terminal(&ms);
    let exe = ms.dir.join("moonship");
    let mut chats = Vec::new();
    for says in ["wait for me", "wait for me", "hello"] {
        let chat = ms.open(&[exe.to_str().unwrap(), "chat", "--agent", "claude"]);
        let (mut client, _) = Client::hello(&ms, &chat, r#"{"hello":1,"app":"test","last":40}"#);
        send(&mut client, says);
        client.until(|l| l.contains(if says == "hello" { "You said: hello" } else { r#""text":"Working""# }));
        if chats.len() == 1 {
            let waits = client.ask(&format!(r#"{{"do":"send","text":"{WAITS}","when":"after"}}"#));
            assert!(waits.contains(r#""ok":true"#), "{waits}");
        }
        chats.push(chat);
    }
    let left = |id: &str, command: &str| {
        let result = format!(r#"{{"parentUuid":"before","isSidechain":false,"type":"user","message":{{"role":"user","content":[{{"tool_use_id":"toolu_{id}","type":"tool_result","content":"It runs."}}]}},"toolUseResult":{{"stdout":"","backgroundTaskId":"{id}"}},"uuid":"r-{id}","timestamp":"2026-12-16T15:01:00.000Z"}}"#);
        [tool(&format!("a-{id}"), &format!("toolu_{id}"), "Bash", &format!(r#"{{"command":"{command}","run_in_background":true}}"#), "01:00"), result]
    };
    let mut step = vec![user("u-run", "Run it", "01:00")];
    step.extend(left("b1", "npm run dev").into_iter().chain(left("b2", "npm run watch")));
    step.push(tool("a-run", "toolu_run", "Bash", r#"{"command":"sleep 30 && echo late"}"#, "01:01"));
    records(&ms, "step", &step);
    std::fs::write(ms.dir.join("home/comes-back"), comes_back("toolu_run")).unwrap();
    say(&ms, &beside, "status working", "told", 1);
    say(&ms, &beside, "append step", "appended", 1);
    wait("all to work", || {
        let status = ms.ok(&["status"]);
        wanted([&beside, &chats[0], &chats[1]].iter().all(|id| status.contains(&format!("{id}\tworking\t"))), || status)
    });
    // What the Core heard is kept a moment later.
    std::thread::sleep(Duration::from_millis(2500));
    let rang = || ms.ok(&["notifications", "--json"]).matches(r#"{"number":"#).count();
    let before = rang();
    // The one that comes back in its Terminal draws its prompt, as Claude Code
    // does: a message goes nowhere else there.
    std::fs::write(ms.dir.join("home/boxed"), "").unwrap();
    ms.reboot();
    let mut app = AppWindow::open_app(&ms);
    app.ask("resize 1280 800");
    let offered = shows(&mut app, "the offer", |scene| scene.contains("Continue 3 Cut-Off Chats"));
    assert!(offered.lines().any(|line| line.starts_with("button others ")) && offered.contains("\nbutton others-away "), "{offered}");
    let cut = ms.ok(&["list", "rows"]);
    let cut: Vec<&str> = cut.split_once(r#""cut":["#).unwrap().1.split(']').next().unwrap().split(',').collect();
    assert_eq!(cut.len(), 3, "{cut:?}");
    let went = |words: &str| log(&ms).lines().filter(|line| line.starts_with(&format!("turn {words}"))).count();
    let there = |ms: &Moonship| std::fs::read_to_string(ms.dir.join("home/said")).unwrap_or_default().lines().filter(|line| line.starts_with(GO_ON)).count();
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!((went(GO_ON), went(WAITS), there(&ms)), (0, 0, 0), "something began by itself: {}", log(&ms));
    // The list tells of them, and none rings for that the computer restarted.
    assert_eq!(rang(), before, "{}", ms.ok(&["notifications", "--json"]));
    assert_eq!(app.ask("click-on button others"), "ok");
    wait("each to go on", || wanted((went(GO_ON), went(WAITS), there(&ms)) == (1, 1, 1), || format!("{} {}", log(&ms), app.ask("describe"))));
    // Claude Code's hook tells that it works on what came: the stand-in's says
    // so when it is told to.
    let again = cut.iter().find(|id| !chats.iter().any(|chat| chat == *id)).unwrap();
    say(&ms, again, "status working", "told", 1);
    wait("none to be told as cut off", || {
        let rows = ms.ok(&["list", "rows"]);
        wanted(!rows.contains(r#""cut":"#), || rows)
    });
    shows(&mut app, "that all went on", |scene| !scene.contains("Cut-Off Chats") && !scene.contains("\nbutton others-away "));
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!((went(GO_ON), went(WAITS), there(&ms)), (1, 1, 1), "{}", log(&ms));
    // What both chats came to then is news.
    wait("both chats to ring", || wanted(rang() == before + 2, || ms.ok(&["notifications", "--json"])));
}

/// As on a computer with much to do: the whole turn it goes on with is over
/// before the Core looks once.
#[test]
fn a_chat_that_went_on_while_the_core_did_not_look_is_told_as_cut_off_no_more() {
    let ms = person();
    let exe = ms.dir.join("moonship");
    let chat = ms.open(&[exe.to_str().unwrap(), "chat", "--agent", "claude"]);
    let (mut client, _) = Client::hello(&ms, &chat, r#"{"hello":1,"app":"test","last":40}"#);
    send(&mut client, "wait for me");
    client.until(|l| l.contains(r#""text":"Working""#));
    wait("it to work", || {
        let status = ms.ok(&["status"]);
        wanted(status.contains(&format!("{chat}\tworking\t")), || status)
    });
    // What the Core heard is kept a moment later.
    std::thread::sleep(Duration::from_millis(2500));
    ms.reboot();
    let back = ms.ok(&["restore"]).trim().to_owned();
    let offers = |line: &str| line.contains(r#""action":{"id":"carry-on""#);
    let (mut client, first) = Client::hello(&ms, &back, r#"{"hello":1,"app":"test","last":40}"#);
    let told = first.iter().cloned().chain(client.told(&first, offers)).rfind(|line| offers(line)).unwrap();
    // All that was said before it stands in one line.
    let note = told.split(r#"{"id":""#).filter(|item| item.contains(r#"","kind":"note""#)).last().and_then(|item| item.split('"').next()).unwrap();
    assert!(ms.ok(&["list", "rows"]).contains(&format!(r#""cut":[{back}]"#)));
    let core = pid_of(&ms, "core");
    let signal = |to: &str| assert!(Command::new("kill").args([to, &core]).status().unwrap().success());
    signal("-STOP");
    assert!(client.ask(&format!(r#"{{"do":"act","id":"{note}","action":"carry-on"}}"#)).contains(r#""ok":true"#));
    client.until(|l| l.contains(r#""kind":"turn""#) && l.contains(r#""end":"done""#));
    signal("-CONT");
    wait("it to be told as cut off no more", || {
        let rows = ms.ok(&["list", "rows"]);
        wanted(!rows.contains(r#""cut":"#), || rows)
    });
}

/// The tabs in their order: of each whether it waits to be looked at.
fn unseen(ms: &Moonship) -> Vec<bool> {
    let layout = ms.ok(&["layout"]);
    let unseen: Vec<&str> = layout.lines().find_map(|line| line.strip_prefix("unseen ")).unwrap_or_default().split(' ').collect();
    tabs(ms).iter().map(|id| unseen.contains(&id.as_str())).collect()
}

fn tabs(ms: &Moonship) -> Vec<String> {
    ms.ok(&["layout"]).lines().filter_map(|line| line.strip_prefix("tab ")).map(str::to_owned).collect()
}

/// All that was posted: its second, what it says and whether it was read.
fn posted(ms: &Moonship) -> Vec<String> {
    let all = ms.ok(&["notifications", "--json"]);
    all.split(r#"{"number":"#).skip(1).map(|one| {
        let of = |name: &str| one.split_once(&format!(r#""{name}":"#)).map_or_else(String::new, |(_, rest)| rest.split([',', '}']).next().unwrap().to_owned());
        format!("{} {} {}", of("at"), of("title"), of("read"))
    }).collect()
}

/// What each agent is, and its words.
fn states(ms: &Moonship) -> Vec<String> {
    ms.ok(&["status"]).lines().map(|line| line.split('\t').skip(1).step_by(3).collect::<Vec<_>>().join(" ")).collect()
}

/// A chat to which something was said, and which is done with it.
fn chat_at_rest(ms: &Moonship) -> String {
    let id = ms.open(&[ms.dir.join("moonship").to_str().unwrap(), "chat", "--agent", "claude"]);
    says_and_rests(ms, &id);
    id
}

fn says_and_rests(ms: &Moonship, id: &str) {
    let (mut client, _) = Client::hello(ms, id, r#"{"hello":1,"app":"test","last":40}"#);
    let before = log(ms).matches("turn hello").count();
    send(&mut client, "hello");
    wait("its turn", || wanted(log(ms).matches("turn hello").count() > before, || log(ms)));
    super::claude::quiet(&mut client);
}

/// It says so in its own words: “It is done.”, “It failed.”
const DONE: &str = "done msg=SXQgaXMgZG9uZS4=";
const FAILED: &str = "error msg=SXQgZmFpbGVkLg==";

/// Claude Code in the Terminal `id` works, and `ends` so.
fn works_and(ms: &Moonship, id: &str, ends: &str) {
    let told = ms.ok(&["read", id]).lines().filter(|row| row.trim() == "told").count();
    say(ms, id, "status working", "told", told + 1);
    say(ms, id, &format!("status {ends}"), "told", told + 2);
}

fn claude_that(ms: &Moonship, ends: &str) -> String {
    let id = claude_terminal(ms);
    works_and(ms, &id, ends);
    id
}

/// Two chats and four of Claude Code in their Terminals, whose turns were over
/// before the computer restarted, one of each looked at, and one that is marked
/// as unread. None of that is news once they are back, and what nobody had read
/// waits to be read as before, with its words. What they come to next rings,
/// once.
#[test]
fn what_was_over_before_a_restart_is_no_news_after_it_and_waits_to_be_read_where_nobody_had() {
    let ms = person();
    // No number is that of the same after the restart.
    let first = ms.open(&["sh"]);
    let read = [chat_at_rest(&ms), claude_that(&ms, DONE)];
    chat_at_rest(&ms);
    claude_that(&ms, DONE);
    claude_that(&ms, FAILED);
    wait("each to be told of", || wanted(posted(&ms).len() == 5, || posted(&ms).join("\n")));
    for id in &read {
        ms.ok(&["list", "seen", id]);
    }
    let marked = claude_terminal(&ms);
    say(&ms, &marked, "status idle", "told", 1);
    ms.ok(&["list", "unseen", &marked]);
    ms.ok(&["close", &first]);
    let (before, waited) = (posted(&ms), unseen(&ms));
    assert_eq!(waited, [false, false, true, true, true, true]);
    assert_eq!(before.iter().filter(|one| one.ends_with("false")).count(), 3, "{before:?}");
    // As one comes back it works for a moment by itself, as the real one does
    // that reads of a command which ended with it.
    std::fs::write(ms.dir.join("home/comes-back"), "").unwrap();
    // The engine may end right after that, whatever each of them is at then.
    let ends = [
        ("a restart", None, ""),
        ("a Mac that goes down", None, ""),
        ("a restart, and an engine that ends before one of them said a word", None, "now"),
        ("a restart, and an engine that ends while they work by themselves", Some("0 3"), "works as it is back"),
        ("a restart, and an engine that ends right before they work by themselves", Some("3 0.3"), "rests as it is back"),
    ];
    for (end, slowly, engine) in ends {
        // What the Core heard is kept a moment later, and the clock goes on.
        std::thread::sleep(Duration::from_millis(2500));
        if end == "a Mac that goes down" { goes_down::as_a_mac_does(&ms) } else { ms.reboot() }
        match slowly {
            Some(slowly) => std::fs::write(ms.dir.join("home/comes-back-slowly"), slowly).unwrap(),
            None => drop(std::fs::remove_file(ms.dir.join("home/comes-back-slowly"))),
        }
        let said = || log(&ms).matches(engine).count();
        let before_it = said();
        let back: Vec<String> = ms.ok(&["restore"]).split_whitespace().map(str::to_owned).collect();
        assert_eq!(back.len(), 6, "{end}: {back:?}");
        if slowly.is_some() {
            wait(end, || wanted(said() == before_it + 4, || log(&ms)));
            // And the Core heard it.
            std::thread::sleep(Duration::from_millis(500));
        }
        if !engine.is_empty() {
            ms.crash_core();
        }
        let stands = |after: &str| {
            wait("each to say what it came to", || wanted(states(&ms) == ["done You said: hello", "idle ", "done You said: hello", "done It is done.", "error It failed.", "done "], || format!("{after}: {:?}", states(&ms))));
            std::thread::sleep(Duration::from_millis(1500));
            assert_eq!((posted(&ms), unseen(&ms), states(&ms).len()), (before.clone(), waited.clone(), 6), "{after}: {:?}", states(&ms));
        };
        stands(end);
        // The next engine finds each at its prompt.
        ms.crash_core();
        stands(&format!("{end}, and a later end of the engine"));
    }
    for (n, id) in tabs(&ms).iter().enumerate() {
        if [0, 2].contains(&n) { says_and_rests(&ms, id) } else { works_and(&ms, id, DONE) }
        wait("its next turn to ring", || wanted(posted(&ms).len() == 6 + n, || posted(&ms).join("\n")));
    }
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!((posted(&ms).len(), unseen(&ms)), (11, vec![true; 6]), "{}", posted(&ms).join("\n"));
}

/// The same where the engine, the computer or the disk fails at any one step of
/// it: nothing rings, and what nobody had read waits.
fn at_every_step_of_it(falls: &str) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let left = person();
    let read = [chat_at_rest(&left), claude_that(&left, DONE)];
    chat_at_rest(&left);
    claude_that(&left, DONE);
    claude_that(&left, FAILED);
    wait("each to be told of", || wanted(posted(&left).len() == 5, || posted(&left).join("\n")));
    for id in &read {
        left.ok(&["list", "seen", id]);
    }
    std::fs::write(left.dir.join("home/comes-back"), "").unwrap();
    let right = (posted(&left), unseen(&left), ["done You said: hello", "idle ", "done You said: hello", "done It is done.", "error It failed."].map(str::to_owned).to_vec());
    assert_eq!(right.1, [false, false, true, true, true]);
    std::thread::sleep(Duration::from_millis(2500));
    left.reboot();
    let again = || {
        let ms = person();
        for folder in ["state", "home"] {
            let _ = std::fs::remove_dir_all(ms.dir.join(folder));
            assert!(Command::new("cp").arg("-R").arg(left.dir.join(folder)).arg(ms.dir.join(folder)).status().unwrap().success());
        }
        ms
    };
    let stands = |ms: &Moonship| {
        let at = Instant::now();
        while states(ms) != right.2 && at.elapsed() < Duration::from_secs(40) {
            std::thread::sleep(Duration::from_millis(50));
        }
        // What one does by itself as it is back is over by then.
        std::thread::sleep(Duration::from_millis(1500));
        (posted(ms), unseen(ms), states(ms))
    };
    let sound = again();
    std::fs::write(sound.dir.join("fall"), "core count").unwrap();
    sound.ok(&["restore"]);
    assert_eq!(stands(&sound), right);
    let steps = std::fs::read_to_string(sound.dir.join("fall.steps")).unwrap();
    let steps: Vec<&str> = steps.lines().collect();
    assert!(steps.len() > 20, "{steps:#?}");
    let (next, wrong) = (AtomicUsize::new(1), std::sync::Mutex::new(Vec::new()));
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| {
                while let n = next.fetch_add(1, Ordering::Relaxed) && n <= steps.len() {
                    let ms = again();
                    let fall = ms.dir.join("fall");
                    std::fs::write(&fall, format!("core {n} {}", if falls == "disk" { "refuse" } else { "end" })).unwrap();
                    ms.command(&["restore"]).env("MOONSHIP_TEST_ASKS_ONCE", "1").output().unwrap();
                    // Some of it is done beside, a moment later.
                    let until = Instant::now() + Duration::from_secs(5);
                    while fall.exists() && Instant::now() < until {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    let _ = std::fs::remove_file(&fall);
                    if falls == "computer" {
                        ms.end_programs();
                        std::fs::remove_dir_all(ms.dir.join("run")).unwrap();
                    }
                    comes(|| ms.run(&["restore"]).status.success());
                    let now = stands(&ms);
                    if now != right {
                        wrong.lock().unwrap().push(format!("step {n} of {}, {}: {now:#?}", steps.len(), steps[n - 1]));
                    }
                }
            });
        }
    });
    let wrong = wrong.into_inner().unwrap();
    assert!(wrong.is_empty(), "it was {right:#?}\n{}", wrong.join("\n"));
}

#[test]
fn an_engine_that_ends_at_any_step_of_a_restore_rings_for_nothing_and_leaves_unread_what_was() {
    at_every_step_of_it("engine");
}

#[test]
fn a_computer_that_goes_off_at_any_step_of_a_restore_rings_for_nothing_and_leaves_unread_what_was() {
    at_every_step_of_it("computer");
}

#[test]
fn a_disk_that_refuses_any_step_of_a_restore_has_nothing_ring_and_leaves_unread_what_was() {
    at_every_step_of_it("disk");
}

/// Of two that had come to something before the restart, and that nobody looked
/// at, one ends as it comes back: once it was looked at, a shell is there as any.
/// The other is at work later for somebody who types nowhere here, as from a
/// phone by the app of its maker: that is news.
#[test]
fn one_that_ends_as_it_comes_back_leaves_a_shell_and_one_that_is_reached_from_elsewhere_rings() {
    fn conversations(folder: &std::path::Path) -> Vec<PathBuf> {
        std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).flat_map(|path| if path.is_dir() { conversations(&path) } else { vec![path] }).filter(|path| path.extension().is_some_and(|end| end == "jsonl")).collect()
    }
    let ms = person();
    let first = claude_terminal(&ms);
    let of_the_first = conversations(&ms.dir.join("home/.claude/projects"));
    assert_eq!(of_the_first.len(), 1, "{of_the_first:?}");
    let both = [first, claude_terminal(&ms)];
    for id in &both {
        say(&ms, id, "status working", "told", 1);
        say(&ms, id, "status done", "told", 2);
    }
    let rang = || ms.ok(&["notifications", "--json"]).matches(r#"{"number":"#).count();
    wait("both to ring", || wanted(rang() == 2, || ms.ok(&["notifications", "--json"])));
    let states = || ms.ok(&["status"]).lines().map(|line| line.split('\t').take(2).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>();
    assert_eq!(states(), both.each_ref().map(|id| format!("{id} done")));
    // What the Core heard is kept a moment later.
    std::thread::sleep(Duration::from_millis(2500));
    ms.reboot();
    std::fs::remove_file(&of_the_first[0]).unwrap();
    let back: Vec<String> = ms.ok(&["restore"]).split_whitespace().map(str::to_owned).collect();
    ms.wait_for_screen(&back[0], |rows| rows.iter().any(|row| row.contains("No conversation found")));
    ms.wait_for_screen(&back[1], |rows| rows.iter().any(|row| row.contains("Stand-in Claude Code in a terminal")));
    // For longer than one may work by itself after it is back.
    std::thread::sleep(Duration::from_secs(12));
    assert_eq!((states(), rang()), (back.iter().map(|id| format!("{id} done")).collect(), 2), "{}", ms.ok(&["status"]));
    ms.ok(&["list", "seen", &back[0]]);
    wait("the first to be a shell", || wanted(states() == [format!("{} done", back[1])], || ms.ok(&["status"])));
    // What its hooks say comes by its Terminal, and no key did.
    let all = String::from_utf8(Command::new("ps").args(["-axwwo", "tty=,command="]).output().unwrap().stdout).unwrap();
    let folder = ms.dir.display().to_string();
    let terminal = all.lines().find(|line| line.contains(&folder) && line.contains("bin/claude") && line.contains("--resume")).and_then(|line| line.split_whitespace().next()).unwrap_or_else(|| panic!("{all}"));
    let mut terminal = std::fs::OpenOptions::new().write(true).open(format!("/dev/{terminal}")).unwrap();
    let mut says = |state: &str| std::io::Write::write_all(&mut terminal, format!("\x1b]7501;state={state}:app=claude-code\x1b\\").as_bytes()).unwrap();
    says("working");
    wait("it to work", || wanted(states() == [format!("{} working", back[1])], || ms.ok(&["status"])));
    says("done");
    wait("it to ring", || wanted(rang() == 3 && states() == [format!("{} done", back[1])], || format!("{} {}", ms.ok(&["status"]), ms.ok(&["notifications", "--json"]))));
}

/// A phone opens a conversation as a chat. The tab of before had it in its agent's
/// own program, which would write beside the chat's. Another account has a copy of
/// it: opened through that one it is another, and the tab comes back.
#[test]
fn a_conversation_that_goes_on_as_a_chat_since_the_restart_comes_back_in_no_terminal_beside_it() {
    let id = "6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d";
    for (through, come_back) in [("", 1), ("claude@work", 2)] {
        let ms = person();
        std::fs::create_dir_all(ms.dir.join("folder")).unwrap();
        super::tasks::conversation(&ms, ms.dir.join("folder").canonicalize().unwrap().to_str().unwrap(), id);
        for folder in std::fs::read_dir(ms.dir.join("home/.claude/projects")).unwrap().flatten() {
            let copy = ms.dir.join("home/work/projects").join(folder.file_name());
            std::fs::create_dir_all(&copy).unwrap();
            std::fs::copy(folder.path().join(format!("{id}.jsonl")), copy.join(format!("{id}.jsonl"))).unwrap();
        }
        std::fs::create_dir_all(ms.dir.join("config")).unwrap();
        std::fs::write(ms.dir.join("config/profiles"), format!("[claude@work]\nhome = {}/home/work\n", ms.dir.display())).unwrap();
        ms.open(&["sh"]);
        let typed = ms.open(&["claude", "--resume", id]);
        ms.wait_for_screen(&typed, |rows| rows.iter().any(|row| row.contains("Stand-in Claude Code in a terminal")));
        let kept = || String::from_utf8_lossy(&std::fs::read(ms.dir.join("state/restore")).unwrap_or_default()).into_owned();
        wait("its way back to be kept", || wanted(kept().contains(id), kept));
        ms.reboot();
        let opened = ms.ok(&["projects", "resume", "claude", id, "chat", "through", through]);
        let (mut client, _) = Client::hello(&ms, &super::number(&opened, "terminal").unwrap().to_string(), r#"{"hello":1,"app":"test","last":40}"#);
        send(&mut client, "hello");
        client.until(|l| l.contains("You said: hello"));
        let back = ms.ok(&["restore"]);
        assert_eq!(back.lines().count(), come_back, "through {through:?}, with the shell beside it: {}", ms.ok(&["layout"]));
    }
}

/// An agent that never came back is as it ever was, in whatever it is as the engine
/// ends: what it comes to after that rings once, also where nobody types there.
#[test]
fn an_agent_that_did_not_come_back_rings_as_ever_whatever_it_is_at_as_the_engine_ends() {
    let ms = person();
    let status = |id: &str| ms.ok(&["status"]).lines().find_map(|line| line.strip_prefix(&format!("{id}\t")).map(|said| said.split('\t').next().unwrap().to_owned())).unwrap_or_default();
    let says = |(id, terminal): &(String, String), state: &str| {
        let mut terminal = std::fs::OpenOptions::new().write(true).open(terminal).unwrap();
        std::io::Write::write_all(&mut terminal, format!("\x1b]7501;state={state}:app=claude-code\x1b\\").as_bytes()).unwrap();
        wait(state, || wanted(status(id) == state, || ms.ok(&["status"])));
    };
    let each: Vec<(Vec<&str>, (String, String))> = ["", "idle", "working", "working done", "working done working", "working done seen working", "working done seen idle", "working blocked"].into_iter().enumerate().map(|(n, before)| {
        let id = ms.open(&["sh", "-c", &format!("tty > $HOME/tty-{n}; exec claude")]);
        ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains("Stand-in Claude Code in a terminal")));
        let agent = (id, std::fs::read_to_string(ms.dir.join(format!("home/tty-{n}"))).unwrap().trim().to_owned());
        let before: Vec<&str> = before.split_whitespace().collect();
        for state in &before {
            match *state {
                "seen" => drop(ms.ok(&["list", "seen", &agent.0])),
                state => says(&agent, state),
            }
        }
        (before, agent)
    }).collect();
    wait("each to ring", || wanted(posted(&ms).len() == 5, || posted(&ms).join("\n")));
    for end in ["the first end", "a second one"] {
        // What was posted is written a moment later.
        std::thread::sleep(Duration::from_millis(1500));
        let rang = posted(&ms).len();
        ms.crash_core();
        for (rings, (before, agent)) in (rang + 1..).zip(&each) {
            // One at work goes on with that.
            if end != "the first end" || before.last() != Some(&"working") {
                says(agent, "working");
            }
            says(agent, "done");
            wait("it to ring", || wanted(posted(&ms).len() == rings, || format!("{end}, {before:?}: {rings} wanted\n{}", posted(&ms).join("\n"))));
        }
    }
}

/// The file of the tabs says how each stood at rest since 0.62, under the number it
/// had. The version before reads that file as its own, and this one reads what that
/// one wrote: whoever of them wrote it, each tab is back in its conversation, and
/// here none of that is news.
#[test]
#[ignore = "builds an older release from local history"]
fn a_version_of_before_and_this_one_bring_back_what_the_other_one_kept() {
    let older = std::fs::read(version_at("v0.61.1")).unwrap();
    let ms = person();
    chat_at_rest(&ms);
    claude_that(&ms, DONE);
    claude_that(&ms, FAILED);
    let works = claude_terminal(&ms);
    say(&ms, &works, "status working", "told", 1);
    let talks = || {
        let kept = String::from_utf8_lossy(&std::fs::read(ms.dir.join("state/restore")).unwrap_or_default()).into_owned();
        let name = |word: &&str| word.len() == 32 && !word.contains('-') || word.len() == 36 && word.matches('-').count() == 4;
        kept.split(|letter: char| !matches!(letter, '0'..='9' | 'a'..='f' | '-')).filter(name).map(str::to_owned).collect::<std::collections::BTreeSet<_>>()
    };
    std::thread::sleep(Duration::from_millis(2500));
    let had = talks();
    assert!(had.len() >= 4, "{had:?}");
    for (turn, back_to_before) in [true, false, true, false].into_iter().enumerate() {
        let rang = posted(&ms).len();
        ms.reboot();
        if back_to_before { ms.install(&older) } else { ms.install_update() }
        let back = ms.ok(&["restore"]);
        assert_eq!(back.lines().count(), 4, "turn {turn}: {}", ms.ok(&["layout"]));
        wait("each in its conversation", || wanted(talks() == had, || format!("turn {turn}: {had:#?} {:#?}", talks())));
        std::thread::sleep(Duration::from_millis(2500));
        assert_eq!(talks(), had, "turn {turn}");
        // That one tells of what was over before the restart as of news.
        assert!(back_to_before || posted(&ms).len() == rang, "turn {turn}: {}", posted(&ms).join("\n"));
    }
}

/// Two of Pi in their Terminals. One that is killed leaves its turn open in its
/// file, and one that hears its Terminal go writes there that it was stopped, as
/// where a person stops it: the Core knows that both were at work, and each goes
/// on by the one press.
#[test]
fn a_pi_that_was_at_work_before_a_restart_goes_on_with_that_press_whatever_its_file_says() {
    const GO_ON: &str = "Go on where you left off.";
    const HEARS: &str = "0197a4c2-5b1e-7c3d-8e4f-b1c2d3e4f5a7";
    let ms = person();
    let both = [pi_terminal(&ms, &[]), pi_terminal(&ms, &["--session-id", HEARS])];
    for id in &both {
        ms.ok(&["write", id, "wait for me\r"]);
    }
    wait("both to work", || {
        let status = ms.ok(&["status"]);
        wanted(both.iter().all(|id| status.contains(&format!("{id}\tworking\t"))), || status)
    });
    // What the Core heard is kept a moment later.
    std::thread::sleep(Duration::from_millis(2500));
    ms.reboot();
    // As the real Pi 1.12.0 wrote it, ended by SIGHUP.
    let sessions = ms.dir.join("home/.pi/agent/sessions");
    let folder = std::fs::read_dir(&sessions).unwrap().next().unwrap().unwrap().path();
    let file = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).find(|path| path.to_string_lossy().contains(HEARS)).unwrap();
    let written = std::fs::read_to_string(&file).unwrap();
    let last = field(written.lines().last().unwrap(), "id").unwrap();
    let stopped = format!(r#"{{"type":"message","id":"t9999999","parentId":"{last}","timestamp":"2026-12-19T09:00:02.000Z","message":{{"role":"assistant","content":[],"provider":"stand","model":"neon","stopReason":"aborted","errorMessage":"Operation aborted"}}}}"#);
    std::fs::write(&file, format!("{written}{stopped}\n")).unwrap();

    let mut app = AppWindow::open_app(&ms);
    app.ask("resize 1280 800");
    shows(&mut app, "the offer", |scene| scene.contains("Continue 2 Cut-Off Chats"));
    let went = || std::fs::read_to_string(ms.dir.join("home/pi-runs")).unwrap_or_default().lines().filter(|line| line.contains(GO_ON)).count();
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(went(), 0, "one began by itself");
    assert_eq!(app.ask("click-on button others"), "ok");
    wait("both to go on", || wanted(went() == 2, || app.ask("describe")));
    shows(&mut app, "that both went on", |scene| !scene.contains("Cut-Off Chats") && !scene.contains("\nbutton others-away "));
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(went(), 2);
}

/// Codex, Pi and OpenCode as far as a restart goes: each tells by itself how
/// its conversation goes on (OSC 7577), in its own words, and goes on with
/// the one it is given.
const TELLS: &str = r#"#!/bin/sh
name=${0##*/}
case $name in
    codex) set -- "$name" "$1" "${2:-0195f3a2-c4d6-7e8f-9a0b-1c2d3e4f5a6b}" resume "$(b64 --no-daemon)" ;;
    pi) set -- "$name" "$1" "${2:-0195f3a2-c4d6-7e8f-9a0b-6b5a4f3e2d1c}" --session ;;
    opencode) set -- "$name" "$1" "${2:-ses_0195f3a2c4d6XyZ0aBcDeFgHiJ}" --session ;;
esac
[ "$2" = "$4" ] && echo "goes on with $3" || echo "begins $3"
echo "$name $2 $3 in ${PWD##*/}" >> "$HOME/told"
osc7577 $$ "$(date +%s)" "argv=$(b64 "$name"),$(b64 "$4"),$(b64 "$3")${5:+,$5}"
echo told
read line
"#;

#[test]
fn a_codex_a_pi_and_an_opencode_go_on_with_their_conversations_after_each_restart_by_their_own_word() {
    let ms = Moonship::with_agents();
    let agents = [("codex", "resume", "0195f3a2-c4d6-7e8f-9a0b-1c2d3e4f5a6b"), ("pi", "--session", "0195f3a2-c4d6-7e8f-9a0b-6b5a4f3e2d1c"), ("opencode", "--session", SESSION)];
    let told = |ms: &Moonship| {
        let mut told: Vec<String> = std::fs::read_to_string(ms.dir.join("home/told")).unwrap_or_default().lines().map(str::to_owned).collect();
        told.sort();
        told
    };
    let mut all = Vec::new();
    for (name, _, id) in agents {
        write_program(&ms.dir.join("bin").join(name), TELLS.as_bytes());
        let folder = ms.dir.join(format!("home/of-{name}"));
        std::fs::create_dir_all(&folder).unwrap();
        // Typed at a prompt, as a person starts it.
        let shell = ms.command(&["open", "sh", "-i"]).current_dir(&folder).output().unwrap();
        let shell = String::from_utf8(shell.stdout).unwrap().trim().to_owned();
        ms.ok(&["write", &shell, &format!("{name}\r")]);
        all.push(format!("{name}  {id} in of-{name}"));
    }
    let said = |ms: &Moonship, all: &mut Vec<String>| {
        all.sort();
        wait("each agent's word", || wanted(told(ms) == *all, || told(ms).join("\n")));
        // What the Core heard is kept a moment later.
        std::thread::sleep(Duration::from_millis(2500));
    };
    said(&ms, &mut all);
    for _ in 0..2 {
        ms.reboot();
        assert_eq!(ms.ok(&["restore"]).lines().count(), 3);
        all.extend(agents.map(|(name, how, id)| format!("{name} {how} {id} in of-{name}")));
        said(&ms, &mut all);
    }
}

/// An OpenCode as it is by itself: it opens the conversation it is given and
/// tells nobody how it goes on.
#[test]
fn an_opencode_that_does_not_tell_how_it_goes_on_comes_back_as_a_shell_in_its_folder() {
    let ms = Moonship::with_agents();
    let program = "#!/bin/sh\necho \"${0##*/} $* in ${PWD##*/}\" >> \"$HOME/told\"\necho told\nread line\n";
    write_program(&ms.dir.join("bin/opencode"), program.as_bytes());
    let folder = ms.dir.join("home/of-opencode");
    std::fs::create_dir_all(&folder).unwrap();
    let shell = ms.command(&["open", "sh", "-i"]).current_dir(&folder).output().unwrap();
    let shell = String::from_utf8(shell.stdout).unwrap().trim().to_owned();
    ms.ok(&["write", &shell, &format!("opencode --session {SESSION}\r")]);
    let told = |ms: &Moonship| std::fs::read_to_string(ms.dir.join("home/told")).unwrap_or_default();
    let began = format!("opencode --session {SESSION} in of-opencode\n");
    wait("OpenCode's word", || wanted(told(&ms) == began, || told(&ms)));
    // What the Core heard is kept a moment later.
    std::thread::sleep(Duration::from_millis(2500));
    ms.reboot();
    let back = ms.ok(&["restore"]).trim().to_owned();
    // Its shell answers, in the folder, and nothing began OpenCode there.
    ms.ok(&["write", &back, "echo \"a shell in ${PWD##*/}\" >> \"$HOME/told\"\r"]);
    wait("the shell's word", || wanted(told(&ms) == format!("{began}a shell in of-opencode\n"), || told(&ms)));
}

/// The layout kept for after a restart, and its copy that is sure to be on
/// the disk.
fn layouts(ms: &Moonship) -> [Option<Vec<u8>>; 2] {
    ["restore", "restore.flushed"].map(|name| std::fs::read(ms.dir.join("state").join(name)).ok())
}

#[test]
fn the_layout_is_flushed_a_moment_after_it_changed_and_only_then() {
    use std::os::unix::fs::MetadataExt;
    let ms = Moonship::new();
    let flushed = |before: &Option<Vec<u8>>| {
        wait("the layout on the disk", || {
            let [kept, sure] = layouts(&ms);
            if kept.is_some() && kept == sure && sure != *before { Ok(sure) } else { Err(format!("{kept:?} {sure:?}")) }
        })
    };
    ms.open(&["cat"]);
    let one = flushed(&None);
    // Many changes at once are flushed together, the last of them too.
    for _ in 0..5 {
        ms.open(&["cat"]);
    }
    let six = flushed(&one);
    let written = || std::fs::metadata(ms.dir.join("state/restore.flushed")).unwrap().ino();
    std::thread::sleep(Duration::from_millis(1500));
    let (quiet, before) = (written(), flushed(&None));
    assert!(before.unwrap().len() > six.unwrap().len().min(one.unwrap().len()));
    // What a program says changes no layout, and nothing is flushed for it.
    ms.ok(&["write", "1", "words\r"]);
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(written(), quiet);
}

/// On some file systems a power cut in the middle of a change leaves an empty
/// file under its name.
#[test]
fn a_layout_that_a_power_cut_left_empty_comes_back_as_it_was_flushed_last() {
    let ms = Moonship::new();
    two_tabs(&ms);
    ms.reboot();
    let kept = ms.dir.join("state/restore");
    // A file of its own: the flushed one has this name too.
    std::fs::remove_file(&kept).unwrap();
    std::fs::write(&kept, "").unwrap();
    shows(&mut AppWindow::open_app(&ms), "the tabs", has_two_tabs);
}

/// A small disk of the test's own, that can be filled.
struct Disk(PathBuf);

impl Disk {
    /// A folder for one test alone: to remove one takes the disk away from
    /// whoever has theirs there, in mounts of their own too.
    fn place() -> PathBuf {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        std::env::temp_dir().join(format!("ms-disk-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)))
    }

    /// Runs the test called `name` with one: in mounts of its own on Linux,
    /// where every person may have those, as a disk image on a Mac.
    fn with(name: &str, test: impl FnOnce(&Disk)) {
        #[cfg(target_os = "linux")]
        {
            const AT: &str = "MOONSHIP_TEST_SMALL_DISK";
            if let Some(at) = std::env::var_os(AT) {
                return test(&Disk(at.into()));
            }
            // Mounting takes root, of the namespace alone. The test itself
            // runs as the person: Moonship brings no agent back for root.
            const MOUNTS: &str = r#"at=$1 user=$2 group=$3; shift 3
mount -t tmpfs -o size=6m,mode=755 small "$at" && mkdir -p "$at/linux/run" && mount -t tmpfs -o size=6m,mode=700 memory "$at/linux/run" || exit 77
exec unshare --user --map-user="$user" --map-group="$group" "$@""#;
            let at = Disk::place();
            std::fs::create_dir_all(&at).unwrap();
            let id = |of: &str| String::from_utf8(Command::new("id").arg(of).output().unwrap().stdout).unwrap().trim().to_owned();
            let run = |program: &std::ffi::OsStr, args: &[&str]| {
                Command::new("unshare").args(["--user", "--map-root-user", "--mount", "sh", "-c", MOUNTS, "sh"]).arg(&at).args([id("-u"), id("-g")]).arg(program).args(args).env(AT, &at).output()
            };
            if !run("true".as_ref(), &[]).is_ok_and(|out| out.status.success()) {
                let _ = std::fs::remove_dir(&at);
                // tools/survives.sh says it under its table.
                return eprintln!("NOT RUN: this computer gives a person no mounts of their own (unshare --user --mount)");
            }
            let out = run(std::env::current_exe().unwrap().as_os_str(), &["--exact", name, "--include-ignored", "--nocapture"]).unwrap();
            let _ = std::fs::remove_dir(&at);
            assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        }
        #[cfg(target_os = "macos")]
        {
            let _ = name;
            let at = Disk::place();
            let image = at.with_extension("dmg");
            let hdiutil = |args: &[&str], at: &[&std::path::Path]| assert!(Command::new("hdiutil").args(args).args(at).status().unwrap().success());
            hdiutil(&["create", "-size", "12m", "-fs", "APFS", "-volname", "small", "-quiet"], &[&image]);
            hdiutil(&["attach", "-nobrowse", "-quiet", "-mountpoint"], &[&at, &image]);
            let disk = Disk(at);
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| test(&disk)));
            let _ = Command::new("hdiutil").args(["detach", "-quiet", "-force"]).arg(&disk.0).status();
            let _ = (std::fs::remove_file(&image), std::fs::remove_dir(&disk.0));
            result.unwrap();
        }
    }

    /// Takes all the room there is, to the last byte, and that for new files:
    /// a Mac still makes some where an old one gets no more.
    fn fill(&self) {
        let folder = self.0.join("filler");
        std::fs::create_dir(&folder).unwrap();
        for file in 0..1000 {
            let Ok(mut filler) = std::fs::File::create(folder.join(file.to_string())) else { break };
            for size in [1 << 16, 1 << 12, 64, 1] {
                while filler.write_all(&vec![b'x'; size]).is_ok() {}
            }
        }
    }

    fn make_room(&self) {
        std::fs::remove_dir_all(self.0.join("filler")).unwrap();
    }

    /// A Moonship in `folder` of this disk.
    fn person(&self, folder: &str) -> Moonship {
        lives_in(self.0.join(folder))
    }
}

#[test]
#[cfg_attr(target_os = "macos", ignore = "makes and mounts a disk image: tools/survives.sh runs it")]
fn a_full_disk_ends_no_program_and_costs_neither_the_layout_nor_a_word() {
    Disk::with("chat::survives::a_full_disk_ends_no_program_and_costs_neither_the_layout_nor_a_word", |disk| {
        let ms = disk.person("ms");
        let shell = ms.open(&["sh", "-c", "echo it listens; while read line; do echo heard $line; done"]);
        let hears = |word: &str| {
            ms.ok(&["write", &shell, &format!("{word}\r")]);
            wait("the program's answer", || {
                let screen = ms.ok(&["read", &shell]);
                wanted(screen.contains(&format!("heard {word}")), || screen)
            });
        };
        hears("one");
        let chat = ms.open(&["chat:claude"]);
        let (mut client, _) = Client::hello(&ms, &chat, r#"{"hello":1,"app":"test","last":40}"#);
        send(&mut client, "before it was full");
        client.until(|l| l.contains(r#""phase":"quiet""#));
        ms.ok(&["focus", &chat]);
        let mut app = AppWindow::open_app(&ms);
        app.ask("resize 1280 800");
        app.ask("focus in");
        shows(&mut app, "the chat", |scene| scene.contains("You said: before it was full"));
        app.ask("commit kept");
        shows(&mut app, "the words in the field", |scene| field_of(scene) == Some("kept"));
        std::thread::sleep(Duration::from_secs(3));
        let [kept, sure] = layouts(&ms);
        assert!(kept.is_some() && kept == sure);

        disk.fill();
        // What changes now cannot be kept: what was kept stays, whole.
        let more = ms.open(&["sh", "-c", "echo opened; read line"]);
        app.ask("commit  and more");
        let scene = shows(&mut app, "what became of the words", |scene| scene.contains("could not be kept on this computer"));
        assert_eq!(field_of(&scene), Some("kept and more"));
        // A long one: a short one may still fit in the journal's last block.
        let told = client.ask_lines(&format!(r#"{{"do":"send","text":"while it is full {}","when":"now"}}"#, "and full ".repeat(1200))).join("\n");
        assert!(told.contains(r#""error":"Could not keep it on disk.""#), "{told}");
        assert!(!log(&ms).contains("turn while it is full"));
        std::thread::sleep(Duration::from_secs(2));
        assert_eq!(layouts(&ms), [kept.clone(), sure]);
        assert!(!ms.dir.join("state/restore.partial").exists());
        // The programs go on, and so they do where the engine is killed, also
        // again and again: the Keeper writes that down, where nothing can be.
        hears("two");
        for _ in 0..3 {
            kill_the_engine(&ms);
        }
        hears("three");
        let screen = ms.ok(&["read", &shell]);
        assert!(["it listens", "heard one", "heard two"].iter().all(|line| screen.contains(line)), "{screen}");
        assert!(ms.ok(&["layout"]).contains(&format!("tab {more}\n")), "{}", ms.ok(&["layout"]));

        // With room again the layout is kept as it is now, by itself, and so
        // is what is said from then on.
        disk.make_room();
        wait("the layout of now on the disk", || {
            let [now, sure] = layouts(&ms);
            wanted(now != kept && now == sure, || format!("{now:?} {sure:?}"))
        });
        shows(&mut app, "the words in the field", |scene| field_of(scene) == Some("kept and more"));
        app.ask("commit !");
        shows(&mut app, "the words in the field", |scene| field_of(scene) == Some("kept and more!"));
        std::thread::sleep(Duration::from_secs(1));
        drop((app, client));
        ms.reboot();
        assert_eq!(ms.ok(&["restore"]).lines().count(), 3);
        let mut app = AppWindow::open_app(&ms);
        app.ask("resize 1280 800");
        shows(&mut app, "the chat with the words in its field", |scene| scene.contains("before it was full") && field_of(scene) == Some("kept and more!"));
    });
}

/// An agent falls asleep only where the way back into its conversation can be
/// kept, and one that sleeps already is as it was.
#[test]
#[cfg_attr(target_os = "macos", ignore = "makes and mounts a disk image: tools/survives.sh runs it")]
fn a_full_disk_keeps_an_agent_awake_and_loses_none_that_sleeps() {
    Disk::with("chat::survives::a_full_disk_keeps_an_agent_awake_and_loses_none_that_sleeps", |disk| {
        let ms = disk.person("ms");
        std::fs::write(ms.dir.join("home/own-folders"), "").unwrap();
        let mut asleep = Claude::begins(&ms, &[]);
        let mut awake = Claude::begins(&ms, &[]);
        asleep.falls_asleep();
        let (kept, shown) = (files(&ms), asleep.screen());
        assert_eq!(kept.len(), 3, "{kept:?}");
        disk.fill();
        assert_eq!(awake.sleep(&["--anyway"]), (false, format!("Terminal {} stays awake. There is no room to keep its screen.\n", awake.id)));
        // Its program goes on, and nothing half is left of it.
        assert!(still_running(&awake.pid));
        assert_eq!(files(&ms), kept);
        kill_the_engine(&ms);
        assert_eq!((state(&ms, &asleep.id)[0].as_str(), asleep.screen()), ("asleep", shown));
        disk.make_room();
        assert_eq!(files(&ms), kept);
        asleep.wakes(3);
        awake.falls_asleep();
        awake.wakes(4);
    });
}

/// Kills the Core, and waits for the next: known as its Keeper's child, as on
/// a full disk of a Mac none can write down its number.
fn kill_the_engine(ms: &Moonship) {
    let keeper = std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap();
    let engine = || {
        let all = String::from_utf8(Command::new("ps").args(["-axww", "-o", "ppid=,pid=,args="]).output().unwrap().stdout).unwrap();
        let mut words = all.lines().map(|line| line.split_whitespace().collect::<Vec<_>>());
        words.find(|words| words[0] == keeper.trim() && words.last() == Some(&"core")).map(|words| words[1].to_owned())
    };
    let killed = engine().unwrap();
    assert!(Command::new("kill").args(["-9", &killed]).status().unwrap().success());
    wait("another engine", || wanted(engine().is_some_and(|engine| engine != killed), String::new));
}

/// Many a person restarts a computer whose disk is full. Linux keeps the
/// files of a login in memory: the tabs come back though none can be kept.
#[cfg(target_os = "linux")]
#[test]
fn after_a_restart_with_a_full_disk_the_tabs_come_back() {
    Disk::with("chat::survives::after_a_restart_with_a_full_disk_the_tabs_come_back", |disk| {
        let ms = disk.person("linux");
        two_tabs(&ms);
        restarted_on_a_full_disk(&ms, disk);
        let kept = layouts(&ms);
        let mut app = AppWindow::open_app(&ms);
        shows(&mut app, "the tabs", has_two_tabs);
        assert_eq!(layouts(&ms), kept);
        disk.make_room();
        // Kept anew, by the Keeper that has them now.
        wait("the layout of now on the disk", || {
            let [now, sure] = layouts(&ms);
            wanted(now != kept[0] && now == sure, || format!("{now:?} {sure:?}"))
        });
    });
}

/// The computer starts again, and what fills its disk is still there. The
/// files of a login were in memory.
#[cfg(target_os = "linux")]
fn restarted_on_a_full_disk(ms: &Moonship, disk: &Disk) {
    ms.end_programs();
    for entry in std::fs::read_dir(ms.dir.join("run")).unwrap().flatten() {
        let _ = std::fs::remove_file(entry.path()).or_else(|_| std::fs::remove_dir_all(entry.path()));
    }
    disk.fill();
}

/// One that slept as the computer went down comes back asleep on a full disk
/// too, and sleeps on: its record of now is there before the file of the tabs
/// is, with which that of the Keeper before goes.
#[cfg(target_os = "linux")]
#[test]
fn an_agent_asleep_comes_back_on_a_full_disk_and_sleeps_on_under_the_next_engine() {
    Disk::with("chat::survives::an_agent_asleep_comes_back_on_a_full_disk_and_sleeps_on_under_the_next_engine", |disk| {
        let ms = disk.person("linux");
        std::fs::write(ms.dir.join("home/own-folders"), "").unwrap();
        let mut claude = Claude::begins(&ms, &[]);
        claude.falls_asleep();
        restarted_on_a_full_disk(&ms, disk);
        let kept = layouts(&ms);
        claude.id = ms.ok(&["restore"]).trim().to_owned();
        assert_eq!(state(&ms, &claude.id)[0], "asleep");
        disk.make_room();
        wait("the layout of now on the disk", || {
            let [now, sure] = layouts(&ms);
            wanted(now != kept[0] && now == sure, || format!("{now:?} {sure:?}"))
        });
        kill_the_engine(&ms);
        assert_eq!(state(&ms, &claude.id)[0], "asleep", "{:?} {}", files(&ms), ms.ok(&["layout"]));
        claude.wakes(2);
    });
}

/// Until there is room, the file tells of the tabs as if they waited to come
/// back: whoever takes over by then, after a crash or an update, knows better
/// and keeps them from there on.
#[cfg(target_os = "linux")]
#[test]
fn an_engine_that_takes_over_while_the_disk_is_still_full_brings_no_tab_back_twice() {
    Disk::with("chat::survives::an_engine_that_takes_over_while_the_disk_is_still_full_brings_no_tab_back_twice", |disk| {
        let ms = disk.person("linux");
        two_tabs(&ms);
        restarted_on_a_full_disk(&ms, disk);
        let kept = layouts(&ms);
        assert_eq!(ms.ok(&["restore"]).lines().count(), 2);
        for another in [kill_the_engine as fn(&Moonship), |ms| _ = ms.ok(&["handoff"]), kill_the_engine] {
            another(&ms);
            assert_eq!(ms.ok(&["restore"]), "");
            assert_eq!(ms.ok(&["layout"]).lines().count(), 2);
        }
        assert_eq!(layouts(&ms), kept);
        disk.make_room();
        wait("the layout of now on the disk", || {
            let [now, sure] = layouts(&ms);
            wanted(now != kept[0] && now == sure, || format!("{now:?} {sure:?}"))
        });
        // The next restart brings them back, once.
        ms.end_programs();
        assert_eq!(ms.ok(&["restore"]).lines().count(), 2);
        assert_eq!(ms.ok(&["restore"]), "");
    });
}

/// A Core of before 0.62 tells its Keeper in a word of its own that it brought
/// all of them back, and that Keeper runs on under the update.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "builds an older release from local history"]
fn tabs_that_a_version_of_before_brought_back_on_a_full_disk_come_once() {
    Disk::with("chat::survives::tabs_that_a_version_of_before_brought_back_on_a_full_disk_come_once", |disk| {
        // Not on that disk, which has no room for one.
        let folder = disk.0.with_extension("program");
        std::fs::create_dir_all(&folder).unwrap();
        let program = folder.join("moonship");
        let is = |file: &std::path::Path| {
            write_program(&folder.join("new"), &std::fs::read(file).unwrap());
            std::fs::rename(folder.join("new"), &program).unwrap();
        };
        let older = version_at("v0.61.1");
        is(&older);
        let ms = disk.person("linux");
        std::fs::remove_file(ms.dir.join("moonship")).unwrap();
        std::os::unix::fs::symlink(&program, ms.dir.join("moonship")).unwrap();
        two_tabs(&ms);
        for handoff in [true, false] {
            is(&older);
            restarted_on_a_full_disk(&ms, disk);
            let kept = layouts(&ms);
            assert_eq!(ms.ok(&["restore"]).lines().count(), 2, "by a handoff {handoff}");
            is(env!("CARGO_BIN_EXE_moonship").as_ref());
            if handoff { ms.ok(&["handoff"]); } else { kill_the_engine(&ms); }
            for _ in 0..2 {
                assert_eq!(ms.ok(&["restore"]), "", "by a handoff {handoff}");
                assert_eq!(ms.ok(&["layout"]).lines().count(), 2, "by a handoff {handoff}");
                kill_the_engine(&ms);
            }
            disk.make_room();
            wait("the layout of now on the disk", || {
                let [now, sure] = layouts(&ms);
                wanted(now != kept[0] && now == sure, || format!("{now:?} {sure:?}"))
            });
        }
        ms.end_programs();
        assert_eq!(ms.ok(&["restore"]).lines().count(), 2);
        assert_eq!(ms.ok(&["restore"]), "");
        std::fs::remove_dir_all(&folder).unwrap();
    });
}

/// A Mac keeps them on the same disk: the window opens and says what it waits
/// for, and the tabs come back once there is room.
#[test]
#[cfg_attr(target_os = "macos", ignore = "makes and mounts a disk image: tools/survives.sh runs it")]
fn after_a_restart_with_a_full_disk_that_has_the_files_of_the_login_too_the_window_says_so_and_goes_on_with_room() {
    Disk::with("chat::survives::after_a_restart_with_a_full_disk_that_has_the_files_of_the_login_too_the_window_says_so_and_goes_on_with_room", |disk| {
        let ms = disk.person("ms");
        two_tabs(&ms);
        ms.reboot();
        disk.fill();
        let mut app = AppWindow::open_app(&ms);
        let scene = shows(&mut app, "why nothing is there", |scene| scene.contains("\nkeeper unverified The disk of this "));
        assert!(!scene.contains("keep running"), "{scene}");
        // Nothing can be started, and what was open is not gone.
        assert!(!scene.contains("\nbutton start-folder "), "{scene}");
        // Its card has one line, 34 points high, and is no wider than that
        // line: the most there is are 610 points.
        let card = scene.lines().find_map(|line| line.strip_prefix("keeper-card ")).unwrap();
        let [_, _, wide, high] = card.split(' ').map(|n| n.parse::<i32>().unwrap()).collect::<Vec<_>>().try_into().unwrap();
        assert!(wide * 34 < 600 * high, "{card}");
        disk.make_room();
        shows(&mut app, "the tabs", |scene| has_two_tabs(scene) && !scene.contains("\nkeeper unverified "));
    });
}

/// Two tabs, on the disk for after a restart.
fn two_tabs(ms: &Moonship) {
    for _ in 0..2 {
        ms.open(&["cat"]);
    }
    std::thread::sleep(Duration::from_secs(2));
}

fn has_two_tabs(scene: &str) -> bool {
    scene.lines().filter(|line| line.starts_with("tab ")).count() == 2
}

/// The Terminals of `layout` whose agent's conversation can be shown as a chat.
fn talks(layout: &str) -> Vec<&str> {
    layout.lines().filter_map(|line| line.strip_prefix("talks ")).flat_map(|ids| ids.split(' ')).collect()
}

/// What waits in the chat beside an agent's Terminal, as that agent asks.
const BESIDE: &str = "once it has its answer";

/// A project added last of all, to a list that is there.
const ADDED: &str = "folder/added";

/// The folder of the Moonship that is there before and after.
const PLACE: &str = "MOONSHIP_TEST_RESTART";

/// What stands before a restart that is none of the test's own: all that a
/// person began, changed for the last time two seconds before the word, as an
/// agent of theirs was put to sleep. The computer goes down under it.
#[test]
#[ignore = "runs in the computer of its own that tools/test-restart.py starts"]
fn before_the_computer_restarts() {
    let ms = lives_in(std::env::var_os(PLACE).unwrap().into());
    std::fs::write(ms.dir.join("home/own-folders"), "").unwrap();
    // The shell and the agents of a person are on the disk for long, and so
    // is a conversation of theirs: only what is begun from here on is
    // Moonship's to flush.
    let agent = Claude::begins(&ms, &[]).id;
    let beside = claude_terminal(&ms);
    assert!(Command::new("sync").status().unwrap().success());
    let begun = std::mem::ManuallyDrop::new(Begun::at(ms));
    begun.ms.ok(&["rename", &begun.server, "Server"]);
    let (mut client, _) = Client::reach(&begun.ms, &beside);
    say(&begun.ms, &beside, "status blocked kind=permission", "told", 1);
    client.until(|l| l.contains(r#""phase":"asking""#));
    send(&mut client, BESIDE);
    std::fs::create_dir_all(begun.ms.dir.join(ADDED)).unwrap();
    begun.ms.ok(&["projects", "add", begun.ms.dir.join(ADDED).to_str().unwrap()]);
    begun.ms.ok(&["sleep", &agent]);
    std::thread::sleep(Duration::from_secs(2));
    println!("READY");
    loop {
        std::thread::sleep(Duration::from_secs(60));
    }
}

#[test]
#[ignore = "runs in the computer of its own that tools/test-restart.py starts"]
fn after_the_computer_restarted() {
    let ms = Moonship { dir: std::env::var_os(PLACE).unwrap().into(), agents: true, shell: None, updates: Default::default() };
    let mut begun = Begun { ms, app: None, agents: 0, server: String::new(), program: String::new(), chat: String::new() };
    begun.opens();
    shows(begun.app.as_mut().unwrap(), "the tab by its name", |scene| scene.lines().any(|line| line.starts_with("workspace local.server ") && line.ends_with("| Server")));
    // The list of projects is as it was, down to the last one, and nothing
    // had to be put right for it.
    let listed = begun.ms.ok(&["projects", "list"]);
    assert!(listed.contains(ADDED) && !begun.ms.dir.join("state/restore.projects.aside-1").exists(), "{listed}");
    // The agent sleeps on under what stood there, and wakes in its
    // conversation.
    let ms = &begun.ms;
    let (layout, kept) = (ms.ok(&["layout"]), files(ms));
    let agent = layout.lines().find_map(|line| line.strip_prefix("asleep ")).unwrap_or_else(|| panic!("{layout}{kept:?}")).to_owned();
    let screen = ms.ok(&["read", &agent]);
    assert!(kept.len() == 3 && screen.contains("answered"), "{kept:?} {screen}");
    // The other is back in its conversation, and what waited beside it is
    // there, not sent.
    let beside = wait("the agent in its Terminal", || {
        let layout = ms.ok(&["layout"]);
        talks(&layout).into_iter().find(|id| *id != agent).map(str::to_owned).ok_or(layout)
    });
    let (_, lines) = Client::reach(ms, &beside);
    let shown = told_of(&lines, BESIDE);
    assert!(shown.len() == 1 && shown[0].contains(r#""state":"failed""#), "{lines:?}");
    begun.came_back_after_an_end();
    let ms = &begun.ms;
    let opened = || log(ms).lines().filter_map(|line| line.strip_prefix("interactive ")).map(str::to_owned).collect::<Vec<_>>();
    let before = opened();
    ms.ok(&["wake", &agent]);
    wait("the agent back in its conversation", || wanted(files(ms).is_empty() && opened().len() > before.len(), || format!("{:?} {}", state(ms, &agent), log(ms))));
    assert_eq!(opened().last(), before.first(), "{}", log(ms));
}

/// The folder of a chat is away as the computer starts, as one on a disk that
/// is not connected yet: the chat is there with all that was said and tells it,
/// nothing is started for it, and it goes on there once the folder is back.
#[test]
fn a_chat_whose_folder_is_away_after_a_restart_is_there_and_goes_on_once_that_is_back() {
    let ms = person();
    let (folder, away) = (ms.dir.join("home/orbit"), ms.dir.join("away"));
    trust_in_records(&ms, &folder);
    let opened = ms.command(&["open", ms.dir.join("moonship").to_str().unwrap(), "chat", "--agent", "claude"]).current_dir(&folder).output().unwrap();
    assert!(opened.status.success(), "{opened:?}");
    let chat = String::from_utf8(opened.stdout).unwrap();
    let hello = r#"{"hello":1,"app":"test","last":40}"#;
    let (mut client, _) = Client::hello(&ms, chat.trim(), hello);
    send(&mut client, "hello");
    client.until(|l| l.contains("You said: hello"));
    drop(client);
    // What the Core heard is kept a moment later.
    std::thread::sleep(Duration::from_millis(1500));
    ms.reboot();
    std::fs::rename(&folder, &away).unwrap();
    let before = log(&ms);
    let back = ms.ok(&["restore"]);
    assert_eq!(back.lines().count(), 1, "{back}");
    let (mut client, said) = Client::hello(&ms, back.trim(), hello);
    assert!(said.iter().any(|line| line.contains("You said: hello")), "{said:?}");
    client.told(&said, |line| line.contains("is no longer there."));
    // A message meanwhile stays there with the reason, and nothing is started.
    client.sends("after all", "failed");
    let (_, said) = Client::hello(&ms, back.trim(), hello);
    assert!(said.iter().any(|line| line.contains("Claude Code did not start. Its folder is not there: ")), "{said:?}");
    assert_eq!(log(&ms), before);
    std::fs::rename(&away, &folder).unwrap();
    send(&mut client, "once more");
    client.until(|l| l.contains("You said: once more"));
    let (now, place) = (log(&ms), format!("\nin {}\n", folder.canonicalize().unwrap().display()));
    let went = now.strip_prefix(&before).unwrap();
    assert!(went.contains(" --resume ") && went.contains(&place) && went.matches("\nturn ").count() == 1, "{went}");
}

/// Unlike the case above where room returns before the crash, the sleeper's
/// only record still names the previous Keeper when the Core is killed.
#[cfg(target_os = "linux")]
#[test]
fn a_sleeper_outlives_a_crash_while_the_disk_is_still_full() {
    Disk::with("chat::survives::a_sleeper_outlives_a_crash_while_the_disk_is_still_full", |disk| {
        let ms = disk.person("linux");
        std::fs::write(ms.dir.join("home/own-folders"), "").unwrap();
        let claude = Claude::begins(&ms, &[]);
        claude.falls_asleep();
        restarted_on_a_full_disk(&ms, disk);
        let restored = ms.ok(&["restore"]);
        let id = restored.trim();
        assert_eq!(state(&ms, id)[0], "asleep");
        kill_the_engine(&ms);
        let after = ms.ok(&["layout"]);
        let again = ms.ok(&["restore"]);
        disk.make_room();
        assert_eq!(state(&ms, id)[0], "asleep", "layout {after:?}, restored again {again:?}, files {:?}", files(&ms));
    });
}

//! Agents asleep: the program of a quiet one ends with all it started, and its
//! Terminal, its last screen and its conversation stay; Return there, a message
//! or a command wakes it in the same conversation. Asked for as a shell, a
//! window and a phone ask, with stand-ins that speak as each agent's own
//! program does.
use super::*;
use std::os::unix::net::UnixStream;

/// Asks until there is an answer, as long as a busy computer may take, and says
/// what was seen last where none came.
#[track_caller]
fn until<T>(what: &str, mut ask: impl FnMut() -> Result<T, String>) -> T {
    let began = Instant::now();
    loop {
        match ask() {
            Ok(found) => return found,
            Err(seen) => assert!(began.elapsed() < Duration::from_secs(60), "waited in vain for {what}: {seen}"),
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn wanted(there: bool, seen: impl FnOnce() -> String) -> Result<(), String> {
    if there { Ok(()) } else { Err(seen()) }
}

/// A Moonship whose Claude Code is the stand-in of the chats.
fn person() -> Moonship {
    let ms = Moonship::with_agents();
    write_program(&ms.dir.join("bin/claude"), include_bytes!("../chat/claude.pl"));
    ms
}

/// What the stand-ins of Claude Code wrote down of themselves.
fn log(ms: &Moonship) -> Vec<String> {
    std::fs::read_to_string(ms.dir.join("home/claude.log")).unwrap_or_default().lines().map(str::to_owned).collect()
}

/// The words each of them was started with, in turn.
fn starts(ms: &Moonship) -> Vec<String> {
    log(ms).iter().filter_map(|line| line.strip_prefix("argv")).map(|words| words.trim().to_owned()).collect()
}

/// The Status, the program and the last words `moonship status` tells of
/// Terminal `id`.
fn state(ms: &Moonship, id: &str) -> [String; 3] {
    let status = ms.ok(&["status"]);
    let line = status.lines().find(|line| line.split('\t').next() == Some(id)).unwrap_or_default();
    let told: Vec<&str> = line.split('\t').collect();
    [1, 3, 4].map(|at| told.get(at).copied().unwrap_or_default().to_owned())
}

/// The files Moonship keeps of agents that sleep.
fn files(ms: &Moonship) -> Vec<String> {
    let mut all: Vec<String> = std::fs::read_dir(ms.dir.join("state/asleep")).into_iter().flatten().filter_map(|file| file.ok()?.file_name().into_string().ok()).collect();
    all.sort();
    all
}

/// A connection to the Core, as a window's or a phone's of any version.
struct Wire(UnixStream);

impl Wire {
    fn new(ms: &Moonship) -> Wire {
        let core = UnixStream::connect(ms.dir.join("run/core.sock")).unwrap();
        core.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        Wire(core)
    }

    /// Asks with a request of `tag` for Terminal `id`, and `more`.
    fn ask(&mut self, tag: u8, id: &str, more: &[u8]) -> (u8, Vec<u8>) {
        let mut frame = (5 + more.len() as u32).to_le_bytes().to_vec();
        frame.push(tag);
        frame.extend(id.parse::<u32>().unwrap().to_le_bytes());
        frame.extend(more);
        self.0.write_all(&frame).unwrap();
        read_frame(&mut self.0)
    }

    /// Asks the Core itself for one of the words of the Projects page: what
    /// it says, or why not.
    fn projects(&mut self, words: &[&str]) -> Result<String, String> {
        let many = words.len() as u32;
        let words: Vec<u8> = words.iter().flat_map(|word| [&(word.len() as u32).to_le_bytes(), word.as_bytes()].concat()).collect();
        let mut frame = (5 + words.len() as u32).to_le_bytes().to_vec();
        frame.push(56);
        frame.extend(many.to_le_bytes());
        frame.extend(words);
        self.0.write_all(&frame).unwrap();
        let (tag, said) = read_frame(&mut self.0);
        let said = String::from_utf8_lossy(&said[4..]).into_owned();
        if tag == 18 { Ok(said) } else { Err(said) }
    }

    /// Types `keys` into Terminal `id`.
    fn types(&mut self, id: &str, keys: &[u8]) -> u8 {
        self.ask(4, id, &[&(keys.len() as u32).to_le_bytes(), keys].concat()).0
    }
}

/// One Claude Code, in Terminal `id`.
struct Claude<'a> {
    ms: &'a Moonship,
    id: String,
    session: String,
    pid: String,
}

impl<'a> Claude<'a> {
    /// Opens one that was started with `words`, drew its field, answered a
    /// first message and rests.
    fn begins(ms: &'a Moonship, words: &[&str]) -> Claude<'a> {
        let before = log(ms).len();
        let id = ms.open(&[&["claude"], words].concat());
        let claude = Claude::found(ms, id, before);
        claude.settles();
        claude
    }

    /// The one that began in Terminal `id` after line `before` of the log.
    fn found(ms: &'a Moonship, id: String, before: usize) -> Claude<'a> {
        let [pid, session] = until("Claude Code in its Terminal", || {
            let log = log(ms);
            let told = |name: &str| log.get(before..)?.iter().rev().find_map(|line| line.strip_prefix(name)).map(str::to_owned);
            told("pid ").zip(told("interactive ")).map(|(pid, session)| [pid, session]).ok_or_else(|| log.join("\n"))
        });
        Claude { ms, id, session, pid }
    }

    /// Draws its field, answers a first message, and tells that it rests.
    fn settles(&self) {
        self.does("box", "boxed");
        self.says("the first words");
        self.does("status idle", "told");
        until("its Status", || wanted(state(self.ms, &self.id)[0] == "idle", || self.ms.ok(&["status"])));
    }

    fn types(&self, words: &str) {
        self.ms.ok(&["write", &self.id, words]);
    }

    fn screen(&self) -> String {
        self.ms.ok(&["read", &self.id])
    }

    /// Types a line for the stand-in, which shows `said` as it did that.
    #[track_caller]
    fn does(&self, line: &str, said: &str) {
        self.types(&format!("{line}\r"));
        until(said, || wanted(self.screen().contains(said), || self.screen()));
    }

    /// Its conversation, as it keeps that itself.
    fn record(&self) -> PathBuf {
        self.ms.dir.join(format!("home/.claude/projects/stand-in/{}.jsonl", self.session))
    }

    /// Types a message, and waits for the answer.
    #[track_caller]
    fn says(&self, words: &str) {
        self.types(&format!("{words}\r"));
        until("the answer", || {
            let record = std::fs::read_to_string(self.record()).unwrap_or_default();
            wanted(record.contains(&format!("Terminal answer to: {words}")), || format!("{record}\n{}", self.screen()))
        });
    }

    /// Has it start `command` in a shell, `apart` in a session of its own or
    /// in that of its Terminal: the shell, and what runs there.
    fn starts(&self, apart: &str, command: &str) -> [String; 2] {
        let all = || log(self.ms).iter().filter_map(|line| line.strip_prefix("runs ")).map(str::to_owned).collect::<Vec<_>>();
        let before = all().len();
        self.types(&format!("runs{apart} {command}; :\r"));
        until("the command", || {
            let shell = all().get(before).cloned().ok_or("no shell")?;
            let runs = Command::new("pgrep").args(["-P", &shell]).output().unwrap();
            let runs = String::from_utf8(runs.stdout).unwrap().trim().to_owned();
            if runs.is_empty() { Err(format!("nothing in {shell}")) } else { Ok([shell, runs]) }
        })
    }

    /// Asks for sleep as the command line does: whether it fell asleep, and
    /// what was said.
    fn sleep(&self, more: &[&str]) -> (bool, String) {
        let out = self.ms.run(&[&["sleep", self.id.as_str()], more].concat());
        (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    }

    #[track_caller]
    fn falls_asleep(&self) {
        let (slept, said) = self.sleep(&[]);
        assert!(slept && said.starts_with(&format!("Terminal {} is asleep.\n", self.id)), "{said}");
        assert_eq!(state(self.ms, &self.id)[0], "asleep");
    }

    /// Presses Return there, as any window or phone does, and waits until it is
    /// in its conversation again, for the `turn`th time started.
    #[track_caller]
    fn wakes(&mut self, turn: usize) {
        let before = log(self.ms).len();
        assert_eq!(Wire::new(self.ms).types(&self.id, b"\r"), 3);
        self.woke(turn, before);
    }

    /// Waits until it is, and the file of it as a sleeper gone.
    #[track_caller]
    fn woke(&mut self, turn: usize, before: usize) {
        let woken = Claude::found(self.ms, self.id.clone(), before);
        assert_eq!(woken.session, self.session);
        until("the agent back in its conversation", || wanted(state(self.ms, &self.id)[0] != "asleep" && files(self.ms).is_empty(), || format!("{:?} {:?}", state(self.ms, &self.id), files(self.ms))));
        assert_eq!(starts(self.ms).len(), turn);
        self.pid = woken.pid;
    }
}

#[test]
fn an_agent_put_to_sleep_ends_with_all_it_started_and_keeps_its_terminal() {
    let ms = person();
    let beside = ms.open(&["cat"]);
    let claude = Claude::begins(&ms, &[]);
    ms.ok(&["rename", &claude.id, "Fix the login"]);
    ms.ok(&["join", &claude.id, &beside, "right"]);
    // A server for its tools, and a command it left in the background.
    let below = [claude.starts("", "sleep 7171"), claude.starts(" apart", "sleep 7272")].concat();
    claude.does("status done", "told");
    let (layout, shown) = (ms.ok(&["layout"]), claude.screen());
    // What would end is named, and only the command, before it does.
    let (slept, said) = claude.sleep(&[]);
    assert!(!slept && said.contains("sleep is still running, and ends."), "{said}");
    assert!(still_running(&claude.pid) && below.iter().all(|pid| still_running(pid)));
    let (slept, said) = claude.sleep(&["--anyway"]);
    assert!(slept, "{said}");
    // Nothing of it is left behind.
    until("the end of all of it", || wanted(![&claude.pid].into_iter().chain(&below).any(|pid| still_running(pid)), || format!("{} {below:?}", claude.pid)));
    // Its number, its name, its place and its last screen are.
    assert_eq!(ms.ok(&["layout"]), format!("{layout}asleep {}\n", claude.id));
    assert_eq!(claude.screen(), shown);
    assert_eq!(state(&ms, &claude.id)[..2], ["asleep", "claude-code"]);
    assert_eq!(files(&ms).iter().filter(|file| file.ends_with(".screen") || file.ends_with(".sleeper")).count(), 2);
}

/// Return as each window and phone writes it, and what else a person does
/// there without meaning to wake it.
#[test]
fn a_look_a_click_another_key_a_command_and_a_wait_wake_nothing() {
    let ms = person();
    let mut claude = Claude::begins(&ms, &[]);
    claude.does("status done", "told");
    let shown = claude.screen();
    claude.falls_asleep();
    let mut watcher = ms.watch(&claude.id);
    let mut waits = ms.command(&["wait", &claude.id]).spawn().unwrap();
    // A window opens it, points and clicks there, and goes away again.
    let mut viewer = attach(&ms, &claude.id);
    let screen = read_screen(&mut viewer);
    assert!(screen.rows().join("\n").contains("answered"), "{:?}", screen.rows());
    let mut phone = Wire::new(&ms);
    let pointed: [&[u8]; 4] = [b"\x1b[<0;10;10M\x1b[<0;10;10m", b"\x1b[M !!", b"\x1b[I", b"\x1b[O"];
    let typed: [&[u8]; 7] = [b"x", b"\x1b[A", b"\x03", b"\x04", b"\x1b", b"\x1b[200~more words\r\x1b[201~", b"fix it\r"];
    for keys in pointed.into_iter().chain(typed) {
        assert_eq!(phone.types(&claude.id, keys), 3, "{keys:?}");
    }
    // What a command would type reaches nobody, and it hears so.
    let told = ms.run(&["write", &claude.id, "more words\r"]);
    assert!(!told.status.success());
    assert_eq!(String::from_utf8_lossy(&told.stderr), format!("moonship: Claude Code in Terminal {} is asleep: moonship wake {}.\n", claude.id, claude.id));
    ms.ok(&["agents"]);
    ms.ok(&["resize", &claude.id, "100", "30"]);
    ms.ok(&["focus", &claude.id]);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!((state(&ms, &claude.id)[0].as_str(), starts(&ms).len()), ("asleep", 1));
    assert!(claude.screen().contains("answered") && shown.contains("answered"));
    // Who waits for its program, or follows what it says, goes on.
    assert!(waits.try_wait().unwrap().is_none() && watcher.try_wait().unwrap().is_none());
    claude.wakes(2);
    claude.says("said after all");
    let said = std::fs::read_to_string(ms.dir.join("home/said")).unwrap();
    assert_eq!(said, "the first words\nsaid after all\n");
    assert!(waits.try_wait().unwrap().is_none());
    let _ = (watcher.kill(), watcher.wait());
    claude.types("/exit\r");
    assert_eq!(waits.wait().unwrap().code(), Some(0));
}

#[test]
fn a_second_return_starts_it_once_and_is_not_typed() {
    let ms = person();
    let mut claude = Claude::begins(&ms, &[]);
    for turn in 2..4 {
        claude.falls_asleep();
        let before = log(&ms).len();
        let (mut window, mut phone) = (Wire::new(&ms), Wire::new(&ms));
        // As a window writes it, then as one with the newer keyboard does.
        for keys in [&b"\r"[..], b"\r", b"\x1b[13u"] {
            assert_eq!((window.types(&claude.id, keys), phone.types(&claude.id, keys)), (3, 3));
        }
        ms.ok(&["wake", &claude.id]);
        claude.woke(turn, before);
        std::thread::sleep(Duration::from_millis(200));
        assert!(!log(&ms).iter().any(|line| line == "empty"), "{:#?}", log(&ms));
        claude.does("box", "boxed");
        claude.does("status idle", "told");
    }
    // One that is awake takes it as any program does.
    ms.ok(&["wake", &claude.id]);
    assert_eq!(starts(&ms).len(), 3);
    assert_eq!(Wire::new(&ms).types(&claude.id, b"\r"), 3);
    until("the empty line", || wanted(log(&ms).iter().any(|line| line == "empty"), || log(&ms).join("\n")));
}

#[test]
fn waking_waits_until_the_old_program_is_gone() {
    let ms = person();
    let mut claude = Claude::begins(&ms, &[]);
    std::fs::write(ms.dir.join("home/leaves-late"), "0.8").unwrap();
    claude.falls_asleep();
    assert!(still_running(&claude.pid));
    claude.wakes(2);
    let log = log(&ms);
    let at = |line: &str| log.iter().position(|told| told.starts_with(line)).unwrap_or_else(|| panic!("no {line} in {log:#?}"));
    assert!(at("left ") < at("argv --resume"), "{log:#?}");
}

#[test]
fn one_that_works_asks_or_is_stopped_is_not_put_to_sleep() {
    let ms = person();
    let claude = Claude::begins(&ms, &[]);
    let stays = |why: &str| {
        let said = (false, format!("Terminal {} stays awake. {why}\n", claude.id));
        assert_eq!(claude.sleep(&[]), said);
        // Not for who insists either: that is for what would be lost.
        assert_eq!(claude.sleep(&["--anyway"]), said);
        assert!(still_running(&claude.pid));
    };
    claude.does("status working", "told");
    stays("It is working.");
    claude.does("status blocked kind=permission", "told");
    stays("It asks you something.");
    claude.does("status error plan=goes-on,9999999999,", "told");
    stays("It goes on by itself later.");
    // What is typed to a shell can be stopped there.
    let shell = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&shell, at_prompt);
    let before = log(&ms).len();
    ms.ok(&["write", &shell, "claude\r"]);
    let stopped = Claude::found(&ms, shell, before);
    stopped.settles();
    stopped.types("\x1a");
    until("its stop", || wanted(state(&ms, &stopped.id)[2].starts_with("Stopped"), || ms.ok(&["status"])));
    assert_eq!(stopped.sleep(&["--anyway"]), (false, format!("Terminal {} stays awake. It is stopped with Ctrl-Z.\n", stopped.id)));
    // A shell, and a Terminal that is not there.
    let shell = ms.open(&["cat"]);
    for id in [shell.as_str(), "99"] {
        let out = ms.run(&["sleep", id]);
        assert_eq!(String::from_utf8_lossy(&out.stdout), format!("Terminal {id} stays awake. There is no agent in it that can sleep.\n"));
    }
    assert!(files(&ms).is_empty());
}

/// Claude Code told no Status before, and does not where something keeps it
/// from that.
#[test]
fn one_that_tells_no_status_is_not_ended_while_it_works() {
    let ms = person();
    let before = log(&ms).len();
    let id = ms.open(&["claude"]);
    let mut claude = Claude::found(&ms, id, before);
    claude.does("box", "boxed");
    claude.says("the first words");
    claude.does("works untold", "works untold");
    assert_eq!(state(&ms, &claude.id)[0], "");
    let said = (false, format!("Terminal {} stays awake. It is working.\n", claude.id));
    assert_eq!(claude.sleep(&[]), said);
    assert_eq!(claude.sleep(&["--anyway"]), said);
    let another = ms.open(&["cat"]);
    ms.ok(&["focus", &another]);
    assert_eq!(ms.ok(&["sleep", "--quiet"]), "No quiet agent here can be put to sleep.\n");
    // Of one that draws no field nobody can tell: it is left alone with the
    // others, and asked about by itself.
    let before = log(&ms).len();
    let plain = Claude::found(&ms, ms.open(&["claude"]), before);
    plain.says("the first words");
    let asks = format!("Terminal {} stays awake, or something would be lost:\n  Moonship cannot see whether something is typed there and not sent.\n", plain.id);
    assert_eq!(ms.ok(&["sleep", "--quiet"]), asks);
    assert_eq!(plain.sleep(&[]), (false, format!("{asks}With --anyway it is put to sleep all the same.\n")));
    // Nor is one whose screen moves, whatever stands there.
    plain.types("in 1 moves for 4\r");
    until("it to move", || wanted(plain.screen().contains("moves 2"), || plain.screen()));
    assert_eq!(plain.sleep(&["--anyway"]), (false, format!("Terminal {} stays awake. It has begun to work.\n", plain.id)));
    assert!([&claude, &plain].iter().all(|agent| still_running(&agent.pid)));
    claude.does("rests untold", "rests untold");
    claude.falls_asleep();
    claude.wakes(3);
}

#[test]
fn one_that_was_interrupted_or_failed_is() {
    let ms = person();
    let mut claude = Claude::begins(&ms, &[]);
    claude.does("status working", "told");
    claude.types("\x1b");
    until("its stop", || wanted(state(&ms, &claude.id)[0] == "idle", || ms.ok(&["status"])));
    claude.falls_asleep();
    claude.wakes(2);
    claude.does("box", "boxed");
    claude.does("status error", "told");
    claude.falls_asleep();
}

/// The time now, as an agent writes it into its record.
fn now() -> (String, u64) {
    let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let iso = Command::new("date").args(["-u", "+%Y-%m-%dT%H:%M:%S.999Z"]).output().unwrap();
    (String::from_utf8(iso.stdout).unwrap().trim().to_owned(), seconds * 1000)
}

#[test]
fn what_would_be_lost_is_asked_by_name_and_else_nothing() {
    let ms = person();
    // A word nobody here knows stands among those it was started with.
    let mut claude = Claude::begins(&ms, &["--moon", "--chrome", "fix the login"]);
    let lines = |of: &Claude, more: &[&str]| {
        let (slept, said) = of.sleep(more);
        assert!(!slept, "{said}");
        said.lines().filter_map(|line| line.strip_prefix("  ")).map(str::to_owned).collect::<Vec<_>>()
    };
    let word = "It comes back without “--moon”, which it was started with.";
    // The server for its tools is none of what it would lose.
    claude.starts("", "sleep 7171");
    assert_eq!(lines(&claude, &[]), [word]);
    // Words that were not sent, also those put aside.
    claude.types("half a thought");
    let typed = format!("What you typed in “Terminal {}” and did not send is lost.", claude.id);
    until("the words", || wanted(claude.screen().contains("❯ half a thought"), || claude.screen()));
    assert_eq!(lines(&claude, &[]), [&typed, word]);
    claude.types("\x13");
    until("the words put aside", || wanted(claude.screen().contains("draft stashed"), || claude.screen()));
    assert_eq!(lines(&claude, &[]), [&typed, word]);
    claude.types("\x13");
    until("the words again", || wanted(claude.screen().contains("❯ half a thought"), || claude.screen()));
    claude.types("\x15");
    // A command in the background, as it runs one and says so.
    claude.starts(" apart", "sleep 7272");
    assert_eq!(lines(&claude, &[]), ["sleep is still running, and ends.", word]);
    // A second, of which only its Status tells.
    claude.does("status working id=b1:title=bnBtIHJ1biBkZXY=", "told");
    claude.types("status working id=b2:title=bnBtIHJ1biB3YXRjaA==\r");
    claude.types("status idle\r");
    until("both", || {
        let said = lines(&claude, &[]);
        wanted(said == ["2 commands it started are still running, and end.", word], || format!("{said:?}"))
    });
    // A loop that sets its own pace.
    let (iso, at) = now();
    std::fs::create_dir_all(ms.dir.join("home/records")).unwrap();
    let wakes = format!(r#"{{"type":"user","uuid":"w1","timestamp":"{iso}","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"toolu_w","content":"set"}}]}},"toolUseResult":{{"scheduledFor":{}}}}}"#, at + 1_200_000);
    std::fs::write(ms.dir.join("home/records/loops.jsonl"), format!("{wakes}\n")).unwrap();
    std::fs::write(ms.dir.join("home/records/stops.jsonl"), format!(r#"{{"type":"assistant","uuid":"w2","timestamp":"{iso}","message":{{"role":"assistant","content":[{{"type":"tool_use","id":"toolu_x","name":"ScheduleWakeup","input":{{"stop":true}}}}]}}}}"#) + "\n").unwrap();
    claude.does("append loops", "appended");
    let its = "Its loop ends. Type /loop again once it is awake.";
    assert_eq!(lines(&claude, &[]), ["2 commands it started are still running, and end.", its, word]);
    // Who was told of all but one is asked for that one.
    let knowing = |kinds: &str| ms.ok(&["projects", "sleep", &claude.id, "knowing", kinds]);
    assert_eq!(knowing("runs,words").trim(), format!(r#"{{"slept":[],"asks":[{{"id":{},"lost":[{{"kind":"loop","names":[]}}]}}],"stays":[]}}"#, claude.id));
    claude.types("append stops\r");
    until("the loop's end", || {
        let told = knowing("words");
        wanted(told.contains(r#""kind":"runs""#) && !told.contains(r#""kind":"loop""#), || told)
    });
    assert!(still_running(&claude.pid));
    // With nothing to lose nothing is asked.
    let told = knowing("typed,runs,loop,words,unseen");
    assert!(told.contains(&format!(r#""slept":[{{"id":{},"freed":"#, claude.id)), "{told}");
    // It comes back with the word that is known, and its first message, which
    // it had, is never sent again.
    claude.wakes(2);
    assert_eq!(starts(&ms)[1], format!("--resume {} --chrome --effort medium", claude.session));
    assert_eq!(std::fs::read_to_string(ms.dir.join("home/said")).unwrap(), "the first words\n");
}

#[test]
fn what_was_typed_after_the_look_keeps_it_awake() {
    let ms = person();
    let claude = Claude::begins(&ms, &[]);
    // As who asks for it hands over what was looked at.
    let look = || Wire::new(&ms).projects(&["sleep-look", &claude.id]).unwrap().replacen('{', r#"{"words":[],"home":[],"programs":[],"#, 1);
    let sleeps = |looked: &str| Wire::new(&ms).projects(&["sleep-now", &claude.id, looked]);
    let began = Err("It has begun to work.".to_owned());
    let looked = look();
    claude.types("x");
    assert_eq!(sleeps(&looked), began);
    claude.types("\x15");
    let looked = look();
    claude.does("status working", "told");
    assert_eq!(sleeps(&looked), Err("Working".into()));
    claude.does("status idle", "told");
    assert_eq!(sleeps(&looked), began);
    // A message on its way into its field, which a chat holds others off for.
    let looked = look();
    let mut chat = Wire::new(&ms);
    let gate = |shut: u32| [claude.pid.parse::<u32>().unwrap().to_le_bytes(), shut.to_le_bytes()].concat();
    assert_eq!(chat.ask(70, &claude.id, &gate(1)).0, 3);
    assert_eq!(sleeps(&looked), began);
    assert_eq!(claude.sleep(&[]), (false, format!("Terminal {} stays awake. It has begun to work.\n", claude.id)));
    assert_eq!(chat.ask(70, &claude.id, &gate(0)).0, 3);
    assert!(files(&ms).is_empty() && still_running(&claude.pid), "{:?}", files(&ms));
    claude.falls_asleep();
}

#[test]
fn several_at_once_lose_nothing_and_say_who_stays() {
    let ms = person();
    let all: Vec<Claude> = (0..5).map(|_| Claude::begins(&ms, &[])).collect();
    let [quiet, typed, works, front, last] = all.as_slice() else { unreachable!() };
    ms.open(&["cat"]);
    typed.types("half a thought");
    until("the words", || wanted(typed.screen().contains("❯ half a thought"), || typed.screen()));
    works.does("status working", "told");
    ms.ok(&["focus", &front.id]);
    let lost = format!("Terminal {} stays awake, or something would be lost:\n  What you typed in “Terminal {}” and did not send is lost.\n", typed.id, typed.id);
    let said = ms.ok(&["sleep", "--quiet"]);
    let asleep: String = [quiet, last].iter().map(|agent| format!("Terminal {} is asleep.\n", agent.id)).collect();
    assert!(said.starts_with(&asleep) && said.ends_with(&lost) && !said.contains("cannot sleep"), "{said}");
    assert_eq!(all.iter().map(|agent| state(&ms, &agent.id)[0].clone()).collect::<Vec<_>>(), ["asleep", "idle", "working", "idle", "asleep"]);
    // By name each is told of, those that sleep already as sleeping.
    let named: Vec<&str> = std::iter::once("sleep").chain(all.iter().map(|agent| agent.id.as_str())).collect();
    let out = ms.run(&named);
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(!out.status.success() && said.contains(&format!("Terminal {} is asleep.\n", front.id)) && said.contains(&format!("Terminal {} stays awake. It is working.\n", works.id)) && said.contains(&lost), "{said}");
    // All of them wake at one word, each in its own conversation.
    let before = log(&ms).len();
    let named: Vec<&str> = std::iter::once("wake").chain(all.iter().map(|agent| agent.id.as_str())).collect();
    ms.ok(&named);
    until("the three", || wanted(files(&ms).is_empty() && starts(&ms).len() == 8, || format!("{:?} {:#?}", files(&ms), starts(&ms))));
    let mut back: Vec<String> = log(&ms)[before..].iter().filter_map(|line| line.strip_prefix("interactive ")).map(str::to_owned).collect();
    let mut slept = [quiet, front, last].map(|agent| agent.session.clone());
    back.sort();
    slept.sort();
    assert_eq!(back, slept);
}

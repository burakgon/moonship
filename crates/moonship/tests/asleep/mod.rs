//! Agents asleep: the program of a quiet one ends with all it started, and its
//! Terminal, its last screen and its conversation stay; Return there, a message
//! or a command wakes it in the same conversation. Asked for as a shell, a
//! window and a phone ask, with stand-ins that speak as each agent's own
//! program does.
use super::*;

mod rights;

use std::os::unix::net::UnixStream;
use std::sync::atomic::AtomicBool;

#[cfg(target_os = "linux")]
mod drive;

/// Asks until there is an answer, as long as a busy computer may take, and says
/// what was seen last where none came.
#[track_caller]
fn until<T>(what: &str, mut ask: impl FnMut() -> Result<T, String>) -> T {
    let deadline = patience();
    loop {
        let began = Instant::now();
        match ask() {
            Ok(found) => return found,
            Err(seen) => assert!(Instant::now() < deadline, "waited in vain for {what}: {seen}"),
        }
        rest(began);
    }
}

fn wanted(there: bool, seen: impl FnOnce() -> String) -> Result<(), String> {
    if there { Ok(()) } else { Err(seen()) }
}

/// A Moonship whose Claude Code is the stand-in of the chats, and keeps its
/// conversations where Claude Code does.
pub fn person() -> Moonship {
    let ms = Moonship::with_agents();
    write_program(&ms.dir.join("bin/claude"), crate::telling(&ms, include_str!("../chat/claude.pl")).as_bytes());
    std::fs::create_dir_all(ms.dir.join("home")).unwrap();
    std::fs::write(ms.dir.join("home/own-folders"), "").unwrap();
    ms
}

/// What the stand-ins of Claude Code wrote down of themselves.
fn log(ms: &Moonship) -> Vec<String> {
    std::fs::read_to_string(ms.dir.join("home/claude.log")).unwrap_or_default().lines().map(str::to_owned).collect()
}

/// The words each of them was started with, in turn.
pub fn starts(ms: &Moonship) -> Vec<String> {
    log(ms).iter().filter_map(|line| line.strip_prefix("argv")).map(|words| words.trim().to_owned()).collect()
}

/// The Status, the program and the last words `moonship status` tells of
/// Terminal `id`.
pub fn state(ms: &Moonship, id: &str) -> [String; 3] {
    let status = ms.ok(&["status"]);
    let line = status.lines().find(|line| line.split('\t').next() == Some(id)).unwrap_or_default();
    let told: Vec<&str> = line.split('\t').collect();
    [1, 3, 4].map(|at| told.get(at).copied().unwrap_or_default().to_owned())
}

/// The files Moonship keeps of agents that sleep.
pub fn files(ms: &Moonship) -> Vec<String> {
    let mut all: Vec<String> = std::fs::read_dir(ms.dir.join("state/asleep")).into_iter().flatten().filter_map(|file| file.ok()?.file_name().into_string().ok()).collect();
    all.sort();
    all
}

/// Whether the agent in Terminal `id` has a record among them, as one has that
/// sleeps or is not yet back in its conversation.
fn has_record(ms: &Moonship, id: &str) -> bool {
    let of_it = format!("\"terminal\":{id},");
    files(ms).iter().filter(|file| file.ends_with(".sleeper")).any(|file| std::fs::read_to_string(ms.dir.join("state/asleep").join(file)).unwrap_or_default().contains(&of_it))
}

/// A connection to the Core, as a window's or a phone's of any version.
pub(super) struct Wire(UnixStream);

impl Wire {
    pub(super) fn new(ms: &Moonship) -> Wire {
        let core = UnixStream::connect(ms.dir.join("run/core.sock")).unwrap();
        core.set_read_timeout(Some(PATIENCE)).unwrap();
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
    pub(super) fn projects(&mut self, words: &[&str]) -> Result<String, String> {
        self.0.write_all(&Wire::of_projects(words)).unwrap();
        self.said()
    }

    fn of_projects(words: &[&str]) -> Vec<u8> {
        let many = words.len() as u32;
        let words: Vec<u8> = words.iter().flat_map(|word| [&(word.len() as u32).to_le_bytes(), word.as_bytes()].concat()).collect();
        let mut frame = (5 + words.len() as u32).to_le_bytes().to_vec();
        frame.push(56);
        frame.extend(many.to_le_bytes());
        frame.extend(words);
        frame
    }

    /// What it says to that, or why not.
    fn said(&mut self) -> Result<String, String> {
        let (tag, said) = read_frame(&mut self.0);
        let said = String::from_utf8_lossy(&said[4..]).into_owned();
        if tag == 18 { Ok(said) } else { Err(said) }
    }

    /// What a chat that follows the agent in Terminal `id` is told of it, or
    /// why there is nothing to follow.
    fn talk(&mut self, id: &str) -> Result<Talk, String> {
        self.0.write_all(&Wire::of_talk(id)).unwrap();
        self.stands()
    }

    fn of_talk(id: &str) -> Vec<u8> {
        [&[5, 0, 0, 0, 61], id.parse::<u32>().unwrap().to_le_bytes().as_slice()].concat()
    }

    /// What is told to that.
    fn stands(&mut self) -> Result<Talk, String> {
        let (tag, body) = read_frame(&mut self.0);
        let mut told = Words(&body);
        if tag != 26 {
            return Err(told.words());
        }
        let (session, _folder, pid) = (told.words(), told.words(), told.number());
        Ok(Talk { session, pid, status: told.words(), kept: told.words(), why: told.words() })
    }

    /// Follows the list, as every window and phone does.
    fn follows(ms: &Moonship) -> Wire {
        let mut list = Wire::new(ms);
        list.0.write_all(&[1, 0, 0, 0, 19]).unwrap();
        list
    }

    /// All that the list told of Terminal `id` since this was asked last, in
    /// turn.
    fn told_of(&mut self, id: &str) -> Vec<Facts> {
        self.0.write_all(&Wire::of_talk(id)).unwrap();
        let mut all = Vec::new();
        loop {
            let (tag, body) = read_frame(&mut self.0);
            let mut told = Words(&body);
            match tag {
                14 if told.number().to_string() == id => {
                    let (_title, program, exited, sleep) = (told.words(), told.words(), told.number(), told.number());
                    assert_eq!(exited, 0, "it is told as ended");
                    let (status, says, app) = (told.words(), told.words(), told.words());
                    assert!(app.starts_with("claude") || program == "claude", "it has no name: {program:?} {app:?}");
                    all.push(Facts { status, message: told.words(), sleep, says });
                }
                // The answer to what was asked comes after all of it.
                4 | 26 => return all,
                _ => {}
            }
        }
    }

    /// What is asked before Terminal `id` closes: the program in front there,
    /// and whether its work would end.
    fn runs(&mut self, id: &str) -> (String, bool) {
        let (tag, body) = self.ask(22, id, &[]);
        assert_eq!(tag, 15);
        let mut told = Words(&body);
        (told.words(), told.number() != 0)
    }

    /// Types `keys` into Terminal `id`.
    fn types(&mut self, id: &str, keys: &[u8]) -> u8 {
        self.ask(4, id, &[&(keys.len() as u32).to_le_bytes(), keys].concat()).0
    }

    /// Writes `words` into Terminal `id`: why nobody has them.
    fn refused(&mut self, id: &str, words: &[u8]) -> String {
        let (tag, why) = self.ask(4, id, &[&(words.len() as u32).to_le_bytes(), words].concat());
        assert_ne!(tag, 3, "taken: {:?}", String::from_utf8_lossy(words));
        Words(&why).words()
    }
}

/// The fields of an answer, in turn.
struct Words<'a>(&'a [u8]);

impl Words<'_> {
    fn number(&mut self) -> u32 {
        let (number, rest) = self.0.split_at(4);
        self.0 = rest;
        u32::from_le_bytes(number.try_into().unwrap())
    }

    fn words(&mut self) -> String {
        let long = self.number() as usize;
        let (words, rest) = self.0.split_at(long);
        self.0 = rest;
        String::from_utf8(words.to_vec()).unwrap()
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Talk {
    session: String,
    pid: u32,
    status: String,
    /// The file its conversation is kept in while it sleeps.
    kept: String,
    why: String,
}

#[derive(Debug, PartialEq)]
struct Facts {
    status: String,
    message: String,
    /// 1 it can, 2 it is asleep, 3 it wakes, 4 it did not, 5 not now.
    sleep: u32,
    says: String,
}

/// One Claude Code, in Terminal `id`.
pub struct Claude<'a> {
    ms: &'a Moonship,
    pub id: String,
    pub session: String,
    pub pid: String,
}

impl<'a> Claude<'a> {
    /// Opens one that was started with `words`, drew its field, answered a
    /// first message and rests.
    pub fn begins(ms: &'a Moonship, words: &[&str]) -> Claude<'a> {
        Claude::opened(ms, &mut ms.command(&[&["open", "--", "claude"], words].concat()))
    }

    /// The same, as `command` opens it.
    fn opened(ms: &'a Moonship, command: &mut Command) -> Claude<'a> {
        let before = log(ms).len();
        let out = started::started(|| command.output()).unwrap();
        assert!(out.status.success(), "{out:?}");
        let claude = Claude::found(ms, String::from_utf8(out.stdout).unwrap().trim().to_owned(), before);
        claude.settles();
        claude
    }

    /// The same, as a person types `line` to a shell of theirs.
    fn typed(ms: &'a Moonship, line: &str) -> Claude<'a> {
        let shell = ms.open(&["sh", "-i"]);
        ms.wait_for_screen(&shell, at_prompt);
        let before = log(ms).len();
        ms.ok(&["write", &shell, &format!("{line}\r")]);
        let claude = Claude::found(ms, shell, before);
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
        until("its Status and its name", || wanted(state(self.ms, &self.id)[..2] == ["idle", "claude-code"], || self.ms.ok(&["status"])));
    }

    fn types(&self, words: &str) {
        self.ms.ok(&["write", &self.id, words]);
    }

    pub fn screen(&self) -> String {
        self.ms.ok(&["read", &self.id])
    }

    /// Types a line for the stand-in, which shows `said` once it did that.
    /// An older `said` may stand there still, and the line come in letter by
    /// letter: it did it once its field, where it has one, has nothing of the
    /// line and something new stands over that.
    #[track_caller]
    fn does(&self, line: &str, said: &str) {
        let over = |screen: &str| {
            let rows: Vec<_> = screen.lines().collect();
            rows[..rows.iter().rposition(|row| row.starts_with('❯')).unwrap_or(rows.len())].join("\n")
        };
        let typed = |row: &str| row.strip_prefix('❯').map(str::trim).is_some_and(|typed| !typed.is_empty() && line.starts_with(typed));
        let before = over(&self.screen());
        self.types(&format!("{line}\r"));
        until(said, || {
            let screen = self.screen();
            wanted(screen.contains(said) && over(&screen) != before && !screen.lines().any(typed), || screen)
        });
    }

    /// Its conversation, as it keeps that itself, in whichever home.
    fn record(&self) -> PathBuf {
        let homes = ["home/.claude", "home/other", "homes/work"].map(|home| self.ms.dir.join(home).join("projects"));
        let folders = homes.iter().flat_map(|home| std::fs::read_dir(home).into_iter().flatten().flatten());
        let name = format!("{}.jsonl", self.session);
        folders.map(|folder| folder.path().join(&name)).find(|record| record.exists()).unwrap_or_else(|| name.into())
    }

    /// What the list tells of it.
    fn facts(&self) -> Facts {
        let mut list = Wire::follows(self.ms);
        loop {
            if let Some(now) = list.told_of(&self.id).pop() {
                return now;
            }
        }
    }

    /// Waits until the list tells this of it.
    #[track_caller]
    fn tells(&self, status: &str, message: &str, sleep: u32, says: &str) {
        let wants = Facts { status: status.into(), message: message.into(), sleep, says: says.into() };
        until(message, || { let told = self.facts(); wanted(told == wants, || format!("{told:?}")) });
    }

    /// As it stands after it woke: it draws its field and rests, and the list
    /// has its name again.
    pub fn rests(&self) {
        self.does("box", "boxed");
        self.does("status idle", "told");
        until("its name", || wanted(state(self.ms, &self.id)[1] == "claude-code", || self.ms.ok(&["status"])));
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
    pub fn sleep(&self, more: &[&str]) -> (bool, String) {
        let out = self.ms.run(&[&["sleep", self.id.as_str()], more].concat());
        (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    }

    #[track_caller]
    pub fn falls_asleep(&self) {
        let (slept, said) = self.sleep(&[]);
        assert!(slept && said.starts_with(&format!("Terminal {} is asleep.\n", self.id)), "{said}");
        assert_eq!(state(self.ms, &self.id)[0], "asleep");
    }

    /// Presses Return there, as any window or phone does, and waits until it is
    /// in its conversation again, for the `turn`th time started.
    #[track_caller]
    pub fn wakes(&mut self, turn: usize) {
        let before = log(self.ms).len();
        assert_eq!(Wire::new(self.ms).types(&self.id, b"\r"), 3);
        self.woke(turn, before);
    }

    /// Waits until it is, and its record as of a sleeper gone.
    #[track_caller]
    fn woke(&mut self, turn: usize, before: usize) {
        let woken = Claude::found(self.ms, self.id.clone(), before);
        assert_eq!(woken.session, self.session);
        until("the agent back in its conversation", || wanted(state(self.ms, &self.id)[0] != "asleep" && !has_record(self.ms, &self.id), || format!("{:?} {:?}", state(self.ms, &self.id), files(self.ms))));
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

/// It wakes in front of its shell again, under an sh that waits for it, and is
/// known there by its name and asked about before its tab closes. As it ends
/// it takes both along.
#[test]
fn one_typed_to_a_shell_has_its_name_and_its_work_after_it_woke_and_takes_them_along() {
    let ms = person();
    let mut claude = Claude::typed(&ms, "claude");
    claude.falls_asleep();
    // No name is missing in any of what the list tells meanwhile.
    let mut list = Wire::follows(&ms);
    list.told_of(&claude.id);
    claude.wakes(2);
    claude.tells("", "", 1, "");
    claude.does("status working", "told");
    claude.tells("working", "", 5, "Working");
    list.told_of(&claude.id);
    let (name, busy) = Wire::new(&ms).runs(&claude.id);
    // The kernel of a Mac calls a script by its interpreter.
    assert!(busy && (name == "claude" || cfg!(target_os = "macos")), "{name:?} {busy}");
    claude.types("/exit\r");
    is_a_shell(&ms, &claude.id);
}

/// Waits until the list tells of Terminal `id` as of a shell at its prompt.
fn is_a_shell(ms: &Moonship, id: &str) {
    until("the shell alone", || {
        let line = facts_line(ms, id);
        let told: Vec<&str> = line.split('\t').collect();
        wanted([told[2], told[4], told[6]] == ["sh", "-", "-"], || line.clone())
    });
    // What is asked before it closes looks for itself, and may see the agent
    // end a moment longer.
    until("nothing that would end", || { let told = Wire::new(ms).runs(id); wanted(!told.1, || format!("{told:?}")) });
}

/// A chat rests by itself. It is no agent to put to sleep, however it was
/// opened: typed to a shell, or back after a restart of the computer.
#[test]
fn a_chat_is_not_offered_where_a_shell_follows_it_either() {
    let ms = person();
    chat::trust_in_records(&ms, &ms.dir.join("folder"));
    let answers = |id: &str, words: &str| {
        until("the chat", || { let out = ms.run(&["chat", "send", id, words]); wanted(out.status.success(), || format!("{out:?}\n{}", ms.ok(&["read", id]))) });
        until("its answer", || { let told = state(&ms, id); wanted(["idle", "done"].contains(&told[0].as_str()), || format!("{told:?}")) });
        let mut list = Wire::follows(&ms);
        let told = until("its row", || list.told_of(id).pop().ok_or_else(String::new));
        assert_eq!((told.sleep, told.says.as_str()), (0, ""), "{told:?}");
        let out = ms.run(&["sleep", id]);
        assert!(!out.status.success(), "{out:?}");
    };
    let typed = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&typed, at_prompt);
    ms.ok(&["write", &typed, &format!("'{}' chat --agent claude\r", ms.dir.join("moonship").display())]);
    answers(&typed, "before the restart");
    ms.reboot();
    let back = ms.ok(&["restore"]).trim().to_owned();
    answers(&back, "after the restart");
}

/// Codex and Antigravity tell no Status before their next message: asleep and
/// awake again, and asleep again without a word said to it in between.
#[test]
fn one_that_tells_nothing_before_its_next_message_sleeps_again_as_soon_as_it_woke() {
    let ms = Moonship::with_agents();
    let id = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&id, at_prompt);
    ms.ok(&["write", &id, &format!("codex resume {CONVERSATION}\r")]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.starts_with("reported")));
    for turn in 1..=2 {
        until("its sleep", || { let out = ms.run(&["sleep", &id, "--anyway"]); wanted(out.status.success(), || format!("{turn}: {out:?}")) });
        assert_eq!(state(&ms, &id)[..2], ["asleep", "codex"]);
        assert_eq!(Wire::new(&ms).types(&id, b"\r"), 3);
        until("its record gone", || wanted(files(&ms).is_empty(), || format!("{turn}: {:?}", files(&ms))));
        let line = facts_line(&ms, &id);
        assert_eq!(line.split('\t').nth(6), Some("codex"), "{turn}: {line}");
    }
    ms.ok(&["write", &id, "bye\r"]);
    ms.wait_for_screen(&id, at_prompt);
    is_a_shell(&ms, &id);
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
    let typed: [&[u8]; 5] = [b"\x1b[A", b"\x03", b"\x04", b"\x1b", b"\x7f"];
    for keys in pointed.into_iter().chain(typed) {
        assert_eq!(phone.types(&claude.id, keys), 3, "{keys:?}");
    }
    // Words are not lost without a word: a phone has them in its field again.
    for words in [&b"x"[..], b"\x1b[200~more words\r\x1b[201~", b"fix it\r"] {
        assert_eq!(phone.refused(&claude.id, words), "Asleep · Press Return to wake it");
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

/// `moonship attach` says why nobody has what was typed there, and goes on:
/// were it to end, the next words were typed to the shell it runs in.
#[test]
fn an_attach_goes_on_over_an_agent_asleep_and_says_that_it_took_no_words() {
    let ms = person();
    let mut claude = Claude::begins(&ms, &[]);
    claude.falls_asleep();
    let moonship = ms.dir.join("moonship");
    let viewer = ms.open(&[moonship.to_str().unwrap(), "attach", &claude.id]);
    ms.wait_for_screen(&viewer, |rows| rows.iter().any(|row| row.contains("answered")));
    ms.ok(&["write", &viewer, "fix it"]);
    let first = " Asleep · Press Return to wake it  |  Ctrl-\\ detaches";
    ms.wait_for_screen(&viewer, |rows| rows[0] == first && rows.iter().any(|row| row.contains("answered")));
    let before = log(&ms).len();
    ms.ok(&["write", &viewer, "\r"]);
    claude.woke(2, before);
    ms.wait_for_screen(&viewer, |rows| rows[0] != first);
    ms.ok(&["write", &viewer, "said after all\r"]);
    let said = || std::fs::read_to_string(ms.dir.join("home/said")).unwrap();
    until("the answer", || wanted(said() == "the first words\nsaid after all\n", || format!("{:?}\n{}", said(), claude.screen())));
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
        claude.rests();
    }
    // One that is awake takes it as any program does.
    ms.ok(&["wake", &claude.id]);
    assert_eq!(starts(&ms).len(), 3);
    assert_eq!(Wire::new(&ms).types(&claude.id, b"\r"), 3);
    until("the empty line", || wanted(log(&ms).iter().any(|line| line == "empty"), || log(&ms).join("\n")));
}

/// A press in a window and one on a phone, or two windows: each hears that it
/// sleeps, and the files are of one sleeper.
#[test]
fn who_puts_it_to_sleep_as_another_does_hears_that_it_sleeps() {
    let ms = person();
    let mut claude = Claude::begins(&ms, &[]);
    for turn in 2..5 {
        let said = std::thread::scope(|scope| [(); 3].map(|()| scope.spawn(|| claude.sleep(&[]))).map(|press| press.join().unwrap()));
        assert!(said.iter().all(|(slept, said)| *slept && said.starts_with(&format!("Terminal {} is asleep.\n", claude.id))), "{said:?}");
        until("what the others kept to be gone", || wanted(files(&ms).len() == 3, || format!("{:?}", files(&ms))));
        claude.wakes(turn);
        claude.rests();
    }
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
    // An older answer of its may still stand there.
    let tells = |status: &str, word: &str| {
        claude.does(status, "told");
        until(status, || wanted(state(&ms, &claude.id)[0] == word, || ms.ok(&["status"])));
    };
    tells("status working", "working");
    stays("It is working.");
    tells("status blocked kind=permission", "blocked");
    stays("It asks you something.");
    tells("status error plan=goes-on,9999999999,", "error");
    stays("It goes on by itself later.");
    // What is typed to a shell can be stopped there.
    let stopped = Claude::typed(&ms, "claude");
    stopped.types("\x1a");
    until("its stop", || wanted(state(&ms, &stopped.id)[2].starts_with("Stopped"), || ms.ok(&["status"])));
    assert_eq!(stopped.sleep(&["--anyway"]), (false, format!("Terminal {} stays awake. It is stopped with Ctrl-Z.\n", stopped.id)));
    // It could not be started again where it was.
    let (orbit, away) = (ms.dir.join("home/orbit"), ms.dir.join("away"));
    std::fs::create_dir_all(&orbit).unwrap();
    let there = Claude::opened(&ms, ms.command(&["open", "--", "claude"]).current_dir(&orbit));
    std::fs::rename(&orbit, &away).unwrap();
    assert_eq!(there.sleep(&["--anyway"]), (false, format!("Terminal {} stays awake. Its folder is no longer there.\n", there.id)));
    std::fs::rename(&away, &orbit).unwrap();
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
    let mut list = Wire::follows(&ms);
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
    let asks = format!(
        "Terminal {} stays awake, because something would be lost:\n  Moonship cannot see whether something is typed there and not sent.\n  Moonship cannot see how it is set now. It comes back as it was started, and asks before it acts.\n",
        plain.id
    );
    assert_eq!(ms.ok(&["sleep", "--quiet"]), asks);
    assert_eq!(plain.sleep(&[]), (false, format!("{asks}With --anyway it is put to sleep all the same.\n")));
    // Nor is one whose screen moves, whatever stands there.
    plain.types("in 1 moves for 8\r");
    until("it to move", || wanted(plain.screen().contains("moves 2"), || plain.screen()));
    assert_eq!(plain.sleep(&["--anyway"]), (false, format!("Terminal {} stays awake. It is working.\n", plain.id)));
    assert!([&claude, &plain].iter().all(|agent| still_running(&agent.pid)));
    // No window or phone saw it asleep for a moment meanwhile.
    for agent in [&claude, &plain] {
        let told = list.told_of(&agent.id);
        assert!(told.iter().all(|told| told.sleep == 1 && told.message.is_empty()), "{told:?}");
    }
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
    // A task for a set time, until it is cancelled.
    let (iso, at) = now();
    std::fs::create_dir_all(ms.dir.join("home/records")).unwrap();
    let tells = |name: &str, result: &str| {
        let row = format!(r#"{{"type":"user","uuid":"{name}","timestamp":"{iso}","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"toolu_{name}","content":"told"}}]}},"toolUseResult":{result}}}"#);
        std::fs::write(ms.dir.join(format!("home/records/{name}.jsonl")), row + "\n").unwrap();
    };
    tells("sets", r#"{"id":"3832db5f","humanSchedule":"Every hour","recurring":true,"durable":false,"nextFireAt":1,"maxAgeMs":2592000000}"#);
    tells("cancels", r#"{"id":"3832db5f"}"#);
    claude.does("append sets", "appended");
    let later = "Its task for later does not run while it sleeps.";
    assert_eq!(lines(&claude, &[]), ["2 commands it started are still running, and end.", later, word]);
    claude.does("append cancels", "appended");
    assert_eq!(lines(&claude, &[]), ["2 commands it started are still running, and end.", word]);
    // A loop that sets its own pace.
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
    assert_eq!(starts(&ms)[1], format!("--resume {} --chrome --effort medium --permission-mode default", claude.session));
    assert_eq!(std::fs::read_to_string(ms.dir.join("home/said")).unwrap(), "the first words\n");
}

#[test]
fn what_was_typed_after_the_look_keeps_it_awake() {
    let ms = person();
    // A gate that stays shut until this test has looked.
    let claude = Claude::opened(&ms, ms.command(&["open", "--", "claude"]).env("MOONSHIP_GATE_SIGN_MS", "60000"));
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
    // Its words stand on the screen before the Core has told of its Status.
    until("its Status", || wanted(state(&ms, &claude.id)[0] == "working", || ms.ok(&["status"])));
    assert_eq!(sleeps(&looked), Err("Working".into()));
    claude.does("status idle", "told");
    // What it told of its work before stands on the screen, too.
    until("its Status", || wanted(state(&ms, &claude.id)[0] == "idle", || ms.ok(&["status"])));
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

/// One that hears no Stop is at work, and stays awake for everybody but the
/// person who has it ended so: it goes as it is, and wakes in its conversation.
#[test]
fn one_at_work_is_ended_as_it_is_only_where_that_is_asked_for() {
    let ms = person();
    let mut claude = Claude::begins(&ms, &[]);
    claude.does("status working", "told");
    until("its Status", || wanted(state(&ms, &claude.id)[0] == "working", || ms.ok(&["status"])));
    let asks = |words: &[&str]| Wire::new(&ms).projects(&[&[words[0], claude.id.as_str()], &words[1..]].concat());
    assert_eq!(asks(&["sleep-look"]).unwrap(), r#"{"why":"Working"}"#);
    let look = asks(&["sleep-look", "hard"]).unwrap();
    assert!(!look.contains(r#""why""#), "{look}");
    // As who asks for it hands over what was looked at, with its program.
    let started = look.split_once(r#""started":"#).unwrap().1.split(',').next().unwrap();
    let looked = look.replacen('{', &format!(r#"{{"words":[],"home":[],"programs":[[{},{started}]],"#, claude.pid), 1);
    assert_eq!(asks(&["sleep-now", &looked]), Err("Working".into()));
    // Another program than the one that was looked at.
    assert_eq!(asks(&["sleep-hard", &looked.replacen(&format!(r#""started":{started}"#), r#""started":1"#, 1)]), Err("It has begun to work.".into()));
    assert!(files(&ms).is_empty() && still_running(&claude.pid), "{:?}", files(&ms));
    assert_eq!(asks(&["sleep-hard", &looked]), Ok(String::new()));
    until("its sleep", || wanted(state(&ms, &claude.id)[0] == "asleep", || ms.ok(&["status"])));
    claude.wakes(2);
    assert!(starts(&ms)[1].starts_with(&format!("--resume {}", claude.session)), "{:?}", starts(&ms));
}

/// What a person typed right before is asked about also where its program is
/// slow to show it: the screen looked at has nothing of it yet.
#[test]
fn what_was_typed_right_before_is_asked_about_though_it_shows_late() {
    let ms = person();
    let claude = Claude::begins(&ms, &[]);
    let late = ms.dir.join("home/draws-late");
    std::fs::write(&late, "0.25").unwrap();
    claude.types("x");
    let (slept, said) = claude.sleep(&[]);
    assert!(!slept && said.contains(" and did not send is lost."), "{said}");
    assert!(files(&ms).is_empty() && still_running(&claude.pid), "{:?}", files(&ms));
    std::fs::remove_file(&late).unwrap();
    claude.types("\x15");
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
    let lost = format!("Terminal {} stays awake, because something would be lost:\n  What you typed in “Terminal {}” and did not send is lost.\n", typed.id, typed.id);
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
    // Each says in which conversation it is some time after it was started.
    let back = || -> Vec<String> { log(&ms)[before..].iter().filter_map(|line| line.strip_prefix("interactive ")).map(str::to_owned).collect() };
    until("the three", || wanted(files(&ms).is_empty() && starts(&ms).len() == 8 && back().len() == 3, || format!("{:?} {:#?} {:?}", files(&ms), starts(&ms), back())));
    let mut back = back();
    let mut slept = [quiet, front, last].map(|agent| agent.session.clone());
    back.sort();
    slept.sort();
    assert_eq!(back, slept);
}

/// Notes where Claude Code runs and as whom, then is the stand-in.
const AS_WHOM: &str = r#"#!/bin/sh
printf 'in %s home=%s note=%s profile=%s\n' "$(basename "$(pwd -P)")" "${CLAUDE_CONFIG_DIR-none}" "${NOTE-none}" "${MOONSHIP_PROFILE-none}" >> "$HOME/ran"
exec /usr/bin/perl "${0%/*}/../claude.pl" "$@"
"#;

/// That program, by a perl of whose variables a Mac tells, too.
fn as_whom(ms: &Moonship) -> String {
    AS_WHOM.replace("/usr/bin/perl", &format!("'{}'", crate::telling_perl(ms)))
}

/// The same person, of whose Claude Code is told where and as whom it runs, in
/// a folder of theirs, `orbit`, and whose shell has it keep its own elsewhere.
fn person_of_several() -> Moonship {
    let ms = person();
    std::fs::rename(ms.dir.join("bin/claude"), ms.dir.join("claude.pl")).unwrap();
    write_program(&ms.dir.join("bin/claude"), as_whom(&ms).as_bytes());
    write_program(&ms.dir.join("shell/sh"), b"#!/bin/sh\nexport CLAUDE_CONFIG_DIR=\"$HOME/of-the-shell\"\nBASH_SILENCE_DEPRECATION_WARNING=1 exec /bin/bash --noprofile --norc \"$@\"\n");
    std::fs::create_dir_all(ms.dir.join("home/orbit")).unwrap();
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    works_at(&ms, "homes/work");
    ms
}

/// Their other account, Work, with its own folder `home`.
fn works_at(ms: &Moonship, home: &str) {
    std::fs::write(ms.dir.join("config/profiles"), format!("[claude@work]\nname = Work\nhome = {}\narguments = --add-dir /a\nenvironment = NOTE=work\n", ms.dir.join(home).display())).unwrap();
}

fn ran(ms: &Moonship) -> Vec<String> {
    std::fs::read_to_string(ms.dir.join("home/ran")).unwrap_or_default().lines().map(str::to_owned).collect()
}

#[test]
fn return_wakes_it_in_the_same_conversation_profile_folder_and_words() {
    let ms = person_of_several();
    // The profile gives it an option that Moonship does not know, too.
    let profiles = ms.dir.join("config/profiles");
    std::fs::write(&profiles, std::fs::read_to_string(&profiles).unwrap().replace("--add-dir /a", "--moon full --add-dir /a")).unwrap();
    let mut open = ms.command(&["open", "--", "claude@work", "--settings", "x.json", "--model", "opus", "fix the login"]);
    let mut claude = Claude::opened(&ms, open.current_dir(ms.dir.join("home/orbit")));
    let as_whom = format!("in orbit home={}/homes/work note=work profile=claude@work", ms.dir.display());
    assert_eq!(ran(&ms), [as_whom.as_str()]);
    claude.falls_asleep();
    claude.wakes(2);
    assert_eq!(ran(&ms)[1], as_whom);
    // The model is the conversation's own. Its first message was sent once.
    assert_eq!(starts(&ms)[1], format!("--resume {} --moon full --add-dir /a --settings x.json --effort medium --permission-mode default", claude.session));
    // Once more, with the words it has now, none of which is lost.
    claude.rests();
    claude.falls_asleep();
    claude.wakes(3);
    assert_eq!((&ran(&ms)[2], &starts(&ms)[2]), (&as_whom, &starts(&ms)[1]));
}

#[test]
fn a_home_set_by_hand_comes_back_and_a_shell_follows_only_where_it_was_typed_in_one() {
    let ms = person_of_several();
    let mut claude = Claude::typed(&ms, "cd ~/orbit && NOTE=mine CLAUDE_CONFIG_DIR=~/other claude --chrome");
    let home = ms.dir.join("home");
    let as_whom = |note: &str, name: &str| format!("in orbit home={}/{name} note={note} profile=none", home.display());
    assert_eq!(ran(&ms), [as_whom("mine", "other")]);
    claude.falls_asleep();
    claude.wakes(2);
    assert_eq!(ran(&ms)[1], as_whom("none", "other"));
    assert_eq!(starts(&ms)[1], format!("--resume {} --chrome --effort medium --permission-mode default", claude.session));
    // It is typed to as before, and leaves the person in their shell.
    claude.says("after all");
    claude.types("/exit\r");
    until("its end", || wanted(!still_running(&claude.pid), || claude.screen()));
    claude.types("echo here ${PWD##*/} ${CLAUDE_CONFIG_DIR##*/}\r");
    until("the shell", || wanted(claude.screen().lines().any(|row| row == "here orbit of-the-shell"), || claude.screen()));
    // One that Moonship opened ends with its Terminal.
    let mut own = Claude::begins(&ms, &[]);
    own.falls_asleep();
    own.wakes(4);
    own.types("/exit\r");
    assert_eq!(ms.exit_code(&own.id), Some(0));
}

/// The person's MCP servers are given to it as the list is when it wakes, and
/// Moonship's tools as it was opened with them. The file that had both went
/// with the computer's restart.
#[test]
fn it_wakes_with_the_mcp_servers_of_now_and_the_tools_it_was_opened_with() {
    use std::os::unix::fs::PermissionsExt;
    let ms = person();
    let list = |name: &str| {
        let file = ms.dir.join("config/mcp-servers");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, format!(r#"{{"mcp":1,"servers":[{{"name":"{name}","command":["npx","{name}"],"revision":1}}]}}"#)).unwrap();
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o600)).unwrap();
    };
    // What its start `at` found in that file, and its other words.
    let given = |at: usize| {
        let words = starts(&ms)[at].clone();
        let (file, words) = words.strip_prefix("--mcp-config=").and_then(|words| words.split_once(' ')).unwrap_or_else(|| panic!("{words}"));
        let servers = std::fs::read_to_string(file).unwrap();
        (["memory", "tickets", "moonship_tab"].map(|name| servers.contains(&format!("\"{name}\":"))), words.to_owned())
    };
    let exe = ms.dir.join("moonship").display().to_string();
    list("memory");
    let mut claude = Claude::typed(&ms, &format!("'{exe}' agent claude --browser -- --chrome"));
    assert_eq!(given(0).0, [true, false, true]);
    claude.falls_asleep();
    list("tickets");
    ms.reboot();
    ms.open(&["cat"]);
    claude.id = ms.ok(&["restore"]).trim().to_owned();
    claude.wakes(2);
    let (servers, words) = given(1);
    assert_eq!(servers, [false, true, false]);
    let tools = format!(r#"{{"mcpServers":{{"moonship_tab":{{"command":"{exe}","args":["mcp","--browser"]}}}}}}"#);
    assert!(words.starts_with(&format!("--resume {} --mcp-config={tools} --append-system-prompt ", claude.session)), "{words}");
    assert!(words.ends_with(" --chrome --effort medium --permission-mode default"), "{words}");
}

/// A Pi tells its way back with the words it was started with. Those that take
/// something from it are given again, and the servers of the list are not its
/// own: it has them as the list is then, also after the computer was restarted,
/// with what a Moonship from before kept.
#[test]
fn a_pi_comes_back_with_the_mcp_servers_of_now_and_without_the_tools_it_was_to_have_none_of() {
    use std::os::unix::fs::PermissionsExt;
    let ms = Moonship::with_agents();
    write_program(&ms.dir.join("bin/pi"), include_bytes!("../chat/pi-tui.pl"));
    let list = |name: &str| {
        let file = ms.dir.join("config/mcp-servers");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, format!(r#"{{"mcp":1,"servers":[{{"name":"{name}","command":["npx","{name}"],"revision":1}}]}}"#)).unwrap();
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o600)).unwrap();
    };
    // The words of its start `at`, but for the file it has the servers in, and
    // which of them that has.
    let given = |at: usize| {
        let words = until("its start", || {
            let all = std::fs::read_to_string(ms.dir.join("home/pi-words")).unwrap_or_default();
            all.lines().nth(at).map(str::to_owned).ok_or(all)
        });
        let words: Vec<&str> = words.split(' ').collect();
        let file = words.iter().position(|word| *word == "--extension").unwrap_or_else(|| panic!("{words:?}")) + 1;
        let servers = std::fs::read_to_string(words[file]).unwrap();
        (["memory", "tickets"].map(|name| servers.contains(&format!("\"{name}\":"))), [&words[..file - 1], &words[file + 1..]].concat().join(" "))
    };
    let back = "--session 0197a4c2-5b1e-7c3d-8e4f-a0b1c2d3e4f6 --tools read,grep --no-approve";
    list("memory");
    let mut id = ms.open(&["pi", "--tools", "read,grep", "--no-approve"]);
    assert_eq!(given(0), ([true, false], "--tools read,grep --no-approve".to_owned()));
    until("its field", || { let shown = ms.ok(&["read", &id]); wanted(!shown.trim().is_empty(), || shown) });
    ms.ok(&["write", &id, "hello\r"]);
    until("its sleep", || { let out = ms.run(&["sleep", &id]); wanted(out.status.success(), || format!("{out:?}\n{}", ms.ok(&["read", &id]))) });
    list("tickets");
    ms.ok(&["wake", &id]);
    assert_eq!(given(1), ([false, true], back.to_owned()));
    // What is kept to open it again has that word as Pi told it.
    until("its way back", || { let kept = String::from_utf8_lossy(&std::fs::read(ms.dir.join("state/restore")).unwrap_or_default()).into_owned(); wanted(kept.contains("moonship-pi-mcp-"), || kept) });
    list("memory");
    ms.reboot();
    ms.open(&["cat"]);
    id = ms.ok(&["restore"]).trim().to_owned();
    assert_eq!(given(2), ([true, false], back.to_owned()), "{}", ms.ok(&["read", &id]));
}

/// A Pi takes a message from its field, and holds it until the files are kept.
/// Put to sleep by then it would lose it: it tells that it works, and of one
/// from before it did the program tells it that keeps the files.
#[test]
fn a_pi_that_holds_a_message_stays_awake() {
    let ms = Moonship::with_agents();
    write_program(&ms.dir.join("bin/pi"), include_bytes!("../chat/pi-tui.pl"));
    let home = ms.dir.join("home");
    std::fs::create_dir_all(home.join(".pi/agent/extensions")).unwrap();
    std::fs::write(home.join(".pi/agent/extensions/moonship.js"), include_str!("../../extensions/pi-v2.js")).unwrap();
    let id = ms.open(&["pi"]);
    let says = |words: &str| ms.ok(&["write", &id, &format!("{words}\r")]);
    let answers = |words: &str| {
        let answer = format!("You said: {words}");
        until("its answer", || { let shown = ms.ok(&["read", &id]); wanted(shown.contains(&answer), || shown) });
    };
    until("its field", || { let shown = ms.ok(&["read", &id]); wanted(!shown.trim().is_empty(), || shown) });
    says("hello");
    answers("hello");
    for words in ["one", "two"] {
        std::fs::write(home.join("pi-holds"), "4").unwrap();
        says(words);
        until("the message in its hands", || { let runs = std::fs::read_to_string(home.join("pi-runs")).unwrap_or_default(); wanted(runs.contains(&format!("holds {words}")), || runs) });
        std::fs::remove_file(home.join("pi-holds")).unwrap();
        // Longer than a sleep waits for what was typed right before to show.
        std::thread::sleep(Duration::from_millis(700));
        let out = ms.run(&["sleep", &id, "--anyway"]);
        assert_eq!(String::from_utf8_lossy(&out.stdout), format!("Terminal {id} stays awake. It is working.\n"), "{words}: {out:?}");
        answers(words);
        std::fs::write(home.join("pi-older"), "").unwrap();
    }
    until("its sleep", || { let out = ms.run(&["sleep", &id]); wanted(out.status.success(), || format!("{out:?}")) });
}

/// Code of a person's own that a Pi was given at its start is not run again
/// by itself: that Pi stays awake, and its row says for what.
#[test]
fn a_pi_that_was_given_more_at_its_start_stays_awake_and_says_so() {
    let ms = Moonship::with_agents();
    write_program(&ms.dir.join("bin/pi"), include_bytes!("../chat/pi-tui.pl"));
    let id = ms.open(&["pi", "--skill", "/own"]);
    until("its words", || { let shown = ms.ok(&["read", &id]); wanted(!shown.trim().is_empty(), || shown) });
    ms.ok(&["write", &id, "hello\r"]);
    let why = "It was started with options that Moonship cannot give it again.";
    until("why it stays awake", || { let out = ms.run(&["sleep", &id]); wanted(String::from_utf8_lossy(&out.stdout) == format!("Terminal {id} stays awake. {why}\n"), || format!("{out:?}")) });
}

/// One that would go on although its Terminal's program ended is let be, and
/// its row says why: a program that keeps it open, as tmux's server does, and
/// a conversation that went to the background.
#[test]
fn one_that_would_go_on_all_the_same_stays_awake_and_says_why() {
    let ms = person();
    let mut kept = ms.command(&["open", "--", "sh", "-c", "perl -e 'exit if fork; exec @ARGV' claude; while sleep 1; do :; done"]);
    let kept = Claude::opened(&ms, &mut kept);
    assert_eq!(kept.sleep(&["--anyway"]), (false, format!("Terminal {} stays awake. It runs in a program that keeps it open, such as tmux.\n", kept.id)));
    assert!(still_running(&kept.pid));
    let left = Claude::begins(&ms, &[]);
    left.types("park Alpha\r");
    until("its list", || { let screen = left.screen(); wanted(screen.lines().any(|row| row.trim_end() == "❯ describe a task for a new session"), || screen) });
    let why = format!("Terminal {} stays awake. Its conversation goes on in the background.\n", left.id);
    until("why it stays awake", || { let said = left.sleep(&["--anyway"]); wanted(said == (false, why.clone()), || format!("{said:?}")) });
}

#[test]
fn no_other_account_is_ever_taken() {
    let ms = person_of_several();
    let mut open = ms.command(&["open", "--", "claude@work"]);
    let mut claude = Claude::opened(&ms, &mut open);
    let as_whom = ran(&ms)[0].clone();
    assert!(as_whom.contains("/homes/work note=work"), "{as_whom}");
    // Its account has another folder now: its conversation is in the old one.
    claude.falls_asleep();
    works_at(&ms, "homes/new");
    claude.wakes(2);
    assert_eq!(ran(&ms)[1], as_whom);
    // Nor is there an account by its name any more.
    claude.rests();
    claude.falls_asleep();
    std::fs::write(ms.dir.join("config/profiles"), "").unwrap();
    ms.ok(&["wake", &claude.id]);
    claude.tells("error", "It did not wake: Its profile claude@work was removed.", 4, "Its profile claude@work was removed.");
    assert_eq!(starts(&ms).len(), 2);
    works_at(&ms, "homes/work");
    claude.wakes(3);
    assert_eq!(ran(&ms)[2], as_whom);
}

/// Another account has a conversation by the same id, as a copy that a person
/// made of its file: open there, it keeps nobody from waking in their own.
#[test]
fn one_wakes_while_another_account_has_a_copy_by_its_id_open() {
    let ms = person_of_several();
    let mut open = ms.command(&["open", "--", "claude@work"]);
    let mut claude = Claude::opened(&ms, &mut open);
    claude.falls_asleep();
    let record = claude.record();
    let copy = ms.dir.join("home/other/projects").join(record.parent().unwrap().file_name().unwrap()).join(record.file_name().unwrap());
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
    std::fs::copy(&record, &copy).unwrap();
    // Claude Code finds one by the folder it was had in.
    let there = ms.dir.join("folder").display().to_string();
    let other = Claude::typed(&ms, &format!("cd '{there}' && CLAUDE_CONFIG_DIR=~/other claude --resume {}", claude.session));
    assert_eq!(other.session, claude.session);
    claude.wakes(3);
    let as_whom: Vec<String> = ran(&ms).iter().map(|line| line.split(' ').nth(2).unwrap().to_owned()).collect();
    assert_eq!(as_whom, ["homes/work", "home/other", "homes/work"].map(|home| format!("home={}/{home}", ms.dir.display())));
    // The same one, open in both, is not started twice.
    claude.rests();
    claude.falls_asleep();
    let twice = Claude::typed(&ms, &format!("cd '{there}' && CLAUDE_CONFIG_DIR={}/homes/work claude --resume {}", ms.dir.display(), claude.session));
    assert_eq!(Wire::new(&ms).types(&claude.id, b"\r"), 3);
    let why = format!("Its conversation is open in Terminal {}.", twice.id);
    claude.tells("error", &format!("It did not wake: {why}"), 4, &why);
}

#[test]
fn one_that_did_not_wake_says_why_keeps_its_conversation_and_tries_again() {
    let ms = person_of_several();
    let orbit = ms.dir.join("home/orbit");
    let mut open = ms.command(&["open", "--", "claude"]);
    let claude = Claude::opened(&ms, open.current_dir(&orbit).env("MOONSHIP_WAKE_SILENCE_MS", "6000"));
    claude.falls_asleep();
    let mut typed = Claude::typed(&ms, "cd ~/orbit && claude");
    typed.falls_asleep();
    let (shown, kept) = (claude.screen(), files(&ms));
    let program = |script: &str| write_program(&ms.dir.join("bin/claude"), script.as_bytes());
    let moves = |from: &std::path::Path, to: &std::path::Path| std::fs::rename(from, to).unwrap();
    let not_woken = |agent: &Claude, why: &str| {
        assert_eq!(Wire::new(&ms).types(&agent.id, b"\r"), 3);
        let says = format!("It did not wake: {why}");
        agent.tells("error", &says, 4, why);
        // As a command has it: asleep, and why it is still.
        let [status, _, message] = state(&ms, &agent.id);
        assert_eq!([status, message], ["asleep", &says]);
        // What it said before it slept is there, and no shell in its place.
        assert!(agent.screen().contains("answered") && !at_prompt(&agent.screen().lines().collect::<Vec<_>>()), "{}", agent.screen());
        until("its files as they were", || wanted(files(&ms) == kept, || format!("{:?}", files(&ms))));
    };
    for agent in [&claude, &typed] {
        let (record, away) = (agent.record(), ms.dir.join("away"));
        moves(&record, &away);
        not_woken(agent, "Its conversation is gone.");
        moves(&away, &record);
        // Two programs would write it as one: a Claude Code outside Moonship
        // goes on with it, as its file of sessions says.
        let mut outside = Command::new("/bin/sleep").arg("60").spawn().unwrap();
        let session = format!(r#"{{"pid":{},"sessionId":"{}","cwd":"/","kind":"interactive"}}"#, outside.id(), agent.session);
        std::fs::write(ms.dir.join(format!("home/.claude/sessions/{}.json", outside.id())), session).unwrap();
        not_woken(agent, "Its conversation is open outside Moonship.");
        outside.kill().unwrap();
        outside.wait().unwrap();
        moves(&orbit, &away);
        not_woken(agent, "Its folder is no longer there.");
        moves(&away, &orbit);
        let bin = ms.dir.join("bin/claude");
        moves(&bin, &away);
        not_woken(agent, "Claude Code is not installed any more.");
        moves(&away, &bin);
        std::fs::write(ms.dir.join("home/fail-start"), "Error: could not reach the service.\n").unwrap();
        not_woken(agent, "Error: could not reach the service.");
        program("#!/bin/sh\nexit 3\n");
        not_woken(agent, "It ended without a word.");
        program("#!/bin/sh\necho $$ > \"$HOME/silent\"\nexec sleep 7373\n");
        not_woken(agent, "It said nothing for a minute.");
        let silent = std::fs::read_to_string(ms.dir.join("home/silent")).unwrap().trim().to_owned();
        until("the silent one's end", || wanted(!still_running(&silent), || silent.clone()));
        program(&as_whom(&ms));
    }
    // With what the program said that ended, in the place of the box that the
    // one before it left.
    let (above, _) = shown.split_once('─').unwrap();
    assert!(claude.screen().trim_start().starts_with(above.trim()), "{}", claude.screen());
    assert!(claude.screen().contains("could not reach the service") && !claude.screen().contains('─'), "{}", claude.screen());
    // Each was started once in vain, as it could not reach the service.
    let before = log(&ms).len();
    assert_eq!(Wire::new(&ms).types(&claude.id, b"\r"), 3);
    until("the first awake", || wanted(files(&ms).len() < kept.len(), || format!("{:?}", files(&ms))));
    assert_eq!(Claude::found(&ms, claude.id.clone(), before).session, claude.session);
    typed.wakes(6);
    claude.says("after all");
}

/// A login shell of which Moonship knows nothing, as tcsh or xonsh: it goes on
/// after the agent that was typed to it as any does.
#[test]
fn one_typed_to_a_shell_that_moonship_knows_nothing_of_has_it_back_after_it() {
    let mut ms = person();
    let shell = ms.dir.join("shell/tcsh");
    std::fs::create_dir_all(shell.parent().unwrap()).unwrap();
    write_program(&shell, b"#!/bin/sh\nBASH_SILENCE_DEPRECATION_WARNING=1 exec /bin/bash --noprofile --norc -i\n");
    let shell: &'static str = Box::leak(shell.to_str().unwrap().to_owned().into_boxed_str());
    ms.shell = Some(shell);
    let mut claude = Claude::typed(&ms, "claude");
    claude.settles();
    claude.falls_asleep();
    claude.wakes(2);
    claude.tells("", "", 1, "");
    claude.settles();
    claude.falls_asleep();
    claude.wakes(3);
    claude.types("/exit\r");
    until("its end", || wanted(!still_running(&claude.pid), || claude.screen()));
    claude.types("echo the shell after it\r");
    until("the shell", || wanted(claude.screen().lines().any(|row| row == "the shell after it"), || claude.screen()));
}

/// A window shows an agent on its way awake from the press on, until it hears
/// how that went: every try is told of, to every window, also one that failed
/// at once and for the reason of the one before.
#[test]
fn each_try_that_fails_is_told_as_the_first_was() {
    let ms = person_of_several();
    let orbit = ms.dir.join("home/orbit");
    let claude = Claude::opened(&ms, ms.command(&["open", "--", "claude"]).current_dir(&orbit));
    claude.falls_asleep();
    std::fs::rename(&orbit, ms.dir.join("away")).unwrap();
    let mut windows = [(); 2].map(|()| Wire::follows(&ms));
    windows.iter_mut().for_each(|window| _ = window.told_of(&claude.id));
    for _ in 0..3 {
        Wire::new(&ms).projects(&["wake-now", &claude.id]).unwrap();
        for window in &mut windows {
            until("what came of it", || {
                let told = window.told_of(&claude.id);
                wanted(told.last().is_some_and(|told| (told.sleep, told.says.as_str()) == (4, "Its folder is no longer there.")), || format!("{told:?}"))
            });
        }
    }
}

/// The computer restarted, and as the tabs came back the records of the agents
/// asleep could not be written, as on a full disk. They are once there is room
/// again, and what the Keeper before had of them is not gone before that.
#[test]
fn one_brought_back_on_a_full_disk_sleeps_on_through_all_that_comes_after() {
    use std::os::unix::fs::PermissionsExt;
    let ms = person();
    let mut claude = Claude::begins(&ms, &[]);
    claude.falls_asleep();
    let asleep = |claude: &Claude, after: &str| assert_eq!(state(&ms, &claude.id)[0], "asleep", "{after}: {:?} {}", files(&ms), ms.ok(&["layout"]));
    let restarts = || {
        ms.reboot();
        ms.open(&["cat"]);
        ms.ok(&["restore"]).lines().last().unwrap().to_owned()
    };
    ms.reboot();
    let folder = ms.dir.join("state/asleep");
    let may = |mode: u32| std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode)).unwrap();
    may(0o500);
    ms.open(&["cat"]);
    claude.id = ms.ok(&["restore"]).lines().last().unwrap().to_owned();
    asleep(&claude, "as it was brought back");
    may(0o700);
    until("its record", || wanted(has_record(&ms, &claude.id), || format!("{:?}", files(&ms))));
    ms.crash_core();
    asleep(&claude, "after a crash");
    ms.install_update();
    ms.ok(&["handoff"]);
    asleep(&claude, "after an update");
    claude.id = restarts();
    asleep(&claude, "after another restart");
    assert_eq!(starts(&ms).len(), 1);
    claude.wakes(2);
}

/// Who follows an agent for its chat is never told that there is none: that
/// would end the page of it for good.
#[test]
fn a_chat_is_told_at_every_moment_how_its_agent_stands() {
    let ms = person();
    let mut claude = Claude::begins(&ms, &[]);
    claude.says("said last");
    let awake = until("a chat that follows it", || Wire::new(&ms).talk(&claude.id).and_then(|told| wanted(told.pid.to_string() == claude.pid, || format!("{told:?}")).map(|()| told)));
    // Asked as often as the Core answers, until it is awake again.
    let (id, over) = (claude.id.clone(), AtomicBool::new(false));
    let told = std::thread::scope(|scope| {
        let asks = scope.spawn(|| {
            let mut chat = Wire::new(&ms);
            let mut told: Vec<(Talk, bool)> = Vec::new();
            while !over.load(Ordering::Relaxed) {
                let now = chat.talk(&id).unwrap();
                if told.last().is_none_or(|(last, _)| *last != now) {
                    let kept = std::fs::read_to_string(&now.kept).unwrap_or_default();
                    told.push((now, ["the first words", "said last", "Terminal answer to: said last"].iter().all(|said| kept.contains(said))));
                }
            }
            told
        });
        claude.falls_asleep();
        until("its sleep", || wanted(Wire::new(&ms).talk(&claude.id).is_ok_and(|told| told.status == "asleep"), String::new));
        claude.wakes(2);
        until("its chat awake", || Wire::new(&ms).talk(&claude.id).and_then(|told| wanted(told.pid.to_string() == claude.pid, || format!("{told:?}"))));
        over.store(true, Ordering::Relaxed);
        asks.join().unwrap()
    });
    assert!(told.iter().all(|(told, _)| told.session == claude.session), "{told:#?}");
    // As the agent awake while its conversation is kept, which is there whole
    // as soon as it is told of as asleep.
    let turns: Vec<&str> = told.iter().map(|(told, _)| if told.pid > 0 { "awake" } else { told.status.as_str() }).collect();
    let (before, after) = (turns.iter().position(|turn| *turn == "asleep").unwrap(), turns.iter().rposition(|turn| *turn == "waking").unwrap() + 1);
    assert_eq!(told[0].0, awake);
    assert!(turns[..before].iter().chain(&turns[after..]).all(|turn| *turn == "awake") && !turns[after..].is_empty(), "{told:#?}");
    assert!(turns[before..after].iter().all(|turn| ["asleep", "waking"].contains(turn)), "{told:#?}");
    assert!(told[before..after].iter().all(|(told, whole)| *whole && told.why.is_empty()), "{told:#?}");
}

/// A chat asks a moment after it had its agent woken, and takes what it hears
/// for what came of that.
#[test]
fn one_that_is_called_is_on_its_way_before_that_is_answered() {
    let ms = person();
    let mut claude = Claude::begins(&ms, &[]);
    claude.falls_asleep();
    let mut chat = Wire::new(&ms);
    // Both at once: one that fails does so within milliseconds.
    let mut called = || {
        chat.0.write_all(&[Wire::of_projects(&["wake-now", &claude.id]), Wire::of_talk(&claude.id)].concat()).unwrap();
        chat.said().unwrap();
        let told = chat.stands().unwrap();
        (told.status, told.why)
    };
    let (record, away) = (claude.record(), ms.dir.join("away"));
    std::fs::rename(&record, &away).unwrap();
    let on_its_way = ("waking".to_owned(), String::new());
    for _ in 0..2 {
        assert_eq!(called(), on_its_way);
        claude.tells("error", "It did not wake: Its conversation is gone.", 4, "Its conversation is gone.");
        let told = Wire::new(&ms).talk(&claude.id).unwrap();
        assert_eq!((told.status.as_str(), told.why.as_str(), told.session.as_str()), ("error", "Its conversation is gone.", claude.session.as_str()));
        // It is read on, from what was kept.
        assert!(std::fs::read_to_string(&told.kept).unwrap().contains("the first words"));
    }
    std::fs::rename(&away, &record).unwrap();
    let before = log(&ms).len();
    assert_eq!(called(), on_its_way);
    claude.woke(2, before);
}

#[test]
fn an_answer_nobody_read_waits_while_it_sleeps_and_after_it_woke() {
    let ms = person();
    let mut claude = Claude::begins(&ms, &[]);
    let front = ms.open(&["cat"]);
    let words = "The login is fixed";
    let ends = |claude: &Claude, status: &str| {
        ms.ok(&["focus", &front]);
        claude.does(&format!("status {status} msg=VGhlIGxvZ2luIGlzIGZpeGVk"), "told");
        claude.tells(status, words, 1, "");
        claude.falls_asleep();
        claude.tells(status, "Asleep · Press Return to wake it", 2, words);
    };
    let calls = |claude: &mut Claude, turn: usize| {
        let before = log(&ms).len();
        ms.ok(&["wake", &claude.id]);
        claude.woke(turn, before);
    };
    // Woken by who does not look at it, and at its prompt again.
    ends(&claude, "done");
    calls(&mut claude, 2);
    claude.tells("done", words, 1, "");
    claude.rests();
    claude.tells("done", words, 1, "");
    ms.ok(&["focus", &claude.id]);
    claude.tells("idle", "", 1, "");
    // Read while it sleeps.
    ends(&claude, "error");
    ms.ok(&["focus", &claude.id]);
    claude.tells("idle", "Asleep · Press Return to wake it", 2, words);
    calls(&mut claude, 3);
    claude.rests();
    claude.tells("idle", "", 1, "");
    // What it says next is news again.
    ends(&claude, "done");
    calls(&mut claude, 4);
    claude.does("box", "boxed");
    claude.does("status working", "told");
    claude.tells("working", "", 5, "Working");
}

/// Kills the Keeper, as the system does where the memory runs out: its Core
/// ends with it.
fn kill_the_keeper(ms: &Moonship) {
    let [keeper, core] = ["keeper", "core"].map(|name| std::fs::read_to_string(ms.dir.join(format!("run/{name}.pid"))).unwrap().trim().to_owned());
    assert!(Command::new("kill").args(["-9", &keeper]).status().unwrap().success());
    until("the Core's end", || wanted(!still_running(&core), || core.clone()));
}

#[test]
fn it_sleeps_on_through_an_update_a_crash_and_a_restart() {
    let ms = person();
    let beside = ms.open(&["sh", "-i"]);
    let mut claude = Claude::begins(&ms, &["--chrome"]);
    let mut typed = Claude::typed(&ms, "claude --settings x.json");
    ms.ok(&["rename", &claude.id, "Fix the login"]);
    ms.ok(&["join", &claude.id, &beside, "right"]);
    ms.ok(&["focus", &beside]);
    claude.does("status done msg=VGhlIGxvZ2luIGlzIGZpeGVk", "told");
    claude.falls_asleep();
    typed.falls_asleep();
    let (layout, kept, shown) = (ms.ok(&["layout"]), files(&ms), [claude.screen(), typed.screen()]);
    let sleeps_on = |claude: &Claude, typed: &Claude| {
        claude.tells("done", "Asleep · Press Return to wake it", 2, "The login is fixed");
        typed.tells("idle", "Asleep · Press Return to wake it", 2, "");
        assert_eq!([claude.screen(), typed.screen()], shown);
        assert_eq!((starts(&ms).len(), files(&ms)), (2, kept.clone()));
        assert!(facts_line(&ms, &claude.id).starts_with(&format!("terminal {}\tFix the login\t", claude.id)));
    };
    sleeps_on(&claude, &typed);
    // To the next version, twice; and through a crash of that.
    for _ in 0..2 {
        ms.install_update();
        ms.ok(&["handoff"]);
        assert_eq!(ms.ok(&["layout"]), layout);
        sleeps_on(&claude, &typed);
        ms.crash_core();
        assert_eq!(ms.ok(&["layout"]), layout);
        sleeps_on(&claude, &typed);
    }
    // The computer restarts, twice, and then the Keeper alone is killed, and
    // the tabs are brought back: where they were, under numbers of now, and
    // nothing is started.
    for end in [Moonship::reboot, Moonship::reboot, kill_the_keeper] {
        end(&ms);
        ms.open(&["cat"]);
        let ids: Vec<String> = ms.ok(&["restore"]).lines().map(str::to_owned).collect();
        let [.., first, second, third] = ids.as_slice() else { panic!("{ids:?}") };
        assert!(ms.ok(&["layout"]).contains(&format!("split row({first}:1,{second}:1)")), "{}", ms.ok(&["layout"]));
        (claude.id, typed.id) = (second.clone(), third.clone());
        sleeps_on(&claude, &typed);
    }
    // Each wakes as ever, the one that was typed in a shell before it.
    claude.wakes(3);
    typed.wakes(4);
    assert!(files(&ms).is_empty(), "{:?}", files(&ms));
    assert_eq!(starts(&ms)[2..], [format!("--resume {} --chrome --effort medium --permission-mode default", claude.session), format!("--resume {} --settings x.json --effort medium --permission-mode default", typed.session)]);
    claude.says("after all");
    typed.types("/exit\r");
    until("its end", || wanted(!still_running(&typed.pid), || typed.screen()));
    typed.types("echo a shell\r");
    until("the shell", || wanted(typed.screen().lines().any(|row| row == "a shell"), || typed.screen()));
}

#[test]
fn one_on_its_way_awake_gets_there_through_a_crash_and_an_update() {
    let ms = person();
    std::fs::rename(ms.dir.join("bin/claude"), ms.dir.join("claude.pl")).unwrap();
    // It says nothing as long as `held` is there.
    write_program(&ms.dir.join("bin/claude"), b"#!/bin/sh\nwhile [ -e \"$HOME/held\" ]; do sleep 0.02; done\nexec /usr/bin/perl \"${0%/*}/../claude.pl\" \"$@\"\n");
    let held = ms.dir.join("home/held");
    let mut claude = Claude::begins(&ms, &[]);
    let next = |update: bool| {
        if update {
            ms.install_update();
            ms.ok(&["handoff"]);
        } else {
            ms.crash_core();
        }
    };
    for (turn, update) in [(2, false), (3, true)] {
        claude.falls_asleep();
        std::fs::write(&held, "").unwrap();
        let before = log(&ms).len();
        assert_eq!(Wire::new(&ms).types(&claude.id, b"\r"), 3);
        claude.tells("idle", "Waking…", 3, "");
        // It is not put to sleep then, and nobody is told that it sleeps.
        assert_eq!(claude.sleep(&[]), (false, format!("Terminal {} stays awake. It is waking.\n", claude.id)));
        next(update);
        claude.tells("idle", "Waking…", 3, "");
        assert!(claude.screen().contains("told"), "{}", claude.screen());
        std::fs::remove_file(&held).unwrap();
        claude.woke(turn, before);
        claude.rests();
    }
    // Called while its old program still ends, which the next one waits for.
    for (turn, update) in [(4, false), (5, true)] {
        std::fs::write(ms.dir.join("home/leaves-late"), "1").unwrap();
        claude.falls_asleep();
        let before = log(&ms).len();
        assert_eq!(Wire::new(&ms).types(&claude.id, b"\r"), 3);
        next(update);
        claude.woke(turn, before);
        let log = log(&ms)[before..].to_vec();
        let at = |line: &str| log.iter().position(|told| told.starts_with(line));
        assert!(at("left ").is_none_or(|left| Some(left) < at("argv --resume")), "{log:#?}");
        std::fs::remove_file(ms.dir.join("home/leaves-late")).unwrap();
        claude.rests();
    }
}

#[test]
fn closing_a_sleeper_removes_its_files() {
    let ms = person();
    let [claude, mut other] = [(); 2].map(|()| Claude::begins(&ms, &[]));
    claude.falls_asleep();
    let its = files(&ms);
    assert_eq!(its.len(), 3, "{its:?}");
    other.falls_asleep();
    ms.ok(&["close", &claude.id]);
    until("its files gone", || wanted(!files(&ms).iter().any(|file| its.contains(file)), || format!("{:?}", files(&ms))));
    assert!(!ms.ok(&["layout"]).lines().any(|line| line == format!("asleep {}", claude.id) || line == format!("tab {}", claude.id)));
    assert_eq!(state(&ms, &claude.id)[0], "");
    assert_eq!(String::from_utf8_lossy(&ms.run(&["wake", &claude.id]).stderr), format!("moonship: no terminal {}\n", claude.id));
    // One closed as it is on its way leaves no program either.
    let on_its_way = Claude::begins(&ms, &[]);
    on_its_way.falls_asleep();
    ms.ok(&["wake", &on_its_way.id]);
    ms.ok(&["close", &on_its_way.id]);
    until("nothing of it", || {
        let left = Command::new("pgrep").args(["-f", &format!("resume {}", on_its_way.session)]).output().unwrap();
        wanted(files(&ms).len() == 3 && left.stdout.is_empty(), || format!("{:?} {left:?}", files(&ms)))
    });
    // The other is as it was.
    assert_eq!(state(&ms, &other.id)[0], "asleep");
    let before = log(&ms).len();
    ms.ok(&["wake", &other.id]);
    let turn = starts(&ms).len().max(4);
    until("the other", || wanted(files(&ms).is_empty(), || format!("{:?}", files(&ms))));
    other.woke(turn.max(starts(&ms).len()), before);
}

/// Two programs never write in one conversation: whoever opens it again is
/// led to the agent that sleeps in it, and wakes that.
#[test]
fn who_resumes_its_conversation_is_led_to_it_and_wakes_it() {
    let ms = person();
    let mut claude = Claude::begins(&ms, &[]);
    claude.falls_asleep();
    let its = format!(r#""id":"{}""#, claude.session);
    let open = format!(r#""terminal":{}"#, claude.id);
    for words in [&["projects", "conversations"][..], &["projects", "conversations", "--with", "first words"]] {
        let told = ms.ok(words);
        let one = told.split_once(&its).map(|(_, rest)| rest.split("},{").next().unwrap_or_default().to_owned()).unwrap_or_default();
        assert!(one.contains(&open), "{told}");
    }
    assert_eq!((state(&ms, &claude.id)[0].as_str(), starts(&ms).len()), ("asleep", 1));
    let (before, all) = (log(&ms).len(), ms.ok(&["layout"]).lines().filter(|line| line.starts_with("tab ")).count());
    assert_eq!(ms.ok(&["projects", "resume", "claude", &claude.session]).trim(), format!(r#"{{"version":1,"terminal":{},"open":true}}"#, claude.id));
    claude.woke(2, before);
    assert_eq!(ms.ok(&["layout"]).lines().filter(|line| line.starts_with("tab ")).count(), all);
}

/// Each of the others comes back by the words it told itself.
#[test]
fn a_codex_a_pi_and_an_opencode_wake_in_their_own_conversations() {
    let ms = Moonship::with_agents();
    for (name, id) in [("codex", CONVERSATION), ("pi", CONVERSATION), ("opencode", SESSION)] {
        let how = if name == "codex" { "resume" } else { "--session" };
        let terminal = ms.open(&[name, how, id]);
        ms.wait_for_screen(&terminal, |rows| rows.iter().any(|row| row.starts_with(&format!("reported {id}"))));
        until("its way back", || wanted(ms.run(&["sleep", &terminal, "--anyway"]).status.success(), || ms.ok(&["status"])));
        let asleep = |there: bool| until(name, || { let status = ms.ok(&["status"]); wanted(status.lines().any(|line| line.starts_with(&format!("{terminal}\tasleep\t"))) == there, || status) });
        asleep(true);
        assert_eq!(Wire::new(&ms).types(&terminal, b"\r"), 3);
        asleep(false);
        let twice = format!("resumed {name} {id} in ");
        until(name, || { let screen = ms.ok(&["read", &terminal]); wanted(screen.matches(&twice).count() == 2, || screen) });
        until("its record gone", || wanted(files(&ms).is_empty(), || format!("{:?}", files(&ms))));
    }
}

/// A Pi rests by its Status while a command runs that a person gave it by `!`.
#[test]
fn a_command_a_person_runs_in_a_pi_is_named_and_ends_with_it() {
    let ms = Moonship::with_agents();
    write_program(&ms.dir.join("bin/pi"), include_bytes!("../chat/pi-tui.pl"));
    let id = ms.open(&["pi"]);
    until("Pi", || { let screen = ms.ok(&["read", &id]); wanted(screen.contains("pi stand-in"), || screen) });
    let says = |words: &str| {
        ms.ok(&["write", &id, words]);
        until("the words", || { let screen = ms.ok(&["read", &id]); wanted(screen.contains(words), || screen) });
        ms.ok(&["write", &id, "\r"]);
    };
    says("hello");
    until("its answer", || { let screen = ms.ok(&["read", &id]); wanted(screen.contains("You said: hello"), || screen) });
    says("!sleep 600");
    let runs = || !Command::new("pgrep").args(["-f", "^/bin/bash -c sleep 600; :"]).output().unwrap().stdout.is_empty();
    until("its command", || wanted(runs(), || "it does not run".into()));
    let asked = format!("Terminal {id} stays awake, because something would be lost:\n  sleep is still running, and ends.\nWith --anyway it is put to sleep all the same.\n");
    until("its command named", || { let said = ms.run(&["sleep", &id]).stdout; let said = String::from_utf8_lossy(&said).into_owned(); wanted(said == asked, || said) });
    assert!(runs());
    ms.ok(&["sleep", &id, "--anyway"]);
    until("its end", || wanted(!runs(), || "it runs on".into()));
}

/// The stand-in of Codex's own program, with the server in the background that
/// every Codex shares.
fn shared_codex() -> Moonship {
    let ms = Moonship::with_agents();
    let codex = ms.dir.join("bin/codex");
    write_program(&codex, include_bytes!("../chat/shared.pl"));
    let begun = started::started(|| ms.command_from(&codex, &["app-server", "daemon", "start"]).output()).unwrap();
    assert!(begun.status.success(), "{begun:?}");
    ms
}

/// What it wrote down of itself.
fn codex_log(ms: &Moonship) -> String {
    std::fs::read_to_string(ms.dir.join("home/codex.log")).unwrap_or_default()
}

/// A Codex started with `words`, in a conversation of its own that begins with
/// `said`: its Terminal and the conversation, which is not `other`. It has its
/// name on the disk, which the stand-in writes there itself a moment after it
/// is found: ended before that, it wakes without one.
fn codex_begins(ms: &Moonship, words: &[&str], said: &str, other: &str) -> (String, String) {
    let id = ms.open(&[&["codex"], words].concat());
    let shows = |what: &str| until(what, || { let screen = ms.ok(&["read", &id]); wanted(screen.contains(what), || screen) });
    shows("Stand-in Codex in a terminal");
    ms.ok(&["write", &id, "/new\r"]);
    shows("a new conversation");
    ms.ok(&["write", &id, &format!("{said}\r")]);
    shows(&format!("typed: {said}"));
    let talk = until("its conversation", || {
        let talk = Wire::new(ms).talk(&id).map_err(|why| format!("{why}\n{}", codex_log(ms)))?;
        wanted(talk.session != other, || format!("{talk:?}")).map(|()| talk)
    });
    until("its name", || {
        let names = std::fs::read_to_string(ms.dir.join("home/.codex/session_index.jsonl")).unwrap_or_default();
        wanted(names.contains(&talk.session), || names)
    });
    (id, talk.session)
}

/// What a Codex left running is run for it by the server that every Codex
/// shares: that is not of its Terminal, and is ended all the same.
#[test]
fn a_command_a_codex_left_at_its_shared_server_is_named_and_ends_with_it() {
    let ms = shared_codex();
    let (id, session) = codex_begins(&ms, &[], "behind pnpm dev", "");
    // It draws no field as it shares that server.
    let asked = format!("Terminal {id} stays awake, because something would be lost:\n  Moonship cannot see whether something is typed there and not sent.\n  pnpm is still running, and ends.\nWith --anyway it is put to sleep all the same.\n");
    until("its command named", || { let said = ms.run(&["sleep", &id]).stdout; let said = String::from_utf8_lossy(&said).into_owned(); wanted(said == asked, || format!("{said}\n{}\n{}", ms.ok(&["read", &id]), codex_log(&ms))) });
    assert!(!codex_log(&ms).contains("thread/backgroundTerminals/clean"));
    ms.ok(&["sleep", &id, "--anyway"]);
    until("its end", || wanted(codex_log(&ms).contains(&format!("thread/backgroundTerminals/clean {session} open=behind-1")), || codex_log(&ms)));
    assert_eq!(state(&ms, &id)[0], "asleep");
}

/// A sub-agent of a Codex goes on after the turn that began it, of which the
/// Codex says that it is done: while one is at work it does not sleep, whoever
/// runs it, and it does once that has ended.
#[test]
fn a_codex_whose_sub_agent_is_at_work_is_not_put_to_sleep() {
    let ms = shared_codex();
    let (shared, _) = codex_begins(&ms, &[], "spawn slow", "");
    let alone = ms.open(&["codex", "--no-daemon"]);
    until("the other Codex", || { let screen = ms.ok(&["read", &alone]); wanted(screen.contains("Stand-in Codex in a terminal"), || screen) });
    ms.ok(&["write", &alone, "spawn slow\r"]);
    // How many turns go on, as the records of the conversations say.
    let go_on = |many: usize| until("the turns that go on", || {
        let ends = Command::new("sh").args(["-c", "for record in home/.codex/sessions/*/*/*/*; do tail -n 1 \"$record\"; done"]).current_dir(&ms.dir).output().unwrap();
        let ends = String::from_utf8(ends.stdout).unwrap();
        wanted(ends.matches("task_started").count() == many, || ends)
    });
    go_on(2);
    until("its Status", || wanted(state(&ms, &alone)[0] == "done", || ms.ok(&["status"])));
    for id in [&shared, &alone] {
        let out = ms.run(&["sleep", id, "--anyway"]);
        assert_eq!((out.status.success(), String::from_utf8_lossy(&out.stdout).as_ref()), (false, format!("Terminal {id} stays awake. It is working.\n").as_str()), "{}", codex_log(&ms));
    }
    for left in [1, 0] {
        std::fs::write(ms.dir.join("home/.codex/stand-in-end"), "").unwrap();
        go_on(left);
    }
    for id in [&shared, &alone] {
        ms.ok(&["sleep", id, "--anyway"]);
        assert_eq!(state(&ms, id)[0], "asleep");
    }
}

/// What a Codex that runs by itself left running, a build or a server that has
/// the place of its shell, is named before it ends. A server of its own for its
/// tools, which it speaks with, is not.
#[test]
fn a_command_a_codex_by_itself_left_running_is_named_and_ends_with_it() {
    let ms = Moonship::with_agents();
    let codex = format!(
        r#"#!/bin/sh
osc7577 $$ "$(date +%s)" "argv=$(b64 codex),$(b64 resume),$(b64 {CONVERSATION}),$(b64 --no-daemon)"
printf '\033]7501;state=working:app=codex\033\\'
begins() {{ perl -MPOSIX -e 'setsid; exec @ARGV' /bin/bash -c "echo \$\$ >> \"\$HOME/left\"; $1" >/dev/null 2>&1 & }}
begins 'sleep 7171; :' < /dev/null
begins 'exec tail -f /dev/null' < /dev/null
mkfifo "$HOME/pipe"
sleep 7373 > "$HOME/pipe" &
begins 'sleep 7474; :' < "$HOME/pipe"
printf '\033]7501;state=done:app=codex\033\\'
printf 'It goes on in the background.\r\n\r\n\342\200\272 \033[2mAsk Codex to do anything\033[22m\r\n\r\n  a model \302\267 ~/orbit\033[2A\r\033[2C'
exec sleep 600
"#
    );
    write_program(&ms.dir.join("bin/codex"), codex.as_bytes());
    let id = ms.open(&["codex", "--no-daemon"]);
    let left = || std::fs::read_to_string(ms.dir.join("home/left")).unwrap_or_default().lines().map(str::to_owned).collect::<Vec<_>>();
    until("what it left", || wanted(left().len() == 3 && ms.ok(&["read", &id]).contains("Ask Codex"), || format!("{:?}\n{}", left(), ms.ok(&["read", &id]))));
    let asked = format!("Terminal {id} stays awake, because something would be lost:\n  sleep and tail are still running, and end.\nWith --anyway it is put to sleep all the same.\n");
    until("its commands named", || { let said = ms.run(&["sleep", &id]).stdout; wanted(said == asked.as_bytes(), || String::from_utf8_lossy(&said).into_owned()) });
    assert!(left().iter().all(|pid| still_running(pid)));
    ms.ok(&["sleep", &id, "--anyway"]);
    assert_eq!(state(&ms, &id)[0], "asleep");
    until("their end", || wanted(!left().iter().any(|pid| still_running(pid)), || format!("{:?}", left())));
}

/// A Codex that was started with options does not tell how it is resumed: it
/// is known by its title. One that woke is known by what it was woken with,
/// also where another conversation has the same name.
#[test]
fn a_codex_known_by_its_title_wakes_beside_another_conversation_of_the_same_name() {
    let ms = shared_codex();
    let first = codex_begins(&ms, &["--search"], "Fix the login", "");
    let (id, session) = codex_begins(&ms, &["--search"], "Fix the login", &first.1);
    until("its sleep", || { let out = ms.run(&["sleep", &id, "--anyway"]); wanted(out.status.success(), || format!("{out:?}\n{}", codex_log(&ms))) });
    // The other shows one more, so that nobody has the first of that name.
    ms.ok(&["write", &first.0, "/new\r"]);
    until("the other's end", || Wire::new(&ms).talk(&first.0).map_or(Ok(()), |talk| wanted(talk.session != first.1, || format!("{talk:?}"))));
    ms.ok(&["wake", &id]);
    until("its conversation again", || {
        let talk = Wire::new(&ms).talk(&id)?;
        wanted(talk.session == session && talk.pid != 0 && files(&ms).is_empty(), || format!("{talk:?}\n{:?}\n{}\n{}\n{}", files(&ms), ms.ok(&["status"]), ms.ok(&["read", &id]), codex_log(&ms)))
    });
}

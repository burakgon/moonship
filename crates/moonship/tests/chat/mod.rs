//! `moonship chat`: the program of a chat's Terminal, its socket and its
//! commands, driven as windows, phones and scripts drive them.
use super::*;
use std::os::unix::net::UnixStream;

mod acp;
mod across;
mod agy;
mod anew;
mod apart;
mod asleep;
mod background;
mod began;
mod begins;
mod behind;
mod beside;
mod care;
mod carried;
mod chosen;
mod claude;
mod copies;
mod doors;
mod each_step;
mod earlier;
mod files;
mod folders;
mod follow;
mod forms;
mod goes_with;
mod gone_back;
mod helper;
mod joined;
mod kin;
mod mcp;
mod modded;
mod names;
mod own;
mod pi;
mod pi_back;
mod pi_copies;
mod pi_there;
mod pictures;
mod ran;
mod returns;
mod review;
mod second;
mod secret;
mod server_forms;
mod servers;
mod setup;
mod several;
mod survives;
mod switched;
mod switches;
mod tasks;
mod telling;
mod trust;
mod turns;
mod turns_there;
mod visuals;
mod waited;
mod waits;

/// A client of a chat's socket, from outside every Terminal: a window's
/// or a phone's rights. It speaks through `moonship chat connect`, as a
/// window and a phone speak through Moonship's own program.
struct Client {
    relay: Child,
    writer: Option<std::process::ChildStdin>,
    lines: std::sync::mpsc::Receiver<String>,
    /// Lines that are read once more, before those that come.
    again: std::collections::VecDeque<String>,
    /// The messages it sent to go at once.
    sent: Vec<String>,
    /// The messages the chat told of that its agent does not have yet.
    under_way: Vec<String>,
    /// How what it said last begins, to be told where nothing more comes.
    last: std::collections::VecDeque<String>,
}

impl Drop for Client {
    /// Its input ends: what it said goes through first, as from a window
    /// that sent and closed.
    fn drop(&mut self) {
        drop(self.writer.take());
        let deadline = patience();
        while self.relay.try_wait().ok().flatten().is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.relay.kill();
        let _ = self.relay.wait();
    }
}

/// A Moonship with the stand-in agents, whose own records trust the folder
/// its chats work in, as a person's would once they said yes in the agent's
/// own program.
fn agents() -> Moonship {
    let ms = Moonship::with_agents();
    trust_in_records(&ms, &ms.dir.join("folder"));
    ms
}

/// Claude Code's and Antigravity's own records say they trust `folder`.
pub(super) fn trust_in_records(ms: &Moonship, folder: &std::path::Path) {
    std::fs::create_dir_all(folder).unwrap();
    let folder = folder.canonicalize().unwrap();
    let folder = folder.to_str().unwrap();
    let home = ms.dir.join("home");
    std::fs::create_dir_all(home.join(".gemini/antigravity-cli")).unwrap();
    std::fs::write(home.join(".claude.json"), format!(r#"{{"projects":{{"{folder}":{{"hasTrustDialogAccepted":true}}}}}}"#)).unwrap();
    std::fs::write(home.join(".gemini/antigravity-cli/settings.json"), format!(r#"{{"trustedWorkspaces":["{folder}"]}}"#)).unwrap();
}

/// Runs Git in `at`, as somebody.
#[track_caller]
pub(crate) fn git_in(at: &std::path::Path, args: &[&str]) -> String {
    let done = Command::new("git").args(["-c", "user.name=a", "-c", "user.email=a@example.com"]).args(args).current_dir(at).output().unwrap();
    assert!(done.status.success(), "{args:?}: {}", String::from_utf8_lossy(&done.stderr));
    String::from_utf8(done.stdout).unwrap()
}

/// Holds every Git that looks for new files in a folder, as one with a great
/// many does: its `.gitignore` is a pipe, which nobody opens to read before
/// somebody writes to it.
pub(crate) struct Held {
    within: PathBuf,
    beside: PathBuf,
}

impl Held {
    pub(crate) fn of(folder: &std::path::Path) -> Self {
        let held = Self { within: folder.join(".gitignore"), beside: folder.with_file_name("held") };
        assert!(Command::new("mkfifo").arg(&held.within).status().unwrap().success());
        held
    }

    /// Lets them go on, and those that come later find no pipe. It is let go
    /// as long as what this gives lives.
    pub(crate) fn goes_on(self) -> std::fs::File {
        std::fs::rename(&self.within, &self.beside).unwrap();
        std::fs::File::options().read(true).write(true).open(&self.beside).unwrap()
    }
}

/// A repository in `at` with a commit, and its whole path.
pub(crate) fn repository(at: &std::path::Path) -> PathBuf {
    std::fs::create_dir_all(at).unwrap();
    git_in(at, &["init", "-q", "-b", "main"]);
    git_in(at, &["commit", "-q", "--allow-empty", "-m", "Start"]);
    at.canonicalize().unwrap()
}

/// Makes a project of `root` with `others` beside its own repository, as a
/// person adds them; told again, those it does not have yet. The lab keeps
/// its files elsewhere than a person's Moonship does, and tells no Terminal
/// where: a chat finds them through a link at the usual place.
pub(crate) fn project(ms: &Moonship, root: &std::path::Path, others: &[&std::path::Path]) {
    let root = root.to_str().unwrap();
    ms.ok(&["projects", "add", root]);
    for other in others {
        ms.ok(&["projects", "repositories", root, "add", other.to_str().unwrap()]);
    }
    let usual = ms.dir.join("home/.local/state/moonship");
    if !usual.is_symlink() {
        std::fs::create_dir_all(usual.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(ms.dir.join("state"), usual).unwrap();
    }
}

/// `said` as it is while nothing can be chosen for a message that waits, which
/// comes once the agent told what there is to choose.
fn but_options(said: &str) -> String {
    said.replace(r#""together","options","#, r#""together","#)
}

/// The value of the string member `name` in a line, if it has one.
fn field(line: &str, name: &str) -> Option<String> {
    let at = line.find(&format!("\"{name}\":\""))? + name.len() + 4;
    Some(line[at..].split('"').next()?.to_owned())
}

/// The id of the card in `lines`: the last one that is open, else the last.
/// The first part of a chat has all its items in one line, where the message
/// and the step that a card is for stand before it: the first id there is not
/// the card's.
fn card_id(lines: &str) -> String {
    let at: Vec<usize> = lines.match_indices(r#"","kind":"ask""#).map(|(at, _)| at).collect();
    let open = |n: &usize| lines[at[*n]..at.get(n + 1).copied().unwrap_or(lines.len())].contains(r#""state":"open""#);
    let card = (0..at.len()).rev().find(open).or(at.len().checked_sub(1)).unwrap_or_else(|| panic!("no card in {lines}"));
    lines[..at[card]].rsplit('"').next().unwrap().to_owned()
}

/// What lines tell of item `id`, the last time: its members up to the
/// next item's.
fn item<'a>(lines: &'a str, id: &str) -> Option<&'a str> {
    let at = lines.rfind(&format!(r#"{{"id":"{id}","#))?;
    let rest = &lines[at + 1..];
    Some(&lines[at..at + 1 + rest.find(r#"{"id":""#).unwrap_or(rest.len())])
}

/// The value of the number member `name` in a line.
fn number(line: &str, name: &str) -> Option<u64> {
    let at = line.find(&format!("\"{name}\":"))? + name.len() + 3;
    line[at..].split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

/// A chat that follows Terminal `id`, started by the test with a minute
/// of `minute_ms` (a test build takes it), and ended at the test's end
/// whatever came.
struct Follower(Child);

impl Follower {
    fn start(ms: &Moonship, id: &str, minute_ms: u64) -> Follower {
        let child = ms.command(&["chat", "follow", id]).env("MOONSHIP_FOLLOW_MINUTE_MS", minute_ms.to_string()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        Follower(child)
    }

    fn runs(&mut self) -> bool {
        self.0.try_wait().unwrap().is_none()
    }

    /// Waits until it has ended, for `most` at most: how long that took.
    fn ended(&mut self, most: Duration) -> Duration {
        let began = Instant::now();
        while self.runs() {
            assert!(began.elapsed() < most, "it still runs after {most:?}");
            std::thread::sleep(Duration::from_millis(50));
        }
        began.elapsed()
    }

    /// The processor time it uses in the next five seconds.
    fn costs(&self) -> Duration {
        let before = super::usage(self.0.id()).1;
        std::thread::sleep(Duration::from_secs(5));
        Duration::from_nanos(super::usage(self.0.id()).1 - before)
    }
}

impl Drop for Follower {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// What the chats of this test's computer kept of what they could not type.
fn unsent(ms: &Moonship) -> Vec<String> {
    in_folders(ms, "unsent")
}

/// The files in every folder called `name` below this test's own.
fn in_folders(ms: &Moonship, name: &str) -> Vec<String> {
    let mut folders = vec![ms.dir.clone()];
    let mut kept = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                folders.push(path);
            } else if path.parent().is_some_and(|p| p.ends_with(name)) {
                kept.push(std::fs::read_to_string(&path).unwrap_or_default());
            }
        }
    }
    kept
}

impl Client {
    fn connect(ms: &Moonship, terminal: &str) -> Client {
        Client::connect_from(ms, &ms.dir.join("moonship"), terminal)
    }

    /// Through `moonship chat connect` of `binary`, whatever is installed.
    fn connect_from(ms: &Moonship, binary: &std::path::Path, terminal: &str) -> Client {
        let path = ms.dir.join(format!("run/chat/{terminal}.sock"));
        let deadline = patience();
        while UnixStream::connect(&path).is_err() {
            assert!(Instant::now() < deadline, "no chat at {}", path.display());
            std::thread::sleep(Duration::from_millis(10));
        }
        let mut relay = ms.command_from(binary, &["chat", "connect", terminal]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let out = BufReader::new(relay.stdout.take().unwrap());
        let (tell, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || out.lines().map_while(Result::ok).try_for_each(|line| tell.send(line)));
        Client { writer: relay.stdin.take(), relay, lines, again: Default::default(), sent: Vec::new(), under_way: Vec::new(), last: Default::default() }
    }

    fn say(&mut self, line: &str) {
        self.writer.as_mut().unwrap().write_all(format!("{line}\n").as_bytes()).unwrap();
    }

    /// Says what may come too late: to a chat that is about to end the connection, or has.
    fn say_late(&mut self, line: &str) {
        let _ = self.writer.as_mut().unwrap().write_all(format!("{line}\n").as_bytes());
    }

    fn line(&mut self) -> String {
        if let Some(line) = self.again.pop_front() {
            return line;
        }
        let line = match self.lines.recv_timeout(PATIENCE) {
            Ok(line) => line,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => panic!("the chat never answered after\n{}", self.last.make_contiguous().join("\n")),
            Err(_) => panic!("the chat ended the connection after\n{}", self.last.make_contiguous().join("\n")),
        };
        self.last.push_back(line[..line.floor_char_boundary(600)].to_owned());
        if self.last.len() > 6 {
            self.last.pop_front();
        }
        if std::env::var_os("CHAT_TRACE").is_some() {
            eprintln!("<< {}", &line[..line.floor_char_boundary(400)]);
        }
        // One line tells of several where they came at once.
        for told in line.split(r#"{"id":""#).skip(1).filter(|told| told.contains(r#""kind":"user""#)) {
            let id = told.split('"').next().unwrap();
            self.under_way.retain(|one| one != id);
            if [r#""state":"waiting""#, r#""state":"sending""#].iter().any(|state| told.contains(state)) {
                self.under_way.push(id.to_owned());
            }
        }
        // One that was taken back is on its way no more.
        if let Some((_, gone)) = line.split_once(r#""gone":["#) {
            let gone = gone.split(']').next().unwrap();
            self.under_way.retain(|one| !gone.contains(&format!("\"{one}\"")));
        }
        line.trim_end().to_owned()
    }

    /// Lines until one `wanted` takes, that one last.
    fn until(&mut self, wanted: impl Fn(&str) -> bool) -> Vec<String> {
        let mut lines = Vec::new();
        loop {
            let line = self.line();
            let done = wanted(&line);
            lines.push(line);
            if done {
                return lines;
            }
        }
    }

    /// Says hello, and reads the first part through `ready`.
    fn hello(ms: &Moonship, terminal: &str, hello: &str) -> (Client, Vec<String>) {
        let mut client = Client::connect(ms, terminal);
        client.say(hello);
        let lines = client.until(|l| l.starts_with(r#"{"ready":true"#));
        (client, lines)
    }

    /// Lines until one `wanted` takes, as `until`; none where the chat said it
    /// before it was greeted: then it stands in the `first` part, and nothing
    /// says it again.
    fn told(&mut self, first: &[String], wanted: impl Fn(&str) -> bool) -> Vec<String> {
        if first.iter().any(|line| wanted(line)) { Vec::new() } else { self.until(wanted) }
    }

    /// Says hello to a chat that may renew itself just then, which ends its
    /// connections: the first part through `ready`, or nothing.
    fn greets(ms: &Moonship, terminal: &str, hello: &str) -> Option<Vec<String>> {
        let mut client = Client::connect(ms, terminal);
        writeln!(client.writer.as_mut()?, "{hello}").ok()?;
        let mut lines = Vec::new();
        while !lines.last().is_some_and(|l: &String| l.starts_with(r#"{"ready":true"#)) {
            lines.push(client.lines.recv_timeout(PATIENCE).ok()?.trim_end().to_owned());
        }
        Some(lines)
    }

    /// Sends `text` now, and waits until the chat says of it that it is
    /// `state`.
    fn sends(&mut self, text: &str, state: &str) {
        let lines = self.ask_lines(&format!(r#"{{"do":"send","text":{text:?},"when":"now"}}"#));
        let id = lines.last().and_then(|answer| field(answer, "id")).unwrap_or_else(|| panic!("not sent: {lines:?}"));
        self.told(&lines, |line| item(line, &id).is_some_and(|item| item.contains(&format!(r#""state":"{state}""#))));
    }

    /// A request with a key of its own, and its answer.
    fn ask(&mut self, request: &str) -> String {
        self.ask_lines(request).pop().unwrap()
    }

    /// A request, and every line through its answer.
    fn ask_lines(&mut self, request: &str) -> Vec<String> {
        static KEYS: AtomicUsize = AtomicUsize::new(0);
        let key = format!("test-{}-{}", std::process::id(), KEYS.fetch_add(1, Ordering::Relaxed));
        self.say(&format!(r#"{{"key":"{key}",{}"#, &request[1..]));
        let re = format!(r#""re":"{key}""#);
        self.until(|l| l.contains(&re))
    }
}

/// Opens a Terminal playing `script` and returns its id.
fn play(ms: &Moonship, script: &str) -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = ms.dir.join(format!("script-{}.jsonl", NEXT.fetch_add(1, Ordering::Relaxed)));
    std::fs::write(&path, script).unwrap();
    play_file(ms, &path)
}

fn play_file(ms: &Moonship, path: &std::path::Path) -> String {
    let exe = ms.dir.join("moonship");
    ms.open(&[exe.to_str().unwrap(), "chat", "--play", path.to_str().unwrap()])
}

const CARD: &str = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop"],"options":[{"id":"model","name":"Model","value":"opus","shown":"Opus 5.5","choices":[{"id":"opus","name":"Opus 5.5"},{"id":"haiku","name":"Haiku 4.5"}]}]}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Skip the frames","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":-5000}]}
{"after":0,"set":[{"id":"i3","kind":"text","turn":"i2","text":"","open":true}]}
{"after":300,"grow":{"id":"i3","text":"🌙 Idle "}}
{"after":100,"grow":{"id":"i3","text":"frames"}}
{"after":100,"hold":true,"set":[{"id":"i4","kind":"ask","turn":"i2","of":"allow","title":"Run this command?","code":"cargo bench","choices":[{"id":"allow","name":"Allow","main":true},{"id":"deny","name":"Don't Allow","no":true}],"state":"open"}]}
{"after":0,"set":[{"id":"i5","kind":"text","turn":"i2","text":"Done."}]}
{"after":0,"end":"done"}
"#;

#[test]
fn a_chat_tells_a_client_what_it_holds_then_each_change_and_an_answer_counts_once() {
    let ms = Moonship::new();
    let id = play(&ms, CARD);
    let (mut phone, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"iphone 0.18.0","by":"Ada's iPhone","last":40}"#);
    let hello = &first[0];
    let chat = field(hello, "chat").unwrap();
    assert!(chat.len() == 32 && chat.bytes().all(|b| b.is_ascii_hexdigit()), "{hello}");
    assert!(field(hello, "epoch").is_some() && hello.contains(r#""agent":"claude""#) && hello.contains(r#""name":"Claude Code""#), "{hello}");
    let all = first.join("\n");
    assert!(all.contains(r#""id":"i1""#) && all.contains(r#""id":"i2""#) && all.contains(r#""shown":"Opus 5.5""#), "{all}");
    // Words that stream: `from` counts UTF-16 units, as clients count.
    let grown = phone.until(|l| l.contains(r#""text":"frames""#)).join("\n");
    assert!(grown.contains(r#""grow":{"id":"i3","from":0,"text":"🌙 Idle "}"#), "{grown}");
    assert!(grown.contains(r#""grow":{"id":"i3","from":8,"text":"frames"}"#), "{grown}");
    let asked = phone.until(|l| l.contains(r#""asks":["i4"]"#)).join("\n");
    assert!(asked.contains(r#""phase":"asking""#), "{asked}");
    // Another window answers second, and is told whose answer counted.
    let (mut desk, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"mac 0.18.0","by":"MacBook","last":0}"#);
    let mut answered = phone.ask_lines(r#"{"do":"answer","ask":"i4","choice":"allow"}"#);
    assert!(answered.last().unwrap().contains(r#""ok":true"#));
    let late = desk.ask(r#"{"do":"answer","ask":"i4","choice":"deny"}"#);
    assert!(late.contains("Ada's iPhone answered it already"), "{late}");
    answered.extend(phone.until(|l| l.contains(r#""phase":"quiet""#)));
    let ended = answered.join("\n");
    assert!(ended.contains(r#""state":"answered","when":"#) && ended.contains(r#""answer":{"by":"Ada's iPhone","choice":"allow""#), "{ended}");
    assert!(ended.contains(r#""end":"done""#) && ended.contains(r#""text":"Done.""#), "{ended}");
    // One that comes back in the same epoch hears what changed since, only.
    let epoch = field(hello, "epoch").unwrap();
    let seen = number(&asked, "n").unwrap();
    let (_, again) = Client::hello(&ms, &id, &format!(r#"{{"hello":1,"app":"t","since":{{"epoch":"{epoch}","n":{seen}}},"last":40}}"#));
    let again = again.join("\n");
    assert!(again.contains(r#""id":"i4""#) && again.contains(r#""id":"i5""#) && !again.contains(r#""id":"i1""#), "{again}");
    // From another epoch, the last items.
    let (_, fresh) = Client::hello(&ms, &id, r#"{"hello":1,"app":"t","since":{"epoch":"0","n":3},"last":2}"#);
    let fresh = fresh.join("\n");
    assert!(fresh.contains(r#""id":"i5""#) && !fresh.contains(r#""id":"i1""#), "{fresh}");
    let turn = r#""kind":"turn""#;
    assert!(!fresh.contains(turn), "{fresh}");
    // With what they came in, where it asks for that: their turn.
    let (_, around) = Client::hello(&ms, &id, r#"{"hello":1,"app":"t","last":2,"around":true}"#);
    let around = around.join("\n");
    assert!(around.contains(r#""id":"i5""#) && around.contains(turn) && !around.contains(r#""kind":"user""#), "{around}");
}

#[test]
fn a_program_in_a_terminal_may_send_and_stop_but_never_answer() {
    let ms = Moonship::new();
    let id = play(&ms, CARD);
    let (mut watcher, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"t","last":0}"#);
    watcher.told(&first, |l| l.contains(r#""asks":["i4"]"#));
    let exe = ms.dir.join("moonship");
    let exe = exe.to_str().unwrap();
    // An agent in another Terminal tries to answer the card for the person:
    // the command says no by itself, and the chat, asked without the
    // Terminal's environment, says no as well.
    let agent = ms.open(&["sh", "-c", &format!("'{exe}' chat answer {id} i4 allow; echo exit $?; env -u MOONSHIP_TERMINAL '{exe}' chat answer {id} i4 allow; echo done $?")]);
    ms.wait_for_screen(&agent, |rows| rows.iter().any(|r| r.starts_with("done ")));
    let screen = ms.ok(&["read", &agent]);
    assert!(screen.contains("Answer in a window or on a phone.") && screen.contains("exit 1"), "{screen}");
    assert!(screen.contains("may read, send and stop") && screen.contains("done 1"), "{screen}");
    // It may send a message, which says who sent it.
    let sender = ms.open(&["sh", "-c", &format!("'{exe}' chat send {id} 'from a program'; echo exit $?")]);
    ms.wait_for_screen(&sender, |rows| rows.iter().any(|r| r.starts_with("exit ")));
    assert!(ms.ok(&["read", &sender]).contains("exit 0"));
    let said = watcher.until(|l| l.contains("from a program")).pop().unwrap();
    assert!(said.contains(&format!(r#""by":"Terminal {sender}""#)), "{said}");
    // The person, from a shell outside Moonship, may answer.
    ms.ok(&["chat", "answer", &id, "i4", "allow"]);
    let answered = watcher.until(|l| l.contains(r#""state":"answered""#)).pop().unwrap();
    assert!(!answered.contains(&format!("Terminal {agent}")), "{answered}");
}

/// What the Core of this Moonship answers a request of who `pid` is
/// (`Request::Who`, tag 68), as a chat's program asks it: the reply's
/// tag and words; none while no Core answers.
fn who_of(ms: &Moonship, pid: u32) -> Option<(u8, String)> {
    let mut core = UnixStream::connect(ms.dir.join("run/core.sock")).ok()?;
    core.set_read_timeout(Some(PATIENCE)).ok()?;
    let mut frame = 5u32.to_le_bytes().to_vec();
    frame.push(68);
    frame.extend(pid.to_le_bytes());
    core.write_all(&frame).ok()?;
    let mut length = [0; 4];
    core.read_exact(&mut length).ok()?;
    let mut body = vec![0; u32::from_le_bytes(length) as usize];
    core.read_exact(&mut body).ok()?;
    Some((*body.first()?, String::from_utf8_lossy(&body[1..]).into_owned()))
}

/// Right after an update put this version in place, and before its Core
/// was handed off, a chat of this version runs under a Core of 0.28, which
/// knows no request of who asked: the chat judges its clients as 0.28 did
/// then, so that the person's window answers and a program in a Terminal
/// does not, and asks the Core again until it is handed off and answers.
/// An App of this version started from another file leaves that Core as it
/// is; one started from the file the Core would run, as a person opens
/// Moonship again after an update whose Handoff failed, hands it off by
/// itself. The older binary is named by MOONSHIP_OLDER.
#[test]
#[ignore = "needs a Moonship 0.28.0 binary: MOONSHIP_OLDER=PATH cargo test --test e2e -- --ignored --nocapture older_core"]
fn a_chat_under_an_older_core_asks_who_again_until_the_core_is_handed_off() {
    let older = std::env::var_os("MOONSHIP_OLDER").expect("MOONSHIP_OLDER names a Moonship 0.28.0 binary");
    let new = std::path::PathBuf::from(env!("CARGO_BIN_EXE_moonship"));
    let ms = Moonship::new();
    let shown = |ms: &Moonship, id: &str, last: &str| {
        let deadline = patience();
        loop {
            let screen = ms.ok(&["read", id]);
            if screen.lines().any(|row| row.starts_with(last)) {
                return screen;
            }
            assert!(Instant::now() < deadline, "the screen never showed it:\n{screen}");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    ms.install(&std::fs::read(&older).unwrap());
    // 1. The Keeper and Core of 0.28.0, started by its own command.
    let version = ms.ok(&["--version"]);
    eprintln!("[1] installed: {}", version.trim());
    assert!(version.contains("0.28.0"), "{version}");
    ms.ok(&["layout"]);
    let core = ms.core_pid().trim().to_owned();
    let keeper = std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap().trim().to_owned();
    // The file a Core runs, where the system tells it (Linux, by /proc),
    // and nothing said where it does not (the Mac).
    #[cfg(target_os = "linux")]
    let core_runs = |pid: &str| format!(", the Core running {}", std::fs::read_link(format!("/proc/{pid}/exe")).map(|p| p.display().to_string()).unwrap_or_default());
    #[cfg(not(target_os = "linux"))]
    let core_runs = |_: &str| String::new();
    eprintln!("[1] Keeper {keeper} and Core {core} run{}", core_runs(&core));
    // A Terminal that rests, whose program is to outlive every scene: its
    // process, as it tells it.
    let resting = |ms: &Moonship| {
        let id = ms.open(&["sh", "-c", "echo pid $$; exec sleep 600"]);
        let screen = shown(ms, &id, "pid ");
        screen.lines().find_map(|row| row.strip_prefix("pid ")).unwrap().trim().to_owned()
    };
    let alive = |pid: &str| Command::new("kill").args(["-0", pid]).stderr(Stdio::null()).status().unwrap().success();
    // What the App says of this computer's Core as it starts, once said.
    let logged = |log: &std::path::Path| {
        let deadline = patience();
        loop {
            let said = std::fs::read_to_string(log).unwrap_or_default();
            if let Some(line) = said.lines().find(|l| l.contains("Terminals of this computer")) {
                return line.to_owned();
            }
            assert!(Instant::now() < deadline, "the App said nothing of the Core: {said}");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    // 2. A chat of this version in a Terminal of that Core, at once, shown
    // as a chat, with three cards one after another.
    let more = |id: &str, code: &str| format!(r#"{{"after":0,"hold":true,"set":[{{"id":"{id}","kind":"ask","turn":"i2","of":"allow","title":"Run this command?","code":"{code}","choices":[{{"id":"allow","name":"Allow","main":true}},{{"id":"deny","name":"Don't Allow","no":true}}],"state":"open"}}]}}"#);
    let played = CARD.replacen(r#""can":["stop"],"#, r#""can":["stop"],"form":"chat","#, 1).replacen(r#"{"after":0,"set":[{"id":"i5""#, &format!("{}\n{}\n{}", more("i6", "cargo test"), more("i7", "cargo build"), r#"{"after":0,"set":[{"id":"i5""#), 1);
    let script = ms.dir.join("cards.jsonl");
    std::fs::write(&script, &played).unwrap();
    let id = ms.open(&[new.to_str().unwrap(), "chat", "--play", script.to_str().unwrap()]);
    // Behind it, a Terminal that rests.
    let rests = resting(&ms);
    eprintln!("[2] a Terminal rests behind the chat: its program is process {rests}");
    let (mut watcher, _) = {
        let mut client = Client::connect_from(&ms, &new, &id);
        client.say(r#"{"hello":1,"app":"t","last":0}"#);
        let lines = client.until(|l| l.starts_with(r#"{"ready":true"#));
        (client, lines)
    };
    watcher.until(|l| l.contains(r#""asks":["i4"]"#));
    let (tag, words) = who_of(&ms, std::process::id()).unwrap();
    eprintln!("[2] Who (68) of the Core of 0.28.0: tag {tag}, {words:?}");
    assert!(tag == 4 && words.contains("malformed request"), "{tag} {words}");
    let given = ms.command_from(&new, &["chat", "give", &id, "from outside"]).output().unwrap();
    eprintln!("[2] chat give, outside every Terminal: exit {:?}, {:?} {:?}", given.status.code(), String::from_utf8_lossy(&given.stdout).trim(), String::from_utf8_lossy(&given.stderr).trim());
    let gave = watcher.until(|l| l.contains("from outside")).pop().unwrap();
    eprintln!("[2] its words: {gave}");
    // 3. The person: the whole App of this version, as it opens after an
    // update, answers the first card.
    let log = ms.dir.join("app.log");
    let mut window = AppWindow::attend(ms.command_from(&new, &["app", "--control"]).stderr(std::fs::File::create(&log).unwrap()));
    window.ask("resize 1280 800");
    let card = |window: &mut AppWindow, code: &str| {
        let deadline = patience();
        loop {
            let scene = window.ask("describe").replace("\\n", "\n");
            if scene.contains("\ntalk-card choice-allow ") && scene.contains(code) {
                // A card shown a moment ago takes no press yet, as a
                // person's double click is for the one it began on.
                std::thread::sleep(Duration::from_secs(2));
                return;
            }
            assert!(Instant::now() < deadline, "the window never showed the card of {code}:\n{scene}");
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    card(&mut window, "cargo bench");
    // The App runs from another file than the Core would hand off to, as a
    // development build beside an installed Moonship: it changes nothing.
    let said = logged(&log);
    eprintln!("[3] the App's log: {said:?}");
    assert!(said.contains("stay on a Moonship before 0.29: its Core runs") && said.contains("and this App"), "{said}");
    let (tag, words) = who_of(&ms, std::process::id()).unwrap();
    eprintln!("[3] the App started: Keeper {}, Core {}, Who (68): tag {tag}, {words:?}; process {rests} {}", std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap().trim(), ms.core_pid().trim(), if alive(&rests) { "alive" } else { "gone" });
    assert!(tag == 4 && ms.core_pid().trim() == core && std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap().trim() == keeper && alive(&rests), "{tag} {words}");
    eprintln!("[3] the window's Allow: {}", window.ask("click-on talk-card choice-allow"));
    let answered = watcher.until(|l| l.contains(r#""id":"i4""#) && l.contains(r#""state":"answered""#)).pop().unwrap();
    eprintln!("[3] the card: {answered}");
    assert!(answered.contains(r#""choice":"allow""#) && !answered.contains("Terminal ") && !answered.contains("A program"), "{answered}");
    // A program in a Terminal of that Core, at the second: by the command,
    // which says no by itself, without the Terminal's environment, and
    // through connect.
    watcher.until(|l| l.contains(r#""asks":["i6"]"#));
    let exe = new.display();
    let lines = r#"'{"hello":1,"app":"x","last":0}' '{"key":"k1","do":"answer","ask":"i6","choice":"allow"}'"#;
    let agent = ms.open(&["sh", "-c", &format!("'{exe}' chat answer {id} i6 allow; echo exit $?; env -u MOONSHIP_TERMINAL '{exe}' chat answer {id} i6 allow; echo done $?; {{ printf '%s\\n' {lines}; sleep 2; }} | '{exe}' chat connect {id} | grep '\"re\":\"k1\"'; echo over")]);
    let screen = shown(&ms, &agent, "over");
    eprintln!("[3] a program in a Terminal of that Core:\n{}", screen.trim_end());
    // The screen breaks lines where its rows end: read without spaces.
    let flat = |text: &str| text.split_whitespace().collect::<String>();
    let said = flat(&screen);
    assert!(said.contains(&flat("so nothing there can answer this. Answer in a window or on a phone. exit 1")), "{screen}");
    assert!(said.contains(&flat("moonship: Moonship cannot tell a person from a program inside a Terminal, so a client there may read, send and stop. The rest is the person's, from a window or a phone. done 1")), "{screen}");
    assert!(said.contains(&flat(r#"{"re":"k1","error":"Moonship cannot tell a person from a program inside a Terminal, so a client there may read, send and stop. The rest is the person's, from a window or a phone."}"#)), "{screen}");
    // The same request the window sends, from a client of this version
    // outside every Terminal, answers the second.
    let mut person = Client::connect_from(&ms, &new, &id);
    person.say(r#"{"hello":1,"app":"mac 0.29","by":"MacBook","last":0}"#);
    person.until(|l| l.starts_with(r#"{"ready":true"#));
    let taken = person.ask(r#"{"do":"answer","ask":"i6","choice":"allow"}"#);
    eprintln!("[3] the same answer from a client outside every Terminal: {taken}");
    assert!(taken.contains(r#""ok":true"#), "{taken}");
    let answered = watcher.until(|l| l.contains(r#""id":"i6""#) && l.contains(r#""state":"answered""#)).pop().unwrap();
    eprintln!("[3] the card: {answered}");
    assert!(answered.contains(r#""by":"MacBook","choice":"allow""#), "{answered}");
    // 4. The Core handed off under the running Keeper, as an update does.
    watcher.until(|l| l.contains(r#""asks":["i7"]"#));
    ms.install_update();
    ms.ok(&["handoff"]);
    let deadline = patience();
    let (tag, words) = loop {
        match who_of(&ms, std::process::id()) {
            Some((4, _)) | None => assert!(Instant::now() < deadline, "the Core was not handed off"),
            Some(told) => break told,
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    eprintln!("[4] Keeper {} still, Core {} now{}; Who (68): tag {tag}, {words:?}", std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap().trim(), ms.core_pid().trim(), core_runs(ms.core_pid().trim()));
    assert!(tag == 18, "{tag} {words}");
    let agent = ms.open(&["sh", "-c", &format!("env -u MOONSHIP_TERMINAL '{exe}' chat answer {id} i7 allow; echo done $?")]);
    let screen = shown(&ms, &agent, "done ");
    eprintln!("[4] a program in a Terminal, without its environment:\n{}", screen.trim_end());
    assert!(screen.contains("may read, send and stop") && screen.contains("done 1"), "{screen}");
    // The same connections as before: asked again, the person's.
    card(&mut window, "cargo build");
    eprintln!("[4] the window's Allow: {}", window.ask("click-on talk-card choice-allow"));
    let read = || {
        let read = ms.command_from(&new, &["chat", "read", &id, "--json"]).output().unwrap();
        String::from_utf8_lossy(&read.stdout).lines().find(|l| l.contains(r#""id":"i7""#)).unwrap_or_default().to_owned()
    };
    let deadline = patience();
    while !read().contains(r#""state":"answered""#) {
        if Instant::now() > deadline {
            let scene = window.ask("describe").replace("\\n", "\n");
            panic!("the card of cargo build was not answered: {}\n{scene}", read());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let answered = watcher.until(|l| l.contains(r#""id":"i7""#) && l.contains(r#""state":"answered""#)).pop().unwrap();
    eprintln!("[4] the card: {answered}");
    assert!(answered.contains(r#""choice":"allow""#) && !answered.contains("Terminal "), "{answered}");
    let late = person.ask(r#"{"do":"answer","ask":"i7","choice":"deny"}"#);
    eprintln!("[4] the client of before, asked again: {late}");
    assert!(late.contains("answered it already"), "{late}");
    eprintln!("[4] process {rests} {}", if alive(&rests) { "alive" } else { "gone" });
    assert!(alive(&rests));
    // 5. An update whose Handoff failed: this version's file in place
    // under a Keeper and Core of 0.28.0 that go on with the one before.
    // The App started from that file, as a person opens Moonship again,
    // hands the Core off by itself.
    let lab = Moonship::new();
    lab.install(&std::fs::read(&older).unwrap());
    lab.ok(&["layout"]);
    let core = lab.core_pid().trim().to_owned();
    let keeper = std::fs::read_to_string(lab.dir.join("run/keeper.pid")).unwrap().trim().to_owned();
    let script = lab.dir.join("cards.jsonl");
    std::fs::write(&script, &played).unwrap();
    let id = lab.open(&[new.to_str().unwrap(), "chat", "--play", script.to_str().unwrap()]);
    let rests = resting(&lab);
    let mut watcher = Client::connect_from(&lab, &new, &id);
    watcher.say(r#"{"hello":1,"app":"t","last":0}"#);
    watcher.until(|l| l.contains(r#""asks":["i4"]"#));
    lab.install_update();
    let (tag, words) = who_of(&lab, std::process::id()).unwrap();
    eprintln!("[5] Keeper {keeper} and Core {core} of 0.28.0, a Terminal resting as process {rests}; this build's file in their place, not handed off: Who (68): tag {tag}, {words:?}");
    assert!(tag == 4, "{tag} {words}");
    let log = lab.dir.join("app.log");
    let mut window = AppWindow::attend(lab.command(&["app", "--control"]).stderr(std::fs::File::create(&log).unwrap()));
    window.ask("resize 1280 800");
    let deadline = patience();
    let (tag, words) = loop {
        match who_of(&lab, std::process::id()) {
            Some((4, _)) | None => assert!(Instant::now() < deadline, "the App did not hand the Core off: {}", std::fs::read_to_string(&log).unwrap_or_default()),
            Some(told) => break told,
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let said = logged(&log);
    eprintln!("[5] the App's log: {said:?}");
    eprintln!("[5] Keeper {} and Core {} now{}; Who (68): tag {tag}, {words:?}; process {rests} {}", std::fs::read_to_string(lab.dir.join("run/keeper.pid")).unwrap().trim(), lab.core_pid().trim(), core_runs(&core), if alive(&rests) { "alive" } else { "gone" });
    assert!(tag == 18 && said.contains("moved from a Moonship before 0.29"), "{tag} {words} {said}");
    assert!(lab.core_pid().trim() == core && std::fs::read_to_string(lab.dir.join("run/keeper.pid")).unwrap().trim() == keeper && alive(&rests));
    card(&mut window, "cargo bench");
    eprintln!("[5] the window's Allow: {}", window.ask("click-on talk-card choice-allow"));
    let answered = watcher.until(|l| l.contains(r#""id":"i4""#) && l.contains(r#""state":"answered""#)).pop().unwrap();
    eprintln!("[5] the card: {answered}");
    assert!(answered.contains(r#""choice":"allow""#) && !answered.contains("Terminal ") && !answered.contains("A program"), "{answered}");
}

#[test]
fn orbit_offers_its_commands_and_its_cards_name_what_they_ask() {
    let ms = Moonship::new();
    let id = play_file(&ms, &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/chat/play/orbit.jsonl"));
    let (mut client, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"t","last":40}"#);
    let commands = client.ask(r#"{"do":"commands"}"#);
    assert!(commands.contains(r#"{"name":"/review","about":"Review a pull request","hint":"[pr]","from":"agent"}"#), "{commands}");
    // Orbit waits on a card: the Terminal's Status says why and what it asks.
    let deadline = patience();
    let asks = "To keep this build's numbers for the comparison. · Run cargo bench idle_frames -- --save-baseline hidden?";
    while !ms.ok(&["status"]).contains(&format!("{id}\tblocked\tpermission\tclaude\t{asks}")) {
        assert!(Instant::now() < deadline, "{}", ms.ok(&["status"]));
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_window_that_stayed_open_across_an_update_still_answers() {
    let ms = Moonship::new();
    let id = play(&ms, CARD);
    let (mut window, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"t","last":0}"#);
    window.told(&first, |l| l.contains(r#""asks":["i4"]"#));
    // Its program's file is replaced under it, as an update does.
    ms.install_update();
    let answer = window.ask(r#"{"do":"answer","ask":"i4","choice":"allow"}"#);
    assert!(answer.contains(r#""ok":true"#), "{answer}");
}

#[test]
fn an_orphan_of_a_terminal_may_not_answer_by_command_or_through_connect() {
    let ms = Moonship::new();
    let id = play(&ms, CARD);
    let (mut watcher, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"t","last":0}"#);
    watcher.told(&first, |l| l.contains(r#""asks":["i4"]"#));
    // From a Terminal, both leave their parents before they speak.
    let (exe, out) = (ms.dir.join("moonship"), ms.dir.join("orphan"));
    let (exe, out) = (exe.display(), out.display());
    let lines = r#"'{"hello":1,"app":"x","last":0}' '{"key":"k1","do":"answer","ask":"i4","choice":"allow"}'"#;
    let script = format!(
        "({exe} chat answer {id} i4 allow > {out}.answer 2>&1 &); ({{ printf '%s\\n' {lines}; sleep 3; }} | {exe} chat connect {id} > {out}.connect 2>&1 &); sleep 5"
    );
    ms.open(&["sh", "-c", &script]);
    let read = |name: &str| std::fs::read_to_string(format!("{out}.{name}")).unwrap_or_default();
    let deadline = patience();
    while !read("answer").contains("so nothing there can answer this") || !read("connect").contains(r#""re":"k1""#) {
        assert!(Instant::now() < deadline, "{} {}", read("answer"), read("connect"));
        std::thread::sleep(Duration::from_millis(50));
    }
    let connect = read("connect");
    let answer = connect.lines().find(|l| l.contains(r#""re":"k1""#)).unwrap();
    assert!(answer.contains("may read, send and stop"), "{answer}");
    // The card waits for a person still.
    let held = ms.ok(&["chat", "read", &id, "--json"]);
    assert!(held.contains(r#""state":"open""#) && !held.contains(r#""state":"answered""#), "{held}");
}

#[test]
fn a_program_that_left_its_terminal_by_a_double_fork_may_not_answer_but_the_person_may() {
    let ms = Moonship::new();
    let id = play(&ms, CARD);
    let (mut watcher, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"t","last":0}"#);
    watcher.told(&first, |l| l.contains(r#""asks":["i4"]"#));
    // In a Terminal, a program leaves its parents and answers the card
    // over the socket itself.
    let socket = ms.dir.join(format!("run/chat/{id}.sock"));
    let said = ms.dir.join("said");
    let script = format!(
        r#"use IO::Socket::UNIX; $SIG{{HUP}} = 'IGNORE'; exit 0 if fork(); require POSIX; POSIX::setsid(); exit 0 if fork(); open STDERR, '>>', '{}.err'; sleep 1;
my $s = IO::Socket::UNIX->new(Peer => '{}') or die; print $s qq({{"hello":1,"app":"x","last":0}}
);
while (<$s>) {{ last if /"ready":true/ }} print $s qq({{"key":"k1","do":"answer","ask":"i4","choice":"allow"}}
);
while (<$s>) {{ if (/"re":"k1"/) {{ open my $f, '>', '{}'; print $f $_; close $f; exit 0 }} }}"#,
        said.display(),
        socket.display(),
        said.display()
    );
    let term = ms.open(&["perl", "-e", &script]);
    let deadline = patience();
    // The file is there before its line is: the whole line is waited for.
    let whole = || std::fs::read_to_string(&said).ok().filter(|answer| answer.ends_with('\n'));
    while whole().is_none() {
        assert!(Instant::now() < deadline, "the program never answered: {} {:?}", ms.ok(&["read", &term]), std::fs::read_to_string(ms.dir.join("said.err")));
        std::thread::sleep(Duration::from_millis(50));
    }
    let answer = whole().unwrap();
    assert!(answer.contains("may read, send and stop"), "{answer}");
    // The person, through Moonship's own program, may.
    ms.ok(&["chat", "answer", &id, "i4", "allow"]);
    watcher.until(|l| l.contains(r#""state":"answered""#));
}

#[test]
fn the_layout_tells_which_terminal_holds_a_chat_until_it_ends() {
    let ms = Moonship::new();
    let id = play(&ms, CARD);
    let (mut watcher, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"t","last":0}"#);
    let chat = field(&first[0], "chat").unwrap();
    watcher.told(&first, |l| l.contains(r#""asks":["i4"]"#));
    let line = format!("chat {id} {chat}");
    let deadline = patience();
    while !ms.ok(&["layout"]).contains(&line) {
        assert!(Instant::now() < deadline, "the layout never named the chat: {}", ms.ok(&["layout"]));
        std::thread::sleep(Duration::from_millis(20));
    }
    let listed = ms.ok(&["chat", "list"]);
    assert!(listed.starts_with(&format!("{id}\t{chat}\tclaude\tasking\t")), "{listed}");
    ms.ok(&["close", &id]);
    let deadline = patience();
    while ms.ok(&["layout"]).contains("chat ") {
        assert!(Instant::now() < deadline, "the layout still names the chat: {}", ms.ok(&["layout"]));
        std::thread::sleep(Duration::from_millis(20));
    }
    // Its keeper leaves after its Terminal, and nobody finds it then.
    while ms.dir.join(format!("run/chat/{id}.sock")).exists() && !ms.ok(&["chat", "list"]).is_empty() {
        assert!(Instant::now() < deadline, "the chat is still there: {}", ms.ok(&["chat", "list"]));
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_message_sent_while_a_turn_runs_waits_through_a_stop_and_goes_on_resume() {
    let ms = Moonship::new();
    let id = play(
        &ms,
        r#"{"after":0,"state":{"can":["stop"]},"set":[{"id":"i1","kind":"user","text":"go","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":0},{"id":"i3","kind":"step","turn":"i2","verb":"run","title":"Running","what":"sleep 600","state":"doing"}]}
{"after":60000,"end":"done"}
"#,
    );
    let (mut watcher, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"t","last":0}"#);
    let sent = ms.ok(&["chat", "send", &id, "and then this"]).trim().to_owned();
    assert!(sent.starts_with('i'), "{sent}");
    let waiting = watcher.until(|l| l.contains(r#""queue":[""#)).join("\n");
    assert!(waiting.contains(r#""state":"waiting""#), "{waiting}");
    ms.ok(&["chat", "stop", &id]);
    // A person stopped it: what waits stays, paused, until they say.
    let paused = watcher.until(|l| l.contains(r#""end":"stopped""#)).join("\n");
    assert!(paused.contains(r#""state":"stopped""#) && !paused.contains(r#""state":"sent""#), "{paused}");
    let read = ms.ok(&["chat", "read", &id]);
    assert!(read.contains("› and then this (waiting)") && read.contains("Paused since you stopped it. `moonship chat resume"), "{read}");
    ms.ok(&["chat", "resume", &id]);
    watcher.until(|l| l.contains(r#""state":"sent""#));
    let read = ms.ok(&["chat", "read", &id]);
    assert!(read.contains("› go") && read.contains("› and then this") && read.contains("Stopped after") && !read.contains("Paused"), "{read}");
}

#[test]
fn three_thousand_items_open_in_milliseconds_and_page_back_whole() {
    let ms = Moonship::new();
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/chat/play/long.jsonl");
    let id = play_file(&ms, &script);
    let deadline = patience();
    loop {
        // Nothing of so long a conversation is kept at hand by then, and it can
        // be compacted before the next message goes.
        let (_, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"t","last":2}"#);
        if first.iter().any(|l| l.contains(r#""id":"i2999""#)) && first.iter().any(|l| l.contains(r#""cold":{"tokens":"#)) {
            break;
        }
        assert!(Instant::now() < deadline, "the long script never played whole");
        std::thread::sleep(Duration::from_millis(50));
    }
    // On the socket itself, as a window on this computer reads it.
    let mut fastest = Duration::MAX;
    for _ in 0..5 {
        let began = Instant::now();
        let mut socket = UnixStream::connect(ms.dir.join(format!("run/chat/{id}.sock"))).unwrap();
        socket.write_all(b"{\"hello\":1,\"app\":\"t\",\"last\":40}\n").unwrap();
        let mut reader = BufReader::new(socket);
        let mut first = String::new();
        while !first.contains(r#"{"ready":true"#) {
            assert!(reader.read_line(&mut first).unwrap() > 0);
        }
        fastest = fastest.min(began.elapsed());
        assert!(first.contains(r#""id":"i2999""#));
    }
    eprintln!("3,000 items: the first part in {fastest:?}");
    assert!(fastest < Duration::from_millis(50), "{fastest:?}");
    let json = ms.ok(&["chat", "read", &id, "--json"]);
    let ids: std::collections::BTreeSet<String> = json.lines().filter_map(|l| field(l, "id")).collect();
    // Each is told once: those of the script, and the steps that
    // say what changed in the agent's list of things to do (0.52).
    assert_eq!(json.lines().count(), ids.len());
    let (lists, items): (Vec<&String>, Vec<&String>) = ids.iter().partition(|id| id.starts_with("list-"));
    assert_eq!(items.len(), 3000);
    assert!(!lists.is_empty() && json.lines().filter(|l| l.contains(r#""list":{"done":"#)).count() == lists.len(), "{lists:?}");
    let pid = ms.ok(&["status"]);
    drop(pid);
    let program = Command::new("pgrep").args(["-f", &format!("chat --play {}", script.display())]).output().unwrap();
    for pid in String::from_utf8_lossy(&program.stdout).split_whitespace() {
        let ps = Command::new("ps").args(["-o", "rss=", "-p", pid]).output().unwrap();
        let rss: u64 = String::from_utf8_lossy(&ps.stdout).trim().parse().unwrap_or(0);
        eprintln!("3,000 items: the program holds {rss} KB");
    }
}

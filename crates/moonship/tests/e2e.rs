//! Moonship's end-to-end seam: the `moonship` command, driven the way a person
//! or an agent drives it, with real processes and real terminals.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use patience::{PATIENCE, at_once, comes, patience, rest};

#[macro_use]
#[path = "../src/version.rs"]
mod version;

const SYSTEM_FONT_SETTING: &str = if cfg!(target_os = "linux") { "font = monospace" } else { "font = SF Mono" };
/// Talking's lines, by default: on a Mac the Mac's own recognizer hears;
/// on Linux nobody is chosen yet (voice, 0.30).
const VOICE_SETTINGS: &[&str] = if cfg!(target_os = "macos") {
    &["voice = on", "voice-language = keyboard", "voice-key = press-or-hold", "voice-sends = off", "voice-silence = 30", "voice-words =", "voice-hears = apple", "voice-models =", "voice-server =", "voice-microphone =", "voice-tidy = fillers"]
} else {
    &["voice = on", "voice-language = keyboard", "voice-key = press-or-hold", "voice-sends = off", "voice-silence = 30", "voice-words =", "voice-hears =", "voice-models =", "voice-server =", "voice-microphone =", "voice-tidy = fillers"]
};

/// One isolated Moonship: its own copy of the binary and its own runtime
/// directory, so tests never touch each other or a real Moonship.
struct Moonship {
    dir: PathBuf,
    /// Whether its commands find the stand-in agents, and no real agent,
    /// on their PATH.
    agents: bool,
    /// The user's shell where a test needs one that reads its startup
    /// files: else the lab's, which reads none.
    shell: Option<&'static str>,
    /// How many updates were put beside it.
    updates: AtomicUsize,
}

/// Writes a program. On Linux only a short-lived child opens the file for
/// writing: a test that forks meanwhile cannot inherit the descriptor and
/// make exec fail with ETXTBSY.
fn write_program(path: &std::path::Path, contents: &[u8]) {
    use std::os::unix::fs::PermissionsExt;
    if cfg!(target_os = "linux") {
        let mut child = Command::new("/bin/sh").args(["-c", "exec cat > \"$0\""]).arg(path).stdin(Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(contents).unwrap();
        assert!(child.wait().unwrap().success());
    } else {
        std::fs::write(path, contents).unwrap();
    }
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A perl of which a computer tells the variables it was started with, as it
/// does of an agent's program: a Mac tells nothing of those of its own programs,
/// perl among them, and there it is a copy.
fn telling_perl(ms: &Moonship) -> String {
    if cfg!(not(target_os = "macos")) {
        return "/usr/bin/perl".to_owned();
    }
    let own = ms.dir.join("perl");
    if !own.exists() {
        std::fs::copy("/usr/bin/perl", &own).unwrap();
    }
    own.display().to_string()
}

/// The stand-in `script` of an agent, run by that perl.
fn telling(ms: &Moonship, script: &str) -> String {
    format!("#!{}{}", telling_perl(ms), script.strip_prefix("#!/usr/bin/perl").expect("a script of the system's perl"))
}

/// What keeps the computer awake, for a test: it tells that it was
/// started, and lasts as long as the real one would, until the program it
/// holds for ends (`caffeinate -i -w PID`), or what it runs does
/// (`systemd-inhibit … cat`).
const AWAKE: &str = "#!/bin/sh\necho $$ $PPID >> \"$HOME/awake.pids\"\necho \"$@\" >> \"$HOME/awake.args\"\ncase \"$1\" in\n  --*) shift 4; exec \"$@\" ;;\n  *) while [ \"$#\" -gt 0 ] && [ \"$1\" != -w ]; do shift; done; while kill -0 \"$2\" 2>/dev/null; do sleep 0.1; done ;;\nesac\n";

impl Moonship {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        // Short on purpose: a Unix socket path must fit in 104 bytes on macOS.
        let dir = std::env::temp_dir().join(format!("ms-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        program::place(&dir.join("moonship"), 0);
        Self { dir, agents: false, shell: None, updates: AtomicUsize::new(0) }
    }

    /// A Moonship whose commands find the stand-in agents on their PATH
    /// and no real agent, and whose user's shell reads no startup file: a
    /// login shell that read the system's would put the system's folders
    /// first, where the real agents may be.
    fn with_agents() -> Self {
        let mut ms = Self::new();
        ms.agents = true;
        ms.stand_ins();
        ms
    }

    fn stand_ins(&self) {
        for (path, script) in STAND_INS {
            let path = self.dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            write_program(&path, script.as_bytes());
        }
    }

    /// The stand-in keeps the computer awake for the Core started from now
    /// on, and for its chats: the processes it ran as, alive or not, each
    /// with the process that started it.
    fn awake(&self) -> impl Fn() -> Vec<String> + use<> {
        let tool = self.dir.join("awake");
        write_program(&tool, AWAKE.as_bytes());
        std::fs::write(self.dir.join("awake-tool"), tool.to_str().unwrap()).unwrap();
        let pids = self.dir.join("home/awake.pids");
        move || std::fs::read_to_string(&pids).unwrap_or_default().lines().map(str::to_owned).collect()
    }

    /// The installed binary: the one a Core is started from, and the one a
    /// Handoff executes.
    fn command(&self, args: &[&str]) -> Command {
        self.command_from(&self.dir.join("moonship"), args)
    }

    /// The binary cargo built, whatever is installed at the moment.
    fn build_command(&self, args: &[&str]) -> Command {
        self.command_from(env!("CARGO_BIN_EXE_moonship").as_ref(), args)
    }

    fn command_from(&self, binary: &std::path::Path, args: &[&str]) -> Command {
        let mut command = Command::new(binary);
        // Run inside a Moonship Terminal, the suite must not open its
        // Terminals as that Terminal's Helpers.
        // A home of its own, and a shell that reads nothing of the user's:
        // the shells the App opens must leave the user's home alone.
        let home = self.dir.join("home");
        std::fs::create_dir_all(&home).unwrap();
        // Where no other folder is given it is this one: what the window
        // tells of a workspace must not depend on the checkout the suite
        // runs in, nor Git and GitHub be asked about it.
        let folder = self.dir.join("folder");
        std::fs::create_dir_all(&folder).unwrap();
        let system = self.dir.join("system-bin");
        std::fs::create_dir_all(&system).unwrap();
        // The user's shell: one that reads no startup file, the system's
        // either. A login shell that read /etc/profile would put the
        // folders of /etc/paths.d before the test's own, Homebrew's among
        // them, where the real agents may be. A test that needs the
        // user's startup files says so itself.
        let shell = self.dir.join("shell/sh");
        if !shell.exists() {
            std::fs::create_dir_all(shell.parent().unwrap()).unwrap();
            write_program(&shell, STAND_INS[0].1.as_bytes());
        }
        command
            .args(args)
            .current_dir(folder)
            .env("MOONSHIP_RUNTIME_DIR", self.dir.join("run"))
            .env("MOONSHIP_SETTINGS", self.dir.join("config").join("settings"))
            // No talking: on Linux it would find the system's recorder.
            .env("MOONSHIP_RECORDER", "none")
            // Nothing is read aloud but by a test's own silent voice.
            .env("MOONSHIP_ALOUD", "none")
            .env("MOONSHIP_RESTORE", self.dir.join("state").join("restore"))
            // Where a test says at which step a process ends, or has the disk
            // refuse.
            .env("MOONSHIP_TEST_FALL", self.dir.join("fall"))
            // And where its computer goes down.
            .env("MOONSHIP_TEST_DOWN", self.dir.join("down"))
            // The clock of scheduled tasks runs in this Core, beside its own
            // restore file, and looks a second after it starts.
            .env("MOONSHIP_TASKS_CLOCK", "on")
            .env("MOONSHIP_TASKS_SETTLE", "1")
            // The editors Open In finds: none but a test's stand-ins, never
            // those of whoever runs the tests.
            .env("MOONSHIP_EDITORS", self.dir.join("editors"))
            // Nothing keeps the computer awake for a test, but the
            // stand-in one names in `awake-tool`.
            .env("MOONSHIP_AWAKE_TOOL", std::fs::read_to_string(self.dir.join("awake-tool")).unwrap_or_default().trim())
            // And for as long after the last agent stopped as `awake-after`
            // says, in milliseconds, or a minute.
            .env("MOONSHIP_AWAKE_AFTER_MS", std::fs::read_to_string(self.dir.join("awake-after")).unwrap_or_default().trim())
            // Nothing looks by itself for what is newer, but where
            // `looks-after` says how many milliseconds after the start.
            .env("MOONSHIP_LOOKS_AFTER", std::fs::read_to_string(self.dir.join("looks-after")).unwrap_or_default().trim())
            .env("HOME", &home)
            .env("SHELL", self.shell.map_or(shell, PathBuf::from))
            // A folder for the addresses that tell the newest version of
            // each agent: no test asks the network.
            .env("MOONSHIP_AGENT_RELEASES", self.dir.join("releases"))
            .env("MOONSHIP_AGENT_INSTALLS", self.dir.join("installs"))
            .env_remove("MOONSHIP_TERMINAL")
            // An agent may run the tests: they are not its commands.
            .env_remove("CODEX_THREAD_ID")
            .env_remove("CLAUDE_JOB_DIR")
            .env_remove("CLAUDE_CODE_SESSION_KIND")
            // Where Claude Code, Codex, OpenCode, Pi and Ghostty keep their
            // settings when told: the user's, which the home of its own
            // must not lead past.
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("CODEX_HOME")
            .env_remove("OPENCODE_CONFIG_DIR")
            .env_remove("PI_CODING_AGENT_DIR")
            .env_remove("XDG_CONFIG_HOME")
            // The system's own folders: never those where the real agents
            // are, which the page new work starts on and the picker "+"
            // opens ask for their models, the bar for their versions, and
            // a resume would find and run. Not the
            // Finder's whole PATH either, to which Moonship adds Homebrew's.
            .env("PATH", "/usr/bin:/bin")
            // And where a test gives it the Finder's PATH all the same,
            // the folders it adds are this one of the test's own, empty
            // unless the test puts a stand-in there.
            .env("MOONSHIP_TEST_SYSTEM_BIN", system);
        // Nor the folders the agents' installers name.
        for folder in [
            "XDG_STATE_HOME", "XDG_DATA_HOME", "HOMEBREW_PREFIX", "NVM_BIN", "NVM_DIR", "FNM_MULTISHELL_PATH", "FNM_DIR", "VOLTA_HOME", "MISE_DATA_DIR", "ASDF_DATA_DIR",
            "PNPM_HOME", "NPM_CONFIG_PREFIX", "npm_config_prefix", "YARN_PREFIX", "BUN_INSTALL", "DENO_INSTALL", "CARGO_HOME",
        ] {
            command.env_remove(folder);
        }
        // And what a program it starts without Moonship's own variables
        // finds, in the test's folder.
        sealed::seal(&mut command, &self.dir, &home);
        // How long a Core has to come up, where `rise` says so.
        if let Ok(rise) = std::fs::read_to_string(self.dir.join("rise")) {
            command.env("MOONSHIP_TEST_RISE", rise);
        }
        // The stand-ins first, where there are.
        if self.agents {
            command.env("PATH", format!("{}:/usr/bin:/bin:/usr/sbin:/sbin", self.dir.join("bin").display()));
        }
        command
    }

    /// Runs a command to its end, within two minutes: under a Core or a
    /// Keeper that never answers, it fails the test instead of hanging it.
    fn run(&self, args: &[&str]) -> Output {
        // A concurrent fork can briefly inherit the write descriptor of a
        // just-copied fixture until exec closes it. Linux reports ETXTBSY.
        let child = started::started(|| self.command(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()).unwrap();
        let pid = child.id().to_string();
        let (send, done) = std::sync::mpsc::channel();
        std::thread::spawn(move || send.send(child.wait_with_output()));
        match done.recv_timeout(Duration::from_secs(120)) {
            Ok(output) => output.unwrap(),
            Err(_) => {
                // Not yet waited for, so the number is still its own.
                let _ = Command::new("kill").args(["-9", &pid]).status();
                panic!("`moonship {}` did not end within two minutes", args.join(" "));
            }
        }
    }

    /// Starts `moonship watch <id>` and returns once it is watching. Its
    /// output is left unread until the caller reads it.
    fn watch(&self, id: &str) -> Child {
        self.watch_to(id, Stdio::piped())
    }

    /// Like `watch`, with the watcher's output going to `stdout`.
    fn watch_to(&self, id: &str, stdout: impl Into<Stdio>) -> Child {
        let mut watcher = self.command(&["watch", id]).stdout(stdout).stderr(Stdio::piped()).spawn().unwrap();
        let mut line = String::new();
        BufReader::new(watcher.stderr.as_mut().unwrap()).read_line(&mut line).unwrap();
        assert!(line.contains("watching"), "the watcher said: {line}");
        watcher
    }

    /// Runs a command that must succeed, and returns what it printed.
    fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "`moonship {}` failed: {err}", args.join(" "));
        String::from_utf8(out.stdout).unwrap()
    }

    /// Opens a Terminal running `command` and returns its id.
    fn open(&self, command: &[&str]) -> String {
        let args: Vec<&str> = ["open", "--"].iter().chain(command).copied().collect();
        self.ok(&args).trim().to_owned()
    }

    /// Puts a new copy of the binary in place the way an update must: a new
    /// file renamed over the old path (ADR-0005).
    fn install_update(&self) {
        let new = self.dir.join("moonship.new");
        if !new.exists() {
            self.fetch_update();
        }
        std::fs::rename(&new, self.dir.join("moonship")).unwrap();
    }

    /// Puts that copy beside it, for `install_update` to put in place at
    /// once: a test in which a program looks for it a moment after does this
    /// first.
    fn fetch_update(&self) {
        // The first two are what is installed, and what a test puts beside it.
        program::place(&self.dir.join("moonship.new"), 2 + self.updates.fetch_add(1, Ordering::Relaxed));
    }

    /// Installs any executable as the next version, the same way.
    fn install(&self, contents: &[u8]) {
        let new = self.dir.join("moonship.new");
        write_program(&new, contents);
        std::fs::rename(&new, self.dir.join("moonship")).unwrap();
    }

    /// `moonship wait <id>`, bounded: an exit that is never reported fails
    /// the test instead of hanging it.
    fn exit_code(&self, id: &str) -> Option<i32> {
        let mut wait = self.command(&["wait", id]).spawn().unwrap();
        let deadline = patience();
        loop {
            if let Some(status) = wait.try_wait().unwrap() {
                return status.code();
            }
            if Instant::now() > deadline {
                wait.kill().unwrap();
                panic!("the exit of terminal {id} was never reported");
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn core_pid(&self) -> String {
        std::fs::read_to_string(self.dir.join("run/core.pid")).unwrap()
    }

    /// A program started now must see its terminal and nothing else of the
    /// Core: no socket, no lock, no other Terminal.
    fn assert_programs_inherit_nothing(&self) {
        let id = self.open(&["sh", "-c", "ls -l /dev/fd/; echo listed"]);
        self.wait_for_screen(&id, |rows| rows.contains(&"listed"));
        let listing = self.ok(&["read", &id]);
        let inherited = listing.lines().any(|row| {
            let fd = row.split_whitespace().last().and_then(|f| f.parse::<u32>().ok());
            // Beyond 0, 1 and 2, `ls` sees only the directories it opened.
            fd.is_some_and(|fd| fd > 2) && !row.starts_with('d')
        });
        assert!(!inherited, "a program inherited the Core's files:\n{listing}");
    }

    /// Waits until the Terminal's screen shows what `wanted` looks for. A
    /// busy Mac takes seconds to start a program it has not seen before, as
    /// every stand-in of a test is.
    fn wait_for_screen(&self, id: &str, mut wanted: impl FnMut(&[&str]) -> bool) {
        let deadline = patience();
        loop {
            let began = Instant::now();
            let screen = self.ok(&["read", id]);
            let rows: Vec<&str> = screen.lines().collect();
            if wanted(&rows) {
                return;
            }
            assert!(Instant::now() < deadline, "the screen never showed it:\n{screen}");
            rest(began);
        }
    }
}

/// The App, showing a Terminal in a window it never shows, obeying the
/// lines it is given: it never takes focus.
struct AppWindow {
    child: Child,
    replies: std::sync::mpsc::Receiver<String>,
    /// How it was started, for a window that macOS refuses, once: until it
    /// has answered.
    again: Option<Command>,
}

impl AppWindow {
    /// Starts an App that is driven by lines.
    fn attend(command: &mut Command) -> AppWindow {
        let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let (tell, replies) = std::sync::mpsc::channel();
        std::thread::spawn(move || lines.map_while(Result::ok).try_for_each(|line| tell.send(line)));
        AppWindow { child, replies, again: Some(refused::like(command)) }
    }

    fn open(ms: &Moonship, id: &str) -> AppWindow {
        AppWindow::attend(&mut ms.command(&["app", id, "--control"]))
    }

    fn open_from(ms: &Moonship, bin: &std::path::Path, id: &str) -> AppWindow {
        AppWindow::attend(&mut ms.command_from(bin, &["app", id, "--control"]))
    }

    /// Gives the App a line, and returns its answer. One that has none
    /// fails the test instead of holding up all the others; an App that has
    /// ended answers nothing.
    #[track_caller]
    fn ask(&mut self, line: &str) -> String {
        let answer = self.answer(line);
        // Whether it is on screen and has the keys a window takes in only
        // after it has answered. What a test does then outside of it, such as
        // an Agent that comes to wait, must not overtake that: its next
        // answer comes after it.
        let at = if line.starts_with("window ") { line.match_indices(' ').nth(1).map_or(0, |(at, _)| at + 1) } else { 0 };
        if ["visible ", "focus "].iter().any(|word| line[at..].starts_with(word)) {
            self.answer(&format!("{}untold", &line[..at]));
        }
        answer
    }

    #[track_caller]
    fn answer(&mut self, line: &str) -> String {
        let given = writeln!(self.child.stdin.as_mut().unwrap(), "{line}");
        let again = self.again.take();
        match given.map_or(Err(std::sync::mpsc::RecvTimeoutError::Disconnected), |()| self.replies.recv_timeout(Duration::from_secs(60))) {
            Ok(reply) => reply.trim_end().to_owned(),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => match again {
                Some(mut again) if refused::refused(&mut self.child) => {
                    *self = AppWindow::attend(&mut again);
                    self.again = None;
                    self.answer(line)
                }
                _ => String::new(),
            },
            Err(_) => panic!("{line}: no answer"),
        }
    }

    /// What the window shows, as its pixels.
    fn frame(&mut self, ms: &Moonship) -> (usize, usize, Vec<u8>) {
        let png = ms.dir.join("window.png");
        assert_eq!(self.ask(&format!("frame {}", png.display())), "ok");
        desktop::png::read(&png).unwrap()
    }

    /// The first frame whose pixels are as `wanted`: the window shows the
    /// screen's changes as they come.
    #[track_caller]
    fn frame_until(&mut self, ms: &Moonship, wanted: impl Fn(&[u8]) -> bool) -> (usize, usize, Vec<u8>) {
        let deadline = patience();
        loop {
            let began = Instant::now();
            let frame = self.frame(ms);
            if wanted(&frame.2) {
                return frame;
            }
            assert!(Instant::now() < deadline, "the window never showed it");
            rest(began);
        }
    }
}

/// How many points wide the App's window is as it opens.
const APP_WIDTH: usize = 1280;

/// What the App says it draws, each thing's place in pixels of the window:
/// lines of `describe` such as `row 3 16 92 532 64`.
struct Described(Vec<(String, String, [usize; 4])>);

impl Described {
    fn find(&self, kind: &str, id: &str) -> Option<[usize; 4]> {
        self.0.iter().find(|(k, i, _)| k == kind && i == id).map(|&(_, _, rect)| rect)
    }

    fn center(&self, kind: &str, id: &str) -> (usize, usize) {
        let [x, y, w, h] = self.find(kind, id).unwrap_or_else(|| panic!("no {kind} {id} in {:?}", self.0));
        (x + w / 2, y + h / 2)
    }
}

impl AppWindow {
    /// The App itself: the Sidebar and the Main area.
    fn open_app(ms: &Moonship) -> AppWindow {
        AppWindow::attend(&mut ms.command(&["app", "--control"]))
    }

    fn describe(&mut self) -> Described {
        let reply = self.ask("describe");
        let text = reply.strip_prefix("ok").unwrap_or_else(|| panic!("describe: {reply}")).trim_start().replace("\\n", "\n");
        Described(
            text.lines()
                // What a question says has no place of its own, nor have the
                // rows of the list in the order of their numbers, and what is
                // said of its computer has no name (`described_text` has it).
                .filter(|line| !line.is_empty() && !line.starts_with("numbered ") && !line.starts_with("link ") && !line.split(' ').next().unwrap().ends_with("-says"))
                .filter_map(|line| {
                    let words: Vec<&str> = line.split(' ').collect();
                    // A line with no rectangle, such as `files tree-hidden`,
                    // has no place in the window.
                    if words.len() < 6 {
                        return None;
                    }
                    let rect = [2, 3, 4, 5].map(|i| words[i].parse::<i64>().unwrap_or_else(|_| panic!("bad rectangle in {line:?}")));
                    // A row scrolled away above is nowhere in the window.
                    let rect = rect.iter().all(|n| *n >= 0).then(|| rect.map(|n| n as usize))?;
                    Some((words[0].to_owned(), words[1].to_owned(), rect))
                })
                .collect(),
        )
    }

    /// What the App describes once it describes what `wanted` waits for.
    fn describe_until(&mut self, wanted: impl Fn(&Described) -> bool) -> Described {
        let deadline = patience();
        loop {
            let began = Instant::now();
            let described = self.describe();
            if wanted(&described) {
                return described;
            }
            assert!(Instant::now() < deadline, "the App never described it: {:?}", described.0);
            rest(began);
        }
    }

    /// The rows that ⌘1 to ⌘9 go to, in their order. The pointer moves
    /// first: from then on each keeps its place in the list.
    fn numbered(&mut self) -> Vec<String> {
        assert_eq!(self.ask("mouse move 0 1600 900"), "ok");
        let text = described_text(self);
        text.lines().find_map(|line| line.strip_prefix("numbered ")).unwrap_or_else(|| panic!("no row has a number: {text}")).split(' ').map(str::to_owned).collect()
    }

    /// Waits until the App has heard of what runs in each Terminal, which
    /// it is told a moment after that they are there. What an agent came to
    /// before that is no news to it, as what it came to before the App
    /// opened.
    fn hears_of_all(&mut self) {
        let deadline = patience();
        while self.ask("untold") != "ok 0" {
            assert!(Instant::now() < deadline, "the App never heard of all: {}", self.ask("untold"));
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn click_at(&mut self, (x, y): (usize, usize)) {
        assert_eq!(self.ask(&format!("click {x} {y}")), "ok");
    }

    /// Presses the left button at `from` and drags to `to` in steps,
    /// holding it.
    fn drag_holding(&mut self, from: (usize, usize), to: (usize, usize)) {
        assert_eq!(self.ask(&format!("mouse down 0 {} {}", from.0, from.1)), "ok");
        for step in 1..=8 {
            let at = |a: usize, b: usize| (a as f64 + (b as f64 - a as f64) * f64::from(step) / 8.0).round() as usize;
            assert_eq!(self.ask(&format!("mouse drag 0 {} {}", at(from.0, to.0), at(from.1, to.1))), "ok");
        }
    }

    fn let_go(&mut self, (x, y): (usize, usize)) {
        assert_eq!(self.ask(&format!("mouse up 0 {x} {y}")), "ok");
    }

    /// Presses the left button at `from`, drags to `to` in steps, and
    /// returns what the App describes there, before letting go.
    fn drag(&mut self, from: (usize, usize), to: (usize, usize)) -> Described {
        self.drag_holding(from, to);
        let described = self.describe();
        self.let_go(to);
        described
    }

    /// The frames the App has drawn.
    fn frames(&mut self) -> usize {
        self.counts().0
    }

    /// The frames the App has drawn, the keys whose echo it drew, and the
    /// reads of output its Panes made.
    fn counts(&mut self) -> (usize, usize, u64) {
        let stats = self.ask("stats");
        let mut words = stats.split(' ').skip(2);
        let count = |list: Option<&str>| list.map_or(0, |list| list.split(',').filter(|time| !time.is_empty()).count());
        (count(words.next()), count(words.next()), words.next().and_then(|reads| reads.parse().ok()).unwrap_or(0))
    }

    /// The frames the App drew on its own, having drawn all it was woken
    /// for. A question wakes it, and it draws what it left undrawn after
    /// answering: asked twice a moment apart, with no output read in
    /// between, it drew no frame in between.
    fn drew_alone(&mut self) -> usize {
        let deadline = patience();
        loop {
            let (frames, _, reads) = self.counts();
            std::thread::sleep(Duration::from_millis(100));
            let (again, _, read) = self.counts();
            if read == reads {
                assert_eq!(again, frames, "the App drew a change only once asked");
                return frames;
            }
            assert!(Instant::now() < deadline, "output kept coming");
        }
    }

    /// Waits for the App to stop drawing: nothing it shows moves, and the
    /// files beside the Terminals, which a busy computer is slow to list,
    /// are there.
    fn settles(&mut self) {
        let deadline = patience();
        loop {
            let before = self.frames();
            std::thread::sleep(Duration::from_millis(300));
            if self.frames() == before && self.describe().find("explorer", "loading").is_none() {
                return;
            }
            assert!(Instant::now() < deadline, "the App never stopped drawing");
        }
    }

    /// Waits until Terminal `id` has the size of the Pane at `rect`, a whole
    /// number of `cell`s, and the window shows it there as render draws it.
    fn shows_as_rendered(&mut self, ms: &Moonship, id: &str, [x, y, width, height]: [usize; 4], (cw, ch): (usize, usize)) {
        let (cols, rows) = (width / cw, height / ch);
        let deadline = patience();
        loop {
            let png = ms.dir.join("pane.png");
            ms.ok(&["render", id, png.to_str().unwrap()]);
            let (rendered_width, rendered_height, rendered) = desktop::png::read(&png).unwrap();
            if (rendered_width, rendered_height) == (cols * cw, rows * ch) {
                let (frame_width, _, pixels) = self.frame(ms);
                let row_bytes = cols * cw * 4;
                if (0..rows * ch).all(|r| pixels[((y + r) * frame_width + x) * 4..][..row_bytes] == rendered[r * row_bytes..][..row_bytes]) {
                    return;
                }
            }
            assert!(Instant::now() < deadline, "terminal {id} never showed at {x},{y} as render draws it, {cols} by {rows}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for AppWindow {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let _ = self.child.wait();
    }
}

impl Drop for Moonship {
    fn drop(&mut self) {
        let differs = reads_back::differs(&self.dir, &self.dir.join("run/core.pid"), |args| self.build_command(args).stdin(Stdio::null()).output().unwrap());
        // End this Moonship through its own command, then make sure its
        // Keeper is gone: a Core can answer and still fail to reach its
        // Keeper, as when a broken test has garbled the link between them.
        // Whatever still runs is ended by the pid it recorded, and only if
        // it still runs from this test's directory: a pid file can outlive
        // its process, and the number be reused. Never by name: other
        // multiplexers and a real Moonship may be running here.
        let pids: Vec<String> = ["keeper", "core"]
            .iter()
            .filter_map(|process| std::fs::read_to_string(self.dir.join(format!("run/{process}.pid"))).ok())
            .map(|pid| pid.trim().to_owned())
            .collect();
        // Bounded, too: with no Core to answer, the request would wait for ever.
        if let Ok(mut shutdown) = self.build_command(&["shutdown"]).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
            let deadline = Instant::now() + Duration::from_secs(3);
            while shutdown.try_wait().ok().flatten().is_none() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            let _ = shutdown.kill();
            let _ = shutdown.wait();
        }
        let ours = |pid: &str| {
            let command = Command::new("ps").args(["-o", "command=", "-p", pid]).output();
            command.is_ok_and(|out| String::from_utf8_lossy(&out.stdout).contains(&*self.dir.to_string_lossy()))
        };
        let deadline = Instant::now() + Duration::from_secs(2);
        while pids.iter().any(|pid| ours(pid)) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        for pid in pids.iter().filter(|pid| ours(pid)) {
            let _ = Command::new("kill").args(["-9", pid]).status();
        }
        // A follower of a Terminal's conversation runs on its own, outside
        // the Keeper: ended too, by its pid, if it runs from this test's
        // directory.
        for pid in followers(&self.dir) {
            let _ = Command::new("kill").args(["-9", &pid]).status();
        }
        let trips = trips::read(&[&self.dir], &self.dir);
        // A program on its way out may still write there.
        let until = Instant::now() + Duration::from_secs(5);
        while std::fs::remove_dir_all(&self.dir).is_err() && self.dir.exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        sealed::end(&self.dir);
        trips::fail_on(&trips);
        reads_back::fail_on(differs);
    }
}

/// A program a test's Moonship starts without Moonship's own variables,
/// and that runs it again, finds the test's runtime folder, not the
/// person's: its Core is never reached from a test.
#[test]
fn a_moonship_started_without_its_variables_finds_the_tests_runtime_folder() {
    let ms = Moonship::new();
    let found = sealed::runtime_without_ours(&mut ms.command(&["settings"]));
    assert!(sealed::is_own(&found, &ms.dir), "{}", found.display());
}

/// The followers (`moonship chat follow`) that run from directory `dir`:
/// their pids.
fn followers(dir: &std::path::Path) -> Vec<String> {
    let Ok(out) = Command::new("ps").args(["-eo", "pid=,command="]).output() else { return Vec::new() };
    // The directory whole: `ms-1-1` is not `ms-1-10`, a test's that runs
    // beside it.
    let dir = format!("{}/", dir.to_string_lossy());
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| line.trim_start().split_once(' '))
        .filter(|(_, command)| command.contains(&dir) && command.contains(" chat follow "))
        .map(|(pid, _)| pid.to_owned())
        .collect()
}

/// The processor time process `pid` has used, in seconds.
fn processor_time(pid: &str) -> f64 {
    // Linux tells it in clock ticks, a hundredth of a second each.
    if let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        let fields: Vec<&str> = stat.rsplit_once(") ").map_or(Vec::new(), |(_, rest)| rest.split_whitespace().collect());
        let ticks = |at: usize| fields.get(at).and_then(|n| n.parse::<f64>().ok()).unwrap_or(0.);
        return (ticks(11) + ticks(12)) / 100.;
    }
    // Elsewhere ps tells it as minutes and seconds.
    let out = Command::new("ps").args(["-o", "time=", "-p", pid]).output().unwrap();
    let time = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    time.split(':').fold(0., |total, part| total * 60. + part.parse::<f64>().unwrap_or(0.))
}

#[test]
fn opening_a_terminal_shows_its_program_output() {
    let ms = Moonship::new();
    let id = ms.open(&["printf", "hello"]);
    ms.wait_for_screen(&id, |rows| rows.first() == Some(&"hello"));
}

#[test]
fn what_is_written_to_a_terminal_reaches_its_program() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    ms.ok(&["write", &id, "ping\r"]);
    // The terminal echoes the typed line, then cat prints it back.
    ms.wait_for_screen(&id, |rows| rows.starts_with(&["ping", "ping"]));
}

#[test]
fn a_handoff_keeps_every_terminal_with_its_program_and_screen() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    ms.ok(&["write", &id, "before\r"]);
    ms.wait_for_screen(&id, |rows| rows.starts_with(&["before", "before"]));
    let core = ms.core_pid();

    ms.install_update();
    ms.ok(&["handoff"]);

    assert_eq!(ms.core_pid(), core, "the same Core process runs the new version");
    ms.ok(&["write", &id, "after\r"]);
    ms.wait_for_screen(&id, |rows| rows.starts_with(&["before", "before", "after", "after"]));
    // What the old version opened up for the exec, the new one closes again.
    ms.assert_programs_inherit_nothing();
}

#[test]
fn no_output_is_lost_or_repeated_across_a_handoff() {
    // Exceed the combined watcher, kernel and Core buffers on both systems.
    const N: u32 = 600_000;
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", &format!("read go; seq 1 {N}")]);
    let mut watcher = ms.watch(&id);
    ms.ok(&["write", &id, "\r"]);

    // Nobody reads the watcher yet, so its pipe, its socket and the Core's
    // queue for it fill up, and the counter stalls in the middle: the
    // Handoff happens with output held at every stage.
    std::thread::sleep(Duration::from_millis(300));
    ms.install_update();
    ms.ok(&["handoff"]);
    let screen = ms.ok(&["read", &id]);
    let shown: u32 = screen.lines().filter_map(|l| l.trim().parse().ok()).next_back().unwrap_or(0);
    assert!(shown < N, "the counter had already finished before the Handoff:\n{screen}");

    // Read apart from the test: a Keeper that passes nothing on keeps the
    // watcher, and whoever reads all it writes, waiting for ever.
    let mut stdout = watcher.stdout.take().unwrap();
    let (send, all) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = String::new();
        let _ = stdout.read_to_string(&mut out);
        let _ = send.send(out);
    });
    let out = all.recv_timeout(PATIENCE).expect("the watcher never came to the end");
    assert!(finish(watcher).success(), "the watcher failed");
    // The tty itself sends "\r\r\n" now and then: when its queue fills between
    // the two bytes it makes of "\n", it sends the "\r" again (measured on a
    // bare PTY without Moonship: 4 times in 300 000 lines). It shows the same.
    let lines: Vec<&str> = out.split('\n').map(|l| l.trim_end_matches('\r')).filter(|l| !l.is_empty()).collect();
    let numbers: Vec<u32> = lines.iter().map(|l| l.parse().unwrap_or_else(|_| panic!("not a number: {l:?} {:?}", l.as_bytes()))).collect();
    assert_eq!(numbers.len(), N as usize, "every line arrives exactly once");
    assert!(numbers.iter().copied().eq(1..=N), "and in order");
}

#[test]
fn a_watcher_that_falls_behind_large_output_now_and_then_misses_no_byte_of_it() {
    const N: u32 = 100_000;
    let ms = Moonship::new();
    // Written at once, the output is read from the PTY a round at a time,
    // each larger than what a socket filling up has left: the frame that
    // does not fit is sent in part, and the rest waits for the watcher.
    let file = ms.dir.join("lines");
    std::fs::write(&file, (1..=N).map(|i| format!("{i:0>60}\n")).collect::<String>()).unwrap();
    let id = ms.open(&["sh", "-c", &format!("read go; cat '{}'", file.display())]);
    let mut watcher = ms.watch(&id);
    ms.ok(&["write", &id, "\r"]);
    // It stops reading at first and after each megabyte, long enough for
    // every queue on the way to fill.
    let mut stdout = watcher.stdout.take().unwrap();
    let (send, all) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut out, mut chunk) = (Vec::new(), vec![0; 64 << 10]);
        std::thread::sleep(Duration::from_millis(300));
        while let Ok(n @ 1..) = stdout.read(&mut chunk) {
            out.extend_from_slice(&chunk[..n]);
            if out.len() >> 20 != (out.len() - n) >> 20 {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        let _ = send.send(out);
    });
    // A frame short of a byte would leave it waiting for bytes that never come.
    let out = all.recv_timeout(PATIENCE).expect("the watcher never came to the end");
    assert!(finish(watcher).success(), "the watcher failed");
    let out = String::from_utf8(out).expect("the output is not what was written");
    let lines = out.split('\n').map(|l| l.trim_end_matches('\r')).filter(|l| !l.is_empty());
    let numbers: Vec<u32> = lines.map(|l| l.parse().unwrap_or_else(|_| panic!("not a line written: {l:?}"))).collect();
    assert!(numbers.iter().copied().eq(1..=N), "every line arrives once, in order");
}

#[test]
fn a_stalled_watcher_holds_up_only_its_own_pty_and_each_stream_arrives_intact() {
    let ms = Moonship::new();
    let mut ids = Vec::new();
    let mut watchers = Vec::new();
    for i in 0..4 {
        let file = ms.dir.join(format!("input-{i}"));
        let mut bytes = (0..90_000).map(|n| format!("{i} {n:060}\r\n")).collect::<String>();
        bytes.push_str("finished\r\n");
        std::fs::write(&file, bytes).unwrap();
        // Disable echo and newline translation so the watcher must see
        // exactly the file, down to its last byte at EOF.
        let id = ms.open(&["sh", "-c", "stty -echo -opost && echo ready && read go && exec cat \"$1\"", "writer", file.to_str().unwrap()]);
        ms.wait_for_screen(&id, |rows| rows.first() == Some(&"ready"));
        let watcher = if i == 0 {
            ms.watch(&id)
        } else {
            ms.watch_to(&id, std::fs::File::create(ms.dir.join(format!("output-{i}"))).unwrap())
        };
        ids.push(id);
        watchers.push(watcher);
    }
    for id in &ids {
        ms.ok(&["write", id, "\r"]);
    }
    let mut stalled = watchers.remove(0);
    let check = |i, output: &[u8]| {
        let input = std::fs::read(ms.dir.join(format!("input-{i}"))).unwrap();
        assert_eq!(output.len(), input.len(), "stream {i}");
        assert!(input == output, "bytes changed or out of order on stream {i}");
    };
    for (i, watcher) in (1..).zip(watchers) {
        assert!(finish(watcher).success());
        check(i, &std::fs::read(ms.dir.join(format!("output-{i}"))).unwrap());
    }
    // Only now make room for the first program to finish.
    assert!(stalled.try_wait().unwrap().is_none());
    assert!(!ms.ok(&["read", &ids[0]]).lines().any(|row| row == "finished"), "the Core kept reading a stalled PTY");
    let mut pipe = stalled.stdout.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        pipe.read_to_end(&mut bytes).unwrap();
        bytes
    });
    assert!(finish(stalled).success());
    check(0, &reader.join().unwrap());
    assert!(ms.ok(&["read", &ids[0]]).lines().any(|row| row == "finished"));
}

#[test]
fn a_handoff_with_two_ready_ptys_keeps_both_streams_and_their_history() {
    hand_off_two_writers(&Moonship::new());
}

#[test]
#[ignore = "builds the previous version the first time: cargo test --test e2e -- --ignored previous_version"]
fn a_handoff_with_two_ready_ptys_from_the_previous_version() {
    let ms = Moonship::new();
    ms.install(&std::fs::read(version_at("v0.1.5")).unwrap());
    hand_off_two_writers(&ms);
}

fn hand_off_two_writers(ms: &Moonship) {
    // Split 日 across the Handoff. While the Keeper checks its state,
    // both programs finish the character and start a burst. Neither PTY
    // can be drained until the new Keeper has adopted both.
    let script = r#"
        set -e
        cd "$1"
        stty -echo -opost
        printf 'ready\r\n'
        read go
        printf 'before %s\r\n\346' "$2"
        while [ ! -e switching ]; do sleep 0.01; done
        printf '\227\245 %s\r\n' "$2"
        : > "writing-$2"
        cat "lines-$2"
        read key
        printf 'after %s %s\r\n' "$2" "$key"
        exit "$2"
    "#;
    let mut writers = Vec::new();
    for i in 1..=2 {
        let lines = (0..7000).map(|n| format!("\x1b[32m{i}\x1b[0m {n:060}\r\n")).collect::<String>();
        std::fs::write(ms.dir.join(format!("lines-{i}")), &lines).unwrap();
        let id = ms.open(&["sh", "-c", script, "writer", ms.dir.to_str().unwrap(), &i.to_string()]);
        ms.wait_for_screen(&id, |rows| rows.first() == Some(&"ready"));
        let file = ms.dir.join(format!("watched-{i}"));
        let watcher = ms.watch_to(&id, std::fs::File::create(&file).unwrap());
        ms.ok(&["write", &id, "go\r"]);
        ms.wait_for_screen(&id, |rows| rows.contains(&format!("before {i}").as_str()));
        writers.push((i, id, watcher, file, lines));
    }

    // A barrier in the new version's check removes the race between
    // the Handoff and the two writers. The normal check still runs.
    program::place(&ms.dir.join("moonship.real"), 1);
    ms.install(br#"#!/bin/sh
if [ "$1 $2" = "keeper --check-handoff" ]; then
    cd "$(dirname "$0")" || exit 1
    : > switching
    tries=0
    while [ ! -e writing-1 ] || [ ! -e writing-2 ]; do
        tries=$((tries + 1))
        [ "$tries" -lt 1000 ] || exit 1
        sleep 0.01
    done
fi
exec "$0.real" "$@"
"#);
    let keeper = || std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap();
    let (parent, core) = (keeper(), ms.core_pid());
    assert!(finish(ms.command(&["handoff"]).spawn().unwrap()).success());
    assert_eq!(keeper(), parent);
    assert_eq!(ms.core_pid(), core);
    let mut screens = Vec::new();
    for (i, id, watcher, file, lines) in writers {
        ms.ok(&["write", &id, "key\r"]);
        assert!(finish(watcher).success());
        assert_eq!(ms.exit_code(&id), Some(i));
        let bytes = format!("before {i}\r\n日 {i}\r\n{lines}after {i} key\r\n");
        assert!(std::fs::read(file).unwrap() == bytes.as_bytes(), "watcher {i} lost or repeated output");
        let text = format!("ready\n{}\n", bytes.replace("\r\n", "\n").replace("\x1b[32m", "").replace("\x1b[0m", ""));
        assert!(ms.ok(&["read", &id, "--all"]) == text, "screen {i} changed across the Handoff");
        screens.push((id, text));
    }
    // Sending a burst to the Core is only half the job. Its replacement
    // has to recover the same bytes from the Keeper alone.
    let command = Command::new("ps").args(["-o", "command=", "-p", core.trim()]).output().unwrap();
    assert!(String::from_utf8_lossy(&command.stdout).contains(&*ms.dir.to_string_lossy()));
    assert_eq!(ms.core_pid(), core);
    ms.crash_core();
    for (id, text) in screens {
        assert!(ms.ok(&["read", &id, "--all"]) == text, "screen {id} changed after a crash");
    }
}

#[test]
fn a_handoff_the_new_version_refuses_leaves_the_running_core_serving() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    ms.ok(&["write", &id, "before\r"]);
    ms.wait_for_screen(&id, |rows| rows.starts_with(&["before", "before"]));
    let core = ms.core_pid();

    ms.install(b"#!/bin/sh\necho 'unknown state version' >&2\nexit 1\n");
    let refused = ms.build_command(&["handoff"]).output().unwrap();
    let why = String::from_utf8_lossy(&refused.stderr);
    assert!(!refused.status.success(), "the Handoff went ahead");
    assert!(why.contains("refused") && why.contains("unknown state version"), "it said: {why}");

    ms.install_update();
    assert_eq!(ms.core_pid(), core);
    ms.ok(&["write", &id, "after\r"]);
    ms.wait_for_screen(&id, |rows| rows.starts_with(&["before", "before", "after", "after"]));
}

#[test]
fn a_handoff_whose_exec_fails_leaves_the_running_core_serving_and_leaking_nothing() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    let core = ms.core_pid();

    // This version accepts both states, then vanishes before it can run:
    // the Keeper, which goes first, finds nothing to execute.
    ms.install(b"#!/bin/sh\n[ \"$1\" = keeper ] && rm -f \"$0\"\nexit 0\n");
    let failed = ms.build_command(&["handoff"]).output().unwrap();
    let why = String::from_utf8_lossy(&failed.stderr);
    assert!(!failed.status.success(), "the Handoff went ahead");
    assert!(why.contains("could not start the new version"), "it said: {why}");

    ms.install_update();
    assert_eq!(ms.core_pid(), core);
    ms.ok(&["write", &id, "still here\r"]);
    ms.wait_for_screen(&id, |rows| rows.starts_with(&["still here", "still here"]));
    // Every descriptor the Core had opened up for the exec is closed to
    // programs again.
    ms.assert_programs_inherit_nothing();
}

#[test]
fn a_crash_leaves_a_report_of_what_went_wrong_in_the_users_logs() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    let logs = ms.dir.join(if cfg!(target_os = "linux") { "home/.local/state/moonship/logs" } else { "home/Library/Logs/Moonship" });
    let crash = || {
        let out = ms.command(&["app", &id, "--control"]).env("MOONSHIP_CRASH", "app").stdin(Stdio::null()).output().unwrap();
        assert!(!out.status.success(), "the App crashed");
    };
    let reports = || {
        let mut names: Vec<String> = std::fs::read_dir(&logs).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    };
    // The day it came, as `date` tells it, before the crash and after.
    let today = || String::from_utf8(Command::new("date").args(["-u", "+%Y-%m-%d"]).output().unwrap().stdout).unwrap().trim().to_owned();
    let before = today();
    crash();
    let after = today();
    let names = reports();
    assert_eq!(names.len(), 1, "{names:?}");
    assert!(names[0].starts_with(&before) || names[0].starts_with(&after), "{names:?}, {before}");
    let report = std::fs::read_to_string(logs.join(&names[0])).unwrap();
    // What it is, what it said, where; then how it got there.
    let mut lines = report.lines();
    let first = lines.next().unwrap();
    assert!(first.starts_with(&format!("Moonship {} (app), process ", version!())) && first.ends_with(" UTC"), "{first}");
    assert!(names[0].ends_with(".txt") && names[0].contains("-app-"), "{names:?}");
    assert!(report.contains("panicked at crates/moonship/src/") && report.contains("a crash MOONSHIP_CRASH asked for"), "{report}");
    assert!(report.contains("backtrace"), "{report}");
    // Only the role named crashes.
    let out = ms.command(&["status"]).env("MOONSHIP_CRASH", "core").output().unwrap();
    assert!(out.status.success());
    assert_eq!(reports().len(), 1);
    // Twenty are kept at most, the oldest going first.
    for _ in 0..21 {
        crash();
    }
    let kept = reports();
    assert_eq!(kept.len(), 20);
    assert!(!kept.contains(&names[0]), "the first report is gone");
}

#[test]
fn a_reader_that_has_had_enough_ends_a_command_and_is_no_crash() {
    let ms = Moonship::new();
    for command in [&["--help"][..], &["skill", "show"]] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let out = ms.command(command).stdin(Stdio::null()).stdout(writer).output().unwrap();
        assert_eq!(out.status.code(), Some(141), "{command:?}: {out:?}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), "", "{command:?}");
    }
    let logs = ms.dir.join(if cfg!(target_os = "linux") { "home/.local/state/moonship/logs" } else { "home/Library/Logs/Moonship" });
    assert!(!logs.exists(), "a report was left of it");
}

#[test]
fn programs_survive_a_core_crash_and_their_screens_come_back() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    ms.ok(&["write", &id, "before\r"]);
    ms.wait_for_screen(&id, |rows| rows.starts_with(&["before", "before"]));

    let crashed = ms.core_pid();
    assert!(Command::new("kill").args(["-9", crashed.trim()]).status().unwrap().success());

    // The Keeper starts a new Core, which rebuilds the screen; the program
    // never noticed.
    ms.wait_for_screen(&id, |rows| rows.starts_with(&["before", "before"]));
    assert_ne!(ms.core_pid(), crashed);
    ms.ok(&["write", &id, "after\r"]);
    ms.wait_for_screen(&id, |rows| rows.starts_with(&["before", "before", "after", "after"]));
}

#[test]
fn a_core_crash_loses_no_history_however_much_output_came_before() {
    let ms = Moonship::new();
    // Over a mebibyte of numbered lines: enough for the Core to checkpoint.
    let id = ms.open(&["sh", "-c", "seq -f '%070g' 1 20000; read wait"]);
    let last = format!("{:070}", 20000);
    ms.wait_for_screen(&id, |rows| rows.contains(&last.as_str()));
    let before = ms.ok(&["read", &id, "--all"]);
    // History keeps the most recent 10 000 rows, above the 24 on screen.
    assert_eq!(before.lines().count(), 10_000 + 24, "a full history");

    let crashed = ms.core_pid();
    assert!(Command::new("kill").args(["-9", crashed.trim()]).status().unwrap().success());
    ms.wait_for_screen(&id, |rows| rows.contains(&last.as_str()));
    assert_eq!(ms.ok(&["read", &id, "--all"]), before, "history and screen come back exactly");
}

#[test]
fn waiting_for_a_terminal_returns_its_programs_exit_code() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "sleep 0.2; exit 42"]);
    assert_eq!(ms.run(&["wait", &id]).status.code(), Some(42));
}

#[test]
fn a_program_that_cannot_start_always_reports_exit_code_127() {
    use std::os::unix::fs::PermissionsExt;
    let ms = Moonship::new();
    // Executable, but no format the kernel runs: exec fails at once, so the
    // program is gone within microseconds of starting.
    let garbage = ms.dir.join("garbage");
    std::fs::write(&garbage, [0u8; 64]).unwrap();
    crate::versions::stand_ins::ready_to_run(&garbage);
    std::fs::set_permissions(&garbage, std::fs::Permissions::from_mode(0o755)).unwrap();
    for _ in 0..200 {
        let id = ms.open(&[garbage.to_str().unwrap()]);
        assert_eq!(ms.exit_code(&id), Some(127), "terminal {id}");
    }
}

#[test]
fn programs_that_exit_leave_no_zombies_behind() {
    let ms = Moonship::new();
    let ids: Vec<String> = (0..20).map(|_| ms.open(&["true"])).collect();
    for id in &ids {
        assert_eq!(ms.run(&["wait", id]).status.code(), Some(0));
    }
    let keeper = std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap();
    let ps = Command::new("ps").args(["-A", "-o", "ppid=,stat=,pid="]).output().unwrap();
    let zombies: Vec<String> = String::from_utf8(ps.stdout)
        .unwrap()
        .lines()
        .filter(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            fields.len() == 3 && fields[0] == keeper.trim() && fields[1].starts_with('Z')
        })
        .map(str::to_owned)
        .collect();
    assert!(zombies.is_empty(), "the Keeper never collected: {zombies:?}");
}

#[test]
fn after_a_handoff_no_process_runs_the_old_version() {
    use std::os::unix::fs::MetadataExt;
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    ms.install_update();
    ms.ok(&["handoff"]);

    let installed = std::fs::metadata(ms.dir.join("moonship")).unwrap().ino();
    for process in ["keeper", "core"] {
        let pid = std::fs::read_to_string(ms.dir.join(format!("run/{process}.pid"))).unwrap();
        assert_eq!(executable_inode(pid.trim()), installed, "the {process} still runs the old version");
    }
    ms.ok(&["write", &id, "after\r"]);
    ms.wait_for_screen(&id, |rows| rows.starts_with(&["after", "after"]));
}

/// The inode of the binary a process is running, as the kernel sees it: an
/// update renames a new file over the old path, so the old binary lives on
/// under its own inode for as long as a process runs it.
#[cfg(target_os = "linux")]
fn executable_inode(pid: &str) -> u64 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(format!("/proc/{pid}/exe")).unwrap().ino()
}

#[cfg(target_os = "macos")]
fn executable_inode(pid: &str) -> u64 {
    let out = Command::new("/usr/sbin/lsof").args(["-a", "-p", pid, "-d", "txt", "-F", "i"]).output().unwrap();
    let listing = String::from_utf8(out.stdout).unwrap();
    // The program's own text comes first, before dyld and the libraries.
    let inode = listing.lines().find_map(|line| line.strip_prefix('i')?.parse().ok());
    inode.unwrap_or_else(|| panic!("lsof shows no text for process {pid}:\n{listing}"))
}


#[test]
fn a_keeper_whose_handoff_failed_outlives_the_core_it_writes_to() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "while :; do echo tick; done"]);
    ms.install(b"#!/bin/sh\n[ \"$1\" = keeper ] && rm -f \"$0\"\nexit 0\n");
    assert!(!ms.build_command(&["handoff"]).output().unwrap().status.success(), "the Handoff went ahead");
    ms.install_update();
    let keeper = std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap();

    // Output keeps coming for a Core that is gone without a word.
    let crashed = ms.core_pid();
    assert!(Command::new("kill").args(["-9", crashed.trim()]).status().unwrap().success());
    ms.wait_for_screen(&id, |rows| rows.contains(&"tick"));
    assert_ne!(ms.core_pid(), crashed, "no new Core started");
    let now = std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap();
    assert_eq!(now, keeper, "the Keeper died, and every Terminal with it");
}

#[test]
fn a_core_crash_after_a_handoff_still_brings_back_all_history() {
    let ms = Moonship::new();
    // Over a mebibyte, so that what the Keeper hands over includes both a
    // checkpoint and output since.
    let id = ms.open(&["sh", "-c", "seq -f '%070g' 1 20000; read wait"]);
    let last = format!("{:070}", 20000);
    ms.wait_for_screen(&id, |rows| rows.contains(&last.as_str()));
    let before = ms.ok(&["read", &id, "--all"]);
    ms.install_update();
    ms.ok(&["handoff"]);

    let crashed = ms.core_pid();
    assert!(Command::new("kill").args(["-9", crashed.trim()]).status().unwrap().success());
    ms.wait_for_screen(&id, |rows| rows.contains(&last.as_str()));
    assert_eq!(ms.ok(&["read", &id, "--all"]), before, "history and screen come back exactly");
}

#[test]
fn a_program_that_exits_while_the_keeper_hands_off_still_reports_its_exit_code() {
    let ms = Moonship::new();
    let flag = ms.dir.join("exit-now");
    let id = ms.open(&["sh", "-c", &format!("while [ ! -e {} ]; do sleep 0.01; done; exit 42", flag.display())]);
    // The next version, as seen through a wrapper: while the Keeper waits
    // for it to check the state, the program is told to exit, and does.
    let real = ms.dir.join("moonship.real");
    program::place(&real, 1);
    let wrapper = format!(
        "#!/bin/sh\nif [ \"$1 $2\" = 'keeper --check-handoff' ]; then touch '{}'; sleep 0.3; fi\nexec '{}' \"$@\"\n",
        flag.display(),
        real.display()
    );
    ms.install(wrapper.as_bytes());
    ms.ok(&["handoff"]);
    assert_eq!(ms.exit_code(&id), Some(42));
}

#[test]
fn a_terminal_with_more_output_than_any_message_holds_keeps_working() {
    let ms = Moonship::new();
    // 21 MB: more than a frame may carry, were the scrollback kept whole.
    let id = ms.open(&["sh", "-c", "seq -f '%070g' 1 300000; cat"]);
    let last = format!("{:070}", 300000);
    ms.wait_for_screen(&id, |rows| rows.contains(&last.as_str()));
    ms.ok(&["write", &id, "ping\r"]);
    ms.wait_for_screen(&id, |rows| rows.ends_with(&["ping", "ping", ""]));

    let crashed = ms.core_pid();
    assert!(Command::new("kill").args(["-9", crashed.trim()]).status().unwrap().success());
    ms.wait_for_screen(&id, |rows| rows.ends_with(&["ping", "ping", ""]));
    ms.ok(&["write", &id, "pong\r"]);
    ms.wait_for_screen(&id, |rows| rows.ends_with(&["pong", "pong", ""]));
}

#[test]
fn a_core_crash_brings_back_many_full_terminals() {
    let ms = Moonship::new();
    // Together more than any one message may carry.
    let last = format!("{:078}", 11000);
    let ids: Vec<String> = (0..25).map(|_| ms.open(&["sh", "-c", "seq -f '%078g' 1 11000; cat"])).collect();
    for id in &ids {
        ms.wait_for_screen(id, |rows| rows.contains(&last.as_str()));
    }
    let crashed = ms.core_pid();
    assert!(Command::new("kill").args(["-9", crashed.trim()]).status().unwrap().success());
    for id in &ids {
        ms.wait_for_screen(id, |rows| rows.contains(&last.as_str()));
    }
}

#[test]
fn no_output_in_flight_between_the_processes_is_lost_across_a_handoff() {
    let ms = Moonship::new();
    ms.fetch_update();
    // It counts until it is told to stop, which is after the Handoff however
    // long that takes, and says in `counted` how far it came.
    let (stop, counted) = (ms.dir.join("stop"), ms.dir.join("counted"));
    let counts = r#"<STDIN>; my $n = 0; until (-e $ARGV[0]) { print join("\n", map({ ++$n } 1 .. 1000), '') } open my $to, '>', $ARGV[1] or die; print $to $n"#;
    let id = ms.open(&["/usr/bin/perl", "-e", counts, stop.to_str().unwrap(), counted.to_str().unwrap()]);
    // A watcher that never falls behind, so that nothing pauses the counter
    // and output is on its way from the Keeper to the Core at the Handoff.
    let watched = ms.dir.join("watched");
    let watcher = ms.watch_to(&id, std::fs::File::create(&watched).unwrap());
    let shown = || ms.ok(&["read", &id]).lines().filter_map(|l| l.trim().parse::<u64>().ok()).next_back().unwrap_or(0);
    let goes_on = |from: u64| {
        let deadline = patience();
        while shown() <= from {
            assert!(Instant::now() < deadline, "the counter does not go on after {from}");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    ms.ok(&["write", &id, "\r"]);
    goes_on(0);
    ms.install_update();
    ms.ok(&["handoff"]);
    goes_on(shown());
    std::fs::write(&stop, "").unwrap();

    assert!(finish(watcher).success(), "the watcher failed");
    let last: usize = std::fs::read_to_string(&counted).unwrap().parse().unwrap();
    let out = std::fs::read_to_string(&watched).unwrap();
    // The tty's own doubled CRs aside (see the test above).
    let numbers: Vec<usize> = out
        .split('\n')
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.is_empty())
        .map(|l| l.parse().unwrap_or_else(|_| panic!("not a number: {l:?} {:?}", l.as_bytes())))
        .collect();
    assert_eq!(numbers.len(), last, "every line arrives exactly once");
    assert!(numbers.iter().copied().eq(1..=last), "and in order");
}

#[test]
fn handoff_after_handoff_runs_the_installed_binary_and_leaks_nothing() {
    use std::os::unix::fs::MetadataExt;
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    ms.install_update();
    ms.ok(&["handoff"]);
    let pid = |process: &str| std::fs::read_to_string(ms.dir.join(format!("run/{process}.pid"))).unwrap();
    let (keeper, core) = (pid("keeper"), pid("core"));
    // A client that has just left may still be counted for a moment, the Core's
    // own look at the projects comes as one a second after its start, and its
    // watch of the settings may not have begun yet: what was open for the most of
    // a while, which what leaks would raise as well.
    let open = || {
        let (mut ofs, until) = ([vec![], vec![]], Instant::now() + Duration::from_millis(2500));
        while Instant::now() < until {
            for (of, process) in ofs.iter_mut().zip([&keeper, &core]) {
                of.push(open_descriptors(process.trim()));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let [keepers, cores] = ofs.map(|mut of| {
            of.sort_by_key(Vec::len);
            of.swap_remove(of.len() / 2)
        });
        (keepers, cores)
    };
    let after_one = open();

    // Every later update starts from processes that were handed off before.
    for _ in 0..2 {
        ms.install_update();
        ms.ok(&["handoff"]);
    }
    let installed = std::fs::metadata(ms.dir.join("moonship")).unwrap().ino();
    assert_eq!((pid("keeper"), pid("core")), (keeper.clone(), core.clone()), "the same processes");
    assert_eq!(executable_inode(keeper.trim()), installed, "the Keeper runs the installed binary");
    assert_eq!(executable_inode(core.trim()), installed, "the Core runs the installed binary");
    // What a Handoff left open there would be once more for each of the two
    // since. A thread of the Core's that rests has one end of its pair or
    // both, whichever way it came to that: one more or less says nothing.
    let after_three = open();
    assert_eq!(after_three.0, after_one.0, "open descriptors of the Keeper after one Handoff and after three");
    assert!(after_three.1.len() <= after_one.1.len() + 1, "open descriptors of the Core after one Handoff and after three: {:#?} {:#?}", after_one.1, after_three.1);
    ms.ok(&["write", &id, "still\r"]);
    ms.wait_for_screen(&id, |rows| rows.starts_with(&["still", "still"]));
}

/// Waits for a process the test started, bounded: one that never ends fails
/// the test instead of hanging it.
fn finish(mut child: Child) -> std::process::ExitStatus {
    let deadline = patience();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("a process the test started did not end within {PATIENCE:?}");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// How many descriptors a process has open.
#[cfg(target_os = "linux")]
fn open_descriptors(pid: &str) -> Vec<String> {
    let what = |fd: std::fs::DirEntry| std::fs::read_link(fd.path()).ok().map(|to| to.to_string_lossy().split(":[").next().unwrap_or_default().to_owned());
    let mut open: Vec<String> = std::fs::read_dir(format!("/proc/{pid}/fd")).unwrap().flatten().filter_map(what).collect();
    open.sort_unstable();
    open
}

#[cfg(target_os = "macos")]
fn open_descriptors(pid: &str) -> Vec<String> {
    let out = Command::new("/usr/sbin/lsof").args(["-p", pid, "-F", "fn"]).output().unwrap();
    let listing = String::from_utf8(out.stdout).unwrap();
    // Numbered descriptors only; lsof also lists the working directory and
    // mapped files.
    let numbered = |line: &str| line.strip_prefix('f').is_some_and(|fd| fd.parse::<u32>().is_ok());
    let lines: Vec<&str> = listing.lines().collect();
    let mut open: Vec<String> = lines.iter().enumerate().filter(|(_, line)| numbered(line)).map(|(at, _)| lines.get(at + 1).and_then(|name| name.strip_prefix('n')).unwrap_or_default().split("->").next().unwrap_or_default().to_owned()).collect();
    open.sort_unstable();
    open
}

/// The engine has no number of its own: the program it is in tells it.
#[test]
fn a_terminal_that_is_asked_for_its_name_says_which_moonship_it_is() {
    let ms = Moonship::new();
    let name = format!("ghostty (Moonship {})", version!());
    let script = format!("stty raw -echo; printf '\\033[>q'; r=$(dd bs=1 count={} 2>/dev/null); stty sane; printf '%s' \"$r\" | tr -d '\\033'; exec sleep 600", name.len() + 6);
    let id = ms.open(&["sh", "-c", &script]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains(&name)));
}

#[test]
fn a_query_is_answered_once_even_when_the_core_crashes_after_answering() {
    let ms = Moonship::new();
    // Asks for the primary device attributes, shows the answer in hex, then
    // reads a line and shows its length: a second answer, typed into the
    // program after the crash, would make the line longer.
    let script = "stty raw -echo; printf '\\033[c'; r=$(dd bs=1 count=9 2>/dev/null); stty sane; \
                  printf '%s' \"$r\" | od -An -tx1; echo answered; read line; echo \"next:${#line}\"";
    let id = ms.open(&["sh", "-c", script]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"answered"));
    let words = ms.ok(&["read", &id]).split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(words.contains("1b 5b 3f 36 32 3b 32 32 63"), "the answer was: {words}");

    let crashed = ms.core_pid();
    assert!(Command::new("kill").args(["-9", crashed.trim()]).status().unwrap().success());
    // The new Core rebuilds the screen from the query's bytes too.
    ms.wait_for_screen(&id, |rows| rows.contains(&"answered"));
    assert_ne!(ms.core_pid(), crashed);
    // The echo of one character is the first output after the crash.
    ms.ok(&["write", &id, "x"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"x"));
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.starts_with("next:")));
    let screen = ms.ok(&["read", &id]);
    assert!(screen.lines().any(|row| row == "next:1"), "the program read more than was typed:\n{screen}");
}

#[test]
fn a_resized_terminal_tells_its_program_and_keeps_its_size_through_a_crash_and_a_handoff() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "stty size; while read line; do stty size; done"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"24 80"));
    ms.ok(&["resize", &id, "100", "30"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"30 100"));
    let screen = ms.ok(&["read", &id]);
    assert_eq!(screen.lines().count(), 30, "the screen has the new size:\n{screen}");

    let crashed = ms.core_pid();
    assert!(Command::new("kill").args(["-9", crashed.trim()]).status().unwrap().success());
    ms.wait_for_screen(&id, |rows| rows.contains(&"30 100"));
    assert_eq!(ms.ok(&["read", &id]), screen, "rebuilt at the new size");

    ms.install_update();
    ms.ok(&["handoff"]);
    assert_eq!(ms.ok(&["read", &id]), screen, "handed over at the new size");
    ms.ok(&["resize", &id, "90", "20"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"20 90"));
}

#[cfg(target_os = "macos")]
#[test]
fn resizing_a_zsh_prompt_keeps_the_previous_output_and_a_single_draft() {
    let ms = Moonship::new();
    let home = ms.dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join(".zshrc"), "PS1='local-file-abcdefgh> '\n").unwrap();
    let opened = ms.command(&["open", "--", "/bin/zsh", "-d", "-i"])
        .current_dir(&home).env("ZDOTDIR", &home).output().unwrap();
    assert!(opened.status.success());
    let id = String::from_utf8(opened.stdout).unwrap().trim().to_owned();
    ms.wait_for_screen(&id, |rows| rows[0].starts_with("local-file-abcdefgh>"));
    ms.ok(&["write", &id, "echo kept$((40+2))\r"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"kept42"));
    let draft = "printf 1 >> receipt";
    ms.ok(&["write", &id, draft]);
    ms.wait_for_screen(&id, |rows| rows[2].ends_with(draft));
    let before = ms.ok(&["read", &id]);
    for width in ["31", "80"] {
        // Wait for the actual redraw. Reading immediately after resize
        // would just see the original line rewrapped at the new width.
        let file = ms.dir.join(format!("redraw-{width}"));
        let mut watcher = ms.watch_to(&id, std::fs::File::create(&file).unwrap());
        ms.ok(&["resize", &id, width, "24"]);
        let end = patience();
        while !std::fs::read_to_string(&file).unwrap().contains(draft) {
            assert!(Instant::now() < end, "zsh never repainted its draft");
            std::thread::sleep(Duration::from_millis(10));
        }
        watcher.kill().unwrap();
        watcher.wait().unwrap();
        // The raw stream still reports ZLE's own movement.
        let raw = std::fs::read(&file).unwrap();
        assert_eq!(raw.starts_with(b"\x1b[A"), width == "80");
        assert_eq!(ms.ok(&["read", &id]).replace('\n', ""), before.replace('\n', ""), "after resizing to {width}");
        ms.crash_core();
        assert_eq!(ms.ok(&["read", &id]).replace('\n', ""), before.replace('\n', ""), "after recovering at {width}");
    }
    let receipt = home.join("receipt");
    assert!(!receipt.exists());
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[3].starts_with("local-file-abcdefgh>"));
    assert_eq!(std::fs::read(receipt).unwrap(), b"1");
}

#[test]
fn attach_shows_a_terminal_inside_another_and_types_into_it_until_detached() {
    let ms = Moonship::new();
    let target = ms.open(&["cat"]);
    ms.ok(&["write", &target, "before\r"]);
    ms.wait_for_screen(&target, |rows| rows.starts_with(&["before", "before"]));
    // `moonship attach`, run in a Terminal of its own whose screen shows
    // what it draws.
    let moonship = ms.dir.join("moonship");
    let viewer = ms.open(&[moonship.to_str().unwrap(), "attach", &target]);
    ms.wait_for_screen(&viewer, |rows| rows.starts_with(&["before", "before"]));
    // What the target's program writes appears in the viewer...
    ms.ok(&["write", &target, "from outside\r"]);
    ms.wait_for_screen(&viewer, |rows| rows.contains(&"from outside"));
    // ...and what is typed into the viewer reaches the target's program.
    ms.ok(&["write", &viewer, "typed\r"]);
    ms.wait_for_screen(&target, |rows| rows.contains(&"typed"));
    ms.wait_for_screen(&viewer, |rows| rows.contains(&"typed"));
    // The viewer's size becomes the target's, and both show the same.
    ms.ok(&["resize", &viewer, "60", "10"]);
    let deadline = patience();
    while ms.ok(&["read", &target]).lines().count() != 10 {
        assert!(Instant::now() < deadline, "the target never got the viewer's size");
        std::thread::sleep(Duration::from_millis(10));
    }
    // Enough lines to scroll the smaller screen, and one wider than it.
    let lines: String = (1..=8).map(|n| format!("line {n}\r")).collect();
    ms.ok(&["write", &target, &format!("{lines}{}\rresized\r", "w".repeat(70))]);
    ms.wait_for_screen(&viewer, |rows| rows.contains(&"resized"));
    ms.wait_for_screen(&target, |rows| rows.contains(&"resized"));
    let deadline = patience();
    while ms.ok(&["read", &viewer]) != ms.ok(&["read", &target]) {
        assert!(Instant::now() < deadline, "the viewer shows:\n{}\nthe target:\n{}", ms.ok(&["read", &viewer]), ms.ok(&["read", &target]));
        std::thread::sleep(Duration::from_millis(10));
    }
    // Ctrl-\ detaches: the viewer's program ends, the target's lives on.
    ms.ok(&["write", &viewer, "\x1c"]);
    assert_eq!(ms.exit_code(&viewer), Some(0));
    ms.ok(&["write", &target, "still\r"]);
    ms.wait_for_screen(&target, |rows| rows.contains(&"still"));
}

#[test]
fn status_lists_what_each_agent_reports_through_a_crash_a_handoff_and_its_exit() {
    let ms = Moonship::new();
    let wait_for_status = |wanted: &str| {
        let deadline = patience();
        loop {
            let status = ms.ok(&["status"]);
            if status == wanted {
                return;
            }
            assert!(Instant::now() < deadline, "status is {status:?}, never {wanted:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    // A program that reports nothing is no Agent.
    let _plain = ms.open(&["sh", "-c", "echo plain; read x"]);
    // "Reading files", in base64 without padding, as the protocol allows.
    let script = r"printf '\033]7501;state=working:app=test-agent:msg=UmVhZGluZyBmaWxlcw\033\\'; read x;
        printf '\033]7501;state=blocked:kind=permission:app=test-agent\033\\'; read x";
    let agent = ms.open(&["sh", "-c", script]);
    let working = format!("{agent}\tworking\t-\ttest-agent\tReading files\n");
    wait_for_status(&working);
    // A Core crash keeps every Status.
    let crashed = ms.core_pid();
    assert!(Command::new("kill").args(["-9", crashed.trim()]).status().unwrap().success());
    wait_for_status(&working);
    assert_ne!(ms.core_pid(), crashed);
    // A new report replaces the record; a Handoff keeps it.
    ms.ok(&["write", &agent, "\r"]);
    let blocked = format!("{agent}\tblocked\tpermission\ttest-agent\t\n");
    wait_for_status(&blocked);
    ms.install_update();
    ms.ok(&["handoff"]);
    assert_eq!(ms.ok(&["status"]), blocked);
    // When the program exits, its work under way is over, also for the
    // Core that comes after a crash.
    ms.ok(&["write", &agent, "\r"]);
    wait_for_status("");
    let crashed = ms.core_pid();
    assert!(Command::new("kill").args(["-9", crashed.trim()]).status().unwrap().success());
    let deadline = patience();
    while ms.core_pid() == crashed {
        assert!(Instant::now() < deadline, "no new Core");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(ms.ok(&["status"]), "");
}

#[test]
fn an_agent_is_blocked_while_any_of_its_records_is_and_children_inherit_its_app() {
    let ms = Moonship::new();
    // "Pick one", in base64.
    let script = r"printf '\033]7501;state=working:app=test-agent\033\\'; read x;
        printf '\033]7501;state=blocked:id=task/1:kind=question:msg=UGljayBvbmU\033\\'; read x;
        printf '\033]7501;state=clear:id=task\033\\'; read x";
    let agent = ms.open(&["sh", "-c", script]);
    let wait_for_status = |wanted: String| {
        let deadline = patience();
        while ms.ok(&["status"]) != wanted {
            assert!(Instant::now() < deadline, "status is {:?}, never {wanted:?}", ms.ok(&["status"]));
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    wait_for_status(format!("{agent}\tworking\t-\ttest-agent\t\n"));
    ms.ok(&["write", &agent, "\r"]);
    wait_for_status(format!("{agent}\tblocked\tquestion\ttest-agent\tPick one\n"));
    ms.ok(&["write", &agent, "\r"]);
    wait_for_status(format!("{agent}\tworking\t-\ttest-agent\t\n"));
}

#[test]
fn a_program_starts_with_the_environment_of_the_command_that_opened_it() {
    let ms = Moonship::new();
    // This starts the Core, from an environment without the variable.
    let _first = ms.open(&["cat"]);
    let script = "echo \"[$GREETING_FROM_CLIENT] [$TERM] [$TMUX] [$HC_SCOPE$HC_TERMINAL_ID]\"; read x";
    let out = ms
        .command(&["open", "--", "sh", "-c", script])
        .env("GREETING_FROM_CLIENT", "from the client")
        .env("TERM", "vt52")
        .env("TMUX", "/tmp/tmux-1/default,1,0")
        // Herdr Core's: by the first, it ends whatever carries it once
        // its own programs are gone.
        .env("HC_SCOPE", "10000000000001-0123456789abcdef0123456789abcdef")
        .env("HC_TERMINAL_ID", "t7q")
        .output()
        .unwrap();
    assert!(out.status.success());
    let id = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    // What describes another terminal never reaches it; Moonship's own
    // TERM replaces the client's.
    ms.wait_for_screen(&id, |rows| rows.contains(&"[from the client] [xterm-256color] [] []"));
}

/// A person's Claude Code that finds itself inside another asks more than
/// they told it to, and an agent's command may well start Moonship.
#[test]
fn what_a_person_opens_runs_inside_no_agent_though_an_agents_command_started_moonship() {
    let ms = Moonship::new();
    let marks = [("CLAUDECODE", "1"), ("CLAUDE_CODE_CHILD_SESSION", "1"), ("CLAUDE_CODE_SESSION_ID", "6d9b5079"), ("OF_THE_PERSON", "kept")];
    let script = "echo \"[$CLAUDECODE$CLAUDE_CODE_CHILD_SESSION$CLAUDE_CODE_SESSION_ID] [$OF_THE_PERSON]\"";
    let mut app = AppWindow::attend(ms.command(&["app", "--control"]).envs(marks));
    assert_eq!(app.ask("new-terminal"), "ok");
    let id = newly_focused(&ms, 1);
    ms.ok(&["write", &id, &format!("{script}\r")]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"[] [kept]"));
    // Nor from the Core it started, for one that says nothing of its own.
    let text = |of: &str| [&(of.len() as u32).to_le_bytes()[..], of.as_bytes()].concat();
    let words = ["sh", "-c", &format!("{script}; read x")].map(text).concat();
    let open = [&[1u8][..], &3u32.to_le_bytes(), &words, &text("/"), &0u32.to_le_bytes()].concat();
    let mut core = std::os::unix::net::UnixStream::connect(ms.dir.join("run/core.sock")).unwrap();
    core.write_all(&[&(open.len() as u32).to_le_bytes()[..], &open].concat()).unwrap();
    let (_, opened) = read_frame(&mut core);
    let id = u32::from_le_bytes(opened[..4].try_into().unwrap()).to_string();
    ms.wait_for_screen(&id, |rows| rows.contains(&"[] [kept]"));
    // What an agent opens itself says so.
    let out = ms.command(&["open", "--", "sh", "-c", &format!("{script}; read x")]).envs(marks).output().unwrap();
    let id = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    ms.wait_for_screen(&id, |rows| rows.contains(&"[116d9b5079] [kept]"));
}

/// Reads one frame of the Core's protocol: its tag and the rest.
fn read_frame(stream: &mut std::os::unix::net::UnixStream) -> (u8, Vec<u8>) {
    let mut len = [0; 4];
    stream.read_exact(&mut len).unwrap();
    let mut frame = vec![0; u32::from_le_bytes(len) as usize];
    stream.read_exact(&mut frame).unwrap();
    (frame[0], frame[1..].to_vec())
}

#[test]
fn a_phone_and_desktop_trade_the_grid_through_hide_handoff_and_disconnect() {
    use std::os::unix::net::UnixStream;
    let ms = Moonship::new();
    let first = ms.open(&["cat"]);
    let second = ms.open(&["cat"]);
    let viewer = || {
        let stream = UnixStream::connect(ms.dir.join("run/core.sock")).unwrap();
        stream
            .set_read_timeout(Some(PATIENCE))
            .unwrap();
        stream
    };
    let mut desktop = viewer();
    let mut phone = viewer();
    let present = |stream: &mut UnixStream, id: &str, grid: Option<(u32, u32, u32)>| {
        let mut frame = vec![42];
        frame.extend(id.parse::<u32>().unwrap().to_le_bytes());
        if let Some((intent, cols, rows)) = grid {
            for field in [
                intent,
                cols << 16 | rows,
                9 << 16 | 18,
                0xffffff,
                0,
                0xffffff,
            ] {
                frame.extend(field.to_le_bytes());
            }
        }
        stream
            .write_all(&(frame.len() as u32).to_le_bytes())
            .unwrap();
        stream.write_all(&frame).unwrap();
        assert_eq!(read_frame(stream), (3, vec![]));
    };
    let rows = |id: &str| ms.ok(&["read", id]).lines().count();
    for id in [&first, &second] {
        present(&mut desktop, id, Some((1, 164, 57)));
    }
    for id in [&first, &second] {
        present(&mut phone, id, Some((0, 45, 27)));
        assert_eq!(rows(id), 57);
    }
    // Using one split activates the window, including its other split.
    present(&mut phone, &first, Some((1, 45, 27)));
    assert_eq!(rows(&first), 27);
    assert_eq!(rows(&second), 27);
    present(&mut desktop, &first, Some((0, 140, 51)));
    assert_eq!(rows(&first), 27);
    present(&mut phone, &first, None);
    present(&mut phone, &second, None);
    assert_eq!(rows(&first), 51);
    assert_eq!(rows(&second), 57);
    present(&mut phone, &first, Some((0, 45, 14)));
    assert_eq!(rows(&first), 51);
    present(&mut phone, &first, Some((1, 45, 14)));
    assert_eq!(rows(&first), 14);
    ms.install_update();
    ms.ok(&["handoff"]);
    present(&mut desktop, &first, Some((0, 150, 53)));
    assert_eq!(rows(&first), 14);
    drop(phone);
    ms.wait_for_screen(&first, |lines| lines.len() == 53);
    // Passive registrations can arrive either side of a disconnect. They
    // must not win the delayed refit, even after a Core handoff.
    let mut following = viewer();
    present(&mut following, &first, Some((2, 45, 27)));
    present(&mut following, &second, Some((2, 32, 18)));
    ms.install_update();
    ms.ok(&["handoff"]);
    present(&mut desktop, &first, None);
    assert_eq!(rows(&first), 53);
    drop(desktop);
    let mut other = viewer();
    present(&mut other, &first, Some((2, 40, 25)));
    present(&mut other, &second, Some((2, 33, 19)));
    drop(other);
    assert_eq!(rows(&first), 53);
    assert_eq!(rows(&second), 57);
    // An actual interaction brings the whole split into this window.
    present(&mut following, &first, Some((1, 45, 27)));
    assert_eq!(rows(&first), 27);
    assert_eq!(rows(&second), 18);
    // Following a new pane must not demote a different claimed pane.
    let mut passive = viewer();
    present(&mut passive, &first, Some((0, 86, 35)));
    present(&mut following, &second, Some((2, 45, 20)));
    present(&mut passive, &first, Some((0, 88, 33)));
    assert_eq!(rows(&first), 27);
    present(&mut following, &first, Some((1, 45, 29)));
    assert_eq!(rows(&second), 20);
    drop(following);
    ms.wait_for_screen(&first, |lines| lines.len() == 33);
}

/// Attaches to a Terminal as the App does, through the Core's socket.
fn attach(ms: &Moonship, id: &str) -> std::os::unix::net::UnixStream {
    use std::io::Write as _;
    let mut viewer = std::os::unix::net::UnixStream::connect(ms.dir.join("run").join("core.sock")).unwrap();
    let mut request = 5u32.to_le_bytes().to_vec();
    request.push(9);
    request.extend(id.parse::<u32>().unwrap().to_le_bytes());
    viewer.write_all(&request).unwrap();
    viewer
}

/// Reads an Attached frame and the screen that follows it, then shows it
/// on a new screen of the size it names.
fn read_screen(viewer: &mut std::os::unix::net::UnixStream) -> vt::Screen {
    let (tag, body) = read_frame(viewer);
    assert_eq!(tag, 8, "Attached");
    let size = u32::from_le_bytes(body[..4].try_into().unwrap());
    let len = u64::from_le_bytes(body[4..12].try_into().unwrap()) as usize;
    let (tag, _) = read_frame(viewer);
    assert_eq!(tag, 12, "Numbered, right after Attached");
    let mut screen = vt::Screen::new((size >> 16) as u16, size as u16);
    let mut got = 0;
    while got < len {
        let (tag, body) = read_frame(viewer);
        assert_eq!(tag, 6, "Output, after {got} of {len} bytes of the screen");
        got += body.len() - 4;
        screen.feed(&body[4..]);
    }
    assert_eq!(got, len, "the screen's length");
    screen
}

#[test]
fn a_delayed_viewer_skips_a_burst_before_it_can_hide_the_current_screen() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "read x; awk 'BEGIN { for (i = 0; i < 14000; i++) printf \"%06d some repeated test output for the delayed viewer\\n\", i }'; echo caught-up; read y; echo live; read z"]);
    let mut viewer = attach(&ms, &id);
    viewer
        .set_read_timeout(Some(PATIENCE))
        .unwrap();
    let _ = read_screen(&mut viewer);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"caught-up"));

    let mut earlier = 0;
    let mut refreshed = false;
    let mut current = Vec::new();
    while !current.windows(9).any(|part| part == b"caught-up") {
        let (tag, body) = read_frame(&mut viewer);
        if tag == 8 {
            refreshed = true;
            current.clear();
        } else if tag == 6 {
            if !refreshed {
                earlier += body.len() - 4;
            }
            current.extend_from_slice(&body[4..]);
        }
    }
    eprintln!("delayed viewer drained {earlier} old bytes");
    assert!(
        refreshed && earlier <= 256 << 10,
        "delayed viewer had to drain {earlier} old bytes before the final screen"
    );
    ms.ok(&["write", &id, "\r"]);
    let mut output = Vec::new();
    while !output.windows(4).any(|part| part == b"live") {
        let (tag, body) = read_frame(&mut viewer);
        assert_eq!(tag, 6);
        output.extend_from_slice(&body[4..]);
    }
}

/// A screen that shows images would bring all of them along again, megabytes
/// for each burst: its viewer gets what it missed where that is less.
#[test]
fn a_delayed_viewer_of_a_screen_with_images_is_sent_the_burst_and_no_screen_anew() {
    for alternate in [false, true] {
        let ms = Moonship::new();
        let program = ms.dir.join("shows.pl");
        let script = r#"use MIME::Base64; $| = 1;
print "\e[?1049h" if $ARGV[0];
my $data = encode_base64(join('', map { chr(($_ * 7) % 251) } 1 .. 1_080_000), '');
for (my $at = 0; $at < length $data; $at += 4096) { printf "\e_G%sm=%d;%s\e\\", $at ? '' : 'a=T,q=2,f=24,s=600,v=600,i=1,c=4,r=2,', $at + 4096 < length $data, substr($data, $at, 4096) }
print "shown\n"; <STDIN>; print "$_ of the burst\n" for 1 .. 16_000; print "caught-up\n"; <STDIN>"#;
        std::fs::write(&program, script).unwrap();
        let id = ms.open(&["perl", program.to_str().unwrap(), if alternate { "1" } else { "" }]);
        ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains("shown")));
        let mut viewer = attach(&ms, &id);
        viewer.set_read_timeout(Some(PATIENCE)).unwrap();
        assert_eq!(read_screen(&mut viewer).images().len(), 1);
        ms.ok(&["write", &id, "\r"]);
        ms.wait_for_screen(&id, |rows| rows.contains(&"caught-up"));
        std::thread::sleep(Duration::from_millis(200));
        let mut told = Vec::new();
        while !told.windows(9).any(|part| part == b"caught-up") {
            let (tag, body) = read_frame(&mut viewer);
            assert_eq!(tag, 6, "output alone, on the alternate screen: {alternate}");
            told.extend_from_slice(&body[4..]);
        }
        assert!(told.windows(17).any(|part| part == b"\n1 of the burst\r\n"), "from its first line on");
    }
}

#[test]
fn a_viewer_that_stops_reading_never_stops_the_program_and_catches_up_later_even_after_a_handoff() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "read x; seq -f %.0f 1 300000; echo finished; read y; echo again; read z"]);
    // An attach client that asks and then reads nothing.
    let mut viewer = attach(&ms, &id);
    let (tag, _) = read_frame(&mut viewer);
    assert_eq!(tag, 8, "Attached");
    // Megabytes of output, far more than the viewer's socket holds.
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"finished"));
    // Still behind when its Core hands off.
    ms.install_update();
    ms.ok(&["handoff"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"finished"));
    // Reading at last, the viewer is brought to the screen as it is now:
    // a fresh start, then the screen.
    viewer.set_read_timeout(Some(PATIENCE)).unwrap();
    let mut since_restart: Option<Vec<u8>> = None;
    loop {
        let (tag, body) = read_frame(&mut viewer);
        match tag {
            8 => since_restart = Some(Vec::new()),
            6 => {
                if let Some(output) = since_restart.as_mut() {
                    output.extend_from_slice(&body[4..]);
                    if output.windows(8).any(|w| w == b"finished") {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    // Caught up, it is sent the output that follows.
    ms.ok(&["write", &id, "\r"]);
    let mut output = Vec::new();
    while !output.windows(5).any(|w| w == b"again") {
        let (tag, body) = read_frame(&mut viewer);
        assert_eq!(tag, 6, "only output, once caught up");
        output.extend_from_slice(&body[4..]);
    }
}

#[test]
fn a_full_history_of_colorful_rows_survives_a_crash_a_handoff_and_an_attach() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "read x; awk 'BEGIN { for (i = 0; i < 10100; i++) { s = \"\"; for (j = 0; j < 200; j++) s = s sprintf(\"\\033[38;2;%d;%d;%dm#\", j, i % 256, (i * j) % 256); print s \"\\033[0m\" } print \"all printed\" }'; read y"]);
    ms.ok(&["resize", &id, "200", "50"]);
    ms.ok(&["write", &id, "\r"]);
    let deadline = Instant::now() + Duration::from_secs(120);
    while !ms.ok(&["read", &id]).contains("all printed") {
        assert!(Instant::now() < deadline, "never printed everything");
        std::thread::sleep(Duration::from_millis(100));
    }
    // Some twenty bytes a cell: the history keeps the rows that fit in its
    // bytes, far fewer than ten thousand, and every one of them.
    let history = ms.ok(&["read", &id, "--all"]);
    let kept = history.lines().count();
    assert!((1_000..10_000).contains(&kept), "the history kept {kept} rows");
    let crashed = ms.core_pid();
    assert!(Command::new("kill").args(["-9", crashed.trim()]).status().unwrap().success());
    ms.wait_for_screen(&id, |rows| rows.contains(&"all printed"));
    assert_ne!(ms.core_pid(), crashed);
    assert!(ms.ok(&["read", &id, "--all"]) == history, "the history rebuilt after a crash is not the same");
    ms.install_update();
    ms.ok(&["handoff"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"all printed"));
    assert!(ms.ok(&["read", &id, "--all"]) == history, "the history after a Handoff is not the same");
    // A viewer is sent the screen but not its history.
    let started = Instant::now();
    let screen = read_screen(&mut attach(&ms, &id));
    eprintln!("attached to a full colorful history in {:?}", started.elapsed());
    assert_eq!(screen.history_len(), 0);
    assert!(screen.rows().iter().any(|row| row.trim_end() == "all printed"));
}

#[test]
fn a_viewer_reading_promptly_is_shown_a_large_screen_once_however_busy_the_program() {
    let ms = Moonship::new();
    // The largest screen, every cell its own color: megabytes.
    let id = ms.open(&["sh", "-c", "read x; awk 'BEGIN { for (i = 0; i < 512; i++) { s = \"\"; for (j = 0; j < 1023; j++) s = s sprintf(\"\\033[38;2;%d;%d;%dm#\", j % 256, i % 256, (i * j) % 256); print s \"\\033[0m\" } }'; while :; do echo tick; sleep 0.01; done"]);
    ms.ok(&["resize", &id, "1024", "512"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"tick"));
    let mut viewer = attach(&ms, &id);
    let screen = read_screen(&mut viewer);
    assert!(screen.rows().iter().filter(|row| row.starts_with("###")).count() > 400);
    viewer.set_read_timeout(Some(PATIENCE)).unwrap();
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until {
        let (tag, _) = read_frame(&mut viewer);
        assert_eq!(tag, 6, "only output follows the screen while the viewer keeps up");
    }
}

/// Reads what a viewer is sent as a line of `rate` bytes a second would,
/// until `until`, and has `heard` told of each frame as it is whole: whether
/// that was all it waits for.
fn read_slowly(viewer: &mut std::os::unix::net::UnixStream, rate: f64, until: Instant, mut heard: impl FnMut(u8, &[u8]) -> bool) {
    use std::io::Read as _;
    viewer.set_nonblocking(true).unwrap();
    let (mut held, mut had, begun, mut all) = (Vec::new(), 0, Instant::now(), false);
    while !all && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
        let mut piece = vec![0; ((begun.elapsed().as_secs_f64() * rate) as usize).saturating_sub(had).min(4096)];
        let Ok(n) = viewer.read(&mut piece) else {
            // Nothing was there: the time that went is no room for later.
            had = (begun.elapsed().as_secs_f64() * rate) as usize;
            continue;
        };
        had += n;
        held.extend_from_slice(&piece[..n]);
        while held.len() >= 4 && held.len() >= 4 + u32::from_le_bytes(held[..4].try_into().unwrap()) as usize {
            let len = u32::from_le_bytes(held[..4].try_into().unwrap()) as usize;
            all |= heard(held[4], &held[5..4 + len]);
            held.drain(..4 + len);
        }
    }
    viewer.set_nonblocking(false).unwrap();
}

/// A program that draws sixty frames of 4 KB a second on the alternate
/// screen, as an agent under a finger that flicks, each with its time; and
/// says when that is over.
const DRAWS: &str = r#"$| = 1; print "\e[?1049h"; <STDIN>; for (1 .. 60 * shift) { print "\e[H", "\e[38;5;99m" x 400, sprintf("at %.3f;", time); sleep 1 / 60 } print "over"; <STDIN>"#;

/// A viewer of a program that draws for so many seconds, as it begins to.
fn drawn_for(ms: &Moonship, seconds: &str) -> std::os::unix::net::UnixStream {
    let id = ms.open(&["perl", "-MTime::HiRes=time,sleep", "-e", DRAWS, seconds]);
    let mut viewer = attach(ms, &id);
    let _ = read_screen(&mut viewer);
    ms.ok(&["write", &id, "\r"]);
    viewer
}

/// How many milliseconds ago the last frame in what a viewer was sent was
/// drawn.
fn drawn_ago(body: &[u8]) -> Option<f64> {
    let text = String::from_utf8_lossy(body);
    let at: f64 = text.rsplit_once("at ")?.1.split_once(';')?.0.parse().ok()?;
    Some((std::time::UNIX_EPOCH.elapsed().unwrap().as_secs_f64() - at) * 1000.)
}

#[test]
fn a_viewer_on_a_narrow_line_sees_what_a_program_drew_a_moment_ago_and_not_a_second_ago() {
    let ms = Moonship::new();
    let mut said = String::new();
    // A busy computer makes a go late, and what the Core does every one.
    let soon = comes(|| {
        let mut viewer = drawn_for(&ms, "7");
        // It is known for a slow one after the first second.
        let (mut screens, mut late, known) = (0, Vec::new(), Instant::now() + Duration::from_millis(1500));
        read_slowly(&mut viewer, 100_000.0, Instant::now() + Duration::from_secs(6), |tag, body| {
            screens += usize::from(tag == 8);
            late.extend(drawn_ago(body).filter(|_| Instant::now() > known));
            false
        });
        late.sort_by(f64::total_cmp);
        let of = |part: usize| late.get(late.len() * part / 100).copied().unwrap_or(f64::INFINITY);
        said = format!("{} frames, {:.0} ms old in the middle, {:.0} in nine of ten, {:.0} at most; {screens} whole screens", late.len(), of(50), of(90), of(99));
        eprintln!("{said}");
        late.len() > 60 && of(90) < 450.
    });
    assert!(soon, "in no go: {said}");
}

#[test]
fn a_viewer_on_a_narrow_line_gets_every_line_a_shell_prints_in_a_burst() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "read x; seq -f 'line %05.0f of what a shell prints in one go' 1 1500; read y"]);
    let mut viewer = attach(&ms, &id);
    let _ = read_screen(&mut viewer);
    ms.ok(&["write", &id, "\r"]);
    let (mut screens, mut text) = (0, Vec::new());
    read_slowly(&mut viewer, 60_000.0, patience(), |tag, body| {
        screens += usize::from(tag == 8);
        if tag == 6 {
            text.extend_from_slice(&body[4..]);
        }
        let new = text.len().saturating_sub(body.len() + 16);
        text[new..].windows(11).any(|part| part == b"line 01500 ")
    });
    let text = String::from_utf8_lossy(&text);
    assert_eq!(screens, 0, "its screen was sent anew");
    assert_eq!((1..=1500).filter(|n| !text.contains(&format!("line {n:05} "))).count(), 0, "lines that never came");
}

#[test]
fn a_viewer_reading_promptly_gets_each_frame_and_no_screen_of_a_program_that_draws() {
    let ms = Moonship::new();
    let mut said = String::new();
    let all = comes(|| {
        let mut viewer = drawn_for(&ms, "3");
        viewer.set_read_timeout(Some(PATIENCE)).unwrap();
        let (mut screens, mut drawn, mut oldest) = (0, Vec::new(), 0_f64);
        while screens == 0 && !drawn.ends_with(b"over") {
            let (tag, body) = read_frame(&mut viewer);
            screens += usize::from(tag == 8);
            if tag == 6 {
                oldest = oldest.max(drawn_ago(&body).unwrap_or_default());
                drawn.extend_from_slice(&body[4..]);
            }
        }
        let frames = drawn.windows(3).filter(|part| part == b"at ").count();
        said = format!("{screens} whole screens and {frames} frames, the oldest of {oldest:.0} ms");
        // On a busy computer this reader, or the Core, comes to one late: a
        // screen in place of the next is right then, and says nothing.
        assert!((screens, frames) == (0, 180) || oldest > 80., "{said}");
        (screens, frames) == (0, 180)
    });
    assert!(all, "in no go: {said}");
}

#[test]
fn a_program_is_told_the_size_its_screen_has_however_large_the_size_asked_for() {
    let ms = Moonship::new();
    let sizes = ms.dir.join("sizes");
    let id = ms.open(&["sh", "-c", "while read x; do stty size >> \"$0\"; done", sizes.to_str().unwrap()]);
    // `resize` refuses a size of 0 itself.
    for (n, (cols, rows)) in [("5000", "5000"), ("1", "1"), ("80", "24")].into_iter().enumerate() {
        ms.ok(&["resize", &id, cols, rows]);
        ms.ok(&["write", &id, "\r"]);
        let deadline = patience();
        while std::fs::read_to_string(&sizes).map_or(0, |s| s.lines().count()) <= n {
            assert!(Instant::now() < deadline, "the program never reported its size");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    assert_eq!(std::fs::read_to_string(&sizes).unwrap(), format!("{} {}\n1 1\n24 80\n", vt::MAX_ROWS, vt::MAX_COLS));
}

#[test]
fn render_draws_every_cell_of_a_terminal_exactly_into_a_png() {
    let ms = Moonship::new();
    // A red background, a green full block, a blank, an orange H; no cursor.
    let id = ms.open(&["sh", "-c", "read x; printf '\\033[?25l\\033[H\\033[48;2;200;30;40m \\033[0m\\033[38;2;10;200;90m\\342\\226\\210\\033[0m \\033[38;2;250;160;20mH'; read y"]);
    ms.ok(&["resize", &id, "10", "3"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[0].ends_with('H'));
    let png = ms.dir.join("screen.png");
    ms.ok(&["render", &id, png.to_str().unwrap()]);
    let (width, height, rgba) = desktop::png::read(&png).unwrap();
    assert!(width % 10 == 0 && height % 3 == 0, "{width}x{height} is not a whole number of cells");
    let (cw, ch) = (width / 10, height / 3);
    let pixel = |x: usize, y: usize| <[u8; 4]>::try_from(&rgba[(y * width + x) * 4..][..4]).unwrap();
    let cell = |col: usize, row: usize| (0..ch).flat_map(move |y| (0..cw).map(move |x| (col * cw + x, row * ch + y)));
    let background = pixel(width - 1, height - 1);
    assert!(cell(0, 0).all(|(x, y)| pixel(x, y) == [200, 30, 40, 255]), "the first cell is its background, exactly");
    assert!(cell(1, 0).all(|(x, y)| pixel(x, y) == [10, 200, 90, 255]), "a full block fills its cell, exactly");
    assert!(cell(2, 0).all(|(x, y)| pixel(x, y) == background), "a blank cell is the background");
    let orange = [250, 160, 20, 255];
    assert!(cell(3, 0).any(|(x, y)| pixel(x, y) == orange), "where an H covers a pixel, the pixel is its color, exactly");
    let between = |p: [u8; 4]| (0..3).all(|c| p[c] >= background[c].min(orange[c]) && p[c] <= background[c].max(orange[c]));
    assert!(cell(3, 0).all(|(x, y)| between(pixel(x, y))), "an H's edges blend its color over the background");
    for row in 0..3 {
        for col in (0..10).filter(|&col| row > 0 || col > 3) {
            assert!(cell(col, row).all(|(x, y)| pixel(x, y) == background), "cell {col},{row} is blank, ink stays in its cell");
        }
    }
}

/// A terminal drawn into a PNG by `moonship render`, read back cell by cell.
struct Picture {
    width: usize,
    rgba: Vec<u8>,
    cell: (usize, usize),
}

impl Picture {
    fn render(ms: &Moonship, id: &str, cols: usize, rows: usize) -> Picture {
        let png = ms.dir.join("screen.png");
        ms.ok(&["render", id, png.to_str().unwrap()]);
        Picture::read(&png, cols, rows)
    }

    fn read(png: &std::path::Path, cols: usize, rows: usize) -> Picture {
        let (width, height, rgba) = desktop::png::read(png).unwrap();
        assert!(width % cols == 0 && height % rows == 0, "{width}x{height} is not a whole number of cells");
        Picture { width, rgba, cell: (width / cols, height / rows) }
    }

    fn pixel(&self, (x, y): (usize, usize)) -> [u8; 4] {
        <[u8; 4]>::try_from(&self.rgba[(y * self.width + x) * 4..][..4]).unwrap()
    }

    /// The pixels of `cols` cells of a row, from a column on.
    fn cells(&self, col: usize, row: usize, cols: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
        let (cw, ch) = self.cell;
        (0..ch).flat_map(move |y| (0..cw * cols).map(move |x| (col * cw + x, row * ch + y)))
    }

    /// The pixels of a cell that differ from a color.
    fn ink(&self, col: usize, row: usize, cols: usize, background: [u8; 4]) -> Vec<(usize, usize)> {
        self.cells(col, row, cols).filter(|&p| self.pixel(p) != background).collect()
    }
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for i in 0..chunk.len() + 1 {
            out.push(char::from(ALPHABET[(n >> (18 - 6 * i) & 63) as usize]));
        }
    }
    out
}

/// A command of the kitty graphics protocol, its payload in base64.
fn kitty(keys: &str, payload: &[u8]) -> Vec<u8> {
    format!("\x1b_G{keys};{}\x1b\\", base64(payload)).into_bytes()
}

/// A PNG file: its size, bits a sample and color type as its header gives
/// them, its rows as stored, unfiltered, and a palette if it has one.
fn png(width: u32, height: u32, depth: u8, color: u8, rows: &[&[u8]], palette: Option<&[u8]>) -> Vec<u8> {
    use std::ffi::{c_int, c_uint, c_ulong};
    #[link(name = "z")]
    unsafe extern "C" {
        fn compress2(dest: *mut u8, dest_len: *mut c_ulong, source: *const u8, source_len: c_ulong, level: c_int) -> c_int;
        fn crc32(crc: c_ulong, buffer: *const u8, len: c_uint) -> c_ulong;
    }
    let chunk = |out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        // SAFETY: the bytes just written.
        let crc = unsafe { crc32(0, out[start..].as_ptr(), (out.len() - start) as c_uint) };
        out.extend_from_slice(&(crc as u32).to_be_bytes());
    };
    let raw: Vec<u8> = rows.iter().flat_map(|row| std::iter::once(0).chain(row.iter().copied())).collect();
    let mut packed = vec![0u8; raw.len() + 64];
    let mut len = packed.len() as c_ulong;
    // SAFETY: room for what zlib writes of so few bytes, and their length.
    assert_eq!(unsafe { compress2(packed.as_mut_ptr(), &mut len, raw.as_ptr(), raw.len() as c_ulong, 6) }, 0);
    packed.truncate(len as usize);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let header = [&width.to_be_bytes()[..], &height.to_be_bytes(), &[depth, color, 0, 0, 0]].concat();
    chunk(&mut out, b"IHDR", &header);
    if let Some(palette) = palette {
        chunk(&mut out, b"PLTE", palette);
    }
    chunk(&mut out, b"IDAT", &packed);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// A Terminal of `cols` by `rows` showing `output` from its top left, the
/// cursor hidden, once its program has printed it all and `done` on the
/// last row.
fn showing(ms: &Moonship, output: &[u8], cols: usize, rows: usize) -> String {
    let file = ms.dir.join("output");
    let done = format!("\x1b[{rows};1Hdone");
    std::fs::write(&file, [&b"\x1b[?25l\x1b[2J\x1b[H"[..], output, done.as_bytes()].concat()).unwrap();
    let id = ms.open(&["sh", "-c", r#"read go; cat "$1"; read wait"#, "sh", file.to_str().unwrap()]);
    ms.ok(&["resize", &id, &cols.to_string(), &rows.to_string()]);
    ms.ok(&["write", &id, "\r"]);
    wait_for_line(ms, &id, "done");
    id
}

#[test]
fn render_draws_an_image_over_the_cells_it_was_put_on_stretched_as_asked() {
    let ms = Moonship::new();
    // Four quarters of two by two pixels: red, green; blue, white. Put over
    // four columns and two rows.
    let (r, g, b, w) = ([255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]);
    let pixels: Vec<u8> = [[r, r, g, g], [r, r, g, g], [b, b, w, w], [b, b, w, w]].iter().flatten().flatten().copied().collect();
    // And its red quarter alone, put again below over four columns.
    let output = [kitty("a=T,i=1,f=24,s=4,v=4,c=4,r=2,C=1,q=2", &pixels), b"\x1b[3;1H".to_vec(), kitty("a=p,i=1,w=2,h=2,c=4,r=1,C=1,q=2", &[])].concat();
    let id = showing(&ms, &output, 10, 4);
    let picture = Picture::render(&ms, &id, 10, 4);
    let (cw, ch) = picture.cell;
    // Each quarter its color exactly, away from where it meets the others.
    assert_eq!(picture.pixel((cw / 2, ch / 4)), [255, 0, 0, 255]);
    assert_eq!(picture.pixel((3 * cw + cw / 2, ch / 4)), [0, 255, 0, 255]);
    assert_eq!(picture.pixel((cw / 2, ch + 3 * ch / 4)), [0, 0, 255, 255]);
    assert_eq!(picture.pixel((3 * cw + cw / 2, ch + 3 * ch / 4)), [255, 255, 255, 255]);
    // A part of it shows nothing of the rest, up to its edges.
    assert!(picture.cells(0, 2, 4).all(|p| picture.pixel(p) == [255, 0, 0, 255]), "the red quarter alone");
    // And none of it past its cells.
    let background = picture.pixel((9 * cw + cw / 2, ch / 2));
    assert!(picture.cells(4, 0, 6).chain(picture.cells(4, 2, 6)).all(|p| picture.pixel(p) == background), "the image stays in its cells");
}

#[test]
fn render_draws_an_image_of_negative_z_under_the_text_and_others_over_it() {
    let ms = Moonship::new();
    // Green text; a red image under its first two cells, one over the next two.
    let red = [255, 0, 0];
    let output = [&b"\x1b[38;2;10;200;90mXXXX\x1b[1;1H"[..], &kitty("a=T,f=24,s=1,v=1,c=2,r=1,z=-1,C=1,q=2", &red), b"\x1b[1;3H", &kitty("a=T,f=24,s=1,v=1,c=2,r=1,C=1,q=2", &red)].concat();
    let id = showing(&ms, &output, 10, 3);
    let picture = Picture::render(&ms, &id, 10, 3);
    let (green, red) = ([10, 200, 90, 255], [255, 0, 0, 255]);
    assert!(picture.cells(0, 0, 2).any(|p| picture.pixel(p) == green), "the text shows over the image under it");
    assert!(picture.cells(0, 0, 2).any(|p| picture.pixel(p) == red), "the image under the text shows around it");
    assert!(picture.cells(2, 0, 2).all(|p| picture.pixel(p) == red), "an image over the text hides it");
}

/// Claude Code draws its pictures so: the image goes wherever the text goes.
#[test]
fn render_draws_an_image_on_the_cells_a_program_prints_for_it_and_after_a_crash_too() {
    let ms = Moonship::new();
    let (r, g, b, w) = ([255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]);
    let pixels: Vec<u8> = [[r, r, g, g], [r, r, g, g], [b, b, w, w], [b, b, w, w]].iter().flatten().flatten().copied().collect();
    // Fit in a box of four columns and two rows, of which the second row is
    // printed first, from its second column on, and then the first.
    let cell = |row: usize, col: usize| format!("\u{10eeee}{}{}", ['\u{305}', '\u{30d}'][row], ['\u{305}', '\u{30d}', '\u{30e}', '\u{310}'][col]);
    let row = |row: usize, from: usize| (from..4).map(|col| cell(row, col)).collect::<String>();
    let text = format!("\x1b[38;5;7m\x1b[1;1H{}\x1b[3;1H{}\x1b[m", row(1, 1), row(0, 0));
    let id = showing(&ms, &[kitty("a=T,U=1,i=7,f=24,s=4,v=4,c=4,r=2,q=2", &pixels), text.into_bytes()].concat(), 10, 5);
    let shown = Picture::render(&ms, &id, 10, 5);
    let (cw, ch) = shown.cell;
    // Its proportions kept, it stands in the middle of the box, from edge to
    // edge the shorter way.
    let side = (4 * cw).min(2 * ch);
    let (left, top) = ((4 * cw - side) / 2, (2 * ch - side) / 2);
    let at = |x: usize, y: usize| shown.pixel((x, y));
    assert_eq!(at(left + side / 4, 2 * ch + top + (ch - top) / 2), [255, 0, 0, 255], "the row above, printed below");
    assert_eq!(at(left + 3 * side / 4, 2 * ch + top + (ch - top) / 2), [0, 255, 0, 255]);
    assert_eq!(at(left + 3 * side / 4 - cw, (ch - top) / 2), [255, 255, 255, 255], "the row below, its first column left out");
    let background = at(9 * cw + cw / 2, ch / 2);
    assert!(shown.cells(4, 2, 6).chain(shown.cells(0, 1, 10)).chain(shown.cells(0, 3, 10)).all(|p| shown.pixel(p) == background), "nothing but the image is drawn there");
    assert_eq!(ms.ok(&["read", &id]).trim(), "done", "nothing to read where it is");
    // A resize has the Keeper take the screen as it is, with small images.
    ms.ok(&["resize", &id, "11", "5"]);
    ms.crash_core();
    let after = Picture::render(&ms, &id, 11, 5);
    assert_eq!(after.pixel((left + side / 4, 2 * ch + top + (ch - top) / 2)), [255, 0, 0, 255], "it is there again");
}

#[test]
fn render_lays_an_image_with_alpha_over_what_is_under_it() {
    let ms = Moonship::new();
    // Red at half alpha, as programs send it, its color not premultiplied.
    let id = showing(&ms, &kitty("a=T,f=32,s=1,v=1,c=2,r=1,C=1,q=2", &[255, 0, 0, 128]), 10, 3);
    let picture = Picture::render(&ms, &id, 10, 3);
    let (cw, ch) = picture.cell;
    let background = picture.pixel((9 * cw + cw / 2, ch / 2));
    let alpha = 128.0 / 255.0;
    let expected = |c: usize| f64::from([255, 0, 0][c]) * alpha + f64::from(background[c]) * (1.0 - alpha);
    let p = picture.pixel((cw / 2, ch / 2));
    assert!((0..3).all(|c| (f64::from(p[c]) - expected(c)).abs() <= 2.0), "{p:?} over {background:?}");
}

#[test]
fn render_draws_pngs_of_every_kind() {
    let ms = Moonship::new();
    // A pixel each: grey; grey with alpha; from a palette; sixteen bits a
    // channel; color with alpha.
    let pngs = [
        (png(1, 1, 8, 0, &[&[77]], None), [77, 77, 77]),
        (png(1, 1, 8, 4, &[&[200, 255]], None), [200, 200, 200]),
        (png(1, 1, 8, 3, &[&[0]], Some(&[200, 100, 50])), [200, 100, 50]),
        (png(1, 1, 16, 2, &[&[0x80, 0x80, 0x40, 0x40, 0xc0, 0xc0]], None), [128, 64, 192]),
        (png(1, 1, 8, 6, &[&[10, 20, 30, 255]], None), [10, 20, 30]),
    ];
    let mut output = Vec::new();
    for (i, (png, _)) in pngs.iter().enumerate() {
        output.extend_from_slice(format!("\x1b[1;{}H", 2 * i + 1).as_bytes());
        output.extend_from_slice(&kitty("a=T,f=100,c=1,r=1,C=1,q=2", png));
    }
    let id = showing(&ms, &output, 12, 3);
    let picture = Picture::render(&ms, &id, 12, 3);
    let (cw, ch) = picture.cell;
    for (i, (_, color)) in pngs.iter().enumerate() {
        let p = picture.pixel((2 * i * cw + cw / 2, ch / 2));
        assert!((0..3).all(|c| p[c].abs_diff(color[c]) <= 4), "PNG {i}: {p:?}, not {color:?}");
    }
}

/// Whether a pixel blends one color over another, as text's edges do.
fn between(p: [u8; 4], a: [u8; 4], b: [u8; 4]) -> bool {
    (0..3).all(|c| p[c] >= a[c].min(b[c]) && p[c] <= a[c].max(b[c]))
}

#[test]
fn render_shapes_a_cluster_of_code_points_into_one_glyph_of_its_color() {
    let ms = Moonship::new();
    // In orange: an e, a blank, and an e with a combining acute accent.
    let id = ms.open(&["sh", "-c", "read x; printf '\\033[?25l\\033[H\\033[38;2;250;160;20me e\\314\\201'; read y"]);
    ms.ok(&["resize", &id, "4", "2"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[0].ends_with('\u{301}'));
    let picture = Picture::render(&ms, &id, 4, 2);
    let background = picture.pixel((picture.width - 1, picture.cell.1 * 2 - 1));
    let orange = [250, 160, 20, 255];
    let accented = picture.ink(2, 0, 1, background);
    assert!(accented.iter().any(|&p| picture.pixel(p) == orange), "a cluster of text is its color, exactly");
    assert!(accented.iter().all(|&p| between(picture.pixel(p), background, orange)), "and only its color");
    let plain = picture.ink(0, 0, 1, background);
    let top = |ink: &[(usize, usize)]| ink.iter().map(|&(_, y)| y).min().expect("drawn");
    let bottom = |ink: &[(usize, usize)]| ink.iter().map(|&(_, y)| y).max().expect("drawn");
    assert!(top(&accented) < top(&plain), "its accent is drawn above the e");
    assert_eq!(bottom(&accented), bottom(&plain), "on the baseline of every other character");
    for (col, row) in [(1, 0), (3, 0), (0, 1), (1, 1), (2, 1), (3, 1)] {
        assert!(picture.ink(col, row, 1, background).is_empty(), "cell {col},{row} is blank");
    }
}

#[test]
fn render_fits_color_glyphs_and_wide_text_into_their_cells() {
    let ms = Moonship::new();
    // Row 1: a red heart and a blue x; then a grinning face, the Turkish
    // flag, a family and a Devanagari conjunct, each followed by a blank,
    // and the Bismillah, a character many cells wide in any font, followed
    // by an x. Row 2: a man, then blanks.
    let text = "\\033[38;2;250;0;0m\\342\\235\\244\\033[38;2;0;0;250mx \\360\\237\\230\\200 \\360\\237\\207\\271\\360\\237\\207\\267 \
                \\360\\237\\221\\250\\342\\200\\215\\360\\237\\221\\251\\342\\200\\215\\360\\237\\221\\247 \\340\\244\\225\\340\\245\\215\\340\\244\\267\\340\\244\\277 \\357\\267\\275x\
                \\r\\n\\360\\237\\221\\250";
    let id = ms.open(&["sh", "-c", &format!("read x; printf '\\033[?25l\\033[H{text}'; read y")]);
    ms.ok(&["resize", &id, "16", "2"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows.len() > 1 && rows[1].starts_with('\u{1f468}'));
    let picture = Picture::render(&ms, &id, 16, 2);
    let background = picture.pixel((picture.width - 1, picture.cell.1 * 2 - 1));
    let (red, blue) = ([250, 0, 0, 255], [0, 0, 250, 255]);
    let colored = |ink: &[(usize, usize)]| ink.iter().any(|&p| !between(picture.pixel(p), background, blue));
    assert!(picture.ink(0, 0, 1, background).iter().all(|&p| between(picture.pixel(p), background, red)), "a heart without U+FE0F is text");
    assert!(picture.ink(1, 0, 1, background).iter().all(|&p| between(picture.pixel(p), background, blue)), "and stays in its cell");
    let (face, flag, family) = (picture.ink(3, 0, 2, background), picture.ink(6, 0, 2, background), picture.ink(9, 0, 2, background));
    assert!(colored(&face) && colored(&flag) && colored(&family), "emoji are drawn in their own colors");
    assert!(flag.iter().any(|&p| { let [r, g, b, _] = picture.pixel(p); r > 200 && g < 80 && b < 80 }), "a flag is one glyph, red");
    let man = picture.ink(0, 1, 2, background);
    let shape = |ink: &[(usize, usize)], col: usize, row: usize| -> Vec<(usize, usize)> {
        ink.iter().map(|&(x, y)| (x - col * picture.cell.0, y - row * picture.cell.1)).collect()
    };
    assert_ne!(shape(&family, 9, 0), shape(&man, 0, 1), "a family is one glyph, not its first person");
    assert!(!picture.ink(12, 0, 1, background).is_empty(), "the conjunct is drawn");
    // Text wider than its cells is narrowed to fit them, not cut off.
    let height = |ink: &[(usize, usize)]| ink.iter().map(|&(_, y)| y).max().expect("drawn") - ink.iter().map(|&(_, y)| y).min().unwrap();
    assert!(height(&picture.ink(14, 0, 1, background)) < height(&picture.ink(1, 0, 1, background)), "the Bismillah is shorter than an x");
    // Every glyph stays in its cells, fitted to them: the blanks between
    // them, and the second row's, are untouched.
    for (col, row) in [(2, 0), (5, 0), (8, 0), (11, 0), (13, 0)].into_iter().chain((2..16).map(|col| (col, 1))) {
        assert!(picture.ink(col, row, 1, background).is_empty(), "cell {col},{row} is blank");
    }
    // An emoji is whole, shrunk to fit its two cells, and centered in them.
    let (left, right) = (face.iter().map(|&(x, _)| x).min().unwrap() - 3 * picture.cell.0, 5 * picture.cell.0 - 1 - face.iter().map(|&(x, _)| x).max().unwrap());
    let (top, bottom) = (face.iter().map(|&(_, y)| y).min().unwrap(), picture.cell.1 - 1 - face.iter().map(|&(_, y)| y).max().unwrap());
    assert!(left > 0 && right > 0 && top > 0 && bottom > 0, "{left}, {right}, {top} and {bottom} pixels from its cells' edges");
    assert!(left.abs_diff(right) <= 1 && top.abs_diff(bottom) <= 1, "{left} pixels to its left, {right} to its right, {top} above, {bottom} below");
}

#[test]
fn render_lets_a_symbol_wider_than_its_cell_use_a_blank_after_it() {
    let ms = Moonship::new();
    // In orange, the corner Claude Code puts before a tool's result (a
    // symbol half again as wide as a cell, in the font that has it) before
    // a blank, and before a blue x; then a Devanagari conjunct and a Tamil
    // letter, text as wide or wider, each before a blank.
    let text = "\\033[38;2;250;160;20m\\342\\216\\277 \\342\\216\\277\\033[38;2;0;0;250mx\\033[38;2;250;160;20m \\340\\244\\225\\340\\245\\215\\340\\244\\267\\340\\244\\277 \\340\\256\\224 ";
    let id = ms.open(&["sh", "-c", &format!("read x; printf '\\033[?25l\\033[H{text}'; read y")]);
    ms.ok(&["resize", &id, "10", "1"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[0].contains('\u{b94}'));
    let picture = Picture::render(&ms, &id, 10, 1);
    let background = picture.pixel((picture.width - 1, 0));
    let (orange, blue) = ([250, 160, 20, 255], [0, 0, 250, 255]);
    let cw = picture.cell.0;
    let (free, tight) = (picture.ink(0, 0, 2, background), picture.ink(2, 0, 1, background));
    let height = |ink: &[(usize, usize)]| ink.iter().map(|&(_, y)| y).max().expect("drawn") - ink.iter().map(|&(_, y)| y).min().unwrap();
    assert!(free.iter().any(|&(x, _)| x >= cw), "a symbol wider than its cell goes on into the blank after it");
    assert!(height(&free) > height(&tight), "drawn larger there than where it must fit its cell");
    assert!(picture.ink(3, 0, 1, background).iter().all(|&p| between(picture.pixel(p), background, blue)), "where it must, it keeps to its cell");
    assert!(picture.ink(2, 0, 1, background).iter().all(|&p| between(picture.pixel(p), background, orange)), "which the x after it does too");
    for col in [5, 7] {
        assert!(!picture.ink(col, 0, 1, background).is_empty() && picture.ink(col + 1, 0, 1, background).is_empty(), "text keeps to its cell, so a word's letters keep one size");
    }
}

#[test]
fn the_app_draws_the_colors_a_program_gives_its_cells_over_their_card() {
    let ms = Moonship::new();
    // Cells on red at the top left, and nothing else.
    let id = ms.open(&["sh", "-c", r"printf '\033[?25l\033[41m      \033[0m'; exec cat"]);
    let mut app = AppWindow::open_app(&ms);
    let described = app.describe_until(|d| d.find("pane", &id).is_some());
    let [x, y, ..] = described.find("pane", &id).unwrap();
    let (width, _, _) = app.frame(&ms);
    // The dark theme's red, where the first cell is, on the card the Main
    // area shows the Terminal on.
    let red = [0xff, 0x45, 0x3a];
    app.frame_until(&ms, |pixels| pixels[((y + 2) * width + x + 2) * 4..][..3] == red);
}

#[test]
fn the_app_shows_a_terminal_as_render_draws_it() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "read x; printf '\\033[?25l\\033[H\\033[38;2;250;160;20mhello \\342\\224\\200\\342\\224\\200 ok'; read y"]);
    ms.ok(&["resize", &id, "20", "3"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[0].ends_with("ok"));
    let rendered = Picture::render(&ms, &id, 20, 3);
    let mut app = AppWindow::open(&ms, &id);
    let (width, height, pixels) = app.frame(&ms);
    // A window is a whole number of points, so it may be a pixel taller
    // than the cells: the rest is the screen's background.
    assert_eq!(width, rendered.width, "as wide as the Terminal's cells");
    let cells = rendered.rgba.len();
    assert!(height * width * 4 >= cells && height - cells / width / 4 <= 1, "{height} pixels tall");
    assert!(pixels[..cells] == rendered.rgba[..], "the window shows the screen exactly as render draws it");
    let background = rendered.pixel((width - 1, 0));
    assert!(pixels[cells..].chunks(4).all(|p| p == background), "and the rest is its background");
}

#[test]
fn the_app_shows_the_images_a_terminal_shows_and_one_sent_again_under_its_id_anew() {
    let ms = Moonship::new();
    // Image 1 red over four columns and two rows; once told, sent again
    // green under the same id, and put again.
    let put = |rgb: [u8; 3], word: &str| [&b"\x1b[?25l\x1b[H"[..], &kitty("a=T,i=1,f=24,s=1,v=1,c=4,r=2,C=1,q=2", &rgb), format!("\x1b[3;1H{word}").as_bytes()].concat();
    let (first, second) = (ms.dir.join("first"), ms.dir.join("second"));
    std::fs::write(&first, put([255, 0, 0], "one")).unwrap();
    // And, the size of cells known from the window, a white cell put four
    // pixels in and six down.
    let offset = [&b"\x1b[1;7H"[..], &kitty("a=T,f=24,s=1,v=1,c=1,r=1,X=4,Y=6,C=1,q=2", &[255, 255, 255])].concat();
    std::fs::write(&second, [put([0, 255, 0], "two"), offset].concat()).unwrap();
    let script = r#"read go; cat "$1"; read again; cat "$2"; read wait"#;
    let id = ms.open(&["sh", "-c", script, "sh", first.to_str().unwrap(), second.to_str().unwrap()]);
    ms.ok(&["resize", &id, "20", "3"]);
    ms.ok(&["write", &id, "\r"]);
    wait_for_line(&ms, &id, "one");
    let (cw, ch) = Picture::render(&ms, &id, 20, 3).cell;
    // A pixel in the middle of the image, in a window `cols` cells wide.
    let middle = |pixels: &[u8], cols: usize| <[u8; 4]>::try_from(&pixels[(ch * cols * cw + 2 * cw) * 4..][..4]).unwrap();
    // The window opens on the image, sent before it.
    let mut app = AppWindow::open(&ms, &id);
    app.frame_until(&ms, |pixels| middle(pixels, 20) == [255, 0, 0, 255]);
    // Sent again as the window shows it: another image, drawn anew.
    ms.ok(&["write", &id, "\r"]);
    wait_for_line(&ms, &id, "two");
    let at = |pixels: &[u8], (x, y): (usize, usize)| <[u8; 4]>::try_from(&pixels[(y * 20 * cw + x) * 4..][..4]).unwrap();
    let (_, _, pixels) = app.frame_until(&ms, |pixels| middle(pixels, 20) == [0, 255, 0, 255] && at(pixels, (6 * cw + 6, 8)) == [255, 255, 255, 255]);
    assert_ne!(at(&pixels, (6 * cw + 2, 3)), [255, 255, 255, 255], "the white cell starts four pixels in and six down");
    // A resize brings the window a new screen: the same image on it.
    assert_eq!(app.ask(&format!("resize {} {}", 30 * cw / 2, 4 * ch / 2)), "ok");
    ms.wait_for_screen(&id, |rows| rows.len() == 4);
    let (width, _, pixels) = app.frame_until(&ms, |pixels| pixels.len() == 30 * cw * 4 * ch * 4);
    assert_eq!((width, middle(&pixels, 30)), (30 * cw, [0, 255, 0, 255]));
}

#[test]
fn a_smaller_window_shows_all_four_corners_while_another_sizes_the_terminal() {
    let ms = Moonship::new();
    // Paint the corners of the program's actual screen. The last column
    // and last row must still be visible to the other viewer.
    let id = ms.open(&["sh", "-c", r#"read go
        printf '\033[2J\033[H\033[48;2;250;20;41m \033[1;9999H\033[48;2;250;20;42m '
        printf '\033[9999;1H\033[48;2;250;20;43m \033[9999;9999H\033[48;2;250;20;44m \033[0m\033[H\033[?25l'
        printf '\033[12;40H\033[48;2;25;210;31m\033]8;;https://example.com/link\033\\LINK\033]8;;\033\\\033[0m'
        read wait"#]);
    let mut small = AppWindow::open_app(&ms);
    small.describe_until(|d| d.find("pane", &id).is_some());
    small.ask("resize 763 467");
    small.ask("focus out");
    small.settles();
    let short = ms.ok(&["read", &id]).lines().count();
    let mut large = AppWindow::open_app(&ms);
    large.describe_until(|d| d.find("pane", &id).is_some());
    large.ask("resize 1170 780");
    large.ask("focus in");
    large.settles();
    let tall = ms.ok(&["read", &id]).lines().count();
    assert!(tall > short);
    ms.ok(&["write", &id, "\r"]);
    let corners = |p: &[u8; 4]| p[..2] == [250, 20] && (41..=44).contains(&p[2]);
    for window in [&mut large, &mut small] {
        let [x, y, w, h] = window.describe().find("pane", &id).unwrap();
        let (width, _, pixels) =
            window.frame_until(&ms, |pixels| pixels.as_chunks::<4>().0.iter().any(corners));
        let mut seen = [false; 4];
        for (at, p) in pixels
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter(|(_, p)| corners(p))
        {
            seen[usize::from(p[2] - 41)] = true;
            assert!((x..x + w).contains(&(at % width)) && (y..y + h).contains(&(at / width)));
        }
        assert_eq!(seen, [true; 4], "corners visible in the {width}px window");
    }
    assert_eq!(ms.ok(&["read", &id]).lines().count(), tall);
    // Hit-test the fitted rendering without claiming a different size.
    let (width, _, pixels) = small.frame_until(&ms, |rgba| {
        rgba.as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[..3] == [25, 210, 31])
    });
    let at = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .position(|p| p[..3] == [25, 210, 31])
        .unwrap();
    // The very first painted pixel, even when a cell is a fractional
    // number of pixels wide or tall.
    let (x, y) = (at % width, at / width);
    assert_eq!(small.ask(&format!("mouse move 0 {x} {y} 1 command")), "ok");
    assert_eq!(small.ask("link"), "ok https://example.com/link");
    small.settles();
    assert_eq!(ms.ok(&["read", &id]).lines().count(), tall);
    let point = small.describe().center("pane", &id);
    small.click_at(point);
    ms.wait_for_screen(&id, |screen| screen.len() == short);
}

#[test]
fn an_image_in_pixels_tracks_the_same_cells_in_windows_with_different_fonts() {
    let ms = Moonship::new();
    let file = ms.dir.join("screen");
    let image = [32, 249, 81];
    // Eight colored cells above an image whose size is in *pixels*,
    // as reported to the program by the active window.
    let output = [
        b"\x1b[2J\x1b[H\x1b[48;2;242;19;38m        \x1b[0m\x1b[3;1H".to_vec(),
        kitty("a=T,f=24,s=64,v=32,C=1,q=2", &image.repeat(64 * 32)),
    ];
    std::fs::write(&file, output.concat()).unwrap();
    let id = ms.open(&[
        "sh",
        "-c",
        r#"read go; cat "$1"; read wait"#,
        "sh",
        file.to_str().unwrap(),
    ]);
    let mut small = AppWindow::open_app(&ms);
    small.describe_until(|d| d.find("pane", &id).is_some());
    small.ask("resize 760 462");
    let mut large = AppWindow::open_app(&ms);
    large.describe_until(|d| d.find("pane", &id).is_some());
    large.ask("resize 1440 990");
    for _ in 0..8 {
        large.ask("bigger");
    }
    large.ask("focus in");
    large.settles();
    ms.ok(&["write", &id, "\r"]);
    let measure = |window: &mut AppWindow| {
        let (width, _, pixels) = window.frame_until(&ms, |p| {
            p.as_chunks::<4>().0.iter().any(|p| p[..3] == image)
        });
        let span = |color: [u8; 3]| {
            let row = pixels
                .chunks_exact(width * 4)
                .find(|r| r.as_chunks::<4>().0.iter().any(|p| p[..3] == color))
                .unwrap();
            row.as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[..3] == color)
                .count()
        };
        (span([242, 19, 38]), span(image))
    };
    let (cells, pixels) = measure(&mut large);
    assert_eq!(pixels, 64);
    let (fitted, drawn) = measure(&mut small);
    let expected = (pixels as f64 * fitted as f64 / cells as f64).round() as usize;
    assert!(
        drawn.abs_diff(expected) <= 2,
        "{drawn}px in {fitted}px, expected {expected}px"
    );
}

#[test]
fn a_desktop_following_another_viewers_tab_keeps_its_grid_until_input() {
    let ms = Moonship::new();
    let a = ms.open(&["cat"]);
    let b = ms.open(&["cat"]);
    ms.ok(&["focus", &b]);
    let mut desktop = AppWindow::open_app(&ms);
    desktop.describe_until(|d| d.find("pane", &b).is_some());
    desktop.ask("resize 1150 825");
    desktop.ask("focus out");
    desktop.settles();
    let desktop_rows = ms.ok(&["read", &b]).lines().count();
    assert!(desktop_rows > 27);

    // A phone sizes the selected terminal, then broadcasts its selection.
    // Even a frontmost desktop may be sitting idle on a different machine.
    for (id, rows) in [(&a, "27"), (&b, "19")] {
        ms.ok(&["resize", id, "45", rows]);
        ms.ok(&["focus", id]);
        desktop.describe_until(|d| d.find("pane", id).is_some());
        desktop.ask("mouse move 0 650 300");
        desktop.settles();
        assert_eq!(
            ms.ok(&["read", id]).lines().count(),
            rows.parse::<usize>().unwrap(),
            "following a selection must not take over the phone's grid"
        );
        desktop.ask("click 650 300");
        ms.wait_for_screen(id, |screen| screen.len() == desktop_rows);
        desktop.ask("focus in");
    }
}

#[test]
fn passive_pointer_motion_does_not_take_the_terminal_from_another_window() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    let rows = || ms.ok(&["read", &id]).lines().count();
    let mut large = AppWindow::open_app(&ms);
    large.describe_until(|d| d.find("pane", &id).is_some());
    large.ask("resize 1150 825");
    large.ask("focus out");
    large.settles();
    let tall = rows();
    let mut small = AppWindow::open_app(&ms);
    small.describe_until(|d| d.find("pane", &id).is_some());
    small.ask("resize 775 450");
    small.ask("focus in");
    small.settles();
    let short = rows();
    assert!(short < tall);

    // A tracking area may report the same pointer again after a redraw.
    // Crossing the Sidebar or the grid must also leave the active view alone.
    for _ in 0..4 {
        large.ask("mouse move 0 45 100");
    }
    large.ask("mouse move 0 600 300");
    large.settles();
    assert_eq!(
        rows(),
        short,
        "an idle viewer must keep the other viewer's size"
    );
    large.ask("click 600 300");
    ms.wait_for_screen(&id, |screen| screen.len() == tall);
    small.ask("mouse move 0 600 300");
    small.settles();
    assert_eq!(
        rows(),
        tall,
        "hover in a focused window is not input either"
    );
    small.ask("click 600 300");
    ms.wait_for_screen(&id, |screen| screen.len() == short);
    drop(small);
    // No click, focus change or mouse movement on the remaining computer.
    ms.wait_for_screen(&id, |screen| screen.len() == tall);
    assert!(ms.ok(&["read", &id]).trim().is_empty());
}

#[test]
fn a_window_resized_and_back_before_the_core_answers_leaves_its_terminal_its_size() {
    let ms = Moonship::new();
    // Images the Core takes a moment to send anew, as it does at a resize.
    let images = ms.dir.join("images");
    std::fs::write(&images, [images_of(4, 0), b"\x1b[30;1Hdone".to_vec()].concat()).unwrap();
    let id = ms.open(&["sh", "-c", r#"read go; cat "$1"; read wait"#, "sh", images.to_str().unwrap()]);
    ms.ok(&["resize", &id, "120", "40"]);
    ms.ok(&["write", &id, "\r"]);
    wait_for_line(&ms, &id, "done");
    let (cw, ch) = Picture::render(&ms, &id, 120, 40).cell;
    let mut app = AppWindow::open(&ms, &id);
    app.frame_until(&ms, |pixels| pixels.len() == 120 * cw * 40 * ch * 4);
    app.settles();
    // Taller, then as tall again, before the Core has answered.
    assert_eq!(app.ask(&format!("resize {} {}", 120 * cw / 2, 44 * ch / 2)), "ok");
    assert_eq!(app.ask(&format!("resize {} {}", 120 * cw / 2, 40 * ch / 2)), "ok");
    app.settles();
    // The Terminal ends at the window's size. A busy Core still answers
    // while the window has nothing to draw.
    ms.wait_for_screen(&id, |screen| screen.len() == 40);
}

#[test]
fn a_window_draws_each_image_as_it_was_sent_after_the_core_crashes() {
    let ms = Moonship::new();
    // Image 1, blue, put; then, a checkpoint taken, put again, and images
    // 2, red, and 3, green, sent and put. A Core rebuilt from the
    // checkpoint has lost image 1, and putting it again counts nothing:
    // it numbers images 2 and 3 one less than the Core before it did.
    let put = |keys: &str, at: &str, rgb: &[u8]| [format!("\x1b[{at}H").as_bytes(), &kitty(keys, rgb)].concat();
    // It is larger than all the images a checkpoint keeps.
    let blue = [0, 0, 255].repeat(600 * 600);
    let mut large = b"\x1b[?25l\x1b[1;1H".to_vec();
    let pieces: Vec<&[u8]> = blue.chunks(3072).collect();
    for (n, piece) in pieces.iter().enumerate() {
        let keys = if n == 0 { "a=T,i=1,f=24,s=600,v=600,c=2,r=1,C=1,q=2," } else { "" };
        large.extend(kitty(&format!("{keys}m={}", i32::from(n + 1 < pieces.len())), piece));
    }
    let first = [large, b"\x1b[5;1Hone".to_vec()].concat();
    let second = [
        put("a=p,i=1,c=2,r=1,C=1,q=2", "2;1", &[]),
        kitty("a=t,i=2,f=24,s=1,v=1,q=2", &[255, 0, 0]),
        kitty("a=t,i=3,f=24,s=1,v=1,q=2", &[0, 255, 0]),
        put("a=p,i=2,c=2,r=1,C=1,q=2", "3;1", &[]),
        put("a=p,i=3,c=2,r=1,C=1,q=2", "3;5", &[]),
        b"\x1b[5;1Htwo".to_vec(),
    ]
    .concat();
    let (one, two) = (ms.dir.join("one"), ms.dir.join("two"));
    std::fs::write(&one, first).unwrap();
    std::fs::write(&two, second).unwrap();
    let script = r#"read go; cat "$1"; read again; cat "$2"; read wait"#;
    let id = ms.open(&["sh", "-c", script, "sh", one.to_str().unwrap(), two.to_str().unwrap()]);
    // An even number of rows: a window is a whole number of points tall.
    ms.ok(&["resize", &id, "20", "6"]);
    ms.ok(&["write", &id, "\r"]);
    wait_for_line(&ms, &id, "one");
    let (cw, ch) = Picture::render(&ms, &id, 20, 6).cell;
    let mut app = AppWindow::open(&ms, &id);
    let width = 24 * cw;
    let at = |pixels: &[u8], col: usize, row: usize| <[u8; 4]>::try_from(&pixels[((row * ch + ch / 2) * width + col * cw + cw / 2) * 4..][..4]).unwrap();
    // A window a little wider: the Core takes a checkpoint as it resizes.
    assert_eq!(app.ask(&format!("resize {} {}", 24 * cw / 2, 6 * ch / 2)), "ok");
    app.frame_until(&ms, |pixels| pixels.len() == width * 6 * ch * 4 && at(pixels, 0, 0) == [0, 0, 255, 255]);
    app.settles();
    ms.ok(&["write", &id, "\r"]);
    wait_for_line(&ms, &id, "two");
    app.frame_until(&ms, |pixels| at(pixels, 0, 2) == [255, 0, 0, 255] && at(pixels, 4, 2) == [0, 255, 0, 255]);
    // The App can reconnect to the listening socket before a replacement
    // Core has sent its screen. Draw the old images again in that gap.
    let keeper = std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap();
    let signal = |name: &str, pid: &str| assert!(Command::new("kill").args([name, pid.trim()]).status().unwrap().success());
    let (resume, wait) = std::sync::mpsc::channel();
    signal("-STOP", &keeper);
    let restart = std::thread::spawn(move || {
        // Also release the Keeper if drawing fails or blocks.
        let _ = wait.recv_timeout(PATIENCE);
        signal("-CONT", &keeper);
    });
    signal("-9", &ms.core_pid());
    app.settles();
    let (_, _, previous) = app.frame(&ms);
    resume.send(()).expect("the App could not redraw while waiting for the Core");
    restart.join().unwrap();
    assert_eq!(at(&previous, 4, 2), [0, 255, 0, 255], "the previous image stays visible");
    // The window, which outlived the crash, draws image 3 green still.
    let (_, _, pixels) = app.frame_until(&ms, |pixels| at(pixels, 0, 2) == [255, 0, 0, 255] && at(pixels, 0, 1) != [0, 0, 255, 255]);
    assert_eq!(at(&pixels, 4, 2), [0, 255, 0, 255], "image 3 is drawn as it was sent");
}

#[test]
fn a_window_scrolled_back_shows_the_images_in_the_history_with_their_rows() {
    let ms = Moonship::new();
    // A red image beside "here", then lines enough to scroll its row three
    // rows into the history.
    let output = [&b"here\x1b[1;5H"[..], &kitty("a=T,f=24,s=1,v=1,c=2,r=1,C=1,q=2", &[255, 0, 0]), b"\r\n1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7"].concat();
    let id = showing(&ms, &output, 20, 6);
    let (cw, ch) = Picture::render(&ms, &id, 20, 6).cell;
    let at = |pixels: &[u8], col: usize, row: usize| <[u8; 4]>::try_from(&pixels[((row * ch + ch / 2) * 20 * cw + col * cw + cw / 2) * 4..][..4]).unwrap();
    let mut app = AppWindow::open(&ms, &id);
    app.frame_until(&ms, |pixels| pixels.len() >= 20 * cw * 6 * ch * 4);
    // Scrolled back three rows: "here" on the top row, its image beside it.
    assert_eq!(app.ask("wheel 10 10 3"), "ok");
    let (_, _, pixels) = app.frame_until(&ms, |pixels| at(pixels, 4, 0) == [255, 0, 0, 255]);
    assert_eq!(at(&pixels, 5, 0), [255, 0, 0, 255]);
    assert_ne!(at(&pixels, 4, 1), [255, 0, 0, 255], "the image stays on its row");
    // Back on the screen, it is above it.
    assert_eq!(app.ask("wheel 10 10 -3"), "ok");
    app.frame_until(&ms, |pixels| (0..6).all(|row| at(pixels, 4, row) != [255, 0, 0, 255]));
}

#[test]
fn the_app_shows_a_png_once_it_has_read_it_aside() {
    let ms = Moonship::new();
    // A grey pixel as a PNG, over four columns and two rows.
    let output = kitty("a=T,f=100,c=4,r=2,C=1,q=2", &png(1, 1, 8, 0, &[&[77]], None));
    let id = showing(&ms, &output, 20, 4);
    let (cw, ch) = Picture::render(&ms, &id, 20, 4).cell;
    let mut app = AppWindow::open(&ms, &id);
    let middle = |pixels: &[u8]| <[u8; 4]>::try_from(&pixels[(ch * 20 * cw + 2 * cw) * 4..][..4]).unwrap();
    let (_, _, pixels) = app.frame_until(&ms, |pixels| middle(pixels)[0].abs_diff(77) <= 4);
    assert!(middle(&pixels)[..3].iter().all(|c| c.abs_diff(77) <= 4), "{:?}", middle(&pixels));
}

/// A client's stream, run in a Terminal of 40 by 10 its window shows, so
/// that the size of cells is known: an `X` printed where it leaves the
/// cursor, then `done` below. The screen's text once the window draws as
/// `drawn` wants, `drawn` given the pixels, the window's width and a cell's
/// size.
fn as_a_client_sends(ms: &Moonship, stream: &[u8], drawn: impl Fn(&[u8], usize, (usize, usize)) -> bool) -> String {
    let file = ms.dir.join("stream");
    std::fs::write(&file, [&b"\x1b[?25l\x1b[2J\x1b[H"[..], stream, b"X\x1b[10;1Hdone"].concat()).unwrap();
    let id = ms.open(&["sh", "-c", r#"read go; cat "$1"; read wait"#, "sh", file.to_str().unwrap()]);
    ms.ok(&["resize", &id, "40", "10"]);
    let (cw, ch) = Picture::render(ms, &id, 40, 10).cell;
    let mut app = AppWindow::open(ms, &id);
    app.frame_until(ms, |pixels| pixels.len() >= 40 * cw * 10 * ch * 4);
    app.settles();
    ms.ok(&["write", &id, "\r"]);
    wait_for_line(ms, &id, "done");
    app.frame_until(ms, |pixels| drawn(pixels, 40 * cw, (cw, ch)));
    ms.ok(&["read", &id])
}

/// The pixel at `(x, y)` of a frame `width` pixels wide.
fn pixel_at(pixels: &[u8], width: usize, (x, y): (usize, usize)) -> [u8; 4] {
    <[u8; 4]>::try_from(&pixels[(y * width + x) * 4..][..4]).unwrap()
}

#[test]
fn an_image_icat_sends_is_drawn_at_its_own_size_and_answers_nothing() {
    let ms = Moonship::new();
    // As icat sends a PNG: a=T, quiet, its size, three pixels into its
    // cell to center it, no id; natural size, so the cells it covers come
    // from the size of cells.
    let row = [255u8, 0, 0].repeat(6);
    let image = png(6, 6, 8, 2, &[&row[..]; 6], None);
    let stream = kitty("a=T,f=100,q=2,s=6,v=6,X=3", &image);
    let screen = as_a_client_sends(&ms, &stream, |pixels, width, (cw, _)| pixel_at(pixels, width, (cw.min(3 + 3), 3)) == [255, 0, 0, 255]);
    assert!(!screen.contains("_G"), "an answer was typed: {screen}");
    // Six pixels three into the first cell: one cell, the cursor after it.
    assert_eq!(screen.lines().next(), Some(" X"), "{screen}");
}

#[test]
fn an_image_yazi_sends_is_drawn_cell_by_cell_and_answers_nothing() {
    let ms = Moonship::new();
    // As yazi sends one, once its query is answered (as a program asking
    // whether it may send images hears): the image in chunks of 4096 bytes
    // of base64, quiet on the first; then each cell put by itself, its part
    // of the image, the cursor staying.
    // Large enough for two chunks: the second without q, as yazi sends it.
    let pixels: Vec<u8> = [0u8, 0, 255].repeat(40 * 40);
    let mut stream = Vec::new();
    let text = base64(&pixels);
    let chunks: Vec<&[u8]> = text.as_bytes().chunks(4096).collect();
    for (n, chunk) in chunks.iter().enumerate() {
        let keys = if n == 0 { format!("a=t,i=7,f=24,s=40,v=40,q=2,m={}", u8::from(chunks.len() > 1)) } else { format!("m={}", u8::from(n + 1 < chunks.len())) };
        stream.extend_from_slice(format!("\x1b_G{keys};").as_bytes());
        stream.extend_from_slice(chunk);
        stream.extend_from_slice(b"\x1b\\");
    }
    for (row, col) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
        stream.extend_from_slice(format!("\x1b[{};{}H", row + 1, col + 1).as_bytes());
        stream.extend_from_slice(&kitty(&format!("a=p,i=7,p={},x={},y={},w=20,h=20,c=1,r=1,C=1,q=2", row * 2 + col + 1, col * 20, row * 20), &[]));
    }
    stream.extend_from_slice(b"\x1b[3;1H");
    let screen = as_a_client_sends(&ms, &stream, |pixels, width, (cw, ch)| {
        [(0, 0), (1, 0), (0, 1), (1, 1)].iter().all(|&(col, row)| pixel_at(pixels, width, (col * cw + cw / 2, row * ch + ch / 2)) == [0, 0, 255, 255])
    });
    assert!(!screen.contains("_G"), "an answer was typed: {screen}");
}

#[test]
fn an_image_chafa_sends_is_drawn_stretched_and_answers_nothing() {
    let ms = Moonship::new();
    // As chafa sends one: a=T with no payload, quiet, cells given; chunks of
    // 680 bytes of base64; then an empty last chunk.
    let pixels: Vec<u8> = [0u8, 255, 0, 255].repeat(8 * 8);
    let mut stream = kitty("a=T,f=32,s=8,v=8,c=3,r=2,m=1,q=2", &[]);
    for chunk in base64(&pixels).as_bytes().chunks(680) {
        stream.extend_from_slice(b"\x1b_Gm=1;");
        stream.extend_from_slice(chunk);
        stream.extend_from_slice(b"\x1b\\");
    }
    stream.extend_from_slice(b"\x1b_Gm=0;\x1b\\");
    let screen = as_a_client_sends(&ms, &stream, |pixels, width, (cw, ch)| pixel_at(pixels, width, (2 * cw + cw / 2, ch + ch / 2)) == [0, 255, 0, 255]);
    assert!(!screen.contains("_G"), "an answer was typed: {screen}");
    // Three columns and two rows: the cursor on its last row, past it.
    assert_eq!(screen.lines().nth(1), Some("   X"), "{screen}");
}

#[test]
fn an_image_timg_sends_is_drawn_and_answers_nothing() {
    let ms = Moonship::new();
    // As timg sends a PNG: a=T with an id, quiet, in chunks of 4096 bytes of
    // base64, the later ones quiet too.
    let row = [255u8, 255, 0].repeat(4);
    let image = png(4, 4, 8, 2, &[&row[..]; 4], None);
    let text = base64(&image);
    let chunks: Vec<&[u8]> = text.as_bytes().chunks(4096).collect();
    let mut stream = Vec::new();
    for (n, chunk) in chunks.iter().enumerate() {
        let more = u8::from(n + 1 < chunks.len());
        let keys = if n == 0 { format!("a=T,i=12,q=2,f=100,m={more}") } else { format!("q=2,m={more}") };
        stream.extend_from_slice(format!("\x1b_G{keys};").as_bytes());
        stream.extend_from_slice(chunk);
        stream.extend_from_slice(b"\x1b\\");
    }
    let screen = as_a_client_sends(&ms, &stream, |pixels, width, _| pixel_at(pixels, width, (2, 2)) == [255, 255, 0, 255]);
    assert!(!screen.contains("_G"), "an answer was typed: {screen}");
}

#[test]
fn the_app_fits_its_terminal_to_its_window() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", PRINTS_SIZE]);
    ms.ok(&["resize", &id, "20", "3"]);
    let (cw, ch) = Picture::render(&ms, &id, 20, 3).cell;
    let mut app = AppWindow::open(&ms, &id);
    // Thirty cells across and four down, at two pixels to a point.
    assert_eq!(app.ask(&format!("resize {} {}", 30 * cw / 2, 4 * ch / 2)), "ok");
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.trim() == "4 30"));
    let (width, height, _) = app.frame(&ms);
    assert_eq!((width, height), (30 * cw, 4 * ch), "and draws the window whole");
}

#[test]
fn the_app_shows_text_being_composed_at_the_cursor_and_sends_what_is_committed() {
    let ms = Moonship::new();
    // A program that has printed a row, its cursor back at the row's start.
    let id = ms.open(&["sh", "-c", "printf 'abcdefgh\\r'; exec cat"]);
    ms.ok(&["resize", &id, "20", "3"]);
    ms.wait_for_screen(&id, |rows| rows[0] == "abcdefgh");
    // What the composed text must look like: underlined, an input method's
    // cursor as a bar after its first character.
    let reference = ms.open(&["sh", "-c", "read x; printf '\\033[H\\033[6 q\\033[4m\\343\\201\\253\\343\\201\\273\\033[24m\\033[1;3H'; read y"]);
    ms.ok(&["resize", &reference, "20", "3"]);
    ms.ok(&["write", &reference, "\r"]);
    ms.wait_for_screen(&reference, |rows| rows[0].starts_with('\u{306b}'));
    let expected = Picture::render(&ms, &reference, 20, 3);
    let (cw, ch) = expected.cell;
    let mut app = AppWindow::open(&ms, &id);
    let (width, _, before) = app.frame(&ms);
    // The pixels of a run of the first row's cells.
    let cells = |pixels: &[u8], cols: std::ops::Range<usize>| -> Vec<u8> {
        (0..ch).flat_map(|y| pixels[(y * width + cols.start * cw) * 4..(y * width + cols.end * cw) * 4].to_vec()).collect()
    };
    assert_eq!(app.ask("mark 1 \u{306b}\u{307b}"), "ok");
    let (_, _, composing) = app.frame(&ms);
    assert!(cells(&composing, 0..4) == cells(&expected.rgba, 0..4), "composed text covers the cells from the cursor on");
    assert!(cells(&composing, 4..20) == cells(&before, 4..20), "and leaves the rest of the row");
    assert_eq!(ms.ok(&["read", &id]).lines().next(), Some("abcdefgh"), "and is not sent");
    // Cancelled, it is gone.
    assert_eq!(app.ask("mark 0 "), "ok");
    let (_, _, cancelled) = app.frame(&ms);
    assert!(cancelled == before, "cancelled, the screen is as it was");
    // Committed, it goes to the program, which echoes it.
    assert_eq!(app.ask("commit \u{65e5}\u{672c}"), "ok");
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains("\u{65e5}\u{672c}")));
}

#[test]
fn the_app_draws_what_an_earlier_frame_had_no_room_for() {
    let ms = Moonship::new();
    // Six thousand different clusters, each an emoji and a combining mark:
    // more color glyphs than their atlas holds, so a frame showing them all
    // has no room for some.
    let clusters: Vec<String> = (0x1f600..0x1f650u32)
        .flat_map(|base| (0x300..0x370u32).map(move |mark| [char::from_u32(base).unwrap(), char::from_u32(mark).unwrap()].iter().collect()))
        .take(6000)
        .collect();
    let flood = ms.dir.join("flood.txt");
    std::fs::write(&flood, format!("\x1b[?25l\x1b[H{}", clusters.concat())).unwrap();
    // Then one in a hundred of them, alone on the screen.
    let sample = ms.dir.join("sample.txt");
    std::fs::write(&sample, format!("\x1b[2J\x1b[H{}", clusters.iter().step_by(100).cloned().collect::<String>())).unwrap();
    let id = ms.open(&["sh", "-c", &format!("read x; cat '{}'; read y; cat '{}'; read z", flood.display(), sample.display())]);
    ms.ok(&["resize", &id, "200", "60"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows.len() == 60 && rows[59].chars().count() >= 200);
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[0].chars().count() == 120 && rows.iter().skip(1).all(|row| row.is_empty()));
    let rendered = Picture::render(&ms, &id, 200, 60);
    let (_, _, pixels) = app.frame(&ms);
    let cells = rendered.rgba.len();
    assert!(pixels[..cells] == rendered.rgba[..], "the next frame shows every cluster, as render draws them");
}

/// What a program in raw mode running `cat -v` has been sent since it
/// printed "ready": its rows after that one, joined.
fn sent(ms: &Moonship, id: &str) -> String {
    let screen = ms.ok(&["read", id]);
    screen.lines().skip_while(|row| *row != "ready").skip(1).collect()
}

/// Waits until a raw `cat -v` has been sent `wanted`.
fn wait_until_sent(ms: &Moonship, id: &str, wanted: &str) {
    let deadline = patience();
    while sent(ms, id) != wanted {
        assert!(Instant::now() < deadline, "sent {:?}, not {wanted:?}", sent(ms, id));
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn pixel_mouse_reports_stay_inside_the_fitted_screen() {
    let ms = Moonship::new();
    let id = ms.open(&[
        "sh",
        "-c",
        r"stty raw -echo; printf '\033[?1003h\033[?1016hready\r\n'; exec cat -v",
    ]);
    ms.wait_for_screen(&id, |rows| rows[0] == "ready");
    let (cw, ch) = Picture::render(&ms, &id, 80, 24).cell;
    let mut small = AppWindow::open(&ms, &id);
    small.ask(&format!("resize {} {}", 80 * cw / 2, 30 * ch / 2));
    small.settles();
    let mut large = AppWindow::open(&ms, &id);
    large.ask(&format!("resize {} {}", 160 * cw / 2, 32 * ch / 2));
    ms.wait_for_screen(&id, |rows| rows.len() == 32);
    small.settles();
    // Half size, with room left above and below the screen. Moving
    // below it must never give the program a pixel past its last row.
    small.ask(&format!("mouse move 0 63 {}", 28 * ch));
    wait_until_sent(&ms, &id, &format!("^[[<35;127;{}M", 32 * ch));
    assert_eq!(ms.ok(&["read", &id]).lines().count(), 32);
    small.ask("click 63 98");
    ms.wait_for_screen(&id, |rows| rows.len() == 30);
}

#[test]
fn the_app_gives_the_mouse_to_a_program_that_tracks_it() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "printf '\\033[?1002h\\033[?1006h'; stty raw -echo; printf 'ready\\r\\n'; exec cat -v"]);
    ms.ok(&["resize", &id, "60", "6"]);
    ms.wait_for_screen(&id, |rows| rows[0] == "ready");
    let (cw, ch) = Picture::render(&ms, &id, 60, 6).cell;
    // The middle of a cell, in pixels.
    let at = |col: usize, row: usize| format!("{} {}", col * cw + cw / 2, row * ch + ch / 2);
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    // A click on the cell at column 2 of row 1, positions counted from 1.
    assert_eq!(app.ask(&format!("click {}", at(2, 1))), "ok");
    wait_until_sent(&ms, &id, "^[[<0;3;2M^[[<0;3;2m");
    // A drag, reported once a cell.
    for line in [format!("mouse down 0 {}", at(2, 1)), format!("mouse drag 0 {}", at(5, 1)), format!("mouse drag 0 {} ", at(5, 1)).trim_end().to_owned(), format!("mouse up 0 {}", at(5, 1))] {
        assert_eq!(app.ask(&line), "ok");
    }
    wait_until_sent(&ms, &id, "^[[<0;3;2M^[[<0;3;2m^[[<0;3;2M^[[<32;6;2M^[[<0;6;2m");
    // With Shift held the mouse is not the program's: it selects.
    assert_eq!(app.ask(&format!("click {} 0 shift", at(4, 2))), "ok");
    // The right button; then two steps of the wheel up and one down.
    assert_eq!(app.ask(&format!("click {} 1", at(0, 0))), "ok");
    assert_eq!(app.ask(&format!("wheel {} 2", at(1, 0))), "ok");
    assert_eq!(app.ask(&format!("wheel {} -1", at(1, 0))), "ok");
    wait_until_sent(&ms, &id, "^[[<0;3;2M^[[<0;3;2m^[[<0;3;2M^[[<32;6;2M^[[<0;6;2m^[[<2;1;1M^[[<2;1;1m^[[<64;2;1M^[[<64;2;1M^[[<65;2;1M");
}

/// A phone far away can turn the wheel for a program that has ended by then.
#[test]
fn a_program_that_takes_no_mouse_is_told_nothing_of_it() {
    let ms = Moonship::new();
    let takes = r"printf '\033[?1002h\033[?1006h\033[?1004h'; stty raw -echo; printf 'ready\r\n'; head -c 13 | cat -v";
    let ends = r"printf '\033[?1002l\033[?1006l\033[?1004l\r\nended\r\n'; exec cat -v";
    let id = ms.open(&["sh", "-c", &format!("{takes}; {ends}")]);
    ms.wait_for_screen(&id, |rows| rows[0] == "ready");
    ms.ok(&["write", &id, "\x1b[<65;3;2M"]);
    ms.ok(&["write", &id, "\x1b[I"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"^[[<65;3;2M^[[I") && rows.contains(&"ended"));
    for told in ["\x1b[<65;3;2M", "\x1b[<65;3;2M\x1b[<65;3;2M", "\x1b[I", "\x1b[O", "\x1b[M !!"] {
        ms.ok(&["write", &id, told]);
    }
    ms.ok(&["write", &id, "keys\x1b[A"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"keys^[[A"));
}

#[test]
fn the_app_pastes_and_reports_focus_as_the_program_asked() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "printf '\\033[?2004h\\033[?1004h'; stty raw -echo; printf 'ready\\r\\n'; exec cat -v"]);
    ms.ok(&["resize", &id, "60", "4"]);
    ms.wait_for_screen(&id, |rows| rows[0] == "ready");
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    assert_eq!(app.ask("paste hi there"), "ok");
    // The window comes to the front, and goes to the back.
    assert_eq!(app.ask("focus in"), "ok");
    assert_eq!(app.ask("focus out"), "ok");
    wait_until_sent(&ms, &id, "^[[200~hi there^[[201~^[[I^[[O");
}

#[test]
fn the_app_selects_text_with_the_mouse_and_copies_it() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "printf '\\033[?25lhello world foo\\r\\nsecond line'; read x"]);
    ms.ok(&["resize", &id, "30", "3"]);
    ms.wait_for_screen(&id, |rows| rows[1] == "second line");
    let (cw, ch) = Picture::render(&ms, &id, 30, 3).cell;
    let at = |col: usize, row: usize| format!("{} {}", col * cw + cw / 2, row * ch + ch / 2);
    let mut app = AppWindow::open(&ms, &id);
    let (width, _, before) = app.frame(&ms);
    let drag = |app: &mut AppWindow, from: (usize, usize), to: (usize, usize)| {
        for line in [format!("mouse down 0 {}", at(from.0, from.1)), format!("mouse drag 0 {}", at(to.0, to.1)), format!("mouse up 0 {}", at(to.0, to.1))] {
            assert_eq!(app.ask(&line), "ok");
        }
    };
    // From the w of "world" to the first o of "foo", both included.
    drag(&mut app, (6, 0), (13, 0));
    assert_eq!(app.ask("copy"), "ok world fo");
    // The selected cells are drawn on the selection's background, the
    // others as they were: a cell's top left pixel holds no ink.
    let (_, _, selected) = app.frame(&ms);
    let corner = |pixels: &[u8], col: usize| pixels[col * cw * 4..][..4].to_vec();
    let background = corner(&before, 0);
    let highlight = corner(&selected, 6);
    assert_ne!(highlight, background);
    for col in 0..30 {
        let expected = if (6..=13).contains(&col) { &highlight } else { &background };
        assert_eq!(&corner(&selected, col), expected, "cell {col}");
    }
    assert!(selected[ch * width * 4..] == before[ch * width * 4..], "the other rows are as they were");
    // A double click selects a word, a triple click a line.
    assert_eq!(app.ask(&format!("mouse down 0 {} 2", at(8, 0))), "ok");
    assert_eq!(app.ask("copy"), "ok world");
    assert_eq!(app.ask(&format!("mouse down 0 {} 3", at(2, 1))), "ok");
    assert_eq!(app.ask("copy"), "ok second line");
    // Across rows, each without its trailing blanks.
    drag(&mut app, (12, 0), (5, 1));
    assert_eq!(app.ask("copy"), "ok foo\\nsecond");
    // A click alone selects nothing, and Copy leaves the pasteboard be.
    assert_eq!(app.ask(&format!("click {}", at(1, 1))), "ok");
    assert_eq!(app.ask("copy"), "ok foo\\nsecond");
    let (_, _, clicked) = app.frame(&ms);
    assert!(clicked == before, "and nothing is drawn selected");
}

#[test]
fn a_click_with_shift_moves_the_end_of_the_selection_there() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "printf '\\033[?25lhello world foo\\r\\nsecond line'; read x"]);
    ms.ok(&["resize", &id, "30", "3"]);
    ms.wait_for_screen(&id, |rows| rows[1] == "second line");
    let (cw, ch) = Picture::render(&ms, &id, 30, 3).cell;
    let at = |col: usize, row: usize| format!("{} {}", col * cw + cw / 2, row * ch + ch / 2);
    let mut app = AppWindow::open(&ms, &id);
    // A real drag begins on the rendered text. Wait for this viewer's
    // first frame as well as the rows that the Core has received.
    app.frame(&ms);
    let shift_click = |app: &mut AppWindow, (col, row): (usize, usize)| {
        for kind in ["down", "up"] {
            assert_eq!(app.ask(&format!("mouse {kind} 0 {} 1 shift", at(col, row))), "ok");
        }
    };
    for line in [format!("mouse down 0 {}", at(6, 0)), format!("mouse drag 0 {}", at(10, 0)), format!("mouse up 0 {}", at(10, 0))] {
        assert_eq!(app.ask(&line), "ok");
    }
    assert_eq!(app.ask("copy"), "ok world");
    // As in Terminal.app, iTerm2 and Ghostty: the selection keeps where it
    // began, and ends where Shift was held and clicked, after it or before.
    shift_click(&mut app, (13, 0));
    assert_eq!(app.ask("copy"), "ok world fo");
    shift_click(&mut app, (2, 0));
    assert_eq!(app.ask("copy"), "ok llo w");
    shift_click(&mut app, (5, 1));
    assert_eq!(app.ask("copy"), "ok world foo\\nsecond");
    // A selection of words grows by words, of lines by lines.
    assert_eq!(app.ask(&format!("mouse down 0 {} 2", at(8, 0))), "ok");
    assert_eq!(app.ask(&format!("mouse up 0 {} 2", at(8, 0))), "ok");
    shift_click(&mut app, (13, 0));
    assert_eq!(app.ask("copy"), "ok world foo");
    // From where a click alone put nothing selected, it selects from there.
    assert_eq!(app.ask(&format!("click {}", at(1, 1))), "ok");
    shift_click(&mut app, (5, 1));
    assert_eq!(app.ask("copy"), "ok econd");
    // A double click with Shift still selects a word.
    assert_eq!(app.ask(&format!("mouse down 0 {} 2 shift", at(8, 0))), "ok");
    assert_eq!(app.ask("copy"), "ok world");
    // The whole Terminal selected has no end to move: a click with Shift
    // starts anew, and selects nothing alone.
    assert_eq!(app.ask("select-all"), "ok");
    shift_click(&mut app, (5, 1));
    assert_eq!(app.ask("copy"), "ok world");
}

#[test]
fn a_selection_moves_up_with_its_text_as_the_screen_scrolls() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "printf '\\033[?25lhello world\\r\\nsecond line'; read x; printf '\\r\\nthird'; read y"]);
    ms.ok(&["resize", &id, "30", "3"]);
    ms.wait_for_screen(&id, |rows| rows[1] == "second line");
    let (cw, ch) = Picture::render(&ms, &id, 30, 3).cell;
    let mut app = AppWindow::open(&ms, &id);
    let (width, _, before) = app.frame(&ms);
    let corner = |pixels: &[u8], col: usize, row: usize| pixels[(row * ch * width + col * cw) * 4..][..4].to_vec();
    let background = corner(&before, 0, 0);
    // "line", on the second row.
    assert_eq!(app.ask(&format!("mouse down 0 {} {} 2", 8 * cw + cw / 2, ch + ch / 2)), "ok");
    assert_eq!(app.ask("copy"), "ok line");
    // The screen scrolls a row: "third" comes in at the bottom.
    ms.ok(&["write", &id, "\r"]);
    let (_, _, scrolled) = app.frame_until(&ms, |pixels| (0..ch).any(|y| (0..cw).any(|x| pixels[((2 * ch + y) * width + x) * 4..][..4] != background[..])));
    assert_ne!(corner(&scrolled, 8, 0), background, "the selection is drawn where its text went");
    assert_eq!(corner(&scrolled, 8, 1), background, "and no longer where it was");
    assert_eq!(app.ask("copy"), "ok line");
}

/// Copies what is selected until the pasteboard has what it should: what is
/// out of sight comes from the Core, and what the program wrote last may not
/// have come yet.
fn copies(app: &mut AppWindow, want: &str) {
    let deadline = patience();
    loop {
        app.ask("copy");
        std::thread::sleep(Duration::from_millis(20));
        let held = app.ask("pasteboard");
        if held == format!("ok {want}") {
            return;
        }
        assert!(Instant::now() < deadline, "the pasteboard holds {held:?}, not {want:?}");
    }
}

#[test]
fn what_is_selected_is_copied_whole_though_its_rows_have_left_the_screen() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "stty -echo; printf '\\033[?25lone\\r\\ntwo\\r\\nthree\\r\\nfour'; read x; printf '\\r\\nfive\\r\\nsix'; read y; for n in 7 8 9 10 11 12 13 14; do printf \"\\r\\nline $n\"; done; read z; printf '\\033[3J'; read z; printf '\\r\\nlast\\033[3J.'; read z"]);
    ms.ok(&["resize", &id, "30", "4"]);
    ms.wait_for_screen(&id, |rows| rows[3] == "four");
    let (cw, ch) = Picture::render(&ms, &id, 30, 4).cell;
    let at = |col: usize, row: usize| format!("{} {}", col * cw + cw / 2, row * ch + ch / 2);
    let mut app = AppWindow::open(&ms, &id);
    let (width, _, before) = app.frame(&ms);
    let corner = |pixels: &[u8], col: usize, row: usize| pixels[(row * ch * width + col * cw) * 4..][..4].to_vec();
    let ground = corner(&before, 0, 0);
    // Which of the four rows the selection is drawn over, at their second
    // letter.
    let lit = |pixels: &[u8]| [0, 1, 2, 3].map(|row| corner(pixels, 1, row) != ground);
    assert_eq!(app.ask(&format!("mouse down 0 {} 2", at(1, 0))), "ok");
    copies(&mut app, "one");
    for line in [format!("mouse down 0 {}", at(1, 1)), format!("mouse drag 0 {}", at(2, 3)), format!("mouse up 0 {}", at(2, 3))] {
        assert_eq!(app.ask(&line), "ok");
    }
    app.frame_until(&ms, |pixels| lit(pixels) == [false, true, true, true]);
    // Its first row goes into the history.
    ms.ok(&["write", &id, "\r"]);
    app.frame_until(&ms, |pixels| lit(pixels) == [true, true, false, false]);
    copies(&mut app, "wo\\nthree\\nfou");
    // All of it does. It is on its text wherever the history is scrolled
    // to, and a click with Shift takes its end along, further than a
    // screen.
    ms.ok(&["write", &id, "\r"]);
    app.frame_until(&ms, |pixels| lit(pixels) == [false; 4]);
    ms.wait_for_screen(&id, |rows| rows[3] == "line 14");
    assert_eq!(app.ask("wheel 10 10 10"), "ok");
    app.frame_until(&ms, |pixels| lit(pixels) == [false, true, true, true]);
    assert_eq!(app.ask("wheel 10 10 -10"), "ok");
    app.frame_until(&ms, |pixels| lit(pixels) == [false; 4]);
    for kind in ["down", "up"] {
        assert_eq!(app.ask(&format!("mouse {kind} 0 {} 1 shift", at(5, 0))), "ok");
    }
    copies(&mut app, "wo\\nthree\\nfour\\nfive\\nsix\\nline 7\\nline 8\\nline 9\\nline 10\\nline 1");
    // The program clears its history: what is left of it is copied, and once
    // nothing is, the pasteboard keeps what it has.
    ms.ok(&["write", &id, "\r"]);
    copies(&mut app, "line 1");
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[3] == "last.");
    assert_eq!(app.ask("copy"), "ok line 1");
}

#[test]
fn a_selection_held_past_the_top_or_the_bottom_goes_on_in_the_history() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "read x; printf '\\033[?25l\\033[H\\033[2J'; i=1; while [ $i -le 40 ]; do echo \"line $i\"; i=$((i+1)); done; printf end; read y"]);
    ms.ok(&["resize", &id, "20", "5"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[4] == "end");
    let (cw, ch) = Picture::render(&ms, &id, 20, 5).cell;
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    // The lines from one to another, as the pasteboard tells them.
    let lines = |from: usize, to: usize| (from..=to).map(|n| format!("line {n}")).collect::<Vec<_>>().join("\\n");
    // From the end of line 39, past the top, where the pointer stays: the
    // history goes on to its first row, and the selection with it.
    let (left, right) = (cw / 2, 6 * cw + cw / 2);
    assert_eq!(app.ask(&format!("mouse down 0 {right} {}", 2 * ch + ch / 2)), "ok");
    assert_eq!(app.ask(&format!("mouse drag 0 {left} -{}", 6 * ch)), "ok");
    copies(&mut app, &lines(1, 39));
    // Back within the Terminal it stands where it is, and past the bottom it
    // goes on to the screen again.
    assert_eq!(app.ask(&format!("mouse drag 0 {right} {}", ch + ch / 2)), "ok");
    copies(&mut app, &format!("\\n{}", lines(3, 39)));
    assert_eq!(app.ask(&format!("mouse drag 0 {right} {}", 40 * ch)), "ok");
    copies(&mut app, "9\\nline 40\\nend");
    // Let go, nothing moves any more.
    assert_eq!(app.ask(&format!("mouse drag 0 {left} -{}", ch)), "ok");
    assert_eq!(app.ask(&format!("mouse up 0 {left} -{}", ch)), "ok");
    app.ask("copy");
    std::thread::sleep(Duration::from_millis(300));
    let held = app.ask("pasteboard");
    std::thread::sleep(Duration::from_millis(400));
    app.ask("copy");
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(app.ask("pasteboard"), held);
}

#[test]
fn the_app_scrolls_back_through_the_history_and_returns_to_the_screen() {
    let ms = Moonship::new();
    // Thirty numbered lines on a screen of five: lines 1 to 26 go to its
    // history.
    let id = ms.open(&["sh", "-c", "read x; printf '\\033[?25l\\033[H\\033[2J'; i=1; while [ $i -le 30 ]; do echo \"line $i\"; i=$((i+1)); done; printf end; read y; printf ' more'; read z"]);
    ms.ok(&["resize", &id, "20", "5"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[4] == "end");
    // What the window must show three rows back: lines 24 to 28.
    let reference = ms.open(&["sh", "-c", "read x; printf '\\033[?25l\\033[H\\033[2Jline 24\\r\\nline 25\\r\\nline 26\\r\\nline 27\\r\\nline 28'; read y"]);
    ms.ok(&["resize", &reference, "20", "5"]);
    ms.ok(&["write", &reference, "\r"]);
    ms.wait_for_screen(&reference, |rows| rows[4] == "line 28");
    let back = Picture::render(&ms, &reference, 20, 5);
    let screen = Picture::render(&ms, &id, 20, 5);
    let cells = screen.rgba.len();
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    let shows = |picture: &Picture| {
        let expected = picture.rgba.clone();
        move |pixels: &[u8]| pixels[..cells] == expected[..]
    };
    // Three steps of the wheel up: the history, three rows back.
    assert_eq!(app.ask("wheel 10 10 3"), "ok");
    app.frame_until(&ms, shows(&back));
    // New output leaves the history shown as it is: here the echo of the
    // return scrolls one more row into the history.
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[4].ends_with("more"));
    std::thread::sleep(Duration::from_millis(100));
    let (_, _, pixels) = app.frame(&ms);
    assert!(shows(&back)(&pixels), "the history stays where it was scrolled to");
    // Back down to the screen, as it is now: four rows down.
    let now = Picture::render(&ms, &id, 20, 5);
    assert_eq!(app.ask("wheel 10 10 -3"), "ok");
    std::thread::sleep(Duration::from_millis(100));
    let (_, _, pixels) = app.frame(&ms);
    assert!(pixels[..cells] != now.rgba[..], "three are not enough");
    assert_eq!(app.ask("wheel 10 10 -1"), "ok");
    app.frame_until(&ms, shows(&now));
    // Scrolled back again, typing shows the screen.
    assert_eq!(app.ask("wheel 10 10 2"), "ok");
    app.frame_until(&ms, |pixels| pixels[..cells] != now.rgba[..]);
    assert_eq!(app.ask("commit q"), "ok");
    ms.wait_for_screen(&id, |rows| rows[4].ends_with("moreq"));
    let typed = Picture::render(&ms, &id, 20, 5);
    app.frame_until(&ms, shows(&typed));
    // And again: Shift alone leaves the history shown, a key shows the
    // screen.
    assert_eq!(app.ask("wheel 10 10 2"), "ok");
    app.frame_until(&ms, |pixels| pixels[..cells] != typed.rgba[..]);
    key(&mut app, "flags", 0x38, SHIFT | LEFT_SHIFT, NOTHING);
    key(&mut app, "flags", 0x38, 0, NOTHING);
    std::thread::sleep(Duration::from_millis(100));
    let (_, _, pixels) = app.frame(&ms);
    assert!(pixels[..cells] != typed.rgba[..], "Shift alone shows the screen");
    key(&mut app, "down", 0x0f, 0, ["r", "r", "R"]);
    ms.wait_for_screen(&id, |rows| rows[4].ends_with("moreqr"));
    let typed = Picture::render(&ms, &id, 20, 5);
    app.frame_until(&ms, shows(&typed));
}

const SHIFT: usize = 1 << 17;
const CONTROL: usize = 1 << 18;
const OPTION: usize = 1 << 19;
const COMMAND: usize = 1 << 20;
/// The flags of the left and the right Shift keys among an event's
/// modifier flags.
const LEFT_SHIFT: usize = 0x2;
const RIGHT_SHIFT: usize = 0x4;

/// Hands the App a key as AppKit would: `down`, `repeat`, `up`, or `flags`
/// for a modifier key; its virtual key code; the modifier flags down with
/// it; what it types with them, with none, and with Shift alone.
fn key(app: &mut AppWindow, kind: &str, code: u16, flags: usize, [characters, base, shifted]: [&str; 3]) {
    let hex = |text: &str| if text.is_empty() { "-".to_string() } else { text.bytes().map(|b| format!("{b:02x}")).collect() };
    assert_eq!(app.ask(&format!("key {kind} {code:x} {flags:x} {} {} {}", hex(characters), hex(base), hex(shifted))), "ok");
}

/// What keys that type nothing type, as AppKit has it.
const UP: [&str; 3] = ["\u{f700}"; 3];
const LEFT: [&str; 3] = ["\u{f702}"; 3];
const RIGHT: [&str; 3] = ["\u{f703}"; 3];
const ESCAPE: [&str; 3] = ["\x1b"; 3];
const RETURN: [&str; 3] = ["\r"; 3];
const NOTHING: [&str; 3] = [""; 3];

#[test]
fn keys_typed_in_the_app_reach_the_program_as_xterm_sends_them() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "stty raw -echo; printf 'ready\\r\\n'; exec cat -v"]);
    ms.wait_for_screen(&id, |rows| rows[0] == "ready");
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    // A letter types itself, Control and C its control character, Up and
    // Escape what xterm sends; a release, nothing.
    key(&mut app, "down", 0x00, 0, ["a", "a", "A"]);
    key(&mut app, "up", 0x00, 0, ["a", "a", "A"]);
    key(&mut app, "down", 0x08, CONTROL, ["\x03", "c", "C"]);
    key(&mut app, "down", 0x7e, 0, UP);
    key(&mut app, "down", 0x35, 0, ESCAPE);
    // Control and С on a Russian keyboard is Control and C.
    key(&mut app, "down", 0x08, CONTROL, ["\x03", "с", "С"]);
    wait_until_sent(&ms, &id, "a^C^[[A^[^C");
    // Option is Alt on a U.S. layout, a prefix of Escape: Option and B is
    // a word back in a shell. On U.S. International, Option and the dead
    // key ' is Alt and '.
    assert_eq!(app.ask("layout com.apple.keylayout.US"), "ok");
    key(&mut app, "down", 0x0b, OPTION, ["∫", "b", "B"]);
    assert_eq!(app.ask("layout com.apple.keylayout.ABC"), "ok");
    key(&mut app, "down", 0x03, OPTION, ["ƒ", "f", "F"]);
    assert_eq!(app.ask("layout com.apple.keylayout.USInternational-PC"), "ok");
    key(&mut app, "down", 0x08, OPTION, ["ç", "c", "C"]);
    key(&mut app, "down", 0x27, OPTION, NOTHING);
    // It types on a Turkish one, where Option and Q is @; Option and Left
    // is a word back on any layout, as a Mac's own key (Escape and B).
    assert_eq!(app.ask("layout com.apple.keylayout.Turkish-QWERTY-PC"), "ok");
    key(&mut app, "down", 0x0c, OPTION, ["@", "q", "Q"]);
    key(&mut app, "down", 0x7b, OPTION, LEFT);
    // So are Option and Delete, the word behind deleted, Option and Forward
    // Delete, the word ahead, and Command and Forward Delete, the rest of
    // the line.
    key(&mut app, "down", 0x33, OPTION, ["\x7f"; 3]);
    key(&mut app, "down", 0x75, OPTION, ["\u{f728}"; 3]);
    key(&mut app, "down", 0x75, COMMAND, ["\u{f728}"; 3]);
    // Command keys are the App's.
    key(&mut app, "down", 0x0b, COMMAND, ["b", "b", "B"]);
    wait_until_sent(&ms, &id, "a^C^[[A^[^C^[b^[f^[c^['@^[b^[^?^[d^K");
    // While an input method composes, Option is its own on any layout:
    // here the layout's, which types ∫ with B. Its middle byte, 0x88, is
    // M-^H to `cat -v` in every locale.
    assert_eq!(app.ask("layout com.apple.keylayout.US"), "ok");
    assert_eq!(app.ask("mark 1 k"), "ok");
    key(&mut app, "down", 0x0b, OPTION, ["∫", "b", "B"]);
    let deadline = patience();
    while !sent(&ms, &id).ends_with("^[d^K\u{fffd}M-^H\u{fffd}") && !sent(&ms, &id).ends_with("^[d^KM-bM-^HM-+") {
        assert!(Instant::now() < deadline, "sent {:?}", sent(&ms, &id));
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn the_settings_choose_what_option_does_as_every_mac_terminal_lets_one() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "stty raw -echo; printf 'ready\\r\\n'; exec cat -v"]);
    ms.wait_for_screen(&id, |rows| rows[0] == "ready");
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    let option_until = |app: &mut AppWindow, wanted: &str| {
        let deadline = patience();
        while app.ask("option-key") != format!("ok {wanted}") {
            assert!(Instant::now() < deadline, "Option is {}, not {wanted}", app.ask("option-key"));
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    const LEFT_OPTION: usize = 0x20;
    const RIGHT_OPTION: usize = 0x40;
    // By default, Alt on a U.S. layout and typing on a Turkish one, as in
    // Ghostty.
    option_until(&mut app, "automatic");
    assert_eq!(app.ask("layout com.apple.keylayout.Turkish-QWERTY-PC"), "ok");
    key(&mut app, "down", 0x0c, OPTION | LEFT_OPTION, ["@", "q", "Q"]);
    // Alt on every layout: Option and Q is Escape and Q, on a Turkish
    // keyboard too.
    write_settings(&ms, "option = alt\n");
    option_until(&mut app, "alt");
    key(&mut app, "down", 0x0c, OPTION | LEFT_OPTION, ["@", "q", "Q"]);
    // The left one alone, the right one typing; and the other way round.
    write_settings(&ms, "option = left-alt\n");
    option_until(&mut app, "left-alt");
    key(&mut app, "down", 0x0c, OPTION | LEFT_OPTION, ["@", "q", "Q"]);
    key(&mut app, "down", 0x0c, OPTION | RIGHT_OPTION, ["@", "q", "Q"]);
    write_settings(&ms, "option = right-alt\n");
    option_until(&mut app, "right-alt");
    key(&mut app, "down", 0x0c, OPTION | LEFT_OPTION, ["@", "q", "Q"]);
    key(&mut app, "down", 0x0c, OPTION | RIGHT_OPTION, ["@", "q", "Q"]);
    // Characters on every layout: Option and B on a U.S. keyboard is ∫.
    write_settings(&ms, "option = characters\n");
    option_until(&mut app, "characters");
    assert_eq!(app.ask("layout com.apple.keylayout.US"), "ok");
    key(&mut app, "down", 0x0b, OPTION | LEFT_OPTION, ["∫", "b", "B"]);
    let deadline = patience();
    // ∫'s middle byte, 0x88, is M-^H to `cat -v` in every locale.
    let wanted = ["@^[q^[q@@^[qM-bM-^HM-+", "@^[q^[q@@^[q\u{fffd}M-^H\u{fffd}"];
    while !wanted.contains(&sent(&ms, &id).as_str()) {
        assert!(Instant::now() < deadline, "sent {:?}", sent(&ms, &id));
        std::thread::sleep(Duration::from_millis(10));
    }
    // The settings card offers the choices in words a person would use,
    // and writes the one chosen.
    assert_eq!(app.ask("resize 1280 800"), "ok");
    assert_eq!(app.ask("settings terminal"), "ok");
    let shown = app.describe_until(|d| d.find("setting", "option").is_some());
    let offered = settings_menu(&mut app, &shown, "option");
    assert_eq!(offered, ["Alt on U.S. keyboards", "Types characters", "Works as Alt", "Left is Alt, right types", "Right is Alt, left types"]);
    assert_eq!(app.ask("context-choose Works as Alt"), "ok");
    option_until(&mut app, "alt");
    let path = ms.dir.join("config").join("settings");
    assert!(std::fs::read_to_string(&path).unwrap().lines().any(|line| line == "option = alt"));
    // A choice not understood leaves Option as it is, and is said under
    // its row.
    write_settings(&ms, "option = meta\n");
    let row = if cfg!(target_os = "linux") { "alt-key" } else { "option-key" };
    settings_says_until(&mut app, row, true);
    assert_eq!(app.ask("option-key"), "ok alt");
    // The App takes the choice as it opens.
    write_settings(&ms, "option = right-alt\n");
    option_until(&mut app, "right-alt");
    drop(app);
    let mut app = AppWindow::open(&ms, &id);
    assert_eq!(app.ask("option-key"), "ok right-alt");
}

#[test]
fn keys_with_control_or_command_type_no_text() {
    let ms = Moonship::new();
    // Keys that would be ambiguous as escape codes, as kitty sends them.
    let id = ms.open(&["sh", "-c", "printf '\\033[>1u'; stty raw -echo; printf 'ready\\r\\n'; exec cat -v"]);
    ms.wait_for_screen(&id, |rows| rows[0] == "ready");
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    key(&mut app, "down", 0x12, CONTROL, ["1", "1", "!"]);
    key(&mut app, "down", 0x12, COMMAND, ["1", "1", "!"]);
    key(&mut app, "down", 0x12, 0, ["1", "1", "!"]);
    wait_until_sent(&ms, &id, "^[[49;5u^[[49;9u1");
}

/// ⇧⌘F is nobody's, as ⇧⌘Y: a program that asks for such keys has them, and
/// to one that does not they type nothing.
#[test]
fn the_letter_of_find_with_shift_is_the_programs_as_any_key_that_is_nobodys() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "printf '\\033[>1u'; stty raw -echo; printf 'ready\\r\\n'; exec cat -v"]);
    let plain = ms.open(&["sh", "-c", "stty raw -echo; printf 'ready\\r\\n'; exec cat -v"]);
    for id in [&id, &plain] {
        ms.wait_for_screen(id, |rows| rows[0] == "ready");
    }
    let press = |app: &mut AppWindow| {
        key(app, "down", 0x03, COMMAND | SHIFT, ["F", "f", "F"]);
        key(app, "down", 0x10, COMMAND | SHIFT, ["Y", "y", "Y"]);
        key(app, "down", 0x07, 0, ["x", "x", "X"]);
    };
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    press(&mut app);
    // The key a Linux menu showed for it.
    if cfg!(target_os = "linux") {
        key(&mut app, "down", 0x03, CONTROL | SHIFT | OPTION, ["\u{6}", "f", "F"]);
        wait_until_sent(&ms, &id, "^[[102;10u^[[121;10ux^[[102;8u");
    } else {
        wait_until_sent(&ms, &id, "^[[102;10u^[[121;10ux");
    }
    drop(app);
    let mut app = AppWindow::open(&ms, &plain);
    app.frame(&ms);
    press(&mut app);
    wait_until_sent(&ms, &plain, "x");
}

#[test]
fn the_app_reports_every_key_to_a_program_that_asked() {
    let ms = Moonship::new();
    // Every key as an escape code, with releases, repeats and the keys in
    // their places on a U.S. keyboard.
    let id = ms.open(&["sh", "-c", "printf '\\033[>15u'; stty raw -echo; printf 'ready\\r\\n'; exec cat -v"]);
    ms.wait_for_screen(&id, |rows| rows[0] == "ready");
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    key(&mut app, "down", 0x00, 0, ["a", "a", "A"]);
    key(&mut app, "repeat", 0x00, 0, ["a", "a", "A"]);
    key(&mut app, "up", 0x00, 0, ["a", "a", "A"]);
    // A release whose press was not sent is not.
    key(&mut app, "up", 0x01, 0, ["s", "s", "S"]);
    wait_until_sent(&ms, &id, "^[[97u^[[97;1:2u^[[97;1:3u");
    // Shift down and up, Enter between; the right one down while the left
    // one is let go.
    key(&mut app, "flags", 0x38, SHIFT | LEFT_SHIFT, NOTHING);
    key(&mut app, "down", 0x24, SHIFT | LEFT_SHIFT, RETURN);
    key(&mut app, "up", 0x24, SHIFT | LEFT_SHIFT, RETURN);
    key(&mut app, "flags", 0x3c, SHIFT | LEFT_SHIFT | RIGHT_SHIFT, NOTHING);
    key(&mut app, "flags", 0x38, SHIFT | RIGHT_SHIFT, NOTHING);
    key(&mut app, "flags", 0x3c, 0, NOTHING);
    wait_until_sent(&ms, &id, "^[[97u^[[97;1:2u^[[97;1:3u^[[57441;2u^[[13;2u^[[13;2:3u^[[57447;2u^[[57441;2:3u^[[57447;1:3u");
    // The Turkish ı is i on a U.S. keyboard, and I with Shift.
    key(&mut app, "down", 0x22, 0, ["ı", "ı", "I"]);
    key(&mut app, "down", 0x22, SHIFT, ["I", "ı", "I"]);
    // Command keys too.
    key(&mut app, "down", 0x0b, COMMAND, ["b", "b", "B"]);
    // While an input method composes, Shift is its own; what it commits
    // is text.
    assert_eq!(app.ask("mark 1 k"), "ok");
    key(&mut app, "flags", 0x38, SHIFT | LEFT_SHIFT, NOTHING);
    assert_eq!(app.ask("commit k"), "ok");
    key(&mut app, "flags", 0x38, 0, NOTHING);
    // A key that ends a composition is the input method's too.
    assert_eq!(app.ask("mark 1 k"), "ok");
    key(&mut app, "down", 0x00, 0, ["a", "a", "A"]);
    key(&mut app, "up", 0x00, 0, ["a", "a", "A"]);
    wait_until_sent(&ms, &id, "^[[97u^[[97;1:2u^[[97;1:3u^[[57441;2u^[[13;2u^[[13;2:3u^[[57447;2u^[[57441;2:3u^[[57447;1:3u^[[305::105u^[[305:73:105;2u^[[98;9uka");
}

#[test]
fn every_key_of_a_mac_keyboard_has_its_number() {
    let ms = Moonship::new();
    // Every key as an escape code, with the key in its place on a U.S.
    // keyboard.
    let id = ms.open(&["sh", "-c", "printf '\\033[>12u'; stty raw -echo; printf 'ready\\r\\n'; exec cat -v"]);
    ms.wait_for_screen(&id, |rows| rows[0] == "ready");
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    // Keys that type nothing, by their codes in Events.h and their numbers
    // in the kitty protocol's table.
    let named: &[(u16, &str)] = &[
        (0x24, "13u"), (0x30, "9u"), (0x33, "127u"), (0x75, "3~"), (0x35, "27u"), (0x72, "2~"),
        (0x73, "H"), (0x77, "F"), (0x74, "5~"), (0x79, "6~"), (0x7b, "D"), (0x7c, "C"), (0x7d, "B"), (0x7e, "A"),
        (0x6e, "57363u"), (0x47, "57360u"), (0x4c, "57414u"), (0x41, "57409u"), (0x43, "57411u"), (0x45, "57413u"),
        (0x4b, "57410u"), (0x4e, "57412u"), (0x51, "57415u"), (0x52, "57399u"), (0x53, "57400u"), (0x54, "57401u"),
        (0x55, "57402u"), (0x56, "57403u"), (0x57, "57404u"), (0x58, "57405u"), (0x59, "57406u"), (0x5b, "57407u"),
        (0x5c, "57408u"), (0x7a, "P"), (0x78, "Q"), (0x63, "13~"), (0x76, "S"), (0x60, "15~"), (0x61, "17~"),
        (0x62, "18~"), (0x64, "19~"), (0x65, "20~"), (0x6d, "21~"), (0x67, "23~"), (0x6f, "24~"), (0x69, "57376u"),
        (0x6b, "57377u"), (0x71, "57378u"), (0x6a, "57379u"), (0x40, "57380u"), (0x4f, "57381u"), (0x50, "57382u"),
        (0x5a, "57383u"),
    ];
    let mut wanted = String::new();
    for &(code, number) in named {
        key(&mut app, "down", code, 0, NOTHING);
        wanted.push_str(&format!("^[[{number}"));
    }
    // The modifier keys, down with their flags.
    for (code, flags, number) in [
        (0x38, SHIFT | LEFT_SHIFT, "57441;2"), (0x3b, CONTROL | 0x1, "57442;5"), (0x3a, OPTION | 0x20, "57443;3"),
        (0x37, COMMAND | 0x8, "57444;9"), (0x3c, SHIFT | RIGHT_SHIFT, "57447;2"), (0x3e, CONTROL | 0x2000, "57448;5"),
        (0x3d, OPTION | 0x40, "57449;3"), (0x36, COMMAND | 0x10, "57450;9"), (0x39, 1 << 16, "57358;65"),
    ] {
        key(&mut app, "flags", code, flags, NOTHING);
        wanted.push_str(&format!("^[[{number}u"));
    }
    // A key of a Cyrillic layout everywhere: each says which key it is on
    // a U.S. keyboard, by the kVK_ANSI codes of Events.h.
    for (code, us) in (0..=0x32).zip("asdfhgzxcv bqweryt123465=97-80]ou[ip lj'k;\\,/nm.  `".chars()).filter(|&(_, c)| c != ' ').chain([(0x31, ' ')]) {
        key(&mut app, "down", code, 0, ["ж", "ж", "Ж"]);
        wanted.push_str(&format!("^[[1078::{}u", u32::from(us)));
    }
    wait_until_sent(&ms, &id, &wanted);
}

#[test]
fn a_release_is_reported_only_if_its_press_was() {
    let ms = Moonship::new();
    // Releases, but keys otherwise as xterm sends them: Command keys are
    // the App's.
    let id = ms.open(&["sh", "-c", "printf '\\033[>2u'; stty raw -echo; printf 'ready\\r\\n'; exec cat -v"]);
    ms.wait_for_screen(&id, |rows| rows[0] == "ready");
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    key(&mut app, "down", 0x0b, COMMAND, ["b", "b", "B"]);
    key(&mut app, "up", 0x0b, COMMAND, ["b", "b", "B"]);
    key(&mut app, "down", 0x00, 0, ["a", "a", "A"]);
    key(&mut app, "up", 0x00, 0, ["a", "a", "A"]);
    wait_until_sent(&ms, &id, "a^[[97;1:3u");
}

#[test]
fn a_page_of_the_history_is_drawn_anew_where_it_was_once_the_window_has_another_size() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "stty -echo; read x; printf '\\033[?25l\\033[H\\033[2J'; i=1; while [ $i -le 60 ]; do echo \"line $i\"; i=$((i+1)); done; read y"]);
    ms.ok(&["resize", &id, "20", "5"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[3] == "line 60");
    let mut app = AppWindow::open(&ms, &id);
    let (_, height, _) = app.frame(&ms);
    let (cw, ch) = Picture::render(&ms, &id, 20, 5).cell;
    // From line 21 on, in a wider window, then in a higher one.
    assert_eq!(app.ask("wheel 10 10 36"), "ok");
    for (cols, rows) in [(30, 5), (30, 8)] {
        assert_eq!(app.ask(&format!("resize {} {}", cols * cw / 2, (height + (rows - 5) * ch) / 2)), "ok");
        let lines: Vec<String> = (21..21 + rows).map(|n| format!("line {n}")).collect();
        let reference = ms.open(&["sh", "-c", &format!("stty -echo; read x; printf '\\033[?25l\\033[H\\033[2J{}'; read y", lines.join("\\r\\n"))]);
        ms.ok(&["resize", &reference, &cols.to_string(), &rows.to_string()]);
        ms.ok(&["write", &reference, "\r"]);
        ms.wait_for_screen(&reference, |shown| shown[rows - 1] == lines[rows - 1]);
        let wanted = Picture::render(&ms, &reference, cols, rows).rgba;
        app.frame_until(&ms, |pixels| pixels.len() >= wanted.len() && pixels[..wanted.len()] == wanted[..]);
    }
}

#[test]
fn history_shown_with_rows_of_the_screen_shows_them_as_they_are_now() {
    let ms = Moonship::new();
    // Prints each line it reads, escapes and all.
    let id = ms.open(&["sh", "-c", "stty -echo; read x; printf '\\033[?25l\\033[H\\033[2J1\\r\\n2\\r\\n3\\r\\n4\\r\\n5'; while read -r l; do printf \"$l\"; done"]);
    ms.ok(&["resize", &id, "10", "3"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows == ["3", "4", "5"]);
    let picture = |text: &str| {
        let reference = ms.open(&["sh", "-c", &format!("stty -echo; read x; printf '\\033[?25l\\033[H\\033[2J{text}'; read y")]);
        ms.ok(&["resize", &reference, "10", "3"]);
        ms.ok(&["write", &reference, "\r"]);
        let rows: Vec<String> = text.split("\\r\\n").map(str::to_owned).collect();
        ms.wait_for_screen(&reference, |shown| shown == rows);
        Picture::render(&ms, &reference, 10, 3)
    };
    let (oldest, changed) = (picture("1\\r\\n2\\r\\n3"), picture("2\\r\\nX\\r\\n4"));
    let cells = oldest.rgba.len();
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    // Far past the oldest row: the history stops there.
    assert_eq!(app.ask("wheel 10 10 100"), "ok");
    app.frame_until(&ms, |pixels| pixels[..cells] == oldest.rgba[..]);
    // One row back from the screen; then the program changes the screen's
    // first row, shown below the history's last.
    assert_eq!(app.ask("wheel 10 10 -1"), "ok");
    ms.ok(&["write", &id, "\\033[1;1HX\r"]);
    ms.wait_for_screen(&id, |rows| rows == ["X", "4", "5"]);
    app.frame_until(&ms, |pixels| pixels[..cells] == changed.rgba[..]);
}

#[test]
fn history_shown_with_rows_of_the_screen_shows_what_they_became_while_a_frame_waited() {
    let ms = Moonship::new();
    // Prints each line it reads, escapes and all.
    let id = ms.open(&["sh", "-c", "stty -echo; read x; printf '\\033[?25l\\033[H\\033[2J1\\r\\n2\\r\\n3\\r\\n4\\r\\n5'; while read -r l; do printf \"$l\"; done"]);
    ms.ok(&["resize", &id, "10", "3"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows == ["3", "4", "5"]);
    let picture = |text: &str| {
        let reference = ms.open(&["sh", "-c", &format!("stty -echo; read x; printf '\\033[?25l\\033[H\\033[2J{text}'; read y")]);
        ms.ok(&["resize", &reference, "10", "3"]);
        ms.ok(&["write", &reference, "\r"]);
        let rows: Vec<String> = text.split("\\r\\n").map(str::to_owned).collect();
        ms.wait_for_screen(&reference, |shown| shown == rows);
        Picture::render(&ms, &reference, 10, 3)
    };
    let (oldest, back, changed) = (picture("1\\r\\n2\\r\\n3"), picture("2\\r\\n3\\r\\n4"), picture("2\\r\\nB\\r\\n4"));
    let cells = oldest.rgba.len();
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    assert_eq!(app.ask("wheel 10 10 100"), "ok");
    app.frame_until(&ms, |pixels| pixels[..cells] == oldest.rgba[..]);
    // One row back from the screen: its first two rows show below the
    // history's last.
    assert_eq!(app.ask("wheel 10 10 -1"), "ok");
    app.frame_until(&ms, |pixels| pixels[..cells] == back.rgba[..]);
    app.settles();
    let drawn = app.frames();
    // The program changes the screen's first row in a synchronized frame,
    // and again before it ends the frame: the window, woken by the first
    // change, holds its frame until then, and asks for the history anew
    // as it draws.
    ms.ok(&["write", &id, "\\033[?2026h\\033[1;1HA\r"]);
    std::thread::sleep(Duration::from_millis(50));
    ms.ok(&["write", &id, "\\033[1;1HB\\033[?2026l\r"]);
    ms.wait_for_screen(&id, |rows| rows == ["B", "4", "5"]);
    std::thread::sleep(Duration::from_millis(300));
    assert!(app.drew_alone() > drawn);
    app.frame_until(&ms, |pixels| pixels[..cells] == changed.rgba[..]);
}

#[test]
fn the_window_draws_the_end_of_a_flood_output_after_quiet_and_a_keys_echo_unasked() {
    let ms = Moonship::new();
    // A flood of 2 MiB ending in FLOOD_END once a byte comes, a Q once
    // another does, then what is typed.
    let script = r#"stty raw -echo; printf 'ready\r\n'; dd bs=1 count=1 >/dev/null 2>&1; perl -e 'print (("a" x 76 . "\r\n") x 27000); print "FLOOD_END\r\n"'; dd bs=1 count=1 >/dev/null 2>&1; printf 'Q'; exec cat"#;
    let id = ms.open(&["sh", "-c", script]);
    ms.wait_for_screen(&id, |rows| rows[0] == "ready");
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    app.settles();
    let drawn = app.frames();
    // Output read while a frame waits for the display wakes nothing: the
    // frame draws it.
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"FLOOD_END"));
    std::thread::sleep(Duration::from_millis(300));
    assert!(app.drew_alone() > drawn);
    let flooded = Picture::render(&ms, &id, 80, 24);
    app.frame_until(&ms, |pixels| pixels == flooded.rgba);
    // Output after a quiet spell wakes the window.
    app.settles();
    let drawn = app.frames();
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"Q"));
    std::thread::sleep(Duration::from_millis(300));
    assert!(app.drew_alone() > drawn);
    // And a key's echo, drawn as one.
    let echoes = app.counts().1;
    key(&mut app, "down", 0x00, 0, ["a", "a", "A"]);
    key(&mut app, "up", 0x00, 0, ["a", "a", "A"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"Qa"));
    std::thread::sleep(Duration::from_millis(300));
    app.drew_alone();
    assert!(app.counts().1 > echoes);
}

#[test]
fn scrolling_back_from_past_the_oldest_row_kept_moves_at_once() {
    let ms = Moonship::new();
    // More lines than the history keeps: of lines 1 to 10046, which leave
    // the screen, it keeps the last 10000.
    let id = ms.open(&["sh", "-c", "read x; printf '\\033[?25l\\033[H\\033[2J'; seq 1 10050; read y"]);
    ms.ok(&["resize", &id, "10", "5"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[3] == "10050");
    let picture = |first: u32| {
        let text: Vec<String> = (first..first + 5).map(|n| n.to_string()).collect();
        let reference = ms.open(&["sh", "-c", &format!("read x; printf '\\033[?25l\\033[H\\033[2J{}'; read y", text.join("\\r\\n"))]);
        ms.ok(&["resize", &reference, "10", "5"]);
        ms.ok(&["write", &reference, "\r"]);
        ms.wait_for_screen(&reference, |shown| shown == text);
        Picture::render(&ms, &reference, 10, 5)
    };
    let (oldest, next) = (picture(47), picture(48));
    let cells = oldest.rgba.len();
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    assert_eq!(app.ask("wheel 10 10 30000"), "ok");
    app.frame_until(&ms, |pixels| pixels[..cells] == oldest.rgba[..]);
    assert_eq!(app.ask("wheel 10 10 -1"), "ok");
    app.frame_until(&ms, |pixels| pixels[..cells] == next.rgba[..]);
}

#[test]
fn the_history_keeps_its_row_numbers_across_a_handoff_and_a_crash() {
    let ms = Moonship::new();
    // Of lines 1 to 199996, which leave the screen, the history keeps the
    // last 10000; more than a mebibyte of output, so that the Keeper's
    // checkpoint is taken after rows were dropped.
    let id = ms.open(&["sh", "-c", "read x; printf '\\033[?25l\\033[H\\033[2J'; seq 1 200000; read y"]);
    ms.ok(&["resize", &id, "10", "5"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[3] == "200000");
    let picture = |first: u32| {
        let text: Vec<String> = (first..first + 5).map(|n| n.to_string()).collect();
        let reference = ms.open(&["sh", "-c", &format!("read x; printf '\\033[?25l\\033[H\\033[2J{}'; read y", text.join("\\r\\n"))]);
        ms.ok(&["resize", &reference, "10", "5"]);
        ms.ok(&["write", &reference, "\r"]);
        ms.wait_for_screen(&reference, |shown| shown == text);
        Picture::render(&ms, &reference, 10, 5)
    };
    let (ten_back, eleven_back) = (picture(199987), picture(199986));
    let cells = ten_back.rgba.len();
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    // The window numbered the rows before the Handoff; the Core after it.
    ms.install_update();
    ms.ok(&["handoff"]);
    // Ten rows back: none of the screen's rows are shown, so nothing asks
    // for them again as the screen changes.
    assert_eq!(app.ask("wheel 10 10 10"), "ok");
    app.frame_until(&ms, |pixels| pixels[..cells] == ten_back.rgba[..]);
    // A Core that crashes rebuilds the screen from the Keeper's checkpoint;
    // the window attaches to the next one and goes on from the same rows.
    let crashed = ms.core_pid();
    assert!(Command::new("kill").args(["-9", crashed.trim()]).status().unwrap().success());
    ms.wait_for_screen(&id, |rows| rows[3] == "200000");
    assert_ne!(ms.core_pid(), crashed);
    assert_eq!(app.ask("wheel 10 10 1"), "ok");
    app.frame_until(&ms, |pixels| pixels[..cells] == eleven_back.rgba[..]);
    // And it still types into the Terminal, and shows what comes of it.
    assert_eq!(app.ask("commit q"), "ok");
    ms.wait_for_screen(&id, |rows| rows[4] == "q");
    let typed = Picture::render(&ms, &id, 10, 5);
    app.frame_until(&ms, |pixels| pixels[..cells] == typed.rgba[..]);
}

#[test]
fn render_keeps_its_glyphs_in_bounded_memory_whatever_a_program_prints() {
    let ms = Moonship::new();
    // Six thousand different clusters, each an emoji and a combining mark,
    // fill a screen: drawn in color, two cells each.
    let flood: String = (0x1f600..0x1f650u32)
        .flat_map(|base| (0x300..0x370u32).map(move |mark| [char::from_u32(base).unwrap(), char::from_u32(mark).unwrap()]))
        .take(6000)
        .flatten()
        .collect();
    let file = ms.dir.join("flood.txt");
    std::fs::write(&file, format!("\x1b[?25l\x1b[H{flood}")).unwrap();
    let flooded = ms.open(&["sh", "-c", &format!("read x; cat '{}'; read y", file.display())]);
    let plain = ms.open(&["sh", "-c", "read x; printf '\\033[?25l\\033[Hx'; read y"]);
    for id in [&flooded, &plain] {
        ms.ok(&["resize", id, "200", "60"]);
        ms.ok(&["write", id, "\r"]);
    }
    ms.wait_for_screen(&flooded, |rows| rows.len() == 60 && rows[59].chars().count() >= 200);
    ms.wait_for_screen(&plain, |rows| rows[0] == "x");
    // The most memory a render takes, in MiB.
    let png = ms.dir.join("screen.png");
    // In the test's own home and settings, as every command it runs: never
    // the user's, whose theme would draw it otherwise.
    let peak = |id: &str| -> u64 {
        let moonship = ms.dir.join("moonship");
        let mut args = if cfg!(target_os = "linux") { vec!["-f", "%M peak memory footprint"] } else { vec!["-l"] };
        args.extend([moonship.to_str().unwrap(), "render", id, png.to_str().unwrap()]);
        let out = ms.command_from(std::path::Path::new("/usr/bin/time"), &args).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let report = String::from_utf8_lossy(&out.stderr);
        let line = report.lines().find(|line| line.contains("peak memory footprint")).unwrap();
        line.split_whitespace().next().unwrap().parse::<u64>().unwrap() >> if cfg!(target_os = "linux") { 10 } else { 20 }
    };
    let plain = peak(&plain);
    let flooded = (peak(&flooded), Picture::read(&png, 200, 60));
    // The atlas for color glyphs holds at most 16 MiB, and its GPU copy as
    // much: 6000 glyphs of 32 by 31 pixels would take 23 MiB, in an atlas
    // grown to 64 MiB.
    assert!(flooded.0 < plain + 64, "{} MiB at most, against {plain} MiB for a screen of one x", flooded.0);
    // When the atlas is full it starts over: a screen needing more than it
    // holds shows its last clusters, and never a cluster's place filled
    // with another's glyph.
    let picture = flooded.1;
    let background = picture.pixel((0, 0));
    let clusters: Vec<String> = flood.chars().collect::<Vec<_>>().chunks(2).map(|pair| pair.iter().collect()).collect();
    for n in [0, 1500, 3000, 4500, 5999] {
        let octal: String = clusters[n].bytes().map(|byte| format!("\\{byte:03o}")).collect();
        let alone = ms.open(&["sh", "-c", &format!("read x; printf '\\033[?25l\\033[H{octal}'; read y")]);
        ms.ok(&["resize", &alone, "2", "1"]);
        ms.ok(&["write", &alone, "\r"]);
        ms.wait_for_screen(&alone, |rows| !rows[0].is_empty());
        let reference = Picture::render(&ms, &alone, 2, 1);
        let (col, row) = (n * 2 % 200, n * 2 / 200);
        let here: Vec<[u8; 4]> = picture.cells(col, row, 2).map(|p| picture.pixel(p)).collect();
        let there: Vec<[u8; 4]> = reference.cells(0, 0, 2).map(|p| reference.pixel(p)).collect();
        let blank = here.iter().all(|&p| p == background);
        assert!(here == there || (blank && n < 5999), "cluster {n} is drawn as itself{}", if n == 5999 { "" } else { " or not at all" });
    }
}

/// The weight a box drawing character's name gives each of its arms, left,
/// right, up and down: 0 none, 1 light or single, 2 heavy, 3 double. None
/// for a dashed line or a diagonal, whose edges are not a line's.
fn arms(name: &str) -> Option<[usize; 4]> {
    let phrase = name.strip_prefix("BOX DRAWINGS ")?.replace("ARC ", "");
    if phrase.contains("DASH") || phrase.contains("DIAGONAL") {
        return None;
    }
    let mut arms = [0; 4];
    let mut weight = 0;
    // Each group has a weight, before or after its directions, or takes the
    // weight of the group before it.
    for group in phrase.split(" AND ") {
        let words: Vec<&str> = group.split(' ').collect();
        if let Some(named) = words.iter().find_map(|word| match *word {
            "LIGHT" | "SINGLE" => Some(1),
            "HEAVY" => Some(2),
            "DOUBLE" => Some(3),
            _ => None,
        }) {
            weight = named;
        }
        for word in words {
            let sides: &[usize] = match word {
                "LEFT" => &[0],
                "RIGHT" => &[1],
                "UP" => &[2],
                "DOWN" => &[3],
                "HORIZONTAL" => &[0, 1],
                "VERTICAL" => &[2, 3],
                _ => &[],
            };
            for &side in sides {
                arms[side] = weight;
            }
        }
    }
    Some(arms)
}

#[test]
fn render_draws_box_drawing_so_that_every_line_meets_the_next_exactly() {
    let ms = Moonship::new();
    let names: Vec<(char, &str)> = include_str!("data/box-drawing.txt")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| line.split_once(';').unwrap())
        .map(|(code, name)| (char::from_u32(u32::from_str_radix(code, 16).unwrap()).unwrap(), name))
        .collect();
    assert_eq!(names.len(), 128);
    // In orange, each followed by a blank: sixteen to a row of 32 columns.
    let text: String = names.chunks(16).map(|row| row.iter().map(|&(c, _)| format!("{c} ")).collect::<String>()).collect::<Vec<_>>().join("\r\n");
    let file = ms.dir.join("boxes.txt");
    std::fs::write(&file, format!("\x1b[?25l\x1b[H\x1b[38;2;250;160;20m{text}")).unwrap();
    let id = ms.open(&["sh", "-c", &format!("read x; cat '{}'; read y", file.display())]);
    ms.ok(&["resize", &id, "32", "8"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows.len() == 8 && rows[7].starts_with('\u{2570}'));
    let picture = Picture::render(&ms, &id, 32, 8);
    let (cw, ch) = picture.cell;
    let background = picture.pixel((cw, 0));
    let orange = [250, 160, 20, 255];
    let place = |n: usize| (n % 16 * 2 * cw, n / 16 * ch);
    // A character's edges, left, right, top and bottom, pixel by pixel.
    let edges = |n: usize| -> [Vec<[u8; 4]>; 4] {
        let (x, y) = place(n);
        [
            (0..ch).map(|dy| picture.pixel((x, y + dy))).collect(),
            (0..ch).map(|dy| picture.pixel((x + cw - 1, y + dy))).collect(),
            (0..cw).map(|dx| picture.pixel((x + dx, y))).collect(),
            (0..cw).map(|dx| picture.pixel((x + dx, y + ch - 1))).collect(),
        ]
    };
    let inked = |edge: &[[u8; 4]]| -> Vec<usize> { (0..edge.len()).filter(|&i| edge[i] != background).collect() };
    // The lines every other character's edges are measured against: ─ ━ ═
    // and │ ┃ ║, whose ink at their edges is solid.
    let across: Vec<Vec<[u8; 4]>> = [0x00, 0x01, 0x50].iter().map(|&n| edges(n)[0].clone()).collect();
    let down: Vec<Vec<[u8; 4]>> = [0x02, 0x03, 0x51].iter().map(|&n| edges(n)[2].clone()).collect();
    for line in across.iter().chain(&down) {
        assert!(line.iter().all(|&p| p == background || p == orange), "a line's edge is solid");
    }
    let (light, heavy, double) = (inked(&across[0]), inked(&across[1]), inked(&across[2]));
    assert!(heavy.len() > light.len() && light.iter().all(|row| heavy.contains(row)), "a heavy line is thicker than a light one, around it");
    assert!(double.len() == 2 * light.len() && light.iter().all(|row| !double.contains(row)), "a double line is two light ones around a light gap");
    assert!(double.first() < light.first() && double.last() > light.last());
    let empty = |edge: &[[u8; 4]]| edge.iter().all(|&p| p == background);
    for (n, &(c, name)) in names.iter().enumerate() {
        let edges = edges(n);
        if let Some(arms) = arms(name) {
            for (side, edge) in edges.iter().enumerate() {
                let lines = if side < 2 { &across } else { &down };
                let wanted = if arms[side] == 0 { empty(edge) } else { *edge == lines[arms[side] - 1] };
                assert!(wanted, "{c} {name}: its {} edge", ["left", "right", "top", "bottom"][side]);
            }
            // On a side without an arm, its ink reaches exactly as far as
            // its lines across: an arm stops at the lines it meets, and a
            // half line at a line of its own weight.
            if !name.contains("ARC") {
                let (x, y) = place(n);
                let (horizontal, vertical) = (arms[0].max(arms[1]), arms[2].max(arms[3]));
                let columns = inked(&down[if vertical > 0 { vertical } else { horizontal } - 1]);
                let rows = inked(&across[if horizontal > 0 { horizontal } else { vertical } - 1]);
                let ink: Vec<(usize, usize)> = picture.ink(x / cw, y / ch, 1, background).iter().map(|&(px, py)| (px - x, py - y)).collect();
                let reach = [
                    (ink.iter().map(|p| p.0).min(), columns.first()),
                    (ink.iter().map(|p| p.0).max(), columns.last()),
                    (ink.iter().map(|p| p.1).min(), rows.first()),
                    (ink.iter().map(|p| p.1).max(), rows.last()),
                ];
                for (side, (ink, line)) in reach.into_iter().enumerate() {
                    assert!(arms[side] > 0 || ink.as_ref() == line, "{c} {name}: on its {} side, ink to {ink:?}, lines to {line:?}", ["left", "right", "top", "bottom"][side]);
                }
            }
        } else if name.contains("DASH") {
            assert!(edges.iter().all(|edge| empty(edge)), "{c} {name}: a dashed line leaves half a gap at each end");
            // As many dashes as its name says, each as thick as a line of its
            // weight.
            let (x, y) = place(n);
            let dashes = ["DOUBLE", "TRIPLE", "QUADRUPLE"].iter().position(|count| name.contains(count)).unwrap() + 2;
            let weight = if name.contains("HEAVY") { 1 } else { 0 };
            let horizontal = name.ends_with("HORIZONTAL");
            let (line, length) = if horizontal { (inked(&across[weight]), cw) } else { (inked(&down[weight]), ch) };
            let at = |along: usize, across: usize| if horizontal { picture.pixel((x + along, y + across)) } else { picture.pixel((x + across, y + along)) };
            let middle: Vec<bool> = (0..length).map(|i| at(i, line[0]) != background).collect();
            let runs = (0..length).filter(|&i| middle[i] && (i == 0 || !middle[i - 1])).collect::<Vec<_>>();
            assert_eq!(runs.len(), dashes, "{c} {name}: its dashes");
            let first = runs[0];
            let thickness: Vec<usize> = (0..if horizontal { ch } else { cw }).filter(|&i| at(first, i) != background).collect();
            assert_eq!(thickness, line, "{c} {name}: its thickness");
        } else {
            // A diagonal goes from corner to corner.
            let (x, y) = place(n);
            let corner = |dx: usize, dy: usize| picture.pixel((x + dx, y + dy)) != background;
            let rising = name.contains("UPPER RIGHT") || name.contains("CROSS");
            let falling = name.contains("UPPER LEFT") || name.contains("CROSS");
            assert_eq!([corner(cw - 1, 0), corner(0, ch - 1)], [rising; 2], "{c} {name}: rising");
            assert_eq!([corner(0, 0), corner(cw - 1, ch - 1)], [falling; 2], "{c} {name}: falling");
        }
        let (x, y) = place(n);
        assert!(picture.cells(x / cw + 1, y / ch, 1).all(|p| picture.pixel(p) == background), "{c} {name}: stays in its cell");
    }
    // What edges cannot show: the middle of a junction.
    let center = |n: usize| picture.pixel((place(n).0 + cw / 2, place(n).1 + ch / 2));
    assert_eq!(center(0x6c), background, "╬ is four corners");
    // A line off a double one going on both ways stops at its near line.
    for n in [0x64, 0x67, 0x5f, 0x62] {
        assert_eq!(center(n), background, "{}", names[n].1);
    }
    // At a corner a line reaches the far line; at a crossing it goes on.
    for n in [0x3c, 0x4b, 0x6a, 0x6b, 0x52, 0x55, 0x58, 0x5b, 0x53, 0x56, 0x59, 0x5c, 0x65, 0x68, 0x5e, 0x61] {
        assert_eq!(center(n), orange, "{}", names[n].1);
    }
    let (x, y) = place(0x60);
    assert!((0..cw / 2).any(|dx| (0..ch).all(|dy| picture.pixel((x + dx, y + dy)) == orange)), "╠ keeps its left line whole");
    // A rounded corner leaves blank the pixel a square one turns on.
    let (columns, rows) = (inked(&down[0]), inked(&across[0]));
    for (arc, square, dx, dy) in [(0x6d, 0x0c, columns[0], rows[0]), (0x6e, 0x10, *columns.last().unwrap(), rows[0]), (0x6f, 0x18, *columns.last().unwrap(), *rows.last().unwrap()), (0x70, 0x14, columns[0], *rows.last().unwrap())] {
        let pixel = |n: usize| picture.pixel((place(n).0 + dx, place(n).1 + dy));
        assert_eq!(pixel(square), orange, "{} turns there", names[square].1);
        assert_eq!(pixel(arc), background, "{} is round", names[arc].1);
    }
}

/// What a process takes now: its physical footprint in bytes, as macOS
/// counts memory and Activity Monitor shows it (`footprint` rounds it to
/// megabytes past ten), and the processor time it has used, in
/// nanoseconds.
#[cfg(target_os = "macos")]
fn usage(pid: u32) -> (u64, u64) {
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
        fn mach_timebase_info(info: *mut [u32; 2]) -> i32;
    }
    // A struct rusage_info_v4 (RUSAGE_INFO_V4): 296 bytes.
    let mut info = [0u64; 37];
    // SAFETY: the buffer holds the one struct the kernel fills.
    let told = unsafe { proc_pid_rusage(pid as i32, 4, info.as_mut_ptr()) };
    assert_eq!(told, 0, "process {pid}: {}", std::io::Error::last_os_error());
    let mut timebase = [0u32; 2];
    // SAFETY: it fills a numerator and a denominator.
    unsafe { mach_timebase_info(&mut timebase) };
    // The user and system times, at bytes 16 and 24, count the clock's
    // ticks; the footprint, at byte 72, bytes.
    (info[9], (info[2] + info[3]) * u64::from(timebase[0]) / u64::from(timebase[1]))
}

/// The memory the surfaces a process draws its windows in take, in
/// megabytes, as `vmmap` tells it (IOSurface, dirty).
#[cfg(target_os = "macos")]
fn surfaces_mb(pid: u32) -> f64 {
    let out = Command::new("vmmap").args(["--summary", &pid.to_string()]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let line = text.lines().find(|line| line.starts_with("IOSurface ")).unwrap_or_default();
    let size = |word: &str| {
        let (number, unit) = word.split_at(word.len().saturating_sub(1));
        number.parse::<f64>().unwrap_or(0.0) * match unit { "K" => 1024.0, "M" => 1024.0 * 1024.0, "G" => 1024.0 * 1024.0 * 1024.0, _ => 0.0 } / 1e6
    };
    line.split_whitespace().nth(3).map_or(0.0, size)
}

/// Moonship's own processes: the App, the Core and the Keeper.
fn moonship_processes(ms: &Moonship, app: &AppWindow) -> [u32; 3] {
    let pid = |file: &str| std::fs::read_to_string(ms.dir.join(file)).unwrap().trim().parse().unwrap();
    [app.child.id(), pid("run/core.pid"), pid("run/keeper.pid")]
}

/// Moonship measured as the README's benchmarks measure every contender,
/// on this computer: the binary's size; the App's launch to its first frame;
/// the time a frame takes and from a key to the frame that shows its echo
/// (a display adds up to a refresh); output through a Terminal; memory
/// with 1 and 20 Terminals at rest, as macOS counts it, at least 3
/// seconds after the last frame, when the graphics driver has let go of
/// what drawing took; the processor time it takes at rest; and a Handoff
/// to a new version with 20 Terminals. Frame pacing needs a window on
/// screen, which the tests never show. A machine busy with anything else
/// makes the times longer. Run with
/// `cargo test --release --test e2e benchmark -- --ignored --nocapture`.
/// Images filling a screen's budget, as a program sends them, raw, in
/// chunks of 4096 bytes of base64: sixteen of 1024 by 1024 pixels, each
/// put over eight columns and four rows.
fn screenful_of_images(shade: u8) -> Vec<u8> {
    images_of(16, shade)
}

/// `count` images as `screenful_of_images` sends them.
fn images_of(count: u32, shade: u8) -> Vec<u8> {
    let mut out = Vec::new();
    for i in 0..count {
        let grey = shade.wrapping_add(i as u8 * 15);
        let pixels: Vec<u8> = (0..1024 * 1024).flat_map(|_| [grey, grey, grey, 255]).collect();
        let text = base64(&pixels);
        let chunks: Vec<&[u8]> = text.as_bytes().chunks(4096).collect();
        for (n, chunk) in chunks.iter().enumerate() {
            let keys = match n {
                0 => format!("a=t,i={},f=32,s=1024,v=1024,q=2,m=1", i + 1),
                // q on the first chunk alone, as icat and yazi send it.
                last if last + 1 == chunks.len() => "m=0".to_owned(),
                _ => "m=1".to_owned(),
            };
            out.extend_from_slice(format!("\x1b_G{keys};").as_bytes());
            out.extend_from_slice(chunk);
            out.extend_from_slice(b"\x1b\\");
        }
        out.extend_from_slice(format!("\x1b[{};{}H\x1b_Ga=p,i={},c=8,r=4,C=1,q=2\x1b\\", 1 + (i / 4) * 5, 1 + (i % 4) * 9, i + 1).as_bytes());
    }
    out
}

#[test]
#[ignore = "a measurement, run by hand: cargo test --release --test e2e -- --ignored --nocapture measure_images"]
fn measure_images_filling_a_screen_through_a_resize_and_a_handoff() {
    let ms = Moonship::new();
    // Both screens full: the main one's, then the alternate one's, shown.
    let (main, alternate) = (ms.dir.join("main"), ms.dir.join("alternate"));
    std::fs::write(&main, screenful_of_images(0)).unwrap();
    std::fs::write(&alternate, [&b"\x1b[?1049h"[..], &screenful_of_images(100), b"\x1b[30;1Hdone"].concat()).unwrap();
    // Told its new size, the program puts image 1 on its last row: drawn
    // only once the window has the screen the Core sent anew.
    // Bash can defer a WINCH trap until a blocking read gets a line.
    // The fixture must respond to resize alone, without another key.
    let script = r#"
        $| = 1;
        $SIG{WINCH} = sub {
            my ($rows) = split ' ', qx(stty size);
            printf "\033[%d;1H\033_Ga=p,i=1,c=4,r=1,C=1,q=2\033\\", $rows;
        };
        scalar <STDIN>;
        system("cat", @ARGV) == 0 or die "cat failed";
        sleep while 1;
    "#;
    let id = ms.open(&["perl", "-e", script, main.to_str().unwrap(), alternate.to_str().unwrap()]);
    ms.ok(&["resize", &id, "120", "40"]);
    let core = ms.core_pid();
    let before = footprint_kb(&core);
    let started = Instant::now();
    ms.ok(&["write", &id, "\r"]);
    wait_for_line_within(&ms, &id, "done", 2 * PATIENCE);
    eprintln!("MEASURE the program's 180 MB read in {:?}; the Core {} MB, from {} MB", started.elapsed(), footprint_kb(&core) / 1024, before / 1024);
    let (cw, ch) = Picture::render(&ms, &id, 120, 40).cell;
    let mut app = AppWindow::open(&ms, &id);
    let opened = Instant::now();
    // The first image's middle, at the top left.
    app.frame_until(&ms, |pixels| pixels[(2 * ch * 120 * cw + 4 * cw) * 4] == 100);
    let app_pid = app.child.id().to_string();
    eprintln!("MEASURE the window shows the images {:?} after it opens; the App {} MB, the Core {} MB", opened.elapsed(), footprint_kb(&app_pid) / 1024, footprint_kb(&core) / 1024);
    #[cfg(target_os = "macos")]
    if std::env::var_os("MOONSHIP_VMMAP").is_some() {
        let out = Command::new("vmmap").args(["--summary", &app_pid]).output().unwrap();
        eprintln!("{}", String::from_utf8_lossy(&out.stdout));
    }
    for (cols, rows) in [(130, 44), (120, 40), (140, 50)] {
        let asked = Instant::now();
        assert_eq!(app.ask(&format!("resize {} {}", cols * cw / 2, rows * ch / 2)), "ok");
        let last_row = ((rows - 1) * ch + ch / 2) * cols * cw + 2 * cw;
        app.frame_until(&ms, |pixels| pixels.len() == cols * cw * rows * ch * 4 && pixels[last_row * 4] == 100);
        eprintln!("MEASURE resized to {cols}x{rows}, drawn {:?} after; the App {} MB, the Core {} MB", asked.elapsed(), footprint_kb(&app_pid) / 1024, footprint_kb(&core) / 1024);
    }
    drop(app);
    let handed = Instant::now();
    ms.ok(&["handoff"]);
    eprintln!("MEASURE a Handoff in {:?}; the new Core {} MB", handed.elapsed(), footprint_kb(&ms.core_pid()) / 1024);
}

#[test]
#[ignore]
fn benchmark() {
    use std::time::{SystemTime, UNIX_EPOCH};
    fn stats(app: &mut AppWindow) -> (u128, Vec<u64>, Vec<u64>) {
        let reply = app.ask("stats");
        let mut words = reply.strip_prefix("ok ").unwrap().split(' ');
        let list = |word: Option<&str>| word.unwrap_or("").split(',').filter(|w| !w.is_empty()).map(|w| w.parse().unwrap()).collect();
        (words.next().unwrap().parse().unwrap(), list(words.next()), list(words.next()))
    }
    fn first_frame(app: &mut AppWindow) -> u128 {
        loop {
            let (first, _, _) = stats(app);
            if first != 0 {
                return first;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    fn report(what: &str, value: String) {
        println!("{what:<46} {value}");
    }
    fn spread(unit: &str, mut values: Vec<u64>) -> String {
        values.sort_unstable();
        let at = |p: f64| values[((values.len() - 1) as f64 * p).round() as usize];
        format!("median {} {unit}, 99th percentile {} {unit}, worst {} {unit} ({} samples)", at(0.5), at(0.99), at(1.0), values.len())
    }
    let text = |command: &str, args: &[&str]| String::from_utf8(Command::new(command).args(args).output().unwrap().stdout).unwrap().trim().to_owned();
    #[cfg(target_os = "macos")]
    report("Mac", format!("{}, macOS {}", text("sysctl", &["-n", "machdep.cpu.brand_string"]), text("sw_vers", &["-productVersion"])));
    #[cfg(target_os = "linux")]
    report("Linux", text("uname", &["-rm"]));
    #[cfg(target_os = "macos")]
    let load = || text("sysctl", &["-n", "vm.loadavg"]);
    #[cfg(target_os = "linux")]
    let load = || text("cat", &["/proc/loadavg"]);
    report("load average before", load());
    report("binary", format!("{} bytes", std::fs::metadata(env!("CARGO_BIN_EXE_moonship")).unwrap().len()));

    // The App: its launch, its frames, and a key's echo.
    let ms = Moonship::new();
    #[cfg(target_os = "macos")]
    let launches = {
        let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/bundle.sh");
        assert!(Command::new(&script).args([env!("CARGO_BIN_EXE_moonship"), ms.dir.to_str().unwrap()]).output().unwrap().status.success());
        let bundle = ms.dir.join("Moonship.app");
        let files = |dir: &std::path::Path| -> u64 {
            fn walk(dir: &std::path::Path) -> u64 {
                std::fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().path()).filter(|path| !path.is_symlink()).map(|path| if path.is_dir() { walk(&path) } else { std::fs::metadata(&path).unwrap().len() }).sum()
            }
            walk(dir)
        };
        report("Moonship.app", format!("{} bytes", files(&bundle)));
        vec![("launch to first frame", None), ("launch to first frame, from Moonship.app", Some(bundle.join("Contents/MacOS/moonship")))]
    };
    #[cfg(target_os = "linux")]
    let launches = {
        let mut launches = vec![("launch to first frame", None)];
        if let Some(path) = std::env::var_os("MOONSHIP_BENCH_PACKAGE") {
            launches.push(("launch to first frame, Linux package", Some(PathBuf::from(path).join("bin/moonship"))));
        }
        launches
    };
    let id = ms.open(&["sh", "-c", "stty raw -echo; printf 'ready\\r\\n'; exec cat"]);
    ms.wait_for_screen(&id, |rows| rows[0] == "ready");
    for (what, binary) in launches {
        let mut launches = Vec::new();
        for _ in 0..10 {
            let before = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
            let mut app = match &binary {
                None => AppWindow::open(&ms, &id),
                Some(binary) => {
                    AppWindow::attend(&mut ms.command_from(binary, &["app", &id, "--control"]))
                }
            };
            launches.push(((first_frame(&mut app) - before) / 1000) as u64);
        }
        report(what, spread("µs", launches));
    }
    let mut app = AppWindow::open(&ms, &id);
    first_frame(&mut app);
    for _ in 0..200 {
        key(&mut app, "down", 0x00, 0, ["a", "a", "A"]);
        key(&mut app, "up", 0x00, 0, ["a", "a", "A"]);
        std::thread::sleep(Duration::from_millis(20));
    }
    let (_, drawing, echoes) = stats(&mut app);
    report("key to the frame that shows its echo", spread("µs", echoes));
    report("a frame, typing", spread("µs", drawing));
    drop(app);
    // A screen that changes all over at every frame.
    let busy = ms.open(&["sh", "-c", "exec yes 'The quick brown fox jumps over the lazy dog, 0123456789 times.'"]);
    let mut app = AppWindow::open(&ms, &busy);
    first_frame(&mut app);
    std::thread::sleep(Duration::from_secs(2));
    let (_, drawing, _) = stats(&mut app);
    report("a frame, scrolling text", spread("µs", drawing));
    drop(app);
    drop(ms);

    // Output: 135 MB of lines of 76 columns of base64's letters, with
    // `cat` in a Terminal the App shows.
    let ms = Moonship::new();
    let data = ms.dir.join("data");
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut seed = 7u64;
    let mut bytes = Vec::with_capacity(135_000_000);
    while bytes.len() < 135_000_000 {
        for _ in 0..76 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            bytes.push(alphabet[(seed >> 58) as usize]);
        }
        bytes.push(b'\n');
    }
    std::fs::write(&data, &bytes).unwrap();
    let mut rates = Vec::new();
    for _ in 0..3 {
        let id = ms.open(&["sh", "-c", "read x; exec cat \"$0\"", data.to_str().unwrap()]);
        let mut app = AppWindow::open(&ms, &id);
        first_frame(&mut app);
        let started = Instant::now();
        ms.ok(&["write", &id, "\r"]);
        ms.ok(&["wait", &id]);
        rates.push((bytes.len() as f64 / started.elapsed().as_secs_f64() / 1e6) as u64);
        drop(app);
        ms.ok(&["close", &id]);
    }
    report("output through a Terminal", spread("MB/s", rates));
    drop(ms);

    // At rest, with 1 Terminal and with 20, each a shell at its prompt.
    let ms = Moonship::new();
    let first = ms.open(&["sh"]);
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("pane", &first).is_some());
    let at_rest = |app: &mut AppWindow, terminals: usize| {
        std::thread::sleep(Duration::from_millis(3500));
        let pids = moonship_processes(&ms, app);
        let [own, core, keeper] = pids.map(|pid| usage(pid).0);
        let mb = |bytes: u64| format!("{:.1} MB", bytes as f64 / 1e6);
        // The window's surfaces, as many as frames were drawn at once
        // (two or three), are most of the App's.
        #[cfg(target_os = "macos")]
        let surfaces = format!(", of it the window's surfaces {:.1} MB", surfaces_mb(pids[0]));
        #[cfg(target_os = "linux")]
        let surfaces = " RSS";
        report(&format!("memory at rest, {terminals} Terminal{}", if terminals == 1 { "" } else { "s" }), format!("{} (App {}{surfaces}, Core {}, Keeper {})", mb(own + core + keeper), mb(own), mb(core), mb(keeper)));
    };
    at_rest(&mut app, 1);
    let mut ids = vec![first];
    for _ in 1..20 {
        ids.push(ms.open(&["sh"]));
    }
    // The strip has no room for the last of them: nothing moves any more
    // once the App knows them all.
    app.settles();
    at_rest(&mut app, 20);
    let pids = moonship_processes(&ms, &app);
    let busy = |pids: &[u32]| pids.iter().map(|&pid| usage(pid).1).sum::<u64>();
    let (before, started) = (busy(&pids), Instant::now());
    std::thread::sleep(Duration::from_secs(10));
    let used = busy(&pids) - before;
    report("processor at rest, 20 Terminals", format!("{:.3}% of a core ({} µs in {:.1} s)", used as f64 / started.elapsed().as_nanos() as f64 * 100.0, used / 1000, started.elapsed().as_secs_f64()));

    // A Handoff to a new version, every Terminal kept.
    ms.install_update();
    let started = Instant::now();
    ms.ok(&["handoff"]);
    report("Handoff to a new version, 20 Terminals", format!("{} ms", started.elapsed().as_millis()));
    report("frame pacing", "needs a window on screen: not measured".to_owned());
    report("load average after", load());
}

#[test]
fn every_terminal_opened_is_a_tab_at_the_end_of_the_sidebar() {
    let ms = Moonship::new();
    let ids: Vec<String> = (0..3).map(|_| ms.open(&["sleep", "600"])).collect();
    assert_eq!(ms.ok(&["layout"]), format!("tab {}\ntab {}\ntab {}\n", ids[0], ids[1], ids[2]));
}

#[test]
fn a_terminal_joins_another_as_a_pane_of_its_split() {
    let ms = Moonship::new();
    let [a, b, c, d]: [String; 4] = std::array::from_fn(|_| ms.open(&["sleep", "600"]));
    // B on A's right: a Split in A's place, halves each.
    ms.ok(&["join", &b, &a, "right"]);
    assert_eq!(ms.ok(&["layout"]), format!("split row({a}:1,{b}:1)\ntab {c}\ntab {d}\n"));
    // D below B: B's half is halved.
    ms.ok(&["join", &d, &b, "down"]);
    assert_eq!(ms.ok(&["layout"]), format!("split row({a}:1,column({b}:1,{d}:1):1)\ntab {c}\n"));
    // C on A's left, in the same row: A's half is halved.
    ms.ok(&["join", &c, &a, "left"]);
    assert_eq!(ms.ok(&["layout"]), format!("split row({c}:1,{a}:1,column({b}:1,{d}:1):2)\n"));
    // A Pane that moves leaves its space to those beside it; a Split of one
    // is a Tab.
    ms.ok(&["join", &b, &c, "up"]);
    assert_eq!(ms.ok(&["layout"]), format!("split row(column({b}:1,{c}:1):1,{a}:1,{d}:2)\n"));
    for args in [[&a, &a, "up"], [&a, "99", "up"], [&a, &b, "sideways"]] {
        assert!(!ms.run(&["join", args[0], args[1], args[2]]).status.success(), "join {args:?}");
    }
}

#[test]
fn a_pane_becomes_a_tab_again() {
    let ms = Moonship::new();
    let [a, b, c, d]: [String; 4] = std::array::from_fn(|_| ms.open(&["sleep", "600"]));
    ms.ok(&["join", &b, &a, "right"]);
    ms.ok(&["join", &c, &a, "right"]);
    assert_eq!(ms.ok(&["layout"]), format!("split row({a}:1,{c}:1,{b}:2)\ntab {d}\n"));
    // Without a position, right after the Split it leaves.
    ms.ok(&["tab", &c]);
    assert_eq!(ms.ok(&["layout"]), format!("split row({a}:1,{b}:2)\ntab {c}\ntab {d}\n"));
    // At a position, counted from 1; the Split of one left is a Tab.
    ms.ok(&["tab", &a, "4"]);
    assert_eq!(ms.ok(&["layout"]), format!("tab {b}\ntab {c}\ntab {d}\ntab {a}\n"));
    // A Tab made a Tab again moves.
    ms.ok(&["tab", &a, "1"]);
    assert_eq!(ms.ok(&["layout"]), format!("tab {a}\ntab {b}\ntab {c}\ntab {d}\n"));
    assert!(!ms.run(&["tab", "99"]).status.success());
}

#[test]
fn a_tab_or_a_split_moves_in_the_sidebar() {
    let ms = Moonship::new();
    let [a, b, c, d]: [String; 4] = std::array::from_fn(|_| ms.open(&["sleep", "600"]));
    ms.ok(&["join", &c, &b, "down"]);
    // A Split moves whole, named by any of its Panes.
    ms.ok(&["move", &c, "1"]);
    assert_eq!(ms.ok(&["layout"]), format!("split column({b}:1,{c}:1)\ntab {a}\ntab {d}\n"));
    // Past the end is the end.
    ms.ok(&["move", &a, "9"]);
    assert_eq!(ms.ok(&["layout"]), format!("split column({b}:1,{c}:1)\ntab {d}\ntab {a}\n"));
    assert!(!ms.run(&["move", "99", "1"]).status.success());
    assert!(!ms.run(&["move", &a, "first"]).status.success());
}

#[test]
fn pinned_terminals_stay_at_the_top_of_the_sidebar() {
    let ms = Moonship::new();
    let [a, b, c, d]: [String; 4] = std::array::from_fn(|_| ms.open(&["sleep", "600"]));
    ms.ok(&["join", &c, &b, "right"]);
    ms.ok(&["pin", &d]);
    assert_eq!(ms.ok(&["layout"]), format!("tab {d}\ntab {a}\nsplit row({b}:1,{c}:1)\npinned {d}\n"));
    // A pinned Pane keeps its whole Split on top.
    ms.ok(&["pin", &c]);
    assert_eq!(ms.ok(&["layout"]), format!("split row({b}:1,{c}:1)\ntab {d}\ntab {a}\npinned {c} {d}\n"));
    // Unpinned, a row goes back to its place.
    ms.ok(&["unpin", &d]);
    ms.ok(&["unpin", &c]);
    assert_eq!(ms.ok(&["layout"]), format!("tab {a}\nsplit row({b}:1,{c}:1)\ntab {d}\n"));
    assert!(!ms.run(&["pin", "99"]).status.success());
}

/// Opens an Agent that opens a Terminal, as an Agent opens one for a dev
/// server, for each line it reads, and prints its id.
fn open_agent(ms: &Moonship) -> String {
    let bin = env!("CARGO_BIN_EXE_moonship");
    let script = format!(r"printf '\033]7501;state=working:app=test-agent\033\\'; while read x; do '{bin}' open -- sleep 600; done");
    let agent = ms.open(&["sh", "-c", &script]);
    let deadline = patience();
    while !ms.ok(&["status"]).starts_with(&format!("{agent}\t")) && !ms.ok(&["status"]).contains(&format!("\n{agent}\t")) {
        assert!(Instant::now() < deadline, "the Agent never reported");
        std::thread::sleep(Duration::from_millis(10));
    }
    agent
}

/// Has an Agent from `open_agent` open a Terminal, and returns its id.
fn open_helper(ms: &Moonship, agent: &str) -> String {
    let ids = |rows: &[&str]| -> Vec<String> {
        rows.iter().map(|row| row.trim()).filter(|row| row.parse::<u32>().is_ok()).map(str::to_owned).collect()
    };
    let before = ids(&ms.ok(&["read", agent]).lines().collect::<Vec<_>>()).len();
    ms.ok(&["write", agent, "\r"]);
    let mut opened = Vec::new();
    ms.wait_for_screen(agent, |rows| {
        opened = ids(rows);
        opened.len() > before
    });
    opened.pop().unwrap()
}

#[test]
fn helpers_open_under_their_terminal_without_dividing_it() {
    let ms = Moonship::new();
    let other = ms.open(&["sleep", "600"]);
    let agent = open_agent(&ms);
    // The opener keeps its whole Tab, whatever size its Helpers are.
    let first = open_helper(&ms, &agent);
    assert_eq!(ms.ok(&["layout"]), format!("tab {other}\ntab {agent}\nhelper {first} {agent}\n"));
    ms.ok(&["resize", &first, "40", "40"]);
    let second = open_helper(&ms, &agent);
    assert_eq!(
        ms.ok(&["layout"]),
        format!("tab {other}\ntab {agent}\nhelper {first} {agent}\nhelper {second} {agent}\n")
    );
    // A stale or malformed inherited number still opens an ordinary Tab.
    let helpers = format!("helper {first} {agent}\nhelper {second} {agent}\n");
    for opener in ["99", "not a number"] {
        let out = ms.command(&["open", "--", "sleep", "600"]).env("MOONSHIP_TERMINAL", opener).output().unwrap();
        let id = String::from_utf8(out.stdout).unwrap().trim().to_owned();
        assert!(ms.ok(&["layout"]).replace(&helpers, "").ends_with(&format!("tab {id}\n")), "opened from {opener}");
    }
}

/// An explicit opener, as for an agent whose shell lost MOONSHIP_TERMINAL.
fn helper(ms: &Moonship, parent: &str, command: &[&str]) -> String {
    ms.ok(&[&["open", "--parent", parent, "--"][..], command].concat()).trim().to_owned()
}

#[test]
fn helpers_nest_before_a_status_and_follow_their_branch_until_taken_out() {
    let ms = Moonship::new();
    let root = ms.open(&["cat"]);
    let other = ms.open(&["cat"]);
    ms.ok(&["join", &other, &root, "right"]);
    ms.ok(&["focus", &other]);
    let base = ms.ok(&["layout"]);
    let child = helper(&ms, &root, &["sh", "-c", "moonship open -- cat; exec cat"]);
    ms.wait_for_screen(&child, |rows| rows[0].trim().parse::<u32>().is_ok());
    let leaf = ms.ok(&["read", &child]).lines().next().unwrap().trim().to_owned();
    let branch = format!("helper {child} {root}\nhelper {leaf} {child}\n");
    let layout = base.replace("focus", &format!("{branch}focus"));
    assert_eq!(ms.ok(&["layout"]), layout);
    for args in [&["divide", &child, "right", "50"][..], &["balance", &leaf], &["open", "--parent", "88888", "--", "cat"]] {
        assert!(!ms.run(args).status.success());
        assert_eq!(ms.ok(&["layout"]), layout);
    }
    // An intentional Tab remains independent when a whole branch closes.
    let tab = ms.command(&["open", "--tab", "--", "cat"]).env("MOONSHIP_TERMINAL", &child).output().unwrap();
    assert!(tab.status.success());
    let tab = String::from_utf8(tab.stdout).unwrap().trim().to_owned();
    ms.ok(&["focus", &leaf]);
    ms.ok(&["tab", &child]);
    ms.ok(&["close", &root, "--helpers"]);
    assert_eq!(ms.ok(&["layout"]), format!("tab {other}\ntab {child}\ntab {tab}\nhelper {leaf} {child}\nfocus {leaf}\n"));
    ms.ok(&["write", &leaf, "after\r"]);
    ms.wait_for_screen(&leaf, |rows| rows.starts_with(&["after", "after"]));
    let deep = helper(&ms, &leaf, &["cat"]);
    ms.ok(&["close", &child, "--helpers"]);
    assert!(!ms.run(&["read", &deep]).status.success());
    assert!(!ms.run(&["read", &leaf]).status.success());
    assert_eq!(ms.ok(&["layout"]), format!("tab {other}\ntab {tab}\nfocus {tab}\n"));
}

#[test]
fn nested_helpers_restore_in_sidebar_order_with_new_numbers_and_their_focus() {
    let ms = Moonship::new();
    ms.ok(&["restore"]);
    let unused = ms.open(&["cat"]);
    let root = ms.open(&["cat"]);
    let child = helper(&ms, &root, &["cat"]);
    let sibling = helper(&ms, &root, &["cat"]);
    let leaf = helper(&ms, &child, &["cat"]);
    ms.ok(&["close", &unused]);
    ms.ok(&["rename", &leaf, "review"]);
    ms.ok(&["focus", &leaf]);
    let layout = ms.ok(&["layout"]);
    assert!(layout.contains(&format!("helper {sibling} {root}\n")));
    ms.crash_core();
    assert_eq!(ms.ok(&["layout"]), layout);
    ms.install_update();
    ms.ok(&["handoff"]);
    assert_eq!(ms.ok(&["layout"]), layout);
    ms.reboot();
    let ids = ms.ok(&["restore"]);
    let [r, c, l, s]: [&str; 4] = ids.lines().collect::<Vec<_>>().try_into().unwrap();
    assert_eq!(ms.ok(&["layout"]), format!("tab {r}\nhelper {c} {r}\nhelper {l} {c}\nhelper {s} {r}\nfocus {l}\n"));
    assert!(facts_line(&ms, l).starts_with(&format!("terminal {l}\treview\t")));
    ms.ok(&["close", l]);
    assert!(ms.ok(&["layout"]).ends_with(&format!("focus {c}\n")));
}

#[test]
#[ignore = "builds the previous version the first time: cargo test --test e2e -- --ignored previous_version"]
fn the_previous_versions_split_helpers_become_branches_and_its_app_can_still_find_them() {
    let ms = Moonship::new();
    let old = version_at("v0.1.5");
    ms.install(&std::fs::read(&old).unwrap());
    let agent = open_agent(&ms);
    let a = open_helper(&ms, &agent);
    let b = open_helper(&ms, &agent);
    ms.ok(&["focus", &b]);
    assert!(ms.ok(&["layout"]).starts_with("split "));
    ms.install_update();
    ms.ok(&["handoff"]);
    let tail = format!("helper {a} {agent}\nhelper {b} {agent}\nfocus {b}\n");
    assert_eq!(ms.ok(&["layout"]), format!("tab {agent}\n{tail}"));
    let older = ms.command_from(&old, &["layout"]).output().unwrap();
    assert_eq!(String::from_utf8(older.stdout).unwrap(), format!("tab {agent}\ntab {a}\ntab {b}\n{tail}"));
    ms.crash_core();
    assert_eq!(ms.ok(&["layout"]), format!("tab {agent}\n{tail}"));
    assert!(ms.run(&["read", &b]).status.success());
}

#[test]
fn confirmation_closes_only_the_helpers_still_in_the_branch_that_the_user_saw() {
    let ms = Moonship::new();
    let root = ms.open(&["cat"]);
    let child = helper(&ms, &root, &["cat"]);
    let moved = helper(&ms, &child, &["cat"]);
    ms.ok(&["focus", &root]);
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| tabs(d).len() == 3);
    key(&mut app, "down", 0x0d, COMMAND, ["w"; 3]);
    app.describe_until(|d| d.find("close", "helpers-on").is_some());
    ms.ok(&["tab", &moved]);
    let new = helper(&ms, &child, &["cat"]);
    key(&mut app, "down", 0x24, 0, RETURN);
    app.describe_until(|d| tabs(d).len() == 2 && d.find("close", "card").is_none());
    // Their programs end once they can no longer be brought back.
    let deadline = patience();
    for id in [&root, &child] {
        while ms.run(&["read", id]).status.success() {
            assert!(Instant::now() < deadline, "{id} is still open");
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    for id in [&new, &moved] {
        assert!(ms.run(&["read", id]).status.success());
    }
}

/// Waits until no process has this pid, not even one exited and not yet
/// collected: its parent has collected it.
fn wait_until_collected(pid: &str) {
    let deadline = patience();
    loop {
        let out = Command::new("ps").args(["-o", "stat=", "-p", pid]).output().unwrap();
        if !out.status.success() {
            return;
        }
        let stat = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        assert!(Instant::now() < deadline, "process {pid} is still there, {stat}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_closed_terminal_leaves_at_once_and_its_program_is_hung_up() {
    let ms = Moonship::new();
    let dir = ms.dir.join("closed");
    std::fs::create_dir_all(&dir).unwrap();
    // A program that takes its time to leave once hung up.
    let program = |name: &str, linger: &str| {
        let d = dir.join(name);
        std::fs::create_dir_all(&d).unwrap();
        let d = d.display();
        format!("echo $$ > '{d}/pid'; trap 'sleep {linger}; echo > \"{d}/hung-up\"; exit 3' HUP; echo ready; while :; do sleep 0.05; done")
    };
    let a = ms.open(&["sleep", "600"]);
    let b = ms.open(&["sh", "-c", &program("b", "0.2")]);
    let c = ms.open(&["sleep", "600"]);
    ms.ok(&["join", &c, &b, "right"]);
    ms.wait_for_screen(&b, |rows| rows.contains(&"ready"));
    let mut watcher = ms.watch(&b);
    ms.ok(&["close", &b]);
    // Gone at once, though its program is still on its way out.
    assert_eq!(ms.ok(&["layout"]), format!("tab {a}\ntab {c}\n"));
    assert!(!ms.run(&["read", &b]).status.success());
    assert!(!ms.run(&["close", &b]).status.success());
    // Whoever watched it hears that it is over.
    let deadline = patience();
    while watcher.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "the watch never ended");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(watcher.wait().unwrap().success());
    let pid = |name: &str| std::fs::read_to_string(dir.join(name).join("pid")).unwrap().trim().to_owned();
    wait_until_collected(&pid("b"));
    assert!(dir.join("b/hung-up").exists());
    // One that outlives its hangup as the Keeper hands off is killed, a
    // second after it, by the next version, which collects it.
    std::fs::create_dir_all(dir.join("d")).unwrap();
    let ignores = format!("trap '' HUP; echo $$ > '{}/pid'; echo ready; while :; do sleep 0.05; done", dir.join("d").display());
    let d = ms.open(&["sh", "-c", &ignores]);
    ms.wait_for_screen(&d, |rows| rows.contains(&"ready"));
    ms.install_update();
    ms.ok(&["close", &d]);
    ms.ok(&["handoff"]);
    assert!(still_running(&pid("d")), "it was killed before the Handoff");
    wait_until_collected(&pid("d"));
}

/// Whether process `pid` runs, not yet exited. Of one that was killed the
/// first thread can have ended before the others (`l`): they hold its files
/// and sockets until they have too.
fn still_running(pid: &str) -> bool {
    let out = Command::new("ps").args(["-o", "stat=", "-p", pid]).output().unwrap();
    let stat = String::from_utf8_lossy(&out.stdout);
    out.status.success() && (!stat.trim().starts_with('Z') || stat.contains('l'))
}

#[test]
fn what_outlives_a_closed_terminals_hangup_is_killed_a_second_later() {
    let ms = Moonship::new();
    let dir = ms.dir.join("killed");
    std::fs::create_dir_all(&dir).unwrap();
    let d = dir.display();
    // A program that ignores the hangup, and one that leaves on it but
    // started a child of its group under nohup, which ignores it.
    let ignores = format!("trap '' HUP; echo $$ > '{d}/ignores'; echo ready; while :; do sleep 0.05; done");
    // The child, not its parent, must announce readiness. The parent's
    // background launch can return before nohup sets the signal disposition.
    let leaves = format!("nohup sh -c 'echo $$ > \"$1\"; exec sleep 77' sh '{d}/nohup' > /dev/null 2>&1 & while [ ! -s '{d}/nohup' ]; do sleep 0.01; done; echo ready; wait");
    let [ignoring, leaving] = [ms.open(&["sh", "-c", &ignores]), ms.open(&["sh", "-c", &leaves])];
    for id in [&ignoring, &leaving] {
        ms.wait_for_screen(id, |rows| rows.contains(&"ready"));
    }
    let pid = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap().trim().to_owned();
    let closed = Instant::now();
    ms.ok(&["close", &ignoring]);
    ms.ok(&["close", &leaving]);
    // As Rex does, the group is let go on its own for a second first.
    std::thread::sleep(Duration::from_millis(300));
    assert!(still_running(&pid("ignores")), "ignoring process ended after {:?}", closed.elapsed());
    assert!(still_running(&pid("nohup")), "nohup child ended after {:?}", closed.elapsed());
    wait_until_collected(&pid("ignores"));
    wait_until_collected(&pid("nohup"));
    assert!(closed.elapsed() >= Duration::from_millis(900), "{:?}", closed.elapsed());
    // So when Moonship shuts down: it leaves once what it hung up is gone.
    let stays = ms.open(&["sh", "-c", &format!("trap '' HUP; echo $$ > '{d}/stays'; echo ready; while :; do sleep 0.05; done")]);
    ms.wait_for_screen(&stays, |rows| rows.contains(&"ready"));
    ms.ok(&["shutdown"]);
    wait_until_collected(&pid("stays"));
}

#[test]
fn closing_an_agent_closes_its_helpers_only_when_asked() {
    let ms = Moonship::new();
    let agent = open_agent(&ms);
    let [first, second] = [open_helper(&ms, &agent), open_helper(&ms, &agent)];
    // Kept, the Helpers become independent Tabs.
    ms.ok(&["close", &agent]);
    assert_eq!(ms.ok(&["layout"]), format!("tab {first}\ntab {second}\n"));
    let agent = open_agent(&ms);
    let third = open_helper(&ms, &agent);
    assert_eq!(ms.ok(&["layout"]).lines().last().unwrap(), format!("helper {third} {agent}"));
    ms.ok(&["close", &agent, "--helpers"]);
    assert_eq!(ms.ok(&["layout"]), format!("tab {first}\ntab {second}\n"));
    assert!(!ms.run(&["read", &third]).status.success());
}

#[test]
fn a_split_keeps_every_share_when_a_pane_leaves_it() {
    let ms = Moonship::new();
    let [a, b, c, d, e, f]: [String; 6] = std::array::from_fn(|_| ms.open(&["sleep", "600"]));
    ms.ok(&["join", &b, &a, "right"]);
    ms.ok(&["join", &e, &a, "left"]);
    ms.ok(&["join", &d, &b, "down"]);
    ms.ok(&["join", &c, &b, "right"]);
    ms.ok(&["join", &f, &c, "right"]);
    assert_eq!(ms.ok(&["layout"]), format!("split row({e}:1,{a}:1,column(row({b}:2,{c}:1,{f}:1):1,{d}:1):2)\n"));
    // Without D, B, C and F are a row inside a row: one row, each keeping
    // its width, E and A a quarter each, B another, C and F an eighth.
    ms.ok(&["tab", &d]);
    assert_eq!(ms.ok(&["layout"]), format!("split row({e}:2,{a}:2,{b}:2,{c}:1,{f}:1)\ntab {d}\n"));
}

#[test]
fn a_keeper_reads_the_state_every_earlier_version_hands_down() {
    let ms = Moonship::new();
    let check = |body: Vec<u8>| -> bool {
        let state = [(body.len() as u32).to_le_bytes().to_vec(), body].concat();
        let mut child =
            ms.command(&["keeper", "--check-handoff"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(&state).unwrap();
        child.wait().unwrap().success()
    };
    let n = |v: u32| v.to_le_bytes().to_vec();
    // No Core; one Terminal, its program exited, nothing in its buffers.
    let terminal = [n(1), n(123), n(7), n(80 << 16 | 24), n(1), n(0), n(0), 0u64.to_le_bytes().to_vec(), n(0), n(0)].concat();
    let told = |version: u32, listener: u32| [b"K".to_vec(), n(version), n(5), n(3), n(listener), n(0), n(0), n(0), n(1), terminal.clone()].concat();
    let head = |version: u32| told(version, 4);
    // Version 2 adds the closed Terminals' programs still to collect, and
    // the layout.
    let since_2 = [n(1), n(456), n(2), n(3), b"abc".to_vec()].concat();
    // Version 3 adds the process groups hung up, each with the time it has
    // left.
    let since_3 = [n(1), n(789), n(500)].concat();
    assert!(check(head(1)));
    assert!(check([head(2), since_2.clone()].concat()));
    assert!(check([head(3), since_2.clone(), since_3.clone()].concat()));
    assert!(!check(head(2)));
    assert!(!check([head(1), since_2.clone()].concat()));
    assert!(!check([head(3), since_2.clone()].concat()));
    // Version 4 hands on no socket: its Core has made one of its own since.
    assert!(check([told(4, u32::MAX), since_2.clone(), since_3.clone()].concat()));
    assert!(!check([head(5), since_2.clone(), since_3.clone()].concat()));
    assert!(!check([head(2), since_2.clone(), vec![0]].concat()));
    assert!(!check([head(3), since_2, since_3, vec![0]].concat()));
}

#[test]
fn closing_hangs_up_the_whole_program_even_a_stopped_one() {
    let ms = Moonship::new();
    let dir = ms.dir.join("hangup");
    std::fs::create_dir_all(&dir).unwrap();
    let d = dir.display();
    // A shell that lingers after the hangup, with a child of its group that
    // only a hangup of the whole group reaches meanwhile.
    let shell = ms.open(&["sh", "-c", &format!("trap : HUP; sleep 600 & echo $! > '{d}/child'; echo ready; wait; sleep 10")]);
    // A program that saves its work when hung up, stopped as a job is with
    // Ctrl-Z when its Terminal closes: it must be let go on to save it.
    let saver = format!("trap 'echo > \"{d}/saved\"; exit 3' HUP; echo $$ > '{d}/stopped'; echo ready; while :; do sleep 0.05; done");
    let stopped = ms.open(&["sh", "-c", &saver]);
    for id in [&shell, &stopped] {
        ms.wait_for_screen(id, |rows| rows.contains(&"ready"));
    }
    let pid = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap().trim().to_owned();
    assert!(Command::new("kill").args(["-STOP", &pid("stopped")]).status().unwrap().success());
    ms.ok(&["close", &shell]);
    ms.ok(&["close", &stopped]);
    wait_until_collected(&pid("child"));
    wait_until_collected(&pid("stopped"));
    assert!(dir.join("saved").exists());
}

/// Waits until `moonship layout` says what `wanted` looks for.
// A new tab is visible before the App receives Opened and asks for focus.
// Wait for both before using the focused Terminal's number.
fn newly_focused(ms: &Moonship, count: usize) -> String {
    let layout = wait_for_layout(ms, |layout| {
        let tabs: Vec<_> = layout.lines().filter_map(|line| line.strip_prefix("tab ")).collect();
        tabs.len() == count && layout.lines().last().and_then(|s| s.strip_prefix("focus ")) == tabs.last().copied()
    });
    layout.lines().last().unwrap().strip_prefix("focus ").unwrap().to_owned()
}

fn wait_for_layout(ms: &Moonship, wanted: impl Fn(&str) -> bool) -> String {
    let deadline = patience();
    loop {
        let layout = ms.ok(&["layout"]);
        if wanted(&layout) {
            return layout;
        }
        assert!(Instant::now() < deadline, "the layout never showed it:\n{layout}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn an_agent_that_needs_you_waits_in_the_attention_strip_until_you_look() {
    let ms = Moonship::new();
    let script = r"printf '\033]7501;state=working:app=test-agent\033\\'; read x;
        printf '\033]7501;state=blocked:kind=permission\033\\'; read x;
        printf '\033]7501;state=working\033\\'; read x;
        printf '\033]7501;state=done\033\\'; read x";
    let agent = ms.open(&["sh", "-c", script]);
    let other = ms.open(&["sleep", "600"]);
    let status = |wanted: &str| {
        let deadline = patience();
        while !ms.ok(&["status"]).contains(&format!("{agent}\t{wanted}\t")) {
            assert!(Instant::now() < deadline, "never {wanted}: {}", ms.ok(&["status"]));
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    status("working");
    assert!(!ms.ok(&["layout"]).contains("unseen"));
    // Blocked, it waits for you there.
    ms.ok(&["write", &agent, "\r"]);
    status("blocked");
    wait_for_layout(&ms, |l| l.contains(&format!("unseen {agent}\n")));
    // You look: it leaves.
    ms.ok(&["focus", &agent]);
    assert_eq!(ms.ok(&["layout"]), format!("tab {agent}\ntab {other}\nfocus {agent}\n"));
    // Working, it needs nothing; Done, it waits again, also once its
    // program has exited.
    ms.ok(&["write", &agent, "\r"]);
    status("working");
    assert!(!ms.ok(&["layout"]).contains("unseen"));
    ms.ok(&["write", &agent, "\r"]);
    status("done");
    wait_for_layout(&ms, |l| l.contains(&format!("unseen {agent}\n")));
    ms.ok(&["focus", &other]);
    ms.ok(&["write", &agent, "\r"]);
    ms.ok(&["wait", &agent]);
    assert_eq!(ms.ok(&["layout"]), format!("tab {agent}\ntab {other}\nunseen {agent}\nfocus {other}\n"));
    ms.ok(&["focus", &agent]);
    assert_eq!(ms.ok(&["layout"]), format!("tab {agent}\ntab {other}\nfocus {agent}\n"));
    // One Blocked whose program exits needs nothing any more.
    let script = r"printf '\033]7501;state=blocked:kind=question:app=test-agent\033\\'; read x";
    let gone = ms.open(&["sh", "-c", script]);
    wait_for_layout(&ms, |l| l.contains(&format!("unseen {gone}\n")));
    ms.ok(&["write", &gone, "\r"]);
    ms.ok(&["wait", &gone]);
    wait_for_layout(&ms, |l| !l.contains("unseen"));
    assert!(!ms.run(&["focus", "99"]).status.success());
}

/// A phone has a chat open as its answer comes, while the person types in
/// another tab of the window: the answer is new no more, its notification is
/// read, and the window stays where the keys go.
#[test]
fn an_answer_read_on_a_phone_is_new_no_more_and_no_window_goes_there() {
    let ms = Moonship::new();
    let script = r"printf '\033]7501;state=working:app=test-agent\033\\'; read x; printf '\033]7501;state=done\033\\'; read x";
    let (agent, other) = (ms.open(&["sh", "-c", script]), ms.open(&["sleep", "600"]));
    ms.ok(&["focus", &other]);
    ms.ok(&["write", &agent, "\r"]);
    wait_for_layout(&ms, |l| *l == format!("tab {agent}\ntab {other}\nunseen {agent}\nfocus {other}\n"));
    let unread = || ms.ok(&["list", "notifications", "--json"]).contains(r#""unread":1"#);
    let deadline = patience();
    while !unread() {
        assert!(Instant::now() < deadline, "no notification: {}", ms.ok(&["list", "notifications", "--json"]));
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(ms.ok(&["list", "seen", &agent]).trim_end(), r#"{"done":true}"#);
    assert_eq!(ms.ok(&["layout"]), format!("tab {agent}\ntab {other}\nfocus {other}\n"));
    assert!(!unread(), "{}", ms.ok(&["list", "notifications", "--json"]));
    // Told again there is nothing left to do, and of no Terminal it says so.
    assert_eq!(ms.ok(&["list", "seen", &agent]).trim_end(), r#"{"done":false}"#);
    assert!(!ms.run(&["list", "seen", "99"]).status.success());
}

/// Claude Code goes on saying that it works while a command runs that it left
/// in the background, and it does: it waits for a build or a test and goes on
/// once that ends. It is done, and rings, as all of it is over, and not before.
#[test]
fn an_agent_that_waits_for_a_command_it_left_running_works_until_that_ends() {
    let ms = Moonship::new();
    let road = ms.dir.join("road");
    assert!(Command::new("mkfifo").arg(&road).status().unwrap().success());
    let script = format!(r"while read -r state; do printf '\033]7501;state=%s\033\\' $state; done < '{}'", road.display());
    let (agent, other) = (ms.open(&["sh", "-c", &script]), ms.open(&["sleep", "600"]));
    ms.ok(&["focus", &other]);
    let mut road = std::fs::File::create(&road).unwrap();
    let mut tells = |state: &str, status: &str, says: &str| {
        writeln!(road, "{state}").unwrap();
        row_says(&ms, &agent, status, says);
    };
    let rang = || ms.ok(&["list", "notifications", "--json"]).matches("Claude Code finished").count();
    let unseen = || ms.ok(&["layout"]).contains(&format!("unseen {agent}\n"));
    let left = |words: &str| format!("working:app=claude-code:msg={}", base64(words.as_bytes()));
    tells("working:app=claude-code", "working", "");
    for words in ["2 shells still running", "1 shell still running", "1 shell, 1 monitor still running"] {
        tells(&left(words), "working", words);
        std::thread::sleep(Duration::from_millis(900));
        row_says(&ms, &agent, "working", words);
        assert!(rang() == 0 && !unseen());
        // One of them ended, and it goes on.
        tells("working:app=claude-code", "working", "");
    }
    // What it waited for is over, and what it says to that: it is done.
    tells("done:app=claude-code", "done", "");
    let deadline = patience();
    while rang() != 1 || !unseen() {
        assert!(Instant::now() < deadline, "{}", ms.ok(&["list", "notifications", "--json"]));
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A server that it left running is waited for by nobody: its turn is over as
/// soon as nothing else goes on, also where the server listens a moment later,
/// and rings once.
#[test]
fn an_agent_that_left_only_a_server_running_is_done() {
    let ms = Moonship::new();
    let (road, go) = (ms.dir.join("road"), ms.dir.join("go"));
    assert!(Command::new("mkfifo").arg(&road).status().unwrap().success());
    // As Claude Code begins one: in a shell with a session of its own.
    let (serves, begins) = (ms.dir.join("serves.pl"), ms.dir.join("begins.pl"));
    let listens = format!("use IO::Socket::INET; sleep 1 until -e '{}'; my $s = IO::Socket::INET->new(Listen => 1, LocalAddr => '127.0.0.1') or die; sleep 600;", go.display());
    std::fs::write(&serves, listens).unwrap();
    std::fs::write(&begins, format!("use POSIX; setsid(); exec 'sh', '-c', \"perl '{}'; :\";", serves.display())).unwrap();
    let script = format!(r"perl '{}' & while read -r state; do printf '\033]7501;state=%s\033\\' $state; done < '{}'; kill $!", begins.display(), road.display());
    let (agent, other) = (ms.open(&["sh", "-c", &script]), ms.open(&["sleep", "600"]));
    ms.ok(&["focus", &other]);
    let mut road = std::fs::File::create(&road).unwrap();
    let mut tells = |state: &str, status: &str, says: &str| {
        writeln!(road, "{state}").unwrap();
        row_says(&ms, &agent, status, says);
    };
    let rang = || ms.ok(&["list", "notifications", "--json"]).matches("Claude Code finished").count();
    let left = |words: &str| format!("working:app=claude-code:msg={}", base64(words.as_bytes()));
    let one = "1 shell still running";
    tells("working:app=claude-code", "working", "");
    tells(&left(one), "working", one);
    std::fs::write(&go, "").unwrap();
    row_says(&ms, &agent, "done", one);
    // A build beside it is waited for.
    tells("working:app=claude-code", "working", "");
    tells(&left("2 shells still running"), "working", "2 shells still running");
    tells("working:app=claude-code", "working", "");
    tells(&left(one), "done", one);
    assert!(rang() >= 1);
}

/// So is one whose shell became the server, as with `exec npx vite`: for hours
/// the agent stood there as one at work (owner, 2026-12-29). A browser that a
/// server of tools began in a session of its own is no command of the agent's.
#[test]
fn a_server_that_took_the_place_of_its_shell_is_one_and_the_browser_of_a_tool_is_none() {
    let ms = Moonship::new();
    let (road, go, program) = (ms.dir.join("road"), ms.dir.join("go"), ms.dir.join("agent.pl"));
    assert!(Command::new("mkfifo").arg(&road).status().unwrap().success());
    let script = r#"use POSIX; use IO::Socket::INET;
my ($road, $go) = @ARGV;
sub stays { my $above = getppid(); select undef, undef, undef, 0.2 while getppid() == $above; exit }
sub listens { my $s = IO::Socket::INET->new(Listen => 1, LocalAddr => '127.0.0.1') or die; stays() }
unless (fork) { unless (fork) { setsid(); listens() } stays() }
unless (fork) { setsid(); select undef, undef, undef, 0.1 until -e $go; listens() }
$| = 1; open my $in, '<', $road or die; while (<$in>) { chomp; print "\e]7501;state=$_\e\\" }"#;
    std::fs::write(&program, script).unwrap();
    let words = [&program, &road, &go].map(|path| path.to_str().unwrap().to_owned());
    let (agent, other) = (ms.open(&["perl", &words[0], &words[1], &words[2]]), ms.open(&["sleep", "600"]));
    ms.ok(&["focus", &other]);
    let mut road = std::fs::File::create(&road).unwrap();
    let one = "1 shell still running";
    writeln!(road, "working:app=claude-code:msg={}", base64(one.as_bytes())).unwrap();
    row_says(&ms, &agent, "working", one);
    // It was looked at once by now, with the browser there.
    std::thread::sleep(Duration::from_millis(1100));
    row_says(&ms, &agent, "working", one);
    std::fs::write(&go, "").unwrap();
    row_says(&ms, &agent, "done", one);
}

fn row_says(ms: &Moonship, agent: &str, status: &str, says: &str) {
    let deadline = patience();
    let row = format!("{agent}\t{status}\t-\tclaude-code\t{says}");
    while !ms.ok(&["status"]).lines().any(|line| line.trim_end() == row.trim_end()) {
        assert!(Instant::now() < deadline, "not {row:?}: {:?}", ms.ok(&["status"]));
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A window tells of the agent in front that its answer was seen as it came.
/// Another Terminal was asked for by then, and a check failed: that one keeps
/// the front, and the check is as new as it was.
#[test]
fn an_answer_seen_in_a_window_takes_no_front_and_reads_nothing_else() {
    let ms = Moonship::new();
    let script = r"printf '\033]7501;state=working:app=test-agent\033\\'; read x; printf '\033]7501;state=done\033\\'; read x";
    let (agent, other) = (ms.open(&["sh", "-c", script]), ms.open(&["sleep", "600"]));
    ms.ok(&["focus", &agent]);
    ms.ok(&["list", "notify", "checks", "Checks failed", "", "", &agent]);
    ms.ok(&["write", &agent, "\r"]);
    let unread = |count: usize| ms.ok(&["list", "notifications", "--json"]).contains(&format!(r#""unread":{count}"#));
    let until = |what: &str, done: &dyn Fn() -> bool| {
        let deadline = patience();
        while !done() {
            assert!(Instant::now() < deadline, "{what}: {}", ms.ok(&["list", "notifications", "--json"]));
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    until("the answer and the check are new", &|| unread(2));
    ms.ok(&["focus", &other]);
    assert_eq!(ms.ok(&["list", "seen", &agent, "alone"]).trim_end(), r#"{"done":true}"#);
    assert_eq!(ms.ok(&["layout"]), format!("tab {agent}\ntab {other}\nfocus {other}\n"));
    until("the check alone is new", &|| unread(1));
    assert_eq!(ms.ok(&["list", "seen", &agent, "alone"]).trim_end(), r#"{"done":false}"#);
    for wrong in [&["list", "seen", "99", "alone"][..], &["list", "seen", &agent, "together"]] {
        assert!(!ms.run(wrong).status.success(), "{wrong:?}");
    }
}

/// A window that had the front closed, and nobody is at the one that has its
/// Terminals now. The front goes on to what that one shows, where all is as
/// new as it was until somebody comes; one asked for meanwhile keeps it.
#[test]
fn a_front_that_is_handed_on_reads_nothing_until_somebody_comes_there() {
    // A program asks for it, or its window says that somebody looks at it.
    for looked in [false, true] {
        let ms = Moonship::new();
        let script = r"printf '\033]7501;state=working:app=test-agent\033\\'; read x; printf '\033]7501;state=done\033\\'; read x";
        let (agent, other) = (ms.open(&["sh", "-c", script]), ms.open(&["sleep", "600"]));
        ms.ok(&["focus", &other]);
        ms.ok(&["list", "notify", "checks", "Checks failed", "", "", &agent]);
        ms.ok(&["write", &agent, "\r"]);
        let unread = |count: usize| {
            let deadline = patience();
            while !ms.ok(&["list", "notifications", "--json"]).contains(&format!(r#""unread":{count}"#)) {
                assert!(Instant::now() < deadline, "{count}: {}", ms.ok(&["list", "notifications", "--json"]));
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        unread(2);
        let hands = |id: &str, was: &str| ms.ok(&["list", "front", id, "for", was]).trim_end().to_owned();
        let looks = |id: &str, was: &str| ms.ok(&["list", "front", id, "for", was, "looked"]).trim_end().to_owned();
        assert_eq!(hands(&agent, &other), r#"{"done":true}"#);
        assert_eq!(ms.ok(&["layout"]), format!("tab {agent}\ntab {other}\nunseen {agent}\nfocus {agent}\n"));
        unread(2);
        assert_eq!((hands(&other, &other), looks(&other, &other)), (r#"{"done":false}"#.into(), r#"{"done":false}"#.into()));
        assert_eq!(ms.ok(&["layout"]), format!("tab {agent}\ntab {other}\nunseen {agent}\nfocus {agent}\n"));
        if looked {
            assert_eq!(looks(&agent, &agent), r#"{"done":true}"#);
        } else {
            ms.ok(&["focus", &agent]);
        }
        assert_eq!(ms.ok(&["layout"]), format!("tab {agent}\ntab {other}\nfocus {agent}\n"));
        unread(0);
        for wrong in [&["list", "front", "99", "for", &agent][..], &["list", "front", &other, "of", &agent], &["list", "front", &other, "for", &agent, "seen"]] {
            assert!(!ms.run(wrong).status.success(), "{wrong:?}");
        }
    }
}

#[test]
fn closing_the_terminal_you_look_at_shows_its_neighbor() {
    let ms = Moonship::new();
    let [a, b, c, d, e]: [String; 5] = std::array::from_fn(|_| ms.open(&["sleep", "600"]));
    ms.ok(&["join", &c, &b, "right"]);
    ms.ok(&["join", &e, &c, "right"]);
    let focus = || ms.ok(&["layout"]).lines().find_map(|l| l.strip_prefix("focus ").map(str::to_owned));
    // The next Pane of its Split, or else the one before.
    ms.ok(&["focus", &c]);
    ms.ok(&["close", &c]);
    assert_eq!(focus(), Some(e.clone()));
    ms.ok(&["close", &e]);
    assert_eq!(focus(), Some(b.clone()));
    // A Tab: the next Terminal of the Sidebar, or else the one before.
    ms.ok(&["focus", &d]);
    ms.ok(&["close", &d]);
    assert_eq!(focus(), Some(b.clone()));
    ms.ok(&["focus", &a]);
    ms.ok(&["close", &a]);
    assert_eq!(focus(), Some(b.clone()));
    // Another Terminal closing leaves it be; the last one, nothing.
    let f = ms.open(&["sleep", "600"]);
    ms.ok(&["close", &f]);
    assert_eq!(focus(), Some(b.clone()));
    ms.ok(&["close", &b]);
    assert_eq!(ms.ok(&["layout"]), "");
}

impl Moonship {
    /// Kills the Core as a crash would and waits for the one its Keeper
    /// starts in its place.
    /// Ends everything as logging out does, all told to stop at once: the
    /// Keeper, the Core and every program in a Terminal. Then empties what
    /// a boot empties.
    fn reboot(&self) {
        self.end_programs();
        std::fs::remove_dir_all(self.dir.join("run")).unwrap();
    }

    /// Ends the Keeper and all it started, as the system does with every
    /// program where the computer goes down. Held for a moment, it begins no
    /// other Core that nobody here would know of.
    fn end_programs(&self) {
        let keeper = std::fs::read_to_string(self.dir.join("run/keeper.pid")).unwrap().trim().to_owned();
        let signal = |signal: &str, pids: &[&str]| _ = Command::new("kill").arg(signal).args(pids).status();
        signal("-STOP", &[&keeper]);
        let children = Command::new("pgrep").args(["-P", &keeper]).output().unwrap();
        let children = String::from_utf8(children.stdout).unwrap();
        let mut all: Vec<&str> = children.split_whitespace().collect();
        all.push(&keeper);
        signal("-TERM", &all);
        signal("-CONT", &[&keeper]);
        let deadline = patience();
        while all.iter().any(|pid| Command::new("kill").args(["-0", pid]).stderr(Stdio::null()).status().unwrap().success()) {
            assert!(Instant::now() < deadline, "still running after a reboot: {all:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn crash_core(&self) {
        let crashed = self.core_pid();
        assert!(Command::new("kill").args(["-9", crashed.trim()]).status().unwrap().success());
        // As long as a debug build may take to rebuild the largest screens.
        let deadline = patience();
        while self.core_pid() == crashed {
            assert!(Instant::now() < deadline, "no new Core");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

#[test]
fn the_layout_outlives_crashes_of_the_core_and_every_handoff() {
    let ms = Moonship::new();
    let [a, b, c]: [String; 3] = std::array::from_fn(|_| ms.open(&["sleep", "600"]));
    let blocked = r"printf '\033]7501;state=blocked:kind=permission:app=test-agent\033\\'; read x";
    let [looked_at, not_yet] = [ms.open(&["sh", "-c", blocked]), ms.open(&["sh", "-c", blocked])];
    let agent = open_agent(&ms);
    let helper = open_helper(&ms, &agent);
    ms.ok(&["join", &b, &a, "down"]);
    ms.ok(&["join", &c, &b, "right"]);
    ms.ok(&["pin", &c]);
    ms.ok(&["move", &not_yet, "1"]);
    wait_for_layout(&ms, |l| l.contains(&format!("unseen {looked_at} {not_yet}\n")));
    ms.ok(&["focus", &looked_at]);
    let layout = ms.ok(&["layout"]);
    assert_eq!(
        layout,
        format!(
            "split column({a}:1,row({b}:1,{c}:1):1)\ntab {not_yet}\ntab {looked_at}\ntab {agent}\n\
             pinned {c}\nunseen {not_yet}\nhelper {helper} {agent}\nfocus {looked_at}\n"
        )
    );
    // The rebuilt screens report Blocked again: still, only the one never
    // looked at waits in the Attention strip.
    ms.crash_core();
    assert_eq!(ms.ok(&["layout"]), layout);
    ms.install_update();
    ms.ok(&["handoff"]);
    assert_eq!(ms.ok(&["layout"]), layout);
    ms.crash_core();
    assert_eq!(ms.ok(&["layout"]), layout);
    // What changes after a crash is kept as well.
    ms.ok(&["close", &a]);
    ms.ok(&["tab", &b]);
    let d = ms.open(&["sleep", "600"]);
    let layout = ms.ok(&["layout"]);
    assert_eq!(
        layout,
        format!(
            "tab {c}\ntab {b}\ntab {not_yet}\ntab {looked_at}\ntab {agent}\ntab {d}\n\
             pinned {c}\nunseen {not_yet}\nhelper {helper} {agent}\nfocus {looked_at}\n"
        )
    );
    ms.crash_core();
    assert_eq!(ms.ok(&["layout"]), layout);
    // A Helper opened just before a crash comes back a Helper.
    let late = open_helper(&ms, &agent);
    ms.crash_core();
    assert!(ms.ok(&["layout"]).contains(&format!("helper {helper} {agent}\n")));
    assert!(ms.ok(&["layout"]).contains(&format!("helper {late} {agent}\n")));
}

#[test]
fn an_agent_that_needs_you_again_after_you_looked_waits_again_after_a_crash() {
    let ms = Moonship::new();
    let script = r"printf '\033]7501;state=blocked:kind=permission:app=test-agent\033\\'; read x;
        printf '\033]7501;state=working\033\\'; read x;
        printf '\033]7501;state=blocked:kind=permission\033\\'; read x";
    let agent = ms.open(&["sh", "-c", script]);
    wait_for_layout(&ms, |l| l.contains(&format!("unseen {agent}\n")));
    ms.ok(&["focus", &agent]);
    ms.ok(&["write", &agent, "\r"]);
    wait_for_layout(&ms, |l| l.contains(&format!("unseen {agent}\n")) || ms.ok(&["status"]).contains("\tworking\t"));
    ms.ok(&["write", &agent, "\r"]);
    wait_for_layout(&ms, |l| l.contains(&format!("unseen {agent}\n")));
    ms.crash_core();
    assert!(ms.ok(&["layout"]).contains(&format!("unseen {agent}\n")));
}

#[test]
fn an_agent_that_came_to_need_you_while_no_core_ran_waits_in_the_attention_strip() {
    let ms = Moonship::new();
    let trigger = ms.dir.join("block-now");
    let script = format!(
        r"printf '\033]7501;state=working:app=test-agent\033\\'; while [ ! -e '{}' ]; do sleep 0.01; done;
          printf '\033]7501;state=blocked:kind=question\033\\'; read x",
        trigger.display()
    );
    let agent = ms.open(&["sh", "-c", &script]);
    let deadline = patience();
    while !ms.ok(&["status"]).contains("\tworking\t") {
        assert!(Instant::now() < deadline, "the Agent never reported");
        std::thread::sleep(Duration::from_millis(10));
    }
    // The Core stops; the Agent reports Blocked, which only the Keeper
    // reads; and the Core dies.
    let stopped = ms.core_pid();
    assert!(Command::new("kill").args(["-STOP", stopped.trim()]).status().unwrap().success());
    std::fs::write(&trigger, "").unwrap();
    std::thread::sleep(Duration::from_millis(300));
    ms.crash_core();
    wait_for_layout(&ms, |l| l.contains(&format!("unseen {agent}\n")));
}

#[test]
fn the_layout_outlives_a_core_that_could_not_follow_its_keeper() {
    let ms = Moonship::new();
    let [a, b]: [String; 2] = std::array::from_fn(|_| ms.open(&["sleep", "600"]));
    ms.ok(&["join", &b, &a, "right"]);
    ms.ok(&["pin", &a]);
    let layout = ms.ok(&["layout"]);
    // The next version's Core cannot start from the state it is handed:
    // its Keeper, which handed off first, starts one afresh.
    let real = ms.dir.join("moonship.real");
    program::place(&real, 1);
    let wrapper =
        format!("#!/bin/sh\nif [ \"$1\" = core ] && [ -n \"$MOONSHIP_HANDOFF\" ]; then exit 1; fi\nexec '{}' \"$@\"\n", real.display());
    ms.install(wrapper.as_bytes());
    let before = ms.core_pid();
    let handoff = ms.run(&["handoff"]);
    assert!(!handoff.status.success());
    let deadline = patience();
    while ms.core_pid() == before {
        assert!(Instant::now() < deadline, "no new Core: {}", String::from_utf8_lossy(&handoff.stderr));
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(ms.ok(&["layout"]), layout);
}

#[test]
fn a_core_reads_the_state_every_earlier_version_hands_down() {
    let ms = Moonship::new();
    let check = |body: Vec<u8>| -> bool {
        let state = [(body.len() as u32).to_le_bytes().to_vec(), body].concat();
        let mut child =
            ms.command(&["core", "--check-handoff"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(&state).unwrap();
        child.wait().unwrap().success()
    };
    let n = |v: u32| v.to_le_bytes().to_vec();
    let q = |v: u64| v.to_le_bytes().to_vec();
    let bytes = |b: &[u8]| [n(b.len() as u32), b.to_vec()].concat();
    // One Terminal, watched from descriptor 9, and that one client; each
    // version adds fields to them, and version 4 the layout at the end.
    let state = |version: u32, tail: &[u8]| {
        let mut terminal = [n(1), n(123), n(80 << 16 | 24), n(0), n(0), n(1), n(9), n(0)].concat();
        if version >= 2 {
            terminal.extend([n(0), n(0)].concat()); // viewers, those of them behind
        }
        terminal.extend([q(5), q(0), bytes(b"hello")].concat());
        if version >= 3 {
            terminal.extend(q(0)); // the number of the history's first row
        }
        let mut client = [n(9), bytes(b""), bytes(b"")].concat();
        if version >= 2 {
            client.extend(q(0)); // bytes of screens owed
        }
        let head = [b"H".to_vec(), n(version), n(2), n(3), n(4), bytes(b""), bytes(b""), n(u32::MAX)].concat();
        [head, n(1), terminal, n(1), client, tail.to_vec()].concat()
    };
    let layout = bytes(b"any bytes: a layout the Core cannot read is none");
    for version in 1..=3 {
        assert!(check(state(version, b"")), "version {version}");
        assert!(!check(state(version, &layout)), "version {version} with a layout");
    }
    assert!(check(state(4, &layout)));
    assert!(!check(state(4, b"")));
    assert!(!check(state(5, &layout)));
}

/// The version before layouts, built once into the target directory.
const PREVIOUS: &str = "fda0a7a";

/// The version before the size of cells: its Core reads no `cell` with a
/// resize.
const BEFORE_CELLS: &str = "90b8f69";

/// The version before a window's colors: its Core reads the size of cells
/// with a resize, and refuses one that tells colors too.
const BEFORE_COLORS: &str = "95a4bb7";

/// The version before Find: its Core refuses the request as malformed.
const BEFORE_FIND: &str = "11ea6fe";

/// The version before Panes opened beside a Terminal.
const BEFORE_BESIDE: &str = "1e76917";

/// The version before Select All: its Core cannot tell a Terminal's text.
const BEFORE_TEXT: &str = "fda297c";

/// The version before Find counted its matches: its Core refuses a Find
/// that asks for a count, and its App asks for none.
const BEFORE_FIND_COUNT: &str = "ed74f12";

/// The version before names and Balance: its Core refuses Rename and
/// Balance as malformed, keeps layouts of version 7, and tells Facts
/// without a name.
const BEFORE_NAMES: &str = "50fd16a";

/// The last Core before copy mode.
const BEFORE_COPY_MODE: &str = "b70c23b";

/// The previous version's binary, built from the repository's history the
/// first time it is asked for.
fn previous_version() -> PathBuf {
    version_at(PREVIOUS)
}

/// The binary of the version at `commit`, built from the repository's
/// history the first time it is asked for.
fn version_at(commit: &str) -> PathBuf {
    // Two tests can unpack the same revision, and different revisions
    // share one build target. Take the binary before the next build starts.
    static BUILD: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _building = BUILD.lock().unwrap();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let dir = root.join("target/previous");
    let binary = dir.join(format!("moonship-{commit}"));
    if binary.exists() {
        return binary;
    }
    let source = dir.join(format!("source-{commit}"));
    std::fs::create_dir_all(&source).unwrap();
    let archive = Command::new("git").args(["archive", commit]).current_dir(&root).output().unwrap();
    assert!(archive.status.success(), "git archive {commit} failed");
    // Its files made now, not when the commit was: cargo, building every
    // version into one target, takes what a later version built of a crate
    // for this version's own while the crate's files look older than it.
    let mut tar = Command::new("tar").args(["-x", "-m", "-C"]).arg(&source).stdin(Stdio::piped()).spawn().unwrap();
    tar.stdin.take().unwrap().write_all(&archive.stdout).unwrap();
    assert!(tar.wait().unwrap().success());
    let target = dir.join("target");
    let built = Command::new("cargo")
        .args(["build", "--release", "-q", "-p", "moonship", "--target-dir"])
        .arg(&target)
        .current_dir(&source)
        .status()
        .unwrap();
    assert!(built.success(), "the previous version did not build");
    std::fs::copy(target.join("release/moonship"), &binary).unwrap();
    binary
}

#[test]
#[ignore = "builds the previous version the first time: cargo test --test e2e -- --ignored previous_version"]
fn names_and_balance_stay_compatible_both_ways_with_before_names_previous_version() {
    let ms = Moonship::new();
    let old = version_at(BEFORE_NAMES);
    ms.install(&std::fs::read(&old).unwrap());
    let a = ms.open(&["sh", "-c", r"printf '\033]0;first\007'; exec cat"]);
    let b = ms.open(&["sleep", "600"]);
    ms.ok(&["join", &b, &a, "right"]);
    ms.ok(&["pin", &a]);
    // This version's commands, an older Core: told what to do about it,
    // and nothing changes.
    let layout = ms.ok(&["layout"]);
    for (args, what) in [(["rename", &a, "api"].as_slice(), "rename a Terminal"), (["balance", &a].as_slice(), "balance a Split")] {
        let out = ms.build_command(args).output().unwrap();
        assert!(!out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stderr), format!("moonship: the Core is an older version, which cannot {what}: run moonship handoff first\n"));
    }
    assert!(facts_line(&ms, &a).starts_with(&format!("terminal {a}\tfirst\t")));
    assert_eq!(ms.ok(&["layout"]), layout);
    // Handed off, this version reads the layout the older Core kept, and
    // names.
    ms.install_update();
    ms.ok(&["handoff"]);
    assert_eq!(ms.ok(&["layout"]), layout);
    ms.ok(&["rename", &a, "api"]);
    assert!(facts_line(&ms, &a).starts_with(&format!("terminal {a}\tapi\t")));
    // The older command reads this Core's Facts, the name left unread.
    let mut child = ms.command_from(&old, &["sidebar"]).stdout(Stdio::piped()).spawn().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let prefix = format!("terminal {a}\t");
    let line = loop {
        let mut line = String::new();
        assert!(reader.read_line(&mut line).unwrap() > 0, "the older command stopped");
        if line.starts_with(&prefix) {
            break line;
        }
    };
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(line, format!("terminal {a}\tfirst\tsh\t-\t-\t-\t-\t\t0\n"));
    ms.crash_core();
    assert_eq!(ms.ok(&["layout"]), layout);
    assert!(facts_line(&ms, &a).starts_with(&format!("terminal {a}\tapi\t")));
}

#[test]
#[ignore = "builds the previous version the first time: cargo test --test e2e -- --ignored previous_version"]
fn the_previous_version_hands_off_to_this_one() {
    let ms = Moonship::new();
    ms.install(&std::fs::read(previous_version()).unwrap());
    let a = ms.open(&["cat"]);
    let b = ms.open(&["sleep", "600"]);
    ms.ok(&["write", &a, "before\r"]);
    ms.wait_for_screen(&a, |rows| rows.contains(&"before"));
    ms.install_update();
    ms.ok(&["handoff"]);
    // It kept no layout: every Terminal is a Tab, in order.
    assert_eq!(ms.ok(&["layout"]), format!("tab {a}\ntab {b}\n"));
    ms.ok(&["join", &b, &a, "right"]);
    ms.ok(&["write", &a, "after\r"]);
    ms.wait_for_screen(&a, |rows| rows.contains(&"after"));
    ms.crash_core();
    assert_eq!(ms.ok(&["layout"]), format!("split row({a}:1,{b}:1)\n"));
    ms.ok(&["close", &b]);
    assert_eq!(ms.ok(&["layout"]), format!("tab {a}\n"));
}

#[test]
#[ignore = "builds the previous version the first time: cargo test --test e2e -- --ignored previous_version"]
fn an_agent_run_from_a_shell_ends_under_the_previous_versions_keeper() {
    let ms = Moonship::new();
    ms.install(&std::fs::read(previous_version()).unwrap());
    let shell = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&shell, |rows| rows.iter().any(|row| row.ends_with('$')));
    ms.install_update();
    // The Core crashes: its Keeper, still the previous version, starts
    // this one, which keeps the layout to itself.
    ms.crash_core();
    // An Agent that echoes nothing runs in front when this Core crashes in
    // turn, and what it kept with it: the next sees what runs in front.
    ms.ok(&["write", &shell, "sh -c \"stty -echo; printf '\\033]7501;state=working:app=test-agent\\033\\\\\\\\'; read x\"\r"]);
    wait_for_status(&ms, &shell, "working");
    ms.crash_core();
    ms.ok(&["write", &shell, "\r"]);
    wait_until_status_is(&ms, "");
}

#[test]
#[ignore = "builds the previous version the first time: cargo test --test e2e -- --ignored previous_version"]
fn this_app_resizes_and_types_in_a_terminal_of_the_previous_versions_core() {
    let ms = Moonship::new();
    // The version before runs Moonship: its Core reads no size of cells,
    // which this App tells with each resize, until it is handed off.
    let old = version_at(BEFORE_CELLS);
    let opened = ms.command_from(&old, &["open", "--", "sh", "-c", "while read x; do stty size; done"]).output().unwrap();
    let a = String::from_utf8(opened.stdout).unwrap().trim().to_owned();
    let other = Moonship::new();
    let probe = other.open(&["sleep", "600"]);
    let (cw, ch) = Picture::render(&other, &probe, 80, 24).cell;
    let mut app = AppWindow::open_app(&ms);
    let [_, _, width, height] = app.describe_until(|d| d.find("pane", &a).is_some()).find("pane", &a).unwrap();
    let size = format!("{} {}", height / ch, width / cw);
    assert_ne!(size, "24 80");
    // It still resizes, and what is typed in it still reaches the program.
    let deadline = patience();
    loop {
        assert_eq!(app.ask("commit x"), "ok");
        assert_eq!(app.ask("key down 24 0 0d 0d 0d"), "ok");
        std::thread::sleep(Duration::from_millis(50));
        let screen = ms.ok(&["read", &a]);
        if screen.lines().rfind(|row| !row.is_empty()) == Some(size.as_str()) {
            break;
        }
        assert!(Instant::now() < deadline, "the program's size is not {size}: {screen}");
    }
    // An older Core sends the screen again on *every* Resize. Once
    // fitted, moving over this window must not keep asking for it.
    app.settles();
    let reads = |app: &mut AppWindow| {
        app.ask("stats")
            .split(' ')
            .nth(4)
            .unwrap()
            .parse::<u64>()
            .unwrap()
    };
    let before = reads(&mut app);
    for x in 400..408 {
        app.ask(&format!("mouse move 0 {x} 200"));
    }
    app.settles();
    assert_eq!(reads(&mut app), before);
}

#[test]
#[ignore = "builds the previous version the first time: cargo test --test e2e -- --ignored previous_version"]
fn this_app_tells_a_core_of_before_the_colors_the_size_of_its_cells_previous_version() {
    let ms = Moonship::new();
    // A Core of before the colors runs Moonship; its program waits to be
    // told its window's size in pixels, which the kernel gives as the Core
    // is told the size of cells, and shows it.
    let old = version_at(BEFORE_COLORS);
    let winsize = r#"perl -e 'do { select(undef, undef, undef, 0.02); ioctl(STDIN, 0x40087468, $s = "\0" x 8); @w = unpack("S4", $s) } until $w[2]; printf "winsize %d %d %d %d\r\n", @w'; exec sleep 600"#;
    #[cfg(target_os = "linux")]
    let winsize = winsize.replace("0x40087468", "0x5413");
    #[cfg(target_os = "linux")]
    let winsize = winsize.as_str();
    let opened = ms.command_from(&old, &["open", "--", "sh", "-c", winsize]).output().unwrap();
    let id = String::from_utf8(opened.stdout).unwrap().trim().to_owned();
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("pane", &id).is_some());
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.starts_with("winsize ")));
}

#[test]
#[ignore = "builds the previous version the first time: cargo test --test e2e -- --ignored previous_version"]
fn a_window_resizes_a_terminal_under_the_previous_versions_keeper() {
    let ms = Moonship::new();
    ms.install(&std::fs::read(previous_version()).unwrap());
    let a = ms.open(&["sh", "-c", "while read x; do stty size; done"]);
    let (cw, ch) = Picture::render(&ms, &a, 80, 24).cell;
    ms.install_update();
    ms.crash_core();
    // A window tells this Core the size of its cells too, which that
    // Keeper cannot read: it is told the size alone, and resizes.
    let mut app = AppWindow::open_app(&ms);
    let [_, _, width, height] = app.describe_until(|d| d.find("pane", &a).is_some()).find("pane", &a).unwrap();
    let size = format!("{} {}", height / ch, width / cw);
    assert_ne!(size, "24 80");
    let deadline = patience();
    loop {
        ms.ok(&["write", &a, "\r"]);
        std::thread::sleep(Duration::from_millis(50));
        let screen = ms.ok(&["read", &a]);
        if screen.lines().rfind(|row| !row.is_empty()) == Some(size.as_str()) {
            break;
        }
        assert!(Instant::now() < deadline, "the program's size is not {size}: {screen}");
    }
}

#[test]
#[ignore = "builds the previous version the first time: cargo test --test e2e -- --ignored previous_version"]
fn this_version_starts_under_the_previous_versions_keeper() {
    let ms = Moonship::new();
    ms.install(&std::fs::read(previous_version()).unwrap());
    let a = ms.open(&["cat"]);
    let b = ms.open(&["sleep", "600"]);
    ms.install_update();
    // The Core crashes: its Keeper, still the previous version, starts
    // this one, which keeps the layout to itself meanwhile.
    ms.crash_core();
    assert_eq!(ms.ok(&["layout"]), format!("tab {a}\ntab {b}\n"));
    ms.ok(&["join", &b, &a, "right"]);
    assert_eq!(ms.ok(&["layout"]), format!("split row({a}:1,{b}:1)\n"));
    ms.ok(&["write", &a, "still here\r"]);
    ms.wait_for_screen(&a, |rows| rows.contains(&"still here"));
    // That Keeper cannot close a Terminal: nothing is closed, and it says so.
    let out = ms.run(&["close", &b]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("moonship handoff"), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(ms.ok(&["layout"]), format!("split row({a}:1,{b}:1)\n"));
    // The Keeper follows when asked, and the layout with it.
    ms.ok(&["handoff"]);
    assert_eq!(ms.ok(&["layout"]), format!("split row({a}:1,{b}:1)\n"));
    ms.crash_core();
    assert_eq!(ms.ok(&["layout"]), format!("split row({a}:1,{b}:1)\n"));
    ms.ok(&["close", &b]);
    assert_eq!(ms.ok(&["layout"]), format!("tab {a}\n"));
}

#[test]
fn a_change_the_core_acknowledged_outlives_it_though_the_keeper_was_not_reading() {
    let ms = Moonship::new();
    let [a, b, c]: [String; 3] = std::array::from_fn(|_| ms.open(&["sleep", "600"]));
    let keeper = std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap();
    let signal = |name: &str, pid: &str| assert!(Command::new("kill").args([name, pid.trim()]).status().unwrap().success());
    // The Keeper reads nothing while the Core acknowledges two changes and
    // dies; it wakes to the Core's exit and to what the Core wrote last.
    signal("-STOP", &keeper);
    ms.ok(&["join", &b, &a, "right"]);
    ms.ok(&["close", &c]);
    let crashed = ms.core_pid();
    signal("-9", &crashed);
    signal("-CONT", &keeper);
    let deadline = patience();
    while ms.core_pid() == crashed {
        assert!(Instant::now() < deadline, "no new Core");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(ms.ok(&["layout"]), format!("split row({a}:1,{b}:1)\n"));
    assert!(!ms.run(&["read", &c]).status.success());
}

#[test]
fn a_row_moved_while_another_is_pinned_keeps_its_place_once_that_is_unpinned() {
    let ms = Moonship::new();
    let [a, b, c, d]: [String; 4] = std::array::from_fn(|_| ms.open(&["sleep", "600"]));
    ms.ok(&["pin", &d]);
    // Alone among the pinned, D has nowhere to move.
    ms.ok(&["move", &d, "3"]);
    assert_eq!(ms.ok(&["layout"]), format!("tab {d}\ntab {a}\ntab {b}\ntab {c}\npinned {d}\n"));
    // To the top, which a pinned row holds: the top of the rest.
    ms.ok(&["move", &c, "1"]);
    assert_eq!(ms.ok(&["layout"]), format!("tab {d}\ntab {c}\ntab {a}\ntab {b}\npinned {d}\n"));
    ms.ok(&["join", &a, &b, "right"]);
    ms.ok(&["tab", &a, "2"]);
    assert_eq!(ms.ok(&["layout"]), format!("tab {d}\ntab {a}\ntab {c}\ntab {b}\npinned {d}\n"));
    // Unpinned, D is where it was: last.
    ms.ok(&["unpin", &d]);
    assert_eq!(ms.ok(&["layout"]), format!("tab {a}\ntab {c}\ntab {b}\ntab {d}\n"));
    // A pinned row moves among the pinned.
    ms.ok(&["pin", &b]);
    ms.ok(&["pin", &d]);
    ms.ok(&["move", &d, "1"]);
    assert_eq!(ms.ok(&["layout"]), format!("tab {d}\ntab {b}\ntab {a}\ntab {c}\npinned {b} {d}\n"));
    ms.ok(&["unpin", &b]);
    ms.ok(&["unpin", &d]);
    assert_eq!(ms.ok(&["layout"]), format!("tab {a}\ntab {c}\ntab {d}\ntab {b}\n"));
}

/// `moonship sidebar`, its messages read as they come: each ends with an
/// empty line.
struct Follower {
    child: Child,
    messages: std::sync::mpsc::Receiver<String>,
}

impl Follower {
    fn next(&self) -> String {
        self.messages.recv_timeout(PATIENCE).expect("no message came")
    }

    /// The next one that is not `told` once more. A Core that begins looks at
    /// the agents of its computer, and its list of projects is another once
    /// it did: the Sidebar goes with it, and reads as before.
    fn next_but(&self, told: &str) -> String {
        loop {
            let message = self.next();
            if message != told {
                return message;
            }
        }
    }

    /// What comes within a while, if anything does.
    fn soon(&self) -> Option<String> {
        self.messages.recv_timeout(Duration::from_millis(300)).ok()
    }

    /// Nothing comes for a while.
    fn silent(&self) {
        assert_eq!(self.soon(), None, "a message came");
    }

    /// The same, but for `told` once more.
    fn silent_but(&self, told: &str) {
        while let Some(message) = self.soon() {
            assert_eq!(message, told, "a message came");
        }
    }

    fn signal(&self, name: &str) {
        assert!(Command::new("kill").args([name, &self.child.id().to_string()]).status().unwrap().success());
    }
}

impl Drop for Follower {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Moonship {
    fn follow(&self) -> Follower {
        let mut child = self.command(&["sidebar"]).stdout(Stdio::piped()).spawn().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (sender, messages) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut message = String::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 {
                    return;
                }
                if line == "\n" {
                    if sender.send(std::mem::take(&mut message)).is_err() {
                        return;
                    }
                } else {
                    message.push_str(&line);
                }
            }
        });
        Follower { child, messages }
    }
}

#[test]
fn the_sidebar_is_followed_as_it_changes() {
    let ms = Moonship::new();
    let script = r"printf '\033]0;first\007'; echo ready; read x; printf '\033]0;second\007'; read x; exit 3";
    let a = ms.open(&["sh", "-c", script]);
    let b = ms.open(&["sleep", "600"]);
    ms.wait_for_screen(&a, |rows| rows.contains(&"ready"));
    let sidebar = ms.follow();
    // First everything: the layout, then each Terminal: its title, the
    // program it was opened to run, its exit code, its Agent's Status, what
    // it waits for, app and message, and how many times it came to need the
    // user.
    let tabs = format!("tab {a}\ntab {b}\n");
    assert_eq!(sidebar.next(), tabs);
    assert_eq!(sidebar.next_but(&tabs), format!("terminal {a}\tfirst\tsh\t-\t-\t-\t-\t\t0\n"));
    assert_eq!(sidebar.next_but(&tabs), format!("terminal {b}\t-\tsleep\t-\t-\t-\t-\t\t0\n"));
    // Then what changes, and nothing while nothing does: output that
    // changes nothing the Sidebar shows, or a request that changes nothing.
    // When a person last wrote goes with the layout, which reads as before.
    sidebar.silent_but(&tabs);
    ms.ok(&["write", &a, "typed"]);
    ms.wait_for_screen(&a, |rows| rows.iter().any(|row| row.contains("typed")));
    ms.ok(&["focus", &b]);
    let front = format!("{tabs}focus {b}\n");
    assert_eq!(sidebar.next_but(&tabs), front);
    ms.ok(&["focus", &b]);
    sidebar.silent_but(&front);
    ms.ok(&["join", &b, &a, "right"]);
    let split = format!("split row({a}:1,{b}:1)\nfocus {b}\n");
    assert_eq!(sidebar.next_but(&front), split);
    ms.ok(&["write", &a, "\r"]);
    assert_eq!(sidebar.next_but(&split), format!("terminal {a}\tsecond\tsh\t-\t-\t-\t-\t\t0\n"));
    ms.ok(&["write", &a, "\r"]);
    assert_eq!(sidebar.next_but(&split), format!("terminal {a}\tsecond\tsh\t3\t-\t-\t-\t\t0\n"));
    let c = ms.open(&["sleep", "600"]);
    let more = format!("split row({a}:1,{b}:1)\ntab {c}\nfocus {b}\n");
    assert_eq!(sidebar.next_but(&split), more);
    assert_eq!(sidebar.next_but(&more), format!("terminal {c}\t-\tsleep\t-\t-\t-\t-\t\t0\n"));
    ms.ok(&["close", &c]);
    assert_eq!(sidebar.next_but(&more), split);
    sidebar.silent_but(&split);
}

/// A right click at a pixel of the App's window, with keys `held`.
fn right_click(app: &mut AppWindow, (x, y): (usize, usize), held: &str) {
    assert_eq!(app.ask(format!("mouse down 1 {x} {y} 1 {held}").trim_end()), "ok");
    assert_eq!(app.ask(format!("mouse up 1 {x} {y} 1 {held}").trim_end()), "ok");
}

/// The number the App's menu `menu` gives its item `title`, which the
/// control channel's `command` gives too.
fn menu_command(app: &mut AppWindow, menu: &str, title: &str) -> String {
    let menus = app.ask("menus");
    let menus = menus.strip_prefix("ok ").unwrap().replace("\\n", "\n");
    let (header, tabbed) = (format!("menu {menu}"), format!("menu {menu}\t"));
    let items: Vec<&str> =
        menus.lines().skip_while(|line| *line != header && !line.starts_with(&tabbed)).skip(1).take_while(|line| !line.starts_with("menu ")).collect();
    let item = items.iter().find(|line| line.starts_with(&format!("item {title}\t"))).unwrap_or_else(|| panic!("no {title} in the {menu} menu: {items:#?}"));
    item.split('\t').nth(4).unwrap().to_owned()
}

/// Waits for the App's window to be called `title`: what Mission Control
/// and the Window menu call it, after the Terminal keys go to.
fn window_called(app: &mut AppWindow, title: &str) {
    let deadline = patience();
    while app.ask("window-title") != format!("ok {title}") {
        assert!(Instant::now() < deadline, "the window is called {}, not {title}", app.ask("window-title"));
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// What `moonship sidebar` tells of Terminal `id` first: its line.
fn facts_line(ms: &Moonship, id: &str) -> String {
    let sidebar = ms.follow();
    let prefix = format!("terminal {id}\t");
    loop {
        if let Some(line) = sidebar.next().lines().find(|line| line.starts_with(&prefix)) {
            return line.to_owned();
        }
    }
}

#[test]
fn a_name_the_user_gives_a_terminal_shows_in_place_of_its_title_through_crashes_handoffs_and_a_reboot() {
    let ms = Moonship::new();
    let script = r"printf '\033]0;first\007'; echo ready; read x; printf '\033]0;second\007'; echo again; read x";
    let a = ms.open(&["sh", "-c", script]);
    let b = ms.open(&["sleep", "600"]);
    ms.ok(&["pin", &b]);
    ms.wait_for_screen(&a, |rows| rows.contains(&"ready"));
    let sidebar = ms.follow();
    let tabs = sidebar.next();
    assert_eq!(sidebar.next_but(&tabs), format!("terminal {a}\tfirst\tsh\t-\t-\t-\t-\t\t0\n"));
    sidebar.next_but(&tabs);
    // Named, without the blanks at its ends: the name shows where the title
    // did, and a title its program sets later gives way to it too.
    ms.ok(&["rename", &a, "  api server  "]);
    assert_eq!(sidebar.next_but(&tabs), format!("terminal {a}\tapi server\tsh\t-\t-\t-\t-\t\t0\n"));
    ms.ok(&["write", &a, "\r"]);
    ms.wait_for_screen(&a, |rows| rows.contains(&"again"));
    assert_eq!(sidebar.next_but(&tabs), format!("terminal {a}\tapi server\tsh\t-\t-\t-\t-\t\t0\n"));
    sidebar.silent_but(&tabs);
    // What is no name is refused, and changes nothing.
    for (name, problem) in [
        ("one\ntwo", "a name is one line of text, with no control characters"),
        (&*"x".repeat(257), "a name has at most 256 characters"),
    ] {
        let out = ms.run(&["rename", &a, name]);
        assert!(!out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stderr), format!("moonship: {problem}\n"));
    }
    assert_eq!(String::from_utf8_lossy(&ms.run(&["rename", "999", "x"]).stderr), "moonship: no terminal 999\n");
    ms.ok(&["rename", &b, &"é".repeat(256)]);
    sidebar.next_but(&tabs);
    sidebar.silent_but(&tabs);
    // The Core keeps it through a crash and a Handoff.
    let named = format!("terminal {a}\tapi server\tsh\t-\t-\t-\t-\t\t0");
    ms.crash_core();
    assert_eq!(facts_line(&ms, &a), named);
    ms.install_update();
    ms.ok(&["handoff"]);
    assert_eq!(facts_line(&ms, &a), named);
    // A name taken back gives back the title its program set last, and
    // leaves nothing a crash could trip on.
    ms.ok(&["rename", &a, ""]);
    let titled = format!("terminal {a}\tsecond\tsh\t-\t-\t-\t-\t\t0");
    assert_eq!(facts_line(&ms, &a), titled);
    let layout = ms.ok(&["layout"]);
    assert!(layout.contains(&format!("pinned {b}\n")));
    ms.crash_core();
    assert_eq!(ms.ok(&["layout"]), layout);
    assert_eq!(facts_line(&ms, &a), titled);
    ms.ok(&["rename", &a, "api server"]);
    // A reboot brings it back with the Terminal it names, which comes back
    // as a shell under a new number; a Terminal closed takes its name away.
    let c = ms.open(&["sleep", "600"]);
    ms.ok(&["rename", &c, "gone"]);
    ms.ok(&["close", &c]);
    // The Core keeps what a reboot brings back after the turn it closed
    // the Terminal in: by the time the next turn answers, it has.
    ms.ok(&["layout"]);
    let kept = std::fs::read(ms.dir.join("state/restore")).unwrap();
    assert!(kept.windows(b"api server".len()).any(|w| w == b"api server"));
    assert!(!kept.windows(b"gone".len()).any(|w| w == b"gone"), "a closed Terminal's name is kept");
    ms.reboot();
    // A Terminal opened first: those brought back take other numbers than
    // they had.
    ms.open(&["sleep", "600"]);
    let ids: Vec<String> = ms.ok(&["restore"]).lines().map(str::to_owned).collect();
    // The pinned first, as the Sidebar shows them.
    let [new_b, new_a] = <[String; 2]>::try_from(ids).unwrap();
    assert_ne!((&new_a, &new_b), (&a, &b));
    assert!(facts_line(&ms, &new_a).starts_with(&format!("terminal {new_a}\tapi server\t")));
    assert!(facts_line(&ms, &new_b).starts_with(&format!("terminal {new_b}\t{}\t", "é".repeat(256))));
}

#[test]
fn a_tab_is_renamed_where_it_stands_by_what_is_typed_and_return_keeps_it() {
    let ms = Moonship::new();
    let a = ms.open(&["sh", "-c", r#"printf '\033]0;first\007'; while read line; do printf '\033]0;%s\007' "$line"; done"#]);
    let b = ms.open(&["sleep", "600"]);
    ms.ok(&["focus", &a]);
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("tab", &b).is_some() && d.find("pane", &a).is_some());
    let card = |app: &mut AppWindow| -> Option<String> {
        let described = app.ask("describe");
        let text = described.strip_prefix("ok").unwrap().trim_start().replace("\\n", "\n");
        text.lines().find_map(|line| line.strip_prefix("rename card ").map(|rest| rest.splitn(5, ' ').nth(4).unwrap().to_owned()))
    };
    let until = |app: &mut AppWindow, wanted: Option<&str>| {
        let deadline = patience();
        while card(app).as_deref() != wanted {
            assert!(Instant::now() < deadline, "the field shows {:?}, not {wanted:?}", card(app));
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let named = |ms: &Moonship, id: &str, name: &str| {
        let deadline = patience();
        while !facts_line(ms, id).starts_with(&format!("terminal {id}\t{name}\t")) {
            assert!(Instant::now() < deadline, "{id} is {}", facts_line(ms, id));
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let rename = menu_command(&mut app, "File", "Rename Tab…");
    // From the File menu: what the Terminal keys go to is called, all of it
    // selected. Return with nothing changed changes nothing: the title
    // stays its program's to change, not a name of the user's.
    assert_eq!(app.ask(&format!("command {rename}")), "ok");
    until(&mut app, Some(&format!("terminal {a} text first selected")));
    key(&mut app, "down", 0x24, 0, RETURN);
    until(&mut app, None);
    ms.ok(&["write", &a, "second\r"]);
    named(&ms, &a, "second");
    window_called(&mut app, "second");
    // What is typed replaces it, and goes to no program.
    assert_eq!(app.ask(&format!("command {rename}")), "ok");
    until(&mut app, Some(&format!("terminal {a} text second selected")));
    assert_eq!(app.ask("layout com.apple.keylayout.US"), "ok");
    key(&mut app, "down", 0x00, 0, ["a", "a", "A"]);
    key(&mut app, "down", 0x23, 0, ["p", "p", "P"]);
    key(&mut app, "down", 0x22, 0, ["i", "i", "I"]);
    until(&mut app, Some(&format!("terminal {a} text api")));
    key(&mut app, "down", 0x24, 0, RETURN);
    until(&mut app, None);
    named(&ms, &a, "api");
    assert!(!ms.ok(&["read", &a]).contains("api"), "nothing typed reached the program");
    // The App calls it by its name: the window's title as its tab.
    window_called(&mut app, "api");
    // From its tab's menu: escape leaves the name as it was; delete empties
    // the field, and an empty name gives back the title.
    let described = app.describe();
    right_click(&mut app, described.center("tab", &a), "");
    assert_eq!(app.ask("context-choose Rename…"), "ok");
    until(&mut app, Some(&format!("terminal {a} text api selected")));
    key(&mut app, "down", 0x35, 0, ESCAPE);
    until(&mut app, None);
    right_click(&mut app, described.center("tab", &a), "");
    assert_eq!(app.ask("context-choose Rename…"), "ok");
    key(&mut app, "down", 0x33, 0, ["\u{7f}"; 3]);
    until(&mut app, Some(&format!("terminal {a} text ")));
    key(&mut app, "down", 0x24, 0, RETURN);
    until(&mut app, None);
    named(&ms, &a, "second");
    // An arrow keeps the name, and what is typed goes after it; a click
    // elsewhere keeps what is written.
    right_click(&mut app, described.center("tab", &b), "");
    assert_eq!(app.ask("context-choose Rename…"), "ok");
    until(&mut app, Some(&format!("terminal {b} text sleep selected")));
    key(&mut app, "down", 0x7c, 0, ["\u{f703}"; 3]);
    key(&mut app, "down", 0x31, 0, [" ", " ", " "]);
    key(&mut app, "down", 0x01, 0, ["s", "s", "S"]);
    until(&mut app, Some(&format!("terminal {b} text sleep s")));
    let shown = app.describe();
    app.click_at(shown.center("pane", &a));
    until(&mut app, None);
    named(&ms, &b, "sleep s");
}

/// What the card that names a Terminal says, as the App describes it: the
/// Terminal, what its field says, and whether all of it is selected; `None`
/// while the card does not show.
fn rename_card(app: &mut AppWindow) -> Option<String> {
    described_text(app).lines().find_map(|line| line.strip_prefix("rename card ").map(|rest| rest.splitn(5, ' ').nth(4).unwrap().to_owned()))
}

/// Waits for the card that names a Terminal to say `wanted`, or to be away.
fn rename_card_until(app: &mut AppWindow, wanted: Option<&str>) {
    let deadline = patience();
    loop {
        let card = rename_card(app);
        if card.as_deref() == wanted {
            return;
        }
        assert!(Instant::now() < deadline, "the card shows {card:?}, not {wanted:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The cards the App shows, by what each is, in the order it describes them.
fn cards(described: &Described) -> Vec<&str> {
    described.0.iter().filter(|(_, id, _)| id == "card").map(|(kind, _, _)| kind.as_str()).collect()
}

#[test]
fn command_w_closes_the_card_in_front_and_no_terminal_behind_it() {
    let ms = Moonship::new();
    first_shell(&mut AppWindow::open_app(&ms));
    let mut app = AppWindow::open_app(&ms);
    let shell = tabs(&app.describe_until(|d| !tabs(d).is_empty()))[0].clone();
    let close = |app: &mut AppWindow| key(app, "down", 0x0d, COMMAND, ["w"; 3]);
    let rename = menu_command(&mut app, "File", "Rename Tab…");
    let go_to = menu_command(&mut app, "Go", "Search…");
    let agents = menu_command(&mut app, "Moonship", "Set Up Your Agents…");
    // Each card the user opens: ⌘W closes it, as it closes a Settings window
    // and not the window behind it. The shell behind is there after, and has
    // the keys.
    let opened = [("setup", format!("command {agents}")), ("setting", "settings".to_owned()), ("rename", format!("command {rename}")), ("picker", format!("command {go_to}"))];
    for (card, open) in opened {
        assert_eq!(app.ask(&open), "ok", "{card}");
        app.describe_until(|d| cards(d) == [card]);
        close(&mut app);
        let shown = app.describe_until(|d| cards(d).is_empty());
        assert_eq!(tabs(&shown), std::slice::from_ref(&shell), "{card}");
        let heard = format!("behind the {card} card");
        assert_eq!(app.ask(&format!("commit echo {heard}")), "ok");
        key(&mut app, "down", 0x24, 0, RETURN);
        ms.wait_for_screen(&shell, |rows| rows.iter().any(|row| row.trim() == heard));
    }
    // With nothing in front, it closes the Terminal: the shell, at its
    // prompt, at once.
    close(&mut app);
    let shown = app.describe_until(|d| tabs(d).is_empty());
    assert!(cards(&shown).is_empty());
}

#[test]
fn one_card_shows_at_a_time_and_any_other_command_puts_it_away() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "exec cat"]);
    ms.ok(&["focus", &id]);
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("pane", &id).is_some());
    let rename = format!("command {}", menu_command(&mut app, "File", "Rename Tab…"));
    let go_to = format!("command {}", menu_command(&mut app, "Go", "Search…"));
    let shows = |app: &mut AppWindow, how: &str, wanted: &[&str]| {
        assert_eq!(app.ask(how), "ok", "{how}");
        app.describe_until(|d| cards(d) == wanted);
    };
    // The settings screen opens in place of the field that names a tab,
    // and of Search: put away, it leaves neither.
    for (other, card) in [(&rename, "rename"), (&go_to, "picker")] {
        shows(&mut app, other, &[card]);
        shows(&mut app, "settings", &["setting"]);
        shows(&mut app, "settings", &[]);
    }
    // Each of the two opens in place of the settings screen, and of the
    // other.
    shows(&mut app, "settings", &["setting"]);
    shows(&mut app, &go_to, &["picker"]);
    shows(&mut app, &rename, &["rename"]);
    shows(&mut app, &go_to, &["picker"]);
    // ⌘P again puts Search away, and shows it again.
    shows(&mut app, &go_to, &[]);
    shows(&mut app, &go_to, &["picker"]);
    // Any other command puts it away, and does what it does: ⌘T opens a
    // Terminal, which has the keys, and Find its find bar.
    key(&mut app, "down", 0x11, COMMAND, ["t"; 3]);
    let shown = app.describe_until(|d| cards(d).is_empty() && tabs(d).len() == 2);
    let opened = tabs(&shown).into_iter().find(|row| *row != id).unwrap();
    app.describe_until(|d| d.find("pane", &opened).is_some());
    shows(&mut app, &go_to, &["picker"]);
    key(&mut app, "down", 0x03, COMMAND, ["f"; 3]);
    app.describe_until(|d| cards(d).is_empty() && d.find("find", "bar").is_some());
    assert_eq!(app.ask("commit found"), "ok");
    let found = described_text(&mut app);
    assert!(found.lines().any(|line| line.starts_with("find bar ") && line.ends_with(" text found")), "{found}");
}

#[test]
fn the_field_that_names_a_tab_selects_and_copies_what_it_says_and_nothing_behind_it() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", r"printf '\033]0;first\007'; echo behind the card; exec cat"]);
    ms.ok(&["focus", &id]);
    let mut app = AppWindow::open_app(&ms);
    let shown = app.describe_until(|d| d.find("pane", &id).is_some());
    ms.wait_for_screen(&id, |rows| rows.contains(&"behind the card"));
    // A word of the Terminal is selected, and stays so behind the card.
    let [x, y, _, _] = shown.find("pane", &id).unwrap();
    assert_eq!(app.ask(&format!("mouse down 0 {} {} 2", x + 6, y + 6)), "ok");
    assert_eq!(app.ask(&format!("mouse up 0 {} {}", x + 6, y + 6)), "ok");
    assert_eq!(app.ask("copy"), "ok behind");
    let rename = format!("command {}", menu_command(&mut app, "File", "Rename Tab…"));
    let says = |text: &str| format!("terminal {id} text {text}");
    // What the card says, all selected as it opens, is what Copy copies:
    // what the App calls the Terminal, as its window is called.
    window_called(&mut app, "first");
    assert_eq!(app.ask(&rename), "ok");
    rename_card_until(&mut app, Some(&says("first selected")));
    assert_eq!(app.ask("copy"), "ok first");
    // With nothing selected, nothing is copied: neither what the card says
    // nor what is selected in the Terminal behind it.
    key(&mut app, "down", 0x7c, 0, RIGHT);
    assert_eq!(app.ask("commit  api"), "ok");
    rename_card_until(&mut app, Some(&says("first api")));
    assert_eq!(app.ask("copy"), "ok first");
    // Select All selects what the card says again, and the card stays.
    assert_eq!(app.ask("select-all"), "ok");
    rename_card_until(&mut app, Some(&says("first api selected")));
    assert_eq!(app.ask("copy"), "ok first api");
    // What is typed then replaces it, as when the card opened; and return
    // keeps what was typed, though all of it is selected again.
    assert_eq!(app.ask("commit api"), "ok");
    rename_card_until(&mut app, Some(&says("api")));
    assert_eq!(app.ask("select-all"), "ok");
    rename_card_until(&mut app, Some(&says("api selected")));
    key(&mut app, "down", 0x24, 0, RETURN);
    rename_card_until(&mut app, None);
    // The Core names it, and tells the App, whose window is called so.
    window_called(&mut app, "api");
    assert!(facts_line(&ms, &id).starts_with(&format!("terminal {id}\tapi\t")), "{}", facts_line(&ms, &id));
    // All of nothing is nothing to copy.
    assert_eq!(app.ask(&rename), "ok");
    rename_card_until(&mut app, Some(&says("api selected")));
    key(&mut app, "down", 0x33, 0, ["\u{7f}"; 3]);
    assert_eq!(app.ask("select-all"), "ok");
    rename_card_until(&mut app, Some(&says("")));
    assert_eq!(app.ask("copy"), "ok first api");
    // The card put away, Copy is the Terminal's again, and what was
    // selected there still is: the word, not all of it.
    key(&mut app, "down", 0x35, 0, ESCAPE);
    rename_card_until(&mut app, None);
    assert_eq!(app.ask("copy"), "ok behind");
}

#[test]
fn a_terminal_that_closes_while_it_is_named_takes_its_card_with_it() {
    let ms = Moonship::new();
    let named = ms.open(&["sh", "-c", r"printf '\033]0;first\007'; exec cat"]);
    let other = ms.open(&["sh", "-c", "echo behind the card; exec cat"]);
    let third = ms.open(&["sh", "-c", "exec cat"]);
    ms.ok(&["focus", &named]);
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("pane", &named).is_some() && d.find("tab", &third).is_some());
    ms.wait_for_screen(&other, |rows| rows.contains(&"behind the card"));
    let rename = format!("command {}", menu_command(&mut app, "File", "Rename Tab…"));
    let card = format!("terminal {named} text first selected");
    window_called(&mut app, "first");
    assert_eq!(app.ask(&rename), "ok");
    rename_card_until(&mut app, Some(&card));
    // Another Terminal closing leaves the field as it is.
    ms.ok(&["close", &third]);
    app.describe_until(|d| d.find("tab", &third).is_none());
    assert_eq!(rename_card(&mut app).as_deref(), Some(card.as_str()));
    // Its own closed from elsewhere, as a script closes it: the field goes
    // with it, and the App shows the Terminal beside it.
    ms.ok(&["close", &named]);
    let shown = app.describe_until(|d| d.find("tab", &named).is_none() && d.find("pane", &other).is_some());
    assert!(cards(&shown).is_empty(), "{:?}", cards(&shown));
    // Nothing is left that would take what is typed: it reaches
    // the Terminal shown, Select All and Copy are its own, and the first
    // ⌘W is for it, a program at work, so the App asks.
    assert_eq!(app.ask("commit typed"), "ok");
    ms.wait_for_screen(&other, |rows| rows.contains(&"typed"));
    assert_eq!(app.ask("select-all"), "ok");
    let copied = app.ask("copy");
    assert!(copied.starts_with("ok behind the card\\ntyped"), "{copied}");
    key(&mut app, "down", 0x0d, COMMAND, ["w"; 3]);
    app.describe_until(|d| cards(d) == ["close"]);
}

#[test]
fn select_all_and_copy_reach_no_terminal_behind_search() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "echo behind the card; exec cat"]);
    ms.ok(&["focus", &id]);
    let mut app = AppWindow::open_app(&ms);
    let shown = app.describe_until(|d| d.find("pane", &id).is_some());
    ms.wait_for_screen(&id, |rows| rows.contains(&"behind the card"));
    let [x, y, _, _] = shown.find("pane", &id).unwrap();
    assert_eq!(app.ask(&format!("mouse down 0 {} {} 2", x + 6, y + 6)), "ok");
    assert_eq!(app.ask(&format!("mouse up 0 {} {}", x + 6, y + 6)), "ok");
    assert_eq!(app.ask("copy"), "ok behind");
    let go_to = format!("command {}", menu_command(&mut app, "Go", "Search…"));
    let typed = |app: &mut AppWindow| found(app).map(|(typed, _, _)| typed);
    // With nothing typed there, Select All and Copy do nothing. Else they
    // are for what is typed, and what is typed next replaces it.
    assert_eq!(app.ask(&go_to), "ok");
    app.describe_until(|d| cards(d) == ["picker"]);
    assert_eq!(app.ask("select-all"), "ok");
    assert_eq!(app.ask("copy"), "ok behind");
    assert_eq!(app.ask("commit ca"), "ok");
    assert_eq!(app.ask("copy"), "ok behind");
    assert_eq!(app.ask("select-all"), "ok");
    assert_eq!(app.ask("copy"), "ok ca");
    assert_eq!(app.ask("commit t"), "ok");
    assert_eq!(typed(&mut app).as_deref(), Some("t"));
    // The Terminal behind was not selected: there, the word still is.
    for _ in 0..2 {
        key(&mut app, "down", 0x35, 0, ESCAPE);
    }
    app.describe_until(|d| cards(d).is_empty());
    assert_eq!(app.ask("copy"), "ok behind");
    // All of the Terminal selected, Copy copies nothing of it from behind
    // Search; with that away, it does.
    assert_eq!(app.ask("select-all"), "ok");
    assert_eq!(app.ask(&go_to), "ok");
    app.describe_until(|d| cards(d) == ["picker"]);
    assert_eq!(app.ask("copy"), "ok behind");
    key(&mut app, "down", 0x35, 0, ESCAPE);
    app.describe_until(|d| cards(d).is_empty());
    assert_eq!(app.ask("copy"), "ok behind the card");
}

#[test]
fn a_card_is_drawn_again_when_a_command_selects_all_it_says_or_closes_it() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "exec cat"]);
    ms.ok(&["focus", &id]);
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("pane", &id).is_some());
    let frames = |app: &mut AppWindow| app.ask("stats").split(' ').nth(2).map_or(0, |drawn| drawn.split(',').filter(|time| !time.is_empty()).count());
    // How many frames were drawn, once no more are: nothing is drawn while
    // nothing changes, so a frame drawn after a command is the one it
    // asked for.
    let settled = |app: &mut AppWindow| {
        let deadline = patience();
        loop {
            let before = frames(app);
            std::thread::sleep(Duration::from_millis(300));
            if frames(app) == before {
                return before;
            }
            assert!(Instant::now() < deadline, "frames are drawn while nothing changes");
        }
    };
    let drawn_after = |app: &mut AppWindow, before: usize, or: &str| {
        let deadline = patience();
        while frames(app) == before {
            assert!(Instant::now() < deadline, "{or}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let rename = format!("command {}", menu_command(&mut app, "File", "Rename Tab…"));
    let go_to = format!("command {}", menu_command(&mut app, "Go", "Search…"));
    // The field that names a tab, nothing of it selected: Select All shows
    // all of it selected.
    assert_eq!(app.ask(&rename), "ok");
    app.describe_until(|d| cards(d) == ["rename"]);
    key(&mut app, "down", 0x7b, 0, LEFT);
    let before = settled(&mut app);
    assert_eq!(app.ask("select-all"), "ok");
    drawn_after(&mut app, before, "all the card says is selected, and not drawn so");
    // ⌘W closes it, and Search: each is gone from the window.
    for (card, open) in [("rename", None), ("picker", Some(&go_to))] {
        if let Some(open) = open {
            assert_eq!(app.ask(open), "ok");
        }
        app.describe_until(|d| cards(d) == [card]);
        let before = settled(&mut app);
        key(&mut app, "down", 0x0d, COMMAND, ["w"; 3]);
        app.describe_until(|d| cards(d).is_empty());
        drawn_after(&mut app, before, &format!("the {card} card is put away, and still drawn"));
    }
}

#[test]
fn a_follower_that_falls_behind_hears_the_latest_not_everything() {
    let ms = Moonship::new();
    // Titles long enough that a few fill what a socket holds.
    let script = r"echo ready; read x; long=$(printf '%0400d' 0); i=0;
        while [ $i -lt 3000 ]; do printf '\033]0;%s %d\007' $long $i; i=$((i+1)); done; echo done; read x";
    let id = ms.open(&["sh", "-c", script]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"ready"));
    let sidebar = ms.follow();
    sidebar.next();
    sidebar.next();
    sidebar.signal("-STOP");
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"done"));
    sidebar.signal("-CONT");
    // What was on its way when it stopped, then the latest.
    let mut heard = 0;
    while !sidebar.next().contains(" 2999\t") {
        heard += 1;
    }
    assert!(heard < 60, "{heard} messages before the latest");
    sidebar.silent();
}

#[test]
fn the_sidebar_hears_each_time_an_agent_needs_the_user() {
    let ms = Moonship::new();
    let script = r"printf '\033]7501;state=working:app=test-agent:msg=UmVhZGluZyBmaWxlcw\033\\'; read x;
        printf '\033]7501;state=blocked:kind=permission:app=test-agent\033\\'; read x;
        printf '\033]7501;state=working:app=test-agent\033\\'; read x;
        printf '\033]7501;state=done:app=test-agent\033\\'; read x";
    let id = ms.open(&["sh", "-c", script]);
    let deadline = patience();
    while !ms.ok(&["status"]).starts_with(&format!("{id}\tworking")) {
        assert!(Instant::now() < deadline, "the Agent never reported");
        std::thread::sleep(Duration::from_millis(10));
    }
    let sidebar = ms.follow();
    let quiet = format!("tab {id}\n");
    assert_eq!(sidebar.next(), quiet);
    assert_eq!(sidebar.next(), format!("terminal {id}\t-\tsh\t-\tworking\t-\ttest-agent\tReading files\t0\n"));
    ms.ok(&["write", &id, "\r"]);
    // When a person last wrote to it goes with the list, and is not printed.
    assert_eq!(sidebar.next_but(&quiet), format!("tab {id}\nunseen {id}\n"));
    assert_eq!(sidebar.next(), format!("terminal {id}\t-\tsh\t-\tblocked\tpermission\ttest-agent\t\t1\n"));
    ms.ok(&["focus", &id]);
    assert_eq!(sidebar.next(), format!("tab {id}\nfocus {id}\n"));
    // Back at work, it needs nothing: the Sidebar's rows stay as they are.
    // Told with them is the second since which it works: in another one than
    // it asked in they come again.
    let looked_at = format!("tab {id}\nfocus {id}\n");
    ms.ok(&["write", &id, "\r"]);
    assert_eq!(sidebar.next_but(&looked_at), format!("terminal {id}\t-\tsh\t-\tworking\t-\ttest-agent\t\t1\n"));
    sidebar.silent_but(&looked_at);
    ms.ok(&["write", &id, "\r"]);
    assert_eq!(sidebar.next_but(&looked_at), format!("tab {id}\nunseen {id}\nfocus {id}\n"));
    let done = format!("terminal {id}\t-\tsh\t-\tdone\t-\ttest-agent\t\t2\n");
    assert_eq!(sidebar.next(), done);
    // What was counted stays counted, once: through a crash and a Handoff.
    let shown = format!("tab {id}\nunseen {id}\nfocus {id}\n");
    ms.crash_core();
    assert_eq!(sidebar.next(), shown);
    assert_eq!(sidebar.next_but(&shown), done);
    ms.ok(&["handoff"]);
    assert_eq!(sidebar.next(), shown);
    assert_eq!(sidebar.next_but(&shown), done);
    sidebar.silent_but(&shown);
}

#[test]
fn a_follower_hears_everything_again_from_the_next_version_and_after_a_crash() {
    let ms = Moonship::new();
    let a = ms.open(&["sleep", "600"]);
    let sidebar = ms.follow();
    let first = format!("tab {a}\n");
    let everything = || {
        assert_eq!(sidebar.next(), first);
        assert_eq!(sidebar.next_but(&first), format!("terminal {a}\t-\tsleep\t-\t-\t-\t-\t\t0\n"));
    };
    everything();
    ms.ok(&["handoff"]);
    everything();
    let b = ms.open(&["sleep", "600"]);
    let both = format!("tab {a}\ntab {b}\n");
    assert_eq!(sidebar.next_but(&first), both);
    assert_eq!(sidebar.next_but(&both), format!("terminal {b}\t-\tsleep\t-\t-\t-\t-\t\t0\n"));
    ms.ok(&["close", &b]);
    assert_eq!(sidebar.next_but(&both), first);
    // A crash ends its connection: it follows the Core the Keeper starts next.
    ms.crash_core();
    everything();
    let c = ms.open(&["sleep", "600"]);
    let both = format!("tab {a}\ntab {c}\n");
    assert_eq!(sidebar.next_but(&first), both);
    assert_eq!(sidebar.next_but(&both), format!("terminal {c}\t-\tsleep\t-\t-\t-\t-\t\t0\n"));
    sidebar.silent_but(&both);
}

#[test]
fn a_divider_moves_to_where_it_is_put_and_shares_stay_whole() {
    let ms = Moonship::new();
    let [a, b, c]: [String; 3] = std::array::from_fn(|_| ms.open(&["sleep", "600"]));
    ms.ok(&["join", &b, &a, "right"]);
    ms.ok(&["divide", &a, "right", "75"]);
    assert_eq!(ms.ok(&["layout"]), format!("split row({a}:3,{b}:1)\ntab {c}\n"));
    ms.ok(&["join", &c, &b, "down"]);
    assert_eq!(ms.ok(&["layout"]), format!("split row({a}:3,column({b}:1,{c}:1):1)\n"));
    // The divider above C is its Column's; the one on its left, the Row's.
    ms.ok(&["divide", &c, "up", "25"]);
    assert_eq!(ms.ok(&["layout"]), format!("split row({a}:3,column({b}:1,{c}:3):1)\n"));
    ms.ok(&["divide", &c, "left", "62.5"]);
    assert_eq!(ms.ok(&["layout"]), format!("split row({a}:5,column({b}:1,{c}:3):3)\n"));
    // A divider never closes a Pane.
    ms.ok(&["divide", &b, "down", "0"]);
    assert_eq!(ms.ok(&["layout"]), format!("split row({a}:5,column({b}:1,{c}:999999):3)\n"));
    for (id, side, place) in [(&a, "left", "left of"), (&a, "up", "above"), (&b, "up", "above"), (&c, "right", "right of")] {
        let out = ms.run(&["divide", id, side, "50"]);
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains(&format!("no divider {place} terminal {id}")));
    }
    let d = ms.open(&["sleep", "600"]);
    let out = ms.run(&["divide", &d, "right", "50"]);
    assert!(String::from_utf8_lossy(&out.stderr).contains(&format!("terminal {d} is a Tab")));
    // The innermost divider on a side is the one that moves, as far across
    // its own row whichever part it follows.
    ms.ok(&["join", &d, &c, "right"]);
    ms.ok(&["divide", &d, "left", "25"]);
    assert_eq!(ms.ok(&["layout"]), format!("split row({a}:5,column({b}:1,row({c}:1,{d}:3):999999):3)\n"));
    let e = ms.open(&["sleep", "600"]);
    ms.ok(&["join", &e, &d, "right"]);
    assert_eq!(ms.ok(&["layout"]), format!("split row({a}:5,column({b}:1,row({c}:2,{d}:3,{e}:3):999999):3)\n"));
    ms.ok(&["divide", &e, "left", "50"]);
    assert_eq!(ms.ok(&["layout"]), format!("split row({a}:5,column({b}:1,row({c}:1,{d}:1,{e}:2):999999):3)\n"));
}

#[test]
fn the_app_shows_the_terminal_whose_tab_is_clicked() {
    let ms = Moonship::new();
    let a = ms.open(&["sh", "-c", "printf '\\033[?25lalpha'; read x"]);
    let b = ms.open(&["sh", "-c", "printf '\\033[?25l\\033[38;2;250;160;20mbravo'; read x"]);
    ms.wait_for_screen(&a, |rows| rows[0] == "alpha");
    ms.wait_for_screen(&b, |rows| rows[0] == "bravo");
    // A cell's size, before the App gives the Terminals a size of its own.
    let (cw, ch) = Picture::render(&ms, &b, 80, 24).cell;
    let mut app = AppWindow::open_app(&ms);
    // Before anything is looked at, the first tab is in front.
    app.describe_until(|d| d.find("pane", &a).is_some());
    let tab = app.describe().center("tab", &b);
    app.click_at(tab);
    let deadline = patience();
    while !ms.ok(&["layout"]).contains(&format!("focus {b}\n")) {
        assert!(Instant::now() < deadline, "the click never reached the Core");
        std::thread::sleep(Duration::from_millis(10));
    }
    let pane = app.describe_until(|d| d.find("pane", &b).is_some()).find("pane", &b).unwrap();
    // The Terminal takes the Main area's size, and shows there as render
    // draws it.
    app.shows_as_rendered(&ms, &b, pane, (cw, ch));
}

#[test]
fn a_state_has_its_color_in_the_row_and_the_tab_and_one_only_guessed_has_none() {
    let ms = Moonship::new();
    let says = |state: &str| format!(r"printf '\033]7501;state={state}:app=test-agent:msg=QWxsIGRvbmU\033\\'; exec cat");
    // Each in a workspace of its own: what was reported, a bell that could
    // be anything, and a shell.
    let blocked = open_in(&ms, "blocked", &["sh", "-c", &says("blocked")]);
    let done = open_in(&ms, "done", &["sh", "-c", &says("done")]);
    let error = open_in(&ms, "error", &["sh", "-c", &says("error")]);
    let guessed = open_in(&ms, "guessed", &["sh", "-c", r"printf '\033]9;Approve?\033\\'; exec cat"]);
    let shell = open_in(&ms, "shell", &["sh", "-c", "exec cat"]);
    for (id, state) in [(&blocked, "blocked"), (&done, "done"), (&error, "error"), (&guessed, "blocked")] {
        wait_for_status(&ms, id, state);
    }
    ms.ok(&["focus", &shell]);
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("pane", &shell).is_some() && d.find("workspace", "local.guessed").is_some());
    app.settles();
    // The dark theme's colors of what waits, is done and has failed.
    let colors = [("blocked", [0xff, 0x9f, 0x0a]), ("done", [0x30, 0xd1, 0x58]), ("error", [0xff, 0x45, 0x3a])];
    let seen = |app: &mut AppWindow, [x, y, w, h]: [usize; 4]| -> Vec<&str> {
        let (width, _, pixels) = app.frame(&ms);
        let pixel = |x: usize, y: usize| &pixels[(y * width + x) * 4..][..3];
        colors.iter().filter(|(_, color)| (y..y + h).any(|row| (x..x + w).any(|col| pixel(col, row) == color))).map(|(name, _)| *name).collect()
    };
    let shown = app.describe();
    for (name, id, wanted) in [("blocked", &blocked, &["blocked"][..]), ("done", &done, &["done"]), ("error", &error, &["error"]), ("guessed", &guessed, &[])] {
        // At the row's end, where its icon is, and not at its project's.
        let end = |[x, y, w, h]: [usize; 4]| [x + w - 80, y, 80, h];
        assert_eq!(seen(&mut app, end(shown.find("agent", &format!("local.{id}")).unwrap())), wanted, "the row of {name}");
        assert!(seen(&mut app, end(shown.find("workspace", &format!("local.{name}")).unwrap())).is_empty(), "the project of {name}");
    }
    assert!(shown.find("agent", &format!("local.{shell}")).is_none());
    // In front, its tab has the same; seen, what is done or has failed is
    // told no more.
    for (name, id, wanted) in [("blocked", &blocked, &["blocked"][..]), ("done", &done, &[]), ("error", &error, &[]), ("shell", &shell, &[])] {
        ms.ok(&["focus", id]);
        let shown = app.describe_until(|d| d.find("pane", id).is_some() && d.find("tab", id).is_some());
        app.settles();
        assert_eq!(seen(&mut app, shown.find("tab", id).unwrap()), wanted, "the tab of {name}");
    }
}

#[test]
fn an_image_in_a_pane_keys_do_not_go_to_is_dimmed_with_it() {
    let ms = Moonship::new();
    // A white image over the text of the Pane on the right, which keys do
    // not go to.
    let image = ms.dir.join("image");
    std::fs::write(&image, [&b"\x1b[?25l\x1b[H"[..], &kitty("a=T,f=24,s=1,v=1,c=4,r=2,C=1,q=2", &[255, 255, 255]), b"\x1b[3;1Hshown"].concat()).unwrap();
    // And on the left, a red one far wider than its Pane.
    let wide = ms.dir.join("wide");
    std::fs::write(&wide, [&b"\x1b[?25l\x1b[H"[..], &kitty("a=T,f=24,s=1,v=1,c=200,r=1,C=1,q=2", &[255, 0, 0]), b"\x1b[3;1Hleft"].concat()).unwrap();
    let a = ms.open(&["sh", "-c", r#"cat "$1"; exec cat"#, "sh", wide.to_str().unwrap()]);
    let b = ms.open(&["sh", "-c", r#"cat "$1"; exec cat"#, "sh", image.to_str().unwrap()]);
    ms.ok(&["join", &b, &a, "right"]);
    wait_for_line(&ms, &a, "left");
    wait_for_line(&ms, &b, "shown");
    let (cw, ch) = Picture::render(&ms, &a, 80, 24).cell;
    let mut app = AppWindow::open_app(&ms);
    let described = app.describe_until(|d| d.find("pane", &a).is_some() && d.find("pane", &b).is_some());
    let right = described.find("pane", &b).unwrap();
    let (width, _, _) = app.frame(&ms);
    let middle = |pixels: &[u8]| <[u8; 4]>::try_from(&pixels[((right[1] + ch) * width + right[0] + 2 * cw) * 4..][..4]).unwrap();
    let (_, _, pixels) = app.frame_until(&ms, |pixels| middle(pixels)[0] > 128);
    let pixel = |(x, y): (usize, usize)| <[u8; 4]>::try_from(&pixels[(y * width + x) * 4..][..4]).unwrap();
    let p = middle(&pixels);
    assert!(p[0].abs_diff(p[2]) <= 2 && p[0] < 250, "the image is dimmed with its Pane: {p:?}");
    // The image on the left stays in its Pane: the right one's first row,
    // past its own image, is its dimmed background, as its last row is.
    let background = pixel((right[0] + right[2] - 2, right[1] + right[3] - 2));
    assert_eq!(pixel((right[0] + 10 * cw, right[1] + ch / 2)), background, "the left Pane's image stays in it");
}

#[test]
fn the_app_shows_a_split_as_panes_side_by_side_and_keys_go_to_the_one_clicked() {
    let ms = Moonship::new();
    let a = ms.open(&["sh", "-c", "printf '\\033[?25lleft'; exec cat"]);
    let b = ms.open(&["sh", "-c", "printf '\\033[?25lright'; exec cat"]);
    ms.ok(&["join", &b, &a, "right"]);
    ms.wait_for_screen(&a, |rows| rows[0] == "left");
    ms.wait_for_screen(&b, |rows| rows[0] == "right");
    let cell = Picture::render(&ms, &a, 80, 24).cell;
    let mut app = AppWindow::open_app(&ms);
    let described = app.describe_until(|d| d.find("pane", &a).is_some() && d.find("pane", &b).is_some());
    let (left, right) = (described.find("pane", &a).unwrap(), described.find("pane", &b).unwrap());
    assert!(left[0] + left[2] <= right[0], "the first is left of the second: {left:?} {right:?}");
    assert_eq!((left[1], left[3]), (right[1], right[3]), "side by side, as tall as each other");
    assert!(left[2].abs_diff(right[2]) <= 2, "with equal shares: {left:?} {right:?}");
    // The Pane keys go to shows its Terminal as render draws it; the other,
    // dimmed: its brightest ink is darker than render draws it.
    app.shows_as_rendered(&ms, &a, left, cell);
    let brightest = |pixels: &[u8], width: usize, [x, y, w, h]: [usize; 4]| {
        (y..y + h).flat_map(|row| (x..x + w).map(move |col| (row * width + col) * 4)).map(|at| pixels[at..at + 3].iter().map(|&c| u32::from(c)).sum::<u32>()).max().unwrap()
    };
    let png = ms.dir.join("right.png");
    ms.ok(&["render", &b, png.to_str().unwrap()]);
    let (rendered_width, rendered_height, rendered) = desktop::png::read(&png).unwrap();
    let (frame_width, _, pixels) = app.frame(&ms);
    let dimmed = brightest(&pixels, frame_width, [right[0], right[1], rendered_width, rendered_height]);
    assert!(dimmed < brightest(&rendered, rendered_width, [0, 0, rendered_width, rendered_height]), "the Pane keys do not go to is dimmed");
    // A click on the second Pane looks at it, and keys go to it.
    app.click_at(described.center("pane", &b));
    let deadline = patience();
    while !ms.ok(&["layout"]).contains(&format!("focus {b}\n")) {
        assert!(Instant::now() < deadline, "the click never reached the Core");
        std::thread::sleep(Duration::from_millis(10));
    }
    // An x, as AppKit hands it over.
    assert_eq!(app.ask("key down 7 0 78 78 58"), "ok");
    ms.wait_for_screen(&b, |rows| rows[0] == "rightx");
    assert_eq!(ms.ok(&["read", &a]).lines().next(), Some("left"), "the other Pane got nothing");
    app.shows_as_rendered(&ms, &b, right, cell);
}

#[test]
fn only_the_pane_receiving_keys_has_a_filled_cursor() {
    let ms = Moonship::new();
    let left = ms.open(&["sh", "-c", "printf A; exec cat"]);
    let right = ms.open(&["sh", "-c", "printf B; exec cat"]);
    ms.ok(&["join", &right, &left, "right"]);
    ms.wait_for_screen(&left, |rows| rows[0] == "A");
    ms.wait_for_screen(&right, |rows| rows[0] == "B");
    let (cw, ch) = Picture::render(&ms, &left, 80, 24).cell;
    let mut app = AppWindow::open_app(&ms);
    let d = app.describe_until(|d| d.find("pane", &left).is_some() && d.find("pane", &right).is_some());
    for (active, other) in [(&left, &right), (&right, &left)] {
        app.click_at(d.center("pane", active));
        app.shows_as_rendered(&ms, active, d.find("pane", active).unwrap(), (cw, ch));
        let (width, _, pixels) = app.frame(&ms);
        for id in [&left, &right] {
            let [x, y, ..] = d.find("pane", id).unwrap();
            let pixel = |dx| pixel_at(&pixels, width, (x + cw + dx, y + ch / 2));
            let blank = pixel(2 * cw);
            assert_ne!(pixel(0), blank, "the cursor still marks the insertion point in {id}");
            assert_eq!(pixel(cw / 2) == blank, id == other, "focus {active}, cursor in {id}");
        }
    }
    // While another window has the keys, neither is filled; the one keys go
    // to is again once this window has them back.
    let filled = |app: &mut AppWindow| {
        let (width, _, pixels) = app.frame(&ms);
        [&left, &right].map(|id| {
            let [x, y, ..] = d.find("pane", id).unwrap();
            let pixel = |dx| pixel_at(&pixels, width, (x + cw + dx, y + ch / 2));
            assert_ne!(pixel(0), pixel(2 * cw), "the cursor still marks the insertion point in {id}");
            pixel(cw / 2) != pixel(2 * cw)
        })
    };
    assert_eq!(app.ask("focus out"), "ok");
    assert_eq!(filled(&mut app), [false, false]);
    assert_eq!(app.ask("focus in"), "ok");
    assert_eq!(filled(&mut app), [false, true]);
    assert_eq!(app.ask("commit target"), "ok");
    ms.wait_for_screen(&right, |rows| rows[0] == "Btarget");
    assert_eq!(ms.ok(&["read", &left]).lines().next(), Some("A"));
}

#[test]
fn a_terminal_not_on_screen_costs_the_app_nothing() {
    let ms = Moonship::new();
    let shown = ms.open(&["sh", "-c", "exec cat"]);
    // Busy, but not on screen.
    ms.open(&["sh", "-c", "while :; do echo busy; sleep 0.01; done"]);
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("pane", &shown).is_some());
    app.settles();
    let before = app.frames();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(app.frames(), before, "the App drew frames for a Terminal it does not show");
}

#[test]
fn a_terminal_that_leaves_the_screen_costs_the_app_nothing_even_after_a_crash() {
    let ms = Moonship::new();
    let busy = ms.open(&["sh", "-c", "while :; do echo busy; sleep 0.01; done"]);
    let idle = ms.open(&["sh", "-c", "exec cat"]);
    let mut app = AppWindow::open_app(&ms);
    let reads = |app: &mut AppWindow| -> u64 { app.ask("stats").split(' ').nth(4).unwrap().parse().unwrap() };
    let rising = |app: &mut AppWindow| {
        let deadline = patience();
        let start = reads(app);
        while reads(app) == start {
            assert!(Instant::now() < deadline, "the busy Terminal's output never came");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    app.describe_until(|d| d.find("pane", &busy).is_some());
    rising(&mut app);
    // The App attaches again to the Core the Keeper starts next.
    ms.crash_core();
    rising(&mut app);
    // Then the busy Terminal leaves the screen.
    let tab = app.describe().center("tab", &idle);
    app.click_at(tab);
    app.describe_until(|d| d.find("pane", &idle).is_some() && d.find("pane", &busy).is_none());
    std::thread::sleep(Duration::from_millis(200));
    let before = reads(&mut app);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(reads(&mut app), before, "the App still takes in the output of a Terminal it does not show");
}

/// The Sidebar's rows as `moonship layout` tells them, a word each: the
/// Terminal of a Tab, or a Split's parts.
fn sidebar_rows(ms: &Moonship) -> Vec<String> {
    ms.ok(&["layout"]).lines().filter_map(|line| line.strip_prefix("tab ").or_else(|| line.strip_prefix("split ")).map(str::to_owned)).collect()
}

/// The shares of the parts of the first `kind(` in a layout's line, as
/// fractions: `row(1:1,2:3)` gives [0.25, 0.75].
fn shares(row: &str, kind: &str) -> Vec<f64> {
    let inner = &row[row.find(&format!("{kind}(")).unwrap() + kind.len() + 1..];
    let mut depth = 0;
    let end = inner.char_indices().find(|&(_, c)| {
        depth += match c { '(' => 1, ')' => -1, _ => 0 };
        depth < 0
    }).unwrap().0;
    let (mut parts, mut depth, mut start) = (Vec::new(), 0, 0);
    let inner = &inner[..end];
    for (i, c) in inner.char_indices().chain([(end, ',')]) {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                let part = &inner[start..i];
                parts.push(part.rsplit(':').next().unwrap().parse::<f64>().unwrap());
                start = i + 1;
            }
            _ => {}
        }
    }
    let total: f64 = parts.iter().sum();
    parts.iter().map(|share| share / total).collect()
}

#[test]
fn balance_gives_every_part_of_each_row_and_column_of_a_split_the_same_share() {
    let ms = Moonship::new();
    let [a, b, c, d, e]: [String; 5] = std::array::from_fn(|_| ms.open(&["sleep", "600"]));
    ms.ok(&["join", &b, &a, "right"]);
    ms.ok(&["join", &c, &b, "right"]);
    ms.ok(&["join", &d, &c, "down"]);
    ms.ok(&["divide", &a, "right", "70"]);
    ms.ok(&["divide", &d, "up", "25"]);
    assert_ne!(sidebar_rows(&ms)[0], format!("row({a}:1,{b}:1,column({c}:1,{d}:1):1)"));
    // Any of its Terminals names the Split.
    ms.ok(&["balance", &d]);
    let balanced = format!("split row({a}:1,{b}:1,column({c}:1,{d}:1):1)\ntab {e}\n");
    assert_eq!(ms.ok(&["layout"]), balanced);
    ms.ok(&["balance", &a]);
    assert_eq!(ms.ok(&["layout"]), balanced);
    // A Tab shares its space with nothing; no Terminal, nothing.
    for (id, problem) in [(e.as_str(), format!("terminal {e} is a Tab: it shares its space with nothing")), ("999", "no terminal 999".to_owned())] {
        let out = ms.run(&["balance", id]);
        assert!(!out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stderr), format!("moonship: {problem}\n"));
    }
    ms.crash_core();
    assert_eq!(ms.ok(&["layout"]), balanced);
}

// The Core can acknowledge an external focus change before the App hears it.
// The row in front names the Terminal of its workspace that was used last.
fn wait_for_split_focus(app: &mut AppWindow, id: &str) {
    let deadline = patience();
    let used = format!(" front {id} ");
    while !described_text(app).lines().any(|line| line.starts_with("workspace ") && line.contains(&used)) {
        assert!(Instant::now() < deadline, "keys never went to {id}: {}", described_text(app));
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_divider_moves_from_the_keyboard_a_twentieth_of_its_row_or_column_and_balance_evens_the_split() {
    let ms = Moonship::new();
    let [a, b, c, m, x]: [String; 5] = std::array::from_fn(|_| ms.open(&["sh", "-c", "exec cat"]));
    // A Split whose first part's first Terminal has a row of its own, and
    // a part between two others: row(column(row(a, x), b), m, c).
    ms.ok(&["join", &c, &a, "right"]);
    ms.ok(&["join", &b, &a, "down"]);
    ms.ok(&["join", &x, &a, "right"]);
    ms.ok(&["join", &m, &c, "left"]);
    assert_eq!(sidebar_rows(&ms), [format!("row(column(row({a}:1,{x}:1):1,{b}:1):2,{m}:1,{c}:1)")]);
    ms.ok(&["focus", &b]);
    let mut app = AppWindow::open_app(&ms);
    let (width, _, _) = app.frame(&ms);
    let scale = width / APP_WIDTH;
    app.describe_until(|d| d.find("divider", &format!("{b}.right")).is_some() && d.find("divider", &format!("{a}.right")).is_some());
    let press = |app: &mut AppWindow, code: u16, arrow: &str| key(app, "down", code, CONTROL | COMMAND, [arrow; 3]);
    let [left, right, up, down] = [(0x7b, "\u{f702}"), (0x7c, "\u{f703}"), (0x7e, "\u{f700}"), (0x7d, "\u{f701}")];
    // The share of the first part of the first `kind` in the Split, once
    // the App shows the divider `name` moved from where it was.
    let moved = |app: &mut AppWindow, name: &str, kind: &str, was: [usize; 4]| -> f64 {
        app.describe_until(|d| d.find("divider", name).is_some_and(|rect| rect != was));
        shares(&sidebar_rows(&ms)[0], kind)[0]
    };
    let divider = |app: &mut AppWindow, name: &str| app.describe().find("divider", name).unwrap();
    // Within the few pixels the Main area rounds the parts and the step to.
    let near = |share: f64, wanted: f64| assert!((share - wanted).abs() < 0.005, "{share}, not {wanted}");
    // From b, ⌃⌘→ and ⌃⌘← move the divider after its part, the column, in
    // the innermost row holding it, the Split's own: a twentieth of the row
    // each time.
    let outer = format!("{b}.right");
    let was = divider(&mut app, &outer);
    press(&mut app, right.0, right.1);
    near(moved(&mut app, &outer, "row", was), 0.55);
    for wanted in [0.5, 0.45] {
        let was = divider(&mut app, &outer);
        press(&mut app, left.0, left.1);
        near(moved(&mut app, &outer, "row", was), wanted);
    }
    // From m, between two: the divider after its part.
    ms.ok(&["focus", &m]);
    wait_for_layout(&ms, |l| l.contains(&format!("focus {m}\n")));
    wait_for_split_focus(&mut app, &m);
    let after = format!("{m}.right");
    let was = divider(&mut app, &after);
    press(&mut app, right.0, right.1);
    app.describe_until(|d| d.find("divider", &after).is_some_and(|rect| rect != was));
    let parts = shares(&sidebar_rows(&ms)[0], "row");
    near(parts[0], 0.45);
    near(parts[1], 0.35);
    // From x, the last part of its row: the divider before it.
    ms.ok(&["focus", &x]);
    wait_for_layout(&ms, |l| l.contains(&format!("focus {x}\n")));
    wait_for_split_focus(&mut app, &x);
    let inner = format!("{a}.right");
    let was = divider(&mut app, &inner);
    press(&mut app, right.0, right.1);
    let share = |app: &mut AppWindow| {
        app.describe_until(|d| d.find("divider", &inner).is_some_and(|rect| rect != was));
        let row = sidebar_rows(&ms).remove(0);
        shares(&row[row.find(&format!("row({a}:")).unwrap()..], "row")[0]
    };
    near(share(&mut app), 0.55);
    // Up and down move the column's divider, below the row a and x share.
    let column = format!("{x}.down");
    let was = divider(&mut app, &column);
    press(&mut app, down.0, down.1);
    near(moved(&mut app, &column, "column", was), 0.55);
    // From c, no column holds it: nothing moves.
    ms.ok(&["focus", &c]);
    wait_for_layout(&ms, |l| l.contains(&format!("focus {c}\n")));
    wait_for_split_focus(&mut app, &c);
    let before = ms.ok(&["layout"]);
    press(&mut app, up.0, up.1);
    app.settles();
    assert_eq!(ms.ok(&["layout"]), before);
    // As far as it goes: c keeps a Pane's least, 80 points.
    for _ in 0..12 {
        press(&mut app, right.0, right.1);
        app.settles();
    }
    app.describe_until(|d| d.find("header", &c).is_some_and(|h| h[2] == 80 * scale));
    let before = ms.ok(&["layout"]);
    press(&mut app, right.0, right.1);
    app.settles();
    assert_eq!(ms.ok(&["layout"]), before, "a divider as far as it goes moves no further");
    // Zoomed, no divider shows, and none moves.
    key(&mut app, "down", 0x24, COMMAND | SHIFT, RETURN);
    app.describe_until(|d| d.0.iter().all(|(kind, ..)| kind != "divider"));
    press(&mut app, left.0, left.1);
    app.settles();
    assert_eq!(ms.ok(&["layout"]), before);
    key(&mut app, "down", 0x24, COMMAND | SHIFT, RETURN);
    app.describe_until(|d| d.find("divider", &outer).is_some());
    // ⌃⌘= gives each part the same share; on a Turkish keyboard, the key
    // in the place of =.
    let balanced = format!("row(column(row({a}:1,{x}:1):1,{b}:1):1,{m}:1,{c}:1)");
    assert_eq!(app.ask("layout com.apple.keylayout.US"), "ok");
    key(&mut app, "down", 0x18, CONTROL | COMMAND, ["=", "=", "+"]);
    wait_for_layout(&ms, |l| l.contains(&balanced));
    ms.ok(&["divide", &c, "left", "30"]);
    assert_eq!(app.ask("layout com.apple.keylayout.Turkish-QWERTY-PC"), "ok");
    key(&mut app, "down", 0x18, CONTROL | COMMAND, ["-", "-", "_"]);
    wait_for_layout(&ms, |l| l.contains(&balanced));
}

#[test]
fn a_divider_dragged_follows_the_pointer_and_stays_where_it_is_let_go_of() {
    let ms = Moonship::new();
    let [a, b, c, d]: [String; 4] = std::array::from_fn(|_| ms.open(&["sh", "-c", "exec cat"]));
    ms.ok(&["join", &b, &a, "right"]);
    ms.ok(&["join", &c, &b, "right"]);
    ms.ok(&["join", &d, &c, "down"]);
    let mut app = AppWindow::open_app(&ms);
    let (width, height, _) = app.frame(&ms);
    let scale = width / APP_WIDTH;
    let (ab, bc, cd) = (format!("{a}.right"), format!("{b}.right"), format!("{c}.down"));
    let described = app.describe_until(|d| d.find("divider", &cd).is_some());
    // The Panes' headers meet the dividers between them, on whole pixels.
    let ([x_ab, _, w_ab, _], [x_bc, y_bc, w_bc, h_bc]) = (described.find("divider", &ab).unwrap(), described.find("divider", &bc).unwrap());
    let [ha, hb, hc] = [&a, &b, &c].map(|id| described.find("header", id).unwrap());
    assert_eq!((ha[0] + ha[2], hb[0], hb[0] + hb[2], hc[0]), (x_ab, x_ab + w_ab, x_bc, x_bc + w_bc), "the Panes meet the dividers: {:?}", described.0);

    // The row's second divider, three quarters of the way across the room
    // its parts share, dragged to two thirds: it follows the pointer, its
    // middle under it, and stays there when let go of.
    let room = hc[0] + hc[2] - ha[0] - w_ab - w_bc;
    assert_eq!(x_bc - ha[0] - w_ab, room * 3 / 4, "join halves the Pane joined");
    let to = (ha[0] + w_ab + room * 2 / 3 + w_bc / 2, y_bc + h_bc / 2);
    let middle = |d: &Described, name: &str, across: bool| d.find("divider", name).map(|[x, y, w, h]| if across { x + w / 2 } else { y + h / 2 });
    app.drag_holding((x_bc + w_bc / 2, to.1), to);
    app.describe_until(|d| middle(d, &bc, true) == Some(to.0));
    app.let_go(to);
    let row = sidebar_rows(&ms).remove(0);
    let parts = shares(&row, "row");
    assert!((parts[0] + parts[1] - 2.0 / 3.0).abs() < 0.002, "the Core keeps the divider there: {row}");
    app.settles();
    assert_eq!(middle(&app.describe(), &bc, true), Some(to.0), "the divider stays where it was let go of");

    // The column's divider, a quarter of the way down it. The row's dividers
    // reach the bottom of the room the Panes share.
    let described = app.describe();
    let [x_cd, _, w_cd, h_cd] = described.find("divider", &cd).unwrap();
    let top = described.find("header", &c).unwrap()[1];
    let bottom = described.find("divider", &ab).map(|[_, y, _, h]| y + h).unwrap();
    let to = (x_cd + w_cd / 2, top + (bottom - top - h_cd) / 4 + h_cd / 2);
    app.drag((to.0, described.find("divider", &cd).unwrap()[1] + h_cd / 2), to);
    app.describe_until(|d| middle(d, &cd, false) == Some(to.1));

    // Dragged as far as it goes, a divider leaves each Pane 80 points.
    let described = app.describe();
    let [x_ab, y_ab, w_ab, h_ab] = described.find("divider", &ab).unwrap();
    app.drag((x_ab + w_ab / 2, y_ab + h_ab / 2), (10, y_ab + h_ab / 2));
    app.describe_until(|d| d.find("header", &a).is_some_and(|h| h[2] == 80 * scale));
    let [x_cd, y_cd, w_cd, h_cd] = app.describe().find("divider", &cd).unwrap();
    app.drag((x_cd + w_cd / 2, y_cd + h_cd / 2), (x_cd + w_cd / 2, height + 50));
    app.describe_until(|described| described.find("header", &d).is_some_and(|h| h[1] == bottom - 80 * scale));
    app.settles();
}

#[test]
fn the_sidebar_is_as_wide_as_its_edge_is_dragged_from_its_least_to_its_most_and_a_double_click_puts_it_back() {
    let ms = Moonship::new();
    let shell = open_in(&ms, "orbit", &["sh", "-c", PRINTS_SIZE]);
    let mut app = AppWindow::open_app(&ms);
    // Wide enough for the panel beside every width of the list.
    assert_eq!(app.ask("resize 1440 800"), "ok");
    let (width, height, _) = app.frame(&ms);
    let scale = width / APP_WIDTH;
    // Where the list ends and the card starts, and the middle of the edge
    // between them: none while the list is put away.
    let side = |d: &Described| d.find("edge", "sidebar").and_then(|_| d.find("card", "window")).map(|card| card[0] / scale);
    let edge = |app: &mut AppWindow| app.describe().center("edge", "sidebar");
    let fitted_until = |wanted: &dyn Fn(usize) -> bool| {
        let deadline = patience();
        loop {
            match last_size(&ms, &shell) {
                Some((_, cols)) if wanted(cols) => return cols,
                size => assert!(Instant::now() < deadline, "the Terminal was never fitted so: {size:?}"),
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let described = app.describe_until(|d| d.find("pane", &shell).is_some() && d.find("workspace", "local.orbit").is_some());
    assert_eq!(side(&described), Some(284));
    let [x, y, w, h] = described.find("edge", "sidebar").unwrap();
    // Down to the bar at the bottom, which is the whole window's.
    assert!(x < 284 * scale && x + w > 284 * scale && (y, h) == (0, height - 30 * scale), "{:?}", [x, y, w, h]);
    let cols = fitted_until(&|cols| cols > 90);
    let at = edge(&mut app);
    assert_eq!(app.ask(&format!("mouse move 0 {} {}", at.0, at.1)), "ok");
    assert_eq!(app.ask("pointer"), "ok resize-across");

    // Dragged 40 points right, the edge follows the pointer, with the rows,
    // and the card and its Terminal, fitted anew, come after it; let go of,
    // the width is kept for the next launch.
    let row = described.find("workspace", "local.orbit").unwrap();
    app.drag_holding(at, (at.0 + 40 * scale, at.1));
    let described = app.describe_until(|d| side(d) == Some(324));
    assert_eq!(described.find("workspace", "local.orbit"), Some([row[0], row[1], row[2] + 40 * scale, row[3]]));
    assert_eq!(app.ask("pointer"), "ok resize-across");
    app.let_go((at.0 + 40 * scale, at.1));
    let narrower = fitted_until(&|now| now < cols);
    assert_eq!(app.ask("defaults"), "ok SidebarWidth 324");

    // As far as it goes each way: 400 points, then 240.
    let at = edge(&mut app);
    app.drag(at, (width - 10, at.1));
    app.describe_until(|d| side(d) == Some(400));
    let at = edge(&mut app);
    app.drag(at, (5, at.1));
    app.describe_until(|d| side(d) == Some(240));
    assert_eq!(app.ask("defaults"), "ok SidebarWidth 324\\nSidebarWidth 400\\nSidebarWidth 240");

    // At the top, where a press moves the window, a press on the edge
    // moves the edge alone; a press that moves it nowhere keeps nothing.
    let at = (edge(&mut app).0, 10 * scale);
    app.drag(at, (at.0 + 120 * scale, at.1));
    app.describe_until(|d| side(d) == Some(360));
    assert_eq!(app.ask("moves"), "ok");
    let at = (edge(&mut app).0, 10 * scale);
    app.drag(at, (at.0, height - 10));
    assert_eq!(app.ask("defaults"), "ok SidebarWidth 324\\nSidebarWidth 400\\nSidebarWidth 240\\nSidebarWidth 360");

    // Put away and shown again, it is as wide as it was made.
    for wanted in [None, Some(360)] {
        key(&mut app, "down", 0x0b, COMMAND, ["b", "b", "B"]);
        app.describe_until(|d| side(d) == wanted);
    }

    // In a window with no room for both it is put away; in one that is a
    // little wider it is made narrower, so that the work keeps its least.
    assert_eq!(app.ask("resize 400 700"), "ok");
    app.describe_until(|d| side(d).is_none() && d.find("button", "sidebar").is_some() && d.find("card", "window").is_some_and(|card| card[2] == 388 * scale));
    assert_eq!(app.ask("resize 650 700"), "ok");
    app.describe_until(|d| side(d) == Some(360));
    assert_eq!(app.ask("resize 600 700"), "ok");
    app.describe_until(|d| side(d) == Some(332));
    // The width asked for is kept for a wider window.
    assert_eq!(app.ask("resize 1440 800"), "ok");
    app.describe_until(|d| side(d) == Some(360));

    // A double click puts it back as it starts, and keeps no width.
    let at = edge(&mut app);
    for clicks in [1, 2] {
        assert_eq!(app.ask(&format!("mouse down 0 {} {} {clicks}", at.0, at.1)), "ok");
        assert_eq!(app.ask(&format!("mouse up 0 {} {} {clicks}", at.0, at.1)), "ok");
    }
    app.describe_until(|d| side(d) == Some(284));
    assert!(app.ask("defaults").ends_with("\\nSidebarWidth -"), "{}", app.ask("defaults"));
    fitted_until(&|now| now == cols);
    assert!(narrower < cols);
}

#[test]
fn rows_the_sidebar_holds_whole_are_drawn_once_as_its_edge_is_dragged_across_them() {
    let ms = Moonship::new();
    for n in 1..=10 {
        open_in(&ms, &format!("t{n:02}"), &["sh", "-c", "exec cat"]);
    }
    let mut app = AppWindow::open_app(&ms);
    let (width, _, _) = app.frame(&ms);
    let scale = width / APP_WIDTH;
    app.describe_until(|d| (1..=10).all(|n| d.find("workspace", &format!("local.t{n:02}")).is_some()));
    app.settles();
    // The bytes of glyphs the App has sent the GPU.
    let uploaded = |app: &mut AppWindow| app.ask("stats").split(' ').nth(5).unwrap().to_owned();
    // From its least to its most, a point at a time, each width drawn.
    let (edge, y) = app.describe().center("edge", "sidebar");
    let off = edge as isize - 284 * scale as isize;
    let at = |points: usize| (points * scale) as isize + off;
    assert_eq!(app.ask(&format!("mouse down 0 {edge} {y}")), "ok");
    let across = |app: &mut AppWindow| {
        for points in 241..=400 {
            let drawn = app.frames();
            assert_eq!(app.ask(&format!("mouse drag 0 {} {y}", at(points))), "ok");
            let deadline = patience();
            while app.frames() == drawn {
                assert!(Instant::now() < deadline, "no frame drawn at {points} points");
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    };
    // Once across and back first, for what is cut to its room: the
    // computer's name at the list's foot has a cut for each few points
    // (0.31), each drawn once.
    assert_eq!(app.ask(&format!("mouse drag 0 {} {y}", at(240))), "ok");
    app.frame(&ms);
    across(&mut app);
    assert_eq!(app.ask(&format!("mouse drag 0 {} {y}", at(240))), "ok");
    app.frame(&ms);
    let before = uploaded(&mut app);
    across(&mut app);
    assert_eq!(app.ask(&format!("mouse up 0 {} {y}", at(400))), "ok");
    app.describe_until(|d| d.find("card", "window").is_some_and(|card| card[0] == 400 * scale));
    assert_eq!(uploaded(&mut app), before, "labels were drawn anew for each width");
}

#[test]
fn a_tab_dragged_before_the_pinned_ones_goes_first_of_the_others() {
    let ms = Moonship::new();
    let [a, b, c]: [String; 3] = std::array::from_fn(|_| ms.open(&["sh", "-c", "exec cat"]));
    ms.ok(&["pin", &a]);
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("tab", &c).is_some());
    // The tabs get their names, and so their widths, a moment later.
    app.settles();
    let described = app.describe();
    assert_eq!(tabs(&described)[0], a);
    let [x, y, w, h] = described.find("tab", &a).unwrap();
    let dragging = app.drag(described.center("tab", &c), (x + 4, y + h / 2));
    let room = dragging.find("drop", "2").unwrap_or_else(|| panic!("the App shows where the tab will go: {:?}", dragging.0));
    assert!(room[0] >= x + w, "the room is after the pinned tab: {room:?} {:?}", dragging.0);
    let deadline = patience();
    while sidebar_rows(&ms) != [a.as_str(), &c, &b] {
        assert!(Instant::now() < deadline, "the tab never moved: {:?}", sidebar_rows(&ms));
        std::thread::sleep(Duration::from_millis(10));
    }
    app.settles();
}

#[test]
fn programs_hear_when_keys_go_to_them_and_when_they_no_longer_do() {
    let ms = Moonship::new();
    let program = ["sh", "-c", "printf '\\033[?1004h'; stty raw -echo; printf 'ready\\r\\n'; exec cat -v"];
    let [a, b, c]: [String; 3] = std::array::from_fn(|_| ms.open(&program));
    // A program that did not ask to be told.
    let d = ms.open(&["sh", "-c", "stty raw -echo; printf 'ready\\r\\n'; exec cat -v"]);
    for id in [&a, &b, &c, &d] {
        ms.wait_for_screen(id, |rows| rows[0] == "ready");
    }
    ms.ok(&["join", &b, &a, "right"]);
    ms.ok(&["focus", &a]);
    let mut app = AppWindow::open_app(&ms);
    let described = app.describe_until(|described| described.find("pane", &b).is_some() && described.find("tab", &d).is_some());
    // The window comes to the front: the Pane keys go to hears it.
    assert_eq!(app.ask("focus in"), "ok");
    wait_until_sent(&ms, &a, "^[[I");
    // Keys go to the other Pane: the one they left hears that too.
    app.click_at(described.center("pane", &b));
    wait_until_sent(&ms, &a, "^[[I^[[O");
    wait_until_sent(&ms, &b, "^[[I");
    // Another tab: its Terminal hears it, though it was not on screen; a
    // program that did not ask hears nothing.
    app.click_at(described.center("tab", &d));
    wait_until_sent(&ms, &b, "^[[I^[[O");
    app.click_at(described.center("tab", &c));
    wait_until_sent(&ms, &c, "^[[I");
    assert_eq!(sent(&ms, &d), "", "a program that did not ask is told nothing");
    // The window goes to the back; then keys go elsewhere, which no
    // program hears until the window comes to the front again.
    assert_eq!(app.ask("focus out"), "ok");
    wait_until_sent(&ms, &c, "^[[I^[[O");
    ms.ok(&["focus", &a]);
    app.describe_until(|d| d.find("pane", &a).is_some());
    assert_eq!(app.ask("focus in"), "ok");
    wait_until_sent(&ms, &a, "^[[I^[[O^[[I");
    assert_eq!((sent(&ms, &b), sent(&ms, &c)), ("^[[I^[[O".to_owned(), "^[[I^[[O".to_owned()));
}

#[test]
fn the_pointer_shows_what_it_is_over() {
    let ms = Moonship::new();
    let [a, b]: [String; 2] = std::array::from_fn(|_| ms.open(&["sh", "-c", "exec cat"]));
    // A program that takes the mouse.
    let c = ms.open(&["sh", "-c", "printf '\\033[?1000h'; exec cat"]);
    ms.ok(&["join", &b, &a, "right"]);
    ms.ok(&["join", &c, &b, "down"]);
    let mut app = AppWindow::open_app(&ms);
    let (across, down) = (format!("{a}.right"), format!("{b}.down"));
    let described = app.describe_until(|d| d.find("divider", &down).is_some());
    let row = described.0.iter().find(|(kind, ..)| kind == "workspace").unwrap().1.clone();
    let pointer = |app: &mut AppWindow| app.ask("pointer").strip_prefix("ok ").map(str::to_owned).unwrap_or_default();
    // Where each is then: as a tab gets its name, what follows it moves.
    let mut over = |kind: &str, id: &str| {
        loop {
            let (x, y) = app.describe().center(kind, id);
            assert_eq!(app.ask(&format!("mouse move 0 {x} {y}")), "ok");
            let shown = pointer(&mut app);
            if app.describe().center(kind, id) == (x, y) {
                return shown;
            }
        }
    };
    assert_eq!(over("pane", &a), "text", "over a Terminal's text");
    assert_eq!(over("divider", &across), "resize-across");
    assert_eq!(over("divider", &down), "resize-down");
    assert_eq!(over("workspace", &row), "link");
    assert_eq!(over("button", "new-tab"), "link");
    assert_eq!(over("pane", &c), "arrow", "over a program that takes the mouse");
    // Dragged, a divider keeps its pointer, off it too.
    let [x, y, w, h] = described.find("divider", &across).unwrap();
    let (from, to) = ((x + w / 2, y + h / 2), (x + w / 2 - 200, y + h / 2));
    app.drag_holding(from, to);
    assert_eq!(pointer(&mut app), "resize-across", "while a divider is dragged");
    app.let_go(to);
}

#[test]
fn a_new_label_sends_the_gpu_only_the_rows_it_is_drawn_in() {
    let ms = Moonship::new();
    // What its conversation is called stands in its row and on its tab.
    let script = r"printf '\033]7501;state=working:app=test-agent:msg=UmVhZGluZyBmaWxlcw\033\\'; read x;
        printf '\033]0;Writing tests\007'; read x";
    let agent = ms.open(&["sh", "-c", script]);
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("tab", &agent).is_some());
    app.settles();
    let uploaded = |app: &mut AppWindow| -> u64 {
        let stats = app.ask("stats");
        stats.split(' ').nth(5).and_then(|word| word.parse().ok()).unwrap_or_else(|| panic!("no bytes uploaded in {stats}"))
    };
    let (before, frames, stood) = (uploaded(&mut app), app.frames(), app.ask("describe"));
    ms.ok(&["write", &agent, "\r"]);
    let deadline = patience();
    while app.frames() == frames {
        assert!(Instant::now() < deadline, "the new name is never drawn");
        std::thread::sleep(Duration::from_millis(10));
    }
    app.settles();
    let sent = uploaded(&mut app) - before;
    // The smallest atlas is 512 pixels square, a byte each; a label a few
    // dozen pixels tall is a small part of it.
    assert!(sent > 0, "the new label is sent");
    if sent >= 512 * 512 / 4 {
        let shown = app.ask("describe");
        let new: Vec<&str> = shown.split("\\n").filter(|line| !stood.contains(line)).collect();
        panic!("{sent} bytes sent for one label; new in the window:\n{}", new.join("\n"));
    }
}

#[test]
fn text_drawn_before_the_glyphs_outgrow_their_atlas_still_shows_after() {
    let ms = Moonship::new();
    // Then, on a key, more different characters than the smallest atlas
    // holds: 600 ideographs, each two cells wide.
    let ideographs: String = (0x4e00..0x4e00 + 600).filter_map(char::from_u32).collect();
    let script = r#"printf '\033[?25lThe quick brown fox'; read x; printf '%s' "$1"; read x"#;
    let id = ms.open(&["sh", "-c", script, "sh", &ideographs]);
    ms.wait_for_screen(&id, |rows| rows[0] == "The quick brown fox");
    let cell = Picture::render(&ms, &id, 80, 24).cell;
    let mut app = AppWindow::open_app(&ms);
    let pane = app.describe_until(|d| d.find("pane", &id).is_some()).find("pane", &id).unwrap();
    app.shows_as_rendered(&ms, &id, pane, cell);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains('\u{4e00}')));
    app.shows_as_rendered(&ms, &id, pane, cell);
}

#[test]
fn command_j_shows_the_agents_that_wait_for_you_one_after_another() {
    let ms = Moonship::new();
    let blocked = r"printf '\033]7501;state=working:app=test-agent\033\\'; read x; printf '\033]7501;state=blocked:kind=permission\033\\'; read x";
    let done = r"printf '\033]7501;state=working:app=test-agent\033\\'; read x; printf '\033]7501;state=done\033\\'; read x";
    let shell = ms.open(&["sh", "-c", "exec cat"]);
    let a = ms.open(&["sh", "-c", blocked]);
    let b = ms.open(&["sh", "-c", done]);
    ms.ok(&["focus", &shell]);
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("tab", &b).is_some());
    // With none waiting, ⌘J shows nothing else.
    assert_eq!(app.ask("show-waiting-agent"), "ok");
    app.settles();
    assert!(ms.ok(&["layout"]).contains(&format!("focus {shell}\n")));
    // b comes to need you first, but it is only done: ⌘J goes to a, which
    // asks, and then to b, each seen as it is shown.
    ms.ok(&["write", &b, "\r"]);
    ms.ok(&["write", &a, "\r"]);
    let unseen = |layout: &str| -> Vec<String> {
        layout.lines().find_map(|line| line.strip_prefix("unseen ")).map(|ids| ids.split(' ').map(str::to_owned).collect()).unwrap_or_default()
    };
    // The window hears it a moment after the Core says it.
    wait_for_layout(&ms, |l| unseen(l) == [a.clone(), b.clone()]);
    app.settles();
    // ⌘J itself, through the menus, on a U.S. keyboard and a Turkish one.
    assert_eq!(app.ask("layout com.apple.keylayout.US"), "ok");
    key(&mut app, "down", 0x26, COMMAND, ["j", "j", "J"]);
    wait_for_layout(&ms, |l| l.contains(&format!("focus {a}\n")) && unseen(l) == [b.clone()]);
    app.settles();
    assert_eq!(app.ask("layout com.apple.keylayout.Turkish-QWERTY-PC"), "ok");
    key(&mut app, "down", 0x26, COMMAND, ["j", "j", "J"]);
    wait_for_layout(&ms, |l| l.contains(&format!("focus {b}\n")) && unseen(l).is_empty());
    // None waits now: ⌘J leaves b shown.
    assert_eq!(app.ask("show-waiting-agent"), "ok");
    app.settles();
    assert!(ms.ok(&["layout"]).contains(&format!("focus {b}\n")));
}

/// What Search shows, if it does: the text typed, its rows as they read,
/// and the one chosen.
fn found(app: &mut AppWindow) -> Option<(String, Vec<String>, Option<String>)> {
    let scene = described_text(app);
    scene.lines().find(|line| line.starts_with("search "))?;
    let typed = scene.lines().find_map(|line| line.strip_prefix("picker card ")).and_then(|line| line.split_once(" text ")).unwrap().1;
    let rows = scene.lines().filter_map(|line| line.strip_prefix("pick ")?.splitn(6, ' ').nth(5));
    let chosen = rows.clone().find_map(|row| row.strip_prefix("chosen "));
    Some((typed.to_owned(), rows.map(|row| row.strip_prefix("chosen ").unwrap_or(row).to_owned()).collect(), chosen.map(str::to_owned)))
}

#[test]
fn command_p_finds_a_terminal_by_what_is_typed_and_shows_it() {
    let ms = Moonship::new();
    let titled = |folder: &str, title: &str| open_in(&ms, folder, &["sh", "-c", &format!(r"printf '\033]0;{title}\007'; exec cat")]);
    let shell = titled("orbit", "zsh");
    let dev = titled("orbit", "npm run dev");
    let login = titled("atlas", "Fix the login page");
    ms.ok(&["focus", &shell]);
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("workspace", "local.atlas").is_some() && d.find("pane", &shell).is_some());
    type Shown<'a> = Option<(&'a str, &'a [String], Option<&'a str>)>;
    let until = |app: &mut AppWindow, wanted: &dyn Fn(Shown) -> bool| {
        let deadline = patience();
        loop {
            let shown = found(app);
            if wanted(shown.as_ref().map(|(typed, rows, chosen)| (typed.as_str(), rows.as_slice(), chosen.as_deref()))) {
                return;
            }
            assert!(Instant::now() < deadline, "Search shows {shown:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let typed = |app: &mut AppWindow, text: &str| {
        for c in text.chars() {
            let code = match c { 'd' => 0x02, 'e' => 0x0e, 'v' => 0x09, 'l' => 0x25, 'o' => 0x1f, 'g' => 0x05, 'z' => 0x06, 'q' => 0x0c, _ => panic!("{c}") };
            key(app, "down", code, 0, [&c.to_string(), &c.to_string(), &c.to_uppercase().to_string()]);
        }
    };
    let command_p = |app: &mut AppWindow| key(app, "down", 0x23, COMMAND, ["p", "p", "P"]);
    let focus = |ms: &Moonship, id: &str| wait_for_layout(ms, |l| l.contains(&format!("focus {id}\n")));
    // ⌘P: the workspaces, the one to go to first.
    assert_eq!(app.ask("layout com.apple.keylayout.US"), "ok");
    command_p(&mut app);
    until(&mut app, &|shown| shown.is_some_and(|(typed, rows, chosen)| typed.is_empty() && rows == ["atlas", "orbit"] && chosen == Some("atlas")));
    // What is typed narrows them, and goes to no program: a tab is found
    // by its name, before what else has the same letters.
    typed(&mut app, "dev");
    until(&mut app, &|shown| shown.is_some_and(|(typed, _, chosen)| typed == "dev" && chosen == Some("npm run dev | orbit")));
    // Return shows the one chosen and puts Search away.
    key(&mut app, "down", 0x24, 0, RETURN);
    focus(&ms, &dev);
    until(&mut app, &|shown| shown.is_none());
    assert!(!ms.ok(&["read", &shell]).contains("dev"), "nothing typed reached the shell");
    // Down chooses the next; escape puts it away and shows nothing else.
    command_p(&mut app);
    until(&mut app, &|shown| shown.is_some());
    key(&mut app, "down", 0x7d, 0, ["\u{f701}"; 3]);
    until(&mut app, &|shown| shown.is_some_and(|(_, _, chosen)| chosen == Some("orbit")));
    key(&mut app, "down", 0x35, 0, ESCAPE);
    until(&mut app, &|shown| shown.is_none());
    focus(&ms, &dev);
    // Nothing matches: no row, and Return does nothing; delete takes the
    // words back. ⌘P again puts it away.
    command_p(&mut app);
    typed(&mut app, "zzq");
    until(&mut app, &|shown| shown.is_some_and(|(typed, rows, chosen)| typed == "zzq" && rows.is_empty() && chosen.is_none()));
    key(&mut app, "down", 0x24, 0, RETURN);
    until(&mut app, &|shown| shown.is_some_and(|(typed, ..)| typed == "zzq"));
    key(&mut app, "down", 0x33, COMMAND, ["\u{7f}"; 3]);
    until(&mut app, &|shown| shown.is_some_and(|(typed, rows, _)| typed.is_empty() && rows.len() == 2));
    command_p(&mut app);
    until(&mut app, &|shown| shown.is_none());
    // On a Turkish keyboard too, and a click on a row shows its Terminal.
    assert_eq!(app.ask("layout com.apple.keylayout.Turkish-QWERTY-PC"), "ok");
    command_p(&mut app);
    typed(&mut app, "log");
    until(&mut app, &|shown| shown.is_some_and(|(_, _, chosen)| chosen == Some("Fix the login page | atlas")));
    let row = described_text(&mut app).lines().find(|line| line.starts_with("pick ") && line.ends_with("Fix the login page | atlas")).map(|line| line.split(' ').nth(1).unwrap().to_owned()).unwrap();
    let at = app.describe().center("pick", &row);
    app.click_at(at);
    focus(&ms, &login);
    until(&mut app, &|shown| shown.is_none());
    // A click beside it puts it away.
    command_p(&mut app);
    until(&mut app, &|shown| shown.is_some());
    app.click_at((2, 2));
    until(&mut app, &|shown| shown.is_none());
    focus(&ms, &login);
}

#[test]
fn back_and_forward_retrace_the_terminals_keys_went_to_as_a_browser_its_pages() {
    let ms = Moonship::new();
    let titled = |title: &str| ms.open(&["sh", "-c", &format!(r"printf '\033]0;{title}\007'; exec cat")]);
    let [a, b, c, d] = ["one", "two", "three", "four"].map(titled);
    // Panes of one Split are steps too.
    ms.ok(&["join", &c, &b, "right"]);
    ms.ok(&["focus", &a]);
    let mut app = AppWindow::open_app(&ms);
    window_called(&mut app, "one");
    let command = |app: &mut AppWindow, menu: &str, title: &str| {
        let number = menu_command(app, menu, title);
        assert_eq!(app.ask(&format!("command {number}")), "ok");
    };
    // Keys go where they are sent, the App and the Core agreeing.
    let at = |app: &mut AppWindow, id: &str, title: &str| {
        window_called(app, title);
        wait_for_layout(&ms, |layout| layout.contains(&format!("focus {id}\n")));
    };
    let back = |app: &mut AppWindow| command(app, "Go", "Back");
    let forward = |app: &mut AppWindow| command(app, "Go", "Forward");
    // At either end, nothing moves.
    let stays = |app: &mut AppWindow, id: &str, title: &str| {
        std::thread::sleep(Duration::from_millis(200));
        at(app, id, title);
    };
    command(&mut app, "Go", "Next Tab");
    at(&mut app, &b, "two");
    command(&mut app, "Go", "Pane on the Right");
    at(&mut app, &c, "three");
    command(&mut app, "Go", "Next Tab");
    at(&mut app, &d, "four");
    back(&mut app);
    at(&mut app, &c, "three");
    back(&mut app);
    at(&mut app, &b, "two");
    back(&mut app);
    at(&mut app, &a, "one");
    back(&mut app);
    stays(&mut app, &a, "one");
    forward(&mut app);
    at(&mut app, &b, "two");
    forward(&mut app);
    at(&mut app, &c, "three");
    // A step of its own drops what Back left ahead: the trail is
    // one, two, three, two.
    command(&mut app, "Go", "Pane on the Left");
    at(&mut app, &b, "two");
    forward(&mut app);
    stays(&mut app, &b, "two");
    // Keys sent from outside the App are a step as well.
    ms.ok(&["focus", &d]);
    at(&mut app, &d, "four");
    back(&mut app);
    at(&mut app, &b, "two");
    back(&mut app);
    at(&mut app, &c, "three");
    // A Terminal closed leaves the trail: one, three, four.
    ms.ok(&["close", &b]);
    app.describe_until(|described| described.find("tab", &b).is_none());
    back(&mut app);
    at(&mut app, &a, "one");
    back(&mut app);
    stays(&mut app, &a, "one");
    for (id, title) in [(&c, "three"), (&d, "four")] {
        forward(&mut app);
        at(&mut app, id, title);
    }
    forward(&mut app);
    stays(&mut app, &d, "four");
    // ⌥⌘[ and ⌥⌘], also on the keys of a Turkish keyboard, which type ğ
    // and ü there.
    for (layout, left, right) in [
        ("com.apple.keylayout.US", ["“", "[", "{"], ["‘", "]", "}"]),
        ("com.apple.keylayout.Turkish-QWERTY-PC", ["ğ", "ğ", "Ğ"], ["ü", "ü", "Ü"]),
    ] {
        assert_eq!(app.ask(&format!("layout {layout}")), "ok");
        key(&mut app, "down", 0x21, COMMAND | OPTION, left);
        at(&mut app, &c, "three");
        key(&mut app, "down", 0x1e, COMMAND | OPTION, right);
        at(&mut app, &d, "four");
    }
}

#[test]
fn the_window_is_called_after_the_terminal_with_keys() {
    let ms = Moonship::new();
    let first = ms.open(&["sh", "-c", "printf '\\033]0;first title\\007'; exec cat"]);
    let second = ms.open(&["sh", "-c", "printf '\\033]0;second title\\007'; exec cat"]);
    ms.ok(&["focus", &first]);
    let mut app = AppWindow::open_app(&ms);
    // As Terminal.app's, Ghostty's and iTerm2's: what Mission Control, the
    // Window menu and VoiceOver call it.
    let called = |app: &mut AppWindow, title: &str| {
        let deadline = patience();
        while app.ask("window-title") != format!("ok {title}") {
            assert!(Instant::now() < deadline, "the window is called {}, not {title}", app.ask("window-title"));
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    called(&mut app, "first title");
    ms.ok(&["focus", &second]);
    called(&mut app, "second title");
    // A program that names its Terminal anew names the window.
    ms.ok(&["write", &second, "\u{1b}]0;renamed\u{7}\n"]);
    called(&mut app, "renamed");
}

#[cfg(target_os = "macos")]
#[test]
fn secure_keyboard_entry_holds_the_keys_only_while_the_window_has_them() {
    let ms = Moonship::new();
    let mut app = AppWindow::open_app(&ms);
    // As it stood before a new library opened none: with a shell.
    first_shell(&mut app);
    // In the App's menu, under Settings, as Terminal.app's, iTerm2's and
    // Ghostty's; off at first, as nothing was remembered for a test.
    let menus = app.ask("menus");
    let menus = menus.strip_prefix("ok ").unwrap().replace("\\n", "\n");
    let app_menu: Vec<&str> = menus.lines().skip_while(|line| *line != "menu Moonship").skip(1).take_while(|line| !line.starts_with("menu ")).collect();
    let at = app_menu.iter().position(|line| line.starts_with("item Secure Keyboard Entry\tcommand:\t\t0\t")).expect("Secure Keyboard Entry");
    assert_eq!(app_menu[at - 1], "separator", "{app_menu:#?}");
    assert!(app_menu[at - 2].starts_with("item Set Up Your Agents…\t"), "{app_menu:#?}");
    assert!(app_menu[at - 3].starts_with("item Agents…\t"), "{app_menu:#?}");
    let tag = app_menu[at].split('\t').nth(4).unwrap().to_owned();
    assert_eq!(app.ask("menu-checked secure-keyboard-entry"), "ok false");
    assert_eq!(app.ask("secure-keyboard"), "ok asked false held false");
    // Asked for while the window has the keys: they are held at once, and
    // the item is checked.
    assert_eq!(app.ask("focus in"), "ok");
    assert_eq!(app.ask(&format!("command {tag}")), "ok");
    assert_eq!(app.ask("menu-checked secure-keyboard-entry"), "ok true");
    assert_eq!(app.ask("secure-keyboard"), "ok asked true held true");
    // Let go while another window has the keys, as it would keep them from
    // every other app; held again on coming back.
    assert_eq!(app.ask("focus out"), "ok");
    assert_eq!(app.ask("secure-keyboard"), "ok asked true held false");
    assert_eq!(app.ask("focus in"), "ok");
    assert_eq!(app.ask("secure-keyboard"), "ok asked true held true");
    // Turned off: let go, and unchecked.
    assert_eq!(app.ask(&format!("command {tag}")), "ok");
    assert_eq!(app.ask("menu-checked secure-keyboard-entry"), "ok false");
    assert_eq!(app.ask("secure-keyboard"), "ok asked false held false");
    // Asked for while away: held only once the window has the keys.
    assert_eq!(app.ask("focus out"), "ok");
    assert_eq!(app.ask(&format!("command {tag}")), "ok");
    assert_eq!(app.ask("secure-keyboard"), "ok asked true held false");
    assert_eq!(app.ask("focus in"), "ok");
    assert_eq!(app.ask("secure-keyboard"), "ok asked true held true");
}

#[cfg(target_os = "macos")]
#[test]
fn the_menus_are_a_mac_apps_with_full_screen_services_and_help() {
    let ms = Moonship::new();
    let mut app = AppWindow::open_app(&ms);
    // As it stood before a new library opened none: with a shell.
    first_shell(&mut app);
    let menus = app.ask("menus");
    let menus = menus.strip_prefix("ok ").unwrap().replace("\\n", "\n");
    let menu = |title: &str| -> Vec<String> {
        menus.lines().skip_while(|line| line.split('\t').next() != Some(&format!("menu {title}"))).skip(1).take_while(|line| !line.starts_with("menu ")).map(str::to_owned).collect()
    };
    let has = |title: &str, start: &str| menu(title).iter().any(|line| line.starts_with(start));
    // What is made first in File, what is gone to in Go.
    assert!(has("File", "item New Work…\tcommand:\tn\t100000\t"), "{:#?}", menu("File"));
    assert!(has("File", "item New Tab\tcommand:\tt\t100000\t") && has("File", "item Close Tab\tcommand:\tw\t100000\t"), "{:#?}", menu("File"));
    assert!(has("Go", "item Search…\tcommand:\tp\t100000\t") && has("Go", "item Next Waiting Agent\tcommand:\tj\t100000\t"), "{:#?}", menu("Go"));
    assert!(has("Go", "item Connect a Phone…\tcommand:\t"), "{:#?}", menu("Go"));
    assert!(has("View", "item Changes\tcommand:\tg\t180000\t"), "{:#?}", menu("View"));
    // As every Mac app's: the App's menu offers the Services, ...
    assert!(menus.contains("submenu Services\tservices"), "{menus}");
    // ... the View menu full screen, with ⌃⌘F, for a window that may take
    // it, ...
    assert!(has("View", "item Enter Full Screen\ttoggleFullScreen:\tf\t140000\t"), "{:#?}", menu("View"));
    let behavior = app.ask("collection-behavior");
    let behavior = usize::from_str_radix(behavior.strip_prefix("ok ").unwrap(), 16).unwrap();
    assert_ne!(behavior & 0x80, 0, "{behavior:x}");
    // ... the Window menu is AppKit's to list the window in, with Zoom and
    // Bring All to Front, ...
    assert!(menus.lines().any(|line| line == "menu Window\twindows"), "{menus}");
    assert!(has("Window", "item Zoom\tperformZoom:\t\t"), "{:#?}", menu("Window"));
    assert!(has("Window", "item Bring All to Front\tarrangeInFront:\t\t"), "{:#?}", menu("Window"));
    // ... and the Help menu searches the menus, and leads to the README.
    assert!(menus.lines().any(|line| line == "menu Help\thelp"), "{menus}");
    let help = menu("Help").into_iter().find(|line| line.starts_with("item Moonship Help\tcommand:\t")).expect("Moonship Help");
    let tag = help.split('\t').nth(4).unwrap();
    assert_eq!(app.ask(&format!("command {tag}")), "ok");
    assert_eq!(app.ask("links"), "ok https://github.com/burakgon/moonship#readme");
}

#[test]
fn the_sidebar_is_put_away_and_shown_again_with_command_b_and_with_command_slash() {
    let ms = Moonship::new();
    let id = open_in(&ms, "orbit", &["sh", "-c", "exec cat"]);
    let mut app = AppWindow::open_app(&ms);
    let listed = |d: &Described| d.find("workspace", "local.orbit").is_some();
    let described = app.describe_until(|d| listed(d) && d.find("pane", &id).is_some());
    let shown = described.find("pane", &id).unwrap();
    assert_eq!(app.ask("menu-title toggle-sidebar"), "ok Hide Sidebar");
    // The list goes, and the Terminal takes its room. A button in the
    // strip, right of the window's own, brings it back.
    key(&mut app, "down", 0x0b, COMMAND, ["b", "b", "B"]);
    let described = app.describe_until(|d| !listed(d));
    let hidden = described.find("pane", &id).unwrap();
    assert!(described.find("button", "new-workspace").is_none() && described.find("button", "sidebar").is_some());
    assert!(hidden[0] < shown[0] && hidden[2] > shown[2], "wider, from further left: {hidden:?} against {shown:?}");
    assert_eq!((hidden[1], hidden[3]), (shown[1], shown[3]));
    assert_eq!(app.ask("menu-title toggle-sidebar"), "ok Show Sidebar");
    // Where the list was, a right click is the Terminal's.
    right_click(&mut app, (hidden[0] + 20, hidden[1] + hidden[3] / 2), "");
    assert_eq!(context_shown(&mut app)[0], "Paste");
    // A new Terminal is shown with the list still put away.
    assert_eq!(app.ask("new-terminal"), "ok");
    wait_for_layout(&ms, |layout| !layout.contains(&format!("focus {id}\n")));
    let described = app.describe_until(|d| d.0.iter().any(|(kind, shown, _)| kind == "pane" && *shown != id));
    assert!(!listed(&described), "{:?}", described.0);
    // The other key, on a U.S. keyboard, and on a Turkish one, where / is
    // Shift and 7.
    for (layout, code, held, typed) in [("US", 0x2c, COMMAND, ["/", "/", "?"]), ("Turkish-QWERTY-PC", 0x1a, COMMAND | SHIFT, ["/", "7", "/"])] {
        assert_eq!(app.ask(&format!("layout com.apple.keylayout.{layout}")), "ok");
        key(&mut app, "down", code, held, typed);
        app.describe_until(listed);
        key(&mut app, "down", code, held, typed);
        app.describe_until(|d| !listed(d));
    }
    let described = app.describe();
    app.click_at(described.center("button", "sidebar"));
    app.describe_until(listed);
    assert_eq!(app.ask("menu-title toggle-sidebar"), "ok Hide Sidebar");
}

/// The titles of the menu a right click showed last, in order.
fn context_shown(app: &mut AppWindow) -> Vec<String> {
    let described = app.ask("describe");
    let text = described.strip_prefix("ok").unwrap().trim_start().replace("\\n", "\n");
    text.lines().filter_map(|line| line.strip_prefix("context ")).map(|rest| rest.splitn(6, ' ').nth(5).unwrap().to_owned()).collect()
}

#[test]
fn a_right_click_shows_what_can_be_done_where_no_program_takes_the_mouse() {
    let ms = Moonship::new();
    let shell = ms.open(&["sh", "-c", "printf 'some words\\n'; exec cat"]);
    let mouse = ms.open(&["sh", "-c", r"printf '\033[?1000h'; exec cat"]);
    ms.ok(&["focus", &shell]);
    let mut app = AppWindow::open_app(&ms);
    let described = app.describe_until(|d| d.find("pane", &shell).is_some() && d.find("tab", &mouse).is_some());
    ms.wait_for_screen(&shell, |rows| rows.contains(&"some words"));
    let (x, y) = described.center("pane", &shell);
    // On a Pane: what Ghostty and Terminal.app offer, and what finds in it;
    // Copy only with something selected.
    right_click(&mut app, (x, y), "");
    let pane_menu = ["Paste", "Select All", "Find…", "Copy Mode", "Clear Scrollback", "Split Right", "Split Down", "Close"];
    assert_eq!(context_shown(&mut app), pane_menu);
    assert_eq!(app.ask("select-all"), "ok");
    right_click(&mut app, (x, y), "");
    assert_eq!(context_shown(&mut app)[..2], ["Copy", "Paste"]);
    // A click with Control is a right click on a Mac.
    assert_eq!(app.ask("context-choose Paste"), "error no command in the menu: Paste");
    assert_eq!(app.ask(&format!("mouse down 0 {x} {y} 1 control")), "ok");
    assert_eq!(app.ask(&format!("mouse up 0 {x} {y} 1 control")), "ok");
    #[cfg(target_os = "linux")]
    {
        assert!(context_shown(&mut app).is_empty());
        right_click(&mut app, (x, y), "");
    }
    assert!(context_shown(&mut app).contains(&"Close".to_owned()));
    // Its commands act on that Pane.
    assert_eq!(app.ask("context-choose Split Down"), "ok");
    let layout = wait_for_layout(&ms, |layout| layout.starts_with("split column("));
    assert!(layout.starts_with(&format!("split column({shell}:1,")), "{layout}");
    // A right click on a Pane keys do not go to gives them to it first, so
    // what is chosen acts on it.
    let below = layout.split(['(', ',', ':']).nth(3).unwrap().to_owned();
    let focused = |layout: &str| layout.lines().find_map(|line| line.strip_prefix("focus ")).unwrap().to_owned();
    let (other, at) = match focused(&layout) == shell {
        true => (below.clone(), "below"),
        false => (shell.clone(), "shell"),
    };
    let described = app.describe_until(|d| d.find("pane", &shell).is_some() && d.find("pane", &below).is_some());
    right_click(&mut app, described.center("pane", &other), "");
    assert!(!context_shown(&mut app).is_empty(), "a menu on the {at} Pane");
    wait_for_layout(&ms, |layout| focused(layout) == other);
    // A program that takes the mouse is given the right click: no menu,
    // unless Shift is held.
    ms.ok(&["focus", &mouse]);
    let described = app.describe_until(|d| d.find("pane", &mouse).is_some() && d.find("pane", &shell).is_none());
    let at = described.center("pane", &mouse);
    right_click(&mut app, at, "");
    assert!(context_shown(&mut app).is_empty());
    ms.wait_for_screen(&mouse, |rows| rows.iter().any(|row| row.contains("^[[M")));
    right_click(&mut app, at, "shift");
    assert_eq!(context_shown(&mut app), pane_menu);
}

#[test]
fn what_you_look_at_does_not_wait_for_you() {
    let ms = Moonship::new();
    let script = r"printf '\033]7501;state=working:app=test-agent\033\\'; while read x; do printf '\033]7501;state=done\033\\'; read x; printf '\033]7501;state=working\033\\'; done";
    let a = ms.open(&["sh", "-c", script]);
    let b = ms.open(&["sh", "-c", script]);
    ms.ok(&["join", &b, &a, "right"]);
    ms.ok(&["focus", &a]);
    let unseen = |ms: &Moonship| -> Vec<String> {
        let layout = ms.ok(&["layout"]);
        layout.lines().find_map(|line| line.strip_prefix("unseen ")).map(|ids| ids.split(' ').map(str::to_owned).collect()).unwrap_or_default()
    };
    let status = |id: &str, wanted: &str| {
        let deadline = patience();
        while !ms.ok(&["status"]).contains(&format!("{id}\t{wanted}\t")) {
            assert!(Instant::now() < deadline, "{id} never {wanted}");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("pane", &b).is_some());
    assert_eq!(app.ask("focus in"), "ok");
    // a has the keys of the window at the front: done, it is seen.
    ms.ok(&["write", &a, "\r"]);
    status(&a, "done");
    wait_for_layout(&ms, |_| !unseen(&ms).contains(&a));
    app.settles();
    assert!(!unseen(&ms).contains(&a));
    // b is shown, but keys go to a: done, it waits.
    ms.ok(&["write", &b, "\r"]);
    wait_for_layout(&ms, |_| unseen(&ms).contains(&b));
    // With the window at the back, nothing is looked at: a waits too,
    // until the window comes to the front again.
    assert_eq!(app.ask("focus out"), "ok");
    ms.ok(&["write", &a, "\r"]);
    status(&a, "working");
    ms.ok(&["write", &a, "\r"]);
    wait_for_layout(&ms, |_| unseen(&ms).contains(&a));
    assert_eq!(app.ask("focus in"), "ok");
    wait_for_layout(&ms, |_| !unseen(&ms).contains(&a));
    assert!(unseen(&ms).contains(&b), "b, not looked at, still waits");
}

/// The Alerts an App in control mode would have sounded, a line each:
/// `<sound> <id> ...`, the Terminals each was for; and when each sounded.
fn alerts_and_times(app: &mut AppWindow) -> (Vec<String>, Vec<std::time::SystemTime>) {
    let reply = app.ask("alerts");
    let text = reply.strip_prefix("ok").unwrap_or_else(|| panic!("alerts: {reply}")).trim_start().replace("\\n", "\n");
    text.lines()
        .filter(|line| !line.is_empty())
        .map(|line| {
            let (alert, when) = line.rsplit_once(" @").unwrap_or_else(|| panic!("no time in {line}"));
            (alert.to_owned(), std::time::UNIX_EPOCH + Duration::from_millis(when.parse().unwrap()))
        })
        .unzip()
}

fn alerts(app: &mut AppWindow) -> Vec<String> {
    alerts_and_times(app).0
}

fn alerts_until(app: &mut AppWindow, count: usize) -> Vec<String> {
    let deadline = patience();
    loop {
        let heard = alerts(app);
        if heard.len() >= count {
            return heard;
        }
        assert!(Instant::now() < deadline, "only {heard:?} sounded, not {count}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn wait_for_status(ms: &Moonship, id: &str, wanted: &str) {
    let deadline = patience();
    while !ms.ok(&["status"]).contains(&format!("{id}\t{wanted}\t")) {
        assert!(Instant::now() < deadline, "{id} never {wanted}: {}", ms.ok(&["status"]));
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// An Agent that is working, then blocked at each line it reads, and
/// working again at the next; or done.
const BLOCKS: &str = r"printf '\033]7501;state=working:app=test-agent\033\\'; while read x; do printf '\033]7501;state=blocked:kind=permission\033\\'; read x; printf '\033]7501;state=working\033\\'; done";
const DONES: &str = r"printf '\033]7501;state=working:app=test-agent\033\\'; while read x; do printf '\033]7501;state=done\033\\'; read x; printf '\033]7501;state=working\033\\'; done";

#[test]
fn an_alert_sounds_when_an_agent_comes_to_need_you_unless_you_see_it() {
    let ms = Moonship::new();
    // Blocked before the App opens: it waits for you, but nothing sounds.
    let early = ms.open(&["sh", "-c", r"printf '\033]7501;state=blocked:kind=question:app=test-agent\033\\'; read x"]);
    let [a, b, off]: [String; 3] = std::array::from_fn(|_| ms.open(&["sh", "-c", BLOCKS]));
    ms.ok(&["join", &b, &a, "right"]);
    ms.ok(&["focus", &a]);
    wait_for_status(&ms, &early, "blocked");
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("tab", &early).is_some() && d.find("pane", &b).is_some());
    app.hears_of_all();
    assert_eq!(app.ask("focus in"), "ok");
    // Out of sight, an Agent that comes to need you sounds.
    ms.ok(&["write", &off, "\r"]);
    assert_eq!(alerts_until(&mut app, 1), [format!("blocked {off}")]);
    // On screen with the window at the front, you see it: nothing sounds,
    // though shown without keys, it waits for you.
    ms.ok(&["write", &b, "\r"]);
    ms.ok(&["write", &a, "\r"]);
    wait_for_layout(&ms, |layout| layout.lines().any(|line| line.starts_with("unseen ") && line.split(' ').any(|id| id == b)));
    wait_for_status(&ms, &a, "blocked");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(alerts(&mut app).len(), 1, "{:?}", alerts(&mut app));
    // With the window at the back, it sounds wherever it is.
    assert_eq!(app.ask("focus out"), "ok");
    ms.ok(&["write", &b, "\r"]);
    wait_for_status(&ms, &b, "working");
    ms.ok(&["write", &b, "\r"]);
    assert_eq!(alerts_until(&mut app, 2)[1], format!("blocked {b}"));
    // A Terminal opened after the App, its Agent needing you at once,
    // sounds.
    let late = ms.open(&["sh", "-c", r"printf '\033]7501;state=done:app=test-agent\033\\'; read x"]);
    assert_eq!(alerts_until(&mut app, 3)[2], format!("done {late}"));
}

#[test]
fn alerts_that_come_together_sound_once_as_the_most_urgent() {
    let ms = Moonship::new();
    let a = ms.open(&["sh", "-c", DONES]);
    let b = ms.open(&["sh", "-c", BLOCKS]);
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("tab", &b).is_some());
    app.hears_of_all();
    let (deadline, mut before, mut together, mut soon) = (patience(), 0, 0, false);
    while together < 2 || !soon {
        wait_for_status(&ms, &a, "working");
        wait_for_status(&ms, &b, "working");
        let written = std::time::SystemTime::now();
        ms.ok(&["write", &a, "\r"]);
        ms.ok(&["write", &b, "\r"]);
        // Nothing asks the App anything meanwhile: it sounds of itself, as
        // soon as it has waited for what comes with it.
        std::thread::sleep(Duration::from_millis(700));
        let one = |heard: &[String]| *heard == [format!("blocked {a} {b}")];
        // A busy computer has them ask apart, or it sounds late, and not
        // each time.
        let apart = |heard: &[String]| *heard == [format!("done {a}"), format!("blocked {b}")] || *heard == [format!("blocked {b}"), format!("done {a}")];
        let mut told = alerts_and_times(&mut app);
        while !one(&told.0[before..]) && !apart(&told.0[before..]) {
            assert!(Instant::now() < deadline, "{:?}", &told.0[before..]);
            std::thread::sleep(Duration::from_millis(20));
            told = alerts_and_times(&mut app);
        }
        let after = told.1[before].duration_since(written).unwrap();
        assert!(after >= Duration::from_millis(150) && Instant::now() < deadline, "sounded {after:?} after: {:?}", told.0);
        if one(&told.0[before..]) {
            together += 1;
            soon |= after < Duration::from_millis(450);
        }
        before = told.0.len();
        ms.ok(&["write", &a, "\r"]);
        ms.ok(&["write", &b, "\r"]);
    }
}

#[test]
fn an_alert_sounds_once_across_a_handoff_and_a_core_crash() {
    let ms = Moonship::new();
    let a = ms.open(&["sh", "-c", BLOCKS]);
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("tab", &a).is_some());
    app.hears_of_all();
    wait_for_status(&ms, &a, "working");
    let needs_you = |app: &mut AppWindow, count: usize| {
        ms.ok(&["write", &a, "\r"]);
        wait_for_status(&ms, &a, "working");
        ms.ok(&["write", &a, "\r"]);
        assert_eq!(alerts_until(app, count)[count - 1], format!("blocked {a}"));
    };
    ms.ok(&["write", &a, "\r"]);
    assert_eq!(alerts_until(&mut app, 1), [format!("blocked {a}")]);
    // The next Core tells the App all again: nothing sounds again, and the
    // next time the Agent needs you, it sounds.
    let core = ms.core_pid();
    ms.ok(&["handoff"]);
    assert_eq!(ms.core_pid(), core);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(alerts(&mut app).len(), 1, "{:?}", alerts(&mut app));
    needs_you(&mut app, 2);
    let crashed = ms.core_pid();
    assert!(Command::new("kill").args(["-9", crashed.trim()]).status().unwrap().success());
    wait_for_status(&ms, &a, "blocked");
    assert_ne!(ms.core_pid(), crashed);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(alerts(&mut app).len(), 2, "{:?}", alerts(&mut app));
    needs_you(&mut app, 3);
}

#[test]
fn the_dock_counts_the_agents_that_need_you() {
    let ms = Moonship::new();
    let [a, b]: [String; 2] = std::array::from_fn(|_| ms.open(&["sh", "-c", BLOCKS]));
    let shell = ms.open(&["sh", "-c", "exec cat"]);
    ms.ok(&["focus", &shell]);
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("tab", &shell).is_some());
    let badge = |app: &mut AppWindow| {
        let reply = app.ask("badge");
        reply.strip_prefix("ok").unwrap_or_else(|| panic!("badge: {reply}")).trim().to_owned()
    };
    let badge_until = |app: &mut AppWindow, wanted: &str| {
        let deadline = patience();
        while badge(app) != wanted {
            assert!(Instant::now() < deadline, "the badge never read {wanted:?}: {:?}", badge(app));
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    assert_eq!(badge(&mut app), "", "no badge while no Agent needs you");
    wait_for_status(&ms, &a, "working");
    wait_for_status(&ms, &b, "working");
    ms.ok(&["write", &a, "\r"]);
    ms.ok(&["write", &b, "\r"]);
    badge_until(&mut app, "2");
    // Looked at, an Agent no longer counts.
    let shown = app.describe();
    app.click_at(shown.center("tab", &a));
    badge_until(&mut app, "1");
}

#[test]
fn each_alert_has_a_short_sound_of_its_own_made_by_moonship() {
    let ms = Moonship::new();
    let mut sounds = Vec::new();
    for name in ["blocked", "done", "error"] {
        let path = ms.dir.join(format!("{name}.wav"));
        ms.ok(&["sound", name, "--wav", path.to_str().unwrap()]);
        let wav = std::fs::read(&path).unwrap();
        let u16_at = |i: usize| u16::from_le_bytes([wav[i], wav[i + 1]]);
        let u32_at = |i: usize| u32::from_le_bytes([wav[i], wav[i + 1], wav[i + 2], wav[i + 3]]);
        // A WAVE file: one channel of 16-bit samples, 11 025 a second.
        assert_eq!((&wav[0..4], &wav[8..16], &wav[36..40]), (&b"RIFF"[..], &b"WAVEfmt "[..], &b"data"[..]), "{name}");
        assert_eq!((u16_at(20), u16_at(22), u32_at(24), u32_at(28), u16_at(32), u16_at(34)), (1, 1, 11_025, 22_050, 2, 16), "{name}");
        assert_eq!((u32_at(4) as usize, u32_at(40) as usize), (wav.len() - 8, wav.len() - 44), "{name}");
        let samples: Vec<i16> = wav[44..].as_chunks::<2>().0.iter().map(|&b| i16::from_le_bytes(b)).collect();
        let seconds = samples.len() as f64 / 11_025.0;
        assert!((0.15..=0.6).contains(&seconds), "{name} lasts {seconds} s");
        // AppKit reads it as the App will, without playing it.
        let read = desktop::sound::Sound::new(&wav).unwrap_or_else(|reason| panic!("{name}: {reason}"));
        assert!((read.seconds() - seconds).abs() < 0.001, "AppKit reads {name} as {} s", read.seconds());
        // From silence to silence, never clipping.
        assert_eq!((samples[0], samples[samples.len() - 1]), (0, 0), "{name}");
        let peak = f64::from(samples.iter().map(|s| s.unsigned_abs()).max().unwrap()) / 32_768.0;
        assert!(peak > 0.1 && peak < 0.9, "{name} peaks at {peak}");
        sounds.push((samples, peak));
    }
    // Each its own; done the softest.
    assert!(sounds[0].0 != sounds[1].0 && sounds[1].0 != sounds[2].0 && sounds[0].0 != sounds[2].0);
    assert!(sounds[1].1 < sounds[0].1 && sounds[1].1 < sounds[2].1, "done is the softest");
}

/// Writes the settings file, making its folder if need be.
fn write_settings(ms: &Moonship, text: &str) {
    let path = ms.dir.join("config").join("settings");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn a_new_terminal_runs_the_command_the_settings_give_in_the_folder_they_give_when_none_is_there_to_start_in() {
    // The system's sh as the user's shell, whose startup files this is
    // about; it starts no agent, only sh and cat.
    let mut ms = Moonship::new();
    ms.shell = Some("/bin/sh");
    let [start, other, gone, given] = ["start", "other", "gone", "given"].map(|name| {
        std::fs::create_dir_all(ms.dir.join(name)).unwrap();
        std::fs::canonicalize(ms.dir.join(name)).unwrap()
    });
    // After the startup files of the login shell, an interactive one, as a
    // word typed in a new Terminal; telling the name of the folder it runs
    // in, which the Terminal's width holds.
    std::fs::create_dir_all(ms.dir.join("home")).unwrap();
    std::fs::write(ms.dir.join("home/.profile"), "FROM_PROFILE=login; export FROM_PROFILE; ENV=$HOME/.shrc; export ENV\n").unwrap();
    std::fs::write(ms.dir.join("home/.shrc"), "FROM_RC=interactive; export FROM_RC\n").unwrap();
    write_settings(&ms, &format!("command = sh -c 'echo ran in $(basename \"$(pwd -P)\") $FROM_PROFILE $FROM_RC; exec cat'\nfolder = {}\n", start.display()));
    let ran_in = |id: &str, folder: &std::path::Path| {
        let wanted = format!("ran in {} login interactive", folder.file_name().unwrap().to_string_lossy());
        ms.wait_for_screen(id, |rows| rows.contains(&wanted.as_str()));
    };
    let focus = |ms: &Moonship| ms.ok(&["layout"]).lines().find_map(|line| line.strip_prefix("focus ")).map(str::to_owned);
    // Opened from a folder: the Terminal works there from the start.
    let open_in = |folder: &std::path::Path| {
        let output = ms.command(&["open", "--", "cat"]).current_dir(folder).output().unwrap();
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    };
    let opened = |ms: &Moonship, before: Option<String>| {
        let deadline = patience();
        loop {
            match focus(ms) {
                Some(now) if Some(&now) != before.as_ref() => return now,
                _ => assert!(Instant::now() < deadline, "no Terminal opened"),
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    // A new Terminal with none to start in the folder of: in the
    // settings' folder.
    let mut app = AppWindow::open_app(&ms);
    assert_eq!(app.ask("resize 1600 900"), "ok");
    first_shell(&mut app);
    let first = opened(&ms, None);
    ran_in(&first, &start);
    // From a Terminal that works in a folder, a new one starts there, and
    // one beside it too.
    let elsewhere = open_in(&other);
    ms.ok(&["focus", &elsewhere]);
    app.describe_until(|d| d.find("pane", &elsewhere).is_some() && d.find("workspace", "local.other").is_some());
    assert_eq!(app.ask("new-terminal"), "ok");
    let second = opened(&ms, Some(elsewhere.clone()));
    ran_in(&second, &other);
    let beside = menu_command(&mut app, "File", "Split Right");
    assert_eq!(app.ask(&format!("command {beside}")), "ok");
    let third = opened(&ms, Some(second.clone()));
    ran_in(&third, &other);
    // A folder given to the App from outside, as the Dock gives one, is
    // chosen on the page for new work: what starts there is a Terminal, which
    // runs it in that folder.
    assert_eq!(app.ask(&format!("open-path {}", given.display())), "ok");
    app.describe_until(|d| d.find("new-workspace", "page").is_some() && d.find("new-place", "folder").is_some());
    assert_eq!(app.ask("click-on button start"), "ok");
    app.describe_until(|d| d.find("workspace", "local.given").is_some());
    let fourth = opened(&ms, Some(third.clone()));
    ran_in(&fourth, &given);
    // After a reboot, each comes back running it in its folder; one whose
    // folder is gone, in the settings' folder.
    open_in(&gone);
    app.describe_until(|d| d.find("workspace", "local.gone").is_some());
    drop(app);
    ms.reboot();
    std::fs::remove_dir(&gone).unwrap();
    let ids: Vec<String> = ms.ok(&["restore"]).lines().map(str::to_owned).collect();
    // They come back in the Sidebar's order: what each ran, as a set.
    assert_eq!(ids.len(), 6, "{ids:?}");
    let wanted = |folders: [&std::path::PathBuf; 6]| {
        let mut wanted = folders.map(|folder| format!("ran in {} login interactive", folder.file_name().unwrap().to_string_lossy()));
        wanted.sort();
        wanted
    };
    let ran = |ids: &[String], expected: [String; 6]| {
        let deadline = patience();
        loop {
            let mut shown: Vec<String> = ids.iter().filter_map(|id| ms.ok(&["read", id]).lines().find(|line| line.starts_with("ran in ")).map(str::to_owned)).collect();
            shown.sort();
            if shown == expected {
                break;
            }
            assert!(Instant::now() < deadline, "after a reboot: {shown:?}, not {expected:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    ran(&ids, wanted([&start, &other, &other, &other, &start, &given]));
    // Brought back by the App as it opens, the same: those whose folder is
    // gone, in the settings' folder.
    ms.reboot();
    std::fs::remove_dir(&other).unwrap();
    let mut app = AppWindow::open_app(&ms);
    assert_eq!(app.ask("resize 1600 900"), "ok");
    let deadline = patience();
    let ids = loop {
        // Every Terminal the layout places, in tabs and Splits.
        let layout = ms.ok(&["layout"]);
        let placed = layout.lines().filter(|line| line.starts_with("tab ") || line.starts_with("split "));
        let ids: Vec<String> = placed.flat_map(|line| line.split(|c: char| !c.is_ascii_digit() && c != ':').filter_map(|word| word.split(':').next().filter(|id| !id.is_empty()).map(str::to_owned)).collect::<Vec<_>>()).collect();
        if ids.len() == 6 {
            break ids;
        }
        assert!(Instant::now() < deadline, "the App brought back {ids:?}");
        std::thread::sleep(Duration::from_millis(20));
    };
    ran(&ids, wanted([&start, &start, &start, &start, &start, &given]));
    // A change applies to the next new Terminal as it is saved: the file
    // is read whole, so once Option is as it says, so is the command.
    write_settings(&ms, "option = alt\ncommand = sh -c 'echo changed; exec cat'\n");
    let deadline = patience();
    while app.ask("option-key") != "ok alt" {
        assert!(Instant::now() < deadline, "the settings never applied");
        std::thread::sleep(Duration::from_millis(20));
    }
    // The command should run from the restored pane. The Core can have
    // finished restoring its layout before the window shows that pane.
    let before = focus(&ms).expect("restored focus");
    app.describe_until(|d| d.find("pane", &before).is_some());
    assert_eq!(app.ask("new-terminal"), "ok");
    let changed = opened(&ms, Some(before));
    ms.wait_for_screen(&changed, |rows| rows.contains(&"changed"));
}

#[test]
fn the_app_applies_settings_saved_while_it_opens() {
    let ms = Moonship::new();
    // A line not understood is told as the App reads its settings, which
    // is long before it has a window, or watches them: saved anew at that
    // very moment, they apply all the same.
    write_settings(&ms, "nonsense\n");
    let mut app = AppWindow::attend(ms.command(&["app", "--control"]).stderr(Stdio::piped()));
    let told = BufReader::new(app.child.stderr.take().unwrap());
    let (lines, said) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in told.lines().map_while(Result::ok) {
            let _ = lines.send(line);
        }
    });
    let deadline = patience();
    loop {
        let line = said.recv_timeout(deadline.saturating_duration_since(Instant::now())).expect("the App never told of the line");
        if line.contains("settings:1: not a setting") {
            break;
        }
    }
    write_settings(&ms, "option = alt\n");
    let deadline = patience();
    while app.ask("option-key") != "ok alt" {
        assert!(Instant::now() < deadline, "settings saved while the App opened never applied");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn settings_are_read_from_a_text_file_and_its_problems_told_by_line() {
    let ms = Moonship::new();
    let settings = |ms: &Moonship| {
        let output = ms.run(&["settings"]);
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        let values: Vec<String> = text(&output.stdout).lines().filter(|line| !line.starts_with('#')).map(str::to_owned).collect();
        (output.status.success(), values, text(&output.stdout), text(&output.stderr))
    };
    // No file: the defaults, which are themselves a settings file.
    let (ok, values, stdout, _) = settings(&ms);
    assert!(ok);
    assert_eq!(
        values,
        [
            "theme = light/dark",
            SYSTEM_FONT_SETTING,
            "font-size = 13",
            "bar = on",
            "sounds = on",
            "awake = agents",
            "updates = download",
            "option = automatic",
            "command =",
            "folder = ~",
            "agents-open-as = terminal",
            "agent-updates = install",
            "chat-steps = everything",
            "pull-watch = on",
            "pull-tell = failures",
            "writer =",
            "new-work-agent =",
            "new-work-place =",
            "chat-width = medium",
            "chat-text-size = 14",
            "send-with = return",
            "return-while-working = adds",
            "go-on-at-reset = off",
            "unchecked-deletions = ask",
            "ring-done = sound system dock",
            "ring-asks = sound system dock",
            "ring-failed = sound system dock",
            "ring-limit = sound system dock",
            "ring-renewed = sound system",
            "ring-resets = sound system dock",
            "ring-checks = system",
            "ring-tasks = system",
            "renewed-when = ran-out",
            "resets-when = last-day",
            "sound-file =",
            "sound-volume = 100",
            "quiet-hours = off",
            "done-when-merged = on",
            "done-after = off"
        ]
        .into_iter()
        .chain(VOICE_SETTINGS.iter().copied())
        .collect::<Vec<_>>()
    );
    assert!(stdout.starts_with(&format!("# {}", ms.dir.join("config").join("settings").display())), "{stdout}");
    assert!(!ms.dir.join("config").exists(), "reading the settings made the folder");
    write_settings(&ms, &stdout);
    assert_eq!(settings(&ms).1, values);
    // Comments, blank lines and spaces are nothing; a later line wins.
    std::fs::create_dir_all(ms.dir.join("home/code")).unwrap();
    write_settings(&ms, "# mine\n\ntheme = dark\n  theme=oled  \nfont-size = 15.5\nsounds = off\nupdates = check\noption = left-alt\ncommand = tmux new -A -s main\nfolder = ~/code\n");
    let (ok, values, _, stderr) = settings(&ms);
    assert!(ok, "{stderr}");
    assert_eq!(
        values,
        [
            "theme = oled",
            SYSTEM_FONT_SETTING,
            "font-size = 15.5",
            "bar = on",
            "sounds = off",
            "awake = agents",
            "updates = check",
            "option = left-alt",
            "command = tmux new -A -s main",
            "folder = ~/code",
            "agents-open-as = terminal",
            "agent-updates = install",
            "chat-steps = everything",
            "pull-watch = on",
            "pull-tell = failures",
            "writer =",
            "new-work-agent =",
            "new-work-place =",
            "chat-width = medium",
            "chat-text-size = 14",
            "send-with = return",
            "return-while-working = adds",
            "go-on-at-reset = off",
            "unchecked-deletions = ask",
            "ring-done = sound system dock",
            "ring-asks = sound system dock",
            "ring-failed = sound system dock",
            "ring-limit = sound system dock",
            "ring-renewed = sound system",
            "ring-resets = sound system dock",
            "ring-checks = system",
            "ring-tasks = system",
            "renewed-when = ran-out",
            "resets-when = last-day",
            "sound-file =",
            "sound-volume = 100",
            "quiet-hours = off",
            "done-when-merged = on",
            "done-after = off"
        ]
        .into_iter()
        .chain(VOICE_SETTINGS.iter().copied())
        .collect::<Vec<_>>()
    );
    write_settings(&ms, &format!("folder = {}\n", ms.dir.display()));
    assert_eq!(settings(&ms).1[9], format!("folder = {}", ms.dir.display()));
    write_settings(&ms, "updates = off\n");
    assert_eq!(settings(&ms).1[6], "updates = off");
    write_settings(&ms, "theme = light/oled\n");
    assert_eq!(settings(&ms).1[0], "theme = light/oled");
    write_settings(&ms, "agent-updates = off\n");
    assert_eq!(settings(&ms).1[11], "agent-updates = off");
    // Each problem is told with its line, and leaves that setting as it is
    // by default; the rest apply.
    write_settings(&ms, "theme = purple\ncolour = red\nfont-size = 200\nsounds = maybe\njust words\nfont-size = 14\nupdates = never\noption = meta\nfolder = code\nfolder = ~/gone\ncommand = tmux 'new\ncommand = /nowhere/tmux\n");
    let (ok, values, _, stderr) = settings(&ms);
    assert!(!ok);
    assert_eq!(
        values,
        [
            "theme = light/dark",
            SYSTEM_FONT_SETTING,
            "font-size = 14",
            "bar = on",
            "sounds = on",
            "awake = agents",
            "updates = download",
            "option = automatic",
            "command =",
            "folder = ~",
            "agents-open-as = terminal",
            "agent-updates = install",
            "chat-steps = everything",
            "pull-watch = on",
            "pull-tell = failures",
            "writer =",
            "new-work-agent =",
            "new-work-place =",
            "chat-width = medium",
            "chat-text-size = 14",
            "send-with = return",
            "return-while-working = adds",
            "go-on-at-reset = off",
            "unchecked-deletions = ask",
            "ring-done = sound system dock",
            "ring-asks = sound system dock",
            "ring-failed = sound system dock",
            "ring-limit = sound system dock",
            "ring-renewed = sound system",
            "ring-resets = sound system dock",
            "ring-checks = system",
            "ring-tasks = system",
            "renewed-when = ran-out",
            "resets-when = last-day",
            "sound-file =",
            "sound-volume = 100",
            "quiet-hours = off",
            "done-when-merged = on",
            "done-after = off"
        ]
        .into_iter()
        .chain(VOICE_SETTINGS.iter().copied())
        .collect::<Vec<_>>()
    );
    let problems: Vec<&str> = stderr.lines().collect();
    assert_eq!(problems.len(), 11, "{stderr}");
    let told = [(1, "purple"), (2, "colour"), (3, "200"), (4, "maybe"), (5, "just words"), (7, "never"), (8, "meta"), (9, "\"code\""), (10, "home/gone"), (11, "quotes"), (12, "/nowhere/tmux")];
    for (problem, (line, word)) in problems.iter().zip(told) {
        assert!(problem.contains(&format!("settings:{line}:")) && problem.contains(word), "{stderr}");
    }
}

/// The size a Terminal running `PRINTS_SIZE` was last given: rows, columns.
fn last_size(ms: &Moonship, id: &str) -> Option<(usize, usize)> {
    let screen = ms.ok(&["read", id]);
    let line = screen.lines().rev().find(|line| !line.trim().is_empty())?;
    let (rows, cols) = line.trim().split_once(' ')?;
    Some((rows.parse().ok()?, cols.parse().ok()?))
}

/// A program that prints its Terminal's size each time it changes. Its trap
/// only takes note: a shell loses the signal that comes while the trap of the
/// one before still runs.
const PRINTS_SIZE: &str = "trap new=1 WINCH; while :; do [ -z \"$new\" ] || { new=; stty size; }; sleep 0.05; done";

#[test]
fn the_app_opens_as_its_settings_say() {
    let ms = Moonship::new();
    let shell = ms.open(&["sh", "-c", PRINTS_SIZE]);
    let agent = ms.open(&["sh", "-c", BLOCKS]);
    ms.ok(&["focus", &shell]);
    let fitted_until = |wanted: &dyn Fn((usize, usize)) -> bool| {
        let deadline = patience();
        loop {
            match last_size(&ms, &shell) {
                Some(size) if wanted(size) => return size,
                size => assert!(Instant::now() < deadline, "the Terminal was never fitted so: {size:?}"),
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let (rows, cols) = {
        let mut app = AppWindow::open_app(&ms);
        app.describe_until(|d| d.find("pane", &shell).is_some());
        fitted_until(&|(rows, cols)| rows > 10 && cols > 40)
    };
    write_settings(&ms, "theme = oled\nfont-size = 26\nsounds = off\n");
    let mut app = AppWindow::open_app(&ms);
    // Twice the size: half the columns and rows, give or take a cell. The
    // rest of the window stays as it is.
    let (big_rows, big_cols) = fitted_until(&|(r, c)| {
        (r as isize * 2 - rows as isize).abs() <= 2
            && (c as isize * 2 - cols as isize).abs() <= if cfg!(target_os = "linux") { 1 + (cols / 32) as isize } else { 2 }
    });
    assert!(big_cols < cols && big_rows < rows);
    // OLED: the Terminal's background is black.
    let [x, y, w, h] = app.describe_until(|d| d.find("pane", &shell).is_some()).find("pane", &shell).unwrap();
    let (width, _, pixels) = app.frame(&ms);
    let at = ((y + h - 4) * width + x + w - 4) * 4;
    assert_eq!(pixels[at..at + 4], [0, 0, 0, 255]);
    // No sound, though the Agent waits for you as ever.
    wait_for_status(&ms, &agent, "working");
    ms.ok(&["write", &agent, "\r"]);
    wait_for_status(&ms, &agent, "blocked");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(alerts(&mut app), Vec::<String>::new());
    assert_eq!(app.ask("badge"), "ok 1");
}

#[test]
fn the_app_applies_its_settings_as_they_are_saved() {
    let ms = Moonship::new();
    let shell = ms.open(&["sh", "-c", PRINTS_SIZE]);
    ms.ok(&["focus", &shell]);
    let mut app = AppWindow::open_app(&ms);
    // The whole width, without the panel.
    app.describe_until(|d| d.find("pane", &shell).is_some());
    assert_eq!(app.ask("command 79"), "ok");
    let [x, y, w, h] = app.describe_until(|d| d.find("panel", "right").is_none()).find("pane", &shell).unwrap();
    let (width, _, _) = app.frame(&ms);
    let at = ((y + h - 4) * width + x + w - 4) * 4;
    let background_until = |app: &mut AppWindow, wanted: [u8; 3]| {
        app.frame_until(&ms, |pixels| pixels[at..at + 3] == wanted);
    };
    let size_until = |wanted: &dyn Fn((usize, usize)) -> bool| {
        let deadline = patience();
        loop {
            match last_size(&ms, &shell) {
                Some(size) if wanted(size) => return size,
                size => assert!(Instant::now() < deadline, "the Terminal was never fitted so: {size:?}"),
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let (dark, light, oled) = ([0x0f, 0x0f, 0x11], [0xff; 3], [0; 3]);
    background_until(&mut app, dark);
    let (rows, cols) = size_until(&|(rows, cols)| rows > 10 && cols > 40);
    let path = ms.dir.join("config").join("settings");
    assert!(!path.parent().unwrap().exists());
    // Made after the App opened, folder and all.
    write_settings(&ms, "theme = light\n");
    background_until(&mut app, light);
    // Saved in place.
    std::fs::write(&path, "theme = oled\n").unwrap();
    background_until(&mut app, oled);
    // Saved by renaming a new file over it, as many editors do.
    std::fs::write(path.with_extension("new"), "theme = light\nfont-size = 26\n").unwrap();
    std::fs::rename(path.with_extension("new"), &path).unwrap();
    background_until(&mut app, light);
    let halved = |(r, c): (usize, usize)| {
        (r as isize * 2 - rows as isize).abs() <= 2
            && (c as isize * 2 - cols as isize).abs() <= if cfg!(target_os = "linux") { 1 + (cols / 32) as isize } else { 2 }
    };
    size_until(&halved);
    // A slip mid-edit changes nothing; a line taken away goes back to the
    // default, and so does everything with the file.
    std::fs::write(&path, "theme = purpl\nfont-size = 26\nsounds = off\n").unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let (_, _, pixels) = app.frame(&ms);
    assert_eq!(pixels[at..at + 3], light);
    std::fs::write(&path, "font-size = 26\n").unwrap();
    background_until(&mut app, dark);
    assert!(halved(last_size(&ms, &shell).unwrap()));
    std::fs::remove_file(&path).unwrap();
    size_until(&|size| size == (rows, cols));
}

#[test]
fn the_app_follows_the_systems_appearance_from_one_theme_to_the_other() {
    let ms = Moonship::new();
    write_settings(&ms, "theme = light/oled\n");
    let shell = ms.open(&["sh", "-c", "exec cat"]);
    ms.ok(&["focus", &shell]);
    let mut app = AppWindow::open_app(&ms);
    let [x, y, w, h] = app.describe_until(|d| d.find("pane", &shell).is_some()).find("pane", &shell).unwrap();
    let (width, height, _) = app.frame(&ms);
    // The Terminal's background, at its Pane's corner; and the window's
    // color, under the Sidebar's last row.
    let (at, window) = (((y + h - 4) * width + x + w - 4) * 4, ((height - 4) * width + 4) * 4);
    let background_until = |app: &mut AppWindow, (wanted, around): ([u8; 3], [u8; 3])| {
        app.frame_until(&ms, |pixels| pixels[at..at + 3] == wanted && pixels[window..window + 3] == around);
    };
    let (dark, light, oled) = (([0x0f, 0x0f, 0x11], [0x16, 0x16, 0x18]), ([0xff; 3], [0xf3, 0xf4, 0xf7]), ([0; 3], [0; 3]));
    // In control mode the App's appearance stands in for the system's,
    // dark until told otherwise.
    background_until(&mut app, oled);
    assert_eq!(app.ask("appearance light"), "ok");
    background_until(&mut app, light);
    assert_eq!(app.ask("appearance dark"), "ok");
    background_until(&mut app, oled);
    // A theme alone keeps to itself.
    write_settings(&ms, "theme = dark\n");
    background_until(&mut app, dark);
    assert_eq!(app.ask("appearance light"), "ok");
    std::thread::sleep(Duration::from_millis(300));
    let pixels = app.frame(&ms).2;
    assert_eq!((&pixels[at..at + 3], &pixels[window..window + 3]), (&dark.0[..], &dark.1[..]));
}

#[test]
fn a_program_asking_the_background_hears_the_one_its_window_draws() {
    let ms = Moonship::new();
    write_settings(&ms, "theme = light/dark\n");
    // Each time it is told, asks the background and shows the answer
    // without its escapes: 24 bytes, BEL last.
    let script = "while read go; do stty raw -echo; printf '\\033]11;?\\007'; r=$(dd bs=1 count=24 2>/dev/null); stty sane; printf '%s\\n' \"$r\" | tr -d '\\033\\007'; done";
    let id = ms.open(&["sh", "-c", script]);
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    let answered = |ms: &Moonship, wanted: &str| {
        let deadline = patience();
        loop {
            ms.ok(&["write", &id, "\r"]);
            let deadline_line = Instant::now() + Duration::from_secs(2);
            let mut last = String::new();
            while Instant::now() < deadline_line {
                last = ms.ok(&["read", &id]).lines().rfind(|l| l.starts_with("]11;")).unwrap_or_default().to_owned();
                if !last.is_empty() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            if last == wanted {
                return;
            }
            assert!(Instant::now() < deadline, "the last answer was {last:?}, not {wanted:?}");
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    // Dark until told otherwise, in control mode: the dark theme's.
    answered(&ms, "]11;rgb:0f0f/0f0f/1111");
    assert_eq!(app.ask("appearance light"), "ok");
    answered(&ms, "]11;rgb:ffff/ffff/ffff");
}

#[test]
fn terminals_are_drawn_in_the_font_the_settings_name() {
    let ms = Moonship::new();
    let settings = |ms: &Moonship| {
        let output = ms.run(&["settings"]);
        (output.status.success(), String::from_utf8_lossy(&output.stdout).into_owned(), String::from_utf8_lossy(&output.stderr).into_owned())
    };
    let (face, proportional) = if cfg!(target_os = "linux") { ("Liberation Mono", "Noto Sans") } else { ("Menlo", "Helvetica") };
    // An installed font, by name; one it has not, or whose letters are not
    // all as wide, is a problem.
    write_settings(&ms, &format!("font = {face}\n"));
    let (ok, stdout, stderr) = settings(&ms);
    assert!(ok && stdout.contains(&format!("\nfont = {face}\n")), "{stdout}{stderr}");
    write_settings(&ms, &format!("font = No Such Font\nfont = {proportional}\n"));
    let (ok, stdout, stderr) = settings(&ms);
    assert!(!ok && stdout.contains(&format!("\n{SYSTEM_FONT_SETTING}\n")), "{stdout}");
    let problems: Vec<&str> = stderr.lines().collect();
    assert!(
        problems.len() == 2
            && problems[0].contains("settings:1: no font called \"No Such Font\"")
            && problems[1].contains(&format!("settings:2: {proportional} is not monospaced")),
        "{stderr}"
    );
    // Render draws in it, and the App as render does.
    let id = ms.open(&["sh", "-c", "read x; printf '\\033[?25l\\033[Hhello, Menlo'; read y"]);
    ms.ok(&["resize", &id, "20", "3"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[0].ends_with("Menlo"));
    std::fs::remove_file(ms.dir.join("config").join("settings")).unwrap();
    let system = Picture::render(&ms, &id, 20, 3);
    write_settings(&ms, &format!("font = {face}\n"));
    let menlo = Picture::render(&ms, &id, 20, 3);
    assert!(menlo.rgba != system.rgba, "render draws in the font the settings name");
    let mut app = AppWindow::open(&ms, &id);
    let (width, _, pixels) = app.frame(&ms);
    assert_eq!(width, menlo.width);
    assert!(pixels[..menlo.rgba.len()] == menlo.rgba[..], "the window shows the screen as render draws it");
}

/// What the settings card says in red under a row, or at its end, its
/// lines put together again.
fn settings_says(app: &mut AppWindow, row: &str) -> Option<String> {
    let lines: Vec<String> = described_text(app).lines().filter_map(|line| line.strip_prefix(&format!("setting-says {row} "))).map(|rest| rest.splitn(5, ' ').nth(4).unwrap_or_default().to_owned()).collect();
    (!lines.is_empty()).then(|| lines.join(" "))
}

/// Waits until the settings card says something under a row, or no more.
fn settings_says_until(app: &mut AppWindow, row: &str, said: bool) {
    let deadline = patience();
    while settings_says(app, row).is_some() != said {
        assert!(Instant::now() < deadline, "{row}: {}", described_text(app));
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// What a control of the settings card offers in its menu, which opens on
/// the press.
fn settings_menu(app: &mut AppWindow, shown: &Described, control: &str) -> Vec<String> {
    let (x, y) = shown.center("setting", control);
    assert_eq!(app.ask(&format!("mouse down 0 {x} {y}")), "ok");
    assert_eq!(app.ask(&format!("mouse up 0 {x} {y}")), "ok");
    context_shown(app)
}

/// Whether a line of what the settings card shows says so at its end.
fn settings_show(app: &mut AppWindow, control: &str, end: &str) -> bool {
    described_text(app).lines().any(|line| line.starts_with(&format!("setting {control} ")) && line.ends_with(end))
}

#[test]
fn the_settings_card_writes_each_change_on_its_own_line_and_the_window_shows_it_at_once() {
    let ms = Moonship::new();
    let shell = ms.open(&["sh", "-c", PRINTS_SIZE]);
    ms.ok(&["focus", &shell]);
    let path = ms.dir.join("config").join("settings");
    write_settings(&ms, "# mine\ncolour = red\ntheme = oled   # black, for my screen\n");
    let mut app = AppWindow::open_app(&ms);
    // Taller than Settings, which stands 720 high in the middle.
    assert_eq!(app.ask("resize 1280 1000"), "ok");
    let (width, height, _) = app.frame(&ms);
    let [x, y, _, h] = app.describe_until(|d| d.find("pane", &shell).is_some_and(|[_, y, _, h]| y + h > height * 9 / 10)).find("pane", &shell).unwrap();
    // At its bottom left, which Settings does not stand over.
    let at = ((y + h - 4) * width + x + 4) * 4;
    // The Terminal's background, dimmed as the window is under a card: the
    // light one bright, OLED's black, the dark one a dark grey.
    let background_until = |app: &mut AppWindow, wanted: fn(u8) -> bool| {
        app.frame_until(&ms, |pixels| pixels[at..at + 3].iter().all(|&channel| wanted(channel)));
    };
    fn dark(channel: u8) -> bool {
        (0x05..0x20).contains(&channel)
    }
    fn light(channel: u8) -> bool {
        channel > 180
    }
    fn oled(channel: u8) -> bool {
        channel < 4
    }
    background_until(&mut app, oled);
    let (rows, cols) = loop {
        if let Some(size) = last_size(&ms, &shell).filter(|&(rows, cols)| rows > 10 && cols > 40) {
            break size;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let file = || std::fs::read_to_string(&path).unwrap();
    assert!(app.describe_until(|_| true).find("setting", "card").is_none(), "shown only when asked for");
    assert_eq!(app.ask("settings appearance"), "ok");
    let shown = app.describe_until(|d| d.find("setting", "theme-light").is_some());
    // What is wrong in the file is said at the card's end, by its line.
    assert!(settings_says(&mut app, "end").is_some_and(|said| said.starts_with("Line 2: ")), "{}", described_text(&mut app));
    // A change rewrites its setting's line, comment and all, and nothing
    // else; the window behind shows it at once.
    app.click_at(shown.center("setting", "theme-light"));
    background_until(&mut app, light);
    assert_eq!(file(), "# mine\ncolour = red\ntheme = light   # black, for my screen\n");
    // A setting the file does not have comes at its end.
    app.click_at(shown.center("setting", "larger"));
    file_until(&path, |text| text == "# mine\ncolour = red\ntheme = light   # black, for my screen\nfont-size = 14\n");
    let deadline = patience();
    // A one-point increase can round to the same pixel height in Pango.
    // The grid must hold fewer cells without growing in either direction.
    while last_size(&ms, &shell).is_none_or(|(r, c)| r > rows || c > cols || (r, c) == (rows, cols)) {
        assert!(Instant::now() < deadline, "the grid never shrank from {cols}×{rows}");
        std::thread::sleep(Duration::from_millis(10));
    }
    // While the light theme alone is, no dark one is chosen; following the
    // system again, the dark theme the file had is remembered.
    assert!(settings_show(&mut app, "dark", " off OLED"));
    assert!(settings_menu(&mut app, &shown, "dark").is_empty());
    app.click_at(shown.center("setting", "theme-auto"));
    background_until(&mut app, oled);
    assert!(file().contains("\ntheme = light/oled   # black, for my screen\n"), "{}", file());
    // A theme of a kind comes from its menu, the one that holds ticked.
    assert_eq!(settings_menu(&mut app, &shown, "dark"), ["Dark", "Slate", "OLED"]);
    assert!(described_text(&mut app).contains("context-holds 2 0 0 0 0 OLED\n"));
    assert_eq!(app.ask("context-choose Dark"), "ok");
    background_until(&mut app, dark);
    assert!(file().contains("\ntheme = light/dark   # black, for my screen\n"), "{}", file());
    assert_eq!(app.ask("settings notifications"), "ok");
    let notifications = app.describe_until(|d| d.find("setting", "sounds").is_some());
    app.click_at(notifications.center("setting", "sounds"));
    file_until(&path, |text| text.ends_with("\nsounds = off\n"));
    assert_eq!(app.ask("settings appearance"), "ok");
    app.describe_until(|d| d.find("setting", "font") == shown.find("setting", "font"));
    // A monospaced font the settings take, from the fonts the menu offers.
    let fonts = settings_menu(&mut app, &shown, "font");
    assert_eq!(fonts[0], SYSTEM_FONT_SETTING.strip_prefix("font = ").unwrap());
    assert_eq!(app.ask(&format!("context-choose {}", fonts[1])), "ok");
    let text = file_until(&path, |text| text.contains("\nfont = "));
    let font = text.lines().find_map(|line| line.strip_prefix("font = ").map(str::to_owned)).unwrap();
    assert_eq!(font, fonts[1]);
    let output = ms.run(&["settings"]);
    assert_eq!(String::from_utf8_lossy(&output.stderr).lines().count(), 1, "only colour is a problem: {}", String::from_utf8_lossy(&output.stderr));
    assert!(String::from_utf8_lossy(&output.stdout).contains(&format!("\nfont = {font}\n")));
    // The file itself opens in the text editor, from About; in control
    // mode, it is only told.
    assert_eq!(app.ask("settings about"), "ok");
    let about = app.describe_until(|d| d.find("setting", "open-file").is_some());
    app.click_at(about.center("setting", "open-file"));
    let deadline = patience();
    while app.ask("opened") != format!("ok {}", path.display()) {
        assert!(Instant::now() < deadline, "the file was never opened");
        std::thread::sleep(Duration::from_millis(10));
    }
    // Put away and shown again, the card still knows Dark was chosen.
    assert_eq!(app.ask("settings appearance"), "ok");
    app.describe_until(|d| d.find("setting", "theme-light") == shown.find("setting", "theme-light"));
    app.click_at(shown.center("setting", "theme-light"));
    file_until(&path, |text| text.contains("\ntheme = light   # black"));
    key(&mut app, "down", 0x35, 0, ["\u{1b}", "\u{1b}", "\u{1b}"]);
    app.describe_until(|d| d.find("setting", "card").is_none());
    assert_eq!(app.ask("settings appearance"), "ok");
    let shown = app.describe_until(|d| d.find("setting", "theme-auto").is_some());
    app.click_at(shown.center("setting", "theme-auto"));
    file_until(&path, |text| text.contains("\ntheme = light/dark   # black"));
    key(&mut app, "down", 0x35, 0, ["\u{1b}", "\u{1b}", "\u{1b}"]);
    app.describe_until(|d| d.find("setting", "card").is_none());
}

/// What a settings file made by Moonship begins with.
const SETTINGS_HEADER: &str = "# Moonship's settings. Each line is a name, =, and a value; # begins a\n# comment. A change applies as it is saved; `moonship settings` tells\n# what is wrong.\n";

/// Waits until the file at `path` is as `wanted` says, and gives it.
fn file_until(path: &std::path::Path, wanted: impl Fn(&str) -> bool) -> String {
    let deadline = patience();
    loop {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        if wanted(&text) {
            return text;
        }
        assert!(Instant::now() < deadline, "the file never was so:\n{text}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_settings_file_is_made_when_there_is_none_a_link_stays_one_and_what_is_wrong_in_it_is_said() {
    let ms = Moonship::new();
    let path = ms.dir.join("config").join("settings");
    assert!(!path.parent().unwrap().exists());
    let mut app = AppWindow::open_app(&ms);
    // High enough for the whole card, the line under each row with it:
    // its link at the end, its themes at the top.
    assert_eq!(app.ask("resize 1280 1100"), "ok");
    assert_eq!(app.ask("settings about"), "ok");
    let shown = app.describe_until(|d| d.find("setting", "open-file").is_some());
    // Opened, a file that is not there is made with every setting.
    app.click_at(shown.center("setting", "open-file"));
    let deadline = patience();
    while app.ask("opened") != format!("ok {}", path.display()) {
        assert!(Instant::now() < deadline, "the file was never opened");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        format!(
            "{SETTINGS_HEADER}theme = light/dark\n{SYSTEM_FONT_SETTING}\nfont-size = 13\nbar = on\nsounds = on\nawake = agents\nupdates = download\noption = automatic\ncommand =\nfolder = ~\nagents-open-as = terminal\nagent-updates = install\nchat-steps = everything\npull-watch = on\npull-tell = failures\nwriter =\nnew-work-agent =\nnew-work-place =\nchat-width = medium\nchat-text-size = 14\nsend-with = return\nreturn-while-working = adds\ngo-on-at-reset = off\nunchecked-deletions = ask\nring-done = sound system dock\nring-asks = sound system dock\nring-failed = sound system dock\nring-limit = sound system dock\nring-renewed = sound system\nring-resets = sound system dock\nring-checks = system\nring-tasks = system\nrenewed-when = ran-out\nresets-when = last-day\nsound-file =\nsound-volume = 100\nquiet-hours = off\ndone-when-merged = on\ndone-after = off\n{}",
            VOICE_SETTINGS.iter().map(|line| format!("{line}\n")).collect::<String>()
        )
    );
    // Changed, one that is not there is made with that setting alone.
    std::fs::remove_file(&path).unwrap();
    std::fs::remove_dir(path.parent().unwrap()).unwrap();
    assert_eq!(app.ask("settings notifications"), "ok");
    let shown = app.describe_until(|d| d.find("setting", "sounds").is_some());
    app.click_at(shown.center("setting", "sounds"));
    file_until(&path, |text| text == format!("{SETTINGS_HEADER}sounds = off\n"));
    // As kept with dotfiles, the file links to one elsewhere: it stays a
    // link, and the one it links to changes.
    let kept = ms.dir.join("dotfiles").join("moonship");
    std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
    std::fs::write(&kept, "theme = dark\n").unwrap();
    std::fs::remove_file(&path).unwrap();
    std::os::unix::fs::symlink(&kept, &path).unwrap();
    let deadline = patience();
    while !settings_show(&mut app, "sounds", " on") {
        assert!(Instant::now() < deadline, "the link was never read: {}", described_text(&mut app));
        std::thread::sleep(Duration::from_millis(20));
    }
    app.click_at(shown.center("setting", "sounds"));
    file_until(&kept, |text| text == "theme = dark\nsounds = off\n");
    assert!(std::fs::symlink_metadata(&path).unwrap().file_type().is_symlink(), "the link was replaced");
    // However much is wrong in it, the card fits a low window and says it
    // at its end, the first three and how many more.
    std::fs::write(&kept, "nonsense\n".repeat(30)).unwrap();
    assert_eq!(app.ask("resize 700 480"), "ok");
    let deadline = patience();
    while described_text(&mut app).lines().filter(|line| line.starts_with("setting-says end ")).count() < 4 {
        assert!(Instant::now() < deadline, "the problems were never said: {}", described_text(&mut app));
        std::thread::sleep(Duration::from_millis(20));
    }
    let said: Vec<String> = described_text(&mut app).lines().filter_map(|line| line.strip_prefix("setting-says end ")).map(|rest| rest.splitn(5, ' ').nth(4).unwrap().to_owned()).collect();
    assert!(said[0].starts_with("Line 1: ") && said[2].starts_with("Line 3: ") && said[3] == "And 27 more. Open the settings file to see them all.", "{said:?}");
    let shown = app.describe();
    let (_, height, _) = app.frame(&ms);
    let [x, y, _, h] = shown.find("setting", "card").unwrap();
    assert!(y + h <= height, "the card ends at {} of {height}", y + h);
    // A click beside the card puts it away.
    app.click_at((x / 2, y / 2));
    app.describe_until(|d| d.find("setting", "card").is_none());
}

#[test]
fn nothing_typed_or_pasted_reaches_a_terminal_behind_the_settings_screen() {
    let ms = Moonship::new();
    // Mouse reporting on, so that a wheel would be written as input too.
    let id = ms.open(&["sh", "-c", "printf '\\033[?1000h'; exec cat"]);
    ms.ok(&["focus", &id]);
    let mut app = AppWindow::open_app(&ms);
    let [x, y, w, h] = app.describe_until(|d| d.find("pane", &id).is_some()).find("pane", &id).unwrap();
    assert_eq!(app.ask("settings"), "ok");
    app.describe_until(|d| d.find("setting", "card").is_some());
    assert_eq!(app.ask("paste pasted"), "ok");
    assert_eq!(app.ask("commit typed"), "ok");
    assert_eq!(app.ask(&format!("wheel {} {} 3", x + w - 10, y + h - 10)), "ok");
    key(&mut app, "down", 0x00, 0, ["a"; 3]);
    key(&mut app, "down", 0x35, 0, ["\u{1b}"; 3]);
    app.describe_until(|d| d.find("setting", "card").is_none());
    assert_eq!(app.ask("paste after"), "ok");
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains("after")));
    let screen = ms.ok(&["read", &id]);
    assert_eq!(screen.trim(), "after", "something went past the settings screen");
}

/// What `describe` tells, as it was before the control channel escaped
/// it: a line end, and a backslash.
fn described_text(app: &mut AppWindow) -> String {
    let described = app.ask("describe");
    let (mut text, mut escaped) = (String::new(), described.strip_prefix("ok").unwrap().trim_start().chars());
    while let Some(c) = escaped.next() {
        match c {
            '\\' => text.push(match escaped.next() {
                Some('n') => '\n',
                other => other.unwrap_or('\\'),
            }),
            c => text.push(c),
        }
    }
    text
}

/// The field of the settings screen being typed in, as `describe` tells
/// it: its setting, whether all of it is selected, and what it says.
fn settings_field(app: &mut AppWindow) -> Option<(String, bool, String)> {
    described_text(app).lines().find_map(|line| line.strip_prefix("field ")).map(|rest| {
        let mut words = rest.splitn(7, ' ');
        let name = words.next().unwrap().to_owned();
        let selected = words.nth(4).unwrap() == "selected";
        (name, selected, words.next().unwrap_or_default().to_owned())
    })
}

/// Waits until the field being typed in is as `wanted`: none, or a
/// setting's, all of it selected or not, saying so.
fn settings_field_until(app: &mut AppWindow, wanted: Option<(&str, bool, &str)>) {
    let deadline = patience();
    loop {
        let field = settings_field(app);
        if field.as_ref().map(|(name, selected, text)| (name.as_str(), *selected, text.as_str())) == wanted {
            return;
        }
        assert!(Instant::now() < deadline, "the field is {field:?}, not {wanted:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn what_a_new_terminal_runs_and_where_it_starts_is_typed_on_the_settings_card_and_kept_on_its_line() {
    let ms = Moonship::new();
    let start = ms.dir.join("start here");
    std::fs::create_dir_all(&start).unwrap();
    let start = std::fs::canonicalize(&start).unwrap();
    let path = ms.dir.join("config").join("settings");
    write_settings(&ms, "# mine\ncommand = cat   # for now\n");
    let focus = |ms: &Moonship| ms.ok(&["layout"]).lines().find_map(|line| line.strip_prefix("focus ")).map(str::to_owned);
    let opened = |ms: &Moonship| {
        let deadline = patience();
        loop {
            match focus(ms) {
                Some(now) => return now,
                None => assert!(Instant::now() < deadline, "no Terminal opened"),
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let mut app = AppWindow::open_app(&ms);
    first_shell(&mut app);
    let first = opened(&ms);
    assert_eq!(app.ask("settings terminal"), "ok");
    let shown = app.describe_until(|d| d.find("setting", "command").is_some() && d.find("setting", "folder").is_some());
    // No field is typed in until one is asked for.
    assert_eq!(settings_field(&mut app), None);
    // Over a field the pointer is as over any text field; over a control,
    // as over a link.
    for (control, pointer) in [("command", "ok text"), ("folder", "ok text"), ("option", "ok link")] {
        let (x, y) = shown.center("setting", control);
        assert_eq!(app.ask(&format!("mouse move 0 {x} {y}")), "ok");
        assert_eq!(app.ask("pointer"), pointer, "{control}");
    }
    // A click opens it: what its setting says, all of it selected.
    app.click_at(shown.center("setting", "command"));
    settings_field_until(&mut app, Some(("command", true, "cat")));
    // What is typed replaces that, and what is pasted goes after it.
    let command = "sh -c 'echo ran in $(basename \"$(pwd -P)\"); exec cat'";
    assert_eq!(app.ask("commit sh -c"), "ok");
    assert_eq!(app.ask("paste  'echo ran in $(basename \"$(pwd -P)\"); exec cat'"), "ok");
    settings_field_until(&mut app, Some(("command", false, command)));
    // Nothing is written until return keeps it: then on its line, its
    // comment kept; and the field closes, the card still there.
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# mine\ncommand = cat   # for now\n");
    key(&mut app, "down", 0x24, 0, RETURN);
    file_until(&path, |text| text == format!("# mine\ncommand = {command}   # for now\n"));
    settings_field_until(&mut app, None);
    assert!(app.describe().find("setting", "card").is_some());
    // A folder, typed: kept at the file's end, which has no line for it,
    // by Enter of the keypad as by Return.
    app.click_at(shown.center("setting", "folder"));
    settings_field_until(&mut app, Some(("folder", true, "~")));
    assert_eq!(app.ask(&format!("commit {}", start.display())), "ok");
    settings_field_until(&mut app, Some(("folder", false, start.to_str().unwrap())));
    key(&mut app, "down", 0x4c, 0, ["\u{3}"; 3]);
    file_until(&path, |text| text == format!("# mine\ncommand = {command}   # for now\nfolder = {}\n", start.display()));
    settings_field_until(&mut app, None);
    // With no field open, escape puts the card away. That a new Terminal
    // runs what is kept, there, `a_new_terminal_runs_the_command_…` holds.
    key(&mut app, "down", 0x35, 0, ESCAPE);
    app.describe_until(|d| d.find("setting", "card").is_none());
    assert_eq!(ms.ok(&["read", &first]).trim(), "", "nothing typed went to the Terminal");
}

#[test]
fn tab_in_a_field_of_the_settings_screen_keeps_what_it_says_and_opens_the_other() {
    let ms = Moonship::new();
    let path = ms.dir.join("config").join("settings");
    write_settings(&ms, "sounds = on\n");
    let mut app = AppWindow::open_app(&ms);
    assert_eq!(app.ask("settings terminal"), "ok");
    let shown = app.describe_until(|d| d.find("setting", "command").is_some());
    app.click_at(shown.center("setting", "command"));
    settings_field_until(&mut app, Some(("command", false, "")));
    assert_eq!(app.ask("commit cat -u"), "ok");
    // Tab keeps what the field says, as return does, and opens the other,
    // which says what its own setting does, all of it selected.
    key(&mut app, "down", 0x30, 0, ["\t"; 3]);
    file_until(&path, |text| text == "sounds = on\ncommand = cat -u\n");
    settings_field_until(&mut app, Some(("folder", true, "~")));
    // And from that one, changed too, with Shift as without: back to the
    // first, which says what was kept.
    assert_eq!(app.ask("commit /"), "ok");
    key(&mut app, "down", 0x30, SHIFT, ["\u{19}", "\t", "\u{19}"]);
    file_until(&path, |text| text == "sounds = on\ncommand = cat -u\nfolder = /\n");
    settings_field_until(&mut app, Some(("command", true, "cat -u")));
    key(&mut app, "down", 0x35, 0, ESCAPE);
    settings_field_until(&mut app, None);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "sounds = on\ncommand = cat -u\nfolder = /\n");
}

#[test]
fn the_settings_card_says_why_a_change_was_not_kept_and_a_click_counts_where_it_was_made() {
    use std::os::unix::fs::PermissionsExt;
    /// A folder that takes new files again when the test ends, however it does.
    struct Writable(PathBuf);
    impl Writable {
        fn set(&self, writable: bool) {
            std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(if writable { 0o755 } else { 0o555 })).unwrap();
        }
    }
    impl Drop for Writable {
        fn drop(&mut self) {
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
        }
    }
    let ms = Moonship::new();
    let path = ms.dir.join("config").join("settings");
    write_settings(&ms, "sounds = on\n");
    let mut app = AppWindow::open_app(&ms);
    assert_eq!(app.ask("settings terminal"), "ok");
    let shown = app.describe_until(|d| d.find("setting", "command").is_some());
    // A program that is not there to run: not written, but said under its
    // row, the rows under it lower for it; the field still open, to be put
    // right. Return keeps no more the second time, nor does Tab.
    app.click_at(shown.center("setting", "command"));
    settings_field_until(&mut app, Some(("command", false, "")));
    assert_eq!(app.ask("commit /nowhere/at/all -l"), "ok");
    for (code, text) in [(0x24, RETURN), (0x30, ["\t"; 3]), (0x24, RETURN)] {
        key(&mut app, "down", code, 0, text);
        assert_eq!(settings_says(&mut app, "new-terminals-run").as_deref(), Some("/nowhere/at/all is not executable on this computer"));
        assert_eq!(settings_field(&mut app), Some(("command".into(), false, "/nowhere/at/all -l".into())));
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "sounds = on\n");
    let told = app.describe();
    assert!(told.find("setting", "option").unwrap()[1] > shown.find("setting", "option").unwrap()[1]);
    assert_eq!(told.find("setting", "command").unwrap(), shown.find("setting", "command").unwrap());
    // What is typed next takes back what was said; Escape leaves the field
    // as its setting was.
    assert_eq!(app.ask("commit x"), "ok");
    settings_says_until(&mut app, "new-terminals-run", false);
    key(&mut app, "down", 0x35, 0, ESCAPE);
    settings_field_until(&mut app, None);
    assert!(app.describe().find("setting", "card").is_some());
    // The file's folder takes no new file, so nothing can be written: the
    // file is replaced whole, by one made beside it. What a field says is
    // not lost for it: why is said under its row, and it stays.
    let folder = Writable(path.parent().unwrap().to_owned());
    folder.set(false);
    let unwritten = |said: Option<String>| {
        let said = said.unwrap();
        assert!(said.starts_with("Cannot write ") && said.ends_with("/config/settings: Permission denied. Nothing was changed."), "{said}");
    };
    app.click_at(shown.center("setting", "command"));
    settings_field_until(&mut app, Some(("command", false, "")));
    assert_eq!(app.ask("commit cat -u"), "ok");
    key(&mut app, "down", 0x24, 0, RETURN);
    settings_says_until(&mut app, "new-terminals-run", true);
    unwritten(settings_says(&mut app, "new-terminals-run"));
    assert_eq!(settings_field(&mut app), Some(("command".into(), false, "cat -u".into())));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "sounds = on\n");
    // Once the file can be written, return keeps it, and says no more.
    folder.set(true);
    key(&mut app, "down", 0x24, 0, RETURN);
    file_until(&path, |text| text == "sounds = on\ncommand = cat -u\n");
    settings_field_until(&mut app, None);
    settings_says_until(&mut app, "new-terminals-run", false);
    // What a control chose is said the same way, and changes nothing; the
    // next click takes it back, or says it again.
    folder.set(false);
    assert_eq!(app.ask("settings notifications"), "ok");
    let place = app.describe_until(|d| d.find("setting", "sounds").is_some()).find("setting", "sounds").unwrap();
    let sounds = (place[0] + place[2] / 2, place[1] + place[3] / 2);
    app.click_at(sounds);
    settings_says_until(&mut app, "sounds", true);
    unwritten(settings_says(&mut app, "sounds"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "sounds = on\ncommand = cat -u\n");
    let [x, y, _, _] = app.describe().find("setting", "card").unwrap();
    app.click_at((x + 40, y + 20));
    settings_says_until(&mut app, "sounds", false);
    folder.set(true);
    app.click_at(sounds);
    file_until(&path, |text| text == "sounds = off\ncommand = cat -u\n");
    // One that begins on a control and ends off it uses none.
    assert_eq!(app.ask("settings general"), "ok");
    let shown = app.describe_until(|d| d.find("setting", "awake-always").is_some());
    let (from, to) = (shown.find("setting", "awake-always").unwrap(), shown.find("setting", "next-after-done").unwrap());
    assert_eq!(app.ask(&format!("mouse down 0 {} {}", from[0] + from[2] / 2, from[1] + from[3] / 2)), "ok");
    assert_eq!(app.ask(&format!("mouse up 0 {} {}", to[0] + to[2] / 2, to[1] + to[3] / 2)), "ok");
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "sounds = off\ncommand = cat -u\n");
}

#[test]
fn copy_in_a_field_of_the_settings_screen_copies_what_it_says_all_selected_and_nothing_behind_it() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "echo behind; exec cat"]);
    ms.ok(&["focus", &id]);
    write_settings(&ms, "command = cat\n");
    let mut app = AppWindow::open_app(&ms);
    let shown = app.describe_until(|d| d.find("pane", &id).is_some());
    ms.wait_for_screen(&id, |rows| rows.contains(&"behind"));
    // A word of the Terminal is selected, and stays so behind the screen.
    let [x, y, _, _] = shown.find("pane", &id).unwrap();
    assert_eq!(app.ask(&format!("mouse down 0 {} {} 2", x + 6, y + 6)), "ok");
    assert_eq!(app.ask(&format!("mouse up 0 {} {}", x + 6, y + 6)), "ok");
    assert_eq!(app.ask("copy"), "ok behind");
    assert_eq!(app.ask("settings terminal"), "ok");
    let shown = app.describe_until(|d| d.find("setting", "command").is_some());
    // What a field says, all selected as it opens, is what Copy copies.
    app.click_at(shown.center("setting", "command"));
    settings_field_until(&mut app, Some(("command", true, "cat")));
    assert_eq!(app.ask("copy"), "ok cat");
    // With nothing selected, nothing is copied: neither what the field
    // says nor what is selected in the Terminal behind.
    key(&mut app, "down", 0x7c, 0, RIGHT);
    assert_eq!(app.ask("commit  -u"), "ok");
    settings_field_until(&mut app, Some(("command", false, "cat -u")));
    assert_eq!(app.ask("copy"), "ok cat");
    assert_eq!(app.ask("select-all"), "ok");
    settings_field_until(&mut app, Some(("command", true, "cat -u")));
    assert_eq!(app.ask("copy"), "ok cat -u");
    // All of nothing is nothing to copy.
    key(&mut app, "down", 0x33, 0, ["\u{7f}"; 3]);
    assert_eq!(app.ask("select-all"), "ok");
    settings_field_until(&mut app, Some(("command", false, "")));
    assert_eq!(app.ask("copy"), "ok cat -u");
    // What was copied is pasted as anything is: in place of all selected.
    assert_eq!(app.ask("commit sh -c 'exec "), "ok");
    assert_eq!(app.ask("paste cat -u'"), "ok");
    settings_field_until(&mut app, Some(("command", false, "sh -c 'exec cat -u'")));
    // The field left, Copy is the Terminal's again, as it was.
    key(&mut app, "down", 0x35, 0, ESCAPE);
    settings_field_until(&mut app, None);
    assert_eq!(app.ask("copy"), "ok behind");
}

#[test]
fn a_field_of_the_settings_screen_takes_what_a_turkish_keyboard_types() {
    let ms = Moonship::new();
    std::fs::create_dir_all(ms.dir.join("home").join("kod")).unwrap();
    let path = ms.dir.join("config").join("settings");
    let mut app = AppWindow::open_app(&ms);
    // As macOS's own layout has it: ~ with Option and N, or by the dead key
    // Option and ü and then Space; / with Shift and 7; \ with Option and *;
    // " and - alone.
    assert_eq!(app.ask("layout com.apple.keylayout.Turkish-QWERTY-PC"), "ok");
    assert_eq!(app.ask("settings terminal"), "ok");
    let shown = app.describe_until(|d| d.find("setting", "folder").is_some());
    let letters = |app: &mut AppWindow, keys: &[(u16, &str)]| {
        for &(code, letter) in keys {
            key(app, "down", code, 0, [letter, letter, &letter.to_uppercase()]);
        }
    };
    app.click_at(shown.center("setting", "folder"));
    settings_field_until(&mut app, Some(("folder", true, "~")));
    key(&mut app, "down", 0x2d, OPTION, ["~", "n", "N"]);
    key(&mut app, "down", 0x1a, SHIFT, ["/", "7", "/"]);
    letters(&mut app, &[(0x28, "k"), (0x1f, "o"), (0x02, "d")]);
    settings_field_until(&mut app, Some(("folder", false, "~/kod")));
    // With Option, delete takes the word back, and what parts it from the
    // rest with the next.
    key(&mut app, "down", 0x33, OPTION, ["\u{7f}"; 3]);
    settings_field_until(&mut app, Some(("folder", false, "~/")));
    key(&mut app, "down", 0x33, OPTION, ["\u{7f}"; 3]);
    settings_field_until(&mut app, Some(("folder", false, "")));
    // The dead key's ~: what the input method composed is all its key sends.
    assert_eq!(app.ask("mark 1 ~"), "ok");
    key(&mut app, "down", 0x31, 0, ["~", " ", " "]);
    key(&mut app, "down", 0x1a, SHIFT, ["/", "7", "/"]);
    letters(&mut app, &[(0x28, "k"), (0x1f, "o"), (0x02, "d")]);
    settings_field_until(&mut app, Some(("folder", false, "~/kod")));
    key(&mut app, "down", 0x24, 0, RETURN);
    file_until(&path, |text| text == format!("{SETTINGS_HEADER}folder = ~/kod\n"));
    settings_field_until(&mut app, None);
    // A command with a hyphen, quotes and a backslash.
    app.click_at(shown.center("setting", "command"));
    settings_field_until(&mut app, Some(("command", false, "")));
    letters(&mut app, &[(0x01, "s"), (0x04, "h")]);
    key(&mut app, "down", 0x31, 0, [" "; 3]);
    key(&mut app, "down", 0x18, 0, ["-", "-", "_"]);
    letters(&mut app, &[(0x08, "c")]);
    key(&mut app, "down", 0x31, 0, [" "; 3]);
    key(&mut app, "down", 0x0a, 0, ["\"", "\"", "é"]);
    letters(&mut app, &[(0x00, "a")]);
    key(&mut app, "down", 0x1b, OPTION, ["\\", "*", "?"]);
    key(&mut app, "down", 0x0a, 0, ["\"", "\"", "é"]);
    letters(&mut app, &[(0x0b, "b")]);
    key(&mut app, "down", 0x0a, 0, ["\"", "\"", "é"]);
    settings_field_until(&mut app, Some(("command", false, "sh -c \"a\\\"b\"")));
    // While an input method composes, its keys are its own: delete takes
    // nothing from the field, and escape does not leave it.
    assert_eq!(app.ask("mark 1 ^"), "ok");
    key(&mut app, "down", 0x33, 0, ["\u{7f}"; 3]);
    key(&mut app, "down", 0x35, 0, ESCAPE);
    key(&mut app, "down", 0x24, 0, RETURN);
    assert_eq!(app.ask("mark 0 "), "ok");
    assert_eq!(settings_field(&mut app), Some(("command".into(), false, "sh -c \"a\\\"b\"".into())));
    assert!(!path.exists() || !std::fs::read_to_string(&path).unwrap().contains("command"), "return kept it while an input method composed");
    // A key held with Control types nothing in it, though macOS makes
    // text of some: of Control, Option and N, the ~ that Option and N type.
    key(&mut app, "down", 0x0b, CONTROL, ["\u{2}", "b", "B"]);
    // On Linux Ctrl+Alt+N is a command of the window's, and types nothing
    // by being one: the key is a Mac's to try.
    if cfg!(target_os = "macos") {
        key(&mut app, "down", 0x2d, CONTROL | OPTION, ["~", "n", "N"]);
    }
    settings_field_until(&mut app, Some(("command", false, "sh -c \"a\\\"b\"")));
    // Nor does one held with Command: ⌘A is the menu's Select All.
    key(&mut app, "down", 0x0a, COMMAND, ["\"", "\"", "é"]);
    key(&mut app, "down", 0x00, COMMAND, ["a", "a", "A"]);
    settings_field_until(&mut app, Some(("command", true, "sh -c \"a\\\"b\"")));
    key(&mut app, "down", 0x24, 0, RETURN);
    file_until(&path, |text| text == format!("{SETTINGS_HEADER}folder = ~/kod\ncommand = sh -c \"a\\\"b\"\n"));
    settings_field_until(&mut app, None);
}

#[test]
fn a_field_of_the_settings_card_shows_the_end_of_what_is_typed_in_it_and_its_caret() {
    let ms = Moonship::new();
    write_settings(&ms, "theme = dark\n");
    let mut app = AppWindow::open_app(&ms);
    assert_eq!(app.ask("settings terminal"), "ok");
    let shown = app.describe_until(|d| d.find("setting", "command").is_some());
    let [x, y, w, h] = shown.find("setting", "command").unwrap();
    let (width, _, _) = app.frame(&ms);
    let scale = width / APP_WIDTH;
    // Where along the middle of the field its caret is drawn, in the dark
    // theme's blue: none while all is selected, or no field is open.
    let caret = |pixels: &[u8]| (x + 2..x + w - 2).find(|at| pixels[((y + h / 2) * width + at) * 4..][..3] == [0x6b, 0x91, 0xff]);
    assert_eq!(caret(&app.frame(&ms).2), None);
    // Opened, saying nothing: the caret where the text will start, ten
    // points in.
    app.click_at(shown.center("setting", "command"));
    settings_field_until(&mut app, Some(("command", false, "")));
    let (_, _, pixels) = app.frame_until(&ms, |pixels| caret(pixels).is_some());
    assert_eq!(caret(&pixels), Some(x + 10 * scale));
    // After a little text, a little further on.
    assert_eq!(app.ask("commit sh"), "ok");
    let (_, _, pixels) = app.frame_until(&ms, |pixels| caret(pixels).is_some_and(|at| at > x + 10 * scale));
    let after = caret(&pixels).unwrap();
    assert!(after > x + 15 * scale && after < x + 40 * scale, "the caret is at {after}, the field at {x}");
    // There an input method is told the text cursor is, for what it shows
    // beside it: a point and a half wide, as high as the text.
    let thin = (1.5 * scale as f64).round() as usize;
    assert_eq!(app.ask("text-cursor"), format!("ok {after} {} {thin} {}", y + 7 * scale, 14 * scale));
    // What an input method composes shows after the text, the caret after it.
    assert_eq!(app.ask("mark 2 ^^"), "ok");
    app.frame_until(&ms, |pixels| caret(pixels).is_some_and(|at| at > after + 4 * scale));
    assert_eq!(app.ask("mark 0 "), "ok");
    app.frame_until(&ms, |pixels| caret(pixels) == Some(after));
    // All selected, there is no caret: the selection shows instead; but
    // not while an input method composes what will take its place.
    assert_eq!(app.ask("select-all"), "ok");
    let (_, _, pixels) = app.frame_until(&ms, |pixels| caret(pixels).is_none());
    let blue = |at: usize| {
        let [r, _, b] = [0, 1, 2].map(|i| i32::from(pixels[((y + h / 2 + 5 * scale) * width + at) * 4 + i]));
        b > r + 30
    };
    assert!((x + 10 * scale..after).any(blue), "no selection behind the text");
    assert_eq!(app.ask("mark 1 ^"), "ok");
    app.frame_until(&ms, |pixels| caret(pixels).is_some_and(|at| at > after));
    assert_eq!(app.ask("mark 0 "), "ok");
    app.frame_until(&ms, |pixels| caret(pixels).is_none());
    // More than fits: the caret stays in the field, at the end of its
    // room, where the end of the text shows.
    assert_eq!(app.ask(&format!("commit /opt/homebrew/bin/tmux new-session -A -s {}", "main-".repeat(12))), "ok");
    let end = x + w - 9 * scale;
    let (_, _, pixels) = app.frame_until(&ms, |pixels| caret(pixels).is_some_and(|at| at + 14 * scale > end));
    let at = caret(&pixels).unwrap();
    assert!(at <= end, "the caret is at {at}, past the room's end at {end}");
    assert_eq!(app.ask("text-cursor"), format!("ok {at} {} {thin} {}", y + 7 * scale, 14 * scale));
    let ink = |pixels: &[u8], from: usize, to: usize| (from..to).any(|column| (y + 10 * scale..y + 18 * scale).any(|row| pixels[(row * width + column) * 4] > 0xb0));
    assert!(ink(&pixels, at - 14 * scale, at), "no letters before the caret");
    // Escape leaves it as its setting was: it shows that, and no caret.
    key(&mut app, "down", 0x35, 0, ESCAPE);
    settings_field_until(&mut app, None);
    app.frame_until(&ms, |pixels| caret(pixels).is_none() && !ink(pixels, x + 10 * scale, x + w - 2));
}

#[test]
fn the_settings_card_offers_imported_themes_and_follows_a_file_changed_by_hand() {
    let ms = Moonship::new();
    let path = ms.dir.join("config").join("settings");
    let source = ms.dir.join("source");
    for (colors, name) in [("background = #f0e8d8\nforeground = #1a1a1f\n", "Paper"), ("background = #122436\nforeground = #e0f0ff\n", "Ink")] {
        std::fs::write(&source, colors).unwrap();
        assert_eq!(ms.ok(&["theme", "import", source.to_str().unwrap(), name]).trim(), name);
    }
    write_settings(&ms, "theme = light/dark\n");
    let mut app = AppWindow::open_app(&ms);
    assert_eq!(app.ask("settings appearance"), "ok");
    let shown = app.describe_until(|d| d.find("setting", "light").is_some() && d.find("setting", "dark").is_some());
    let choose_until = |app: &mut AppWindow, control: &str, offered: &[&str], choice: &str, wanted: &str| {
        assert_eq!(settings_menu(app, &shown, control), offered, "{control}");
        assert_eq!(app.ask(&format!("context-choose {choice}")), "ok");
        file_until(&path, |text| text == wanted);
    };
    let click_until = |app: &mut AppWindow, control: &str, wanted: &str| {
        app.click_at(shown.center("setting", control));
        file_until(&path, |text| text == wanted);
    };
    // The light ones: light, then the imported light ones by name; the dark
    // ones: dark, slate, oled, then the imported dark ones.
    choose_until(&mut app, "light", &["Light", "Paper"], "Paper", "theme = Paper/dark\n");
    choose_until(&mut app, "dark", &["Dark", "Slate", "OLED", "Ink"], "Ink", "theme = Paper/Ink\n");
    // The dark one alone: the light ones cannot be chosen, and the one
    // chosen last comes back with the system's appearance.
    click_until(&mut app, "theme-dark", "theme = Ink\n");
    assert!(settings_menu(&mut app, &shown, "light").is_empty());
    click_until(&mut app, "theme-auto", "theme = Paper/Ink\n");
    click_until(&mut app, "theme-light", "theme = Paper\n");
    click_until(&mut app, "theme-auto", "theme = Paper/Ink\n");
    // A file changed by hand while the card shows: its menus hold what the
    // file now names, as soon as it applies; the file is read whole, so
    // once Option is as it says, so is the theme.
    write_settings(&ms, "theme = light/oled\noption = alt\n");
    let deadline = patience();
    while app.ask("option-key") != "ok alt" {
        assert!(Instant::now() < deadline, "the settings never applied");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(settings_show(&mut app, "dark", " OLED"));
    assert_eq!(app.ask("settings terminal"), "ok");
    app.describe_until(|d| d.find("setting", "option").is_some());
    assert!(settings_show(&mut app, "option", " Works as Alt"));
    assert_eq!(app.ask("settings appearance"), "ok");
    app.describe_until(|d| d.find("setting", "dark") == shown.find("setting", "dark"));
    choose_until(&mut app, "dark", &["Dark", "Slate", "OLED", "Ink"], "Ink", "theme = light/Ink\noption = alt\n");
}

/// Opens a Terminal in a folder of the test's home. The list calls its
/// workspace by the folder's name.
fn open_in(ms: &Moonship, folder: &str, command: &[&str]) -> String {
    let folder = ms.dir.join("home").join(folder);
    std::fs::create_dir_all(&folder).unwrap();
    let args: Vec<&str> = ["open", "--"].iter().chain(command).copied().collect();
    let out = ms.command(&args).current_dir(&folder).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// What the line over the list's foot says, if there is one: an update, or
/// what is new.
fn notice(app: &mut AppWindow) -> Option<String> {
    described_text(app).lines().find_map(|line| line.strip_prefix("button notice ")).map(|line| line.splitn(5, ' ').nth(4).unwrap_or_default().to_owned())
}

/// Waits for that line to say `wanted`, and returns what the App shows.
fn notice_until(app: &mut AppWindow, wanted: &str) -> Described {
    let deadline = patience();
    while notice(app).as_deref() != Some(wanted) {
        assert!(Instant::now() < deadline, "it says {:?}, not {wanted}: {}", notice(app), described_text(app));
        std::thread::sleep(Duration::from_millis(20));
    }
    app.describe()
}

/// The tabs of the strip, by their first Terminal, in their order.
fn tabs(described: &Described) -> Vec<String> {
    described.0.iter().filter(|(kind, _, _)| kind == "tab").map(|(_, id, _)| id.clone()).collect()
}

/// The PATH the Finder gives an App, to which Moonship adds the folders
/// of the system-wide installations.
const FINDER_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

/// What the agents leave in a home they ran in.
const AGENTS_OWN: [&str; 10] =
    [".claude", ".claude.json", ".codex", ".gemini", ".pi", ".agents", ".config/opencode", ".local/share/opencode", ".local/state/opencode", ".cache/opencode"];

/// The agents a command of the test finds on this computer, with the
/// harness's PATH and shell or these: those `agents --json` names, and
/// those `profiles --json` sets up.
fn agents_found(ms: &Moonship, path: Option<&str>, shell: Option<&str>) -> Vec<String> {
    let said = |args: &[&str]| {
        let mut command = ms.command(args);
        if let Some(path) = path {
            command.env("PATH", path);
        }
        if let Some(shell) = shell {
            command.env("SHELL", shell);
        }
        String::from_utf8(command.output().unwrap().stdout).unwrap()
    };
    let programs = said(&["agents", "--json"]);
    let profiles = said(&["profiles", "--json"]);
    assert!(programs.starts_with(r#"{"programs":["#) && profiles.starts_with(r#"{"profiles":["#), "{programs}{profiles}");
    let named = |list: &str, field: &str| -> Vec<String> {
        list.split(&format!(r#"{{"{field}":""#)).skip(1).filter(|entry| !entry.contains(r#""availability":"missing""#)).map(|entry| entry.split('"').next().unwrap_or_default().to_owned()).collect()
    };
    let mut found = named(programs.split(r#""live":"#).next().unwrap_or_default(), "name");
    found.extend(named(profiles.split(r#""profileProblems""#).next().unwrap_or_default(), "id").into_iter().map(|id| format!("profile {id}")));
    found
}

/// The folders of a PATH that are neither the base system's four nor the
/// test's own (nor the folder of the Moonship it runs). A real login shell
/// reads the system's startup files, which add those where this
/// computer's own agents are: on a Mac /etc/paths.d with Homebrew's, on
/// Linux /etc/profile with /usr/local/bin.
fn foreign_folders(path: &str, own: &[&std::path::Path]) -> Vec<String> {
    let moonship = std::path::Path::new(env!("CARGO_BIN_EXE_moonship")).parent().unwrap();
    path.split(':')
        .filter(|dir| !dir.is_empty() && !["/usr/bin", "/bin", "/usr/sbin", "/sbin"].contains(dir))
        .filter(|dir| !own.iter().copied().chain([moonship]).any(|own| std::path::Path::new(dir).starts_with(own)))
        .map(str::to_owned)
        .collect()
}

/// Waits for a file a program writes whole, by a rename, and reads it.
fn written(file: &std::path::Path) -> String {
    let deadline = patience();
    loop {
        if let Ok(text) = std::fs::read_to_string(file) {
            return text;
        }
        assert!(std::time::Instant::now() < deadline, "{} was never written", file.display());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// What a shell typed into writes of its PATH, to `terminal-path` in its home.
const TELL_PATH: &str = "printf %s \"$PATH\" > \"$HOME/.terminal-path\" && mv \"$HOME/.terminal-path\" \"$HOME/terminal-path\"\r";

/// What the agent launcher's stand-in writes: the PATH it was given.
const LAUNCHED: &str = "#!/bin/sh\nprintf %s \"$PATH\" > \"$HOME/.launched-path\" && mv \"$HOME/.launched-path\" \"$HOME/launched-path\"\n";

#[test]
fn a_login_shell_of_the_tests_leaves_the_system_wide_folders_off_the_path_a_bare_agent_word_and_a_terminal_look_in() {
    let ms = Moonship::new();
    // The route a bare word takes: a profile with no program of its own,
    // and a resumed agent, start `exec-agent <word>`, which looks for the
    // word in the PATH the user's login shell ends with before any other,
    // and gives the agent that PATH first. The harness's shell reads no
    // startup file, so that PATH is the test's own. A stand-in of the
    // test's, started by its absolute path, tells it; a word is never
    // looked for here.
    let launched = ms.dir.join("launched/codex");
    std::fs::create_dir_all(launched.parent().unwrap()).unwrap();
    write_program(&launched, LAUNCHED.as_bytes());
    let out = ms.command(&["exec-agent", launched.to_str().unwrap()]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let path = written(&ms.dir.join("home/launched-path"));
    assert_eq!(foreign_folders(&path, &[&ms.dir]), Vec::<String>::new(), "the launcher's PATH {path}");
    // And a Terminal's shell, where a word typed is looked for.
    let mut app = AppWindow::open_app(&ms);
    first_shell(&mut app);
    let id = ms.ok(&["layout"]).lines().find_map(|line| line.strip_prefix("focus ")).unwrap().to_owned();
    ms.ok(&["write", &id, TELL_PATH]);
    let path = written(&ms.dir.join("home/terminal-path"));
    assert_eq!(foreign_folders(&path, &[&ms.dir]), Vec::<String>::new(), "the Terminal's PATH {path}");
}

/// As an agent that comes back in its tab while the computer starts, when a
/// login shell takes long: it was started as if that had said nothing, in
/// another account.
#[test]
fn an_agent_waits_in_its_terminal_for_the_login_shell_and_is_not_started_without_it() {
    let ms = Moonship::new();
    let (home, shell, claude) = (ms.dir.join("home"), ms.dir.join("slow/zsh"), ms.dir.join("launched/claude"));
    for program in [&shell, &claude] {
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
    }
    write_program(&shell, b"#!/bin/sh\nuntil [ -e \"$HOME/answers\" ]; do sleep 0.05; done\nexport CLAUDE_CONFIG_DIR=\"$HOME/work\"\nfor last; do :; done\neval \"$last\"\n");
    write_program(&claude, b"#!/bin/sh\necho \"started in ${CLAUDE_CONFIG_DIR##*/}\" \"$@\"\nexec cat\n");
    let moonship = ms.dir.join("moonship");
    let (shell, moonship, claude) = (format!("SHELL={}", shell.display()), moonship.to_str().unwrap(), claude.to_str().unwrap());
    let id = ms.open(&["/usr/bin/env", &shell, "MOONSHIP_TEST_SHELL_MS=6000", moonship, "exec-agent", claude, "--resume", "0b9a6c1e-3f4d-4a5b-8c7d-000000000001"]);
    let says = |line: &str| ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.trim_end() == line));
    says("Waiting for your login shell before Claude Code starts…");
    says("Press Return to try again, or Control-C to leave it.");
    for line in ["Your login shell did not answer within 6 seconds.", "It says which account and keys Claude Code has, so that was not started.", "Its conversation is as it was."] {
        says(line);
    }
    // What it waited for is no longer said, and it is the same command: the
    // tab has its conversation as before.
    ms.wait_for_screen(&id, |rows| !rows.iter().any(|row| row.contains("Waiting for") || row.contains("started in")));
    std::fs::write(home.join("answers"), "").unwrap();
    ms.ok(&["write", &id, "\r"]);
    says("started in work --resume 0b9a6c1e-3f4d-4a5b-8c7d-000000000001");
}

#[test]
fn the_tests_find_no_agent_of_this_computer_with_their_path_or_the_finders_and_their_windows_run_none() {
    // The harness's own; the Finder's PATH; and the widest, the Finder's
    // PATH with the user's real login shell, which reads the system's
    // startup files (on a Mac, /etc/paths.d with Homebrew's folder).
    let login = if std::path::Path::new("/bin/zsh").exists() { "/bin/zsh" } else { "/bin/bash" };
    for (path, shell) in [(None, None), (Some(FINDER_PATH), None), (Some(FINDER_PATH), Some(login))] {
        let ms = Moonship::new();
        assert_eq!(agents_found(&ms, path, shell), Vec::<String>::new(), "with PATH {path:?} and SHELL {shell:?}");
        // A window that shows the page of a new library asks each agent
        // it finds for its models: none of this computer's, which would
        // leave their folders in the test's home.
        let mut command = ms.command(&["app", "--control"]);
        if let Some(path) = path {
            command.env("PATH", path);
        }
        if let Some(shell) = shell {
            command.env("SHELL", shell).env_remove("ZDOTDIR");
        }
        let mut app = AppWindow::attend(&mut command);
        app.describe_until(|d| d.find("new-workspace", "page").is_some());
        app.settles();
        let home = ms.dir.join("home");
        let left: Vec<&str> = AGENTS_OWN.into_iter().filter(|own| home.join(own).exists()).collect();
        assert!(left.is_empty(), "with PATH {path:?} and SHELL {shell:?}: {left:?}");
        // Then the picker "+" opens on a shell's tab.
        first_shell(&mut app);
        let described = app.describe_until(|d| d.find("button", "new-tab").is_some());
        app.click_at(described.center("button", "new-tab"));
        // Read as it is told: the picker's lines are not all places.
        let deadline = patience();
        while !app.ask("describe").contains("\\nagent-picker open ") {
            assert!(Instant::now() < deadline, "no picker");
            std::thread::sleep(Duration::from_millis(20));
        }
        // Settled: the picker and the bar show the same for half a second.
        // The window still draws, as the caret of its field blinks.
        let mut shown = app.ask("describe");
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let now = app.ask("describe");
            if now == shown {
                break;
            }
            assert!(Instant::now() < deadline, "the window never settled: {now}");
            shown = now;
        }
        let left: Vec<&str> = AGENTS_OWN.into_iter().filter(|own| home.join(own).exists()).collect();
        assert!(left.is_empty(), "with the picker, with PATH {path:?} and SHELL {shell:?}: {left:?}");
    }
    // The rule itself, by a stand-in in the test's own folder of the
    // system-wide installations: found with the Finder's PATH alone.
    let ms = Moonship::new();
    std::fs::create_dir_all(ms.dir.join("system-bin")).unwrap();
    write_program(&ms.dir.join("system-bin/codex"), b"#!/bin/sh\nexit 1\n");
    assert_eq!(agents_found(&ms, Some("/usr/bin:/bin"), None), Vec::<String>::new());
    assert_eq!(agents_found(&ms, Some(FINDER_PATH), None), ["codex", "profile codex"]);
}

#[test]
fn a_new_library_opens_no_shell_and_command_t_opens_one_in_the_home_folder_which_is_no_project_by_it() {
    let ms = Moonship::new();
    let mut app = AppWindow::open_app(&ms);
    // Wide enough for the folder's path to stay on one line.
    assert_eq!(app.ask("resize 1440 900"), "ok");
    // Opened on a new library, the App opens no shell: the page new work
    // starts on stands there with no project chosen, and the three ways to
    // have one.
    let asks = |d: &Described| d.find("new-workspace", "page").is_some() && d.find("new-under", "2").is_some();
    let shown = app.describe_until(asks);
    assert!(tabs(&shown).is_empty(), "{:?}", shown.0);
    let chosen = |app: &mut AppWindow| app.ask("describe").replace("\\n", "\n").lines().find_map(|line| line.strip_prefix("chip project ")).map(|line| line.splitn(5, ' ').nth(4).unwrap_or_default().to_owned());
    assert_eq!(chosen(&mut app).as_deref(), Some("Choose a Project"));
    app.settles();
    assert_eq!(ms.ok(&["layout"]), "");
    // Its composer asked the agents found for their models: none of the
    // real ones, which would have left their own folders in this home. Not
    // that the home stays empty: the toolkit and the fonts keep caches
    // there on Linux.
    let home = ms.dir.join("home");
    let left: Vec<_> = AGENTS_OWN.into_iter().filter(|own| home.join(own).exists()).collect();
    assert!(left.is_empty(), "{left:?}");
    // ⌘T opens the user's shell, in the home folder.
    key(&mut app, "down", 0x11, COMMAND, ["t"; 3]);
    let shown = app.describe_until(|d| tabs(d).len() == 1 && d.find("pane", &tabs(d)[0]).is_some());
    let first = tabs(&shown);
    assert_eq!(app.ask("commit pwd"), "ok");
    key(&mut app, "down", 0x24, 0, RETURN);
    let home = ms.dir.join("home");
    let real = std::fs::canonicalize(&home).unwrap();
    ms.wait_for_screen(&first[0], |rows| rows.iter().any(|row| row.trim() == home.to_str().unwrap() || row.trim() == real.to_str().unwrap()));
    // ⌘T opens another at the end of this workspace, and shows it.
    key(&mut app, "down", 0x11, COMMAND, ["t"; 3]);
    let shown = app.describe_until(|d| tabs(d).len() == 2 && d.find("pane", &tabs(d)[1]).is_some());
    assert_eq!(tabs(&shown)[0], first[0]);
    // With none left, the page is as before: the home folder became no
    // project.
    for id in tabs(&shown) {
        ms.ok(&["close", &id]);
    }
    app.describe_until(|d| tabs(d).is_empty() && asks(d) && !d.0.iter().any(|(kind, ..)| kind == "workspace" || kind == "project"));
    assert_eq!(chosen(&mut app).as_deref(), Some("Choose a Project"));
}

#[test]
fn the_window_is_moved_from_where_a_title_bar_would_be_and_from_nothing_else() {
    let ms = Moonship::new();
    let a = open_in(&ms, "orbit", &["sh", "-c", "exec cat"]);
    let b = open_in(&ms, "orbit", &["sh", "-c", "exec cat"]);
    ms.ok(&["focus", &a]);
    let mut app = AppWindow::open_app(&ms);
    let described = app.describe_until(|d| d.find("tab", &b).is_some() && d.find("workspace", "local.orbit").is_some() && d.find("button", "panel").is_some());
    // AppKit moves it by no press on the view, under the title bar either:
    // the App does.
    assert_eq!(app.ask("draggable"), "ok false");
    // In control mode the App keeps the presses that would move its window
    // with the pointer, and how many clicks each was.
    let moves = |app: &mut AppWindow| app.ask("moves");
    let middle = |rect: [usize; 4]| rect[1] + rect[3] / 2;
    assert_eq!(moves(&mut app), "ok");
    // Beside the window's own buttons, over the list.
    let hide = described.find("button", "sidebar").unwrap();
    app.click_at((hide[0] / 2, middle(hide)));
    assert_eq!(moves(&mut app), "ok 1");
    // In the strip right of its tabs; twice, as a double click on a title
    // bar.
    // Up to the first button after "+" (0.31: the strip's split button is
    // gone).
    let plus = described.find("button", "new-tab").unwrap();
    let next = described.0.iter().filter(|(kind, _, rect)| kind == "button" && rect[0] > plus[0] && rect[1] == plus[1]).map(|(_, _, rect)| rect[0]).min().unwrap();
    let free = ((plus[0] + plus[2] + next) / 2, middle(plus));
    for kind in ["down", "up"] {
        assert_eq!(app.ask(&format!("mouse {kind} 0 {} {} 2", free.0, free.1)), "ok");
    }
    assert_eq!(moves(&mut app), "ok 1,2");
    // A tab, a row, the cells and the buttons are the App's.
    app.click_at(described.center("tab", &b));
    let described = app.describe_until(|d| d.find("pane", &b).is_some());
    app.click_at(described.center("workspace", "local.orbit"));
    app.click_at(described.center("pane", &b));
    assert_eq!(app.ask("new-pane-right"), "ok");
    let described = app.describe_until(|d| d.0.iter().filter(|(kind, ..)| kind == "header").count() == 2);
    // So is the line over a Pane of a Split, which takes the Pane out.
    app.click_at(described.center("header", &b));
    assert_eq!(moves(&mut app), "ok 1,2");
}

#[test]
fn control_tab_goes_through_the_tabs_and_command_brackets_through_the_panes_of_a_split() {
    let ms = Moonship::new();
    // Programs that ask for keys as kitty sends them, which tell Command
    // and Control keys apart, and show whatever they are sent.
    let ids: Vec<String> = (0..4).map(|_| ms.open(&["sh", "-c", "printf '\\033[>1u'; stty raw -echo; exec cat -v"])).collect();
    // The second and third side by side.
    ms.ok(&["join", &ids[2], &ids[1], "right"]);
    ms.ok(&["focus", &ids[0]]);
    let mut app = AppWindow::open_app(&ms);
    let focused = |app: &mut AppWindow, id: &str| {
        app.describe_until(|d| d.find("pane", id).is_some());
        wait_for_layout(&ms, |layout| layout.lines().any(|line| line == format!("focus {id}")));
    };
    focused(&mut app, &ids[0]);
    // ⌃⇧⇥ shows the tab before, ⌃⇥ the next, coming round.
    key(&mut app, "down", 0x30, CONTROL | SHIFT, ["\u{19}"; 3]);
    focused(&mut app, &ids[3]);
    key(&mut app, "down", 0x30, CONTROL, ["\t"; 3]);
    focused(&mut app, &ids[0]);
    key(&mut app, "down", 0x30, CONTROL, ["\t"; 3]);
    focused(&mut app, &ids[1]);
    // ⌘] and ⌘[ go through the Panes of the Split shown.
    key(&mut app, "down", 0x1e, COMMAND, ["]", "]", "}"]);
    focused(&mut app, &ids[2]);
    key(&mut app, "down", 0x1e, COMMAND, ["]", "]", "}"]);
    focused(&mut app, &ids[1]);
    key(&mut app, "down", 0x21, COMMAND, ["[", "[", "{"]);
    focused(&mut app, &ids[2]);
    // Back at the Split, its Pane used last has the keys.
    key(&mut app, "down", 0x30, CONTROL, ["\t"; 3]);
    focused(&mut app, &ids[3]);
    key(&mut app, "down", 0x30, CONTROL | SHIFT, ["\u{19}"; 3]);
    focused(&mut app, &ids[2]);
    // None of these keys reached a program.
    for id in &ids {
        assert_eq!(ms.ok(&["read", id]).trim(), "", "{id} heard a key");
    }
}

#[test]
fn command_w_closes_a_terminal_at_once_unless_that_would_end_a_programs_work() {
    let ms = Moonship::new();
    let mut app = AppWindow::open_app(&ms);
    let close = |app: &mut AppWindow| key(app, "down", 0x0d, COMMAND, ["w"; 3]);
    // A shell waiting at its prompt closes at once.
    first_shell(&mut app);
    let shown = app.describe_until(|d| tabs(d).len() == 1 && d.find("pane", &tabs(d)[0]).is_some());
    let shell = tabs(&shown)[0].clone();
    // The first command may reach the PTY before the shell writes its
    // initial prompt. Keep the response on a line of its own.
    assert_eq!(app.ask(r"commit printf '\nready\n'"), "ok");
    key(&mut app, "down", 0x24, 0, RETURN);
    ms.wait_for_screen(&shell, |rows| rows.iter().any(|row| row.trim() == "ready"));
    close(&mut app);
    let shown = app.describe_until(|d| tabs(d).is_empty());
    assert!(shown.find("close", "card").is_none());
    // A program at work: the App asks first. Escape keeps it; return
    // closes it.
    let sleeper = ms.open(&["sleep", "600"]);
    ms.ok(&["focus", &sleeper]);
    app.describe_until(|d| d.find("pane", &sleeper).is_some());
    close(&mut app);
    let shown = app.describe_until(|d| d.find("close", "card").is_some());
    assert!(shown.find("close", "helpers-on").is_none() && shown.find("close", "helpers-off").is_none());
    // Nothing pasted goes past the card to the Terminal.
    assert_eq!(app.ask("paste pasted"), "ok");
    key(&mut app, "down", 0x35, 0, ["\u{1b}"; 3]);
    let shown = app.describe_until(|d| d.find("close", "card").is_none());
    assert_eq!(tabs(&shown), std::slice::from_ref(&sleeper));
    assert_eq!(app.ask("paste after"), "ok");
    ms.wait_for_screen(&sleeper, |rows| rows.iter().any(|row| row.contains("after")));
    assert_eq!(ms.ok(&["read", &sleeper]).trim(), "after");
    close(&mut app);
    app.describe_until(|d| d.find("close", "card").is_some());
    key(&mut app, "down", 0x24, 0, RETURN);
    app.describe_until(|d| tabs(d).is_empty() && d.find("close", "card").is_none());
    // A shell running something it was given: the App asks too, and its
    // Close button closes it.
    let shell = ms.open(&["sh"]);
    ms.ok(&["focus", &shell]);
    app.describe_until(|d| d.find("pane", &shell).is_some());
    ms.ok(&["write", &shell, "sh -c 'echo started; exec sleep 600'\r"]);
    ms.wait_for_screen(&shell, |rows| rows.iter().any(|row| row.trim() == "started"));
    close(&mut app);
    let shown = app.describe_until(|d| d.find("close", "confirm").is_some());
    app.click_at(shown.center("close", "confirm"));
    app.describe_until(|d| tabs(d).is_empty() && d.find("close", "card").is_none());
}

#[test]
fn a_cross_closes_what_it_stands_on_once_and_only_when_it_is_let_go_of_there() {
    let ms = Moonship::new();
    // Two shells side by side, and three tabs of shells with one name.
    let left = open_in(&ms, "orbit", &["sh"]);
    let right = open_in(&ms, "orbit", &["sh"]);
    ms.ok(&["join", &right, &left, "right"]);
    let shells: Vec<String> = (0..3).map(|_| open_in(&ms, "orbit", &["sh"])).collect();
    for id in [&left, &right].into_iter().chain(&shells) {
        ms.wait_for_screen(id, at_prompt);
    }
    ms.ok(&["focus", &left]);
    let mut app = AppWindow::open_app(&ms);
    assert_eq!(app.ask("resize 1440 900"), "ok");
    let cross = |d: &Described, id: &str| d.center("button", &format!("{id}.close"));
    app.describe_until(|d| d.find("pane", &right).is_some() && d.find("tab", &shells[2]).is_some());
    // The tabs get their names, and so their widths, a moment later.
    app.settles();
    let shown = app.describe();
    // Pressed and dragged off, it closes nothing and drags nothing; nor does
    // a press elsewhere let go of over it.
    let (at, pane) = (cross(&shown, &shells[0]), shown.center("pane", &right));
    for (from, to) in [(at, pane), (pane, at), (cross(&shown, &right), pane)] {
        let dragging = app.drag(from, to);
        assert!(dragging.0.iter().all(|(kind, ..)| kind != "drop"), "{:?}", dragging.0);
    }
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(tabs(&app.describe()).len(), 5);
    // A click whose second press comes too soon closes one tab: the cross
    // of the next is where the first was.
    for (kind, clicks) in [("down", 1), ("up", 1)] {
        assert_eq!(app.ask(&format!("mouse {kind} 0 {} {} {clicks}", at.0, at.1)), "ok");
    }
    app.describe_until(|d| tabs(d).len() == 4);
    for kind in ["down", "up"] {
        assert_eq!(app.ask(&format!("mouse {kind} 0 {} {} 2", at.0, at.1)), "ok");
    }
    std::thread::sleep(Duration::from_millis(300));
    let shown = app.describe();
    assert_eq!(tabs(&shown), [left.as_str(), &right, &shells[1], &shells[2]]);
    // The cross over a Pane closes that Pane, not the one with the keys. At
    // its prompt a shell goes at once; one that runs something asks.
    ms.ok(&["write", &right, "sh -c 'echo started; exec sleep 600'\r"]);
    ms.wait_for_screen(&right, |rows| rows.iter().any(|row| row.trim() == "started"));
    app.click_at(cross(&shown, &right));
    app.describe_until(|d| d.find("close", "card").is_some());
    key(&mut app, "down", 0x35, 0, ESCAPE);
    let shown = app.describe_until(|d| d.find("close", "card").is_none());
    app.click_at(cross(&shown, &right));
    let asked = app.describe_until(|d| d.find("close", "card").is_some());
    app.click_at(asked.center("close", "confirm"));
    app.describe_until(|d| d.find("pane", &right).is_none() && d.find("pane", &left).is_some());
    assert_eq!(tabs(&app.describe()), [left.as_str(), &shells[1], &shells[2]]);
    // The Core hears of the Pane with the keys a moment after the window
    // shows it.
    let deadline = patience();
    while !ms.ok(&["layout"]).contains(&format!("focus {left}\n")) {
        assert!(Instant::now() < deadline, "{}", ms.ok(&["layout"]));
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_terminal_whose_program_the_user_ends_closes_and_one_whose_program_ends_on_its_own_stays() {
    let ms = Moonship::new();
    let shell = ms.open(&["sh", "-c", "echo shell; exec cat"]);
    let interrupted = ms.open(&["sh", "-c", "echo interrupted; exec sleep 600"]);
    // Shown beside it, a program that hears the mouse and fails once a
    // file is there.
    let go = ms.dir.join("go");
    let script = format!("printf 'failed\\n\\033[?1003h\\033[?1006h'; while [ ! -e '{}' ]; do sleep 0.01; done; echo; echo cannot go on; exit 3", go.display());
    let failed = ms.open(&["sh", "-c", &script]);
    ms.ok(&["join", &failed, &interrupted, "right"]);
    let mut app = AppWindow::open_app(&ms);
    ms.ok(&["focus", &interrupted]);
    let shown = app.describe_until(|d| d.find("pane", &interrupted).is_some() && d.find("pane", &failed).is_some());
    for (id, first) in [(&interrupted, "interrupted"), (&failed, "failed")] {
        ms.wait_for_screen(id, |rows| rows[0] == first);
    }
    // Pointed at and scrolled over, which it is told, just before it ends.
    let (x, y) = shown.center("pane", &failed);
    assert_eq!(app.ask(&format!("mouse move 0 {x} {y}")), "ok");
    assert_eq!(app.ask(&format!("wheel {x} {y} -1")), "ok");
    ms.wait_for_screen(&failed, |rows| rows[1].matches("^[[<").count() == 2);
    std::fs::write(&go, "").unwrap();
    assert_eq!(ms.run(&["wait", &failed]).status.code(), Some(3));
    ms.ok(&["watch", &failed]);
    // Control-C, typed in the App, ends the program as the user ends one:
    // its Terminal closes, and the App shows the one beside it.
    key(&mut app, "down", 0x08, CONTROL, ["\x03", "c", "C"]);
    let shown = app.describe_until(|d| d.find("pane", &interrupted).is_none());
    // The one that ended on its own stays, to show how.
    assert_eq!(tabs(&shown), [shell.clone(), failed.clone()]);
    assert!(shown.find("pane", &failed).is_some(), "{:?}", shown.0);
    assert!(ms.ok(&["read", &failed]).lines().any(|row| row == "cannot go on"));
    // Typed to once its program is over, it stays all the same: the App
    // asks for a new Terminal after any close it asked for.
    key(&mut app, "down", 0x07, 0, ["x", "x", "X"]);
    assert_eq!(app.ask("new-terminal"), "ok");
    let shown = app.describe_until(|d| tabs(d).len() == 3);
    assert_eq!(tabs(&shown)[..2], [shell, failed]);
}

#[test]
fn closing_an_agent_asks_whether_its_helpers_close_too() {
    let ms = Moonship::new();
    // An Agent that opens a Helper when told to, then runs `then`.
    let agent_with_helper = |then: &str| {
        let script = format!(
            r"printf '\033]7501;state=working:app=test-agent\033\\'; read x; '{}' open sleep 600 >/dev/null; exec {then}",
            ms.dir.join("moonship").display()
        );
        let agent = ms.open(&["sh", "-c", &script]);
        wait_for_status(&ms, &agent, "working");
        ms.ok(&["write", &agent, "\r"]);
        let layout = wait_for_layout(&ms, |layout| layout.lines().any(|line| line.starts_with("helper ") && line.ends_with(&format!(" {agent}"))));
        let helper = layout.lines().find_map(|line| line.strip_prefix("helper ").and_then(|rest| rest.strip_suffix(&format!(" {agent}")))).unwrap().to_owned();
        ms.ok(&["focus", &agent]);
        (agent, helper)
    };
    let (agent, helper) = agent_with_helper("sleep 600");
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("pane", &agent).is_some());
    let close = |app: &mut AppWindow| key(app, "down", 0x0d, COMMAND, ["w"; 3]);
    // Its Helpers close with it, unless the user says otherwise.
    close(&mut app);
    let shown = app.describe_until(|d| d.find("close", "helpers-on").is_some());
    app.click_at(shown.center("close", "helpers-on"));
    let shown = app.describe_until(|d| d.find("close", "helpers-off").is_some());
    app.click_at(shown.center("close", "confirm"));
    let shown = app.describe_until(|d| tabs(d) == [helper.clone()]);
    assert!(shown.find("close", "card").is_none());
    ms.ok(&["close", &helper]);
    // A click beside the question answers nothing, and Escape keeps both;
    // then return closes both.
    let (agent, helper) = agent_with_helper("sleep 600");
    app.describe_until(|d| d.find("pane", &agent).is_some());
    close(&mut app);
    let shown = app.describe_until(|d| d.find("close", "card").is_some());
    let [x, y, _, _] = shown.find("close", "card").unwrap();
    app.click_at((x / 2, y / 2));
    assert!(app.describe().find("close", "card").is_some());
    key(&mut app, "down", 0x35, 0, ESCAPE);
    let shown = app.describe_until(|d| d.find("close", "card").is_none());
    assert_eq!(tabs(&shown).len(), 2);
    close(&mut app);
    app.describe_until(|d| d.find("close", "helpers-on").is_some());
    key(&mut app, "down", 0x24, 0, RETURN);
    let shown = app.describe_until(|d| tabs(d).is_empty());
    assert!(!tabs(&shown).contains(&helper));
    // With nothing at work in it but Helpers, the App still asks.
    let (agent, _) = agent_with_helper("sh");
    app.describe_until(|d| d.find("pane", &agent).is_some());
    ms.wait_for_screen(&agent, |rows| rows.iter().any(|row| row.trim_end().ends_with('$')));
    close(&mut app);
    app.describe_until(|d| d.find("close", "helpers-on").is_some());
    key(&mut app, "down", 0x24, 0, RETURN);
    app.describe_until(|d| tabs(d).is_empty());
}

/// Output whose screen takes ten times the bytes to keep that it took to
/// print: `rows` rows of 1024 cells, every cell styled unlike the one
/// before it, each row its own letter.
fn styled_rows(rows: usize) -> Vec<u8> {
    let mut out = b"\x1b[1;2;3;5;9;53;4:5;38;2;1;2;3;48;2;4;5;6;58;2;7;8;9m".to_vec();
    for row in 0..rows {
        for col in 0..1024 {
            out.extend_from_slice(if col % 2 == 0 { b"\x1b[7m" } else { b"\x1b[27m" });
            out.push(b'a' + (row % 26) as u8);
        }
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(b"\x1b[0m");
    out
}

/// Waits up to `seconds` for the screen of Terminal `id` to show `line`.
fn wait_for_line(ms: &Moonship, id: &str, line: &str) {
    wait_for_line_within(ms, id, line, PATIENCE);
}

/// As long as `within`: for one that comes after many megabytes.
fn wait_for_line_within(ms: &Moonship, id: &str, line: &str, within: Duration) {
    let deadline = Instant::now() + within;
    while !ms.ok(&["read", id]).lines().any(|row| row.trim() == line) {
        assert!(Instant::now() < deadline, "the screen never showed {line:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// An image sent as kitty's `icat` sends one, in chunks of 4096 bytes of
/// base64: `rows` rows tall, as many columns as `cols`, put where the
/// cursor is, unanswered; zeros, `bytes` of them in base64 all told.
fn image_in_chunks(cols: usize, rows: usize, bytes: usize) -> Vec<u8> {
    // Each chunk is a row of pixels: 4096 bytes of base64 carry 3072 bytes,
    // three to a pixel.
    let chunks = bytes / 4096;
    let mut out = Vec::new();
    for chunk in 0..chunks {
        let keys = match chunk {
            0 => format!("a=T,f=24,s=1024,v={chunks},c={cols},r={rows},q=2,m=1"),
            last if last == chunks - 1 => "m=0".to_owned(),
            _ => "m=1".to_owned(),
        };
        out.extend_from_slice(format!("\x1b_G{keys};").as_bytes());
        out.extend_from_slice(&[b'A'; 4096]);
        out.extend_from_slice(b"\x1b\\");
    }
    out
}

#[test]
fn text_after_an_image_stays_where_it_was_through_a_core_crash() {
    let ms = Moonship::new();
    // More than the output a Core checkpoints after: a checkpoint, which
    // holds no image as large, would come while the image comes; and after it, so
    // much output that none comes again before the crash, nor goes quiet.
    let image = ms.dir.join("image");
    std::fs::write(&image, image_in_chunks(4, 5, 1_536_000)).unwrap();
    let script = r#"read go; cat "$1"; echo after; while :; do printf '\r%70s\r' ''; sleep 0.005; done"#;
    let id = ms.open(&["sh", "-c", script, "sh", image.to_str().unwrap()]);
    ms.ok(&["write", &id, "go\r"]);
    wait_for_line(&ms, &id, "after");
    let before = ms.ok(&["read", &id]);
    // The image put the text after it four rows down and four columns in.
    assert_eq!(before.lines().take(6).collect::<Vec<_>>(), ["go", "", "", "", "", "    after"]);
    ms.crash_core();
    assert_eq!(ms.ok(&["read", &id]), before, "the text after the image comes back where it was");
}

#[test]
fn an_image_sent_before_the_last_checkpoint_is_gone_after_a_crash_and_a_program_putting_it_is_told() {
    let ms = Moonship::new();
    // Sends image 1 unanswered; once told, puts it and shows the first
    // eleven bytes of the answer, which an OK fills, its escapes left out.
    let script = "read go; printf '\\033_Ga=t,i=1,f=24,s=1,v=1,q=2;AAAA\\033\\\\'; echo sent; read put; \
                  stty raw -echo; printf '\\033_Ga=p,i=1,c=1,r=1,C=1\\033\\\\'; r=$(dd bs=1 count=11 2>/dev/null); stty sane; \
                  printf '%s\\n' \"$r\" | tr -d '\\033'; exec sleep 600";
    let id = ms.open(&["sh", "-c", script]);
    ms.ok(&["write", &id, "go\r"]);
    wait_for_line(&ms, &id, "sent");
    // A resize checkpoints the screen: a checkpoint holds no image that was
    // put nowhere, so as to stay small, and the Core rebuilt from it has none.
    ms.ok(&["resize", &id, "81", "24"]);
    ms.crash_core();
    ms.ok(&["write", &id, "put\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.starts_with("_Gi=1;")));
    let screen = ms.ok(&["read", &id]);
    assert!(screen.lines().any(|row| row == "_Gi=1;ENOE"), "the answer was not that the image is gone:\n{screen}");
}

#[test]
fn a_program_asking_whether_it_may_send_images_hears_yes_before_its_device_attributes() {
    let ms = Moonship::new();
    // As icat and yazi ask: a query of one pixel sent directly, then DA1;
    // both answers, twelve bytes and nine, shown without their escapes.
    let script = r#"stty raw -echo; printf '\033_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\033\\\033[c'; r=$(dd bs=1 count=21 2>/dev/null); stty sane; printf '%s\n' "$r" | tr -d '\033'; exec sleep 600"#;
    let id = ms.open(&["sh", "-c", script]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.starts_with("_G")));
    assert_eq!(ms.ok(&["read", &id]).lines().next(), Some("_Gi=31;OK\\[?62;22c"));
}

#[test]
fn a_core_crash_brings_back_a_screen_and_output_too_big_for_one_message() {
    let ms = Moonship::new();
    // A screen of some fifty megabytes, which the Core checkpoints whole,
    // then more output that adds no row, which the Keeper keeps raw: more
    // between them than one message carries.
    let (styled, filler) = (ms.dir.join("styled"), ms.dir.join("filler"));
    std::fs::write(&styled, styled_rows(900)).unwrap();
    std::fs::write(&filler, b"x\r".repeat(13_000_000)).unwrap();
    let script = r#"read go; cat "$1" "$2"; echo printed; read x; echo "got $x"; exec sleep 600"#;
    let id = ms.open(&["sh", "-c", script, "sh", styled.to_str().unwrap(), filler.to_str().unwrap()]);
    ms.ok(&["resize", &id, "1024", "40"]);
    ms.ok(&["write", &id, "go\r"]);
    wait_for_line_within(&ms, &id, "printed", 2 * PATIENCE);
    let before = ms.ok(&["read", &id, "--all"]);
    ms.crash_core();
    assert_eq!(ms.ok(&["read", &id, "--all"]), before, "history and screen come back exactly");
    ms.ok(&["write", &id, "one\r"]);
    wait_for_line(&ms, &id, "got one");
}

#[test]
fn a_screen_too_large_to_checkpoint_often_keeps_printing() {
    let ms = Moonship::new();
    // A screen of some fifty megabytes, then more output that adds no row
    // than the Keeper keeps between two checkpoints.
    let (styled, filler) = (ms.dir.join("styled"), ms.dir.join("filler"));
    std::fs::write(&styled, styled_rows(900)).unwrap();
    std::fs::write(&filler, b"x\r".repeat(30_000_000)).unwrap();
    let script = r#"read go; cat "$1" "$2"; echo printed; exec sleep 600"#;
    let id = ms.open(&["sh", "-c", script, "sh", styled.to_str().unwrap(), filler.to_str().unwrap()]);
    ms.ok(&["resize", &id, "1024", "40"]);
    ms.ok(&["write", &id, "go\r"]);
    wait_for_line_within(&ms, &id, "printed", 2 * PATIENCE);
}

#[test]
fn a_screen_too_large_for_one_message_resizes_and_outlives_a_crash_and_a_handoff() {
    let ms = Moonship::new();
    // A screen of some hundred and fifty megabytes.
    let styled = ms.dir.join("styled");
    std::fs::write(&styled, styled_rows(2600)).unwrap();
    let script = r#"read go; cat "$1"; echo printed; read x; stty size; read y; echo "got $y"; exec sleep 600"#;
    let id = ms.open(&["sh", "-c", script, "sh", styled.to_str().unwrap()]);
    ms.ok(&["resize", &id, "1024", "40"]);
    ms.ok(&["write", &id, "go\r"]);
    wait_for_line_within(&ms, &id, "printed", 2 * PATIENCE);
    // The program learns of a resize, which carries the whole screen.
    ms.ok(&["resize", &id, "1000", "50"]);
    ms.ok(&["write", &id, "\r"]);
    wait_for_line(&ms, &id, "50 1000");
    let before = ms.ok(&["read", &id, "--all"]);
    ms.crash_core();
    assert_eq!(ms.ok(&["read", &id, "--all"]), before, "history and screen come back exactly");
    ms.install_update();
    ms.ok(&["handoff"]);
    assert_eq!(ms.ok(&["read", &id, "--all"]), before, "history and screen come back exactly");
    ms.ok(&["write", &id, "two\r"]);
    wait_for_line(&ms, &id, "got two");
}

#[test]
fn a_core_that_dies_sending_a_large_screen_leaves_none_of_it_behind() {
    let ms = Moonship::new();
    let styled = ms.dir.join("styled");
    std::fs::write(&styled, styled_rows(2600)).unwrap();
    let script = r#"read go; cat "$1"; echo printed; exec sleep 600"#;
    let id = ms.open(&["sh", "-c", script, "sh", styled.to_str().unwrap()]);
    ms.ok(&["resize", &id, "1024", "40"]);
    ms.ok(&["write", &id, "go\r"]);
    wait_for_line(&ms, &id, "printed");
    // A resize sends the whole screen, in pieces: the Core dies partway.
    ms.ok(&["resize", &id, "1000", "50"]);
    std::thread::sleep(Duration::from_millis(100));
    ms.crash_core();
    // What the Keeper keeps of the next Core's screen is that screen alone,
    // once it has it all: what is typed next reaches the Keeper after it.
    ms.ok(&["resize", &id, "1010", "45"]);
    ms.ok(&["write", &id, "z"]);
    wait_for_line(&ms, &id, "z");
    let before = ms.ok(&["read", &id, "--all"]);
    ms.crash_core();
    assert_eq!(ms.ok(&["read", &id, "--all"]), before, "history and screen come back exactly");
}

#[test]
fn the_history_keeps_as_many_rows_as_fit_in_its_bytes() {
    let ms = Moonship::new();
    // Rows of 1024 box-drawing characters, three bytes each: some twenty
    // megabytes of text, read whole.
    let rows = ms.dir.join("rows");
    std::fs::write(&rows, ("─".repeat(1024) + "\r\n").repeat(6000)).unwrap();
    let id = ms.open(&["sh", "-c", r#"read go; cat "$1"; echo printed; exec sleep 600"#, "sh", rows.to_str().unwrap()]);
    ms.ok(&["resize", &id, "1024", "40"]);
    ms.ok(&["write", &id, "go\r"]);
    wait_for_line(&ms, &id, "printed");
    let history = ms.ok(&["read", &id, "--all"]);
    // The history's, then the screen's above "printed" and the cursor's.
    assert_eq!(history.lines().filter(|row| *row == "─".repeat(1024)).count(), vt::HISTORY_BYTES / (3072 + vt::HISTORY_ROW_BYTES) + 38);
}

#[test]
fn a_paste_of_any_size_reaches_the_program_whole() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "stty raw -echo; head -c 70000000 | wc -c; exec sleep 600"]);
    let mut app = AppWindow::open(&ms, &id);
    // More than any one message between the Core and the Keeper carries.
    assert_eq!(app.ask(&format!("paste {}", "x".repeat(70_000_000))), "ok");
    wait_for_line_within(&ms, &id, "70000000", 2 * PATIENCE);
}

/// Waits until `moonship status` says exactly this.
fn wait_until_status_is(ms: &Moonship, wanted: &str) {
    let deadline = patience();
    while ms.ok(&["status"]) != wanted {
        assert!(Instant::now() < deadline, "status is {:?}, never {wanted:?}", ms.ok(&["status"]));
        std::thread::sleep(Duration::from_millis(10));
    }
}

impl Moonship {
    /// What the Sidebar shows of the only Terminal there is.
    fn only_facts(&self) -> String {
        let sidebar = self.follow();
        sidebar.next();
        sidebar.next()
    }
}

#[test]
fn a_program_that_asks_for_attention_but_reports_nothing_waits_for_you_inferred() {
    let ms = Moonship::new();
    // Progress asks for nothing; a notification does, and says what for.
    let script = r"printf '\033]9;4;1;50\033\\'; sleep 0.2; printf '\033]9;Approve the plan?\033\\'; read x;
        printf '\a'; echo rang; read x; sleep 2.5; printf '\a'; read x; printf '\033]777;notify;Agent;Your turn\033\\'; read x";
    let agent = ms.open(&["sh", "-c", script]);
    let waiting = format!("{agent}\tblocked\t-\t-\tApprove the plan?\tinferred\n");
    wait_until_status_is(&ms, &waiting);
    wait_for_layout(&ms, |l| l.contains(&format!("unseen {agent}\n")));
    let facts = format!("terminal {agent}\t-\tsh\t-\tblocked\t-\t-\tApprove the plan?\t1\tinferred\n");
    assert_eq!(ms.only_facts(), facts);
    // What was guessed outlives a crash and a Handoff, and counts once.
    ms.crash_core();
    assert_eq!(ms.ok(&["status"]), waiting);
    assert_eq!(ms.only_facts(), facts);
    ms.install_update();
    ms.ok(&["handoff"]);
    assert_eq!(ms.ok(&["status"]), waiting);
    assert_eq!(ms.only_facts(), facts);
    // An answer leaves it idle, for nothing tells whether it works; a bell
    // that answers a key just pressed asks for nothing.
    ms.ok(&["write", &agent, "\r"]);
    ms.wait_for_screen(&agent, |rows| rows.contains(&"rang"));
    let idle = format!("{agent}\tidle\t-\t-\t\tinferred\n");
    assert_eq!(ms.ok(&["status"]), idle);
    assert!(!ms.ok(&["layout"]).contains("unseen"));
    // A bell when nobody just typed asks for the user again.
    ms.ok(&["write", &agent, "\r"]);
    std::thread::sleep(Duration::from_secs(2));
    wait_until_status_is(&ms, &format!("{agent}\tblocked\t-\t-\t\tinferred\n"));
    assert_eq!(ms.only_facts(), format!("terminal {agent}\t-\tsh\t-\tblocked\t-\t-\t\t2\tinferred\n"));
    // A notification asks for the user however soon after typing it comes.
    ms.ok(&["write", &agent, "\r"]);
    wait_until_status_is(&ms, &format!("{agent}\tblocked\t-\t-\tAgent: Your turn\tinferred\n"));
    assert_eq!(ms.only_facts(), format!("terminal {agent}\t-\tsh\t-\tblocked\t-\t-\tAgent: Your turn\t3\tinferred\n"));
}

#[test]
fn an_agent_that_asks_whether_to_trust_its_folder_waits_for_you() {
    let ms = Moonship::new();
    // As Claude Code, Codex and Antigravity ask: on their screen alone,
    // before they report anything or take their first message.
    for asks in ["  Yes, I trust this folder", "  Trust this folder? Codex can read it", "Do you trust the contents of this project?", " Adding a new directory:"] {
        let agent = ms.open(&["sh", "-c", &format!("echo 'Accessing workspace:'; echo '{asks}'; read x; echo began; read x")]);
        // A window hears it as well, though nothing else of it changes.
        let sidebar = ms.follow();
        while !sidebar.next().contains("\tblocked\t-\t-\tAsks whether you trust this folder\t") {}
        wait_until_status_is(&ms, &format!("{agent}\tblocked\t-\t-\tAsks whether you trust this folder\tinferred\n"));
        wait_for_layout(&ms, |l| l.contains(&format!("unseen {agent}\n")));
        // The answer ends it, and the words left on the screen ask no more.
        ms.ok(&["write", &agent, "\r"]);
        ms.wait_for_screen(&agent, |rows| rows.contains(&"began"));
        std::thread::sleep(Duration::from_millis(2500));
        assert_eq!(ms.ok(&["status"]), format!("{agent}\tidle\t-\t-\t\tinferred\n"));
        ms.ok(&["close", &agent]);
    }
    // The same words asked of a program by the user, or said by an agent
    // that reports what it does, are no question.
    let shell = ms.open(&["sh"]);
    ms.ok(&["write", &shell, "echo I trust this folder\r"]);
    let speaks = ms.open(&["sh", "-c", r"printf '\033]7501;state=working:app=test-agent\033\\'; echo 'Do you trust this folder?'; read x"]);
    ms.wait_for_screen(&speaks, |rows| rows.contains(&"Do you trust this folder?"));
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(ms.ok(&["status"]), format!("{speaks}\tworking\t-\ttest-agent\t\n"));
}

#[test]
fn a_reported_status_outweighs_any_guess_and_a_guess_ends_with_its_program() {
    let ms = Moonship::new();
    // Once a program reports its Status, its bells and notifications ask
    // for nothing it does not report, and nothing guessed before is left.
    let script = r"printf '\033]777;notify;Codex;Turn complete\033\\'; read x;
        printf '\033]7501;state=working:app=test-agent\033\\'; sleep 2.5; printf '\a\033]99;;Look\033\\'; echo rang; read x;
        printf '\033]7501;state=clear\033\\'; echo cleared; read x";
    let reporting = ms.open(&["sh", "-c", script]);
    wait_until_status_is(&ms, &format!("{reporting}\tblocked\t-\t-\tCodex: Turn complete\tinferred\n"));
    ms.ok(&["write", &reporting, "\r"]);
    ms.wait_for_screen(&reporting, |rows| rows.contains(&"rang"));
    assert_eq!(ms.ok(&["status"]), format!("{reporting}\tworking\t-\ttest-agent\t\n"));
    assert_eq!(ms.only_facts(), format!("terminal {reporting}\t-\tsh\t-\tworking\t-\ttest-agent\t\t1\n"));
    ms.ok(&["write", &reporting, "\r"]);
    ms.wait_for_screen(&reporting, |rows| rows.contains(&"cleared"));
    assert_eq!(ms.ok(&["status"]), "");
    ms.ok(&["close", &reporting]);
    // A guess ends with the program it was made of, even one waiting.
    let go = ms.dir.join("go");
    let script = format!(r"printf '\033]9;Waiting\033\\'; while [ ! -e '{}' ]; do sleep 0.05; done", go.display());
    let waiting = ms.open(&["sh", "-c", &script]);
    wait_until_status_is(&ms, &format!("{waiting}\tblocked\t-\t-\tWaiting\tinferred\n"));
    wait_for_layout(&ms, |l| l.contains(&format!("unseen {waiting}\n")));
    std::fs::write(&go, "").unwrap();
    assert_eq!(ms.exit_code(&waiting), Some(0));
    wait_until_status_is(&ms, "");
    assert!(!ms.ok(&["layout"]).contains("unseen"));
    ms.crash_core();
    assert_eq!(ms.ok(&["status"]), "");
}

#[test]
fn an_agent_guessed_to_be_one_can_open_helpers() {
    let ms = Moonship::new();
    let bin = env!("CARGO_BIN_EXE_moonship");
    let script = format!(r"printf '\033]9;Ready\033\\'; while read x; do '{bin}' open -- sleep 600; done");
    let agent = ms.open(&["sh", "-c", &script]);
    wait_until_status_is(&ms, &format!("{agent}\tblocked\t-\t-\tReady\tinferred\n"));
    let helper = open_helper(&ms, &agent);
    assert_eq!(ms.ok(&["layout"]), format!("tab {agent}\nhelper {helper} {agent}\n"));
}

#[test]
fn each_new_request_for_attention_counts_once() {
    let ms = Moonship::new();
    let script = format!(
        r"w() {{ while [ ! -e '{}'/$1 ]; do sleep 0.05; done; }}
        printf '\033]9;First\033\\'; printf '\033]9;First\033\\'; echo twice; w look;
        printf '\033]9;First\033\\'; echo again; w other; printf '\033]9;Second\033\\'; echo second; w bell;
        printf '\a'; printf '\a'; echo bells; read x",
        ms.dir.display()
    );
    let agent = ms.open(&["sh", "-c", &script]);
    let facts = |message: &str, marks: u32| format!("terminal {agent}\t-\tsh\t-\tblocked\t-\t-\t{message}\t{marks}\tinferred\n");
    let unseen = || ms.ok(&["layout"]).contains(&format!("unseen {agent}\n"));
    // The same request again, before the user looked, is the same time.
    ms.wait_for_screen(&agent, |rows| rows.contains(&"twice"));
    assert_eq!(ms.only_facts(), facts("First", 1));
    // Once they looked, it is another.
    ms.ok(&["focus", &agent]);
    assert!(!unseen());
    std::fs::write(ms.dir.join("look"), "").unwrap();
    ms.wait_for_screen(&agent, |rows| rows.contains(&"again"));
    assert_eq!(ms.only_facts(), facts("First", 2));
    assert!(unseen());
    // Another request is another time, looked at or not; bells too.
    std::fs::write(ms.dir.join("other"), "").unwrap();
    ms.wait_for_screen(&agent, |rows| rows.contains(&"second"));
    assert_eq!(ms.only_facts(), facts("Second", 3));
    std::fs::write(ms.dir.join("bell"), "").unwrap();
    ms.wait_for_screen(&agent, |rows| rows.contains(&"bells"));
    assert_eq!(ms.only_facts(), facts("", 4));
}

#[test]
fn the_sidebar_hears_at_once_that_an_agent_guessed_to_wait_was_answered() {
    let ms = Moonship::new();
    // It echoes nothing and says nothing back.
    let agent = ms.open(&["sh", "-c", r"stty -echo; printf '\033]9;Ask\033\\'; read x; exec sleep 600"]);
    wait_until_status_is(&ms, &format!("{agent}\tblocked\t-\t-\tAsk\tinferred\n"));
    let sidebar = ms.follow();
    assert_eq!(sidebar.next(), format!("tab {agent}\nunseen {agent}\n"));
    assert_eq!(sidebar.next(), format!("terminal {agent}\t-\tsh\t-\tblocked\t-\t-\tAsk\t1\tinferred\n"));
    ms.ok(&["write", &agent, "\r"]);
    let mut told = [sidebar.next(), sidebar.next()];
    told.sort();
    assert_eq!(told, [format!("tab {agent}\n"), format!("terminal {agent}\t-\tsh\t-\tidle\t-\t-\t\t1\tinferred\n")]);
}

#[test]
fn the_sidebar_hears_what_a_program_in_front_of_a_shell_asks_and_that_it_left() {
    let ms = Moonship::new();
    let shell = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&shell, at_prompt);
    let sidebar = ms.follow();
    assert_eq!(sidebar.next(), format!("tab {shell}\n"));
    assert_eq!(sidebar.next(), format!("terminal {shell}\t-\tsh\t-\t-\t-\t-\t\t0\n"));
    // Each what the Sidebar is told of the Terminal next, past its layout.
    let told = || {
        (0..3).map(|_| sidebar.next()).find(|told| told.starts_with("terminal ")).expect("nothing told of the Terminal")
    };
    // A program in front of the shell asks with a notification; answered,
    // it is idle, and once its shell has the terminal again the guess ends.
    ms.ok(&["write", &shell, r#"sh -c "printf '\033]9;Look\033\\\\'; read x""#]);
    ms.ok(&["write", &shell, "\r"]);
    assert_eq!(told(), format!("terminal {shell}\t-\tsh\t-\tblocked\t-\t-\tLook\t1\tinferred\n"));
    ms.ok(&["write", &shell, "\r"]);
    assert_eq!(told(), format!("terminal {shell}\t-\tsh\t-\tidle\t-\t-\t\t1\tinferred\n"));
    assert_eq!(told(), format!("terminal {shell}\t-\tsh\t-\t-\t-\t-\t\t1\n"));
    // A bell, rung when nobody just typed, asks too.
    ms.ok(&["write", &shell, r#"sh -c "sleep 2.5; printf '\a'; read x""#]);
    ms.ok(&["write", &shell, "\r"]);
    assert_eq!(told(), format!("terminal {shell}\t-\tsh\t-\tblocked\t-\t-\t\t2\tinferred\n"));
    ms.ok(&["write", &shell, "\r"]);
    assert_eq!(told(), format!("terminal {shell}\t-\tsh\t-\tidle\t-\t-\t\t2\tinferred\n"));
    assert_eq!(told(), format!("terminal {shell}\t-\tsh\t-\t-\t-\t-\t\t2\n"));
}

#[test]
fn a_working_agents_arc_turns_while_it_is_in_sight_and_nothing_is_drawn_for_one_that_is_not() {
    let ms = Moonship::new();
    let agent = open_in(&ms, "agent", &["sh", "-c", DONES]);
    wait_for_status(&ms, &agent, "working");
    // What is opened a second later stands over it in the list.
    std::thread::sleep(Duration::from_millis(1100));
    let shells: Vec<String> = (1..=9).map(|n| open_in(&ms, &format!("work-{n}"), &["sh", "-c", "exec cat"])).collect();
    ms.ok(&["focus", &shells[0]]);
    let mut app = AppWindow::open_app(&ms);
    assert_eq!(app.ask("resize 900 700"), "ok");
    app.describe_until(|d| d.find("pane", &shells[0]).is_some() && d.find("workspace", "local.agent").is_some());
    // Not asked to turn in a test, it draws nothing of itself.
    app.settles();
    assert_eq!(app.ask("animate on"), "ok");
    // Turning, it draws some 24 frames a second, and no more: a slow Mac
    // draws fewer.
    let turns = |app: &mut AppWindow| {
        let (before, since, deadline) = (app.frames(), Instant::now(), patience());
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let (drawn, took) = (app.frames() - before, since.elapsed());
            assert!(drawn as f64 <= 40. * took.as_secs_f64() && Instant::now() < deadline, "{drawn} frames in {took:?}");
            if drawn >= 6 {
                return;
            }
        }
    };
    turns(&mut app);
    // Done, nothing turns; at work again, it does.
    ms.ok(&["write", &agent, "\r"]);
    wait_for_status(&ms, &agent, "done");
    app.settles();
    ms.ok(&["write", &agent, "\r"]);
    wait_for_status(&ms, &agent, "working");
    turns(&mut app);
    // In a project that is shut the line of that turns for it.
    let row = format!("local.{agent}");
    let arrow = app.describe().center("fold", "local.agent");
    app.click_at(arrow);
    app.describe_until(|d| d.find("agent", &row).is_none());
    turns(&mut app);
    app.click_at(arrow);
    app.describe_until(|d| d.find("agent", &row).is_some());
    turns(&mut app);
    // The list put away, or its row below the window's bottom, nobody sees it
    // turn.
    for shown in [false, true] {
        let away = app.describe().center("button", "sidebar");
        app.click_at(away);
        app.describe_until(|d| d.find("edge", "sidebar").is_some() == shown);
        if shown { turns(&mut app) } else { app.settles() }
    }
    // What is written in after it stands over it. The one in front is written
    // in last and stands on top, where the list shows it with nothing to scroll.
    std::thread::sleep(Duration::from_millis(1100));
    for shell in shells.iter().rev() {
        ms.ok(&["write", shell, "\r"]);
    }
    assert_eq!(app.ask("resize 900 360"), "ok");
    app.describe_until(|d| d.find("workspace", "local.agent").is_some_and(|row| row[1] >= 720));
    app.settles();
    // Its tab shows it too, wherever its row is.
    ms.ok(&["focus", &agent]);
    app.describe_until(|d| d.find("pane", &agent).is_some());
    assert_eq!(app.ask("wheel 100 300 20"), "ok");
    app.describe_until(|d| d.find("workspace", "local.agent").is_some_and(|row| row[1] >= 720));
    turns(&mut app);
}

#[test]
fn an_agent_run_from_a_shell_ends_when_the_shell_takes_the_terminal_back() {
    let ms = Moonship::new();
    // An interactive shell, with job control and no shell integration.
    let shell = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&shell, |rows| rows.iter().any(|row| row.ends_with('$')));
    // An Agent that reports: once it is gone and the shell has the terminal
    // again, its work under way is over, also after a crash while another
    // program runs in front.
    ms.ok(&["write", &shell, "sh -c \"printf '\\033]7501;state=working:app=test-agent\\033\\\\\\\\'; read x\"\r"]);
    wait_for_status(&ms, &shell, "working");
    ms.ok(&["write", &shell, "\r"]);
    wait_until_status_is(&ms, "");
    ms.ok(&["write", &shell, "echo reading; cat\r"]);
    ms.wait_for_screen(&shell, |rows| rows.contains(&"reading"));
    std::thread::sleep(Duration::from_millis(200));
    ms.crash_core();
    assert_eq!(ms.ok(&["status"]), "");
    ms.ok(&["write", &shell, "\x03"]);
    // What is typed before it is gone would go with it.
    ms.wait_for_screen(&shell, |rows| rows.iter().rev().find(|row| !row.is_empty()).is_some_and(|row| row.ends_with('$')));
    // One guessed to be one, too.
    ms.ok(&["write", &shell, "sh -c \"printf '\\033]9;Ready\\033\\\\\\\\'; read x\"\r"]);
    wait_until_status_is(&ms, &format!("{shell}\tblocked\t-\t-\tReady\tinferred\n"));
    ms.ok(&["write", &shell, "\r"]);
    wait_until_status_is(&ms, "");
    ms.crash_core();
    assert_eq!(ms.ok(&["status"]), "");
    // A Core that comes after a crash ends what was guessed of an Agent
    // that ran in front and left while no Core ran.
    ms.ok(&["write", &shell, "printf '\\033]9;Ready\\033\\\\'; sleep 0.3; sh -c 'echo printing; sleep 2'\r"]);
    ms.wait_for_screen(&shell, |rows| rows.contains(&"printing"));
    assert_eq!(ms.ok(&["status"]), format!("{shell}\tblocked\t-\t-\tReady\tinferred\n"));
    std::thread::sleep(Duration::from_millis(200));
    let core = ms.core_pid();
    assert!(Command::new("kill").args(["-STOP", core.trim()]).status().unwrap().success());
    std::thread::sleep(Duration::from_millis(2500));
    ms.crash_core();
    assert_eq!(ms.ok(&["status"]), "");
    // A Core that comes after a crash or a Handoff, while an Agent that
    // echoes nothing runs in front, knows it ran there.
    let quiet = "sh -c \"stty -echo; printf '\\033]7501;state=working:app=test-agent\\033\\\\\\\\'; read x\"\r";
    for restart in ["crash", "handoff"] {
        ms.ok(&["write", &shell, quiet]);
        wait_for_status(&ms, &shell, "working");
        if restart == "crash" {
            ms.crash_core();
        } else {
            ms.install_update();
            ms.ok(&["handoff"]);
        }
        ms.ok(&["write", &shell, "\r"]);
        wait_until_status_is(&ms, "");
    }
    // A Core that comes after a crash ends what an Agent gone while no Core
    // ran had under way.
    ms.ok(&["write", &shell, "sh -c \"printf '\\033]7501;state=working:app=test-agent\\033\\\\\\\\'; sleep 1; echo left\"\r"]);
    wait_for_status(&ms, &shell, "working");
    let core = ms.core_pid();
    assert!(Command::new("kill").args(["-STOP", core.trim()]).status().unwrap().success());
    std::thread::sleep(Duration::from_millis(1500));
    ms.crash_core();
    ms.wait_for_screen(&shell, |rows| rows.iter().any(|row| row.ends_with("left")));
    assert_eq!(ms.ok(&["status"]), "");
    // An Agent that clears what it reported leaves nothing for the shell to
    // end: a request for attention after it stands.
    ms.ok(&["write", &shell, "sh -c \"printf '\\033]7501;state=working:app=test-agent\\033\\\\\\\\'; sleep 0.5; printf '\\033]7501;state=clear\\033\\\\\\\\'; read x\"\r"]);
    wait_for_status(&ms, &shell, "working");
    wait_until_status_is(&ms, "");
    ms.ok(&["write", &shell, "\r"]);
    // After the bell use shell builtins only. An external sleep can take
    // the foreground before the Core sees the bell, then legitimately
    // clear the inferred request when it gives the terminal back.
    ms.ok(&["write", &shell, "sleep 2.5; printf '\\a'; echo; echo stands\r"]);
    // A shell with echo disabled can leave its prompt on the current line.
    // Give the result its own line, distinct from the command itself.
    ms.wait_for_screen(&shell, |rows| rows.contains(&"stands"));
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(ms.ok(&["status"]), format!("{shell}\tblocked\t-\t-\t\tinferred\n"));
    // A program that is no shell keeps what it reports when it takes the
    // terminal back from a program it ran in front.
    let script = r#"use POSIX; $| = 1; $SIG{TTOU} = 'IGNORE';
        print "\e]7501;state=working:app=test-agent\e\\";
        my $pid = fork();
        if ($pid == 0) { setpgid(0, 0); tcsetpgrp(0, getpgrp()); print "child\n"; my $line = <STDIN>; exit 0; }
        setpgid($pid, $pid); waitpid($pid, 0); tcsetpgrp(0, getpgrp()); print "back\n"; my $x = <STDIN>;"#;
    let program = ms.open(&["perl", "-e", script]);
    ms.wait_for_screen(&program, |rows| rows.contains(&"child"));
    ms.ok(&["write", &program, "\r"]);
    ms.wait_for_screen(&program, |rows| rows.contains(&"back"));
    assert!(ms.ok(&["status"]).ends_with(&format!("\n{program}\tworking\t-\ttest-agent\t\n")), "it keeps what it reported");
}

#[test]
fn what_a_gone_agent_finished_stays_until_a_new_request_for_attention_supersedes_it() {
    let ms = Moonship::new();
    let shell = ms.open(&["sh", "-i"]);
    let prompt = |rows: &[&str]| rows.iter().rev().find(|row| !row.is_empty()).is_some_and(|row| row.ends_with('$'));
    ms.wait_for_screen(&shell, prompt);
    let report = |state: &str| format!("printf '\\033]7501;state={state}:app=test-agent\\033\\\\\\\\'");
    let done = format!("{shell}\tdone\t-\ttest-agent\t\n");
    let waiting = |asked: &str| format!("{shell}\tblocked\t-\t-\t{asked}\tinferred\n");
    // An Agent finishes, then asks for attention while it is in front: no
    // more than what it says. Gone, what it finished is the last it said.
    let finish = |n: u32| {
        let agent = format!("sh -c \"{}; echo reported-{n}; read x; printf '\\033]9;Ping\\033\\\\\\\\'; echo asked-{n}; read x\"\r", report("done"));
        ms.ok(&["write", &shell, &agent]);
        ms.wait_for_screen(&shell, |rows| rows.contains(&format!("reported-{n}").as_str()));
        ms.ok(&["write", &shell, "\r"]);
        ms.wait_for_screen(&shell, |rows| rows.contains(&format!("asked-{n}").as_str()));
        assert_eq!(ms.ok(&["status"]), done);
        ms.ok(&["write", &shell, "\r"]);
        ms.wait_for_screen(&shell, prompt);
        assert_eq!(ms.ok(&["status"]), done);
    };
    finish(1);
    // What the next reports is its own.
    finish(2);
    // A request for attention from what runs next supersedes it, and waits
    // for you, also after a crash.
    ms.ok(&["write", &shell, "sleep 2.5; printf '\\a'; echo later-3\r"]);
    ms.wait_for_screen(&shell, |rows| rows.contains(&"later-3"));
    assert_eq!(ms.ok(&["status"]), waiting(""));
    assert!(ms.ok(&["layout"]).contains(&format!("unseen {shell}\n")), "it waits for you");
    ms.crash_core();
    assert_eq!(ms.ok(&["status"]), waiting(""));
    // What the next finished stays through a Handoff, until what runs after
    // it asks.
    finish(4);
    ms.install_update();
    ms.ok(&["handoff"]);
    assert_eq!(ms.ok(&["status"]), done);
    ms.ok(&["write", &shell, "printf '\\033]9;Next\\033\\\\'; echo later-4\r"]);
    ms.wait_for_screen(&shell, |rows| rows.contains(&"later-4"));
    assert_eq!(ms.ok(&["status"]), waiting("Next"));
    // And through a crash while what runs after it is in front, before it
    // asks; gone in turn, what it asked for is over.
    finish(5);
    ms.ok(&["write", &shell, "sh -c \"sleep 2.5; printf '\\\\a'; echo later-5; read z\"\r"]);
    std::thread::sleep(Duration::from_millis(500));
    ms.crash_core();
    ms.wait_for_screen(&shell, |rows| rows.contains(&"later-5"));
    assert_eq!(ms.ok(&["status"]), waiting(""));
    ms.ok(&["write", &shell, "\r"]);
    wait_until_status_is(&ms, "");
    // What the shell itself reports after it is its own, and stands, also
    // after a crash.
    finish(6);
    ms.ok(&["write", &shell, "printf '\\033]7501;state=done:app=test-agent\\033\\\\'; echo reported\r"]);
    ms.wait_for_screen(&shell, |rows| rows.contains(&"reported"));
    ms.crash_core();
    // Keep the shell in front for this last bell. With job control the
    // Core can see sleep in front when the command echoes. Its exit then
    // makes the bell a request from the next program, as in later-3.
    ms.ok(&["write", &shell, "set +m; sleep 2.5; printf '\\a'; echo rang\r"]);
    ms.wait_for_screen(&shell, |rows| rows.contains(&"rang"));
    assert_eq!(ms.ok(&["status"]), done);
}

#[test]
fn a_new_agents_report_replaces_what_a_gone_agent_left() {
    let ms = Moonship::new();
    let shell = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&shell, at_prompt);
    let done_claude = format!("{shell}\tdone\t-\tclaude\t\n");
    let working_codex = format!("{shell}\tworking\t-\tcodex\t\n");
    // Agent A reports as the root record and exits: its finished Status stays.
    ms.ok(&["write", &shell, "sh -c \"printf '\\033]7501;state=done:app=claude\\033\\\\\\\\'; echo a-done; read x\"\r"]);
    ms.wait_for_screen(&shell, |rows| rows.contains(&"a-done"));
    assert_eq!(ms.ok(&["status"]), done_claude);
    ms.ok(&["write", &shell, "\r"]);
    ms.wait_for_screen(&shell, at_prompt);
    assert_eq!(ms.ok(&["status"]), done_claude);
    // Plain output after A leaves does not drop what A finished.
    ms.ok(&["write", &shell, "echo plain-after-a\r"]);
    ms.wait_for_screen(&shell, |rows| rows.contains(&"plain-after-a") && at_prompt(rows));
    assert_eq!(ms.ok(&["status"]), done_claude);
    // Agent B reports with a non-empty id: A's gone root record is dropped,
    // so status and the Sidebar show B alone, also after a Core crash.
    ms.ok(&["write", &shell, "sh -c \"printf '\\033]7501;state=working:id=main:app=codex\\033\\\\\\\\'; echo b-working; read x\"\r"]);
    ms.wait_for_screen(&shell, |rows| rows.contains(&"b-working"));
    assert_eq!(ms.ok(&["status"]), working_codex);
    assert_eq!(ms.only_facts(), format!("terminal {shell}\t-\tsh\t-\tworking\t-\tcodex\t\t1\n"));
    ms.crash_core();
    assert_eq!(ms.ok(&["status"]), working_codex);
    // Once B leaves, A's gone record does not reappear.
    ms.ok(&["write", &shell, "\r"]);
    ms.wait_for_screen(&shell, at_prompt);
    assert_eq!(ms.ok(&["status"]), "");
    // Through a crash while A's gone record waits: B's non-root record without
    // an app does not inherit A's app either.
    ms.ok(&["write", &shell, "sh -c \"printf '\\033]7501;state=done:app=claude\\033\\\\\\\\'; echo a2-done; read x\"\r"]);
    ms.wait_for_screen(&shell, |rows| rows.contains(&"a2-done"));
    ms.ok(&["write", &shell, "\r"]);
    ms.wait_for_screen(&shell, at_prompt);
    assert_eq!(ms.ok(&["status"]), done_claude);
    ms.crash_core();
    ms.ok(&["write", &shell, "sh -c \"printf '\\033]7501;state=blocked:id=task/1:kind=question\\033\\\\\\\\'; echo b2-blocked; read x\"\r"]);
    ms.wait_for_screen(&shell, |rows| rows.contains(&"b2-blocked"));
    let blocked_b2 = format!("{shell}\tblocked\tquestion\t-\t\n");
    assert_eq!(ms.ok(&["status"]), blocked_b2);
    ms.crash_core();
    assert_eq!(ms.ok(&["status"]), blocked_b2);
    ms.ok(&["write", &shell, "\r"]);
    ms.wait_for_screen(&shell, at_prompt);
    assert_eq!(ms.ok(&["status"]), "");
    // A new Agent that reports done right after a gone Agent's seen done is
    // judged afresh, so it waits unseen again and counts a new mark.
    ms.ok(&["write", &shell, "sh -c \"printf '\\033]7501;state=done:app=claude\\033\\\\\\\\'; echo a3-done; read x\"\r"]);
    ms.wait_for_screen(&shell, |rows| rows.contains(&"a3-done"));
    assert!(ms.ok(&["layout"]).contains(&format!("unseen {shell}\n")));
    ms.ok(&["focus", &shell]);
    assert!(!ms.ok(&["layout"]).contains(&format!("unseen {shell}\n")));
    ms.ok(&["write", &shell, "\r"]);
    ms.wait_for_screen(&shell, at_prompt);
    assert_eq!(ms.ok(&["status"]), done_claude);
    assert!(!ms.ok(&["layout"]).contains(&format!("unseen {shell}\n")));
    ms.ok(&["write", &shell, "sh -c \"printf '\\033]7501;state=done:id=main:app=codex\\033\\\\\\\\'; echo b3-done; read x\"\r"]);
    ms.wait_for_screen(&shell, |rows| rows.contains(&"b3-done"));
    assert_eq!(ms.ok(&["status"]), format!("{shell}\tdone\t-\tcodex\t\n"));
    assert!(ms.ok(&["layout"]).contains(&format!("unseen {shell}\n")), "B must wait unseen again");
    assert_eq!(ms.only_facts(), format!("terminal {shell}\t-\tsh\t-\tdone\t-\tcodex\t\t5\n"));
    // Clearing a gone unseen Agent's Status also tells Sidebar followers it no
    // longer waits unseen.
    ms.ok(&["write", &shell, "\r"]);
    ms.wait_for_screen(&shell, at_prompt);
    let sidebar = ms.follow();
    assert_eq!(sidebar.next(), format!("tab {shell}\nunseen {shell}\nfocus {shell}\n"));
    assert_eq!(sidebar.next(), format!("terminal {shell}\t-\tsh\t-\tdone\t-\tcodex\t\t5\n"));
    ms.ok(&["write", &shell, "printf '\\033]7501;state=clear\\033\\\\'; echo b4-clear\r"]);
    ms.wait_for_screen(&shell, |rows| rows.contains(&"b4-clear"));
    let mut told = [sidebar.next(), sidebar.next()];
    told.sort();
    assert_eq!(told, [format!("tab {shell}\nfocus {shell}\n"), format!("terminal {shell}\t-\tsh\t-\t-\t-\t-\t\t5\n")]);
}

#[test]
fn a_quiet_inferred_agent_ends_when_its_shell_takes_the_terminal_back() {
    let ms = Moonship::new();
    let shell = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&shell, at_prompt);
    // A foreground program with echo off (as TUI agents run) asks for
    // attention via OSC 9, prints nothing more, and exits on a keypress:
    // its inferred Status and Attention strip mark must clear when the
    // shell takes the terminal back.
    ms.ok(&["write", &shell, "sh -c \"stty -echo; printf '\\033]9;Ready\\033\\\\\\\\'; read x; stty echo\"\r"]);
    wait_until_status_is(&ms, &format!("{shell}\tblocked\t-\t-\tReady\tinferred\n"));
    assert!(ms.ok(&["layout"]).contains(&format!("unseen {shell}\n")));
    ms.ok(&["write", &shell, "\r"]);
    wait_until_status_is(&ms, "");
    assert!(!ms.ok(&["layout"]).contains(&format!("unseen {shell}\n")));
    // Same when superseding a gone Agent's finished Status via a bell (both
    // without a Core restart and across a Core crash while it runs).
    let done_claude = format!("{shell}\tdone\t-\tclaude\t\n");
    ms.ok(&["write", &shell, "sh -c \"printf '\\033]7501;state=done:app=claude\\033\\\\\\\\'; echo a-done; read x\"\r"]);
    ms.wait_for_screen(&shell, |rows| rows.contains(&"a-done"));
    ms.ok(&["write", &shell, "\r"]);
    ms.wait_for_screen(&shell, at_prompt);
    assert_eq!(ms.ok(&["status"]), done_claude);
    ms.ok(&["write", &shell, "sh -c \"stty -echo; sleep 2.5; printf '\\a'; read x; stty echo\"\r"]);
    wait_until_status_is(&ms, &format!("{shell}\tblocked\t-\t-\t\tinferred\n"));
    ms.ok(&["write", &shell, "\r"]);
    wait_until_status_is(&ms, "");
    ms.ok(&["write", &shell, "sh -c \"stty -echo; printf '\\033]9;Again\\033\\\\\\\\'; read x; stty echo\"\r"]);
    wait_until_status_is(&ms, &format!("{shell}\tblocked\t-\t-\tAgain\tinferred\n"));
    ms.crash_core();
    assert_eq!(ms.ok(&["status"]), format!("{shell}\tblocked\t-\t-\tAgain\tinferred\n"));
    ms.ok(&["write", &shell, "\r"]);
    wait_until_status_is(&ms, "");
    // A bell from the shell itself (no foreground program) still stands.
    ms.ok(&["write", &shell, "sleep 2.5; printf '\\a'; echo shell-rang\r"]);
    ms.wait_for_screen(&shell, |rows| rows.contains(&"shell-rang"));
    assert_eq!(ms.ok(&["status"]), format!("{shell}\tblocked\t-\t-\t\tinferred\n"));
}

#[test]
fn closing_an_agent_and_opening_another_leaves_no_stale_state_in_the_app() {
    let ms = Moonship::new();
    let shell = ms.open(&["sh", "-c", "exec cat"]);
    let a = ms.open(&["sh", "-c", r"printf '\033]2;Agent A Title\033\\\033]7501;state=blocked:kind=permission:app=claude:msg=QXBwcm92ZQ\033\\ready-a\n'; exec cat"]);
    ms.wait_for_screen(&a, |rows| rows.contains(&"ready-a"));
    ms.ok(&["focus", &shell]);
    let mut app = AppWindow::open_app(&ms);
    let badge = |app: &mut AppWindow| {
        let reply = app.ask("badge");
        reply.strip_prefix("ok").unwrap_or_else(|| panic!("badge: {reply}")).trim().to_owned()
    };
    let badge_until = |app: &mut AppWindow, wanted: &str| {
        let deadline = patience();
        while badge(app) != wanted {
            assert!(Instant::now() < deadline, "the badge never read {wanted:?}: {:?}", badge(app));
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    // Agent A waits unseen, and the Dock counts it.
    app.describe_until(|d| d.find("tab", &a).is_some() && d.find("pane", &shell).is_some());
    badge_until(&mut app, "1");
    assert_eq!(ms.ok(&["status"]), format!("{a}\tblocked\tpermission\tclaude\tApprove\n"));
    // Closing Agent A while unseen and opening Agent B leaves no stale entry,
    // badge count, focus, pane, or Sidebar facts from A.
    ms.ok(&["close", &a]);
    let b = ms.open(&["sh", "-c", r"printf '\033]2;Agent B Title\033\\\033]7501;state=working:app=codex:msg=QnVpbGRpbmc\033\\ready-b\n'; exec cat"]);
    ms.wait_for_screen(&b, |rows| rows.contains(&"ready-b"));
    ms.ok(&["focus", &b]);
    let shown = app.describe_until(|d| d.find("pane", &b).is_some() && d.find("tab", &a).is_none());
    assert!(shown.find("pane", &a).is_none(), "stale Pane for A: {:?}", shown.0);
    assert_eq!(tabs(&shown), [shell.clone(), b.clone()]);
    badge_until(&mut app, "");
    assert_eq!(ms.ok(&["status"]), format!("{b}\tworking\t-\tcodex\tBuilding\n"));
    let sidebar = ms.follow();
    let _layout = sidebar.next();
    let facts = format!("{}{}", sidebar.next(), sidebar.next());
    assert!(!facts.contains(&format!("terminal {a}\t")) && !facts.contains("claude") && !facts.contains("Approve") && !facts.contains("Agent A Title"), "stale facts: {facts}");
    assert!(facts.contains(&format!("terminal {b}\tAgent B Title\tsh\t-\tworking\t-\tcodex\tBuilding\t")), "missing B facts: {facts}");
}

/// The last row with anything on it ends with a shell's prompt.
fn at_prompt(rows: &[&str]) -> bool {
    rows.iter().rev().find(|row| !row.is_empty()).is_some_and(|row| row.ends_with('$'))
}

#[test]
fn after_a_reboot_the_terminals_come_back_where_they_sat_each_in_its_folder_once_asked() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let ms = Moonship::new();
    let home = ms.dir.join("home");
    for folder in ["one", "two", "elsewhere"] {
        std::fs::create_dir_all(home.join(folder)).unwrap();
    }
    let [a, b, c]: [String; 3] = std::array::from_fn(|_| ms.open(&["sh", "-i"]));
    // A program that is no shell keeps the folder it opened in, wherever it
    // goes.
    let d = ms.open(&["perl", "-e", "chdir \"$ENV{HOME}/elsewhere\"; while (<STDIN>) { print \"read\\n\" }"]);
    // The Core after a crash keeps what it finds is its own to keep.
    ms.crash_core();
    ms.ok(&["join", &b, &a, "right"]);
    ms.ok(&["pin", &c]);
    ms.ok(&["focus", &b]);
    ms.ok(&["write", &d, "line\r"]);
    ms.wait_for_screen(&d, |rows| rows.contains(&"read"));
    // Folders change last, with nothing asked after.
    for (id, folder) in [(&a, "one"), (&b, "two")] {
        ms.wait_for_screen(id, at_prompt);
        ms.ok(&["write", id, &format!("cd ~/{folder}; echo moved\r")]);
        ms.wait_for_screen(id, |rows| rows.contains(&"moved"));
    }
    let arranged = |[a, b, c, d]: [&String; 4]| format!("tab {c}\nsplit row({a}:1,{b}:1)\ntab {d}\npinned {c}\nfocus {b}\n");
    assert_eq!(ms.ok(&["layout"]), arranged([&a, &b, &c, &d]));
    // For the user's eyes alone.
    let file = ms.dir.join("state/restore");
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    ms.reboot();
    std::fs::remove_dir(home.join("two")).unwrap();
    // Nothing comes back by itself, whatever starts Moonship.
    assert_eq!(ms.ok(&["status"]), "");
    assert_eq!(ms.ok(&["layout"]), "");
    let ids: Vec<String> = ms.ok(&["restore"]).lines().map(str::to_owned).collect();
    let [c, a, b, d] = <[String; 4]>::try_from(ids).unwrap();
    assert_eq!(ms.ok(&["layout"]), arranged([&a, &b, &c, &d]));
    // Each a shell in its folder: where it moved, or where it opened; one
    // whose folder is gone, at home.
    let opened_in = format!("'{}'", ms.dir.join("folder").display());
    for (id, folder) in [(&a, "~/one"), (&b, "~"), (&c, opened_in.as_str()), (&d, opened_in.as_str())] {
        ms.wait_for_screen(id, at_prompt);
        ms.ok(&["write", id, &format!("test . -ef {folder} && echo in-place\r")]);
        ms.wait_for_screen(id, |rows| rows.contains(&"in-place"));
    }
    // Once: asked again, also after a crash, nothing more comes back.
    assert_eq!(ms.ok(&["restore"]), "");
    // What was kept of before goes once the disk has the rest for good. The next
    // Core says nothing of it any more, and writes that right after it answered.
    assert!(comes(|| !ms.dir.join("state/restore.waits").exists()));
    ms.crash_core();
    assert_eq!(ms.ok(&["restore"]), "");
    ms.ok(&["layout"]);
    let written = std::fs::metadata(&file).unwrap().ino();
    ms.crash_core();
    assert_eq!(ms.ok(&["restore"]), "");
    ms.ok(&["layout"]);
    // Written only when what it tells changes.
    assert_eq!(std::fs::metadata(&file).unwrap().ino(), written);
}

#[test]
fn a_shell_that_changes_folder_after_large_output_is_still_followed() {
    let ms = Moonship::new();
    let home = ms.dir.join("home");
    let after = home.join("after");
    std::fs::create_dir_all(&after).unwrap();
    let burst = ms.dir.join("burst");
    std::fs::write(&burst, "x".repeat(32 << 10) + "\n").unwrap();
    let id = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&id, at_prompt);
    // More than QUIET (4 KiB) of output on the same line before `cd`: the
    // Core skips per-chunk `proc_pidinfo` during the burst, then catches
    // the new folder once the Terminal settles.
    ms.ok(&["write", &id, &format!("cat '{}' && cd ~/after && echo moved\r", burst.display())]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"moved"));
    // Wait past the 1s settle timer so the restore file records the new folder.
    let file = ms.dir.join("state/restore");
    let started = Instant::now();
    loop {
        if std::fs::read(&file).is_ok_and(|bytes| bytes.windows(6).any(|w| w == b"/after")) {
            break;
        }
        assert!(started.elapsed() < PATIENCE, "restore file never recorded /after");
        std::thread::sleep(Duration::from_millis(100));
    }
    ms.reboot();
    let restored = ms.ok(&["restore"]);
    let restored = restored.trim();
    ms.wait_for_screen(restored, at_prompt);
    ms.ok(&["write", restored, "test . -ef ~/after && echo in-place\r"]);
    ms.wait_for_screen(restored, |rows| rows.contains(&"in-place"));
}

#[test]
fn what_waits_to_be_restored_outlasts_whatever_runs_before_it_is() {
    let ms = Moonship::new();
    let a = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&a, at_prompt);
    ms.reboot();
    // A Terminal opened first, a crash and a Handoff keep nothing over it.
    let first = ms.open(&["sleep", "600"]);
    ms.crash_core();
    ms.install_update();
    ms.ok(&["handoff"]);
    let restored = ms.ok(&["restore"]);
    let restored = restored.trim();
    assert_eq!(ms.ok(&["layout"]), format!("tab {first}\ntab {restored}\n"));
    // From then on, what there is is kept: both come back after the next
    // reboot.
    ms.reboot();
    assert_eq!(ms.ok(&["restore"]).lines().count(), 2);
}

/// When the Keeper of `ms` started, as its record for after a reboot has it
/// and as a computer that connects now is told.
#[cfg(target_os = "linux")]
fn keepers_start(ms: &Moonship) -> [u64; 2] {
    let record = std::fs::read(ms.dir.join("state/restore")).unwrap();
    let hello = ms.command(&["bridge", "serve"]).stdin(Stdio::null()).stderr(Stdio::null()).output().unwrap().stdout;
    [&record[9..17], &hello[28..36]].map(|bytes| u64::from_le_bytes(bytes.try_into().unwrap()))
}

/// Has the file that says when this boot began say `boot` from before the
/// Keeper of `ms` starts.
#[cfg(target_os = "linux")]
fn boot_says(ms: &Moonship, boot: &str) -> PathBuf {
    std::fs::create_dir_all(ms.dir.join("run")).unwrap();
    std::fs::set_permissions(ms.dir.join("run"), std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    std::fs::write(ms.dir.join("run/boot"), boot).unwrap();
    ms.dir.join("run/boot")
}

#[cfg(target_os = "linux")]
#[test]
fn what_another_boot_left_does_not_say_when_this_one_began() {
    let ms = Moonship::new();
    boot_says(&ms, "another-boot 5\n");
    ms.open(&["sleep", "600"]);
    ms.ok(&["layout"]);
    let [recorded, welcomed] = keepers_start(&ms);
    assert_eq!(welcomed, recorded);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
    assert!(now.abs_diff(Duration::from_micros(recorded)) < Duration::from_secs(60), "{recorded}");
}

/// Linux reckons the boot time back from the clock, so setting the clock
/// moves it, and with it when every process seems to have started.
#[cfg(target_os = "linux")]
#[test]
fn a_clock_set_while_programs_run_neither_opens_them_again_nor_changes_who_they_are() {
    let ms = Moonship::with_agents();
    // An earlier version kept no boot time. The clock was set seven seconds
    // ahead after it began, then it was updated: only its record says by which
    // clock it went.
    let id = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
    let now = std::fs::read_to_string("/proc/stat").unwrap().lines().find_map(|line| line.strip_prefix("btime ")?.parse::<u64>().ok()).unwrap();
    let boot = boot_says(&ms, &format!("{} {}\n", id.trim(), now - 7));
    let [a, b]: [String; 2] = std::array::from_fn(|_| ms.open(&["sh", "-i"]));
    for id in [&a, &b] {
        ms.wait_for_screen(id, at_prompt);
    }
    ms.ok(&["layout"]);
    let started = keepers_start(&ms);
    assert_eq!(started[0], started[1]);
    std::fs::remove_file(&boot).unwrap();
    ms.install_update();
    ms.ok(&["handoff"]);
    assert_eq!(ms.ok(&["restore"]), "");
    assert_eq!(ms.ok(&["layout"]), format!("tab {a}\ntab {b}\n"));
    assert_eq!(keepers_start(&ms), started);

    // From then on every version goes by what was kept, also for an agent
    // started after the clock was set.
    ms.ok(&["write", &b, "cd ~ && claude\r"]);
    ms.wait_for_screen(&b, |rows| rows.iter().any(|row| row.starts_with("reported")));
    ms.install_update();
    ms.ok(&["handoff"]);
    assert_eq!(ms.ok(&["restore"]), "");
    assert_eq!(keepers_start(&ms), started);
    let home = std::fs::canonicalize(ms.dir.join("home")).unwrap();
    assert_eq!(after_reboot(&ms), ["shell".to_owned(), format!("claude {CONVERSATION} in {}", home.display())]);
}

#[test]
fn a_restore_file_that_is_not_one_brings_nothing_back_and_is_kept_and_where_none_can_be_written_the_tabs_come_back_once() {
    let ms = Moonship::new();
    let file = ms.dir.join("state/restore");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"not what Moonship writes").unwrap();
    assert_eq!(ms.ok(&["restore"]), "");
    // It is kept beside, and told of once.
    assert_eq!(std::fs::read(ms.dir.join("state/restore.aside-1")).unwrap(), b"not what Moonship writes");
    let told = || ms.ok(&["list", "notifications"]);
    let lost = told();
    assert!(lost.contains("Tabs of before are lost") && lost.contains("It is kept at ") && lost.contains("state/restore.aside-1."), "{lost}");
    assert_eq!((ms.ok(&["restore"]), told()), (String::new(), lost));
    // The tabs are kept from then on.
    let a = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&a, at_prompt);
    assert!(comes(|| file.exists()));
    ms.reboot();
    // Where nothing can be written they are there all the same, once: that
    // they are is known to the next Core, and written as soon as it can be.
    let (before, full) = (std::fs::read(&file).unwrap(), ms.dir.join("fall"));
    std::fs::write(&full, "core every refuse").unwrap();
    let back = ms.ok(&["restore"]);
    let layout = ms.ok(&["layout"]);
    assert_eq!((layout.as_str(), std::fs::read(&file).unwrap() == before), (format!("tab {}\n", back.trim()).as_str(), true));
    ms.crash_core();
    assert_eq!((ms.ok(&["restore"]), ms.ok(&["layout"])), (String::new(), layout.clone()));
    std::fs::remove_file(full).unwrap();
    // It is away for a moment, as what was there is put where it waits.
    assert!(comes(|| std::fs::read(&file).is_ok_and(|now| now != before)));
    assert_eq!((ms.ok(&["restore"]), ms.ok(&["layout"])), (String::new(), layout));
    ms.reboot();
    // A shell that cannot run comes back as a Terminal whose program
    // exited, which tells why; it is not tried again.
    let out = ms.command(&["restore"]).env("SHELL", "/nowhere/sh").output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let failed = String::from_utf8(out.stdout).unwrap();
    let failed = failed.trim();
    assert!(!ms.run(&["wait", failed]).status.success());
    assert_eq!(ms.ok(&["restore"]), "");
    assert_eq!(ms.ok(&["layout"]), format!("tab {failed}\n"));
}

/// The stand-ins of `Moonship::with_agents`, by where they go.
const STAND_INS: [(&str, &str); 7] = [
    ("shell/sh", "#!/bin/sh\nBASH_SILENCE_DEPRECATION_WARNING=1 exec /bin/bash --noprofile --norc \"$@\"\n"),
    ("bin/b64", "#!/bin/sh\nprintf %s \"$1\" | base64\n"),
    // Reports for process $1, at time $2, the pairs that follow, signed as
    // the Program Resume Protocol says with the terminal's token, or with
    // $TOKEN when there is one; in capitals, if $UPPER says so.
    (
        "bin/osc7577",
        r#"#!/bin/sh
pid=$1 time=$2
shift 2
body="pid=$pid:time=$time"
for pair in "$@"; do body="$body:$pair"; done
mac=$(printf '%s:%s' "$body" "${TOKEN-$OSC7577_TOKEN}" | (if command -v sha256sum >/dev/null; then sha256sum; else shasum -a 256; fi) | cut -c1-64)
[ -n "$UPPER" ] && mac=$(printf %s "$mac" | tr a-f A-F)
printf '\033]7577;%s:mac=%s\033\\' "$body" "$mac"
"#,
    ),
    ("bin/claude", AGENT),
    ("bin/codex", AGENT),
    ("bin/pi", AGENT),
    ("bin/opencode", AGENT),
];

/// claude, codex, pi or opencode, as far as Moonship can tell: tells how to
/// resume its conversation the way the agent does, then waits for a line.
const AGENT: &str = r#"#!/bin/sh
name=${0##*/}
case $name in claude) how=--resume ;; codex) how=resume ;; *) how=--session ;; esac
[ "$1" = "$how" ] && echo "resumed $name $2 in $(pwd -P)"
id=${2:-0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d}
osc7577 $$ "$(date +%s)" "argv=$(b64 "$name"),$(b64 "$how"),$(b64 "$id")"
echo "reported $id as $$"
read line
"#;

/// Reboots, brings the Terminals back, and tells for each, in the
/// Sidebar's order, what came back: what a resumed stand-in said of itself
/// (its name, its conversation and its folder), or that a shell did, or that it
/// sleeps.
fn after_reboot(ms: &Moonship) -> Vec<String> {
    ms.reboot();
    come_back(ms)
}

/// The same of a computer that went down in another way.
fn come_back(ms: &Moonship) -> Vec<String> {
    let ids: Vec<String> = ms.ok(&["restore"]).lines().map(str::to_owned).collect();
    ids.iter()
        .map(|id| {
            if asleep::state(ms, id)[0] == "asleep" {
                return "asleep".to_owned();
            }
            ms.wait_for_screen(id, |rows| at_prompt(rows) || rows.iter().any(|row| row.starts_with("reported")));
            let screen: String = ms.ok(&["read", id]).lines().collect();
            match screen.split_once("resumed ").and_then(|(_, said)| said.split_once("reported")) {
                Some((said, _)) => said.to_owned(),
                None => "shell".to_owned(),
            }
        })
        .collect()
}

/// The conversation a stand-in tells of when it was given none.
const CONVERSATION: &str = "0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d";

/// A conversation as OpenCode names one.
const SESSION: &str = "ses_0195f3a2c4d6XyZ0aBcDeFgHiJ";

#[test]
fn an_agent_that_tells_how_to_resume_it_comes_back_resumed_after_a_reboot() {
    let ms = Moonship::with_agents();
    // In a folder whose name a shell would run.
    let project = ms.dir.join("home").join("it's $(touch pwned)");
    std::fs::create_dir_all(&project).unwrap();
    let a = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&a, at_prompt);
    ms.ok(&["write", &a, "cd ~/\"it's \\$(touch pwned)\" && claude\r"]);
    ms.wait_for_screen(&a, |rows| rows.iter().any(|row| row.starts_with(&format!("reported {CONVERSATION}"))));
    ms.reboot();
    let resumed = ms.ok(&["restore"]);
    let resumed = resumed.trim();
    let there = std::fs::canonicalize(&project).unwrap();
    let said = format!("resumed claude {CONVERSATION} in {}", there.display());
    // A space exactly at the right margin is trimmed from a screen row.
    // The path in this fixture can cross the edge either there or mid-word.
    ms.wait_for_screen(resumed, |rows| rows.concat().contains(&said) || rows.join(" ").contains(&said));
    assert!(!there.join("pwned").exists() && !ms.dir.join("home/pwned").exists());
    // Once the agent quits, the shell is there.
    ms.ok(&["write", resumed, "\r"]);
    ms.wait_for_screen(resumed, at_prompt);
}

/// It runs in the group of the sh that waits for it, which has the terminal
/// all the while and is no shell at its prompt.
#[test]
fn an_agent_that_came_back_has_its_name_before_it_tells_a_word_and_takes_it_along_as_it_ends() {
    use std::os::unix::net::UnixStream;
    let ms = Moonship::with_agents();
    // Codex and Antigravity tell no Status before their first message.
    let works = r"printf '\033]7501;state=working:app=claude-code\033\\'; read line";
    write_program(&ms.dir.join("bin/claude"), format!("{AGENT}{works}\n").as_bytes());
    let a = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&a, at_prompt);
    ms.ok(&["write", &a, "claude\r"]);
    ms.wait_for_screen(&a, |rows| rows.iter().any(|row| row.starts_with("reported")));
    ms.reboot();
    let id = ms.ok(&["restore"]).trim().to_owned();
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.starts_with("reported")));
    // Its Status, and its name.
    let told = |wanted: [&str; 2]| {
        let deadline = patience();
        loop {
            let line = facts_line(&ms, &id);
            let columns: Vec<&str> = line.split('\t').collect();
            if [columns[4], columns[6]] == wanted {
                return;
            }
            assert!(Instant::now() < deadline, "{wanted:?} is not told: {line}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    // What is asked before a tab closes: the program in front, and whether
    // its work would end.
    let runs = || {
        let mut core = UnixStream::connect(ms.dir.join("run/core.sock")).unwrap();
        core.write_all(&[&5u32.to_le_bytes()[..], &[22], &id.parse::<u32>().unwrap().to_le_bytes()].concat()).unwrap();
        let (tag, told) = read_frame(&mut core);
        assert_eq!(tag, 15);
        let (name, busy) = told[4..].split_at(told.len() - 8);
        (String::from_utf8_lossy(name).into_owned(), busy != [0; 4])
    };
    // The kernel of a Mac calls a script by its interpreter.
    let at_work = || { let (name, busy) = runs(); busy && (name == "claude" || cfg!(target_os = "macos")) };
    told(["-", "claude-code"]);
    assert!(at_work(), "{:?}", runs());
    ms.ok(&["write", &id, "\r"]);
    told(["working", "claude-code"]);
    ms.crash_core();
    told(["working", "claude-code"]);
    assert!(at_work(), "{:?}", runs());
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, at_prompt);
    told(["-", "-"]);
    assert!(!runs().1, "{:?}", runs());
}

/// The sh that waits for an agent which came back collects it a moment after
/// it ended: looked at in between, it is gone all the same.
#[test]
fn an_agent_that_came_back_is_gone_before_the_sh_that_waits_has_collected_it() {
    let ms = Moonship::with_agents();
    let works = r"printf '\033]7501;state=working:app=claude-code\033\\'; echo pid $$ of $PPID; read line";
    write_program(&ms.dir.join("bin/claude"), format!("{AGENT}{works}\n").as_bytes());
    let a = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&a, at_prompt);
    ms.ok(&["write", &a, "claude\r"]);
    ms.wait_for_screen(&a, |rows| rows.iter().any(|row| row.starts_with("reported")));
    ms.reboot();
    let id = ms.ok(&["restore"]).trim().to_owned();
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.starts_with("reported")));
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.starts_with("pid ")));
    let status = || facts_line(&ms, &id).split('\t').nth(4).unwrap().to_owned();
    let until = |wanted: &str| {
        let deadline = patience();
        while status() != wanted {
            assert!(Instant::now() < deadline, "{wanted:?} is not told: {}", status());
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    until("working");
    std::thread::sleep(Duration::from_millis(1500));
    let line = ms.ok(&["read", &id]);
    let line = line.lines().rev().find(|line| line.starts_with("pid ")).unwrap().to_owned();
    let pids: Vec<&str> = line.split(' ').collect();
    let (agent, sh) = (pids[1].trim(), pids[3].trim());
    let signal = |how: &str, pid: &str| assert!(Command::new("kill").args([how, pid]).status().unwrap().success());
    signal("-STOP", sh);
    signal("-KILL", agent);
    // Something is told in the Terminal, and the Core looks who is there.
    std::thread::sleep(Duration::from_millis(200));
    ms.ok(&["write", &id, "\r"]);
    std::thread::sleep(Duration::from_millis(1500));
    signal("-CONT", sh);
    ms.wait_for_screen(&id, at_prompt);
    until("-");
}

/// Claude Code as far as a profile goes: notes in `$HOME/ran` the program
/// it was run as, each word it was given and what it finds of a profile in
/// its environment, then tells how to resume it as the stand-ins do.
const PROFILED: &str = r#"#!/bin/sh
# In one write: several may start at once.
ran="ran $0"
for word in "$@"; do ran="$ran <$word>"; done
printf '%s home=%s note=%s proxy=%s profile=%s told=%s\n' "$ran" "${CLAUDE_CONFIG_DIR-none}" "${NOTE-none}" "${HTTPS_PROXY-none}" "${MOONSHIP_PROFILE-none}" "${MOONSHIP_PROFILE_PROGRAM-none}${MOONSHIP_PROFILE_ARGUMENTS-none}" >> "$HOME/ran"
id=0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d
while [ $# -gt 0 ]; do [ "$1" = --resume ] && id=$2; shift; done
osc7577 $$ "$(date +%s)" "argv=$(b64 claude),$(b64 --resume),$(b64 "$id")"
echo "reported $id as $$"
read line
"#;

#[test]
fn an_agent_starts_as_its_profile_says_wherever_it_is_started_and_goes_on_so_after_a_reboot() {
    use std::os::unix::fs::PermissionsExt;
    let ms = Moonship::with_agents();
    let dir = ms.dir.display().to_string();
    // A login shell that would have Claude Code elsewhere: what a profile
    // says is the last word, what it does not say is the shell's.
    write_program(&ms.dir.join("shell/sh"), b"#!/bin/sh\nexport CLAUDE_CONFIG_DIR=/from/the/shell NOTE=shell\nBASH_SILENCE_DEPRECATION_WARNING=1 exec /bin/bash --noprofile --norc \"$@\"\n");
    write_program(&ms.dir.join("bin/claude"), PROFILED.as_bytes());
    std::fs::create_dir_all(ms.dir.join("other")).unwrap();
    write_program(&ms.dir.join("other/claude-next"), PROFILED.as_bytes());
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    std::fs::write(
        ms.dir.join("config/profiles"),
        format!("[claude]\narguments = --chrome\n\n[claude@work]\nname = Work\nprogram = {dir}/other/claude-next\nhome = {dir}/homes/work\narguments = --add-dir \"/a b\"\nenvironment = NOTE=\"from the profile\" HTTPS_PROXY=http://proxy\n"),
    )
    .unwrap();
    let ran = || std::fs::read_to_string(ms.dir.join("home/ran")).unwrap_or_default().lines().map(str::to_owned).collect::<Vec<_>>();
    let reported = |id: &str| ms.wait_for_screen(id, |rows| rows.iter().any(|row| row.starts_with("reported")));
    let work = format!("ran {dir}/other/claude-next <--add-dir> </a b>");
    let there = format!("home={dir}/homes/work note=from the profile proxy=http://proxy profile=claude@work told=nonenone");
    let own = format!("ran {dir}/bin/claude <--chrome>");
    let shells = "home=/from/the/shell note=shell proxy=none profile=claude told=nonenone";

    // Another account: its own program, its words, its home, its variables.
    let a = ms.open(&["claude@work"]);
    reported(&a);
    assert_eq!(ran(), [format!("{work} {there}")]);
    // A home that was not there is made, for its owner alone.
    assert_eq!(std::fs::metadata(ms.dir.join("homes/work")).unwrap().permissions().mode() & 0o777, 0o700);

    // The agent as it is installed, with what its own profile adds: by its
    // word, and by the path a window or a Bridge found it at.
    let b = ms.open(&["claude"]);
    reported(&b);
    let c = ms.open(&[&format!("{dir}/bin/claude"), "--verbose"]);
    reported(&c);
    assert_eq!(ran()[1..], [format!("{own} {shells}"), format!("{own} <--verbose> {shells}")]);

    // A profile that is not there starts nothing, and says so.
    let gone = ms.run(&["open", "--", "claude@gone"]);
    assert!(!gone.status.success());
    assert!(String::from_utf8_lossy(&gone.stderr).contains("There is no profile called claude@gone on this computer."), "{gone:?}");

    // What the agent in the profile opens: the same agent works in the
    // same home, anything else has nothing of the profile.
    let helper = |command: &[&str]| {
        let args: Vec<&str> = ["open", "--"].iter().chain(command).copied().collect();
        let out = ms
            .command(&args)
            .env("MOONSHIP_TERMINAL", &a)
            .env("CLAUDE_CONFIG_DIR", format!("{dir}/homes/work"))
            .env("NOTE", "from the profile")
            .env("HTTPS_PROXY", "http://proxy")
            .env("MOONSHIP_PROFILE", "claude@work")
            .env("MOONSHIP_PROFILE_KEEP", "CLAUDE_CONFIG_DIR,NOTE,HTTPS_PROXY")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    let d = helper(&["claude", "--print"]);
    reported(&d);
    assert_eq!(ran()[3], format!("{work} <--print> {there}"));
    let e = helper(&["/bin/sh", "-c", "echo helper ${CLAUDE_CONFIG_DIR-none} ${NOTE-none} ${HTTPS_PROXY-none} ${MOONSHIP_PROFILE-none}${MOONSHIP_PROFILE_KEEP-none}; read line"]);
    ms.wait_for_screen(&e, |rows| rows.contains(&"helper none none none nonenone"));

    // After a reboot each conversation goes on as it was set up.
    ms.reboot();
    let ids: Vec<String> = ms.ok(&["restore"]).lines().map(str::to_owned).collect();
    assert_eq!(ids.len(), 5);
    let deadline = patience();
    while ran().len() < 8 {
        assert!(Instant::now() < deadline, "not all came back resumed: {:#?}", ran());
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut again = ran()[4..].to_vec();
    again.sort();
    let resumed = format!("<--resume> <{CONVERSATION}>");
    assert_eq!(again, [format!("{own} {resumed} {shells}"), format!("{own} {resumed} {shells}"), format!("{work} {resumed} {there}"), format!("{work} {resumed} {there}")]);

    // The shell that follows the agent is none of the profile's.
    reported(&ids[0]);
    ms.ok(&["write", &ids[0], "\r"]);
    ms.wait_for_screen(&ids[0], at_prompt);
    ms.ok(&["write", &ids[0], "echo after ${HTTPS_PROXY-none} ${MOONSHIP_PROFILE-none}${MOONSHIP_PROFILE_KEEP-none}\r"]);
    ms.wait_for_screen(&ids[0], |rows| rows.contains(&"after none nonenone"));
}

/// An agent whose profile was removed lies there after a restart and says so:
/// it goes on in no other account.
#[test]
fn an_agent_whose_profile_was_removed_starts_in_no_other_account_after_a_reboot() {
    let ms = Moonship::with_agents();
    write_program(&ms.dir.join("bin/claude"), PROFILED.as_bytes());
    assert_eq!(ms.ok(&["profiles", "add", "claude", "Work"]), "claude@work\n");
    let id = ms.open(&["claude@work"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.starts_with("reported")));
    let ran = || std::fs::read_to_string(ms.dir.join("home/ran")).unwrap_or_default();
    let before = ran();
    assert!(before.contains("profile=claude@work"), "{before}");
    ms.ok(&["profiles", "remove", "claude@work"]);
    ms.reboot();
    let back = ms.ok(&["restore"]);
    let back = back.trim();
    let status = ms.ok(&["status"]);
    assert!(status.lines().any(|line| line.starts_with(&format!("{back}\tasleep\t")) && line.ends_with("\tIt did not wake: Its profile claude@work was removed.")), "{status}");
    assert_eq!(ran(), before);
}

#[test]
fn a_start_takes_a_model_an_effort_and_arguments_of_its_own_which_are_that_starts_alone_and_never_the_profiles() {
    let ms = Moonship::with_agents();
    let dir = ms.dir.display().to_string();
    write_program(&ms.dir.join("bin/claude"), PROFILED.as_bytes());
    // Codex tells how to resume it in its own words.
    let codex = PROFILED.replace("$(b64 claude),$(b64 --resume)", "$(b64 codex),$(b64 resume)");
    assert_ne!(codex, PROFILED);
    write_program(&ms.dir.join("bin/codex"), codex.as_bytes());
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    let file = ms.dir.join("config/profiles");
    std::fs::write(&file, format!("# Mine.\n[claude@work]\nhome = {dir}/homes/work\narguments = --chrome\nmodel = opus\neffort = low\n")).unwrap();
    let ran = || std::fs::read_to_string(ms.dir.join("home/ran")).unwrap_or_default().lines().map(str::to_owned).collect::<Vec<_>>();
    let reported = |id: &str| ms.wait_for_screen(id, |rows| rows.iter().any(|row| row.starts_with("reported")));
    let work = |words: &str| format!("ran {dir}/bin/claude {words} home={dir}/homes/work note=none proxy=none profile=claude@work told=nonenone");

    // With nothing said it starts as its profile says.
    let a = ms.open(&["agent:claude@work"]);
    reported(&a);
    assert_eq!(ran(), [work("<--chrome> <--model> <opus> <--effort> <low>")]);

    // What this start says: the model and effort in the agent's own words,
    // its arguments after the profile's.
    let b = ms.open(&["agent:claude@work", "--model", "fable", "--effort", "high", "--", "--add-dir", "/a b"]);
    reported(&b);
    assert_eq!(ran()[1], work("<--chrome> <--add-dir> </a b> <--model> <fable> <--effort> <high>"));
    // All of it is that start's alone: the profile is as the person set it
    // up, for whoever starts it next and however.
    let text = std::fs::read_to_string(&file).unwrap();
    assert_eq!(text, format!("# Mine.\n[claude@work]\nhome = {dir}/homes/work\narguments = --chrome\nmodel = opus\neffort = low\n"));
    let c = ms.open(&["claude@work"]);
    reported(&c);
    assert_eq!(ran()[2], work("<--chrome> <--model> <opus> <--effort> <low>"));
    let told = ms.ok(&["profiles", "--json"]);
    assert!(told.contains(r#""model":"opus","effort":"low""#), "{told}");

    // An agent the file says nothing of is its own profile, and gets no
    // line there by a start.
    let d = ms.open(&["agent:codex", "--model", "gpt-6", "--effort", "xhigh", "--", "--search"]);
    reported(&d);
    assert!(ran()[3].starts_with(&format!("ran {dir}/bin/codex <--search> <--model> <gpt-6> <-c> <model_reasoning_effort=\"xhigh\"> ")), "{:#?}", ran());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);

    // An agent's own profile, of which the file says nothing, takes the
    // arguments of a start as any other does.
    let e = ms.open(&["agent:claude", "--", "--add-dir", "/x y"]);
    reported(&e);
    let own = |words: &str| format!("ran {dir}/bin/claude {words} home=none note=none proxy=none profile=claude told=nonenone");
    assert_eq!(ran()[4], own("<--add-dir> </x y>"));
    assert!(!std::fs::read_to_string(&file).unwrap().contains("[claude]"));

    // Or as one line, as it was typed: the computer that starts the agent
    // splits it as a shell does, and ~ is that computer's home; a quoted
    // one stays as it is.
    let f = ms.open(&["agent:claude", "--arguments", "--add-dir ~/x '~/y z'"]);
    reported(&f);
    let tilde = format!("<--add-dir> <{dir}/home/x> <~/y z>");
    assert_eq!(ran()[5], own(&tilde));

    // Which profile each runs in is told to who lists them: the agent's
    // own is no news.
    let layout = ms.ok(&["layout"]);
    let profiles: Vec<&str> = layout.lines().filter(|line| line.starts_with("profile ")).collect();
    assert_eq!(profiles, [format!("profile {a} claude@work"), format!("profile {b} claude@work"), format!("profile {c} claude@work")]);

    // What cannot be started says why, and starts nothing.
    for (words, why) in [
        (&["agent:claude@work", "--", "--resume", "abc"][..], "--resume"),
        (&["agent:claude@work", "--chrome"][..], "takes --model, --effort"),
        (&["agent:claude@gone"][..], "There is no profile called claude@gone on this computer."),
        (&["agent:nobody"][..], "is no agent"),
    ] {
        let args: Vec<&str> = ["open", "--"].iter().chain(words).copied().collect();
        let refused = ms.run(&args);
        assert!(!refused.status.success() && String::from_utf8_lossy(&refused.stderr).contains(why), "{words:?}: {refused:?}");
    }
    assert_eq!(ran().len(), 6);

    // After a reboot each conversation goes on with the arguments its own
    // start was given, with the model it has, and as hard as its profile says.
    ms.reboot();
    assert_eq!(ms.ok(&["restore"]).lines().count(), 6);
    let deadline = patience();
    while ran().len() < 12 {
        assert!(Instant::now() < deadline, "not all came back resumed: {:#?}", ran());
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut again: Vec<String> = ran()[6..].iter().filter(|line| line.contains("/bin/claude ")).cloned().collect();
    again.sort();
    let resumed = format!("<--resume> <{CONVERSATION}>");
    let mut expected = [own(&format!("<--add-dir> </x y> {resumed}")), own(&format!("{tilde} {resumed}")), work(&format!("<--chrome> <--add-dir> </a b> {resumed} <--effort> <low>")), work(&format!("<--chrome> {resumed} <--effort> <low>")), work(&format!("<--chrome> {resumed} <--effort> <low>"))];
    expected.sort();
    assert_eq!(again, expected);
    assert!(ran()[6..].iter().any(|line| line.starts_with(&format!("ran {dir}/bin/codex <--search> <resume> <{CONVERSATION}> "))), "{:#?}", ran());
}

#[test]
fn the_profiles_of_a_computer_are_told_and_changed_by_a_command_and_what_is_wrong_is_told_by_its_line() {
    let ms = Moonship::with_agents();
    let file = ms.dir.join("config/profiles");
    // None yet: every agent as it is installed.
    let none = ms.ok(&["profiles"]);
    assert!(none.contains("there is none") && none.contains("\n[claude]\n") && none.contains("\n[codex]\n"), "{none}");
    assert!(!file.exists());
    // Another one, called as a person calls it: its id is told.
    assert_eq!(ms.ok(&["profiles", "add", "claude", "İş hesabı"]), "claude@is-hesabi\n");
    assert_eq!(ms.ok(&["profiles", "add", "claude", "İş hesabı"]), "claude@is-hesabi-2\n");
    ms.ok(&["profiles", "set", "claude@is-hesabi", "home", "~/.claude-work"]);
    ms.ok(&["profiles", "set", "claude", "arguments", "--chrome"]);
    ms.ok(&["profiles", "remove", "claude@is-hesabi-2"]);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.starts_with("# The agents as you set them up"), "{text}");
    assert!(text.ends_with("\n[claude@is-hesabi]\nname = İş hesabı\nhome = ~/.claude-work\n\n[claude]\narguments = --chrome\n"), "{text}");
    // For its owner alone: a variable may be a key.
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    let json = ms.ok(&["profiles", "--json"]);
    assert!(json.contains(r#""id":"claude@is-hesabi","agent":"claude","title":"Claude Code · İş hesabı""#) && json.contains(r#""profileProblems":[]"#), "{json}");
    // What cannot be said is not written, and why is told.
    let refused = ms.run(&["profiles", "set", "pi", "home", "/x"]);
    assert!(!refused.status.success() && String::from_utf8_lossy(&refused.stderr).contains("Claude Code and Codex"), "{refused:?}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    // What a person wrote wrong is told by its line, and the rest counts.
    std::fs::write(&file, format!("{text}speed = fast\n")).unwrap();
    let wrong = ms.run(&["profiles"]);
    let said = String::from_utf8_lossy(&wrong.stderr).into_owned();
    let line = format!("profiles:{}:", text.lines().count() + 1);
    assert!(!wrong.status.success() && said.contains(&line) && said.contains("speed"), "{wrong:?}");
    assert!(String::from_utf8_lossy(&wrong.stdout).contains("[claude]\narguments = --chrome"), "{wrong:?}");
    // Taking the last one away leaves no file.
    std::fs::write(&file, "[codex@a]\nmodel = x\n").unwrap();
    ms.ok(&["profiles", "remove", "codex@a"]);
    assert!(!file.exists());
}

#[test]
fn only_a_report_signed_now_by_the_terminals_programs_and_naming_a_trusted_command_resumes_one() {
    let ms = Moonship::with_agents();
    let planted = ms.dir.join("planted/claude");
    std::fs::create_dir_all(planted.parent().unwrap()).unwrap();
    std::fs::write(&planted, format!("#!/bin/sh\ntouch {}\n", ms.dir.join("planted-ran").display())).unwrap();
    std::fs::create_dir_all(ms.dir.join("home/elsewhere")).unwrap();
    let (u1, u2) = (CONVERSATION, "1d2c3b4a-5f6e-4d7c-8b9a-0f1e2d3c4b5a");
    let (u3, u4) = ("2e3d4c5b-6a7f-4e8d-9cab-1f2e3d4c5b6a", "3f4e5d6c-7b8a-4f9e-adbc-2a3b4c5d6e7f");
    let claude = |id: &str| format!("\"argv=$(b64 claude),$(b64 --resume),$(b64 {id})\"");
    // Each Terminal's shell reports for itself, as a hook would for the
    // program it serves: what it sends, and what comes back for it.
    let home = std::fs::canonicalize(ms.dir.join("home")).unwrap();
    let resumed = |what: &str| format!("{what} in {}", home.display());
    // Rejected, rather than taken as a command Moonship does not trust:
    // what the program told before is taken back, and a report sent after
    // the rejected one but timed before it is heard.
    let rejected = |bad: &str| format!("t=$(date +%s); osc7577 $$ $t {}; osc7577 $$ $((t + 2)) {bad}; osc7577 $$ $((t + 1)) {}", claude(u1), claude(u2));
    let cases: Vec<(String, String)> = vec![
        (format!("osc7577 $$ $(date +%s) {}", claude(u1)), resumed(&format!("claude {u1}"))),
        // Not signed with the Terminal's secret, signed in capitals, or not
        // sent now.
        (format!("TOKEN=not-this-terminals-secret osc7577 $$ $(date +%s) {}", claude(u1)), "shell".into()),
        (format!("UPPER=1 osc7577 $$ $(date +%s) {}", claude(u1)), "shell".into()),
        (format!("osc7577 $$ $(($(date +%s) - 120)) {}", claude(u1)), "shell".into()),
        (format!("osc7577 $$ $(($(date +%s) + 120)) {}", claude(u1)), "shell".into()),
        (format!("osc7577 $$ 0$(date +%s) {}", claude(u1)), "shell".into()),
        // Older than what the program told last; as old is not older.
        (format!("t=$(date +%s); osc7577 $$ $t {}; osc7577 $$ $((t - 30)) {}", claude(u1), claude(u2)), resumed(&format!("claude {u1}"))),
        // Taken back, also by a report that is no good; and what was
        // taken back is not told again by an older report.
        (format!("t=$(date +%s); osc7577 $$ $t {}; osc7577 $$ $t clear=1", claude(u1)), "shell".into()),
        (format!("t=$(date +%s); osc7577 $$ $t {}; osc7577 $$ $((t + 1)) clear=1; osc7577 $$ $t {}", claude(u1), claude(u1)), "shell".into()),
        (format!("osc7577 $$ $(date +%s) {}; osc7577 $$ $(date +%s) argv=a", claude(u1)), "shell".into()),
        (format!("osc7577 $$ $(date +%s) {} need=future", claude(u1)), "shell".into()),
        (format!("osc7577 $$ $(date +%s) {} {}", claude(u1), claude(u1)), "shell".into()),
        (format!("osc7577 $$ $(date +%s) {} Later=1", claude(u1)), "shell".into()),
        (format!("osc7577 $$ $(date +%s) {} =1", claude(u1)), "shell".into()),
        (format!("osc7577 $$ $(date +%s) {} later=a@b", claude(u1)), "shell".into()),
        (format!("osc7577 $$ $(date +%s) {} junk", claude(u1)), "shell".into()),
        (format!("osc7577 $$ $(date +%s) {} mac=00", claude(u1)), "shell".into()),
        (rejected(&format!("\"argv=$(b64 bin/claude),$(b64 --resume),$(b64 {u1})\"")), resumed(&format!("claude {u2}"))),
        (rejected(&format!("\"argv=$(b64 -claude),$(b64 --resume),$(b64 {u1})\"")), resumed(&format!("claude {u2}"))),
        (rejected("argv="), resumed(&format!("claude {u2}"))),
        (rejected("\"argv=$(b64 claude),$(b64 --resume),$(printf 'a\\033b' | base64)\""), resumed(&format!("claude {u2}"))),
        (rejected(&format!("{} \"cwd=$(b64 elsewhere)\"", claude(u1))), resumed(&format!("claude {u2}"))),
        (rejected("clear=2"), resumed(&format!("claude {u2}"))),
        (rejected(&format!("{} clear=1", claude(u1))), resumed(&format!("claude {u2}"))),
        // What a later version adds is left unread, unless needed.
        (format!("osc7577 $$ $(date +%s) {} later=1", claude(u1)), resumed(&format!("claude {u1}"))),
        (format!("osc7577 $$ $(date +%s) {} need=argv,cwd", claude(u1)), resumed(&format!("claude {u1}"))),
        // A conversation named by anything but a UUID, which claude would
        // read as a flag.
        (format!("osc7577 $$ $(date +%s) {}", claude("--dangerously-skip-permissions")), "shell".into()),
        (format!("osc7577 $$ $(date +%s) {}", claude("0b9a6c1e3f4d4a5b8c7d9e0f1a2b3c4d")), "shell".into()),
        (format!("osc7577 $$ $(date +%s) {}", claude("zzzzzzzz-zzzz-zzzz-zzzz-zzzzzzzzzzzz")), "shell".into()),
        // --resume, its padding bits not zero, or unpadded; claude, padded
        // midway.
        (format!("osc7577 $$ $(date +%s) \"argv=$(b64 claude),LS1yZXN1bWV=,$(b64 {u1})\""), "shell".into()),
        (format!("osc7577 $$ $(date +%s) \"argv=$(b64 claude),LS1yZXN1bWU,$(b64 {u1})\""), "shell".into()),
        (format!("osc7577 $$ $(date +%s) \"argv=Y2w=YXVkZQ==,$(b64 --resume),$(b64 {u1})\""), "shell".into()),
        // Only the commands Moonship trusts, and only by their bare name.
        (format!("osc7577 $$ $(date +%s) \"argv=$(b64 claude),$(b64 --resume),$(b64 {u1}),$(b64 --dangerously-skip-permissions)\""), "shell".into()),
        (format!("osc7577 $$ $(date +%s) \"argv=$(b64 {}),$(b64 --resume),$(b64 {u1})\"", planted.display()), resumed(&format!("claude {u1}"))),
        (format!("osc7577 $$ $(date +%s) \"argv=$(b64 eval),$(b64 'touch {}/pwned')\"", home.display()), "shell".into()),
        (format!("osc7577 $$ $(date +%s) \"argv=$(b64 vim),$(b64 --resume),$(b64 {u1})\""), "shell".into()),
        (format!("osc7577 $$ $(date +%s) \"argv=$(b64 /x/notclaude),$(b64 --resume),$(b64 {u1})\""), "shell".into()),
        (
            format!("osc7577 $$ $(date +%s) \"argv=$(b64 /Applications/Codex.app/Contents/MacOS/codex),$(b64 resume),$(b64 {u3}),$(b64 --no-daemon)\""),
            resumed(&format!("codex {u3}")),
        ),
        (format!("osc7577 $$ $(date +%s) \"argv=$(b64 pi),$(b64 --session),$(b64 {u4})\""), resumed(&format!("pi {u4}"))),
        // OpenCode names a conversation its own way, and no other agent's.
        (format!("osc7577 $$ $(date +%s) \"argv=$(b64 opencode),$(b64 --session),$(b64 {SESSION})\""), resumed(&format!("opencode {SESSION}"))),
        (format!("osc7577 $$ $(date +%s) \"argv=$(b64 opencode),$(b64 --session),$(b64 {u4})\""), "shell".into()),
        (format!("osc7577 $$ $(date +%s) \"argv=$(b64 pi),$(b64 --session),$(b64 {SESSION})\""), "shell".into()),
        // Where it says, if that folder is there. In no other: it sleeps until
        // it is.
        (format!("osc7577 $$ $(date +%s) {} \"cwd=$(b64 ~/elsewhere)\"", claude(u1)), format!("claude {u1} in {}/elsewhere", home.display())),
        (format!("osc7577 $$ $(date +%s) {} \"cwd=$(b64 ~/nowhere)\"", claude(u1)), "asleep".into()),
    ];
    let mut core = None;
    for (sent, _) in &cases {
        let id = ms.open(&["sh", "-i"]);
        core.get_or_insert_with(|| ms.core_pid());
        ms.wait_for_screen(&id, at_prompt);
        ms.ok(&["write", &id, &format!("cd ~ && {sent} && echo sent\r")]);
        ms.wait_for_screen(&id, |rows| rows.contains(&"sent"));
    }
    // However they broke the rules, none cost the Core its life.
    assert_eq!(Some(ms.core_pid()), core);
    // What was taken back is gone once a moment's grace is over.
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(after_reboot(&ms), cases.into_iter().map(|(_, back)| back).collect::<Vec<_>>());
    assert!(!ms.dir.join("planted-ran").exists() && !home.join("pwned").exists());
}

#[test]
fn a_program_that_ends_is_forgotten_once_a_moments_grace_is_over() {
    let ms = Moonship::with_agents();
    let [a, b]: [String; 2] = std::array::from_fn(|_| ms.open(&["sh", "-i"]));
    for id in [&a, &b] {
        ms.wait_for_screen(id, at_prompt);
        ms.ok(&["write", id, "cd ~ && claude\r"]);
        ms.wait_for_screen(id, |rows| rows.iter().any(|row| row.starts_with("reported")));
    }
    // One agent ends as a person ends it...
    ms.ok(&["write", &a, "\r"]);
    ms.wait_for_screen(&a, at_prompt);
    std::thread::sleep(Duration::from_millis(2500));
    // ...the other a moment before a reboot ends Moonship.
    ms.ok(&["write", &b, "\r"]);
    ms.wait_for_screen(&b, at_prompt);
    let home = std::fs::canonicalize(ms.dir.join("home")).unwrap();
    assert_eq!(after_reboot(&ms), ["shell".to_owned(), format!("claude {CONVERSATION} in {}", home.display())]);
}

#[test]
fn how_to_resume_a_program_outlives_crashes_and_handoffs_unless_it_ended_while_no_core_ran() {
    let ms = Moonship::with_agents();
    let [a, b, c, d]: [String; 4] = std::array::from_fn(|_| ms.open(&["sh", "-i"]));
    for id in [&a, &c, &d] {
        ms.wait_for_screen(id, at_prompt);
        ms.ok(&["write", id, "cd ~ && claude\r"]);
        ms.wait_for_screen(id, |rows| rows.iter().any(|row| row.starts_with("reported")));
    }
    // The agent in c ends while no Core runs.
    let screen = ms.ok(&["read", &c]);
    let agent = screen.lines().find_map(|row| row.rsplit_once(" as ")).unwrap().1.to_owned();
    let core = ms.core_pid();
    assert!(Command::new("kill").args(["-STOP", core.trim()]).status().unwrap().success());
    assert!(Command::new("kill").args(["-TERM", &agent]).status().unwrap().success());
    while Command::new("kill").args(["-0", &agent]).stderr(Stdio::null()).status().unwrap().success() {
        std::thread::sleep(Duration::from_millis(10));
    }
    ms.crash_core();
    ms.install_update();
    ms.ok(&["handoff"]);
    // A program started since signs with the secret its shell was given
    // before.
    ms.wait_for_screen(&b, at_prompt);
    ms.ok(&["write", &b, "cd ~ && claude\r"]);
    ms.wait_for_screen(&b, |rows| rows.iter().any(|row| row.starts_with("reported")));
    // One that ends after them is forgotten as ever.
    ms.ok(&["write", &d, "\r"]);
    ms.wait_for_screen(&d, at_prompt);
    std::thread::sleep(Duration::from_millis(2500));
    let home = std::fs::canonicalize(ms.dir.join("home")).unwrap();
    let resumed = format!("claude {CONVERSATION} in {}", home.display());
    assert_eq!(after_reboot(&ms), [resumed.clone(), resumed, "shell".to_owned(), "shell".to_owned()]);
}

/// One of the files that are kept beside the tabs is a folder, and another a link
/// that leads nowhere: what was put there is kept, and the tabs are all the same.
#[test]
fn nothing_in_the_place_of_one_file_keeps_the_tabs_from_the_disk() {
    let ms = Moonship::with_agents();
    let state = ms.dir.join("state");
    std::fs::create_dir_all(state.join("list/of somebody")).unwrap();
    std::fs::create_dir_all(state.join("notifications.flushed/with something")).unwrap();
    std::os::unix::fs::symlink(state.join("nowhere"), state.join("restore.flushed")).unwrap();
    let id = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&id, at_prompt);
    for round in 0..2 {
        ms.ok(&["rename", ms.ok(&["layout"]).split_whitespace().nth(1).unwrap(), &format!("round {round}")]);
        // The Core answers a moment before it writes.
        let kept = || std::fs::read(state.join("restore")).map(|kept| String::from_utf8_lossy(&kept).into_owned()).unwrap_or_default();
        assert!(comes(|| kept().contains(&format!("round {round}"))), "{}", kept());
        assert_eq!(after_reboot(&ms), ["shell"]);
        assert!(kept().contains(&format!("round {round}")), "{}", kept());
    }
    // It is on the disk for sure too, and nothing of the restart waits on.
    let deadline = patience();
    while state.join("restore.waits").exists() || !state.join("restore.flushed").is_file() {
        assert!(Instant::now() < deadline, "{:?}", std::fs::read_dir(&state).unwrap().map(|file| file.unwrap().file_name()).collect::<Vec<_>>());
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(state.join("list.aside-1/of somebody").is_dir() && state.join("notifications.flushed.aside-1/with something").is_dir());
}

/// What a program told while the Core was ending, the Keeper alone has heard.
/// Nobody tells it twice, so that an agent which began then was none to Moonship
/// any more, and a shell after the next restart of the computer.
#[test]
fn what_a_program_told_as_the_core_ended_the_next_one_hears() {
    let ms = Moonship::with_agents();
    let id = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&id, at_prompt);
    ms.ok(&["write", &id, "cd ~ && echo waits && until [ -e go ]; do sleep 0.02; done; claude\r"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"waits"));
    let core = ms.core_pid();
    assert!(Command::new("kill").args(["-STOP", core.trim()]).status().unwrap().success());
    let home = std::fs::canonicalize(ms.dir.join("home")).unwrap();
    std::fs::write(home.join("go"), "").unwrap();
    // The Keeper reads on for a Core that hears nothing.
    std::thread::sleep(Duration::from_millis(1500));
    ms.crash_core();
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.starts_with("reported")));
    assert_eq!(after_reboot(&ms), [format!("claude {CONVERSATION} in {}", home.display())]);
}

#[test]
fn the_program_nearest_its_terminal_is_resumed_and_a_resume_that_fails_is_tried_again_after_the_next_restart() {
    let ms = Moonship::with_agents();
    let codex = "2e3d4c5b-6a7f-4e8d-9cab-1f2e3d4c5b6a";
    let [a, b]: [String; 2] = std::array::from_fn(|_| ms.open(&["sh", "-i"]));
    // The shell in a tells how to resume a codex conversation for itself,
    // then runs claude, which tells its own.
    let typed = format!("cd ~ && osc7577 $$ $(date +%s) \"argv=$(b64 codex),$(b64 resume),$(b64 {codex})\" && claude\r");
    for (id, typed) in [(&a, typed.as_str()), (&b, "cd ~ && claude\r")] {
        ms.wait_for_screen(id, at_prompt);
        ms.ok(&["write", id, typed]);
        ms.wait_for_screen(id, |rows| rows.iter().any(|row| row.starts_with("reported")));
    }
    // claude cannot be found after the reboot: b comes back a shell.
    let claude = std::fs::read(ms.dir.join("bin/claude")).unwrap();
    std::fs::remove_file(ms.dir.join("bin/claude")).unwrap();
    let home = std::fs::canonicalize(ms.dir.join("home")).unwrap();
    let codex_resumed = format!("codex {codex} in {}", home.display());
    assert_eq!(after_reboot(&ms), [codex_resumed.clone(), "shell".to_owned()]);
    // Found again, its conversation is there again: nobody left it. And so is
    // that of codex, which told again once resumed.
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(ms.dir.join("bin/claude"), claude).unwrap();
    crate::versions::stand_ins::ready_to_run(&ms.dir.join("bin/claude"));
    std::fs::set_permissions(ms.dir.join("bin/claude"), std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(after_reboot(&ms), [codex_resumed, format!("claude {CONVERSATION} in {}", home.display())]);
}

#[test]
fn each_terminal_gives_its_programs_a_secret_of_its_own_which_moonship_shows_nowhere() {
    let ms = Moonship::with_agents();
    // Opened from inside another terminal that speaks the protocol.
    let [a, b]: [String; 2] = std::array::from_fn(|_| {
        let mut open = ms.command(&["open", "sh", "-i"]);
        open.env("OSC7577_TOKEN", "the-outer-terminals-secret").env("PROGRAM_RESUME_TOKEN", "an-older-drafts-secret");
        String::from_utf8(open.output().unwrap().stdout).unwrap().trim().to_owned()
    });
    for (id, file) in [(&a, "a"), (&b, "b")] {
        ms.wait_for_screen(id, at_prompt);
        ms.ok(&["write", id, &format!("printf %s \"$OSC7577_TOKEN\" > ~/{file}; printf %s \"$PROGRAM_RESUME_TOKEN\" >> ~/{file}; echo kept\r")]);
        ms.wait_for_screen(id, |rows| rows.contains(&"kept"));
    }
    let [secret_a, secret_b] = ["a", "b"].map(|file| std::fs::read_to_string(ms.dir.join("home").join(file)).unwrap());
    for secret in [&secret_a, &secret_b] {
        assert_eq!(secret.len(), 43, "{secret:?}");
        assert!(secret.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'), "{secret:?}");
    }
    assert_ne!(secret_a, secret_b);
    // A program that is not a shell, which may read the first of two names
    // alike where a shell reads the last, finds only its Terminal's.
    let mut open = ms.command(&["open", "env"]);
    open.env("OSC7577_TOKEN", "the-outer-terminals-secret").env("PROGRAM_RESUME_TOKEN", "an-older-drafts-secret");
    let env = String::from_utf8(open.output().unwrap().stdout).unwrap().trim().to_owned();
    ms.wait_for_screen(&env, |rows| rows.iter().any(|row| row.starts_with("OSC7577_TOKEN=") && row.len() == 57));
    let shown = ms.ok(&["read", &env, "--all"]);
    let secrets: Vec<&str> = shown.lines().filter(|row| row.starts_with("OSC7577_TOKEN=") || row.starts_with("PROGRAM_RESUME_TOKEN=")).collect();
    assert!(secrets.len() == 1 && secrets[0].starts_with("OSC7577_TOKEN=") && secrets[0].len() == 57, "{shown}");
    // Not in anything Moonship tells, nor in what it keeps on disk.
    let told = [ms.ok(&["status"]), ms.ok(&["layout"]), ms.ok(&["read", &a]), ms.ok(&["read", &b, "--all"])].concat();
    let kept = String::from_utf8_lossy(&std::fs::read(ms.dir.join("state/restore")).unwrap()).into_owned();
    let log = std::fs::read_to_string(ms.dir.join("run/core.log")).unwrap();
    for secret in [&secret_a, &secret_b] {
        assert!(!told.contains(secret.as_str()) && !kept.contains(secret.as_str()) && !log.contains(secret.as_str()));
    }
}

#[test]
fn control_c_ends_a_resumed_agent_alone_and_its_shell_takes_its_place() {
    use std::os::unix::fs::PermissionsExt;
    // zsh, a Mac's shell, and ksh end a script whose program Control-C
    // ended, as their own Control-C: with the agent, unless told not to.
    for (name, starts) in [("zsh", "/bin/zsh -f"), ("ksh", "/bin/ksh")] {
        let ms = Moonship::with_agents();
        let shell = ms.dir.join("shell").join(name);
        std::fs::write(&shell, format!("#!/bin/sh\nexport PS1='$ '\nexec {starts} \"$@\"\n")).unwrap();
        crate::versions::stand_ins::ready_to_run(&shell);
        std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755)).unwrap();
        let a = ms.open(&["sh", "-i"]);
        ms.wait_for_screen(&a, at_prompt);
        ms.ok(&["write", &a, "cd ~ && claude\r"]);
        ms.wait_for_screen(&a, |rows| rows.iter().any(|row| row.starts_with("reported")));
        ms.reboot();
        let out = ms.command(&["restore"]).env("SHELL", &shell).output().unwrap();
        let id = String::from_utf8(out.stdout).unwrap();
        let id = id.trim();
        ms.wait_for_screen(id, |rows| rows.iter().any(|row| row.starts_with("reported")));
        ms.ok(&["write", id, "\x03"]);
        ms.wait_for_screen(id, at_prompt);
        ms.ok(&["write", id, "echo still $0\r"]);
        ms.wait_for_screen(id, |rows| rows.iter().any(|row| row.starts_with("still ") && row.ends_with(name)));
    }
}

#[test]
fn with_a_command_set_an_agent_comes_back_resumed_and_the_command_takes_its_place_when_it_ends() {
    let ms = Moonship::with_agents();
    let a = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&a, at_prompt);
    ms.ok(&["write", &a, "cd ~ && claude\r"]);
    ms.wait_for_screen(&a, |rows| rows.iter().any(|row| row.starts_with(&format!("reported {CONVERSATION}"))));
    write_settings(&ms, "command = sh -c 'echo began as new; exec cat' \"it's $(touch pwned)\"\n");
    ms.reboot();
    let resumed = ms.ok(&["restore"]);
    let resumed = resumed.trim();
    ms.wait_for_screen(resumed, |rows| rows.concat().contains(&format!("resumed claude {CONVERSATION}")));
    // Once the agent quits, what a new Terminal runs is there, each of its
    // words as it is.
    ms.ok(&["write", resumed, "\r"]);
    ms.wait_for_screen(resumed, |rows| rows.contains(&"began as new"));
    assert!(!ms.dir.join("home/pwned").exists());
}

#[test]
fn a_configured_agent_starts_after_the_resumed_one_finishes() {
    let ms = Moonship::with_agents();
    let id = ms.open(&["claude"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.starts_with("reported")));
    write_settings(&ms, "command = codex\n");
    write_program(&ms.dir.join("bin/codex"), b"#!/bin/sh\necho configured\nexec cat\n");
    ms.reboot();
    let resumed = ms.ok(&["restore"]);
    let id = resumed.trim();
    ms.wait_for_screen(id, |rows| rows.contains(&"configured") || rows.iter().any(|s| s.starts_with("resumed")));
    assert!(ms.ok(&["read", id]).contains(&format!("resumed claude {CONVERSATION}")));
    ms.ok(&["write", id, "\r"]);
    ms.wait_for_screen(id, |rows| rows.contains(&"configured"));
}

#[test]
fn under_a_shell_whose_words_moonship_does_not_know_an_agent_comes_back_too_and_the_shell_after_it() {
    let ms = Moonship::with_agents();
    std::fs::copy(ms.dir.join("shell/sh"), ms.dir.join("shell/other")).unwrap();
    let a = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&a, at_prompt);
    ms.ok(&["write", &a, "cd ~ && claude\r"]);
    ms.wait_for_screen(&a, |rows| rows.iter().any(|row| row.starts_with("reported")));
    ms.reboot();
    let out = ms.command(&["restore"]).env("SHELL", ms.dir.join("shell/other")).output().unwrap();
    let id = String::from_utf8(out.stdout).unwrap();
    let id = id.trim();
    ms.wait_for_screen(id, |rows| rows.iter().any(|row| row.starts_with("reported")));
    assert!(ms.ok(&["read", id]).contains(&format!("resumed claude {CONVERSATION}")));
    ms.ok(&["write", id, "\r"]);
    ms.wait_for_screen(id, at_prompt);
}

#[test]
fn a_resumed_agent_gets_the_users_exports_even_under_a_non_posix_shell() {
    let ms = Moonship::with_agents();
    let shell = ms.dir.join("shell/fish");
    write_program(&shell, br#"#!/bin/sh
export FIXTURE=ok
exec /bin/bash --norc --noprofile "$@"
"#);
    let id = ms.open(&["claude"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.starts_with("reported")));
    ms.reboot();
    std::fs::remove_file(ms.dir.join("bin/claude")).unwrap();
    let bin = ms.dir.join("home/.nvm/versions/node/v20.9.0/bin");
    std::fs::create_dir_all(&bin).unwrap();
    write_program(&bin.join("claude"), br#"#!/bin/sh
[ "$FIXTURE" = ok ] && [ "$1" = --resume ] && echo "resumed $2"
read line
"#);
    let out = ms.command(&["restore"]).env("SHELL", &shell).output().unwrap();
    let id = String::from_utf8(out.stdout).unwrap();
    let id = id.trim();
    let expected = format!("resumed {CONVERSATION}");
    ms.wait_for_screen(id, |rows| at_prompt(rows) || rows.contains(&expected.as_str()));
    assert!(ms.ok(&["read", id]).contains(&expected));
    ms.ok(&["write", id, "\r"]);
    ms.wait_for_screen(id, at_prompt);
}

#[test]
fn the_nearest_program_that_can_resume_does_the_latest_of_equals_where_it_worked_or_else_where_its_terminal_did() {
    let ms = Moonship::with_agents();
    for folder in ["home/b", "home/d"] {
        std::fs::create_dir_all(ms.dir.join(folder)).unwrap();
    }
    let [a, b, c, d, e]: [String; 5] = std::array::from_fn(|_| ms.open(&["sh", "-i"]));
    // a's shell tells how to resume it with a program Moonship does not
    // trust, then runs claude. b's claude works in a folder gone by the
    // reboot, which its report did not name; d's in one still there. In c,
    // a codex conversation is told of by a program beside claude, before
    // claude tells of its own; in e, after claude's, by a program claude
    // ran.
    let codex = "2e3d4c5b-6a7f-4e8d-9cab-1f2e3d4c5b6a";
    let tell_codex = format!("osc7577 $$ $(date +%s) \"argv=$(b64 codex),$(b64 resume),$(b64 {codex})\"");
    let beside = format!("cd ~; sh -c '{tell_codex}; exec sleep 600' & sleep 1; claude\r");
    let tell_claude = format!("osc7577 $$ $(date +%s) \"argv=$(b64 claude),$(b64 --resume),$(b64 {CONVERSATION})\"");
    let below = format!("cd ~ && sh -c '{tell_claude}; sh -c \"sleep 1; {}; echo reported; exec sleep 600\"; true'\r", tell_codex.replace('"', "\\\"").replace('$', "\\$"));
    let typed = [
        (&a, "cd ~ && osc7577 $$ $(date +%s) \"argv=$(b64 vim)\" && claude\r"),
        (&b, "cd ~ && (cd ~/b && exec claude)\r"),
        (&c, beside.as_str()),
        (&d, "cd ~ && (cd ~/d && exec claude)\r"),
        (&e, below.as_str()),
    ];
    for (id, typed) in typed {
        ms.wait_for_screen(id, at_prompt);
        ms.ok(&["write", id, typed]);
        ms.wait_for_screen(id, |rows| rows.iter().any(|row| row.starts_with("reported")));
    }
    std::fs::remove_dir(ms.dir.join("home/b")).unwrap();
    let home = std::fs::canonicalize(ms.dir.join("home")).unwrap();
    let resumed = format!("claude {CONVERSATION} in {}", home.display());
    let in_d = format!("claude {CONVERSATION} in {}/d", home.display());
    assert_eq!(after_reboot(&ms), [resumed.clone(), resumed.clone(), resumed.clone(), in_d, resumed]);
}

/// Process `pid`'s arguments and environment, as the kernel tells them to
/// any process of the same user (`KERN_PROCARGS2`).
#[cfg(target_os = "macos")]
fn arguments_and_environment(pid: &str) -> Vec<u8> {
    unsafe extern "C" {
        fn sysctl(name: *const i32, len: u32, old: *mut u8, old_len: *mut usize, new: *const u8, new_len: usize) -> i32;
    }
    let name = [1, 49, pid.trim().parse().unwrap()]; // CTL_KERN, KERN_PROCARGS2
    let mut buffer = vec![0u8; 1 << 20];
    let mut len = buffer.len();
    // SAFETY: the name is three numbers, and the buffer holds `len` bytes.
    let told = unsafe { sysctl(name.as_ptr(), 3, buffer.as_mut_ptr(), &mut len, std::ptr::null(), 0) };
    assert_eq!(told, 0, "{}", std::io::Error::last_os_error());
    buffer.truncate(len);
    buffer
}

#[test]
fn moonship_carries_nothing_of_the_terminal_it_was_started_from() {
    let ms = Moonship::new();
    // Started from a Herdr pane, inside tmux.
    let mut first = ms.command(&["open", "cat"]);
    first.env("HC_SCOPE", "10000000000001-0123456789abcdef0123456789abcdef").env("TMUX", "/tmp/tmux-1/default,1,0");
    assert!(first.output().unwrap().status.success());
    // Herdr Core ends whatever carries its HC_SCOPE once that pane's
    // programs are gone, and reads it where any process of the user can:
    // neither the Keeper nor the Core carries it.
    let keeper = std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap();
    for pid in [keeper, ms.core_pid()] {
        let seen = arguments_and_environment(&pid);
        let has = |what: &[u8]| seen.windows(what.len()).any(|w| w == what);
        assert!(has(b"\0PATH="), "the environment of {pid} is read at all");
        assert!(!has(b"\0HC_SCOPE=") && !has(b"\0TMUX="), "{pid} carries another terminal's");
    }
}

/// Claude Code, as far as Moonship can tell: runs the command hooks its
/// settings give for SessionStart as its documentation says, through
/// `sh -c` in a session of their own with no terminal, the event as JSON
/// on their input, written as JSON may write it; then waits for a line.
/// What it started and what a hook printed, which Claude Code would take
/// into its context, go to `~/claude-code.log`.
const CLAUDE_CODE: &str = r#"#!/usr/bin/perl
use strict; use warnings; use JSON::PP; use POSIX (); use Cwd (); use Encode ();
my ($id, $source) = ('0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d', 'startup');
($id, $source) = ($ARGV[1], 'resume') if @ARGV == 2 && $ARGV[0] eq '--resume';
my $cwd = Encode::decode('UTF-8', Cwd::getcwd());
open my $log, '>>:encoding(UTF-8)', "$ENV{HOME}/claude-code.log" or die; $log->autoflush(1);
print $log "started $source $id in $cwd\n";
my $dir = $ENV{CLAUDE_CONFIG_DIR} // "$ENV{HOME}/.claude";
my $settings = {};
if (open my $file, '<', "$dir/settings.json") { local $/; $settings = decode_json(<$file>) }
my $event = JSON::PP->new->ascii->canonical->encode({ session_id => $id, transcript_path => Encode::decode('UTF-8', "$dir/projects/p/$id.jsonl"),
    cwd => $cwd, hook_event_name => 'SessionStart', source => $source, model => 'claude-opus-5-5' });
for my $group (@{ $settings->{hooks}{SessionStart} // [] }) {
    for my $hook (@{ $group->{hooks} }) {
        pipe(my $in, my $to_hook) or die; pipe(my $from_hook, my $out) or die;
        my $pid = fork // die;
        if ($pid == 0) {
            close $to_hook; close $from_hook; POSIX::setsid();
            open STDIN, '<&', $in or die; open STDOUT, '>&', $out or die; open STDERR, '>', '/dev/null' or die;
            exec '/bin/sh', '-c', $hook->{command} or POSIX::_exit(127);
        }
        close $in; close $out;
        print $to_hook $event; close $to_hook;
        my $said = do { local $/; <$from_hook> } // '';
        waitpid $pid, 0;
        print $log "the hook said: $said\n" if length $said;
    }
}
print "reported $id as $$\n";
my $line = <STDIN>;
"#;

/// Gives the stand-in Claude Code a settings file holding `text`.
fn claude_settings(ms: &Moonship, text: &str) -> PathBuf {
    let settings = ms.dir.join("home/.claude/settings.json");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    std::fs::write(&settings, text).unwrap();
    settings
}

#[test]
fn claude_code_comes_back_in_its_conversation_after_a_reboot_by_its_hook() {
    use std::os::unix::fs::PermissionsExt;
    let ms = Moonship::with_agents();
    std::fs::write(ms.dir.join("bin/claude"), CLAUDE_CODE).unwrap();
    crate::versions::stand_ins::ready_to_run(&ms.dir.join("bin/claude"));
    std::fs::set_permissions(ms.dir.join("bin/claude"), std::fs::Permissions::from_mode(0o755)).unwrap();
    // The hook alone, as one who wants no more of it has it.
    claude_settings(&ms, "{}\n");
    ms.ok(&["hooks", "install"]);
    // In a folder whose name tells a hook that reads JSON's escapes from
    // one that does not.
    let project = ms.dir.join("home").join("it’s\"$(touch-pwned)\"\\çalışma🚀");
    std::fs::create_dir_all(&project).unwrap();
    let there = std::fs::canonicalize(&project).unwrap().display().to_string();
    let open = ms.command(&["open", "sh", "-i"]).current_dir(&project).output().unwrap();
    let a = String::from_utf8(open.stdout).unwrap().trim().to_owned();
    ms.wait_for_screen(&a, at_prompt);
    ms.ok(&["write", &a, "claude\r"]);
    let reported = |id: &str| ms.wait_for_screen(id, |rows| rows.iter().any(|row| row.starts_with(&format!("reported {CONVERSATION}"))));
    reported(&a);
    let log = || std::fs::read_to_string(ms.dir.join("home/claude-code.log")).unwrap();
    let mut told = vec![format!("started startup {CONVERSATION} in {there}")];
    // Resumed after each reboot, where it worked, it tells again: twice.
    for _ in 0..2 {
        // What a program told is forgotten two seconds after it ends: the
        // hook told it of claude, not of the shell it ran in, which ended
        // with it.
        std::thread::sleep(Duration::from_millis(2500));
        ms.reboot();
        let resumed = ms.ok(&["restore"]);
        reported(resumed.trim());
        told.push(format!("started resume {CONVERSATION} in {there}"));
        // The hook said nothing Claude Code would take into its context.
        assert_eq!(log().lines().collect::<Vec<_>>(), told);
    }
    assert!(!project.join("pwned").exists() && !ms.dir.join("home/pwned").exists());
}

#[test]
fn claudes_hook_ends_within_a_second_says_nothing_and_starts_no_moonship() {
    let ms = Moonship::new();
    let a = ms.open(&["cat"]);
    let event = r#"{"session_id":"0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d","cwd":"/","hook_event_name":"SessionStart","source":"startup"}"#;
    let elsewhere = ms.dir.join("never-started");
    // Runs the hook as Claude Code would, in Terminal `a` or in none,
    // giving it `input` and then closing its input or not: how long it
    // took, as it must say nothing, even of a failure.
    let hook = |runtime: &std::path::Path, in_terminal: bool, input: &str, close: bool| {
        let mut command = ms.command(&["hook", "claude"]);
        command.env("MOONSHIP_RUNTIME_DIR", runtime).env("OSC7577_TOKEN", "A".repeat(43));
        if in_terminal {
            command.env("MOONSHIP_TERMINAL", &a);
        }
        // Outside a Terminal the hook can exit before its parent gets
        // scheduled again. Put the small event in the pipe before spawn.
        let (reader, mut stdin) = std::io::pipe().unwrap();
        stdin.write_all(input.as_bytes()).unwrap();
        let kept = (!close).then_some(stdin);
        let started = Instant::now();
        let mut child = command.stdin(reader).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        // A hook that hangs is ended, after far longer than it may take.
        while child.try_wait().unwrap().is_none() {
            if started.elapsed() > PATIENCE {
                let _ = child.kill();
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let took = started.elapsed();
        drop(kept);
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success() && out.stdout.is_empty() && out.stderr.is_empty(), "{out:?}");
        took
    };
    let run = ms.dir.join("run");
    // A session in the background has the variables of a Terminal that need
    // not show it: its hook ends before it has read a thing.
    let mut background = ms.command(&["hook", "claude"]);
    background.env("MOONSHIP_TERMINAL", &a).env("OSC7577_TOKEN", "A".repeat(43)).env("CLAUDE_CODE_SESSION_KIND", "bg");
    let soon = Duration::from_millis(500);
    let left = at_once(soon, || {
        let (reader, _kept) = std::io::pipe().unwrap();
        let told = background.stdin(reader).output().unwrap();
        assert!(told.status.success() && told.stdout.is_empty(), "{told:?}");
    });
    assert!(left, "it waited for its input");
    // Taken as soon as it is whole, whether or not the input ends. The
    // quickest of some goes tells it: a busy computer starts one late.
    let within = |most: Duration, run: &std::path::Path, in_terminal: bool, input: &str, close: bool| comes(|| hook(run, in_terminal, input, close) < most);
    assert!(within(soon, &run, true, event, false));
    // A Core that does not answer, an event that never comes, one that is
    // no JSON, or one that tells nothing it needs: within the second.
    let core = ms.core_pid();
    assert!(Command::new("kill").args(["-STOP", core.trim()]).status().unwrap().success());
    let (a_second, mut stalled) = (Duration::from_millis(1500), Vec::new());
    let given_up = comes(|| {
        stalled.push(hook(&run, true, event, true));
        stalled.last() < Some(&a_second)
    });
    assert!(Command::new("kill").args(["-CONT", core.trim()]).status().unwrap().success());
    assert!(given_up, "{stalled:?}");
    for (input, close) in [("", false), ("{\"session_id\":", false), ("not json", true), ("{\"cwd\":\"/\"}", true)] {
        assert!(within(a_second, &run, true, input, close), "{input}");
    }
    // Outside a Moonship Terminal, or with no Moonship running: at once,
    // and Moonship is not started.
    assert!(within(soon, &elsewhere, false, event, true));
    assert!(within(soon, &elsewhere, true, event, true));
    assert!(!elsewhere.exists());
    // The Core that was stopped goes on.
    ms.ok(&["write", &a, "still here\r"]);
    ms.wait_for_screen(&a, |rows| rows.contains(&"still here"));
}

/// What `moonship hooks install` writes where Claude Code had no settings.
const FRESH: &str = r#"{
  "hooks": {
    "SessionStart": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "[ -n \"$MOONSHIP_EXE\" ] && \"$MOONSHIP_EXE\" hook claude 2>/dev/null || true",
            "timeout": 5
          }
        ]
      }
    ]
  }
}
"#;

/// A user's settings, with another multiplexer's hook among theirs.
const USERS: &str = r#"{
  "permissions": {
    "allow": [
      "Bash(git status)"
    ]
  },
  "hooks": {
    "SessionStart": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "/bin/sh -c 'rex __internal session-start --agent claude 2>/dev/null || true'"
          }
        ]
      }
    ],
    "PreToolUse": [
      {
        "matcher": "Bash",
        "hooks": [
          {
            "type": "command",
            "command": "echo checked"
          }
        ]
      }
    ]
  },
  "tui": "fullscreen"
}
"#;

const USERS_WITH_HOOK: &str = r#"{
  "permissions": {
    "allow": [
      "Bash(git status)"
    ]
  },
  "hooks": {
    "SessionStart": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "/bin/sh -c 'rex __internal session-start --agent claude 2>/dev/null || true'"
          }
        ]
      },
      {
        "hooks": [
          {
            "type": "command",
            "command": "[ -n \"$MOONSHIP_EXE\" ] && \"$MOONSHIP_EXE\" hook claude 2>/dev/null || true",
            "timeout": 5
          }
        ]
      }
    ],
    "PreToolUse": [
      {
        "matcher": "Bash",
        "hooks": [
          {
            "type": "command",
            "command": "echo checked"
          }
        ]
      }
    ]
  },
  "tui": "fullscreen"
}
"#;

const FOUR: &str = "{\n    \"model\": \"opus\",\n    \"env\": {\n        \"A\": \"1\"\n    }\n}";

const FOUR_WITH_HOOK: &str = r#"{
    "model": "opus",
    "env": {
        "A": "1"
    },
    "hooks": {
        "SessionStart": [
            {
                "hooks": [
                    {
                        "type": "command",
                        "command": "[ -n \"$MOONSHIP_EXE\" ] && \"$MOONSHIP_EXE\" hook claude 2>/dev/null || true",
                        "timeout": 5
                    }
                ]
            }
        ]
    }
}"#;

const TABS: &str = "{\n\t\"hooks\": {\n\t\t\"Stop\": []\n\t}\n}\n";

/// Indented by two, but for the members of its hooks, by four more.
const UNEVEN: &str = "{\n  \"hooks\": {\n      \"Stop\": []\n  }\n}\n";

const UNEVEN_WITH_HOOK: &str = r#"{
  "hooks": {
      "Stop": [],
      "SessionStart": [
        {
          "hooks": [
            {
              "type": "command",
              "command": "[ -n \"$MOONSHIP_EXE\" ] && \"$MOONSHIP_EXE\" hook claude 2>/dev/null || true",
              "timeout": 5
            }
          ]
        }
      ]
  }
}
"#;

const TABS_WITH_HOOK: &str = "{\n\t\"hooks\": {\n\t\t\"Stop\": [],\n\t\t\"SessionStart\": [\n\t\t\t{\n\t\t\t\t\"hooks\": [\n\t\t\t\t\t{\n\t\t\t\t\t\t\"type\": \"command\",\n\t\t\t\t\t\t\"command\": \"[ -n \\\"$MOONSHIP_EXE\\\" ] && \\\"$MOONSHIP_EXE\\\" hook claude 2>/dev/null || true\",\n\t\t\t\t\t\t\"timeout\": 5\n\t\t\t\t\t}\n\t\t\t\t]\n\t\t\t}\n\t\t]\n\t}\n}\n";

#[test]
fn claude_codes_hook_is_added_once_where_it_is_read_and_taken_away_to_the_byte() {
    use std::os::unix::fs::PermissionsExt;
    let ms = Moonship::new();
    let dir = ms.dir.join("home/.claude");
    let settings = dir.join("settings.json");
    let line = |state: &str| format!("claude\t{state}\t{}\n", settings.display());
    let read = |path: &std::path::Path| std::fs::read_to_string(path).unwrap();
    // No Claude Code, nothing to add to.
    assert_eq!(ms.ok(&["hooks"]), line("not found"));
    let out = ms.run(&["hooks", "install"]);
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("Claude Code not found"), "{out:?}");
    assert!(!dir.exists());
    // No settings yet: a file holding the hook alone, and none once it goes.
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(ms.ok(&["hooks"]), line("not installed"));
    assert_eq!(ms.ok(&["hooks", "install"]), line("installed"));
    assert_eq!(read(&settings), FRESH);
    assert_eq!(ms.ok(&["hooks", "install"]), line("installed"));
    assert_eq!(read(&settings), FRESH);
    assert_eq!(ms.ok(&["hooks"]), line("installed"));
    assert_eq!(ms.ok(&["hooks", "remove"]), line("not installed"));
    assert!(!settings.exists());
    // An empty file is the same as none.
    std::fs::write(&settings, "{}\n").unwrap();
    ms.ok(&["hooks", "install"]);
    assert_eq!(read(&settings), FRESH);
    ms.ok(&["hooks", "remove"]);
    assert!(!settings.exists());
    // Among the user's settings, as the file is written, its mode kept.
    for (before, after) in [(USERS, USERS_WITH_HOOK), (FOUR, FOUR_WITH_HOOK), (TABS, TABS_WITH_HOOK), (UNEVEN, UNEVEN_WITH_HOOK)] {
        std::fs::write(&settings, before).unwrap();
        std::fs::set_permissions(&settings, std::fs::Permissions::from_mode(0o640)).unwrap();
        ms.ok(&["hooks", "install"]);
        assert_eq!(read(&settings), after);
        assert_eq!(std::fs::metadata(&settings).unwrap().permissions().mode() & 0o777, 0o640);
        ms.ok(&["hooks", "remove"]);
        assert_eq!(read(&settings), before);
    }
    // Through a link, as a dotfiles folder keeps it: the link stays one.
    let kept = ms.dir.join("home/dotfiles/claude.json");
    std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
    std::fs::write(&kept, USERS).unwrap();
    std::fs::remove_file(&settings).unwrap();
    std::os::unix::fs::symlink("../dotfiles/claude.json", &settings).unwrap();
    assert_eq!(ms.ok(&["hooks", "install"]), line("installed"));
    assert_eq!(read(&kept), USERS_WITH_HOOK);
    ms.ok(&["hooks", "remove"]);
    assert_eq!(read(&kept), USERS);
    assert!(std::fs::symlink_metadata(&settings).unwrap().file_type().is_symlink());
    // Where Claude Code is told to keep its settings.
    let elsewhere = ms.dir.join("home/elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let out = ms.command(&["hooks", "install"]).env("CLAUDE_CONFIG_DIR", &elsewhere).output().unwrap();
    assert_eq!(String::from_utf8(out.stdout).unwrap(), format!("claude\tinstalled\t{}\n", elsewhere.join("settings.json").display()));
    assert_eq!(read(&elsewhere.join("settings.json")), FRESH);
}

#[test]
fn taking_claudes_hook_away_leaves_whatever_was_added_around_it() {
    let ms = Moonship::new();
    let settings = ms.dir.join("home/.claude/settings.json");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let ours = r#"{"hooks": [{"type": "command", "command": "[ -n \"$MOONSHIP_EXE\" ] && \"$MOONSHIP_EXE\" hook claude 2>/dev/null || true", "timeout": 5}]}"#;
    let theirs = |n: u32| format!(r#"{{"hooks": [{{"type": "command", "command": "echo {n}"}}]}}"#);
    let (one, two) = (theirs(1), theirs(2));
    let starts = |groups: &str| format!("{{\n  \"hooks\": {{\n    \"SessionStart\": [\n{groups}\n    ]\n  }}\n}}\n");
    let shared = r#"{"hooks": [{"type": "command", "command": "echo 1"}, {"type": "command", "command": "[ -n \"$MOONSHIP_EXE\" ] && \"$MOONSHIP_EXE\" hook claude 2>/dev/null || true"}, {"type": "command", "command": "echo 2"}]}"#;
    for (with, without) in [
        // First, between two of the user's, or last of three.
        (starts(&format!("      {ours},\n      {one}")), starts(&format!("      {one}"))),
        (starts(&format!("      {one},\n      {ours},\n      {two}")), starts(&format!("      {one},\n      {two}"))),
        (starts(&format!("      {one},\n      {two},\n      {ours}")), starts(&format!("      {one},\n      {two}"))),
        // Twice, as two Moonships may have added it.
        (starts(&format!("      {ours},\n      {one},\n      {ours}")), starts(&format!("      {one}"))),
        // Among the user's in one group.
        (starts(&format!("      {shared}")), starts(r#"      {"hooks": [{"type": "command", "command": "echo 1"}, {"type": "command", "command": "echo 2"}]}"#)),
        // Alone, in a file on one line.
        (format!(r#"{{"model": "opus", "hooks": {{"Stop": [], "SessionStart": [{ours}]}}}}"#), r#"{"model": "opus", "hooks": {"Stop": []}}"#.to_owned()),
    ] {
        std::fs::write(&settings, &with).unwrap();
        assert_eq!(ms.ok(&["hooks"]), format!("claude\tinstalled\t{}\n", settings.display()));
        ms.ok(&["hooks", "remove"]);
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), without);
    }
    // Added to a file on one line, it is taken away to the byte.
    let one_line = r#"{"model": "opus", "hooks": {"SessionStart": [{"hooks": []}]}}"#;
    std::fs::write(&settings, one_line).unwrap();
    ms.ok(&["hooks", "install"]);
    assert_eq!(ms.ok(&["hooks"]), format!("claude\tinstalled\t{}\n", settings.display()));
    ms.ok(&["hooks", "remove"]);
    assert_eq!(std::fs::read_to_string(&settings).unwrap(), one_line);
}

#[test]
fn a_settings_file_that_is_not_strictly_json_is_left_as_it_is() {
    let ms = Moonship::new();
    let settings = ms.dir.join("home/.claude/settings.json");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let deep = format!("{{\"a\": {}{}}}", "[".repeat(70), "]".repeat(70));
    let texts: [&[u8]; 11] = [
        b"{\n  // the user's\n  \"model\": \"opus\"\n}\n",
        b"{\"model\": \"opus\",}\n",
        b"{\"model\": \"op\tus\"}",
        b"{\"effort\": 01}",
        b"{\"hooks\": {}, \"hooks\": {}}",
        b"{\"hooks\": []}",
        b"{\"hooks\": {\"SessionStart\": {}}}",
        "\u{feff}{}".as_bytes(),
        b"[]",
        deep.as_bytes(),
        b"{\"model\": \"\xff\"}",
    ];
    for text in texts {
        std::fs::write(&settings, text).unwrap();
        let out = ms.run(&["hooks", "install"]);
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && said.contains(&format!("cannot change {}", settings.display())), "{said}");
        assert_eq!(std::fs::read(&settings).unwrap(), text, "{}", String::from_utf8_lossy(text));
        // Nothing of Moonship's to take away from it either, or no telling.
        let out = ms.run(&["hooks", "remove"]);
        assert!(!out.status.success() || String::from_utf8_lossy(&out.stdout).contains("\tnot installed\t"), "{out:?}");
        assert_eq!(std::fs::read(&settings).unwrap(), text, "{}", String::from_utf8_lossy(text));
    }
}

/// The command of the hook `moonship skill setup` adds for Codex.
const CODEX_HOOK: &str = r#"/bin/sh -c '[ -n "$MOONSHIP_EXE" ] && "$MOONSHIP_EXE" hook codex 2>/dev/null || true'"#;

/// Codex's hooks holding Moonship's alone, as `moonship skill setup`
/// writes a file that was not there.
const CODEX_FRESH: &str = r#"{
  "hooks": {
    "SessionStart": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "/bin/sh -c '[ -n \"$MOONSHIP_EXE\" ] && \"$MOONSHIP_EXE\" hook codex 2>/dev/null || true'",
            "timeout": 5
          }
        ]
      }
    ]
  }
}
"#;

/// A user's hooks for Codex, with another tool's among them.
const CODEX_USERS: &str = r#"{
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "Bash",
        "hooks": [
          {
            "type": "command",
            "command": "echo checked",
            "timeout": 5
          }
        ]
      }
    ],
    "SessionStart": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "echo started",
            "timeout": 5,
            "statusMessage": "Starting"
          }
        ]
      }
    ]
  }
}
"#;

const CODEX_USERS_WITH_HOOK: &str = r#"{
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "Bash",
        "hooks": [
          {
            "type": "command",
            "command": "echo checked",
            "timeout": 5
          }
        ]
      }
    ],
    "SessionStart": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "echo started",
            "timeout": 5,
            "statusMessage": "Starting"
          }
        ]
      },
      {
        "hooks": [
          {
            "type": "command",
            "command": "/bin/sh -c '[ -n \"$MOONSHIP_EXE\" ] && \"$MOONSHIP_EXE\" hook codex 2>/dev/null || true'",
            "timeout": 5
          }
        ]
      }
    ]
  }
}
"#;

/// The line that marks a skill file as Moonship's.
const SKILL_MARK: &str = r#"<!-- Installed by "moonship skill setup". Remove it with "moonship skill remove". -->"#;

/// The skill and the extension for Pi as an earlier Moonship put them there.
const EARLIER_SKILL: &str = include_str!("../skills/moonship-v9.md");
const EARLIER_EXTENSION: &str = include_str!("../extensions/pi-v1.js");

/// Runs `moonship skill` with `args` in the sandbox, where the programs
/// named are on the PATH and no other agent's is, and where new files are
/// made for the user and their group alone to read: what it printed, what
/// it complained of, and whether it succeeded.
fn skill_with(ms: &Moonship, programs: &[&str], args: &[&str], env: &[(&str, &str)]) -> (String, String, bool) {
    use std::os::unix::fs::PermissionsExt;
    let bin = ms.dir.join("agents-on-path");
    let _ = std::fs::remove_dir_all(&bin);
    std::fs::create_dir_all(&bin).unwrap();
    for name in programs {
        std::fs::write(bin.join(name), "#!/bin/sh\n").unwrap();
        crate::versions::stand_ins::ready_to_run(&bin.join(name));
        std::fs::set_permissions(bin.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let moonship = ms.dir.join("moonship").display().to_string();
    let words: Vec<&str> = ["-c", r#"umask 027; exec "$0" "$@""#, &moonship, "skill"].iter().chain(args).copied().collect();
    let mut command = ms.command_from("/bin/sh".as_ref(), &words);
    command.env("PATH", format!("{}:/usr/bin:/bin:/usr/sbin:/sbin", bin.display()));
    for (name, value) in env {
        command.env(name, value);
    }
    let out = command.output().unwrap();
    (String::from_utf8(out.stdout).unwrap(), String::from_utf8(out.stderr).unwrap(), out.status.success())
}

fn skill(ms: &Moonship, programs: &[&str], args: &[&str]) -> (String, String, bool) {
    skill_with(ms, programs, args, &[])
}

/// What `moonship skill` prints for a command that worked: a line for each
/// step, the agents it is for, skill or hook, what was done and the file;
/// then what the user is to know.
fn steps(rows: &[(&str, &str, &str, &std::path::Path)], notes: &[&str]) -> (String, String, bool) {
    let rows = rows.iter().map(|(who, item, done, path)| format!("{who}\t{item}\t{done}\t{}\n", path.display()));
    (rows.chain(notes.iter().map(|note| format!("{note}\n"))).collect(), String::new(), true)
}

/// Every file under `dir`, by its path from there, in order; a folder
/// that holds nothing ends in a slash.
fn files_under(dir: &std::path::Path) -> Vec<String> {
    fn walk(dir: &std::path::Path, from: &std::path::Path, found: &mut Vec<String>) {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().path()).collect();
        entries.sort();
        if entries.is_empty() && dir != from {
            found.push(format!("{}/", dir.strip_prefix(from).unwrap().display()));
        }
        for path in entries {
            if path.is_dir() && !path.is_symlink() {
                walk(&path, from, found);
            } else {
                found.push(path.strip_prefix(from).unwrap().display().to_string());
            }
        }
    }
    let mut found = Vec::new();
    walk(dir, dir, &mut found);
    found
}

const NOTE_DRY: &str = "Nothing was changed: --dry-run tells what would be.";
const NOTE_STARTED: &str = "It takes effect in conversations started from now on.";
const NOTE_REST_STARTED: &str = "The rest takes effect in conversations started from now on.";
const NOTE_CLAUDE_RESUMES: &str = "Claude Code's hook also tells Moonship how to bring a conversation back after a restart.";
const NOTE_MOD: &str = "The mod works in Terminals opened from now on.";
const NOTE_CODEX_APPROVES: &str = "Codex runs a new hook once it is approved: type /hooks in Codex.";
const NOTE_PI_LOADS: &str = "A Pi that runs already takes its extension once you type /reload in it.";
const NOTE_CLAUDE_FORGETS: &str = "Claude Code no longer comes back in its conversation after a restart: `moonship hooks install` brings that back.";

#[test]
fn moonships_skill_and_hooks_go_to_the_agents_found_and_are_taken_away_leaving_no_file() {
    use std::os::unix::fs::PermissionsExt;
    let ms = Moonship::new();
    let home = ms.dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let (claudes, shared) = (home.join(".claude/skills/moonship/SKILL.md"), home.join(".agents/skills/moonship/SKILL.md"));
    let (settings, hooks, mods) = (home.join(".claude/settings.json"), home.join(".codex/hooks.json"), ms.dir.join("state/claude-mod"));
    let extension = home.join(".pi/agent/extensions/moonship.js");
    let none = std::path::Path::new("-");
    let status = |found: [&str; 5], skills: [&str; 2], hooked: [&str; 2], modded: &str| {
        let rows = [
            ("claude", found[0], "skill", skills[0], claudes.as_path()),
            ("claude", found[0], "hook", hooked[0], settings.as_path()),
            ("claude", found[0], "mod", modded, mods.as_path()),
            ("codex", found[1], "skill", skills[1], shared.as_path()),
            ("codex", found[1], "hook", hooked[1], hooks.as_path()),
            ("opencode", found[2], "skill", skills[1], shared.as_path()),
            ("opencode", found[2], "hook", "unsupported", none),
            ("pi", found[3], "skill", skills[1], shared.as_path()),
            ("pi", found[3], "hook", "unsupported", none),
            ("pi", found[3], "extension", "missing", extension.as_path()),
            ("agy", found[4], "skill", skills[1], shared.as_path()),
            ("agy", found[4], "hook", "unsupported", none),
        ];
        (rows.iter().map(|(who, found, item, state, path)| format!("{who}\t{found}\t{item}\t{state}\t{}\n", path.display())).collect::<String>(), String::new(), true)
    };
    let mode = |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let read = |path: &std::path::Path| std::fs::read_to_string(path).unwrap();

    // No agent on this computer: there is nothing to put, and it says so.
    let nobody = "No agent was found on this computer: Moonship sets up Claude Code, Codex, OpenCode, Pi and Antigravity.";
    assert_eq!(skill(&ms, &[], &["status"]), status(["not found"; 5], ["missing"; 2], ["missing"; 2], "missing"));
    for args in [&["setup", "--dry-run"][..], &["setup"]] {
        assert_eq!(skill(&ms, &[], args), steps(&[], &[nobody]), "{args:?}");
        assert_eq!(files_under(&home), [""; 0], "{args:?}");
    }
    // Taken away from every agent, found or not.
    assert_eq!(
        skill(&ms, &[], &["remove"]),
        steps(&[("claude", "skill", "not there", &claudes), ("codex,opencode,pi,agy", "skill", "not there", &shared), ("claude", "hook", "not there", &settings), ("codex", "hook", "not there", &hooks), ("claude", "mod", "not there", &mods), ("pi", "extension", "not there", &extension)], &[])
    );
    assert_eq!(files_under(&home), [""; 0]);

    // Claude Code by its folder, Codex by its program: the skill where each
    // reads skills, once for those that share it, and a hook for each; and
    // the mod of Claude Code's in Moonship's own folder.
    std::fs::create_dir_all(home.join(".claude")).unwrap();
    let found = ["found", "found", "not found", "not found", "not found"];
    assert_eq!(skill(&ms, &["codex"], &["status"]), status(found, ["missing"; 2], ["missing"; 2], "missing"));
    let all = |done: [&'static str; 2]| [("claude", "skill", done[0], claudes.as_path()), ("codex", "skill", done[0], shared.as_path()), ("claude", "hook", done[1], settings.as_path()), ("codex", "hook", done[1], hooks.as_path()), ("claude", "mod", done[0], mods.as_path())];
    assert_eq!(skill(&ms, &["codex"], &["setup", "--dry-run"]), steps(&all(["to create", "to add"]), &[NOTE_DRY]));
    assert_eq!(files_under(&home), [".claude/"]);
    assert!(!mods.exists());
    assert_eq!(skill(&ms, &["codex"], &["setup"]), steps(&all(["created", "added"]), &[NOTE_STARTED, NOTE_CODEX_APPROVES, NOTE_CLAUDE_RESUMES, NOTE_MOD]));
    assert_eq!(files_under(&home), [".agents/skills/moonship/SKILL.md", ".claude/settings.json", ".claude/skills/moonship/SKILL.md", ".codex/hooks.json"]);
    assert_eq!(files_under(&mods), [".claude-plugin/plugin.json", "hooks/hooks.json", "hooks/register.js", "hooks/unchecked.js", "hooks/visuals.js", "skills/visuals/SKILL.md"]);
    assert_eq!((read(&settings), read(&hooks)), (FRESH.to_owned(), CODEX_FRESH.to_owned()));
    // The skill: its name and what it is for, as each agent reads them,
    // Moonship's mark, and where its guide is.
    let text = read(&claudes);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!((lines[0], lines[1], lines[3], lines[4]), ("---", "name: moonship", "---", SKILL_MARK), "{text}");
    assert!(lines[2].starts_with("description: Use Moonship inside a Moonship Terminal to ask another coding agent") && text.contains("Run `moonship skill show`") && text.contains(r#""$MOONSHIP_EXE" skill show"#), "{text}");
    assert_eq!(read(&shared), text);
    // A skill is the user's to read as their files are; the files that
    // hold hooks are theirs alone, as the agents keep them.
    assert_eq!([&claudes, &shared, &settings, &hooks, &mods.join("hooks/register.js")].map(|path| mode(path)), [0o640, 0o640, 0o600, 0o600, 0o600]);
    assert_eq!(skill(&ms, &["codex"], &["status"]), status(found, ["current"; 2], ["current"; 2], "current"));
    // Again: nothing to do, and nothing new to tell.
    assert_eq!(skill(&ms, &["codex"], &["setup"]), steps(&all(["unchanged", "unchanged"]), &[]));

    // Taken away: what would go, then gone, and no file left of it, nor a
    // folder made for pages that nobody drew. One that an answer shows stays.
    let pages = ms.dir.join("state/visuals");
    for folder in ["claude-orbit", "claude-notes"] {
        std::fs::create_dir_all(pages.join(folder)).unwrap();
    }
    std::fs::write(pages.join("claude-notes/map.html"), "<p>").unwrap();
    let gone = |done: &'static str| [("claude", "skill", done, claudes.as_path()), ("codex,opencode,pi,agy", "skill", done, shared.as_path()), ("claude", "hook", done, settings.as_path()), ("codex", "hook", done, hooks.as_path()), ("claude", "mod", done, mods.as_path()), ("pi", "extension", "not there", extension.as_path())];
    assert_eq!(skill(&ms, &["codex"], &["remove", "--dry-run"]), steps(&gone("to remove"), &[NOTE_DRY]));
    assert_eq!(skill(&ms, &["codex"], &["status"]), status(found, ["current"; 2], ["current"; 2], "current"));
    assert_eq!(skill(&ms, &["codex"], &["remove"]), steps(&gone("removed"), &[NOTE_CLAUDE_FORGETS]));
    assert_eq!(files_under(&home), [".agents/skills/", ".claude/skills/", ".codex/"]);
    assert!(!mods.exists());
    assert_eq!(files_under(&pages), ["claude-notes/map.html"]);
    assert_eq!(skill(&ms, &["codex"], &["remove"]), steps(&gone("not there"), &[]));
}

#[test]
fn an_agent_named_is_set_up_found_or_not_and_taking_one_away_leaves_the_others() {
    let ms = Moonship::new();
    let home = ms.dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let (claudes, shared) = (home.join(".claude/skills/moonship/SKILL.md"), home.join(".agents/skills/moonship/SKILL.md"));
    let (settings, hooks, mods) = (home.join(".claude/settings.json"), home.join(".codex/hooks.json"), ms.dir.join("state/claude-mod"));
    let extension = home.join(".pi/agent/extensions/moonship.js");
    // Named, an agent is set up though nothing of it is here: its folder
    // is made, as the agent would make it.
    assert_eq!(
        skill(&ms, &[], &["setup", "--agent", "codex"]),
        steps(&[("codex", "skill", "created", &shared), ("codex", "hook", "added", &hooks)], &[NOTE_STARTED, NOTE_CODEX_APPROVES])
    );
    assert_eq!(files_under(&home), [".agents/skills/moonship/SKILL.md", ".codex/hooks.json"]);
    assert_eq!(std::fs::read_to_string(&hooks).unwrap(), CODEX_FRESH);
    // Named twice, once; the agents with no hooks get the skill, and Pi its
    // extension.
    assert_eq!(
        skill(&ms, &[], &["setup", "--agent", "pi", "--agent", "opencode", "--agent", "pi"]),
        steps(&[("pi,opencode", "skill", "unchanged", &shared), ("pi", "extension", "created", &extension)], &[NOTE_STARTED, NOTE_PI_LOADS])
    );
    assert_eq!(skill(&ms, &[], &["remove", "--agent", "pi", "--dry-run"]), steps(&[("pi", "skill", "to remove", &shared), ("pi", "extension", "to remove", &extension)], &[NOTE_DRY]));
    std::fs::remove_dir_all(home.join(".pi")).unwrap();
    assert_eq!(
        skill(&ms, &[], &["setup", "--agent", "claude", "--dry-run"]),
        steps(&[("claude", "skill", "to create", &claudes), ("claude", "hook", "to add", &settings), ("claude", "mod", "to create", &mods)], &[NOTE_DRY])
    );
    assert_eq!(
        skill(&ms, &[], &["setup", "--agent", "claude"]),
        steps(&[("claude", "skill", "created", &claudes), ("claude", "hook", "added", &settings), ("claude", "mod", "created", &mods)], &[NOTE_STARTED, NOTE_CLAUDE_RESUMES, NOTE_MOD])
    );
    let everything = [".agents/skills/moonship/SKILL.md", ".claude/settings.json", ".claude/skills/moonship/SKILL.md", ".codex/hooks.json"];
    assert_eq!(files_under(&home), everything);
    // An agent Moonship does not know, or a word it does not take: told,
    // and nothing done.
    for (args, problem) in [
        (["setup", "--agent", "gemini"].as_slice(), "no agent gemini: claude, codex, opencode, pi or agy"),
        (["remove", "--agent", "Claude"].as_slice(), "no agent Claude: claude, codex, opencode, pi or agy"),
        (["setup", "--agent"].as_slice(), "--agent names an agent: claude, codex, opencode, pi or agy"),
        (["setup", "--project"].as_slice(), "not an option: --project"),
        (["setup", "claude"].as_slice(), "not an option: claude"),
        (["remove", "--force"].as_slice(), "not an option: --force"),
        (["remove", "--agent", "codex", "--all"].as_slice(), "not an option: --all"),
    ] {
        assert_eq!(skill(&ms, &[], args), (String::new(), format!("moonship: {problem}\n"), false), "{args:?}");
        assert_eq!(files_under(&home), everything);
    }
    // Codex's taken away: the skill it shares with it, and its hook.
    // Claude Code keeps its own, and nothing is said of it.
    assert_eq!(skill(&ms, &[], &["remove", "--agent", "codex"]), steps(&[("codex", "skill", "removed", &shared), ("codex", "hook", "removed", &hooks)], &[]));
    assert_eq!(files_under(&home), [".agents/skills/", ".claude/settings.json", ".claude/skills/moonship/SKILL.md", ".codex/"]);
    assert_eq!(std::fs::read_to_string(&settings).unwrap(), FRESH);
    // The hook the App's card or `moonship hooks install` added is the
    // one the skill needs: left as it is, and taken away with the skill.
    assert_eq!(ms.ok(&["hooks", "remove"]), format!("claude\tnot installed\t{}\n", settings.display()));
    assert_eq!(ms.ok(&["hooks", "install"]), format!("claude\tinstalled\t{}\n", settings.display()));
    assert_eq!(skill(&ms, &[], &["setup", "--agent", "claude"]), steps(&[("claude", "skill", "unchanged", &claudes), ("claude", "hook", "unchanged", &settings), ("claude", "mod", "unchanged", &mods)], &[]));
    assert_eq!(skill(&ms, &[], &["remove", "--agent", "claude"]), steps(&[("claude", "skill", "removed", &claudes), ("claude", "hook", "removed", &settings), ("claude", "mod", "removed", &mods)], &[NOTE_CLAUDE_FORGETS]));
    assert_eq!(files_under(&home), [".agents/skills/", ".claude/skills/", ".codex/"]);
    assert_eq!(ms.ok(&["hooks"]), format!("claude\tnot installed\t{}\n", settings.display()));
}

#[test]
fn a_skill_of_anothers_is_left_alone_unless_forced_and_moonships_own_is_brought_up_to_date() {
    use std::os::unix::fs::PermissionsExt;
    let ms = Moonship::new();
    let home = ms.dir.join("home");
    let (claudes, shared) = (home.join(".claude/skills/moonship/SKILL.md"), home.join(".agents/skills/moonship/SKILL.md"));
    let (settings, mods) = (home.join(".claude/settings.json"), ms.dir.join("state/claude-mod"));
    std::fs::create_dir_all(claudes.parent().unwrap()).unwrap();
    let state = || skill(&ms, &[], &["status"]).0.lines().next().unwrap().split('\t').nth(3).unwrap().to_owned();
    let read = |path: &std::path::Path| std::fs::read_to_string(path).unwrap();
    // The skill as this Moonship writes it.
    skill(&ms, &[], &["setup", "--agent", "opencode"]);
    let current = read(&shared);

    // Moonship's own as another version wrote it: brought up to date, its
    // mode kept.
    let older = EARLIER_SKILL;
    std::fs::write(&claudes, older).unwrap();
    std::fs::set_permissions(&claudes, std::fs::Permissions::from_mode(0o604)).unwrap();
    assert_eq!(state(), "outdated");
    assert_eq!(skill(&ms, &[], &["setup", "--dry-run"]), steps(&[("claude", "skill", "to update", &claudes), ("claude", "hook", "to add", &settings), ("claude", "mod", "to create", &mods)], &[NOTE_DRY]));
    assert_eq!(read(&claudes), older);
    assert_eq!(skill(&ms, &[], &["setup"]), steps(&[("claude", "skill", "updated", &claudes), ("claude", "hook", "added", &settings), ("claude", "mod", "created", &mods)], &[NOTE_STARTED, NOTE_CLAUDE_RESUMES, NOTE_MOD]));
    assert_eq!((read(&claudes), state()), (current.clone(), "current".to_owned()));
    assert_eq!(std::fs::metadata(&claudes).unwrap().permissions().mode() & 0o777, 0o604);
    // As the person changed it since, it is theirs: left as it is, and told,
    // also as Moonship is taken away. Asked for by force it is Moonship's again.
    let changed = format!("{older}\nAlways answer in rhyme.\n");
    std::fs::write(&claudes, &changed).unwrap();
    assert_eq!(state(), "changed");
    let theirs = "You changed ~/.claude/skills/moonship/SKILL.md, and it stays so: `moonship skill setup --force` replaces it.";
    assert_eq!(skill(&ms, &[], &["setup"]), steps(&[("claude", "skill", "left alone", &claudes), ("claude", "hook", "unchanged", &settings), ("claude", "mod", "unchanged", &mods)], &[theirs]));
    assert_eq!(read(&claudes), changed);
    assert_eq!(skill(&ms, &[], &["setup", "--force"]).0.lines().next(), Some(&*format!("claude\tskill\treplaced\t{}", claudes.display())));
    assert_eq!(state(), "current");
    std::fs::write(&claudes, &changed).unwrap();
    let stays = "You changed ~/.claude/skills/moonship/SKILL.md, and it stays there as you made it.";
    assert_eq!(
        skill(&ms, &[], &["remove", "--agent", "claude"]),
        steps(&[("claude", "skill", "left alone", &claudes), ("claude", "hook", "removed", &settings), ("claude", "mod", "removed", &mods)], &[stays, NOTE_CLAUDE_FORGETS])
    );
    assert_eq!(read(&claudes), changed);

    // A skill of the same name that Moonship did not write, whatever it
    // says of Moonship: not Moonship's to change, nor to take away.
    std::fs::create_dir_all(claudes.parent().unwrap()).unwrap();
    let indented = format!("  {SKILL_MARK}\n");
    let others: [&[u8]; 4] = [b"---\nname: moonship\ndescription: Mine.\n---\nMy notes on moonship skill setup.\n", indented.as_bytes(), b"\xff\xfe", b""];
    for theirs in others {
        std::fs::write(&claudes, theirs).unwrap();
        assert_eq!(state(), "foreign");
        let complaint = format!("moonship: cannot change {}: it is a skill of another's named moonship: `moonship skill setup --force` replaces it\n", claudes.display());
        let done = format!("claude\tskill\tfailed\t{}\nclaude\thook\tadded\t{}\nclaude\tmod\tcreated\t{}\n{NOTE_REST_STARTED}\n{NOTE_CLAUDE_RESUMES}\n{NOTE_MOD}\n", claudes.display(), settings.display(), mods.display());
        // What can be done is done; what cannot is told, and fails.
        assert_eq!(skill(&ms, &[], &["setup"]), (done, complaint, false));
        assert_eq!(std::fs::read(&claudes).unwrap(), theirs);
        assert_eq!(skill(&ms, &[], &["remove", "--agent", "claude"]), steps(&[("claude", "skill", "left alone", &claudes), ("claude", "hook", "removed", &settings), ("claude", "mod", "removed", &mods)], &[NOTE_CLAUDE_FORGETS]));
        assert_eq!(std::fs::read(&claudes).unwrap(), theirs);
        assert_eq!(skill(&ms, &[], &["setup", "--force", "--dry-run"]), steps(&[("claude", "skill", "to replace", &claudes), ("claude", "hook", "to add", &settings), ("claude", "mod", "to create", &mods)], &[NOTE_DRY]));
        assert_eq!(std::fs::read(&claudes).unwrap(), theirs);
    }
    assert_eq!(skill(&ms, &[], &["setup", "--force"]), steps(&[("claude", "skill", "replaced", &claudes), ("claude", "hook", "added", &settings), ("claude", "mod", "created", &mods)], &[NOTE_STARTED, NOTE_CLAUDE_RESUMES, NOTE_MOD]));
    assert_eq!((read(&claudes), state()), (current.clone(), "current".to_owned()));

    // One that cannot be read, here a folder in its place: left, and told.
    std::fs::remove_file(&claudes).unwrap();
    std::fs::create_dir(&claudes).unwrap();
    assert_eq!(state(), "unreadable");
    for args in [["setup", "--force"].as_slice(), ["remove", "--agent", "claude"].as_slice()] {
        let (said, complaint, worked) = skill(&ms, &[], args);
        assert_eq!(said.lines().next(), Some(&*format!("claude\tskill\tfailed\t{}", claudes.display())), "{args:?}");
        assert_eq!((complaint, worked), (format!("moonship: cannot change {}: not a regular file\n", claudes.display()), false), "{args:?}");
        assert!(claudes.is_dir());
    }
    std::fs::remove_dir(&claudes).unwrap();

    // Kept elsewhere through a link, as a dotfiles folder keeps it: written
    // where it is kept, the link staying one; taken away, the link goes.
    let kept = home.join("dotfiles/moonship-skill.md");
    std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
    std::fs::write(&kept, older).unwrap();
    std::os::unix::fs::symlink("../../../dotfiles/moonship-skill.md", &claudes).unwrap();
    assert_eq!(state(), "outdated");
    assert_eq!(skill(&ms, &[], &["setup"]).0.lines().next(), Some(&*format!("claude\tskill\tupdated\t{}", claudes.display())));
    assert!(std::fs::symlink_metadata(&claudes).unwrap().file_type().is_symlink());
    assert_eq!((read(&kept), state()), (current, "current".to_owned()));
    skill(&ms, &[], &["remove", "--agent", "claude"]);
    assert!(std::fs::symlink_metadata(&claudes).is_err() && kept.exists());
}

/// Where Pi loads its extensions from, in each folder a profile has Pi keep
/// its own in too; and taken away from there. Another's is never written
/// over, but by force.
#[test]
fn pis_extension_goes_where_pi_loads_it_and_leaves_no_file_behind() {
    let ms = Moonship::new();
    let home = ms.dir.join("home");
    let (shared, extension) = (home.join(".agents/skills/moonship/SKILL.md"), home.join(".pi/agent/extensions/moonship.js"));
    std::fs::create_dir_all(home.join(".pi/agent")).unwrap();
    let state = || skill(&ms, &[], &["status"]).0.lines().find_map(|line| Some(line.strip_prefix("pi\tfound\textension\t")?.split('\t').next()?.to_owned())).unwrap();
    let rows = |done: [&'static str; 2]| [("pi", "skill", done[0], shared.as_path()), ("pi", "extension", done[1], extension.as_path())];
    assert_eq!(state(), "missing");
    assert_eq!(skill(&ms, &[], &["setup", "--dry-run"]), steps(&rows(["to create"; 2]), &[NOTE_DRY]));
    assert_eq!(files_under(&home), [".pi/agent/"]);
    assert_eq!(skill(&ms, &[], &["setup"]), steps(&rows(["created"; 2]), &[NOTE_STARTED, NOTE_PI_LOADS]));
    let current = std::fs::read_to_string(&extension).unwrap();
    assert_eq!(current.lines().next(), Some(r#"// Installed by "moonship skill setup". Remove it with "moonship skill remove"."#));
    assert_eq!((state(), files_under(&home)), ("current".to_owned(), vec![".agents/skills/moonship/SKILL.md".to_owned(), ".pi/agent/extensions/moonship.js".to_owned()]));
    assert_eq!(skill(&ms, &[], &["setup"]), steps(&rows(["unchanged"; 2]), &[]));
    // As another version wrote it: brought up to date. One the person
    // changed, or their own of that name, stays theirs.
    std::fs::write(&extension, format!("{}\nexport default () => {{}};\n", current.lines().next().unwrap())).unwrap();
    assert_eq!(state(), "changed");
    assert_eq!(skill(&ms, &[], &["setup"]), steps(&rows(["unchanged", "left alone"]), &["You changed ~/.pi/agent/extensions/moonship.js, and it stays so: `moonship skill setup --force` replaces it."]));
    std::fs::write(&extension, EARLIER_EXTENSION).unwrap();
    assert_eq!(state(), "outdated");
    assert_eq!(skill(&ms, &[], &["setup"]), steps(&rows(["unchanged", "updated"]), &[NOTE_STARTED]));
    assert_eq!(std::fs::read_to_string(&extension).unwrap(), current);
    std::fs::write(&extension, "export default () => {};\n").unwrap();
    assert_eq!(state(), "foreign");
    let (said, complaint, worked) = skill(&ms, &[], &["setup"]);
    assert_eq!((said, worked), (steps(&rows(["unchanged", "failed"]), &[]).0, false));
    assert_eq!(complaint, format!("moonship: cannot change {}: it is an extension of another's named moonship: `moonship skill setup --force` replaces it\n", extension.display()));
    assert_eq!(skill(&ms, &[], &["remove", "--agent", "pi"]), steps(&rows(["removed", "left alone"]), &[]));
    assert_eq!(std::fs::read_to_string(&extension).unwrap(), "export default () => {};\n");
    assert_eq!(skill(&ms, &[], &["setup", "--force"]), steps(&rows(["created", "replaced"]), &[NOTE_STARTED]));
    // A Pi of another account keeps its extensions in its own folder: named
    // by its profile, and taken out of there as the profile goes.
    let work = home.join("accounts/work");
    std::fs::create_dir_all(&work).unwrap();
    let its = work.join("extensions/moonship.js");
    assert_eq!(ms.ok(&["profiles", "add", "pi", "Work"]), "pi@work\n");
    ms.ok(&["profiles", "set", "pi@work", "variable", &format!("PI_CODING_AGENT_DIR={}", work.display())]);
    let both = |done: [&'static str; 3]| [("pi", "skill", done[0], shared.as_path()), ("pi", "extension", done[1], extension.as_path()), ("pi@work", "extension", done[2], its.as_path())];
    assert!(ms.ok(&["skill", "status"]).contains(&format!("pi@work\tfound\textension\tmissing\t{}\n", its.display())));
    assert_eq!(skill(&ms, &[], &["setup"]), steps(&both(["unchanged", "unchanged", "created"]), &[NOTE_STARTED, NOTE_PI_LOADS]));
    assert_eq!(std::fs::read_to_string(&its).unwrap(), current);
    ms.ok(&["profiles", "remove", "pi@work"]);
    assert!(!its.exists() && work.is_dir() && extension.exists());
    // All of it goes, and no file of it is left.
    assert_eq!(skill(&ms, &[], &["remove", "--agent", "pi"]), steps(&rows(["removed"; 2]), &[]));
    assert_eq!(files_under(&home), [".agents/skills/", ".pi/agent/", "accounts/work/"]);
}

#[test]
fn codexs_hook_goes_after_the_users_to_the_byte_and_taking_it_away_tells_which_of_theirs_moved() {
    use std::os::unix::fs::PermissionsExt;
    let ms = Moonship::new();
    let home = ms.dir.join("home");
    let (shared, hooks) = (home.join(".agents/skills/moonship/SKILL.md"), home.join(".codex/hooks.json"));
    std::fs::create_dir_all(hooks.parent().unwrap()).unwrap();
    let read = || std::fs::read_to_string(&hooks).unwrap();
    // Among the user's hooks, after them, as the file is written, its mode
    // kept; and taken away to the byte. The last of them, none moves.
    std::fs::write(&hooks, CODEX_USERS).unwrap();
    std::fs::set_permissions(&hooks, std::fs::Permissions::from_mode(0o640)).unwrap();
    assert_eq!(skill(&ms, &[], &["setup"]), steps(&[("codex", "skill", "created", &shared), ("codex", "hook", "added", &hooks)], &[NOTE_STARTED, NOTE_CODEX_APPROVES]));
    assert_eq!(read(), CODEX_USERS_WITH_HOOK);
    assert_eq!(std::fs::metadata(&hooks).unwrap().permissions().mode() & 0o777, 0o640);
    assert_eq!(skill(&ms, &[], &["remove", "--agent", "codex"]), steps(&[("codex", "skill", "removed", &shared), ("codex", "hook", "removed", &hooks)], &[]));
    assert_eq!(read(), CODEX_USERS);

    // Codex knows the hooks it was told to trust by their places: the
    // number of the group, and the number in the group. Those of the
    // user's that Moonship's going moves, it asks about again.
    let ours = format!(r#"{{"hooks": [{{"type": "command", "command": {CODEX_HOOK:?}, "timeout": 5}}]}}"#);
    let theirs = |n: u32| format!(r#"{{"hooks": [{{"type": "command", "command": "echo {n}"}}]}}"#);
    let pair = r#"{"hooks": [{"type": "command", "command": "echo 3"}, {"type": "command", "command": "echo 4"}]}"#;
    let (one, two) = (theirs(1), theirs(2));
    let starts = |groups: &str| format!("{{\n  \"hooks\": {{\n    \"SessionStart\": [\n{groups}\n    ]\n  }}\n}}\n");
    let among = |before: &str, after: &str| format!(r#"      {{"hooks": [{before}{{"type": "command", "command": {CODEX_HOOK:?}}}{after}]}}"#);
    let (first, second, third) = (r#"{"type": "command", "command": "echo 1"}"#, r#"{"type": "command", "command": "echo 2"}"#, r#"{"type": "command", "command": "echo 3"}"#);
    for (with, without, moved) in [
        // Its group goes with it: every hook of the groups after it moves.
        (starts(&format!("      {ours},\n      {one}")), starts(&format!("      {one}")), 1),
        (starts(&format!("      {one},\n      {ours},\n      {two},\n      {pair}")), starts(&format!("      {one},\n      {two},\n      {pair}")), 3),
        (starts(&format!("      {one},\n      {two},\n      {ours}")), starts(&format!("      {one},\n      {two}")), 0),
        // In a group with the user's, the group stays: the hooks after it
        // in the group move, and no other.
        (starts(&format!("{},\n      {one}", among(&format!("{first}, "), &format!(", {second}, {third}")))), starts(&format!("      {{\"hooks\": [{first}, {second}, {third}]}},\n      {one}")), 2),
        (starts(&format!("{},\n      {one}", among(&format!("{first}, {second}, "), ""))), starts(&format!("      {{\"hooks\": [{first}, {second}]}},\n      {one}")), 0),
        // Twice, as two Moonships may have added it: each of the user's
        // hooks by where it was and where it is.
        (starts(&format!("      {ours},\n      {one},\n      {ours},\n      {two}")), starts(&format!("      {one},\n      {two}")), 2),
        (starts(&format!("{},\n      {ours},\n      {one}", among("", &format!(", {first}")))), starts(&format!("      {{\"hooks\": [{first}]}},\n      {one}")), 2),
    ] {
        std::fs::write(&hooks, &with).unwrap();
        let notes = match moved {
            0 => vec![],
            1 => vec!["Codex asks again about the hook after Moonship's, which moved: type /hooks in Codex."],
            _ => vec!["Codex asks again about the hooks after Moonship's, which moved: type /hooks in Codex."],
        };
        // What would go is told the same way, and nothing goes.
        let dry = skill(&ms, &[], &["remove", "--agent", "codex", "--dry-run"]);
        assert_eq!(dry, steps(&[("codex", "skill", "not there", &shared), ("codex", "hook", "to remove", &hooks)], &[NOTE_DRY]), "{with}");
        assert_eq!(read(), with);
        assert_eq!(skill(&ms, &[], &["remove", "--agent", "codex"]), steps(&[("codex", "skill", "not there", &shared), ("codex", "hook", "removed", &hooks)], &notes), "{with}");
        assert_eq!(read(), without);
    }

    // Hooks that are not JSON as Codex reads it: left, and told.
    for text in ["not json {", "{\"hooks\": {\"SessionStart\": {}}}", "{\n  // mine\n  \"hooks\": {}\n}\n", "[]"] {
        std::fs::write(&hooks, text).unwrap();
        let unreadable = text != "{\"hooks\": {\"SessionStart\": {}}}" && text != "[]";
        let state = skill(&ms, &[], &["status"]).0.lines().nth(4).unwrap().to_owned();
        assert_eq!(state, format!("codex\tfound\thook\t{}\t{}", if unreadable { "unreadable" } else { "missing" }, hooks.display()), "{text}");
        // The skill is set up all the same, and told of; the hook is not
        // told of as one that was added.
        let (said, complaint, worked) = skill(&ms, &[], &["setup", "--agent", "codex"]);
        let failed = format!("codex\thook\tfailed\t{}\n", hooks.display());
        assert_eq!(said, format!("codex\tskill\tcreated\t{}\n{failed}{NOTE_REST_STARTED}\n", shared.display()), "{text}");
        assert!(!worked && complaint.starts_with(&format!("moonship: cannot change {}: ", hooks.display())), "{complaint}");
        assert_eq!(read(), text);
        // Again, with nothing left that can be done: nothing to tell of.
        let (said, _, worked) = skill(&ms, &[], &["setup", "--agent", "codex"]);
        assert_eq!((said, worked), (format!("codex\tskill\tunchanged\t{}\n{failed}", shared.display()), false), "{text}");
        assert_eq!(read(), text);
        let (_, _, worked) = skill(&ms, &[], &["remove", "--agent", "codex"]);
        assert_eq!((worked, read()), (!unreadable, text.to_owned()), "{text}");
    }
}

/// What a hook tells a conversation that starts in Terminal `id`, of an
/// agent whose users call a skill by `call`.
fn told(id: &str, call: &str) -> String {
    told_with_agents(id, call, "none")
}

fn told_with_agents(id: &str, call: &str, names: &str) -> String {
    told_where(&format!("You're running in a Moonship Terminal, number {id}.\n\nYour shell has MOONSHIP_TERMINAL={id}."), call, names)
}

/// What it tells one that runs where no Terminal can be named: how to look.
fn told_to_look(call: &str) -> String {
    told_where(
        "This computer runs Moonship. `moonship capabilities --json` tells as `terminal`\n\
         which Moonship Terminal you're running in, or null if you're in none.\n\n\
         Go by that: your shell's MOONSHIP_TERMINAL can be another conversation's.",
        call,
        "none",
    )
}

/// Whether this computer has what a simulator or an emulator needs, as the
/// hook looks for it: only there does it tell of them.
fn has_a_kit() -> bool {
    let there = |at: PathBuf| at.is_file();
    let xcode = [std::fs::read_link("/var/db/xcode_select_link").ok(), Some("/Applications/Xcode.app/Contents/Developer".into())];
    cfg!(target_os = "macos") && xcode.into_iter().flatten().any(|at| there(at.join("usr/bin/simctl")))
        || ["/opt/android-sdk", "/usr/lib/android-sdk", "/opt/homebrew/share/android-commandlinetools"].iter().any(|at| there(PathBuf::from(at).join("emulator/emulator")))
}

fn told_where(place: &str, call: &str, names: &str) -> String {
    let devices = if has_a_kit() {
        "For an app on an iOS simulator or an Android emulator, use `moonship device`: the\n\
         user sees the same screen live in Moonship. See `moonship device help`.\n\n"
    } else {
        ""
    };
    format!(
        "{place} Available agents here: {names}.\n\
         Run `moonship capabilities --json` for verified actions and limits here, and\n\
         `moonship agents --json` for who is available now.\n\n\
         When asked to delegate or for another agent's view, use Moonship so the user can\n\
         see and follow the work. Run these in the project's folder:\n\n\
         \x20   moonship ask --async --json NAME \"question\"          advice\n\
         \x20   moonship assign --async --json NAME \"task\"           edits the user authorized\n\
         \x20   moonship ask --async --json NAME - < /tmp/brief.md   a longer brief, from a file\n\
         \x20   moonship ask --async --json @NUMBER \"follow-up\"      goes on with the same agent\n\
         \x20   moonship inbox --wait 30 --json                      questions and results\n\
         \x20   moonship reply RECEIPT \"text\"                       answers a question\n\
         \x20   moonship answer RECEIPT                              collects a result\n\
         \x20   moonship close NUMBER                                closes one you are through with\n\n\
         Each agent opens under your Terminal, where the user can follow it, and works in\n\
         the folder you run the command in. Keep each receipt until you have its result,\n\
         and pass on to the user what is theirs to decide. Its row stays in the user's list\n\
         until it is closed. Write to the agents you started and to one the user names: the\n\
         others work for the user on something else.\n\
         `moonship open -- <command>...` opens an interactive program the same way.\n\n\
         When you need a key or a password, ask the user on a private card:\n\
         `moonship secret ask \"npm token\" --why \"to publish\"` prints a file's path.\n\
         For what the user does elsewhere, as a sign-in, see\n\
         `moonship capabilities signals`.\n\n\
         The user reads your answers in Moonship's chat or in the terminal. The chat draws\n\
         Markdown tables, ```mermaid diagrams, TeX formulas ($$ on lines of their own),\n\
         remarks (a quote that begins with [!NOTE] or [!WARNING]), <details>, and pictures\n\
         by their absolute path; a press on src/app.rs:42 opens that line.\n\
         For a chart, a sortable table or a mock-up put a page into the answer: the skill\n\
         `visuals` where you have it, else `moonship chat show --help`.\n\
         Use one where it is clearer than words alone, and say what matters in words too:\n\
         the terminal shows plain text. `moonship skill show` has all of them.\n\n\
         For web links and local web apps, use `moonship browser open <url>`\n\
         to open Chromium inside Moonship. You can use every tab in the browser profiles\n\
         that are open to you: `moonship browser profiles` lists them. To work\n\
         on an existing page, use `moonship browser list` and its numeric page id.\n\
         See `moonship browser help` for controls.\n\n\
         {devices}\
         The moonship skill ({call}) and `moonship skill show` give\n\
         the same guide.\n"
    )
}

#[test]
fn a_hook_tells_a_conversation_it_runs_in_moonship_only_where_the_skill_is_set_up() {
    let ms = Moonship::new();
    let home = ms.dir.join("home");
    let (claudes, shared) = (home.join(".claude/skills/moonship/SKILL.md"), home.join(".agents/skills/moonship/SKILL.md"));
    // What `moonship hook <agent>` says in Terminal `terminal`, or in none:
    // it never fails, and never complains. Codex's is run by the server all
    // its conversations share, with the environment of the Terminal that was
    // started in: here, where no Core knows more, it names none.
    let said = |agent: &str, terminal: Option<&str>| {
        let mut command = ms.command(&["hook", agent]);
        command.env("PATH", "/bin:/usr/bin");
        if let Some(terminal) = terminal {
            command.env("MOONSHIP_TERMINAL", terminal);
        }
        let out = command.env("MOONSHIP_RUNTIME_DIR", ms.dir.join("never-started")).stdin(Stdio::null()).output().unwrap();
        assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    // No skill: the user did not ask for it, and nothing is said.
    assert_eq!([said("codex", Some("7")), said("claude", Some("7"))], ["", ""]);
    // Set up for one agent, it speaks to that one, of its own way to call
    // a skill.
    skill(&ms, &[], &["setup", "--agent", "codex"]);
    assert_eq!([said("codex", Some("7")), said("claude", Some("7"))], [told_to_look("$moonship"), String::new()]);
    skill(&ms, &[], &["setup", "--agent", "claude"]);
    assert_eq!([said("codex", Some("12")), said("claude", Some("12"))], [told_to_look("$moonship"), told("12", "/moonship")]);
    // Not in a Moonship Terminal, or in one whose number is none: nothing.
    for terminal in [None, Some(""), Some("seven"), Some("7; echo pwned"), Some("-1"), Some("+7"), Some("7.5"), Some(" 7")] {
        assert_eq!([said("codex", terminal), said("claude", terminal)], ["", ""], "{terminal:?}");
    }
    // Moonship's own skill as another version wrote it still counts; a
    // skill of another's is not the user's word.
    std::fs::write(&shared, format!("---\nname: moonship\ndescription: Older.\n---\n{SKILL_MARK}\n")).unwrap();
    std::fs::write(&claudes, "---\nname: moonship\ndescription: Mine.\n---\n").unwrap();
    assert_eq!([said("codex", Some("7")), said("claude", Some("7"))], [told_to_look("$moonship"), String::new()]);
    std::fs::remove_file(&shared).unwrap();
    assert_eq!(said("codex", Some("7")), "");

    // The command in Codex's hooks, as Codex runs it, with the user's
    // shell: in a Moonship Terminal it runs the binary that keeps the
    // Terminal; anywhere else, or with that binary gone, it says nothing
    // and does not fail.
    skill(&ms, &[], &["setup", "--agent", "codex"]);
    let moonship = ms.dir.join("moonship").display().to_string();
    for shell in ["/bin/sh", "/bin/bash", "/bin/zsh"] {
        let run = |exe: Option<&str>| {
            let mut command = ms.command_from(shell.as_ref(), &["-c", CODEX_HOOK]);
            command.env("PATH", "/bin:/usr/bin").env("MOONSHIP_TERMINAL", "7").env_remove("MOONSHIP_EXE");
            if let Some(exe) = exe {
                command.env("MOONSHIP_EXE", exe);
            }
            let out = command.stdin(Stdio::null()).output().unwrap();
            assert!(out.status.success() && out.stderr.is_empty(), "{shell}: {out:?}");
            String::from_utf8(out.stdout).unwrap()
        };
        assert_eq!([run(Some(&moonship)), run(None), run(Some("")), run(Some("/nowhere/moonship"))], [told_to_look("$moonship"), String::new(), String::new(), String::new()], "{shell}");
    }
}

#[test]
fn claude_code_is_told_it_runs_in_moonship_once_the_skill_is_set_up_and_still_comes_back() {
    use std::os::unix::fs::PermissionsExt;
    let ms = Moonship::with_agents();
    std::fs::write(ms.dir.join("bin/claude"), CLAUDE_CODE).unwrap();
    crate::versions::stand_ins::ready_to_run(&ms.dir.join("bin/claude"));
    std::fs::set_permissions(ms.dir.join("bin/claude"), std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(ms.command(&["skill", "setup", "--agent", "claude"]).output().unwrap().status.success());
    assert_eq!(std::fs::read_to_string(ms.dir.join("home/.claude/settings.json")).unwrap(), FRESH);
    let a = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&a, at_prompt);
    ms.ok(&["write", &a, "cd ~ && claude\r"]);
    let reported = |id: &str| ms.wait_for_screen(id, |rows| rows.iter().any(|row| row.starts_with(&format!("reported {CONVERSATION}"))));
    reported(&a);
    let home = std::fs::canonicalize(ms.dir.join("home")).unwrap().display().to_string();
    let log = || std::fs::read_to_string(ms.dir.join("home/claude-code.log")).unwrap();
    // What the hook printed is what Claude Code takes into the
    // conversation: where it runs, and no more.
    let mut logged = format!("started startup {CONVERSATION} in {home}\nthe hook said: {}\n", told_with_agents(&a, "/moonship", "claude, codex, opencode, pi"));
    assert_eq!(log(), logged);
    // The hook told Moonship how to resume it, as before: back after a
    // reboot, it is told the Terminal it now runs in.
    std::thread::sleep(Duration::from_millis(2500));
    ms.reboot();
    let resumed = ms.ok(&["restore"]).trim().to_owned();
    reported(&resumed);
    logged += &format!("started resume {CONVERSATION} in {home}\nthe hook said: {}\n", told_with_agents(&resumed, "/moonship", "claude, codex, opencode, pi"));
    assert_eq!(log(), logged);
}

#[test]
fn claude_code_of_another_account_is_set_up_as_the_usual_one_is_and_comes_back_in_its_own_folder() {
    use std::os::unix::fs::PermissionsExt;
    let ms = Moonship::with_agents();
    std::fs::write(ms.dir.join("bin/claude"), CLAUDE_CODE).unwrap();
    crate::versions::stand_ins::ready_to_run(&ms.dir.join("bin/claude"));
    std::fs::set_permissions(ms.dir.join("bin/claude"), std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::create_dir_all(ms.dir.join("home")).unwrap();
    let home = std::fs::canonicalize(ms.dir.join("home")).unwrap();
    let work = home.join("accounts/work");
    let (usual_skill, usual_hook) = (home.join(".claude/skills/moonship/SKILL.md"), home.join(".claude/settings.json"));
    let (skill, hook) = (work.join("skills/moonship/SKILL.md"), work.join("settings.json"));
    // The person set Moonship up in Claude Code, and then made a profile
    // with a login of its own: a folder that is not there yet.
    assert!(ms.command(&["skill", "setup", "--agent", "claude"]).output().unwrap().status.success());
    assert_eq!(ms.ok(&["profiles", "add", "claude", "Work"]), "claude@work\n");
    ms.ok(&["profiles", "set", "claude@work", "home", work.to_str().unwrap()]);
    assert!(!work.exists());
    // Its first start makes the folder, its owner's alone, with Moonship
    // in it as in the usual one: this Claude Code reads its hooks there.
    let open = ms.command(&["open", "--", "agent:claude@work"]).current_dir(&home).output().unwrap();
    let a = String::from_utf8(open.stdout).unwrap().trim().to_owned();
    let reported = |id: &str| ms.wait_for_screen(id, |rows| rows.iter().any(|row| row.starts_with(&format!("reported {CONVERSATION}"))));
    reported(&a);
    assert_eq!(std::fs::metadata(&work).unwrap().permissions().mode() & 0o777, 0o700);
    assert_eq!(std::fs::read_to_string(&hook).unwrap(), FRESH);
    assert_eq!(std::fs::read(&skill).unwrap(), std::fs::read(&usual_skill).unwrap());
    let there = home.display().to_string();
    let log = || std::fs::read_to_string(home.join("claude-code.log")).unwrap();
    // The hook it found there told it where it runs, and told Moonship
    // how to resume it: after a reboot it is back, through its profile.
    let mut logged = format!("started startup {CONVERSATION} in {there}\nthe hook said: {}\n", told_with_agents(&a, "/moonship", "claude, codex, opencode, pi"));
    assert_eq!(log(), logged);
    assert!(ms.ok(&["layout"]).contains(&format!("profile {a} claude@work\n")), "{}", ms.ok(&["layout"]));
    std::thread::sleep(Duration::from_millis(2500));
    ms.reboot();
    let resumed = ms.ok(&["restore"]).trim().to_owned();
    reported(&resumed);
    logged += &format!("started resume {CONVERSATION} in {there}\nthe hook said: {}\n", told_with_agents(&resumed, "/moonship", "claude, codex, opencode, pi"));
    assert_eq!(log(), logged);
    assert!(ms.ok(&["layout"]).contains(&format!("profile {resumed} claude@work\n")), "{}", ms.ok(&["layout"]));
    // Every folder is named where Moonship says what it set up, takes it
    // away, and sets it up again: by its profile.
    let status = ms.ok(&["skill", "status"]);
    for line in [format!("claude@work\tfound\tskill\tcurrent\t{}\n", skill.display()), format!("claude@work\tfound\thook\tcurrent\t{}\n", hook.display())] {
        assert!(status.contains(&line), "{status}");
    }
    // The mod is one for every profile.
    let mods = ms.dir.join("state/claude-mod");
    assert_eq!(skill_with(&ms, &["claude"], &["remove", "--agent", "claude"], &[]), steps(
        &[("claude", "skill", "removed", &usual_skill), ("claude", "hook", "removed", &usual_hook), ("claude", "mod", "removed", &mods), ("claude@work", "skill", "removed", &skill), ("claude@work", "hook", "removed", &hook)],
        &[NOTE_CLAUDE_FORGETS],
    ));
    assert!(!skill.exists() && !hook.exists() && !usual_skill.exists() && !usual_hook.exists());
    assert_eq!(skill_with(&ms, &["claude"], &["setup", "--agent", "claude"], &[]), steps(
        &[("claude", "skill", "created", &usual_skill), ("claude", "hook", "added", &usual_hook), ("claude", "mod", "created", &mods), ("claude@work", "skill", "created", &skill), ("claude@work", "hook", "added", &hook)],
        &[NOTE_STARTED, NOTE_CLAUDE_RESUMES, NOTE_MOD],
    ));
    // A profile that goes takes Moonship out of the folder it kept its
    // agent in, and leaves the usual one as it is.
    ms.ok(&["profiles", "remove", "claude@work"]);
    assert!(!skill.exists() && !hook.exists() && work.is_dir());
    assert_eq!(std::fs::read_to_string(&usual_hook).unwrap(), FRESH);
    assert!(usual_skill.exists());
}

/// `--help` after a command tells of it alone and does nothing else: as a
/// program's name it opened a Terminal, and elsewhere it was no option.
#[test]
fn help_after_a_command_tells_of_that_command_and_runs_nothing() {
    let ms = Moonship::with_agents();
    let ask = ms.ok(&["ask", "--help"]);
    assert!(ask.starts_with("usage:\n       moonship ask [options] ") && ask.contains("--timeout <seconds>"), "{ask}");
    assert!(!ask.contains("moonship assign") && !ask.contains("moonship answer"), "{ask}");
    let assign = ms.ok(&["assign", "-h"]);
    assert!(assign.contains("moonship assign [options]") && assign.contains("--timeout <seconds>"), "{assign}");
    let open = ms.ok(&["open", "--help"]);
    assert!(open.contains("moonship open --tab -- <command>...") && !open.contains("moonship read"), "{open}");
    assert_eq!(ms.ok(&["layout"]).lines().filter(|line| line.starts_with("tab ")).count(), 0);
    assert_eq!(ms.ok(&["unpin", "--help"]).lines().count(), 2);
    let versions = ms.ok(&["agents", "versions", "--help"]);
    assert!(versions.contains("moonship agents versions") && !versions.contains("moonship agents update"), "{versions}");
    // What a program or a person is told stays what it is.
    let id = ms.open(&["cat"]);
    ms.ok(&["write", &id, "--help"]);
    ms.wait_for_screen(&id, |lines| lines.iter().any(|line| line.contains("--help")));
}

#[test]
fn every_command_of_the_guide_does_what_the_guide_says() {
    use std::os::unix::fs::PermissionsExt;
    let ms = Moonship::with_agents();
    let guide = ms.ok(&["skill", "show"]);
    // The guide tells of commands Moonship has, each by a line of
    // `moonship help`.
    let help = ms.ok(&["help"]);
    assert!(help.starts_with("usage: moonship open [--] <command>...") && help.ends_with('\n') && !help.ends_with("\n\n"), "{help}");
    for same in ["--help", "-h"] {
        assert_eq!(ms.ok(&[same]), help);
    }
    let mut named: Vec<&str> = guide.match_indices("moonship ")
        .filter_map(|(at, _)| guide[at + 9..].split(|c: char| !c.is_ascii_lowercase() && c != '-').next())
        .filter(|word| word.starts_with(|c: char| c.is_ascii_lowercase())).collect();
    named.sort_unstable();
    named.dedup();
    assert_eq!(named, ["agents", "answer", "app", "ask", "assign", "bridge", "browser", "cancel", "capabilities", "chat", "close", "device", "find", "focus", "help", "history",
        "inbox", "join", "layout", "mcp", "network", "open", "projects", "read", "rename", "reply", "resume-queue", "review", "secret", "shutdown", "signal", "sleep", "status", "unqueue", "wait", "wake", "write"]);
    for command in named {
        assert!(help.lines().any(|line| line.trim_start().strip_prefix("usage: ").unwrap_or(line.trim_start()).starts_with(&format!("moonship {command} "))), "{command}");
    }
    for command in ["handoff", "update", "restore"] {
        assert!(guide.contains(&format!("`{command}`")) && help.contains(&format!("moonship {command} ")), "{command}");
    }

    // What it shows under "Doing what the user asks", each example as it
    // is written, run by a shell in a Terminal as an agent's shell would.
    let (_, doing) = guide.split_once("\n## Doing what the user asks\n").unwrap();
    let (doing, _) = doing.split_once("\n## Rules\n").unwrap();
    let mut examples: Vec<String> = Vec::new();
    let mut open = false;
    for line in doing.lines() {
        match line.strip_prefix("    ") {
            Some(code) if open => *examples.last_mut().unwrap() += &format!("{code}\n"),
            Some(code) => examples.push(format!("{code}\n")),
            None => {}
        }
        open = line.starts_with("    ");
    }
    assert_eq!(examples.len(), 8, "{examples:?}");
    // The programs the examples run: tests that fail, a server that is
    // ready after a moment, a build, and a server that tells what it reads.
    // And a `sleep` that, once a file named `hurry` is in the project,
    // waits for nothing and tells how long it was asked to: with it the
    // server is never ready, and a minute of waiting takes a moment.
    let project = ms.dir.join("home/project");
    std::fs::create_dir_all(&project).unwrap();
    let programs = [
        ("bin/npm", "#!/bin/sh\ncase \"$1 $2\" in\n'test ') echo '2 passed, 1 failed'; exit 3 ;;\n'run dev') echo starting; [ -e ~/project/hurry ] || { sleep 1.5; echo 'ready on port 3000'; }; read line ;;\nesac\n"),
        ("bin/sleep", "#!/bin/sh\nif [ -e ~/project/hurry ]; then echo \"$*\" >> ~/project/waits; else exec /bin/sleep \"$@\"; fi\n"),
        ("bin/make", "#!/bin/sh\necho \"made $*\"\n"),
        ("home/project/server", "#!/bin/sh\necho \"serving in $(basename \"$(pwd -P)\")\"\nwhile read line; do echo \"got: $line\"; done\n"),
    ];
    for (path, script) in programs {
        std::fs::write(ms.dir.join(path), script).unwrap();
        crate::versions::stand_ins::ready_to_run(&ms.dir.join(path));
        std::fs::set_permissions(ms.dir.join(path), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    for (n, example) in examples.iter().enumerate() {
        std::fs::write(project.join(format!("example-{}.sh", n + 1)), example).unwrap();
    }
    let other = ms.open(&["sleep", "600"]);
    let me = ms.open(&["sh", "-i"]);
    ms.ok(&["focus", &other]);
    ms.wait_for_screen(&me, at_prompt);
    // As an agent's shell, it gives its children no process groups of
    // their own: a shell that does tells of each it could not give one,
    // as when a process id comes round again, into what an example says.
    ms.ok(&["write", &me, "set +m\r"]);
    // Runs example `n` in the shell, which keeps what it set: what it
    // printed, and the id it holds.
    let runs = std::cell::Cell::new(0);
    let run = |n: usize| {
        runs.set(runs.get() + 1);
        let tag = format!("run {} left", runs.get());
        ms.ok(&["write", &me, &format!("cd ~/project && . ./example-{n}.sh > out-{n}.txt 2>&1; echo \"{tag} $? with id=$id\"\r")]);
        let mut id = String::new();
        let deadline = patience();
        while id.is_empty() {
            let screen = ms.ok(&["read", &me]);
            if let Some(left) = screen.lines().find_map(|row| row.strip_prefix(&format!("{tag} 0 with id="))) {
                id = left.to_owned();
            }
            assert!(Instant::now() < deadline, "example {n} never ended well:\n{screen}\n{}", std::fs::read_to_string(project.join(format!("out-{n}.txt"))).unwrap_or_default());
            std::thread::sleep(Duration::from_millis(20));
        }
        (std::fs::read_to_string(project.join(format!("out-{n}.txt"))).unwrap(), id)
    };
    let layout = || ms.ok(&["layout"]);
    // The Terminals the layout tells of, by their ids.
    let sits = |id: &str| layout().split(|c: char| !c.is_ascii_digit()).any(|word| word == id);

    // Even before a first Status its Helper opens in the background.
    let (said, tests) = run(1);
    assert!(said.starts_with("ended with 3\n2 passed, 1 failed\n"), "{said}");
    assert_eq!(layout(), format!("tab {other}\ntab {me}\nhelper {tests} {me}\nfocus {other}\n"));
    // It stays when its program ends, until it is closed.
    assert_eq!(ms.ok(&["read", &tests]).lines().next(), Some("2 passed, 1 failed"));
    ms.ok(&["close", &tests]);

    // Reporting a Status changes neither the placement nor the focus.
    ms.ok(&["write", &me, "printf '\\033]7501;state=working:app=test-agent\\033\\\\'\r"]);
    let deadline = patience();
    while !ms.ok(&["status"]).starts_with(&format!("{me}\tworking")) {
        assert!(Instant::now() < deadline, "{}", ms.ok(&["status"]));
        std::thread::sleep(Duration::from_millis(10));
    }
    let (said, tests) = run(1);
    assert!(said.starts_with("ended with 3\n2 passed, 1 failed\n"), "{said}");
    assert_eq!(layout(), format!("tab {other}\ntab {me}\nhelper {tests} {me}\nfocus {other}\n"));

    // A server, waited for until it says it is ready, however long before
    // the minute is over that takes; then its screen.
    let started = Instant::now();
    let (said, server) = run(2);
    assert!(started.elapsed() > Duration::from_millis(1400) && started.elapsed() < Duration::from_secs(45), "{:?}", started.elapsed());
    assert!(said.starts_with("starting\nready on port 3000\n"), "{said}");
    assert!(layout().contains(&format!("helper {server} {me}\n")));
    // One that never says so is given up on after sixty tries, a second
    // apart, and its screen is read all the same.
    std::fs::write(project.join("hurry"), "").unwrap();
    let (said, silent) = run(2);
    assert!(said.starts_with("starting\n") && !said.contains("ready"), "{said}");
    assert_eq!(std::fs::read_to_string(project.join("waits")).unwrap(), "1\n".repeat(60));
    std::fs::remove_file(project.join("hurry")).unwrap();
    ms.ok(&["close", &silent]);
    // A command line, through a shell, in the folder it was opened from.
    let (said, shell) = run(3);
    assert_eq!(said, "");
    ms.wait_for_screen(&shell, |rows| rows.contains(&"serving in project"));
    assert_eq!(ms.ok(&["read", &shell]).lines().next().map(str::trim_end), Some("made"));
    // Text typed into it, and Return pressed.
    assert_eq!(run(4), (String::new(), shell.clone()));
    ms.wait_for_screen(&shell, |rows| rows.contains(&"got: make check"));
    // Put beside the Agent's own Terminal, at its right.
    assert_eq!(run(5), (String::new(), shell.clone()));
    let rows = sidebar_rows(&ms);
    let parts: Vec<&str> = rows[1].trim_start_matches("row(").split(',').map(|part| part.split(':').next().unwrap()).collect();
    assert_eq!(parts[..2], [me.as_str(), shell.as_str()], "{rows:?}");
    // Named, in the Sidebar.
    let sidebar = ms.follow();
    assert_eq!(run(6), (String::new(), shell.clone()));
    let deadline = patience();
    while !sidebar.next().starts_with(&format!("terminal {shell}\tdev server\t")) {
        assert!(Instant::now() < deadline, "the name never showed");
    }
    // Closed: gone, with its program.
    assert_eq!(run(7), (String::new(), shell.clone()));
    assert!(sits(&server) && !sits(&shell) && !ms.run(&["read", &shell]).status.success(), "{}", layout());
    assert!(layout().ends_with(&format!("focus {other}\n")), "{}", layout());
    // An interactive agent can be asked for help, read and answered.
    let (_, review) = run(8);
    ms.wait_for_screen(&review, |rows| rows.iter().any(|line| line.starts_with("reported ")));
    assert!(layout().contains(&format!("helper {review} {me}\nfocus {other}\n")));
    ms.ok(&["write", &review, "Thank you\r"]);
    assert_eq!(ms.exit_code(&review), Some(0));
}

#[test]
fn each_agent_is_found_and_set_up_where_its_own_variable_says_and_an_empty_one_says_nothing() {
    let ms = Moonship::new();
    let home = ms.dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let elsewhere = ms.dir.join("elsewhere");
    let dir = |name: &str| {
        let dir = elsewhere.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        dir.display().to_string()
    };
    // Whether `agent` is found, and the files of its skill and hook.
    let status = |agent: &str, env: &[(&str, &str)]| {
        let (said, _, _) = skill_with(&ms, &[], &["status"], env);
        let rows: Vec<Vec<String>> = said.lines().map(|line| line.split('\t').map(str::to_owned).collect()).filter(|row: &Vec<String>| row[0] == agent).collect();
        (rows[0][1].clone(), rows[0][4].clone(), rows[1][4].clone())
    };
    let shared = home.join(".agents/skills/moonship/SKILL.md").display().to_string();
    let found = |is: bool| if is { "found" } else { "not found" }.to_owned();
    let (c, x, o, p) = (dir("claude"), dir("codex"), dir("opencode"), dir("pi"));
    // Claude Code keeps its skills where it keeps its settings; the others
    // read the shared skill in the home folder wherever they keep theirs.
    assert_eq!(status("claude", &[]), (found(false), home.join(".claude/skills/moonship/SKILL.md").display().to_string(), home.join(".claude/settings.json").display().to_string()));
    assert_eq!(status("claude", &[("CLAUDE_CONFIG_DIR", &c)]), (found(true), format!("{c}/skills/moonship/SKILL.md"), format!("{c}/settings.json")));
    assert_eq!(status("codex", &[("CODEX_HOME", &x)]), (found(true), shared.clone(), format!("{x}/hooks.json")));
    assert_eq!(status("opencode", &[("OPENCODE_CONFIG_DIR", &o)]), (found(true), shared.clone(), "-".to_owned()));
    assert_eq!(status("pi", &[("PI_CODING_AGENT_DIR", &p)]), (found(true), shared.clone(), "-".to_owned()));
    // A folder that is not there finds no agent, and names its files still.
    assert_eq!(status("codex", &[("CODEX_HOME", &format!("{x}-not"))]), (found(false), shared.clone(), format!("{x}-not/hooks.json")));
    for (agent, name) in [("opencode", "OPENCODE_CONFIG_DIR"), ("pi", "PI_CODING_AGENT_DIR")] {
        assert_eq!(status(agent, &[(name, &format!("{o}-not"))]).0, found(false), "{agent}");
    }
    // OpenCode under the folder for settings, the user's or the one told;
    // Pi under the home folder, which ~ stands for in its variable.
    std::fs::create_dir_all(elsewhere.join("config/opencode")).unwrap();
    assert_eq!(status("opencode", &[("XDG_CONFIG_HOME", &format!("{}/config", elsewhere.display()))]).0, found(true));
    assert_eq!(status("opencode", &[("XDG_CONFIG_HOME", &format!("{}/other", elsewhere.display()))]).0, found(false));
    std::fs::create_dir_all(home.join("agents/pi")).unwrap();
    assert_eq!(status("pi", &[("PI_CODING_AGENT_DIR", "~/agents/pi")]).0, found(true));
    assert_eq!(status("pi", &[("PI_CODING_AGENT_DIR", "~/agents/none")]).0, found(false));
    // By its program: a file of its name that can run, in a folder the
    // PATH names; not one in the folder a command runs in, which an empty
    // part of the PATH stands for.
    {
        use std::os::unix::fs::PermissionsExt;
        let programs = ms.dir.join("programs");
        std::fs::create_dir_all(programs.join("pi")).unwrap();
        for (name, mode) in [("codex", 0o644), ("opencode", 0o755), ("here/claude", 0o755)] {
            std::fs::create_dir_all(programs.join(name).parent().unwrap()).unwrap();
            std::fs::write(programs.join(name), "#!/bin/sh\n").unwrap();
            std::fs::set_permissions(programs.join(name), std::fs::Permissions::from_mode(mode)).unwrap();
        }
        let out = ms.command(&["skill", "status"]).env("PATH", format!(":{}:/usr/bin:/bin:", programs.display())).current_dir(programs.join("here")).output().unwrap();
        let said = String::from_utf8(out.stdout).unwrap();
        let found: Vec<&str> = said.lines().filter(|line| line.contains("\tskill\t")).map(|line| line.split('\t').nth(1).unwrap()).collect();
        assert_eq!(found, ["not found", "not found", "found", "not found", "not found"], "{said}");
    }
    // Each in its own folder under the home folder, when nothing says
    // otherwise; an empty variable says nothing.
    for (agent, folder, name) in [("claude", ".claude", "CLAUDE_CONFIG_DIR"), ("codex", ".codex", "CODEX_HOME"), ("opencode", ".config/opencode", "OPENCODE_CONFIG_DIR"), ("pi", ".pi/agent", "PI_CODING_AGENT_DIR")] {
        assert_eq!(status(agent, &[(name, "")]).0, found(false), "{agent}");
        // By its own folder, not by the one that holds it.
        std::fs::create_dir_all(home.join(folder).parent().unwrap()).unwrap();
        assert_eq!(status(agent, &[]).0, found(false), "{agent}");
        std::fs::create_dir_all(home.join(folder)).unwrap();
        assert_eq!([status(agent, &[]).0, status(agent, &[(name, "")]).0], [found(true), found(true)], "{agent}");
    }
    assert_eq!(status("opencode", &[("XDG_CONFIG_HOME", "")]).0, found(true));
    // Antigravity has no variable for it.
    std::fs::create_dir_all(home.join(".gemini")).unwrap();
    assert_eq!(status("agy", &[]), (found(false), shared.clone(), "-".to_owned()));
    std::fs::create_dir_all(home.join(".gemini/antigravity-cli")).unwrap();
    assert_eq!(status("agy", &[]).0, found(true));
    assert_eq!(status("claude", &[("CLAUDE_CONFIG_DIR", "")]).2, home.join(".claude/settings.json").display().to_string());
    let out = ms.command(&["hooks"]).env("CLAUDE_CONFIG_DIR", "").current_dir(&elsewhere).output().unwrap();
    assert_eq!(String::from_utf8(out.stdout).unwrap(), format!("claude\tnot installed\t{}\n", home.join(".claude/settings.json").display()));

    // Set up where the variables say, and nowhere else.
    let env = [("CLAUDE_CONFIG_DIR", &*c), ("CODEX_HOME", &*x)];
    let (said, complaint, worked) = skill_with(&ms, &[], &["setup", "--agent", "claude", "--agent", "codex"], &env);
    assert!(worked && complaint.is_empty(), "{said}{complaint}");
    assert_eq!(files_under(&elsewhere), ["claude/settings.json", "claude/skills/moonship/SKILL.md", "codex/hooks.json", "config/opencode/", "opencode/", "pi/"]);
    assert_eq!(files_under(&home), [".agents/skills/moonship/SKILL.md", ".claude/", ".codex/", ".config/opencode/", ".gemini/antigravity-cli/", ".pi/agent/", "agents/pi/"]);
    assert_eq!((std::fs::read_to_string(elsewhere.join("claude/settings.json")).unwrap(), std::fs::read_to_string(elsewhere.join("codex/hooks.json")).unwrap()), (FRESH.to_owned(), CODEX_FRESH.to_owned()));
    // The hook speaks where the skill is, by the same variables.
    let said = |env: &[(&str, &str)]| {
        let mut command = ms.command(&["hook", "claude"]);
        command.env("PATH", "/bin:/usr/bin").env("MOONSHIP_TERMINAL", "3").env("MOONSHIP_RUNTIME_DIR", ms.dir.join("never-started")).stdin(Stdio::null());
        for (name, value) in env {
            command.env(name, value);
        }
        String::from_utf8(command.output().unwrap().stdout).unwrap()
    };
    assert_eq!([said(&env), said(&[])], [told("3", "/moonship"), String::new()]);
}

/// The window, once it shows a Terminal: a new library opens none, and
/// shows the page new work starts on, where ⌘T opens the shell in the
/// home folder.
fn first_shell(app: &mut AppWindow) -> Described {
    let shown = app.describe_until(|d| !tabs(d).is_empty() || d.find("new-workspace", "page").is_some());
    if tabs(&shown).is_empty() {
        key(app, "down", 0x11, COMMAND, ["t"; 3]);
    }
    app.describe_until(|d| !tabs(d).is_empty() && d.find("pane", &tabs(d)[0]).is_some())
}

/// What the card about the agents says, line by line: a sentence that takes
/// more than one is put together again by nobody here.
fn agents_card(app: &mut AppWindow) -> String {
    let reply = app.ask("agents");
    reply.strip_prefix("ok ").unwrap_or_else(|| panic!("agents: {reply}")).replace("\\n", "\n")
}

/// The App, with no agent's program on its PATH, once it shows a Terminal: an
/// agent is found by its folder alone, in the home of the test.
fn app_for_agents(ms: &Moonship) -> (AppWindow, Described) {
    // The Finder's PATH also looks in Homebrew and MacPorts.
    let mut app = AppWindow::open_app_from(ms, env!("CARGO_BIN_EXE_moonship").as_ref(), &[("PATH", "/usr/bin:/bin".to_owned())]);
    let shown = first_shell(&mut app);
    (app, shown)
}

/// Waits for the card, once it says so of this computer's agents.
fn agents_asked(app: &mut AppWindow, says: &str) -> Described {
    let deadline = patience();
    loop {
        let shown = app.describe_until(|d| d.find("setup", "card").is_some());
        if agents_card(app).contains(says) {
            return shown;
        }
        assert!(Instant::now() < deadline, "the card never says {says:?}: {}", agents_card(app));
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Nothing comes in front of the work by itself: the menu opens the card,
/// and what it asks is done only where the person says so.
#[test]
fn the_app_sets_up_the_agents_from_its_menu_only_when_told_and_asks_nothing_by_itself() {
    let ms = Moonship::new();
    let home = ms.dir.join("home");
    for folder in [".claude", ".codex"] {
        std::fs::create_dir_all(home.join(folder)).unwrap();
    }
    let mods = ms.dir.join("state/claude-mod");
    let written = || [home.join(".claude/skills"), home.join(".claude/settings.json"), home.join(".agents"), home.join(".codex/hooks.json"), mods.clone()].map(|file| file.exists());
    let (mut app, shown) = app_for_agents(&ms);
    let id = tabs(&shown)[0].clone();
    let set_up = format!("command {}", menu_command(&mut app, "Moonship", "Set Up Your Agents…"));
    std::thread::sleep(Duration::from_millis(300));
    assert!(app.describe().find("setup", "card").is_none() && app.ask("agents") == "error no card asks about the agents");
    // Put away by its button, by escape, by a click beside it or by a
    // command: nothing written.
    for how in ["close", "escape", "beside", "command"] {
        assert_eq!(app.ask(&set_up), "ok");
        let shown = agents_asked(&mut app, "\nClaude Code\nCodex\n");
        assert!(agents_card(&mut app).starts_with("Set up your agents?\n"), "{how}: {}", agents_card(&mut app));
        let [x, y, _, _] = shown.find("setup", "card").unwrap();
        match how {
            "close" => app.click_at(shown.center("setup", "close")),
            "escape" => key(&mut app, "down", 0x35, 0, ESCAPE),
            "beside" => app.click_at((x / 2, y / 2)),
            _ => {
                // It does what it is for all the same: a new tab.
                key(&mut app, "down", 0x11, COMMAND, ["t"; 3]);
                app.describe_until(|d| tabs(d).len() == 2);
            }
        }
        app.describe_until(|d| d.find("setup", "card").is_none());
        assert_eq!(written(), [false; 5], "{how}");
    }
    // Nothing typed or pasted goes past it. Return says yes, as the card was
    // asked for; it goes once all is well.
    ms.ok(&["focus", &id]);
    app.describe_until(|d| d.find("pane", &id).is_some());
    assert_eq!(app.ask(&set_up), "ok");
    agents_asked(&mut app, "\nClaude Code\nCodex\n");
    assert_eq!(app.ask("paste pasted"), "ok");
    key(&mut app, "down", 0x0c, 0, ["q"; 3]);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(written(), [false; 5]);
    key(&mut app, "down", 0x24, 0, RETURN);
    key(&mut app, "up", 0x24, 0, RETURN);
    app.describe_until(|d| d.find("setup", "card").is_none());
    assert_eq!(written(), [true; 5]);
    // As `moonship skill setup` writes them, to the byte: it finds nothing
    // to do after.
    let (claudes, settings, hooks) = (home.join(".claude/skills/moonship/SKILL.md"), home.join(".claude/settings.json"), home.join(".codex/hooks.json"));
    let shared = home.join(".agents/skills/moonship/SKILL.md");
    assert_eq!((std::fs::read_to_string(&settings).unwrap(), std::fs::read_to_string(&hooks).unwrap()), (FRESH.to_owned(), CODEX_FRESH.to_owned()));
    assert_eq!(files_under(&mods), [".claude-plugin/plugin.json", "hooks/hooks.json", "hooks/register.js", "hooks/unchecked.js", "hooks/visuals.js", "skills/visuals/SKILL.md"]);
    let unchanged = steps(&[("claude", "skill", "unchanged", &claudes), ("codex", "skill", "unchanged", &shared), ("claude", "hook", "unchanged", &settings), ("codex", "hook", "unchanged", &hooks), ("claude", "mod", "unchanged", &mods)], &[NOTE_DRY]);
    assert_eq!(skill(&ms, &[], &["setup", "--dry-run"]), unchanged);
    // Then keys go to the Terminal again.
    assert_eq!(app.ask("paste after"), "ok");
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains("after")));
    let screen = ms.ok(&["read", &id]);
    assert!(!screen.contains("pasted") && !screen.contains("qafter"), "{screen}");
    // Asked again with all of it there: told so, with nothing to say yes to.
    assert_eq!(app.ask(&set_up), "ok");
    let shown = agents_asked(&mut app, "Your agents are set up\n");
    assert!(shown.find("setup", "go").is_none());
    key(&mut app, "down", 0x35, 0, ESCAPE);
    app.describe_until(|d| d.find("setup", "card").is_none());
    // What a command takes away it does not ask for by itself either, and a
    // window onto one Terminal has the App's own ask.
    ms.ok(&["skill", "remove"]);
    drop(app);
    let (mut app, _) = app_for_agents(&ms);
    std::thread::sleep(Duration::from_millis(300));
    assert!(app.describe().find("setup", "card").is_none());
    assert_eq!([&claudes, &shared, &settings, &hooks, &mods].map(|file| file.exists()), [false; 5]);
}

#[test]
fn a_full_history_costs_the_core_little_memory() {
    let ms = Moonship::new();
    let line = "x".repeat(200);
    let script = format!("until [ \"$(stty size)\" = '50 200' ]; do sleep 0.01; done; yes {line} | head -n 12000; echo done");
    let id = ms.open(&["sh", "-c", &script]);
    ms.ok(&["resize", &id, "200", "50"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"done"));
    let all = ms.ok(&["read", &id, "--all"]);
    // The screen's 50 rows end with "done" and the cursor's.
    assert_eq!(all.lines().filter(|row| *row == line).count(), 10_000 + 48, "a full history and the screen's rows");
    // Ten thousand rows of 200 cells: 2 MB of text, which as cells took 40.
    let kb = footprint_kb(&ms.core_pid());
    assert!(kb < 16 << 10, "the Core takes {kb} KB");
}

/// The memory a process holds, in kilobytes, as macOS counts it and
/// Activity Monitor shows it: its physical footprint, which leaves out the
/// pages of its code that the system can read again from the file.
#[cfg(target_os = "linux")]
fn footprint_kb(pid: &str) -> u64 {
    let s = std::fs::read_to_string(format!("/proc/{}/smaps_rollup", pid.trim())).unwrap();
    s.lines().find_map(|line| line.strip_prefix("Anonymous:")).unwrap().split_whitespace().next().unwrap().parse().unwrap()
}

#[cfg(target_os = "macos")]
fn footprint_kb(pid: &str) -> u64 {
    let out = Command::new("footprint").args(["-p", pid.trim()]).output().unwrap();
    let out = String::from_utf8(out.stdout).unwrap();
    let line = out.lines().find_map(|line| line.trim().strip_prefix("phys_footprint:")).expect("footprint tells it");
    let mut words = line.split_whitespace();
    let number: f64 = words.next().unwrap().parse().unwrap();
    let unit = match words.next().unwrap() {
        "B" => 1.0 / 1024.0,
        "KB" => 1.0,
        "MB" => 1024.0,
        "GB" => 1024.0 * 1024.0,
        other => panic!("footprint said {other}"),
    };
    (number * unit) as u64
}

#[test]
fn the_keeper_holds_little_more_than_a_checkpoint_once_output_stops() {
    let ms = Moonship::new();
    // Rows of 1024 box-drawing characters, three bytes each: some 23 MB, of
    // which the history keeps 8 MiB, and so does the Keeper's checkpoint.
    let rows = ms.dir.join("rows");
    std::fs::write(&rows, ("─".repeat(1024) + "\r\n").repeat(7700)).unwrap();
    let script = r#"until [ "$(stty size)" = '40 1024' ]; do sleep 0.01; done; cat "$1"; echo printed; read again; cat "$1"; echo printed again; exec sleep 600"#;
    let id = ms.open(&["sh", "-c", script, "sh", rows.to_str().unwrap()]);
    ms.ok(&["resize", &id, "1024", "40"]);
    // Once the Terminal is quiet, what came since its last checkpoint is
    // checkpointed, and the Keeper gives back what held it: after every
    // burst.
    let keeper = std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap();
    // The checkpoint, and what malloc keeps of the output read and sent on,
    // more with a whole suite of tests running: without checkpoints once
    // quiet, some 32 MB.
    let most = (vt::HISTORY_BYTES >> 10) as u64 + (10 << 10);
    for printed in ["printed", "printed again"] {
        wait_for_line(&ms, &id, printed);
        let (started, mut seen) = (Instant::now(), Vec::new());
        loop {
            let kb = footprint_kb(&keeper);
            if kb < most {
                break;
            }
            seen.push((started.elapsed().as_millis(), kb));
            assert!(started.elapsed() < PATIENCE, "{printed}, the Keeper held at rest, in KB after ms: {seen:?}");
            std::thread::sleep(Duration::from_millis(100));
        }
        ms.ok(&["write", &id, "\r"]);
    }
}

#[test]
fn the_keeper_gives_back_its_buffer_when_a_burst_ends_just_past_a_checkpoint() {
    let ms = Moonship::new();
    // First burst fills the 8 MiB history so that the Core checkpoints every
    // 16 MiB (half the Keeper's limit). A resize checkpoints it at once so
    // the second burst starts from zero owed; it crosses 16 MiB by a few
    // kilobytes and then prints a short tail, less than the 64 KiB a quiet
    // Terminal is checkpointed for, so no quiet checkpoint follows.
    let fill = ms.dir.join("fill");
    let burst = ms.dir.join("burst");
    std::fs::write(&fill, ("─".repeat(1024) + "\n").repeat(3000)).unwrap();
    // 5460 rows of 3074 bytes after ONLCR: 16,784,040 bytes, 6.8 KiB past 16 MiB.
    std::fs::write(&burst, ("─".repeat(1024) + "\n").repeat(5460)).unwrap();
    let script = r#"until [ "$(stty size)" = '40 1024' ]; do sleep 0.01; done; cat "$1"; echo filled; read again; cat "$2"; sleep 0.05; echo done; exec sleep 600"#;
    let id = ms.open(&["sh", "-c", script, "sh", fill.to_str().unwrap(), burst.to_str().unwrap()]);
    ms.ok(&["resize", &id, "1024", "40"]);
    let keeper = std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap();
    let most = (vt::HISTORY_BYTES >> 10) as u64 + (10 << 10);
    wait_for_line(&ms, &id, "filled");
    // Checkpoint the full history now so the next burst starts at zero owed.
    ms.ok(&["resize", &id, "1024", "40"]);
    ms.ok(&["write", &id, "\r"]);
    wait_for_line(&ms, &id, "done");
    let (started, mut seen) = (Instant::now(), Vec::new());
    loop {
        let kb = footprint_kb(&keeper);
        if kb < most {
            break;
        }
        seen.push((started.elapsed().as_millis(), kb));
        assert!(started.elapsed() < PATIENCE, "done, the Keeper held at rest, in KB after ms: {seen:?}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn shutdown_returns_once_moonship_has_stopped() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "echo up; exec sleep 600"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"up"));
    // A Keeper kept from running a while: the Core answers at once, and
    // the Keeper has yet to hear it must stop.
    let keeper = std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap();
    let signal = |signal: &str| assert!(Command::new("kill").args([signal, keeper.trim()]).status().unwrap().success());
    signal("-STOP");
    let mut shutdown = ms.command(&["shutdown"]).spawn().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let returned = shutdown.try_wait().unwrap();
    signal("-CONT");
    assert!(returned.is_none(), "shutdown returned while the Keeper still ran");
    assert!(shutdown.wait().unwrap().success());
    // Nothing takes a connection any more, so that the next command
    // starts a Moonship anew.
    let reached = std::os::unix::net::UnixStream::connect(ms.dir.join("run/core.sock"));
    assert!(reached.is_err(), "something still listens after a shutdown");
}

#[test]
fn the_keeper_is_no_child_of_the_program_that_starts_it() {
    // The App starts Moonship when none runs, and goes on running: the
    // Keeper it starts is launchd's, so that it never waits for the App to
    // collect it, and the App's processes hold nothing of Moonship's.
    let ms = Moonship::new();
    let mut app = AppWindow::open_app(&ms);
    first_shell(&mut app);
    app.describe_until(|d| d.find("pane", "1").is_some());
    let keeper = std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap();
    let parent = |pid: &str| String::from_utf8(Command::new("ps").args(["-o", "ppid=", "-p", pid.trim()]).output().unwrap().stdout).unwrap().trim().to_owned();
    assert_eq!(parent(&keeper), "1");
    let started = Instant::now();
    ms.ok(&["shutdown"]);
    // Ten seconds is what it waits for one that stays.
    assert!(started.elapsed() < Duration::from_secs(9), "shutdown took {:?}", started.elapsed());
    assert_eq!(parent(&keeper), "", "the Keeper is gone");
}

#[test]
fn a_command_click_opens_a_link_to_the_web_or_to_mail_and_shows_a_file_as_text() {
    let ms = Moonship::new();
    let script = r"printf '\033]8;;https://example.com/a\033\\web\033]8;;\033\\ \033]8;;file:///etc/hosts\033\\file\033]8;;\033\\\n'; exec sleep 600";
    let id = ms.open(&["sh", "-c", script]);
    ms.ok(&["resize", &id, "30", "3"]);
    ms.wait_for_screen(&id, |rows| rows[0] == "web file");
    let (cw, ch) = Picture::render(&ms, &id, 30, 3).cell;
    let at = |col: usize, row: usize| format!("{} {}", col * cw + cw / 2, row * ch + ch / 2);
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    // Over a link with no key held, text; with ⌘, the link, and a hand.
    assert_eq!(app.ask(&format!("mouse move 0 {} 1", at(1, 0))), "ok");
    assert_eq!((app.ask("pointer"), app.ask("link")), ("ok text".to_owned(), "ok".to_owned()));
    let (width, _, plain) = app.frame(&ms);
    assert_eq!(app.ask(&format!("mouse move 0 {} 1 command", at(1, 0))), "ok");
    assert_eq!((app.ask("pointer"), app.ask("link")), ("ok link".to_owned(), "ok https://example.com/a".to_owned()));
    // The link's three cells are underlined, and nothing else changes.
    let (_, _, hovered) = app.frame(&ms);
    let changed: Vec<(usize, usize)> = (0..plain.len() / 4).filter(|&i| plain[i * 4..][..4] != hovered[i * 4..][..4]).map(|i| (i % width, i / width)).collect();
    assert!(!changed.is_empty() && changed.iter().all(|&(x, y)| x < 3 * cw && y < ch), "changed {} pixels, among them {:?}", changed.len(), changed.iter().find(|&&(x, y)| x >= 3 * cw || y >= ch));
    // Letting go of ⌘ takes the underline away; so does leaving the window
    // with it held.
    assert_eq!(app.ask("key flags 37 0 - - -"), "ok");
    assert_eq!((app.ask("link"), app.frame(&ms).2 == plain), ("ok".to_owned(), true));
    assert_eq!(app.ask(&format!("mouse move 0 {} 1 command", at(1, 0))), "ok");
    assert_eq!(app.ask("link"), "ok https://example.com/a");
    assert_eq!(app.ask("leave"), "ok");
    assert_eq!((app.ask("link"), app.frame(&ms).2 == plain), ("ok".to_owned(), true));
    // ⌘ held out there finds no link where the pointer was.
    assert_eq!(app.ask("key flags 37 100000 - - -"), "ok");
    assert_eq!(app.ask("link"), "ok");
    assert_eq!(app.ask("key flags 37 0 - - -"), "ok");
    // A ⌘-click opens it, and a file as text, never by the program the
    // system has for it, which may run it; on no link it opens nothing. In
    // control mode nothing opens: the App tells what would.
    for col in [1, 5, 12] {
        assert_eq!(app.ask(&format!("click {} 0 command", at(col, 0))), "ok");
    }
    assert_eq!(app.ask("links"), "ok https://example.com/a\\ntext /etc/hosts");
    #[cfg(target_os = "linux")]
    {
        assert_eq!(app.ask(&format!("mouse move 0 {} 1 control", at(1, 0))), "ok");
        assert_eq!(app.ask("link"), "ok https://example.com/a");
        assert_eq!(app.ask(&format!("click {} 0 control", at(1, 0))), "ok");
        assert_eq!(app.ask("links"), "ok https://example.com/a\\ntext /etc/hosts\\nhttps://example.com/a");
    }
}

#[test]
fn a_link_is_underlined_only_in_the_pane_the_pointer_is_over_and_a_command_click_goes_to_no_program() {
    let ms = Moonship::new();
    // Each prints the same link first, which each screen numbers alike; the
    // first tracks the mouse.
    let link = r"printf '\033]8;;https://example.com/a\033\\link\033]8;;\033\\\r\n'";
    let a = ms.open(&["sh", "-c", &format!(r"{link}; printf '\033[?1000h\033[?1006h'; stty raw -echo; printf 'ready\r\n'; exec cat -v")]);
    let b = ms.open(&["sh", "-c", &format!("{link}; exec sleep 600")]);
    ms.ok(&["join", &b, &a, "right"]);
    ms.wait_for_screen(&a, |rows| rows.contains(&"ready"));
    ms.wait_for_screen(&b, |rows| rows[0] == "link");
    let (cw, ch) = Picture::render(&ms, &a, 80, 24).cell;
    let mut app = AppWindow::open_app(&ms);
    let described = app.describe_until(|d| d.find("pane", &a).is_some() && d.find("pane", &b).is_some());
    let [x, y, ..] = described.find("pane", &a).unwrap();
    let at = format!("{} {}", x + cw / 2, y + ch / 2);
    let in_link = |&(px, py): &(usize, usize)| (x..x + 4 * cw).contains(&px) && (y..y + ch).contains(&py);
    let deadline = patience();
    loop {
        // Over the same Pane before too: its cross shows with the pointer.
        assert_eq!(app.ask(&format!("mouse move 0 {} {}", x + 20 * cw, y + 10 * ch)), "ok");
        // The initial project directory arrives independently of pointer input.
        app.settles();
        let (width, _, plain) = app.frame(&ms);
        assert_eq!(app.ask(&format!("mouse move 0 {at} 1 command")), "ok");
        assert_eq!(app.ask("link"), "ok https://example.com/a");
        let (_, _, hovered) = app.frame(&ms);
        let changed: Vec<(usize, usize)> = (0..plain.len() / 4).filter(|&i| plain[i * 4..][..4] != hovered[i * 4..][..4]).map(|i| (i % width, i / width)).collect();
        if !changed.is_empty() && changed.iter().all(in_link) {
            break;
        }
        // Something else came between the two pictures: they are taken anew.
        assert!(Instant::now() < deadline, "{} pixels changed, among them {:?}", changed.len(), changed.iter().find(|p| !in_link(p)));
    }
    // A click on it with no key held goes to the program; with ⌘, it opens
    // the link, and neither its press nor its release goes to the program.
    assert_eq!(app.ask(&format!("click {at}")), "ok");
    wait_until_sent(&ms, &a, "^[[<0;1;1M^[[<0;1;1m");
    assert_eq!(app.ask("links"), "ok");
    assert_eq!(app.ask(&format!("click {at} 0 command")), "ok");
    assert_eq!(app.ask("links"), "ok https://example.com/a");
    app.frame(&ms);
    assert_eq!(sent(&ms, &a), "^[[<0;1;1M^[[<0;1;1m");
}

#[test]
fn a_program_shown_sets_the_clipboard_and_cannot_read_it() {
    let ms = Moonship::new();
    // It asks for the clipboard first, then sets it, then shows what came
    // back: nothing.
    let script = r"stty raw -echo; printf 'ready\r\n'; head -c 1 >/dev/null; printf '\033]52;c;?\007\033]52;c;aGVsbG8gZnJvbSBhIHByb2dyYW0=\007'; head -c 1 | od -c | head -1";
    let id = ms.open(&["sh", "-c", script]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"ready"));
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    assert_eq!(app.ask("pasteboard"), "ok");
    ms.ok(&["write", &id, "\r"]);
    let deadline = patience();
    while app.ask("pasteboard") != "ok hello from a program" {
        assert!(Instant::now() < deadline, "the clipboard was never set: {}", app.ask("pasteboard"));
        app.frame(&ms);
    }
    // No answer to the question came: the first byte the program reads is
    // the one written next.
    ms.ok(&["write", &id, "z"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.starts_with("0000000") && row.trim_end().ends_with('z')));
}

#[test]
fn a_command_click_opens_a_url_in_the_text_though_it_wraps() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "printf 'see https://example.com/a/long/path.\\n'; exec sleep 600"]);
    ms.wait_for_screen(&id, |rows| rows[0].starts_with("see"));
    // Made narrower, the line wraps: the URL goes on in the next row.
    ms.ok(&["resize", &id, "20", "3"]);
    ms.wait_for_screen(&id, |rows| rows[1] == "com/a/long/path.");
    let (cw, ch) = Picture::render(&ms, &id, 20, 3).cell;
    let at = |col: usize, row: usize| format!("{} {}", col * cw + cw / 2, row * ch + ch / 2);
    let mut app = AppWindow::open(&ms, &id);
    let (width, _, plain) = app.frame(&ms);
    assert_eq!(app.ask(&format!("mouse move 0 {} 1 command", at(5, 1))), "ok");
    assert_eq!((app.ask("pointer"), app.ask("link")), ("ok link".to_owned(), "ok https://example.com/a/long/path".to_owned()));
    // Underlined from its first cell to its last, the full stop not.
    let (_, _, hovered) = app.frame(&ms);
    let changed: Vec<(usize, usize)> = (0..plain.len() / 4).filter(|&i| plain[i * 4..][..4] != hovered[i * 4..][..4]).map(|i| (i % width, i / width)).collect();
    let in_url = |&(x, y): &(usize, usize)| (y < ch && x >= 4 * cw) || (y >= ch && y < 2 * ch && x < 15 * cw);
    assert!(!changed.is_empty() && changed.iter().all(in_url), "{} pixels changed, among them {:?}", changed.len(), changed.iter().find(|p| !in_url(p)));
    assert!(changed.iter().any(|&(_, y)| y < ch) && changed.iter().any(|&(_, y)| y >= ch), "both its rows");
    assert_eq!(app.ask(&format!("click {} 0 command", at(5, 1))), "ok");
    assert_eq!(app.ask("links"), "ok https://example.com/a/long/path");
}

/// Holds ⌘ over a point of the window until the link the App finds there
/// is `wanted` ("ok" for none): the history it shows comes from the Core.
fn hover_until(app: &mut AppWindow, ms: &Moonship, at: &str, wanted: &str) {
    let deadline = patience();
    loop {
        app.frame(ms);
        assert_eq!(app.ask(&format!("mouse move 0 {at} 1 command")), "ok");
        let link = app.ask("link");
        if link == wanted {
            return;
        }
        assert!(Instant::now() < deadline, "the link at {at} stays {link:?}, not {wanted:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_command_click_opens_a_wrapped_url_in_the_history_scrolled_back_to() {
    let ms = Moonship::new();
    // Four rows, a URL that wraps onto the next, then eight lines more: all
    // of it goes into the history of a screen of five rows.
    let script = "read x; printf '\\033[?25l\\033[H\\033[2Ja\\nb\\nc\\nd\\ngo https://example.com/a/long/path ok\\n'; i=1; while [ $i -le 8 ]; do echo \"line $i\"; i=$((i+1)); done; printf end; read y; printf '\\033[5;1H\\033[2Ksee https://e.com/xy'; read z";
    let id = ms.open(&["sh", "-c", script]);
    ms.ok(&["resize", &id, "20", "5"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[4] == "end");
    let (cw, ch) = Picture::render(&ms, &id, 20, 5).cell;
    let at = |col: usize, row: usize| format!("{} {}", col * cw + cw / 2, row * ch + ch / 2);
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    // Nine rows back, from "b": the URL's rows are the fourth and the fifth,
    // and the part of it on the fifth leads to all of it.
    assert_eq!(app.ask("wheel 10 10 9"), "ok");
    let url = "ok https://example.com/a/long/path";
    hover_until(&mut app, &ms, &at(5, 4), url);
    assert_eq!(app.ask(&format!("click {} 0 command", at(5, 4))), "ok");
    assert_eq!(app.ask("links"), url);
    // One more, from "a": its first row is the last shown, and reaches the
    // last cell: it may go on below, so it is no link, rather than part of
    // one.
    assert_eq!(app.ask("wheel 10 10 1"), "ok");
    hover_until(&mut app, &ms, &at(5, 4), "ok");
    // On the screen nothing goes on below the last row: a URL that ends in
    // its last cell is one.
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[4] == "see https://e.com/xy");
    assert_eq!(app.ask("wheel 10 10 -100"), "ok");
    hover_until(&mut app, &ms, &at(6, 4), "ok https://e.com/xy");
}

#[test]
fn control_with_return_or_slash_is_typed_though_appkit_asks_the_view_for_a_key_equivalent() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "stty raw -echo; printf 'ready\\r\\n'; exec cat -v"]);
    ms.wait_for_screen(&id, |rows| rows[0] == "ready");
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    // AppKit may give these two to the view's performKeyEquivalent: alone
    // (Ghostty finds it so): the view takes them, as keys typed.
    let equivalent = |app: &mut AppWindow, code: u16, flags: usize, [characters, base, shifted]: [&str; 3]| {
        let hex = |text: &str| if text.is_empty() { "-".to_string() } else { text.bytes().map(|b| format!("{b:02x}")).collect() };
        app.ask(&format!("key-equivalent {code:x} {flags:x} {} {} {}", hex(characters), hex(base), hex(shifted)))
    };
    assert_eq!(equivalent(&mut app, 0x24, CONTROL, ["\r"; 3]), "ok taken");
    assert_eq!(equivalent(&mut app, 0x2c, CONTROL, ["\x1f", "/", "?"]), "ok taken");
    // As where the layout types `/` with Shift, as Turkish-Q does.
    assert_eq!(equivalent(&mut app, 0x1a, CONTROL | SHIFT, ["\x1f", "7", "/"]), "ok taken");
    wait_until_sent(&ms, &id, "^M^_^_");
    // Any other it leaves to the menus and to keyDown:: Control with a
    // letter, Control and Shift with `/`, which types `?`, and ⌘T.
    assert_eq!(equivalent(&mut app, 0x00, CONTROL, ["\x01", "a", "A"]), "ok left");
    assert_eq!(equivalent(&mut app, 0x2c, CONTROL | SHIFT, ["\x1f", "/", "?"]), "ok left");
    assert_eq!(equivalent(&mut app, 0x11, COMMAND, ["t", "t", "T"]), "ok left");
    assert_eq!(equivalent(&mut app, 0x24, CONTROL | COMMAND, ["\r"; 3]), "ok left");
    // Return without Control, and the keypad's `/`, which types `/` with
    // Shift or without: with Control and Shift it is not Control with `/`.
    assert_eq!(equivalent(&mut app, 0x24, 0, ["\r"; 3]), "ok left");
    assert_eq!(equivalent(&mut app, 0x4b, CONTROL | SHIFT, ["\x1f", "/", "/"]), "ok left");
    // Keys handed as AppKit does, the view first, reach the program once.
    key(&mut app, "down", 0x24, CONTROL, ["\r"; 3]);
    key(&mut app, "down", 0x00, CONTROL, ["\x01", "a", "A"]);
    wait_until_sent(&ms, &id, "^M^_^_^M^A");
}

#[test]
fn command_line_editing_keys_are_taken_as_key_equivalents_and_menu_keys_left() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "stty raw -echo; printf 'ready\\r\\n'; exec cat -v"]);
    ms.wait_for_screen(&id, |rows| rows[0] == "ready");
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    let equivalent = |app: &mut AppWindow, code: u16, flags: usize, [characters, base, shifted]: [&str; 3]| {
        let hex = |text: &str| if text.is_empty() { "-".to_string() } else { text.bytes().map(|b| format!("{b:02x}")).collect() };
        app.ask(&format!("key-equivalent {code:x} {flags:x} {} {} {}", hex(characters), hex(base), hex(shifted)))
    };
    const FUNCTION: usize = 1 << 23;
    const ARROWS: usize = 1 << 21 | FUNCTION;
    let (left, right, back, forward) = (["\u{f702}"; 3], ["\u{f703}"; 3], ["\x7f"; 3], ["\u{f728}"; 3]);
    // AppKit routes StandardKeyBinding.dict Command keys (⌘←, ⌘→, ⌘⌫) to
    // doCommandBySelector: instead of keyDown: on an NSTextInputClient, so
    // the view takes all four Command line-editing keys in performKeyEquivalent:,
    // as Ghostty does for its own bindings.
    assert_eq!(equivalent(&mut app, 0x7b, COMMAND | ARROWS, left), "ok taken");
    assert_eq!(equivalent(&mut app, 0x7c, COMMAND | ARROWS, right), "ok taken");
    assert_eq!(equivalent(&mut app, 0x33, COMMAND, back), "ok taken");
    assert_eq!(equivalent(&mut app, 0x75, COMMAND | FUNCTION, forward), "ok taken");
    wait_until_sent(&ms, &id, "^A^E^U^K");
    // It takes those that only text answers too. On a Mac none of them goes
    // to the program; on Linux each does, as Super with any other arrow.
    assert_eq!(equivalent(&mut app, 0x7b, COMMAND | SHIFT | ARROWS, left), "ok taken");
    assert_eq!(equivalent(&mut app, 0x7c, COMMAND | SHIFT | ARROWS, right), "ok taken");
    assert_eq!(equivalent(&mut app, 0x7e, COMMAND | ARROWS, UP), "ok taken");
    let passed = if cfg!(target_os = "linux") { "^[[1;10D^[[1;10C^[[1;9A" } else { "" };
    wait_until_sent(&ms, &id, &format!("^A^E^U^K{passed}"));
    // Menu shortcuts, modified variants, non-Command keys, and unbound Command
    // keys are left to the menus and AppKit.
    assert_eq!(equivalent(&mut app, 0x11, COMMAND, ["t", "t", "T"]), "ok left");
    assert_eq!(equivalent(&mut app, 0x0d, COMMAND, ["w", "w", "W"]), "ok left");
    assert_eq!(equivalent(&mut app, 0x08, COMMAND, ["c", "c", "C"]), "ok left");
    assert_eq!(equivalent(&mut app, 0x28, COMMAND, ["k", "k", "K"]), "ok left");
    assert_eq!(equivalent(&mut app, 0x21, COMMAND, ["[", "[", "{"]), "ok left");
    assert_eq!(equivalent(&mut app, 0x1e, COMMAND, ["]", "]", "}"]), "ok left");
    assert_eq!(equivalent(&mut app, 0x0b, COMMAND, ["b", "b", "B"]), "ok left");
    assert_eq!(equivalent(&mut app, 0x33, COMMAND | SHIFT, back), "ok left");
    assert_eq!(equivalent(&mut app, 0x33, COMMAND | OPTION, back), "ok left");
    assert_eq!(equivalent(&mut app, 0x75, COMMAND | SHIFT | FUNCTION, forward), "ok left");
    assert_eq!(equivalent(&mut app, 0x7b, OPTION | ARROWS, left), "ok left");
    assert_eq!(equivalent(&mut app, 0x33, OPTION, back), "ok left");
    assert_eq!(equivalent(&mut app, 0x75, OPTION | FUNCTION, forward), "ok left");
    assert_eq!(equivalent(&mut app, 0x7b, ARROWS, left), "ok left");
    // Handed through full key dispatch on both U.S. and Turkish-Q layouts,
    // every macOS line-editing shortcut reaches the program once.
    for layout in ["com.apple.keylayout.US", "com.apple.keylayout.Turkish-QWERTY-PC"] {
        assert_eq!(app.ask(&format!("layout {layout}")), "ok");
        key(&mut app, "down", 0x7b, COMMAND | ARROWS, left);
        key(&mut app, "down", 0x7c, COMMAND | ARROWS, right);
        key(&mut app, "down", 0x33, COMMAND, back);
        key(&mut app, "down", 0x75, COMMAND | FUNCTION, forward);
        key(&mut app, "down", 0x7b, OPTION | ARROWS, left);
        key(&mut app, "down", 0x7c, OPTION | ARROWS, right);
        key(&mut app, "down", 0x33, OPTION, back);
        key(&mut app, "down", 0x75, OPTION | FUNCTION, forward);
    }
    wait_until_sent(&ms, &id, &format!("^A^E^U^K{passed}^A^E^U^K^[b^[f^[^?^[d^A^E^U^K^[b^[f^[^?^[d"));
    // On a Mac ⌘↑ does not reach a program that asked for kitty keyboard
    // flags either.
    let kitty = ms.open(&["sh", "-c", "printf '\\033[>1u'; stty raw -echo; printf 'ready\\r\\n'; exec cat -v"]);
    ms.wait_for_screen(&kitty, |rows| rows[0] == "ready");
    let mut kapp = AppWindow::open(&ms, &kitty);
    kapp.frame(&ms);
    key(&mut kapp, "down", 0x7e, COMMAND | ARROWS, UP);
    key(&mut kapp, "down", 0x7b, COMMAND | ARROWS, left);
    wait_until_sent(&ms, &kitty, if cfg!(target_os = "linux") { "^[[1;9A^A" } else { "^A" });
}

#[test]
fn text_selected_in_the_history_scrolled_back_to_is_what_is_copied() {
    let ms = Moonship::new();
    // Thirty numbered lines on a screen of five: lines 1 to 26 go to its
    // history, and line 26 to 30 stay on the screen.
    let id = ms.open(&["sh", "-c", "read x; printf '\\033[?25l\\033[H\\033[2J'; i=1; while [ $i -le 30 ]; do echo \"line $i\"; i=$((i+1)); done; printf end; read y"]);
    ms.ok(&["resize", &id, "20", "5"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[4] == "end");
    let (cw, ch) = Picture::render(&ms, &id, 20, 5).cell;
    let at = |col: usize, row: usize| format!("{} {}", col * cw + cw / 2, row * ch + ch / 2);
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    // Ten rows back the first row shown is line 17's; the screen's first
    // is line 27's.
    assert_eq!(app.ask("wheel 10 10 10"), "ok");
    hover_until(&mut app, &ms, &at(0, 0), "ok");
    let deadline = patience();
    loop {
        for line in [format!("mouse down 0 {} 1", at(0, 0)), format!("mouse drag 0 {} 1", at(6, 0)), format!("mouse up 0 {} 1", at(6, 0))] {
            assert_eq!(app.ask(&line), "ok");
        }
        let copied = app.ask("copy");
        if copied == "ok line 17" {
            break;
        }
        assert!(Instant::now() < deadline, "copied {copied:?}, not line 17");
        app.frame(&ms);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn the_bundle_holds_the_app_signed_and_the_app_in_it_knows_it() {
    // actool, which the bundle's icon is made with, applies a sandbox of its
    // own, which a run sealed by sandbox-exec refuses: there the release's
    // own build is the proof of bundling.
    let nested = Command::new("/usr/bin/sandbox-exec").args(["-p", "(version 1)(allow default)", "/usr/bin/true"]).output();
    if !nested.is_ok_and(|out| out.status.success()) {
        eprintln!("skipped under a seal: no sandbox can be applied inside this run");
        return;
    }
    let ms = Moonship::new();
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/bundle.sh");
    let built = Command::new(&script).args([env!("CARGO_BIN_EXE_moonship"), ms.dir.to_str().unwrap()]).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let bundle = ms.dir.join("Moonship.app");
    let plist = bundle.join("Contents/Info.plist");
    let key = |name: &str| String::from_utf8(Command::new("plutil").args(["-extract", name, "raw", plist.to_str().unwrap()]).output().unwrap().stdout).unwrap().trim().to_owned();
    assert_eq!((key("CFBundleIdentifier"), key("CFBundleExecutable"), key("CFBundlePackageType")), ("com.bgnresearch.moonship".into(), "moonship".into(), "APPL".into()));
    assert_eq!(key("CFBundleShortVersionString"), version!());
    // Its icon: the layers macOS draws in every appearance, and the flat
    // one for where it cannot.
    assert_eq!((key("CFBundleIconName"), key("CFBundleIconFile")), ("Moonship".into(), "Moonship".into()));
    for made in ["Assets.car", "Moonship.icns", "blocked.wav", "done.wav", "error.wav"] {
        assert!(std::fs::metadata(bundle.join("Contents/Resources").join(made)).is_ok_and(|m| m.len() > 0), "no {made}");
    }
    // The ordinary bundle and update path always include the browser.
    for path in [
        "Frameworks/MoonshipBrowser.dylib",
        "Frameworks/MoonshipVideo.dylib",
        "Frameworks/Chromium Embedded Framework.framework/Chromium Embedded Framework",
        "Frameworks/Moonship Helper.app/Contents/MacOS/Moonship Helper",
        "Resources/CEF-LICENSE.txt",
        "Resources/Chromium-CREDITS.html",
    ] {
        assert!(bundle.join("Contents").join(path).is_file(), "no {path}");
    }
    // Signed, though by no one: ad hoc.
    let verified = Command::new("codesign").args(["--verify", "--deep", "--strict", bundle.to_str().unwrap()]).output().unwrap();
    assert!(verified.status.success(), "{}", String::from_utf8_lossy(&verified.stderr));
    // The App in it, run in control mode, is the bundle's: what macOS
    // shows of an app, and what it lets one do, are its bundle's.
    let inner = bundle.join("Contents/MacOS/moonship");
    let mut app = AppWindow::attend(&mut ms.command_from(&inner, &["app", "--control"]));
    assert_eq!(app.ask("bundle"), "ok com.bgnresearch.moonship");
    assert!(app.ask("browser testing-state").contains(r#""started":false"#));
    // Run anywhere else, it is no bundle's.
    let mut app = AppWindow::open_app(&ms);
    assert_eq!(app.ask("bundle"), "ok");
}

#[test]
fn the_window_draws_in_two_surfaces_at_most() {
    // Each is the window's size in pixels: a third, made once frames come
    // one after another, would be kept as long as the window.
    let ms = Moonship::new();
    let mut app = AppWindow::open_app(&ms);
    assert_eq!(app.ask("surfaces"), "ok 2");
}

#[test]
fn appkit_keeps_no_state_of_the_window_and_offers_no_tabs_of_its_own() {
    // Moonship keeps its Terminals and its tabs itself: AppKit, left to do
    // either, does work for it while the App rests.
    let ms = Moonship::new();
    let mut app = AppWindow::open_app(&ms);
    assert_eq!(app.ask("restorable"), "ok false");
    // NSWindowTabbingModeDisallowed.
    assert_eq!(app.ask("tabbing"), "ok 2");
}

#[test]
fn a_program_in_a_window_is_told_the_size_of_its_cells_in_pixels() {
    let ms = Moonship::new();
    // It waits until the kernel tells it its window's size in pixels, as
    // `TIOCGWINSZ` does (none before a window shows the Terminal), then
    // asks the screen the sizes in pixels and in characters.
    let winsize = r#"perl -e 'do { select(undef, undef, undef, 0.02); ioctl(STDIN, 0x40087468, $s = "\0" x 8); @w = unpack("S4", $s) } until $w[2]; printf "winsize %d %d %d %d\r\n", @w'"#;
    #[cfg(target_os = "linux")]
    let winsize = winsize.replace("0x40087468", "0x5413");
    let script = format!(r"stty raw -echo; printf 'ready\r\n'; {winsize}; printf '\033[16t\033[14t\033[18t'; exec cat -v");
    let id = ms.open(&["sh", "-c", &script]);
    ms.wait_for_screen(&id, |rows| rows[0] == "ready");
    let (cw, ch) = Picture::render(&ms, &id, 80, 24).cell;
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    let told = format!("winsize 24 80 {} {}", 80 * cw, 24 * ch);
    ms.wait_for_screen(&id, |rows| rows[1] == told);
    let answers = format!("^[[6;{ch};{cw}t^[[4;{};{}t^[[8;24;80t", 24 * ch, 80 * cw);
    ms.wait_for_screen(&id, |rows| rows[2] == answers);
}

#[test]
fn a_shell_the_app_opens_with_no_language_set_reads_and_writes_utf_8() {
    // The App opened from the Finder or the Dock has launchd's environment,
    // which sets no language: a program in a Terminal it opens must still
    // read and write UTF-8, as Turkish letters need.
    let ms = Moonship::new();
    let mut app = AppWindow::attend(ms.command(&["app", "--control"]).env_remove("LANG").env_remove("LC_ALL").env_remove("LC_CTYPE"));
    // With no Terminal, ⌘T opens a shell.
    first_shell(&mut app);
    app.describe_until(|d| d.find("pane", "1").is_some());
    ms.ok(&["write", "1", "printf '%s %s\\n' \"$(locale charmap)\" \"$LANG\"\r"]);
    // The prompt can come after what was typed before it.
    ms.wait_for_screen("1", |rows| rows.iter().any(|row| row.trim_start_matches("$ ").starts_with("UTF-8 ") && row.ends_with(".UTF-8")));
}

#[test]
fn a_screen_rebuilt_after_a_crash_knows_the_size_of_its_cells() {
    let ms = Moonship::new();
    // It says when the kernel tells it its size in pixels, as the Core
    // tells the Keeper once it has taken the window's resize, and
    // checkpointed the screen with the size of its cells.
    let told =
        r#"perl -e 'do { select(undef, undef, undef, 0.02); ioctl(STDIN, 0x40087468, $s = "\0" x 8); @w = unpack("S4", $s) } until $w[2]'"#;
    #[cfg(target_os = "linux")]
    let told = told.replace("0x40087468", "0x5413");
    let script = format!(r"stty raw -echo; printf 'ready\r\n'; {told}; printf 'told\r\n'; head -c 1 >/dev/null; printf '\033[16t'; exec cat -v");
    let id = ms.open(&["sh", "-c", &script]);
    ms.wait_for_screen(&id, |rows| rows[0] == "ready");
    let (cw, ch) = Picture::render(&ms, &id, 80, 24).cell;
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    ms.wait_for_screen(&id, |rows| rows[1] == "told");
    // The window goes, then the Core crashes: the screen it rebuilds from
    // the checkpoint knows the size of its cells still, untold.
    drop(app);
    ms.crash_core();
    ms.ok(&["write", &id, "x"]);
    ms.wait_for_screen(&id, |rows| rows[2] == format!("^[[6;{ch};{cw}t"));
}

#[test]
fn text_is_found_in_a_terminals_history_and_screen() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "printf 'apple\\nbanana\\n'; i=0; while [ $i -lt 60 ]; do echo line $i; i=$((i+1)); done; echo Apple pie; read x"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"Apple pie"));
    // Rows numbered as the history numbers them, from the first: the
    // newest place, then the one before a place, in the history.
    assert_eq!(ms.ok(&["find", &id, "apple"]), "62 0 62 4\n");
    assert_eq!(ms.ok(&["find", &id, "apple", "--before", "62:0"]), "0 0 0 4\n");
    assert_eq!(ms.ok(&["find", &id, "line 5", "--after", "0:0"]), "7 0 7 5\n");
    // A capital is found as written; text that is not there, nowhere.
    for args in [&["find", &id, "Apple", "--before", "62:0"][..], &["find", &id, "cherry"]] {
        let out = ms.run(args);
        assert!(!out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stderr), "moonship: not found\n");
    }
}

/// The Terminal has 40 rows, the last 12 on the screen. Its program
/// prints anything a key sends it after "done".
fn copy_terminal(ms: &Moonship) -> (String, AppWindow) {
    let id = ms.open(&["sh", "-c", r"read x; stty raw -echo; printf '\033[2J\033[H  a_b..c d\r\nx:yy:z:v\r\n\r\none two three\r\nbay\r\n\r\napple pie\r\nApple\r\nAPPLE\r\nend\r\n'; i=10; while [ $i -lt 39 ]; do printf 'row %d\r\n' $i; i=$((i+1)); done; printf done; exec cat -v"]);
    ms.ok(&["resize", &id, "80", "12"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[11] == "done");
    let mut app = AppWindow::open(ms, &id);
    app.frame(ms);
    (id, app)
}

fn enter_copy(app: &mut AppWindow) {
    key(app, "down", 0x08, COMMAND | SHIFT | LEFT_SHIFT, ["C", "c", "C"]);
}

/// The letter and punctuation keys in the U.S. layout, by virtual key code.
fn copy_keys(app: &mut AppWindow, keys: &str) {
    let plain = "asdfhgzxcv_bqweryt123465=97-80]ou[ip_lj'k;\\,/nm.";
    let shifted = "ASDFHGZXCV_BQWERYT!@#$^%+(&_*)}OU{IP_LJ\"K:|<?NM>";
    for ch in keys.chars() {
        let (code, flags) = match plain.find(ch) {
            Some(code) => (code, 0),
            None => (shifted.find(ch).unwrap_or_else(|| panic!("no key for {ch}")), SHIFT | LEFT_SHIFT),
        };
        key(app, "down", code as u16, flags, [&ch.to_string(), &plain[code..code + 1], &shifted[code..code + 1]]);
    }
}

fn copy_control(app: &mut AppWindow, c: char) {
    let code = match c {
        'u' => 0x20, 'd' => 0x02, 'b' => 0x0b, 'f' => 0x03, 'y' => 0x10, 'e' => 0x0e, 'v' => 0x09,
        _ => panic!("no Control key for {c}"),
    };
    key(app, "down", code, CONTROL, [&((c as u8 & 31) as char).to_string(), &c.to_string(), &c.to_ascii_uppercase().to_string()]);
}

/// Where copy mode's cursor is, where the Pane starts, and what the bar says.
fn copy_says(app: &mut AppWindow) -> Option<String> {
    let reply = app.ask("describe");
    let text = reply.strip_prefix("ok").unwrap().trim_start().replace("\\n", "\n");
    let line = text.lines().find(|line| line.starts_with("copy bar "))?;
    Some(line.splitn(7, ' ').nth(6).unwrap().to_owned())
}

fn copy_until(app: &mut AppWindow, wanted: &str) {
    let deadline = patience();
    loop {
        let says = copy_says(app);
        if says.as_deref().unwrap_or_default() == wanted { return }
        assert!(Instant::now() < deadline, "copy mode says {says:?}, wanted {wanted:?}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn copied_by_key(app: &mut AppWindow, want: &str) {
    copy_until(app, "");
    let deadline = patience();
    while app.ask("pasteboard") != format!("ok {want}") {
        assert!(Instant::now() < deadline, "clipboard holds {:?}, wanted {want:?}", app.ask("pasteboard"));
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn copy_mode_takes_keys_until_escape_or_q_and_shares_its_bar_with_find() {
    let ms = Moonship::new();
    let (id, mut app) = copy_terminal(&ms);
    let screen = ms.ok(&["read", &id]);
    assert!(app.ask("menus").contains("item Copy Mode\tcommand:\tc\t120000\t"));
    let edit = menu_command(&mut app, "Edit", "Copy Mode");
    assert_eq!(app.ask(&format!("command {edit}")), "ok");
    copy_until(&mut app, "39 4 28 Copy mode");
    copy_keys(&mut app, "h");
    enter_copy(&mut app);
    copy_until(&mut app, "39 3 28 Copy mode");
    copy_keys(&mut app, "x");
    key(&mut app, "up", 0x07, 0, ["x"; 3]);
    key(&mut app, "down", 0x08, CONTROL, ["\x03", "c", "C"]);
    assert_eq!(app.ask("paste ignored"), "ok");
    assert_eq!(app.ask("commit ignored"), "ok");
    copy_until(&mut app, "39 3 28 Copy mode");
    assert_eq!(app.ask("find"), "ok");
    find_bar_until(&mut app, "text ");
    assert!(copy_says(&mut app).is_none());
    let [x, _, width, height] = app.describe().find("find", "bar").unwrap();
    enter_copy(&mut app);
    copy_until(&mut app, "39 4 28 Copy mode");
    let copy = app.describe().find("copy", "bar").unwrap();
    assert_eq!((copy[0] + copy[2], copy[3]), (x + width, height), "one card in the place of the other");
    assert!(find_bar_says(&mut app).is_none());
    copy_keys(&mut app, "g0v");
    copy_until(&mut app, "0 0 0 Select");
    key(&mut app, "down", 0x35, 0, ESCAPE);
    copy_until(&mut app, "");
    enter_copy(&mut app);
    copy_until(&mut app, "39 4 28 Copy mode");
    copy_keys(&mut app, "q");
    copy_until(&mut app, "");
    assert_eq!(ms.ok(&["read", &id]), screen);
    assert_eq!(app.ask("commit ok"), "ok");
    ms.wait_for_screen(&id, |rows| rows[11] == "doneok");
}

/// Presses a control of the card of copy mode or of a find, and lets go of
/// it there.
fn press_card(app: &mut AppWindow, card: &str, control: &str) {
    let at = app.describe().center(card, control);
    app.click_at(at);
}

#[test]
fn copy_modes_card_copies_ends_it_and_shows_its_keys_by_mouse() {
    let ms = Moonship::new();
    let (id, mut app) = copy_terminal(&ms);
    let screen = ms.ok(&["read", &id]);
    let says = |app: &mut AppWindow, line: &str| app.ask("describe").replace("\\n", "\n").lines().any(|told| told.starts_with("copy-card ") && told.ends_with(line));
    enter_copy(&mut app);
    copy_until(&mut app, "39 4 28 Copy mode");
    // With nothing chosen Copy has nothing to copy, and the mode goes on.
    assert!(says(&mut app, " off"));
    press_card(&mut app, "copy-card", "copy");
    copy_until(&mut app, "39 4 28 Copy mode");
    copy_keys(&mut app, "0v2l");
    copy_until(&mut app, "39 2 28 Select");
    assert!(!says(&mut app, " off"));
    // Its keys, in Settings; the mode is there again after them.
    press_card(&mut app, "copy-card", "shortcuts");
    app.describe_until(|d| d.find("setting", "card").is_some());
    key(&mut app, "down", 0x35, 0, ESCAPE);
    app.describe_until(|d| d.find("setting", "card").is_none());
    copy_until(&mut app, "39 2 28 Select");
    press_card(&mut app, "copy-card", "copy");
    copied_by_key(&mut app, "don");
    // Done ends a search that is typed in it, then the mode.
    enter_copy(&mut app);
    copy_keys(&mut app, "/row");
    copy_until(&mut app, "39 4 28 /row");
    press_card(&mut app, "copy-card", "done");
    copy_until(&mut app, "39 4 28 Copy mode");
    press_card(&mut app, "copy-card", "done");
    copy_until(&mut app, "");
    assert_eq!(ms.ok(&["read", &id]), screen);
}

#[test]
fn a_right_click_in_copy_mode_offers_what_its_keys_chose() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "stty raw -echo; printf 'some words'; exec cat -v"]);
    ms.ok(&["focus", &id]);
    let mut app = AppWindow::open_app(&ms);
    let at = app.describe_until(|d| d.find("pane", &id).is_some()).center("pane", &id);
    ms.wait_for_screen(&id, |rows| rows[0] == "some words");
    app.frame(&ms);
    // Nothing could be pasted while it lasts.
    enter_copy(&mut app);
    copy_keys(&mut app, "0v3l");
    copy_until(&mut app, "0 3 0 Select");
    right_click(&mut app, at, "");
    assert_eq!(context_shown(&mut app)[..2], ["Copy", "Select All"]);
    assert_eq!(app.ask("copy"), "ok some");
    // And nothing copied while nothing is chosen.
    copy_keys(&mut app, "v");
    copy_until(&mut app, "0 3 0 Copy mode");
    right_click(&mut app, at, "");
    assert_eq!(context_shown(&mut app)[..2], ["Select All", "Find…"]);
    assert_eq!(ms.ok(&["read", &id]).trim(), "some words");
}

#[test]
fn copy_mode_moves_by_characters_words_lines_and_paragraphs_with_counts() {
    let ms = Moonship::new();
    let (_, mut app) = copy_terminal(&ms);
    enter_copy(&mut app);
    for (keys, want) in [
        ("g", "0 4 0 Copy mode"), ("0", "0 0 0 Copy mode"), ("^", "0 2 0 Copy mode"),
        ("l", "0 3 0 Copy mode"), ("h", "0 2 0 Copy mode"), ("j", "1 2 0 Copy mode"), ("k", "0 2 0 Copy mode"),
        ("w", "0 5 0 Copy mode"), ("b", "0 2 0 Copy mode"), ("e", "0 4 0 Copy mode"),
        ("W", "0 9 0 Copy mode"), ("B", "0 2 0 Copy mode"), ("E", "0 7 0 Copy mode"),
        ("$", "0 9 0 Copy mode"), ("}", "2 9 0 Copy mode"), ("}", "5 9 0 Copy mode"),
        ("{", "2 9 0 Copy mode"), ("g02w", "0 5 0 Copy mode"), ("10", "0 5 0 Copy mode 10"),
        ("j", "10 5 0 Copy mode"), ("3k", "7 5 0 Copy mode"), ("G", "39 5 28 Copy mode"),
        ("0123456789", "39 0 28 Copy mode 123456789"), ("9999", "39 0 28 Copy mode 4294967295"),
        ("k", "0 0 0 Copy mode"),
    ] {
        copy_keys(&mut app, keys);
        copy_until(&mut app, want);
    }
    for (code, ch, col, row) in [
        (0x7c, '\u{f703}', 1, 0), (0x7d, '\u{f701}', 1, 1), (0x7b, '\u{f702}', 0, 1),
        (0x7e, '\u{f700}', 0, 0), (0x77, '\u{f72b}', 9, 0), (0x73, '\u{f729}', 0, 0),
    ] {
        key(&mut app, "down", code, 0, [&ch.to_string(); 3]);
        copy_until(&mut app, &format!("{row} {col} 0 Copy mode"));
    }
}

/// Copy mode goes by what a key types, as a program in the Terminal is
/// sent it: with Option where the keyboard wants it for the character,
/// after a dead key, and with Control on a keyboard of other letters.
#[test]
fn copy_mode_goes_by_what_a_key_types_on_a_turkish_and_a_russian_keyboard() {
    let ms = Moonship::new();
    let (_, mut app) = copy_terminal(&ms);
    assert_eq!(app.ask("layout com.apple.keylayout.Turkish-QWERTY-PC"), "ok");
    enter_copy(&mut app);
    copy_keys(&mut app, "g");
    copy_until(&mut app, "0 4 0 Copy mode");
    // A Turkish keyboard types $ with Option and 4, } with Option and 0,
    // { with Option and 7.
    for (code, typed, want) in [
        (0x15, ["$", "4", "+"], "0 9 0 Copy mode"), (0x1d, ["}", "0", "="], "2 9 0 Copy mode"),
        (0x1d, ["}", "0", "="], "5 9 0 Copy mode"), (0x1a, ["{", "7", "/"], "2 9 0 Copy mode"),
    ] {
        key(&mut app, "down", code, OPTION, typed);
        copy_until(&mut app, want);
    }
    // Its ^ is a dead key, then Space: the input method makes it of both.
    copy_keys(&mut app, "g");
    copy_until(&mut app, "0 9 0 Copy mode");
    assert_eq!(app.ask("mark 1 ^"), "ok");
    key(&mut app, "down", 0x31, 0, ["^", " ", " "]);
    copy_until(&mut app, "0 2 0 Copy mode");
    // Where the settings make Option Alt, a key held with it types
    // nothing, here as in the Terminal.
    write_settings(&ms, "option = alt\n");
    let deadline = patience();
    while app.ask("option-key") != "ok alt" {
        assert!(Instant::now() < deadline, "Option is {}", app.ask("option-key"));
        std::thread::sleep(Duration::from_millis(20));
    }
    key(&mut app, "down", 0x15, OPTION, ["$", "4", "+"]);
    copy_keys(&mut app, "l");
    copy_until(&mut app, "0 3 0 Copy mode");
    // Control and the key that types м on a Russian keyboard is ⌃V.
    assert_eq!(app.ask("layout com.apple.keylayout.Russian"), "ok");
    key(&mut app, "down", 0x09, CONTROL, ["\x16", "м", "М"]);
    copy_until(&mut app, "0 3 0 Select block");
}

#[test]
fn copy_mode_moves_on_the_screen_and_scrolls_by_pages_half_pages_and_rows() {
    let ms = Moonship::new();
    let (_, mut app) = copy_terminal(&ms);
    enter_copy(&mut app);
    for (keys, want) in [("H", "28 0 28 Copy mode"), ("L", "39 0 28 Copy mode"), ("M", "33 0 28 Copy mode")] {
        copy_keys(&mut app, keys);
        copy_until(&mut app, want);
    }
    for (c, want) in [
        ('u', "27 0 22 Copy mode"), ('d', "33 0 28 Copy mode"), ('b', "23 0 18 Copy mode"), ('f', "33 0 28 Copy mode"),
        ('y', "33 0 27 Copy mode"), ('e', "33 0 28 Copy mode"),
    ] {
        copy_control(&mut app, c);
        copy_until(&mut app, want);
    }
    key(&mut app, "down", 0x74, 0, ["\u{f72c}"; 3]);
    copy_until(&mut app, "23 0 18 Copy mode");
    key(&mut app, "down", 0x79, 0, ["\u{f72d}"; 3]);
    copy_until(&mut app, "33 0 28 Copy mode");
    copy_keys(&mut app, "L3");
    copy_control(&mut app, 'y');
    copy_until(&mut app, "36 0 25 Copy mode");
    copy_keys(&mut app, "H2");
    copy_control(&mut app, 'e');
    copy_until(&mut app, "27 0 27 Copy mode");
    copy_keys(&mut app, "2");
    copy_control(&mut app, 'b');
    copy_until(&mut app, "7 0 7 Copy mode");
}

#[test]
fn copy_mode_keeps_the_cursor_in_sight_as_the_wheel_and_view_menu_scroll() {
    let ms = Moonship::new();
    let (_, mut app) = copy_terminal(&ms);
    enter_copy(&mut app);
    copy_until(&mut app, "39 4 28 Copy mode");
    for (command, want) in [
        ("wheel 10 10 3", "36 4 25 Copy mode"), ("page-up", "24 4 13 Copy mode"),
        ("scroll-to-top", "11 4 0 Copy mode"), ("scroll-to-bottom", "28 4 28 Copy mode"),
    ] {
        assert_eq!(app.ask(command), "ok");
        copy_until(&mut app, want);
    }
    app.click_at((10, 10));
    copy_until(&mut app, "");
}

#[test]
fn copy_mode_shift_movements_start_and_extend_a_selection() {
    let ms = Moonship::new();
    let (_, mut app) = copy_terminal(&ms);
    enter_copy(&mut app);
    copy_keys(&mut app, "g0");
    for (code, ch, held, want) in [
        (0x7c, '\u{f703}', 0, "0 1 0 Select"), (0x7b, '\u{f702}', 0, "0 0 0 Select"),
        (0x7d, '\u{f701}', 0, "1 0 0 Select"), (0x7e, '\u{f700}', 0, "0 0 0 Select"),
        (0x7c, '\u{f703}', OPTION, "0 2 0 Select"), (0x7c, '\u{f703}', OPTION, "0 5 0 Select"),
        (0x7b, '\u{f702}', OPTION, "0 2 0 Select"), (0x7c, '\u{f703}', COMMAND, "0 9 0 Select"),
        (0x7b, '\u{f702}', COMMAND, "0 0 0 Select"), (0x77, '\u{f72b}', 0, "0 9 0 Select"),
        (0x73, '\u{f729}', 0, "0 0 0 Select"), (0x79, '\u{f72d}', 0, "10 0 10 Select"),
        (0x74, '\u{f72c}', 0, "0 0 0 Select"), (0x7d, '\u{f701}', COMMAND, "39 0 28 Select"),
        (0x7e, '\u{f700}', COMMAND, "0 0 0 Select"),
    ] {
        key(&mut app, "down", code, held | SHIFT | LEFT_SHIFT, [&ch.to_string(); 3]);
        copy_until(&mut app, want);
        copy_keys(&mut app, "v");
    }
    key(&mut app, "down", 0x79, SHIFT, ["\u{f72d}"; 3]);
    copy_keys(&mut app, "o");
    copy_until(&mut app, "0 0 0 Select");
    copy_keys(&mut app, "v");
    key(&mut app, "down", 0x7c, SHIFT, ["\u{f703}"; 3]);
    key(&mut app, "down", 0x7c, SHIFT | COMMAND, ["\u{f703}"; 3]);
    copy_keys(&mut app, "y");
    copied_by_key(&mut app, "  a_b..c d");
}

#[test]
fn copy_mode_selects_cells_whole_rows_and_rectangles_and_swaps_the_ends() {
    let ms = Moonship::new();
    let (_, mut app) = copy_terminal(&ms);
    enter_copy(&mut app);
    copy_keys(&mut app, "g^v2l");
    copy_until(&mut app, "0 4 0 Select");
    assert_eq!(app.ask("copy"), "ok a_b");
    copy_keys(&mut app, "o");
    copy_until(&mut app, "0 2 0 Select");
    copy_keys(&mut app, "ly");
    copied_by_key(&mut app, "_b");
    enter_copy(&mut app);
    copy_keys(&mut app, "gVV");
    copy_until(&mut app, "0 4 0 Copy mode");
    copy_keys(&mut app, "Vj");
    copy_until(&mut app, "1 4 0 Select lines");
    key(&mut app, "down", 0x24, 0, RETURN);
    copied_by_key(&mut app, "  a_b..c d\\nx:yy:z:v");
    enter_copy(&mut app);
    copy_keys(&mut app, "g^");
    copy_control(&mut app, 'v');
    copy_control(&mut app, 'v');
    copy_until(&mut app, "0 2 0 Copy mode");
    copy_control(&mut app, 'v');
    copy_keys(&mut app, "3j2l");
    copy_until(&mut app, "3 4 0 Select block");
    copy_keys(&mut app, "y");
    copied_by_key(&mut app, "a_b\\nyy:\\n\\ne t");
    enter_copy(&mut app);
    copy_keys(&mut app, "g^D");
    copied_by_key(&mut app, "a_b..c d");
    enter_copy(&mut app);
    copy_keys(&mut app, "y");
    copied_by_key(&mut app, "a_b..c d");
}

#[test]
fn copy_mode_jumps_to_a_character_and_stops_short_in_either_direction() {
    let ms = Moonship::new();
    let (_, mut app) = copy_terminal(&ms);
    enter_copy(&mut app);
    for (keys, want) in [
        ("g0jf", "1 0 0 Copy mode f"), (":", "1 1 0 Copy mode"), (";", "1 4 0 Copy mode"),
        (",", "1 1 0 Copy mode"), (";", "1 4 0 Copy mode"), ("$F", "1 7 0 Copy mode F"),
        (":", "1 6 0 Copy mode"), ("0t", "1 0 0 Copy mode t"), (":", "1 3 0 Copy mode"),
        (";", "1 5 0 Copy mode"), ("$T", "1 7 0 Copy mode T"), (":", "1 5 0 Copy mode"),
        ("02f:", "1 4 0 Copy mode"), ("fz", "1 5 0 Copy mode"), ("f!", "1 5 0 Copy mode"),
    ] {
        copy_keys(&mut app, keys);
        copy_until(&mut app, want);
    }
}

#[test]
fn copy_mode_jumps_to_a_composed_character_and_copies_through_a_wide_wrap() {
    let ms = Moonship::new();
    let text = format!("{}日e\u{301}", "x".repeat(79));
    let id = ms.open(&["sh", "-c", &format!(r"read x; stty raw -echo; printf '\033[2J\033[H{text}\r\nfinish'; exec cat -v")]);
    ms.ok(&["resize", &id, "80", "12"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[2] == "finish");
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    enter_copy(&mut app);
    copy_keys(&mut app, "g078lvf");
    copy_until(&mut app, "0 78 0 Select f");
    assert_eq!(app.ask("commit e\u{301}"), "ok");
    copy_until(&mut app, "1 2 0 Select");
    copy_keys(&mut app, "y");
    copied_by_key(&mut app, "x日e\u{301}");
}

#[test]
fn copy_mode_searches_in_both_directions_and_yanks_after_a_queued_search() {
    let ms = Moonship::new();
    let (_, mut app) = copy_terminal(&ms);
    enter_copy(&mut app);
    copy_keys(&mut app, "/app");
    copy_until(&mut app, "39 4 28 /app");
    assert_eq!(app.ask("commit le"), "ok");
    copy_until(&mut app, "39 4 28 /apple");
    key(&mut app, "down", 0x24, 0, RETURN);
    copy_until(&mut app, "6 0 6 Copy mode");
    for (keys, want) in [("n", "7 0 6 Copy mode"), ("N", "6 0 6 Copy mode"), ("n", "7 0 6 Copy mode"), ("?", "7 0 6 ?")] {
        copy_keys(&mut app, keys);
        copy_until(&mut app, want);
    }
    assert_eq!(app.ask("paste Ap"), "ok");
    copy_until(&mut app, "7 0 6 ?Ap");
    copy_keys(&mut app, "ple");
    copy_until(&mut app, "7 0 6 ?Apple");
    key(&mut app, "down", 0x24, 0, RETURN);
    copy_until(&mut app, "7 0 6 Copy mode");
    copy_keys(&mut app, "?apple");
    key(&mut app, "down", 0x24, 0, RETURN);
    copy_until(&mut app, "6 0 6 Copy mode");
    copy_keys(&mut app, "n");
    copy_until(&mut app, "8 0 6 Copy mode");
    copy_keys(&mut app, "N");
    copy_until(&mut app, "6 0 6 Copy mode");
    copy_keys(&mut app, "/xyz");
    key(&mut app, "down", 0x35, 0, ESCAPE);
    copy_until(&mut app, "6 0 6 Copy mode");
    copy_keys(&mut app, "/xyz");
    key(&mut app, "down", 0x24, 0, RETURN);
    copy_until(&mut app, "6 0 6 Copy mode Not found");
    copy_keys(&mut app, "/appz");
    key(&mut app, "down", 0x33, 0, ["\u{7f}"; 3]);
    assert_eq!(app.ask("mark 2 xy"), "ok");
    key(&mut app, "down", 0x25, 0, ["l"; 3]);
    copy_keys(&mut app, "e");
    copy_until(&mut app, "6 0 6 /apple");
    assert_eq!(app.ask("pasteboard"), "ok Ap");
    key(&mut app, "down", 0x24, 0, RETURN);
    copy_keys(&mut app, "y");
    copied_by_key(&mut app, "Apple");
}

#[test]
fn copy_mode_draws_one_cursor_and_the_selection_in_the_themes_colors() {
    let ms = Moonship::new();
    let (id, mut app) = copy_terminal(&ms);
    let (cw, ch) = Picture::render(&ms, &id, 80, 12).cell;
    let (width, _, before) = app.frame(&ms);
    let corner = |pixels: &[u8], row: usize, col: usize| pixel_at(pixels, width, (col * cw, row * ch));
    let cursor = corner(&before, 11, 4);
    let bg = corner(&before, 11, 5);
    assert_ne!(cursor, bg);
    enter_copy(&mut app);
    copy_keys(&mut app, "02l");
    copy_until(&mut app, "39 2 28 Copy mode");
    let (_, _, moved) = app.frame_until(&ms, |pixels| corner(pixels, 11, 2) == cursor);
    assert_eq!(corner(&moved, 11, 4), bg);
    assert!((0..ch).any(|y| (0..cw).any(|x| pixel_at(&moved, width, (2 * cw + x, 11 * ch + y)) == bg)));
    copy_keys(&mut app, "v2h");
    copy_until(&mut app, "39 0 28 Select");
    let (_, _, cells) = app.frame(&ms);
    let selected = corner(&cells, 11, 1);
    assert_eq!(&selected[..3], &[0x3f, 0x63, 0x8b]);
    assert_eq!(corner(&cells, 11, 2), selected);
    assert_eq!(corner(&cells, 11, 3), bg);
    copy_keys(&mut app, "Vk");
    copy_until(&mut app, "38 0 28 Select lines");
    let (_, _, rows) = app.frame(&ms);
    assert!((0..80).all(|col| corner(&rows, 11, col) == selected));
    assert_eq!(corner(&rows, 10, 79), selected);
    copy_control(&mut app, 'v');
    copy_keys(&mut app, "4l");
    copy_until(&mut app, "38 4 28 Select block");
    let (_, _, block) = app.frame(&ms);
    for row in [10, 11] {
        assert_eq!(corner(&block, row, 1), bg);
        assert_eq!(corner(&block, row, 2), selected);
        assert_eq!(corner(&block, row, 3), selected);
        assert_eq!(corner(&block, row, 5), bg);
    }
    assert_eq!(app.ask("appearance light"), "ok");
    app.frame_until(&ms, |pixels| corner(pixels, 10, 4)[..3] == [0x00, 0x7a, 0xff] && corner(pixels, 11, 2)[..3] == [0xb4, 0xd7, 0xff]);
}

#[test]
fn copy_mode_pins_the_rows_as_output_arrives_and_clamps_both_ends_when_the_history_drops_them() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", r"stty -echo; read a; printf '\033[?25l\033[2J\033[H'; seq 1 11; printf 12; read b; printf '\n'; seq 13 49; printf 50; read c; printf '\n'; seq 51 10049; printf 10050; read d"]);
    ms.ok(&["resize", &id, "80", "12"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[11] == "12");
    let mut app = AppWindow::open(&ms, &id);
    let (cw, ch) = Picture::render(&ms, &id, 80, 12).cell;
    let (width, _, before) = app.frame(&ms);
    enter_copy(&mut app);
    copy_until(&mut app, "11 0 0 Copy mode");
    copy_keys(&mut app, "g2jVj");
    copy_until(&mut app, "3 0 0 Select lines");
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[11] == "50");
    let kept = |pixels: &[u8]| (5 * ch..11 * ch).all(|y| {
        let first = y * width * 4;
        pixels[first..first + 5 * cw * 4] == before[first..first + 5 * cw * 4]
    });
    app.frame_until(&ms, kept);
    copy_until(&mut app, "3 0 0 Select lines");
    copy_keys(&mut app, "y");
    copied_by_key(&mut app, "3\\n4");
    enter_copy(&mut app);
    copy_until(&mut app, "49 0 38 Copy mode");
    copy_keys(&mut app, "gVj");
    copy_until(&mut app, "1 0 0 Select lines");
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[11] == "10050");
    let first = 10050 - 12 - vt::HISTORY_LINES;
    copy_until(&mut app, &format!("{first} 0 {first} Select lines"));
    copy_keys(&mut app, "y");
    copied_by_key(&mut app, &(first + 1).to_string());
}

/// Before any page of the history has come, the answer to a motion tells
/// where the history begins: the wheel turned past it stops there at once,
/// the cursor kept on the last row in sight as on any turn of the wheel.
#[test]
fn copy_mode_turned_past_a_history_that_dropped_rows_stops_at_its_oldest_at_once() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", r"stty -echo; read a; printf '\033[?25l\033[2J\033[H'; seq 1 10049; printf 10050; read b"]);
    ms.ok(&["resize", &id, "80", "12"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[11] == "10050");
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    let screen = 10050 - 12;
    let first = screen - vt::HISTORY_LINES;
    enter_copy(&mut app);
    copy_until(&mut app, &format!("{} 0 {screen} Copy mode", screen + 11));
    assert_eq!(app.ask("wheel 10 10 1000000"), "ok");
    copy_until(&mut app, &format!("{} 0 {first} Copy mode", first + 11));
}

#[test]
fn copy_mode_restores_a_scrolled_pane_and_forgets_a_selection_on_resize() {
    let ms = Moonship::new();
    let (id, mut app) = copy_terminal(&ms);
    assert_eq!(app.ask("scroll-to-top"), "ok");
    let (cw, ch) = Picture::render(&ms, &id, 80, 12).cell;
    let (width, _, _) = app.frame(&ms);
    let bg = |pixels: &[u8]| pixel_at(pixels, width, (19 * cw, 11 * ch));
    let (_, _, top) = app.frame_until(&ms, |pixels| pixel_at(pixels, width, (4 * cw, 11 * ch)) == bg(pixels));
    enter_copy(&mut app);
    copy_until(&mut app, "11 0 0 Copy mode");
    copy_keys(&mut app, "G");
    copy_until(&mut app, "39 0 28 Copy mode");
    copy_keys(&mut app, "q");
    copy_until(&mut app, "");
    app.frame_until(&ms, |pixels| pixels[..10 * cw * 4 * 2] == top[..10 * cw * 4 * 2] && pixels[4 * ch * width * 4..] == top[4 * ch * width * 4..]);
    enter_copy(&mut app);
    copy_until(&mut app, "11 0 0 Copy mode");
    copy_keys(&mut app, "gvj");
    copy_until(&mut app, "1 0 0 Select");
    assert_eq!(app.ask("resize 600 360"), "ok");
    copy_until(&mut app, "1 0 0 Copy mode");
    copy_keys(&mut app, "g^D");
    copied_by_key(&mut app, "a_b..c d");
}

#[test]
fn copy_mode_stays_with_its_pane_while_shortcuts_give_keys_to_another() {
    let ms = Moonship::new();
    let a = ms.open(&["sh", "-c", "stty raw -echo; printf first; exec cat -v"]);
    let b = ms.open(&["sh", "-c", "stty raw -echo; printf second; exec cat -v"]);
    ms.ok(&["join", &b, &a, "right"]);
    ms.ok(&["focus", &a]);
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("pane", &a).is_some() && d.find("pane", &b).is_some());
    ms.wait_for_screen(&a, |rows| rows[0] == "first");
    app.frame(&ms);
    enter_copy(&mut app);
    copy_keys(&mut app, "0v2l");
    copy_until(&mut app, "0 2 0 Select");
    key(&mut app, "down", 0x1e, COMMAND, ["]", "]", "}"]);
    copy_until(&mut app, "");
    assert_eq!(app.ask("commit ok"), "ok");
    ms.wait_for_screen(&b, |rows| rows[0] == "secondok");
    key(&mut app, "down", 0x21, COMMAND, ["[", "[", "{"]);
    copy_until(&mut app, "0 2 0 Select");
    copy_keys(&mut app, "y");
    copied_by_key(&mut app, "fir");
    assert_eq!(ms.ok(&["read", &a]).trim(), "first");
}

#[test]
#[ignore = "builds the previous version the first time: cargo test --test e2e -- --ignored previous_version"]
fn copy_mode_can_still_read_the_rows_shown_by_the_previous_versions_core() {
    let ms = Moonship::new();
    let old = version_at(BEFORE_COPY_MODE);
    let opened = ms.command_from(&old, &["open", "--", "sh", "-c", "stty raw -echo; printf 'one two'; exec cat -v"]).output().unwrap();
    let id = String::from_utf8(opened.stdout).unwrap().trim().to_owned();
    ms.wait_for_screen(&id, |rows| rows[0] == "one two");
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    enter_copy(&mut app);
    copy_keys(&mut app, "0wD");
    copied_by_key(&mut app, "two");
    enter_copy(&mut app);
    copy_keys(&mut app, "0/one");
    key(&mut app, "down", 0x24, 0, RETURN);
    copy_keys(&mut app, "y");
    copied_by_key(&mut app, "one");
    assert_eq!(app.ask("commit !"), "ok");
    ms.wait_for_screen(&id, |rows| rows[0] == "one two!");
}

#[test]
fn copy_mode_gives_the_find_bar_the_text_selected_in_history() {
    let ms = Moonship::new();
    let (_, mut app) = copy_terminal(&ms);
    enter_copy(&mut app);
    copy_keys(&mut app, "g0v");
    copy_until(&mut app, "0 0 0 Select");
    // Only a blank. Stay in copy mode and take the next keys.
    key(&mut app, "down", 0x0e, COMMAND, ["e", "e", "E"]);
    copy_keys(&mut app, "v6jve");
    copy_until(&mut app, "6 4 0 Select");
    key(&mut app, "down", 0x0e, COMMAND, ["e", "e", "E"]);
    // All of it is selected there, to be typed over.
    find_bar_until(&mut app, "found 6 0 6 4 3 of 3 selected@0-5 text apple");
    assert!(copy_says(&mut app).is_none());
}

#[test]
fn copy_mode_reads_only_the_alternate_screen_and_draws_over_a_hidden_cursor() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", r"stty -echo; read x; seq 1 30; printf '\033[?1049h\033[H\033[?25l\033[5qonly here'; read y"]);
    ms.ok(&["resize", &id, "80", "12"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[0] == "only here");
    let (cw, ch) = Picture::render(&ms, &id, 80, 12).cell;
    let mut app = AppWindow::open(&ms, &id);
    let (width, _, before) = app.frame(&ms);
    enter_copy(&mut app);
    copy_keys(&mut app, "g0");
    let corner = |pixels: &[u8]| pixel_at(pixels, width, (cw / 2, ch - 2));
    app.frame_until(&ms, |pixels| corner(pixels) != corner(&before));
    copy_keys(&mut app, "/25");
    key(&mut app, "down", 0x24, 0, RETURN);
    let deadline = patience();
    while !copy_says(&mut app).is_some_and(|s| s.ends_with("Not found")) {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    copy_keys(&mut app, "D");
    copied_by_key(&mut app, "only here");
}

/// What the find bar says, after where it is: `found` and the first and
/// last cells, or `missing`; then `text` and the text it looks for. None
/// while it is closed.
fn find_bar_says(app: &mut AppWindow) -> Option<String> {
    let reply = app.ask("describe");
    let text = reply.strip_prefix("ok").unwrap_or_else(|| panic!("describe: {reply}")).trim_start().replace("\\n", "\n");
    let line = text.lines().find(|line| line.starts_with("find bar "))?;
    Some(line.splitn(7, ' ').nth(6).unwrap_or_default().to_owned())
}

/// The find bar, once it says `wanted`.
fn find_bar_until(app: &mut AppWindow, wanted: &str) {
    let deadline = patience();
    loop {
        let says = find_bar_says(app);
        if says.as_deref() == Some(wanted) {
            return;
        }
        assert!(Instant::now() < deadline, "the find bar says {says:?}, not {wanted:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn the_find_bar_finds_text_in_the_history_and_types_none_of_it() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "read x; printf '\\033[?25l'; echo apple pie; i=0; while [ $i -lt 40 ]; do echo line $i; [ $i = 20 ] && echo an apple; i=$((i+1)); done; echo apple tart; printf end; stty raw -echo; exec cat -v"]);
    ms.ok(&["resize", &id, "40", "12"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[11] == "end");
    // Where the command line finds them, from the newest back: apple tart,
    // an apple, apple pie; each a row and a column.
    let place = |text: &str| -> (u64, usize) {
        let words: Vec<usize> = text.split(' ').map(|word| word.trim().parse().unwrap()).collect();
        (words[0] as u64, words[1])
    };
    let tart = place(&ms.ok(&["find", &id, "apple"]));
    let an = place(&ms.ok(&["find", &id, "apple", "--before", &format!("{}:{}", tart.0, tart.1)]));
    let pie = place(&ms.ok(&["find", &id, "apple", "--before", &format!("{}:{}", an.0, an.1)]));
    let says = |(row, col): (u64, usize), index: u32, total: u32, text: &str| format!("found {row} {col} {row} {} {index} of {total} text {text}", col + text.chars().count() - 1);
    let (cw, ch) = Picture::render(&ms, &id, 40, 12).cell;
    let mut app = AppWindow::open(&ms, &id);
    let (width, _, before) = app.frame(&ms);
    let screen = ms.ok(&["read", &id]);
    assert_eq!(app.ask("find"), "ok");
    find_bar_until(&mut app, "text ");
    // What is typed goes to the bar, whichever way it comes: the newest
    // place is found, on the screen, and drawn in the colors of what is
    // found.
    assert_eq!(app.ask("commit app"), "ok");
    key(&mut app, "down", 0x25, 0, ["l"; 3]);
    key(&mut app, "down", 0x0e, 0, ["e"; 3]);
    find_bar_until(&mut app, &says(tart, 1, 3, "apple"));
    let corner = |pixels: &[u8], row: usize, col: usize| pixels[(row * ch * width + col * cw) * 4..][..4].to_vec();
    // But for the shade the bar casts on the rows under it.
    let alike = |a: &[u8], b: &[u8]| a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) < 24);
    let highlighted = |pixels: &[u8], row: usize, first: usize| {
        let highlight = corner(pixels, row, first);
        !alike(&highlight, &corner(&before, row, first)) && (0..20).all(|c| alike(&corner(pixels, row, c), &highlight) == (first..first + 5).contains(&c))
    };
    app.frame_until(&ms, |pixels| highlighted(pixels, 10, tart.1));
    // Return finds the one before, scrolled back to the middle of the
    // window; shift and return the one after.
    key(&mut app, "down", 0x24, 0, RETURN);
    find_bar_until(&mut app, &says(an, 2, 3, "apple"));
    app.frame_until(&ms, |pixels| highlighted(pixels, 6, an.1));
    key(&mut app, "down", 0x24, SHIFT | LEFT_SHIFT, RETURN);
    find_bar_until(&mut app, &says(tart, 1, 3, "apple"));
    // Round from the far end at either end.
    for (wanted, index) in [(an, 2), (pie, 3), (tart, 1)] {
        key(&mut app, "down", 0x24, 0, RETURN);
        find_bar_until(&mut app, &says(wanted, index, 3, "apple"));
    }
    assert_eq!(app.ask("find-previous"), "ok");
    find_bar_until(&mut app, &says(pie, 3, 3, "apple"));
    // Typed on, it stays where it was found while it is found there;
    // taken back, too.
    assert_eq!(app.ask("commit  "), "ok");
    find_bar_until(&mut app, &says(pie, 2, 2, "apple "));
    key(&mut app, "down", 0x33, 0, ["\u{7f}"; 3]);
    find_bar_until(&mut app, &says(pie, 3, 3, "apple"));
    // Found nowhere, then looked for again from the end.
    assert_eq!(app.ask("commit s"), "ok");
    find_bar_until(&mut app, "missing text apples");
    key(&mut app, "down", 0x33, 0, ["\u{7f}"; 3]);
    find_bar_until(&mut app, &says(tart, 1, 3, "apple"));
    // What an input method was composing when a key came is all the key
    // sends: the bar takes it too.
    assert_eq!(app.ask("mark 2 xy"), "ok");
    key(&mut app, "down", 0x0c, 0, ["q"; 3]);
    find_bar_until(&mut app, "missing text appleq");
    key(&mut app, "down", 0x33, 0, ["\u{7f}"; 3]);
    find_bar_until(&mut app, &says(tart, 1, 3, "apple"));
    // A paste goes to the bar.
    assert_eq!(app.ask("paste  tart"), "ok");
    find_bar_until(&mut app, &says(tart, 1, 1, "apple tart"));
    // As in any text field, ⌥⌫ takes back the word before, with what
    // follows it, and ⌘⌫ all of it.
    key(&mut app, "down", 0x33, OPTION, ["\u{7f}"; 3]);
    find_bar_until(&mut app, &says(tart, 1, 2, "apple "));
    assert_eq!(app.ask("commit tart."), "ok");
    find_bar_until(&mut app, "missing text apple tart.");
    key(&mut app, "down", 0x33, OPTION, ["\u{7f}"; 3]);
    find_bar_until(&mut app, &says(tart, 1, 2, "apple "));
    key(&mut app, "down", 0x33, COMMAND, ["\u{7f}"; 3]);
    find_bar_until(&mut app, "text ");
    assert_eq!(app.ask("paste apple tart"), "ok");
    find_bar_until(&mut app, &says(tart, 1, 1, "apple tart"));
    // None of it reached the program; escape closes the bar, and keys go
    // to the program again.
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(ms.ok(&["read", &id]), screen);
    key(&mut app, "down", 0x35, 0, ESCAPE);
    assert_eq!(find_bar_says(&mut app), None);
    assert_eq!(app.ask("commit q"), "ok");
    ms.wait_for_screen(&id, |rows| rows[11] == "endq");
}

#[test]
fn the_find_card_goes_on_and_ends_by_mouse_and_keeps_clear_of_what_it_found() {
    let ms = Moonship::new();
    // Twenty rows, the last twelve on the screen; plums at both ends of the
    // screen's first row, and one in the history.
    let id = ms.open(&["sh", "-c", "read x; printf '\\033[?25lplum'; i=1; while [ $i -lt 20 ]; do printf '\\r\\n'; if [ $i = 8 ]; then printf '%-76s%s' plum plum; else printf 'row %d' $i; fi; i=$((i+1)); done; stty raw -echo; exec cat -v"]);
    ms.ok(&["resize", &id, "80", "12"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[11] == "row 19");
    let mut app = AppWindow::open(&ms, &id);
    let (_, height, _) = app.frame(&ms);
    let screen = ms.ok(&["read", &id]);
    let low = |app: &mut AppWindow| app.describe().find("find", "bar").unwrap()[1] > height / 2;
    assert_eq!(app.ask("find"), "ok");
    find_bar_until(&mut app, "text ");
    // With nothing to go on from, the arrows do nothing.
    press_card(&mut app, "find-card", "up");
    find_bar_until(&mut app, "text ");
    assert!(!low(&mut app));
    // The newest is under where the card opens: it goes to the foot.
    assert_eq!(app.ask("commit plum"), "ok");
    let found = |app: &mut AppWindow, index: u32| {
        let deadline = patience();
        while !find_bar_says(app).is_some_and(|says| says.contains(&format!(" {index} of 3 "))) {
            assert!(Instant::now() < deadline, "{:?}, not {index} of 3", find_bar_says(app));
            std::thread::sleep(Duration::from_millis(10));
        }
        app.settles();
    };
    found(&mut app, 1);
    assert!(low(&mut app));
    // One it hides nothing of leaves it there; Done puts it away, and the
    // next opens at the top.
    press_card(&mut app, "find-card", "up");
    found(&mut app, 2);
    assert!(low(&mut app));
    press_card(&mut app, "find-card", "up");
    found(&mut app, 3);
    press_card(&mut app, "find-card", "down");
    found(&mut app, 2);
    // A right click presses nothing, nor does Control-click on macOS.
    let (x, y) = app.describe().center("find-card", "done");
    let second: &[_] = if cfg!(target_os = "macos") { &[("1", ""), ("0", " 1 control")] } else { &[("1", "")] };
    for (button, held) in second {
        assert_eq!(app.ask(&format!("mouse down {button} {x} {y}{held}")), "ok");
        assert_eq!(app.ask(&format!("mouse up {button} {x} {y}{held}")), "ok");
        found(&mut app, 2);
    }
    press_card(&mut app, "find-card", "done");
    assert_eq!(find_bar_says(&mut app), None);
    assert_eq!(app.ask("find"), "ok");
    find_bar_until(&mut app, "text ");
    assert!(!low(&mut app));
    key(&mut app, "down", 0x35, 0, ESCAPE);
    assert_eq!(ms.ok(&["read", &id]), screen);
    assert_eq!(app.ask("commit !"), "ok");
    ms.wait_for_screen(&id, |rows| rows[11] == "row 19!");
}

/// What is selected stays so while the history is turned by the scroll bar;
/// and the wheel over the find's card turns the rows under it, as beside it.
#[test]
fn the_scroll_bar_keeps_what_is_selected_and_the_wheel_over_the_card_turns_the_rows() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "stty -echo; i=1; while [ $i -lt 60 ]; do printf 'line-%s\\r\\n' $i; i=$((i+1)); done; printf line-60; read x"]);
    ms.ok(&["resize", &id, "60", "10"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"line-60"));
    let (cw, ch) = Picture::render(&ms, &id, 60, 10).cell;
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    let [left, high, wide, tall] = app.describe_until(|d| d.find("pane", &id).is_some()).find("pane", &id).unwrap();
    let shown = ms.ok(&["read", &id]).lines().nth(2).unwrap().to_owned();
    let (x, y) = (left + 2 * cw, high + 2 * ch + ch / 2);
    assert_eq!(app.ask(&format!("mouse down 0 {x} {y} 2")), "ok");
    assert_eq!(app.ask(&format!("mouse up 0 {x} {y}")), "ok");
    // The whole of it, hyphen and all, or its number: whichever a double
    // click takes there.
    let chosen = app.ask("copy");
    assert!(chosen.len() > "ok ".len() && shown.contains(chosen.strip_prefix("ok ").unwrap()), "{chosen} of {shown}");
    assert_eq!(app.ask(&format!("wheel {x} {y} 3")), "ok");
    let thumb = app.describe_until(|d| d.find("scroller", &id).is_some()).find("scroller", &id).unwrap();
    let (cx, cy) = (thumb[0] + thumb[2] / 2, thumb[1] + thumb[3] / 2);
    assert_eq!(app.ask(&format!("mouse move 0 {cx} {cy}")), "ok");
    assert_eq!(app.ask(&format!("mouse down 0 {cx} {cy}")), "ok");
    assert_eq!(app.ask(&format!("mouse drag 0 {cx} {high}")), "ok");
    assert_eq!(app.ask(&format!("mouse up 0 {cx} {high}")), "ok");
    app.describe_until(|d| d.find("scroller", &id).is_some_and(|t| t[1] < high + tall / 4));
    assert_eq!(app.ask("copy"), chosen);
    // Back at the end, with the card over the rows.
    assert_eq!(app.ask("scroll-to-bottom"), "ok");
    assert_eq!(app.ask("find"), "ok");
    find_bar_until(&mut app, "text ");
    assert_eq!(app.ask(&format!("mouse move 0 {} {}", left + wide / 4, high + tall - ch)), "ok");
    app.describe_until(|d| d.find("scroller", &id).is_none());
    let (x, y) = app.describe().center("find", "bar");
    assert_eq!(app.ask(&format!("wheel {x} {y} 3")), "ok");
    app.describe_until(|d| d.find("scroller", &id).is_some());
}

#[test]
fn command_e_looks_in_the_find_bar_for_what_is_selected_from_where_it_is() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "printf '\\033[?25lapple pie\\r\\npear tart\\r\\napple jam\\r\\nsweet pear'; read x"]);
    ms.ok(&["resize", &id, "60", "12"]);
    ms.wait_for_screen(&id, |rows| rows[3] == "sweet pear");
    let place = |text: &str| -> (u64, usize) {
        let words: Vec<usize> = text.split(' ').map(|word| word.trim().parse().unwrap()).collect();
        (words[0] as u64, words[1])
    };
    let jam = place(&ms.ok(&["find", &id, "apple"]));
    let pie = place(&ms.ok(&["find", &id, "apple", "--before", &format!("{}:{}", jam.0, jam.1)]));
    let sweet = place(&ms.ok(&["find", &id, "pear"]));
    let tart = place(&ms.ok(&["find", &id, "pear", "--before", &format!("{}:{}", sweet.0, sweet.1)]));
    // All of what it looks for is selected in the bar, to be typed over.
    let says = |(row, col): (u64, usize), index: u32, total: u32, text: &str| {
        let length = text.chars().count();
        format!("found {row} {col} {row} {} {index} of {total} selected@0-{length} text {text}", col + length - 1)
    };
    let (cw, ch) = Picture::render(&ms, &id, 60, 12).cell;
    let at = |col: usize, row: usize| format!("{} {}", col * cw + cw / 2, row * ch + ch / 2);
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    // In the Edit menu under Find Previous, as Terminal.app's and iTerm2's.
    let menus = app.ask("menus");
    let menus = menus.strip_prefix("ok ").unwrap().replace("\\n", "\n");
    let edit: Vec<&str> = menus.lines().skip_while(|line| *line != "menu Edit").skip(1).take_while(|line| !line.starts_with("menu ")).collect();
    let at_item = edit.iter().position(|line| line.starts_with("item Use Selection for Find\tcommand:\te\t100000\t")).expect("Use Selection for Find");
    assert!(edit[at_item - 1].starts_with("item Find Previous\t"), "{edit:#?}");
    // With nothing selected it does nothing, as Ghostty's.
    key(&mut app, "down", 0x0e, COMMAND, ["e", "e", "E"]);
    assert_eq!(find_bar_says(&mut app), None);
    // A word selected: the find bar looks for it, found where it is
    // selected, though another is newer.
    assert_eq!(app.ask(&format!("mouse down 0 {} 2", at(1, 0))), "ok");
    assert_eq!(app.ask(&format!("mouse up 0 {}", at(1, 0))), "ok");
    assert_eq!(app.ask("copy"), "ok apple");
    key(&mut app, "down", 0x0e, COMMAND, ["e", "e", "E"]);
    find_bar_until(&mut app, &says(pie, 2, 2, "apple"));
    // On a Turkish keyboard too, in place of what the bar looked for; and
    // Find Next goes on from it.
    assert_eq!(app.ask("layout com.apple.keylayout.Turkish-QWERTY-PC"), "ok");
    assert_eq!(app.ask(&format!("mouse down 0 {} 2", at(7, 3))), "ok");
    assert_eq!(app.ask(&format!("mouse up 0 {}", at(7, 3))), "ok");
    key(&mut app, "down", 0x0e, COMMAND, ["e", "e", "E"]);
    find_bar_until(&mut app, &says(sweet, 1, 2, "pear"));
    assert_eq!(app.ask("find-next"), "ok");
    find_bar_until(&mut app, &says(tart, 2, 2, "pear"));
    // Across rows, the first row's text alone: the bar holds one line.
    let drag = [format!("mouse down 0 {}", at(6, 2)), format!("mouse drag 0 {}", at(3, 3)), format!("mouse up 0 {}", at(3, 3))];
    for line in drag {
        assert_eq!(app.ask(&line), "ok");
    }
    assert_eq!(app.ask("copy"), "ok jam\\nswee");
    key(&mut app, "down", 0x0e, COMMAND, ["e", "e", "E"]);
    find_bar_until(&mut app, &says((jam.0, 6), 1, 1, "jam"));
    // That is what Copy copies then, and with nothing selected in the bar
    // what is in the Terminal.
    assert_eq!(app.ask("copy"), "ok jam");
    key(&mut app, "down", 0x7c, 0, RIGHT);
    assert_eq!(app.ask("copy"), "ok jam\\nswee");
}

#[test]
fn the_find_bar_shows_which_match_of_how_many_numbered_from_the_newest() {
    let ms = Moonship::new();
    // Five matches of "mint" across history and screen, two on the same line:
    // oldest to newest: row 0 (5), row 20 col 0 (4), row 20 col 9 (3),
    // row 31 (2), row 42 (1).
    let id = ms.open(&[
        "sh",
        "-c",
        "read x; printf '\\033[?25l'; echo mint leaf; i=1; while [ $i -lt 42 ]; do if [ $i = 20 ]; then echo 'mint and mint tea'; elif [ $i = 31 ]; then echo mint cake; else echo line $i; fi; i=$((i+1)); done; echo fresh mint; printf end; stty raw -echo; exec cat -v",
    ]);
    ms.ok(&["resize", &id, "40", "12"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[11] == "end");

    let place = |text: &str| -> (u64, usize) {
        let words: Vec<usize> = text.split(' ').map(|word| word.trim().parse().unwrap()).collect();
        (words[0] as u64, words[1])
    };
    let m1 = place(&ms.ok(&["find", &id, "mint"]));
    let m2 = place(&ms.ok(&["find", &id, "mint", "--before", &format!("{}:{}", m1.0, m1.1)]));
    let m3 = place(&ms.ok(&["find", &id, "mint", "--before", &format!("{}:{}", m2.0, m2.1)]));
    let m4 = place(&ms.ok(&["find", &id, "mint", "--before", &format!("{}:{}", m3.0, m3.1)]));
    let m5 = place(&ms.ok(&["find", &id, "mint", "--before", &format!("{}:{}", m4.0, m4.1)]));
    assert_eq!(m3.0, m4.0, "two matches should share the same line");
    assert!(m3.1 > m4.1, "newest match on a line is rightmost");
    let says = |(row, col): (u64, usize), index: u32, total: u32, text: &str| format!("found {row} {col} {row} {} {index} of {total} text {text}", col + text.chars().count() - 1);

    let mut app = AppWindow::open(&ms, &id);
    assert_eq!(app.ask("find"), "ok");
    find_bar_until(&mut app, "text ");
    // Locate the find bar rectangle from `describe` so we can inspect pixels
    // drawn in its right half (where the match count / "Not found" appears).
    let bar_rect: Vec<usize> = {
        let reply = app.ask("describe");
        let text = reply.strip_prefix("ok").unwrap().trim_start().replace("\\n", "\n");
        let line = text.lines().find(|l| l.starts_with("find bar ")).unwrap();
        line.split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect()
    };
    let (width, _, empty_frame) = app.frame(&ms);
    let right_half = |pixels: &[u8]| -> Vec<u8> {
        let (x, y, w, h) = (bar_rect[0], bar_rect[1], bar_rect[2], bar_rect[3]);
        let mut out = Vec::new();
        for row in y + 4..y + h - 4 {
            let start = (row * width + x + w / 2) * 4;
            let end = (row * width + x + w - 4) * 4;
            out.extend_from_slice(&pixels[start..end]);
        }
        out
    };
    let empty_end = right_half(&empty_frame);

    // First find starts at 1 of 5 (newest), and draws the count at the bar's end.
    assert_eq!(app.ask("commit mint"), "ok");
    find_bar_until(&mut app, &says(m1, 1, 5, "mint"));
    let (_, _, first_frame) = app.frame(&ms);
    let first_end = right_half(&first_frame);
    assert!(first_end != empty_end, "count label should draw in the right half of the find bar");

    // Find Next steps 1 -> 2 -> 3 -> 4 -> 5 -> wraps to 1.
    for (wanted, index) in [(m2, 2), (m3, 3), (m4, 4), (m5, 5), (m1, 1)] {
        assert_eq!(app.ask("find-next"), "ok");
        find_bar_until(&mut app, &says(wanted, index, 5, "mint"));
    }
    // Find Previous from 1 wraps to 5, then steps back to 4; pixels update.
    assert_eq!(app.ask("find-previous"), "ok");
    find_bar_until(&mut app, &says(m5, 5, 5, "mint"));
    let (_, _, fifth_frame) = app.frame(&ms);
    assert!(right_half(&fifth_frame) != first_end, "count label pixels should change between 1 of 5 and 5 of 5");
    assert_eq!(app.ask("find-previous"), "ok");
    find_bar_until(&mut app, &says(m4, 4, 5, "mint"));

    // Zero matches still shows "Not found" (describe says missing).
    assert_eq!(app.ask("commit z"), "ok");
    find_bar_until(&mut app, "missing text mintz");
    let (_, _, missing_frame) = app.frame(&ms);
    assert!(right_half(&missing_frame) != empty_end);
    assert!(right_half(&missing_frame) != first_end);

    // Older App wire compatibility: a Find request without the trailing count
    // field gets an exact legacy Found reply (no trailing count bytes).
    let mut sock = std::os::unix::net::UnixStream::connect(ms.dir.join("run/core.sock")).unwrap();
    let tid: u32 = id.parse().unwrap();
    let mut body = Vec::new();
    body.push(25u8);
    body.extend_from_slice(&tid.to_le_bytes());
    body.extend_from_slice(&4u32.to_le_bytes());
    body.extend_from_slice(b"mint");
    body.extend_from_slice(&u64::MAX.to_le_bytes());
    body.extend_from_slice(&0u32.to_le_bytes());
    body.extend_from_slice(&1u32.to_le_bytes());
    let mut frame = (body.len() as u32).to_le_bytes().to_vec();
    frame.extend_from_slice(&body);
    sock.write_all(&frame).unwrap();
    let mut len_buf = [0u8; 4];
    sock.read_exact(&mut len_buf).unwrap();
    let reply_len = u32::from_le_bytes(len_buf) as usize;
    // tag(1) + found_flag(4) + row(8) + col(4) + last_row(8) + last_col(4) = 29 bytes.
    assert_eq!(reply_len, 29, "legacy Find must receive legacy Found without trailing count bytes");
    let mut reply_buf = vec![0u8; reply_len];
    sock.read_exact(&mut reply_buf).unwrap();
    assert_eq!(reply_buf[0], 17);
    assert_eq!(u32::from_le_bytes(reply_buf[1..5].try_into().unwrap()), 1);
    assert_eq!(u64::from_le_bytes(reply_buf[5..13].try_into().unwrap()), m1.0);
    assert_eq!(u32::from_le_bytes(reply_buf[13..17].try_into().unwrap()), m1.1 as u32);

    // Asked on one connection without waiting, a request after a counted
    // find is answered after it, as asked: a Find that counts, then Text.
    body.extend_from_slice(&1u32.to_le_bytes());
    let mut frames = (body.len() as u32).to_le_bytes().to_vec();
    frames.extend_from_slice(&body);
    frames.extend_from_slice(&5u32.to_le_bytes());
    frames.push(28);
    frames.extend_from_slice(&tid.to_le_bytes());
    sock.write_all(&frames).unwrap();
    let tags: Vec<u8> = (0..2)
        .map(|_| {
            sock.read_exact(&mut len_buf).unwrap();
            let mut reply = vec![0u8; u32::from_le_bytes(len_buf) as usize];
            sock.read_exact(&mut reply).unwrap();
            reply[0]
        })
        .collect();
    assert_eq!(tags, [17, 18], "the find's Found, then the Text");
}

#[test]
fn the_find_bar_counts_a_full_history_while_its_terminal_floods_it_and_once_it_is_quiet() {
    let ms = Moonship::new();
    // A program that floods its terminal, its history full a moment after
    // it starts, until a line is typed; then it says it stopped. Its lines
    // are long and colored, each word a match: counting them all takes the
    // Core more than one of its turns.
    let line = "i=0; while [ $i -lt 30 ]; do printf '\\033[1;3%dmword\\033[0m and ' $((i % 7)); i=$((i+1)); done";
    // A killed writer can leave a partial escape sequence on the PTY.
    // CAN cancels it so that the first letter of the marker survives.
    let id = ms.open(&["sh", "-c", &format!("yes \"$({line})\" & read x; kill $!; wait; printf '\\030\\r\\nstopped\\r\\n'; exec cat")]);
    let mut app = AppWindow::open(&ms, &id);
    // Its history full: the oldest row it keeps is no longer the first.
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains("word and")));
    let deadline = patience();
    while ms.ok(&["find", &id, "word", "--after", "0:0"]).starts_with("0 ") {
        assert!(Instant::now() < deadline, "its history never filled");
        std::thread::sleep(Duration::from_millis(20));
    }
    let count = |app: &mut AppWindow| {
        assert_eq!(app.ask("find"), "ok");
        find_bar_until(app, "text ");
        assert_eq!(app.ask("commit word"), "ok");
        let deadline = patience();
        while !find_bar_says(app).is_some_and(|says| says.contains(" of ") && says.ends_with(" text word")) {
            assert!(Instant::now() < deadline, "never counted: {:?}", find_bar_says(app));
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    // Counted, though the history moves under the count.
    count(&mut app);
    // Put away, the bar leaves the keys to the program, and they reach it.
    key(&mut app, "down", 0x35, 0, ESCAPE);
    key(&mut app, "down", 0x24, 0, RETURN);
    ms.wait_for_screen(&id, |rows| rows.contains(&"stopped"));
    // Counted with no output to turn the Core round between its slices.
    count(&mut app);
}

/// Measures counted Find requests through a live Core on a full 8 MiB history,
/// plus concurrent Core responsiveness while a full-history count runs.
#[test]
#[ignore = "a measurement: cargo test --release --test e2e measure_find_count_through_the_core -- --ignored --nocapture"]
fn measure_find_count_through_the_core() {
    let ms = Moonship::new();
    let id = ms.open(&[
        "sh",
        "-c",
        "awk 'BEGIN { for (i = 0; i < 12000; i++) { s = \"\"; for (j = 0; j < 60; j++) s = s sprintf(\"\\033[3%dmword%d-%d \", (i + j) % 8, i % 97, j); print s \"\\033[0m\" } print \"READY\" }'; stty raw -echo; exec cat -v",
    ]);
    ms.ok(&["resize", &id, "200", "50"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"READY"));
    let tid: u32 = id.parse().unwrap();

    let ask_find = move |sock: &mut std::os::unix::net::UnixStream, text: &str, count: bool| -> (u32, u32, f64) {
        let mut body = Vec::new();
        body.push(25u8);
        body.extend_from_slice(&tid.to_le_bytes());
        body.extend_from_slice(&(text.len() as u32).to_le_bytes());
        body.extend_from_slice(text.as_bytes());
        body.extend_from_slice(&u64::MAX.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&1u32.to_le_bytes());
        if count {
            body.extend_from_slice(&1u32.to_le_bytes());
        }
        let mut frame = (body.len() as u32).to_le_bytes().to_vec();
        frame.extend_from_slice(&body);
        let started = Instant::now();
        sock.write_all(&frame).unwrap();
        let mut len_buf = [0u8; 4];
        sock.read_exact(&mut len_buf).unwrap();
        let mut reply = vec![0u8; u32::from_le_bytes(len_buf) as usize];
        sock.read_exact(&mut reply).unwrap();
        let ms_elapsed = started.elapsed().as_secs_f64() * 1e3;
        assert_eq!(reply[0], 17);
        let found = u32::from_le_bytes(reply[1..5].try_into().unwrap()) != 0;
        let off = if found { 29 } else { 5 };
        let (index, total) = if count {
            (u32::from_le_bytes(reply[off..off + 4].try_into().unwrap()), u32::from_le_bytes(reply[off + 4..off + 8].try_into().unwrap()))
        } else {
            (0, 0)
        };
        (index, total, ms_elapsed)
    };

    let mut sock = std::os::unix::net::UnixStream::connect(ms.dir.join("run/core.sock")).unwrap();
    for text in ["not-there", "WORD", "worr", "word11-59", "word"] {
        let mut times = Vec::new();
        let mut last = (0, 0);
        for _ in 0..5 {
            let (idx, tot, dt) = ask_find(&mut sock, text, true);
            last = (idx, tot);
            times.push(dt);
        }
        times.sort_by(f64::total_cmp);
        println!("core find_count {text:>10}: {}/{} median {:.2} ms (min {:.2}, max {:.2})", last.0, last.1, times[2], times[0], times[4]);
    }
    // Concurrent Status ping while a counted Find for "word" runs repeatedly:
    // proves the Core stays responsive between 1 ms slices.
    let path = ms.dir.join("run/core.sock");
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop2 = stop.clone();
    let finder = std::thread::spawn(move || {
        let mut s = std::os::unix::net::UnixStream::connect(&path).unwrap();
        while !stop2.load(std::sync::atomic::Ordering::Relaxed) {
            ask_find(&mut s, "word", true);
        }
    });
    let mut ping_sock = std::os::unix::net::UnixStream::connect(ms.dir.join("run/core.sock")).unwrap();
    let status_frame = [1u8, 0, 0, 0, 10]; // Request::Status
    let mut pings = Vec::new();
    for _ in 0..30 {
        let started = Instant::now();
        ping_sock.write_all(&status_frame).unwrap();
        let mut len_buf = [0u8; 4];
        ping_sock.read_exact(&mut len_buf).unwrap();
        let mut reply = vec![0u8; u32::from_le_bytes(len_buf) as usize];
        ping_sock.read_exact(&mut reply).unwrap();
        pings.push(started.elapsed().as_secs_f64() * 1e3);
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    finder.join().unwrap();
    pings.sort_by(f64::total_cmp);
    println!("concurrent Status latency during full-history 'word' count: median {:.2} ms, p95 {:.2} ms, max {:.2} ms", pings[15], pings[28], pings[29]);
}

#[test]
fn the_find_bar_heeds_only_what_the_core_answers_the_last_find() {
    let ms = Moonship::new();
    // A long history, its first line alone saying "first": finding it
    // takes a look through all of it, while more is typed.
    let id = ms.open(&["sh", "-c", "awk 'BEGIN { print \"first\"; for (i = 0; i < 9000; i++) { s = \"\"; for (j = 0; j < 60; j++) s = s \"word\" j \" \"; print s } print \"done\" }'; stty raw -echo; exec cat -v"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"done"));
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    assert_eq!(app.ask("find"), "ok");
    for _ in 0..3 {
        assert_eq!(app.ask("commit firs"), "ok");
        assert_eq!(app.ask("commit x"), "ok");
        find_bar_until(&mut app, "missing text firsx");
        for _ in 0..5 {
            key(&mut app, "down", 0x33, 0, ["\u{7f}"; 3]);
        }
        find_bar_until(&mut app, "text ");
    }
}

#[test]
fn a_letter_alone_goes_to_the_program_whatever_the_menus_hold() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "stty raw -echo; printf 'ready\\r\\n'; exec cat -v"]);
    ms.wait_for_screen(&id, |rows| rows[0] == "ready");
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    // E is the key of Emoji & Symbols with fn, which AppKit adds to the
    // Edit menu; F and G those of Find with ⌘.
    for (code, c) in [(0x0e, "e"), (0x25, "l"), (0x03, "f"), (0x05, "g")] {
        key(&mut app, "down", code, 0, [c; 3]);
    }
    ms.wait_for_screen(&id, |rows| rows[1] == "elfg");
}

#[test]
#[ignore = "builds the previous version the first time: cargo test --test e2e -- --ignored previous_version"]
fn the_find_bar_finds_nothing_under_a_core_of_before_find_previous_version() {
    let ms = Moonship::new();
    let old = version_at(BEFORE_FIND);
    let opened = ms.command_from(&old, &["open", "--", "sh", "-c", "stty raw -echo; printf 'apple\\r\\n'; exec cat -v"]).output().unwrap();
    let id = String::from_utf8(opened.stdout).unwrap().trim().to_owned();
    ms.wait_for_screen(&id, |rows| rows[0] == "apple");
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    assert_eq!(app.ask("find"), "ok");
    assert_eq!(app.ask("commit apple"), "ok");
    find_bar_until(&mut app, "missing text apple");
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(ms.ok(&["read", &id]).lines().nth(1), Some(""));
}

#[test]
#[ignore = "builds the previous version the first time: cargo test --test e2e -- --ignored previous_version"]
fn the_find_bar_stays_compatible_both_ways_with_before_find_count_previous_version() {
    let old = version_at(BEFORE_FIND_COUNT);

    // Newer App -> older Core: falls back to uncounted Find and still finds text.
    let ms = Moonship::new();
    let opened = ms.command_from(&old, &["open", "--", "sh", "-c", "stty raw -echo; printf 'apple pie\\r\\napple tart\\r\\n'; exec cat -v"]).output().unwrap();
    let id = String::from_utf8(opened.stdout).unwrap().trim().to_owned();
    ms.wait_for_screen(&id, |rows| rows[1] == "apple tart");
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    assert_eq!(app.ask("find"), "ok");
    assert_eq!(app.ask("commit apple"), "ok");
    find_bar_until(&mut app, "found 1 0 1 4 text apple");
    assert_eq!(app.ask("find-next"), "ok");
    find_bar_until(&mut app, "found 0 0 0 4 text apple");
    assert_eq!(app.ask("commit s"), "ok");
    find_bar_until(&mut app, "missing text apples");
    drop(app);

    // Older App -> newer Core: sends uncounted Find and receives exact legacy Found.
    let ms2 = Moonship::new();
    let id2 = ms2.open(&["sh", "-c", "stty raw -echo; printf 'apple pie\\r\\napple tart\\r\\n'; exec cat -v"]);
    ms2.wait_for_screen(&id2, |rows| rows[1] == "apple tart");
    let mut old_app = AppWindow::open_from(&ms2, &old, &id2);
    old_app.frame(&ms2);
    assert_eq!(old_app.ask("find"), "ok");
    assert_eq!(old_app.ask("commit apple"), "ok");
    find_bar_until(&mut old_app, "found 1 0 1 4 text apple");
    assert_eq!(old_app.ask("find-next"), "ok");
    find_bar_until(&mut old_app, "found 0 0 0 4 text apple");
    assert_eq!(old_app.ask("commit s"), "ok");
    find_bar_until(&mut old_app, "missing text apples");
}

#[test]
fn the_view_menu_makes_the_text_bigger_and_smaller_and_leaves_the_settings_be() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "while read x; do stty size; done"]);
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    // The size the program is told as rows and columns, once it is told
    // the same twice and `wanted` likes it.
    let told = |wanted: &dyn Fn((u32, u32)) -> bool| -> (u32, u32) {
        let (deadline, mut last) = (patience(), None);
        loop {
            ms.ok(&["write", &id, "\r"]);
            std::thread::sleep(Duration::from_millis(50));
            let screen = ms.ok(&["read", &id]);
            let size = screen.lines().rfind(|row| !row.is_empty()).and_then(|row| row.split_once(' ')).and_then(|(rows, cols)| Some((rows.parse().ok()?, cols.parse().ok()?)));
            if let Some(size) = size
                && last == Some(size)
                && wanted(size)
            {
                return size;
            }
            last = size;
            assert!(Instant::now() < deadline, "the program was told {size:?}");
        }
    };
    let first = told(&|_| true);
    // Two points bigger: fewer rows and columns fit.
    assert_eq!(app.ask("bigger"), "ok");
    assert_eq!(app.ask("bigger"), "ok");
    let bigger = told(&|(rows, cols)| rows < first.0 && cols < first.1);
    // As the settings have it again; then a point smaller: more fit.
    assert_eq!(app.ask("actual-size"), "ok");
    told(&|size| size == first);
    assert_eq!(app.ask("smaller"), "ok");
    let smaller = told(&|(rows, cols)| rows > first.0 && cols > first.1);
    assert!(bigger.1 < first.1 && first.1 < smaller.1);
    // None of it is written to the settings, which the App never makes.
    assert!(!ms.dir.join("config").join("settings").exists());
    // A size the settings choose is taken as it is: two points bigger than
    // the size at first, as the text was made, not three.
    write_settings(&ms, "font-size = 15\n");
    told(&|size| size == bigger);
    // And made smaller from there: two points smaller is the size at first.
    assert_eq!(app.ask("smaller"), "ok");
    assert_eq!(app.ask("smaller"), "ok");
    told(&|size| size == first);
}

#[test]
fn command_and_option_with_the_arrows_move_in_a_line_as_on_a_mac() {
    let ms = Moonship::new();
    // A program that asked for the kitty keyboard protocol's first flag,
    // which would have these keys written as escape sequences.
    let id = ms.open(&["sh", "-c", "printf '\\033[>1u'; stty raw -echo; printf 'ready\\r\\n'; exec cat -v"]);
    ms.wait_for_screen(&id, |rows| rows[0] == "ready");
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    // As Terminal.app and Ghostty send them: ⌘← and ⌘→ to the line's start
    // and end, ⌘⌫ to erase it, ⌥← and ⌥→ a word back and on. Arrows come
    // with fn and the keypad's flag, as AppKit has them.
    const ARROWS: usize = 1 << 21 | 1 << 23;
    let (left, right) = (["\u{f702}"; 3], ["\u{f703}"; 3]);
    key(&mut app, "down", 0x7b, COMMAND | ARROWS, left);
    key(&mut app, "down", 0x7c, COMMAND | ARROWS, right);
    key(&mut app, "down", 0x33, COMMAND, ["\u{7f}"; 3]);
    key(&mut app, "down", 0x7b, OPTION | ARROWS, left);
    key(&mut app, "down", 0x7c, OPTION | ARROWS, right);
    // With Shift too, they are the arrows the program asked for.
    key(&mut app, "down", 0x7b, OPTION | SHIFT | ARROWS, left);
    ms.wait_for_screen(&id, |rows| rows[1] == "^A^E^U^[b^[f^[[1;4D");
}

#[test]
fn clearing_a_terminal_forgets_its_history_and_keeps_the_line_at_work() {
    let ms = Moonship::new();
    let all = |id: &str| ms.ok(&["read", id, "--all"]).trim_end().to_owned();
    // A program at work: the rows above its cursor are blank, its line where
    // it was, on the last of 24 rows; so it stays through a crash of the
    // Core, the Keeper holding it so.
    let id = ms.open(&["sh", "-c", "seq 1 40; printf 'working...'; exec cat"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"working..."));
    assert!(all(&id).starts_with("1\n2\n"));
    ms.ok(&["clear", &id]);
    let cleared = format!("{}working...", "\n".repeat(23));
    assert_eq!(all(&id), cleared);
    ms.crash_core();
    assert_eq!(all(&id), cleared);
    // A shell at its prompt draws it anew at the top, whole though it takes
    // two rows, of which the cursor is on the second.
    #[cfg(target_os = "linux")]
    let shell = ms.open(&["/bin/bash", "--norc", "-i"]);
    #[cfg(not(target_os = "linux"))]
    let shell = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&shell, at_prompt);
    ms.ok(&["write", &shell, "PS1='first row\\n$ '; seq 1 40\r"]);
    ms.wait_for_screen(&shell, |rows| at_prompt(rows) && rows.contains(&"40"));
    ms.ok(&["clear", &shell]);
    ms.wait_for_screen(&shell, |rows| rows[0] == "first row" && at_prompt(&rows[1..2]) && rows[2..].iter().all(|row| row.is_empty()));
    assert_eq!(all(&shell), "first row\n$");
}

#[test]
fn clearing_a_terminal_leaves_a_canonical_shells_input_alone() {
    let ms = Moonship::new();
    let script = r#"stty icanon echo
printf 'waiting '
IFS= read -r line
if [ "$line" = answer ]; then echo clean; else echo changed; fi"#;
    let id = ms.open(&["/bin/sh", "-c", script]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"waiting"));
    ms.ok(&["write", &id, "ans"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"waiting ans"));
    ms.ok(&["clear", &id]);
    ms.ok(&["write", &id, "wer\r"]);
    ms.ok(&["wait", &id]);
    let screen = ms.ok(&["read", &id]);
    assert!(screen.lines().any(|line| line == "clean"), "{screen}");
}

#[test]
fn clearing_a_terminal_leaves_a_raw_programs_input_alone() {
    let ms = Moonship::new();
    // The shell stays leader of the foreground group while cat reads.
    for mode in ["raw -echo", "-icanon -echo", "raw -echo isig"] {
        let script = format!("stty {mode}; printf 'ready\\r\\n'; cat -v; :");
        let id = ms.open(&["sh", "-c", &script]);
        ms.wait_for_screen(&id, |rows| rows.contains(&"ready"));
        ms.ok(&["write", &id, "working"]);
        ms.wait_for_screen(&id, |rows| rows.contains(&"working"));
        ms.ok(&["clear", &id]);
        ms.ok(&["write", &id, "-still"]);
        ms.wait_for_screen(&id, |rows| rows.iter().any(|s| s.ends_with("-still")));
        let screen = ms.ok(&["read", &id]);
        assert!(screen.lines().any(|line| line == "working-still"), "{mode} {screen}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn clearing_a_terminal_keeps_the_next_dash_command_intact() {
    if !std::path::Path::new("/bin/dash").is_file() {
        return;
    }
    let ms = Moonship::new();
    let id = ms.open(&["env", "PS1=ready$ ", "/bin/dash", "-i"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"ready$"));
    ms.ok(&["clear", &id]);
    ms.ok(&["write", &id, "echo next-''command\r"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"next-command"));
    assert!(!ms.ok(&["read", &id]).contains("^L"));
}

#[test]
fn clear_scrollback_in_the_app_forgets_the_history_and_shows_the_screen() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "read x; printf '\\033[?25l'; seq 1 30; printf 'working'; exec cat"]);
    ms.ok(&["resize", &id, "20", "5"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[4] == "working");
    let mut app = AppWindow::open(&ms, &id);
    let (_, _, first) = app.frame(&ms);
    // Scrolled back into the history, then cleared, as ⌘K does: the screen
    // shows again, the line at work where it was, and nothing above it.
    assert_eq!(app.ask("wheel 10 10 3"), "ok");
    app.frame_until(&ms, |pixels| pixels != first);
    assert_eq!(app.ask("clear"), "ok");
    ms.wait_for_screen(&id, |rows| rows[4] == "working" && rows[..4].iter().all(|row| row.is_empty()));
    assert_eq!(ms.ok(&["read", &id, "--all"]).trim_end(), "\n\n\n\nworking");
    let cleared = Picture::render(&ms, &id, 20, 5);
    let cells = cleared.rgba.len();
    app.frame_until(&ms, |pixels| pixels[..cells] == cleared.rgba[..]);
}

#[test]
fn the_view_menu_scrolls_the_history_a_page_at_a_time_and_to_either_end() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "read x; printf '\\033[?25l\\033[H\\033[2J'; seq 1 40; printf end; read y; printf '\\033[?1049h\\033[H\\033[?25lfull'; read z"]);
    ms.ok(&["resize", &id, "10", "5"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[4] == "end");
    // What the window must show: lines from `first` on, five of them.
    let picture = |first: u32| {
        let text: Vec<String> = (first..first + 5).map(|n| n.to_string()).collect();
        let reference = ms.open(&["sh", "-c", &format!("read x; printf '\\033[?25l\\033[H\\033[2J{}'; read y", text.join("\\r\\n"))]);
        ms.ok(&["resize", &reference, "10", "5"]);
        ms.ok(&["write", &reference, "\r"]);
        ms.wait_for_screen(&reference, |shown| shown == text);
        Picture::render(&ms, &reference, 10, 5)
    };
    let (top, second, page_back) = (picture(1), picture(6), picture(32));
    let screen = Picture::render(&ms, &id, 10, 5);
    let cells = top.rgba.len();
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    let shows = |picture: &Picture| {
        let expected = picture.rgba.clone();
        move |pixels: &[u8]| pixels[..cells] == expected[..]
    };
    // ⌘Home: the oldest row; ⌘PageDown: a screen on.
    assert_eq!(app.ask("scroll-to-top"), "ok");
    app.frame_until(&ms, shows(&top));
    assert_eq!(app.ask("page-down"), "ok");
    app.frame_until(&ms, shows(&second));
    // ⌘End: the screen; ⌘PageUp: a screen back from it.
    assert_eq!(app.ask("scroll-to-bottom"), "ok");
    app.frame_until(&ms, shows(&screen));
    assert_eq!(app.ask("page-up"), "ok");
    app.frame_until(&ms, shows(&page_back));
    // On the alternate screen, as the wheel, nothing.
    assert_eq!(app.ask("scroll-to-bottom"), "ok");
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[0] == "full");
    let full = Picture::render(&ms, &id, 10, 5);
    app.frame_until(&ms, shows(&full));
    assert_eq!(app.ask("page-up"), "ok");
    std::thread::sleep(Duration::from_millis(200));
    assert!(shows(&full)(&app.frame(&ms).2), "the alternate screen stays");
}

#[test]
fn a_scroll_bar_comes_out_as_the_wheel_moves_the_history_and_moves_it_when_dragged() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "read x; printf '\\033[?25l\\033[H\\033[2J'; seq 1 40; printf end; read y; printf '\\033[?1049h\\033[H\\033[?25lfull'; read z"]);
    ms.ok(&["resize", &id, "10", "5"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[4] == "end");
    let picture = |first: u32| {
        let text: Vec<String> = (first..first + 5).map(|n| n.to_string()).collect();
        let reference = ms.open(&["sh", "-c", &format!("read x; printf '\\033[?25l\\033[H\\033[2J{}'; read y", text.join("\\r\\n"))]);
        ms.ok(&["resize", &reference, "10", "5"]);
        ms.ok(&["write", &reference, "\r"]);
        ms.wait_for_screen(&reference, |shown| shown == text);
        Picture::render(&ms, &reference, 10, 5)
    };
    let (top, second) = (picture(1), picture(6));
    let cells = top.rgba.len();
    let mut app = AppWindow::open(&ms, &id);
    let (width, _, before) = app.frame(&ms);
    let shows = |picture: &Picture| {
        let expected = picture.rgba.clone();
        move |pixels: &[u8]| pixels[..cells] == expected[..]
    };
    let pane = app.describe_until(|d| d.find("pane", &id).is_some()).find("pane", &id).unwrap();
    let [left, high, wide, tall] = pane;
    // At rest there is none.
    assert!(app.describe().find("scroller", &id).is_none());
    // The wheel moves the history back: it comes out along the Pane's right
    // edge, its thumb low in its track, as the rows shown are near the end.
    assert_eq!(app.ask(&format!("wheel {} {} 3", left + wide / 4, high + tall / 2)), "ok");
    let thumb = app.describe_until(|d| d.find("scroller", &id).is_some()).find("scroller", &id).unwrap();
    let [x, y, w, h] = thumb;
    assert!(x + w <= left + wide && x + w + wide / 10 >= left + wide, "{thumb:?} in {pane:?}");
    assert!(w < wide / 10 && h < tall && y > high + tall / 3 && y + h <= high + tall, "{thumb:?} in {pane:?}");
    let (cx, cy) = (x + w / 2, y + h / 2);
    let pixel = |pixels: &[u8]| pixels[(cy * width + cx) * 4..][..4].to_vec();
    app.frame_until(&ms, |pixels| pixel(pixels) != pixel(&before));
    // Once the history stays still, it goes.
    app.describe_until(|d| d.find("scroller", &id).is_none());
    // The pointer along the right edge brings it out; its thumb dragged to
    // the top shows the oldest rows, and nothing is selected.
    assert_eq!(app.ask(&format!("mouse move 0 {cx} {cy}")), "ok");
    app.describe_until(|d| d.find("scroller", &id) == Some(thumb));
    assert_eq!(app.ask(&format!("mouse down 0 {cx} {cy}")), "ok");
    assert_eq!(app.ask(&format!("mouse drag 0 {cx} {}", high)), "ok");
    let held = app.describe_until(|d| d.find("scroller", &id).is_some_and(|t| t[1] < high + tall / 4)).find("scroller", &id).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(app.describe().find("scroller", &id), Some(held), "out while held");
    assert_eq!(app.ask(&format!("mouse up 0 {cx} {}", high)), "ok");
    assert_eq!(app.ask("copy"), "ok");
    app.describe_until(|d| d.find("scroller", &id).is_none());
    app.frame_until(&ms, shows(&top));
    // A press on its track below the thumb shows the next screen of rows.
    let low = high + tall - tall / 8;
    assert_eq!(app.ask(&format!("mouse move 0 {cx} {low}")), "ok");
    app.describe_until(|d| d.find("scroller", &id).is_some());
    assert_eq!(app.ask(&format!("mouse down 0 {cx} {low}")), "ok");
    assert_eq!(app.ask(&format!("mouse up 0 {cx} {low}")), "ok");
    app.describe_until(|d| d.find("scroller", &id).is_none());
    app.frame_until(&ms, shows(&second));
    // On the alternate screen there is no history, and none.
    assert_eq!(app.ask("scroll-to-bottom"), "ok");
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows[0] == "full");
    assert_eq!(app.ask(&format!("wheel {} {} 3", left + wide / 4, high + tall / 2)), "ok");
    assert_eq!(app.ask(&format!("mouse move 0 {cx} {cy}")), "ok");
    std::thread::sleep(Duration::from_millis(300));
    assert!(app.describe().find("scroller", &id).is_none());
}

#[test]
fn a_new_pane_uses_the_workspace_folder_even_after_cd_and_is_looked_at() {
    let ms = Moonship::new();
    let home = ms.dir.join("home");
    let work = home.join("work");
    std::fs::create_dir_all(&work).unwrap();
    // A shell that moved to another folder.
    let first = ms.command(&["open", "--", "sh", "-i"]).current_dir(&home).output().unwrap();
    assert!(first.status.success());
    let first = String::from_utf8(first.stdout).unwrap().trim().to_owned();
    ms.wait_for_screen(&first, at_prompt);
    ms.ok(&["write", &first, "cd ~/work\r"]);
    ms.wait_for_screen(&first, |rows| rows.iter().any(|row| row.ends_with("cd ~/work")) && at_prompt(rows));
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("pane", &first).is_some());
    // ⌘D: a shell on its right, in the workspace folder, looked at.
    assert_eq!(app.ask("new-pane-right"), "ok");
    let layout = wait_for_layout(&ms, |layout| layout.starts_with("split row("));
    let second = layout.split(['(', ':', ',']).nth(3).unwrap().to_owned();
    assert_eq!(layout, format!("split row({first}:1,{second}:1)\nfocus {second}\n"));
    ms.wait_for_screen(&second, at_prompt);
    check_pwd(&ms, &first, &work);
    check_pwd(&ms, &second, &home);
    // ⇧⌘D: one below the one looked at.
    app.describe_until(|d| d.find("pane", &second).is_some());
    assert_eq!(app.ask("new-pane-below"), "ok");
    let layout = wait_for_layout(&ms, |layout| layout.contains("column("));
    assert!(layout.starts_with(&format!("split row({first}:1,column({second}:1,")), "{layout}");
}

// Compare the directories in the shell. A long temporary path can wrap
// at a space before the window has resized the initial 80-column grid.
fn check_pwd(ms: &Moonship, id: &str, folder: &std::path::Path) {
    let path = folder.to_str().unwrap().replace('\'', "'\\''");
    let command = format!("if [ . -ef '{path}' ]; then echo folder-''matches; else pwd; fi\r");
    ms.ok(&["write", id, &command]);
    wait_for_line(ms, id, "folder-matches");
}

#[test]
fn a_folder_given_from_outside_the_window_is_chosen_for_new_work_and_a_project_once_that_starts() {
    let ms = Moonship::new();
    let home = ms.dir.join("home");
    let (dropped, finder, served) = (home.join("dropped"), home.join("finder"), home.join("served folder"));
    for folder in [&dropped, &finder, &served] {
        std::fs::create_dir_all(folder).unwrap();
    }
    std::fs::write(finder.join("notes.txt"), "").unwrap();
    let mut app = AppWindow::open_app(&ms);
    first_shell(&mut app);
    let tabs = |layout: &str| layout.lines().filter(|line| line.starts_with("tab ")).count();
    let count = tabs(&wait_for_layout(&ms, |layout| layout.starts_with("tab ")));
    // The page for new work has each in front, chosen; nothing is started in
    // it, and it is in no list yet.
    let row = |name: &str| format!("local.{}", name.replace(' ', "_"));
    let given = |app: &mut AppWindow, ask: &str, name: &str| {
        assert_eq!(app.ask(ask), "ok");
        let deadline = patience();
        while !app.ask("describe").replace("\\n", "\n").lines().any(|line| line.starts_with("chip project ") && line.ends_with(&format!(" {name}"))) {
            assert!(Instant::now() < deadline, "no page of {name}: {}", app.ask("describe"));
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(app.describe().find("workspace", &row(name)).is_none(), "{name} is a project by itself");
        assert_eq!(tabs(&ms.ok(&["layout"])), count);
    };
    // A folder dropped on the Dock's icon, or opened with the App; a file,
    // with the folder it is in; Finder's service, with a folder chosen, whose
    // name may have a space.
    given(&mut app, &format!("open-with {}", dropped.display()), "dropped");
    given(&mut app, &format!("open-with {}", finder.join("notes.txt").display()), "finder");
    given(&mut app, &format!("serve-folder {}", served.display()), "served folder");
    // The page's button makes it one, with what was chosen begun in it.
    assert_eq!(app.ask("click-on button start"), "ok");
    app.describe_until(|d| d.find("workspace", &row("served folder")).is_some());
    let id = newly_focused(&ms, count + 1);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| !row.is_empty()));
    let count = count + 1;
    // The Dock's menu opens a Terminal: there one is asked for.
    assert_eq!(app.ask("dock-menu"), "ok New Work…\\nNew Tab");
    assert_eq!(app.ask("dock-choose New Tab"), "ok");
    let id = newly_focused(&ms, count + 1);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| !row.is_empty()));
    // What is not there opens nothing.
    assert_eq!(app.ask(&format!("open-with {}", home.join("missing").display())), "ok");
    assert_eq!(app.ask("new-terminal"), "ok");
    let layout = wait_for_layout(&ms, |layout| tabs(layout) > count + 1);
    assert_eq!(tabs(&layout), count + 2, "{layout}");
}

#[test]
fn a_new_tab_in_a_workspace_whose_folder_is_gone_opens_nowhere_else_and_says_so() {
    let ms = Moonship::new();
    let first = open_in(&ms, "gone", &["sh", "-c", "exec cat"]);
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("pane", &first).is_some() && d.find("workspace", "local.gone").is_some());
    std::fs::remove_dir(ms.dir.join("home/gone")).unwrap();
    for way in ["new-terminal", "new-pane-right"] {
        assert_eq!(app.ask(way), "ok");
        app.describe_until(|d| d.find("opening", "failed").is_some());
        key(&mut app, "down", 0x35, 0, ESCAPE);
        app.describe_until(|d| d.find("opening", "failed").is_none());
    }
    assert_eq!(ms.ok(&["layout"]), format!("tab {first}\n"));
    // The Terminal in front goes on.
    assert_eq!(app.ask("commit still here"), "ok");
    ms.wait_for_screen(&first, |rows| rows.iter().any(|row| row.contains("still here")));
}

#[test]
#[ignore = "builds the previous version the first time: cargo test --test e2e -- --ignored previous_version"]
fn a_new_pane_under_a_core_of_before_opens_as_a_terminal_of_its_own_previous_version() {
    let ms = Moonship::new();
    let old = version_at(BEFORE_BESIDE);
    let opened = ms.command_from(&old, &["open", "--", "sh", "-i"]).output().unwrap();
    let first = String::from_utf8(opened.stdout).unwrap().trim().to_owned();
    ms.wait_for_screen(&first, at_prompt);
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("pane", &first).is_some());
    // The Core refuses to open it beside: it opens as a Tab, looked at.
    assert_eq!(app.ask("new-pane-right"), "ok");
    let layout = wait_for_layout(&ms, |layout| layout.lines().count() == 3);
    let second = layout.lines().nth(1).unwrap().strip_prefix("tab ").unwrap().to_owned();
    assert_eq!(layout, format!("tab {first}\ntab {second}\nfocus {second}\n"));
}

#[test]
fn a_shell_the_app_opens_reads_the_users_startup_files_whatever_launchd_gave_it() {
    let ms = Moonship::new();
    // The user's zsh adds a folder of their own to the PATH, as the
    // installers of agents do, in a folder no system PATH has; and a
    // program of that name there, which no agent is.
    let home = ms.dir.join("home");
    let tools = home.join("tools-of-their-own");
    std::fs::create_dir_all(&tools).unwrap();
    std::fs::write(home.join(".zshrc"), "export PATH=\"$HOME/tools-of-their-own:$PATH\"\n").unwrap();
    let stand_in = tools.join("moonship-stand-in-7f3a");
    std::fs::write(&stand_in, "#!/bin/sh\necho stand-in ran\n").unwrap();
    crate::versions::stand_ins::ready_to_run(&stand_in);
    std::fs::set_permissions(&stand_in, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    // The App as launchd starts it from the Finder: the bare PATH, zsh.
    // The system-wide installations it then looks in besides are the
    // test's own folder, empty: no agent of this computer's is asked.
    let mut app = AppWindow::attend(ms.command(&["app", "--control"]).env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin").env("SHELL", "/bin/zsh").env_remove("ZDOTDIR"));
    app.describe();
    // ⌘T: the shell finds what the user's startup files put on the PATH.
    assert_eq!(app.ask("new-terminal"), "ok");
    let layout = wait_for_layout(&ms, |layout| layout.starts_with("tab "));
    let id = layout.lines().next().unwrap().strip_prefix("tab ").unwrap().to_owned();
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.trim_end().ends_with('%')));
    ms.ok(&["write", &id, "moonship-stand-in-7f3a\r"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"stand-in ran"));
}

#[test]
fn select_all_copies_the_whole_terminal_its_history_too() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "stty -echo; read x; printf '\\033[?25l'; seq 1 30; printf 'a line long enough to wrap: 0123456789'; read y"]);
    ms.ok(&["resize", &id, "20", "5"]);
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.ends_with("6789")));
    let (cw, ch) = Picture::render(&ms, &id, 20, 5).cell;
    let mut app = AppWindow::open(&ms, &id);
    let (width, _, before) = app.frame(&ms);
    // ⌘A: every cell shown is drawn selected, a cell's top left pixel
    // holding no ink.
    assert_eq!(app.ask("select-all"), "ok");
    let corner = |pixels: &[u8], row: usize, col: usize| pixels[(row * ch * width + col * cw) * 4..][..4].to_vec();
    let (_, _, selected) = app.frame_until(&ms, |pixels| corner(pixels, 0, 0) != corner(&before, 0, 0));
    let highlight = corner(&selected, 0, 0);
    assert!((0..5).all(|row| (0..20).all(|col| corner(&selected, row, col) == highlight)));
    // ⌘C: every line, the history's too, the one autowrap made rows of
    // whole.
    let lines: Vec<String> = (1..=30).map(|n| n.to_string()).collect();
    let all = format!("{}\na line long enough to wrap: 0123456789", lines.join("\n"));
    // (After the empty line the return echoes, if it comes before `stty`.)
    let copied = app.ask("copy");
    assert_eq!(copied.strip_prefix("ok ").unwrap().trim_start_matches("\\n"), all.replace('\n', "\\n"));
    // A click selects nothing again.
    assert_eq!(app.ask(&format!("click {} {}", cw / 2, ch / 2)), "ok");
    app.frame_until(&ms, |pixels| corner(pixels, 0, 0) == corner(&before, 0, 0));
}

#[test]
#[ignore = "builds the previous version the first time: cargo test --test e2e -- --ignored previous_version"]
fn select_all_under_a_core_of_before_copies_what_is_shown_previous_version() {
    let ms = Moonship::new();
    let old = version_at(BEFORE_TEXT);
    let opened = ms.command_from(&old, &["open", "--", "sh", "-c", "stty -echo; seq 1 30; printf end; read y"]).output().unwrap();
    let id = String::from_utf8(opened.stdout).unwrap().trim().to_owned();
    ms.wait_for_screen(&id, |rows| rows.contains(&"end"));
    let mut app = AppWindow::open(&ms, &id);
    app.frame(&ms);
    // The Core refuses to tell the whole: what the window shows is copied,
    // and the pasteboard is never emptied.
    assert_eq!(app.ask("select-all"), "ok");
    let shown = ms.ok(&["read", &id]).trim_end().replace('\n', "\\n");
    assert_eq!(app.ask("copy"), format!("ok {shown}"));
}

#[test]
#[ignore = "builds the previous version the first time: cargo test --test e2e -- --ignored previous_version"]
fn the_bundles_build_of_before_select_all_hands_off_or_starts_this_core_previous_version() {
    for crash in [false, true] {
        let ms = Moonship::new();
        ms.install(&std::fs::read(version_at(BEFORE_TEXT)).unwrap());
        let shell = ms.open(&["sh", "-i"]);
        let busy = ms.open(&["sh", "-c", "i=0; while :; do i=$((i+1)); echo tick $i; sleep 0.1; done"]);
        ms.wait_for_screen(&shell, at_prompt);
        ms.ok(&["write", &shell, "echo before\r"]);
        ms.wait_for_screen(&shell, |rows| rows.contains(&"before"));
        ms.wait_for_screen(&busy, |rows| rows.iter().any(|row| row.starts_with("tick ")));
        let old = executable_inode(ms.core_pid().trim());
        // This version takes over: asked, or as that Keeper starts the Core
        // anew from the binary now at its path.
        ms.install_update();
        match crash {
            false => drop(ms.ok(&["handoff"])),
            true => ms.crash_core(),
        }
        ms.wait_for_screen(&shell, |rows| rows.contains(&"before"));
        let new = std::fs::metadata(ms.dir.join("moonship")).unwrap();
        assert_eq!(executable_inode(ms.core_pid().trim()), std::os::unix::fs::MetadataExt::ino(&new), "crash {crash}");
        assert_ne!(old, std::os::unix::fs::MetadataExt::ino(&new));
        // The shell still answers, the program still runs, and what is new
        // in this version answers too.
        ms.ok(&["write", &shell, "echo after\r"]);
        ms.wait_for_screen(&shell, |rows| rows.contains(&"after"));
        let tick = |rows: &[&str]| rows.iter().rev().find_map(|row| row.strip_prefix("tick ").and_then(|n| n.parse::<u32>().ok()));
        let now = tick(&ms.ok(&["read", &busy]).lines().collect::<Vec<_>>()).unwrap();
        ms.wait_for_screen(&busy, |rows| tick(rows).is_some_and(|n| n > now + 2));
        assert!(ms.ok(&["find", &shell, "after"]).starts_with(|c: char| c.is_ascii_digit()));
    }
}

#[test]
fn a_file_dropped_on_a_pane_is_pasted_there_as_its_path_escaped_for_a_shell() {
    let ms = Moonship::new();
    // Two programs side by side, the left one looked at; the right one
    // asked for bracketed paste.
    let left = ms.open(&["sh", "-c", "stty raw -echo; printf 'left\\r\\n'; exec cat -v"]);
    let right = ms.open(&["sh", "-c", "printf '\\033[?2004h'; stty raw -echo; printf 'right\\r\\n'; exec cat -v"]);
    ms.ok(&["join", &right, &left, "right"]);
    ms.ok(&["focus", &left]);
    ms.wait_for_screen(&right, |rows| rows[0] == "right");
    let mut app = AppWindow::open_app(&ms);
    let described = app.describe_until(|d| d.find("pane", &right).is_some());
    let (x, y) = described.center("pane", &right);
    // A file with what a shell would take otherwise in its name, and text:
    // pasted where they were dropped, as Ghostty pastes them.
    assert_eq!(app.ask(&format!("drop {x} {y}\tfile:/tmp/a b(1)$&.png\ttext:hello")), "ok");
    ms.wait_for_screen(&right, |rows| {
        rows[1..].concat().trim_end() == "^[[200~/tmp/a\\ b\\(1\\)\\$\\&.png hello^[[201~"
    });
    assert_eq!(ms.ok(&["read", &left]).lines().nth(1), Some(""));
}

/// The version `app` tells.
#[cfg(target_os = "macos")]
fn bundle_version(app: &std::path::Path) -> String {
    let out = Command::new("plutil").args(["-extract", "CFBundleShortVersionString", "raw", "-o", "-"]).arg(app.join("Contents/Info.plist")).output().unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// The inodes of the files process `pid` runs: its executable among them.
#[cfg(target_os = "macos")]
fn running_files(pid: &str) -> Vec<String> {
    let out = Command::new("lsof").args(["-a", "-p", pid, "-d", "txt", "-F", "i"]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).lines().filter_map(|line| line.strip_prefix('i')).map(str::to_owned).collect()
}

#[cfg(target_os = "macos")]
#[test]
fn an_update_takes_the_place_of_the_app_and_every_terminal_lives_on() {
    use std::os::unix::fs::MetadataExt;
    let ms = Moonship::new();
    let applications = ms.dir.join("Applications");
    let installed = applications.join("Moonship.app");
    let current = version!();
    make_bundle(&installed, current, BUNDLE_ID);
    let binary = installed.join("Contents/MacOS/moonship");
    let release = ms.dir.join("release");
    std::fs::create_dir_all(&release).unwrap();
    let feed = release.join("update.txt");
    let archive = release.join("Moonship.zip");
    // The Moonship of the bundle, which tests point at a feed of their own,
    // trusting what is signed ad hoc as Moonship, as a build BGN Research
    // did not sign may be.
    let update = |args: &[&str]| {
        let out = ms
            .command_from(&binary, args)
            .env("MOONSHIP_UPDATE_FEED", format!("file://{}", feed.display()))
            .env("MOONSHIP_UPDATE_TRUST", format!("identifier \"{BUNDLE_ID}\""))
            .output()
            .unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
    };
    // A release as the feed tells of it.
    let publish = |told: &str, version: &str, identifier: &str| {
        let app = release.join("Moonship.app");
        make_bundle(&app, version, identifier);
        let _ = std::fs::remove_file(&archive);
        let zipped = Command::new("ditto").args(["-c", "-k", "--keepParent"]).arg(&app).arg(&archive).status().unwrap();
        assert!(zipped.success());
        std::fs::write(&feed, format!("version {told}\nurl file://{}\nnotes for a later version to read\n", archive.display())).unwrap();
        app
    };
    let opened = ms.command_from(&binary, &["open", "--", "sh", "-c", "echo before; exec sleep 600"]).output().unwrap();
    let id = String::from_utf8(opened.stdout).unwrap().trim().to_owned();
    ms.wait_for_screen(&id, |rows| rows.contains(&"before"));
    let keeper = std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap().trim().to_owned();
    let left = || {
        let mut names: Vec<_> = std::fs::read_dir(&applications).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    };
    let untouched = |why: &str| {
        assert_eq!(bundle_version(&installed), current, "{why}");
        assert_eq!(left(), ["Moonship.app"], "{why}");
        ms.wait_for_screen(&id, |rows| rows.contains(&"before"));
    };

    let skill = ms.dir.join("home/.agents/skills/moonship/SKILL.md");
    std::fs::create_dir_all(skill.parent().unwrap()).unwrap();
    std::fs::write(&skill, include_str!("../skills/moonship-v2.md")).unwrap();

    // Nothing newer: nothing is fetched.
    publish(current, current, BUNDLE_ID);
    let (ok, said) = update(&["update", "--check"]);
    assert!(ok && said.contains("newest"), "{said}");
    let (ok, said) = update(&["update"]);
    assert!(ok && said.contains("newest"), "{said}");
    untouched("nothing newer");
    // A feed that tells of a newer version than it gives: this very one.
    publish("99.0.0", current, BUNDLE_ID);
    let (ok, said) = update(&["update"]);
    assert!(!ok && said.contains("not newer"), "{said}");
    untouched("not newer");
    publish("99.0.0", "98.0.0", BUNDLE_ID);
    let (ok, said) = update(&["update"]);
    assert!(!ok && said.contains("differs from the requested"), "{said}");
    untouched("different signed version");
    // One signed as another app.
    publish("99.0.0", "99.0.0", "com.example.other");
    let (ok, said) = update(&["update"]);
    assert!(!ok && said.contains("not signed"), "{said}");
    untouched("another's");
    // One changed after it was signed.
    let app = publish("99.0.0", "99.0.0", BUNDLE_ID);
    std::fs::write(app.join("Contents/MacOS/added"), "x").unwrap();
    let _ = std::fs::remove_file(&archive);
    assert!(Command::new("ditto").args(["-c", "-k", "--keepParent"]).arg(&app).arg(&archive).status().unwrap().success());
    let (ok, said) = update(&["update"]);
    assert!(!ok && said.contains("not signed"), "{said}");
    untouched("changed");
    // One cut short on its way.
    publish("99.0.0", "99.0.0", BUNDLE_ID);
    let whole = std::fs::read(&archive).unwrap();
    std::fs::write(&archive, &whole[..whole.len() / 2]).unwrap();
    let (ok, said) = update(&["update"]);
    assert!(!ok, "{said}");
    untouched("cut short");
    // A build not signed by BGN Research, told no feed: it updates by hand.
    let out = ms.command_from(&binary, &["update"]).env_remove("MOONSHIP_UPDATE_FEED").env_remove("MOONSHIP_UPDATE_TRUST").output().unwrap();
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("by hand"));
    untouched("by hand");

    // A newer one, as it should be: it takes the bundle's place, and the
    // Keeper takes it on with the Terminal it holds.
    publish("99.0.0", "99.0.0", BUNDLE_ID);
    let (ok, said) = update(&["update", "--check"]);
    assert!(ok && said.contains("99.0.0"), "{said}");
    assert_eq!(std::fs::read_to_string(&skill).unwrap(), include_str!("../skills/moonship-v2.md"));
    let before = std::fs::metadata(&binary).unwrap().ino().to_string();
    assert!(running_files(&keeper).contains(&before));
    let (ok, said) = update(&["update"]);
    assert!(ok, "{said}");
    assert_eq!(bundle_version(&installed), "99.0.0");
    assert_eq!(std::fs::read_to_string(&skill).unwrap(), include_str!("../skills/moonship-v14.md"));
    // The one before stays beside it, whole, until a window of the new one has
    // drawn, and is no second Moonship to the system.
    let before_it = format!("Moonship {current} (before the update).bundle");
    assert_eq!(left(), [before_it.as_str(), "Moonship.app"]);
    assert_eq!(bundle_version(&applications.join(&before_it)), current);
    let after = std::fs::metadata(&binary).unwrap().ino().to_string();
    let deadline = patience();
    while !running_files(&keeper).contains(&after) {
        assert!(Instant::now() < deadline, "the Keeper never took the new version on");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!running_files(&keeper).contains(&before));
    assert_eq!(std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap().trim(), keeper);
    ms.wait_for_screen(&id, |rows| rows.contains(&"before"));
    assert_eq!(ms.ok(&["layout"]), format!("tab {id}\n"));
}

/// Somebody asks for it from elsewhere, as from a phone: the Core brings the
/// new Moonship and tells how it goes, and the window that is open here goes
/// on as it with nobody at it.
#[cfg(target_os = "macos")]
#[test]
fn an_update_asked_for_from_elsewhere_is_brought_by_the_core_and_the_window_goes_on_as_it_by_itself() {
    let ms = Moonship::new();
    let installed = ms.dir.join("Applications/Moonship.app");
    make_bundle(&installed, version!(), BUNDLE_ID);
    let binary = installed.join("Contents/MacOS/moonship");
    let release = ms.dir.join("release");
    std::fs::create_dir_all(&release).unwrap();
    publish_release(&release, "99.0.0", "99.0.0", BUNDLE_ID);
    let env = [
        ("MOONSHIP_UPDATE_FEED", format!("file://{}", release.join("update.txt").display())),
        ("MOONSHIP_UPDATE_TRUST", format!("identifier \"{BUNDLE_ID}\"")),
    ];
    write_settings(&ms, "updates = check\n");
    let opened = ms.command_from(&binary, &["open", "--", "sh", "-c", "echo before; exec sleep 600"]).envs(env.clone()).output().unwrap();
    let id = String::from_utf8(opened.stdout).unwrap().trim().to_owned();
    let keeper = std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap();
    let mut app = AppWindow::open_app_from(&ms, &binary, &env);
    app.describe_until(|d| d.find("tab", &id).is_some());

    let told = brought::brought(&ms.dir.join("run"), "");
    assert!(told.contains(r#""to":"99.0.0""#) && told.contains(r#""state":"done""#), "{told}");
    assert_eq!(bundle_version(&installed), "99.0.0");
    let canonical = std::fs::canonicalize(&installed).unwrap().display().to_string();
    let deadline = patience();
    while app.ask("relaunched").trim_start_matches("ok").trim() != canonical {
        assert!(Instant::now() < deadline, "the window never went on as the new version");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap(), keeper);
    ms.wait_for_screen(&id, |rows| rows.contains(&"before"));
    // Nothing of it stands among the Terminals.
    assert_eq!(ms.ok(&["layout"]), format!("tab {id}\n"));
}

/// A Moonship that is one program alone, as a window puts it on a server:
/// that program, and the list of a release beside it, which is not signed.
fn alone(ms: &Moonship) -> (PathBuf, PathBuf) {
    let program = ms.dir.join("home/.local/lib/moonship/bin/moonship");
    std::fs::create_dir_all(program.parent().unwrap()).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_moonship"), &program).unwrap();
    let release = ms.dir.join("release");
    std::fs::create_dir_all(&release).unwrap();
    let list = release.join("servers.txt");
    std::fs::write(&list, include_str!("data/alone/servers.txt").replace("99.0.0", "99.0.1")).unwrap();
    std::fs::write(release.join("servers.txt.sig"), include_bytes!("data/alone/servers.txt.sig")).unwrap();
    for name in ["linux-x86_64", "linux-aarch64", "macos-arm64"] {
        std::fs::write(release.join(format!("moonship-server-{name}.gz")), include_bytes!("data/alone/moonship-server.gz")).unwrap();
    }
    (program, list)
}

/// What that program does with `args`, its releases those of `list`: whether
/// it went well, and all it said.
fn run_alone(ms: &Moonship, (program, list): &(PathBuf, PathBuf), args: &[&str]) -> (bool, String) {
    let out = ms
        .command_from(program, args)
        .env("MOONSHIP_UPDATE_FEED", format!("file://{}", list.display()))
        .env("MOONSHIP_UPDATE_TRUST", include_str!("data/alone/key.pem"))
        // What is out comes by itself at once.
        .env("MOONSHIP_TEST_PUBLIC", "0")
        .output()
        .unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
}

/// It becomes the next one by the signed list that every release has, and by
/// no other (`updates`).
#[test]
fn a_list_that_somebody_changed_brings_a_program_alone_nothing() {
    let ms = Moonship::new();
    let lone = alone(&ms);
    let run = |args: &[&str]| run_alone(&ms, &lone, args);
    let (ok, said) = run(&["update"]);
    assert!(!ok && said.contains("not signed as Moonship"), "{said}");
    assert!(run(&["--version"]).1.contains(version!()));
    std::fs::write(&lone.1, include_str!("data/alone/servers.txt")).unwrap();
    let (ok, said) = run(&["update", "--check"]);
    assert!(ok && said.contains("99.0.0"), "{said}");
}

/// Exercise the actual publisher, including a change beyond the first
/// block of an existing resource. Missing downloads prove which path won.
#[cfg(target_os = "macos")]
#[test]
fn the_updater_uses_only_the_delta_and_falls_back_to_xz_then_zip() {
    use std::fs;
    use std::path::Path;
    let ms = Moonship::new();
    let installed = ms.dir.join("Applications/Moonship.app");
    let current = version!();
    let release = ms.dir.join("release");
    let next = release.join("Moonship.app");
    let binary = installed.join("Contents/MacOS/moonship");
    let feed = release.join("update.txt");
    let resource = "Contents/Resources/data";
    let prepare = |path: &Path, version: &str, total| {
        make_bundle(path, version, BUNDLE_ID);
        fs::create_dir_all(path.join("Contents/Resources")).unwrap();
        fs::write(path.join(resource), vec![42; total]).unwrap();
        let signed = Command::new("codesign").args(["--force", "--sign", "-", "--identifier", BUNDLE_ID]).arg(path).output().unwrap();
        assert!(signed.status.success(), "{}", String::from_utf8_lossy(&signed.stderr));
    };
    fs::create_dir_all(&release).unwrap();
    let reset = || prepare(&installed, current, 65_536);
    reset();
    prepare(&next, "99.0.0", 131_073);
    let patch = release.join("change");
    let generate = |out: &Path| {
        let tool = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/update-delta.py");
        let made = Command::new("/usr/bin/python3").arg("-I").arg(tool).arg(&installed).arg(&next).arg(out).output().unwrap();
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    };
    generate(&patch);
    let compact = release.join("full.tar.xz");
    let zip = release.join("legacy.zip");
    let describe = |path: &Path| {
        let bytes = fs::metadata(path).unwrap().len();
        let hash = Command::new("/usr/bin/shasum").args(["-a", "256"]).arg(path).output().unwrap();
        let text = String::from_utf8(hash.stdout).unwrap();
        format!("{bytes} {} file://{}", &text[..64], path.display())
    };
    let publish = |extra: &str| {
        fs::write(&feed, format!("version 99.0.0\nurl file://{}\n{extra}\n", zip.display())).unwrap();
    };
    let update = |args: &[&str]| {
        ms.command_from(&binary, args)
            .env("MOONSHIP_UPDATE_FEED", format!("file://{}", feed.display()))
            .env("MOONSHIP_UPDATE_TRUST", format!("identifier \"{BUNDLE_ID}\""))
            .output().unwrap()
    };
    let run = || {
        let out = update(&["update"]);
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(bundle_version(&installed), "99.0.0");
        assert_eq!(fs::read(installed.join(resource)).unwrap(), fs::read(next.join(resource)).unwrap());
    };
    // There is no archive. The update must reconstruct the signed app
    // without the old ZIP, even if the feed lists another delta last.
    let base = describe(&binary).split_whitespace().nth(1).unwrap().to_owned();
    let valid = describe(&patch);
    publish(&format!("delta {current} {base} {valid}\ndelta 0.0.1 {base} {valid}"));
    assert!(update(&["update", "--check"]).status.success());
    assert_eq!(bundle_version(&installed), current);
    run();

    reset();
    // A valid patch from a different version must not be used.
    publish(&format!("delta 0.0.1 {base} {valid}"));
    assert!(!update(&["update"]).status.success());
    assert_eq!(bundle_version(&installed), current);
    // A different build of the same version must skip the patch too.
    publish(&format!("delta {current} {} {valid}", "0".repeat(64)));
    assert!(!update(&["update"]).status.success());
    assert_eq!(bundle_version(&installed), current);
    // A bad checksum must reject even an otherwise valid update.
    let bad = format!("{} {} file://{}", fs::metadata(&patch).unwrap().len(), "0".repeat(64), patch.display());
    publish(&format!("delta {current} {base} {bad}"));
    assert!(!update(&["update"]).status.success());
    assert_eq!(bundle_version(&installed), current);

    // Corrupt a block, then advertise the corrupted file's true hash.
    // A fresh extraction from xz must work without a ZIP.
    fs::write(&patch, b"broken").unwrap();
    assert!(Command::new("/usr/bin/tar").arg("-C").arg(&release).arg("-cJf").arg(&compact).arg("Moonship.app").status().unwrap().success());
    publish(&format!("delta {current} {base} {}\nxz {}", describe(&patch), describe(&compact)));
    run();

    reset();
    let xz = describe(&compact);
    fs::write(&compact, b"truncated").unwrap();
    assert!(Command::new("ditto").args(["-c", "-k", "--keepParent"]).arg(&next).arg(&zip).status().unwrap().success());
    publish(&format!("delta {current} {base} {valid}\nxz {xz}"));
    run();

    reset();
    // Additions, removals or a different link structure require a
    // full archive. No unusable patch should be offered.
    fs::write(next.join("Contents/Resources/added"), "x").unwrap();
    let absent = release.join("absent");
    generate(&absent);
    assert!(!absent.exists());
}

/// Publishes a release in `release`, as a feed there tells of it: an app
/// telling `version`, signed as `identifier`, the feed telling `told`.
#[cfg(target_os = "macos")]
fn publish_release(release: &std::path::Path, told: &str, version: &str, identifier: &str) {
    let (app, archive) = (release.join("Moonship.app"), release.join("Moonship.zip"));
    make_bundle(&app, version, identifier);
    let _ = std::fs::remove_file(&archive);
    assert!(Command::new("ditto").args(["-c", "-k", "--keepParent"]).arg(&app).arg(&archive).status().unwrap().success());
    std::fs::write(release.join("update.txt"), format!("version {told}\nurl file://{}\n", archive.display())).unwrap();
}

impl AppWindow {
    /// The App of `binary`, with more in its environment. What comes by itself
    /// comes at once, as if it had been out for long.
    fn open_app_from(ms: &Moonship, binary: &std::path::Path, env: &[(&str, String)]) -> AppWindow {
        let mut command = ms.command_from(binary, &["app", "--control"]);
        command.env("MOONSHIP_TEST_PUBLIC", "0").envs(env.iter().map(|(name, value)| (*name, value)));
        AppWindow::attend(&mut command)
    }
}

#[test]
fn installed_release_notes_work_offline_keep_focus_and_remember_the_read_version() {
    let ms = Moonship::new();
    let mut app = AppWindow::open_app(&ms);
    first_shell(&mut app);
    app.settles();
    assert_eq!(notice(&mut app), None);
    drop(app);
    let id = ms.open(&["sh", "-c", "stty raw -echo; printf ready; exec cat -v"]);
    ms.ok(&["focus", &id]);
    // Whoever begins with this version has nothing to catch up on. Whoever
    // had another one is told, also if it never kept which: before 0.17
    // that was kept only once the notes had been read.
    let news = concat!("What’s new in ", version!());
    let read = ms.dir.join("state/release-read");
    assert_eq!(std::fs::read_to_string(&read).unwrap(), version!());
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("pane", &id).is_some());
    app.settles();
    assert_eq!(notice(&mut app), None);
    drop(app);
    std::fs::write(&read, "0.1.0").unwrap();
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("pane", &id).is_some());
    notice_until(&mut app, news);
    drop(app);
    std::fs::remove_file(&read).unwrap();
    let deadline = patience();
    while !ms.dir.join("state/restore").exists() {
        assert!(Instant::now() < deadline, "the Terminals are never saved");
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("pane", &id).is_some());
    let shown = notice_until(&mut app, news);
    assert!(app.ask("menus").contains("What’s New"));
    app.click_at(shown.center("button", "notice"));
    let notes = app.describe_until(|d| d.find("notes", "installed").is_some());
    assert!(notes.find("release", version!()).is_some());
    assert!(notes.find("notes", "install").is_none());
    assert_eq!(app.ask("links").trim(), "ok");
    app.click_at(notes.center("notes", "github"));
    assert_eq!(app.ask("links"), "ok https://github.com/burakgon/moonship/releases");
    key(&mut app, "down", 0x07, 0, ["x", "x", "X"]);
    key(&mut app, "down", 0x77, 0, ["", "", ""]);
    let oldest = include_str!("../../../CHANGELOG.md").lines()
        .filter_map(|line| line.strip_prefix("## ")?.split_whitespace().next())
        .take(6).last().unwrap();
    // The end is the oldest one's, whose title may be many pages up: one release's
    // notes can run to thousands of words.
    let mut end = app.describe();
    for _ in 0..60 {
        if end.find("release", oldest).is_some() {
            break;
        }
        assert!(end.0.iter().all(|(kind, ..)| kind != "release"), "another release ends the notes");
        key(&mut app, "down", 0x74, 0, ["", "", ""]);
        end = app.describe();
    }
    assert!(end.find("release", oldest).is_some());
    key(&mut app, "down", 0x35, 0, ["", "", ""]);
    assert!(app.describe().find("notes", "installed").is_none());
    key(&mut app, "down", 0x0b, 0, ["b", "b", "B"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"readyb"));
    drop(app);
    let mut app = AppWindow::open_app(&ms);
    let shown = app.describe_until(|d| d.find("pane", &id).is_some());
    assert!(shown.find("notes", "installed").is_none());
    app.settles();
    assert_eq!(notice(&mut app), None);
    assert_eq!(app.ask("command 80"), "ok");
    let card = app.describe();
    app.click_at(card.center("notes", "close"));
    assert!(app.describe().find("notes", "installed").is_none());
}

#[cfg(target_os = "macos")]
#[test]
fn an_external_update_explains_both_versions_without_interrupting_a_draft() {
    let ms = Moonship::new();
    write_settings(&ms, "updates = off\n");
    let installed = ms.dir.join("Applications/Moonship.app");
    let binary = installed.join("Contents/MacOS/moonship");
    let current = version!();
    make_bundle(&installed, current, BUNDLE_ID);
    let env = [
        ("MOONSHIP_UPDATE_FEED", format!("file://{}/offline", ms.dir.display())),
        ("MOONSHIP_UPDATE_TRUST", format!("identifier \"{BUNDLE_ID}\"")),
    ];
    let id = ms.open(&["sh", "-c", "stty raw -echo; printf ready; exec cat -v"]);
    let mut app = AppWindow::open_app_from(&ms, &binary, &env);
    app.describe_until(|d| d.find("pane", &id).is_some());
    assert_eq!(app.ask("focus in"), "ok");
    app.ask("commit draft");
    ms.wait_for_screen(&id, |rows| rows.contains(&"readydraft"));
    app.ask("command 80");
    app.describe_until(|d| d.find("notes", "installed").is_some());
    app.ask("focus out");

    // An external install happens with the offline history already open.
    std::fs::rename(&installed, ms.dir.join("previous.app")).unwrap();
    make_bundle(&installed, "99.0.0", BUNDLE_ID);
    assert!(Command::new("plutil")
        .args(["-insert", "BGNMoonshipReleaseNotes", "-string", "## 99.0.0\n- New offline notes.\n"])
        .arg(installed.join("Contents/Info.plist")).status().unwrap().success());
    assert!(Command::new("codesign").args(["--force", "--sign", "-", "--identifier", BUNDLE_ID])
        .arg(&installed).output().unwrap().status.success());
    app.ask("focus in");
    let changed = app.describe_until(|d| d.find("notes", "replaced").is_some());
    assert!(changed.find("release", "99.0.0").is_some());
    assert!(changed.find("release", current).is_none());
    assert!(changed.find("notes", "install").is_none());
    assert!(changed.find("notes", "check").is_none());
    assert_eq!(app.ask("relaunched").trim(), "ok");
    // Closing is still the safe default. Neither focus nor Check may restart.
    key(&mut app, "down", 0x24, 0, ["\r", "\r", "\r"]);
    app.ask("commit -kept");
    ms.wait_for_screen(&id, |rows| rows.contains(&"readydraft-kept"));
    app.ask("check-updates");
    let changed = app.describe_until(|d| d.find("notes", "replaced").is_some());
    assert_eq!(app.ask("relaunched").trim(), "ok");
    app.click_at(changed.center("notes", "restart"));
    notice_until(&mut app, "Restart to finish");
    assert!(app.ask("relaunched").contains("Applications/Moonship.app"));
    ms.wait_for_screen(&id, |rows| rows.contains(&"readydraft-kept"));
}

#[cfg(target_os = "macos")]
#[test]
fn the_cli_handoff_retires_a_pending_offer_without_a_focus_change_and_restart_rechecks_trust() {
    let ms = Moonship::new();
    let installed = ms.dir.join("Applications/Moonship.app");
    let binary = installed.join("Contents/MacOS/moonship");
    make_bundle(&installed, version!(), BUNDLE_ID);
    let release = ms.dir.join("release");
    publish_release(&release, "99.0.0", "99.0.0", BUNDLE_ID);
    let env = [
        ("MOONSHIP_UPDATE_FEED", format!("file://{}", release.join("update.txt").display())),
        ("MOONSHIP_UPDATE_TRUST", format!("identifier \"{BUNDLE_ID}\"")),
    ];
    let mut app = AppWindow::open_app_from(&ms, &binary, &env);
    app.ask("focus in");
    notice_until(&mut app, "Update 99.0.0");
    publish_release(&release, "99.9.0", "99.9.0", BUNDLE_ID);
    let out = ms.command_from(&binary, &["update"]).envs(env).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(bundle_version(&installed), "99.9.0");
    let status = notice_until(&mut app, "Restart · 99.9.0");
    assert!(status.find("notes", "replaced").is_none());
    app.click_at(status.center("button", "notice"));
    let changed = app.describe_until(|d| d.find("notes", "restart").is_some());
    assert!(changed.find("notes", "install").is_none());
    assert_eq!(app.ask("relaunched").trim(), "ok");
    // A different signature between review and restart must never launch.
    std::fs::rename(&installed, ms.dir.join("valid.app")).unwrap();
    make_bundle(&installed, "99.9.0", "com.example.another");
    app.click_at(changed.center("notes", "restart"));
    let rejected = app.describe_until(|d| d.find("notes", "failed").is_some());
    assert!(rejected.find("notes", "restart").is_none());
    assert_eq!(app.ask("relaunched").trim(), "ok");
}

#[cfg(target_os = "macos")]
#[test]
fn quitting_an_old_window_cannot_install_over_a_newer_app() {
    let ms = Moonship::new();
    let installed = ms.dir.join("Applications/Moonship.app");
    let binary = installed.join("Contents/MacOS/moonship");
    make_bundle(&installed, version!(), BUNDLE_ID);
    let release = ms.dir.join("release");
    publish_release(&release, "99.0.0", "99.0.0", BUNDLE_ID);
    let env = [
        ("MOONSHIP_UPDATE_FEED", format!("file://{}", release.join("update.txt").display())),
        ("MOONSHIP_UPDATE_TRUST", format!("identifier \"{BUNDLE_ID}\"")),
    ];
    let mut app = AppWindow::open_app_from(&ms, &binary, &env);
    // Fetched, and waiting.
    notice_until(&mut app, "Update 99.0.0");
    // A Finder replacement can happen after the download, before quit.
    std::fs::rename(&installed, ms.dir.join("previous.app")).unwrap();
    make_bundle(&installed, "99.9.0", BUNDLE_ID);
    assert_eq!(app.ask("quit"), "");
    assert!(app.child.wait().unwrap().success());
    assert_eq!(bundle_version(&installed), "99.9.0");
}

/// It waits for the App to quit, and is asked for once more then: it may have
/// been taken back since it came.
#[cfg(target_os = "macos")]
#[test]
fn what_was_taken_back_or_cannot_be_asked_for_is_not_installed_as_the_app_quits() {
    let ms = Moonship::new();
    let installed = ms.dir.join("Applications/Moonship.app");
    let binary = installed.join("Contents/MacOS/moonship");
    make_bundle(&installed, version!(), BUNDLE_ID);
    let release = ms.dir.join("release");
    let env = [
        ("MOONSHIP_UPDATE_FEED", format!("file://{}", release.join("update.txt").display())),
        ("MOONSHIP_UPDATE_TRUST", format!("identifier \"{BUNDLE_ID}\"")),
    ];
    let came = ms.dir.join("home/Library/Caches/com.bgnresearch.moonship/updates/99.0.0");
    let quits_after = |change: &dyn Fn()| {
        publish_release(&release, "99.0.0", "99.0.0", BUNDLE_ID);
        let mut app = AppWindow::open_app_from(&ms, &binary, &env);
        notice_until(&mut app, "Update 99.0.0");
        change();
        assert_eq!(app.ask("quit"), "");
        assert!(app.child.wait().unwrap().success());
        bundle_version(&installed)
    };
    // Nobody answers: it stays for the next time.
    assert_eq!(quits_after(&|| std::fs::remove_file(release.join("update.txt")).unwrap()), version!());
    assert!(came.exists());
    // The one before is the newest again.
    assert_eq!(quits_after(&|| publish_release(&release, version!(), version!(), BUNDLE_ID)), version!());
    assert!(!came.exists());
}

/// A press is for what was offered. An App that stands open for days offers what
/// it has, which may have been taken back since.
#[cfg(target_os = "macos")]
#[test]
fn what_was_taken_back_since_it_came_is_not_installed_by_a_press() {
    let ms = Moonship::new();
    let installed = ms.dir.join("Applications/Moonship.app");
    let binary = installed.join("Contents/MacOS/moonship");
    make_bundle(&installed, version!(), BUNDLE_ID);
    let release = ms.dir.join("release");
    let env = [
        ("MOONSHIP_UPDATE_FEED", format!("file://{}", release.join("update.txt").display())),
        ("MOONSHIP_UPDATE_TRUST", format!("identifier \"{BUNDLE_ID}\"")),
    ];
    let came = ms.dir.join("home/Library/Caches/com.bgnresearch.moonship/updates/99.0.0");
    publish_release(&release, "99.0.0", "99.0.0", BUNDLE_ID);
    let mut app = AppWindow::open_app_from(&ms, &binary, &env);
    let shown = notice_until(&mut app, "Update 99.0.0");
    app.click_at(shown.center("button", "notice"));
    let offer = app.describe_until(|d| d.find("notes", "install").is_some());
    // The one before is the newest again.
    publish_release(&release, version!(), version!(), BUNDLE_ID);
    app.click_at(offer.center("notes", "install"));
    let after = app.describe_until(|d| d.find("notes", "failed").is_some() || bundle_version(&installed) != version!());
    assert_eq!(bundle_version(&installed), version!());
    assert!(after.find("notes", "install").is_none() && !came.exists());
}

/// The system does not let the two change places, as where somebody guards the
/// folder: nothing is taken away, and why is told.
#[cfg(target_os = "macos")]
#[test]
fn an_app_that_cannot_be_put_in_its_place_leaves_the_one_there_as_it_is() {
    let sandbox = |rules: &str, program: &std::path::Path, args: &[&str]| {
        let mut command = Command::new("/usr/bin/sandbox-exec");
        command.args(["-p", &format!("(version 1)(allow default){rules}")]).arg(program).args(args);
        command
    };
    if !sandbox("", "/usr/bin/true".as_ref(), &[]).output().unwrap().status.success() {
        eprintln!("skipped under a seal: no sandbox can be applied inside this run");
        return;
    }
    let ms = Moonship::new();
    let applications = ms.dir.canonicalize().unwrap().join("Applications");
    let installed = applications.join("Moonship.app");
    make_bundle(&installed, version!(), BUNDLE_ID);
    let release = ms.dir.join("release");
    publish_release(&release, "99.0.0", "99.0.0", BUNDLE_ID);
    let rules = format!("(deny file-write-create file-write-unlink (literal \"{}\"))", installed.display());
    let like = ms.command_from(&installed.join("Contents/MacOS/moonship"), &["update"]);
    let mut update = sandbox(&rules, &installed.join("Contents/MacOS/moonship"), &["update"]);
    for (name, value) in like.get_envs() {
        match value {
            Some(value) => update.env(name, value),
            None => update.env_remove(name),
        };
    }
    let out = update
        .env("MOONSHIP_UPDATE_FEED", format!("file://{}", release.join("update.txt").display()))
        .env("MOONSHIP_UPDATE_TRUST", format!("identifier \"{BUNDLE_ID}\""))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && said.contains("cannot put the new version in place of"), "{said}");
    assert_eq!(bundle_version(&installed), version!());
    let left: Vec<_> = std::fs::read_dir(&applications).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    assert_eq!(left, ["Moonship.app"], "{said}");
    assert!(!ms.dir.join("state/exchanged").exists(), "{said}");
}

#[cfg(target_os = "macos")]
#[test]
fn an_update_that_came_before_a_restart_does_not_come_again() {
    let ms = Moonship::new();
    let current = version!();
    let installed = ms.dir.join("Applications/Moonship.app");
    make_bundle(&installed, current, BUNDLE_ID);
    let came = ms.dir.join("home/Library/Caches/com.bgnresearch.moonship/updates/99.0.0/unpacked/Moonship.app");
    // Where it would come from, there is nothing.
    let feed = ms.dir.join("update.txt");
    std::fs::write(&feed, format!("version 99.0.0\nurl file://{}/absent.zip\n", ms.dir.display())).unwrap();
    let update = || {
        let out = ms.command_from(&installed.join("Contents/MacOS/moonship"), &["update"])
            .env("MOONSHIP_UPDATE_FEED", format!("file://{}", feed.display()))
            .env("MOONSHIP_UPDATE_TRUST", format!("identifier \"{BUNDLE_ID}\""))
            .output().unwrap();
        (out.status.success(), bundle_version(&installed))
    };
    // One that is not signed as it must be is thrown away.
    make_bundle(&came, "99.0.0", "com.example.other");
    assert_eq!(update(), (false, current.to_owned()));
    assert!(!came.exists());
    make_bundle(&came, "99.0.0", BUNDLE_ID);
    assert_eq!(update(), (true, "99.0.0".to_owned()));
}

#[cfg(target_os = "macos")]
#[test]
fn a_newly_installed_core_retires_only_older_queued_apps() {
    let ms = Moonship::new();
    let installed = ms.dir.join("Applications/Moonship.app");
    let binary = installed.join("Contents/MacOS/moonship");
    let current = version!();
    make_bundle(&installed, current, BUNDLE_ID);
    let output = ms.command_from(&binary, &["open", "--", "sh", "-c", "echo before; exec sleep 600"]).output().unwrap();
    let id = String::from_utf8(output.stdout).unwrap().trim().to_owned();
    ms.wait_for_screen(&id, |rows| rows.contains(&"before"));
    let cache = ms.dir.join("home/Library/Caches/com.bgnresearch.moonship/updates");
    let queued = |v: &str| cache.join(v).join("unpacked/Moonship.app");
    for version in ["0.14.0", current, "99.0.0"] {
        make_bundle(&queued(version), version, BUNDLE_ID);
    }
    make_bundle(&queued("0.12.0"), current, BUNDLE_ID);
    let external = ms.dir.join("other");
    make_bundle(&external.join("unpacked/Moonship.app"), "0.13.0", BUNDLE_ID);
    std::os::unix::fs::symlink(&external, cache.join("0.13.0")).unwrap();
    assert!(ms.command_from(&binary, &["handoff"]).status().unwrap().success());
    assert!(!queued("0.14.0").exists());
    assert_eq!(bundle_version(&cache.join("0.14.0/superseded/Moonship.app")), "0.14.0");
    assert!(queued("0.12.0").exists());
    assert!(queued("0.13.0").exists());
    assert!(queued(current).exists());
    assert!(queued("99.0.0").exists());
    ms.wait_for_screen(&id, |rows| rows.contains(&"before"));
}

#[cfg(target_os = "macos")]
#[test]
fn the_app_reviews_an_update_before_installing_it_and_preserves_install_at_quit() {
    let ms = Moonship::new();
    let installed = ms.dir.join("Applications/Moonship.app");
    let current = version!();
    make_bundle(&installed, current, BUNDLE_ID);
    let binary = installed.join("Contents/MacOS/moonship");
    let release = ms.dir.join("release");
    std::fs::create_dir_all(&release).unwrap();
    let env = [
        ("MOONSHIP_UPDATE_FEED", format!("file://{}", release.join("update.txt").display())),
        ("MOONSHIP_UPDATE_TRUST", format!("identifier \"{BUNDLE_ID}\"")),
    ];
    let fetched = ms.dir.join("home/Library/Caches/com.bgnresearch.moonship/updates/99.0.0");
    let opened = ms.command_from(&binary, &["open", "--", "sh", "-c", "echo before; exec sleep 600"]).output().unwrap();
    let id = String::from_utf8(opened.stdout).unwrap().trim().to_owned();
    let keeper = std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap().trim().to_owned();
    // Asked for, the notes open and say where it stands; the line over the
    // list's foot says it too.
    let stage = |app: &mut AppWindow, word: &str| app.describe_until(|d| d.find("notes", word).is_some());

    // Told only, the settings say: the App tells of the update and fetches
    // nothing until clicked; asked, with nothing newer, it is up to date.
    write_settings(&ms, "updates = check\n");
    publish_release(&release, current, current, BUNDLE_ID);
    let mut app = AppWindow::open_app_from(&ms, &binary, &env);
    app.describe_until(|d| d.find("tab", &id).is_some());
    assert_eq!(app.ask("check-updates"), "ok");
    let shown = stage(&mut app, "newest");
    app.click_at(shown.center("notes", "close"));
    publish_release(&release, "99.0.0", "99.0.0", BUNDLE_ID);
    let notes = release.join("release-notes.md");
    std::fs::write(&notes, "## 97.0.0\n### Changes\n- Wrong version\n").unwrap();
    assert_eq!(app.ask("check-updates"), "ok");
    stage(&mut app, "available");
    let wrong = app.describe_until(|d| d.find("notes", "retry").is_some());
    assert!(wrong.find("release", "97.0.0").is_none());
    app.click_at(wrong.center("notes", "github"));
    assert_eq!(app.ask("links"), "ok https://github.com/burakgon/moonship/releases/tag/v99.0.0");
    std::fs::write(&notes, "## 99.0.0\n### Changes\n- Preview this update before installing it.\n").unwrap();
    app.click_at(wrong.center("notes", "retry"));
    let preview = app.describe_until(|d| d.find("release", "99.0.0").is_some());
    assert!(!fetched.exists());
    assert_eq!(bundle_version(&installed), current);
    // An offer takes nothing of the list away.
    assert!(preview.find("button", "new-workspace").is_some() && preview.find("button", "settings").is_some());
    // Cancel is the safe keyboard default.
    key(&mut app, "down", 0x24, 0, ["\r", "\r", "\r"]);
    let shown = app.describe();
    assert!(preview.find("notes", "install").is_some());
    assert!(shown.find("notes", "install").is_none());
    assert!(!fetched.exists());
    assert_eq!(notice(&mut app).as_deref(), Some("Update 99.0.0"));
    app.click_at(shown.center("button", "notice"));
    let again = app.describe_until(|d| d.find("release", "99.0.0").is_some());
    app.click_at(again.center("notes", "install"));
    let canonical = std::fs::canonicalize(&installed).unwrap().display().to_string();
    let relaunched = |app: &mut AppWindow, goes_on: bool| {
        let deadline = patience();
        while app.ask("relaunched").trim_start_matches("ok").trim() != canonical {
            assert!(Instant::now() < deadline, "the App never opened anew");
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(bundle_version(&installed), "99.0.0");
        assert!(!fetched.exists());
        let new = std::fs::metadata(&binary).map(|m| std::os::unix::fs::MetadataExt::ino(&m).to_string()).unwrap();
        assert_eq!(running_files(&keeper).contains(&new), goes_on);
        ms.wait_for_screen(&id, |rows| rows.contains(&"before"));
    };
    relaunched(&mut app, true);
    drop(app);

    // By default, it fetches an update as soon as it opens, and installs it
    // when clicked… if it is signed as it must be: else it tells, asked,
    // that the update failed.
    make_bundle(&installed, current, BUNDLE_ID);
    write_settings(&ms, "");
    publish_release(&release, "99.0.0", "99.0.0", "com.example.other");
    let mut app = AppWindow::open_app_from(&ms, &binary, &env);
    assert_eq!(app.ask("check-updates"), "ok");
    let failed = stage(&mut app, "failed");
    assert!(failed.find("notes", "install").is_none());
    app.click_at(failed.center("notes", "close"));
    publish_release(&release, "99.0.0", "99.0.0", BUNDLE_ID);
    assert_eq!(app.ask("check-updates"), "ok");
    let shown = stage(&mut app, "ready");
    assert!(fetched.exists());
    assert_eq!(bundle_version(&installed), current);
    app.click_at(shown.center("notes", "close"));
    app.click_at(shown.center("button", "notice"));
    let preview = app.describe_until(|d| d.find("release", "99.0.0").is_some());
    assert_eq!(bundle_version(&installed), current);
    app.click_at(preview.center("notes", "install"));
    // The Core that runs is of that version since, and is left alone.
    relaunched(&mut app, false);
    drop(app);

    // …or as it quits.
    make_bundle(&installed, current, BUNDLE_ID);
    let mut app = AppWindow::open_app_from(&ms, &binary, &env);
    notice_until(&mut app, "Update 99.0.0");
    assert!(fetched.exists());
    // The App quits as it is told, with no answer.
    assert_eq!(app.ask("quit"), "");
    let _ = app.child.wait();
    assert_eq!(bundle_version(&installed), "99.0.0");
    ms.wait_for_screen(&id, |rows| rows.contains(&"before"));

    // A build BGN Research did not sign, told no feed, says when asked that
    // it is updated by hand.
    let mut app = AppWindow::open_app_from(&ms, &binary, &[]);
    app.describe_until(|d| d.find("tab", &id).is_some());
    assert_eq!(app.ask("check-updates"), "ok");
    let manual = stage(&mut app, "manual");
    assert!(manual.find("notes", "check").is_none());
    assert!(manual.find("notes", "github").is_some());
}

#[test]
fn a_terminals_programs_find_moonship_by_name_last_on_their_path() {
    let ms = Moonship::new();
    let dir = ms.dir.display().to_string();
    // As Ghostty does: the folder of the binary, last, and only once.
    // An installed Moonship earlier on PATH would win this lookup.
    let opened = ms.command(&["open", "--", "sh", "-c", "command -v moonship; echo \"$PATH\" | tr : '\\n' | tail -n 1; echo done"])
        .env("PATH", "/usr/bin:/bin").output().unwrap();
    assert!(opened.status.success());
    let shell = String::from_utf8(opened.stdout).unwrap().trim().to_owned();
    ms.wait_for_screen(&shell, |rows| rows.contains(&"done"));
    let screen = ms.ok(&["read", &shell]);
    let rows: Vec<&str> = screen.lines().collect();
    assert_eq!(rows[..2], [format!("{dir}/moonship"), dir.clone()], "{screen}");
    let count = format!("echo \"$PATH\" | tr : '\\n' | grep -cx '{dir}'; echo done");
    let out = ms.command(&["open", "--", "sh", "-c", &count]).env("PATH", format!("{dir}:/usr/bin:/bin")).output().unwrap();
    let id = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    ms.wait_for_screen(&id, |rows| rows.contains(&"done"));
    assert_eq!(ms.ok(&["read", &id]).lines().next(), Some("1"));
}

#[test]
fn command_shift_brackets_switch_tabs_on_us_and_turkish_layouts() {
    let ms = Moonship::new();
    // Programs under the kitty keyboard protocol so any leaked Command key shows up.
    let ids: Vec<String> = (0..4).map(|_| ms.open(&["sh", "-c", "printf '\\033[>1u'; stty raw -echo; exec cat -v"])).collect();
    ms.ok(&["join", &ids[2], &ids[1], "right"]);
    ms.ok(&["focus", &ids[0]]);
    let mut app = AppWindow::open_app(&ms);
    let focused = |app: &mut AppWindow, id: &str| {
        app.describe_until(|d| d.find("pane", id).is_some());
        let deadline = patience();
        while !ms.ok(&["layout"]).lines().any(|line| line.starts_with("focus") && line.split_whitespace().nth(1) == Some(id)) {
            assert!(Instant::now() < deadline, "{id} never had the keys:\n{}", ms.ok(&["layout"]));
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let equivalent = |app: &mut AppWindow, code: u16, flags: usize, [characters, base, shifted]: [&str; 3]| {
        let hex = |text: &str| if text.is_empty() { "-".to_string() } else { text.bytes().map(|b| format!("{b:02x}")).collect() };
        app.ask(&format!("key-equivalent {code:x} {flags:x} {} {} {}", hex(characters), hex(base), hex(shifted)))
    };
    focused(&mut app, &ids[0]);

    // Hidden alternates in the Go menu, right after Next and Previous Tab.
    // AppKit localizes `]` and `[` to the host layout (`ü`/`ğ` on Turkish-Q),
    // matching Next Pane and Previous Pane.
    let menus = app.ask("menus");
    let window_lines: Vec<&str> = menus
        .strip_prefix("ok ")
        .unwrap_or(&menus)
        .split("\\n")
        .skip_while(|line| *line != "menu Go" && !line.starts_with("menu Go\t"))
        .skip(1)
        .take_while(|line| !line.starts_with("menu "))
        .collect();
    fn field(line: &str, col: usize) -> &str {
        line.split('\t').nth(col).unwrap_or("")
    }
    let next_pane_key = field(window_lines.iter().find(|l| l.starts_with("item Next Pane\t")).expect("Next Pane"), 2);
    let prev_pane_key = field(window_lines.iter().find(|l| l.starts_with("item Previous Pane\t")).expect("Previous Pane"), 2);
    assert!(matches!(next_pane_key, "]" | "ü"), "unexpected Next Pane key: {next_pane_key:?}");
    assert!(matches!(prev_pane_key, "[" | "ğ"), "unexpected Previous Pane key: {prev_pane_key:?}");
    let next_idx = window_lines.iter().position(|l| l.starts_with("item Next Tab\t")).expect("Next Tab in the Go menu");
    let prev_idx = window_lines.iter().position(|l| l.starts_with("item Previous Tab\t")).expect("Previous Tab in the Go menu");
    assert_eq!(window_lines.get(next_idx + 1).copied(), Some(format!("item \tcommand:\t{next_pane_key}\t120000\t3\thidden\twhen-hidden").as_str()), "Go menu: {window_lines:#?}");
    assert_eq!(window_lines.get(prev_idx + 1).copied(), Some(format!("item \tcommand:\t{prev_pane_key}\t120000\t4\thidden\twhen-hidden").as_str()), "Go menu: {window_lines:#?}");

    // The view's performKeyEquivalent: leaves ⌘⇧] and ⌘⇧[ on both layouts.
    for (layout, right, left) in [
        ("com.apple.keylayout.US", ["}", "]", "}"], ["{", "[", "{"]),
        ("com.apple.keylayout.Turkish-QWERTY-PC", ["Ü", "ü", "Ü"], ["Ğ", "ğ", "Ğ"]),
    ] {
        assert_eq!(app.ask(&format!("layout {layout}")), "ok");
        assert_eq!(equivalent(&mut app, 0x1e, COMMAND | SHIFT, right), "ok left", "{layout}");
        assert_eq!(equivalent(&mut app, 0x21, COMMAND | SHIFT, left), "ok left", "{layout}");
    }

    // On U.S. layout: forward across the tabs, of which a Split is one, and
    // around, then backward.
    assert_eq!(app.ask("layout com.apple.keylayout.US"), "ok");
    key(&mut app, "down", 0x1e, COMMAND | SHIFT, ["}", "]", "}"]);
    focused(&mut app, &ids[1]);
    key(&mut app, "down", 0x1e, COMMAND | SHIFT, ["}", "]", "}"]);
    focused(&mut app, &ids[3]);
    key(&mut app, "down", 0x1e, COMMAND | SHIFT, ["}", "]", "}"]);
    focused(&mut app, &ids[0]);
    key(&mut app, "down", 0x21, COMMAND | SHIFT, ["{", "[", "{"]);
    focused(&mut app, &ids[3]);
    key(&mut app, "down", 0x21, COMMAND | SHIFT, ["{", "[", "{"]);
    focused(&mut app, &ids[1]);

    // On Turkish-QWERTY-PC: the same physical keys (Ü/Ğ) switch tabs too.
    assert_eq!(app.ask("layout com.apple.keylayout.Turkish-QWERTY-PC"), "ok");
    key(&mut app, "down", 0x1e, COMMAND | SHIFT, ["Ü", "ü", "Ü"]);
    focused(&mut app, &ids[3]);
    key(&mut app, "down", 0x1e, COMMAND | SHIFT, ["Ü", "ü", "Ü"]);
    focused(&mut app, &ids[0]);
    key(&mut app, "down", 0x21, COMMAND | SHIFT, ["Ğ", "ğ", "Ğ"]);
    focused(&mut app, &ids[3]);

    // While Settings is open, NSMenu::performKeyEquivalent: itself dispatches the
    // hidden menu alternates (dismissing Settings and stepping Terminal), proving
    // the menu items work directly without relying on Viewer::shortcut.
    assert_eq!(app.ask("settings"), "ok");
    app.describe_until(|d| d.find("setting", "card").is_some());
    key(&mut app, "down", 0x1e, COMMAND | SHIFT, [next_pane_key; 3]);
    app.describe_until(|d| d.find("setting", "card").is_none());
    focused(&mut app, &ids[0]);
    assert_eq!(app.ask("settings"), "ok");
    app.describe_until(|d| d.find("setting", "card").is_some());
    key(&mut app, "down", 0x21, COMMAND | SHIFT, [prev_pane_key; 3]);
    app.describe_until(|d| d.find("setting", "card").is_none());
    focused(&mut app, &ids[3]);

    // None of those shortcuts leaked to any kitty-protocol Terminal.
    for id in &ids {
        assert_eq!(ms.ok(&["read", id]).trim(), "", "{id} heard a key");
    }

    // In a one-Terminal window (no Sidebar), ⌘⇧] is not bound and reaches a kitty program.
    let single = ms.open(&["sh", "-c", "printf '\\033[>1u'; stty raw -echo; printf 'ready\\r\\n'; exec cat -v"]);
    ms.wait_for_screen(&single, |rows| rows[0] == "ready");
    let mut one = AppWindow::open(&ms, &single);
    one.frame(&ms);
    key(&mut one, "down", 0x1e, COMMAND | SHIFT, ["}", "]", "}"]);
    wait_until_sent(&ms, &single, "^[[93;10u");
}

#[test]
fn command_digits_jump_to_the_rows_of_the_list_pinned_first() {
    let ms = Moonship::new();
    let digits: [(u16, &str, &str, &str); 9] = [
        (0x12, "1", "!", "!"),
        (0x13, "2", "@", "'"),
        (0x14, "3", "#", "^"),
        (0x15, "4", "$", "+"),
        (0x17, "5", "%", "%"),
        (0x16, "6", "^", "&"),
        (0x1a, "7", "&", "/"),
        (0x1c, "8", "*", "("),
        (0x19, "9", "(", ")"),
    ];
    let focused = |ms: &Moonship, app: &mut AppWindow, id: &str| {
        app.describe_until(|d| d.find("pane", id).is_some());
        let deadline = patience();
        while !ms.ok(&["layout"]).lines().any(|line| line.starts_with("focus") && line.split_whitespace().nth(1) == Some(id)) {
            assert!(Instant::now() < deadline, "{id} never had the keys:\n{}", ms.ok(&["layout"]));
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let equivalent = |app: &mut AppWindow, code: u16, flags: usize, [characters, base, shifted]: [&str; 3]| {
        let hex = |text: &str| if text.is_empty() { "-".to_string() } else { text.bytes().map(|b| format!("{b:02x}")).collect() };
        app.ask(&format!("key-equivalent {code:x} {flags:x} {} {} {}", hex(characters), hex(base), hex(shifted)))
    };

    // Ten projects, each with a Terminal under the kitty keyboard protocol:
    // one in the middle is pinned, so that it comes first.
    let program = ["sh", "-c", "printf '\\033[>1u'; stty raw -echo; exec cat -v"];
    let ids: Vec<String> = (0..10).map(|n| open_in(&ms, &format!("work-{n}"), &program)).collect();
    let listed = ms.ok(&["projects", "list"]);
    let pinned = listed.split(r#""root":""#).skip(1).map(|row| row.split('"').next().unwrap()).find(|root| root.ends_with("/work-4")).unwrap();
    ms.ok(&["projects", "settings", pinned, "pinned", "on"]);
    ms.ok(&["focus", &ids[0]]);
    let mut app = AppWindow::open_app(&ms);
    focused(&ms, &mut app, &ids[0]);
    app.describe_until(|d| d.0.iter().filter(|(kind, ..)| kind == "workspace").count() == 10);
    let terminal = |row: &String| ids[row.strip_prefix("local.work-").unwrap().parse::<usize>().unwrap()].clone();
    let order: Vec<String> = app.numbered().iter().map(terminal).collect();
    assert_eq!((order.len(), &order[0]), (9, &ids[4]), "{}", described_text(&mut app));

    // The Go menu has hidden items for ⌘1..⌘9 with tags 27..=35.
    let menus = app.ask("menus");
    let window_lines: Vec<&str> = menus
        .strip_prefix("ok ")
        .unwrap_or(&menus)
        .split("\\n")
        .skip_while(|line| *line != "menu Go" && !line.starts_with("menu Go\t"))
        .skip(1)
        .take_while(|line| !line.starts_with("menu "))
        .collect();
    for (i, &(_, d, _, _)) in digits.iter().enumerate() {
        let expected = format!("item \tcommand:\t{d}\t100000\t{}\thidden\twhen-hidden", 27 + i);
        assert!(window_lines.contains(&expected.as_str()), "missing {expected} in {window_lines:#?}");
    }

    // Both U.S. and Turkish-QWERTY-PC: performKeyEquivalent: leaves ⌘1..⌘9,
    // and they go to rows 1 to 9, the pinned one first.
    for (layout, turkish) in [("com.apple.keylayout.US", false), ("com.apple.keylayout.Turkish-QWERTY-PC", true)] {
        assert_eq!(app.ask(&format!("layout {layout}")), "ok");
        for &(code, d, us_shift, tr_shift) in &digits {
            let shifted = if turkish { tr_shift } else { us_shift };
            assert_eq!(equivalent(&mut app, code, COMMAND, [d, d, shifted]), "ok left", "{layout} ⌘{d}");
        }
        for (i, &(code, d, us_shift, tr_shift)) in digits.iter().enumerate() {
            let shifted = if turkish { tr_shift } else { us_shift };
            key(&mut app, "down", code, COMMAND, [d, d, shifted]);
            focused(&ms, &mut app, &order[i]);
        }
    }

    // While Settings is open, NSMenu::performKeyEquivalent: itself dispatches the
    // hidden ⌘1 and ⌘9 items, which put Settings away and go to their rows.
    assert_eq!(app.ask("settings"), "ok");
    app.describe_until(|d| d.find("setting", "card").is_some());
    key(&mut app, "down", 0x12, COMMAND, ["1", "1", "!"]);
    app.describe_until(|d| d.find("setting", "card").is_none());
    focused(&ms, &mut app, &order[0]);
    assert_eq!(app.ask("settings"), "ok");
    app.describe_until(|d| d.find("setting", "card").is_some());
    key(&mut app, "down", 0x19, COMMAND, ["9", "9", ")"]);
    app.describe_until(|d| d.find("setting", "card").is_none());
    focused(&ms, &mut app, &order[8]);

    // Physical-key fallback when a layout does not type digits unshifted (e.g. AZERTY).
    key(&mut app, "down", 0x12, COMMAND, ["&", "&", "1"]);
    focused(&ms, &mut app, &order[0]);
    key(&mut app, "down", 0x19, COMMAND, ["ç", "ç", "9"]);
    focused(&ms, &mut app, &order[8]);

    for id in &ids {
        assert_eq!(ms.ok(&["read", id]).trim(), "", "{id} heard a key");
    }
    drop(app);

    // With three, a number past the last does nothing.
    let ms = Moonship::new();
    let ids: Vec<String> = (0..3).map(|n| open_in(&ms, &format!("work-{n}"), &program)).collect();
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.0.iter().filter(|(kind, ..)| kind == "workspace").count() == 3);
    // They stand by the second in which each was begun, and two may have one.
    let rows = app.numbered();
    let [front, last] = [1, 2].map(|at: usize| &ids[rows[at].strip_prefix("local.work-").unwrap().parse::<usize>().unwrap()]);
    ms.ok(&["focus", front]);
    focused(&ms, &mut app, front);
    for &(code, d, _, shifted) in &digits[3..] {
        key(&mut app, "down", code, COMMAND, [d, d, shifted]);
        app.describe();
        assert!(ms.ok(&["layout"]).contains(&format!("focus {front}")), "⌘{d} led away");
    }
    key(&mut app, "down", 0x14, COMMAND, ["3", "3", "^"]);
    focused(&ms, &mut app, last);
    assert!(ids.iter().all(|id| ms.ok(&["read", id]).trim().is_empty()));
}

#[test]
fn option_command_arrows_focus_the_bordering_pane_with_most_overlap() {
    let ms = Moonship::new();
    const ARROWS: usize = 1 << 21 | 1 << 23;
    let (up, down, left, right) = (["\u{f700}"; 3], ["\u{f701}"; 3], ["\u{f702}"; 3], ["\u{f703}"; 3]);
    let focused = |app: &mut AppWindow, id: &str| {
        let deadline = patience();
        while !ms.ok(&["layout"]).lines().any(|line| line.starts_with("focus") && line.split_whitespace().nth(1) == Some(id)) {
            assert!(Instant::now() < deadline, "{id} never had the keys:\n{}", ms.ok(&["layout"]));
            std::thread::sleep(Duration::from_millis(10));
        }
        app.describe();
    };
    let equivalent = |app: &mut AppWindow, code: u16, flags: usize, [characters, base, shifted]: [&str; 3]| {
        let hex = |text: &str| if text.is_empty() { "-".to_string() } else { text.bytes().map(|b| format!("{b:02x}")).collect() };
        app.ask(&format!("key-equivalent {code:x} {flags:x} {} {} {}", hex(characters), hex(base), hex(shifted)))
    };

    // Build a 4-Pane Split with asymmetric edges:
    //   +-------+-----------+
    //   |       |     b     | (25% height)
    //   |   a   +-----+-----+
    //   |       |  c  |  d  | (75% height; c is 25% wide, d is 75% wide)
    //   +-------+-----+-----+
    let ids: Vec<String> = (0..4).map(|_| ms.open(&["sh", "-c", "printf '\\033[>1u'; stty raw -echo; exec cat -v"])).collect();
    let [a, b, c, d] = [&ids[0], &ids[1], &ids[2], &ids[3]];
    ms.ok(&["join", b, a, "right"]);
    ms.ok(&["join", c, b, "down"]);
    ms.ok(&["divide", b, "down", "25"]);
    ms.ok(&["join", d, c, "right"]);
    ms.ok(&["divide", c, "right", "25"]);
    // So:
    // - From a going Right: b (25% height) vs c (75% height) -> picks c (most overlap); d doesn't border a.
    // - From b going Down: c (25% width) vs d (75% width) -> picks d (most overlap)!
    // - From d going Left: picks c (borders d); a does NOT border d.
    // - From d going Up: picks b (borders d).
    // - From c going Left: picks a.
    // - From c going Right: picks d.
    // - From c going Up: picks b.
    // - From b going Left: picks a.
    // - Edges: a+Left, a+Up, a+Down, b+Up, b+Right, c+Down, d+Right, d+Down -> do nothing!
    ms.ok(&["focus", a]);
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|desc| ids.iter().all(|id| desc.find("pane", id).is_some()));
    focused(&mut app, a);

    // The Go menu has them right under Next Pane and Previous Pane.
    let menus = app.ask("menus");
    let window_lines: Vec<&str> = menus
        .strip_prefix("ok ")
        .unwrap_or(&menus)
        .split("\\n")
        .skip_while(|line| *line != "menu Go" && !line.starts_with("menu Go\t"))
        .skip(1)
        .take_while(|line| !line.starts_with("menu "))
        .collect();
    let prev_pane_idx = window_lines.iter().position(|l| l.starts_with("item Previous Pane\t")).expect("Previous Pane");
    assert_eq!(window_lines.get(prev_pane_idx + 1).copied(), Some("item Pane on the Left\tcommand:\t\\\\u{f702}\t180000\t36\tvisible\tnot-when-hidden"), "{window_lines:#?}");
    assert_eq!(window_lines.get(prev_pane_idx + 2).copied(), Some("item Pane on the Right\tcommand:\t\\\\u{f703}\t180000\t37\tvisible\tnot-when-hidden"), "{window_lines:#?}");
    assert_eq!(window_lines.get(prev_pane_idx + 3).copied(), Some("item Pane Above\tcommand:\t\\\\u{f700}\t180000\t38\tvisible\tnot-when-hidden"), "{window_lines:#?}");
    assert_eq!(window_lines.get(prev_pane_idx + 4).copied(), Some("item Pane Below\tcommand:\t\\\\u{f701}\t180000\t39\tvisible\tnot-when-hidden"), "{window_lines:#?}");

    // Test on both U.S. and Turkish-QWERTY-PC layouts.
    for layout in ["com.apple.keylayout.US", "com.apple.keylayout.Turkish-QWERTY-PC"] {
        assert_eq!(app.ask(&format!("layout {layout}")), "ok");
        // performKeyEquivalent: on the view leaves all four ⌥⌘ arrows.
        for (code, chars) in [(0x7b, left), (0x7c, right), (0x7e, up), (0x7d, down)] {
            assert_eq!(equivalent(&mut app, code, COMMAND | OPTION | ARROWS, chars), "ok left", "{layout} {code:x}");
        }
        // Start on a: Left/Up/Down do nothing (no Pane that way).
        ms.ok(&["focus", a]);
        focused(&mut app, a);
        for (code, chars) in [(0x7b, left), (0x7e, up), (0x7d, down)] {
            key(&mut app, "down", code, COMMAND | OPTION | ARROWS, chars);
            app.describe();
            assert!(ms.ok(&["layout"]).contains(&format!("focus {a}")), "{layout}: edge key {code:x} moved focus");
        }
        // a -> Right picks c (75% vertical overlap beats b's 25%).
        key(&mut app, "down", 0x7c, COMMAND | OPTION | ARROWS, right);
        focused(&mut app, c);
        // c -> Right picks d.
        key(&mut app, "down", 0x7c, COMMAND | OPTION | ARROWS, right);
        focused(&mut app, d);
        // d -> Right / Down do nothing.
        for (code, chars) in [(0x7c, right), (0x7d, down)] {
            key(&mut app, "down", code, COMMAND | OPTION | ARROWS, chars);
            app.describe();
            assert!(ms.ok(&["layout"]).contains(&format!("focus {d}")), "{layout}: edge key {code:x} moved focus from d");
        }
        // d -> Up picks b.
        key(&mut app, "down", 0x7e, COMMAND | OPTION | ARROWS, up);
        focused(&mut app, b);
        // b -> Down picks d (75% horizontal overlap beats c's 25%).
        key(&mut app, "down", 0x7d, COMMAND | OPTION | ARROWS, down);
        focused(&mut app, d);
        // d -> Left picks c (borders d; a does not).
        key(&mut app, "down", 0x7b, COMMAND | OPTION | ARROWS, left);
        focused(&mut app, c);
        // c -> Up picks b, b -> Left picks a.
        key(&mut app, "down", 0x7e, COMMAND | OPTION | ARROWS, up);
        focused(&mut app, b);
        key(&mut app, "down", 0x7b, COMMAND | OPTION | ARROWS, left);
        focused(&mut app, a);
    }

    // While Settings is open, NSMenu::performKeyEquivalent: itself dispatches ⌥⌘→.
    assert_eq!(app.ask("settings"), "ok");
    app.describe_until(|desc| desc.find("setting", "card").is_some());
    key(&mut app, "down", 0x7c, COMMAND | OPTION | ARROWS, right);
    app.describe_until(|desc| desc.find("setting", "card").is_none());
    focused(&mut app, c);

    // Equal vertical overlap (50/50) breaks the tie toward the top Pane (b),
    // matching Ghostty's top-left preference.
    ms.ok(&["divide", b, "down", "50"]);
    ms.ok(&["focus", a]);
    focused(&mut app, a);
    key(&mut app, "down", 0x7c, COMMAND | OPTION | ARROWS, right);
    focused(&mut app, b);

    // None of the ⌥⌘ arrow keys leaked to any kitty-protocol Terminal.
    for id in &ids {
        assert_eq!(ms.ok(&["read", id]).trim(), "", "{id} heard a key");
    }

    // In a one-Terminal window (no Sidebar), ⌥⌘← is not bound and reaches a kitty program.
    let single = ms.open(&["sh", "-c", "printf '\\033[>1u'; stty raw -echo; printf 'ready\\r\\n'; exec cat -v"]);
    ms.wait_for_screen(&single, |rows| rows[0] == "ready");
    let mut one = AppWindow::open(&ms, &single);
    one.frame(&ms);
    key(&mut one, "down", 0x7b, COMMAND | OPTION | ARROWS, left);
    wait_until_sent(&ms, &single, "^[[1;11D");
}

#[test]
fn shift_command_return_zooms_the_focused_pane_and_restores_on_every_trigger() {
    let ms = Moonship::new();
    let focused = |id: &str| {
        let deadline = patience();
        while !ms.ok(&["layout"]).lines().any(|line| line.starts_with("focus") && line.split_whitespace().nth(1) == Some(id)) {
            assert!(Instant::now() < deadline, "{id} never had the keys:\n{}", ms.ok(&["layout"]));
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let equivalent = |app: &mut AppWindow, code: u16, flags: usize, [characters, base, shifted]: [&str; 3]| {
        let hex = |text: &str| if text.is_empty() { "-".to_string() } else { text.bytes().map(|b| format!("{b:02x}")).collect() };
        app.ask(&format!("key-equivalent {code:x} {flags:x} {} {} {}", hex(characters), hex(base), hex(shifted)))
    };

    // Three Panes (a, b, c) in a Split, plus a standalone Tab t and an extra Tab e,
    // all running kitty keyboard protocol with the cursor hidden.
    let script = "printf '\\033]0;same\\007\\033[?25l\\033[>1uready'; stty raw -echo; exec cat -v";
    let ids: Vec<String> = (0..5).map(|_| ms.open(&["sh", "-c", script])).collect();
    for id in &ids {
        ms.wait_for_screen(id, |rows| rows[0] == "ready");
    }
    let [a, b, c, t, e] = [&ids[0], &ids[1], &ids[2], &ids[3], &ids[4]];
    let cell = Picture::render(&ms, t, 80, 24).cell;
    ms.ok(&["join", b, a, "right"]);
    ms.ok(&["join", c, b, "down"]);
    ms.ok(&["focus", t]);
    let mut app = AppWindow::open_app(&ms);
    let tab_desc = app.describe_until(|d| d.find("pane", t).is_some() && d.find("pane", a).is_none());
    let full_pane = tab_desc.find("pane", t).unwrap();
    assert_eq!(tab_desc.find("header", t), None);
    // The pane bounds can arrive before the resized terminal grid.
    // Require the full rendered content on each side of the comparison.
    app.shows_as_rendered(&ms, t, full_pane, cell);
    let (w, h, tab_pixels) = app.frame(&ms);

    // Window menu has "Zoom Pane" with ⇧⌘↩ (tag 40).
    let menus = app.ask("menus");
    let window_lines: Vec<&str> = menus
        .strip_prefix("ok ")
        .unwrap_or(&menus)
        .split("\\n")
        .skip_while(|line| *line != "menu Window" && !line.starts_with("menu Window\t"))
        .skip(1)
        .take_while(|line| !line.starts_with("menu "))
        .collect();
    assert!(window_lines.contains(&"item Zoom Pane\tcommand:\t\\\\u{d}\t120000\t40\tvisible\tnot-when-hidden"), "missing Zoom Pane in {window_lines:#?}");

    // performKeyEquivalent: leaves ⇧⌘↩ on both U.S. and Turkish-QWERTY-PC.
    for layout in ["com.apple.keylayout.US", "com.apple.keylayout.Turkish-QWERTY-PC"] {
        assert_eq!(app.ask(&format!("layout {layout}")), "ok");
        assert_eq!(equivalent(&mut app, 0x24, COMMAND | SHIFT, RETURN), "ok left", "{layout}");
    }

    // On a standalone Tab, ⇧⌘↩ does nothing and leaks nothing.
    assert_eq!(app.ask("layout com.apple.keylayout.US"), "ok");
    key(&mut app, "down", 0x24, COMMAND | SHIFT, RETURN);
    let after_tab = app.describe();
    assert_eq!((after_tab.find("pane", t), after_tab.find("zoomed", t)), (Some(full_pane), None));

    // Switch to the Split (a, b, c) and confirm all three Panes show with dividers.
    ms.ok(&["focus", a]);
    let split_desc = app.describe_until(|d| d.find("pane", a).is_some() && d.find("pane", b).is_some() && d.find("pane", c).is_some());
    assert!(split_desc.find("pane", a).unwrap()[2] < full_pane[2]);
    assert!(split_desc.0.iter().any(|(kind, ..)| kind == "divider"));
    let layout_before = ms.ok(&["layout"]);

    // 1. ⇧⌘↩ zooms Pane a to fill the whole Main area, with no dividers and
    //    nothing else beside it, under one line that says it is zoomed, and
    //    which of how many.
    key(&mut app, "down", 0x24, COMMAND | SHIFT, RETURN);
    let zoomed_desc = app.describe_until(|d| d.find("zoomed", a).is_some() && d.find("pane", b).is_none() && d.find("pane", c).is_none());
    let line = zoomed_desc.find("zoomed", a).unwrap();
    let zoomed_pane = [full_pane[0], full_pane[1] + line[3], full_pane[2], full_pane[3] - line[3]];
    assert_eq!(zoomed_desc.find("pane", a), Some(zoomed_pane));
    assert_eq!(zoomed_desc.find("header", a), None);
    assert!(app.ask("describe").contains(&format!("\\nzoomed {a} {} {} {} {} Zoomed · 1 of 3 panes\\n", line[0], line[1], line[2], line[3])), "{}", app.ask("describe"));
    assert!(zoomed_desc.0.iter().all(|(kind, ..)| kind != "divider"), "dividers while zoomed: {:?}", zoomed_desc.0);
    // Zoom is App state alone: Core's layout did not change.
    assert_eq!(ms.ok(&["layout"]), layout_before);
    // Under the line it is drawn as a Tab of its own is, with nothing at its
    // sides.
    app.shows_as_rendered(&ms, a, zoomed_pane, cell);
    let (zw, zh, zoomed_pixels) = app.frame(&ms);
    assert_eq!((zw, zh), (w, h));
    let margin = 16;
    for row in zoomed_pane[1]..zoomed_pane[1] + zoomed_pane[3] {
        for start in [zoomed_pane[0] - margin, zoomed_pane[0] + zoomed_pane[2]] {
            let side = (row * w + start) * 4..(row * w + start + margin) * 4;
            assert_eq!(zoomed_pixels[side.clone()], tab_pixels[side], "beside the zoomed Pane at row {row}");
        }
    }
    // Unseen Pane b keeps running in the Core while a is zoomed.
    ms.ok(&["write", b, "running-unseen"]);
    ms.wait_for_screen(b, |rows| rows[0].contains("running-unseen"));
    // Pressing ⇧⌘↩ again puts the Split back, and so does the line's button.
    key(&mut app, "down", 0x24, COMMAND | SHIFT, RETURN);
    app.describe_until(|d| d.find("pane", a).is_some() && d.find("pane", b).is_some() && d.find("pane", c).is_some() && d.find("zoomed", a).is_none());
    key(&mut app, "down", 0x24, COMMAND | SHIFT, RETURN);
    let zoomed = app.describe_until(|d| d.find("pane", a) == Some(zoomed_pane) && d.find("pane", b).is_none());
    app.click_at(zoomed.center("button", "unzoom"));
    app.describe_until(|d| d.find("pane", a).is_some() && d.find("pane", b).is_some() && d.find("pane", c).is_some() && d.find("zoomed", a).is_none());

    // 2. On Turkish-QWERTY-PC: focus the last Pane c, zoom with ⇧⌘↩, then
    //    giving keys to another Pane via ⌘] wraps inside the Split (c -> a,
    //    not NextTerminal c -> t) and puts the Split back.
    assert_eq!(app.ask("layout com.apple.keylayout.Turkish-QWERTY-PC"), "ok");
    ms.ok(&["focus", c]);
    focused(c);
    wait_for_split_focus(&mut app, c);
    key(&mut app, "down", 0x24, COMMAND | SHIFT, RETURN);
    app.describe_until(|d| d.find("pane", c) == Some(zoomed_pane) && d.find("pane", a).is_none());
    key(&mut app, "down", 0x1e, COMMAND, ["ü", "ü", "Ü"]);
    focused(a);
    app.describe_until(|d| d.find("pane", a).is_some() && d.find("pane", b).is_some() && d.find("pane", c).is_some());
    // Zoom b, then ⌥⌘← focuses a and puts it back.
    ms.ok(&["focus", b]);
    focused(b);
    wait_for_split_focus(&mut app, b);
    const ARROWS: usize = 1 << 21 | 1 << 23;
    key(&mut app, "down", 0x24, COMMAND | SHIFT, RETURN);
    app.describe_until(|d| d.find("pane", b) == Some(zoomed_pane) && d.find("pane", a).is_none());
    key(&mut app, "down", 0x7b, COMMAND | OPTION | ARROWS, ["\u{f702}"; 3]);
    focused(a);
    app.describe_until(|d| d.find("pane", a).is_some() && d.find("pane", b).is_some() && d.find("pane", c).is_some());

    // 3. A Pane opened/joined into that Split (even without moving focus off a) puts it back.
    key(&mut app, "down", 0x24, COMMAND | SHIFT, RETURN);
    app.describe_until(|d| d.find("pane", a) == Some(zoomed_pane) && d.find("pane", b).is_none());
    ms.ok(&["join", e, c, "right"]);
    app.describe_until(|d| d.find("pane", a).is_some() && d.find("pane", b).is_some() && d.find("pane", c).is_some() && d.find("pane", e).is_some());

    // 4. An unseen Pane closed in that Split (while a keeps focus and Split still has 3 Panes) puts it back.
    key(&mut app, "down", 0x24, COMMAND | SHIFT, RETURN);
    app.describe_until(|d| d.find("pane", a) == Some(zoomed_pane) && d.find("pane", e).is_none());
    ms.ok(&["close", e]);
    app.describe_until(|d| d.find("pane", a).is_some() && d.find("pane", b).is_some() && d.find("pane", c).is_some() && d.find("pane", e).is_none());

    // 5. Switching away to another Tab and back leaves the Split unzoomed.
    key(&mut app, "down", 0x24, COMMAND | SHIFT, RETURN);
    app.describe_until(|d| d.find("pane", a) == Some(zoomed_pane) && d.find("pane", b).is_none());
    key(&mut app, "down", 0x1e, COMMAND | SHIFT, ["Ü", "ü", "Ü"]);
    focused(t);
    app.describe_until(|d| d.find("pane", t).is_some() && d.find("pane", a).is_none());
    key(&mut app, "down", 0x21, COMMAND | SHIFT, ["Ğ", "ğ", "Ğ"]);
    focused(a);
    app.describe_until(|d| d.find("pane", a).is_some() && d.find("pane", b).is_some() && d.find("pane", c).is_some());

    // 6. While Settings is open, NSMenu::performKeyEquivalent: dispatches ⇧⌘↩ directly.
    assert_eq!(app.ask("settings"), "ok");
    app.describe_until(|d| d.find("setting", "card").is_some());
    key(&mut app, "down", 0x24, COMMAND | SHIFT, RETURN);
    app.describe_until(|d| d.find("setting", "card").is_none() && d.find("pane", a) == Some(zoomed_pane) && d.find("pane", b).is_none());

    // None of the ⇧⌘↩ presses leaked to kitty-protocol Terminals (a, c, t stayed "ready";
    // b saw only the explicit "running-unseen" write).
    for id in [a, c, t] {
        assert_eq!(ms.ok(&["read", id]).trim(), "ready", "{id} heard a key");
    }
    assert_eq!(ms.ok(&["read", b]).trim(), "readyrunning-unseen");

    // ⌘↩ without Shift does not zoom (and passes through to the kitty program).
    key(&mut app, "down", 0x24, COMMAND | SHIFT, RETURN);
    app.describe_until(|d| d.find("pane", a).is_some() && d.find("pane", b).is_some() && d.find("pane", c).is_some());
    key(&mut app, "down", 0x24, COMMAND, RETURN);
    ms.wait_for_screen(a, |rows| rows[0] == "ready^[[13;9u");
    let after_cmd_return = app.describe();
    assert!(after_cmd_return.find("pane", a).unwrap()[2] < full_pane[2]);
    assert!(after_cmd_return.find("pane", b).is_some() && after_cmd_return.find("pane", c).is_some());

    // In a one-Terminal window (no Sidebar), ⇧⌘↩ is not bound and reaches a kitty program.
    let single = ms.open(&["sh", "-c", "printf '\\033[>1u'; stty raw -echo; printf 'ready\\r\\n'; exec cat -v"]);
    ms.wait_for_screen(&single, |rows| rows[0] == "ready");
    let mut one = AppWindow::open(&ms, &single);
    one.frame(&ms);
    key(&mut one, "down", 0x24, COMMAND | SHIFT, RETURN);
    wait_until_sent(&ms, &single, "^[[13;10u");
}

#[test]
fn control_command_f_enters_full_screen_where_the_strip_takes_the_room_of_the_windows_buttons() {
    let ms = Moonship::new();
    let id = open_in(&ms, "orbit", &["sh", "-c", "printf 'ready\\r\\n'; exec cat -v"]);
    ms.wait_for_screen(&id, |rows| rows[0] == "ready");
    let mut app = AppWindow::open_app(&ms);
    let windowed = app.describe_until(|d| d.find("pane", &id).is_some() && d.find("workspace", "local.orbit").is_some() && d.find("button", "panel").is_some());

    let equivalent = |app: &mut AppWindow, code: u16, flags: usize, [characters, base, shifted]: [&str; 3]| {
        let hex = |text: &str| if text.is_empty() { "-".to_string() } else { text.bytes().map(|b| format!("{b:02x}")).collect() };
        app.ask(&format!("key-equivalent {code:x} {flags:x} {} {} {}", hex(characters), hex(base), hex(shifted)))
    };
    let check_view_menu = |app: &mut AppWindow, label: &str| {
        let menus = app.ask("menus");
        let all_lines: Vec<&str> = menus.strip_prefix("ok ").unwrap_or(&menus).split("\\n").collect();
        // Across the entire menu bar, AppKit keeps exactly one visible
        // toggleFullScreen: item (no second full-screen item added).
        let visible_fs: Vec<&&str> = all_lines
            .iter()
            .filter(|line| line.contains("\ttoggleFullScreen:\t") && line.contains("\tvisible\t"))
            .collect();
        assert_eq!(visible_fs.len(), 1, "{label}: expected 1 visible toggleFullScreen: item, got {visible_fs:#?}\nall menus: {all_lines:#?}");
        let view_lines: Vec<&str> = all_lines
            .iter()
            .copied()
            .skip_while(|line| *line != "menu View" && !line.starts_with("menu View\t"))
            .skip(1)
            .take_while(|line| !line.starts_with("menu "))
            .collect();
        assert!(
            view_lines.iter().any(|line| line.starts_with("item Enter Full Screen\ttoggleFullScreen:\t") && line.contains("\tvisible\t")),
            "{label}: missing visible Enter Full Screen in View menu: {view_lines:#?}"
        );
        // ⌃⌘F (COMMAND | CONTROL = 0x140000) is bound to toggleFullScreen: either
        // directly on the visible item or on macOS's hidden alternate.
        assert!(
            view_lines.iter().any(|line| {
                line.starts_with("item Enter Full Screen\ttoggleFullScreen:\tf\t140000\t0\t")
                    && (line.ends_with("\tvisible\tnot-when-hidden") || line.ends_with("\thidden\twhen-hidden"))
            }),
            "{label}: missing ⌃⌘F binding on toggleFullScreen: in View menu: {view_lines:#?}"
        );
        // Separated from the scroll items above it.
        let fs_pos = view_lines.iter().position(|line| line.starts_with("item Enter Full Screen\ttoggleFullScreen:\t")).unwrap();
        assert_eq!(view_lines.get(fs_pos.saturating_sub(1)).copied(), Some("separator"), "{label}: View menu: {view_lines:#?}");
    };

    // 1. View menu has "Enter Full Screen" with toggleFullScreen: and ⌃⌘F, with
    //    no second full-screen item added by AppKit.
    check_view_menu(&mut app, "APP");

    // 2. Window collectionBehavior includes NSWindowCollectionBehaviorFullScreenPrimary (0x80).
    #[cfg(target_os = "macos")]
    {
        let reply = app.ask("collection-behavior");
        let behavior = usize::from_str_radix(reply.strip_prefix("ok ").unwrap_or(""), 16).unwrap_or_else(|_| panic!("unexpected collection-behavior reply: {reply:?}"));
        assert_ne!(behavior & (1 << 7), 0, "expected NSWindowCollectionBehaviorFullScreenPrimary in {behavior:#x}");
    }

    // 3. performKeyEquivalent: leaves ⌃⌘F on both U.S. and Turkish-QWERTY-PC.
    for layout in ["com.apple.keylayout.US", "com.apple.keylayout.Turkish-QWERTY-PC"] {
        assert_eq!(app.ask(&format!("layout {layout}")), "ok");
        assert_eq!(equivalent(&mut app, 0x03, COMMAND | CONTROL, ["\u{06}", "f", "F"]), "ok left", "{layout}");
    }

    // 4. With the list beside it, full screen changes the place of nothing;
    //    but there is no window to move any more.
    let hide = windowed.find("button", "sidebar").unwrap();
    let beside = (hide[0] / 2, hide[1] + hide[3] / 2);
    app.click_at(beside);
    assert_eq!(app.ask("moves"), "ok 1");
    assert_eq!(app.ask("fullscreen enter"), "ok");
    let full = app.describe();
    for (kind, name) in [("button", "sidebar"), ("workspace", "local.orbit"), ("card", "window"), ("pane", id.as_str())] {
        assert_eq!(full.find(kind, name), windowed.find(kind, name), "{kind} {name}");
    }
    app.click_at(beside);
    assert_eq!(app.ask("moves"), "ok 1", "full-screen clicks must not drag the window");

    // 5. With the list put away, the strip starts after the window's buttons
    //    in a window, and at its edge in full screen, where there are none.
    assert_eq!(app.ask("layout com.apple.keylayout.US"), "ok");
    let start = |d: &Described| (d.find("button", "sidebar").unwrap()[0], d.find("tab", &id).unwrap()[0]);
    key(&mut app, "down", 0x2c, COMMAND, ["/", "/", "?"]);
    let full = start(&app.describe_until(|d| d.find("workspace", "local.orbit").is_none()));
    assert_eq!(app.ask("fullscreen exit"), "ok");
    let described = app.describe();
    let window = start(&described);
    // On Linux they are in a bar of their own.
    if cfg!(target_os = "macos") {
        assert!(window.0 > full.0 + 100 && window.1 > full.1 + 100, "{window:?} in a window, {full:?} in full screen");
    } else {
        assert_eq!(window, full);
    }

    // Resizing in full screen lays out cleanly and renders a frame.
    assert_eq!(app.ask("fullscreen enter"), "ok");
    assert_eq!(app.ask("resize 1400 900"), "ok");
    assert!(app.describe().find("pane", &id).unwrap()[2] > described.find("pane", &id).unwrap()[2]);
    app.frame(&ms);

    // 6. A transition that fails leaves the window as it was.
    assert_eq!(app.ask("fullscreen fail"), "ok");
    assert_eq!(start(&app.describe()), window);
    key(&mut app, "down", 0x2c, COMMAND, ["/", "/", "?"]);
    app.describe_until(|d| d.find("workspace", "local.orbit").is_some());
    app.click_at(beside);
    assert_eq!(app.ask("moves"), "ok 1,1");

    // 7. One-Terminal window (ONE) also has Enter Full Screen (no duplicate),
    //    NSWindowCollectionBehaviorFullScreenPrimary, and leaves ⌃⌘F.
    let mut one = AppWindow::open(&ms, &id);
    one.frame(&ms);
    check_view_menu(&mut one, "ONE");
    #[cfg(target_os = "macos")]
    {
        let reply = one.ask("collection-behavior");
        let behavior = usize::from_str_radix(reply.strip_prefix("ok ").unwrap_or(""), 16).unwrap_or_else(|_| panic!("unexpected ONE collection-behavior reply: {reply:?}"));
        assert_ne!(behavior & (1 << 7), 0, "expected NSWindowCollectionBehaviorFullScreenPrimary on ONE: {behavior:#x}");
    }
    for layout in ["com.apple.keylayout.US", "com.apple.keylayout.Turkish-QWERTY-PC"] {
        assert_eq!(one.ask(&format!("layout {layout}")), "ok");
        assert_eq!(equivalent(&mut one, 0x03, COMMAND | CONTROL, ["\u{06}", "f", "F"]), "ok left", "ONE {layout}");
    }
}

#[test]
fn a_terminal_shown_while_the_window_is_off_screen_is_not_seen() {
    let ms = Moonship::new();
    let a = ms.open(&["sh", "-c", BLOCKS]);
    ms.ok(&["focus", &a]);
    wait_for_status(&ms, &a, "working");
    #[cfg(target_os = "macos")]
    let mut app = {
        let bundle = ms.dir.join("Moonship.app");
        make_bundle(&bundle, version!(), BUNDLE_ID);
        AppWindow::open_app_from(&ms, &bundle.join("Contents/MacOS/moonship"), &[])
    };
    #[cfg(target_os = "linux")]
    let mut app = AppWindow::open_app_from(&ms, &ms.dir.join("moonship"), &[("DBUS_SESSION_BUS_ADDRESS", "disabled-in-control".into())]);
    app.describe_until(|d| d.find("pane", &a).is_some());
    app.hears_of_all();
    assert_eq!(app.ask("notify-auth granted"), "ok");
    // Shown, with the keys, but not on screen, as when the screen is
    // locked: the Agent that comes to wait is not seen, so it is posted.
    assert_eq!(app.ask("focus in"), "ok");
    assert_eq!(app.ask("visible off"), "ok");
    ms.ok(&["write", &a, "\r"]);
    let posted = notifications_until(&mut app, 1);
    assert_eq!(posted[0].1, a);
    // Back on screen, it is seen, and its notification goes.
    assert_eq!(app.ask("visible on"), "ok");
    removed_until(&mut app, &[&posted[0].0]);
    // Each time the window has the keys again, the authorization is read
    // again: the user may have turned the notifications off meanwhile.
    let refreshed: usize = app.ask("notify-refreshed").strip_prefix("ok ").unwrap().parse().unwrap();
    assert_eq!(app.ask("focus out"), "ok");
    assert_eq!(app.ask("notify-refreshed"), format!("ok {refreshed}"));
    assert_eq!(app.ask("focus in"), "ok");
    assert_eq!(app.ask("notify-refreshed"), format!("ok {}", refreshed + 1));
}

/// Notifications recorded as posted in control mode:
/// `(identifier, terminal_id, sound, title, body)` per line.
fn notifications(app: &mut AppWindow) -> Vec<(String, String, String, String, String)> {
    let reply = app.ask("notifications");
    let text = reply.strip_prefix("ok").unwrap_or_else(|| panic!("notifications: {reply}")).trim_start().replace("\\n", "\n");
    text.lines()
        .filter(|line| !line.is_empty())
        .map(|line| {
            let parts: Vec<&str> = line.splitn(5, '\t').collect();
            assert_eq!(parts.len(), 5, "malformed notification line: {line:?}");
            let body = if parts[4] == "-" { String::new() } else { parts[4].to_owned() };
            (parts[0].to_owned(), parts[1].to_owned(), parts[2].to_owned(), parts[3].to_owned(), body)
        })
        .collect()
}

fn notifications_until(app: &mut AppWindow, count: usize) -> Vec<(String, String, String, String, String)> {
    let deadline = patience();
    loop {
        let posted = notifications(app);
        if posted.len() >= count {
            return posted;
        }
        assert!(Instant::now() < deadline, "only {posted:?} posted, not {count}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn notifications_removed(app: &mut AppWindow) -> Vec<String> {
    let reply = app.ask("notifications-removed");
    let text = reply.strip_prefix("ok").unwrap_or_else(|| panic!("notifications-removed: {reply}")).trim_start().replace("\\n", "\n");
    text.lines().filter(|line| !line.is_empty()).map(str::to_owned).collect()
}

fn removed_until(app: &mut AppWindow, wanted: &[&str]) -> Vec<String> {
    let deadline = patience();
    loop {
        let removed = notifications_removed(app);
        if wanted.iter().all(|id| removed.iter().any(|r| r == id)) {
            return removed;
        }
        assert!(Instant::now() < deadline, "expected {wanted:?} in removed {removed:?}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(target_os = "macos")]
#[test]
fn an_alert_while_the_window_is_behind_posts_a_notification_and_clears_when_attended() {
    let ms = Moonship::new();
    // Helper: an Agent with a custom title and base64-encoded OSC 7501 message
    // ("Allow Bash?" = QWxsb3cgQmFzaD8=), one without a message, and one that
    // reports error with a message ("Build failed" = QnVpbGQgZmFpbGVk).
    // Sending "err" to BLOCKS_MSG transitions straight from blocked to error
    // without clearing unseen, producing a second notification in the same thread.
    const BLOCKS_MSG: &str = r#"printf '\033]2;api-refactor\033\\\033]7501;state=working:app=test-agent\033\\'; while read x; do if [ "$x" = err ]; then printf '\033]7501;state=error:msg=QnVpbGQgZmFpbGVk\033\\'; else printf '\033]7501;state=blocked:kind=permission:msg=QWxsb3cgQmFzaD8=\033\\'; read y; if [ "$y" = err ]; then printf '\033]7501;state=error:msg=QnVpbGQgZmFpbGVk\033\\'; read z; fi; printf '\033]7501;state=working\033\\'; fi; done"#;
    const ERRORS_MSG: &str = r"printf '\033]2;builder\033\\\033]7501;state=working:app=test-agent\033\\'; while read x; do printf '\033]7501;state=error:msg=QnVpbGQgZmFpbGVk\033\\'; read x; printf '\033]7501;state=working\033\\'; done";

    let a = ms.open(&["sh", "-c", BLOCKS_MSG]);
    let b = ms.open(&["sh", "-c", DONES]);
    let c = ms.open(&["sh", "-c", ERRORS_MSG]);
    let shell = ms.open(&["sh", "-c", "exec cat"]);
    ms.ok(&["focus", &shell]);
    wait_for_status(&ms, &a, "working");
    wait_for_status(&ms, &b, "working");
    wait_for_status(&ms, &c, "working");

    // 1. Unbundled binary: never uses notifications, behaves exactly as today.
    {
        let mut unbundled = AppWindow::open_app(&ms);
        unbundled.describe_until(|d| d.find("pane", &shell).is_some());
        unbundled.hears_of_all();
        assert_eq!(unbundled.ask("notify-auth"), "ok unavailable");
        assert_eq!(unbundled.ask("focus out"), "ok");
        ms.ok(&["write", &a, "\r"]);
        assert_eq!(alerts_until(&mut unbundled, 1), [format!("blocked {a}")]);
        assert!(notifications(&mut unbundled).is_empty());
        ms.ok(&["write", &a, "\r"]);
        wait_for_status(&ms, &a, "working");
    }

    // 2. Bundle with wrong identifier or path not ending in `.app`: never uses
    //    notifications, behaves as today.
    for (dir_name, ident) in [("Wrong.app", "com.example.other"), ("NotAnApp", BUNDLE_ID)] {
        let wrong = ms.dir.join(dir_name);
        make_bundle(&wrong, version!(), ident);
        let mut other = AppWindow::open_app_from(&ms, &wrong.join("Contents/MacOS/moonship"), &[]);
        other.describe_until(|d| d.find("pane", &shell).is_some());
        other.hears_of_all();
        assert_eq!(other.ask("notify-auth"), "ok unavailable", "{dir_name}");
        assert_eq!(other.ask("focus out"), "ok");
        ms.ok(&["write", &a, "\r"]);
        assert_eq!(alerts_until(&mut other, 1), [format!("blocked {a}")], "{dir_name}");
        assert!(notifications(&mut other).is_empty(), "{dir_name}");
        ms.ok(&["write", &a, "\r"]);
        wait_for_status(&ms, &a, "working");
    }

    // 3. Real Moonship.app bundle (with sound WAVs in Contents/Resources) in
    //    control mode: never touches UNUserNotificationCenter, records every
    //    post, removal, auth transition and click.
    let bundle = ms.dir.join("Moonship.app");
    make_bundle(&bundle, version!(), BUNDLE_ID);
    let resources = bundle.join("Contents/Resources");
    std::fs::create_dir_all(&resources).unwrap();
    for name in ["blocked", "done", "error"] {
        ms.ok(&["sound", name, "--wav", resources.join(format!("{name}.wav")).to_str().unwrap()]);
    }
    let binary = bundle.join("Contents/MacOS/moonship");
    let mut app = AppWindow::open_app_from(&ms, &binary, &[]);
    app.describe_until(|d| d.find("pane", &shell).is_some());
    app.hears_of_all();
    assert_eq!(app.ask("bundle"), "ok com.bgnresearch.moonship");

    // Authorization is never asked at launch.
    assert_eq!(app.ask("notify-auth"), "ok not-asked");

    // Window key & on screen: Alert sounds as today, nothing posted, auth not asked.
    assert_eq!(app.ask("focus in"), "ok");
    ms.ok(&["write", &a, "\r"]);
    assert_eq!(alerts_until(&mut app, 1), [format!("blocked {a}")]);
    assert!(notifications(&mut app).is_empty());
    assert_eq!(app.ask("notify-auth"), "ok not-asked");
    ms.ok(&["write", &a, "\r"]);
    wait_for_status(&ms, &a, "working");

    // First Alert while window is not key: asks authorization, and because not
    // yet answered, sounds as today so nothing is lost.
    assert_eq!(app.ask("focus out"), "ok");
    ms.ok(&["write", &a, "\r"]);
    assert_eq!(alerts_until(&mut app, 2)[1], format!("blocked {a}"));
    assert_eq!(app.ask("notify-auth"), "ok asking");
    assert!(notifications(&mut app).is_empty());
    ms.ok(&["write", &a, "\r"]);
    wait_for_status(&ms, &a, "working");

    // Denied authorization: sounds as today, nothing posted.
    assert_eq!(app.ask("notify-auth denied"), "ok");
    assert_eq!(app.ask("notify-auth"), "ok denied");
    ms.ok(&["write", &a, "\r"]);
    assert_eq!(alerts_until(&mut app, 3)[2], format!("blocked {a}"));
    assert!(notifications(&mut app).is_empty());
    ms.ok(&["write", &a, "\r"]);
    wait_for_status(&ms, &a, "working");

    // Granted authorization:
    assert_eq!(app.ask("notify-auth granted"), "ok");
    assert_eq!(app.ask("notify-auth"), "ok granted");

    // Window key & on screen: still sounds locally, nothing posted.
    assert_eq!(app.ask("focus in"), "ok");
    ms.ok(&["write", &b, "\r"]);
    assert_eq!(alerts_until(&mut app, 4)[3], format!("done {b}"));
    assert!(notifications(&mut app).is_empty());
    ms.ok(&["write", &b, "\r"]);
    wait_for_status(&ms, &b, "working");

    // Window not key (focus out): posted with title, body, Moonship's sound and
    // thread id; NOT sounded locally.
    assert_eq!(app.ask("focus out"), "ok");
    ms.ok(&["write", &a, "\r"]);
    let posted = notifications_until(&mut app, 1);
    assert_eq!((&posted[0].1, &posted[0].2, &posted[0].3, &posted[0].4), (&a, &"blocked.wav".to_owned(), &"api-refactor".to_owned(), &"Allow Bash?".to_owned()));
    let a_notif_1 = posted[0].0.clone();
    assert_eq!(alerts(&mut app).len(), 4, "background Alert must not sound locally");

    // Status with no message: empty body, done.wav sound.
    ms.ok(&["write", &b, "\r"]);
    let posted = notifications_until(&mut app, 2);
    assert_eq!((&posted[1].1, &posted[1].2, &posted[1].3, &posted[1].4), (&b, &"done.wav".to_owned(), &"sh".to_owned(), &String::new()));
    let b_notif = posted[1].0.clone();

    // Error status with message: error.wav sound.
    ms.ok(&["write", &c, "\r"]);
    let posted = notifications_until(&mut app, 3);
    assert_eq!((&posted[2].1, &posted[2].2, &posted[2].3, &posted[2].4), (&c, &"error.wav".to_owned(), &"builder".to_owned(), &"Build failed".to_owned()));
    let c_notif = posted[2].0.clone();
    assert_eq!(alerts(&mut app).len(), 4);

    // Window key, NOT on screen (minimized / hidden / occluded): still posts,
    // does not sound locally. Send a second unattended alert on the same
    // Terminal (blocked -> error) so clicking removes both delivered ids.
    ms.ok(&["write", &a, "\r"]);
    wait_for_status(&ms, &a, "working");
    removed_until(&mut app, &[&a_notif_1]);
    assert_eq!(app.ask("focus in"), "ok");
    assert_eq!(app.ask("visible off"), "ok");
    ms.ok(&["write", &a, "\r"]);
    let posted = notifications_until(&mut app, 4);
    assert_eq!((&posted[3].1, &posted[3].2, &posted[3].3, &posted[3].4), (&a, &"blocked.wav".to_owned(), &"api-refactor".to_owned(), &"Allow Bash?".to_owned()));
    let a_notif_2 = posted[3].0.clone();
    ms.ok(&["write", &a, "err\r"]);
    let posted = notifications_until(&mut app, 5);
    assert_eq!((&posted[4].1, &posted[4].2, &posted[4].3, &posted[4].4), (&a, &"error.wav".to_owned(), &"api-refactor".to_owned(), &"Build failed".to_owned()));
    let a_notif_3 = posted[4].0.clone();
    assert_eq!(alerts(&mut app).len(), 4);
    assert_eq!(app.ask("visible on"), "ok");
    assert_eq!(app.ask("focus out"), "ok");

    // Clicking a notification brings the App forward, shows that Terminal, and
    // removes all of its delivered notifications (leaving b and c untouched).
    assert_eq!(app.ask("forwarded"), "ok 0");
    assert_eq!(app.ask(&format!("notify-click {a}")), "ok");
    assert_eq!(app.ask("forwarded"), "ok 1");
    app.describe_until(|d| d.find("pane", &a).is_some());
    wait_for_layout(&ms, |l| l.lines().any(|line| line == format!("focus {a}")));
    let removed = removed_until(&mut app, &[&a_notif_1, &a_notif_2, &a_notif_3]);
    assert!(!removed.contains(&b_notif), "unattended b should not be removed: {removed:?}");
    assert!(!removed.contains(&c_notif), "unattended c should not be removed: {removed:?}");

    // Attending to b by clicking its tab removes b's delivered
    // notification, leaving c untouched.
    assert_eq!(app.ask("focus in"), "ok");
    let described = app.describe_until(|d| d.find("tab", &b).is_some());
    app.click_at(described.center("tab", &b));
    app.describe_until(|d| d.find("pane", &b).is_some());
    let removed = removed_until(&mut app, &[&b_notif]);
    assert!(!removed.contains(&c_notif), "unattended c should not be removed: {removed:?}");

    // Clearing c by closing it removes c's delivered notification; clicking a
    // stale notification for gone Terminal c still brings the App forward
    // without changing focus.
    ms.ok(&["close", &c]);
    removed_until(&mut app, &[&c_notif]);
    assert_eq!(app.ask("focus out"), "ok");
    assert_eq!(app.ask(&format!("notify-click {c}")), "ok");
    assert_eq!(app.ask("forwarded"), "ok 2");
    assert!(app.describe().find("pane", &b).is_some(), "gone Terminal click must keep focus on b");

    // Merged Alert (two Agents within 150 ms while unfocused): both post with
    // their own thread ids, only the most urgent carries the sound.
    ms.ok(&["write", &a, "\r"]);
    ms.ok(&["write", &b, "\r"]);
    wait_for_status(&ms, &a, "working");
    wait_for_status(&ms, &b, "working");
    ms.ok(&["write", &b, "\r"]);
    ms.ok(&["write", &a, "\r"]);
    let posted = notifications_until(&mut app, 7);
    let batch = &posted[5..7];
    let by_term = |id: &str| batch.iter().find(|n| n.1 == id).unwrap_or_else(|| panic!("missing {id} in {batch:?}"));
    let a_merged = by_term(&a).0.clone();
    let b_merged = by_term(&b).0.clone();
    assert_eq!(by_term(&a).2, "blocked.wav");
    assert_eq!(by_term(&b).2, "none");
    assert_eq!(alerts(&mut app).len(), 4);

    // Bringing the window back to the front (`focus in`) attends to the
    // currently focused Terminal (b) and removes its notification, leaving a's.
    assert_eq!(app.ask("focus in"), "ok");
    let removed = removed_until(&mut app, &[&b_merged]);
    assert!(!removed.contains(&a_merged), "unattended a should stay until attended: {removed:?}");
    assert_eq!(app.ask("focus out"), "ok");

    // sounds = off: background Alert still posts, with no sound.
    ms.ok(&["write", &a, "\r"]);
    wait_for_status(&ms, &a, "working");
    write_settings(&ms, "sounds = off\n");
    // Give the settings watcher a moment to reload, then alert.
    std::thread::sleep(Duration::from_millis(300));
    ms.ok(&["write", &a, "\r"]);
    let posted = notifications_until(&mut app, 8);
    assert_eq!((&posted[7].1, &posted[7].2, &posted[7].3, &posted[7].4), (&a, &"none".to_owned(), &"api-refactor".to_owned(), &"Allow Bash?".to_owned()));
    assert_eq!(alerts(&mut app).len(), 4);
    drop(app);

    // 4. Bundle without sound WAV files falls back to the default sound.
    write_settings(&ms, "sounds = on\n");
    ms.ok(&["write", &a, "\r"]);
    wait_for_status(&ms, &a, "working");
    let no_wav = ms.dir.join("NoWav.app");
    make_bundle(&no_wav, version!(), BUNDLE_ID);
    let mut fallback = AppWindow::open_app_from(&ms, &no_wav.join("Contents/MacOS/moonship"), &[]);
    fallback.describe_until(|d| d.find("pane", &b).is_some());
    fallback.hears_of_all();
    assert_eq!(fallback.ask("notify-auth granted"), "ok");
    assert_eq!(fallback.ask("focus out"), "ok");
    ms.ok(&["write", &a, "\r"]);
    let posted = notifications_until(&mut fallback, 1);
    assert_eq!((&posted[0].1, &posted[0].2, &posted[0].3, &posted[0].4), (&a, &"default".to_owned(), &"api-refactor".to_owned(), &"Allow Bash?".to_owned()));
}

#[test]
fn imported_themes_are_listed_applied_in_the_app_replaced_and_removed() {
    let ms = Moonship::new();
    let themes_dir = ms.dir.join("config").join("themes");

    // Listing before any import shows built-ins only and creates no folder.
    let listed = ms.ok(&["theme", "list"]);
    let lines: Vec<&str> = listed.lines().collect();
    assert_eq!(lines, ["light\tlight\tbuilt-in", "dark\tdark\tbuilt-in", "slate\tdark\tbuilt-in", "oled\tdark\tbuilt-in"]);
    assert!(!themes_dir.exists());

    // Import a Ghostty theme file by path.
    let ghostty_src = ms.dir.join("Night Ink");
    std::fs::write(&ghostty_src, "background = #122436\nforeground = #e0f0ff\npalette = 0=#050607\n").unwrap();
    assert_eq!(ms.ok(&["theme", "import", ghostty_src.to_str().unwrap()]).trim(), "Night Ink");
    assert!(themes_dir.join("Night Ink").is_file());

    // Import an iTerm2 XML plist (keeps name without `.itermcolors`).
    let iterm_src = ms.dir.join("Morning Paper.itermcolors");
    let iterm_xml = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n",
        "<plist version=\"1.0\"><dict>\n",
        "<key>Background Color</key><dict>",
        "<key>Red Component</key><real>0.9411764705882353</real>",
        "<key>Green Component</key><real>0.9098039215686274</real>",
        "<key>Blue Component</key><real>0.8470588235294118</real>",
        "<key>Color Space</key><string>sRGB</string>",
        "</dict>\n",
        "<key>Foreground Color</key><dict>",
        "<key>Red Component</key><real>0.1</real>",
        "<key>Green Component</key><real>0.1</real>",
        "<key>Blue Component</key><real>0.12</real>",
        "<key>Color Space</key><string>sRGB</string>",
        "</dict>\n",
        "</dict></plist>\n",
    );
    std::fs::write(&iterm_src, iterm_xml).unwrap();
    assert_eq!(ms.ok(&["theme", "import", iterm_src.to_str().unwrap()]).trim(), "Morning Paper");
    assert!(themes_dir.join("Morning Paper").is_file());

    // A hand-placed file with problems is listed with `problems` and omitted
    // from usable theme names in settings errors.
    std::fs::write(themes_dir.join("Broken"), "background = red\n").unwrap();
    let listed = ms.ok(&["theme", "list"]);
    let lines: Vec<&str> = listed.lines().collect();
    assert_eq!(
        lines,
        [
            "light\tlight\tbuilt-in",
            "dark\tdark\tbuilt-in",
            "slate\tdark\tbuilt-in",
            "oled\tdark\tbuilt-in",
            "Broken\tproblems\timported",
            "Morning Paper\tlight\timported",
            "Night Ink\tdark\timported",
        ]
    );
    write_settings(&ms, "theme = Missing\n");
    let out = ms.run(&["settings"]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("theme is light, dark, slate, oled, Morning Paper, Night Ink, or two"), "{stderr}");

    // Settings `theme = Morning Paper/Night Ink` reaches the App in both
    // appearances, the window around the Terminals tinted with each: 3.3%
    // of the way from a dark background to its text, 4.8% on light.
    write_settings(&ms, "theme = Morning Paper/Night Ink\n");
    let shell = ms.open(&["sh", "-c", "exec cat"]);
    ms.ok(&["focus", &shell]);
    let mut app = AppWindow::open_app(&ms);
    let [x, y, w, h] = app.describe_until(|d| d.find("pane", &shell).is_some()).find("pane", &shell).unwrap();
    let (width, height, _) = app.frame(&ms);
    let (at, window) = (((y + h - 4) * width + x + w - 4) * 4, ((height - 4) * width + 4) * 4);
    let background_until = |app: &mut AppWindow, (wanted, around): ([u8; 3], [u8; 3])| {
        app.frame_until(&ms, |pixels| pixels[at..at + 3] == wanted && pixels[window..window + 3] == around);
    };
    background_until(&mut app, ([0x12, 0x24, 0x36], [25, 43, 61]));
    assert_eq!(app.ask("appearance light"), "ok");
    background_until(&mut app, ([240, 232, 216], [230, 222, 207]));
    assert_eq!(app.ask("appearance dark"), "ok");
    background_until(&mut app, ([0x12, 0x24, 0x36], [25, 43, 61]));

    // Replacing an imported theme updates the running App at once without
    // touching the settings file.
    std::fs::write(&ghostty_src, "background = #362412\nforeground = #ffe0c0\n").unwrap();
    assert_eq!(ms.ok(&["theme", "import", ghostty_src.to_str().unwrap(), "Night Ink"]).trim(), "Night Ink");
    background_until(&mut app, ([0x36, 0x24, 0x12], [61, 42, 24]));

    // Removing a theme the settings name shows a problem in the running App at
    // once; importing it again clears the problem and applies its new colors.
    assert_eq!(app.ask("settings appearance"), "ok");
    app.describe_until(|d| d.find("setting", "theme-auto").is_some());
    settings_says_until(&mut app, "theme", false);
    ms.ok(&["theme", "remove", "Night Ink"]);
    settings_says_until(&mut app, "theme", true);
    std::fs::write(&ghostty_src, "background = #1a2b3c\nforeground = #ddeeff\n").unwrap();
    assert_eq!(ms.ok(&["theme", "import", ghostty_src.to_str().unwrap(), "Night Ink"]).trim(), "Night Ink");
    settings_says_until(&mut app, "theme", false);
    assert_eq!(app.ask("settings"), "ok");
    background_until(&mut app, ([0x1a, 0x2b, 0x3c], [32, 49, 66]));
    drop(app);

    // `render --theme` takes an imported theme name too: cell (0, 0) shows the
    // cursor (falling back to foreground), and the bottom-right corner shows
    // the background.
    let rendered = ms.dir.join("imported.png");
    ms.ok(&["render", &shell, rendered.to_str().unwrap(), "--theme", "Morning Paper"]);
    let (_, _, pixels) = desktop::png::read(&rendered).unwrap();
    assert_eq!(&pixels[0..3], &[26, 26, 31]);
    assert_eq!(&pixels[pixels.len() - 4..pixels.len() - 1], &[240, 232, 216]);

    // Removing an imported theme takes it away.
    ms.ok(&["theme", "remove", "Night Ink"]);
    assert!(!themes_dir.join("Night Ink").exists());
    assert!(!ms.ok(&["theme", "list"]).contains("Night Ink"));
    let out = ms.run(&["settings"]);
    assert!(!out.status.success());

    // Every refusal fails with `moonship:` on stderr and non-zero status.
    let refused = |args: &[&str]| -> String {
        let out = ms.run(args);
        assert!(!out.status.success(), "{args:?} unexpectedly succeeded: {}", String::from_utf8_lossy(&out.stdout));
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(err.starts_with("moonship: "), "missing prefix for {args:?}: {err}");
        err
    };
    let path = ghostty_src.to_str().unwrap();
    for builtin in ["light", "dark", "oled"] {
        refused(&["theme", "import", path, builtin]);
        refused(&["theme", "remove", builtin]);
    }
    let too_long = "a".repeat(65);
    for bad_name in ["bad/name", ".hidden", " leading", "trailing ", "a\tb", too_long.as_str()] {
        refused(&["theme", "import", path, bad_name]);
    }
    let bad_ghostty = ms.dir.join("bad-ghostty");
    std::fs::write(&bad_ghostty, "background = #112233\nforeground = red\n").unwrap();
    let err = refused(&["theme", "import", bad_ghostty.to_str().unwrap(), "Bad"]);
    assert!(err.contains(":2:") && err.contains("#rrggbb"), "{err}");
    assert!(!themes_dir.join("Bad").exists());

    let bad_iterm = ms.dir.join("bad.itermcolors");
    std::fs::write(&bad_iterm, "<?xml version=\"1.0\"?><plist version=\"1.0\"><array/></plist>").unwrap();
    refused(&["theme", "import", bad_iterm.to_str().unwrap(), "BadIterm"]);
    assert!(!themes_dir.join("BadIterm").exists());

    refused(&["theme", "import", "no-such-moonship-test-theme"]);
    refused(&["theme", "remove", "No Such Theme"]);
    refused(&["theme", "remove", "morning paper"]);
    assert!(themes_dir.join("Morning Paper").is_file());
}

#[test]
fn theme_import_finds_a_ghostty_theme_by_name_in_xdg_config_home() {
    let ms = Moonship::new();
    let xdg = ms.dir.join("xdg");
    let xdg_themes = xdg.join("ghostty").join("themes");
    std::fs::create_dir_all(&xdg_themes).unwrap();
    std::fs::write(xdg_themes.join("Catppuccin Test"), "background = #1e1e2e\nforeground = #cdd6f4\n").unwrap();

    let out = ms.command(&["theme", "import", "Catppuccin Test"]).env("XDG_CONFIG_HOME", &xdg).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "Catppuccin Test\n");

    let out = ms.command(&["theme", "import", "Catppuccin Test", "Renamed Copy"]).env("XDG_CONFIG_HOME", &xdg).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "Renamed Copy\n");

    // Without XDG_CONFIG_HOME, falls back to ~/.config/ghostty/themes/ in the sandbox's HOME.
    let home_themes = ms.dir.join("home").join(".config").join("ghostty").join("themes");
    std::fs::create_dir_all(&home_themes).unwrap();
    std::fs::write(home_themes.join("Home Theme"), "background = #f5f5f5\n").unwrap();
    assert_eq!(ms.ok(&["theme", "import", "Home Theme"]).trim(), "Home Theme");

    let listed = ms.ok(&["theme", "list"]);
    let lines: Vec<&str> = listed.lines().collect();
    assert_eq!(
        lines,
        [
            "light\tlight\tbuilt-in",
            "dark\tdark\tbuilt-in",
            "slate\tdark\tbuilt-in",
            "oled\tdark\tbuilt-in",
            "Catppuccin Test\tdark\timported",
            "Home Theme\tlight\timported",
            "Renamed Copy\tdark\timported",
        ]
    );
}

#[test]
fn skill_refresh_migrates_unmodified_revisions_only() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let ms = Moonship::new();
    let home = ms.dir.join("home");
    let claude = home.join(".claude/skills/moonship/SKILL.md");
    let shared = home.join(".agents/skills/moonship/SKILL.md");
    let first = include_str!("../skills/moonship-v1.md");
    let second = include_str!("../skills/moonship-v2.md");
    let latest = include_str!("../skills/moonship-v14.md");
    let refresh = || assert_eq!(skill(&ms, &[], &["refresh"]), (String::new(), String::new(), true));
    assert_eq!(skill(&ms, &[], &["version"]).0.trim(), "14");
    refresh();
    assert!(!shared.exists() && !claude.exists());
    std::fs::create_dir_all(claude.parent().unwrap()).unwrap();
    std::fs::create_dir_all(shared.parent().unwrap()).unwrap();
    let target = home.join("skill");
    symlink(&target, &claude).unwrap();
    std::fs::write(&target, first).unwrap();
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o640)).unwrap();
    std::fs::write(&shared, second).unwrap();
    refresh();
    assert!(claude.is_symlink());
    assert_eq!(std::fs::metadata(&target).unwrap().permissions().mode() & 0o777, 0o640);
    for path in [&shared, &claude] {
        assert_eq!(std::fs::read_to_string(path).unwrap(), latest);
    }
    std::fs::write(&shared, include_str!("../skills/moonship-v3.md")).unwrap();
    refresh();
    assert_eq!(std::fs::read_to_string(&shared).unwrap(), latest);
    std::fs::write(&shared, include_str!("../skills/moonship-v4.md")).unwrap();
    refresh();
    assert_eq!(std::fs::read_to_string(&shared).unwrap(), latest);
    std::fs::write(&shared, include_str!("../skills/moonship-v5.md")).unwrap();
    refresh();
    assert_eq!(std::fs::read_to_string(&shared).unwrap(), latest);
    std::fs::write(&shared, include_str!("../skills/moonship-v6.md")).unwrap();
    refresh();
    assert_eq!(std::fs::read_to_string(&shared).unwrap(), latest);
    std::fs::write(&shared, include_str!("../skills/moonship-v7.md")).unwrap();
    refresh();
    assert_eq!(std::fs::read_to_string(&shared).unwrap(), latest);
    let file = std::fs::File::open(&shared).unwrap();
    refresh();
    assert_eq!(file.metadata().unwrap().modified().unwrap(), shared.metadata().unwrap().modified().unwrap());
    for text in [format!("{first}my additions"), latest.replace("version 14", "version 15"), "another skill".into()] {
        std::fs::write(&target, &text).unwrap();
        refresh();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), text);
    }
    std::fs::remove_file(&shared).unwrap();
    refresh();
    assert!(!shared.exists() && !home.join(".codex/hooks.json").exists() && !home.join(".claude/settings.json").exists());
}

#[test]
fn the_command_palette_runs_the_matching_menu_action_without_typing_into_the_terminal() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-c", "exec cat"]);
    ms.ok(&["focus", &id]);
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("pane", &id).is_some());
    let palette = format!("command {}", menu_command(&mut app, "Go", "Command Palette…"));
    let first = |app: &mut AppWindow, wanted: &str| {
        let deadline = patience();
        while found(app).and_then(|(_, _, chosen)| chosen).is_none_or(|chosen| chosen.split(" | ").next() != Some(wanted)) {
            assert!(Instant::now() < deadline, "{:?}", found(app));
            std::thread::sleep(Duration::from_millis(20));
        }
        key(app, "down", 0x24, 0, RETURN);
    };
    assert_eq!(app.ask(&palette), "ok");
    assert_eq!(app.ask("commit rename tab"), "ok");
    first(&mut app, "Rename Tab…");
    app.describe_until(|d| cards(d) == ["rename"]);
    key(&mut app, "down", 0x35, 0, ESCAPE);
    app.describe_until(|d| cards(d).is_empty());
    assert_eq!(app.ask(&palette), "ok");
    assert_eq!(app.ask("commit split down"), "ok");
    first(&mut app, "Split Down");
    app.describe_until(|d| cards(d).is_empty() && d.0.iter().filter(|(kind, _, _)| kind == "pane").count() == 2);
    assert_eq!(ms.ok(&["read", &id]).trim(), "");
}

mod above;
mod alerts;
mod asleep;
mod awake;
mod hangup;
mod keeper;
mod chat;
mod consultations;
mod mcp_list;
#[path = "harness/barred.rs"]
mod barred;
#[path = "harness/brought.rs"]
mod brought;
#[path = "harness/goes_down.rs"]
mod goes_down;
#[cfg(target_os = "macos")]
#[path = "harness/bundle.rs"]
mod bundle;
#[cfg(target_os = "macos")]
use bundle::{BUNDLE_ID, make_bundle};
#[path = "harness/kept_damaged.rs"]
mod kept_damaged;
#[path = "harness/low_window.rs"]
mod low_window;
#[path = "harness/odd_output.rs"]
mod odd_output;
#[path = "harness/patience.rs"]
mod patience;
#[path = "harness/program.rs"]
mod program;
#[path = "harness/reads_back.rs"]
mod reads_back;
#[path = "harness/refused.rs"]
mod refused;
#[path = "harness/sealed.rs"]
#[allow(dead_code)]
mod sealed;
#[path = "harness/started.rs"]
mod started;
#[path = "harness/trips.rs"]
mod trips;
mod updates;
mod usage;
mod versions;
mod who;
mod window;

#[cfg(target_os = "linux")]
fn usage(pid: u32) -> (u64, u64) {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap();
    let rss: u64 = status.lines().find_map(|line| line.strip_prefix("VmRSS:")?.split_whitespace().next()?.parse().ok()).unwrap();
    // /proc/PID/schedstat only includes the main thread. Use the
    // process CPU clock so the App's readers and renderer count too.
    unsafe extern "C" {
        fn clock_getcpuclockid(pid: i32, clock: *mut i32) -> i32;
        fn clock_gettime(clock: i32, time: *mut [i64; 2]) -> i32;
    }
    let mut clock = 0;
    let mut time = [0i64; 2];
    // SAFETY: pid_t and clockid_t are int. On 64-bit Linux timespec
    // holds seconds and nanoseconds as two consecutive signed longs.
    assert_eq!(unsafe { clock_getcpuclockid(pid as i32, &mut clock) }, 0);
    assert_eq!(unsafe { clock_gettime(clock, &mut time) }, 0);
    (rss * 1024, (time[0] * 1_000_000_000 + time[1]) as u64)
}

#[cfg(target_os = "linux")]
fn arguments_and_environment(pid: &str) -> Vec<u8> {
    let pid = pid.trim();
    let mut bytes = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap();
    bytes.extend(std::fs::read(format!("/proc/{pid}/environ")).unwrap());
    bytes
}

#[test]
fn a_question_snoozed_rings_again_when_its_time_comes() {
    let ms = Moonship::new();
    let asks = ms.open(&["sh", "-c", r"printf '\033]7501;state=blocked:kind=question:app=test-agent\033\\'; read x"]);
    let other = ms.open(&["cat"]);
    ms.ok(&["focus", &other]);
    wait_for_status(&ms, &asks, "blocked");
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("tab", &asks).is_some());
    assert_eq!(app.ask("focus in"), "ok");
    // Asked before the window opened: nothing sounded. Snoozed for three
    // seconds, of which the one that has begun is one, it comes back, still
    // asking, and rings as a question does.
    assert_eq!(ms.ok(&["list", "snooze", &asks, "+3"]).trim_end(), r#"{"done":true}"#);
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(alerts(&mut app), Vec::<String>::new());
    let deadline = patience();
    while alerts(&mut app).is_empty() {
        assert!(Instant::now() < deadline, "the question never rang again: {}", ms.ok(&["list", "rows"]).trim_end());
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(alerts(&mut app), [format!("blocked {asks}")]);
    assert_eq!(ms.ok(&["list", "rows"]).trim_end(), r#"{"version":1,"rows":[],"muted":[]}"#);
}

#[test]
fn a_press_on_a_notification_with_a_web_page_opens_it_and_no_other_kind_of_link_is_kept() {
    let ms = Moonship::new();
    // A Terminal in front, beside which Moonship's browser opens a page.
    let shell = ms.open(&["cat"]);
    for (key, link) in [("file", "file:///etc/hosts"), ("script", "javascript:alert(1)"), ("bell", "https://example.com/a\u{7}b"), ("upper", "HTTP://example.com/c")] {
        ms.ok(&["list", "notify", "checks", "Not a page", "", "", "0", link, key]);
    }
    let told = ms.ok(&["list", "notifications", "--json"]);
    assert_eq!(told.matches(r#""link":"","#).count(), 4, "{told}");
    ms.ok(&["list", "notify", "checks", "Merged", "", "", "0", "https://example.com/team/orbit/pull/7", "pr-7"]);
    let mut app = AppWindow::open_app(&ms);
    let shown = app.describe_until(|d| d.find("button", "bell").is_some() && d.find("pane", &shell).is_some());
    app.click_at(shown.center("button", "bell"));
    // Newest first: the pull request's.
    let shown = app.describe_until(|d| d.find("bell-row", "0").is_some());
    app.click_at(shown.center("bell-row", "0"));
    let deadline = patience();
    while app.ask("links") != "ok https://example.com/team/orbit/pull/7" {
        assert!(Instant::now() < deadline, "the page never opened: {}", app.ask("links"));
        std::thread::sleep(Duration::from_millis(20));
    }
    // Where Moonship has a browser of its own too, a page of the web goes to
    // the person's own, and one of this computer to Moonship's; with Shift
    // held the other way round.
    assert!(app.ask("page on").starts_with("ok"));
    let (web, here) = ("https://example.com/team/orbit/pull/8", "http://localhost:4321/report");
    let mut own = "ok https://example.com/team/orbit/pull/7".to_owned();
    let mut pages = 0;
    for (n, (link, held, moonships)) in [(web, "", false), (here, "", true), (web, " 0 shift", true), (here, " 0 shift", false)].into_iter().enumerate() {
        let title = format!("Checks failed {n}");
        ms.ok(&["list", "notify", "checks", &title, "", "", "0", link, &format!("told-{n}")]);
        // The bell open, its newest row the new one.
        let newest = |app: &mut AppWindow| app.ask("describe").replace("\\n", "\n").lines().any(|line| line.starts_with("bell-row 0 ") && line.contains(&format!("| {title} |")));
        let deadline = patience();
        while !newest(&mut app) {
            let shown = app.describe();
            if shown.find("bell-row", "0").is_none() {
                app.click_at(shown.center("button", "bell"));
            }
            assert!(Instant::now() < deadline, "the bell never showed it: {}", app.ask("describe"));
            std::thread::sleep(Duration::from_millis(50));
        }
        let (x, y) = app.describe().center("bell-row", "0");
        assert_eq!(app.ask(&format!("click {x} {y}{held}")), "ok");
        if moonships {
            pages += 1;
        } else {
            own = format!("{own}\\n{link}");
        }
        let deadline = patience();
        loop {
            let done = app.ask("page done");
            if (done.matches("open ").count(), app.ask("links").as_str()) == (pages, own.as_str()) && (!moonships || done.contains(link)) {
                break;
            }
            assert!(Instant::now() < deadline, "{link}{held} went elsewhere: {done}, {}", app.ask("links"));
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

#[test]
fn a_row_put_away_comes_back_into_the_list_once_its_agent_asks() {
    let ms = Moonship::new();
    let works = r"printf '\033]7501;state=working:app=test-agent\033\\'; read x; printf '\033]7501;state=blocked:kind=question\033\\'; exec cat";
    let agent = open_in(&ms, "orbit", &["sh", "-c", works]);
    let shell = open_in(&ms, "shell", &["sh", "-c", "exec cat"]);
    ms.ok(&["focus", &shell]);
    wait_for_status(&ms, &agent, "working");
    let mut app = AppWindow::open_app(&ms);
    let row = format!("local.{agent}");
    app.describe_until(|d| d.find("agent", &row).is_some());
    // Done while it works: out of sight.
    assert_eq!(ms.ok(&["list", "done", &agent]).trim_end(), r#"{"done":true}"#);
    app.describe_until(|d| d.find("agent", &row).is_none());
    // It asks: back in the list, its mark gone.
    ms.ok(&["write", &agent, "\r"]);
    app.describe_until(|d| d.find("agent", &row).is_some());
    assert_eq!(ms.ok(&["list", "rows"]).trim_end(), r#"{"version":1,"rows":[],"muted":[]}"#);
}

/// A window whose banners are recorded and never shown: on Linux, one that
/// is told of a notification service and in control mode.
#[cfg(target_os = "linux")]
#[test]
fn a_programs_post_says_where_it_came_from_on_its_banner_and_a_press_goes_to_it() {
    let ms = Moonship::new();
    let other = ms.open(&["cat"]);
    ms.ok(&["list", "notify", "tasks", "Nightly tests ran"]);
    let mut app = AppWindow::attend(ms.command(&["app", "--control"]).env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent"));
    let shown = app.describe_until(|d| d.find("button", "bell").is_some());
    // Its first answer, which rings nothing, has come.
    app.click_at(shown.center("button", "bell"));
    app.describe_until(|d| d.find("bell-row", "0").is_some());
    assert_eq!(app.ask("notify-auth granted"), "ok");
    assert_eq!(app.ask("focus out"), "ok");
    // A program in a Terminal names another Terminal for the press.
    let d = ms.dir.display();
    let post = format!(
        "HOME='{d}/home' TMPDIR='{d}' MOONSHIP_RUNTIME_DIR='{d}/run' MOONSHIP_RESTORE='{d}/state/restore' MOONSHIP_SETTINGS='{d}/config/settings' '{d}/moonship' list notify checks 'Sign in to GitHub again' 'Your token expired' '' {other}; exec cat"
    );
    let program = ms.open(&["sh", "-c", &post]);
    let deadline = patience();
    while notifications(&mut app).is_empty() {
        assert!(Instant::now() < deadline, "no banner: {}", ms.ok(&["list", "notifications", "--json"]));
        std::thread::sleep(Duration::from_millis(20));
    }
    let posted = notifications(&mut app);
    assert_eq!(posted.len(), 1, "{posted:?}");
    let (_, terminal, _, title, body) = &posted[0];
    assert_eq!((terminal.as_str(), title.as_str(), body.as_str()), (program.as_str(), format!("From Terminal {program}: Sign in to GitHub again").as_str(), "Your token expired"));
    // A press on it goes to the program's Terminal.
    assert_eq!(app.ask(&format!("notify-click {program}")), "ok");
    wait_for_layout(&ms, |layout| layout.contains(&format!("focus {program}\n")));
}

/// The list is written once a second at most: what changed since goes along
/// when an update has another version take over.
#[test]
fn what_the_list_was_told_just_before_a_handoff_is_there_after_it() {
    let ms = Moonship::new();
    ms.open(&["cat"]);
    for title in ["The first", "The second"] {
        ms.ok(&["list", "notify", "tasks", title]);
    }
    ms.ok(&["handoff"]);
    let told = ms.ok(&["list", "notifications", "--json"]);
    assert!(told.contains("The first") && told.contains("The second"), "{told}");
}

/// A kind of notification not In App (0.31) is not kept at all, so it
/// rings in no way and reaches no phone; a settings file of 0.30, which
/// knows no In App, keeps every kind.
#[test]
fn a_kind_not_in_app_is_not_kept_and_a_settings_file_of_before_keeps_every_kind() {
    let ms = Moonship::new();
    ms.open(&["cat"]);
    // As 0.30 wrote it.
    write_settings(&ms, "ring-checks = system\nring-tasks = system dock\n");
    ms.ok(&["list", "notify", "checks", "Checks failed", "", "", "0", "", "pr-1"]);
    ms.ok(&["list", "notify", "tasks", "Nightly tests ran"]);
    let told = ms.ok(&["list", "notifications", "--json"]);
    assert!(told.contains("Checks failed") && told.contains("Nightly tests ran"), "{told}");
    // Checks not In App: the next is not kept; its ticks stay in the file.
    write_settings(&ms, "ring-checks = unlisted system\nring-tasks = system dock\n");
    // The Core reads the file as it changes.
    std::thread::sleep(Duration::from_millis(800));
    ms.ok(&["list", "notify", "checks", "Checks failed again", "", "", "0", "", "pr-2"]);
    ms.ok(&["list", "notify", "tasks", "Nightly tests ran again"]);
    let told = ms.ok(&["list", "notifications", "--json"]);
    assert!(!told.contains("Checks failed again") && told.contains("Nightly tests ran again"), "{told}");
}

/// A client that does not say which kinds of notification it knows (a
/// window or phone of before 0.31) is told of the kinds before 0.31 alone,
/// and counts them alone: its badge and its list agree. Its Mark All Read
/// leaves what it was not shown unread. One that names the kinds it knows
/// is told all of them.
#[test]
fn a_client_that_names_no_kinds_is_told_and_counts_only_the_kinds_before_0_31() {
    let ms = Moonship::new();
    ms.open(&["cat"]);
    ms.ok(&["list", "notify", "checks", "Checks failed", "", "", "0", "", "pr-1"]);
    ms.ok(&["list", "notify", "renewed", "Codex can work again", "Its week renewed.", "", "0", "", "r-1"]);
    ms.ok(&["list", "notify", "resets", "A banked reset of Codex ends today at 18:00", "3 banked. Use it or it is gone.", "", "0", "", "b-1"]);
    let new = |ms: &Moonship| ms.ok(&["list", "notifications", "kinds", "done,asks,failed,checks,tasks,limit,renewed,resets", "--json"]);
    // As before 0.31 asks: one, counted alone.
    let old = ms.ok(&["list", "notifications", "--json"]);
    assert!(old.contains(r#""unread":1,"#) && old.contains("Checks failed") && !old.contains("can work again") && !old.contains("banked"), "{old}");
    // As 0.31 asks: all three.
    let told = new(&ms);
    assert!(told.contains(r#""unread":3,"#) && told.contains("can work again") && told.contains("banked"), "{told}");
    // Mark All Read of before: the two it was not shown stay unread.
    ms.ok(&["list", "read", "all"]);
    assert!(ms.ok(&["list", "notifications", "--json"]).contains(r#""unread":0,"#));
    assert!(new(&ms).contains(r#""unread":2,"#), "{}", new(&ms));
    ms.ok(&["list", "read", "all", "kinds", "done,asks,failed,checks,tasks,limit,renewed,resets"]);
    assert!(new(&ms).contains(r#""unread":0,"#), "{}", new(&ms));
}

/// What the person marked unread in the bell's list stays unread as other
/// Terminals open, change and close, until they go to its own again.
#[test]
fn a_notification_marked_unread_stays_unread_until_its_terminal_is_looked_at_again() {
    let ms = Moonship::new();
    let (there, elsewhere) = (ms.open(&["cat"]), ms.open(&["cat"]));
    let unread = |wanted: u32| {
        let deadline = patience();
        while !ms.ok(&["list", "notifications", "--json"]).contains(&format!(r#""unread":{wanted},"#)) {
            assert!(Instant::now() < deadline, "not {wanted} unread: {}", ms.ok(&["list", "notifications", "--json"]));
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    ms.ok(&["focus", &there]);
    ms.ok(&["list", "notify", "done", "Claude Code finished", "", "", &there]);
    // Its Terminal was seen: it is read as the next thing happens.
    ms.ok(&["focus", &elsewhere]);
    unread(0);
    ms.ok(&["list", "unread", "1"]);
    let other = ms.open(&["cat"]);
    ms.ok(&["close", &other]);
    std::thread::sleep(Duration::from_millis(300));
    unread(1);
    ms.ok(&["focus", &there]);
    unread(0);
}

#[test]
fn keeper_identity_is_repaired_without_traffic_and_survives_a_second_start() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    let path = ms.dir.join("run/keeper.pid");
    let pid = std::fs::read(&path).unwrap();
    let core = ms.core_pid();
    ms.ok(&["keeper"]);
    std::thread::sleep(Duration::from_millis(250));
    assert_eq!(std::fs::read(&path).unwrap(), pid);
    for damage in [None, Some("bad")] {
        if let Some(bytes) = damage {
            std::fs::write(&path, bytes).unwrap();
        } else {
            std::fs::remove_file(&path).unwrap();
        }
        assert!(comes(|| std::fs::read(&path).ok().as_ref() == Some(&pid)), "{:?}", std::fs::read(&path));
    }
    assert_eq!(ms.core_pid(), core);
    ms.ok(&["read", &id]);
}

#[test]
fn keeper_identity_can_return_after_the_window_reconnect_budget() {
    let ms = Moonship::new();
    let first = ms.open(&["cat"]);
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("pane", &first).is_some());
    let path = ms.dir.join("run/keeper.pid");
    let pid = std::fs::read(&path).unwrap();
    // Prevent even the live Keeper from repairing the file during reconnect.
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    ms.crash_core();
    std::thread::sleep(Duration::from_secs(3));
    let early = app.ask("describe");
    assert!(early.contains("Moonship lost touch with its background program on this"));
    assert!(!early.contains("If this stays"));
    let failed = ms.run(&["bridge", "serve"]);
    assert!(!failed.status.success());
    assert!(failed.stdout.starts_with(b"MOONKP01"));
    std::thread::sleep(Duration::from_secs(8));
    assert!(app.ask("describe").contains("If this stays"));
    std::fs::remove_dir(&path).unwrap();
    std::fs::write(&path, pid).unwrap();
    let next = ms.open(&["cat"]);
    app.describe_until(|d| d.find("tab", &next).is_some());
    assert!(!app.ask("describe").contains("Moonship lost touch"));
}

#[test]
fn keeper_identity_in_a_replaced_runtime_is_left_alone_even_on_shutdown() {
    let ms = Moonship::new();
    ms.open(&["cat"]);
    let run = ms.dir.join("run");
    let path = run.join("keeper.pid");
    let pid = std::fs::read_to_string(&path).unwrap();
    // Another Keeper holds the one that is there now. One that nobody holds the
    // first one takes, and has its place again.
    let lock = std::fs::File::create(run.join("next.lock")).unwrap();
    lock.try_lock().unwrap();
    std::fs::rename(run.join("next.lock"), run.join("core.lock")).unwrap();
    std::fs::write(&path, "replacement").unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "replacement");
    ms.ok(&["shutdown"]);
    let deadline = patience();
    while still_running(pid.trim()) {
        assert!(Instant::now() < deadline, "old Keeper still running");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "replacement");
}

#[path = "e2e/comes_back.rs"]
mod comes_back;
#[path = "e2e/every_step.rs"]
mod every_step;
#[path = "e2e/goes_down.rs"]
mod ends_as_a_mac_does;
#[path = "e2e/tells_nobody.rs"]
mod tells_nobody;

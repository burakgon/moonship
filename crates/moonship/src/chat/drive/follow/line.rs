//! The line to Moonship's mod in a Claude Code that goes on in its Terminal
//! (`extensions/claude`): one JSON object a line both ways.
//!
//! A mod can hold a program open and nothing else that outlives an event, so
//! it holds one of Moonship's (`moonship hook claude-line`, [`run`]), which
//! listens at a socket in Moonship's private folder and passes on what is
//! said there. It wakes for nothing else, and ends with the mod. The reader
//! of the Terminal's conversation comes to the one below its own Claude Code
//! ([`Line`]) while somebody has the chat open; without one Claude Code is
//! asked with its keys.
use super::kept::Kept;
use super::served;
use super::*;
use crate::chat::host;
use crate::chat::js::now_ms;
use crate::sys;
use crate::sys::Waits as _;
use std::io::Write;
use std::os::fd::{AsFd, AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::path::Path;

/// The most heard of a line that has no end yet.
const MOST: usize = 8 << 20;
/// How often a reader looks for a mod that is not there yet: one begins as
/// its Claude Code does, and has the first message to tell; and for how long
/// after that started it looks that often.
const AGAIN: Duration = Duration::from_secs(1);
const SOON: Duration = Duration::from_millis(50);
const BEGINS: Duration = Duration::from_secs(10);
/// How long the program waits for a reader to take a line in.
const TAKES: Duration = Duration::from_secs(1);

/// Where the programs of the mods listen, each by the number of its process.
pub(super) fn folder() -> PathBuf {
    crate::runtime::Runtime::locate().dir.join("claude")
}

pub(super) fn sockets(folder: &Path) -> impl Iterator<Item = (sys::Pid, PathBuf)> {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|file| file.path());
    files.filter_map(|path| Some((path.file_stem()?.to_str()?.parse().ok()?, path)))
}

/// What came of whole lines, and the beginning of the next.
#[derive(Debug, Default)]
pub(super) struct Lines(Vec<u8>);

impl Lines {
    /// What `from` has now, as the lines that are whole, each with its end;
    /// none once nothing more comes.
    pub(super) fn read(&mut self, from: &mut impl Read) -> Option<Vec<Vec<u8>>> {
        let mut piece = [0u8; 64 << 10];
        match from.read(&mut piece) {
            Ok(0) => return None,
            Ok(n) => self.0.extend_from_slice(&piece[..n]),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::Interrupted | std::io::ErrorKind::WouldBlock) => {}
            Err(_) => return None,
        }
        let mut lines = Vec::new();
        while let Some(end) = self.0.iter().position(|byte| *byte == b'\n') {
            lines.push(self.0.drain(..=end).collect());
        }
        (self.0.len() <= MOST).then_some(lines)
    }
}

/// `moonship hook claude-line`, held open by the mod: over as its input ends.
pub fn run() {
    let Ok(terminal) = std::env::var("MOONSHIP_TERMINAL") else { return };
    let folder = folder();
    sweep(&folder);
    let path = folder.join(format!("{}.sock", std::process::id()));
    let _ = pass(&path, &terminal);
    let _ = std::fs::remove_file(path);
}

/// The sockets of programs that were killed go: each left its own behind.
fn sweep(folder: &Path) {
    for (_, path) in sockets(folder).filter(|(pid, _)| sys::process(*pid).is_none()) {
        let _ = std::fs::remove_file(path);
    }
}

fn pass(path: &Path, terminal: &str) -> Option<()> {
    let mut mods = std::fs::File::from(std::io::stdin().as_fd().try_clone_to_owned().ok()?);
    let listener = host::listen(path, false).ok()?;
    let (mut said, mut asked) = (Lines::default(), Lines::default());
    let mut reader: Option<UnixStream> = None;
    let mut kept = Kept::default();
    let mut forms = served::Forms::default();
    loop {
        let input = |fd: RawFd| sys::PollFd { fd, events: sys::POLLIN, revents: 0 };
        let mut fds = vec![input(mods.as_raw_fd()), input(listener.as_raw_fd())];
        let askers = fds.len();
        fds.extend(forms.fds().map(input));
        let read = fds.len();
        fds.extend(reader.iter().map(|reader| input(reader.as_raw_fd())));
        sys::poll(&mut fds, Duration::from_secs(3600)).ok()?;
        if fds[0].revents != 0 {
            for line in said.read(&mut mods)? {
                kept.takes(&line);
                reader = reader.filter(|mut reader| reader.write_all(&line).is_ok());
            }
        }
        for said in forms.hear(fds[askers..read].iter().filter(|fd| fd.revents != 0).map(|fd| fd.fd)) {
            reader = reader.filter(|mut reader| reader.write_all(said.as_bytes()).is_ok());
        }
        if fds.get(read).is_some_and(|fd| fd.revents != 0)
            && let Some(mut stream) = reader.take()
            && let Some(lines) = asked.read(&mut stream)
        {
            for line in lines.into_iter().filter(|line| !forms.takes(line)) {
                std::io::stdout().write_all(&line).ok()?;
            }
            reader = Some(stream);
        }
        // Nobody reads, or another does from now on: Claude Code asks there.
        if reader.is_none() {
            forms.let_go();
        }
        let came = (fds[1].revents != 0).then(|| listener.accept().ok()).flatten();
        let Some((mut stream, pid)) = came.and_then(|(stream, _)| sys::peer_pid(stream.as_raw_fd()).map(|pid| (stream, pid as sys::Pid))) else { continue };
        // A Mac gives it 8 KB: with more neither end waits for the other.
        let _ = sys::socket_buffers(stream.as_raw_fd());
        if served::asks(pid) && sys::parent(std::process::id() as sys::Pid).is_some_and(|code| below(pid, code)) {
            forms.comes(pid, stream);
        } else if reads(pid, terminal)
            && stream.set_nonblocking(false).is_ok()
            && stream.writes_within(Some(TAKES)).is_ok()
            && stream.write_all(&kept.all()).is_ok()
        {
            // The one of before gave way.
            forms.let_go();
            (reader, asked) = (Some(stream), Lines::default());
        }
    }
}

/// Whether process `pid` is Moonship's own reader of Terminal `terminal`:
/// it alone knows a person from a program that asks.
fn reads(pid: sys::Pid, terminal: &str) -> bool {
    host::moonship(pid) && sys::arguments(pid).get(1..).is_some_and(|said| said == ["chat", "follow", terminal])
}

/// What the mod says.
#[derive(Debug, PartialEq)]
pub(super) enum Said {
    /// It is there, and what it can do; the model that is asked, as it began.
    Here(Option<String>),
    /// The mode Claude Code is in, as it says itself, from now on.
    Mode(String),
    /// How full the context is, as Claude Code measured it.
    Context(J),
    /// The model is asked, and what it writes from here on answers that
    /// request: by what it is known, when it began, and which model it is,
    /// thinking how hard.
    Begins { at: String, began: f64, model: Option<String>, effort: Option<String> },
    /// The next pieces of the answer to a request: as the mod tells them
    /// (`register.js`).
    Flow(String, Vec<J>),
    /// What Claude Code proposes in its empty prompt to say next.
    Proposes(String),
    /// The person typed this to begin a turn, with what is pasted beside the
    /// words, and when; or it began none.
    Typed { words: String, files: Vec<J>, at: Option<f64> },
    Untyped(String),
    /// Claude asks the person something, all of it at once; or that is over,
    /// and how.
    Question(J),
    Over(J),
    /// A dialog that asks the person for leave comes to stand there, and what
    /// for.
    Asks(J),
    /// How its MCP servers stand, each with its name and state.
    Servers(J),
    /// The compaction it was asked for came to nothing, and why.
    Uncompacted(String),
    /// A server asks the person something ([`super::served`]); or nobody waits
    /// for the answer any more.
    Form(String, Option<J>),
    /// What was asked with this number is done, or why not.
    Answer(u64, Result<J, String>),
    /// The line is gone, and what was asked over it is not answered.
    Gone,
}

/// The reader's end.
#[derive(Debug)]
pub(super) struct Line {
    /// The Claude Code whose mod it is.
    pid: sys::Pid,
    stream: Option<UnixStream>,
    heard: Lines,
    /// What came in while an answer was waited for.
    kept: Vec<Said>,
    /// What the mod said it can do.
    can: Vec<String>,
    count: u64,
    /// When it is looked for next, where it is not there, and until when it
    /// may just begin.
    again: Option<Instant>,
    begins: Instant,
}

impl Line {
    /// To the mod in the Claude Code of process `pid`.
    pub(super) fn new(pid: sys::Pid) -> Line {
        let runs = |process: sys::Process| Duration::from_micros((now_ms() * 1000.0) as u64).saturating_sub(Duration::from_micros(process.started));
        let left = BEGINS.saturating_sub(sys::process(pid).map_or(BEGINS, runs));
        Line { pid, stream: None, heard: Lines::default(), kept: Vec::new(), can: Vec::new(), count: 0, again: None, begins: Instant::now() + left }
    }

    /// When it is looked for, where that is soon.
    pub(super) fn wake(&self) -> Option<Instant> {
        self.again.filter(|at| self.stream.is_none() && *at < self.begins)
    }

    /// Whether the mod is there and does `what`.
    pub(super) fn can(&self, what: &str) -> bool {
        self.stream.is_some() && self.can.iter().any(|can| can == what)
    }

    /// Whether it does `what`, or did not say yet what it does.
    pub(super) fn may(&self, what: &str) -> bool {
        self.can(what) || self.stream.is_some() && self.can.is_empty()
    }

    pub(super) fn fd(&self) -> Option<RawFd> {
        self.stream.as_ref().map(AsRawFd::as_raw_fd)
    }

    /// Comes to it, where it is not there yet: it may begin later, or be
    /// begun anew.
    pub(super) fn come(&mut self, now: Instant) {
        if self.stream.is_some() || self.again.is_some_and(|at| now < at) {
            return;
        }
        self.again = Some(now + if now < self.begins { SOON } else { AGAIN });
        self.heard = Lines::default();
        self.stream = sockets(&folder()).filter(|(pid, _)| below(*pid, self.pid)).find_map(|(pid, path)| {
            let stream = UnixStream::connect(path).ok()?;
            // Moonship's own program, and no other in its place.
            let its = sys::peer_pid(stream.as_raw_fd()).is_some_and(|peer| peer as sys::Pid == pid && host::moonship(pid));
            let _ = sys::socket_buffers(stream.as_raw_fd());
            (its && stream.writes_within(Some(TAKES)).and_then(|()| stream.set_nonblocking(true)).is_ok()).then_some(stream)
        });
    }

    /// What came in.
    pub(super) fn hear(&mut self) -> Vec<Said> {
        let mut said = std::mem::take(&mut self.kept);
        said.extend(self.read());
        said
    }

    /// What became of what was asked with number `n`, waited for no longer
    /// than `most`; what else is said meanwhile is heard after it.
    pub(super) fn answer_to(&mut self, n: u64, most: Duration) -> Option<Result<J, String>> {
        let until = Instant::now() + most;
        loop {
            let mut answer = None;
            for said in self.read() {
                match said {
                    Said::Answer(of, its) if of == n => answer = Some(its),
                    other => self.kept.push(other),
                }
            }
            if answer.is_some() {
                return answer;
            }
            let left = until.saturating_duration_since(Instant::now());
            let mut fds = [sys::PollFd { fd: self.fd()?, events: sys::POLLIN, revents: 0 }];
            if left.is_zero() || sys::poll(&mut fds, left).is_err() {
                return None;
            }
        }
    }

    fn read(&mut self) -> Vec<Said> {
        let Some(stream) = &mut self.stream else { return Vec::new() };
        let Some(lines) = self.heard.read(stream) else {
            self.stream = None;
            self.can.clear();
            return vec![Said::Gone];
        };
        let mut all = Vec::new();
        for line in lines {
            let Some(said) = std::str::from_utf8(&line).ok().and_then(J::parse_agent) else { continue };
            if said.get("can").is_some() {
                self.can = said.arr("can").iter().filter_map(J::as_str).map(str::to_owned).collect();
                all.push(Said::Here(said.str("model").map(str::to_owned)));
                all.extend(said.str("mode").map(|mode| Said::Mode(mode.to_owned())));
            } else if let Some(n) = said.num("n") {
                let answer = said.str("error").map_or_else(|| Ok(said.get("ok").cloned().unwrap_or_default()), |why| Err(why.to_owned()));
                all.push(Said::Answer(n as u64, answer));
            } else if let Some(context) = said.get("context") {
                all.push(Said::Context(context.clone()));
            } else if let Some(mode) = said.str("mode") {
                all.push(Said::Mode(mode.to_owned()));
            } else if let (Some(at), Some(began)) = (said.str("begins"), said.num("began")) {
                let word = |name: &str| said.str(name).map(str::to_owned);
                all.push(Said::Begins { at: at.to_owned(), began, model: word("model"), effort: word("effort") });
            } else if let Some(at) = said.str("flow") {
                all.push(Said::Flow(at.to_owned(), said.arr("pieces").to_vec()));
            } else if let Some(words) = said.str("proposes") {
                all.push(Said::Proposes(words.to_owned()));
            } else if let Some(words) = said.str("typed").or_else(|| said.get("typed-with").and(said.str("words"))) {
                all.push(Said::Typed { words: words.to_owned(), files: said.arr("typed-with").to_vec(), at: said.num("at") });
            } else if let Some(words) = said.str("untyped") {
                all.push(Said::Untyped(words.to_owned()));
            } else if said.str("question").is_some() {
                all.push(Said::Question(said));
            } else if said.str("over").is_some() {
                all.push(Said::Over(said));
            } else if let Some(servers) = said.get("servers") {
                all.push(Said::Servers(servers.clone()));
            } else if let Some(why) = said.str("uncompacted") {
                all.push(Said::Uncompacted(why.to_owned()));
            } else if let Some(form) = said.str("form") {
                all.push(Said::Form(form.to_owned(), said.get("request").cloned()));
            } else if said.str("asks").is_some() {
                all.push(Said::Asks(said));
            }
        }
        all
    }

    /// Asks the mod to do `what`, within `most` or not at all: the number its
    /// answer has. None where it is not there.
    pub(super) fn ask(&mut self, what: J, most: Duration) -> Option<u64> {
        self.count += 1;
        let line = what.with("n", self.count).with("until", now_ms() + most.as_millis() as f64);
        self.puts(&line).then_some(self.count)
    }

    /// Tells the program that holds the line something of its own, which it
    /// answers with nothing: one of before gives it on to the mod, which knows
    /// no such thing.
    pub(super) fn tells(&mut self, what: &J) -> bool {
        self.puts(what)
    }

    /// Writes `what` as a line, all of it: an answer has with it what was asked,
    /// and a draft may be long. One that is not taken in ends this stream, which
    /// is heard as any end of it and followed by another: with half a line on
    /// it, whatever came next would not be understood either.
    fn puts(&mut self, what: &J) -> bool {
        let Some(mut stream) = self.stream.as_ref() else { return false };
        let went = stream.set_nonblocking(false).and_then(|()| stream.write_all(format!("{}\n", what.text()).as_bytes())).and_then(|()| stream.set_nonblocking(true));
        if went.is_err() {
            let _ = stream.shutdown(std::net::Shutdown::Both);
            let _ = stream.set_nonblocking(true);
        }
        went.is_ok()
    }
}

/// Whether process `pid` was begun by the Claude Code of process `top`, or by
/// one it began: but not by another Claude Code below it, as an agent starts
/// one, whose mod is that one's own.
pub(super) fn below(pid: sys::Pid, top: sys::Pid) -> bool {
    let up = std::iter::successors(sys::parent(pid), |pid| sys::parent(*pid).filter(|up| *up > 1)).take(8);
    up.take_while(|up| *up == top || crate::claude::session(*up).is_none()).any(|up| up == top)
}

/// Most of them of the mod's own text, in a stand-in for Claude Code
/// (`tests/chat/claude-mod.mjs`) that node runs.
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

    /// What it can do, as it says that.
    const CAN: &str = r#"["show","compact","context","prompt","type","answer","asks","plan","stop","abort","hold"]"#;

    struct Code {
        child: Child,
        to: ChildStdin,
        from: BufReader<ChildStdout>,
        asked: u64,
    }

    impl Drop for Code {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    impl Code {
        /// None where this computer has no node: nothing here tries the mod
        /// then.
        fn begin(moonship: Option<&str>) -> Option<Code> {
            if !Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|status| status.success()) {
                eprintln!("skipped: node is not here to run the mod");
                return None;
            }
            const HERE: &str = env!("CARGO_MANIFEST_DIR");
            let mut command = Command::new("node");
            command.args([format!("{HERE}/tests/chat/claude-mod.mjs"), format!("{HERE}/extensions/claude")]).env_remove("MOONSHIP_EXE");
            command.envs(moonship.map(|exe| ("MOONSHIP_EXE", exe))).stdin(Stdio::piped()).stdout(Stdio::piped());
            let mut child = command.spawn().unwrap();
            let (to, from) = (child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()));
            Some(Code { child, to, from, asked: 0 })
        }

        /// One the mod's line was opened in, and what it can do was said.
        fn with_line() -> Option<Code> {
            let mut code = Code::begin(Some("/opt/moonship"))?;
            code.does(r#"{"does":"start"}"#);
            assert_eq!([code.next(), code.next()].map(|said| said.text()), [r#"{"started":true}"#, r#"{"opens":["/opt/moonship","hook","claude-line"]}"#]);
            let mut here = code.said();
            assert_eq!(here.remove("can").map(|can| can.text()).as_deref(), Some(CAN));
            assert_eq!(here.text(), r#"{"model":"claude-opus-5-6","mode":"default"}"#);
            Some(code)
        }

        fn does(&mut self, what: &str) {
            self.to.write_all(format!("{what}\n").as_bytes()).unwrap();
        }

        fn is(&mut self, what: &str) {
            self.does(&format!(r#"{{"does":"is",{what}}}"#));
            assert_eq!(self.next().text(), r#"{"did":"is"}"#);
        }

        fn next(&mut self) -> J {
            let mut line = String::new();
            assert!(self.from.read_line(&mut line).unwrap() > 0, "it ended");
            J::parse(&line).unwrap()
        }

        /// What it says over the line next, as one whole line.
        fn said(&mut self) -> J {
            let next = self.next();
            assert!(next.flag("whole"), "{}", next.text());
            next.get("said").cloned().unwrap()
        }

        /// What it says of a message that was typed right now, without when.
        fn typed(&mut self) -> J {
            let mut said = self.said();
            assert!(said.remove("at").and_then(|at| at.as_num()).is_some_and(|at| (at - now_ms()).abs() < 10_000.0), "{}", said.text());
            said
        }

        /// Asks it for `what` as a reader does, within `most` from now.
        fn asks(&mut self, what: &str, most: f64) {
            self.asked += 1;
            let ask = J::parse(what).unwrap().with("n", self.asked).with("until", now_ms() + most);
            // It comes in pieces that end anywhere.
            let text = format!("{}\n", ask.text());
            let (one, two) = text.split_at(text.len() / 2);
            for piece in [one, two] {
                let does = J::obj().with("does", "line").with("text", piece);
                self.does(&does.text());
            }
        }

        fn answer(&mut self) -> Result<J, String> {
            let said = self.said();
            assert_eq!(said.num("n"), Some(self.asked as f64), "{}", said.text());
            said.str("error").map_or_else(|| Ok(said.get("ok").cloned().unwrap()), |why| Err(why.to_owned()))
        }
    }

    #[test]
    fn what_is_asked_goes_whole_however_long_it_is_or_ends_the_line() {
        let line = |stream: UnixStream| {
            stream.writes_within(Some(TAKES)).and_then(|()| stream.set_nonblocking(true)).unwrap();
            Line { stream: Some(stream), can: vec!["type".into()], ..Line::new(1) }
        };
        let long = J::obj().with("words", "a word ".repeat(100_000));
        let (ours, mut theirs) = UnixStream::pair().unwrap();
        let hears = std::thread::spawn(move || {
            let (mut heard, mut all) = (Lines::default(), Vec::new());
            while all.len() < 2 {
                all.extend(heard.read(&mut theirs).unwrap());
            }
            all.iter().map(|line| J::parse(std::str::from_utf8(line).unwrap()).unwrap()).map(|said| (said.num("n"), said.str("words").map(str::len))).collect::<Vec<_>>()
        });
        let mut whole = line(ours);
        assert_eq!((whole.ask(long.clone(), AGAIN), whole.ask(J::obj(), AGAIN)), (Some(1), Some(2)));
        assert_eq!(hears.join().unwrap(), [(Some(1.0), Some(700_000)), (Some(2.0), None)]);
        // Nobody takes it in: the line is gone, and says so.
        let (ours, theirs) = UnixStream::pair().unwrap();
        let mut stuck = line(ours);
        assert!(stuck.ask(long, AGAIN).is_none() && stuck.can("type"));
        assert_eq!(stuck.hear(), [Said::Gone]);
        assert!(!stuck.can("type") && stuck.fd().is_none() && !stuck.tells(&J::obj()));
        drop(theirs);
    }

    #[test]
    fn a_socket_goes_once_its_program_is_gone_and_only_a_program_below_claude_code_is_its_own() {
        let folder = std::env::temp_dir().join(format!("ms-lines-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut ended = Command::new("true").spawn().unwrap();
        ended.wait().unwrap();
        let me = std::process::id();
        for name in [format!("{me}.sock"), format!("{}.sock", ended.id()), "notes.txt".into()] {
            std::fs::write(folder.join(name), "").unwrap();
        }
        sweep(&folder);
        assert_eq!(sockets(&folder).collect::<Vec<_>>(), [(me as sys::Pid, folder.join(format!("{me}.sock")))]);
        assert!(folder.join("notes.txt").exists());
        std::fs::remove_dir_all(folder).unwrap();
        // Begun by it, or by one it began.
        let mut child = Command::new("sh").args(["-c", "sleep 600 & echo $!; wait"]).stdout(Stdio::piped()).spawn().unwrap();
        let mut said = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut said).unwrap();
        let (of_it, me) = (said.trim().parse().unwrap(), me as sys::Pid);
        assert!(below(child.id() as sys::Pid, me) && below(of_it, me) && !below(me, me) && !below(me, of_it));
        sys::signal_process(of_it, sys::SIGTERM).unwrap();
        child.wait().unwrap();
    }

    /// A deletion Claude Code cannot check is refused with Moonship's words
    /// where it has some, and only where nobody is asked before a command:
    /// what anything of the person's asks about stays a question.
    #[test]
    fn the_mod_refuses_a_deletion_nobody_can_check_as_moonship_says() {
        let Some(mut code) = Code::with_line() else { return };
        const REASON: &str = "Dangerous rm operation detected: '/home/lab'\n\nThis command would remove a critical system directory.";
        let ask = |more: &str| format!(r#"{{"decision":"ask","reason":{}{more}}}"#, J::from(REASON).text());
        let checks = |code: &mut Code, tool: &str, beneath: &str| code.does(&format!(r#"{{"does":"check","tool":"{tool}","input":{{"command":"rm -rf ~"}},"beneath":{beneath}}}"#));
        code.is(r#""prints":"It was refused.\n""#);
        for mode in ["bypassPermissions", "auto"] {
            code.is(&format!(r#""mode":"{mode}""#));
            checks(&mut code, "Bash", &ask(""));
            let runs = code.next();
            assert_eq!(runs.arr("runs").iter().filter_map(J::as_str).collect::<Vec<_>>(), ["/opt/moonship", "hook", "unchecked", mode, REASON]);
            assert_eq!(code.next().text(), r#"{"checked":{"decision":"deny","reason":"It was refused."}}"#);
        }
        // A rule, a hook or a mod of the person's, another reason, one that
        // may run, and another tool: nobody is asked for a word.
        for (tool, beneath) in [
            ("Bash", ask(r#","rule":"Bash(rm *)""#)),
            ("Bash", ask(r#","hook":"PreToolUse""#)),
            ("Bash", ask(r#","plugin":"theirs""#)),
            ("Bash", r#"{"decision":"ask","reason":"This command requires approval"}"#.into()),
            ("Bash", r#"{"decision":"ask"}"#.into()),
            ("Bash", r#"{"decision":"allow"}"#.into()),
            ("WebFetch", ask("")),
        ] {
            checks(&mut code, tool, &beneath);
            assert_eq!(code.next().text(), format!(r#"{{"checked":{beneath}}}"#));
        }
        for mode in ["default", "acceptEdits", "plan"] {
            code.is(&format!(r#""mode":"{mode}""#));
            checks(&mut code, "Bash", &ask(""));
            assert_eq!(code.next().text(), format!(r#"{{"checked":{}}}"#, ask("")));
        }
        // The settings say nothing, or Moonship does not answer.
        code.is(r#""mode":"auto","prints":"""#);
        checks(&mut code, "Bash", &ask(""));
        code.next();
        assert_eq!(code.next().text(), format!(r#"{{"checked":{}}}"#, ask("")));
        code.is(r#""prints":"It was refused.","keeps":200"#);
        checks(&mut code, "Bash", &ask(""));
        code.next();
        assert_eq!(code.next().text(), format!(r#"{{"checked":{}}}"#, ask("")));
    }

    #[test]
    fn the_mod_opens_a_conversation_or_a_new_one_and_compacts_without_a_key() {
        let Some(mut code) = Code::with_line() else { return };
        code.asks(r#"{"do":"show","id":"two"}"#, 9000.);
        assert_eq!(code.next().text(), r#"{"loads":{"id":"two"}}"#);
        assert_eq!(code.answer().unwrap().str("id"), Some("two"));
        code.asks(r#"{"do":"show"}"#, 9000.);
        assert_eq!(code.next().text(), r#"{"loads":{"messages":[]}}"#);
        code.answer().unwrap();
        code.asks(r#"{"do":"compact","words":"the tests"}"#, 9000.);
        assert_eq!(code.next().text(), r#"{"compacts":{"instructions":"the tests"}}"#);
        code.answer().unwrap();
        // One that takes its time is told as it began; that it failed is
        // told once it did, and no fault of the mod's.
        code.is(r#""heavy":6000"#);
        code.asks(r#"{"do":"compact"}"#, 9000.);
        let began = Instant::now();
        assert_eq!(code.next().text(), r#"{"compacts":{}}"#);
        code.answer().unwrap();
        assert!(began.elapsed() < Duration::from_millis(5500), "{:?}", began.elapsed());
        std::thread::sleep(Duration::from_millis(6200).saturating_sub(began.elapsed()));
        assert_eq!(code.said().text(), r#"{"uncompacted":"the summary failed"}"#);
        code.asks(r#"{"do":"nothing it knows"}"#, 9000.);
        assert_eq!(code.answer().unwrap_err(), "unknown");
    }

    #[test]
    fn the_mod_waits_a_moment_for_a_turn_to_end_and_says_what_stands_in_the_way() {
        let Some(mut code) = Code::with_line() else { return };
        // The prompt is back before the turn is over.
        code.is(r#""turn":150"#);
        code.asks(r#"{"do":"show","id":"two"}"#, 9000.);
        assert_eq!(code.next().text(), r#"{"loads":{"id":"two"}}"#);
        code.answer().unwrap();
        code.is(r#""turn":60000"#);
        code.asks(r#"{"do":"show","id":"three"}"#, 150.);
        assert!(code.answer().unwrap_err().contains("turn is running"));
        code.is(r#""turn":0,"dialog":true"#);
        code.asks(r#"{"do":"show","id":"three"}"#, 9000.);
        assert!(code.answer().unwrap_err().contains("a dialog"));
        // Heard of only now: nobody waits for it any more.
        code.is(r#""dialog":false"#);
        code.asks(r#"{"do":"show","id":"three"}"#, -1.);
        assert_eq!(code.answer().unwrap_err(), "late");
        code.is(r#""skip":"not today""#);
        code.asks(r#"{"do":"compact"}"#, 9000.);
        assert_eq!(code.answer().unwrap().str("skip"), Some("not today"));
    }

    #[test]
    fn the_mod_tells_what_stands_in_the_prompt_lets_it_go_and_says_what_is_proposed() {
        let Some(mut code) = Code::with_line() else { return };
        code.is(r#""prompt":"Mend the tests\n""#);
        code.asks(r#"{"do":"prompt"}"#, 9000.);
        assert_eq!(code.answer().unwrap().str("text"), Some("Mend the tests\n"));
        // Other words than those: they stay.
        code.asks(r#"{"do":"prompt","takes":"Mend"}"#, 9000.);
        assert_eq!(code.answer().unwrap().str("text"), Some("Mend the tests\n"));
        // A dialog has the keys.
        code.is(r#""dialog":true"#);
        code.asks(r#"{"do":"prompt","takes":"Mend the tests"}"#, 9000.);
        assert_eq!(code.answer().unwrap().str("text"), Some("Mend the tests\n"));
        // Nothing is proposed where words stand.
        code.does(r#"{"does":"suggest","text":"commit it"}"#);
        assert_eq!(code.next().text(), r#"{"shown":{"isShown":false}}"#);
        code.is(r#""dialog":false"#);
        code.asks(r#"{"do":"prompt","takes":"Mend the tests"}"#, 9000.);
        assert_eq!(code.answer().unwrap().str("text"), Some(""));
        code.does(r#"{"does":"suggest","text":"commit it"}"#);
        assert_eq!(code.said().text(), r#"{"proposes":"commit it"}"#);
        assert_eq!(code.next().text(), r#"{"shown":{"isShown":true}}"#);
    }

    /// Words for the prompt stand there whole, or what stood there still does.
    #[test]
    fn the_mod_writes_a_message_into_the_prompt_over_what_it_was_told_of_alone() {
        let Some(mut code) = Code::with_line() else { return };
        let stands = |code: &mut Code, words: &str| {
            code.asks(r#"{"do":"prompt"}"#, 9000.);
            assert_eq!(code.answer().unwrap().str("text"), Some(words));
        };
        const LONG: &str = r##"# The plan\n\n1. Read “a.rs”\n\t2. Mend it"##;
        let writes = |words: &str, was: &str| format!(r#"{{"do":"type","words":"{words}","was":"{was}"}}"#);
        code.asks(&writes(LONG, ""), 9000.);
        assert_eq!(code.answer().unwrap().text(), r#"{"typed":true}"#);
        stands(&mut code, "# The plan\n\n1. Read “a.rs”\n\t2. Mend it");
        // Other words stand there than the chat knows of.
        code.is(r#""prompt":"half a thought""#);
        for was in ["", "half a"] {
            code.asks(&writes("Go on", was), 9000.);
            assert_eq!(code.answer().unwrap().text(), r#"{"text":"half a thought"}"#);
        }
        // Nobody waits for it any more, and the words may have been typed.
        code.asks(&writes("Go on", "half a thought"), -1.);
        assert_eq!(code.answer().unwrap().text(), r#"{"text":"half a thought"}"#);
        // It takes only part of them.
        code.is(r#""room":15"#);
        code.asks(&writes("More words than it has room for", "half a thought"), 9000.);
        assert_eq!(code.answer().unwrap().text(), r#"{"text":"half a thought"}"#);
        stands(&mut code, "half a thought");
        // A dialog is in front.
        code.is(r#""room":100,"dialog":true"#);
        code.asks(&writes("Go on", "half a thought"), 9000.);
        assert_eq!(code.answer().unwrap().text(), r#"{"text":"half a thought"}"#);
        code.is(r#""dialog":false"#);
        code.asks(&writes("Go on", "half a thought"), 9000.);
        assert_eq!(code.answer().unwrap().text(), r#"{"typed":true}"#);
        stands(&mut code, "Go on");
    }

    /// What goes on in the background ends one by one, by Claude's name for
    /// it, and the turn of the conversation itself where no key is heard.
    #[test]
    fn the_mod_ends_one_thing_in_the_background_or_the_turn_that_runs() {
        let Some(mut code) = Code::with_line() else { return };
        code.is(r#""behind":["a1b2","b3c4"]"#);
        code.asks(r#"{"do":"stop","task":"a1b2"}"#, 9000.);
        assert_eq!(code.next().text(), r#"{"stops":"a1b2"}"#);
        assert!(code.answer().is_ok());
        // It ended by itself meanwhile, or somebody forbids it.
        code.asks(r#"{"do":"stop","task":"a1b2"}"#, 9000.);
        assert_eq!(code.answer().unwrap_err(), "No task found with ID: a1b2");
        code.is(r#""forbids":"not here""#);
        code.asks(r#"{"do":"stop","task":"b3c4"}"#, 9000.);
        assert_eq!(code.answer().unwrap_err(), "not here");
        for turn in [r#""turnId":"t1""#, r#""turnId":"t2","agentId":"a1b2""#] {
            code.does(&format!(r#"{{"does":"step",{turn},"index":0,"model":"claude-opus-5-6","chunks":[]}}"#));
            while code.next().get("stepped").is_none() {}
        }
        code.asks(r#"{"do":"abort"}"#, 9000.);
        let aborts = loop {
            if let Some(aborts) = code.next().get("aborts") {
                break aborts.text();
            }
        };
        assert_eq!(aborts, r#"{"turnId":"t1"}"#);
        assert!(code.answer().is_ok());
    }

    #[test]
    fn the_mod_tells_how_full_the_context_is_and_what_fills_it() {
        let Some(mut code) = Code::with_line() else { return };
        code.does(r#"{"does":"measure"}"#);
        // Nothing was answered yet.
        assert_eq!(code.said().text(), r#"{"context":{"window":200000}}"#);
        assert_eq!(code.next().text(), r#"{"did":"measure"}"#);
        code.is(r#""tokens":41000"#);
        code.asks(r#"{"do":"context"}"#, 9000.);
        assert_eq!(code.answer().unwrap().text(), r#"{"tokens":41000,"window":200000}"#);
        code.asks(r#"{"do":"context","whole":true}"#, 9000.);
        let whole = code.answer().unwrap();
        let told = crate::chat::drive::claude::context(whole.get("breakdown").unwrap(), "/home/lab", None);
        assert_eq!((told.num("used"), told.num("of"), told.num("compacts"), told.str("model")), (Some(50000.), Some(200000.), Some(167000.), Some("claude-opus-5-6")));
        assert_eq!((told.arr("kinds").len(), told.arr("files").len()), (2, 1));
        assert_eq!((told.num("size"), told.arr("sizes").len()), (Some(200000.), 4));
        assert!(whole.get("breakdown").unwrap().get("gridRows").is_none());
    }

    #[test]
    fn a_message_typed_to_begin_a_turn_is_told_and_waits_until_its_files_are_kept_and_goes_all_the_same() {
        let Some(mut code) = Code::with_line() else { return };
        const KEEPS: &str = r#"{"runs":["/opt/moonship","chat","keep","claude","one"],"most":6000}"#;
        code.does(r#"{"does":"send","text":"typed","origin":{"kind":"composer"}}"#);
        assert_eq!(code.typed().text(), r#"{"typed":"typed"}"#);
        assert_eq!([code.next(), code.next()].map(|said| said.text()), [KEEPS, r#"{"sent":"typed"}"#]);
        // One that something of the person's keeps back is not said after all.
        code.is(r#""keeps":120,"drops":true"#);
        code.does(r#"{"does":"send","text":"it never ends","origin":{"kind":"composer"}}"#);
        assert_eq!(code.typed().text(), r#"{"typed":"it never ends"}"#);
        assert_eq!([code.next(), code.next()].map(|said| said.text()), [KEEPS, r#"{"sent":"it never ends"}"#]);
        assert_eq!(code.said().text(), r#"{"untyped":"it never ends"}"#);
        // A command begins a turn as words do, and pictures are named.
        code.is(r#""keeps":0,"drops":false"#);
        for (more, told) in [
            (r#""command":{"name":"init","args":""}"#, r#"{"typed":"/init"}"#),
            (r#""attachments":[{"type":"image","mediaType":"image/png","filename":"blue.png","id":"m1"},{"type":"document"}]"#, r#"{"typed-with":[{"name":"blue.png","type":"image/png"},{"name":"document","type":"document"}],"words":"/init"}"#),
        ] {
            code.does(&format!(r#"{{"does":"send","text":"/init","origin":{{"kind":"composer"}},{more}}}"#));
            assert_eq!(code.typed().text(), told);
            assert_eq!([code.next(), code.next()].map(|said| said.text()), [KEEPS, r#"{"sent":"/init"}"#]);
        }
        // Into a turn that runs, or not a person's: nothing is kept for it.
        code.does(r#"{"does":"send","text":"meanwhile","origin":{"kind":"composer"},"turnId":"t1"}"#);
        assert_eq!(code.next().text(), r#"{"sent":"meanwhile"}"#);
        code.does(r#"{"does":"send","text":"a notice","origin":{"kind":"task"}}"#);
        assert_eq!(code.next().text(), r#"{"sent":"a notice"}"#);
    }

    /// The message Claude Code is begun with goes before the line is open, and
    /// what answers it may: both are told once it is, in their order.
    #[test]
    fn what_goes_before_the_line_is_open_is_told_once_it_is() {
        let Some(mut code) = Code::begin(Some("/opt/moonship")) else { return };
        code.is(r#""opens":300"#);
        code.does(r#"{"does":"start"}"#);
        code.does(r#"{"does":"send","text":"Begin with this","origin":{"kind":"composer"}}"#);
        code.does(r#"{"does":"step","turnId":"t1","index":0,"model":"claude-opus-5-6","effort":"max","chunks":[{"kind":"text","index":0,"text":"I "},{"kind":"text","index":0,"text":"do."}]}"#);
        let mut said: Vec<J> = Vec::new();
        let ended = |said: &J| said.arr("pieces").last().is_some_and(|piece| piece.as_arr().is_empty());
        while !said.last().is_some_and(ended) {
            said.extend(code.next().get("said").cloned());
        }
        assert_eq!((said[0].get("can").map(J::text).as_deref(), said[1].str("typed")), (Some(CAN), Some("Begin with this")));
        assert_eq!((said[2].str("begins"), said[2].str("model"), said[2].str("effort")), (Some("t1.0"), Some("claude-opus-5-6"), Some("max")));
        // What comes while one goes goes with the next.
        let words: String = said[3..].iter().flat_map(|said| said.arr("pieces")).filter_map(|piece| piece.as_arr().get(1)?.as_str()).collect();
        assert_eq!(words, "I do.");
        // Where none is opened nothing is kept for it.
        let mut code = Code::begin(Some("/opt/moonship")).unwrap();
        code.is(r#""refuses":true"#);
        code.does(r#"{"does":"send","text":"Begin with this","origin":{"kind":"composer"}}"#);
        code.does(r#"{"does":"start"}"#);
        while code.next().get("opens").is_none() {}
        code.does(r#"{"does":"measure"}"#);
        let mut heard: Vec<J> = Vec::new();
        while !heard.last().is_some_and(|last| last.get("did").is_some()) {
            heard.push(code.next());
        }
        assert!(heard.iter().all(|heard| heard.get("said").is_none()), "{heard:?}");
    }

    /// Every piece goes on as it came, and what a chat shows of them is told.
    #[test]
    fn the_mod_tells_what_claude_writes_as_it_comes() {
        let Some(mut code) = Code::with_line() else { return };
        const PIECES: &str = r#"{"kind":"engine","ref":1},{"kind":"thinking","index":0,"text":"Hm."},{"kind":"text","index":1,"text":"I "},{"kind":"text","index":1,"text":"look."},{"kind":"tool","index":2,"id":"toolu_1","name":"Edit"},{"kind":"input","index":2,"json":"{\"file_path\":\"/a/\\\"b.rs"},{"kind":"input","index":2,"json":"\",\"old_string\":\"x\"}"},{"kind":"stop","stopReason":"tool_use","usage":null}"#;
        // When it was asked for, then its lines until one holds the end;
        // each piece by itself.
        let told = |code: &mut Code| {
            let begins = code.said();
            assert_eq!(begins.str("begins"), Some("t1.0"));
            assert!(begins.num("began").is_some_and(|began| (began - now_ms()).abs() < 10_000.0), "{}", begins.text());
            let mut pieces: Vec<J> = Vec::new();
            while pieces.last().is_none_or(|piece| !matches!(piece, J::Arr(piece) if piece.is_empty())) {
                let said = code.said();
                assert_eq!(said.str("flow"), Some("t1.0"));
                pieces.extend(said.arr("pieces").iter().cloned());
            }
            J::Arr(pieces).text()
        };
        code.does(&format!(r#"{{"does":"step","turnId":"t1","index":0,"chunks":[{PIECES}]}}"#));
        let whole = r#"[[0,"Hm.","thought"],[1,"I "],[1,"look."],[2,{"id":"toolu_1","name":"Edit","input":{}}],[2,{"id":"toolu_1","name":"Edit","input":{"file_path":"/a/\"b.rs"}}],[]]"#;
        // Words that came while a line was under way go with the next as one.
        let one = |told: String| told.replace(r#"[1,"I "],[1,"look."]"#, r#"[1,"I look."]"#);
        assert_eq!(one(told(&mut code)), one(whole.to_owned()));
        let came = code.next();
        assert_eq!((came.arr("stepped").len(), came.get("came").map(J::text)), (8, Some("null".into())));
        // Cut off, that is its end.
        code.does(&format!(r#"{{"does":"step","turnId":"t1","index":0,"breaks":3,"chunks":[{PIECES}]}}"#));
        assert_eq!(one(told(&mut code)), r#"[[0,"Hm.","thought"],[1,"I "],[]]"#);
        assert_eq!(code.next().arr("stepped").len(), 3);
        // A sub-agent's is told by its own record.
        code.does(&format!(r#"{{"does":"step","turnId":"t2","index":0,"agentId":"a1","chunks":[{PIECES}]}}"#));
        assert_eq!(code.next().text(), format!(r#"{{"stepped":[{PIECES}],"came":{{"answer":"all"}}}}"#));
    }

    const QUESTIONS: &str = r#"[{"question":"Which one?","header":"One","multiSelect":false,"options":[{"label":"A","description":"the first","preview":"aa"},{"label":"B","description":""}]}]"#;

    /// Has Claude ask with call `id`, and `more` of that: what is said of it.
    fn asking(code: &mut Code, id: &str, more: &str) -> J {
        code.does(&format!(r#"{{"does":"call","tool":"AskUserQuestion","tool_use_id":"{id}","questions":{QUESTIONS}{more}}}"#));
        let (said, came) = heard(code, 2);
        assert_eq!((said.len(), came[0].str("shows")), (1, Some(id)));
        said[0].clone()
    }

    /// The next `lines` lines: what is said over the line, and the others.
    fn heard(code: &mut Code, lines: usize) -> (Vec<J>, Vec<J>) {
        let (said, others): (Vec<J>, Vec<J>) = (0..lines).map(|_| code.next()).partition(|next| next.get("said").is_some());
        (said.iter().filter_map(|said| said.get("said")).cloned().collect(), others)
    }

    /// What Claude asks is told whole, stands in the Terminal as ever, and is
    /// answered once, wherever that is first.
    #[test]
    fn what_the_person_is_asked_stands_in_both_places_and_the_first_answer_counts() {
        let Some(mut code) = Code::with_line() else { return };
        let told = asking(&mut code, "toolu_1", "");
        assert_eq!(told.text(), format!(r#"{{"question":"toolu_1","questions":{QUESTIONS}}}"#));
        // The chat's: what the tool gives back.
        let result = format!(r#"{{"questions":{QUESTIONS},"answers":{{"Which one?":"A"}},"annotations":{{"Which one?":{{"notes":"now"}}}}}}"#);
        let answer = format!(r#"{{"do":"answer","id":"toolu_1","result":{result}}}"#);
        code.asks(&answer, 9000.);
        let (said, came) = heard(&mut code, 3);
        assert_eq!(came[0].text(), format!(r#"{{"called":"toolu_1","came":{{"result":{result}}}}}"#));
        let texts: Vec<String> = said.iter().map(J::text).collect();
        assert!(texts.contains(&r#"{"over":"toolu_1","by":"chat"}"#.to_owned()) && texts.contains(&r#"{"n":1,"ok":true}"#.to_owned()), "{texts:?}");
        // Another one is late.
        code.asks(&answer, 9000.);
        assert_eq!(code.answer().unwrap(), J::Bool(false));
        // The Terminal's: with what was chosen there.
        let told = asking(&mut code, "toolu_2", r#","agentId":"a1""#);
        assert_eq!((told.str("question"), told.str("agent")), (Some("toolu_2"), Some("a1")));
        code.does(r#"{"does":"answers","id":"toolu_2","result":{"questions":[],"answers":{"Which one?":"B"},"annotations":{}}}"#);
        let (said, came) = heard(&mut code, 2);
        assert_eq!(said[0].text(), r#"{"over":"toolu_2","answers":{"Which one?":"B"},"annotations":{}}"#);
        assert_eq!(came[0].get("came").unwrap().text(), r#"{"result":{"questions":[],"answers":{"Which one?":"B"},"annotations":{}}}"#);
        // Two at once, each its own, and words in place of an answer.
        asking(&mut code, "toolu_3", "");
        asking(&mut code, "toolu_4", "");
        code.asks(r#"{"do":"answer","id":"toolu_4","words":"Not now"}"#, 9000.);
        let (_, came) = heard(&mut code, 3);
        assert_eq!(came[0].text(), r#"{"called":"toolu_4","came":{"deny":"Not now"}}"#);
        // Heard only once nobody waits for it: it stands there still.
        code.asks(r#"{"do":"answer","id":"toolu_3","words":"Not now"}"#, -1.);
        assert_eq!(code.answer().unwrap(), J::Bool(false));
        // Escape, or a Stop: it is over at once, and once.
        code.does(r#"{"does":"escapes","id":"toolu_3"}"#);
        assert_eq!(code.said().text(), r#"{"over":"toolu_3","gone":true}"#);
        code.does(r#"{"does":"fails","id":"toolu_3"}"#);
        assert_eq!(code.next().text(), r#"{"called":"toolu_3","failed":"the tool ended"}"#);
        code.is(r#""tokens":1"#);
    }

    /// A plan is told, too, and sent back with words; the yes to it is the
    /// dialog's, which goes on as it was answered there.
    #[test]
    fn a_plan_is_sent_back_with_words_and_started_on_at_its_dialog_alone() {
        let Some(mut code) = Code::with_line() else { return };
        let asks = |code: &mut Code, id: &str| {
            code.does(&format!(r##"{{"does":"call","tool":"ExitPlanMode","tool_use_id":"{id}","plan":"# Look","planFilePath":"/w/plan.md"}}"##));
            let (said, came) = heard(code, 2);
            assert_eq!((said[0].text(), came[0].str("shows")), (format!(r##"{{"question":"{id}","plan":"# Look"}}"##), Some(id)));
        };
        asks(&mut code, "toolu_1");
        code.asks(r#"{"do":"answer","id":"toolu_1","words":"Sooner"}"#, 9000.);
        let (said, came) = heard(&mut code, 3);
        assert_eq!(came[0].text(), r#"{"called":"toolu_1","came":{"deny":"Sooner"}}"#);
        assert!(said.iter().any(|said| said.text() == r#"{"over":"toolu_1","by":"chat"}"#), "{said:?}");
        asks(&mut code, "toolu_2");
        code.does(r##"{"does":"answers","id":"toolu_2","result":{"plan":"# Look"}}"##);
        let (said, came) = heard(&mut code, 2);
        assert_eq!((said[0].text().as_str(), came[0].text().as_str()), (r#"{"over":"toolu_2","gone":true}"#, r##"{"called":"toolu_2","came":{"result":{"plan":"# Look"}}}"##));
    }

    /// No other tool is held for a moment, nor is one that asks where nobody
    /// would hear of it.
    #[test]
    fn a_tool_that_asks_nothing_and_one_with_no_line_go_their_own_way() {
        let Some(mut code) = Code::with_line() else { return };
        code.does(r#"{"does":"call","tool":"Bash","tool_use_id":"toolu_1","command":"ls"}"#);
        assert_eq!(code.next().text(), r#"{"shows":"toolu_1"}"#);
        code.does(r#"{"does":"answers","id":"toolu_1","result":"ls"}"#);
        assert_eq!(code.next().text(), r#"{"called":"toolu_1","came":{"result":"ls"}}"#);
        let mut code = Code::begin(None).unwrap();
        code.does(r#"{"does":"start"}"#);
        assert_eq!(code.next().text(), r#"{"started":true}"#);
        code.does(&format!(r#"{{"does":"call","tool":"AskUserQuestion","tool_use_id":"toolu_2","questions":{QUESTIONS}}}"#));
        assert_eq!(code.next().text(), r#"{"shows":"toolu_2"}"#);
        code.does(r#"{"does":"answers","id":"toolu_2","result":{"answers":{}}}"#);
        assert_eq!(code.next().text(), r#"{"called":"toolu_2","came":{"result":{"answers":{}}}}"#);
    }

    /// Told as it comes to stand there, by a mod that takes no part in it: what
    /// it draws and what may be done are Claude Code's alone.
    #[test]
    fn what_leave_is_asked_for_is_told_whole_and_nothing_is_done_about_it() {
        let Some(mut code) = Code::with_line() else { return };
        code.asks(r#"{"do":"asks"}"#, 9000.);
        assert_eq!(code.answer().unwrap(), J::Null, "nothing yet");
        let mut leave = |id: &str, agent: &str, more: &str| {
            code.does(&format!(r#"{{"does":"checks","tool":"Bash","tool_use_id":"{id}","input":{{"command":"ls"}}{agent}}}"#));
            assert_eq!(code.next().text(), r#"{"checked":{"decision":"ask"}}"#);
            code.does(&format!(r#"{{"does":"renders","tool":"Bash","tool_use_id":"{id}","input":{{"command":"ls"}}{more}}}"#));
            let (said, came) = heard(&mut code, 2);
            assert_eq!(came[0].text(), r#"{"rendered":"Ask"}"#);
            code.asks(r#"{"do":"asks"}"#, 9000.);
            assert_eq!(code.answer().unwrap(), J::from(id));
            said[0].text()
        };
        assert_eq!(leave("toolu_1", "", r#","reason":"ls needs approval.""#), r#"{"asks":"toolu_1","tool":"Bash","input":{"command":"ls"},"reason":"ls needs approval.","folder":"/w/orbit"}"#);
        // A sub-agent's says whose it is, and is in a folder of its own.
        assert_eq!(leave("toolu_2", r#","agentId":"a1""#, r#","plugin":"tidy""#), r#"{"asks":"toolu_2","tool":"Bash","input":{"command":"ls"},"plugin":"tidy","agent":"a1"}"#);
        // What is too long for a line is known by its id alone.
        code.does(&format!(r#"{{"does":"renders","tool":"Write","tool_use_id":"toolu_3","input":{{"content":"{}"}}}}"#, "x".repeat(2_000_001)));
        assert_eq!(code.next().text(), r#"{"rendered":"Ask"}"#);
        code.asks(r#"{"do":"asks"}"#, 9000.);
        assert_eq!(code.answer().unwrap(), J::from("toolu_3"));
        // Before the line is open it waits with the rest.
        let mut code = Code::begin(Some("/opt/moonship")).unwrap();
        code.is(r#""opens":300"#);
        code.does(r#"{"does":"start"}"#);
        code.does(r#"{"does":"renders","tool":"Bash","tool_use_id":"toolu_4","input":{"command":"ls"}}"#);
        let mut said = J::Null;
        while said.str("asks").is_none() {
            said = code.next().get("said").cloned().unwrap_or_default();
        }
        assert_eq!(said.str("asks"), Some("toolu_4"));
    }

    /// Keys that choose for the chat would give leave at a dialog: none comes
    /// up while they go in, and none of them goes where one is about to.
    #[test]
    fn no_dialog_comes_up_while_the_mod_holds_it_back() {
        let Some(mut code) = Code::with_line() else { return };
        let holds = |code: &mut Code| {
            code.asks(r#"{"do":"hold"}"#, 9000.);
            code.answer().unwrap()
        };
        assert_eq!(holds(&mut code), J::Bool(true));
        code.does(r#"{"does":"checks","tool":"Bash","tool_use_id":"toolu_1","input":{"command":"ls"}}"#);
        code.is(r#""tokens":1"#);
        code.asks(r#"{"do":"go"}"#, 9000.);
        let (said, checked) = heard(&mut code, 2);
        assert_eq!((said[0].get("ok"), checked[0].text().as_str()), (Some(&J::Null), r#"{"checked":{"decision":"ask"}}"#));
        // Its dialog comes any moment, and stands there a moment after that.
        assert_eq!(holds(&mut code), J::Bool(false));
        code.does(r#"{"does":"renders","tool":"Bash","tool_use_id":"toolu_1","input":{"command":"ls"}}"#);
        assert_eq!(heard(&mut code, 2).1[0].text(), r#"{"rendered":"Ask"}"#);
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(holds(&mut code), J::Bool(true));
        // Heard of only once nobody presses any more; and a question stands.
        code.asks(r#"{"do":"hold"}"#, -1.);
        assert_eq!(code.answer().unwrap(), J::Bool(false));
        asking(&mut code, "toolu_2", "");
        assert_eq!(holds(&mut code), J::Bool(false));
    }

    #[test]
    fn the_mode_claude_code_goes_to_is_told_as_it_does() {
        let Some(mut code) = Code::with_line() else { return };
        code.does(r#"{"does":"sets","key":"mode","value":"plan"}"#);
        assert_eq!([code.said().text(), code.next().text()], [r#"{"mode":"plan"}"#, r#"{"set":"mode"}"#]);
    }

    #[test]
    fn a_claude_code_that_a_program_runs_opens_no_line() {
        let Some(mut code) = Code::begin(Some("/opt/moonship")) else { return };
        code.does(r#"{"does":"start","isInteractive":false}"#);
        assert_eq!(code.next().text(), r#"{"started":true}"#);
        code.does(r#"{"does":"measure"}"#);
        assert_eq!(code.next().text(), r#"{"did":"measure"}"#);
    }

    #[test]
    fn outside_moonship_or_without_its_program_the_mod_does_nothing() {
        let Some(mut code) = Code::begin(None) else { return };
        code.does(r#"{"does":"start"}"#);
        assert_eq!(code.next().text(), r#"{"started":true}"#);
        code.does(r#"{"does":"measure"}"#);
        assert_eq!(code.next().text(), r#"{"did":"measure"}"#);
        code.does(r#"{"does":"send","text":"typed","origin":{"kind":"composer"}}"#);
        assert_eq!(code.next().text(), r#"{"sent":"typed"}"#);
        // An organisation forbids it to start one; or the program ends.
        let mut code = Code::begin(Some("/opt/moonship")).unwrap();
        code.is(r#""refuses":true"#);
        code.does(r#"{"does":"start"}"#);
        assert!(code.next().flag("started") && code.next().get("opens").is_some());
        code.does(r#"{"does":"measure"}"#);
        assert_eq!(code.next().text(), r#"{"did":"measure"}"#);
        let mut code = Code::with_line().unwrap();
        code.does(r#"{"does":"complains","text":"not a line"}"#);
        code.does(r#"{"does":"ends"}"#);
        code.is(r#""tokens":1"#);
        code.does(r#"{"does":"measure"}"#);
        assert_eq!(code.next().text(), r#"{"did":"measure"}"#);
    }
}

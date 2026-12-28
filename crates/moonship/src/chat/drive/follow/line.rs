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
use super::*;
use crate::chat::host;
use crate::chat::js::now_ms;
use crate::sys;
use std::io::Write;
use std::os::fd::{AsFd, AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::path::Path;

/// The most heard of a line that has no end yet.
const MOST: usize = 8 << 20;
/// How often a reader looks for a mod that is not there yet.
const AGAIN: Duration = Duration::from_secs(1);
/// How long the program waits for a reader to take a line in.
const TAKES: Duration = Duration::from_secs(1);
/// The most kept of an answer that is written for a reader that comes in the
/// middle of it: a longer one is read from the transcript.
const KEPT: usize = 256 << 10;

/// Where the programs of the mods listen, each by the number of its process.
fn folder() -> PathBuf {
    crate::runtime::Runtime::locate().dir.join("claude")
}

fn sockets(folder: &Path) -> impl Iterator<Item = (sys::Pid, PathBuf)> {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|file| file.path());
    files.filter_map(|path| Some((path.file_stem()?.to_str()?.parse().ok()?, path)))
}

/// What came of whole lines, and the beginning of the next.
#[derive(Debug, Default)]
struct Lines(Vec<u8>);

impl Lines {
    /// What `from` has now, as the lines that are whole, each with its end;
    /// none once nothing more comes.
    fn read(&mut self, from: &mut impl Read) -> Option<Vec<Vec<u8>>> {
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
    // What the mod said it can do, of the context last and of what to say
    // next, and what is written now, for a reader that comes later.
    let (mut can, mut context, mut proposes, mut flow) = (Vec::new(), Vec::new(), Vec::new(), Flowed::default());
    loop {
        let input = |fd: RawFd| sys::PollFd { fd, events: sys::POLLIN, revents: 0 };
        let mut fds = vec![input(mods.as_raw_fd()), input(listener.as_raw_fd())];
        fds.extend(reader.iter().map(|reader| input(reader.as_raw_fd())));
        sys::poll(&mut fds, Duration::from_secs(3600)).ok()?;
        if fds[0].revents != 0 {
            for line in said.read(&mut mods)? {
                let what = std::str::from_utf8(&line).ok().and_then(J::parse_agent).unwrap_or_default();
                if what.get("can").is_some() {
                    can.clone_from(&line);
                } else if what.get("context").is_some() {
                    context.clone_from(&line);
                } else if what.get("proposes").is_some() {
                    proposes.clone_from(&line);
                } else if let Some(at) = what.str("begins").or_else(|| what.str("flow")) {
                    proposes.clear();
                    flow.takes(at, &line);
                }
                reader = reader.filter(|mut reader| reader.write_all(&line).is_ok());
            }
        }
        if fds.get(2).is_some_and(|fd| fd.revents != 0)
            && let Some(mut stream) = reader.take()
            && let Some(lines) = asked.read(&mut stream)
        {
            for line in lines {
                std::io::stdout().write_all(&line).ok()?;
            }
            reader = Some(stream);
        }
        if fds[1].revents != 0
            && let Ok((mut stream, _)) = listener.accept()
            && sys::peer_pid(stream.as_raw_fd()).is_some_and(|pid| reads(pid as sys::Pid, terminal))
            && stream.set_nonblocking(false).is_ok()
            && stream.set_write_timeout(Some(TAKES)).is_ok()
            && stream.write_all(&[&can[..], &context[..], &proposes[..], &flow.lines[..]].concat()).is_ok()
        {
            // The one of before gave way.
            (reader, asked) = (Some(stream), Lines::default());
        }
    }
}

/// The lines of the answer that is written now.
#[derive(Default)]
struct Flowed {
    at: String,
    lines: Vec<u8>,
    /// More than is kept was written: what is left of it says nothing.
    long: bool,
}

impl Flowed {
    fn takes(&mut self, at: &str, line: &[u8]) {
        if self.at != at {
            *self = Flowed { at: at.to_owned(), ..Flowed::default() };
        }
        self.long |= self.lines.len() + line.len() > KEPT;
        if self.long {
            self.lines = Vec::new();
        } else {
            self.lines.extend_from_slice(line);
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
    /// It is there, and what it can do.
    Here,
    /// How full the context is, as Claude Code measured it.
    Context(J),
    /// The model is asked, and what it writes from here on answers that
    /// request: by what it is known, and when it began.
    Begins(String, f64),
    /// The next pieces of the answer to a request: as the mod tells them
    /// (`register.js`).
    Flow(String, Vec<J>),
    /// What Claude Code proposes in its empty prompt to say next.
    Proposes(String),
    /// The person typed this to begin a turn; or it began none.
    Typed(String),
    Untyped(String),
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
    /// What the mod said it can do.
    can: Vec<String>,
    count: u64,
    again: Option<Instant>,
}

impl Line {
    /// To the mod in the Claude Code of process `pid`.
    pub(super) fn new(pid: sys::Pid) -> Line {
        Line { pid, stream: None, heard: Lines::default(), can: Vec::new(), count: 0, again: None }
    }

    /// Whether the mod is there and does `what`.
    pub(super) fn can(&self, what: &str) -> bool {
        self.stream.is_some() && self.can.iter().any(|can| can == what)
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
        self.again = Some(now + AGAIN);
        self.heard = Lines::default();
        self.stream = sockets(&folder()).filter(|(pid, _)| below(*pid, self.pid)).find_map(|(pid, path)| {
            let stream = UnixStream::connect(path).ok()?;
            // Moonship's own program, and no other in its place.
            let its = sys::peer_pid(stream.as_raw_fd()).is_some_and(|peer| peer as sys::Pid == pid && host::moonship(pid));
            (its && stream.set_nonblocking(true).is_ok()).then_some(stream)
        });
    }

    /// What came in.
    pub(super) fn hear(&mut self) -> Vec<Said> {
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
                all.push(Said::Here);
            } else if let Some(n) = said.num("n") {
                let answer = said.str("error").map_or_else(|| Ok(said.get("ok").cloned().unwrap_or_default()), |why| Err(why.to_owned()));
                all.push(Said::Answer(n as u64, answer));
            } else if let Some(context) = said.get("context") {
                all.push(Said::Context(context.clone()));
            } else if let (Some(at), Some(began)) = (said.str("begins"), said.num("began")) {
                all.push(Said::Begins(at.to_owned(), began));
            } else if let Some(at) = said.str("flow") {
                all.push(Said::Flow(at.to_owned(), said.arr("pieces").to_vec()));
            } else if let Some(words) = said.str("proposes") {
                all.push(Said::Proposes(words.to_owned()));
            } else if let Some(words) = said.str("typed") {
                all.push(Said::Typed(words.to_owned()));
            } else if let Some(words) = said.str("untyped") {
                all.push(Said::Untyped(words.to_owned()));
            }
        }
        all
    }

    /// Asks the mod to do `what`, within `most` or not at all: the number its
    /// answer has. None where it is not there.
    pub(super) fn ask(&mut self, what: J, most: Duration) -> Option<u64> {
        let stream = self.stream.as_mut()?;
        self.count += 1;
        let line = what.with("n", self.count).with("until", now_ms() + most.as_millis() as f64);
        stream.write_all(format!("{}\n", line.text()).as_bytes()).ok()?;
        Some(self.count)
    }
}

/// Whether process `pid` was begun by the Claude Code of process `top`, or by
/// one it began: but not by another Claude Code below it, as an agent starts
/// one, whose mod is that one's own.
fn below(pid: sys::Pid, top: sys::Pid) -> bool {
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
            assert_eq!(code.said().text(), r#"{"can":["show","compact","context","prompt"]}"#);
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
        // Claude Code's to say, and no fault of the mod's.
        code.is(r#""heavy":6000"#);
        code.asks(r#"{"do":"compact"}"#, 9000.);
        let began = Instant::now();
        assert_eq!(code.next().text(), r#"{"compacts":{}}"#);
        code.answer().unwrap();
        assert!(began.elapsed() < Duration::from_millis(5500), "{:?}", began.elapsed());
        std::thread::sleep(Duration::from_millis(6200).saturating_sub(began.elapsed()));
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
        let told = crate::chat::drive::claude::context(whole.get("breakdown").unwrap(), "/home/lab");
        assert_eq!((told.num("used"), told.num("of"), told.num("compacts"), told.str("model")), (Some(50000.), Some(200000.), Some(167000.), Some("claude-opus-5-6")));
        assert_eq!((told.arr("kinds").len(), told.arr("files").len()), (2, 1));
        assert!(whole.get("breakdown").unwrap().get("gridRows").is_none());
    }

    #[test]
    fn a_message_typed_to_begin_a_turn_is_told_and_waits_until_its_files_are_kept_and_goes_all_the_same() {
        let Some(mut code) = Code::with_line() else { return };
        const KEEPS: &str = r#"{"runs":["/opt/moonship","chat","keep","claude","one"],"most":6000}"#;
        code.does(r#"{"does":"send","text":"typed","origin":{"kind":"composer"}}"#);
        assert_eq!(code.said().text(), r#"{"typed":"typed"}"#);
        assert_eq!([code.next(), code.next()].map(|said| said.text()), [KEEPS, r#"{"sent":"typed"}"#]);
        // One that something of the person's keeps back is not said after all.
        code.is(r#""keeps":120,"drops":true"#);
        code.does(r#"{"does":"send","text":"it never ends","origin":{"kind":"composer"}}"#);
        assert_eq!(code.said().text(), r#"{"typed":"it never ends"}"#);
        assert_eq!([code.next(), code.next()].map(|said| said.text()), [KEEPS, r#"{"sent":"it never ends"}"#]);
        assert_eq!(code.said().text(), r#"{"untyped":"it never ends"}"#);
        // Neither a command nor pictures are words alone.
        code.is(r#""keeps":0,"drops":false"#);
        for more in [r#""command":{"name":"compact","args":""}"#, r#""attachments":[{"type":"image"}]"#] {
            code.does(&format!(r#"{{"does":"send","text":"/compact","origin":{{"kind":"composer"}},{more}}}"#));
            assert_eq!([code.next(), code.next()].map(|said| said.text()), [KEEPS, r#"{"sent":"/compact"}"#]);
        }
        // Into a turn that runs, or not a person's: nothing is kept for it.
        code.does(r#"{"does":"send","text":"meanwhile","origin":{"kind":"composer"},"turnId":"t1"}"#);
        assert_eq!(code.next().text(), r#"{"sent":"meanwhile"}"#);
        code.does(r#"{"does":"send","text":"a notice","origin":{"kind":"task"}}"#);
        assert_eq!(code.next().text(), r#"{"sent":"a notice"}"#);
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

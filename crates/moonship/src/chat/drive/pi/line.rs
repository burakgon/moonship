//! The line to Moonship's extension in a Pi that goes on in its Terminal
//! (`extensions/pi-v2.js`, set up beside the skill): one JSON object a line
//! both ways, over a socket of this program's in Moonship's private folder.
//! The extension comes to it as it begins to listen; only the Pi the Core
//! tells of for the Terminal is let in. Without one the chat reads the
//! conversation and types into the Terminal, as it did.

use crate::chat::js::{J, now_ms};
use crate::sys;
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The most heard of a line that has no end yet.
const MOST: usize = 8 << 20;
/// How often it is tried to listen, while the program that read this
/// Terminal before still ends, and to say what the socket did not take.
const AGAIN: Duration = Duration::from_millis(200);
const SOON: Duration = Duration::from_millis(10);
/// How long one waits for the one before it to end.
const BESIDE: Duration = Duration::from_secs(2);

/// What the extension says.
#[derive(Debug, PartialEq)]
pub enum Heard {
    /// It is there, with the conversation Pi shows, its file, and why it
    /// began: `startup`, `reload`, `new`, `resume` or `fork`. Its state
    /// follows.
    Hello { session: String, file: Option<PathBuf>, reason: String },
    /// Where the conversation ends in its file, its model, thinking level,
    /// context and what it took so far.
    State(J),
    /// What was asked with this number is done, or why not.
    Answer(u64, Result<J, String>),
    /// Pi leaves the conversation for the one in this file: it waits a
    /// moment for [`Line::go`].
    Leaves(PathBuf),
    /// The line is gone, and what was asked over it is not answered.
    Gone,
}

#[derive(Debug)]
struct Peer {
    stream: UnixStream,
    heard: Vec<u8>,
    says: Vec<u8>,
    /// It said its hello.
    greeted: bool,
}

impl Peer {
    /// What came in; whether it is there still.
    fn hear(&mut self, heard: &mut Vec<Heard>) -> bool {
        let mut piece = [0u8; 16 << 10];
        loop {
            match self.stream.read(&mut piece) {
                Ok(0) => return false,
                Ok(n) => {
                    self.heard.extend_from_slice(&piece[..n]);
                    while let Some(end) = self.heard.iter().position(|b| *b == b'\n') {
                        let line: Vec<u8> = self.heard.drain(..=end).collect();
                        read(&line, &mut self.greeted, heard);
                    }
                    if self.heard.len() > MOST {
                        return false;
                    }
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return e.kind() == ErrorKind::WouldBlock,
            }
        }
    }
}

#[derive(Debug)]
pub struct Line {
    path: PathBuf,
    pid: i32,
    listener: Option<UnixListener>,
    again: Instant,
    peer: Option<Peer>,
    /// The one of Pi's next conversation, come before the one of the last
    /// was gone; or a second copy of the extension, which is turned away.
    next: Option<(Peer, Instant)>,
    count: u64,
}

impl Line {
    /// For the Pi of process `pid` in Terminal `terminal`; it listens from
    /// its first `tick` on.
    pub fn new(terminal: u32, pid: i32) -> Line {
        Line::at(crate::runtime::Runtime::locate().dir.join("pi").join(format!("{terminal}.sock")), pid)
    }

    pub(super) fn at(path: PathBuf, pid: i32) -> Line {
        Line { path, pid, listener: None, again: Instant::now(), peer: None, next: None, count: 0 }
    }

    /// Whether the extension is there.
    pub fn here(&self) -> bool {
        self.peer.as_ref().is_some_and(|peer| peer.greeted)
    }

    pub fn fds(&self) -> Vec<RawFd> {
        self.listener.iter().map(AsRawFd::as_raw_fd).chain(self.peer.iter().map(|peer| peer.stream.as_raw_fd())).collect()
    }

    pub fn wake(&self) -> Option<Instant> {
        match (&self.listener, &self.peer) {
            (None, _) => Some(self.again),
            (_, Some(peer)) if !peer.says.is_empty() => Some(self.again),
            _ => None,
        }
    }

    pub fn tick(&mut self, now: Instant) {
        self.next.take_if(|(_, since)| now >= *since + BESIDE);
        if now < self.again {
            return;
        }
        if self.listener.is_none() {
            self.listener = crate::chat::host::listen(&self.path, false).ok();
            self.again = now + AGAIN;
        }
        self.flush(now);
    }

    fn flush(&mut self, now: Instant) {
        let Some(peer) = self.peer.as_mut() else { return };
        while !peer.says.is_empty() {
            match peer.stream.write(&peer.says) {
                Ok(n) if n > 0 => drop(peer.says.drain(..n)),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                // A line that broke is heard as its end.
                Err(e) if e.kind() != ErrorKind::WouldBlock => return peer.says.clear(),
                _ => {
                    self.again = now + SOON;
                    return;
                }
            }
        }
    }

    /// What came in at `fd`.
    pub fn ready(&mut self, fd: RawFd) -> Vec<Heard> {
        if self.listener.as_ref().is_some_and(|listener| listener.as_raw_fd() == fd) {
            self.accept();
        }
        let mut heard = Vec::new();
        while let Some(peer) = self.peer.as_mut() {
            if peer.hear(&mut heard) {
                break;
            }
            heard.push(Heard::Gone);
            self.peer = self.next.take().map(|(peer, _)| peer);
        }
        heard
    }

    /// Lets in the Pi of this Terminal, and it alone: a Pi begun by this one,
    /// or any other program, is turned away.
    fn accept(&mut self) {
        while let Some(Ok((stream, _))) = self.listener.as_ref().map(UnixListener::accept) {
            let its = sys::peer_pid(stream.as_raw_fd()).is_some_and(|pid| pid as i32 == self.pid);
            if !its || stream.set_nonblocking(true).is_err() {
                continue;
            }
            let peer = Peer { stream, heard: Vec::new(), says: Vec::new(), greeted: false };
            if self.peer.is_none() {
                self.peer = Some(peer);
            } else if self.next.is_none() {
                self.next = Some((peer, Instant::now()));
            }
        }
    }

    /// Asks the extension to do `what`, within `most` or not at all: the
    /// number its answer has. None where none is there.
    pub fn ask(&mut self, what: J, most: Duration) -> Option<u64> {
        let peer = self.peer.as_mut().filter(|peer| peer.greeted)?;
        self.count += 1;
        let line = what.with("n", self.count).with("until", now_ms() + most.as_millis() as f64);
        peer.says.extend_from_slice(format!("{}\n", line.text()).as_bytes());
        self.flush(Instant::now());
        Some(self.count)
    }

    /// Pi need not wait any longer with leaving the conversation.
    pub fn go(&mut self) {
        if let Some(peer) = self.peer.as_mut() {
            peer.says.extend_from_slice(b"{\"go\":1}\n");
            self.flush(Instant::now());
        }
    }
}

impl Drop for Line {
    /// The file goes first: the next program that reads the Terminal may
    /// listen at once, and only its own is there then.
    fn drop(&mut self) {
        if self.listener.is_some() {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

fn read(line: &[u8], greeted: &mut bool, heard: &mut Vec<Heard>) {
    let Some(said) = std::str::from_utf8(line).ok().and_then(J::parse_agent) else { return };
    let path = |key: &str| said.str(key).filter(|path| path.starts_with('/')).map(PathBuf::from);
    if said.get("hello").is_some() {
        *greeted = true;
        heard.push(Heard::Hello { session: said.str("session").unwrap_or_default().to_owned(), file: path("file"), reason: said.str("reason").unwrap_or_default().to_owned() });
    } else if said.get("leaves").is_some()
        && let Some(file) = path("file")
    {
        heard.push(Heard::Leaves(file));
    } else if let Some(n) = said.num("n").filter(|n| *n >= 1.0 && n.fract() == 0.0) {
        let answer = said.str("error").map_or_else(|| Ok(said.get("ok").cloned().unwrap_or_default()), |why| Err(why.to_owned()));
        heard.push(Heard::Answer(n as u64, answer));
    }
    if let Some(state) = said.get("state") {
        heard.push(Heard::State(state.clone()));
    }
}

/// The extension itself, in a stand-in for Pi (`tests/chat/pi-extension.mjs`)
/// that node runs.
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

    /// Long enough for whatever is asked of it.
    const LONG: Duration = Duration::from_secs(20);

    struct Pi {
        child: Child,
        to: ChildStdin,
        from: BufReader<ChildStdout>,
        /// What it said beside its answers.
        said: Vec<J>,
        line: Line,
        dir: PathBuf,
    }

    impl Drop for Pi {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    impl Pi {
        /// None where this computer has no node: nothing here tries the
        /// extension then.
        fn begin(name: &str, with: &[(&str, &str)]) -> Option<Pi> {
            Pi::loads(include_str!("../../../../extensions/pi-v2.js"), name, with)
        }

        fn loads(extension: &str, name: &str, with: &[(&str, &str)]) -> Option<Pi> {
            if !Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|status| status.success()) {
                eprintln!("skipped: node is not here to run the extension");
                return None;
            }
            // Short: a socket's path has little room.
            let dir = PathBuf::from("/tmp").join(format!("ms-pi-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir(&dir).unwrap();
            let file = dir.join("moonship.mjs");
            std::fs::write(&file, extension).unwrap();
            let mut command = Command::new("node");
            command
                .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/chat/pi-extension.mjs"))
                .args([&file, &dir.join("sessions")])
                .current_dir(&dir)
                .env("MOONSHIP_RUNTIME_DIR", &dir)
                .env("MOONSHIP_TERMINAL", "7")
                .env_remove("MOONSHIP_EXE")
                .envs(with.iter().copied())
                .stdin(Stdio::piped())
                .stdout(Stdio::piped());
            let mut child = command.spawn().unwrap();
            let (to, from) = (child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()));
            let line = Line::at(dir.join("pi/7.sock"), child.id() as i32);
            let mut pi = Pi { child, to, from, said: Vec::new(), line, dir };
            // Begun before anyone reads its Terminal.
            pi.read("begins");
            Some(pi)
        }

        /// One in a folder with so many files that they are kept only after
        /// `seconds`: `began` in its folder has a line for each time that
        /// begins, `log` for each it is done.
        fn holding(name: &str, seconds: &str) -> Option<Pi> {
            let exe = PathBuf::from("/tmp").join(format!("ms-pi-{name}-{}", std::process::id())).join("moonship");
            let pi = Pi::begin(name, &[("MOONSHIP_EXE", exe.to_str().unwrap())])?;
            let (began, log) = (pi.dir.join("began"), pi.dir.join("log"));
            std::fs::write(&exe, format!("#!/bin/sh\necho >> {}\nsleep {seconds}\necho \"$@ $PWD\" >> {}\nexit 1\n", began.display(), log.display())).unwrap();
            std::fs::set_permissions(&exe, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
            Some(pi)
        }

        /// Until a message is held for the `times`th time.
        fn holds(&self, times: usize) {
            let until = crate::patience::patience();
            while std::fs::read_to_string(self.dir.join("began")).unwrap_or_default().lines().count() < times {
                assert!(Instant::now() < until, "nothing is held");
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        /// Until `count` messages went in since the last of `said` was looked
        /// at: each with the way it went into a turn that went on.
        fn went(&mut self, count: usize) -> Vec<(String, Option<String>)> {
            let until = crate::patience::patience();
            loop {
                self.does(r#"{"do":"look"}"#);
                let went: Vec<_> = self.said.iter().filter_map(|said| Some((said.str("message")?.to_owned(), said.str("into").map(str::to_owned)))).collect();
                if went.len() >= count {
                    let lost: Vec<&J> = self.said.iter().filter(|said| said.get("shown").is_some() || said.get("lost").is_some()).collect();
                    assert!(lost.is_empty(), "{lost:?}");
                    self.said.clear();
                    return went;
                }
                assert!(Instant::now() < until, "{:?}", self.said);
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        fn read(&mut self, key: &str) -> J {
            loop {
                let mut line = String::new();
                assert!(self.from.read_line(&mut line).unwrap() > 0, "it ended");
                let said = J::parse(&line).unwrap();
                if said.get(key).is_some() {
                    return said;
                }
                self.said.push(said);
            }
        }

        /// What the person or the model does there, and what it is then.
        fn does(&mut self, what: &str) -> J {
            self.to.write_all(format!("{what}\n").as_bytes()).unwrap();
            self.read("did")
        }

        fn says(&mut self, words: &str) -> String {
            self.does(&format!(r#"{{"do":"say","text":"{words}"}}"#)).str("user").unwrap().to_owned()
        }

        /// What it told its Terminal that Pi does since this was asked last.
        fn states(&mut self) -> Vec<String> {
            self.does(r#"{"do":"look"}"#);
            let states = self.said.iter().filter_map(|said| said.str("status").map(str::to_owned)).collect();
            self.said.retain(|said| said.get("status").is_none());
            states
        }

        /// What comes over the line until `wanted`, which is the last of it.
        fn until(&mut self, wanted: impl Fn(&Heard) -> bool) -> Vec<Heard> {
            let (began, mut all) = (Instant::now(), Vec::new());
            while began.elapsed() < crate::patience::PATIENCE {
                self.line.tick(Instant::now());
                for fd in self.line.fds() {
                    all.extend(self.line.ready(fd));
                }
                if let Some(at) = all.iter().position(&wanted) {
                    all.truncate(at + 1);
                    return all;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            panic!("it never came: {all:?}");
        }

        fn hello(&mut self) -> (String, String) {
            match self.until(|heard| matches!(heard, Heard::Hello { .. })).pop() {
                Some(Heard::Hello { session, reason, .. }) => (session, reason),
                _ => unreachable!(),
            }
        }

        fn ask(&mut self, what: &str, most: Duration) -> Result<J, String> {
            let n = self.line.ask(J::parse(what).unwrap(), most).unwrap();
            match self.until(|heard| matches!(heard, Heard::Answer(its, _) if *its == n)).pop() {
                Some(Heard::Answer(_, answer)) => answer,
                _ => unreachable!(),
            }
        }

        fn back(&mut self, message: &str) -> Result<J, String> {
            self.ask(&format!(r#"{{"do":"back","message":"{message}"}}"#), LONG)
        }

        fn path(&mut self) -> Vec<String> {
            self.does(r#"{"do":"look"}"#).arr("path").iter().filter_map(J::as_str).map(str::to_owned).collect()
        }

        fn rows(&mut self) -> Vec<J> {
            let file = self.does(r#"{"do":"look"}"#).str("file").unwrap().to_owned();
            std::fs::read_to_string(self.dir.join("sessions").join(file)).unwrap().lines().filter_map(J::parse).collect()
        }
    }

    #[test]
    fn it_goes_back_in_pis_own_record_and_undoes_that_until_something_is_said() {
        let Some(mut pi) = Pi::begin("back", &[]) else { return };
        assert_eq!(pi.hello().1, "startup");
        let (first, second) = (pi.says("one"), pi.says("two"));
        pi.says("three");
        pi.back(&second).unwrap();
        assert_eq!(pi.path(), ["one", "one, done"]);
        // It stands in Pi's file: a Pi begun again opens there.
        let row = pi.rows().pop().unwrap();
        assert_eq!((row.str("customType"), row.get("data").and_then(|d| d.str("did")), row.get("data").and_then(|d| d.str("to"))), (Some("moonship"), Some("back"), Some(second.as_str())));
        pi.ask(r#"{"do":"undo"}"#, LONG).unwrap();
        assert_eq!(pi.path(), ["one", "one, done", "two", "two, done", "three", "three, done"]);
        assert_eq!(pi.ask(r#"{"do":"undo"}"#, LONG).unwrap_err(), "not there");
        // To before the first message, and on from there: nothing is undone
        // any more.
        pi.back(&first).unwrap();
        assert_eq!(pi.path(), Vec::<String>::new());
        pi.says("four");
        assert_eq!(pi.path(), ["four", "four, done"]);
        assert_eq!(pi.ask(r#"{"do":"undo"}"#, LONG).unwrap_err(), "not there");
        // A message of the way that was left is not on this one.
        assert_eq!(pi.back(&second).unwrap_err(), "not there");
    }

    #[test]
    fn a_message_that_follows_another_of_the_persons_leaves_pis_prompt_as_it_was() {
        let Some(mut pi) = Pi::begin("prompt", &[]) else { return };
        pi.hello();
        pi.does(r#"{"do":"say","text":"one","open":true}"#);
        let second = pi.does(r#"{"do":"say","text":"two","open":true}"#).str("user").unwrap().to_owned();
        for draft in ["", "a draft"] {
            pi.does(&format!(r#"{{"do":"type","text":"{draft}"}}"#));
            pi.back(&second).unwrap();
            let now = pi.does(r#"{"do":"look"}"#);
            assert_eq!((now.arr("path").len(), now.str("editor")), (1, Some(draft)));
            // The end was a message itself: it comes back too.
            pi.ask(r#"{"do":"undo"}"#, LONG).unwrap();
            let now = pi.does(r#"{"do":"look"}"#);
            assert_eq!((now.arr("path").len(), now.str("editor")), (2, Some(draft)));
        }
    }

    #[test]
    fn what_cannot_be_done_now_changes_nothing_and_says_why() {
        let Some(mut pi) = Pi::begin("refuse", &[]) else { return };
        pi.hello();
        let first = pi.says("one");
        let whole = pi.path();
        let back = format!(r#"{{"do":"back","message":"{first}"}}"#);
        pi.does(r#"{"do":"run","on":true}"#);
        for what in [back.as_str(), r#"{"do":"undo"}"#, r#"{"do":"new"}"#, r#"{"do":"compact"}"#, r#"{"do":"thinking","level":"low"}"#, r#"{"do":"model","provider":"lab","model":"two"}"#] {
            assert_eq!(pi.ask(what, LONG).unwrap_err(), "working", "{what}");
        }
        pi.does(r#"{"do":"run","on":false}"#);
        // Heard only now, as by a Pi that was stopped for a while.
        for what in [back.as_str(), r#"{"do":"new"}"#, r#"{"do":"models"}"#] {
            assert_eq!(pi.ask(what, Duration::ZERO).unwrap_err(), "late", "{what}");
        }
        assert_eq!(pi.back("nobody").unwrap_err(), "not there");
        assert_eq!(pi.ask(r#"{"do":"dance"}"#, LONG).unwrap_err(), "unknown");
        assert_eq!((pi.path(), pi.rows().len()), (whole, 4));
        // Another extension keeps Pi where it is; or takes its time, and Pi
        // is where it was by then.
        for (with, why, most) in [(("PI_CANCELS", "1"), "cancelled", LONG), (("PI_SLOW", "150"), "late", Duration::from_millis(100))] {
            let Some(mut pi) = Pi::begin(why, &[with]) else { return };
            pi.hello();
            let first = pi.says("one");
            assert_eq!(pi.ask(&format!(r#"{{"do":"back","message":"{first}"}}"#), most).unwrap_err(), why);
            assert_eq!((pi.path().len(), pi.rows().len()), (2, 4));
        }
    }

    #[test]
    fn a_new_conversation_waits_a_moment_until_moonship_knows_of_it() {
        let Some(mut pi) = Pi::begin("new", &[]) else { return };
        let (one, _) = pi.hello();
        pi.says("one");
        // Told where it goes, and that it may: the next is there at once.
        // A busy computer makes some of them late: one is quick then.
        let deadline = crate::patience::patience();
        let mut goes = vec![false, true];
        while let Some(told) = goes.pop() {
            let began = Instant::now();
            pi.line.ask(J::parse(r#"{"do":"new"}"#).unwrap(), LONG).unwrap();
            let Some(Heard::Leaves(file)) = pi.until(|heard| matches!(heard, Heard::Leaves(_))).pop() else { unreachable!() };
            if told {
                pi.line.go();
            }
            let (next, why) = pi.hello();
            assert!(why == "new" && next != one && file.to_string_lossy().ends_with(&format!("_{next}.jsonl")), "{next} {file:?}");
            let took = began.elapsed();
            assert_eq!(pi.path(), Vec::<String>::new());
            assert!((told || took > Duration::from_millis(280)) && Instant::now() < deadline, "{took:?}");
            if told && took >= Duration::from_millis(280) {
                goes.push(told);
            }
        }
        // The one that ends says nothing of a next.
        pi.to.write_all(b"{\"do\":\"quit\"}\n").unwrap();
        let last = pi.until(|heard| *heard == Heard::Gone);
        assert!(!last.iter().any(|heard| matches!(heard, Heard::Leaves(_))), "{last:?}");
    }

    #[test]
    fn it_tells_the_model_the_context_and_the_cost_and_chooses_among_the_models() {
        let Some(mut pi) = Pi::begin("model", &[]) else { return };
        pi.hello();
        let state = |pi: &mut Pi, wanted: fn(&J) -> bool| match pi.until(|heard| matches!(heard, Heard::State(state) if wanted(state))).pop() {
            Some(Heard::State(state)) => state,
            _ => unreachable!(),
        };
        pi.says("one");
        pi.says("two");
        let now = state(&mut pi, |state| state.num("cost") == Some(0.5));
        let tokens: Vec<Option<f64>> = ["input", "output", "cacheRead", "cacheWrite"].iter().map(|kind| now.get("tokens")?.num(kind)).collect();
        assert_eq!(tokens, [Some(20.0), Some(10.0), Some(200.0), Some(2.0)]);
        assert_eq!(now.get("contextUsage").map(|usage| (usage.num("tokens"), usage.num("contextWindow"))), Some((Some(250.0), Some(1000.0))));
        assert_eq!((now.get("model").and_then(|model| model.str("name")), now.str("thinkingLevel")), (Some("One"), Some("medium")));
        let models = pi.ask(r#"{"do":"models"}"#, LONG).unwrap();
        assert_eq!(models.arr("models").iter().filter_map(|model| model.str("id")).collect::<Vec<_>>(), ["one", "two"]);
        // What is chosen is told by the time it is answered.
        let chosen = pi.ask(r#"{"do":"model","provider":"lab","model":"two"}"#, LONG).unwrap();
        assert_eq!(chosen.get("model").and_then(|model| model.str("id")), Some("two"));
        assert_eq!(pi.ask(r#"{"do":"thinking","level":"low"}"#, LONG).unwrap().str("thinkingLevel"), Some("low"));
        for id in ["locked", "none"] {
            assert_eq!(pi.ask(&format!(r#"{{"do":"model","provider":"lab","model":"{id}"}}"#), LONG).unwrap_err(), "no such model");
        }
    }

    #[test]
    fn compacting_is_answered_as_it_begins_or_with_why_it_does_not() {
        let Some(mut pi) = Pi::begin("compact", &[]) else { return };
        pi.hello();
        pi.says("one");
        assert_eq!(pi.ask(r#"{"do":"compact"}"#, LONG).unwrap_err(), "Nothing to compact (session too small)");
        pi.says("two");
        pi.ask(r#"{"do":"compact","about":"keep the names"}"#, LONG).unwrap();
        assert_eq!(pi.ask(r#"{"do":"compact"}"#, LONG).unwrap_err(), "working");
        // A picture sent meanwhile is asked for again: Pi takes none now.
        assert_eq!(pi.ask(r#"{"do":"send","text":"look","pictures":[]}"#, LONG).unwrap_err(), "compacting");
        pi.does(r#"{"do":"compacted"}"#);
        assert_eq!(pi.rows().pop().unwrap().str("summary"), Some("keep the names"));
        // One that fails later is answered already, and another can begin.
        for _ in 0..2 {
            pi.ask(r#"{"do":"compact","about":"fail"}"#, LONG).unwrap();
            pi.does(r#"{"do":"compacted"}"#);
        }
    }

    #[test]
    fn a_message_with_pictures_goes_as_one_also_into_a_run() {
        let Some(mut pi) = Pi::begin("send", &[]) else { return };
        pi.hello();
        std::fs::write(pi.dir.join("a.png"), b"abc").unwrap();
        let send = format!(r#"{{"do":"send","text":"look here","pictures":[{{"path":"{}","type":"image/png"}}]}}"#, pi.dir.join("a.png").display());
        for (on, into) in [(false, None), (true, Some("steer"))] {
            pi.does(&format!(r#"{{"do":"run","on":{on}}}"#));
            pi.said.clear();
            pi.ask(&send, LONG).unwrap();
            pi.does(r#"{"do":"look"}"#);
            let said = pi.said.iter().find(|said| said.get("message").is_some()).unwrap();
            assert_eq!((said.str("message"), said.arr("pictures")[0].as_str(), said.str("into")), (Some("look here"), Some("image/png YWJj"), into));
        }
        let gone = send.replace("a.png", "b.png");
        assert!(pi.ask(&gone, LONG).unwrap_err().contains("no such file"));
    }

    #[test]
    fn a_message_that_begins_a_turn_waits_until_the_files_are_kept() {
        let Some(mut pi) = Pi::holding("hold", "0.1") else { return };
        let (session, _) = pi.hello();
        pi.says("one");
        // In a run nothing is held: its files were kept as it began.
        pi.does(r#"{"do":"run","on":true}"#);
        pi.does(r#"{"do":"say","text":"two","open":true}"#);
        let kept = std::fs::read_to_string(pi.dir.join("log")).unwrap();
        let folder = pi.dir.canonicalize().unwrap();
        assert_eq!(kept, format!("chat keep pi {session} {}\n", folder.display()));
    }

    /// Gone from its field, and not in its conversation yet: put to sleep as one
    /// at rest, Pi would lose it.
    #[test]
    fn that_pi_works_is_told_as_long_as_a_message_is_held() {
        let Some(mut pi) = Pi::holding("tells", "0.5") else { return };
        pi.hello();
        pi.does(r#"{"do":"enter","text":"one"}"#);
        pi.holds(1);
        assert_eq!(pi.states(), ["working"]);
        assert!(!pi.dir.join("log").exists(), "its files are kept already");
        assert_eq!(pi.went(1), [("one".to_owned(), None)]);
        // From there on Pi tells it by itself, as how the turn ended.
        pi.does(r#"{"do":"run","on":false}"#);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(pi.states(), [""; 0]);
    }

    #[test]
    fn that_pi_works_is_taken_back_where_no_turn_comes() {
        let Some(mut pi) = Pi::begin("tells-not", &[("PI_NAMED", "Ship it")]) else { return };
        pi.hello();
        pi.does(r#"{"do":"sign","out":true}"#);
        let mut refused = |then: &str, within: u64| {
            pi.does(r#"{"do":"enter","text":"one"}"#);
            assert_eq!(pi.states(), ["working Ship it"]);
            pi.does(then);
            let began = Instant::now();
            loop {
                let states = pi.states();
                if !states.is_empty() {
                    return assert_eq!(states, ["idle"]);
                }
                assert!(began.elapsed() < Duration::from_secs(within), "it works still");
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        refused(r#"{"do":"look"}"#, 15);
        // As the conversation is left, too: Pi tells the same again to nobody.
        refused(r#"{"do":"leave"}"#, 4);
    }

    #[test]
    fn what_comes_while_a_message_is_held_goes_into_the_turn_that_one_begins() {
        let Some(mut pi) = Pi::holding("follows", "0.3") else { return };
        pi.hello();
        let went = |words: [&str; 3]| [(words[0].to_owned(), None), (words[1].to_owned(), Some("steer".to_owned())), (words[2].to_owned(), Some("steer".to_owned()))];
        // The chat's own, and two lines typed there: Pi's main loop has the
        // first of them in its hands as the second comes.
        std::fs::write(pi.dir.join("a.png"), b"abc").unwrap();
        let send = format!(r#"{{"do":"send","text":"look here","pictures":[{{"path":"{}","type":"image/png"}}]}}"#, pi.dir.join("a.png").display());
        let n = pi.line.ask(J::parse(&send).unwrap(), LONG).unwrap();
        pi.holds(1);
        pi.does(r#"{"do":"enter","text":"by hand"}"#);
        pi.does(r#"{"do":"enter","text":"and again"}"#);
        // The chat hears that it is in once its turn goes on, and not before.
        pi.until(|heard| matches!(heard, Heard::Answer(its, Ok(_)) if *its == n));
        pi.does(r#"{"do":"look"}"#);
        assert!(pi.said.iter().any(|said| said.str("message") == Some("look here")), "{:?}", pi.said);
        assert_eq!(pi.went(3), went(["look here", "by hand", "and again"]));
        // After a summary Pi gives on what was typed meanwhile, past its main
        // loop, which is free for the next.
        pi.does(r#"{"do":"run","on":false}"#);
        pi.does(r#"{"do":"flush","texts":["one","two"]}"#);
        pi.holds(2);
        pi.does(r#"{"do":"enter","text":"three"}"#);
        assert_eq!(pi.went(3), went(["one", "two", "three"]));
        assert_eq!(std::fs::read_to_string(pi.dir.join("log")).unwrap().lines().count(), 2);
    }

    #[test]
    fn a_message_that_is_held_stays_in_its_conversation_and_after_a_summary_that_begins_meanwhile() {
        let Some(mut pi) = Pi::holding("stays", "0.6") else { return };
        pi.hello();
        let first = pi.says("one");
        pi.says("two");
        pi.said.clear();
        pi.does(r#"{"do":"enter","text":"three"}"#);
        pi.holds(3);
        let back = format!(r#"{{"do":"back","message":"{first}"}}"#);
        for what in [back.as_str(), r#"{"do":"undo"}"#, r#"{"do":"new"}"#, r#"{"do":"compact"}"#, r#"{"do":"thinking","level":"low"}"#, r#"{"do":"model","provider":"lab","model":"two"}"#] {
            assert_eq!(pi.ask(what, LONG).unwrap_err(), "working", "{what}");
        }
        assert_eq!(pi.went(1), [("three".to_owned(), None)]);
        assert_eq!(pi.path(), ["one", "one, done", "two", "two, done", "three"]);
        pi.does(r#"{"do":"run","on":false}"#);
        // /compact, typed there meanwhile.
        pi.does(r#"{"do":"enter","text":"four"}"#);
        pi.holds(4);
        pi.does(r#"{"do":"summary"}"#);
        std::thread::sleep(Duration::from_millis(900));
        pi.does(r#"{"do":"compacted"}"#);
        assert_eq!(pi.went(1), [("four".to_owned(), None)]);
        let rows = pi.rows();
        let [.., summary, four] = rows.as_slice() else { panic!("{rows:?}") };
        assert_eq!((summary.str("type"), four.str("type")), (Some("compaction"), Some("message")));
        pi.does(r#"{"do":"run","on":false}"#);
        // And /new.
        pi.does(r#"{"do":"enter","text":"five"}"#);
        pi.holds(5);
        let file = pi.does(r#"{"do":"leave"}"#).str("file").unwrap().to_owned();
        pi.read("begins");
        assert!(!pi.said.iter().any(|said| said.get("lost").is_some()), "{:?}", pi.said);
        assert!(std::fs::read_to_string(pi.dir.join("sessions").join(file)).unwrap().contains(r#""five""#));
    }

    /// A line typed while Pi holds the one before is taken up as the turn of
    /// that one is over. Where that is because Pi leaves the conversation, it
    /// is not said in the one that is left: Pi would fail with it there, and
    /// its error would stand in the next.
    #[test]
    fn a_line_pi_takes_up_as_it_leaves_a_conversation_is_not_said_there() {
        for (name, heard) in [("parts", true), ("alone", false)] {
            let Some(mut pi) = Pi::holding(name, "0.2") else { return };
            if heard {
                pi.hello();
            }
            pi.does(r#"{"do":"enter","text":"one"}"#);
            pi.holds(1);
            pi.does(r#"{"do":"enter","text":"two"}"#);
            assert_eq!(pi.went(1), [("one".to_owned(), None)]);
            pi.does(r#"{"do":"leave"}"#);
            pi.read("begins");
            // Longer than it would be held.
            std::thread::sleep(Duration::from_millis(600));
            pi.does(r#"{"do":"look"}"#);
            assert!(!pi.said.iter().any(|said| ["lost", "message", "shown"].iter().any(|key| said.get(key).is_some())), "{:?}", pi.said);
            // The next conversation takes one as ever.
            pi.does(r#"{"do":"enter","text":"three"}"#);
            assert_eq!(pi.went(1), [("three".to_owned(), None)]);
        }
    }

    #[test]
    fn a_message_pi_refuses_keeps_the_next_for_a_moment_only() {
        let Some(mut pi) = Pi::begin("refuses", &[]) else { return };
        pi.hello();
        pi.does(r#"{"do":"sign","out":true}"#);
        pi.does(r#"{"do":"enter","text":"one"}"#);
        let began = Instant::now();
        while !pi.said.iter().any(|said| said.str("shown") == Some("No API key found for lab.")) {
            assert!(began.elapsed() < crate::patience::PATIENCE, "{:?}", pi.said);
            pi.does(r#"{"do":"look"}"#);
        }
        pi.said.clear();
        pi.does(r#"{"do":"sign","out":false}"#);
        let began = Instant::now();
        pi.does(r#"{"do":"enter","text":"two"}"#);
        assert_eq!(pi.went(1), [("two".to_owned(), None)]);
        assert!(began.elapsed() < Duration::from_secs(15), "{:?}", began.elapsed());
    }

    #[test]
    fn it_comes_again_to_whoever_reads_the_terminal_next_and_never_from_a_chat_of_moonships_own() {
        let Some(mut pi) = Pi::begin("again", &[]) else { return };
        pi.hello();
        // The program that reads the Terminal ends, as with an update.
        let (path, pid) = (pi.line.path.clone(), pi.line.pid);
        drop(std::mem::replace(&mut pi.line, Line::at(path.clone(), pid)));
        assert!(!path.exists());
        assert_eq!(pi.hello().1, "startup");
        // Another program is not let in, neither beside it nor in its place.
        let other = UnixStream::connect(&path).unwrap();
        for fd in pi.line.fds() {
            pi.line.ready(fd);
        }
        assert_eq!((&other).read(&mut [0u8; 8]).unwrap(), 0);
        assert!(pi.line.here() && pi.line.next.is_none());
        let Some(mut own) = Pi::begin("rpc", &[("PI_MODE", "rpc")]) else { return };
        let until = Instant::now() + Duration::from_millis(400);
        while Instant::now() < until {
            own.line.tick(Instant::now());
            for fd in own.line.fds() {
                assert_eq!(own.line.ready(fd), []);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!own.line.here());
    }

    /// The one a chat of Moonship's own gives its Pi to go back with, which
    /// speaks over no line (`back.mjs`): it goes there once, whatever was said
    /// from there since, and says why where Pi stays.
    #[test]
    fn the_pi_of_a_chat_goes_to_before_a_message_once_or_says_why_not() {
        for stays in [false, true] {
            let with = [("PI_MODE", "rpc"), ("PI_CANCELS", "1")];
            let name = if stays { "kept" } else { "goes" };
            let Some(mut pi) = Pi::loads(include_str!("back.mjs"), name, &with[..1 + usize::from(stays)]) else { return };
            pi.says("one");
            let two = pi.says("two");
            let back = |pi: &mut Pi, message: &str| pi.does(&format!(r#"{{"do":"command","text":"/moonship-back {message}"}}"#)).str("error").map(str::to_owned);
            if stays {
                assert_eq!(back(&mut pi, &two).as_deref(), Some("an extension of its own stopped it."));
                assert_eq!(pi.path().len(), 4);
                continue;
            }
            assert_eq!(back(&mut pi, "nobody").as_deref(), Some("it has no record of that message any more."));
            for _ in 0..2 {
                assert_eq!(back(&mut pi, &two), None);
                assert_eq!(pi.path(), ["one", "one, done"]);
            }
            pi.says("other");
            assert_eq!(back(&mut pi, &two), None);
            assert_eq!(pi.path(), ["one", "one, done", "other", "other, done"]);
        }
    }
}

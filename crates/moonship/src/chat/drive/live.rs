//! What a command of Claude Code's prints while it runs (0.52). Of one the
//! agent waits for, Claude says nothing before its end, and nowhere to which
//! file it writes meanwhile (`…/tasks/ID.output`, made as it begins and gone as
//! it ends): the shell that runs it has that file open, and the command among
//! its arguments. One in the background is told with its file.

use super::Event;
use crate::sys::{self, Pid};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How often it is looked at, and how long one runs before it is: most are
/// over by then.
const EVERY: Duration = Duration::from_secs(1);
/// The most that is taken at one look: of what came faster, the end.
const MOST: u64 = 256 << 10;
/// How far the clock of what the agent writes down and that of the system may
/// be apart, in milliseconds.
const APART: f64 = 2000.0;

/// A command that runs: its step, its words, when it began, and its file where
/// that is known.
#[derive(Debug, Clone, PartialEq)]
pub struct Runs {
    pub step: String,
    pub command: String,
    pub began: f64,
    pub file: Option<String>,
}

/// A file one prints to, and how much of it was read.
#[derive(Debug)]
struct Prints {
    file: PathBuf,
    read: u64,
}

#[derive(Debug, Default)]
pub struct Live {
    /// When they are looked at next: never, while none runs or nobody is there.
    next: Option<Instant>,
    files: HashMap<String, Prints>,
}

impl Live {
    pub fn wake(&self) -> Option<Instant> {
        self.next
    }

    /// Nobody is there any more. What was read by then stays read.
    pub fn rests(&mut self) {
        self.next = None;
    }

    /// What each of `runs`, all that run of the agent `program`, printed since
    /// it was looked at last.
    pub fn look(&mut self, now: Instant, program: Pid, runs: &[Runs]) -> Vec<Event> {
        if runs.is_empty() {
            *self = Live::default();
            return Vec::new();
        }
        let due = self.next.is_some_and(|next| now >= next);
        if due || self.next.is_none() {
            self.next = Some(now + EVERY);
        }
        if !due {
            return Vec::new();
        }
        self.files.retain(|step, _| runs.iter().any(|run| run.step == *step));
        self.find(program, runs);
        let told = |run: &Runs| {
            let (text, before) = self.files.get_mut(&run.step)?.more()?;
            Some(Event::Prints { step: run.step.clone(), text, before })
        };
        runs.iter().filter_map(told).collect()
    }

    /// The files of those that are looked at for the first time.
    fn find(&mut self, program: Pid, runs: &[Runs]) {
        let new: Vec<&Runs> = runs.iter().filter(|run| !self.files.contains_key(&run.step)).collect();
        let (known, new): (Vec<&Runs>, Vec<&Runs>) = new.into_iter().partition(|run| run.file.is_some());
        for run in known {
            let file = run.file.as_deref().unwrap_or_default().into();
            self.files.insert(run.step.clone(), Prints { file, read: 0 });
        }
        if new.is_empty() {
            return;
        }
        let near = programs(&[program]);
        let mut below = None;
        for run in new {
            // Of two with the same words nothing says which is which.
            if runs.iter().filter(|other| other.command == run.command).count() > 1 {
                continue;
            }
            let mut its = near.iter().filter(|program| program.runs(run)).collect::<Vec<_>>();
            // One that keeps a command within bounds may have the shell below it.
            if its.is_empty() {
                let below = below.get_or_insert_with(|| programs(&near.iter().map(|program| program.pid).collect::<Vec<_>>()));
                its = below.iter().filter(|program| program.runs(run)).collect();
            }
            let [shell] = its[..] else { continue };
            if let Some(file) = sys::open_files(shell.pid).into_iter().find(|file| is_output(file)) {
                self.files.insert(run.step.clone(), Prints { file, read: 0 });
            }
        }
    }
}

/// A program that runs below the agent: since when, and what it was given.
struct Program {
    pid: Pid,
    started: f64,
    arguments: Vec<String>,
}

impl Program {
    fn runs(&self, run: &Runs) -> bool {
        self.started + APART >= run.began && self.arguments.iter().any(|argument| says(argument, &run.command))
    }
}

/// Those right below these, each once: one of a program's own group may be
/// told as its child and as that.
fn programs(above: &[Pid]) -> Vec<Program> {
    let told = |pid: Pid| Some(Program { pid, started: sys::process(pid)?.started as f64 / 1000.0, arguments: sys::arguments(pid) });
    let mut below: Vec<Pid> = above.iter().flat_map(|pid| sys::children(*pid)).collect();
    below.sort_unstable();
    below.dedup();
    below.into_iter().filter_map(told).collect()
}

impl Prints {
    /// What was written since it was read last, and where something before that
    /// is left out, how many bytes there are before it.
    fn more(&mut self) -> Option<(String, Option<u64>)> {
        let size = std::fs::metadata(&self.file).ok().filter(|meta| meta.is_file())?.len();
        if size <= self.read {
            return None;
        }
        let from = self.read.max(size.saturating_sub(MOST));
        let mut file = std::fs::File::open(&self.file).ok()?;
        file.seek(SeekFrom::Start(from)).ok()?;
        let mut bytes = Vec::new();
        file.take(MOST).read_to_end(&mut bytes).ok()?;
        let out = from > self.read;
        // From the first whole letter to the last.
        let skip = if out { bytes.iter().take(3).take_while(|byte| **byte & 0xC0 == 0x80).count() } else { 0 };
        let whole = bytes.len() - half(&bytes);
        let whole = whole - ending(&bytes[..whole]);
        if whole <= skip {
            return None;
        }
        self.read = from + whole as u64;
        Some((String::from_utf8_lossy(&bytes[skip..whole]).into_owned(), out.then_some(from + skip as u64)))
    }
}

/// How many bytes at the end of `bytes` are the beginning of a letter alone.
fn half(bytes: &[u8]) -> usize {
    for back in 1..=bytes.len().min(3) {
        let needs = match bytes[bytes.len() - back] {
            0xC0..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF7 => 4,
            0x80..=0xBF => continue,
            _ => return 0,
        };
        return if needs > back { back } else { 0 };
    }
    0
}

/// How long the line is that Claude adds as a command in the background ends,
/// where `bytes` end with it: how that went is told by the step.
fn ending(bytes: &[u8]) -> usize {
    let end = bytes.iter().rposition(|byte| *byte != b'\n').map_or(0, |at| at + 1);
    let begins = bytes[..end].iter().rposition(|byte| *byte == b'\n').map_or(0, |at| at + 1);
    let last = &bytes[begins..end];
    if last.starts_with(b"[exited with code ") || last == b"[killed]" { bytes.len() - begins } else { 0 }
}

/// Whether a shell was given `command` with these words: Claude Code has it
/// `eval` that, between single quotes.
fn says(argument: &str, command: &str) -> bool {
    let quoted = format!("eval '{}'", command.replace('\'', r#"'"'"'"#));
    // One that goes on after a quote of its own is another.
    argument.match_indices(&quoted).any(|(at, _)| !argument[at + quoted.len()..].starts_with(r#""'"'"#))
}

fn is_output(file: &Path) -> bool {
    file.extension().is_some_and(|kind| kind == "output") && file.parent().and_then(Path::file_name).is_some_and(|folder| folder == "tasks")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::process::{Child, Command, Stdio};

    /// A folder of its own, gone with it.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let folder = std::env::temp_dir().join(format!("ms-live-{}-{name}", std::process::id()));
            std::fs::create_dir_all(folder.join("tasks")).unwrap();
            Folder(folder.canonicalize().unwrap())
        }

        fn file(&self, name: &str) -> PathBuf {
            self.0.join("tasks").join(format!("{name}.output"))
        }

        /// A shell that runs `command` as Claude Code does, and waits then for a
        /// line on its standard input.
        fn runs(&self, name: &str, command: &str) -> Child {
            let out = std::fs::File::create(self.file(name)).unwrap();
            let script = format!("read go; true && eval '{}' < /dev/null && pwd -P > /dev/null; read end", command.replace('\'', r#"'"'"'"#));
            Command::new("/bin/sh").args(["-c", &script]).stdin(Stdio::piped()).stdout(out.try_clone().unwrap()).stderr(out).spawn().unwrap()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn run(step: &str, command: &str) -> Runs {
        Runs { step: step.into(), command: command.into(), began: 0.0, file: None }
    }

    fn told(events: Vec<Event>) -> Vec<String> {
        let one = |event| match event {
            Event::Prints { step, text, before: None } => format!("{step} +{text}"),
            Event::Prints { step, text, before: Some(before) } => format!("{step} ={text} after {before}"),
            other => panic!("{other:?}"),
        };
        events.into_iter().map(one).collect()
    }

    #[test]
    fn what_a_command_prints_is_found_by_the_shell_that_runs_it() {
        let folder = Folder::new("found");
        let mine = std::process::id() as Pid;
        let quoted = "printf 'one: %s\\n' \"it's\"; echo 'two'";
        let (mut first, mut same) = (folder.runs("a1", quoted), [folder.runs("a2", "echo the same"), folder.runs("a3", "echo the same")]);
        let runs = [run("s1", quoted), run("s2", "echo the same"), run("s3", "echo the same"), run("s4", "printf 'one: %s\\n' \"it")];
        let (mut live, now) = (Live::default(), Instant::now());
        // Most are over within a second: none is looked at before.
        assert_eq!((told(live.look(now, mine, &runs)), live.wake()), (vec![], Some(now + EVERY)));
        let go = |child: &mut Child| child.stdin.as_mut().unwrap().write_all(b"go\n").unwrap();
        go(&mut first);
        same.iter_mut().for_each(go);
        let until = Instant::now() + Duration::from_secs(20);
        while std::fs::metadata(folder.file("a1")).unwrap().len() < 14 || std::fs::metadata(folder.file("a3")).unwrap().len() < 9 {
            assert!(Instant::now() < until, "it never printed");
            std::thread::sleep(Duration::from_millis(5));
        }
        // Of two with the same words nobody can say which is which, and one
        // with the beginning of them is another.
        assert_eq!(told(live.look(now + EVERY, mine, &runs)), ["s1 +one: it's\ntwo\n"]);
        assert_eq!(told(live.look(now + EVERY * 2, mine, &runs)), [""; 0]);
        // Nor is one of an earlier hour it, whatever its words.
        let later = Runs { began: sys::process(first.id() as Pid).unwrap().started as f64 / 1000.0 + 60_000.0, ..run("s5", quoted) };
        let mut other = Live::default();
        other.look(now, mine, std::slice::from_ref(&later));
        assert_eq!(told(other.look(now + EVERY, mine, &[later])), [""; 0]);
        for child in same.iter_mut().chain([&mut first]) {
            let _ = child.kill();
            let _ = child.wait();
        }
        // None runs any more: nothing is looked at.
        live.look(now + EVERY * 3, mine, &[]);
        assert_eq!((live.wake(), live.files.len()), (None, 0));
    }

    #[test]
    fn what_comes_is_told_by_whole_letters_and_of_what_comes_too_fast_the_end() {
        let folder = Folder::new("pieces");
        let file = folder.file("b1");
        let runs = [Runs { file: Some(file.display().to_string()), ..run("s1", "make") }];
        let add = |bytes: &[u8]| std::fs::OpenOptions::new().append(true).create(true).open(&file).unwrap().write_all(bytes).unwrap();
        let (mut live, start) = (Live::default(), Instant::now());
        let mut seconds = 0;
        let mut look = |live: &mut Live| {
            seconds += 1;
            told(live.look(start + EVERY * seconds, 1, &runs))
        };
        // Its file is not there yet.
        assert_eq!((look(&mut live), look(&mut live)), (vec![], vec![]));
        let moon = "🌙".as_bytes();
        add(&[b"g\xc3\xbcne\xc5", &[][..]].concat());
        assert_eq!(look(&mut live), ["s1 +güne"]);
        add(&[b"\x9f ", &moon[..3]].concat());
        assert_eq!(look(&mut live), ["s1 +ş "]);
        assert_eq!(look(&mut live), [""; 0]);
        add(&[&moon[3..], b"\n"].concat());
        assert_eq!(look(&mut live), ["s1 +🌙\n"]);
        // Nobody was there for a while.
        live.rests();
        assert_eq!(live.wake(), None);
        add(b"more\n");
        assert_eq!((look(&mut live), look(&mut live)), (vec![], vec!["s1 +more\n".into()]));
        let before = std::fs::metadata(&file).unwrap().len();
        add("ş".repeat(200_000).as_bytes());
        let [all] = &look(&mut live)[..] else { panic!("told in pieces") };
        let left = before + 400_000 - MOST;
        assert_eq!((all.ends_with(&format!(" after {}", left + left % 2)), all.matches('ş').count()), (true, (MOST / 2) as usize - (left % 2) as usize));
        // How it ended is told by its step.
        add(b"\nlast\n\n[exited with code 3]\n");
        assert_eq!(look(&mut live), ["s1 +\nlast\n\n"]);
        assert_eq!(look(&mut live), [""; 0]);
    }
}

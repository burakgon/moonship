//! The program that runs one update or install in the Terminal opened for
//! it, `moonship agents update --here` and `install --here`: what the two
//! have in common, and what it tells the Core that keeps the update, where
//! one does. The updater has the Terminal's own input and output, so that
//! what it asks is the person's to answer.

use super::asks::Mode;
use super::why;
use crate::chat::js::J;
use crate::wire::{Reply, Request};
use std::io::Write;
use std::process::{Command, ExitStatus};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How often the updater's hold of the Terminal is looked at.
const LOOKS_EVERY: Duration = Duration::from_millis(400);
const SAID_AGAIN: Duration = Duration::from_secs(5);
/// How long the Core may be gone, as between two versions of it, before
/// what is told is lost.
const PATIENCE: Duration = Duration::from_secs(15);

/// The number a Core gave the update that runs here; none where the
/// Terminal is one a window of before opened, which nobody is told of.
#[derive(Debug, Clone, Default)]
pub struct Runner {
    entry: Option<String>,
}

impl Runner {
    /// The runner of the entry the words begin with, and the rest of them:
    /// `--entry 3 …`.
    pub fn of<'a, 'b>(words: &'a [&'b str]) -> (Runner, &'a [&'b str]) {
        match words {
            ["--entry", id, rest @ ..] => (Runner { entry: Some((*id).to_owned()) }, rest),
            rest => (Runner::default(), rest),
        }
    }

    /// Whether a Core keeps it, and is told how it goes.
    pub fn kept(&self) -> bool {
        self.entry.is_some()
    }

    /// Tells the Core, over and over while none answers, as while it is
    /// replaced; and what that answered.
    fn tell(&self, word: &str, said: String) -> Option<String> {
        let id = self.entry.as_ref()?;
        let request = Request::Updates(vec![word.to_owned(), id.clone(), said]);
        let began = Instant::now();
        loop {
            match crate::cli::ask_running(&request) {
                Ok(Some(Reply::Text { text })) => return Some(text),
                // Its Core knows it no more: nobody is told.
                Ok(Some(_)) => return None,
                _ if began.elapsed() > PATIENCE => return None,
                _ => std::thread::sleep(Duration::from_millis(200)),
            }
        }
    }

    /// What the Core keeps of it: none where it keeps none that runs here.
    pub fn mine(&self) -> Option<super::Entry> {
        super::read(&self.tell("mine", String::new())?).into_iter().next()
    }

    /// The version there is and the one that comes.
    pub fn brings(&self, from: &str, to: &str) {
        self.tell("told", J::obj().with("from", from).with("to", to).text());
    }

    /// Runs `command` with the Terminal's input and output, where Ctrl-C is
    /// its to end by; the Core is told whenever it reads the Terminal in
    /// another way.
    pub fn run(&self, command: &mut Command) -> std::io::Result<ExitStatus> {
        let _ = std::io::stdout().flush();
        crate::sys::interrupt_in_child(command);
        // Ctrl-C is the update's to end; then what it did is told.
        crate::sys::ignore_interrupt(true);
        let over = AtomicBool::new(false);
        let status = std::thread::scope(|scope| {
            if self.kept() {
                scope.spawn(|| {
                    let (mut told, mut at) = (Mode::default(), Instant::now());
                    while !over.load(Ordering::Relaxed) {
                        let now = match crate::sys::lines_and_echo(0) {
                            Some((true, false)) => Mode::Hidden,
                            Some((false, _)) => Mode::Keys,
                            _ => Mode::Lines,
                        };
                        // Said again now and then: a Core that took over
                        // meanwhile was not told.
                        if now != told || now != Mode::Lines && at.elapsed() >= SAID_AGAIN {
                            (told, at) = (now, Instant::now());
                            self.tell("mode", now.word().to_owned());
                        }
                        std::thread::park_timeout(LOOKS_EVERY);
                    }
                });
            }
            let status = command.status();
            over.store(true, Ordering::Relaxed);
            status
        });
        crate::sys::ignore_interrupt(false);
        println!();
        status
    }

    /// Why the command that ended with `status` did not go through, after
    /// `line` was printed as the last of it: as its program said it, read
    /// from the Terminal it said it in.
    pub fn reason(&self, status: ExitStatus, line: &str) -> String {
        use std::os::unix::process::ExitStatusExt;
        if status.code().is_none() || matches!(status.code(), Some(130 | 143)) {
            return match status.signal() {
                Some(9) => "The system stopped it, as it does when memory runs out. Try again".into(),
                _ => "It was stopped before it was done".into(),
            };
        }
        let printed = self.printed(line).unwrap_or_default();
        why::of(&printed).or_else(|| why::last_line(&printed)).unwrap_or_else(|| format!("Its updater ended with exit {} and gave no reason", status.code().unwrap_or(1)))
    }

    /// What was printed here before `line`, once the Core has read as far.
    fn printed(&self, line: &str) -> Option<String> {
        self.entry.as_ref()?;
        let _ = std::io::stdout().flush();
        let id = std::env::var("MOONSHIP_TERMINAL").ok()?.parse().ok()?;
        for _ in 0..40 {
            if let Ok(Some(Reply::Text { text })) = crate::cli::ask_running(&Request::Text { id })
                && let Some((before, _)) = text.rsplit_once(line)
            {
                // Without the line that said what runs.
                return Some(before.split_once('\n').map_or("", |(_, rest)| rest).split_once('\n').map_or("", |(_, rest)| rest).to_owned());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        None
    }

    /// Tells what came of it: the version there is now, or why not. A
    /// Terminal the person sees waits for Return before it goes.
    pub fn ended(&self, came: Result<Came, String>, title: &str) {
        let said = match &came {
            Ok(came) => J::obj().with("state", "done").with("now", came.now.as_str()).with("same", came.same),
            Err(why) => J::obj().with("state", "failed").with("says", why.trim_end_matches('.')),
        };
        let seen = !self.kept() || self.tell("ended", said.text()).as_deref() == Some("shown");
        if !seen {
            return;
        }
        println!();
        // Its work is over, however it went: the title tells a window that
        // it only waits for Return now, and updates nothing.
        print!("\x1b]2;{title}\x07");
        println!("Press Return to close.");
        let _ = std::io::stdout().flush();
        let _ = std::io::stdin().read_line(&mut String::new());
    }
}

/// What an update or install brought: the version there is now, where it is
/// known, and whether it was there before.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Came {
    pub now: String,
    pub same: bool,
}

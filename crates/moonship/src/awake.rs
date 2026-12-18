//! Keeping the computer from idle sleep while agents work: one child, as
//! the system offers it, that holds until it is ended or this program
//! ends; the display may sleep as it does. The Core holds while any agent
//! of its Terminals works, and a minute after the last one stopped; a
//! chat's own program holds while its turn runs, since a chat outlives its
//! Core's update. Both as the settings say: `awake = agents | off`. The
//! Core tells whether it holds to the windows that follow it.
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// The program that holds, where tests give a stand-in: an empty one, or
/// none at that path, and nothing holds.
pub const TOOL: &str = "MOONSHIP_AWAKE_TOOL";

/// How long the hold lasts after the last agent stopped, in milliseconds,
/// where tests say: a minute otherwise, so that the pause between two
/// turns neither ends it nor starts it anew.
const AFTER: &str = "MOONSHIP_AWAKE_AFTER_MS";
const AFTER_DEFAULT: Duration = Duration::from_secs(60);

/// The program that holds the computer awake on this one, if it has it:
/// `caffeinate` on macOS, `systemd-inhibit` on Linux.
pub fn tool() -> Option<PathBuf> {
    if let Some(given) = std::env::var_os(TOOL) {
        return Some(PathBuf::from(given)).filter(|path| path.is_file());
    }
    if cfg!(target_os = "macos") {
        return Some(PathBuf::from("/usr/bin/caffeinate")).filter(|path| path.is_file());
    }
    let on_path = std::env::var_os("PATH").and_then(|path| std::env::split_paths(&path).map(|dir| dir.join("systemd-inhibit")).find(|p| p.is_file()));
    on_path.or_else(|| ["/usr/bin/systemd-inhibit", "/bin/systemd-inhibit"].into_iter().map(PathBuf::from).find(|p| p.exists()))
}

/// Whether the settings let agents keep the computer awake, as the file
/// says now.
pub fn allowed() -> bool {
    crate::settings::current().awake
}

/// A hold on idle sleep, for as long as this program lives at most.
#[derive(Default)]
pub struct Hold {
    child: Option<Child>,
    /// This program's end of what the hold reads, on Linux: when the
    /// program ends, however it ends, its end of the pipe closes, and so
    /// does the hold (caffeinate -w does the same on macOS).
    pipe: Option<UnixStream>,
}

impl Hold {
    /// Holds, if it does not already and the computer has the tool.
    pub fn start(&mut self) {
        if self.child.is_none() {
            self.start_with(tool().as_deref());
        }
    }

    /// Holds with `tool`, found before, if it does not already.
    fn start_with(&mut self, tool: Option<&Path>) {
        if self.child.is_some() {
            return;
        }
        let Some(tool) = tool else { return };
        let (child, pipe) = start(tool);
        (self.child, self.pipe) = (child, pipe);
    }

    pub fn end(&mut self) {
        self.pipe = None;
        if let Some(mut child) = self.child.take() {
            end(child.id());
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// Whether it holds: while its program lives. One that ended by itself,
    /// as systemd-inhibit does at once where no logind answers it, or a
    /// caffeinate killed, holds nothing: it is collected, and the next
    /// start tries again.
    pub fn held(&mut self) -> bool {
        if let Some(child) = &mut self.child
            && !matches!(child.try_wait(), Ok(None))
        {
            // What it started reads the pipe, and ends with it.
            (self.child, self.pipe) = (None, None);
        }
        self.child.is_some()
    }

    fn pid(&self) -> u32 {
        self.child.as_ref().map_or(0, Child::id)
    }
}

/// Starts the tool, holding for this program.
fn start(tool: &Path) -> (Option<Child>, Option<UnixStream>) {
    use std::os::unix::process::CommandExt;
    let me = std::process::id().to_string();
    let mut command = std::process::Command::new(tool);
    let mut pipe = None;
    let stdin = if cfg!(target_os = "macos") {
        command.args(["-i", "-w", &me]);
        std::process::Stdio::null()
    } else {
        command.args(["--what=idle", "--who=Moonship", "--why=An agent is working", "--mode=block", "cat"]);
        let Ok((ours, theirs)) = UnixStream::pair() else { return (None, None) };
        pipe = Some(ours);
        std::process::Stdio::from(std::os::fd::OwnedFd::from(theirs))
    };
    command.stdin(stdin).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).process_group(0);
    (command.spawn().ok(), pipe)
}

/// Ends the hold of process `pid` and what it started.
fn end(pid: u32) {
    if pid != 0 {
        let _ = crate::sys::signal_group(pid as crate::sys::Pid, crate::sys::SIGKILL);
    }
}

/// What the Core tells the thread that holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Told {
    /// Whether any agent of its Terminals works.
    Works(bool),
    /// Whether the settings let them keep the computer awake.
    Allowed(bool),
}

/// Whether the hold is to be on, from what was told and when: on while
/// any agent works and the settings let it, and `after` more once the last
/// one stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
struct State {
    works: bool,
    allowed: bool,
    after: Duration,
    /// Since when no agent works, while still held.
    stopped: Option<Instant>,
    held: bool,
}

impl State {
    fn new(allowed: bool, after: Duration) -> Self {
        State { works: false, allowed, after, stopped: None, held: false }
    }

    fn tell(&mut self, told: Told, now: Instant) {
        match told {
            Told::Works(works) => self.works = works,
            Told::Allowed(allowed) => self.allowed = allowed,
        }
        self.settle(now);
    }

    fn settle(&mut self, now: Instant) {
        if !self.allowed {
            (self.held, self.stopped) = (false, None);
        } else if self.works {
            (self.held, self.stopped) = (true, None);
        } else if self.held {
            let since = *self.stopped.get_or_insert(now);
            if now.saturating_duration_since(since) >= self.after {
                (self.held, self.stopped) = (false, None);
            }
        }
    }

    /// How long until the hold may end by itself.
    fn wait(&self, now: Instant) -> Option<Duration> {
        self.stopped.filter(|_| self.held).map(|since| (since + self.after).saturating_duration_since(now))
    }
}

/// The Core's hold: kept by a thread of its own, so that starting and
/// ending it never waits in the Core's loop, which only tells it whether
/// an agent works. The settings are watched beside it.
pub struct Keeping {
    tell: Sender<Told>,
    works: bool,
    /// The process that holds, for the Core to end before it hands over.
    held: Arc<AtomicU32>,
    /// What holds, while the thread has it.
    hold: Arc<Mutex<Hold>>,
    /// Ended for the Core's Handoff: nothing holds anew until it is told
    /// again, also what was told before.
    ended: Arc<AtomicBool>,
    /// Whether it holds now, as the thread left it.
    holding: Arc<AtomicBool>,
    /// What the Core watches to hear that the hold began or ended.
    wake: Option<UnixStream>,
    /// Whether it holds, as the Core tells it.
    told: bool,
}

impl Keeping {
    pub fn start() -> Self {
        let keeping = Keeping::finding(tool, allowed());
        // A change to the settings is told at once, also one by hand.
        if let Some(path) = crate::settings::path() {
            let tell = keeping.tell.clone();
            let seen = crate::settings::snapshot(&path);
            let _ = std::thread::Builder::new().name("awake-settings".into()).spawn(move || {
                let _ = crate::settings::watch(&path, seen, || {
                    let _ = tell.send(Told::Allowed(allowed()));
                });
            });
        }
        keeping
    }

    /// The hold, with the tool as `find` finds it: once, on the thread that
    /// holds and before it takes what the Core takes to end the hold, as a
    /// folder of the PATH may be a network's that no longer answers.
    fn finding(find: impl FnOnce() -> Option<PathBuf> + Send + 'static, allowed: bool) -> Self {
        let (tell, heard) = mpsc::channel();
        let held = Arc::new(AtomicU32::new(0));
        let hold = Arc::new(Mutex::new(Hold::default()));
        let ended = Arc::new(AtomicBool::new(false));
        let holding = Arc::new(AtomicBool::new(false));
        let (wake, mut waking) = UnixStream::pair().ok().filter(|(ours, theirs)| ours.set_nonblocking(true).and(theirs.set_nonblocking(true)).is_ok()).unzip();
        let after = std::env::var(AFTER).ok().and_then(|ms| ms.parse().ok()).map_or(AFTER_DEFAULT, Duration::from_millis);
        let mut state = State::new(allowed, after);
        let (pid, keep, stop, holds) = (held.clone(), hold.clone(), ended.clone(), holding.clone());
        let _ = std::thread::Builder::new().name("awake".into()).spawn(move || {
            let tool = find();
            loop {
                let next = match state.wait(Instant::now()) {
                    Some(wait) => heard.recv_timeout(wait),
                    None => heard.recv().map_err(|_| RecvTimeoutError::Disconnected),
                };
                match next {
                    Ok(told) => state.tell(told, Instant::now()),
                    Err(RecvTimeoutError::Timeout) => state.settle(Instant::now()),
                    Err(RecvTimeoutError::Disconnected) => break,
                }
                let mut hold = keep.lock().unwrap_or_else(PoisonError::into_inner);
                match (state.held && !stop.load(Ordering::SeqCst), hold.held()) {
                    (true, false) => hold.start_with(tool.as_deref()),
                    (false, true) => hold.end(),
                    _ => {}
                }
                pid.store(hold.pid(), Ordering::SeqCst);
                // What holds, as it began or ended, and not as it was to.
                if holds.swap(hold.held(), Ordering::SeqCst) != hold.held()
                    && let Some(waking) = &mut waking
                {
                    let _ = waking.write(&[1]);
                }
            }
            keep.lock().unwrap_or_else(PoisonError::into_inner).end();
        });
        Keeping { tell, works: false, held, hold, ended, holding, wake, told: false }
    }

    /// What the Core watches to hear that the hold began or ended.
    pub fn fd(&self) -> Option<RawFd> {
        self.wake.as_ref().map(AsRawFd::as_raw_fd)
    }

    /// Hears that the hold began or ended: whether that changed what the
    /// Core tells.
    pub fn heard(&mut self) -> bool {
        if let Some(mut wake) = self.wake.as_ref() {
            while matches!(wake.read(&mut [0; 64]), Ok(1..)) {}
        }
        let holds = self.holding.load(Ordering::SeqCst);
        std::mem::replace(&mut self.told, holds) != holds
    }

    /// Whether the computer is kept awake, as the Core tells it.
    pub fn holds(&self) -> bool {
        self.told
    }

    /// Whether any agent of the Core's Terminals works now: told only when
    /// that changes.
    pub fn works(&mut self, works: bool) {
        if works != self.works {
            self.works = works;
            let _ = self.tell.send(Told::Works(works));
        }
    }

    /// Tells again what was told last, for the hold to be as it says: after
    /// a Handoff that did not happen.
    pub fn again(&self) {
        self.ended.store(false, Ordering::SeqCst);
        let _ = self.tell.send(Told::Works(self.works));
    }

    /// Ends the hold at once, before the Core executes another program in
    /// its place, whose number the hold would follow.
    pub fn end(&self) {
        // Set before the hold is taken: what the thread was told and has
        // not done yet holds nothing either.
        self.ended.store(true, Ordering::SeqCst);
        end(self.held.swap(0, Ordering::SeqCst));
        // The thread has it only while it starts or ends it.
        let mut hold = self.hold.lock().unwrap_or_else(PoisonError::into_inner);
        hold.end();
        self.holding.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_core_ends_the_hold_at_once_while_the_tool_is_still_looked_for() {
        // A folder of the PATH that does not answer, as a network's gone
        // stale: the tool is looked for until the test lets it.
        let (answer, asked) = mpsc::channel::<()>();
        let mut keeping = Keeping::finding(
            move || {
                let _ = asked.recv();
                None
            },
            true,
        );
        keeping.works(true);
        std::thread::sleep(Duration::from_millis(100));
        let (done, ended) = mpsc::channel();
        std::thread::scope(|scope| {
            let keeping = &keeping;
            scope.spawn(move || {
                keeping.end();
                let _ = done.send(());
            });
            let ended = ended.recv_timeout(Duration::from_secs(5));
            let _ = answer.send(());
            assert!(ended.is_ok(), "the Core waited for the tool to be found");
        });
    }

    #[test]
    fn the_hold_lasts_while_an_agent_works_and_a_while_after_the_last_one_stopped() {
        let (start, after) = (Instant::now(), Duration::from_secs(60));
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let mut state = State::new(true, after);
        assert!(!state.held && state.wait(at(0)).is_none());
        state.tell(Told::Works(true), at(0));
        assert!(state.held && state.wait(at(0)).is_none());
        // Stopped: held a minute more, and the next turn within it goes on.
        state.tell(Told::Works(false), at(10));
        assert_eq!((state.held, state.wait(at(30))), (true, Some(Duration::from_secs(40))));
        state.tell(Told::Works(true), at(50));
        state.tell(Told::Works(false), at(100));
        state.settle(at(159));
        assert!(state.held);
        state.settle(at(160));
        assert!(!state.held && state.wait(at(160)).is_none());
        // Never: it ends at once, also while one works, and comes back
        // with the setting.
        state.tell(Told::Works(true), at(200));
        state.tell(Told::Allowed(false), at(201));
        assert!(!state.held);
        state.tell(Told::Works(false), at(202));
        state.tell(Told::Works(true), at(203));
        assert!(!state.held);
        state.tell(Told::Allowed(true), at(204));
        assert!(state.held);
        // Turned off with nothing at work: nothing to hold for a minute.
        state.tell(Told::Works(false), at(205));
        state.tell(Told::Allowed(false), at(206));
        assert!(!state.held && state.wait(at(206)).is_none());
    }
}

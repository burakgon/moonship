//! Keeping the computer from idle sleep while agents work: one child, as
//! the system offers it, that holds until it is ended or this program
//! ends; the display sleeps as it does unless `awake-screen = on`. The
//! Core holds while any agent of its Terminals works, and a minute after
//! the last one stopped; with `awake = always` also while a window or a
//! phone follows it (0.31), never with neither; a chat's own program holds
//! while its turn runs, since a chat outlives its Core's update. All as the
//! settings say: `awake = agents | always | off`. The Core tells whether it
//! holds, and how it was told to, to the windows that follow it.
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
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
    crate::settings::current().awake != crate::settings::Awake::Off
}

/// What the settings say now: when, and whether the screen stays on.
fn mode() -> (crate::settings::Awake, bool) {
    let settings = crate::settings::current();
    (settings.awake, settings.awake_screen)
}

/// The tool's arguments, for a hold of this program `me`: the screen kept
/// on too where `screen` is.
fn arguments(screen: bool, me: &str) -> Vec<String> {
    let words: &[&str] = match (cfg!(target_os = "macos"), screen) {
        (true, false) => &["-i", "-w", me],
        (true, true) => &["-d", "-i", "-w", me],
        (false, false) => &["--what=sleep", "--who=Moonship", "--why=An agent is working", "--mode=block", "cat"],
        (false, true) => &["--what=idle:sleep", "--who=Moonship", "--why=An agent is working", "--mode=block", "cat"],
    };
    words.iter().map(|w| (*w).to_owned()).collect()
}

/// A hold on idle sleep, for as long as this program lives at most.
#[derive(Default)]
pub struct Hold {
    child: Option<Child>,
    /// This program's end of what the hold reads, on Linux: when the
    /// program ends, however it ends, its end of the pipe closes, and so
    /// does the hold (caffeinate -w does the same on macOS).
    pipe: Option<UnixStream>,
    /// Whether it keeps the screen on too, as it was started.
    screen: bool,
}

impl Hold {
    /// Holds, if it does not already and the computer has the tool.
    pub fn start(&mut self) {
        if self.child.is_none() {
            self.start_with(tool().as_deref(), mode().1);
        }
    }

    /// Holds with `tool`, found before, if it does not already: the screen
    /// too where `screen` is.
    fn start_with(&mut self, tool: Option<&Path>, screen: bool) {
        if self.child.is_some() {
            return;
        }
        let Some(tool) = tool else { return };
        let (child, pipe) = start(tool, screen);
        (self.child, self.pipe, self.screen) = (child, pipe, screen);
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

/// Starts the tool, holding for this program: in a session of its own, where
/// no terminal is. In that of a chat systemd-inhibit would ask for a password
/// as it is not allowed to hold, as in one that was begun over SSH: in the
/// chat's own Terminal, which nobody reads, at every turn, and each question
/// ended with its turn counts as a sign-in that failed, of which three lock
/// the account.
fn start(tool: &Path, screen: bool) -> (Option<Child>, Option<UnixStream>) {
    let me = std::process::id().to_string();
    let mut command = std::process::Command::new(tool);
    command.args(arguments(screen, &me));
    let mut pipe = None;
    let stdin = if cfg!(target_os = "macos") {
        std::process::Stdio::null()
    } else {
        let Ok((ours, theirs)) = UnixStream::pair() else { return (None, None) };
        pipe = Some(ours);
        std::process::Stdio::from(std::os::fd::OwnedFd::from(theirs))
    };
    command.stdin(stdin).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    crate::sys::own_session(&mut command);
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
    /// Whether any window or phone follows the Core (0.31).
    Followed(bool),
    /// Until when a question that went to a phone is waited for.
    Awaited(Option<Instant>),
    /// What the settings say: when, and whether the screen stays on.
    Mode(crate::settings::Awake, bool),
}

/// Whether the hold is to be on, from what was told and when: on while
/// any agent works and the settings let it, for some time after a question
/// went to a phone, as an answer finds no computer that sleeps, with
/// `always` also while a window or a phone follows the Core, and `after`
/// more once the last of them stopped or left. Never with none of these.
#[derive(Debug, Clone, PartialEq, Eq)]
struct State {
    works: bool,
    followed: bool,
    awaited: Option<Instant>,
    mode: crate::settings::Awake,
    screen: bool,
    after: Duration,
    /// Since when no agent works, while still held.
    stopped: Option<Instant>,
    held: bool,
}

impl State {
    fn new((mode, screen): (crate::settings::Awake, bool), after: Duration) -> Self {
        State { works: false, followed: false, awaited: None, mode, screen, after, stopped: None, held: false }
    }

    fn tell(&mut self, told: Told, now: Instant) {
        match told {
            Told::Works(works) => self.works = works,
            Told::Followed(followed) => self.followed = followed,
            Told::Awaited(until) => self.awaited = until,
            Told::Mode(mode, screen) => (self.mode, self.screen) = (mode, screen),
        }
        self.settle(now);
    }

    /// Whether something wants the hold now, as the setting says.
    fn wanted(&self) -> bool {
        use crate::settings::Awake;
        match self.mode {
            Awake::Off => false,
            Awake::Agents => self.works || self.awaited.is_some(),
            Awake::Always => self.works || self.awaited.is_some() || self.followed,
        }
    }

    fn settle(&mut self, now: Instant) {
        self.awaited = self.awaited.filter(|until| *until > now);
        if self.mode == crate::settings::Awake::Off {
            (self.held, self.stopped) = (false, None);
        } else if self.wanted() {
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
        let ends = self.stopped.filter(|_| self.held).map(|since| since + self.after);
        [ends, self.awaited].into_iter().flatten().min().map(|at| at.saturating_duration_since(now))
    }
}

/// The Core's hold: kept by a thread of its own, so that starting and
/// ending it never waits in the Core's loop, which only tells it whether
/// an agent works. The settings are watched beside it.
pub struct Keeping {
    tell: Sender<Told>,
    works: bool,
    followed: bool,
    /// The second until which a question on a phone is waited for.
    awaited: Option<u64>,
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
    /// How the settings tell it to hold, as the thread last heard (0.31),
    /// and as the Core tells it.
    mode: Arc<AtomicU8>,
    told_mode: u8,
}

/// A setting as the Sidebar's flag tells it: 0 while agents work, 1 always,
/// 2 never.
fn mode_number(mode: crate::settings::Awake) -> u8 {
    match mode {
        crate::settings::Awake::Agents => 0,
        crate::settings::Awake::Always => 1,
        crate::settings::Awake::Off => 2,
    }
}

impl Keeping {
    pub fn start() -> Self {
        let keeping = Keeping::finding(tool, mode());
        // A change to the settings is told at once, also one by hand.
        if let Some(path) = crate::settings::path() {
            let tell = keeping.tell.clone();
            let seen = crate::settings::snapshot(&path);
            let _ = std::thread::Builder::new().name("awake-settings".into()).spawn(move || {
                let _ = crate::settings::watch(&path, seen, || {
                    let (awake, screen) = mode();
                    let _ = tell.send(Told::Mode(awake, screen));
                });
            });
        }
        keeping
    }

    /// The hold, with the tool as `find` finds it: once, on the thread that
    /// holds and before it takes what the Core takes to end the hold, as a
    /// folder of the PATH may be a network's that no longer answers.
    fn finding(find: impl FnOnce() -> Option<PathBuf> + Send + 'static, mode: (crate::settings::Awake, bool)) -> Self {
        let (tell, heard) = mpsc::channel();
        let held = Arc::new(AtomicU32::new(0));
        let hold = Arc::new(Mutex::new(Hold::default()));
        let ended = Arc::new(AtomicBool::new(false));
        let holding = Arc::new(AtomicBool::new(false));
        let (wake, mut waking) = UnixStream::pair().ok().filter(|(ours, theirs)| ours.set_nonblocking(true).and(theirs.set_nonblocking(true)).is_ok()).unzip();
        let after = std::env::var(AFTER).ok().and_then(|ms| ms.parse().ok()).map_or(AFTER_DEFAULT, Duration::from_millis);
        let told_mode = mode_number(mode.0);
        let modes = Arc::new(AtomicU8::new(told_mode));
        let mut state = State::new(mode, after);
        let (pid, keep, stop, holds, as_told) = (held.clone(), hold.clone(), ended.clone(), holding.clone(), modes.clone());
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
                // The screen's setting changed while it holds: held anew so.
                if hold.held() && hold.screen != state.screen {
                    hold.end();
                }
                match (state.held && !stop.load(Ordering::SeqCst), hold.held()) {
                    (true, false) => hold.start_with(tool.as_deref(), state.screen),
                    (false, true) => hold.end(),
                    _ => {}
                }
                pid.store(hold.pid(), Ordering::SeqCst);
                // What holds, as it began or ended, and not as it was to; and
                // how it is told to, once that changed.
                let moved = as_told.swap(mode_number(state.mode), Ordering::SeqCst) != mode_number(state.mode);
                if (holds.swap(hold.held(), Ordering::SeqCst) != hold.held() || moved)
                    && let Some(waking) = &mut waking
                {
                    let _ = waking.write(&[1]);
                }
            }
            keep.lock().unwrap_or_else(PoisonError::into_inner).end();
        });
        Keeping { tell, works: false, followed: false, awaited: None, held, hold, ended, holding, wake, told: false, mode: modes, told_mode }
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
        let mode = self.mode.load(Ordering::SeqCst);
        let moved = std::mem::replace(&mut self.told_mode, mode) != mode;
        (std::mem::replace(&mut self.told, holds) != holds) | moved
    }

    /// Whether the computer is kept awake, as the Core tells it.
    pub fn holds(&self) -> bool {
        self.told
    }

    /// How the settings tell it to hold, as the Sidebar's flag says it:
    /// 0 while agents work, 1 always, 2 never.
    pub fn told_as(&self) -> u8 {
        self.told_mode
    }

    /// Whether any agent of the Core's Terminals works now: told only when
    /// that changes.
    pub fn works(&mut self, works: bool) {
        if works != self.works {
            self.works = works;
            let _ = self.tell.send(Told::Works(works));
        }
    }

    /// Whether any window or phone follows the Core now: told only when
    /// that changes. With `awake = always` it holds while one does.
    pub fn followed(&mut self, followed: bool) {
        if followed != self.followed {
            self.followed = followed;
            let _ = self.tell.send(Told::Followed(followed));
        }
    }

    /// Until which second a question that went to a phone is waited for:
    /// told only when that changes.
    pub fn awaited(&mut self, until: Option<u64>) {
        if until != self.awaited {
            self.awaited = until;
            self.tell_awaited();
        }
    }

    fn tell_awaited(&self) {
        let left = self.awaited.map(|until| Duration::from_secs(until.saturating_sub(crate::core::seconds())));
        let _ = self.tell.send(Told::Awaited(left.map(|left| Instant::now() + left)));
    }

    /// Tells again what was told last, for the hold to be as it says: after
    /// a Handoff that did not happen.
    pub fn again(&self) {
        self.ended.store(false, Ordering::SeqCst);
        let _ = self.tell.send(Told::Works(self.works));
        let _ = self.tell.send(Told::Followed(self.followed));
        self.tell_awaited();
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
            (crate::settings::Awake::Agents, false),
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
            let ended = ended.recv_timeout(crate::patience::PATIENCE);
            let _ = answer.send(());
            assert!(ended.is_ok(), "the Core waited for the tool to be found");
        });
    }

    #[test]
    fn the_hold_lasts_while_an_agent_works_and_a_while_after_the_last_one_stopped() {
        let (start, after) = (Instant::now(), Duration::from_secs(60));
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let mut state = State::new((crate::settings::Awake::Agents, false), after);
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
        state.tell(Told::Mode(crate::settings::Awake::Off, false), at(201));
        assert!(!state.held);
        state.tell(Told::Works(false), at(202));
        state.tell(Told::Works(true), at(203));
        assert!(!state.held);
        state.tell(Told::Mode(crate::settings::Awake::Agents, false), at(204));
        assert!(state.held);
        // Turned off with nothing at work: nothing to hold for a minute.
        state.tell(Told::Works(false), at(205));
        state.tell(Told::Mode(crate::settings::Awake::Off, false), at(206));
        assert!(!state.held && state.wait(at(206)).is_none());
    }

    #[test]
    fn always_holds_only_while_an_agent_works_or_something_follows_the_core_and_ends_a_minute_after_the_last() {
        use crate::settings::Awake;
        let (start, after) = (Instant::now(), Duration::from_secs(60));
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let mut state = State::new((Awake::Always, false), after);
        // A Core alone, with no client and no agent, never holds: also not
        // for a while after it started.
        for second in [0, 1, 60, 3600, 172_800] {
            state.settle(at(second));
            assert!(!state.held && state.wait(at(second)).is_none(), "{second}");
        }
        // A window follows: it holds, with no agent at work.
        state.tell(Told::Followed(true), at(10));
        assert!(state.held);
        // The window left: a minute more, then it ends by itself.
        state.tell(Told::Followed(false), at(20));
        assert_eq!((state.held, state.wait(at(20))), (true, Some(after)));
        state.settle(at(79));
        assert!(state.held);
        state.settle(at(80));
        assert!(!state.held && state.wait(at(80)).is_none());
        // An agent and a window: it holds until the last of both is gone,
        // and a minute after.
        state.tell(Told::Works(true), at(100));
        state.tell(Told::Followed(true), at(101));
        state.tell(Told::Works(false), at(102));
        state.settle(at(500));
        assert!(state.held, "a window still follows");
        state.tell(Told::Followed(false), at(600));
        state.settle(at(660));
        assert!(!state.held);
        // While agents work, a window alone holds nothing.
        state.tell(Told::Mode(Awake::Agents, false), at(700));
        state.tell(Told::Followed(true), at(701));
        assert!(!state.held);
    }

    #[test]
    fn a_question_on_a_phone_holds_until_its_time_or_its_answer_and_never_with_never() {
        use crate::settings::Awake;
        let (start, after) = (Instant::now(), Duration::from_secs(60));
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let mut state = State::new((Awake::Agents, false), after);
        // The agent asks, and its question goes to a phone.
        state.tell(Told::Works(true), at(0));
        state.tell(Told::Works(false), at(10));
        state.tell(Told::Awaited(Some(at(1811))), at(11));
        for second in [70, 600, 1810] {
            state.settle(at(second));
            assert!(state.held, "{second}");
        }
        assert_eq!(state.wait(at(1810)), Some(Duration::from_secs(1)));
        // Nobody answered: a minute more, then it sleeps.
        state.settle(at(1811));
        assert_eq!((state.held, state.wait(at(1811))), (true, Some(after)));
        state.settle(at(1871));
        assert!(!state.held && state.wait(at(1871)).is_none());
        // Answered: the agent works, or it is over as with any other.
        state.tell(Told::Awaited(Some(at(4000))), at(2000));
        assert!(state.held);
        state.tell(Told::Awaited(None), at(2100));
        assert_eq!(state.wait(at(2100)), Some(after));
        state.settle(at(2160));
        assert!(!state.held);
        // Never is never, and nothing is looked at all the time for it.
        state.tell(Told::Mode(Awake::Off, false), at(3000));
        state.tell(Told::Awaited(Some(at(3100))), at(3001));
        assert!(!state.held);
        assert_eq!(state.wait(at(3001)), Some(Duration::from_secs(99)));
        state.settle(at(3100));
        assert_eq!(state.wait(at(3100)), None);
    }

    #[test]
    fn the_screens_setting_picks_the_tools_arguments() {
        let me = "41";
        let (sleep, on) = (arguments(false, me), arguments(true, me));
        if cfg!(target_os = "macos") {
            assert_eq!((sleep.join(" "), on.join(" ")), ("-i -w 41".to_owned(), "-d -i -w 41".to_owned()));
        } else {
            assert!(sleep[0] == "--what=sleep" && on[0] == "--what=idle:sleep" && sleep.last().map(String::as_str) == Some("cat"), "{sleep:?} {on:?}");
        }
    }
}

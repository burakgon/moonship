//! What is to outlive the window is begun apart from it: the Keeper, with the
//! Core and every Terminal below it, the links to other computers, and the
//! chat of an agent in a Terminal, where a message may wait.
//!
//! A session of its own is not enough for that. A system that ends an app as
//! a whole goes by what the app began, whatever session, process group or
//! parent that went on with: macOS by the app's coalition, as with Force Quit
//! from the Dock, and a Linux desktop by the app's unit of systemd's, as where
//! memory runs out (ADR-0068). Only the system begins a process outside: a job
//! of launchd's, a scope of systemd's. Where neither can, it is begun as this
//! process's own child, as each caller does.

#[cfg(target_os = "macos")]
use crate::launchd as system;
use crate::runtime::Runtime;
#[cfg(target_os = "linux")]
use crate::scope as system;
#[cfg(target_os = "macos")]
use std::ffi::CString;
use std::io;
#[cfg(target_os = "macos")]
use std::os::unix::ffi::OsStringExt;
use std::path::Path;
use std::process::Child;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// For tests only: `on` has a lab begin things apart as well.
const SWITCH: &str = "MOONSHIP_TEST_APART";

/// Which process began its own program again to answer for itself: its
/// number, so that no other one takes it for its own.
pub const ITSELF: &str = "MOONSHIP_FOR_ITSELF";

/// How long the system may take: somebody waits for a Terminal. Of two that
/// are begun because it was only slow, one goes on.
pub const PATIENCE: Duration = Duration::from_secs(2);

/// Whether a command of the system's did what it was asked, in time.
pub fn ends_well(begun: io::Result<Child>, until: Instant) -> bool {
    let Ok(mut begun) = begun else { return false };
    loop {
        match begun.try_wait() {
            Ok(Some(end)) => return end.success(),
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(1)),
            _ => break,
        }
    }
    let _ = begun.kill();
    let _ = begun.wait();
    false
}

/// Whether a test asks for it.
pub fn asked() -> bool {
    std::env::var_os(SWITCH).is_some_and(|word| word == "on")
}

/// Begins a command of Moonship's apart from this process, and says whether
/// it runs now. `log` has what it prints.
pub fn begin(runtime: &Runtime, exe: &Path, words: &[&str], log: &Path) -> bool {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    // Whoever gives a runtime folder, as a test does, has what it began among
    // its own processes, to end it with them.
    if (std::env::var_os("MOONSHIP_RUNTIME_DIR").is_some() && !asked()) || runtime.ensure_private().is_err() {
        return false;
    }
    // Two that begin something at the same time each have a name for it.
    let name = format!("{}.{}.{}", words[0], std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
    system::begin(runtime, exe, words, log, &name)
}

/// The same for what stays in the login of this process: what is begun over
/// SSH on a Mac may have to sign in with the agent that came along, and no app
/// is there to be ended as a whole.
pub fn begin_here(exe: &Path, words: &[&str]) -> bool {
    !crate::login::in_the_background() && begin(&Runtime::locate(), exe, words, Path::new("/dev/null"))
}

/// `moonship apart …`, which the system runs there: begins the command as a
/// process of its own, which goes on once this one has ended.
pub fn run(args: &[&str]) -> io::Result<()> {
    system::apart(args)
}

/// Whether this process answers for itself already (`for_itself`).
pub fn is_for_itself() -> bool {
    cfg!(target_os = "macos") && std::env::var(ITSELF).is_ok_and(|pid| pid == std::process::id().to_string())
}

/// Has macOS hold this process responsible for itself and for all that it
/// begins, in place of whoever began it: what the person allows Moonship, as
/// their folders, the network at home or the microphone, holds for what runs
/// in a Terminal and for the ssh of a link, and what is asked is asked in
/// Moonship's name. By itself that is so only while the window lives that began
/// them. Once it has ended, as `moonship apart` has at once, each program
/// answers for itself alone.
///
/// It is said as a program begins, so this process begins its own again, and
/// goes on here only where it did, or cannot: to be called by one that stays,
/// before it has made or read anything.
pub fn for_itself() {
    #[cfg(target_os = "macos")]
    if !is_for_itself()
        && let Ok(exe) = crate::beside::own()
        && let Some(words) = std::iter::once(exe.as_os_str().to_owned()).chain(std::env::args_os().skip(1)).map(|word| CString::new(word.into_vec()).ok()).collect::<Option<Vec<_>>>()
    {
        let why = crate::sys::exec_for_itself(&words[0], &words, &crate::handoff::environment_with(ITSELF, std::process::id()));
        eprintln!("moonship: macOS goes on asking for whoever began this: {why}");
    }
}

/// What a Keeper's or a chat's command began goes on in another process, and
/// the command ends once that listens or has ended: whoever asked for it may
/// look then. A link's is the link, and so is what holds the road.
pub fn once_begun(mut begun: Child, word: &str) -> io::Result<()> {
    if matches!(word, "bridge" | "link") { Ok(()) } else { begun.wait().map(drop) }
}

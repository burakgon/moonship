//! That the person wrote here, told to this computer's Core: every list of
//! theirs goes by when they last did. A thread does it, for the chat to wait
//! on nothing.
use std::path::Path;

/// Tells it of the Terminal the chat with its socket at `path` is in, or
/// follows. A chat in no Terminal has nobody to tell.
pub fn tell(path: &Path) {
    let Some(terminal) = terminal(path) else { return };
    let told = move || ask(vec!["wrote".into(), terminal.to_string()]);
    let _ = std::thread::Builder::new().name("wrote".into()).spawn(told);
}

/// The Terminal its socket is named by.
pub(super) fn terminal(path: &Path) -> Option<u32> {
    path.file_stem()?.to_str()?.parse().ok()
}

/// Asks this computer's Core for something of its lists. Asked again for two
/// seconds, as a newer Core may be taking the place of the one there; one that
/// does not know the words refuses them, and nothing more comes of that.
#[cfg(not(test))]
pub(super) fn ask(words: Vec<String>) {
    use crate::sys::Waits as _;
    use crate::wire::{MAX_FRAME, Reply, Request, receive, send};
    use std::time::{Duration, Instant};
    const MOST: Duration = Duration::from_secs(2);
    let word = Request::List(words).encode();
    let until = Instant::now() + MOST;
    loop {
        let answer = crate::cli::local_connection(false).ok().flatten().and_then(|mut core| {
            core.writes_within(Some(MOST)).and_then(|()| core.reads_within(Some(MOST))).ok()?;
            send(&mut core, &word).ok()?;
            Reply::decode(&receive(&mut core, MAX_FRAME).ok()?)
        });
        if answer.is_some() || Instant::now() >= until {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A test's chat has no Core, and must not find the person's own.
#[cfg(test)]
pub(super) fn ask(_: Vec<String>) {}

//! That the person wrote here, told to this computer's Core: every list of
//! theirs goes by when they last did. A thread does it, for the chat to wait
//! on nothing.
use std::path::Path;

/// Tells it of the Terminal the chat with its socket at `path` is in, or
/// follows. A chat in no Terminal has nobody to tell. Asked again for two
/// seconds, as a newer Core may be taking the place of the one there; one of
/// before 0.50 refuses it, and nothing more comes of that.
#[cfg(not(test))]
pub fn tell(path: &Path) {
    use crate::wire::{MAX_FRAME, Reply, Request, receive, send};
    use std::time::{Duration, Instant};
    const MOST: Duration = Duration::from_secs(2);
    let Some(terminal) = path.file_stem().and_then(|name| name.to_str()?.parse::<u32>().ok()) else { return };
    let told = move || {
        let word = Request::List(vec!["wrote".into(), terminal.to_string()]).encode();
        let until = Instant::now() + MOST;
        loop {
            let answer = crate::cli::local_connection(false).ok().flatten().and_then(|mut core| {
                core.set_write_timeout(Some(MOST)).and_then(|()| core.set_read_timeout(Some(MOST))).ok()?;
                send(&mut core, &word).ok()?;
                Reply::decode(&receive(&mut core, MAX_FRAME).ok()?)
            });
            if answer.is_some() || Instant::now() >= until {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    let _ = std::thread::Builder::new().name("wrote".into()).spawn(told);
}

/// A test's chat has no Core, and must not find the person's own.
#[cfg(test)]
pub fn tell(_: &Path) {}

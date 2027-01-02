//! `moonship picture`: has the App that runs take a picture for one's
//! message, as Add Window to Chat… in its menu does. No desktop of Linux's
//! lets an app hold a key of every other's, but each gives a key of its
//! person's to a command: this one. The desktop asks what is to be on the
//! picture, so whoever runs this has none by it.

#[cfg(target_os = "linux")]
pub use here::{asked, listen};

pub fn run() -> Result<(), String> {
    #[cfg(target_os = "linux")]
    return here::ask();
    #[cfg(not(target_os = "linux"))]
    Err("moonship picture is for Linux. On a Mac, turn on “Add a window from every app” in Settings › Chat: its keys do this in every app.".into())
}

#[cfg(target_os = "linux")]
mod here {
    use crate::sys::Waits as _;
    use crate::{runtime::Runtime, sys};
    use std::io::{self, Read, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    /// What is asked, and what the App answers once it knows.
    const ASKS: &[u8] = b"picture\n";
    const HEARD: &[u8] = b"heard\n";
    /// How long either side waits for the other.
    const PATIENCE: Duration = Duration::from_secs(3);

    /// Somebody asked for a picture, and no window has begun one yet.
    static ASKED: AtomicBool = AtomicBool::new(false);

    fn socket() -> std::path::PathBuf {
        Runtime::locate().dir.join("picture.sock")
    }

    pub fn ask() -> Result<(), String> {
        const NOBODY: &str = "Moonship is not open. Open it, and this puts a picture of a window into your message.";
        let mut app = UnixStream::connect(socket()).map_err(|_| NOBODY)?;
        let asked = || -> io::Result<bool> {
            app.reads_within(Some(PATIENCE))?;
            app.writes_within(Some(PATIENCE))?;
            app.write_all(ASKS)?;
            app.shutdown(std::net::Shutdown::Write)?;
            let mut answer = Vec::new();
            app.take(HEARD.len() as u64).read_to_end(&mut answer)?;
            Ok(answer == HEARD)
        };
        match { asked }() {
            Ok(true) => Ok(()),
            Ok(false) => Err("Moonship did not take that: it may be about to close.".into()),
            Err(e) => Err(format!("Moonship does not answer: {e}")),
        }
    }

    /// Whether somebody asked since the last time this was looked at.
    pub fn asked() -> bool {
        ASKED.swap(false, Ordering::Relaxed)
    }

    /// Hears those who ask, as long as this App runs, and `wake`s its window
    /// for each. The first App of this person's that runs has it.
    pub fn listen(wake: impl Fn() + Send + 'static) -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let path = socket();
        let lock = std::fs::File::options().create(true).truncate(false).write(true).open(path.with_extension("lock"))?;
        if !sys::try_lock(&lock)? {
            return Err(io::Error::other("another one has it"));
        }
        if let Err(e) = std::fs::remove_file(&path)
            && e.kind() != io::ErrorKind::NotFound
        {
            return Err(e);
        }
        let listener = UnixListener::bind(&path)?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        std::thread::Builder::new().name("picture".into()).spawn(move || {
            let _held = lock;
            while let Ok((mut stream, _)) = listener.accept() {
                if hears(&mut stream).is_ok_and(|asked| asked) {
                    ASKED.store(true, Ordering::Relaxed);
                    wake();
                }
            }
        })?;
        Ok(())
    }

    fn hears(stream: &mut UnixStream) -> io::Result<bool> {
        stream.reads_within(Some(PATIENCE))?;
        stream.writes_within(Some(PATIENCE))?;
        let mut asks = [0; ASKS.len()];
        stream.read_exact(&mut asks)?;
        let asked = asks == *ASKS;
        if asked {
            stream.write_all(HEARD)?;
        }
        Ok(asked)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn only_who_asks_for_a_picture_is_heard() {
            for (says, heard) in [(ASKS, true), (b"pictures".as_slice(), false), (b"pic".as_slice(), false)] {
                let (mut app, mut other) = UnixStream::pair().unwrap();
                other.write_all(says).unwrap();
                other.shutdown(std::net::Shutdown::Write).unwrap();
                assert_eq!(hears(&mut app).unwrap_or(false), heard);
                drop(app);
                let mut answer = Vec::new();
                other.read_to_end(&mut answer).unwrap();
                assert_eq!(answer == HEARD, heard);
            }
        }
    }
}

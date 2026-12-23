//! A file an agent names in a chat, pressed (0.31): a picture the chat
//! shows opens large in the chat; a file of the chat's folder opens in
//! Files; another file of this computer opens as text, never by the program
//! the system would hand it to; a folder shows in its own folder; one that
//! is not there says so in words. A recording an agent made is played by the
//! system. Nothing is ever run, nor fetched.

use super::view::{Talk, Want};
use std::time::Duration;

/// How long a file pressed may take to be looked at: one on a mount that
/// does not answer is said to be out of reach, and the window goes on.
const LOOK_MOST: Duration = Duration::from_millis(300);

/// What a file pressed is, as far as it was looked at in time.
enum Found {
    Gone,
    Late,
    Folder,
    Picture,
    File,
}

/// What `look` finds, on a thread of its own, if it does within a moment.
fn in_time<T: Send + 'static>(look: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tell, heard) = std::sync::mpsc::channel();
    let looks = std::thread::Builder::new().name("chat-file-pressed".into()).spawn(move || {
        let _ = tell.send(look());
    });
    looks.ok()?;
    heard.recv_timeout(LOOK_MOST).ok()
}

/// Looks at the file at `path`, for a moment.
fn look_at(path: &str) -> Found {
    let path = path.to_owned();
    let found = in_time(move || match std::fs::metadata(&path) {
        Err(_) => Found::Gone,
        Ok(meta) if meta.is_dir() => Found::Folder,
        Ok(meta) if !meta.is_file() => Found::File,
        Ok(_) => {
            use std::io::Read;
            let mut head = Vec::with_capacity(32 << 10);
            let read = std::fs::File::open(&path).and_then(|file| file.take(32 << 10).read_to_end(&mut head));
            if read.is_ok() && crate::chat::pictures::facts(&head).is_some() { Found::Picture } else { Found::File }
        }
    });
    found.unwrap_or(Found::Late)
}

/// Whether a file's name is one of a recording.
fn film(path: &std::path::Path) -> bool {
    path.extension().and_then(|kind| kind.to_str()).is_some_and(|kind| ["mp4", "m4v", "mov", "webm"].contains(&kind.to_ascii_lowercase().as_str()))
}

impl Talk {
    /// The picture of an item that is the file at `path`, by its number:
    /// one of another computer named with `~` by the rest of its path.
    fn picture_of_file(&self, path: &str) -> Option<(String, usize)> {
        let same = |file: &str| match path.strip_prefix('~') {
            Some(rest) => file.ends_with(rest),
            None => file == path,
        };
        self.conv.items.iter().rev().find_map(|item| {
            let n = item.j.arr(if item.kind == "user" { "files" } else { "pictures" }).iter().position(|p| p.str("file").is_some_and(same))?;
            Some((item.id.clone(), n))
        })
    }

    /// The chat's folder, with no slash at its end: empty where it tells none.
    fn folder(&self) -> &str {
        self.conv.hello.str("folder").unwrap_or_default().trim_end_matches('/')
    }

    /// The path from the chat's folder of a file named from there, or by its
    /// whole path and in it.
    fn inside<'a>(&self, path: &'a str) -> Option<&'a str> {
        if !path.starts_with(['/', '~']) {
            return Some(path);
        }
        let folder = self.folder();
        path.strip_prefix(folder)?.strip_prefix('/').filter(|_| !folder.is_empty())
    }

    /// The whole path of a file the agent named, and whether a press on it
    /// opens it.
    pub(super) fn file_named(&self, path: &str) -> (String, bool) {
        let folder = self.folder();
        let whole = if folder.is_empty() || path.starts_with(['/', '~']) { path.to_owned() } else { format!("{folder}/{path}") };
        (whole, !self.route.remote() || self.inside(path).is_some() || self.picture_of_file(path).is_some())
    }

    /// A recording an agent made on this computer, pressed: the system plays
    /// it. An agent chose its name, and the system runs what is no film: so
    /// it is where the name leads that counts, and anything else but a film
    /// there shows in its folder.
    pub(super) fn play(&mut self, path: &str) {
        if self.route.remote() || !path.starts_with('/') {
            return;
        }
        let named = path.to_owned();
        match in_time(move || std::fs::canonicalize(named).and_then(|real| Ok((real.metadata()?.is_file(), real)))) {
            None => self.composer.warning = Some("The recording could not be reached: its disk does not answer.".to_owned()),
            Some(Err(_)) => self.composer.warning = Some("The recording is no longer there.".to_owned()),
            Some(Ok((file, real))) => {
                let whole = real.to_string_lossy().into_owned();
                self.wants.push(if file && film(&real) { Want::Read(whole) } else { Want::Show(whole) });
            }
        }
    }

    /// A path to a file, pressed in what the agent said.
    pub(super) fn press_file(&mut self, path: &str, line: usize) {
        let remote = self.route.remote();
        let whole = match path.strip_prefix("~/") {
            Some(rest) if !remote => match std::env::var("HOME") {
                Ok(home) if !home.is_empty() => format!("{}/{rest}", home.trim_end_matches('/')),
                _ => path.to_owned(),
            },
            _ => path.to_owned(),
        };
        // A picture the chat shows: large, wherever its file is.
        if let Some((id, n)) = self.picture_of_file(&whole) {
            return self.look(&id, n);
        }
        if let Some(inside) = self.inside(&whole) {
            return self.wants.push(Want::File(self.terminal, inside.to_owned(), line));
        }
        let name = whole.rsplit('/').next().unwrap_or_default().to_owned();
        // A file of another computer outside its chat's folder is that
        // computer's: it is not reached from here.
        if remote {
            self.composer.warning = Some(format!("{name} is outside this chat's folder on {}: it cannot be opened from here.", self.route.name()));
            return;
        }
        if !whole.starts_with('/') {
            return;
        }
        match look_at(&whole) {
            Found::Gone => self.composer.warning = Some(format!("{name} is no longer there.")),
            Found::Late => self.composer.warning = Some(format!("{name} could not be reached: its disk does not answer.")),
            Found::Folder | Found::Picture => self.wants.push(Want::Show(whole)),
            Found::File => self.wants.push(Want::Text(whole)),
        }
    }
}

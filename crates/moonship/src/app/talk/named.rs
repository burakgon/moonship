//! A file an agent names in a chat, pressed (0.31): a picture the chat
//! shows opens large in the chat; a file of the chat's folder opens in
//! Files; another file of this computer opens as text, never by the program
//! the system would hand it to; a folder shows in its own folder; one that
//! is not there says so in words. Nothing is ever run, nor fetched.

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

/// Looks at the file at `path`, on a thread of its own, for a moment.
fn look_at(path: &str) -> Found {
    let (tell, heard) = std::sync::mpsc::channel();
    let path = path.to_owned();
    let looked = std::thread::Builder::new().name("chat-file-pressed".into()).spawn(move || {
        let found = match std::fs::metadata(&path) {
            Err(_) => Found::Gone,
            Ok(meta) if meta.is_dir() => Found::Folder,
            Ok(meta) if !meta.is_file() => Found::File,
            Ok(_) => {
                use std::io::Read;
                let mut head = Vec::with_capacity(32 << 10);
                let read = std::fs::File::open(&path).and_then(|file| file.take(32 << 10).read_to_end(&mut head));
                if read.is_ok() && crate::chat::pictures::facts(&head).is_some() { Found::Picture } else { Found::File }
            }
        };
        let _ = tell.send(found);
    });
    if looked.is_err() {
        return Found::Late;
    }
    heard.recv_timeout(LOOK_MOST).unwrap_or(Found::Late)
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

    /// A path to a file, pressed in what the agent said.
    pub(super) fn press_file(&mut self, path: &str, line: usize) {
        let folder = self.conv.hello.str("folder").unwrap_or_default().trim_end_matches('/').to_owned();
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
        match whole.strip_prefix(&format!("{folder}/")).filter(|_| !folder.is_empty()) {
            Some(inside) => return self.wants.push(Want::File(self.terminal, inside.to_owned(), line)),
            None if !whole.starts_with('/') && !whole.starts_with('~') => return self.wants.push(Want::File(self.terminal, whole, line)),
            None => {}
        }
        // A file of another computer outside its chat's folder is that
        // computer's: it is not reached from here.
        if remote || !whole.starts_with('/') {
            return;
        }
        let name = whole.rsplit('/').next().unwrap_or_default().to_owned();
        match look_at(&whole) {
            Found::Gone => self.composer.warning = Some(format!("{name} is no longer there.")),
            Found::Late => self.composer.warning = Some(format!("{name} could not be reached: its disk does not answer.")),
            Found::Folder | Found::Picture => self.wants.push(Want::Show(whole)),
            Found::File => self.wants.push(Want::Text(whole)),
        }
    }
}

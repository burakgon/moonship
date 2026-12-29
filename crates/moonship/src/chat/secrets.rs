//! Keys and passwords a person gives an agent beside their conversation. Each
//! lies in a file of its own that only their account reads, on the computer
//! where the agent runs, and the agent is told where: its commands read it
//! there. Everywhere else, in the conversation, its record, what clients are
//! told and what is written down of any of it, there is its name alone.
//!
//! The files are in the runtime folder, which the system empties as the
//! computer starts and which on Linux is in memory: by the Terminal whose
//! agent they are for, and there by what gave them, a card or a message, so
//! that a second key of one name does not take the first one's place. They
//! are gone after a day, and with the conversation: the Core lets go of them
//! as the Terminal closes and as the agent leaves it.
//!
//! It is no wall against a program of the same account: what the agent can
//! read, that can too.

pub mod ask;
pub mod forms;
pub mod start;

use crate::runtime::Runtime;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How long a key is kept.
const KEPT: Duration = Duration::from_secs(24 * 60 * 60);
/// How far a clock may have gone back before a file of later than now counts
/// as old: nobody can tell its age then.
const SKEW: Duration = Duration::from_secs(60);
/// The longest value and the longest name.
pub const VALUE_MAX: usize = 4096;
pub const NAME_MAX: usize = 64;
/// Why a value longer than that is not kept.
pub const TOO_LONG: &str = "It is too long: up to 4,096 letters are kept.";

/// Whether a shell takes `name` for a variable: it is what a key is called
/// among the agent's commands, and its file.
pub fn valid_name(name: &str) -> bool {
    let first = name.bytes().next().is_some_and(|c| c.is_ascii_alphabetic() || c == b'_');
    first && name.len() <= NAME_MAX && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

/// The name of what a person calls `title`: "npm token" is NPM_TOKEN. None
/// where nothing of it can be one.
pub fn name_of(title: &str) -> Option<String> {
    let mut name = String::new();
    for c in title.chars() {
        if c.is_ascii_alphanumeric() {
            name.push(c.to_ascii_uppercase());
        } else if !name.is_empty() && !name.ends_with('_') {
            name.push('_');
        }
    }
    let name = if name.starts_with(|c: char| c.is_ascii_digit()) { format!("_{name}") } else { name };
    let name = name.chars().take(NAME_MAX).collect::<String>();
    let name = name.trim_end_matches('_');
    valid_name(name).then(|| name.to_owned())
}

/// What is kept of what was typed or pasted: without the blanks around it,
/// which come along as something is copied. Why it cannot be kept, in words
/// that say nothing of it.
pub fn value(typed: &str) -> Result<&str, &'static str> {
    let value = typed.trim();
    if value.is_empty() {
        Err("Nothing was given.")
    } else if value.contains(['\n', '\r']) {
        Err("It has more than one line, and only one of a single line is kept. Save it in a file and tell the agent where that is.")
    } else if value.chars().any(char::is_control) {
        Err("It has a sign in it that nobody can type. Copy it again.")
    } else if value.len() > VALUE_MAX {
        Err(TOO_LONG)
    } else {
        Ok(value)
    }
}

/// The keys given to the agent of one Terminal.
#[derive(Debug, Clone, Default)]
pub struct Store(Option<PathBuf>);

impl Store {
    /// Those of Terminal `terminal`, by its number or whatever its chat is
    /// told by.
    pub fn of(terminal: &str) -> Store {
        let plain = !terminal.is_empty() && terminal.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-');
        Store(plain.then(|| all(&Runtime::locate().dir).join(terminal)))
    }

    #[cfg(test)]
    pub fn at(folder: PathBuf) -> Store {
        Store(Some(folder))
    }

    /// Where the key `name` lies, or would, that `by` gave: the id of a card
    /// or of a message. Always the same for the same two.
    pub fn path(&self, by: &str, name: &str) -> Option<PathBuf> {
        Some(self.folder(by)?.join(name))
    }

    fn folder(&self, by: &str) -> Option<PathBuf> {
        let short: String = crate::sys::sha256(by.as_bytes()).iter().take(6).map(|b| format!("{b:02x}")).collect();
        Some(self.0.as_ref()?.join(short))
    }

    /// Keeps `all`, each by its name, as given by `by`: every one of them, or
    /// none and why. What `by` gave before under the same names is replaced.
    pub fn keep(&self, by: &str, all: &[(String, String)]) -> Result<(), String> {
        let folder = self.folder(by).ok_or("This chat can keep no key.")?;
        for (name, typed) in all {
            if !valid_name(name) {
                return Err("A key’s name is letters, digits and underscores.".into());
            }
            value(typed)?;
        }
        Runtime::locate().ensure_private().map_err(why)?;
        let kept = self.write(&folder, all).map_err(why);
        if kept.is_err() {
            self.forget(by);
        }
        kept
    }

    fn write(&self, folder: &Path, all: &[(String, String)]) -> io::Result<()> {
        let (Some(terminal), Some(root)) = (folder.parent(), folder.parent().and_then(Path::parent)) else { return Err(io::ErrorKind::NotFound.into()) };
        for folder in [root, terminal, folder] {
            private(folder)?;
        }
        for (name, typed) in all {
            let (fresh, to) = (folder.join(format!(".{name}.new")), folder.join(name));
            // One left by a program that was killed as it wrote. The new one
            // is made here and nowhere a link leads.
            let _ = fs::remove_file(&fresh);
            let mut file: File = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&fresh)?;
            file.write_all(value(typed).unwrap_or_default().as_bytes())?;
            drop(file);
            fs::rename(&fresh, &to)?;
        }
        Ok(())
    }

    /// Whether the key `name` that `by` gave is still there.
    pub fn has(&self, by: &str, name: &str) -> bool {
        self.path(by, name).is_some_and(|path| path.symlink_metadata().is_ok_and(|meta| meta.is_file()))
    }

    /// Lets go of what `by` gave.
    pub fn forget(&self, by: &str) {
        if let Some(folder) = self.folder(by) {
            let _ = fs::remove_dir_all(folder);
        }
    }

    /// Lets go of all of it: another conversation begins in the Terminal.
    pub fn end(&self) {
        if let Some(folder) = &self.0 {
            remove(folder);
        }
    }
}

/// The folder of all of them.
fn all(runtime: &Path) -> PathBuf {
    runtime.join("secrets")
}

/// A folder of this account's alone, made where there is none. One that is a
/// link, somebody else's or open to others is none.
fn private(folder: &Path) -> io::Result<()> {
    match DirBuilder::new().mode(0o700).create(folder) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    let meta = folder.symlink_metadata()?;
    if meta.is_dir() && meta.uid() == crate::sys::uid() && meta.permissions().mode() & 0o077 == 0 {
        Ok(())
    } else {
        Err(io::ErrorKind::PermissionDenied.into())
    }
}

/// Why a file could not be made, in words that name neither it nor its key.
fn why(error: io::Error) -> String {
    match error.kind() {
        _ if crate::sys::is_full(&error) => "The disk of the computer where the agent runs is full.".into(),
        io::ErrorKind::PermissionDenied => "Moonship’s folder on the computer where the agent runs is not this account’s alone.".into(),
        kind => format!("It could not be kept: {kind}."),
    }
}

/// The runtime folder whose keys this Core lets go of: none in a test that
/// would find the one of the Moonship a person works in here.
pub fn runtime() -> Option<PathBuf> {
    let dir = Runtime::locate().dir;
    #[cfg(test)]
    if crate::runtime::account_dir().is_some_and(|theirs| crate::runtime::same_place(&theirs, &dir)) {
        return None;
    }
    Some(dir)
}

/// The Core's word that the conversation in Terminal `terminal` is over.
pub fn ends(runtime: &Path, terminal: u32) {
    remove(&all(runtime).join(terminal.to_string()));
}

/// The Core has begun, with the Terminals `live`: whatever is of another one
/// was left as a Core was killed or the computer went off.
pub fn begins(runtime: &Path, live: &[u32]) {
    for (path, name) in entries(&all(runtime)) {
        if !name.parse::<u32>().is_ok_and(|id| live.contains(&id)) {
            remove(&path);
        }
    }
}

/// Lets go of what was given more than a day before `now`.
pub fn sweep(runtime: &Path, now: SystemTime) {
    for (terminal, _) in entries(&all(runtime)) {
        for (given, _) in entries(&terminal) {
            let at = given.symlink_metadata().and_then(|meta| meta.modified());
            let old = at.map_or(true, |at| match now.duration_since(at) {
                Ok(age) => age > KEPT,
                Err(ahead) => ahead.duration() > SKEW,
            });
            if old {
                remove(&given);
            }
        }
        // Empty ones alone go by this.
        let _ = fs::remove_dir(terminal);
    }
}

fn entries(folder: &Path) -> Vec<(PathBuf, String)> {
    // A link in place of a folder of ours is not looked into.
    if !folder.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
        return Vec::new();
    }
    let found = fs::read_dir(folder).into_iter().flatten().flatten();
    found.map(|entry| (entry.path(), entry.file_name().to_string_lossy().into_owned())).collect()
}

/// Takes away a folder with what is in it, or a file or link in its place,
/// never what a link leads to.
fn remove(path: &Path) {
    if fs::remove_dir_all(path).is_err() {
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "npm_Qx7TzLm20PaWcVb8RkYe41HsNdUfGiJo35Mn";

    /// A runtime folder of a test's own.
    fn runtime(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("ms-secrets-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        DirBuilder::new().recursive(true).mode(0o700).create(&folder).unwrap();
        folder
    }

    fn one(name: &str, value: &str) -> Vec<(String, String)> {
        vec![(name.to_owned(), value.to_owned())]
    }

    fn mode(path: &Path) -> u32 {
        path.symlink_metadata().unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn a_key_lies_in_a_file_only_its_account_reads() {
        let root = runtime("kept");
        let store = Store::at(all(&root).join("4"));
        store.keep("card-1", &one("NPM_TOKEN", &format!(" {KEY}\n"))).unwrap();
        let path = store.path("card-1", "NPM_TOKEN").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), KEY, "without what a copy brings along");
        assert_eq!(mode(&path), 0o600);
        for folder in [path.parent().unwrap(), path.parent().unwrap().parent().unwrap(), &all(&root)] {
            assert_eq!(mode(folder), 0o700, "{}", folder.display());
        }
        // Another card's key of the same name leaves this one alone.
        store.keep("card-2", &one("NPM_TOKEN", "another")).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), KEY);
        assert!(store.has("card-1", "NPM_TOKEN") && !store.has("card-1", "OTHER") && !store.has("card-3", "NPM_TOKEN"));
        store.forget("card-1");
        assert!(!store.has("card-1", "NPM_TOKEN") && store.has("card-2", "NPM_TOKEN"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_link_leads_no_key_away() {
        let root = runtime("links");
        let elsewhere = runtime("links-to");
        let store = Store::at(all(&root).join("4"));
        let link = |to: &Path, at: &Path| std::os::unix::fs::symlink(to, at).unwrap();
        // The folder of all of them, of the Terminal, of the card.
        link(&elsewhere, &all(&root));
        assert!(store.keep("card", &one("KEY", KEY)).is_err());
        fs::remove_file(all(&root)).unwrap();
        private(&all(&root)).unwrap();
        link(&elsewhere, &all(&root).join("4"));
        assert!(store.keep("card", &one("KEY", KEY)).is_err());
        fs::remove_file(all(&root).join("4")).unwrap();
        // The file itself, and the one it is written as.
        store.keep("card", &one("KEY", "first")).unwrap();
        let (path, there) = (store.path("card", "KEY").unwrap(), elsewhere.join("taken"));
        fs::write(&there, "theirs").unwrap();
        fs::remove_file(&path).unwrap();
        link(&there, &path);
        link(&there, &path.with_file_name(".KEY.new"));
        store.keep("card", &one("KEY", KEY)).unwrap();
        assert_eq!((fs::read_to_string(&there).unwrap().as_str(), fs::read_to_string(&path).unwrap().as_str()), ("theirs", KEY));
        assert!(path.symlink_metadata().unwrap().is_file());
        // What is let go of is the link, never what it leads to.
        fs::remove_dir_all(all(&root).join("4")).unwrap();
        link(&elsewhere, &all(&root).join("4"));
        ends(&root, 4);
        begins(&root, &[]);
        assert!(there.is_file() && fs::read_dir(all(&root)).unwrap().count() == 0);
        // One open to others is not used.
        fs::set_permissions(all(&root), fs::Permissions::from_mode(0o755)).unwrap();
        assert!(store.keep("card", &one("KEY", KEY)).is_err_and(|why| !why.contains(KEY)));
        let _ = (fs::remove_dir_all(root), fs::remove_dir_all(elsewhere));
    }

    #[test]
    fn all_are_kept_or_none_and_the_words_that_say_why_not_hold_no_key() {
        let root = runtime("none");
        let store = Store::at(all(&root).join("4"));
        let two = |second: &str| vec![("USER".to_owned(), "ada".to_owned()), ("PASSWORD".to_owned(), second.to_owned())];
        for (value, says) in [
            ("one\ntwo", "It has more than one line, and only one of a single line is kept. Save it in a file and tell the agent where that is."),
            ("  \n", "Nothing was given."),
            ("a\u{7}b", "It has a sign in it that nobody can type. Copy it again."),
            (&"x".repeat(VALUE_MAX + 1), "It is too long: up to 4,096 letters are kept."),
        ] {
            assert_eq!(store.keep("card", &two(value)).unwrap_err(), says);
            assert!(!store.has("card", "USER"));
        }
        assert!(store.keep("card", &one("../KEY", KEY)).is_err());
        assert!(Store::default().keep("card", &one("KEY", KEY)).is_err());
        assert!(Store::of("../4").0.is_none() && Store::of("").0.is_none());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn keys_go_after_a_day_with_their_terminal_and_as_the_core_begins() {
        let root = runtime("swept");
        let store = |terminal: u32| Store::at(all(&root).join(terminal.to_string()));
        for terminal in [4, 5, 6] {
            store(terminal).keep("card", &one("KEY", KEY)).unwrap();
        }
        let now = SystemTime::now();
        sweep(&root, now + KEPT - SKEW);
        assert!(store(4).has("card", "KEY"));
        ends(&root, 4);
        assert!(!store(4).has("card", "KEY") && store(5).has("card", "KEY"));
        // Of 6 nothing is known any more.
        fs::write(all(&root).join("stray"), KEY).unwrap();
        begins(&root, &[5, 9]);
        assert!(store(5).has("card", "KEY") && !store(6).has("card", "KEY") && !all(&root).join("stray").exists());
        sweep(&root, now + KEPT + SKEW);
        assert!(!store(5).has("card", "KEY"));
        assert_eq!(fs::read_dir(all(&root)).unwrap().count(), 0, "no empty folder stays");
        // A clock that went back tells no age: such a one is not kept for
        // ever.
        store(5).keep("card", &one("KEY", KEY)).unwrap();
        sweep(&root, now - KEPT);
        assert!(!store(5).has("card", "KEY"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_name_is_one_a_shell_takes() {
        for (title, name) in [
            ("npm token", Some("NPM_TOKEN")),
            ("App Store Connect: key id", Some("APP_STORE_CONNECT_KEY_ID")),
            ("2FA code", Some("_2FA_CODE")),
            ("  parola (şifre) ", Some("PAROLA_IFRE")),
            ("密码", None),
            ("", None),
        ] {
            assert_eq!(name_of(title).as_deref(), name, "{title}");
        }
        assert!(name_of(&"long ".repeat(40)).is_some_and(|name| name.len() <= NAME_MAX && valid_name(&name)));
        assert!(valid_name("_a1") && !valid_name("1a") && !valid_name("a-b") && !valid_name("") && !valid_name(&"a".repeat(65)));
    }
}

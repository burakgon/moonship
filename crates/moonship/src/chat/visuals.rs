//! Pages an agent draws into its answers: a chart, a table that sorts, a
//! mock-up, each an HTML file the agent writes and names on a line of its
//! own, `::moonship-visual{file="latency-7c1e.html" title="Latency"}`.
//!
//! Each conversation has a folder for its pages in the state folder,
//! `<state>/visuals/<agent>-<session>`, for its owner alone. Claude Code
//! learns of it by Moonship's mod (`extensions/claude/skills/visuals`), which
//! asks for it here as the skill is read: `moonship hook visuals`. A file
//! that lies directly in there may be written without asking anybody, and
//! nothing else is: whether one does is judged here alone. Nothing of all
//! this stands in an answer's way: where a folder cannot be made there is no
//! page, and the words remain.
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Component, Path, PathBuf};

/// Their folders' own, in a state folder.
const FOLDER: &str = "visuals";

/// `moonship hook visuals AGENT SESSION [FILE]`: makes the folder for the
/// pages of a conversation and says it; with a file, only where that one may
/// be written there without a question. Whether there is anything to say.
pub fn hook(args: &[&str]) -> bool {
    let (agent, session, file) = match args {
        [agent, session] => (agent, session, None),
        [agent, session, file] => (agent, session, Some(Path::new(file))),
        _ => return false,
    };
    let Some(folder) = state().and_then(|state| made(&state, agent, session)) else { return false };
    if file.is_some_and(|file| !takes(&folder, file)) {
        return false;
    }
    println!("{}", folder.display());
    true
}

/// The state folder of the Moonship whose Terminal this runs in: the one its
/// mod for Claude Code lies in, which is all a program of that Terminal is
/// told of it. Without the mod the person's own.
fn state() -> Option<PathBuf> {
    let named = std::env::var(crate::claude::mods::NAMED).unwrap_or_default();
    let ours = named.split(':').rev().map(Path::new).find(|folder| folder.is_absolute() && folder.ends_with(crate::claude::mods::FOLDER));
    ours.and_then(Path::parent).map(Path::to_path_buf).or_else(super::state_folder)
}

/// Whether `s` may stand in the name of a folder here.
fn plain(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// The folder for the pages of `session` of `agent`, made in `state` where it
/// is not there yet.
fn made(state: &Path, agent: &str, session: &str) -> Option<PathBuf> {
    if !plain(agent) || !plain(session) {
        return None;
    }
    let all = state.join(FOLDER);
    let folder = all.join(format!("{agent}-{session}"));
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder).ok()?;
    (own(&all) && own(&folder)).then_some(folder)
}

/// Whether `folder` is one, of this person's and no link to another.
fn own(folder: &Path) -> bool {
    std::fs::symlink_metadata(folder).is_ok_and(|m| m.is_dir() && m.uid() == crate::sys::uid())
}

/// Whether `file` lies directly in `folder` and writing it changes nothing
/// elsewhere: it is not there yet, or a plain file with this one name.
fn takes(folder: &Path, file: &Path) -> bool {
    let named = |name: &str| !name.starts_with('.') && !name.chars().any(char::is_control);
    let whole = file.components().all(|part| matches!(part, Component::RootDir | Component::Normal(_)));
    if !whole || file.parent() != Some(folder) || !file.file_name().and_then(std::ffi::OsStr::to_str).is_some_and(named) {
        return false;
    }
    match std::fs::symlink_metadata(file) {
        Ok(there) => there.is_file() && there.nlink() == 1,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of the test's own, gone with it.
    struct Lab(PathBuf);

    impl Drop for Lab {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn lab(name: &str) -> Lab {
        let folder = std::env::temp_dir().join(format!("ms-visuals-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        Lab(folder)
    }

    const SESSION: &str = "0b9f7c1e-1111-4222-8333-444455556666";

    #[test]
    fn a_conversation_has_a_folder_of_its_own_for_its_owner_alone() {
        let lab = lab("folder");
        let state = lab.0.join("state");
        let folder = made(&state, "claude", SESSION).unwrap();
        assert_eq!(folder, state.join(format!("visuals/claude-{SESSION}")));
        for made in [&folder, &state.join("visuals")] {
            assert_eq!(std::fs::metadata(made).unwrap().mode() & 0o777, 0o700, "{}", made.display());
        }
        // Asked for again it is the same, with all that is in it.
        std::fs::write(folder.join("a.html"), "a").unwrap();
        assert_eq!(made(&state, "claude", SESSION).as_deref(), Some(folder.as_path()));
        assert!(folder.join("a.html").exists());
        // A name that leads elsewhere is no conversation's.
        for (agent, session) in [("claude", "../x"), ("claude", ".."), ("claude", ""), ("", SESSION), ("a/b", SESSION), ("claude", ".hidden"), ("claude", "a b")] {
            assert_eq!(made(&state, agent, session), None, "{agent} {session}");
        }
        // Nor is one that is a link to another folder.
        std::fs::create_dir(lab.0.join("elsewhere")).unwrap();
        std::os::unix::fs::symlink(lab.0.join("elsewhere"), state.join("visuals/claude-linked")).unwrap();
        assert_eq!(made(&state, "claude", "linked"), None);
        // Where it cannot be made there is none, and nothing else is said.
        std::fs::write(lab.0.join("file"), "").unwrap();
        assert_eq!(made(&lab.0.join("file"), "claude", SESSION), None);
    }

    #[test]
    fn only_a_plain_file_directly_in_it_asks_nobody() {
        let lab = lab("takes");
        let folder = made(&lab.0, "claude", SESSION).unwrap();
        let at = |name: &str| folder.join(name);
        std::fs::write(at("there.html"), "a").unwrap();
        for name in ["new-7c1e.html", "there.html", "行程地图.html", "shot.png", "two words.html"] {
            assert!(takes(&folder, &at(name)), "{name}");
        }
        std::fs::create_dir(at("below")).unwrap();
        std::fs::write(lab.0.join("outside.txt"), "theirs").unwrap();
        std::os::unix::fs::symlink(lab.0.join("outside.txt"), at("link.html")).unwrap();
        std::os::unix::fs::symlink(lab.0.join("nowhere.txt"), at("dangling.html")).unwrap();
        std::fs::hard_link(lab.0.join("outside.txt"), at("other-name.html")).unwrap();
        for name in ["", ".", "..", "below", "below/a.html", "../a.html", "below/../a.html", "../../outside.txt", ".hidden.html", "a\n.html", "link.html", "dangling.html", "other-name.html"] {
            assert!(!takes(&folder, &at(name)), "{name:?}");
        }
        for path in ["new.html", "./new.html", "/", ""] {
            assert!(!takes(&folder, Path::new(path)), "{path:?}");
        }
        assert!(!takes(&folder, &lab.0.join("visuals/claude-other/a.html")));
    }

    /// Its files as Claude Code gets them, tried by a stand-in for it that
    /// node runs. Nothing is tried where this computer has no node.
    #[test]
    fn the_mod_names_the_folder_asks_nobody_for_a_page_and_says_in_the_terminal_where_it_is() {
        const HERE: &str = env!("CARGO_MANIFEST_DIR");
        let node = std::process::Command::new("node").args(["tests/chat/claude-visuals.mjs", "extensions/claude", "tests/markdown/pages.json"]).current_dir(HERE).output();
        match node {
            Ok(tried) => assert!(tried.status.success(), "{}", String::from_utf8_lossy(&tried.stderr)),
            Err(_) => eprintln!("skipped: node is not here to run the mod"),
        }
    }
}

//! Moonship's mod for Claude Code: a folder Claude Code loads as it starts,
//! kept in the repository as it is loaded (`extensions/claude`). By it the
//! chat of a Claude Code that goes on in its Terminal goes back, begins a new
//! conversation and compacts without a key, and knows what fills the context
//! (`chat/drive/follow/line.rs`).
//!
//! It is put into Moonship's own state folder once the person said yes, and
//! nothing of it into Claude Code's: that it is there is the yes. The Core
//! names the folder to the programs of its Terminals, in the variable Claude
//! Code has for that, so that a Claude Code started anywhere else never sees
//! it. One that runs loads it anew as its files change. Claude Code writes
//! files for the writers of mods beside it, which go with the folder.
use crate::agents::Skill;
use crate::hooks;
use std::path::{Path, PathBuf};

/// The variable that names the folders Claude Code loads mods from, with
/// colons between them.
pub const NAMED: &str = "CLAUDE_CODE_PLUGIN_DIRS";

/// Its files, by their places in the folder.
const FILES: [(&str, &str); 3] = [
    (".claude-plugin/plugin.json", include_str!("../../extensions/claude/.claude-plugin/plugin.json")),
    ("hooks/hooks.json", include_str!("../../extensions/claude/hooks/hooks.json")),
    ("hooks/register.js", include_str!("../../extensions/claude/hooks/register.js")),
];

/// Where it is put: beside the restore file, in the user's state folder.
pub fn folder() -> Option<PathBuf> {
    Some(crate::restore::path()?.with_file_name("claude-mod"))
}

/// Whether the mod is in `folder`, and as this version has it.
pub fn state(folder: &Path) -> Skill {
    if !folder.is_dir() {
        return Skill::Missing;
    }
    let as_written = |(name, text): &(&str, &str)| std::fs::read(folder.join(name)).is_ok_and(|bytes| bytes == text.as_bytes());
    if FILES.iter().all(as_written) { Skill::Current } else { Skill::Outdated }
}

/// Puts it into `folder`, or what is there up to date.
pub fn put(folder: &Path) -> Result<(), String> {
    for (name, text) in FILES {
        let file = folder.join(name);
        std::fs::create_dir_all(file.parent().ok_or("it has no folder")?).map_err(|e| e.to_string())?;
        hooks::write(&file, Some(text.to_owned()), true)?;
    }
    Ok(())
}

/// Takes it away whole.
pub fn remove(folder: &Path) -> Result<(), String> {
    std::fs::remove_dir_all(folder).map_err(|e| e.to_string())
}

/// What a program of a Terminal has in [`NAMED`] where it would have
/// `theirs`: the person's own mods, and Moonship's after them where they said
/// yes, as this version has it. None where that is none at all.
pub fn named(theirs: &str) -> Option<String> {
    let folder = folder()?;
    match state(&folder) {
        Skill::Missing => return beside(theirs, &folder, false),
        Skill::Current => {}
        // What cannot be written is loaded as it is.
        _ => drop(put(&folder)),
    }
    beside(theirs, &folder, true)
}

fn beside(theirs: &str, ours: &Path, there: bool) -> Option<String> {
    let ours = ours.to_str()?;
    let there = there && !ours.contains(':');
    let all: Vec<&str> = theirs.split(':').filter(|folder| !folder.is_empty() && *folder != ours).chain(there.then_some(ours)).collect();
    (!all.is_empty()).then(|| all.join(":"))
}

/// Where the App keeps that it asked whether to add it, and what the user
/// answered.
fn asked_file() -> Option<PathBuf> {
    Some(crate::restore::path()?.with_file_name("claude-mod-asked"))
}

/// Whether nothing was said about it yet: it was never asked for, put there
/// or taken away.
pub fn unasked() -> bool {
    asked_file().is_some_and(|file| !file.exists()) && folder().is_some_and(|folder| state(&folder) == Skill::Missing)
}

/// Keeps what the user answered, or did without being asked.
pub fn answered(answer: &str) {
    super::keep(asked_file(), answer);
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
        let folder = std::env::temp_dir().join(format!("ms-mods-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        Lab(folder)
    }

    #[test]
    fn it_is_put_brought_up_to_date_and_taken_away_whole() {
        let lab = lab("put");
        let folder = lab.0.join("state/claude-mod");
        assert_eq!(state(&folder), Skill::Missing);
        put(&folder).unwrap();
        assert_eq!(state(&folder), Skill::Current);
        // What Claude Code leaves there changes nothing of it.
        std::fs::write(folder.join("claude-code.d.ts"), "types\n").unwrap();
        assert_eq!(state(&folder), Skill::Current);
        // Of an earlier version, or cut short as it was written.
        for spoils in [|file: &Path| std::fs::write(file, "earlier\n"), |file: &Path| std::fs::remove_file(file)] {
            spoils(&folder.join("hooks/register.js")).unwrap();
            assert_eq!(state(&folder), Skill::Outdated);
            put(&folder).unwrap();
            assert_eq!(state(&folder), Skill::Current);
        }
        remove(&folder).unwrap();
        assert!(!folder.exists() && folder.parent().unwrap().exists());
    }

    #[test]
    fn the_persons_own_mods_stay_and_moonships_stands_after_them_once() {
        let ours = Path::new("/state/moonship/claude-mod");
        let named = |theirs: &str, there: bool| beside(theirs, ours, there);
        assert_eq!(named("", true).as_deref(), Some("/state/moonship/claude-mod"));
        assert_eq!(named("/mine:/work/theirs", true).as_deref(), Some("/mine:/work/theirs:/state/moonship/claude-mod"));
        // In a Terminal opened from another.
        assert_eq!(named("/state/moonship/claude-mod:/mine", true).as_deref(), Some("/mine:/state/moonship/claude-mod"));
        // Taken away since.
        assert_eq!(named("/mine:/state/moonship/claude-mod", false).as_deref(), Some("/mine"));
        assert_eq!(named("/state/moonship/claude-mod", false), None);
        // A colon would make two folders of it.
        assert_eq!(beside("/mine", Path::new("/a:b/claude-mod"), true).as_deref(), Some("/mine"));
    }

    #[test]
    fn it_is_a_mod_as_claude_code_reads_one() {
        let read = |name: &str| crate::json::parse(FILES.iter().find(|(file, _)| *file == name).unwrap().1).unwrap();
        assert_eq!(read(".claude-plugin/plugin.json").get("name").and_then(crate::json::Value::as_str), Some("moonship"));
        let modules = read("hooks/hooks.json");
        let crate::json::Kind::Array(modules) = &modules.get("modules").unwrap().kind else { panic!("no list of modules") };
        assert_eq!(modules.iter().filter_map(crate::json::Value::as_str).collect::<Vec<_>>(), ["./register.js"]);
    }
}

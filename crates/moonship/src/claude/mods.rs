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
use std::path::{Path, PathBuf};

/// The variable that names the folders Claude Code loads mods from, with
/// colons between them.
pub const NAMED: &str = "CLAUDE_CODE_PLUGIN_DIRS";

/// Its files, by their places in the folder.
const FILES: [(&str, &str); 6] = [
    (".claude-plugin/plugin.json", include_str!("../../extensions/claude/.claude-plugin/plugin.json")),
    ("hooks/hooks.json", include_str!("../../extensions/claude/hooks/hooks.json")),
    ("hooks/register.js", include_str!("../../extensions/claude/hooks/register.js")),
    ("hooks/unchecked.js", include_str!("../../extensions/claude/hooks/unchecked.js")),
    ("hooks/visuals.js", include_str!("../../extensions/claude/hooks/visuals.js")),
    ("skills/visuals/SKILL.md", include_str!("../../extensions/claude/skills/visuals/SKILL.md")),
];

/// That of them by which it draws pages into its answers.
const DRAWS: &str = "skills/visuals/SKILL.md";

/// Its files with what stands in each, and nothing for one that is not to be
/// there: the person may want no pages (Settings › Chat).
fn files(draws: bool) -> impl Iterator<Item = (&'static str, Option<&'static str>)> {
    FILES.into_iter().map(move |(name, text)| (name, (draws || name != DRAWS).then_some(text)))
}

/// Its folder's name, in the user's state folder: beside the restore file.
pub const FOLDER: &str = "claude-mod";

/// Where it is put.
pub fn folder() -> Option<PathBuf> {
    Some(crate::restore::path()?.with_file_name(FOLDER))
}

/// Whether the mod is in `folder`, and as this version and the person have it.
pub fn state(folder: &Path) -> Skill {
    stands(folder, crate::settings::current().chat_pages)
}

fn stands(folder: &Path, draws: bool) -> Skill {
    if !folder.is_dir() {
        return Skill::Missing;
    }
    let as_written = |(name, text): (&str, Option<&str>)| match (std::fs::read(folder.join(name)), text) {
        (Ok(bytes), Some(text)) => bytes == text.as_bytes(),
        (Err(e), None) => e.kind() == std::io::ErrorKind::NotFound,
        _ => false,
    };
    if files(draws).all(as_written) { Skill::Current } else { Skill::Outdated }
}

/// Puts it into `folder`, or what is there up to date.
pub fn put(folder: &Path) -> Result<(), String> {
    write(folder, crate::settings::current().chat_pages)
}

fn write(folder: &Path, draws: bool) -> Result<(), String> {
    for (name, text) in files(draws) {
        let file = folder.join(name);
        let within = file.parent().ok_or("it has no folder")?;
        if text.is_some() {
            std::fs::create_dir_all(within).map_err(|e| e.to_string())?;
        } else if !file.exists() {
            continue;
        }
        match text {
            Some(text) => crate::restore::write(&file, text.as_bytes()),
            None => std::fs::remove_file(&file).inspect(|()| drop(std::fs::remove_dir(within))),
        }.map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Has the mod, where it is, as the person wants it from now on: with what
/// tells Claude Code that it can draw, or without. One that runs hears of it.
pub fn drawing(draws: bool) {
    if let Some(folder) = folder().filter(|folder| stands(folder, draws) == Skill::Outdated) {
        let _ = write(&folder, draws);
    }
}

/// Takes it away whole, with the folders made for its pages that hold none.
pub fn remove(folder: &Path) -> Result<(), String> {
    std::fs::remove_dir_all(folder).map_err(|e| e.to_string())?;
    if let Some(state) = folder.parent() {
        crate::chat::visuals::leave(state);
    }
    Ok(())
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
    fn where_the_person_wants_no_pages_it_comes_without_what_tells_of_them() {
        let lab = lab("draws");
        let folder = lab.0.join("claude-mod");
        write(&folder, true).unwrap();
        assert_eq!([stands(&folder, true), stands(&folder, false)], [Skill::Current, Skill::Outdated]);
        write(&folder, false).unwrap();
        assert_eq!([stands(&folder, true), stands(&folder, false)], [Skill::Outdated, Skill::Current]);
        // All else of it stays: what an old answer shows is drawn as before.
        assert!(!folder.join("skills/visuals").exists() && folder.join("hooks/visuals.js").exists());
        write(&folder, false).unwrap();
        write(&folder, true).unwrap();
        assert_eq!(stands(&folder, true), Skill::Current);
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

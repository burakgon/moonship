//! Whether an agent may start in a folder. Claude Code and Antigravity ask
//! in their own programs before they read a folder's settings, hooks and
//! servers, which can run commands; started without their interface they do
//! not ask. So a chat asks first, unless the agent's own record or
//! Moonship's says yes. Never laxer than the agent: for Claude Code a yes
//! for a folder covers the folders in it, a yes for a repository covers all
//! of it and its worktrees, and the home folder's yes is its own only (its
//! trust "is never recorded", 2.1.349); for Antigravity only the folder it
//! names. The agents' files are only ever read; a yes is written to
//! `<state>/trusted`, one folder a line.

use super::js::J;
use std::path::{Path, PathBuf};

/// The agent whose record is asked.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Agent {
    Claude,
    Antigravity,
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).filter(|h| h.is_absolute()).map(|h| h.canonicalize().unwrap_or(h))
}

/// The folder as the agents name it: its real path.
fn real(folder: &Path) -> PathBuf {
    folder.canonicalize().unwrap_or_else(|_| folder.to_owned())
}

/// Whether a yes for `record` covers `folder`: the folder itself, or one
/// below it, where `record` lies below the home folder (a yes for the home
/// folder or above it covers nothing but that folder).
fn covers(record: &Path, folder: &Path, home: Option<&Path>) -> bool {
    if record == folder {
        return true;
    }
    let below_home = home.is_some_and(|home| record.starts_with(home) && record != home);
    below_home && folder.starts_with(record)
}

/// The main folder of the repository `folder` lies in: of a linked
/// worktree, the one its `.git` file leads to. None outside a repository,
/// or where the repository holds the home folder.
pub fn repository(folder: &Path) -> Option<PathBuf> {
    let home = home();
    let mut at = Some(folder);
    while let Some(dir) = at {
        if home.as_deref().is_some_and(|home| home.starts_with(dir)) {
            return None;
        }
        let git = dir.join(".git");
        if git.is_dir() {
            return Some(dir.to_owned());
        }
        if git.is_file() {
            // gitdir: /main/.git/worktrees/NAME, whose commondir leads to
            // /main/.git.
            let text = std::fs::read_to_string(&git).ok()?;
            let gitdir = PathBuf::from(text.trim().strip_prefix("gitdir:")?.trim());
            let gitdir = if gitdir.is_absolute() { gitdir } else { dir.join(gitdir) };
            let common = std::fs::read_to_string(gitdir.join("commondir")).ok().map(|c| gitdir.join(c.trim())).unwrap_or(gitdir);
            let main = real(&common).parent()?.to_owned();
            return Some(main);
        }
        at = dir.parent();
    }
    None
}

/// What the person is asked about, and what a yes is kept for: the
/// repository's main folder for Claude Code, else the folder.
pub fn shown(agent: Agent, folder: &Path) -> PathBuf {
    let folder = real(folder);
    match agent {
        Agent::Claude => repository(&folder).unwrap_or(folder),
        Agent::Antigravity => folder,
    }
}

/// Where Moonship keeps its yes.
fn ours_path() -> Option<PathBuf> {
    Some(crate::restore::path()?.parent()?.join("trusted"))
}

fn ours() -> Vec<PathBuf> {
    let Some(path) = ours_path() else { return Vec::new() };
    std::fs::read_to_string(path).unwrap_or_default().lines().filter(|l| l.starts_with('/')).map(PathBuf::from).collect()
}

/// Keeps a person's yes for `folder`.
pub fn remember(folder: &Path) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let path = ours_path().ok_or_else(|| std::io::Error::other("no state folder"))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let line = folder.to_str().filter(|f| !f.contains('\n')).ok_or_else(|| std::io::Error::other("a folder of one line"))?;
    let mut file = std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(path)?;
    writeln!(file, "{line}")
}

/// The folders Claude Code's own record trusts: `projects[FOLDER]
/// .hasTrustDialogAccepted` in its `.claude.json` (`file`, else the home
/// folder's). A file that cannot be read trusts nothing.
fn claudes(file: Option<&Path>) -> Vec<PathBuf> {
    let file = match file {
        Some(file) => file.to_owned(),
        None => match home() {
            Some(home) => home.join(".claude.json"),
            None => return Vec::new(),
        },
    };
    let Some(record) = std::fs::read_to_string(file).ok().and_then(|text| J::parse_agent(&text)) else { return Vec::new() };
    let J::Obj(projects) = record.get("projects").cloned().unwrap_or_default() else { return Vec::new() };
    projects.into_iter().filter(|(_, p)| p.flag("hasTrustDialogAccepted")).map(|(folder, _)| PathBuf::from(folder)).collect()
}

/// The folders Antigravity's own record trusts: `trustedWorkspaces` of its
/// settings.
fn antigravitys() -> Vec<PathBuf> {
    let Some(home) = home() else { return Vec::new() };
    let Some(settings) = std::fs::read_to_string(home.join(".gemini/antigravity-cli/settings.json")).ok().and_then(|t| J::parse_agent(&t)) else { return Vec::new() };
    settings.arr("trustedWorkspaces").iter().filter_map(J::as_str).map(PathBuf::from).collect()
}

/// Whether `agent` may start in `folder` without asking. `config` is
/// Claude Code's `.claude.json` as its program would find it.
pub fn trusted(agent: Agent, folder: &Path, config: Option<&Path>) -> bool {
    let folder = real(folder);
    let home = home();
    match agent {
        Agent::Claude => {
            let records: Vec<PathBuf> = claudes(config).into_iter().chain(ours()).collect();
            let repository = repository(&folder);
            records.iter().any(|record| {
                let record = real(record);
                // The home folder's own trust is never recorded by Claude
                // Code: a record of it counts for nothing but itself.
                covers(&record, &folder, home.as_deref()) || repository.as_deref().is_some_and(|repo| record == repo)
            })
        }
        Agent::Antigravity => antigravitys().into_iter().chain(ours()).any(|record| real(&record) == folder),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_yes_covers_what_is_below_it_but_never_from_the_home_folder_or_above() {
        let home = Path::new("/Users/ada");
        assert!(covers(Path::new("/Users/ada/Developer"), Path::new("/Users/ada/Developer/orbit"), Some(home)));
        assert!(covers(Path::new("/Users/ada/Developer/orbit"), Path::new("/Users/ada/Developer/orbit"), Some(home)));
        assert!(!covers(Path::new("/Users/ada/Developer/orbit"), Path::new("/Users/ada/Developer"), Some(home)));
        assert!(!covers(Path::new("/Users/ada"), Path::new("/Users/ada/Developer"), Some(home)));
        assert!(covers(Path::new("/Users/ada"), Path::new("/Users/ada"), Some(home)));
        assert!(!covers(Path::new("/Users"), Path::new("/Users/ada/x"), Some(home)));
        assert!(!covers(Path::new("/"), Path::new("/tmp/x"), Some(home)));
        assert!(!covers(Path::new("/Users/ada/Dev"), Path::new("/Users/ada/Developer"), Some(home)));
    }
}

//! Whether an agent may start in a folder. Claude Code and Antigravity ask
//! in their own programs before they read a folder's settings, hooks and
//! servers, which can run commands; started without their interface they do
//! not ask. So a chat asks first, unless the agent's own record or
//! Moonship's says yes. An agent's own record is never read laxer than the
//! agent reads it: for Claude Code a yes for a folder covers the folders in
//! it, a yes for a repository covers all of it and its worktrees, neither
//! covers another repository in it (2.1.357 asks again there), and the
//! home folder's yes is its own only (its trust "is never recorded",
//! 2.1.349); for Antigravity only the folder it names. A yes given here is
//! for the repository that the card names, with its worktrees, whichever
//! agent works there: by its main folder, or, as Claude Code names one that
//! has none, by the folder Git keeps it in. One for a project's folder that
//! lies in no repository is for the workspaces Moonship makes of it too,
//! which have worktrees of its repositories, each with a yes of its own, and
//! copies of what stands beside them; and so is one in Claude Code's own
//! record, though its program would ask in each of them: it cannot know what
//! Moonship made them of. Codex asks only in a Git repository (outside one
//! it does not ask and its server reads no folder's settings), its yes is
//! for the repository's main folder with its subfolders and worktrees, and a
//! yes it keeps for a folder inside one is for that folder alone (measured
//! on 0.178), as is one for a worktree of a repository without a main
//! folder. Its server says yes by itself to a repository it starts a
//! conversation in, so the card comes before that.
//! That yes is written to `<state>/trusted` ([`kept`]), where it belongs to
//! the folder and not to its path. A folder Moonship made for a new project
//! is there too, by its making: nobody is asked about it, and no agent's own
//! record is told of it.
//!
//! Each account of Claude Code's has a home and a record of its own here, and
//! they are one person's: a yes in any of them counts for all (0.42.1). In a
//! chat it is enough that Moonship reads them. Claude Code's own terminal
//! asks by the record of its home alone, and has no flag, setting or variable
//! that says the yes; its documentation has it set in that record by hand
//! (`projects["<path>"].hasTrustDialogAccepted`, code.claude.com, "What runs
//! before you trust a folder"). So the launcher sets it there ([`carry`]), for
//! the very folder or repository that the person said yes to and in a home
//! Moonship made, before Claude Code reads it. Else the agents' files are only
//! ever read.

mod kept;

use super::js::J;
use super::several::Place;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The agent whose record is asked.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Agent {
    Claude,
    Antigravity,
    Codex,
    /// One whose own record Moonship does not read (OpenCode, and those
    /// that speak ACP alone): Moonship's record alone says yes.
    Other,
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

/// Whether a yes for `record` is one for `folder` too, which lies in
/// `repository`: the repository with all its worktrees, and else what it
/// covers down to where another repository begins.
fn holds(record: &Path, folder: &Path, repository: Option<&Path>, home: Option<&Path>) -> bool {
    let another = || folder.ancestors().take_while(|dir| *dir != record).any(|dir| dir.join(".git").symlink_metadata().is_ok());
    repository == Some(record) || covers(record, folder, home) && !another()
}

/// The repository `folder` lies in, by its main folder: of a linked
/// worktree, the one its `.git` file leads to; where Git keeps that
/// repository as anything but the `.git` of a folder, as a bare one or a
/// submodule's, what it keeps it in, and never what lies around that, which
/// may hold other projects. None outside a repository, or where the
/// repository holds the home folder.
pub fn repository(folder: &Path) -> Option<PathBuf> {
    let home = home();
    let holds_home = |dir: &Path| home.as_deref().is_some_and(|home| home.starts_with(dir));
    for dir in folder.ancestors() {
        if holds_home(dir) {
            return None;
        }
        let git = dir.join(".git");
        if git.is_dir() {
            return Some(dir.to_owned());
        }
        if git.is_file() {
            let kept = kept_in(dir)?;
            let main = if kept.ends_with(".git") { kept.parent()?.to_owned() } else { kept };
            return (!holds_home(&main)).then_some(main);
        }
    }
    None
}

/// The folder in which Git keeps the repository of the linked worktree
/// `dir`: `/main/.git`, or `/git/orbit.git`. Anybody can write a `.git` file
/// that names a repository the person trusts, into an archive for one, with
/// all that it leads to: only a worktree that its repository names as well,
/// among the worktrees it keeps itself, is taken for one.
fn kept_in(dir: &Path) -> Option<PathBuf> {
    // gitdir: /main/.git/worktrees/NAME, whose `gitdir` leads back to this
    // file and whose `commondir` to /main/.git.
    let git = std::fs::read_to_string(dir.join(".git")).ok()?;
    let own = real(&dir.join(git.trim().strip_prefix("gitdir:")?.trim()));
    let leads_to = |name: &str| std::fs::read_to_string(own.join(name)).ok().map(|line| own.join(line.trim()));
    let (back, kept) = (leads_to("gitdir")?, real(&leads_to("commondir")?));
    let named = back.ends_with(".git") && real(back.parent()?) == real(dir);
    (named && own.parent()? == kept.join("worktrees")).then_some(kept)
}

/// The folder whose yes Codex takes for every worktree of `repository`: its
/// main one, whose own `.git` is or leads to where Git keeps it. None of one
/// without, as a bare one.
fn codexs_main(repository: &Path) -> Option<&Path> {
    if repository.join(".git").exists() {
        return Some(repository);
    }
    let around = repository.parent()?;
    let git = std::fs::read_to_string(around.join(".git")).ok()?;
    let kept = real(&around.join(git.trim().strip_prefix("gitdir:")?.trim()));
    (kept == repository).then_some(around)
}

/// The folder of the project, in no repository itself, that Moonship made the
/// workspace of which `folder` is in: outside its worktrees, and outside
/// whatever else brings a `.git` there. Only what Moonship keeps of its
/// workspaces says so, and nothing in a folder does.
fn made_of(folder: &Path) -> Option<PathBuf> {
    let (project, place) = crate::projects::repositories::work_of(folder.to_str()?)?;
    let project = real(Path::new(&project));
    let bare = folder.starts_with(&place) && !folder.ancestors().take_while(|dir| dir.starts_with(&place)).any(|dir| dir.join(".git").symlink_metadata().is_ok());
    (bare && repository(&project).is_none()).then_some(project)
}

/// What the person is asked about, and what a yes is kept for: the
/// repository, else the project the workspace was made of, else the folder.
pub fn shown(folder: &Path) -> PathBuf {
    let folder = real(folder);
    repository(&folder).or_else(|| made_of(&folder)).unwrap_or(folder)
}

/// Where Moonship keeps its yes.
fn ours_path() -> Option<PathBuf> {
    Some(crate::restore::path()?.parent()?.join("trusted"))
}

/// The folders of Moonship's own record: those a yes for which may be one for
/// any of `about`, wherever they lie now; with `made` those it made, too. A
/// Core whose state is elsewhere than its programs look has one there as well.
fn ours(about: &[&Path], made: bool) -> Vec<PathBuf> {
    let (own, cores) = (ours_path(), crate::projects::begin::beside("").and_then(|restore| Some(restore.parent()?.join("trusted"))));
    let other = cores.filter(|cores| own.as_ref() != Some(cores));
    own.iter().chain(&other).flat_map(|path| kept::of(path, about, made)).collect()
}

/// Keeps a person's yes for `folder`.
pub fn remember(folder: &Path) -> std::io::Result<()> {
    kept::add(&ours_path().ok_or_else(|| std::io::Error::other("no state folder"))?, folder, false)
}

/// Keeps that Moonship made `folder` itself, with nothing in it: agents start
/// in it without a question. Never one inside another repository, whose
/// settings they read as well.
pub fn made(folder: &Path) -> std::io::Result<()> {
    kept::add(&ours_path().ok_or_else(|| std::io::Error::other("no state folder"))?, &real(folder), true)
}

/// Gives the yeses of before 0.50, kept by their paths, to the folders that
/// stand there now.
pub fn settle() {
    ours(&[], true);
}

/// The agent of Moonship's whose record a chat's gate asks: none for Pi,
/// whose chat keeps no card (it reads a project's own files only where Pi
/// itself was told to trust them), and Moonship's record alone for an
/// agent over ACP but Antigravity.
pub fn of(agent: crate::agents::Agent) -> Option<Agent> {
    use crate::agents::Agent as A;
    match agent {
        A::Claude => Some(Agent::Claude),
        A::Codex => Some(Agent::Codex),
        A::Antigravity => Some(Agent::Antigravity),
        A::OpenCode | A::Acp(_) => Some(Agent::Other),
        A::Pi => None,
    }
}

/// A variable of the environment `agent`'s program starts in through a
/// profile that adds `profile`: the last of that name the profile adds,
/// else the one its command is given (the login shell's exports, and the
/// variables of the profile of the Terminal this runs in), else this
/// process's own. One that is no full path is none. The chat's gate and a
/// scheduled task's check both read an agent's record by it. An error where
/// the login shell does not answer: it may be another one's then.
pub fn variable(agent: crate::agents::Agent, key: &str, profile: &[(String, String)]) -> Result<Option<PathBuf>, String> {
    let added = profile.iter().rev().find(|(name, _)| name == key).map(|(_, value)| PathBuf::from(value));
    let given = match crate::profiles::program(agent).filter(|_| added.is_none()) {
        Some(program) => {
            let command = crate::agents::given(&program)?;
            command.get_envs().find(|(name, _)| *name == std::ffi::OsStr::new(key)).and_then(|(_, value)| value.map(PathBuf::from))
        }
        None => None,
    };
    Ok(added.or(given).or_else(|| std::env::var_os(key).map(PathBuf::from)).filter(|path| path.is_absolute()))
}

/// Where `agent` keeps its record of the folders it trusts, as its program
/// finds it through a profile that adds `profile`: Claude Code's
/// `.claude.json` in `CLAUDE_CONFIG_DIR`, else in the home folder; Codex's
/// `config.toml` in `CODEX_HOME`, else in the home folder's `.codex`;
/// Antigravity's settings in the home folder. None where that cannot be
/// told, and for an agent whose record Moonship does not read.
pub fn record(agent: Agent, profile: &[(String, String)]) -> Option<PathBuf> {
    use crate::agents::Agent as A;
    let var = |of: A, key: &str| variable(of, key, profile).ok();
    match agent {
        Agent::Claude => match var(A::Claude, "CLAUDE_CONFIG_DIR")? {
            Some(dir) => Some(dir.join(".claude.json")),
            None => Some(var(A::Claude, "HOME")??.join(".claude.json")),
        },
        Agent::Codex => match var(A::Codex, "CODEX_HOME")? {
            Some(dir) => Some(dir.join("config.toml")),
            None => Some(var(A::Codex, "HOME")??.join(".codex/config.toml")),
        },
        Agent::Antigravity => Some(var(A::Antigravity, "HOME")??.join(".gemini/antigravity-cli/settings.json")),
        Agent::Other => None,
    }
}

/// The folders Claude Code's own record trusts: `projects[FOLDER]
/// .hasTrustDialogAccepted` in its `.claude.json` (`file`, else where this
/// process's program finds it). A file that cannot be read trusts nothing.
fn claudes(file: Option<&Path>) -> Vec<PathBuf> {
    let Some(file) = file.map(Path::to_owned).or_else(|| record(Agent::Claude, &[])) else { return Vec::new() };
    let Some(record) = std::fs::read_to_string(file).ok().and_then(|text| J::parse_agent(&text)) else { return Vec::new() };
    let J::Obj(projects) = record.get("projects").cloned().unwrap_or_default() else { return Vec::new() };
    projects.into_iter().filter(|(_, p)| p.flag("hasTrustDialogAccepted")).map(|(folder, _)| PathBuf::from(folder)).collect()
}

/// Where every Claude Code of this person's keeps its record here: the usual
/// one, and that of each profile that moves its home.
#[cfg(not(test))]
fn accounts() -> Vec<PathBuf> {
    let claude = crate::agents::Agent::Claude;
    let moved = crate::profiles::read().offered(&[claude]).into_iter().filter(|profile| profile.keeps().is_some());
    let theirs = moved.filter_map(|profile| record(Agent::Claude, &profile.variables()));
    home().map(|home| home.join(".claude.json")).into_iter().chain(theirs).collect()
}

/// The same in a unit test: those the test says, as no test reads a person's
/// folders.
#[cfg(test)]
fn accounts() -> Vec<PathBuf> {
    tests::ACCOUNTS.with(|accounts| accounts.borrow().clone())
}

/// Has the Claude Code that `command` starts in `folder` find the person's yes
/// in the record of its own home, for that folder and for the project's other
/// repositories it is given, where they said it in another of their accounts
/// or on a card of Moonship's. Nothing is written where the home is not one
/// that Moonship made, or where the record cannot be read or is held by
/// another: Claude Code asks then, as it does without Moonship.
pub fn carry(command: &std::process::Command, folder: &Path) {
    let home = command.get_envs().find(|(name, _)| *name == "CLAUDE_CONFIG_DIR").map_or_else(|| std::env::var_os("CLAUDE_CONFIG_DIR"), |(_, value)| value.map(Into::into));
    let Some(home) = home.map(PathBuf::from).filter(|home| crate::profiles::moonships_home(home)) else { return };
    let others = crate::agents::folders::Folders::of(folder);
    let folders: Vec<PathBuf> = std::iter::once(folder.to_owned()).chain(others.others().map(PathBuf::from)).collect();
    let _ = carried(&home.join(".claude.json"), &folders, Duration::from_millis(500));
}

/// Carries the yeses for `folders` into the record `file`: whether any was,
/// within `most` where another holds it. What the records name is compared as
/// it stands there, a real path: a start waits for no disk that is away.
fn carried(file: &Path, folders: &[PathBuf], most: Duration) -> std::io::Result<bool> {
    use std::os::unix::fs::PermissionsExt;
    let of = file.symlink_metadata()?;
    if !of.is_file() {
        return Ok(false);
    }
    let (own, home) = (claudes(Some(file)), home());
    let asked = folders.iter().map(|folder| real(folder)).filter(|folder| !covered(&own, folder));
    let mut asked: Vec<(PathBuf, String)> = asked.filter_map(|folder| Some((shown(&folder), named(&folder, home.as_deref())?.to_str()?.to_owned()))).collect();
    if asked.is_empty() {
        return Ok(false);
    }
    // Only a yes for this very folder or repository, or for the project it is
    // a workspace of: one for a folder around it goes no further than the
    // record it stands in.
    let about: Vec<&Path> = asked.iter().map(|(shown, _)| shown.as_path()).collect();
    let said: Vec<PathBuf> = ours(&about, false).into_iter().chain(accounts().iter().filter(|other| *other != file).flat_map(|other| claudes(Some(other)))).collect();
    asked.retain(|(shown, _)| said.contains(shown));
    let (names, mode) = (asked.into_iter().map(|(_, name)| name).collect::<Vec<_>>(), of.permissions().mode() & 0o7777);
    put(file, &names, Instant::now() + most, |before, after| crate::hooks::replace(file, Some(before), after, mode))
}

/// Has `write` put the yeses for `names` into the record `file`, under Claude
/// Code's own lock. One that ends just then writes that file as well, for some
/// milliseconds and also without the lock: so again until a look finds each of
/// them there, or it is `until` then.
fn put(file: &Path, names: &[String], until: Instant, mut write: impl FnMut(&str, &str) -> std::io::Result<bool>) -> std::io::Result<bool> {
    let mut any = false;
    while !names.is_empty() {
        let held = Held::of(file, until)?;
        let before = std::fs::read_to_string(file)?;
        let after = names.iter().fold(before.clone(), |record, name| with_yes(&record, name).unwrap_or(record));
        if after != before {
            any |= write(&before, &after)?;
        }
        drop(held);
        if after == before || Instant::now() > until {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(any)
}

/// What Claude Code calls `folder` in its record: the main folder of the
/// repository it lies in, else the folder. None where that cannot be told,
/// and of the `home` folder: Claude Code never writes a yes to that down, and
/// there it would be one to all that lies below.
fn named(folder: &Path, home: Option<&Path>) -> Option<PathBuf> {
    let name = match repository(folder) {
        Some(repository) => repository.join(".git").is_dir().then_some(repository)?,
        None if in_git(folder) => return None,
        None => folder.to_owned(),
    };
    (Some(name.as_path()) != home).then_some(name)
}

/// Claude Code's own lock on its record, held while this lives: the folder
/// `.claude.json.lock` beside it, which it makes for a change and takes away
/// after some milliseconds (2.1.358).
struct Held(PathBuf);

impl Held {
    /// None where another holds it `until` then.
    fn of(file: &Path, until: Instant) -> std::io::Result<Held> {
        let mut lock = file.as_os_str().to_owned();
        lock.push(".lock");
        let lock = PathBuf::from(lock);
        loop {
            match std::fs::create_dir(&lock) {
                Ok(()) => return Ok(Held(lock)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists && Instant::now() < until => std::thread::sleep(Duration::from_millis(10)),
                Err(error) => return Err(error),
            }
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir(&self.0);
    }
}

/// `record` with the yes for `folder`, and else as it was, letter for letter:
/// none where it has that already or is not what Claude Code writes.
fn with_yes(record: &str, folder: &str) -> Option<String> {
    use crate::json::{Kind, quoted};
    const YES: &str = "\"hasTrustDialogAccepted\": true";
    let whole = crate::json::parse_lenient(record)?;
    let first = |of: &crate::json::Value, member: String| match &of.kind {
        Kind::Object(members) => {
            let (before, after) = record.split_at(of.start + 1);
            Some(format!("{before}{member}{}{after}", if members.is_empty() { "" } else { "," }))
        }
        _ => None,
    };
    let Some(projects) = whole.get("projects") else { return first(&whole, format!("\"projects\": {{{}: {{{YES}}}}}", quoted(folder))) };
    let Some(project) = projects.get(folder) else { return first(projects, format!("{}: {{{YES}}}", quoted(folder))) };
    match project.get("hasTrustDialogAccepted") {
        None => first(project, YES.to_owned()),
        Some(said) if &record[said.start..said.end] == "false" => Some(format!("{}true{}", &record[..said.start], &record[said.end..])),
        Some(_) => None,
    }
}

/// The folders Antigravity's own record trusts: `trustedWorkspaces` of its
/// settings (`file`, else where this process's program finds them).
fn antigravitys(file: Option<&Path>) -> Vec<PathBuf> {
    let Some(file) = file.map(Path::to_owned).or_else(|| record(Agent::Antigravity, &[])) else { return Vec::new() };
    let Some(settings) = std::fs::read_to_string(file).ok().and_then(|t| J::parse_agent(&t)) else { return Vec::new() };
    settings.arr("trustedWorkspaces").iter().filter_map(J::as_str).map(PathBuf::from).collect()
}

/// The folders Codex's own record trusts: `[projects."FOLDER"]` with
/// `trust_level = "trusted"` in its `config.toml` (`file`). Read by its
/// lines, as Codex writes them, and also a `[projects]` table of inline
/// tables; a line that cannot be read in a project's table trusts nothing
/// there.
fn codexs(file: Option<&Path>) -> Vec<PathBuf> {
    let Some(text) = file.and_then(|file| std::fs::read_to_string(file).ok()) else { return Vec::new() };
    let (mut found, mut table): (Vec<PathBuf>, Option<Option<String>>) = (Vec::new(), None);
    for line in text.lines() {
        let line = uncommented(line);
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            table = project(line);
            continue;
        }
        match &table {
            Some(Some(folder)) => {
                if trusts(line) {
                    found.push(PathBuf::from(folder));
                }
            }
            // `"/a/b" = { trust_level = "trusted" }`
            Some(None) => {
                let Some((folder, rest)) = quoted(line) else { continue };
                let Some(inline) = rest.trim_start().strip_prefix('=').map(str::trim).and_then(|v| v.strip_prefix('{')).and_then(|v| v.strip_suffix('}')) else { continue };
                if inline.split(',').any(trusts) {
                    found.push(PathBuf::from(folder));
                }
            }
            None => {}
        }
    }
    found
}

/// Of a table's header, the project it is for: `[projects."/a/b"]` is the
/// folder's, `[projects]` holds them inline (Some(None)), and any other is
/// none of them.
fn project(header: &str) -> Option<Option<String>> {
    let name = header.strip_prefix('[')?.strip_suffix(']')?.trim();
    match name.strip_prefix("projects")? {
        "" => Some(None),
        rest => {
            let (folder, after) = quoted(rest.trim_start().strip_prefix('.')?.trim_start())?;
            after.trim().is_empty().then_some(Some(folder))
        }
    }
}

/// A line without the comment at its end, outside quotes.
fn uncommented(line: &str) -> &str {
    let mut quote = None;
    let mut escaped = false;
    for (at, c) in line.char_indices() {
        match (quote, c) {
            (Some('"'), '\\') if !escaped => {
                escaped = true;
                continue;
            }
            (Some(q), c) if c == q && !escaped => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '#') => return line[..at].trim(),
            _ => {}
        }
        escaped = false;
    }
    line.trim()
}

/// Whether `pair` is `trust_level = "trusted"`.
fn trusts(pair: &str) -> bool {
    let Some((key, value)) = pair.split_once('=') else { return false };
    let key = key.trim();
    (key == "trust_level" || key == "\"trust_level\"") && quoted(value.trim()).is_some_and(|(value, rest)| value == "trusted" && rest.trim().is_empty())
}

/// The TOML string `text` begins with, basic or literal, and what follows
/// it; None for one that cannot be read.
fn quoted(text: &str) -> Option<(String, &str)> {
    if let Some(rest) = text.strip_prefix('\'') {
        let end = rest.find('\'')?;
        return Some((rest[..end].to_owned(), &rest[end + 1..]));
    }
    let rest = text.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '"' => return Some((out, &rest[at + 1..])),
            '\\' => match chars.next()?.1 {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                wide @ ('u' | 'U') => {
                    let count = if wide == 'u' { 4 } else { 8 };
                    let digits: String = chars.by_ref().take(count).map(|(_, c)| c).collect();
                    out.push(u32::from_str_radix(&digits, 16).ok().filter(|_| digits.len() == count).and_then(char::from_u32)?);
                }
                't' => out.push('\t'),
                _ => return None,
            },
            c => out.push(c),
        }
    }
    None
}

/// Where Codex keeps its settings for this person: `CODEX_HOME`, else the
/// home folder's `.codex`, as its program finds them here.
pub fn codex_config() -> Option<PathBuf> {
    record(Agent::Codex, &[])
}

/// Whether `folder` or one above it holds a `.git`, as Codex looks for the
/// repository whose trust it asks for: any, also one around the home
/// folder.
fn in_git(folder: &Path) -> bool {
    folder.ancestors().any(|dir| dir.join(".git").symlink_metadata().is_ok())
}

/// Whether `agent` may start in `folder` without asking. `config` is its
/// record (`record`) as its program would find it.
pub fn trusted(agent: Agent, folder: &Path, config: Option<&Path>) -> bool {
    let folder = real(folder);
    let around = repository(&folder).or_else(|| made_of(&folder));
    let about: Vec<&Path> = std::iter::once(folder.as_path()).chain(around.as_deref()).collect();
    says(&ours(&about, true), &folder)
        || match agent {
            Agent::Claude => says(&claudes(config), &folder) || accounts().iter().filter(|other| Some(other.as_path()) != config).any(|other| says(&claudes(Some(other)), &folder)),
            Agent::Antigravity => antigravitys(config).iter().any(|record| real(record) == folder),
            Agent::Codex => {
                let main = repository(&folder);
                let main = main.as_deref().and_then(codexs_main);
                !in_git(&folder) || codexs(config).iter().map(|record| real(record)).any(|record| record == folder || main == Some(record.as_path()))
            }
            Agent::Other => false,
        }
}

/// Whether one of `records` is a yes for `folder`, a real path.
fn says(records: &[PathBuf], folder: &Path) -> bool {
    let records: Vec<PathBuf> = records.iter().map(|record| real(record)).collect();
    covered(&records, folder)
}

/// The same of records that are real paths.
fn covered(records: &[PathBuf], folder: &Path) -> bool {
    if records.is_empty() {
        return false;
    }
    let (home, repository) = (home(), repository(folder));
    let project = if repository.is_none() { made_of(folder) } else { None };
    // The home folder's own trust is never recorded by Claude Code: a
    // record of it counts for nothing but itself.
    records.iter().any(|record| {
        let of_project = || project.as_deref().is_some_and(|project| holds(record, project, None, home.as_deref()));
        holds(record, folder, repository.as_deref(), home.as_deref()) || of_project()
    })
}

/// What of `folder` and the project's repositories (`places`), which an
/// agent that starts there is given with it, `agent` may not have without
/// asking: each as the person is asked about it, once. What lies in `folder`
/// it has by where it starts, as its own program does: the yes for that is
/// enough. A workspace holds worktrees of repositories that lie elsewhere,
/// too, and the yes for its project is none for these: any other repository
/// has its own. What is among the `known` is not asked for again, and what is
/// found trusted joins them.
pub fn untrusted(agent: Agent, folder: &Path, places: &[Place], config: Option<&Path>, known: &mut Vec<PathBuf>) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let asked = shown(folder);
    let itself = asked == real(folder);
    let others = places.iter().map(|place| place.folder.as_path()).filter(|other| !(other.starts_with(folder) && (itself || shown(other).starts_with(&asked))));
    for folder in std::iter::once(folder).chain(others) {
        let shown = shown(folder);
        if found.contains(&shown) || known.contains(&shown) {
            continue;
        }
        if trusted(agent, folder, config) { &mut *known } else { &mut found }.push(shown);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        /// The records of the person's accounts, as a test says.
        pub static ACCOUNTS: std::cell::RefCell<Vec<PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    fn git(at: &Path, args: &[&str]) {
        let mut command = std::process::Command::new(crate::review::ship::which::git());
        command.args(["-c", "user.name=a", "-c", "user.email=a@example.com", "-c", "protocol.file.allow=always"]);
        let done = command.args(args).current_dir(at).output().unwrap();
        assert!(done.status.success(), "{args:?}: {}", String::from_utf8_lossy(&done.stderr));
    }

    /// A folder of the test's own, empty, by its real path.
    fn empty(name: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!("ms-trust-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        real(&base)
    }

    /// The repository `at`, with a commit to take worktrees from.
    fn begun(at: &Path) {
        std::fs::create_dir_all(at).unwrap();
        git(at, &["init", "-q", "-b", "main"]);
        git(at, &["commit", "-q", "--allow-empty", "-m", "Start"]);
    }

    /// A repository kept without a checkout of its own is asked for by where
    /// it is kept, never by the folder around that: a yes for `~/git` would
    /// cover every other project in it.
    #[test]
    fn a_worktree_belongs_to_its_repository_alone_wherever_that_is_kept() {
        let base = empty("kept");
        let (orbit, around) = (base.join("orbit"), base.join("git"));
        begun(&orbit);
        std::fs::create_dir_all(&around).unwrap();
        let tree = |from: &Path, at: &Path| {
            git(from, &["worktree", "add", "-q", "--detach", at.to_str().unwrap()]);
            std::fs::create_dir_all(at.join("src")).unwrap();
            [repository(&real(at)), repository(&real(&at.join("src")))]
        };
        let both = |at: PathBuf| [Some(at.clone()), Some(at)];
        // A bare one, its worktrees beside it and elsewhere.
        git(&around, &["clone", "-q", "--bare", "../orbit", "orbit.git"]);
        let bare = around.join("orbit.git");
        assert_eq!(tree(&bare, &around.join("orbit-task")), both(bare.clone()));
        assert_eq!(tree(&bare, &base.join("trees/task")), both(bare.clone()));
        assert_eq!((codexs_main(&bare), codexs_main(&orbit)), (None, Some(orbit.as_path())));
        // One in a folder of the project's, among its worktrees.
        let project = around.join("lantern");
        git(&around, &["clone", "-q", "--bare", "../orbit", "lantern/.bare"]);
        std::fs::write(project.join(".git"), "gitdir: ./.bare\n").unwrap();
        assert_eq!(tree(&project, &project.join("main")), both(project.join(".bare")));
        assert_eq!(codexs_main(&project.join(".bare")), Some(project.as_path()));
        // One kept as `.git` there is the project folder's.
        git(&around, &["clone", "-q", "--bare", "../orbit", "atlas/.git"]);
        assert_eq!(tree(&around.join("atlas"), &around.join("atlas/main")), both(around.join("atlas")));
        // One kept apart from its checkout.
        git(&around, &["init", "-q", "--separate-git-dir", "data", "apart"]);
        git(&around.join("apart"), &["commit", "-q", "--allow-empty", "-m", "Start"]);
        assert_eq!(repository(&around.join("apart")), None);
        assert_eq!(tree(&around.join("apart"), &around.join("apart-task")), both(around.join("data")));
        assert_eq!(codexs_main(&around.join("data")), None);
        // Those of a submodule lie together in the repository around them.
        git(&orbit, &["submodule", "--quiet", "add", around.join("atlas/.git").to_str().unwrap(), "parts/atlas"]);
        assert_eq!(repository(&orbit.join("parts/atlas")), None);
        let part = orbit.join(".git/modules/parts/atlas");
        assert_eq!((tree(&orbit.join("parts/atlas"), &around.join("part-task")), codexs_main(&part)), (both(part.clone()), None));
        // One whose repository is gone is itself.
        std::fs::remove_dir_all(&bare).unwrap();
        assert_eq!(repository(&around.join("orbit-task")), None);
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// An archive can bring any `.git` along, and all that this names in
    /// the archive itself: what it says of a repository the person trusts is
    /// not that repository's word.
    #[test]
    fn a_folder_that_brings_its_own_word_for_a_repository_belongs_to_none() {
        let base = empty("brought");
        let orbit = base.join("orbit");
        begun(&orbit);
        let idle = base.join("idle");
        git(&orbit, &["worktree", "add", "-q", "--detach", idle.to_str().unwrap()]);
        assert_eq!(repository(&idle).as_deref(), Some(orbit.as_path()));
        let other = base.join("unpacked");
        std::fs::create_dir_all(other.join("fake/worktrees/one")).unwrap();
        for (kept, back) in [("fake", "../.git"), ("fake/worktrees/one", "../../../.git")] {
            std::fs::write(other.join(".git"), format!("gitdir: {kept}\n")).unwrap();
            std::fs::write(other.join(kept).join("gitdir"), format!("{back}\n")).unwrap();
            let up = "../".repeat(kept.split('/').count() + 1);
            for common in [format!("{up}orbit/.git"), format!("{up}orbit/.git/worktrees/../"), orbit.join(".git").display().to_string()] {
                std::fs::write(other.join(kept).join("commondir"), format!("{common}\n")).unwrap();
                assert_eq!(repository(&other), None, "{kept}: {common}");
            }
        }
        // The worktree's own file, by a link to it.
        std::fs::remove_file(other.join(".git")).unwrap();
        std::os::unix::fs::symlink("../idle/.git", other.join(".git")).unwrap();
        assert_eq!(repository(&other), None);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_worktree_belongs_to_the_repository_that_names_it_and_to_no_other() {
        let base = std::env::temp_dir().join(format!("ms-trust-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let main = base.join("orbit");
        std::fs::create_dir_all(&main).unwrap();
        git(&main, &["init", "-q"]);
        git(&main, &["commit", "-q", "--allow-empty", "-m", "Start"]);
        let tree = base.join("trees/idle");
        git(&main, &["worktree", "add", "-q", "-b", "idle", tree.to_str().unwrap()]);
        std::fs::create_dir_all(tree.join("src")).unwrap();
        let main = real(&main);
        assert_eq!(repository(&real(&tree)).as_deref(), Some(main.as_path()));
        assert_eq!(repository(&real(&tree.join("src"))).as_deref(), Some(main.as_path()));
        // One that only says so itself, with the very file of the worktree.
        let other = base.join("unpacked");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::copy(tree.join(".git"), other.join(".git")).unwrap();
        assert_eq!(repository(&real(&other)), None);
        std::fs::write(other.join(".git"), format!("gitdir: {}\n", main.join(".git").display())).unwrap();
        assert_eq!(repository(&real(&other)), None);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn codexs_record_is_read_as_codex_writes_it_and_nothing_it_cannot_read_trusts() {
        let base = std::env::temp_dir().join(format!("ms-trust-codex-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let file = base.join("config.toml");
        let read = |text: &str| {
            std::fs::write(&file, text).unwrap();
            codexs(Some(&file)).into_iter().map(|p| p.display().to_string()).collect::<Vec<_>>()
        };
        let written = "model = \"gpt\" # the [projects.\"/no\"] of a comment\n\n[projects.\"/w/orbit\"]\ntrust_level = \"trusted\"\n\n[projects.\"/w/fresh\"]\ntrust_level = \"untrusted\"\n[projects.'/w/one \\ two']\n  trust_level=\"trusted\" # yes\n[projects.\"/w/caf\\u00e9 \\\"q\\\"\"]\ntrust_level = \"trusted\"\n[tui]\ntrust_level = \"trusted\"\n";
        assert_eq!(read(written), ["/w/orbit", "/w/one \\ two", "/w/café \"q\""]);
        assert_eq!(read("[projects]\n\"/w/a\" = { trust_level = \"trusted\" }\n'/w/b' = { trust_level = \"untrusted\" }\n[projects.\"/w/c\"]\ntrust_level = \"trusted\" trailing\n"), ["/w/a"]);
        // What Codex could not read either.
        assert!(read("[projects.\"/w/a\\q\"]\ntrust_level = \"trusted\"\n[projects.\"/w/b\"\ntrust_level = \"trusted\"\n[projects.\"/w/c\\u00\"]\ntrust_level = \"trusted\"\n").is_empty());
        assert!(codexs(Some(&base.join("none.toml"))).is_empty() && codexs(None).is_empty());
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// Records of Claude Code's in `base`, one for each of `accounts`: a yes
    /// for each folder it names.
    fn records(base: &Path, accounts: &[(&str, &[&Path])]) -> Vec<PathBuf> {
        let files = accounts.iter().map(|(name, folders)| {
            let yes: Vec<String> = folders.iter().map(|at| format!(r#"{at:?}:{{"hasTrustDialogAccepted":true}}"#)).collect();
            let file = base.join(name);
            std::fs::write(&file, format!(r#"{{"projects":{{{}}}}}"#, yes.join(","))).unwrap();
            file
        });
        files.collect()
    }

    /// Five accounts are one person: the limits of a yes are the same in
    /// whichever of them they gave it.
    #[test]
    fn a_yes_in_one_account_of_claude_codes_is_one_for_all_of_them_and_goes_no_further() {
        let base = empty("accounts");
        let (orbit, plain) = (base.join("orbit"), base.join("plain"));
        let (tree, inner, other) = (base.join("tree"), plain.join("inner"), base.join("other"));
        begun(&orbit);
        git(&orbit, &["worktree", "add", "-q", "--detach", tree.to_str().unwrap()]);
        begun(&inner);
        begun(&other);
        let files = records(&base, &[("own.json", &[]), ("one.json", &[&orbit]), ("two.json", &[&plain])]);
        let asks = |agent: Agent| [&orbit, &tree, &plain, &inner, &other].map(|at| !trusted(agent, at, Some(&files[0])));
        assert_eq!(asks(Agent::Claude), [true; 5]);
        ACCOUNTS.with(|accounts| accounts.borrow_mut().clone_from(&files));
        // Not for a repository in the folder, nor for another.
        assert_eq!(asks(Agent::Claude), [false, false, false, true, true]);
        // What other agents keep is their own.
        assert_eq!(asks(Agent::Antigravity), [true; 5]);
        ACCOUNTS.with(|accounts| accounts.borrow_mut().clear());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_yes_is_carried_into_the_record_of_another_account_for_the_very_folder_alone() {
        use std::os::unix::fs::PermissionsExt;
        let base = empty("carried");
        let (orbit, plain) = (base.join("orbit"), base.join("plain"));
        let (tree, below, inner) = (base.join("tree"), plain.join("below"), plain.join("inner"));
        begun(&orbit);
        git(&orbit, &["worktree", "add", "-q", "--detach", tree.to_str().unwrap()]);
        begun(&inner);
        std::fs::create_dir_all(&below).unwrap();
        let files = records(&base, &[("one.json", &[&orbit, &plain])]);
        ACCOUNTS.with(|accounts| accounts.borrow_mut().clone_from(&files));
        let own = base.join("own.json");
        let carried = |file: &Path, folders: &[PathBuf]| carried(file, folders, crate::patience::PATIENCE);
        let written = "{\n  \"oauthAccount\": {\"accountUuid\": \"a-1\"},\n  \"big\": 12345678901234567890\n}";
        std::fs::write(&own, written).unwrap();
        std::fs::set_permissions(&own, std::fs::Permissions::from_mode(0o640)).unwrap();
        // One for a folder around it stays where it is, as does a home that
        // has no record yet, or keeps it elsewhere.
        for at in [&below, &inner] {
            assert!(!carried(&own, std::slice::from_ref(at)).unwrap());
        }
        std::os::unix::fs::symlink(&own, base.join("leads.json")).unwrap();
        assert!(carried(&base.join("none.json"), std::slice::from_ref(&orbit)).is_err() && !carried(&base.join("leads.json"), std::slice::from_ref(&orbit)).unwrap());
        // While Claude Code writes it, nobody else does.
        std::fs::create_dir(base.join("own.json.lock")).unwrap();
        assert!(super::carried(&own, std::slice::from_ref(&orbit), Duration::ZERO).is_err());
        std::fs::remove_dir(base.join("own.json.lock")).unwrap();
        assert_eq!(std::fs::read_to_string(&own).unwrap(), written);
        // The repository of a worktree, by its main folder, and the others.
        assert!(carried(&own, &[tree.clone(), plain.clone(), inner.clone()]).unwrap());
        let now = std::fs::read_to_string(&own).unwrap();
        assert_eq!(now, format!(r#"{{"projects": {{{plain:?}: {{"hasTrustDialogAccepted": true}},{orbit:?}: {{"hasTrustDialogAccepted": true}}}},{}"#, &written[1..]));
        assert_eq!(own.metadata().unwrap().permissions().mode() & 0o777, 0o640);
        assert!(!carried(&own, &[tree, plain.clone(), below, inner]).unwrap() && !base.join("own.json.lock").exists());
        // The home folder is never one of them, with Git or without, nor one
        // whose repository has no main folder.
        let bare = base.join("bare-tree");
        git(&base, &["clone", "-q", "--bare", "orbit", "bare.git"]);
        git(&base.join("bare.git"), &["worktree", "add", "-q", "--detach", bare.to_str().unwrap()]);
        assert_eq!([&orbit, &plain, &bare].map(|at| (named(at, None), named(at, Some(at)))), [(Some(orbit.clone()), None), (Some(plain.clone()), None), (None, None)]);
        ACCOUNTS.with(|accounts| accounts.borrow_mut().clear());
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// It writes its record as it ends, also without its lock: what it read
    /// before is there again then, and not the yes.
    #[test]
    fn a_yes_that_claude_code_writes_over_as_it_ends_is_carried_again() {
        let base = empty("over");
        let own = base.join("own.json");
        std::fs::write(&own, r#"{"projects":{}}"#).unwrap();
        let (names, mut goes) = (["/w/orbit".to_owned()], 0);
        let done = put(&own, &names, crate::patience::patience(), |before, after| {
            goes += 1;
            match goes {
                // Something of its own came in between, and then the same after.
                1 => Ok(false),
                2 => Ok(true),
                _ => crate::hooks::replace(&own, Some(before), after, 0o600),
            }
        });
        assert!(done.unwrap() && goes == 3 && std::fs::read_to_string(&own).unwrap().contains(r#""/w/orbit": {"hasTrustDialogAccepted": true}"#));
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_yes_changes_nothing_else_of_claude_codes_record() {
        let with = |record: &str| with_yes(record, "/w/orbit");
        assert_eq!(with("{}").unwrap(), r#"{"projects": {"/w/orbit": {"hasTrustDialogAccepted": true}}}"#);
        assert_eq!(with(r#"{"a":1,"projects":{}}"#).unwrap(), r#"{"a":1,"projects":{"/w/orbit": {"hasTrustDialogAccepted": true}}}"#);
        assert_eq!(with(r#"{"projects":{"/w":{"x":[]}},"a":1e400}"#).unwrap(), r#"{"projects":{"/w/orbit": {"hasTrustDialogAccepted": true},"/w":{"x":[]}},"a":1e400}"#);
        assert_eq!(with(r#"{"projects":{"/w/orbit":{"allowedTools":["Bash"]}}}"#).unwrap(), r#"{"projects":{"/w/orbit":{"hasTrustDialogAccepted": true,"allowedTools":["Bash"]}}}"#);
        assert_eq!(with(r#"{"projects":{"/w/orbit":{"hasTrustDialogAccepted" : false,"lastCost":0.1}}}"#).unwrap(), r#"{"projects":{"/w/orbit":{"hasTrustDialogAccepted" : true,"lastCost":0.1}}}"#);
        for kept in [r#"{"projects":{"/w/orbit":{"hasTrustDialogAccepted":true}}}"#, r#"{"projects":{"/w/orbit":{"hasTrustDialogAccepted":"no"}}}"#, r#"{"projects":[]}"#, r#"{"projects":{"/w/orbit":7}}"#, "[]", "", "{\"projects\":{}", "{} {}"] {
            assert_eq!(with(kept), None, "{kept}");
        }
    }

    /// One downloaded into a folder that has a yes brings settings and hooks
    /// of its own, which can run commands.
    #[test]
    fn a_yes_ends_where_another_repository_begins() {
        let base = empty("another");
        let (around, orbit) = (base.join("work"), base.join("work/orbit"));
        begun(&orbit);
        begun(&orbit.join("vendor/lantern"));
        git(&orbit, &["worktree", "add", "-q", "--detach", orbit.join("trees/idle").to_str().unwrap()]);
        for folder in ["src", "trees/idle/src", "vendor/lantern/src"] {
            std::fs::create_dir_all(orbit.join(folder)).unwrap();
        }
        std::fs::create_dir_all(around.join("notes/old")).unwrap();
        let yes = |record: &Path, folder: &Path| holds(record, folder, repository(folder).as_deref(), Some(&base));
        assert!(yes(&around, &around) && yes(&around, &around.join("notes/old")));
        assert!(["", "src", "trees/idle/src"].iter().all(|folder| yes(&orbit, &orbit.join(folder)) && !yes(&around, &orbit.join(folder))));
        let inner = orbit.join("vendor/lantern");
        assert!([&inner, &inner.join("src")].iter().all(|folder| yes(&inner, folder) && !yes(&orbit, folder) && !yes(&around, folder)));
        // Said for one folder of a repository, it is for what is in that.
        assert!(yes(&orbit.join("trees"), &orbit.join("trees")) && yes(&orbit.join("trees/idle"), &orbit.join("trees/idle/src")));
        std::fs::remove_dir_all(&base).unwrap();
    }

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

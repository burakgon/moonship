//! A repository's own Git settings that name a program Git runs, and the
//! person's Allow of them. A folder someone sent, or a clone with settings
//! of its own, can name a filter, a merge driver, a credential helper or a
//! hooks folder that Git would run in any step: Moonship runs none of them
//! until a person allowed exactly those settings, kept with the project's
//! allowed actions. Until then the panel's reads run with each of them
//! turned off, and no step runs at all.
use super::{Result, discard::stamp, oid, safe};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;

/// Where a repository's settings run programs that were not allowed.
pub(crate) const UNALLOWED: &str =
    "This repository’s own Git settings run programs. Moonship runs none of them until you allow it in the Moonship window on a computer.";
/// Where a remote in a folder of this computer, which a push runs Git in,
/// has settings of its own that run programs: there is no panel of it to
/// allow them in.
pub(crate) const REMOTE_PROGRAMS: &str = "The remote’s folder has Git settings of its own that run programs. Push to it in Terminal.";

/// One setting of the repository's own that names a program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Program {
    pub key: String,
    pub value: String,
    /// The file it is written in, as Git names it.
    pub file: String,
    /// It is written in a file of the work tree, or names one: what is
    /// pulled changes it.
    pub moves: bool,
}

/// The settings of a repository that run programs, and whether a person
/// allowed them as they are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Programs {
    pub listed: Vec<Program>,
    /// Of exactly these settings and the files they include, whole.
    pub hash: [u8; 32],
    pub allowed: bool,
    /// The set allowed last, where another was: to show what changed.
    pub before: Option<Vec<(String, String)>>,
    /// The repository's settings file.
    pub file: String,
    /// A repository with no work tree, as a remote in a folder is.
    pub bare: bool,
}

impl Programs {
    pub(crate) fn hex(&self) -> String {
        self.hash.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Whether nothing is to be asked: no such setting, or allowed.
    pub(crate) fn clear(&self) -> bool {
        self.listed.is_empty() || self.allowed
    }
}

fn boolean(value: &str) -> bool {
    matches!(value.to_ascii_lowercase().as_str(), "" | "true" | "false" | "yes" | "no" | "on" | "off" | "1" | "0")
}

/// Exactly what `git lfs install` writes, which runs git-lfs itself: no
/// program of the repository's choosing.
fn standard(key: &str, value: &str) -> bool {
    matches!(
        (key, value),
        ("filter.lfs.clean", "git-lfs clean -- %f") | ("filter.lfs.smudge", "git-lfs smudge -- %f") | ("filter.lfs.process", "git-lfs filter-process")
    )
}

/// Whether Git, or git-lfs, which a filter runs, runs a setting's value as
/// a program or reads it as settings: a filter, a merge driver, a
/// credential helper, a hooks folder or a hook, an SSH or proxy command, a
/// signing program, the other end of a remote, an fsmonitor hook, a file
/// of settings it includes, and git-lfs's transfer agents and extensions.
/// Git's names are without case, as Git lists them; a subsection keeps its
/// own.
pub(crate) fn runs(key: &str, value: &str) -> bool {
    // A hooks folder that cannot hold a file is how hooks are turned off.
    if value.trim().is_empty() || standard(key, value) || key == "core.hookspath" && value.trim() == "/dev/null" {
        return false;
    }
    let (section, rest) = key.split_once('.').unwrap_or((key, ""));
    let name = key.rsplit('.').next().unwrap_or_default();
    let sub = rest.contains('.');
    match section {
        "core" => matches!(rest, "sshcommand" | "gitproxy" | "askpass" | "alternaterefscommand" | "hookspath") || rest == "fsmonitor" && !boolean(value),
        "credential" => name == "helper",
        "filter" => sub && matches!(name, "clean" | "smudge" | "process"),
        "merge" => sub && name == "driver",
        "gpg" => name == "program" || rest == "ssh.defaultkeycommand",
        "remote" => sub && matches!(name, "uploadpack" | "receivepack" | "vcs"),
        "hook" => sub && name == "command",
        "include" => rest == "path",
        "includeif" => sub && name == "path",
        "lfs" => {
            rest.starts_with("customtransfer.") && name == "path"
                || name == "standalonetransferagent"
                || rest.starts_with("extension.") && matches!(name, "clean" | "smudge")
        }
        _ => false,
    }
}

/// Whether `path`, as Git would take it from `from`, is in one of the work
/// trees `tops`: this one, and the main checkout of a linked worktree.
fn inside(tops: &[PathBuf], from: &Path, path: &str) -> bool {
    let path = path.trim().strip_prefix("file:").unwrap_or(path.trim());
    if path.is_empty() || path.starts_with('~') {
        return false;
    }
    let at = resolved(from, path);
    tops.iter().any(|top| at.starts_with(top) && !at.starts_with(top.join(".git")))
}

/// `path` as Git takes it from `from`, with no `.` or `..` in it.
fn resolved(from: &Path, path: &str) -> PathBuf {
    let joined = from.join(path);
    let mut parts: Vec<std::path::Component> = Vec::new();
    for part in joined.components() {
        match part {
            std::path::Component::ParentDir => {
                parts.pop();
            }
            std::path::Component::CurDir => {}
            part => parts.push(part),
        }
    }
    parts.iter().collect()
}

/// The settings of a listing of `git config --null --show-origin
/// --show-scope --list` of the work tree `top`, that are the repository's
/// own and run programs. Git names a file relative to `from`: the top, as
/// it goes there before it reads, or the Git folder of a linked worktree.
pub(crate) fn listed(raw: &str, tops: &[PathBuf], from: &Path) -> Vec<Program> {
    let mut fields = raw.split_terminator('\0');
    let mut out = Vec::new();
    while let (Some(scope), Some(origin), Some(entry)) = (fields.next(), fields.next(), fields.next()) {
        let (key, value) = entry.split_once('\n').unwrap_or((entry, ""));
        // What an included file holds is listed with the scope of the file
        // that includes it, and is the repository's own as that file is.
        if !matches!(scope, "local" | "worktree") || !runs(key, value) {
            continue;
        }
        let file = origin.strip_prefix("file:").unwrap_or(origin).to_owned();
        let written = resolved(from, &file);
        let folder = written.parent().unwrap_or(from).to_path_buf();
        // The program a command starts, as the shell takes it out of its
        // quotes.
        let first = value.split_whitespace().next().unwrap_or_default().trim_matches(['"', '\'']);
        let moves = inside(tops, from, &file)
            || match key {
                "core.hookspath" => inside(tops, from, value),
                _ if key == "include.path" || key.starts_with("includeif.") => inside(tops, &folder, value),
                _ => first.contains('/') && inside(tops, from, first),
            };
        // Named from the top of the work tree where it is in it, as a
        // person finds it; else by its whole path.
        let file = match (written.strip_prefix(tops.first().map_or(from, PathBuf::as_path)), file.is_empty()) {
            (_, true) => file,
            (Ok(within), false) => within.to_string_lossy().into_owned(),
            (Err(_), false) => written.to_string_lossy().into_owned(),
        };
        out.push(Program { key: key.to_owned(), value: value.to_owned(), file, moves });
    }
    out
}

/// A plain Git for reading settings, which runs nothing of the
/// repository's, without the settings that turn its programs off: those
/// are worked out from what this reads.
fn bare(root: &str) -> Command {
    let mut git = Command::new("/usr/bin/git");
    git.current_dir(root).args(["--no-pager", "--no-optional-locks", "-c", "core.fsmonitor=false", "-c", "color.ui=false"]);
    for (key, _) in std::env::vars_os() {
        if key.as_encoded_bytes().starts_with(b"GIT_") {
            git.env_remove(key);
        }
    }
    git.env("LC_ALL", "C").env("GIT_ALLOW_PROTOCOL", "").env("GIT_TERMINAL_PROMPT", "0").env("GIT_NO_LAZY_FETCH", "1");
    git
}

fn bare_read(root: &str, args: &[&str]) -> Result<String> {
    let out = super::super::capture(bare(root).args(args), None, Duration::from_secs(8), super::super::LIMIT, false, super::READ)?;
    String::from_utf8(out).map_err(|_| super::INVALID)
}

/// What a repository's settings are read from: its top, its Git folders,
/// and the listing of every setting with where it comes from.
struct Read {
    top: PathBuf,
    /// The work trees whose files can be settings: this one, and the main
    /// checkout of a linked worktree.
    tops: Vec<PathBuf>,
    /// What Git names a file relative to: the top, where it goes first,
    /// or the Git folder of a repository with no work tree.
    cwd: PathBuf,
    own: Vec<PathBuf>,
    raw: String,
    bare: bool,
}

fn read_settings(root: &str) -> Result<Read> {
    // A remote in a folder has no work tree, and Git asked for one fails:
    // its Git folder, where Git goes first there, stands for its top, and
    // no file can be a work tree's.
    let (paths, bare) = match bare_read(root, &["rev-parse", "--path-format=absolute", "--show-toplevel", "--git-dir", "--git-common-dir"]) {
        Ok(paths) => (paths, false),
        Err(_) => {
            let paths = bare_read(root, &["rev-parse", "--path-format=absolute", "--is-bare-repository", "--git-dir", "--git-common-dir"])?;
            let Some(("true", rest)) = paths.split_once('\n') else { return Err(super::READ) };
            (format!("{}\n{rest}", rest.lines().next().unwrap_or_default()), true)
        }
    };
    let mut lines = paths.lines();
    let (Some(top), Some(git), Some(common), None) = (lines.next(), lines.next(), lines.next(), lines.next()) else { return Err(super::READ) };
    if ![top, git, common].iter().all(|path| safe(path) && Path::new(path).is_absolute()) {
        return Err(super::READ);
    }
    let raw = bare_read(root, &["config", "--null", "--show-origin", "--show-scope", "--list"])?;
    let own = vec![Path::new(common).join("config"), Path::new(git).join("config.worktree"), Path::new(git).join("config")];
    let mut tops = if bare { Vec::new() } else { vec![PathBuf::from(top)] };
    if let Some(main) = Path::new(common).parent().filter(|_| !bare && common.ends_with("/.git"))
        && !tops.iter().any(|top| top == main)
    {
        tops.push(main.to_path_buf());
    }
    Ok(Read { top: PathBuf::from(top), tops, cwd: PathBuf::from(top), own, raw, bare })
}

/// The fingerprint of a set: each setting, and every file it is written in
/// other than the repository's own settings files, with all it holds.
fn fingerprint(listed: &[Program], cwd: &Path, own: &[PathBuf]) -> [u8; 32] {
    let mut w = crate::wire::Writer::default();
    w.tag(1).str("programs");
    let mut sorted: Vec<&Program> = listed.iter().collect();
    sorted.sort_by(|a, b| (&a.key, &a.value, &a.file).cmp(&(&b.key, &b.value, &b.file)));
    let mut files = Vec::new();
    for program in sorted {
        w.str(&program.key).str(&program.value).str(&program.file);
        let path = cwd.join(&program.file);
        let canonical = path.canonicalize().unwrap_or(path);
        if !own.iter().any(|own| own.canonicalize().is_ok_and(|own| own == canonical)) && !files.contains(&canonical) {
            files.push(canonical);
        }
    }
    for file in files {
        // A file of settings Git would read, of any size Git reads.
        let text = std::fs::read(&file).unwrap_or_else(|_| b"\0unreadable".to_vec());
        w.str(&file.to_string_lossy()).bytes(&text);
    }
    crate::sys::sha256(&w.finish())
}

/// The project a repository's Allow is kept for: its main checkout.
fn project(root: &str) -> String {
    crate::projects::actions::root_of(root)
}

fn judged(read: &Read) -> Programs {
    let listed = listed(&read.raw, &read.tops, &read.cwd);
    if listed.is_empty() {
        return Programs { file: read.own.first().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(), bare: read.bare, ..Programs::default() };
    }
    let hash = fingerprint(&listed, &read.cwd, &read.own);
    let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    let kept = crate::projects::actions::allowed_programs(&project(&read.top.to_string_lossy()));
    let allowed = kept.iter().any(|p| p.hash == hex);
    let before = (!allowed).then(|| kept.first().map(|p| p.set.clone())).flatten();
    Programs { listed, hash, allowed, before, file: read.own.first().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(), bare: read.bare }
}

/// The repository's settings that run programs, as they are now.
pub(crate) fn programs(root: &str) -> Result<Programs> {
    Ok(judged(&read_settings(root)?))
}

/// Keeps that the person allowed the settings whose fingerprint they were
/// shown: only while they are still exactly those.
pub(crate) fn allow(root: &str, shown: &str) -> std::result::Result<(), String> {
    let now = programs(root)?;
    if now.listed.is_empty() {
        return Ok(());
    }
    if now.hex() != shown || !oid(shown) {
        return Err("The repository’s settings changed since they were shown. Look at them again.".into());
    }
    let set = now.listed.iter().map(|p| (p.key.clone(), p.value.clone())).collect();
    let top = bare_read(root, &["rev-parse", "--path-format=absolute", "--show-toplevel"])?;
    crate::projects::actions::allow_programs(&project(top.trim_end()), shown, set)?;
    forget(root);
    Ok(())
}

/// Forgets every set of the repository's settings a person allowed: none
/// of its programs runs again until a person allows them anew.
pub(crate) fn disallow(root: &str) -> std::result::Result<(), String> {
    let top = bare_read(root, &["rev-parse", "--path-format=absolute", "--show-toplevel"])?;
    crate::projects::actions::forget_programs(&project(top.trim_end()))?;
    forget(root);
    Ok(())
}

/// The settings that turn off, for one Git command, each program of the
/// repository's own settings that was not allowed: a filter does nothing,
/// a merge driver leaves a conflict, a credential helper or an SSH command
/// of its own gives way to the plain one. And the fsmonitor, unless its
/// hook was allowed.
fn turned_off(programs: &Programs) -> Vec<String> {
    let mut off = Vec::new();
    let mut set = |key: String, value: &str| {
        let pair = format!("{key}={value}");
        if !off.contains(&pair) {
            off.push(pair);
        }
    };
    let fsmonitor = programs.allowed && programs.listed.iter().any(|p| p.key == "core.fsmonitor");
    if !fsmonitor {
        set("core.fsmonitor".into(), "false");
    }
    if programs.allowed {
        return off.into_iter().flat_map(|pair| ["-c".to_owned(), pair]).collect();
    }
    let middle = |key: &str| key.split_once('.').and_then(|(_, rest)| rest.rsplit_once('.')).map(|(sub, _)| sub.to_owned());
    for program in &programs.listed {
        let key = program.key.as_str();
        let section = key.split('.').next().unwrap_or_default();
        match section {
            "filter" | "lfs" => {
                let driver = if section == "lfs" { Some("lfs".to_owned()) } else { middle(key) };
                if let Some(driver) = driver {
                    for name in ["clean", "smudge", "process"] {
                        set(format!("filter.{driver}.{name}"), "");
                    }
                    set(format!("filter.{driver}.required"), "false");
                }
            }
            "merge" => set(program.key.clone(), "false"),
            "credential" => set(program.key.clone(), ""),
            "core" => match key {
                "core.sshcommand" => set(program.key.clone(), "ssh"),
                "core.gitproxy" | "core.askpass" => set(program.key.clone(), ""),
                "core.alternaterefscommand" => set(program.key.clone(), "true"),
                "core.hookspath" => set(program.key.clone(), "/dev/null"),
                _ => {}
            },
            "remote" if key.ends_with(".uploadpack") => set(program.key.clone(), "git-upload-pack"),
            "remote" if key.ends_with(".receivepack") => set(program.key.clone(), "git-receive-pack"),
            // A remote helper of the repository's choosing: none, so that
            // Git finds no helper to run.
            "remote" if key.ends_with(".vcs") => set(program.key.clone(), ""),
            "hook" => set(program.key.clone(), "true"),
            "gpg" => set(program.key.clone(), "false"),
            _ => {}
        }
    }
    off.into_iter().flat_map(|pair| ["-c".to_owned(), pair]).collect()
}

/// What a folder's answer was worked out from, and the answer.
struct Kept {
    stamps: Vec<(PathBuf, Vec<u8>)>,
    off: Vec<String>,
}

static KEPT: Mutex<Option<HashMap<String, Kept>>> = Mutex::new(None);

/// The files whose change can change the answer: the settings files, the
/// files they include, the branch for an include by branch, and where the
/// Allow is kept.
fn watched(read: &Read) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = read.own.clone();
    if let Some(git) = read.own.get(2).and_then(|config| config.parent()) {
        files.push(git.join("HEAD"));
    }
    let mut fields = read.raw.split_terminator('\0');
    while let (Some(_), Some(origin), Some(entry)) = (fields.next(), fields.next(), fields.next()) {
        let file = read.cwd.join(origin.strip_prefix("file:").unwrap_or(origin));
        let key = entry.split_once('\n').map_or(entry, |(key, _)| key);
        if (key == "include.path" || key.starts_with("includeif.") && key.ends_with(".path"))
            && let Some(value) = entry.split_once('\n').map(|(_, value)| value)
        {
            files.push(file.parent().unwrap_or(&read.cwd).join(value));
        }
        if !files.contains(&file) {
            files.push(file);
        }
    }
    files.extend(crate::projects::actions::store_path());
    files
}

/// The settings each Git command in `folder` is given, so that it runs no
/// program of the repository's own that was not allowed: worked out again
/// whenever a settings file, a file one includes or what was allowed
/// changed.
pub(crate) fn neutral(folder: &str) -> Vec<String> {
    let plain = || vec!["-c".to_owned(), "core.fsmonitor=false".to_owned()];
    if let Ok(mut kept) = KEPT.lock()
        && let Some(known) = kept.get_or_insert_with(HashMap::new).get(folder)
        && known.stamps.iter().all(|(file, was)| stamp(file) == *was)
    {
        return known.off.clone();
    }
    let Ok(read) = read_settings(folder) else { return plain() };
    let files = watched(&read);
    let stamps: Vec<(PathBuf, Vec<u8>)> = files.iter().map(|file| (file.clone(), stamp(file))).collect();
    let off = turned_off(&judged(&read));
    if let Ok(mut kept) = KEPT.lock() {
        let kept = kept.get_or_insert_with(HashMap::new);
        if kept.len() > 256 {
            kept.clear();
        }
        kept.insert(folder.to_owned(), Kept { stamps, off: off.clone() });
    }
    off
}

/// Works the answer out again at the next command.
fn forget(folder: &str) {
    if let Ok(mut kept) = KEPT.lock()
        && let Some(kept) = kept.as_mut()
    {
        kept.retain(|known, _| known != folder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_settings_that_run_a_program_are_asked_for_and_git_lfs_as_it_installs_itself_is_not() {
        for (key, value) in [
            ("filter.nbstripout.clean", "python -m nbstripout"),
            ("filter.git-crypt.smudge", "\"git-crypt\" smudge"),
            ("merge.npm-merge-driver.driver", "npx npm-merge-driver merge %A %O %B %P"),
            ("credential.helper", "store"),
            ("credential.https://example.invalid.helper", "store"),
            ("core.hookspath", ".husky"),
            ("core.fsmonitor", ".git/hooks/query-watchman"),
            ("core.sshcommand", "ssh -i key"),
            ("remote.origin.uploadpack", "sh run"),
            ("hook.lint.command", "make lint"),
            ("gpg.program", "my-gpg"),
            ("gpg.ssh.program", "my-ssh-keygen"),
            ("include.path", "../shared.gitconfig"),
            ("includeif.onbranch:main.path", "main.gitconfig"),
            ("lfs.customtransfer.agent.path", "./agent"),
            ("lfs.standalonetransferagent", "agent"),
            ("lfs.https://example.invalid/.standalonetransferagent", "agent"),
            ("lfs.extension.foo.clean", "foo clean %f"),
            ("filter.lfs.clean", "git-lfs clean --skip -- %f"),
        ] {
            assert!(runs(key, value), "{key}");
        }
        for (key, value) in [
            ("http.postbuffer", "524288000"),
            ("http.proxy", "http://proxy.invalid:3128"),
            ("core.hookspath", "/dev/null"),
            ("credential.usehttppath", "true"),
            ("core.fsmonitor", "true"),
            ("core.editor", "vim"),
            ("diff.x.textconv", "cat"),
            ("filter.x.required", "true"),
            ("filter.lfs.clean", "git-lfs clean -- %f"),
            ("filter.lfs.smudge", "git-lfs smudge -- %f"),
            ("filter.lfs.process", "git-lfs filter-process"),
            ("credential.helper", ""),
            ("remote.origin.url", "https://example.invalid/r.git"),
        ] {
            assert!(!runs(key, value), "{key}");
        }
    }

    #[test]
    fn a_setting_written_in_or_naming_a_file_of_the_work_tree_moves_with_what_is_pulled() {
        let top = Path::new("/w/orbit");
        let raw = "local\0file:.git/config\0core.hookspath\n.husky\0local\0file:.git/config\0include.path\n../shared.gitconfig\0local\0file:.git/../shared.gitconfig\0filter.x.clean\ncat\0local\0file:.git/config\0credential.helper\nstore\0global\0file:/h/.gitconfig\0core.sshcommand\nssh\0local\0file:.git/config\0filter.nb.clean\n\"/usr/local/bin/python3\" -m nbstripout\0local\0file:.git/config\0filter.tool.smudge\n\"tools/smudge\" %f\0";
        let listed = listed(raw, &[top.to_path_buf()], top);
        let moves: Vec<(&str, bool)> = listed.iter().map(|p| (p.key.as_str(), p.moves)).collect();
        assert_eq!(
            moves,
            [("core.hookspath", true), ("include.path", true), ("filter.x.clean", true), ("credential.helper", false), ("filter.nb.clean", false), ("filter.tool.smudge", true)]
        );
    }
}

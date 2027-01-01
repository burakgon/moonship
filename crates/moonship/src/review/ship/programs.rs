//! A repository's own Git settings that name a program Git runs, and the
//! person's Allow of them. A folder someone sent, or a clone with settings
//! of its own, can name a filter, a merge driver, a credential helper or a
//! hooks folder that Git would run in any step: Moonship runs none of them
//! until a person allowed exactly those settings, kept with the project's
//! allowed actions. Until then the panel's reads run with each of them
//! turned off, and no step runs at all.
//!
//! Every part of Moonship starts Git through `git` here, which carries
//! what turns them off: which program that is, `which` says to this file
//! alone.
use super::{Result, discard::stamp, oid, safe, which};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;

/// Why no Git runs in a repository whose settings could not be read: each
/// says what was in the way.
pub(crate) const LONG: &str = "This repository’s Git settings are longer than Moonship reads (2 MB), so it runs no Git there. Look at them in Terminal.";
pub(crate) const SLOW: &str = "Git took longer than 8 seconds to list this repository’s settings, so Moonship runs no Git there for now. Refresh to try again.";
pub(crate) const NAMES: &str = "This repository’s Git folder or one of its settings has a name that is not plain text, so Moonship runs no Git there. Look at it in Terminal.";
pub(crate) const UNREAD: &str = "Moonship could not read this repository’s Git settings, so it runs no Git there. Look at them in Terminal.";
/// Where the repository's settings put its work tree in another folder
/// than the project's: the projects say which two.
pub(crate) const ELSEWHERE: &str = "This repository’s settings put its files in another folder (core.worktree), so Moonship runs no Git here.";
/// A proxy program for every remote, which Git cannot be told to leave.
pub(crate) const PROXY: &str = "This repository’s own setting core.gitProxy runs a program for each remote, and Git cannot be told to leave it out: Moonship reaches no remote here until you allow it in the Moonship window.";

/// Where a repository's settings run programs that were not allowed.
pub(crate) const UNALLOWED: &str =
    "This repository’s own Git settings run programs. Moonship runs none of them until you allow it in the Moonship window on a computer, in Moonship 0.29 or later: press Allow in the project’s Changes panel.";
/// Where a remote in a folder of this computer, which a push runs Git in,
/// has settings of its own that run programs: there is no panel of it to
/// allow them in.
pub(crate) const REMOTE_PROGRAMS: &str = "The remote’s folder has Git settings of its own that run programs. Push to it in Terminal.";

/// One setting of the repository's own that names a program, or one of
/// the hooks in its Git folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Program {
    /// A setting's name, or a hook's.
    pub key: String,
    /// As text, to be shown; a hook's is its sha256.
    pub value: String,
    /// The value exactly as Git has it, which the fingerprint holds.
    pub bytes: Vec<u8>,
    /// The file it is written in, as Git names it.
    pub file: String,
    /// It is written in a file of the work tree, or names one: what is
    /// pulled changes it.
    pub moves: bool,
    /// A hook of the Git folder, not a setting.
    pub hook: bool,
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
        "remote" => sub && matches!(name, "uploadpack" | "receivepack" | "vcs" | "proxy"),
        // How a look at the remote goes: through which proxy, to which
        // address, with which certificate and cookies. Only what tunes a
        // transfer asks nothing.
        "http" => !matches!(name, "postbuffer" | "lowspeedlimit" | "lowspeedtime" | "version" | "maxrequests" | "useragent"),
        // A diff of the repository's choosing: every diff Moonship makes
        // leaves them out, and they are asked for all the same.
        "diff" => rest == "external" || sub && matches!(name, "command" | "textconv"),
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

/// The hooks Git runs, by their names: any other file in the folder never
/// runs.
const HOOK_NAMES: &[&str] = &[
    "applypatch-msg", "pre-applypatch", "post-applypatch", "pre-commit", "pre-merge-commit", "prepare-commit-msg", "commit-msg", "post-commit",
    "pre-rebase", "post-checkout", "post-merge", "pre-push", "pre-receive", "update", "proc-receive", "post-receive", "post-update",
    "reference-transaction", "push-to-checkout", "pre-auto-gc", "post-rewrite", "sendemail-validate", "fsmonitor-watchman",
    "p4-changelist", "p4-prepare-changelist", "p4-post-changelist", "p4-pre-submit", "post-index-change",
];

/// Exactly what `git lfs install` writes as a hook, in any of its versions
/// and languages, read by what it holds and not by its name: a line that
/// says git-lfs is missing, which runs nothing, and `git lfs` itself.
fn lfs_hook(name: &str, body: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(body) else { return false };
    let lines: Vec<&str> = text.lines().map(str::trim_end).filter(|line| !line.is_empty()).collect();
    let [shebang, guard, run] = lines.as_slice() else { return false };
    let said = guard.strip_prefix("command -v git-lfs >/dev/null 2>&1 || { ").and_then(|rest| rest.strip_suffix("; exit 2; }"));
    let words = said.and_then(|said| said.strip_prefix(r#"printf >&2 "\n%s\n\n" ""#).or_else(|| said.strip_prefix(r#"echo >&2 ""#))).and_then(|rest| rest.strip_suffix('"'));
    // Words in double quotes run nothing where they hold no `$`, backquote
    // or quote, and a backslash only before an `n`.
    let inert = words.is_some_and(|words| !words.contains(['$', '`', '"']) && words.split('\\').skip(1).all(|after| after.starts_with('n')));
    *shebang == "#!/bin/sh" && inert && *run == format!("git lfs {name} \"$@\"")
}

/// The hooks Git runs from `folder`: each one's name, its file and what that
/// holds. Those of Git LFS, which run nothing else, are left out.
fn active(folder: &Path) -> Vec<(String, PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str().filter(|name| HOOK_NAMES.contains(name)) else { continue };
        let path = entry.path();
        let Ok(meta) = std::fs::metadata(&path) else { continue };
        if !meta.is_file() || meta.permissions().mode() & 0o111 == 0 {
            continue;
        }
        let body = std::fs::read(&path).unwrap_or_default();
        if !lfs_hook(name, &body) {
            out.push((name.to_owned(), path, body));
        }
    }
    out
}

/// The names of the hooks Git runs for whoever works in `folder`, wherever it
/// has them from. None where it cannot tell.
pub(crate) fn hooks_in(folder: &Path) -> Option<Vec<String>> {
    let at = bare_read(folder, &["rev-parse", "--path-format=absolute", "--git-path", "hooks"]).ok()?;
    Some(active(Path::new(at.trim_end_matches('\n'))).into_iter().map(|(name, ..)| name).collect())
}

/// The hooks of the repository's Git folder that Git runs, each by its name
/// and its sha256: only where the hooks folder is the Git folder's own. A
/// `core.hooksPath` of the repository's is a setting, and the person's
/// own is theirs.
fn hooks(top: &Path, common: &Path, folder: &Path) -> Vec<Program> {
    if folder != common.join("hooks") {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (key, path, body) in active(folder) {
        let hex: String = crate::sys::sha256(&body).iter().map(|b| format!("{b:02x}")).collect();
        let value = format!("sha256 {hex}");
        let file = path.strip_prefix(top).map_or_else(|_| path.to_string_lossy().into_owned(), |within| within.to_string_lossy().into_owned());
        out.push(Program { key, bytes: value.clone().into_bytes(), value, file, moves: false, hook: true });
    }
    out.sort_by(|a, b| a.key.cmp(&b.key));
    out
}

/// Whether a word of a command is a file of a work tree that the command
/// runs or reads: a path in it, or the name of a file at its top.
fn named_file(tops: &[PathBuf], from: &Path, word: &str) -> bool {
    !word.is_empty()
        && !word.starts_with('-')
        && !word.contains("://")
        && (word.contains('/') || resolved(from, word).is_file())
        && inside(tops, from, word)
}

/// The settings of a listing of `git config --null --show-origin
/// --show-scope --list` of the work tree `top`, that are the repository's
/// own and run programs. Git names a file relative to `from`: the top, as
/// it goes there before it reads, or the Git folder of a linked worktree.
/// A value is any bytes, as Git takes it; a name of the repository's own
/// that is not text is refused.
pub(crate) fn listed(raw: &[u8], tops: &[PathBuf], from: &Path) -> Result<Vec<Program>> {
    let mut fields = raw.split(|&b| b == 0);
    let mut out = Vec::new();
    while let (Some(scope), Some(origin), Some(entry)) = (fields.next(), fields.next(), fields.next()) {
        let (key, value) = match entry.iter().position(|&b| b == b'\n') {
            Some(at) => (&entry[..at], &entry[at + 1..]),
            None => (entry, &b""[..]),
        };
        // What an included file holds is listed with the scope of the file
        // that includes it, and is the repository's own as that file is.
        if !matches!(scope, b"local" | b"worktree") {
            continue;
        }
        let Ok(key) = std::str::from_utf8(key) else { return Err(NAMES) };
        let text = String::from_utf8_lossy(value);
        if !runs(key, &text) {
            continue;
        }
        let origin = String::from_utf8_lossy(origin);
        let file = origin.strip_prefix("file:").unwrap_or(&origin).to_owned();
        let written = resolved(from, &file);
        let folder = written.parent().unwrap_or(from).to_path_buf();
        let moves = inside(tops, from, &file)
            || match key {
                "core.hookspath" => inside(tops, from, &text),
                _ if key == "include.path" || key.starts_with("includeif.") => inside(tops, &folder, &text),
                // Any word of the command, as the shell takes it out of its
                // quotes: `sh tools/clean.sh` runs a file of the work tree.
                _ => text.split_whitespace().map(|word| word.trim_matches(['"', '\''])).any(|word| named_file(tops, from, word)),
            };
        // Named from the top of the work tree where it is in it, as a
        // person finds it; else by its whole path.
        let file = match (written.strip_prefix(tops.first().map_or(from, PathBuf::as_path)), file.is_empty()) {
            (_, true) => file,
            (Ok(within), false) => within.to_string_lossy().into_owned(),
            (Err(_), false) => written.to_string_lossy().into_owned(),
        };
        out.push(Program { key: key.to_owned(), value: text.into_owned(), bytes: value.to_vec(), file, moves, hook: false });
    }
    Ok(out)
}

/// A plain Git for reading settings, which runs nothing of the
/// repository's, without the settings that turn its programs off: those
/// are worked out from what this reads. It runs only `rev-parse` and
/// `config --list`, neither of which starts a program.
fn bare(root: &Path) -> Command {
    let mut git = Command::new(which::git());
    git.current_dir(root).args(["--no-pager", "--no-optional-locks", "-c", "core.fsmonitor=false", "-c", "color.ui=false"]);
    for (key, _) in std::env::vars_os() {
        if key.as_encoded_bytes().starts_with(b"GIT_") {
            git.env_remove(key);
        }
    }
    git.env("LC_ALL", "C").env("GIT_ALLOW_PROTOCOL", "").env("GIT_TERMINAL_PROMPT", "0").env("GIT_NO_LAZY_FETCH", "1");
    git
}

/// What the plain Git prints, or why it could not be read.
fn bare_bytes(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    super::super::capture(bare(root).args(args), None, Duration::from_secs(8), super::super::LIMIT, false, UNREAD).map_err(|reason| match reason {
        reason if reason == super::super::LARGE => LONG,
        reason if reason == super::super::BUSY => SLOW,
        _ => UNREAD,
    })
}

fn bare_read(root: &Path, args: &[&str]) -> Result<String> {
    String::from_utf8(bare_bytes(root, args)?).map_err(|_| NAMES)
}

/// What a repository's settings are read from: its top, its Git folders,
/// the listing of every setting with where it comes from, and the hooks of
/// its Git folder.
struct Read {
    top: PathBuf,
    /// The work trees whose files can be settings: this one, and the main
    /// checkout of a linked worktree.
    tops: Vec<PathBuf>,
    /// What Git names a file relative to: the top, where it goes first,
    /// or the Git folder of a repository with no work tree.
    cwd: PathBuf,
    own: Vec<PathBuf>,
    raw: Vec<u8>,
    bare: bool,
    hooks: Vec<Program>,
    /// The folder Git runs hooks from.
    hook_dir: PathBuf,
}

fn read_settings(root: &Path) -> Result<Read> {
    // A remote in a folder has no work tree, and Git asked for one fails:
    // its Git folder, where Git goes first there, stands for its top, and
    // no file can be a work tree's.
    let (paths, bare) = match bare_read(root, &["rev-parse", "--path-format=absolute", "--show-toplevel", "--git-dir", "--git-common-dir", "--git-path", "hooks"]) {
        Ok(paths) => (paths, false),
        Err(reason) if reason != UNREAD => return Err(reason),
        Err(_) => {
            let paths = bare_read(root, &["rev-parse", "--path-format=absolute", "--is-bare-repository", "--git-dir", "--git-common-dir", "--git-path", "hooks"])?;
            let Some(("true", rest)) = paths.split_once('\n') else { return Err(UNREAD) };
            (format!("{}\n{rest}", rest.lines().next().unwrap_or_default()), true)
        }
    };
    let mut lines = paths.lines();
    let (Some(top), Some(git), Some(common), Some(hook_dir), None) = (lines.next(), lines.next(), lines.next(), lines.next(), lines.next()) else { return Err(UNREAD) };
    if ![top, git, common, hook_dir].iter().all(|path| safe(path) && Path::new(path).is_absolute()) {
        return Err(NAMES);
    }
    let raw = bare_bytes(root, &["config", "--null", "--show-origin", "--show-scope", "--list"])?;
    let own = vec![Path::new(common).join("config"), Path::new(git).join("config.worktree"), Path::new(git).join("config")];
    let mut tops = if bare { Vec::new() } else { vec![PathBuf::from(top)] };
    if let Some(main) = Path::new(common).parent().filter(|_| !bare && common.ends_with("/.git"))
        && !tops.iter().any(|top| top == main)
    {
        tops.push(main.to_path_buf());
    }
    // The hooks of a remote in a folder are told on a push to it.
    let hooks = if bare { Vec::new() } else { hooks(Path::new(top), Path::new(common), Path::new(hook_dir)) };
    Ok(Read { top: PathBuf::from(top), tops, cwd: PathBuf::from(top), own, raw, bare, hooks, hook_dir: PathBuf::from(hook_dir) })
}

/// The fingerprint of a set: each setting and hook, and every file it is
/// written in other than the repository's own settings files, with all it
/// holds.
fn fingerprint(listed: &[Program], cwd: &Path, own: &[PathBuf]) -> [u8; 32] {
    let mut w = crate::wire::Writer::default();
    w.tag(1).str("programs");
    let mut sorted: Vec<&Program> = listed.iter().collect();
    sorted.sort_by(|a, b| (&a.key, &a.bytes, &a.file).cmp(&(&b.key, &b.bytes, &b.file)));
    let mut files = Vec::new();
    for program in sorted {
        w.str(&program.key).bytes(&program.bytes).str(&program.file);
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

fn judged(read: &Read) -> Result<Programs> {
    let mut listed = listed(&read.raw, &read.tops, &read.cwd)?;
    listed.extend(read.hooks.iter().cloned());
    let file = read.own.first().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    if listed.is_empty() {
        return Ok(Programs { file, bare: read.bare, ..Programs::default() });
    }
    let hash = fingerprint(&listed, &read.cwd, &read.own);
    let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    let kept = crate::projects::actions::allowed_programs(&project(&read.top.to_string_lossy()));
    let allowed = kept.iter().any(|p| p.hash == hex);
    let before = (!allowed).then(|| kept.first().map(|p| p.set.clone())).flatten();
    Ok(Programs { listed, hash, allowed, before, file, bare: read.bare })
}

/// The repository's settings that run programs, and its hooks, as they
/// are now.
pub(crate) fn programs(root: &str) -> Result<Programs> {
    judged(&read_settings(Path::new(root))?)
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
    let top = bare_read(Path::new(root), &["rev-parse", "--path-format=absolute", "--show-toplevel"])?;
    crate::projects::actions::allow_programs(&project(top.trim_end()), shown, set)?;
    forget(root);
    Ok(())
}

/// Forgets every set of the repository's settings a person allowed: none
/// of its programs runs again until a person allows them anew.
pub(crate) fn disallow(root: &str) -> std::result::Result<(), String> {
    let top = bare_read(Path::new(root), &["rev-parse", "--path-format=absolute", "--show-toplevel"])?;
    crate::projects::actions::forget_programs(&project(top.trim_end()))?;
    forget(root);
    Ok(())
}

/// The settings that turn off, for one Git command, each program of the
/// repository's own settings that was not allowed: a filter does nothing,
/// a merge driver leaves a conflict, a credential helper or an SSH command
/// of its own gives way to the plain one, a look at a remote goes through
/// no proxy, certificate or cookie file of the repository's choosing, and
/// its hooks are off. And the fsmonitor, unless its hook was allowed. Each
/// is a name and its value, given whole.
fn turned_off(programs: &Programs) -> Vec<(String, String)> {
    let mut off: Vec<(String, String)> = Vec::new();
    let mut set = |key: String, value: &str| {
        if !off.iter().any(|(k, v)| *k == key && v == value) {
            off.push((key, value.to_owned()));
        }
    };
    let fsmonitor = programs.allowed && programs.listed.iter().any(|p| p.key == "core.fsmonitor");
    if !fsmonitor {
        set("core.fsmonitor".into(), "false");
    }
    if programs.allowed {
        return off;
    }
    let middle = |key: &str| key.split_once('.').and_then(|(_, rest)| rest.rsplit_once('.')).map(|(sub, _)| sub.to_owned());
    for program in &programs.listed {
        if program.hook {
            set("core.hookspath".into(), "/dev/null");
            continue;
        }
        let key = program.key.as_str();
        let section = key.split('.').next().unwrap_or_default();
        let name = key.rsplit('.').next().unwrap_or_default();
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
            "remote" if key.ends_with(".proxy") => set(program.key.clone(), ""),
            // The same name, for a setting by address wins over one
            // without: the certificate is checked, no cookie is kept, and
            // a list or a path is emptied.
            "http" => set(
                program.key.clone(),
                match name {
                    "sslverify" | "schannelcheckrevoke" => "true",
                    "savecookies" => "false",
                    _ => "",
                },
            ),
            "diff" => set(program.key.clone(), ""),
            "hook" => set(program.key.clone(), "true"),
            "gpg" => set(program.key.clone(), "false"),
            _ => {}
        }
    }
    off
}

/// What a folder's answer was worked out from, and the answer: the
/// settings to give, or why no Git runs there. A reason is kept for a few
/// seconds, so that a slow repository is not read again at every command,
/// and no longer than what may be in the way stands as it was: once that
/// is mended, the next command reads again. Of a folder that went while it
/// was read none is kept: it is read as soon as it is back.
struct Kept {
    stamps: Vec<(PathBuf, Vec<u8>)>,
    off: Result<Vec<(String, String)>>,
    at: std::time::Instant,
}

static KEPT: Mutex<Option<HashMap<PathBuf, Kept>>> = Mutex::new(None);

/// The person's home, for an included file named from it.
fn home_of(path: &str) -> Option<PathBuf> {
    let rest = path.strip_prefix("~/")?;
    std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_absolute()).map(|home| home.join(rest))
}

/// A watched file as it is: its stamp, and for a link also that of the file
/// it leads to, which is what is read.
fn seen(path: &Path) -> Vec<u8> {
    let mut seen = stamp(path);
    if path.is_symlink() {
        seen.extend(path.canonicalize().map(|file| stamp(&file)).unwrap_or_default());
    }
    seen
}

/// The person's own settings files, whether they are there or not: what is
/// written in one later, Git reads at its next command.
fn persons() -> Vec<PathBuf> {
    let folder = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|at| at.is_absolute());
    let Some(home) = folder("HOME") else { return Vec::new() };
    vec![home.join(".gitconfig"), folder("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config")).join("git/config")]
}

/// The files whose change can change the answer: the settings files, the
/// files they include, the branch for an include by branch, the hooks and
/// their folder, and where the Allow is kept.
fn watched(read: &Read) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = read.own.clone();
    files.extend(persons());
    if let Some(git) = read.own.get(2).and_then(|config| config.parent()) {
        files.push(git.join("HEAD"));
    }
    let mut fields = read.raw.split(|&b| b == 0);
    while let (Some(_), Some(origin), Some(entry)) = (fields.next(), fields.next(), fields.next()) {
        let origin = OsStr::from_bytes(origin.strip_prefix(b"file:").unwrap_or(origin));
        let file = read.cwd.join(origin);
        let (key, value) = match entry.iter().position(|&b| b == b'\n') {
            Some(at) => (&entry[..at], &entry[at + 1..]),
            None => (entry, &b""[..]),
        };
        if key == b"include.path" || key.starts_with(b"includeif.") && key.ends_with(b".path") {
            let value = OsStr::from_bytes(value);
            let named = value.to_str().and_then(home_of).unwrap_or_else(|| file.parent().unwrap_or(&read.cwd).join(value));
            files.push(named);
        }
        if !files.contains(&file) {
            files.push(file);
        }
    }
    files.push(read.hook_dir.clone());
    files.extend(read.hooks.iter().map(|hook| read.cwd.join(&hook.file)));
    files.extend(crate::projects::actions::store_path());
    files
}

/// The files that can be in the way of reading a repository's settings, as
/// far as they are known without Git: the file that names a linked work
/// tree's Git folder, that folder's HEAD and settings, those of the checkout
/// it is linked from, and the person's own settings, which also say whose
/// folders Git takes.
fn in_the_way(folder: &Path) -> Vec<PathBuf> {
    use std::io::Read;
    // One short line; a pipe or a device of that name is not read.
    let named = |file: &Path| {
        let mut words = String::new();
        std::fs::File::open(Some(file).filter(|file| file.is_file())?).ok()?.take(8 << 10).read_to_string(&mut words).ok()?;
        Some(words)
    };
    let folder = folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf());
    let mut files = Vec::new();
    for at in folder.ancestors() {
        let dot = at.join(".git");
        let git = if dot.is_dir() {
            dot
        } else if let Some(words) = named(&dot) {
            files.push(dot);
            at.join(words.strip_prefix("gitdir:").unwrap_or_default().trim())
        } else if at.join("HEAD").is_file() {
            at.to_path_buf()
        } else {
            continue;
        };
        let shared = named(&git.join("commondir")).map_or_else(|| git.clone(), |words| git.join(words.trim()));
        files.extend(["HEAD", "commondir", "config.worktree"].map(|name| git.join(name)));
        files.extend(["HEAD", "config"].map(|name| shared.join(name)));
    }
    files.extend(persons());
    files
}

/// Whether Git finds a repository at `folder`: a `.git` there or in a
/// folder above, as a Git folder or a file that names one, or a repository
/// without a work tree. An empty `.git` is none, as Git says. The folder is
/// walked as the system resolves it, as Git takes it: a link into a
/// repository's subfolder is in that repository.
fn repository(folder: &Path) -> bool {
    let git_folder = |at: &Path| at.join("HEAD").is_file() && at.join("objects").is_dir() && at.join("refs").is_dir();
    let folder = folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf());
    folder.ancestors().any(|at| at.join(".git").is_file() || git_folder(&at.join(".git")) || git_folder(at))
}

/// The settings each Git command in `folder` is given, so that it runs no
/// program of the repository's own that was not allowed: worked out again
/// whenever a settings file, a file one includes, a hook or what was
/// allowed changed. Where they cannot be read, or the repository's work
/// tree is another folder, the reason: no Git runs there.
fn neutral(folder: &Path) -> Result<Vec<(String, String)>> {
    let plain = || vec![("core.fsmonitor".to_owned(), "false".to_owned())];
    if !repository(folder) {
        return Ok(plain());
    }
    if let Ok(mut kept) = KEPT.lock()
        && let Some(known) = kept.get_or_insert_with(HashMap::new).get(folder)
        && (known.off.is_ok() || known.at.elapsed() < Duration::from_secs(5))
        && known.stamps.iter().all(|(file, was)| seen(file) == *was)
    {
        return known.off.clone();
    }
    // A watched file changed at or after the read began may have changed
    // while it was read: that answer is not kept, and the next call reads
    // again. This call runs with what was read, which is no wall either.
    let began = std::time::SystemTime::now();
    let changed = |file: &Path| {
        use std::os::unix::fs::MetadataExt;
        let at = |meta: std::fs::Metadata| Some(std::time::UNIX_EPOCH + Duration::new(u64::try_from(meta.ctime()).ok()?, u32::try_from(meta.ctime_nsec()).ok()?));
        // A link, and what it leads to.
        std::fs::symlink_metadata(file).ok().and_then(at).max(std::fs::metadata(file).ok().and_then(at))
    };
    let mut settled = true;
    let mut taken = |files: Vec<PathBuf>| -> Vec<(PathBuf, Vec<u8>)> {
        settled = files.iter().all(|file| changed(file).is_none_or(|at| at < began));
        files.into_iter().map(|file| { let was = seen(&file); (file, was) }).collect()
    };
    let (stamps, off) = match read_settings(folder) {
        Ok(read) => {
            let stamps = taken(watched(&read));
            // The folder is in the work tree Git takes for it, or no Git
            // runs: `core.worktree` can name any other.
            let within = |top: &Path| folder.canonicalize().ok().zip(top.canonicalize().ok()).is_some_and(|(folder, top)| folder.starts_with(top));
            let off = if read.bare || within(&read.top) { judged(&read).map(|programs| turned_off(&programs)) } else { Err(ELSEWHERE) };
            (stamps, off)
        }
        Err(reason) => (taken(in_the_way(folder)), Err(reason)),
    };
    let stands = off.is_ok() || folder.is_dir();
    if settled && stands && let Ok(mut kept) = KEPT.lock() {
        let kept = kept.get_or_insert_with(HashMap::new);
        if kept.len() > 256 {
            kept.clear();
        }
        kept.insert(folder.to_path_buf(), Kept { stamps, off: off.clone(), at: std::time::Instant::now() });
    }
    off
}

/// Git, as every part of Moonship starts it in `folder`: none of the `GIT_`
/// variables of whoever started Moonship, no prompt, no transport for what
/// reads (one that reaches a remote names its own), and the settings that
/// turn off each program of the repository's own that a person did not
/// allow, given through the environment so that a name with "=" in it is
/// given whole. Where the settings cannot be read, no Git: the reason.
pub(crate) fn git(folder: &Path) -> Result<Command> {
    let off = neutral(folder)?;
    let mut git = Command::new(which::git());
    git.current_dir(folder);
    for (key, _) in std::env::vars_os() {
        if key.as_encoded_bytes().starts_with(b"GIT_") {
            git.env_remove(key);
        }
    }
    git.env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_CONFIG_COUNT", off.len().to_string());
    for (at, (key, value)) in off.iter().enumerate() {
        git.env(format!("GIT_CONFIG_KEY_{at}"), key).env(format!("GIT_CONFIG_VALUE_{at}"), value);
    }
    Ok(git)
}

/// The card's heading and a refusal's first words: what of the
/// repository's own runs programs.
pub(crate) fn heading(settings: bool, hooks: bool) -> &'static str {
    match (settings, hooks) {
        (true, true) => "This repository’s own Git settings and hooks run programs",
        (false, true) => "This repository’s own Git hooks run programs",
        _ => "This repository’s own Git settings run programs",
    }
}

/// The top of the work tree Git takes for `folder`, as it says.
pub(crate) fn top_of(folder: &str) -> Option<String> {
    let top = bare_read(Path::new(folder), &["rev-parse", "--path-format=absolute", "--show-toplevel"]).ok()?;
    Some(top.trim_end_matches('\n').to_owned()).filter(|top| !top.is_empty())
}

/// Whether `reason` is why no Git runs in a repository at all: its
/// settings could not be read, or its work tree is another folder.
pub(crate) fn unread(reason: &str) -> bool {
    [LONG, SLOW, NAMES, UNREAD, ELSEWHERE].contains(&reason)
}

/// Whether the repository's own `core.gitProxy` runs, not allowed: Git
/// takes the first it reads, so that no setting given to a command turns
/// it off, and nothing that reaches a remote runs.
pub(crate) fn proxied(root: &str) -> bool {
    programs(root).is_ok_and(|p| !p.allowed && p.listed.iter().any(|program| program.key == "core.gitproxy"))
}

/// Works the answer out again at the next command.
fn forget(folder: &str) {
    if let Ok(mut kept) = KEPT.lock()
        && let Some(kept) = kept.as_mut()
    {
        kept.retain(|known, _| known != Path::new(folder));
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
            ("http.proxy", "http://proxy.invalid:3128"),
            ("http.https://example.invalid/.sslverify", "false"),
            ("http.cookiefile", "~/.zshrc"),
            ("remote.origin.proxy", "http://proxy.invalid:3128"),
            ("diff.external", "difft"),
            ("diff.x.textconv", "cat"),
            ("diff.x.command", "my-diff"),
        ] {
            assert!(runs(key, value), "{key}");
        }
        for (key, value) in [
            ("http.postbuffer", "524288000"),
            ("http.https://example.invalid/.lowspeedtime", "60"),
            ("http.version", "HTTP/1.1"),
            ("core.hookspath", "/dev/null"),
            ("credential.usehttppath", "true"),
            ("core.fsmonitor", "true"),
            ("core.editor", "vim"),
            ("diff.x.binary", "true"),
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

    /// Every part of Moonship starts Git through [`git`]: no other start of
    /// it in the source, outside tests, so that none goes round what it
    /// turns off.
    #[test]
    fn git_is_started_in_one_place_only() {
        fn walk(dir: &Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if path.is_dir() {
                    if name != "tests" {
                        walk(&path, found);
                    }
                    continue;
                }
                if !name.ends_with(".rs") || name.contains("tests") || path.ends_with("review/ship/programs.rs") || path.ends_with("review/ship/which.rs") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                // What a file's own tests do is theirs.
                let code = text.split("\n#[cfg(test)]\nmod tests").next().unwrap_or_default();
                for (at, line) in code.lines().enumerate() {
                    let line = line.split("//").next().unwrap_or_default();
                    if ["\"/usr/bin/git\"", "new(\"git\")", "git_program("].iter().any(|start| line.contains(start)) {
                        found.push(format!("{}:{}", path.display(), at + 1));
                    }
                }
            }
        }
        let mut found = Vec::new();
        walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut found);
        assert!(found.is_empty(), "Git started outside review::ship::programs::git: {found:?}");
    }

    #[test]
    fn a_setting_written_in_or_naming_a_file_of_the_work_tree_moves_with_what_is_pulled() {
        let top = Path::new("/w/orbit");
        let raw = "local\0file:.git/config\0core.hookspath\n.husky\0local\0file:.git/config\0include.path\n../shared.gitconfig\0local\0file:.git/../shared.gitconfig\0filter.x.clean\ncat\0local\0file:.git/config\0credential.helper\nstore\0global\0file:/h/.gitconfig\0core.sshcommand\nssh\0local\0file:.git/config\0filter.nb.clean\n\"/usr/local/bin/python3\" -m nbstripout\0local\0file:.git/config\0filter.tool.smudge\n\"tools/smudge\" %f\0";
        let listed = listed(raw.as_bytes(), &[top.to_path_buf()], top).unwrap();
        let moves: Vec<(&str, bool)> = listed.iter().map(|p| (p.key.as_str(), p.moves)).collect();
        assert_eq!(
            moves,
            [("core.hookspath", true), ("include.path", true), ("filter.x.clean", true), ("credential.helper", false), ("filter.nb.clean", false), ("filter.tool.smudge", true)]
        );
    }
}

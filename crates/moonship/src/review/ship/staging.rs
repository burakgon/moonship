//! Staging by a person: whole files, a hunk or chosen lines into the index
//! and out of it, and a hunk of the folder thrown away and given back. Git
//! checks every patch against what is there before it is applied: a change
//! that moved on is refused whole, never applied in part. Only files the
//! panel lists are ever named; a submodule, and a repository inside the
//! folder, are left as they are.
use super::super::changed;
use super::{Result, command, in_turn, programs, update};
use std::path::Path;

/// The patch no longer fits what is there.
pub(crate) const MOVED: &str = "This change moved on. Look at the diff again.";
const FAILED: &str = "Git did not change the index. Look at the file in Terminal.";
const NOT_LISTED: &str = "That file has no change any more. Look at the list again.";
const INSIDE: &str = "That is a repository of its own inside this folder: stage its changes in it, in Terminal.";
const ONE_FILE: &str = "A change to stage is one file's.";
const BINARY: &str = "A file with no lines is staged whole.";
const LINES: &str = "Choose lines that were added or removed.";
const LARGE: &str = "This change is too large to stage by parts. Stage the file whole.";
/// How long a patch may be.
const MOST: usize = 8 << 20;

/// Where a patch goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Into {
    /// Into the index.
    Stage,
    /// Out of the index, back to the last commit.
    Unstage,
    /// Out of the folder: thrown away.
    Discard,
    /// Into the folder again: the Undo of a discard.
    Restore,
}

/// A repository's own clean or smudge filter decides what a file holds in
/// the index: with it turned off, Git would stage other bytes than the
/// person's own `git add`. Such a step waits for the Allow; nothing else
/// of staging runs a program of the repository's.
fn filtered(root: &str) -> Result<()> {
    let programs = programs(root)?;
    if !programs.allowed && programs.listed.iter().any(|program| !program.hook && program.key.starts_with("filter.")) {
        return Err(super::UNALLOWED);
    }
    Ok(())
}

/// The listed change of each path, by its name or its old name.
fn listed(root: &str, paths: &[&str]) -> Result<Vec<String>> {
    let list = changed::list(root)?;
    let mut names = Vec::new();
    for &path in paths {
        let file = list.files.iter().find(|file| file.path == path || file.from.as_deref() == Some(path)).ok_or(NOT_LISTED)?;
        if file.path.ends_with('/') || Path::new(root).join(&file.path).join(".git").exists() {
            return Err(INSIDE);
        }
        for name in std::iter::once(&file.path).chain(file.from.as_ref()) {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
    }
    Ok(names)
}

/// Literal names for `--pathspec-from-file`: no name is a pattern.
fn pathspecs(names: &[String]) -> Vec<u8> {
    names.iter().flat_map(|name| [":(literal)", name.as_str(), "\0"]).flat_map(str::bytes).collect()
}

fn has_head(root: &str) -> Result<bool> {
    Ok(super::read(root, &["rev-parse", "--quiet", "--verify", "HEAD^{commit}"]).is_ok_and(|head| !head.trim().is_empty()))
}

/// Stages each file whole: a deleted one as deleted, a renamed one by both
/// its names.
pub(crate) fn stage(root: &str, paths: &[&str]) -> Result<()> {
    filtered(root)?;
    let names = listed(root, paths)?;
    if names.is_empty() {
        return Ok(());
    }
    let mut git = command(root)?;
    git.args(["-c", "core.hooksPath=/dev/null", "add", "-A", "--pathspec-from-file=-", "--pathspec-file-nul"]);
    in_turn(&mut git, Some(&pathspecs(&names)), 60, FAILED)
}

/// Takes each file out of the index, back to the last commit; the file in
/// the folder is not touched.
pub(crate) fn unstage(root: &str, paths: &[&str]) -> Result<()> {
    let names = listed(root, paths)?;
    if names.is_empty() {
        return Ok(());
    }
    let mut git = command(root)?;
    if has_head(root)? {
        git.args(["-c", "core.hooksPath=/dev/null", "restore", "--staged", "--pathspec-from-file=-", "--pathspec-file-nul"]);
    } else {
        git.args(["-c", "core.hooksPath=/dev/null", "rm", "--cached", "-q", "-r", "--ignore-unmatch", "--pathspec-from-file=-", "--pathspec-file-nul"]);
    }
    in_turn(&mut git, Some(&pathspecs(&names)), 60, FAILED)
}

/// Every file the panel lists, and no other.
fn every(root: &str, staged: bool) -> Result<Vec<String>> {
    let at = Path::new(root);
    Ok(changed::staging(root)?
        .into_iter()
        .filter(|change| change.file.status != 'U' && if staged { change.staged } else { change.unstaged || change.file.status == '?' })
        .map(|change| change.file.path)
        .filter(|path| !path.ends_with('/') && !at.join(path).join(".git").exists())
        .collect())
}

pub(crate) fn stage_all(root: &str) -> Result<()> {
    let names = every(root, false)?;
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    stage(root, &names)
}

pub(crate) fn unstage_all(root: &str) -> Result<()> {
    let names = every(root, true)?;
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    unstage(root, &names)
}

/// The two halves of a file's change as staging sees them: what is staged
/// (the index against the last commit) and what is not (the folder against
/// the index). Either is empty where it has nothing. A new file not yet in
/// the index is all of its second half.
pub(crate) fn halves(root: &str, path: &str) -> Result<(String, String)> {
    let names = listed(root, &[path])?;
    let flags = ["-c", "core.quotePath=false", "diff", "--no-ext-diff", "--no-textconv", "--no-color", "--src-prefix=a/", "--dst-prefix=b/", "--unified=3", "--ignore-submodules=all", "--find-renames"];
    let staged = super::read(root, &[&flags[..], &["--cached", "--"], &names.iter().map(String::as_str).collect::<Vec<_>>()[..]].concat())?;
    let tracked = super::read(root, &["ls-files", "--", &format!(":(literal){path}")])?;
    let unstaged = if tracked.trim().is_empty() && !staged.contains("diff --git") {
        // Not in the index: the whole file is new.
        let mut git = command(root)?;
        git.args([&flags[..], &["--no-index", "--", "/dev/null", path]].concat());
        let out = super::super::capture(&mut git, None, std::time::Duration::from_secs(8), MOST, true, FAILED)?;
        String::from_utf8(out).map_err(|_| BINARY)?
    } else {
        super::read(root, &[&flags[..], &["--"], &names.iter().map(String::as_str).collect::<Vec<_>>()[..]].concat())?
    };
    Ok((staged, unstaged))
}

/// Applies `patch`, one file's, where `into` says. Checked first: where it
/// does not fit, nothing changes.
pub(crate) fn apply(root: &str, patch: &str, into: Into) -> Result<()> {
    if patch.len() > MOST {
        return Err(LARGE);
    }
    let files = patch.lines().filter(|line| line.starts_with("diff --git ")).count();
    if files != 1 {
        return Err(ONE_FILE);
    }
    if patch.lines().any(|line| line.starts_with("Binary files ") || line.starts_with("GIT binary patch")) {
        return Err(BINARY);
    }
    // Only a file the panel lists: a patch names its own paths.
    let named: Vec<String> = patch.lines().filter_map(|line| line.strip_prefix("+++ ").or_else(|| line.strip_prefix("--- "))).filter_map(name).collect();
    if named.is_empty() {
        return Err(ONE_FILE);
    }
    listed(root, &named.iter().map(String::as_str).collect::<Vec<_>>())?;
    if matches!(into, Into::Stage | Into::Discard | Into::Restore) {
        filtered(root)?;
    }
    let mut args = vec!["-c", "core.hooksPath=/dev/null", "apply", "--recount", "--whitespace=nowarn"];
    match into {
        Into::Stage => args.push("--cached"),
        Into::Unstage => args.extend(["--cached", "--reverse"]),
        Into::Discard => args.push("--reverse"),
        Into::Restore => {}
    }
    let mut check = command(root)?;
    check.args([&args[..], &["--check", "-"]].concat());
    update(&mut check, Some(patch.as_bytes()), 30, MOVED)?;
    let mut git = command(root)?;
    git.args([&args[..], &["-"]].concat());
    in_turn(&mut git, Some(patch.as_bytes()), 30, FAILED)
}

/// The name in a `---` or `+++` line, as Git writes it: after `a/` or
/// `b/`, a tab ending one with a space, C quotes around one with other
/// letters. None for `/dev/null`.
fn name(field: &str) -> Option<String> {
    let field = field.strip_suffix('\t').unwrap_or(field);
    if field == "/dev/null" {
        return None;
    }
    let text = match field.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')) {
        Some(quoted) => {
            let mut bytes = Vec::new();
            let mut chars = quoted.bytes().peekable();
            while let Some(b) = chars.next() {
                if b != b'\\' {
                    bytes.push(b);
                    continue;
                }
                match chars.next()? {
                    b'n' => bytes.push(b'\n'),
                    b't' => bytes.push(b'\t'),
                    b'a' => bytes.push(7),
                    b'b' => bytes.push(8),
                    b'f' => bytes.push(12),
                    b'r' => bytes.push(b'\r'),
                    b'v' => bytes.push(11),
                    d @ b'0'..=b'3' => {
                        let mut value = u32::from(d - b'0');
                        for _ in 0..2 {
                            let next = chars.next().filter(u8::is_ascii_digit)?;
                            value = value * 8 + u32::from(next - b'0');
                        }
                        bytes.push(u8::try_from(value).ok()?);
                    }
                    other => bytes.push(other),
                }
            }
            String::from_utf8(bytes).ok()?
        }
        None => field.to_owned(),
    };
    text.strip_prefix("a/").or_else(|| text.strip_prefix("b/")).map(str::to_owned)
}

/// The patch of the chosen lines of one hunk of `patch`: its header, the
/// hunk named by its `@@ … @@` line, and of its body the chosen added and
/// removed lines (counted from 0 over the body). To stage (`reverse` false)
/// an unchosen added line is left out and an unchosen removed one stays as
/// context; to unstage, the other way round.
pub(crate) fn chosen(patch: &str, hunk: &str, lines: &[usize], reverse: bool) -> Result<String> {
    let mut out = String::new();
    let mut rest = patch.split_inclusive('\n').peekable();
    // The file's header, up to its first hunk.
    while let Some(line) = rest.next_if(|line| !line.starts_with("@@")) {
        out.push_str(line);
    }
    let wanted = hunk.trim_end();
    let head = |line: &str| line.split("@@").nth(1).map(str::trim).unwrap_or_default().to_owned();
    loop {
        let Some(line) = rest.next() else { return Err(MOVED) };
        if line.starts_with("@@") && head(line) == head(wanted) {
            out.push_str(line);
            break;
        }
    }
    let mut changed = 0;
    let mut kept_last = true;
    let mut any = false;
    for (at, line) in rest.take_while(|line| !line.starts_with("@@") && !line.starts_with("diff --git ")).enumerate() {
        let chosen = lines.contains(&at);
        match line.as_bytes().first() {
            Some(b'+') | Some(b'-') => {
                let added = line.starts_with('+');
                changed += 1;
                if chosen {
                    out.push_str(line);
                    any = true;
                    kept_last = true;
                } else if added != reverse {
                    // Left out: it is not in the side the patch starts from.
                    kept_last = false;
                } else {
                    out.push(' ');
                    out.push_str(&line[1..]);
                    kept_last = true;
                }
            }
            Some(b'\\') => {
                if kept_last {
                    out.push_str(line);
                }
            }
            _ => {
                out.push_str(line);
                kept_last = true;
            }
        }
    }
    if changed == 0 || !any {
        return Err(LINES);
    }
    Ok(out)
}

/// One hunk of `patch` by its `@@` line: the file's header and the hunk's
/// own lines, from its `@@` line to the next.
fn hunk_of(patch: &str, header: &str) -> Option<(String, String)> {
    let head = |line: &str| line.split("@@").nth(1).map(str::trim).unwrap_or_default().to_owned();
    let wanted = head(header);
    let file: String = patch.split_inclusive('\n').take_while(|line| !line.starts_with("@@")).collect();
    let mut lines = patch.split_inclusive('\n').skip_while(|line| !(line.starts_with("@@") && head(line) == wanted));
    let first = lines.next()?;
    let body: String = std::iter::once(first).chain(lines.take_while(|line| !line.starts_with("@@"))).collect();
    Some((file, body))
}

/// What names a hunk as a person saw it: the first 16 hex digits of the
/// sha256 of its lines, from its `@@` line to the next, as `halves` gives
/// them. A hunk that changed since is another.
pub(crate) fn digest(hunk: &str) -> String {
    crate::sys::sha256(hunk.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// The half of `path` a hunk is in, and that hunk, where it is still the
/// one seen.
fn seen(root: &str, path: &str, header: &str, staged: bool, seen: &str) -> Result<(String, String)> {
    let (index, folder) = halves(root, path)?;
    let (file, hunk) = hunk_of(if staged { &index } else { &folder }, header).ok_or(MOVED)?;
    if digest(&hunk) != seen {
        return Err(MOVED);
    }
    Ok((file, hunk))
}

/// Stages a hunk of the folder's half of `path`, or (`staged`) takes one of
/// the index's half back out; `lines` chooses lines of it, none the whole.
pub(crate) fn hunk(root: &str, path: &str, header: &str, digest_seen: &str, staged: bool, lines: Option<&[usize]>) -> Result<()> {
    let (file, hunk) = seen(root, path, header, staged, digest_seen)?;
    let patch = format!("{file}{hunk}");
    let patch = match lines {
        Some(lines) => chosen(&patch, header, lines, staged)?,
        None => patch,
    };
    apply(root, &patch, if staged { Into::Unstage } else { Into::Stage })
}

/// Throws a hunk of the folder's half of `path` away. What was thrown away
/// is kept in Git's own store, by the name this gives, for its Undo.
pub(crate) fn discard_hunk(root: &str, path: &str, header: &str, digest_seen: &str) -> Result<String> {
    let (file, hunk) = seen(root, path, header, false, digest_seen)?;
    let patch = format!("{file}{hunk}");
    let mut keep = command(root)?;
    keep.args(["hash-object", "-w", "--stdin"]);
    let kept = super::super::capture(&mut keep, Some(patch.as_bytes()), std::time::Duration::from_secs(10), 128, false, FAILED)?;
    let kept = String::from_utf8(kept).map_err(|_| FAILED)?.trim().to_owned();
    if !super::oid(&kept) {
        return Err(FAILED);
    }
    apply(root, &patch, Into::Discard)?;
    Ok(kept)
}

/// The Undo of a discarded hunk, by the name `discard_hunk` gave.
pub(crate) fn restore_hunk(root: &str, kept: &str) -> Result<()> {
    if !super::oid(kept) {
        return Err(MOVED);
    }
    let patch = super::read(root, &["cat-file", "blob", kept]).map_err(|_| MOVED)?;
    apply(root, &patch, Into::Restore)
}

//! What a person does with a commit and with the stash from the panel, and
//! a repository's beginning: revert, cherry-pick onto another branch, check
//! a commit out, stash and its list, make a folder a repository, publish it.
//! Each refuses where it would write over what is not saved, and each step
//! that makes a commit or checks one out runs the repository's own hooks
//! only once a person allowed them.
use super::{Result, command, in_turn, oid, read, safe, update, with_new};
use std::path::{Path, PathBuf};
use std::time::Duration;

const CHANGED: &str = "Commit or stash your changes first.";
const GONE: &str = "That commit is not on this branch any more. Look at the list again.";
const MERGE: &str = "A merge commit is reverted in Terminal, where its side is chosen.";
const PAUSED: &str = "Finish what Git is in the middle of first.";
const FAILED: &str = "Git did not do it. Look at the folder in Terminal.";
const NO_BRANCH: &str = "That branch is not here any more.";
/// The stash's list changed as it was dropped: nothing was dropped.
pub(crate) const MOVED: &str = "Another stash was made just then, so nothing was dropped and nothing was lost. Look at the list again.";
const STASH_GONE: &str = "That stash is not in the list any more. Look at it again.";
const PICK_CONFLICT: &str = "It does not apply cleanly there, so that branch was left as it was. Cherry-pick it in Terminal, or from a workspace that has that branch open.";
const INSIDE: &str = "This folder is already in a Git repository.";
const WHOLE: &str = "Moonship does not make your home folder or the disk a repository. Choose a folder of a project.";
const NAME: &str = "A repository's name is letters, digits, dots, dashes and underscores.";
const NO_GH: &str = "Publishing needs GitHub's gh program. Install it and sign in, then try again.";
const HAS_REMOTE: &str = "This repository has a remote already.";

/// The repository's own programs that a commit or a checkout would run,
/// where a person did not allow them: such a step waits for the Allow.
fn gated(root: &str) -> Result<()> {
    let programs = super::programs(root)?;
    if !programs.allowed && !programs.listed.is_empty() {
        return Err(super::UNALLOWED);
    }
    Ok(())
}

/// Files Git tracks that differ from the last commit, staged or not.
fn changed(root: &str) -> Result<bool> {
    let flags = ["--quiet", "--no-ext-diff", "--no-textconv", "--ignore-submodules=all"];
    let mut worktree = command(root)?;
    worktree.args([&["diff"][..], &flags].concat());
    let mut index = command(root)?;
    index.args([&["diff", "--cached"][..], &flags, &["HEAD"]].concat());
    Ok(update(&mut worktree, None, 15, CHANGED).is_err() || update(&mut index, None, 15, CHANGED).is_err())
}

fn calm(root: &str) -> Result<()> {
    if super::paused(root).operation.is_some() {
        return Err(PAUSED);
    }
    if changed(root)? {
        return Err(CHANGED);
    }
    Ok(())
}

/// A commit of what is checked out, by its whole hash: its subject.
fn on_branch(root: &str, hash: &str) -> Result<String> {
    if !oid(hash) {
        return Err(GONE);
    }
    let mut is = command(root)?;
    is.args(["merge-base", "--is-ancestor", hash, "HEAD"]);
    update(&mut is, None, 15, GONE)?;
    Ok(read(root, &["log", "-1", "--format=%s", hash])?.trim().to_owned())
}

/// The repository's default branch: what its remote names, else main or
/// master where one is here.
pub(crate) fn default_branch(root: &str) -> Option<String> {
    if let Ok(name) = read(root, &["symbolic-ref", "--quiet", "--short", "refs/remotes/origin/HEAD"])
        && let Some(name) = name.trim().strip_prefix("origin/")
        && !name.is_empty()
    {
        return Some(name.to_owned());
    }
    ["main", "master"].into_iter().find(|name| read(root, &["rev-parse", "--quiet", "--verify", &format!("refs/heads/{name}")]).is_ok()).map(str::to_owned)
}

/// A commit that takes back what `hash` did, on this branch.
pub(crate) fn revert(root: &str, hash: &str) -> Result<String> {
    calm(root)?;
    let subject = on_branch(root, hash)?;
    let parents = read(root, &["rev-list", "--parents", "-n", "1", hash])?;
    if parents.split_whitespace().count() > 2 {
        return Err(MERGE);
    }
    gated(root)?;
    let mut git = command(root)?;
    git.env("GIT_EDITOR", "true").args(["-c", "user.useConfigOnly=true", "revert", "--no-edit", hash]);
    let went = update(&mut git, None, 120, FAILED);
    if super::paused(root).operation.is_some() {
        return Ok("The revert stopped at a conflict: settle it below, then Continue.".into());
    }
    went?;
    Ok(format!("Reverted “{}”.", subject))
}

/// Where branch `branch` is checked out, if anywhere.
fn checked_out(root: &str, branch: &str) -> Result<Option<PathBuf>> {
    let list = read(root, &["worktree", "list", "--porcelain", "-z"])?;
    let mut folder = None;
    for field in list.split('\0') {
        if let Some(path) = field.strip_prefix("worktree ") {
            folder = Some(PathBuf::from(path));
        } else if field.strip_prefix("branch refs/heads/") == Some(branch) {
            return Ok(folder);
        }
    }
    Ok(None)
}

/// Picks `hash` onto branch `branch`: in the folder that has it checked
/// out, which must be calm, or in a worktree of Moonship's own made for it
/// and taken away after. A pick that does not apply cleanly pauses where a
/// workspace has the branch open, and is undone in Moonship's own.
pub(crate) fn cherry_pick(root: &str, hash: &str, branch: &str) -> Result<String> {
    if !oid(hash) || !safe(branch) || branch.starts_with('-') {
        return Err(NO_BRANCH);
    }
    read(root, &["rev-parse", "--quiet", "--verify", &format!("refs/heads/{branch}")]).map_err(|_| NO_BRANCH)?;
    let subject = read(root, &["log", "-1", "--format=%s", hash]).map_err(|_| GONE)?.trim().to_owned();
    let pick = |folder: &str| -> Result<()> {
        let mut git = command(folder)?;
        git.env("GIT_EDITOR", "true").args(["-c", "user.useConfigOnly=true", "cherry-pick", hash]);
        update(&mut git, None, 120, FAILED)
    };
    if let Some(folder) = checked_out(root, branch)? {
        let folder = folder.to_str().ok_or(FAILED)?.to_owned();
        calm(&folder)?;
        gated(&folder)?;
        let went = pick(&folder);
        if super::paused(&folder).operation.is_some() {
            return Ok(format!("The cherry-pick onto {branch} stopped at a conflict, in the workspace that has {branch} open: settle it there."));
        }
        went?;
        return Ok(format!("Picked “{subject}” onto {branch}."));
    }
    gated(root)?;
    let place = std::env::temp_dir().join(format!("moonship-pick-{}-{}", std::process::id(), &hash[..12]));
    let place_text = place.to_str().ok_or(FAILED)?.to_owned();
    let mut add = command(root)?;
    add.args(["-c", "core.hooksPath=/dev/null", "worktree", "add", "--quiet", &place_text, branch]);
    update(&mut add, None, 120, FAILED)?;
    let went = pick(&place_text);
    let stopped = super::paused(&place_text).operation.is_some();
    if stopped {
        let mut back = command(&place_text)?;
        back.args(["-c", "core.hooksPath=/dev/null", "cherry-pick", "--abort"]);
        let _ = update(&mut back, None, 60, FAILED);
    }
    let mut remove = command(root)?;
    remove.args(["-c", "core.hooksPath=/dev/null", "worktree", "remove", "--force", &place_text]);
    let _ = update(&mut remove, None, 60, FAILED);
    let _ = std::fs::remove_dir_all(&place);
    let mut prune = command(root)?;
    prune.args(["worktree", "prune"]);
    let _ = update(&mut prune, None, 30, FAILED);
    if stopped {
        return Err(PICK_CONFLICT);
    }
    went?;
    Ok(format!("Picked “{subject}” onto {branch}."))
}

/// Checks a commit of this branch out, on no branch.
pub(crate) fn checkout(root: &str, hash: &str) -> Result<String> {
    calm(root)?;
    on_branch(root, hash)?;
    gated(root)?;
    let mut git = command(root)?;
    git.args(["checkout", "--quiet", "--detach", hash]);
    in_turn(&mut git, None, 120, FAILED)?;
    Ok(format!("Checked out {}. You are on no branch now: Switch Branch goes back to one.", &hash[..7]))
}

/// One entry of the stash.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Stash {
    pub hash: String,
    pub name: String,
    pub message: String,
    pub time: u64,
}

pub(crate) fn stashes(root: &str) -> Result<Vec<Stash>> {
    let list = read(root, &["stash", "list", "-z", "--format=%H%x1f%gd%x1f%gs%x1f%ct"])?;
    Ok(list
        .split_terminator('\0')
        .filter_map(|row| {
            let mut fields = row.trim_start_matches('\n').split('\x1f');
            let hash = fields.next()?.to_owned();
            let name = fields.next()?.to_owned();
            let message = fields.next()?.to_owned();
            let time = fields.next()?.trim().parse().ok()?;
            oid(&hash).then_some(Stash { hash, name, message, time })
        })
        .collect())
}

/// Puts every change, new files too, in the stash as `message`.
pub(crate) fn stash(root: &str, message: &str) -> Result<String> {
    if super::paused(root).operation.is_some() {
        return Err(PAUSED);
    }
    let message = message.trim();
    if message.is_empty() || message.len() > 1024 || message.contains(['\0', '\n']) {
        return Err("Name the stash in one line.");
    }
    let before = stashes(root)?.first().map(|stash| stash.hash.clone());
    let mut git = command(root)?;
    git.args(["-c", "core.hooksPath=/dev/null", "stash", "push", "-m", message]).args(with_new(root));
    update(&mut git, None, 120, FAILED)?;
    if stashes(root)?.first().map(|stash| &stash.hash) == before.as_ref() {
        return Err("There was nothing to stash.");
    }
    Ok(format!("Stashed your changes as “{message}”."))
}

fn named(root: &str, hash: &str) -> Result<Stash> {
    stashes(root)?.into_iter().find(|stash| stash.hash == hash).ok_or(STASH_GONE)
}

/// Brings a stash's changes back, and keeps it in the list. Git refuses
/// where they would write over a change in the folder.
pub(crate) fn stash_apply(root: &str, hash: &str) -> Result<String> {
    let stash = named(root, hash)?;
    // By its commit, never by its place: another stash made meanwhile
    // moves the places.
    let mut git = command(root)?;
    git.args(["-c", "core.hooksPath=/dev/null", "stash", "apply", "--quiet", &stash.hash]);
    let went = update(&mut git, None, 120, "Its changes would write over changes in the folder: commit or stash those first.");
    if !super::super::changed::staging(root)?.iter().any(|change| change.file.status == 'U') {
        went?;
        return Ok(format!("Brought back “{}”. It stays in the list.", stash.message));
    }
    Ok(format!("Brought back “{}” with conflicts: settle them below. It stays in the list.", stash.message))
}

/// Drops a stash from the list. Git keeps its commit until it cleans up.
pub(crate) fn stash_drop(root: &str, hash: &str) -> Result<String> {
    let stash = named(root, hash)?;
    stash_drop_at(root, hash, &stash.name)
}

/// The drop of `hash`, found at the place `at`.
pub(crate) fn stash_drop_at(root: &str, hash: &str, at: &str) -> Result<String> {
    let list = stashes(root)?;
    let stash = list.iter().find(|stash| stash.hash == hash).ok_or(STASH_GONE)?;
    let stash = Stash { hash: stash.hash.clone(), name: at.to_owned(), message: stash.message.clone(), time: stash.time };
    // Git drops by place. Where another stash came between the look and the
    // drop, the one it says it dropped is not this one: that one is put
    // back, whole, and nothing is dropped.
    let said = read(root, &["stash", "drop", &stash.name])?;
    let dropped = said.split(['(', ')']).nth(1).map(str::trim).unwrap_or_default().to_owned();
    if dropped.len() >= 7 && stash.hash.starts_with(&dropped) {
        return Ok(format!("Dropped “{}”.", stash.message));
    }
    let full = read(root, &["rev-parse", "--verify", "--quiet", &format!("{dropped}^{{commit}}")]).map(|full| full.trim().to_owned()).unwrap_or_default();
    if oid(&full) {
        let message = list.iter().find(|other| other.hash == full).map_or_else(|| "Put back by Moonship".to_owned(), |other| other.message.clone());
        let mut back = command(root)?;
        back.args(["stash", "store", "-m", &message, &full]);
        update(&mut back, None, 30, FAILED)?;
    }
    Err(MOVED)
}

/// Makes `folder` a repository on `main`, with a first commit of what is in
/// it: what it ignores, `.env` files and other repositories left out.
pub(crate) fn init(folder: &str) -> Result<String> {
    let at = Path::new(folder);
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let real = at.canonicalize().map_err(|_| FAILED)?;
    if real == Path::new("/") || home.as_deref().and_then(|home| home.canonicalize().ok()).is_some_and(|home| home == real) {
        return Err(WHOLE);
    }
    if crate::review::ship::programs::git(at).and_then(|mut git| {
        git.args(["rev-parse", "--is-inside-work-tree"]);
        super::super::capture(&mut git, None, Duration::from_secs(8), 64, false, FAILED)
    }).is_ok_and(|out| out.starts_with(b"true")) {
        return Err(INSIDE);
    }
    let mut make = crate::review::ship::programs::git(at)?;
    make.args(["init", "--quiet", "--initial-branch=main"]);
    update(&mut make, None, 30, FAILED)?;
    // A repository somewhere below stays one of its own: taken in, it would
    // be a name in this one's history that opens nothing.
    let mut look = command(folder)?;
    look.args(["ls-files", "--others", "--exclude-standard", "-z"]);
    let names = super::super::capture(&mut look, None, Duration::from_secs(60), 64 << 20, false, FAILED).unwrap_or_default();
    let inner: Vec<&str> = names.split(|byte| *byte == 0).filter_map(|path| std::str::from_utf8(path).ok()?.strip_suffix('/')).collect();
    let mut add = command(folder)?;
    add.args(["-c", "core.hooksPath=/dev/null", "add", "-A", "--", "."]).args(inner.iter().map(|path| format!(":(exclude,literal){path}")));
    in_turn(&mut add, None, 300, FAILED)?;
    // What looks like a key stays out of the first commit; where it cannot
    // be taken out, there is no first commit.
    let specs = secret_specs();
    let mut leave = command(folder)?;
    leave.args(["rm", "--cached", "-r", "-q", "--ignore-unmatch", "--"]).args(&specs);
    if in_turn(&mut leave, None, 60, FAILED).is_err() {
        return Ok("Made a Git repository here. Nothing was committed yet: look at what it holds, stage what belongs in it, then commit.".into());
    }
    let left: Vec<String> = read(folder, &[&["ls-files", "--others", "--exclude-standard", "-z", "--"][..], &specs.iter().map(String::as_str).collect::<Vec<_>>()].concat())
        .unwrap_or_default()
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect();
    let mut commit = command(folder)?;
    commit.args(["-c", "user.useConfigOnly=true", "commit", "--quiet", "--allow-empty", "-m", "First commit"]);
    if in_turn(&mut commit, None, 120, FAILED).is_err() {
        return Ok("Made a Git repository here. Set your Git name and email, then commit what is in it.".into());
    }
    let mut said = "Made a Git repository here, with a first commit of its files.".to_owned();
    if !left.is_empty() {
        said = format!("{said} {}", left_out(&left));
    }
    match inner.as_slice() {
        [] => {}
        [one] => said = format!("{said} {one} is a Git repository of its own and was left out."),
        all => said = format!("{said} {} Git repositories in it are of their own and were left out: {}{}.", all.len(), all[..all.len().min(4)].join(", "), if all.len() > 4 { " and more" } else { "" }),
    }
    Ok(said)
}

/// Makes `name` on GitHub, private or public, adds it as `origin` and
/// pushes the branch.
pub(crate) fn publish(root: &str, name: &str, private: bool) -> Result<String> {
    let parts: Vec<&str> = name.split('/').collect();
    let fine = |part: &str| !part.is_empty() && part.len() <= 100 && !part.starts_with(['.', '-']) && part.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    if parts.len() > 2 || !parts.iter().all(|part| fine(part)) {
        return Err(NAME);
    }
    if read(root, &["remote"]).is_ok_and(|remotes| !remotes.trim().is_empty()) {
        return Err(HAS_REMOTE);
    }
    let made = crate::projects::tools::gh(&["repo", "create", name, if private { "--private" } else { "--public" }], Duration::from_secs(60)).ok_or(NO_GH)?;
    if made.err == crate::agents::environment::SILENT {
        return Err(crate::agents::environment::SILENT);
    }
    if !made.ok {
        return Err("GitHub did not make it: the name may be taken, or gh is not signed in. Try another name, or sign in with gh auth login.");
    }
    let url = made.out.lines().map(str::trim).find(|line| line.starts_with("https://")).ok_or(FAILED)?.to_owned();
    if !safe(&url) || url.contains(char::is_whitespace) {
        return Err(FAILED);
    }
    let mut add = command(root)?;
    add.args(["remote", "add", "origin", &format!("{url}.git")]);
    update(&mut add, None, 30, FAILED)?;
    let shown = url.trim_start_matches("https://github.com/").to_owned();
    match super::push_preview(root).and_then(super::push) {
        Ok(_) => Ok(format!("Published to GitHub as {shown}.")),
        Err(reason) => Ok(format!("Made {shown} on GitHub. The push did not go ({reason}) Push Branch tries again.")),
    }
}

/// The whole hash of what is checked out, or nothing before the first commit.
pub(crate) fn head(root: &str) -> String {
    read(root, &["rev-parse", "--quiet", "--verify", "HEAD^{commit}"]).map(|head| head.trim().to_owned()).unwrap_or_default()
}

/// Makes branch `name` where HEAD is and switches to it, keeping what is
/// staged and what is in the folder as they are.
pub(crate) fn branch_here(root: &str, name: &str) -> Result<()> {
    const BAD: &str = "Git does not take that as a branch name. Try another.";
    if !safe(name) || name.starts_with('-') {
        return Err(BAD);
    }
    let mut check = command(root)?;
    check.args(["check-ref-format", "--branch", name]);
    update(&mut check, None, 10, BAD)?;
    if read(root, &["rev-parse", "--quiet", "--verify", &format!("refs/heads/{name}")]).is_ok() {
        return Err("A branch of that name is here already. Choose another.");
    }
    let mut git = command(root)?;
    git.args(["-c", "core.hooksPath=/dev/null", "switch", "--quiet", "-c", name]);
    in_turn(&mut git, None, 30, FAILED)
}

/// The names of files that likely hold a key, a password or a token: kept
/// out of a first commit, and named before a first publish. One list.
pub(crate) const SECRETS: &[&str] = &[
    ".env", ".env.*", "*.pem", "*.key", "*.p12", "*.pfx", "*.jks", "*.keystore", "*.ppk",
    "id_rsa", "id_dsa", "id_ecdsa", "id_ed25519", "id_rsa.*", "id_ecdsa.*", "id_ed25519.*",
    ".npmrc", ".pypirc", ".netrc", ".git-credentials", ".htpasswd", ".pgpass",
    "credentials", "credentials.json", "client_secret*.json", "service-account*.json", "*-service-account.json",
    "secrets.json", "secrets.yml", "secrets.yaml", "*.tfvars", "terraform.tfstate",
];

/// Git's pathspecs of `SECRETS`, at any depth.
fn secret_specs() -> Vec<String> {
    SECRETS.iter().map(|name| format!(":(glob)**/{name}")).collect()
}

/// Whether a path's name is one of `SECRETS`.
pub(crate) fn secret_like(path: &str) -> bool {
    called(SECRETS, path)
}

/// Whether a path's name is one of `names`, each a glob.
pub(crate) fn called(names: &[&str], path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    names.iter().any(|pattern| matches(pattern.as_bytes(), name.as_bytes()))
}

/// `*` of a glob, at any place, over one name.
fn matches(pattern: &[u8], name: &[u8]) -> bool {
    match pattern.split_first() {
        None => name.is_empty(),
        Some((b'*', rest)) => (0..=name.len()).any(|at| matches(rest, &name[at..])),
        Some((c, rest)) => name.first() == Some(c) && matches(rest, &name[1..]),
    }
}

/// The line that names what was left out of a first commit.
fn left_out(paths: &[String]) -> String {
    let shown: Vec<&str> = paths.iter().take(4).map(String::as_str).collect();
    let more = if paths.len() > 4 { format!(" and {} more", paths.len() - 4) } else { String::new() };
    let count = if paths.len() == 1 { "1 file that looks like a key was".to_owned() } else { format!("{} files that look like keys were", paths.len()) };
    format!("{count} left out: {}{more}. Stage one on purpose in Changes if it belongs in the repository.", shown.join(", "))
}

/// The files that look like keys in what a first push of the branch would
/// send: every file of every commit of it, newest first, at most 20.
pub(crate) fn secrets_to_push(root: &str) -> Result<Vec<String>> {
    let names = read(root, &["-c", "core.quotePath=false", "log", "--format=", "--name-only", "--no-renames", "--max-count=5000", "HEAD"]).unwrap_or_default();
    let mut found: Vec<String> = Vec::new();
    for path in names.lines().filter(|path| secret_like(path)) {
        if !found.iter().any(|known| known == path) {
            found.push(path.to_owned());
        }
        if found.len() == 20 {
            break;
        }
    }
    Ok(found)
}

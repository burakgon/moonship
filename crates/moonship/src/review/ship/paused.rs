//! A merge, a rebase, a cherry-pick or a revert that Git paused, mostly at
//! a conflict: what it is about, which files are still in conflict, and the
//! two ways out of it, on or back.
use super::*;
use std::io::Read;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Operation {
    Merge,
    Rebase,
    CherryPick,
    Revert,
}

impl Operation {
    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::Merge => "merge",
            Self::Rebase => "rebase",
            Self::CherryPick => "cherry-pick",
            Self::Revert => "revert",
        }
    }
}

/// What Git is in the middle of.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Paused {
    pub operation: Option<Operation>,
    /// What comes in: a branch's name, or a commit's subject.
    pub onto: String,
    /// The branch it is for, also while a rebase has none checked out.
    pub branch: String,
    /// Of a rebase, the commit it is at and how many there are.
    pub step: Option<(usize, usize)>,
    /// The files with a conflict, and of them those that still need a
    /// person's or an agent's word: markers in their text, a side that
    /// deleted them, or no text to mark.
    pub conflicts: Vec<String>,
    pub unresolved: Vec<String>,
    /// Of each file in conflict, what the two sides did to it, in the order
    /// of `conflicts`.
    pub kinds: Vec<Kind>,
}

/// What the two sides did to a file in conflict, as `git status` says it
/// (the kinds Orca names in src/renderer/.../listing/conflict-label.ts).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    BothChanged,
    BothAdded,
    BothDeleted,
    AddedByUs,
    AddedByThem,
    DeletedByUs,
    DeletedByThem,
}

impl Kind {
    fn of(index: u8, disk: u8) -> Self {
        match (index, disk) {
            (b'A', b'A') => Self::BothAdded,
            (b'D', b'D') => Self::BothDeleted,
            (b'A', b'U') => Self::AddedByUs,
            (b'U', b'A') => Self::AddedByThem,
            (b'D', b'U') => Self::DeletedByUs,
            (b'U', b'D') => Self::DeletedByThem,
            _ => Self::BothChanged,
        }
    }

    /// Its word on the wire.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::BothChanged => "both-changed",
            Self::BothAdded => "both-added",
            Self::BothDeleted => "both-deleted",
            Self::AddedByUs => "added-by-us",
            Self::AddedByThem => "added-by-them",
            Self::DeletedByUs => "deleted-by-us",
            Self::DeletedByThem => "deleted-by-them",
        }
    }

    /// Whether Git kept a text of our side, or of theirs.
    fn ours(self) -> bool {
        matches!(self, Self::BothChanged | Self::BothAdded | Self::AddedByUs | Self::DeletedByThem)
    }

    fn theirs(self) -> bool {
        matches!(self, Self::BothChanged | Self::BothAdded | Self::AddedByThem | Self::DeletedByUs)
    }
}

const NOT_PAUSED: &str = "Git is not in the middle of a merge, a rebase, a cherry-pick or a revert here.";
const STILL: &str = "Resolve the files still in conflict first, or hand them to the agent.";
const ON_FAILED: &str = "Git did not go on. Look at the files and the hooks in Terminal.";
const BACK_FAILED: &str = "Git did not abort. Look at the folder in Terminal.";

fn dir(root: &str) -> Option<PathBuf> {
    let dir = read(root, &["rev-parse", "--path-format=absolute", "--absolute-git-dir"]).ok()?;
    let dir = dir.trim_end();
    (safe(dir) && Path::new(dir).is_absolute()).then(|| PathBuf::from(dir))
}

/// A small file of Git's own, as one trimmed line.
fn small(path: &Path) -> Option<String> {
    let mut text = String::new();
    fs::File::open(path).ok()?.take(8192).read_to_string(&mut text).ok()?;
    let text = text.lines().next().unwrap_or_default().trim().to_owned();
    (!text.is_empty() && safe(&text)).then_some(text)
}

/// The name a commit has among the branches, or its short form.
fn named(root: &str, commit: &str) -> String {
    if !oid(commit) {
        return String::new();
    }
    let names = read(root, &["for-each-ref", "--points-at", commit, "--format=%(refname:short)", "refs/heads", "refs/remotes"]).unwrap_or_default();
    names.lines().find(|name| safe(name) && !name.ends_with("/HEAD")).map_or_else(|| commit.chars().take(7).collect(), str::to_owned)
}

fn subject(root: &str, commit: &str) -> String {
    if !oid(commit) {
        return String::new();
    }
    let text = read(root, &["log", "-1", "--no-show-signature", "--format=%s", commit, "--"]).unwrap_or_default();
    let text = text.trim_end();
    if safe(text) { text.chars().take(200).collect() } else { commit.chars().take(7).collect() }
}

/// Of a merge: the name between the first quotes of its message, as Git
/// writes it ("Merge branch 'main' into topic").
fn merged(message: &str) -> Option<String> {
    let rest = message.split_once('\'')?.1;
    let name = rest.split_once('\'')?.0;
    (safe(name) && name.len() <= 256).then(|| name.to_owned())
}

pub(crate) fn paused(root: &str) -> Paused {
    let Some(git) = dir(root) else { return Paused::default() };
    let mut paused = Paused::default();
    let rebase = ["rebase-merge", "rebase-apply"].into_iter().map(|name| git.join(name)).find(|path| path.is_dir());
    if let Some(folder) = rebase {
        paused.operation = Some(Operation::Rebase);
        paused.onto = small(&folder.join("onto")).map(|onto| named(root, &onto)).unwrap_or_default();
        paused.branch = small(&folder.join("head-name")).and_then(|head| head.strip_prefix("refs/heads/").map(str::to_owned)).unwrap_or_default();
        let number = |name: &str| small(&folder.join(name)).and_then(|text| text.parse::<usize>().ok());
        paused.step = number("msgnum").zip(number("end")).or_else(|| number("next").zip(number("last")));
    } else if git.join("MERGE_HEAD").is_file() {
        paused.operation = Some(Operation::Merge);
        paused.onto = small(&git.join("MERGE_MSG")).and_then(|line| merged(&line)).or_else(|| small(&git.join("MERGE_HEAD")).map(|head| named(root, &head))).unwrap_or_default();
    } else if let Some(head) = small(&git.join("CHERRY_PICK_HEAD")) {
        paused.operation = Some(Operation::CherryPick);
        paused.onto = subject(root, &head);
    } else if let Some(head) = small(&git.join("REVERT_HEAD")) {
        paused.operation = Some(Operation::Revert);
        paused.onto = subject(root, &head);
    }
    if paused.operation.is_some() {
        (paused.conflicts, paused.unresolved, paused.kinds) = conflicts(root).unwrap_or_default();
        if paused.branch.is_empty() {
            let head = read(root, &["symbolic-ref", "--quiet", "--short", "HEAD"]).unwrap_or_default();
            paused.branch = head.trim().to_owned();
        }
    }
    paused
}

/// The files in conflict, and those of them that are not resolved yet.
/// Only a text both sides changed is resolved by what is in it: once its
/// markers are gone, staging it is all that is left.
fn conflicts(root: &str) -> Result<(Vec<String>, Vec<String>, Vec<Kind>)> {
    let data = super::super::git(Path::new(root), super::super::STATUS, None, READ)?;
    let (_, rows) = super::super::rows(&data)?;
    let mut all = Vec::new();
    let mut open = Vec::new();
    let mut kinds = Vec::new();
    for row in rows.into_iter().filter(super::super::Row::conflict) {
        let both = matches!((row.index, row.disk), (b'U', b'U') | (b'A', b'A'));
        if !both || marked(&Path::new(root).join(&row.path)) {
            open.push(row.path.clone());
        }
        kinds.push(Kind::of(row.index, row.disk));
        all.push(row.path);
    }
    Ok((all, open, kinds))
}

/// Whether a file still holds Git's markers, or cannot be read as text.
fn marked(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else { return true };
    if !meta.is_file() || meta.len() > 16 << 20 {
        return true;
    }
    let Ok(bytes) = fs::read(path) else { return true };
    if bytes[..bytes.len().min(8000)].contains(&0) {
        return true;
    }
    let starts = |line: &[u8], mark: &[u8]| line.starts_with(mark) && line.get(mark.len()).is_none_or(|c| matches!(c, b' ' | b'\r'));
    let (mut ours, mut theirs) = (false, false);
    for line in bytes.split(|&b| b == b'\n') {
        ours |= starts(line, b"<<<<<<<");
        theirs |= starts(line, b">>>>>>>");
    }
    ours || theirs
}

/// What going on, or going back, would be done to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Resume {
    pub operation: Operation,
    pub onto: String,
    pub branch: String,
    /// The files whose conflict is resolved and that are staged on the way.
    pub resolved: Vec<String>,
    pub unresolved: Vec<String>,
    /// Each file in conflict and what the sides did to it.
    pub kinds: Vec<(String, Kind)>,
    root: String,
    head: String,
    status: [u8; 32],
}

impl Resume {
    /// Whether what Git printed is a hook's refusal: a hook printed
    /// something, and Git said that it was a hook.
    fn hooks_said(&self, said: &str) -> bool {
        let lower = said.to_ascii_lowercase();
        lower.contains("hook") && !lower.trim().is_empty()
    }

    pub(crate) fn fingerprint(&self) -> [u8; 32] {
        let mut w = crate::wire::Writer::default();
        w.tag(1).str("resume").str(&self.root).str(self.operation.word()).str(&self.head).bytes(&self.status);
        crate::sys::sha256(&w.finish())
    }
}

pub(crate) fn resume_preview(root: &str) -> Result<Resume> {
    let paused = paused(root);
    let operation = paused.operation.ok_or(NOT_PAUSED)?;
    let head = read(root, &["rev-parse", "--quiet", "--verify", "HEAD^{commit}"]).unwrap_or_default().trim().to_owned();
    let status = read(root, &["status", "--porcelain=v1", "-z", "--untracked-files=no", "--ignore-submodules=all"])?;
    let resolved = paused.conflicts.iter().filter(|path| !paused.unresolved.contains(path)).cloned().collect();
    Ok(Resume {
        kinds: paused.conflicts.iter().cloned().zip(paused.kinds.iter().copied()).collect(),
        operation,
        onto: paused.onto,
        branch: paused.branch,
        resolved,
        unresolved: paused.unresolved,
        root: root.into(),
        head,
        status: crate::sys::sha256(status.as_bytes()),
    })
}

/// A command that goes on with an operation: never an editor, and the
/// person's own hooks and signing as in Terminal.
fn onward(root: &str) -> Command {
    let mut git = command(root);
    git.env("GIT_EDITOR", "true").env("GIT_SEQUENCE_EDITOR", "true");
    git
}

/// Goes on: stages the files whose conflict is resolved and lets Git
/// finish, or go on to the next commit of a rebase, which can stop again.
pub(crate) fn proceed(preview: Resume) -> Result<String> {
    let root = preview.root.clone();
    if resume_preview(&root).map_err(|_| STALE)? != preview {
        return Err(STALE);
    }
    if !preview.unresolved.is_empty() {
        return Err(STILL);
    }
    if !preview.resolved.is_empty() {
        let names: Vec<u8> = preview.resolved.iter().flat_map(|path| [":(literal)", path.as_str(), "\0"]).flat_map(str::bytes).collect();
        let mut git = command(&root);
        git.args(["-c", "core.hooksPath=/dev/null", "add", "-A", "--pathspec-from-file=-", "--pathspec-file-nul"]);
        update(&mut git, Some(&names), 30, ON_FAILED)?;
    }
    let verb = preview.operation.word();
    let mut git = onward(&root);
    match preview.operation {
        Operation::Merge => git.args(["-c", "user.useConfigOnly=true", "commit", "--no-edit", "--no-status"]),
        _ => git.args(["-c", "user.useConfigOnly=true", verb, "--continue"]),
    };
    let (went, said) = super::told(&mut git, None, Duration::from_secs(120));
    if went.is_err() {
        let head = read(&root, &["rev-parse", "--quiet", "--verify", "HEAD^{commit}"]).unwrap_or_default();
        let still = paused(&root);
        // A commit whose changes the other side has already is left out,
        // as Git itself suggests.
        let empty = read(&root, &["diff", "--cached", "--quiet", "--ignore-submodules=all"]).is_ok();
        let skips = matches!(preview.operation, Operation::Rebase | Operation::CherryPick)
            && still.operation == Some(preview.operation) && still.conflicts.is_empty() && empty;
        // A rebase that went on to its next commit and stopped there again.
        let further = still.operation == Some(preview.operation) && !still.conflicts.is_empty() && head.trim() != preview.head;
        if skips {
            update(onward(&root).args([verb, "--skip"]), None, 120, ON_FAILED)?;
        } else if !further && preview.hooks_said(&said) {
            super::refusal::keep(&root, &said);
            return Err(super::REFUSED);
        } else if !further {
            return Err(ON_FAILED);
        }
    }
    let next = paused(&root);
    Ok(match next.operation {
        Some(_) if !next.conflicts.is_empty() => format!("The {verb} stopped at another conflict."),
        Some(_) => format!("The {verb} goes on."),
        None => match preview.operation {
            Operation::Merge => format!("Merged {}.", if preview.onto.is_empty() { "it" } else { &preview.onto }),
            Operation::Rebase => "Rebased.".into(),
            Operation::CherryPick => "Cherry-picked.".into(),
            Operation::Revert => "Reverted.".into(),
        },
    })
}

/// Goes back to where the branch was before the operation began.
pub(crate) fn abort(preview: Resume) -> Result<String> {
    let root = preview.root.clone();
    if resume_preview(&root).map_err(|_| STALE)? != preview {
        return Err(STALE);
    }
    let verb = preview.operation.word();
    update(onward(&root).args(["-c", "core.hooksPath=/dev/null", verb, "--abort"]), None, 60, BACK_FAILED)?;
    if paused(&root).operation.is_some() {
        return Err(BACK_FAILED);
    }
    Ok(format!("Aborted the {verb}."))
}

/// How one file's conflict is settled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Settle {
    /// The whole text of our side, or of theirs, as the commit had it.
    Ours,
    Theirs,
    /// The file as it is in the folder now, markers or not.
    Keep,
    /// The file goes, as one side wanted.
    Delete,
}

impl Settle {
    pub(crate) fn read(word: &str) -> Option<Self> {
        Some(match word {
            "ours" => Self::Ours,
            "theirs" => Self::Theirs,
            "keep" => Self::Keep,
            "delete" => Self::Delete,
            _ => return None,
        })
    }
}

/// Settles the conflict of one file of a paused operation, after reading
/// the file again: Git's own ways, `checkout --ours` or `--theirs`, `add`,
/// `rm` (the cases Orca allows in src/shared/source-control/listing/
/// source-control-entry-actions.ts and VS Code in its "Keep Our Version").
pub(crate) fn settle(preview: Resume, path: &str, how: Settle) -> Result<String> {
    let root = preview.root.clone();
    if resume_preview(&root).map_err(|_| STALE)? != preview {
        return Err(STALE);
    }
    let kind = preview.kinds.iter().find(|(file, _)| file == path).map(|(_, kind)| *kind).ok_or("That file is not in conflict any more.")?;
    let there = fs::symlink_metadata(Path::new(&root).join(path)).is_ok();
    let fits = match how {
        Settle::Ours => kind.ours(),
        Settle::Theirs => kind.theirs(),
        Settle::Keep => there,
        Settle::Delete => true,
    };
    if !fits {
        return Err("That side has no text of the file. Keep it or delete it instead.");
    }
    let name = format!(":(literal){path}");
    let mut git = command(&root);
    match how {
        Settle::Ours | Settle::Theirs => {
            let side = if how == Settle::Ours { "--ours" } else { "--theirs" };
            git.args(["-c", "core.hooksPath=/dev/null", "checkout", side, "--", &name]);
            update(&mut git, None, 30, ON_FAILED)?;
            git = command(&root);
            git.args(["-c", "core.hooksPath=/dev/null", "add", "--", &name]);
        }
        Settle::Keep => {
            git.args(["-c", "core.hooksPath=/dev/null", "add", "--", &name]);
        }
        Settle::Delete => {
            git.args(["-c", "core.hooksPath=/dev/null", "rm", "--force", "--quiet", "--", &name]);
        }
    }
    update(&mut git, None, 30, ON_FAILED)?;
    let file = path.rsplit('/').next().unwrap_or(path);
    Ok(match how {
        Settle::Ours | Settle::Theirs => {
            // In a rebase, "ours" is what the branch is put onto.
            let rebase = preview.operation == Operation::Rebase;
            let side = if (how == Settle::Ours) != rebase { &preview.branch } else { &preview.onto };
            if side.is_empty() { format!("Took one side's {file}.") } else { format!("Took {file} as {side} has it.") }
        }
        Settle::Keep => format!("Marked {file} as resolved."),
        Settle::Delete => format!("Deleted {file}."),
    })
}

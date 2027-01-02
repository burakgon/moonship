//! A merge, a rebase, a cherry-pick or a revert that Git paused, mostly at
//! a conflict: what it is about, which files are still in conflict, and the
//! two ways out of it, on or back.
use super::*;
use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Instant;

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
    /// Of `unresolved`, the texts that hold Git's markers.
    pub marked: Vec<String>,
    /// Of each file in conflict, what the two sides did to it, in the order
    /// of `conflicts`.
    pub kinds: Vec<Kind>,
    /// The files whose conflict was settled since Git stopped, here or in
    /// Terminal: how each ended, and what the two sides had done to it.
    pub settled: Vec<(String, Took, Kind)>,
    /// Of each of `settled`, whether Undo can put it back without losing
    /// what someone wrote: it was settled here, or as one side had it.
    pub undoable: Vec<bool>,
}

/// How a file whose conflict was settled ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Took {
    /// The whole text of one side, as Git's `--ours` or `--theirs` names it.
    Ours,
    Theirs,
    Deleted,
    /// Neither side as it was: written by someone.
    Edited,
}

impl Took {
    /// Its word on the wire.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::Ours => "ours",
            Self::Theirs => "theirs",
            Self::Deleted => "deleted",
            Self::Edited => "edited",
        }
    }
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

const HAND: &str = "That file was changed after it was settled. Put it back in Terminal if you mean to.";
const NOT_PAUSED: &str = "Git is not in the middle of a merge, a rebase, a cherry-pick or a revert here.";
const STILL: &str = "Resolve the files still in conflict first, or hand them to the agent.";
const ON_FAILED: &str = "Git did not go on. Look at the files and the hooks in Terminal.";
/// Git refuses to go on with a rebase while a file it tracks has changes
/// that are not staged; the Core names them where it answers.
pub(crate) const UNSTAGED: &str = "Git will not go on while files have changes that are not staged. Stage or stash them, then Continue.";
/// Aborting sets back what was staged, and a rebase every file: what was
/// written since it stopped, or a file that is in the way, would go.
pub(crate) const IN_THE_WAY: &str = "Aborting would throw away files that are not saved anywhere. Look at the panel again: it names them.";
/// Git was stopped at its time limit as it went on, and may have taken a
/// commit off its list and not applied it: another Continue here would go
/// on without it.
pub(crate) const CUT: &str = "Git was stopped at its time limit as it went on, and the commit it was on may not be applied: a Continue here could leave it out. Go on in Terminal (git status, git log), or Abort.";
/// Git took a commit off the list of a cherry-pick or a revert and did not begin
/// it, as another Git had the index or a file was in its way: it would go on
/// without it.
pub(crate) const NOT_BEGUN: &str = "Git stopped before the next commit of its list and did not apply it: going on from here would leave it out. Apply that one in Terminal first (git status, git log, git cherry-pick or git revert), then go on there.";
/// The name of what `merge --autostash` put aside, until the merge ends.
const AUTOSTASH: &str = "MERGE_AUTOSTASH";
/// An abort that failed, or was stopped at its time limit in the middle of
/// setting files back, which only Terminal can finish.
const BACK_FAILED: &str = "Git did not abort, or was stopped in the middle of it, so some files may be set back and others not. Look at the folder in Terminal: git status says where it is.";
/// A rebase that still runs commands between its commits is gone on with
/// in Terminal: a command can take longer than Moonship waits for Git.
pub(crate) const RUNS_COMMANDS: &str = "This rebase still runs commands between its commits, which can take longer than Moonship waits for Git. Go on in Terminal, in the project’s folder: git rebase --continue";
/// At a rebase's command or `break`, Git goes on only once what changed
/// is committed or stashed.
pub(crate) const COMMIT_FIRST: &str = "Files have changes that are not committed where the rebase stopped. Commit them (git commit, or git commit --amend to add them to the last commit) or stash them, then Continue.";
const NOT_WHOLE: &str = "The text the file had before could not be given back whole, so it stays as it is.";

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

/// Git's own folder of a rebase it is in the middle of.
fn rebase_of(git: &Path) -> Option<PathBuf> {
    ["rebase-merge", "rebase-apply"].into_iter().map(|name| git.join(name)).find(|path| path.is_dir())
}

/// The branch a rebase moves, by its whole name: until the rebase is at its
/// end, no branch is checked out.
pub(crate) fn rebasing(root: &str) -> Option<String> {
    small(&rebase_of(&dir(root)?)?.join("head-name"))
}

/// The name a commit has among the branches, or its short form. A remote's
/// own HEAD, which Git's short name calls by the remote alone, is none.
fn named(root: &str, commit: &str) -> String {
    if !oid(commit) {
        return String::new();
    }
    let names = read(root, &["for-each-ref", "--points-at", commit, "--format=%(refname)", "refs/heads", "refs/remotes"]).unwrap_or_default();
    let branch = |name: &str| name.strip_prefix("refs/heads/").or_else(|| name.strip_prefix("refs/remotes/")).map(str::to_owned);
    names.lines().filter_map(branch).find(|name| safe(name) && !name.ends_with("/HEAD")).unwrap_or_else(|| commit.chars().take(7).collect())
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
    if let Some(folder) = rebase_of(&git) {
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
        let _ = conflicts(root, &mut paused);
        (paused.settled, paused.undoable) = settled(root, &paused.conflicts).into_iter().unzip();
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
fn conflicts(root: &str, paused: &mut Paused) -> Result<()> {
    let data = super::super::told(Path::new(root), READ)?;
    let (_, mut rows) = super::super::rows(&data)?;
    rows.retain(super::super::Row::conflict);
    let mut lengths = marker_lengths(root, rows.iter().map(|row| row.path.as_str())).into_iter();
    for row in rows {
        let both = matches!((row.index, row.disk), (b'U', b'U') | (b'A', b'A'));
        let holds = Holds::of(&Path::new(root).join(&row.path), lengths.next().unwrap_or(MARKER));
        if !both || holds != Holds::Text {
            paused.unresolved.push(row.path.clone());
        }
        if holds == Holds::Markers {
            paused.marked.push(row.path.clone());
        }
        paused.kinds.push(Kind::of(row.index, row.disk));
        paused.conflicts.push(row.path);
    }
    Ok(())
}

/// How many letters each of Git's markers has.
const MARKER: usize = 7;

/// The same for each of these files: a repository's attributes can ask for
/// longer ones.
fn marker_lengths<'a>(root: &str, paths: impl Iterator<Item = &'a str>) -> Vec<usize> {
    let mut input = Vec::new();
    for path in paths {
        input.extend_from_slice(path.as_bytes());
        input.push(0);
    }
    if input.is_empty() {
        return Vec::new();
    }
    let told = super::super::git(Path::new(root), &["check-attr", "-z", "--stdin", "conflict-marker-size"], Some(&input), READ).unwrap_or_default();
    // Of each: its path, the attribute's name, and what it is set to.
    let set = told.split(|&b| b == 0).skip(2).step_by(3);
    set.map(|length| std::str::from_utf8(length).ok().and_then(|length| length.parse().ok()).filter(|&length| length > 0).unwrap_or(MARKER)).collect()
}

/// The stages of each file in Git's index from a listing of `ls-files
/// --stage` or `--resolve-undo`: the base, ours and theirs, as Git numbers
/// them 1 to 3, with the mode; 0 is a file not in conflict.
type Stages = [Option<(String, String)>; 4];

fn staged(data: &[u8]) -> Vec<(String, Stages)> {
    let mut files: Vec<(String, Stages)> = Vec::new();
    for entry in data.split(|&b| b == 0).filter(|entry| !entry.is_empty()) {
        let Some(tab) = entry.iter().position(|&b| b == b'\t') else { continue };
        let (Ok(head), Ok(path)) = (std::str::from_utf8(&entry[..tab]), std::str::from_utf8(&entry[tab + 1..])) else { continue };
        let mut fields = head.split(' ');
        let (Some(mode), Some(object), Some(stage)) = (fields.next(), fields.next(), fields.next()) else { continue };
        let Some(stage) = stage.parse::<usize>().ok().filter(|&stage| stage < 4) else { continue };
        if !oid(object) || !safe(path) {
            continue;
        }
        if files.last().is_none_or(|(last, _)| last != path) {
            files.push((path.to_owned(), Stages::default()));
        }
        if let Some((_, stages)) = files.last_mut() {
            stages[stage] = Some((mode.to_owned(), object.to_owned()));
        }
    }
    files
}

impl Kind {
    /// What the two sides did, by the stages Git kept of them.
    fn kept(stages: &Stages) -> Self {
        match (stages[1].is_some(), stages[2].is_some(), stages[3].is_some()) {
            (true, true, true) => Self::BothChanged,
            (false, true, true) => Self::BothAdded,
            (true, true, false) => Self::DeletedByThem,
            (true, false, true) => Self::DeletedByUs,
            (false, true, false) => Self::AddedByUs,
            (false, false, true) => Self::AddedByThem,
            _ => Self::BothDeleted,
        }
    }
}

/// The files whose conflict was settled since the operation stopped, as Git
/// keeps them to undo (`ls-files --resolve-undo`, which a Git before 2.40
/// does not know: it lists none), and how each ended by what the index
/// holds of it now.
fn settled(root: &str, open: &[String]) -> Vec<((String, Took, Kind), bool)> {
    let Ok(data) = super::super::git(Path::new(root), &["ls-files", "-z", "--resolve-undo"], None, READ) else { return Vec::new() };
    let mut kept = staged(&data);
    kept.retain(|(path, _)| !open.contains(path));
    kept.truncate(500);
    if kept.is_empty() {
        return Vec::new();
    }
    let mut args = vec!["ls-files", "-z", "--stage", "--"];
    args.extend(kept.iter().map(|(path, _)| path.as_str()));
    let Ok(now) = super::super::git(Path::new(root), &args, None, READ) else { return Vec::new() };
    let now = staged(&now);
    let notes = noted(root);
    kept.into_iter()
        .map(|(path, stages)| {
            let held = now.iter().find(|(name, _)| *name == path).and_then(|(_, now)| now[0].as_ref().map(|(_, object)| object.clone()));
            let side = |stage: usize| stages[stage].as_ref().map(|(_, object)| object);
            let took = match held {
                None => Took::Deleted,
                Some(object) if side(2) == Some(&object) => Took::Ours,
                Some(object) if side(3) == Some(&object) => Took::Theirs,
                Some(_) => Took::Edited,
            };
            let kind = Kind::kept(&stages);
            let stamp = stamp(&stages);
            let noted = notes.iter().any(|line| line[0] == path && line[1..4] == stamp);
            ((path, took, kind), noted || took != Took::Edited)
        })
        .collect()
}

/// Where the text of a file is kept from just before its conflict was
/// settled here, so that Undo gives back exactly that: Git's own folder,
/// and gone with the operation.
const NOTE: &str = "moonship-settled";

fn note(root: &str) -> Option<PathBuf> {
    let path = read(root, &["rev-parse", "--git-path", NOTE]).ok()?;
    let path = path.trim_end();
    (safe(path) && !path.is_empty()).then(|| Path::new(root).join(path))
}

/// Each line: the file, the three stages it was settled from, and the text
/// it had then, or "-" for none; every field ends in a zero byte.
fn noted(root: &str) -> Vec<[String; 5]> {
    let Some(text) = note(root).and_then(|path| fs::read(path).ok()) else { return Vec::new() };
    let fields: Vec<String> = text.split(|&b| b == 0).map(|field| String::from_utf8_lossy(field).into_owned()).collect();
    fields.as_chunks::<5>().0.to_vec()
}

fn stamp(stages: &Stages) -> [String; 3] {
    [1, 2, 3].map(|stage| stages[stage].as_ref().map_or_else(|| "-".to_owned(), |(_, object)| object.clone()))
}

/// The stages of one file as the index holds them now.
fn stages(root: &str, path: &str) -> Result<Stages> {
    let data = super::super::git(Path::new(root), &["ls-files", "-z", "--stage", "--", path], None, READ)?;
    Ok(staged(&data).into_iter().find(|(name, _)| name == path).map(|(_, stages)| stages).unwrap_or_default())
}

/// Keeps the file's text as it is, before its conflict is settled, so that
/// Undo gives back exactly that: a file of any size, as Git keeps any, and
/// a link as a link. Where it cannot be kept, nothing is settled.
fn remember(root: &str, path: &str) -> Result<()> {
    let stages = stages(root, path)?;
    let file = Path::new(root).join(path);
    let object = |git: &mut Command, input: Option<&[u8]>| -> Result<String> {
        let object = capture(git, input, Duration::from_secs(120), 200, false, READ)?;
        let object = String::from_utf8_lossy(&object).trim().to_owned();
        if oid(&object) { Ok(object) } else { Err(READ) }
    };
    let text = match fs::symlink_metadata(&file) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => "-".to_owned(),
        Err(_) => return Err(READ),
        Ok(meta) if meta.is_file() => object(command(root)?.args(["hash-object", "-w", "--no-filters", "--", path]), None)?,
        Ok(meta) if meta.file_type().is_symlink() => {
            let target = fs::read_link(&file).map_err(|_| READ)?;
            format!("@{}", object(command(root)?.args(["hash-object", "-w", "--stdin"]), Some(target.as_os_str().as_encoded_bytes()))?)
        }
        // A folder where the file was holds no text: Undo marks the
        // conflict again instead.
        Ok(_) => return Ok(()),
    };
    let Some(place) = note(root) else { return Ok(()) };
    let [base, ours, theirs] = stamp(&stages);
    let mut line = Vec::new();
    for field in [path, &base, &ours, &theirs, &text] {
        line.extend_from_slice(field.as_bytes());
        line.push(0);
    }
    use std::io::Write;
    let mut out = fs::OpenOptions::new().create(true).append(true).open(place).map_err(|_| ON_FAILED)?;
    out.write_all(&line).map_err(|_| ON_FAILED)
}

/// Writes a text Git keeps to a new file, of any size, in a time.
fn written(root: &str, object: &str, to: &Path) -> Result<()> {
    let out = fs::OpenOptions::new().write(true).create_new(true).open(to).map_err(|_| NOT_WHOLE)?;
    let mut child = command(root)?
        .args(["cat-file", "blob", object])
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| NOT_WHOLE)?;
    match super::super::ended(&mut child, Instant::now() + Duration::from_secs(120)) {
        Ok(Some(status)) if status.success() => Ok(()),
        Ok(Some(_)) => Err(NOT_WHOLE),
        _ => {
            super::super::end(&mut child);
            Err(NOT_WHOLE)
        }
    }
}

/// What Undo lays back, made beside the file before the index is touched.
enum Back {
    /// The file was not there.
    Gone,
    /// A file or a link, whole, by a name of its own beside the file.
    Ready(PathBuf),
    /// Nothing was kept: Git's markers instead.
    Marked,
}

/// Takes away what an Undo of a Moonship that ended in its middle left
/// beside these files: only where that Moonship is gone.
fn sweep<'a>(root: &str, paths: impl Iterator<Item = &'a str>) {
    let mut folders: Vec<(PathBuf, Vec<String>)> = Vec::new();
    for path in paths {
        let file = Path::new(root).join(path);
        let (Some(folder), Some(name)) = (file.parent(), file.file_name()) else { continue };
        let start = format!(".{}.moonship-", name.to_string_lossy());
        match folders.iter_mut().find(|(known, _)| known == folder) {
            Some((_, starts)) => starts.push(start),
            None => folders.push((folder.to_path_buf(), vec![start])),
        }
    }
    for (folder, starts) in folders.iter().take(64) {
        let Ok(entries) = fs::read_dir(folder) else { continue };
        for entry in entries.flatten().take(10_000) {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(pid) = starts.iter().find_map(|start| name.strip_prefix(start.as_str())) else { continue };
            let Ok(pid) = pid.parse::<i32>() else { continue };
            let gone = pid > 0
                && pid != std::process::id() as i32
                && crate::sys::signal_process(pid, 0).is_err_and(|error| error.raw_os_error() == Some(3));
            if gone {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

/// Makes what Undo gives back, whole, beside the file; or nothing.
fn ready(root: &str, path: &str, text: Option<&str>, runs: bool) -> Result<Back> {
    let file = Path::new(root).join(path);
    let (link, object) = match text {
        Some("-") => return Ok(Back::Gone),
        Some(text) if oid(text) => (false, text),
        Some(text) if text.strip_prefix('@').is_some_and(oid) => (true, &text[1..]),
        _ => return Ok(Back::Marked),
    };
    let name = file.file_name().ok_or(NOT_WHOLE)?.to_string_lossy().into_owned();
    let folder = file.parent().ok_or(NOT_WHOLE)?;
    fs::create_dir_all(folder).map_err(|_| NOT_WHOLE)?;
    let beside = folder.join(format!(".{name}.moonship-{}", std::process::id()));
    let _ = fs::remove_file(&beside);
    let made = if link {
        let target = capture(command(root)?.args(["cat-file", "blob", object]), None, Duration::from_secs(8), 4096, false, NOT_WHOLE)?;
        use std::os::unix::ffi::OsStrExt;
        std::os::unix::fs::symlink(std::ffi::OsStr::from_bytes(&target), &beside).map_err(|_| NOT_WHOLE)
    } else {
        written(root, object, &beside).and_then(|()| {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&beside, fs::Permissions::from_mode(if runs { 0o755 } else { 0o644 })).map_err(|_| NOT_WHOLE)
        })
    };
    match made {
        Ok(()) => Ok(Back::Ready(beside)),
        Err(reason) => {
            let _ = fs::remove_file(&beside);
            Err(reason)
        }
    }
}

/// Puts a settled file back in conflict: Git's stages again, and the text
/// the file had before, or Git's markers where that was not kept. What
/// comes back is made whole first: if it cannot be, nothing changes.
fn unsettle(preview: &Resume, path: &str) -> Result<String> {
    let root = preview.root.as_str();
    let Some(at) = preview.settled.iter().position(|(file, _, _)| file == path) else { return Err("That file is not settled any more.") };
    // What someone wrote since, or wrote to settle it in Terminal, is never
    // put under Git's markers.
    if !preview.undoable.get(at).copied().unwrap_or(false) {
        return Err(HAND);
    }
    let there = fs::symlink_metadata(Path::new(root).join(path)).is_ok();
    let took = preview.settled.get(at).map_or(Took::Edited, |(_, took, _)| *took);
    let same = match took {
        Took::Deleted => !there,
        _ => there && read(root, &["diff", "--quiet", "--no-ext-diff", "--no-textconv", "--", &format!(":(literal){path}")]).is_ok(),
    };
    if !same {
        return Err(HAND);
    }
    // The stages it is put back to, as Git remembers them.
    let undo = super::super::git(Path::new(root), &["ls-files", "-z", "--resolve-undo", "--", path], None, READ)?;
    let stages = staged(&undo).into_iter().find(|(name, _)| name == path).map(|(_, stages)| stages).ok_or("That file is not settled any more.")?;
    let stamp = stamp(&stages);
    let text = noted(root).into_iter().rev().find(|line| line[0] == path && line[1..4] == stamp).map(|line| line[4].clone());
    let runs = stages.iter().flatten().any(|(mode, _)| mode == "100755");
    let back = ready(root, path, text.as_deref(), runs)?;
    let drop = |back: &Back| {
        if let Back::Ready(beside) = back {
            let _ = fs::remove_file(beside);
        }
    };
    if let Err(reason) = in_turn(command(root)?.args(["-c", "core.hooksPath=/dev/null", "update-index", "--unresolve", "--", path]), None, 30, ON_FAILED) {
        drop(&back);
        return Err(reason);
    }
    let file = Path::new(root).join(path);
    let laid = match &back {
        Back::Gone => match fs::remove_file(&file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(NOT_WHOLE),
            _ => Ok(()),
        },
        Back::Ready(beside) => fs::rename(beside, &file).map_err(|_| NOT_WHOLE),
        Back::Marked => {
            let name = format!(":(literal){path}");
            match (stages[2].is_some(), stages[3].is_some()) {
                (false, false) => Ok(()),
                sides => {
                    let side = match sides {
                        (true, true) => "-m",
                        (true, false) => "--ours",
                        _ => "--theirs",
                    };
                    in_turn(command(root)?.args(["-c", "core.hooksPath=/dev/null", "checkout", side, "--", &name]), None, 30, ON_FAILED)
                }
            }
        }
    };
    if let Err(reason) = laid {
        drop(&back);
        // Settled again as it was, so that it never counts as resolved by
        // a text that is not the one it had.
        let name = format!(":(literal){path}");
        let _ = if took == Took::Deleted {
            in_turn(command(root)?.args(["-c", "core.hooksPath=/dev/null", "update-index", "--force-remove", "--", path]), None, 30, ON_FAILED)
        } else {
            in_turn(command(root)?.args(["-c", "core.hooksPath=/dev/null", "add", "--", &name]), None, 30, ON_FAILED)
        };
        return Err(reason);
    }
    Ok(format!("Put {} back in conflict.", path.rsplit('/').next().unwrap_or(path)))
}

/// Puts Git's markers back into a file that is in conflict and whose
/// markers were taken out of it. What was written in it goes: the person
/// is asked before.
fn reopen(root: &str, path: &str) -> Result<String> {
    let name = format!(":(literal){path}");
    in_turn(command(root)?.args(["-c", "core.hooksPath=/dev/null", "checkout", "-m", "--", &name]), None, 30, ON_FAILED)?;
    Ok(format!("Put {} back in conflict.", path.rsplit('/').next().unwrap_or(path)))
}

/// The note goes with the operation it was for.
fn forget(root: &str) {
    if let Some(place) = note(root) {
        let _ = fs::remove_file(place);
    }
    super::refusal::uncut(root);
}

/// What this pause is: the operation's files of Git's own as they are, so
/// that a pause Git or a person went on from is another.
fn pause(root: &str) -> Option<String> {
    let git = dir(root)?;
    let mut files = Vec::new();
    for name in ["HEAD", "MERGE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD", "REBASE_HEAD", "rebase-merge/done", "rebase-merge/git-rebase-todo", "sequencer/todo"] {
        files.extend(name.bytes().chain([0]));
        files.extend(fs::read(git.join(name)).unwrap_or_default());
        files.push(0);
    }
    Some(crate::sys::sha256(&files).iter().map(|b| format!("{b:02x}")).collect())
}

/// Keeps that Git was stopped at its time limit in this pause.
fn cut(root: &str) {
    if let Some(pause) = pause(root) {
        super::refusal::cut(root, &pause);
    }
}

/// What a file in conflict holds in the folder.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Holds {
    /// A text with Git's markers in it, and one without.
    Markers,
    Text,
    /// Nothing they could be in: a picture, a link, a file too large to
    /// look through, or no file.
    Other,
}

impl Holds {
    fn of(path: &Path, length: usize) -> Self {
        let Ok(meta) = fs::symlink_metadata(path) else { return Self::Other };
        if !meta.is_file() || meta.len() > 16 << 20 {
            return Self::Other;
        }
        let Ok(bytes) = fs::read(path) else { return Self::Other };
        if bytes[..bytes.len().min(8000)].contains(&0) {
            return Self::Other;
        }
        let marker = |line: &[u8], mark: u8| line.iter().take_while(|&&b| b == mark).count() == length && line.get(length).is_none_or(|c| matches!(c, b' ' | b'\r'));
        let marked = bytes.split(|&b| b == b'\n').any(|line| marker(line, b'<') || marker(line, b'>'));
        if marked { Self::Markers } else { Self::Text }
    }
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
    /// The files settled since Git stopped, which can be put back.
    pub settled: Vec<(String, Took, Kind)>,
    pub undoable: Vec<bool>,
    /// Going on runs the repository's hooks, as a commit does.
    pub hooks: bool,
    /// The commands a rebase still runs between its commits, as `git
    /// rebase --exec` or an edited list put them there: each once, whole,
    /// with how many times it runs.
    pub commands: Vec<(String, usize)>,
    /// How many times a command runs in all.
    pub runs: usize,
    /// Whether every command is in `commands` as it is written: where one
    /// is too long to read or there are too many, none is.
    pub whole: bool,
    /// The files Git tracks whose changes are not staged, beside those in
    /// conflict: a rebase does not go on while there are any.
    pub unstaged: Vec<String>,
    /// What aborting would throw away that is not the operation's own:
    /// what was staged since it stopped, and of a rebase, files changed
    /// since it stopped and files in the way of setting them back.
    pub lost: Vec<String>,
    /// Files Git was told to take as unchanged that changed: aborting, or
    /// leaving a commit out, would write over them.
    pub hidden: Vec<String>,
    root: String,
    head: String,
    status: [u8; 32],
    /// What a rebase still has to do, as a whole.
    todo: [u8; 32],
    settings: Settings,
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
        w.tag(1).str("resume").str(&self.root).str(self.operation.word()).str(&self.head).bytes(&self.status).bytes(&self.todo);
        self.settings.seal(&mut w);
        crate::sys::sha256(&w.finish())
    }
}

/// The hooks that going on can run: a commit's, a rebase's after it, and
/// those of `git am`, which a rebase of Git's older kind goes on with.
const HOOKS: &[&str] = &[
    "pre-commit",
    "prepare-commit-msg",
    "commit-msg",
    "post-commit",
    "post-rewrite",
    "post-checkout",
    "reference-transaction",
    "post-index-change",
    "applypatch-msg",
    "pre-applypatch",
    "post-applypatch",
];

/// The most different commands of a rebase's list that are told, and the
/// longest: a list beyond either is continued in Terminal, where it can be
/// read, and never told in part.
const COMMANDS: usize = 200;
const LONGEST: usize = 4096;

/// What a paused rebase's list still runs between its commits.
#[derive(Default)]
struct Todo {
    commands: Vec<(String, usize)>,
    runs: usize,
    whole: bool,
    /// The list as a whole, so that a list changed after the question was
    /// shown makes another key.
    seal: [u8; 32],
}

fn todo(root: &str) -> Todo {
    let Some(list) = dir(root).and_then(|git| fs::read(git.join("rebase-merge/git-rebase-todo")).ok()) else { return Todo { whole: true, ..Todo::default() } };
    let mut todo = Todo { whole: true, seal: crate::sys::sha256(&list), ..Todo::default() };
    for line in String::from_utf8_lossy(&list).lines() {
        let Some((word, command)) = line.trim_start().split_once([' ', '\t']) else { continue };
        let command = command.trim();
        if !matches!(word, "exec" | "x") || command.is_empty() {
            continue;
        }
        todo.runs += 1;
        let command = shown(command);
        if let Some((_, times)) = todo.commands.iter_mut().find(|(known, _)| *known == command) {
            *times += 1;
        } else if todo.commands.len() < COMMANDS && command.chars().count() <= LONGEST {
            todo.commands.push((command, 1));
        } else {
            todo.whole = false;
        }
    }
    if !todo.whole {
        todo.commands.clear();
    }
    todo
}

pub(crate) fn resume_preview(root: &str) -> Result<Resume> {
    // Settling, going on and going back run the repository's filters, and
    // going on its hooks: never a program its own settings name.
    let settings = guarded(root, HOOKS)?;
    let paused = paused(root);
    let operation = paused.operation.ok_or(NOT_PAUSED)?;
    let head = read(root, &["rev-parse", "--quiet", "--verify", "HEAD^{commit}"]).unwrap_or_default().trim().to_owned();
    let status = read(root, &["status", "--porcelain=v1", "-z", "--untracked-files=no", "--ignore-submodules=all"])?;
    // A file resolved or written to after the question was shown makes
    // another key, so that no answer acts on what it did not show.
    let mut seen = status.into_bytes();
    for path in paused.conflicts.iter().chain(paused.settled.iter().map(|(path, _, _)| path)) {
        seen.extend(path.as_bytes());
        seen.push(paused.unresolved.contains(path) as u8);
        seen.extend(super::discard::stamp(&Path::new(root).join(path)));
    }
    let resolved = paused.conflicts.iter().filter(|path| !paused.unresolved.contains(path)).cloned().collect();
    let todo = if operation == Operation::Rebase { todo(root) } else { Todo { whole: true, ..Todo::default() } };
    let ours = |path: &String| paused.conflicts.contains(path) || paused.settled.iter().any(|(settled, _, _)| settled == path);
    let unstaged: Vec<String> = changed(root, &[])?.into_iter().filter(|path| !paused.conflicts.contains(path)).collect();
    let lost = lost(root, operation, &unstaged, ours)?;
    let hidden = super::hidden(root)?;
    Ok(Resume {
        hooks: settings.hooks,
        commands: todo.commands,
        runs: todo.runs,
        whole: todo.whole,
        unstaged,
        lost,
        hidden,
        todo: todo.seal,
        settings,
        kinds: paused.conflicts.iter().cloned().zip(paused.kinds.iter().copied()).collect(),
        settled: paused.settled,
        undoable: paused.undoable,
        operation,
        onto: paused.onto,
        branch: paused.branch,
        resolved,
        unresolved: paused.unresolved,
        root: root.into(),
        head,
        status: crate::sys::sha256(&seen),
    })
}

/// The files Git tracks that differ between the index and the folder, or
/// with `against`, between that commit and both.
fn changed(root: &str, against: &[&str]) -> Result<Vec<String>> {
    let mut args = vec!["diff", "--name-only", "-z", "--no-ext-diff", "--no-textconv", "--no-renames", "--ignore-submodules=all"];
    args.extend_from_slice(against);
    args.push("--");
    let names = read(root, &args)?;
    Ok(names.split('\0').filter(|name| !name.is_empty()).map(str::to_owned).collect())
}

/// The paths the operation itself brings, which aborting takes back as it
/// should: the changes of the commit it is on, or of a merge, what the
/// other side changed since the two met. None where it is on no commit of
/// its own, as a rebase is at an `edit`, a `break` or a command.
fn brought(root: &str, operation: Operation) -> Result<Option<Vec<String>>> {
    let Some(git) = dir(root) else { return Err(READ) };
    let heads: Vec<String> = match operation {
        Operation::Merge => {
            let mut text = String::new();
            let _ = fs::File::open(git.join("MERGE_HEAD")).and_then(|file| file.take(64 << 10).read_to_string(&mut text));
            text.lines().map(str::trim).filter(|head| oid(head)).map(str::to_owned).collect()
        }
        // At a pick Git could not apply: not at an `edit`, whose commit is
        // made, nor where the step is no pick.
        Operation::Rebase => {
            let picked = stopped_at(root).is_some_and(|(word, _)| matches!(word.as_str(), "pick" | "p" | "reword" | "r" | "squash" | "s" | "fixup" | "f" | "merge" | "m"));
            small(&git.join("REBASE_HEAD")).filter(|head| picked && oid(head) && !git.join("rebase-merge/amend").exists()).into_iter().collect()
        }
        Operation::CherryPick => small(&git.join("CHERRY_PICK_HEAD")).filter(|head| oid(head)).into_iter().collect(),
        Operation::Revert => small(&git.join("REVERT_HEAD")).filter(|head| oid(head)).into_iter().collect(),
    };
    if heads.is_empty() {
        return Ok(None);
    }
    let mut paths = Vec::new();
    for head in heads {
        let names = match operation {
            Operation::Merge => read(root, &["diff", "--name-only", "-z", "--no-ext-diff", "--no-textconv", "--no-renames", &format!("HEAD...{head}"), "--"])?,
            _ => read(root, &["diff-tree", "--root", "-r", "-m", "--first-parent", "--name-only", "-z", "--no-renames", "--no-commit-id", "--no-ext-diff", "--no-textconv", &head, "--"])?,
        };
        paths.extend(names.split('\0').filter(|name| !name.is_empty()).map(str::to_owned));
    }
    Ok(Some(paths))
}

/// What aborting would throw away that is not the operation's own. Every
/// abort sets back each path whose index differs from the last commit: a
/// path staged since it stopped goes, a new file too, unless it is in
/// conflict, settled, or one the operation brings. A rebase's abort also
/// sets the folder back as the branch was, by force: a file changed and
/// not staged since it stopped goes, and so does a file Git does not track
/// that is where the branch has one.
fn lost(root: &str, operation: Operation, unstaged: &[String], ours: impl Fn(&String) -> bool) -> Result<Vec<String>> {
    let mut lost: Vec<String> = if operation == Operation::Rebase { unstaged.iter().filter(|path| !ours(path)).cloned().collect() } else { Vec::new() };
    let brought = brought(root, operation)?;
    for path in changed(root, &["--cached", "HEAD"])? {
        let own = ours(&path) || brought.as_ref().is_some_and(|brought| brought.contains(&path));
        if !own && !lost.contains(&path) {
            lost.push(path);
        }
    }
    if operation != Operation::Rebase {
        lost.sort();
        return Ok(lost);
    }
    let Some(git) = dir(root) else { return Err(READ) };
    // The branch as it was before the rebase began, where the abort goes.
    let before = small(&git.join("rebase-merge/orig-head")).or_else(|| small(&git.join("rebase-apply/orig-head"))).filter(|head| oid(head)).ok_or(READ)?;
    let tracked = read(root, &["ls-files", "-z", "--cached"])?;
    let tracked: std::collections::HashSet<&str> = tracked.split('\0').collect();
    let names = read(root, &["diff", "--name-only", "-z", "--no-ext-diff", "--no-textconv", "--no-renames", "--diff-filter=A", "HEAD", &before, "--"])?;
    for path in names.split('\0').filter(|name| !name.is_empty() && !tracked.contains(name)) {
        if fs::symlink_metadata(Path::new(root).join(path)).is_ok() && !lost.iter().any(|kept| kept == path) {
            lost.push(path.to_owned());
        }
    }
    lost.sort();
    Ok(lost)
}

/// The step of a rebase that it stopped at, as its list of what was done
/// says it: its word and the rest of its line.
fn stopped_at(root: &str) -> Option<(String, String)> {
    let git = dir(root)?;
    if git.join("rebase-apply").is_dir() {
        // Git's older kind applies patches one by one, and stops only at
        // one that does not apply.
        return Some(("pick".into(), String::new()));
    }
    let done = fs::read(git.join("rebase-merge/done")).ok()?;
    let text = String::from_utf8_lossy(&done);
    let line = text.lines().map(str::trim).rfind(|line| !line.is_empty() && !line.starts_with('#'))?;
    let (word, rest) = line.split_once([' ', '\t']).unwrap_or((line, ""));
    Some((word.to_owned(), rest.trim().to_owned()))
}

/// Whether a stopped pick's change is already in the branch, so that
/// leaving it out loses nothing: Git stopped at a pick, and the index and
/// the folder are as the last commit is.
fn already_in(root: &str, operation: Operation) -> bool {
    let picked = match operation {
        Operation::Rebase => stopped_at(root).is_some_and(|(word, _)| matches!(word.as_str(), "pick" | "p")),
        Operation::CherryPick => dir(root).is_some_and(|git| git.join("CHERRY_PICK_HEAD").is_file()),
        _ => false,
    };
    let flags = ["--quiet", "--no-ext-diff", "--no-textconv", "--ignore-submodules=all"];
    picked
        && read(root, &[&["diff"][..], &flags, &["HEAD", "--"]].concat()).is_ok()
        && read(root, &[&["diff", "--cached"][..], &flags, &["HEAD", "--"]].concat()).is_ok()
}

/// Whether Git took the next commit of a cherry-pick or a revert off its list and
/// went no further: nothing of it is there, and Git's own Continue goes on with
/// the one after it.
fn not_begun(root: &str) -> bool {
    dir(root).is_some_and(|git| git.join("sequencer/todo").is_file())
        && paused(root).operation.is_none()
        && read(root, &["diff", "--cached", "--quiet", "--no-ext-diff", "--no-textconv", "--ignore-submodules=all", "HEAD", "--"]).is_ok()
}

/// How many commands a paused rebase still runs between its commits.
pub(crate) fn runs_commands(root: &str) -> usize {
    if paused(root).operation == Some(Operation::Rebase) { todo(root).runs } else { 0 }
}

/// Whether files Git tracks differ from the last commit, staged or not.
fn uncommitted(root: &str) -> bool {
    let flags = ["--quiet", "--no-ext-diff", "--no-textconv", "--ignore-submodules=all"];
    read(root, &[&["diff"][..], &flags, &["HEAD", "--"]].concat()).is_err() || read(root, &[&["diff", "--cached"][..], &flags, &["HEAD", "--"]].concat()).is_err()
}

/// Where a rebase stopped at one of its commands or at a `break` with
/// files changed and not committed, which Git goes on from only once they
/// are committed or stashed: the words that say so, with the line.
pub(crate) fn commit_first(root: &str) -> Option<String> {
    let (word, rest) = stopped_at(root)?;
    if !matches!(word.as_str(), "exec" | "x" | "break" | "b") || !uncommitted(root) {
        return None;
    }
    let line = shown(if rest.is_empty() { word } else { format!("{word} {rest}") }.as_str());
    Some(format!(
        "The rebase stopped at “{line}”, and files have changes that are not committed. Commit them (git commit, or git commit --amend to add them to the last commit) or stash them, then Continue."
    ))
}

/// A character that draws as nothing or as blank space, or turns the
/// text around it: a control, a format character, a space other than the
/// plain one, a tag or a variation selector.
pub(crate) fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{a0}' | '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{600}'..='\u{605}' | '\u{6dd}' | '\u{70f}' | '\u{890}' | '\u{891}' | '\u{8e2}'
                | '\u{115f}' | '\u{1160}' | '\u{1680}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}'
                | '\u{2000}'..='\u{200f}' | '\u{2028}'..='\u{202f}' | '\u{205f}'..='\u{206f}' | '\u{3000}' | '\u{3164}'
                | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}'
                | '\u{110bd}' | '\u{110cd}' | '\u{13430}'..='\u{1343f}' | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}'
                | '\u{e0000}'..='\u{e0fff}'
        )
}

/// A command a rebase ran, as one line a person can read whole: no control,
/// format or direction characters, each shown by its number instead.
pub(crate) fn shown(command: &str) -> String {
    let mut out = String::with_capacity(command.len());
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        // A run of spaces could push the rest of a line out of sight: it is
        // said by its length.
        if c == ' ' && chars.peek() == Some(&' ') {
            let mut run = 1;
            while chars.next_if_eq(&' ').is_some() {
                run += 1;
            }
            if run > 3 {
                let _ = std::fmt::Write::write_fmt(&mut out, format_args!(" ⟨{run} spaces⟩ "));
            } else {
                out.extend(std::iter::repeat_n(' ', run));
            }
            continue;
        }
        if hidden(c) {
            let _ = std::fmt::Write::write_fmt(&mut out, format_args!("\\u{{{:x}}}", c as u32));
        } else {
            out.push(c);
        }
    }
    out
}

/// A command that goes on with an operation: never an editor, and the
/// person's own hooks and signing as in Terminal.
fn onward(root: &str) -> Result<Command> {
    let mut git = command(root)?;
    git.env("GIT_EDITOR", "true").env("GIT_SEQUENCE_EDITOR", "true");
    Ok(git)
}

/// How long Git is given to go on with an operation: two minutes, or what
/// a test that stops it on purpose gives.
fn going_on() -> u64 {
    #[cfg(test)]
    if let Some(&seconds) = GOING_ON.get() {
        return seconds;
    }
    120
}

#[cfg(test)]
pub(super) static GOING_ON: std::sync::OnceLock<u64> = std::sync::OnceLock::new();

/// Goes on: stages the files whose conflict is resolved and lets Git
/// finish, or go on to the next commit of a rebase, which can stop again.
pub(crate) fn proceed(preview: Resume) -> Result<String> {
    let root = preview.root.clone();
    if resume_preview(&root).map_err(|_| STALE)? != preview {
        return Err(STALE);
    }
    if pause(&root).is_some_and(|pause| super::refusal::was_cut(&root, &pause)) {
        return Err(CUT);
    }
    if !preview.unresolved.is_empty() {
        return Err(STILL);
    }
    // A command it still runs could take longer than the time Git is
    // given here: in Terminal it runs as long as it takes.
    if preview.operation == Operation::Rebase && preview.runs > 0 {
        return Err(RUNS_COMMANDS);
    }
    if preview.operation == Operation::Rebase && commit_first(&root).is_some() {
        return Err(COMMIT_FIRST);
    }
    if preview.operation == Operation::Rebase && !preview.unstaged.is_empty() {
        return Err(UNSTAGED);
    }
    if !preview.resolved.is_empty() {
        let names: Vec<u8> = preview.resolved.iter().flat_map(|path| [":(literal)", path.as_str(), "\0"]).flat_map(str::bytes).collect();
        let mut git = command(&root)?;
        git.args(["-c", "core.hooksPath=/dev/null", "add", "-A", "--pathspec-from-file=-", "--pathspec-file-nul"]);
        in_turn(&mut git, Some(&names), 30, ON_FAILED)?;
    }
    let verb = preview.operation.word();
    let mut git = onward(&root)?;
    match preview.operation {
        // Git's "# Conflicts:" lines go, as an editor in Terminal would
        // have them go.
        Operation::Merge => git.args(["-c", "user.useConfigOnly=true", "commit", "--no-edit", "--no-status", "--cleanup=strip"]),
        _ => git.args(["-c", "user.useConfigOnly=true", verb, "--continue"]),
    };
    let (went, said) = super::told(&mut git, None, Duration::from_secs(going_on()));
    // Stopped at its time limit, Git may have taken a commit off its list
    // and not applied it: nothing is left out, nothing is called failed,
    // and where it was is said.
    if went == Err(super::super::BUSY) {
        let at = (preview.operation == Operation::Rebase).then(|| stopped_at(&root)).flatten().map(|(word, rest)| shown(if rest.is_empty() { word } else { format!("{word} {rest}") }.as_str()));
        let at = at.map(|line| format!(", at “{line}”")).unwrap_or_default();
        cut(&root);
        return Ok(format!(
            "Git was stopped after two minutes in the middle of the {verb}{at}. The commit it was on may not be applied: look at the folder in Terminal (git status, git log) and go on there."
        ));
    }
    if went.is_err() {
        let head = read(&root, &["rev-parse", "--quiet", "--verify", "HEAD^{commit}"]).unwrap_or_default();
        let still = paused(&root);
        // A commit whose changes the branch has already is left out, as Git
        // itself suggests: only where leaving it out throws nothing away,
        // since a rebase leaves it out by setting every file back.
        let skips = matches!(preview.operation, Operation::Rebase | Operation::CherryPick)
            && still.operation == Some(preview.operation) && still.conflicts.is_empty() && already_in(&root, preview.operation);
        // A rebase that went on to its next commit and stopped there again.
        let further = still.operation == Some(preview.operation) && !still.conflicts.is_empty() && head.trim() != preview.head;
        // Or at one of its commands, which failed: what it changed stays.
        let command = (still.operation == Some(Operation::Rebase)).then(|| stopped_at(&root)).flatten().filter(|(word, _)| matches!(word.as_str(), "exec" | "x"));
        if skips && !super::hidden(&root)?.is_empty() {
            return Err(super::HIDDEN);
        } else if skips {
            let (went, _) = super::told(onward(&root)?.args([verb, "--skip"]), None, Duration::from_secs(going_on()));
            if let Err(reason) = went {
                if reason == super::super::BUSY {
                    cut(&root);
                }
                return Err(if not_begun(&root) { NOT_BEGUN } else { ON_FAILED });
            }
        } else if let Some((_, command)) = command {
            return Ok(if uncommitted(&root) {
                format!("The rebase stopped where its command “{}” failed. What it changed is kept: commit it (git commit, or git commit --amend to add it to the last commit) or stash it, then Continue.", shown(&command))
            } else {
                format!("The rebase stopped where its command “{}” failed. Nothing it changed is left to commit: Continue goes on with the next step.", shown(&command))
            });
        } else if not_begun(&root) {
            return Err(NOT_BEGUN);
        } else if !further && preview.hooks_said(&said) {
            super::refusal::keep(&root, &said);
            return Err(super::REFUSED);
        } else if !further {
            return Err(ON_FAILED);
        }
    }
    let next = paused(&root);
    if next.operation.is_none() {
        forget(&root);
    }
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
    // A rebase is aborted by setting every file back by force: never over
    // what is the person's. The others set back only what is theirs.
    if !preview.hidden.is_empty() {
        return Err(super::HIDDEN);
    }
    if !preview.lost.is_empty() {
        return Err(IN_THE_WAY);
    }
    let verb = preview.operation.word();
    // What Git stashed by itself before a merge has one name, which an abort takes
    // away before it wants the index. Where Git came no further, as another had
    // that, the next abort needs the name again: it alone leads to those changes.
    let stashed = read(&root, &["rev-parse", "--quiet", "--verify", AUTOSTASH]);
    let went = update(onward(&root)?.args(["-c", "core.hooksPath=/dev/null", verb, "--abort"]), None, 60, BACK_FAILED);
    if let (Err(_), Ok(id)) = (went, &stashed)
        && paused(&root).operation == Some(Operation::Merge)
    {
        let _ = update(command(&root)?.args(["update-ref", AUTOSTASH, id.trim()]), None, 10, BACK_FAILED);
    }
    went?;
    if paused(&root).operation.is_some() {
        return Err(BACK_FAILED);
    }
    forget(&root);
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
    /// A file settled before is in conflict again, as it was; one resolved
    /// by hand, with Git's markers.
    Undo,
}

impl Settle {
    pub(crate) fn read(word: &str) -> Option<Self> {
        Some(match word {
            "ours" => Self::Ours,
            "theirs" => Self::Theirs,
            "keep" => Self::Keep,
            "delete" => Self::Delete,
            "undo" => Self::Undo,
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
    sweep(&root, preview.settled.iter().map(|(file, _, _)| file.as_str()).chain(preview.kinds.iter().map(|(file, _)| file.as_str())).chain([path]));
    if how == Settle::Undo {
        return if preview.resolved.iter().any(|file| file == path) { reopen(&root, path) } else { unsettle(&preview, path) };
    }
    let kind = preview.kinds.iter().find(|(file, _)| file == path).map(|(_, kind)| *kind).ok_or("That file is not in conflict any more.")?;
    let there = fs::symlink_metadata(Path::new(&root).join(path)).is_ok();
    let fits = match how {
        Settle::Ours => kind.ours(),
        Settle::Theirs => kind.theirs(),
        Settle::Keep => there,
        Settle::Delete => true,
        Settle::Undo => false,
    };
    if !fits {
        return Err("That side has no text of the file. Keep it or delete it instead.");
    }
    // What is in the folder now comes back with Undo, hand edits too.
    remember(&root, path)?;
    let name = format!(":(literal){path}");
    let mut git = command(&root)?;
    match how {
        Settle::Undo => return Err(ON_FAILED),
        Settle::Ours | Settle::Theirs => {
            let side = if how == Settle::Ours { "--ours" } else { "--theirs" };
            git.args(["-c", "core.hooksPath=/dev/null", "checkout", side, "--", &name]);
            in_turn(&mut git, None, 30, ON_FAILED)?;
            git = command(&root)?;
            git.args(["-c", "core.hooksPath=/dev/null", "add", "--", &name]);
        }
        Settle::Keep => {
            git.args(["-c", "core.hooksPath=/dev/null", "add", "--", &name]);
        }
        Settle::Delete => {
            git.args(["-c", "core.hooksPath=/dev/null", "rm", "--force", "--quiet", "--", &name]);
        }
    }
    in_turn(&mut git, None, 30, ON_FAILED)?;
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
        Settle::Undo => String::new(),
    })
}

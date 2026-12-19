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
const BACK_FAILED: &str = "Git did not abort. Look at the folder in Terminal.";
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
        Ok(meta) if meta.is_file() => object(command(root).args(["hash-object", "-w", "--no-filters", "--", path]), None)?,
        Ok(meta) if meta.file_type().is_symlink() => {
            let target = fs::read_link(&file).map_err(|_| READ)?;
            format!("@{}", object(command(root).args(["hash-object", "-w", "--stdin"]), Some(target.as_os_str().as_encoded_bytes()))?)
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
    let mut child = command(root)
        .args(["cat-file", "blob", object])
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| NOT_WHOLE)?;
    let until = Instant::now() + Duration::from_secs(120);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(5)),
            Ok(Some(_)) => return Err(NOT_WHOLE),
            _ => {
                super::super::end(&mut child);
                return Err(NOT_WHOLE);
            }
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
        let target = capture(command(root).args(["cat-file", "blob", object]), None, Duration::from_secs(8), 4096, false, NOT_WHOLE)?;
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
        _ => there && read(root, &["diff", "--quiet", "--no-ext-diff", "--", &format!(":(literal){path}")]).is_ok(),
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
    if let Err(reason) = update(command(root).args(["-c", "core.hooksPath=/dev/null", "update-index", "--unresolve", "--", path]), None, 30, ON_FAILED) {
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
                    update(command(root).args(["-c", "core.hooksPath=/dev/null", "checkout", side, "--", &name]), None, 30, ON_FAILED)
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
            update(command(root).args(["-c", "core.hooksPath=/dev/null", "update-index", "--force-remove", "--", path]), None, 30, ON_FAILED)
        } else {
            update(command(root).args(["-c", "core.hooksPath=/dev/null", "add", "--", &name]), None, 30, ON_FAILED)
        };
        return Err(reason);
    }
    Ok(format!("Put {} back in conflict.", path.rsplit('/').next().unwrap_or(path)))
}

/// The note goes with the operation it was for.
fn forget(root: &str) {
    if let Some(place) = note(root) {
        let _ = fs::remove_file(place);
    }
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
    /// The files settled since Git stopped, which can be put back.
    pub settled: Vec<(String, Took, Kind)>,
    pub undoable: Vec<bool>,
    /// Going on runs the repository's hooks, as a commit does.
    pub hooks: bool,
    /// The commands a rebase still runs between its commits, as `git
    /// rebase --exec` or an edited list put them there.
    pub commands: Vec<String>,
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

/// The most commands of a rebase's list that are told, each cut short.
const COMMANDS: usize = 100;

/// The commands a paused rebase still runs between its commits, and its
/// list as a whole, so that a list changed after the question was shown
/// makes another key.
fn todo(root: &str) -> (Vec<String>, [u8; 32]) {
    let Some(list) = dir(root).and_then(|git| fs::read(git.join("rebase-merge/git-rebase-todo")).ok()) else { return (Vec::new(), [0; 32]) };
    let commands = String::from_utf8_lossy(&list)
        .lines()
        .filter_map(|line| {
            let (word, command) = line.trim_start().split_once([' ', '\t'])?;
            matches!(word, "exec" | "x").then(|| command.trim().chars().filter(|c| !c.is_control()).take(200).collect::<String>())
        })
        .filter(|command| !command.is_empty())
        .take(COMMANDS)
        .collect();
    (commands, crate::sys::sha256(&list))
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
    let (commands, todo) = if operation == Operation::Rebase { todo(root) } else { (Vec::new(), [0; 32]) };
    Ok(Resume {
        hooks: settings.hooks,
        commands,
        todo,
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
        // Git's "# Conflicts:" lines go, as an editor in Terminal would
        // have them go.
        Operation::Merge => git.args(["-c", "user.useConfigOnly=true", "commit", "--no-edit", "--no-status", "--cleanup=strip"]),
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
    let verb = preview.operation.word();
    update(onward(&root).args(["-c", "core.hooksPath=/dev/null", verb, "--abort"]), None, 60, BACK_FAILED)?;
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
    /// A file settled before is in conflict again, as it was.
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
    if how == Settle::Undo {
        return unsettle(&preview, path);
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
    let mut git = command(&root);
    match how {
        Settle::Undo => return Err(ON_FAILED),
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
        Settle::Undo => String::new(),
    })
}

//! What changed in a checkout as a person reads it: each path once, against
//! the last commit, whatever part of it is staged.
use super::*;
use super::transport::PICTURE_MOST;
use crate::sys::document;
use std::collections::BTreeMap;

pub(super) const BINARY: &str = "This file has no lines to show.";
pub(super) const PICTURE_LARGE: &str = "This picture is too large to show here.";

#[derive(Debug)]
pub(crate) struct Changed {
    pub file: File,
    pub staged: bool,
    pub unstaged: bool,
    /// How many lines were added and removed, where the file has lines.
    pub lines: Option<(usize, usize)>,
    /// Of a file staged in part, since 0.31: the lines of what is staged
    /// and of what is not, each apart.
    pub halves: Option<((usize, usize), (usize, usize))>,
}

#[derive(Debug, Default)]
pub(crate) struct Changes {
    /// In the order of their names, so that no row moves as it is staged.
    pub files: Vec<Changed>,
    pub added: usize,
    pub removed: usize,
    /// Whether every new file could be counted.
    pub complete: bool,
}

impl Changes {
    pub fn conflict(&self) -> bool {
        self.files.iter().any(|change| change.file.status == 'U')
    }
}

/// `head` is the last commit, or nothing before the first.
pub(crate) fn changes(root: &str, head: &str) -> Result<Changes> {
    let mut files = entries(root)?.1;
    let (mut added, mut removed, mut complete) = (0, 0, true);
    let mut budget = 32 << 20;
    for change in files.values_mut().filter(|change| change.file.status == '?') {
        let lines = untracked(root, &change.file.path, &mut budget);
        complete &= lines.is_some();
        change.lines = lines.flatten().map(|n| (n, 0));
        added += lines.flatten().unwrap_or(0);
    }
    if files.values().any(|change| change.file.status != '?') {
        // One diff against the working copy. Summing two diffs would
        // count the same line again if edited after staging.
        let empty;
        let from = if head.is_empty() {
            empty = git(Path::new(root), &["hash-object", "-t", "tree", "/dev/null"], None, FAILED)?;
            str::from_utf8(&empty).map_err(|_| FAILED)?.trim()
        } else {
            head
        };
        let args = ["diff", "--numstat", "-z", "--no-ext-diff", "--no-textconv", "--find-renames", "--ignore-submodules=all", from, "--"];
        let diff = git(Path::new(root), &args, None, FAILED)?;
        let sources: HashMap<_, _> =
            files.values().filter_map(|change| Some((change.file.from.clone()?, change.file.path.clone()))).collect();
        for (path, lines) in numbers(str::from_utf8(&diff).map_err(|_| UNSUPPORTED)?)? {
            added += lines.map_or(0, |(added, _)| added);
            removed += lines.map_or(0, |(_, removed)| removed);
            // Git can tell a rename in the index, and two files in an edited
            // working copy.
            let path = if files.contains_key(path) { path } else { sources.get(path).map_or(path, String::as_str) };
            if let Some(change) = files.get_mut(path) {
                change.lines = change.lines.zip(lines).map(|((a, b), (c, d))| (a + c, b + d));
            }
        }
    }
    // A file staged in part: each half's own lines, read only where one is.
    if files.values().any(|change| change.staged && change.unstaged && change.file.status != '?') {
        let numstat = |cached: bool| -> Result<HashMap<String, (usize, usize)>> {
            // Renames found as the file's own count finds them: a renamed
            // file's staged half is its change, never its whole text.
            let mut args = vec!["diff", "--numstat", "-z", "--no-ext-diff", "--no-textconv", "--find-renames", "--ignore-submodules=all"];
            if cached {
                args.push("--cached");
            }
            args.push("--");
            let diff = git(Path::new(root), &args, None, FAILED)?;
            Ok(numbers(str::from_utf8(&diff).map_err(|_| UNSUPPORTED)?)?.into_iter().filter_map(|(path, lines)| Some((path.to_owned(), lines?))).collect())
        };
        let (index, folder) = (numstat(true)?, numstat(false)?);
        for change in files.values_mut().filter(|change| change.staged && change.unstaged) {
            if let (Some(staged), Some(unstaged)) = (index.get(&change.file.path), folder.get(&change.file.path)) {
                change.halves = Some((*staged, *unstaged));
            }
        }
    }
    Ok(Changes { files: files.into_values().collect(), added, removed, complete })
}

/// How many lines came and went in the checkout at `root` since commit
/// `from`, committed or not, and in how many files, the new ones with them.
pub(crate) fn since(root: &str, from: &str) -> Result<(usize, usize, usize)> {
    if !history::oid(from) {
        return Err(FAILED);
    }
    let args = ["diff", "--numstat", "-z", "--no-ext-diff", "--no-textconv", "--find-renames", "--ignore-submodules=all", from, "--"];
    let diff = git(Path::new(root), &args, None, FAILED)?;
    let (mut added, mut removed, mut files) = (0, 0, 0);
    for (_, lines) in numbers(str::from_utf8(&diff).map_err(|_| UNSUPPORTED)?)? {
        let (more, less) = lines.unwrap_or_default();
        (added, removed, files) = (added + more, removed + less, files + 1);
    }
    let mut budget = 32 << 20;
    for change in entries(root)?.1.values().filter(|change| change.file.status == '?') {
        added += untracked(root, &change.file.path, &mut budget).flatten().unwrap_or(0);
        files += 1;
    }
    Ok((added, removed, files))
}

/// How many lines came and went, where a file has any.
type Lines = Option<(usize, usize)>;

/// The rows of `--numstat -z`: a file, a renamed one by its new name, and
/// its lines.
fn numbers(diff: &str) -> Result<Vec<(&str, Lines)>> {
    let mut rows = Vec::new();
    let mut fields = diff.split_terminator('\0');
    while let Some(row) = fields.next() {
        let mut parts = row.splitn(3, '\t');
        let mut count = || parts.next().ok_or(FAILED).map(|n| n.parse().ok());
        let lines = count()?.zip(count()?);
        let path = match parts.next().ok_or(FAILED)? {
            "" => fields.nth(1).ok_or(FAILED)?,
            path => path,
        };
        rows.push((path, lines));
    }
    Ok(rows)
}

fn entries(root: &str) -> Result<(String, BTreeMap<String, Changed>)> {
    let (branch, rows) = rows(&told(Path::new(root), FAILED)?)?;
    let mut files = BTreeMap::<String, Changed>::new();
    for row in rows {
        let status = match (row.index, row.disk) {
            _ if row.conflict() => 'U',
            (b'?', _) => '?',
            (b'A' | b'C', _) | (b' ', b'A' | b'C') => 'A',
            (_, b'D') | (b'D', _) => 'D',
            (b'R', _) | (b' ', b'R') => 'R',
            _ => 'M',
        };
        let unstaged = row.disk != b' ';
        let change = Changed {
            staged: !row.conflict() && !matches!(row.index, b' ' | b'?'),
            unstaged,
            lines: Some((0, 0)),
            halves: None,
            file: File { path: row.path.clone(), from: row.from.filter(|_| status == 'R'), staged: false, status },
        };
        // A file taken out of the index and still on disk comes twice.
        files
            .entry(row.path)
            .and_modify(|first| {
                first.file.status = 'M';
                first.unstaged |= unstaged;
            })
            .or_insert(change);
    }
    Ok((branch, files))
}

/// Each listed file with what of it is staged and what is not, its lines
/// not counted.
pub(super) fn staging(root: &str) -> Result<Vec<Changed>> {
    Ok(entries(root)?.1.into_values().collect())
}

pub(super) fn list(root: &str) -> Result<List> {
    let (branch, files) = entries(root)?;
    Ok(List { root: root.into(), branch, files: files.into_values().map(|change| change.file).collect() })
}

pub(super) fn patch(root: &str, file: &File, shape: u8) -> Result<Patch> {
    let at = Path::new(root);
    let patch = if file.status == 'U' && shape & (OURS | THEIRS) != 0 {
        side(at, file, shape)
    } else if file.status == '?' {
        // A new file is all its lines: hiding whitespace or showing the
        // whole of it changes nothing of that.
        super::patch(at, file)
    } else {
        let head = git(at, &["rev-parse", "--quiet", "--verify", "HEAD^{commit}"], None, FAILED)
            .or_else(|_| git(at, &["hash-object", "-t", "tree", "/dev/null"], None, FAILED))?;
        let mut args = PATCH.to_vec();
        super::shape(&mut args, shape);
        args.extend(["--find-renames", str::from_utf8(&head).map_err(|_| FAILED)?.trim(), "--"]);
        args.extend(file.from.as_deref());
        args.push(&file.path);
        let data = git(at, &args, None, FAILED)?;
        // Of a file in conflict the folder can hold what the last commit
        // does, as where the other side deleted it: it is not a change that
        // moved on.
        if data.is_empty() && file.status == 'U' {
            return Err(CONFLICT);
        }
        super::shaped(at, file, data, shape)
    };
    patch.map_err(|reason| if reason == UNSUPPORTED && file.status != 'U' { BINARY } else { reason })
}

/// One side of a file in conflict against the version both sides started
/// from: what the branch changed, or what comes in.
fn side(root: &Path, file: &File, shape: u8) -> Result<Patch> {
    if !valid_path(&file.path) {
        return Err(FAILED);
    }
    let stage = |n: u8| format!(":{n}:{}", file.path);
    let (base, theirs) = (stage(1), stage(if shape & THEIRS != 0 { 3 } else { 2 }));
    if git(root, &["rev-parse", "--quiet", "--verify", &base], None, FAILED).is_err() {
        return Err(NO_SIDE);
    }
    git(root, &["rev-parse", "--quiet", "--verify", &theirs], None, SIDE_GONE)?;
    let mut args = PATCH.to_vec();
    super::shape(&mut args, shape);
    args.extend([base.as_str(), theirs.as_str()]);
    let data = git(root, &args, None, FAILED)?;
    if data.is_empty() && shape & HIDE_SPACE == 0 {
        return Err(SIDE_SAME);
    }
    super::shaped(root, file, data, shape)
}

/// The lines of a new file, or that it has none. Nothing is told of one that
/// cannot be read. Never follow a link or read a pipe for them.
fn untracked(root: &str, name: &str, budget: &mut u64) -> Option<Option<usize>> {
    let path = Path::new(root).join(name);
    let dir = document::folder(path.parent()?).ok()?;
    let mut file = document::read(&dir, path.file_name()?.to_str()?).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > *budget {
        return None;
    }
    let mut read = 0;
    let mut lines = 0;
    let mut partial = false;
    let mut bytes = [0; 16384];
    while read < meta.len() {
        let n = (meta.len() - read).min(bytes.len() as u64) as usize;
        file.read_exact(&mut bytes[..n]).ok()?;
        *budget -= n as u64;
        if read == 0 && bytes[..n.min(8000)].contains(&0) {
            return Some(None);
        }
        read += n as u64;
        lines += bytes[..n].iter().filter(|&&b| b == b'\n').count();
        partial = bytes[n - 1] != b'\n';
    }
    Some(Some(lines + usize::from(partial)))
}

/// The bytes of `path` at `rev` (a commit or a tree), at most a picture's
/// most (0.31).
pub(super) fn blob(root: &Path, rev: &str, path: &str) -> Result<Vec<u8>> {
    if !valid_path(path) || !history::oid(rev) && rev != "HEAD" {
        return Err(FAILED);
    }
    let spec = format!("{rev}:{path}");
    let size = git(root, &["cat-file", "-s", &spec], None, FAILED)?;
    let size: usize = str::from_utf8(&size).map_err(|_| FAILED)?.trim().parse().map_err(|_| FAILED)?;
    if size > PICTURE_MOST {
        return Err(PICTURE_LARGE);
    }
    git(root, &["cat-file", "blob", &spec], None, FAILED)
}

/// A picture of what is not committed: as the last commit has it, or as
/// the folder has it now (0.31). Nothing where that side has no file. A
/// link or anything but a file is never followed.
pub(super) fn picture(root: &str, file: &File, after: bool) -> Result<Vec<u8>> {
    let at = Path::new(root);
    if !after {
        if matches!(file.status, 'A' | '?') {
            return Ok(Vec::new());
        }
        let path = file.from.as_deref().unwrap_or(&file.path);
        return match git(at, &["rev-parse", "--quiet", "--verify", "HEAD^{commit}"], None, FAILED) {
            Ok(head) => blob(at, str::from_utf8(&head).map_err(|_| FAILED)?.trim(), path),
            Err(_) => Ok(Vec::new()),
        };
    }
    if file.status == 'D' || !valid_path(&file.path) {
        return Ok(Vec::new());
    }
    let path = at.join(&file.path);
    let dir = document::folder(path.parent().ok_or(FAILED)?).map_err(|_| STALE)?;
    let mut opened = match document::read(&dir, path.file_name().and_then(|name| name.to_str()).ok_or(FAILED)?) {
        Ok(opened) => opened,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err(UNSUPPORTED),
    };
    let meta = opened.metadata().map_err(|_| FAILED)?;
    if !meta.is_file() {
        return Err(UNSUPPORTED);
    }
    if meta.len() > PICTURE_MOST as u64 {
        return Err(PICTURE_LARGE);
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    opened.read_to_end(&mut bytes).map_err(|_| FAILED)?;
    if bytes.len() > PICTURE_MOST {
        return Err(PICTURE_LARGE);
    }
    Ok(bytes)
}

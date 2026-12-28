//! Open files in a terminal's project. One operation, one connection. No path
//! supplied by the UI is ever joined to a local or remote working directory.
use crate::sys::{
    self,
    document::{self, Sibling},
};
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::unix::fs::{FileExt, MetadataExt};
use std::path::Path;

mod large;
mod manage;
mod protocol;
pub use large::{FIND_LONGEST, FIND_MOST, Found, Lines, MOST_SIZE, Mark, stopping};
pub use manage::{Act, Blame, Info, Kind, Lazy, PIECE, Piece, throw_away, wide};
pub use protocol::{Call, REQUEST_LIMIT, run, serve};
#[cfg(test)]
mod tests;

pub const MAX: usize = 512 << 10;
pub(super) const NAMES: usize = 8 << 20;
const COUNT: usize = 100_000;
pub type Key = [u8; 32];
pub type Result<T> = std::result::Result<T, Issue>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Issue {
    Changed,
    Unsupported,
    Large,
    ProjectSize,
    Access,
    Conflict,
    Unknown,
    Busy,
    Offline,
    Update,
    Protected,
    Mixed,
    /// Something of that name is there already: nothing was replaced.
    Exists,
    /// It is no longer there.
    Gone,
    /// It cannot go to a trash on that computer: nothing was deleted.
    NoTrash,
    /// A folder cannot go into itself.
    Inside,
    /// The folder has no Git.
    NotGit,
    /// Reading it took longer than is waited for.
    Slow,
}
impl Issue {
    /// Whether a line that is lost gives it, also in the middle of an answer.
    pub fn cut_off(self) -> bool {
        matches!(self, Self::Offline | Self::Update)
    }
    /// Every one, in the order of their numbers.
    pub const ALL: [Issue; 18] = [
        Self::Changed,
        Self::Unsupported,
        Self::Large,
        Self::ProjectSize,
        Self::Access,
        Self::Conflict,
        Self::Unknown,
        Self::Busy,
        Self::Offline,
        Self::Update,
        Self::Protected,
        Self::Mixed,
        Self::Exists,
        Self::Gone,
        Self::NoTrash,
        Self::Inside,
        Self::NotGit,
        Self::Slow,
    ];
    pub fn short(self) -> &'static str {
        match self {
            Self::Changed => "Project changed",
            Self::Unsupported => "Not a text file",
            Self::Large => "Over 512 KB",
            Self::ProjectSize => "Too many files",
            Self::Access => "Access unavailable",
            Self::Conflict => "Changed on disk",
            Self::Unknown => "Save unconfirmed",
            Self::Busy => "Project busy",
            Self::Offline => "Not connected",
            Self::Update => "Check host version",
            Self::Protected => "Can’t save safely",
            Self::Mixed => "Mixed line endings",
            Self::Exists => "Name taken",
            Self::Gone => "No longer there",
            Self::NoTrash => "No trash here",
            Self::Inside => "Not into itself",
            Self::NotGit => "No Git here",
            Self::Slow => "Took too long",
        }
    }
    /// Why a folder's files are not listed, where they would stand.
    pub fn unlisted(self) -> &'static str {
        match self {
            Self::ProjectSize => "There are too many files here to list",
            Self::Offline => "This computer is not connected",
            Self::Update => "This computer could not list its files: update Moonship there",
            Self::Busy => "This project is busy",
            Self::Slow => "Reading this folder took too long",
            Self::Changed => "This folder changed while it was read",
            _ => "This folder could not be read",
        }
    }
    pub fn message(self) -> &'static str {
        match self {
            Self::Changed => "The project or terminal changed. Refresh files to continue.",
            Self::Unsupported => {
                "Open a regular UTF-8 text file. Links and binary files are skipped."
            }
            Self::Large => "Choose a file up to 512 KB.",
            Self::ProjectSize => "Too many files to list. Check your project’s ignore rules.",
            Self::Access => "Couldn’t read this file or folder. Check access and refresh.",
            Self::Conflict => {
                "The file changed on disk. Your edits are here. Compare before saving."
            }
            Self::Unknown => "Save not confirmed. Check the file before trying again.",
            Self::Busy => "The project is busy. Try again in a moment.",
            Self::Offline => "This computer is not connected. Connect it and try again.",
            Self::Update => {
                "Couldn’t open files. Check the connection and the Moonship version on this computer."
            }
            Self::Protected => "Couldn’t safely replace this file. Your edits are here to copy.",
            Self::Mixed => {
                "This file mixes line endings. Copy the text or edit in your usual editor."
            }
            Self::Exists => "Something of that name is already there. Choose another name.",
            Self::Gone => "It is no longer there. The folder is shown as it is now.",
            Self::NoTrash => "It can’t go to the trash on that computer, so nothing was deleted.",
            Self::Inside => "A folder can’t go into itself.",
            Self::NotGit => "This folder has no Git history.",
            Self::Slow => "Reading it took too long. Try again.",
        }
    }
}
impl From<io::Error> for Issue {
    fn from(_: io::Error) -> Self {
        Self::Access
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    pub root: String,
    pub project: Key,
    pub git: bool,
    pub paths: Vec<String>,
    /// Folders listed when opened, and files Git ignores: told by a 0.29
    /// computer asked for the project whole.
    pub lazy: Vec<Lazy>,
    /// Whether what starts with a dot is listed.
    pub hidden: bool,
    /// A 0.29 computer told the project whole, and takes its other calls.
    pub whole: bool,
    /// How the project and its Git index were when it was listed: asked
    /// with it, a computer says only whether they are the same.
    pub stamp: Key,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub path: String,
    pub text: String,
    pub revision: Key,
    pub crlf: bool,
    pub editable: bool,
    /// When the file was made, in seconds since 1970 by its computer's
    /// clock: 0 where that is not told.
    pub created: u64,
}
impl Document {
    /// Whether a file of `size` bytes may still be as it was read here. The
    /// mark of three bytes that some begin with is in no text.
    pub fn may_be(&self, size: u64) -> bool {
        let lines = if self.crlf { self.text.matches('\n').count() } else { 0 };
        let read = (self.text.len() + lines) as u64;
        size == read || size == read + 3
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    List(Catalog),
    File(Document),
    /// What a folder holds, by name.
    Entries(Vec<(String, Kind)>),
    Info(Info),
    Piece(Piece),
    /// Where what was made, moved, copied or brought back now is.
    Made(String),
    /// Where in the Trash it went, or nothing where that is not known.
    Trashed(String),
    /// The file at the last commit, unless it was not there or no text.
    Base(Option<String>),
    Blame(Blame),
    /// Where the lines of a file too large to edit are.
    Lines(Lines),
    /// Where a word is in such a file.
    Found(Found),
    /// The project listed again is as it was.
    Unchanged,
}

fn name(path: &str) -> bool {
    super::valid_path(path)
        && !path.chars().any(|ch| {
            ch.is_control() || matches!(ch,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        && path.split('/').all(|part| {
            !part.starts_with('.')
                || matches!(
                    part,
                    ".github"
                        | ".gitignore"
                        | ".gitattributes"
                        | ".editorconfig"
                        | ".gitmodules"
                        | ".env.example"
                )
        })
}
fn valid_text(s: &str) -> bool {
    s.len() <= MAX
        && !s
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\t' | '\n'))
}
fn directory(path: &Path) -> Result<File> {
    document::folder(path).map_err(Into::into)
}
fn git_error(e: &'static str) -> Issue {
    match e {
        super::MANY | super::LARGE => Issue::ProjectSize,
        super::BUSY => Issue::Busy,
        _ => Issue::Access,
    }
}
fn project(folder: &Path) -> Result<(String, Key, bool)> {
    if let Ok(root) = super::repository(folder) {
        let path = Path::new(&root);
        if !folder.starts_with(path) || root.chars().any(char::is_control) {
            return Err(Issue::Access);
        }
        let mut key = super::tools::Project::at(path)
            .map_err(git_error)?
            .0
            .to_vec();
        // Normal commits don't invalidate open files. Changing checkout does.
        // A rebase goes from commit to commit with no branch checked out: it
        // is on the branch it moves all through.
        let branch = super::git(
            path,
            &["symbolic-ref", "--quiet", "HEAD"],
            None,
            super::FAILED,
        )
        .or_else(|_| super::ship::rebasing(&root).map(|branch| format!("{branch}\n").into_bytes()).ok_or(super::FAILED))
        .or_else(|_| {
            super::git(
                path,
                &["rev-parse", "--verify", "HEAD"],
                None,
                super::FAILED,
            )
        })
        .map_err(git_error)?;
        key.extend_from_slice(&branch);
        return Ok((root, sys::sha256(&key), true));
    }
    // A broken repository mustn't turn an ignored file into a candidate.
    for p in folder.ancestors() {
        if p.file_name()
            .is_some_and(|c| c.eq_ignore_ascii_case(".git"))
            || !matches!(fs::symlink_metadata(p.join(".git")),Err(ref e) if e.kind()==io::ErrorKind::NotFound)
        {
            return Err(Issue::Access);
        }
    }
    let path = folder.to_str().ok_or(Issue::Access)?;
    if path.chars().any(char::is_control) {
        return Err(Issue::Access);
    }
    let m = directory(folder)?.metadata()?;
    let key = sys::sha256(format!("{}-{}-{}", m.dev(), m.ino(), path).as_bytes());
    Ok((path.to_owned(), key, false))
}
fn catalog(folder: &Path) -> Result<Catalog> {
    let (root, project, git) = project(folder)?;
    let mut paths = vec![];
    // Of a whole home what Git follows, and else the files at its top, as
    // where it is no repository.
    let home = git && super::whole_home(Path::new(&root));
    if git {
        let others: &[&str] = if home { &[] } else { &["--others", "--exclude-standard"] };
        let raw = super::git(Path::new(&root), &[&["ls-files", "-z", "--cached", "--deduplicate"][..], others].concat(), None, super::FAILED)
            .map_err(git_error)?;
        for path in raw
            .split(|b| *b == 0)
            .filter_map(|v| std::str::from_utf8(v).ok())
            .filter(|p| name(p))
        {
            if paths.len() >= COUNT {
                return Err(Issue::ProjectSize);
            }
            paths.push(path.to_owned());
        }
    }
    if !git || home {
        let mut total = 0;
        for entry in fs::read_dir(&root)? {
            let entry = entry?;
            if let Ok(path) = entry.file_name().into_string()
                && !path.starts_with('.')
                && name(&path)
                && entry.file_type()?.is_file()
            {
                total += path.len() + 1;
                if paths.len() >= COUNT || total > NAMES {
                    return Err(Issue::ProjectSize);
                }
                paths.push(path);
            }
        }
    }
    paths.sort_unstable();
    paths.dedup();
    Ok(Catalog {
        root,
        project,
        git,
        paths,
        ..Catalog::default()
    })
}
/// The files of a project, for a name after "@" to be completed from: at a
/// commit, as Git has them there, or in the folder as they are now.
pub(crate) fn listed(folder: &Path, commit: Option<&str>) -> Result<Vec<String>> {
    let Some(commit) = commit else { return catalog(folder).map(|c| c.paths) };
    let (root, _, git) = project(folder)?;
    if !git || !super::history::oid(commit) {
        return Err(Issue::Access);
    }
    let raw = super::git(Path::new(&root), &["ls-tree", "-r", "-z", "--name-only", "--full-tree", commit], None, super::FAILED).map_err(git_error)?;
    let mut paths = vec![];
    for path in raw.split(|b| *b == 0).filter_map(|v| std::str::from_utf8(v).ok()).filter(|p| name(p)) {
        if paths.len() >= COUNT {
            return Err(Issue::ProjectSize);
        }
        paths.push(path.to_owned());
    }
    paths.sort_unstable();
    Ok(paths)
}

/// The top folder of the repository `folder` is in.
pub(crate) fn top(folder: &Path) -> Option<String> {
    super::repository(folder).ok()
}
/// Every file of the repository at `root`, each with a NUL after it, for a
/// name to be looked for in it: of far larger ones than Files lists, as none of
/// it goes to a window. Of a whole home what Git follows alone.
pub(crate) fn names(root: &Path) -> Result<Vec<u8>> {
    let others: &[&str] = if super::whole_home(root) { &[] } else { &["--others", "--exclude-standard"] };
    let mut git = super::git_command(root).map_err(git_error)?;
    git.args([&["ls-files", "-z", "--cached", "--deduplicate"][..], others].concat());
    super::capture(&mut git, None, std::time::Duration::from_secs(15), 64 << 20, false, super::FAILED).map_err(git_error)
}

fn same(a: &File, b: &File) -> bool {
    a.metadata()
        .and_then(|m| {
            b.metadata()
                .map(|n| m.dev() == n.dev() && m.ino() == n.ino())
        })
        .unwrap_or(false)
}
struct Entry {
    parent: File,
    file: File,
    doc: Document,
    bom: bool,
}
fn inspect(file: &File, key: Key, path: &str) -> Result<(Document, bool)> {
    let meta = file.metadata()?;
    if !meta.is_file() || meta.nlink() != 1 {
        return Err(Issue::Unsupported);
    }
    if meta.len() > MAX as u64 {
        return Err(Issue::Large);
    }
    let mut raw = vec![0; meta.len() as usize];
    file.read_exact_at(&mut raw, 0)
        .map_err(|_| Issue::Conflict)?;
    let attr = |m: &fs::Metadata| {
        [
            m.dev(),
            m.ino(),
            m.len(),
            m.mtime() as u64,
            m.mtime_nsec() as u64,
            m.mode() as u64,
            m.uid() as u64,
            m.gid() as u64,
            m.nlink(),
        ]
    };
    let check = file.metadata()?;
    if attr(&meta) != attr(&check) {
        return Err(Issue::Conflict);
    }
    let mut bytes = key.to_vec();
    bytes.extend_from_slice(path.as_bytes());
    bytes.push(0);
    for v in attr(&meta) {
        bytes.extend_from_slice(&v.to_le_bytes())
    }
    bytes.extend_from_slice(&raw);
    let revision = sys::sha256(&bytes);
    let content = std::str::from_utf8(&raw).map_err(|_| Issue::Unsupported)?;
    let bom = content.starts_with('\u{feff}');
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let crlf = content.contains("\r\n");
    if crlf && content.split("\r\n").any(|l| l.contains('\n')) {
        return Err(Issue::Mixed);
    }
    let text = content.replace("\r\n", "\n");
    if !valid_text(&text) {
        return Err(Issue::Unsupported);
    }
    let editable = meta.uid() == sys::uid() && meta.mode() & 0o7200 == 0o200;
    let created = meta.created().ok().and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    Ok((
        Document {
            path: path.to_owned(),
            text,
            revision,
            crlf,
            editable,
            created,
        },
        bom,
    ))
}

impl Catalog {
    fn open(&self, path: &str) -> Result<Entry> {
        if !name(path)
            || self
                .paths
                .binary_search_by(|p| p.as_str().cmp(path))
                .is_err()
        {
            return Err(Issue::Changed);
        }
        let mut parent = directory(Path::new(&self.root))?;
        let mut parts = path.split('/');
        let base = parts.next_back().ok_or(Issue::Changed)?;
        for part in parts {
            parent = document::directory(&parent, part).map_err(|_| Issue::Unsupported)?;
        }
        let file = document::read(&parent, base).map_err(|_| Issue::Unsupported)?;
        let (doc, bom) = inspect(&file, self.project, path)?;
        Ok(Entry {
            parent,
            file,
            doc,
            bom,
        })
    }
}

impl Entry {
    /// Saves `text` over the file, if it is still as it was read. A `wide`
    /// one was opened by a 0.29 call: it need not be in the catalog.
    fn save(&self, folder: &Path, project_id: Key, expected: Key, text: &str, wide: bool) -> Result<Document> {
        if expected != self.doc.revision {
            return Err(Issue::Conflict);
        }
        if !self.doc.editable {
            return Err(Issue::Protected);
        }
        if !valid_text(text) {
            return Err(if text.len() > MAX {
                Issue::Large
            } else {
                Issue::Unsupported
            });
        }
        if text == self.doc.text {
            return Ok(self.doc.clone());
        }
        if !sys::try_lock(&self.file)? {
            return Err(Issue::Busy);
        }
        let mut data = Vec::with_capacity(text.len());
        if self.bom {
            data.extend_from_slice(b"\xef\xbb\xbf")
        }
        if self.doc.crlf {
            data.extend_from_slice(text.replace("\n", "\r\n").as_bytes())
        } else {
            data.extend_from_slice(text.as_bytes())
        }
        if data.len() > MAX {
            return Err(Issue::Large);
        }
        let mut tmp = Sibling::new(&self.parent).map_err(|_| Issue::Protected)?;
        tmp.file().write_all(&data).map_err(|_| Issue::Protected)?;
        tmp.prepare(&self.file).map_err(|_| Issue::Protected)?;
        let path = &self.doc.path;
        let base = path.rsplit('/').next().unwrap();
        let staged = inspect(tmp.file(), project_id, path)?.0;
        if staged.text != text || !tmp.matches(tmp.file()) {
            return Err(Issue::Protected);
        }
        let original = if wide {
            let (root, key, _) = project(folder)?;
            if key != project_id {
                return Err(Issue::Changed);
            }
            let mut parent = directory(Path::new(&root))?;
            let mut parts = path.split('/');
            let name = parts.next_back().ok_or(Issue::Changed)?;
            for part in parts {
                parent = document::directory(&parent, part).map_err(|_| Issue::Conflict)?;
            }
            let file = document::read(&parent, name).map_err(|_| Issue::Conflict)?;
            let (doc, bom) = inspect(&file, key, path).map_err(|_| Issue::Conflict)?;
            Entry { parent, file, doc, bom }
        } else {
            let current = catalog(folder)?;
            if current.project != project_id {
                return Err(Issue::Changed);
            }
            current.open(path).map_err(|_| Issue::Conflict)?
        };
        if !same(&original.parent, &self.parent) || original.doc.revision != expected {
            return Err(Issue::Conflict);
        }
        tmp.swap(base).map_err(|_| Issue::Protected)?;
        // Check the displaced file after the atomic operation as well. Restore
        // the other writer's version only if our replacement is still in place.
        let ours = || {
            document::read(&self.parent, base).is_ok_and(|v| same(&v, tmp.file()))
                && inspect(tmp.file(), project_id, path)
                    .is_ok_and(|(d, _)| d.revision == staged.revision)
        };
        if !tmp.matches(&self.file)
            || !inspect(&self.file, project_id, path).is_ok_and(|(d, _)| d.revision == expected)
        {
            if !ours() {
                return Err(Issue::Unknown);
            }
            tmp.swap(base).map_err(|_| Issue::Unknown)?;
            return Err(Issue::Conflict);
        }
        if !ours() {
            return Err(Issue::Unknown);
        }
        tmp.discard(&self.file).map_err(|_| Issue::Unknown)?;
        if project(folder).is_ok_and(|(_, key, _)| key == project_id) {
            Ok(staged)
        } else {
            Err(Issue::Unknown)
        }
    }
}

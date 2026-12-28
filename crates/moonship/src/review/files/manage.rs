//! What the Files panel does with a project's files beyond reading and
//! saving one in the catalog (since 0.29): list the project whole (empty
//! folders, what Git ignores, hidden files on a switch), list a folder Git
//! does not, look at an item, read a file in pieces, make, rename, move and
//! duplicate, move to the trash and bring back, and ask Git what a file was
//! at the last commit and who wrote a line.
//!
//! Every path is relative to the project's root, which the Terminal's folder
//! names, and is opened a component at a time, never through a link; `.git`
//! is never a component. Nothing that is there is ever replaced: a new name
//! that is taken is an error, and a rename to it does nothing.
//!
//! An older Core does not know these calls (tag 3): it closes the stream,
//! and the window takes that as a computer to update, doing what 0.28 did.
use super::*;
use crate::wire::{Reader, Writer};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;
/// The trash of the computer, or a lab's: what a lab puts in the trash
/// never goes to the trash of whoever runs it.
#[cfg(not(test))]
mod trash {
    use super::bin::{Bin, bin};
    use std::path::{Path, PathBuf};
    fn here() -> Bin {
        let control = std::env::args_os().any(|arg| arg == "--control");
        bin(std::env::var_os("MOONSHIP_TRASH"), control, cfg!(debug_assertions), crate::sys::uid())
    }
    pub fn trash(path: &Path) -> Result<Option<PathBuf>, String> {
        let place = match here() {
            Bin::Real => return desktop::trash::trash(path),
            Bin::None => return Err("no trash for this item here".into()),
            Bin::Lab(place) => place,
        };
        let name = path.file_name().and_then(|n| n.to_str()).ok_or("no name")?;
        let folder = std::fs::File::open(&place).map_err(|e| e.to_string())?;
        for n in 1..1000 {
            let base = if n == 1 { name.to_owned() } else { format!("{name} {n}") };
            // Moved only where nothing has the name; else the next number.
            match crate::sys::document::bring(path, &folder, &base) {
                Ok(()) => return Ok(Some(place.join(base))),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
        Err("full".into())
    }
    pub fn trashed(item: &Path) -> bool {
        match here() {
            Bin::Lab(place) => item.parent() == Some(place.as_path()),
            Bin::Real => desktop::trash::trashed(item),
            Bin::None => false,
        }
    }
    pub fn forget(item: &Path) {
        if here() == Bin::Real {
            desktop::trash::forget(item);
        }
    }
}

/// Which trash an item goes to in this process. `MOONSHIP_TRASH`, a lab's
/// folder, is read only by a development build or under `--control`, and
/// there it is that folder or no trash at all: a development build, or one
/// under `--control`, started without it (a Bridge over ssh, say) has no
/// trash, so that nothing a lab forgets sends its files to the person's.
pub(super) mod bin {
    use std::ffi::OsString;
    use std::os::unix::fs::MetadataExt;
    use std::path::PathBuf;
    #[derive(Debug, PartialEq, Eq)]
    pub enum Bin {
        /// The person's own.
        Real,
        Lab(PathBuf),
        /// None: nothing moves.
        None,
    }
    pub fn bin(variable: Option<OsString>, control: bool, development: bool, uid: u32) -> Bin {
        if !control && !development {
            return Bin::Real;
        }
        match variable.map(PathBuf::from) {
            Some(place) if place.is_absolute() && std::fs::symlink_metadata(&place).is_ok_and(|m| m.is_dir() && m.uid() == uid) => Bin::Lab(place),
            _ => Bin::None,
        }
    }
}

/// The tests' own trash, in their folder: a test never puts anything into
/// the trash of the person who runs it.
#[cfg(test)]
pub(super) mod trash {
    use std::path::{Path, PathBuf};
    thread_local! {
        pub static PLACE: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
    }
    pub fn trash(path: &Path) -> Result<Option<PathBuf>, String> {
        let place = PLACE.with(|p| p.borrow().clone()).ok_or("no trash")?;
        let to = place.join(path.file_name().ok_or("no name")?);
        std::fs::rename(path, &to).map_err(|e| e.to_string())?;
        Ok(Some(to))
    }
    pub fn trashed(item: &Path) -> bool {
        PLACE.with(|p| p.borrow().as_deref() == item.parent())
    }
    pub fn forget(_: &Path) {}
}

/// Moves a file or a folder that is no project's to the Trash of this
/// computer: an error means it did not move.
pub fn throw_away(path: &Path) -> std::result::Result<(), String> {
    trash::trash(path).map(drop)
}

/// The largest piece of a file read at once.
pub const PIECE: usize = 4 << 20;
/// The most entries of a folder, or of what Git ignores, listed.
const ENTRIES: usize = 20_000;
/// The most a folder that is duplicated may hold.
const COPY_ITEMS: usize = 20_000;
const COPY_BYTES: u64 = 4 << 30;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    /// The project whole: its files, empty folders and what Git ignores;
    /// with `hidden`, also what starts with a dot. With `known`, the stamp
    /// of a list the window has: the same, nothing more is sent.
    List { hidden: bool, known: Option<Key> },
    /// What is in a folder the list does not go into.
    Folder { path: String, hidden: bool },
    Open { path: String },
    Save { path: String, revision: Key, text: String },
    Look { path: String },
    Read { path: String, from: u64, most: u32 },
    Make { path: String, folder: bool },
    Move { from: String, to: String },
    Duplicate { path: String },
    Trash { path: String },
    /// Brings an item back from where the trash put it.
    Restore { from: String, to: String },
    /// The file as the last commit has it.
    Base { path: String },
    /// Who wrote line `line` (from 1); of `text` where it is not saved.
    Blame { path: String, line: u32, text: Option<String> },
    /// Where the lines of a file too large to edit are, counted from a
    /// mark told before: its start, or the last mark of a file that grew.
    Lines { path: String, from: super::Mark },
    /// Where `query` is in such a file from byte `from`, `most` at most.
    Find { path: String, query: String, from: u64, most: u32 },
}

/// What an item is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    /// Nothing is there.
    #[default]
    None,
    File,
    Folder,
    Link,
    Other,
}

impl Kind {
    fn of(t: fs::FileType) -> Kind {
        if t.is_symlink() {
            Kind::Link
        } else if t.is_dir() {
            Kind::Folder
        } else if t.is_file() {
            Kind::File
        } else {
            Kind::Other
        }
    }
    fn number(self) -> u32 {
        self as u32
    }
    fn from(n: u32) -> Option<Kind> {
        [Kind::None, Kind::File, Kind::Folder, Kind::Link, Kind::Other].into_iter().find(|k| *k as u32 == n)
    }
}

/// An item as it is now: what it is, how large, when it last changed, and
/// a stamp that changes with each write.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Info {
    pub kind: Kind,
    pub size: u64,
    pub modified: u64,
    pub stamp: Key,
    /// Which file it is, whatever its size and time: its device and inode
    /// (0: not told), so that a file that only grew is told from another.
    pub file: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub info: Info,
    pub from: u64,
    pub data: Vec<u8>,
}

/// Who wrote a line. No commit: it is not committed yet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Blame {
    pub commit: String,
    pub author: String,
    pub mail: String,
    pub time: u64,
    pub summary: String,
}

/// An item of the list that is not one of its files: a folder whose
/// contents are listed when it is opened, or a file Git ignores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lazy {
    pub path: String,
    pub folder: bool,
    pub ignored: bool,
}

/// A path the 0.29 calls take: any in the project but `.git`'s.
pub fn wide(path: &str) -> bool {
    super::super::valid_path(path)
        && !path.chars().any(|ch| ch.is_control() || matches!(ch, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        && path.split('/').all(|part| !part.eq_ignore_ascii_case(".git"))
}

impl Act {
    fn number(&self) -> u32 {
        match self {
            Act::List { .. } => 0,
            Act::Folder { .. } => 1,
            Act::Open { .. } => 2,
            Act::Save { .. } => 3,
            Act::Look { .. } => 4,
            Act::Read { .. } => 5,
            Act::Make { .. } => 6,
            Act::Move { .. } => 7,
            Act::Duplicate { .. } => 8,
            Act::Trash { .. } => 9,
            Act::Restore { .. } => 10,
            Act::Base { .. } => 11,
            Act::Blame { .. } => 12,
            Act::Lines { .. } => 13,
            Act::Find { .. } => 14,
        }
    }

    /// Whether it changes what is on the disk: a lost answer is then never
    /// a reason to do it again.
    pub fn changes(&self) -> bool {
        matches!(self, Act::Save { .. } | Act::Make { .. } | Act::Move { .. } | Act::Duplicate { .. } | Act::Trash { .. } | Act::Restore { .. })
    }

    /// Whether it is a read that goes on by itself, not one a person waits
    /// for.
    pub fn background(&self) -> bool {
        matches!(self, Act::List { .. } | Act::Folder { .. } | Act::Look { .. } | Act::Read { .. } | Act::Base { .. } | Act::Blame { .. } | Act::Lines { .. } | Act::Find { .. })
    }

    /// The most an answer to it can be.
    pub fn most(&self) -> usize {
        match self {
            Act::List { .. } => 2 * NAMES + 8 * COUNT + 8192,
            Act::Folder { .. } => 8 << 20,
            Act::Read { .. } => PIECE + 8192,
            Act::Lines { .. } => 1 << 20,
            Act::Find { .. } => super::FIND_MOST as usize * 8 + 8192,
            Act::Open { .. } | Act::Save { .. } | Act::Base { .. } => REQUEST_LIMIT,
            _ => 64 << 10,
        }
    }

    pub(super) fn write(&self, w: &mut Writer) {
        w.u32(self.number());
        match self {
            Act::List { hidden, known } => {
                w.u32(u32::from(*hidden)).u32(u32::from(known.is_some())).bytes(known.as_ref().map_or(&[][..], |k| &k[..]));
            }
            Act::Folder { path, hidden } => {
                w.str(path).u32(u32::from(*hidden));
            }
            Act::Open { path } | Act::Look { path } | Act::Duplicate { path } | Act::Trash { path } | Act::Base { path } => {
                w.str(path);
            }
            Act::Lines { path, from } => {
                w.str(path).u64(from.at).u64(from.line).u32(u32::from(from.start));
            }
            Act::Find { path, query, from, most } => {
                w.str(path).str(query).u64(*from).u32(*most);
            }
            Act::Save { path, revision, text } => {
                w.str(path).bytes(revision).str(text);
            }
            Act::Read { path, from, most } => {
                w.str(path).u64(*from).u32(*most);
            }
            Act::Make { path, folder } => {
                w.str(path).u32(u32::from(*folder));
            }
            Act::Move { from, to } | Act::Restore { from, to } => {
                w.str(from).str(to);
            }
            Act::Blame { path, line, text } => {
                w.str(path).u32(*line).u32(u32::from(text.is_some())).str(text.as_deref().unwrap_or(""));
            }
        }
    }

    pub(super) fn read(r: &mut Reader<'_>) -> Option<Act> {
        let path = |r: &mut Reader<'_>| r.str().filter(|p| wide(p));
        let flag = |r: &mut Reader<'_>| match r.u32()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        };
        Some(match r.u32()? {
            0 => {
                let hidden = flag(r)?;
                let some = flag(r)?;
                let known = r.bytes()?;
                Act::List { hidden, known: if some { Some(known.try_into().ok()?) } else { None } }
            }
            1 => Act::Folder { path: path(r)?, hidden: flag(r)? },
            2 => Act::Open { path: path(r)? },
            3 => Act::Save { path: path(r)?, revision: r.bytes()?.try_into().ok()?, text: r.str().filter(|t| valid_text(t))? },
            4 => Act::Look { path: path(r)? },
            5 => Act::Read { path: path(r)?, from: r.u64()?, most: r.u32().filter(|&n| n as usize <= PIECE)? },
            6 => Act::Make { path: path(r)?, folder: flag(r)? },
            7 => Act::Move { from: path(r)?, to: path(r)? },
            8 => Act::Duplicate { path: path(r)? },
            9 => Act::Trash { path: path(r)? },
            10 => Act::Restore {
                from: r.str().filter(|p| p.starts_with('/') && p.len() <= 4096 && !p.chars().any(char::is_control) && super::super::valid_path(&p[1..]))?,
                to: path(r)?,
            },
            11 => Act::Base { path: path(r)? },
            12 => {
                let (path, line, some) = (path(r)?, r.u32()?, flag(r)?);
                let text = r.str().filter(|t| valid_text(t))?;
                Act::Blame { path, line, text: some.then_some(text) }
            }
            13 => Act::Lines { path: path(r)?, from: super::Mark { at: r.u64()?, line: r.u64()?, start: flag(r)? } },
            14 => Act::Find {
                path: path(r)?,
                query: r.str().filter(|q| !q.is_empty() && q.len() <= super::FIND_LONGEST)?,
                from: r.u64()?,
                most: r.u32().filter(|n| (1..=super::FIND_MOST).contains(n))?,
            },
            _ => return None,
        })
    }
}

impl Info {
    fn write(&self, w: &mut Writer) {
        w.u32(self.kind.number()).u64(self.size).u64(self.modified).bytes(&self.stamp).u64(self.file);
    }
    fn read(r: &mut Reader<'_>) -> Option<Info> {
        Some(Info { kind: Kind::from(r.u32()?)?, size: r.u64()?, modified: r.u64()?, stamp: r.bytes()?.try_into().ok()?, file: r.u64()? })
    }
    pub(super) fn of(meta: &fs::Metadata) -> Info {
        let mut bytes = Vec::with_capacity(64);
        for v in [meta.dev(), meta.ino(), meta.len(), meta.mtime() as u64, meta.mtime_nsec() as u64, u64::from(meta.mode()), meta.nlink()] {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        let which = sys::sha256(&[meta.dev().to_le_bytes(), meta.ino().to_le_bytes()].concat());
        let file = u64::from_le_bytes(which[..8].try_into().unwrap_or_default()) | 1;
        Info { kind: Kind::of(meta.file_type()), size: meta.len(), modified: meta.mtime().max(0) as u64, stamp: sys::sha256(&bytes), file }
    }
}

/// The answers of the 0.29 calls, after the tags of before.
pub(super) fn encode(answer: &Answer, w: &mut Writer) {
    match answer {
        Answer::List(l) => {
            w.tag(3).str(&l.root).bytes(&l.project).u32(u32::from(l.git)).strs(&l.paths).u32(u32::from(l.hidden)).u32(l.lazy.len() as u32);
            for lazy in &l.lazy {
                w.str(&lazy.path).u32(u32::from(lazy.folder) | u32::from(lazy.ignored) << 1);
            }
            w.bytes(&l.stamp);
        }
        Answer::Entries(list) => {
            w.tag(4).u32(list.len() as u32);
            for (name, kind) in list {
                w.str(name).u32(kind.number());
            }
        }
        Answer::Info(info) => info.write(w.tag(5)),
        Answer::Piece(piece) => {
            piece.info.write(w.tag(6));
            w.u64(piece.from).bytes(&piece.data);
        }
        Answer::Made(path) => {
            w.tag(7).str(path);
        }
        Answer::Trashed(place) => {
            w.tag(8).str(place);
        }
        Answer::Base(text) => {
            w.tag(9).u32(u32::from(text.is_some())).str(text.as_deref().unwrap_or(""));
        }
        Answer::Blame(b) => {
            w.tag(10).str(&b.commit).str(&b.author).str(&b.mail).u64(b.time).str(&b.summary);
        }
        Answer::Lines(lines) => {
            lines.info.write(w.tag(11));
            lines.write(w);
        }
        Answer::Found(found) => {
            found.info.write(w.tag(12));
            found.write(w);
        }
        Answer::Unchanged => {
            w.tag(13);
        }
        Answer::File(d) => {
            w.tag(2).str(&d.path).bytes(&d.revision).u32(d.editable as u32 | (d.crlf as u32) << 1).str(&d.text).u64(d.created);
        }
    }
}

/// An answer to `act`, if it is one: a 0.29 Core's.
pub(super) fn decode(tag: u8, r: &mut Reader<'_>, act: &Act) -> Option<Answer> {
    Some(match (tag, act) {
        (13, Act::List { known: Some(_), .. }) => Answer::Unchanged,
        (3, Act::List { hidden, .. }) => {
            let (root, project, git) = (r.str()?, r.bytes()?.try_into().ok()?, r.u32()? == 1);
            if root.len() > 4096 || !root.starts_with('/') || root.chars().any(char::is_control) {
                return None;
            }
            let paths = r.strs()?;
            let told_hidden = r.u32()? == 1;
            let count = r.u32()? as usize;
            if paths.len() > COUNT || count > COUNT || told_hidden != *hidden {
                return None;
            }
            let mut total = 0;
            for p in &paths {
                total += p.len() + 1;
                if !wide(p) || total > NAMES || !hidden && !name(p) {
                    return None;
                }
            }
            if paths.windows(2).any(|w| w[0] >= w[1]) {
                return None;
            }
            let mut lazy = Vec::with_capacity(count.min(r.0.len() / 8));
            for _ in 0..count {
                let (path, flags) = (r.str()?, r.u32()?);
                total += path.len() + 1;
                if !wide(&path) || flags > 3 || total > 2 * NAMES {
                    return None;
                }
                lazy.push(Lazy { path, folder: flags & 1 != 0, ignored: flags & 2 != 0 });
            }
            let stamp = r.bytes()?.try_into().ok()?;
            Answer::List(Catalog { root, project, git, paths, lazy, hidden: *hidden, whole: true, stamp })
        }
        (4, Act::Folder { .. }) => {
            let count = r.u32()? as usize;
            if count > ENTRIES || count > r.0.len() / 8 {
                return None;
            }
            let mut list = Vec::with_capacity(count);
            for _ in 0..count {
                let (name, kind) = (r.str()?, Kind::from(r.u32()?)?);
                if name.is_empty() || name.contains('/') || !wide(&name) {
                    return None;
                }
                list.push((name, kind));
            }
            Answer::Entries(list)
        }
        (5, Act::Look { .. }) => Answer::Info(Info::read(r)?),
        (6, Act::Read { from, most, .. }) => {
            let info = Info::read(r)?;
            let at = r.u64()?;
            let data = r.bytes()?.to_vec();
            if at != *from || data.len() > *most as usize {
                return None;
            }
            Answer::Piece(Piece { info, from: at, data })
        }
        (7, Act::Make { .. } | Act::Move { .. } | Act::Duplicate { .. } | Act::Restore { .. }) => {
            Answer::Made(r.str().filter(|p| wide(p))?)
        }
        (8, Act::Trash { .. }) => Answer::Trashed(r.str().filter(|p| p.is_empty() || p.starts_with('/') && p.len() <= 4096)?),
        (9, Act::Base { .. }) => {
            let some = r.u32()? == 1;
            let text = r.str().filter(|t| valid_text(t))?;
            Answer::Base(some.then_some(text))
        }
        (11, Act::Lines { from, .. }) => {
            let info = Info::read(r)?;
            Answer::Lines(Lines::read(r, info, *from)?)
        }
        (12, Act::Find { from, most, .. }) => {
            let info = Info::read(r)?;
            Answer::Found(Found::read(r, info, *from, *most)?)
        }
        (10, Act::Blame { .. }) => Answer::Blame(Blame { commit: r.str()?, author: r.str()?, mail: r.str()?, time: r.u64()?, summary: r.str()? }),
        (2, Act::Open { path } | Act::Save { path, .. }) => {
            let (got, revision, flags, text, created) = (r.str()?, r.bytes()?.try_into().ok()?, r.u32()?, r.str()?, r.u64()?);
            if got != *path || flags > 3 || !valid_text(&text) || matches!(act, Act::Save { text: sent, .. } if *sent != text) {
                return None;
            }
            Answer::File(Document { path: got, text, revision, editable: flags & 1 != 0, crlf: flags & 2 != 0, created })
        }
        _ => return None,
    })
}

/// The project whole, as the tree shows it.
/// What the tree shows of a listing, and nothing else: a listing whose
/// stamp is the one a window has shows the same rows, so that it is told
/// it is as it was only where it is.
fn listing_stamp(catalog: &Catalog) -> Key {
    let mut bytes = catalog.project.to_vec();
    bytes.extend_from_slice(catalog.root.as_bytes());
    bytes.extend_from_slice(&[0, u8::from(catalog.git), u8::from(catalog.hidden)]);
    for path in &catalog.paths {
        bytes.extend_from_slice(path.as_bytes());
        bytes.push(0);
    }
    bytes.push(1);
    for lazy in &catalog.lazy {
        bytes.extend_from_slice(lazy.path.as_bytes());
        bytes.extend_from_slice(&[0, u8::from(lazy.folder), u8::from(lazy.ignored)]);
    }
    sys::sha256(&bytes)
}

pub(super) fn whole(root: String, project: Key, git: bool, hidden: bool) -> Result<Catalog> {
    let keep = |p: &str| if hidden { wide(p) } else { name(p) };
    let mut paths = vec![];
    let mut lazy = vec![];
    // A whole home is listed as one that is no repository: its own names,
    // and what is in a folder once it is opened.
    if git && !super::super::whole_home(Path::new(&root)) {
        let list = |args: &[&str]| -> Result<Vec<String>> {
            let raw = super::super::git(Path::new(&root), args, None, super::super::FAILED).map_err(git_error)?;
            Ok(raw.split(|b| *b == 0).filter_map(|v| std::str::from_utf8(v).ok()).filter(|p| !p.is_empty()).map(str::to_owned).collect())
        };
        for path in list(&["ls-files", "-z", "--cached", "--others", "--exclude-standard", "--deduplicate"])? {
            if keep(&path) {
                if paths.len() >= COUNT {
                    return Err(Issue::ProjectSize);
                }
                paths.push(path);
            }
        }
        paths.sort_unstable();
        paths.dedup();
        // Untracked folders Git names whole: those with no file listed are
        // empty, or hold empty folders alone.
        for entry in list(&["ls-files", "-z", "--others", "--exclude-standard", "--directory"])? {
            if let Some(dir) = entry.strip_suffix('/')
                && keep(dir)
                && !paths[paths.partition_point(|p| p.as_str() < entry.as_str())..].first().is_some_and(|p| p.starts_with(&entry))
            {
                lazy.push(Lazy { path: dir.to_owned(), folder: true, ignored: false });
            }
        }
        for entry in list(&["ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--directory"])? {
            let (path, folder) = entry.strip_suffix('/').map_or((entry.as_str(), false), |dir| (dir, true));
            if keep(path) && lazy.len() < ENTRIES {
                lazy.push(Lazy { path: path.to_owned(), folder, ignored: true });
            }
        }
    } else {
        for entry in fs::read_dir(&root)? {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else { continue };
            if !keep(&name) || name.starts_with('.') && !hidden {
                continue;
            }
            match Kind::of(entry.file_type()?) {
                Kind::File if paths.len() < COUNT => paths.push(name),
                Kind::Folder if lazy.len() < ENTRIES => lazy.push(Lazy { path: name, folder: true, ignored: false }),
                _ => {}
            }
        }
        paths.sort_unstable();
    }
    lazy.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    lazy.dedup_by(|a, b| a.path == b.path);
    Ok(Catalog { root, project, git, paths, lazy, hidden, whole: true, stamp: [0; 32] })
}

fn missing(e: &io::Error) -> Issue {
    match e.kind() {
        io::ErrorKind::NotFound => Issue::Gone,
        io::ErrorKind::AlreadyExists => Issue::Exists,
        _ => Issue::Access,
    }
}

/// The folder of the last component of `path`, opened from `root` a
/// component at a time; with `make`, its missing folders made.
fn parent<'a>(root: &Path, path: &'a str, make: bool) -> Result<(File, &'a str)> {
    let mut dir = directory(root)?;
    let mut parts = path.split('/');
    let base = parts.next_back().ok_or(Issue::Changed)?;
    for part in parts {
        dir = match document::directory(&dir, part) {
            Err(e) if make && e.kind() == io::ErrorKind::NotFound => document::make_directory(&dir, part).map_err(|e| missing(&e))?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(Issue::Gone),
            Err(_) => return Err(Issue::Unsupported),
            Ok(dir) => dir,
        };
    }
    Ok((dir, base))
}

/// The folder an item is in, by its path, or "" at the root.
fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// The name of the `n`th copy, as Finder and Orca name it: "name copy.ext",
/// then "name copy 2.ext"; a name that starts with a dot keeps it whole.
/// (After Orca's `src/shared/file-import/import-copy-name.ts`, MIT.)
pub fn copy_name(name: &str, n: u32) -> String {
    let suffix = if n <= 1 { " copy".to_owned() } else { format!(" copy {n}") };
    match name.rfind('.').filter(|&dot| dot > 0) {
        Some(dot) => format!("{}{suffix}{}", &name[..dot], &name[dot..]),
        None => format!("{name}{suffix}"),
    }
}

/// How much is in `path`: its items and bytes, up to the limits.
fn measure(path: &Path, items: &mut usize, bytes: &mut u64) -> Result<()> {
    let meta = fs::symlink_metadata(path)?;
    *items += 1;
    *bytes += meta.len();
    if *items > COPY_ITEMS || *bytes > COPY_BYTES {
        return Err(Issue::Large);
    }
    if meta.is_dir() {
        for entry in fs::read_dir(path)? {
            measure(&entry?.path(), items, bytes)?;
        }
    }
    Ok(())
}

/// The folder `place` of the project at `root`.
fn dir_path(root: &Path, place: &str) -> PathBuf {
    if place.is_empty() { root.to_path_buf() } else { root.join(place) }
}

/// Takes away a copy that was not finished: it was made under a name of
/// its own, by this call alone.
fn remove_partial(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// What the name of a copy being made starts with: then its process and
/// a number.
const COPYING: &str = ".moonship-copy-";

/// Whether `name` is of a copy a process that is gone was making.
fn left_by_the_dead(name: &str, own: u32, alive: impl Fn(u32) -> bool) -> bool {
    let Some((pid, n)) = name.strip_prefix(COPYING).and_then(|rest| rest.split_once('-')) else { return false };
    let number = |s: &str| !s.is_empty() && s.len() <= 10 && s.bytes().all(|b| b.is_ascii_digit());
    if !number(pid) || !number(n) {
        return false;
    }
    pid.parse::<u32>().is_ok_and(|pid| pid > 1 && pid != own && !alive(pid))
}

/// Takes away what copies left in `folder` by processes that are gone.
fn sweep_copies(folder: &Path) {
    let alive = |pid: u32| {
        i32::try_from(pid).is_ok_and(|pid| match sys::signal_process(pid, 0) {
            Ok(()) => true,
            Err(e) => e.raw_os_error() != Some(sys::ESRCH),
        })
    };
    // Untouched for a minute too: a folder two computers share may hold
    // one the other is still copying into, whose number means nothing here.
    let still = |entry: &fs::DirEntry| entry.metadata().ok().and_then(|meta| meta.modified().ok()).and_then(|at| at.elapsed().ok()).is_some_and(|age| age > std::time::Duration::from_secs(60));
    let Ok(entries) = fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        if entry.file_name().to_str().is_some_and(|name| left_by_the_dead(name, std::process::id(), alive)) && still(&entry) {
            let _ = remove_partial(&entry.path());
        }
    }
}

/// A copy of `from` at `to`, where nothing is: folders and files with their
/// modes, a folder's set once what it holds is in; links are left out.
fn copy(from: &Path, to: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(from)?;
    if meta.is_dir() || meta.is_file() {
        make(&meta, to)?;
        fill(from, to, &meta)?;
    }
    Ok(())
}

/// Makes `to` where nothing is, for a copy of what `meta` is of: a folder,
/// or a file; only its owner can do anything with it until it is filled.
fn make(meta: &fs::Metadata, to: &Path) -> io::Result<()> {
    if meta.is_dir() {
        fs::DirBuilder::new().mode(0o700).create(to)
    } else {
        fs::OpenOptions::new().write(true).create_new(true).custom_flags(nofollow()).mode(0o600).open(to).map(drop)
    }
}

/// Fills `to`, as made by `make`, with what `from` holds, and gives it the
/// mode of `from`.
fn fill(from: &Path, to: &Path, meta: &fs::Metadata) -> io::Result<()> {
    let mode = fs::Permissions::from_mode(meta.mode() & 0o7777);
    if meta.is_dir() {
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy(&entry.path(), &to.join(entry.file_name()))?;
        }
        fs::set_permissions(to, mode)
    } else {
        let mut source = fs::OpenOptions::new().read(true).custom_flags(nofollow()).open(from)?;
        let mut target = fs::OpenOptions::new().write(true).custom_flags(nofollow()).open(to)?;
        io::copy(&mut source, &mut target)?;
        target.set_permissions(mode)
    }
}

/// O_NOFOLLOW.
fn nofollow() -> i32 {
    if cfg!(target_os = "macos") { 0x100 } else { 0o400000 }
}

/// Does `act` in the project of `folder`, whose key it was given.
pub(super) fn perform(folder: &Path, key: Key, act: &Act) -> Result<Answer> {
    if let Act::List { hidden, known } = act {
        let (root, project, git) = project(folder)?;
        let catalog = whole(root, project, git, *hidden)?;
        let stamp = listing_stamp(&catalog);
        if known.is_some_and(|k| k == stamp) {
            return Ok(Answer::Unchanged);
        }
        return Ok(Answer::List(Catalog { stamp, ..catalog }));
    }
    let (root, project, git) = project(folder)?;
    if project != key {
        return Err(Issue::Changed);
    }
    let root = Path::new(&root);
    match act {
        Act::List { .. } => Err(Issue::Changed),
        Act::Folder { path, hidden } => {
            let (dir, base) = parent(root, path, false)?;
            document::directory(&dir, base).map_err(|e| missing(&e))?;
            let mut list = vec![];
            for entry in fs::read_dir(root.join(path))? {
                let entry = entry?;
                let Ok(name) = entry.file_name().into_string() else { continue };
                if !wide(&name) || name.starts_with('.') && !hidden {
                    continue;
                }
                if list.len() >= ENTRIES {
                    break;
                }
                list.push((name, Kind::of(entry.file_type()?)));
            }
            list.sort_unstable_by(|a, b| a.0.cmp(&b.0));
            Ok(Answer::Entries(list))
        }
        Act::Open { path } | Act::Save { path, .. } => {
            let (dir, base) = parent(root, path, false)?;
            let file = document::read(&dir, base).map_err(|e| match e.kind() {
                io::ErrorKind::NotFound => Issue::Gone,
                io::ErrorKind::PermissionDenied => Issue::Access,
                _ => Issue::Unsupported,
            })?;
            let (doc, bom) = inspect(&file, project, path)?;
            let entry = Entry { parent: dir, file, doc, bom };
            match act {
                Act::Save { revision, text, .. } => entry.save(folder, project, *revision, text, true).map(Answer::File),
                _ => Ok(Answer::File(entry.doc)),
            }
        }
        Act::Look { path } => {
            let (dir, base) = parent(root, path, false)?;
            match document::read(&dir, base) {
                Ok(file) => Ok(Answer::Info(Info::of(&file.metadata()?))),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Answer::Info(Info::default())),
                Err(_) => Ok(Answer::Info(Info { kind: Kind::Link, ..Info::default() })),
            }
        }
        Act::Read { path, from, most } => {
            let (dir, base) = parent(root, path, false)?;
            let file = document::read(&dir, base).map_err(|e| missing(&e))?;
            let meta = file.metadata()?;
            if !meta.is_file() {
                return Err(Issue::Unsupported);
            }
            let want = (*most as usize).min(PIECE).min(meta.len().saturating_sub(*from) as usize);
            let mut data = vec![0; want];
            let mut got = 0;
            while got < want {
                match file.read_at(&mut data[got..], from + got as u64) {
                    Ok(0) => break,
                    Ok(n) => got += n,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => return Err(Issue::Access),
                }
            }
            data.truncate(got);
            Ok(Answer::Piece(Piece { info: Info::of(&meta), from: *from, data }))
        }
        Act::Lines { path, .. } | Act::Find { path, .. } => {
            let (dir, base) = parent(root, path, false)?;
            let file = document::read(&dir, base).map_err(|e| missing(&e))?;
            let meta = file.metadata()?;
            if !meta.is_file() {
                return Err(Issue::Unsupported);
            }
            let info = Info::of(&meta);
            match act {
                Act::Find { query, from, most, .. } => super::large::find(&file, info, query, *from, *most).map(Answer::Found),
                Act::Lines { from, .. } => super::large::lines(&file, info, *from).map(Answer::Lines),
                _ => Err(Issue::Unknown),
            }
        }
        Act::Make { path, folder } => {
            let (dir, base) = parent(root, path, true)?;
            let made = if *folder { document::make_directory(&dir, base).map(drop) } else { document::make_file(&dir, base).map(drop) };
            made.map_err(|e| missing(&e))?;
            Ok(Answer::Made(path.clone()))
        }
        Act::Move { from, to } => {
            if from == to {
                return Ok(Answer::Made(to.clone()));
            }
            if to.starts_with(&format!("{from}/")) {
                return Err(Issue::Inside);
            }
            let (source, a) = parent(root, from, false)?;
            let (target, b) = parent(root, to, true)?;
            match document::rename_new(&source, a, &target, b) {
                Ok(()) => Ok(Answer::Made(to.clone())),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists && folder_of(from) == folder_of(to) => {
                    document::rename_case(&source, a, b).map_err(|e| missing(&e))?;
                    Ok(Answer::Made(to.clone()))
                }
                Err(e) => Err(missing(&e)),
            }
        }
        Act::Duplicate { path } => {
            let (dir, base) = parent(root, path, false)?;
            if document::read(&dir, base).is_err() && document::directory(&dir, base).is_err() {
                return Err(Issue::Gone);
            }
            let (mut items, mut bytes) = (0, 0);
            measure(&root.join(path), &mut items, &mut bytes)?;
            let place = folder_of(path);
            let folder = dir_path(root, place);
            // What a copy that never ended left here goes first.
            sweep_copies(&folder);
            // The copy is made whole under a hidden name of its own beside
            // it, taken by making it, then moved to the first free name,
            // never over anything; whatever goes wrong, what was made of it
            // goes.
            let from = root.join(path);
            let meta = fs::symlink_metadata(&from)?;
            let mut partial = None;
            for n in 0..100 {
                let name = format!("{COPYING}{}-{n}", std::process::id());
                match make(&meta, &folder.join(&name)) {
                    Ok(()) => {
                        partial = Some(name);
                        break;
                    }
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(missing(&e)),
                }
            }
            let partial = partial.ok_or(Issue::Exists)?;
            let partial_path = folder.join(&partial);
            let made = fill(&from, &partial_path, &meta).and_then(|()| {
                for n in 1..1000 {
                    let name = copy_name(base, n);
                    match document::rename_new(&dir, &partial, &dir, &name) {
                        Ok(()) => return Ok(if place.is_empty() { name } else { format!("{place}/{name}") }),
                        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                        Err(e) => return Err(e),
                    }
                }
                Err(io::ErrorKind::AlreadyExists.into())
            });
            match made {
                Ok(copied) => Ok(Answer::Made(copied)),
                Err(e) => {
                    let _ = remove_partial(&partial_path);
                    Err(missing(&e))
                }
            }
        }
        Act::Trash { path } => {
            let (dir, base) = parent(root, path, false)?;
            if document::read(&dir, base).is_err() && document::directory(&dir, base).is_err() && fs::symlink_metadata(root.join(path)).is_err() {
                return Err(Issue::Gone);
            }
            // Gone to the Trash, where to may not be known: then it is said
            // without a place, and it cannot be put back from here.
            trash::trash(&root.join(path))
                .map_err(|_| Issue::NoTrash)
                .map(|place| Answer::Trashed(place.as_deref().and_then(Path::to_str).filter(|p| p.starts_with('/') && p.len() <= 4096).unwrap_or("").to_owned()))
        }
        Act::Restore { from, to } => {
            let from = Path::new(from);
            if !trash::trashed(from) {
                return Err(Issue::Access);
            }
            let (dir, b) = parent(root, to, true)?;
            document::bring(from, &dir, b).map_err(|e| missing(&e))?;
            trash::forget(from);
            Ok(Answer::Made(to.clone()))
        }
        Act::Base { path } => {
            if !git {
                return Ok(Answer::Base(None));
            }
            let raw = super::super::git(root, &["cat-file", "blob", &format!("HEAD:{path}")], None, super::super::FAILED);
            Ok(Answer::Base(raw.ok().and_then(|raw| String::from_utf8(raw).ok()).map(|t| t.replace("\r\n", "\n")).filter(|t| valid_text(t))))
        }
        Act::Blame { path, line, text } => {
            if !git {
                return Err(Issue::NotGit);
            }
            let range = format!("{line},{line}");
            let mut args = vec!["blame", "--porcelain", "--no-ext-diff", "--no-textconv", "-L", &range];
            if text.is_some() {
                args.extend(["--contents", "-"]);
            }
            args.extend(["--", path]);
            let raw = super::super::git(root, &args, text.as_deref().map(str::as_bytes), super::super::FAILED);
            Ok(Answer::Blame(raw.ok().map(|raw| blamed(&raw)).unwrap_or_default()))
        }
    }
}

/// Who wrote the one line `git blame --porcelain` was asked of.
fn blamed(raw: &[u8]) -> Blame {
    let text = String::from_utf8_lossy(raw);
    let mut blame = Blame::default();
    let mut lines = text.lines();
    if let Some(first) = lines.next() {
        let commit = first.split(' ').next().unwrap_or_default();
        if commit.len() == 40 && commit.bytes().all(|b| b.is_ascii_hexdigit()) && commit.bytes().any(|b| b != b'0') {
            blame.commit = commit.to_owned();
        }
    }
    for line in lines {
        if line.starts_with('\t') {
            break;
        }
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        match key {
            "author" => blame.author = value.chars().take(200).collect(),
            "author-mail" => blame.mail = value.trim_matches(['<', '>']).chars().take(200).collect(),
            "author-time" => blame.time = value.parse().unwrap_or(0),
            "summary" => blame.summary = value.chars().take(500).collect(),
            _ => {}
        }
    }
    if blame.commit.is_empty() {
        Blame::default()
    } else {
        blame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_are_named_as_finder_names_them() {
        assert_eq!(copy_name("app.rs", 1), "app copy.rs");
        assert_eq!(copy_name("app.rs", 2), "app copy 2.rs");
        assert_eq!(copy_name(".env", 1), ".env copy");
        assert_eq!(copy_name("Makefile", 3), "Makefile copy 3");
        assert_eq!(copy_name("a.tar.gz", 1), "a.tar copy.gz");
    }

    #[test]
    fn only_what_a_gone_process_was_copying_is_taken_away() {
        let alive = |pid: u32| pid == 4242;
        assert!(left_by_the_dead(".moonship-copy-77-0", 1000, alive));
        assert!(left_by_the_dead(".moonship-copy-77-99", 1000, alive));
        // A living process's, this one's, and every other name stay.
        for name in [".moonship-copy-4242-0", ".moonship-copy-1000-3", ".moonship-copy-1-0", ".moonship-copy-0-0", ".moonship-copy-77", ".moonship-copy-77-", ".moonship-copy--0", ".moonship-copy-77-0 copy", ".moonship-copy-7a-0", ".moonship-copy-99999999999-0", "moonship-copy-77-0", ".moonship-copy-77-0-1", "notes.md"] {
            assert!(!left_by_the_dead(name, 1000, alive), "{name}");
        }
    }

    #[test]
    fn a_line_never_committed_has_no_author() {
        let raw = b"0000000000000000000000000000000000000000 3 3 1\nauthor Not Committed Yet\nauthor-time 1\nsummary Version of x\n\tline\n";
        assert_eq!(blamed(raw), Blame::default());
        let raw = b"8e1f0c2d3b4a59687766554433221100ffeeddcc 3 3 1\nauthor Ada Lovelace\nauthor-mail <ada@example.com>\nauthor-time 1700000000\nsummary Count the notes\n\tline\n";
        let b = blamed(raw);
        assert_eq!((b.author.as_str(), b.mail.as_str(), b.time, b.summary.as_str()), ("Ada Lovelace", "ada@example.com", 1_700_000_000, "Count the notes"));
    }
}

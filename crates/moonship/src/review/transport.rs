//! Local and remote review share the same host implementation. The
//! viewer identifies a terminal and a row in the listing. The host
//! resolves both itself, even when applying a previously reviewed patch.
use super::*;
use crate::wire::{self, Reader, Reply, Request, Writer};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicUsize, Ordering};

const OFFLINE: &str = "Connection lost. Refresh to check the current changes.";
const UPDATE: &str =
    "Could not open changes. Check the connection and update Moonship on the other computer.";
const CHANGED: &str = "Terminal folder changed. Reopen Changes from the terminal.";
const GONE: &str = "This workspace or its folder is gone. Refresh Changes.";
const OVERLOAD: &str = "Another review is loading. Try again in a moment.";
const UNKNOWN: &str = "Update not confirmed. Refresh before trying again.";
const ERRORS: &[&str] = &[
    history::MISSING,
    history::UNRELATED,
    history::NO_HISTORY,
    MANY,
    LARGE,
    STALE,
    FAILED,
    UNSUPPORTED,
    BUSY,
    NOT_REPO,
    APPLY_FAILED,
    CONFLICT,
    CHANGED,
    GONE,
    changed::BINARY,
    OVERLOAD,
    UNKNOWN,
    OFFLINE,
    SPACES,
    NO_SIDE,
    SIDE_GONE,
    SIDE_SAME,
    changed::NO_TEXT,
    changed::MOVED,
    changed::TOO_LARGE_TEXT,
    changed::MIXED,
    changed::LOCKED,
    changed::UNSURE,
    changed::PICTURE_LARGE,
];

/// How a diff is shaped, since 0.29: whitespace hidden, the whole file, and
/// of a file in conflict one side against the version both started from.
/// A host before 0.29 refuses a call with any of them.
pub const HIDE_SPACE: u8 = 1;
pub const WHOLE: u8 = 2;
pub const OURS: u8 = 4;
pub const THEIRS: u8 = 8;
const SHAPES: u8 = HIDE_SPACE | WHOLE | OURS | THEIRS;

/// Whether a reason is that the other computer did not take the call, as
/// one before a shape does.
pub fn older(reason: &str) -> bool {
    reason == UPDATE
}

/// Whether a file was refused for having no lines to show (0.31): a
/// picture is then shown in their place.
pub fn binary(reason: &str) -> bool {
    reason == UNSUPPORTED || reason == changed::BINARY
}

/// What a window says for a reason. A computer's own words are fixed, since
/// older windows know them by heart, and some name what a window had before
/// 0.17.
pub fn in_words(reason: &'static str) -> &'static str {
    match reason {
        STALE => "This file changes faster than it can be read.",
        CONFLICT => "This file has a merge conflict.",
        UNSUPPORTED | changed::BINARY => "This file has no lines to show.",
        LARGE => "This diff is too large to show.",
        history::MISSING => "This commit is no longer on the branch.",
        CHANGED | GONE => "This workspace is no longer there.",
        OFFLINE | OVERLOAD | BUSY => "The computer did not answer in time.",
        _ => reason,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    Working,
    Catalog,
    Revision([u8; 32]),
    /// What one turn of a chat changed, between two trees its checkpoints
    /// kept (0.29), by their object ids: 20 bytes each, or 32 where the
    /// repository names objects by SHA-256.
    Turn(Trees),
}

/// Two trees, the first the turn began with and the second it ended with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trees {
    from: [u8; 32],
    to: [u8; 32],
    wide: bool,
}

impl Trees {
    /// Two object ids as Git writes them: forty or sixty-four hexadecimal
    /// digits, both alike.
    pub fn of(from: &str, to: &str) -> Option<Trees> {
        let raw = |hex: &str| -> Option<([u8; 32], usize)> {
            if !matches!(hex.len(), 40 | 64) {
                return None;
            }
            let mut out = [0u8; 32];
            for (byte, digits) in out.iter_mut().zip(hex.as_bytes().as_chunks::<2>().0) {
                *byte = u8::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()?;
            }
            Some((out, hex.len() / 2))
        };
        let ((from, a), (to, b)) = (raw(from)?, raw(to)?);
        (a == b).then_some(Trees { from, to, wide: a == 32 })
    }

    fn len(&self) -> usize {
        if self.wide { 32 } else { 20 }
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    pub fn began_hex(&self) -> String {
        Self::hex(&self.from[..self.len()])
    }

    pub fn ended_hex(&self) -> String {
        Self::hex(&self.to[..self.len()])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// The folder a Terminal works in, as long as it is still that one.
    Terminal(u32, [u8; 32]),
    /// A saved workspace, since 0.17. Its changes come as `ship` tells them:
    /// each path once, against the last commit.
    Workspace([u8; 16]),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    source: Source,
    place: Place,
    selected: Option<[u8; 32]>,
    digest: Option<[u8; 32]>,
    /// Of a saved workspace only.
    shape: u8,
    /// Since 0.31, of a saved workspace's chosen file: more than its patch.
    ask: Ask,
}

/// What is asked of a chosen file (0.31): its patch, as before; the bytes
/// of a picture as it was before the change or is after it; its text as it
/// is in the folder now, with the revision a write is checked against; or
/// that text written over it, if the file is still at that revision. A
/// host before 0.31 refuses each but the patch: it takes nothing after the
/// chosen file's key of a saved workspace.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Ask {
    #[default]
    Patch,
    Picture { after: bool },
    Text,
    Write { revision: [u8; 32], text: std::sync::Arc<str> },
}

/// A picture as one side of a change has it: nothing where that side has
/// no such file.
pub const PICTURE_MOST: usize = 4 << 20;

/// A file's text as the folder has it, and the revision a write of it is
/// checked against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub text: String,
    pub revision: [u8; 32],
    /// Of a file in conflict, whether our side's text, and theirs, end
    /// without a newline: Git writes one into a block at the file's end.
    pub open_ends: (bool, bool),
}
impl Call {
    pub fn list(id: u32, folder: &str) -> Self {
        Self::of(Place::Terminal(id, sys::sha256(folder.as_bytes())))
    }
    /// None for the id of an older host, which is not its own.
    pub fn workspace(id: &str) -> Option<Self> {
        if !crate::projects::valid_id(id) {
            return None;
        }
        let mut bytes = [0; 16];
        for (byte, digits) in bytes.iter_mut().zip(id.as_bytes().as_chunks::<2>().0) {
            *byte = u8::from_str_radix(str::from_utf8(digits).ok()?, 16).ok()?;
        }
        Some(Self::of(Place::Workspace(bytes)))
    }
    fn of(place: Place) -> Self {
        Self { source: Source::Working, place, selected: None, digest: None, shape: 0, ask: Ask::Patch }
    }
    /// The same, shaped. A Terminal's folder is as it was before.
    pub fn shaped(self, shape: u8) -> Self {
        let shape = if matches!(self.place, Place::Workspace(_)) { shape & SHAPES } else { 0 };
        Self { shape, ..self }
    }
    pub fn shape(&self) -> u8 {
        self.shape
    }
    /// The same call for more than the chosen file's patch (0.31). Only a
    /// saved workspace's file is asked so.
    pub fn asking(self, ask: Ask) -> Self {
        Self { ask, ..self }
    }
    /// As windows from before 0.17 ask for the commits and the branches.
    #[cfg(test)]
    pub fn catalog(self) -> Self {
        Self {
            source: Source::Catalog,
            selected: None,
            digest: None,
            ..self
        }
    }
    /// The branches, remote ones too, and the commits a saved workspace's
    /// work can be compared with (0.31). A host before it refuses the call.
    pub fn bases(self) -> Self {
        Self { source: Source::Catalog, selected: None, digest: None, ask: Ask::Patch, ..self }
    }
    pub fn compare(self, key: [u8; 32]) -> Self {
        Self {
            source: Source::Revision(key),
            selected: None,
            digest: None,
            ..self
        }
    }
    /// What one turn of a chat changed (0.29). A host before it refuses
    /// the call: the source's length is one it does not take.
    pub fn turn(self, trees: Trees) -> Self {
        Self {
            source: Source::Turn(trees),
            selected: None,
            digest: None,
            ..self
        }
    }
    pub fn select(self, list: &List, file: &File) -> Self {
        Self {
            selected: Some(key(list, file)),
            digest: None,
            ..self
        }
    }
    /// As those windows stage a file, or take it out again.
    #[cfg(test)]
    pub fn confirm(self, digest: [u8; 32]) -> Self {
        Self {
            digest: Some(digest),
            ..self
        }
    }
    pub fn applying(&self) -> bool {
        self.digest.is_some()
    }
    pub fn write(&self, w: &mut Writer) {
        // No Terminal has the number 0, and no older reader takes a folder
        // of this length.
        // A shape goes after the id: no host before it takes that length.
        match self.place {
            Place::Terminal(id, folder) => w.u32(id).bytes(&folder),
            Place::Workspace(id) if self.shape != 0 => w.u32(0).bytes(&[&id[..], &[self.shape]].concat()),
            Place::Workspace(id) => w.u32(0).bytes(&id),
        };
        // Invalid selection lengths for pre-history hosts. An older
        // reader must reject these requests, never treat them as Apply.
        match self.source {
            Source::Working => {}
            Source::Catalog => {
                w.bytes(&[1]);
                return;
            }
            Source::Revision(key) => {
                w.bytes(&[2]).bytes(&key);
            }
            Source::Turn(trees) => {
                w.bytes(&[3]).bytes(&trees.from[..trees.len()]).bytes(&trees.to[..trees.len()]);
            }
        }
        if let Some(hash) = self.selected {
            w.bytes(&hash);
        }
        if let Some(hash) = self.digest {
            w.bytes(&hash);
        }
        // After the chosen file: no host before 0.31 reads on there.
        match &self.ask {
            Ask::Patch => {}
            Ask::Picture { after } => {
                w.bytes(&[b'P', u8::from(*after)]);
            }
            Ask::Text => {
                w.bytes(b"T");
            }
            Ask::Write { revision, text } => {
                w.bytes(b"W").bytes(revision).str(text);
            }
        }
    }
    pub fn read(r: &mut Reader) -> Option<Self> {
        let id = r.u32()?;
        let folder = r.bytes()?;
        let mut shape = 0;
        let place = match (id, folder.len()) {
            (0, 17) => {
                shape = *folder.last()?;
                if shape == 0 || shape & !SHAPES != 0 {
                    return None;
                }
                Place::Workspace(folder.get(..16)?.try_into().ok()?)
            }
            (0, _) => Place::Workspace(folder.try_into().ok()?),
            _ => Place::Terminal(id, folder.try_into().ok()?),
        };
        let mut source = Source::Working;
        let selected = if r.0.is_empty() {
            None
        } else {
            match r.bytes()? {
                [1] if r.0.is_empty() => {
                    source = Source::Catalog;
                    None
                }
                [2] => {
                    source = Source::Revision(r.bytes()?.try_into().ok()?);
                    if r.0.is_empty() {
                        None
                    } else {
                        Some(r.bytes()?.try_into().ok()?)
                    }
                }
                [3] => {
                    let (from, to) = (r.bytes()?, r.bytes()?);
                    if from.len() != to.len() || !matches!(from.len(), 20 | 32) {
                        return None;
                    }
                    let mut trees = Trees { from: [0; 32], to: [0; 32], wide: from.len() == 32 };
                    trees.from[..from.len()].copy_from_slice(from);
                    trees.to[..to.len()].copy_from_slice(to);
                    source = Source::Turn(trees);
                    if r.0.is_empty() {
                        None
                    } else {
                        Some(r.bytes()?.try_into().ok()?)
                    }
                }
                hash => Some(hash.try_into().ok()?),
            }
        };
        // Only the changes of a Terminal's folder can be staged.
        let saved = matches!(place, Place::Workspace(_));
        let mut ask = Ask::Patch;
        if saved && selected.is_some() && !r.0.is_empty() {
            ask = match r.bytes()? {
                [b'P', side @ (0 | 1)] => Ask::Picture { after: *side == 1 },
                b"T" if source == Source::Working => Ask::Text,
                b"W" if source == Source::Working => Ask::Write { revision: r.bytes()?.try_into().ok()?, text: r.str()?.into() },
                _ => return None,
            };
        }
        if (saved || source != Source::Working) && !r.0.is_empty() {
            return None;
        }
        let digest = if r.0.is_empty() {
            None
        } else {
            Some(r.bytes()?.try_into().ok()?)
        };
        Some(Self {
            source,
            place,
            selected,
            digest,
            shape,
            ask,
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    Catalog(Catalog),
    Files(List),
    Preview(Patch),
    Updated,
    /// Since 0.31: a picture's bytes, empty where that side has none.
    Picture(Vec<u8>),
    /// Since 0.31: a file's text, as read or as written.
    Text(Text),
}

fn write_file(w: &mut Writer, f: &File) {
    w.str(&f.path)
        .str(f.from.as_deref().unwrap_or(""))
        .u32(f.staged as u32)
        .u32(f.status as u32);
}
fn read_file(r: &mut Reader) -> Option<File> {
    let path = r.str()?;
    let from = r.str()?;
    let staged = match r.u32()? {
        0 => false,
        1 => true,
        _ => return None,
    };
    let status = char::from_u32(r.u32()?)?;
    if !valid_path(&path)
        || (!from.is_empty() && !valid_path(&from))
        || !"?MADRCUT".contains(status)
    {
        return None;
    }
    Some(File {
        path,
        staged,
        status,
        from: (!from.is_empty()).then_some(from),
    })
}
pub(super) fn key(list: &List, file: &File) -> [u8; 32] {
    let mut w = Writer::default();
    w.tag(1).str(&list.root).str(&list.branch);
    write_file(&mut w, file);
    sys::sha256(&w.finish())
}

pub(super) fn encode(reply: Result<Answer>) -> Vec<u8> {
    let mut w = Writer::default();
    match reply {
        Err(reason) => {
            w.tag(0).str(reason);
        }
        Ok(Answer::Catalog(menu)) => {
            w.tag(4);
            for rows in [&menu.branches, &menu.commits] {
                w.u32(rows.len() as u32);
                for r in rows {
                    w.bytes(&r.key).str(&r.name).str(&r.detail).str(&r.short);
                }
            }
        }
        Ok(Answer::Files(list)) => {
            w.tag(1)
                .str(&list.root)
                .str(&list.branch)
                .u32(list.files.len() as u32);
            for file in &list.files {
                write_file(&mut w, file)
            }
        }
        Ok(Answer::Preview(patch)) => {
            w.tag(2);
            write_file(&mut w, &patch.file);
            w.str(&patch.text).bytes(&patch.digest);
        }
        Ok(Answer::Updated) => {
            w.tag(3);
        }
        Ok(Answer::Picture(bytes)) => {
            w.tag(5).bytes(&bytes);
        }
        Ok(Answer::Text(text)) => {
            w.tag(6).str(&text.text).bytes(&text.revision).u32(u32::from(text.open_ends.0) | u32::from(text.open_ends.1) << 1);
        }
    }
    w.finish()
}
pub(super) fn decode(bytes: &[u8], call: &Call) -> Option<Result<Answer>> {
    let mut r = Reader(bytes);
    let answer = match r.u8()? {
        0 => {
            let reason = r.bytes()?;
            Err(*ERRORS.iter().find(|e| e.as_bytes() == reason)?)
        }
        4 if call.source == Source::Catalog => {
            let mut rows = |max| {
                let n = r.u32()? as usize;
                if n > max {
                    return None;
                }
                (0..n)
                    .map(|_| {
                        let item = Revision {
                            key: r.bytes()?.try_into().ok()?,
                            name: r.str()?,
                            detail: r.str()?,
                            short: r.str()?,
                        };
                        if item.name.len() > 2048
                            || item.detail.len() > 1280
                            || item.short.len() != 9
                            || !item.short.bytes().all(|c| c.is_ascii_hexdigit())
                        {
                            return None;
                        }
                        Some(item)
                    })
                    .collect::<Option<Vec<_>>>()
            };
            Ok(Answer::Catalog(Catalog {
                branches: rows(history::MAX_REFS)?,
                commits: rows(history::MAX_COMMITS)?,
            }))
        }
        1 if call.source != Source::Catalog && call.selected.is_none() => {
            let root = r.str()?;
            let branch = r.str()?;
            let n = r.u32()?;
            if n > 10000 || !Path::new(&root).is_absolute() {
                return None;
            }
            let files = (0..n).map(|_| read_file(&mut r)).collect::<Option<_>>()?;
            Ok(Answer::Files(List {
                root,
                branch,
                files,
            }))
        }
        2 if call.source != Source::Catalog && call.selected.is_some() && !call.applying() && call.ask == Ask::Patch => {
            let file = read_file(&mut r)?;
            let text = r.str()?;
            let digest = r.bytes()?.try_into().ok()?;
            if text.len() > LIMIT || !text.starts_with("diff --git ") {
                return None;
            }
            Ok(Answer::Preview(Patch { file, text, digest }))
        }
        3 if call.source == Source::Working && call.applying() => Ok(Answer::Updated),
        5 if matches!(call.ask, Ask::Picture { .. }) => {
            let bytes = r.bytes()?;
            if bytes.len() > PICTURE_MOST {
                return None;
            }
            Ok(Answer::Picture(bytes.to_vec()))
        }
        6 if matches!(call.ask, Ask::Text | Ask::Write { .. }) => {
            let text = r.str()?;
            let revision = r.bytes()?.try_into().ok()?;
            let ends = r.u32()?;
            if text.len() > super::files::MAX || ends > 3 {
                return None;
            }
            Ok(Answer::Text(Text { text, revision, open_ends: (ends & 1 != 0, ends & 2 != 0) }))
        }
        _ => return None,
    };
    r.end(answer)
}

// Read one snapshot from the existing Core even if it predates review.
// No host path is supplied by a peer. Never follow a stale terminal ID.
pub(super) fn terminal_folder(
    mut stream: &mut UnixStream,
    id: u32,
    hash: [u8; 32],
) -> Result<String> {
    let wait = Some(Duration::from_secs(3));
    stream.set_nonblocking(false).map_err(|_| OFFLINE)?;
    stream.set_read_timeout(wait).map_err(|_| OFFLINE)?;
    stream.set_write_timeout(wait).map_err(|_| OFFLINE)?;
    wire::send(&mut stream, &Request::Sidebar.encode()).map_err(|_| OFFLINE)?;
    let until = Instant::now() + Duration::from_secs(3);
    let mut present = false;
    while Instant::now() < until {
        let bytes = wire::receive(&mut stream, 8 << 20).map_err(|_| OFFLINE)?;
        match Reply::decode(&bytes) {
            Some(Reply::Sidebar(side)) if side.contains(id) => present = true,
            Some(Reply::Facts(f)) if present && f.id == id => {
                return if Path::new(&f.folder).is_absolute()
                    && sys::sha256(f.folder.as_bytes()) == hash
                {
                    Ok(f.folder)
                } else {
                    Err(CHANGED)
                };
            }
            Some(Reply::Facts(_)) => {}
            _ => return Err(CHANGED),
        }
    }
    Err(OFFLINE)
}

pub(crate) fn perform(folder: &Path, call: Call) -> Result<Answer> {
    if call.source != Source::Working {
        if call.applying() {
            return Err(STALE);
        }
        let root = repository(folder)?;
        let comparison = match (call.source, call.place) {
            (Source::Revision(rev), Place::Terminal(..)) => history::Comparison::resolve(&root, rev)?,
            (Source::Revision(rev), Place::Workspace(_)) => history::Comparison::of_workspace(&root, rev)?,
            (Source::Turn(trees), _) => history::Comparison::of_trees(&root, &trees.began_hex(), &trees.ended_hex())?,
            (Source::Catalog, Place::Workspace(_)) => return history::bases(&root).map(Answer::Catalog),
            _ => return history::catalog(&root).map(Answer::Catalog),
        };
        let Some(hash) = call.selected else {
            return Ok(Answer::Files(comparison.list));
        };
        let file = chosen(&comparison.list, hash)?;
        return match &call.ask {
            Ask::Picture { after } => comparison.blob(file, *after).map(Answer::Picture),
            Ask::Patch => comparison.preview(file, call.shape).map(Answer::Preview),
            Ask::Text | Ask::Write { .. } => Err(STALE),
        };
    }
    if let Place::Workspace(_) = call.place {
        let files = changed::list(&repository(folder)?)?;
        let Some(hash) = call.selected else {
            return Ok(Answer::Files(files));
        };
        let file = chosen(&files, hash)?;
        return match &call.ask {
            Ask::Patch => changed::patch(&files.root, file, call.shape).map(Answer::Preview),
            Ask::Picture { after } => changed::picture(&files.root, file, *after).map(Answer::Picture),
            Ask::Text => changed::text(folder, file).map(Answer::Text),
            Ask::Write { revision, text } => changed::write(folder, file, *revision, text).map(Answer::Text),
        };
    }
    let files = list(folder)?;
    let Some(hash) = call.selected else {
        return Ok(Answer::Files(files));
    };
    let file = chosen(&files, hash)?;
    let root = Path::new(&files.root);
    if let Some(digest) = call.digest {
        apply(root, file, digest)?;
        Ok(Answer::Updated)
    } else {
        patch(root, file).map(Answer::Preview)
    }
}

fn chosen(list: &List, hash: [u8; 32]) -> Result<&File> {
    list.files.iter().find(|f| key(list, f) == hash).ok_or(STALE)
}

static ACTIVE: AtomicUsize = AtomicUsize::new(0);

fn local(mut core: UnixStream, call: Call) -> Result<Answer> {
    struct Permit;
    impl Drop for Permit {
        fn drop(&mut self) {
            ACTIVE.fetch_sub(1, Ordering::Relaxed);
        }
    }
    let jobs = ACTIVE.fetch_add(1, Ordering::Relaxed);
    let _permit = Permit;
    if jobs >= 6 {
        return Err(OVERLOAD);
    }
    let path = match call.place {
        Place::Terminal(id, folder) => terminal_folder(&mut core, id, folder)?,
        Place::Workspace(id) => {
            let id: String = id.iter().map(|byte| format!("{byte:02x}")).collect();
            crate::projects::saved_folder(&mut core, &id).map_err(|_| GONE)?
        }
    };
    perform(Path::new(&path), call)
}

pub fn serve(core: UnixStream, mut channel: UnixStream, call: Call) {
    let _ = std::thread::Builder::new()
        .name("review".into())
        .spawn(move || {
            let _ = channel.set_write_timeout(Some(Duration::from_secs(8)));
            let _ = wire::send(&mut channel, &encode(local(core, call)));
        });
}

pub fn run(stream: UnixStream, remote: bool, call: Call) -> Result<Answer> {
    if !remote {
        return local(stream, call);
    }
    let mut stream = stream;
    let fail = if call.applying() || matches!(call.ask, Ask::Write { .. }) { UNKNOWN } else { UPDATE };
    stream
        .set_read_timeout(Some(Duration::from_secs(32)))
        .map_err(|_| OFFLINE)?;
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .map_err(|_| OFFLINE)?;
    wire::send(&mut stream, &Request::Review(call.clone()).encode()).map_err(|_| fail)?;
    let data = wire::receive(&mut stream, 6 << 20).map_err(|_| fail)?;
    decode(&data, &call).ok_or(fail)?
}

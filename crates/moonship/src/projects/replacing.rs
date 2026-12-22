//! `projects replace` and `replace-undo`: the matches of a search changed in
//! the files of a workspace's project, on the computer that has them, and
//! given back with Undo. The window asks for neither any more: they stay for
//! the one of an earlier Moonship on another computer.
//!
//! What a person saw is what changes. Each file is named with the digest it
//! had when it was searched: one that changed since is left as it is, as is
//! a file that is binary now, one that is read only, a link, or one past the
//! search's size. A file is written whole beside itself and then takes its
//! place, with its permissions; what it held before is kept for Undo, which
//! puts it back only where nothing changed the file since. Nothing outside
//! the project's folder is ever written: a path through a link out of it is
//! refused.
//!
//! `projects replace ID WORDS [--case] [--word] [--regex] [--files P]
//! --with TEXT -- PATH DIGEST LINES …` answers what changed and its Undo's
//! token; `projects replace-undo ID TOKEN` puts the files back.
use super::finding::{self, Query};
use crate::chat::js::J;
use crate::wire::{Reader, Writer};
use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

pub(super) const USAGE: &str = "Use projects replace ID WORDS [--case] [--word] [--regex] [--files PATTERNS] --with TEXT -- PATH DIGEST LINES ….";
/// The most files one Replace changes, and the most it keeps for Undo.
const FILES: usize = 500;
const KEPT: usize = 64 << 20;
/// How long an Undo is kept.
const UNDO_FOR: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

const CHANGED: &str = "changed since the search";
const BINARY: &str = "is not text";
const READ_ONLY: &str = "is read only";
const LINK: &str = "is a link, left as it is";
const GONE: &str = "is not there any more";
const LARGE: &str = "is larger than a search reads";
const OUTSIDE: &str = "is outside the project";
const UNWRITTEN: &str = "could not be written";
const SLOW: &str = "takes the pattern too long";

/// A file as Replace is asked to change it: its path, the digest it had
/// when it was searched, and its lines to change (none: all).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Asked {
    pub path: String,
    pub digest: String,
    pub lines: Vec<usize>,
}

/// What `replace` is asked: the search, the words that take the matches'
/// place, and the files.
pub(crate) fn read(args: &[&str]) -> Result<(Query, String, Vec<Asked>), String> {
    let split = args.iter().position(|a| *a == "--").ok_or(USAGE)?;
    let (head, files) = (&args[..split], &args[split + 1..]);
    let with_at = head.iter().position(|a| *a == "--with").ok_or(USAGE)?;
    let with = head.get(with_at + 1).ok_or(USAGE)?;
    if with.len() > 10_000 || with.chars().any(|c| c.is_control() && c != '\t') {
        return Err("Write what replaces the words on one line, up to 10,000 characters.".into());
    }
    let find: Vec<&str> = head.iter().enumerate().filter(|(i, _)| *i != with_at && *i != with_at + 1).map(|(_, a)| *a).collect();
    let query = finding::query(&find)?;
    if files.is_empty() || files.len() % 3 != 0 || files.len() / 3 > FILES {
        return Err(USAGE.into());
    }
    let asked = files
        .chunks(3)
        .map(|three| {
            let lines = if three[2].is_empty() { Vec::new() } else { three[2].split(',').map(|n| n.trim().parse::<usize>().map_err(|_| USAGE.to_owned())).collect::<Result<_, _>>()? };
            Ok(Asked { path: three[0].to_owned(), digest: three[1].to_owned(), lines })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok((query, (*with).to_owned(), asked))
}

/// `projects replace ID …`.
pub(super) fn replace(mut core: UnixStream, id: &str, args: &[&str]) -> Result<String, String> {
    let (query, with, asked) = read(args)?;
    let folder = super::saved_folder(&mut core, id)?;
    drop(core);
    let folder = Path::new(&folder);
    if !folder.is_dir() {
        return Err("This workspace’s folder is not there any more.".into());
    }
    let (root, _) = finding::root_of(folder);
    Ok(replace_in(&root, &query, &with, &asked, undo_folder().as_deref()))
}

/// `projects replace-undo ID TOKEN`.
pub(super) fn undo(mut core: UnixStream, id: &str, token: &str) -> Result<String, String> {
    let folder = super::saved_folder(&mut core, id)?;
    drop(core);
    let (root, _) = finding::root_of(Path::new(&folder));
    undo_in(&root, token, undo_folder().as_deref())
}

/// Where the Undo of a Replace is kept on this computer, beside what the
/// Core restores.
fn undo_folder() -> Option<PathBuf> {
    Some(crate::restore::path()?.parent()?.join("replaced"))
}

/// One line's new words: each match in it replaced, and how many; Err
/// where the pattern takes too long on it.
fn line_replaced(line: &str, query: &Query, with: &str) -> Result<(String, usize), super::pattern::TooLong> {
    let mut out = String::with_capacity(line.len());
    let mut at = 0;
    let mut count = 0;
    match &query.pattern {
        Some(pattern) => {
            let all = pattern.within(line, super::pattern::STEPS_A_LINE).ok_or(super::pattern::TooLong)?;
            for found in all.into_iter().filter(|f| !query.word || finding::alone(line, f.start, f.end)) {
                out.push_str(&line[at..found.start]);
                out.push_str(&super::pattern::expand(with, line, &found));
                at = found.end;
                count += 1;
            }
        }
        None => {
            for (start, end) in finding::spots(line, query) {
                out.push_str(&line[at..start]);
                out.push_str(with);
                at = end;
                count += 1;
            }
        }
    }
    out.push_str(&line[at..]);
    Ok((out, count))
}

/// A file's text with the matches on its lines replaced (on `lines`
/// alone, when any are named), its line endings as they were.
pub(crate) fn text_replaced(text: &str, query: &Query, with: &str, lines: &[usize]) -> Result<(String, usize), super::pattern::TooLong> {
    let mut out = String::with_capacity(text.len());
    let mut count = 0;
    for (i, piece) in text.split_inclusive('\n').enumerate() {
        let body = piece.strip_suffix('\n').map_or(piece, |b| b.strip_suffix('\r').unwrap_or(b));
        let ending = &piece[body.len()..];
        if !lines.is_empty() && !lines.contains(&(i + 1)) {
            out.push_str(piece);
            continue;
        }
        let (new, n) = line_replaced(body, query, with)?;
        out.push_str(&new);
        out.push_str(ending);
        count += n;
    }
    Ok((out, count))
}

/// Why a file asked for cannot be changed, or its bytes and its real
/// place inside the project.
fn readable(root: &Path, asked: &Asked) -> Result<(PathBuf, Vec<u8>, std::fs::Permissions), &'static str> {
    let path = &asked.path;
    if path.is_empty() || path.starts_with('/') || path.split('/').any(|p| p == ".." || p.is_empty()) || !crate::review::files::wide(path) {
        return Err(OUTSIDE);
    }
    let full = root.join(path);
    let meta = std::fs::symlink_metadata(&full).map_err(|_| GONE)?;
    if meta.file_type().is_symlink() {
        return Err(LINK);
    }
    if !meta.is_file() {
        return Err(GONE);
    }
    // A folder of the path that is a link out of the project is refused.
    let (real, home) = (full.canonicalize().map_err(|_| GONE)?, root.canonicalize().map_err(|_| GONE)?);
    if !real.starts_with(&home) {
        return Err(OUTSIDE);
    }
    if meta.len() > 1 << 20 {
        return Err(LARGE);
    }
    let bytes = std::fs::read(&real).map_err(|_| GONE)?;
    if finding::digest(&bytes) != asked.digest {
        return Err(CHANGED);
    }
    if bytes.iter().take(8192).any(|b| *b == 0) || std::str::from_utf8(&bytes).is_err() {
        return Err(BINARY);
    }
    if meta.permissions().readonly() || std::fs::OpenOptions::new().write(true).open(&real).is_err() {
        return Err(READ_ONLY);
    }
    Ok((real, bytes, meta.permissions()))
}

/// Writes `bytes` in the place of the file at `path`: beside it first, on
/// the disk, then taking its name, with its permissions.
fn put(path: &Path, bytes: &[u8], permissions: std::fs::Permissions) -> std::io::Result<()> {
    let name = path.file_name().and_then(|n| n.to_str()).ok_or(std::io::ErrorKind::InvalidInput)?;
    let partial = path.with_file_name(format!(".{name}.moonship-{}", std::process::id()));
    let _ = std::fs::remove_file(&partial);
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(permissions.mode() & 0o7777).open(&partial)?;
    let written = file.write_all(bytes).and_then(|()| file.set_permissions(permissions)).and_then(|()| file.sync_data()).and_then(|()| std::fs::rename(&partial, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    written
}

/// What was replaced, in the project at `root`, as JSON; Undo kept in
/// `kept` where there is such a place.
pub(crate) fn replace_in(root: &Path, query: &Query, with: &str, asked: &[Asked], kept: Option<&Path>) -> String {
    let mut left: Vec<(String, &'static str)> = Vec::new();
    let mut undo: Vec<(String, Vec<u8>, String)> = Vec::new();
    let (mut replaced, mut files, mut held) = (0usize, 0usize, 0usize);
    for one in asked {
        let (real, bytes, permissions) = match readable(root, one) {
            Ok(file) => file,
            Err(why) => {
                left.push((one.path.clone(), why));
                continue;
            }
        };
        let text = String::from_utf8_lossy(&bytes);
        let Ok((new, count)) = text_replaced(&text, query, with, &one.lines) else {
            left.push((one.path.clone(), SLOW));
            continue;
        };
        if count == 0 {
            continue;
        }
        if held + bytes.len() > KEPT {
            left.push((one.path.clone(), UNWRITTEN));
            continue;
        }
        if put(&real, new.as_bytes(), permissions).is_err() {
            left.push((one.path.clone(), UNWRITTEN));
            continue;
        }
        held += bytes.len();
        replaced += count;
        files += 1;
        undo.push((one.path.clone(), bytes.to_vec(), finding::digest(new.as_bytes())));
    }
    let token = kept.filter(|_| !undo.is_empty()).and_then(|folder| keep_undo(folder, root, &undo)).unwrap_or_default();
    let left: Vec<J> = left.iter().map(|(path, why)| J::obj().with("path", path.as_str()).with("why", *why)).collect();
    J::obj().with("version", 1usize).with("replaced", replaced).with("files", files).with("token", token.as_str()).with("left", J::Arr(left)).text()
}

/// Keeps what the files held before, for Undo: its token. Undos older than
/// a day go now.
fn keep_undo(folder: &Path, root: &Path, files: &[(String, Vec<u8>, String)]) -> Option<String> {
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder).ok()?;
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.metadata().ok().and_then(|meta| meta.modified().ok()).and_then(|at| at.elapsed().ok()).is_some_and(|age| age > UNDO_FOR) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let seed = format!("{}\0{now}\0{}", root.display(), std::process::id());
    let token: String = crate::sys::sha256(seed.as_bytes())[..12].iter().map(|b| format!("{b:02x}")).collect();
    let mut w = Writer::default();
    w.tag(1).str(&root.to_string_lossy()).u32(files.len() as u32);
    for (path, old, new) in files {
        w.str(path).bytes(old).str(new);
    }
    let bytes = w.finish();
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(folder.join(&token)).ok()?;
    file.write_all(&bytes).and_then(|()| file.sync_data()).ok()?;
    Some(token)
}

/// Puts back what a Replace changed, where nothing changed it since: as
/// JSON, what came back and what was left.
pub(crate) fn undo_in(root: &Path, token: &str, kept: Option<&Path>) -> Result<String, String> {
    const NONE: &str = "That replace can no longer be undone.";
    if token.is_empty() || token.len() > 64 || !token.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(NONE.into());
    }
    let place = kept.ok_or(NONE)?.join(token);
    let bytes = std::fs::read(&place).map_err(|_| NONE)?;
    let mut r = Reader(bytes.get(4..).ok_or(NONE)?);
    (r.u8() == Some(1)).then_some(()).ok_or(NONE)?;
    let at = r.str().ok_or(NONE)?;
    if Path::new(&at) != root {
        return Err(NONE.into());
    }
    let count = r.u32().ok_or(NONE)? as usize;
    let mut files = Vec::new();
    for _ in 0..count.min(FILES) {
        let (path, old, new) = (r.str().ok_or(NONE)?, r.bytes().ok_or(NONE)?.to_vec(), r.str().ok_or(NONE)?);
        files.push((path, old, new));
    }
    let mut left = Vec::new();
    let mut restored = 0usize;
    for (path, old, new) in files {
        match readable(root, &Asked { path: path.clone(), digest: new, lines: Vec::new() }) {
            Ok((real, _, permissions)) => {
                if put(&real, &old, permissions).is_ok() {
                    restored += 1;
                } else {
                    left.push((path, UNWRITTEN));
                }
            }
            Err(CHANGED) => left.push((path, "changed since it was replaced")),
            Err(why) => left.push((path, why)),
        }
    }
    let _ = std::fs::remove_file(&place);
    let left: Vec<J> = left.iter().map(|(path, why)| J::obj().with("path", path.as_str()).with("why", *why)).collect();
    Ok(J::obj().with("version", 1usize).with("restored", restored).with("left", J::Arr(left)).text())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ms-replace-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        dir
    }

    fn asked(root: &Path, path: &str, lines: Vec<usize>) -> Asked {
        let bytes = std::fs::read(root.join(path)).unwrap_or_default();
        Asked { path: path.into(), digest: finding::digest(&bytes), lines }
    }

    fn answer(text: &str) -> J {
        J::parse(text).unwrap()
    }

    #[test]
    fn replace_changes_only_what_was_found_leaves_what_changed_since_and_undo_puts_it_back() {
        let root = folder("data");
        let kept = root.join(".undo");
        let files = [
            ("src/main.rs", "let socket = open();\r\n// the socket waits\nSocketless\n"),
            ("README.md", "The socket of the Keeper.\n"),
            ("src/later.rs", "socket\n"),
            ("src/locked.rs", "socket\n"),
        ];
        for (path, text) in files {
            std::fs::write(root.join(path), text).unwrap();
        }
        std::fs::write(root.join("src/binary.dat"), b"socket\0\0socket").unwrap();
        std::fs::set_permissions(root.join("src/main.rs"), std::fs::Permissions::from_mode(0o640)).unwrap();
        let query = finding::query(&["socket", "--word"]).unwrap();
        let mut all: Vec<Asked> = ["src/main.rs", "README.md", "src/later.rs", "src/locked.rs", "src/binary.dat"].iter().map(|p| asked(&root, p, Vec::new())).collect();
        // Changed after the search; made read only; a link out of the
        // project; a path that climbs out.
        std::fs::write(root.join("src/later.rs"), "socket, typed since\n").unwrap();
        std::fs::set_permissions(root.join("src/locked.rs"), std::fs::Permissions::from_mode(0o444)).unwrap();
        std::os::unix::fs::symlink("/etc/hosts", root.join("src/link.rs")).unwrap();
        all.push(Asked { path: "src/link.rs".into(), digest: String::new(), lines: Vec::new() });
        all.push(Asked { path: "../escape.rs".into(), digest: String::new(), lines: Vec::new() });
        let told = answer(&replace_in(&root, &query, "conn", &all, Some(&kept)));
        assert_eq!((told.num("replaced"), told.num("files")), (Some(3.0), Some(2.0)), "{}", told.text());
        assert_eq!(std::fs::read_to_string(root.join("src/main.rs")).unwrap(), "let conn = open();\r\n// the conn waits\nSocketless\n");
        assert_eq!(std::fs::read_to_string(root.join("README.md")).unwrap(), "The conn of the Keeper.\n");
        // Its permissions as they were; what was left, as it was, with why.
        assert_eq!(std::fs::metadata(root.join("src/main.rs")).unwrap().permissions().mode() & 0o777, 0o640);
        assert_eq!(std::fs::read_to_string(root.join("src/later.rs")).unwrap(), "socket, typed since\n");
        assert_eq!(std::fs::read_to_string(root.join("src/locked.rs")).unwrap(), "socket\n");
        assert_eq!(std::fs::read(root.join("src/binary.dat")).unwrap(), b"socket\0\0socket");
        let left: Vec<(String, String)> = told.arr("left").iter().map(|l| (l.str("path").unwrap().to_owned(), l.str("why").unwrap().to_owned())).collect();
        assert_eq!(left, [("src/later.rs".into(), CHANGED.into()), ("src/locked.rs".into(), READ_ONLY.into()), ("src/binary.dat".into(), BINARY.into()), ("src/link.rs".into(), LINK.into()), ("../escape.rs".into(), OUTSIDE.into())]);
        // Undo: a file changed since stays as it is now; the other comes back.
        std::fs::write(root.join("README.md"), "The conn of the Keeper, edited.\n").unwrap();
        let back = answer(&undo_in(&root, told.str("token").unwrap(), Some(&kept)).unwrap());
        assert_eq!(back.num("restored"), Some(1.0));
        assert_eq!(std::fs::read_to_string(root.join("src/main.rs")).unwrap(), "let socket = open();\r\n// the socket waits\nSocketless\n");
        assert_eq!(std::fs::read_to_string(root.join("README.md")).unwrap(), "The conn of the Keeper, edited.\n");
        assert!(undo_in(&root, told.str("token").unwrap(), Some(&kept)).is_err());
        let _ = std::fs::set_permissions(root.join("src/locked.rs"), std::fs::Permissions::from_mode(0o644));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn one_line_alone_and_a_pattern_with_its_groups_are_replaced_as_shown() {
        let root = folder("lines");
        std::fs::write(root.join("a.rs"), "x=1\nx=2\nx=3\n").unwrap();
        let query = finding::query(&[r"(\w)=(\d)", "--regex"]).unwrap();
        let told = answer(&replace_in(&root, &query, "$2:$1", &[asked(&root, "a.rs", vec![2])], None));
        assert_eq!(told.num("replaced"), Some(1.0));
        assert_eq!(std::fs::read_to_string(root.join("a.rs")).unwrap(), "x=1\n2:x\nx=3\n");
        assert!(read(&["a", "--with", "b", "--", "a.rs", "d"]).is_err());
        assert_eq!(read(&["a", "--case", "--with", "b", "--", "a.rs", "d", "1,3"]).map(|(q, w, a)| (q.case, w, a[0].lines.clone())), Ok((true, "b".into(), vec![1, 3])));
        let _ = std::fs::remove_dir_all(&root);
    }
}

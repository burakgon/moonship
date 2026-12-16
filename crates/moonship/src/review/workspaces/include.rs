//! Worktree setup on the worker, between Git's checkout and the first
//! launch. Git interprets both pattern sets. It never opens the selector
//! by path, and no file from the source can replace a destination.
//! Without a `.worktreeinclude`, the ignored env files come along; an
//! empty one means nothing.
use super::super::{FAILED, git, valid_path};
use crate::runtime::Runtime;
use crate::sys::document;
use std::collections::HashSet;
use std::fs::{self, File, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The patterns in a file of our own, as they were read and checked. Git
/// asks for the size of what it reads them from, and on Linux that of a pipe
/// is nothing.
struct Patterns(PathBuf);

impl Patterns {
    fn of(bytes: &[u8]) -> io::Result<Self> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let runtime = Runtime::locate();
        runtime.ensure_private()?;
        let name = format!("include-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let patterns = Self(runtime.dir.join(name));
        let _ = fs::remove_file(&patterns.0);
        File::options().write(true).create_new(true).mode(0o600).open(&patterns.0)?.write_all(bytes)?;
        Ok(patterns)
    }
}

impl Drop for Patterns {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Without a `.worktreeinclude`, the env files a project almost always
/// needs: those ignored named `.env`, `.env.*` and `.dev.vars`, at any
/// depth, never from inside an ignored folder. `.envrc` is not one:
/// direnv would stop at it in every new folder.
fn env_files(root: &Path) -> io::Result<Vec<u8>> {
    // Ignored folders are named whole, not walked: nothing in
    // node_modules is looked at.
    let listed = git(root, &["ls-files", "--others", "--ignored", "--exclude-standard", "--directory", "-z"], None, FAILED).map_err(io::Error::other)?;
    let mut input = Vec::new();
    for name in listed.split(|b| *b == 0).filter(|p| !p.is_empty() && !p.ends_with(b"/")) {
        let base = name.rsplit(|b| *b == b'/').next().unwrap_or(name);
        if base == b".env" || base.starts_with(b".env.") || base == b".dev.vars" {
            input.extend_from_slice(b"./");
            input.extend_from_slice(name);
            input.push(0);
        }
    }
    ignored(root, &input)
}

fn selected(root: &Path, from: &File) -> io::Result<Vec<u8>> {
    let file = match document::read(from, ".worktreeinclude") {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return env_files(root),
        result => result?,
    };
    let mut patterns = Vec::new();
    if !file.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    file.take((1 << 20) + 1).read_to_end(&mut patterns)?;
    if patterns.is_empty() {
        return Ok(Vec::new());
    }
    if patterns.len() > 1 << 20 || patterns.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let patterns = Patterns::of(&patterns)?;
    let from = format!("--exclude-from={}", patterns.0.to_str().ok_or(io::ErrorKind::InvalidInput)?);
    let chosen = git(root, &["ls-files", "--others", "--ignored", "-z", &from], None, FAILED).map_err(io::Error::other)?;
    // Don't enumerate every ignored dependency in a large checkout.
    // check-ignore rejects --literal-pathspecs. Prefix each name to
    // keep even a leading colon literal.
    let mut input = Vec::new();
    for name in chosen.split(|b| *b == 0).filter(|p| !p.is_empty()) {
        input.extend_from_slice(b"./");
        input.extend_from_slice(name);
        input.push(0);
    }
    ignored(root, &input)
}

fn ignored(root: &Path, input: &[u8]) -> io::Result<Vec<u8>> {
    if input.is_empty() {
        return Ok(Vec::new());
    }
    let args = ["--no-literal-pathspecs", "check-ignore", "-z", "--stdin"];
    git(root, &args, Some(input), FAILED).map_err(io::Error::other)
}

fn safe(parent: &File, path: &str) -> bool {
    if !valid_path(path) || path.split('/').any(|part| part.eq_ignore_ascii_case(".git")) {
        return false;
    }
    let mut dir = match parent.try_clone() {
        Ok(dir) => dir,
        Err(_) => return false,
    };
    let mut parts = path.split('/');
    parts.next_back();
    for part in parts {
        match document::directory(&dir, part) {
            Ok(next) => dir = next,
            Err(e) => return e.kind() == io::ErrorKind::NotFound,
        }
    }
    true
}

fn copy(from: &File, to: &File, path: &str) -> io::Result<()> {
    let mut source = from.try_clone()?;
    let mut dest = to.try_clone()?;
    let mut parts = path.split('/');
    let leaf = parts.next_back().ok_or(io::ErrorKind::InvalidInput)?;
    for part in parts.clone() {
        source = document::directory(&source, part)?;
    }
    let input = document::read(&source, leaf)?;
    let meta = input.metadata()?;
    if !meta.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    for part in parts {
        dest = document::ensure_directory(&dest, part)?;
    }
    let out = document::Sibling::new(&dest)?;
    if io::copy(&mut input.take(meta.len()), &mut out.file())? != meta.len() {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    out.file().set_permissions(Permissions::from_mode(meta.permissions().mode() & 0o700))?;
    out.publish(leaf)
}

/// Check the destination as well. Another branch might track that file
/// or have dropped its ignore rule. Keep copying after any individual
/// failure, and report a partial copy without exposing private filenames.
pub(super) fn setup(main: &str, destination: &str) -> io::Result<()> {
    let root = Path::new(main);
    let from = document::folder(root)?;
    let selected = selected(root, &from)?;
    if selected.is_empty() {
        return Ok(());
    }
    let to = document::folder(Path::new(destination))?;
    let mut complete = true;
    let mut names = Vec::new();
    for name in selected.split(|b| *b == 0).filter(|p| !p.is_empty()) {
        if let Some(path) = name.strip_prefix(b"./").and_then(|p| std::str::from_utf8(p).ok())
            && safe(&to, path)
        {
            names.push(path);
        } else {
            complete = false;
        }
    }
    if !names.is_empty() {
        let input: String = names.iter().map(|path| format!("./{path}\0")).collect();
        let kept = ignored(Path::new(destination), input.as_bytes())?;
        let paths: HashSet<_> = kept.split(|b| *b == 0).filter_map(|p| p.strip_prefix(b"./")).collect();
        for path in names {
            complete &= paths.contains(path.as_bytes()) && copy(&from, &to, path).is_ok();
        }
    }
    if complete { Ok(()) } else { Err(io::Error::other("Incomplete worktree setup")) }
}

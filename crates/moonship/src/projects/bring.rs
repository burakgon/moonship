//! Folders a new workspace brings along from the project's own folder, as
//! `node_modules` or `.venv`: each a copy of its own, made the cheap way
//! where the disk can (a clone on APFS, a reflink on Linux) or else a plain
//! copy, or a link to the project's folder that every workspace shares.
//! Nothing that is already in the new workspace is ever replaced. Ported
//! in idea from Orca's shared paths (MIT): `worktree-apfs-clone.ts` and
//! `worktree-shared-directories.ts`.
use super::settings::How;
use super::tools::git;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// Folders that are made again by a tool and worth bringing along, in the
/// order they are offered.
const KNOWN: [&str; 16] = [
    "node_modules", ".venv", "venv", "target", ".cache", "vendor", ".gradle", "Pods", ".build", "build", "dist", ".next", ".turbo", ".nuxt", ".dart_tool", "deps",
];

/// How a copy is made between two folders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Copying {
    /// The disk shares the blocks until either side changes them.
    Cheap,
    Plain,
}

impl Copying {
    pub fn word(self) -> &'static str {
        match self {
            Copying::Cheap => "cheap",
            Copying::Plain => "plain",
        }
    }
}

/// A folder of the project that could come along.
pub(crate) struct Candidate {
    pub path: String,
    pub bytes: u64,
    /// The size was not counted whole in the time there was.
    pub more: bool,
}

/// The ignored folders of the project, the ones tools make again first:
/// those named whole by Git, up to three deep.
pub(crate) fn candidates(root: &Path) -> Vec<Candidate> {
    let listed = git(root, &["ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--directory", "--no-empty-directory"], Duration::from_secs(15)).unwrap_or_default();
    let mut paths: Vec<String> = listed
        .split('\0')
        .filter_map(|name| name.strip_suffix('/'))
        .filter(|path| path.split('/').count() <= 3 && super::settings::shared_path(path).is_ok())
        .filter(|path| root.join(path).symlink_metadata().is_ok_and(|meta| meta.is_dir()))
        .map(str::to_owned)
        .collect();
    let rank = |path: &str| {
        let last = path.rsplit('/').next().unwrap_or(path);
        (KNOWN.iter().position(|known| *known == last).unwrap_or(KNOWN.len()), path.split('/').count(), path.to_owned())
    };
    paths.sort_by_key(|path| rank(path));
    paths.truncate(24);
    let deadline = Instant::now() + Duration::from_secs(6);
    paths
        .into_iter()
        .map(|path| {
            let (bytes, more) = size(&root.join(&path), deadline);
            Candidate { path, bytes, more }
        })
        .collect()
}

/// The bytes the files under `folder` take on the disk, counted until
/// `deadline`, and whether there was more.
pub(crate) fn size(folder: &Path, deadline: Instant) -> (u64, bool) {
    let mut bytes = 0u64;
    let mut stack = vec![folder.to_path_buf()];
    let mut seen = 0u32;
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            seen += 1;
            if seen.is_multiple_of(512) && Instant::now() > deadline {
                return (bytes, true);
            }
            let Ok(meta) = entry.path().symlink_metadata() else { continue };
            bytes += meta.blocks() * 512;
            if meta.is_dir() {
                stack.push(entry.path());
            }
        }
    }
    (bytes, false)
}

/// How a copy goes from `from` to a folder under `to` on this computer.
pub(crate) fn copying(from: &Path, to: &Path) -> Copying {
    let to = to.ancestors().find(|dir| dir.exists()).unwrap_or(to);
    let same = |a: &Path, b: &Path| a.metadata().ok().zip(b.metadata().ok()).is_some_and(|(a, b)| a.dev() == b.dev());
    if !same(from, to) {
        return Copying::Plain;
    }
    if cfg!(target_os = "macos") {
        return if crate::sys::copies_cheaply(from) { Copying::Cheap } else { Copying::Plain };
    }
    // Linux: a file of our own copied the cheap way next to it says it.
    let probe = to.join(format!(".moonship-probe-{}", std::process::id()));
    let copy = probe.with_extension("copy");
    let cheap = fs::write(&probe, b"x").is_ok()
        && Command::new("cp").arg("--reflink=always").arg("--").arg(&probe).arg(&copy).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success());
    let _ = fs::remove_file(&probe);
    let _ = fs::remove_file(&copy);
    if cheap { Copying::Cheap } else { Copying::Plain }
}

/// Makes `to` a copy of the folder `from`, which it must not be yet.
fn copy(from: &Path, to: &Path, how: Copying) -> Result<(), String> {
    if cfg!(target_os = "macos") && how == Copying::Cheap && crate::sys::clone_tree(from, to).is_ok() {
        return Ok(());
    }
    let mut command = Command::new("/bin/cp");
    if cfg!(target_os = "macos") {
        command.arg("-pR");
    } else {
        command.arg("-a");
        if how == Copying::Cheap {
            command.arg("--reflink=auto");
        }
    }
    command.arg("--").arg(from).arg(to);
    let said = super::tools::run(&mut command, Duration::from_secs(600));
    if said.ok { Ok(()) } else { Err(format!("Copying {} did not end well: {}", from.display(), said.err)) }
}

/// The most a new workspace copies byte by byte, all its copies together,
/// where the disk cannot share blocks: more would take longer than a new
/// workspace is waited for, from another computer too.
pub(crate) const PLAIN_MOST: u64 = 256 << 20;

/// Why a new workspace of the project at `main` is not begun: the folders
/// it brings along as copies would be copied byte by byte, and are too
/// large to be copied in the time a new workspace is waited for. Said
/// before anything is made, so that nothing goes on after a refusal.
pub(crate) fn ready(main: &Path) -> Result<(), String> {
    let Some(root) = main.to_str() else { return Ok(()) };
    // Settings that do not read bring nothing, and the workspace says so.
    let Ok(store) = super::settings::read() else { return Ok(()) };
    let Some(project) = store.projects.get(root) else { return Ok(()) };
    let base = super::settings::workspaces_folder(root).or_else(|| crate::review::workspaces::home().map(|home| home.join("Moonship Workspaces")));
    let Some(base) = base else { return Ok(()) };
    let deadline = Instant::now() + Duration::from_secs(3);
    let (mut slow, mut bytes, mut more) = (Vec::new(), 0u64, false);
    for (path, how) in &project.shared {
        let from = main.join(path);
        if *how != How::Copy || !from.is_dir() || copying(&from, &base) == Copying::Cheap {
            continue;
        }
        let (counted, unfinished) = size(&from, deadline);
        bytes += counted;
        more |= unfinished;
        slow.push(path.as_str());
    }
    if slow.is_empty() || (!more && bytes <= PLAIN_MOST) {
        return Ok(());
    }
    let (names, it) = if slow.len() == 1 { (slow[0].to_owned(), "it") } else { (slow.join(", "), "them") };
    let much = if more { format!("more than {} MB", bytes >> 20) } else { format!("{} MB", bytes >> 20) };
    Err(format!("{names} would be copied byte by byte on this disk, {much}, which takes longer than a new workspace waits. Bring {it} as a Link on the project’s page, or leave {it} out."))
}

/// Brings the project's chosen folders into the new workspace at `into`:
/// what did not go as asked, each in a sentence.
pub(crate) fn along(main: &Path, into: &Path) -> Vec<String> {
    let Some(root) = main.to_str() else { return Vec::new() };
    let store = match super::settings::read() {
        Ok(store) => store,
        Err(_) => return vec!["No folder came along: the projects’ settings do not read.".into()],
    };
    let Some(project) = store.projects.get(root) else { return Vec::new() };
    let (mut failed, mut shown) = (Vec::new(), Vec::new());
    for (path, how) in &project.shared {
        if super::progress::stopped() {
            break;
        }
        super::progress::says(&format!("{} {path}", if *how == How::Link { "Linking" } else { "Copying" }));
        match bring(main, into, path, *how) {
            Ok(true) => {}
            Ok(false) => shown.push(path.as_str()),
            Err(_) => failed.push(path.as_str()),
        }
    }
    let mut said = Vec::new();
    if !failed.is_empty() {
        said.push(format!("{} did not come along.", failed.join(", ")));
    }
    if !shown.is_empty() {
        said.push(format!("{} came along as a link, but Git could not be told to leave it out: it may show as a new file.", shown.join(", ")));
    }
    said
}

/// Brings one folder: whether Git leaves it out, as it does a copy of what
/// it ignores already.
fn bring(main: &Path, into: &Path, path: &str, how: How) -> Result<bool, String> {
    super::settings::shared_path(path)?;
    let from = main.join(path);
    let to = into.join(path);
    // Only a folder of the project's own, never through a link out of it.
    let real = from.canonicalize().map_err(|_| format!("{path} is not in the project’s folder."))?;
    let base = main.canonicalize().map_err(|_| format!("{path} is not in the project’s folder."))?;
    if !real.starts_with(&base) || !from.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
        return Err(format!("{path} is not a folder of the project."));
    }
    if to.symlink_metadata().is_ok() {
        return Ok(true);
    }
    let parent = to.parent().ok_or("No folder.")?;
    if !parent.starts_with(into) {
        return Err("No folder.".into());
    }
    fs::create_dir_all(parent).map_err(|_| format!("The folder for {path} could not be made."))?;
    match how {
        How::Link => {
            std::os::unix::fs::symlink(&from, &to).map_err(|_| format!("{path} could not be linked."))?;
            Ok(ignore_link(into, path))
        }
        How::Copy => copy(&from, &to, copying(&from, into)).map(|()| true),
    }
}

/// A `.gitignore` that says `node_modules/` leaves a link of that name
/// shown as a new file: the repository is told to leave it out, in its own
/// exclude file, which no commit carries. A line is only ever added to what
/// is there, whatever its bytes; a file that does not read is left alone.
/// Whether Git leaves the link out.
fn ignore_link(into: &Path, path: &str) -> bool {
    use std::io::Write;
    let ignored = git(into, &["check-ignore", "-q", "--no-index", "--", path], Duration::from_secs(5)).is_some();
    if ignored {
        return true;
    }
    let Some(common) = git(into, &["rev-parse", "--path-format=absolute", "--git-common-dir"], Duration::from_secs(5)) else { return false };
    let exclude = PathBuf::from(common.trim()).join("info").join("exclude");
    let line = format!("/{path}");
    let had = match fs::read(&exclude) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(_) => return false,
    };
    if had.split(|&b| b == b'\n').any(|known| known.trim_ascii() == line.as_bytes()) {
        return true;
    }
    let mut more = Vec::new();
    if !had.is_empty() && !had.ends_with(b"\n") {
        more.push(b'\n');
    }
    more.extend_from_slice(format!("# Linked into Moonship workspaces\n{line}\n").as_bytes());
    if fs::create_dir_all(exclude.parent().unwrap_or(&exclude)).is_err() {
        return false;
    }
    fs::OpenOptions::new().append(true).create(true).open(&exclude).and_then(|mut file| file.write_all(&more)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git_in(dir: &Path, args: &[&str]) {
        assert!(Command::new(crate::review::ship::which::git()).current_dir(dir).args(args).env("GIT_CONFIG_GLOBAL", "/dev/null").output().unwrap().status.success(), "{args:?}");
    }

    #[test]
    fn a_folder_brought_along_never_takes_the_place_of_one_there_nor_leaves_the_project() {
        let lab = std::env::temp_dir().join(format!("ms-bring-{}", std::process::id()));
        let main = lab.join("main");
        let into = lab.join("work");
        fs::create_dir_all(main.join("node_modules/pkg")).unwrap();
        fs::create_dir_all(main.join("cache")).unwrap();
        fs::write(main.join("node_modules/pkg/index.js"), "main").unwrap();
        fs::create_dir_all(into.join("node_modules")).unwrap();
        fs::write(into.join("node_modules/own.js"), "own").unwrap();
        // Already there: left as it is.
        bring(&main, &into, "node_modules", How::Copy).unwrap();
        assert_eq!(fs::read_to_string(into.join("node_modules/own.js")).unwrap(), "own");
        assert!(!into.join("node_modules/pkg").exists());
        // Copied whole where it was not.
        fs::create_dir_all(main.join("web/.venv/bin")).unwrap();
        fs::write(main.join("web/.venv/bin/python"), "py").unwrap();
        bring(&main, &into, "web/.venv", How::Copy).unwrap();
        assert_eq!(fs::read_to_string(into.join("web/.venv/bin/python")).unwrap(), "py");
        // A link out of the project is no folder of it.
        std::os::unix::fs::symlink("/", main.join("out")).unwrap();
        assert!(bring(&main, &into, "out", How::Copy).is_err());
        assert!(bring(&main, &into, "../main", How::Link).is_err());
        git_in(&into, &["init", "-q"]);
        bring(&main, &into, "cache", How::Link).unwrap();
        assert_eq!(fs::read_link(into.join("cache")).unwrap(), main.join("cache"));
        let _ = fs::remove_dir_all(&lab);
    }
}

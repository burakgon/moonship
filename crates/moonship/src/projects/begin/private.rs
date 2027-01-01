//! A file with a key in it that stayed behind on another computer, put where
//! it was in a clone of its project: for this user alone, never over a file
//! that is there and through no link, and only where Git leaves it out. Where
//! the clone does not say so itself, its own list on this computer does
//! (`.git/info/exclude`), and Git is asked again: a repository's own `!.env`
//! is stronger than that list.
use super::super::settings::shared_path;
use super::super::tools::{git_command, git_said, rewrite, run};
use crate::sys::document::{self, Sibling};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// So long one Git asked here has.
const WAIT: Duration = Duration::from_secs(10);
/// Said of one that Git would take into the next commit.
const COMMITS: &str = "this repository would commit it";
const FAILED: &str = "it could not be written";

/// Puts the file at `path` of the project in `folder`: none of it where this
/// says why not, in words that go on a sentence.
pub(crate) fn put(folder: &Path, path: &str, bytes: &[u8]) -> Result<(), &'static str> {
    if shared_path(path).is_err() || path.split('/').any(|part| part.eq_ignore_ascii_case(".git")) {
        return Err("it is no file of this project");
    }
    if folder.join(path).symlink_metadata().is_ok() {
        return Err("one is there already");
    }
    let listed = if left_out(folder, path)? { None } else { Some(leave_out(folder, path)?) };
    write(folder, path, bytes).inspect_err(|_| {
        if let Some((exclude, before)) = &listed {
            let _ = rewrite(exclude, before.as_bytes());
        }
    })
}

/// Whether Git, asked there, says that it leaves `path` out.
fn left_out(folder: &Path, path: &str) -> Result<bool, &'static str> {
    let mut command = git_command(folder).map_err(|_| "Git could not be asked about it")?;
    // By a name that is no pattern, whatever it begins with.
    command.args(["--no-literal-pathspecs", "check-ignore", "--quiet", "--"]).arg(format!("./{path}"));
    let said = run(&mut command, WAIT);
    // No is said with an empty word, and what went wrong in words.
    if said.ok { Ok(true) } else if said.err.trim().is_empty() { Ok(false) } else { Err("Git could not be asked about it") }
}

/// Has this computer's own list of the repository leave `path` out: the list,
/// and what it said before.
fn leave_out(folder: &Path, path: &str) -> Result<(PathBuf, String), &'static str> {
    let said = git_said(folder, &["rev-parse", "--git-path", "info/exclude"], WAIT);
    let exclude = folder.join(said.out.trim_end_matches('\n'));
    if !said.ok || said.out.trim().is_empty() {
        return Err(FAILED);
    }
    let before = match fs::read_to_string(&exclude) {
        Ok(before) => before,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(_) => return Err(FAILED),
    };
    let apart = if before.is_empty() || before.ends_with('\n') { "" } else { "\n" };
    let after = format!("{before}{apart}{}\n", pattern(path));
    if let Some(info) = exclude.parent() {
        let _ = fs::create_dir_all(info);
    }
    rewrite(&exclude, after.as_bytes()).map_err(|_| FAILED)?;
    match left_out(folder, path) {
        Ok(true) => Ok((exclude, before)),
        said => {
            let _ = rewrite(&exclude, before.as_bytes());
            Err(said.err().unwrap_or(COMMITS))
        }
    }
}

/// `path` as a line of such a list that means that one file.
fn pattern(path: &str) -> String {
    let mut line = String::from("/");
    for c in path.chars() {
        if matches!(c, '\\' | '*' | '?' | '[') {
            line.push('\\');
        }
        line.push(c);
    }
    // A space at the end counts for nothing by itself.
    if let Some(shorter) = line.strip_suffix(' ') {
        line = format!("{shorter}\\ ");
    }
    line
}

fn write(folder: &Path, path: &str, bytes: &[u8]) -> Result<(), &'static str> {
    let there = || -> std::io::Result<()> {
        let mut dir = document::folder(&folder.canonicalize()?)?;
        let mut parts = path.split('/');
        let name = parts.next_back().unwrap_or_default();
        for part in parts {
            dir = document::ensure_directory(&dir, part)?;
        }
        let file = Sibling::new(&dir)?;
        let mut writer = file.file();
        writer.write_all(bytes)?;
        writer.sync_all()?;
        file.publish(name)
    };
    there().map_err(|e| if e.kind() == std::io::ErrorKind::AlreadyExists { "one is there already" } else { FAILED })
}

/// Puts what `from` has at `path` into `to`, a new branch's folder of the
/// same repository, where nothing brought it along.
pub(super) fn along(from: &Path, to: &Path, path: &str) {
    if to != from && let Ok(bytes) = fs::read(from.join(path)) {
        let _ = put(to, path, &bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn git(folder: &Path, args: &[&str]) {
        let said = git_said(folder, args, WAIT);
        assert!(said.ok, "{args:?}: {}", said.err);
    }

    /// A repository of the test's own whose `.gitignore` says `ignored`.
    fn repository(name: &str, ignored: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("ms-private-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        git(&folder, &["init", "--quiet"]);
        fs::write(folder.join(".gitignore"), ignored).unwrap();
        folder.canonicalize().unwrap()
    }

    fn exclude(folder: &Path) -> String {
        fs::read_to_string(folder.join(".git/info/exclude")).unwrap_or_default()
    }

    #[test]
    fn a_private_file_is_there_for_this_user_alone_and_git_leaves_it_out() {
        let folder = repository("ignored", ".env\n");
        let before = exclude(&folder);
        assert_eq!(put(&folder, ".env", b"KEY=1\n"), Ok(()));
        assert_eq!(fs::read(folder.join(".env")).unwrap(), b"KEY=1\n");
        assert_eq!(fs::metadata(folder.join(".env")).unwrap().permissions().mode() & 0o777, 0o600);
        // The repository says so itself: nothing is added to the list here.
        assert_eq!(exclude(&folder), before);
        // One it does not leave out is, by its own path alone.
        for path in ["config/[odd] *.pem", "secrets/key ", "!top.pem"] {
            assert_eq!(put(&folder, path, b"key"), Ok(()), "{path}");
            assert!(folder.join(path).is_file(), "{path}");
        }
        assert!(exclude(&folder).starts_with(&before) && exclude(&folder).ends_with("/config/\\[odd] \\*.pem\n/secrets/key\\ \n/!top.pem\n"), "{}", exclude(&folder));
        fs::write(folder.join("config/o other.pem"), "").unwrap();
        let status = git_said(&folder, &["status", "--porcelain", "--untracked-files=all"], WAIT).out;
        assert_eq!(status, "?? .gitignore\n?? \"config/o other.pem\"\n");
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn one_the_repository_would_commit_or_that_is_there_or_leads_elsewhere_is_not_written() {
        let folder = repository("taken", "!.env\n");
        let before = exclude(&folder);
        // Its own list is stronger than the one here, which stays as it was.
        assert_eq!(put(&folder, ".env", b"KEY=1"), Err(COMMITS));
        assert!(!folder.join(".env").exists());
        assert_eq!(exclude(&folder), before);
        fs::write(folder.join("mine.pem"), "mine").unwrap();
        assert_eq!(put(&folder, "mine.pem", b"theirs"), Err("one is there already"));
        assert_eq!(fs::read_to_string(folder.join("mine.pem")).unwrap(), "mine");
        // A link in its way is followed nowhere.
        let elsewhere = repository("elsewhere", "");
        std::os::unix::fs::symlink(&elsewhere, folder.join("config")).unwrap();
        assert_eq!(put(&folder, "config/key.pem", b"key"), Err("Git could not be asked about it"));
        std::os::unix::fs::symlink(elsewhere.join("nothing"), folder.join("dangling.pem")).unwrap();
        assert_eq!(put(&folder, "dangling.pem", b"key"), Err("one is there already"));
        assert!(!elsewhere.join("key.pem").exists() && !elsewhere.join("nothing").exists());
        for path in ["../out.pem", "/etc/x.pem", ".git/config", "a/.GIT/x.pem", ""] {
            assert_eq!(put(&folder, path, b"key"), Err("it is no file of this project"), "{path}");
        }
        assert_eq!(exclude(&folder), before);
        for folder in [folder, elsewhere] {
            let _ = fs::remove_dir_all(folder);
        }
    }

    #[test]
    fn a_new_branch_gets_what_was_brought_and_nothing_else_brought_along() {
        let folder = repository("along", "");
        git(&folder, &["-c", "user.name=a", "-c", "user.email=a@example.com", "commit", "--quiet", "--allow-empty", "-m", "Start"]);
        let branch = folder.with_extension("branch");
        let _ = fs::remove_dir_all(&branch);
        git(&folder, &["worktree", "add", "--quiet", branch.to_str().unwrap()]);
        for path in [".env", "keys/deploy.pem"] {
            put(&folder, path, path.as_bytes()).unwrap();
        }
        fs::write(branch.join(".env"), "its own").unwrap();
        for path in [".env", "keys/deploy.pem", "none.pem"] {
            along(&folder, &branch, path);
        }
        assert_eq!(fs::read_to_string(branch.join(".env")).unwrap(), "its own");
        assert_eq!(fs::read_to_string(branch.join("keys/deploy.pem")).unwrap(), "keys/deploy.pem");
        assert!(!branch.join("none.pem").exists());
        assert_eq!(git_said(&branch, &["status", "--porcelain", "--untracked-files=all"], WAIT).out, "");
        for folder in [folder, branch] {
            let _ = fs::remove_dir_all(folder);
        }
    }
}

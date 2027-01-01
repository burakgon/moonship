//! Git and GitHub's `gh` as the parts of a project's page run them: never
//! with a terminal or a prompt, bounded in time, and what they print on
//! their error stream kept for the person only where it says why.
use crate::review::ship::which;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// What a program said: whether it ended well, its output, and the last
/// lines of its error stream, credentials taken out.
pub(crate) struct Said {
    pub ok: bool,
    pub out: String,
    pub err: String,
}

/// Git, with no hook, pager, colour or prompt, none of the `GIT_`
/// variables of whoever started Moonship, and no program of the
/// repository's own that a person did not allow: where its settings cannot
/// be read, the reason.
pub(crate) fn git_command(folder: &Path) -> Result<Command, &'static str> {
    let mut command = crate::review::ship::programs::git(folder)?;
    command.args(["--no-pager", "--no-optional-locks", "-c", "core.hooksPath=/dev/null", "-c", "color.ui=false", "-c", "core.fsmonitor=false"]);
    Ok(command)
}

/// Whether Git is on this computer. On a Mac the program is there from the
/// start and only asks for the developer's tools where those are not, in a
/// window of its own: so it is looked for in them, and not started.
pub(crate) fn has_git() -> bool {
    #[cfg(debug_assertions)]
    if std::env::var_os("MOONSHIP_TEST_WITHOUT_GIT").is_some() {
        return false;
    }
    let real = !cfg!(target_os = "macos") || which::developers().is_some();
    real && crate::sys::executable(Path::new(which::GIT))
}

/// The line that installs Git here, as a person runs it in a Terminal: empty
/// where none is known.
pub(crate) fn git_install() -> &'static str {
    if cfg!(target_os = "macos") {
        return "xcode-select --install";
    }
    let known = [("apt-get", "sudo apt-get install git"), ("dnf", "sudo dnf install git"), ("pacman", "sudo pacman -S git"), ("zypper", "sudo zypper install git"), ("apk", "sudo apk add git")];
    let there = |program: &str| ["/usr/bin", "/sbin", "/usr/sbin"].iter().any(|at| crate::sys::executable(&Path::new(at).join(program)));
    known.iter().find(|(program, _)| there(program)).map_or("", |(_, line)| line)
}

/// So many repositories of a project are asked together, each by one Git
/// after another.
const AT_ONCE: usize = 4;

/// What `one` says of each of `all`, in their order, a few at a time.
pub(super) fn each<T: Sync, A: Send>(all: &[T], one: impl Fn(&T) -> A + Sync) -> Vec<A> {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let next = AtomicUsize::new(0);
    let said: Mutex<Vec<(usize, A)>> = Mutex::new(Vec::with_capacity(all.len()));
    let watched = super::progress::current();
    std::thread::scope(|scope| {
        for _ in 0..all.len().min(AT_ONCE) {
            scope.spawn(|| {
                super::progress::helps(watched.clone());
                while let Some((at, item)) = Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|at| Some((at, all.get(at)?))) {
                    let answer = one(item);
                    said.lock().unwrap_or_else(|held| held.into_inner()).push((at, answer));
                }
            });
        }
    });
    let mut said = said.into_inner().unwrap_or_else(|held| held.into_inner());
    said.sort_unstable_by_key(|(at, _)| *at);
    said.into_iter().map(|(_, answer)| answer).collect()
}

/// Writes the file at `path` whole or not at all, for its user alone to
/// read: through a name of its own beside it, so that two writers at once
/// never put each other's half-written file in its place.
pub(crate) fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let folder = path.parent().ok_or_else(|| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
    let name = path.file_name().ok_or_else(|| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
    let mut seed = [0u8; 8];
    crate::sys::random(&mut seed)?;
    let mut own = std::ffi::OsString::from(".");
    own.push(name);
    own.push(format!(".{:016x}.partial", u64::from_le_bytes(seed)));
    let partial = folder.join(own);
    let written = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&partial).and_then(|mut file| file.write_all(bytes));
    let result = written.and_then(|()| crate::restore::place(&partial, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    result
}

/// The same for a file that a repository keeps of its own, such as its list of
/// what Git leaves out: with the rights that it has, and where it is a link the
/// one that this leads to.
pub(crate) fn rewrite(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let file = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let mode = file.metadata().map_or(0o644, |meta| meta.permissions().mode() & 0o777);
    crate::road::put_as(&file, bytes, mode)
}

/// What Git prints for `args` in `folder`, or none where it fails or takes
/// longer than `limit`.
pub(crate) fn git(folder: &Path, args: &[&str], limit: Duration) -> Option<String> {
    let mut command = git_command(folder).ok()?;
    command.args(args);
    let bytes = crate::review::capture(&mut command, None, limit, 4 << 20, false, "git").ok()?;
    String::from_utf8(bytes).ok()
}

/// The same, with what it said on its error stream when it fails.
pub(crate) fn git_said(folder: &Path, args: &[&str], limit: Duration) -> Said {
    let mut command = match git_command(folder) {
        Ok(command) => command,
        Err(reason) => return Said { ok: false, out: String::new(), err: reason.into() },
    };
    command.args(args);
    run(&mut command, limit)
}

/// `gh`, as the shipping of a workspace runs it: no prompt, no update
/// notice, no repository chosen by the folder it runs in.
/// None where it is not there, and an error where the login shell does not say
/// as whom it is run.
fn gh_command() -> Result<Option<Command>, crate::agents::environment::Silent> {
    let Some(program) = crate::agents::github_program()? else { return Ok(None) };
    let mut command = Command::new(program);
    command
        .current_dir("/")
        .env("PWD", "/")
        .env_remove("OLDPWD")
        .env("PATH", crate::agents::search_path())
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_TELEMETRY", "0")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .env("GH_NO_EXTENSION_UPDATE_NOTIFIER", "1")
        .env("NO_COLOR", "1")
        .env_remove("OSC7577_TOKEN");
    for key in ["GH_REPO", "GH_DEBUG", "GH_FORCE_TTY", "GH_PAGER", "PAGER", "CLICOLOR_FORCE", "GH_BROWSER", "BROWSER"] {
        command.env_remove(key);
    }
    for (key, _) in std::env::vars_os() {
        if key.as_encoded_bytes().starts_with(b"GIT_") || key.as_encoded_bytes().starts_with(b"MOONSHIP_") {
            command.env_remove(key);
        }
    }
    crate::agents::publishing_env(&mut command, true)?;
    Ok(Some(command))
}

/// What `gh` says for `args`, none where it is not there.
pub(crate) fn gh(args: &[&str], limit: Duration) -> Option<Said> {
    let mut command = match gh_command() {
        Ok(command) => command?,
        Err(silent) => return Some(Said { ok: false, out: String::new(), err: silent.into() }),
    };
    command.args(args);
    Some(run(&mut command, limit))
}

/// What is said of a program that did not end in time.
pub(crate) const LONG: &str = "It took too long and was stopped.";

/// All that `from` gives, no more than `most` of it kept, with whoever
/// watches how far this is hearing it as it comes.
fn all_of(mut from: impl std::io::Read, most: usize, watched: Option<(std::sync::Arc<super::progress::Watched>, String)>) -> Vec<u8> {
    let (mut bytes, mut rest, mut part) = (Vec::new(), Vec::new(), [0u8; 16 << 10]);
    while bytes.len() < most {
        match from.read(&mut part) {
            Ok(0) => break,
            Ok(n) => {
                bytes.extend_from_slice(&part[..n]);
                if let Some((one, of)) = &watched {
                    one.hears(of, &mut rest, &part[..n]);
                }
            }
            Err(why) if why.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    bytes
}

/// Runs `command` to its end or `limit`, its group ended then, and where it
/// is run for a workspace whose making was cancelled.
pub(crate) fn run(command: &mut Command, limit: Duration) -> Said {
    use std::os::unix::process::CommandExt;
    let failed = |why: &str| Said { ok: false, out: String::new(), err: why.to_owned() };
    let Ok(mut child) = command.process_group(0).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() else {
        return failed("The program could not be started.");
    };
    let watched = super::progress::current().map(|one| (one, command.get_current_dir().map(|dir| dir.display().to_string()).unwrap_or_default()));
    let (heard, says) = (watched.clone(), watched.clone());
    let (Some(out), Some(err)) = (child.stdout.take(), child.stderr.take()) else { return failed("The program could not be started.") };
    let outs = std::thread::spawn(move || all_of(out, 8 << 20, heard));
    let errs = std::thread::spawn(move || all_of(err, 1 << 20, says));
    let deadline = Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline && !watched.as_ref().is_some_and(|(one, _)| one.stopped()) => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = crate::sys::signal_group(child.id() as crate::sys::Pid, 9);
                let _ = child.wait();
                break None;
            }
        }
    };
    let out = String::from_utf8_lossy(&outs.join().unwrap_or_default()).into_owned();
    let err = String::from_utf8_lossy(&errs.join().unwrap_or_default()).into_owned();
    match status {
        Some(status) => Said { ok: status.success(), out, err: tail(&err) },
        None => failed(LONG),
    }
}

/// The last four lines that say something, without what may be a login.
pub(crate) fn tail(text: &str) -> String {
    let lines: Vec<String> = text
        .split(['\n', '\r'])
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("Cloning into") && !line.starts_with("hint:"))
        .map(super::address::without_credentials_in)
        .collect();
    let from = lines.len().saturating_sub(4);
    lines[from..].join(" ").chars().filter(|c| !c.is_control()).take(1000).collect()
}

/// A folder written as on its computer: `~`, `~/…` or a full path, with
/// the home of this computer for `~`.
pub(crate) fn expand(path: &str) -> Option<std::path::PathBuf> {
    let home = || std::env::var_os("HOME").map(std::path::PathBuf::from).filter(|home| home.is_absolute());
    let path = path.trim();
    if path.chars().any(char::is_control) || path.len() > 1024 {
        return None;
    }
    if path == "~" {
        return home();
    }
    if let Some(rest) = path.strip_prefix("~/") {
        return Some(home()?.join(rest));
    }
    path.starts_with('/').then(|| std::path::PathBuf::from(path))
}

/// A folder of this computer written from its home's `~` where it is under it.
pub(crate) fn tilde(path: &Path) -> String {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from).filter(|home| home.is_absolute());
    match home.as_deref().and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".into(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn no_more_than_four_are_asked_together_and_each_keeps_its_place() {
        let (now, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let all: Vec<usize> = (0..11).collect();
        let said = each(&all, |n| {
            most.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
            // The first ones take longest.
            std::thread::sleep(Duration::from_millis(12 - *n as u64));
            now.fetch_sub(1, Ordering::SeqCst);
            n * 2
        });
        assert_eq!(said, all.iter().map(|n| n * 2).collect::<Vec<_>>());
        assert_eq!(most.into_inner(), AT_ONCE);
        assert_eq!(each(&[] as &[usize], |n| *n), Vec::<usize>::new());
    }
}

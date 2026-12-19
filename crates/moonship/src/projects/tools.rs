//! Git and GitHub's `gh` as the parts of a project's page run them: never
//! with a terminal or a prompt, bounded in time, and what they print on
//! their error stream kept for the person only where it says why.
use std::io::Read;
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

/// Git, with no hook, pager, colour or prompt, and none of the `GIT_`
/// variables of whoever started Moonship.
pub(crate) fn git_command(folder: &Path) -> Command {
    let mut command = Command::new("/usr/bin/git");
    command
        .current_dir(folder)
        .args(["--no-pager", "--no-optional-locks", "-c", "core.hooksPath=/dev/null", "-c", "color.ui=false", "-c", "core.fsmonitor=false"])
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0");
    for (key, _) in std::env::vars_os() {
        if key.as_encoded_bytes().starts_with(b"GIT_") && key != "GIT_TERMINAL_PROMPT" {
            command.env_remove(key);
        }
    }
    command.env("GIT_TERMINAL_PROMPT", "0");
    command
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
    let written = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&partial).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()
    });
    let result = written.and_then(|()| std::fs::rename(&partial, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    result
}

/// What Git prints for `args` in `folder`, or none where it fails or takes
/// longer than `limit`.
pub(crate) fn git(folder: &Path, args: &[&str], limit: Duration) -> Option<String> {
    let mut command = git_command(folder);
    command.args(args);
    let bytes = crate::review::capture(&mut command, None, limit, 4 << 20, false, "git").ok()?;
    String::from_utf8(bytes).ok()
}

/// The same, with what it said on its error stream when it fails.
pub(crate) fn git_said(folder: &Path, args: &[&str], limit: Duration) -> Said {
    let mut command = git_command(folder);
    command.args(args);
    run(&mut command, limit)
}

/// `gh`, as the shipping of a workspace runs it: no prompt, no update
/// notice, no repository chosen by the folder it runs in.
pub(crate) fn gh_command() -> Option<Command> {
    let program = crate::agents::github_program()?;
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
    crate::agents::publishing_env(&mut command, true);
    Some(command)
}

/// What `gh` says for `args`, none where it is not there.
pub(crate) fn gh(args: &[&str], limit: Duration) -> Option<Said> {
    let mut command = gh_command()?;
    command.args(args);
    Some(run(&mut command, limit))
}

/// Runs `command` to its end or `limit`, its group ended then.
pub(crate) fn run(command: &mut Command, limit: Duration) -> Said {
    use std::os::unix::process::CommandExt;
    let failed = |why: &str| Said { ok: false, out: String::new(), err: why.to_owned() };
    let Ok(mut child) = command.process_group(0).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() else {
        return failed("The program could not be started.");
    };
    let (Some(mut out), Some(mut err)) = (child.stdout.take(), child.stderr.take()) else { return failed("The program could not be started.") };
    let outs = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = (&mut out).take(8 << 20).read_to_end(&mut bytes);
        bytes
    });
    let errs = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = (&mut err).take(1 << 20).read_to_end(&mut bytes);
        bytes
    });
    let deadline = Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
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
        None => failed("It took too long and was stopped."),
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

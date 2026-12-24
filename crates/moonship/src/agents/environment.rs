//! Only a launch reads startup files. Run them away from the Terminal,
//! before exec, in the process which will use the exports. A consultation
//! keeps one copy for all its turns. Nothing goes back to the Core.
use super::Paths;
use crate::claude::mods;
use crate::{cli, core, sys};
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::io::{self, Read};
use std::net::Shutdown;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

struct Login {
    path: OsString,
    exports: Vec<(OsString, OsString)>,
}

static LOGIN: OnceLock<Option<Login>> = OnceLock::new();

/// Only the worker explicitly contacting GitHub needs this lookup.
pub(crate) fn github_program() -> Option<PathBuf> {
    super::program_path("gh").or_else(|| {
        let login = LOGIN.get_or_init(probe).as_ref()?;
        std::env::split_paths(&login.path)
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join("gh"))
            .find(|file| sys::executable(file))
    })
}

/// Do not import arbitrary Git config, askpass, or repository overrides
/// from a login shell. Leave a forwarded SSH agent in place when present.
pub(crate) fn publishing_env(cmd: &mut Command, github: bool) {
    let Some(login) = LOGIN.get_or_init(probe).as_ref() else { return };
    for (key, value) in &login.exports {
        let wanted = if github {
            matches!(key.to_str(), Some("GH_TOKEN" | "GITHUB_TOKEN" | "GH_CONFIG_DIR"))
        } else {
            key == "SSH_AUTH_SOCK"
        };
        if wanted && std::env::var_os(key).is_none() {
            cmd.env(key, value);
        }
    }
    let inherited = super::search_path();
    let dirs = std::env::split_paths(&inherited).chain(std::env::split_paths(&login.path));
    if let Ok(path) = std::env::join_paths(dirs.filter(|dir| dir.is_absolute())) {
        cmd.env("PATH", path);
    }
}

/// The PATH a login shell has: what a terminal opened now looks in.
pub(crate) fn login_path() -> Option<OsString> {
    LOGIN.get_or_init(probe).as_ref().map(|login| login.path.clone())
}

/// A variable a login shell exports, as a Terminal opened now has it.
pub(crate) fn login_variable(name: &str) -> Option<OsString> {
    LOGIN.get_or_init(probe).as_ref()?.exports.iter().find(|(known, _)| known == name).map(|(_, value)| value.clone())
}

/// A variable as a Terminal opened now has it: as its shell exports it, but
/// for those that no startup file changes.
pub(crate) fn terminals_variable(name: &str) -> Option<OsString> {
    match LOGIN.get_or_init(probe) {
        Some(_) if !reserved(OsStr::new(name)) => login_variable(name),
        _ => std::env::var_os(name),
    }
}

/// Gives `command` all that a login shell exports, over what it has: for a
/// program that is started by one which was given next to nothing itself.
/// Without such a shell it finds at least the folders a Terminal looks in.
pub(crate) fn as_a_shell(command: &mut Command) {
    let login = LOGIN.get_or_init(probe).as_ref();
    let path = launch_path(Path::new(command.get_program()), login, &std::env::var_os("PATH").unwrap_or_default());
    command.envs(login.map(|login| login.exports.iter().map(|(name, value)| (name, value))).into_iter().flatten()).env("PATH", path);
}

/// Resume trusts only a bare name. Never run a path from a report.
pub fn resolve(agent: &str) -> Option<PathBuf> {
    LOGIN.get_or_init(probe).as_ref().and_then(|login| {
        std::env::split_paths(&login.path)
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join(agent))
            .find(|file| sys::executable(file))
    }).or_else(|| crate::directory::program(agent))
}

/// The shell does not choose the executable. In particular a workspace
/// must start exactly the file its worker and Core agreed on.
pub fn command(program: &Path) -> Command {
    let login = LOGIN.get_or_init(probe).as_ref();
    let mut cmd = Command::new(program);
    // Make the resulting settings available to the tab's integrations.
    cmd.env_clear().envs(std::env::vars_os().filter(|(key, _)| login.is_none() || reserved(key)));
    if let Some(login) = login {
        // The shell's startup files can unset a variable too. Only the launcher's own
        // bindings survive independently of what the shell exported.
        cmd.envs(login.exports.iter().map(|(k, v)| (k, v)));
        // And what the agent's own profile gave this Terminal, the last
        // word: its home, and so its login, is no shell's to change.
        let kept = std::env::var(crate::profiles::KEEP).unwrap_or_default();
        for name in kept.split(',').filter(|name| !name.is_empty() && !reserved(OsStr::new(name))) {
            match std::env::var_os(name) {
                Some(value) => cmd.env(name, value),
                None => cmd.env_remove(name),
            };
        }
        // The shell's own startup files may name the person's mods for
        // Claude Code: in a Terminal Moonship's stays beside them.
        if std::env::var_os("MOONSHIP_TERMINAL").is_some()
            && let Some(theirs) = cmd.get_envs().find(|(name, _)| *name == mods::NAMED).and_then(|(_, value)| value?.to_str())
            && let Some(all) = mods::named(theirs)
        {
            cmd.env(mods::NAMED, all);
        }
    }
    if let Ok(folder) = std::env::current_dir() {
        cmd.env("PWD", folder).env_remove("OLDPWD");
    }
    let inherited = std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into());
    cmd.env("PATH", launch_path(program, login, &inherited));
    cmd
}

fn launch_path(program: &Path, login: Option<&Login>, inherited: &OsStr) -> OsString {
    // The shell gets the original PATH, never a guess about node versions.
    // Keep additions like Moonship's own folder if the shell's startup files replace PATH.
    let path = login.map_or(inherited, |p| p.path.as_os_str());
    let mut dirs: Vec<_> = std::env::split_paths(path).collect();
    let outside = program.parent().filter(|p| !dirs.iter().any(|dir| dir == p));
    if let Some(dir) = outside {
        // A versioned npm install can be the only place that has node.
        dirs.push(dir.to_owned());
    }
    if login.is_some() {
        dirs.extend(std::env::split_paths(inherited));
    }
    if login.is_none() || outside.is_some() {
        dirs.extend_from_slice(Paths::default().extra());
    }
    let mut seen = HashSet::new();
    let unique = dirs.iter().filter(|dir| dir.is_absolute() && !dir.as_os_str().as_bytes().contains(&b':') && seen.insert(*dir));
    std::env::join_paths(unique).unwrap_or_default()
}

// Never let a startup file change which Terminal owns the process, give
// it another Terminal's token or move it out of its workspace.
fn reserved(name: &OsStr) -> bool {
    let Some(name) = name.to_str() else { return true };
    name.starts_with("MOONSHIP_") || core::foreign(name)
        || name.starts_with("SSH_") && name != "SSH_AUTH_SOCK"
        || matches!(name, "_" | "PWD" | "OLDPWD" | "SHLVL" | "SHELL" | "HOME" | "TERM" | "TERM_PROGRAM"
            | "TERM_PROGRAM_VERSION" | "COLORTERM" | "HISTFILE" | "SHELL_SESSION_ID")
}

fn probe() -> Option<Login> {
    let home = super::home_folder().filter(|p| p.is_absolute())?;
    let shell = cli::login_shell();
    // Use an external command in each shell. In particular nu exports
    // its list-valued PATH to external programs as a normal Unix PATH.
    // An interactive login bash closes extra descriptors. Give it EOF
    // on stdin and use only the reverse direction of that socket. This
    // keeps exports away from both output streams, even if redirected.
    let script = r#"/bin/sh -c 'test -S /dev/fd/0 && exec >&0 && printf "\000moonship-start\000" && /usr/bin/env -0 && printf "\000moonship-end\000"'"#;
    let script = match shell.rsplit('/').next()? {
        "nu" => format!("^{script}; exit"),
        name if name == "fish" || crate::resume::posix(&shell) => format!("exec {script}"),
        _ => return None,
    };
    if std::env::var_os("MOONSHIP_SHELL_PROBE").is_some() {
        return None;
    }
    let mut cmd = Command::new(shell);
    for (name, _) in std::env::vars_os() {
        if name.as_bytes().starts_with(b"MOONSHIP_") {
            cmd.env_remove(name);
        }
    }
    let (receive, send) = UnixStream::pair().ok()?;
    receive.shutdown(Shutdown::Write).ok()?;
    cmd.args(["-i", "-l", "-c", &script])
        .current_dir(home)
        .env_remove("PWD")
        .env_remove("OLDPWD")
        .env("HISTFILE", "/dev/null")
        .env("MOONSHIP_SHELL_PROBE", "1")
        .stdin(OwnedFd::from(send))
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = cli::detached(&mut cmd).ok()?;
    drop(cmd);
    sys::provider_group(child.id() as sys::Pid);
    let output = read(&mut child, receive, Duration::from_secs(3));
    if output.is_none() {
        // A grandchild may be holding the socket after the shell exited.
        // Keep the leader unreaped until we have signalled the whole group.
        let _ = sys::signal_group(child.id() as sys::Pid, sys::SIGKILL);
        let _ = child.wait();
    }
    sys::provider_group(0);
    parse(&output?)
}

fn read(child: &mut std::process::Child, mut stream: UnixStream, timeout: Duration) -> Option<Vec<u8>> {
    stream.set_nonblocking(true).ok()?;
    let deadline = Instant::now() + timeout;
    let mut output = Vec::new();
    let mut buf = [0; 16384];
    while Instant::now() < deadline {
        match stream.read(&mut buf) {
            Ok(0) => {
                if let Some(status) = child.try_wait().ok()? {
                    return Some(if status.success() { output } else { Vec::new() });
                }
            }
            Ok(n) => {
                if output.len() + n > 1 << 20 {
                    return None;
                }
                output.extend_from_slice(&buf[..n]);
                continue;
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
            Err(_) => return None,
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    None
}

fn parse(bytes: &[u8]) -> Option<Login> {
    let mut fields = bytes.split(|b| *b == 0).skip(1);
    fields.find(|field| *field == b"moonship-start")?;
    let mut path = None;
    let mut exports = Vec::new();
    for entry in fields.by_ref() {
        if entry.is_empty() {
            break;
        }
        let eq = entry.iter().position(|b| *b == b'=')?;
        let name = OsStr::from_bytes(&entry[..eq]);
        let value = OsStr::from_bytes(&entry[eq + 1..]);
        if name == "PATH" && std::env::split_paths(value).any(|dir| dir.is_absolute()) {
            path = Some(value.to_owned());
        } else if !name.is_empty() && !reserved(name) {
            exports.push((name.to_owned(), value.to_owned()));
        }
    }
    if fields.next()? != b"moonship-end" {
        return None;
    }
    fields.next()?; // The closing NUL must have arrived too.
    Some(Login { path: path?, exports })
}

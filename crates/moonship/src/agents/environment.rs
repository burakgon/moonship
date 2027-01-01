//! Only a launch reads startup files. Run them away from the Terminal,
//! before exec, in the process which will use the exports. A consultation
//! keeps one copy for all its turns. Nothing goes back to the Core.
//!
//! What the shell exports says which account an agent is signed in with, and
//! with which keys. So that it did not answer is never taken for that it has
//! nothing to say: whoever asked is told so ([`Silent`]), starts nothing, and
//! it is asked again.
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
use std::sync::{Mutex, OnceLock, TryLockError};
use std::time::{Duration, Instant};

/// How long whatever starts something waits for the login shell. While a
/// computer starts, a person's own takes that long as well.
const STARTS: Duration = Duration::from_secs(30);
/// How long one waits that only looks something up, as others wait for it.
const LOOKS: Duration = Duration::from_secs(3);
/// How long after one that did not answer nobody who only looks asks another.
const PAUSE: Duration = Duration::from_secs(20);
/// Between two tries within that time, where one could not even be started.
const AGAIN: Duration = Duration::from_millis(250);

struct Login {
    path: OsString,
    exports: Vec<(OsString, OsString)>,
}

/// What a login shell answered. That one did not is never kept here.
static LOGIN: OnceLock<Login> = OnceLock::new();

/// The last one that gave no answer: when, and whether another one may, as it
/// was only too slow. Whoever asks holds this, so that it is one at a time.
static UNTOLD: Mutex<Option<(Instant, bool)>> = Mutex::new(None);

/// The login shell did not answer, so that nobody knows what a Terminal opened
/// now has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Silent;

/// What a person reads where something was not started for that.
pub(crate) const SILENT: &str = "Your login shell did not answer in time. It says which accounts and keys are yours, so nothing was started without it. Try again in a moment.";

impl From<Silent> for String {
    fn from(_: Silent) -> String {
        SILENT.into()
    }
}

/// In a build for tests how long a start waits, in milliseconds.
#[cfg(debug_assertions)]
const TEST_STARTS: &str = "MOONSHIP_TEST_SHELL_MS";

/// How long a start waits, as a test may have it shorter.
pub(crate) fn starts() -> Duration {
    #[cfg(debug_assertions)]
    if let Some(said) = std::env::var(TEST_STARTS).ok().and_then(|ms| ms.parse().ok()) {
        return Duration::from_millis(said);
    }
    STARTS
}

/// Who asks: one that starts something, as a person wants it now, or one that
/// only looks, and would otherwise be held up each time.
#[derive(Clone, Copy, PartialEq, Eq)]
enum For {
    Start,
    Look,
}

/// What the login shell exports. None where this computer has none that can be
/// asked, or one that ends without saying it, as where a startup file becomes
/// another program: then it is the same each time, and all there is is what
/// this process has.
fn login(who: For) -> Result<Option<&'static Login>, Silent> {
    login_within(who, if who == For::Start { starts() } else { LOOKS })
}

fn login_within(who: For, most: Duration) -> Result<Option<&'static Login>, Silent> {
    if let Some(login) = LOGIN.get() {
        return Ok(Some(login));
    }
    let until = Instant::now() + most;
    let mut untold = loop {
        match UNTOLD.try_lock() {
            Ok(untold) => break untold,
            Err(TryLockError::Poisoned(untold)) => break untold.into_inner(),
            Err(TryLockError::WouldBlock) if Instant::now() < until => std::thread::sleep(Duration::from_millis(5)),
            Err(TryLockError::WouldBlock) => return Err(Silent),
        }
    };
    // Another one asked meanwhile.
    if let Some(login) = LOGIN.get() {
        return Ok(Some(login));
    }
    if let Some((_, silent)) = untold.filter(|(at, silent)| at.elapsed() < PAUSE && !(*silent && who == For::Start)) {
        return if silent { Err(Silent) } else { Ok(None) };
    }
    let said = loop {
        match probe(until) {
            Said::NotNow if Instant::now() + AGAIN < until => std::thread::sleep(AGAIN),
            said => break said,
        }
    };
    *untold = None;
    match said {
        Said::All(login) => Ok(Some(LOGIN.get_or_init(|| login))),
        Said::Nothing => {
            *untold = Some((Instant::now(), false));
            Ok(None)
        }
        Said::NotNow => {
            *untold = Some((Instant::now(), true));
            Err(Silent)
        }
    }
}

/// What a Terminal opened now has, as its login shell says it: none of its own
/// where there is none that can be asked.
#[derive(Clone, Copy)]
pub(crate) struct Shell(Option<&'static Login>);

impl Shell {
    /// The PATH it has.
    pub(crate) fn path(self) -> Option<OsString> {
        self.0.map(|login| login.path.clone())
    }

    /// A variable that it exports.
    pub(crate) fn exports(self, name: &str) -> Option<OsString> {
        self.0?.exports.iter().find(|(known, _)| known == name).map(|(_, value)| value.clone())
    }

    /// A variable as a Terminal has it: as its shell exports it, but for those
    /// that no startup file changes.
    pub(crate) fn variable(self, name: &str) -> Option<OsString> {
        match self.0 {
            Some(_) if !reserved(OsStr::new(name)) => self.exports(name),
            _ => std::env::var_os(name),
        }
    }
}

/// The login shell, for whoever is about to start something by what it says.
pub(crate) fn answers() -> Result<Shell, Silent> {
    login(For::Start).map(Shell)
}

/// The same for whoever only looks something up.
pub(crate) fn shell() -> Result<Shell, Silent> {
    login(For::Look).map(Shell)
}

/// Only the worker explicitly contacting GitHub needs this lookup.
pub(crate) fn github_program() -> Result<Option<PathBuf>, Silent> {
    if let Some(program) = super::program_path("gh") {
        return Ok(Some(program));
    }
    let path = shell()?.path().unwrap_or_default();
    Ok(std::env::split_paths(&path).filter(|dir| dir.is_absolute()).map(|dir| dir.join("gh")).find(|file| sys::executable(file)))
}

/// Do not import arbitrary Git config, askpass, or repository overrides
/// from a login shell. Leave a forwarded SSH agent in place when present.
/// It says as whom GitHub is asked: without its answer nobody is.
pub(crate) fn publishing_env(cmd: &mut Command, github: bool) -> Result<(), Silent> {
    let Some(login) = login(For::Start)? else { return Ok(()) };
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
    Ok(())
}

/// The PATH a login shell has: what a terminal opened now looks in. None as
/// well while it does not answer.
pub(crate) fn login_path() -> Option<OsString> {
    shell().ok()?.path()
}

/// Gives `command` all that a login shell exports, over what it has: for a
/// program that is started by one which was given next to nothing itself.
/// Without such a shell it finds at least the folders a Terminal looks in.
pub(crate) fn as_a_shell(command: &mut Command) -> Result<(), Silent> {
    let login = login(For::Start)?;
    let path = launch_path(Path::new(command.get_program()), login, &std::env::var_os("PATH").unwrap_or_default());
    command.envs(login.map(|login| login.exports.iter().map(|(name, value)| (name, value))).into_iter().flatten()).env("PATH", path);
    Ok(())
}

/// Resume trusts only a bare name. Never run a path from a report.
pub fn resolve(agent: &str) -> Option<PathBuf> {
    login(For::Look).ok().flatten().and_then(|login| {
        std::env::split_paths(&login.path)
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join(agent))
            .find(|file| sys::executable(file))
    }).or_else(|| crate::directory::program(agent))
}

/// The shell does not choose the executable. In particular a workspace
/// must start exactly the file its worker and Core agreed on. An error is a
/// shell that did not answer: without it the program could be in another
/// account.
pub(crate) fn command(program: &Path) -> Result<Command, Silent> {
    Ok(with(program, login(For::Start)?))
}

/// The same for whoever starts nothing and only reads what it would be given.
pub(crate) fn given(program: &Path) -> Result<Command, Silent> {
    Ok(with(program, login(For::Look)?))
}

fn with(program: &Path, login: Option<&Login>) -> Command {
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

/// What came of asking a login shell.
enum Said {
    All(Login),
    /// There is none that can be asked, or it ended and had not said it.
    Nothing,
    /// It had no time to answer, was ended, or could not be started just now.
    NotNow,
}

fn probe(until: Instant) -> Said {
    let Some(mut cmd) = asking() else { return Said::Nothing };
    let Ok((receive, send)) = UnixStream::pair() else { return Said::NotNow };
    if receive.shutdown(Shutdown::Write).and_then(|()| receive.set_nonblocking(true)).is_err() {
        return Said::NotNow;
    }
    cmd.stdin(OwnedFd::from(send));
    let started = cli::detached(&mut cmd);
    drop(cmd);
    let mut child = match started {
        Ok(child) => child,
        // A shell that is not there any more will not be in a moment either.
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied) => return Said::Nothing,
        Err(_) => return Said::NotNow,
    };
    sys::provider_group(child.id() as sys::Pid);
    let output = read(&mut child, receive, until);
    sys::provider_group(0);
    output.map_or(Said::NotNow, |output| parse(&output).map_or(Said::Nothing, Said::All))
}

/// The command that has the login shell say what it exports: none where there
/// is none that Moonship knows how to ask.
fn asking() -> Option<Command> {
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
    cmd.args(["-i", "-l", "-c", &script])
        .current_dir(home)
        .env_remove("PWD")
        .env_remove("OLDPWD")
        .env("HISTFILE", "/dev/null")
        .env("MOONSHIP_SHELL_PROBE", "1")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Some(cmd)
}

/// What the shell `child` wrote, once it ended: nothing where it failed. None
/// where it had to be ended, or another one did that.
fn read(child: &mut std::process::Child, mut stream: UnixStream, until: Instant) -> Option<Vec<u8>> {
    let (mut output, mut buf) = (Vec::new(), [0; 16384]);
    let mut more = |output: &mut Vec<u8>| loop {
        match stream.read(&mut buf) {
            Ok(0) => return true,
            Ok(n) => output.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return true,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return false,
        }
        // More than any shell exports is no answer.
        if output.len() > 1 << 20 {
            output.clear();
            return false;
        }
    };
    while Instant::now() < until {
        // What it wrote is all there once it has ended. What it began may
        // live on and keep the socket open: nobody waits for that.
        let Ok(ended) = child.try_wait() else { return Some(Vec::new()) };
        let reads = more(&mut output);
        if let Some(status) = ended {
            return status.code().map(|code| if code == 0 { output } else { Vec::new() });
        }
        if !reads {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    // A grandchild may be holding the socket after the shell exited.
    // Keep the leader unreaped until we have signalled the whole group.
    let _ = sys::signal_group(child.id() as sys::Pid, sys::SIGKILL);
    let _ = child.wait();
    (Instant::now() < until).then(Vec::new)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alone::alone_with;
    use std::os::unix::fs::PermissionsExt;

    /// A person's zsh that says which account Claude Code is signed in with,
    /// after it did `first`.
    fn a_shell(dir: &Path, first: &str) {
        let shell = dir.join("zsh");
        let says = format!("#!/bin/sh\n{first}\nexport CLAUDE_CONFIG_DIR=\"$HOME/work\"\nfor last; do :; done\neval \"$last\"\n");
        std::fs::write(&shell, says).unwrap();
        std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// One that takes `seconds` the first time, as while a computer starts, and
    /// is quick from then on.
    fn slow_once(seconds: u32) -> String {
        format!("[ -e \"$HOME/warm\" ] || {{ : > \"$HOME/warm\"; sleep {seconds}; }}")
    }

    fn account(command: Result<Command, Silent>) -> Result<Option<OsString>, Silent> {
        Ok(command?.get_envs().find(|(name, _)| *name == "CLAUDE_CONFIG_DIR").and_then(|(_, value)| value.map(OsStr::to_owned)))
    }

    #[test]
    fn an_agent_starts_as_the_account_the_login_shell_says() {
        alone_with("zsh", |dir| {
            a_shell(dir, "");
            assert_eq!(account(command(Path::new("/bin/true"))), Ok(Some(dir.join("work").into())));
        });
    }

    #[test]
    fn an_agent_does_not_start_as_another_account_while_the_login_shell_is_slow() {
        alone_with("zsh", |dir| {
            a_shell(dir, &slow_once(4));
            assert_eq!(account(command(Path::new("/bin/true"))), Ok(Some(dir.join("work").into())));
        });
    }

    #[test]
    fn a_login_shell_that_was_slow_once_is_asked_again() {
        alone_with("zsh", |dir| {
            a_shell(dir, &slow_once(4));
            let work = Some(OsString::from(dir.join("work")));
            // Who only looks waits no longer than before, and is not told that
            // there is none.
            assert!(shell().is_err());
            assert_eq!(answers().unwrap().variable("CLAUDE_CONFIG_DIR"), work);
            assert_eq!(shell().unwrap().variable("CLAUDE_CONFIG_DIR"), work);
        });
    }

    #[test]
    fn a_login_shell_that_does_not_answer_is_no_answer_and_leaves_nothing_behind() {
        alone_with("zsh", |dir| {
            a_shell(dir, "echo $$ > \"$HOME/asked\"; sleep 600");
            let short = Duration::from_millis(600);
            assert_eq!(login_within(For::Start, short).err(), Some(Silent));
            let asked = || std::fs::read_to_string(dir.join("asked")).ok().and_then(|pid| pid.trim().parse::<sys::Pid>().ok());
            let first = asked();
            assert!(first.is_none_or(|pid| sys::process(pid).is_none()), "it still runs");
            // Nobody who only looks asks another for a while; who starts
            // something does.
            assert!(shell().is_err() && asked() == first);
            a_shell(dir, "");
            assert!(shell().is_err());
            assert_eq!(account(command(Path::new("/bin/true"))), Ok(Some(dir.join("work").into())));
        });
    }

    /// Of these there is nothing to wait for: what this process has is all.
    #[test]
    fn a_login_shell_that_ends_without_saying_it_is_no_silence() {
        alone_with("zsh", |dir| {
            a_shell(dir, "exit 0");
            assert_eq!(account(command(Path::new("/bin/true"))), Ok(std::env::var_os("CLAUDE_CONFIG_DIR")));
        });
    }

    #[test]
    fn a_shell_that_cannot_be_asked_is_no_silence() {
        alone_with("other", |_| assert!(answers().is_ok_and(|shell| shell.path().is_none())));
    }

    #[test]
    fn a_login_shell_that_was_ended_did_not_answer() {
        alone_with("zsh", |dir| {
            a_shell(dir, "kill -9 $$");
            assert_eq!(login_within(For::Start, Duration::from_millis(600)).err(), Some(Silent));
        });
    }
}

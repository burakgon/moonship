//! A desktop on Linux starts each app in a unit of systemd's, a
//! `app-NAME-….scope` or `app-NAME@….service`, and what the app begins is in
//! it too. Such a unit is what is ended as a whole: by systemd-oomd where
//! memory runs out, by Quit Application in KDE's System Monitor, by
//! `systemctl --user stop`. (Force Quit of GNOME's and KDE's windows ends the
//! window's process alone.) What is begun here has a scope of its own beside
//! the app's, which goes with its last process: nothing is installed.
//!
//! A log-out ends neither where the person's services linger, and both where
//! they do not.

use crate::apart::{PATIENCE, ends_well};
use crate::runtime::Runtime;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

/// Whether a process whose `/proc/PID/cgroup` says this is in an app's unit.
/// One that was begun over SSH or at a console is in none that is ended so.
fn of_an_app(cgroup: &str) -> bool {
    cgroup.lines().filter_map(|line| line.splitn(3, ':').nth(2)).any(|path| path.split('/').any(|unit| unit.starts_with("app-")))
}

pub fn begin(_: &Runtime, exe: &Path, words: &[&str], log: &Path, name: &str) -> bool {
    if !crate::apart::asked() && !std::fs::read_to_string("/proc/self/cgroup").is_ok_and(|cgroup| of_an_app(&cgroup)) {
        return false;
    }
    let Ok(log) = std::fs::File::options().create(true).append(true).open(log) else { return false };
    let Ok(errors) = log.try_clone() else { return false };
    let mut command = Command::new("systemd-run");
    command.args(["--user", "--scope", "--quiet", "--collect", "--slice=app.slice", &format!("--unit=moonship-{name}"), "--"]);
    command.arg(exe).arg("apart").args(words).stdin(Stdio::null()).stdout(log).stderr(errors);
    // It goes on as the command, in the scope, where it could make one.
    ends_well(crate::cli::detached(&mut command), Instant::now() + PATIENCE)
}

pub fn apart(words: &[&str]) -> io::Result<()> {
    let begun = crate::sys::detached(Command::new(crate::beside::own()?).args(words).stdin(Stdio::null()))?;
    crate::apart::once_begun(begun, words.first().copied().unwrap_or_default())
}

#[test]
fn an_app_of_the_desktops_is_told_from_a_shell_over_ssh_and_from_a_scope_beside_it() {
    const USER: &str = "0::/user.slice/user-1000.slice/user@1000.service/app.slice";
    for app in ["app-gnome-moonship-4242.scope", "app-com.bgnresearch.moonship@e2a2b339.service", "app-org.kde.konsole-77.scope/tab(80).scope"] {
        assert!(of_an_app(&format!("{USER}/{app}\n")), "{app}");
    }
    for other in ["/moonship-keeper.4242.0.scope", "/dbus.socket", ""] {
        assert!(!of_an_app(&format!("{USER}{other}\n")), "{other}");
    }
    assert!(!of_an_app("0::/user.slice/user-1000.slice/session-69108.scope\n") && !of_an_app("0::/\n") && !of_an_app(""));
    // The older way of the kernel's, each kind on a line of its own.
    assert!(of_an_app("12:pids:/user.slice\n1:name=systemd:/user.slice/user-1000.slice/user@1000.service/app.slice/app-gnome-moonship-4242.scope\n"));
}

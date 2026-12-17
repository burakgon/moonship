//! A Mac has a session for the person logged in at it, and others in the
//! background, as for each SSH connection. In those the login keychain is
//! locked: Claude Code, which keeps its sign-in there, asks to sign in
//! again, and Git for a password. Programs are in their Keeper's session
//! for as long as it lives, so one that is started from the background, as
//! from another computer, goes into the person's own, where the App's is.
//! Only launchd starts programs there, from a job, which is taken away
//! again at once: nothing is installed, and nothing starts with the Mac.

use crate::runtime::Runtime;
use crate::sys;
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Starts the Keeper of `runtime` in the session of the person logged in at
/// this Mac, where this process is not in it and somebody is. Whether one
/// answers now; if not, the caller starts it as its own.
pub fn start_keeper(runtime: &Runtime, exe: &Path) -> bool {
    // "Background" over SSH, and "Aqua" in a person's own session.
    if launchctl(&["managername"]).is_none_or(|name| name.trim() == "Aqua") {
        return false;
    }
    // Two that start one at the same time each have their own job, and the
    // second Keeper finds the first.
    let label = format!("com.bgnresearch.moonship.keeper.{}", std::process::id());
    let person = format!("gui/{}", sys::uid());
    let file = runtime.dir.join(format!("{label}.plist"));
    let job = job(&label, exe, &runtime.log(), std::env::vars_os().filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?))));
    let begun = write_private(&file, &job).is_ok() && launchctl(&["bootstrap", &person, &file.to_string_lossy()]).is_some();
    let _ = std::fs::remove_file(&file);
    if !begun {
        return false;
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    let answers = loop {
        match UnixStream::connect(runtime.socket()) {
            Ok(_) => break true,
            Err(_) if Instant::now() > deadline => break false,
            Err(_) => std::thread::sleep(Duration::from_millis(2)),
        }
    };
    // The Keeper went on in a process of its own, which the job leaves be.
    launchctl(&["bootout", &format!("{person}/{label}")]);
    answers
}

/// What `launchctl` says, if it does what it is asked.
fn launchctl(words: &[&str]) -> Option<String> {
    let out = Command::new("/bin/launchctl").args(words).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn write_private(file: &Path, text: &str) -> io::Result<()> {
    let _ = std::fs::remove_file(file);
    std::fs::File::options().write(true).create_new(true).mode(0o600).open(file)?.write_all(text.as_bytes())
}

/// The job. Of the environment only what says where things are: a job can be
/// looked at by others on this Mac, and a Terminal's shell reads the
/// person's own files anyway. The session has its own SSH agent.
fn job(label: &str, exe: &Path, log: &Path, environment: impl Iterator<Item = (String, String)>) -> String {
    const PLACES: [&str; 7] = ["HOME", "PATH", "SHELL", "USER", "LOGNAME", "TMPDIR", "LANG"];
    let plain = |text: &str| text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let named: String = environment
        .filter(|(name, _)| PLACES.contains(&name.as_str()) || name.starts_with("LC_") || name.starts_with("MOONSHIP_"))
        .filter(|(name, value)| !name.chars().chain(value.chars()).any(char::is_control))
        .map(|(name, value)| format!("<key>{}</key><string>{}</string>", plain(&name), plain(&value)))
        .collect();
    let (exe, log) = (plain(&exe.to_string_lossy()), plain(&log.to_string_lossy()));
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>{label}</string>
<key>ProgramArguments</key><array><string>{exe}</string><string>keeper</string></array>
<key>EnvironmentVariables</key><dict>{named}</dict>
<key>StandardOutPath</key><string>{log}</string>
<key>StandardErrorPath</key><string>{log}</string>
<key>RunAtLoad</key><true/>
<key>AbandonProcessGroup</key><true/>
<key>ProcessType</key><string>Interactive</string>
</dict></plist>
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_job_runs_the_keeper_with_what_says_where_things_are_and_no_secret() {
        let environment = [
            ("HOME", "/Users/ada & eve"),
            ("LC_CTYPE", "UTF-8"),
            ("MOONSHIP_RUNTIME_DIR", "/private/tmp/<r>"),
            ("SSH_AUTH_SOCK", "/private/tmp/agent"),
            ("ANTHROPIC_API_KEY", "secret"),
            ("PATH", "/bin\u{1b}"),
        ];
        let job = job("a.b", Path::new("/Users/ada & eve/moonship"), Path::new("/private/tmp/<r>/core.log"), environment.map(|(n, v)| (n.to_owned(), v.to_owned())).into_iter());
        let mut reader = Command::new("/usr/bin/plutil").args(["-convert", "json", "-r", "-o", "-", "-"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        reader.stdin.take().unwrap().write_all(job.as_bytes()).unwrap();
        let read = String::from_utf8(reader.wait_with_output().unwrap().stdout).unwrap().replace("\\/", "/");
        for wanted in [r#""HOME" : "/Users/ada & eve""#, r#""LC_CTYPE" : "UTF-8""#, r#""MOONSHIP_RUNTIME_DIR" : "/private/tmp/<r>""#, r#""/Users/ada & eve/moonship""#, r#""keeper""#, r#""StandardErrorPath" : "/private/tmp/<r>/core.log""#] {
            assert!(read.contains(wanted), "{wanted} in {read}");
        }
        assert!(!read.contains("SSH_AUTH_SOCK") && !read.contains("secret") && !read.contains("PATH\" : \"/bin"), "{read}");
    }
}

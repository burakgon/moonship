//! A Terminal closed ends everything its session started (0.31): a job in a
//! group of its own as well as its first program, one that ignores the
//! hangup by the kill after it; what left the session is left alone.
use super::*;

fn alive(pid: &str) -> bool {
    Command::new("kill").args(["-0", pid]).stderr(Stdio::null()).status().unwrap().success()
}

fn gone_within(pid: &str, within: Duration) {
    let deadline = Instant::now() + within;
    while alive(pid) {
        assert!(Instant::now() < deadline, "{pid} is still there after its Terminal closed");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The number a shell wrote into `file`, once it has.
fn written(file: &std::path::Path) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(pid) = std::fs::read_to_string(file).ok().map(|t| t.trim().to_owned()).filter(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit())) {
            return pid;
        }
        assert!(Instant::now() < deadline, "nothing written to {}", file.display());
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_terminal_closed_ends_a_job_its_shell_put_in_a_group_of_its_own_and_leaves_what_left_the_session() {
    let ms = Moonship::new();
    let (job, away) = (ms.dir.join("job.pid"), ms.dir.join("away.pid"));
    // A job control shell: the stand-in listener in a group of its own, and
    // one that left the session, as a daemon does.
    let script = format!(
        "set -m; sleep 1000 & echo $! > '{}'; perl -e 'use POSIX; exit if fork; POSIX::setsid() or die; open F, \">\", $ARGV[0]; print F $$; close F; exec \"sleep\", \"1001\"' '{}'; exec cat",
        job.display(),
        away.display()
    );
    let id = ms.open(&["sh", "-c", &script]);
    let (job, away) = (written(&job), written(&away));
    // The job is in a group of its own, which 0.30's hangup missed.
    let group = String::from_utf8(Command::new("ps").args(["-o", "pgid=", "-p", &job]).output().unwrap().stdout).unwrap();
    assert_eq!(group.trim(), job, "the job is not in a group of its own");
    std::thread::sleep(Duration::from_millis(300));
    assert!(alive(&job) && alive(&away));
    ms.ok(&["close", &id]);
    gone_within(&job, Duration::from_secs(5));
    // What left the session stays, and is the test's to end.
    std::thread::sleep(Duration::from_millis(1500));
    let stayed = alive(&away);
    let _ = Command::new("kill").args(["-9", &away]).status();
    assert!(stayed, "a process that left the session was ended");
}

#[test]
fn a_terminal_closed_while_its_program_ignores_the_hangup_ends_it_by_the_kill() {
    let ms = Moonship::new();
    let file = ms.dir.join("deaf.pid");
    // In the front, in a group of its own as a job control shell puts it,
    // and deaf to the hangup.
    let script = format!("set -m; sh -c \"trap '' HUP; echo \\$\\$ > '{}'; exec sleep 1000\"; exec cat", file.display());
    let id = ms.open(&["sh", "-c", &script]);
    let deaf = written(&file);
    std::thread::sleep(Duration::from_millis(300));
    ms.ok(&["close", &id]);
    // The hangup does nothing to it; the kill a second later does.
    std::thread::sleep(Duration::from_millis(500));
    assert!(alive(&deaf), "ended before the grace");
    gone_within(&deaf, Duration::from_secs(5));
}

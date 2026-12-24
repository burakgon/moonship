//! A Terminal closed ends everything its session started (0.31): a job in a
//! group of its own as well as its first program, one that ignores the
//! hangup by the kill after it; what left the session is left alone, and
//! whatever never was of it.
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

/// What `ps` tells of process `pid` under the name `what`.
fn told_by_ps(what: &str, pid: &str) -> String {
    let out = Command::new("ps").args(["-o", &format!("{what}="), "-p", pid]).output().unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

#[test]
fn a_terminal_closed_ends_a_job_its_shell_put_in_a_group_of_its_own_and_leaves_what_left_the_session() {
    let ms = Moonship::new();
    // Closed by the Keeper that opened it, and by the one that took it over
    // in a Handoff, which was told what program began the session.
    for taken_over in [false, true] {
        let (job, away) = (ms.dir.join(format!("job-{taken_over}.pid")), ms.dir.join(format!("away-{taken_over}.pid")));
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
        assert_eq!(told_by_ps("pgid", &job), job, "the job is not in a group of its own");
        std::thread::sleep(Duration::from_millis(300));
        if taken_over {
            ms.install_update();
            ms.ok(&["handoff"]);
        }
        assert!(alive(&job) && alive(&away));
        ms.ok(&["close", &id]);
        gone_within(&job, Duration::from_secs(5));
        // What left the session stays, and is the test's to end.
        std::thread::sleep(Duration::from_millis(1500));
        let stayed = alive(&away);
        let _ = Command::new("kill").args(["-9", &away]).status();
        assert!(stayed, "a process that left the session was ended");
    }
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

/// Its program ended, a Terminal has no session left to end. A job that
/// `nohup` keeps past the end of its shell stays, as after `exit` in any
/// terminal; and so does a program that had left the session and made the
/// terminal its own once that was free.
#[test]
fn a_terminal_closed_once_its_program_ended_leaves_the_job_that_program_left_and_who_took_its_terminal_since() {
    let ms = Moonship::new();
    let (job, away) = (ms.dir.join("job.pid"), ms.dir.join("away.pid"));
    // The second waits until the shell is gone, and the terminal no
    // session's. It hears no hangup, as the kernel sends its own to whoever
    // has a terminal that goes.
    const TAKES: &str = r#"use POSIX; $SIG{HUP} = "IGNORE"; exit if fork; POSIX::setsid() or die; my ($shell, $tty, $file) = @ARGV;
        select undef, undef, undef, 0.02 while kill 0, $shell; open STDIN, "+<", $tty or die; ioctl STDIN, $^O eq "darwin" ? 0x20007461 : 0x540e, 0;
        open F, ">", $file; print F $$; close F; exec "sleep", "1001""#;
    let script = format!(
        "nohup sh -c 'echo $$ > \"$1\"; exec sleep 1000' sh '{job}' > /dev/null 2>&1 & while [ ! -s '{job}' ]; do sleep 0.01; done; perl -e '{TAKES}' $$ \"$(tty)\" '{away}'; exit 3",
        job = job.display(),
        away = away.display()
    );
    let id = ms.open(&["sh", "-c", &script]);
    assert_eq!(ms.exit_code(&id), Some(3));
    let (job, away) = (written(&job), written(&away));
    let tty = told_by_ps("tty", &away);
    ms.ok(&["close", &id]);
    // Longer than a program that hears no hangup has until it is killed.
    std::thread::sleep(Duration::from_millis(1500));
    let stayed = [&job, &away].map(|pid| alive(pid));
    let _ = Command::new("kill").args(["-9", &job, &away]).status();
    assert!(!tty.starts_with('?'), "it did not get the terminal");
    assert_eq!(stayed, [true, true], "the job, and who took the terminal");
}

/// Runs `script` in a container, on the terminal there that has the number
/// `number`: a container counts its terminals from 0 again, and its
/// programs, those of the person who runs it, are seen from outside. None
/// where this computer lets nobody make one.
#[cfg(target_os = "linux")]
pub(super) fn in_a_container(ms: &Moonship, number: &str, script: &str) -> Option<Child> {
    // Each terminal has the lowest number that is free. The last is given to
    // a session of its own, and this waits for what runs there. All of the
    // computer's together have a limit: at it, it waits until one is free.
    const ON_ITS_TERMINAL: &str = r#"use POSIX; my ($wanted, @program) = @ARGV; my ($number, @held) = (-1);
        while ($number < $wanted) {
            my $held; until (open $held, "+<", "/dev/pts/ptmx") { $!{ENOSPC} or die "no terminal: $!"; select undef, undef, undef, 0.05 }
            push @held, $held; my ($locked, $told) = (pack("i", 0), pack("I", 0));
            ioctl($held, 0x40045431, $locked) && ioctl($held, 0x80045430, $told) or die "no terminal: $!"; $number = unpack "I", $told;
        }
        defined(my $child = fork) or die;
        if (!$child) { POSIX::setsid(); open STDIN, "+<", "/dev/pts/$wanted" or die "terminal $wanted: $!"; open STDOUT, ">&STDIN"; open STDERR, ">&STDIN"; exec @program; }
        waitpid $child, 0; exit 1;"#;
    let run = |program: &[&str]| {
        let container = ["--user", "--map-root-user", "--mount", "--pid", "--fork", "--kill-child", "sh", "-c", "mount -t devpts -o newinstance,ptmxmode=666 devpts /dev/pts && exec \"$@\"", "sh"];
        ms.command_from("unshare".as_ref(), &[&container[..], program].concat()).stdin(Stdio::null()).stdout(Stdio::null()).spawn()
    };
    if !run(&["true"]).and_then(|mut tried| tried.wait()).is_ok_and(|tried| tried.success()) {
        eprintln!("NOT RUN: this computer gives a person no container (unshare --user --mount --pid)");
        return None;
    }
    Some(run(&["perl", "-e", ON_ITS_TERMINAL, number, "sh", "-c", script]).unwrap())
}

/// Opens a Terminal: its id, and the number of the terminal it is on, N of
/// `/dev/pts/N`.
#[cfg(target_os = "linux")]
pub(super) fn numbered(ms: &Moonship) -> (String, String) {
    let file = ms.dir.join("number");
    let id = ms.open(&["sh", "-c", &format!("tty | tr -cd 0-9 > '{}'; exec sleep 1000", file.display())]);
    let number = written(&file);
    (id, number)
}

#[cfg(target_os = "linux")]
#[test]
fn a_terminal_closed_leaves_a_program_in_a_container_whose_own_terminal_has_the_same_number() {
    let ms = Moonship::new();
    let (id, number) = numbered(&ms);
    let ready = ms.dir.join("ready");
    let Some(mut container) = in_a_container(&ms, &number, &format!("tty > '{}'; exec sleep 1000", ready.display())) else { return };
    let deadline = Instant::now() + Duration::from_secs(60);
    while std::fs::read_to_string(&ready).ok().is_none_or(|told| told.trim() != format!("/dev/pts/{number}")) {
        assert!(Instant::now() < deadline && container.try_wait().unwrap().is_none(), "no program on terminal {number} of a container");
        std::thread::sleep(Duration::from_millis(20));
    }
    ms.ok(&["close", &id]);
    std::thread::sleep(Duration::from_millis(1500));
    let ended = container.try_wait().unwrap();
    let _ = (container.kill(), container.wait());
    assert!(ended.is_none(), "it ended as Terminal {id}, on number {number} here, was closed");
}

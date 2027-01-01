//! The Keeper holds every program a person runs. Whatever becomes of its next
//! version and of its Core, they go on (ADR-0092).
use super::*;
use std::os::unix::net::UnixStream;
use std::path::Path;

/// The program itself, for a script in its place to go on as.
fn real(ms: &Moonship) -> PathBuf {
    let real = ms.dir.join("moonship.real");
    if !real.exists() {
        program::place(&real, 1);
    }
    real
}

/// Installs a next version that agrees to take over, as it is asked that with
/// two words, and runs `then`, lines of sh, where it begins: `$1` says as what.
fn next(ms: &Moonship, then: &str) {
    let real = real(ms);
    ms.install(format!("#!/bin/sh\nif [ \"$#\" = 1 ]; then\n{then}\nfi\nexec '{}' \"$@\"\n", real.display()).as_bytes());
}

/// The steps of a handoff, by what the next version is run as in each: asked
/// whether it can go on as the Core and as the Keeper, tried as the Keeper,
/// then it is the Keeper, is asked once more as the Core, and is the Core.
const STEPS: [&str; 6] = ["asked as the Core", "asked as the Keeper", "tried as the Keeper", "begun as the Keeper", "asked as the Core again", "begun as the Core"];

/// Installs a next version that runs `then`, lines of sh, as it comes to
/// `step`, one of `STEPS`, and only that once. Its shell waits for whatever
/// ends, and so collects a Core that ended before it is the Keeper.
fn next_at(ms: &Moonship, step: usize, then: &str) {
    let (real, steps) = (real(ms), ms.dir.join("steps"));
    ms.install(
        format!(
            "#!/bin/sh\ncase $1 in core|keeper)\n  echo >> '{0}'\n  if [ \"$(wc -l < '{0}')\" -eq {1} ]; then\n{then}\n  fi;;\nesac\nexec '{2}' \"$@\"\n",
            steps.display(),
            step + 1,
            real.display(),
        )
        .as_bytes(),
    );
}

/// A program that runs in a Terminal: the Terminal, and its process.
fn job(ms: &Moonship) -> (String, String) {
    let id = ms.open(&["sh", "-c", "echo $$ > \"$HOME/job\"; echo ready; exec cat"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"ready"));
    let pid = std::fs::read_to_string(ms.dir.join("home/job")).unwrap().trim().to_owned();
    assert!(still_running(&pid));
    (id, pid)
}

/// Whether process `pid` still runs a while later: for that long it is not to
/// end, as it would with its Keeper.
fn goes_on(pid: &str) -> bool {
    let until = Instant::now() + Duration::from_secs(2);
    while still_running(pid) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(30));
    }
    still_running(pid)
}

fn keeper(ms: &Moonship) -> String {
    std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap()
}

/// Whether a Core answers `moonship layout`, run from `binary`, with what is open.
/// Where none is found, `moonship status` has nothing to say and ends well.
fn answers(ms: &Moonship, binary: &Path) -> bool {
    let mut layout = ms.command_from(binary, &["layout"]).stdout(Stdio::piped()).spawn().unwrap();
    let ended = comes(|| layout.try_wait().unwrap().is_some());
    let _ = layout.kill();
    let said = layout.wait_with_output().unwrap();
    ended && said.status.success() && String::from_utf8_lossy(&said.stdout).contains("tab ")
}

/// How long a Core may take until it serves, how long it has to serve then to
/// have come up, and how long its Keeper rests where nothing helps, in
/// milliseconds: for the Keeper that is started from now on.
fn times(ms: &Moonship, within: u64, serves: u64, rests: u64) {
    std::fs::write(ms.dir.join("rise"), format!("{within} {serves} {rests}")).unwrap();
}

fn connected(ms: &Moonship) -> UnixStream {
    let socket = UnixStream::connect(ms.dir.join("run/core.sock")).unwrap();
    socket.set_read_timeout(Some(PATIENCE)).unwrap();
    socket
}

/// What the Core says that it is: its version, and then why, where it is not
/// the one that was to run or did not begin as ever.
fn what_runs(ms: &Moonship) -> Vec<String> {
    let mut core = connected(ms);
    core.write_all(&[1, 0, 0, 0, 69]).unwrap();
    let (_, said) = read_frame(&mut core);
    String::from_utf8(said[4..].to_vec()).unwrap().lines().map(str::to_owned).collect()
}

/// Installs a next version, 99.0.0, that falls as often as it begins as the
/// Core from the handoff on. It can begin as the Keeper.
fn next_falls(ms: &Moonship) {
    next_falls_after(ms, ":");
}

/// The same, which runs `first`, a line of sh, before it falls the first time.
fn next_falls_after(ms: &Moonship, first: &str) {
    let (broken, falls) = (ms.dir.join("broken"), ms.dir.join("falls"));
    write_program(
        &broken,
        format!("#!/bin/sh\n[ \"$1\" = --version ] && exec echo 'moonship 99.0.0'\necho \"$MOONSHIP_CORE_FALLS\" >> '{}'\nexit 1\n", falls.display()).as_bytes(),
    );
    // The next Keeper goes on from the program itself, and that is this one
    // from then on.
    next(ms, &format!("if [ \"$1\" = core ]; then {first}; mv '{}' '{}'; exit 1; fi", broken.display(), real(ms).display()));
}

/// Of each of those Cores how many it was told that fell before it, if that.
/// The first one fell in the handoff itself, and is not among them.
fn falls(ms: &Moonship) -> Vec<String> {
    std::fs::read_to_string(ms.dir.join("falls")).unwrap_or_default().lines().map(str::to_owned).collect()
}

#[test]
fn a_next_keeper_that_cannot_begin_after_it_agreed_costs_no_program() {
    let ms = Moonship::new();
    let (id, pid) = job(&ms);
    let before = keeper(&ms);
    for (then, why) in [("echo 'no such library' >&2; exit 1", "no such library"), ("exec sleep 600", "did not answer in time")] {
        next(&ms, &format!("if [ \"$1\" = keeper ]; then {then}; fi"));
        let answer = ms.run(&["handoff"]);
        assert!(goes_on(&pid), "the program ended with its Keeper: {answer:?}");
        assert!(!answer.status.success(), "{answer:?}");
        assert!(String::from_utf8_lossy(&answer.stderr).contains(why), "{answer:?}");
        assert_eq!(keeper(&ms), before);
    }
    ms.ok(&["write", &id, "still here\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().filter(|row| **row == "still here").count() == 2);
}

#[test]
fn a_next_version_that_refuses_at_any_step_leaves_all_as_it_was() {
    std::thread::scope(|all| {
        // It is the Keeper, and the Core, in the steps that are left out.
        for step in [0, 1, 2, 4] {
            all.spawn(move || {
                let ms = Moonship::new();
                let (_, pid) = job(&ms);
                let (before, core) = (keeper(&ms), ms.core_pid());
                next_at(&ms, step, "echo 'not today' >&2; exit 1");
                let answer = ms.run(&["handoff"]);
                let at = STEPS[step];
                assert!(!answer.status.success() && String::from_utf8_lossy(&answer.stderr).contains("not today"), "{at}: {answer:?}");
                assert!(goes_on(&pid), "{at}: the program ended with its Keeper");
                assert_eq!((keeper(&ms), ms.core_pid()), (before, core), "{at}");
                assert!(ms.ok(&["layout"]).contains("tab "), "{at}");
            });
        }
    });
}

/// A Core can end in the middle of an update too. A Mac refuses to set the
/// buffers of a socket whose other end is gone (EINVAL), as the next Keeper
/// does with its link to the Core, and that ended it with every program.
#[test]
fn a_core_that_ends_at_any_step_of_a_handoff_costs_no_program() {
    std::thread::scope(|all| {
        for (step, at) in STEPS.iter().enumerate() {
            all.spawn(move || {
                let ms = Moonship::new();
                let (id, pid) = job(&ms);
                let core = ms.core_pid();
                next_at(&ms, step, &format!("echo > \"$HOME/ended\"; kill -9 {}; sleep 0.2", core.trim()));
                let answer = ms.run(&["handoff"]);
                assert!(ms.dir.join("home/ended").exists(), "{at}: the Core was never ended: {answer:?}");
                assert!(goes_on(&pid), "{at}: the program ended with its Keeper: {answer:?}");
                assert!(ms.ok(&["layout"]).contains("tab "), "{at}");
                assert_ne!(ms.core_pid(), core, "{at}");
                ms.ok(&["write", &id, "still here\r"]);
                ms.wait_for_screen(&id, |rows| rows.iter().filter(|row| **row == "still here").count() == 2);
            });
        }
    });
}

/// What an update puts in place falls at every start, and the program before
/// it stands beside it still, as the updaters leave it.
#[test]
fn a_next_version_whose_core_falls_at_every_start_is_followed_by_the_version_before() {
    let ms = Moonship::new();
    times(&ms, 60_000, 60_000, 60_000);
    let (id, pid) = job(&ms);
    let keeper_was = keeper(&ms);
    let aside = ms.dir.join("before/moonship");
    std::fs::create_dir_all(aside.parent().unwrap()).unwrap();
    std::fs::rename(ms.dir.join("moonship"), &aside).unwrap();
    next_falls(&ms);
    let answer = ms.run(&["handoff"]);
    assert!(!answer.status.success(), "{answer:?}");
    let built: &Path = env!("CARGO_BIN_EXE_moonship").as_ref();
    assert!(comes(|| answers(&ms, built)), "the program runs on, and nobody reaches it: {:?}", falls(&ms));
    assert!(still_running(&pid));
    // Each way three times at the most.
    assert_eq!(falls(&ms), ["", "", "3", "4", "5"]);

    // Whoever asks is told why it is not the one that was installed, and the
    // person is without asking. What brings new ones by itself reads it.
    let why = format!("Moonship 99.0.0 could not start on this computer, so Moonship {} runs in its place.", version!());
    assert_eq!(what_runs(&ms), [version!(), &why]);
    assert_eq!(std::fs::read_to_string(ms.dir.join("state/fell")).unwrap(), "99.0.0\n");
    assert!(comes(|| std::fs::read(ms.dir.join("state/notifications")).is_ok_and(|told| String::from_utf8_lossy(&told).contains("Moonship 99.0.0 could not start"))));

    // And it goes on as the next one that comes, which takes the place of the
    // one that fell and not its own.
    let next = ms.dir.join("repaired");
    program::place(&next, 2);
    std::fs::rename(&next, real(&ms)).unwrap();
    let core = ms.core_pid();
    let out = ms.build_command(&["handoff"]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!((keeper(&ms), ms.core_pid()), (keeper_was, core));
    let noted = std::fs::read_to_string(ms.dir.join("state/before")).unwrap();
    assert_eq!(noted.lines().collect::<Vec<_>>(), [version!(), &aside.canonicalize().unwrap().display().to_string()]);
    let out = ms.build_command(&["write", &id, "still here\r"]).output().unwrap();
    assert!(out.status.success() && still_running(&pid), "{out:?}");
}

/// The computer is too busy to have the version before answer within five
/// seconds, just as it is asked whether it can go on with what is here.
#[test]
fn a_version_before_that_did_not_answer_is_asked_again_before_the_next_start() {
    let ms = Moonship::new();
    times(&ms, 60_000, 60_000, 1_000);
    let (id, pid) = job(&ms);
    let (aside, busy) = (ms.dir.join("before/moonship"), ms.dir.join("busy"));
    std::fs::create_dir_all(aside.parent().unwrap()).unwrap();
    std::fs::rename(ms.dir.join("moonship"), &aside).unwrap();
    let asked_first = format!("[ \"$2\" = --check-handoff ] && mkdir '{}.once' 2> /dev/null", busy.display());
    write_program(&busy, format!("#!/bin/sh\nif {asked_first}; then exec sleep 60; fi\nexec '{}' \"$@\"\n", env!("CARGO_BIN_EXE_moonship")).as_bytes());
    // By then the Core of before has noted where its program stands.
    next_falls_after(&ms, &format!("[ ! -e '{0}' ] || mv -f '{0}' '{1}'", busy.display(), aside.display()));
    let answer = ms.run(&["handoff"]);
    assert!(comes(|| answers(&ms, env!("CARGO_BIN_EXE_moonship").as_ref())), "nobody reaches the program that runs on: {:?}, {answer:?}", falls(&ms));
    assert!(ms.dir.join("busy.once").exists(), "it answered at once");
    assert_eq!(falls(&ms), ["", "", "3", "4", "5"]);
    assert_eq!(what_runs(&ms).len(), 2, "{:?}", what_runs(&ms));
    let out = ms.build_command(&["write", &id, "still here\r"]).output().unwrap();
    assert!(out.status.success() && still_running(&pid), "{out:?}");
}

/// There is no version before, as its file is gone.
#[test]
fn where_no_way_helps_the_program_is_begun_again_now_and_then() {
    let ms = Moonship::new();
    times(&ms, 60_000, 60_000, 1_000);
    let (_, pid) = job(&ms);
    next_falls(&ms);
    ms.run(&["handoff"]);
    assert!(comes(|| falls(&ms).len() >= 7), "{:?}", falls(&ms));
    assert_eq!(falls(&ms)[..7], ["", "", "3", "4", "5", "6", "7"]);
    let (so_far, since) = (falls(&ms).len(), Instant::now());
    std::thread::sleep(Duration::from_millis(2_500));
    assert!(falls(&ms).len() - so_far <= since.elapsed().as_secs() as usize + 1, "it is begun in a loop");
    // Another one in its place is begun as if nothing had been.
    let next = ms.dir.join("repaired");
    program::place(&next, 2);
    std::fs::rename(&next, real(&ms)).unwrap();
    assert!(comes(|| answers(&ms, env!("CARGO_BIN_EXE_moonship").as_ref())));
    assert_eq!(what_runs(&ms).first().map(String::as_str), Some(version!()));
    assert!(still_running(&pid));
}

#[test]
fn a_core_that_hangs_at_any_step_of_a_handoff_is_ended_and_another_serves() {
    std::thread::scope(|all| {
        // In the first one its Keeper knows of nothing yet.
        for (step, at) in STEPS.iter().enumerate().skip(1) {
            all.spawn(move || {
                let ms = Moonship::new();
                times(&ms, 5_000, 60_000, 60_000);
                let (id, pid) = job(&ms);
                let core = ms.core_pid();
                next_at(&ms, step, &format!("echo > \"$HOME/hung\"; kill -STOP {}", core.trim()));
                let answer = ms.run(&["handoff"]);
                assert!(ms.dir.join("home/hung").exists(), "{at}: the Core never hung: {answer:?}");
                assert!(still_running(&pid), "{at}: the program ended: {answer:?}");
                assert!(ms.ok(&["layout"]).contains("tab "), "{at}");
                assert_ne!(ms.core_pid(), core, "{at}");
                ms.ok(&["write", &id, "still here\r"]);
                ms.wait_for_screen(&id, |rows| rows.iter().filter(|row| **row == "still here").count() == 2);
            });
        }
    });
}

/// The Keeper of the next version waits to hear of a Core that serves, and this
/// one never became the next.
#[test]
fn a_core_that_cannot_follow_its_keeper_goes_on_serving() {
    let ms = Moonship::new();
    times(&ms, 3_000, 60_000, 60_000);
    let (_, pid) = job(&ms);
    let core = ms.core_pid();
    next_at(&ms, 4, "echo 'not today' >&2; exit 1");
    let answer = ms.run(&["handoff"]);
    assert!(!answer.status.success() && String::from_utf8_lossy(&answer.stderr).contains("could not follow: the new version refused the handoff: not today"), "{answer:?}");
    std::thread::sleep(Duration::from_secs(6));
    assert!(ms.ok(&["layout"]).contains("tab "));
    assert!(still_running(&pid));
    assert_eq!(ms.core_pid(), core);
}

#[test]
fn cores_that_end_soon_after_they_serve_have_fallen_and_one_that_goes_on_serving_has_come_up() {
    let ms = Moonship::new();
    times(&ms, 60_000, 3_000, 60_000);
    let (_, pid) = job(&ms);
    let end = || {
        let core = ms.core_pid();
        assert!(Command::new("kill").args(["-9", core.trim()]).status().unwrap().success());
        assert!(comes(|| ms.core_pid() != core));
        assert!(ms.ok(&["layout"]).contains("tab "));
    };
    assert_eq!(what_runs(&ms), [version!()]);
    // Three in a row, however busy the computer is.
    assert!(comes(|| {
        end();
        what_runs(&ms).len() > 1
    }));
    let said = what_runs(&ms);
    assert!(said[1].starts_with("Moonship's engine ended ") && said[1].ends_with(" times in a row before this one came up."), "{said:?}");
    std::thread::sleep(Duration::from_secs(5));
    end();
    assert_eq!(what_runs(&ms), [version!()]);
    assert!(still_running(&pid));
}

/// It is there already, and runs here after all.
#[test]
fn a_version_that_comes_up_after_all_has_not_fallen() {
    let ms = Moonship::new();
    let fell = ms.dir.join("state/fell");
    std::fs::create_dir_all(fell.parent().unwrap()).unwrap();
    std::fs::write(&fell, "0.1.0\n").unwrap();
    ms.open(&["cat"]);
    assert_eq!(what_runs(&ms), [version!()]);
    assert!(comes(|| !fell.exists()));
}

/// A Keeper may have only so many files open, and each Terminal takes some for
/// as long as it lives.
#[test]
fn terminals_leave_their_keeper_what_the_next_core_and_the_next_version_need() {
    let ms = Moonship::new();
    let first = ms.command_from("/bin/sh".as_ref(), &["-c", "ulimit -n 64; exec \"$0\" open -- cat", ms.dir.join("moonship").to_str().unwrap()]).output().unwrap();
    assert!(first.status.success(), "{first:?}");
    let (_, pid) = job(&ms);
    let refused = (0..64).any(|_| {
        let id = ms.open(&["sh", "-c", "echo ready; exec cat"]);
        let mut refused = false;
        ms.wait_for_screen(&id, |rows| {
            refused = rows.iter().any(|row| row.contains("Too many open files"));
            refused || rows.contains(&"ready")
        });
        refused
    });
    assert!(refused);
    let (keeper_was, core) = (keeper(&ms), ms.core_pid());
    assert!(Command::new("kill").args(["-9", core.trim()]).status().unwrap().success());
    assert!(comes(|| ms.core_pid() != core), "the programs run on, and no Core comes up again");
    assert!(ms.ok(&["layout"]).contains("tab "));
    ms.ok(&["handoff"]);
    assert!(still_running(&pid));
    assert_eq!(keeper(&ms), keeper_was);
}

/// The releases have 99.0.0, as in the test in which that comes.
#[test]
fn a_version_that_fell_does_not_come_again_by_itself_and_another_does() {
    std::thread::scope(|all| {
        for (fell, comes_again) in [("99.0.0", false), ("98.0.0", true)] {
            all.spawn(move || {
                let ms = Moonship::new();
                let lone = alone(&ms);
                std::fs::write(&lone.1, include_str!("../data/alone/servers.txt")).unwrap();
                std::fs::write(ms.dir.join("looks-after"), "100").unwrap();
                std::fs::create_dir_all(ms.dir.join("state")).unwrap();
                std::fs::write(ms.dir.join("state/fell"), format!("{fell}\n")).unwrap();
                run_alone(&ms, &lone, &["open", "--", "cat"]);
                let kept = || std::fs::read_to_string(ms.dir.join("state/updates")).unwrap_or_default();
                // When it looked, in seconds since 1970.
                assert!(comes(|| kept().contains(r#""looked":1"#)), "{fell}: {}", kept());
                let now = || String::from_utf8(ms.command_from(&lone.0, &["--version"]).output().unwrap().stdout).unwrap();
                if comes_again {
                    assert!(comes(|| now() == "moonship 99.0.0\n"), "{fell}: {}", kept());
                } else {
                    std::thread::sleep(Duration::from_secs(1));
                    assert!(!kept().contains("99.0.0"), "{fell}: {}", kept());
                    assert!(now().contains(version!()), "{}", now());
                }
            });
        }
    });
}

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
/// Core. It can begin as the Keeper.
fn next_falls(ms: &Moonship) {
    next_falls_after(ms, ":");
}

/// The same, which runs `first`, a line of sh, each time before it falls.
fn next_falls_after(ms: &Moonship, first: &str) {
    next(
        ms,
        &format!(
            "case $1 in --version) echo 'moonship 99.0.0'; exit;; core) {first}; echo \"$MOONSHIP_CORE_FALLS\" >> '{}'; exit 1;; esac",
            ms.dir.join("falls").display()
        ),
    );
}

/// Puts the program itself in the place of what is installed.
fn repaired(ms: &Moonship) {
    let next = ms.dir.join("repaired");
    program::place(&next, 2);
    std::fs::rename(&next, ms.dir.join("moonship")).unwrap();
}

/// Of each of those Cores how many it was told that fell before it, if that.
/// The first one fell in the handoff itself.
fn falls(ms: &Moonship) -> Vec<String> {
    std::fs::read_to_string(ms.dir.join("falls")).unwrap_or_default().lines().map(str::to_owned).collect()
}

/// What the Keeper and its Cores wrote down of it.
fn said(ms: &Moonship) -> String {
    std::fs::read_to_string(ms.dir.join("run/core.log")).unwrap_or_default()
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
    // A Mac looks through a program that it does not know before it begins it,
    // for longer than the Keeper takes to look again.
    assert!(ms.command_from(&real(&ms), &["--version"]).output().unwrap().status.success());
    std::fs::rename(ms.dir.join("moonship"), &aside).unwrap();
    // It took a while to put the next one there, and the Keeper told of where
    // its program went by then.
    assert!(comes(|| goes_on_from(&ms, Some(&aside))));
    next_falls(&ms);
    let answer = ms.run(&["handoff"]);
    assert!(!answer.status.success(), "{answer:?}");
    let built: &Path = env!("CARGO_BIN_EXE_moonship").as_ref();
    assert!(comes(|| answers(&ms, built)), "the program runs on, and nobody reaches it: {:?}\n{}", falls(&ms), said(&ms));
    assert!(still_running(&pid));
    // Each way three times at the most.
    assert_eq!(falls(&ms), ["", "", "", "3", "4", "5"]);

    // Whoever asks is told why it is not the one that was installed, and the
    // person is without asking. What brings new ones by itself reads it.
    let why = format!("Moonship 99.0.0 could not start on this computer, so Moonship {} runs in its place.", version!());
    assert_eq!(what_runs(&ms), [version!(), &why]);
    assert_eq!(std::fs::read_to_string(ms.dir.join("state/fell")).unwrap(), "99.0.0\n");
    assert!(comes(|| std::fs::read(ms.dir.join("state/notifications")).is_ok_and(|told| String::from_utf8_lossy(&told).contains("Moonship 99.0.0 could not start"))));

    // And it goes on as the next one that comes, which takes the place of the
    // one that fell and not its own.
    repaired(&ms);
    let core = ms.core_pid();
    let out = ms.build_command(&["handoff"]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!((keeper(&ms), ms.core_pid()), (keeper_was, core));
    let noted = std::fs::read_to_string(ms.dir.join("state/before")).unwrap();
    assert_eq!(noted.lines().collect::<Vec<_>>(), [version!(), &aside.canonicalize().unwrap().display().to_string()]);
    let out = ms.build_command(&["write", &id, "still here\r"]).output().unwrap();
    assert!(out.status.success() && still_running(&pid), "{out:?}");
}

/// Three Terminals, as a person arranges them: one with a name, which comes
/// first, two beside each other, and one in a row without a project. What
/// `moonship layout` says of them, and the process that runs in one.
fn arranged(ms: &Moonship) -> (String, String) {
    let (a, pid) = job(ms);
    let (b, c) = (ms.open(&["cat"]), ms.open(&["cat"]));
    ms.ok(&["join", &c, &a, "left"]);
    ms.ok(&["rename", &b, "first of all"]);
    ms.ok(&["move", &b, "0"]);
    let folder = ms.dir.join("home/letters");
    std::fs::create_dir(&folder).unwrap();
    ms.ok(&["projects", "temp", folder.to_str().unwrap()]);
    let was = ms.ok(&["layout"]);
    assert!(was.starts_with(&format!("tab {b}\nsplit row({c}:1,{a}:1)\ntab ")), "{was}");
    (was, pid)
}

/// What `moonship` says to `args`, by the program that cargo built: the one
/// that is installed is another.
fn says(ms: &Moonship, args: &[&str]) -> String {
    let out = ms.command_from(env!("CARGO_BIN_EXE_moonship").as_ref(), args).output().unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Installs a next version, 99.0.0, that notes each time it begins as the Core,
/// as one of those of `next_falls`, and is as it should be but for `then`, a
/// line of sh.
fn next_is_noted(ms: &Moonship, then: &str) {
    next(ms, &format!("case $1 in --version) echo 'moonship 99.0.0'; exit;; core) echo \"$MOONSHIP_CORE_FALLS\" >> '{}'; {then};; esac", ms.dir.join("falls").display()));
}

/// Waits for one more Core than `so_far` that serves, and tells how many that
/// makes.
fn another_serves(ms: &Moonship, so_far: usize) -> usize {
    assert!(comes(|| falls(ms).len() > so_far && says(ms, &["layout"]).contains("tab ")), "after {so_far}: {:?}", falls(ms));
    falls(ms).len()
}

/// Whether the name that a person gave is in the file that brings the tabs back.
fn keeps_the_name(ms: &Moonship, file: &str) -> bool {
    std::fs::read(ms.dir.join("state").join(file)).is_ok_and(|bytes| bytes.windows(12).any(|at| at == b"first of all"))
}

/// The next version serves, and ends at the first thing that a window asks of
/// it, with the layout and without. So it was not for that, and whoever serves
/// after it has all of it again: which tab is called what, stands where and is
/// in which row, also of work without a project.
#[test]
fn whoever_serves_after_a_version_that_fell_has_every_name_and_split_again() {
    std::thread::scope(|all| {
        for then in ["the version before", "another one in its place", "itself, as what ended it has passed"] {
            all.spawn(move || {
                let ms = Moonship::new();
                times(&ms, 60_000, 60_000, 3_000);
                let (was, pid) = arranged(&ms);
                // By its folder nobody would find the row of this one.
                let shell = was.lines().last().unwrap().strip_prefix("tab ").unwrap();
                ms.ok(&["write", shell, "cd /; echo gone\r"]);
                ms.wait_for_screen(shell, |rows| rows.contains(&"gone"));
                let rows = || says(&ms, &["projects", "list"]);
                let rows_were = rows();
                assert!(rows_were.contains(r#""temp":true"#), "{rows_were}");
                if then == "the version before" {
                    std::fs::create_dir_all(ms.dir.join("before")).unwrap();
                    std::fs::rename(ms.dir.join("moonship"), ms.dir.join("before/moonship")).unwrap();
                }
                next_is_noted(&ms, ":");
                ms.ok(&["handoff"]);
                for n in 0..6 {
                    assert_eq!(another_serves(&ms, n), n + 1, "{then}");
                    assert!(keeps_the_name(&ms, "restore"), "{then}: the file is without it after {:?}", falls(&ms));
                    kill_core(&ms);
                }
                assert_eq!(falls(&ms), ["", "", "", "3", "4", "5"], "{then}");
                if then == "another one in its place" {
                    repaired(&ms);
                }
                assert!(comes(|| says(&ms, &["layout"]).contains("tab ")), "{then}: nobody reaches it");
                assert_eq!((says(&ms, &["layout"]), rows()), (was, rows_were), "{then}");
                assert!(keeps_the_name(&ms, "restore") && !ms.dir.join("state/restore.aside-1").exists(), "{then}");
                assert!(still_running(&pid), "{then}");
                assert!(then != "the version before" || what_runs(&ms).len() == 2);
            });
        }
    });
}

/// A Core ends wherever it has the layout as it was, the one it is handed and
/// the one in the file. The fifth begins without, or the sixth, where the fifth
/// ends before it reads any. Each tab is in its row from the first, and once
/// that Core has come up the file is put aside, once, and a person reads where.
#[test]
fn a_layout_that_ends_every_core_is_left_out_and_kept_beside() {
    std::thread::scope(|all| {
        for (then, told) in [(":", "4"), (r#"[ "$MOONSHIP_CORE_FALLS" != 4 ] || exit 1"#, "5")] {
            all.spawn(move || {
                let ms = Moonship::new();
                times(&ms, 60_000, 4_000, 600_000);
                let (was, pid) = arranged(&ms);
                let rows = || says(&ms, &["projects", "list"]);
                let rows_were = rows();
                next_is_noted(&ms, then);
                ms.ok(&["handoff"]);
                let mut so_far = another_serves(&ms, 0);
                while says(&ms, &["layout"]) == was && so_far < 20 {
                    kill_core(&ms);
                    so_far = another_serves(&ms, so_far);
                }
                assert_eq!((falls(&ms).last().unwrap().as_str(), rows()), (told, rows_were.clone()));
                let now = says(&ms, &["layout"]);
                assert!(now.lines().count() == 4 && now.lines().all(|line| line.starts_with("tab ")), "{now}");
                assert!(keeps_the_name(&ms, "restore") && !ms.dir.join("state/restore.aside-1").exists());
                assert!(comes(|| ms.dir.join("state/restore.aside-1").exists() && !keeps_the_name(&ms, "restore")));
                assert!(keeps_the_name(&ms, "restore.aside-1") && still_running(&pid));
                let told = says(&ms, &["list", "notifications", "--json"]);
                let why = format!("Moonship's engine ended {} times in a row and came up only without them. Everything that ran goes on. They are kept at ", falls(&ms).last().unwrap());
                assert!(told.contains("Your tabs may be without names and splits") && told.contains(&why) && told.contains("/restore.aside-1."), "{told}");
                // It has come up by then, and the next one that ends is the first.
                std::thread::sleep(Duration::from_secs(2));
                kill_core(&ms);
                let next = another_serves(&ms, so_far);
                assert_eq!((says(&ms, &["layout"]), rows(), &falls(&ms)[so_far..next]), (now, rows_were, &[String::new()][..]));
                assert!(!ms.dir.join("state/restore.aside-2").exists() && still_running(&pid));
            });
        }
    });
}

/// After a restart of the computer three Cores end before a window asked for
/// the tabs. The fourth was told so, brings them back, and ends too. Each is
/// there once, and whoever begins with the layout has all as it was: no other
/// one had their names and Splits.
#[test]
fn tabs_that_a_core_brought_back_which_then_fell_are_there_once_and_as_they_were() {
    let ms = Moonship::new();
    times(&ms, 60_000, 60_000, 3_000);
    arranged(&ms);
    ms.reboot();
    // Its Keeper begins from what is installed, and from what that is then.
    assert_eq!(ms.ok(&["layout"]), "");
    next_is_noted(&ms, ":");
    kill_core(&ms);
    for n in 1..=3 {
        assert!(comes(|| falls(&ms).len() == n) && what_runs(&ms).len() == 1, "{:?}", falls(&ms));
        kill_core(&ms);
    }
    assert!(comes(|| falls(&ms).len() == 4) && what_runs(&ms).len() == 2, "{:?}", falls(&ms));
    let came = says(&ms, &["restore"]);
    let [b, c, a] = <[&str; 3]>::try_from(came.lines().collect::<Vec<_>>()).unwrap();
    let was = format!("tab {b}\nsplit row({c}:1,{a}:1)\n");
    assert_eq!(says(&ms, &["layout"]), was);
    for n in 4..=6 {
        another_serves(&ms, n - 1);
        assert_eq!(says(&ms, &["restore"]), "", "{n}");
        let now = says(&ms, &["layout"]);
        assert_eq!(now.matches("tab ").count() + now.matches(":1").count(), 3, "{n}: {now}");
        kill_core(&ms);
    }
    another_serves(&ms, 6);
    assert_eq!((falls(&ms), says(&ms, &["layout"])), (["", "", "", "3", "4", "5", ""].map(str::to_owned).to_vec(), was));
    assert!(says(&ms, &["restore"]).is_empty() && keeps_the_name(&ms, "restore") && !ms.dir.join("state/restore.aside-1").exists());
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
    assert!(comes(|| answers(&ms, env!("CARGO_BIN_EXE_moonship").as_ref())), "nobody reaches the program that runs on: {:?}, {answer:?}\n{}", falls(&ms), said(&ms));
    assert!(ms.dir.join("busy.once").exists(), "it answered at once");
    assert_eq!(falls(&ms), ["", "", "", "3", "4", "5"]);
    assert_eq!(what_runs(&ms).len(), 2, "{:?}", what_runs(&ms));
    let out = ms.build_command(&["write", &id, "still here\r"]).output().unwrap();
    assert!(out.status.success() && still_running(&pid), "{out:?}");
}

/// There is no version before, as its file is gone.
#[test]
fn where_no_way_helps_the_program_is_begun_again_now_and_then() {
    let ms = Moonship::new();
    times(&ms, 60_000, 60_000, 300);
    let (_, pid) = job(&ms);
    next_falls(&ms);
    ms.run(&["handoff"]);
    assert!(comes(|| falls(&ms).len() >= 17), "{:?}", falls(&ms));
    // With all that is handed to it, and a tenth of them without the layout.
    assert_eq!(falls(&ms)[..7], ["", "", "", "3", "4", "5", ""]);
    assert_eq!(falls(&ms)[7..17].iter().filter(|told| !told.is_empty()).collect::<Vec<_>>(), ["15"]);
    let (so_far, since) = (falls(&ms).len(), Instant::now());
    std::thread::sleep(Duration::from_millis(1_500));
    assert!(falls(&ms).len() - so_far <= since.elapsed().as_millis() as usize / 300 + 1, "it is begun in a loop");
    // Another one in its place is begun as if nothing had been.
    repaired(&ms);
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
            refused = rows.iter().any(|row| row.contains("Programs have as many files open"));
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

/// Moonship as an app begins it that may have only so many files open, by what
/// `ulimit` is told: a Mac gives one 256.
fn with_files(ms: &Moonship, limit: &str) -> String {
    let run = format!("ulimit {limit}; exec \"$0\" open -- sh -c 'echo \"may have $(ulimit -n)\"; exec cat'");
    let out = ms.command_from("/bin/sh".as_ref(), &["-c", &run, ms.dir.join("moonship").to_str().unwrap()]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// `count` lines to the Core, as the windows, the phones and the agents have.
fn lines(ms: &Moonship, count: usize) -> Vec<UnixStream> {
    (0..count).map(|_| UnixStream::connect(ms.dir.join("run/core.sock")).unwrap()).collect()
}

/// Whether the Core holds each of them still: one that is gone reads as ended.
fn all_open(lines: &[UnixStream]) -> bool {
    use std::io::Read;
    lines.iter().all(|mut line| line.set_nonblocking(true).is_ok() && line.read(&mut [0; 1]).is_err_and(|e| e.kind() == std::io::ErrorKind::WouldBlock))
}

/// Each window, each phone and each agent that is connected takes a file of the
/// Core's. What a person starts has as many as it ever had.
#[test]
fn a_core_has_files_for_more_lines_than_it_was_begun_with() {
    let ms = Moonship::new();
    let id = with_files(&ms, "-S -n 64");
    ms.wait_for_screen(&id, |rows| rows.contains(&"may have 64"));
    let core = ms.core_pid();
    let lines = lines(&ms, 120);
    assert!(ms.ok(&["layout"]).contains("tab "));
    assert_eq!(ms.core_pid(), core, "{}", std::fs::read_to_string(ms.dir.join("run/core.log")).unwrap());
    assert!(all_open(&lines));
}

/// Where the system gives it no more, whoever comes next waits until one of the
/// others has gone. It was the end of the Core, and of the next ones, to which
/// all of them came again: after three the layout was left out, and after six
/// the version before came in its place.
#[test]
fn a_core_without_a_file_left_serves_those_it_has_and_the_next_one_once_there_is_room() {
    let ms = Moonship::new();
    let id = with_files(&ms, "-n 64");
    ms.wait_for_screen(&id, |rows| rows.contains(&"may have 64"));
    let core = ms.core_pid();
    let lines = lines(&ms, 100);
    let mut next = ms.command(&["layout"]).stdout(Stdio::piped()).spawn().unwrap();
    std::thread::sleep(Duration::from_secs(1));
    let said = || std::fs::read_to_string(ms.dir.join("run/core.log")).unwrap();
    assert!(all_open(&lines), "{}", said());
    assert!(next.try_wait().unwrap().is_none(), "{}", said());
    drop(lines);
    assert!(comes(|| next.try_wait().unwrap().is_some()));
    assert!(String::from_utf8(next.wait_with_output().unwrap().stdout).unwrap().contains("tab "));
    assert_eq!(ms.core_pid(), core);
}

/// Each Terminal takes a file of the Keeper's, and no more were opened where that
/// had none left. What a person starts has as many as it ever had, also by the
/// version after it and the Core after it.
#[test]
fn a_keeper_has_files_for_more_terminals_than_it_was_begun_with() {
    let ms = Moonship::new();
    let id = with_files(&ms, "-S -n 40");
    ms.wait_for_screen(&id, |rows| rows.contains(&"may have 40"));
    std::thread::scope(|all| (0..6).for_each(|_| drop(all.spawn(|| (0..10).for_each(|_| drop(ms.open(&["cat"])))))));
    let (keeper_was, more) = (keeper(&ms), ["sh", "-c", "echo \"may have $(ulimit -n)\"; exec cat"]);
    for (n, then) in ["nothing", "the next version", "the next Core"].into_iter().enumerate() {
        match n {
            0 => {}
            1 => drop(ms.ok(&["handoff"])),
            _ => kill_core(&ms),
        }
        let id = ms.open(&more);
        ms.wait_for_screen(&id, |rows| rows.contains(&"may have 40"));
        assert_eq!(ms.ok(&["layout"]).lines().filter(|line| line.starts_with("tab ")).count(), 62 + n, "after {then}");
    }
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

/// Opened once from where it was downloaded to: the program there, and the
/// process of what runs in its Terminal.
fn opened_from_downloads(ms: &Moonship) -> (PathBuf, String) {
    let downloads = ms.dir.join("downloads/moonship");
    std::fs::create_dir_all(downloads.parent().unwrap()).unwrap();
    program::place(&downloads, 1);
    let out = ms.command_from(&downloads, &["open", "--", "sh", "-c", "echo $$ > \"$HOME/job\"; echo ready; exec cat"]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    ms.wait_for_screen(String::from_utf8(out.stdout).unwrap().trim(), |rows| rows.contains(&"ready"));
    (downloads, std::fs::read_to_string(ms.dir.join("home/job")).unwrap().trim().to_owned())
}

/// The same, and then moved to where it belongs, as everybody does on the first
/// day.
fn moved(ms: &Moonship) -> String {
    let (downloads, pid) = opened_from_downloads(ms);
    std::fs::rename(downloads, ms.dir.join("moonship")).unwrap();
    pid
}

/// Whether the Keeper says that it goes on from `program`, and with None that
/// it has none to go on from.
fn goes_on_from(ms: &Moonship, program: Option<&Path>) -> bool {
    let Ok(said) = std::fs::read_to_string(ms.dir.join("run/program")) else { return false };
    program.map_or(said.is_empty(), |program| Path::new(&said).canonicalize().ok() == program.canonicalize().ok())
}

/// Ends the Core, and waits until its Keeper has seen that: who asks it in its
/// last moment hears that the line is lost, as at any crash. One of which a
/// thread still ends is as good as gone to `ps`, and has its socket.
fn kill_core(ms: &Moonship) {
    let core = ms.core_pid();
    let kill = |how: &str| Command::new("kill").args([how, core.trim()]).stderr(Stdio::null()).status().unwrap().success();
    assert!(kill("-9"));
    assert!(comes(|| !kill("-0")));
}

#[test]
fn a_moonship_moved_since_its_start_has_a_core_again_after_a_crash() {
    let ms = Moonship::new();
    let pid = moved(&ms);
    kill_core(&ms);
    let answered = answers(&ms, &ms.dir.join("moonship"));
    assert!(still_running(&pid));
    assert!(answered, "the program runs on, and no Core can be started for it");
}

/// Installs a next version and has it taken on by whoever asks `from` there:
/// it is what the Keeper and the Core of before become.
fn takes_on_the_next(ms: &Moonship, from: &Path) {
    let before = (keeper(ms), ms.core_pid());
    next(ms, "case $1 in core|keeper) echo \"$1\" >> \"$HOME/next\";; esac");
    let out = ms.command_from(from, &["handoff"]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    // Tried, begun, and then the Core.
    assert_eq!(std::fs::read_to_string(ms.dir.join("home/next")).unwrap_or_default(), "keeper\nkeeper\ncore\n");
    assert_eq!((keeper(ms), ms.core_pid()), before);
}

#[test]
fn a_moonship_moved_since_its_start_takes_an_update_on() {
    let ms = Moonship::new();
    let pid = moved(&ms);
    let installed = ms.dir.join("moonship");
    assert!(comes(|| goes_on_from(&ms, Some(&installed))));
    takes_on_the_next(&ms, &installed);
    assert!(still_running(&pid));
}

/// The one of before stays beside the new one until that has come up, and is
/// the file that this Keeper runs.
#[test]
fn a_moonship_moved_since_its_start_takes_on_the_update_and_not_the_one_kept_beside_it() {
    let ms = Moonship::new();
    let pid = moved(&ms);
    let installed = ms.dir.join("moonship");
    assert!(comes(|| goes_on_from(&ms, Some(&installed))));
    std::fs::rename(&installed, ms.dir.join("moonship-before")).unwrap();
    takes_on_the_next(&ms, &installed);
    assert!(still_running(&pid));
}

/// Its folder was deleted since, and another copy of it is opened.
#[test]
fn a_moonship_whose_program_is_gone_goes_on_from_the_one_that_asks() {
    let ms = Moonship::new();
    let (downloads, pid) = opened_from_downloads(&ms);
    let (installed, before) = (ms.dir.join("moonship"), keeper(&ms));
    std::fs::remove_file(downloads).unwrap();
    kill_core(&ms);
    // While nobody asks there is none to go on from, and nothing ends.
    assert!(comes(|| goes_on_from(&ms, None)));
    assert!(goes_on(&pid));
    assert!(answers(&ms, &installed), "nobody reaches the program that runs on");
    assert!(goes_on_from(&ms, Some(&installed)));
    // From then on that is its own: its updates, and its next Core.
    takes_on_the_next(&ms, &installed);
    kill_core(&ms);
    assert!(answers(&ms, &installed));
    assert!(still_running(&pid));
    assert_eq!(keeper(&ms), before);
}

/// Whoever installs one takes a while for it, and another copy asks something
/// meanwhile: what is at its own path again is still its own.
#[test]
fn a_moonship_whose_program_is_there_again_goes_on_from_that() {
    let ms = Moonship::new();
    let (downloads, pid) = opened_from_downloads(&ms);
    let installed = ms.dir.join("moonship");
    std::fs::remove_file(&downloads).unwrap();
    assert!(comes(|| answers(&ms, &installed) && goes_on_from(&ms, Some(&installed))));
    program::place(&downloads, 2);
    assert!(comes(|| goes_on_from(&ms, Some(&downloads))), "it stays with the copy that asked");
    kill_core(&ms);
    assert!(answers(&ms, &installed) && goes_on_from(&ms, Some(&downloads)) && still_running(&pid));
}

/// One that cannot go on from here is not asked again at once, and whoever
/// comes next is.
#[test]
fn a_moonship_whose_program_is_gone_goes_on_from_none_that_cannot() {
    let ms = Moonship::new();
    let (downloads, pid) = opened_from_downloads(&ms);
    std::fs::remove_file(downloads).unwrap();
    kill_core(&ms);
    assert!(comes(|| goes_on_from(&ms, None)));
    let (other, asked) = (ms.dir.join("other"), ms.dir.join("asked"));
    write_program(&other, format!("#!/bin/sh\necho >> '{}'\nexit 1\n", asked.display()).as_bytes());
    let offered = ms.dir.join("run/program-offered");
    for _ in 0..2 {
        std::fs::write(&offered, other.to_str().unwrap()).unwrap();
        assert!(comes(|| !offered.exists()));
    }
    assert_eq!(std::fs::read_to_string(asked).unwrap(), "\n");
    assert!(answers(&ms, &ms.dir.join("moonship")));
    assert!(still_running(&pid));
}

/// The computer was too busy to have it answer within five seconds.
#[test]
fn a_program_that_gave_no_answer_is_asked_again_once_it_is_named_a_while_later() {
    let ms = Moonship::new();
    times(&ms, 60_000, 60_000, 1_000);
    let (downloads, pid) = opened_from_downloads(&ms);
    std::fs::remove_file(downloads).unwrap();
    kill_core(&ms);
    assert!(comes(|| goes_on_from(&ms, None)));
    let (other, once) = (ms.dir.join("other"), ms.dir.join("once"));
    write_program(&other, format!("#!/bin/sh\nif mkdir '{}' 2> /dev/null; then exec sleep 60; fi\nexec '{}' \"$@\"\n", once.display(), ms.dir.join("moonship").display()).as_bytes());
    let named = || std::fs::write(ms.dir.join("run/program-offered"), other.to_str().unwrap()).is_ok();
    assert!(comes(|| named() && goes_on_from(&ms, Some(&other))), "it is refused for good");
    assert!(once.exists() && answers(&ms, &ms.dir.join("moonship")) && still_running(&pid));
}

/// A Moonship that is unpacked and told to install itself.
#[cfg(target_os = "linux")]
fn installs(ms: &Moonship) -> Output {
    let folder = ms.dir.join("unpacked/moonship");
    for dir in ["bin", "lib/moonship", "share"] {
        std::fs::create_dir_all(folder.join(dir)).unwrap();
    }
    std::fs::write(folder.join("VERSION"), version!()).unwrap();
    std::fs::write(folder.join("lib/moonship/browser.so"), "").unwrap();
    std::fs::write(folder.join("share/moonship.svg"), "").unwrap();
    let exe = folder.join("bin/moonship");
    program::place(&exe, 3);
    let out = ms.command_from(&exe, &["install"]).env("XDG_CACHE_HOME", ms.dir.join("cache")).output().unwrap();
    assert!(ms.dir.join("home/.local/lib/moonship/bin/moonship").is_file(), "{out:?}");
    out
}

/// The one that runs was replaced too, as by a package manager, which is not
/// for the other copy to put at work.
#[cfg(target_os = "linux")]
#[test]
fn installing_one_copy_leaves_the_terminals_of_another_alone() {
    let ms = Moonship::new();
    let (_, pid) = job(&ms);
    next(&ms, "echo activated > \"$HOME/other\"");
    let out = installs(&ms);
    assert!(out.status.success(), "{out:?}");
    assert!(still_running(&pid));
    assert!(!ms.dir.join("home/other").exists(), "the other copy's next version was put at work: {out:?}");
}

/// Unpacked, opened from there, and deleted once it is installed.
#[cfg(target_os = "linux")]
#[test]
fn an_installed_moonship_takes_on_the_terminals_of_one_whose_program_is_gone() {
    let ms = Moonship::new();
    let (downloads, pid) = opened_from_downloads(&ms);
    std::fs::remove_file(downloads).unwrap();
    let out = installs(&ms);
    assert!(out.status.success(), "{out:?}");
    assert!(goes_on_from(&ms, Some(&ms.dir.join("home/.local/lib/moonship/bin/moonship"))));
    assert!(still_running(&pid));
}

/// `moonship rename ID NAME`, as a window asks it that is connected already.
fn rename(window: &mut UnixStream, id: &str, name: &str) {
    let asked = [&[29u8][..], &id.parse::<u32>().unwrap().to_le_bytes(), &(name.len() as u32).to_le_bytes(), name.as_bytes()].concat();
    window.write_all(&[&(asked.len() as u32).to_le_bytes()[..], &asked].concat()).unwrap();
    assert_eq!(read_frame(window).0, 3);
}

/// `moonship shutdown`, asked the same way.
fn shut_down(window: &mut UnixStream) {
    window.write_all(&[1, 0, 0, 0, 3]).unwrap();
    assert_eq!(read_frame(window).0, 3);
}

/// Whatever clears temporary folders, or a person, takes the runtime folder
/// away under a Moonship that runs, and Linux does once the last login of an
/// account has ended.
#[test]
fn a_cleared_runtime_folder_is_made_again_by_the_keeper_it_belongs_to() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    let mut window = connected(&ms);
    let before = keeper(&ms);
    let path = ms.dir.join("state/restore");
    std::fs::remove_dir_all(ms.dir.join("run")).unwrap();
    ms.ok(&["restore"]);
    assert_eq!(keeper(&ms), before, "a second Keeper was begun beside the one that holds every program");
    let new = ms.open(&["cat"]);
    ms.ok(&["rename", &new, "opened later"]);
    ms.ok(&["layout"]);
    let kept = |words: &str| std::fs::read(&path).is_ok_and(|bytes| bytes.windows(words.len()).any(|at| at == words.as_bytes()));
    assert!(comes(|| kept("opened later")));
    // The window that was connected all along.
    rename(&mut window, &id, "old window");
    assert!(comes(|| kept("old window")));
    assert!(kept("opened later"), "two wrote one layout");
    shut_down(&mut window);
    assert!(comes(|| !still_running(before.trim())));
    assert_eq!(std::fs::read_dir(ms.dir.join("run")).unwrap().filter(|file| ["core.sock", "keeper.pid", "program"].iter().any(|name| file.as_ref().unwrap().file_name() == *name)).count(), 0);
    let _ = std::fs::remove_dir_all(ms.dir.join("run"));
    assert_eq!(ms.ok(&["restore"]).lines().count(), 2);
}

#[test]
fn a_lost_socket_comes_back_and_leads_to_the_same_keeper() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    let mut window = connected(&ms);
    let before = (keeper(&ms), ms.core_pid());
    std::fs::remove_file(ms.dir.join("run/core.sock")).unwrap();
    let layout = ms.run(&["layout"]);
    assert!(layout.status.success(), "{}", String::from_utf8_lossy(&layout.stderr));
    assert!(String::from_utf8_lossy(&layout.stdout).contains("tab "), "{layout:?}");
    assert_eq!((keeper(&ms), ms.core_pid()), before);
    rename(&mut window, &id, "reachable");
    shut_down(&mut window);
}

/// The one that its Core has made another for since: nobody listens there any
/// more, and who comes to it is not to wait for ever.
#[test]
fn a_socket_of_before_that_comes_back_keeps_nobody_waiting() {
    let ms = Moonship::new();
    ms.open(&["cat"]);
    let before = (keeper(&ms), ms.core_pid());
    let (socket, away) = (ms.dir.join("run/core.sock"), ms.dir.join("run/away.sock"));
    std::fs::rename(&socket, &away).unwrap();
    assert!(ms.ok(&["layout"]).contains("tab "));
    std::fs::rename(&away, &socket).unwrap();
    assert!(answers(&ms, &ms.dir.join("moonship")));
    assert_eq!((keeper(&ms), ms.core_pid()), before);
}

/// The socket is the Core's own then, which is nobody's once that has ended.
#[test]
fn a_core_that_follows_one_with_a_socket_of_its_own_is_found_too() {
    let ms = Moonship::new();
    let (id, pid) = job(&ms);
    let before = keeper(&ms);
    for hands_off in [false, true] {
        std::fs::remove_dir_all(ms.dir.join("run")).unwrap();
        assert!(ms.ok(&["layout"]).contains("tab "));
        if hands_off {
            let core = ms.core_pid();
            ms.ok(&["handoff"]);
            assert_eq!(ms.core_pid(), core);
            assert!(ms.ok(&["layout"]).contains("tab "));
        }
        let core = ms.core_pid();
        kill_core(&ms);
        assert!(answers(&ms, &ms.dir.join("moonship")), "nobody finds it, after a handoff: {hands_off}");
        assert_ne!(ms.core_pid(), core);
    }
    assert_eq!(keeper(&ms), before);
    ms.ok(&["write", &id, "still here\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().filter(|row| **row == "still here").count() == 2);
    assert!(still_running(&pid));
}

/// As one of before 0.62, which runs here where the next one cannot, and is
/// told what it does not know.
#[test]
fn a_core_that_does_not_listen_anew_is_ended_and_another_is_found() {
    let ms = Moonship::new();
    times(&ms, 4_000, 60_000, 60_000);
    let (_, pid) = job(&ms);
    let (before, core) = (keeper(&ms), ms.core_pid());
    assert!(Command::new("kill").args(["-STOP", core.trim()]).status().unwrap().success());
    std::fs::remove_file(ms.dir.join("run/core.sock")).unwrap();
    assert!(comes(|| answers(&ms, &ms.dir.join("moonship"))));
    assert_ne!(ms.core_pid(), core);
    assert_eq!(keeper(&ms), before);
    assert!(still_running(&pid));
}

/// The next version reads by itself what stands in files, once it is there and
/// this one is no more. So it is asked before whether it can: here where a later
/// one wrote each of them, and where the system does not hand it out.
#[test]
fn a_next_version_that_cannot_read_what_is_kept_leaves_all_as_it_was() {
    use std::os::unix::fs::PermissionsExt;
    let ms = Moonship::new();
    let (id, pid) = job(&ms);
    let (state, config, folder) = (ms.dir.join("state"), ms.dir.join("config"), ms.dir.join("home/work"));
    for folder in [&config, &folder] {
        std::fs::create_dir_all(folder).unwrap();
    }
    ms.ok(&["projects", "add", folder.to_str().unwrap()]);
    ms.ok(&["list", "notify", "checks", "Checks failed"]);
    ms.ok(&["rename", &id, "kept"]);
    std::fs::write(config.join("settings"), "updates = off\n").unwrap();
    std::fs::write(config.join("profiles"), "").unwrap();
    let kept = ["restore", "restore.projects", "notifications"].map(|name| state.join(name));
    assert!(comes(|| kept.iter().all(|path| path.exists()) && String::from_utf8_lossy(&std::fs::read(&kept[0]).unwrap()).contains("kept")));
    ms.install_update();
    let refused = |path: &Path, how: &str| {
        let answer = ms.run(&["handoff"]);
        let said = String::from_utf8_lossy(&answer.stderr);
        assert!(!answer.status.success() && said.contains("refused the handoff") && said.contains(path.to_str().unwrap()), "{how}: {said}");
    };
    for path in &kept {
        let ours = std::fs::read(path).unwrap();
        // Its version follows its length.
        let theirs = [&ours[..4], &[250], &ours[5..]].concat();
        std::fs::write(path, &theirs).unwrap();
        refused(path, "of a later version");
        assert_eq!(std::fs::read(path).unwrap(), theirs);
        std::fs::write(path, ours).unwrap();
    }
    for path in kept.iter().chain(&[config.join("settings"), config.join("profiles")]) {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).unwrap();
        refused(path, "not handed out");
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    ms.ok(&["handoff"]);
    for (asks, kept) in [(&["projects", "list"][..], folder.to_str().unwrap()), (&["list", "notifications", "--json"], "Checks failed")] {
        let told = ms.ok(asks);
        assert!(told.contains(kept), "{told}");
    }
    assert!(still_running(&pid));
}

/// What a computer that ended had open waits in a file until somebody has it
/// come back. A next version that could not read that took it for none, and
/// wrote over it.
#[test]
fn what_waits_to_come_back_outlasts_a_next_version_that_cannot_read_it() {
    use std::os::unix::fs::PermissionsExt;
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&id, at_prompt);
    ms.ok(&["rename", &id, "waits to come back"]);
    let path = ms.dir.join("state/restore");
    let waits = || std::fs::read(&path).is_ok_and(|bytes| String::from_utf8_lossy(&bytes).contains("waits to come back"));
    assert!(comes(waits));
    ms.reboot();
    // Moonship runs, and nothing was opened in it yet.
    ms.ok(&["layout"]);
    ms.install_update();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    let answer = ms.run(&["handoff"]);
    assert!(!answer.status.success() && String::from_utf8_lossy(&answer.stderr).contains(path.to_str().unwrap()), "{answer:?}");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert!(waits());
    ms.ok(&["handoff"]);
    assert_eq!(ms.ok(&["restore"]).lines().count(), 1);
}

/// A Core begun on a computer that goes down would find one program after the
/// other ended, and note it (ADR-0096). Until the end what they say is read, as
/// one with much to say could not end otherwise. Where the computer goes on after
/// all there is a Core again, and it has every word.
#[test]
fn no_core_is_begun_as_the_computer_goes_down_and_what_the_programs_say_is_read_on() {
    let ms = Moonship::new();
    let speaks = "echo ready; until [ -e ~/go ]; do sleep 0.05; done; i=0; while [ $i -lt 6000 ]; do echo line $i; i=$((i+1)); done; echo > ~/said; exec cat";
    let id = ms.open(&["sh", "-c", speaks]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"ready"));
    let core = ms.core_pid();
    let (down, home) = (ms.dir.join("down"), ms.dir.join("home"));
    std::fs::write(&down, "").unwrap();
    assert!(Command::new("kill").args(["-9", core.trim()]).status().unwrap().success());
    std::fs::write(home.join("go"), "").unwrap();
    assert!(comes(|| home.join("said").exists()), "it waits for somebody to read what it says");
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(ms.core_pid(), core, "a Core was begun");
    std::fs::remove_file(down).unwrap();
    assert!(comes(|| ms.core_pid() != core), "no Core is there again");
    ms.wait_for_screen(&id, |rows| rows.contains(&"line 5999"));
    assert!(ms.ok(&["read", &id, "--all"]).lines().any(|line| line.trim_end() == "line 0"));
}

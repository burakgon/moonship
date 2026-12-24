//! A project on a drive that another computer shares, which goes away: whoever
//! looks at it waits, and nobody else may.
use super::*;

/// Has every look at the folder DRIVE wait while the file DRIVE_AWAY is there,
/// as the system does with a drive whose computer cannot be reached, and
/// writes down who looked.
const WAITS: &str = r#"#define _GNU_SOURCE
#include <dlfcn.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
static void waits(const char *path) {
    const char *at = getenv("DRIVE"), *away = getenv("DRIVE_AWAY");
    if (!path || !at || !away || strcmp(path, at) || access(away, F_OK)) return;
    char line[64], log[4096];
    snprintf(log, sizeof log, "%s.asked", at);
    int to = open(log, O_WRONLY | O_CREAT | O_APPEND, 0600);
    if (to >= 0) { if (write(to, line, snprintf(line, sizeof line, "%d\n", getpid())) < 0) {} close(to); }
    while (!access(away, F_OK)) usleep(20000);
}
int statx(int dir, const char *restrict path, int flags, unsigned mask, struct statx *restrict to) {
    int (*real)(int, const char *, int, unsigned, struct statx *) = dlsym(RTLD_NEXT, "statx");
    waits(path);
    return real(dir, path, flags, mask, to);
}
int stat64(const char *restrict path, struct stat64 *restrict to) {
    int (*real)(const char *, struct stat64 *) = dlsym(RTLD_NEXT, "stat64");
    waits(path);
    return real(path, to);
}
int chdir(const char *path) {
    int (*real)(const char *) = dlsym(RTLD_NEXT, "chdir");
    waits(path);
    return real(path);
}
"#;

#[test]
fn a_project_on_a_drive_that_went_away_stops_no_other_terminal() {
    stops_no_other_terminal(false);
}

#[test]
fn nor_does_one_that_has_another_repository_elsewhere() {
    stops_no_other_terminal(true);
}

/// An agent rests in a project on that drive as it goes away. Its row changes,
/// it is put to sleep, and it is called: who works in another Terminal does not
/// notice, and it sleeps or wakes once the drive is there again.
fn stops_no_other_terminal(several: bool) {
    let ms = person();
    let at = ms.dir.join("drive");
    std::fs::create_dir_all(&at).unwrap();
    let at = at.canonicalize().unwrap();
    let [code, shim, away, asked] = ["c", "so", "away", "asked"].map(|ending| at.with_extension(ending));
    std::fs::write(&code, WAITS).unwrap();
    let made = Command::new("cc").args(["-shared", "-fPIC", "-o"]).arg(&shim).arg(&code).arg("-ldl").output().unwrap();
    assert!(made.status.success(), "{made:?}");
    let there = |args: &[&str]| {
        let mut command = ms.command(args);
        command.current_dir(&at).env("LD_PRELOAD", &shim).env("DRIVE", &at).env("DRIVE_AWAY", &away);
        command
    };
    // The first command starts the Keeper and the Core, which have this too.
    let mut claude = Claude::opened(&ms, &mut there(&["open", "--", "claude"]));
    let core = ms.core_pid().trim().to_owned();
    assert!(String::from_utf8_lossy(&std::fs::read(format!("/proc/{core}/environ")).unwrap()).contains("DRIVE_AWAY="), "the Core does not have it");
    if several {
        let [_, server] = [at.clone(), ms.dir.join("server")].map(|at| crate::chat::repository(&at));
        crate::chat::project(&ms, &at, &[&server]);
    }
    let other = ms.open(&["cat"]);
    // A window's or a phone's list, which reads all it is told.
    let mut list = Wire::follows(&ms);
    list.0.set_read_timeout(None).unwrap();
    std::thread::spawn(move || std::io::copy(&mut list.0, &mut std::io::sink()));
    let meanwhile = |does: &[&str]| {
        std::fs::write(&away, "").unwrap();
        let mut doing = there(does).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        std::thread::sleep(Duration::from_secs(1));
        let began = Instant::now();
        let mut looks = ms.command(&["read", &other]).stdin(Stdio::null()).stdout(Stdio::null()).spawn().unwrap();
        while looks.try_wait().unwrap().is_none() && began.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(10));
        }
        let took = began.elapsed();
        std::fs::remove_file(&away).unwrap();
        let _ = (doing.wait(), looks.wait());
        let who = std::fs::read_to_string(&asked).unwrap_or_default();
        assert!(took < Duration::from_secs(5) && !who.lines().any(|pid| pid == core), "{does:?}: another Terminal answered after {took:?}. The Core is {core}, and at the drive looked {who:?}");
        who.lines().count()
    };
    meanwhile(&["rename", &claude.id, "On a drive"]);
    let first = meanwhile(&["sleep", &claude.id]);
    assert_eq!(state(&ms, &claude.id)[0], "asleep");
    let before = log(&ms).len();
    let then = meanwhile(&["wake", &claude.id]);
    claude.woke(2, before);
    claude.says("after all");
    assert!(first > 0 && then > first, "nobody looked at the drive as it was away: {first}, {then}");
}

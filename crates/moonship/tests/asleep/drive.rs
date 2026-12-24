//! A project on a drive that another computer shares, which goes away: whoever
//! looks at it waits, and nobody else may.
use super::*;

/// Has every look at the folder DRIVE wait while the file DRIVE_AWAY is there,
/// as the system does with a drive whose computer cannot be reached, and
/// writes down which thread looked: a program's first one has its number.
const WAITS: &str = r#"#define _GNU_SOURCE
#include <dlfcn.h>
#include <fcntl.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <unistd.h>
static void waits(const char *path) {
    const char *at = getenv("DRIVE"), *away = getenv("DRIVE_AWAY");
    if (!path || !at || !away || strcmp(path, at) || access(away, F_OK)) return;
    char line[64], log[4096];
    snprintf(log, sizeof log, "%s.asked", at);
    int to = open(log, O_WRONLY | O_CREAT | O_APPEND, 0600);
    if (to >= 0) { if (write(to, line, snprintf(line, sizeof line, "%ld\n", syscall(SYS_gettid))) < 0) {} close(to); }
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
int openat(int dir, const char *name, int flags, ...) {
    char link[64], whole[4096];
    va_list rest;
    va_start(rest, flags);
    unsigned mode = va_arg(rest, unsigned);
    va_end(rest);
    int (*real)(int, const char *, int, ...) = dlsym(RTLD_NEXT, "openat");
    snprintf(link, sizeof link, "/proc/self/fd/%d", dir);
    ssize_t n = name && *name != '/' ? readlink(link, whole, sizeof whole - 1) : -1;
    if (n > 0 && n + strlen(name) + 2 < sizeof whole) {
        snprintf(whole + n, sizeof whole - n, "%s%s", whole[n - 1] == '/' ? "" : "/", name);
        waits(whole);
    } else {
        waits(name);
    }
    return real(dir, name, flags, mode);
}
"#;

/// A computer with a drive of that kind, whose Core has it too: the drive, the
/// file that says that it is away, the Core and a Terminal that is elsewhere.
struct Drive<'a> {
    ms: &'a Moonship,
    at: std::path::PathBuf,
    core: String,
    other: String,
}

impl<'a> Drive<'a> {
    fn file(&self, ending: &str) -> std::path::PathBuf {
        self.at.with_extension(ending)
    }

    fn there(&self, args: &[&str]) -> Command {
        let mut command = self.ms.command(args);
        command.current_dir(&self.at).env("LD_PRELOAD", self.file("so")).env("DRIVE", &self.at).env("DRIVE_AWAY", self.file("away"));
        command
    }

    /// `opens` is the first command, which starts the Keeper and the Core.
    fn new<T>(ms: &'a Moonship, opens: impl FnOnce(&mut Command) -> T) -> (Self, T) {
        let at = ms.dir.join("drive");
        std::fs::create_dir_all(&at).unwrap();
        let at = at.canonicalize().unwrap();
        let mut drive = Self { ms, at, core: String::new(), other: String::new() };
        std::fs::write(drive.file("c"), WAITS).unwrap();
        let made = Command::new("cc").args(["-shared", "-fPIC", "-o"]).arg(drive.file("so")).arg(drive.file("c")).arg("-ldl").output().unwrap();
        assert!(made.status.success(), "{made:?}");
        let opened = opens(&mut drive.there(&["open", "--", "claude"]));
        drive.core = ms.core_pid().trim().to_owned();
        assert!(String::from_utf8_lossy(&std::fs::read(format!("/proc/{}/environ", drive.core)).unwrap()).contains("DRIVE_AWAY="), "the Core does not have it");
        drive.other = ms.open(&["cat"]);
        (drive, opened)
    }

    /// Has the drive be away while `does` is asked for: the other Terminal
    /// answers, and the Core's loop does not look there. Told is how many
    /// others did.
    fn meanwhile(&self, does: &[&str]) -> usize {
        let begins = || self.there(does).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        self.while_away(&format!("{does:?}"), begins, |mut doing| drop(doing.wait()))
    }

    fn while_away<T>(&self, does: &str, begins: impl FnOnce() -> T, ends: impl FnOnce(T)) -> usize {
        let away = self.file("away");
        std::fs::write(&away, "").unwrap();
        let doing = begins();
        std::thread::sleep(Duration::from_secs(1));
        let began = Instant::now();
        let mut looks = self.ms.command(&["read", &self.other]).stdin(Stdio::null()).stdout(Stdio::null()).spawn().unwrap();
        while looks.try_wait().unwrap().is_none() && began.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(10));
        }
        let took = began.elapsed();
        std::fs::remove_file(&away).unwrap();
        let _ = looks.wait();
        ends(doing);
        let who = std::fs::read_to_string(self.file("asked")).unwrap_or_default();
        let cores = [self.core.clone(), self.ms.core_pid().trim().to_owned()];
        assert!(took < Duration::from_secs(5) && !who.lines().any(|pid| cores.iter().any(|core| core == pid)), "{does}: another Terminal answered after {took:?}. The Core is {cores:?}, and at the drive looked {who:?}");
        who.lines().count()
    }
}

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
    let (drive, mut claude) = Drive::new(&ms, |open| Claude::opened(&ms, open));
    if several {
        with_another(&drive);
    }
    // A window's or a phone's list, which reads all it is told: the first of
    // it before the drive goes away.
    let mut list = Wire::follows(&ms);
    read_frame(&mut list.0);
    list.0.set_read_timeout(None).unwrap();
    std::thread::spawn(move || std::io::copy(&mut list.0, &mut std::io::sink()));
    drive.meanwhile(&["rename", &claude.id, "On a drive"]);
    let first = drive.meanwhile(&["sleep", &claude.id]);
    assert_eq!(state(&ms, &claude.id)[0], "asleep");
    let before = log(&ms).len();
    let then = drive.meanwhile(&["wake", &claude.id]);
    claude.woke(2, before);
    claude.says("after all");
    assert!(first > 0 && then > first, "nobody looked at the drive as it was away: {first}, {then}");
}

/// The project on the drive has another repository, which is elsewhere.
fn with_another(drive: &Drive) {
    let [at, server] = [drive.at.clone(), drive.ms.dir.join("server")].map(|at| crate::chat::repository(&at));
    crate::chat::project(drive.ms, &at, &[&server]);
}

#[test]
fn a_project_on_a_drive_that_went_away_holds_up_no_change_of_another() {
    for several in [false, true] {
        let ms = person();
        let (drive, opened) = Drive::new(&ms, |open| open.output().unwrap());
        assert!(opened.status.success(), "{opened:?}");
        if several {
            with_another(&drive);
        }
        let [one, two] = ["one", "two"].map(|name| ms.dir.join(name));
        for folder in [&one, &two] {
            std::fs::create_dir_all(folder).unwrap();
        }
        let list = ms.ok(&["projects", "add", one.to_str().unwrap()]);
        let (before, _) = list.split_once(&format!(r#","folder":"{}""#, one.canonicalize().unwrap().display())).unwrap();
        let id = before.rsplit_once(r#""id":""#).unwrap().1.split('"').next().unwrap().to_owned();
        assert!(drive.meanwhile(&["projects", "add", two.to_str().unwrap()]) > 0, "nobody looked at the drive as it was away");
        drive.meanwhile(&["projects", "rename", &id, "Another"]);
        drive.meanwhile(&["projects", "forget", &id]);
        let list = ms.ok(&["projects", "list"]);
        assert!(list.contains(&format!(r#""folder":"{}""#, two.canonicalize().unwrap().display())) && !list.contains(&id), "{list}");
        // As it updates itself, and starts anew.
        ms.fetch_update();
        ms.install_update();
        drive.meanwhile(&["handoff"]);
    }
}

#[test]
fn who_begins_to_follow_the_list_while_a_drive_is_away_stops_no_terminal() {
    let ms = person();
    let (drive, opened) = Drive::new(&ms, |open| open.output().unwrap());
    assert!(opened.status.success(), "{opened:?}");
    crate::chat::repository(&drive.at);
    let mut list = None;
    let looked = drive.while_away("a list that begins", || list = Some(Wire::follows(&ms)), |()| {});
    assert!(looked > 0, "nobody looked at the drive as it was away");
    // Its branch is followed as soon as it is there again.
    let (tell, told) = std::sync::mpsc::channel();
    let mut list = list.unwrap().0;
    list.set_read_timeout(None).unwrap();
    let mut next = move || -> std::io::Result<u8> {
        let mut long = [0; 4];
        list.read_exact(&mut long)?;
        let mut frame = vec![0; u32::from_le_bytes(long) as usize];
        list.read_exact(&mut frame)?;
        Ok(frame[0])
    };
    std::thread::spawn(move || while next().is_ok_and(|tag| tell.send(tag).is_ok()) {});
    while told.recv_timeout(Duration::from_secs(1)).is_ok() {}
    crate::chat::git_in(&drive.at, &["switch", "-q", "-c", "elsewhere"]);
    while told.recv_timeout(Duration::from_secs(10)).expect("its branch is not followed") != 13 {}
}

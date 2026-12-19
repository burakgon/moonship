//! A clone whose own process ended before it did is settled by the next
//! look at the list: only its own Git is ended, and only the very folder
//! Git made is taken away. A process or a folder that only happens to be
//! where the clone's notes point is left as it is.
use super::*;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::os::unix::process::CommandExt;
use std::process::Stdio;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Writes a clone's notes, as its process would have left them.
fn note(host: &Host, id: &str, fields: &str) {
    let dir = host.0.join("state/restore.projects.clones");
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).unwrap();
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(dir.join(id)).unwrap();
    // The address only where the clone is to run.
    let url = if fields.contains(r#""url":"#) { "" } else { r#""url":"","# };
    let text = format!(r#"{{"id":"{id}",{url}"shown":"/srv/lab.git","chosen":false,"state":"running","stage":"receiving","percent":10,"detail":"","said":"","workspace":"",{fields}}}"#);
    std::io::Write::write_all(&mut file, text.as_bytes()).unwrap();
}

/// A minute ago, before anything of the test began.
fn begun() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() - 60
}

/// A process number that ended: the test's own, already collected.
fn ended() -> u32 {
    let mut child = Command::new("/bin/sh").args(["-c", "exit 0"]).spawn().unwrap();
    child.wait().unwrap();
    child.id()
}

/// A process of the test's own, leading a group of its own, as Git does.
fn stand_in() -> std::process::Child {
    Command::new("/bin/sleep").arg("60").process_group(0).stdin(Stdio::null()).spawn().unwrap()
}

#[test]
fn a_clone_s_notes_that_point_at_another_process_never_end_it() {
    let host = Host::new();
    host.ok(&["projects", "clones"]);
    let mut other = stand_in();
    let (pid, started, folder) = (ended(), begun(), host.0.join("clones/never-made"));
    let folder = folder.to_str().unwrap();
    // As a clone of before kept it: Git's number, no more.
    note(&host, "0123456789abcdef0123456789abcdef", &format!(r#""folder":"{folder}","started":{started},"pid":{pid},"git":{}"#, other.id()));
    // Git's number came round to another process: its start is not Git's.
    let long_ago = (started - 3600) * 1_000_000;
    note(&host, "fedcba9876543210fedcba9876543210", &format!(r#""folder":"{folder}","started":{started},"pid":{pid},"pidStarted":{long_ago},"git":{},"gitStarted":{long_ago},"group":{}"#, other.id(), other.id()));

    let listed = host.ok(&["projects", "clones"]);
    std::thread::sleep(Duration::from_millis(300));
    let alive = other.try_wait().unwrap().is_none();
    let _ = other.kill();
    let _ = other.wait();
    assert!(alive, "a process the clone did not start was ended: {listed}");
    assert_eq!(listed.matches(r#""state":"failed""#).count(), 2, "{listed}");
    assert!(listed.contains("The clone stopped before it ended. Nothing was kept."), "{listed}");
}

#[test]
fn a_folder_at_a_clone_s_place_that_git_did_not_make_is_never_taken_away() {
    let host = Host::new();
    host.ok(&["projects", "clones"]);
    let mut other = stand_in();
    let (pid, started) = (ended(), begun());
    let clones = host.0.join("clones");
    // The person took the half clone away and cloned there by hand.
    let by_hand = |name: &str| {
        let folder = clones.join(name);
        std::fs::create_dir_all(folder.join(".git")).unwrap();
        std::fs::write(folder.join("work.txt"), "a day's work").unwrap();
        folder
    };
    let (first, second) = (by_hand("first"), by_hand("second"));
    note(&host, "0123456789abcdef0123456789abcdef", &format!(r#""folder":"{}","started":{started},"pid":{pid},"git":{}"#, first.display(), other.id()));
    // The notes name a folder Git made there once, not this one.
    use std::os::unix::fs::MetadataExt;
    let elsewhere = std::fs::metadata(&clones).unwrap();
    note(&host, "fedcba9876543210fedcba9876543210", &format!(r#""folder":"{}","started":{started},"pid":{pid},"device":{},"inode":{}"#, second.display(), elsewhere.dev(), elsewhere.ino()));

    let listed = host.ok(&["projects", "clones"]);
    let _ = other.kill();
    let _ = other.wait();
    for folder in [&first, &second] {
        assert_eq!(std::fs::read_to_string(folder.join("work.txt")).ok().as_deref(), Some("a day's work"), "{} was taken away: {listed}", folder.display());
    }
    assert_eq!(listed.matches("Moonship left it as it is.").count(), 2, "{listed}");
    assert!(listed.contains("A folder is at "), "{listed}");
}

#[test]
fn a_clone_git_finished_stays_when_its_process_ended_before_it_was_added() {
    let host = Host::new();
    host.ok(&["projects", "clones"]);
    // Git ended well: a repository on the disk stands for the remote.
    let origin = host.repo();
    let folder = host.0.join("clones/finished");
    git(&host.0, &["clone", "--quiet", origin.to_str().unwrap(), folder.to_str().unwrap()]);
    std::fs::write(folder.join("work.txt"), "a day's work").unwrap();
    // The clone's process, the test's own, ended before it added the project.
    let mut process = stand_in();
    let pid = process.id();
    let _ = process.kill();
    let _ = process.wait();
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(&folder).unwrap();
    let born = meta.created().ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok()).map_or(0, |at| at.as_nanos() as u64);
    note(
        &host,
        "0123456789abcdef0123456789abcdef",
        &format!(r#""folder":"{}","started":{},"pid":{pid},"git":0,"cloned":true,"device":{},"inode":{},"born":{born}"#, folder.display(), begun(), meta.dev(), meta.ino()),
    );

    let listed = host.ok(&["projects", "clones"]);
    assert_eq!(std::fs::read_to_string(folder.join("work.txt")).ok().as_deref(), Some("a day's work"), "the finished clone was taken away: {listed}");
    assert!(folder.join(".git/HEAD").exists(), "{listed}");
    assert!(listed.contains(r#""state":"done""#) && listed.contains("The clone ended before Moonship noted it as a project. Its folder is at "), "{listed}");
}

/// Where a folder is, by its disk, number and birth, as a clone notes it.
fn noted(folder: &std::path::Path) -> String {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(folder).unwrap();
    let born = meta.created().ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok()).map_or(0, |at| at.as_nanos() as u64);
    format!(r#""device":{},"inode":{},"born":{born}"#, meta.dev(), meta.ino())
}

#[test]
fn a_clone_whose_end_could_not_be_written_is_never_added_and_its_folder_stays() {
    use std::os::unix::fs::PermissionsExt;
    let host = Host::new();
    host.ok(&["projects", "clones"]);
    let origin = host.repo();
    let folder = host.0.join("clones/orbit");
    let id = "0123456789abcdef0123456789abcdef";
    note(&host, id, &format!(r#""url":"{}","folder":"{}","started":{}"#, origin.display(), folder.display(), begun() + 60));
    // From here no file of the clones can be written: the disk is full.
    let jobs = host.0.join("state/restore.projects.clones");
    std::fs::set_permissions(&jobs, std::fs::Permissions::from_mode(0o500)).unwrap();
    let mut clone = host.command(&["projects", "clone-run", id]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    // Git ends well.
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while !Command::new("/usr/bin/git").arg("-C").arg(&folder).args(["rev-parse", "--verify", "-q", "HEAD"]).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success()) {
        assert!(std::time::Instant::now() < deadline, "Git did not end");
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::sleep(Duration::from_millis(1500));
    std::fs::write(folder.join("work.txt"), "a day's work").unwrap();
    // The disk takes writes again; the clone's process ends.
    std::fs::set_permissions(&jobs, std::fs::Permissions::from_mode(0o700)).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while clone.try_wait().unwrap().is_none() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    if clone.try_wait().unwrap().is_none() {
        let _ = clone.kill();
        let _ = clone.wait();
    }

    let listed = host.ok(&["projects", "clones"]);
    assert_eq!(std::fs::read_to_string(folder.join("work.txt")).ok().as_deref(), Some("a day's work"), "{listed}");
    assert!(folder.join(".git/HEAD").exists(), "{listed}");
    assert!(listed.contains(r#""state":"failed""#) && listed.contains("so the project was not added. Its folder is at ") && listed.contains("add it with Add Project…, or remove it and clone again."), "{listed}");
    let projects = host.ok(&["projects", "list"]);
    assert!(!projects.contains(folder.to_str().unwrap()), "it was added: {projects}");
}

/// When a process of the test's own began, as the kernel tells it.
#[cfg(target_os = "linux")]
fn began(pid: u32) -> u64 {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    let ticks: u64 = stat.rsplit_once(") ").unwrap().1.split_whitespace().nth(19).unwrap().parse().unwrap();
    let boot: u64 = std::fs::read_to_string("/proc/stat").unwrap().lines().find_map(|line| line.strip_prefix("btime ")?.trim().parse().ok()).unwrap();
    boot * 1_000_000 + ticks * 10_000
}

#[test]
fn a_clone_whose_folder_moonship_lists_is_never_taken_away() {
    let host = Host::new();
    let (orbit, _) = host.saved_repo();
    let atlas = host.0.join("Atlas");
    std::fs::create_dir(&atlas).unwrap();
    git(&atlas, &["init", "--quiet", "-b", "main"]);
    git(&atlas, &["commit", "--quiet", "--allow-empty", "-m", "Initial"]);
    host.ok(&["projects", "add", atlas.to_str().unwrap()]);
    for folder in [&orbit, &atlas] {
        std::fs::write(folder.join("work.txt"), "a day's work").unwrap();
    }
    let (pid, started) = (ended(), begun());
    // Git's number only, and Git gone: its notes are all there is.
    let gone = ended();
    note(&host, "0123456789abcdef0123456789abcdef", &format!(r#""folder":"{}","started":{started},"pid":{pid},"git":{gone},{}"#, orbit.display(), noted(&orbit)));
    // Git still runs, by its number, start and group: a process of the
    // test's own stands for it, and is ended; the folder is a project.
    let mut git_stand_in = stand_in();
    #[cfg(target_os = "linux")]
    {
        let (git_pid, git_started) = (git_stand_in.id(), began(git_stand_in.id()));
        note(&host, "fedcba9876543210fedcba9876543210", &format!(r#""folder":"{}","started":{started},"pid":{pid},"git":{git_pid},"gitStarted":{git_started},"group":{git_pid},{}"#, atlas.display(), noted(&atlas)));
    }

    let listed = host.ok(&["projects", "clones"]);
    std::thread::sleep(Duration::from_millis(300));
    let ended_by_look = git_stand_in.try_wait().unwrap().is_some();
    let _ = git_stand_in.kill();
    let _ = git_stand_in.wait();
    for folder in [&orbit, &atlas] {
        assert_eq!(std::fs::read_to_string(folder.join("work.txt")).ok().as_deref(), Some("a day's work"), "{} was taken away: {listed}", folder.display());
    }
    assert!(listed.contains("Moonship left it as it is."), "{listed}");
    // The look found Git running and ended it, and still kept the folder.
    assert!(!cfg!(target_os = "linux") || ended_by_look, "{listed}");
    // A command with too few words says how it goes on the command line;
    // a window, as another computer, is told it is unknown, as an earlier
    // Moonship tells it.
    assert!(host.fails(&["projects", "clone-stop"]).contains("Use projects settings"));
    let told = host.core(&["clone-stop"]);
    assert!(told[0] == 4 && String::from_utf8_lossy(&told).contains("Unknown Projects command."), "{}", String::from_utf8_lossy(&told));
}

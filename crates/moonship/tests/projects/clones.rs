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
    let text = format!(r#"{{"id":"{id}","url":"","shown":"/srv/lab.git","chosen":false,"state":"running","stage":"receiving","percent":10,"detail":"","said":"","workspace":"",{fields}}}"#);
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
    assert!(listed.contains(r#""state":"done""#) && listed.contains("but Moonship could not add it as a project: Add Project… takes it."), "{listed}");
}

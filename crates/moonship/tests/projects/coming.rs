//! A repository that is on its way to this computer: in the list from the
//! press on, whatever becomes of it. Bare repositories on this disk stand in
//! for the servers, and a small `ssh` that waits at a gate for the way there,
//! so that each moment of a clone can be looked at for as long as it takes.
use super::begin::{key, named, said_by_git};
use super::look::{LETS_IN, NO_KEY, SIGN_IN, instead, served, web};
use super::*;
use std::fs;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

/// An `ssh` that lets in to what is below `srv`: nothing is said while there
/// is a `gate` in the home folder, and no more than a part of the answer while
/// there is one in the `middle`.
const GATED: &str = r#"#!/bin/sh
for last; do :; done
echo came >> "$HOME/came"
while [ -e "$HOME/gate" ]; do sleep 0.05; done
cd "$HOME/srv" || exit 1
[ -e "$HOME/middle" ] || exec /bin/sh -c "$last"
/bin/sh -c "$last" | { dd bs=1 count=150000 2>/dev/null; while [ -e "$HOME/middle" ]; do sleep 0.05; done; cat; }
"#;

/// A computer that clones charm/gum, which has `trunk`, `fix/login` and pull
/// request 812, over the gate.
pub fn gated() -> Host {
    let host = Host::new();
    named(&host);
    served(&host, "charm/gum.git");
    // Something that takes its time.
    let (work, bare) = (host.0.join("made/charm-gum.git"), host.0.join("srv/charm/gum.git"));
    let mut n = 1u64;
    let noise: Vec<u8> = std::iter::repeat_with(|| {
        n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (n >> 33) as u8
    })
    .take(400_000)
    .collect();
    fs::write(work.join("noise"), noise).unwrap();
    git(&work, &["add", "."]);
    git(&work, &["commit", "--quiet", "-m", "Noise"]);
    git(&work, &["push", "--quiet", bare.to_str().unwrap(), "trunk"]);
    host.install("bin/ssh", GATED);
    fs::write(host.0.join("gate"), "").unwrap();
    host
}

pub fn opens(host: &Host, gate: &str) {
    let _ = fs::remove_file(host.0.join(gate));
}

/// Clone gum into `folder`, with `more` of the order.
pub fn clone(folder: &Path, more: &str) -> String {
    format!(r#"{{"kind":"clone","folder":"{}","address":"git@github.com:charm/gum.git"{more}}}"#, folder.display())
}

/// What the list says of what is on its way: nothing where nothing is.
pub fn coming(host: &Host) -> String {
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(r#""begin":1"#), "{list}");
    // The first `]` that closes it: no name here has one.
    list.split_once(r#""coming":["#).map_or_else(String::new, |(_, after)| after.split_once(']').unwrap().0.to_owned())
}

pub fn told(host: &Host, id: &str) -> String {
    host.ok(&["projects", "coming", id])
}

#[track_caller]
pub fn becomes(host: &Host, id: &str, state: &str) -> String {
    let mut last = String::new();
    until(|| {
        last = String::from_utf8_lossy(&host.run(&["projects", "coming", id]).stdout).into_owned();
        last.contains(&format!(r#""state":"{state}""#))
    });
    last.trim_end().to_owned()
}

/// Until nothing is on its way any more, and what the clone itself notes of
/// that is written: it would make the folder of a test anew that ended before.
#[track_caller]
pub fn arrives(host: &Host) {
    until(|| coming(host).is_empty());
    let clones = || fs::read_dir(host.0.join("state/restore.projects.clones")).into_iter().flatten().flatten();
    until(|| !clones().any(|clone| fs::read_to_string(clone.path()).is_ok_and(|clone| clone.contains(r#""state":"running""#))));
}

#[test]
fn a_repository_is_on_its_way_from_the_press_on_and_a_project_by_the_same_id_once_it_is_there() {
    let host = gated();
    let folder = host.0.join("Developer/tools/gum");
    let order = clone(&folder, r#","branch":"fix/login""#);
    let said = host.ok(&["projects", "begin", &key(1), &order]);
    let id = field(&said, "id").to_owned();
    assert_eq!(said, format!(r#"{{"version":1,"key":"{}","id":"{id}","folder":"{}","state":"coming","git":true}}"#, key(1), folder.display()));
    let row = coming(&host);
    assert!(row.starts_with(&format!(r#"{{"id":"{id}","key":"{}","folder":"{}","title":"gum","address":"github.com/charm/gum","state":"cloning","words":false,"since":"#, key(1), folder.display())), "{row}");
    let now = told(&host, &id);
    assert!(now.contains(r#""state":"cloning""#) && now.contains(r#""percent":0"#) && now.contains(r#""address":"git@github.com:charm/gum.git","branch":"fix/login""#) && now.contains(r#""said":[]"#), "{now}");
    // Both ways to ask for it are answered as the first was.
    assert_eq!(host.ok(&["projects", "begin", &key(1), &order]), said);
    assert_eq!(host.fails(&["projects", "begin", &key(2), &order]).trim_end(), "moonship: gum is still being cloned.");
    assert!(host.fails(&["projects", "coming-done", &id]).contains("Stop the clone first."));
    opens(&host, "gate");
    arrives(&host);
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(&format!(r#""id":"{id}""#)) && list.contains(r#""project":"gum""#) && list.contains(r#""origin":"github.com/charm/gum""#), "{list}");
    assert_eq!(said_by_git(&folder, &["branch", "--show-current"]), "fix/login");
    // It stands in the list a moment before its order is done with.
    until(|| !host.run(&["projects", "coming", &id]).status.success());
    assert_eq!(host.fails(&["projects", "coming", &id]).trim_end(), "moonship: Nothing is on its way there any more.");
    let there = said.replace(r#""state":"coming""#, r#""state":"there""#);
    assert_eq!(host.ok(&["projects", "begin", &key(1), &order]), there);
    host.ok(&["shutdown"]);
    assert_eq!(host.ok(&["projects", "begin", &key(1), &order]), there);
    // Stop comes too late, and changes nothing.
    let late = host.ok(&["projects", "coming-stop", &id]);
    assert!(late.contains(r#""late":true"#) && folder.join("README").is_file(), "{late}");
    assert_eq!(host.fails(&["projects", "begin", &key(3), &order]).trim_end(), "moonship: ~/Developer/tools/gum is there already.");
    // The next one goes beside it.
    assert!(host.ok(&["projects", "places"]).contains(&format!(r#""usual":"{}""#, folder.parent().unwrap().display())));
}

#[test]
fn a_clone_that_is_stopped_takes_away_what_it_made_and_gives_the_order_back() {
    let host = gated();
    fs::create_dir(host.0.join("Developer")).unwrap();
    // At once, before the server said a word, and in the middle of it.
    for (n, middle) in [(1, false), (2, true)] {
        let folder = host.0.join("Developer/by/charm/gum");
        if middle {
            fs::write(host.0.join("middle"), "").unwrap();
            opens(&host, "gate");
        }
        let said = host.ok(&["projects", "begin", &key(n), &clone(&folder, "")]);
        let id = field(&said, "id");
        if middle {
            until(|| integer(&told(&host, id), "percent") > 5);
            assert!(folder.join(".git").is_dir());
        }
        let stopped = host.ok(&["projects", "coming-stop", id]);
        assert!(stopped.contains(r#""state":"failed""#) && stopped.contains(r#""stopped":true"#) && !stopped.contains(r#""why""#) && stopped.contains(r#""address":"git@github.com:charm/gum.git""#), "{stopped}");
        // With the folders that were made for it alone.
        assert_eq!(fs::read_dir(host.0.join("Developer")).unwrap().count(), 0, "{n}");
        let row = coming(&host);
        assert!(row.contains(&format!(r#""id":"{id}""#)) && row.contains(r#""state":"failed","stopped":true"#), "{row}");
        host.ok(&["projects", "coming-done", id]);
        arrives(&host);
        // What came back is nobody's any more.
        assert_eq!(host.fails(&["projects", "begin", &key(n), &clone(&folder, "")]).trim_end(), "moonship: That was taken back.");
        host.ok(&["projects", "coming-done", id]);
        opens(&host, "middle");
    }
    assert!(!host.ok(&["projects", "list"]).contains(r#""project":"#));
    // Nobody stopped it for them: no word of a failure.
    assert!(host.ok(&["list", "notifications", "--json"]).contains(r#""unread":0"#));
}

#[test]
fn a_clone_that_fails_says_why_in_one_sentence_rings_and_leaves_nothing() {
    let host = gated();
    opens(&host, "gate");
    let folder = host.0.join("work/gum");
    let mut n = 10;
    let mut fails = |order: String, env: Option<&str>| {
        n += 1;
        let mut begin = host.command(&["projects", "begin", &key(n), &order]);
        begin.envs(env.map(|ms| ("MOONSHIP_TEST_SILENCE_MS", ms)));
        let out = begin.output().unwrap();
        let said = String::from_utf8(out.stdout).unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let id = field(&said, "id").to_owned();
        let failed = becomes(&host, &id, "failed");
        assert!(!host.0.join("work").exists(), "{failed}");
        assert!(coming(&host).contains(&format!(r#""why":"{}""#, field(&failed, "why"))));
        until(|| host.ok(&["list", "notifications", "--json"]).contains(field(&failed, "why")));
        host.ok(&["projects", "coming-done", &id]);
        failed
    };
    let at = |address: &str| format!(r#"{{"kind":"clone","folder":"{}","address":"{address}"}}"#, folder.display());
    // No key, and no login either: the way that was asked for says why.
    host.install("bin/ssh", NO_KEY);
    instead(&host, "https://github.com/", &web(SIGN_IN));
    let refused = fails(at("git@github.com:charm/gum.git"), None);
    assert_eq!(field(&refused, "why"), "github.com does not let this computer read it.", "{refused}");
    assert!(refused.contains("Permission denied (publickey).") && refused.contains("Cloning over HTTPS instead also failed"), "{refused}");
    assert!(host.ok(&["list", "notifications", "--json"]).contains("Couldn’t clone gum"));
    // A server that says nothing is asked twice, and is not said to refuse.
    let slow = web("");
    instead(&host, "https://slow.example.com/", &slow);
    let silent = fails(at("https://slow.example.com/charm/gum"), Some("500"));
    assert_eq!(field(&silent, "why"), "slow.example.com did not answer.", "{silent}");
    host.install("bin/ssh", LETS_IN);
    let missing = fails(at("git@none.example.com:charm/none.git"), None);
    assert_eq!(field(&missing, "why"), "none.example.com has no such repository, or does not show it to this computer.", "{missing}");
    assert!(!host.ok(&["projects", "list"]).contains(r#""project":"#));
}

#[test]
fn a_server_that_says_nothing_is_waited_for_by_its_name_and_gone_on_with_when_it_answers() {
    let host = gated();
    let folder = host.0.join("gum");
    let mut begin = host.command(&["projects", "begin", &key(1), &clone(&folder, "")]);
    // Waited for after a twelfth of it, given up after all of it.
    let said = String::from_utf8(begin.env("MOONSHIP_TEST_SILENCE_MS", "6000").output().unwrap().stdout).unwrap();
    let id = field(&said, "id").to_owned();
    until(|| told(&host, &id).contains(r#""waits":"github.com""#));
    // The line was given up once, and is asked anew.
    until(|| fs::read_to_string(host.0.join("came")).is_ok_and(|came| came.lines().count() == 2));
    opens(&host, "gate");
    arrives(&host);
    assert!(folder.join("noise").is_file() && host.ok(&["projects", "list"]).contains(r#""project":"gum""#));
}

#[test]
fn a_login_in_an_address_reaches_git_and_is_told_and_kept_nowhere() {
    let host = gated();
    let asked = host.0.join("asked");
    instead(&host, "https://ada:s3cret@git.example.com/", &web(SIGN_IN));
    let order = format!(r#"{{"kind":"clone","folder":"{}","address":"https://ada:s3cret@git.example.com/charm/gum.git"}}"#, asked.display());
    let said = host.ok(&["projects", "begin", &key(1), &order]);
    let failed = becomes(&host, field(&said, "id"), "failed");
    assert!(failed.contains(r#""address":"https://git.example.com/charm/gum.git""#) && !failed.contains("s3cret"), "{failed}");
    let mut folders = vec![host.0.join("state")];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap().flatten() {
            if entry.path().is_dir() {
                folders.push(entry.path());
            } else {
                let kept = fs::read(entry.path()).unwrap_or_default();
                assert!(!String::from_utf8_lossy(&kept).contains("s3cret"), "{}", entry.path().display());
            }
        }
    }
}

#[test]
fn only_a_folder_that_nobody_else_has_touched_goes_with_a_clone_that_did_not_end() {
    let host = gated();
    opens(&host, "gate");
    fs::write(host.0.join("middle"), "").unwrap();
    let folder = host.0.join("Developer/gum");
    let begin = |n: u32| {
        let said = host.ok(&["projects", "begin", &key(n), &clone(&folder, "")]);
        let id = field(&said, "id").to_owned();
        until(|| folder.join(".git/objects").is_dir() && integer(&told(&host, &id), "percent") > 5);
        id
    };
    // Somebody put a file into it while it went on.
    let id = begin(1);
    fs::write(folder.join("notes.txt"), "a day's work").unwrap();
    let stopped = host.ok(&["projects", "coming-stop", &id]);
    assert_eq!(fs::read_to_string(folder.join("notes.txt")).ok().as_deref(), Some("a day's work"), "{stopped}");
    assert!(stopped.contains("Something else is in ~/Developer/gum by now. Moonship left it as it is."), "{stopped}");
    host.ok(&["projects", "coming-done", &id]);
    assert_eq!(host.fails(&["projects", "begin", &key(2), &clone(&folder, "")]).trim_end(), "moonship: ~/Developer/gum is there already.");
    // Somebody took it away and has the name for something of their own.
    fs::remove_dir_all(&folder).unwrap();
    let id = begin(3);
    fs::rename(&folder, host.0.join("Developer/away")).unwrap();
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("notes.txt"), "another day's work").unwrap();
    let stopped = host.ok(&["projects", "coming-stop", &id]);
    assert_eq!(fs::read_to_string(folder.join("notes.txt")).ok().as_deref(), Some("another day's work"), "{stopped}");
    // What the finder of a Mac leaves in every folder is nobody's.
    fs::remove_dir_all(&folder).unwrap();
    host.ok(&["projects", "coming-done", &id]);
    let id = begin(4);
    fs::write(folder.join(".DS_Store"), "").unwrap();
    host.ok(&["projects", "coming-stop", &id]);
    assert!(!folder.exists());
}

#[test]
fn a_clone_goes_on_without_the_core_and_one_whose_own_process_ended_says_so_and_is_tried_again() {
    let host = gated();
    let folder = host.0.join("gum");
    let said = host.ok(&["projects", "begin", &key(1), &clone(&folder, "")]);
    let id = field(&said, "id").to_owned();
    // The Core takes an update, then ends and begins again with whoever asks.
    host.ok(&["handoff"]);
    assert!(coming(&host).contains(r#""state":"cloning""#));
    host.ok(&["shutdown"]);
    opens(&host, "gate");
    arrives(&host);
    assert!(host.ok(&["projects", "list"]).contains(&format!(r#""id":"{id}""#)));

    // Its own process is killed, as a crash or a restart of the computer ends it.
    fs::write(host.0.join("middle"), "").unwrap();
    let folder = host.0.join("second/gum");
    let said = host.ok(&["projects", "begin", &key(2), &clone(&folder, "")]);
    let id = field(&said, "id").to_owned();
    until(|| integer(&told(&host, &id), "percent") > 5);
    let job = fs::read_to_string(host.0.join("state/restore.projects.clones").join(&id)).unwrap();
    let pid = integer(&job, "pid").to_string();
    assert!(Command::new("/bin/kill").args(["-9", &pid]).status().unwrap().success());
    let failed = becomes(&host, &id, "failed");
    assert_eq!(field(&failed, "why"), "The clone stopped before it ended.", "{failed}");
    assert!(!host.0.join("second").exists(), "{failed}");
    opens(&host, "middle");
    host.ok(&["projects", "coming-done", &id]);
    host.ok(&["projects", "begin", &key(3), &clone(&folder, "")]);
    arrives(&host);
    assert!(folder.join("noise").is_file());
}

#[test]
fn a_clone_that_ends_after_moonship_was_shut_down_begins_none_for_the_news() {
    // One whose tab nothing is kept of, and one that nothing waits for and
    // whose server is away.
    for (start, state) in [(r#","start":{"agent":"","name":"Look"}"#, "stopped"), ("", "failed")] {
        let host = gated();
        instead(&host, "https://github.com/", &web(SIGN_IN));
        let folder = host.0.join("gum");
        let said = host.ok(&["projects", "begin", &key(1), &clone(&folder, start)]);
        let id = field(&said, "id").to_owned();
        host.ok(&["shutdown"]);
        if start.is_empty() {
            fs::rename(host.0.join("srv"), host.0.join("away")).unwrap();
            opens(&host, "gate");
        } else {
            for tabs in ["restore", "restore.flushed"] {
                let _ = fs::remove_file(host.0.join("state").join(tabs));
            }
        }
        let job = || fs::read_to_string(host.0.join("state/restore.projects.clones").join(&id)).unwrap_or_default();
        assert!(comes(|| job().contains(&format!(r#""state":"{state}""#))), "{}", job());
        // Long enough for one that was begun to be there.
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(100));
            assert!(UnixStream::connect(host.0.join("r/core.sock")).is_err(), "{state}");
        }
        assert!(!folder.exists());
        // Whoever begins Moonship again finds it in the list, to try it again.
        let failed = coming(&host);
        assert!(failed.contains(&format!(r#""id":"{id}""#)) && failed.contains(r#""state":"failed""#), "{failed}");
    }
}

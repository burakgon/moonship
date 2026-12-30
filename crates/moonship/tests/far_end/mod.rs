//! The far end of a Bridge in the person's own login (ADR-0067), with the
//! stand-in for a login: over there the Core is of login 7, at the screen,
//! and what ssh begins is in the background, as on a Mac.
use super::*;

/// `there`, its Core begun in `login`, reached from here over ssh, which
/// begins in the background there and tells an address.
fn reached(there: Client, login: &str) -> Pair {
    assert!(there.command(&["layout"]).env("MOONSHIP_TEST_LOGIN", login).output().unwrap().status.success());
    std::fs::write(there.0.join("login"), "7 background").unwrap();
    std::fs::write(there.0.join("ssh-connection"), "192.0.2.7 50000 192.0.2.1 22").unwrap();
    Pair::through_to(there, "", "")
}

/// The far ends that the Core of `there` runs.
fn begun(there: &Client) -> Vec<String> {
    let core = std::fs::read_to_string(there.0.join("r/core.pid")).unwrap();
    let out = Command::new("pgrep").args(["-P", core.trim(), "-f", "bridge serve"]).output().unwrap();
    String::from_utf8(out.stdout).unwrap().split_whitespace().map(str::to_owned).collect()
}

/// The program ssh began over there last.
fn carrier(pair: &Pair) -> String {
    std::fs::read_to_string(pair.here.0.join("connections")).unwrap().lines().last().unwrap().to_owned()
}

fn signal(signal: &str, pid: &str) {
    assert!(Command::new("kill").args([signal, pid]).status().unwrap().success());
}

/// Whether nothing is left of process `pid`, not even one to collect.
fn gone(pid: &str) -> bool {
    Command::new("ps").args(["-o", "stat=", "-p", pid]).output().unwrap().stdout.is_empty()
}

/// Who `pid` is, as the Core of `there` tells whoever asks.
fn who(there: &Client, pid: &str) -> String {
    use std::io::{Read, Write};
    let mut core = std::os::unix::net::UnixStream::connect(there.0.join("r/core.sock")).unwrap();
    core.write_all(&[&5u32.to_le_bytes()[..], &[68], &pid.parse::<u32>().unwrap().to_le_bytes()].concat()).unwrap();
    let mut head = [0; 9];
    core.read_exact(&mut head).unwrap();
    assert_eq!(head[4], 18);
    let mut word = vec![0; u32::from_le_bytes(head[5..].try_into().unwrap()) as usize];
    core.read_exact(&mut word).unwrap();
    String::from_utf8(word).unwrap()
}

/// A Claude Code on `there` whose sign-in only a login at the screen can
/// read, as one in the login keychain: from the background it is signed out.
fn claude(there: &Client) {
    let bin = there.0.join(".local/bin");
    std::fs::create_dir_all(&bin).unwrap();
    let (known, locked) = (r#"[ -e "$HOME/signed-out" ]"#, r#"[ "${MOONSHIP_TEST_LOGIN%background}" != "$MOONSHIP_TEST_LOGIN" ]"#);
    let script = include_str!("../usage/claude.sh");
    assert_eq!(script.matches(known).count(), 2);
    write_lab_program(&bin.join("claude"), &script.replace(known, &format!("{known} || {locked}")));
    crate::stand_ins::ready_to_run(&bin.join("claude"));
}

const LEFT: &str = r#""plan":"Max","windows":[{"kind":"week","scope":"","used":76,"#;

#[test]
fn over_ssh_the_far_end_works_in_the_login_at_the_screen_and_what_ssh_began_carries_bytes() {
    let there = Client::new();
    claude(&there);
    let pair = reached(there, "7");
    let [far] = &begun(&pair.there)[..] else { panic!("{:?}", begun(&pair.there)) };
    let carrier = carrier(&pair);
    assert!(*far != carrier && !gone(&carrier));
    assert_eq!((who(&pair.there, far), who(&pair.there, &carrier)), ("person".to_owned(), "person".to_owned()));
    // What it asks there finds the person's sign-in.
    let told = pair.run(&["--on", "studio", "usage", "--json", "claude"]);
    assert!(told.contains(LEFT), "{told}");
    // A Terminal of its begins as ever: at home, and not as one over SSH.
    let id = pair.run(&["--on", "studio", "open", "--", "sh", "-c", "pwd; env | grep -c 'SSH_\\|MOONSHIP_BRIDGE'; echo ready"]);
    until(|| pair.there.ok(&["read", id.trim()]).contains("ready"));
    let screen = pair.there.ok(&["read", id.trim()]);
    assert!(screen.contains(pair.there.0.to_str().unwrap()) && screen.contains("\n0\n"), "{screen}");
    // As many bytes as it likes, both ways.
    let result = pair.run(&["bridge", "bench", "studio", "100"]);
    eprintln!("{result}");
    assert!(result.contains("MiB/s"), "{result}");
    // Listed once, by where it comes from; its Disconnect ends both.
    let list = pair.there.ok(&["bridge", "list"]);
    assert!(list.lines().count() == 1 && list.contains("192.0.2.7") && list.contains("incoming"), "{list}");
    pair.there.ok(&["bridge", "disconnect", list.split_ascii_whitespace().next().unwrap()]);
    until(|| gone(far) && gone(&carrier) && begun(&pair.there).is_empty());
    assert_eq!(pair.there.ok(&["bridge", "list"]), "");
}

#[test]
fn a_far_end_in_the_login_is_never_more_than_who_asked_and_nothing_is_left_of_it_however_it_ends() {
    let pair = reached(Client::new(), "7");
    let online = || pair.here.ok(&["bridge", "status", "studio"]).contains("online");
    let serves = || assert!(!pair.run(&["--on", "studio", "layout"]).contains("error"));
    // Held still, it outlives the one that asked for it: nobody's then, for
    // the next version of the Core too, which has it as its child.
    let far = begun(&pair.there).remove(0);
    signal("-STOP", &far);
    signal("-KILL", &carrier(&pair));
    until(|| who(&pair.there, &far) == "unseen");
    until(|| begun(&pair.there).len() == 2 && online());
    let next = begun(&pair.there).into_iter().find(|pid| *pid != far).unwrap();
    let core = std::fs::read_to_string(pair.there.0.join("r/core.pid")).unwrap();
    pair.there.ok(&["handoff"]);
    assert_eq!(std::fs::read_to_string(pair.there.0.join("r/core.pid")).unwrap(), core);
    assert_eq!((who(&pair.there, &far), who(&pair.there, &next)), ("unseen".to_owned(), "person".to_owned()));
    signal("-CONT", &far);
    until(|| gone(&far) && begun(&pair.there) == [next.clone()]);
    serves();
    // Killed, it takes the one that carries with it, and another takes its place.
    let carried = carrier(&pair);
    signal("-KILL", &next);
    until(|| gone(&next) && gone(&carried));
    until(|| begun(&pair.there).len() == 1 && online());
    // The Core killed: the far end works on, and leaves with its connection.
    let far = begun(&pair.there).remove(0);
    signal("-KILL", core.trim());
    until(|| std::fs::read_to_string(pair.there.0.join("r/core.pid")).is_ok_and(|now| now != core));
    until(|| pair.there.run(&["layout"]).status.success());
    assert!(!gone(&far) && begun(&pair.there).is_empty());
    serves();
    let carried = carrier(&pair);
    pair.run(&["bridge", "disconnect", "studio"]);
    until(|| gone(&far) && gone(&carried));
    assert_eq!(pair.there.ok(&["bridge", "list"]), "");
}

/// With nobody logged in at the screen, and where it begins at the screen
/// itself, as below the relay of the App: as ever.
#[test]
fn a_far_end_that_no_login_at_the_screen_can_do_better_serves_by_itself() {
    for (core, far) in [("7 background", "7 background"), ("7", "7")] {
        let there = Client::new();
        assert!(there.command(&["layout"]).env("MOONSHIP_TEST_LOGIN", core).output().unwrap().status.success());
        std::fs::write(there.0.join("login"), far).unwrap();
        let pair = Pair::through_to(there, "", "");
        assert_eq!(begun(&pair.there), Vec::<String>::new(), "{core:?} {far:?}");
        let id = pair.run(&["--on", "studio", "open", "--", "sh", "-c", "echo served; read x"]);
        until(|| pair.there.ok(&["read", id.trim()]).contains("served"));
        let list = pair.there.ok(&["bridge", "list"]);
        assert!(list.lines().count() == 1 && list.contains("Another computer"), "{list}");
    }
}

/// Claude Code says it is signed out where the login keychain is locked.
/// Asked from there, Moonship says so neither to a phone nor to the window,
/// which reads the same file.
#[test]
fn a_sign_in_that_cannot_be_read_from_the_background_loses_nothing_that_was_read() {
    let there = Client::new();
    claude(&there);
    let read = there.command(&["usage", "--json", "claude"]).env("MOONSHIP_TEST_LOGIN", "7").output().unwrap();
    let read = String::from_utf8(read.stdout).unwrap();
    assert!(read.contains(LEFT), "{read}");
    // A reading of long ago, as after a night at the login window.
    type Files = Vec<(PathBuf, String)>;
    let files = |pair: &Client| -> (Files, Files) { std::fs::read_dir(pair.0.join("r/plans")).unwrap().flatten().map(|file| (file.path(), std::fs::read_to_string(file.path()).unwrap())).partition(|(file, _)| file.extension().is_none()) };
    let plans = |pair: &Client| files(pair).0;
    // Beside it stands who was signed in.
    let known = files(&there).1;
    assert_eq!(known.len(), 1, "{known:?}");
    let [(file, text)] = &plans(&there)[..] else { panic!("{:?}", plans(&there)) };
    let long_ago = text.split_once('\n').map(|(_, rest)| format!("1766000000\n{rest}")).unwrap();
    std::fs::write(file, &long_ago).unwrap();
    // Nobody is logged in at its screen: the far end is in the background.
    let pair = reached(there, "7 background");
    let told = pair.run(&["--on", "studio", "usage", "--json", "claude"]);
    assert!(told.contains(LEFT) && told.contains("\"read\":1766000000,"), "{told}");
    assert_eq!(plans(&pair.there), [(file.clone(), long_ago)]);
    // With nothing to tell, it says what it is; a "signed out" kept there,
    // as an earlier one wrote it, is no more than that.
    for kept in [None, text.split_once("\n{").map(|(head, _)| format!("1766000000{}\n{{\"problem\":\"signed out\"}}", &head[head.find('\n').unwrap()..]))] {
        match &kept {
            Some(kept) => std::fs::write(file, kept).unwrap(),
            None => std::fs::remove_file(file).unwrap(),
        }
        let told = pair.run(&["--on", "studio", "usage", "--json", "claude"]);
        assert!(told.contains(r#""problem":"failed","why":"This Mac’s keychain is locked, so Claude Code’s sign-in cannot be read. Log in at the Mac, then refresh.""#), "{told}");
        assert_eq!(files(&pair.there), (kept.map(|kept| (file.clone(), kept)).into_iter().collect(), known.clone()));
    }
    // One in the login that is signed out is, and is kept so.
    std::fs::write(pair.there.0.join("signed-out"), "").unwrap();
    let told = pair.there.command(&["usage", "--json", "claude"]).env("MOONSHIP_TEST_LOGIN", "7").output().unwrap();
    assert!(String::from_utf8_lossy(&told.stdout).contains(r#""problem":"signed out""#), "{told:?}");
    assert!(plans(&pair.there)[0].1.ends_with("{\"problem\":\"signed out\"}"));
}

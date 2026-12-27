//! Who asked, on the road a real agent goes: a program in a Terminal that
//! went to the background as `( … & )` leaves one, with MOONSHIP_TERMINAL
//! taken away, asks one word of each part that only a person may, and is
//! refused, while the person's own command does it. The same on the way to
//! another computer, written straight to this computer's Bridge.
use super::*;

/// A workspace made for a task in `project`: its id.
fn workspace(host: &Host, project: &str, name: &str) -> String {
    host.ok(&["projects", "create", project, name]);
    let list = host.ok(&["projects", "list"]);
    let row = list.split(r#"{"id":""#).find(|row| row.contains(&format!(r#""name":"{name}""#))).unwrap_or_else(|| panic!("{list}"));
    row[..32].to_owned()
}

/// `moonship` as a program in a Terminal of `host` calls it, in its home.
pub fn moonship(host: &Host) -> String {
    format!(
        "HOME='{home}' TMPDIR='{home}' MOONSHIP_RUNTIME_DIR='{home}/r' MOONSHIP_RESTORE='{home}/state/restore' MOONSHIP_SETTINGS='{home}/config/settings' '{bin}'",
        home = host.0.display(),
        bin = env!("CARGO_BIN_EXE_moonship"),
    )
}

/// Runs `script` in a Terminal of `host`, gone to the background on its
/// own, its parent ended and MOONSHIP_TERMINAL taken away, while the
/// Terminal stays open; what it wrote to `out` once it says `end`.
pub fn gone_from_its_terminal(host: &Host, script: &str) -> String {
    let (path, out) = (host.0.join("asks.sh"), host.0.join("asked"));
    std::fs::write(&path, format!("{script}\necho end\n")).unwrap();
    let line = format!("( env -u MOONSHIP_TERMINAL sh '{}' > '{}' 2>&1 & ); exec cat", path.display(), out.display());
    host.ok(&["open", "--", "/bin/sh", "-c", &line]);
    until(|| std::fs::read_to_string(&out).is_ok_and(|text| text.ends_with("end\n")));
    std::fs::read_to_string(&out).unwrap()
}

/// What `said` holds after `== asked`, up to the next.
fn answer<'a>(said: &'a str, asked: &str) -> &'a str {
    said.split(&format!("== {asked}\n")).nth(1).and_then(|rest| rest.split("\n== ").next()).unwrap_or_else(|| panic!("{asked}: {said}")).trim_end().trim_end_matches("end").trim_end()
}

#[test]
fn a_program_gone_from_its_terminal_does_nothing_only_a_person_may_and_the_person_does() {
    let host = Host::new();
    let (repo, project) = host.saved_repo();
    let root = repo.to_str().unwrap();
    let workspace = workspace(&host, &project, "Fix login");
    assert_eq!(host.ok(&["profiles", "add", "claude", "Work"]), "claude@work");
    // One word of each part that only a person may.
    let asks: [(&str, Vec<&str>); 4] = [
        ("settings", vec!["projects", "settings", root, "variable", "TOKEN=taken"]),
        ("actions", vec!["projects", "actions", root, "add", "Boot", "echo hi", "--when", "made"]),
        ("sidebar", vec!["list", "archive", &workspace]),
        ("profiles", vec!["profiles", "set", "claude@work", "name", "Taken"]),
    ];
    let quoted = |words: &[&str]| words.iter().map(|word| format!("'{word}'")).collect::<Vec<_>>().join(" ");
    let script: Vec<String> = asks.iter().map(|(part, words)| format!("echo '== {part}'; {} {} 2>&1; echo \"exit $?\"", moonship(&host), quoted(words))).collect();
    let said = gone_from_its_terminal(&host, &script.join("\n"));
    for (part, _) in &asks {
        let told = answer(&said, part);
        assert!(told.contains("Moonship cannot tell a person from a program inside a Terminal, so nothing there can") && told.contains("Use the App, or a shell outside Moonship.") && told.ends_with("exit 1"), "{part}: {said}");
    }
    // Nothing changed.
    let settings = || host.ok(&["projects", "settings", root]);
    let actions = || host.ok(&["projects", "actions", root]);
    let rows = || host.ok(&["list", "rows"]);
    // As the file has them: no agent is installed here to list them.
    let profiles = || std::fs::read_to_string(host.0.join("config/profiles")).unwrap_or_default();
    assert!(!settings().contains("TOKEN"), "{}", settings());
    assert!(!actions().contains("Boot"), "{}", actions());
    assert!(!rows().contains("archived"), "{}", rows());
    assert!(!profiles().contains("Taken"), "{}", profiles());
    // The person's own command, the test's: each goes through.
    for (_, words) in &asks {
        host.ok(words);
    }
    assert!(settings().contains("TOKEN"), "{}", settings());
    assert!(actions().contains("Boot"), "{}", actions());
    assert!(rows().contains("archived"), "{}", rows());
    assert!(profiles().contains("Taken"), "{}", profiles());
}

/// What a program writes to a socket, and what it is answered: a frame
/// given in hex, and the answer's tag and words after it.
const WRITER: &str = r#"use strict; use IO::Socket::UNIX;
my ($path, $hex, $out) = @ARGV;
my $body = pack("H*", $hex);
my $s = IO::Socket::UNIX->new(Peer => $path) or die "connect: $!";
print $s pack("V", length $body) . $body;
my $told = "closed";
my $len = "";
if (read($s, $len, 4) == 4) { my $reply = ""; read($s, $reply, unpack("V", $len)); $told = unpack("C", $reply) . " " . substr($reply, 5); }
open(my $f, ">", "$out.part") or die; print $f "$told\n"; close $f; rename("$out.part", $out);
"#;

/// A request of the list, as a frame without its length.
fn list_frame(words: &[&str]) -> Vec<u8> {
    let mut frame = vec![130];
    frame.extend((words.len() as u32).to_le_bytes());
    for word in words {
        frame.extend((word.len() as u32).to_le_bytes());
        frame.extend(word.as_bytes());
    }
    frame
}

#[test]
fn a_frame_a_program_writes_to_this_computers_bridge_does_nothing_only_a_person_may_there() {
    use std::os::unix::fs::FileTypeExt;
    let (there, here) = (Host::new(), Host::new());
    let (_, project) = there.saved_repo();
    let workspace = workspace(&there, &project, "Fix login");
    here.bridge_to(&there);
    let socket = std::fs::read_dir(here.0.join("r"))
        .unwrap()
        .flatten()
        .find(|e| e.file_type().unwrap().is_socket() && e.path().extension().is_some_and(|ext| ext.len() == 12))
        .unwrap()
        .path();
    let archive = list_frame(&["archive", &workspace]);
    let hex: String = archive.iter().map(|byte| format!("{byte:02x}")).collect();
    std::fs::write(here.0.join("writer.pl"), WRITER).unwrap();
    let out = here.0.join("told");
    // From a Terminal of this computer, gone to the background: the frame
    // straight to the Bridge's socket, and the command's own through it.
    let script = format!(
        "/usr/bin/perl '{writer}' '{socket}' {hex} '{out}'\necho '== profiles'; {moonship} --on studio profiles add claude Taken 2>&1; echo \"exit $?\"",
        writer = here.0.join("writer.pl").display(),
        socket = socket.display(),
        out = out.display(),
        moonship = moonship(&here),
    );
    let said = gone_from_its_terminal(&here, &script);
    let told = std::fs::read_to_string(&out).unwrap();
    assert!(told.starts_with("4 Moonship cannot tell a person from a program inside a Terminal, so nothing there can archive a workspace. Use the App, or a shell outside Moonship."), "{told}");
    let profiles = answer(&said, "profiles");
    assert!(profiles.contains("Moonship cannot tell a person from a program inside a Terminal, so nothing there can change a profile") && profiles.ends_with("exit 1"), "{said}");
    // Nothing changed there.
    assert!(!there.ok(&["list", "rows"]).contains("archived"));
    assert!(!std::fs::read_to_string(there.0.join("config/profiles")).unwrap_or_default().contains("Taken"));
    // The same frame from a person here, as the App's connection is: it
    // goes, and the computer there takes its Bridge for a person, as a
    // phone's.
    let reply = here.frame(&archive).read();
    assert_eq!((reply[0], &reply[5..]), (18, &br#"{"done":true}"#[..]), "{}", String::from_utf8_lossy(&reply));
    assert!(there.ok(&["list", "rows"]).contains("archived"));
}

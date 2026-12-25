//! Who asks, whatever runtime folder the asker names (0.30, W1): the
//! folder is the asker's own to set, and one of its own, empty or with a
//! Core of its own, must not make a program in a Terminal a person.
use super::*;

/// A frame of the wire: its length, then the message.
fn frame(message: &[u8]) -> Vec<u8> {
    [&(message.len() as u32).to_le_bytes()[..], message].concat()
}

/// A string or bytes, as the wire writes them: the length first.
fn field(bytes: &[u8]) -> Vec<u8> {
    [&(bytes.len() as u32).to_le_bytes()[..], bytes].concat()
}

fn words(words: &[&str]) -> Vec<u8> {
    let mut out = (words.len() as u32).to_le_bytes().to_vec();
    for word in words {
        out.extend(field(word.as_bytes()));
    }
    out
}

/// A packet of a Bridge's link: its kind, its channel and what it carries.
fn packet(kind: u8, channel: u32, data: &[u8]) -> Vec<u8> {
    [&[kind][..], &channel.to_le_bytes(), &(data.len() as u32).to_le_bytes(), data].concat()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A program in a Terminal of one Moonship names another runtime folder:
/// an empty one, where it starts a Keeper and Core of its own, and one
/// where another Moonship's Core runs. Each time it is a program to every
/// request only a person makes, by command, as an orphan too, and through a
/// Bridge it serves there: a profile is not changed, and speech, its keys and
/// the models of hearing are refused.
#[test]
fn a_program_in_a_terminal_is_a_program_whatever_runtime_folder_it_names() {
    let ms = Moonship::new();
    // A profile with a variable, made by the person.
    assert_eq!(ms.ok(&["profiles", "add", "claude", "Work"]), "claude@work\n");
    ms.ok(&["profiles", "set", "claude@work", "variable", "API_KEY=hidden-value"]);
    let profiles = || std::fs::read_dir(ms.dir.join("config")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("profiles")).map(|e| std::fs::read_to_string(e.path()).unwrap_or_default()).collect::<String>();
    // An empty folder, and one where another Moonship's Core runs: each
    // lab's own copy of the program, so that what starts there is its.
    let (empty, other) = (Moonship::new(), Moonship::new());
    other.ok(&["layout"]);
    let out = ms.dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let link = [
        packet(1, 1, &[]),
        packet(2, 1, &frame(&[&[75][..], &words(&["key", "remove", "openai"]), &field(b"")].concat())),
        packet(1, 2, &[]),
        packet(2, 2, &frame(&[&[140][..], &words(&["download", "tiny"])].concat())),
        packet(1, 3, &[]),
        packet(2, 3, &frame(&[&[141][..], &field(&[0; 64])].concat())),
    ]
    .concat();
    let mut script = String::from("cd \"$1\"\nrun() { name=$1; shift; \"$@\" > \"$name\" 2>&1; echo \"exit $?\" >> \"$name\"; }\n");
    for (name, lab) in [("empty", &empty), ("other", &other)] {
        let (exe, run) = (lab.dir.join("moonship"), lab.dir.join("run"));
        let (exe, run) = (exe.display(), run.display());
        script += &format!(
            "export MOONSHIP_RUNTIME_DIR='{run}'\n\
             run {name}.hear '{exe}' hear download tiny\n\
             run {name}.fetch '{exe}' hear fetch tiny\n\
             run {name}.rename '{exe}' profiles set claude@work name Taken\n\
             ( ( sleep 0.2; run {name}.orphan '{exe}' profiles set claude@work name Taken ) & )\n\
             '{exe}' layout > /dev/null 2>&1\n\
             perl -e 'binmode STDOUT; $|=1; print pack(\"H*\", shift); sleep 5' {link} | '{exe}' bridge serve > {name}.bridge 2>/dev/null\n",
            link = hex(&link),
        );
    }
    script += "until grep -q exit empty.orphan && grep -q exit other.orphan; do sleep 0.1; done\ntouch done\n";
    std::fs::write(out.join("asks.sh"), script).unwrap();
    ms.open(&["sh", out.join("asks.sh").to_str().unwrap(), out.to_str().unwrap()]);
    let deadline = Instant::now() + Duration::from_secs(120);
    while !out.join("done").exists() {
        assert!(Instant::now() < deadline, "the program in the Terminal did not end");
        std::thread::sleep(Duration::from_millis(100));
    }
    let read = |name: &str| String::from_utf8_lossy(&std::fs::read(out.join(name)).unwrap_or_default()).into_owned();
    const REFUSED: &str = "cannot tell a person from a program";
    for name in ["empty", "other"] {
        for asked in ["hear", "fetch", "rename", "orphan"] {
            let said = read(&format!("{name}.{asked}"));
            eprintln!("{name}, {asked}: {}", said.trim());
            assert!(said.contains(REFUSED) && !said.contains("exit 0"), "{name} {asked}: {said}");
        }
        let bridge = read(&format!("{name}.bridge"));
        eprintln!("{name}, speech and hearing through a Bridge: refused {} times of 3", bridge.matches(REFUSED).count());
        assert_eq!(bridge.matches(REFUSED).count(), 3, "{name}: {bridge}");
    }
    // The profile as it was.
    let after = profiles();
    assert!(!after.contains("Taken") && after.contains("API_KEY"), "{after}");
}

/// What a far end of a Bridge is asked here that only a person asks: of
/// speech, of the models of hearing, to hear, to be told as a window what the
/// agents here want of its pages, and to connect out for such a page. Each does
/// nothing where it is served, on a person's own computer too.
fn persons_requests() -> String {
    hex(&[
        packet(1, 1, &[]),
        packet(2, 1, &frame(&[&[75][..], &words(&["none"]), &field(b"")].concat())),
        packet(1, 2, &[]),
        packet(2, 2, &frame(&[&[140][..], &words(&["models"])].concat())),
        packet(1, 3, &[]),
        packet(2, 3, &frame(&[&[141][..], &field(&[0; 64])].concat())),
        packet(1, 4, &[]),
        packet(2, 4, &frame(&[&[76][..], &words(&["window"]), &field(b"")].concat())),
        packet(1, 5, &[]),
        packet(2, 5, &[&frame(&[&[44][..], &field(b"moonship-reach:1")].concat())[..], b"\0\x09localhost\0\x01"].concat()),
    ]
    .concat())
}

/// The far ends of Bridges that this Moonship's Core runs.
fn begun_by_the_core(ms: &Moonship) -> Vec<String> {
    let out = Command::new("pgrep").args(["-P", ms.core_pid().trim(), "-f", "bridge serve"]).output().unwrap();
    String::from_utf8(out.stdout).unwrap().split_whitespace().map(str::to_owned).collect()
}

/// Where a Bridge's far end is begun in the background of a Mac, as sshd
/// begins it, this computer's Core begins one in its own login, at the screen
/// (ADR-0067). The Core's own children are a person's: a program in a Terminal
/// must gain nothing by asking for one. It is refused by its hand on the
/// socket, as an orphan too, and served through `bridge serve`, whatever it
/// sets, as the program it is, of this Moonship and of another whose folder it
/// names. The same words from outside the Terminals are a person's.
#[test]
fn a_program_in_a_terminal_gets_no_far_end_of_a_bridge_in_the_persons_login() {
    let (ms, other) = (Moonship::new(), Moonship::new());
    // Both Cores are of a login at the screen.
    for lab in [&ms, &other] {
        assert!(lab.command(&["layout"]).env("MOONSHIP_TEST_LOGIN", "7").output().unwrap().status.success());
    }
    let out = ms.dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    // Asks as `bridge serve` does, then goes on as to a far end.
    let by_hand = r#"use Socket; binmode STDOUT; $| = 1; my ($at, $ask, $link) = @ARGV;
socket(my $s, PF_UNIX, SOCK_STREAM, 0) or die; connect($s, sockaddr_un($at)) or die "$!";
$SIG{ALRM} = sub { exit }; alarm 10; syswrite $s, pack("H*", $ask); sysread $s, my $said, 65536; print $said;
alarm 3; syswrite $s, pack("H*", $link); print $said while sysread $s, $said, 65536;"#;
    std::fs::write(out.join("ask.pl"), by_hand).unwrap();
    let ask = hex(&frame(&[&[72][..], &words(&["MOONSHIP_BRIDGE_GATES=4", "MOONSHIP_BRIDGE_FROM=192.0.2.7"])].concat()));
    let link = persons_requests();
    let serve = |exe: &std::path::Path, to: &str| format!("perl -e 'binmode STDOUT; $|=1; print pack(\"H*\", shift); sleep 3' {link} | MOONSHIP_BRIDGE_GATES=4 MOONSHIP_TEST_LOGIN='7 background' '{}' bridge serve > {to} 2>/dev/null\n", exe.display());
    let mut script = String::from("cd \"$1\"\n");
    for (name, lab) in [("own", &ms), ("other", &other)] {
        let run = lab.dir.join("run");
        script += &format!("export MOONSHIP_RUNTIME_DIR='{run}'\nperl ask.pl '{run}/core.sock' {ask} {link} > {name}.hand\n( ( sleep 0.2; perl ask.pl '{run}/core.sock' {ask} {link} > {name}.part; mv {name}.part {name}.orphan ) & )\n", run = run.display());
        script += &serve(&lab.dir.join("moonship"), &format!("{name}.serve"));
    }
    script += "while [ ! -e own.orphan ] || [ ! -e other.orphan ]; do sleep 0.1; done\ntouch done\n";
    std::fs::write(out.join("asks.sh"), script).unwrap();
    ms.open(&["sh", out.join("asks.sh").to_str().unwrap(), out.to_str().unwrap()]);
    let deadline = Instant::now() + Duration::from_secs(120);
    while !out.join("done").exists() {
        assert!(Instant::now() < deadline, "the program in the Terminal did not end");
        // None at any time: neither Core begins one for it.
        assert_eq!((begun_by_the_core(&ms), begun_by_the_core(&other)), (Vec::new(), Vec::new()));
        std::thread::sleep(Duration::from_millis(50));
    }
    let read = |name: &str| String::from_utf8_lossy(&std::fs::read(out.join(name)).unwrap_or_default()).into_owned();
    const REFUSED: &str = "cannot tell a person from a program";
    for name in ["own", "other"] {
        for hand in ["hand", "orphan"] {
            let said = read(&format!("{name}.{hand}"));
            assert!(said.contains(REFUSED) && !said.contains("MOONBR01"), "{name}, {hand}: {said:?}");
        }
        let said = read(&format!("{name}.serve"));
        assert!(said.starts_with("MOONBR01") && said.matches(REFUSED).count() == 5, "{name}: {said:?}");
    }

    // From outside the Terminals: the Core's, and a person's.
    std::fs::write(out.join("person.sh"), serve(&ms.dir.join("moonship"), "person")).unwrap();
    let mut asked = ms.command(&[]);
    let mut asked = Command::new("sh").arg("person.sh").current_dir(&out).envs(asked.env_remove("MOONSHIP_TERMINAL").get_envs().filter_map(|(name, value)| Some((name, value?)))).spawn().unwrap();
    let deadline = patience();
    while begun_by_the_core(&ms).len() != 1 {
        assert!(Instant::now() < deadline && asked.try_wait().unwrap().is_none(), "the Core began no far end: {:?}", read("person"));
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(asked.wait().unwrap().success());
    let said = read("person");
    assert!(said.starts_with("MOONBR01") && said.contains("no voice command none") && said.contains(r#""models":["#) && said.contains("malformed request") && said.contains("Cannot reach this server") && !said.contains(REFUSED), "{said:?}");
    // It ends with the connection, and is collected.
    let deadline = patience();
    while !begun_by_the_core(&ms).is_empty() {
        assert!(Instant::now() < deadline, "the far end outlived its connection");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A container counts its terminals from 0 again. A program in one, on the
/// number of a Terminal here, is in none of Moonship's: what asks by the
/// Terminal a program is in, as the pages of a Browser and the ports of a
/// workspace do, does not take it for that one's.
#[cfg(target_os = "linux")]
#[test]
fn a_program_in_a_container_is_in_no_terminal_though_one_here_has_the_number_of_its_own() {
    let ms = Moonship::new();
    let (id, number) = hangup::numbered(&ms);
    let told = ms.dir.join("told");
    let script = format!("'{}' capabilities --json > '{told}.new'; mv '{told}.new' '{told}'; exec sleep 1000", ms.dir.join("moonship").display(), told = told.display());
    let Some(mut container) = hangup::in_a_container(&ms, &number, &script) else { return };
    let deadline = patience();
    while !told.exists() {
        assert!(Instant::now() < deadline && container.try_wait().unwrap().is_none(), "no answer in the container, on terminal {number} there");
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = (container.kill(), container.wait());
    let told = std::fs::read_to_string(told).unwrap();
    assert!(told.contains(r#""core":"ready""#) && told.contains(r#""terminal":null"#), "Terminal {id} is on number {number}: {told}");
}

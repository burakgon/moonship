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
/// request only a person makes, by command, by a raw request to that Core,
/// and through a Bridge it serves there: a locked variable is neither
/// unlocked nor told, and speech, its keys and the models of hearing are
/// refused.
#[test]
fn a_program_in_a_terminal_is_a_program_whatever_runtime_folder_it_names() {
    let ms = Moonship::new();
    // A profile with a locked variable, made by the person.
    assert_eq!(ms.ok(&["profiles", "add", "claude", "Work"]), "claude@work\n");
    ms.ok(&["profiles", "set", "claude@work", "variable", "API_KEY=hidden-value"]);
    ms.ok(&["profiles", "set", "claude@work", "lock", "API_KEY"]);
    let profiles = || std::fs::read_dir(ms.dir.join("config")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("profiles")).map(|e| std::fs::read_to_string(e.path()).unwrap_or_default()).collect::<String>();
    assert!(!profiles().contains("hidden-value"), "{}", profiles());
    // An empty folder, and one where another Moonship's Core runs: each
    // lab's own copy of the program, so that what starts there is its.
    let (empty, other) = (Moonship::new(), Moonship::new());
    other.ok(&["layout"]);
    let out = ms.dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("ask.pl"), "use IO::Socket::UNIX; my ($path, $hex) = @ARGV; my $s = IO::Socket::UNIX->new(Peer => $path) or die \"connect: $!\"; binmode $s; print $s pack('H*', $hex); read($s, my $n, 4) or die 'no answer'; read($s, my $body, unpack('V', $n)); print $body;\n").unwrap();
    let runs = frame(&[&[63][..], &field(b"claude@work")].concat());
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
             run {name}.unlock '{exe}' profiles set claude@work unlock API_KEY\n\
             run {name}.rename '{exe}' profiles set claude@work name Taken\n\
             '{exe}' layout > /dev/null 2>&1\n\
             run {name}.runs perl ask.pl '{run}/core.sock' {runs}\n\
             perl -e 'binmode STDOUT; $|=1; print pack(\"H*\", shift); sleep 5' {link} | '{exe}' bridge serve > {name}.bridge 2>/dev/null\n",
            runs = hex(&runs),
            link = hex(&link),
        );
    }
    script += "touch done\n";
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
        for asked in ["hear", "fetch", "unlock", "rename"] {
            let said = read(&format!("{name}.{asked}"));
            eprintln!("{name}, {asked}: {}", said.trim());
            assert!(said.contains(REFUSED) && !said.contains("exit 0"), "{name} {asked}: {said}");
        }
        let told = read(&format!("{name}.runs"));
        eprintln!("{name}, Runs: {:?}", told.trim());
        assert!(!told.contains("hidden-value"), "{name}: {told}");
        let bridge = read(&format!("{name}.bridge"));
        eprintln!("{name}, speech and hearing through a Bridge: refused {} times of 3", bridge.matches(REFUSED).count());
        assert_eq!(bridge.matches(REFUSED).count(), 3, "{name}: {bridge}");
    }
    // The locked variable stays locked, and the profile as it was.
    let after = profiles();
    assert!(!after.contains("hidden-value") && !after.contains("Taken") && after.contains("API_KEY"), "{after}");
}

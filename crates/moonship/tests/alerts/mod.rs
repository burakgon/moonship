//! Alerts to a phone whose Moonship is closed: what the Core sends to the
//! relay, with a stand-in for the relay on this computer, and the phone's
//! own reading of the box.
use super::*;
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

/// The relay, as the Core sees it: it keeps each request it got, and
/// answers what the test says; nothing at all while that is no word.
struct Relay {
    port: u16,
    got: Arc<Mutex<Vec<String>>>,
    says: Arc<Mutex<String>>,
}

const SENT: &str = r#"{"answer":"sent"}"#;

impl Relay {
    fn start() -> Relay {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (got, says) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(SENT.to_owned())));
        let (keeps, answers) = (got.clone(), says.clone());
        std::thread::spawn(move || {
            let mut unanswered = Vec::new();
            for stream in listener.incoming().flatten() {
                let body = Relay::read(&stream);
                assert!(body.starts_with("POST /v1/send HTTP/1.1\n"), "{body}");
                let says = answers.lock().unwrap().clone();
                keeps.lock().unwrap().push(body.split_once('\n').unwrap().1.to_owned());
                if says.is_empty() {
                    unanswered.push(stream);
                    continue;
                }
                let _ = (&stream).write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{says}", says.len()).as_bytes());
            }
        });
        Relay { port, got, says }
    }

    /// A request: its first line, and its body.
    fn read(stream: &TcpStream) -> String {
        let mut reader = BufReader::new(stream);
        let (mut first, mut length) = (String::new(), 0);
        reader.read_line(&mut first).unwrap();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let line = line.trim().to_ascii_lowercase();
            if line.is_empty() {
                break;
            }
            // Nothing of the computer but what it must say.
            assert!(["host", "user-agent", "accept", "content-type", "content-length"].contains(&line.split(':').next().unwrap()), "{line}");
            assert!(!line.starts_with("user-agent") || line == "user-agent: moonship", "{line}");
            length = line.strip_prefix("content-length:").map_or(length, |n| n.trim().parse().unwrap());
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        format!("{}\n{}", first.trim(), String::from_utf8(body).unwrap())
    }

    fn says(&self, answer: &str) {
        *self.says.lock().unwrap() = answer.to_owned();
    }

    /// What it got, once that is so many, and no more a moment later.
    fn got(&self, count: usize) -> Vec<String> {
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.got.lock().unwrap().len() < count {
            assert!(Instant::now() < deadline, "the relay got {:?}, not {count}", self.got.lock().unwrap());
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(300));
        let got = self.got.lock().unwrap().clone();
        assert_eq!(got.len(), count, "{got:?}");
        got
    }
}

const ID: &str = "4f1c0a5b6d7e8f90112233445566778a";
const KEY: [u8; 32] = *b"a made-up key of thirty-two byte";

/// What a phone says of itself, `more` beside the rest.
fn phone(relay: &Relay, more: &str) -> String {
    let until = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() + 90 * 24 * 3600;
    format!(r#"{{"phone":"{ID}","name":"iPhone","key":"{}","relay":"http://127.0.0.1:{}","address":"{}","until":{until},"kinds":"asks,done,failed,limit"{more}}}"#, padded(&KEY), relay.port, "Address-1".repeat(4))
}

/// The text of the box in a request, opened as a phone opens it: ChaCha20 of
/// RFC 8439 from its second block on. That its tag is right the program's
/// own tests see.
fn opened(request: &str) -> String {
    let sealed = unbase64(value(request, "box"));
    assert!([541, 1053, 2077].contains(&sealed.len()), "{}", sealed.len());
    assert_eq!(sealed[0], 1);
    let word = |bytes: &[u8]| u32::from_le_bytes(bytes.try_into().unwrap());
    let mut start = [0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    KEY.chunks(4).enumerate().for_each(|(at, bytes)| start[4 + at] = word(bytes));
    sealed[1..13].chunks(4).enumerate().for_each(|(at, bytes)| start[13 + at] = word(bytes));
    let mut text = sealed[13..sealed.len() - 16].to_vec();
    for (at, piece) in text.chunks_mut(64).enumerate() {
        start[12] = 1 + at as u32;
        let mut now = start;
        for _ in 0..10 {
            for [a, b, c, d] in [[0, 4, 8, 12], [1, 5, 9, 13], [2, 6, 10, 14], [3, 7, 11, 15], [0, 5, 10, 15], [1, 6, 11, 12], [2, 7, 8, 13], [3, 4, 9, 14]] {
                for (into, from, with, by) in [(a, b, d, 16), (c, d, b, 12), (a, b, d, 8), (c, d, b, 7)] {
                    now[into] = now[into].wrapping_add(now[from]);
                    now[with] = (now[with] ^ now[into]).rotate_left(by);
                }
            }
        }
        let stream: Vec<u8> = now.iter().zip(start).flat_map(|(now, start)| now.wrapping_add(start).to_le_bytes()).collect();
        piece.iter_mut().zip(stream).for_each(|(byte, with)| *byte ^= with);
    }
    String::from_utf8(text).unwrap().trim_end().to_owned()
}

/// A member of a JSON object, a string without escapes or a number.
fn value<'a>(json: &'a str, member: &str) -> &'a str {
    let Some((_, rest)) = json.split_once(&format!("\"{member}\":")) else { return "" };
    match rest.strip_prefix('"') {
        Some(text) => text.split('"').next().unwrap(),
        None => rest.split([',', '}']).next().unwrap(),
    }
}

/// In base64 as the phones write it, filled to whole fours.
fn padded(bytes: &[u8]) -> String {
    let text = base64(bytes);
    let fill = (4 - text.len() % 4) % 4;
    text + &"=".repeat(fill)
}

fn unbase64(text: &str) -> Vec<u8> {
    const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bits: Vec<u32> = text.bytes().filter(|b| *b != b'=').map(|b| DIGITS.iter().position(|d| *d == b).unwrap() as u32).collect();
    let bytes = bits.chunks(4).flat_map(|four| {
        let all = four.iter().fold(0, |all, bits| all << 6 | bits) << (6 * (4 - four.len()));
        all.to_be_bytes()[1..four.len()].to_vec()
    });
    bytes.collect()
}

/// Claude Code that asks for leave, then goes on, at each line it reads.
const ASKS: &str = r"printf '\033]7501;state=working:app=claude\033\\'; while read x; do printf '\033]7501;state=blocked:kind=permission:app=claude:msg=UnVuIGNhcmdvIHRlc3Q\033\\'; read x; printf '\033]7501;state=working:app=claude\033\\'; done";

fn file(ms: &Moonship) -> PathBuf {
    ms.dir.join("state/alerts")
}

#[test]
fn a_question_reaches_a_closed_phone_locked_and_is_taken_back_when_it_is_answered() {
    use std::os::unix::fs::PermissionsExt;
    let (ms, relay) = (Moonship::new(), Relay::start());
    let folder = ms.dir.join("home/orbit");
    std::fs::create_dir_all(&folder).unwrap();
    ms.ok(&["projects", "add", folder.to_str().unwrap()]);
    let agent = open_in(&ms, "orbit", &["sh", "-c", ASKS]);
    // Before a phone wants them nothing is sent, nor kept.
    ms.ok(&["write", &agent, "\r"]);
    wait_for_status(&ms, &agent, "blocked");
    ms.ok(&["write", &agent, "\r"]);
    wait_for_status(&ms, &agent, "working");
    let state = ms.ok(&["list", "alerts", "add", &phone(&relay, "")]);
    assert!(state.contains(&format!(r#""phones":[{{"phone":"{ID}","name":"iPhone","kinds":"done,asks,failed,limit","until""#)), "{state}");
    assert!(state.contains(r#""version":1"#) && state.contains(r#""sends":"on""#) && !state.contains("quiet"), "{state}");
    assert_eq!(std::fs::metadata(file(&ms)).unwrap().permissions().mode() & 0o777, 0o600);
    relay.got(0);

    ms.ok(&["write", &agent, "\r"]);
    let got = relay.got(1);
    assert_eq!((value(&got[0], "address"), value(&got[0], "how"), value(&got[0], "keep")), ("Address-1".repeat(4).as_str(), "loud", "86400"));
    for said in ["Claude", "orbit", "cargo", "iPhone"] {
        assert!(!got[0].contains(said), "{said} in {}", got[0]);
    }
    let news = opened(&got[0]);
    for (member, is) in [("what", "notice"), ("kind", "asks"), ("why", "permission"), ("agent", "Claude Code"), ("title", "Claude Code needs your approval"), ("project", "orbit"), ("words", "Run cargo test"), ("terminal", &agent)] {
        assert_eq!(value(&news, member), is, "{member} of {news}");
    }
    let host = String::from_utf8(Command::new("hostname").output().unwrap().stdout).unwrap();
    assert_eq!(value(&news, "computer"), host.trim().split('.').next().unwrap());
    // The Keeper is named as a Bridge's greeting names it.
    let keeper = std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap();
    let named = unbase64(value(&news, "keeper"));
    assert_eq!((named.len(), u32::from_le_bytes(named[..4].try_into().unwrap())), (12, keeper.trim().parse().unwrap()));

    // Answered at the desk: the old one's place, without a sound.
    ms.ok(&["write", &agent, "\r"]);
    let got = relay.got(2);
    assert_eq!((value(&got[1], "mark"), value(&got[1], "how")), (value(&got[0], "mark"), "later"));
    assert_eq!(value(&opened(&got[1]), "what"), "answered");
    assert_ne!(unbase64(value(&got[0], "box"))[1..13], unbase64(value(&got[1], "box"))[1..13]);

    // Taken off: silent, and nothing of the phone is kept.
    let state = ms.ok(&["list", "alerts", "remove", ID]);
    assert!(state.contains(r#""phones":[]"#), "{state}");
    assert!(!file(&ms).exists());
    ms.ok(&["write", &agent, "\r"]);
    wait_for_status(&ms, &agent, "blocked");
    relay.got(2);
}

#[test]
fn what_is_read_muted_or_in_quiet_hours_is_sent_to_no_phone() {
    let (ms, relay) = (Moonship::new(), Relay::start());
    let a = ms.open(&["sh", "-c", ASKS]);
    ms.ok(&["list", "alerts", "add", &phone(&relay, "")]);
    ms.ok(&["list", "mute", &a, "on"]);
    ms.ok(&["write", &a, "\r"]);
    wait_for_status(&ms, &a, "blocked");
    relay.got(0);
    ms.ok(&["list", "mute", &a, "off"]);
    ms.ok(&["write", &a, "\r"]);
    wait_for_status(&ms, &a, "working");
    // Somebody uses a window: it waits to be read, and is.
    ms.ok(&["list", "used"]);
    ms.ok(&["write", &a, "\r"]);
    wait_for_status(&ms, &a, "blocked");
    relay.got(0);
    ms.ok(&["list", "read", "all"]);
    ms.ok(&["write", &a, "\r"]);
    wait_for_status(&ms, &a, "working");
    // From now to an hour on nothing is to ring.
    let clock = String::from_utf8(Command::new("date").arg("+%H").output().unwrap().stdout).unwrap();
    let hour: u32 = clock.trim().parse().unwrap();
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    std::fs::write(ms.dir.join("config/settings"), format!("quiet-hours = {hour:02}:00-{:02}:00\n", (hour + 2) % 24)).unwrap();
    std::fs::remove_file(file(&ms)).unwrap();
    ms.crash_core();
    // The list is written a second after it changed: the Core that went may
    // not have come to that.
    ms.ok(&["list", "mute", &a, "off"]);
    let state = ms.ok(&["list", "alerts", "add", &phone(&relay, "")]);
    assert!(state.contains(&format!(r#""quiet":{{"from":"{hour:02}:00","to":"{:02}:00","now":true}}"#, (hour + 2) % 24)), "{state}");
    ms.ok(&["write", &a, "\r"]);
    wait_for_status(&ms, &a, "blocked");
    relay.got(0);
    // A test comes all the same.
    let state = ms.ok(&["list", "alerts", "test", ID]);
    assert_eq!(value(&state, "answer"), "sent");
    assert_eq!(value(&opened(&relay.got(1)[0]), "what"), "test");
    // What came in the quiet hours does not ring once they are over.
    std::fs::write(ms.dir.join("config/settings"), "").unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while ms.ok(&["list", "alerts"]).contains("quiet") {
        assert!(Instant::now() < deadline, "the settings are not read");
        std::thread::sleep(Duration::from_millis(50));
    }
    relay.got(1);
}

#[test]
fn what_was_read_while_the_relay_was_silent_is_not_tried_again() {
    let (ms, relay) = (Moonship::new(), Relay::start());
    let a = ms.open(&["sh", "-c", ASKS]);
    ms.ok(&["list", "alerts", "add", &phone(&relay, "")]);
    relay.says("no");
    ms.ok(&["write", &a, "\r"]);
    relay.got(1);
    ms.ok(&["list", "read", "all"]);
    relay.says(SENT);
    // The next try would come five seconds after the first.
    std::thread::sleep(Duration::from_secs(7));
    relay.got(1);
}

#[test]
fn a_test_says_what_the_relay_said_and_a_phone_that_is_gone_is_forgotten() {
    let (ms, relay) = (Moonship::new(), Relay::start());
    ms.ok(&["list", "alerts", "add", &phone(&relay, "")]);
    relay.says(r#"{"answer":"slow down","after":1}"#);
    let state = ms.ok(&["list", "alerts", "test", ID]);
    assert!(state.contains(r#""answer":"slow down""#) && !state.contains("since"), "{state}");
    relay.says("<html>Sign in to this network</html>");
    let state = ms.ok(&["list", "alerts", "test", ID]);
    assert!(state.contains(r#""answer":"none""#) && state.contains(r#""since":"#), "{state}");
    relay.says(SENT);
    let state = ms.ok(&["list", "alerts", "test", ID]);
    assert!(state.contains(r#""answer":"sent""#) && !state.contains("since") && state.contains(r#""sent":"#), "{state}");
    relay.says(r#"{"answer":"gone"}"#);
    let state = ms.ok(&["list", "alerts", "test", ID]);
    assert_eq!((value(&state, "ended"), value(&state, "name")), ("gone", "iPhone"));
    assert!(!std::fs::read_to_string(file(&ms)).unwrap().contains(&padded(&KEY)));
    let refused = ms.run(&["list", "alerts", "test", ID]);
    assert!(!refused.status.success() && String::from_utf8_lossy(&refused.stderr).contains("Turn them on in Moonship on the phone"));
    relay.got(4);
    // A word a later phone may say, and one it says wrong.
    let refused = ms.run(&["list", "alerts", "later"]);
    assert!(String::from_utf8_lossy(&refused.stderr).contains("moonship list alerts"), "{refused:?}");
    let refused = ms.run(&["list", "alerts", "add", "{}"]);
    assert!(String::from_utf8_lossy(&refused.stderr).contains("could not read what the phone sent"), "{refused:?}");
}

#[test]
fn a_phone_is_told_after_a_new_core_and_an_update_and_what_waits_outlives_both() {
    let (ms, relay) = (Moonship::new(), Relay::start());
    let a = ms.open(&["sh", "-c", ASKS]);
    ms.ok(&["list", "alerts", "add", &phone(&relay, "")]);
    // The relay does not answer as the question comes: it waits in the file.
    relay.says("no");
    ms.ok(&["write", &a, "\r"]);
    let first = relay.got(1);
    relay.says(SENT);
    // The list with the notification itself is kept a moment later.
    std::thread::sleep(Duration::from_secs(3));
    ms.crash_core();
    let again = relay.got(2);
    assert_eq!(value(&opened(&again[1]), "number"), value(&opened(&first[0]), "number"));
    assert_ne!(unbase64(value(&again[1], "box"))[1..13], unbase64(value(&first[0], "box"))[1..13], "a box as the one before");
    // An update of Moonship: the question still stands, and is taken back as
    // it is answered.
    ms.install_update();
    ms.ok(&["handoff"]);
    relay.got(2);
    ms.ok(&["write", &a, "\r"]);
    assert_eq!(value(&opened(&relay.got(3)[2]), "what"), "answered");
}

/// After an update nobody would tell a phone how the test went that it waits
/// for: it hears how its alerts are before the Core gives way, and the next
/// one carries on.
#[test]
fn a_phone_that_waits_for_its_test_is_answered_before_an_update() {
    let (ms, relay) = (Moonship::new(), Relay::start());
    ms.ok(&["list", "alerts", "add", &phone(&relay, "")]);
    relay.says("");
    let state = std::thread::scope(|scope| {
        let waits = scope.spawn(|| ms.ok(&["list", "alerts", "test", ID]));
        relay.got(1);
        relay.says(SENT);
        ms.install_update();
        ms.ok(&["handoff"]);
        waits.join().unwrap()
    });
    assert!(value(&state, "phone") == ID && !state.contains(r#""answer""#), "{state}");
    let state = ms.ok(&["list", "alerts", "test", ID]);
    assert!(state.contains(r#""answer":"sent""#), "{state}");
}

/// No two boxes of a key have the same count, also not from a Core started
/// anew: one whose count cannot be kept stays here until it can.
#[test]
fn nothing_leaves_while_its_count_cannot_be_kept() {
    /// A folder nothing can be written into, until this goes.
    struct Full(PathBuf);
    impl Full {
        fn mode(&self, mode: u32) {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(mode)).unwrap();
        }
    }
    impl Drop for Full {
        fn drop(&mut self) {
            self.mode(0o700);
        }
    }
    let (ms, relay) = (Moonship::new(), Relay::start());
    let a = ms.open(&["sh", "-c", ASKS]);
    ms.ok(&["list", "alerts", "add", &phone(&relay, "")]);
    let full = Full(file(&ms).parent().unwrap().to_owned());
    full.mode(0o500);
    ms.ok(&["write", &a, "\r"]);
    wait_for_status(&ms, &a, "blocked");
    relay.got(0);
    let state = ms.ok(&["list", "alerts"]);
    let refused = ms.run(&["list", "alerts", "change", ID, r#"{"kinds":"done"}"#]);
    drop(full);
    assert!(state.contains(r#""since":"#), "{state}");
    assert!(String::from_utf8_lossy(&refused.stderr).contains("could not keep the phone’s alerts"), "{refused:?}");
    // What was refused did not take: the question goes with the next try.
    assert_eq!(value(&opened(&relay.got(1)[0]), "what"), "notice");
}

#[test]
fn a_phone_revoked_in_direct_hears_nothing_more_and_its_key_is_gone() {
    let (ms, relay) = (Moonship::new(), Relay::start());
    let a = ms.open(&["sh", "-c", ASKS]);
    let mark = padded(&[7; 32]);
    members(&ms, &format!(r#"[{{"pin":"{mark}","expires":4000000000}}]"#));
    let state = ms.ok(&["list", "alerts", "add", &phone(&relay, &format!(r#","direct":"{mark}""#))]);
    assert_eq!(value(&state, "direct"), mark);
    ms.ok(&["write", &a, "\r"]);
    relay.got(1);
    ms.ok(&["write", &a, "\r"]);
    relay.got(2);
    // Taken back in the window, which writes Direct's list and says nothing
    // to the Core: not a word of the next question leaves this computer.
    members(&ms, "[]");
    ms.ok(&["write", &a, "\r"]);
    wait_for_status(&ms, &a, "blocked");
    relay.got(2);
    let deadline = Instant::now() + Duration::from_secs(5);
    while file(&ms).exists() {
        assert!(Instant::now() < deadline, "its key is still kept");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(ms.ok(&["list", "alerts"]).contains(r#""phones":[]"#));
}

/// Asks the list's request through a Bridge whose far end is `told` what
/// whoever starts it says: the greeting, and the answer.
fn through_a_bridge(ms: &Moonship, told: &[(&str, &str)], words: &[&str]) -> ([u8; 36], String) {
    let mut command = ms.command(&["bridge", "serve"]);
    command.envs(told.iter().copied());
    let mut far = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let number = |n: usize| (n as u32).to_le_bytes();
    let mut request = [&[130][..], &number(words.len())].concat();
    words.iter().for_each(|word| request.extend([&number(word.len())[..], word.as_bytes()].concat()));
    // A stream is opened, and its data sent: each packet its kind, its
    // stream and how long it is.
    let packet = |kind: u8, bytes: &[u8]| [&[kind][..], &number(1), &number(bytes.len()), bytes].concat();
    let framed = [&number(request.len())[..], &request].concat();
    let mut to = far.stdin.take().unwrap();
    to.write_all(&[packet(1, &[]), packet(2, &framed)].concat()).unwrap();
    let mut from = BufReader::new(far.stdout.take().unwrap());
    let mut hello = [0; 36];
    from.read_exact(&mut hello).unwrap();
    let mut got = Vec::new();
    while got.len() < 4 || got.len() < 4 + u32::from_le_bytes(got[..4].try_into().unwrap()) as usize {
        let mut head = [0; 9];
        from.read_exact(&mut head).unwrap();
        let mut bytes = vec![0; u32::from_le_bytes(head[5..].try_into().unwrap()) as usize];
        from.read_exact(&mut bytes).unwrap();
        if head[0] == 2 {
            got.extend(bytes);
        }
    }
    drop(to);
    far.wait().unwrap();
    (hello, String::from_utf8_lossy(&got[5..]).into_owned())
}

/// A phone's app says that no program asks through it. A computer that passes
/// on what a program asks, and does not know that alerts are a person's, says
/// less, or nothing before 0.30, and is refused.
#[test]
fn a_phone_turns_its_alerts_on_through_a_bridge_and_an_older_computer_does_not() {
    let (ms, relay) = (Moonship::new(), Relay::start());
    let app = [("MOONSHIP_BRIDGE_GATES", "5")];
    let a = ms.open(&["sh", "-c", ASKS]);
    let (hello, state) = through_a_bridge(&ms, &app, &["alerts", "add", &phone(&relay, "")]);
    assert!(state.contains(&format!(r#""phones":[{{"phone":"{ID}""#)), "{state}");
    // Its test is answered once the relay has it.
    let (_, state) = through_a_bridge(&ms, &app, &["alerts", "test", ID]);
    assert!(state.contains(r#""answer":"sent""#), "{state}");
    // The Terminal of an alert is a number of the Keeper the greeting names.
    ms.ok(&["write", &a, "\r"]);
    let news = opened(&relay.got(2)[1]);
    assert_eq!((value(&news, "terminal"), value(&news, "keeper")), (a.as_str(), padded(&hello[24..]).as_str()));
    let theirs = phone(&relay, "").replace("4f1c", "aaaa");
    for (told, words) in [(&[][..], &["alerts", "add", &theirs][..]), (&[], &["alerts"]), (&[("MOONSHIP_BRIDGE_GATES", "4")], &["alerts", "remove", ID]), (&[("MOONSHIP_BRIDGE_GATES", "")], &["alerts", "stop", ID])] {
        let (_, refused) = through_a_bridge(&ms, told, words);
        assert!(refused.contains("update Moonship there to change which phones get alerts here"), "{refused}");
    }
    // The rest of the list is theirs as before.
    let (_, rows) = through_a_bridge(&ms, &[], &["rows"]);
    assert!(rows.contains('{') && !rows.contains("update Moonship"), "{rows}");
    let (_, state) = through_a_bridge(&ms, &app, &["alerts", "remove", ID]);
    assert!(state.contains(r#""phones":[]"#), "{state}");
}

/// The security kind: Revoke ends every alert of a phone that Direct let in,
/// whatever the phone says of itself.
#[test]
fn a_revoked_phone_keeps_no_alerts_by_what_it_says_of_itself() {
    let (ms, relay) = (Moonship::new(), Relay::start());
    let a = ms.open(&["sh", "-c", ASKS]);
    let mark = padded(&[7; 32]);
    members(&ms, &format!(r#"[{{"pin":"{mark}","expires":4000000000}}]"#));
    // As Direct starts the Bridge of a phone whose certificate it checked.
    let pin = "07".repeat(32);
    let direct = [("MOONSHIP_BRIDGE_GATES", "5"), ("MOONSHIP_PHONE_PIN", pin.as_str())];
    let phones = |state: &str| state.matches("\"phone\":").count();
    let until = |json: &str| value(json, "until").parse::<u64>().unwrap();
    // It leaves its mark out, and says that its address never ends.
    let honest = phone(&relay, "");
    let silent = honest.replace(&until(&honest).to_string(), "99999999999");
    let (_, state) = through_a_bridge(&ms, &direct, &["alerts", "add", &silent]);
    assert_eq!((phones(&state), value(&state, "direct")), (1, mark.as_str()), "{state}");
    assert!(until(&state) <= until(&honest) + 2 * 24 * 3600, "{state}");
    // It says to be another phone, with the mark of another.
    let other = phone(&relay, &format!(r#","direct":"{}""#, padded(&[8; 32]))).replace("4f1c", "aaaa");
    let (_, state) = through_a_bridge(&ms, &direct, &["alerts", "add", &other]);
    assert_eq!((phones(&state), value(&state, "direct")), (1, mark.as_str()), "{state}");
    ms.ok(&["write", &a, "\r"]);
    relay.got(1);
    // Taken back: its connection lives for a moment yet, and asks again.
    members(&ms, "[]");
    for said in [&silent, &other] {
        let (_, refused) = through_a_bridge(&ms, &direct, &["alerts", "add", said]);
        assert!(refused.contains("not paired with this computer any more"), "{refused}");
    }
    ms.ok(&["write", &a, "\r"]);
    wait_for_status(&ms, &a, "working");
    ms.ok(&["write", &a, "\r"]);
    wait_for_status(&ms, &a, "blocked");
    relay.got(1);
    assert!(ms.ok(&["list", "alerts"]).contains(r#""phones":[]"#) && !file(&ms).exists());
}

#[test]
fn a_program_in_a_terminal_changes_no_phones_alerts_and_does_not_read_them() {
    let (ms, relay) = (Moonship::new(), Relay::start());
    ms.ok(&["list", "alerts", "add", &phone(&relay, "")]);
    let binary = ms.dir.join("moonship");
    let binary = binary.to_str().unwrap();
    for words in [&["alerts"][..], &["alerts", "add", &phone(&relay, "").replace("4f1c", "aaaa")], &["alerts", "remove", ID], &["alerts", "stop", ID], &["alerts", "test", ID], &["used"]] {
        let args: Vec<&str> = ["sh", "-c", "\"$@\"; echo ended $?; exec cat", "sh", binary, "list"].iter().chain(words).copied().collect();
        let id = ms.open(&args);
        ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.starts_with("ended 1")));
        let said = ms.ok(&["read", &id]).replace('\n', "");
        assert!(said.contains("nothing there can") && !said.contains(ID), "{words:?}: {said}");
    }
    assert!(ms.ok(&["list", "alerts"]).contains(ID));
    relay.got(0);
}

#[test]
fn a_question_sent_to_a_phone_keeps_the_computer_awake_for_its_answer_but_not_with_never() {
    let alive = |pid: &str| Command::new("kill").args(["-0", pid]).stderr(Stdio::null()).status().unwrap().success();
    let gone = |pid: &str| {
        let deadline = Instant::now() + Duration::from_secs(8);
        while alive(pid) {
            assert!(Instant::now() < deadline, "{pid} still holds");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let (ms, relay) = (Moonship::new(), Relay::start());
    let held = ms.awake();
    std::fs::write(ms.dir.join("awake-after"), "300").unwrap();
    // The newest hold, once there were so many: it tells of itself as it
    // runs, which on a busy computer is later than the agent's Status.
    let hold = |count: usize| {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(newest) = held().get(count - 1..).and_then(<[_]>::last) {
                return newest.split(' ').next().unwrap().to_owned();
            }
            assert!(Instant::now() < deadline, "held {} times, not {count}", held().len());
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let a = ms.open(&["sh", "-c", ASKS]);
    let first = hold(1);
    // It asks, and no phone hears of it: the computer may sleep.
    ms.ok(&["write", &a, "\r"]);
    wait_for_status(&ms, &a, "blocked");
    gone(&first);
    ms.ok(&["write", &a, "\r"]);
    wait_for_status(&ms, &a, "working");
    ms.ok(&["list", "alerts", "add", &phone(&relay, "")]);
    ms.ok(&["write", &a, "\r"]);
    relay.got(1);
    std::thread::sleep(Duration::from_millis(1500));
    let hold = hold(2);
    assert!(alive(&hold), "it sleeps before anyone could answer");
    // Set to Never meanwhile.
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    std::fs::write(ms.dir.join("config/settings"), "awake = off\n").unwrap();
    gone(&hold);
}

#[test]
fn what_a_window_nobody_uses_has_in_front_is_unread_until_somebody_is_back() {
    let (ms, relay) = (Moonship::new(), Relay::start());
    let [a, b]: [String; 2] = std::array::from_fn(|_| ms.open(&["sh", "-c", ASKS]));
    ms.ok(&["focus", &a]);
    let unseen = |id: &str| ms.ok(&["layout"]).lines().any(|line| line.starts_with("unseen ") && line.split(' ').any(|unseen| unseen == id));
    let asks = |id: &str| {
        if ms.ok(&["status"]).contains(&format!("{id}\tblocked\t")) {
            ms.ok(&["write", id, "\r"]);
            wait_for_status(&ms, id, "working");
        }
        ms.ok(&["write", id, "\r"]);
        wait_for_status(&ms, id, "blocked");
    };
    // Only where a phone hears of the agents is it of use who is at a window.
    ms.ok(&["list", "alerts", "add", &phone(&relay, "")]);
    let mut app = AppWindow::attend(ms.command(&["app", "--control"]).env("MOONSHIP_UNUSED_AFTER_MS", "2000"));
    app.describe_until(|d| d.find("pane", &a).is_some());
    // The pointer lies where it lies, and the window comes to the front.
    app.ask("mouse move 0 700 400");
    assert_eq!(app.ask("focus in"), "ok");
    asks(&a);
    let deadline = Instant::now() + Duration::from_secs(1);
    while unseen(&a) {
        assert!(Instant::now() < deadline, "somebody is at the window, and it is not read");
        std::thread::sleep(Duration::from_millis(20));
    }
    // The Core heard that it is used: a question out of sight first waits to
    // be read there.
    wait_for_layout(&ms, |_| std::fs::read_to_string(file(&ms)).is_ok_and(|kept| kept.contains("\"used\":")));
    asks(&b);
    relay.got(0);
    // Whoever it was goes.
    std::thread::sleep(Duration::from_millis(2100));
    asks(&a);
    wait_for_layout(&ms, |_| unseen(&a));
    // What is drawn under a pointer that lies still is nobody's hand.
    app.ask("mouse move 0 700 400");
    std::thread::sleep(Duration::from_millis(300));
    assert!(unseen(&a));
    app.ask("mouse move 0 701 400");
    wait_for_layout(&ms, |_| !unseen(&a));
}

/// The phones of Direct on this computer, as its file keeps them.
fn members(ms: &Moonship, text: &str) {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let direct = ms.dir.join("home/Library/Application Support/Moonship/Direct");
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&direct).unwrap();
    let _ = std::fs::remove_file(direct.join("members.json"));
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(direct.join("members.json")).unwrap().write_all(text.as_bytes()).unwrap();
}

//! A phone that reaches other computers through this one (ADR 0071). What it
//! runs here is begun as sshd or Moonship Direct begins it, with the real
//! command at each of its ends; what this computer runs on the other one goes
//! by the stand-in for ssh that `Pair` has.
use super::*;
use std::io::{Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::process::Stdio;

/// Two phones of one model, each by the id that its app made.
pub(super) const PHONE: &str = "8f1c02d47ab95e3360cc1f2a9b7e54d1";
pub(super) const SECOND: &str = "0c4f6d2e8a1b4c5d9e7f3a2b1c0d9e8f";

/// The certificate that Direct let a phone in by, as the App tells it and as
/// Direct keeps it.
const PIN: [&str; 2] = ["abababababababababababababababababababababababababababababababab", "q6urq6urq6urq6urq6urq6urq6urq6urq6urq6urq6s="];

pub(super) struct Phone<'a> {
    here: &'a Client,
    id: &'static str,
    /// What it is told by whoever began what the phone runs.
    came: (&'static str, String),
}

impl<'a> Phone<'a> {
    /// Signed in over SSH, on a connection of its own.
    pub(super) fn ssh(here: &'a Client, id: &'static str) -> Self {
        Self { here, id, came: ("SSH_CONNECTION", format!("192.0.2.9 {} 192.0.2.1 22", 50_000 + u32::from(id.as_bytes()[0]))) }
    }

    /// Over Moonship Direct, which has let it in.
    fn direct(here: &'a Client, id: &'static str) -> Self {
        let_in(here, true);
        Self { here, id, came: ("MOONSHIP_PHONE_PIN", PIN[0].into()) }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = self.here.command(args);
        command.env("PATH", format!("{}:/usr/bin:/bin", self.here.0.display())).env("MOONSHIP_TEST_COMPUTER", "laptop MacBook Pro").env(self.came.0, &self.came.1);
        command
    }

    /// What it says, and all that it reads then.
    #[track_caller]
    pub(super) fn says(&self, wants: &str) -> String {
        let out = given(self.command(&["network", "phone"]), &message(&self.told(wants)));
        assert!(out.status.success(), "{out:?}");
        text(&out.stdout)
    }

    fn told(&self, wants: &str) -> String {
        format!(r#"{{"network":1,"phone":{{"id":"{}","name":"iPhone 17 Pro","model":"iPhone 17 Pro","kind":"phone","system":"iOS 27.3","app":"0.43.0"}},"do":[{wants}]}}"#, self.id)
    }

    /// `moonship bridge through` with these words, which is refused, and why.
    #[track_caller]
    fn refused(&self, way: &[&str]) -> String {
        let out = given(self.command(&[&["bridge", "through"], way, &["--phone", self.id]].concat()), b"");
        assert_eq!((out.status.code(), out.stdout.as_slice()), (Some(1), &[][..]), "{out:?}");
        String::from_utf8(out.stderr).unwrap().trim_end().to_owned()
    }

    /// A Moonship in the place of its app, which reaches the computer that is
    /// saved here as studio through here alone.
    fn app(&self) -> Pair {
        let app = Client::new();
        let ssh = app.0.join("ssh");
        std::fs::write(&ssh, script(&self.command(&["bridge", "through", "studio", "--phone", self.id]))).unwrap();
        crate::stand_ins::ready_to_run(&ssh);
        std::fs::set_permissions(&ssh, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
        app.ok(&["bridge", "add", "studio", "dev@studio"]);
        // The far end is `there` of another pair, whose folder is not this
        // one's to take away.
        Pair { here: app, there: Client::new() }
    }
}

/// Has Direct let that certificate in here, or no longer.
pub(super) fn let_in(here: &Client, yes: bool) {
    use std::os::unix::fs::PermissionsExt;
    let folder = here.0.join("Library/Application Support/Moonship/Direct");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
    let ends = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() + 90 * 86_400;
    let members = if yes { format!(r#"[{{"pin":"{}","expires":{ends}}}]"#, PIN[1]) } else { "[]".into() };
    std::fs::write(folder.join("members.json"), members).unwrap();
    std::fs::set_permissions(folder.join("members.json"), std::fs::Permissions::from_mode(0o600)).unwrap();
}

fn members(here: &Client) -> String {
    std::fs::read_to_string(here.0.join("Library/Application Support/Moonship/Direct/members.json")).unwrap()
}

/// A program that does what `command` would, with all it is told.
fn script(command: &Command) -> String {
    let quoted = |word: &std::ffi::OsStr| format!("'{}'", word.to_str().unwrap().replace('\'', r"'\''"));
    let mut script = String::from("#!/bin/sh\n");
    for (name, value) in command.get_envs() {
        let name = name.to_str().unwrap();
        script += &value.map_or_else(|| format!("unset {name}\n"), |value| format!("export {name}={}\n", quoted(value)));
    }
    let words: Vec<String> = std::iter::once(command.get_program()).chain(command.get_args()).map(quoted).collect();
    script + "exec " + &words.join(" ") + "\n"
}

/// Runs it with this on its standard input, and nothing after it.
fn given(mut command: Command, input: &[u8]) -> Output {
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let (mut stdin, input) = (child.stdin.take().unwrap(), input.to_vec());
    // Beside, as what it says meanwhile is read here; and one that is refused
    // does not take it.
    let writes = std::thread::spawn(move || drop(stdin.write_all(&input)));
    let out = child.wait_with_output().unwrap();
    writes.join().unwrap();
    out
}

fn message(text: &str) -> Vec<u8> {
    [&(text.len() as u32).to_be_bytes()[..], text.as_bytes()].concat()
}

/// The one message that this is.
#[track_caller]
fn text(message: &[u8]) -> String {
    let (length, text) = message.split_at_checked(4).unwrap_or_else(|| panic!("{message:?}"));
    assert_eq!(u32::from_be_bytes(length.try_into().unwrap()) as usize, text.len(), "{:?}", String::from_utf8_lossy(message));
    String::from_utf8(text.to_vec()).unwrap()
}

/// What the answer says of the computer that is saved under this name.
#[track_caller]
fn computer<'t>(answer: &'t str, name: &str) -> &'t str {
    let at = answer.find(&format!(r#"{{"name":"{name}""#)).unwrap_or_else(|| panic!("no {name} in {answer}"));
    let end = answer[at..].find('}').unwrap();
    &answer[at..=at + end]
}

#[track_caller]
fn revision(told: &str, field: &str) -> u64 {
    let (_, rest) = told.split_once(&format!(r#""{field}":"#)).unwrap_or_else(|| panic!("no {field} in {told}"));
    rest.trim_start().split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap()
}

/// The ways of phones that are open here: whose, and to what. One that was
/// killed has left its file, which counts for nothing.
fn ways(here: &Client) -> Vec<String> {
    let lives = |pid: &str| Command::new("/bin/kill").args(["-0", pid]).stderr(Stdio::null()).status().unwrap().success();
    let files = std::fs::read_dir(here.0.join("r")).into_iter().flatten().flatten();
    let mut ways: Vec<String> = files
        .filter(|file| file.file_name().to_str().and_then(|name| name.strip_prefix("way-")).is_some_and(lives))
        .filter_map(|file| std::fs::read_to_string(file.path()).ok()?.split_once(' ').map(|(_, whose)| whose.to_owned()))
        .collect();
    ways.sort();
    ways
}

/// The person's own files that a phone is never to change: the saved
/// computers, and what is SSH's.
fn untouched(here: &Client) -> Vec<(PathBuf, Vec<u8>, std::time::SystemTime)> {
    let mut all = Vec::new();
    for folder in ["config/bridges", ".ssh"] {
        for file in std::fs::read_dir(here.0.join(folder)).unwrap().flatten() {
            all.push((file.path(), std::fs::read(file.path()).unwrap(), file.metadata().unwrap().modified().unwrap()));
        }
    }
    all.sort();
    assert!(all.len() >= 3, "{all:?}");
    all
}

/// This computer with studio, and what is SSH's here.
pub(super) fn pair() -> Pair {
    let pair = Pair::new();
    std::fs::create_dir_all(pair.here.0.join(".ssh")).unwrap();
    std::fs::write(pair.here.0.join(".ssh/authorized_keys"), "ssh-ed25519 AAAA phone\n").unwrap();
    std::fs::write(pair.here.0.join(".ssh/known_hosts"), "studio ssh-ed25519 AAAA\n").unwrap();
    // Which installation answers there is kept as it answers.
    until(|| pair.here.0.join("config/bridges/.studio.peer").exists());
    pair
}

/// Puts what else a phone may want of studio before the stand-in for ssh:
/// what runs there, a page on a port, and its files, which say back what they
/// are told. It writes down each time how it was called, and in which login.
fn with_pages(pair: &Pair) {
    let here = pair.here.0.display();
    let ssh = pair.here.0.join("ssh");
    std::fs::rename(&ssh, pair.here.0.join("ssh-serve")).unwrap();
    std::fs::write(
        &ssh,
        format!(
            r#"#!/bin/sh
echo "${{MOONSHIP_TEST_LOGIN-none}} $*" >> '{here}/ways'
case "$*" in
  *"Listens by"*|*" -W localhost:"*|*" sftp") ;;
  *) exec '{here}/ssh-serve' "$@" ;;
esac
if [ -e '{here}/away' ]; then echo 'ssh: connect to host studio port 22: Connection refused' >&2; exit 255; fi
case "$*" in *"Listens by"*) printf 'Welcome to studio\nListens by lsof\np71\ncnode\ntIPv4\nn127.0.0.1:5173\n'; exit 0;; esac
printf 'debug1: hello\nAuthenticated to studio ([192.0.2.1]:22) using "publickey".\r\n' >&2
case "$*" in *" sftp") exec cat;; esac
all="$*"; port=${{all#*localhost:}}
exec /usr/bin/perl -e '$| = 1; while (<STDIN>) {{ last if /^\r?$/ }} select undef, undef, undef, 0.6; print "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nport $ARGV[0]"' "${{port%% *}}"
"#
        ),
    )
    .unwrap();
    crate::stand_ins::ready_to_run(&ssh);
    std::fs::set_permissions(&ssh, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
}

#[test]
fn a_phone_says_who_it_is_and_gets_a_computer_of_this_one_by_one_press() {
    let pair = pair();
    let kept = untouched(&pair.here);
    let phone = Phone::ssh(&pair.here, PHONE);
    // It is known by what it says, and has nothing by that.
    let first = phone.says("");
    assert!(first.contains(r#""here":{"id":""#) && first.contains(r#""name":"MacBook Pro","kind":"laptop""#), "{first}");
    assert!(first.contains(r#""you":{"name":"iPhone 17 Pro","all":false}"#), "{first}");
    let studio = computer(&first, "studio");
    assert!(studio.contains(r#""state":"online","why":"","yours":false"#), "{studio}");
    // Which computer it is, is what its own greeting says.
    let peer: String = std::fs::read(pair.here.0.join("config/bridges/.studio.peer")).unwrap().iter().map(|byte| format!("{byte:02x}")).collect();
    assert!(studio.contains(&format!(r#""id":"{peer}""#)), "{studio}");
    // It asks again, and nothing is another one by that.
    let number = revision(&first, "revision");
    assert_eq!(revision(&phone.says(""), "revision"), number);
    // One press gives it that computer, and one that is not here is said.
    let then = phone.says(r#"{"use":["studio","attic"]}"#);
    assert!(computer(&then, "studio").contains(r#""yours":true"#), "{then}");
    assert!(then.contains(r#""failed":[{"what":"use","computer":"attic","why":"MacBook Pro has no computer called attic any more."}]"#), "{then}");
    assert_ne!(revision(&then, "revision"), number);
    // Another of the same model is another phone, with nothing of the first.
    // Which of the two is the second is known only where they did not come in
    // the same second.
    let second = Phone::ssh(&pair.here, SECOND).says("");
    assert!(second.contains(r#","all":false}"#) && computer(&second, "studio").contains(r#""yours":false"#), "{second}");
    let mut names = [&second, &phone.says("")].map(|told| told.split_once(r#""you":{"name":""#).unwrap().1.split('"').next().unwrap().to_owned());
    names.sort();
    assert_eq!(names, ["iPhone 17 Pro", "iPhone 17 Pro 2"]);
    // All of them: also one that is added later. A name that a person gives
    // it stays when it says its own again.
    let all = phone.says(r#"{"use":"all"},{"name":"Alex’s phone"}"#);
    assert!(all.contains(r#""you":{"name":"Alex’s phone","all":true}"#), "{all}");
    pair.here.ok(&["bridge", "add", "attic", "dev@attic"]);
    let later = phone.says("");
    assert!(later.contains(r#""you":{"name":"Alex’s phone","all":true}"#), "{later}");
    let attic = computer(&later, "attic");
    assert!(attic.contains(r#""state":"off""#) && attic.contains(r#""yours":true"#) && !attic.contains(r#""id""#), "{attic}");
    assert_ne!(revision(&later, "revision"), revision(&all, "revision"));
    // Given back, and gone from here altogether.
    let left = phone.says(r#"{"leave":["studio"]}"#);
    assert!(left.contains(r#""all":false"#) && computer(&left, "studio").contains(r#""yours":false"#) && computer(&left, "attic").contains(r#""yours":true"#), "{left}");
    pair.here.ok(&["bridge", "remove", "attic"]);
    pair.here.ok(&["bridge", "add", "attic", "dev@another"]);
    assert!(computer(&phone.says(""), "attic").contains(r#""yours":false"#), "another computer has its name now");
    pair.here.ok(&["bridge", "remove", "attic"]);
    // What is no message of a phone changes nothing and is answered nothing.
    for other in [&b""[..], b"\0\0\0\x02{}", b"\xff\xff\xff\xff", &message(&phone.told("").replace(PHONE, "../x"))] {
        let out = given(phone.command(&["network", "phone"]), other);
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    }
    assert_eq!(untouched(&pair.here), kept);
}

#[test]
fn a_phone_works_on_another_computer_through_this_one_as_if_it_had_reached_it_itself() {
    let pair = pair();
    let phone = Phone::ssh(&pair.here, PHONE);
    // Nobody who has not said who they are, and nothing that was not given.
    assert_eq!(phone.refused(&["studio"]), "MacBook Pro does not let this phone reach studio.");
    phone.says("");
    assert_eq!(phone.refused(&["studio"]), "MacBook Pro does not let this phone reach studio.");
    phone.says(r#"{"use":["studio"]}"#);
    assert_eq!(phone.refused(&["attic"]), "MacBook Pro has no computer called attic any more.");
    let kept = untouched(&pair.here);
    let app = phone.app();
    app.run(&["bridge", "connect", "studio"]);
    let id = app.run(&["--on", "studio", "open", "--", "sh", "-c", "echo \"at $HOME\"; read x; echo \"told $x\"; read x"]);
    until_written(&pair.there, id.trim(), &format!("at {}", pair.there.0.display()));
    app.run(&["--on", "studio", "write", id.trim(), "hello\r"]);
    until_written(&pair.there, id.trim(), "told hello");
    // It is a connection of its own there, beside the link of this computer.
    assert_eq!(std::fs::read_to_string(pair.here.0.join("connections")).unwrap().lines().count(), 2);
    assert_eq!(ways(&pair.here), [format!("{PHONE} studio")]);
    let result = app.run(&["bridge", "bench", "studio", "50"]);
    eprintln!("{result}");
    assert!(result.contains("MiB/s"), "{result}");
    // The phone goes, and nothing is left of its way.
    app.run(&["bridge", "disconnect", "studio"]);
    until(|| ways(&pair.here).is_empty());
    until(|| pair.there.ok(&["bridge", "list"]).lines().count() == 1);
    assert_eq!(untouched(&pair.here), kept);
}

#[test]
fn a_phone_that_loses_a_computer_or_is_removed_is_off_its_way_and_no_other_phone_is() {
    let pair = pair();
    let (phone, second) = (Phone::ssh(&pair.here, PHONE), Phone::ssh(&pair.here, SECOND));
    let online = |app: &Pair| app.here.ok(&["bridge", "status", "studio"]).contains("online");
    second.says(r#"{"use":"all"}"#);
    let other = second.app();
    other.run(&["bridge", "connect", "studio"]);
    let others = format!("{SECOND} studio");
    phone.says(r#"{"use":["studio"]}"#);
    let app = phone.app();
    app.run(&["bridge", "connect", "studio"]);
    assert_eq!(ways(&pair.here), [others.clone(), format!("{PHONE} studio")].into_iter().collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>());

    // The computer is taken from it.
    let began = std::time::Instant::now();
    assert!(computer(&phone.says(r#"{"leave":["studio"]}"#), "studio").contains(r#""yours":false"#));
    until(|| ways(&pair.here) == [others.clone()]);
    eprintln!("off its way after {:?}", began.elapsed());
    until(|| app.here.ok(&["bridge", "status", "studio"]).contains("MacBook Pro does not let this phone reach studio."));
    assert!(online(&other));

    // Given back, it is on it again by itself; then it is removed.
    phone.says(r#"{"use":["studio"]}"#);
    app.run(&["bridge", "connect", "studio"]);
    until(|| ways(&pair.here).len() == 2);
    let last = phone.says(r#"{"forget":true}"#);
    assert!(last.starts_with(r#"{"network":1,"revision":"#) && !last.contains(r#""you""#) && !last.contains("studio"), "{last}");
    until(|| ways(&pair.here) == [others.clone()]);
    until(|| app.here.ok(&["bridge", "status", "studio"]).contains("MacBook Pro no longer knows this phone."));
    // It is not known again by speaking, nor by wanting something.
    for wants in ["", r#"{"use":"all"}"#, r#"{"name":"x"}"#] {
        assert!(!phone.says(wants).contains("studio"), "{wants}");
    }
    assert_eq!(phone.refused(&["studio"]), "MacBook Pro no longer knows this phone.");
    // A person's word does, and brings its computers back in the same press.
    let back = phone.says(r#"{"join":true},{"use":["studio"]}"#);
    assert!(back.contains(r#""you":{"name":"iPhone 17 Pro 2","all":false}"#) && computer(&back, "studio").contains(r#""yours":true"#), "{back}");
    assert!(online(&other));
}

#[test]
fn what_a_person_takes_away_here_ends_the_ways_there_and_what_cannot_be_read_gives_nothing() {
    let pair = pair();
    let phone = Phone::ssh(&pair.here, PHONE);
    phone.says(r#"{"use":"all"}"#);
    let app = phone.app();
    app.run(&["bridge", "connect", "studio"]);
    let said = |words: &str| until(|| app.here.ok(&["bridge", "status", "studio"]).contains(words));
    let again = || {
        app.run(&["bridge", "connect", "studio"]);
        until(|| ways(&pair.here).len() == 1);
    };
    // Disconnected here, that computer is nobody's by the way through here.
    pair.run(&["bridge", "disconnect", "studio"]);
    until(|| ways(&pair.here).is_empty());
    said("studio is disconnected on MacBook Pro.");
    assert!(computer(&phone.says(""), "studio").contains(r#""state":"off","why":"","yours":true"#));
    pair.run(&["bridge", "connect", "studio"]);
    again();
    // A record that cannot be read is no phone that has all computers.
    let file = pair.here.0.join(format!("config/phones/{PHONE}.json"));
    let kept = std::fs::read(&file).unwrap();
    std::fs::write(&file, &kept[..kept.len() / 2]).unwrap();
    until(|| ways(&pair.here).is_empty());
    said("What MacBook Pro knows of this phone could not be read.");
    let unread = phone.says(r#"{"use":"all"}"#);
    assert!(unread.contains(r#""all":false"#) && computer(&unread, "studio").contains(r#""yours":false"#) && unread.contains(r#""failed":[{"what":"use","computer":"","why":"What MacBook Pro knows of this phone could not be read."#), "{unread}");
    assert_eq!(std::fs::read(&file).unwrap(), &kept[..kept.len() / 2], "it is left as it was found");
    std::fs::write(&file, &kept).unwrap();
    again();
    // No longer saved here, it is no computer of any phone's.
    pair.run(&["bridge", "remove", "studio"]);
    until(|| ways(&pair.here).is_empty());
    said("MacBook Pro has no computer called studio any more.");
    assert!(phone.says("").contains(r#""computers":[]"#));
}

#[test]
fn a_phone_over_direct_is_known_by_its_certificate_and_shut_out_once_it_has_its_last_answer() {
    let pair = pair();
    let phone = Phone::direct(&pair.here, PHONE);
    // Before it said who it is, it is a phone that nobody gave anything.
    let way = |what: &str| {
        let mut out = given(phone.command(&["bridge", "through"]), &message(what)).stdout;
        let rest = if out.is_empty() { Vec::new() } else { out.split_off(1) };
        (out, rest)
    };
    let refused = |what: &str, why: &str| {
        let (first, said) = way(what);
        assert_eq!((first.as_slice(), text(&said)), (&b"0"[..], format!(r#"{{"why":"{why}"}}"#)));
    };
    let terminal = r#"{"computer":"studio","what":"terminal"}"#;
    refused(terminal, "MacBook Pro does not let this phone reach studio.");
    // Also where another phone's record could not be read: nobody is to
    // remove this one for it.
    let garbled = pair.here.0.join(format!("config/phones/{}.json", "c".repeat(32)));
    std::fs::DirBuilder::new().mode(0o700).create(garbled.parent().unwrap()).unwrap();
    std::fs::write(&garbled, "{").unwrap();
    refused(terminal, "MacBook Pro does not let this phone reach studio.");
    std::fs::remove_file(garbled).unwrap();
    phone.says(r#"{"use":["studio"]}"#);
    let (first, greeting) = way(terminal);
    assert_eq!((first.as_slice(), &greeting[..8]), (&b"1"[..], &b"MOONBR01"[..]));
    let peer = std::fs::read(pair.here.0.join("config/bridges/.studio.peer")).unwrap();
    assert_eq!(greeting[8..24], peer[..]);
    refused(r#"{"computer":"attic","what":"terminal"}"#, "MacBook Pro has no computer called attic any more.");
    // Something that a later app wants.
    let (first, said) = way(r#"{"computer":"studio","what":"screens"}"#);
    assert_eq!((first.as_slice(), text(&said).starts_with(r#"{"why":"Update Moonship on "#)), (&b"0"[..], true));
    // It is one phone, by whichever of the two it says who it is.
    let second = Phone { came: phone.came.clone(), ..Phone::ssh(&pair.here, SECOND) };
    assert!(computer(&second.says(""), "studio").contains(r#""yours":true"#));
    assert_eq!(std::fs::read_dir(pair.here.0.join("config/phones")).unwrap().flatten().filter(|file| file.file_name().to_string_lossy().ends_with(".json")).count(), 1);

    // It leaves: the answer first, and Direct lets it in no more once it has
    // that. Said again, as where that answer was lost, it is no fault.
    let mut leaves = second.command(&["network", "phone"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let (mut tells, mut hears) = (leaves.stdin.take().unwrap(), leaves.stdout.take().unwrap());
    let began = std::time::Instant::now();
    tells.write_all(&message(&second.told(r#"{"forget":true}"#))).unwrap();
    let mut length = [0; 4];
    hears.read_exact(&mut length).unwrap();
    // It is still let in to hear it, for two seconds at the most.
    assert!(members(&pair.here).contains(PIN[1]) || began.elapsed() > std::time::Duration::from_secs(2));
    let mut answer = vec![0; u32::from_be_bytes(length) as usize];
    hears.read_exact(&mut answer).unwrap();
    assert!(!String::from_utf8(answer).unwrap().contains(r#""you""#));
    drop(tells);
    assert!(leaves.wait().unwrap().success());
    assert_eq!(members(&pair.here), "[]");
    refused(terminal, "MacBook Pro no longer knows this phone.");
    let out = given(second.command(&["network", "phone"]), &message(&second.told("")));
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");

    // Its removal was cut short: what still comes from it brings nothing back.
    let_in(&pair.here, true);
    let file = pair.here.0.join(format!("config/phones/{SECOND}.json"));
    let removed = std::fs::read_to_string(&file).unwrap();
    let later = |by: u64| format!(r#""removed": {}"#, revision(&removed, "removed").wrapping_add(by));
    let at = removed.find(r#""removed""#).unwrap();
    let end = at + removed[at..].find('\n').unwrap();
    std::fs::write(&file, format!("{}{}{}", &removed[..at], later(1000), &removed[end..])).unwrap();
    assert!(!second.says("").contains(r#""you""#));
    until(|| members(&pair.here) == "[]");
}

#[test]
fn pages_files_and_servers_of_another_computer_come_through_this_one() {
    let pair = pair();
    with_pages(&pair);
    let phone = Phone::ssh(&pair.here, PHONE);
    phone.says(r#"{"use":["studio"]}"#);
    let through = |way: &[&str], input: &[u8]| {
        let out = given(phone.command(&[&["bridge", "through", "studio"], way, &["--phone", PHONE]].concat()), input);
        assert!(out.status.success() && out.stderr.is_empty(), "{way:?}: {out:?}");
        out.stdout
    };
    // What runs there, whatever its shell says before.
    assert_eq!(text(&through(&["servers"], b"")), r#"[{"port":5173,"runtime":"Node.js","ipv6":false}]"#);
    // A page's answer comes whole, also where the phone has asked all it wants
    // before it comes.
    assert_eq!(String::from_utf8(through(&["web", "5173"], b"GET / HTTP/1.1\r\nHost: localhost:5173\r\n\r\n")).unwrap(), "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nport 5173");
    // Files: every byte, and none of what ssh says beside.
    let bytes: Vec<u8> = (0..300_000_u32).map(|n| (n.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
    assert!(through(&["files"], &bytes) == bytes);
    let calls = std::fs::read_to_string(pair.here.0.join("ways")).unwrap();
    assert!(calls.lines().any(|call| call.ends_with(" -W localhost:5173 -- studio")) && calls.lines().any(|call| call.ends_with(" -s -- studio sftp")), "{calls}");
    // Over Direct the same, behind the word that it stands.
    let direct = Phone::direct(&pair.here, PHONE);
    direct.says("");
    let out = given(direct.command(&["bridge", "through"]), &message(r#"{"computer":"studio","what":"servers"}"#)).stdout;
    assert_eq!((out[0], text(&out[1..]).as_str()), (b'1', r#"[{"port":5173,"runtime":"Node.js","ipv6":false}]"#));
    // It went away.
    std::fs::write(pair.here.0.join("away"), "").unwrap();
    for way in [&["studio"][..], &["studio", "files"], &["studio", "web", "5173"], &["studio", "servers"]] {
        assert_eq!(phone.refused(way), "studio does not answer.", "{way:?}");
    }
    assert!(ways(&pair.here).is_empty());
}

/// What sshd begins on a Mac has none of the keys by which a link signs in:
/// the way is made where the person is logged in, as a link is.
#[test]
fn over_ssh_to_a_mac_a_way_is_made_in_the_login_at_its_screen() {
    let pair = pair();
    with_pages(&pair);
    let phone = Phone::ssh(&pair.here, PHONE);
    assert!(phone.command(&["layout"]).env_remove("SSH_CONNECTION").env("MOONSHIP_TEST_LOGIN", "7").output().unwrap().status.success());
    let core = std::fs::read_to_string(pair.here.0.join("r/core.pid")).unwrap();
    let begun = |args: &[&str]| {
        let mut command = phone.command(args);
        command.env("MOONSHIP_TEST_LOGIN", "8 background");
        command
    };
    let refused = |why: &str| {
        let out = given(begun(&["bridge", "through", "studio", "--phone", PHONE]), b"");
        assert_eq!((out.status.code(), out.stdout.as_slice(), String::from_utf8(out.stderr).unwrap().trim_end()), (Some(1), &[][..], why));
    };
    refused("MacBook Pro does not let this phone reach studio.");
    phone.says(r#"{"use":["studio"]}"#);
    let out = given(begun(&["bridge", "through", "studio", "web", "5173", "--phone", PHONE]), b"GET / HTTP/1.1\r\n\r\n");
    assert!(out.status.success() && String::from_utf8_lossy(&out.stdout).ends_with("port 5173"), "{out:?}");
    let calls = std::fs::read_to_string(pair.here.0.join("ways")).unwrap();
    assert!(calls.lines().last().unwrap().starts_with("7 "), "{calls}");
    // One that goes on is the Core's child, and ends with the one of sshd's.
    let mut way = begun(&["bridge", "through", "studio", "--phone", PHONE]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut greeting = [0; 36];
    way.stdout.as_mut().unwrap().read_exact(&mut greeting).unwrap();
    assert_eq!(&greeting[..8], b"MOONBR01");
    let children = || {
        let out = Command::new("pgrep").args(["-P", core.trim(), "-f", "bridge through"]).output().unwrap();
        String::from_utf8(out.stdout).unwrap().lines().count()
    };
    assert_eq!((children(), ways(&pair.here)), (1, vec![format!("{PHONE} studio")]));
    way.kill().unwrap();
    way.wait().unwrap();
    until(|| children() == 0 && ways(&pair.here).is_empty());
    // Taken from the phone, it is over there too.
    let mut way = begun(&["bridge", "through", "studio", "--phone", PHONE]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    way.stdout.as_mut().unwrap().read_exact(&mut greeting).unwrap();
    phone.says(r#"{"leave":"all"}"#);
    until(|| way.try_wait().unwrap().is_some());
    refused("MacBook Pro does not let this phone reach studio.");
}

/// An agent does not get past the person by speaking as a phone.
#[test]
fn a_program_in_a_terminal_here_speaks_for_no_phone() {
    let pair = pair();
    let phone = Phone::ssh(&pair.here, PHONE);
    phone.says("");
    let home = pair.here.0.display().to_string();
    std::fs::write(pair.here.0.join("said"), message(&phone.told(r#"{"use":"all"}"#))).unwrap();
    let ask = pair.here.0.join("ask");
    for (args, input) in [(&["network", "phone"][..], format!("{home}/said")), (&["bridge", "through", "studio", "--phone", PHONE], "/dev/null".into())] {
        // Without what tells that it is in a Terminal: it is found by its
        // parents all the same.
        std::fs::write(&ask, script(&phone.command(args))).unwrap();
        crate::stand_ins::ready_to_run(&ask);
        std::fs::set_permissions(&ask, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
        let out = pair.here.0.join("ask.out");
        let _ = std::fs::remove_file(&out);
        pair.here.ok(&["open", "--", "sh", "-c", &format!("'{home}/ask' < '{input}' > '{home}/ask.now' 2>&1; echo \"exit $?\" >> '{home}/ask.now'; mv '{home}/ask.now' '{home}/ask.out'; sleep 300")]);
        let said = written(&out);
        assert!(said.contains("speak for a phone") && said.ends_with("exit 1\n"), "{args:?}: {said}");
    }
    assert!(computer(&phone.says(""), "studio").contains(r#""yours":false"#));
}

/// What a program in a Terminal here runs: its words and how it ended, once it
/// has.
pub(super) struct Asks(PathBuf);

impl Asks {
    /// `moonship` with these words of a shell's.
    pub(super) fn of(here: &Client, words: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let out = here.0.join(format!("asks-{}", NEXT.fetch_add(1, Ordering::Relaxed)));
        let (bin, file) = (env!("CARGO_BIN_EXE_moonship"), out.display());
        here.ok(&["open", "--", "sh", "-c", &format!("'{bin}' {words} > '{file}.now' 2>&1; echo \"exit $?\" >> '{file}.now'; mv '{file}.now' '{file}'; sleep 300")]);
        Self(out)
    }

    pub(super) fn ends(&self) -> String {
        written(&self.0)
    }

    pub(super) fn waits(&self) -> bool {
        !self.0.exists()
    }
}

/// The question that a phone shows, waited for: its number, and all of it.
#[track_caller]
pub(super) fn question(phone: &Phone) -> (u64, String) {
    let mut told = String::new();
    until(|| {
        told = phone.says("");
        !told.contains(r#""asks":[]"#)
    });
    let (_, asks) = told.split_once(r#""asks":["#).unwrap();
    let ask = asks.split_once("]}").map_or(asks, |(ask, _)| ask).to_owned();
    (revision(&ask, "id"), ask)
}

#[test]
fn what_an_agent_wants_connected_happens_once_a_person_allows_it_on_any_phone() {
    let pair = pair();
    let kept = untouched(&pair.here);
    let (phone, second) = (Phone::ssh(&pair.here, PHONE), Phone::ssh(&pair.here, SECOND));
    phone.says("");
    // The second of its model is the one that came later, by the second.
    std::thread::sleep(std::time::Duration::from_millis(1_100));
    second.says("");
    let yours = |phone: &Phone| computer(&phone.says(""), "studio").contains(r#""yours":true"#);

    // Each phone that is here shows it, and knows whether it is the one.
    let asks = Asks::of(&pair.here, "network connect 'iPhone 17 Pro' studio");
    let (id, ask) = question(&phone);
    assert!(ask.contains(r#""phone":"iPhone 17 Pro","you":true,"adds":["studio"],"leaves":[],"all":false"#), "{ask}");
    assert!(ask.contains(r#""by":"A program""#), "{ask}");
    let (same, ask) = question(&second);
    assert!(same == id && ask.contains(r#""phone":"iPhone 17 Pro","you":false"#), "{ask}");
    assert!(asks.waits() && !yours(&phone), "nothing happens by a question");
    // The same command again, as after one that was cut short, is the same
    // question.
    let again = Asks::of(&pair.here, "network connect 'iPhone 17 Pro' studio --wait 0");
    let waits = again.ends();
    assert!(waits.contains("Nobody has answered yet.") && waits.ends_with("exit 1\n"), "{waits}");
    assert_eq!(question(&phone).0, id);

    // The first answer counts, whichever phone it is given on.
    let answered = second.says(&format!(r#"{{"answer":{id},"yes":true}}"#));
    assert!(answered.contains(r#""asks":[],"failed":[]"#), "{answered}");
    assert_eq!(asks.ends(), "iPhone 17 Pro has studio now.\nexit 0\n");
    assert!(yours(&phone) && !yours(&second));
    let late = phone.says(&format!(r#"{{"answer":{id},"yes":false}}"#));
    assert!(late.contains(r#""failed":[{"what":"answer","computer":"","why":"Nobody waits for this answer any more."}]"#) && yours(&phone), "{late}");
    assert_eq!(Asks::of(&pair.here, "network connect 'iPhone 17 Pro' studio").ends(), "iPhone 17 Pro has studio already.\nexit 0\n");

    // A No holds, and is not got round by asking for more.
    let asks = Asks::of(&pair.here, "network connect 'iPhone 17 Pro 2' --all");
    let (id, ask) = question(&second);
    assert!(ask.contains(r#""you":true,"adds":["studio"],"leaves":[],"all":true"#), "{ask}");
    assert!(!yours(&second));
    second.says(&format!(r#"{{"answer":{id},"yes":false}}"#));
    let no = asks.ends();
    assert!(no.contains("A person said no.") && no.ends_with("exit 1\n") && !yours(&second), "{no}");
    let no = Asks::of(&pair.here, "network connect 'iPhone 17 Pro 2' studio").ends();
    assert!(no.contains("A person said no to this.") && no.ends_with("exit 1\n"), "{no}");
    assert!(second.says("").contains(r#""asks":[]"#));

    // What only a person does, and one who does it at a shell.
    let refused = Asks::of(&pair.here, "network rename 'iPhone 17 Pro' Mine").ends();
    assert!(refused.contains("give a phone another name") && refused.ends_with("exit 1\n"), "{refused}");
    let person = |args: &[&str]| pair.run(&[&["network"], args].concat());
    assert_eq!(person(&["disconnect", "iPhone 17 Pro", "studio"]), "iPhone 17 Pro no longer has studio.\n");
    assert!(!yours(&phone));
    assert_eq!(person(&["rename", "iPhone 17 Pro 2", "Alex\u{2019}s", "phone"]), "iPhone 17 Pro 2 is called Alex\u{2019}s phone now.\n");
    let list = person(&[]);
    assert!(list.contains("\nPhones\n") && list.contains("Alex\u{2019}s phone") && list.contains("studio"), "{list}");
    assert_eq!(untouched(&pair.here), kept);
}

/// The same by the tools that an agent's own program calls.
#[test]
fn an_agents_tools_tell_of_the_network_and_ask_the_person_too() {
    let pair = pair();
    let phone = Phone::ssh(&pair.here, PHONE);
    phone.says("");
    let call = |name: &str, with: &str| format!(r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"moonship_{name}","arguments":{with}}}}}"#);
    let start = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"test","version":"1"},"capabilities":{}}}"#;
    let runs = |lines: &[&str]| {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let file = pair.here.0.join(format!("calls-{}", NEXT.fetch_add(1, Ordering::Relaxed)));
        let begun = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        std::fs::write(&file, format!("{start}\n{begun}\n{}\n", lines.join("\n"))).unwrap();
        Asks::of(&pair.here, &format!("mcp --stdio < '{}'", file.display()))
    };
    let told = runs(&[r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#, &call("network", "{}")]).ends();
    for tool in ["moonship_network", "moonship_network_connect", "moonship_network_disconnect"] {
        assert!(told.contains(&format!(r#""name":"{tool}""#)), "{tool}: {told}");
    }
    assert!(told.contains("iPhone 17 Pro") && told.contains("studio"), "{told}");
    let asks = runs(&[&call("network_connect", r#"{"phone":"iPhone","computers":"studio"}"#)]);
    let (id, _) = question(&phone);
    assert!(asks.waits());
    phone.says(&format!(r#"{{"answer":{id},"yes":true}}"#));
    let done = asks.ends();
    assert!(done.contains(r#""status":"done","message":"iPhone 17 Pro has studio now.""#) || done.contains(r#""message":"iPhone 17 Pro has studio now.","status":"done""#), "{done}");
    let neither = runs(&[&call("network_disconnect", r#"{"phone":"iPhone"}"#)]).ends();
    assert!(neither.contains("Name the computers, or say all."), "{neither}");
    assert!(computer(&phone.says(""), "studio").contains(r#""yours":true"#));
}

/// The number by which a phone sees that something changed stands in the list
/// that every phone has read again when it changes, and only where a phone
/// can ask more.
#[test]
fn a_phone_sees_in_the_list_of_projects_that_something_changed() {
    let there = Client::new();
    std::fs::write(there.0.join("ssh-connection"), "192.0.2.7 50000 192.0.2.1 22").unwrap();
    let pair = Pair::through_to(there, "", "");
    let list = || pair.run(&["--on", "studio", "projects", "list"]);
    let first = list();
    assert!(first.contains(r#""projectOrder":true"#), "{first}");
    let number = revision(&first, "network");
    assert_eq!(revision(&list(), "network"), number);
    // Whoever follows the projects there hears of a change at once.
    let mut follows = std::os::unix::net::UnixStream::connect(pair.there.0.join("r/core.sock")).unwrap();
    follows.write_all(&[&1u32.to_le_bytes()[..], &[19]].concat()).unwrap();
    // A time of its own, as it is to show that nothing more is said: what
    // comes at the beginning is heard out before the phone does anything.
    follows.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
    let mut heard = move || {
        let mut length = [0; 4];
        follows.read_exact(&mut length).ok()?;
        let mut frame = vec![0; u32::from_le_bytes(length) as usize];
        follows.read_exact(&mut frame).unwrap();
        Some(frame)
    };
    for _ in 0..50 {
        if heard().is_none() {
            break;
        }
    }
    let there = Phone::ssh(&pair.there, PHONE);
    there.says("");
    until(|| heard().is_some());
    let known = revision(&list(), "network");
    assert_ne!(known, number);
    pair.there.ok(&["bridge", "add", "attic", "dev@attic"]);
    assert_ne!(revision(&list(), "network"), known);
    // Nobody from elsewhere asks: it says nothing of it.
    assert!(!pair.there.ok(&["projects", "list"]).contains(r#""network""#));
}

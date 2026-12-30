//! Two computers, and a phone, over the road (ADR 0087), with
//! `moonship-link` itself at each end, which answers on this computer alone.
//! It is a program of its own, which cargo does not build for these:
//!
//!     cargo build --locked --manifest-path link/Cargo.toml --target-dir target/link
//!
//! Where nobody has, each of these says so and tries nothing; where
//! `MOONSHIP_LINK_PROGRAM` names one that is not there it fails.
use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

const PHONE: &str = "8f1c02d47ab95e3360cc1f2a9b7e54d1";

fn program() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os("MOONSHIP_LINK_PROGRAM").filter(|named| !named.is_empty()) {
        assert!(Path::new(&named).is_file(), "{named:?} is not there");
        return Some(named.into());
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/link");
    let built = ["debug", "release"].map(|kind| root.join(kind).join("moonship-link")).into_iter().find(|program| program.is_file());
    if built.is_none() {
        eprintln!("NOT TRIED: there is no moonship-link. See the first lines of tests/road/mod.rs.");
    }
    built.map(|program| program.canonicalize().unwrap())
}

/// Gives a computer the program, at any port, for this computer alone.
fn on_the_road(client: &Client, program: &Path) {
    let folder = client.0.join("config/link");
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder).unwrap();
    std::fs::write(folder.join("settings.json"), r#"{"port":0,"alone":true}"#).unwrap();
    std::fs::write(client.0.join("link-program"), program.to_str().unwrap()).unwrap();
}

/// Two computers that have never met, the one saved on the other.
fn pair() -> Option<Pair> {
    let program = program()?;
    let (here, there) = (Client::new(), Client::new());
    on_the_road(&here, &program);
    on_the_road(&there, &program);
    Pair::reaches(&here, &there, "", "");
    here.ok(&["bridge", "add", "studio", "dev@studio"]);
    Some(Pair { here, there })
}

/// Whether the link of this computer goes over the road.
fn by_road(client: &Client) -> bool {
    let files = std::fs::read_dir(client.0.join("r")).into_iter().flatten().flatten();
    files.map(|file| file.file_name().into_string().unwrap()).any(|name| name.starts_with('b') && name.ends_with(".road"))
}

fn online(client: &Client) -> bool {
    client.ok(&["bridge", "status", "studio"]).contains("online")
}

fn connections(pair: &Pair) -> usize {
    std::fs::read_to_string(pair.here.0.join("connections")).unwrap_or_default().lines().count()
}

/// The program that a computer has running.
fn helper(client: &Client) -> Option<String> {
    let lock = std::fs::read_to_string(client.0.join("config/link/lock")).ok()?;
    let pid = lock.split_whitespace().nth(1)?.to_owned();
    let lives = Command::new("/bin/kill").args(["-0", &pid]).stderr(Stdio::null()).status().unwrap().success();
    lives.then_some(pid)
}

fn signal(signal: &str, pid: &str) {
    assert!(Command::new("/bin/kill").args([signal, pid]).status().unwrap().success());
}

fn kill(pid: &str) {
    signal("-KILL", pid);
}

/// One Terminal over there which says back what it reads.
fn echo(pair: &Pair) -> String {
    let id = pair.run(&["--on", "studio", "open", "--", "sh", "-c", "stty -echo; echo listening; while read x; do echo got-$x; done"]).trim().to_owned();
    until(|| pair.there.ok(&["read", &id]).contains("listening"));
    id
}

fn says(pair: &Pair, id: &str, word: &str) {
    pair.run(&["--on", "studio", "write", id, &format!("{word}\r")]);
    until(|| pair.there.ok(&["read", id]).contains(&format!("got-{word}")));
}

#[test]
fn a_link_that_met_over_ssh_goes_over_to_the_road_and_from_then_on_begins_there() {
    let Some(pair) = pair() else { return };
    pair.run(&["bridge", "connect", "studio"]);
    let id = echo(&pair);
    until(|| by_road(&pair.here));
    says(&pair, &id, "once");
    assert_eq!(connections(&pair), 1);
    // The one computer knows the other by its key and its name.
    let told = pair.there.ok(&["link", "--json"]);
    assert!(told.contains(r#""computers""#) && told.contains(r#""ms""#), "{told}");
    // No connection over SSH is left, and nobody misses it.
    until(|| {
        let ssh = std::fs::read_to_string(pair.here.0.join("connections")).unwrap();
        !Command::new("/bin/kill").args(["-0", ssh.trim()]).stderr(Stdio::null()).status().unwrap().success()
    });
    // The program ends on this side, as one that was killed.
    let before = helper(&pair.here).unwrap();
    kill(&before);
    until(|| helper(&pair.here).is_some_and(|now| now != before) && online(&pair.here));
    says(&pair, &id, "twice");
    // A link that is ended by a person and made anew asks nobody over SSH,
    // though that would lead nowhere now.
    std::fs::write(pair.here.0.join("away"), "").unwrap();
    pair.run(&["bridge", "disconnect", "studio"]);
    pair.run(&["bridge", "connect", "studio"]);
    assert!(by_road(&pair.here));
    says(&pair, &id, "again");
    let screen = pair.run(&["--on", "studio", "read", &id]);
    assert_eq!(["got-once", "got-twice", "got-again"].map(|word| screen.matches(word).count()), [1; 3], "{screen}");
    assert_eq!(connections(&pair), 1);
    let result = pair.run(&["bridge", "bench", "studio", "50"]);
    eprintln!("{result}");
}

/// The same over a link that is about to be another one: said again until it
/// was taken.
fn says_at_last(pair: &Pair, id: &str, word: &str) {
    let mut write = pair.here.command(&["--on", "studio", "write", id, &format!("{word}\r")]);
    until(|| write.output().unwrap().status.success());
    until(|| pair.there.ok(&["read", id]).contains(&format!("got-{word}")));
}

#[test]
fn where_the_road_leads_nowhere_the_link_goes_over_ssh_and_back_as_soon_as_it_leads_there_again() {
    let Some(pair) = pair() else { return };
    pair.run(&["bridge", "connect", "studio"]);
    until(|| by_road(&pair.here));
    let id = echo(&pair);
    // The program over there is gone, as one that was killed: it is begun
    // again, and the link finds that one by itself, though nobody uses it.
    let before = helper(&pair.there).unwrap();
    kill(&before);
    let began = Instant::now();
    until(|| helper(&pair.there).is_some_and(|now| now != before));
    eprintln!("begun again there after {:?}", began.elapsed());
    until(|| pair.there.ok(&["link", "--json"]).contains(r#""ms""#));
    eprintln!("reached after {:?}", began.elapsed());
    assert!(began.elapsed() < Duration::from_secs(20), "{:?}", began.elapsed());
    says_at_last(&pair, &id, "once");
    until(|| by_road(&pair.here) && online(&pair.here));
    // Nothing of it comes through, as in a network that lets nothing of its
    // kind through: the link stays with SSH, and tries it again at a press.
    let (there, met) = (helper(&pair.there).unwrap(), connections(&pair));
    signal("-STOP", &there);
    until(|| connections(&pair) > met && online(&pair.here) && !by_road(&pair.here));
    eprintln!("over SSH after {:?}", began.elapsed());
    says_at_last(&pair, &id, "again");
    signal("-CONT", &there);
    until(|| {
        pair.run(&["bridge", "connect", "studio"]);
        by_road(&pair.here)
    });
    says_at_last(&pair, &id, "last");
}

#[test]
fn a_computer_that_is_taken_away_there_is_out_at_once_and_only_ssh_lets_it_in_again() {
    let Some(pair) = pair() else { return };
    pair.run(&["bridge", "connect", "studio"]);
    until(|| by_road(&pair.here));
    let id = echo(&pair);
    std::fs::write(pair.here.0.join("away"), "").unwrap();
    let listed = pair.there.ok(&["link", "--json"]);
    let key = listed.split_once(r#""key": ""#).unwrap().1[..64].to_owned();
    pair.there.ok(&["link", "remove", &key[..12]]);
    until(|| !online(&pair.here));
    std::thread::sleep(Duration::from_secs(3));
    assert!(!online(&pair.here), "it came back over the road");
    std::fs::remove_file(pair.here.0.join("away")).unwrap();
    pair.run(&["bridge", "connect", "studio"]);
    says(&pair, &id, "once");
    until(|| by_road(&pair.here));
}

/// A phone: a `moonship-link` of its own, by which the test opens what the
/// app would.
struct Phone {
    folder: PathBuf,
    child: Child,
    /// How it finds the computer.
    way: String,
}

impl Phone {
    /// Says its key to `here` over SSH, and hears how that is found.
    fn meets(here: &Client, program: &Path, wants: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let folder = PathBuf::from("/tmp").join(format!("mp-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::DirBuilder::new().mode(0o700).create(&folder).unwrap();
        std::fs::write(folder.join("settings.json"), r#"{"port":0,"alone":true}"#).unwrap();
        let child = Command::new(program).arg("run").args([&folder, &folder]).args(["/bin/false", "1"]).spawn().unwrap();
        let mut phone = Self { folder, child, way: String::new() };
        let key = phone.asks(r#"{"who":true}"#).0.split_once(r#""id":""#).unwrap().1[..64].to_owned();
        let mut command = here.command(&["network", "phone"]);
        let mut said = command.env("SSH_CONNECTION", "192.0.2.9 50007 192.0.2.1 22").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        said.stdin.take().unwrap().write_all(&message(&told(&key, wants))).unwrap();
        let out = said.wait_with_output().unwrap();
        let answer = String::from_utf8_lossy(&out.stdout[4..]).into_owned();
        let way = answer.split_once(r#""link":"#).unwrap_or_else(|| panic!("{answer}")).1;
        phone.way = way[..=way.find('}').unwrap()].to_owned();
        phone
    }

    /// Asks its program one line, and reads one back; what follows is the
    /// stream.
    fn asks(&self, line: &str) -> (String, BufReader<UnixStream>) {
        let mut socket = found(|| UnixStream::connect(self.folder.join("link.sock")).ok()).expect("its program does not answer");
        socket.set_read_timeout(Some(PATIENCE)).unwrap();
        socket.write_all(format!("{line}\n").as_bytes()).unwrap();
        let mut stream = BufReader::new(socket);
        let mut answer = String::new();
        stream.read_line(&mut answer).unwrap();
        (answer, stream)
    }

    fn opens(&self, channel: u8, opening: &[u8]) -> (String, BufReader<UnixStream>) {
        let opening: String = opening.iter().map(|byte| format!("{byte:02x}")).collect();
        self.asks(&format!(r#"{{"open":{},"channel":{channel},"opening":"{opening}","pack":true}}"#, self.way))
    }

    /// The stream, once the computer has answered with this byte.
    #[track_caller]
    fn stands(&self, channel: u8, opening: &[u8], answer: u8) -> BufReader<UnixStream> {
        let (told, mut stream) = self.opens(channel, opening);
        assert!(told.contains(r#""ok":true"#), "{told}");
        let mut first = [9];
        stream.read_exact(&mut first).unwrap();
        assert_eq!(first, [answer], "channel {channel}");
        stream
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn told(key: &str, wants: &str) -> String {
    format!(r#"{{"network":1,"phone":{{"id":"{PHONE}","name":"iPhone 17 Pro","model":"iPhone 17 Pro","kind":"phone","system":"iOS 27.3","app":"0.58.0","link":"{key}"}},"do":[{wants}]}}"#)
}

fn message(text: &str) -> Vec<u8> {
    [&(text.len() as u32).to_be_bytes()[..], text.as_bytes()].concat()
}

fn hears(stream: &mut impl Read) -> String {
    let mut length = [0; 4];
    stream.read_exact(&mut length).unwrap();
    let mut text = vec![0; u32::from_be_bytes(length) as usize];
    stream.read_exact(&mut text).unwrap();
    String::from_utf8(text).unwrap()
}

#[test]
fn a_phone_that_said_its_key_once_has_all_of_its_channels_over_the_road_until_it_is_removed() {
    let Some(program) = program() else { return };
    let here = Client::new();
    on_the_road(&here, &program);
    let phone = Phone::meets(&here, &program, "");
    // Its Moonship, and again the same one, and not another.
    let mut hello = [0; 36];
    phone.stands(1, b"", 1).read_exact(&mut hello).unwrap();
    assert!(hello.starts_with(b"MOONBR01"), "{hello:?}");
    let mut again = [0; 36];
    let mut stream = phone.stands(8, &hello, 1);
    stream.read_exact(&mut again).unwrap();
    assert_eq!(again, hello);
    let mut other = hello;
    other[30] ^= 1;
    phone.stands(8, &other, 2);
    other[10] ^= 1;
    phone.stands(8, &other, 3);
    // What serves a page here, and that page.
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    hears(&mut phone.stands(9, b"", 1));
    let place = |host: &str, port: u16| message(&format!(r#"{{"host":"{host}","port":{port}}}"#));
    let mut page = phone.stands(14, &place("app.localhost", port), 1);
    let (mut came, _) = server.accept().unwrap();
    came.write_all(b"hava-durumu").unwrap();
    drop(came);
    let mut read = String::new();
    page.read_to_string(&mut read).unwrap();
    assert_eq!(read, "hava-durumu");
    drop(server);
    phone.stands(14, &place("localhost", port), 5);
    // Its files, where this computer has what serves them.
    let (_, mut files) = phone.opens(11, b"");
    let mut first = [9];
    files.read_exact(&mut first).unwrap();
    if first == [1] {
        files.get_mut().write_all(&[0, 0, 0, 5, 1, 0, 0, 0, 3]).unwrap();
        let version = hears(&mut files);
        assert!(version.as_bytes().starts_with(&[2, 0, 0, 0, 3]), "{version:?}");
    } else {
        eprintln!("this computer has no sftp-server");
    }
    // Nothing of a computer's, and nothing that is not known.
    phone.stands(15, b"", 0);
    phone.stands(3, b"", 0);
    phone.stands(200, b"", 0);
    // It says who it is by this way as by any other, and leaves by it.
    let mut asked = phone.stands(12, &message(&told("", r#"{"name":"Alex’s phone"}"#)), 1);
    let answer = hears(&mut asked);
    assert!(answer.contains(r#""you":{"name":"Alex’s phone""#) && !answer.contains(r#""link""#), "{answer}");
    let mut asked = phone.stands(12, &message(&told("", r#"{"forget":true}"#)), 1);
    assert!(!hears(&mut asked).contains(r#""you""#));
    let began = Instant::now();
    let mut rest = Vec::new();
    let _ = stream.read_to_end(&mut rest);
    eprintln!("out after {:?}", began.elapsed());
    let (refused, _) = phone.opens(1, b"");
    assert!(refused.contains(r#""why":"refused""#), "{refused}");
}

#[test]
fn a_phone_goes_through_one_computer_to_another_over_the_road_all_the_way() {
    let Some(pair) = pair() else { return };
    pair.run(&["bridge", "connect", "studio"]);
    until(|| by_road(&pair.here));
    let phone = Phone::meets(&pair.here, &program().unwrap(), r#"{"use":["studio"]}"#);
    let wants = |what: &str| message(&format!(r#"{{"computer":"studio",{what}}}"#));
    let mut hello = [0; 36];
    let mut stream = phone.stands(13, &wants(r#""what":"terminal""#), 1);
    stream.read_exact(&mut hello).unwrap();
    assert_eq!(hello[8..24], std::fs::read(pair.there.0.join("config/device-id")).unwrap());
    hears(&mut phone.stands(13, &wants(r#""what":"servers""#), 1));
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    let mut page = phone.stands(13, &wants(&format!(r#""what":"web","port":{port}"#)), 1);
    let (mut came, _) = server.accept().unwrap();
    // The end of what the phone says comes there, and that of the page here.
    page.get_mut().write_all(b"GET /").unwrap();
    page.get_mut().shutdown(std::net::Shutdown::Write).unwrap();
    let mut asked = String::new();
    came.read_to_string(&mut asked).unwrap();
    assert_eq!(asked, "GET /");
    came.write_all(b"orbit").unwrap();
    drop(came);
    let mut read = String::new();
    page.read_to_string(&mut read).unwrap();
    assert_eq!(read, "orbit");
    // Nothing of it went over SSH, and why a way is not there is said.
    assert_eq!(connections(&pair), 1);
    let mut none = phone.stands(13, &message(r#"{"computer":"attic","what":"terminal"}"#), 0);
    assert!(hears(&mut none).contains("attic"));
}

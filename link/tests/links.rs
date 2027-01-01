//! Two sides on this computer alone: no packet of these leaves it.

use moonship_link::road::{Pack, Road, Serves, Settings, Stream, Why};
use moonship_link::stream::{framed, join};
use moonship_link::tokio;
use moonship_link::way::Way;
use moonship_link::{EndpointId, SecretKey};
use serde_json::{Value, json};
use std::future::Future;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const SECOND: Duration = Duration::from_secs(1);

fn secret(byte: u8) -> SecretKey {
    SecretKey::from_bytes(&[byte; 32])
}

fn settings(byte: u8, port: u16) -> Settings {
    Settings { secret: secret(byte), port, relay: None, mapper: false, alone: true }
}

/// Says 1 and then whatever it hears.
#[derive(Debug)]
struct Echo(AtomicBool);

impl Serves for Echo {
    fn admits(&self, _: EndpointId) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    fn serve(&self, stream: Stream) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        Box::pin(async move {
            let (mut giver, taker, _line) = stream.apart();
            giver.give(&[1]).await.unwrap();
            let (near, far) = tokio::io::duplex(1 << 16);
            let ((read, write), (mut from, mut to)) = (tokio::io::split(near), tokio::io::split(far));
            tokio::spawn(async move {
                let _ = tokio::io::copy(&mut from, &mut to).await;
                let _ = tokio::io::AsyncWriteExt::shutdown(&mut to).await;
            });
            join((giver, taker), read, write).await;
        })
    }
}

async fn sides() -> (Road, Way, Arc<Echo>, Road) {
    let echo = Arc::new(Echo(AtomicBool::new(true)));
    let host = Road::begin(settings(1, 0), Some(echo.clone())).await.unwrap();
    let guest = Road::begin(settings(2, 0), None).await.unwrap();
    let mut way = host.way().await;
    way.at = vec![([127, 0, 0, 1], host.port()).into()];
    (host, way, echo, guest)
}

async fn open(road: &Road, way: &Way, pack: Pack) -> Result<Stream, Why> {
    road.open(way, 1, &[], pack, SECOND * 3, SECOND * 3).await
}

async fn says(stream: &mut Stream, text: &[u8]) {
    stream.giver.give(text).await.unwrap();
    let mut back = vec![0; text.len()];
    stream.taker.exactly(&mut back).await.unwrap();
    assert!(back == text, "{} bytes came back as others", text.len());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stream_goes_both_ways_packed_or_not_and_to_its_end() {
    let (_host, way, _echo, guest) = sides().await;
    for pack in [Pack::Always, Pack::Never, Pack::Far] {
        let mut stream = open(&guest, &way, pack).await.unwrap();
        let mut answer = [0];
        stream.taker.exactly(&mut answer).await.unwrap();
        assert_eq!(answer, [1]);
        says(&mut stream, b"hava-durumu").await;
        // More than any window holds: it may not wait for itself.
        let much = (0..12_u32 << 18).flat_map(|n| (n / 7).to_be_bytes()).collect::<Vec<_>>();
        let (mut giver, mut taker, _line) = stream.apart();
        let sent = much.clone();
        let sends = tokio::spawn(async move {
            giver.give(&sent).await.unwrap();
            giver.finish();
        });
        let mut back = vec![0; much.len()];
        taker.exactly(&mut back).await.unwrap();
        assert!(back == much);
        assert_eq!(taker.take(&mut [0; 9]).await.unwrap(), 0, "its end did not come");
        sends.await.unwrap();
    }
    let connected = guest.connected();
    assert_eq!(connected.as_array().unwrap().len(), 1, "each stream had a connection of its own: {connected}");
}

#[tokio::test(flavor = "multi_thread")]
async fn who_may_not_come_in_is_told_so_and_who_no_longer_may_is_put_out() {
    let (host, way, echo, guest) = sides().await;
    echo.0.store(false, Ordering::Relaxed);
    assert_eq!(open(&guest, &way, Pack::Never).await.err(), Some(Why::Refused));
    echo.0.store(true, Ordering::Relaxed);
    let mut stream = open(&guest, &way, Pack::Never).await.unwrap();
    says(&mut stream, &[]).await;
    echo.0.store(false, Ordering::Relaxed);
    host.sort_out();
    tokio::time::timeout(SECOND, stream.lost()).await.expect("it stayed connected");
    assert_eq!(open(&guest, &way, Pack::Never).await.err(), Some(Why::Refused));
}

/// Two computers that work on each other have one connection, whoever dialled
/// it.
#[tokio::test(flavor = "multi_thread")]
async fn who_no_longer_may_is_put_out_of_a_connection_that_was_dialled_from_here_as_well() {
    let (host, way, echo, _) = sides().await;
    let there = Road::begin(settings(4, 0), Some(Arc::new(Echo(AtomicBool::new(true))))).await.unwrap();
    let mut back = there.way().await;
    back.at = vec![([127, 0, 0, 1], there.port()).into()];
    let mut own = open(&host, &back, Pack::Never).await.unwrap();
    let mut its = open(&there, &way, Pack::Never).await.unwrap();
    for stream in [&mut own, &mut its] {
        stream.taker.exactly(&mut [0]).await.unwrap();
        says(stream, b"hava-durumu").await;
    }
    assert_eq!(there.connected().as_array().unwrap().len(), 1);
    echo.0.store(false, Ordering::Relaxed);
    host.sort_out();
    let ended = tokio::time::timeout(SECOND, its.taker.exactly(&mut [0])).await.expect("it goes on");
    assert!(ended.is_err());
    assert_eq!(open(&there, &way, Pack::Never).await.err(), Some(Why::Refused));
    says(&mut own, b"and on").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_does_not_answer_is_said_to_be_silent_within_its_time() {
    let guest = Road::begin(settings(2, 0), None).await.unwrap();
    let mut way = Way::new(secret(1).public());
    assert_eq!(open(&guest, &way, Pack::Never).await.err(), Some(Why::Nowhere));
    let nobody = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    way.at = vec![nobody.local_addr().unwrap()];
    let began = Instant::now();
    let tried = guest.open(&way, 1, &[], Pack::Never, SECOND, SECOND).await;
    assert_eq!(tried.err(), Some(Why::Silent));
    assert!(began.elapsed() < SECOND * 2, "{:?}", began.elapsed());
    // Another one is there than the one that is looked for.
    let other = Road::begin(settings(3, 0), Some(Arc::new(Echo(AtomicBool::new(true))))).await.unwrap();
    way.at = vec![([127, 0, 0, 1], other.port()).into()];
    assert!(guest.open(&way, 1, &[], Pack::Never, SECOND, SECOND).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn after_the_other_side_began_anew_the_next_stream_stands() {
    let (host, way, _echo, guest) = sides().await;
    let port = host.port();
    let mut stream = open(&guest, &way, Pack::Always).await.unwrap();
    host.close().await;
    tokio::time::timeout(SECOND * 2, stream.lost()).await.expect("its end was not said");
    assert!(stream.taker.exactly(&mut [0; 2]).await.is_err());
    drop(host);
    let host = Road::begin(settings(1, port), Some(Arc::new(Echo(AtomicBool::new(true))))).await.unwrap();
    assert_eq!(host.port(), port, "it is not where it is looked for");
    let comes = open(&guest, &way, Pack::Always).await;
    assert!(comes.is_ok(), "{:?}", comes.err());
}

/// Whoever only waits on a stream asks for no other one: it has to hear by
/// itself that the other side is another one now, and not first by a clock
/// of its own.
#[test]
fn a_stream_to_a_helper_that_was_cut_off_ends_as_soon_as_the_next_one_answers() {
    let near = Helper::begin("waits", "");
    let id = near.way()["id"].as_str().unwrap().to_owned();
    let mut far = Helper::begin("cut", &format!("{id} computer\n"));
    let port = far.way()["port"].as_u64().unwrap();
    std::fs::write(far.folder.join("settings.json"), format!(r#"{{"port": {port}, "alone": true}}"#)).unwrap();
    let (answer, mut stream) = near.ask(&json!({"open": far.way(), "channel": 15}));
    assert_eq!(answer["ok"], true, "{answer}");
    let mut said = vec![0; 1 + 3 + 64 + 1];
    stream.read_exact(&mut said).unwrap();
    // Whoever looks after it hears of it at once.
    let (_, mut stays) = far.ask(&json!({"stay": true}));
    far.child.kill().unwrap();
    far.child.wait().unwrap();
    assert_eq!(stays.read(&mut [0]).unwrap(), 0);
    let began = Instant::now();
    far.child = Helper::run(&far.folder);
    assert_eq!(stream.read(&mut [0; 9]).unwrap_or(0), 0);
    assert!(began.elapsed() < SECOND * 7, "{:?}", began.elapsed());
    eprintln!("told after {:?}", began.elapsed());
    let (answer, _) = near.ask(&json!({"open": far.way(), "channel": 15}));
    assert_eq!(answer["ok"], true, "{answer}");
}

/// A computer that went into another network has another address, which is
/// heard over some other way. The connection there is dead, and nobody said so.
#[test]
fn a_helper_that_is_found_elsewhere_now_is_reached_there_though_the_connection_before_never_ended() {
    let near = Helper::begin("stands", "");
    let id = near.way()["id"].as_str().unwrap().to_owned();
    let mut far = Helper::begin("moves", &format!("{id} computer\n"));
    let before = far.way();
    let (answer, _stream) = near.ask(&json!({"open": before, "channel": 15}));
    assert_eq!(answer["ok"], true, "{answer}");
    far.child.kill().unwrap();
    far.child.wait().unwrap();
    // It asks for the port it had, unless it does not know it any more.
    std::fs::remove_file(far.folder.join("port")).unwrap();
    let began = Instant::now();
    far.child = Helper::run(&far.folder);
    let now = far.way();
    assert_ne!(before["at"], now["at"]);
    let (answer, _) = near.ask(&json!({"open": now, "channel": 15, "within": 8000, "answers": 8000}));
    assert_eq!(answer["ok"], true, "{answer}");
    eprintln!("reached after {:?}", began.elapsed());
    assert!(began.elapsed() < SECOND * 7, "{:?}", began.elapsed());
}

#[tokio::test(flavor = "multi_thread")]
async fn what_ran_while_this_device_slept_for_a_moment_runs_on() {
    let (_host, way, _echo, guest) = sides().await;
    let mut stream = open(&guest, &way, Pack::Always).await.unwrap();
    says(&mut stream, &[]).await;
    guest.woken();
    let began = Instant::now();
    let comes = open(&guest, &way, Pack::Always).await;
    assert!(comes.is_ok(), "{:?}", comes.err());
    assert!(began.elapsed() < SECOND, "{:?}", began.elapsed());
    stream.taker.exactly(&mut [0]).await.unwrap();
    says(&mut stream, b"and on").await;
}

/// The helper itself, with a program that plays Moonship.
struct Helper {
    folder: PathBuf,
    child: Child,
}

impl Helper {
    fn begin(name: &str, guests: &str) -> Self {
        let folder = PathBuf::from("/tmp").join(format!("ml-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("settings.json"), r#"{"port": 0, "alone": true}"#).unwrap();
        std::fs::write(folder.join("in"), guests).unwrap();
        let program = folder.join("moonship");
        let does = "#!/bin/sh\n[ \"$1 $2\" = 'link take' ] || exit 3\nprintf '\\001%s %s ' \"$3\" \"$MOONSHIP_LINK_FROM\"\nexec cat\n";
        std::fs::write(&program, does).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
        Self { child: Self::run(&folder), folder }
    }

    fn run(folder: &Path) -> Child {
        let mut command = Command::new(env!("CARGO_BIN_EXE_moonship-link"));
        command.arg("run").args([folder, folder, &folder.join("moonship")]).arg("0.58.0");
        command.spawn().unwrap()
    }

    /// Asks one line and reads one back; what follows is the stream.
    fn ask(&self, asked: &Value) -> (Value, BufReader<UnixStream>) {
        let end = Instant::now() + SECOND * 10;
        let mut socket = loop {
            match UnixStream::connect(self.folder.join("link.sock")) {
                Ok(socket) => break socket,
                Err(why) => assert!(Instant::now() < end, "{why}"),
            }
            std::thread::sleep(SECOND / 50);
        };
        socket.set_read_timeout(Some(SECOND * 10)).unwrap();
        socket.write_all(format!("{asked}\n").as_bytes()).unwrap();
        let mut read = BufReader::new(socket);
        let mut line = String::new();
        read.read_line(&mut line).unwrap();
        (serde_json::from_str(&line).unwrap(), read)
    }

    fn way(&self) -> Value {
        let (mut who, _) = self.ask(&json!({"who": true}));
        who["at"] = json!([format!("127.0.0.1:{}", who["port"])]);
        who
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn one_computer_reaches_another_through_the_two_helpers() {
    let near = Helper::begin("near", "");
    let own = near.way();
    let id = own["id"].as_str().unwrap();
    assert_eq!(own["version"], "0.58.0");
    let far = Helper::begin("far", &format!("{id} computer\n"));
    let (answer, mut stream) = near.ask(&json!({"open": far.way(), "channel": 15, "opening": "00000002"}));
    assert_eq!(answer["ok"], true, "{answer}");
    stream.get_mut().write_all(b"{}").unwrap();
    let mut said = vec![0; 1 + 3 + 64 + 1 + 6];
    stream.read_exact(&mut said).unwrap();
    assert_eq!(said, [b"\x0115 ", id.as_bytes(), b" \0\0\0\x02{}"].concat());
    // A computer has no part of what is a phone's.
    let (_, mut none) = near.ask(&json!({"open": far.way(), "channel": 13}));
    let mut said = Vec::new();
    none.read_to_end(&mut said).unwrap();
    assert_eq!(said, [0]);
    // Its end on this side ends the program over there, and that this one.
    stream.get_mut().shutdown(std::net::Shutdown::Write).unwrap();
    assert_eq!(stream.read(&mut [0; 9]).unwrap(), 0);
    // And the other way round it may not come in.
    let (answer, _) = far.ask(&json!({"open": near.way(), "channel": 15}));
    assert_eq!(answer["why"], "refused", "{answer}");
}

#[test]
fn a_phone_reaches_a_page_of_the_computer_and_only_where_it_may() {
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for asked in server.incoming().flatten() {
            let mut line = String::new();
            let mut read = BufReader::new(asked);
            read.read_line(&mut line).unwrap();
            read.get_mut().write_all(&line.to_uppercase().into_bytes().repeat(9000)).unwrap();
        }
    });
    let ids = [secret(5).public(), secret(6).public()];
    let host = Helper::begin("pages", &format!("{} phone pages\n{} phone\n", ids[0], ids[1]));
    let way = Way::read(&host.way()).unwrap();
    let threads = tokio::runtime::Runtime::new().unwrap();
    let reach = |byte: u8, place: Value| {
        let opening = framed(place.to_string().as_bytes());
        let way = way.clone();
        threads.block_on(async move {
            let phone = Road::begin(settings(byte, 0), None).await.unwrap();
            let mut stream = phone.open(&way, 14, &opening, Pack::Always, SECOND * 3, SECOND * 15).await.unwrap();
            let mut answer = [0];
            stream.taker.exactly(&mut answer).await.unwrap();
            if answer == [1] {
                stream.giver.give(b"get it\n").await.unwrap();
                stream.giver.finish();
                let mut page = vec![0; 7 * 9000];
                stream.taker.exactly(&mut page).await.unwrap();
                assert!(page == b"GET IT\n".repeat(9000));
                assert_eq!(stream.taker.take(&mut [0]).await.unwrap(), 0);
            }
            phone.close().await;
            answer[0]
        })
    };
    assert_eq!(reach(5, json!({"host": "127.0.0.1", "port": port})), 1);
    assert_eq!(reach(5, json!({"host": "orbit.localhost", "port": port})), 1);
    assert_eq!(reach(5, json!({"host": "127.0.0.1", "port": 1})), 5);
    assert_eq!(reach(5, json!({"host": "-x", "port": port})), 0);
    assert_eq!(reach(5, json!({"host": "127.0.0.1", "port": 0})), 0);
    assert_eq!(reach(6, json!({"host": "127.0.0.1", "port": port})), 0);
}

#[test]
fn everybody_who_comes_in_has_the_channels_that_are_theirs_and_no_others() {
    let ids = [secret(7).public(), secret(8).public(), secret(9).public()];
    let host = Helper::begin("rooms", &format!("{} computer\n{} phone pages\n{} phone\n", ids[0], ids[1], ids[2]));
    let way = Way::read(&host.way()).unwrap();
    let threads = tokio::runtime::Runtime::new().unwrap();
    // Each asks for every channel, the screens of a Mac apart, for which no
    // window waits here. Where one asks for a page, nobody answers there, and
    // it hears that.
    let place = framed(br#"{"host": "127.0.0.1", "port": 1}"#);
    let let_in = |byte: u8| -> Vec<u8> {
        let (way, place) = (way.clone(), place.clone());
        threads.block_on(async move {
            let device = Road::begin(settings(byte, 0), None).await.unwrap();
            let mut let_in = Vec::new();
            for channel in (1..=15).filter(|channel| ![4, 5, 6].contains(channel)) {
                let mut stream = device.open(&way, channel, &place, Pack::Never, SECOND * 3, SECOND * 15).await.unwrap();
                let mut answer = [0];
                stream.taker.exactly(&mut answer).await.unwrap();
                if answer != [0] {
                    let_in.push(channel);
                }
            }
            device.close().await;
            let_in
        })
    };
    assert_eq!(let_in(7), [2, 9, 11, 14, 15]);
    assert_eq!(let_in(8), [1, 2, 8, 9, 11, 12, 13, 14]);
    assert_eq!(let_in(9), [1, 2, 8, 11, 12, 13]);
}

#[test]
fn a_helper_that_is_told_to_leave_lets_another_one_in_with_the_same_key_and_port() {
    let mut host = Helper::begin("leaves", "");
    let before = host.way();
    // A second one beside it sees that it is not needed.
    let mut second = Helper::run(&host.folder);
    assert!(second.wait().unwrap().success());
    assert_eq!(host.ask(&json!({"leave": true})).0["ok"], true);
    assert!(host.child.wait().unwrap().success());
    assert!(!host.folder.join("link.sock").exists());
    host.child = Helper::run(&host.folder);
    let after = host.way();
    assert_eq!((&after["id"], &after["port"]), (&before["id"], &before["port"]));
    // Without its folder it has nothing left to do.
    std::fs::remove_dir_all(&host.folder).unwrap();
    let end = Instant::now() + SECOND * 10;
    while host.child.try_wait().unwrap().is_none() {
        assert!(Instant::now() < end, "it stayed");
        std::thread::sleep(SECOND / 20);
    }
}

/// As after an update of Moonship: one is told to leave, and the next is begun
/// at once. A phone that sleeps does not say that it heard the end. The one
/// that leaves waits for that a while, and so the next one waits, too.
#[test]
fn the_next_helper_follows_one_that_is_still_taking_leave() {
    let near = Helper::begin("sleeps", "");
    let id = near.way()["id"].as_str().unwrap().to_owned();
    let mut far = Helper::begin("follows", &format!("{id} computer\n"));
    let before = far.way();
    let (answer, _stream) = near.ask(&json!({"open": before, "channel": 15}));
    assert_eq!(answer["ok"], true, "{answer}");
    let stops = Command::new("kill").arg("-STOP").arg(near.child.id().to_string()).status();
    assert!(stops.unwrap().success());
    let began = Instant::now();
    assert_eq!(far.ask(&json!({"leave": true})).0["ok"], true);
    while far.folder.join("link.sock").exists() {
        std::thread::sleep(SECOND / 500);
    }
    let next = Helper::run(&far.folder);
    let mut first = std::mem::replace(&mut far.child, next);
    assert!(first.wait().unwrap().success());
    eprintln!("took leave for {:?}", began.elapsed());
    let after = far.way();
    assert_eq!((&after["id"], &after["port"]), (&before["id"], &before["port"]));
    assert!(began.elapsed() < SECOND * 7, "{:?}", began.elapsed());
}

/// As after a restart of the computer: another program has this one's port for
/// a moment. Who was away looks for it there.
#[test]
fn a_port_that_another_program_had_for_a_moment_is_taken_again() {
    let mut host = Helper::begin("port", "");
    let port = |host: &Helper| host.way()["port"].as_u64().unwrap() as u16;
    let known = port(&host);
    let ends = |host: &mut Helper| {
        assert_eq!(host.ask(&json!({"leave": true})).0["ok"], true);
        assert!(host.child.wait().unwrap().success());
    };
    // It has let it go by the time this one begins again.
    ends(&mut host);
    let other = std::net::UdpSocket::bind(("127.0.0.1", known)).unwrap();
    host.child = Helper::run(&host.folder);
    let second = port(&host);
    assert_ne!(second, known);
    let told = host.ask(&json!({"who": true})).0["at"].clone();
    assert_eq!(told, json!([format!("127.0.0.1:{second}"), format!("127.0.0.1:{known}")]), "who hears of it now finds it later, too");
    drop(other);
    ends(&mut host);
    host.child = Helper::run(&host.folder);
    assert_eq!(port(&host), known);
    // It lets it go while this one runs, which then makes room for the next
    // one: Moonship begins that.
    ends(&mut host);
    let other = std::net::UdpSocket::bind(("127.0.0.1", known)).unwrap();
    host.child = Helper::run(&host.folder);
    assert_ne!(port(&host), known);
    drop(other);
    let end = Instant::now() + SECOND * 15;
    while host.child.try_wait().unwrap().is_none() {
        assert!(Instant::now() < end, "it stayed");
        std::thread::sleep(SECOND / 20);
    }
    host.child = Helper::run(&host.folder);
    assert_eq!(port(&host), known);
}

/// As after a new computer was set up from a copy of the old one, which is
/// still in use: both have the key of one.
#[tokio::test(flavor = "multi_thread")]
async fn two_computers_with_one_key_do_not_put_each_other_out() {
    let (_host, way, _echo, old) = sides().await;
    let new = Road::begin(settings(2, 0), None).await.unwrap();
    let mut one = open(&old, &way, Pack::Never).await.unwrap();
    one.taker.exactly(&mut [0]).await.unwrap();
    let mut other = open(&new, &way, Pack::Never).await.unwrap();
    other.taker.exactly(&mut [0]).await.unwrap();
    for _ in 0..3 {
        says(&mut one, b"the old one").await;
        says(&mut other, b"the new one").await;
        tokio::time::sleep(SECOND).await;
    }
}

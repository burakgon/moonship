//! The calls as the two apps make them, against a computer in this process.

use super::*;
use moonship_link::EndpointId;
use moonship_link::road::{Serves, Stream};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::sleep;

const SECOND: Duration = Duration::from_secs(1);

/// Says 1, and then whatever it hears, to its end.
#[derive(Debug)]
struct Echo(AtomicBool);

impl Serves for Echo {
    fn admits(&self, _: EndpointId) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    fn serve(&self, stream: Stream) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        Box::pin(async move {
            let (mut giver, mut taker, _line) = stream.apart();
            let _ = giver.give(&[1]).await;
            let mut piece = vec![0; 1 << 15];
            while let Ok(count) = taker.take(&mut piece).await {
                if count == 0 {
                    return giver.finish();
                }
                if giver.give(&piece[..count]).await.is_err() {
                    return;
                }
            }
        })
    }
}

/// A computer, its way as the apps are told it, and what switches it.
struct Computer {
    way: String,
    echo: Arc<Echo>,
    _threads: Runtime,
}

fn computer(byte: u8) -> Computer {
    let threads = Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let echo = Arc::new(Echo(AtomicBool::new(true)));
    let settings = Settings { secret: SecretKey::from_bytes(&[byte; 32]), port: 0, relay: None, mapper: false, alone: true };
    let road = threads.block_on(Road::begin(settings, Some(echo.clone()))).unwrap();
    let way = format!(r#"{{"id":"{}","at":["127.0.0.1:{}"],"names":[],"relay":""}}"#, road.id(), road.port());
    Computer { way, echo, _threads: threads }
}

fn asked(way: &str, more: &str) -> String {
    format!(r#"{{"way":{way},"channel":1,"within":3000,"answers":3000{more}}}"#)
}

struct Phone(*mut Link);

impl Phone {
    fn new() -> Self {
        let mut secret = [0; 32];
        unsafe { moonship_link_key(secret.as_mut_ptr()) };
        let link = unsafe { moonship_link_open(secret.as_ptr()) };
        assert!(!link.is_null());
        Self(link)
    }

    fn dial(&self, asked: &str) -> Result<*mut Channel, String> {
        let mut why = [b'?'; 16];
        let channel =
            unsafe { moonship_link_dial_now(self.0, asked.as_ptr(), asked.len(), std::ptr::null(), 0, why.as_mut_ptr()) };
        let end = why.iter().position(|&byte| byte == 0).unwrap_or(0);
        if channel.is_null() { Err(String::from_utf8_lossy(&why[..end]).into_owned()) } else { Ok(channel) }
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        unsafe { moonship_link_close(self.0) };
    }
}

fn read(channel: *const Channel, count: usize) -> Vec<u8> {
    let mut all = Vec::new();
    while all.len() < count {
        let mut piece = vec![0; count - all.len()];
        let got = unsafe { moonship_link_read(channel, piece.as_mut_ptr(), piece.len()) };
        assert!(got > 0, "{got} after {} of {count}", all.len());
        all.extend_from_slice(&piece[..got as usize]);
    }
    all
}

#[test]
fn a_key_is_known_by_the_id_that_others_see() {
    let (mut secret, mut id) = ([0; 32], [0; 64]);
    unsafe { moonship_link_key(secret.as_mut_ptr()) };
    unsafe { moonship_link_id(secret.as_ptr(), id.as_mut_ptr()) };
    assert_eq!(String::from_utf8_lossy(&id), SecretKey::from_bytes(&secret).public().to_string());
}

#[test]
fn a_stream_of_the_waiting_calls_goes_both_ways_and_to_its_end() {
    let (host, phone) = (computer(1), Phone::new());
    for more in ["", r#","pack":true"#, r#","pack":false"#] {
        let channel = phone.dial(&asked(&host.way, more)).unwrap();
        assert_eq!(read(channel, 1), [1]);
        let much: Vec<u8> = (0..1_u32 << 18).flat_map(|n| (n / 7).to_be_bytes()).collect();
        // The calls go to a stream from more than one thread at once.
        let (there, sent) = (channel as usize, much.clone());
        let writes = std::thread::spawn(move || {
            let channel = there as *const Channel;
            assert!(unsafe { moonship_link_write(channel, sent.as_ptr(), sent.len()) });
            unsafe { moonship_link_finish(channel) };
        });
        assert!(read(channel, much.len()) == much);
        writes.join().unwrap();
        assert_eq!(unsafe { moonship_link_read(channel, [0; 9].as_mut_ptr(), 9) }, 0, "its end did not come");
        unsafe { moonship_link_free(channel) };
    }
    let mut told = vec![0; 4096];
    let count = unsafe { moonship_link_connected(phone.0, told.as_mut_ptr(), told.len()) };
    let told: Value = serde_json::from_slice(&told[..count]).unwrap();
    assert_eq!(told.as_array().unwrap().len(), 1, "{told}");
    assert!(told[0]["by"].as_str().unwrap().starts_with("127.0.0.1:"), "{told}");
    assert_eq!(unsafe { moonship_link_connected(phone.0, std::ptr::null_mut(), 0) }, count);
    // One that only listens has a connection of its own.
    let quiet = phone.dial(&asked(&host.way, r#","quiet":true"#)).unwrap();
    assert_eq!(read(quiet, 1), [1]);
    assert!(unsafe { moonship_link_connected(phone.0, std::ptr::null_mut(), 0) } > count + 60);
    unsafe { moonship_link_free(quiet) };
}

#[test]
fn why_there_is_no_stream_is_a_word() {
    let (host, phone) = (computer(2), Phone::new());
    host.echo.0.store(false, Ordering::Relaxed);
    assert_eq!(phone.dial(&asked(&host.way, "")), Err("refused".into()));
    let silent = format!(r#"{{"id":"{}","at":["192.0.2.1:47762"]}}"#, SecretKey::from_bytes(&[8; 32]).public());
    assert_eq!(phone.dial(&asked(&silent, "").replace("3000", "300")), Err("silent".into()));
    let nowhere = format!(r#"{{"id":"{}"}}"#, SecretKey::from_bytes(&[7; 32]).public());
    assert_eq!(phone.dial(&asked(&nowhere, "")), Err("nowhere".into()));
    for wrong in ["", "{}", r#"{"way":{},"channel":1}"#] {
        assert_eq!(phone.dial(wrong), Err("other".into()));
    }
}

#[test]
fn where_a_computer_is_found_may_be_learnt_while_it_is_looked_for() {
    let (host, phone) = (computer(9), Phone::new());
    let nowhere = r#""at":["192.0.2.1:47762"]"#;
    let (before, rest) = host.way.split_once(r#""at":["#).unwrap();
    let wrong = format!("{before}{nowhere}{}", rest.split_once(']').unwrap().1);
    let (link, way) = (phone.0 as usize, host.way.clone());
    let learns = std::thread::spawn(move || {
        sleep(SECOND / 2);
        unsafe { moonship_link_learn(link as *const Link, way.as_ptr(), way.len()) };
    });
    let begun = std::time::Instant::now();
    let channel = phone.dial(&asked(&wrong, "")).unwrap();
    let took = begun.elapsed();
    assert!(took > SECOND / 2 && took < SECOND * 2, "{took:?}");
    learns.join().unwrap();
    assert_eq!(read(channel, 1), [1]);
    unsafe { moonship_link_free(channel) };
}

/// What the calls that call back say, in their order.
enum Said {
    Dialled(Option<usize>, String),
    Received(Vec<u8>, bool),
    Sent(bool),
}

fn context(tell: &Sender<Said>) -> *mut c_void {
    Box::into_raw(Box::new(tell.clone())).cast()
}

fn tell(context: *mut c_void, said: Said) {
    // Called twice this would be freed twice.
    let _ = unsafe { Box::from_raw(context.cast::<Sender<Said>>()) }.send(said);
}

extern "C" fn dialled(context: *mut c_void, channel: *mut Channel, why: *const u8, count: usize) {
    let why = String::from_utf8_lossy(unsafe { given(why, count) }).into_owned();
    tell(context, Said::Dialled((!channel.is_null()).then_some(channel as usize), why));
}

extern "C" fn received(context: *mut c_void, bytes: *const u8, count: usize, broken: bool) {
    tell(context, Said::Received(unsafe { given(bytes, count) }.to_vec(), broken));
}

extern "C" fn sent(context: *mut c_void, broken: bool) {
    tell(context, Said::Sent(broken));
}

fn next(told: &Receiver<Said>) -> Said {
    told.recv_timeout(SECOND * 5).expect("it did not call back")
}

#[test]
fn the_calls_that_call_back_do_so_once_and_also_where_the_stream_is_ended() {
    let (host, phone) = (computer(3), Phone::new());
    let (tells, told) = channel();
    let asked = asked(&host.way, r#","pack":true"#);
    unsafe { moonship_link_dial(phone.0, asked.as_ptr(), asked.len(), std::ptr::null(), 0, context(&tells), dialled) };
    let Said::Dialled(Some(channel), _) = next(&told) else { panic!("there is no stream") };
    let channel = channel as *mut Channel;
    unsafe { moonship_link_receive(channel, 1 << 16, context(&tells), received) };
    let Said::Received(first, false) = next(&told) else { panic!("it said nothing") };
    assert_eq!(first, [1]);
    // Many at once stay in their order.
    let words: Vec<_> = (0..200).map(|n| format!("{n} ")).collect();
    for word in &words {
        unsafe { moonship_link_send(channel, word.as_ptr(), word.len(), context(&tells), sent) };
    }
    for _ in &words {
        let Said::Sent(false) = next(&told) else { panic!("it was not sent") };
    }
    assert_eq!(String::from_utf8(read(channel, words.concat().len())).unwrap(), words.concat());
    // One that waits hears that it was ended here, and it may be freed at once.
    unsafe { moonship_link_receive(channel, 9, context(&tells), received) };
    sleep(SECOND / 10);
    unsafe { moonship_link_free(channel) };
    let Said::Received(nothing, true) = next(&told) else { panic!("it goes on waiting") };
    assert!(nothing.is_empty());

    host.echo.0.store(false, Ordering::Relaxed);
    let other = computer(4);
    other.echo.0.store(false, Ordering::Relaxed);
    let asked = self::asked(&other.way, "");
    unsafe { moonship_link_dial(phone.0, asked.as_ptr(), asked.len(), std::ptr::null(), 0, context(&tells), dialled) };
    let Said::Dialled(None, why) = next(&told) else { panic!("it was let in") };
    assert_eq!(why, "refused");
    assert!(told.recv_timeout(SECOND / 5).is_err(), "something called back twice");
}

#[test]
fn a_phone_that_comes_back_goes_on_with_what_was_open() {
    let (host, phone) = (computer(5), Phone::new());
    let channel = phone.dial(&asked(&host.way, "")).unwrap();
    assert_eq!(read(channel, 1), [1]);
    for was_away in [false, true, true] {
        unsafe { moonship_link_changed(phone.0, was_away) };
        assert!(unsafe { moonship_link_write(channel, b"on".as_ptr(), 2) });
        assert_eq!(read(channel, 2), b"on");
    }
    // The next one is asked for while nothing was heard yet since the last.
    unsafe { moonship_link_changed(phone.0, true) };
    let next = phone.dial(&asked(&host.way, "")).unwrap();
    assert_eq!(read(next, 1), [1]);
    assert!(unsafe { moonship_link_write(channel, b"on".as_ptr(), 2) });
    assert_eq!(read(channel, 2), b"on");
    unsafe {
        moonship_link_free(channel);
        moonship_link_free(next);
    }
}

#[test]
fn an_app_that_closes_its_link_ends_what_still_waits() {
    let host = computer(6);
    let phone = Phone::new();
    let channel = phone.dial(&asked(&host.way, "")).unwrap() as usize;
    assert_eq!(read(channel as *const Channel, 1), [1]);
    let waits = std::thread::spawn(move || unsafe { moonship_link_read(channel as *const Channel, [0; 9].as_mut_ptr(), 9) });
    sleep(SECOND / 10);
    unsafe { moonship_link_end(channel as *const Channel) };
    assert_eq!(waits.join().unwrap(), -1);
    unsafe { moonship_link_free(channel as *mut Channel) };
    drop(phone);
}

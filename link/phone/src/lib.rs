//! What the apps of the phones call. Every function can be called from any
//! thread. Those that take long have two forms: one that calls back once,
//! on a thread of this library, and one that waits.
//!
//! What stands is freed by whoever got it, once: a link by
//! `moonship_link_close`, a stream by `moonship_link_free`. A stream may be
//! freed while something waits on it: that ends at once, and says so.

use moonship_link::road::{Pack, Road, Settings, Why};
use moonship_link::stream::{Giver, Taker};
use moonship_link::tokio::runtime::{Builder, Handle, Runtime};
use moonship_link::tokio::select;
use moonship_link::tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use moonship_link::tokio::sync::{Mutex, oneshot, watch};
use moonship_link::way::Way;
use moonship_link::{SecretKey, serde_json};
use serde_json::Value;
use std::ffi::c_void;
use std::sync::Arc;
use std::time::Duration;

/// The one endpoint of the app, and the threads it runs on.
#[derive(Debug)]
pub struct Link {
    threads: Option<Runtime>,
    road: Road,
}

/// One stream. Reading and writing do not wait for each other.
#[derive(Debug)]
pub struct Channel {
    threads: Handle,
    taker: Arc<Mutex<Taker>>,
    /// What is still to be sent, in its order.
    out: UnboundedSender<Out>,
    over: watch::Sender<bool>,
}

enum Out {
    /// Whoever sends it is told whether it was broken off.
    Bytes(Vec<u8>, Once<bool, Box<dyn FnOnce(bool) + Send>>),
    Finish,
}

/// Calls back once, whatever comes: with what it was given for the case that
/// everything here ends before.
struct Once<T, F: FnOnce(T)>(Option<(F, T)>);

impl<T, F: FnOnce(T)> Once<T, F> {
    fn new(or: T, call: F) -> Self {
        Self(Some((call, or)))
    }

    fn call(mut self, with: T) {
        if let Some((call, _)) = self.0.take() {
            call(with);
        }
    }
}

impl<T, F: FnOnce(T)> Drop for Once<T, F> {
    fn drop(&mut self) {
        if let Some((call, or)) = self.0.take() {
            call(or);
        }
    }
}

/// What a call hands back to whoever made it.
#[derive(Clone, Copy)]
struct Context(*mut c_void);

// Whoever calls says that it may be handed to another thread, as for every
// call that calls back.
unsafe impl Send for Context {}

impl Context {
    /// By a method, so that a closure takes the whole of it.
    fn get(self) -> *mut c_void {
        self.0
    }
}

/// What a call was given: nothing where it was nothing.
///
/// # Safety
/// `bytes` has `count` bytes, or is null.
unsafe fn given<'a>(bytes: *const u8, count: usize) -> &'a [u8] {
    if bytes.is_null() || count == 0 { &[] } else { unsafe { std::slice::from_raw_parts(bytes, count) } }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Makes a key of 32 bytes that nobody else has.
///
/// # Safety
/// `secret` has room for 32 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn moonship_link_key(secret: *mut u8) {
    let made = SecretKey::generate().to_bytes();
    unsafe { secret.copy_from_nonoverlapping(made.as_ptr(), made.len()) };
}

/// What others know this key by, as 64 hexadecimal digits.
///
/// # Safety
/// `secret` has 32 bytes, `id` room for 64.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn moonship_link_id(secret: *const u8, id: *mut u8) {
    let mut bytes = [0; 32];
    unsafe { bytes.as_mut_ptr().copy_from_nonoverlapping(secret, bytes.len()) };
    let made = hex(SecretKey::from_bytes(&bytes).public().as_bytes());
    unsafe { id.copy_from_nonoverlapping(made.as_ptr(), made.len()) };
}

/// Begins the endpoint of this app. An app has one at a time, and closes it
/// before it begins another. Null where the system gives it none.
///
/// # Safety
/// `secret` has 32 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn moonship_link_open(secret: *const u8) -> *mut Link {
    let mut bytes = [0; 32];
    unsafe { bytes.as_mut_ptr().copy_from_nonoverlapping(secret, bytes.len()) };
    let settings = Settings {
        secret: SecretKey::from_bytes(&bytes),
        // Nobody looks for a phone: any port will do, no router is asked, and
        // a relay is where a computer says it has one.
        port: 0,
        relay: None,
        mapper: false,
        alone: false,
    };
    let Ok(threads) = Builder::new_multi_thread().worker_threads(2).thread_name("Moonship link").enable_all().build() else {
        return std::ptr::null_mut();
    };
    match threads.block_on(Road::begin(settings, None)) {
        Ok(road) => Box::into_raw(Box::new(Link { threads: Some(threads), road })),
        Err(_) => {
            threads.shutdown_background();
            std::ptr::null_mut()
        }
    }
}

/// Ends it, and everything that ran over it. It says so to the computers, for
/// which it waits a moment.
///
/// # Safety
/// `link` came from `moonship_link_open` and is not used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn moonship_link_close(link: *mut Link) {
    let mut link = unsafe { Box::from_raw(link) };
    if let Some(threads) = link.threads.take() {
        threads.block_on(link.road.close());
        threads.shutdown_background();
    }
}

/// The network of the phone changed, or its app is in front again: what was
/// known of the ways says nothing any more.
///
/// # Safety
/// `link` stands.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn moonship_link_changed(link: *const Link, was_away: bool) {
    let link = unsafe { &*link };
    let Some(threads) = &link.threads else { return };
    if was_away {
        link.road.woken();
    }
    let road = link.road.clone();
    threads.spawn(async move { road.moved().await });
}

/// A computer may be found here as well, as a way says it: `{"id": …, "at": […]}`.
/// Whatever looks for it already hears of it at once.
///
/// # Safety
/// `link` stands; `way` has `count` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn moonship_link_learn(link: *const Link, way: *const u8, count: usize) {
    let said = serde_json::from_slice::<Value>(unsafe { given(way, count) });
    if let Some(way) = said.ok().as_ref().and_then(Way::read) {
        unsafe { &*link }.road.learns(&way);
    }
}

/// Which computers are connected, and by which way: a list as JSON. It gives
/// how long that is, and writes it where there is room for all of it.
///
/// # Safety
/// `link` stands; `into` has room for `room` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn moonship_link_connected(link: *const Link, into: *mut u8, room: usize) -> usize {
    let text = unsafe { &*link }.road.connected().to_string();
    if text.len() <= room {
        unsafe { into.copy_from_nonoverlapping(text.as_ptr(), text.len()) };
    }
    text.len()
}

/// Reads what is asked: `{"way": …, "channel": 1, "pack": true, "within": 3000,
/// "answers": 5000, "quiet": false}`, times in milliseconds. Without `pack` how
/// far the computer is says whether it packs. An app that is out of sight and
/// only listens asks for a `quiet` one, by which the phone can sleep.
async fn dial(road: Road, asked: Vec<u8>, opening: Vec<u8>) -> Result<Box<Channel>, Why> {
    let wrong = || Why::Other("this was not asked as it has to be".into());
    let asked: Value = serde_json::from_slice(&asked).map_err(|_| wrong())?;
    let way = asked.get("way").and_then(Way::read).ok_or_else(wrong)?;
    let number = |key: &str| asked.get(key).and_then(Value::as_u64);
    let channel = number("channel").and_then(|channel| channel.try_into().ok()).ok_or_else(wrong)?;
    let pack = match asked.get("pack").and_then(Value::as_bool) {
        Some(true) => Pack::Always,
        Some(false) => Pack::Never,
        None => Pack::Far,
    };
    let time = |key: &str, or: u64| Duration::from_millis(number(key).unwrap_or(or).min(60_000));
    let road = if asked.get("quiet").and_then(Value::as_bool) == Some(true) { road.quietly() } else { road };
    let stream = road.open(&way, channel, &opening, pack, time("within", 3000), time("answers", 5000)).await?;
    let (giver, taker, line) = stream.apart();
    let (out, queue) = unbounded_channel();
    let over = watch::Sender::new(false);
    let ends = over.subscribe();
    let threads = Handle::current();
    threads.spawn(async move {
        send_all(giver, queue, ends).await;
        // The connection stays as long as anything of the stream does.
        drop(line);
    });
    Ok(Box::new(Channel { threads, taker: Arc::new(Mutex::new(taker)), out, over }))
}

/// Sends in its order whatever is to be sent, until the stream is freed.
async fn send_all(mut giver: Giver, mut queue: UnboundedReceiver<Out>, mut over: watch::Receiver<bool>) {
    while let Some(next) = queue.recv().await {
        match next {
            Out::Finish => giver.finish(),
            Out::Bytes(bytes, told) => told.call(select! {
                biased;
                _ = over.wait_for(|over| *over) => {
                    giver.end();
                    true
                }
                sent = giver.give(&bytes) => sent.is_err(),
            }),
        }
    }
}

/// Reads at least one byte: none where the other side has ended, and an error
/// where it broke off or was ended here.
async fn receive(taker: Arc<Mutex<Taker>>, most: usize, mut over: watch::Receiver<bool>) -> Result<Vec<u8>, ()> {
    let takes = async {
        let mut into = vec![0; most.clamp(1, 1 << 20)];
        let count = taker.lock().await.take(&mut into).await.map_err(|_| ())?;
        into.truncate(count);
        Ok(into)
    };
    select! {
        biased;
        _ = over.wait_for(|over| *over) => Err(()),
        taken = takes => taken,
    }
}

type Dialled = extern "C" fn(context: *mut c_void, channel: *mut Channel, why: *const u8, count: usize);

/// Opens a stream to a computer. It calls back once: with the stream, or null
/// and why there is none: `refused`, `silent`, `nowhere` or `other`.
///
/// # Safety
/// `link` stands; `asked` and `opening` have the bytes that are said.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn moonship_link_dial(
    link: *const Link,
    asked: *const u8,
    asked_count: usize,
    opening: *const u8,
    opening_count: usize,
    context: *mut c_void,
    done: Dialled,
) {
    let (link, context) = (unsafe { &*link }, Context(context));
    let (asked, opening) = unsafe { (given(asked, asked_count).to_vec(), given(opening, opening_count).to_vec()) };
    let Some(threads) = &link.threads else { return done(context.get(), std::ptr::null_mut(), b"other".as_ptr(), 5) };
    let road = link.road.clone();
    let told = Once::new(Err(Why::Silent), move |dialled: Result<Box<Channel>, Why>| match dialled {
        Ok(channel) => done(context.get(), Box::into_raw(channel), std::ptr::null(), 0),
        Err(why) => done(context.get(), std::ptr::null_mut(), why.word().as_ptr(), why.word().len()),
    });
    threads.spawn(async move { told.call(dial(road, asked, opening).await) });
}

/// The same, and waits for it. `why` has room for 16 bytes, and gets a word
/// with a zero behind it.
///
/// # Safety
/// As `moonship_link_dial`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn moonship_link_dial_now(
    link: *const Link,
    asked: *const u8,
    asked_count: usize,
    opening: *const u8,
    opening_count: usize,
    why: *mut u8,
) -> *mut Channel {
    let link = unsafe { &*link };
    let (asked, opening) = unsafe { (given(asked, asked_count).to_vec(), given(opening, opening_count).to_vec()) };
    let Some(threads) = &link.threads else { return std::ptr::null_mut() };
    match threads.block_on(dial(link.road.clone(), asked, opening)) {
        Ok(channel) => Box::into_raw(channel),
        Err(said) => {
            let word = said.word();
            unsafe {
                why.copy_from_nonoverlapping(word.as_ptr(), word.len());
                why.add(word.len()).write(0);
            }
            std::ptr::null_mut()
        }
    }
}

type Received = extern "C" fn(context: *mut c_void, bytes: *const u8, count: usize, broken: bool);
type Sent = extern "C" fn(context: *mut c_void, broken: bool);

/// Reads some of what the computer sends, and calls back once: with at least
/// one byte, with none where it has ended, or with `broken`.
///
/// # Safety
/// `channel` stands.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn moonship_link_receive(channel: *const Channel, most: usize, context: *mut c_void, done: Received) {
    let (channel, context) = (unsafe { &*channel }, Context(context));
    let (taker, over) = (channel.taker.clone(), channel.over.subscribe());
    let told = Once::new(Err(()), move |taken: Result<Vec<u8>, ()>| match taken {
        Ok(bytes) => done(context.get(), bytes.as_ptr(), bytes.len(), false),
        Err(()) => done(context.get(), std::ptr::null(), 0, true),
    });
    channel.threads.spawn(async move { told.call(receive(taker, most, over).await) });
}

/// The same, and waits for it: how many bytes there are, or -1.
///
/// # Safety
/// `channel` stands; `into` has room for `room` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn moonship_link_read(channel: *const Channel, into: *mut u8, room: usize) -> isize {
    let channel = unsafe { &*channel };
    match channel.threads.block_on(receive(channel.taker.clone(), room, channel.over.subscribe())) {
        Ok(bytes) => {
            unsafe { into.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len()) };
            bytes.len() as isize
        }
        Err(()) => -1,
    }
}

/// Sends all of it, in the order of the calls, and calls back once the
/// stream has taken it.
///
/// # Safety
/// `channel` stands; `bytes` has `count` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn moonship_link_send(
    channel: *const Channel,
    bytes: *const u8,
    count: usize,
    context: *mut c_void,
    done: Sent,
) {
    let (channel, context) = (unsafe { &*channel }, Context(context));
    let told = move |broken| done(context.get(), broken);
    let bytes = unsafe { given(bytes, count) }.to_vec();
    // Where nobody takes it any more it is dropped, which calls back, too.
    let _ = channel.out.send(Out::Bytes(bytes, Once::new(true, Box::new(told))));
}

/// The same, and waits for it.
///
/// # Safety
/// `channel` stands; `bytes` has `count` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn moonship_link_write(channel: *const Channel, bytes: *const u8, count: usize) -> bool {
    let channel = unsafe { &*channel };
    let (tell, told) = oneshot::channel();
    let bytes = unsafe { given(bytes, count) }.to_vec();
    let tell = move |broken| {
        let _ = tell.send(broken);
    };
    let _ = channel.out.send(Out::Bytes(bytes, Once::new(true, Box::new(tell))));
    told.blocking_recv() == Ok(false)
}

/// Says that nothing more comes from here. What was sent arrives, and what
/// the computer still sends can be read.
///
/// # Safety
/// `channel` stands.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn moonship_link_finish(channel: *const Channel) {
    let _ = unsafe { &*channel }.out.send(Out::Finish);
}

/// Ends it both ways: whatever waits on it says so at once. It still has to
/// be freed, which is what tells the computer.
///
/// # Safety
/// `channel` stands.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn moonship_link_end(channel: *const Channel) {
    unsafe { &*channel }.over.send_replace(true);
}

/// Ends it, where it has not ended, and frees it.
///
/// # Safety
/// `channel` came from a dial and is not used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn moonship_link_free(channel: *mut Channel) {
    unsafe { moonship_link_end(channel) };
    drop(unsafe { Box::from_raw(channel) });
}

#[cfg(test)]
mod tests;

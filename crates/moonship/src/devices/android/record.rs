//! An emulator's screen as its own system encodes it, for whoever looks from
//! somewhere else where this computer has nothing to encode with. That is
//! any Linux: a Mac's own encoder does it (`simulator/Host.m`). Android's
//! `screenrecord` writes H.264 as it goes, three minutes at the most, and is
//! then begun again.
use super::super::keep::Event;
use super::super::wire::Encoded;
use super::emulator::Shape;
use crate::chat::js::now_ms;
use crate::sys;
use std::io::Read;
use std::os::fd::{AsRawFd, RawFd};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long nothing may follow for a picture to be whole. It comes in parts,
/// with pauses between them that are the longer the more its computer has to
/// do: of the largest pictures one in fifty has one of four to eight
/// milliseconds. The next picture says it at once.
const PAUSE: Duration = Duration::from_millis(9);
/// As long as it becomes where that was too short.
const LONG_PAUSE: Duration = Duration::from_millis(30);

pub struct Recorder {
    running: Arc<Mutex<Option<Child>>>,
    ended: Arc<AtomicBool>,
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.ended.store(true, Ordering::Relaxed);
        if let Some(mut child) = self.running.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// How large it goes out: no longer than `edge`, even as every encoder of an
/// emulator wants it, and of the shape of the screen: `screenrecord` leaves
/// black what is over.
pub fn size(shape: Shape, edge: u32) -> (u32, u32) {
    let (long, short) = (shape.width.max(shape.height).max(1), shape.width.min(shape.height).max(1));
    let most = (edge.min(long) / 2).max(8);
    // By half so many pixels: how wide, and how many of them stay black.
    let wide = |half: u32| {
        let exact = f64::from(half) * f64::from(short) / f64::from(long);
        // What is too narrow leaves some of the length black.
        let black = if exact.round() >= exact { exact.round() - exact } else { (exact - exact.round()) * f64::from(long) / f64::from(short) };
        (half, exact.round() as u32, black)
    };
    let all = || (most - most / 16..=most).rev().map(wide);
    let (long, short, _) = all().find(|one| one.2 < 0.1).or_else(|| all().min_by(|a, b| a.2.total_cmp(&b.2))).unwrap_or((most, most, 0.));
    let (long, short) = (long * 2, short.max(8) * 2);
    if shape.width > shape.height { (long, short) } else { (short, long) }
}

impl Recorder {
    /// Pictures of `watch` until it is let go. `number` is that of the last
    /// one before it, so that each goes on from the one before.
    pub fn new(adb: PathBuf, serial: String, watch: u32, size: (u32, u32), bits: u32, number: u64, events: Sender<Event>) -> std::io::Result<Self> {
        let recorder = Self { running: Arc::default(), ended: Arc::default() };
        let (running, ended) = (recorder.running.clone(), recorder.ended.clone());
        std::thread::Builder::new().name("emulator-records".into()).spawn(move || {
            let mut number = number;
            let mut short = 0;
            let mut pause = PAUSE;
            while !ended.load(Ordering::Relaxed) && short < 5 {
                let began = Instant::now();
                let line = format!("screenrecord --output-format=h264 --size {}x{} --bit-rate {bits} -", size.0, size.1);
                let Ok(mut child) = Command::new(&adb).args(["-s", &serial, "exec-out", &line]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else { break };
                let mut from = child.stdout.take().unwrap();
                *running.lock().unwrap() = Some(child);
                if ended.load(Ordering::Relaxed) {
                    break;
                }
                let mut parts = Parts::default();
                let mut read = vec![0; 1 << 17];
                let mut cut = false;
                loop {
                    let whole = parts.holds() && !comes(from.as_raw_fd(), pause);
                    let pictures = if whole {
                        parts.end()
                    } else {
                        let Ok(n @ 1..) = from.read(&mut read) else { break };
                        if parts.was_cut(&read[..n]) {
                            cut = true;
                            break;
                        }
                        parts.more(&read[..n])
                    };
                    for (setup, units) in pictures {
                        number += 1;
                        let picture = Encoded { number, micros: (now_ms() * 1000.) as u64, setup, units };
                        if events.send(Event::Picture(watch, picture.pack())).is_err() {
                            return;
                        }
                    }
                }
                if let Some(mut child) = running.lock().unwrap().take() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                // Half a picture stays on every screen, and in all that come
                // after it, until there is one that needs none before it.
                if cut && pause < LONG_PAUSE {
                    pause = (pause * 2).min(LONG_PAUSE);
                    continue;
                }
                // One that ends at once each time cannot do it.
                short = if began.elapsed() < Duration::from_secs(2) { short + 1 } else { 0 };
                std::thread::sleep(Duration::from_millis(60 * short));
            }
            if !ended.load(Ordering::Relaxed) {
                let _ = events.send(Event::Blind(watch));
            }
        })?;
        Ok(recorder)
    }
}

fn comes(fd: RawFd, within: Duration) -> bool {
    let mut all = [sys::PollFd { fd, events: sys::POLLIN, revents: 0 }];
    sys::poll(&mut all, within).is_ok_and(|n| n > 0)
}

/// Finds the pictures in what comes: each unit begins with two noughts and a
/// one, and is given on with its length before it instead. A picture is one
/// unit here.
#[derive(Default)]
struct Parts {
    rest: Vec<u8>,
    setup: Vec<Vec<u8>>,
}

/// What a decoder needs first, and the picture's units.
type Picture = (Vec<Vec<u8>>, Vec<u8>);

impl Parts {
    fn more(&mut self, bytes: &[u8]) -> Vec<Picture> {
        self.rest.extend(bytes);
        let mut out = Vec::new();
        let starts = starts(&self.rest);
        for pair in starts.windows(2) {
            let unit = trimmed(&self.rest[pair[0] + 3..pair[1]]).to_vec();
            self.unit(unit, &mut out);
        }
        // The last one may go on.
        if let Some(&last) = starts.last() {
            self.rest.drain(..last);
        }
        out
    }

    /// Whether these go on with a picture that was given on as whole.
    fn was_cut(&self, bytes: &[u8]) -> bool {
        let begins = |with: &[u8]| with.iter().zip(bytes).all(|(a, b)| a == b);
        self.rest.is_empty() && !begins(&[0, 0, 1]) && !begins(&[0, 0, 0, 1])
    }

    fn holds(&self) -> bool {
        self.rest.len() > 4 && self.rest.starts_with(&[0, 0, 1])
    }

    /// It does not.
    fn end(&mut self) -> Vec<Picture> {
        let mut out = Vec::new();
        let unit = std::mem::take(&mut self.rest).split_off(3);
        self.unit(unit, &mut out);
        out
    }

    fn unit(&mut self, unit: Vec<u8>, out: &mut Vec<Picture>) {
        match unit.first().map(|head| head & 0x1f) {
            Some(7) => self.setup = vec![unit],
            Some(8) => self.setup.push(unit),
            Some(1..=5) => {
                let mut units = (unit.len() as u32).to_be_bytes().to_vec();
                let whole = unit[0] & 0x1f == 5;
                units.extend(unit);
                out.push((if whole { self.setup.clone() } else { Vec::new() }, units));
            }
            _ => {}
        }
    }
}

/// Where `0 0 1` lies.
fn starts(bytes: &[u8]) -> Vec<usize> {
    let mut all = Vec::new();
    let mut at = 0;
    while let Some(next) = bytes[at..].windows(3).position(|three| three == [0, 0, 1]) {
        all.push(at + next);
        at += next + 3;
    }
    all
}

/// Without the nought that belongs to the start of the next one.
fn trimmed(unit: &[u8]) -> &[u8] {
    &unit[..unit.len() - unit.iter().rev().take_while(|&&byte| byte == 0).count()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_found_however_they_come_and_the_first_has_what_a_decoder_needs() {
        let mut whole = Vec::new();
        for unit in [&[0x67, 1, 2][..], &[0x68, 3], &[0x65, 4, 0, 0, 3, 5], &[0x41, 6], &[0x41, 7, 8]] {
            whole.extend([0, 0, 0, 1]);
            whole.extend(unit);
        }
        let all = [(vec![vec![0x67, 1, 2], vec![0x68, 3]], vec![0, 0, 0, 6, 0x65, 4, 0, 0, 3, 5]), (vec![], vec![0, 0, 0, 2, 0x41, 6]), (vec![], vec![0, 0, 0, 3, 0x41, 7, 8])];
        let mut parts = Parts::default();
        assert_eq!(parts.more(&whole), all[..2], "in one piece");
        assert!(parts.holds());
        assert!(!parts.was_cut(&[9, 9]), "it still holds one");
        assert_eq!((parts.end(), parts.holds()), (all[2..].to_vec(), false));
        assert!(parts.was_cut(&[9, 9]) && parts.was_cut(&[0, 0, 2]), "more of what was given on");
        assert!([&[0][..], &[0, 0, 1], &[0, 0, 0, 1, 0x41], &whole].iter().all(|next| !parts.was_cut(next)), "the next one");
        // Cut anywhere, also within what begins a unit.
        for cut in 1..whole.len() {
            let mut parts = Parts::default();
            let mut found = parts.more(&whole[..cut]);
            found.extend(parts.more(&whole[cut..]));
            found.extend(parts.end());
            assert_eq!(found, all, "cut at {cut}");
        }
    }

    #[test]
    fn a_large_screen_goes_out_smaller_and_without_black_lines() {
        assert_eq!(size(Shape { width: 2400, height: 1080, quarter: 1 }, 4000), (2400, 1080));
        assert_eq!(size(Shape { width: 1080, height: 2400, quarter: 0 }, 1290), (576, 1280));
        // Every screen that is made, at every size that a window or a phone
        // asks for.
        for (width, height) in [(1080, 2424), (1080, 2400), (1280, 2856), (1344, 2992), (1440, 3120), (2076, 2152), (1080, 2364), (2560, 1600), (1920, 1080), (1080, 1920), (720, 1600), (454, 454), (2208, 1840), (1768, 2208)] {
            for edge in 300..2600 {
                let (wide, high) = size(Shape { width, height, quarter: 0 }, edge);
                assert!(wide % 2 == 0 && high % 2 == 0 && wide.max(high) <= edge, "{width}x{height} at {edge}: {wide}x{high}");
                assert!(f64::from(wide.max(high)) >= f64::from(edge.min(width.max(height))) * 0.93 - 2., "{width}x{height} at {edge}: {wide}x{high} is small");
                // As `screenrecord` lays it in: less than one pixel at each side.
                let shape = f64::from(height) / f64::from(width);
                let black = if f64::from(high) > (f64::from(wide) * shape).floor() { f64::from(high) - (f64::from(wide) * shape).floor() } else { f64::from(wide) - (f64::from(high) / shape).floor() };
                assert!(black <= 1., "{width}x{height} at {edge}: {wide}x{high} has {black} black");
            }
        }
    }
}

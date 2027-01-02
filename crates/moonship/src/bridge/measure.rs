//! Timings use the actual control and PTY paths. An acknowledgement
//! that input was accepted is not a keystroke echo.
use super::Destination;
use crate::sys::Waits as _;
use crate::{
    cli,
    wire::{self, Reply, Request},
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::{
    io,
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};

fn stream(target: &Destination) -> io::Result<UnixStream> {
    let s = target.stream()?;
    s.reads_within(Some(Duration::from_secs(15)))?;
    s.writes_within(Some(Duration::from_secs(15)))?;
    Ok(s)
}
fn reply(s: &mut UnixStream) -> io::Result<Reply> {
    let data = wire::receive(s, wire::MAX_FRAME)?;
    match Reply::decode(&data) {
        Some(Reply::Failed { reason }) => Err(io::Error::other(reason)),
        Some(r) => Ok(r),
        None => Err(io::Error::other("invalid benchmark reply")),
    }
}

struct Probe<'a> {
    dest: &'a Destination,
    id: u32,
    sender: UnixStream,
    viewer: UnixStream,
}
impl Drop for Probe<'_> {
    fn drop(&mut self) {
        // The destination is pinned to the same Keeper even if the
        // connection was lost and another machine took its place.
        if let Ok(mut s) = stream(self.dest) {
            let _ = wire::send(
                &mut s,
                &Request::Close {
                    id: self.id,
                    helpers: false,
                }
                .encode(),
            )
            .and_then(|()| reply(&mut s));
        }
    }
}

impl<'a> Probe<'a> {
    fn start(dest: &'a Destination, program: &str) -> io::Result<Self> {
        let mut sender = stream(dest)?;
        let viewer = stream(dest)?;
        cli::for_output(&viewer);
        let script = format!("stty raw -echo min 0 time 120 && printf ready && {program}");
        let open = Request::Open {
            argv: vec!["/bin/sh".into(), "-c".into(), script],
            cwd: String::new(),
            env: vec![],
        };
        wire::send(&mut sender, &open.encode())?;
        let Reply::Opened { id } = reply(&mut sender)? else {
            return Err(io::Error::other("cannot start probe"));
        };
        let mut p = Self {
            dest,
            id,
            sender,
            viewer,
        };
        let read = Request::Read { id, history: false }.encode();
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            wire::send(&mut p.sender, &read)?;
            if let Reply::Screen { rows } = reply(&mut p.sender)?
                && rows.iter().any(|line| line.contains("ready"))
            {
                break;
            }
            if Instant::now() > until {
                return Err(io::Error::other("PTY did not become ready"));
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        wire::send(&mut p.viewer, &Request::Watch { id }.encode())?;
        if !matches!(reply(&mut p.viewer)?, Reply::Watching) {
            return Err(io::Error::other("watch unavailable"));
        }
        Ok(p)
    }
    fn send(&mut self, byte: u8) -> io::Result<()> {
        wire::send(
            &mut self.sender,
            &Request::Write {
                id: self.id,
                bytes: vec![byte],
            }
            .encode(),
        )?;
        if !matches!(reply(&mut self.sender)?, Reply::Done) {
            return Err(io::Error::other("write failed"));
        }
        Ok(())
    }
    fn sample(&mut self, n: usize) -> io::Result<Duration> {
        let key = b'a' + (n % 26) as u8;
        let start = Instant::now();
        self.send(key)?;
        let echoed = reply(&mut self.viewer)?;
        let elapsed = start.elapsed();
        if !matches!(echoed,Reply::Output{bytes} if bytes==[key]) {
            return Err(io::Error::other("unexpected PTY echo"));
        }
        Ok(elapsed)
    }
    fn load(&mut self, started: &AtomicBool) -> io::Result<Duration> {
        let start = Instant::now();
        self.send(b'\n')?;
        let mut total = 0;
        loop {
            let block = wire::receive(&mut self.viewer, wire::MAX_FRAME)?;
            if let Some(bytes) = Reply::output(&block) {
                total += bytes.len();
                started.store(true, Ordering::Release);
            } else if matches!(Reply::decode(&block), Some(Reply::Done)) {
                break;
            }
        }
        if total != 16 << 20 {
            return Err(io::Error::other(format!("received {total} bytes instead of 16 MiB")));
        }
        Ok(start.elapsed())
    }
}

fn report(label: &str, mut samples: Vec<Duration>) {
    samples.sort_unstable();
    let count = samples.len();
    if count == 0 {
        return;
    }
    let p = |n: usize| samples[(n * count).div_ceil(100) - 1].as_secs_f64() * 1000.;
    println!(
        "{label}  {count} samples  p50 {:.3} ms  p95 {:.3} ms  p99 {:.3} ms",
        p(50),
        p(95),
        p(99)
    );
}

pub fn bench(target: &Destination, count: usize) -> io::Result<()> {
    let mut echo = Probe::start(target, "exec cat")?;
    echo.sample(0)?;
    let mut samples = Vec::with_capacity(count);
    for n in 0..count {
        samples.push(echo.sample(n)?);
    }
    report("PTY echo", samples);
    // Start the second PTY after sampling. On a long route the first
    // loop alone can take longer than an idle Terminal's read timeout.
    let mut bulk = Probe::start(target, "read go && exec dd if=/dev/zero bs=65536 count=256 2>/dev/null")?;
    let ready = AtomicBool::new(false);
    let mut samples = Vec::with_capacity(count);
    let elapsed = std::thread::scope(|scope| -> io::Result<Duration> {
        let load = scope.spawn(|| bulk.load(&ready));
        while !ready.load(Ordering::Acquire) && !load.is_finished() {
            std::thread::sleep(Duration::from_micros(50));
        }
        while samples.len() < count && !load.is_finished() {
            samples.push(echo.sample(samples.len())?);
        }
        load.join().map_err(|_| io::Error::other("load reader stopped"))?
    })?;
    report("PTY echo, busy", samples);
    println!("16 MiB PTY output  {:.2} MiB/s", 16. / elapsed.as_secs_f64());
    Ok(())
}

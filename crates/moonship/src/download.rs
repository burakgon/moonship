//! Whole files from the Internet, brought by the system's curl: a newer
//! Moonship, the one for another computer, a model to hear with. A download
//! ends because nothing comes any more, never because it takes long, and
//! what came waits for the next try, which goes on from there.

use std::{
    fmt,
    fs::{self, File},
    io::{self, Read},
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

/// How long nothing may come.
pub const QUIET: Duration = Duration::from_secs(60);
/// Fewer bytes than this in a second are nothing.
const LEAST: u64 = 1024;

/// A file, and where it is.
pub struct Wanted<'a> {
    pub url: &'a str,
    /// What curl may fetch it by.
    pub protocols: &'a str,
    /// How long it is, or, where nobody said, may be.
    pub size: u64,
    /// `QUIET`, but in tests.
    pub quiet: Duration,
}

/// Why there is no file.
#[derive(Debug, PartialEq, Eq)]
pub enum Ended {
    Stopped,
    /// Nothing came any more. What did is kept.
    Broken(String),
    /// It is not to be had there, or what came is another one.
    Refused(String),
}

impl fmt::Display for Ended {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Ended::Stopped => "it was stopped",
            Ended::Broken(why) | Ended::Refused(why) => why,
        })
    }
}

impl Wanted<'_> {
    /// Brings the file to `part`, and goes on with what an earlier try left
    /// there. That is thrown away only where the file turns out to be
    /// another one: `right` tells why. `far` is called as it comes.
    pub fn fetch(&self, part: &Path, right: impl Fn(&Path) -> Result<(), String>, stop: &AtomicBool, far: impl Fn()) -> Result<(), Ended> {
        let had = || part.metadata().map_or(0, |meta| meta.len());
        // How much was there when something worth it came last.
        let (mut mark, mut since) = (had(), Instant::now());
        let mut turn = || {
            far();
            let now = had();
            if now < mark || now >= mark + LEAST * self.quiet.as_secs().max(1) {
                (mark, since) = (now, Instant::now());
            }
            if stop.load(Ordering::Relaxed) {
                return Err(Ended::Stopped);
            }
            if now > self.size {
                return Err(Ended::Refused("it is longer than it should be".into()));
            }
            if since.elapsed() >= self.quiet {
                return Err(Ended::Broken(format!("nothing came for {} seconds", self.quiet.as_secs())));
            }
            Ok(())
        };
        let (mut anew, mut came, mut tries) = (false, false, 0);
        loop {
            let begun = had();
            let (code, said) = if begun < self.size { self.run(begun, part, &mut turn)? } else { (Some(0), String::new()) };
            let wrong = match code {
                Some(0) => match right(part) {
                    Ok(()) => return Ok(()),
                    Err(why) => why,
                },
                // The server gives all of it or nothing.
                Some(33) => said,
                _ => {
                    let brought = had() > begun;
                    (came, tries) = (came || brought, if brought { 0 } else { tries + 1 });
                    // With these it is the line, which came back before or
                    // may yet. With 22 the server says no, now at least.
                    let line = matches!(code, None | Some(5..=7 | 16 | 18 | 28 | 35 | 52 | 55 | 56 | 92 | 95 | 96));
                    if !(line && came || tries < 3 && (line || code == Some(22))) {
                        return Err(if line { Ended::Broken(said) } else { Ended::Refused(said) });
                    }
                    // A second, and twice as long each time, up to eight.
                    let next = Instant::now() + self.quiet / 60 * (1 << (tries.clamp(1, 4) - 1));
                    while Instant::now() < next {
                        turn()?;
                        std::thread::sleep(self.quiet / 1200);
                    }
                    continue;
                }
            };
            // It may be what an earlier try left that is wrong.
            let _ = fs::remove_file(part);
            if begun == 0 || anew {
                return Err(Ended::Refused(wrong));
            }
            anew = true;
        }
    }

    /// Has one curl bring what follows the first `begun` bytes: what it
    /// ended with, and what it said. It does not try again by itself, for
    /// many a curl throws away first what it had brought.
    fn run(&self, begun: u64, part: &Path, turn: &mut impl FnMut() -> Result<(), Ended>) -> Result<(Option<i32>, String), Ended> {
        let file = |e: io::Error| Ended::Refused(format!("{}: {e}", part.display()));
        let curl = |e: io::Error| Ended::Refused(format!("curl could not start: {e}"));
        let mut to = File::options().create(true).append(true).open(part).map_err(file)?;
        let mut child = Command::new("/usr/bin/curl")
            // Unbuffered, so that nothing that came goes with a curl that is ended.
            .args(["--disable", "--globoff", "--fail", "--silent", "--show-error", "--location", "--no-buffer"])
            .args(["--proto", self.protocols, "--proto-redir", "=https", "--connect-timeout", "10"])
            // A connection that went silent makes room for another in time.
            .args(["--speed-limit", &LEAST.to_string(), "--speed-time", &(self.quiet.as_secs() / 2).max(1).to_string()])
            .args(["--max-filesize", &self.size.to_string(), "--continue-at", &begun.to_string(), "--url", self.url])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(curl)?;
        // It goes through this program, so that a curl it left behind ends
        // too, and none ever writes beside the next one.
        let mut out = child.stdout.take().expect("it is a pipe");
        let copying = std::thread::spawn(move || io::copy(&mut out, &mut to));
        let ended = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status.code()),
                Ok(None) => {}
                Err(e) => break Err(curl(e)),
            }
            if let Err(ended) = turn() {
                break Err(ended);
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        if ended.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let copied = copying.join();
        let code = ended?;
        if let Ok(Err(e)) = copied {
            return Err(file(e));
        }
        let mut said = String::new();
        let _ = child.stderr.take().map(|mut told| told.read_to_string(&mut said));
        Ok((code, said.lines().next().unwrap_or("curl ended").trim_start_matches("curl: ").to_owned()))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::{
        io::Write,
        net::{TcpListener, TcpStream},
        sync::{Arc, Mutex},
    };

    /// A server of one file, for as long as it is kept.
    pub(crate) struct Server {
        pub(crate) url: String,
        asked: Arc<Mutex<Vec<u64>>>,
        over: Arc<AtomicBool>,
    }

    impl Server {
        /// `give` answers each request: its number from 0, and from which
        /// byte on it wants the file.
        pub(crate) fn new(give: impl Fn(usize, u64, &mut TcpStream) -> io::Result<()> + Send + Sync + 'static) -> Server {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/file", listener.local_addr().unwrap());
            let (asked, over, give) = (Arc::new(Mutex::new(Vec::new())), Arc::new(AtomicBool::new(false)), Arc::new(give));
            let server = Server { url, asked: asked.clone(), over: over.clone() };
            std::thread::spawn(move || {
                for client in listener.incoming().flatten() {
                    if over.load(Ordering::Relaxed) {
                        return;
                    }
                    let (asked, give) = (asked.clone(), give.clone());
                    std::thread::spawn(move || Server::answer(client, &asked, &*give));
                }
            });
            server
        }

        fn answer(mut client: TcpStream, asked: &Mutex<Vec<u64>>, give: &dyn Fn(usize, u64, &mut TcpStream) -> io::Result<()>) {
            let (mut request, mut byte) = (Vec::new(), [0]);
            while !request.ends_with(b"\r\n\r\n") {
                if !matches!(client.read(&mut byte), Ok(1)) {
                    return;
                }
                request.extend(byte);
            }
            let request = String::from_utf8_lossy(&request).to_ascii_lowercase();
            let from = request.lines().find_map(|line| line.strip_prefix("range: bytes=")?.strip_suffix('-')?.parse().ok()).unwrap_or(0);
            let number = {
                let mut asked = asked.lock().unwrap();
                asked.push(from);
                asked.len() - 1
            };
            // A client that left is no fault of the server.
            let _ = give(number, from, &mut client);
        }

        /// From which byte on each request wanted the file.
        pub(crate) fn asked(&self) -> Vec<u64> {
            self.asked.lock().unwrap().clone()
        }
    }

    impl Drop for Server {
        fn drop(&mut self) {
            self.over.store(true, Ordering::Relaxed);
            let _ = TcpStream::connect(self.url.trim_start_matches("http://").trim_end_matches("/file"));
        }
    }

    /// Promises a file of `whole` bytes, and gives of it, from `from` on,
    /// what `part` holds.
    pub(crate) fn give(client: &mut TcpStream, from: u64, whole: usize, part: &[u8]) -> io::Result<()> {
        let status = if from > 0 { format!("206 Partial Content\r\nContent-Range: bytes {from}-{}/{whole}", whole - 1) } else { "200 OK".into() };
        write!(client, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", whole as u64 - from)?;
        client.write_all(part)
    }

    /// No two places of it are alike for long.
    fn file() -> Vec<u8> {
        (0..48_000_u32).map(|n| (n % 251) as u8).collect()
    }

    /// A place for what comes, away with it.
    struct Part(std::path::PathBuf);

    impl Part {
        fn new(name: &str) -> Part {
            let part = Part(std::env::temp_dir().join(format!("ms-download-{name}-{}", std::process::id())));
            let _ = fs::remove_file(&part.0);
            part
        }

        /// One try to bring the file from `server` to it.
        fn fetch(&self, server: &Server, quiet: Duration) -> Result<(), Ended> {
            self.until(server, quiet, &AtomicBool::new(false), || ())
        }

        fn until(&self, server: &Server, quiet: Duration, stop: &AtomicBool, far: impl Fn()) -> Result<(), Ended> {
            let wanted = Wanted { url: &server.url, protocols: "=http", size: 48_000, quiet };
            wanted.fetch(&self.0, |part| if fs::read(part).is_ok_and(|came| came == file()) { Ok(()) } else { Err("wrong".into()) }, stop, far)
        }

        fn len(&self) -> usize {
            self.0.metadata().map_or(0, |meta| meta.len() as usize)
        }
    }

    impl Drop for Part {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn a_download_does_not_end_while_it_comes_however_long_it_takes() {
        let part = Part::new("slow");
        let server = Server::new(|_, from, client| {
            give(client, from, 48_000, &[])?;
            file().chunks(800).try_for_each(|piece| {
                std::thread::sleep(SECOND / 10);
                client.write_all(piece)
            })
        });
        let begun = Instant::now();
        assert_eq!(part.fetch(&server, 4 * SECOND), Ok(()));
        assert!(begun.elapsed() > 6 * SECOND && server.asked() == [0], "{:?} {:?}", begun.elapsed(), server.asked());
    }

    #[test]
    fn a_byte_now_and_then_is_nothing_and_the_next_try_goes_on_from_there() {
        let part = Part::new("drips");
        let well = Arc::new(AtomicBool::new(false));
        let is_well = well.clone();
        let server = Server::new(move |number, from, client| {
            let left = &file()[from as usize..];
            if is_well.load(Ordering::Relaxed) {
                return give(client, from, 48_000, left);
            }
            let (much, little) = left.split_at(if number == 0 { 24_000 } else { 0 });
            give(client, from, 48_000, much)?;
            little.chunks(1).try_for_each(|byte| {
                std::thread::sleep(SECOND / 50);
                client.write_all(byte)
            })
        });
        let begun = Instant::now();
        assert_eq!(part.fetch(&server, 3 * SECOND), Err(Ended::Broken("nothing came for 3 seconds".into())));
        assert!(begun.elapsed() < 20 * SECOND, "{:?}", begun.elapsed());
        let came = part.len();
        assert!((24_000..30_000).contains(&came), "{came}");
        well.store(true, Ordering::Relaxed);
        assert_eq!(part.fetch(&server, 10 * SECOND), Ok(()));
        assert_eq!(server.asked().last(), Some(&(came as u64)));
    }

    #[test]
    fn a_line_that_broke_or_went_silent_goes_on_from_there_by_itself() {
        let part = Part::new("breaks");
        let server = Server::new(|number, from, client| {
            let left = &file()[from as usize..];
            give(client, from, 48_000, &left[..[500, 20_000, 500].get(number).copied().unwrap_or(left.len())])?;
            // The first connection is there and gives no more.
            if number == 0 { client.read(&mut [0]).map(drop) } else { Ok(()) }
        });
        assert_eq!(part.fetch(&server, 8 * SECOND), Ok(()));
        assert_eq!(server.asked(), [0, 500, 20_500, 21_000]);
    }

    #[test]
    fn what_is_wrong_is_thrown_away_and_all_of_it_fetched_once_more() {
        let part = Part::new("wrong");
        let server = Server::new(|number, from, client| match number {
            0 => give(client, from, 48_000, &file()[..24_000]),
            // The end of another file.
            1 => give(client, from, 48_000, &[7; 24_000]),
            _ => give(client, from, 48_000, &file()[from as usize..]),
        });
        assert_eq!(part.fetch(&server, 30 * SECOND), Ok(()));
        assert_eq!(server.asked(), [0, 24_000, 0]);
        // Of its whole length, or longer than that, it is not asked for more.
        for length in [48_000, 48_001] {
            fs::write(&part.0, vec![7; length]).unwrap();
            assert_eq!(part.fetch(&server, 30 * SECOND), Ok(()));
        }
        assert_eq!(server.asked()[3..], [0, 0]);
        // And what is whole is asked for no more.
        assert_eq!((part.fetch(&server, SECOND), server.asked().len()), (Ok(()), 5));
        // It ends where the server has another one.
        let server = Server::new(|_, from, client| give(client, from, 48_000, &[7; 48_000][from as usize..]));
        fs::write(&part.0, &file()[..100]).unwrap();
        assert_eq!(part.fetch(&server, 30 * SECOND), Err(Ended::Refused("wrong".into())));
        assert_eq!((server.asked(), part.0.exists()), (vec![100, 0], false));
    }

    #[test]
    fn a_server_that_cannot_go_on_gives_all_of_it() {
        let part = Part::new("whole");
        fs::write(&part.0, &file()[..100]).unwrap();
        let server = Server::new(|_, _, client| give(client, 0, 48_000, &file()));
        assert_eq!(part.fetch(&server, 30 * SECOND), Ok(()));
        assert_eq!(server.asked(), [100, 0]);
    }

    #[test]
    fn a_stop_ends_it_at_once_and_keeps_what_came() {
        let part = Part::new("stops");
        let server = Server::new(|_, from, client| {
            give(client, from, 48_000, &file()[..24_000])?;
            client.read(&mut [0]).map(drop)
        });
        let (stop, begun) = (AtomicBool::new(false), Instant::now());
        let far = || stop.store(part.len() == 24_000, Ordering::Relaxed);
        assert_eq!(part.until(&server, 60 * SECOND, &stop, far), Err(Ended::Stopped));
        assert!(begun.elapsed() < 20 * SECOND && part.len() == 24_000, "{:?} {}", begun.elapsed(), part.len());
    }

    #[test]
    fn what_never_begins_is_tried_three_times() {
        let part = Part::new("never");
        fs::write(&part.0, &file()[..100]).unwrap();
        let server = Server::new(|_, _, client| client.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"));
        let ended = part.fetch(&server, 6 * SECOND);
        assert!(matches!(&ended, Err(Ended::Refused(why)) if why.contains("404")), "{ended:?}");
        assert_eq!(server.asked(), [100; 3]);
        // A server that takes no one's call.
        let mut server = Server::new(|_, _, _| Ok(()));
        let taken = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        let there = std::mem::replace(&mut server.url, format!("http://{taken}/file"));
        let (begun, ended) = (Instant::now(), part.fetch(&server, 12 * SECOND));
        server.url = there;
        assert!(matches!(ended, Err(Ended::Broken(_))) && begun.elapsed() < 10 * SECOND, "{ended:?} {:?}", begun.elapsed());
        assert_eq!(part.len(), 100);
    }
}

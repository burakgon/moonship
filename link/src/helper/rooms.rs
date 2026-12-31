//! What this computer does for whoever came in. What is Moonship's own is
//! done by a program of Moonship's for each stream, over its input and
//! output alone; no word of a command comes from the other side.

use crate::guests::{Guest, Guests};
use moonship_link::road::{Serves, Stream};
use moonship_link::stream::{Giver, Taker, channel, join};
use moonship_link::way::is_name;
use moonship_link::EndpointId;
use serde_json::Value;
use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::pin::Pin;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpStream, UnixStream};
use tokio::process::{Child, Command};
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};

/// Of Moonship Direct, for phones of before: which computers there are, a page
/// of one program, and a link to open. A phone that comes this way knows
/// better ones for each.
const FORMER: [u8; 3] = [3, 7, 10];
/// What programs of this computer serve, which goes with web pages.
const SERVERS: u8 = 9;
/// Who the phone is. It may shut the phone out, once that has the answer.
const NETWORK: u8 = 12;
/// A computer that shows the Terminals of this one.
const COMPUTER: u8 = 15;

#[derive(Clone, Debug)]
pub struct Rooms(Arc<Inner>);

#[derive(Debug)]
struct Inner {
    guests: Guests,
    /// Moonship itself.
    program: PathBuf,
    /// Where the window of a Mac waits for phones that want to see a screen.
    screens: PathBuf,
}

impl Serves for Rooms {
    fn admits(&self, who: EndpointId) -> bool {
        self.0.guests.find(who).is_some()
    }

    fn serve(&self, stream: Stream) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        let rooms = self.0.clone();
        Box::pin(async move {
            // It fails where the other side is gone, or said something else
            // than it has to: this stream is over, and no other.
            let _ = rooms.serve(stream).await;
        })
    }
}

impl Rooms {
    pub fn new(guests: Guests, program: PathBuf, screens: PathBuf) -> Self {
        Self(Arc::new(Inner { guests, program, screens }))
    }
}

impl Inner {
    fn allows(&self, who: EndpointId, wanted: u8) -> bool {
        match self.guests.find(who) {
            None => false,
            Some(Guest::Phone { pages }) => {
                !FORMER.contains(&wanted) && wanted != COMPUTER && (pages || ![SERVERS, channel::REACH].contains(&wanted))
            }
            Some(Guest::Computer) => [COMPUTER, SERVERS, channel::LATENCY, channel::FILES, channel::REACH, channel::DEVICES].contains(&wanted),
        }
    }

    async fn serve(&self, stream: Stream) -> io::Result<()> {
        let (who, wanted) = (stream.who(), stream.channel);
        let (mut giver, taker, _line) = stream.apart();
        if !self.allows(who, wanted) {
            return no(giver, 0).await;
        }
        match wanted {
            channel::LATENCY => echo(giver, taker).await,
            channel::REACH => reach(giver, taker).await,
            channel::DISPLAYS | channel::VIDEO | channel::INPUT => {
                let Ok(mut window) = UnixStream::connect(&self.screens).await else { return no(giver, 0).await };
                window.write_all(who.as_bytes()).await?;
                window.write_all(&[b"MSDIRECT\x01".as_slice(), &[wanted]].concat()).await?;
                let (read, write) = window.into_split();
                join((giver, taker), read, write).await;
                Ok(())
            }
            _ => {
                let mut command = Command::new(&self.program);
                command.args(["link", "take", &wanted.to_string()]).env("MOONSHIP_LINK_FROM", who.to_string());
                command.stdin(Stdio::piped()).stdout(Stdio::piped()).kill_on_drop(true);
                let Ok(mut child) = command.spawn() else {
                    giver.give(&[0]).await?;
                    giver.finish();
                    return Ok(());
                };
                if let (Some(write), Some(read)) = (child.stdin.take(), child.stdout.take()) {
                    join((giver, taker), read, write).await;
                }
                // It sees by its input that this is over.
                end(child, Duration::from_secs(if wanted == NETWORK { 30 } else { 3 })).await;
                Ok(())
            }
        }
    }
}

/// Answers one byte, and nothing else.
async fn no(mut giver: Giver, answer: u8) -> io::Result<()> {
    giver.give(&[answer]).await?;
    giver.finish();
    Ok(())
}

/// Has a program come to its end by itself, for so long.
async fn end(mut child: Child, within: Duration) {
    if timeout(within, child.wait()).await.is_err() {
        let _ = child.kill().await;
    }
}

/// Says each eight bytes back: by it a phone knows how long the way is.
async fn echo(mut giver: Giver, mut taker: Taker) -> io::Result<()> {
    giver.give(&[1]).await?;
    let mut beat = [0; 8];
    loop {
        taker.exactly(&mut beat).await?;
        giver.give(&beat).await?;
    }
}

/// Connects to where a page of a phone wants to go, as a browser of this
/// computer would, and hands on every byte.
async fn reach(mut giver: Giver, mut taker: Taker) -> io::Result<()> {
    let said = timeout(Duration::from_secs(5), taker.message(1024)).await.map_err(|_| io::ErrorKind::TimedOut)??;
    let there = match timeout(Duration::from_secs(12), connect(&said)).await {
        Ok(Ok(there)) => there,
        Ok(Err(answer)) => return no(giver, answer).await,
        Err(_) => return no(giver, SILENT).await,
    };
    let _ = there.set_nodelay(true);
    giver.give(&[1]).await?;
    let (read, write) = there.into_split();
    join((giver, taker), read, write).await;
    Ok(())
}

/// Not a place that one can connect to.
const REFUSED: u8 = 0;
/// The name leads nowhere here.
const UNKNOWN: u8 = 4;
/// Nothing answers there.
const SILENT: u8 = 5;

async fn connect(said: &[u8]) -> Result<TcpStream, u8> {
    let place: Value = serde_json::from_slice(said).map_err(|_| REFUSED)?;
    let host = place.get("host").and_then(Value::as_str).ok_or(REFUSED)?;
    let port = place.get("port").and_then(Value::as_u64).and_then(|port| u16::try_from(port).ok());
    let port = port.filter(|port| *port != 0).ok_or(REFUSED)?;
    if !is_name(host) && host.parse::<std::net::Ipv6Addr>().is_err() {
        return Err(REFUSED);
    }
    let name = host.trim_end_matches('.').to_ascii_lowercase();
    // Every name that ends so is this computer, which not every system knows.
    let all: Vec<SocketAddr> = if name == "localhost" || name.ends_with(".localhost") {
        vec![([127, 0, 0, 1], port).into(), (std::net::Ipv6Addr::LOCALHOST, port).into()]
    } else {
        tokio::net::lookup_host((host, port)).await.map_err(|_| UNKNOWN)?.collect()
    };
    if all.is_empty() {
        return Err(UNKNOWN);
    }
    // One that does not answer holds up the next one for a moment only.
    let mut tries = JoinSet::new();
    for (turn, at) in all.into_iter().take(16).enumerate() {
        tries.spawn(async move {
            sleep(Duration::from_millis(200) * turn as u32).await;
            TcpStream::connect(at).await
        });
    }
    while let Some(tried) = tries.join_next().await {
        if let Ok(Ok(there)) = tried {
            return Ok(there);
        }
    }
    Err(SILENT)
}

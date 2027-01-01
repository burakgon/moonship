//! Where the programs of this computer ask for a link: a socket in Moonship's
//! runtime folder. One line of JSON, one line back, and then the stream as
//! it is.

use crate::home::unhex;
use moonship_link::road::{Pack, Road, Stream, Why};
use moonship_link::stream::{OPENING, join};
use moonship_link::way::{Name, Way};
use serde_json::{Value, json};
use std::io;
use std::net::SocketAddr;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::Notify;
use tokio::time::{sleep, timeout};

/// The longest line that is asked: it has an opening in it.
const LINE: u64 = 64 << 10;

#[derive(Debug)]
pub struct Local {
    pub road: Road,
    pub names: Vec<Name>,
    /// The port it was found on before, which another program has now: 0 where
    /// none has.
    pub before: AtomicU16,
    pub version: String,
    /// Told where another helper is to take this one's place.
    pub leave: Notify,
}

pub struct Door {
    place: PathBuf,
    listener: UnixListener,
    owner: u32,
    which: (u64, u64),
}

impl Door {
    pub fn open(folder: &Path) -> io::Result<Self> {
        let place = folder.join("link.sock");
        // One of a helper that was cut off: this one alone has the key.
        match std::fs::remove_file(&place) {
            Err(why) if why.kind() != io::ErrorKind::NotFound => return Err(why),
            _ => {}
        }
        let listener = UnixListener::bind(&place)?;
        std::fs::set_permissions(&place, std::fs::Permissions::from_mode(0o600))?;
        let own = std::fs::metadata(&place)?;
        Ok(Self { place, listener, owner: own.uid(), which: (own.dev(), own.ino()) })
    }

    /// Whether anybody is asked there now.
    pub fn answers(folder: &Path) -> bool {
        std::os::unix::net::UnixStream::connect(folder.join("link.sock")).is_ok()
    }

    /// Whether whoever asks still comes here.
    pub fn stands(&self) -> bool {
        std::fs::metadata(&self.place).is_ok_and(|now| (now.dev(), now.ino()) == self.which)
    }

    pub async fn serve(&self, local: Arc<Local>) {
        loop {
            match self.listener.accept().await {
                Ok((asker, _)) if asker.peer_cred().is_ok_and(|who| who.uid() == self.owner) => {
                    let local = local.clone();
                    tokio::spawn(async move { local.answer(asker).await });
                }
                Ok(_) => {}
                // Too many files are open: some of them close soon.
                Err(_) => sleep(Duration::from_millis(100)).await,
            }
        }
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        if self.stands() {
            let _ = std::fs::remove_file(&self.place);
        }
    }
}

impl Local {
    async fn answer(&self, asker: UnixStream) -> io::Result<()> {
        let (read, mut write) = asker.into_split();
        let mut read = BufReader::new(read);
        let mut line = String::new();
        timeout(Duration::from_secs(5), (&mut read).take(LINE).read_line(&mut line)).await.map_err(|_| io::ErrorKind::TimedOut)??;
        let asked: Value = serde_json::from_str(&line)?;
        let mut say = async |answer: Value| write.write_all(format!("{answer}\n").as_bytes()).await;
        if asked.get("leave").is_some() {
            say(json!({"ok": true})).await?;
            self.leave.notify_one();
            return Ok(());
        }
        if asked.get("who").is_some() {
            return say(self.who().await).await;
        }
        if asked.get("stay").is_some() {
            // Whoever looks after this one hears by its end that it is gone.
            say(json!({"ok": true})).await?;
            return read.read(&mut [0]).await.map(drop);
        }
        let mut stream = match self.open(&asked).await {
            Ok(stream) => stream,
            Err(why) => return say(json!({"failed": why.to_string(), "why": why.word()})).await,
        };
        let (by, rtt) = stream.by();
        say(json!({"ok": true, "by": by, "rtt": rtt.as_secs_f64() * 1e3})).await?;
        // What came with the line already belongs to the stream.
        let ahead = read.buffer().to_vec();
        if !ahead.is_empty() {
            stream.giver.give(&ahead).await?;
        }
        let (giver, taker, _line) = stream.apart();
        join((giver, taker), read.into_inner(), write).await;
        Ok(())
    }

    async fn who(&self) -> Value {
        let mut way = self.road.way().await;
        way.names = self.names.clone();
        // It goes back there once it can: whoever hears its way now has both.
        let before = self.before.load(Ordering::Relaxed);
        if before != 0 {
            let at = way.at.iter().map(|at| SocketAddr::new(at.ip(), before)).collect();
            let names = way.names.iter().map(|(name, _)| (name.clone(), before)).collect();
            way.learn(&Way { at, names, ..Way::new(way.id) });
        }
        let mut all = way.json();
        all["port"] = json!(self.road.port());
        all["version"] = json!(self.version);
        all["connected"] = self.road.connected();
        all
    }

    async fn open(&self, asked: &Value) -> Result<Stream, Why> {
        let wrong = || Why::Other("this was not asked as it has to be".into());
        let way = asked.get("open").and_then(Way::read).ok_or_else(wrong)?;
        let number = |key: &str| asked.get(key).and_then(Value::as_u64);
        let channel = number("channel").and_then(|channel| channel.try_into().ok()).ok_or_else(wrong)?;
        let opening = unhex(asked.get("opening").and_then(Value::as_str).unwrap_or_default());
        let opening = opening.filter(|opening| opening.len() <= OPENING).ok_or_else(wrong)?;
        let pack = match asked.get("pack").and_then(Value::as_bool) {
            Some(true) => Pack::Always,
            Some(false) => Pack::Never,
            None => Pack::Far,
        };
        let time = |key: &str, or: u64| Duration::from_millis(number(key).unwrap_or(or).min(60_000));
        self.road.open(&way, channel, &opening, pack, time("within", 3000), time("answers", 5000)).await
    }
}

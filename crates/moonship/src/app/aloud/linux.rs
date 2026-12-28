//! The voices of a Linux computer, on it alone: those of Speech Dispatcher,
//! by which its desktop reads aloud, over the socket that has; else
//! `espeak-ng`, a program for each sentence. What is read goes to it on its
//! input: what a program is started with can be seen by any other.
use super::{Sentence, Told, Voice};
use crate::agents::on_path;
use crate::chat::aloud::word_at;
use desktop::window::Waker;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::ops::Range;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

const DISPATCHER: &str = "speech-dispatcher";
const ESPEAK: &str = "espeak-ng";

/// How long the service may take to begin, and to answer.
const BEGINS: Duration = Duration::from_secs(5);
const ANSWERS: Duration = Duration::from_secs(5);
/// How often a program that says a sentence is looked after.
const LOOKS: Duration = Duration::from_millis(20);
/// How many words a minute a voice says at one.
const WORDS: f64 = 175.;

/// The voices there are: none where neither is installed.
pub(super) fn voices(waker: &Waker) -> Option<Box<dyn Voice>> {
    if on_path("spd-say") || on_path(DISPATCHER) {
        return Speaker::begin(waker, |orders, own, teller| Service::new(orders, own, teller, socket()).run());
    }
    if on_path(ESPEAK) { Speaker::begin(waker, |orders, _, teller| by_program(ESPEAK.into(), &orders, &teller)) } else { None }
}

/// What a voice's thread is asked, and what the service it speaks with says.
enum Heard {
    Say(Vec<Sentence>, f64),
    Stop,
    /// The window is gone.
    Over,
    /// Of the link with this number.
    Says(u64, Says),
}

/// Tells the window what a voice's thread does.
#[derive(Clone, Default)]
struct Teller {
    told: Arc<Mutex<Vec<Told>>>,
    /// It was found to tell no words.
    wordless: Arc<AtomicBool>,
    waker: Waker,
}

impl Teller {
    fn tell(&self, told: Told) {
        self.told.lock().unwrap_or_else(PoisonError::into_inner).push(told);
        self.waker.wake();
    }
}

/// A voice that has a thread of its own: the window never waits for it.
struct Speaker {
    orders: Sender<Heard>,
    teller: Teller,
}

impl Speaker {
    fn begin(waker: &Waker, run: impl FnOnce(Receiver<Heard>, Sender<Heard>, Teller) + Send + 'static) -> Option<Box<dyn Voice>> {
        let (orders, takes) = mpsc::channel();
        let teller = Teller { waker: waker.clone(), ..Teller::default() };
        let (own, tells) = (orders.clone(), teller.clone());
        std::thread::Builder::new().name("reads-aloud".into()).spawn(move || run(takes, own, tells)).ok()?;
        Some(Box::new(Speaker { orders, teller }))
    }
}

impl Voice for Speaker {
    fn say(&mut self, all: Vec<Sentence>, speed: f64) {
        // Its thread is there for as long as this is.
        let _ = self.orders.send(Heard::Say(all, speed));
    }

    fn stop(&mut self) {
        let _ = self.orders.send(Heard::Stop);
    }

    fn told(&mut self, _: Instant) -> Vec<Told> {
        std::mem::take(&mut *self.teller.told.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn words(&self) -> bool {
        !self.teller.wordless.load(Relaxed)
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        let _ = self.orders.send(Heard::Over);
    }
}

/// Where Speech Dispatcher listens.
fn socket() -> PathBuf {
    if let Some(given) = std::env::var("SPEECHD_ADDRESS").ok().and_then(|at| at.strip_prefix("unix_socket:").map(PathBuf::from)) {
        return given;
    }
    let folder = |name: &str| std::env::var_os(name).filter(|dir| !dir.is_empty()).map(PathBuf::from);
    let own = folder("XDG_RUNTIME_DIR").or_else(|| folder("XDG_CACHE_HOME")).or_else(|| Some(folder("HOME")?.join(".cache")));
    own.unwrap_or_default().join("speech-dispatcher/speechd.sock")
}

/// What Speech Dispatcher says, each on lines of its own: an answer, or
/// something that happened to what it was given to say.
#[derive(Debug, PartialEq, Eq)]
enum Says {
    Answer(u16, Vec<String>),
    Happened(u16, Vec<String>),
    Gone,
}

/// Its protocol's numbers for what happens to a message.
const MARK: u16 = 700;
const BEGAN: u16 = 701;
const ENDED: u16 = 702;
const CANCELLED: u16 = 703;

/// Reads what the service says, until that is gone: `225-7` and then `225 OK
/// MESSAGE QUEUED` are one answer.
fn heard(from: impl Read, mut tell: impl FnMut(Says)) {
    let mut lines = vec![];
    for line in BufReader::new(from).split(b'\n').map_while(Result::ok) {
        let line = String::from_utf8_lossy(&line);
        let line = line.trim_end_matches('\r');
        let Some(code) = line.get(..3).and_then(|code| code.parse::<u16>().ok()) else { continue };
        let words = line.get(4..).unwrap_or_default().to_owned();
        if line.as_bytes().get(3) == Some(&b'-') {
            lines.push(words);
            continue;
        }
        let happened = (MARK..=705).contains(&code);
        if !happened {
            lines.push(words);
        }
        let lines = std::mem::take(&mut lines);
        tell(if happened { Says::Happened(code, lines) } else { Says::Answer(code, lines) });
    }
    tell(Says::Gone);
}

/// A sentence as the service is given it, with a mark before each of its
/// words, which it tells as it comes to them; and the words.
fn marked(text: &str) -> (String, Vec<Range<usize>>) {
    let plain = |part: &str| part.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace(['\r', '\n'], " ");
    let (mut out, mut words, mut from) = (String::from("<speak>"), vec![], 0);
    while from < text.trim_end().len() {
        let word = word_at(text, from);
        out += &format!("{}<mark name=\"{}\"/>{}", plain(&text[from..word.start]), words.len(), plain(&text[word.clone()]));
        from = word.end;
        words.push(word);
    }
    (out + "</speak>", words)
}

/// How fast the service is asked to say it, from -100 to 100: its voices say
/// about 170 words a minute at nothing, 80 at the least and 390 at the most.
fn rate(speed: f64) -> i32 {
    let each = if speed < 1. { 170. / (170. - 80.) } else { 170. / (390. - 170.) };
    ((speed - 1.) * each * 100.).round() as i32
}

/// Speaks with Speech Dispatcher, a sentence at a time, on a thread of its
/// own.
struct Service {
    hears: Receiver<Heard>,
    own: Sender<Heard>,
    /// What came while an answer was waited for.
    later: VecDeque<Heard>,
    teller: Teller,
    socket: PathBuf,
    link: Option<UnixStream>,
    links: u64,
    language: Option<&'static str>,
    /// The first of what it was asked to say last.
    first: u64,
    waits: VecDeque<Sentence>,
    now: Option<Now>,
}

/// The sentence it says, by the number the service gave it.
struct Now {
    id: u64,
    n: u64,
    words: Vec<Range<usize>>,
    /// It told one of them.
    told: bool,
}

impl Service {
    fn new(hears: Receiver<Heard>, own: Sender<Heard>, teller: Teller, socket: PathBuf) -> Service {
        Service { hears, own, later: VecDeque::new(), teller, socket, link: None, links: 0, language: None, first: 0, waits: VecDeque::new(), now: None }
    }

    fn run(mut self) {
        while let Some(heard) = self.later.pop_front().or_else(|| self.hears.recv().ok()) {
            self.later.extend(self.hears.try_iter());
            let newer = self.later.iter().any(|heard| matches!(heard, Heard::Say(..) | Heard::Stop | Heard::Over));
            let done = match heard {
                Heard::Over => break,
                // Only the newest of what it was asked counts.
                Heard::Say(..) | Heard::Stop if newer => Ok(()),
                Heard::Say(all, speed) => self.say(all, speed),
                Heard::Stop => {
                    if self.quiet().is_err() {
                        self.link = None;
                    }
                    Ok(())
                }
                Heard::Says(link, _) if link != self.links => Ok(()),
                Heard::Says(_, Says::Happened(what, lines)) => self.happened(what, &lines),
                Heard::Says(_, Says::Answer(..)) => Ok(()),
                Heard::Says(_, Says::Gone) => {
                    let spoke = self.now.is_some() || !self.waits.is_empty();
                    self.link = None;
                    if spoke { Err("Speech Dispatcher ended".to_owned()) } else { Ok(()) }
                }
            };
            if let Err(why) = done {
                (self.link, self.now) = (None, None);
                self.waits.clear();
                self.teller.tell(Told::Failed(self.first, why));
            }
        }
        let _ = self.quiet();
        let _ = self.ask("QUIT");
    }

    fn say(&mut self, all: Vec<Sentence>, speed: f64) -> Result<(), String> {
        if self.quiet().is_err() {
            self.link = None;
        }
        self.first = all.first().map_or(0, |sentence| sentence.n);
        let (was_there, rate) = (self.link.is_some(), format!("SET SELF RATE {}", rate(speed)));
        self.connect()?;
        if let Err(why) = self.ask(&rate) {
            // One that ended while nothing was said is begun with anew.
            if !was_there {
                return Err(why);
            }
            self.link = None;
            self.connect()?;
            self.ask(&rate)?;
        }
        self.waits = all.into();
        self.next()
    }

    /// Says nothing more of what it was given.
    fn quiet(&mut self) -> Result<(), String> {
        self.waits.clear();
        if self.now.take().is_some() && self.link.is_some() {
            self.ask("CANCEL SELF")?;
        }
        Ok(())
    }

    /// The link to the service, which is begun where nobody did yet.
    fn connect(&mut self) -> Result<(), String> {
        if self.link.is_some() {
            return Ok(());
        }
        let link = UnixStream::connect(&self.socket).or_else(|_| self.begin()).map_err(|_| "Speech Dispatcher does not begin".to_owned())?;
        let reads = link.try_clone().map_err(|e| e.to_string())?;
        self.links += 1;
        let (own, number) = (self.own.clone(), self.links);
        let hear = move || {
            heard(reads, |says| {
                let _ = own.send(Heard::Says(number, says));
            });
        };
        std::thread::Builder::new().name("speech-dispatcher".into()).spawn(hear).map_err(|e| e.to_string())?;
        (self.link, self.language) = (Some(link), None);
        for own in ["CLIENT_NAME user:moonship:reader", "PRIORITY MESSAGE", "NOTIFICATION ALL ON", "SSML_MODE ON"] {
            self.ask(&format!("SET SELF {own}"))?;
        }
        Ok(())
    }

    fn begin(&self) -> std::io::Result<UnixStream> {
        let mut child = Command::new(DISPATCHER).arg("--spawn").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
        // It goes on by itself; what began it ends.
        std::thread::spawn(move || child.wait());
        let until = Instant::now() + BEGINS;
        loop {
            std::thread::sleep(Duration::from_millis(50));
            match UnixStream::connect(&self.socket) {
                Err(_) if Instant::now() < until => {}
                link => return link,
            }
        }
    }

    /// Says a line to the service, and waits for its answer.
    fn ask(&mut self, line: &str) -> Result<Vec<String>, String> {
        const GONE: &str = "Speech Dispatcher ended";
        self.link.as_mut().ok_or(GONE)?.write_all(format!("{line}\r\n").as_bytes()).map_err(|_| GONE)?;
        let until = Instant::now() + ANSWERS;
        loop {
            match self.hears.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(Heard::Says(link, says)) if link == self.links => match says {
                    Says::Answer(200..300, lines) => return Ok(lines),
                    Says::Answer(_, lines) => return Err(format!("Speech Dispatcher says “{}”", lines.last().map_or("", String::as_str))),
                    Says::Gone => return Err(GONE.into()),
                    happened => self.later.push_back(Heard::Says(link, happened)),
                },
                Ok(Heard::Says(..)) => {}
                Ok(order) => self.later.push_back(order),
                Err(_) => return Err("Speech Dispatcher does not answer".into()),
            }
        }
    }

    /// Gives it the next sentence.
    fn next(&mut self) -> Result<(), String> {
        let Some(sentence) = self.waits.pop_front() else { return Ok(()) };
        if sentence.language.is_some() && sentence.language != self.language {
            self.language = sentence.language;
            self.ask(&format!("SET SELF LANGUAGE {}", sentence.language.unwrap_or_default()))?;
        }
        self.ask("SPEAK")?;
        let (text, words) = marked(&sentence.text);
        let taken = self.ask(&format!("{text}\r\n."))?;
        let id = taken.first().and_then(|id| id.trim().parse().ok()).ok_or("Speech Dispatcher did not take it")?;
        self.now = Some(Now { id, n: sentence.n, words, told: false });
        Ok(())
    }

    fn happened(&mut self, what: u16, lines: &[String]) -> Result<(), String> {
        let id = lines.first().and_then(|id| id.trim().parse::<u64>().ok());
        let Some(now) = self.now.as_mut().filter(|now| Some(now.id) == id) else { return Ok(()) };
        match what {
            BEGAN => self.teller.tell(Told::Began(now.n)),
            MARK => {
                if let Some(word) = lines.get(2).and_then(|name| now.words.get(name.trim().parse::<usize>().ok()?)) {
                    now.told = true;
                    self.teller.wordless.store(false, Relaxed);
                    self.teller.tell(Told::Word(now.n, word.clone()));
                }
            }
            ENDED => {
                // Some of its voices do not tell the marks.
                if !now.told && now.words.len() > 1 {
                    self.teller.wordless.store(true, Relaxed);
                }
                self.teller.tell(Told::Said(now.n));
                self.now = None;
                return self.next();
            }
            CANCELLED => {
                self.teller.tell(Told::Stopped(now.n));
                self.now = None;
                self.waits.clear();
            }
            _ => {}
        }
        Ok(())
    }
}

/// Says each sentence by a program of its own, which is ended to stop it.
fn by_program(program: PathBuf, hears: &Receiver<Heard>, teller: &Teller) {
    teller.wordless.store(true, Relaxed);
    let mut waits = VecDeque::new();
    let mut speed = 1.;
    let mut says: Option<(Child, u64)> = None;
    loop {
        let order = match &says {
            Some(_) => match hears.recv_timeout(LOOKS) {
                Ok(order) => Some(order),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => Some(Heard::Over),
            },
            None => Some(hears.recv().unwrap_or(Heard::Over)),
        };
        // The newest of what it was asked counts.
        if let Some(order) = order.and_then(|order| hears.try_iter().last().or(Some(order))) {
            if let Some((mut child, _)) = says.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
            match order {
                Heard::Say(all, fast) => (waits, speed) = (all.into(), fast),
                Heard::Stop | Heard::Says(..) => waits.clear(),
                Heard::Over => return,
            }
        }
        if let Some((child, n)) = &mut says {
            match child.try_wait() {
                Ok(None) => continue,
                Ok(Some(status)) if status.success() => teller.tell(Told::Said(*n)),
                _ => {
                    waits.clear();
                    teller.tell(Told::Failed(*n, format!("{} could not", program.display())));
                }
            }
            says = None;
        }
        let Some(sentence): Option<Sentence> = waits.pop_front() else { continue };
        match begun(&program, &sentence, speed) {
            Ok(child) => {
                teller.tell(Told::Began(sentence.n));
                says = Some((child, sentence.n));
            }
            Err(why) => {
                waits.clear();
                teller.tell(Told::Failed(sentence.n, why.to_string()));
            }
        }
    }
}

fn begun(program: &PathBuf, sentence: &Sentence, speed: f64) -> std::io::Result<Child> {
    let mut command = Command::new(program);
    command.args(["--stdin", "-b", "1", "-s", &format!("{:.0}", WORDS * speed)]);
    if let Some(language) = sentence.language {
        command.args(["-v", language]);
    }
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    if let Some(mut words) = child.stdin.take() {
        // One that ended already has its own status for that.
        let _ = words.write_all(sentence.text.as_bytes());
    }
    Ok(child)
}

#[cfg(test)]
mod tests;

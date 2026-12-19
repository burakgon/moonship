//! The helper program, `moonship-hear`, held by the process that hears:
//! one at a time on a computer, with one model loaded, let go after five
//! minutes of rest. Its lines are those of `hear/moonship-hear.cpp`.
use super::{helper, model, path, SILENCE};
use crate::chat::js::J;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// What the helper tells while one is heard.
#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    /// Words that will not change, each piece with the space it needs
    /// before it, and the tentative words that replace those before.
    Words { settled: String, tentative: String },
    /// This computer cannot hear again fast enough: words come only when a
    /// stretch ends, and at the stop.
    Slow,
    Done { cancelled: bool },
    Error(String),
}

struct Held {
    id: &'static str,
    file: PathBuf,
    backend: String,
    child: Child,
    input: ChildStdin,
    // Apart from the rest: one waits on it while another sends sound.
    lines: Arc<Mutex<Receiver<String>>>,
    busy: bool,
    rested: Instant,
}

static HELD: Mutex<Option<Held>> = Mutex::new(None);
/// The model being loaded now, outside `HELD`: a load takes up to minutes,
/// and nothing that asks of the helper waits for it. A delete of that
/// model clears it, and the load is let go as it ends. Taken after `HELD`.
static LOADING: Mutex<Option<PathBuf>> = Mutex::new(None);
const REST: Duration = Duration::from_secs(5 * 60);

fn held() -> MutexGuard<'static, Option<Held>> {
    HELD.lock().unwrap_or_else(PoisonError::into_inner)
}

fn loading() -> MutexGuard<'static, Option<PathBuf>> {
    LOADING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The model loaded now, and what it runs on.
pub fn loaded() -> (String, String) {
    let mut slot = held();
    let Some(h) = slot.as_mut() else { return (String::new(), String::new()) };
    if alive(h) { (h.id.to_owned(), h.backend.clone()) } else { (String::new(), String::new()) }
}

fn alive(h: &mut Held) -> bool {
    matches!(h.child.try_wait(), Ok(None))
}

/// Tells the helper to go, and waits for it on a thread of its own: no
/// one who lets it go waits, the window least of all.
fn end(mut h: Held) {
    let _ = h.input.write_all(b"quit\n");
    let _ = h.input.flush();
    let _ = std::thread::Builder::new().name("hear-end".into()).spawn(move || {
        for _ in 0..100 {
            if !alive(&mut h) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = h.child.kill();
        let _ = h.child.wait();
    });
}

/// Lets the helper go now, unless someone is being heard.
pub fn unload() {
    let mut slot = held();
    if slot.as_ref().is_some_and(|h| !h.busy)
        && let Some(h) = slot.take()
    {
        end(h);
    }
}

/// Lets the helper go if it holds the file at `done`, also mid-hearing
/// (the hearing then ends with "The program that hears stopped."), and
/// lets a load of it go as it ends: the model is being deleted. Answers at
/// once.
pub(super) fn unload_if(done: &Path) {
    let mut slot = held();
    if slot.as_ref().is_some_and(|h| h.file == done)
        && let Some(h) = slot.take()
    {
        end(h);
    }
    let mut load = loading();
    if load.as_deref() == Some(done) {
        *load = None;
    }
}

/// A line from the helper within `wait`, as JSON.
fn line(lines: &Receiver<String>, wait: Duration) -> Result<J, String> {
    match lines.recv_timeout(wait) {
        Ok(text) => J::parse_agent(&text).ok_or_else(|| "The program that hears said something Moonship cannot read.".to_owned()),
        Err(RecvTimeoutError::Timeout) => Err("The program that hears did not answer in time.".into()),
        Err(RecvTimeoutError::Disconnected) => Err("The program that hears stopped.".into()),
    }
}

/// Waits for the line that has `key`; an error line is the error.
fn until(lines: &Receiver<String>, key: &str, wait: Duration) -> Result<J, String> {
    let deadline = Instant::now() + wait;
    loop {
        let said = line(lines, deadline.saturating_duration_since(Instant::now()))?;
        if let Some(error) = said.str("error") {
            return Err(error.to_owned());
        }
        if said.get(key).is_some() {
            return Ok(said);
        }
    }
}

fn start(id: &'static str, file: &Path, silence: &Path) -> Result<Held, String> {
    let program = helper().ok_or("This Moonship has no program to hear with a model on this computer.")?;
    // Nothing of this process's environment: only the two files it is told.
    let mut child = Command::new(&program)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("The program that hears could not start: {e}"))?;
    let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        return Err("The program that hears could not start.".into());
    };
    let (send, lines) = mpsc::channel();
    std::thread::Builder::new()
        .name("hear".into())
        .spawn(move || {
            for text in BufReader::new(output).lines().map_while(Result::ok) {
                if send.send(text).is_err() {
                    break;
                }
            }
        })
        .map_err(|e| e.to_string())?;
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().clamp(1, 8));
    let told = writeln!(input, "load {threads} {}", file.display()).and_then(|()| input.flush());
    let loaded = told.map_err(|e| e.to_string()).and_then(|()| until(&lines, "loaded", Duration::from_secs(180)));
    let loaded = match loaded {
        Ok(loaded) => loaded,
        Err(why) => {
            let _ = child.kill();
            return Err(match child.wait() {
                Ok(status) => stopped(status).unwrap_or(why),
                Err(_) => why,
            });
        }
    };
    let backend = loaded.get("loaded").and_then(|l| l.str("backend")).unwrap_or("cpu").to_owned();
    let told = writeln!(input, "vad {}", silence.display()).and_then(|()| input.flush());
    let vad = told.map_err(|e| e.to_string()).and_then(|()| until(&lines, "vad", Duration::from_secs(30)));
    let held = Held { id, file: file.to_owned(), backend, child, input, lines: Arc::new(Mutex::new(lines)), busy: false, rested: Instant::now() };
    if let Err(why) = vad {
        end(held);
        return Err(why);
    }
    rest_keeper();
    Ok(held)
}

/// Why the helper ended before it answered, where the system says.
fn stopped(status: std::process::ExitStatus) -> Option<String> {
    use std::os::unix::process::ExitStatusExt;
    match status.signal() {
        // An instruction the processor does not have: the Linux helper is
        // built for processors with AVX2.
        Some(4) => Some("This computer's processor lacks AVX2, which hearing with a model needs.".into()),
        Some(_) => Some("The program that hears stopped.".into()),
        None => None,
    }
}

/// A thread, started once, that lets a rested helper go.
fn rest_keeper() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new().name("hear-rest".into()).spawn(|| {
            loop {
                std::thread::sleep(Duration::from_secs(30));
                let mut slot = held();
                let rested = slot.as_ref().is_some_and(|h| !h.busy && h.rested.elapsed() >= REST);
                if rested && let Some(h) = slot.take() {
                    end(h);
                }
            }
        });
    });
}

/// One person heard: sound goes in with `send`, words come from `next`.
pub struct Listening {
    finished: bool,
    lines: Arc<Mutex<Receiver<String>>>,
}

/// Begins hearing with a downloaded model: `language` is `auto` or a code
/// Whisper knows; `translate` turns any language into English words.
pub fn listen(id: &str, language: &str, translate: bool) -> Result<Listening, String> {
    let model = model(id).filter(|m| m.id != SILENCE.id).ok_or("No such model.")?;
    let file = path(model).ok_or_else(|| format!("{} is not downloaded on this computer.", model.name))?;
    let silence = path(&SILENCE).ok_or("The silence detector is not downloaded: download the model again.")?;
    if language.is_empty() || language.len() > 8 || !language.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') {
        return Err("Whisper does not know that language.".into());
    }
    let busy = "Moonship is already hearing someone on this computer.";
    let fresh = {
        let mut slot = held();
        if slot.as_ref().is_some_and(|h| h.busy) || loading().is_some() {
            return Err(busy.into());
        }
        let fresh = match slot.as_mut() {
            Some(h) => h.id != model.id || !alive(h),
            None => true,
        };
        if fresh {
            if let Some(old) = slot.take() {
                end(old);
            }
            *loading() = Some(file.clone());
        }
        fresh
    };
    let mut slot = if fresh {
        // The load, with nothing held: a delete meanwhile answers at once.
        let made = start(model.id, &file, &silence);
        let mut slot = held();
        let wanted = loading().take().as_deref() == Some(file.as_path());
        match made {
            Err(why) => return Err(why),
            Ok(h) if !wanted => {
                end(h);
                return Err(format!("{} was deleted while it loaded.", model.name));
            }
            Ok(h) => *slot = Some(h),
        }
        slot
    } else {
        held()
    };
    let Some(h) = slot.as_mut() else { return Err("The program that hears stopped.".into()) };
    let lines = h.lines.clone();
    let started = {
        let lines = lines.lock().unwrap_or_else(PoisonError::into_inner);
        // Anything a hearing before left unread.
        while lines.try_recv().is_ok() {}
        let told = writeln!(h.input, "start {language} {}", u8::from(translate)).and_then(|()| h.input.flush());
        told.map_err(|e| e.to_string()).and_then(|()| until(&lines, "started", Duration::from_secs(10)))
    };
    if let Err(why) = started {
        if let Some(h) = slot.take() {
            end(h);
        }
        return Err(why);
    }
    h.busy = true;
    Ok(Listening { finished: false, lines })
}

/// What the helper runs on: `metal`, `vulkan` or `cpu`.
pub fn backend() -> String {
    loaded().1
}

impl Listening {
    /// Sound: 16 kHz, one channel.
    pub fn send(&mut self, samples: &[f32]) -> Result<(), String> {
        let mut slot = held();
        let h = slot.as_mut().filter(|h| h.busy).ok_or("The program that hears stopped.")?;
        for piece in samples.chunks(65536) {
            let mut bytes = Vec::with_capacity(piece.len() * 4 + 24);
            bytes.extend_from_slice(format!("chunk {}\n", piece.len() * 4).as_bytes());
            for sample in piece {
                bytes.extend_from_slice(&sample.to_le_bytes());
            }
            h.input.write_all(&bytes).map_err(|_| "The program that hears stopped.".to_owned())?;
        }
        h.input.flush().map_err(|_| "The program that hears stopped.".to_owned())
    }

    /// No more sound: what is left is heard, then `Done`.
    pub fn stop(&mut self) {
        self.say("stop");
    }

    /// No more sound and no more words: `Done` comes at once.
    pub fn cancel(&mut self) {
        self.say("cancel");
    }

    fn say(&mut self, word: &str) {
        if let Some(h) = held().as_mut().filter(|h| h.busy) {
            let _ = writeln!(h.input, "{word}").and_then(|()| h.input.flush());
        }
    }

    /// What is heard next, within `wait`; None when nothing came in it.
    pub fn next(&mut self, wait: Duration) -> Option<Heard> {
        if self.finished {
            return None;
        }
        let said = match self.lines.lock().unwrap_or_else(PoisonError::into_inner).recv_timeout(wait) {
            Ok(text) => J::parse_agent(&text),
            Err(RecvTimeoutError::Timeout) => return None,
            Err(RecvTimeoutError::Disconnected) => None,
        };
        let heard = match said {
            None => Heard::Error("The program that hears stopped.".into()),
            Some(j) => {
                if let Some(words) = j.get("heard") {
                    Heard::Words { settled: words.str("settled").unwrap_or_default().to_owned(), tentative: words.str("tentative").unwrap_or_default().to_owned() }
                } else if j.get("slow").is_some() {
                    Heard::Slow
                } else if let Some(done) = j.get("done") {
                    Heard::Done { cancelled: done.flag("cancelled") }
                } else {
                    Heard::Error(j.str("error").unwrap_or("The program that hears said something Moonship cannot read.").to_owned())
                }
            }
        };
        if matches!(heard, Heard::Done { .. } | Heard::Error(_)) {
            self.finished = true;
            let mut slot = held();
            if matches!(heard, Heard::Error(_)) {
                if let Some(h) = slot.take() {
                    end(h);
                }
            } else if let Some(h) = slot.as_mut() {
                h.busy = false;
                h.rested = Instant::now();
            }
        }
        Some(heard)
    }
}

impl Drop for Listening {
    // One let go mid-hearing is cancelled, and its end read, so that the
    // next hearing begins clean.
    fn drop(&mut self) {
        if self.finished {
            return;
        }
        self.cancel();
        let deadline = Instant::now() + Duration::from_secs(3);
        while !self.finished && Instant::now() < deadline {
            self.next(Duration::from_millis(200));
        }
        if !self.finished
            && let Some(h) = held().take()
        {
            end(h);
        }
    }
}

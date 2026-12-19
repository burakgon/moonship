//! Hearing for another computer: its bridge's host serves `Request::Hear`
//! here (`serve`), and the window there asks with `ask` and `Remote`, over
//! a stream of its connection. The words are those of WIRE.md.
use super::Heard;
use crate::chat::js::J;
use crate::wire::{self, Reply, Request};
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::Duration;

/// The most sound one frame carries.
pub const MOST_SOUND: usize = 1 << 20;

fn reply(stream: &mut UnixStream, reply: Reply) -> bool {
    stream.write_all(&reply.encode()).is_ok()
}

fn text(stream: &mut UnixStream, j: J) -> bool {
    reply(stream, Reply::Text { text: j.text() })
}

/// Serves one `Request::Hear` on `stream` in a thread of its own.
pub fn serve(mut stream: UnixStream, words: Vec<String>) {
    let _ = std::thread::Builder::new().name("hear-serve".into()).spawn(move || {
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        match words.as_slice() {
            ["listen", id, language, translate] => hearing(stream, id, language, *translate == "1"),
            words => {
                let answer = super::answer(words).map_or_else(|reason| Reply::Failed { reason }, |text| Reply::Text { text });
                reply(&mut stream, answer);
            }
        }
    });
}

fn hearing(mut stream: UnixStream, id: &str, language: &str, translate: bool) {
    let mut listening = match super::listen(id, language, translate) {
        Ok(listening) => listening,
        Err(why) => {
            text(&mut stream, J::obj().with("error", why));
            return;
        }
    };
    let backend = super::listen::backend();
    if !text(&mut stream, J::obj().with("listening", J::obj().with("backend", backend))) {
        return;
    }
    // What the window sends comes in on a thread of its own, so that
    // words go out while sound comes in.
    let Ok(mut incoming) = stream.try_clone() else { return };
    let (said, told) = mpsc::channel::<Option<Vec<f32>>>();
    let _ = std::thread::Builder::new().name("hear-in".into()).spawn(move || {
        loop {
            let Ok(frame) = wire::receive(&mut incoming, MOST_SOUND + 64) else {
                // The window went: what was heard is let go.
                let _ = said.send(None);
                return;
            };
            match Request::decode(&frame) {
                Some(Request::HearSound(bytes)) if bytes.is_empty() => {
                    let _ = said.send(Some(Vec::new()));
                }
                Some(Request::HearSound(bytes)) => {
                    let samples = bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
                    if said.send(Some(samples)).is_err() {
                        return;
                    }
                }
                _ => {
                    let _ = said.send(None);
                    return;
                }
            }
        }
    });
    let mut stopping = false;
    loop {
        // Sound first, as it comes; then what is heard.
        loop {
            match told.try_recv() {
                Ok(Some(samples)) if samples.is_empty() => {
                    if !stopping {
                        listening.stop();
                        stopping = true;
                    }
                }
                Ok(Some(samples)) => {
                    if !stopping && listening.send(&samples).is_err() {
                        break;
                    }
                }
                Ok(None) | Err(mpsc::TryRecvError::Disconnected) => {
                    if !stopping {
                        listening.cancel();
                        stopping = true;
                    }
                    break;
                }
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        let Some(heard) = listening.next(Duration::from_millis(30)) else { continue };
        let j = match &heard {
            Heard::Words { settled, tentative } => J::obj().with("heard", J::obj().with("settled", settled.as_str()).with("tentative", tentative.as_str())),
            Heard::Slow => J::obj().with("slow", true),
            Heard::Done { cancelled } => J::obj().with("done", J::obj().with("cancelled", *cancelled)),
            Heard::Error(why) => J::obj().with("error", why.as_str()),
        };
        let sent = text(&mut stream, j);
        if matches!(heard, Heard::Done { .. } | Heard::Error(_)) {
            return;
        }
        if !sent {
            listening.cancel();
            stopping = true;
        }
    }
}

// The window's voice rows (part `voice`) ask with these.
/// A request but `listen` to the computer at the other end of `stream`:
/// its JSON, or why not. An older Moonship there is said to be older.
#[allow(dead_code)]
pub fn ask(stream: &mut UnixStream, words: &[&str]) -> Result<String, String> {
    stream.set_read_timeout(Some(Duration::from_secs(20))).map_err(|e| e.to_string())?;
    wire::send(stream, &Request::Hear(words.iter().map(|w| (*w).to_owned()).collect()).encode()).map_err(|e| e.to_string())?;
    let frame = wire::receive(stream, wire::MAX_FRAME).map_err(|e| e.to_string())?;
    match Reply::decode(&frame) {
        Some(Reply::Text { text }) => Ok(text),
        Some(Reply::Failed { reason }) => Err(older(reason)),
        _ => Err("That computer's answer could not be read.".into()),
    }
}

/// A Core or host before 0.30 does not know the request.
#[allow(dead_code)]
fn older(reason: String) -> String {
    if reason == "malformed request" || reason.starts_with("hearing is served") {
        "That computer's Moonship is older: it cannot hear with a model of its own.".into()
    } else {
        reason
    }
}

/// One person heard by the computer at the other end of a stream.
#[allow(dead_code)]
pub struct Remote {
    stream: UnixStream,
    /// What it runs on, as it said.
    pub backend: String,
    heard: mpsc::Receiver<Heard>,
    done: bool,
}

#[allow(dead_code)]
impl Remote {
    /// Begins: answered once the model there is loaded.
    pub fn begin(mut stream: UnixStream, id: &str, language: &str, translate: bool) -> Result<Remote, String> {
        stream.set_read_timeout(Some(Duration::from_secs(200))).map_err(|e| e.to_string())?;
        let words = vec!["listen".to_owned(), id.to_owned(), language.to_owned(), if translate { "1" } else { "0" }.to_owned()];
        wire::send(&mut stream, &Request::Hear(words).encode()).map_err(|e| e.to_string())?;
        let frame = wire::receive(&mut stream, wire::MAX_FRAME).map_err(|e| e.to_string())?;
        let j = match Reply::decode(&frame) {
            Some(Reply::Text { text }) => J::parse_agent(&text).ok_or("That computer's answer could not be read.")?,
            Some(Reply::Failed { reason }) => return Err(older(reason)),
            _ => return Err("That computer's answer could not be read.".into()),
        };
        if let Some(why) = j.str("error") {
            return Err(why.to_owned());
        }
        let backend = j.get("listening").and_then(|l| l.str("backend")).unwrap_or_default().to_owned();
        // Frames are read whole on a thread of their own: a wait that ended
        // inside one would lose the rest of the stream.
        let mut incoming = stream.try_clone().map_err(|e| e.to_string())?;
        incoming.set_read_timeout(None).map_err(|e| e.to_string())?;
        let (tell, heard) = mpsc::channel();
        std::thread::Builder::new()
            .name("hear-remote".into())
            .spawn(move || {
                loop {
                    let heard = match wire::receive(&mut incoming, wire::MAX_FRAME) {
                        Ok(frame) => match Reply::decode(&frame) {
                            Some(Reply::Text { text }) => read(&text),
                            _ => Heard::Error("That computer's answer could not be read.".into()),
                        },
                        Err(_) => Heard::Error("The connection to that computer ended.".into()),
                    };
                    let last = matches!(heard, Heard::Done { .. } | Heard::Error(_));
                    if tell.send(heard).is_err() || last {
                        return;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Remote { stream, backend, heard, done: false })
    }

    pub fn send(&mut self, samples: &[f32]) -> Result<(), String> {
        for piece in samples.chunks(MOST_SOUND / 4) {
            let bytes: Vec<u8> = piece.iter().flat_map(|s| s.to_le_bytes()).collect();
            wire::send(&mut self.stream, &Request::HearSound(bytes).encode()).map_err(|_| "The connection to that computer ended.".to_owned())?;
        }
        Ok(())
    }

    pub fn stop(&mut self) {
        let _ = wire::send(&mut self.stream, &Request::HearSound(Vec::new()).encode());
    }

    pub fn cancel(&mut self) {
        let _ = wire::send(&mut self.stream, &Request::Hear(vec!["cancel".into()]).encode());
    }

    /// What is heard next, within `wait`.
    pub fn next(&mut self, wait: Duration) -> Option<Heard> {
        if self.done {
            return None;
        }
        let heard = match self.heard.recv_timeout(wait) {
            Ok(heard) => heard,
            Err(mpsc::RecvTimeoutError::Timeout) => return None,
            Err(mpsc::RecvTimeoutError::Disconnected) => Heard::Error("The connection to that computer ended.".into()),
        };
        self.done = matches!(heard, Heard::Done { .. } | Heard::Error(_));
        Some(heard)
    }
}

/// One line of a hearing, as the helper and a host say it.
#[allow(dead_code)]
pub fn read(text: &str) -> Heard {
    let Some(j) = J::parse_agent(text) else { return Heard::Error("The answer could not be read.".into()) };
    if let Some(words) = j.get("heard") {
        Heard::Words { settled: words.str("settled").unwrap_or_default().to_owned(), tentative: words.str("tentative").unwrap_or_default().to_owned() }
    } else if j.get("slow").is_some() {
        Heard::Slow
    } else if let Some(done) = j.get("done") {
        Heard::Done { cancelled: done.flag("cancelled") }
    } else {
        Heard::Error(j.str("error").unwrap_or("The answer could not be read.").to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // What another computer says is read without a panic, whatever it is.
    #[test]
    fn a_hearing_line_is_read_whole_or_as_an_error() {
        assert_eq!(read(r#"{"heard":{"settled":" and so","tentative":" my"}}"#), Heard::Words { settled: " and so".into(), tentative: " my".into() });
        assert_eq!(read(r#"{"slow":true}"#), Heard::Slow);
        assert_eq!(read(r#"{"done":{"cancelled":true,"seconds":1.2}}"#), Heard::Done { cancelled: true });
        assert_eq!(read(r#"{"heard":7}"#), Heard::Words { settled: String::new(), tentative: String::new() });
        for odd in ["", "{", "[]", r#"{"heard":{"settled":5}}"#, "null"] {
            let _ = read(odd);
        }
        assert!(matches!(read("{}"), Heard::Error(_)));
        assert_eq!(older("malformed request".into()), "That computer's Moonship is older: it cannot hear with a model of its own.");
    }

    // A hearing that is no model's ends with its reason, on a stream as
    // another computer would get it.
    #[test]
    fn a_hearing_of_a_model_not_downloaded_says_so_and_ends() {
        let (mine, theirs) = UnixStream::pair().unwrap();
        serve(theirs, vec!["listen".into(), "no-such".into(), "en".into(), "0".into()]);
        let mut mine = mine;
        mine.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let frame = wire::receive(&mut mine, wire::MAX_FRAME).unwrap();
        let Some(Reply::Text { text }) = Reply::decode(&frame) else { panic!() };
        assert_eq!(read(&text), Heard::Error("No such model.".into()));
    }
}

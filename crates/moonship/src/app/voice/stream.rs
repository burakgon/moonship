//! Hearing with a Whisper model as one talks (the `hear` part's helper):
//! on this computer, or on another over the bridge. The microphone records
//! here; its sound goes to the model as it comes, and the words come back
//! settled and tentative, as the Mac's own recognizer gives them. The model
//! is loaded and fed on a thread of its own: the window never waits on it.

use super::Hear;
use super::ear::{Failure, Hearing, Heard};
use crate::app::connection::Connection;
use crate::hear::listen::Heard as Said;
use desktop::window::Waker;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::Duration;

/// Where the model is.
#[derive(Clone)]
pub enum Way {
    Here(String),
    There(Connection, String),
}

enum Order {
    Sound(Vec<f32>),
    Stop,
    Cancel,
}

/// What the thread tells.
enum Told {
    /// The model is there, and has what was said until now.
    Loaded,
    Words { settled: String, tentative: String },
    Slow,
    Done,
    Failed(String),
}

/// Either kind of hearing the `hear` part gives.
enum Model {
    Here(crate::hear::listen::Listening),
    There(crate::hear::over::Remote),
}

impl Model {
    /// Loads it, where it is.
    fn of(way: Way, language: &str, english: bool) -> Result<Model, String> {
        match way {
            Way::Here(id) => crate::hear::listen::listen(&id, language, english).map(Model::Here),
            Way::There(route, id) => route
                .stream(false)
                .map_err(|_| "That computer cannot be reached.".to_owned())
                .and_then(|stream| crate::hear::over::Remote::begin(stream, &id, language, english))
                .map(Model::There),
        }
    }

    /// The words of a whole recording.
    fn hears(mut self, samples: &[f32]) -> Result<String, String> {
        self.send(samples)?;
        self.stop();
        let mut words = String::new();
        loop {
            match self.next(Duration::from_secs(1)) {
                Some(Said::Words { settled, .. }) => words.push_str(&settled),
                Some(Said::Done { .. }) => return Ok(words.trim().to_owned()),
                Some(Said::Error(why)) => return Err(why),
                Some(Said::Slow) | None => {}
            }
        }
    }

    fn send(&mut self, samples: &[f32]) -> Result<(), String> {
        match self {
            Model::Here(l) => l.send(samples),
            Model::There(r) => r.send(samples),
        }
    }
    fn stop(&mut self) {
        match self {
            Model::Here(l) => l.stop(),
            Model::There(r) => r.stop(),
        }
    }
    fn cancel(&mut self) {
        match self {
            Model::Here(l) => l.cancel(),
            Model::There(r) => r.cancel(),
        }
    }
    fn next(&mut self, wait: Duration) -> Option<Said> {
        match self {
            Model::Here(l) => l.next(wait),
            Model::There(r) => r.next(wait),
        }
    }
}

/// What hears a recording that was kept, as a model that failed while one
/// talked is asked again.
pub fn again(way: Way, english: bool) -> Hear {
    Arc::new(move |wav, language, _| {
        let samples: Vec<f32> = crate::hearing::pcm(wav).map(loud).collect();
        Model::of(way.clone(), language.unwrap_or("auto"), english)?.hears(&samples)
    })
}

fn loud(sample: i16) -> f32 {
    f32::from(sample) / 32768.
}

pub struct Streamed {
    recording: Box<dyn Hearing>,
    /// All that was said: a model that fails, as one that cannot be loaded, is
    /// no reason to say it again.
    all: Vec<i16>,
    orders: Sender<Order>,
    told: Receiver<Told>,
    settled: String,
    tentative: String,
    stopped: bool,
    done: bool,
    slow: bool,
    loaded: bool,
}

impl Streamed {
    /// Begins: the model is loaded beside the window while the microphone
    /// already records; nothing said is lost meanwhile. With `english` its
    /// words are English, whatever is said.
    pub fn begin(recording: Box<dyn Hearing>, way: Way, language: Option<String>, english: bool, waker: &Waker) -> Streamed {
        let (orders, inbox) = mpsc::channel::<Order>();
        let (tell, told) = mpsc::channel::<Told>();
        let waker = waker.clone();
        let spawned = std::thread::Builder::new().name("voice-model".into()).spawn(move || {
            let language = language.unwrap_or_else(|| "auto".into());
            let mut model = match Model::of(way, &language, english) {
                Ok(model) => model,
                Err(why) => {
                    let _ = tell.send(Told::Failed(why));
                    waker.wake();
                    return;
                }
            };
            let mut ending = false;
            let _ = tell.send(Told::Loaded);
            waker.wake();
            loop {
                loop {
                    match inbox.try_recv() {
                        Ok(Order::Sound(samples)) if !ending => {
                            if let Err(why) = model.send(&samples) {
                                let _ = tell.send(Told::Failed(why));
                                waker.wake();
                                return;
                            }
                        }
                        Ok(Order::Sound(_)) => {}
                        Ok(Order::Stop) if !ending => {
                            ending = true;
                            model.stop();
                        }
                        Ok(Order::Stop) => {}
                        Ok(Order::Cancel) | Err(TryRecvError::Disconnected) => {
                            model.cancel();
                            while let Some(said) = model.next(Duration::from_millis(500)) {
                                if matches!(said, Said::Done { .. } | Said::Error(_)) {
                                    break;
                                }
                            }
                            return;
                        }
                        Err(TryRecvError::Empty) => break,
                    }
                }
                let Some(said) = model.next(Duration::from_millis(20)) else { continue };
                let told = match said {
                    Said::Words { settled, tentative } => Told::Words { settled, tentative },
                    Said::Slow => Told::Slow,
                    Said::Done { .. } => Told::Done,
                    Said::Error(why) => Told::Failed(why),
                };
                let last = matches!(told, Told::Done | Told::Failed(_));
                if tell.send(told).is_err() {
                    return;
                }
                waker.wake();
                if last {
                    return;
                }
            }
        });
        if spawned.is_err() {
            let (tell, told2) = mpsc::channel();
            let _ = tell.send(Told::Failed("Moonship could not start hearing.".into()));
            return Streamed { recording, all: Vec::new(), orders, told: told2, settled: String::new(), tentative: String::new(), stopped: false, done: false, slow: false, loaded: false };
        }
        Streamed { recording, all: Vec::new(), orders, told, settled: String::new(), tentative: String::new(), stopped: false, done: false, slow: false, loaded: false }
    }

    /// The sound recorded since last, to the model.
    fn feed(&mut self) {
        let pcm = self.recording.recorded();
        if !pcm.is_empty() {
            let _ = self.orders.send(Order::Sound(pcm.iter().copied().map(loud).collect()));
            self.all.extend(pcm);
        }
    }
}

impl Hearing for Streamed {
    fn take(&mut self) -> Vec<Heard> {
        // The recording's own moments, for its level.
        let _ = self.recording.take();
        if !self.stopped {
            self.feed();
        }
        let mut out = Vec::new();
        while let Ok(told) = self.told.try_recv() {
            match told {
                Told::Loaded => self.loaded = true,
                Told::Words { settled, tentative } => {
                    self.settled.push_str(&settled);
                    self.tentative = tentative;
                    out.push(Heard::Words { text: format!("{}{}", self.settled, self.tentative).trim().to_owned(), last: false });
                }
                Told::Slow => self.slow = true,
                Told::Done => {
                    self.done = true;
                    out.push(Heard::Words { text: std::mem::take(&mut self.settled).trim().to_owned(), last: true });
                    self.tentative.clear();
                }
                Told::Failed(why) => {
                    self.done = true;
                    out.push(Heard::Failed(Failure::Other(why)));
                }
            }
        }
        out
    }

    fn recorded(&mut self) -> Vec<i16> {
        std::mem::take(&mut self.all)
    }

    fn level(&self) -> (f32, f32, u64) {
        self.recording.level()
    }

    fn running(&self) -> bool {
        self.recording.running()
    }

    fn moved(&self) -> bool {
        self.recording.moved()
    }

    fn again(&mut self) -> Result<(), Failure> {
        Ok(())
    }

    fn finish(&mut self) {
        if !self.stopped {
            self.recording.finish();
            self.feed();
            self.stopped = true;
            let _ = self.orders.send(Order::Stop);
        }
    }

    fn cancel(&mut self) {
        self.recording.cancel();
        self.stopped = true;
        let _ = self.orders.send(Order::Cancel);
    }

    fn astray(&self) -> bool {
        self.recording.astray()
    }

    fn slow(&self) -> bool {
        self.slow
    }

    fn pending(&self) -> bool {
        !self.done
    }

    fn loading(&self) -> bool {
        !self.loaded && !self.done
    }
}

impl Drop for Streamed {
    fn drop(&mut self) {
        let _ = self.orders.send(Order::Cancel);
    }
}

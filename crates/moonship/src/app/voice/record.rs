//! Listening on Linux: the sound alone, recorded by the system's own
//! recorder (`pw-record` of PipeWire, `parec` of PulseAudio, or `arecord`
//! of ALSA), 16-bit mono at 16 kHz on its standard output, for a hearer to
//! make words of. Linux has no recognizer of the system's, so a person
//! there chooses who hears in Settings, Voice.
//!
//! `MOONSHIP_RECORDER` names a program to record with in their place, on
//! any computer: a lab's stand-in that plays a recording, so that nothing
//! asks for a microphone or hears one. `none` names no recorder at all.

use super::ear::{Access, Ear, Failure, Hearing, Heard, How, Language};
use desktop::window::Waker;
use std::io::Read;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// The recorders this computer has, the first found used.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Program {
    PipeWire,
    Pulse,
    Alsa,
    /// The program `MOONSHIP_RECORDER` names: its output is the sound.
    Given(std::path::PathBuf),
}

impl Program {
    fn name(&self) -> String {
        match self {
            Program::PipeWire => "pw-record".into(),
            Program::Pulse => "parec".into(),
            Program::Alsa => "arecord".into(),
            Program::Given(path) => path.to_string_lossy().into_owned(),
        }
    }

    /// Its arguments, recording from `microphone` or the system's own.
    fn arguments(&self, microphone: Option<&str>) -> Vec<String> {
        let mut args: Vec<String> = match self {
            Program::Given(_) => return Vec::new(),
            Program::PipeWire => ["--rate", "16000", "--channels", "1", "--format", "s16"].map(String::from).to_vec(),
            Program::Pulse => ["--raw", "--rate=16000", "--channels=1", "--format=s16le"].map(String::from).to_vec(),
            Program::Alsa => ["-q", "-t", "raw", "-f", "S16_LE", "-r", "16000", "-c", "1"].map(String::from).to_vec(),
        };
        if let Some(device) = microphone {
            match self {
                Program::PipeWire => args.extend(["--target".to_owned(), device.to_owned()]),
                Program::Pulse => args.push(format!("--device={device}")),
                Program::Alsa => args.extend(["-D".to_owned(), device.to_owned()]),
                Program::Given(_) => {}
            }
        }
        if *self == Program::PipeWire {
            args.push("-".to_owned());
        }
        args
    }

    /// PulseAudio's and PipeWire's sources that are microphones, not the
    /// sound of a speaker played back. None are known of another recorder.
    fn microphones(&self) -> Vec<(String, String)> {
        if matches!(self, Program::Alsa | Program::Given(_)) || !on_path("pactl") { Vec::new() } else { sources() }
    }

    /// Begins to record, unless it was stopped before that: its sound.
    fn record(&self, microphone: Option<&str>, shared: &Shared) -> Option<ChildStdout> {
        let mut recorder = shared.recorder.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if matches!(*recorder, Recorder::Stopped) {
            return None;
        }
        let mut child = Command::new(self.name()).args(self.arguments(microphone)).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let out = child.stdout.take();
        *recorder = Recorder::Runs(child);
        out
    }
}

/// The one of `chosen` to record from: the first that is among those
/// `there`, or the first where nobody knows which are; none where none is.
fn first<'a>(chosen: &'a [String], there: &[(String, String)]) -> Option<&'a str> {
    chosen.iter().find(|id| there.is_empty() || there.iter().any(|(of, _)| of == *id)).map(String::as_str)
}

fn on_path(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(name).is_file()))
}

#[derive(Debug)]
pub struct Recorders {
    program: Program,
}

impl Recorders {
    /// The recorder there is, if any.
    /// `MOONSHIP_RECORDER=none`, as tests of the window say it, finds none:
    /// their window is laid out as one with no talking.
    pub fn found() -> Option<Recorders> {
        match std::env::var_os("MOONSHIP_RECORDER") {
            Some(v) if v == "none" => return None,
            Some(v) => {
                let path = std::path::PathBuf::from(v);
                return (path.is_absolute() && path.is_file()).then_some(Recorders { program: Program::Given(path) });
            }
            None => {}
        }
        if !cfg!(target_os = "linux") {
            return None;
        }
        [Program::PipeWire, Program::Pulse, Program::Alsa].into_iter().find(|p| on_path(&p.name())).map(|program| Recorders { program })
    }
}

impl Ear for Recorders {
    fn access(&self) -> (Access, Access) {
        // Linux asks nothing of the person to record.
        (Access::Allowed, Access::Allowed)
    }

    fn ask(&mut self, _waker: &Waker) {}

    fn keyboard(&self) -> Vec<String> {
        Vec::new()
    }

    fn preferred(&self) -> Vec<String> {
        std::env::var("LANG").ok().map(|l| l.split('.').next().unwrap_or_default().replace('_', "-")).filter(|l| !l.is_empty() && l != "C").into_iter().collect()
    }

    fn region(&self) -> Option<String> {
        self.preferred().first().and_then(|l| l.split('-').nth(1).map(str::to_owned))
    }

    fn languages(&self) -> Box<dyn FnOnce() -> Vec<Language> + Send> {
        Box::new(Vec::new)
    }

    fn listen(&mut self, how: How<'_>, microphones: &[String], waker: &Waker) -> Result<Box<dyn Hearing>, Failure> {
        if matches!(how, How::Recognize { .. }) {
            return Err(Failure::Unavailable);
        }
        let shared = Arc::new(Shared::default());
        // With none chosen it records at once; else once the sound server
        // said which are there, which the window does not wait for.
        let begun = if microphones.is_empty() { Some(self.program.record(None, &shared).ok_or(Failure::NoMicrophone)?) } else { None };
        let (program, chosen, into, waker) = (self.program.clone(), microphones.to_vec(), shared.clone(), waker.clone());
        let recording = Recording { shared };
        let reading = std::thread::Builder::new().name("voice-record".into()).spawn(move || {
            let out = begun.or_else(|| {
                let microphone = first(&chosen, &program.microphones());
                into.astray.store(microphone.is_none(), Ordering::Release);
                program.record(microphone, &into)
            });
            if let Some(mut out) = out {
                let mut buffer = [0u8; 3200];
                let mut odd: Option<u8> = None;
                loop {
                    let n = match out.read(&mut buffer) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => n,
                    };
                    let mut bytes: Vec<u8> = odd.take().into_iter().collect();
                    bytes.extend_from_slice(buffer.get(..n).unwrap_or_default());
                    if bytes.len() % 2 == 1 {
                        odd = bytes.pop();
                    }
                    let samples: Vec<i16> = bytes.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
                    into.keep(&samples);
                    waker.wake();
                }
            }
            into.ended.store(true, Ordering::Release);
            waker.wake();
        });
        // Not begun, what records already goes with `recording`.
        reading.map_err(|_| Failure::Microphone)?;
        Ok(Box::new(recording))
    }

    fn recognizes(&self) -> bool {
        false
    }

    fn microphones(&self) -> Box<dyn FnOnce() -> Vec<(String, String)> + Send> {
        let program = self.program.clone();
        Box::new(move || program.microphones())
    }
}

/// PulseAudio's or PipeWire's sources, by `pactl`, which is given two
/// seconds: a sound server that does not answer lists none.
fn sources() -> Vec<(String, String)> {
    let Ok(mut child) = Command::new("pactl").args(["list", "sources", "short"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else { return Vec::new() };
    let mut out = child.stdout.take();
    let reading = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(out) = &mut out {
            let _ = out.read_to_string(&mut text);
        }
        text
    });
    let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < until => std::thread::sleep(std::time::Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Vec::new();
            }
        }
    }
    let text = reading.join().unwrap_or_default();
    {
        text
            .lines()
            .filter_map(|line| line.split('\t').nth(1))
            .filter(|name| !name.ends_with(".monitor"))
            .map(|name| (name.to_owned(), name.trim_start_matches("alsa_input.").replace(['_', '-', '.'], " ")))
            .collect()
    }
}

/// The recorder's program: stopped before it began, it never does.
#[derive(Default)]
enum Recorder {
    #[default]
    Waits,
    Runs(Child),
    Stopped,
}

/// What the recorder's reader and the window share.
#[derive(Default)]
struct Shared {
    recorder: Mutex<Recorder>,
    /// None of the microphones chosen is there: the system's own records.
    astray: AtomicBool,
    pcm: Mutex<Vec<i16>>,
    rms: AtomicU32,
    peak: AtomicU32,
    moments: AtomicU64,
    ended: AtomicBool,
}

/// Ten minutes at most.
const MOST: usize = 16_000 * 600;

impl Shared {
    fn keep(&self, samples: &[i16]) {
        if samples.is_empty() {
            return;
        }
        let (mut sum, mut peak) = (0f64, 0f32);
        for &s in samples {
            let v = f32::from(s) / f32::from(i16::MAX);
            sum += f64::from(v) * f64::from(v);
            peak = peak.max(v.abs());
        }
        self.rms.store((((sum / samples.len() as f64).sqrt()) as f32).to_bits(), Ordering::Release);
        self.peak.store(peak.min(1.).to_bits(), Ordering::Release);
        self.moments.fetch_add(1, Ordering::AcqRel);
        let mut pcm = self.pcm.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let room = MOST.saturating_sub(pcm.len());
        pcm.extend_from_slice(samples.get(..room.min(samples.len())).unwrap_or_default());
    }
}

struct Recording {
    shared: Arc<Shared>,
}

impl Recording {
    fn recorder(&self) -> std::sync::MutexGuard<'_, Recorder> {
        self.shared.recorder.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn stop(&mut self) {
        if let Recorder::Runs(mut child) = std::mem::replace(&mut *self.recorder(), Recorder::Stopped) {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Hearing for Recording {
    fn take(&mut self) -> Vec<Heard> {
        Vec::new()
    }

    fn level(&self) -> (f32, f32, u64) {
        let s = &self.shared;
        (f32::from_bits(s.rms.load(Ordering::Acquire)), f32::from_bits(s.peak.load(Ordering::Acquire)), s.moments.load(Ordering::Acquire))
    }

    fn running(&self) -> bool {
        matches!(*self.recorder(), Recorder::Stopped) || !self.shared.ended.load(Ordering::Acquire)
    }

    fn moved(&self) -> bool {
        false
    }

    fn astray(&self) -> bool {
        self.shared.astray.load(Ordering::Acquire)
    }

    fn again(&mut self) -> Result<(), Failure> {
        Ok(())
    }

    fn finish(&mut self) {
        self.stop();
    }

    fn cancel(&mut self) {
        self.stop();
        self.shared.pcm.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();
    }

    fn recorded(&mut self) -> Vec<i16> {
        std::mem::take(&mut *self.shared.pcm.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_microphone_that_is_there_records_and_the_first_of_all_where_nobody_knows() {
        let chosen = ["headset", "desk"].map(String::from);
        let there = |ids: &[&str]| ids.iter().map(|id| ((*id).to_owned(), String::new())).collect::<Vec<_>>();
        for (ids, records) in [(&["built-in", "desk", "headset"][..], Some("headset")), (&["built-in", "desk"], Some("desk")), (&["built-in"], None), (&[], Some("headset"))] {
            assert_eq!(first(&chosen, &there(ids)), records, "{ids:?}");
        }
        assert_eq!(first(&[], &there(&["desk"])), None, "none chosen is the system's own");
    }

    /// Stopped before the sound server said what is there, the recorder is
    /// never begun.
    #[test]
    fn a_recording_stopped_before_it_began_begins_no_recorder() {
        let shared = Arc::new(Shared::default());
        Recording { shared: shared.clone() }.stop();
        assert!(Program::Given("/bin/echo".into()).record(None, &shared).is_none());
        let shared = Arc::new(Shared::default());
        let mut heard = String::new();
        Program::Given("/bin/echo".into()).record(None, &shared).unwrap().read_to_string(&mut heard).unwrap();
        assert_eq!(heard, "\n");
    }
}

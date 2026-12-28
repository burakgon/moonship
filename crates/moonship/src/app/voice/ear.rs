//! What hears: the one small interface between talking and the
//! microphone. On a Mac, its own speech recognition on device, or the
//! sound alone for a hearer elsewhere (`desktop::speech`); on Linux the
//! sound alone, through the system's own recorder (`pw-record`, `parec` or
//! `arecord`); in a test or a lab, a stand-in that plays a script of
//! words, silence and errors, and never touches a microphone. Nothing else
//! in Moonship asks macOS about the microphone.

use desktop::window::Waker;
use std::time::{Duration, Instant};

/// What macOS lets Moonship do, as the person answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    NotAsked,
    Asking,
    Allowed,
    Refused,
    /// Not the person's to allow: a profile of the Mac forbids it.
    Restricted,
}

/// A language the Mac knows, by its identifier (`tr-TR`) and its name in
/// English; and whether it is recognized on this Mac by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language {
    pub id: String,
    pub name: String,
    pub on_device: bool,
}

/// What was heard, in the order it came.
#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    /// All that was heard since the recognizer last began, as it hears it
    /// now; `last` when it says no more of it.
    Words { text: String, last: bool },
    /// It stopped for this.
    Failed(Failure),
}

/// Why listening stopped, or could not begin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The Mac does not recognize this language by itself.
    Language(String),
    /// Speech recognition cannot be used now: Siri and Dictation are off,
    /// or the recognizer is busy.
    Unavailable,
    /// The microphone would not give sound.
    Microphone,
    /// No microphone is connected at all.
    NoMicrophone,
    /// macOS stopped listening: the microphone changed or went.
    Moved,
    /// Nothing was said that it could make words of.
    NoSpeech,
    /// Anything else, as the recognizer says it.
    Other(String),
}

/// The recognizer as a window uses it: what it may do, and listening.
pub trait Ear {
    /// The microphone's access, and speech recognition's.
    fn access(&self) -> (Access, Access);
    /// Asks the person, through macOS, for the first of the two not yet
    /// asked; `waker` wakes the window once they answered.
    fn ask(&mut self, waker: &Waker);
    /// The languages of the keyboard in use (`tr`).
    fn keyboard(&self) -> Vec<String>;
    /// The languages the person prefers, the first first (`en-TR`).
    fn preferred(&self) -> Vec<String>;
    /// The person's region (`TR`).
    fn region(&self) -> Option<String>;
    /// The languages the Mac knows. Slow: a window asks beside itself.
    fn languages(&self) -> Box<dyn FnOnce() -> Vec<Language> + Send>;
    /// Begins to listen: to recognize in a language, told the person's own
    /// words; or to record alone. Of the `microphones` chosen the first that
    /// is connected hears; where none is, the system's own does
    /// ([`Hearing::astray`]).
    fn listen(&mut self, how: How<'_>, microphones: &[String], waker: &Waker) -> Result<Box<dyn Hearing>, Failure>;
    /// Whether it recognizes by itself here (the Mac's own recognizer).
    fn recognizes(&self) -> bool;
    /// What lists the microphones there are, an id and a name, the
    /// system's own first: run beside the window.
    fn microphones(&self) -> Box<dyn FnOnce() -> Vec<(String, String)> + Send>;
}

/// What listening is for.
#[derive(Debug, Clone, Copy)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub enum How<'a> {
    Recognize { language: &'a str, words: &'a [String] },
    Record,
}

/// Listening, once begun.
pub trait Hearing {
    /// What was heard since the last time.
    fn take(&mut self) -> Vec<Heard>;
    /// How loud the last moment was (root mean square and peak, 0 to 1),
    /// and a count of the moments, which tells a new one.
    fn level(&self) -> (f32, f32, u64);
    /// Whether the microphone still gives sound.
    fn running(&self) -> bool;
    /// Whether macOS stopped it because the microphone changed or went.
    fn moved(&self) -> bool;
    /// Whether the system's own microphone hears, as none of those chosen is
    /// connected.
    fn astray(&self) -> bool {
        false
    }
    /// Hears on, after the recognizer said it heard the last of something.
    fn again(&mut self) -> Result<(), Failure>;
    /// Stops the microphone: the rest is heard to its end, as last words.
    fn finish(&mut self);
    /// Stops at once, throwing away what was heard.
    fn cancel(&mut self);
    /// What was recorded, 16 kHz mono, taken: where it records alone.
    fn recorded(&mut self) -> Vec<i16> {
        Vec::new()
    }
    /// Words come only when a stretch ends: this computer cannot hear again
    /// fast enough.
    fn slow(&self) -> bool {
        false
    }
    /// Words still on their way after the microphone stopped.
    fn pending(&self) -> bool {
        false
    }
    /// The model that is to hear is loaded still: what is said waits for it.
    fn loading(&self) -> bool {
        false
    }
}

/// The ear for this window: the stand-in where `MOONSHIP_VOICE_SCRIPT`
/// names a script; the Mac's own where it may be used (an app that says
/// why it listens); none otherwise, and none on Linux.
pub fn ear() -> Option<Box<dyn Ear>> {
    // A recorder named in the environment comes first: a lab's stand-in
    // that plays a recording.
    if std::env::var_os("MOONSHIP_RECORDER").is_some_and(|v| v != "none") {
        return recorder();
    }
    if let Some(path) = std::env::var_os("MOONSHIP_VOICE_SCRIPT") {
        return Some(Box::new(Script::new(path.into())));
    }
    mac().or_else(recorder)
}

/// The system's recorder program on Linux, or the one named.
fn recorder() -> Option<Box<dyn Ear>> {
    super::record::Recorders::found().map(|r| Box::new(r) as Box<dyn Ear>)
}

#[cfg(target_os = "macos")]
fn mac() -> Option<Box<dyn Ear>> {
    desktop::speech::ready().ok()?;
    Some(Box::new(Mac))
}

#[cfg(not(target_os = "macos"))]
fn mac() -> Option<Box<dyn Ear>> {
    None
}

/// The Mac's own recognizer.
#[cfg(target_os = "macos")]
struct Mac;

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use desktop::speech;

    pub(super) fn access(a: speech::Access) -> Access {
        match a {
            speech::Access::NotAsked => Access::NotAsked,
            speech::Access::Asking => Access::Asking,
            speech::Access::Allowed => Access::Allowed,
            speech::Access::Refused => Access::Refused,
            speech::Access::Restricted => Access::Restricted,
        }
    }

    /// What an error of the recognizer means to the person: by its domain
    /// and code, as Speech and the assistant's framework give them.
    pub(super) fn failure(domain: &str, code: isize, text: String) -> Option<Failure> {
        match (domain, code) {
            // Cancelled, by Moonship itself.
            ("kAFAssistantErrorDomain", 216 | 209 | 301) => None,
            ("kAFAssistantErrorDomain", 1110) => Some(Failure::NoSpeech),
            ("kAFAssistantErrorDomain", 1101 | 1107 | 203 | 1700) => Some(Failure::Unavailable),
            ("kLSRErrorDomain", 201 | 300) => Some(Failure::Unavailable),
            ("SFSpeechErrorDomain", 1) => Some(Failure::Unavailable),
            ("SFSpeechErrorDomain", 2) => Some(Failure::Microphone),
            _ => Some(Failure::Other(text)),
        }
    }

    /// The listener, and whether it is the system's own microphone's in
    /// place of those chosen.
    pub(super) struct Listening(pub(super) speech::Listener, pub(super) bool);

    impl Hearing for Listening {
        fn take(&mut self) -> Vec<Heard> {
            self.0
                .take()
                .into_iter()
                .filter_map(|h| match h {
                    speech::Heard::Words { text, last } => Some(Heard::Words { text, last }),
                    speech::Heard::Failed { domain, code, text } => failure(&domain, code, text).map(Heard::Failed),
                })
                .collect()
        }
        fn level(&self) -> (f32, f32, u64) {
            self.0.level()
        }
        fn running(&self) -> bool {
            self.0.running()
        }
        fn moved(&self) -> bool {
            self.0.moved()
        }
        fn astray(&self) -> bool {
            self.1
        }
        fn again(&mut self) -> Result<(), Failure> {
            self.0.again().map_err(fault)
        }
        fn finish(&mut self) {
            self.0.finish();
        }
        fn cancel(&mut self) {
            self.0.cancel();
        }
        fn recorded(&mut self) -> Vec<i16> {
            self.0.recorded()
        }
    }

    pub(super) fn fault(fault: speech::Fault) -> Failure {
        match fault {
            speech::Fault::Language(id) => Failure::Language(id),
            speech::Fault::Unavailable => Failure::Unavailable,
            speech::Fault::NoMicrophone => Failure::NoMicrophone,
            speech::Fault::Microphone(_) | speech::Fault::Absent => Failure::Microphone,
            speech::Fault::Other(why) => Failure::Other(why),
        }
    }
}

#[cfg(target_os = "macos")]
impl Ear for Mac {
    fn access(&self) -> (Access, Access) {
        (mac::access(desktop::speech::microphone()), mac::access(desktop::speech::recognition()))
    }

    fn ask(&mut self, waker: &Waker) {
        let (microphone, recognition) = self.access();
        let asked = if microphone == Access::NotAsked {
            desktop::speech::ask_microphone(waker.clone())
        } else if microphone == Access::Allowed && recognition == Access::NotAsked {
            desktop::speech::ask_recognition(waker.clone())
        } else {
            Ok(())
        };
        if let Err(why) = asked {
            eprintln!("moonship: cannot ask to listen: {why}");
        }
    }

    fn keyboard(&self) -> Vec<String> {
        desktop::speech::keyboard_languages()
    }

    fn preferred(&self) -> Vec<String> {
        desktop::speech::preferred()
    }

    fn region(&self) -> Option<String> {
        desktop::locale().and_then(|l| l.split(['_', '-']).nth(1).map(str::to_owned))
    }

    fn languages(&self) -> Box<dyn FnOnce() -> Vec<Language> + Send> {
        Box::new(|| {
            desktop::speech::languages()
                .unwrap_or_default()
                .into_iter()
                .map(|l| Language { id: l.id, name: l.name, on_device: l.on_device })
                .collect()
        })
    }

    fn listen(&mut self, how: How<'_>, microphones: &[String], waker: &Waker) -> Result<Box<dyn Hearing>, Failure> {
        let mode = match how {
            How::Recognize { language, words } => desktop::speech::Mode::Recognize { language, words },
            How::Record => desktop::speech::Mode::Record,
        };
        let there = if microphones.is_empty() { Vec::new() } else { desktop::audio::microphones() };
        for id in microphones.iter().filter(|id| there.iter().any(|one| one.id == **id)) {
            match desktop::speech::Listener::start(mode, Some(id), waker.clone()) {
                // It went a moment ago, or gives itself to nobody.
                Err(desktop::speech::Fault::Absent) => {}
                listener => return Ok(Box::new(mac::Listening(listener.map_err(mac::fault)?, false))),
            }
        }
        let listener = desktop::speech::Listener::start(mode, None, waker.clone()).map_err(mac::fault)?;
        Ok(Box::new(mac::Listening(listener, !microphones.is_empty())))
    }

    fn recognizes(&self) -> bool {
        true
    }

    fn microphones(&self) -> Box<dyn FnOnce() -> Vec<(String, String)> + Send> {
        Box::new(|| desktop::audio::microphones().into_iter().map(|m| (m.id, m.name)).collect())
    }
}

/// The stand-in: a script, read anew at each start, says what macOS
/// answers and what is heard when. Its lines (a `#` begins a comment):
///
/// ```text
/// microphone allowed | refused | restricted | ask-allow | ask-refuse
/// recognition allowed | refused | restricted | ask-allow | ask-refuse
/// keyboard tr
/// preferred en-TR tr-TR
/// region TR
/// language tr-TR Turkish (Türkiye)
/// language en-US English (United States)
/// fails language | unavailable | microphone | no-microphone
/// microphones Built-in Microphone | Studio Display Microphone
/// 0 level 0.2 0.3
/// 400 partial Fix the
/// 900 partial Fix the build
/// 1500 final Fix the build.
/// 2000 error no-speech | unavailable | microphone | <words>
/// 2500 stop | moved
/// ```
///
/// Timed lines are milliseconds after listening began; `stop` is the
/// microphone giving no more sound, `moved` macOS stopping it because the
/// microphone changed. After the last line it listens on, the level
/// as the last said, until it is finished: then the last words heard are
/// the last, a moment later.
#[derive(Debug)]
pub struct Script {
    path: std::path::PathBuf,
    /// Questions asked, and when each will be answered.
    answered: [Option<(Instant, Access)>; 2],
}

/// A timed line of a script.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Level(f32, f32),
    Partial(String),
    Final(String),
    Error(Failure),
    Stop,
    Moved,
}

/// What a script says, read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Said {
    pub microphone: Option<String>,
    pub recognition: Option<String>,
    pub keyboard: Vec<String>,
    pub preferred: Vec<String>,
    pub region: Option<String>,
    pub languages: Vec<Language>,
    pub microphones: Vec<String>,
    pub fails: Option<Failure>,
    pub steps: Vec<(Duration, Step)>,
}

/// Reads a script: a line it does not understand is left out.
pub fn read(text: &str) -> Said {
    let mut said = Said::default();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        let mut words = line.split_whitespace();
        let Some(first) = words.next() else { continue };
        let rest = |words: std::str::SplitWhitespace<'_>| words.collect::<Vec<_>>().join(" ");
        match first {
            "microphone" => said.microphone = words.next().map(str::to_owned),
            "recognition" => said.recognition = words.next().map(str::to_owned),
            "keyboard" => said.keyboard = words.map(str::to_owned).collect(),
            "preferred" => said.preferred = words.map(str::to_owned).collect(),
            "region" => said.region = words.next().map(str::to_owned),
            "language" => {
                if let Some(id) = words.next() {
                    let name = rest(words);
                    said.languages.push(Language { id: id.to_owned(), name: if name.is_empty() { id.to_owned() } else { name }, on_device: true });
                }
            }
            "fails" => said.fails = words.next().map(failure),
            "microphones" => said.microphones = rest(words).split('|').map(|m| m.trim().to_owned()).filter(|m| !m.is_empty()).collect(),
            at => {
                let Ok(ms) = at.parse::<u64>() else { continue };
                let step = match words.next() {
                    Some("level") => {
                        let mut n = || words.next().and_then(|w| w.parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(0.).clamp(0., 1.);
                        let rms = n();
                        let peak = n().max(rms);
                        Step::Level(rms, peak)
                    }
                    Some("partial") => Step::Partial(rest(words)),
                    Some("final") => Step::Final(rest(words)),
                    Some("error") => Step::Error(failure(&rest(words))),
                    Some("stop") => Step::Stop,
                    Some("moved") => Step::Moved,
                    _ => continue,
                };
                said.steps.push((Duration::from_millis(ms.min(3_600_000)), step));
            }
        }
    }
    said.steps.sort_by_key(|(at, _)| *at);
    said
}

fn failure(word: &str) -> Failure {
    match word {
        "language" => Failure::Language(String::new()),
        "unavailable" => Failure::Unavailable,
        "microphone" => Failure::Microphone,
        "no-microphone" => Failure::NoMicrophone,
        "no-speech" => Failure::NoSpeech,
        other => Failure::Other(other.to_owned()),
    }
}

/// How long the stand-in takes to answer a question, as a person would.
const ANSWERS_IN: Duration = Duration::from_millis(600);

impl Script {
    pub fn new(path: std::path::PathBuf) -> Script {
        Script { path, answered: [None, None] }
    }

    fn said(&self) -> Said {
        read(&std::fs::read_to_string(&self.path).unwrap_or_default())
    }

    /// One answer: what the script says, as if changed in System Settings;
    /// or, where it says the person is asked, what they answered.
    fn one(&self, which: usize, said: Option<&str>) -> Access {
        match said.unwrap_or("allowed") {
            "refused" => Access::Refused,
            "restricted" => Access::Restricted,
            "ask-allow" | "ask-refuse" => match self.answered[which] {
                Some((at, access)) => if Instant::now() >= at { access } else { Access::Asking },
                None => Access::NotAsked,
            },
            _ => Access::Allowed,
        }
    }
}

impl Ear for Script {
    fn access(&self) -> (Access, Access) {
        let said = self.said();
        (self.one(0, said.microphone.as_deref()), self.one(1, said.recognition.as_deref()))
    }

    fn ask(&mut self, waker: &Waker) {
        let said = self.said();
        let (microphone, recognition) = self.access();
        let which = if microphone == Access::NotAsked { 0 } else if microphone == Access::Allowed && recognition == Access::NotAsked { 1 } else { return };
        let answer = if [&said.microphone, &said.recognition][which].as_deref() == Some("ask-refuse") { Access::Refused } else { Access::Allowed };
        self.answered[which] = Some((Instant::now() + ANSWERS_IN, answer));
        waker.wake_after(ANSWERS_IN + Duration::from_millis(5));
    }

    fn keyboard(&self) -> Vec<String> {
        self.said().keyboard
    }

    fn preferred(&self) -> Vec<String> {
        self.said().preferred
    }

    fn region(&self) -> Option<String> {
        self.said().region
    }

    fn languages(&self) -> Box<dyn FnOnce() -> Vec<Language> + Send> {
        let languages = self.said().languages;
        Box::new(move || languages)
    }

    fn listen(&mut self, how: How<'_>, microphones: &[String], waker: &Waker) -> Result<Box<dyn Hearing>, Failure> {
        let said = self.said();
        if let Some(fails) = said.fails {
            return Err(match (fails, how) {
                (Failure::Language(_), How::Recognize { language, .. }) => Failure::Language(language.to_owned()),
                (other, _) => other,
            });
        }
        let astray = !microphones.is_empty() && !microphones.iter().any(|id| said.microphones.contains(id));
        let records = matches!(how, How::Record);
        Ok(Box::new(Played { steps: said.steps, began: Instant::now(), at: 0, level: (0., 0.), moments: 0, heard: String::new(), finished: None, stopped: false, moved: false, ended: false, records, astray, waker: waker.clone() }))
    }

    fn recognizes(&self) -> bool {
        self.said().recognition.as_deref() != Some("none")
    }

    fn microphones(&self) -> Box<dyn FnOnce() -> Vec<(String, String)> + Send> {
        let list: Vec<(String, String)> = self.said().microphones.into_iter().map(|m| (m.clone(), m)).collect();
        Box::new(move || list)
    }
}

/// A script being played.
struct Played {
    steps: Vec<(Duration, Step)>,
    began: Instant,
    at: usize,
    level: (f32, f32),
    moments: u64,
    heard: String,
    finished: Option<Instant>,
    stopped: bool,
    /// macOS stopped it: the microphone changed.
    moved: bool,
    ended: bool,
    /// Recording alone: what it heard is a recording, not words.
    records: bool,
    astray: bool,
    waker: Waker,
}

/// How long the stand-in takes to give the last words once finished.
const ENDS_IN: Duration = Duration::from_millis(300);

impl Hearing for Played {
    fn take(&mut self) -> Vec<Heard> {
        let now = Instant::now();
        let mut out = Vec::new();
        while !self.ended && self.finished.is_none() && let Some((at, step)) = self.steps.get(self.at) {
            // Played as the window looks: it looks often while listening.
            if self.began + *at > now {
                break;
            }
            self.at += 1;
            match step.clone() {
                Step::Level(rms, peak) => {
                    self.level = (rms, peak);
                    self.moments += 1;
                }
                Step::Partial(_) | Step::Final(_) if self.records => {}
                Step::Partial(text) => {
                    self.heard.clone_from(&text);
                    out.push(Heard::Words { text, last: false });
                }
                Step::Final(text) => {
                    self.heard.clear();
                    out.push(Heard::Words { text, last: true });
                }
                Step::Error(failure) => {
                    self.ended = true;
                    out.push(Heard::Failed(failure));
                }
                Step::Stop => self.stopped = true,
                Step::Moved => (self.stopped, self.moved) = (true, true),
            }
        }
        if let Some(at) = self.finished
            && !self.ended
            && now >= at
        {
            self.ended = true;
            out.push(Heard::Words { text: std::mem::take(&mut self.heard), last: true });
        }
        // A moment passes for the meter, as a microphone's do.
        if self.finished.is_none() && !self.stopped {
            self.moments += 1;
        }
        out
    }

    fn level(&self) -> (f32, f32, u64) {
        (self.level.0, self.level.1, self.moments)
    }

    fn running(&self) -> bool {
        !self.stopped
    }

    fn moved(&self) -> bool {
        self.moved
    }

    fn astray(&self) -> bool {
        self.astray
    }

    fn again(&mut self) -> Result<(), Failure> {
        Ok(())
    }

    fn finish(&mut self) {
        if self.finished.is_none() {
            self.finished = Some(Instant::now() + ENDS_IN);
            self.level = (0., 0.);
            self.waker.wake_after(ENDS_IN + Duration::from_millis(5));
        }
    }

    fn cancel(&mut self) {
        self.ended = true;
    }

    /// A recording as long as it listened, of the level it played: a tone
    /// where it was loud, nothing where it was quiet. A stand-in server
    /// hears it, never a person.
    fn recorded(&mut self) -> Vec<i16> {
        if !self.records {
            return Vec::new();
        }
        let ms = self.began.elapsed().as_millis().min(600_000) as usize;
        let rate = crate::hearing::RATE as usize / 1000;
        (0..ms * rate).map(|i| if (i / 800) % 2 == 0 { ((i as f32 * 0.07).sin() * 3000.) as i16 } else { 0 }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_is_read_line_by_line_and_what_it_does_not_understand_is_left_out() {
        let said = read(
            "microphone ask-allow\nrecognition refused # asked before\nkeyboard tr\nlanguage tr-TR Turkish (Türkiye)\n\
             900 partial Fix the build\n400 level 0.2\n1500 final Fix the build.\n2000 error no-speech\nnonsense\n\
             -5 partial no\n99999999999999999999 partial too late\n3000 level nan 7\n2500 stop\n",
        );
        assert_eq!(said.microphone.as_deref(), Some("ask-allow"));
        assert_eq!(said.recognition.as_deref(), Some("refused"));
        assert_eq!(said.keyboard, ["tr"]);
        assert_eq!(said.languages, [Language { id: "tr-TR".into(), name: "Turkish (Türkiye)".into(), on_device: true }]);
        let steps: Vec<_> = said.steps.iter().map(|(at, step)| (at.as_millis(), step.clone())).collect();
        assert_eq!(
            steps,
            [
                (400, Step::Level(0.2, 0.2)),
                (900, Step::Partial("Fix the build".into())),
                (1500, Step::Final("Fix the build.".into())),
                (2000, Step::Error(Failure::NoSpeech)),
                (2500, Step::Stop),
                (3000, Step::Level(0., 1.)),
            ]
        );
    }
}

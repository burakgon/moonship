//! Talking instead of typing (0.29): what is said goes into the chat's
//! field, the New Workspace page's field or a Terminal, heard by the Mac's
//! own speech recognition on this Mac alone.
//!
//! A key held talks and letting go stops; pressed short, it talks until
//! pressed again (as T3 Code's and Orca's "Auto"). The microphone in a
//! field does the same with a click or a press held. Esc throws away what
//! was said; Return finishes and, where Return sends, sends it once it
//! has landed. While it listens the words come into the field where they
//! will stand, those that may still change in a lighter ink; in a
//! Terminal they stand in a strip over it, and land at its cursor as a
//! paste, never with a Return. Nothing is sent by itself unless the
//! person chose "Send when I stop".
//!
//! macOS asks for the microphone and speech recognition the first time
//! the person talks, never before; refused, the microphone says how to
//! allow it and opens that page of System Settings.

pub mod ear;
mod paint;
pub mod words;

pub use paint::{covers, dock, room, terminal};

use crate::app::{connection::Connection, sidebar::Rect};
use desktop::window::{Key, KeyKind, Waker, modifiers};
use ear::{Access, Ear, Failure, Hearing, Heard, Language};
use std::cell::RefCell;
use std::fmt;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use words::{Meter, Settling};

/// Words being said into a field, shown at its cursor until they land:
/// `settled` bytes of them that stand, then those that may still change.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shown {
    pub text: String,
    pub settled: usize,
}

/// How the talk key works.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyMode {
    /// Held, it talks until let go; pressed short, until pressed again.
    PressOrHold,
    Hold,
    Press,
}

impl KeyMode {
    pub const ALL: [KeyMode; 3] = [KeyMode::PressOrHold, KeyMode::Hold, KeyMode::Press];

    pub fn name(self) -> &'static str {
        match self {
            KeyMode::PressOrHold => "press-or-hold",
            KeyMode::Hold => "hold",
            KeyMode::Press => "press",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            KeyMode::PressOrHold => "Press or hold",
            KeyMode::Hold => "Hold to talk",
            KeyMode::Press => "Press to start and stop",
        }
    }

    /// What it does, in a sentence.
    pub fn line(self) -> &'static str {
        match self {
            KeyMode::PressOrHold => "Hold ⇧⌘Space while you talk, or press it once to start and again to stop.",
            KeyMode::Hold => "Talk while you hold ⇧⌘Space; letting go stops.",
            KeyMode::Press => "Press ⇧⌘Space to start talking and again to stop.",
        }
    }
}

/// The settings of talking, as the settings file has them.
#[derive(Debug, Clone, PartialEq)]
pub struct Choices {
    /// Whether the key and the microphones are there at all.
    pub on: bool,
    /// `keyboard`, or a language's identifier (`tr-TR`).
    pub language: String,
    pub key: KeyMode,
    /// Whether Return is pressed for the person once the words land in a
    /// chat or on the New Workspace page.
    pub sends: bool,
    /// Seconds without speech after which listening that was pressed to
    /// start stops by itself; 0 never.
    pub silence: u32,
    /// The person's own words, as written, a comma between each.
    pub words: String,
}

pub const KEYBOARD: &str = "keyboard";
pub const SILENCES: [u32; 4] = [0, 10, 30, 60];
/// What the field of one's own words may hold.
const WORDS_MOST: usize = 2000;

impl Default for Choices {
    fn default() -> Self {
        Choices { on: true, language: KEYBOARD.into(), key: KeyMode::PressOrHold, sends: false, silence: 30, words: String::new() }
    }
}

impl Choices {
    /// Takes a line of the settings file.
    pub fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        match name {
            "voice" => {
                self.on = match value {
                    "on" => true,
                    "off" => false,
                    _ => return Err(format!("voice is on or off, not {value:?}")),
                }
            }
            "voice-language" => {
                let fine = value == KEYBOARD
                    || (2..=24).contains(&value.len()) && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') && value.chars().next().is_some_and(|c| c.is_ascii_alphabetic());
                if !fine {
                    return Err(format!("voice-language is keyboard or a language such as en-US or tr-TR, not {value:?}"));
                }
                self.language = value.replace('_', "-");
            }
            "voice-key" => {
                self.key = KeyMode::ALL.into_iter().find(|k| k.name() == value).ok_or_else(|| format!("voice-key is press-or-hold, hold or press, not {value:?}"))?;
            }
            "voice-sends" => {
                self.sends = match value {
                    "on" => true,
                    "off" => false,
                    _ => return Err(format!("voice-sends is on or off, not {value:?}")),
                }
            }
            "voice-silence" => {
                self.silence = match value {
                    "off" => 0,
                    n => match n.parse::<u32>() {
                        Ok(n) if (5..=600).contains(&n) => n,
                        _ => return Err(format!("voice-silence is off or seconds from 5 to 600, not {value:?}")),
                    },
                }
            }
            "voice-words" => {
                if value.chars().count() > WORDS_MOST {
                    return Err(format!("voice-words holds at most {WORDS_MOST} characters"));
                }
                self.words = value.into();
            }
            _ => return Err(format!("no setting called {name:?}")),
        }
        Ok(())
    }

    /// Leaves a setting as it is in `now`.
    pub fn keep(&mut self, name: &str, now: &Choices) {
        match name {
            "voice" => self.on = now.on,
            "voice-language" => self.language.clone_from(&now.language),
            "voice-key" => self.key = now.key,
            "voice-sends" => self.sends = now.sends,
            "voice-silence" => self.silence = now.silence,
            "voice-words" => self.words.clone_from(&now.words),
            _ => {}
        }
    }

    /// The person's own words, one by one.
    pub fn own(&self) -> Vec<String> {
        let mut own: Vec<String> = Vec::new();
        for word in self.words.split(',').map(str::trim).filter(|w| !w.is_empty()) {
            if !own.iter().any(|w| w.eq_ignore_ascii_case(word)) {
                own.push(word.to_owned());
            }
        }
        own
    }
}

impl fmt::Display for Choices {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        writeln!(f, "voice = {}", if self.on { "on" } else { "off" })?;
        writeln!(f, "voice-language = {}", self.language)?;
        writeln!(f, "voice-key = {}", self.key.name())?;
        writeln!(f, "voice-sends = {}", if self.sends { "on" } else { "off" })?;
        if self.silence == 0 {
            writeln!(f, "voice-silence = off")?;
        } else {
            writeln!(f, "voice-silence = {}", self.silence)?;
        }
        if self.words.is_empty() { writeln!(f, "voice-words =") } else { writeln!(f, "voice-words = {}", self.words) }
    }
}

/// The talk key: Space, held with Shift and Command. Space is the same key
/// on every layout, Turkish Q's too, and types nothing held so; macOS gives
/// Command and Space to Spotlight and Control and Space to the input
/// sources, but neither to this.
pub const KEY_CODE: u16 = 0x31;
pub const KEY_HELD: usize = modifiers::SHIFT | modifiers::COMMAND;
/// The key as the menus and the hints write it.
pub const KEY_SHOWN: &str = "⇧⌘Space";

/// How long macOS may take to say why it stopped the microphone.
const TELLS_WHY: Duration = Duration::from_millis(300);
/// How long a bar of the meter stands for.
const BAR: Duration = Duration::from_millis(50);
/// A press shorter than this talks until pressed again; a longer one was
/// held, and letting go stops (T3 Code's and Orca's 300 ms).
const HOLD: Duration = Duration::from_millis(300);
/// Listening with no words at all is let go of after this long.
const NOTHING_FOR: Duration = Duration::from_secs(12);
/// The longest one listens.
const MOST: Duration = Duration::from_secs(10 * 60);
/// How long the last words may take to come once the person stopped.
const LAST_WORDS: Duration = Duration::from_secs(3);
/// How long a note stands.
const NOTE_FOR: Duration = Duration::from_secs(4);
const NOTE_LONG: Duration = Duration::from_secs(10);

/// Where the words go.
#[derive(Clone)]
pub enum Target {
    /// The field of the chat of a Terminal, on a computer.
    Chat(Connection, u32),
    /// The New Workspace page's field.
    NewWork,
    /// A Terminal, at its cursor.
    Terminal(Connection, u32),
}

impl fmt::Debug for Target {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.word())
    }
}

impl Target {
    pub fn same(&self, other: &Target) -> bool {
        match (self, other) {
            (Target::Chat(a, x), Target::Chat(b, y)) | (Target::Terminal(a, x), Target::Terminal(b, y)) => x == y && a.same(b),
            (Target::NewWork, Target::NewWork) => true,
            _ => false,
        }
    }

    /// Whether Return there sends what is written.
    fn sends(&self) -> bool {
        !matches!(self, Target::Terminal(..))
    }

    fn word(&self) -> String {
        match self {
            Target::Chat(_, id) => format!("chat {id}"),
            Target::NewWork => "new-workspace".into(),
            Target::Terminal(_, id) => format!("terminal {id}"),
        }
    }
}

/// What a press on talking's own controls does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// The microphone in a field: talk, or stop.
    Mic,
    /// Throw away what was said.
    Cancel,
    /// Stop, and let the words land.
    Done,
    /// What a note offers: System Settings.
    Act,
}

impl Hit {
    /// What the pointer's tip says of it, as talking is.
    pub fn tip(self, listening: bool, refused: bool) -> Option<String> {
        Some(match self {
            Hit::Mic if listening => format!("Stop and keep what you said ({KEY_SHOWN})"),
            Hit::Mic if refused => "Allow the microphone in System Settings".to_owned(),
            Hit::Mic => format!("Talk instead of typing ({KEY_SHOWN})"),
            Hit::Cancel => "Throw away what you said (Esc)".to_owned(),
            Hit::Done => format!("Stop and keep what you said ({KEY_SHOWN})"),
            Hit::Act => return None,
        })
    }

    pub fn word(self) -> &'static str {
        match self {
            Hit::Mic => "mic",
            Hit::Cancel => "cancel",
            Hit::Done => "done",
            Hit::Act => "act",
        }
    }
}

/// A word about what happened, where the words would have gone.
#[derive(Debug, Clone)]
pub struct Note {
    pub text: String,
    /// Said as a problem, in its ink.
    pub warn: bool,
    /// What its button says and the page of System Settings it opens.
    pub act: Option<(&'static str, &'static str)>,
    pub target: Option<Target>,
    pub until: Instant,
}

/// The pages of System Settings a note opens.
const PRIVACY_MICROPHONE: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone";
const PRIVACY_SPEECH: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_SpeechRecognition";
const DICTATION: &str = "x-apple.systempreferences:com.apple.Keyboard-Settings.extension";
const SOUND: &str = "x-apple.systempreferences:com.apple.Sound-Settings.extension";
/// Not a page of System Settings: Moonship's own, at talking's rows.
pub const SETTINGS: &str = "moonship:settings/voice";

/// Listening, into one place.
struct Session {
    target: Target,
    hearing: Box<dyn Hearing>,
    began: Instant,
    language: String,
    /// What the recognizer already said the last of, and what it hears now.
    done: String,
    now: String,
    settling: Settling,
    meter: Meter,
    moments: u64,
    /// The key or the button held down since then: letting go stops.
    held: Option<Instant>,
    /// Return is pressed once the words land.
    then_return: bool,
    /// When words last came or changed.
    changed: Option<Instant>,
    /// When the microphone's level last changed, and the time of the
    /// meter's last bar.
    leveled: Instant,
    bar_at: Instant,
    /// The recognizer said the last of what it heard; or why it stopped.
    ended: bool,
    failure: Option<Failure>,
    /// Why the microphone stopped, said once what was heard has landed;
    /// and when it was first seen stopped.
    lost: Option<Failure>,
    stopped: Option<Instant>,
}

impl Session {
    fn heard(&self) -> String {
        match (self.done.trim(), self.now.trim()) {
            (a, "") => a.to_owned(),
            ("", b) => b.to_owned(),
            (a, b) => format!("{a} {b}"),
        }
    }
}

enum Phase {
    Idle,
    /// macOS asks the person; it listens into the target once allowed.
    Asking(Target),
    Listening(Session),
    /// Stopped; the last words are on their way since then.
    Finishing(Session, Instant),
}

/// Words to put in place, and whether Return goes after them.
#[derive(Debug, Clone)]
pub struct Landing {
    pub target: Target,
    pub text: String,
    pub then_return: bool,
}

/// What the window draws of talking now, for the fields to read as they
/// are drawn.
#[derive(Debug, Clone, Default)]
pub struct Look {
    /// Whether there is talking at all: a microphone in each field.
    pub offered: bool,
    /// The microphone may not be used: the person refused it.
    pub refused: bool,
    pub asking: bool,
    pub listening: bool,
    pub finishing: bool,
    pub bars: Vec<f32>,
    pub loud: bool,
    pub elapsed: Duration,
    /// Into the Terminal of this id, with the words heard and how much of
    /// them settled.
    pub terminal: Option<(u32, String, usize)>,
    pub note: Option<(String, bool, Option<&'static str>)>,
    pub note_terminal: Option<u32>,
    pub hover: Option<Hit>,
    pub language: String,
}

/// What the settings show of talking: whether this Mac can, the
/// language the keyboard has now, and those it recognizes by itself.
#[derive(Debug, Clone, Default)]
pub struct Known {
    pub possible: bool,
    pub keyboard: Option<String>,
    /// None until read.
    pub languages: Option<Vec<Language>>,
}

thread_local! {
    static KNOWN: RefCell<Known> = RefCell::default();
    static LOOK: RefCell<Look> = RefCell::default();
    static HITS: RefCell<Vec<(Hit, Rect)>> = const { RefCell::new(Vec::new()) };
}

/// What the settings show of talking.
pub fn known() -> Known {
    KNOWN.with(|k| k.borrow().clone())
}

/// What the window draws of talking now.
pub fn look() -> Look {
    LOOK.with(|l| l.borrow().clone())
}

/// Where a control of talking was drawn this frame.
fn drawn(hit: Hit, r: Rect) {
    HITS.with(|h| {
        let mut h = h.borrow_mut();
        if !h.iter().any(|(was, at)| *was == hit && *at == r) {
            h.push((hit, r));
        }
    });
}

/// The control of talking at a point, as last drawn; and where it is.
pub fn hit(x: f64, y: f64) -> Option<(Hit, Rect)> {
    HITS.with(|h| h.borrow().iter().rev().find(|(_, r)| r.contains(x, y)).copied())
}

/// Every control of talking drawn, for the seam.
pub fn hits() -> Vec<(Hit, Rect)> {
    HITS.with(|h| h.borrow().clone())
}

pub struct Voice {
    /// What hears; none where there is no talking.
    ear: Option<Box<dyn Ear>>,
    looked: bool,
    pub choices: Choices,
    phase: Phase,
    languages: Option<Vec<Language>>,
    reading: Option<mpsc::Receiver<Vec<Language>>>,
    pub note: Option<Note>,
    hover: Option<Hit>,
    /// Words to land, for the window.
    landing: Vec<Landing>,
    /// Pages of System Settings to open, for the window.
    opening: Vec<&'static str>,
    /// The keyboard's language as last read, and when.
    keyboard: Option<(Instant, Option<String>)>,
    /// The field words were last shown in.
    pub shown: Option<Target>,
    /// What the window last made of the key and the menu's item: whether
    /// talking is there, and the item's title.
    pub titled: Option<(bool, &'static str)>,
    /// The control the mouse went down on.
    pub pressed: Option<Hit>,
    /// What macOS lets Moonship do as last asked, and when: a frame does
    /// not ask it each time.
    access: Option<(Instant, (Access, Access))>,
    /// When the window is to be woken next for talking.
    due: Option<Instant>,
}

impl Default for Voice {
    fn default() -> Self {
        Voice { ear: None, looked: false, choices: Choices::default(), phase: Phase::Idle, languages: None, reading: None, note: None, hover: None, landing: Vec::new(), opening: Vec::new(), keyboard: None, shown: None, titled: None, pressed: None, access: None, due: None }
    }
}

impl fmt::Debug for Voice {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Voice").field("offered", &self.offered()).field("phase", &self.phase_word()).finish()
    }
}

impl Voice {
    /// Looks for what hears, once: and reads beside the window which
    /// languages it knows.
    pub fn begin(&mut self, waker: &Waker) {
        if std::mem::replace(&mut self.looked, true) {
            return;
        }
        self.ear = ear::ear();
        self.read_languages(waker);
    }

    fn read_languages(&mut self, waker: &Waker) {
        let Some(ear) = &self.ear else { return };
        if self.reading.is_some() {
            return;
        }
        let read = ear.languages();
        let (tx, rx) = mpsc::channel();
        let waker = waker.clone();
        let spawned = std::thread::Builder::new().name("voice-languages".into()).spawn(move || {
            if tx.send(read()).is_ok() {
                waker.wake();
            }
        });
        if spawned.is_ok() {
            self.reading = Some(rx);
        }
    }

    /// Whether talking is there: a Mac that can, and the person did not
    /// turn it off.
    pub fn offered(&self) -> bool {
        self.ear.is_some() && self.choices.on
    }

    /// Whether this Mac can talk at all, whatever the setting says: the
    /// settings show its rows.
    pub fn possible(&self) -> bool {
        self.ear.is_some()
    }

    pub fn busy(&self) -> bool {
        !matches!(self.phase, Phase::Idle)
    }

    pub fn listening(&self) -> bool {
        matches!(self.phase, Phase::Listening(_))
    }

    /// Where the words go, while it listens or asks.
    pub fn target(&self) -> Option<&Target> {
        match &self.phase {
            Phase::Idle => None,
            Phase::Asking(target) => Some(target),
            Phase::Listening(s) | Phase::Finishing(s, _) => Some(&s.target),
        }
    }

    /// The language the keyboard has now, by its name, as the settings
    /// say what following it means.
    pub fn keyboard_language(&self) -> Option<String> {
        let id = self.keyboards()?;
        Some(self.name_of(&id))
    }

    /// The language of the keyboard, as one the Mac recognizes.
    fn keyboards(&self) -> Option<String> {
        let ear = self.ear.as_ref()?;
        pick(&ear.keyboard(), &ear.preferred(), ear.region().as_deref(), self.languages.as_deref())
    }

    fn name_of(&self, id: &str) -> String {
        self.languages.iter().flatten().find(|l| l.id == id).map(|l| l.name.clone()).unwrap_or_else(|| id.to_owned())
    }

    /// The language to listen in: the one chosen, or the keyboard's.
    fn pick(&self) -> Option<String> {
        self.ear.as_ref()?;
        if self.choices.language != KEYBOARD {
            return Some(self.choices.language.clone());
        }
        self.keyboards()
    }

    /// What the field shows while words come into it: the target and what
    /// was heard, with how much of it has settled.
    pub fn ghost(&self, now: Instant) -> Option<(Target, Shown)> {
        match &self.phase {
            Phase::Listening(s) | Phase::Finishing(s, _) if !matches!(s.target, Target::Terminal(..)) => {
                let text = words::cleaned(&s.heard(), &s.language, &[]);
                let settled = if matches!(self.phase, Phase::Finishing(..)) { text.len() } else { settled_of(s, &text, now) };
                Some((s.target.clone(), Shown { text, settled }))
            }
            Phase::Asking(target) if !matches!(target, Target::Terminal(..)) => Some((target.clone(), Shown::default())),
            _ => self.note.as_ref().filter(|n| n.until > now).and_then(|n| n.target.clone()).filter(|t| !matches!(t, Target::Terminal(..))).map(|t| (t, Shown::default())),
        }
    }

    /// The words to land, once each.
    pub fn take_landing(&mut self) -> Vec<Landing> {
        std::mem::take(&mut self.landing)
    }

    pub fn take_opening(&mut self) -> Vec<&'static str> {
        std::mem::take(&mut self.opening)
    }

    fn say(&mut self, text: impl Into<String>, warn: bool, act: Option<(&'static str, &'static str)>, target: Option<Target>, now: Instant) {
        let until = now + if act.is_some() { NOTE_LONG } else { NOTE_FOR };
        self.note = Some(Note { text: text.into(), warn, act, target, until });
    }

    /// Begins to talk into `target`; `held` since a key or a button went
    /// down, which letting go of may stop.
    pub fn start(&mut self, target: Target, held: bool, names: &[String], waker: &Waker, now: Instant) {
        if !self.offered() || self.busy() {
            return;
        }
        self.note = None;
        let Some((microphone, recognition)) = self.ear.as_ref().map(|e| e.access()) else { return };
        self.access = Some((now, (microphone, recognition)));
        match (microphone, recognition) {
            (Access::Refused | Access::Restricted, _) => {
                let text = if microphone == Access::Restricted { "This Mac does not let apps use the microphone." } else { "Moonship may not use the microphone." };
                self.say(text, true, (microphone == Access::Refused).then_some(("Open System Settings", PRIVACY_MICROPHONE)), Some(target), now);
            }
            (Access::Allowed, Access::Refused | Access::Restricted) => {
                let text = if recognition == Access::Restricted { "This Mac does not let apps recognize speech." } else { "Moonship may not recognize speech." };
                self.say(text, true, (recognition == Access::Refused).then_some(("Open System Settings", PRIVACY_SPEECH)), Some(target), now);
            }
            (Access::Allowed, Access::Allowed) => self.listen(target, held, names, waker, now),
            _ => {
                if let Some(ear) = &mut self.ear {
                    ear.ask(waker);
                }
                self.phase = Phase::Asking(target);
            }
        }
    }

    fn listen(&mut self, target: Target, held: bool, names: &[String], waker: &Waker, now: Instant) {
        let Some(language) = self.pick() else {
            self.say("Choose a language to talk in, in Settings, Voice.", true, None, Some(target), now);
            return;
        };
        let mut own = self.choices.own();
        for name in names {
            if own.len() >= 100 {
                break;
            }
            if !name.trim().is_empty() && !own.iter().any(|w| w.eq_ignore_ascii_case(name.trim())) {
                own.push(name.trim().to_owned());
            }
        }
        own.truncate(100);
        let Some(ear) = &mut self.ear else { return };
        match ear.listen(&language, &own, waker) {
            Ok(hearing) => {
                self.phase = Phase::Listening(Session {
                    target,
                    hearing,
                    began: now,
                    language,
                    done: String::new(),
                    now: String::new(),
                    settling: Settling::default(),
                    meter: Meter::default(),
                    moments: 0,
                    held: held.then_some(now),
                    then_return: false,
                    changed: None,
                    leveled: now,
                    bar_at: now,
                    ended: false,
                    failure: None,
                    lost: None,
                    stopped: None,
                });
                self.tick(waker, Duration::from_millis(50), now);
            }
            Err(failure) => {
                let name = self.name_of(&language);
                self.fail(failure, &name, Some(target), now);
            }
        }
    }

    fn fail(&mut self, failure: Failure, language: &str, target: Option<Target>, now: Instant) {
        match failure {
            Failure::Language(_) => self.say(format!("Add {language} to Dictation to talk in it on this Mac."), true, Some(("Open Keyboard Settings", DICTATION)), target, now),
            Failure::Unavailable => self.say("Speech recognition is off. Turn on Dictation to talk.", true, Some(("Open Keyboard Settings", DICTATION)), target, now),
            Failure::Microphone => self.say("No sound comes from the microphone.", true, Some(("Open Sound Settings", SOUND)), target, now),
            Failure::NoMicrophone => self.say("No microphone is connected.", true, Some(("Open Sound Settings", SOUND)), target, now),
            Failure::Moved => self.say("The microphone changed. Talk again to go on.", true, None, target, now),
            Failure::NoSpeech => self.say("Nothing heard.", false, None, target, now),
            Failure::Other(why) => self.say(format!("Listening stopped: {why}"), true, None, target, now),
        }
    }

    /// Stops listening: the words land once the last of them came.
    pub fn finish(&mut self, then_return: bool, now: Instant) {
        match std::mem::replace(&mut self.phase, Phase::Idle) {
            Phase::Listening(mut s) => {
                s.then_return |= then_return && s.target.sends();
                s.hearing.finish();
                s.held = None;
                self.phase = Phase::Finishing(s, now);
            }
            Phase::Finishing(mut s, at) => {
                s.then_return |= then_return && s.target.sends();
                self.phase = Phase::Finishing(s, at);
            }
            Phase::Asking(_) | Phase::Idle => {}
        }
    }

    /// Stops listening, and throws away what was said.
    pub fn cancel(&mut self) {
        match std::mem::replace(&mut self.phase, Phase::Idle) {
            Phase::Listening(mut s) | Phase::Finishing(mut s, _) => s.hearing.cancel(),
            Phase::Asking(_) | Phase::Idle => {}
        }
        self.note = None;
    }

    /// Lands what was heard, cleaned; or says nothing was.
    fn land(&mut self, mut s: Session, now: Instant) {
        s.hearing.cancel();
        let text = words::cleaned(&s.heard(), &s.language, &self.choices.own());
        if text.trim().is_empty() {
            let spoke = s.meter.spoke.is_some();
            let name = self.name_of(&s.language);
            if spoke {
                self.say(format!("Heard sound but no words in {name}."), true, Some(("Choose Language", SETTINGS)), Some(s.target), now);
            } else {
                self.say("Nothing heard.", false, None, Some(s.target), now);
            }
            return;
        }
        let then_return = s.then_return || self.choices.sends && s.target.sends();
        self.landing.push(Landing { target: s.target, text: text.trim().to_owned(), then_return });
    }

    /// Takes what was heard and how loud it is; ends what has come to its
    /// end. Whether anything changed to draw.
    pub fn wake(&mut self, waker: &Waker, names: &[String], now: Instant) -> bool {
        let mut changed = false;
        if self.due.is_some_and(|due| due <= now) {
            self.due = None;
        }
        if let Some(reading) = &self.reading {
            match reading.try_recv() {
                Ok(list) => (self.languages, self.reading, self.keyboard, changed) = (Some(list), None, None, true),
                Err(mpsc::TryRecvError::Disconnected) => self.reading = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.note.as_ref().is_some_and(|n| n.until <= now) {
            self.note = None;
            changed = true;
        }
        match std::mem::replace(&mut self.phase, Phase::Idle) {
            Phase::Idle => {}
            Phase::Asking(target) => {
                let access = self.ear.as_ref().map(|e| e.access());
                match access {
                    Some((Access::Allowed, Access::Allowed)) => {
                        // Allowed: it listens at once, until pressed again.
                        self.listen(target, false, names, waker, now);
                        changed = true;
                    }
                    Some((Access::Allowed, Access::NotAsked)) => {
                        if let Some(ear) = &mut self.ear {
                            ear.ask(waker);
                        }
                        self.phase = Phase::Asking(target);
                    }
                    Some((Access::Asking | Access::NotAsked, _) | (_, Access::Asking)) => self.phase = Phase::Asking(target),
                    _ => {
                        // Refused now: what to do about it is said.
                        self.start(target, false, names, waker, now);
                        changed = true;
                    }
                }
            }
            Phase::Listening(mut s) => {
                // The meter moves and the time goes on: drawn each time.
                self.hear(&mut s, now);
                let ended = self.ended(&mut s, waker, now);
                match ended {
                    None => self.phase = Phase::Listening(s),
                    Some(End::Finish(note)) => {
                        s.hearing.finish();
                        s.held = None;
                        if let Some(note) = note {
                            self.say(note, false, None, Some(s.target.clone()), now);
                        }
                        self.phase = Phase::Finishing(s, now);
                    }
                    Some(End::Lost(failure)) => {
                        s.hearing.finish();
                        s.held = None;
                        s.lost = Some(failure);
                        self.phase = Phase::Finishing(s, now);
                    }
                    Some(End::Fail(failure)) => {
                        let (target, name) = (s.target.clone(), self.name_of(&s.language));
                        // What was heard lands; nothing heard, landing says so.
                        self.land(s, now);
                        if failure != Failure::NoSpeech {
                            self.fail(failure, &name, Some(target), now);
                        }
                    }
                }
                changed = true;
            }
            Phase::Finishing(mut s, since) => {
                self.hear(&mut s, now);
                let failed = s.failed_or_done();
                if failed || now.saturating_duration_since(since) >= LAST_WORDS {
                    let (lost, target, name) = (s.lost.take(), s.target.clone(), self.name_of(&s.language));
                    self.land(s, now);
                    // Why it stopped, in place of "Nothing heard".
                    if let Some(lost) = lost {
                        self.fail(lost, &name, Some(target), now);
                    }
                } else {
                    self.tick(waker, Duration::from_millis(100), now);
                    self.phase = Phase::Finishing(s, since);
                }
                changed = true;
            }
        }
        changed
    }

    /// Takes what the recognizer said and the microphone's level.
    fn hear(&mut self, s: &mut Session, now: Instant) -> bool {
        let mut changed = false;
        for heard in s.hearing.take() {
            changed = true;
            match heard {
                Heard::Words { text, last: false } => {
                    if text != s.now {
                        s.changed = Some(now);
                    }
                    s.settling.hear(&text, now);
                    s.now = text;
                }
                Heard::Words { text, last: true } => {
                    let text = text.trim().to_owned();
                    if !text.is_empty() {
                        s.done = if s.done.is_empty() { text } else { format!("{} {text}", s.done) };
                        s.changed = Some(now);
                    }
                    s.now.clear();
                    s.settling = Settling::default();
                    s.ended = true;
                }
                Heard::Failed(failure) => s.failure = Some(failure),
            }
        }
        // A bar for each twentieth of a second gone, of the level last
        // heard: none heard for a while, nothing.
        let (rms, peak, moments) = s.hearing.level();
        if moments != s.moments {
            (s.moments, s.leveled) = (moments, now);
        }
        let (rms, peak) = if now.saturating_duration_since(s.leveled) > Duration::from_millis(300) { (0., 0.) } else { (rms, peak) };
        let mut bars = 0;
        while now.saturating_duration_since(s.bar_at) >= BAR && bars < words::BARS {
            s.meter.hear(rms, peak, now);
            s.bar_at += BAR;
            bars += 1;
            changed = true;
        }
        if bars == words::BARS {
            s.bar_at = now;
        }
        changed
    }

    /// Whether listening came to an end, and how.
    fn ended(&mut self, s: &mut Session, waker: &Waker, now: Instant) -> Option<End> {
        if let Some(failure) = s.failure.take() {
            return Some(End::Fail(failure));
        }
        if std::mem::take(&mut s.ended) {
            // The recognizer said the last of what it heard; the person
            // goes on, so it hears on.
            if let Err(failure) = s.hearing.again() {
                return Some(End::Fail(failure));
            }
        }
        // macOS stopped the microphone: it changed, or went. What was
        // heard is kept, its last words recognized, as when stopped.
        if s.hearing.moved() {
            return Some(End::Lost(Failure::Moved));
        }
        // macOS stops the engine a moment before it says why: what it says
        // is waited for, briefly.
        if !s.hearing.running() {
            let since = *s.stopped.get_or_insert(now);
            if now.saturating_duration_since(since) >= TELLS_WHY {
                return Some(End::Lost(Failure::Microphone));
            }
        }
        let elapsed = now.saturating_duration_since(s.began);
        if elapsed >= MOST {
            return Some(End::Finish(Some("Stopped after ten minutes.".into())));
        }
        if s.done.is_empty() && s.now.is_empty() && s.meter.spoke.is_none() && elapsed >= NOTHING_FOR && s.held.is_none() {
            return Some(End::Fail(Failure::NoSpeech));
        }
        let silence = Duration::from_secs(u64::from(self.choices.silence));
        let last = [s.meter.spoke, s.changed].into_iter().flatten().max().unwrap_or(s.began);
        if self.choices.silence > 0 && s.held.is_none() && now.saturating_duration_since(last) >= silence {
            return Some(End::Finish(Some(format!("Stopped after {} seconds of silence.", self.choices.silence))));
        }
        // Drawn on: the meter moves and the time goes on.
        self.tick(waker, BAR, now);
        None
    }

    /// A key, before anything else has it; whether talking took it.
    /// `front` is where the keys go now, if words can go there.
    pub fn key(&mut self, key: &Key, front: Option<Target>, names: &[String], waker: &Waker, now: Instant) -> bool {
        if !self.offered() {
            return false;
        }
        let held = key.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
        let ours = key.code == KEY_CODE && held == KEY_HELD;
        match key.kind {
            Some(KeyKind::Down) if ours => {
                if !key.repeat {
                    self.press(front, names, waker, now);
                }
                true
            }
            Some(KeyKind::Up) if key.code == KEY_CODE => {
                self.release(now, false);
                false
            }
            // macOS does not tell a key let go while Command is held:
            // Command or Shift let go ends a hold.
            Some(KeyKind::Modifiers) if held & KEY_HELD != KEY_HELD => {
                self.release(now, false);
                false
            }
            Some(KeyKind::Down) if !key.composing => {
                let here = front.as_ref().zip(self.target()).is_some_and(|(a, b)| a.same(b));
                match key.code {
                    // Esc throws away what was said, and goes no further.
                    0x35 if self.busy() && here => {
                        if !key.repeat {
                            self.cancel();
                        }
                        true
                    }
                    // Return finishes: it is pressed once the words land.
                    0x24 | 0x4c if held == 0 && here && matches!(self.phase, Phase::Listening(_) | Phase::Finishing(..)) => {
                        if !key.repeat {
                            self.finish(true, now);
                        }
                        true
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    /// The menu's item: talks until chosen again, or stops.
    pub fn toggle(&mut self, front: Option<Target>, names: &[String], waker: &Waker, now: Instant) {
        match &self.phase {
            Phase::Idle => {
                if let Some(target) = front {
                    self.start(target, false, names, waker, now);
                } else {
                    self.say("Click in a chat's field or a Terminal first, then talk.", false, None, None, now);
                }
            }
            Phase::Listening(_) => self.finish(false, now),
            Phase::Asking(_) => self.cancel(),
            Phase::Finishing(..) => {}
        }
    }

    /// The field the words were for went: they are on the clipboard.
    pub fn lost(&mut self, now: Instant) {
        self.say("The field you talked into closed. What you said is on the clipboard.", false, None, None, now);
    }

    /// The key or the microphone pressed: talks, or stops.
    pub fn press(&mut self, front: Option<Target>, names: &[String], waker: &Waker, now: Instant) {
        match &self.phase {
            Phase::Idle => {
                if let Some(target) = front {
                    self.start(target, true, names, waker, now);
                }
            }
            Phase::Listening(s) if s.held.is_none() => self.finish(false, now),
            Phase::Listening(_) | Phase::Finishing(..) | Phase::Asking(_) => {}
        }
    }

    /// The key or the microphone let go: a hold stops; a short press talks
    /// on, but where only holding talks.
    pub fn release(&mut self, now: Instant, mouse: bool) {
        let Phase::Listening(s) = &mut self.phase else { return };
        let Some(since) = s.held else { return };
        // A click on the microphone talks until the next, whatever the key does.
        let mode = if mouse { KeyMode::PressOrHold } else { self.choices.key };
        let stops = match mode {
            KeyMode::Hold => true,
            KeyMode::Press => false,
            KeyMode::PressOrHold => now.saturating_duration_since(since) >= HOLD,
        };
        s.held = None;
        if stops {
            self.finish(false, now);
        }
    }

    /// The window lost the keys: a hold ends there.
    pub fn blurred(&mut self, now: Instant) {
        if let Phase::Listening(s) = &self.phase
            && s.held.is_some()
        {
            self.release(now, false);
        }
    }

    /// A press on one of talking's controls.
    pub fn hit(&mut self, hit: Hit, front: Option<Target>, names: &[String], waker: &Waker, now: Instant) {
        match hit {
            Hit::Mic => {
                self.press(front, names, waker, now);
                // Refused: the microphone opens where it is allowed.
                if let Some((_, page)) = self.note.as_ref().filter(|n| n.warn).and_then(|n| n.act).filter(|(_, page)| [PRIVACY_MICROPHONE, PRIVACY_SPEECH].contains(page)) {
                    self.opening.push(page);
                }
            }
            Hit::Cancel => self.cancel(),
            Hit::Done => self.finish(false, now),
            Hit::Act => {
                if let Some((_, page)) = self.note.take().and_then(|n| n.act) {
                    self.opening.push(page);
                }
            }
        }
    }

    pub fn hover(&mut self, hit: Option<Hit>) -> bool {
        std::mem::replace(&mut self.hover, hit) != hit
    }

    /// What the window draws of talking now: for the fields to read as
    /// they are drawn. Forgets where its controls were.
    pub fn frame(&mut self, now: Instant) -> Look {
        HITS.with(|h| h.borrow_mut().clear());
        // The keyboard's language, read again each second: the settings
        // say it.
        if self.ear.is_some() && self.keyboard.as_ref().is_none_or(|(at, _)| now.saturating_duration_since(*at) >= Duration::from_secs(1)) {
            self.keyboard = Some((now, self.keyboard_language()));
            let keyboard = self.keyboard.as_ref().and_then(|(_, k)| k.clone());
            let possible = self.possible();
            let languages = self.languages.clone();
            KNOWN.with(|k| *k.borrow_mut() = Known { possible, keyboard, languages });
        }
        if self.ear.is_some() && self.access.is_none_or(|(at, _)| now.saturating_duration_since(at) >= Duration::from_secs(2)) {
            self.access = self.ear.as_ref().map(|e| (now, e.access()));
        }
        let refused = self.access.is_some_and(|(_, access)| matches!(access, (Access::Refused, _) | (_, Access::Refused)));
        let mut look = Look { offered: self.offered(), refused, hover: self.hover, ..Look::default() };
        match &self.phase {
            Phase::Idle => {}
            Phase::Asking(_) => look.asking = true,
            Phase::Listening(s) | Phase::Finishing(s, _) => {
                look.listening = matches!(self.phase, Phase::Listening(_));
                look.finishing = !look.listening;
                look.bars.clone_from(&s.meter.bars);
                look.loud = s.meter.too_loud(now);
                look.elapsed = now.saturating_duration_since(s.began);
                look.language = self.name_of(&s.language);
                if let Target::Terminal(_, id) = s.target {
                    let text = words::cleaned(&s.heard(), &s.language, &[]);
                    let settled = if look.finishing { text.len() } else { settled_of(s, &text, now) };
                    look.terminal = Some((id, text, settled));
                }
            }
        }
        if let Some(note) = self.note.as_ref().filter(|n| n.until > now) {
            look.note = Some((note.text.clone(), note.warn, note.act.map(|(words, _)| words)));
            look.note_terminal = match note.target {
                Some(Target::Terminal(_, id)) => Some(id),
                _ => None,
            };
        }
        if matches!(self.phase, Phase::Asking(_)) && look.note.is_none() {
            look.note = Some(("macOS asks whether Moonship may hear you.".into(), false, None));
            look.note_terminal = match self.target() {
                Some(Target::Terminal(_, id)) => Some(*id),
                _ => None,
            };
        }
        LOOK.with(|l| *l.borrow_mut() = look.clone());
        look
    }

    /// Wakes the window `after` from now, unless a wake is already due by
    /// then: one wake at a time, never one for each that came.
    fn tick(&mut self, waker: &Waker, after: Duration, now: Instant) {
        let at = now + after;
        if self.due.is_some_and(|due| due > now && due <= at) {
            return;
        }
        self.due = Some(at);
        waker.wake_after(after + Duration::from_millis(2));
    }

    /// Wakes the window when talking next needs it: a note goes, a word
    /// settles.
    pub fn schedule(&mut self, waker: &Waker, now: Instant) {
        if let Some(after) = self.next_wake(now) {
            self.tick(waker, after, now);
        }
    }

    /// When the window should look again: a note goes, a word settles.
    fn next_wake(&self, now: Instant) -> Option<Duration> {
        let note = self.note.as_ref().map(|n| n.until.saturating_duration_since(now));
        let settle = match &self.phase {
            Phase::Listening(s) => s.settling.next(now),
            _ => None,
        };
        [note, settle].into_iter().flatten().min()
    }

    fn phase_word(&self) -> &'static str {
        match self.phase {
            Phase::Idle => "idle",
            Phase::Asking(_) => "asking",
            Phase::Listening(_) => "listening",
            Phase::Finishing(..) => "finishing",
        }
    }

    /// Talking in words, for the seam: `voice` lines.
    pub fn describe(&self, now: Instant, out: &mut String) {
        use std::fmt::Write as _;
        if !self.offered() {
            return;
        }
        let target = self.target().map_or_else(|| "-".to_owned(), Target::word);
        let heard = match &self.phase {
            Phase::Listening(s) | Phase::Finishing(s, _) => {
                let text = words::cleaned(&s.heard(), &s.language, &[]);
                let settled = if matches!(self.phase, Phase::Finishing(..)) { text.len() } else { settled_of(s, &text, now).min(text.len()) };
                format!("{} | {} | {}{}", s.language, s.held.map_or("pressed", |_| "held"), text.get(..settled).unwrap_or_default(), text.get(settled..).map(|rest| format!("[{rest}]")).unwrap_or_default())
            }
            _ => String::new(),
        };
        let _ = writeln!(out, "voice {} 0 0 0 0 {target} {heard}", self.phase_word());
        if let Phase::Listening(s) = &self.phase {
            let bars: Vec<String> = s.meter.bars.iter().map(|b| format!("{:.0}", b * 100.)).collect();
            let _ = writeln!(out, "voice-level 0 0 0 0 {}", bars.join(" "));
        }
        for (hit, r) in hits() {
            let _ = writeln!(out, "voice-{} {} {} {} {}", hit.word(), r.x, r.y, r.width, r.height);
        }
        if let Some(note) = self.note.as_ref().filter(|n| n.until > now) {
            let _ = writeln!(out, "voice-note 0 0 0 0 {}", note.text);
        }
    }
}

impl Session {
    fn failed_or_done(&self) -> bool {
        self.failure.is_some() || self.ended
    }
}

/// How listening came to an end.
enum End {
    /// Stops the microphone; the last words come, then land. Said why.
    Finish(Option<String>),
    /// The microphone stopped: finished as above, then said why.
    Lost(Failure),
    Fail(Failure),
}

/// How many bytes of `text`, what was heard cleaned, have settled: what
/// the recognizer said the last of, and the words of now that stood.
fn settled_of(s: &Session, text: &str, now: Instant) -> usize {
    if s.now.trim().is_empty() {
        return text.len();
    }
    // What was done stands; of what is heard now, as many words as settled.
    let done = words::cleaned(&s.done, &s.language, &[]);
    let settled_now = s.settling.settled(&s.now, now);
    let words_now = s.now.get(..settled_now).unwrap_or_default().split_whitespace().count();
    let words_done = done.split_whitespace().count();
    let count = words_done + words_now;
    let mut seen = 0;
    let mut end = 0;
    for (i, c) in text.char_indices() {
        if !c.is_whitespace() && (i == 0 || text[..i].ends_with(char::is_whitespace)) {
            seen += 1;
            if seen > count {
                return end;
            }
        }
        if !c.is_whitespace() {
            end = i + c.len_utf8();
        }
    }
    text.len()
}

/// The language to listen in when it follows the keyboard: one the Mac
/// knows of the keyboard's language (`tr`), in the person's region
/// (`TR`) or as they prefer it, else as most speak it; without the list of
/// those known yet, the same guessed.
pub fn pick(keyboard: &[String], preferred: &[String], region: Option<&str>, known: Option<&[Language]>) -> Option<String> {
    let usable = |id: &str| known.is_none_or(|known| known.iter().any(|l| l.on_device && l.id.eq_ignore_ascii_case(id)));
    let first_known = |lang: &str| known.and_then(|known| known.iter().find(|l| l.on_device && l.id.split('-').next().is_some_and(|l| l.eq_ignore_ascii_case(lang))).map(|l| l.id.clone()));
    let langs: Vec<String> = keyboard.iter().chain(preferred).map(|l| l.split(['-', '_']).next().unwrap_or_default().to_lowercase()).filter(|l| !l.is_empty()).collect();
    for lang in &langs {
        let mut candidates: Vec<String> = Vec::new();
        if let Some(region) = region {
            candidates.push(format!("{lang}-{}", region.to_uppercase()));
        }
        candidates.extend(preferred.iter().filter(|p| p.split(['-', '_']).next().is_some_and(|l| l.eq_ignore_ascii_case(lang)) && p.contains(['-', '_'])).map(|p| p.replace('_', "-")));
        candidates.push(usual(lang));
        if let Some(id) = candidates.into_iter().find(|id| usable(id)) {
            return Some(id);
        }
        if let Some(id) = first_known(lang) {
            return Some(id);
        }
    }
    None
}

/// Where a language is most spoken, as its recognizer is named.
fn usual(lang: &str) -> String {
    let region = match lang {
        "en" => "US",
        "tr" => "TR",
        "de" => "DE",
        "fr" => "FR",
        "es" => "ES",
        "it" => "IT",
        "pt" => "BR",
        "ja" => "JP",
        "zh" => "CN",
        "ko" => "KR",
        "ru" => "RU",
        "nl" => "NL",
        "sv" => "SE",
        "da" => "DK",
        "nb" | "no" => "NO",
        "fi" => "FI",
        "pl" => "PL",
        "uk" => "UA",
        "ar" => "SA",
        "he" => "IL",
        "hi" => "IN",
        "cs" => "CZ",
        "el" => "GR",
        _ => return lang.to_owned(),
    };
    format!("{lang}-{region}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(ids: &[&str]) -> Vec<Language> {
        ids.iter().map(|id| Language { id: (*id).into(), name: (*id).into(), on_device: true }).collect()
    }

    #[test]
    fn the_keyboards_language_is_heard_in_the_persons_region_or_as_most_speak_it() {
        let both = known(&["en-US", "en-GB", "tr-TR"]);
        let s = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        // A Turkish Q keyboard in Türkiye.
        assert_eq!(pick(&s(&["tr"]), &s(&["en-TR", "tr-TR"]), Some("TR"), Some(&both)).as_deref(), Some("tr-TR"));
        // An English keyboard in Türkiye: en-TR is no recognizer's.
        assert_eq!(pick(&s(&["en"]), &s(&["en-TR", "tr-TR"]), Some("TR"), Some(&both)).as_deref(), Some("en-US"));
        assert_eq!(pick(&s(&["en"]), &s(&["en-GB"]), Some("GB"), Some(&both)).as_deref(), Some("en-GB"));
        // Not known yet: guessed.
        assert_eq!(pick(&s(&["tr"]), &[], None, None).as_deref(), Some("tr-TR"));
        // A language the Mac does not have: the next it prefers.
        assert_eq!(pick(&s(&["de"]), &s(&["tr-TR"]), Some("DE"), Some(&both)).as_deref(), Some("tr-TR"));
        assert_eq!(pick(&s(&["de"]), &[], Some("DE"), Some(&both)), None);
        // Only one of a language on the Mac, whatever the region.
        assert_eq!(pick(&s(&["tr"]), &[], Some("DE"), Some(&known(&["tr-TR"]))).as_deref(), Some("tr-TR"));
    }

    #[test]
    fn the_settings_of_talking_are_read_and_written_as_the_file_has_them() {
        let mut c = Choices::default();
        assert_eq!(c.to_string(), "voice = on\nvoice-language = keyboard\nvoice-key = press-or-hold\nvoice-sends = off\nvoice-silence = 30\nvoice-words =\n");
        c.set("voice-language", "tr_TR").unwrap();
        assert_eq!(c.language, "tr-TR");
        assert!(c.set("voice-language", "../etc").is_err() && c.set("voice-language", "").is_err());
        c.set("voice-silence", "off").unwrap();
        assert_eq!(c.silence, 0);
        assert!(c.set("voice-silence", "2").is_err() && c.set("voice-silence", "-1").is_err());
        c.set("voice-words", "Moonship, moonship ,GitHub,, Claude Code").unwrap();
        assert_eq!(c.own(), ["Moonship", "GitHub", "Claude Code"]);
        assert!(c.set("voice-words", &"x".repeat(2001)).is_err());
        assert!(c.set("voice-key", "hold").is_ok() && c.key == KeyMode::Hold);
    }
}

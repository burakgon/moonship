//! Talking instead of typing: what is said goes into the chat's field, the
//! New Work page's field or a Terminal. Who hears it is the person's
//! choice (0.30): the Mac's own recognizer, which gives the words as they
//! are said; or a service with their key, their own server, or another
//! computer of theirs, given the recording once they stop.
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
pub mod english;
pub mod fields;
pub mod heard_by;
pub mod microphones;
pub mod misheard;
mod paint;
pub mod stream;
mod record;
pub mod words;

pub use paint::{SIGN, Sign, at_caret, covers, dock, room, sign, terminal};

use crate::app::{connection::Connection, menus::Command, shortcuts::{self, Chord}, sidebar::Rect, windows::Each};
use desktop::window::{Key, KeyKind, Waker, modifiers};
use ear::{Access, Ear, Failure, Hearing, Heard, How, Language};
use misheard::Words;
use std::cell::{Cell, RefCell};
use std::fmt;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};
use words::{Meter, Settling};

/// Words being said into a field, shown at its cursor until they land:
/// `settled` bytes of them that stand, then those that may still change.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shown {
    pub text: String,
    pub settled: usize,
    /// The field has no controls of talking: the level stands at its caret.
    pub at_caret: bool,
}

/// How the talk key works.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum KeyMode {
    /// Held, it talks until let go; pressed short, until pressed again.
    #[default]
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

    /// What it does with the key Start Talking has, in a sentence.
    pub fn line(self) -> String {
        match (talk_key(), self) {
            (None, _) => "Start Talking has no key. Give it one in Keyboard Shortcuts.".into(),
            (Some((key, _)), KeyMode::Press) => format!("Press {key} to start talking and again to stop."),
            (Some((key, true)), KeyMode::PressOrHold) => format!("Hold {key} while you talk, or press it once to start and again to stop."),
            (Some((key, true)), KeyMode::Hold) => format!("Talk while you hold {key}; letting go stops."),
            (Some((key, false)), _) => format!("{key} starts talking and stops it. Only {} can be held.", given_key().map(Chord::label).unwrap_or_default()),
        }
    }
}

/// The key Start Talking comes with, the one that can be held: the window
/// is told of no other as it is let go.
fn given_key() -> Option<&'static Chord> {
    shortcuts::given(Command::Talk).first()
}

/// Whether Start Talking still has it.
pub fn holds() -> bool {
    given_key().is_some_and(|key| shortcuts::now().keys(Command::Talk).contains(key))
}

/// The key that talks, as the menus write it, and whether it can be held:
/// the one Start Talking comes with where it still has that, else the first
/// a person gave it, which starts and stops; none where it has none.
pub fn talk_key() -> Option<(String, bool)> {
    if holds() {
        return Some((given_key()?.label(), true));
    }
    shortcuts::now().keys(Command::Talk).first().map(|key| (key.label(), false))
}

/// Whether a key pressed is the one that can be held.
pub fn is_held(key: &Key) -> bool {
    let held = key.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
    key.code == KEY_CODE && held == KEY_HELD && holds()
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
    /// chat or on the New Work page.
    pub sends: bool,
    /// Seconds without speech after which listening that was pressed to
    /// start stops by itself; 0 never.
    pub silence: u32,
    /// What is said in any language stands in English (0.51).
    pub english: bool,
    /// The person's own words, a line each, with how each is misheard:
    /// `Moonship = mun şip, moon ship`.
    pub words: String,
    /// Who hears: `apple`, a service's id (`openai`), `computer NAME`, or
    /// nothing chosen.
    pub hears: String,
    /// The model each hears with, `openai=gpt-transcribe`, and what a
    /// computer hears with, `@NAME=openai gpt-transcribe`, a comma between.
    pub models: String,
    /// The address of the person's own server.
    pub server: String,
    /// The microphones in the order they are used, a line each
    /// ([`microphones`]): none for the system's own.
    pub microphone: String,
    /// How the words are tidied: `off`, `fillers`, or `PROVIDER MODEL` for
    /// a model that rewrites them.
    pub tidy: String,
}

pub const KEYBOARD: &str = "keyboard";
/// The model's own guess of the language.
pub const AUTO: &str = "auto";
pub const APPLE: &str = "apple";
pub const SILENCES: [u32; 4] = [0, 10, 30, 60];
/// The longest line of one's own words.
const WORDS_MOST: usize = 2000;

impl Default for Choices {
    fn default() -> Self {
        Choices {
            on: true,
            language: KEYBOARD.into(),
            key: KeyMode::PressOrHold,
            sends: false,
            silence: 30,
            english: false,
            words: String::new(),
            hears: if cfg!(target_os = "macos") { APPLE.into() } else { String::new() },
            models: String::new(),
            server: String::new(),
            microphone: String::new(),
            tidy: "fillers".into(),
        }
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
                    || value == AUTO
                    || (2..=24).contains(&value.len()) && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') && value.chars().next().is_some_and(|c| c.is_ascii_alphabetic());
                if !fine {
                    return Err(format!("voice-language is keyboard, auto or a language such as en-US or tr-TR, not {value:?}"));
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
            "voice-english" => {
                self.english = match value {
                    "on" => true,
                    "off" => false,
                    _ => return Err(format!("voice-english is on or off, not {value:?}")),
                }
            }
            // A line of the file for each.
            "voice-words" => {
                if value.chars().count() > WORDS_MOST {
                    return Err(format!("voice-words holds at most {WORDS_MOST} characters"));
                }
                if let Some(why) = misheard::why_not(value) {
                    return Err(format!("voice-words {why}"));
                }
                if misheard::count(&self.words) + misheard::count(value) > misheard::WORDS {
                    return Err(format!("voice-words has room for {} words", misheard::WORDS));
                }
                if !self.words.is_empty() && !value.is_empty() {
                    self.words.push('\n');
                }
                self.words.push_str(value);
            }
            "voice-hears" => {
                let fine = value.is_empty()
                    || value == APPLE
                    || value == "model"
                    || crate::hearing::providers::of(value).is_some()
                    || value.strip_prefix("computer ").is_some_and(|name| !name.trim().is_empty() && name.len() <= 200);
                if !fine {
                    return Err(format!("voice-hears is apple, a service (openai, openrouter, groq, mistral, elevenlabs, grok, server) or computer NAME, not {value:?}"));
                }
                self.hears = value.into();
            }
            "voice-models" => {
                if value.len() > 4000 || value.chars().any(char::is_control) {
                    return Err("voice-models is a list of service=model, a comma between each".into());
                }
                self.models = value.into();
            }
            "voice-server" => {
                if !value.is_empty() && crate::hearing::providers::root(value).is_none() {
                    return Err(format!("voice-server is an address such as http://localhost:8000/v1, not {value:?}"));
                }
                self.server = value.into();
            }
            // A line of the file for each.
            "voice-microphone" => {
                if value.len() > 500 || value.chars().any(char::is_control) {
                    return Err("voice-microphone is the id of a microphone".into());
                }
                if self.microphone.lines().count() >= microphones::MOST {
                    return Err(format!("voice-microphone has room for {}", microphones::MOST));
                }
                if !value.is_empty() {
                    let lines = self.microphone.lines().chain([value]).collect::<Vec<_>>().join("\n");
                    self.microphone = lines;
                }
            }
            "voice-tidy" => {
                let fine = matches!(value, "off" | "fillers")
                    || value.split_once(' ').is_some_and(|(id, model)| crate::hearing::providers::of(id).is_some_and(|p| p.writes) && !model.trim().is_empty() && !model.chars().any(char::is_control));
                if !fine {
                    return Err(format!("voice-tidy is off, fillers or a service and its model, not {value:?}"));
                }
                self.tidy = value.into();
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
            "voice-english" => self.english = now.english,
            // Of its lines the others stand.
            "voice-words" | "voice-microphone" => {}
            "voice-hears" => self.hears.clone_from(&now.hears),
            "voice-models" => self.models.clone_from(&now.models),
            "voice-server" => self.server.clone_from(&now.server),
            "voice-tidy" => self.tidy.clone_from(&now.tidy),
            _ => {}
        }
    }

    /// The person's own words and, before them, those of the project they
    /// talk in.
    pub fn words_in(&self, project: &str) -> Words {
        Words::of(&[project, &self.words])
    }

    /// The model `of` (a service's id, or `@NAME` of a computer) hears
    /// with, as chosen.
    pub fn model(&self, of: &str) -> Option<String> {
        self.models.split(',').filter_map(|pair| pair.split_once('=')).find(|(id, _)| id.trim() == of).map(|(_, model)| model.trim().to_owned()).filter(|m| !m.is_empty())
    }

    /// The list of models with `of`'s set to `model`.
    pub fn with_model(&self, of: &str, model: &str) -> String {
        let mut pairs: Vec<String> = self.models.split(',').map(str::trim).filter(|pair| pair.split_once('=').is_some_and(|(id, _)| id.trim() != of) && !pair.is_empty()).map(str::to_owned).collect();
        pairs.push(format!("{of}={model}"));
        pairs.join(", ")
    }
}

impl fmt::Display for Choices {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        writeln!(f, "voice = {}", if self.on { "on" } else { "off" })?;
        writeln!(f, "voice-language = {}", self.language)?;
        // Told only where it is on.
        if self.english {
            writeln!(f, "voice-english = on")?;
        }
        writeln!(f, "voice-key = {}", self.key.name())?;
        writeln!(f, "voice-sends = {}", if self.sends { "on" } else { "off" })?;
        if self.silence == 0 {
            writeln!(f, "voice-silence = off")?;
        } else {
            writeln!(f, "voice-silence = {}", self.silence)?;
        }
        // Words and microphones have a line each.
        let all = [("voice-words", &self.words), ("voice-hears", &self.hears), ("voice-models", &self.models), ("voice-server", &self.server), ("voice-microphone", &self.microphone), ("voice-tidy", &self.tidy)];
        for (name, value) in all {
            if value.is_empty() {
                writeln!(f, "{name} =")?;
            }
            for line in value.lines() {
                writeln!(f, "{name} = {line}")?;
            }
        }
        Ok(())
    }
}

/// The talk key: Space, held with Shift and Command. Space is the same key
/// on every layout, Turkish Q's too, and types nothing held so; macOS gives
/// Command and Space to Spotlight and Control and Space to the input
/// sources, but neither to this.
pub const KEY_CODE: u16 = 0x31;
#[cfg(target_os = "macos")]
pub const KEY_HELD: usize = modifiers::SHIFT | modifiers::COMMAND;
/// On Linux Ctrl and Shift, as Command and Shift on a Mac: Linux desktops
/// leave Ctrl+Shift+Space to the window.
#[cfg(not(target_os = "macos"))]
pub const KEY_HELD: usize = modifiers::SHIFT | modifiers::CONTROL;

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

/// What a hearer elsewhere does with a recording (a WAV): the words, or
/// why not. Given the language (ISO 639-1, none for its own guess) and the
/// words to expect.
pub type Hear = Arc<dyn Fn(&[u8], Option<&str>, &[String]) -> Result<String, String> + Send + Sync>;
/// What tidies words: them rewritten, or why not.
pub type Tidy = Arc<dyn Fn(&str) -> Result<String, String> + Send + Sync>;

/// Who hears, as the window made it of the settings.
#[derive(Clone)]
pub struct Hearer {
    /// Its name, and what it hears with: `OpenAI`, `GPT Transcribe`.
    pub name: String,
    pub model: String,
    /// The Mac's own recognizer, which gives words as they are said; else
    /// what hears the recording once the person stopped.
    pub hear: Option<Hear>,
    /// A Whisper model that hears as one talks, here or on another
    /// computer.
    pub stream: Option<stream::Way>,
}

impl fmt::Debug for Hearer {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{} {}", self.name, self.model)
    }
}

impl Hearer {
    /// Its name and its model, as the field's strip says them.
    pub fn told(&self) -> String {
        if self.model.is_empty() { self.name.clone() } else { format!("{} · {}", self.name, self.model) }
    }
}

/// What tidies the words, as the window made it of the settings.
#[derive(Clone)]
pub enum Tidying {
    /// As heard: not even the fillers left out.
    Off,
    Fillers,
    /// Rewritten by a model of a service, by its name.
    Model(String, Tidy),
}

/// What may be said where one talks: the names whoever hears is told to
/// expect, each project's and workspace's; and the own words of the project
/// one is in, as its computer keeps them, a line each as the person's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Near {
    pub names: Vec<String>,
    pub words: String,
}

/// The words of one talking, for as long as it goes on.
#[derive(Debug, Clone, Default)]
struct Own {
    words: Arc<Words>,
    /// Told to whoever hears: the project's words and the person's, then the
    /// names near.
    told: Vec<String>,
    /// Whose capitals are tried first where a word was misheard.
    turkish: bool,
    /// What is heard comes in English, whatever was said.
    english: bool,
}

/// Where the words go.
#[derive(Clone)]
pub enum Target {
    /// The field of the chat of a Terminal, on a computer.
    Chat(Connection, u32),
    /// The New Work page's field, while the draft with this number is on it.
    NewWork(u64),
    /// A Terminal, at its cursor.
    Terminal(Connection, u32),
    /// Another field, by its number, and what one writes there.
    Field(u64, &'static str),
    /// What a Terminal's find bar looks for, in it or in its chat.
    Find(Connection, u32),
    /// Settings' test of the microphone: the words are said there.
    Test,
}

impl fmt::Debug for Target {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.word())
    }
}

impl Target {
    pub fn same(&self, other: &Target) -> bool {
        match (self, other) {
            (Target::Chat(a, x), Target::Chat(b, y)) | (Target::Terminal(a, x), Target::Terminal(b, y)) | (Target::Find(a, x), Target::Find(b, y)) => x == y && a.same(b),
            (Target::NewWork(a), Target::NewWork(b)) | (Target::Field(a, _), Target::Field(b, _)) => a == b,
            (Target::Test, Target::Test) => true,
            _ => false,
        }
    }

    /// Whether Return there sends what is written.
    fn sends(&self) -> bool {
        matches!(self, Target::Chat(..) | Target::NewWork(_))
    }

    fn word(&self) -> String {
        match self {
            Target::Chat(_, id) => format!("chat {id}"),
            Target::NewWork(_) => "new-workspace".into(),
            Target::Terminal(_, id) => format!("terminal {id}"),
            Target::Field(_, named) => format!("field {}", named.to_lowercase().replace(' ', "-")),
            Target::Find(_, id) => format!("find {id}"),
            Target::Test => "test".into(),
        }
    }

    /// Whether the words show in a field as they come.
    fn field(&self) -> bool {
        matches!(self, Target::Chat(..) | Target::NewWork(_)) || self.at_caret()
    }

    /// Whether the level shows at the caret there, where no controls of
    /// talking are.
    pub fn at_caret(&self) -> bool {
        matches!(self, Target::Field(..) | Target::Find(..))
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
    /// To what is talked into out of sight.
    There,
}

impl Hit {
    /// What the pointer's tip says of it, as talking is.
    pub fn tip(self, listening: bool, refused: bool) -> Option<String> {
        Some(match self {
            Hit::Mic if listening => shortcuts::hint("Stop and keep what you said", Command::Talk),
            Hit::Mic if refused => "Allow the microphone in System Settings".to_owned(),
            Hit::Mic => shortcuts::hint("Talk instead of typing", Command::Talk),
            Hit::Cancel => "Throw away what you said (Esc)".to_owned(),
            Hit::Done => shortcuts::hint("Stop and keep what you said", Command::Talk),
            Hit::Act | Hit::There => return None,
        })
    }

    pub fn word(self) -> &'static str {
        match self {
            Hit::Mic => "mic",
            Hit::Cancel => "cancel",
            Hit::Done => "done",
            Hit::Act => "act",
            Hit::There => "there",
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
/// Settings, at the language talking hears.
pub const LANGUAGE: &str = "moonship:settings/voice-language";
/// Not a page either: the recording heard again.
const RETRY: &str = "moonship:voice/retry";
/// The words as heard, in place of those a model tidied.
pub const RAW: &str = "moonship:voice/raw";
/// How long a hearer elsewhere may take, and a model for its last words since
/// it was there or told some; and how long it may take to be there.
const HEARING_MOST: Duration = Duration::from_secs(180);
const LOADS_MOST: Duration = Duration::from_secs(4 * 60);
/// What is said of a model that is loaded still, from when on.
const LOADS: &str = "Loading the model…";
const LOADS_SEEN: Duration = Duration::from_secs(1);
/// A recording shorter than this is no talking.
const SHORTEST: usize = crate::hearing::RATE as usize * 3 / 10;

/// Puts what was said in a field at its cursor, as a step of its own to undo,
/// apart from the words it would touch there. Whether there was room for it.
pub(in crate::app) fn land(editor: &mut crate::app::multiline::Editor, said: &str) -> bool {
    editor.heard = None;
    let f = &editor.field;
    let (start, end) = f.selection().unwrap_or((f.cursor, f.cursor));
    let (before, after) = (f.value.get(..start).unwrap_or_default(), f.value.get(end..).unwrap_or_default());
    let (lead, trail) = words::spacing(before, said, after);
    let said = if editor.one_line() { said.split_whitespace().collect::<Vec<_>>().join(" ") } else { said.to_owned() };
    editor.insert(&format!("{lead}{said}{trail}"))
}

/// Listening, into one place.
struct Session {
    target: Target,
    hearing: Box<dyn Hearing>,
    began: Instant,
    language: String,
    own: Own,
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
    /// What was asked for in a field waits for its words: see [`fields`].
    waits: Option<usize>,
    /// A recording of before, heard again.
    again: bool,
    /// When words last came or changed; and when the model that hears them
    /// was last seen to be loaded still.
    changed: Option<Instant>,
    loading: Option<Instant>,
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
    /// It was said that the system's own microphone hears in place of those
    /// chosen.
    astray: bool,
    /// Heard elsewhere once stopped: by whom, and its answer on its way.
    after: Option<Hearer>,
    waiting: Option<mpsc::Receiver<Result<Answered, String>>>,
    /// Its words once they came, cleaned and tidied: they land as they are.
    heard_after: Option<String>,
}

/// What a hearer elsewhere answered, tidied or not.
struct Answered {
    raw: String,
    tidied: Option<(String, String)>,
    /// Why tidying failed: the words are as heard.
    untidy: Option<String>,
}

/// A recording kept after a hearer could not hear it, to try again.
struct Kept {
    target: Target,
    wav: Arc<Vec<u8>>,
    language: String,
    then_return: bool,
    waits: Option<usize>,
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
    /// What was asked for there is done then.
    pub waits: Option<usize>,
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
    /// The model that is to hear is not there yet.
    pub loading: bool,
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
    /// Heard elsewhere once stopped: the words come then, not as one talks.
    pub after: bool,
    /// What is under way once one stopped.
    pub ending: &'static str,
}

/// What the settings show of talking: whether this Mac can, the
/// language the keyboard has now, and those it recognizes by itself.
#[derive(Debug, Clone, Default)]
pub struct Known {
    pub possible: bool,
    /// How the talk key works.
    pub key: KeyMode,
    pub keyboard: Option<String>,
    /// None until read.
    pub languages: Option<Vec<Language>>,
    /// Whether the Mac's own recognizer is here.
    pub recognizes: bool,
    pub microphones: Vec<(String, String)>,
    /// The services ready here: a key given, the server's address.
    pub ready: Vec<&'static str>,
    /// The other computers connected, by their names.
    pub computers: Vec<String>,
    /// What came of what was last done for each who may hear, by its id.
    pub checks: Vec<(String, Said)>,
    /// The microphone's test: under way, and what it heard last.
    pub testing: bool,
    pub tested: Option<String>,
    pub level: String,
    /// Who hears now.
    pub hearer: String,
    /// The models on this computer, as the `hear` part tells them.
    pub models: Models,
    /// Which services have a key: none while the keychain is asked.
    pub keyed: Option<Result<crate::hearing::Keyed, String>>,
}

impl Known {
    /// Why what was last done for one who may hear failed, if it did.
    pub fn failed(&self, id: &str) -> Option<String> {
        self.checks.iter().find(|(of, _)| of == id).and_then(|(_, said)| said.clone().err())
    }
}

/// A word under the row of one who may hear, from what was done there: how
/// it went, or why it failed.
pub type Said = Result<String, String>;

/// The Whisper models of a computer: whether it has the program to hear
/// with them, what it runs on, and each.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Models {
    pub helper: bool,
    pub backend: String,
    pub list: Vec<LocalModel>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LocalModel {
    pub id: String,
    pub name: String,
    pub about: String,
    pub size: u64,
    pub have: u64,
    /// `absent`, `downloading`, `stopped`, `ready` or `failed`.
    pub state: String,
    pub error: String,
}

impl Models {
    /// Read from what `hear models` answers.
    pub fn read(text: &str) -> Option<Models> {
        let json = crate::chat::js::J::parse(text)?;
        let n = |j: &crate::chat::js::J, k: &str| j.num(k).filter(|v| v.is_finite() && *v >= 0.).map_or(0, |v| v as u64);
        Some(Models {
            helper: json.flag("helper"),
            backend: json.str("backend").unwrap_or_default().to_owned(),
            list: json
                .arr("models")
                .iter()
                .filter_map(|m| {
                    Some(LocalModel {
                        id: m.str("id")?.to_owned(),
                        name: m.str("name").unwrap_or_default().to_owned(),
                        about: m.str("about").unwrap_or_default().to_owned(),
                        size: n(m, "size"),
                        have: n(m, "have"),
                        state: m.str("state").unwrap_or("absent").to_owned(),
                        error: m.str("error").unwrap_or_default().to_owned(),
                    })
                })
                .collect(),
        })
    }

    /// The model chosen, else the first ready one.
    pub fn chosen(&self, choices: &Choices) -> Option<&LocalModel> {
        match choices.model("model") {
            Some(id) => self.list.iter().find(|m| m.id == id),
            None => self.list.iter().find(|m| m.state == "ready"),
        }
    }

    /// Whether one is downloading: read again soon.
    pub fn busy(&self) -> bool {
        self.list.iter().any(|m| m.state == "downloading")
    }
}

/// A service another computer has ready: its id, name and models, the one
/// chosen there first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub id: String,
    pub name: String,
    pub models: Vec<String>,
}

/// A service's models as listed, each an id and a name; or why not.
pub type Listed = Result<Vec<(String, String)>, String>;

/// What a fetch beside the window brought.
pub enum Fetched {
    Catalog(String, Listed),
    Check(String, Said),
    Offers(String, Result<Vec<Offer>, String>),
    Models(Option<Models>),
    /// Which services have a key, as the keychain told.
    Keyed(Result<crate::hearing::Keyed, String>),
    /// A key kept or forgotten, by the service's id: why not, where not.
    Saved(&'static str, bool, Result<(), String>),
    Microphones(Vec<(String, String)>),
}

/// The languages a hearer elsewhere is told, by ISO 639-1, as the owner's
/// desktop app lists them (`opendictate-desktop/src/lib/catalog.ts`).
pub const LANGUAGES: [(&str, &str); 41] = [
    ("en", "English"), ("tr", "Turkish"), ("de", "German"), ("fr", "French"), ("es", "Spanish"), ("it", "Italian"), ("pt", "Portuguese"),
    ("nl", "Dutch"), ("pl", "Polish"), ("ru", "Russian"), ("uk", "Ukrainian"), ("ar", "Arabic"), ("fa", "Persian"), ("he", "Hebrew"),
    ("hi", "Hindi"), ("bn", "Bengali"), ("ur", "Urdu"), ("zh", "Chinese"), ("ja", "Japanese"), ("ko", "Korean"), ("vi", "Vietnamese"),
    ("th", "Thai"), ("id", "Indonesian"), ("ms", "Malay"), ("tl", "Filipino"), ("sv", "Swedish"), ("no", "Norwegian"), ("da", "Danish"),
    ("fi", "Finnish"), ("cs", "Czech"), ("sk", "Slovak"), ("hu", "Hungarian"), ("ro", "Romanian"), ("bg", "Bulgarian"), ("el", "Greek"),
    ("sr", "Serbian"), ("hr", "Croatian"), ("ca", "Catalan"), ("az", "Azerbaijani"), ("kk", "Kazakh"), ("sw", "Swahili"),
];

/// Who may be chosen to hear, in the order Settings lists them: the Mac's
/// own, another computer, each service, the person's own server.
pub const HEARS: [&str; 10] = [APPLE, "model", "computer", "openrouter", "openai", "groq", "mistral", "elevenlabs", "grok", "server"];

/// The offers of another computer, read from its answer.
pub fn offers(text: &str) -> Result<Vec<Offer>, String> {
    let json = crate::chat::js::J::parse(text).ok_or("it answered with nothing to read")?;
    Ok(json
        .arr("services")
        .iter()
        .filter_map(|s| Some(Offer { id: s.str("id")?.to_owned(), name: s.str("name")?.to_owned(), models: s.arr("models").iter().filter_map(|m| m.as_str().map(str::to_owned)).collect() }))
        .collect())
}

/// A row of block letters for a level, as a line of text can show it.
fn level_line(bars: &[f32]) -> String {
    const BLOCKS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    bars.iter().rev().take(24).rev().map(|b| BLOCKS.get((b.clamp(0., 1.).sqrt() * 7.).round() as usize).copied().unwrap_or('▁')).collect()
}

static KNOWN: Each<RefCell<Known>> = Each::new();
static LOOK: Each<RefCell<Look>> = Each::new();
static HITS: Each<RefCell<Vec<(Hit, Rect)>>> = Each::new();
/// Whether this frame drew where one talks into.
static IN_SIGHT: Each<Cell<bool>> = Each::new();
/// The sign of what is talked into out of sight, as this frame drew it: where,
/// and what it says.
static SIGN_DRAWN: Each<RefCell<Option<(Rect, Sign)>>> = Each::new();

/// What is talked into is in sight, with the level, or with what happened to
/// what was said.
fn in_sight() {
    IN_SIGHT.set(true);
}

/// Whether that was drawn so far this frame.
pub fn seen() -> bool {
    IN_SIGHT.get()
}

/// Where the sign of what is talked into out of sight was last drawn, with
/// what stands by it, and whether over what a page shows.
pub fn sign_at() -> Option<(Rect, bool)> {
    SIGN_DRAWN.with(|sign| sign.borrow().as_ref().map(|(r, sign)| (*r, sign.floats)))
}

/// What the settings show of talking.
pub fn known() -> Known {
    KNOWN.with(|k| k.borrow().clone())
}

/// What a test wants them to show, on its own thread.
#[cfg(test)]
pub fn know(known: Known) {
    KNOWN.with(|k| *k.borrow_mut() = known);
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

/// What was drawn of talking so far this frame is covered: no press there
/// is for it.
pub fn hide() {
    HITS.with(|h| h.borrow_mut().clear());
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
    /// Words of no field, for the window to say.
    aloud: Vec<String>,
    /// The keyboard's language as last read, and when.
    keyboard: Option<(Instant, Option<String>)>,
    /// The field words were last shown in.
    pub shown: Option<Target>,
    /// Whether an agent asked something in the Terminal that is talked into,
    /// as one began to.
    pub asked: bool,
    /// What the window last made of the key and the menu's item: whether
    /// talking is there, whether the key is held for it, and the item's
    /// title.
    pub titled: Option<(bool, bool, &'static str)>,
    /// The control the mouse went down on.
    pub pressed: Option<Hit>,
    /// What macOS lets Moonship do as last asked, and when: a frame does
    /// not ask it each time.
    access: Option<(Instant, (Access, Access))>,
    /// When the window is to be woken next for talking.
    due: Option<Instant>,
    /// Who hears now, as the window made it of the settings: none where
    /// nobody was chosen, or what was chosen cannot hear here.
    pub hearer: Option<Hearer>,
    pub tidying: Option<Tidying>,
    /// Where the settings ask for English: who writes it, or why nobody
    /// can now.
    pub english: Option<Result<english::By, String>>,
    /// The last recording a hearer could not hear.
    kept: Option<Kept>,
    /// The last words a model tidied: where, as tidied and as heard.
    pub tidied: Option<(Target, String, String)>,
    /// Why nobody hears, where the settings chose someone who cannot.
    pub missing: String,
    /// What who hears was last made of; and a count of the keys changed.
    pub made: Option<(Choices, u64, Vec<Connection>)>,
    pub stamp: u64,
    /// What the settings show: the services ready, the other computers,
    /// what was fetched for them, and the microphone's test.
    pub ready: Vec<&'static str>,
    pub computers: Vec<String>,
    catalog: Vec<(String, Listed)>,
    checks: Vec<(String, Said)>,
    offers: Vec<(String, Result<Vec<Offer>, String>)>,
    fetching: Vec<(String, mpsc::Receiver<Fetched>)>,
    told: Vec<mpsc::Receiver<Fetched>>,
    tested: Option<String>,
    microphones: Option<(Instant, Vec<(String, String)>)>,
    /// Which services have a key, as read beside the window: none while
    /// it is asked; and for what it was asked last.
    pub keyed: Option<Result<crate::hearing::Keyed, String>>,
    pub keyed_for: Option<(u64, String)>,
    /// Keys just kept, for the window to choose who hears by.
    pub saved: Vec<&'static str>,
    /// Whether Settings shows talking now: the microphones are listed
    /// then alone.
    pub listing: bool,
    /// This computer's models, as read last, and when.
    pub models: Models,
    pub models_read: Option<Instant>,
    /// It began to listen since the other windows were told so.
    began: bool,
    /// And a key was kept or forgotten here.
    rekeyed: bool,
}

/// Talking that goes to another window with the field it is into: listening
/// goes on there, and the words land there.
pub struct Part {
    phase: Phase,
    landing: Vec<Landing>,
    note: Option<Note>,
    shown: Option<Target>,
    kept: Option<Kept>,
    tidied: Option<(Target, String, String)>,
}

impl Default for Part {
    fn default() -> Self {
        Part { phase: Phase::Idle, landing: Vec::new(), note: None, shown: None, kept: None, tidied: None }
    }
}

impl Default for Voice {
    fn default() -> Self {
        Voice {
            ear: None,
            looked: false,
            choices: Choices::default(),
            phase: Phase::Idle,
            languages: None,
            reading: None,
            note: None,
            hover: None,
            landing: Vec::new(),
            opening: Vec::new(),
            aloud: Vec::new(),
            keyboard: None,
            shown: None,
            asked: false,
            titled: None,
            pressed: None,
            access: None,
            due: None,
            hearer: None,
            tidying: None,
            english: None,
            kept: None,
            tidied: None,
            missing: String::new(),
            made: None,
            stamp: 0,
            ready: Vec::new(),
            computers: Vec::new(),
            catalog: Vec::new(),
            checks: Vec::new(),
            offers: Vec::new(),
            fetching: Vec::new(),
            told: Vec::new(),
            tested: None,
            microphones: None,
            models: Models::default(),
            models_read: None,
            keyed: None,
            keyed_for: None,
            saved: Vec::new(),
            listing: false,
            began: false,
            rekeyed: false,
        }
    }
}

impl fmt::Debug for Voice {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Voice").field("offered", &self.offered()).field("phase", &self.phase_word()).finish()
    }
}

impl Voice {
    /// Takes out what is into a field that goes to another window.
    pub fn part(&mut self, goes: impl Fn(&Target) -> bool) -> Part {
        let into = self.target().is_some_and(&goes);
        Part {
            phase: if into { std::mem::replace(&mut self.phase, Phase::Idle) } else { Phase::Idle },
            landing: self.landing.extract_if(.., |landing| goes(&landing.target)).collect(),
            note: self.note.take_if(|note| note.target.as_ref().is_some_and(&goes)),
            shown: self.shown.take_if(|target| goes(target)),
            kept: self.kept.take_if(|kept| goes(&kept.target)),
            tidied: self.tidied.take_if(|(target, ..)| goes(target)),
        }
    }

    /// Puts it in, and goes on with it. Where one talks here already, what
    /// was heard there until now lands.
    pub fn join(&mut self, part: Part, waker: &Waker, now: Instant) {
        let Part { phase, landing, note, shown, kept, tidied } = part;
        self.begin(waker);
        self.landing.extend(landing);
        if self.busy() {
            if let Phase::Listening(s) | Phase::Finishing(s, _) = phase {
                self.land(s, now);
            }
        } else {
            (self.phase, self.shown) = (phase, shown);
        }
        self.note = note.or(self.note.take());
        self.kept = kept.or(self.kept.take());
        self.tidied = tidied.or(self.tidied.take());
        waker.wake();
    }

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

    /// Whether this computer can talk at all, whatever the setting says:
    /// the settings show its rows.
    pub fn possible(&self) -> bool {
        self.ear.is_some()
    }

    /// A way to tell the window what was fetched, from a thread that runs
    /// on: each message is taken as a fetch's.
    pub fn teller(&mut self) -> mpsc::Sender<Fetched> {
        let (tx, rx) = mpsc::channel();
        self.told.push(rx);
        tx
    }

    /// Runs `work` beside the window once for `key`: what it brings is
    /// kept, and the settings show it.
    pub fn fetch(&mut self, key: String, waker: &Waker, work: impl FnOnce() -> Fetched + Send + 'static) {
        if self.fetching.iter().any(|(k, _)| *k == key) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let waker = waker.clone();
        let spawned = std::thread::Builder::new().name("voice-fetch".into()).spawn(move || {
            if tx.send(work()).is_ok() {
                waker.wake();
            }
        });
        if spawned.is_ok() {
            self.fetching.push((key, rx));
        }
    }

    /// A service's models as read last, if they were.
    pub fn catalog(&self, id: &str) -> Option<&Listed> {
        self.catalog.iter().find(|(of, _)| of == id).map(|(_, list)| list)
    }

    /// What another computer offers, as read last.
    pub fn offered_by(&self, computer: &str) -> Option<&Result<Vec<Offer>, String>> {
        self.offers.iter().find(|(of, _)| of == computer).map(|(_, list)| list)
    }

    /// Forgets a service's list: read again when next asked.
    pub fn forget_catalog(&mut self, id: &str) {
        self.catalog.retain(|(of, _)| of != id);
    }

    /// Forgets what another computer offers.
    pub fn forget_offers(&mut self, computer: &str) {
        self.offers.retain(|(of, _)| of != computer);
    }

    /// Says it under the row of one who may hear, in place of what was said
    /// there.
    pub fn check(&mut self, id: &str, said: Said) {
        self.forget_check(id);
        self.checks.push((id.to_owned(), said));
    }

    pub fn forget_check(&mut self, id: &str) {
        self.checks.retain(|(of, _)| of != id);
    }

    /// Takes what fetches brought: whether anything came.
    fn fetched(&mut self) -> bool {
        let mut came = Vec::new();
        self.fetching.retain(|(_, rx)| match rx.try_recv() {
            Ok(fetched) => {
                came.push(fetched);
                false
            }
            Err(mpsc::TryRecvError::Empty) => true,
            Err(mpsc::TryRecvError::Disconnected) => false,
        });
        self.told.retain(|rx| loop {
            match rx.try_recv() {
                Ok(fetched) => came.push(fetched),
                Err(mpsc::TryRecvError::Empty) => break true,
                Err(mpsc::TryRecvError::Disconnected) => break false,
            }
        });
        let any = !came.is_empty();
        for fetched in came {
            match fetched {
                Fetched::Catalog(id, list) => {
                    self.catalog.retain(|(of, _)| *of != id);
                    self.catalog.push((id, list));
                }
                Fetched::Check(id, said) => self.check(&id, said),
                Fetched::Offers(computer, list) => {
                    self.offers.retain(|(of, _)| *of != computer);
                    self.offers.push((computer, list));
                }
                Fetched::Keyed(keyed) => {
                    self.keyed = Some(keyed);
                    // Who hears is made anew from it.
                    self.made = None;
                }
                Fetched::Saved(id, kept, Ok(())) => {
                    self.stamp += 1;
                    self.rekeyed = true;
                    self.forget_catalog(id);
                    if kept {
                        self.saved.push(id);
                    } else {
                        self.check(id, Ok("The key is forgotten.".into()));
                    }
                }
                Fetched::Saved(id, _, Err(why)) => self.check(id, Err(format!("The keychain did not keep it: {}.", why.trim_end_matches('.')))),
                Fetched::Microphones(list) => self.microphones = Some((Instant::now(), list)),
                Fetched::Models(models) => {
                    if let Some(models) = models {
                        self.models = models;
                    }
                }
            }
        }
        any
    }

    /// Settings' test of the microphone: listens until pressed again.
    pub fn test(&mut self, near: &Near, waker: &Waker, now: Instant) {
        match &self.phase {
            Phase::Listening(s) if s.target.same(&Target::Test) => self.finish(false, now),
            Phase::Idle => {
                self.tested = None;
                self.start(Target::Test, false, near, waker, now);
                if !self.busy() {
                    self.tested = self.note.take().map(|n| n.text);
                }
            }
            _ => {}
        }
    }

    /// Whether the Mac's own recognizer is here to choose.
    pub fn recognizes(&self) -> bool {
        self.ear.as_ref().is_some_and(|ear| ear.recognizes())
    }

    /// Lists the microphones beside the window, each few seconds while
    /// Settings shows talking: the last list is kept meanwhile.
    pub fn list_microphones(&mut self, waker: &Waker, now: Instant) {
        if !self.listing || self.microphones.as_ref().is_some_and(|(at, _)| now.saturating_duration_since(*at) < Duration::from_secs(5)) {
            return;
        }
        let Some(list) = self.ear.as_ref().map(|ear| ear.microphones()) else { return };
        self.microphones = Some((now, self.microphones.take().map(|(_, m)| m).unwrap_or_default()));
        self.fetch("microphones".into(), waker, move || Fetched::Microphones(list()));
    }

    pub fn busy(&self) -> bool {
        !matches!(self.phase, Phase::Idle)
    }

    /// Whether it began to listen since this was asked last.
    pub fn take_began(&mut self) -> bool {
        std::mem::take(&mut self.began)
    }

    /// Whether a key was kept or forgotten here since then.
    pub fn take_rekeyed(&mut self) -> bool {
        std::mem::take(&mut self.rekeyed)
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

    /// Where what is being said now goes, until it has landed; and whether
    /// it is a recording of before, heard again.
    pub fn saying(&self) -> Option<(&Target, bool)> {
        match &self.phase {
            Phase::Listening(s) | Phase::Finishing(s, _) => Some((&s.target, s.again)),
            Phase::Idle | Phase::Asking(_) => None,
        }
    }

    /// What is to be told of, wherever one looks: where what is being said
    /// goes, or where what happened to it is said. The test of the microphone
    /// is of nothing.
    pub fn tells_of(&self, now: Instant) -> Option<&Target> {
        let note = || self.note.as_ref().filter(|note| note.until > now)?.target.as_ref();
        self.saying().map(|(target, _)| target).or_else(note).filter(|target| !matches!(target, Target::Test))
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
        let (target, (text, settled)) = match &self.phase {
            Phase::Listening(s) | Phase::Finishing(s, _) if s.target.field() => (s.target.clone(), s.so_far(matches!(self.phase, Phase::Finishing(..)), now)),
            Phase::Asking(target) if target.field() => (target.clone(), Default::default()),
            _ => (self.note.as_ref().filter(|n| n.until > now).and_then(|n| n.target.clone()).filter(Target::field)?, Default::default()),
        };
        let at_caret = target.at_caret();
        Some((target, Shown { text, settled, at_caret }))
    }

    /// Where the recording goes that nobody could hear, kept to try again.
    pub fn kept(&self) -> Option<Target> {
        self.kept.as_ref().map(|kept| kept.target.clone())
    }

    /// The words to land, once each.
    pub fn take_landing(&mut self) -> Vec<Landing> {
        std::mem::take(&mut self.landing)
    }

    pub fn take_opening(&mut self) -> Vec<&'static str> {
        std::mem::take(&mut self.opening)
    }

    /// What was said of no field, which no field shows.
    pub fn take_aloud(&mut self) -> Vec<String> {
        std::mem::take(&mut self.aloud)
    }

    fn say(&mut self, text: impl Into<String>, warn: bool, act: Option<(&'static str, &'static str)>, target: Option<Target>, now: Instant) {
        // The test of the microphone says it under its row.
        if matches!(target, Some(Target::Test)) {
            self.tested = Some(text.into());
            return;
        }
        let text = text.into();
        if target.is_none() {
            self.aloud.push(text.clone());
        }
        let until = now + if act.is_some() { NOTE_LONG } else { NOTE_FOR };
        self.note = Some(Note { text, warn, act, target, until });
    }

    /// Begins to talk into `target`; `held` since a key or a button went
    /// down, which letting go of may stop.
    pub fn start(&mut self, target: Target, held: bool, near: &Near, waker: &Waker, now: Instant) {
        if !self.offered() || self.busy() {
            return;
        }
        self.note = None;
        let Some(hearer) = self.hearer.clone() else {
            let why = if self.missing.is_empty() { heard_by::CHOOSE.to_owned() } else { self.missing.clone() };
            self.say(why, true, Some(("Open Voice Settings", SETTINGS)), Some(target), now);
            return;
        };
        let Some((microphone, recognition)) = self.ear.as_ref().map(|e| e.access()) else { return };
        // A recording for elsewhere asks for the microphone alone.
        let recognition = if hearer.hear.is_some() || hearer.stream.is_some() { Access::Allowed } else { recognition };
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
            (Access::Allowed, Access::Allowed) => self.listen(target, held, near, waker, now),
            _ => {
                if let Some(ear) = &mut self.ear {
                    ear.ask(waker);
                }
                (self.phase, self.began) = (Phase::Asking(target), true);
            }
        }
    }

    /// The words of talking that begins now, in `language`: none where the
    /// model guesses it, and then the computer's own.
    fn own(&self, near: &Near, language: &str) -> Own {
        let english = matches!(self.english, Some(Ok(english::By::Hearer)));
        let language = if english { "en" } else { language };
        let words = self.choices.words_in(&near.words);
        let mut told = words.terms().to_vec();
        for name in near.names.iter().map(|name| name.trim()).filter(|name| !name.is_empty()) {
            if told.len() >= misheard::WORDS {
                break;
            }
            if !told.iter().any(|word| word.eq_ignore_ascii_case(name)) {
                told.push(name.to_owned());
            }
        }
        let turkish = match (language, &self.ear) {
            ("", Some(ear)) => ear.preferred().iter().chain(&ear.keyboard()).next().is_some_and(|own| misheard::turkish(own)),
            _ => misheard::turkish(language),
        };
        Own { words: Arc::new(words), told, turkish, english }
    }

    fn listen(&mut self, target: Target, held: bool, near: &Near, waker: &Waker, now: Instant) {
        let after = self.hearer.clone().filter(|h| h.hear.is_some());
        let streams = self.hearer.as_ref().and_then(|h| h.stream.clone());
        let language = if after.is_some() || streams.is_some() { self.code().unwrap_or_default() } else {
            match self.pick() {
                Some(language) => language,
                None => {
                    self.say("Choose a language to talk in.", true, Some(("Open Voice Settings", SETTINGS)), Some(target), now);
                    return;
                }
            }
        };
        let own = self.own(near, &language);
        // Asked for in English where nobody can do that now: it is said.
        if let Some(Err(why)) = &self.english
            && !matches!(target, Target::Test)
        {
            let why = why.split_inclusive(". ").next().unwrap_or_default().trim_end();
            let said = format!("Not in English: {why}");
            self.say(said, true, Some(("Open Voice Settings", SETTINGS)), Some(target.clone()), now);
        }
        let microphones = microphones::ids(&self.choices.microphone);
        let Some(ear) = &mut self.ear else { return };
        let records = after.is_some() || streams.is_some();
        let how = if records { How::Record } else { How::Recognize { language: &language, words: &own.told } };
        let listened = ear.listen(how, &microphones, waker);
        // A model hears the recording as it comes.
        let listened = match (listened, streams) {
            (Ok(recording), Some(way)) => Ok(Box::new(stream::Streamed::begin(recording, way, Some(language.clone()).filter(|l| !l.is_empty()), own.english, waker)) as Box<dyn Hearing>),
            (listened, _) => listened,
        };
        match listened {
            Ok(hearing) => {
                self.began = true;
                self.phase = Phase::Listening(Session {
                    target,
                    hearing,
                    began: now,
                    language,
                    own,
                    done: String::new(),
                    now: String::new(),
                    settling: Settling::default(),
                    meter: Meter::default(),
                    moments: 0,
                    held: held.then_some(now),
                    then_return: false,
                    waits: None,
                    again: false,
                    changed: None,
                    loading: None,
                    leveled: now,
                    bar_at: now,
                    ended: false,
                    failure: None,
                    lost: None,
                    stopped: None,
                    astray: false,
                    after,
                    waiting: None,
                    heard_after: None,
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

    /// What was asked for in the field that is talked into waits for what is
    /// said there: talking ends, and then that is done.
    pub fn waited_for(&mut self, held: usize, now: Instant) {
        self.finish(false, now);
        if let Phase::Finishing(s, _) = &mut self.phase {
            s.waits = Some(held);
            // Heard again after it could not be heard, it does so too.
            if let Some(kept) = &mut self.kept {
                kept.waits = Some(held);
            }
        }
    }

    /// The field talked into, or whose words are on their way, for the
    /// places that have it.
    pub fn tell_field(&self) {
        fields::into(match self.saying() {
            Some((Target::Field(number, _), _)) => Some(*number),
            _ => None,
        });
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

    /// Another window listens now: what was said here lands.
    pub fn hush(&mut self, now: Instant) {
        if matches!(self.phase, Phase::Asking(_)) {
            self.phase = Phase::Idle;
        }
        self.finish(false, now);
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
        let text = match s.heard_after.take() {
            Some(text) => text,
            None => self.cleaned(&s.heard(), &s.language, &s.own),
        };
        if text.trim().is_empty() {
            let spoke = s.meter.spoke.is_some();
            // With nothing said there is nothing to wait for.
            if !spoke && s.waits.is_some() {
                self.landing.push(Landing { target: s.target, text: String::new(), then_return: false, waits: s.waits });
                return;
            }
            let name = self.name_of(&s.language);
            if let Some(hearer) = &s.after {
                let text = if spoke { format!("{} heard no words.", hearer.name) } else { "Nothing heard.".to_owned() };
                self.say(text, spoke, None, Some(s.target), now);
            } else if spoke {
                self.say(format!("Heard sound but no words in {name}."), true, Some(("Choose Language", LANGUAGE)), Some(s.target), now);
            } else {
                self.say("Nothing heard.", false, None, Some(s.target), now);
            }
            return;
        }
        if matches!(s.target, Target::Test) {
            self.tested = Some(format!("Heard: “{}”", text.trim()));
            return;
        }
        let then_return = s.then_return || self.choices.sends && s.target.sends();
        self.landing.push(Landing { target: s.target, text: text.trim().to_owned(), then_return, waits: s.waits });
    }

    /// Words as heard, made the person's way: what was misheard put right,
    /// fillers left out unless tidying is off, and their own words spelled as
    /// they write them.
    fn cleaned(&self, said: &str, language: &str, own: &Own) -> String {
        let right = own.right(said);
        let language = if own.english { "en" } else { language };
        if matches!(self.tidying, Some(Tidying::Off)) {
            words::spelled(&right, own.words.terms())
        } else {
            words::cleaned(&right, language, own.words.terms())
        }
    }

    /// Whether the model that tidies the words also puts them into English.
    fn tidies_into_english(&self) -> bool {
        matches!(self.english, Some(Ok(english::By::Tidier)))
    }

    /// The language a hearer elsewhere is told, as ISO 639-1: none where
    /// the model guesses.
    fn code(&self) -> Option<String> {
        // Following the keyboard is the Mac's own recognizer's way: a model
        // elsewhere told the keyboard's language would hear English said
        // on a Turkish keyboard as Turkish. It guesses instead.
        let id = match self.choices.language.as_str() {
            AUTO | KEYBOARD => return None,
            id => id.to_owned(),
        };
        let code = id.split(['-', '_']).next().unwrap_or_default().to_ascii_lowercase();
        (code.len() == 2 || code.len() == 3).then_some(code)
    }

    /// Sends the recording to its hearer, beside the window; the answer
    /// comes to `waiting`. Tidied there too, as chosen.
    fn send(&self, wav: Arc<Vec<u8>>, hear: Hear, language: String, own: Own, waker: &Waker) -> Option<mpsc::Receiver<Result<Answered, String>>> {
        let (tx, rx) = mpsc::channel();
        let tidying = self.tidying.clone();
        let keyboard = self.ear.as_ref().and_then(|ear| ear.keyboard().into_iter().next()).unwrap_or_else(|| "en".into());
        let waker = waker.clone();
        let spawned = std::thread::Builder::new().name("voice-hear".into()).spawn(move || {
            let language = Some(language).filter(|l| !l.is_empty());
            let heard = hear(&wav, language.as_deref(), &own.told).map(|raw| {
                let raw = own.right(raw.trim());
                let comes = if own.english { Some("en") } else { language.as_deref() };
                let own = own.words.terms();
                // The language guessed: the fillers of the person's own
                // languages, English's and the keyboard's, both left out.
                let cleaned = |text: &str| match comes {
                    Some(code) => words::cleaned(text, code, own),
                    None => words::cleaned(&words::without_fillers(text, "en"), &keyboard, own),
                };
                match tidying {
                    Some(Tidying::Off) => Answered { raw: words::spelled(&raw, own), tidied: None, untidy: None },
                    Some(Tidying::Model(name, tidy)) if !raw.is_empty() => match tidy(&raw) {
                        Ok(text) => Answered { raw: raw.clone(), tidied: Some((name, words::spelled(&text, own))), untidy: None },
                        Err(why) => Answered { raw: cleaned(&raw), tidied: None, untidy: Some(why) },
                    },
                    _ => Answered { raw: cleaned(&raw), tidied: None, untidy: None },
                }
            });
            if tx.send(heard).is_ok() {
                waker.wake();
            }
        });
        spawned.ok().map(|_| rx)
    }

    /// What was heard as one talked, to the model that tidies it where one
    /// was chosen; none where nothing was said, or it is a test of what hears.
    fn tidy(&self, s: &Session, waker: &Waker) -> Option<mpsc::Receiver<Result<Answered, String>>> {
        let said = s.heard();
        if !matches!(self.tidying, Some(Tidying::Model(..))) || matches!(s.target, Target::Test) || said.is_empty() {
            return None;
        }
        self.send(Arc::default(), Arc::new(move |_, _, _| Ok(said.clone())), s.language.clone(), s.own.clone(), waker)
    }

    /// A model that hears as one talks failed before it had a word of `s`: what
    /// was said is kept, to be heard again. The failure where nothing is.
    fn keeps(&mut self, s: &mut Session, failure: Failure, now: Instant) -> Option<Failure> {
        let Failure::Other(why) = &failure else { return Some(failure) };
        let streams = self.hearer.as_ref().filter(|hearer| hearer.stream.is_some());
        let Some(name) = streams.map(|hearer| hearer.name.clone()).filter(|_| s.heard().is_empty() && s.meter.spoke.is_some()) else { return Some(failure) };
        s.hearing.finish();
        let pcm = s.hearing.recorded();
        if pcm.len() < SHORTEST {
            return Some(failure);
        }
        self.kept = Some(Kept { target: s.target.clone(), wav: Arc::new(crate::hearing::wav(&pcm)), language: s.language.clone(), then_return: s.then_return, waits: s.waits });
        self.not_heard(&name, why, s.target.clone(), now);
        None
    }

    /// Says that `name` could not hear it, and why. A key refused is mended in
    /// Settings; anything else may pass: the recording is kept to try again.
    fn not_heard(&mut self, name: &str, why: &str, target: Target, now: Instant) {
        let end = if why.ends_with(['.', '!', '?']) { "" } else { "." };
        let act = if why.contains("key was refused") { ("Open Voice Settings", SETTINGS) } else { ("Try Again", RETRY) };
        self.say(format!("{name} could not hear it: {why}{end}"), true, Some(act), Some(target), now);
    }

    /// The last recording heard again, by whoever hears now.
    fn retry(&mut self, near: &Near, waker: &Waker, now: Instant) {
        let Some(kept) = self.kept.take() else { return };
        let own = self.own(near, &kept.language);
        let hears = self.hearer.clone().and_then(|hearer| {
            let hear = hearer.hear.clone().or_else(|| hearer.stream.clone().map(|way| stream::again(way, own.english)))?;
            Some((hearer, hear))
        });
        let Some((hearer, hear)) = hears else {
            self.say(heard_by::CHOOSE, true, Some(("Open Voice Settings", SETTINGS)), Some(kept.target), now);
            return;
        };
        let waiting = self.send(kept.wav.clone(), hear, kept.language.clone(), own.clone(), waker);
        let mut s = Session {
            target: kept.target.clone(),
            hearing: Box::new(Done),
            began: now,
            language: kept.language.clone(),
            own,
            done: String::new(),
            now: String::new(),
            settling: Settling::default(),
            meter: Meter::default(),
            moments: 0,
            held: None,
            then_return: kept.then_return,
            waits: kept.waits,
            again: true,
            changed: None,
            loading: None,
            leveled: now,
            bar_at: now,
            ended: false,
            failure: None,
            lost: None,
            stopped: None,
            astray: false,
            after: Some(hearer),
            waiting,
            heard_after: None,
        };
        s.meter.spoke = Some(now);
        self.kept = Some(kept);
        self.phase = Phase::Finishing(s, now);
        self.tick(waker, Duration::from_millis(100), now);
    }

    /// Takes what was heard and how loud it is; ends what has come to its
    /// end. Whether anything changed to draw.
    pub fn wake(&mut self, waker: &Waker, near: &Near, now: Instant) -> bool {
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
        changed |= self.fetched();
        match std::mem::replace(&mut self.phase, Phase::Idle) {
            Phase::Idle => {}
            Phase::Asking(target) => {
                // A recording for elsewhere asks for the microphone alone.
                let records = self.hearer.as_ref().is_some_and(|h| h.hear.is_some() || h.stream.is_some());
                let access = self.ear.as_ref().map(|e| e.access()).map(|(m, r)| (m, if records { Access::Allowed } else { r }));
                match access {
                    Some((Access::Allowed, Access::Allowed)) => {
                        // Allowed: it listens at once, until pressed again.
                        self.listen(target, false, near, waker, now);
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
                        self.start(target, false, near, waker, now);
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
                        let Some(failure) = self.keeps(&mut s, failure, now) else { return true };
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
            Phase::Finishing(mut s, since) if s.after.is_some() || s.waiting.is_some() => {
                self.hear(&mut s, now);
                changed = true;
                // Stopped: the recording goes to its hearer.
                if s.waiting.is_none() && s.heard_after.is_none() {
                    let pcm = s.hearing.recorded();
                    let hear = s.after.as_ref().and_then(|h| h.hear.clone());
                    match hear {
                        Some(hear) if pcm.len() >= SHORTEST && s.meter.spoke.is_some() => {
                            let wav = Arc::new(crate::hearing::wav(&pcm));
                            self.kept = Some(Kept { target: s.target.clone(), wav: wav.clone(), language: s.language.clone(), then_return: s.then_return, waits: s.waits });
                            s.waiting = self.send(wav, hear, s.language.clone(), s.own.clone(), waker);
                        }
                        _ => {
                            let (lost, target) = (s.lost.take(), s.target.clone());
                            self.land(s, now);
                            if let Some(lost) = lost {
                                self.fail(lost, "", Some(target), now);
                            }
                            return changed;
                        }
                    }
                }
                let answer = match &s.waiting {
                    Some(rx) => match rx.try_recv() {
                        Ok(answer) => Some(answer),
                        Err(mpsc::TryRecvError::Empty) if now.saturating_duration_since(since) < HEARING_MOST => None,
                        Err(_) => Some(Err("it took too long".to_owned())),
                    },
                    None => Some(Err("it could not be asked".to_owned())),
                };
                // Heard as it was said, the words are here whatever comes of
                // the tidying.
                let answer = match answer {
                    Some(Err(why)) if s.after.is_none() => Some(Ok(Answered { raw: self.cleaned(&s.heard(), &s.language, &s.own), tidied: None, untidy: Some(why) })),
                    answer => answer,
                };
                match answer {
                    None => {
                        self.tick(waker, Duration::from_millis(100), now);
                        self.phase = Phase::Finishing(s, since);
                    }
                    Some(Ok(words)) => {
                        let target = s.target.clone();
                        let lost = s.lost.take();
                        self.kept = None;
                        let text = match &words.tidied {
                            Some((_, tidied)) => tidied.clone(),
                            None => words.raw.clone(),
                        };
                        s.heard_after = Some(text.clone());
                        s.meter.spoke = s.meter.spoke.or(Some(now));
                        self.land(s, now);
                        if matches!(target, Target::Test) {
                            // The test says what was heard, not how it was tidied.
                        } else if let Some(lost) = lost {
                            self.fail(lost, "", Some(target), now);
                        } else if let Some((name, tidied)) = words.tidied.filter(|(_, t)| !t.trim().is_empty() && t.trim() != words.raw.trim()) {
                            self.tidied = Some((target.clone(), tidied, words.raw.clone()));
                            let what = if self.tidies_into_english() { "Put into English" } else { "Tidied" };
                            self.say(format!("{what} by {name}."), false, Some(("Use the Words as Heard", RAW)), Some(target), now);
                        } else if let Some(why) = words.untidy {
                            let what = if self.tidies_into_english() { "put the words into English" } else { "tidy the words" };
                            self.say(format!("Could not {what} ({why}): they are as heard."), true, None, Some(target), now);
                        }
                    }
                    Some(Err(why)) => {
                        let who = s.after.as_ref().map(|h| h.name.clone()).unwrap_or_default();
                        self.not_heard(&who, &why, s.target.clone(), now);
                    }
                }
            }
            Phase::Finishing(mut s, since) => {
                self.hear(&mut s, now);
                let failed = s.failed_or_done();
                let waited = now.saturating_duration_since(since);
                // What was said while the model was loaded is heard from then
                // on: none of it goes for the time that took.
                let patient = [s.changed, s.loading].into_iter().flatten().fold(since, Instant::max);
                if failed || waited >= LAST_WORDS && !s.hearing.pending() || now.saturating_duration_since(patient) >= HEARING_MOST {
                    if let Some(waiting) = self.tidy(&s, waker) {
                        s.hearing.cancel();
                        s.waiting = Some(waiting);
                        self.tick(waker, Duration::from_millis(100), now);
                        self.phase = Phase::Finishing(s, now);
                        return true;
                    }
                    let lost = match s.failure.take() {
                        Some(failure) => match self.keeps(&mut s, failure, now) {
                            Some(failure) => Some(failure),
                            None => return true,
                        },
                        None => s.lost.take(),
                    };
                    let (target, name) = (s.target.clone(), self.name_of(&s.language));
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
        // None of the microphones chosen is there: the system's own hears,
        // and the person is told once.
        if !s.astray && s.hearing.astray() {
            s.astray = true;
            let which = if self.choices.microphone.contains('\n') { "None of the microphones you chose is" } else { "The microphone you chose is not" };
            self.say(format!("{which} connected: the system's own hears you."), true, None, Some(s.target.clone()), now);
        }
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
        if s.hearing.loading() && now.saturating_duration_since(s.began) < LOADS_MOST {
            s.loading = Some(now);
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
    pub fn key(&mut self, key: &Key, front: Option<Target>, near: &Near, waker: &Waker, now: Instant) -> bool {
        if !self.offered() {
            return false;
        }
        let held = key.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
        match key.kind {
            Some(KeyKind::Down) if is_held(key) => {
                if !key.repeat {
                    self.press(front, near, waker, now);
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
                // A press on Comment takes the keys from its field: while
                // that waits for the words, Esc is still for them.
                let waits = matches!(&self.phase, Phase::Finishing(s, _) if s.waits.is_some());
                let here = front.as_ref().zip(self.target()).is_some_and(|(a, b)| a.same(b)) || front.is_none() && waits;
                match key.code {
                    // Esc throws away what was said, and goes no further.
                    0x35 if self.busy() && here => {
                        if !key.repeat {
                            self.cancel();
                        }
                        true
                    }
                    _ if here && let Some((target, _)) = self.saying() && let Some(sends) = finishes(key, target) => {
                        if !key.repeat {
                            self.finish(sends, now);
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
    pub fn toggle(&mut self, front: Option<Target>, near: &Near, waker: &Waker, now: Instant) {
        match &self.phase {
            Phase::Idle => {
                if let Some(target) = front {
                    self.start(target, false, near, waker, now);
                } else {
                    self.nowhere(now);
                }
            }
            Phase::Listening(_) => self.finish(false, now),
            Phase::Asking(_) => self.cancel(),
            Phase::Finishing(..) => {}
        }
    }

    /// Asked to talk where no field takes the words.
    fn nowhere(&mut self, now: Instant) {
        self.say("Click in a field or a Terminal first, then talk.", false, None, None, now);
    }

    /// The words could not go where they were for, as `why` says: they are on
    /// the clipboard.
    pub fn lost(&mut self, why: &str, now: Instant) {
        self.say(format!("What you said is on the clipboard: {why}."), false, None, None, now);
    }

    /// The words stand in their field, and what was asked for there after
    /// them could not be done.
    pub fn stays(&mut self, now: Instant) {
        self.say("What you said is in its field, which is not in front any more. Nothing else was done.", false, None, None, now);
    }

    /// The key or the microphone pressed: talks, or stops.
    pub fn press(&mut self, front: Option<Target>, near: &Near, waker: &Waker, now: Instant) {
        match &self.phase {
            Phase::Idle => {
                if let Some(target) = front {
                    self.start(target, true, near, waker, now);
                } else {
                    self.nowhere(now);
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
    pub fn hit(&mut self, hit: Hit, front: Option<Target>, near: &Near, waker: &Waker, now: Instant) {
        match hit {
            Hit::Mic => {
                self.press(front, near, waker, now);
                // Refused: the microphone opens where it is allowed.
                if let Some((_, page)) = self.note.as_ref().filter(|n| n.warn).and_then(|n| n.act).filter(|(_, page)| [PRIVACY_MICROPHONE, PRIVACY_SPEECH].contains(page)) {
                    self.opening.push(page);
                }
            }
            Hit::Cancel => self.cancel(),
            Hit::Done => self.finish(false, now),
            Hit::Act => match self.note.take().and_then(|n| n.act) {
                Some((_, RETRY)) => self.retry(near, waker, now),
                Some((_, page)) => self.opening.push(page),
                None => {}
            },
            // The window goes there.
            Hit::There => {}
        }
    }

    pub fn hover(&mut self, hit: Option<Hit>) -> bool {
        std::mem::replace(&mut self.hover, hit) != hit
    }

    /// What the window draws of talking now: for the fields to read as
    /// they are drawn. Forgets where its controls were.
    pub fn frame(&mut self, now: Instant) -> Look {
        HITS.with(|h| h.borrow_mut().clear());
        IN_SIGHT.set(false);
        SIGN_DRAWN.with(|sign| *sign.borrow_mut() = None);
        // The keyboard's language, read again each second: the settings
        // say it.
        if self.ear.is_some() && self.keyboard.as_ref().is_none_or(|(at, _)| now.saturating_duration_since(*at) >= Duration::from_secs(1)) {
            self.keyboard = Some((now, self.keyboard_language()));
        }

        let testing = matches!(&self.phase, Phase::Listening(s) | Phase::Finishing(s, _) if s.target.same(&Target::Test));
        let level = match &self.phase {
            Phase::Listening(s) if testing => level_line(&s.meter.bars),
            _ => String::new(),
        };
        let known = Known {
            possible: self.possible(),
            key: self.choices.key,
            keyboard: self.keyboard.as_ref().and_then(|(_, k)| k.clone()),
            languages: self.languages.clone(),
            recognizes: self.recognizes(),
            microphones: self.microphones.as_ref().map(|(_, m)| m.clone()).unwrap_or_default(),
            ready: self.ready.clone(),
            computers: self.computers.clone(),
            checks: self.checks.clone(),
            testing,
            tested: self.tested.clone(),
            level,
            hearer: self.hearer.as_ref().map(Hearer::told).unwrap_or_default(),
            models: self.models.clone(),
            keyed: self.keyed.clone(),
        };
        KNOWN.with(|k| *k.borrow_mut() = known);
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
                look.after = s.after.is_some() || s.hearing.slow();
                look.loading = s.hearing.loading() && look.elapsed >= LOADS_SEEN;
                look.ending = match (look.after, s.waiting.is_some()) {
                    _ if look.loading => LOADS,
                    (true, _) => "Transcribing…",
                    (false, true) if self.tidies_into_english() => "Translating…",
                    (false, true) => "Tidying…",
                    (false, false) => "Finishing…",
                };
                if let Some(hearer) = s.after.as_ref().or_else(|| self.hearer.as_ref().filter(|h| h.stream.is_some())) {
                    look.language = hearer.told();
                }
                if matches!(self.english, Some(Ok(_))) {
                    look.language += ", in English";
                }
                if let Target::Terminal(_, id) = s.target {
                    let (text, settled) = s.so_far(look.finishing, now);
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
                let (text, settled) = s.so_far(matches!(self.phase, Phase::Finishing(..)), now);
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
            let _ = writeln!(out, "voice-{} {} {} {} {} {}", hit.word(), hit.word(), r.x, r.y, r.width, r.height);
        }
        if let Some(note) = self.note.as_ref().filter(|n| n.until > now) {
            let _ = writeln!(out, "voice-note 0 0 0 0 {}", note.text);
        }
        SIGN_DRAWN.with(|sign| {
            if let Some((r, sign)) = &*sign.borrow() {
                let place = if sign.floats { "foot" } else { "strip" };
                let _ = writeln!(out, "voice-sign {place} {} {} {} {} {}", r.x, r.y, r.width, r.height, sign.named);
            }
        });
    }
}

/// Whether a press while talking finishes it, and then whether the words are
/// sent once they land. Return finishes; the key that sends in a chat sends
/// too, where that is or can be ⌘Return as where it is Return. In a field that
/// sends nothing by itself ⌘Return is for what is about it: see
/// [`fields::first`].
fn finishes(key: &Key, target: &Target) -> Option<bool> {
    let held = key.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
    if target.at_caret() {
        return (matches!(key.code, 0x24 | 0x4c) && held == 0).then_some(false);
    }
    let command = held == if cfg!(target_os = "linux") { modifiers::CONTROL } else { modifiers::COMMAND };
    (matches!(key.code, 0x24 | 0x4c) && (held == 0 || command && super::talk::send_with() != crate::settings::SendWith::Return)).then(|| super::talk::sends(key, super::talk::send_held()))
}

/// A hearing with no microphone: a recording kept, heard again.
struct Done;

impl Hearing for Done {
    fn take(&mut self) -> Vec<Heard> {
        Vec::new()
    }
    fn level(&self) -> (f32, f32, u64) {
        (0., 0., 0)
    }
    fn running(&self) -> bool {
        true
    }
    fn moved(&self) -> bool {
        false
    }
    fn again(&mut self) -> Result<(), Failure> {
        Ok(())
    }
    fn finish(&mut self) {}
    fn cancel(&mut self) {}
}

impl Session {
    fn failed_or_done(&self) -> bool {
        self.failure.is_some() || self.ended
    }

    /// What was heard until now, as it shows: with what was misheard put
    /// right, and how many bytes of it stand, all where one stopped.
    fn so_far(&self, finishing: bool, now: Instant) -> (String, usize) {
        let text = words::cleaned(&self.heard(), &self.language, &[]);
        let settled = if finishing { text.len() } else { settled_of(self, &text, now) };
        self.own.words.right_to(&text, settled, self.own.turkish)
    }
}

impl Own {
    /// What was said, on one line, its misheard words put right.
    fn right(&self, said: &str) -> String {
        let flat: String = said.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        self.words.right(&flat, self.turkish)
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
    use crate::app::windows::{Own, enter};

    /// A press is for what was drawn of talking in the window it is in, and
    /// a window that covers its own leaves the others'.
    #[test]
    fn a_microphone_is_hit_in_the_window_that_drew_it() {
        let at = Rect { x: 10, y: 10, width: 20, height: 20 };
        let (one, other) = (Own::default(), Own::default());
        let _here = enter(&one);
        drawn(Hit::Mic, at);
        {
            let _here = enter(&other);
            assert_eq!((hit(15., 15.), hits().len()), (None, 0));
            hide();
        }
        assert_eq!(hit(15., 15.), Some((Hit::Mic, at)));
    }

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

    /// Return while one talks stops and sends; where ⌘Return is what sends,
    /// that does, and Return stops with the words left to be read.
    #[test]
    fn the_key_that_sends_ends_talking_and_sends_what_was_said() {
        let command = if cfg!(target_os = "linux") { modifiers::CONTROL } else { modifiers::COMMAND };
        let into = |target: Target| move |code: u16, held: usize| finishes(&Key { kind: Some(KeyKind::Down), code, modifiers: held, ..Key::default() }, &target);
        let pressed = into(Target::NewWork(1));
        // A comment is sent by its own keys, which it is left to.
        let comment = into(Target::Field(1, "Comment"));
        for code in [0x24, 0x4c] {
            assert_eq!([0, command, modifiers::SHIFT, command | modifiers::SHIFT].map(|held| comment(code, held)), [Some(false), None, None, None]);
            assert_eq!([0, command, modifiers::SHIFT, modifiers::OPTION].map(|held| pressed(code, held)), [Some(true), None, None, None]);
            let _held = crate::app::talk::ByCommandReturn::new();
            assert_eq!([0, command, modifiers::SHIFT, modifiers::OPTION, command | modifiers::OPTION].map(|held| pressed(code, held)), [Some(false), Some(true), None, None, None]);
        }
        assert_eq!(pressed(0x31, 0), None);
    }

    /// What is said of the key that talks follows the way it is set to and
    /// the key Start Talking has: another than the one it comes with is not
    /// told as it is let go, so it is never said to be held.
    #[test]
    fn the_talk_key_is_said_as_it_is_set_and_only_the_given_one_as_held() {
        use shortcuts::Keymap;
        let said = || KeyMode::ALL.map(KeyMode::line);
        let press = |held: usize| is_held(&Key { kind: Some(KeyKind::Down), code: KEY_CODE, modifiers: held, ..Key::default() });
        let given = given_key().expect("the menus give it one");
        let key = given.label();
        assert_eq!(key, if cfg!(target_os = "macos") { "⇧⌘Space" } else { "Ctrl+Shift+Space" });
        assert_eq!(said(), [format!("Hold {key} while you talk, or press it once to start and again to stop."), format!("Talk while you hold {key}; letting go stops."), format!("Press {key} to start talking and again to stop.")]);
        assert_eq!((talk_key(), press(KEY_HELD), press(KEY_HELD | modifiers::OPTION)), (Some((key.clone(), true)), true, false));
        assert_eq!(Hit::Mic.tip(false, false), Some(format!("Talk instead of typing ({key})")));
        // One of the person's own beside it: that one can still be held.
        let own = shortcuts::parse("ctrl+f5=close_tab").expect("a line").chord;
        let line = shortcuts::line(&own, Command::Talk);
        shortcuts::set(Keymap::of(std::slice::from_ref(&line), &[]));
        assert_eq!((talk_key(), press(KEY_HELD)), (Some((key.clone(), true)), true));
        // In its place: that key starts and stops, and the old one is free.
        shortcuts::set(Keymap::of(&[line, shortcuts::unbound(given)], &[]));
        let other = own.label();
        let both = format!("{other} starts talking and stops it. Only {key} can be held.");
        assert_eq!(said(), [both.clone(), both, format!("Press {other} to start talking and again to stop.")]);
        assert_eq!((talk_key(), press(KEY_HELD)), (Some((other.clone(), false)), false));
        assert_eq!(Hit::Mic.tip(true, false), Some(format!("Stop and keep what you said ({other})")));
        // None at all.
        shortcuts::set(Keymap::of(&[shortcuts::unbound(given)], &[]));
        assert!(said().iter().all(|line| line == "Start Talking has no key. Give it one in Keyboard Shortcuts."));
        assert_eq!((talk_key(), press(KEY_HELD), Hit::Done.tip(true, false).as_deref()), (None, false, Some("Stop and keep what you said")));
    }

    #[test]
    fn the_settings_of_talking_are_read_and_written_as_the_file_has_them() {
        let mut c = Choices::default();
        let hears = if cfg!(target_os = "macos") { "voice-hears = apple" } else { "voice-hears =" };
        assert_eq!(c.to_string(), format!("voice = on\nvoice-language = keyboard\nvoice-key = press-or-hold\nvoice-sends = off\nvoice-silence = 30\nvoice-words =\n{hears}\nvoice-models =\nvoice-server =\nvoice-microphone =\nvoice-tidy = fillers\n"));
        assert!(c.set("voice-hears", "openai").is_ok() && c.set("voice-hears", "computer studio").is_ok() && c.set("voice-hears", "nobody").is_err());
        assert!(c.set("voice-server", "http://box:8000/v1").is_ok() && c.set("voice-server", "box\nurl").is_err());
        assert!(c.set("voice-tidy", "openai gpt-5-mini").is_ok() && c.set("voice-tidy", "elevenlabs x").is_err());
        let models = c.with_model("openai", "whisper-1");
        c.set("voice-models", &models).unwrap();
        assert_eq!(c.model("openai").as_deref(), Some("whisper-1"));
        c.set("voice-language", "tr_TR").unwrap();
        assert_eq!(c.language, "tr-TR");
        assert!(c.set("voice-language", "../etc").is_err() && c.set("voice-language", "").is_err());
        c.set("voice-silence", "off").unwrap();
        assert_eq!(c.silence, 0);
        assert!(c.set("voice-silence", "2").is_err() && c.set("voice-silence", "-1").is_err());
        // Several in one line as ever, and one a line with what it is
        // misheard as.
        c.set("voice-words", "Moonship, moonship ,GitHub,, Claude Code").unwrap();
        c.set("voice-words", "hava-durumu = hava durumu, hava durum").unwrap();
        assert_eq!(c.words_in("").terms(), ["Moonship", "GitHub", "Claude Code", "hava-durumu"]);
        assert_eq!(c.words_in("Orbit = or bit").terms()[0], "Orbit", "those of the project first");
        assert!(c.to_string().contains("\nvoice-words = Moonship, moonship ,GitHub,, Claude Code\nvoice-words = hava-durumu = hava durumu, hava durum\n"), "{c}");
        assert!(c.set("voice-words", &"x".repeat(2001)).is_err() && c.set("voice-words", "= mun şip").is_err());
        assert_eq!(c.words_in("").terms().len(), 4, "and a line refused leaves the others");
        // The microphones, in the order they are used.
        c.set("voice-microphone", "Desk = usb:7,1").unwrap();
        c.set("voice-microphone", "built-in").unwrap();
        c.set("voice-microphone", "").unwrap();
        assert_eq!(microphones::ids(&c.microphone), ["usb:7,1", "built-in"]);
        assert!(c.to_string().contains("\nvoice-microphone = Desk = usb:7,1\nvoice-microphone = built-in\n"), "{c}");
        assert!(c.set("voice-microphone", "a\u{7}").is_err());
        assert!((0..8).any(|n| c.set("voice-microphone", &format!("m{n}")).is_err()), "there is room for some");
        assert!(c.set("voice-english", "on").is_ok() && c.english && c.set("voice-english", "yes").is_err());
        assert!(c.to_string().contains("\nvoice-language = tr-TR\nvoice-english = on\n"), "{c}");
        assert!(c.set("voice-key", "hold").is_ok() && c.key == KeyMode::Hold);
    }
}

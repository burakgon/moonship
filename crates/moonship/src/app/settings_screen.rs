//! The settings card: every setting in three groups, a row each, its
//! control at the right. A change is written to the settings file at once,
//! its own line and no other, as a person would write it, and the window
//! behind shows it. What a new Terminal runs and where it starts are typed:
//! what a field says is kept when it loses the keyboard, on Return and when
//! the card closes; Escape leaves it as its setting was. What the settings
//! would not take is said in red under its row, as is what is wrong in the
//! file.
use super::{
    card::{self, Paint, tint},
    glyphs::Style,
    icons::Icon,
    multiline, picker,
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::{TextField, visible},
    theme::{self, Theme},
    updater::Mode,
};
use crate::agents;
use crate::settings::{self, Problem, Settings};
use desktop::window::{self, Event, Key, KeyKind, MouseKind, OptionKey, Pointer, View, Waker, modifiers};
use std::fmt::Write as _;
use std::sync::mpsc;
use std::time::Instant;

/// How the App looks: as macOS does, or always light, or always dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Auto,
    Light,
    Dark,
}

/// A control of the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// The Esc beside the title.
    Close,
    Look(Look),
    /// The theme while the system is light, and while it is dark.
    Light,
    Dark,
    Font,
    Smaller,
    Larger,
    /// The fields: what a new Terminal runs, and where it starts.
    Command,
    Folder,
    Option,
    /// The bar at the window's bottom, on or off.
    Bar,
    Sounds,
    /// Whether agents at work keep the computer awake.
    Awake,
    Updates,
    OpenAs,
    /// What Return does in a chat while its agent works.
    Return,
    /// Whether a chat its plan stopped goes on when the plan starts anew.
    GoOn,
    /// The Agents page, where each computer's profiles are set up.
    Profiles,
    /// The profile that writes commit messages and pull requests.
    Writer,
    /// Whether the computer looks at its workspaces' pull requests.
    PullWatch,
    /// The card that sets up Moonship's skill and hook in the agents.
    Agents,
    File,
    /// How much of an agent's work a chat shows.
    Steps,
    /// The Shortcuts page, where each command's keys are changed.
    Shortcuts,
    /// The page of what rings.
    Notifications,
    /// Talking instead of typing (0.29), on or off; the language it hears,
    /// how its key works, whether Return is pressed after it, when it stops
    /// by itself, and the person's own words.
    Voice,
    Language,
    TalkKey,
    Sends,
    Silence,
    Words,
    /// The Browser Profiles page.
    Browser,
    /// The Projects page: where projects and workspaces go, and cleanup.
    Projects,
}

/// What the window is to do after an event.
#[derive(Debug, Default, PartialEq)]
pub enum Outcome {
    #[default]
    Stay,
    Close,
    /// The native menu of a control, under it.
    Menu(Part, Rect),
    /// The question about setting up the agents, over the card.
    Agents,
    /// The Agents card.
    Profiles,
    /// The settings file, in the editor the system has for it.
    File,
    /// The Shortcuts page, in place of the rows.
    Shortcuts,
    /// The page of what rings.
    Notifications,
    /// The Browser Profiles page.
    Browser,
    /// The Projects page.
    Projects,
}

/// What an event asks of the window: settings to write, in order and as
/// the file says them, then the rest. A setting that cannot be written
/// stops what comes after it.
#[derive(Debug, Default, PartialEq)]
pub struct Answer {
    pub writes: Vec<(&'static str, String)>,
    pub then: Outcome,
}

impl From<Outcome> for Answer {
    fn from(then: Outcome) -> Self {
        Answer { writes: Vec::new(), then }
    }
}

/// What the settings say now, and the themes chosen last of each kind.
pub struct Now<'a> {
    pub settings: &'a Settings,
    pub chosen: (Theme, Theme),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    Theme,
    Light,
    Dark,
    Font,
    Size,
    Bar,
    Command,
    Folder,
    Option,
    Sounds,
    Awake,
    Updates,
    OpenAs,
    Return,
    GoOn,
    Profiles,
    Writer,
    PullWatch,
    /// Moonship's skill and hook in the agents.
    Skill,
    Steps,
    Shortcuts,
    Notifications,
    Voice,
    Language,
    TalkKey,
    Sends,
    Silence,
    Words,
    /// The browser's profiles and the cookies brought into them.
    Browser,
    Projects,
}

/// The group of talking's rows: only where this Mac can hear.
const VOICE: &str = "Voice";

const GROUPS: [(&str, &[Row]); 6] = [
    ("Look", &[Row::Theme, Row::Light, Row::Dark, Row::Font, Row::Size, Row::Bar]),
    ("Terminal", &[Row::Command, Row::Folder, Row::Option]),
    ("Moonship", &[Row::Sounds, Row::Awake, Row::Updates, Row::OpenAs, Row::Steps, Row::Return, Row::GoOn, Row::Shortcuts, Row::Notifications]),
    ("Agents", &[Row::Profiles, Row::Writer, Row::PullWatch, Row::Skill]),
    ("Projects", &[Row::Projects]),
    (VOICE, &[Row::Voice, Row::Language, Row::TalkKey, Row::Sends, Row::Silence, Row::Words]),
];

/// The browser's group: of macOS's browser alone for now.
const BROWSER: &[(&str, &[Row])] = if cfg!(target_os = "macos") { &[("Browser", &[Row::Browser])] } else { &[] };

impl Row {
    fn label(self) -> &'static str {
        match self {
            Row::Theme => "Theme",
            Row::Light => "When light",
            Row::Dark => "When dark",
            Row::Font => "Font",
            Row::Size => "Text size",
            Row::Bar => "Bar at the bottom",
            Row::Command => "New Terminals run",
            Row::Folder => "New Terminals open in",
            Row::Option if cfg!(target_os = "linux") => "Alt key",
            Row::Option => "Option key",
            Row::Sounds => "Sounds",
            Row::Awake => "Keep awake while agents work",
            Row::Updates => "Updates",
            Row::OpenAs => "Agents open as",
            Row::Return => "Return while an agent works",
            Row::GoOn => "Chats go on at a reset",
            Row::Profiles => "Profiles",
            Row::Writer => "Writes commit messages and pull requests",
            Row::PullWatch => "Watch pull requests",
            Row::Skill => "Moonship's skill and hook",
            Row::Steps => "Chats show",
            Row::Shortcuts => "Keyboard shortcuts",
            Row::Notifications => "Notifications",
            Row::Voice => "Talk instead of typing",
            Row::Language => "Language",
            Row::TalkKey => "Talk key",
            Row::Sends => "Send when I stop",
            Row::Silence => "Stop after silence",
            Row::Words => "Your words",
            Row::Browser => "Profiles and cookies",
            Row::Projects => "Projects",
        }
    }

    /// How the seam names it: its title, in small letters with hyphens.
    fn word(self) -> String {
        self.label().to_lowercase().replace('\'', "").replace(' ', "-")
    }

    /// The quiet line under its title, where the title cannot say it all:
    /// what the setting does, as it is chosen now.
    fn line(self, settings: &Settings) -> Option<String> {
        Some(match self {
            Row::Theme | Row::Light | Row::Dark | Row::Font | Row::Size => return None,
            Row::Bar => "What each plan has left, running servers and agent updates, under the window.".into(),
            Row::Command => "A program with its arguments, such as /bin/zsh -l. Empty runs your login shell.".into(),
            Row::Folder => "The folder of a Terminal that belongs to no workspace.".into(),
            Row::Option => option_line(settings.option),
            Row::Sounds => "A tone when an agent is done, runs into an error or waits for you.".into(),
            Row::Awake => format!("{} does not sleep while an agent works. The display still may.", if cfg!(target_os = "linux") { "This computer" } else { "This Mac" }),
            Row::Updates => updates_line(settings.updates).into(),
            Row::OpenAs => open_as_line(settings.chat).into(),
            Row::Return => return_line(settings.return_waits).into(),
            Row::GoOn => "A chat its plan stopped sends “continue” once the plan starts anew, unless you write first.".into(),
            Row::Profiles => "Accounts, programs and what each agent starts with.".into(),
            Row::Writer => "The agent that writes them when you press the sparkle beside the field. By default the workspace's own.".into(),
            Row::PullWatch => "Looks at GitHub every two minutes for the workspaces that are open: marks in the list, and alerts when checks fail, a review comes or it merges.".into(),
            Row::Skill => "Tells Claude Code and Codex how to use Moonship from a Terminal.".into(),
            Row::Steps => format!("{} Also chosen at the top of every chat.", settings.steps.about()),
            Row::Shortcuts => "The keys of every command. Change any of them, or take Ghostty’s.".into(),
            Row::Notifications => "What rings for each kind, your own sound, quiet hours.".into(),
            Row::Voice | Row::Language | Row::TalkKey | Row::Sends | Row::Silence | Row::Words => voice_line(self, settings),
            Row::Browser => "Pages of each profile keep their own sign-ins. Cookies come along from Chrome, Safari or Firefox.".into(),
            Row::Projects => "Where projects and their workspaces go, branch names, and cleanup.".into(),
        })
    }

    /// The row a setting of the file is shown in.
    fn named(name: &str) -> Option<Row> {
        Some(match name {
            "theme" => Row::Theme,
            "font" => Row::Font,
            "font-size" => Row::Size,
            "bar" => Row::Bar,
            "command" => Row::Command,
            "folder" => Row::Folder,
            "option" => Row::Option,
            "sounds" => Row::Sounds,
            "awake" => Row::Awake,
            "updates" => Row::Updates,
            "agents-open-as" => Row::OpenAs,
            "chat-steps" => Row::Steps,
            "writer" => Row::Writer,
            "pull-watch" => Row::PullWatch,
            "return-while-working" => Row::Return,
            "keybind" | "ghostty-keys" => Row::Shortcuts,
            "go-on-at-reset" => Row::GoOn,
            "voice" => Row::Voice,
            "voice-language" => Row::Language,
            "voice-key" => Row::TalkKey,
            "voice-sends" => Row::Sends,
            "voice-silence" => Row::Silence,
            "voice-words" => Row::Words,
            _ => return None,
        })
    }

    fn of(part: Part) -> Option<Row> {
        Some(match part {
            Part::Look(_) => Row::Theme,
            Part::Light => Row::Light,
            Part::Dark => Row::Dark,
            Part::Font => Row::Font,
            Part::Smaller | Part::Larger => Row::Size,
            Part::Bar => Row::Bar,
            Part::Command => Row::Command,
            Part::Folder => Row::Folder,
            Part::Option => Row::Option,
            Part::Sounds => Row::Sounds,
            Part::Awake => Row::Awake,
            Part::Updates => Row::Updates,
            Part::OpenAs => Row::OpenAs,
            Part::Return => Row::Return,
            Part::GoOn => Row::GoOn,
            Part::Profiles => Row::Profiles,
            Part::Writer => Row::Writer,
            Part::PullWatch => Row::PullWatch,
            Part::Agents => Row::Skill,
            Part::Steps => Row::Steps,
            Part::Shortcuts => Row::Shortcuts,
            Part::Notifications => Row::Notifications,
            Part::Voice => Row::Voice,
            Part::Language => Row::Language,
            Part::TalkKey => Row::TalkKey,
            Part::Sends => Row::Sends,
            Part::Silence => Row::Silence,
            Part::Words => Row::Words,
            Part::Browser => Row::Browser,
            Part::Projects => Row::Projects,
            Part::Close | Part::File => return None,
        })
    }
}

/// What Option does, as a person would say it.
fn option_label(option: OptionKey) -> &'static str {
    match option {
        OptionKey::AltOnUsLayouts => "Alt on U.S. keyboards",
        OptionKey::Types => "Types characters",
        OptionKey::Alt => "Works as Alt",
        OptionKey::LeftAlt => "Left is Alt, right types",
        OptionKey::RightAlt => "Right is Alt, left types",
    }
}

/// What Option does by the choice, in a sentence; Alt, on Linux.
fn option_line(option: OptionKey) -> String {
    let line = match option {
        OptionKey::AltOnUsLayouts => "Option is Alt on a U.S. layout. On every other layout it types its characters, such as { } and @.",
        OptionKey::Types => "Option types its characters on every layout.",
        OptionKey::Alt => "Option is Alt on every layout.",
        OptionKey::LeftAlt => "The left Option is Alt; the right one types its characters.",
        OptionKey::RightAlt => "The right Option is Alt; the left one types its characters.",
    };
    if cfg!(target_os = "linux") { line.replace("Option is Alt", "The Alt key is Alt").replace("Option types", "The Alt key types").replace("Option", "Alt") } else { line.to_owned() }
}

/// What a row of talking says under its title, as it is chosen now.
fn voice_line(row: Row, settings: &Settings) -> String {
    use crate::app::voice::{KEY_SHOWN, KEYBOARD, known};
    let voice = &settings.voice;
    match row {
        Row::Voice => format!("Hold {KEY_SHOWN} or click the microphone in a chat, and what you say is written where you type. Heard on this Mac alone; nothing is sent anywhere."),
        Row::Language => match known().keyboard.filter(|_| voice.language == KEYBOARD) {
            Some(name) => format!("{name} now, from the keyboard. Add languages in System Settings, Keyboard, Dictation."),
            None if voice.language == KEYBOARD => "This Mac recognizes no language of the keyboard by itself. Add one in System Settings, Keyboard, Dictation.".into(),
            None => "Only languages this Mac recognizes by itself are listed. Add one in System Settings, Keyboard, Dictation.".into(),
        },
        Row::TalkKey => voice.key.line().into(),
        Row::Sends if voice.sends => "Return is pressed for you once your words are in a chat or on the New Workspace page. Never in a Terminal.".into(),
        Row::Sends => "Your words wait in the field for you to read and send. Return while you talk stops and sends them.".into(),
        Row::Silence if voice.silence == 0 => "Listening goes on until you stop it.".into(),
        Row::Silence => "Talking you started with a press stops after this long without a word. A hold never does.".into(),
        _ => "Names and words to hear as you write them, a comma between each. Project and workspace names are known already.".into(),
    }
}

/// How long a silence is, in words.
fn silence_label(seconds: u32) -> String {
    match seconds {
        0 => "Never".into(),
        60 => "1 minute".into(),
        n if n % 60 == 0 => format!("{} minutes", n / 60),
        n => format!("{n} seconds"),
    }
}

/// The name of the language talking hears.
fn language_label(id: &str) -> String {
    if id == crate::app::voice::KEYBOARD {
        return "Follow the keyboard".into();
    }
    crate::app::voice::known().languages.iter().flatten().find(|l| l.id == id).map_or_else(|| id.to_owned(), |l| l.name.clone())
}

/// What a choice of updates does, in a sentence.
fn updates_line(mode: Mode) -> &'static str {
    match mode {
        Mode::Download => "A new version comes down by itself and installs when you quit or click it. Open work is kept.",
        Mode::Check => "Moonship asks before it installs a new version. Open work is kept.",
        Mode::Off => "Moonship looks for a new version only when you choose Check for Updates.",
    }
}

/// What an agent opens as, in a sentence.
/// The writer a setting names, as the card shows it: by its agent where
/// it is one as installed.
fn writer_label(writer: &str) -> String {
    match writer {
        "" => "The Workspace's Agent".into(),
        _ => agents::Agent::named(writer).map_or_else(|| visible(writer), |agent| agent.title().to_owned()),
    }
}

fn open_as_line(chat: bool) -> &'static str {
    if chat {
        "A chat: the conversation as messages, where the agent can be one. Its own screen shows the same conversation; either switches to the other."
    } else {
        "The agent's own screen. A chat shows the same conversation as messages; either switches to the other."
    }
}

/// What Return does in a chat while its agent works, as the menu says it.
fn return_label(waits: bool) -> &'static str {
    if waits { "Waits its turn" } else { "Adds to its turn" }
}

/// What Return does while an agent works, in a sentence.
fn return_line(waits: bool) -> &'static str {
    if waits {
        "A message written while the agent works waits until it is done; ⌘↩ adds it to what it does now."
    } else {
        "A message written while the agent works goes into what it does now; ⌘↩ makes it wait its turn. One that cannot take it makes it wait."
    }
}

/// What the row of the skill says at its right, and its button: nothing
/// but the button until the state is read.
fn skill_says(state: Option<&agents::SetUp>) -> (Option<(String, bool)>, &'static str) {
    let Some(state) = state else { return (None, "Set Up…") };
    match (state.done.is_empty(), state.left.is_empty()) {
        (false, true) => (Some(("✓ Set up".into(), true)), "Set Up Again…"),
        (true, _) => (Some(("Not set up".into(), false)), "Set Up…"),
        (false, false) => {
            let names: Vec<&str> = state.done.iter().map(|agent| agent.title()).collect();
            let named = match names.as_slice() {
                [one] => (*one).to_owned(),
                [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
                [] => String::new(),
            };
            // Not all of it: in the second ink, as "Not set up"; the
            // green and the tick are for all of it.
            (Some((format!("Set up for {named}"), false)), "Set Up…")
        }
    }
}

fn updates_label(mode: Mode) -> &'static str {
    match mode {
        Mode::Download => "Install by themselves",
        Mode::Check => "Ask first",
        Mode::Off => "Never",
    }
}

/// How the settings say the App looks.
fn look(settings: &Settings) -> Look {
    match settings.theme {
        (light, dark) if light != dark => Look::Auto,
        (theme, _) if theme.is_dark() => Look::Dark,
        _ => Look::Light,
    }
}

/// The theme setting for a look, with the themes of each kind chosen.
fn theme_value(look: Look, (light, dark): (Theme, Theme)) -> String {
    match look {
        Look::Auto => format!("{}/{}", light.name, dark.name),
        Look::Light => light.name.to_owned(),
        Look::Dark => dark.name.to_owned(),
    }
}

/// A quiet line in the lines it takes in `room` points.
fn wrapped(text: &str, room: f64) -> Vec<String> {
    let ranges = Style::Message.face(|font| multiline::lines_in(text, room, font, |s| font.and_then(|f| f.line(s)).map_or(0., |l| l.bounds().0)));
    ranges.into_iter().map(|range| text[range].trim_end().to_owned()).collect()
}

/// Why a setting was not kept, from a capital.
pub(super) fn capitalized(why: &str) -> String {
    why.chars().take(1).flat_map(char::to_uppercase).chain(why.chars().skip(1)).collect()
}

/// How a field is left keeping what it says: Return and Tab stay while
/// that cannot be kept; a click elsewhere and closing the card let it go
/// when they come again after that was said. Escape keeps nothing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Leave {
    Stay,
    Go,
}

/// Sizes, in points.
const TOP: f64 = 42.;
const ROW: f64 = 40.;
/// A row with a line under its title: the air over the title, the title,
/// a line, and the air under the last.
const AIR: f64 = 9.;
const TITLE: f64 = 18.;
const QUIET: f64 = 16.;
const LINE: f64 = 16.;
const CONTROL: f64 = 28.;
const FIELD: f64 = 250.;

pub struct SettingsScreen {
    /// The Shortcuts page, while it shows in place of the rows.
    pub keys: Option<super::shortcuts_page::ShortcutsPage>,
    /// The monospaced fonts installed, listed when first wanted.
    fonts: Option<Vec<String>>,
    focus: Option<Part>,
    hover: Option<Part>,
    /// The control pressed, where it was then: a click counts where it was
    /// made though the rows move as it leaves a field.
    held: Option<(Part, Rect)>,
    /// The field typed in, and what it says.
    typing: Option<(Part, TextField)>,
    /// What a field said when it was left to be written, until the window
    /// says whether it was.
    left: Option<(Part, String)>,
    /// Why what was asked last was not kept, by its row; and what the field
    /// said then.
    refused: Option<(Option<Row>, String)>,
    told: Option<String>,
    /// The file's problems, each by the row of the setting its line names.
    problems: Vec<(Option<Row>, String)>,
    read: Vec<Problem>,
    /// How far the rows are scrolled, in points.
    top: f64,
    /// How far Moonship's skill and hook are set up, once read beside the
    /// window; and the reading.
    skill: Option<agents::SetUp>,
    reading: Option<mpsc::Receiver<agents::SetUp>>,
    /// The field kept last, for Saved beside it, and when.
    saved: Option<(Part, Instant)>,
}

struct Laid {
    row: Row,
    label: Rect,
    /// The quiet line under the title, a rectangle a line.
    lines: Vec<(String, Rect)>,
    /// What the row of the skill says is so, left of its button.
    state: Option<Rect>,
    controls: Vec<(Part, Rect)>,
    /// The text size, between its buttons.
    value: Option<Rect>,
    says: Vec<(String, Rect)>,
    rule: Rect,
}

struct Form {
    card: Rect,
    title: Rect,
    close: Rect,
    /// What scrolls: all under the title.
    view: Rect,
    heads: Vec<(&'static str, Rect)>,
    rows: Vec<Laid>,
    end: Vec<(String, Rect)>,
    file: Rect,
    scrolled: i32,
    most: i32,
}

impl Form {
    fn controls(&self) -> impl Iterator<Item = (Part, Rect)> + '_ {
        let rows = self.rows.iter().flat_map(|laid| laid.controls.iter().copied());
        rows.chain([(Part::File, self.file)]).filter(|(_, r)| r.y >= self.view.y && r.y + r.height <= self.view.y + self.view.height)
    }

    fn rect(&self, part: Part) -> Option<Rect> {
        let rows = self.rows.iter().flat_map(|laid| laid.controls.iter().copied());
        rows.chain([(Part::File, self.file), (Part::Close, self.close)]).find(|(p, _)| *p == part).map(|(_, r)| r)
    }
}

/// Every setting, for Search to find it by name: the seam's word for its
/// row, its title, its group, and the names its lines have in the file.
pub fn findable() -> Vec<(String, &'static str, &'static str, String)> {
    const KEYS: [&str; 13] = ["theme", "font", "font-size", "bar", "command", "folder", "option", "sounds", "awake", "updates", "agents-open-as", "keybind", "ghostty-keys"];
    GROUPS
        .iter()
        .flat_map(|(group, rows)| rows.iter().map(move |row| (row, *group)))
        .map(|(row, group)| {
            let keys: Vec<String> = KEYS.iter().filter(|key| Row::named(key) == Some(*row)).map(|key| key.replace('-', " ")).collect();
            (row.word(), row.label(), group, keys.join(" "))
        })
        .collect()
}

impl SettingsScreen {
    /// Puts the keyboard on the setting the seam calls `word`, in sight, as
    /// Search found it by name.
    pub fn show(&mut self, word: &str, now: &Now, size: (usize, usize), scale: f64) {
        let form = self.form(now, size, scale);
        let Some(laid) = form.rows.iter().find(|laid| laid.row.word() == word) else { return };
        self.focus = laid.controls.first().map(|(part, _)| *part);
        self.reveal(now, size, scale);
    }

    pub fn new() -> Self {
        Self { keys: None, fonts: None, focus: None, hover: None, held: None, typing: None, left: None, refused: None, told: None, problems: Vec::new(), read: Vec::new(), top: 0., skill: None, reading: None, saved: None }
    }

    /// Reads how far Moonship is set up in the agents, beside the window:
    /// the row shows its button alone until that is known.
    pub fn read_skill(&mut self, waker: Waker) {
        let (tx, rx) = mpsc::channel();
        let reading = std::thread::Builder::new().name("skill-state".into()).spawn(move || {
            if let Ok(state) = agents::set_up()
                && tx.send(state).is_ok()
            {
                waker.wake();
            }
        });
        self.reading = reading.is_ok().then_some(rx);
    }

    /// Takes what was read, and lets Saved go once its moment is over:
    /// whether the card changed.
    pub fn wake(&mut self) -> bool {
        let mut changed = false;
        if let Some(reading) = &self.reading {
            match reading.try_recv() {
                Ok(state) => (self.skill, self.reading, changed) = (Some(state), None, true),
                Err(mpsc::TryRecvError::Disconnected) => self.reading = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.saved.is_some_and(|(_, at)| at.elapsed() >= card::SAVED_FOR) {
            (self.saved, changed) = (None, true);
        }
        changed
    }

    /// A field's value was written: Saved stands beside it a moment.
    pub fn saved(&mut self, name: &str) {
        let part = match name {
            "command" => Part::Command,
            "voice-words" => Part::Words,
            _ => Part::Folder,
        };
        self.saved = Some((part, Instant::now()));
    }

    /// The field Saved stands beside now.
    fn saved_now(&self) -> Option<Part> {
        self.saved.filter(|(part, at)| at.elapsed() < card::SAVED_FOR && self.typing.as_ref().is_none_or(|(open, _)| open != part)).map(|(part, _)| part)
    }

    /// The light and dark themes chosen last, `before` these `settings`.
    pub fn remembered(settings: &Settings, (light, dark): (Theme, Theme)) -> (Theme, Theme) {
        match look(settings) {
            Look::Auto => settings.theme,
            Look::Light => (settings.theme.0, dark),
            Look::Dark => (light, settings.theme.1),
        }
    }

    /// Takes what is wrong in the file: each line's setting from the file,
    /// for the row to say it under.
    pub fn problems(&mut self, problems: &[Problem]) {
        if self.read == problems {
            return;
        }
        self.read = problems.to_vec();
        if let Some(page) = &mut self.keys {
            page.read();
        }
        let text = settings::path().and_then(|path| std::fs::read_to_string(path).ok()).unwrap_or_default();
        let lines: Vec<&str> = text.lines().collect();
        self.problems = problems
            .iter()
            .map(|(line, problem)| {
                let named = lines.get(line.wrapping_sub(1)).and_then(|text| text.split('#').next()?.split_once('=')).map(|(name, _)| name.trim());
                (named.and_then(Row::named), format!("Line {line}: {problem}"))
            })
            .collect();
    }

    /// Whether a field has the keyboard.
    pub fn typing(&self) -> bool {
        self.keys.as_ref().map_or(self.typing.is_some(), super::shortcuts_page::ShortcutsPage::typing)
    }

    /// What Copy copies.
    pub fn selected(&self) -> Option<&str> {
        self.typing.as_ref()?.1.selected_text()
    }

    pub fn select_all(&mut self) {
        if let Some((_, field)) = &mut self.typing {
            field.select_all();
        }
    }

    /// Says why a setting could not be written. A field left for it has
    /// what it said again.
    pub fn refuse(&mut self, name: &str, why: String) {
        if let Some((part, text)) = self.left.take() {
            self.told = Some(text.clone());
            self.typing = Some((part, TextField::new(text, false)));
            self.focus = Some(part);
        }
        self.refused = Some((Row::named(name), capitalized(&why)));
        self.saved = None;
    }

    /// What a menu of the card offers: each choice, whether it holds, and
    /// the setting it writes.
    pub fn menu(&mut self, part: Part, now: &Now) -> Vec<(String, bool, &'static str, String)> {
        let (settings, chosen) = (now.settings, now.chosen);
        match part {
            Part::Light | Part::Dark => {
                let dark = part == Part::Dark;
                let held = if dark { chosen.1 } else { chosen.0 };
                let kinds = theme::every().into_iter().filter(|theme| theme.is_dark() == dark);
                kinds
                    .map(|theme| {
                        let both = if dark { (chosen.0, theme) } else { (theme, chosen.1) };
                        (theme.label().to_owned(), theme.name == held.name, "theme", theme_value(look(settings), both))
                    })
                    .collect()
            }
            Part::Font => self.families().iter().map(|font| (font.clone(), font.eq_ignore_ascii_case(&settings.font), "font", font.clone())).collect(),
            Part::Option => {
                settings::OPTION_KEYS.iter().map(|&(key, name)| (option_label(key).to_owned(), key == settings.option, "option", name.to_owned())).collect()
            }
            Part::Updates => [Mode::Download, Mode::Check, Mode::Off]
                .into_iter()
                .map(|mode| (updates_label(mode).to_owned(), mode == settings.updates, "updates", mode.name().to_owned()))
                .collect(),
            Part::OpenAs => [(true, "Chat", "chat"), (false, "Terminal", "terminal")]
                .into_iter()
                .map(|(chat, title, value)| (title.to_owned(), chat == settings.chat, "agents-open-as", value.to_owned()))
                .collect(),
            Part::Steps => settings::Steps::ALL.into_iter().map(|steps| (steps.name().to_owned(), steps == settings.steps, "chat-steps", steps.word().to_owned())).collect(),
            Part::Return => [(false, "adds"), (true, "waits")]
                .into_iter()
                .map(|(waits, value)| (return_label(waits).to_owned(), waits == settings.return_waits, "return-while-working", value.to_owned()))
                .collect(),
            Part::Language => {
                use crate::app::voice::{KEYBOARD, known};
                let held = &settings.voice.language;
                let keyboard = match known().keyboard {
                    Some(name) => format!("Follow the keyboard ({name})"),
                    None => "Follow the keyboard".into(),
                };
                let mut all = vec![(keyboard, held == KEYBOARD, "voice-language", KEYBOARD.to_owned())];
                let languages: Vec<_> = known().languages.unwrap_or_default().into_iter().filter(|l| l.on_device).collect();
                if held != KEYBOARD && !languages.iter().any(|l| l.id == *held) {
                    all.push((language_label(held), true, "voice-language", held.clone()));
                }
                all.extend(languages.into_iter().map(|l| (l.name, l.id == *held, "voice-language", l.id)));
                all
            }
            Part::TalkKey => crate::app::voice::KeyMode::ALL.into_iter().map(|key| (key.label().to_owned(), key == settings.voice.key, "voice-key", key.name().to_owned())).collect(),
            Part::Silence => crate::app::voice::SILENCES
                .into_iter()
                .map(|n| (silence_label(n), n == settings.voice.silence, "voice-silence", if n == 0 { "off".to_owned() } else { n.to_string() }))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The fonts a Terminal can use: the system's first, then every
    /// monospaced family installed.
    fn families(&mut self) -> &[String] {
        self.fonts.get_or_insert_with(|| {
            let mut fonts = desktop::font::monospaced_families().unwrap_or_default();
            fonts.retain(|font| !font.eq_ignore_ascii_case(settings::SYSTEM_FONT));
            fonts.insert(0, settings::SYSTEM_FONT.to_owned());
            fonts
        })
    }

    /// Whether a control can be used now: a theme of a kind the App does
    /// not show cannot.
    fn usable(part: Part, now: &Now) -> bool {
        match part {
            Part::Light => look(now.settings) != Look::Dark,
            Part::Dark => look(now.settings) != Look::Light,
            // Talking off, its choices wait.
            Part::Language | Part::TalkKey | Part::Sends | Part::Silence | Part::Words => now.settings.voice.on,
            Part::Browser => !BROWSER.is_empty(),
            _ => true,
        }
    }

    /// What a control shows.
    fn shows(part: Part, now: &Now) -> String {
        let settings = now.settings;
        match part {
            Part::Light => now.chosen.0.label().into(),
            Part::Dark => now.chosen.1.label().into(),
            Part::Font => visible(&settings.font),
            Part::Option => option_label(settings.option).into(),
            Part::Updates => updates_label(settings.updates).into(),
            Part::OpenAs => (if settings.chat { "Chat" } else { "Terminal" }).into(),
            Part::Steps => settings.steps.name().into(),
            Part::Return => return_label(settings.return_waits).into(),
            Part::Agents => "Set Up…".into(),
            Part::Profiles => "Open Agents".into(),
            Part::Writer => writer_label(&settings.writer),
            Part::Shortcuts => "Open Shortcuts".into(),
            Part::Notifications => "Choose…".into(),
            Part::Browser => "Open Profiles".into(),
            Part::Projects => "Open Projects".into(),
            Part::Command => visible(&settings.command),
            Part::Folder => visible(&settings.folder),
            Part::Smaller | Part::Larger => settings.font_size.to_string(),
            Part::Language => language_label(&settings.voice.language),
            Part::TalkKey => settings.voice.key.label().into(),
            Part::Silence => silence_label(settings.voice.silence),
            Part::Words => visible(&settings.voice.words),
            Part::Look(_) | Part::Bar | Part::Sounds | Part::Awake | Part::PullWatch | Part::GoOn | Part::Close | Part::File | Part::Voice | Part::Sends => String::new(),
        }
    }

    /// What a control says: the skill's button by what is set up.
    fn button(&self, part: Part, now: &Now) -> String {
        match part {
            Part::Agents => skill_says(self.skill.as_ref()).1.to_owned(),
            _ => Self::shows(part, now),
        }
    }

    /// The red sentences under a row, or at the end.
    fn says(&self, row: Option<Row>) -> Vec<String> {
        let refused = self.refused.iter().filter(|(of, _)| *of == row).map(|(_, why)| why.clone());
        let mut problems = self.problems.iter().filter(|(of, _)| *of == row).map(|(_, text)| text.clone());
        match row {
            // One for a row: the file tells the rest.
            Some(_) => refused.chain(problems.next()).take(1).collect(),
            None => {
                let mut all: Vec<String> = refused.chain(problems.by_ref().take(3)).collect();
                let more = problems.count();
                if more > 0 {
                    all.push(format!("And {more} more. Open the settings file to see them all."));
                }
                all
            }
        }
    }

    fn form(&self, now: &Now, size: (usize, usize), scale: f64) -> Form {
        let px = |n: f64| (n * scale).round() as i32;
        let wide = |style: Style, text: &str| (style.wide(text) * scale).ceil() as i32;
        let width = picker::place(size, scale, px(100.)).width;
        let pad = px(if width < px(400.) { 14. } else { 22. });
        let inner = (width - 2 * pad).max(0);
        let right = pad + inner;
        let wrap = |texts: Vec<String>| -> Vec<String> {
            let room = f64::from(inner) / scale;
            texts.iter().flat_map(|text| multiline::display_lines(text, room).into_iter().map(|range| text[range].trim_end().to_owned()).collect::<Vec<_>>()).collect()
        };
        // From the card's top, before it scrolls.
        let mut y = px(TOP);
        // How much of it the red sentences take.
        let mut said = 0;
        let (mut heads, mut rows) = (Vec::new(), Vec::new());
        let hears = crate::app::voice::known().possible;
        for &(name, group) in GROUPS.iter().chain(BROWSER) {
            if name == VOICE && !hears {
                continue;
            }
            y += px(16.);
            heads.push((name, Rect { x: pad, y, width: inner, height: px(16.) }));
            y += px(20.);
            for &row in group {
                let room = (inner - wide(Style::Title, row.label()) - px(12.)).max(px(40.));
                // Laid out on a middle at 0 first: the row's height follows
                // from how many lines its words take beside its controls.
                let at = |end: i32, width: i32, height: f64| Rect { x: end - width, y: -px(height) / 2, width, height: px(height) };
                let pop = |part: Part| (part, at(right, (wide(Style::Tab, &Self::shows(part, now)) + px(37.)).min(room), CONTROL));
                let (mut controls, mut value) = (Vec::new(), None);
                match row {
                    Row::Theme => {
                        let looks = [(Look::Auto, "Auto"), (Look::Light, "Light"), (Look::Dark, "Dark")];
                        let mut x = right - px(2.) - looks.iter().map(|(_, word)| wide(Style::Tab, word) + px(28.)).sum::<i32>();
                        for (look, word) in looks {
                            let width = wide(Style::Tab, word) + px(28.);
                            controls.push((Part::Look(look), Rect { x, y: -px(12.), width, height: px(24.) }));
                            x += width;
                        }
                    }
                    Row::Size => {
                        let larger = at(right, px(CONTROL), CONTROL);
                        let number = at(larger.x - px(2.), px(44.), CONTROL);
                        controls.extend([(Part::Smaller, at(number.x - px(2.), px(CONTROL), CONTROL)), (Part::Larger, larger)]);
                        value = Some(number);
                    }
                    Row::Command => controls.push((Part::Command, at(right, px(FIELD).min(room), CONTROL))),
                    Row::Folder => controls.push((Part::Folder, at(right, px(FIELD).min(room), CONTROL))),
                    Row::Bar => controls.push((Part::Bar, at(right, px(34.), 20.))),
                    Row::Sounds => controls.push((Part::Sounds, at(right, px(34.), 20.))),
                    Row::Awake => controls.push((Part::Awake, at(right, px(34.), 20.))),
                    Row::PullWatch => controls.push((Part::PullWatch, at(right, px(34.), 20.))),
                    Row::GoOn => controls.push((Part::GoOn, at(right, px(34.), 20.))),
                    Row::Voice => controls.push((Part::Voice, at(right, px(34.), 20.))),
                    Row::Sends => controls.push((Part::Sends, at(right, px(34.), 20.))),
                    Row::Words => controls.push((Part::Words, at(right, px(FIELD).min(room), CONTROL))),
                    Row::Language => controls.push(pop(Part::Language)),
                    Row::TalkKey => controls.push(pop(Part::TalkKey)),
                    Row::Silence => controls.push(pop(Part::Silence)),
                    Row::Profiles => controls.push((Part::Profiles, at(right, wide(Style::Tab, "Open Agents") + px(24.), CONTROL))),
                    Row::Shortcuts => controls.push((Part::Shortcuts, at(right, wide(Style::Tab, "Open Shortcuts") + px(24.), CONTROL))),
                    Row::Notifications => controls.push((Part::Notifications, at(right, wide(Style::Tab, "Choose…") + px(24.), CONTROL))),
                    Row::Skill => controls.push((Part::Agents, at(right, wide(Style::Tab, skill_says(self.skill.as_ref()).1) + px(24.), CONTROL))),
                    Row::Browser => controls.push((Part::Browser, at(right, wide(Style::Tab, "Open Profiles") + px(24.), CONTROL))),
                    Row::Projects => controls.push((Part::Projects, at(right, wide(Style::Tab, "Open Projects") + px(24.), CONTROL))),
                    Row::Light => controls.push(pop(Part::Light)),
                    Row::Dark => controls.push(pop(Part::Dark)),
                    Row::Font => controls.push(pop(Part::Font)),
                    Row::Option => controls.push(pop(Part::Option)),
                    Row::Updates => controls.push(pop(Part::Updates)),
                    Row::OpenAs => controls.push(pop(Part::OpenAs)),
                    Row::Steps => controls.push(pop(Part::Steps)),
                    Row::Writer => controls.push(pop(Part::Writer)),
                    Row::Return => controls.push(pop(Part::Return)),
                }
                let mut first = controls.iter().map(|(_, r)| r.x).min().unwrap_or(right);
                let mut state = None;
                if row == Row::Skill
                    && let (Some((words, _)), _) = skill_says(self.skill.as_ref())
                {
                    let w = wide(Style::Message, &words) + px(2.);
                    let r = Rect { x: first - px(10.) - w, y: -px(9.), width: w, height: px(18.) };
                    first = r.x;
                    state = Some(r);
                }
                let room = f64::from(first - pad - px(16.)).max(40. * scale) / scale;
                let words = row.line(now.settings).map(|line| wrapped(&line, room)).unwrap_or_default();
                let tall = if words.is_empty() { px(ROW) } else { px(AIR + TITLE + AIR) + px(QUIET) * words.len() as i32 };
                let mid = y + tall / 2;
                for (_, r) in &mut controls {
                    r.y += mid;
                }
                value = value.map(|r| Rect { y: r.y + mid, ..r });
                let state = state.map(|r| Rect { y: r.y + mid, ..r });
                let width = first - pad - px(12.);
                let label = if words.is_empty() { Rect { x: pad, y, width, height: px(ROW) } } else { Rect { x: pad, y: y + px(AIR), width, height: px(TITLE) } };
                let lines: Vec<_> = words.into_iter().enumerate().map(|(i, text)| (text, Rect { x: pad, y: y + px(AIR + TITLE) + px(QUIET) * i as i32, width: first - pad - px(16.), height: px(QUIET) })).collect();
                let said_lines = wrap(self.says(Some(row)));
                let says: Vec<_> = said_lines.into_iter().enumerate().map(|(i, text)| (text, Rect { x: pad, y: y + tall - px(4.) + px(LINE) * i as i32, width: inner, height: px(LINE) })).collect();
                let high = tall + if says.is_empty() { 0 } else { px(LINE) * says.len() as i32 + px(2.) };
                said += high - tall;
                let rule = Rect { x: pad, y: y + high - px(1.), width: inner, height: px(1.) };
                rows.push(Laid { row, label, lines, state, controls, value, says, rule });
                y += high;
            }
        }
        let end: Vec<_> = wrap(self.says(None)).into_iter().enumerate().map(|(i, text)| (text, Rect { x: pad, y: y + px(8. + LINE * i as f64), width: inner, height: px(LINE) })).collect();
        if !end.is_empty() {
            y += px(8.) + px(LINE) * end.len() as i32;
            said += px(8.) + px(LINE) * end.len() as i32;
        }
        let file = Rect { x: pad, y: y + px(10.), width: wide(Style::Message, "Open the settings file") + px(2.), height: px(18.) };
        let natural = file.y + file.height + px(14.);
        // Where it would be without what is said in red: it reaches down for
        // that, so that the rows stay where they are as it comes and goes.
        let calm = picker::place(size, scale, natural - said);
        let card = Rect { height: natural.min(size.1 as i32 - calm.y - px(8.)).max(calm.height), ..calm };
        let most = (natural - card.height).max(0);
        let scrolled = px(self.top).clamp(0, most);
        let place = |r: Rect| Rect { x: card.x + r.x, y: card.y + r.y - scrolled, ..r };
        for laid in &mut rows {
            laid.label = place(laid.label);
            laid.rule = place(laid.rule);
            laid.state = laid.state.map(place);
            laid.lines.iter_mut().for_each(|(_, r)| *r = place(*r));
            laid.value = laid.value.map(place);
            laid.controls.iter_mut().for_each(|(_, r)| *r = place(*r));
            laid.says.iter_mut().for_each(|(_, r)| *r = place(*r));
        }
        let close = Rect { x: card.x + right - px(40.), y: card.y + px(18.), width: px(40.), height: px(24.) };
        Form {
            card,
            title: Rect { x: card.x + pad, y: card.y + px(18.), width: inner - px(48.), height: px(24.) },
            close,
            view: Rect { x: card.x, y: card.y + px(TOP), width: card.width, height: card.height - px(TOP) },
            heads: heads.into_iter().map(|(name, r)| (name, place(r))).collect(),
            rows,
            end: end.into_iter().map(|(text, r)| (text, place(r))).collect(),
            file: place(file),
            scrolled,
            most,
        }
    }

    /// The control at a pixel, of those in sight.
    fn at(form: &Form, now: &Now, x: f64, y: f64) -> Option<Part> {
        if form.close.contains(x, y) {
            return Some(Part::Close);
        }
        form.controls().find(|(part, r)| r.contains(x, y) && Self::usable(*part, now)).map(|(part, _)| part)
    }

    /// The controls Tab goes through, in their order.
    fn stops(now: &Now) -> Vec<Part> {
        let order = [
            Part::Look(look(now.settings)),
            Part::Light,
            Part::Dark,
            Part::Font,
            Part::Smaller,
            Part::Larger,
            Part::Bar,
            Part::Command,
            Part::Folder,
            Part::Option,
            Part::Sounds,
            Part::Awake,
            Part::Updates,
            Part::OpenAs,
            Part::Steps,
            Part::Return,
            Part::GoOn,
            Part::Shortcuts,
            Part::Notifications,
            Part::Profiles,
            Part::Writer,
            Part::PullWatch,
            Part::Agents,
            Part::Projects,
            Part::Voice,
            Part::Language,
            Part::TalkKey,
            Part::Sends,
            Part::Silence,
            Part::Words,
            Part::Browser,
            Part::File,
        ];
        let hears = crate::app::voice::known().possible;
        let voice = |part: &Part| matches!(part, Part::Voice | Part::Language | Part::TalkKey | Part::Sends | Part::Silence | Part::Words);
        order.into_iter().filter(|part| Self::usable(*part, now) && (hears || !voice(part))).collect()
    }

    /// The text of a field, inside it.
    fn text_rect(field: Rect, scale: f64) -> Rect {
        let pad = (10. * scale).round() as i32;
        Rect { x: field.x + pad, width: field.width - 2 * pad, ..field }
    }

    /// Scrolls the control with the keyboard into sight.
    fn reveal(&mut self, now: &Now, size: (usize, usize), scale: f64) {
        let form = self.form(now, size, scale);
        let Some(r) = self.focus.and_then(|part| form.rect(part)) else { return };
        let (top, bottom) = (form.view.y + (8. * scale) as i32, form.view.y + form.view.height - (12. * scale) as i32);
        let by = if r.y < top { r.y - top } else if r.y + r.height > bottom { r.y + r.height - bottom } else { 0 };
        self.top = f64::from((form.scrolled + by).clamp(0, form.most)) / scale;
    }

    /// Shows talking's rows, the keyboard at its language.
    pub fn show_voice(&mut self, now: &Now, size: (usize, usize), scale: f64) {
        self.focus = Some(Part::Language);
        self.reveal(now, size, scale);
    }

    /// Opens a field to be typed in, all it says selected.
    fn open(&mut self, part: Part, now: &Now) {
        let value = match part {
            Part::Command => &now.settings.command,
            Part::Words => &now.settings.voice.words,
            _ => &now.settings.folder,
        };
        self.typing = Some((part, TextField::new(value.clone(), true)));
        self.focus = Some(part);
        self.told = None;
    }

    /// Keeps what the field typed in says: the setting to write, if it is
    /// not what the settings say already. What they would not take is said
    /// under its row and the field stays, but for a second leaving that
    /// lets it go.
    fn keep(&mut self, now: &Now, leave: Leave) -> Result<Option<(&'static str, String)>, ()> {
        let Some((part, field)) = &self.typing else { return Ok(None) };
        let (name, held) = match part {
            Part::Command => ("command", &now.settings.command),
            Part::Words => ("voice-words", &now.settings.voice.words),
            _ => ("folder", &now.settings.folder),
        };
        let text = field.value.clone();
        let kept = if text == *held { Ok(held.clone()) } else { settings::typed(name, &text) };
        match kept {
            Err(why) if leave == Leave::Stay || self.told.as_ref() != Some(&text) => {
                self.refused = Some((Row::of(*part), capitalized(&why)));
                self.told = Some(text);
                Err(())
            }
            Err(_) => {
                self.typing = None;
                (self.refused, self.told) = (None, None);
                Ok(None)
            }
            Ok(value) => {
                self.left = Some((*part, text));
                self.typing = None;
                (self.refused, self.told) = (None, None);
                Ok((value != *held).then_some((name, value)))
            }
        }
    }

    /// What closing the card keeps: a field's value to write. While it
    /// cannot be kept, the card stays the first time and says why.
    pub fn closing(&mut self, now: &Now) -> Result<Option<(&'static str, String)>, ()> {
        self.keep(now, Leave::Go)
    }

    /// What a press on a control does.
    fn press(&mut self, part: Part, form: &Form, now: &Now) -> Answer {
        let settings = now.settings;
        let write = |name: &'static str, value: String| Answer { writes: vec![(name, value)], then: Outcome::Stay };
        match part {
            Part::Close => Outcome::Close.into(),
            Part::Look(choice) => write("theme", theme_value(choice, now.chosen)),
            Part::Light | Part::Dark | Part::Font | Part::Option | Part::Updates | Part::OpenAs | Part::Steps | Part::Writer | Part::Return | Part::Language | Part::TalkKey | Part::Silence => match form.rect(part) {
                Some(r) => Outcome::Menu(part, r).into(),
                None => Answer::default(),
            },
            Part::Smaller | Part::Larger => {
                let by = if part == Part::Larger { 1. } else { -1. };
                write("font-size", (settings.font_size + by).clamp(6., 72.).to_string())
            }
            Part::Command | Part::Folder | Part::Words => {
                if self.typing.as_ref().is_none_or(|(open, _)| *open != part) {
                    self.open(part, now);
                }
                Answer::default()
            }
            Part::Bar => write("bar", if settings.bar { "off" } else { "on" }.into()),
            Part::Sounds => write("sounds", if settings.sounds { "off" } else { "on" }.into()),
            Part::Awake => write("awake", if settings.awake { "off" } else { "agents" }.into()),
            Part::PullWatch => write("pull-watch", if settings.pull_watch { "off" } else { "on" }.into()),
            Part::GoOn => write("go-on-at-reset", if settings.go_on { "off" } else { "on" }.into()),
            Part::Voice => write("voice", if settings.voice.on { "off" } else { "on" }.into()),
            Part::Sends => write("voice-sends", if settings.voice.sends { "off" } else { "on" }.into()),
            Part::Agents => Outcome::Agents.into(),
            Part::Profiles => Outcome::Profiles.into(),
            Part::Shortcuts => Outcome::Shortcuts.into(),
            Part::Notifications => Outcome::Notifications.into(),
            Part::Browser => Outcome::Browser.into(),
            Part::Projects => Outcome::Projects.into(),
            Part::File => Outcome::File.into(),
        }
    }

    pub fn input(&mut self, view: View, event: &Event, now: &Now, size: (usize, usize), scale: f64) -> Answer {
        self.left = None;
        let form = self.form(now, size, scale);
        let answer = match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => self.key(view, key, &form, now),
            Event::Text(text) | Event::Paste(text) => {
                if let Some((_, field)) = &mut self.typing {
                    field.clear_composing();
                    if field.insert(text, matches!(event, Event::Paste(_))) {
                        (self.refused, self.told) = (None, None);
                    }
                }
                Answer::default()
            }
            Event::Marked { text, selected } => {
                if let Some((_, field)) = &mut self.typing {
                    field.composing.clone_from(text);
                    field.composing_cursor = *selected;
                }
                Answer::default()
            }
            Event::Scroll(scroll) if form.card.contains(scroll.x, scroll.y) => {
                let by = if scroll.precise { scroll.dy / scale } else { scroll.dy * ROW };
                self.top = (self.top - by).clamp(0., f64::from(form.most) / scale);
                self.hover = None;
                Answer::default()
            }
            Event::Left => {
                (self.hover, self.held) = (None, None);
                Answer::default()
            }
            Event::Mouse(mouse) => self.mouse(mouse, &form, now, scale),
            _ => Answer::default(),
        };
        if matches!(event, Event::Key(_)) {
            self.reveal(now, size, scale);
        }
        answer
    }

    fn mouse(&mut self, mouse: &window::Mouse, form: &Form, now: &Now, scale: f64) -> Answer {
        let part = Self::at(form, now, mouse.x, mouse.y);
        let field = self.typing.as_ref().and_then(|(open, _)| form.rect(*open));
        match mouse.kind {
            MouseKind::Moved => {
                window::set_pointer(Self::pointer_for(part));
                self.hover = part;
            }
            MouseKind::Down if mouse.button == 0 => {
                if !form.card.contains(mouse.x, mouse.y) {
                    return Outcome::Close.into();
                }
                // A new click: what was said of the last change is said no
                // more, unless this one comes to the same.
                if self.typing.is_none() {
                    self.refused = None;
                }
                if let (Some(r), Some((_, text))) = (field, &mut self.typing)
                    && r.contains(mouse.x, mouse.y)
                {
                    let shift = mouse.modifiers & modifiers::SHIFT != 0;
                    text.locate_in(Style::Entry, mouse.x, Self::text_rect(r, scale), scale, shift, mouse.clicks);
                    text.dragging = true;
                    return Answer::default();
                }
                // Elsewhere, a field typed in keeps what it says.
                let Ok(kept) = self.keep(now, Leave::Go) else { return Answer::default() };
                let mut answer = Answer { writes: kept.into_iter().collect(), then: Outcome::Stay };
                // A click shows no ring: that is for the keyboard.
                self.focus = None;
                match part {
                    // A menu opens on the press, as everywhere.
                    Some(menu @ (Part::Light | Part::Dark | Part::Font | Part::Option | Part::Updates | Part::OpenAs | Part::Steps | Part::Writer | Part::Return | Part::Language | Part::TalkKey | Part::Silence)) => {
                        answer.then = self.press(menu, form, now).then;
                    }
                    Some(field @ (Part::Command | Part::Folder | Part::Words)) => self.open(field, now),
                    _ => self.held = part.and_then(|part| Some((part, form.rect(part)?))),
                }
                return answer;
            }
            MouseKind::Dragged => {
                if let (Some(r), Some((_, text))) = (field, &mut self.typing)
                    && text.dragging
                {
                    text.locate_in(Style::Entry, mouse.x, Self::text_rect(r, scale), scale, true, 1);
                }
            }
            MouseKind::Up if mouse.button == 0 => {
                if let Some((_, text)) = &mut self.typing {
                    text.dragging = false;
                }
                if let Some((held, _)) = self.held.take().filter(|(_, at)| at.contains(mouse.x, mouse.y)) {
                    return self.press(held, form, now);
                }
            }
            _ => {}
        }
        Answer::default()
    }

    fn pointer_for(part: Option<Part>) -> Pointer {
        match part {
            Some(Part::Command | Part::Folder | Part::Words) => Pointer::Text,
            Some(_) => Pointer::Link,
            None => Pointer::Arrow,
        }
    }

    /// The pointer over a pixel of the window.
    pub fn pointer(&self, now: &Now, size: (usize, usize), scale: f64, x: f64, y: f64) -> Pointer {
        Self::pointer_for(Self::at(&self.form(now, size, scale), now, x, y))
    }

    fn key(&mut self, view: View, key: &Key, form: &Form, now: &Now) -> Answer {
        self.held = None;
        let back = key.modifiers & modifiers::SHIFT != 0;
        if let Some((part, field)) = &mut self.typing {
            let part = *part;
            if key.composing {
                field.edit_key(view, key);
                return Answer::default();
            }
            let leave = match key.code {
                // Escape goes back a step: the field is left as its
                // setting was, a way out of what was half typed.
                0x35 => {
                    if !key.repeat {
                        self.typing = None;
                        (self.refused, self.told) = (None, None);
                    }
                    return Answer::default();
                }
                0x24 | 0x4c | 0x30 => Leave::Stay,
                _ => {
                    if field.edit_key(view, key) {
                        (self.refused, self.told) = (None, None);
                    }
                    return Answer::default();
                }
            };
            let Ok(kept) = self.keep(now, leave) else { return Answer::default() };
            if key.code == 0x30 {
                self.step(part, back, now);
            }
            return Answer { writes: kept.into_iter().collect(), then: Outcome::Stay };
        }
        if key.repeat && matches!(key.code, 0x35 | 0x24 | 0x4c | 0x31) {
            return Answer::default();
        }
        match (key.code, self.focus) {
            (0x35, _) => Outcome::Close.into(),
            (0x30, _) => {
                let from = self.focus.unwrap_or(if back { Part::Look(Look::Auto) } else { Part::File });
                self.step(from, back, now);
                Answer::default()
            }
            (0x24 | 0x4c | 0x31, Some(part)) => self.press(part, form, now),
            (0x7d, Some(part @ (Part::Light | Part::Dark | Part::Font | Part::Option | Part::Updates | Part::OpenAs | Part::Steps | Part::Writer | Part::Return | Part::Language | Part::TalkKey | Part::Silence))) => self.press(part, form, now),
            (0x7b | 0x7c, Some(Part::Look(held))) => {
                let looks = [Look::Auto, Look::Light, Look::Dark];
                let at = looks.iter().position(|l| *l == held).unwrap_or(0);
                let to = if key.code == 0x7b { at.saturating_sub(1) } else { (at + 1).min(2) };
                self.focus = Some(Part::Look(looks[to]));
                if to == at { Answer::default() } else { self.press(Part::Look(looks[to]), form, now) }
            }
            _ => Answer::default(),
        }
    }

    /// The keyboard to the next control, or the one before: a field is
    /// opened to be typed in.
    fn step(&mut self, from: Part, back: bool, now: &Now) {
        let stops = Self::stops(now);
        let same = |a: Part, b: Part| a == b || matches!((a, b), (Part::Look(_), Part::Look(_)));
        let at = stops.iter().position(|part| same(*part, from));
        let next = match (at, back) {
            (Some(at), false) => stops[(at + 1) % stops.len()],
            (Some(at), true) => stops[(at + stops.len() - 1) % stops.len()],
            (None, false) => stops[0],
            (None, true) => stops[stops.len() - 1],
        };
        self.focus = Some(next);
        if matches!(next, Part::Command | Part::Folder | Part::Words) {
            self.open(next, now);
        }
    }

    /// Draws it over the window, and tells where the caret is.
    pub fn draw(&self, now: &Now, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let c = &theme.chrome;
        let form = self.form(now, size, scale);
        picker::behind(size, theme, marks);
        card::frame(form.card, scale, theme, marks);
        let mut p = Paint { marks, scale };
        p.text(form.title, "Settings", Style::Dialog, Align::Start, c.label);
        let close = if self.hover == Some(Part::Close) { c.secondary } else { c.tertiary };
        p.text(form.close, "Esc", Style::Message, Align::End, close);
        if form.scrolled > 0 {
            p.fill(Rect { y: form.view.y - p.px(1.), height: p.px(1.), ..form.view }, 0., c.rule);
        }
        p.marks.push(Mark::Clip(Some(form.view)));
        for (name, r) in &form.heads {
            p.text(*r, name, Style::Section, Align::Start, c.secondary);
        }
        let mut caret = None;
        let red = theme.status_label("error");
        for laid in &form.rows {
            let usable = laid.controls.iter().all(|(part, _)| Self::usable(*part, now));
            p.text(laid.label, laid.row.label(), Style::Title, Align::Start, if usable { c.label } else { c.tertiary });
            for (text, r) in &laid.lines {
                p.text(*r, text, Style::Message, Align::Start, c.secondary);
            }
            if let (Some(r), (Some((words, set)), _)) = (laid.state, skill_says(self.skill.as_ref())) {
                p.text(r, &words, Style::Message, Align::End, if set { theme.status_label("done") } else { c.secondary });
            }
            p.fill(laid.rule, 0., c.rule);
            for (text, r) in &laid.says {
                p.text(*r, text, Style::Entry, Align::Start, red);
            }
            if laid.row == Row::Theme {
                let (first, last) = (laid.controls[0].1, laid.controls[laid.controls.len() - 1].1);
                let track = Rect { x: first.x - p.px(2.), y: first.y - p.px(2.), width: last.x + last.width - first.x + p.px(4.), height: first.height + p.px(4.) };
                if matches!(self.focus, Some(Part::Look(_))) {
                    ring(&mut p, track, 9., theme);
                }
                p.fill(track, 9., tint(c.label, 0x14));
            }
            for &(part, r) in &laid.controls {
                if self.focus == Some(part) && !matches!(part, Part::Look(_)) {
                    ring(&mut p, r, if matches!(part, Part::Sounds | Part::Bar | Part::Awake | Part::PullWatch | Part::GoOn | Part::Voice | Part::Sends) { 10. } else { 8. }, theme);
                }
                if let Some(at) = self.control(part, r, now, theme, &mut p) {
                    caret = Some(at);
                    p.marks.push(Mark::Clip(Some(form.view)));
                }
            }
            if let Some(r) = laid.value {
                p.text(r, &Self::shows(Part::Smaller, now), Style::Tab, Align::Center, c.label);
            }
        }
        for (text, r) in &form.end {
            p.text(*r, text, Style::Entry, Align::Start, red);
        }
        if self.focus == Some(Part::File) {
            ring(&mut p, form.file, 4., theme);
            p.fill(form.file, 4., tint(c.card, 0xff));
        }
        let over = self.hover == Some(Part::File);
        p.text(form.file, "Open the settings file", Style::Message, Align::Start, if over { c.label } else { c.secondary });
        p.marks.push(Mark::Clip(None));
        if form.most > 0 {
            let track = form.view;
            let height = (track.height * track.height / (track.height + form.most)).max(p.px(24.));
            let y = track.y + (track.height - height) * form.scrolled / form.most;
            p.fill(Rect { x: form.card.x + form.card.width - p.px(6.), y, width: p.px(3.), height }, 1.5, tint(c.secondary, 0x6e));
        }
        caret
    }

    /// Draws a control; a field typed in tells where its caret is.
    fn control(&self, part: Part, r: Rect, now: &Now, theme: &Theme, p: &mut Paint<'_, '_>) -> Option<Rect> {
        let c = &theme.chrome;
        let usable = Self::usable(part, now);
        let face = tint(c.label, if !usable { 0x08 } else if self.hover == Some(part) || self.held.is_some_and(|(held, _)| held == part) { 0x20 } else { 0x12 });
        match part {
            Part::Look(choice) => {
                let on = look(now.settings) == choice;
                if on {
                    let face = if theme.is_dark() {
                        let mix = |i: usize| ((u16::from(c.card[i]) * 84 + u16::from(c.label[i]) * 16) / 100) as u8;
                        [mix(0), mix(1), mix(2), 0xff]
                    } else {
                        let soft = p.px(3.) as u16;
                        p.marks.push(Mark::Shadow { x: r.x, y: r.y + p.px(1.), width: r.width as u16, height: r.height as u16, radius: p.px(7.) as u16, soft, color: [0, 0, 0, 0x22] });
                        [0xff; 4]
                    };
                    p.fill(r, 7., face);
                } else if self.hover == Some(part) {
                    p.fill(r, 7., tint(c.label, 0x0c));
                }
                let word = match choice {
                    Look::Auto => "Auto",
                    Look::Light => "Light",
                    Look::Dark => "Dark",
                };
                p.text(r, word, Style::Tab, Align::Center, if on { c.label } else { c.secondary });
            }
            Part::Command | Part::Folder | Part::Words => {
                p.fill(r, 8., face);
                let mut text = Self::text_rect(r, p.scale);
                // Kept a moment ago: Saved at its end, inside it.
                if self.saved_now() == Some(part) {
                    let w = card::saved_wide(p.scale);
                    p.saved(Rect { x: r.x + r.width - w - p.px(8.), width: w, ..r }, theme);
                    text.width -= w + p.px(6.);
                }
                let empty = match part {
                    Part::Command => "Login shell",
                    Part::Words => "None yet",
                    _ => "~",
                };
                if let Some((_, field)) = self.typing.as_ref().filter(|(open, _)| *open == part) {
                    return field.paint_in(Style::Entry, p, theme, text, true, empty);
                }
                let value = Self::shows(part, now);
                let (shown, ink) = if value.is_empty() { (empty.to_owned(), c.tertiary) } else { (value, if usable { c.label } else { c.tertiary }) };
                p.text(text, &shown, Style::Entry, Align::Start, ink);
            }
            Part::Sounds | Part::Bar | Part::Awake | Part::PullWatch | Part::GoOn | Part::Voice | Part::Sends => {
                let on = match part {
                    Part::Bar => now.settings.bar,
                    Part::Awake => now.settings.awake,
                    Part::PullWatch => now.settings.pull_watch,
                    Part::GoOn => now.settings.go_on,
                    Part::Voice => now.settings.voice.on,
                    Part::Sends => now.settings.voice.sends,
                    _ => now.settings.sounds,
                };
                let on_face = if usable { tint(theme.accent(), 0xff) } else { tint(theme.accent(), 0x60) };
                p.fill(r, 10., if on { on_face } else { tint(c.label, if usable { 0x26 } else { 0x14 }) });
                let side = p.px(16.);
                let x = if on { r.x + r.width - p.px(2.) - side } else { r.x + p.px(2.) };
                p.fill(Rect { x, y: r.y + p.px(2.), width: side, height: side }, 8., [0xff; 4]);
            }
            Part::Smaller | Part::Larger => {
                p.fill(r, 8., face);
                p.text(r, if part == Part::Smaller { "−" } else { "+" }, Style::Tab, Align::Center, c.secondary);
            }
            Part::Agents | Part::Profiles | Part::Shortcuts | Part::Notifications | Part::Browser | Part::Projects => {
                p.fill(r, 8., face);
                p.text(r, &self.button(part, now), Style::Tab, Align::Center, c.label);
            }
            Part::Light | Part::Dark | Part::Font | Part::Option | Part::Updates | Part::OpenAs | Part::Steps | Part::Writer | Part::Return | Part::Language | Part::TalkKey | Part::Silence => {
                p.fill(r, 8., face);
                let ink = if usable { c.label } else { c.tertiary };
                let text = Rect { x: r.x + p.px(11.), width: r.width - p.px(37.) + 1, ..r };
                p.text(text, &Self::shows(part, now), Style::Tab, Align::Start, ink);
                p.sized(Rect { x: r.x + r.width - p.px(20.), width: p.px(12.), ..r }, Icon::Down, 12., c.tertiary);
            }
            Part::Close | Part::File => {}
        }
        None
    }

    /// Where everything is, as the window's tests read it.
    pub fn describe(&self, now: &Now, size: (usize, usize), scale: f64) -> String {
        let form = self.form(now, size, scale);
        let mut out = format!("setting card {}{}\n", form.card, if form.most > 0 { " scrolls" } else { "" });
        let _ = writeln!(out, "setting close {}", form.close);
        for (part, r) in form.controls() {
            let name = match part {
                Part::Look(Look::Auto) => "theme-auto",
                Part::Look(Look::Light) => "theme-light",
                Part::Look(Look::Dark) => "theme-dark",
                Part::Light => "light",
                Part::Dark => "dark",
                Part::Font => "font",
                Part::Smaller => "smaller",
                Part::Larger => "larger",
                Part::Command => "command",
                Part::Folder => "folder",
                Part::Option => "option",
                Part::Bar => "bar",
                Part::Sounds => "sounds",
                Part::Awake => "awake",
                Part::Updates => "updates",
                Part::OpenAs => "agents-open-as",
                Part::Steps => "chat-steps",
                Part::Writer => "writer",
                Part::PullWatch => "pull-watch",
                Part::Return => "return-while-working",
                Part::GoOn => "go-on-at-reset",
                Part::Agents => "agents",
                Part::Profiles => "agent-profiles",
                Part::Shortcuts => "shortcuts",
                Part::Notifications => "notifications",
                Part::Browser => "browser-profiles",
                Part::Projects => "projects",
                Part::File => "open-file",
                Part::Close => "close",
                Part::Voice => "voice",
                Part::Language => "voice-language",
                Part::TalkKey => "voice-key",
                Part::Sends => "voice-sends",
                Part::Silence => "voice-silence",
                Part::Words => "voice-words",
            };
            let shown = match part {
                Part::Look(choice) if look(now.settings) == choice => "on".into(),
                Part::Sounds => (if now.settings.sounds { "on" } else { "off" }).into(),
                Part::Bar => (if now.settings.bar { "on" } else { "off" }).into(),
                Part::Awake => (if now.settings.awake { "on" } else { "off" }).into(),
                Part::PullWatch => (if now.settings.pull_watch { "on" } else { "off" }).into(),
                Part::GoOn => (if now.settings.go_on { "on" } else { "off" }).into(),
                Part::Voice => (if now.settings.voice.on { "on" } else { "off" }).into(),
                Part::Sends if Self::usable(part, now) => (if now.settings.voice.sends { "on" } else { "off" }).into(),
                // The text size is said once, beside the larger.
                Part::Smaller => String::new(),
                _ if !Self::usable(part, now) => format!("off {}", Self::shows(part, now)),
                _ => self.button(part, now),
            };
            let focus = if self.focus == Some(part) { " focus" } else { "" };
            let _ = writeln!(out, "setting {name} {r}{focus} {shown}");
        }
        // What a row says under its title, the lines of it as one, where
        // they are in sight.
        for laid in &form.rows {
            let shown: Vec<_> = laid.lines.iter().filter(|(_, r)| r.y >= form.view.y && r.y + r.height <= form.view.y + form.view.height).collect();
            if let (Some((_, first)), Some((_, last))) = (shown.first(), shown.last()) {
                let r = Rect { height: last.y + last.height - first.y, width: shown.iter().map(|(_, r)| r.width).max().unwrap_or(0), ..*first };
                let text: Vec<&str> = shown.iter().map(|(text, _)| text.as_str()).collect();
                let _ = writeln!(out, "setting-line {} {r} {}", laid.row.word(), text.join(" "));
            }
            if let (Some(r), (Some((words, _)), _)) = (laid.state, skill_says(self.skill.as_ref()))
                && r.y >= form.view.y
                && r.y + r.height <= form.view.y + form.view.height
            {
                let _ = writeln!(out, "setting-skill state {r} {words}");
            }
        }
        if let Some(part) = self.saved_now()
            && let Some(r) = form.rect(part)
        {
            let _ = writeln!(out, "setting-saved {} {r} {}", field_name(part), card::SAVED);
        }
        let says = form.rows.iter().flat_map(|laid| laid.says.iter().map(move |(text, r)| (laid.row.word(), text, r)));
        for (row, text, r) in says.chain(form.end.iter().map(|(text, r)| ("end".to_owned(), text, r))) {
            let _ = writeln!(out, "setting-says {row} {r} {text}");
        }
        if let Some((part, field)) = &self.typing
            && let Some(r) = form.rect(*part)
        {
            let state = match field.describe() {
                _ if field.all_selected() && !field.value.is_empty() => "selected".to_owned(),
                said if said.is_empty() => "caret".to_owned(),
                said => said.trim_start().to_owned(),
            };
            let _ = writeln!(out, "field {} {r} {state} {}", field_name(*part), field.value);
        }
        out
    }
}

/// The setting a field of the card writes.
fn field_name(part: Part) -> &'static str {
    match part {
        Part::Command => "command",
        Part::Words => "voice-words",
        _ => "folder",
    }
}

/// The keyboard's ring around a control: a larger shape behind it, the
/// card's face inside, and the control over that.
fn ring(p: &mut Paint<'_, '_>, r: Rect, radius: f64, theme: &Theme) {
    let edge = p.px(2.);
    p.fill(Rect { x: r.x - edge, y: r.y - edge, width: r.width + 2 * edge, height: r.height + 2 * edge }, radius + 2., tint(theme.accent(), 0xc0));
    p.fill(r, radius, tint(theme.chrome.card, 0xff));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::theme::{DARK, LIGHT, OLED};

    fn now(settings: &Settings) -> Now<'_> {
        Now { settings, chosen: SettingsScreen::remembered(settings, (LIGHT, OLED)) }
    }

    #[test]
    fn the_card_stands_where_the_drawing_has_it() {
        let settings = Settings { theme: (LIGHT, OLED), ..Settings::default() };
        let (card, now) = (SettingsScreen::new(), now(&settings));
        let form = card.form(&now, (1280, 800), 1.);
        // `rest.html`: 620 wide, 18 and 14 points at its ends; `menus.html`:
        // four groups, a row with a line under its title taller than a bare
        // one. In a window 800 high it reaches down and scrolls.
        assert_eq!(form.card, Rect { x: 330, y: 8, width: 620, height: 784 });
        assert!(form.most > 0);
        assert_eq!((form.title.x, form.title.y), (352, 8 + 18));
        let first = &form.rows[0];
        assert_eq!((first.label.x, first.label.y, first.label.height), (352, 8 + 78, 40));
        // Since 0.29 a fifth, Projects, opens the Projects page.
        assert!(form.heads.iter().map(|(name, _)| *name).eq(["Look", "Terminal", "Moonship", "Agents", "Projects"]));
        // Five bare rows of the look, then the bar's with its line: 9 over
        // the title, 18 for it, 16 for the line, 9 under.
        let bar = form.rect(Part::Bar).unwrap();
        assert_eq!(bar, Rect { x: 928 - 34, y: 8 + 278 + 26 - 10, width: 34, height: 20 });
        assert_eq!(form.heads[1].1.y, 8 + 278 + 52 + 16);
        // What a new Terminal runs: two lines under its title, the field in
        // the row's middle.
        let runs = form.rows.iter().find(|laid| laid.row == Row::Command).unwrap();
        assert_eq!((runs.label.y, runs.lines.len()), (8 + 366 + 9, 2));
        assert_eq!(form.rect(Part::Command).unwrap(), Rect { x: 928 - 250, y: 8 + 366 + 34 - 14, width: 250, height: 28 });
        assert_eq!(form.rect(Part::Larger).unwrap().x + 28, 928);
    }

    #[test]
    fn in_a_small_window_the_rows_scroll_and_the_one_with_the_keyboard_stays_in_sight() {
        let settings = Settings::default();
        let now = now(&settings);
        let mut card = SettingsScreen::new();
        for scale in [1., 2.] {
            let size = ((320. * scale) as usize, (240. * scale) as usize);
            let form = card.form(&now, size, scale);
            assert!(form.card.x >= 0 && form.card.y >= 0 && form.card.x + form.card.width <= size.0 as i32 && form.card.y + form.card.height <= size.1 as i32);
            assert!(form.most > 0);
            // Every control fits in its row beside its label.
            for laid in &form.rows {
                for (_, r) in &laid.controls {
                    assert!(r.x >= laid.label.x + laid.label.width && r.x + r.width <= form.card.x + form.card.width, "{:?}", laid.row);
                }
            }
            for _ in 0..12 {
                card.step(card.focus.unwrap_or(Part::File), false, &now);
                card.reveal(&now, size, scale);
                let form = card.form(&now, size, scale);
                let r = form.rect(card.focus.unwrap()).unwrap();
                assert!(r.y >= form.view.y && r.y + r.height <= form.view.y + form.view.height, "{:?}", card.focus);
            }
            card.typing = None;
        }
    }

    #[test]
    fn a_field_keeps_what_was_typed_and_says_in_its_row_what_cannot_be() {
        let settings = Settings { command: "fish".into(), ..Settings::default() };
        let now = now(&settings);
        let mut card = SettingsScreen::new();
        card.open(Part::Command, &now);
        assert_eq!(card.selected(), Some("fish"));
        // Nothing new: nothing to write, and the field is left.
        assert_eq!(card.keep(&now, Leave::Stay), Ok(None));
        assert!(!card.typing());
        card.open(Part::Command, &now);
        card.typing.as_mut().unwrap().1 = TextField::new("  /bin/sh -l ".into(), false);
        assert_eq!(card.keep(&now, Leave::Stay), Ok(Some(("command", "/bin/sh -l".into()))));
        // The file could not be written: the field again, as it was.
        card.refuse("command", "cannot write the settings: no room".into());
        assert_eq!(card.typing.as_ref().map(|(part, f)| (*part, f.value.as_str())), Some((Part::Command, "  /bin/sh -l ")));
        assert_eq!(card.says(Some(Row::Command)), ["Cannot write the settings: no room"]);
        // What the settings do not take stays, said under its row, however
        // often Return is pressed.
        card.typing.as_mut().unwrap().1 = TextField::new("/nowhere/at/all".into(), false);
        for _ in 0..2 {
            assert_eq!(card.keep(&now, Leave::Stay), Err(()));
        }
        assert_eq!(card.says(Some(Row::Command)), ["/nowhere/at/all is not executable on this computer"]);
        assert!(card.typing());
        // Escape or closing lets it go once that was said.
        assert_eq!(card.closing(&now), Ok(None));
        assert!(!card.typing() && card.says(Some(Row::Command)).is_empty());
        // Said first, when Escape is the first to leave it.
        card.open(Part::Folder, &now);
        card.typing.as_mut().unwrap().1 = TextField::new("/nowhere".into(), false);
        assert_eq!(card.keep(&now, Leave::Go), Err(()));
        assert_eq!(card.says(Some(Row::Folder)), ["There is no folder at /nowhere"]);
        assert_eq!(card.keep(&now, Leave::Go), Ok(None));
    }

    #[test]
    fn tab_goes_through_every_control_that_can_be_used_and_opens_the_fields() {
        let settings = Settings { theme: (DARK, DARK), ..Settings::default() };
        let now = now(&settings);
        let mut card = SettingsScreen::new();
        let mut seen = Vec::new();
        let browser: &[Part] = if BROWSER.is_empty() { &[] } else { &[Part::Browser] };
        for _ in 0..25 + browser.len() {
            card.step(card.focus.unwrap_or(Part::File), false, &now);
            seen.push(card.focus.unwrap());
            if card.typing() {
                assert_eq!(card.keep(&now, Leave::Stay), Ok(None));
            }
        }
        // Always dark: no light theme to choose.
        assert_eq!(seen[..6], [Part::Look(Look::Dark), Part::Dark, Part::Font, Part::Smaller, Part::Larger, Part::Bar]);
        assert_eq!(seen[9..11], [Part::Sounds, Part::Awake]);
        let tail = [&[Part::OpenAs, Part::Steps, Part::Return, Part::GoOn, Part::Shortcuts, Part::Notifications, Part::Profiles, Part::Writer, Part::PullWatch, Part::Agents, Part::Projects][..], browser, &[Part::File]].concat();
        assert_eq!(seen[12..12 + tail.len()], tail[..]);
        assert_eq!(seen[12 + tail.len()], Part::Look(Look::Dark));
        assert!(!seen.contains(&Part::Light));
        card.step(Part::Folder, true, &now);
        assert_eq!((card.focus, card.typing.as_ref().map(|(part, _)| *part)), (Some(Part::Command), Some(Part::Command)));
    }

    #[test]
    fn each_menu_ticks_what_holds_and_writes_as_the_file_says_it() {
        let settings = Settings { theme: (LIGHT, OLED), updates: Mode::Check, option: OptionKey::LeftAlt, ..Settings::default() };
        let now = now(&settings);
        let mut card = SettingsScreen::new();
        let dark = card.menu(Part::Dark, &now);
        assert!(dark.iter().any(|item| *item == ("OLED".into(), true, "theme", "light/oled".into())), "{dark:?}");
        assert!(dark.iter().any(|item| *item == ("Dark".into(), false, "theme", "light/dark".into())), "{dark:?}");
        let updates: Vec<_> = card.menu(Part::Updates, &now).into_iter().map(|(title, holds, _, value)| (title, holds, value)).collect();
        assert_eq!(updates, [("Install by themselves".into(), false, "download".into()), ("Ask first".into(), true, "check".into()), ("Never".into(), false, "off".into())]);
        let option = card.menu(Part::Option, &now);
        assert_eq!(option.iter().filter(|item| item.1).map(|item| item.3.as_str()).collect::<Vec<_>>(), ["left-alt"]);
        let font = card.menu(Part::Font, &now);
        assert_eq!((font[0].0.as_str(), font[0].1), (settings::SYSTEM_FONT, true));
    }

    #[test]
    fn every_choice_says_in_a_line_what_it_does() {
        // A choice of each table, each with a line of its own.
        let options: Vec<String> = settings::OPTION_KEYS.iter().map(|(key, _)| option_line(*key)).collect();
        let updates: Vec<&str> = [Mode::Download, Mode::Check, Mode::Off].into_iter().map(updates_line).collect();
        let open_as: Vec<&str> = [true, false].into_iter().map(open_as_line).collect();
        let returns: Vec<&str> = [true, false].into_iter().map(return_line).collect();
        for lines in [options.iter().map(String::as_str).collect::<Vec<_>>(), updates, open_as, returns] {
            assert!(lines.iter().all(|line| line.ends_with('.') && line.len() > 20), "{lines:?}");
            let mut seen = lines.clone();
            seen.sort_unstable();
            seen.dedup();
            assert_eq!(seen.len(), lines.len(), "{lines:?}");
        }
        // The rows whose titles say it all have none; every other row one,
        // which follows the choice.
        let mut settings = Settings::default();
        let bare = [Row::Theme, Row::Light, Row::Dark, Row::Font, Row::Size];
        for (_, rows) in GROUPS {
            for &row in rows {
                assert_eq!(row.line(&settings).is_none(), bare.contains(&row), "{row:?}");
            }
        }
        assert_eq!(Row::Updates.line(&settings).as_deref(), Some(updates_line(settings.updates)));
        settings.updates = Mode::Off;
        assert_eq!(Row::Updates.line(&settings).as_deref(), Some("Moonship looks for a new version only when you choose Check for Updates."));
        settings.option = OptionKey::LeftAlt;
        assert_eq!(Row::Option.line(&settings), Some(option_line(OptionKey::LeftAlt)));
        settings.chat = true;
        assert!(Row::OpenAs.line(&settings).unwrap().starts_with("A chat:"));
    }

    #[test]
    fn the_row_of_the_skill_says_what_is_set_up_once_that_is_read() {
        use crate::agents::{Agent, SetUp};
        assert_eq!(skill_says(None), (None, "Set Up…"));
        let state = |done: &[Agent], left: &[Agent]| SetUp { done: done.to_vec(), left: left.to_vec() };
        assert_eq!(skill_says(Some(&state(&[Agent::Claude, Agent::Codex], &[]))), (Some(("✓ Set up".into(), true)), "Set Up Again…"));
        assert_eq!(skill_says(Some(&state(&[], &[Agent::Claude]))), (Some(("Not set up".into(), false)), "Set Up…"));
        assert_eq!(skill_says(Some(&state(&[Agent::Claude], &[Agent::Codex]))), (Some(("Set up for Claude Code".into(), false)), "Set Up…"));
        assert_eq!(skill_says(Some(&state(&[Agent::Claude, Agent::Codex], &[Agent::Pi]))).0.unwrap().0, "Set up for Claude Code and Codex");
        // Read, it stands left of the button, which says what it does then.
        let settings = Settings::default();
        let mut card = SettingsScreen::new();
        let form = card.form(&now(&settings), (1280, 800), 1.);
        assert!(form.rows.iter().find(|laid| laid.row == Row::Skill).unwrap().state.is_none());
        card.skill = Some(state(&[Agent::Claude], &[]));
        let form = card.form(&now(&settings), (1280, 800), 1.);
        let row = form.rows.iter().find(|laid| laid.row == Row::Skill).unwrap();
        let (state, button) = (row.state.unwrap(), row.controls[0].1);
        assert!(state.x + state.width <= button.x && state.y + state.height / 2 == button.y + button.height / 2, "{state:?} {button:?}");
        assert!(row.lines.iter().all(|(_, r)| r.x + r.width <= state.x));
        let said = card.describe(&now(&settings), (1280, 1600), 1.);
        assert!(said.contains(" Set Up Again…\n") && said.contains("\nsetting-skill ") && said.contains(" ✓ Set up\n"), "{said}");
    }

    #[test]
    fn a_line_stands_under_its_title_and_the_control_in_the_rows_middle() {
        let settings = Settings::default();
        let card = SettingsScreen::new();
        let form = card.form(&now(&settings), (1280, 800), 1.);
        for laid in &form.rows {
            let row = Rect { y: laid.label.y - if laid.lines.is_empty() { 0 } else { 9 }, height: laid.rule.y + 1 - (laid.label.y - if laid.lines.is_empty() { 0 } else { 9 }), ..laid.label };
            // At most two lines at the card's width, under the title and left
            // of the controls.
            assert!(laid.lines.len() <= 2, "{:?} {:?}", laid.row, laid.lines);
            for (n, (_, r)) in laid.lines.iter().enumerate() {
                assert_eq!(r.y, laid.label.y + laid.label.height + 16 * n as i32, "{:?}", laid.row);
                assert!(laid.controls.iter().all(|(_, c)| r.x + r.width < c.x), "{:?}", laid.row);
            }
            for (_, c) in &laid.controls {
                assert!((c.y + c.height / 2 - (row.y + row.height / 2)).abs() <= 1, "{:?} {c:?} {row:?}", laid.row);
            }
        }
        let lines = |row: Row| form.rows.iter().find(|laid| laid.row == row).unwrap().lines.len();
        assert_eq!((lines(Row::Theme), lines(Row::Command), lines(Row::Awake)), (0, 2, 1));
    }

    #[test]
    fn the_files_problems_are_said_under_their_rows_and_the_rest_at_the_end() {
        let mut card = SettingsScreen::new();
        card.problems = vec![
            (Some(Row::Size), "Line 2: font-size is a size in points from 6 to 72, not \"99\"".into()),
            (Some(Row::Size), "Line 5: font-size is a size in points from 6 to 72, not \"0\"".into()),
            (None, "Line 3: no setting called \"colour\"".into()),
        ];
        assert_eq!(card.says(Some(Row::Size)).len(), 1);
        assert_eq!(card.says(None), ["Line 3: no setting called \"colour\""]);
        let settings = Settings::default();
        let form = card.form(&now(&settings), (1280, 800), 1.);
        let size = form.rows.iter().find(|laid| laid.row == Row::Size).unwrap();
        assert_eq!(size.says.len(), 1);
        assert!(size.rule.y > size.says[0].1.y && form.end.len() == 1 && form.end[0].1.y > size.rule.y);
        // Too high for the window: it scrolls, as far further as they take.
        let plain = SettingsScreen::new().form(&now(&settings), (1280, 800), 1.);
        assert_eq!((form.card.height, form.most - plain.most), (800 - 8 - 8, (16 + 2) + (8 + 16)));
    }
}

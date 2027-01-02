//! Settings: what the user chooses, kept in a text file that people and
//! Agents alike read and write, and applied as it is saved. A line is a
//! name, `=` and a value; `#` begins a comment; a later line wins, but where
//! each says one of several: keys, and the lines of a list ([`LISTED`]).

pub mod card;
mod chosen;
pub mod hides;

pub use chosen::{Choice, Chosen, Opens, Speaks};

use crate::app::updater::Mode;
use desktop::window::OptionKey;
use std::fmt;
use std::fs::File;
use std::io::ErrorKind;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::app::theme::{self, Theme};
use crate::store::{New, Store, bytes_of, lines_of, text_of};
use crate::sys::{EV_ADD, EV_CLEAR, EVFILT_VNODE, Kevent, Kqueue, NOTE_ATTRIB, NOTE_DELETE, NOTE_EXTEND, NOTE_LINK, NOTE_RENAME, NOTE_REVOKE, NOTE_WRITE, O_EVTONLY};

/// When the computer is kept from idle sleep (0.31: Always).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Awake {
    /// While an agent works, and a minute after.
    Agents,
    /// That, and besides it while a window or a phone follows the Core.
    Always,
    Off,
}

impl Awake {
    pub const ALL: [Awake; 3] = [Awake::Agents, Awake::Always, Awake::Off];

    pub fn word(self) -> &'static str {
        match self {
            Awake::Agents => "agents",
            Awake::Always => "always",
            Awake::Off => "off",
        }
    }

    pub fn named(word: &str) -> Option<Awake> {
        Self::ALL.into_iter().find(|a| a.word() == word)
    }

    /// Its name, as the card and Settings say it.
    pub fn title(self) -> &'static str {
        match self {
            Awake::Agents => "While Agents Work",
            Awake::Always => "Always",
            Awake::Off => "Never",
        }
    }
}

/// Every setting, by name.
pub const NAMES: [&str; 84] = [
    "theme", "font", "font-size", "bar", "sounds", "awake", "updates", "option", "command", "folder", "agents-open-as", "agent-updates", "chat-steps", "pull-watch", "pull-tell", "writer", "return-while-working",
    "keybind", "ghostty-keys", "go-on-at-reset", "unchecked-deletions", "ring-done", "ring-asks", "ring-failed", "ring-checks", "ring-tasks", "sound-file", "sound-volume",
    "quiet-hours", "done-when-merged", "done-after",
    "voice", "voice-language", "voice-english", "voice-key", "voice-sends", "voice-silence", "voice-words",
    "ring-limit", "chat-width", "chat-text-size", "send-with", "sidebar-rows", "about-card", "chat-hides", "new-work-agent", "new-work-place",
    "ring-renewed", "ring-resets", "renewed-when", "resets-when",
    // What the usage card and the bar say of a limit: what is left, or used (0.31).
    "usage-shows",
    // Whether keeping awake keeps the screen on too (0.31).
    "awake-screen",
    "voice-hears", "voice-models", "voice-server", "voice-microphone", "voice-tidy",
    // Settings › Git and Pull Requests (0.31): `app/shipping/choices.rs`.
    "commit-style", "commit-instructions", "branch-prefix", "on-default-branch", "diff-layout", "diff-wrap", "diff-whitespace", "diff-files", "diff-colours", "pull-request-drafts",
    // Whether Done and Snooze lead on to the next conversation (0.51).
    "next-after-done",
    // Whether agents draw pages into their answers (0.51).
    "chat-pages",
    // Whether somebody who reads further up in a chat stays there as they
    // send (0.51).
    "after-sending",
    // A picture of the window in front, by keys that work in every app, and
    // its words with it (0.52).
    "window-picture", "window-picture-words",
    // How the names that an agent makes from what was said are written (0.52).
    "chat-names",
    // How the words of the chats look beside their size (0.52): `app/talk/looks.rs`.
    "chat-line-height", "chat-contrast", "chat-code-font", "chat-code-size",
    // One of a few words each (0.53): `settings/chosen.rs`.
    "chat-opens-at", "screen-reader-speaks", "compact-while-idle", "compact-before-sending", "summaries-ahead", "check-spelling",
];

/// Those that are a list, with a line of the file for each thing in it: a
/// person's own words, as they write them in one field, and their microphones
/// in the order they are used (0.51).
pub const LISTED: [&str; 2] = ["voice-words", "voice-microphone"];

/// How wide a chat's column may be, by the names the settings give it, in
/// points: as wide as the chat is for `full`.
pub const CHAT_WIDTHS: [(&str, f64); 4] = [("narrow", 600.), ("medium", 720.), ("wide", 960.), ("full", f64::INFINITY)];

/// How large a chat's words may be, in points.
pub const CHAT_TEXT_SIZES: std::ops::RangeInclusive<u8> = 11..=20;

/// Return with ⌘ held, as the settings name it: with Ctrl on Linux. A
/// file brought from the other is read too.
const HELD_RETURN: [&str; 2] = if cfg!(target_os = "linux") { ["control-return", "command-return"] } else { ["command-return", "control-return"] };

/// What sends what is written in a chat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SendWith {
    /// Return.
    #[default]
    Return,
    /// ⌘Return, and Return is a new line.
    Held,
    /// Return while one line is written; once there are more it is a new line,
    /// and ⌘Return sends.
    OneLine,
}

impl SendWith {
    pub const ALL: [SendWith; 3] = [SendWith::Return, SendWith::Held, SendWith::OneLine];

    /// Its name in the settings.
    pub fn word(self) -> &'static str {
        match self {
            SendWith::Return => "return",
            SendWith::Held => HELD_RETURN[0],
            SendWith::OneLine => "return-for-one-line",
        }
    }

    pub fn named(word: &str) -> Option<SendWith> {
        SendWith::ALL.into_iter().find(|with| with.word() == word).or_else(|| HELD_RETURN.contains(&word).then_some(SendWith::Held))
    }
}

/// Where a chat stands once its person sent something.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AfterSending {
    /// At its end, which is followed.
    #[default]
    End,
    /// Where they read, also further up.
    Stay,
    /// With their message at the top, and its answer under it (0.52).
    Top,
}

impl AfterSending {
    pub const ALL: [AfterSending; 3] = [AfterSending::End, AfterSending::Stay, AfterSending::Top];

    /// Its name in the settings.
    pub fn word(self) -> &'static str {
        match self {
            AfterSending::End => "end",
            AfterSending::Stay => "stay",
            AfterSending::Top => "top",
        }
    }

    pub fn named(word: &str) -> Option<AfterSending> {
        AfterSending::ALL.into_iter().find(|after| after.word() == word)
    }
}

/// The words of the named rows under the list, in their order, as the
/// settings file says them (0.30).
pub const SIDEBAR_ROWS: [&str; 2] = ["pull-requests", "tasks"];

/// Which named rows stand, from the setting's value: the rows' words in
/// any order, or `none`. A file of before names `issues` too, the row of a
/// page that went: it is passed over.
pub fn sidebar_rows(value: &str) -> Result<[bool; 2], String> {
    let mut rows = [false; 2];
    if value.trim() == "none" {
        return Ok(rows);
    }
    for word in value.split([' ', ',']).filter(|word| !matches!(*word, "" | "issues")) {
        let at = SIDEBAR_ROWS.iter().position(|row| *row == word).ok_or_else(|| format!("sidebar-rows is none, or any of {}, not {value:?}", SIDEBAR_ROWS.join(", ")))?;
        rows[at] = true;
    }
    Ok(rows)
}

/// The setting's value for the rows that stand.
pub fn sidebar_rows_value(rows: [bool; 2]) -> String {
    let words: Vec<&str> = SIDEBAR_ROWS.iter().zip(rows).filter(|(_, on)| *on).map(|(word, _)| *word).collect();
    if words.is_empty() { "none".into() } else { words.join(" ") }
}

/// The name the settings give a chat's width.
pub fn chat_width_name(points: f64) -> &'static str {
    CHAT_WIDTHS.iter().find(|(_, wide)| *wide == points).map_or("medium", |(name, _)| name)
}

/// What Option does, by the names the settings give it, as Rex names
/// them: Alt on U.S. layouts and typing on the others, typing, Alt, or
/// Alt on one side alone. In the order the settings screen steps through.
pub const OPTION_KEYS: [(OptionKey, &str); 5] = [
    (OptionKey::AltOnUsLayouts, "automatic"),
    (OptionKey::Types, "characters"),
    (OptionKey::Alt, "alt"),
    (OptionKey::LeftAlt, "left-alt"),
    (OptionKey::RightAlt, "right-alt"),
];

/// The name the settings give what Option does.
pub fn option_name(option: OptionKey) -> &'static str {
    OPTION_KEYS.iter().find(|(key, _)| *key == option).map_or("automatic", |(_, name)| name)
}

/// The font by default, which is the system's: macOS keeps it to itself.
#[cfg(target_os = "macos")]
pub const SYSTEM_FONT: &str = "SF Mono";
#[cfg(target_os = "linux")]
pub const SYSTEM_FONT: &str = "monospace";

/// Whether this computer has a font of a name whose letters are all as wide;
/// what is wrong with it else.
pub fn monospaced(name: &str) -> Result<(), String> {
    if name.eq_ignore_ascii_case(SYSTEM_FONT) {
        return Ok(());
    }
    match desktop::font::Font::named(name, crate::app::FONT_SIZE)? {
        None => Err(format!("no font called {name:?} on this computer")),
        Some(font) if !font.is_monospaced() => Err(format!("{name} is not monospaced: a Terminal's letters must all be as wide")),
        Some(_) => Ok(()),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// The theme while macOS's appearance is light, and while it is dark.
    pub theme: (Theme, Theme),
    /// The Terminals' font, by name, and its size in points.
    pub font: String,
    pub font_size: f64,
    /// Whether the window has the bar at its bottom.
    pub bar: bool,
    /// Whether Alerts sound.
    pub sounds: bool,
    /// When the computer is kept from idle sleep: while agents work,
    /// always while something follows its Core (0.31), or never.
    pub awake: Awake,
    /// Whether that keeps the screen on too (0.31): it sleeps by default.
    pub awake_screen: bool,
    /// What the App does of itself about updates.
    pub updates: Mode,
    /// What Option does to the keys pressed with it.
    pub option: OptionKey,
    /// What a new Terminal runs in place of the user's login shell, as
    /// written: a program and its arguments, as Rex's Startup Command is;
    /// none for the shell itself.
    pub command: String,
    /// Where a new Terminal starts when no Terminal's folder is there to
    /// start in, as written: `~`, a path from it, or a full path.
    pub folder: String,
    /// Whether an agent that can be a chat opens as one, or as its own
    /// program in a Terminal, as before 0.18.
    pub chat: bool,
    /// What this computer does of itself about newer versions of its agents.
    pub agent_updates: Mode,
    /// How much of an agent's work a chat shows.
    pub steps: Steps,
    /// The kinds of rows that no chat shows.
    pub hides: hides::Hides,
    /// Whether this computer looks at GitHub every two minutes for the
    /// pull requests of its open workspaces.
    pub pull_watch: bool,
    /// What the watcher tells a workspace's agent of its pull request
    /// (0.31): off, failures (failed checks, changes asked for, comments,
    /// a conflict) or everything (also passed checks, an approval, a drop
    /// from the merge queue, a merge or a close). A pull request may say
    /// otherwise in its own header.
    pub pull_tell: &'static str,
    /// The profile that writes commit messages and pull requests; none
    /// for the workspace's own agent.
    pub writer: String,
    /// What new work starts with in a project that says nothing of its
    /// own (0.30): a profile, `terminal` for a Terminal only, or empty
    /// for the first agent; and where it goes, `branch` or `folder`, empty
    /// for the project's own folder.
    pub new_work_agent: String,
    pub new_work_place: String,
    /// How wide a chat's column may be, in points, from `CHAT_WIDTHS`.
    pub chat_width: f64,
    /// How large a chat's words are, in points: all of the chat grows with
    /// them, its column too.
    pub chat_text_size: u8,
    /// How else they look, and the code among them (0.52).
    pub looks: crate::app::Looks,
    /// What sends what is written in a chat.
    pub send_with: SendWith,
    /// Whether Return in a chat whose agent works makes the message wait
    /// its turn, rather than adding it to the turn (0.29).
    pub return_waits: bool,
    /// Where a chat stands once something was sent there (0.52).
    pub after_sending: AfterSending,
    /// Those that are one of a few words (0.53).
    pub chosen: Chosen,
    /// The keys a person gave commands, a line each, in the order of the
    /// file, each one understood: `super+shift+k=new_tab`, as Ghostty's.
    pub keybinds: Vec<String>,
    /// Whether the keys Ghostty's own file gives the commands the two share
    /// are taken, under the person's own lines.
    pub ghostty_keys: bool,
    /// Whether a chat its plan stopped goes on by itself when the plan
    /// starts anew, unless somebody wrote first.
    pub go_on: bool,
    /// Whether a deletion Claude Code cannot check is refused where it asks
    /// nobody else before it runs a command, so that it goes on with the rest;
    /// else it asks (0.52).
    pub refuses_unchecked: bool,
    /// What rings, and when a row is made Done by itself (0.29).
    pub rings: crate::notifications::Rings,
    /// Talking instead of typing, on a Mac (0.29).
    pub voice: crate::app::voice::Choices,
    /// Which named rows stand under the list: Pull Requests and Scheduled
    /// Tasks, in that order (0.30).
    pub sidebar_rows: [bool; 2],
    /// What the card about a conversation shows.
    pub about_card: card::Card,
    /// Whether the next conversation opens once the one in front was marked
    /// Done or snoozed (0.51).
    pub next_after_done: bool,
    /// Whether the agents of this computer are told that they can draw a
    /// page into an answer (0.51). One that an answer shows is drawn either
    /// way.
    pub chat_pages: bool,
    /// Whether the keys of Add Window to Chat work in every app of a Mac, and
    /// whether what the window says goes along (0.52).
    pub window_picture: bool,
    pub window_words: bool,
    /// How the names that an agent makes from what was said in a conversation
    /// are written, in the person's words; empty for its own way (0.52).
    pub chat_names: String,
    /// Whether the usage card and the bar say what is used of a limit
    /// rather than what is left (0.31).
    pub usage_used: bool,
    /// Settings › Git and Pull Requests (0.31).
    pub git: crate::app::shipping::choices::Git,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: (crate::app::theme::LIGHT, crate::app::theme::DARK),
            font: SYSTEM_FONT.into(),
            font_size: crate::app::FONT_SIZE,
            bar: true,
            sounds: true,
            awake: Awake::Agents,
            awake_screen: false,
            updates: Mode::Download,
            option: OptionKey::AltOnUsLayouts,
            command: String::new(),
            folder: "~".into(),
            chat: false,
            agent_updates: Mode::Download,
            steps: Steps::Everything,
            hides: hides::Hides::default(),
            pull_watch: true,
            pull_tell: "failures",
            writer: String::new(),
            new_work_agent: String::new(),
            new_work_place: String::new(),
            chat_width: 720.,
            chat_text_size: 14,
            looks: Default::default(),
            send_with: SendWith::Return,
            return_waits: false,
            after_sending: AfterSending::End,
            chosen: Chosen::default(),
            keybinds: Vec::new(),
            ghostty_keys: false,
            go_on: false,
            refuses_unchecked: false,
            rings: crate::notifications::Rings::default(),
            voice: Default::default(),
            sidebar_rows: [true; 2],
            about_card: card::Card::default(),
            next_after_done: true,
            chat_pages: true,
            window_picture: false,
            window_words: false,
            chat_names: String::new(),
            usage_used: false,
            git: Default::default(),
        }
    }
}

impl Settings {
    /// The settings a file's text gives: each line that is not understood
    /// is a problem, told with its number, and leaves its setting as it is
    /// in `now`; a setting the file does not name is as by default.
    pub fn parse(text: &str, now: &Settings) -> (Settings, Vec<Problem>) {
        Self::parse_in(text, now, crate::app::theme::folder().as_deref())
    }

    pub(crate) fn parse_in(text: &str, now: &Settings, themes: Option<&Path>) -> (Settings, Vec<Problem>) {
        let mut settings = Settings::default();
        let mut problems = Vec::new();
        for (number, line) in text.lines().enumerate() {
            let line = line.split_once('#').map_or(line, |(line, _)| line).trim();
            if line.is_empty() {
                continue;
            }
            let problem = match line.split_once('=') {
                None => format!("not a setting: {line:?}; a setting is a name, =, and a value"),
                Some((name, value)) => match settings.set(name.trim(), value.trim(), themes) {
                    Ok(()) => continue,
                    Err(problem) => {
                        settings.keep(name.trim(), now);
                        problem
                    }
                },
            };
            problems.push((number + 1, problem));
        }
        (settings, problems)
    }

    fn set(&mut self, name: &str, value: &str, themes: Option<&Path>) -> Result<(), String> {
        match name {
            "theme" => {
                let (light, dark) = value.split_once('/').unwrap_or((value, value));
                self.theme = Theme::named_in(themes, light.trim()).zip(Theme::named_in(themes, dark.trim())).ok_or_else(|| {
                    let names = theme::available_names_in(themes);
                    format!(
                        "theme is {}, or two for the system's light and dark appearances, such as light/oled; not {value:?}",
                        names.join(", ")
                    )
                })?;
            }
            "font" => {
                monospaced(value)?;
                self.font = value.into();
            }
            "font-size" => {
                self.font_size = value.parse().ok().filter(|size: &f64| FONT_SIZES.contains(size)).ok_or_else(|| format!("font-size is a size in points from 6 to 72, not {value:?}"))?;
            }
            "bar" => {
                self.bar = match value {
                    "on" | "true" => true,
                    "off" | "false" => false,
                    _ => return Err(format!("bar is on or off, not {value:?}")),
                };
            }
            "sounds" => {
                self.sounds = match value {
                    "on" | "true" => true,
                    "off" | "false" => false,
                    _ => return Err(format!("sounds is on or off, not {value:?}")),
                };
            }
            "awake" => self.awake = Awake::named(value).ok_or_else(|| format!("awake is agents, always or off, not {value:?}"))?,
            "awake-screen" => {
                self.awake_screen = match value {
                    "on" => true,
                    "sleep" => false,
                    _ => return Err(format!("awake-screen is sleep or on, not {value:?}")),
                };
            }
            "updates" => {
                self.updates = match value {
                    "download" => Mode::Download,
                    "check" => Mode::Check,
                    "off" => Mode::Off,
                    _ => return Err(format!("updates is download, check or off, not {value:?}")),
                };
            }
            "option" => {
                self.option = OPTION_KEYS.iter().find(|(_, name)| *name == value).map(|(key, _)| *key).ok_or_else(|| {
                    let names: Vec<&str> = OPTION_KEYS.iter().map(|(_, name)| *name).collect();
                    format!("option is {}, not {value:?}", names.join(", "))
                })?;
            }
            "command" => {
                if value.chars().any(char::is_control) {
                    return Err("command is a line of text, without control characters".into());
                }
                let words = words(value).ok_or("the command's quotes or backslashes are not closed")?;
                match words.first().map(String::as_str) {
                    Some("") => return Err("the command names no program".into()),
                    // A program named by its path is one this Mac can run,
                    // as Rex checks; one named alone is looked for as the
                    // Terminal would.
                    Some(program) if program.contains('/') && !runnable(Path::new(program)) => {
                        return Err(format!("{program} is not executable on this computer"));
                    }
                    _ => {}
                }
                self.command = value.into();
            }
            "agents-open-as" => {
                self.chat = match value {
                    "chat" => true,
                    "terminal" => false,
                    _ => return Err(format!("agents-open-as is chat or terminal, not {value:?}")),
                };
            }
            "agent-updates" => {
                self.agent_updates = Mode::of(value).ok_or_else(|| format!("agent-updates is install, check or off, not {value:?}"))?;
            }
            "chat-steps" => {
                self.steps = Steps::ALL.into_iter().find(|steps| steps.word() == value).ok_or_else(|| format!("chat-steps is everything, hide-worked, messages-only or last-answers, not {value:?}"))?;
            }
            "pull-tell" => {
                self.pull_tell = match value {
                    "off" => "off",
                    "failures" => "failures",
                    "everything" => "everything",
                    _ => return Err(format!("pull-tell is off, failures or everything, not {value:?}")),
                };
            }
            "pull-watch" => {
                self.pull_watch = match value {
                    "on" => true,
                    "off" => false,
                    _ => return Err(format!("pull-watch is on or off, not {value:?}")),
                };
            }
            "new-work-agent" => {
                let fine = value.len() <= 64 && value.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_@".contains(&b));
                if !fine {
                    return Err(format!("new-work-agent is the name of a profile, such as claude or codex@work, terminal, or nothing for the first agent; not {value:?}"));
                }
                self.new_work_agent = value.into();
            }
            "new-work-place" => {
                if !matches!(value, "" | "branch" | "folder") {
                    return Err(format!("new-work-place is branch, folder or nothing; not {value:?}"));
                }
                self.new_work_place = value.into();
            }
            "writer" => {
                let fine = value.len() <= 64 && value.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_@".contains(&b));
                if !fine {
                    return Err(format!("writer is the name of a profile, such as claude or codex@work, or nothing for the workspace's own agent; not {value:?}"));
                }
                self.writer = value.into();
            }
            // Each line gives keys; one not understood is skipped.
            "keybind" => {
                crate::app::shortcuts::parse(value)?;
                self.keybinds.push(value.into());
            }
            "ghostty-keys" => {
                self.ghostty_keys = match value {
                    "on" | "true" => true,
                    "off" | "false" => false,
                    _ => return Err(format!("ghostty-keys is on or off, not {value:?}")),
                };
            }
            "go-on-at-reset" => {
                self.go_on = match value {
                    "on" => true,
                    "off" => false,
                    _ => return Err(format!("go-on-at-reset is on or off, not {value:?}")),
                };
            }
            "unchecked-deletions" => {
                self.refuses_unchecked = match value {
                    "ask" => false,
                    "refuse" => true,
                    _ => return Err(format!("unchecked-deletions is ask or refuse, not {value:?}")),
                };
            }
            "folder" => {
                let found = folder_path(value).ok_or_else(|| format!("folder is ~, a path from it such as ~/code, or a full path, not {value:?}"))?;
                if !found.is_dir() {
                    return Err(format!("there is no folder at {}", found.display()));
                }
                self.folder = value.into();
            }
            "chat-width" => {
                let names = CHAT_WIDTHS.map(|(name, _)| name);
                self.chat_width = CHAT_WIDTHS.iter().find(|(name, _)| *name == value).map(|(_, wide)| *wide).ok_or_else(|| format!("chat-width is {}, not {value:?}", names.join(", ")))?;
            }
            "chat-text-size" => {
                let (least, most) = (CHAT_TEXT_SIZES.start(), CHAT_TEXT_SIZES.end());
                self.chat_text_size = value.parse().ok().filter(|size| CHAT_TEXT_SIZES.contains(size)).ok_or_else(|| format!("chat-text-size is a whole number of points from {least} to {most}, not {value:?}"))?;
            }
            _ if crate::app::LOOKS.contains(&name) => self.looks.take(name, value)?,
            "send-with" => {
                self.send_with = SendWith::named(value).ok_or_else(|| {
                    let [first, second, third] = SendWith::ALL.map(SendWith::word);
                    format!("send-with is {first}, {second} or {third}, not {value:?}")
                })?;
            }
            "return-while-working" => {
                self.return_waits = match value {
                    "adds" => false,
                    "waits" => true,
                    _ => return Err(format!("return-while-working is adds or waits, not {value:?}")),
                };
            }
            "after-sending" => {
                self.after_sending = AfterSending::named(value).ok_or_else(|| format!("after-sending is end, stay or top, not {value:?}"))?;
            }
            name if let Some(choice) = Choice::named(name) => self.chosen.set(choice, value)?,
            "sidebar-rows" => self.sidebar_rows = sidebar_rows(value)?,
            "about-card" => self.about_card = card::Card::parse(value)?,
            "chat-hides" => self.hides = hides::Hides::parse(value),
            "next-after-done" => {
                self.next_after_done = match value {
                    "on" => true,
                    "off" => false,
                    _ => return Err(format!("next-after-done is on or off, not {value:?}")),
                };
            }
            "chat-pages" => {
                self.chat_pages = match value {
                    "on" => true,
                    "off" => false,
                    _ => return Err(format!("chat-pages is on or off, not {value:?}")),
                };
            }
            "window-picture" | "window-picture-words" => {
                let on = match value {
                    "on" => true,
                    "off" => false,
                    _ => return Err(format!("{name} is on or off, not {value:?}")),
                };
                *(if name == "window-picture" { &mut self.window_picture } else { &mut self.window_words }) = on;
            }
            "chat-names" => {
                if value.len() > 2000 || value.chars().any(char::is_control) {
                    return Err("chat-names is one line of up to 2000 bytes".into());
                }
                self.chat_names = value.into();
            }
            "usage-shows" => {
                self.usage_used = match value {
                    "left" => false,
                    "used" => true,
                    _ => return Err(format!("usage-shows is left or used, not {value:?}")),
                };
            }
            _ if crate::notifications::NAMES.contains(&name) => self.rings.set(name, value)?,
            _ if crate::app::shipping::choices::NAMES.contains(&name) => self.git.set(name, value)?,
            "voice" | "voice-language" | "voice-english" | "voice-key" | "voice-sends" | "voice-silence" | "voice-words" | "voice-hears" | "voice-models" | "voice-server" | "voice-microphone" | "voice-tidy" => self.voice.set(name, value)?,
            _ => return Err(format!("no setting called {name:?}; the settings are {}", NAMES.join(", "))),
        }
        Ok(())
    }

    /// Leaves a setting as it is in `now`.
    fn keep(&mut self, name: &str, now: &Settings) {
        match name {
            "theme" => self.theme = now.theme,
            "font" => self.font.clone_from(&now.font),
            "font-size" => self.font_size = now.font_size,
            "bar" => self.bar = now.bar,
            "sounds" => self.sounds = now.sounds,
            "awake" => self.awake = now.awake,
            "awake-screen" => self.awake_screen = now.awake_screen,
            "updates" => self.updates = now.updates,
            "option" => self.option = now.option,
            "command" => self.command.clone_from(&now.command),
            "folder" => self.folder.clone_from(&now.folder),
            "agents-open-as" => self.chat = now.chat,
            "agent-updates" => self.agent_updates = now.agent_updates,
            "chat-steps" => self.steps = now.steps,
            "pull-watch" => self.pull_watch = now.pull_watch,
            "pull-tell" => self.pull_tell = now.pull_tell,
            "writer" => self.writer.clone_from(&now.writer),
            "new-work-agent" => self.new_work_agent.clone_from(&now.new_work_agent),
            "new-work-place" => self.new_work_place.clone_from(&now.new_work_place),
            "chat-width" => self.chat_width = now.chat_width,
            "chat-text-size" => self.chat_text_size = now.chat_text_size,
            _ if crate::app::LOOKS.contains(&name) => self.looks.keep(name, &now.looks),
            "send-with" => self.send_with = now.send_with,
            "return-while-working" => self.return_waits = now.return_waits,
            "after-sending" => self.after_sending = now.after_sending,
            name if let Some(choice) = Choice::named(name) => self.chosen.keep(choice, &now.chosen),
            "ghostty-keys" => self.ghostty_keys = now.ghostty_keys,
            "go-on-at-reset" => self.go_on = now.go_on,
            "unchecked-deletions" => self.refuses_unchecked = now.refuses_unchecked,
            "sidebar-rows" => self.sidebar_rows = now.sidebar_rows,
            "about-card" => self.about_card = now.about_card,
            "chat-hides" => self.hides.clone_from(&now.hides),
            "next-after-done" => self.next_after_done = now.next_after_done,
            "chat-pages" => self.chat_pages = now.chat_pages,
            "window-picture" => self.window_picture = now.window_picture,
            "window-picture-words" => self.window_words = now.window_words,
            "chat-names" => self.chat_names.clone_from(&now.chat_names),
            "usage-shows" => self.usage_used = now.usage_used,
            _ if crate::app::shipping::choices::NAMES.contains(&name) => self.git.keep(name, &now.git),
            "voice" | "voice-language" | "voice-english" | "voice-key" | "voice-sends" | "voice-silence" | "voice-words" | "voice-hears" | "voice-models" | "voice-server" | "voice-microphone" | "voice-tidy" => self.voice.keep(name, &now.voice),
            _ => self.rings.keep(name, &now.rings),
        }
    }
}

/// The settings as a settings file says them.
impl fmt::Display for Settings {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let (light, dark) = self.theme;
        if light == dark {
            writeln!(f, "theme = {}", light.name)?;
        } else {
            writeln!(f, "theme = {}/{}", light.name, dark.name)?;
        }
        writeln!(f, "font = {}", self.font)?;
        writeln!(f, "font-size = {}", self.font_size)?;
        writeln!(f, "bar = {}", if self.bar { "on" } else { "off" })?;
        writeln!(f, "sounds = {}", if self.sounds { "on" } else { "off" })?;
        writeln!(f, "awake = {}", self.awake.word())?;
        writeln!(f, "updates = {}", self.updates.name())?;
        writeln!(f, "option = {}", option_name(self.option))?;
        if self.command.is_empty() {
            writeln!(f, "command =")?;
        } else {
            writeln!(f, "command = {}", self.command)?;
        }
        writeln!(f, "folder = {}", self.folder)?;
        writeln!(f, "agents-open-as = {}", if self.chat { "chat" } else { "terminal" })?;
        writeln!(f, "agent-updates = {}", self.agent_updates.word())?;
        writeln!(f, "chat-steps = {}", self.steps.word())?;
        writeln!(f, "pull-watch = {}", if self.pull_watch { "on" } else { "off" })?;
        writeln!(f, "pull-tell = {}", self.pull_tell)?;
        if self.writer.is_empty() { writeln!(f, "writer =")?; } else { writeln!(f, "writer = {}", self.writer)?; }
        if self.new_work_agent.is_empty() { writeln!(f, "new-work-agent =")?; } else { writeln!(f, "new-work-agent = {}", self.new_work_agent)?; }
        if self.new_work_place.is_empty() { writeln!(f, "new-work-place =")?; } else { writeln!(f, "new-work-place = {}", self.new_work_place)?; }
        writeln!(f, "chat-width = {}", chat_width_name(self.chat_width))?;
        writeln!(f, "chat-text-size = {}", self.chat_text_size)?;
        writeln!(f, "send-with = {}", self.send_with.word())?;
        writeln!(f, "return-while-working = {}", if self.return_waits { "waits" } else { "adds" })?;
        writeln!(f, "go-on-at-reset = {}", if self.go_on { "on" } else { "off" })?;
        writeln!(f, "unchecked-deletions = {}", if self.refuses_unchecked { "refuse" } else { "ask" })?;
        write!(f, "{}", self.rings)?;
        // Talking, on a Mac and on Linux since 0.30.
        write!(f, "{}", self.voice)?;
        write!(f, "{}", self.git)?;
        // The rows under the list are told only where some are hidden.
        if self.sidebar_rows != [true; 2] {
            writeln!(f, "sidebar-rows = {}", sidebar_rows_value(self.sidebar_rows))?;
        }
        if self.about_card != card::Card::default() {
            writeln!(f, "about-card = {}", self.about_card.value())?;
        }
        if self.hides != hides::Hides::default() {
            writeln!(f, "chat-hides = {}", self.hides.value())?;
        }
        // As the rows: a file of before reads the same.
        if !self.next_after_done {
            writeln!(f, "next-after-done = off")?;
        }
        if !self.chat_pages {
            writeln!(f, "chat-pages = off")?;
        }
        if self.after_sending != AfterSending::End {
            writeln!(f, "after-sending = {}", self.after_sending.word())?;
        }
        for (name, word) in self.chosen.lines() {
            writeln!(f, "{name} = {word}")?;
        }
        // Off until somebody turns them on: likewise.
        for (name, on) in [("window-picture", self.window_picture), ("window-picture-words", self.window_words)] {
            if on {
                writeln!(f, "{name} = on")?;
            }
        }
        if !self.chat_names.is_empty() {
            writeln!(f, "chat-names = {}", self.chat_names)?;
        }
        if self.usage_used {
            writeln!(f, "usage-shows = used")?;
        }
        write!(f, "{}", self.looks)?;
        // Only where the screen stays on: a file of before reads the same.
        if self.awake_screen {
            writeln!(f, "awake-screen = on")?;
        }
        // Keys are told only where they are not Moonship's own.
        if self.ghostty_keys {
            writeln!(f, "ghostty-keys = on")?;
        }
        for keybind in &self.keybinds {
            writeln!(f, "keybind = {keybind}")?;
        }
        Ok(())
    }
}

/// How much of an agent's work a chat shows: all of it, folded as it goes;
/// only what failed and what needs the person; only what was said; or of that
/// only what each turn came to (0.54).
/// Nothing a person must allow is ever left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Steps {
    #[default]
    Everything,
    HideWorked,
    Messages,
    Answers,
}

impl Steps {
    pub const ALL: [Steps; 4] = [Steps::Everything, Steps::HideWorked, Steps::Messages, Steps::Answers];

    /// Whether only what was said shows, or less than that.
    pub fn said_only(self) -> bool {
        matches!(self, Steps::Messages | Steps::Answers)
    }

    /// As the settings file says it.
    pub fn word(self) -> &'static str {
        match self {
            Steps::Everything => "everything",
            Steps::HideWorked => "hide-worked",
            Steps::Messages => "messages-only",
            Steps::Answers => "last-answers",
        }
    }

    /// As the screen says it.
    pub fn name(self) -> &'static str {
        match self {
            Steps::Everything => "All Steps",
            Steps::HideWorked => "Hide What Worked",
            Steps::Messages => "Messages Only",
            Steps::Answers => "Last Answers Only",
        }
    }

    /// What it shows, in one line.
    pub fn about(self) -> &'static str {
        match self {
            Steps::Everything => "Every step the agent takes, folded as it goes.",
            Steps::HideWorked => "Steps that went well fold into one line. What failed, runs or asks stays.",
            Steps::Messages => "Only what was asked and the answers.",
            Steps::Answers => "Of each turn only its last answer. What runs, failed or asks stays.",
        }
    }
}

/// The words of a command, split as a shell splits them and no further, as
/// Rex splits its Startup Command: at spaces and tabs; `'` quotes all to
/// the next `'`; `"` all to the next `"` but for a backslash before one of
/// `$` `` ` `` `"` `\`, which gives it; a backslash elsewhere gives the
/// character after it; and `~` beginning a word, unquoted, alone or before
/// `/`, is the home folder. Nothing else is the shell's: `$`, `*`, `;` and
/// the rest are themselves. None if a quote or a backslash is left open.
pub fn words(line: &str) -> Option<Vec<String>> {
    let home = std::env::var("HOME").ok().filter(|home| home.starts_with('/'));
    let (mut words, mut word): (Vec<String>, Option<String>) = (Vec::new(), None);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' => words.extend(word.take()),
            '\'' => {
                let word = word.get_or_insert_default();
                loop {
                    match chars.next()? {
                        '\'' => break,
                        c => word.push(c),
                    }
                }
            }
            '"' => {
                let word = word.get_or_insert_default();
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => match chars.next()? {
                            c @ ('$' | '`' | '"' | '\\') => word.push(c),
                            c => word.extend(['\\', c]),
                        },
                        c => word.push(c),
                    }
                }
            }
            '\\' => word.get_or_insert_default().push(chars.next()?),
            '~' if word.is_none() && home.is_some() && matches!(chars.peek(), None | Some(' ' | '\t' | '/')) => word = home.clone(),
            c => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    Some(words)
}

/// Whether `path` is a file this user may run.
fn runnable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata().is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

/// The folder a `folder` setting names: `~` and a path from it are in the
/// home folder; any other must be a full path.
fn folder_path(value: &str) -> Option<PathBuf> {
    let home = || std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_absolute());
    match value {
        "~" => home(),
        _ if let Some(rest) = value.strip_prefix("~/") => Some(home()?.join(rest)),
        _ if value.starts_with('/') => Some(PathBuf::from(value)),
        _ => None,
    }
}

impl Settings {
    /// Where a new Terminal starts when no Terminal's folder is there to
    /// start in: the folder these settings name, while it is there.
    pub fn start_folder(&self) -> Option<PathBuf> {
        folder_path(&self.folder).filter(|folder| folder.is_dir())
    }

    /// The program a new Terminal runs and its arguments: none for the
    /// user's login shell.
    pub fn command_words(&self) -> Vec<String> {
        words(&self.command).unwrap_or_default()
    }
}

/// What the settings file would say for what was typed in the settings
/// screen's field of a setting, the spaces at its ends left out: an empty
/// folder is the home folder, as by default. Or why the settings would
/// not take it, as they would tell of its line; and a `#`, which the file
/// takes for a comment's beginning.
pub fn typed(name: &str, text: &str) -> Result<String, String> {
    let value = match (name, text.trim()) {
        ("folder", "") => "~",
        (_, value) => value,
    };
    if value.contains('#') {
        return Err("a # begins a comment in the settings file, so no setting has one".into());
    }
    let mut settings = Settings::default();
    // A list is taken line by line, those left empty left out.
    if LISTED.contains(&name) {
        let lines: Vec<&str> = value.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
        for line in &lines {
            settings.set(name, line, None)?;
        }
        return Ok(lines.join("\n"));
    }
    settings.set(name, value, None)?;
    Ok(value.to_owned())
}

/// The settings the file says now, each line not understood leaving its
/// setting as by default; the defaults if there is none. While it cannot be
/// read, as it told them last here.
pub fn current() -> Settings {
    static LAST: std::sync::Mutex<Option<Settings>> = std::sync::Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    match path().map_or(Ok(None), |path| read(&path, &Settings::default())) {
        Ok(read) => last.insert(read.map(|(settings, _)| settings).unwrap_or_default()).clone(),
        Err(_) => last.clone().unwrap_or_default(),
    }
}

/// Where the settings are: `MOONSHIP_SETTINGS`, as tests say, or
/// `moonship/settings` in the user's configuration folder.
pub fn path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("MOONSHIP_SETTINGS") {
        return Some(path.into());
    }
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|path| path.is_absolute());
    let config = config.or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(config.join("moonship").join("settings"))
}

/// A line of the settings file not understood: its number, and why.
pub type Problem = (usize, String);

/// A problem as a compiler would tell it: the file, the line, why.
pub fn told(path: &Path, (line, problem): &Problem) -> String {
    format!("{}:{line}: {problem}", path.display())
}

/// What a settings file begins with when Moonship makes it.
const HEADER: &str = "# Moonship's settings. Each line is a name, =, and a value; # begins a\n# comment. A change applies as it is saved; `moonship settings` tells\n# what is wrong.\n";

/// Reads the settings file: None when there is none, which means the
/// defaults.
pub fn read(path: &Path, now: &Settings) -> Result<Option<(Settings, Vec<Problem>)>, String> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(Settings::parse(&String::from_utf8_lossy(&bytes), now))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

/// The sizes of the Terminals' text, in points.
pub const FONT_SIZES: std::ops::RangeInclusive<f64> = 6.0..=72.0;

impl Settings {
    /// The Terminals' font, as these settings name it.
    pub fn terminal_font(&self) -> Result<desktop::font::Font, String> {
        self.terminal_font_at(self.font_size)
    }

    /// The Terminals' font, as these settings name it, at `size` points.
    pub fn terminal_font_at(&self, size: f64) -> Result<desktop::font::Font, String> {
        if self.font.eq_ignore_ascii_case(SYSTEM_FONT) || crate::app::plain::bare() {
            return desktop::font::Font::monospaced(size);
        }
        desktop::font::Font::named(&self.font, size)?.ok_or_else(|| format!("no font called {:?} on this computer", self.font))
    }
}

/// How long the settings file must be still after a change to be read:
/// a save in place empties the file before it writes it.
const SETTLE: Duration = Duration::from_millis(50);

/// How long it is waited for at most: the folder watched may be a busy
/// one, the home folder itself while there is no `~/.config`, and never
/// still.
const SETTLE_AT_MOST: Duration = Duration::from_millis(500);

/// How many files in the themes folder are opened with `O_EVTONLY` at once,
/// so a crowded folder cannot exhaust file descriptors.
const WATCHED_THEMES: usize = 128;

/// How long it is between two looks where the system lets nobody watch: on
/// Linux a person may have only so many watches, which other programs can
/// have taken all.
const UNWATCHED: Duration = Duration::from_secs(5);

/// Watches the settings file, its themes folder and the folders it is in,
/// calling `changed` when the settings file or an imported theme file has
/// changed and been still for `SETTLE`, or for `SETTLE_AT_MOST`. It begins
/// from `seen`, the `snapshot` whoever watches took before it read them:
/// what was saved since, before the watching began, is told at once. It never
/// ends: what cannot be watched now is looked at again in a while.
pub fn watch(path: &Path, seen: Snapshot, changed: impl Fn()) -> ! {
    let (mut last, mut said) = (seen, false);
    loop {
        let watched = opened(path, places(path)).and_then(Opened::watched);
        // Watched before it is read: no change goes unseen. Another file
        // written beside the settings file leaves everything as it was,
        // and wakes nobody.
        let now = snapshot(path);
        if now != last {
            last = now;
            changed();
        }
        if let Err(e) = watched.and_then(|watched| watched.change()) {
            if !std::mem::replace(&mut said, true) {
                eprintln!("moonship: cannot watch {}, which is looked at every {} s: {e}", path.display(), UNWATCHED.as_secs());
            }
            std::thread::sleep(UNWATCHED);
        }
    }
}

/// What the settings file and its themes folder hold, for `watch` to compare.
#[derive(PartialEq, Eq)]
pub struct Snapshot {
    settings: Result<Vec<u8>, ErrorKind>,
    themes: Vec<(String, Vec<u8>)>,
}

/// What the settings file and every valid imported theme file hold.
pub fn snapshot(path: &Path) -> Snapshot {
    let settings = std::fs::read(path).map_err(|e| e.kind());
    let themes = theme::folder_for(path)
        .map(|dir| {
            theme::imported_files(&dir)
                .into_iter()
                .filter_map(|(name, file)| Some((name, std::fs::read(file).ok()?)))
                .collect()
        })
        .unwrap_or_default();
    Snapshot { settings, themes }
}

/// What there is to watch of the settings file: itself, the nearest folder
/// above it that exists and the one above that, and the themes folder with
/// its files. The second one, as a folder that is held open tells nothing on
/// Linux when it is taken away itself.
fn places(path: &Path) -> Vec<PathBuf> {
    let folders = path.ancestors().skip(1).filter(|folder| folder.exists()).take(2);
    let themes = theme::folder_for(path);
    let files = themes.iter().flat_map(|themes| theme::imported_files(themes)).take(WATCHED_THEMES).map(|(_, file)| file);
    [path].into_iter().chain(folders).chain(themes.as_deref()).map(Path::to_owned).chain(files).filter(|place| place.exists()).collect()
}

/// What was opened to be watched, which a rename or a deletion leaves behind.
struct Opened {
    path: PathBuf,
    /// All there was, also what nobody may open.
    places: Vec<PathBuf>,
    files: Vec<(PathBuf, File)>,
    /// Whether none of them had gone by then.
    whole: bool,
}

fn opened(path: &Path, places: Vec<PathBuf>) -> std::io::Result<Opened> {
    let (mut files, mut whole) = (Vec::new(), true);
    for place in &places {
        match std::fs::OpenOptions::new().read(true).custom_flags(O_EVTONLY).open(place) {
            Ok(file) => files.push((place.clone(), file)),
            // What nobody may open leaves all the others watched.
            Err(e) if e.kind() == ErrorKind::PermissionDenied => {}
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => whole = false,
            Err(e) => return Err(e),
        }
    }
    Ok(Opened { path: path.to_owned(), places, files, whole })
}

/// A queue of the changes to what was opened.
struct Watched {
    queue: Kqueue,
    _files: Vec<(PathBuf, File)>,
    /// Whether all that is there now is what is watched.
    whole: bool,
}

impl Opened {
    fn watched(self) -> std::io::Result<Watched> {
        let (queue, mut none) = (Kqueue::new()?, true);
        for (_, file) in &self.files {
            let all = NOTE_DELETE | NOTE_WRITE | NOTE_EXTEND | NOTE_ATTRIB | NOTE_LINK | NOTE_RENAME | NOTE_REVOKE;
            match queue.change(file.as_raw_fd() as usize, EVFILT_VNODE, EV_ADD | EV_CLEAR, all) {
                Ok(()) => none = false,
                // On Linux one that may not be read is opened all the same.
                Err(e) if e.kind() == ErrorKind::PermissionDenied => {}
                Err(e) => return Err(e),
            }
        }
        if none {
            return Err(ErrorKind::NotFound.into());
        }
        // Something else can have come to stand in the place of one between
        // its opening and now, and nothing would ever tell of that one.
        let which = |meta: std::io::Result<std::fs::Metadata>| meta.ok().map(|meta| (meta.dev(), meta.ino()));
        let same = self.files.iter().all(|(place, file)| which(file.metadata()) == which(std::fs::metadata(place)));
        let whole = self.whole && same && places(&self.path) == self.places;
        Ok(Watched { queue, _files: self.files, whole })
    }
}

impl Watched {
    /// Waits until something changed there, and has been still since. Where
    /// not all is watched it is not waited for long: whoever asked looks
    /// again, and watches what is there then.
    fn change(&self) -> std::io::Result<()> {
        let mut events = [Kevent { ident: 0, filter: 0, flags: 0, fflags: 0, data: 0, udata: 0 }; 4];
        self.queue.wait(&mut events, (!self.whole).then_some(SETTLE))?;
        let until = std::time::Instant::now() + SETTLE_AT_MOST;
        while std::time::Instant::now() < until && self.queue.wait(&mut events, Some(SETTLE))? > 0 {}
        Ok(())
    }
}

/// The `settings` command: prints the settings the App applies, as a
/// settings file, and tells each problem. False if there are problems.
pub fn run() -> Result<bool, String> {
    let path = path().ok_or("no settings file: neither MOONSHIP_SETTINGS nor HOME is set")?;
    let (settings, problems) = match read(&path, &Settings::default())? {
        Some(read) => {
            println!("# {}", path.display());
            read
        }
        None => {
            println!("# {} (there is none: the defaults)", path.display());
            (Settings::default(), Vec::new())
        }
    };
    // Where its Core is reached: what a program it started finds too.
    println!("# Moonship's runtime folder is {}", crate::runtime::Runtime::locate().dir.display());
    print!("{settings}");
    for problem in &problems {
        eprintln!("{}", told(&path, problem));
    }
    Ok(problems.is_empty())
}

/// What a line says of the setting `name`, if it is one of its own.
fn said<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let line = line.split_once('#').map_or(line, |(line, _)| line);
    line.split_once('=').filter(|(n, _)| n.trim() == name).map(|(_, value)| value.trim())
}

/// What a file says of the setting `name`: each line of it, in their order.
fn says<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    lines_of(text).into_iter().filter_map(|line| said(line, name)).collect()
}

/// Changes the lines of the settings file as `make` does, and gives its text
/// then. One that Moonship makes begins with a word on what it is. Nothing is
/// written of which `name` would not be read as `meant`; why it was not is told
/// in a sentence.
fn change(path: &Path, name: &str, meant: impl Fn(&[&str]) -> bool, make: impl Fn(Vec<&str>) -> Vec<String>) -> Result<String, String> {
    Store::new(path).change(
        |new| meant(&says(&text_of(Some(new)), name)),
        |held| {
            let old = if held.is_some() { text_of(held) } else { HEADER.to_owned() };
            let new = make(lines_of(&old)).join("\n") + "\n";
            Ok((New::Bytes(bytes_of(&new, held)), new))
        },
    )
}

/// Writes one setting into the settings file as a person would: on the
/// last line that has it, its comment kept, or else on a new line at the
/// end; every other line as it was; nothing after the `=` of a value that
/// is nothing. Makes the file, and its folder, if need be. Returns the new
/// text.
pub fn write_setting(path: &Path, name: &str, value: &str) -> Result<String, String> {
    let listed = LISTED.contains(&name);
    // A line for each, of a list.
    let values: Vec<&str> = if listed && !value.is_empty() { value.lines().map(str::trim).collect() } else { vec![value.trim()] };
    let meant = |says: &[&str]| if listed { says == values } else { says.last() == values.last() };
    change(path, name, meant, |lines| written(lines, name, &values, listed))
}

fn written(lines: Vec<&str>, name: &str, values: &[&str], listed: bool) -> Vec<String> {
    let mut lines: Vec<String> = lines.into_iter().map(str::to_owned).collect();
    // The line with another value, its indent and its comment kept.
    let with = |old: &str, value: &str| {
        let indent = &old[..old.len() - old.trim_start().len()];
        let comment = old.find('#').map_or("", |at| &old[old[..at].trim_end().len()..]);
        format!("{indent}{}{comment}", format!("{name} = {value}").trim_end())
    };
    if listed {
        // Where the first of them stood: one that says the same stays as it
        // was written.
        let old: Vec<(String, String)> = lines.iter().filter_map(|line| Some((said(line, name)?.to_owned(), line.clone()))).collect();
        let at = lines.iter().position(|line| said(line, name).is_some()).unwrap_or(lines.len());
        lines.retain(|line| said(line, name).is_none());
        let new = values.iter().enumerate().map(|(i, value)| match (old.iter().find(|(said, _)| said == value), old.get(i)) {
            (Some((_, line)), _) => line.clone(),
            (None, Some((said, line))) if !values.contains(&said.as_str()) => with(line, value),
            _ => with("", value),
        });
        lines.splice(at..at, new.collect::<Vec<String>>());
    } else {
        match lines.iter().rposition(|line| said(line, name).is_some()) {
            Some(i) => lines[i] = with(&lines[i], values[0]),
            None => lines.push(with("", values[0])),
        }
    }
    lines
}

/// Takes out of the settings file the lines of setting `name` whose value
/// `gone` says, and adds a line for each of `added` at its end, every other
/// line as it was: for settings a file has many lines of, as `keybind`.
/// Makes the file if need be. Returns the new text.
pub fn rewrite_lines(path: &Path, name: &str, gone: impl Fn(&str) -> bool, added: &[String]) -> Result<String, String> {
    change(path, name, |says| says.ends_with(&added.iter().map(|value| value.trim()).collect::<Vec<_>>()), |lines| {
        let stay = lines.into_iter().filter(|line| !said(line, name).is_some_and(&gone)).map(str::to_owned);
        stay.chain(added.iter().map(|value| format!("{name} = {value}"))).collect()
    })
}

/// Makes the settings file, if there is none, with every setting as it is
/// now, so that it shows them all.
pub fn make(path: &Path, settings: &Settings) -> Result<(), String> {
    Store::new(path).change(|_| true, |held| Ok((if held.is_none() { New::Bytes(format!("{HEADER}{settings}").into()) } else { New::Same }, ())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patience::comes;

    /// Also through a link, whose file is the one that is written.
    #[test]
    fn a_setting_is_on_the_disk_before_the_file_has_its_name() {
        crate::alone::alone(|dir| {
            std::fs::create_dir_all(dir.join("own")).unwrap();
            let (link, file) = (dir.join("settings"), dir.join("own/mine"));
            std::fs::write(&file, "sounds = on\n").unwrap();
            std::os::unix::fs::symlink(&file, &link).unwrap();
            crate::restore::steps::taken();
            write_setting(&link, "sounds", "off").unwrap();
            assert_eq!(crate::restore::steps::taken(), ["flush .mine.partial", "rename mine", "flush own"]);
            assert!(link.is_symlink() && std::fs::read_to_string(&file).unwrap() == "sounds = off\n");
            assert_eq!(std::fs::read_dir(dir.join("own")).unwrap().count(), 1);
        });
    }

    #[test]
    fn agents_open_in_terminals_until_one_chooses_chats() {
        let (settings, problems) = Settings::parse("agents-open-as = chat\n", &Settings::default());
        assert!(problems.is_empty() && settings.chat, "{problems:?}");
        // No word of it, and no file: Terminals, as they always were.
        assert!(!Settings::parse("theme = dark\n", &Settings::default()).0.chat);
        assert!(!Settings::default().chat);
        assert!(Settings::parse("agents-open-as = soon\n", &Settings::default()).1.len() == 1);
    }

    #[test]
    fn the_bar_at_the_bottom_is_there_until_it_is_turned_off() {
        assert!(Settings::default().bar && Settings::parse("theme = dark\n", &Settings::default()).0.bar);
        let (settings, problems) = Settings::parse("bar = off\n", &Settings::default());
        assert!(problems.is_empty() && !settings.bar, "{problems:?}");
        assert!(settings.to_string().contains("\nbar = off\n"));
        // One not understood leaves it as it is.
        let (settings, problems) = Settings::parse("bar = hidden\n", &settings);
        assert!(problems.len() == 1 && problems[0].1 == "bar is on or off, not \"hidden\"" && !settings.bar, "{problems:?}");
    }

    #[test]
    fn agents_keep_the_computer_awake_until_that_is_turned_off() {
        // A file of before reads the same: agents by default, off, and the
        // screen sleeping as it did.
        assert_eq!((Settings::default().awake, Settings::default().awake_screen), (Awake::Agents, false));
        let (settings, problems) = Settings::parse("awake = off\n", &Settings::default());
        assert!(problems.is_empty() && settings.awake == Awake::Off && !settings.awake_screen, "{problems:?}");
        assert!(settings.to_string().contains("\nawake = off\n") && !settings.to_string().contains("awake-screen"));
        assert_eq!(Settings::parse("awake = agents\n", &settings).0.awake, Awake::Agents);
        // 0.31's: always, and the screen kept on, written back as read.
        let (settings, problems) = Settings::parse("awake = always\nawake-screen = on\n", &settings);
        assert!(problems.is_empty() && settings.awake == Awake::Always && settings.awake_screen, "{problems:?}");
        let text = settings.to_string();
        assert!(text.contains("\nawake = always\n") && text.contains("\nawake-screen = on\n"), "{text}");
        let (kept, problems) = Settings::parse("awake = sometimes\nawake-screen = dim\n", &settings);
        assert!(problems.len() == 2 && kept.awake == Awake::Always && kept.awake_screen, "{problems:?}");
    }

    #[test]
    fn agents_are_updated_by_themselves_until_the_person_says_otherwise() {
        assert_eq!(Settings::default().agent_updates, Mode::Download);
        for (line, mode) in [("off", Mode::Off), ("check", Mode::Check), ("install", Mode::Download)] {
            let (settings, problems) = Settings::parse(&format!("agent-updates = {line}\n"), &Settings::default());
            assert!(problems.is_empty() && settings.agent_updates == mode, "{problems:?}");
            assert!(settings.to_string().contains(&format!("\nagent-updates = {line}\n")));
        }
        let (settings, problems) = Settings::parse("agent-updates = never\n", &Settings::default());
        assert!(problems.len() == 1 && settings.agent_updates == Mode::Download, "{problems:?}");
        assert!(Settings::default().to_string().contains("\npull-watch = on\n"));
        assert!(Settings::default().to_string().contains("\nwriter =\n"));
        assert!(Settings::default().to_string().contains("\nreturn-while-working = adds\n"));
        assert!(Settings::default().to_string().contains("\ngo-on-at-reset = off\n"));
    }

    /// New Work's two rows moved to the Projects page in 0.31: what a person
    /// chose in 0.30 reads the same and is written back unchanged.
    #[test]
    fn new_works_defaults_of_before_read_and_write_the_same() {
        let (settings, problems) = Settings::parse("new-work-agent = claude@work\nnew-work-place = folder\n", &Settings::default());
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!((settings.new_work_agent.as_str(), settings.new_work_place.as_str()), ("claude@work", "folder"));
        let written = settings.to_string();
        assert!(written.contains("\nnew-work-agent = claude@work\n") && written.contains("\nnew-work-place = folder\n"), "{written}");
    }

    /// The writer chosen in Settings is a profile as it is named, of the
    /// agent's own account or of another: both come back from the file.
    #[test]
    fn the_writer_named_comes_back_as_written() {
        for id in ["claude", "codex@work"] {
            let (settings, problems) = Settings::parse(&format!("writer = {id}\n"), &Settings::default());
            assert!(problems.is_empty() && settings.writer == id, "{problems:?}");
            assert_eq!(Settings::parse(&settings.to_string(), &Settings::default()).0.writer, id);
        }
        let (settings, problems) = Settings::parse("writer = codex work\n", &Settings::default());
        assert!(problems.len() == 1 && settings.writer.is_empty(), "{problems:?}");
    }

    #[test]
    fn a_chat_is_as_wide_as_the_settings_say() {
        assert_eq!(Settings::default().chat_width, 720.);
        let (settings, problems) = Settings::parse("chat-width = wide\n", &Settings::default());
        assert!(problems.is_empty() && settings.chat_width == 960., "{problems:?}");
        assert!(settings.to_string().contains("\nchat-width = wide\n"));
        assert_eq!(Settings::parse("chat-width = full\n", &settings).0.chat_width, f64::INFINITY);
        let (kept, problems) = Settings::parse("chat-width = huge\n", &settings);
        assert!(problems.len() == 1 && problems[0].1.contains("narrow, medium, wide, full") && kept.chat_width == 960., "{problems:?}");
    }

    /// A file of before names the row of the Issues page, which went: the
    /// others stand or are hidden as it says, and nothing is said of it.
    #[test]
    fn the_next_conversation_opens_after_done_unless_the_file_says_no_and_only_that_is_written() {
        assert!(Settings::default().next_after_done && !Settings::default().to_string().contains("next-after-done"));
        let (settings, told) = Settings::parse("next-after-done = off\n", &Settings::default());
        assert!(!settings.next_after_done && told.is_empty() && settings.to_string().contains("\nnext-after-done = off\n"));
        assert!(Settings::parse("next-after-done = on\n", &settings).0.next_after_done);
        let (kept, told) = Settings::parse("next-after-done = maybe\n", &settings);
        assert!(!kept.next_after_done && told[0].1 == "next-after-done is on or off, not \"maybe\"", "{told:?}");
    }

    #[test]
    fn agents_draw_pages_unless_the_file_says_no_and_only_that_is_written() {
        assert!(Settings::default().chat_pages && !Settings::default().to_string().contains("chat-pages"));
        let (settings, told) = Settings::parse("chat-pages = off\n", &Settings::default());
        assert!(!settings.chat_pages && told.is_empty() && settings.to_string().contains("\nchat-pages = off\n"));
        assert!(Settings::parse("chat-pages = on\n", &settings).0.chat_pages);
        let (kept, told) = Settings::parse("chat-pages = never\n", &settings);
        assert!(!kept.chat_pages && told[0].1 == "chat-pages is on or off, not \"never\"", "{told:?}");
    }

    #[test]
    fn a_picture_of_a_window_is_off_until_it_is_turned_on() {
        let default = Settings::default();
        assert!(!default.window_picture && !default.window_words && !default.to_string().contains("window-picture"));
        let (settings, told) = Settings::parse("window-picture = on\nwindow-picture-words = on\n", &default);
        assert!(settings.window_picture && settings.window_words && told.is_empty(), "{told:?}");
        assert!(settings.to_string().contains("\nwindow-picture = on\nwindow-picture-words = on\n"));
        assert!(!Settings::parse("window-picture = off\n", &settings).0.window_picture);
        let (kept, told) = Settings::parse("window-picture = yes\nwindow-picture-words = 1\n", &settings);
        assert!(kept.window_picture && kept.window_words);
        assert_eq!(told.iter().map(|(_, why)| why.as_str()).collect::<Vec<_>>(), ["window-picture is on or off, not \"yes\"", "window-picture-words is on or off, not \"1\""]);
    }

    #[test]
    fn how_names_are_written_is_one_line_of_ones_own_words() {
        assert!(Settings::default().chat_names.is_empty() && !Settings::default().to_string().contains("chat-names"));
        let (settings, told) = Settings::parse("chat-names = At most five words, in Turkish\n", &Settings::default());
        assert!(told.is_empty() && settings.to_string().contains("\nchat-names = At most five words, in Turkish\n"), "{told:?}");
        assert_eq!(Settings::parse(&settings.to_string(), &Settings::default()).0, settings);
        let (kept, told) = Settings::parse(&format!("chat-names = {}\n", "a".repeat(2001)), &settings);
        assert!(kept.chat_names == settings.chat_names && told[0].1 == "chat-names is one line of up to 2000 bytes", "{told:?}");
        assert!(Settings::parse("chat-names =\n", &settings).0.chat_names.is_empty());
    }

    #[test]
    fn the_rows_a_file_of_before_names_stand_and_the_one_that_went_is_passed_over() {
        for (value, rows) in [("pull-requests issues tasks", [true, true]), ("pull-requests issues", [true, false]), ("issues tasks", [false, true]), ("issues", [false, false]), ("none", [false, false]), ("tasks", [false, true])] {
            let (settings, told) = Settings::parse(&format!("sidebar-rows = {value}\n"), &Settings::default());
            assert_eq!((settings.sidebar_rows, told), (rows, vec![]), "{value}");
            assert_eq!(settings.to_string().contains("sidebar-rows"), rows != [true, true], "{value}");
            assert!(!settings.to_string().contains("issues"), "{value}");
        }
        let (settings, told) = Settings::parse("sidebar-rows = tasks bots\n", &Settings::default());
        assert!(settings.sidebar_rows == [true, true] && told.len() == 1 && told[0].1.contains("pull-requests, tasks"), "{told:?}");
    }

    #[test]
    fn a_chats_words_are_as_large_as_the_settings_say() {
        assert_eq!(Settings::default().chat_text_size, 14);
        let (settings, problems) = Settings::parse("chat-text-size = 18\n", &Settings::default());
        assert!(problems.is_empty() && settings.chat_text_size == 18, "{problems:?}");
        assert!(settings.to_string().contains("\nchat-text-size = 18\n"));
        for size in ["10", "21", "14.5", "large"] {
            let (kept, problems) = Settings::parse(&format!("chat-text-size = {size}\n"), &settings);
            assert!(problems.len() == 1 && problems[0].1 == format!("chat-text-size is a whole number of points from 11 to 20, not {size:?}") && kept.chat_text_size == 18, "{problems:?}");
        }
    }

    #[test]
    fn a_deletion_nobody_can_check_is_asked_about_until_it_is_to_be_refused() {
        assert!(!Settings::default().refuses_unchecked && Settings::default().to_string().contains("\nunchecked-deletions = ask\n"));
        let (settings, problems) = Settings::parse("unchecked-deletions = refuse\n", &Settings::default());
        assert!(problems.is_empty() && settings.refuses_unchecked && settings.to_string().contains("\nunchecked-deletions = refuse\n"), "{problems:?}");
        // That it deletes unasked is no word of this setting.
        let (kept, problems) = Settings::parse("unchecked-deletions = allow\n", &settings);
        assert!(problems.len() == 1 && problems[0].1 == "unchecked-deletions is ask or refuse, not \"allow\"" && kept.refuses_unchecked, "{problems:?}");
    }

    #[test]
    fn return_sends_until_it_is_set_to_need_command_held() {
        assert_eq!(Settings::default().send_with, SendWith::Return);
        assert!(Settings::default().to_string().contains("\nsend-with = return\n"));
        let own = if cfg!(target_os = "linux") { "control-return" } else { "command-return" };
        // A file of the other kind of computer says the same.
        for name in ["command-return", "control-return"] {
            let (settings, problems) = Settings::parse(&format!("send-with = {name}\n"), &Settings::default());
            assert!(problems.is_empty() && settings.send_with == SendWith::Held, "{problems:?}");
            assert!(settings.to_string().contains(&format!("\nsend-with = {own}\n")));
            let (kept, problems) = Settings::parse("send-with = space\n", &settings);
            assert!(problems.len() == 1 && problems[0].1 == format!("send-with is return, {own} or return-for-one-line, not \"space\"") && kept.send_with == SendWith::Held, "{problems:?}");
            assert_eq!(Settings::parse("send-with = return\n", &settings).0.send_with, SendWith::Return);
        }
        // Or while one line is written alone.
        let (settings, problems) = Settings::parse("send-with = return-for-one-line\n", &Settings::default());
        assert!(problems.is_empty() && settings.send_with == SendWith::OneLine && settings.to_string().contains("\nsend-with = return-for-one-line\n"), "{problems:?}");
    }

    #[test]
    fn who_sends_goes_to_the_end_until_it_is_set_to_something_else() {
        assert!(Settings::default().after_sending == AfterSending::End && !Settings::default().to_string().contains("after-sending"));
        for after in [AfterSending::Stay, AfterSending::Top] {
            let line = format!("after-sending = {}\n", after.word());
            let (settings, problems) = Settings::parse(&line, &Settings::default());
            assert!(problems.is_empty() && settings.after_sending == after && settings.to_string().contains(&format!("\n{line}")), "{problems:?}");
            let (settings, problems) = Settings::parse("after-sending = middle\n", &settings);
            assert!(problems.len() == 1 && problems[0].1 == "after-sending is end, stay or top, not \"middle\"" && settings.after_sending == after, "{problems:?}");
            assert_eq!(Settings::parse("after-sending = end\n", &settings).0.after_sending, AfterSending::End);
        }
    }

    #[test]
    fn return_adds_to_a_working_agents_turn_until_it_is_set_to_wait() {
        assert!(!Settings::default().return_waits);
        let (settings, problems) = Settings::parse("return-while-working = waits\n", &Settings::default());
        assert!(problems.is_empty() && settings.return_waits, "{problems:?}");
        assert!(settings.to_string().contains("\nreturn-while-working = waits\n"));
        let (settings, problems) = Settings::parse("return-while-working = later\n", &settings);
        assert!(problems.len() == 1 && problems[0].1 == "return-while-working is adds or waits, not \"later\"" && settings.return_waits, "{problems:?}");
        assert!(!Settings::parse("return-while-working = adds\n", &settings).0.return_waits);
    }

    #[test]
    fn a_command_is_a_program_and_its_arguments_and_a_folder_one_there_is() {
        let home = std::env::var("HOME").unwrap();
        let (settings, problems) = Settings::parse("command = tmux new -A -s main\nfolder = /\n", &Settings::default());
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!((settings.command.as_str(), settings.folder.as_str()), ("tmux new -A -s main", "/"));
        assert_eq!(settings.command_words(), ["tmux", "new", "-A", "-s", "main"]);
        assert_eq!(settings.start_folder(), Some(PathBuf::from("/")));
        assert_eq!(Settings::default().start_folder(), Some(PathBuf::from(&home)));
        assert!(Settings::default().command_words().is_empty());
        assert_eq!(folder_path("~/code"), Some(PathBuf::from(&home).join("code")));
        // A program named by its path is one there to run.
        let (settings, problems) = Settings::parse("command = /bin/zsh -l", &Settings::default());
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(settings.command_words(), ["/bin/zsh", "-l"]);
        let lines = [
            ("command = a\u{7}b", "control"),
            ("command = sh -c 'echo", "not closed"),
            ("command = ''", "no program"),
            ("command = /nowhere/at/all", "/nowhere/at/all is not executable"),
            ("command = /etc/hosts", "/etc/hosts is not executable"),
            ("command = /bin", "/bin is not executable"),
            ("folder = code", "full path"),
            ("folder = ~code", "full path"),
            ("folder = /nowhere/at/all", "no folder"),
        ];
        // Each problem leaves its setting as it was, and the rest as by
        // default.
        let now = Settings { command: "fish".into(), folder: "/".into(), ..Settings::default() };
        for (line, problem) in lines {
            let (settings, problems) = Settings::parse(line, &now);
            assert!(problems.len() == 1 && problems[0].1.contains(problem), "{line}: {problems:?}");
            let kept = match line.starts_with("command") {
                true => Settings { command: now.command.clone(), ..Settings::default() },
                false => Settings { folder: now.folder.clone(), ..Settings::default() },
            };
            assert_eq!(settings, kept, "{line}");
        }
        // `#` begins a comment, in a command too.
        assert_eq!(Settings::parse("command = echo a#b", &now).0.command, "echo a");
    }

    #[test]
    fn what_is_typed_in_a_field_is_what_the_file_would_say_or_why_not() {
        let home = std::env::var("HOME").unwrap();
        assert!(Path::new(&home).is_dir(), "the tests' home is a folder");
        // The spaces at its ends are left out; an empty command is the
        // login shell, an empty folder the home folder.
        assert_eq!(typed("command", "  /bin/zsh -l "), Ok("/bin/zsh -l".into()));
        assert_eq!(typed("command", "tmux new -A -s main"), Ok("tmux new -A -s main".into()));
        assert_eq!(typed("command", "  "), Ok(String::new()));
        assert_eq!(typed("folder", " / "), Ok("/".into()));
        assert_eq!(typed("folder", ""), Ok("~".into()));
        assert_eq!(typed("folder", "  "), Ok("~".into()));
        // What the file would tell of its line is told of what was typed.
        let refused = [
            ("command", "sh -c 'echo", "not closed"),
            ("command", "''", "no program"),
            ("command", "/nowhere/at/all -l", "/nowhere/at/all is not executable"),
            ("folder", "code", "full path"),
            ("folder", "/nowhere/at/all", "no folder at /nowhere/at/all"),
            // The file would read no further than the #.
            ("command", "sh -c 'echo #1'", "a # begins a comment"),
            ("folder", "/tmp/c#", "a # begins a comment"),
        ];
        for (name, text, problem) in refused {
            let told = typed(name, text).unwrap_err();
            assert!(told.contains(problem), "{name} {text:?}: {told}");
        }
        // And each that is taken, the file reads back as it was typed.
        for (name, text) in [("command", "sh -c \"exit 0\" a=b"), ("command", ""), ("folder", "~"), ("folder", "/")] {
            let value = typed(name, text).unwrap();
            let line = format!("{name} = {value}");
            let (settings, problems) = Settings::parse(line.trim_end(), &Settings::default());
            assert!(problems.is_empty(), "{line}: {problems:?}");
            assert_eq!(if name == "command" { &settings.command } else { &settings.folder }, &value);
        }
    }

    #[test]
    fn a_setting_written_with_no_value_ends_at_its_equals_sign_and_keeps_its_comment() {
        crate::alone::alone(|dir| {
            let path = dir.join("settings");
            std::fs::write(&path, "sounds = off\ncommand = fish   # mine\n").unwrap();
            assert_eq!(write_setting(&path, "command", "").unwrap(), "sounds = off\ncommand =   # mine\n");
            assert_eq!(write_setting(&path, "folder", "").unwrap(), "sounds = off\ncommand =   # mine\nfolder =\n");
            assert_eq!(write_setting(&path, "command", "tmux new").unwrap(), "sounds = off\ncommand = tmux new   # mine\nfolder =\n");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "sounds = off\ncommand = tmux new   # mine\nfolder =\n");
        });
    }

    /// One's own words are a list: a line of the file for each, as many as
    /// one wrote in the field, and several in one line as files had them.
    #[test]
    fn a_list_has_a_line_of_the_file_for_each_and_the_lines_that_stay_keep_their_comments() {
        let (settings, problems) = Settings::parse("voice-words = Moonship, GitHub\nvoice-words = Işık = ışık\nvoice-words = = nothing\nvoice-words = hava-durumu = hava durumu\n", &Settings::default());
        assert_eq!(problems.iter().map(|(line, _)| *line).collect::<Vec<_>>(), [3], "a line not understood leaves the others: {problems:?}");
        assert_eq!(settings.voice.words, "Moonship, GitHub\nIşık = ışık\nhava-durumu = hava durumu");
        assert_eq!(Settings::parse(&settings.to_string(), &Settings::default()), (settings, Vec::new()), "and it is written as it is read");

        crate::alone::alone(|dir| {
            let path = dir.join("settings");
            std::fs::write(&path, "voice = on\nvoice-words = Moonship, GitHub  # ours\nsounds = off\n  voice-words = Işık = ışık   # a name\n").unwrap();
            let value = typed("voice-words", "Moonship = mun şip, moon ship\n\n  Işık = ışık \nGitHub\n").unwrap();
            assert_eq!(value, "Moonship = mun şip, moon ship\nIşık = ışık\nGitHub");
            assert_eq!(write_setting(&path, "voice-words", &value).unwrap(), "voice = on\nvoice-words = Moonship = mun şip, moon ship  # ours\n  voice-words = Işık = ışık   # a name\nvoice-words = GitHub\nsounds = off\n");
            assert_eq!(write_setting(&path, "voice-words", "GitHub\nIşık = ışık").unwrap(), "voice = on\nvoice-words = GitHub\n  voice-words = Işık = ışık   # a name\nsounds = off\n");
            assert_eq!(write_setting(&path, "voice-words", "").unwrap(), "voice = on\nvoice-words =\nsounds = off\n");
            assert_eq!(write_setting(&path, "voice-words", "Moonship").unwrap(), "voice = on\nvoice-words = Moonship\nsounds = off\n");
        });

        // What the file would not take is told of what was written.
        for (text, problem) in [("C# = see sharp", "a # begins a comment"), ("Moonship\n= mun şip", "voice-words "), (&(0..101).map(|n| format!("word{n}")).collect::<Vec<_>>().join("\n"), "room for 100 words")] {
            let told = typed("voice-words", text).unwrap_err();
            assert!(told.contains(problem), "{told}");
        }
    }

    #[test]
    fn a_settings_file_that_cannot_be_written_tells_what_could_not_be_done_and_why() {
        crate::alone::alone(|dir| {
            use std::os::unix::fs::PermissionsExt;
            let folder = dir.join("config");
            std::fs::create_dir_all(&folder).unwrap();
            let folder = std::fs::canonicalize(&folder).unwrap();
            let path = folder.join("settings");
            std::fs::write(&path, "sounds = off\n").unwrap();
            // Its folder takes no new file, and the file is replaced whole by
            // one made beside it: nothing is written, and nothing left behind.
            std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();
            let problem = write_setting(&path, "command", "cat");
            let made = make(&folder.join("other"), &Settings::default());
            let under = write_setting(&folder.join("under").join("settings"), "command", "cat");
            std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
            let unwritten = |file: &Path| format!("Cannot write {}: Permission denied. Nothing was changed.", crate::projects::tools::tilde(file));
            assert_eq!(problem.unwrap_err(), unwritten(&path));
            assert_eq!(made.unwrap_err(), unwritten(&folder.join("other")));
            // Nor is a folder made for a file that had none.
            assert_eq!(under.unwrap_err(), unwritten(&folder.join("under/settings")));
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "sounds = off\n");
            assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1, "a new file was left beside it");
            // What is in the file's place and cannot be read is told too.
            let problem = write_setting(&folder, "command", "cat").unwrap_err();
            assert!(problem.starts_with("Cannot read ") && problem.ends_with(". Nothing was changed."), "{problem}");
        });
    }

    #[test]
    fn a_commands_words_are_split_as_a_shell_splits_them_and_no_further() {
        let home = std::env::var("HOME").unwrap();
        let owned = |words: &[&str]| Some(words.iter().map(|word| (*word).to_owned()).collect::<Vec<String>>());
        assert_eq!(words("tmux new -A -s main"), owned(&["tmux", "new", "-A", "-s", "main"]));
        assert_eq!(words(" \ta\t b  "), owned(&["a", "b"]));
        assert_eq!(words(""), owned(&[]));
        assert_eq!(words(r#"sh -c 'echo "$HOME"; ls *' "a \"b\" \$c \` \\ \d" e\ f\'g"#), owned(&["sh", "-c", r#"echo "$HOME"; ls *"#, r#"a "b" $c ` \ \d"#, "e f'g"]));
        assert_eq!(words("'' x ''y"), owned(&["", "x", "y"]));
        assert_eq!(words("~ ~/bin a~ '~' \\~ ~user ''~"), owned(&[&home, &format!("{home}/bin"), "a~", "~", "~", "~user", "~"]));
        for open in ["'a", "\"a", "a\\", "\"a\\\"", "\"a\\"] {
            assert_eq!(words(open), None, "{open}");
        }
    }
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    #[test]
    fn the_app_is_woken_only_when_the_settings_file_itself_changes() {
        let dir = std::env::temp_dir().join(format!("ms-settings-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config").join("settings");
        let calls = Arc::new(AtomicUsize::new(0));
        let (count, watched, seen) = (calls.clone(), path.clone(), snapshot(&path));
        std::thread::spawn(move || watch(&watched, seen, move || _ = count.fetch_add(1, Ordering::SeqCst)));
        // How many times it has been woken in all, once it has been `n`
        // times, and then a while longer.
        let woken = |n: usize| {
            comes(|| calls.load(Ordering::SeqCst) >= n);
            std::thread::sleep(Duration::from_millis(300));
            calls.load(Ordering::SeqCst)
        };
        // With no settings file yet, a file written in the folder watched
        // for it wakes nothing.
        std::fs::write(dir.join("restore"), "layout").unwrap();
        assert_eq!(woken(0), 0);
        // The file made wakes it once; a file written beside it, or the
        // same bytes written again, nothing.
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "theme = light\n").unwrap();
        assert_eq!(woken(1), 1);
        std::fs::write(path.with_file_name("other"), "noise").unwrap();
        assert_eq!(woken(1), 1);
        std::fs::write(&path, "theme = light\n").unwrap();
        assert_eq!(woken(1), 1);
        // Changed, or taken away, it wakes it again.
        std::fs::write(&path, "theme = oled\n").unwrap();
        assert_eq!(woken(2), 2);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(woken(3), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_settings_file_made_in_a_folder_that_is_never_still_is_seen() {
        let dir = std::env::temp_dir().join(format!("ms-settings-busy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config").join("settings");
        let calls = Arc::new(AtomicUsize::new(0));
        let (count, watched, seen) = (calls.clone(), path.clone(), snapshot(&path));
        std::thread::spawn(move || watch(&watched, seen, move || _ = count.fetch_add(1, Ordering::SeqCst)));
        // The folder watched while there is no settings file, a home folder
        // perhaps, has a file made and taken away in it every 10 ms.
        let busy = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let (going, noise) = (busy.clone(), dir.join("noise"));
        let churn = std::thread::spawn(move || {
            while going.load(Ordering::SeqCst) {
                std::fs::write(&noise, "x").unwrap();
                std::fs::remove_file(&noise).unwrap();
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "theme = light\n").unwrap();
        comes(|| calls.load(Ordering::SeqCst) > 0);
        busy.store(false, Ordering::SeqCst);
        churn.join().unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1, "the settings file was never seen");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_take_imported_themes_and_list_them_in_problems() {
        let dir = std::env::temp_dir().join(format!("ms-settings-themes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Zeta"), "background = #102030\n").unwrap();
        std::fs::write(dir.join("Alpha Light"), "background = #fafafa\n").unwrap();
        std::fs::write(dir.join("Broken"), "background = notacolor\n").unwrap();

        let (parsed, problems) = Settings::parse_in("theme = Alpha Light/Zeta\n", &Settings::default(), Some(&dir));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(parsed.theme.0.name, "Alpha Light");
        assert_eq!(parsed.theme.0.background, [0xfa, 0xfa, 0xfa]);
        assert_eq!(parsed.theme.1.name, "Zeta");
        assert_eq!(parsed.theme.1.background, [0x10, 0x20, 0x30]);
        assert!(parsed.to_string().starts_with("theme = Alpha Light/Zeta\n"));

        let (single, problems) = Settings::parse_in("theme = Zeta\n", &Settings::default(), Some(&dir));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(single.theme.0.name, "Zeta");
        assert_eq!(single.theme.1.name, "Zeta");
        assert!(single.to_string().starts_with("theme = Zeta\n"));

        let (_, problems) = Settings::parse_in("theme = Missing\n", &Settings::default(), Some(&dir));
        assert_eq!(problems.len(), 1);
        assert_eq!(
            problems[0].1,
            "theme is light, dark, slate, oled, Alpha Light, Zeta, or two for the system's light and dark appearances, such as light/oled; not \"Missing\""
        );

        let (_, problems) = Settings::parse_in("theme = Broken\n", &Settings::default(), Some(&dir));
        assert_eq!(problems.len(), 1);
        assert!(!problems[0].1.contains("Broken\","), "broken file should not be listed as an available theme: {}", problems[0].1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_app_is_woken_when_a_file_in_the_themes_folder_changes() {
        let dir = std::env::temp_dir().join(format!("ms-settings-themes-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config").join("settings");
        let themes = dir.join("config").join("themes");
        let calls = Arc::new(AtomicUsize::new(0));
        let (count, watched, seen) = (calls.clone(), path.clone(), snapshot(&path));
        std::thread::spawn(move || watch(&watched, seen, move || _ = count.fetch_add(1, Ordering::SeqCst)));
        let woken = |n: usize| {
            comes(|| calls.load(Ordering::SeqCst) >= n);
            std::thread::sleep(Duration::from_millis(300));
            calls.load(Ordering::SeqCst)
        };
        // Watching must not create the settings or themes folders: looked
        // at once it has had the time to begin.
        std::thread::sleep(Duration::from_millis(300));
        assert!(!themes.exists());
        // Making an empty themes folder wakes nothing yet, but begins watching it.
        std::fs::create_dir_all(&themes).unwrap();
        assert_eq!(woken(0), 0);
        // Adding a theme file wakes once.
        let file = themes.join("Mocha");
        std::fs::write(&file, "background = #1e1e2e\n").unwrap();
        assert_eq!(woken(1), 1);
        // A dotfile or rewriting the same bytes wakes nothing.
        let dot = themes.join(".theme.tmp");
        std::fs::write(&dot, "background = #000000\n").unwrap();
        std::fs::remove_file(&dot).unwrap();
        std::fs::write(&file, "background = #1e1e2e\n").unwrap();
        assert_eq!(woken(1), 1);
        // Editing in place wakes again.
        std::fs::write(&file, "background = #202030\n").unwrap();
        assert_eq!(woken(2), 2);
        // Replacing by rename wakes again.
        let staged = themes.join(".theme.new");
        std::fs::write(&staged, "background = #303040\n").unwrap();
        std::fs::rename(&staged, &file).unwrap();
        assert_eq!(woken(3), 3);
        // Removing the file wakes again.
        std::fs::remove_file(&file).unwrap();
        assert_eq!(woken(4), 4);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_app_is_woken_for_what_was_saved_after_it_read_and_before_it_watched() {
        let dir = std::env::temp_dir().join(format!("ms-settings-early-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("config").join("settings");
        let theme = dir.join("config").join("themes").join("Mocha");
        std::fs::create_dir_all(theme.parent().unwrap()).unwrap();
        std::fs::write(&path, "theme = Mocha\n").unwrap();
        std::fs::write(&theme, "background = #1e1e2e\n").unwrap();
        // How many times a watcher that begins from `seen` wakes the App
        // while nothing more is saved: once it has, or a while has gone by
        // for one that is to wake nobody, and then a while longer.
        let woken = |seen: Snapshot, wakes: bool| {
            let calls = Arc::new(AtomicUsize::new(0));
            let (count, watched) = (calls.clone(), path.clone());
            std::thread::spawn(move || watch(&watched, seen, move || _ = count.fetch_add(1, Ordering::SeqCst)));
            comes(|| !wakes || calls.load(Ordering::SeqCst) > 0);
            std::thread::sleep(Duration::from_millis(300));
            calls.load(Ordering::SeqCst)
        };
        // As they were read: nobody is woken.
        assert_eq!(woken(snapshot(&path), false), 0);
        // The settings saved since, a theme of theirs, or the file taken
        // away: woken once for each, though nothing is saved after.
        let seen = snapshot(&path);
        std::fs::write(&path, "theme = oled\n").unwrap();
        assert_eq!(woken(seen, true), 1);
        let seen = snapshot(&path);
        std::fs::write(&theme, "background = #202030\n").unwrap();
        assert_eq!(woken(seen, true), 1);
        let seen = snapshot(&path);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(woken(seen, true), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod kept;

#[cfg(test)]
mod watched;

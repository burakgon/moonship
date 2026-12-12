//! The card that asks before Moonship changes what an agent reads. Once,
//! unasked, whether to add its hook to Claude Code's settings: showing the
//! file it would change and the command it would add there, as `moonship
//! hooks install` writes them. And when the user asks for it from the
//! menu, whether to set up the agents on this computer: showing the files
//! `moonship skill setup` would change, then telling what it did.

use std::borrow::Cow;

use super::card;
use super::glyphs::{Glyphs, Style};
use super::renderer::{Align, Mark};
use super::sidebar::Rect;
use super::theme::Theme;

/// Sizes, in points.
mod size {
    pub const WIDTH: f64 = 440.0;
    pub const PAD: f64 = 20.0;
    /// The title's band, and its baseline.
    pub const TITLE: f64 = 44.0;
    pub const TITLE_BASE: f64 = 28.0;
    /// A line of text, and its baseline; and the gap between what is said
    /// and what is said next.
    pub const LINE: f64 = 20.0;
    pub const LINE_BASE: f64 = 14.0;
    pub const BETWEEN: f64 = 6.0;
    /// The box that shows the files and the command: the gap around it,
    /// the room inside it, its corners, and its lines and their baseline.
    pub const BOX_GAP: f64 = 10.0;
    pub const BOX_PAD: f64 = 8.0;
    pub const BOX_RADIUS: f64 = 6.0;
    pub const CODE: f64 = 18.0;
    pub const CODE_BASE: f64 = 13.0;
    /// The buttons: the gap above them, their size, corners and text's
    /// baseline, and the gap between them.
    pub const BUTTONS_GAP: f64 = 16.0;
    pub const BUTTON: (f64, f64) = (96.0, 28.0);
    pub const BUTTON_RADIUS: f64 = 7.0;
    pub const BUTTON_BASE: f64 = 18.5;
    pub const BUTTON_GAP: f64 = 10.0;
}

/// What a button on the card does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookControl {
    /// Does what the card asks about.
    Add,
    Decline,
    /// Puts the card away once it told what was done, or why it was not.
    Done,
}

/// What the card says before the box of each, a line end where a line is
/// to end; and under it.
const HOOK: &str = "Moonship can add a hook to Claude Code's settings, so that\neach claude tells it how to resume its conversation:";
const HOOK_UNDO: &str = "To take it away later: moonship hooks remove";
const HOOK_FAILED: &str = "Claude Code's settings are left as they were:";
/// Of the agents, by what would change: the skill and hooks, the skill
/// alone, as for agents that run no hook, or hooks alone.
const BOTH: &str =
    "Moonship can give the agents on this computer its skill, and a hook\nthat tells each conversation it runs in a Moonship Terminal:";
const SKILL: &str =
    "Moonship can give the agents on this computer its skill, so that\nthey know how to use it from the Terminals they run in:";
const HOOKS: &str = "Moonship can give the agents on this computer a hook that tells\neach conversation it runs in a Moonship Terminal:";
/// With no agent found: the skill alone, for one that comes.
const NO_AGENT: &str =
    "No agent was found on this computer. Moonship can leave its skill\nwhere Codex, OpenCode and Pi read skills, for one that comes:";
/// Under the box, of one file or of more.
const UNDO_IT: &str = "To take it away later: moonship skill remove";
const UNDO_THEM: &str = "To take them away later: moonship skill remove";
/// What it says with nothing to set up, and nothing in the way: of the
/// skill and hooks, of the skill alone, and with no agent found.
const BOTH_THERE: &str = "Moonship's skill and hooks are where your agents read them.";
const SKILL_THERE: &str = "Moonship's skill is where your agents read it.";
const NO_AGENT_THERE: &str =
    "No agent was found on this computer. Moonship's skill is where\nCodex, OpenCode and Pi read skills, for one that comes.";

/// What the card asks, or tells.
enum Says {
    /// Whether to add Claude Code's hook: its settings file and the
    /// command, as the card shows them; and why the hook could not be
    /// added, once the user asked and it could not be.
    Hook { file: String, command: &'static str, failed: Option<String> },
    /// Whether to set up the agents: the files that would change, each a
    /// hook's or the skill's, and whether any agent was found.
    Agents { files: Vec<(bool, String)>, found: bool },
    /// What setting up the agents did: why what could not be done could
    /// not be, then what the user is to know of the rest; whether any
    /// agent was found, and whether any of them has a hook.
    SetUp { failed: Vec<String>, notes: Vec<String>, found: bool, hooks: bool },
}

/// What the card shows, from its top.
struct Content<'a> {
    title: &'static str,
    /// What is said first, each with a gap before the next, and whether it
    /// tells of something that went wrong.
    before: Vec<(Cow<'a, str>, bool)>,
    /// The box's lines, and whether each is the file a command is for.
    code: Vec<(Cow<'a, str>, bool)>,
    /// The note under them, and whether it tells of something that went
    /// wrong.
    after: Option<(Cow<'a, str>, bool)>,
    /// The buttons, from the right.
    buttons: Vec<(HookControl, &'static str)>,
}

/// How a line of the card is colored.
#[derive(Clone, Copy)]
enum Tone {
    Plain,
    Quiet,
    Wrong,
}

/// A piece of the card, laid out: a line of text from its left edge and
/// baseline, or the box behind the lines after it. From the card's corner.
enum Laid {
    Line {
        text: String,
        style: Style,
        tone: Tone,
        x: i32,
        base: i32,
        width: i32,
        /// What the line is of, in a word, if it starts it: what the card
        /// says or what went wrong, a file, or the note.
        starts: Option<&'static str>,
    },
    Box(Rect),
}

/// The card, asking or telling.
pub struct HookCard {
    says: Says,
    scale: f64,
    card: Rect,
    title: &'static str,
    laid: Vec<Laid>,
    controls: Vec<(HookControl, &'static str, Rect)>,
}

impl HookCard {
    /// The card that asks whether to add Claude Code's hook: `command`, to
    /// its settings `file`.
    pub fn new(file: String, command: &'static str) -> HookCard {
        HookCard::saying(Says::Hook { file, command, failed: None })
    }

    /// The card that asks whether to set up the agents: the files that
    /// would change, each a hook's or the skill's; `found` unless no agent
    /// was.
    pub fn agents(files: Vec<(bool, String)>, found: bool) -> HookCard {
        HookCard::saying(Says::Agents { files, found })
    }

    /// The card that tells what setting up the agents did: why what could
    /// not be done could not be, and what the user is to know of the rest;
    /// `found` unless no agent was, `hooks` if any of them has a hook.
    pub fn set_up(failed: Vec<String>, notes: Vec<String>, found: bool, hooks: bool) -> HookCard {
        HookCard::saying(Says::SetUp { failed, notes, found, hooks })
    }

    fn saying(says: Says) -> HookCard {
        HookCard { says, scale: 1.0, card: Rect::default(), title: "", laid: Vec::new(), controls: Vec::new() }
    }

    /// Tells why Claude Code's hook could not be added, in place of asking.
    pub fn fail(&mut self, why: String) {
        if let Says::Hook { failed, .. } = &mut self.says {
            *failed = Some(why);
        }
    }

    /// Whether the card asks about Claude Code's hook, and was not told to
    /// add it.
    pub fn unanswered(&self) -> bool {
        matches!(self.says, Says::Hook { failed: None, .. })
    }

    /// Whether the card is about setting up the agents, not Claude Code's
    /// hook alone.
    pub fn of_agents(&self) -> bool {
        !matches!(self.says, Says::Hook { .. })
    }

    /// The button return presses: the card's first, but not that of the
    /// card that asks about Claude Code's hook, which comes unasked.
    pub fn on_return(&self) -> Option<HookControl> {
        match self.says {
            Says::Hook { failed: None, .. } => None,
            Says::Agents { .. } => Some(HookControl::Add),
            Says::Hook { .. } | Says::SetUp { .. } => Some(HookControl::Done),
        }
    }

    fn content(&self) -> Content<'_> {
        match &self.says {
            Says::Hook { file, command, failed: None } => {
                // The command, broken before its redirections.
                let command = match command.find(" 2>") {
                    Some(at) => vec![&command[..at], &command[at + 1..]],
                    None => vec![*command],
                };
                Content {
                    title: "Bring Claude back after a restart?",
                    before: vec![(HOOK.into(), false)],
                    code: std::iter::once((file.as_str().into(), true)).chain(command.into_iter().map(|line| (line.into(), false))).collect(),
                    after: Some((HOOK_UNDO.into(), false)),
                    buttons: vec![(HookControl::Add, "Add"), (HookControl::Decline, "Don't Add")],
                }
            }
            Says::Hook { file, failed: Some(why), .. } => Content {
                title: "The hook was not added",
                before: vec![(HOOK_FAILED.into(), false)],
                code: vec![(file.as_str().into(), true)],
                after: Some((capitalized(why).into(), true)),
                buttons: vec![(HookControl::Done, "OK")],
            },
            Says::Agents { files, found } => {
                let (hooks, skill) = (files.iter().any(|(hook, _)| *hook), files.iter().any(|(hook, _)| !*hook));
                let asks = match (found, hooks, skill) {
                    (false, ..) => NO_AGENT,
                    (true, true, true) => BOTH,
                    (true, true, false) => HOOKS,
                    (true, false, _) => SKILL,
                };
                Content {
                    title: "Teach your agents to use Moonship?",
                    before: vec![(asks.into(), false)],
                    code: files.iter().map(|(hook, file)| (format!("{}  {file}", if *hook { "hook " } else { "skill" }).into(), false)).collect(),
                    after: Some((if files.len() == 1 { UNDO_IT } else { UNDO_THEM }.into(), false)),
                    buttons: vec![(HookControl::Add, "Set Up"), (HookControl::Decline, "Cancel")],
                }
            }
            Says::SetUp { failed, notes, found, hooks } => {
                let wrong = failed.iter().map(|why| (capitalized(why).into(), true));
                let mut before: Vec<(Cow<'_, str>, bool)> = wrong.chain(notes.iter().map(|note| (note.as_str().into(), false))).collect();
                // Nothing to tell: all of it was there.
                let there = before.is_empty();
                let (stands, undo) = match (found, hooks) {
                    (false, _) => (NO_AGENT_THERE, UNDO_IT),
                    (true, true) => (BOTH_THERE, UNDO_THEM),
                    (true, false) => (SKILL_THERE, UNDO_IT),
                };
                if there {
                    before.push((stands.into(), false));
                }
                let title = match (failed.is_empty(), found) {
                    (false, _) => "Not everything is set up",
                    (true, true) => "Your agents are set up",
                    (true, false) => "Moonship's skill is set up",
                };
                Content {
                    title,
                    before,
                    code: Vec::new(),
                    after: there.then(|| (undo.into(), false)),
                    buttons: vec![(HookControl::Done, "OK")],
                }
            }
        }
    }

    /// Lays the card out in the middle of a window `size` pixels, `scale`
    /// to a point: what it says in lines no wider than the card.
    pub fn lay_out(&mut self, size: (usize, usize), scale: f64, glyphs: &mut Glyphs) {
        let px = |points: f64| (points * scale).round() as i32;
        self.scale = scale;
        let (width, height) = (size.0 as i32, size.1 as i32);
        let card_width = px(size::WIDTH).min(width - 2 * px(size::PAD)).max(0);
        let (left, room) = (px(size::PAD), card_width - 2 * px(size::PAD));
        let content = self.content();
        let tone = |wrong: bool| if wrong { Tone::Wrong } else { Tone::Quiet };
        let mut laid = Vec::new();
        let mut y = px(size::TITLE);
        // What is said, or the note, in the lines it takes.
        let mut say = |text: &str, style: Style, wrong: bool, of: &'static str, y: &mut i32, laid: &mut Vec<Laid>| {
            for (i, text) in wrapped(text, style, f64::from(room) / scale, glyphs).into_iter().enumerate() {
                let starts = (i == 0).then_some(if wrong { "failed" } else { of });
                laid.push(Laid::Line { text, style, tone: tone(wrong), x: left, base: *y + px(size::LINE_BASE), width: room, starts });
                *y += px(size::LINE);
            }
        };
        for (i, (text, wrong)) in content.before.iter().enumerate() {
            if i > 0 {
                y += px(size::BETWEEN);
            }
            say(text, Style::Entry, *wrong, "says", &mut y, &mut laid);
        }
        if content.code.is_empty() {
            if content.after.is_some() {
                y += px(size::BETWEEN);
            }
        } else {
            y += px(size::BOX_GAP);
            let shape = Rect { x: left, y, width: room, height: 2 * px(size::BOX_PAD) + px(size::CODE) * content.code.len() as i32 };
            laid.push(Laid::Box(shape));
            for (i, (text, file)) in content.code.iter().enumerate() {
                let base = y + px(size::BOX_PAD) + px(size::CODE) * i as i32 + px(size::CODE_BASE);
                let (tone, x) = (if *file { Tone::Quiet } else { Tone::Plain }, left + px(size::BOX_PAD));
                laid.push(Laid::Line { text: text.to_string(), style: Style::Code, tone, x, base, width: room - 2 * px(size::BOX_PAD), starts: Some("file") });
            }
            y += shape.height + px(size::BOX_GAP);
        }
        if let Some((text, wrong)) = &content.after {
            say(text, Style::Note, *wrong, "note", &mut y, &mut laid);
        }
        y += px(size::BUTTONS_GAP);
        let card_height = y + px(size::BUTTON.1) + px(size::PAD);
        let card = Rect { x: (width - card_width) / 2, y: ((height - card_height) / 2).max(0), width: card_width, height: card_height };
        let (button, gap) = (px(size::BUTTON.0), px(size::BUTTON_GAP));
        let right = card.x + card_width - px(size::PAD);
        let at = |n: i32| Rect { x: right - n * button - (n - 1) * gap, y: card.y + y, width: button, height: px(size::BUTTON.1) };
        let controls = content.buttons.iter().enumerate().map(|(n, &(control, says))| (control, says, at(n as i32 + 1))).collect();
        (self.title, self.laid, self.controls, self.card) = (content.title, laid, controls, card);
    }

    /// The control at a pixel of the window, if there is one.
    pub fn control_at(&self, x: f64, y: f64) -> Option<HookControl> {
        self.controls.iter().find(|(_, _, place)| place.contains(x, y)).map(|&(control, _, _)| control)
    }

    /// Whether a pixel of the window is the card's.
    pub fn inside(&self, x: f64, y: f64) -> bool {
        self.card.contains(x, y)
    }

    /// Where the card is, a line each: the card, then its buttons; as the
    /// hook's, or the agents'.
    pub fn describe(&self) -> String {
        let of = if self.of_agents() { "agents" } else { "hook" };
        let mut text = format!("{of} card {}\n", self.card);
        for (control, _, place) in &self.controls {
            let name = match control {
                HookControl::Add => "add",
                HookControl::Decline => "decline",
                HookControl::Done => "done",
            };
            text += &format!("{of} {name} {place}\n");
        }
        text
    }

    /// What the card tells. Of Claude Code's hook: the file, the command,
    /// and why the hook could not be added, if it could not be. Of the
    /// agents: every line it shows, from its title to its buttons, each
    /// after what it is of, or after a plus where it goes on from the
    /// line before.
    pub fn told(&self) -> String {
        if let Says::Hook { file, command, failed } = &self.says {
            let failed = failed.as_ref().map(|why| format!("\nfailed {why}")).unwrap_or_default();
            return format!("settings {file}\ncommand {command}{failed}");
        }
        let mut told = format!("title {}", self.title);
        for piece in &self.laid {
            if let Laid::Line { text, starts, .. } = piece {
                told += &format!("\n{} {text}", starts.unwrap_or("+"));
            }
        }
        for (_, says, _) in &self.controls {
            told += &format!("\nbutton {says}");
        }
        told
    }

    /// What the card draws.
    pub fn marks<'a>(&'a self, theme: &Theme, marks: &mut Vec<Mark<'a>>) {
        let scale = self.scale;
        let px = |points: f64| (points * scale).round() as i32;
        let chrome = &theme.chrome;
        let [r, g, b] = chrome.status[1];
        let (blue, white) = ([r, g, b, 0xff], [0xff; 3]);
        let label = |text: &'a str, style: Style, x: i32, y: i32, width: i32, align: Align, color| Mark::Label { text: Cow::Borrowed(text), style, x, y, width: width.max(0) as u16, align, color };
        card::frame(self.card, scale, theme, marks);
        let (left, top) = (self.card.x, self.card.y);
        marks.push(label(self.title, Style::Heading, left + px(size::PAD), top + px(size::TITLE_BASE), self.card.width - 2 * px(size::PAD), Align::Start, chrome.label));
        for piece in &self.laid {
            match piece {
                Laid::Box(shape) => marks.push(card::filled(Rect { x: left + shape.x, y: top + shape.y, ..*shape }, size::BOX_RADIUS, scale, chrome.rule)),
                Laid::Line { text, style, tone, x, base, width, .. } => {
                    let color = match tone {
                        Tone::Plain => chrome.label,
                        Tone::Quiet => chrome.secondary,
                        Tone::Wrong => chrome.status[4],
                    };
                    marks.push(label(text, *style, left + x, top + base, *width, Align::Start, color));
                }
            }
        }
        for &(control, says, place) in &self.controls {
            let (fill, color) = match control {
                HookControl::Add | HookControl::Done => (blue, white),
                HookControl::Decline => (chrome.rule, chrome.label),
            };
            marks.push(card::filled(place, size::BUTTON_RADIUS, scale, fill));
            marks.push(label(says, Style::Entry, place.x, place.y + px(size::BUTTON_BASE), place.width, Align::Center, color));
        }
    }
}

/// Why something could not be done, as the settings screen tells a
/// problem: from a capital.
fn capitalized(why: &str) -> String {
    why.chars().take(1).flat_map(char::to_uppercase).chain(why.chars().skip(1)).collect()
}

/// Text in lines no wider than `room` points: ended where it has a line
/// end, and between words where the next would not fit; then as even as
/// that many lines can be, so that none ends in a word left alone. A word
/// wider than the room has a line of its own.
fn wrapped(text: &str, style: Style, room: f64, glyphs: &mut Glyphs) -> Vec<String> {
    let mut lines = Vec::new();
    for piece in text.split('\n') {
        let count = filled(piece, style, room, glyphs).len();
        // The narrowest room, to a point, that takes no more lines.
        let (mut less, mut enough) = (0.0, room);
        while count > 1 && enough - less > 1.0 {
            let middle = (less + enough) / 2.0;
            if filled(piece, style, middle, glyphs).len() == count { enough = middle } else { less = middle }
        }
        lines.extend(filled(piece, style, enough, glyphs));
    }
    lines
}

/// Words in lines, each with every word that fits in `room` points.
fn filled(words: &str, style: Style, room: f64, glyphs: &mut Glyphs) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in words.split(' ') {
        let longer = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if !line.is_empty() && glyphs.width(&longer, style) > room {
            lines.push(std::mem::replace(&mut line, word.to_owned()));
        } else {
            line = longer;
        }
    }
    lines.push(line);
    lines
}

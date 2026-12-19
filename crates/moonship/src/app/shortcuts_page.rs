//! The Shortcuts page of Settings: every command of the menus, grouped as
//! the menus are, with the keys it has. A row pressed takes the next keys
//! pressed for its command; keys another command has say whose they are
//! and are given over on Return. A change is written to the settings file
//! at once, as lines a person could write, and the menus show it.
use super::{
    card::{self, Paint, tint},
    glyphs::Style,
    icons::Icon,
    menus::Command,
    picker,
    renderer::{Align, Mark},
    search,
    shortcuts::{self, Change, Chord, Keymap, Refused},
    sidebar::Rect,
    text_field::TextField,
    theme::Theme,
};
use desktop::window::{self, Event, Key, KeyKind, MouseKind, Pointer, View, modifiers};
use std::fmt::Write as _;
use std::time::Instant;

/// Sizes, in points.
const TOP: f64 = 50.;
const FIELD: f64 = 32.;
const HEAD: f64 = 30.;
const ROW: f64 = 34.;
const LINE: f64 = 18.;
const FOOT: f64 = 64.;
const TALLEST: f64 = 680.;
const CAP: f64 = 22.;

/// A control of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Close,
    Find,
    /// The line that says which lines of the file were skipped.
    Problem,
    Row(Command),
    /// The Reset beside a changed command's keys.
    Reset(Command),
    /// The button that gives keys another command has to the one recorded.
    TakeOver,
    Ghostty,
    ResetAll,
}

/// What the window is to do after an event.
#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    Stay,
    /// The page goes, and Settings with it.
    Close,
    /// Back to the rows of Settings, where it was opened from.
    Back,
    Change(Change),
    /// Ghostty's keys are to be used, or no longer.
    Ghostty,
    /// The settings file, in the editor the system has for it.
    File,
}

/// What is said under the row whose keys are being recorded.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Said {
    Why(String),
    /// The keys pressed are another command's.
    Taken(Chord, Command),
}

#[derive(Clone, Debug)]
struct Recording {
    command: Command,
    /// The modifiers held while no key is yet.
    held: usize,
    said: Option<Said>,
}

/// A line of the list: a menu's name, or one of its commands, by its place
/// in `shortcuts::table()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    Head(&'static str),
    Row(usize),
}

struct Laid {
    line: Line,
    rect: Rect,
    /// The row itself, without what is said under it.
    row: Rect,
    reset: Option<Rect>,
    take_over: Option<Rect>,
}

struct Form {
    card: Rect,
    title: Rect,
    close: Rect,
    find: Rect,
    problem: Option<Rect>,
    view: Rect,
    lines: Vec<Laid>,
    ghostty: Rect,
    ghostty_words: Rect,
    reset_all: Rect,
    scrolled: i32,
    most: i32,
}

pub struct ShortcutsPage {
    find: TextField,
    /// The row with the keyboard, by its command.
    at: Option<Command>,
    /// How far the rows are scrolled, in points.
    top: f64,
    hover: Option<Part>,
    held: Option<Part>,
    recording: Option<Recording>,
    /// The command changed last, for Saved beside it, and when.
    saved: Option<(Command, Instant)>,
    /// Reset All was pressed once: it asks to be pressed again.
    sure: bool,
    /// Opened from the rows of Settings: Escape goes back there.
    pub from_settings: bool,
    /// The lines of keys in the file not understood: their numbers, and why.
    problems: Vec<(usize, String)>,
    /// How many of Ghostty's lines give keys to commands of Moonship's.
    ghostty: Option<(usize, usize)>,
    /// Why the last change could not be written.
    refused: Option<String>,
}

impl ShortcutsPage {
    pub fn new(from_settings: bool) -> Self {
        let mut page = ShortcutsPage {
            find: TextField::default(),
            at: None,
            top: 0.,
            hover: None,
            held: None,
            recording: None,
            saved: None,
            sure: false,
            from_settings,
            problems: Vec::new(),
            ghostty: None,
            refused: None,
        };
        page.read();
        page
    }

    /// Reads again what the file says wrong, and what Ghostty's gives.
    pub fn read(&mut self) {
        let text = crate::settings::path().and_then(|path| std::fs::read_to_string(path).ok()).unwrap_or_default();
        self.problems = shortcuts::problems(&text);
        let lines = shortcuts::ghostty_lines();
        self.ghostty = Some((lines.len(), shortcuts::ghostty_shared(&lines)));
    }

    /// Whether keys are being recorded: then every key is the page's.
    pub fn recording(&self) -> bool {
        self.recording.is_some()
    }

    /// Whether the find field has the keyboard.
    pub fn typing(&self) -> bool {
        self.recording.is_none()
    }

    pub fn selected(&self) -> Option<&str> {
        self.find.selected_text()
    }

    pub fn select_all(&mut self) {
        self.find.select_all();
    }

    /// A change was written: Saved beside its command a moment.
    pub fn saved(&mut self, change: &Change) {
        self.refused = None;
        self.saved = match change {
            Change::Give(command, _) | Change::Clear(command) | Change::Reset(command) => Some((*command, Instant::now())),
            Change::ResetAll => None,
        };
        self.read();
    }

    /// Why a change could not be written.
    pub fn refuse(&mut self, why: String) {
        self.refused = Some(why);
        self.saved = None;
    }

    /// Lets Saved go once its moment is over: whether the page changed.
    pub fn wake(&mut self) -> bool {
        if self.saved.is_some_and(|(_, at)| at.elapsed() >= card::SAVED_FOR) {
            self.saved = None;
            return true;
        }
        false
    }

    /// The lines of the list, for what is typed in the find field.
    fn lines(&self, map: &Keymap) -> Vec<Line> {
        let words: Vec<String> = search::fold(&self.find.value).split_whitespace().map(str::to_owned).collect();
        let mut lines = Vec::new();
        let mut menu = "";
        for (at, row) in shortcuts::table().iter().enumerate() {
            if cfg!(target_os = "linux") && row.command == Command::SecureKeyboardEntry {
                continue;
            }
            if !words.is_empty() {
                let keys: Vec<String> = map.keys(row.command).iter().flat_map(|chord| [chord.label(), chord.written(), chord.caps().join(" ")]).collect();
                let more = format!("{} {}", row.name.replace('_', " "), search::fold(&keys.join(" ")));
                let (title, place) = (search::fold(&row.title), search::fold(row.menu));
                if !words.iter().all(|word| search::score(word, &title, &place, &more).is_some() || more.contains(word.as_str())) {
                    continue;
                }
            }
            if row.menu != menu {
                menu = row.menu;
                lines.push(Line::Head(menu));
            }
            lines.push(Line::Row(at));
        }
        lines
    }

    /// The row with the keyboard: the one chosen, if it is found, or the
    /// first.
    fn chosen(&self, lines: &[Line]) -> Option<Command> {
        let rows = || lines.iter().filter_map(|line| if let Line::Row(at) = line { shortcuts::table().get(*at).map(|row| row.command) } else { None });
        rows().find(|command| Some(*command) == self.at).or_else(|| rows().next())
    }

    /// What is said under a row, in the order drawn: words, and their ink.
    fn under(&self, command: Command, map: &Keymap) -> Vec<(String, Ink)> {
        let mut said = Vec::new();
        if let Some(recording) = self.recording.as_ref().filter(|recording| recording.command == command) {
            said.push(match &recording.said {
                None => ("Press the keys. Escape keeps those it has; Delete leaves it with none.".to_owned(), Ink::Quiet),
                Some(Said::Why(why)) => (why.clone(), Ink::Red),
                Some(Said::Taken(chord, other)) => {
                    let title = shortcuts::table().iter().find(|row| row.command == *other).map_or(String::new(), |row| row.title.trim_end_matches('…').to_owned());
                    let mine = shortcuts::table().iter().find(|row| row.command == command).map_or(String::new(), |row| row.title.trim_end_matches('…').to_owned());
                    (format!("{} is {title}’s. Return gives it to {mine}.", chord.label()), Ink::Warn)
                }
            });
        }
        // Keys a program in a Terminal had, that Moonship takes now.
        if !map.as_given(command)
            && let Some(chord) = map.keys(command).iter().find(|chord| chord.programs())
        {
            said.push((format!("Programs in a Terminal no longer get {}.", chord.label()), Ink::Quiet));
        }
        said
    }

    fn form(&self, map: &Keymap, size: (usize, usize), scale: f64) -> Form {
        let px = |n: f64| (n * scale).round() as i32;
        let width = picker::place(size, scale, px(100.)).width;
        let pad = px(if width < px(400.) { 14. } else { 22. });
        let inner = (width - 2 * pad).max(0);
        let lines = self.lines(map);
        let mut y = 0;
        let mut laid = Vec::new();
        for line in lines {
            let (height, row) = match line {
                Line::Head(_) => (px(HEAD), px(HEAD)),
                Line::Row(at) => {
                    let command = shortcuts::table().get(at).map(|row| row.command);
                    let under = command.map(|command| self.under(command, map).len()).unwrap_or(0);
                    (px(ROW) + px(LINE) * under as i32 + if under > 0 { px(6.) } else { 0 }, px(ROW))
                }
            };
            laid.push(Laid { line, rect: Rect { x: pad - px(8.), y, width: inner + px(16.), height }, row: Rect { x: pad - px(8.), y, width: inner + px(16.), height: row }, reset: None, take_over: None });
            y += height;
        }
        let rows = y.max(px(ROW) * 2);
        let problem = !self.problems.is_empty() || self.refused.is_some();
        let above = px(TOP) + px(FIELD) + px(12.) + if problem { px(LINE) + px(8.) } else { 0 };
        let natural = above + rows + px(8.) + px(FOOT);
        let calm = picker::place(size, scale, natural.min(px(TALLEST)));
        let card = Rect { height: calm.height, ..calm };
        let view = Rect { x: card.x, y: card.y + above, width: card.width, height: (card.height - above - px(FOOT)).max(0) };
        let most = (rows + px(8.) - view.height).max(0);
        let scrolled = px(self.top).clamp(0, most);
        let right = card.x + pad + inner;
        let wide = |style: Style, text: &str| (style.wide(text) * scale).ceil() as i32;
        for laid in &mut laid {
            laid.rect = Rect { x: card.x + laid.rect.x, y: view.y + laid.rect.y - scrolled, ..laid.rect };
            laid.row = Rect { x: card.x + laid.row.x, y: view.y + laid.row.y - scrolled, ..laid.row };
            let Line::Row(at) = laid.line else { continue };
            let Some(command) = shortcuts::table().get(at).map(|row| row.command) else { continue };
            let caps = self.caps_wide(command, map, scale);
            if !map.as_given(command) && self.recording.as_ref().is_none_or(|recording| recording.command != command) {
                let w = wide(Style::Note, "Reset") + px(12.);
                laid.reset = Some(Rect { x: right - caps - px(10.) - w, y: laid.row.y + (laid.row.height - px(22.)) / 2, width: w, height: px(22.) });
            }
            if let Some(Recording { said: Some(Said::Taken(..)), .. }) = self.recording.as_ref().filter(|recording| recording.command == command) {
                let w = wide(Style::Tab, "Take Over") + px(20.);
                laid.take_over = Some(Rect { x: right - w, y: laid.row.y + laid.row.height - px(2.), width: w, height: px(24.) });
            }
        }
        let title = Rect { x: card.x + pad, y: card.y + px(18.), width: inner - px(48.), height: px(24.) };
        let close = Rect { x: right - px(40.), y: card.y + px(18.), width: px(40.), height: px(24.) };
        let find = Rect { x: card.x + pad, y: card.y + px(TOP), width: inner, height: px(FIELD) };
        let problem = problem.then(|| Rect { x: card.x + pad, y: find.y + find.height + px(8.), width: inner, height: px(LINE) });
        let foot = card.y + card.height - px(FOOT);
        let ghostty = Rect { x: card.x + pad, y: foot + px(16.), width: px(34.), height: px(20.) };
        let label = "Reset All Keys";
        let all = wide(Style::Tab, if self.sure { "Reset Every Key?" } else { label }) + px(24.);
        let reset_all = Rect { x: right - all, y: foot + (px(FOOT) - px(28.)) / 2, width: all, height: px(28.) };
        let ghostty_words = Rect { x: ghostty.x + ghostty.width + px(12.), y: foot + px(10.), width: reset_all.x - ghostty.x - ghostty.width - px(24.), height: px(FOOT) - px(20.) };
        Form { card, title, close, find, problem, view, lines: laid, ghostty, ghostty_words, reset_all, scrolled, most }
    }

    /// How wide a command's keys are drawn, at the right of its row.
    fn caps_wide(&self, command: Command, map: &Keymap, scale: f64) -> i32 {
        let px = |n: f64| (n * scale).round() as i32;
        if self.recording.as_ref().is_some_and(|recording| recording.command == command) {
            return px(150.);
        }
        let chords = map.keys(command);
        let mut width = 0;
        for (i, chord) in chords.iter().take(2).enumerate() {
            if i > 0 {
                width += px(10.) + (Style::Note.wide("or") * scale).ceil() as i32 + px(10.);
            }
            width += caps_width(&chord.caps(), scale);
        }
        width
    }

    /// The control at a pixel.
    fn at(form: &Form, x: f64, y: f64) -> Option<Part> {
        if form.close.contains(x, y) {
            return Some(Part::Close);
        }
        if form.find.contains(x, y) {
            return Some(Part::Find);
        }
        if form.problem.is_some_and(|r| r.contains(x, y)) {
            return Some(Part::Problem);
        }
        if form.ghostty.contains(x, y) || form.ghostty_words.contains(x, y) {
            return Some(Part::Ghostty);
        }
        if form.reset_all.contains(x, y) {
            return Some(Part::ResetAll);
        }
        if !form.view.contains(x, y) {
            return None;
        }
        form.lines.iter().find_map(|laid| {
            let Line::Row(at) = laid.line else { return None };
            let command = shortcuts::table().get(at)?.command;
            if laid.take_over.is_some_and(|r| r.contains(x, y)) {
                return Some(Part::TakeOver);
            }
            if laid.reset.is_some_and(|r| r.contains(x, y)) {
                return Some(Part::Reset(command));
            }
            laid.rect.contains(x, y).then_some(Part::Row(command))
        })
    }

    /// Scrolls the row with the keyboard into sight.
    fn reveal(&mut self, map: &Keymap, size: (usize, usize), scale: f64) {
        let form = self.form(map, size, scale);
        let lines: Vec<Line> = form.lines.iter().map(|laid| laid.line).collect();
        let Some(command) = self.recording.as_ref().map(|recording| recording.command).or_else(|| self.chosen(&lines)) else { return };
        let Some(laid) = form.lines.iter().position(|laid| matches!(laid.line, Line::Row(at) if shortcuts::table().get(at).is_some_and(|row| row.command == command))) else { return };
        // The head over the first row of a menu comes into sight with it.
        let from = if laid > 0 && matches!(form.lines[laid - 1].line, Line::Head(_)) { laid - 1 } else { laid };
        let (top, bottom) = (form.lines[from].rect.y, form.lines[laid].rect.y + form.lines[laid].rect.height);
        let (view_top, view_bottom) = (form.view.y, form.view.y + form.view.height);
        let by = if top < view_top { top - view_top } else if bottom > view_bottom { bottom - view_bottom } else { 0 };
        self.top = f64::from((form.scrolled + by).clamp(0, form.most)) / scale;
    }

    /// Records the keys for a command from the next ones pressed.
    fn record(&mut self, command: Command) {
        self.at = Some(command);
        self.recording = Some(Recording { command, held: 0, said: None });
        (self.sure, self.refused) = (false, None);
    }

    pub fn input(&mut self, view: View, event: &Event, map: &Keymap, size: (usize, usize), scale: f64) -> Asked {
        let form = self.form(map, size, scale);
        let asked = match event {
            Event::Key(key) => self.key(view, key, &form, map, scale),
            Event::Text(text) | Event::Paste(text) if self.recording.is_none() => {
                self.find.clear_composing();
                if self.find.insert(text, matches!(event, Event::Paste(_))) {
                    (self.at, self.top) = (None, 0.);
                }
                Asked::Stay
            }
            Event::Marked { text, selected } if self.recording.is_none() => {
                self.find.composing.clone_from(text);
                self.find.composing_cursor = *selected;
                Asked::Stay
            }
            Event::Scroll(scroll) if form.card.contains(scroll.x, scroll.y) => {
                let by = if scroll.precise { scroll.dy / scale } else { scroll.dy * ROW };
                self.top = (self.top - by).clamp(0., f64::from(form.most) / scale);
                self.hover = None;
                Asked::Stay
            }
            Event::Left => {
                (self.hover, self.held) = (None, None);
                Asked::Stay
            }
            Event::Mouse(mouse) => self.mouse(mouse, &form, scale),
            _ => Asked::Stay,
        };
        if matches!(event, Event::Key(key) if key.kind == Some(KeyKind::Down)) {
            self.reveal(map, size, scale);
        }
        asked
    }

    fn key(&mut self, view: View, key: &Key, form: &Form, map: &Keymap, scale: f64) -> Asked {
        if let Some(recording) = &mut self.recording {
            if key.kind == Some(KeyKind::Modifiers) {
                recording.held = key.modifiers & shortcuts::HELD;
                return Asked::Stay;
            }
            if key.kind != Some(KeyKind::Down) || key.repeat {
                return Asked::Stay;
            }
            let command = recording.command;
            // Keys another command has are given on Return, and kept on
            // Escape; other keys are recorded in their place.
            if let Some(Said::Taken(chord, _)) = &recording.said
                && key.modifiers & shortcuts::HELD == 0
            {
                match key.code {
                    0x24 | 0x4c => {
                        let chord = chord.clone();
                        self.recording = None;
                        return Asked::Change(Change::Give(command, chord));
                    }
                    0x35 => {
                        self.recording = None;
                        return Asked::Stay;
                    }
                    _ => {}
                }
            }
            return match shortcuts::recorded(key) {
                Err(Refused::Stop) => {
                    self.recording = None;
                    Asked::Stay
                }
                Err(Refused::Clear) => {
                    self.recording = None;
                    if map.keys(command).is_empty() { Asked::Stay } else { Asked::Change(Change::Clear(command)) }
                }
                Err(Refused::Why(why)) => {
                    recording.said = Some(Said::Why(why));
                    recording.held = 0;
                    Asked::Stay
                }
                Ok(chord) => match map.command(&chord) {
                    Some(other) if other == command => {
                        if map.keys(command).len() == 1 {
                            self.recording = None;
                            return Asked::Stay;
                        }
                        self.recording = None;
                        Asked::Change(Change::Give(command, chord))
                    }
                    Some(other) => {
                        recording.said = Some(Said::Taken(chord, other));
                        recording.held = 0;
                        Asked::Stay
                    }
                    None => {
                        self.recording = None;
                        Asked::Change(Change::Give(command, chord))
                    }
                },
            };
        }
        if key.kind != Some(KeyKind::Down) {
            return Asked::Stay;
        }
        let lines: Vec<Line> = form.lines.iter().map(|laid| laid.line).collect();
        let rows: Vec<Command> = lines.iter().filter_map(|line| if let Line::Row(at) = line { shortcuts::table().get(*at).map(|row| row.command) } else { None }).collect();
        let chosen = self.chosen(&lines);
        let place = chosen.and_then(|command| rows.iter().position(|row| *row == command)).unwrap_or(0);
        let held = key.modifiers & shortcuts::HELD;
        let page = ((f64::from(form.view.height) / (ROW * scale)) as usize).max(1);
        if !key.composing {
            match key.code {
                0x35 if key.repeat => return Asked::Stay,
                0x35 if self.sure => {
                    self.sure = false;
                    return Asked::Stay;
                }
                0x35 if !self.find.value.is_empty() => {
                    self.find = TextField::default();
                    (self.at, self.top) = (None, 0.);
                    return Asked::Stay;
                }
                0x35 => return if self.from_settings { Asked::Back } else { Asked::Close },
                0x24 | 0x4c if key.repeat => return Asked::Stay,
                0x24 | 0x4c if held == 0 => {
                    if let Some(command) = chosen {
                        self.record(command);
                        view.request_frame();
                    }
                    return Asked::Stay;
                }
                0x7e | 0x7d if held == 0 => {
                    let to = if key.code == 0x7e { place.saturating_sub(1) } else { (place + 1).min(rows.len().saturating_sub(1)) };
                    self.at = rows.get(to).copied();
                    return Asked::Stay;
                }
                0x74 | 0x79 => {
                    let to = if key.code == 0x74 { place.saturating_sub(page) } else { (place + page).min(rows.len().saturating_sub(1)) };
                    self.at = rows.get(to).copied();
                    return Asked::Stay;
                }
                _ => {}
            }
        }
        if self.find.edit_key(view, key) {
            (self.at, self.top, self.sure) = (None, 0., false);
        }
        Asked::Stay
    }

    fn mouse(&mut self, mouse: &window::Mouse, form: &Form, scale: f64) -> Asked {
        let part = Self::at(form, mouse.x, mouse.y);
        match mouse.kind {
            MouseKind::Moved => {
                window::set_pointer(Self::pointer_for(part));
                self.hover = part;
            }
            MouseKind::Down if mouse.button == 0 => {
                if !form.card.contains(mouse.x, mouse.y) {
                    return Asked::Close;
                }
                if part == Some(Part::Find) {
                    let shift = mouse.modifiers & modifiers::SHIFT != 0;
                    self.find.locate_in(Style::Entry, mouse.x, Self::text_rect(form.find, scale), scale, shift, mouse.clicks);
                    self.find.dragging = true;
                    return Asked::Stay;
                }
                self.held = part;
            }
            MouseKind::Dragged if self.find.dragging => {
                self.find.locate_in(Style::Entry, mouse.x, Self::text_rect(form.find, scale), scale, true, 1);
            }
            MouseKind::Up if mouse.button == 0 => {
                self.find.dragging = false;
                if let Some(held) = self.held.take().filter(|held| Some(*held) == part) {
                    return self.press(held);
                }
            }
            _ => {}
        }
        Asked::Stay
    }

    /// What a click on a control does.
    fn press(&mut self, part: Part) -> Asked {
        let sure = std::mem::take(&mut self.sure);
        match part {
            Part::Close => {
                self.recording = None;
                if self.from_settings { Asked::Back } else { Asked::Close }
            }
            Part::Find => Asked::Stay,
            Part::Problem => Asked::File,
            Part::Row(command) => {
                if self.recording.as_ref().is_some_and(|recording| recording.command == command) {
                    self.recording = None;
                } else {
                    self.record(command);
                }
                Asked::Stay
            }
            Part::Reset(command) => {
                self.recording = None;
                Asked::Change(Change::Reset(command))
            }
            Part::TakeOver => match self.recording.take() {
                Some(Recording { command, said: Some(Said::Taken(chord, _)), .. }) => Asked::Change(Change::Give(command, chord)),
                _ => Asked::Stay,
            },
            Part::Ghostty => Asked::Ghostty,
            Part::ResetAll if sure => {
                self.recording = None;
                Asked::Change(Change::ResetAll)
            }
            Part::ResetAll => {
                self.sure = true;
                Asked::Stay
            }
        }
    }

    fn pointer_for(part: Option<Part>) -> Pointer {
        match part {
            Some(Part::Find) => Pointer::Text,
            Some(_) => Pointer::Link,
            None => Pointer::Arrow,
        }
    }

    pub fn pointer(&self, map: &Keymap, size: (usize, usize), scale: f64, x: f64, y: f64) -> Pointer {
        Self::pointer_for(Self::at(&self.form(map, size, scale), x, y))
    }

    /// The text of the find field, inside it.
    fn text_rect(field: Rect, scale: f64) -> Rect {
        let lead = (32. * scale).round() as i32;
        Rect { x: field.x + lead, width: field.width - lead - (10. * scale).round() as i32, ..field }
    }

    /// The sentence the line of problems says.
    fn problem_line(&self) -> String {
        if let Some(why) = &self.refused {
            return why.clone();
        }
        match self.problems.as_slice() {
            [] => String::new(),
            [(line, why)] => format!("Line {line} of the settings file was skipped: {why}."),
            [(line, why), more @ ..] => format!("{} lines of keys in the settings file were skipped. Line {line}: {why}.", more.len() + 1),
        }
    }

    /// What the line under Ghostty's switch says.
    fn ghostty_line(&self, on: bool) -> String {
        let keys = |n: usize| if n == 1 { "key".to_owned() } else { format!("{n} keys") };
        match (on, self.ghostty) {
            (_, Some((0, _))) => "No keys were found in Ghostty’s settings file.".into(),
            (_, Some((_, 0))) => "None of the keys in Ghostty’s settings file are for commands the two share.".into(),
            (true, Some((_, n))) => format!("The {} Ghostty’s settings file gives commands the two share are used. Keys set here come first.", keys(n)),
            (false, Some((_, n))) => format!("Uses the {} Ghostty’s settings file gives commands the two share. Keys set here come first.", keys(n)),
            _ => "Uses the keys Ghostty’s settings file gives commands the two share. Keys set here come first.".into(),
        }
    }

    /// Draws it over the window, and tells where the caret is.
    pub fn draw(&self, map: &Keymap, ghostty: bool, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let c = &theme.chrome;
        let form = self.form(map, size, scale);
        picker::behind(size, theme, marks);
        card::frame(form.card, scale, theme, marks);
        let mut p = Paint { marks, scale };
        p.text(form.title, "Keyboard Shortcuts", Style::Dialog, Align::Start, c.label);
        let close = if self.hover == Some(Part::Close) { c.secondary } else { c.tertiary };
        p.text(form.close, "Esc", Style::Message, Align::End, close);
        // The find field.
        if self.recording.is_none() {
            card::ring(&mut p, form.find, 8., theme);
        }
        p.fill(form.find, 8., tint(c.label, 0x10));
        p.sized(Rect { x: form.find.x + p.px(8.), width: p.px(18.), ..form.find }, Icon::Search, 14., c.secondary);
        let caret = self.find.paint_in(Style::Entry, &mut p, theme, Self::text_rect(form.find, scale), self.recording.is_none(), "Find a command or keys");
        if let Some(mut r) = form.problem {
            let red = theme.status_label("error");
            if self.refused.is_none() {
                let words = "Open the settings file";
                let w = (Style::Entry.wide(words) * scale).ceil() as i32 + p.px(2.);
                let over = self.hover == Some(Part::Problem);
                p.text(Rect { x: r.x + r.width - w, width: w, ..r }, words, Style::Entry, Align::End, if over { c.label } else { c.secondary });
                r.width -= w + p.px(12.);
            }
            p.text(r, &self.problem_line(), Style::Entry, Align::Start, red);
        }
        if form.scrolled > 0 {
            p.fill(Rect { y: form.view.y - p.px(1.), height: p.px(1.), ..form.view }, 0., c.rule);
        }
        p.marks.push(Mark::Clip(Some(form.view)));
        let chosen = self.chosen(&form.lines.iter().map(|laid| laid.line).collect::<Vec<_>>());
        let right = form.card.x + form.card.width - (form.find.x - form.card.x);
        for laid in &form.lines {
            if laid.rect.y + laid.rect.height < form.view.y || laid.rect.y > form.view.y + form.view.height {
                continue;
            }
            let at = match laid.line {
                Line::Head(name) => {
                    let r = Rect { x: laid.rect.x + p.px(8.), y: laid.rect.y + p.px(8.), height: laid.rect.height - p.px(8.), ..laid.rect };
                    p.text(r, name, Style::Section, Align::Start, c.secondary);
                    continue;
                }
                Line::Row(at) => at,
            };
            let Some(row) = shortcuts::table().get(at) else { continue };
            let recording = self.recording.as_ref().filter(|recording| recording.command == row.command);
            if recording.is_some() || Some(row.command) == chosen && self.recording.is_none() {
                p.fill(laid.rect, 8., c.focus_on_card());
            } else if self.hover == Some(Part::Row(row.command)) || matches!(self.hover, Some(Part::Reset(command)) if command == row.command) {
                p.fill(laid.rect, 8., c.hover);
            }
            let r = laid.row;
            let mut end = right;
            if let Some(recording) = recording {
                let field = Rect { x: end - p.px(150.), y: r.y + (r.height - p.px(26.)) / 2, width: p.px(150.), height: p.px(26.) };
                card::ring(&mut p, field, 7., theme);
                p.fill(field, 7., tint(c.label, 0x10));
                let held = Chord { key: String::new(), held: recording.held };
                let (words, ink) = match &recording.said {
                    Some(Said::Taken(chord, _)) if recording.held == 0 => (chord.label(), c.label),
                    _ if recording.held == 0 => ("Press keys".to_owned(), c.tertiary),
                    _ => (format!("{}…", held.caps().join(if cfg!(target_os = "linux") { "+" } else { "" }).trim_end_matches('+')), c.label),
                };
                p.text(field, &words, Style::Message, Align::Center, ink);
                end = field.x;
            } else {
                let chords = map.keys(row.command);
                let mut x = end - self.caps_wide(row.command, map, scale);
                for (i, chord) in chords.iter().take(2).enumerate() {
                    if i > 0 {
                        let w = (Style::Note.wide("or") * scale).ceil() as i32;
                        p.text(Rect { x: x + p.px(10.), width: w, ..r }, "or", Style::Note, Align::Start, c.tertiary);
                        x += w + p.px(20.);
                    }
                    x = draw_caps(&mut p, &chord.caps(), x, r, theme);
                }
                end -= self.caps_wide(row.command, map, scale);
                if chords.is_empty() && (self.hover == Some(Part::Row(row.command)) || Some(row.command) == chosen) {
                    let w = (Style::Note.wide("Record Keys") * scale).ceil() as i32 + p.px(2.);
                    p.text(Rect { x: right - w, width: w, ..r }, "Record Keys", Style::Note, Align::End, c.tertiary);
                    end = right - w;
                }
            }
            if let Some(reset) = laid.reset {
                let over = self.hover == Some(Part::Reset(row.command));
                if over {
                    p.fill(reset, 6., tint(c.label, 0x14));
                }
                p.text(reset, "Reset", Style::Note, Align::Center, if over { c.label } else { c.secondary });
                end = reset.x;
            }
            if self.saved.is_some_and(|(command, at)| command == row.command && at.elapsed() < card::SAVED_FOR) && recording.is_none() {
                let w = card::saved_wide(scale);
                p.saved(Rect { x: end - p.px(10.) - w, width: w, ..r }, theme);
                end -= p.px(10.) + w;
            }
            let title = Rect { x: r.x + p.px(10.), width: end - r.x - p.px(20.), ..r };
            p.text(title, &row.title, Style::Title, Align::Start, c.label);
            for (i, (words, ink)) in self.under(row.command, map).iter().enumerate() {
                let line = Rect { x: r.x + p.px(10.), y: r.y + r.height - p.px(4.) + p.px(LINE) * i as i32, width: r.width - p.px(20.), height: p.px(LINE) };
                let ink = match ink {
                    Ink::Quiet => c.secondary,
                    Ink::Red => theme.status_label("error"),
                    Ink::Warn => theme.status_label("blocked"),
                };
                let line = match laid.take_over.filter(|_| i == 0) {
                    Some(button) => Rect { width: button.x - line.x - p.px(8.), ..line },
                    None => line,
                };
                p.text(line, words, Style::Entry, Align::Start, ink);
            }
            if let Some(button) = laid.take_over {
                let over = self.hover == Some(Part::TakeOver);
                p.fill(button, 7., tint(c.label, if over { 0x24 } else { 0x14 }));
                p.text(button, "Take Over", Style::Tab, Align::Center, c.label);
            }
        }
        if form.lines.is_empty() {
            let r = Rect { x: form.view.x, y: form.view.y + p.px(12.), width: form.view.width, height: p.px(ROW) };
            p.text(r, "No command is called that, or has those keys.", Style::Title, Align::Center, c.secondary);
        }
        p.marks.push(Mark::Clip(None));
        if form.most > 0 {
            let track = form.view;
            let height = (track.height * track.height / (track.height + form.most)).max(p.px(24.));
            let y = track.y + (track.height - height) * form.scrolled / form.most;
            p.fill(Rect { x: form.card.x + form.card.width - p.px(6.), y, width: p.px(3.), height }, 1.5, tint(c.secondary, 0x6e));
        }
        // The foot: Ghostty's keys, and Reset All.
        let foot = Rect { x: form.card.x, y: form.card.y + form.card.height - p.px(FOOT), width: form.card.width, height: p.px(1.).max(1) };
        p.fill(Rect { x: form.find.x, width: form.find.width, ..foot }, 0., c.rule);
        let r = form.ghostty;
        p.fill(r, 10., if ghostty { tint(theme.accent(), 0xff) } else { tint(c.label, 0x26) });
        let side = p.px(16.);
        let x = if ghostty { r.x + r.width - p.px(2.) - side } else { r.x + p.px(2.) };
        p.fill(Rect { x, y: r.y + p.px(2.), width: side, height: side }, 8., [0xff; 4]);
        let words = form.ghostty_words;
        p.text(Rect { y: words.y + p.px(1.), height: p.px(20.), ..words }, "Use my Ghostty keys", Style::Title, Align::Start, c.label);
        let lines = wrapped(&self.ghostty_line(ghostty), f64::from(words.width) / scale);
        for (i, line) in lines.iter().take(2).enumerate() {
            p.text(Rect { y: words.y + p.px(21.) + p.px(15.) * i as i32, height: p.px(15.), ..words }, line, Style::Note, Align::Start, c.secondary);
        }
        let any = map != &Keymap::default() || ghostty;
        let over = self.hover == Some(Part::ResetAll);
        let face = if self.sure { tint(theme.status_label("error"), 0x30) } else { tint(c.label, if over { 0x20 } else { 0x12 }) };
        p.fill(form.reset_all, 8., face);
        let label = if self.sure { "Reset Every Key?" } else { "Reset All Keys" };
        p.text(form.reset_all, label, Style::Tab, Align::Center, if self.sure { theme.status_label("error") } else if any { c.label } else { c.tertiary });
        caret.filter(|_| self.recording.is_none())
    }

    /// Where everything is, as the window's tests read it.
    pub fn describe(&self, map: &Keymap, ghostty: bool, size: (usize, usize), scale: f64) -> String {
        let form = self.form(map, size, scale);
        let mut out = format!("keys page {}{}\n", form.card, if form.most > 0 { " scrolls" } else { "" });
        let _ = writeln!(out, "keys close {}", form.close);
        let _ = writeln!(out, "keys find {} text {}", form.find, self.find.value);
        if let Some(r) = form.problem {
            let _ = writeln!(out, "keys problem {r} {}", self.problem_line());
        }
        let lines: Vec<Line> = form.lines.iter().map(|laid| laid.line).collect();
        let chosen = self.chosen(&lines);
        let seen = |r: Rect| r.y >= form.view.y && r.y + r.height <= form.view.y + form.view.height;
        for laid in form.lines.iter().filter(|laid| seen(laid.row)) {
            let row = match laid.line {
                Line::Head(name) => {
                    let _ = writeln!(out, "keys-head {name} {}", laid.rect);
                    continue;
                }
                Line::Row(at) => match shortcuts::table().get(at) {
                    Some(row) => row,
                    None => continue,
                },
            };
            let keys: Vec<String> = map.keys(row.command).iter().map(Chord::label).collect();
            let mut marks = String::new();
            if Some(row.command) == chosen {
                marks.push_str(" chosen");
            }
            if !map.as_given(row.command) {
                marks.push_str(" changed");
            }
            if self.recording.as_ref().is_some_and(|recording| recording.command == row.command) {
                marks.push_str(" recording");
            }
            let _ = writeln!(out, "keys-row {} {}{marks} {} | {}", row.name, laid.row, row.title, keys.join(" or "));
            if let Some(r) = laid.reset {
                let _ = writeln!(out, "keys-reset {} {r}", row.name);
            }
            if let Some(r) = laid.take_over {
                let _ = writeln!(out, "keys take-over {r}");
            }
            for (words, _) in self.under(row.command, map) {
                let _ = writeln!(out, "keys-says {} {words}", row.name);
            }
        }
        let _ = writeln!(out, "keys ghostty {} {}", form.ghostty, if ghostty { "on" } else { "off" });
        let _ = writeln!(out, "keys reset-all {}{}", form.reset_all, if self.sure { " sure" } else { "" });
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ink {
    Quiet,
    Red,
    Warn,
}

/// A quiet line in the lines it takes in `room` points.
fn wrapped(text: &str, room: f64) -> Vec<String> {
    super::multiline::display_lines(text, room).into_iter().map(|range| text[range].trim_end().to_owned()).collect()
}

/// How wide keys are drawn as caps.
fn caps_width(caps: &[String], scale: f64) -> i32 {
    let px = |n: f64| (n * scale).round() as i32;
    let mut width = 0;
    for (i, cap) in caps.iter().enumerate() {
        if i > 0 {
            width += px(3.);
        }
        width += ((Style::Message.wide(cap) * scale).ceil() as i32 + px(12.)).max(px(CAP));
    }
    width
}

/// Draws keys as caps from `x`, in the middle of `r`: where they end.
fn draw_caps(p: &mut Paint<'_, '_>, caps: &[String], mut x: i32, r: Rect, theme: &Theme) -> i32 {
    let c = &theme.chrome;
    for (i, cap) in caps.iter().enumerate() {
        if i > 0 {
            x += p.px(3.);
        }
        let width = ((Style::Message.wide(cap) * p.scale).ceil() as i32 + p.px(12.)).max(p.px(CAP));
        let face = Rect { x, y: r.y + (r.height - p.px(CAP)) / 2, width, height: p.px(CAP) };
        let edge = p.px(0.5).max(1);
        p.fill(Rect { x: face.x - edge, y: face.y - edge, width: face.width + 2 * edge, height: face.height + 2 * edge }, 5.5, c.rule);
        p.fill(face, 5., tint(c.card, 0xff));
        p.fill(face, 5., tint(c.label, if theme.is_dark() { 0x14 } else { 0x08 }));
        p.text(face, cap, Style::Message, Align::Center, c.label);
        x += width;
    }
    x
}

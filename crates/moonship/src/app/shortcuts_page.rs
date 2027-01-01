//! The Shortcuts page of Settings: every command of the menus, grouped as
//! the menus are, with the keys it has. A row's keys pressed take the next
//! keys pressed in their place; + adds more; keys another command has say
//! whose they are and are given over on Return. A change is written to the
//! settings file at once, as lines a person could write, and the menus show
//! it. In Settings, its find field and "…" (Open Settings File, Reset All
//! Keys…) stand in Settings' head, its filters are tabs with how many each
//! shows, and Ghostty's keys are the one line at its foot. The page draws in
//! the rectangle it is given and takes its own input: what is around it is
//! the window's.
use super::{
    card::{self, Paint, tint},
    glyphs::Style,
    icons::Icon,
    look::{self as the, Cap, Kind, State},
    menus::Command,
    page,
    renderer::{Align, Mark},
    search,
    place_keys,
    shortcuts::{self, Change, Chord, Keymap, Refused},
    sidebar::Rect,
    text_field::TextField,
    theme::{Theme, scale},
};
use desktop::window::{self, Event, Key, KeyKind, MouseKind, Pointer, View, modifiers};
use std::fmt::Write as _;
use std::time::Instant;

/// Sizes, in points.
const FIELD: f64 = 32.;
/// The row of the filters' tabs, and the find field's width in the head.
const TABS: f64 = 40.;
const FIND: f64 = 330.;
const HEAD: f64 = 30.;
const ROW: f64 = 34.;
const LINE: f64 = 18.;
const FOOT: f64 = 52.;
const CAP: f64 = 22.;
/// The keys a row shows: more are rare, and said as a number.
const SHOWN: usize = 3;
/// The width of the field keys are recorded in.
const RECORDER: f64 = 150.;
/// How far a place's keys stand in from its fold.
const INDENT: f64 = 26.;
/// The head of the keys of each place, and what it says of them.
pub const PLACES: &str = "In Each Place";
const PLACES_SAY: &str = "These keys belong to their places and cannot be changed yet.";

/// Which rows show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    All,
    /// Those whose keys the settings file changed.
    Changed,
    /// Those with no keys.
    Keyless,
}

const FILTERS: [(Filter, &str); 3] = [(Filter::All, "All"), (Filter::Changed, "Changed"), (Filter::Keyless, "Without Keys")];

/// A control of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Find,
    /// The switch in the find field that finds commands by keys pressed.
    FindKeys,
    Filter(Filter),
    /// The head's "…": the settings file, and Reset All Keys….
    More,
    /// The filters with no room in the row of tabs, behind its "…".
    MoreTabs,
    /// The line that says which lines of the file were skipped.
    Problem,
    Row(Command),
    /// One of the keys a row shows, by its place.
    Caps(Command, usize),
    /// The + that adds keys to a command.
    Add(Command),
    /// The Reset beside a changed command's keys.
    Reset(Command),
    /// The button that gives keys another command has to the one recorded.
    TakeOver,
    Ghostty,
    /// The fold of a place's keys, by its place in `place_keys::PLACES`.
    Fold(usize),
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
    /// A menu under a "…": the head's, by `more` words, or the filters'
    /// tabs that had no room, by theirs.
    Menu(Rect, Vec<(&'static str, &'static str)>),
    /// The menu of a command's row, where the pointer is: the keys of it
    /// the menu changes or takes away, if it has any, and whether the
    /// settings file changed its keys.
    Row(Command, Option<Chord>, bool),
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
    /// The keys the next ones pressed take the place of; none to add them.
    instead: Option<Chord>,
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
    /// The head of the keys of each place, and its line.
    Places,
    /// A place's fold, by its place in `place_keys::PLACES`.
    Fold(usize),
    /// A key of a place: the place, and the row's place in it.
    Key(usize, usize),
}

struct Laid {
    line: Line,
    rect: Rect,
    /// The row itself, without what is said under it.
    row: Rect,
    /// Each of the keys shown, from the left.
    caps: Vec<Rect>,
    add: Option<Rect>,
    reset: Option<Rect>,
    take_over: Option<Rect>,
}

struct Form {
    card: Rect,
    /// The page's part of Settings' head: the find field where it has
    /// room, and "…".
    head: page::HeadLaid,
    find: Rect,
    find_keys: Rect,
    /// The filters, as tabs.
    tabs: page::RowLaid,
    problem: Option<Rect>,
    view: Rect,
    lines: Vec<Laid>,
    ghostty: Rect,
    ghostty_words: Rect,
    /// Where Ghostty's line goes: beside the switch's words, or under them.
    ghostty_line: Rect,
    ghostty_under: bool,
    scrolled: i32,
    most: i32,
}

pub struct ShortcutsPage {
    find: TextField,
    /// The find field takes keys pressed, and finds who has them.
    finding_keys: bool,
    /// The keys pressed there, and those held while none is yet.
    found: Option<Chord>,
    found_held: usize,
    filter: Filter,
    /// The row with the keyboard, by its command.
    at: Option<Command>,
    /// How far the rows are scrolled, in points.
    top: f64,
    hover: Option<Part>,
    held: Option<Part>,
    recording: Option<Recording>,
    /// The command changed last, for Saved beside it, and when.
    saved: Option<(Command, Instant)>,
    /// Opened from the rows of Settings: Escape goes back there.
    pub from_settings: bool,
    /// Drawn in Settings' place for rows (0.30): Settings has the title and
    /// Esc, the page its find field and rows.
    pub embedded: bool,
    /// Settings' head row, where the page's own head stands after the
    /// section's name: none over the window, where it is the page's top.
    pub head: Option<Rect>,
    /// The lines of keys in the file not understood: their numbers, and why.
    problems: Vec<(usize, String)>,
    /// How many of Ghostty's lines give keys to commands of Moonship's.
    ghostty: Option<(usize, usize)>,
    /// The keys every command has without the person's lines: Moonship's,
    /// with Ghostty's over them where they are used.
    base: Keymap,
    /// Why the last change could not be written.
    refused: Option<String>,
    /// The folds of places opened by hand, and those closed by hand while
    /// a search opened them.
    open: Vec<usize>,
    shut: Vec<usize>,
    /// The fold with the keyboard, where one has it rather than a command.
    fold_at: Option<usize>,
}

/// A row of the list the arrows go through: a command, or a place's fold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    Command(Command),
    Fold(usize),
}

impl ShortcutsPage {
    pub fn new(from_settings: bool) -> Self {
        let mut page = ShortcutsPage {
            find: TextField::default(),
            finding_keys: false,
            found: None,
            found_held: 0,
            filter: Filter::All,
            at: None,
            top: 0.,
            hover: None,
            held: None,
            recording: None,
            saved: None,
            from_settings,
            embedded: false,
            head: None,
            problems: Vec::new(),
            ghostty: None,
            base: Keymap::default(),
            refused: None,
            open: Vec::new(),
            shut: Vec::new(),
            fold_at: None,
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
        self.base = Keymap::of(&[], &shortcuts::ghostty_now());
    }

    /// Whether every key is the page's: while keys are recorded, or found
    /// by.
    pub fn recording(&self) -> bool {
        self.recording.is_some() || self.finding_keys
    }

    /// Whether the find field has the keyboard.
    pub fn typing(&self) -> bool {
        !self.recording()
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
            Change::Give(command, ..) | Change::Drop(command, _) | Change::Reset(command) => Some((*command, Instant::now())),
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

    /// Whether the person's lines changed a command's keys.
    fn changed(&self, map: &Keymap, command: Command) -> bool {
        let (now, base) = (map.keys(command), self.base.keys(command));
        now.len() != base.len() || now.iter().zip(base).any(|(now, base)| !now.same(base))
    }

    /// What a row says of where its keys come from, beside its name.
    fn tag(&self, map: &Keymap, command: Command) -> Option<&'static str> {
        if self.changed(map, command) {
            Some("Changed")
        } else if !self.base.as_given(command) {
            Some("Ghostty")
        } else {
            None
        }
    }

    /// Whether a row is found by what is typed, or the keys pressed, in the
    /// find field.
    fn found_by(&self, map: &Keymap, at: usize, words: &[String]) -> bool {
        let Some(row) = shortcuts::table().get(at) else { return false };
        if let Some(chord) = &self.found {
            return map.keys(row.command).iter().any(|has| has.same(chord));
        }
        if words.is_empty() {
            return true;
        }
        // By its name, every word found in it; or by its keys, every word
        // one of them (as T3 Code finds keys: "cmd d" is ⌘D, not any name
        // with a d in it).
        let (title, place, name) = (search::fold(&row.title), search::fold(row.menu), row.name.replace('_', " "));
        let by_name = words.iter().all(|word| search::score(word, &title, &place, &name).is_some() || name.split_whitespace().any(|part| part.starts_with(word.as_str())));
        by_name || map.keys(row.command).iter().any(|chord| {
            let (tokens, label) = (chord.words(), chord.label().to_lowercase());
            let tokens: Vec<&str> = tokens.split_whitespace().collect();
            // Signs typed together, as a menu shows them: ⇧⌘ or ⇧⌘k.
            let signs = |word: &str| !word.chars().all(char::is_alphanumeric) && label.contains(word);
            words.iter().flat_map(|word| word.split('+')).filter(|word| !word.is_empty()).all(|word| tokens.contains(&word) || signs(word))
        })
    }

    fn shows(&self, map: &Keymap, command: Command, filter: Filter) -> bool {
        match filter {
            Filter::All => true,
            Filter::Changed => self.changed(map, command),
            Filter::Keyless => map.keys(command).is_empty(),
        }
    }

    /// The commands found, by their places in the table.
    fn found_rows(&self, map: &Keymap) -> Vec<usize> {
        let words: Vec<String> = search::fold(&self.find.value).split_whitespace().map(str::to_owned).collect();
        let rows = shortcuts::table();
        let absent = |command: Command| cfg!(target_os = "linux") && command == Command::SecureKeyboardEntry;
        (0..rows.len()).filter(|&at| !absent(rows[at].command) && self.found_by(map, at, &words)).collect()
    }

    /// How many of those found each filter shows.
    fn counts(&self, map: &Keymap) -> [usize; 3] {
        let found = self.found_rows(map);
        FILTERS.map(|(filter, _)| found.iter().filter(|&&at| self.shows(map, shortcuts::table()[at].command, filter)).count())
    }

    /// The lines of the list, for what is found and the filter chosen.
    fn lines(&self, map: &Keymap) -> Vec<Line> {
        let mut lines = Vec::new();
        let mut menu = "";
        for at in self.found_rows(map) {
            let row = &shortcuts::table()[at];
            if !self.shows(map, row.command, self.filter) {
                continue;
            }
            if row.menu != menu {
                menu = row.menu;
                lines.push(Line::Head(menu));
            }
            lines.push(Line::Row(at));
        }
        // The keys of each place, under the commands: with a filter of
        // the commands, none.
        if self.filter == Filter::All {
            let mut head = false;
            for (place, rows) in self.found_keys() {
                if !head {
                    lines.push(Line::Places);
                    head = true;
                }
                lines.push(Line::Fold(place));
                if self.unfolded(place) {
                    lines.extend(rows.into_iter().map(|row| Line::Key(place, row)));
                }
            }
        }
        lines
    }

    /// Whether the find field holds words or keys to find.
    fn searching(&self) -> bool {
        !self.find.value.trim().is_empty() || self.found.is_some()
    }

    /// Whether a place's fold shows its keys: opened by hand, or by a
    /// search that finds some of them, unless closed since.
    fn unfolded(&self, place: usize) -> bool {
        self.open.contains(&place) || self.searching() && !self.shut.contains(&place)
    }

    /// The places found, each with the rows of its keys found, by their
    /// places: every place with keys on this computer while nothing is
    /// looked for.
    fn found_keys(&self) -> Vec<(usize, Vec<usize>)> {
        let words: Vec<String> = search::fold(&self.find.value).split_whitespace().map(str::to_owned).collect();
        let mut found = Vec::new();
        for (at, place) in place_keys::PLACES.iter().enumerate() {
            let rows: Vec<usize> = place
                .rows
                .iter()
                .enumerate()
                .filter(|(_, row)| row.stands() && !row.keys().is_empty())
                .filter(|(_, row)| match &self.found {
                    Some(chord) => row.keys().iter().any(|key| key == chord),
                    None => Self::key_found_by(place, row, &words),
                })
                .map(|(n, _)| n)
                .collect();
            if !rows.is_empty() {
                found.push((at, rows));
            }
        }
        found
    }

    /// Whether every word is in a place's key: in the place's name, in what
    /// it does or when, or in its keys, as the commands' keys are found.
    fn key_found_by(place: &place_keys::Place, row: &place_keys::Row, words: &[String]) -> bool {
        let text = search::fold(&format!("{} {} {} {}", place.name, place.word.replace('-', " "), row.does, row.when));
        let by_text = words.iter().all(|word| text.split_whitespace().any(|part| part.starts_with(word.as_str())));
        by_text
            || row.keys().iter().any(|key| {
                let (tokens, label) = (key.words_as_held(), key.label_as_held().to_lowercase());
                let tokens: Vec<&str> = tokens.split_whitespace().collect();
                let signs = |word: &str| !word.chars().all(char::is_alphanumeric) && label.contains(word);
                words.iter().flat_map(|word| word.split('+')).filter(|word| !word.is_empty()).all(|word| tokens.contains(&word) || signs(word))
            })
    }

    /// The page's own keys, as the table of each place's keys has them.
    fn keys() -> Option<&'static place_keys::Place> {
        place_keys::place("shortcuts")
    }

    /// The rows the arrows go through, in the order they stand.
    fn stops(lines: &[Line]) -> Vec<Stop> {
        lines
            .iter()
            .filter_map(|line| match line {
                Line::Row(at) => shortcuts::table().get(*at).map(|row| Stop::Command(row.command)),
                Line::Fold(place) => Some(Stop::Fold(*place)),
                _ => None,
            })
            .collect()
    }

    /// The row with the keyboard: a fold chosen, if it is found, or else
    /// the command chosen.
    fn stop(&self, lines: &[Line]) -> Option<Stop> {
        match self.fold_at {
            Some(place) if lines.contains(&Line::Fold(place)) => Some(Stop::Fold(place)),
            _ => self.chosen(lines).map(Stop::Command).or_else(|| Self::stops(lines).first().copied()),
        }
    }

    /// Opens a place's fold, or closes it.
    fn fold(&mut self, place: usize) {
        if self.unfolded(place) {
            self.open.retain(|p| *p != place);
            if self.searching() {
                self.shut.push(place);
            }
        } else {
            self.shut.retain(|p| *p != place);
            self.open.push(place);
        }
    }

    /// The row with the keyboard: the one chosen, if it is found, or the
    /// first.
    fn chosen(&self, lines: &[Line]) -> Option<Command> {
        if self.fold_at.is_some_and(|place| lines.contains(&Line::Fold(place))) {
            return None;
        }
        let rows = || lines.iter().filter_map(|line| if let Line::Row(at) = line { shortcuts::table().get(*at).map(|row| row.command) } else { None });
        rows().find(|command| Some(*command) == self.at).or_else(|| rows().next())
    }

    fn title_of(command: Command) -> String {
        shortcuts::table().iter().find(|row| row.command == command).map_or(String::new(), |row| row.title.trim_end_matches('…').to_owned())
    }

    /// What is said under a row, in the order drawn: words, and their ink.
    fn under(&self, command: Command, map: &Keymap) -> Vec<(String, Ink)> {
        let mut said = Vec::new();
        if let Some(recording) = self.recording.as_ref().filter(|recording| recording.command == command) {
            said.push(match (&recording.said, &recording.instead) {
                (None, Some(old)) => (format!("Press the keys to use in place of {}. Escape keeps them; Delete takes them away.", old.label()), Ink::Quiet),
                (None, None) if map.keys(command).is_empty() => ("Press the keys to give it. Escape leaves it without.".to_owned(), Ink::Quiet),
                (None, None) => ("Press the keys to add. Escape adds none.".to_owned(), Ink::Quiet),
                (Some(Said::Why(why)), _) => (why.clone(), Ink::Red),
                (Some(Said::Taken(chord, other)), _) => (format!("{} is {}’s. Return gives it to {}.", chord.label(), Self::title_of(*other), Self::title_of(command)), Ink::Warn),
            });
        }
        // Keys a program in a Terminal had, that Moonship takes now.
        if self.changed(map, command)
            && let Some(chord) = map.keys(command).iter().find(|chord| chord.programs() && !self.base.keys(command).iter().any(|base| base.same(chord)))
        {
            said.push((format!("Programs in a Terminal no longer get {}.", chord.label()), Ink::Quiet));
        }
        said
    }

    /// How tall the page would be with every row in sight, in pixels.
    pub fn height(&self, map: &Keymap, scale: f64) -> i32 {
        let px = |n: f64| (n * scale).round() as i32;
        let rows: i32 = self.lines(map).iter().map(|line| self.line_height(*line, map, scale, None)).sum();
        self.above(scale, true) + rows.max(px(ROW) * 2) + px(8.) + px(FOOT)
    }

    /// What stands over the rows: over the window the head, the find field
    /// where the head has no room for it, the tabs, and the line of
    /// problems.
    fn above(&self, scale: f64, find_in_head: bool) -> i32 {
        let px = |n: f64| (n * scale).round() as i32;
        let problem = !self.problems.is_empty() || self.refused.is_some();
        (if self.head.is_some() { 0 } else { px(56.) }) + if find_in_head { 0 } else { px(10.) + px(FIELD) } + px(TABS) + px(6.) + if problem { px(LINE) + px(8.) } else { 0 }
    }

    /// How tall a line is: with `inner`, the room the rows have, a place's
    /// key as many lines as its words take there.
    fn line_height(&self, line: Line, map: &Keymap, scale: f64, inner: Option<i32>) -> i32 {
        let px = |n: f64| (n * scale).round() as i32;
        match line {
            Line::Head(_) => px(HEAD),
            Line::Places => px(HEAD) + px(LINE) + px(6.),
            Line::Fold(_) => px(ROW),
            Line::Key(place, at) => {
                let (does, under) = Self::key_lines(place, at, map, inner, scale);
                let more = does.len().saturating_sub(1) + under.len();
                px(ROW) + px(LINE) * more as i32 + if more > 0 { px(6.) } else { 0 }
            }
            Line::Row(at) => {
                let under = shortcuts::table().get(at).map_or(0, |row| self.under(row.command, map).len());
                px(ROW) + px(LINE) * under as i32 + if under > 0 { px(6.) } else { 0 }
            }
        }
    }

    fn form(&self, map: &Keymap, card: Rect, scale: f64) -> Form {
        let px = |n: f64| (n * scale).round() as i32;
        let wide = |style: Style, text: &str| (style.wide(text) * scale).ceil() as i32;
        let pad = px(if card.width < px(400.) { 14. } else { 22. });
        let inner = (card.width - 2 * pad).max(0);
        let right = card.x + pad + inner;
        // The head: Settings' row, or over the window the page's top.
        let head_row = self.head.unwrap_or(Rect { height: px(56.), ..card });
        let head = page::head_at(head_row, &page_head(), scale);
        let in_head = head.spots.rect(page::Part::Search);
        let top = if self.head.is_some() { card.y } else { card.y + head_row.height };
        // The find field in the head where it has room; else over the tabs.
        let find = in_head.unwrap_or(Rect { x: card.x + pad, y: top + px(10.), width: inner, height: px(FIELD) });
        let keys_w = wide(Style::Note, "Record Keys") + px(16.);
        let find_keys = Rect { x: find.x + find.width - px(4.) - keys_w, y: find.y + px(4.), width: keys_w, height: find.height - px(8.) };
        // The filters: tabs, with how many each shows, the first where the
        // rows' words start.
        let tabs_y = if in_head.is_some() { top } else { find.y + find.height };
        let from = card.x + pad - px(page::LEFT);
        let tab_list = tab_list(self.counts(map));
        let tabs = page::row_at(Rect { x: from, y: tabs_y, width: card.x + card.width - from, height: px(TABS) }, &self.tab_row(&tab_list), scale);
        let problem = (!self.problems.is_empty() || self.refused.is_some()).then(|| Rect { x: card.x + pad, y: tabs.rect.y + tabs.rect.height + px(8.), width: inner, height: px(LINE) });
        // The foot: Ghostty's switch, its words and its line beside them
        // where they have room; else the line under the words.
        let words_x = card.x + pad + px(scale::SWITCH.0) + px(12.);
        let title_w = wide(Style::Title, "Use my Ghostty keys");
        let line_w = [true, false].into_iter().map(|on| wide(Style::Note, &self.ghostty_line(on))).max().unwrap_or(0);
        let beside = words_x + title_w + px(12.) + line_w <= right;
        let foot_h = px(FOOT) + if beside { 0 } else { px(16.) };
        let above = problem.map_or(tabs.rect.y + tabs.rect.height + px(6.), |r| r.y + r.height + px(8.)) - card.y;
        let view = Rect { x: card.x, y: card.y + above, width: card.width, height: (card.height - above - foot_h).max(0) };
        let mut y = 0;
        let mut laid = Vec::new();
        for line in self.lines(map) {
            let height = self.line_height(line, map, scale, Some(inner));
            let row = if matches!(line, Line::Head(_) | Line::Places) { height } else { px(ROW) };
            let rect = Rect { x: card.x + pad - px(8.), y, width: inner + px(16.), height };
            laid.push(Laid { line, rect, row: Rect { height: row, ..rect }, caps: Vec::new(), add: None, reset: None, take_over: None });
            y += height;
        }
        let most = (y.max(px(ROW) * 2) + px(8.) - view.height).max(0);
        let scrolled = crate::between(px(self.top), 0, most);
        let lines: Vec<Line> = laid.iter().map(|laid| laid.line).collect();
        let chosen = self.chosen(&lines);
        for laid in &mut laid {
            laid.rect.y += view.y - scrolled;
            laid.row.y += view.y - scrolled;
            let Line::Row(at) = laid.line else { continue };
            let Some(command) = shortcuts::table().get(at).map(|row| row.command) else { continue };
            let r = laid.row;
            let recording = self.recording.as_ref().is_some_and(|recording| recording.command == command);
            let mut end = right;
            if recording {
                end -= px(RECORDER);
            } else {
                // The keys, the first at the left.
                let chords = map.keys(command);
                let mut x = end - self.caps_wide(command, map, scale);
                for (i, chord) in chords.iter().take(SHOWN).enumerate() {
                    if i > 0 {
                        x += px(20.) + wide(Style::Note, "or");
                    }
                    let w = caps_width(&chord.caps(), scale);
                    laid.caps.push(Rect { x: x - px(3.), y: r.y + (r.height - px(CAP)) / 2 - px(2.), width: w + px(6.), height: px(CAP) + px(4.) });
                    x += w;
                }
                end -= self.caps_wide(command, map, scale);
                if chords.len() > SHOWN {
                    end -= wide(Style::Note, &format!("+{}", chords.len() - SHOWN)) + px(8.);
                }
                // Add Keys, where the pointer or the keys are on the row.
                let lit = self.hover.is_some_and(|part| matches!(part, Part::Row(c) | Part::Caps(c, _) | Part::Add(c) | Part::Reset(c) if c == command)) || Some(command) == chosen;
                if lit {
                    let w = wide(Style::Note, "Add Keys") + px(12.);
                    let add = Rect { x: end - if chords.is_empty() { 0 } else { px(6.) } - w, y: r.y + (r.height - px(22.)) / 2, width: w, height: px(22.) };
                    laid.add = Some(add);
                    end = add.x;
                }
            }
            if self.changed(map, command) && !recording {
                let w = wide(Style::Note, "Reset") + px(12.);
                laid.reset = Some(Rect { x: end - px(6.) - w, y: r.y + (r.height - px(22.)) / 2, width: w, height: px(22.) });
            }
            if let Some(Recording { said: Some(Said::Taken(..)), .. }) = self.recording.as_ref().filter(|recording| recording.command == command) {
                let w = wide(Style::Tab, "Take Over") + px(20.);
                laid.take_over = Some(Rect { x: right - w, y: r.y + r.height - px(2.), width: w, height: px(24.) });
            }
        }
        let foot = view.y + view.height;
        let ghostty = the::switch_at(card.x + pad + px(scale::SWITCH.0), foot + px(FOOT) / 2, scale);
        let (ghostty_words, ghostty_line) = if beside {
            let words = Rect { x: words_x, y: foot + (px(FOOT) - px(20.)) / 2, width: title_w, height: px(20.) };
            (words, Rect { x: words.x + title_w + px(12.), width: (right - words.x - title_w - px(12.)).max(0), ..words })
        } else {
            let words = Rect { x: words_x, y: foot + px(8.), width: (right - words_x).max(0), height: px(20.) };
            (words, Rect { y: words.y + px(21.), height: px(15.), ..words })
        };
        Form { card, head, find, find_keys, tabs, problem, view, lines: laid, ghostty, ghostty_words, ghostty_line, ghostty_under: !beside, scrolled, most }
    }

    /// The filters' tabs as the shared row has them.
    fn tab_row<'a>(&self, tabs: &'a [page::Tab<'a>]) -> page::Row<'a> {
        page::Row { tabs, chosen: FILTERS.iter().position(|(filter, _)| *filter == self.filter), ..page::Row::default() }
    }

    /// The head's and the tabs' parts lit as the pointer, the press and
    /// the keys are: the find field has the keys but while keys are
    /// recorded.
    fn lit(&self) -> page::Lit {
        let of = |part: Option<Part>| match part? {
            Part::More => Some(page::Part::More),
            Part::MoreTabs => Some(page::Part::MoreTabs),
            Part::Find | Part::FindKeys => Some(page::Part::Search),
            Part::Filter(filter) => FILTERS.iter().position(|(f, _)| *f == filter).map(page::Part::Tab),
            _ => None,
        };
        page::Lit { hover: of(self.hover), pressed: of(self.held), keys: self.recording.is_none().then_some(page::Part::Search) }
    }

    /// A filter chosen in the menu of the tabs that had no room.
    pub fn show_filter(&mut self, word: &str) {
        if let Some(filter) = [Filter::All, Filter::Changed, Filter::Keyless].into_iter().find(|filter| filter_word(*filter) == word) {
            self.filter = filter;
            self.found_anew();
        }
    }

    /// How wide a command's keys are drawn, at the right of its row.
    fn caps_wide(&self, command: Command, map: &Keymap, scale: f64) -> i32 {
        let px = |n: f64| (n * scale).round() as i32;
        if self.recording.as_ref().is_some_and(|recording| recording.command == command) {
            return px(RECORDER);
        }
        let chords = map.keys(command);
        let mut width = 0;
        for (i, chord) in chords.iter().take(SHOWN).enumerate() {
            if i > 0 {
                width += px(20.) + (Style::Note.wide("or") * scale).ceil() as i32;
            }
            width += caps_width(&chord.caps(), scale);
        }
        width
    }

    /// A key of a place, by the place and its row there.
    fn place_row(place: usize, at: usize) -> Option<&'static place_keys::Row> {
        place_keys::PLACES.get(place)?.rows.get(at)
    }

    /// What a place's key does, in lines beside its keys, and what is said
    /// under it (its condition, and who else has its keys): in `inner`, the
    /// room the rows have, or each on one line.
    fn key_lines(place: usize, at: usize, map: &Keymap, inner: Option<i32>, scale: f64) -> (Vec<String>, Vec<String>) {
        let Some(row) = Self::place_row(place, at) else { return (Vec::new(), Vec::new()) };
        let under = row.under(map);
        let Some(inner) = inner else { return (vec![row.does.to_owned()], if under.is_empty() { Vec::new() } else { vec![under] }) };
        let px = |n: f64| (n * scale).round() as i32;
        let text = inner - px(INDENT) - px(20.);
        let beside = text - place_caps_wide(&row.keys(), scale) - px(16.);
        let does = wrapped(row.does, f64::from(beside.max(px(80.))) / scale);
        let under = if under.is_empty() { Vec::new() } else { wrapped(&under, f64::from(text.max(px(80.))) / scale) };
        (does, under)
    }

    /// The control at a pixel.
    fn at(form: &Form, x: f64, y: f64) -> Option<Part> {
        if form.find_keys.contains(x, y) {
            return Some(Part::FindKeys);
        }
        if form.find.contains(x, y) {
            return Some(Part::Find);
        }
        if form.head.spots.rect(page::Part::More).is_some_and(|r| r.contains(x, y)) {
            return Some(Part::More);
        }
        for (part, r) in &form.tabs.spots.parts {
            match part {
                page::Part::Tab(i) if r.contains(x, y) => return FILTERS.get(*i).map(|(filter, _)| Part::Filter(*filter)),
                page::Part::MoreTabs if r.contains(x, y) => return Some(Part::MoreTabs),
                _ => {}
            }
        }
        if form.problem.is_some_and(|r| r.contains(x, y)) {
            return Some(Part::Problem);
        }
        if form.ghostty.contains(x, y) || form.ghostty_words.contains(x, y) {
            return Some(Part::Ghostty);
        }
        if !form.view.contains(x, y) {
            return None;
        }
        form.lines.iter().find_map(|laid| {
            if let Line::Fold(place) = laid.line {
                return laid.rect.contains(x, y).then_some(Part::Fold(place));
            }
            let Line::Row(at) = laid.line else { return None };
            let command = shortcuts::table().get(at)?.command;
            if laid.take_over.is_some_and(|r| r.contains(x, y)) {
                return Some(Part::TakeOver);
            }
            if laid.reset.is_some_and(|r| r.contains(x, y)) {
                return Some(Part::Reset(command));
            }
            if laid.add.is_some_and(|r| r.contains(x, y)) {
                return Some(Part::Add(command));
            }
            if let Some(i) = laid.caps.iter().position(|r| r.contains(x, y)) {
                return Some(Part::Caps(command, i));
            }
            laid.rect.contains(x, y).then_some(Part::Row(command))
        })
    }

    /// Scrolls the row with the keyboard into sight.
    fn reveal(&mut self, map: &Keymap, card: Rect, scale: f64) {
        let form = self.form(map, card, scale);
        let lines: Vec<Line> = form.lines.iter().map(|laid| laid.line).collect();
        let Some(stop) = self.recording.as_ref().map(|recording| Stop::Command(recording.command)).or_else(|| self.stop(&lines)) else { return };
        let Some(laid) = form.lines.iter().position(|laid| match (laid.line, stop) {
            (Line::Row(at), Stop::Command(command)) => shortcuts::table().get(at).is_some_and(|row| row.command == command),
            (Line::Fold(place), Stop::Fold(chosen)) => place == chosen,
            _ => false,
        }) else {
            return;
        };
        // The head over the first row of a menu comes into sight with it.
        let from = if laid > 0 && matches!(form.lines[laid - 1].line, Line::Head(_) | Line::Places) { laid - 1 } else { laid };
        let (top, bottom) = (form.lines[from].rect.y, form.lines[laid].rect.y + form.lines[laid].rect.height);
        let (view_top, view_bottom) = (form.view.y, form.view.y + form.view.height);
        let by = if top < view_top { top - view_top } else if bottom > view_bottom { bottom - view_bottom } else { 0 };
        self.top = f64::from(crate::between(form.scrolled + by, 0, form.most)) / scale;
    }

    /// Shows the keys of one place, by its word: its fold open and chosen,
    /// at the top of the rows as far as they go.
    pub fn show_place(&mut self, word: &str, map: &Keymap, card: Rect, scale: f64) {
        let Some(place) = place_keys::PLACES.iter().position(|place| place.word == word) else { return };
        if !self.unfolded(place) {
            self.fold(place);
        }
        (self.at, self.fold_at) = (None, Some(place));
        let form = self.form(map, card, scale);
        if let Some(laid) = form.lines.iter().find(|laid| laid.line == Line::Fold(place)) {
            self.top = f64::from(crate::between(form.scrolled + laid.rect.y - form.view.y, 0, form.most)) / scale;
        }
    }

    /// Records keys for a command from the next ones pressed: in place of
    /// those named, or besides those it has.
    pub fn record(&mut self, command: Command, instead: Option<Chord>) {
        self.at = Some(command);
        self.recording = Some(Recording { command, instead, held: 0, said: None });
        self.finding_keys = false;
        self.refused = None;
    }

    /// Lets go of the keys being recorded, and of finding by keys pressed:
    /// what is pressed next is not the page's.
    pub fn let_go(&mut self) {
        (self.recording, self.finding_keys) = (None, false);
    }

    /// The list starts again from its top, for what is found now.
    fn found_anew(&mut self) {
        (self.at, self.top, self.fold_at) = (None, 0., None);
        self.shut.clear();
    }

    pub fn input(&mut self, view: View, event: &Event, map: &Keymap, card: Rect, scale: f64) -> Asked {
        let form = self.form(map, card, scale);
        let asked = match event {
            Event::Key(key) => self.key(view, key, &form, map, scale),
            Event::Text(text) | Event::Paste(text) if !self.recording() => {
                self.find.clear_composing();
                if self.find.insert(text, matches!(event, Event::Paste(_))) {
                    self.found = None;
                    self.found_anew();
                }
                Asked::Stay
            }
            Event::Marked { text, selected } if !self.recording() => {
                self.find.composing.clone_from(text);
                self.find.composing_cursor = *selected;
                if !text.is_empty() && self.found.take().is_some() {
                    self.found_anew();
                }
                Asked::Stay
            }
            Event::Scroll(scroll) if form.card.contains(scroll.x, scroll.y) => {
                let by = if scroll.precise { scroll.dy / scale } else { scroll.dy * ROW };
                self.top = crate::between(self.top - by, 0., f64::from(form.most) / scale);
                self.hover = None;
                Asked::Stay
            }
            Event::Left => {
                (self.hover, self.held) = (None, None);
                Asked::Stay
            }
            Event::Mouse(mouse) => self.mouse(mouse, &form, map, scale),
            _ => Asked::Stay,
        };
        if matches!(event, Event::Key(key) if key.kind == Some(KeyKind::Down)) {
            self.reveal(map, card, scale);
        }
        asked
    }

    /// A key while the find field finds by keys: the keys pressed are
    /// those looked for; Escape alone ends it, Delete alone empties it.
    fn find_key(&mut self, key: &Key) -> Asked {
        if key.kind == Some(KeyKind::Modifiers) {
            self.found_held = key.modifiers & shortcuts::HELD;
            return Asked::Stay;
        }
        if key.kind != Some(KeyKind::Down) || key.repeat {
            return Asked::Stay;
        }
        match Self::keys().and_then(|place| place.act(key, |act| matches!(act, "end-finding" | "forget"))) {
            Some("end-finding") => {
                self.finding_keys = false;
                if self.found.take().is_some() {
                    self.found_anew();
                }
            }
            Some(_) => {
                self.found = None;
                self.found_anew();
            }
            None => {
                if let Some(chord) = shortcuts::pressed(key) {
                    self.found = Some(chord);
                    self.found_held = 0;
                    self.found_anew();
                }
            }
        }
        Asked::Stay
    }

    fn key(&mut self, view: View, key: &Key, form: &Form, map: &Keymap, scale: f64) -> Asked {
        if self.finding_keys && self.recording.is_none() {
            return self.find_key(key);
        }
        if let Some(recording) = &mut self.recording {
            if key.kind == Some(KeyKind::Modifiers) {
                recording.held = key.modifiers & shortcuts::HELD;
                return Asked::Stay;
            }
            if key.kind != Some(KeyKind::Down) || key.repeat {
                return Asked::Stay;
            }
            let (command, instead) = (recording.command, recording.instead.clone());
            // Keys another command has are given on Return, and kept on
            // Escape; other keys are recorded in their place.
            if let Some(Said::Taken(chord, _)) = &recording.said {
                match Self::keys().and_then(|place| place.act(key, |act| matches!(act, "give" | "keep"))) {
                    Some("give") => {
                        let chord = chord.clone();
                        self.recording = None;
                        return Asked::Change(Change::Give(command, chord, instead));
                    }
                    Some(_) => {
                        self.recording = None;
                        return Asked::Stay;
                    }
                    None => {}
                }
            }
            return match shortcuts::recorded(key) {
                Err(Refused::Stop) => {
                    self.recording = None;
                    Asked::Stay
                }
                Err(Refused::Clear) => {
                    self.recording = None;
                    match instead {
                        Some(old) => Asked::Change(Change::Drop(command, old)),
                        None => Asked::Stay,
                    }
                }
                Err(Refused::Why(why)) => {
                    recording.said = Some(Said::Why(why));
                    recording.held = 0;
                    Asked::Stay
                }
                Ok(chord) => match map.command(&chord) {
                    // The same keys again change nothing.
                    Some(other) if other == command && instead.as_ref().is_none_or(|old| old.same(&chord)) => {
                        self.recording = None;
                        Asked::Stay
                    }
                    Some(other) if other != command => {
                        recording.said = Some(Said::Taken(chord, other));
                        recording.held = 0;
                        Asked::Stay
                    }
                    _ => {
                        self.recording = None;
                        Asked::Change(Change::Give(command, chord, instead))
                    }
                },
            };
        }
        if key.kind != Some(KeyKind::Down) {
            return Asked::Stay;
        }
        let lines: Vec<Line> = form.lines.iter().map(|laid| laid.line).collect();
        let stops = Self::stops(&lines);
        let stop = self.stop(&lines);
        let place = stop.and_then(|stop| stops.iter().position(|at| *at == stop)).unwrap_or(0);
        let page = ((f64::from(form.view.height) / (ROW * scale)) as usize).max(1);
        // What the key means here, as the table of each place's keys says.
        let act = Self::keys().and_then(|place| {
            place.act(key, |act| match act {
                "record" => matches!(stop, Some(Stop::Command(_))),
                "fold" => matches!(stop, Some(Stop::Fold(_))),
                "give" | "keep" | "end-finding" | "forget" => false,
                _ => true,
            })
        });
        let to = |at: usize| match stops.get(at) {
            Some(Stop::Command(command)) => (Some(*command), None),
            Some(Stop::Fold(place)) => (None, Some(*place)),
            None => (None, None),
        };
        match act {
            Some(_) if key.repeat && !matches!(act, Some("step" | "page")) => return Asked::Stay,
            Some("back") if !self.find.value.is_empty() || self.found.is_some() => {
                (self.find, self.found) = (TextField::default(), None);
                self.found_anew();
                return Asked::Stay;
            }
            Some("back") if self.filter != Filter::All => {
                self.filter = Filter::All;
                self.found_anew();
                return Asked::Stay;
            }
            Some("back") => return if self.from_settings { Asked::Back } else { Asked::Close },
            Some("record") => {
                if let Some(Stop::Command(command)) = stop {
                    self.record(command, map.keys(command).first().cloned());
                    view.request_frame();
                }
                return Asked::Stay;
            }
            Some("fold") => {
                if let Some(Stop::Fold(place)) = stop {
                    self.fold(place);
                }
                return Asked::Stay;
            }
            Some("step") => {
                let at = if key.code == 0x7e { place.saturating_sub(1) } else { (place + 1).min(stops.len().saturating_sub(1)) };
                (self.at, self.fold_at) = to(at);
                return Asked::Stay;
            }
            Some("page") => {
                let at = if key.code == 0x74 { place.saturating_sub(page) } else { (place + page).min(stops.len().saturating_sub(1)) };
                (self.at, self.fold_at) = to(at);
                return Asked::Stay;
            }
            _ => {}
        }
        // What is typed is looked for, in place of keys that were.
        if self.find.edit_key(view, key) {
            self.found = None;
            self.found_anew();
        }
        Asked::Stay
    }

    fn mouse(&mut self, mouse: &window::Mouse, form: &Form, map: &Keymap, scale: f64) -> Asked {
        let part = Self::at(form, mouse.x, mouse.y);
        match mouse.kind {
            MouseKind::Moved => {
                window::set_pointer(Self::pointer_for(part));
                self.hover = part;
            }
            MouseKind::Down if form.head.unseen(mouse.x, mouse.y) => {}
            // The menu of a row, as everywhere; keys being recorded are let
            // go, as by a click elsewhere.
            MouseKind::Down if mouse.second() => {
                (self.recording, self.held) = (None, None);
                if let Some(Part::Row(command) | Part::Caps(command, _) | Part::Add(command) | Part::Reset(command)) = part {
                    self.at = Some(command);
                    let at = if let Some(Part::Caps(_, at)) = part { at } else { 0 };
                    return Asked::Row(command, map.keys(command).get(at).cloned(), self.changed(map, command));
                }
            }
            MouseKind::Down if mouse.button == 0 => {
                // Its head, in Settings' row over the card, is the page's
                // too: the field and "…" there are pressed, not left.
                if !form.card.contains(mouse.x, mouse.y) && !form.head.rect.contains(mouse.x, mouse.y) {
                    self.recording = None;
                    return Asked::Close;
                }
                // A click anywhere but on the keys being recorded ends it.
                if let Some(recording) = &self.recording {
                    let own = matches!(part, Some(Part::Row(c) | Part::Caps(c, _)) if c == recording.command) || part == Some(Part::TakeOver);
                    if !own {
                        self.recording = None;
                    }
                }
                // A menu opens on the press, as everywhere.
                match part {
                    Some(Part::More) => {
                        let under = form.head.spots.rect(page::Part::More).unwrap_or_default();
                        return Asked::Menu(under, vec![("Open Settings File", "file"), ("Reset All Keys…", "reset-all")]);
                    }
                    Some(Part::MoreTabs) => {
                        let under = form.tabs.spots.rect(page::Part::MoreTabs).unwrap_or_default();
                        let folded = form.tabs.tabs_folded.iter().filter_map(|&i| FILTERS.get(i)).map(|(filter, words)| (*words, filter_word(*filter))).collect();
                        return Asked::Menu(under, folded);
                    }
                    _ => {}
                }
                if part == Some(Part::Find) {
                    self.finding_keys = false;
                    if self.found.take().is_some() {
                        self.found_anew();
                    }
                    let shift = mouse.modifiers & modifiers::SHIFT != 0;
                    self.find.locate_in(Style::Entry, mouse.x, Self::text_rect(form.find, form.find_keys, scale), scale, shift, mouse.clicks);
                    self.find.dragging = true;
                    return Asked::Stay;
                }
                // The second press of a double click takes back nothing the
                // first began.
                let again = mouse.clicks > 1 && matches!(part, Some(Part::Row(_) | Part::Caps(..) | Part::Add(_) | Part::Reset(_) | Part::TakeOver));
                self.held = part.filter(|_| !again);
            }
            MouseKind::Dragged if self.find.dragging => {
                self.find.locate_in(Style::Entry, mouse.x, Self::text_rect(form.find, form.find_keys, scale), scale, true, 1);
            }
            MouseKind::Up if mouse.button == 0 => {
                self.find.dragging = false;
                if let Some(held) = self.held.take().filter(|held| Some(*held) == part) {
                    return self.press(held, map);
                }
            }
            _ => {}
        }
        Asked::Stay
    }

    /// What a click on a control does.
    fn press(&mut self, part: Part, map: &Keymap) -> Asked {
        match part {
            Part::Find | Part::More | Part::MoreTabs => Asked::Stay,
            Part::FindKeys => {
                self.finding_keys = !self.finding_keys;
                self.found_held = 0;
                if !self.finding_keys && self.found.take().is_some() {
                    self.found_anew();
                }
                Asked::Stay
            }
            Part::Filter(filter) => {
                self.filter = filter;
                self.found_anew();
                Asked::Stay
            }
            Part::Problem => Asked::File,
            Part::Row(command) | Part::Caps(command, _) if self.recording.as_ref().is_some_and(|recording| recording.command == command) => {
                self.recording = None;
                Asked::Stay
            }
            Part::Row(command) => {
                self.record(command, map.keys(command).first().cloned());
                Asked::Stay
            }
            Part::Caps(command, i) => {
                self.record(command, map.keys(command).get(i).cloned());
                Asked::Stay
            }
            Part::Add(command) => {
                self.record(command, None);
                Asked::Stay
            }
            Part::Reset(command) => {
                self.recording = None;
                Asked::Change(Change::Reset(command))
            }
            Part::TakeOver => match self.recording.take() {
                Some(Recording { command, instead, said: Some(Said::Taken(chord, _)), .. }) => Asked::Change(Change::Give(command, chord, instead)),
                _ => Asked::Stay,
            },
            Part::Ghostty => Asked::Ghostty,
            Part::Fold(place) => {
                self.recording = None;
                self.fold_at = Some(place);
                self.fold(place);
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

    pub fn pointer(&self, map: &Keymap, card: Rect, scale: f64, x: f64, y: f64) -> Pointer {
        Self::pointer_for(Self::at(&self.form(map, card, scale), x, y))
    }

    /// The text of the find field, inside it, short of its switch.
    fn text_rect(field: Rect, switch: Rect, scale: f64) -> Rect {
        let lead = (32. * scale).round() as i32;
        Rect { x: field.x + lead, width: switch.x - field.x - lead - (8. * scale).round() as i32, ..field }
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

    /// What the list says when it has no row.
    fn nothing(&self) -> String {
        if let Some(chord) = &self.found {
            return format!("No command has {}.", chord.label());
        }
        match (self.find.value.trim().is_empty(), self.filter) {
            (true, Filter::Changed) => "No command has keys the settings file changed.".into(),
            (true, Filter::Keyless) => "Every command has keys.".into(),
            _ => "No command is called that, or has those keys.".into(),
        }
    }

    /// Draws it in `card`, and tells where the caret is.
    pub fn draw(&self, map: &Keymap, ghostty: bool, card: Rect, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let c = &theme.chrome;
        let form = self.form(map, card, scale);
        let mut p = Paint { marks, scale };
        // The head: the find field, and "…"; the field over the tabs where
        // the head has no room for it.
        page::head(&mut p, &form.head, &page_head(), self.lit(), theme, &mut |_, _, _| {});
        if form.head.spots.rect(page::Part::Search).is_none() {
            the::search(&mut p, form.find, "", true, "", State::REST.focused(self.recording.is_none()), theme);
        }
        let text = Self::text_rect(form.find, form.find_keys, scale);
        let caret = if self.finding_keys || self.found.is_some() {
            let (words, ink) = match &self.found {
                Some(chord) => (chord.label(), c.label),
                None if self.found_held != 0 => (format!("{}…", Chord { key: String::new(), held: self.found_held }.caps().concat()), c.label),
                None => ("Press the keys to find who has them".to_owned(), c.tertiary),
            };
            p.text(text, &words, Style::Entry, Align::Start, ink);
            None
        } else {
            self.find.paint_in(Style::Entry, &mut p, theme, text, self.recording.is_none(), "Find a command or keys")
        };
        // Record Keys: a quiet button, with a face while it is on.
        let over = self.hover == Some(Part::FindKeys);
        if self.finding_keys {
            p.fill(form.find_keys, scale::HIGHLIGHT, tint(theme.accent(), 0x30));
            p.text(form.find_keys, "Record Keys", Style::Note, Align::Center, c.label);
        } else {
            if over {
                p.fill(form.find_keys, scale::HIGHLIGHT, theme.over());
            }
            p.text(form.find_keys, "Record Keys", Style::Note, Align::Center, if over { c.label } else { c.secondary });
        }
        // The filters: tabs, each with how many it shows.
        let tabs = tab_list(self.counts(map));
        page::row(&mut p, &form.tabs, &self.tab_row(&tabs), self.lit(), theme, &mut |_, _, _| {});
        if let Some(r) = form.problem {
            p.text(r, &self.problem_line(), Style::Entry, Align::Start, theme.status_label("error"));
        }
        if form.scrolled > 0 {
            p.fill(Rect { y: form.view.y - p.px(1.), height: p.px(1.), ..form.view }, 0., theme.edge());
        }
        p.marks.push(Mark::Clip(Some(form.view)));
        let lines: Vec<Line> = form.lines.iter().map(|laid| laid.line).collect();
        let (chosen, stop) = (self.chosen(&lines), self.stop(&lines).filter(|_| self.recording.is_none()));
        let right = form.find.x + form.find.width;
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
                Line::Places => {
                    let r = Rect { x: laid.rect.x + p.px(8.), y: laid.rect.y + p.px(8.), width: laid.rect.width - p.px(16.), height: p.px(HEAD) - p.px(8.) };
                    p.text(r, PLACES, Style::Section, Align::Start, c.secondary);
                    p.text(Rect { y: r.y + r.height, height: p.px(LINE), ..r }, PLACES_SAY, Style::Entry, Align::Start, c.secondary);
                    continue;
                }
                Line::Fold(place) => {
                    self.draw_fold(&mut p, laid, place, stop, theme);
                    continue;
                }
                Line::Key(place, at) => {
                    Self::draw_key(&mut p, laid, place, at, map, right, theme);
                    continue;
                }
                Line::Row(at) => at,
            };
            let Some(row) = shortcuts::table().get(at) else { continue };
            let recording = self.recording.as_ref().filter(|recording| recording.command == row.command);
            let mine = |part: Option<Part>| part.is_some_and(|part| matches!(part, Part::Row(c) | Part::Caps(c, _) | Part::Add(c) | Part::Reset(c) if c == row.command));
            if recording.is_some() || Some(row.command) == chosen && self.recording.is_none() || mine(self.hover) {
                p.fill(laid.rect, scale::HIGHLIGHT, theme.over());
            }
            let r = laid.row;
            let mut end = right;
            if let Some(recording) = recording {
                let field = Rect { x: end - p.px(RECORDER), y: r.y + (r.height - p.px(26.)) / 2, width: p.px(RECORDER), height: p.px(26.) };
                the::field(&mut p, field, State::REST.focused(true), theme);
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
                for (i, (chord, cap)) in chords.iter().zip(&laid.caps).enumerate() {
                    if i > 0 {
                        let w = (Style::Note.wide("or") * scale).ceil() as i32;
                        p.text(Rect { x: cap.x + p.px(3.) - p.px(10.) - w, width: w, ..r }, "or", Style::Note, Align::Start, c.tertiary);
                    }
                    if self.hover == Some(Part::Caps(row.command, i)) {
                        p.fill(*cap, scale::CONTROL, theme.over());
                    }
                    let x = cap.x + p.px(3.);
                    draw_caps(&mut p, &chord.caps(), x, r, theme);
                }
                end -= self.caps_wide(row.command, map, scale);
                if chords.len() > SHOWN {
                    let more = format!("+{}", chords.len() - SHOWN);
                    let w = (Style::Note.wide(&more) * scale).ceil() as i32 + p.px(8.);
                    p.text(Rect { x: end - w, width: w, ..r }, &more, Style::Note, Align::Start, c.tertiary);
                    end -= w;
                }
                if let Some(add) = laid.add {
                    let over = self.hover == Some(Part::Add(row.command));
                    if over {
                        p.fill(add, scale::CONTROL, theme.over());
                    }
                    p.text(add, "Add Keys", Style::Note, Align::Center, if over { c.label } else { c.secondary });
                    end = add.x;
                }
            }
            if let Some(reset) = laid.reset {
                let over = self.hover == Some(Part::Reset(row.command));
                if over {
                    p.fill(reset, scale::CONTROL, theme.over());
                }
                p.text(reset, "Reset", Style::Note, Align::Center, if over { c.label } else { c.secondary });
                end = reset.x;
            }
            if self.saved.is_some_and(|(command, at)| command == row.command && at.elapsed() < card::SAVED_FOR) && recording.is_none() {
                let w = card::saved_wide(scale);
                p.saved(Rect { x: end - p.px(10.) - w, width: w, ..r }, theme);
                end -= p.px(10.) + w;
            }
            // The name, and where its keys come from where they are not
            // Moonship's own.
            let title = Rect { x: r.x + p.px(10.), width: end - r.x - p.px(20.), ..r };
            p.text(title, &row.title, Style::Title, Align::Start, c.label);
            if let Some(tag) = self.tag(map, row.command) {
                let w = (Style::Note.wide(tag) * scale).ceil() as i32 + p.px(12.);
                let x = title.x + (Style::Title.wide(&row.title) * scale).ceil() as i32 + p.px(8.);
                if x + w <= end - p.px(10.) {
                    let pill = Rect { x, y: r.y + (r.height - p.px(18.)) / 2, width: w, height: p.px(18.) };
                    let changed = tag == "Changed";
                    p.fill(pill, 9., if changed { tint(theme.accent(), 0x24) } else { theme.over() });
                    the::edge(&mut p, pill, 9., theme.edge());
                    p.text(pill, tag, Style::Note, Align::Center, if changed { c.label } else { c.secondary });
                }
            }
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
                the::button(&mut p, button, "Take Over", None, Kind::Plain, State::hover(self.hover == Some(Part::TakeOver)), theme);
            }
        }
        if form.lines.is_empty() {
            let r = Rect { x: form.view.x, y: form.view.y + p.px(12.), width: form.view.width, height: p.px(ROW) };
            p.text(r, &self.nothing(), Style::Title, Align::Center, c.secondary);
        }
        p.marks.push(Mark::Clip(None));
        if form.most > 0 {
            let track = form.view;
            let height = (track.height * track.height / (track.height + form.most)).max(p.px(24.));
            let y = track.y + (track.height - height) * form.scrolled / form.most;
            p.fill(Rect { x: form.card.x + form.card.width - p.px(6.), y, width: p.px(3.), height }, 1.5, tint(c.secondary, 0x6e));
        }
        // The foot: Ghostty's keys, on one line where it has room.
        let hair = p.px(1.).max(1);
        p.fill(Rect { x: form.card.x, y: form.view.y + form.view.height, width: form.card.width, height: hair }, 0., theme.edge());
        the::switch(&mut p, form.ghostty, ghostty, State::hover(self.hover == Some(Part::Ghostty)), theme);
        p.text(form.ghostty_words, "Use my Ghostty keys", Style::Title, Align::Start, c.label);
        let said = self.ghostty_line(ghostty);
        if form.ghostty_under {
            let lines = wrapped(&said, f64::from(form.ghostty_line.width) / scale);
            for (i, line) in lines.iter().take(2).enumerate() {
                p.text(Rect { y: form.ghostty_line.y + p.px(15.) * i as i32, ..form.ghostty_line }, line, Style::Note, Align::Start, c.secondary);
            }
        } else {
            p.text(form.ghostty_line, &said, Style::Note, Align::Start, c.secondary);
        }
        caret.filter(|_| !self.recording())
    }

    /// A place's fold: open or closed, its name, and how many of its keys
    /// there are, or are found.
    fn draw_fold(&self, p: &mut Paint<'_, '_>, laid: &Laid, place: usize, stop: Option<Stop>, theme: &Theme) {
        let c = &theme.chrome;
        let Some(it) = place_keys::PLACES.get(place) else { return };
        if stop == Some(Stop::Fold(place)) || self.hover == Some(Part::Fold(place)) {
            p.fill(laid.rect, scale::HIGHLIGHT, theme.over());
        }
        let r = laid.row;
        let open = self.unfolded(place);
        p.sized(Rect { x: r.x + p.px(8.), width: p.px(14.), ..r }, if open { Icon::Down } else { Icon::Right }, 12., c.secondary);
        let count = self.found_keys().into_iter().find(|(at, _)| *at == place).map_or(0, |(_, rows)| rows.len());
        let many = if count == 1 { "1 key".to_owned() } else { format!("{count} keys") };
        let w = (Style::Note.wide(&many) * p.scale).ceil() as i32 + p.px(10.);
        p.text(Rect { x: r.x + r.width - w - p.px(8.), width: w, ..r }, &many, Style::Note, Align::End, c.tertiary);
        let name = Rect { x: r.x + p.px(INDENT), width: r.width - p.px(INDENT) - w - p.px(16.), ..r };
        p.text(name, it.name, Style::Title, Align::Start, c.label);
    }

    /// A key of a place, as it is pressed on this computer: what it does,
    /// its keys at the right, and its condition under it in the quiet ink.
    fn draw_key(p: &mut Paint<'_, '_>, laid: &Laid, place: usize, at: usize, map: &Keymap, right: i32, theme: &Theme) {
        let c = &theme.chrome;
        let Some(row) = Self::place_row(place, at) else { return };
        let r = laid.row;
        let keys = row.keys();
        let mut x = right - place_caps_wide(&keys, p.scale);
        for (i, key) in keys.iter().enumerate() {
            if let Some(before) = i.checked_sub(1).and_then(|i| keys.get(i)) {
                let gap = place_gap(before, key, p.scale);
                if gap > p.px(10.) {
                    let w = (Style::Note.wide("or") * p.scale).ceil() as i32;
                    p.text(Rect { x: x + p.px(10.), width: w, ..r }, "or", Style::Note, Align::Start, c.tertiary);
                }
                x += gap;
            }
            x = draw_caps(p, &key.caps_as_held(), x, r, theme);
        }
        let (does, under) = Self::key_lines(place, at, map, Some(laid.rect.width - p.px(16.)), p.scale);
        let left = r.x + p.px(INDENT) + p.px(10.);
        let width = right - place_caps_wide(&keys, p.scale) - p.px(16.) - left;
        for (i, line) in does.iter().enumerate() {
            let y = if i == 0 { r.y } else { r.y + r.height - p.px(4.) + p.px(LINE) * (i as i32 - 1) };
            let height = if i == 0 { r.height } else { p.px(LINE) };
            p.text(Rect { x: left, y, width, height }, line, Style::Entry, Align::Start, c.label);
        }
        let below = r.y + r.height - p.px(4.) + p.px(LINE) * does.len().saturating_sub(1) as i32;
        for (i, line) in under.iter().enumerate() {
            p.text(Rect { x: left, y: below + p.px(LINE) * i as i32, width: right - left, height: p.px(LINE) }, line, Style::Entry, Align::Start, c.secondary);
        }
    }

    /// Where everything is, as the window's tests read it.
    pub fn describe(&self, map: &Keymap, ghostty: bool, card: Rect, scale: f64) -> String {
        let form = self.form(map, card, scale);
        let mut out = format!("keys page {}{}\n", form.card, if form.most > 0 { " scrolls" } else { "" });
        let found = self.found.as_ref().map_or_else(|| self.find.value.clone(), Chord::label);
        let _ = writeln!(out, "keys find {} text {found}", form.find);
        let _ = writeln!(out, "keys find-keys {}{}", form.find_keys, if self.finding_keys { " on" } else { "" });
        if let Some(r) = form.head.spots.rect(page::Part::More) {
            let _ = writeln!(out, "keys more {r}");
        }
        let counts = self.counts(map);
        for (i, (filter, _)) in FILTERS.iter().enumerate() {
            let Some(r) = form.tabs.spots.rect(page::Part::Tab(i)) else { continue };
            let _ = writeln!(out, "keys-filter {} {r} {}{}", filter_word(*filter), counts[i], if self.filter == *filter { " on" } else { "" });
        }
        if let Some(r) = form.tabs.spots.rect(page::Part::MoreTabs) {
            let _ = writeln!(out, "keys more-tabs {r}");
        }
        if let Some(r) = form.problem {
            let _ = writeln!(out, "keys problem {r} {}", self.problem_line());
        }
        let lines: Vec<Line> = form.lines.iter().map(|laid| laid.line).collect();
        let chosen = self.chosen(&lines);
        let seen = |r: Rect| r.y >= form.view.y && r.y + r.height <= form.view.y + form.view.height;
        if form.lines.is_empty() {
            let _ = writeln!(out, "keys-says nothing {}", self.nothing());
        }
        let stop = self.stop(&lines).filter(|_| self.recording.is_none());
        for laid in form.lines.iter().filter(|laid| seen(laid.row)) {
            let row = match laid.line {
                Line::Head(name) => {
                    let _ = writeln!(out, "keys-head {name} {}", laid.rect);
                    continue;
                }
                Line::Places => {
                    let _ = writeln!(out, "keys-places {} {PLACES}: {PLACES_SAY}", laid.rect);
                    continue;
                }
                Line::Fold(place) => {
                    let Some(it) = place_keys::PLACES.get(place) else { continue };
                    let count = self.found_keys().into_iter().find(|(at, _)| *at == place).map_or(0, |(_, rows)| rows.len());
                    let chosen = if stop == Some(Stop::Fold(place)) { " chosen" } else { "" };
                    let source = if it.source == place_keys::Source::Reads { "reads" } else { "copied" };
                    let _ = writeln!(out, "keys-fold {} {} {}{chosen} {count} {source} | {}", it.word, laid.rect, if self.unfolded(place) { "open" } else { "closed" }, it.name);
                    continue;
                }
                Line::Key(place, at) => {
                    let (Some(it), Some(row)) = (place_keys::PLACES.get(place), Self::place_row(place, at)) else { continue };
                    let keys: Vec<String> = row.keys().iter().map(Chord::label_as_held).collect();
                    let _ = writeln!(out, "keys-key {}:{at} {} {} | {} | {}", it.word, laid.rect, row.does, keys.join(" or "), row.under(map));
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
            if let Some(tag) = self.tag(map, row.command) {
                let _ = write!(marks, " {}", tag.to_lowercase());
            }
            if self.recording.as_ref().is_some_and(|recording| recording.command == row.command) {
                marks.push_str(" recording");
            }
            let _ = writeln!(out, "keys-row {} {}{marks} {} | {}", row.name, laid.row, row.title, keys.join(" or "));
            for (i, r) in laid.caps.iter().enumerate() {
                let _ = writeln!(out, "keys-caps {}:{i} {r}", row.name);
            }
            if let Some(r) = laid.add {
                let _ = writeln!(out, "keys-add {} {r}", row.name);
            }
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
        let _ = writeln!(out, "keys ghostty {} {} | {}", form.ghostty, if ghostty { "on" } else { "off" }, self.ghostty_line(ghostty));
        out
    }
}

/// The page's part of Settings' head: its find field, and "…".
fn page_head() -> page::Head<'static> {
    page::Head { search: Some(page::Search { hint: "Find a command or keys", typed: true, key: "", wide: FIND, least: 180. }), more: true, ..page::Head::default() }
}

/// The filters as tabs, each with how many it shows.
fn tab_list(counts: [usize; 3]) -> [page::Tab<'static>; 3] {
    [0, 1, 2].map(|i| page::Tab { words: FILTERS[i].1, count: Some(u32::try_from(counts[i]).unwrap_or(u32::MAX)), bad: false })
}

/// A filter's word, as the scene and the menu of its tabs say it.
fn filter_word(filter: Filter) -> &'static str {
    match filter {
        Filter::All => "all",
        Filter::Changed => "changed",
        Filter::Keyless => "keyless",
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

/// How far apart two keys of a place are drawn: with "or" between them
/// where either is held with another, else a little apart, as ↑ ↓.
fn place_gap(one: &Chord, other: &Chord, scale: f64) -> i32 {
    let px = |n: f64| (n * scale).round() as i32;
    if one.held != 0 || other.held != 0 { px(20.) + (Style::Note.wide("or") * scale).ceil() as i32 } else { px(10.) }
}

/// How wide a place's keys are drawn.
fn place_caps_wide(keys: &[Chord], scale: f64) -> i32 {
    let mut width = 0;
    for (i, key) in keys.iter().enumerate() {
        if let Some(before) = i.checked_sub(1).and_then(|i| keys.get(i)) {
            width += place_gap(before, key, scale);
        }
        width += caps_width(&key.caps_as_held(), scale);
    }
    width
}

/// How wide keys are drawn as caps: the window's, as a row has them.
fn caps_width(caps: &[String], scale: f64) -> i32 {
    let keys: Vec<&str> = caps.iter().map(String::as_str).collect();
    the::caps_wide(&keys, Cap::Row, scale)
}

/// Draws keys as the window's caps from `x`, in the middle of `r`: where
/// they end.
fn draw_caps(p: &mut Paint<'_, '_>, caps: &[String], x: i32, r: Rect, theme: &Theme) -> i32 {
    let keys: Vec<&str> = caps.iter().map(String::as_str).collect();
    let end = x + the::caps_wide(&keys, Cap::Row, p.scale);
    the::caps_in(p, end, r.y + r.height / 2, &keys, Cap::Row, theme);
    end
}

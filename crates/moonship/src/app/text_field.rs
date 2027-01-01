//! Single-line editing shared by computer setup and workspace search.
//! What is typed can be taken back a word at a time with Undo, and done
//! again with Redo, as in a file or a message.
use super::undo::Run;

const MAX_FIELD_BYTES: usize = 4096;
/// The most the value of a variable or a header holds, as the computers have
/// it.
const MAX_VALUE_BYTES: usize = 16 << 10;
/// Why a value that was pasted did not go in.
const SEVERAL_LINES: &str = "A value is one line, and what you pasted has several.";
const VALUE_TOO_LONG: &str = "What you pasted is too long: a value has room for 16 KB.";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextField {
    pub(super) value: String,
    pub(super) cursor: usize,
    pub(super) anchor: usize,
    pub(super) composing: String,
    pub(super) composing_cursor: usize,
    pub(super) dragging: bool,
    chosen: Chosen,
    scrolled: Scrolled,
    /// Kept aside, so that a form of many fields stays small.
    history: Box<History>,
}

/// A field's text, and where its cursor and selection were.
#[derive(Clone, Debug)]
struct Step {
    value: String,
    cursor: usize,
    anchor: usize,
}

/// What Undo takes back in a field, and what Redo does again. It says
/// nothing of the text, as `Scrolled` does not: two fields that differ in
/// it alone are equal, and a copy of a field begins with none, so that a
/// text that keeps copies of its field to undo keeps no history in each.
#[derive(Default)]
struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
    run: Run,
    /// The text after the last change kept: one made from outside, which
    /// sets the value itself, ends the history.
    after: Option<String>,
}

/// How many changes a field takes back at most.
const UNDOS: usize = 100;

impl Clone for History {
    fn clone(&self) -> Self {
        History::default()
    }
}

impl std::fmt::Debug for History {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "History({}, {})", self.undo.len(), self.redo.len())
    }
}

impl PartialEq for History {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for History {}

/// Where a field began to show its text when it was last looked at, and
/// whether it had not the keys then. It says nothing of the text: two fields
/// that differ in it alone are equal.
#[derive(Clone, Debug, Default)]
struct Scrolled(std::cell::Cell<usize>, std::cell::Cell<bool>);

impl PartialEq for Scrolled {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Scrolled {}

/// What the last press took, by which the pointer goes on taking while it
/// is held. It says nothing of the text, as `Scrolled` does not.
#[derive(Clone, Copy, Debug, Default)]
enum Chosen {
    #[default]
    Place,
    /// The word of a double click.
    Word(usize, usize),
    /// The line of a triple one.
    Line(usize, usize),
}

impl PartialEq for Chosen {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Chosen {}

impl TextField {
    pub(super) fn new(value: String, select_all: bool) -> Self {
        let len = value.len();
        Self {
            value,
            cursor: len,
            anchor: if select_all { 0 } else { len },
            composing: String::new(),
            composing_cursor: 0,
            dragging: false,
            chosen: Chosen::default(),
            scrolled: Scrolled::default(),
            history: Box::default(),
        }
    }

    fn step(&self) -> Step {
        Step { value: self.value.clone(), cursor: self.cursor, anchor: self.anchor }
    }

    /// Keeps the text as it was `before` the change that made `old` at
    /// `start` of it `new`, for Undo: a letter typed after another, or
    /// deleted after another, goes with it.
    fn remember(&mut self, before: Step, start: usize, old: &str, new: &str) {
        if before.value == self.value {
            return;
        }
        let history = &mut self.history;
        let outside = history.after.as_ref().is_some_and(|after| *after != before.value);
        if outside {
            history.undo.clear();
        }
        history.redo.clear();
        let on = history.run.goes_on(start, old, new);
        if !(on && !outside && !history.undo.is_empty()) {
            if history.undo.len() >= UNDOS {
                history.undo.remove(0);
            }
            history.undo.push(before);
        }
        history.after = Some(self.value.clone());
    }

    /// Takes back the last change, or does again the last taken back.
    /// Whether the text changed. A text set from outside since then has no
    /// history left.
    pub(super) fn undo(&mut self, redo: bool) -> bool {
        let history = &mut self.history;
        if history.after.as_ref().is_some_and(|after| *after != self.value) {
            **history = History::default();
            return false;
        }
        let (from, to) = if redo { (&mut history.redo, &mut history.undo) } else { (&mut history.undo, &mut history.redo) };
        let Some(step) = from.pop() else { return false };
        to.push(Step { value: self.value.clone(), cursor: self.cursor, anchor: self.anchor });
        history.run.end();
        history.after = Some(step.value.clone());
        let len = step.value.len();
        self.value = step.value;
        self.cursor = clamp_char_boundary(&self.value, step.cursor.min(len));
        self.anchor = clamp_char_boundary(&self.value, step.anchor.min(len));
        self.clear_composing();
        true
    }

    pub(super) fn clear_composing(&mut self) {
        self.composing.clear();
        self.composing_cursor = 0;
    }

    pub(super) fn selection(&self) -> Option<(usize, usize)> {
        if self.anchor == self.cursor {
            None
        } else {
            Some((self.anchor.min(self.cursor), self.anchor.max(self.cursor)))
        }
    }

    pub(super) fn selected_text(&self) -> Option<&str> {
        let (a, b) = self.selection()?;
        Some(&self.value[a..b])
    }

    pub(super) fn select_all(&mut self) {
        self.anchor = 0;
        self.cursor = self.value.len();
    }

    pub(super) fn set_cursor(&mut self, pos: usize, extend: bool) {
        let pos = clamp_char_boundary(&self.value, pos);
        self.cursor = pos;
        if !extend {
            self.anchor = pos;
        }
    }

    pub(super) fn delete_selection(&mut self) -> bool {
        let before = self.step();
        let Some((a, b)) = self.selection() else {
            return false;
        };
        let old = self.value[a..b].to_owned();
        self.cut(a..b);
        self.remember(before, a, &old, "");
        true
    }

    /// Takes `range` out of the text, the cursor where it was.
    fn cut(&mut self, range: std::ops::Range<usize>) {
        let at = range.start;
        self.value.replace_range(range, "");
        self.cursor = at;
        self.anchor = at;
    }

    /// The value of a variable or a header, pasted, goes in whole, or not at
    /// all and with why: nobody would see that one was cut short.
    pub(super) fn paste_value(&mut self, raw: &str) -> Result<bool, &'static str> {
        let value = one_line(raw).ok_or(SEVERAL_LINES)?;
        let stays = self.value.len() - self.selection().map_or(0, |(a, b)| b - a);
        if stays + value.len() > MAX_VALUE_BYTES {
            return Err(VALUE_TOO_LONG);
        }
        Ok(self.insert_up_to(&value, true, MAX_VALUE_BYTES))
    }

    pub(super) fn insert(&mut self, raw: &str, pasted: bool) -> bool {
        self.insert_up_to(raw, pasted, MAX_FIELD_BYTES)
    }

    fn insert_up_to(&mut self, raw: &str, pasted: bool, most: usize) -> bool {
        let clean = sanitize_input(raw, pasted);
        if clean.is_empty() {
            return false;
        }
        let before = self.step();
        let (start, old) = match self.selection() {
            Some((a, b)) => (a, self.value[a..b].to_owned()),
            None => (self.cursor, String::new()),
        };
        if let Some((a, b)) = self.selection() {
            self.cut(a..b);
        }
        let room = most.saturating_sub(self.value.len());
        let cut = floor_char_boundary(&clean, room);
        if cut == 0 {
            let changed = before.value != self.value;
            self.remember(before, start, &old, "");
            return changed;
        }
        let piece = &clean[..cut];
        self.value.insert_str(self.cursor, piece);
        self.cursor += piece.len();
        self.anchor = self.cursor;
        // A paste is a change of its own, whatever its length.
        if pasted {
            self.history.run.end();
            self.remember(before, start, &old, "\n");
        } else {
            let new = self.value[start..self.cursor].to_owned();
            self.remember(before, start, &old, &new);
        }
        true
    }

    pub(super) fn backspace(&mut self, word: bool, to_start: bool) -> bool {
        if self.delete_selection() {
            return true;
        }
        if self.cursor == 0 {
            return false;
        }
        let target = if to_start {
            0
        } else if word {
            prev_word_boundary(&self.value, self.cursor)
        } else {
            prev_cluster(&self.value, self.cursor)
        };
        let (before, old) = (self.step(), self.value[target..self.cursor].to_owned());
        self.cut(target..self.cursor);
        self.remember(before, target, &old, "");
        true
    }

    pub(super) fn delete_forward(&mut self, word: bool, to_end: bool) -> bool {
        if self.delete_selection() {
            return true;
        }
        if self.cursor >= self.value.len() {
            return false;
        }
        let target = if to_end {
            self.value.len()
        } else if word {
            next_word_boundary(&self.value, self.cursor)
        } else {
            next_cluster(&self.value, self.cursor)
        };
        let (before, old) = (self.step(), self.value[self.cursor..target].to_owned());
        let at = self.cursor;
        self.cut(at..target);
        self.remember(before, at, &old, "");
        true
    }

    pub(super) fn move_left(&mut self, extend: bool, word: bool, to_start: bool) {
        if !extend
            && !word
            && !to_start
            && let Some((a, _)) = self.selection()
        {
            self.cursor = a;
            self.anchor = a;
            return;
        }
        let next = if to_start {
            0
        } else if word {
            prev_word_boundary(&self.value, self.cursor)
        } else {
            prev_cluster(&self.value, self.cursor)
        };
        self.set_cursor(next, extend);
    }

    pub(super) fn move_right(&mut self, extend: bool, word: bool, to_end: bool) {
        if !extend
            && !word
            && !to_end
            && let Some((_, b)) = self.selection()
        {
            self.cursor = b;
            self.anchor = b;
            return;
        }
        let next = if to_end {
            self.value.len()
        } else if word {
            next_word_boundary(&self.value, self.cursor)
        } else {
            next_cluster(&self.value, self.cursor)
        };
        self.set_cursor(next, extend);
    }

    /// The ends of the word at `pos`, or of what stands between two words.
    fn word_at(&self, pos: usize) -> (usize, usize) {
        if self.value.is_empty() {
            return (0, 0);
        }
        let pos = clamp_char_boundary(&self.value, pos);
        let is_word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.');
        let word_from = |at: usize| self.value[at..].chars().next().is_some_and(is_word);
        // A press on the last half letter of a word is at its end.
        let before = prev_char_boundary(&self.value, pos);
        let at = if pos == self.value.len() || !word_from(pos) && word_from(before) { before } else { pos };
        let target = word_from(at);
        let mut start = at;
        while start > 0 {
            let prev = prev_char_boundary(&self.value, start);
            let ch = self.value[prev..start].chars().next().unwrap_or(' ');
            if is_word(ch) != target {
                break;
            }
            start = prev;
        }
        let mut end = next_char_boundary(&self.value, at);
        while end < self.value.len() {
            let next = next_char_boundary(&self.value, end);
            let ch = self.value[end..next].chars().next().unwrap_or(' ');
            if is_word(ch) != target {
                break;
            }
            end = next;
        }
        (start, end)
    }

    /// The ends of the line at `pos`: of all of the text of one line.
    fn line_at(&self, pos: usize) -> (usize, usize) {
        let pos = clamp_char_boundary(&self.value, pos);
        let start = self.value[..pos].rfind('\n').map_or(0, |n| n + 1);
        (start, self.value[pos..].find('\n').map_or(self.value.len(), |n| pos + n))
    }

    /// A press at `pos`: the cursor goes there, a second one takes the word
    /// and a third the line.
    pub(super) fn press_at(&mut self, pos: usize, extend: bool, clicks: usize) {
        self.chosen = match clicks {
            0 | 1 => {
                self.set_cursor(pos, extend);
                Chosen::Place
            }
            2 => {
                (self.anchor, self.cursor) = self.word_at(pos);
                Chosen::Word(self.anchor, self.cursor)
            }
            _ => {
                (self.anchor, self.cursor) = self.line_at(pos);
                Chosen::Line(self.anchor, self.cursor)
            }
        };
    }

    /// The pointer, held since a press, is at `pos` now: what lies between
    /// is selected, by whole words after a double click and by lines after a
    /// triple one, never less than what the press took. So a hand that moves
    /// a little on a double click keeps its word.
    pub(super) fn drag_to(&mut self, pos: usize) {
        let ((from, to), (start, end)) = match self.chosen {
            Chosen::Place => return self.set_cursor(pos, true),
            Chosen::Word(from, to) => ((from, to), self.word_at(pos)),
            Chosen::Line(from, to) => ((from, to), self.line_at(pos)),
        };
        // Typed in meanwhile, it can be shorter.
        let at = |i: usize| clamp_char_boundary(&self.value, i);
        (self.anchor, self.cursor) = if start < from { (at(to), start) } else { (at(from), at(end.max(to))) };
    }
}

/// A pasted value as one line: without the end of its line, and JSON over
/// several without what stands between its words, which says the same. None
/// of anything else that has several.
fn one_line(raw: &str) -> Option<std::borrow::Cow<'_, str>> {
    let value = raw.trim_matches(['\r', '\n']);
    if !value.contains(['\r', '\n']) {
        return Some(value.into());
    }
    crate::json::parse(value)?;
    let (mut line, mut quoted, mut escaped) = (String::with_capacity(value.len()), false, false);
    for ch in value.chars() {
        if quoted || !ch.is_ascii_whitespace() {
            line.push(ch);
        }
        quoted ^= ch == '"' && !escaped;
        escaped = quoted && ch == '\\' && !escaped;
    }
    Some(line.into())
}

/// The one line that goes in a field. A paste of whole lines gives the first
/// that says anything, without the spaces around it. A part of a line keeps
/// its own, which may be needed where it goes.
fn sanitize_input(raw: &str, pasted: bool) -> String {
    let source = if pasted && raw.contains(['\r', '\n']) {
        raw.split(['\r', '\n'])
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("")
    } else {
        raw.split(['\r', '\n']).next().unwrap_or("")
    };
    let mut out = String::with_capacity(source.len());
    for ch in source.chars() {
        if ch == '\t' {
            if pasted {
                out.push(' ');
            }
        } else if !ch.is_control() {
            out.push(ch);
        }
    }
    out
}

pub(super) fn clamp_char_boundary(s: &str, idx: usize) -> usize {
    let mut i = idx.min(s.len());
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn floor_char_boundary(s: &str, max_bytes: usize) -> usize {
    clamp_char_boundary(s, max_bytes)
}

fn prev_char_boundary(s: &str, idx: usize) -> usize {
    let idx = clamp_char_boundary(s, idx);
    s[..idx].char_indices().next_back().map_or(0, |(i, _)| i)
}

fn next_char_boundary(s: &str, idx: usize) -> usize {
    let idx = clamp_char_boundary(s, idx);
    if idx >= s.len() {
        return s.len();
    }
    idx + s[idx..].chars().next().map_or(0, char::len_utf8)
}

/// Where what a person calls the character before `idx` starts: an emoji
/// joined of several is one.
fn prev_cluster(s: &str, idx: usize) -> usize {
    vt::graphemes(&s[..idx]).last().map_or(0, |cluster| idx - cluster.len())
}

fn next_cluster(s: &str, idx: usize) -> usize {
    idx + vt::graphemes(&s[idx..]).next().map_or(0, str::len)
}

fn prev_word_boundary(s: &str, idx: usize) -> usize {
    let mut pos = clamp_char_boundary(s, idx);
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    while pos > 0 {
        let prev = prev_char_boundary(s, pos);
        if is_word(s[prev..pos].chars().next().unwrap_or(' ')) {
            break;
        }
        pos = prev;
    }
    while pos > 0 {
        let prev = prev_char_boundary(s, pos);
        if !is_word(s[prev..pos].chars().next().unwrap_or(' ')) {
            break;
        }
        pos = prev;
    }
    pos
}

fn next_word_boundary(s: &str, idx: usize) -> usize {
    let mut pos = clamp_char_boundary(s, idx);
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    while pos < s.len() {
        let next = next_char_boundary(s, pos);
        if is_word(s[pos..next].chars().next().unwrap_or(' ')) {
            break;
        }
        pos = next;
    }
    while pos < s.len() {
        let next = next_char_boundary(s, pos);
        if !is_word(s[pos..next].chars().next().unwrap_or(' ')) {
            break;
        }
        pos = next;
    }
    pos
}

use super::{
    card::{Paint, filled, tint},
    glyphs::{Glyphs, Style},
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::Theme,
};
pub(super) fn visible(s: &str) -> String {
    let mut text = String::new();
    for ch in s.chars() {
        match ch {
            '\n' => text.push_str("\\n"),
            '\r' => text.push_str("\\r"),
            '\t' => text.push_str("    "),
            '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{061c}' => text.extend(ch.escape_unicode()),
            c if c.is_control() => text.extend(c.escape_default()),
            _ => text.push(ch),
        }
    }
    text
}

pub(super) fn measure(text: &str, scale: f64) -> i32 {
    (Style::Diff.wide(text) * scale).round() as i32
}

impl TextField {
    pub(super) fn paint(
        &self,
        p: &mut Paint<'_, '_>,
        theme: &Theme,
        field: Rect,
        focused: bool,
        placeholder: &str,
    ) -> Option<Rect> {
        self.paint_in(Style::Diff, p, theme, field, focused, placeholder)
    }

    pub(super) fn paint_in(
        &self,
        style: Style,
        p: &mut Paint<'_, '_>,
        theme: &Theme,
        field: Rect,
        focused: bool,
        placeholder: &str,
    ) -> Option<Rect> {
        let f = self;
        let scale = p.scale;
        let measure = |text: &str, scale: f64| (style.wide(text) * scale).round() as i32;
        let px = |n: f64| (n * scale).round() as i32;
        let chrome = &theme.chrome;
        let mut v = f.value.clone();
        v.insert_str(f.cursor, &f.composing);
        let cursor = f.cursor
            + f.composing
                .chars()
                .take(f.composing_cursor)
                .map(char::len_utf8)
                .sum::<usize>();
        if v.is_empty() {
            p.text(
                Rect {
                    x: field.x + px(if focused { 4. } else { 0. }),
                    ..field
                },
                placeholder,
                if style == Style::Diff { Style::Entry } else { style },
                Align::Start,
                chrome.secondary,
            );
        }
        // Without the keys it is read from its beginning.
        let start = if focused { f.start_in(style, field, &v, cursor, scale) } else { 0 };
        f.scrolled.1.set(!focused);
        // A caret is as high as the text, not as a tall field.
        let height = crate::between(field.height - px(14.), 0, px(style.font().0 + 5.5));
        let caret = |i: usize| Rect {
            x: field.x + measure(&v[start..i.max(start)], scale).min(field.width),
            y: field.y + (field.height - height) / 2,
            width: px(1.5).max(1),
            height,
        };
        let pos = caret(cursor);
        if focused {
            if let Some((a, b)) = f.selection().filter(|_| f.composing.is_empty()) {
                p.fill(
                    Rect {
                        width: caret(b).x - caret(a).x,
                        ..caret(a)
                    },
                    2.,
                    tint(chrome.status[1], 80),
                );
            } else {
                p.fill(pos, 0., tint(chrome.status[1], 255))
            }
        }
        // On a page that scrolls it stays inside the page, and what is
        // painted after it does too.
        let page = p.clip();
        p.marks.push(Mark::Clip(Some(page.map_or(field, |page| field.within(page)))));
        let width = measure(&v[start..], scale);
        let line = Rect {
            width: if focused || width <= field.width { width + px(5.) } else { field.width },
            ..field
        };
        p.text(line, &v[start..], style, Align::Start, chrome.label);
        p.marks.push(Mark::Clip(page));
        focused.then_some(pos)
    }
}

/// Where a text too long for its field is shown from: from where it `was`,
/// as long as the cursor is in sight then and no room is left after the
/// text. A cursor that leaves at the left is shown in the middle. `wide`
/// tells how wide the text from one place on to another is.
fn shown_from(text: &str, cursor: usize, was: usize, room: i32, mut wide: impl FnMut(usize, usize) -> i32) -> usize {
    if wide(0, text.len()) <= room {
        return 0;
    }
    let edges = edges(text);
    let mut back_from = |to: usize, room: i32| {
        if wide(0, to) <= room {
            return 0;
        }
        let at = edges[1..].partition_point(|&at| at < to && wide(at, to) > room);
        edges.get(at + 1).copied().unwrap_or(to).min(to)
    };
    let last = back_from(text.len(), room);
    let was = edges[edges.partition_point(|&at| at <= was) - 1].min(last);
    let start = if cursor < was { back_from(cursor, room / 2) } else { back_from(cursor, room).max(was) };
    start.min(last)
}

/// Where the characters of a text begin, and its end.
fn edges(text: &str) -> Vec<usize> {
    let mut edges = vec![0];
    for cluster in vt::graphemes(text) {
        edges.push(edges.last().unwrap() + cluster.len());
    }
    edges
}

impl TextField {
    /// Common single-line field behavior for search and editable names.
    /// The caller handles commands that move in a result list.
    pub(super) fn edit_key(
        &mut self,
        view: desktop::window::View,
        k: &desktop::window::Key,
    ) -> bool {
        use desktop::window::modifiers::*;
        let k = &*super::text_keys::plain(k, true);
        let shift = k.modifiers & SHIFT != 0;
        let ctrl = k.modifiers & CONTROL != 0;
        let cmd = k.modifiers & COMMAND != 0;
        let primary = cmd || cfg!(target_os = "linux") && ctrl;
        let word = k.modifiers & OPTION != 0 || cfg!(target_os = "linux") && ctrl;
        if k.composing {
            // What is composed on was told before this key, as
            // `Event::Marked`, and stays: only what came of it is typed.
            return self.insert(&k.text, false);
        }
        self.clear_composing();
        let base = k.base.to_ascii_lowercase();
        if primary {
            match base.as_str() {
                "a" | "f" if base == "a" || !shift => {
                    self.select_all();
                    return false;
                }
                // Undo, and Redo with Shift: a word at a time.
                "z" => return self.undo(shift),
                "c" | "x" => {
                    if let Some(t) = self.selected_text()
                        && view.set_pasteboard_text(t).is_ok()
                        && base == "x"
                    {
                        return self.delete_selection();
                    }
                    return false;
                }
                #[cfg(target_os = "linux")]
                "v" => {
                    view.read_paste();
                    return false;
                }
                _ => {}
            }
        }
        match k.code {
            0x33 => return self.backspace(word, cmd),
            0x75 => return self.delete_forward(word, cmd),
            0x7b => self.move_left(shift, word, cmd),
            0x7c => self.move_right(shift, word, cmd),
            0x73 => self.set_cursor(0, shift),
            0x77 => self.set_cursor(self.value.len(), shift),
            // To the ends of the text, as in every field of a Mac: here they
            // are those of its one line.
            0x7e if cmd => self.set_cursor(0, shift),
            0x7d if cmd => self.set_cursor(self.value.len(), shift),
            _ if !primary && !ctrl => return self.insert(&k.text, false),
            _ => {}
        }
        false
    }
    /// Where it shows `text` from in a field painted in `r`.
    fn start_in(&self, style: Style, r: Rect, text: &str, cursor: usize, scale: f64) -> usize {
        let room = (r.width - (7. * scale).round() as i32).max(1);
        let start = shown_from(text, cursor, self.scrolled.0.get(), room, |from, to| (style.wide(&text[from..to]) * scale).round() as i32);
        self.scrolled.0.set(start);
        start
    }

    /// Takes the pointer for a field painted in `r`: a press puts the cursor
    /// there, or takes a word or all of it, and what the pointer goes over
    /// while it is held is selected.
    pub(super) fn pointer_in(&mut self, style: Style, m: &desktop::window::Mouse, r: Rect, scale: f64) {
        use desktop::window::{MouseKind, modifiers::SHIFT};
        match m.kind {
            MouseKind::Down => {
                self.dragging = false;
                self.locate_in(style, m.x, r, scale, m.modifiers & SHIFT != 0, m.clicks);
                self.dragging = true;
            }
            MouseKind::Dragged if self.dragging => self.locate_in(style, m.x, r, scale, true, 1),
            MouseKind::Up => self.dragging = false,
            _ => {}
        }
    }

    pub(super) fn locate(&mut self, x: f64, r: Rect, scale: f64, extend: bool, clicks: usize) {
        self.locate_in(Style::Diff, x, r, scale, extend, clicks)
    }

    pub(super) fn locate_in(&mut self, style: Style, x: f64, r: Rect, scale: f64, extend: bool, clicks: usize) {
        let offset = x - r.x as f64;
        // Pressed while it had not the keys, it showed its beginning.
        if self.scrolled.1.take() && !extend {
            self.scrolled.0.set(0);
            self.cursor = 0;
        }
        let start = self.start_in(style, r, &self.value, self.cursor, scale);
        let measure = |text: &str, scale: f64| (style.wide(text) * scale).round() as i32;
        let points: Vec<usize> = edges(&self.value[start..]).iter().map(|at| start + at).collect();
        let pos = |i: usize| measure(&self.value[start..i], scale) as f64;
        let right = points
            .partition_point(|&i| pos(i) < offset)
            .min(points.len() - 1);
        let left = right.saturating_sub(1);
        let i = if offset < 0. && extend {
            prev_cluster(&self.value, start)
        } else if pos(points[right]) - offset < offset - pos(points[left]) {
            points[right]
        } else {
            points[left]
        };
        self.clear_composing();
        if extend && self.dragging { self.drag_to(i) } else { self.press_at(i, extend, clicks) }
    }
}

/// How far what is selected reaches past the two ends of a text, in points.
const SELECTION_PAD: f64 = 2.0;

/// What a field shows of its text while it is typed in: the part around the
/// cursor that fits, and where in it the caret and what is selected are, in
/// pixels from its start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Shown {
    pub text: String,
    pub caret: i32,
    pub selected: Option<(i32, i32)>,
}

impl Shown {
    /// Draws what is selected, to be behind the text, in a field whose
    /// `caret` is this at the start of its text.
    pub(super) fn behind(&self, caret: Rect, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let Some((start, end)) = self.selected else { return };
        let [r, g, b] = theme.selection;
        let behind = Rect { x: caret.x + start, width: end - start, ..caret };
        marks.push(filled(behind, 3.0, scale, [r, g, b, 0xff]));
    }

    /// Draws the caret, while nothing is selected.
    pub(super) fn caret(&self, caret: Rect, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        if self.selected.is_none() {
            let [r, g, b] = theme.cursor;
            marks.push(filled(Rect { x: caret.x + self.caret, ..caret }, 0.0, scale, [r, g, b, 0xff]));
        }
    }
}

/// Where a field's text is in the window: from `x` on, in `room` pixels, in
/// one of the App's styles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Place {
    pub x: i32,
    pub room: i32,
    pub style: Style,
}

impl TextField {
    /// What it shows at `place`, with what an input method composes at the
    /// cursor, and how many characters of that are before its own cursor.
    pub(super) fn shown(&self, glyphs: &mut Glyphs, place: Place, (composing, before): (&str, usize)) -> Shown {
        let mut text = self.value.clone();
        text.insert_str(self.cursor, composing);
        let cursor = self.cursor + composing.chars().take(before).map(char::len_utf8).sum::<usize>();
        let (start, end) = self.span(glyphs, place, &text, cursor);
        let cut = if end < text.len() { "\u{2026}" } else { "" };
        let shown = part(&text, start, end) + cut;
        let (pad, half) = ((SELECTION_PAD * glyphs.scale).round() as i32, (0.5 * glyphs.scale).round() as i32);
        let whole = glyphs.measured(&shown, place.style).min(place.room);
        let mut x = |at: usize| glyphs.measured(&part(&text, start, crate::between(at, start, end)), place.style).min(place.room);
        let selected = self.selection().filter(|_| composing.is_empty());
        Shown {
            // Between two letters, not on the one after it.
            caret: x(cursor) - if (1..text.len()).contains(&cursor) { half } else { 0 },
            // What is cut off at an end stands behind its ellipsis.
            selected: selected.map(|(a, b)| {
                let (from, to) = (if a <= start { 0 } else { x(a) }, if b > end { whole } else { x(b) });
                (from - if a == 0 { pad } else { 0 }, to + if b == text.len() { pad } else { 0 })
            }),
            text: shown,
        }
    }

    /// The part of `text` it shows at `place`, with room for an ellipsis
    /// where it is cut.
    fn span(&self, glyphs: &mut Glyphs, place: Place, text: &str, cursor: usize) -> (usize, usize) {
        let ellipsis = glyphs.measured("\u{2026}", place.style);
        let mut wide = |from: usize, to: usize| {
            glyphs.measured(&part(text, from, to), place.style) + if to < text.len() { ellipsis } else { 0 }
        };
        let start = shown_from(text, cursor, self.scrolled.0.get(), place.room, &mut wide);
        self.scrolled.0.set(start);
        if wide(start, text.len()) <= place.room {
            return (start, text.len());
        }
        let edges = edges(text);
        let after = edges.partition_point(|&at| at <= start || wide(start, at) <= place.room);
        (start, edges[after - 1])
    }

    /// Takes the mouse at `place` in a `field` of the window. Whether the
    /// field changed.
    pub(super) fn mouse(&mut self, glyphs: &mut Glyphs, place: Place, field: Rect, mouse: &desktop::window::Mouse) -> bool {
        use desktop::window::{MouseKind, modifiers::SHIFT};
        let extend = match mouse.kind {
            MouseKind::Down if mouse.button == 0 && field.contains(mouse.x, mouse.y) => {
                self.dragging = true;
                mouse.modifiers & SHIFT != 0
            }
            MouseKind::Dragged if self.dragging => true,
            MouseKind::Up => {
                self.dragging = false;
                return false;
            }
            _ => return false,
        };
        let (start, _) = self.span(glyphs, place, &self.value, self.cursor);
        let edges: Vec<usize> = edges(&self.value[start..]).iter().map(|at| start + at).collect();
        let mut x = |edge: usize| f64::from(glyphs.measured(&part(&self.value, start, edge), place.style));
        let at = mouse.x - f64::from(place.x);
        let right = edges.partition_point(|&edge| x(edge) < at).min(edges.len() - 1);
        let left = right.saturating_sub(1);
        let nearest = if x(edges[right]) - at < at - x(edges[left]) { right } else { left };
        match mouse.kind {
            // On into what is cut off there.
            MouseKind::Dragged if at < 0. => self.drag_to(prev_cluster(&self.value, start)),
            MouseKind::Dragged => self.drag_to(edges[nearest]),
            _ => self.press_at(edges[nearest], extend, mouse.clicks),
        }
        true
    }

    /// How tests read the cursor and the selection, where the cursor is not
    /// simply after the text.
    pub(super) fn describe(&self) -> String {
        match self.selection() {
            Some((start, end)) => format!(" selected@{start}-{end}"),
            None if self.cursor < self.value.len() => format!(" caret@{}", self.cursor),
            None => String::new(),
        }
    }

    pub(super) fn all_selected(&self) -> bool {
        self.selection() == Some((0, self.value.len()))
    }
}

/// `text` from `start`, where an ellipsis stands for what is before it, to
/// `end`.
fn part(text: &str, start: usize, end: usize) -> String {
    let before = if start > 0 { "\u{2026}" } else { "" };
    format!("{before}{}", &text[start..end])
}

#[cfg(test)]
mod tests {
    use super::*;
    use desktop::window::{Mouse, MouseKind};

    fn glyphs() -> Glyphs {
        Glyphs::new(desktop::font::Font::monospaced(13.).unwrap(), 2.)
    }

    #[test]
    fn a_pasted_value_goes_in_whole_or_not_at_all() {
        let mut field = TextField::new("sk-0000".into(), true);
        assert_eq!(field.paste_value("sk-1234\r\n"), Ok(true));
        assert_eq!(field.value, "sk-1234");
        // JSON over several lines is the same in one, number by number and
        // word by word.
        field.select_all();
        assert_eq!(field.paste_value("{\n  \"id\": 12345678901234567890,\r\n\t\"key\": \"a  \\\"b\\\\\",\n  \"on\": [1, 2]\n}\n"), Ok(true));
        let json = r#"{"id":12345678901234567890,"key":"a  \"b\\","on":[1,2]}"#;
        assert_eq!(field.value, json);
        field.select_all();
        for several in ["-----BEGIN KEY-----\nMIIE\n-----END KEY-----\n", "first\nsecond", "{\n\"cut\": \"sho", "a\rb"] {
            assert_eq!(field.paste_value(several), Err(SEVERAL_LINES), "{several:?}");
            assert_eq!((field.value.as_str(), field.selected_text()), (json, Some(json)));
        }
        let long = "x".repeat(MAX_VALUE_BYTES);
        assert_eq!((field.paste_value(&long), field.value.len()), (Ok(true), MAX_VALUE_BYTES));
        assert_eq!((field.paste_value("y"), field.value.len()), (Err(VALUE_TOO_LONG), MAX_VALUE_BYTES));
        field.select_all();
        assert_eq!((field.paste_value("y"), field.value.as_str()), (Ok(true), "y"));
    }

    const LONG: &str = "/opt/homebrew/bin/çalıştır new-session 👩🏽‍💻 -A -s main --folder ~/Developer";

    /// What stood under a field on a page that scrolls ran over the page's
    /// edge, and so did the field's own words.
    #[test]
    fn a_field_on_a_page_that_scrolls_is_kept_in_it_with_all_that_is_painted_after() {
        let field = TextField::new("main".into(), false);
        let at = Rect { x: 10, y: 10, width: 200, height: 40 };
        let clips = |page: Option<Rect>| {
            let mut marks: Vec<_> = page.map(|page| Mark::Clip(Some(page))).into_iter().collect();
            field.paint(&mut Paint { marks: &mut marks, scale: 1. }, &super::super::theme::DARK, at, false, "");
            marks.iter().filter_map(|mark| if let Mark::Clip(clip) = mark { Some(*clip) } else { None }).collect::<Vec<_>>()
        };
        assert_eq!(clips(None), [Some(at), None]);
        let page = Rect { x: 0, y: 30, width: 300, height: 400 };
        assert_eq!(clips(Some(page)), [Some(page), Some(Rect { y: 30, height: 20, ..at }), Some(page)]);
    }

    fn place(room: i32) -> Place {
        Place { x: 40, room, style: Style::Heading }
    }

    #[test]
    fn a_field_without_the_keys_shows_its_beginning_and_a_press_finds_its_place_there() {
        let r = Rect { x: 100, y: 0, width: 300, height: 56 };
        let shows = |field: &TextField, focused: bool| {
            let mut marks = Vec::new();
            let mut p = Paint { marks: &mut marks, scale: 2. };
            field.paint_in(Style::Mono, &mut p, &crate::app::theme::DARK, r, focused, "");
            marks.iter().find_map(|m| if let Mark::Label { text, .. } = m { Some(text.to_string()) } else { None }).unwrap()
        };
        let mut field = TextField::new(LONG.into(), false);
        // Its cursor is at its end, which it shows only while it is typed in.
        assert!(LONG.ends_with(&shows(&field, true)) && shows(&field, true) != LONG);
        assert!(shows(&field, false).starts_with("/opt/homebrew"));
        // Pressed at its left edge, the cursor is before what stands there.
        field.locate_in(Style::Mono, f64::from(r.x + 2), r, 2., false, 1);
        assert_eq!(field.cursor, 0);
        assert!(shows(&field, true).starts_with("/opt/homebrew"));
        // Pressed again while it has the keys: at what it shows then.
        field.set_cursor(LONG.len(), false);
        shows(&field, true);
        field.locate_in(Style::Mono, f64::from(r.x + 2), r, 2., false, 1);
        assert!(field.cursor > 20, "{}", field.cursor);
    }

    #[test]
    fn a_word_or_a_line_taken_by_clicks_stays_taken_while_the_pointer_is_held() {
        let r = Rect { x: 0, y: 0, width: 900, height: 56 };
        let mut field = TextField::new("cut the web-view.rs now".into(), false);
        // Over the letter `n` letters in, in letters of one width.
        let at = |n: f64| Style::Mono.wide("n") * 2. * n;
        let held = |field: &mut TextField, clicks: usize, from: f64, to: &[f64]| {
            field.dragging = false;
            field.locate_in(Style::Mono, at(from), r, 2., false, clicks);
            field.dragging = true;
            for &to in to {
                field.locate_in(Style::Mono, at(to), r, 2., true, 1);
            }
            field.selected_text().unwrap_or_default().to_owned()
        };
        // On its last half letter too it is the word, not the blank after it.
        for (from, to) in [(5.5, 5.5), (5.5, 5.7), (5.5, 4.2), (4.1, 6.9), (6.8, 6.8), (6.8, 5.1)] {
            assert_eq!(held(&mut field, 2, from, &[to]), "the", "{from} to {to}");
        }
        // On by whole words at either side, and back.
        assert_eq!(held(&mut field, 2, 5.5, &[9.2]), "the web-view.rs");
        assert_eq!(held(&mut field, 2, 5.5, &[9.2, 1.2]), "cut the");
        assert_eq!(held(&mut field, 2, 5.5, &[9.2, 1.2, 4.8]), "the");
        // After three clicks all of it stays, after one it goes by letters.
        assert_eq!(held(&mut field, 3, 5.5, &[9.2]), "cut the web-view.rs now");
        assert_eq!(held(&mut field, 1, 5., &[9.]), "he w");
        // Written over meanwhile, it ends where the text does.
        assert_eq!(held(&mut field, 2, 20.5, &[]), "now");
        field.insert("\u{fc}\u{fc}", false);
        field.set_cursor(0, false);
        field.delete_forward(false, true);
        field.insert("\u{fc}\u{fc}", false);
        field.drag_to(0);
        assert!(field.value.is_char_boundary(field.anchor) && field.value.is_char_boundary(field.cursor));
    }

    #[test]
    fn a_field_shows_the_part_of_its_text_around_the_cursor() {
        let mut glyphs = glyphs();
        let whole = glyphs.measured(LONG, Style::Heading);
        let ellipsis = glyphs.measured("…", Style::Heading);
        let mut field = TextField::new(LONG.into(), false);
        // All of it where it fits, and its end, as a label cut at its
        // start, where the cursor is after it.
        let all = field.shown(&mut glyphs, place(whole), ("", 0));
        assert_eq!((all.text.as_str(), all.caret, all.selected), (LONG, whole, None));
        for room in [whole - 1, whole / 2, whole / 5] {
            let end = field.shown(&mut glyphs, place(room), ("", 0));
            let rest = end.text.strip_prefix('…').expect("cut at its start");
            assert!(LONG.ends_with(rest) && !rest.is_empty() && end.caret <= room, "{end:?} in {room}");
            // It is the longest end that fits.
            let before = LONG[..LONG.len() - rest.len()].chars().next_back().unwrap();
            assert!(before == '\u{200d}' || glyphs.measured(&format!("…{before}{rest}"), Style::Heading) > room, "{end:?} in {room}");
        }
        // Wherever the cursor goes it is in sight, between what is around
        // it, and what shows fits with the ellipses that cut it.
        let room = whole / 4;
        for forth in [false, true] {
            let mut stops = edges(LONG);
            if !forth {
                stops.reverse();
            }
            let mut before: Option<Shown> = None;
            for at in stops {
                field.set_cursor(at, false);
                let shown = field.shown(&mut glyphs, place(room), ("", 0));
                assert!(glyphs.measured(&shown.text, Style::Heading) <= room, "{at}: {shown:?}");
                let (first, last) = (shown.text.strip_prefix('…'), shown.text.strip_suffix('…'));
                assert!(at > 0 || first.is_none(), "{shown:?}");
                assert!(at < LONG.len() || last.is_none(), "{shown:?}");
                let text = shown.text.trim_matches('…');
                let start = LONG.find(text).unwrap();
                assert!((start..=start + text.len()).contains(&at), "{at}: {shown:?}");
                let head = if first.is_some() { "…" } else { "" }.to_string() + &LONG[start..at];
                let inside = i32::from(at > 0 && at < LONG.len());
                assert_eq!(shown.caret, glyphs.measured(&head, Style::Heading) - inside, "{at}: {shown:?}");
                // The text stays where it is while the cursor goes through
                // it, and moves on once the cursor is at its edge.
                if let Some(before) = before.filter(|before| before.text != shown.text) {
                    let edge = if forth { before.caret > room - 3 * ellipsis } else { before.caret <= ellipsis };
                    assert!(edge, "{at}: {before:?} {shown:?}");
                }
                before = Some(shown);
            }
        }
        // What is selected reaches from edge to edge of what shows.
        field.set_cursor(0, false);
        field.set_cursor(LONG.len(), true);
        let shown = field.shown(&mut glyphs, place(room), ("", 0));
        assert_eq!(shown.selected, Some((-4, shown.caret + 4)));
        field.set_cursor(LONG.len(), false);
        field.set_cursor(0, true);
        let shown = field.shown(&mut glyphs, place(room), ("", 0));
        assert!(shown.text.starts_with("/opt/") && shown.text.ends_with('…'), "{shown:?}");
        assert_eq!(shown.selected, Some((-4, glyphs.measured(&shown.text, Style::Heading) + 4)));
        // Inside the text it ends where the next letter begins.
        field.set_cursor("/opt".len(), false);
        field.set_cursor("/opt/home".len(), true);
        let shown = field.shown(&mut glyphs, place(whole), ("", 0));
        assert_eq!(shown.selected, Some((glyphs.measured("/opt", Style::Heading), glyphs.measured("/opt/home", Style::Heading))));
    }

    #[test]
    fn a_paste_keeps_the_spaces_of_part_of_a_line_and_not_those_around_a_whole_one() {
        let mut field = TextField::new("zsh".into(), false);
        field.insert(" -l", true);
        assert_eq!(field.value, "zsh -l");
        field.select_all();
        field.insert("\n\t npm run dev  \n npm test\n", true);
        assert_eq!(field.value, "npm run dev");
    }

    #[test]
    fn undo_takes_back_a_word_at_a_time_and_never_a_text_set_from_outside() {
        let mut field = TextField::default();
        for letter in vt::graphemes("open the 👩🏽‍💻 door") {
            field.insert(letter, false);
        }
        field.backspace(false, false);
        field.backspace(false, false);
        assert_eq!(field.value, "open the 👩🏽‍💻 do");
        // What was deleted comes back together, then each word.
        assert!(field.undo(false));
        assert_eq!(field.value, "open the 👩🏽‍💻 door");
        assert!(field.undo(false));
        assert_eq!(field.value, "open the 👩🏽‍💻");
        assert!(field.undo(false) && field.undo(false));
        assert_eq!(field.value, "open");
        assert!(field.undo(true));
        assert_eq!((field.value.as_str(), field.cursor), ("open the", 8));
        // A paste is one, and a change after an undo leaves nothing to redo.
        field.insert("\n  quick \n", true);
        assert_eq!(field.value, "open thequick");
        assert!(field.undo(false));
        assert_eq!(field.value, "open the");
        field.insert("!", false);
        assert!(!field.undo(true));
        assert_eq!(field.value, "open the!");
        // A text set from outside is not undone into what was before it.
        field.value = "elsewhere".into();
        field.cursor = 9;
        assert!(!field.undo(false));
        assert_eq!(field.value, "elsewhere");
        // A copy of a field keeps no history of its own.
        field.insert("s", false);
        let mut copy = field.clone();
        assert!(!copy.undo(false) && field.undo(false));
        assert_eq!((copy.value.as_str(), field.value.as_str()), ("elsewheres", "elsewhere"));
    }

    #[test]
    fn a_joined_emoji_is_one_character_to_move_over_and_to_delete() {
        let text = "a👩🏽‍💻e\u{301}b";
        let mut field = TextField::new(text.into(), false);
        for at in ["a👩🏽‍💻e\u{301}".len(), "a👩🏽‍💻".len(), 1, 0] {
            field.move_left(false, false, false);
            assert_eq!(field.cursor, at);
        }
        for at in [1, "a👩🏽‍💻".len()] {
            field.move_right(false, false, false);
            assert_eq!(field.cursor, at);
        }
        field.delete_forward(false, false);
        assert_eq!(field.value, "a👩🏽‍💻b");
        field.backspace(false, false);
        assert_eq!((field.value.as_str(), field.cursor), ("ab", 1));
    }

    #[test]
    fn what_an_input_method_composes_is_at_the_cursor() {
        let mut glyphs = glyphs();
        let mut field = TextField::new("web server".into(), false);
        field.set_cursor(3, false);
        let shown = field.shown(&mut glyphs, place(2000), ("にほ", 1));
        assert_eq!((shown.text.as_str(), shown.selected), ("webにほ server", None));
        assert_eq!(shown.caret, glyphs.measured("webに", Style::Heading) - 1);
    }

    #[test]
    fn the_mouse_puts_the_cursor_where_the_text_shows_it() {
        let mut glyphs = glyphs();
        let field_at = Rect { x: 30, y: 10, width: 500, height: 60 };
        let mouse = |kind, x: i32, clicks| Mouse { kind, button: 0, x: f64::from(x), y: 30., modifiers: 0, clicks };
        let text = "web 👩🏽‍💻 server";
        let mut field = TextField::new(text.into(), true);
        let mut at = 0;
        for cluster in std::iter::once("").chain(vt::graphemes(text)) {
            at += cluster.len();
            let x = 40 + glyphs.measured(&text[..at], Style::Heading);
            assert!(field.mouse(&mut glyphs, place(400), field_at, &mouse(MouseKind::Down, x, 1)));
            assert_eq!((field.cursor, field.selection()), (at, None));
        }
        // Two clicks take a word, three all of it, and a drag what it goes
        // over, also outside the field.
        assert!(field.mouse(&mut glyphs, place(400), field_at, &mouse(MouseKind::Down, 60, 2)));
        assert_eq!(field.selected_text(), Some("web"));
        assert!(field.mouse(&mut glyphs, place(400), field_at, &mouse(MouseKind::Down, 60, 3)));
        assert_eq!(field.selected_text(), Some(text));
        assert!(field.mouse(&mut glyphs, place(400), field_at, &mouse(MouseKind::Down, 41, 1)));
        assert!(field.mouse(&mut glyphs, place(400), field_at, &mouse(MouseKind::Dragged, 900, 1)));
        assert_eq!(field.selected_text(), Some(text));
        assert!(!field.mouse(&mut glyphs, place(400), field_at, &mouse(MouseKind::Up, 900, 1)));
        // Let go of, or pressed elsewhere, it follows the pointer no more.
        assert!(!field.mouse(&mut glyphs, place(400), field_at, &mouse(MouseKind::Dragged, 41, 1)));
        assert!(!field.mouse(&mut glyphs, place(400), field_at, &mouse(MouseKind::Down, 4, 1)));
        assert_eq!(field.selected_text(), Some(text));
    }
}

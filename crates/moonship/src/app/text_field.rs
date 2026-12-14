//! Single-line editing shared by computer setup and workspace search.
const MAX_FIELD_BYTES: usize = 4096;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TextField {
    pub(super) value: String,
    pub(super) cursor: usize,
    pub(super) anchor: usize,
    pub(super) composing: String,
    pub(super) composing_cursor: usize,
    pub(super) dragging: bool,
}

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
        }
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
        let Some((a, b)) = self.selection() else {
            return false;
        };
        self.value.replace_range(a..b, "");
        self.cursor = a;
        self.anchor = a;
        true
    }

    pub(super) fn insert(&mut self, raw: &str, pasted: bool) -> bool {
        let clean = sanitize_input(raw, pasted);
        if clean.is_empty() {
            return false;
        }
        self.delete_selection();
        let room = MAX_FIELD_BYTES.saturating_sub(self.value.len());
        let cut = floor_char_boundary(&clean, room);
        if cut == 0 {
            return false;
        }
        let piece = &clean[..cut];
        self.value.insert_str(self.cursor, piece);
        self.cursor += piece.len();
        self.anchor = self.cursor;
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
            prev_char_boundary(&self.value, self.cursor)
        };
        self.value.replace_range(target..self.cursor, "");
        self.cursor = target;
        self.anchor = target;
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
            next_char_boundary(&self.value, self.cursor)
        };
        self.value.replace_range(self.cursor..target, "");
        self.anchor = self.cursor;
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
            prev_char_boundary(&self.value, self.cursor)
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
            next_char_boundary(&self.value, self.cursor)
        };
        self.set_cursor(next, extend);
    }

    pub(super) fn select_word_at(&mut self, pos: usize) {
        if self.value.is_empty() {
            self.cursor = 0;
            self.anchor = 0;
            return;
        }
        let pos = clamp_char_boundary(&self.value, pos);
        let at = if pos == self.value.len() {
            prev_char_boundary(&self.value, pos)
        } else {
            pos
        };
        let is_word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.');
        let target = self.value[at..].chars().next().is_some_and(is_word);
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
        self.anchor = start;
        self.cursor = end;
    }
}

fn sanitize_input(raw: &str, pasted: bool) -> String {
    let source = if pasted {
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
    card::{Paint, tint},
    glyphs::Style,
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

thread_local! {
    static MONO:Option<desktop::font::Font>=desktop::font::Font::monospaced(Style::Diff.font().0).ok();
}
pub(super) fn measure(text: &str, scale: f64) -> i32 {
    if text.is_empty() {
        return 0;
    }
    let w = MONO.with(|f| {
        f.as_ref()
            .and_then(|f| f.line(text))
            .map_or_else(|| text.chars().count() as f64 * 7.6, |l| l.bounds().0)
    });
    (w * scale).round() as i32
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
        let f = self;
        let scale = p.scale;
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
                Style::Entry,
                Align::Start,
                chrome.secondary,
            );
        }
        let start = first_visible(&v, cursor, field, scale);
        let caret = |i: usize| Rect {
            x: field.x + measure(&v[start..i.max(start)], scale).min(field.width),
            y: field.y + px(7.),
            width: px(1.5).max(1),
            height: (field.height - px(14.)).max(0),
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
        p.marks.push(Mark::Clip(Some(field)));
        let line = Rect {
            width: measure(&v[start..], scale) + px(5.),
            ..field
        };
        p.text(line, &v[start..], Style::Diff, Align::Start, chrome.label);
        p.marks.push(Mark::Clip(None));
        focused.then_some(pos)
    }
}

fn first_visible(v: &str, cursor: usize, field: Rect, scale: f64) -> usize {
    let px = |n: f64| (n * scale).round() as i32;
    let mut start = 0;
    let room = (field.width - px(7.)).max(1);
    if measure(&v[..cursor], scale) > room {
        let mut at = Vec::new();
        let mut end = cursor;
        for g in vt::graphemes(&v[..cursor]) {
            at.push(cursor - end);
            end -= g.len();
        }
        at.push(cursor);
        let n = at.partition_point(|&i| measure(&v[i..cursor], scale) > room);
        start = at.get(n).copied().unwrap_or(cursor);
    }

    start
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
        let shift = k.modifiers & SHIFT != 0;
        let ctrl = k.modifiers & CONTROL != 0;
        let cmd = k.modifiers & COMMAND != 0;
        let primary = cmd || cfg!(target_os = "linux") && ctrl;
        let word = k.modifiers & OPTION != 0 || cfg!(target_os = "linux") && ctrl;
        if k.composing {
            self.clear_composing();
            return self.insert(&k.text, false);
        }
        let base = k.base.to_ascii_lowercase();
        if primary {
            match base.as_str() {
                "a" | "f" => {
                    self.select_all();
                    return false;
                }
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
            _ if !primary && !ctrl => {
                self.clear_composing();
                return self.insert(&k.text, false);
            }
            _ => {}
        }
        false
    }
    pub(super) fn locate(&mut self, x: f64, r: Rect, scale: f64, extend: bool, clicks: usize) {
        let offset = x - r.x as f64;
        let start = first_visible(&self.value, self.cursor, r, scale);
        let mut points = vec![start];
        for g in vt::graphemes(&self.value[start..]) {
            points.push(points.last().unwrap() + g.len());
        }
        let pos = |i: usize| measure(&self.value[start..i], scale) as f64;
        let right = points
            .partition_point(|&i| pos(i) < offset)
            .min(points.len() - 1);
        let left = right.saturating_sub(1);
        let i = if pos(points[right]) - offset < offset - pos(points[left]) {
            points[right]
        } else {
            points[left]
        };
        self.clear_composing();
        match clicks {
            3.. => self.select_all(),
            2 => self.select_word_at(i),
            _ => self.set_cursor(i, extend),
        }
    }
}

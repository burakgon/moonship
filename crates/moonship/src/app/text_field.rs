//! Single-line editing shared by computer setup and workspace search.
const MAX_FIELD_BYTES: usize = 4096;

#[derive(Clone, Debug, PartialEq, Eq)]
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
        raw.split(['\r', '\n']).map(str::trim).find(|line| !line.is_empty()).unwrap_or("")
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

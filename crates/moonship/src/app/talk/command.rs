//! A command as one reads it in the chat: its programs, what is quoted in it,
//! its variables and its comments each in their colour, and every script that
//! stands in it in the colours of its own kind. The shell is read as far as
//! that needs. A command that does not read cleanly has the colours each line
//! of it would have in a file, and no script.

use super::embedded;
use super::text::{self, Ink, Pieces};
use crate::app::{
    card::Paint,
    files::syntax::{self, Tone},
    glyphs::Style,
    renderer::Align,
    sidebar::Rect,
    theme::Theme,
};
use std::ops::Range;

/// Text out of a command, with where each of its letters was written there.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mapped {
    pub text: String,
    at: Vec<usize>,
    end: usize,
}

impl Mapped {
    /// A whole text, each line of it ending with a line feed alone.
    fn whole(text: &str) -> Mapped {
        let mut whole = Mapped::default();
        for (at, c) in text.char_indices() {
            match c {
                '\r' if text[at + 1..].starts_with('\n') => {}
                '\n' if text[..at].ends_with('\r') => whole.push(c, at - 1, at + 1),
                _ => whole.push(c, at, at + c.len_utf8()),
            }
        }
        whole
    }

    fn push(&mut self, c: char, from: usize, to: usize) {
        self.text.push(c);
        self.at.extend(std::iter::repeat_n(from, c.len_utf8()));
        self.end = to;
    }

    /// The same words as they stand from `from` on.
    fn add(&mut self, words: &str, from: usize) {
        for (k, c) in words.char_indices() {
            self.push(c, from + k, from + k + c.len_utf8());
        }
    }

    /// A part of a text, as it stands there.
    pub fn of(text: &str, part: Range<usize>) -> Mapped {
        let mut of = Mapped { end: part.end, ..Mapped::default() };
        of.add(&text[part.clone()], part.start);
        of
    }

    /// Where a part of it was written.
    pub fn place(&self, part: Range<usize>) -> Range<usize> {
        let end = self.at.get(part.end).copied().unwrap_or(self.end);
        self.at.get(part.start).copied().unwrap_or(self.end)..end
    }

    /// It without its first `n` bytes.
    pub fn after(mut self, n: usize) -> Mapped {
        self.text.drain(..n);
        self.at.drain(..n);
        self
    }

    /// The same, whose place is told in `outer`, told by where that was
    /// written itself.
    pub fn out_of(mut self, outer: &Mapped) -> Mapped {
        let written = |at: usize| outer.at.get(at).copied().unwrap_or(outer.end);
        self.at.iter_mut().for_each(|at| *at = written(*at));
        self.end = written(self.end);
        self
    }
}

/// A word of a command: what it says to the program.
#[derive(Debug, Clone, Default)]
pub struct Word {
    pub said: Mapped,
    /// Some of its letters are not the ones that were written, as in `$'\x41'`.
    pub unsure: bool,
}

/// Lines a command is given in the text itself, up to one that says `until`.
#[derive(Debug, Clone)]
pub struct Fed {
    pub until: String,
    /// They are what it reads.
    pub read: bool,
    pub lines: Range<usize>,
}

/// One command, without what is set before it.
#[derive(Debug, Clone, Default)]
pub struct Command {
    pub words: Vec<Word>,
    pub fed: Vec<Fed>,
    /// The words it is given to read, `<<<`.
    pub given: Option<Word>,
    /// The file that what it prints goes to.
    pub into: Option<String>,
}

/// Words of the shell itself, after which a command begins as anew.
const SHELLS_OWN: [&str; 12] = ["if", "then", "elif", "else", "fi", "do", "done", "while", "until", "!", "{", "}"];

/// How many deep commands in commands are read.
const DEEPEST: usize = 24;

/// More than this of a command is not read: it is shown in one colour.
const LONGEST: usize = 256 << 10;

#[derive(Default)]
struct Reader<'a> {
    s: &'a str,
    at: usize,
    deep: usize,
    commands: Vec<Command>,
    /// What the lines to come are given to: which command, what ends them,
    /// whether tabs before that count for nothing, and whether they are read.
    waits: Vec<(usize, String, bool, bool)>,
    marks: Marks,
}

/// The parts of a text that have a colour, the later over the earlier.
type Marks = Vec<(Range<usize>, Tone)>;

/// The commands in a text, those in others behind these, and its colours.
fn read(text: &str) -> Option<(Vec<Command>, Marks)> {
    let mut reader = Reader { s: text, ..Reader::default() };
    reader.list(None)?;
    reader.lines();
    Some((reader.commands, reader.marks))
}

/// Whether words set something: `FAST=1`, `path+=`, `list[2]=`.
fn sets(words: &str) -> bool {
    let name = words.bytes().take_while(|c| c.is_ascii_alphanumeric() || *c == b'_').count();
    let rest = words[name..].strip_prefix('[').and_then(|rest| rest.split_once(']')).map_or(&words[name..], |(_, rest)| rest);
    name > 0 && !words.as_bytes()[0].is_ascii_digit() && (rest.starts_with('=') || rest.starts_with("+="))
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a str {
        &self.s[self.at..]
    }

    fn next(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn takes(&mut self, what: &str) -> bool {
        let takes = self.rest().starts_with(what);
        self.at += if takes { what.len() } else { 0 };
        takes
    }

    /// A part whose colour lies under those of what is in it.
    fn marked(&mut self, tone: Tone, reads: impl FnOnce(&mut Self) -> Option<()>) -> Option<()> {
        let (from, k) = (self.at, self.marks.len());
        self.marks.push((from..from, tone));
        self.within(reads)?;
        self.marks[k].0.end = self.at;
        Some(())
    }

    /// Reads what is in another, not deeper than anybody writes it.
    fn within(&mut self, reads: impl FnOnce(&mut Self) -> Option<()>) -> Option<()> {
        self.deep += 1;
        if self.deep > DEEPEST {
            return None;
        }
        reads(self)?;
        self.deep -= 1;
        Some(())
    }

    /// Past blanks, a comment, and a line's end that does not count.
    fn blanks(&mut self) {
        loop {
            match self.next() {
                Some(' ' | '\t' | '\r') => self.at += 1,
                Some('\\') if self.rest().starts_with("\\\n") => self.at += 2,
                Some('#') => {
                    let end = self.rest().find('\n').map_or(self.s.len(), |n| self.at + n);
                    self.marks.push((self.at..end, Tone::Comment));
                    self.at = end;
                }
                _ => return,
            }
        }
    }

    /// The lines that commands before this line's end were given.
    fn lines(&mut self) {
        for (of, until, tabs, read) in std::mem::take(&mut self.waits) {
            let (from, mut at, mut end) = (self.at, self.at, self.s.len());
            while at < self.s.len() {
                let stop = self.s[at..].find('\n').map_or(self.s.len(), |n| at + n);
                let line = &self.s[at..stop];
                if (if tabs { line.trim_start_matches('\t') } else { line }) == until {
                    end = at;
                    at = (stop + 1).min(self.s.len());
                    break;
                }
                at = (stop + 1).min(self.s.len());
            }
            self.marks.push((from..end, Tone::Value));
            self.commands[of].fed.push(Fed { until, read, lines: from..end });
            self.at = at;
        }
    }

    /// Commands one after the other, up to `close` or the end.
    fn list(&mut self, close: Option<char>) -> Option<()> {
        // Whether one stands before this, and whether one has to follow.
        let (mut before, mut needs) = (false, false);
        loop {
            self.blanks();
            let c = self.next();
            if c == close {
                self.at += c.map_or(0, char::len_utf8);
                return (!needs).then_some(());
            }
            match c? {
                '\n' => {
                    self.at += 1;
                    self.lines();
                    before = false;
                }
                c @ (';' | '&' | '|') if !self.rest().starts_with("&>") => {
                    if !before {
                        return None;
                    }
                    self.at += 1;
                    let two = match c {
                        '|' => self.takes("|") || self.takes("&"),
                        '&' => self.takes("&"),
                        // The end of a case, which is not read.
                        _ if self.takes(";") => return None,
                        _ => false,
                    };
                    (before, needs) = (false, c == '|' || two);
                }
                ')' => return None,
                _ => {
                    self.command()?;
                    (before, needs) = (true, false);
                }
            }
        }
    }

    fn command(&mut self) -> Option<()> {
        let n = self.commands.len();
        self.commands.push(Command::default());
        // The next word is a program's name, or one of the shell's own.
        let mut first = true;
        loop {
            self.blanks();
            let (from, rest) = (self.at, self.rest());
            match self.next() {
                None | Some('\n' | ';' | '|' | ')') => return Some(()),
                Some('&') if !rest.starts_with("&>") => return Some(()),
                Some('(') if rest.starts_with("((") && self.commands[n].words.iter().all(|word| word.said.text == "for") => {
                    self.at += 2;
                    self.within(Self::sum)?;
                    first = false;
                    continue;
                }
                // A shell of its own, or the name of what is written next.
                Some('(') if first => {
                    self.at += 1;
                    self.within(|reader| reader.list(Some(')')))?;
                    first = false;
                    continue;
                }
                Some('(') if self.commands[n].words.len() == 1 => {
                    self.at += 1;
                    self.blanks();
                    if !self.takes(")") {
                        return None;
                    }
                    self.commands[n].words.clear();
                    first = true;
                    continue;
                }
                Some('(') => return None,
                _ => {}
            }
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            if rest[digits..].starts_with(['<', '>']) || rest.starts_with("&>") {
                self.at += digits;
                self.turned(n, rest[..digits].parse().ok())?;
                continue;
            }
            let word = self.word()?;
            let raw = &self.s[from..self.at];
            if !first {
                if raw == "in" && self.commands[n].words.first().is_some_and(|word| word.said.text == "for") {
                    self.marks.push((from..self.at, Tone::Keyword));
                }
                self.commands[n].words.push(word);
                continue;
            }
            match raw {
                _ if sets(raw) => {}
                "case" => return None,
                "[[" => {
                    self.marks.push((from..self.at, Tone::Keyword));
                    self.asks()?;
                    first = false;
                }
                "function" => {
                    self.marks.push((from..self.at, Tone::Keyword));
                    self.blanks();
                    self.word()?;
                    self.blanks();
                    if self.takes("(") {
                        self.blanks();
                        if !self.takes(")") {
                            return None;
                        }
                    }
                }
                _ if SHELLS_OWN.contains(&raw) => self.marks.push((from..self.at, Tone::Keyword)),
                _ => {
                    self.marks.push((from..self.at, if matches!(raw, "for" | "select") { Tone::Keyword } else { Tone::Type }));
                    self.commands[n].words.push(word);
                    first = false;
                }
            }
        }
    }

    /// What stands between `[[` and `]]`.
    fn asks(&mut self) -> Option<()> {
        loop {
            self.blanks();
            let from = self.at;
            match self.next()? {
                '\n' | '(' | ')' | '<' | '>' | '&' | '|' | ';' => self.at += 1,
                _ => {
                    self.word()?;
                    if &self.s[from..self.at] == "]]" {
                        self.marks.push((from..self.at, Tone::Keyword));
                        return Some(());
                    }
                }
            }
        }
    }

    /// Where what a command reads or prints comes from or goes: `2>log`.
    fn turned(&mut self, n: usize, of: Option<u32>) -> Option<()> {
        let sign = ["&>>", "&>", "<<<", "<<-", "<<", "<>", "<&", "<(", "<", ">>", ">|", ">&", ">(", ">"].into_iter().find(|sign| self.rest().starts_with(sign))?;
        let from = self.at;
        self.at += sign.len();
        if sign.ends_with('(') {
            self.within(|reader| reader.list(Some(')')))?;
            let mut word = Word::default();
            word.said.add(&self.s[from..self.at], from);
            self.commands[n].words.push(word);
            return Some(());
        }
        while matches!(self.next(), Some(' ' | '\t')) {
            self.at += 1;
        }
        let word = self.word()?;
        match sign {
            "<<" | "<<-" => self.waits.push((n, word.said.text, sign == "<<-", of.is_none_or(|of| of == 0))),
            "<<<" if of.is_none_or(|of| of == 0) => self.commands[n].given = Some(word),
            ">" | ">>" | ">|" | "&>" | "&>>" if of.is_none_or(|of| of == 1) => self.commands[n].into = Some(word.said.text),
            _ => {}
        }
        Some(())
    }

    fn word(&mut self) -> Option<Word> {
        let from = self.at;
        let mut word = Word::default();
        while let Some(c) = self.next() {
            match c {
                ' ' | '\t' | '\r' | '\n' | ';' | '&' | '|' | '<' | '>' | ')' => break,
                // A list: `files=(a b)`.
                '(' if self.s[from..self.at].ends_with('=') && sets(&self.s[from..self.at]) => {
                    self.within(|reader| {
                        reader.at += 1;
                        loop {
                            reader.blanks();
                            match reader.next()? {
                                '\n' => reader.at += 1,
                                ')' => break reader.at += 1,
                                _ => _ = reader.word()?,
                            }
                        }
                        Some(())
                    })?;
                }
                '(' => break,
                '\\' => {
                    let next = self.rest()[1..].chars().next();
                    let to = self.at + 1 + next.map_or(0, char::len_utf8);
                    if next != Some('\n') {
                        word.said.push(next.unwrap_or('\\'), self.at, to);
                    }
                    self.at = to;
                }
                '\'' => {
                    let end = self.rest()[1..].find('\'')?;
                    word.said.add(&self.rest()[1..=end], self.at + 1);
                    self.marks.push((self.at..self.at + end + 2, Tone::Value));
                    self.at += end + 2;
                }
                '"' => self.quoted(&mut word)?,
                '$' | '`' => self.stands_for(&mut word, false)?,
                c => {
                    word.said.push(c, self.at, self.at + c.len_utf8());
                    self.at += c.len_utf8();
                }
            }
        }
        (self.at > from).then_some(word)
    }

    /// What stands between two double quotes.
    fn quoted(&mut self, word: &mut Word) -> Option<()> {
        self.marked(Tone::Value, |reader| {
            reader.at += 1;
            loop {
                let at = reader.at;
                match reader.next()? {
                    '"' => break reader.at += 1,
                    '\\' => {
                        let next = reader.rest()[1..].chars().next()?;
                        match next {
                            '\n' => {}
                            '$' | '`' | '"' | '\\' => word.said.push(next, at, at + 2),
                            _ => word.said.add(&reader.s[at..at + 1 + next.len_utf8()], at),
                        }
                        reader.at += 1 + next.len_utf8();
                    }
                    '$' | '`' => reader.stands_for(word, true)?,
                    c => {
                        word.said.push(c, at, at + c.len_utf8());
                        reader.at += c.len_utf8();
                    }
                }
            }
            Some(())
        })
    }

    /// A variable, or what another command prints: it is the word as it is
    /// written. `quoted`: it stands between double quotes.
    fn stands_for(&mut self, word: &mut Word, quoted: bool) -> Option<()> {
        let (from, rest) = (self.at, self.rest());
        if rest.starts_with("$((") {
            self.marked(Tone::Plain, |reader| {
                reader.at += 3;
                reader.sum()
            })?;
        } else if rest.starts_with("$(") {
            self.marked(Tone::Plain, |reader| {
                reader.at += 2;
                reader.list(Some(')'))
            })?;
        } else if rest.starts_with("${") {
            self.marked(Tone::Number, |reader| {
                reader.at += 2;
                reader.braces(quoted)
            })?;
        } else if rest.starts_with('`') {
            let mut end = 1;
            while !rest[end..].starts_with('`') {
                end += rest[end..].chars().next()?.len_utf8() + usize::from(rest[end..].starts_with('\\'));
                rest.get(end..)?;
            }
            self.at += end + 1;
            self.marks.push((from..self.at, Tone::Plain));
        } else if !quoted && rest.starts_with("$'") {
            let mut end = 2;
            while !rest[end..].starts_with('\'') {
                end += rest[end..].chars().next()?.len_utf8() + usize::from(rest[end..].starts_with('\\'));
                rest.get(end..)?;
            }
            word.unsure |= rest[2..end].contains('\\');
            word.said.add(&rest[2..end], from + 2);
            self.at += end + 1;
            self.marks.push((from..self.at, Tone::Value));
            return Some(());
        } else if !quoted && rest.starts_with("$\"") {
            self.at += 1;
            return self.quoted(word);
        } else {
            let name = rest[1..].bytes().take_while(|c| c.is_ascii_alphanumeric() || *c == b'_').count();
            let name = if name > 0 && !rest.as_bytes()[1].is_ascii_digit() { name } else { usize::from(rest[1..].starts_with(|c: char| c.is_ascii_digit() || "?@#$!*-".contains(c))) };
            self.at += 1 + name;
            if name > 0 {
                self.marks.push((from..self.at, Tone::Number));
            }
        }
        word.said.add(&self.s[from..self.at], from);
        Some(())
    }

    /// Past the brace that ends a `${`.
    fn braces(&mut self, quoted: bool) -> Option<()> {
        loop {
            match self.next()? {
                '}' => {
                    self.at += 1;
                    return Some(());
                }
                '\\' => self.at += 1 + self.rest()[1..].chars().next()?.len_utf8(),
                '\'' if !quoted => self.at += 2 + self.rest()[1..].find('\'')?,
                '"' => self.quoted(&mut Word::default())?,
                '$' | '`' => self.stands_for(&mut Word::default(), quoted)?,
                c => self.at += c.len_utf8(),
            }
        }
    }

    /// Past the end of what is counted between `((` and `))`.
    fn sum(&mut self) -> Option<()> {
        let mut open = 0usize;
        loop {
            match self.next()? {
                ')' if open == 0 => return self.takes("))").then_some(()),
                '(' => {
                    open += 1;
                    self.at += 1;
                }
                ')' => {
                    open -= 1;
                    self.at += 1;
                }
                '"' => self.quoted(&mut Word::default())?,
                '$' | '`' => self.stands_for(&mut Word::default(), false)?,
                c => self.at += c.len_utf8(),
            }
        }
    }
}

/// How each byte of a command is coloured.
fn tones(command: &str) -> Vec<Tone> {
    let mut tones = vec![Tone::Plain; command.len()];
    if command.len() <= LONGEST {
        shade(&Mapped::whole(command), &mut tones, 0);
    }
    tones
}

/// Colours what was written for `text`, a command, and for the scripts in it.
fn shade(text: &Mapped, tones: &mut [Tone], deep: usize) {
    let Some((commands, marks)) = read(&text.text) else { return by_line(text, "sh", tones) };
    for (part, tone) in marks {
        tones[text.place(part)].fill(tone);
    }
    for command in &commands {
        // Behind `sudo` and `timeout 30` stands what runs.
        let at = embedded::program(&command.words);
        if let Some(word) = command.words.get(at).filter(|word| at > 0 && !word.said.text.starts_with(['-', '$', '`'])) {
            tones[text.place(word.said.place(0..word.said.text.len()))].fill(Tone::Type);
        }
        for script in embedded::scripts(command, &text.text) {
            let words = script.words.out_of(text);
            tones[words.place(0..words.text.len())].fill(Tone::Plain);
            if script.language == embedded::SHELL && deep < embedded::DEEPEST {
                shade(&words, tones, deep + 1);
            } else {
                by_line(&words, embedded::ending(script.language), tones);
            }
        }
    }
}

/// Colours each line of `text` as one of a file whose name ends with `ending`.
fn by_line(text: &Mapped, ending: &str, tones: &mut [Tone]) {
    let language = syntax::language(&format!("x.{ending}"));
    let mut from = 0;
    for line in text.text.split('\n') {
        for (part, tone) in syntax::lex(language, line) {
            tones[text.place(from + part.start..from + part.end)].fill(tone);
        }
        from += line.len() + 1;
    }
}

/// A command in rows at most `width` points wide, behind the sign of a shell.
pub fn rows(command: &str, width: f64) -> Vec<Pieces> {
    let tones = tones(command);
    let mut from = 0;
    let mut rows = vec![];
    for line in command.split('\n') {
        let mut pieces: Vec<(String, Ink)> = vec![];
        for (k, c) in line.trim_end_matches('\r').char_indices() {
            let ink = Ink::Tone(tones[from + k]);
            match pieces.last_mut() {
                Some((words, last)) if *last == ink => words.push(c),
                _ => pieces.push((c.into(), ink)),
            }
        }
        from += line.len() + 1;
        let shown: Vec<(String, Ink)> = pieces.into_iter().map(|(words, ink)| (text::as_is(&words.replace('\t', "    ")), ink)).collect();
        let (sign, ink) = if rows.is_empty() { ("$ ", Ink::Tertiary) } else { ("  ", Ink::Label) };
        rows.extend(text::wrap_pieces(std::iter::once((sign, ink)).chain(shown.iter().map(|(words, ink)| (words.as_str(), *ink))), Ink::Label, Style::Printed, width, usize::MAX));
    }
    rows
}

/// Draws a row of one from the start of `r`, in its height, up to its end.
pub fn paint(p: &mut Paint<'_, '_>, t: &Theme, row: &Pieces, r: Rect) {
    let mut at = 0.;
    for (words, ink) in row {
        let x = r.x + p.px(at);
        at += text::wide(Style::Printed, words);
        if x >= r.x + r.width {
            break;
        }
        p.text(Rect { x, width: r.x + r.width - x, ..r }, words, Style::Printed, Align::Start, ink.rgb(t));
    }
}

/// Every script in a command, and those in these, each behind the one it is
/// in: its language, itself, and how it is written there.
#[cfg(test)]
pub fn scripts_in(command: &str) -> Vec<(&'static str, String, String)> {
    fn of(text: &Mapped, deep: usize, found: &mut Vec<(&'static str, Mapped)>) {
        for command in read(&text.text).map_or_else(Vec::new, |(commands, _)| commands) {
            for script in embedded::scripts(&command, &text.text) {
                let words = script.words.out_of(text);
                found.push((script.language, words.clone()));
                if script.language == embedded::SHELL && deep < embedded::DEEPEST {
                    of(&words, deep + 1, found);
                }
            }
        }
    }
    let mut found = vec![];
    of(&Mapped::whole(command), 0, &mut found);
    found.into_iter().map(|(language, words)| (language, words.text.clone(), command[words.place(0..words.text.len())].to_owned())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parts of a command with a colour of their own, each as `tone`
    /// names it.
    fn told(command: &str) -> Vec<(char, String)> {
        let mut told: Vec<(char, String)> = vec![];
        for (at, c) in command.char_indices() {
            let tone = match tones(command)[at] {
                Tone::Plain => ' ',
                Tone::Comment => '#',
                Tone::Value => '"',
                Tone::Keyword => 'k',
                Tone::Number => '$',
                Tone::Type => 'p',
            };
            match told.last_mut() {
                Some((last, words)) if *last == tone => words.push(c),
                _ => told.push((tone, c.into())),
            }
        }
        told.retain(|(tone, words)| *tone != ' ' && !words.trim().is_empty());
        told
    }

    fn all(told: &[(char, &str)]) -> Vec<(char, String)> {
        told.iter().map(|(tone, words)| (*tone, (*words).to_owned())).collect()
    }

    #[test]
    fn programs_what_is_quoted_variables_and_comments_have_their_colours() {
        assert_eq!(told("cd web && FAST=1 npm test -- 'a b' | tail -5  # the end"), all(&[('p', "cd"), ('p', "npm"), ('"', "'a b'"), ('p', "tail"), ('#', "# the end")]));
        assert_eq!(told(r#"echo "of $HOME and $(git log -1) here" > "$OUT""#), all(&[('p', "echo"), ('"', "\"of "), ('$', "$HOME"), ('"', " and "), ('p', "git"), ('"', " here\""), ('"', "\""), ('$', "$OUT"), ('"', "\"")]));
        assert_eq!(told("for f in *.rs; do wc -l ${f%.rs}; done"), all(&[('k', "for"), ('k', "in"), ('k', "do"), ('p', "wc"), ('$', "${f%.rs}"), ('k', "done")]));
        assert_eq!(told("if [[ -f a && $n > 3 ]]; then sudo -u me timeout 30 make; fi"), all(&[('k', "if"), ('k', "[["), ('$', "$n"), ('k', "]]"), ('k', "then"), ('p', "sudo"), ('p', "make"), ('k', "fi")]));
        // A message over several lines is one text, whatever stands in it.
        assert_eq!(told("git commit -m \"Mend the list\n\nDon't sort it for now\" && git push"), all(&[('p', "git"), ('"', "\"Mend the list\n\nDon't sort it for now\""), ('p', "git")]));
        assert_eq!(told("git commit -F - <<'EOF'\nDon't sort it for now\nEOF"), all(&[('p', "git"), ('"', "'EOF'"), ('"', "Don't sort it for now\n")]));
    }

    #[test]
    fn a_script_has_the_colours_of_its_own_language() {
        assert_eq!(told("python3 - <<'E'\nimport json  # all\nprint('a')\nE\n"), all(&[('p', "python3"), ('"', "'E'"), ('k', "import"), ('#', "# all"), ('"', "'a'")]));
        // A comment of the one is none of the other.
        assert_eq!(told(r#"node -e "const a = 1; // of \"a\"""#), all(&[('p', "node"), ('"', "\""), ('k', "const"), ('$', "1"), ('#', "// of \\\"a\\\""), ('"', "\"")]));
        assert_eq!(told(r#"bash -lc "ls 'a b'""#), all(&[('p', "bash"), ('"', "\""), ('p', "ls"), ('"', "'a b'\"")]));
        // What does not read cleanly has the colours of its lines alone.
        assert_eq!(told("case $x in a) ls 'b';; esac"), all(&[('k', "case"), ('k', "in"), ('"', "'b'")]));
    }

    /// Whatever stands in a command, all of it is shown, and it is read in a
    /// moment, wherever it is cut off.
    #[test]
    fn nothing_of_a_command_is_lost_or_takes_long() {
        let hard = "x=$(cat <<-\"E F\" | sed 's/ı/i/g' >| \"$HOME/ç\"\n\tgünaydın ${a:-'}'} `date`\n\tE F\n) && diff <(ls -1) >(wc) 2>&1 &>>log; f() { [[ a < b || -n $# ]] && ((i++ + $((2*3)))); }; psql -c$'a\\'b' -Atc 'select 1' <<< \"\\\"q\" &\r\necho a\\\n b # son";
        for (end, _) in hard.char_indices().chain([(hard.len(), ' ')]) {
            let command = &hard[..end];
            let rows = rows(command, f64::from(u16::MAX));
            let read: Vec<String> = rows.iter().map(|row| row.iter().map(|(words, _)| words.as_str()).collect::<String>()[2..].to_owned()).collect();
            assert_eq!(read, command.split('\n').map(|line| line.trim_end_matches('\r').replace('\t', "    ")).collect::<Vec<_>>());
        }
        assert!(read(hard).is_some());
        let since = std::time::Instant::now();
        for hard in ["$(".repeat(20_000), "(".repeat(50_000), "\"$(\"".repeat(20_000), "a=(".repeat(20_000), "${".repeat(50_000), "<<E\n".repeat(5_000), "bash -c '".repeat(5_000), "$((".repeat(20_000), "a|".repeat(50_000), "`\\".repeat(30_000)] {
            tones(&hard);
        }
        assert!(since.elapsed().as_secs() < 5, "{:?}", since.elapsed());
    }

    #[test]
    fn a_command_stands_behind_the_sign_of_a_shell_and_goes_on_a_little_in() {
        let read = |command: &str, letters: usize| rows(command, text::wide(Style::Printed, &"0".repeat(letters))).iter().map(|row| row.iter().map(|(words, _)| words.as_str()).collect::<String>()).collect::<Vec<_>>();
        assert_eq!(read("npm test -- src/search.test.ts\n\techo a\u{202e}", 24), ["$ npm test -- src/search", "  .test.ts", "      echo a‹U+202E›"]);
    }
}

//! Lists in a text that is being written, read as Markdown, as who gets it
//! reads them: a Return goes on with the next item's sign, or lifts an empty
//! item one level and leaves the list from the outermost; Tab sets an item
//! in to where the words of the one above it begin, and Shift+Tab out; and
//! the numbers that follow go by what became of them. Each step is one piece
//! of the text that becomes another, so that one Undo takes it back whole.
//!
//! The rules and their cases are those of T3 Code's composer, under the MIT
//! License: see LICENSE-T3CODE.

use super::code::{Fences, Line};
use std::{collections::HashMap, ops::Range};

/// A piece of a text that becomes another, and what is chosen after that;
/// where the caret stands, if both are one place.
#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub cut: Range<usize>,
    pub text: String,
    pub from: usize,
    pub to: usize,
}

impl Edit {
    pub fn new(cut: Range<usize>, text: String, caret: usize) -> Edit {
        Edit { cut, text, from: caret, to: caret }
    }
}

/// The most digits a number of a list has, and the highest it says.
const DIGITS: usize = 9;
const HIGHEST: u64 = 999_999_999;

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    /// `3.` or `3)`, with a box behind it or without.
    Number { digits: String, dot: char, boxed: bool },
    /// `- [ ]`
    Boxed(char),
    Bullet(char),
}

/// What an item begins with: the blanks before its sign, and the sign.
#[derive(Clone, Debug, PartialEq)]
struct Sign {
    set_in: String,
    kind: Kind,
}

#[derive(Clone, Debug)]
struct Item {
    sign: Sign,
    /// Whether a blank stands behind the sign: `-` alone is none yet.
    spaced: bool,
    /// Where its words begin in its line.
    words: usize,
    /// The column that what belongs to it is set in to.
    column: usize,
}

/// The blanks a text begins with.
pub fn blanks(text: &str) -> &str {
    &text[..text.len() - text.trim_start_matches([' ', '\t']).len()]
}

/// How many columns the blanks at the head of a text take, from a column on:
/// a tab goes to the next that four divides.
pub fn wide(text: &str, from: usize) -> usize {
    let mut column = from;
    for letter in text.chars() {
        match letter {
            ' ' => column += 1,
            '\t' => column += 4 - column % 4,
            _ => break,
        }
    }
    column - from
}

/// The line that `at` is in, without its break.
pub fn line_at(text: &str, at: usize) -> Range<usize> {
    let start = text[..at].rfind('\n').map_or(0, |end| end + 1);
    start..text[at..].find('\n').map_or(text.len(), |end| at + end)
}

/// The box of a task at the head of a text, with the blanks behind it: how
/// long both are, and whether there are such.
fn boxed(text: &str) -> Option<(usize, bool)> {
    let behind = ["[ ]", "[x]", "[X]"].iter().find_map(|sign| text.strip_prefix(sign))?;
    let space = blanks(behind);
    (!space.is_empty() || behind.is_empty()).then_some((3 + space.len(), !space.is_empty()))
}

/// Whether a line is a rule across the text, as `* * *` is.
fn rule(line: &str) -> bool {
    let signs: String = line.chars().filter(|letter| !matches!(letter, ' ' | '\t')).collect();
    signs.len() > 2 && ['-', '*', '_'].iter().any(|sign| signs.chars().all(|letter| letter == *sign))
}

/// What a line that is an item of a list begins with.
fn item(line: &str) -> Option<Item> {
    let set_in = blanks(line);
    let rest = &line[set_in.len()..];
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let sign = if (1..=DIGITS).contains(&digits) { digits + 1 } else { 1 };
    let last = rest.get(sign - 1..)?.chars().next()?;
    if !(if sign > 1 { matches!(last, '.' | ')') } else { matches!(last, '-' | '*' | '+') }) || rule(line) {
        return None;
    }
    let behind = &rest[sign..];
    let space = blanks(behind);
    if space.is_empty() && !behind.is_empty() {
        return None;
    }
    // Up to four columns are the room before its words. More are words set
    // in as code is, and a box in them is no task's.
    let at = wide(set_in, 0) + sign;
    let room = wide(space, at);
    let task = if space.is_empty() || sign == 1 && room > 4 { None } else { boxed(&behind[space.len()..]) };
    let kind = if sign > 1 {
        Kind::Number { digits: rest[..digits].to_owned(), dot: last, boxed: task.is_some() }
    } else if task.is_some() {
        Kind::Boxed(last)
    } else {
        Kind::Bullet(last)
    };
    Some(Item {
        sign: Sign { set_in: set_in.to_owned(), kind },
        spaced: task.map_or(!space.is_empty(), |(_, spaced)| spaced),
        words: set_in.len() + sign + space.len() + task.map_or(0, |(long, _)| long),
        column: at + if (1..=4).contains(&room) { room } else { 1 },
    })
}

/// The column that what belongs to an item is set in to, of a line that is
/// one.
pub fn reaches(line: &str) -> Option<usize> {
    item(line).map(|item| item.column)
}

/// The number after this one, with as many digits at least: `10` follows
/// `09`. After the highest there is none.
fn after(digits: &str) -> String {
    let next = format!("{:0wide$}", number(digits) + 1, wide = digits.len());
    if next.len() <= DIGITS { next } else { digits.to_owned() }
}

fn number(digits: &str) -> u64 {
    digits.parse().unwrap_or(0)
}

impl Sign {
    fn width(&self) -> usize {
        wide(&self.set_in, 0)
    }
    /// What the next item begins with: a task is still to be done.
    fn next(&self) -> String {
        let Sign { set_in, kind } = self;
        match kind {
            Kind::Number { digits, dot, boxed } => format!("{set_in}{}{dot} {}", after(digits), if *boxed { "[ ] " } else { "" }),
            Kind::Boxed(sign) => format!("{set_in}{sign} [ ] "),
            Kind::Bullet(sign) => format!("{set_in}{sign} "),
        }
    }
    fn digits(&self) -> Option<(&str, char)> {
        if let Kind::Number { digits, dot, .. } = &self.kind { Some((digits, *dot)) } else { None }
    }
    /// Whether both are numbered, and with the same sign behind the number:
    /// one can go on with the other then.
    fn counts_with(&self, other: &Sign) -> bool {
        matches!((self.digits(), other.digits()), (Some((_, one)), Some((_, two))) if one == two)
    }
}

/// The items over the line that begins at `start`, the nearest first, as far
/// as their list goes. A line of more words, set in under its item, is the
/// item's.
fn above(text: &str, start: usize) -> impl Iterator<Item = Item> + '_ {
    let mut start = start;
    std::iter::from_fn(move || {
        while start > 0 {
            let line = line_at(text, start - 1);
            start = line.start;
            let line = &text[line];
            match item(line) {
                Some(item) => return Some(item),
                None if line.starts_with([' ', '\t']) && !line.trim().is_empty() => {}
                None => start = 0,
            }
        }
        None
    })
}

/// The sign of the item that one set in as `sign` belongs to.
fn parent(text: &str, start: usize, sign: &Sign) -> Option<Sign> {
    above(text, start).map(|item| item.sign).find(|over| over.width() < sign.width())
}

/// What an item leaves behind that goes a level out: the items after it that
/// are now under it.
struct Lifted {
    /// Where the words of what is under it begin now, and how far that moved.
    column: usize,
    by: isize,
    /// Where the lines that go out with it end.
    chosen: usize,
    /// Whether it goes on counting in the list it came to.
    counts: bool,
}

impl Default for Lifted {
    fn default() -> Self {
        Lifted { column: 0, by: 0, chosen: 0, counts: true }
    }
}

/// An item whose number or place changed, and with it the column of what is
/// under it: how far that moves, and the blanks it had and has.
struct Over {
    column: usize,
    by: isize,
    from: String,
    to: String,
}

/// The text behind `end`, the end of an item's line, with the numbers of the
/// items that follow it counted from `next` on, and what is under them set
/// in as they are: as far as it changes, and what it is then. The list ends
/// at an empty line, at one that is set in less, and at another kind of
/// sign. `was`, of an item that goes in, is how far it was set in: what is
/// chosen with it goes along, and ends nothing.
fn counted(text: &str, end: usize, sign: &Sign, next: u64, lifted: &Lifted, was: Option<usize>) -> Option<(usize, String)> {
    let (_, dot) = sign.digits()?;
    let base = sign.width();
    let mut room: Option<usize> = None;
    let mut out = String::new();
    let mut touched = false;
    let mut over: Vec<Over> = Vec::new();
    // The items moved so far that the next line could be under, by the
    // blanks each had and has.
    let mut open: Vec<(String, String)> = Vec::new();
    let (mut next, mut at, mut copied) = (next, end, end);
    while at < text.len() && next <= HIGHEST {
        let line = line_at(text, at + 1);
        let start = line.start;
        at = line.end;
        let line = &text[line];
        let width = wide(line, 0);
        let chosen = start < lifted.chosen;
        if line.trim().is_empty() {
            break;
        }
        if was.is_some_and(|was| chosen && width > was) {
            continue;
        }
        if width < base || was.is_some() && !line.starts_with(sign.set_in.as_str()) {
            break;
        }
        while over.last().is_some_and(|over| over.column > width) {
            over.pop();
        }
        if width > base {
            // One under the lifted item that does not reach its words would
            // take the items after it, set in to them, for its own.
            let by = if chosen { lifted.by } else { 0 };
            if (width as isize + by) < lifted.column as isize && room.is_none() {
                room = Some(0);
            }
            if over.is_empty() {
                continue;
            }
            let set_in = blanks(line);
            // It is under the item whose blanks it begins with, and takes
            // that one's new ones for them.
            let nearest = over.iter().rposition(|over| set_in.starts_with(over.from.as_str()));
            let mut to = match nearest {
                Some(nearest) => {
                    over.truncate(nearest + 1);
                    let over = &over[nearest];
                    let more = (width as isize + over.by - wide(&over.to, 0) as isize).max(0);
                    format!("{}{}", over.to, " ".repeat(more as usize))
                }
                None => set_in.to_owned(),
            };
            // One that stood beside another by a tab stays beside it.
            while let Some((from, now)) = open.last() {
                if set_in != from && set_in.starts_with(from.as_str()) {
                    break;
                }
                if to.starts_with(now.as_str()) {
                    to.clone_from(now);
                }
                open.pop();
            }
            touched = true;
            out += &text[copied..start];
            out += &to;
            copied = start + set_in.len();
            if let Some(child) = item(line) {
                open.push((set_in.to_owned(), to.clone()));
                if nearest.is_some() && let Some(now) = item(&format!("{to}{}", &line[set_in.len()..])) {
                    over.push(Over { column: child.column, by: now.column as isize - child.column as isize, from: set_in.to_owned(), to });
                }
            }
            continue;
        }
        let Some(found) = item(line).filter(|found| found.sign.digits().is_some_and(|(_, its)| its == dot)) else { break };
        let set_in = found.sign.set_in.as_str();
        let digits = found.sign.digits().map_or("", |(digits, _)| digits);
        let behind = start + set_in.len() + digits.len();
        // One chosen with it goes out next, and what is under that stays
        // where it is until then, as its number does where the lifted item
        // begins a list of its own.
        if chosen && !lifted.counts {
            break;
        }
        let more = *room.get_or_insert(if chosen { 0 } else { lifted.column.saturating_sub(base) });
        // The room must not set it in under a line it was never under.
        let padded = format!("{set_in}{}", " ".repeat(more));
        let to = if open.iter().any(|(_, now)| padded.starts_with(now.as_str())) { set_in.to_owned() } else { padded };
        open.clear();
        let counts = if digits.starts_with('0') { format!("{next:0wide$}", wide = digits.len()) } else { next.to_string() };
        if to != set_in || counts != digits {
            touched = true;
            out += &text[copied..start];
            out += &to;
            out += &counts;
            copied = behind;
            if to != set_in {
                over.push(Over { column: base + 1, by: more as isize, from: set_in.to_owned(), to: to.clone() });
            }
            if more > 0 || counts.len() != digits.len() {
                let by = item(&format!("{to}{counts}{}", &text[behind..at])).map_or(0, |now| now.column as isize - found.column as isize);
                if more > 0 || by != 0 {
                    over.push(Over { column: found.column, by, from: set_in.to_owned(), to });
                }
            }
        }
        next += 1;
    }
    touched.then_some((copied, out))
}

/// Two such changes behind `end`, of which the second leaves alone what the
/// first covers.
fn both(end: usize, first: Option<(usize, String)>, second: Option<(usize, String)>) -> Option<(usize, String)> {
    match (first, second) {
        (Some((covers, first)), Some((to, second))) => Some((to, first + second.get(covers - end..).unwrap_or_default())),
        (first, second) => first.or(second),
    }
}

/// One line of a list changed from its start to `behind`, and what follows
/// it, as `counted` tells.
fn line_edit(text: &str, line: &Range<usize>, behind: usize, becomes: String, caret: usize, rest: Option<(usize, String)>) -> Edit {
    match rest {
        Some((end, rest)) => Edit::new(line.start..end, format!("{becomes}{}{rest}", &text[behind..line.end]), caret),
        None => Edit::new(line.start..behind, becomes, caret),
    }
}

/// What a Return at `at` makes of a text there, where it is in the words of
/// an item or right behind its sign.
pub fn goes_on(text: &str, at: usize) -> Option<Edit> {
    let line = line_at(text, at);
    let found = item(&text[line.clone()]).filter(|found| found.spaced)?;
    let words = line.start + found.words;
    if at < words {
        return None;
    }
    let sign = found.sign;
    if text[words..line.end].trim().is_empty() {
        let parent = parent(text, line.start, &sign);
        let becomes = parent.as_ref().map_or_else(String::new, Sign::next);
        let caret = line.start + becomes.len();
        let end = at.max(words);
        let later = parent.as_ref().and_then(|parent| {
            let next = number(parent.digits()?.0) + 2;
            counted(text, line.end, parent, next, &Lifted::default(), None)
        });
        // Its later neighbours are under it now, and begin at one again.
        let left = item(&format!("{becomes}{}", &text[end..line.end])).and_then(|now| {
            let lifted = Lifted { column: now.column, by: now.column as isize - found.column as isize, ..Lifted::default() };
            counted(text, line.end, &sign, 1, &lifted, None)
        });
        return Some(line_edit(text, &line, end, becomes, caret, both(line.end, left, later)));
    }
    // Right before the words of a task that is done, the new item is the one
    // above: the tick goes along with the words.
    let tick = text[line.start..at].trim_end_matches([' ', '\t']);
    let ticked = (at == words && (tick.ends_with("[x]") || tick.ends_with("[X]"))).then(|| line.start + tick.len() - 3);
    let start = ticked.unwrap_or(at);
    let new = match ticked {
        Some(tick) => format!("[ ]{}\n{}", &text[tick + 3..at], sign.next().replace("[ ]", &text[tick..tick + 3])),
        None => format!("\n{}", sign.next()),
    };
    let caret = start + new.len();
    let rest = sign.digits().and_then(|(digits, _)| counted(text, line.end, &sign, number(digits) + 2, &Lifted::default(), None));
    Some(match rest {
        Some((end, rest)) => Edit::new(start..end, format!("{new}{}{rest}", &text[at..line.end]), caret),
        None => Edit::new(start..at, new, caret),
    })
}

/// What Tab makes of a text, or with `out` Shift+Tab, with `from..to` chosen
/// in it or the caret at both: None where that is in no item of a list, or
/// none of it can go there.
pub fn moves(text: &str, from: usize, to: usize, out: bool) -> Option<Edit> {
    if from != to {
        return Moved::new(text, out).all(from, to);
    }
    if out { goes_out(text, from, 0) } else { goes_in(text, from, 0, true) }
}

/// Whether `at` is in an item of a list, wherever in its line.
pub fn inside(text: &str, at: usize) -> bool {
    item(&text[line_at(text, at)]).is_some()
}

/// The number an item gets under another: the one after the last there, or
/// the first; and how much of its line that takes the place of.
fn numbered(sign: &Sign, last: Option<&Sign>) -> (usize, String) {
    let Some((digits, _)) = sign.digits() else { return (0, String::new()) };
    let goes_on = last.filter(|last| last.counts_with(sign)).and_then(Sign::digits);
    (digits.len(), goes_on.map_or_else(|| "1".into(), |(last, _)| after(last)))
}

/// Where a caret at `at` stands once the head of its line, to `behind`, has
/// become `text`, of which `blanks` are blanks.
fn stands(at: usize, line: usize, behind: usize, blanks: usize, text: usize) -> usize {
    if at < behind { line + blanks } else { at - behind + line + text }
}

/// The item at `at` one level in: under the one above it, at the end of what
/// is under that already. The first of a list has none to go under, and
/// stays where it is when it is `alone`; with others it goes two blanks in.
/// `chosen` is where the lines end that go in with it.
fn goes_in(text: &str, at: usize, chosen: usize, alone: bool) -> Option<Edit> {
    let line = line_at(text, at);
    let sign = item(&text[line.clone()])?.sign;
    let width = sign.width();
    let mut child: Option<Sign> = None;
    for over in above(text, line.start) {
        let there = over.sign.width();
        if there < width {
            break;
        }
        if there > width {
            if child.as_ref().is_none_or(|child| there < child.width()) {
                child = Some(over.sign);
            }
            continue;
        }
        let set_in = child.as_ref().map_or_else(|| format!("{}{}", over.sign.set_in, " ".repeat(over.column - there)), |child| child.set_in.clone());
        let (long, digits) = numbered(&sign, child.as_ref());
        let behind = line.start + sign.set_in.len() + long;
        let becomes = format!("{set_in}{digits}");
        let caret = stands(at, line.start, behind, set_in.len(), becomes.len());
        let rest = sign.digits().and_then(|(was, dot)| {
            let left = counted(text, line.end, &sign, number(was), &Lifted::default(), None);
            let now = Sign { set_in, kind: Kind::Number { digits: digits.clone(), dot, boxed: false } };
            let taken = counted(text, line.end, &now, number(&digits) + 1, &Lifted { chosen, ..Lifted::default() }, Some(width));
            both(line.end, taken, left)
        });
        return Some(line_edit(text, &line, behind, becomes, caret, rest));
    }
    (!alone).then(|| Edit::new(line.start..line.start, "  ".into(), at + 2))
}

/// The item at `at` one level out: beside the one it was under, right behind
/// it. What came after it is under it then.
fn goes_out(text: &str, at: usize, chosen: usize) -> Option<Edit> {
    let line = line_at(text, at);
    let found = item(&text[line.clone()]).filter(|found| !found.sign.set_in.is_empty())?;
    let sign = found.sign;
    let parent = parent(text, line.start, &sign);
    // Under none, it takes back one step of two blanks.
    let set_in = parent.as_ref().map_or_else(
        || {
            let set_in = sign.set_in.as_str();
            let step = if set_in.starts_with('\t') { 1 } else { set_in.bytes().take(2).take_while(|blank| *blank == b' ').count() };
            set_in[step..].to_owned()
        },
        |parent| parent.set_in.clone(),
    );
    let counts = parent.as_ref().is_some_and(|parent| parent.counts_with(&sign));
    let (long, digits) = if counts { numbered(&sign, parent.as_ref()) } else { (0, String::new()) };
    let behind = line.start + sign.set_in.len() + long;
    let becomes = format!("{set_in}{digits}");
    let caret = stands(at, line.start, behind, set_in.len(), becomes.len());
    let later = parent.as_ref().filter(|_| counts).and_then(|parent| {
        let next = number(parent.digits()?.0) + 2;
        counted(text, line.end, parent, next, &Lifted::default(), None)
    });
    let left = item(&format!("{becomes}{}", &text[behind..line.end])).and_then(|now| {
        let lifted = Lifted { column: now.column, by: now.column as isize - found.column as isize, chosen, counts };
        counted(text, line.end, &sign, 1, &lifted, None)
    });
    Some(line_edit(text, &line, behind, becomes, caret, both(line.end, left, later)))
}

/// The start of the line `lines` under the one that begins at `start`, or
/// over it.
fn line_from(text: &str, mut start: usize, lines: isize) -> usize {
    for _ in 0..lines {
        start = text[start..].find('\n').map_or(text.len(), |end| start + end + 1);
    }
    for _ in lines..0 {
        start = if start == 0 { 0 } else { line_at(text, start - 1).start };
    }
    start
}

/// An item chosen with the one it is under: its line, how far it is set in,
/// and those of the item over it and of the outermost.
struct Child {
    line: usize,
    width: usize,
    over: usize,
    root: usize,
}

/// All the items that what is chosen touches, going one level in or out as
/// one step. One that is under another of them moves as far as that one
/// does. The others go one by one, the outermost first: a deeper one can
/// only stand over a shallower one, so that each still finds its neighbours
/// and what it is under above it.
struct Moved<'a> {
    was: &'a str,
    text: String,
    out: bool,
    /// Where each line began before anything moved.
    starts: Vec<usize>,
    /// A line, and where it begins now: no step moves its own line's start
    /// or one above it.
    known: (usize, usize),
    /// How far the words of each line moved.
    by: HashMap<usize, isize>,
    /// The last line chosen.
    last: usize,
}

/// One end of what is chosen: its line, how far it is from that line's end,
/// and whether it is at its start.
#[derive(Clone, Copy, Default)]
struct End {
    line: usize,
    behind: usize,
    head: bool,
}

impl<'a> Moved<'a> {
    fn new(text: &'a str, out: bool) -> Self {
        Moved { was: text, text: text.to_owned(), out, starts: Vec::new(), known: (0, 0), by: HashMap::new(), last: 0 }
    }

    /// Where a line begins now.
    fn start(&self, line: usize) -> usize {
        line_from(&self.text, self.known.1, line as isize - self.known.0 as isize)
    }

    /// How far the words of a line have moved. They are measured by the text
    /// as it was: a step before may have moved the line already.
    fn moved(&self, line: usize) -> isize {
        let column = |text: &str, start: usize| item(&text[line_at(text, start)]).map_or(0, |item| item.column as isize);
        column(&self.text, self.start(line)) - column(self.was, self.starts[line])
    }

    fn step(&mut self, line: usize) {
        let start = self.start(line);
        self.known = (line, start);
        let chosen = line_at(&self.text, self.start(self.last)).end;
        let edit = if self.out { goes_out(&self.text, start, chosen) } else { goes_in(&self.text, start, chosen, false) };
        if let Some(edit) = edit {
            self.text.replace_range(edit.cut, &edit.text);
            self.by.insert(line, self.moved(line));
        }
    }

    fn follow(&mut self, child: &Child) {
        let Some(by) = self.by.get(&child.over).copied() else { return self.step(child.line) };
        if by == 0 {
            self.by.insert(child.line, 0);
            return;
        }
        let start = self.start(child.line);
        self.known = (child.line, start);
        let set_in = blanks(&self.text[start..]).len();
        self.text.replace_range(start..start + set_in, &" ".repeat((child.width as isize + by).max(0) as usize));
        // A tab behind its sign may grow or shrink as it moves: what is
        // under it goes by its own words.
        self.by.insert(child.line, self.moved(child.line));
    }

    fn all(mut self, from: usize, to: usize) -> Option<Edit> {
        let text = self.was;
        let mut roots: Vec<(usize, usize)> = Vec::new();
        let mut children: Vec<Child> = Vec::new();
        let mut open: Vec<(usize, usize, usize)> = Vec::new();
        // Whether all of them are plain signs at the edge.
        let mut flat = true;
        let mut ends = [End::default(); 2];
        let mut fences = Fences::default();
        let mut start = 0;
        for line in 0.. {
            self.starts.push(start);
            let end = text[start..].find('\n').map_or(text.len(), |end| start + end);
            for (place, at) in ends.iter_mut().zip([from, to]) {
                if (start..=end).contains(&at) {
                    *place = End { line, behind: end - at, head: at == start };
                }
            }
            let words = &text[start..end];
            // What is chosen can begin in a block whose first line is above.
            let code = fences.line(words) == Line::Code;
            // One that ends at a line's start has none of that line.
            if end >= from && start < to {
                self.last = line;
                match item(words).filter(|_| !code) {
                    None => open.clear(),
                    Some(Item { sign, .. }) => {
                        flat &= sign.set_in.is_empty() && sign.digits().is_none();
                        let width = sign.width();
                        while open.last().is_some_and(|(_, over, _)| *over >= width) {
                            open.pop();
                        }
                        let root = match open.last() {
                            Some(&(over, _, root)) => {
                                children.push(Child { line, width, over, root });
                                root
                            }
                            None => {
                                roots.push((width, line));
                                line
                            }
                        };
                        open.push((line, width, root));
                    }
                }
            }
            if end == text.len() || start > to {
                break;
            }
            start = end + 1;
        }
        if flat && !self.out && let Some(&(_, first)) = roots.first() {
            // Each further one finds the one above it moved already, and is
            // set in as that; the first after a line that is no item, two
            // blanks. Only the first needs a look at what is above it.
            self.step(first);
            let mut lines: Vec<String> = self.text.split('\n').map(str::to_owned).collect();
            let mut set_in = blanks(&lines[first]).to_owned();
            for two in roots.windows(2) {
                if two[1].1 != two[0].1 + 1 {
                    set_in = "  ".into();
                }
                lines[two[1].1].insert_str(0, &set_in);
            }
            self.text = lines.join("\n");
        } else {
            roots.sort_unstable();
            // What is under one that went in follows at once, so that a later
            // neighbour does not take it for the one before itself; and under
            // one that went out it waits, so that none looks like its parent.
            let deeper = |moved: &Self, root: usize| moved.by.get(&root).is_some_and(|by| *by > 0);
            for &(_, root) in &roots {
                self.step(root);
                if deeper(&self, root) {
                    for child in children.iter().filter(|child| child.root == root) {
                        self.follow(child);
                    }
                }
            }
            for child in &children {
                if !deeper(&self, child.root) {
                    self.follow(child);
                }
            }
        }
        if self.text == self.was {
            return None;
        }
        let ends = ends.map(|end| {
            let start = self.start(end.line);
            if end.head { start } else { line_at(&self.text, start).end.saturating_sub(end.behind).max(start) }
        });
        let cut = changed(self.was, &self.text);
        let becomes = self.text[cut.start..self.text.len() - (self.was.len() - cut.end)].to_owned();
        Some(Edit { cut, text: becomes, from: ends[0], to: ends[1] })
    }
}

/// What of a text is another in the next one: all between what both begin
/// and end with.
fn changed(was: &str, now: &str) -> Range<usize> {
    let mut start = was.bytes().zip(now.bytes()).take_while(|(one, two)| one == two).count();
    while !(was.is_char_boundary(start) && now.is_char_boundary(start)) {
        start -= 1;
    }
    let most = was.len().min(now.len()) - start;
    let mut behind = was.bytes().rev().zip(now.bytes().rev()).take(most).take_while(|(one, two)| one == two).count();
    while !(was.is_char_boundary(was.len() - behind) && now.is_char_boundary(now.len() - behind)) {
        behind -= 1;
    }
    start..was.len() - behind
}

#[cfg(test)]
#[path = "lists_cases.rs"]
mod cases;

//! A file or a quote with its place in the words. Where words stand already
//! as one comes, its name in brackets is put at the caret: these words are
//! what the agent and every other client reads, and here they are drawn as
//! one thing. Taken out of the words the thing goes with them, and Undo has
//! both back. What has no such place, as what was put into an empty field,
//! stands over the words alone, and Undo brings that back too.

use super::chips::{self, Quote};
use super::composer::Composer;
use crate::app::{attached::File, multiline::pieces::Sort};
use crate::chat::js::J;
use std::{ops::Range, rc::Rc, time::Instant};

/// So many that were taken out are remembered.
const AWAY: usize = 40;
/// The longest name of a place, in letters, and the longest one another
/// client may have given.
const LONGEST: usize = 60;
const TOLD: usize = 120;
/// So many of one name are told apart where they are looked for by it.
const ALIKE: usize = 9;

/// The words of a place, and what stands there.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub words: String,
    pub sort: Sort,
    /// What is said of it to who points at it.
    pub whole: String,
    /// What is drawn for it, where that is not its words.
    pub shown: Option<String>,
}

impl Mark {
    /// What is drawn for it: its words without their brackets.
    pub fn name(&self) -> &str {
        self.shown.as_deref().unwrap_or_else(|| inner(&self.words))
    }
}

/// Which of what goes with the words, by where it is among its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    File(usize),
    Quote(usize),
}

/// What goes along with the words.
#[derive(Debug, Clone)]
enum Thing {
    File(File),
    Quote(Quote),
}

impl Thing {
    fn mark(&self) -> Option<&str> {
        match self {
            Thing::File(file) => file.mark.as_deref(),
            Thing::Quote(quote) => quote.mark.as_deref(),
        }
    }

    /// Whether it is the same one, put there once more.
    fn is(&self, other: &Thing) -> bool {
        match (self, other) {
            (Thing::File(one), Thing::File(other)) => one.there == other.there && one.own() == other.own(),
            (Thing::Quote(one), Thing::Quote(other)) => one.from == other.from && one.text == other.text,
            _ => false,
        }
    }
}

/// One that was taken out of the field.
#[derive(Debug)]
struct Away {
    thing: Thing,
    /// Where it was among its kind.
    at: usize,
    since: Instant,
    /// How much could be undone in the words then; none of one that goes and
    /// comes with its place in them.
    steps: Option<usize>,
}

/// One that Undo brought back, for the step forth: how much could be undone
/// then, and how many changes the words had seen.
#[derive(Debug)]
struct Back {
    which: Which,
    steps: usize,
    changes: u64,
}

/// What was taken out, for Undo, and what of that it brought back.
#[derive(Debug, Default)]
pub struct Placed {
    away: Vec<Away>,
    back: Vec<Back>,
    /// The places that are drawn as things: in code they are only letters.
    drawn: Vec<String>,
    /// A file came back before all of it was where it is sent.
    unsent: bool,
}

fn inner(mark: &str) -> &str {
    mark.strip_prefix('[').and_then(|words| words.strip_suffix(']')).unwrap_or(mark)
}

/// The place that a draft tells of one of its files or quotes, whoever wrote
/// it: a name in brackets, in one line.
pub fn told(j: &J) -> Option<String> {
    let mark = j.str("mark")?;
    let name = mark.strip_prefix('[')?.strip_suffix(']')?;
    let plain = !name.trim().is_empty() && name.chars().take(TOLD + 1).count() <= TOLD && !name.contains(|c: char| c.is_control() || matches!(c, '[' | ']'));
    plain.then(|| mark.to_owned())
}

/// What is called `name` as its place has it: the first of its name, or the
/// `n`th.
fn place_for(name: &str, n: usize) -> String {
    let plain: String = name.chars().map(|c| if c.is_control() || c.is_whitespace() { ' ' } else if matches!(c, '[' | ']' | '`') { '\'' } else { c }).collect();
    let plain = plain.trim();
    let name = match plain.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}…", plain[..end].trim_end()),
        None if plain.is_empty() => "file".to_owned(),
        None => plain.to_owned(),
    };
    if n < 2 { format!("[{name}]") } else { format!("[{name} ({n})]") }
}

/// What a quote is called in the words: a file without its folders, with its
/// lines said in words.
fn quote_name(from: &str) -> String {
    let (path, lines) = super::pills::with_lines(from);
    let name = path.trim_end_matches('/').rsplit('/').next().filter(|name| !lines.is_empty() || name.contains('.') && path.contains('/') && !path.contains(' ')).unwrap_or(path);
    let numbers: Vec<&str> = lines.trim_start_matches([':', '#']).trim_start_matches('L').split([':', '-']).map(|n| n.trim_start_matches('L')).collect();
    match (numbers.as_slice(), lines.contains('-')) {
        ([first, last, ..], true) if first != last => format!("{name}, lines {first} to {last}"),
        ([first, ..], _) if !first.is_empty() => format!("{name}, line {first}"),
        _ => name.to_owned(),
    }
}

const NUMBERED: &str = "[picture ";

/// The place of a picture as the agent reads it, which is given the pictures
/// in their order and without their names.
fn numbered(mark: &str, n: usize) -> String {
    format!("{NUMBERED}{n}, {}]", inner(mark))
}

/// The places in `text` that say so: where each is, and its name.
fn numbers(text: &str) -> impl Iterator<Item = (Range<usize>, &str)> {
    text.match_indices(NUMBERED).take(100).filter_map(move |(at, _)| {
        let words = text[at..].split_inclusive([']', '\n']).next()?;
        let (number, name) = words.strip_prefix(NUMBERED)?.strip_suffix(']')?.split_once(", ")?;
        (!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())).then_some((at..at + words.len(), name))
    })
}

/// The words of a message in which the places of its pictures say no more
/// which one each is: they are numbered anew as it goes. `files` are the names
/// of what goes with it.
pub fn unnumbered<'n>(text: &str, files: impl Iterator<Item = &'n str>) -> String {
    let (mut words, mut from) = (String::new(), 0);
    let names: Vec<String> = if text.contains(NUMBERED) { files.map(|name| inner(&place_for(name, 1)).to_owned()).collect() } else { Vec::new() };
    let is = |name: &str| names.iter().any(|known| name.strip_prefix(known.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with(" (")));
    for (place, name) in numbers(text).filter(|(_, name)| is(name)) {
        words.push_str(&text[from..place.start]);
        words.push_str(&format!("[{name}]"));
        from = place.end;
    }
    words + &text[from..]
}

/// A message as it stood in the field it was sent from: its quotes apart from
/// its words, and the places of its pictures by their names alone. Where
/// another message came of that, it is as it was.
pub fn apart(message: &J) -> J {
    let text = message.str("text").unwrap_or_default();
    let (quotes, from) = chips::quoted(text).unwrap_or_default();
    let names = message.arr("files").iter().filter_map(|file| file.str("name"));
    let mut draft = message.clone().with("text", unnumbered(&text[from..], names));
    if !quotes.is_empty() {
        draft.set("quotes", J::Arr(quotes.iter().map(Quote::j).collect()));
    }
    let mut field = Composer::new(None);
    field.take(&draft);
    if field.message() == text { draft } else { message.clone() }
}

impl Composer {
    /// The places there are in the words, for the field to draw them.
    fn marks(&self) -> Vec<Mark> {
        let files = self.files.iter().filter_map(|file| {
            let sort = if file.picture() { Sort::Picture } else { Sort::File };
            let size = file.pasted.map_or_else(|| crate::app::attached::bytes(file.bytes), chips::pasted_lines);
            Some(Mark { words: file.mark.clone()?, sort, whole: format!("{} · {size}", file.shown()), shown: None })
        });
        let quotes = self.quotes.iter().filter_map(|quote| {
            let sort = if quote.from.starts_with("Terminal ") { Sort::Terminal } else { Sort::Quote };
            Some(Mark { words: quote.mark.clone()?, sort, whole: format!("{} · {}", quote.from, chips::pasted_lines(quote.lines())), shown: None })
        });
        files.chain(quotes).chain(self.key_marks()).collect()
    }

    /// Puts the place of the file that came last at the caret, where words
    /// stand already.
    pub fn place_file(&mut self) {
        if let Some(last) = self.files.len().checked_sub(1) {
            self.place_file_at(last);
        }
    }

    /// The same for file `at`, where it has none; whether it has one now.
    pub fn place_file_at(&mut self, at: usize) -> bool {
        let Some(file) = self.files.get(at).filter(|file| file.mark.is_none()).cloned() else { return false };
        let shown = file.shown().to_owned();
        let mark = self.put_place(&shown, &Thing::File(file));
        let placed = mark.is_some();
        if placed {
            self.files[at].mark = mark;
        }
        self.settle_places();
        placed
    }

    /// The same for the quotes from the one at `from` on.
    pub fn place_quotes(&mut self, from: usize) {
        for n in from..self.quotes.len() {
            let quote = self.quotes[n].clone();
            if let Some(mark) = self.put_place(&quote_name(&quote.from), &Thing::Quote(quote)) {
                self.quotes[n].mark = Some(mark);
            }
        }
        self.settle_places();
    }

    fn put_place(&mut self, name: &str, of: &Thing) -> Option<String> {
        if self.text().trim().is_empty() || self.bang || self.editor.in_code() {
            return None;
        }
        // The same one once more has the name again that it had.
        self.placed.away.retain(|away| away.steps.is_some() || !away.thing.is(of));
        let taken = |words: &String| self.text().contains(words.as_str()) || self.placed.away.iter().any(|away| away.thing.mark() == Some(words.as_str()));
        let words = (1..).map(|n| place_for(name, n)).find(|words| !taken(words))?;
        let field = &self.editor.field;
        let caret = field.selection().map_or(field.cursor, |(_, end)| end);
        let (before, after) = field.value.split_at(caret);
        let opens = before.chars().next_back().is_none_or(|c| c.is_whitespace() || matches!(c, '(' | '[' | '{' | '"' | '“' | '‘' | '«'));
        let goes_on = after.chars().next().is_some_and(|c| c.is_whitespace() || matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}' | '"' | '”' | '’' | '»'));
        let put = format!("{}{words}{}", if opens { "" } else { " " }, if goes_on { "" } else { " " });
        // Written on, or followed by the next one, it stands apart.
        let on = caret + put.len() + usize::from(after.starts_with(' '));
        if !self.editor.put(caret..caret, &put) {
            return None;
        }
        self.editor.field.set_cursor(on, false);
        Some(words)
    }

    /// What of the field lost its place in the words goes with it, and what
    /// has it again is back. What was only letters, in a block of code, stays
    /// without one.
    pub fn settle_places(&mut self) {
        let Composer { editor, files, quotes, placed, .. } = self;
        let text = &editor.field.value;
        let goes = |mark: &mut Option<String>| {
            let lost = mark.take_if(|mark| !text.contains(mark.as_str()));
            let drawn = lost.as_ref().is_some_and(|mark| placed.drawn.contains(mark));
            if drawn {
                *mark = lost;
            }
            drawn
        };
        let (since, mut away) = (Instant::now(), Vec::new());
        for at in (0..files.len()).rev() {
            if goes(&mut files[at].mark) {
                away.push(Away { thing: Thing::File(files.remove(at)), at, since, steps: None });
            }
        }
        for at in (0..quotes.len()).rev() {
            if goes(&mut quotes[at].mark) {
                away.push(Away { thing: Thing::Quote(quotes.remove(at)), at, since, steps: None });
            }
        }
        let back: Vec<Away> = placed.away.extract_if(.., |away| away.steps.is_none() && away.thing.mark().is_some_and(|mark| text.contains(mark))).collect();
        placed.away.extend(away);
        let more = placed.away.len().saturating_sub(AWAY);
        placed.away.drain(..more);
        for away in back.into_iter().rev() {
            self.comes_back(away);
        }
        self.names_places();
    }

    /// Has the field draw the places there are now.
    fn names_places(&mut self) {
        if let Some(known) = self.known.placed(self.marks()) {
            self.known = Rc::new(known);
            self.editor.named_by(self.known.clone());
            // The word that is being written goes on, where its menu is open.
            if self.menu.is_none() {
                self.editor.settle();
            }
        }
        let has = !self.files.is_empty() || !self.quotes.is_empty();
        self.placed.drawn = if has { self.places_drawn() } else { Vec::new() };
    }

    fn places_drawn(&self) -> Vec<String> {
        let words = |at: &Range<usize>| self.text().get(at.clone()).filter(|words| words.starts_with('['));
        self.editor.things().iter().filter_map(|thing| words(&thing.at).map(str::to_owned)).collect()
    }

    fn comes_back(&mut self, away: Away) -> Which {
        match away.thing {
            Thing::File(mut file) => {
                let at = away.at.min(self.files.len());
                if !file.ready() && file.failed.is_none() {
                    // Nobody took what was told of it meanwhile.
                    (file.id, file.sent, file.asking) = (None, 0, None);
                    self.placed.unsent = true;
                }
                self.files.insert(at, file);
                Which::File(at)
            }
            Thing::Quote(quote) => {
                let at = away.at.min(self.quotes.len());
                self.quotes.insert(at, quote);
                Which::Quote(at)
            }
        }
    }

    /// Whether a file came back that is to be sent on its way anew.
    pub(super) fn unsent_again(&mut self) -> bool {
        std::mem::take(&mut self.placed.unsent)
    }

    /// Takes file `at` off, with its place in the words.
    pub fn unfile(&mut self, at: usize) -> Option<File> {
        let Thing::File(file) = self.take_off(Which::File(at))? else { return None };
        self.placed.back.clear();
        self.goes_off(Thing::File(file.clone()), at);
        Some(file)
    }

    /// The same for quote `at`.
    pub fn unquote(&mut self, at: usize) -> Option<Quote> {
        let Thing::Quote(quote) = self.take_off(Which::Quote(at))? else { return None };
        self.placed.back.clear();
        self.goes_off(Thing::Quote(quote.clone()), at);
        Some(quote)
    }

    fn take_off(&mut self, which: Which) -> Option<Thing> {
        match which {
            Which::File(at) => (at < self.files.len()).then(|| Thing::File(self.files.remove(at))),
            Which::Quote(at) => (at < self.quotes.len()).then(|| Thing::Quote(self.quotes.remove(at))),
        }
    }

    fn goes_off(&mut self, mut thing: Thing, at: usize) {
        let place = thing.mark().and_then(|mark| self.place_of(mark));
        if let Some(place) = place.clone() {
            self.editor.put(place, "");
        } else {
            let (Thing::File(File { mark, .. }) | Thing::Quote(Quote { mark, .. })) = &mut thing;
            *mark = None;
        }
        // What is written from here on is taken back before it.
        self.editor.apart();
        let steps = place.is_none().then(|| self.editor.undoable());
        self.placed.away.push(Away { thing, at, since: Instant::now(), steps });
        self.settle_places();
    }

    /// Where a place is in the words, with one of the blanks around it.
    fn place_of(&self, mark: &str) -> Option<Range<usize>> {
        let text = self.text();
        let at = text.find(mark)?;
        let end = at + mark.len();
        let blank = text[..at].chars().next_back().is_none_or(char::is_whitespace) && text[end..].starts_with(' ');
        Some(at..end + usize::from(blank))
    }

    /// Puts `words` in the place of file `at`, or at the caret where it has
    /// none; whether they had room.
    pub fn file_as_words(&mut self, at: usize, words: &str) -> bool {
        let Some(file) = self.files.get(at) else { return true };
        let place = file.mark.as_deref().and_then(|mark| Some((self.text().find(mark)?, mark.len())));
        let fits = match place {
            Some((from, long)) => self.editor.put(from..from + long, words),
            None => self.editor.insert(words),
        };
        if fits {
            let since = Instant::now();
            let thing = Thing::File(self.files.remove(at));
            let steps = place.is_none().then(|| self.editor.undoable());
            self.placed.away.push(Away { thing, at, since, steps });
            self.settle_places();
        }
        fits
    }

    /// Undo, or a step forth, where that is about something without a place
    /// in the words: whether it was. The last thing done goes back first,
    /// whatever it was.
    pub fn step_things(&mut self, forth: bool) -> bool {
        let (steps, changes) = (self.editor.undoable(), self.editor.changes());
        if forth {
            // Something was written since: there is no step forth.
            self.placed.back.retain(|back| back.changes == changes);
            let Some(Back { which, .. }) = self.placed.back.pop_if(|back| back.steps == steps) else { return false };
            let Some(thing) = self.take_off(which) else { return false };
            let (Which::File(at) | Which::Quote(at)) = which;
            self.placed.away.push(Away { thing, at, since: Instant::now(), steps: Some(steps) });
        } else {
            let last = self.placed.away.iter().rposition(|away| away.steps.is_some());
            let Some(last) = last.filter(|&last| self.placed.away[last].steps.is_some_and(|then| steps <= then)) else { return false };
            let away = self.placed.away.remove(last);
            let which = self.comes_back(away);
            self.placed.back.push(Back { which, steps, changes });
        }
        self.settle_places();
        true
    }

    /// When the last was taken off that Undo brings back, where that is the
    /// next thing it does.
    pub(super) fn off_since(&self) -> Option<Instant> {
        let last = self.placed.away.iter().rfind(|away| away.steps.is_some())?;
        last.steps.is_some_and(|then| self.editor.undoable() <= then).then_some(last.since)
    }

    /// What stands in the field was sent, or is another draft: nothing of
    /// before comes back into it.
    pub(super) fn forget_places(&mut self) {
        self.placed = Placed::default();
    }

    /// The words are others now, and there is no step forth to those before.
    pub(super) fn no_step_forth(&mut self) {
        self.placed.back.clear();
    }

    /// Finds the places of what came with words that have them, as a draft
    /// or a message does: as it says itself, or by its name, where another
    /// client left out where it is. No two have one place.
    pub fn find_places(&mut self) {
        let text = &self.editor.field.value;
        let mut taken: Vec<String> = Vec::new();
        for quote in &mut self.quotes {
            quote.mark.take_if(|mark| !text.contains(mark.as_str()) || taken.contains(mark));
            taken.extend(quote.mark.clone());
        }
        for file in &mut self.files {
            file.mark.take_if(|mark| !text.contains(mark.as_str()) || taken.contains(mark));
            taken.extend(file.mark.clone());
        }
        for file in self.files.iter_mut().filter(|file| file.mark.is_none() && text.contains('[')) {
            let mut there = (1..=ALIKE).map(|n| place_for(file.shown(), n)).take_while(|mark| text.contains(mark.as_str()));
            file.mark = there.find(|mark| !taken.contains(mark));
            taken.extend(file.mark.clone());
        }
        self.names_places();
    }

    /// The words as they go: where several pictures go, the place of each says
    /// which one it is.
    pub fn words_to_go(&self) -> String {
        let mut text = self.text().to_owned();
        let pictures: Vec<&File> = self.files.iter().filter(|file| file.picture()).collect();
        if pictures.len() > 1 {
            let drawn = self.places_drawn();
            for (n, file) in pictures.iter().enumerate() {
                if let Some(mark) = file.mark.as_ref().filter(|mark| drawn.contains(mark)) {
                    text = text.replacen(mark.as_str(), &numbered(mark, n + 1), 1);
                }
            }
        }
        text
    }

    /// Which stands at the place that has these words.
    pub(super) fn at_place(&self, words: &str) -> Option<Which> {
        let is = |mark: &Option<String>| mark.as_deref() == Some(words);
        let file = self.files.iter().position(|file| is(&file.mark)).map(Which::File);
        file.or_else(|| self.quotes.iter().position(|quote| is(&quote.mark)).map(Which::Quote))
    }

    /// The quotes that stand over the words, and where each is among all: not
    /// those drawn at their place in them.
    pub(super) fn quotes_over(&self) -> Vec<(usize, &Quote)> {
        if self.quotes.is_empty() {
            return Vec::new();
        }
        let drawn = self.places_drawn();
        self.quotes.iter().enumerate().filter(|(_, quote)| quote.mark.as_ref().is_none_or(|mark| !drawn.contains(mark))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(text: &str) -> Composer {
        let mut c = Composer::new(None);
        let caret = text.find('|').unwrap_or(text.len());
        c.set(&text.replacen('|', "", 1));
        c.editor.field.set_cursor(caret, false);
        c
    }

    fn quote(from: &str) -> Quote {
        Quote { from: from.into(), text: "let a = 1;\nlet b = 2;".into(), code: Some("rust".into()), mark: None }
    }

    fn file(name: &str) -> File {
        File::there_of(&J::parse(&format!(r#"{{"path":"/w/{name}","name":"{name}","bytes":9}}"#)).unwrap()).unwrap()
    }

    fn add(c: &mut Composer, name: &str) {
        c.files.push(file(name));
        c.place_file();
    }

    fn names(c: &Composer) -> Vec<&str> {
        c.files.iter().map(|file| file.name.as_str()).collect()
    }

    fn marks(c: &Composer) -> Vec<Option<&str>> {
        c.files.iter().map(|file| file.mark.as_deref()).collect()
    }

    /// Into an empty field a file comes as it always did. Where words stand
    /// it has its place at the caret, with a blank around it where a word
    /// is; a second of its name is told apart, and of several pictures each
    /// says to the agent which one it is.
    #[test]
    fn a_file_comes_to_the_caret_where_words_stand() {
        let mut c = field("");
        add(&mut c, "a.png");
        assert_eq!((c.text(), marks(&c)), ("", vec![None]));
        c.set("Compare with that, please");
        c.editor.field.set_cursor(7, false);
        add(&mut c, "before.png");
        assert_eq!(c.text(), "Compare [before.png] with that, please");
        assert_eq!(c.places_drawn(), ["[before.png]"]);
        // The next stands behind it, and so do words.
        add(&mut c, "log.txt");
        assert_eq!(c.text(), "Compare [before.png] [log.txt] with that, please");
        c.editor.insert("or ");
        assert_eq!(c.text(), "Compare [before.png] [log.txt] or with that, please");
        let end = c.text().find(", please").unwrap();
        c.editor.field.set_cursor(end, false);
        add(&mut c, "before.png");
        assert_eq!(c.text(), "Compare [before.png] [log.txt] or with that [before.png (2)], please");
        assert_eq!(c.words_to_go(), "Compare [picture 2, before.png] [log.txt] or with that [picture 3, before.png (2)], please");
        // A line to run, and a block of code, have none.
        for (text, bang) in [("!ls", true), ("```\nlet a = 1;\n```", false)] {
            let mut c = field(text);
            c.bang = bang;
            c.editor.field.set_cursor(3.max(text.find("let").unwrap_or(0)), false);
            add(&mut c, "a.png");
            assert_eq!((c.text(), marks(&c)), (text, vec![None]));
        }
    }

    /// Taken out of the words, by whatever takes words out, a file goes, and
    /// one Undo has both back; so has the × of its tile.
    #[test]
    fn a_file_goes_with_its_place_and_undo_has_both_back() {
        let mut c = field("Look at| now");
        add(&mut c, "a.png");
        add(&mut c, "b.txt");
        assert_eq!(c.text(), "Look at [a.png] [b.txt] now");
        c.editor.put(8..15, "");
        c.settle_places();
        assert_eq!(names(&c), ["b.txt"]);
        c.editor.undo(false);
        c.settle_places();
        assert_eq!(names(&c), ["a.png", "b.txt"]);
        assert_eq!(c.unfile(1).unwrap().name, "b.txt");
        assert_eq!((c.text(), c.files.len()), ("Look at [a.png] now", 1));
        assert!(!c.step_things(false), "it is the words' own Undo");
        c.editor.undo(false);
        c.settle_places();
        assert_eq!((c.text(), names(&c)), ("Look at [a.png] [b.txt] now", vec!["a.png", "b.txt"]));
        // All of it at once, and back in its order.
        c.editor.select_all();
        c.editor.insert("x");
        c.settle_places();
        assert!(c.files.is_empty());
        c.editor.undo(false);
        c.settle_places();
        assert_eq!((names(&c), marks(&c)), (vec!["a.png", "b.txt"], vec![Some("[a.png]"), Some("[b.txt]")]));
        // Sent, nothing of it comes into the next message.
        c.clear();
        assert!(!c.step_things(false));
        c.set("[a.png]");
        c.settle_places();
        assert!(c.files.is_empty());
    }

    /// Put there once more it has the name it had, and there is one of it,
    /// however far one goes back; another of its name has one of its own.
    #[test]
    fn what_was_taken_out_and_comes_once_more_is_there_once() {
        let mut c = field("Look at|");
        add(&mut c, "a.png");
        c.unfile(0);
        add(&mut c, "a.png");
        assert_eq!((c.text(), names(&c)), ("Look at [a.png] ", vec!["a.png"]));
        for (words, count) in [("Look at", 0), ("Look at [a.png] ", 1), ("Look at", 0)] {
            c.editor.undo(false);
            c.settle_places();
            assert_eq!((c.text().trim_end(), c.files.len()), (words.trim_end(), count));
        }
        let mut c = field("Look at|");
        add(&mut c, "a.png");
        c.unfile(0);
        let mut other = file("a.png");
        other.path = "/elsewhere/a.png".into();
        c.files.push(other);
        c.place_file();
        assert_eq!(marks(&c), [Some("[a.png (2)]")]);
    }

    /// What has no place in the words comes back by Undo too, before what
    /// was written earlier and after what was written since, and goes again
    /// by a step forth until something is written.
    #[test]
    fn undo_brings_back_what_stood_over_the_words() {
        let mut c = field("");
        add(&mut c, "a.png");
        c.quotes.push(quote("Terminal 3"));
        c.editor.insert("One");
        c.unquote(0);
        c.unfile(0);
        assert!(c.files.is_empty() && c.quotes.is_empty());
        assert!(c.step_things(false) && c.files.len() == 1);
        assert!(c.step_things(true) && c.files.is_empty());
        assert!(c.step_things(false) && c.step_things(false));
        assert_eq!((c.files.len(), c.quotes.len(), c.step_things(false)), (1, 1, false));
        c.unfile(0);
        c.editor.insert("s");
        assert!(!c.step_things(false), "the letter was written later");
        c.editor.undo(false);
        assert!(c.step_things(false));
        assert_eq!((c.text(), c.files.len()), ("One", 1));
        c.editor.undo(false);
        assert!(!c.step_things(true), "the words go forth first");
        c.editor.undo(true);
        assert!(c.step_things(true) && c.files.is_empty());
        assert!(c.step_things(false));
        c.editor.undo(false);
        c.editor.insert("Two");
        assert!(!c.step_things(true) && c.files.len() == 1, "nothing goes forth from other words");
    }

    /// A quote at its place is called by its file and lines, stands not over
    /// the words too, and the message says at its head which place is its.
    #[test]
    fn a_quote_has_its_place_and_the_message_says_which() {
        assert_eq!(["src/parser.rs:12-30", "src/parser.rs:12", "src/parser.rs", "Terminal 3", "github.com/rust-lang", "Claude Code’s answer", "a.rs:4-4"].map(quote_name), ["parser.rs, lines 12 to 30", "parser.rs, line 12", "parser.rs", "Terminal 3", "github.com/rust-lang", "Claude Code’s answer", "a.rs, line 4"]);
        let mut c = field("Why does| skip a tab?");
        c.quotes.push(quote("src/parser.rs:12-30"));
        c.place_quotes(0);
        assert_eq!(c.text(), "Why does [parser.rs, lines 12 to 30] skip a tab?");
        assert!(c.quotes_over().is_empty());
        let message = c.message();
        assert_eq!(message, "> **[parser.rs, lines 12 to 30]: src/parser.rs:12-30**\n> ```rust\n> let a = 1;\n> let b = 2;\n> ```\n\nWhy does [parser.rs, lines 12 to 30] skip a tab?");
        let (quotes, _) = chips::quoted(&message).unwrap();
        assert_eq!((quotes[0].from.as_str(), quotes[0].mark.as_deref()), ("src/parser.rs:12-30", Some("[parser.rs, lines 12 to 30]")));
        // In a block of code it is letters, and the quote is seen over them;
        // with these gone it stays.
        c.set("```\n[parser.rs, lines 12 to 30]\n```");
        c.settle_places();
        assert_eq!((c.quotes_over().len(), c.quotes[0].mark.is_some()), (1, true));
        c.set("```\n```");
        c.settle_places();
        assert_eq!((c.quotes_over().len(), c.quotes[0].mark.is_some()), (1, false));
    }

    /// A message taken back stands as it was written: its quotes apart, its
    /// pictures by their names. Sent again without a change it is the same;
    /// and what is no such message stays its words.
    #[test]
    fn a_message_taken_back_is_as_it_was_written() {
        let mut c = field("Compare| now");
        c.quotes.push(quote("src/parser.rs:12-30"));
        c.place_quotes(0);
        ["a.png", "b.png", "b.png"].iter().for_each(|name| add(&mut c, name));
        c.quotes.push(quote("Terminal 3"));
        let files = J::Arr(c.files.iter().map(|file| J::obj().with("path", file.path.display().to_string()).with("name", file.name.as_str())).collect());
        let sent = J::obj().with("text", c.message()).with("files", files);
        assert!(sent.str("text").unwrap().contains("[picture 3, b.png (2)] now"));
        let mut back = Composer::new(None);
        back.take(&apart(&sent));
        assert_eq!((back.text(), marks(&back)), (c.text(), marks(&c)));
        assert_eq!((back.quotes.clone(), back.message().as_str()), (c.quotes.clone(), sent.str("text").unwrap()));
        back.unfile(0);
        assert!(back.words_to_go().contains("[picture 1, b.png] [picture 2, b.png (2)] now"));
        for text in ["> said\n\nWhy?", "See [picture 2, b.png]", "> **You**\n>\n> a", "Plain"] {
            let message = J::obj().with("text", text);
            assert_eq!(apart(&message).text(), message.text());
        }
    }

    /// Another client's draft says where its files are, or leaves that out:
    /// then a file is known by its name. What says it badly has no place.
    #[test]
    fn the_places_of_a_draft_are_found_whoever_wrote_it() {
        let mut c = field("");
        c.take(&J::parse(r#"{"text":"See [b.png], [notes.txt] and [b.png (2)]","files":[{"path":"/w/a.png","name":"a.png"},{"path":"/w/b.png","name":"b.png"},{"path":"/v/b.png","name":"b.png","mark":"[b.png]"},{"path":"/w/notes.txt","name":"notes.txt"}],"quotes":[{"from":"notes.txt","text":"One","mark":"[notes.txt]"}]}"#).unwrap());
        assert_eq!(marks(&c), [None, Some("[b.png (2)]"), Some("[b.png]"), None]);
        assert_eq!((c.places_drawn().len(), c.quotes_over().len()), (3, 0));
        let mark = |mark: &str| told(&J::obj().with("mark", mark));
        assert_eq!(mark("[parser.rs, lines 12 to 30]").as_deref(), Some("[parser.rs, lines 12 to 30]"));
        for bad in ["", "a", "[]", "[ ]", "[a]b", "[a [b]]", "[a\nb]", &format!("[{}]", "a".repeat(TOLD + 1))] {
            assert_eq!(mark(bad), None, "{bad}");
        }
    }

    /// A long paste turned back into words has them where it stood.
    #[test]
    fn a_long_paste_is_words_again_where_it_stood() {
        let mut c = field("Read| and tell me");
        c.files.push(File { pasted: Some(90), name: "Pasted text.txt".into(), ..file("p.txt") });
        c.place_file();
        assert_eq!(c.text(), "Read [Pasted text] and tell me");
        assert!(c.file_as_words(0, "one\ntwo"));
        assert_eq!((c.text(), c.files.len()), ("Read one\ntwo and tell me", 0));
        c.editor.undo(false);
        c.settle_places();
        assert_eq!((c.text(), c.files.len()), ("Read [Pasted text] and tell me", 1));
    }
}

#[cfg(all(test, target_os = "linux"))]
mod asked {
    use super::super::asking::tests::heard::{chat, hears};
    use super::super::composer::Press;
    use super::super::view::Talk;
    use super::*;

    fn asked(talk: &Talk, what: &str) -> Vec<J> {
        talk.asked.iter().filter(|(_, request)| request.str("do") == Some(what)).map(|(_, request)| request.clone()).collect()
    }

    /// Taken off while it was on its way, nobody hears what is told of it.
    /// Back by Undo it is sent anew, from its beginning.
    #[test]
    fn a_file_that_comes_back_on_its_way_is_sent_anew() {
        let folder = std::env::temp_dir().join(format!("moonship-placed-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("orbit.txt"), "0123456789").unwrap();
        for words in ["Look at", ""] {
            let mut talk = chat();
            talk.composer.set(words);
            talk.attach(&[folder.join("orbit.txt").to_string_lossy().into_owned()]);
            assert_eq!(talk.composer.text(), if words.is_empty() { "" } else { "Look at [orbit.txt] " });
            let key = asked(&talk, "file")[0].str("key").unwrap().to_owned();
            talk.dock_press(Press::Unfile(0));
            assert_eq!((talk.composer.text().trim_end(), talk.composer.files.len()), (words, 0));
            hears(&mut talk, &[format!(r#"{{"re":"{key}","ok":true,"file":"f1"}}"#)]);
            assert!(asked(&talk, "part").is_empty());
            talk.asked.clear();
            if !talk.composer.step_things(false) {
                talk.composer.editor.undo(false);
            }
            talk.after_edit();
            assert_eq!((talk.composer.files.len(), asked(&talk, "file").len()), (1, 1), "{words}");
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A message that waits stands in the field as it was written, its quotes
    /// apart from its words; sent without a change it is the same, and one
    /// that had gone by then leaves nothing of it in the field.
    #[test]
    fn a_waiting_message_is_changed_as_it_was_written() {
        let words = "> **[a.rs, line 4]: src/a.rs:4**\n> ```rust\n> let a = 1;\n> ```\n\nWhy [a.rs, line 4]?";
        let waits = J::obj().with("id", "w1").with("kind", "user").with("at", 1.).with("text", words).with("state", "waiting");
        let waits = [J::obj().with("set", J::Arr(vec![waits])).text(), r#"{"state":{"can":["change","move","queue"],"queue":["w1"]}}"#.to_owned()];
        let mut talk = chat();
        hears(&mut talk, &waits);
        talk.dock_press(Press::Edit("w1".into()));
        assert_eq!((talk.composer.text(), talk.composer.quotes.len(), talk.composer.quotes_over().len()), ("Why [a.rs, line 4]?", 1, 0));
        assert!(talk.send(false));
        assert_eq!(asked(&talk, "edit")[0].str("text"), Some(words));

        let mut talk = chat();
        hears(&mut talk, &waits);
        talk.dock_press(Press::Edit("w1".into()));
        let key = asked(&talk, "change")[0].str("key").unwrap().to_owned();
        hears(&mut talk, &[format!(r#"{{"re":"{key}","error":"It went to the agent before it could be edited."}}"#)]);
        assert_eq!((talk.composer.text(), talk.composer.quotes.len()), ("", 0));
    }
}

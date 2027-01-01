//! Find in a chat (⌘F): the words looked for in the whole conversation,
//! folded turns, closed thoughts and what commands printed too, as they read
//! and not as they were written. It begins where somebody reads. The match
//! shown is opened where it folds and brought into view (`found`). Of what is
//! not held here its program says where the words are (0.49); that comes once
//! it is gone to.

use super::change;
use super::feed::{Joined, lacks};
use super::found::{self, Began, Opened};
use super::markdown::{self, Block};
use super::model::{Conversation, Item};
use super::text::Laid;
use super::view::Talk;
use crate::chat::js::J;
use crate::letters;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::time::{Duration, Instant};

/// How long after the last letter the program is asked, and how many times:
/// it tells a hundred items at once.
const RESTS: Duration = Duration::from_millis(150);
const ASKS: u8 = 30;

#[derive(Debug, Default)]
pub struct Find {
    /// What the bar says, and that as it is looked for: nothing for blanks.
    typed: String,
    pub query: String,
    /// What each item says, by its id.
    texts: HashMap<String, Text>,
    /// Every match, in the order of the conversation: an item, and which of
    /// its matches.
    pub hits: Vec<(String, usize)>,
    /// The one shown.
    pub at: Option<usize>,
    /// The one shown is another than was, not brought into view yet.
    pub comes: bool,
    /// The letters before the match Search found, on its line, and those
    /// from it on: until that is shown, or another was gone to.
    sought: Option<(String, String)>,
    version: u64,
    /// What the program told, where it can find.
    far: Option<Far>,
    /// Where somebody read as this was looked for: the first match from there
    /// on is the one shown.
    reads: Option<Reads>,
    /// From where the next letters are looked for, and whether another match
    /// was gone to since: from that one then.
    pub(super) began: Option<Began>,
    pub(super) stepped: bool,
    /// What was opened for the match shown.
    pub(super) opened: Option<Opened>,
    /// The step that was asked for whole, for a match in what it printed that
    /// is not held.
    pub(super) whole: Option<String>,
    /// The end was followed as the match shown came into sight where it was:
    /// it is again once the find is over, unless somebody moved on, as the
    /// count of their moves says.
    pub(super) follows: Option<u64>,
}

/// A place in the conversation: an item, and which of its matches is the
/// first from there on, where one is.
#[derive(Debug)]
pub(super) struct Reads {
    pub at: f64,
    pub id: String,
    pub under: Option<usize>,
}

/// What the program found: in the order of the conversation, with what is
/// held here meanwhile.
#[derive(Debug, Default)]
struct Far {
    /// When it is asked, or asked on from an item; none while an answer is
    /// awaited, or all of it came.
    due: Option<(Instant, Option<String>)>,
    /// The words and the item it was asked with last, until that is
    /// answered: whatever else comes is an answer of before.
    asked: Option<(String, Option<String>)>,
    asks: u8,
    all: bool,
    found: Vec<Told>,
}

/// An item it found: its place, how many times it has the words, and the
/// turn it is in.
#[derive(Debug)]
struct Told {
    id: String,
    at: f64,
    times: usize,
    turn: Option<String>,
    /// Whether some of those are in what it printed or changed.
    came: bool,
}

/// Where matches are, and which of them Search found.
type Hits = (Vec<(usize, usize)>, Option<usize>);

/// An item's words, what they are of, where their matches are and which of
/// those is the one Search found: none where they were not looked through for
/// what is looked for now.
#[derive(Debug)]
struct Text {
    /// The item's change, and whether part of it stands elsewhere.
    of: (u64, bool),
    words: String,
    hits: Option<Hits>,
    /// How many the program knows of beside, in what is not held of it.
    more: usize,
}

/// Where the matches of an item are in its words (`found::words`), and how
/// many more the program knows of in what is not held.
#[derive(Debug, Clone, Copy)]
pub(super) struct Matches<'f> {
    pub at: &'f [(usize, usize)],
    pub more: usize,
}

impl Find {
    /// What it looks for next was found by Search, with `before` before it
    /// on its line and `on` from it on: that match is the one shown.
    pub fn begin(&mut self, before: &str, on: &str) {
        *self = Find { sought: Some((alone(before), alone(on))).filter(|(_, on)| !on.is_empty()), ..Find::default() };
    }

    /// Whether the match Search found is still to be shown.
    pub(super) fn is_sought(&self) -> bool {
        self.sought.is_some()
    }

    /// Looks for `typed` again where it or the conversation changed; the
    /// match shown stays where it still is, else it is the first from where
    /// somebody reads, or the last where that is not known. Whether what is
    /// looked for changed.
    pub fn look(&mut self, conv: &Conversation, typed: &str) -> bool {
        let query = if typed.trim().is_empty() { String::new() } else { letters::typed(typed) };
        let new = query != self.query;
        let far = conv.hello.flag("find");
        if !new && conv.version() == self.version && typed == self.typed && far == self.far.is_some() {
            return false;
        }
        let kept = if new { None } else { self.at.and_then(|k| self.hits.get(k).cloned()) };
        let counted = kept.as_ref().and_then(|(id, _)| self.counted_in(id));
        (self.typed, self.query, self.version) = (typed.to_owned(), query, conv.version());
        if new {
            (self.reads, self.whole) = (None, None);
        }
        if new || far != self.far.is_some() {
            // An empty field asks nothing, and so waits for nothing: the window
            // would be woken for it again and again.
            let due = (!self.query.is_empty()).then(|| (Instant::now() + RESTS, None));
            self.far = far.then(|| Far { due, ..Far::default() });
        }
        if self.query.is_empty() {
            self.hits.clear();
            self.at = None;
            return new;
        }
        if new {
            self.texts.values_mut().for_each(|text| text.hits = None);
        }
        // The match Search found, in the last message that has it.
        let mut there = None;
        // What the program found and is not held stands in its place. Of what
        // a step printed or changed a part alone may be held.
        let found = || self.far.iter().flat_map(|far| &far.found);
        let mut told = found().filter(|told| conv.get(&told.id).is_none()).peekable();
        let came: HashMap<&str, usize> = found().filter(|told| told.came).map(|told| (told.id.as_str(), told.times)).collect();
        // The steps a sub-agent's own words stand under; and the plan of a
        // turn that runs is over the field.
        let says: HashSet<&str> = conv.items.iter().filter(|item| item.kind == "text").filter_map(|item| item.inside.as_deref()).collect();
        let runs = conv.running().map(|turn| turn.id.as_str());
        let elsewhere = |item: &Item| if item.kind == "plan" { runs.is_some() && item.turn.as_deref() == runs } else { says.contains(item.id.as_str()) };
        let mut joined = Joined::default();
        let mut hits = vec![];
        for item in conv.items.iter().filter(|item| self.far.is_some() || !conv.alone(item)) {
            while let Some(told) = told.next_if(|told| told.at < item.at) {
                hits.extend((0..told.times).map(|k| (told.id.clone(), k)));
            }
            let of = (item.rev, elsewhere(item));
            let read = || Text { of, words: found::words(conv, item, of.1), hits: None, more: 0 };
            let text = self.texts.entry(item.id.clone()).or_insert_with(read);
            if text.of != of {
                *text = read();
            }
            // Once for each item, however many matches it has and however
            // many older ones come after it.
            let (at, sought) = text.hits.get_or_insert_with(|| {
                let places = places(&text.words, &self.query);
                let sought = self.sought.as_ref().and_then(|(before, on)| known(&text.words, &places, before, on));
                (places, sought)
            });
            let n = at.len();
            // The line of one that has none of its own says it once for all.
            let from = if joined.has(item) && n > 0 { found::in_its_line(item, &self.query) } else { 0 };
            there = sought.map(|k| hits.len() + k.saturating_sub(from)).or(there);
            text.more = came.get(item.id.as_str()).filter(|_| lacks(item) || change::cut(item)).map_or(0, |told| told.saturating_sub(n));
            hits.extend((from..n + text.more).map(|k| (item.id.clone(), k)));
        }
        for told in told {
            hits.extend((0..told.times).map(|k| (told.id.clone(), k)));
        }
        self.hits = hits;
        // What the program knows of beside was printed before what is held:
        // the one shown is as far from the last as it was.
        let kept = kept.map(|(id, k)| match (counted, self.counted_in(&id), conv.get(&id)) {
            (Some((n, more)), Some((now, beside)), Some(item)) if more != beside && k >= found::in_its_line(item, &self.query) => (id, (k + now + beside).saturating_sub(n + more)),
            _ => (id, k),
        });
        let had = self.at.take().filter(|_| !new);
        // It may have fewer as it reads than as it was written.
        let still = |(id, k): (String, usize)| self.hits.iter().rposition(|hit| hit.0 == id && hit.1 <= k);
        self.at = kept.and_then(still).or_else(|| self.first(conv));
        self.comes |= had.is_none() && self.at.is_some();
        if self.sought.is_some() && there.is_some() {
            self.sought = None;
            (self.at, self.comes) = (there, true);
        }
        new
    }

    /// The first match from where somebody reads on, else the last before
    /// that.
    fn first(&self, conv: &Conversation) -> Option<usize> {
        let last = self.hits.len().checked_sub(1)?;
        let Some(reads) = &self.reads else { return Some(last) };
        let told = |id: &str| self.far.iter().flat_map(|far| &far.found).find(|told| told.id == id).map(|told| told.at);
        let over = |(id, nth): &(String, usize)| match *id == reads.id {
            true => reads.under.is_none_or(|under| *nth < under),
            false => conv.get(id).map(|item| item.at).or_else(|| told(id)).is_some_and(|at| at < reads.at),
        };
        Some(self.hits.partition_point(over).min(last))
    }

    /// Somebody reads at `reads` as this is looked for, and goes on from
    /// `began` with the next letters.
    pub(super) fn begins(&mut self, conv: &Conversation, reads: Reads, began: Began) {
        (self.reads, self.began, self.stepped) = (Some(reads), Some(began), false);
        self.at = self.first(conv);
        self.comes = self.at.is_some();
    }

    /// How many matches item `id` has in what is held of it, and beside that.
    fn counted_in(&self, id: &str) -> Option<(usize, usize)> {
        self.matches(id).map(|matches| (matches.at.len(), matches.more))
    }

    /// The matches of item `id`, where that is held.
    pub(super) fn matches(&self, id: &str) -> Option<Matches<'_>> {
        let text = self.texts.get(id)?;
        text.hits.as_ref().map(|(at, _)| Matches { at, more: text.more })
    }

    /// Whether older messages may have what is looked for: none held has, and
    /// no program says which have; or not the match Search found.
    pub fn seeks(&self) -> bool {
        !self.query.is_empty() && (self.hits.is_empty() && self.far.is_none() || self.sought.is_some())
    }

    /// Whether every turn has to be here for its words to be found.
    pub fn reads_all(&self) -> bool {
        !self.query.is_empty() && (self.far.is_none() || self.sought.is_some())
    }

    /// The conversation is told anew: its program is asked again.
    pub fn renew(&mut self) {
        self.far = None;
    }

    /// Whether the program may still find more.
    pub fn looks(&self) -> bool {
        self.far.as_ref().is_some_and(|far| !far.all)
    }

    /// The match shown, where its item is not held: its place in the
    /// conversation and its turn.
    pub fn awaited(&self, conv: &Conversation) -> Option<(f64, Option<&str>)> {
        let (id, _) = self.current().filter(|_| self.comes)?;
        let told = self.far.as_ref()?.found.iter().find(|told| told.id == *id && conv.get(id).is_none())?;
        Some((told.at, told.turn.as_deref()))
    }

    /// What it asks its program, once the typing rests.
    fn asks(&mut self) -> Option<J> {
        let far = self.far.as_mut().filter(|_| !self.query.is_empty())?;
        let (_, before) = far.due.take_if(|(at, _)| *at <= Instant::now())?;
        far.asks += 1;
        far.asked = Some((self.typed.trim().to_owned(), before.clone()));
        let request = J::obj().with("do", "find").with("words", self.typed.trim()).with("out", true);
        Some(match before {
            Some(id) => request.with("before", id),
            None => request,
        })
    }

    /// It asks at once, not once the typing rests.
    #[cfg(test)]
    pub(super) fn asks_now(&mut self) -> J {
        self.far.as_mut().unwrap().due = Some((Instant::now(), None));
        self.asks().unwrap()
    }

    /// What the program found, the newest first.
    fn told(&mut self, asked: &J, answer: &J) {
        // By what it was asked, not by what stands in the field: in that only
        // the case of a letter may have changed since, which is all the same.
        let asked = asked.str("words").map(|words| (words.to_owned(), asked.str("before").map(str::to_owned)));
        let Some(far) = self.far.as_mut().filter(|far| asked.is_some() && far.asked == asked) else { return };
        far.asked = None;
        let told = |found: &J| {
            let times = found.num("times").unwrap_or(1.) as usize;
            Some(Told { id: found.str("id")?.to_owned(), at: found.num("at")?, times, turn: found.str("turn").map(str::to_owned), came: found.num("out").is_some_and(|out| out > 0.) })
        };
        let found: Vec<Told> = answer.arr("found").iter().rev().filter_map(told).collect();
        far.found.splice(0..0, found);
        let on = answer.str("before").filter(|_| far.asks < ASKS);
        far.due = on.map(|id| (Instant::now(), Some(id.to_owned())));
        far.all = on.is_none();
        // It is looked through again with these.
        self.version = 0;
    }

    /// Moves to the match before the one shown, or after it, round at the
    /// ends.
    pub fn step(&mut self, older: bool) {
        let n = self.hits.len();
        if n == 0 {
            return;
        }
        self.sought = None;
        (self.comes, self.stepped) = (true, true);
        self.at = Some(match self.at {
            Some(k) if older => (k + n - 1) % n,
            Some(k) => (k + 1) % n,
            None => n - 1,
        });
    }

    /// The match shown: its item and which of the item's matches.
    pub fn current(&self) -> Option<&(String, usize)> {
        self.hits.get(self.at?)
    }

    /// Looks again for what the bar said, where the conversation changed.
    pub fn refresh(&mut self, conv: &Conversation) {
        let typed = std::mem::take(&mut self.typed);
        self.look(conv, &typed);
    }

    /// Which match is shown of how many, from the first in the conversation
    /// on, and whether none was found.
    pub fn count(&self) -> (Option<(u32, u32)>, bool) {
        let count = self.at.map(|k| (k as u32 + 1, self.hits.len() as u32));
        (count, !self.query.is_empty() && self.hits.is_empty())
    }
}

impl Talk {
    /// Has the program look for what the find bar says, once the typing
    /// rests, and on where it did not come to the beginning.
    pub(super) fn ask_find(&mut self) {
        let Some(find) = self.find.as_mut().filter(|_| self.line.is_some() && self.lost.is_none()) else { return };
        if let Some(request) = find.asks() {
            self.ask(request);
        } else if let Some((due, _)) = find.far.as_ref().and_then(|far| far.due.as_ref()) {
            self.waker.wake_after(due.saturating_duration_since(Instant::now()) + Duration::from_millis(1));
        }
    }

    pub(super) fn find_told(&mut self, asked: &J, answer: &J) {
        if let Some(find) = &mut self.find {
            find.told(asked, answer);
            find.refresh(&self.conv);
        }
        self.ask_find();
    }
}

/// The letters and figures of these words alone, the same as a chat shows
/// them and as they were written; and where each line ends.
fn alone(words: &str) -> String {
    letters::folded(words).chars().filter(|c| c.is_alphanumeric() || *c == '\n').collect()
}

/// Which of these places in `words` Search found: the first with the letters
/// `before` before it on its line and `on` from it on, as it shows the first
/// line of a message that has the words. A log pasted as one message may have
/// them on each of its thousands of lines: its letters are read once, and of
/// them only as many compared for each place as are sought.
fn known(words: &str, places: &[(usize, usize)], before: &str, on: &str) -> Option<usize> {
    // Where among the letters each place begins.
    let mut begins = Vec::with_capacity(places.len());
    let (mut read, mut from) = (String::with_capacity(words.len()), 0);
    for &(at, _) in places {
        read += &alone(&words[from..at]);
        begins.push(read.len());
        from = at;
    }
    read += &alone(&words[from..]);
    begins.iter().position(|&at| {
        // A list is shown without the figures it was written with.
        let mut line = read[..at].chars().rev().take_while(|c| *c != '\n').zip(before.chars().rev());
        read[at..].starts_with(on) && line.all(|(shown, written)| shown == written)
    })
}

/// The words of Markdown blocks, a line for each.
pub(super) fn shown(blocks: &[Block], out: &mut String) {
    let spans = |spans: &[markdown::Span], out: &mut String| {
        for span in spans {
            out.push_str(&span.text);
        }
        out.push('\n');
    };
    for block in blocks {
        match block {
            Block::Paragraph(s) | Block::Heading(_, s) => spans(s, out),
            Block::Code { text, .. } => {
                out.push_str(text);
                out.push('\n');
            }
            Block::Formula { written, .. } => spans(written, out),
            Block::Quote(inner) | Block::Callout { blocks: inner, .. } => shown(inner, out),
            Block::Folded { title, blocks, .. } => {
                if !title.is_empty() {
                    spans(title, out);
                }
                shown(blocks, out);
            }
            Block::List { items, .. } => items.iter().for_each(|item| shown(&item.blocks, out)),
            Block::Notes(notes) => notes.iter().for_each(|note| shown(&note.blocks, out)),
            Block::Rule => {}
            Block::Page(page) => {
                out.push_str(&page.title);
                out.push('\n');
            }
            Block::Pictures(all) => {
                out.push_str(&super::shown::words(all));
                out.push('\n');
            }
            Block::Table { head, rows, .. } => {
                for row in std::iter::once(head).chain(rows) {
                    for cell in row {
                        spans(cell, out);
                    }
                }
            }
        }
    }
}

/// The parts of `blocks` that fold and have what is looked for in them, each
/// by where it was written, and whether it is open at first.
pub(super) fn folded_with(blocks: &[Block], query: &str, out: &mut Vec<(usize, bool)>) {
    for block in blocks {
        match block {
            Block::Folded { at, blocks, open, .. } => {
                let mut words = String::new();
                shown(blocks, &mut words);
                if !places(&words, query).is_empty() {
                    out.push((*at, *open));
                    folded_with(blocks, query, out);
                }
            }
            Block::Quote(blocks) | Block::Callout { blocks, .. } => folded_with(blocks, query, out),
            Block::List { items, .. } => items.iter().for_each(|item| folded_with(&item.blocks, query, out)),
            Block::Notes(notes) => notes.iter().for_each(|note| folded_with(&note.blocks, query, out)),
            _ => {}
        }
    }
}

/// Where what is looked for is, as `letters::meant` tells it.
pub(super) fn places(text: &str, query: &str) -> Vec<(usize, usize)> {
    letters::places(text, query, letters::meant, |_, _| true)
}

/// The text of laid out words as it was before it was broken into lines, and
/// each line's part of it.
pub(super) fn read(laid: &Laid) -> (String, Vec<Range<usize>>) {
    let (mut text, mut lines) = (String::new(), Vec::with_capacity(laid.lines.len()));
    for line in &laid.lines {
        match line.goes_on {
            Some(blanks) => text.extend(std::iter::repeat_n(' ', blanks)),
            None => text.push('\n'),
        }
        let start = text.len();
        for run in &line.runs {
            // What the agent did not write is not found, and has its room.
            if run.looks & super::markdown::ADDED != 0 {
                text.extend(run.text.chars().map(|_| '\u{1}'));
            } else {
                text.push_str(&run.text);
            }
        }
        lines.push(start..text.len());
    }
    (text, lines)
}

/// Where `query` is in text laid out in lines, a match after another as they
/// are counted: each line it is on, and its characters there. One where a
/// line was full is on two or more.
pub fn on_lines(laid: &Laid, query: &str) -> Vec<Vec<(usize, Range<usize>)>> {
    let (text, lines) = read(laid);
    let parts = |(from, to): (usize, usize)| {
        let first = lines.partition_point(|line| line.end <= from);
        let on = lines.iter().enumerate().skip(first).take_while(|(_, line)| line.start < to);
        let chars = |line: &Range<usize>, at: usize| text[line.start..crate::between(at, line.start, line.end)].chars().count();
        on.map(|(n, line)| (n, chars(line, from)..chars(line, to))).filter(|(_, part)| !part.is_empty()).collect()
    };
    places(&text, query).into_iter().map(parts).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::js::J;

    fn conversation(lines: &[&str]) -> Conversation {
        let mut c = Conversation::default();
        c.apply(&J::parse(r#"{"hello":1,"epoch":"e","name":"Claude Code"}"#).unwrap());
        for line in lines {
            c.apply(&J::parse(line).unwrap());
        }
        c
    }

    /// What is folded is found, with its title before it, and which parts
    /// have to open for that is known: in one another both.
    #[test]
    fn what_is_folded_is_found_and_known_by_where_it_was_written() {
        let text = "Idle.\n\n<details>\n<summary>An idle title</summary>\n\n- <details>\n  <summary>In it</summary>\n\n  idle frames\n\n  </details>\n</details>\n\n<details open>\nidle too\n</details>\n\n> [!TIP]\n> <details>\n> none\n> </details>";
        let blocks = markdown::parse(text, false);
        let mut words = String::new();
        shown(&blocks, &mut words);
        assert_eq!(words, "Idle.\nAn idle title\nIn it\nidle frames\nidle too\nnone\n");
        let with = |query: &str| {
            let mut out = vec![];
            folded_with(&blocks, &letters::typed(query), &mut out);
            out.into_iter().map(|(at, open)| (text[..at].matches("<details").count(), open)).collect::<Vec<_>>()
        };
        assert_eq!(with("idle"), [(0, false), (1, false), (2, true)]);
        assert_eq!(with("in it"), [(0, false)]);
        assert_eq!(with("NONE"), [(3, false)]);
        assert!(with("title").is_empty());
    }

    #[test]
    fn find_reads_the_words_as_shown_in_every_item_and_goes_round() {
        let mut c = conversation(&[
            r#"{"set":[{"id":"i1","kind":"user","text":"Skip İdle frames"},{"id":"i2","kind":"turn","end":"done","ms":1000},{"id":"i3","kind":"thought","turn":"i2","text":"idle frames cost"},{"id":"i4","kind":"text","turn":"i2","text":"Idle **frames** cost *nothing*; idle\n\n| a | b |\n|---|---|\n| idle | x |"}]}"#,
        ]);
        let mut find = Find::default();
        assert!(find.look(&c, "IDLE"));
        // The bold and the table are read as shown; "İ" is "i" here.
        assert_eq!(find.hits.len(), 5, "{:?}", find.hits);
        assert_eq!(find.current(), Some(&("i4".to_owned(), 2)));
        assert!(find.look(&c, "idle frames cost"));
        assert_eq!(find.hits, [("i3".to_owned(), 0), ("i4".to_owned(), 0)]);
        // Counted from the first that was said.
        assert_eq!(find.count(), (Some((2, 2)), false));
        find.step(false);
        assert_eq!(find.count(), (Some((1, 2)), false));
        find.step(true);
        find.step(true);
        assert_eq!(find.current(), Some(&("i3".to_owned(), 0)));
        // What streams in is found, and the match shown stays.
        c.apply(&J::parse(r#"{"set":[{"id":"i5","kind":"user","text":"idle frames cost more?"}]}"#).unwrap());
        let shown = find.current().cloned();
        assert!(!find.look(&c, "idle frames cost"));
        assert_eq!((find.hits.len(), find.current().cloned()), (3, shown));
        assert!(find.look(&c, "nowhere"));
        assert_eq!(find.count(), (None, true));
        assert!(find.look(&c, "  "));
        assert_eq!(find.count(), (None, false));
    }

    /// The window is woken for what a find waits for, each time a moment
    /// later where that is due: an empty field, as it opens or once it was
    /// emptied, waits for nothing, or the window would go round for it.
    #[test]
    fn an_empty_field_waits_for_nothing_of_its_program() {
        let mut c = conversation(&[r#"{"set":[{"id":"i1","kind":"user","text":"Skip idle frames"}]}"#]);
        c.apply(&J::parse(r#"{"hello":1,"epoch":"e","name":"Claude Code","find":true}"#).unwrap());
        let waits = |find: &Find| find.far.as_ref().is_some_and(|far| far.due.is_some());
        let mut find = Find::default();
        find.look(&c, "");
        assert!(find.far.is_some() && !waits(&find));
        assert!(find.look(&c, "idle") && waits(&find));
        assert!(find.look(&c, " ") && !waits(&find));
        assert!(find.asks().is_none());
        assert!(find.look(&c, "frames") && waits(&find));
    }

    /// The program looks without regard to case: what it finds is taken also
    /// where only that changed meanwhile, and nobody asks it a second time.
    #[test]
    fn what_was_asked_counts_also_where_only_the_case_of_a_letter_changed_since() {
        let mut c = conversation(&[r#"{"set":[{"id":"i9","kind":"user","at":90,"text":"Skip idle frames"}]}"#]);
        c.apply(&J::parse(r#"{"hello":1,"epoch":"e","name":"Claude Code","find":true}"#).unwrap());
        let found = J::parse(r#"{"found":[{"id":"i2","at":20}]}"#).unwrap();
        let mut find = Find::default();
        find.look(&c, "Idle");
        let asked = find.asks_now();
        assert!(!find.look(&c, "idle"));
        find.told(&asked, &found);
        find.refresh(&c);
        assert_eq!((find.count(), find.looks()), ((Some((2, 2)), false), false));
        // Looked for twice, with other words between: each is told once.
        find.look(&c, "frames");
        find.look(&c, "Idle");
        let again = find.asks_now();
        assert_eq!(again, asked);
        find.told(&asked, &found);
        find.told(&again, &found);
        find.refresh(&c);
        assert_eq!(find.count(), (Some((2, 2)), false));
    }

    #[test]
    fn a_word_is_found_as_it_was_typed_in_any_case_and_its_place_is_counted_in_characters() {
        let laid = super::super::text::markdown("Şu Işık, bu isik ve IŞIK, this is iş", false, 700., super::super::text::Ink::Label);
        let on = |query: &str| on_lines(&laid, query).into_iter().flatten().collect::<Vec<_>>();
        assert_eq!(on("isik"), [(0, 3..7), (0, 12..16), (0, 20..24)]);
        assert_eq!(on("ışık"), [(0, 3..7), (0, 20..24)]);
        // An I is the great i too; "this" and "is" have no ş.
        assert_eq!(on("iş"), [(0, 3..5), (0, 20..22), (0, 34..36)]);
        assert!(on("").is_empty());
        let mut find = Find::default();
        let c = conversation(&[r#"{"set":[{"id":"i1","kind":"user","text":"Şu Işık, bu isik ve IŞIK, this is iş"}]}"#]);
        for (typed, n) in [("isik", 3), ("IŞIK", 2), ("ışık", 2), ("iş", 3), ("İŞ", 3), ("is", 6)] {
            find.look(&c, typed);
            assert_eq!(find.hits.len(), n, "{typed}");
        }
    }

    /// What is counted is there where it is drawn too, as the whole of it.
    #[test]
    fn what_is_counted_is_there_where_it_is_drawn_too() {
        use super::super::drawing::{self, What, tests::said};
        let source = "Idle $idle$ words\n\n```mermaid\ngantt\n  idle :idle, 1d\n```\n\n$$idle$$";
        said(What::Line, "idle", Ok((30., 20.)));
        said(What::Diagram, "gantt\n  idle :idle, 1d", Ok((300., 120.)));
        said(What::Block, "idle", Ok((30., 20.)));
        let (mut c, mut find) = (conversation(&[]), Find::default());
        c.apply(&J::obj().with("set", J::Arr(vec![J::obj().with("id", "i1").with("kind", "text").with("text", source)])));
        find.look(&c, "idle");
        let drawn = drawing::markdown(source, false, 600., super::super::text::Ink::Label, &Default::default());
        let bare = super::super::text::markdown(source, false, 600., super::super::text::Ink::Label);
        assert_eq!((find.hits.len(), on_lines(&drawn, "idle").len(), on_lines(&bare, "idle").len()), (5, 5, 5));
        assert!(on_lines(&drawn, "idle").iter().all(|on| !on.is_empty()));
    }

    /// So is what a picture says that stands in its answer, or that is not
    /// there, and what is in two that stand beside each other.
    #[test]
    fn what_a_picture_says_is_counted_where_it_stands() {
        use super::super::{feed, shown::tests as shown};
        let source = "First one\n\n![Page one](a.png \"now\") ![Page two](b.png)\n\n![](one.png)\n\nlast one";
        let item = shown::answer(source, &[shown::there("a.png", 100, 50), shown::there("b.png", 100, 50), shown::none("one.png", "gone")].join(","));
        let laid = feed::lay(&item, feed::Lay::Markdown(700.), &Default::default());
        let mut c = conversation(&[]);
        c.apply(&J::obj().with("set", J::Arr(vec![item.j.clone()])));
        for (query, times) in [("one", 4), ("one page", 1), ("page two", 1), ("now", 0), ("a.png", 0), ("picture", 0)] {
            let mut find = Find::default();
            find.look(&c, query);
            assert_eq!((find.hits.len(), on_lines(&laid, query).len()), (times, times), "{query}");
        }
    }

    /// Every match that is counted is on the lines, however narrow they are:
    /// also one that a full line broke at a space, or within a long word.
    #[test]
    fn what_is_counted_is_on_the_lines_where_they_break_it_too() {
        let said = "Idle frames cost nothing, and idle  frames are skipped.\n\nA_very_long_name_with_idle_frames_in_it\n\n```\nlet idle frames = idle_frames(1);\n```\n\n| idle frames | cost |\n|---|---|\n| idle frames | idle |";
        let item = J::obj().with("set", J::Arr(vec![J::obj().with("id", "i1").with("kind", "text").with("text", said)]));
        let mut c = conversation(&[]);
        c.apply(&item);
        for query in ["idle frames", "idle", "frames cost", "very_long_name_with", "let idle", "idle frames ="] {
            let mut find = Find::default();
            find.look(&c, query);
            assert!(!find.hits.is_empty(), "{query}");
            for room in [60., 90., 140., 200., 320., 720.] {
                let laid = super::super::text::markdown(said, false, room, super::super::text::Ink::Label);
                let found = on_lines(&laid, query);
                assert_eq!(found.len(), find.hits.len(), "{query} in {room}");
                for lines in found {
                    let read = |(n, part): &(usize, Range<usize>)| laid.lines[*n].runs.iter().flat_map(|run| run.text.chars()).skip(part.start).take(part.len()).collect::<String>();
                    let read: Vec<String> = lines.iter().map(read).collect();
                    assert_eq!(letters::typed(&read.concat()).replace(' ', ""), query.replace(' ', ""), "{query} in {room}: {read:?}");
                }
            }
        }
        // Lines that were written apart are never one.
        let laid = super::super::text::markdown("idle\n\nframes", false, 300., super::super::text::Ink::Label);
        assert!(on_lines(&laid, "idle frames").is_empty() && on_lines(&laid, "idleframes").is_empty());
    }

    /// The program says where the words are in what is not held: those stand
    /// in their place, and are counted as they read once they are here.
    #[test]
    fn what_the_program_found_is_counted_in_its_place_and_comes_as_it_is_gone_to() {
        let mut c = Conversation::default();
        c.apply(&J::parse(r#"{"hello":1,"epoch":"e","find":true,"part":{"from":50,"more":true,"left":{"t5":2}}}"#).unwrap());
        c.apply(&J::parse(r#"{"n":1,"set":[{"id":"t5","kind":"turn","at":51,"end":"done"},{"id":"x5","kind":"text","at":60,"text":"the jitter"}]}"#).unwrap());
        let mut find = Find::default();
        find.look(&c, "jitter");
        // Nothing is asked while somebody types, and one that is not held is
        // no reason to read all of it.
        assert!(find.asks().is_none() && find.looks() && !find.seeks() && !find.reads_all());
        let asked = find.asks_now();
        assert_eq!((asked.str("do"), asked.str("words"), find.asks().is_none()), (Some("find"), Some("jitter"), true));
        // What came for other words is let go.
        find.told(&J::obj().with("words", "jit"), &J::parse(r#"{"found":[{"id":"u0","at":1}]}"#).unwrap());
        find.told(&asked, &J::parse(r#"{"found":[{"id":"x5","at":60},{"id":"s5","at":55,"turn":"t5"},{"id":"u2","at":20,"times":2}],"more":true,"before":"u2"}"#).unwrap());
        find.refresh(&c);
        assert_eq!((find.count(), find.looks()), ((Some((4, 4)), false), true));
        let on = find.asks().unwrap();
        assert_eq!(on.str("before"), Some("u2"));
        find.told(&on, &J::parse(r#"{"found":[]}"#).unwrap());
        find.refresh(&c);
        assert!(!find.looks() && find.asks().is_none());
        // The step is in a turn that was told folded, the message on a page.
        find.comes = false;
        assert_eq!(find.awaited(&c), None);
        find.step(true);
        assert_eq!(find.awaited(&c), Some((55., Some("t5"))));
        find.step(true);
        assert_eq!((find.current(), find.awaited(&c)), (Some(&("u2".to_owned(), 1)), Some((20., None))));
        // As it reads it has them once.
        c.older(&J::parse(r#"{"items":[{"id":"u2","kind":"user","at":20,"text":"Which jitter?"}],"more":false}"#).unwrap());
        find.refresh(&c);
        assert_eq!((find.current(), find.awaited(&c), find.count().0), (Some(&("u2".to_owned(), 0)), None, Some((1, 3))));
    }

    /// Something else is looked for from where somebody reads: the first from
    /// there on is shown, in the item they are at from the line that is at
    /// the top; and where all are before it, the last of those. What the
    /// program tells later is chosen from in the same way.
    #[test]
    fn the_first_match_from_where_one_reads_is_shown_else_the_last_before_that() {
        let said = |id: &str, at: usize, text: &str| format!(r#"{{"set":[{{"id":"{id}","kind":"text","at":{at},"text":"{text}"}}]}}"#);
        let c = conversation(&[&said("a", 1, "jitter, and jitter"), &said("b", 2, "jitter once, twice jitter, and jitter"), &said("c", 3, "nothing"), &said("d", 4, "backoff")]);
        let reads = |at: f64, id: &str, under: Option<usize>| (Reads { at, id: id.to_owned(), under }, Began::default());
        let shown = |typed: &str, (reads, began): (Reads, Began)| {
            let mut find = Find::default();
            find.look(&c, typed);
            find.begins(&c, reads, began);
            (find.comes, find.current().cloned().map(|(id, nth)| format!("{id}{nth}")), find.count().0)
        };
        assert_eq!(shown("jitter", reads(1., "a", Some(0))), (true, Some("a0".into()), Some((1, 5))));
        assert_eq!(shown("jitter", reads(1., "a", None)), (true, Some("b0".into()), Some((3, 5))));
        assert_eq!(shown("jitter", reads(2., "b", Some(2))), (true, Some("b2".into()), Some((5, 5))));
        assert_eq!(shown("jitter", reads(3., "c", None)), (true, Some("b2".into()), Some((5, 5))));
        assert_eq!(shown("backoff", reads(2., "b", None)), (true, Some("d0".into()), Some((1, 1))));
        assert_eq!(shown("nowhere", reads(2., "b", None)), (false, None, None));
        // None held has it: those the program tells are chosen from by the
        // place it gives them.
        let mut c = Conversation::default();
        c.apply(&J::parse(r#"{"hello":1,"epoch":"e","find":true,"part":{"from":50,"more":true,"left":{"t":2}}}"#).unwrap());
        c.apply(&J::parse(r#"{"n":1,"set":[{"id":"t","kind":"turn","at":50,"end":"done"},{"id":"x","kind":"text","at":60,"text":"nothing"}]}"#).unwrap());
        for (at, id, is) in [(50., "t", "s9"), (60., "x", "s9")] {
            let mut find = Find::default();
            find.look(&c, "jitter");
            find.begins(&c, Reads { at, id: id.into(), under: None }, Began::default());
            assert!(!find.comes && find.current().is_none());
            let asked = find.asks_now();
            find.told(&asked, &J::parse(r#"{"found":[{"id":"s9","at":55,"turn":"t"},{"id":"u1","at":3,"times":2}]}"#).unwrap());
            find.refresh(&c);
            assert_eq!((find.comes, find.current().map(|(id, _)| id.as_str()), find.count().0), (true, Some(is), Some((3, 3))), "{at}");
        }
    }

    /// Of what a step printed its end alone may be held: what the program
    /// found in the rest counts too, before the matches that are held.
    #[test]
    fn what_a_command_printed_is_counted_whole_where_its_end_alone_is_held() {
        let mut c = Conversation::default();
        c.apply(&J::parse(r#"{"hello":1,"epoch":"e","find":true}"#).unwrap());
        let step = |out: &str, cut: &str| J::parse(&format!(r#"{{"set":[{{"id":"s","kind":"step","at":2,"verb":"run","title":"Ran","what":"make jitter","out":"{out}"{cut},"state":"done"}}]}}"#)).unwrap();
        c.apply(&step(r"jitter at last\n", r#","cut":90000"#));
        let mut find = Find::default();
        let many = |find: &Find| find.matches("s").map_or(0, |of| of.at.len() + of.more);
        find.look(&c, "jitter");
        assert_eq!(find.hits.len(), 2);
        let asked = find.asks_now();
        find.told(&asked, &J::parse(r#"{"found":[{"id":"s","at":2,"times":5,"out":4}]}"#).unwrap());
        find.refresh(&c);
        assert_eq!((find.hits.len(), many(&find)), (5, 5));
        // Here whole, what it says itself counts alone.
        c.apply(&step(r"jitter\njitter\njitter\njitter at last\n", ""));
        find.refresh(&c);
        assert_eq!((find.hits.len(), many(&find)), (5, 5));
        // A program of before does not look there, nor says that it did.
        c.apply(&step(r"jitter at last\n", r#","cut":90000"#));
        find.far.as_mut().unwrap().found.clear();
        let asked = find.asks_now();
        find.told(&asked, &J::parse(r#"{"found":[{"id":"s","at":2}]}"#).unwrap());
        find.refresh(&c);
        assert_eq!(find.hits.len(), 2);
    }

    /// Pressed in Search, a message is shown at the words found in it, by
    /// what stands about them, and older ones are asked for until it is
    /// there.
    #[test]
    fn a_find_that_begins_at_a_message_shows_that_one_as_soon_as_it_is_there() {
        let said = |id: &str, text: &str| format!(r#"{{"set":[{{"id":"{id}","kind":"text","text":{}}}]}}"#, crate::json::quoted(text));
        let mut c = conversation(&[&said("i4", "Jitter comes last"), &said("i5", "nothing of it")]);
        let mut find = Find::default();
        find.begin("use the **full** ", "jitter, so that ");
        assert!(find.look(&c, "jitter"));
        // Not there yet: the last there is, and older ones are looked for.
        assert_eq!((find.current(), find.seeks()), (Some(&("i4".to_owned(), 0)), true));
        assert!(std::mem::take(&mut find.comes));
        let older = J::parse(r#"{"items":[{"id":"i2","kind":"text","text":"Jitter first.\n\nWe use the *full* jitter, so that a hundred clients do not come at once; jitter it is."},{"id":"i3","kind":"user","text":"jitter?"}],"more":true}"#).unwrap();
        c.older(&older);
        find.refresh(&c);
        assert!(std::mem::take(&mut find.comes) && !find.seeks());
        assert_eq!(find.current(), Some(&("i2".to_owned(), 1)));
        // It stays as the conversation goes on.
        c.apply(&J::parse(&said("i6", "the full jitter, so that")).unwrap());
        find.refresh(&c);
        assert_eq!((find.current(), find.comes), (Some(&("i2".to_owned(), 1)), false));
        // In a list, which is shown without its figures.
        c.apply(&J::parse(&said("i7", "1. Wait\n2. Add jitter to it\n\nNo jitter to it")).unwrap());
        find.begin("2. Add ", "jitter to it");
        find.look(&c, "jitter");
        assert_eq!((find.current(), find.seeks()), (Some(&("i7".to_owned(), 0)), false));
        // One gone to by hand is the one shown, whatever was sought.
        find.begin("nowhere to be", "seen");
        find.look(&c, "jitter");
        find.step(true);
        assert!(!find.seeks() && find.comes);
        // Of words that none has, older ones may.
        find.look(&c, "backoff");
        assert!(find.seeks() && find.current().is_none());
        c.older(&J::parse(r#"{"items":[{"id":"i1","kind":"user","text":"Which backoff?"}],"more":false}"#).unwrap());
        find.comes = false;
        find.refresh(&c);
        assert!(!find.seeks() && find.comes && find.current() == Some(&("i1".to_owned(), 0)));
    }

    /// Which match of `text` is shown where Search found one with `before`
    /// before it and `on` from it on: none where none is that one.
    fn gone_to(text: &str, before: &str, on: &str, typed: &str) -> Option<usize> {
        let c = conversation(&[&format!(r#"{{"set":[{{"id":"i1","kind":"user","text":{}}}]}}"#, crate::json::quoted(text))]);
        let mut find = Find::default();
        find.begin(before, on);
        find.look(&c, typed);
        find.current().map(|(_, n)| *n).filter(|_| !find.seeks())
    }

    #[test]
    fn a_match_search_found_is_the_first_with_those_letters_about_it_on_its_line() {
        assert_eq!(gone_to("error, error 7, error 71", "error, ", "error 7,", "error"), Some(1));
        // Of several with the same letters about them the first: Search
        // shows the first line of a message that has the words.
        assert_eq!(gone_to("an error 8\nan error 7\nan error 7", "an ", "error 7", "error"), Some(1));
        // The line above is not before it, nor the next one after it.
        assert_eq!(gone_to("red\nerror 7", "a red ", "error 7", "error"), Some(0));
        assert_eq!(gone_to("blue error\n7", "red ", "error 7", "error"), None);
        assert_eq!(gone_to("red error\n7", "red ", "error 7", "error"), None);
        assert_eq!(gone_to("a blue error 7", "red ", "error 7", "error"), None);
        // Whatever stands between the letters, with marks or without, in
        // letters of one byte and of more.
        assert_eq!(gone_to("hata\n  - İŞÇİ → «Çözüm»: bağlantı\nçözüm", "işçi ", "çözüm bag", "cozum"), Some(0));
        assert_eq!(gone_to("s\u{327}ey: c\u{327}özüm yok; şey, çözüm var", "şey ", "çözüm yok", "çözüm"), Some(0));
        assert_eq!(gone_to("接続エラー、再試行。\nエラー", "接続", "エラー再試行", "エラー"), Some(0));
        assert_eq!(gone_to("---- red ----\n---- 7", "", "---- 7", "--"), Some(4));
    }

    /// A log pasted as one message has the words on each of its thousands of
    /// lines, and Search shows the first: the farthest from the last match.
    /// The window waits for none of it, in letters of one byte or of more, on
    /// lines or on one, nor again with each page of older messages while the
    /// match is in none.
    #[test]
    fn a_match_far_up_a_long_message_holds_the_window_up_no_longer_than_its_words_are_long() {
        let english = |k: usize| format!("14:03:22 [worker-{k}] error: connection to 10.0.3.17:5432 refused");
        let turkish = |k: usize| format!("14:03:22 [işçi-{k}] hata: bağlantı kurulamadı, çözüm için yeniden");
        let log = |line: &dyn Fn(usize) -> String, end: &str| (0..).map(|k| line(k) + end).scan(0, |size, line| (std::mem::replace(size, *size + line.len()) < 200_000).then_some(line)).collect::<String>();
        let begun = crate::sys::worked();
        let soon = |what: &str| assert!(crate::sys::worked() - begun < std::time::Duration::from_secs(4), "{what}: {:?}", crate::sys::worked() - begun);
        for (what, text, before, on, typed) in [
            ("lines", log(&english, "\n"), "14:03:22 [worker-0] ", "error: connection", "error"),
            ("Turkish", log(&turkish, "\n"), "14:03:22 [işçi-0] hata: bağlantı kurulamadı, ", "çözüm için", "cozum"),
            ("one line", log(&english, " "), "14:03:22 [worker-0] ", "error: connection", "error"),
        ] {
            assert_eq!(gone_to(&text, before, on, typed), Some(0), "{what}");
            soon(what);
        }
        let mut c = conversation(&[&format!(r#"{{"set":[{{"id":"z","kind":"user","text":{}}}]}}"#, crate::json::quoted(&log(&english, "\n")))]);
        let mut find = Find::default();
        find.begin("the very first ", "error");
        find.look(&c, "error");
        soon("in none");
        for page in (0..40).rev() {
            assert!(find.seeks());
            let words = if page == 0 { "The very first error" } else { "an error, and words about it" };
            c.older(&J::parse(&format!(r#"{{"items":[{{"id":"p{page:02}","kind":"user","text":"{words}"}}],"more":true}}"#)).unwrap());
            find.refresh(&c);
            soon("older pages");
        }
        assert_eq!((find.current(), find.seeks()), (Some(&("p00".to_owned(), 0)), false));
    }
}

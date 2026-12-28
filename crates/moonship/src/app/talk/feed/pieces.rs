//! The rows of a chat by what stands at the top of it: a message, a note, a
//! turn with all that is in it, or several that are shown as one. Each is
//! built by itself, under what is over it. So as a word comes, a step begins or a second passes only what changed
//! is built anew, however much of the conversation is loaded, and what stands
//! under it moves.

use super::turn::{Part, is_why, turns};
use super::{Body, Builder, Built, Cache, DIVIDER, Kind, Opened, Row, asked_steps, doing, newest};
use crate::app::talk::model::{Conversation, Item, News};
use crate::chat::mended;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;

/// One of them: the turns that are shown as one, or an item that is in none;
/// its rows, and where the next begins, under what.
#[derive(Debug, Default)]
struct Piece {
    turns: Vec<Within>,
    /// Items outside them, by their places among all that are held: more than
    /// one only where the next has its place beside the last row of the other.
    alone: Vec<usize>,
    rows: Range<usize>,
    end: f64,
    last: Option<Kind>,
    /// Something in it goes on, and may say for how long.
    on: bool,
    /// The row of a step in it spins.
    spins: bool,
}

/// A turn of a piece, what stands between it and the one before, and what is
/// in it, by their places.
#[derive(Debug, Clone)]
struct Within {
    turn: usize,
    before: Vec<usize>,
    inside: Vec<usize>,
}

impl Piece {
    /// All that has its rows in it.
    fn items(&self) -> impl Iterator<Item = usize> {
        self.turns.iter().flat_map(|of| of.before.iter().chain([&of.turn]).chain(&of.inside)).chain(&self.alone).copied()
    }
}

/// An item that goes on, with its rows, and where they begin and end, under
/// what: as its words or its output grow those are built anew alone.
#[derive(Debug, Clone)]
pub(super) struct Going {
    item: usize,
    depth: usize,
    piece: usize,
    rows: Range<usize>,
    from: (f64, Option<Kind>),
    to: (f64, Option<Kind>),
    /// A sub-agent with a line over it and others.
    grouped: bool,
    /// How many of those kept right before it are in it: what a sub-agent
    /// does goes on in that. Their rows do not tell, where they have none.
    within: usize,
}

#[derive(Debug, Default)]
pub struct Pieces {
    all: Vec<Piece>,
    /// Which of them each turn is in, and each item that is in no turn.
    of: HashMap<String, usize>,
    /// What each sub-agent did, by its step.
    kids: HashMap<String, Vec<usize>>,
    going: Vec<Going>,
    /// How many items were looked through.
    items: usize,
}

/// What is to be built anew: pieces, and items that go on, by where those are
/// kept; and the rows it can change, before they do.
#[derive(Debug, Default)]
pub struct Anew {
    pieces: BTreeSet<usize>,
    going: BTreeSet<usize>,
    pub rows: Range<usize>,
}

#[cfg(test)]
thread_local! {
    /// How many rows were built on this thread, for the tests that hold a
    /// word, a second and a step to a few of them.
    pub static ROWS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Pieces {
    fn of(c: &Conversation) -> Pieces {
        let mut pieces = Pieces { items: c.items.len(), ..Pieces::default() };
        let (mut turns, placed) = turns(c);
        let known: HashSet<&str> = turns.values().flatten().map(|part| part.turn.id.as_str()).collect();
        let places = |items: &[&Item]| items.iter().filter_map(|item| c.index_of(&item.id)).collect();
        for (at, item) in c.items.iter().enumerate() {
            if let Some(step) = &item.inside {
                pieces.kids.entry(step.clone()).or_default().push(at);
                continue;
            }
            // A step at work from before all this is only counted.
            if c.alone(item) || placed.contains(item.id.as_str()) || item.turn.as_deref().is_some_and(|turn| known.contains(turn)) {
                continue;
            }
            if item.kind != "turn" {
                // Of a turn whose own item is not held too: as they come.
                pieces.heads(at, item);
            } else if let Some(parts) = turns.remove(item.id.as_str()) {
                // One that goes on with another is shown with that.
                let n = pieces.all.len();
                for part in &parts {
                    let ids = part.before.iter().chain([&part.turn]).map(|item| (item.id.clone(), n));
                    pieces.of.extend(ids);
                }
                let turns = parts.iter().filter_map(|part| Some(Within { turn: c.index_of(&part.turn.id)?, before: places(&part.before), inside: places(&part.inside) })).collect();
                pieces.all.push(Piece { turns, ..Piece::default() });
            }
        }
        pieces
    }

    /// Item `at`, which is in no turn that is held, comes after all others.
    fn heads(&mut self, at: usize, item: &Item) {
        // Why the agent went on stands beside what can be done with its
        // answer before.
        if is_why(item)
            && let Some(over) = self.all.last_mut()
        {
            over.alone.push(at);
            self.of.insert(item.id.clone(), self.all.len() - 1);
            return;
        }
        let (end, last, rows) = self.end();
        self.of.insert(item.id.clone(), self.all.len());
        self.all.push(Piece { alone: vec![at], rows: rows..rows, end, last, ..Piece::default() });
    }

    /// Where the rows of all of them end, under what, and how many they are.
    fn end(&self) -> (f64, Option<Kind>, usize) {
        self.all.last().map_or((0., None, 0), |last| (last.end, last.last, last.rows.end))
    }

    /// Takes in item `at`, which came after all others: something said or done,
    /// no turn and no message.
    fn takes(&mut self, c: &Conversation, at: usize) {
        let item = &c.items[at];
        if let Some(step) = &item.inside {
            self.kids.entry(step.clone()).or_default().push(at);
        }
        let turn = item.turn.as_deref().and_then(|turn| c.index_of(turn).zip(self.of.get(turn)));
        match turn {
            Some((turn, &n)) => self.all[n].turns.iter_mut().filter(|of| of.turn == turn).for_each(|of| of.inside.push(at)),
            None if item.inside.is_none() => self.heads(at, item),
            None => {}
        }
        self.items = at + 1;
    }

    /// The pieces `item` has its rows in: that of its turn, and that of the
    /// step it was done in.
    fn holding(&self, c: &Conversation, item: &Item) -> impl Iterator<Item = usize> {
        let own = |item: &Item| item.turn.as_ref().and_then(|turn| self.of.get(turn)).or_else(|| self.of.get(&item.id)).copied();
        let mut outer = item;
        for _ in 0..8 {
            let Some(step) = outer.inside.as_deref().and_then(|step| c.get(step)) else { break };
            outer = step;
        }
        [own(item), own(outer)].into_iter().flatten()
    }

    /// What was done in `item`, and in what was done in that.
    fn inside<'a>(&self, c: &'a Conversation, item: &'a Item, of: &mut HashMap<&'a str, Vec<&'a Item>>) {
        let Some(kids) = self.kids.get(&item.id).filter(|_| !of.contains_key(item.id.as_str())) else { return };
        let kids: Vec<&Item> = kids.iter().map(|&at| &c.items[at]).collect();
        of.insert(&item.id, kids.clone());
        kids.into_iter().for_each(|kid| self.inside(c, kid, of));
    }

    /// The first row of the piece that `item` has its rows in.
    fn row_of(&self, c: &Conversation, item: &Item) -> usize {
        self.holding(c, item).min().map_or(0, |n| self.all[n].rows.start)
    }

    /// Whether something in them says for how long it has gone on.
    fn tick(&self) -> bool {
        self.all.iter().any(|piece| piece.spins)
    }

    /// What stands after rows `was` of piece `n` has `more` rows over it than
    /// before, and stands `down` lower.
    fn moves(&mut self, n: usize, more: isize, down: f64) {
        for piece in &mut self.all[n + 1..] {
            piece.rows = moved(&piece.rows, more);
            piece.end += down;
        }
    }
}

fn moved(rows: &Range<usize>, by: isize) -> Range<usize> {
    rows.start.saturating_add_signed(by)..rows.end.saturating_add_signed(by)
}

impl Going {
    fn moves(&mut self, more: isize, down: f64) {
        self.rows = moved(&self.rows, more);
        self.from.0 += down;
        self.to.0 += down;
    }
}

pub fn build(c: &Conversation, cache: &mut Cache, opened: &Opened, width: f64, now: f64) -> Built {
    let mut pieces = Pieces::of(c);
    let mut b = Builder::new(c, cache, opened, width, now);
    for item in &c.items {
        if let Some(step) = &item.inside {
            b.children.entry(step).or_default().push(item);
        }
    }
    for (n, piece) in pieces.all.iter_mut().enumerate() {
        b.piece(n, piece);
    }
    pieces.going = std::mem::take(&mut b.going);
    let used = std::mem::take(&mut b.used);
    let (rows, height, newest) = (std::mem::take(&mut b.rows), b.y, b.newest.map(str::to_owned));
    let groups = std::mem::take(&mut b.groups);
    cache.keep(&used);
    if c.running().is_none() {
        cache.calm.clear();
        cache.latest.clear();
    }
    let begun = crate::app::talk::anew::lines(c).last().map(|line| (*line).to_owned());
    let mut built = Built { rows, height, newest, ticks: pieces.tick(), gap: 0., groups, begun, foot: 0., pieces, line: None, near: 0..0, fresh: 0..0 };
    built.compacts(c, width, now);
    built
}

impl<'a> Builder<'a> {
    fn new(c: &'a Conversation, cache: &'a mut Cache, opened: &'a Opened, width: f64, now: f64) -> Builder<'a> {
        let (signature, (asked, waits), newest) = (crate::app::talk::line::signed(), asked_steps(c, opened.front.as_deref()), newest(c));
        let asking = c.state.arr("asks").iter().filter_map(|id| c.get(id.as_str()?)?.inside.as_deref()).collect();
        Builder { c, cache, opened, width, now, signature, rows: Vec::new(), used: HashSet::new(), y: 0., last: None, children: HashMap::new(), asked, waits, asking, grouped: false, all: false, wrong: HashSet::new(), newest, lines: Default::default(), going: Vec::new(), groups: HashMap::new() }
    }

    fn piece(&mut self, n: usize, piece: &mut Piece) {
        let (rows, going) = (self.rows.len(), self.going.len());
        let c = self.c;
        let of = |at: &usize| &c.items[*at];
        let parts: Vec<Part<'a>> = piece.turns.iter().map(|part| Part { turn: of(&part.turn), before: part.before.iter().map(of).collect(), inside: part.inside.iter().map(of).collect() }).collect();
        self.turn(&parts);
        for item in piece.alone.iter().map(of) {
            self.wrong = mended::wrong(&[&item.j]);
            self.between(item);
        }
        piece.rows = rows..self.rows.len();
        (piece.end, piece.last) = (self.y, self.last);
        for going in &mut self.going[going..] {
            going.piece = n;
        }
        // One that is over counts on too while its person waits for what it
        // left going.
        let runs = |part: &Part| part.turn.j.get("end").is_none() || part.turn.j.get("waits").is_some() || self.opened.ran.contains(&part.turn.id);
        let goes_on = |at: usize| doing(&c.items[at]) || self.children.get(c.items[at].id.as_str()).is_some_and(|kids| kids.iter().any(|kid| doing(kid)));
        piece.on = parts.iter().any(runs) || piece.items().any(goes_on);
        piece.spins = self.rows[rows..].iter().any(|row| matches!(row.body, Body::Step { spins: true, .. }));
        #[cfg(test)]
        ROWS.set(ROWS.get() + piece.rows.len());
    }

    /// The rows of an item, kept by themselves while it goes on.
    pub(super) fn item(&mut self, item: &'a Item, depth: usize) {
        let (rows, from, grouped, before) = (self.rows.len(), (self.y, self.last), self.grouped, self.going.len());
        self.item_rows(item, depth);
        if doing(item)
            && let Some(at) = self.c.index_of(&item.id)
        {
            let within = self.going.len() - before;
            self.going.push(Going { item: at, depth, piece: 0, rows: rows..self.rows.len(), from, to: (self.y, self.last), grouped, within });
        }
    }
}

impl Built {
    /// While the agent compacts the conversation, it says so at the end.
    fn compacts(&mut self, c: &Conversation, width: f64, now: f64) {
        if c.phase() != "compacting" {
            return;
        }
        let y = self.height + if self.pieces.end().1.is_some() { 10. } else { 0. };
        let sizes = crate::app::talk::now::time(c.state.num("compacting"), now).unwrap_or_default();
        let body = Body::Divider { label: "Compacting the conversation".into(), sizes, running: true };
        self.rows.push(Row { id: "compacting".into(), part: 0, y, height: DIVIDER, x: 0., width, body, act: None, lay: None });
        self.height = y + DIVIDER;
    }

    /// The rows from `from` to `to`, in points: those that begin before the
    /// one end and end after the other.
    pub fn between(&self, from: f64, to: f64) -> Range<usize> {
        let first = self.rows.partition_point(|row| row.y + row.height < from);
        first..self.rows.partition_point(|row| row.y <= to).max(first)
    }

    /// The first row of what `item` has its rows in.
    pub fn row_of(&self, c: &Conversation, item: &Item) -> usize {
        self.pieces.row_of(c, item).min(self.rows.len())
    }

    /// What `news` says has to be built anew, and, where `second`, what says
    /// for how long it goes on. None where that is all of it.
    pub fn anew(&mut self, c: &Conversation, news: &News, second: bool) -> Option<Anew> {
        if news.much || self.gap != 0. || c.state.get("clone").is_some() {
            return None;
        }
        let mut anew = Anew::default();
        for &at in &news.told {
            if at == self.pieces.items {
                self.pieces.takes(c, at);
            }
            anew.pieces.extend(self.pieces.holding(c, &c.items[at]));
        }
        if self.pieces.items != c.items.len() {
            return None;
        }
        if second || news.now {
            anew.pieces.extend(self.pieces.all.iter().enumerate().filter(|(_, piece)| piece.on).map(|(n, _)| n));
        }
        // It folds now, if it is long.
        let newest = newest(c);
        if self.newest.as_deref() != newest {
            let was = self.newest.as_deref().and_then(|was| c.get(was));
            anew.pieces.extend(was.into_iter().flat_map(|was| self.pieces.holding(c, was)));
            self.newest = newest.map(str::to_owned);
        }
        for &at in news.grew.difference(&news.told) {
            match self.pieces.going.iter().position(|going| going.item == at) {
                Some(k) => drop(anew.going.insert(k)),
                // Nothing of it is in sight.
                None if doing(&c.items[at]) => {}
                None => anew.pieces.extend(self.pieces.holding(c, &c.items[at])),
            }
        }
        anew.going.retain(|&k| !anew.pieces.contains(&self.pieces.going[k].piece));
        let changed = anew.pieces.iter().map(|&n| &self.pieces.all[n].rows).chain(anew.going.iter().map(|&k| &self.pieces.going[k].rows));
        let end = self.pieces.end().2;
        let rows = changed.fold(end..end, |all, rows| all.start.min(rows.start)..all.end.max(rows.end));
        // The line over what is new is put in again.
        anew.rows = match self.line {
            Some((line, _)) => rows.start.min(line)..rows.end + 1,
            None => rows,
        };
        Some(anew)
    }

    /// Builds that anew, and takes out what stands under the conversation and
    /// the line over what is new, which are said anew after it.
    pub fn build_anew(&mut self, anew: Anew, c: &Conversation, cache: &mut Cache, opened: &Opened, width: f64, now: f64) {
        self.bare();
        let mut b = Builder::new(c, cache, opened, width, now);
        let pieces = &mut self.pieces;
        // From the last on: none before it moves. What goes on in another was
        // built with that.
        let (mut left, mut done) = (anew.pieces, usize::MAX);
        for k in anew.going.into_iter().rev() {
            if k >= done {
                continue;
            }
            let Going { item, depth, piece, rows, from, to, grouped, within } = pieces.going[k].clone();
            let item = &c.items[item];
            (b.y, b.last, b.grouped) = (from.0, from.1, grouped);
            pieces.inside(c, item, &mut b.children);
            b.item(item, depth);
            let (new, mut going) = (std::mem::take(&mut b.rows), std::mem::take(&mut b.going));
            if b.last != to.1 {
                // What is under it stands at another distance.
                left.insert(piece);
                continue;
            }
            #[cfg(test)]
            ROWS.set(ROWS.get() + new.len());
            let (more, down) = (new.len() as isize - rows.len() as isize, b.y - to.0);
            self.rows.splice(rows.clone(), new);
            self.rows[rows.end.saturating_add_signed(more)..].iter_mut().for_each(|row| row.y += down);
            for going in &mut going {
                going.rows = moved(&going.rows, rows.start as isize);
                going.piece = piece;
            }
            let others = going.len() as isize - 1 - within as isize;
            for (at, after) in pieces.going.iter_mut().enumerate().skip(k + 1) {
                if at - after.within <= k {
                    // It is in that one.
                    after.rows.end = after.rows.end.saturating_add_signed(more);
                    after.to.0 += down;
                    after.within = after.within.saturating_add_signed(others);
                } else {
                    after.moves(more, down);
                }
            }
            done = k - within;
            pieces.going.splice(done..=k, going);
            pieces.all[piece].rows.end = pieces.all[piece].rows.end.saturating_add_signed(more);
            pieces.all[piece].end += down;
            pieces.moves(piece, more, down);
            self.height += down;
        }
        while let Some(n) = left.pop_first() {
            let mut piece = std::mem::take(&mut pieces.all[n]);
            let (y, last, from) = n.checked_sub(1).map_or((0., None, 0), |over| (pieces.all[over].end, pieces.all[over].last, pieces.all[over].rows.end));
            let was = (piece.rows.clone(), piece.end, piece.last);
            (b.y, b.last, b.grouped) = (y, last, false);
            for at in piece.items() {
                pieces.inside(c, &c.items[at], &mut b.children);
            }
            b.piece(n, &mut piece);
            let (new, mut going) = (std::mem::take(&mut b.rows), std::mem::take(&mut b.going));
            let (more, down) = (new.len() as isize - was.0.len() as isize, piece.end - was.1);
            self.rows.splice(was.0.clone(), new);
            piece.rows = from..from + piece.rows.len();
            self.rows[piece.rows.end..].iter_mut().for_each(|row| row.y += down);
            going.iter_mut().for_each(|going| going.rows = moved(&going.rows, from as isize));
            let own = pieces.going.iter().position(|going| going.piece >= n).unwrap_or(pieces.going.len());
            let after = own + pieces.going[own..].iter().take_while(|going| going.piece == n).count();
            pieces.going[after..].iter_mut().for_each(|going| going.moves(more, down));
            pieces.going.splice(own..after, going);
            if piece.last != was.2 && n + 1 < pieces.all.len() {
                left.insert(n + 1);
            }
            pieces.all[n] = piece;
            pieces.moves(n, more, down);
            self.height += down;
        }
        self.ticks = pieces.tick();
        self.groups.extend(b.groups);
        self.compacts(c, width, now);
    }

    /// What of it is not as in `whole`, which was built at once.
    #[cfg(debug_assertions)]
    pub fn other_than(&self, whole: &Built) -> Option<String> {
        let near = |a: f64, b: f64| (a - b).abs() < 0.01;
        let laid = |body: &Body| {
            let mut body = body.clone();
            let laid = super::laid_slot(&mut body).map(|laid| (laid.lines.len(), laid.height, laid.widest, laid.stub));
            laid.map_or_else(|| format!("{body:?}"), |laid| format!("{laid:?}"))
        };
        let same = |a: &Row, b: &Row| {
            (&a.id, a.part, &a.act, a.lay, a.width, a.x, a.height) == (&b.id, b.part, &b.act, b.lay, b.width, b.x, b.height) && near(a.y, b.y) && std::mem::discriminant(&a.body) == std::mem::discriminant(&b.body) && laid(&a.body) == laid(&b.body)
        };
        let row = |rows: &[Row], k: usize| rows.get(k).map(|row| (row.id.clone(), row.part, row.y, row.height, super::words(row)));
        if let Some(k) = (0..self.rows.len().max(whole.rows.len())).find(|&k| !self.rows.get(k).zip(whole.rows.get(k)).is_some_and(|(a, b)| same(a, b))) {
            return Some(format!("row {k} of {}: {:?}, not {:?}", self.rows.len(), row(&self.rows, k), row(&whole.rows, k)));
        }
        let kept = |built: &Built| {
            let pieces: Vec<_> = built.pieces.all.iter().map(|piece| (&piece.turns, &piece.alone, piece.rows.clone(), piece.last, piece.on, piece.spins)).collect();
            let going: Vec<_> = built.pieces.going.iter().map(|going| (going.item, going.depth, going.piece, going.rows.clone(), going.from.1, going.to.1, going.grouped, going.within)).collect();
            format!("{:?}", (&built.newest, &built.begun, built.line.map(|(at, _)| at), built.pieces.items, pieces, going))
        };
        let places = |built: &Built| -> Vec<f64> {
            let line = built.line.map(|(_, down)| down);
            let going = built.pieces.going.iter().flat_map(|going| [going.from.0, going.to.0]);
            built.pieces.all.iter().map(|piece| piece.end).chain(going).chain(line).chain([built.height]).collect()
        };
        let (mine, all) = (kept(self), kept(whole));
        if mine != all {
            return Some(format!("{mine}, not {all}"));
        }
        let (mine, all) = (places(self), places(whole));
        (!mine.iter().zip(&all).all(|(a, b)| near(*a, *b))).then(|| format!("{mine:?}, not {all:?}"))
    }

    /// Only the rows of what was said, without what is put among them and
    /// under them.
    fn bare(&mut self) {
        let (height, _, rows) = self.pieces.end();
        let line = self.line.take();
        self.rows.truncate(rows + usize::from(line.is_some()));
        (self.height, self.foot) = (height, 0.);
        if let Some((at, down)) = line {
            self.rows.remove(at);
            self.rows[at..].iter_mut().for_each(|row| row.y -= down);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::conversation;
    use super::*;
    use crate::chat::js::J;

    #[test]
    fn what_has_no_row_yet_is_not_taken_for_a_part_of_what_begins_under_it() {
        // A sub-agent that ended before the last it said was written has no
        // word of that yet, and what is thought after it no line of its own
        // while the agent does something else.
        let mut c = conversation(&[
            r#"{"n":1,"set":[{"id":"t","kind":"turn","at":1,"began":1000},{"id":"g","kind":"step","turn":"t","at":2,"verb":"agent","title":"Agent","what":"Look","state":"done"},{"id":"k","kind":"text","turn":"t","in":"g","at":3,"text":"","open":true},{"id":"y","kind":"thought","turn":"t","at":4,"text":"","open":true}],"state":{"phase":"working","now":{"text":"Reading","since":1000,"item":"other"}}}"#,
        ]);
        let opened = Opened { steps: HashSet::from(["g".to_owned()]), ..Opened::default() };
        let mut cache = Cache::default();
        let mut built = build(&c, &mut cache, &opened, 700., 2000.);
        let goes_on: Vec<usize> = built.pieces.going.iter().map(|going| going.item).collect();
        assert_eq!(goes_on, [2, 3]);
        c.news();
        for (n, id) in [(2, "y"), (3, "k")] {
            c.apply(&J::parse(&format!(r#"{{"n":{n},"grow":{{"id":"{id}","from":0,"text":"It has words now."}}}}"#)).unwrap());
            let news = c.news();
            let anew = built.anew(&c, &news, false).unwrap();
            built.build_anew(anew, &c, &mut cache, &opened, 700., 2000.);
            assert_eq!(built.other_than(&build(&c, &mut Cache::default(), &opened, 700., 2000.)), None, "after {id}");
        }
        assert!(built.rows.iter().any(|row| row.id == "k"), "what it said is not in sight");
    }
}

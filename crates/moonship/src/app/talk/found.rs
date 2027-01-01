//! Where the matches of a chat's find are in its rows, and how the one shown
//! comes into sight. The words themselves are lit: in what was said, in the
//! line of a step, and in what it ran and printed. What folds the one shown
//! is opened, as far as it takes, and one in plain sight moves nothing.

use super::feed::{self, Act, Body, Row};
use super::find::{Matches, Reads, folded_with, on_lines, places, read, shown};
use super::markdown::{self, Block};
use super::model::{Conversation, Item};
use super::text::{self, wide};
use super::view::{Frame, PAN_AIR, Talk, laid_of, shift, text_left, text_top, x_at};
use super::{anew, arriving, asking, change, drawing, failure, reason, todos, visual};
use crate::app::card::{Paint, tint};
use crate::app::glyphs::Style;
use crate::app::sidebar::Rect;
use crate::app::theme::Theme;
use crate::chat::{js::J, printed};
use std::ops::Range;

/// How near an edge of the feed a match is still in plain sight, in points.
const EDGE: f64 = 8.;
/// How many lines of what a step printed show beyond the match in it.
const BEYOND: usize = 3;
/// The foot of a message that is folded fades, by this much of it.
const FADES: f64 = 72.;
const BUBBLE_FADES: f64 = 40.;

/// A match as a row shows it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Lit {
    /// Which of its item's matches it is.
    pub nth: usize,
    /// Its parts, each on one line: how far they are from the row's corner
    /// to the right and down, how wide and how high, in points.
    pub parts: Vec<[f64; 4]>,
    /// Whether all of it can be read there: not where its line is cut before
    /// its end, nor under the foot of what is folded.
    pub whole: bool,
    /// The table it is in, which moves sideways, and from where to where it
    /// is while that is not moved.
    table: Option<(usize, f64, f64)>,
}

/// What was opened to show a match, to be folded again for the next.
#[derive(Debug, Default)]
pub(super) struct Opened {
    id: String,
    /// The step whose row was: of an edit that of the first of its file.
    step: Option<String>,
    whole: bool,
    quotes: bool,
    /// How many lines of what it printed were shown before.
    out: Option<Option<usize>>,
    /// The parts of what it says that were folded.
    parts: Vec<Chosen>,
}

/// A folded part, by where it begins, and whether one chose it to be open or
/// shut.
type Chosen = (usize, Option<bool>);

/// From where letters are looked for: a row, how far down in it, and how
/// often somebody had moved on by then.
#[derive(Debug, Clone, Default)]
pub(super) struct Began {
    row: (String, u8),
    over: f64,
    moves: u64,
}

/// What an item says as the chat shows it, opened: of a step what its line
/// says and what it ran, then what that printed or changed. Nothing of what
/// has no row, and not what stands `elsewhere`: a sub-agent's report in its
/// own words under it, or a plan over the field.
pub(super) fn words(conv: &Conversation, item: &Item, elsewhere: bool) -> String {
    let said = |blocks: &[Block]| {
        let mut out = String::new();
        shown(blocks, &mut out);
        out
    };
    match item.kind.as_str() {
        "user" if item.str("state") == "waiting" => String::new(),
        "user" if crate::chat::part_of(&item.j).is_none() => {
            let (quoted, own) = quotes(item).unwrap_or_default();
            let own = said(&markdown::typed(item.str("text"), own));
            if quoted.is_empty() { own } else { format!("{quoted}\n{own}") }
        }
        "user" | "text" | "thought" => said(&blocks(item)),
        "step" => {
            let came = match item.str("diff") {
                "" if elsewhere => String::new(),
                // A sub-agent's report reads as any answer.
                "" if item.str("verb") == "agent" => said(&blocks(item)),
                "" => printed::words(feed::said(item)),
                diff => change::said(diff),
            };
            format!("{}\n{}", line_and_ran(item), came.trim_end_matches('\n'))
        }
        "note" => noted(conv, item),
        "plan" if elsewhere => String::new(),
        "plan" => item.j.arr("steps").iter().map(|step| todos::step(step).0).collect::<Vec<_>>().join("\n"),
        // Of a card of keys its row says what stays of it, and no more.
        "ask" if super::secret::is(item) => String::new(),
        "ask" => {
            let changed = feed::change_allowed(item).filter(|_| item.str("state") != "open").map(change::said);
            let why = Some(reason::of(item)).filter(|why| !why.is_empty());
            [Some(feed::settled(item)), changed, why].into_iter().flatten().collect::<Vec<_>>().join("\n")
        }
        "turn" => String::new(),
        _ => item.str("title").to_owned(),
    }
}

/// What an item says in Markdown, as its row is laid out from it.
fn blocks(item: &Item) -> Vec<Block> {
    if item.kind == "thought" {
        return markdown::parse(item.str("text"), item.open());
    }
    let mut blocks = visual::blocks(feed::written(item), item.open());
    super::shown::place(&mut blocks, item);
    blocks
}

/// What a message quotes, whole, and where its own words begin.
fn quotes(item: &Item) -> Option<(String, usize)> {
    let (quotes, own) = super::chips::quoted(item.str("text"))?;
    Some((quotes.iter().map(|quote| quote.text.as_str()).collect::<Vec<_>>().join("\n"), own))
}

fn noted(conv: &Conversation, item: &Item) -> String {
    if item.str("of") == "compact" {
        return feed::COMPACTED.to_owned();
    }
    // The line over another conversation is no word of anybody's.
    if anew::begins(item) {
        return String::new();
    }
    if feed::plan_note(item) && conv.state.get("planStop").is_some() {
        return String::new();
    }
    if let Some(told) = arriving::noted(item, &conv.host, 1e6) {
        return read(&told.laid).0;
    }
    // Who sent a message, of a part of Moonship's its own line says it.
    let of = item.id.strip_suffix("-task").and_then(|of| conv.get(of));
    if of.is_some_and(|of| crate::chat::part_of(&of.j).is_some()) {
        return String::new();
    }
    if failure::kind(item).is_some() {
        return format!("{}\n{}", failure::sentence(item, failure::told(item, conv)), item.str("more").trim());
    }
    let again = asking::where_again(conv, item).unwrap_or_default();
    format!("{}\n{}\n{again}", item.str("text"), item.str("more"))
}

/// How many of a step's matches are in its line and in what it ran.
pub(super) fn in_its_line(item: &Item, query: &str) -> usize {
    places(&line_and_ran(item), query).len()
}

/// What a step's line begins with.
fn begins(item: &Item) -> String {
    if feed::is_agent(item) { feed::task(item) } else { feed::about(item).or(item.j.str("title")).unwrap_or("Step").to_owned() }
}

/// What it ran, whole, as its box has it; or what it looked at, which its
/// line alone says.
fn ran(item: &Item) -> String {
    match item.str("verb") {
        "run" => feed::as_run(&feed::copied(item)),
        "agent" => String::new(),
        _ if feed::about(item).is_some() => String::new(),
        _ => feed::line(item).to_owned(),
    }
}

/// Both as they are looked through, over what it printed.
fn line_and_ran(item: &Item) -> String {
    format!("{} {}", begins(item), ran(item))
}

/// The matches `row` shows of its item, which has these.
pub(super) fn in_row(row: &Row, item: &Item, query: &str, matches: Matches<'_>, pans: &[f64]) -> Vec<Lit> {
    let step = item.kind == "step";
    match &row.body {
        _ if query.is_empty() => vec![],
        Body::Step { verb, told, what, letters, right, stop, .. } if step && row.part == 0 => {
            let (from, to) = feed::step_room(row.width, verb, right, *stop);
            let first = begins(item);
            let at = ran(item).find(what.as_str()).filter(|_| !told && !what.is_empty()).map(|at| first.len() + 1 + at);
            let (style, room) = if *told { (Style::Entry, to - feed::TOLD) } else { (Style::Tab, from - feed::TOLD) };
            // One line for several edits may say it in other words.
            let cut = verb.strip_suffix('…').filter(|cut| first.starts_with(cut));
            let own = (*verb == first || cut.is_some()).then_some(Piece { at: 0, words: &first, cut, style, x: feed::TOLD, room });
            let pieces = [own, at.map(|at| Piece { at, words: what, cut: None, style: *letters, x: from, room: to - from })];
            in_line(&line_and_ran(item), query, 0, &pieces, row.height)
        }
        Body::Change { laid, .. } => {
            let over = if step { in_its_line(item, query) } else { places(&feed::settled(item), query).len() };
            in_text(row, laid, query, over, pans)
        }
        Body::Box { .. } => in_box(row, item, matches),
        Body::Answered { said, code, .. } => {
            let whole = feed::settled(item);
            // Of several lines it has the first.
            let first = code.strip_suffix(" …").unwrap_or(code);
            let at = whole.find(first).filter(|_| !first.is_empty());
            let room = wide(Style::Mono, code).min(row.width * 0.5);
            in_line(&whole, query, 0, &[at.map(|at| Piece { at, words: first, cut: None, style: Style::Mono, x: 23. + wide(Style::Message, said) + 6., room })], row.height)
        }
        Body::Plan { text, state } => {
            let before = item.j.arr("steps").iter().take(usize::from(row.part).saturating_sub(1)).map(|step| places(&todos::step(step).0, query).len()).sum();
            in_line(text, query, before, &[Some(Piece { at: 0, words: text, cut: None, style: todos::letters(*state), x: 24., room: row.width - 24. })], row.height)
        }
        Body::Divider { label, sizes, .. } if item.str("of") == "compact" => {
            let (words, room) = (if sizes.is_empty() { label.clone() } else { format!("{label} · {sizes}") }, row.width - 80.);
            let left = (row.width - wide(Style::Note, &words).min(room)) / 2.;
            // The sizes behind it are no words of its own.
            in_line(label, query, 0, &[Some(Piece { at: 0, words: &words, cut: None, style: Style::Note, x: left, room })], row.height)
        }
        Body::Other { title } if row.part == 0 => in_line(title, query, 0, &[Some(Piece { at: 0, words: title, cut: None, style: Style::Fold, x: 0., room: row.width })], row.height),
        // What a sub-agent came back with, under its line.
        Body::Text { laid } if step => in_text(row, laid, query, in_its_line(item, query), pans),
        // Why a step ran without asking is not counted.
        _ if step => vec![],
        body => {
            let before = match body {
                // What a message quotes stands in a row of its own over it.
                Body::Bubble { .. } => quotes(item).map_or(0, |(quoted, _)| places(&quoted, query).len()),
                // The agent's own words of a failure are the last of its note,
                // and why a card had asked is the last of that.
                Body::Note { .. } if row.part == 1 => matches.at.len().saturating_sub(places(item.str("more").trim(), query).len()),
                Body::Thought { .. } if item.kind == "ask" => matches.at.len().saturating_sub(places(&reason::of(item), query).len()),
                _ => 0,
            };
            laid_of(row).map_or(vec![], |laid| in_text(row, laid, query, before, pans))
        }
    }
}

/// The matches in words that are laid out in lines, counted from `before`;
/// none of those that were let go far from the view.
fn in_text(row: &Row, laid: &text::Laid, query: &str, before: usize, pans: &[f64]) -> Vec<Lit> {
    if laid.stub {
        return vec![];
    }
    let (left, top) = (text_left(row), text_top(row));
    // Folded, its foot fades.
    let (bubble, high) = (matches!(row.body, Body::Bubble { .. }), laid.height + top);
    let foot = if row.height < high - 0.5 { row.height - if bubble { BUBBLE_FADES } else { FADES } } else { f64::INFINITY };
    let lit = |(n, lines): (usize, Vec<(usize, Range<usize>)>)| {
        let mut table = None;
        let parts: Vec<[f64; 4]> = lines
            .into_iter()
            .map(|(k, letters)| {
                let line = &laid.lines[k];
                let (from, to) = (line.x + x_at(line, text::whole(line, letters.start, false)), line.x + x_at(line, text::whole(line, letters.end, true)));
                let (mut start, mut end) = (from - shift(line, pans), to - shift(line, pans));
                // In a table that moves sideways, none beyond its room.
                if let Some((at, pan)) = usize::from(line.pan).checked_sub(1).and_then(|at| Some((at, laid.pans.get(at)?))) {
                    table.get_or_insert((at, from, to));
                    (start, end) = (start.max(pan.x), end.min(pan.x + pan.room));
                }
                [left + start, top + line.y, (end - start).max(0.), line.height]
            })
            .collect();
        let whole = parts.iter().all(|[_, y, _, high]| y + high <= foot);
        Lit { nth: before + n, parts, whole, table }
    };
    on_lines(laid, query).into_iter().enumerate().map(lit).collect()
}

/// A piece of a row of one line: where its letters begin in the text that is
/// looked through, and those; what is drawn of them where they were cut
/// before; and their style, where they are drawn and what room they have
/// there.
struct Piece<'p> {
    at: usize,
    words: &'p str,
    cut: Option<&'p str>,
    style: Style,
    x: f64,
    room: f64,
}

/// The matches in `text` that pieces of one line show, counted from `before`.
fn in_line(text: &str, query: &str, before: usize, pieces: &[Option<Piece<'_>>], high: f64) -> Vec<Lit> {
    let lit = |(n, (from, to)): (usize, (usize, usize))| {
        let (mut parts, mut seen) = (vec![], 0);
        for &Piece { at, words, cut, style, x, room } in pieces.iter().flatten() {
            let (from, to) = (from.max(at), to.min(at + words.len()));
            if from >= to || !words.is_char_boundary(from - at) || !words.is_char_boundary(to - at) {
                continue;
            }
            let (start, end) = (wide(style, &words[..from - at]), wide(style, &words[..to - at]));
            // Where the line is cut its sign for that stands for the rest.
            let sign = wide(style, "…");
            let (shown, cut) = match cut {
                Some(cut) => (wide(style, cut), sign),
                None if wide(style, words) <= room => (f64::INFINITY, 0.),
                None => (style.wide_in(words, room) - sign, sign),
            };
            let (left, right) = if start < shown { (start, end.min(shown)) } else { (shown, shown + cut) };
            parts.push([x + left, (high - 20.) / 2., right - left, 20.]);
            seen += if end <= shown + 0.5 { to - from } else { 0 };
        }
        // The space between two pieces is in neither.
        let whole = seen + usize::from(parts.len() > 1) >= to - from;
        (!parts.is_empty()).then_some(Lit { nth: before + n, parts, whole, table: None })
    };
    places(text, query).into_iter().enumerate().filter_map(lit).collect()
}

/// The matches in the rows of a box, as far as those show them: of what a
/// step ran and what that printed, or of what was asked for.
fn in_box(row: &Row, item: &Item, Matches { at, more }: Matches<'_>) -> Vec<Lit> {
    let Body::Box { lines, more: left, out, .. } = &row.body else { return vec![] };
    let tops = feed::Tops::of(lines, left.is_some(), *out);
    // Where in the item's words what it ran begins, and what that printed.
    let (ran, came) = if item.kind == "step" { (begins(item).len() + 1, line_and_ran(item).len() + 1) } else { (0, 0) };
    let mut lits: Vec<(Lit, usize)> = vec![];
    for (k, line) in lines.iter().enumerate() {
        let base = match line.sign {
            0 => came,
            feed::RAN => ran,
            _ => continue,
        };
        let own = base + line.own().start..base + line.own().end;
        let first = at.partition_point(|(_, to)| *to <= own.start);
        // One that begins in the words over these is that line's.
        for (n, (from, to)) in at.iter().copied().enumerate().skip(first).take_while(|(_, (from, _))| *from < own.end).filter(|(_, (from, _))| *from >= base) {
            let letters = from.max(own.start) - own.start + line.set_in..to.min(own.end) - own.start + line.set_in;
            let x = wide(Style::Printed, &line.text[..letters.start]);
            let part = [13. + x, tops.line(k), wide(Style::Printed, &line.text[..letters.end]) - x, super::printed::row()];
            // What is not held of it was printed before what is.
            let nth = if base == came { n + more } else { n };
            match lits.last_mut().filter(|(lit, _)| lit.nth == nth) {
                Some((lit, seen)) => {
                    lit.parts.push(part);
                    *seen += letters.len();
                }
                None => lits.push((Lit { nth, parts: vec![part], whole: false, table: None }, letters.len())),
            }
            let last = lits.last_mut().expect("it has this one");
            last.0.whole = last.1 == to - from;
        }
    }
    lits.into_iter().map(|(lit, _)| lit).collect()
}

/// Lights the matches of a row that lies at `x` and `y`, in pixels, the one
/// `shown` more than the rest, as far as they are in `sight`.
pub(super) fn light(p: &mut Paint<'_, '_>, t: &Theme, (lits, shown): &(Vec<Lit>, Option<usize>), (x, y): (i32, i32), sight: Rect) {
    for lit in lits {
        let alpha = match (*shown == Some(lit.nth), t.is_dark()) {
            (true, true) => 0x90,
            (true, false) => 0xb0,
            (false, true) => 0x38,
            (false, false) => 0x4c,
        };
        for [left, top, wide, high] in lit.parts.iter().filter(|part| part[2] > 0.) {
            let at = Rect { x: x + p.px(left - 1.), y: y + p.px(top + 1.), width: p.px(wide + 2.).max(1), height: p.px(high - 2.) };
            if at.y + at.height > sight.y && at.y < sight.y + sight.height {
                p.fill(at, 3., tint(t.chrome.status[2], alpha));
            }
        }
    }
}

impl Talk {
    /// The matches a row shows, and which of its item's is the one shown.
    pub(super) fn lits(&self, row: &Row) -> (Vec<Lit>, Option<usize>) {
        let Some((find, item)) = self.find.as_ref().filter(|find| !find.query.is_empty()).zip(self.conv.get(&row.id)) else { return Default::default() };
        let shown = find.current().filter(|(id, _)| *id == row.id).map(|(_, nth)| *nth);
        let lits = find.matches(&row.id).map_or(vec![], |matches| in_row(row, item, &find.query, matches, self.pans_of(row)));
        (lits, shown)
    }

    /// The row the match shown is in, and where it is there: the first that
    /// has all of it, else the first where its line is cut.
    pub(super) fn found_place(&mut self, width: f64) -> Option<(usize, Lit)> {
        let (id, _) = self.find.as_ref()?.current().cloned()?;
        let rows: Vec<usize> = self.rows(width).rows.iter().enumerate().filter(|(_, row)| row.id == id).map(|(k, _)| k).collect();
        let mut cut = None;
        for k in rows {
            self.materialize(k);
            let (lits, shown) = self.lits(&self.built.as_ref()?.1.rows[k]);
            match lits.into_iter().find(|lit| Some(lit.nth) == shown) {
                Some(lit) if lit.whole => return Some((k, lit)),
                Some(lit) => cut = cut.or(Some((k, lit))),
                None => {}
            }
        }
        cut
    }

    /// Looks for `typed`, what the find bar says, and moves to the match
    /// before the one shown (`Some(true)`) or after it. Something else than
    /// before is looked for from where somebody reads: the first match from
    /// there on is shown, or the last before that.
    pub fn look_for(&mut self, frame: &Frame, typed: &str, older: Option<bool>) {
        let from = self.find_from(frame);
        let find = self.find.get_or_insert_with(Default::default);
        let sought = find.is_sought();
        if find.look(&self.conv, typed) && !sought {
            self.find_first(frame, from);
        }
        if let (Some(find), Some(older)) = (&mut self.find, older) {
            find.step(older);
        }
    }

    /// From where the next letters are looked for: from where the ones before
    /// them were, or from the match that was gone to since; and once somebody
    /// moved on, from the top of the view or from what they chose there.
    fn find_from(&mut self, frame: &Frame) -> Option<Began> {
        self.settle(frame);
        let (width, moves) = (frame.width(), self.place.moves());
        let mut gone_to = None;
        if let Some(find) = &self.find
            && let Some(began) = find.began.as_ref().filter(|began| began.moves == moves)
        {
            if !find.stepped {
                return Some(began.clone());
            }
            gone_to = self.found_place(width);
        }
        let (_, built) = self.built.as_ref()?;
        let y = match gone_to {
            Some((k, lit)) => built.rows[k].y + lit.parts.first().map_or(0., |part| part[1]),
            None => {
                let chosen = self.selection.as_ref().map(|(a, b)| if a <= b { a } else { b });
                let line = |row: &Row, line: usize| laid_of(row).and_then(|laid| laid.lines.get(line)).map_or(0., |line| line.y);
                let chosen = chosen.and_then(|at| built.rows.get(at.row).map(|row| row.y + text_top(row) + line(row, at.line)));
                chosen.filter(|y| (self.top..self.top + frame.height()).contains(y)).unwrap_or(self.top)
            }
        };
        let row = built.rows.iter().find(|row| row.y + row.height > y && self.conv.get(&row.id).is_some())?;
        Some(Began { row: (row.id.clone(), row.part), over: y - row.y, moves })
    }

    /// Shows the first match from `began` on.
    fn find_first(&mut self, frame: &Frame, began: Option<Began>) {
        let width = frame.width();
        let Some(began) = began else { return };
        let Some(at) = self.conv.get(&began.row.0).map(|item| item.at) else { return };
        let rows = &self.rows(width).rows;
        let Some(y) = rows.iter().find(|row| (&row.id, row.part) == (&began.row.0, began.row.1)).map(|row| row.y + began.over) else { return };
        let of_it: Vec<usize> = (0..rows.len()).filter(|&k| rows[k].id == began.row.0 && rows[k].y + rows[k].height > y).collect();
        let mut under = None::<usize>;
        for k in of_it {
            self.materialize(k);
            let Some((_, built)) = &self.built else { return };
            let row = &built.rows[k];
            let below = |lit: &Lit| lit.parts.first().is_some_and(|part| row.y + part[1] + part[3] > y + 1.);
            under = self.lits(row).0.iter().filter(|lit| below(lit)).map(|lit| lit.nth).chain(under).min();
        }
        if let Some(find) = &mut self.find {
            find.begins(&self.conv, Reads { at, id: began.row.0.clone(), under }, began);
        }
    }

    /// Brings the match shown into sight, once for each that comes. What
    /// folds it is opened. One that can be seen moves nothing; else the line
    /// it is on comes a third down the feed, as a message can be longer than
    /// that is high. A table wider than its room moves as far as it must.
    pub fn show_found(&mut self, frame: &Frame) {
        // What came since is counted first: a match that waited for it is
        // looked for in it, and not in what was held before.
        if let Some(find) = self.find.as_mut().filter(|find| find.comes) {
            find.refresh(&self.conv);
        }
        if self.find_comes() || !self.find.as_mut().is_some_and(|find| std::mem::take(&mut find.comes)) {
            return;
        }
        let Some((id, _)) = self.find.as_ref().and_then(|find| find.current()).cloned() else { return };
        let width = frame.width();
        self.open_to(width, &id);
        if self.awaits(frame, &id) || !self.open_found(width, &id) {
            self.find.iter_mut().for_each(|find| find.comes = true);
            return;
        }
        let (height, _) = self.settle(frame);
        let place = self.found_place(width).map(|(k, lit)| (k, Some(lit)));
        let place = place.or_else(|| Some((self.row_for(width, &id)?.0, None)));
        let Some(((k, lit), (_, built))) = place.zip(self.built.as_ref()) else { return };
        let row = &built.rows[k];
        let [x, y, wide, high] = lit.as_ref().and_then(|lit| lit.parts.first().copied()).unwrap_or([0., 0., row.width, row.height.min(28.)]);
        let (at, key) = (row.y + y, (row.id.clone(), row.part));
        let from = self.origin(frame, height) - f64::from(frame.feed.y) / frame.scale + at;
        // The card of the find lies over the end of the first lines.
        let ends = f64::from(frame.column.x) + (row.x + x + wide) * frame.scale;
        let clear = if self.find_card.is_some_and(|card| ends > f64::from(card.x)) { self.under_card(frame) } else { 0. };
        let seen = from >= clear.max(EDGE) && from + high <= frame.height() - EDGE;
        if let Some((table, from, to)) = lit.and_then(|lit| lit.table)
            && let Some(laid) = laid_of(row)
            && let Some(pan) = laid.pans.get(table)
        {
            // Its start, where it is wider than the room.
            let (most, least) = (from - pan.x - PAN_AIR, to - pan.x + PAN_AIR - pan.room);
            let offsets = self.pans.entry(key).or_default();
            offsets.resize(laid.pans.len(), 0.);
            offsets[table] = crate::between(offsets[table].max(least).min(most), 0., pan.most());
        }
        let (followed, moves) = (std::mem::replace(&mut self.follow, false), self.place.moves());
        self.moving = None;
        if !seen {
            self.place.rising.lets_go();
            self.read.moves();
            self.top = at - self.brought(frame);
        }
        if let Some(find) = &mut self.find {
            find.follows = find.follows.filter(|before| seen && *before == moves).or((seen && followed).then_some(moves));
        }
    }

    /// The find is over: the end is followed again where that was in sight
    /// all along.
    pub fn end_find(&mut self) {
        if self.find.take().is_some_and(|find| find.follows == Some(self.place.moves())) {
            self.follow_end();
        }
    }

    /// Opens what has the match shown, where no line of it shows that: a long
    /// message, what one quotes, or a step, with as much of what it printed or
    /// changed as it takes. What was opened for the match before folds again.
    /// False while the rest of that is on its way.
    fn open_found(&mut self, width: f64, id: &str) -> bool {
        let Some(find) = &mut self.find else { return true };
        let nth = find.current().map_or(0, |(_, nth)| *nth);
        let was = find.opened.take();
        let mut opened = Opened { id: id.to_owned(), ..Opened::default() };
        match was {
            Some(was) if was.id == id => opened = was,
            Some(was) => self.fold_found(was),
            None => {}
        }
        self.unfold_found(id, &mut opened);
        let mut all = true;
        // One thing after another, until it can be seen.
        for what in 0..3 {
            if self.found_place(width).is_some_and(|(_, lit)| lit.whole) {
                break;
            }
            let Some(item) = self.conv.get(id) else { break };
            match (what, item.kind.as_str()) {
                (0, "user") => opened.quotes |= self.opened.runs.insert(format!("{id}/quotes")),
                (0, "step" | "ask" | "plan") => {
                    // Where only messages show, one has no row while it is
                    // closed.
                    let row = self.row_for(width, id).map(|(k, _)| k).zip(self.built.as_ref()).map(|(k, (_, built))| &built.rows[k]);
                    let of = row.map_or(id, |row| &row.id).to_owned();
                    let folded = row.is_none_or(|row| match &row.body {
                        Body::Step { opens: true, open, .. } => !open,
                        Body::Answered { .. } => !self.opened.steps.contains(&of),
                        _ => false,
                    });
                    if folded && self.opened.toggle(&Act::Step(of.clone())) {
                        opened.step = Some(of);
                    }
                }
                (1, "user" | "text" | "note") => opened.whole |= self.opened.whole.insert(id.to_owned()),
                (1, "ask") => all = self.open_change(id, &mut opened),
                // What it ran is over what that printed.
                (1, "step") => match self.find.as_ref().and_then(|find| nth.checked_sub(in_its_line(item, &find.query))) {
                    Some(_) if !item.str("diff").is_empty() => all = self.open_change(id, &mut opened),
                    Some(_) if item.str("verb") == "agent" => opened.whole |= self.opened.whole.insert(id.to_owned()),
                    Some(nth) => all = self.open_out(width, id, nth, &mut opened),
                    None => opened.whole |= self.opened.whole.insert(id.to_owned()),
                },
                _ => continue,
            }
            self.opened.rev += 1;
        }
        if let Some(find) = &mut self.find {
            find.opened = Some(opened);
        }
        all
    }

    /// The parts of what item `id` says that are folded and have what is
    /// looked for open, all at once, so that its matches are counted as they
    /// stand there.
    fn unfold_found(&mut self, id: &str, opened: &mut Opened) {
        let Some((item, find)) = self.conv.get(id).zip(self.find.as_ref()) else { return };
        if !matches!(item.kind.as_str(), "text" | "thought" | "step") || !feed::written(item).contains('<') {
            return;
        }
        let mut folded = vec![];
        folded_with(&blocks(item), &find.query, &mut folded);
        let chosen = &self.opened.parts_of(item).folds;
        let shut: Vec<Chosen> = folded.into_iter().map(|(at, open)| (at, chosen.get(&at).copied(), open)).filter(|(_, chosen, open)| !chosen.unwrap_or(*open)).map(|(at, chosen, _)| (at, chosen)).collect();
        if shut.is_empty() {
            return;
        }
        self.opened.parts_mut(item).folds.extend(shut.iter().map(|(at, _)| (*at, true)));
        opened.parts.extend(shut);
        self.opened.rev += 1;
        drawing::turn();
    }

    /// Shows as much of what step `id` printed as match `nth` in that takes;
    /// whether it is here.
    fn open_out(&mut self, width: f64, id: &str, nth: usize, opened: &mut Opened) -> bool {
        let room = self.rows(width).rows.iter().find(|row| row.id == id && matches!(row.body, Body::Box { out: Some(_), .. })).map(|row| row.width);
        let (Some(room), Some(item), Some(find)) = (room, self.conv.get(id), &mut self.find) else { return true };
        // What the program did not send was printed before what it did.
        let printed = line_and_ran(item).len() + 1;
        let place = find.matches(id).and_then(|matches| matches.at.get((nth + in_its_line(item, &find.query)).checked_sub(matches.more)?)).and_then(|(from, _)| from.checked_sub(printed));
        let Some(place) = place else { return !feed::lacks(item) || self.has_come(id) };
        let rows = feed::rows_of(feed::said(item), room - 26.);
        let at = rows.partition_point(|row| row.end() <= place).min(rows.len().saturating_sub(1));
        let least = if item.str("verb") == "run" { rows.len() - at } else { at + 1 } + BEYOND;
        // Of a command that failed as many as at first are not its last ones.
        let shown = self.opened.out.get(id).copied();
        if shown.is_none_or(|shown| shown < least) {
            opened.out.get_or_insert(shown);
            self.opened.out.insert(id.to_owned(), least.max(feed::FIT + 1));
        }
        true
    }

    /// Shows all of what step `id` changed; whether that is here.
    fn open_change(&mut self, id: &str, opened: &mut Opened) -> bool {
        opened.whole |= self.opened.whole.insert(id.to_owned());
        !self.conv.get(id).is_some_and(change::cut) || self.has_come(id)
    }

    /// Asks for item `id` whole, once for what is looked for: whether that
    /// came, or will not.
    fn has_come(&mut self, id: &str) -> bool {
        if self.find.as_ref().is_none_or(|find| find.whole.as_deref() == Some(id)) {
            return !self.asked_about(id, &["item"]);
        }
        self.find.iter_mut().for_each(|find| find.whole = Some(id.to_owned()));
        self.ask(J::obj().with("do", "item").with("id", id));
        false
    }

    /// Folds what was opened for another match.
    fn fold_found(&mut self, was: Opened) {
        self.opened.rev += 1;
        if let Some(step) = was.step {
            self.opened.toggle(&Act::Step(step));
        }
        if was.quotes {
            self.opened.runs.remove(&format!("{}/quotes", was.id));
        }
        if was.whole {
            self.opened.whole.remove(&was.id);
        }
        if let Some(item) = self.conv.get(&was.id).filter(|_| !was.parts.is_empty()) {
            let folds = &mut self.opened.parts_mut(item).folds;
            // One that somebody shut since stays so.
            for (at, before) in was.parts.iter().filter(|(at, _)| folds.get(at) == Some(&true)).copied().collect::<Vec<_>>() {
                match before {
                    Some(open) => folds.insert(at, open),
                    None => folds.remove(&at),
                };
            }
            drawing::turn();
        }
        match was.out {
            Some(Some(lines)) => drop(self.opened.out.insert(was.id, lines)),
            Some(None) => drop(self.opened.out.remove(&was.id)),
            None => {}
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::feed::{Built, Cache, Opened as Shown, build};
    use super::super::find::Find;
    use super::*;
    use std::collections::{HashMap, HashSet};

    pub(in crate::app::talk) fn conversation(items: &[&str]) -> Conversation {
        let mut c = Conversation::default();
        c.apply(&J::parse(r#"{"hello":1,"epoch":"e","name":"Claude Code"}"#).unwrap());
        c.apply(&J::parse(&format!(r#"{{"n":1,"set":[{}]}}"#, items.join(","))).unwrap());
        c
    }

    /// A conversation of every kind of item, each of which says "frame".
    pub(in crate::app::talk) fn every_kind() -> Conversation {
        let long = "and then the frame goes on, ".repeat(12);
        let many = (1..=40).map(|n| if n % 13 == 0 { format!("src/frame_{n}.rs:{n}: the frame") } else { format!("line {n}") }).collect::<Vec<_>>().join("\\n");
        let said = (1..=40).map(|n| format!("Line {n}, with a frame.")).collect::<Vec<_>>().join("\\n\\n");
        let script = (1..=9).map(|n| format!("\\techo frame {n} # {long}")).collect::<Vec<_>>().join("\\r\\n");
        let wrote = (1..=900).map(|n| if n % 299 == 0 { format!("+\\tlet frame_{n} = 1; // {long}\\n") } else { format!("+line {n}\\n") }).collect::<String>();
        conversation(&[
            r#"{"id":"u","kind":"user","at":1,"state":"sent","text":"> **src/render.rs**\n> let frame = 1;\n> frame += 1;\n\nWhy is this frame slow? A frame has 16 ms."}"#,
            &format!(r#"{{"id":"u2","kind":"user","at":2,"state":"sent","text":"{said}"}}"#),
            r#"{"id":"t","kind":"turn","at":3,"began":0,"ms":9000,"end":"done"}"#,
            r#"{"id":"h","kind":"thought","turn":"t","at":4,"ms":9000,"text":"The **frame** is drawn whole, `frame` after frame."}"#,
            &format!(r#"{{"id":"s1","kind":"step","turn":"t","at":5,"verb":"run","title":"Ran","about":"Time each frame","what":"cargo bench frame\ncargo test frame # {long}","out":"frame 1\n\u001b[31mfra\u001b[0mme 2, {long}\n","state":"done","exit":0}}"#),
            &format!(r#"{{"id":"s2","kind":"step","turn":"t","at":6,"verb":"run","title":"Ran","what":"cargo run --example frame -- {long}","out":"{many}","state":"done","exit":0}}"#),
            &format!(r#"{{"id":"s3","kind":"step","turn":"t","at":7,"verb":"read","title":"Read","what":"src/frame.rs","out":"{many}","state":"done"}}"#),
            r#"{"id":"s4","kind":"step","turn":"t","at":8,"verb":"edit","title":"Edited","what":"src/frame.rs","diff":"@@ -1 +1 @@\n-let frame = 1;\n+let frame = 2;\n","out":"the frame","state":"done"}"#,
            &format!(r#"{{"id":"s5","kind":"step","turn":"t","at":8.5,"verb":"edit","title":"Edited","what":"src/frame.rs","diff":"@@ -7 +7,900 @@\n-the frame\n{wrote}","state":"done","add":900,"del":1}}"#),
            &format!(r#"{{"id":"s6","kind":"step","turn":"t","at":8.7,"verb":"run","title":"Ran","what":"for frame in 1\n{script}\n\ndone\n","out":"Exit code 101\n{many}\nthread 'frame' panicked at src/frame.rs:41:9:\nassertion failed: frame == 2\n{many}\n","state":"failed","exit":101}}"#),
            r#"{"id":"g","kind":"step","turn":"t","at":9,"verb":"agent","title":"Asked a sub-agent","what":"Look at the frame","out":"The frame is fine.","state":"done"}"#,
            r#"{"id":"g1","kind":"step","turn":"t","in":"g","at":10,"verb":"run","title":"Ran","what":"grep -rn frame src","out":"src/frame.rs:1: frame","state":"done","exit":0}"#,
            r#"{"id":"g2","kind":"text","turn":"t","in":"g","at":11,"text":"The frame is fine."}"#,
            r#"{"id":"g3","kind":"step","turn":"t","at":12,"verb":"agent","title":"Asked a sub-agent","what":"Read each frame","out":"No **frame** is read twice:\n\n- `frame.rs`, the frame\n\n<details><summary>Each frame</summary>\n\nA frame and another frame.\n\n</details>\n","state":"done"}"#,
            r#"{"id":"p","kind":"plan","turn":"t","at":13,"steps":[{"text":"Draw the frame","does":"Drawing the frame, a frame at a time","state":"doing"},{"text":"Count each frame","state":"done"}]}"#,
            &format!(r#"{{"id":"a1","kind":"ask","turn":"t","at":14,"of":"allow","state":"answered","title":"Run this frame?","code":"make frame\nmake the frame again {long}","why":"For a sub-agent: Look at the frame\nTo see the frame, {long}\nIt may change a frame.","answer":{{"by":"Ada","choice":"yes"}},"choices":[{{"id":"yes","name":"Allow","main":true}}]}}"#),
            r#"{"id":"a3","kind":"ask","turn":"t","at":14.5,"of":"allow","state":"answered","title":"Make this edit?","what":"src/frame.rs","code":"the frame","diff":"@@ -1 +1 @@\n-frame\n+a frame\n","why":"So that the frame is one","answer":{"by":"Ada","choice":"yes"},"choices":[{"id":"yes","name":"Allow","main":true}]}"#,
            r#"{"id":"a2","kind":"ask","turn":"t","at":15,"of":"choose","state":"answered","questions":[{"id":"q1","title":"Which `frame`?","choices":[{"id":"f","name":"The **frame** in front"}]},{"id":"q2","title":"And the last frame?","choices":[]}],"answer":{"by":"Ada","answers":{"q1":["f","and my frame"],"q2":[]}}}"#,
            r#"{"id":"n1","kind":"note","turn":"t","at":16,"tone":"warn","text":"The frame was kept.","more":"A frame of 2"}"#,
            r#"{"id":"n2","kind":"note","at":17,"of":"compact","before":152000,"after":9800}"#,
            r#"{"id":"o","kind":"weather","at":18,"title":"A frame of clouds"}"#,
            r#"{"id":"x","kind":"text","turn":"t","at":19,"text":"Each frame:\n\n1. the frame\n2. *the* frame\n\n| frame | what a frame of this many words is about |\n|---|---|\n| a frame | frame |\n\n```rust\nlet frame = frame();\n```"}"#,
            r#"{"id":"x2","kind":"text","turn":"t","at":19.2,"text":"A frame first.\n\n<details><summary>What the frame has</summary>\n\nThe frame, `a frame` and\n\n<details open><summary>the frame in it</summary>\n\nOne frame.\n\n</details>\n\n</details>\n\n::moonship-visual{file=\"frame-7c1e.html\" title=\"Each frame by its time\"}\n\n<details><summary>And another</summary>\n\nIts frame.\n\n</details>\n\nThe last frame[^1].\n\n[^1]: A frame of a note."}"#,
            r#"{"id":"u3","kind":"user","at":19.4,"state":"sent","text":"- **frame** one\n- a `frame` two\n\n```\nthe frame <b>\n```\n\n1) the_frame_"}"#,
            &format!(r#"{{"id":"n3","kind":"note","at":19.6,"tone":"bad","failure":{{"kind":"server"}},"text":"The frame could not be sent.","more":"frame error 1\n{}","actions":[]}}"#, (2..=9).map(|n| format!("frame error {n}, and {long}")).collect::<Vec<_>>().join("\\n")),
            r#"{"id":"w","kind":"user","at":20,"state":"waiting","text":"One frame more"}"#,
        ])
    }

    /// Its rows with every run of steps open.
    pub(in crate::app::talk) fn all_runs(c: &Conversation, opened: &mut Shown, width: f64) -> Built {
        let mut cache = Cache::default();
        loop {
            let built = build(c, &mut cache, opened, width, 0.);
            let folded: Vec<String> = built.rows.iter().filter_map(|row| if let Some(Act::Run(run)) = &row.act { Some(run.clone()) } else { None }).filter(|run| !opened.runs.contains(run)).collect();
            if folded.is_empty() {
                return built;
            }
            opened.runs.extend(folded);
        }
    }

    /// Every match that is counted is lit in one of its item's rows once what
    /// folds it is open, however narrow those are, and is counted only where
    /// it is: a person who goes from one to the next sees each.
    #[test]
    fn every_match_that_is_counted_is_lit_in_a_row_that_can_be_opened() {
        let c = every_kind();
        for query in ["frame", "the frame", "fra", "frame fram", "compacted", "src/", "goes on, and then", "e", "ışık"] {
            let mut find = Find::default();
            find.look(&c, query);
            let mut counted: HashMap<&str, HashSet<usize>> = HashMap::new();
            for (id, nth) in &find.hits {
                counted.entry(id).or_default().insert(*nth);
            }
            for width in [260., 420., 760.] {
                let mut opened = Shown { runs: ["u/quotes".to_owned()].into(), ..Shown::default() };
                for item in &c.items {
                    opened.turns.insert(item.id.clone());
                    opened.steps.insert(item.id.clone());
                    opened.thoughts.insert(item.id.clone());
                    opened.whole.insert(item.id.clone());
                    opened.out.insert(item.id.clone(), 9000);
                    let mut folded = vec![];
                    folded_with(&blocks(item), query, &mut folded);
                    opened.parts_mut(item).folds.extend(folded.into_iter().map(|(at, _)| (at, true)));
                }
                let built = all_runs(&c, &mut opened, width);
                for item in &c.items {
                    let counted = counted.get(item.id.as_str()).cloned().unwrap_or_default();
                    let mut seen = HashSet::new();
                    for row in built.rows.iter().filter(|row| row.id == item.id) {
                        let matches = find.matches(&item.id).unwrap_or(Matches { at: &[], more: 0 });
                        for lit in in_row(row, item, query, matches, &[]) {
                            assert!(!lit.parts.is_empty(), "{query} in {}: {lit:?}", item.id);
                            for [x, y, wide, high] in &lit.parts {
                                assert!(*x >= 0. && *y >= -1. && y + high <= row.height + 1.5, "{query} in {} at {width}: {lit:?} of {}", item.id, row.height);
                                assert!(lit.table.is_some() || x + wide <= row.width + 20., "{query} in {} at {width}: {lit:?} of {}", item.id, row.width);
                            }
                            // In a box the very letters are lit.
                            if let Body::Box { lines, more, out, .. } = &row.body {
                                let (tops, cell) = (feed::Tops::of(lines, more.is_some(), *out), wide(Style::Printed, "0"));
                                let letters = |[x, y, wide, _]: &[f64; 4]| {
                                    let line = &lines[(0..lines.len()).find(|k| tops.line(*k) == *y).unwrap()].text;
                                    line.chars().skip(((x - 13.) / cell).round() as usize).take((wide / cell).round() as usize).collect::<String>()
                                };
                                let read: String = lit.parts.iter().map(letters).collect();
                                assert!(!lit.whole || crate::letters::typed(&read) == query, "{query} in {} at {width}: {read}", item.id);
                            }
                            // Nothing shows more of what a sub-agent was given,
                            // of a plan's step or of an edited file's name than
                            // its line has room for.
                            let line = matches!(row.body, Body::Step { .. }) && !item.str("diff").is_empty();
                            if lit.whole || line || feed::is_agent(item) || item.kind == "plan" {
                                seen.insert(lit.nth);
                            }
                        }
                    }
                    assert_eq!(seen, counted, "{query} in {} at {width}", item.id);
                }
            }
        }
    }

    /// Closed, a step has those that its own line shows, whole or where that
    /// is cut; the rest are for what opens it.
    #[test]
    fn a_line_that_is_cut_has_its_sign_lit_for_what_it_leaves_out() {
        let c = every_kind();
        let mut opened = Shown { turns: ["t".to_owned()].into(), shows: crate::settings::Steps::Everything, ..Shown::default() };
        let built = all_runs(&c, &mut opened, 520.);
        let mut find = Find::default();
        find.look(&c, "frame");
        let line = |id: &str| {
            let row = built.rows.iter().find(|row| row.id == id && matches!(row.body, Body::Step { .. }) && row.part == 0).unwrap();
            in_row(row, c.get(id).unwrap(), "frame", find.matches(id).unwrap(), &[]).iter().map(|lit| (lit.nth, lit.whole)).collect::<Vec<_>>()
        };
        // Its own words alone, not the command they are for.
        assert_eq!(line("s1"), [(0, true)]);
        // The command's first is there, and what follows is under its end.
        let long = line("s2");
        assert!(long[0] == (0, true) && long.len() > 3 && long.iter().any(|(_, whole)| !whole), "{long:?}");
        assert_eq!(line("s3"), [(0, true)]);
    }

    #[cfg(target_os = "linux")]
    mod drawn {
        use super::super::super::asking::tests::heard::hears;
        use super::super::super::long::{
            drawn::{chat, draw, frame},
            told,
        };
        use super::*;

        /// The find bar says `typed`, and goes on as `older` says: which match
        /// is shown of how many, and of which item.
        fn find(talk: &mut Talk, typed: &str, older: Option<bool>) -> (Option<(u32, u32)>, String) {
            {
                let _size = crate::app::talk::size::held();
                let frame = frame(talk);
                talk.look_for(&frame, typed, older);
                talk.show_found(&frame);
            }
            draw(talk);
            (talk.found().0, talk.find.as_ref().and_then(|find| find.current()).map_or(String::new(), |(id, _)| id.clone()))
        }

        /// Whether the match shown can be read where it is.
        fn in_sight(talk: &mut Talk) -> bool {
            let frame = frame(talk);
            let (top, room) = (talk.top, frame.height());
            let (k, lit) = talk.found_place(frame.width()).unwrap();
            let y = talk.built.as_ref().unwrap().1.rows[k].y + lit.parts[0][1];
            lit.whole && y >= top && y + lit.parts[0][3] <= top + room
        }

        #[test]
        fn a_find_begins_where_one_reads_and_what_is_in_sight_moves_nothing() {
            let mut talk = chat(&told(200, 4));
            let users = talk.conv.items.iter().filter(|item| item.kind == "user" && item.str("text").starts_with("Look at part")).count() as u32;
            assert!(users > 10);
            // At the end: the first in sight, else the last before; the page
            // stays, and so does the end while no more comes.
            let end = talk.top;
            let first = |talk: &Talk, top: f64| {
                let rows = &talk.built.as_ref().unwrap().1.rows;
                rows.iter().find(|row| row.y + row.height > top + 1. && row.id.starts_with('u') && row.id != "u").map(|row| row.id.clone())
            };
            let there = first(&talk, end);
            let (count, id) = find(&mut talk, "look at part", None);
            assert_eq!(id, there.clone().unwrap_or(format!("u{users}")));
            assert_eq!(count, Some((id[1..].parse().unwrap(), users)));
            assert!(in_sight(&mut talk) && (there.is_none() || talk.top == end), "{} {end}", talk.top);
            talk.end_find();

            // Further up: from the top of the view on.
            let (frame, _) = (frame(&talk), draw(&mut talk));
            talk.scroll(&frame, 3000.);
            draw(&mut talk);
            let read = talk.top;
            let there = first(&talk, read).unwrap();
            let (count, id) = find(&mut talk, "look", None);
            assert_eq!((id.as_str(), count.unwrap().0.to_string()), (there.as_str(), there[1..].to_owned()));
            assert!(in_sight(&mut talk));
            let seen = talk.top;
            // More letters go on from there, wherever the last ones led.
            let last = format!("u{users}");
            assert_eq!(find(&mut talk, &format!("look at part {users} "), None).1, last);
            assert!(in_sight(&mut talk) && talk.top > seen);
            assert_eq!(find(&mut talk, "look at", None).1, there);
            assert!(in_sight(&mut talk));
            // Up is the one before it; and more letters go on from that.
            let before = format!("u{}", there[1..].parse::<u32>().unwrap() - 1);
            assert_eq!(find(&mut talk, "look at", Some(true)), (count.map(|(k, n)| (k - 1, n)), before.clone()));
            assert_eq!(find(&mut talk, "look at p", None).1, before);
            assert_eq!(find(&mut talk, "look at p", Some(false)).1, there);
            // One who moves on themself begins where they are then.
            talk.scroll(&frame, 2500.);
            draw(&mut talk);
            let there = first(&talk, talk.top).unwrap();
            assert_ne!(find(&mut talk, "look at pa", None).1, id);
            assert_eq!(talk.find.as_ref().unwrap().current().unwrap().0, there);
            // Round at the ends.
            assert_eq!(find(&mut talk, &format!("look at part {users} "), None).0, Some((1, 1)));
            assert_eq!(find(&mut talk, "no such words", None), (None, String::new()));
        }

        #[test]
        fn the_end_is_followed_again_once_a_find_that_moved_nothing_is_over() {
            let mut talk = chat(&told(40, 4));
            let end = talk.top;
            let (_, id) = find(&mut talk, "It is", None);
            assert_eq!((id.as_str(), talk.top, talk.follow), ("x", end, false));
            // More comes meanwhile: what was found stays where it is.
            let grows = |n: u32, from: usize, text: &str| format!(r#"{{"n":{n},"grow":{{"id":"x","from":{from},"text":"{text}"}}}}"#);
            hears(&mut talk, &[grows(2, 5, &" many words and".repeat(100))]);
            draw(&mut talk);
            assert_eq!((talk.top, talk.follow), (end, false));
            talk.end_find();
            draw(&mut talk);
            assert!(talk.follow && talk.top > end + 40.);
            // Not where the find led elsewhere, nor where the person went on
            // by themself.
            find(&mut talk, "look at part 1 ", None);
            assert!(in_sight(&mut talk));
            talk.end_find();
            draw(&mut talk);
            assert!(!talk.follow);
            talk.follow_end();
            draw(&mut talk);
            find(&mut talk, "It is", None);
            let frame = frame(&talk);
            talk.scroll(&frame, 60.);
            talk.end_find();
            assert!(!talk.follow);
        }

        #[test]
        fn a_match_in_what_a_command_printed_opens_as_much_of_it_as_it_takes_and_folds_it_again() {
            let out = |marks: &[usize]| (1..=80).map(|n| if marks.contains(&n) { format!("line {n}: the needle") } else { format!("line {n}") }).collect::<Vec<_>>().join("\\n");
            let step = |id: &str, at: usize, verb: &str, marks: &[usize]| format!(r#"{{"id":"{id}","kind":"step","turn":"t1","at":{at},"verb":"{verb}","title":"Does","what":"it","out":"{}","state":"done"}}"#, out(marks));
            let mut lines = told(17, 4);
            lines.push(format!(r#"{{"n":2,"set":[{},{}]}}"#, step("r1", 4, "run", &[20, 79]), step("r2", 4, "read", &[50])));
            let mut talk = chat(&lines);
            let shown = |talk: &Talk, id: &str| (talk.opened.steps.contains(id), talk.opened.out.get(id).copied());
            // The turn, its run of steps and the step open; and of the output
            // the end from a little before the match on.
            let (count, id) = find(&mut talk, "needle", Some(true));
            assert_eq!((count, id.as_str()), (Some((3, 3)), "r2"));
            assert!(in_sight(&mut talk));
            assert_eq!(shown(&talk, "r2"), (true, Some(50 + BEYOND)));
            find(&mut talk, "needle", Some(true));
            assert!(in_sight(&mut talk));
            assert_eq!((shown(&talk, "r2"), shown(&talk, "r1")), ((false, None), (true, None)));
            find(&mut talk, "needle", Some(true));
            assert!(in_sight(&mut talk));
            assert_eq!(shown(&talk, "r1"), (true, Some(80 - 19 + BEYOND)));
            // A step somebody opened stays open.
            find(&mut talk, "needle", Some(true));
            assert_eq!(shown(&talk, "r1"), (false, None));
            talk.opened.toggle(&Act::Step("r1".into()));
            find(&mut talk, "needle", Some(true));
            find(&mut talk, "needle", Some(false));
            assert_eq!(shown(&talk, "r1"), (true, None));
        }

        /// Of a command that failed what says why stands over its last lines:
        /// a match in what is left out between them, or before, is shown with
        /// all from there on.
        #[test]
        fn a_match_that_a_failed_command_leaves_out_is_shown_with_all_from_there_on() {
            let said = |n: usize| if [10, 45, 79].contains(&n) { format!("line {n}: the needle") } else if n == 30 { "error: the needle broke".into() } else { format!("line {n}") };
            let out = (1..=80).map(said).collect::<Vec<_>>().join("\\n");
            let mut lines = told(17, 4);
            lines.push(format!(r#"{{"n":2,"set":[{{"id":"r","kind":"step","turn":"t1","at":4,"verb":"run","title":"Ran","what":"make","out":"Exit code 2\n{out}\n","state":"failed","exit":2}}]}}"#));
            let mut talk = chat(&lines);
            assert_eq!(find(&mut talk, "exit code", None).0, None);
            // How much of it is shown for each, from the last to the first.
            // The line that tells of the error stands over them already.
            let takes = [None, Some(80 - 44 + BEYOND), Some(80 - 44 + BEYOND), Some(80 - 9 + BEYOND)];
            for (k, takes) in takes.into_iter().enumerate() {
                let (count, id) = find(&mut talk, "needle", Some(true));
                assert_eq!((count, id.as_str()), (Some((4 - k as u32, 4)), "r"));
                assert!(in_sight(&mut talk), "{k}");
                assert_eq!(talk.opened.out.get("r").copied(), takes, "{k}");
            }
        }

        #[test]
        fn the_rest_of_what_a_command_printed_comes_as_a_match_in_it_is_gone_to() {
            let all: Vec<String> = (1..=600).map(|n| if n % 200 == 0 { format!("line {n}: the needle") } else { format!("line {n} of it") }).collect();
            let step = |out: &[String], cut: &str| format!(r#"{{"id":"r","kind":"step","turn":"t1","at":4,"verb":"run","title":"Ran","what":"make","out":"{}\\n"{cut},"state":"done"}}"#, out.join("\\n"));
            let mut lines = told(17, 4);
            lines[0] = r#"{"hello":1,"epoch":"e1","chat":"c","name":"Claude Code","agent":"claude","find":true}"#.into();
            lines.push(format!(r#"{{"n":2,"set":[{}]}}"#, step(&all[450..], r#","cut":7000"#)));
            let mut talk = chat(&lines);
            assert_eq!(find(&mut talk, "needle", None), (Some((1, 1)), "r".into()));
            let asked = talk.find.as_mut().unwrap().asks_now();
            talk.find_told(&asked, &J::parse(r#"{"found":[{"id":"r","at":4,"times":3,"out":3}]}"#).unwrap());
            draw(&mut talk);
            // The one shown is the last of them all, and stays.
            assert_eq!((talk.found().0, in_sight(&mut talk)), (Some((3, 3)), true));
            assert_eq!(find(&mut talk, "needle", Some(true)).0, Some((2, 3)));
            let asks = |talk: &Talk| talk.asked.iter().filter(|(_, asked)| asked.str("do") == Some("item") && asked.str("id") == Some("r")).map(|(key, _)| key.clone()).collect::<Vec<_>>();
            let key = asks(&talk);
            assert_eq!(key.len(), 1);
            draw(&mut talk);
            assert_eq!(asks(&talk).len(), 1);
            hears(&mut talk, &[format!(r#"{{"re":"{}","item":{}}}"#, key[0], step(&all, ""))]);
            draw(&mut talk);
            assert!(in_sight(&mut talk) && asks(&talk).is_empty());
            assert_eq!(talk.found().0, Some((2, 3)));
            // One that is not told any more is not waited for.
            find(&mut talk, "needle", Some(true));
            assert!(in_sight(&mut talk));
        }

        /// Brought to a third down the feed, whatever it is in, and not under
        /// what folds away.
        #[test]
        fn every_match_comes_into_sight_as_one_goes_from_one_to_the_next() {
            let mut talk = chat(&[r#"{"hello":1,"epoch":"e1","chat":"c","name":"Claude Code"}"#.into(), r#"{"n":1,"ready":true}"#.into()]);
            let c = every_kind();
            let all: Vec<String> = c.items.iter().map(|item| item.j.text()).collect();
            hears(&mut talk, &[format!(r#"{{"n":2,"set":[{}]}}"#, all.join(","))]);
            draw(&mut talk);
            let (count, _) = find(&mut talk, "frame", None);
            let n = count.unwrap().1;
            assert!(n > 60, "{n}");
            for k in 0..n {
                let (count, id) = find(&mut talk, "frame", Some(true));
                assert!(in_sight(&mut talk), "{k}: {count:?} in {id}, {:?}", talk.found_place(frame(&talk).width()));
            }
        }
    }
}

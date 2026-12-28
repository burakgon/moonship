//! A page an agent drew into its answer, as the window shows it: a card where
//! the answer names it (`chat/visuals/line.rs`), with its title, that opens
//! the page large, or the page itself where the system draws one in its place
//! (`in_place.rs`). The chat's program has the page: it is asked for by its
//! name as somebody opens it, or as its place comes near the view, and once
//! more a little later where it is not there yet while its agent still writes.
//!
//! What opens is a file of this computer's own, made of what the program gave
//! in a folder for its owner alone, so that a page of another computer opens
//! as one of this does. The page stands in it in a frame without a place of
//! its own: nothing in it leads the page around it elsewhere.

use super::drawing::button;
use super::footnotes;
use super::in_place::{self, Places};
use super::markdown::{self, Block, Span};
use super::model;
use super::text::{self, Deco, Ink, Laid, Look, wide};
use super::view::{Hit, Talk, Want};
use crate::app::{card::Paint, glyphs::Style, icons::Icon, renderer::Align, sidebar::Rect, theme::Theme, webs};
use crate::chat::{js::J, visuals::line};
use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

/// A page where an answer shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// Its file's name, by which its computer knows it.
    pub file: String,
    pub title: String,
    /// Where its title is written in the answer.
    pub at: usize,
}

/// The blocks of an answer, the pages it shows among them; `open` while it
/// still streams. What copies and tells an answer leaves out the same lines.
pub fn blocks(text: &str, open: bool) -> Vec<Block> {
    let text = if open { line::coming(text) } else { text };
    let (mut all, mut from) = (vec![], 0);
    for line::Placed { line, called, page } in line::placed(text) {
        all.append(&mut markdown::a_part(&text[..line.start], from, false).0);
        all.push(Block::Page(Shown { file: page.file, title: page.title, at: called }));
        from = line.end;
    }
    all.append(&mut markdown::a_part(text, from, open).0);
    // A page stands between words that are one text: a note under it is that
    // of a number over it.
    if text.contains("[^") {
        footnotes::settle(&mut all, open);
    }
    all
}

/// Whether an answer that is being written shows a page, or its last line may
/// yet become one that does.
pub fn among(text: &str) -> bool {
    line::coming(text).len() < text.len() || !line::placed(text).is_empty()
}

/// What an item says, in words: without the lines of an answer that show a
/// page. So it is copied, quoted and told elsewhere.
pub fn said(item: &model::Item) -> Cow<'_, str> {
    let text = item.str("text");
    if item.kind == "text" { line::without(text) } else { Cow::Borrowed(text) }
}

/// The room at a card's sides, as in a block of code, over and under its
/// words, and that of the sign before them.
const SIDE: f64 = 14.;
const OVER: f64 = 9.;
const SIGN: f64 = 26.;
/// How high a line of its title is, and what is said under it.
const LINE: f64 = 22.;
const SAYS: f64 = 18.;
/// What its button is called, and in how narrow a card it is a sign alone.
pub(super) const OPEN: &str = "Open";
pub(super) const AGAIN: &str = "Try Again";
/// What it is called where the page would stand in its place and is not
/// shown there before somebody says so.
const SHOW: &str = "Show Page";
/// What is said under the title of one that lies there, and of one that is
/// on its way.
const PAGE: &str = "Page";
const OPENS: &str = "Opening…";
const NARROW: f64 = 280.;
pub(super) const SIGN_ALONE: f64 = 16.;

pub(super) fn button_width(word: &str) -> f64 {
    22. + wide(Style::Note, word)
}

/// The room at the end of a page's title for what its button may say.
pub(super) fn button_room(room: f64) -> f64 {
    if room < NARROW { SIGN_ALONE } else { [OPEN, AGAIN, SHOW].map(button_width).into_iter().fold(0., f64::max) }
}

/// The words of a page's title, found where they are written.
pub(super) fn title(shown: &Shown) -> Span {
    Span { text: shown.title.clone(), src: shown.at, end: shown.at + shown.title.len(), ..Span::default() }
}

/// A page in an answer: as it stands in its place, or its card.
pub fn put(shown: &Shown, (room, x, ink): (f64, f64, Ink), y: &mut f64, laid: &mut Laid) {
    let stands = laid.drawings.parts().and_then(|parts| parts.pages.get(&shown.at)).copied();
    match stands {
        Some(high) => in_place::lay(shown, high, (room, x), y, laid),
        None => card(shown, (room, x, ink), y, laid),
    }
}

fn card(shown: &Shown, (room, x, ink): (f64, f64, Ink), y: &mut f64, laid: &mut Laid) {
    let top = *y;
    let button = button_room(room);
    let look = Look { style: Style::Strong, line: LINE, ink };
    let inner = room - 2. * SIDE - SIGN - button - 16.;
    let high = text::paragraph(&[title(shown)], look, inner, x + SIDE + SIGN, top + OVER, &mut laid.lines);
    *y += 2. * OVER + high + SAYS;
    laid.decos.push(Deco::Page { x, y: top, width: room, height: *y - top, button, shown: shown.clone() });
    laid.decos.push(Deco::Fill { x, y: top, width: room, height: *y - top, radius: 12., alpha: 0x0d, ink: Ink::Label, pan: 0 });
}

/// How long after another a page that is not there yet is asked for again:
/// its line may come before its file.
const LATER: [Duration; 3] = [Duration::from_millis(1500), Duration::from_secs(4), Duration::from_secs(10)];

/// The pages of a chat: those that were asked for, by their files' names, and
/// those that stand in their places.
#[derive(Debug, Default)]
pub struct Pages {
    of: HashMap<String, State>,
    /// What is said where its computer's program gives none.
    older: Option<String>,
    pub(super) places: Places,
    /// Whether a page with a script stands in its place now, and that
    /// somebody had one of this conversation shown.
    pub(super) runs: bool,
    pub(super) shown: bool,
    /// The calls of pages that the program was asked for, by their keys: the
    /// number of the page as it is open, and of the call in it.
    pub(super) calls: HashMap<String, (u32, f64)>,
    /// The turn that ran as it was looked last.
    turn: Option<String>,
}

#[derive(Debug)]
enum State {
    Comes(Coming),
    /// Why it was not to be had, and whether its agent was still at work then:
    /// it may be there once that is done.
    Not(String, bool),
}

/// A page on its way.
#[derive(Debug)]
struct Coming {
    shown: Shown,
    /// The answer that shows it.
    item: String,
    /// Somebody waits for it to open large; else it comes for its place.
    opens: bool,
    /// The one that is here already, by its stamp: it stays unless this one
    /// is another.
    have: Option<String>,
    tries: usize,
    /// When it is asked for once more.
    again: Option<Instant>,
    /// Of a long one, what came so far, and what it is told by.
    stamp: String,
    html: String,
}

/// A page that is here, whole.
#[derive(Debug, Clone, PartialEq)]
pub struct Whole {
    pub shown: Shown,
    pub stamp: String,
    pub html: String,
    /// Whether a script runs in it, as its computer says.
    pub runs: bool,
    /// Its file was not there yet at the press: its person may be elsewhere
    /// by now.
    pub late: bool,
}

/// What comes next of a page that was asked for.
#[derive(Debug, PartialEq)]
enum Next {
    /// More is asked of its computer.
    Ask(J),
    /// It is asked for once more, so much later.
    Later(Duration),
    /// It is here, to be opened large, or for its place alone.
    Open(Box<Whole>),
    Here(Box<Whole>),
    /// The one that is here stays.
    Same,
    /// Its card says why not, or nothing was asked.
    Nothing,
}

/// The request for the page in `file`.
fn wanted(file: &str) -> J {
    J::obj().with("do", "visual").with("file", file)
}

impl Pages {
    /// What is said under the title of `file`, and what its button does,
    /// where it has one.
    fn says(&self, file: &str) -> (&str, Option<&'static str>) {
        match (&self.older, self.of.get(file)) {
            (Some(older), _) => (older, None),
            (None, Some(State::Comes(coming))) if coming.opens => (OPENS, Some(OPEN)),
            (None, None | Some(State::Comes(_))) => (PAGE, Some(if self.waits(file) { SHOW } else { OPEN })),
            (None, Some(State::Not(why, _))) => (why, Some(AGAIN)),
        }
    }

    /// Whether a press on the card of `file` does anything.
    fn opens(&self, file: &str) -> bool {
        self.says(file).1.is_some() && !matches!(self.of.get(file), Some(State::Comes(coming)) if coming.opens)
    }

    /// Takes in that the page `item` shows is asked for: to be opened large,
    /// or for its place, where one of its name may be here.
    pub(super) fn comes(&mut self, item: &str, shown: &Shown, opens: bool, have: Option<String>) -> J {
        let asks = wanted(&shown.file);
        let asks = if let Some(stamp) = &have { asks.with("have", stamp) } else { asks };
        let coming = Coming { shown: shown.clone(), item: item.to_owned(), opens, have, tries: 0, again: None, stamp: String::new(), html: String::new() };
        self.of.insert(shown.file.clone(), State::Comes(coming));
        asks
    }

    /// Takes in a press on the card of a page: what is asked for that.
    fn press(&mut self, item: &str, shown: &Shown) -> Option<J> {
        // It comes for its place already: it is opened as well.
        if let Some(State::Comes(coming)) = self.of.get_mut(&shown.file) {
            coming.opens = true;
            return None;
        }
        // One that was not to be had is tried again for its place.
        let opens = !(self.draws() && self.failed(&shown.file));
        Some(self.comes(item, shown, opens, None))
    }

    /// Whether the pages stand in their places where they are here.
    pub(super) fn draws(&self) -> bool {
        webs::here() && self.older.is_none()
    }

    /// Whether the page `file` is here and stands on its card until somebody
    /// has it shown.
    pub(super) fn waits(&self, file: &str) -> bool {
        self.draws() && !self.runs && self.places.runs(file)
    }

    /// Whether the page `file` is to be asked for, for its place: it is not
    /// here, or was looked at so long ago that it may be another now.
    pub(super) fn lacks(&self, file: &str) -> bool {
        !self.of.contains_key(file) && self.places.lacks(file)
    }

    /// Whether it was not to be had.
    pub(super) fn failed(&self, file: &str) -> bool {
        matches!(self.of.get(file), Some(State::Not(..)))
    }

    /// The chat's program began anew, maybe with an`other` conversation:
    /// nothing is on its way any more. Of the same one what is here stays,
    /// until it is known what it is now.
    pub(super) fn renew(&mut self, other: bool) {
        if other {
            *self = Self::default();
        } else {
            self.of.clear();
            self.places.again();
        }
    }

    /// Takes in which turn runs now. Once one is over what stands in a place
    /// may be another page, and one that was not there may have come.
    pub(super) fn turns(&mut self, now: Option<&str>) {
        if self.turn.as_deref() == now {
            return;
        }
        if self.turn.is_some() && self.draws() {
            self.of.retain(|_, state| !matches!(state, State::Not(_, true)));
            self.places.again();
        }
        self.turn = now.map(str::to_owned);
    }

    /// The answer that shows `file`, where that is on its way.
    fn item(&self, file: &str) -> Option<&str> {
        match self.of.get(file)? {
            State::Comes(coming) => Some(&coming.item),
            State::Not(..) => None,
        }
    }

    /// Takes in what the program says of `file` at `now`; `writes` while the
    /// agent is still at the answer that shows it.
    fn told(&mut self, file: &str, answer: &J, writes: bool, now: Instant) -> Next {
        let Some(State::Comes(coming)) = self.of.get_mut(file) else { return Next::Nothing };
        let told = answer.get("visual");
        // It is as it was, or not to be had now: that one stays.
        if coming.have.is_some() && told.and_then(|told| told.str("html")).is_none() {
            self.of.remove(file);
            return Next::Same;
        }
        let why = match told.map(|told| (told, told.str("why"), told.str("html"))) {
            Some((_, Some("gone"), _)) if writes && coming.tries < LATER.len() => {
                let later = LATER[coming.tries];
                (coming.tries, coming.again) = (coming.tries + 1, Some(now + later));
                return Next::Later(later);
            }
            Some((_, Some("large"), _)) => "This page is too large to show.",
            Some((_, Some("not-text" | "outside"), _)) => "This page cannot be read.",
            Some((_, Some(_), _)) => "This page is not there any more.",
            Some((told, None, Some(html))) => {
                let stamp = told.str("stamp").unwrap_or_default();
                // It changed meanwhile: this is its beginning as it is now.
                if coming.stamp != stamp {
                    (coming.stamp, coming.html) = (stamp.to_owned(), String::new());
                }
                coming.html.push_str(html);
                if let Some(next) = told.num("next") {
                    return Next::Ask(wanted(file).with("stamp", stamp).with("from", next));
                }
                let page = Whole { shown: coming.shown.clone(), stamp: stamp.to_owned(), html: std::mem::take(&mut coming.html), runs: told.flag("runs"), late: coming.tries > 0 };
                let opens = coming.opens;
                self.of.remove(file);
                return if opens { Next::Open(Box::new(page)) } else { Next::Here(Box::new(page)) };
            }
            _ => answer.str("error").unwrap_or("This page cannot be read."),
        };
        self.of.insert(file.to_owned(), State::Not(why.to_owned(), writes));
        Next::Nothing
    }

    /// The requests for those that were not there yet, where it is time.
    fn due(&mut self, now: Instant) -> Vec<J> {
        let due = |state: &mut State| match state {
            State::Comes(coming) => coming.again.take_if(|at| *at <= now).map(|_| wanted(&coming.shown.file)),
            State::Not(..) => None,
        };
        self.of.values_mut().filter_map(due).collect()
    }
}

/// Draws the pages in the answer `id` laid out with its top left at (`x`,
/// `y`). The pointer is over the title of the page in the file `over`, or
/// over what is said where the one written at `stopped` stood.
pub fn paint(laid: &Laid, (id, pages): (&str, &Pages), (over, stopped): (Option<&str>, Option<usize>), p: &mut Paint<'_, '_>, t: &Theme, (x, y): (i32, i32), clip: Rect) {
    let c = &t.chrome;
    for deco in &laid.decos {
        if let Deco::Drawn { shown, .. } = deco {
            in_place::paint(deco, pages.places.spot(id, shown.at), (over == Some(&shown.file), stopped == Some(shown.at)), p, t, (x, y), clip);
        }
        let Deco::Page { x: left, y: top, width, height, button: room, shown } = deco else { continue };
        let r = Rect { x: x + p.px(*left), y: y + p.px(*top), width: p.px(*width), height: p.px(*height) };
        if r.y + r.height < clip.y || r.y > clip.y + clip.height {
            continue;
        }
        let (says, does) = pages.says(&shown.file);
        p.sized(Rect { x: r.x + p.px(SIDE), y: r.y + p.px(OVER), width: p.px(16.), height: p.px(LINE) }, Icon::Browser, 16., c.secondary);
        // What it says goes as far as its button where that is not beside it.
        let from = r.x + p.px(SIDE + SIGN);
        let alone = *room <= SIGN_ALONE;
        let wide = if alone { SIGN_ALONE } else { does.map_or(0., button_width) };
        let at = Rect { x: r.x + r.width - p.px(SIDE + wide), y: r.y, width: p.px(wide), height: r.height };
        let says_wide = if does.is_some() { at.x - p.px(12.) } else { r.x + r.width - p.px(SIDE) } - from;
        p.text(Rect { x: from, y: r.y + r.height - p.px(OVER + SAYS), width: says_wide, height: p.px(SAYS) }, says, Style::Note, Align::Start, c.secondary);
        if let Some(word) = does {
            let sign = match word {
                OPEN => Icon::OpenOut,
                SHOW => Icon::Eye,
                _ => Icon::Refresh,
            };
            let ink = if over == Some(&shown.file) { c.label } else { c.secondary };
            if alone { p.sized(at, sign, 14., ink) } else { button(p, at, sign, word, ink) }
        }
    }
}

/// The pages in item `id`'s words, for the control channel: where each lies,
/// the text being at (`x`, `y`), what it is called and what is said of it.
pub fn describe(laid: &Laid, pages: &Pages, id: &str, (x, y): (i32, i32), scale: f64, out: &mut String) {
    let px = |v: f64| (v * scale).round() as i32;
    for deco in &laid.decos {
        if let Deco::Drawn { shown, .. } = deco {
            in_place::describe(deco, pages.places.spot(id, shown.at), id, (x, y), scale, out);
        }
        let Deco::Page { x: left, y: top, width, height, shown, .. } = deco else { continue };
        let (says, does) = pages.says(&shown.file);
        let _ = writeln!(out, "talk-page {id}/{} {} {} {} {} {} | {says} | {}", shown.file, x + px(*left), y + px(*top), px(*width), px(*height), shown.title, does.unwrap_or("-"));
    }
}

/// What a press at a point of the text of `id` finds of its pages: a card or
/// a title, which open one large, or one that stands there.
pub fn at(laid: &Laid, id: &str, x: f64, y: f64) -> Option<Hit> {
    let within = |left: f64, top: f64, width: f64, height: f64| (left..=left + width).contains(&x) && (top..=top + height).contains(&y);
    laid.decos.iter().find_map(|deco| match deco {
        Deco::Page { x: left, y: top, width, height, shown, .. } if within(*left, *top, *width, *height) => Some(Hit::Page(id.to_owned(), shown.clone())),
        Deco::Drawn { x: left, y: top, width, page, shown, written: None, .. } if within(*left, *top, *width, page - top) => Some(Hit::Page(id.to_owned(), shown.clone())),
        Deco::Drawn { x: left, width, page, high, shown, .. } if within(*left, *page, *width, *high) => Some(Hit::Web(id.to_owned(), shown.clone())),
        _ => None,
    })
}

impl Talk {
    /// Whether a press on the card of a page does anything.
    pub(super) fn page_opens(&self, file: &str) -> bool {
        self.pages.opens(file)
    }

    /// Opens a page that item `item` shows: at once where it stands there,
    /// else once its computer gave it. One that waits to be shown in its
    /// place stands there from then on, as all of its conversation do.
    pub(super) fn open_drawn(&mut self, item: &str, shown: &Shown) {
        if self.pages.waits(&shown.file) {
            self.pages.shown = true;
            return;
        }
        if self.pages.draws()
            && let Some(page) = self.pages.places.whole(shown)
        {
            return self.wants.push(Want::Page(self.terminal, Box::new(page)));
        }
        if self.pages.opens(&shown.file)
            && let Some(asks) = self.pages.press(item, shown)
        {
            self.ask(asks);
        }
    }

    /// What the pointer over the card of a page says: why it is not opened,
    /// whole, where its line has no room for that.
    pub(super) fn tip_of_page(&self, file: &str) -> Option<String> {
        let says = self.pages.says(file).0;
        (!matches!(says, PAGE | OPENS)).then(|| says.to_owned())
    }

    /// Takes in what the program says of a page that was asked for.
    pub(super) fn page_told(&mut self, request: &J, answer: &J) {
        let file = request.str("file").unwrap_or_default();
        let writes = self.pages.item(file).and_then(|id| self.conv.get(id)).is_some_and(|item| !self.told_out(item));
        match self.pages.told(file, answer, writes, Instant::now()) {
            Next::Ask(more) => {
                self.ask(more);
            }
            Next::Later(later) => self.waker.wake_after(later + Duration::from_millis(5)),
            Next::Open(page) => {
                self.pages.places.takes(&page);
                self.wants.push(Want::Page(self.terminal, page));
            }
            Next::Here(page) => self.pages.places.takes(&page),
            Next::Same => self.pages.places.same(file),
            Next::Nothing => {}
        }
    }

    /// Asks again for the pages that were not there yet, where it is time.
    pub(super) fn pages_later(&mut self) {
        for asks in self.pages.due(Instant::now()) {
            self.ask(asks);
        }
    }

    /// Another conversation, or another program that has it: nothing of the
    /// one before is on its way, and what the program knows is known. A page
    /// may be another since it was heard last.
    pub(super) fn pages_anew(&mut self) {
        self.pages.places.again();
        let older = self.conv.ready && !self.conv.hello.flag("visuals");
        self.pages.older = older.then(|| match self.route.name() {
            "local" => "Update Moonship on this computer to see this page.".to_owned(),
            name => format!("Update Moonship on {name} to see this page."),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::markdown::NOTE;
    use super::*;

    fn cases(of: &str) -> Vec<J> {
        let all = J::parse(include_str!("../../../tests/markdown/pages.json")).unwrap();
        all.arr(of).to_vec()
    }

    /// The words of the blocks, and where each is written, pages with them.
    fn words(blocks: &[Block], out: &mut Vec<(String, usize)>) {
        let spans = |spans: &[Span], out: &mut Vec<(String, usize)>| out.extend(spans.iter().map(|span| (span.text.clone(), span.src)));
        for block in blocks {
            match block {
                Block::Paragraph(said) | Block::Heading(_, said) | Block::Formula { written: said, .. } => spans(said, out),
                Block::Quote(blocks) | Block::Callout { blocks, .. } => words(blocks, out),
                Block::Folded { title, blocks, .. } => {
                    spans(title, out);
                    words(blocks, out);
                }
                Block::Notes(notes) => notes.iter().for_each(|note| words(&note.blocks, out)),
                Block::List { items, .. } => items.iter().for_each(|item| words(&item.blocks, out)),
                Block::Table { head, rows, .. } => head.iter().chain(rows.iter().flatten()).for_each(|cell| spans(cell, out)),
                Block::Code { text, lines, .. } => out.extend(text.lines().map(str::to_owned).zip(lines.iter().copied())),
                Block::Page(shown) => out.push((shown.title.clone(), shown.at)),
                Block::Rule | Block::Pictures(_) => {}
            }
        }
    }

    /// What stands around a page is one text: the note under it is that of the
    /// number over it, and a name nobody wrote a note for is as it was typed.
    #[test]
    fn a_number_over_a_page_has_its_note_under_it() {
        let all = blocks("It fell by a third[^1], not by half[^x].\n\n::moonship-visual{file=\"a.html\"}\n\n[^1]: Measured **twice**.", false);
        let [Block::Paragraph(said), Block::Page(_), Block::Notes(notes)] = &all[..] else { panic!("{all:?}") };
        assert_eq!(said.iter().map(|span| (span.text.as_str(), span.style & NOTE != 0)).collect::<Vec<_>>(), [("It fell by a third", false), ("1", true), (", not by half", false), ("[^x]", false), (".", false)]);
        assert_eq!(notes.iter().map(|note| note.name.as_str()).collect::<Vec<_>>(), ["1"]);
    }

    #[test]
    fn an_answer_shows_its_pages_where_their_lines_stand() {
        for case in cases("answers") {
            let (md, name) = (case.str("md").unwrap(), case.str("name").unwrap());
            let all = blocks(md, false);
            let titles: Vec<&str> = all.iter().filter_map(|block| if let Block::Page(shown) = block { Some(shown.title.as_str()) } else { None }).collect();
            let pages: Vec<&str> = case.arr("pages").iter().filter_map(J::as_str).collect();
            assert_eq!(titles, pages, "{name}");
            // Every word, a title too, is found where it is written.
            let mut said = vec![];
            words(&all, &mut said);
            for (word, at) in said {
                let there = [&md[at..], md[at..].trim_start_matches(['`', '\\'])];
                assert!(there.iter().any(|there| there.starts_with(word.trim_end())), "{name}: {word:?} at {at}");
            }
        }
    }

    #[test]
    fn a_line_that_is_being_written_is_not_seen_before_it_is_a_page() {
        for case in cases("coming") {
            let (md, shown) = (case.str("md").unwrap(), case.str("shown").unwrap());
            assert_eq!(format!("{:?}", blocks(md, true)), format!("{:?}", blocks(shown, true)), "{md:?}");
        }
        // It is a page with its last letter, and stays in its place.
        let whole = "Here:\n\n::moonship-visual{file=\"a.html\" title=\"Süre\"}";
        assert!((6..whole.len()).filter(|end| whole.is_char_boundary(*end)).all(|end| !blocks(&whole[..end], true).iter().any(|block| matches!(block, Block::Page(_)))));
        assert!(matches!(&blocks(&format!("{whole}\n"), true)[..], [Block::Paragraph(_), Block::Page(Shown { title, .. })] if title == "Süre"));
    }

    #[test]
    fn only_an_answer_is_told_without_the_lines_of_its_pages() {
        let item = |kind: &str| model::Item::of(J::obj().with("id", "x").with("kind", kind).with("text", "Here:\n\n::moonship-visual{file=\"a.html\"}\n\nSee?"), 1).unwrap();
        assert_eq!(said(&item("text")), "Here:\n\nSee?");
        assert_eq!(said(&item("user")), item("user").str("text"));
    }

    fn whole(html: &str, stamp: &str) -> Next {
        Next::Open(Box::new(Whole { shown: shown(), stamp: stamp.into(), html: html.into(), runs: false, late: false }))
    }

    fn shown() -> Shown {
        Shown { file: "a.html".into(), title: "Latency".into(), at: 7 }
    }

    fn answer(more: J) -> J {
        J::obj().with("ok", true).with("visual", more)
    }

    #[test]
    fn a_page_that_is_not_there_yet_is_asked_for_again_while_its_agent_writes() {
        let gone = answer(J::obj().with("file", "a.html").with("why", "gone"));
        let mut pages = Pages::default();
        let mut now = Instant::now();
        assert_eq!(pages.says("a.html"), (PAGE, Some(OPEN)));
        assert_eq!(pages.press("x1", &shown()), Some(wanted("a.html")));
        assert_eq!((pages.says("a.html"), pages.opens("a.html"), pages.item("a.html")), ((OPENS, Some(OPEN)), false, Some("x1")));
        for later in LATER {
            assert_eq!(pages.told("a.html", &gone, true, now), Next::Later(later));
            assert!(pages.due(now + later - Duration::from_millis(1)).is_empty());
            now += later;
            assert_eq!(pages.due(now), [wanted("a.html")]);
            assert!(pages.due(now).is_empty());
        }
        assert_eq!(pages.told("a.html", &gone, true, now), Next::Nothing);
        assert_eq!(pages.says("a.html"), ("This page is not there any more.", Some(AGAIN)));
        // It may be tried again, and is there now.
        assert!(pages.opens("a.html"));
        pages.press("x1", &shown());
        assert_eq!(pages.told("a.html", &answer(J::obj().with("stamp", "s").with("html", "<p>1")), false, now), whole("<p>1", "s"));
        assert_eq!(pages.says("a.html"), (PAGE, Some(OPEN)));
        // Of an answer that is done nothing comes any more.
        pages.press("x1", &shown());
        assert_eq!(pages.told("a.html", &gone, false, now), Next::Nothing);
        assert!(pages.opens("a.html"));
        // One that came by asking again says so, and is on its card then too.
        pages.press("x1", &shown());
        assert_eq!(pages.told("a.html", &gone, true, now), Next::Later(LATER[0]));
        let Next::Open(page) = pages.told("a.html", &answer(J::obj().with("stamp", "s").with("html", "<p>1")), true, now) else { panic!("no page") };
        assert!(page.late && pages.opens("a.html"));
    }

    #[test]
    fn a_long_page_is_put_together_and_begins_anew_where_it_changed() {
        let (mut pages, now) = (Pages::default(), Instant::now());
        let part = |html: &str, stamp: &str, next: Option<u64>| {
            let told = J::obj().with("stamp", stamp).with("html", html);
            answer(if let Some(next) = next { told.with("next", next) } else { told })
        };
        let on = |stamp: &str, from: u64| Next::Ask(wanted("a.html").with("stamp", stamp).with("from", from));
        pages.press("x1", &shown());
        assert_eq!(pages.told("a.html", &part("<p>o", "s1", Some(4)), false, now), on("s1", 4));
        assert_eq!(pages.told("a.html", &part("ne", "s1", Some(6)), false, now), on("s1", 6));
        assert_eq!(pages.told("a.html", &part("<p>t", "s2", Some(4)), false, now), on("s2", 4));
        assert_eq!(pages.told("a.html", &part("wo", "s2", None), false, now), whole("<p>two", "s2"));
        // What comes of one nobody waits for is nothing.
        assert_eq!(pages.told("a.html", &part("wo", "s2", None), false, now), Next::Nothing);
    }

    #[test]
    fn a_page_that_cannot_be_shown_says_why() {
        let now = Instant::now();
        for (told, says) in [
            (answer(J::obj().with("why", "large")), "This page is too large to show."),
            (answer(J::obj().with("why", "not-text")), "This page cannot be read."),
            (answer(J::obj().with("why", "outside")), "This page cannot be read."),
            (answer(J::obj().with("why", "something new")), "This page is not there any more."),
            (J::obj().with("ok", false).with("error", "The computer is busy."), "The computer is busy."),
            (J::obj().with("ok", true), "This page cannot be read."),
        ] {
            let mut pages = Pages::default();
            pages.press("x1", &shown());
            assert_eq!(pages.told("a.html", &told, true, now), Next::Nothing, "{told:?}");
            assert_eq!(pages.says("a.html"), (says, Some(AGAIN)));
        }
        let mut pages = Pages { older: Some("Update Moonship on workbench to see this page.".into()), ..Pages::default() };
        assert_eq!(pages.says("a.html"), ("Update Moonship on workbench to see this page.", None));
        assert!(!pages.opens("a.html"));
        pages.older = None;
        assert!(pages.opens("a.html"));
    }
}

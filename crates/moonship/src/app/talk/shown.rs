//! The pictures of an answer where it shows them (0.52): one that stands
//! alone in its paragraph, `![words](path)`, is itself there, large, and no
//! more under the answer. Its room is there from the first moment, as the
//! chat's program says how large it is, so that nothing moves as its bytes
//! come; one that is none says so in its place. Those in a line of words or
//! in a table stay links, with their tile under the answer. One on the web
//! is there once somebody loads it (`from_web`). A film or a sound that stands
//! so is there the same way, and plays (`films`).

use super::drawing::Drawn;
use super::feed::{self, Chip, Picture};
use super::films::{self, Film};
use super::from_web::{self, Stands};
use super::markdown::{Block, PICTURE, Span};
use super::model::Item;
use super::text::{self, BODY, Deco, Ink, Laid, Line, Look, Run};
use super::view::{Hit, Talk};
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::Theme,
};
use std::fmt::Write as _;
use std::rc::Rc;

/// How large one is at most, each way, and at least; and the room between
/// two beside or under each other.
const MOST: f64 = 480.;
const LEAST: f64 = 16.;
pub(super) const APART: f64 = 8.;
/// The room of the sign before the words of one that is none, and how high
/// what is said under them is.
pub(super) const SIGN: f64 = 23.;
pub(super) const SAYS: f64 = 18.;

/// A picture as an answer shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    /// What it is called there: its target where it has no words.
    words: String,
    /// Where that is written, and all of it: from its `!` to its last sign.
    at: usize,
    from: usize,
    end: usize,
    is: Is,
}

#[derive(Debug, Clone, PartialEq)]
enum Is {
    /// This picture of the answer, so wide and high in pixels.
    There(Picture),
    /// None, and why.
    Not(&'static str),
    /// On the web, at this address.
    Web(String),
    /// This film or sound of the answer.
    Film(Rc<Film>),
}

/// A picture where it is laid out: what is drawn and pressed there, or what
/// is said there of one that is none.
#[derive(Debug, Clone)]
pub struct Placed {
    pub(super) chip: Chip,
    pub(super) words: String,
    pub(super) not: Option<&'static str>,
    pub(super) web: Option<Web>,
    /// What plays there: `Films` draws it.
    pub(super) film: Option<Rc<Film>>,
}

/// The numbers of the pictures, and of the films and sounds, that stand among
/// the words of an answer.
#[derive(Debug, Default, PartialEq)]
pub struct Stand {
    pub pictures: Vec<usize>,
    pub films: Vec<usize>,
}

/// Of one on the web: its address, and where what a press does stands while
/// it is not here.
#[derive(Debug, Clone)]
pub struct Web {
    pub(super) address: String,
    pub(super) does: Option<(from_web::Does, [f64; 4])>,
}

/// What is said of a picture that is none, by what the chat's program found.
fn why(found: &str) -> &'static str {
    match found {
        "gone" => "There is no picture at this path.",
        "large" => "This picture is too large to show.",
        "late" => "This picture could not be read in time.",
        _ => "This picture cannot be shown here.",
    }
}

/// Whether the file at `path` is the one that `target` in an answer names,
/// for a program that does not say so (before 0.52).
fn leads(target: &str, path: &str) -> bool {
    let target = target.strip_prefix("file://").unwrap_or(target);
    if target.starts_with('/') {
        return target == path;
    }
    let within = target.strip_prefix("~/").unwrap_or(target.trim_start_matches("./"));
    !within.is_empty() && path.strip_suffix(within).is_some_and(|before| before.ends_with('/'))
}

/// What the picture is that `item` shows by `target`; none where nothing is
/// known of it, as of a file that is no picture by its name.
fn known(item: &Item, target: &str) -> Option<Is> {
    if let Some(address) = from_web::address(target) {
        return Some(Is::Web(address));
    }
    if let Some(film) = films::of(item).into_iter().find(|film| film.written.as_deref() == Some(target)) {
        return Some(Is::Film(Rc::new(film)));
    }
    let pictures = item.j.arr("pictures");
    let at = pictures.iter().position(|picture| picture.str("as") == Some(target));
    let at = at.or_else(|| pictures.iter().position(|picture| picture.str("as").is_none() && picture.str("file").is_some_and(|path| leads(target, path))))?;
    let there = feed::pictures(item).into_iter().find(|picture| picture.n == at);
    there.map(Is::There).or_else(|| Some(Is::Not(why(pictures[at].str("why")?))))
}

/// The pictures of a paragraph that has nothing else, all of them known.
fn alone(spans: &[Span], source: &str, item: &Item) -> Option<Vec<Shown>> {
    let mut all: Vec<Shown> = vec![];
    for span in spans {
        if span.style & PICTURE == 0 {
            if span.text.trim().is_empty() {
                continue;
            }
            return None;
        }
        // `![words](target)`, or `<img alt="words" src="target">`.
        let before = source.get(..span.src)?;
        let tag = before.rmatch_indices('<').map(|(at, _)| at).find(|at| before.as_bytes().get(at + 1..at + 4).is_some_and(|name| name.eq_ignore_ascii_case(b"img")));
        let from = before.rfind("![").max(tag)?;
        // Its words may be on several lines of a quote.
        if let Some(last) = all.last_mut().filter(|last| last.from == from) {
            last.words.push_str(&span.text);
            last.end = span.end;
            continue;
        }
        all.push(Shown { words: span.text.clone(), at: span.src, from, end: span.end, is: known(item, span.link.as_deref()?)? });
    }
    (!all.is_empty()).then_some(all)
}

/// Whether the chat's program has told of pictures or films in the answer
/// `item`.
pub fn among(item: &Item) -> bool {
    item.kind == "text" && (item.j.get("pictures").is_some() || item.j.get("media").is_some() || from_web::may_be(item.str("text")))
}

/// Puts the pictures of the answer `item`, whose blocks these are, in the
/// place of the paragraphs that show them, and gives the numbers of all that
/// stand in it now.
pub fn place(blocks: &mut [Block], item: &Item) -> Stand {
    let mut stand = Stand::default();
    if among(item) {
        put_in(blocks, item, &mut stand);
    }
    stand
}

fn put_in(blocks: &mut [Block], item: &Item, stand: &mut Stand) {
    for block in blocks {
        match block {
            Block::Paragraph(spans) => {
                if let Some(all) = alone(spans, item.str("text"), item) {
                    for one in &all {
                        match &one.is {
                            Is::There(picture) => stand.pictures.push(picture.n),
                            Is::Film(film) => stand.films.push(film.n),
                            _ => {}
                        }
                    }
                    *block = Block::Pictures(all);
                }
            }
            Block::Quote(blocks) | Block::Callout { blocks, .. } | Block::Folded { blocks, .. } => put_in(blocks, item, stand),
            Block::List { items, .. } => items.iter_mut().for_each(|one| put_in(&mut one.blocks, item, stand)),
            Block::Notes(notes) => notes.iter_mut().for_each(|note| put_in(&mut note.blocks, item, stand)),
            _ => {}
        }
    }
}

/// The words of pictures beside each other, as a search reads them.
pub fn words(all: &[Shown]) -> String {
    all.iter().map(|one| one.words.as_str()).collect::<Vec<_>>().join(" ")
}

/// How large a picture stands among the words: never larger than it is.
fn size(width: f64, height: f64, room: f64) -> (f64, f64) {
    let by = (MOST.min(room) / width).min(MOST / height).min(1.);
    ((width * by).round().max(LEAST), (height * by).round().max(LEAST))
}

/// Lays out pictures side by side, and on under them where there is no more
/// room; one that is none has lines of its own.
pub fn put(all: &[Shown], (room, x, ink): (f64, f64, Ink), y: &mut f64, laid: &mut Laid) {
    // The line of pictures that is being filled, and how wide it is so far.
    let (mut line, mut wide) = (None::<Line>, 0.);
    let mut first = true;
    let full = |line: &mut Option<Line>, y: &mut f64, laid: &mut Laid| {
        if let Some(line) = line.take() {
            *y += line.height;
            laid.lines.push(line);
        }
    };
    for one in all {
        let stands = if let Is::Web(address) = &one.is { Some((address, from_web::stands(address))) } else { None };
        let mut chip = match (&one.is, &stands) {
            (Is::There(picture), _) => Chip { name: picture.name.clone(), of: Some((picture.id.clone(), picture.n)), width: picture.width, height: picture.height, ..Chip::default() },
            (Is::Film(film), _) => Chip { name: film.name.clone(), ..Chip::default() },
            (_, Some((_, Stands::There { file, width, height }))) => Chip { path: file.clone(), width: *width, height: *height, ..Chip::default() },
            (_, Some((address, not))) => {
                full(&mut line, y, laid);
                *y += if first { 0. } else { APART };
                first = false;
                let top = *y;
                let (x_in, room_in) = from_web::beside(x, room);
                // Its words lead to it in the browser, as a link's do.
                let span = Span { text: one.words.clone(), src: one.at, end: one.at + one.words.len(), link: Some((*address).clone()), ..Span::default() };
                *y += text::paragraph(&[span], Look { ink, ..BODY }, room_in, x_in, top, &mut laid.lines);
                let (at, high) = from_web::under(not, (x_in, room_in), *y, laid);
                *y += high;
                let does = if let Stands::Not { does, .. } = not { does.zip(at) } else { None };
                laid.shown.push(Placed { chip: Chip { x, y: top, width: room, height: *y - top, ..Chip::default() }, words: one.words.clone(), not: Some(""), web: Some(Web { address: (*address).clone(), does }), film: None });
                continue;
            }
            (Is::Not(why), _) => {
                full(&mut line, y, laid);
                *y += if first { 0. } else { APART };
                first = false;
                let top = *y;
                let span = Span { text: one.words.clone(), src: one.at, end: one.at + one.words.len(), ..Span::default() };
                *y += text::paragraph(&[span], Look { ink, ..BODY }, room - SIGN, x + SIGN, top, &mut laid.lines);
                laid.decos.push(Deco::Word { x: x + SIGN, y: *y, width: room - SIGN, height: SAYS, text: (*why).to_owned(), style: Style::Note, ink: Ink::Secondary, align: Align::Start });
                *y += SAYS;
                laid.shown.push(Placed { chip: Chip { x, y: top, width: room, height: *y - top, ..Chip::default() }, words: one.words.clone(), not: Some(why), web: None, film: None });
                continue;
            }
            (Is::Web(_), None) => continue,
        };
        let film = if let Is::Film(film) = &one.is { Some(film.clone()) } else { None };
        let (width, height) = film.as_ref().map_or_else(|| size(chip.width, chip.height, room), |film| film.size(room));
        if line.is_some() && wide + APART + width > room {
            full(&mut line, y, laid);
        }
        let beside = line.is_some();
        let into = line.get_or_insert_with(|| {
            *y += if first { 0. } else { APART };
            Line { x, y: *y, goes_on: (!first).then_some(1), ..Line::default() }
        });
        first = false;
        let blank = |x: f64| Run { x, width: APART, text: " ".into(), style: Style::Body, ink, code: false, strike: false, looks: 0, link: None, src: one.from, drawn: None };
        if beside {
            into.runs.push(blank(wide));
            wide += APART;
        } else {
            wide = 0.;
        }
        into.height = into.height.max(height);
        let drawn = Some(Rc::new(Drawn::room(width, height, one.end)));
        into.runs.push(Run { width, text: one.words.clone(), src: one.from, drawn, ..blank(wide) });
        chip = Chip { picture: true, x: x + wide, y: into.y, width, height, thumb: true, ..chip };
        laid.shown.push(Placed { chip, words: one.words.clone(), not: None, web: stands.map(|(address, _)| Web { address: address.clone(), does: None }), film });
        wide += width;
    }
    full(&mut line, y, laid);
}

/// How much higher an answer is than its words alone.
pub fn higher(laid: &Laid) -> f64 {
    let mut lines: Vec<(f64, f64)> = laid.shown.iter().filter(|one| one.not.is_none()).map(|one| (one.chip.y, one.chip.height)).collect();
    lines.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.total_cmp(&a.1)));
    lines.dedup_by(|a, b| a.0 == b.0);
    lines.iter().map(|(_, height)| (height - BODY.line).max(0.)).sum()
}

/// Draws the pictures of a text that is laid out with its top left at (`x`,
/// `y`), those in sight: `want` gives one so large, or says whether it never
/// comes.
pub fn paint(laid: &Laid, p: &mut Paint<'_, '_>, t: &Theme, (x, y): (i32, i32), clip: Rect, want: &mut dyn FnMut(&Chip, i32, i32) -> Result<u64, bool>) {
    let c = &t.chrome;
    for Placed { chip, not, .. } in laid.shown.iter().filter(|one| one.film.is_none()) {
        let r = Rect { x: x + p.px(chip.x), y: y + p.px(chip.y), width: p.px(chip.width), height: p.px(chip.height) };
        if r.y + r.height < clip.y || r.y > clip.y + clip.height {
            continue;
        }
        if not.is_some() {
            p.sized(Rect { width: p.px(15.), height: p.px(BODY.line), ..r }, Icon::Picture, 15., c.tertiary);
            continue;
        }
        match want(chip, r.width, r.height) {
            Ok(key) => {
                feed::edge(p, r, c.label);
                p.marks.push(Mark::Picture { key, x: r.x, y: r.y, width: r.width as u16, height: r.height as u16 });
            }
            Err(never) => {
                p.fill(r, feed::THUMB_RADIUS, tint(c.label, 0x0f));
                if never {
                    gone(p, t, r);
                }
            }
        }
    }
}

/// What is said of a picture whose bytes are nowhere any more, in its room.
const GONE: &str = crate::chat::pictures::GONE;

fn gone(p: &mut Paint<'_, '_>, t: &Theme, r: Rect) {
    let c = &t.chrome;
    // Its sign alone where there is no room for the words.
    if r.height < p.px(56.) || r.width < p.px(text::wide(Style::Note, GONE) + 16.) {
        return p.sized(r, Icon::Picture, 18., c.tertiary);
    }
    let middle = r.y + r.height / 2;
    p.sized(Rect { y: middle - p.px(22.), height: p.px(20.), ..r }, Icon::Picture, 18., c.tertiary);
    p.text(Rect { y: middle + p.px(2.), height: p.px(18.), ..r }, GONE, Style::Note, Align::Center, c.secondary);
}

/// The picture that a point of a text that is laid out is on.
pub fn at(laid: &Laid, x: f64, y: f64) -> Option<Hit> {
    let on = |chip: &Chip| (chip.x..=chip.x + chip.width).contains(&x) && (chip.y..=chip.y + chip.height).contains(&y);
    let one = laid.shown.iter().find(|one| on(&one.chip))?;
    if let Some(film) = &one.film {
        return films::at(film, (one.chip.width, one.chip.height), (x - one.chip.x, y - one.chip.y));
    }
    let Some(Web { address, does }) = &one.web else {
        let (id, n) = one.chip.of.clone()?;
        return Some(Hit::Picture(id, n));
    };
    // One that is here leads to its address, as its words did.
    match does {
        _ if one.not.is_none() => Some(Hit::Link(address.clone())),
        Some((does, [left, top, wide, high])) if (*left..=left + wide).contains(&x) && (*top..=top + high).contains(&y) => Some(match does {
            from_web::Does::Browser => Hit::Link(address.clone()),
            _ => Hit::Load(address.clone()),
        }),
        _ => None,
    }
}

/// The pictures in item `id`'s words, for the control channel: where each
/// lies, the text being at (`x`, `y`), what it is called and what is said of
/// one that is none.
pub fn describe(laid: &Laid, id: &str, (x, y): (i32, i32), scale: f64, out: &mut String) {
    let px = |v: f64| (v * scale).round() as i32;
    for Placed { chip, words, not, web, .. } in laid.shown.iter().filter(|one| one.film.is_none()) {
        let place = format!("{} {} {} {}", x + px(chip.x), y + px(chip.y), px(chip.width), px(chip.height));
        if let Some(Web { address, does }) = web {
            let does = does.map_or_else(|| if not.is_none() { "there".to_owned() } else { "comes".to_owned() }, |(does, [left, top, wide, high])| format!("{} {} {}", x + px(left + wide / 2.), y + px(top + high / 2.), does.title()));
            let _ = writeln!(out, "talk-picture-web {id} {place} {words} | {address} | {does}");
            continue;
        }
        let _ = match (&chip.of, not) {
            (Some((id, n)), _) => writeln!(out, "talk-picture {id}/{n} {place} {} in its place: {words}", chip.name),
            (None, why) => writeln!(out, "talk-picture-not {id} {place} {words} | {}", why.unwrap_or_default()),
        };
    }
}

impl Talk {
    /// What a rest on a picture says: what the answer that shows it calls it,
    /// else its file's name.
    pub(super) fn tip_of_picture(&self, id: &str, n: usize) -> Option<String> {
        let (_, built) = self.built.as_ref()?;
        let here = built.rows.iter().filter(|row| row.id == id).filter_map(super::view::laid_of).flat_map(|laid| &laid.shown);
        let words = here.filter(|one| one.chip.of.as_ref().is_some_and(|(_, of)| *of == n)).map(|one| one.words.trim()).find(|words| !words.is_empty());
        let named = || feed::pictures(self.conv.get(id)?).into_iter().find(|picture| picture.n == n).map(|picture| picture.name);
        words.map(str::to_owned).or_else(named)
    }
}

#[cfg(test)]
pub(super) mod tests;

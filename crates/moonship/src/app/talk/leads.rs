//! Where the links of an answer lead: `#cache-keys` to the heading of that
//! name in the same answer, the name of a note to the note, and that back to
//! the words it stands in. A press goes there, and a rest of the pointer
//! says it before: the heading, what the note says, or the address of a link
//! whose words are other ones.

use super::feed::Row;
use super::find;
use super::footnotes::{self, Note};
use super::markdown::{self, Block, NOTE, Span};
use super::parts::{Does, Press};
use super::text::{Deco, Laid};
use super::view::{Frame, Talk, laid_of, text_left, text_top};
use crate::app::sidebar::Rect;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

/// A part of an answer that a link in it leads to: where that was written,
/// the parts it is folded in, and what a rest on the link says.
#[derive(Debug, PartialEq)]
struct Spot {
    at: Range<usize>,
    folds: Vec<usize>,
    says: String,
}

/// What of a text can be led to, or leads.
enum Piece<'a> {
    Heading(&'a [Span]),
    Words(&'a [Span]),
    Note(&'a Note),
}

/// The pieces of `blocks` from the top, each with what it is folded in.
fn pieces<'a>(blocks: &'a [Block], folds: &[usize], out: &mut Vec<(Piece<'a>, Vec<usize>)>) {
    for block in blocks {
        let mut words = |spans: &'a [Span]| out.push((Piece::Words(spans), folds.to_vec()));
        match block {
            Block::Heading(_, spans) => out.push((Piece::Heading(spans), folds.to_vec())),
            Block::Paragraph(spans) => words(spans),
            Block::Table { head, rows, .. } => head.iter().chain(rows.iter().flatten()).for_each(|cell| words(cell)),
            Block::Quote(inner) | Block::Callout { blocks: inner, .. } => pieces(inner, folds, out),
            Block::Folded { at, title, blocks, .. } => {
                words(title);
                pieces(blocks, &[folds, &[*at]].concat(), out);
            }
            Block::List { items, .. } => items.iter().for_each(|item| pieces(&item.blocks, folds, out)),
            Block::Notes(notes) => {
                for note in notes {
                    out.push((Piece::Note(note), folds.to_vec()));
                    pieces(&note.blocks, folds, out);
                }
            }
            Block::Code { .. } | Block::Formula { .. } | Block::Rule | Block::Page(_) | Block::Pictures(_) => {}
        }
    }
}

fn said(spans: &[Span]) -> String {
    spans.iter().map(|span| span.text.as_str()).collect()
}

/// A heading's name in a link, as GitHub makes it: small letters, blanks as
/// dashes, no other signs. An accent of its own is left out on both sides.
fn named(heading: &str) -> String {
    let letters = heading.trim().to_lowercase();
    letters.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_')).map(|c| if c == ' ' { '-' } else { c }).collect()
}

/// A link as it is written, `%C3%B6` read as the letter it is.
fn decoded(link: &str) -> String {
    let (bytes, mut out, mut at) = (link.as_bytes(), Vec::with_capacity(link.len()), 0);
    while let Some(&byte) = bytes.get(at) {
        let hex = bytes.get(at + 1..at + 3).filter(|hex| byte == b'%' && hex.iter().all(u8::is_ascii_hexdigit));
        let read = hex.and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        out.push(read.unwrap_or(byte));
        at += if read.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).unwrap_or_else(|_| link.to_owned())
}

/// Where a press leads in an answer of `blocks`: of two headings of one name
/// the second is `name-1`.
fn spot(blocks: &[Block], press: &Press) -> Option<Spot> {
    let mut all = vec![];
    pieces(blocks, &[], &mut all);
    if press.does == Does::Back {
        let name = press.words.to_lowercase();
        return all.into_iter().find_map(|(piece, folds)| {
            let (Piece::Words(spans) | Piece::Heading(spans)) = piece else { return None };
            let span = spans.iter().find(|span| span.style & NOTE != 0 && span.text.to_lowercase() == name)?;
            Some(Spot { at: span.src..span.end, folds, says: "Go to where it is mentioned".to_owned() })
        });
    }
    if let Some(name) = press.words.strip_prefix(footnotes::TO) {
        let name = name.to_lowercase();
        return all.into_iter().find_map(|(piece, folds)| match piece {
            Piece::Note(note) if note.name.to_lowercase() == name => {
                let mut says = String::new();
                find::shown(&note.blocks, &mut says);
                Some(Spot { at: note.at..note.end, folds, says: short(says.trim()) })
            }
            _ => None,
        });
    }
    let link = decoded(press.words.strip_prefix('#')?);
    let link = named(link.strip_prefix("user-content-").unwrap_or(&link));
    let (mut taken, mut next) = (HashSet::new(), HashMap::<String, usize>::new());
    all.into_iter().find_map(|(piece, folds)| {
        let Piece::Heading(spans) = piece else { return None };
        let heading = said(spans);
        let name = named(&heading);
        let count = next.entry(name.clone()).or_default();
        let mut own = name.clone();
        while taken.contains(&own) {
            *count += 1;
            own = format!("{name}-{count}");
        }
        taken.insert(own.clone());
        let at = spans.first()?.src..spans.last()?.end;
        (own == link).then(|| Spot { at, folds, says: format!("Go to “{}”", short(&heading)) })
    })
}

/// The most of what is said at the pointer, in letters.
const MOST: usize = 300;

fn short(text: &str) -> String {
    match text.char_indices().nth(MOST) {
        Some((at, _)) => format!("{}…", text[..at].trim_end()),
        None => text.to_owned(),
    }
}

/// An address as it is said at the pointer: what has no sign of its own, or
/// turns the letters around it, stands there by its number.
fn address(link: &str) -> String {
    let hidden = |c: char| c.is_control() || matches!(c, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}');
    let mut out = String::new();
    for c in link.chars() {
        if hidden(c) {
            c.encode_utf8(&mut [0; 4]).bytes().for_each(|byte| out.push_str(&format!("%{byte:02X}")));
        } else {
            out.push(c);
        }
    }
    short(&out)
}

/// Whether words of `laid` that lead to `link` are other ones than that.
fn other_words(laid: &Laid, link: &str) -> bool {
    let bare = |s: &str| s.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("mailto:").trim_end_matches('/').to_owned();
    let mut words = String::new();
    let mut found = false;
    let mut over = |words: &mut String| found |= !words.is_empty() && bare(&std::mem::take(words)) != bare(link);
    for run in laid.lines.iter().flat_map(|line| &line.runs) {
        if run.link.as_deref() == Some(link) {
            words.push_str(&run.text);
        } else {
            over(&mut words);
        }
    }
    over(&mut words);
    found
}

/// Where what was written at `at` is in `laid`, in points: left, top, width
/// and height.
fn place(laid: &Laid, at: &Range<usize>) -> Option<[f64; 4]> {
    let runs = laid.lines.iter().flat_map(|line| line.runs.iter().filter(|run| at.contains(&run.src)).map(move |run| [line.x + run.x, line.y, line.x + run.x + run.width, line.y + line.height]));
    let names = laid.decos.iter().filter_map(|deco| match deco {
        Deco::Part { x, y, width, height, press } if press.does == Does::Back && at.contains(&press.at) => Some([*x, *y, x + width, y + height]),
        _ => None,
    });
    let [left, top, right, foot] = runs.chain(names).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])?;
    Some([left, top, right - left, foot - top])
}

/// Where a press leads that was made: the answer, and what was written there.
#[derive(Debug, Clone, PartialEq)]
pub struct Leads {
    pub id: String,
    pub at: Range<usize>,
    /// It goes to the top of the view, also where it is in sight.
    top: bool,
}

impl Talk {
    /// Goes where a press on a link of answer `id` leads: what it is folded
    /// in opens.
    pub(super) fn go_to_part(&mut self, id: &str, press: &Press) {
        let Some(item) = self.conv.get(id) else { return };
        let Some(spot) = spot(&markdown::parse(item.str("text"), item.open()), press) else { return };
        if !spot.folds.is_empty() {
            let folds = &mut self.opened.parts_mut(item).folds;
            folds.extend(spot.folds.into_iter().map(|at| (at, true)));
            self.opened.rev += 1;
        }
        self.leads = Some(Leads { id: id.to_owned(), at: spot.at, top: press.does == Does::Go && !press.words.starts_with(footnotes::TO) });
    }

    /// Shows what a press led to, once it is laid out.
    pub(super) fn lead(&mut self, frame: &Frame) {
        let Some(leads) = self.leads.take() else { return };
        let shows = |row: &Row| row.id == leads.id && laid_of(row).is_some();
        let Some(k) = self.rows(frame.width()).rows.iter().position(shows) else { return };
        self.materialize(k);
        let row = self.built.as_ref().and_then(|(_, built)| built.rows.get(k));
        let Some((top, height)) = row.and_then(|row| place(laid_of(row)?, &leads.at).map(|[_, y, _, height]| (row.y + text_top(row) + y, height))) else { return };
        let over = self.under_card(frame);
        if leads.top || top < self.top + over || top + height > self.top + frame.height() {
            self.show_at(top - over);
        }
        self.land(leads.id);
        self.landed_at = Some(leads.at);
    }

    /// Where in `row` a jump led to, where that is a part of its text.
    pub(super) fn landed_in(&self, row: &Row, p: &crate::app::card::Paint<'_, '_>, (x, y): (i32, i32)) -> Option<Rect> {
        let [left, top, width, height] = place(laid_of(row)?, self.landed_at.as_ref()?)?;
        Some(Rect { x: x + p.px(text_left(row) + left), y: y + p.px(text_top(row) + top), width: p.px(width), height: p.px(height) })
    }

    /// What a rest on a part of answer `id` says.
    pub(super) fn tip_of_part(&self, id: &str, press: &Press) -> Option<String> {
        if !matches!(press.does, Does::Go | Does::Back) {
            return press.does.tip().map(str::to_owned);
        }
        let item = self.conv.get(id)?;
        let spot = spot(&markdown::parse(item.str("text"), item.open()), press);
        Some(spot.map_or_else(|| format!("This answer has no part “{}”", short(press.words.trim_start_matches(['#', '^']))), |spot| spot.says))
    }

    /// The address a link leads to, where its words are other ones.
    pub(super) fn tip_of_address(&self, link: &str) -> Option<String> {
        let rows = &self.built.as_ref()?.1.rows;
        let first = rows.partition_point(|row| row.y + row.height < self.top);
        let near = rows[first..].iter().take(100).filter_map(laid_of);
        near.into_iter().any(|laid| other_words(laid, link)).then(|| address(link))
    }
}

#[cfg(test)]
mod tests {
    use super::super::drawing;
    use super::super::text::Ink;
    use super::*;

    const TEXT: &str = "# Cache Keys\n\nSee [below](#why-not), [there](#cache-keys-1) and what is said[^1] of `x`.\n\n<details>\n<summary>More</summary>\n\n## Why not?\n\nIt[^Long] is **old**.\n\n</details>\n\n## Cache keys\n\n### Önbellek (yeni)\n\n[^1]: It is [here](https://example.com/a).\n\n    And there.\n[^long]: Long.";

    fn go(link: &str) -> Option<Spot> {
        spot(&markdown::parse(TEXT, false), &Press::new(Does::Go, 0, link))
    }

    #[test]
    fn a_link_leads_to_the_heading_or_the_note_it_names_also_where_that_is_folded() {
        let written = |spot: &Spot| TEXT[spot.at.clone()].to_owned();
        let first = go("#cache-keys").unwrap();
        assert_eq!((written(&first), first.says.as_str(), first.folds.len()), ("Cache Keys".into(), "Go to “Cache Keys”", 0));
        // The second of two of one name, as GitHub calls it.
        let second = go("#cache-keys-1").unwrap();
        assert!(written(&second) == "Cache keys" && second.at.start > first.at.start);
        let folded = go("#why-not").unwrap();
        assert_eq!((written(&folded), folded.folds), ("Why not?".into(), vec![TEXT.find("<details>").unwrap()]));
        // Other letters, also as an address spells them, and as GitHub's own
        // pages do.
        for link in ["#önbellek-yeni", "#%C3%B6nbellek-yeni", "#user-content-%C3%96nbellek-yeni"] {
            assert_eq!(written(&go(link).unwrap()), "Önbellek (yeni)", "{link}");
        }
        assert_eq!([go("#nowhere"), go("#^2"), go("#%")], [None, None, None]);
        let note = go("#^1").unwrap();
        assert_eq!(note.says, "It is here.\nAnd there.");
        assert!(written(&note).starts_with("1]: It is") && written(&note).ends_with("And there."), "{}", written(&note));
        // From a note to where it is mentioned, whatever the size of the
        // letters, and there in what is folded.
        let back = |name: &str| spot(&markdown::parse(TEXT, false), &Press::new(Does::Back, 0, name)).unwrap();
        assert_eq!((back("1").at.start, back("1").folds.len()), (TEXT.find("1]").unwrap(), 0));
        assert_eq!((written(&back("long")), back("long").folds.len()), ("Long".into(), 1));
    }

    #[test]
    fn a_rest_says_the_address_of_a_link_whose_words_are_other_ones() {
        let other = |text: &str, room: f64, link: &str| other_words(&drawing::markdown(text, false, room, Ink::Label, &Default::default()), link);
        let link = "https://example.com/a/long/way/to/what/is/meant";
        // Also where it goes on in the next line.
        assert!(!other(&format!("See {link} for it."), 600., link) && !other(&format!("See {link} for it."), 90., link));
        assert!(!other("See [example.com/a](https://example.com/a/).", 600., "https://example.com/a/"));
        assert!(other("See [the page](https://example.com/a).", 600., "https://example.com/a"));
        assert!(other("See [github.com/orbit](https://example.com/a).", 600., "https://example.com/a"));
        // Not what is said of another link beside it.
        assert!(!other("[One](https://example.com/b) https://example.com/a", 600., "https://example.com/a"));
        assert_eq!(address("https://example.com/\u{202e}cod.exe\n"), "https://example.com/%E2%80%AEcod.exe%0A");
        assert_eq!(address(&"a".repeat(400)).chars().count(), MOST + 1);
    }
}

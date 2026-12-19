//! What stands over a chat's field: the messages that wait, each a card
//! with Send Now, Edit and Remove that can be dragged to another place,
//! the line that says why they are held with Resume; and in the field's
//! card, the quotes that go with the next message.

use super::chips::Quote;
use super::composer::{Composer, Press, Shown};
use super::text;
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::Theme,
};

/// A waiting message's card, the room between cards, the line over them
/// and the one under them that says how many more wait, in points.
pub const CARD: f64 = 38.;
const GAP: f64 = 6.;
pub const HEADER: f64 = 28.;
const MORE: f64 = 24.;
/// A quote's chip, and the widest it is.
const QUOTE: f64 = 44.;
const QUOTE_WIDEST: f64 = 340.;

/// So many cards show unless all are asked for.
pub const FEW: usize = 3;

/// How high the cards are, `most` of `queued` shown, in points: and the
/// line under them that shows the rest, or fewer again.
pub fn height(queued: usize, most: usize, open: bool) -> f64 {
    queued.min(most) as f64 * (CARD + GAP) + if queued > most || open && queued > FEW { MORE } else { 0. }
}

/// Whether the line over the cards is there: while they are held, or
/// while several could go into the turn that runs at once.
pub fn header(queued: usize, held: bool, shown: &super::composer::QueueShown) -> bool {
    queued > 0 && (held || queued >= 2 && shown.working && shown.now && shown.moves)
}

/// Where the queue was laid out: what can be pressed, its top, where its
/// cards begin and how far apart they are, in pixels.
pub struct Laid {
    pub hits: Vec<(Press, Rect)>,
    pub top: i32,
    pub cards_top: i32,
    pub row: i32,
}

/// One card: a waiting message by its id, or the place of the one being
/// changed in the field.
struct Card<'a> {
    id: Option<&'a str>,
    words: &'a str,
    files: (usize, usize),
}

/// Draws the queue from `bottom` up, the next to go at its top.
pub fn paint(p: &mut Paint<'_, '_>, t: &Theme, composer: &Composer, column: Rect, bottom: i32, shown: &Shown<'_>, hover: Option<&Press>) -> Laid {
    let scale = p.scale;
    let px = |v: f64| (v * scale).round() as i32;
    let c = &t.chrome;
    let q = &composer.queue;
    let mut cards: Vec<Card<'_>> = shown.queued.iter().enumerate().map(|(n, (id, words))| Card { id: Some(id.as_str()), words: words.as_str(), files: q.files.get(n).copied().unwrap_or_default() }).collect();
    if let Some(editing) = composer.editing.as_ref().filter(|e| e.id.is_none()) {
        let at = editing.place.min(cards.len());
        cards.insert(at, Card { id: None, words: "", files: (0, 0) });
    }
    let most = shown.queue_most;
    let showing = cards.len().min(most);
    let held = shown.held.is_some();
    let header = composer.queue_header.get() && header(shown.queued.len(), held, q);
    let total = height(cards.len(), most, composer.queue_open) + if header { HEADER } else { 0. };
    let top = bottom - px(total);
    let mut hits = vec![];
    let mut y = top;
    if header {
        let r = Rect { x: column.x, y, width: column.width, height: px(HEADER - 4.) };
        let mut right = r.x + r.width - px(12.);
        // The window's buttons: the one the line is for in the label's ink.
        let mut button = |p: &mut Paint<'_, '_>, words: &str, press: Press, main: bool| {
            use crate::app::look::{Kind, State};
            let w = crate::app::look::button_wide(words, false, scale);
            let high = px(26.).min(r.height);
            let b = Rect { x: right - w, y: r.y + (r.height - high) / 2, width: w, height: high };
            crate::app::look::button(p, b, words, None, if main { Kind::Primary } else { Kind::Plain }, State::hover(hover == Some(&press)), t);
            hits.push((press, b));
            right = b.x - px(8.);
        };
        if held {
            button(p, "Resume", Press::Go, true);
            button(p, "Clear All", Press::ClearAll, false);
        }
        if shown.queued.len() >= 2 && q.working && q.now && q.moves {
            // A quiet button (0.30): Send stays the loudest control.
            button(p, "Send All Now", Press::SendAll, false);
        }
        let why = match &shown.held {
            Some(why) => why.clone(),
            None => format!("{} waiting", shown.queued.len()),
        };
        p.text(Rect { x: r.x + px(12.), width: right - r.x - px(16.), ..r }, &why, Style::Message, Align::Start, if held { c.status[2] } else { c.secondary });
        y += px(HEADER);
    }
    let cards_top = y;
    let row = px(CARD + GAP);
    // Where a dragged card would land, by the pointer.
    let drag = composer.drag.as_ref().filter(|d| d.moved);
    let landing = drag.map(|d| landing(d.y, cards_top, row, shown.queued.len()));
    for card in cards.iter().take(showing) {
        let r = Rect { x: column.x, y, width: column.width, height: px(CARD) };
        y += row;
        let Some(id) = card.id else {
            // The place the one being changed goes back to.
            p.fill(r, 11., tint(t.accent(), 0x16));
            p.text(Rect { x: r.x + px(12.), width: r.width - px(24.), ..r }, "Being changed in the field. Return puts it back here, Esc as it was.", Style::Message, Align::Start, c.secondary);
            continue;
        };
        let dragged = drag.is_some_and(|d| d.id == id);
        let r = match drag.filter(|_| dragged) {
            Some(d) => {
                let shift = (d.y - d.from).round() as i32;
                let r = Rect { y: r.y + shift, ..r };
                p.marks.push(Mark::Shadow { x: r.x, y: r.y + px(3.), width: r.width as u16, height: r.height as u16, radius: px(11.) as u16, soft: px(12.) as u16, color: [0, 0, 0, 0x30] });
                p.fill(r, 11., tint(super::view::composer_face(t), 0xff));
                r
            }
            None => r,
        };
        let lit = hover.is_some_and(|h| matches!(h, Press::Queued(i) | Press::SendNow(i) | Press::Edit(i) | Press::Unqueue(i) if i == id));
        p.fill(r, 11., tint(c.label, if lit || dragged { 0x1a } else { 0x0d }));
        // Its buttons, from the right: Remove, Edit, Send Now.
        let mut right = r.x + r.width - px(8.);
        let mut icon = |p: &mut Paint<'_, '_>, glyph: Icon, press: Press| {
            let b = Rect { x: right - px(26.), y: r.y + (r.height - px(26.)) / 2, width: px(26.), height: px(26.) };
            let on = hover == Some(&press);
            if on {
                p.fill(b, crate::app::theme::scale::CONTROL, t.over());
            }
            p.sized(b, glyph, 13., if on { c.label } else { c.secondary });
            hits.push((press, b));
            right = b.x - px(2.);
        };
        icon(p, Icon::Close, Press::Unqueue(id.to_owned()));
        icon(p, Icon::Pencil, Press::Edit(id.to_owned()));
        // Into the turn that runs, or past a held queue.
        if q.moves && (q.working && q.now || held) {
            let words = "Send Now";
            let w = crate::app::look::button_wide(words, false, scale);
            let b = Rect { x: right - w, y: r.y + (r.height - px(24.)) / 2, width: w, height: px(24.) };
            let on = hover == Some(&Press::SendNow(id.to_owned()));
            crate::app::look::button(p, b, words, None, crate::app::look::Kind::Plain, crate::app::look::State::hover(on), t);
            hits.push((Press::SendNow(id.to_owned()), b));
            right = b.x - px(6.);
        }
        let mut x = r.x + px(12.);
        // What goes with it besides words.
        let (files, pictures) = card.files;
        let mut marks = vec![];
        // Quotes say where they are from, not their words: those come
        // after them.
        let (said, quotes) = unquoted(card.words);
        if quotes > 0 {
            marks.push((Icon::Reply, quotes));
        }
        if pictures > 0 {
            marks.push((Icon::Picture, pictures));
        }
        if files > pictures {
            marks.push((Icon::File, files - pictures));
        }
        let marks_w: i32 = marks.iter().map(|(_, n)| px(14. + 3. + text::wide(Style::Note, &n.to_string()) + 8.)).sum();
        let first = said.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
        let more = said.trim().lines().count() > 1;
        let shown_words = match () {
            () if !first.is_empty() && more => format!("{first} …"),
            () if !first.is_empty() => first.to_owned(),
            () if quotes > 0 => "A quote alone".to_owned(),
            () => "Files alone".to_owned(),
        };
        let words_w = (right - x - px(8.) - marks_w).max(px(20.));
        let wide = px(text::wide(Style::Quiet, &shown_words)).min(words_w);
        p.text(Rect { x, width: wide + 1, ..r }, &shown_words, Style::Quiet, Align::Start, if first.is_empty() { c.secondary } else { c.label });
        x += wide + px(8.);
        for (glyph, count) in marks {
            p.sized(Rect { x, width: px(14.), ..r }, glyph, 13., c.tertiary);
            x += px(14. + 3.);
            let n = count.to_string();
            p.text(Rect { x, width: px(text::wide(Style::Note, &n)) + 2, ..r }, &n, Style::Note, Align::Start, c.tertiary);
            x += px(text::wide(Style::Note, &n) + 8.);
        }
        hits.push((Press::Queued(id.to_owned()), r));
    }
    if let Some(at) = landing {
        // Where it lands: a line between cards.
        let line_y = cards_top + at as i32 * row - px(GAP / 2. + 1.);
        p.fill(Rect { x: column.x + px(8.), y: line_y, width: column.width - px(16.), height: px(2.) }, 1., tint(t.accent(), 0xff));
    }
    // The rest, a press away; or fewer again.
    let open = composer.queue_open && cards.len() > FEW;
    if cards.len() > most || open {
        let more = match (most, cards.len().saturating_sub(most)) {
            (_, 0) => String::new(),
            (0, 1) => "A message waits".to_owned(),
            (0, n) => format!("{n} messages wait"),
            (_, 1) => "1 more waits".to_owned(),
            (_, n) => format!("{n} more wait"),
        };
        let line = Rect { x: column.x + px(12.), y, width: column.width - px(24.), height: px(MORE - 4.) };
        let mut x = line.x;
        if !more.is_empty() {
            let w = px(text::wide(Style::Message, &more));
            p.text(Rect { width: w + 2, ..line }, &more, Style::Message, Align::Start, c.tertiary);
            x += w + px(10.);
        }
        // Where the room is short, all of them cannot show: none to press.
        let words = if composer.queue_open { "Show Fewer" } else { "Show All" };
        if composer.queue_open || most >= FEW {
            let w = px(text::wide(Style::Section, words));
            let b = Rect { x: x - px(6.), y: line.y, width: w + px(12.), height: line.height };
            let lit = hover == Some(&Press::MoreQueued);
            if lit {
                p.fill(b, 6., tint(c.label, 0x10));
            }
            p.text(Rect { x, width: w + 2, ..line }, words, Style::Section, Align::Start, if lit { c.label } else { c.secondary });
            hits.push((Press::MoreQueued, b));
        }
    }
    Laid { hits, top, cards_top, row }
}

/// Where a card dragged to `y` lands among `count`, from 0.
pub fn landing(y: f64, cards_top: i32, row: i32, count: usize) -> usize {
    if row <= 0 {
        return 0;
    }
    let at = ((y - f64::from(cards_top)) / f64::from(row) + 0.5).floor();
    (at.max(0.) as usize).min(count.saturating_sub(1))
}

/// How wide a quote's chip is, in points: as its source and first line
/// need, at most 340.
fn quote_width(quote: &Quote) -> f64 {
    let lines = super::chips::pasted_lines(quote.lines());
    (14. + Style::Entry.wide(&quote.from).max(Style::Note.wide(&quote.first()) + 8. + Style::Note.wide(&lines)) + 30.).clamp(120., QUOTE_WIDEST)
}

/// Which quotes share each row in `room` points.
fn quote_rows(quotes: &[Quote], room: f64) -> Vec<std::ops::Range<usize>> {
    let mut rows = vec![];
    let (mut start, mut used) = (0, 0.);
    for (n, quote) in quotes.iter().enumerate() {
        let w = quote_width(quote).min(room);
        if n > start && used + 7. + w > room {
            rows.push(start..n);
            (start, used) = (n, 0.);
        }
        used += if n > start { 7. } else { 0. } + w;
    }
    if start < quotes.len() {
        rows.push(start..quotes.len());
    }
    rows
}

/// How high the quotes over a field are, in points; none take nothing.
pub fn quotes_height(quotes: &[Quote]) -> f64 {
    // Laid out for the column's least; a wider one has fewer rows, which
    // the field takes.
    let rows = quote_rows(quotes, super::view::COLUMN - 24.).len() as f64;
    if rows == 0. { 0. } else { rows * QUOTE + (rows - 1.) * 8. }
}

/// Draws the quotes from `x` and `y` in `width` pixels: what can be
/// pressed, and how high they are, in pixels.
pub fn paint_quotes(p: &mut Paint<'_, '_>, t: &Theme, quotes: &[Quote], x: i32, y: i32, width: i32, hover: Option<&Press>) -> (Vec<(Press, Rect)>, i32) {
    let scale = p.scale;
    let px = |v: f64| (v * scale).round() as i32;
    let c = &t.chrome;
    let mut hits = vec![];
    let rows = quote_rows(quotes, super::view::COLUMN - 24.);
    let mut top = y;
    for range in &rows {
        let mut at = x;
        for n in range.clone() {
            let Some(quote) = quotes.get(n) else { continue };
            let w = px(quote_width(quote)).min(x + width - at);
            let r = Rect { x: at, y: top, width: w, height: px(QUOTE) };
            let lit = hover == Some(&Press::Quoted(n));
            p.fill(r, 11., tint(c.label, if lit { 0x1c } else { 0x14 }));
            // A quote's bar, as a quoted block has.
            p.fill(Rect { x: r.x + px(8.), y: r.y + px(9.), width: px(3.), height: r.height - px(18.) }, 1.5, tint(t.accent(), 0xff));
            let words = Rect { x: r.x + px(18.), y: r.y + px(7.), width: r.width - px(18. + 22.), height: px(18.) };
            p.text(words, &quote.from, Style::Entry, Align::Start, c.label);
            let lines = super::chips::pasted_lines(quote.lines());
            let lw = px(text::wide(Style::Note, &lines));
            let line = Rect { y: words.y + px(18.), height: px(14.), ..words };
            p.text(Rect { width: line.width - lw - px(8.), ..line }, &quote.first(), if quote.code.is_some() { Style::Mono } else { Style::Note }, Align::Start, c.tertiary);
            p.text(Rect { x: line.x + line.width - lw, width: lw + 2, ..line }, &lines, Style::Note, Align::Start, c.tertiary);
            let x_box = crate::app::attached::unfile(r, scale);
            p.fill(x_box, 8.5, tint(c.label, 0xff));
            p.sized(x_box, Icon::Close, 11., t.background);
            hits.push((Press::Unquote(n), x_box));
            hits.push((Press::Quoted(n), r));
            at += w + px(7.);
        }
        top += px(QUOTE + 8.);
    }
    (hits, (top - y - px(8.)).max(0))
}

/// A message's words without the quotes it begins with, as the field sends
/// them (a block of lines each begun with ">"), and how many quotes there
/// were.
pub fn unquoted(words: &str) -> (String, usize) {
    let (mut quotes, mut quoting, mut rest) = (0, false, Vec::new());
    let mut lines = words.lines().peekable();
    while let Some(line) = lines.peek() {
        if line.starts_with('>') {
            quotes += usize::from(!quoting);
            quoting = true;
        } else if line.trim().is_empty() {
            quoting = false;
        } else {
            break;
        }
        lines.next();
    }
    rest.extend(lines);
    (rest.join("\n"), quotes)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_card_dragged_lands_where_the_pointer_is_and_never_past_the_queue() {
        // Cards 88 pixels apart from 100.
        assert_eq!(super::landing(90., 100, 88, 3), 0);
        assert_eq!(super::landing(100. + 88. * 1.6, 100, 88, 3), 2);
        assert_eq!(super::landing(5000., 100, 88, 3), 2);
        assert_eq!(super::landing(-40., 100, 88, 3), 0);
        assert_eq!(super::landing(400., 100, 0, 3), 0);
    }
}

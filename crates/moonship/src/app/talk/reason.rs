//! Why an agent had asked for what was allowed or not: under the line which
//! its card left in the conversation, and in What Ran.

use super::model::Item;
use super::text::{self, Laid};
use crate::app::glyphs::Style;
use crate::chat::reason;

/// So many lines of it stand there by themselves: what a tool says of itself
/// can be long, and opens with the line over it.
const LINES: usize = 3;

/// Where it begins, under the words of that line.
pub(super) const LEFT: f64 = 23.;

/// What stays of the reason of the card `item`, with every sign in it seen as
/// what it is.
pub(super) fn of(item: &Item) -> String {
    super::asking::prose(reason::stays(&item.j))
}

/// Its first lines, where it has more of them in `room` than stand there by
/// themselves.
pub(super) fn begins(why: &str, style: Style, room: f64) -> Option<String> {
    let mut lines = text::wrap_words(why, style, room);
    if lines.len() <= LINES {
        return None;
    }
    lines.truncate(LINES);
    let last = lines.last_mut()?;
    while !last.is_empty() && text::wide(style, &format!("{last}…")) > room {
        last.pop();
    }
    last.truncate(last.trim_end_matches([' ', '.', ',']).len());
    last.push('…');
    Some(lines.join("\n"))
}

/// It as it stands under that line, `whole` once that was opened.
pub(super) fn laid(item: &Item, room: f64, whole: bool) -> Laid {
    let why = of(item);
    let first = if whole { None } else { begins(&why, text::THOUGHT.style, room) };
    let mut lines = vec![];
    let height = text::paragraph(&text::plain(&first.unwrap_or(why)), text::THOUGHT, room, 0., 0., &mut lines);
    Laid { lines, height, widest: room, ..Laid::default() }
}

//! One of the person's messages looked for as they type: the field over the
//! card of them, what of it has the words, and the keys of a list.

use super::{Card, Messages, Said, first_line};
use crate::app::card::{Paint, tint};
use crate::app::glyphs::Style;
use crate::app::icons::Icon;
use crate::app::renderer::Align;
use crate::app::sidebar::Rect;
use crate::app::talk::model::Conversation;
use crate::app::talk::view::{Frame, Talk};
use crate::app::text_field::TextField;
use crate::app::theme::Theme;
use crate::chat::outline;
use crate::letters;
use desktop::window::{Key, Mouse, MouseKind, View, modifiers};
use std::ops::Range;

/// How high the field's row is, over the messages.
pub(super) const FIELD: f64 = 34.;

#[derive(Debug, Default)]
pub struct Sought {
    field: TextField,
    /// The numbers of the messages that have what is typed.
    fits: Vec<usize>,
    /// The nearest to this message is lit as more is typed: the one that was
    /// as the field got the keys, or that was gone to since.
    from: String,
    /// The first in sight of those listed, once the list was moved in: they
    /// stand around the one that is lit until then.
    pub(super) first: Option<usize>,
    /// How far under the top of the conversation the card stands: there it
    /// stays while it gets shorter and longer.
    pub(super) top: Option<f64>,
}

impl Messages {
    /// Puts the card away, with what is typed in it.
    pub fn close(&mut self) -> bool {
        self.around = self.around.filter(|_| self.sought.is_none());
        self.sought.take().is_some()
    }

    /// Whether the keys are in its field.
    pub fn sought(&self) -> bool {
        self.sought.is_some()
    }

    /// What is typed, where something is.
    pub(super) fn typed(&self) -> Option<&str> {
        Some(self.sought.as_ref()?.field.value.trim()).filter(|typed| !typed.is_empty())
    }

    /// How many the card lists: all of them, or those that have what is typed.
    pub(super) fn listed(&self) -> usize {
        self.fits().map_or(self.count(), <[usize]>::len)
    }

    fn fits(&self) -> Option<&[usize]> {
        self.typed().and(self.sought.as_ref()).map(|sought| sought.fits.as_slice())
    }

    /// The number of the `k`th it lists.
    pub(super) fn nth(&self, k: usize) -> usize {
        self.fits().map_or(k, |fits| fits[k])
    }

    /// Where message `n` is among those: or the next after it, where it is
    /// none of them.
    pub(super) fn place(&self, n: usize) -> usize {
        self.fits().map_or(n, |fits| fits.partition_point(|&fit| fit < n))
    }

    /// What message `n` is looked through for: how it begins, or what its row
    /// says where it has no words.
    pub(super) fn words(&self, conv: &Conversation, n: usize) -> String {
        let said = match n.checked_sub(self.older) {
            Some(held) => conv.get(&self.held[held].id).map(|item| outline::words(item.str("text"))),
            None => self.told[n].text.clone(),
        };
        said.filter(|words| !words.is_empty()).unwrap_or_else(|| match n.checked_sub(self.older) {
            Some(held) => first_line(conv, &self.held[held]).to_owned(),
            None => self.told[n].line.clone(),
        })
    }

    /// The number of message `id`.
    pub(super) fn number(&self, id: &str) -> Option<usize> {
        let held = self.held.iter().rposition(|Said { id: held, .. }| held == id).map(|held| held + self.older);
        held.or_else(|| self.told[..self.older].iter().position(|told| told.id == id))
    }

    /// Other messages are known, or something else is typed: what of them has
    /// that is listed, and one of those is lit, the nearest before the one it
    /// began from, or the first after it.
    pub(super) fn fit(&mut self, conv: &Conversation) {
        let Some(typed) = self.typed().map(str::to_owned) else { return };
        let fits: Vec<usize> = (0..self.count()).filter(|&n| letters::has(&self.words(conv, n), &typed)).collect();
        let lit = self.around.filter(|n| fits.binary_search(n).is_ok());
        let from = self.sought.as_ref().and_then(|sought| self.number(&sought.from)).unwrap_or(usize::MAX);
        let near = || fits[..fits.partition_point(|&n| n <= from)].last().or(fits.first()).copied();
        self.around = lit.or_else(near).or(self.around);
        if let Some(sought) = &mut self.sought {
            sought.fits = fits;
        }
    }
}

impl Talk {
    /// The card of all messages, with the keys in its field: at the one
    /// somebody reads at.
    pub(in crate::app::talk) fn seek_message(&mut self, frame: &Frame) {
        if let Some(sought) = &mut self.messages.sought {
            sought.field.select_all();
            return;
        }
        self.reading.close();
        let messages = &self.messages;
        let above = || messages.held.iter().rposition(|said| said.y <= self.top + 13.).map(|held| held + messages.older).or(messages.older.checked_sub(1));
        let reads = if self.follow { messages.count().checked_sub(1) } else { above() };
        let at = messages.around.or(reads).unwrap_or(0);
        self.give_keys(frame, at);
    }

    fn give_keys(&mut self, frame: &Frame, at: usize) {
        let messages = &mut self.messages;
        let from = if at < messages.count() { messages.id(at).to_owned() } else { String::new() };
        messages.around = Some(at);
        messages.sought = Some(Sought { from, ..Sought::default() });
        // Where it stands now it stays.
        let top = self.messages_card(frame).map(|card| f64::from(card.card.y - frame.feed.y) / frame.scale);
        if let Some(sought) = &mut self.messages.sought {
            sought.top = top;
        }
    }

    /// The field over the messages, while it has the keys.
    pub(in crate::app::talk) fn message_field(&mut self) -> Option<&mut TextField> {
        self.messages.sought.as_mut().map(|sought| &mut sought.field)
    }

    /// A press in the field gives it the keys and puts the caret there, twice
    /// chooses a word, and held it selects. Whether it was the field's.
    pub(in crate::app::talk) fn point_in_messages(&mut self, frame: &Frame, m: &Mouse) -> bool {
        let Some(row) = self.messages_card(frame).and_then(|card| card.field) else { return false };
        if m.kind == MouseKind::Down && row.contains(m.x, m.y) && self.messages.sought.is_none() {
            let at = self.messages.around.unwrap_or(0);
            self.give_keys(frame, at);
        }
        let Some(field) = self.message_field().filter(|field| if m.kind == MouseKind::Down { row.contains(m.x, m.y) } else { field.dragging }) else { return false };
        field.pointer_in(Style::Tab, m, words_in(row, frame.scale, false), frame.scale);
        true
    }

    pub(in crate::app::talk) fn message_typed(&mut self, text: &str, pasted: bool) {
        let Some(field) = self.message_field() else { return };
        field.clear_composing();
        if field.insert(text, pasted) {
            self.typed_anew();
        }
    }

    /// Something else is typed: they stand around the one that is lit now.
    fn typed_anew(&mut self) {
        let messages = &mut self.messages;
        let from = messages.sought.as_ref().and_then(|sought| messages.number(&sought.from));
        (messages.around, self.reading.hover) = (from.or(messages.around), None);
        messages.fit(&self.conv);
        if let Some(sought) = &mut messages.sought {
            sought.first = None;
        }
    }

    pub(in crate::app::talk) fn message_key(&mut self, frame: &Frame, view: View, key: &Key) {
        if !self.message_list_key(frame, key) && self.message_field().is_some_and(|field| field.edit_key(view, key)) {
            self.typed_anew();
        }
    }

    /// A key of a list with a field over it, as Search has them. Whether it
    /// was one: the others are the field's.
    pub(super) fn message_list_key(&mut self, frame: &Frame, key: &Key) -> bool {
        let Some(empty) = self.message_field().map(|field| field.value.is_empty()) else { return false };
        if key.composing {
            return false;
        }
        let held = key.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
        let (first, last) = if cfg!(target_os = "linux") { ((0x73, modifiers::CONTROL), (0x77, modifiers::CONTROL)) } else { ((0x7e, modifiers::COMMAND), (0x7d, modifiers::COMMAND)) };
        let page = self.messages_card(frame).map_or(1, |card| card.rows.len().max(1)) as isize;
        let pressed = (key.code, held);
        // Home and End are the text's while there is any.
        if pressed == first || empty && pressed == (0x73, 0) {
            self.step_listed(frame, isize::MIN);
            return true;
        }
        if pressed == last || empty && pressed == (0x77, 0) {
            self.step_listed(frame, isize::MAX);
            return true;
        }
        match key.code {
            0x35 | 0x24 | 0x4c if key.repeat => {}
            0x35 if empty => {
                self.messages.close();
            }
            0x35 => {
                if let Some(field) = self.message_field() {
                    *field = TextField::default();
                }
                self.typed_anew();
            }
            0x24 | 0x4c => {
                if let Some(n) = self.lit_message() {
                    self.go_to_message(n);
                }
            }
            0x7e if held & modifiers::COMMAND == 0 => self.step_listed(frame, -1),
            0x7d if held & modifiers::COMMAND == 0 => self.step_listed(frame, 1),
            0x74 => self.step_listed(frame, -page),
            0x79 => self.step_listed(frame, page),
            // There is one field: Tab goes on in the list.
            0x30 => self.step_listed(frame, if held & modifiers::SHIFT != 0 { -1 } else { 1 }),
            _ => return false,
        }
        true
    }

    /// The one that is lit: under the pointer as it moved, else where the
    /// keys are. None where nothing is listed.
    pub(super) fn lit_message(&self) -> Option<usize> {
        let messages = &self.messages;
        let over = if let Some(crate::app::talk::reading::Spot::Message(n)) = self.reading.hover { Some(n) } else { None };
        over.or(messages.around).filter(|&n| messages.listed() > 0 && messages.place(n) < messages.listed())
    }

    /// Lights the one so many on among those listed, and no further than the
    /// first and the last: the list moves only as far as that is out of sight.
    pub(in crate::app::talk) fn step_listed(&mut self, frame: &Frame, by: isize) {
        let (Some(card), Some(lit)) = (self.messages_card(frame), self.lit_message()) else { return };
        let messages = &mut self.messages;
        let to = messages.place(lit).saturating_add_signed(by).min(messages.listed() - 1);
        let first = crate::between(card.first, (to + 1).saturating_sub(card.rows.len()), to);
        let n = messages.nth(to);
        let id = messages.id(n).to_owned();
        messages.around = Some(n);
        if let Some(sought) = &mut messages.sought {
            (sought.from, sought.first) = (id, Some(first));
        }
        self.reading.hover = None;
    }

    /// The wheel over the card while its field has the keys moves the list,
    /// `rows` further down; whether it moved.
    pub(super) fn roll_listed(&mut self, frame: &Frame, rows: isize) -> bool {
        let Some(card) = self.messages_card(frame) else { return false };
        let first = card.first.saturating_add_signed(rows).min(self.messages.listed() - card.rows.len());
        if let Some(sought) = &mut self.messages.sought {
            sought.first = Some(first);
        }
        first != card.first
    }

    /// The field's row, and what stands in place of messages where none has
    /// what is typed. Where its caret is, while it has the keys.
    pub(super) fn paint_sought(&self, card: &Card, p: &mut Paint<'_, '_>, t: &Theme) -> Option<Rect> {
        let c = &t.chrome;
        let row = card.field?;
        let icon = Rect { x: row.x + p.px(8.), y: row.y + (row.height - p.px(14.)) / 2, width: p.px(14.), height: p.px(14.) };
        p.sized(icon, Icon::Search, 13., c.tertiary);
        let count = self.messages.typed().map(|_| self.found_words());
        let inner = words_in(row, p.scale, count.is_some());
        if let Some(count) = count {
            p.text(Rect { width: row.width - p.px(8.), ..row }, &count, Style::Note, Align::End, c.tertiary);
        }
        let caret = match &self.messages.sought {
            Some(sought) => sought.field.paint_in(Style::Tab, p, t, inner, self.focused, HINT),
            None => {
                p.text(inner, HINT, Style::Tab, Align::Start, c.secondary);
                None
            }
        };
        let rule = p.px(0.5).max(1);
        p.fill(Rect { x: card.card.x, y: row.y + row.height - rule, width: card.card.width, height: rule }, 0., c.rule);
        if let Some(none) = card.none {
            let says = if self.messages.count() == 0 { "You have said nothing here yet." } else { "No message matches." };
            p.text(Rect { x: none.x + p.px(8.), width: none.width - p.px(16.), ..none }, says, Style::Tab, Align::Start, c.tertiary);
        }
        caret
    }

    /// Which of those found is lit, and how many they are.
    pub(super) fn found_words(&self) -> String {
        let many = self.messages.listed();
        self.lit_message().map_or_else(|| "0".to_owned(), |lit| format!("{} of {many}", self.messages.place(lit) + 1))
    }

    /// Message `n` as its row says it while something is typed: from its
    /// beginning, or, where the words would stand past the `room` there is,
    /// from a word before them; and where in that they are.
    pub(super) fn found_in(&self, n: usize, room: f64) -> Option<(String, Range<usize>)> {
        let typed = self.messages.typed()?;
        let words = self.messages.words(&self.conv, n);
        let &(from, to) = letters::places(&words, typed, letters::meant, |_, _| true).first()?;
        Some(from_words(&words, from..to, room))
    }
}

/// What the empty field says.
const HINT: &str = "Find a message";
/// How much room the count has at its end.
const COUNT: f64 = 66.;

/// Where the words of the field in `row` stand.
fn words_in(row: Rect, scale: f64, counts: bool) -> Rect {
    let px = |v: f64| (v * scale).round() as i32;
    let end = px(if counts { COUNT } else { 8. });
    Rect { x: row.x + px(30.), width: row.width - px(30.) - end, ..row }
}

fn from_words(words: &str, at: Range<usize>, room: f64) -> (String, Range<usize>) {
    let wide = |from: usize| Style::Tab.wide(&words[from..at.end]);
    if wide(0) <= room {
        return (words.to_owned(), at);
    }
    // Something of what follows is to be read too.
    let starts = words[..at.start].match_indices(' ').map(|(blank, _)| blank + 1);
    let from = starts.into_iter().find(|&from| wide(from) <= room * 0.6).unwrap_or(at.start);
    let dots = "…".len();
    (format!("…{}", &words[from..]), dots + at.start - from..dots + at.end - from)
}

/// The line under the words that were found, in a row that says `words` from
/// `x` on, as Search has it.
pub(super) fn underline(p: &mut Paint<'_, '_>, line: Rect, words: &str, at: &Range<usize>, t: &Theme) {
    let px = |v: f64| (v * p.scale).round() as i32;
    let (from, to) = (px(Style::Tab.wide(&words[..at.start])), px(Style::Tab.wide(&words[..at.end])).min(line.width));
    if from < to {
        p.fill(Rect { x: line.x + from, y: line.y + line.height / 2 + px(7.5), width: to - from, height: px(1.).max(1) }, 1., tint(t.accent(), 0xff));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_begins_shortly_before_words_that_would_stand_past_its_row() {
        let words = "Look at the parser first and then at everything that draws, and say what is slow";
        let at = |word: &str| words.find(word).map(|from| from..from + word.len()).unwrap();
        assert_eq!(from_words(words, at("parser"), 400.), (words.to_owned(), at("parser")));
        let (shown, found) = from_words(words, at("slow"), 200.);
        assert!(shown.starts_with('…') && !shown.starts_with("… ") && &shown[found.clone()] == "slow", "{shown}");
        assert!(Style::Tab.wide(&shown[..found.end]) <= 200., "{shown}");
        // One word longer than the room there is begins with it.
        let long = format!("a {}", "b".repeat(200));
        assert_eq!(from_words(&long, 2..202, 100.), (format!("…{}", "b".repeat(200)), 3..203));
    }
}

/// The chat of a Terminal can be made by itself on Linux alone.
#[cfg(test)]
mod drawn {
    use super::*;
    use crate::app::sidebar::Shown;
    use crate::app::talk::long::{drawn, told};
    use crate::app::talk::reading::Spot;
    use desktop::window::KeyKind;

    fn presses(talk: &mut Talk, code: u16, held: usize) -> bool {
        let frame = drawn::frame(talk);
        talk.message_list_key(&frame, &Key { code, modifiers: held, kind: Some(KeyKind::Down), ..Key::default() })
    }

    /// The messages in sight of the card, the one that is lit, and how many of
    /// those found that is.
    fn lists(talk: &Talk) -> (Vec<String>, String, String) {
        let card = talk.messages_card(&drawn::frame(talk)).unwrap();
        let id = |n: usize| talk.messages.id(n).to_owned();
        (card.rows.iter().map(|(n, _)| id(*n)).collect(), talk.lit_message().map(id).unwrap_or_default(), talk.found_words())
    }

    fn stands(talk: &Talk) -> i32 {
        talk.messages_card(&drawn::frame(talk)).unwrap().card.y
    }

    /// The keys to the first and to the last of them on this system.
    const FIRST: (u16, usize) = if cfg!(target_os = "linux") { (0x73, modifiers::CONTROL) } else { (0x7e, modifiers::COMMAND) };
    const LAST: (u16, usize) = if cfg!(target_os = "linux") { (0x77, modifiers::CONTROL) } else { (0x7d, modifiers::COMMAND) };

    #[test]
    fn as_somebody_types_the_messages_that_have_it_are_left_and_the_keys_go_among_those() {
        let mut talk = drawn::chat(&told(400, 12));
        talk.insert("Half a thought");
        let frame = drawn::frame(&talk);
        talk.seek_message(&frame);
        let stood = stands(&talk);
        // Who reads at the end begins there.
        assert_eq!((lists(&talk).0.len(), lists(&talk).1.as_str()), (7, "u"));
        // 1 and 10 to 19 have it: the last of those before is lit.
        talk.message_typed("part 1", false);
        let named = |parts: std::ops::RangeInclusive<u32>| parts.map(|k| format!("u{k}")).collect::<Vec<_>>();
        assert_eq!(lists(&talk), (named(13..=19), "u19".into(), "11 of 11".into()));
        assert_eq!(talk.found_in(18, 400.), Some(("Look at part 19 of it, and mend what is slow there".into(), 8..14)));
        assert_eq!(stands(&talk), stood);
        // Down stops at the last, and the list moves only for what is out of
        // sight of it.
        assert!(presses(&mut talk, 0x7d, 0) && lists(&talk).1 == "u19");
        assert!(presses(&mut talk, 0x7e, 0) && lists(&talk) == (named(13..=19), "u18".into(), "10 of 11".into()));
        assert!(presses(&mut talk, 0x74, 0) && lists(&talk) == (named(11..=17), "u11".into(), "3 of 11".into()));
        assert!(presses(&mut talk, FIRST.0, FIRST.1) && lists(&talk).1 == "u1" && presses(&mut talk, 0x7e, 0) && lists(&talk).2 == "1 of 11");
        // Home and End are the text's, and a letter goes to the field.
        assert!(!presses(&mut talk, 0x73, 0) && !presses(&mut talk, 0x77, 0) && !presses(&mut talk, 0x00, 0));
        // More letters: the nearest to the one that was gone to.
        assert!(presses(&mut talk, LAST.0, LAST.1) && presses(&mut talk, 0x7e, 0));
        talk.message_typed("2", false);
        assert_eq!(lists(&talk), (vec!["u12".into()], "u12".into(), "1 of 1".into()));
        talk.message_typed("3", false);
        assert_eq!((lists(&talk), stands(&talk)), ((vec![], String::new(), "0".into()), stood));
        assert!(presses(&mut talk, 0x24, 0) && talk.messages.sought());
        // Esc takes away what is typed, then the card; Return goes to the one
        // that is lit.
        assert!(presses(&mut talk, 0x35, 0) && lists(&talk).1 == "u18" && lists(&talk).0.len() == 7);
        assert!(presses(&mut talk, 0x24, 0) && !talk.messages.sought() && !talk.follow);
        assert_eq!((talk.landed.as_ref().map(|(id, _)| id.as_str()), talk.composer.text()), (Some("u18"), "Half a thought"));
        talk.seek_message(&frame);
        assert!(lists(&talk).1 == "u18" && presses(&mut talk, 0x35, 0) && !talk.messages.sought() && talk.messages_card(&frame).is_none());
    }

    #[test]
    fn a_press_in_the_field_leaves_the_card_as_it_was_and_no_pointer_shuts_it() {
        let mut talk = drawn::chat(&told(400, 12));
        let frame = drawn::frame(&talk);
        talk.messages.hovers(Some(&Spot::Mark(12)));
        let (before, stood) = (lists(&talk), stands(&talk));
        let field = talk.messages_card(&frame).unwrap().field.unwrap();
        let press = |kind| Mouse { kind, button: 0, x: f64::from(field.x + 90), y: f64::from(field.y + 20), modifiers: 0, clicks: 1 };
        let at = press(MouseKind::Down);
        assert_eq!(talk.messages_at(&frame, at.x, at.y), Some(Spot::Sought));
        assert!(talk.point_in_messages(&frame, &at) && talk.messages.sought() && talk.line_written().is_some());
        assert_eq!((lists(&talk), stands(&talk)), (before, stood));
        talk.point_in_messages(&frame, &press(MouseKind::Up));
        talk.messages.hovers(None);
        assert!(talk.messages_card(&frame).is_some());
        // The wheel moves the list, and not what is lit.
        let lit = lists(&talk).1;
        assert_eq!((talk.roll_messages(&frame, at.x, at.y, 72.), lists(&talk).1), (Some(true), lit));
        assert_eq!(lists(&talk).0[0], "u7");
        // A press beside it puts it away and does nothing else.
        assert!(!talk.read_put_away(Some(&crate::app::talk::view::Hit::Read(Spot::Message(3)))) && talk.read_put_away(None) && !talk.messages.sought());
    }

    #[test]
    fn the_card_with_the_keys_stands_also_where_there_is_no_room_for_the_marks() {
        let mut talk = drawn::chat(&told(40, 3));
        // Of few messages the marks alone tell, and nothing is typed there.
        let frame = drawn::frame(&talk);
        talk.messages.hovers(Some(&Spot::Mark(1)));
        assert!(talk.messages_card(&frame).is_some_and(|card| card.field.is_none()));
        talk.messages.hovers(None);
        let part = Rect { x: 0, y: 0, width: 700, height: 560 };
        let shown = Shown { id: 1, header: Rect { height: 0, ..part }, notice: Rect::default(), room: part, part };
        let narrow = Frame::of(&shown, (2., 2.), |width, room| talk.dock_height(width, 2., room), |_| talk.line_height());
        assert!(super::super::rail(&narrow, talk.messages.count()).is_none());
        talk.seek_message(&narrow);
        let card = talk.messages_card(&narrow).unwrap();
        let (feed, card) = (narrow.feed, card.card);
        assert!(card.x >= feed.x && card.x + card.width <= feed.x + feed.width && card.y >= feed.y && card.y + card.height <= feed.y + feed.height, "{card:?} in {feed:?}");
    }
}

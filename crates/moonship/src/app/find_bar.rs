//! The card over the top right of the Pane keys go to: what is looked for in
//! its Terminal or its chat, which match of how many it shows, and the ways
//! to the others; in copy mode, what its keys select, and Copy and Done by
//! hand.

use std::borrow::Cow;

use desktop::window::Mouse;

use super::card::{self, Paint};
use super::glyphs::{Glyphs, Style};
use super::icons::Icon;
use super::look::{self, Kind, State};
use super::pane::{Count, Finding};
use super::renderer::{Align, Mark};
use super::sidebar::Rect;
use super::text_field::{Place, TextField};
use super::theme::Theme;

/// Sizes, in points.
mod size {
    /// A find's card at its widest, any card's height, and its corners.
    pub const WIDTH: f64 = 354.0;
    pub const HEIGHT: f64 = 38.0;
    pub const RADIUS: f64 = 8.0;
    /// Its gap from the sides of what it lies over, and from the top or the
    /// foot.
    pub const SIDE: f64 = 12.0;
    pub const TOP: f64 = 10.0;
    /// Its height in a Pane of a few lines, and its gap there.
    pub const SHORT: f64 = 30.0;
    pub const NEAR: f64 = 4.0;
    /// From its edges to what is on it, and between two of its parts.
    pub const PAD: f64 = 7.0;
    pub const GAP: f64 = 6.0;
    /// The field, the two arrows that are one control, and a button.
    pub const FIELD_HIGH: f64 = 26.0;
    pub const ARROWS: f64 = 62.0;
    pub const BUTTON_HIGH: f64 = 24.0;
    /// The least of a field with a button beside it, and with its lens.
    pub const FIELD_LEAST: f64 = 120.0;
    pub const FIELD_LENS: f64 = 140.0;
    /// Where its text begins after the lens, and without one or after the
    /// sign of a search in copy mode; and what is left free at its end.
    pub const AFTER_LENS: f64 = 30.0;
    pub const AFTER_EDGE: f64 = 10.0;
    pub const AFTER_SIGN: f64 = 5.0;
    pub const END: f64 = 10.0;
    /// The least room its text keeps beside the count.
    pub const TEXT_LEAST: f64 = 32.0;
    /// Copy mode's words: from the card's own room to them, and from the
    /// longest of them to the first button, at most and at least.
    pub const BEFORE_WORDS: f64 = 4.0;
    pub const AIR: f64 = 32.0;
    pub const AIR_LEAST: f64 = 2.0;
    /// Before what is said after the text or the words.
    pub const BEFORE_STATUS: f64 = 8.0;
    /// The caret's width and height.
    pub const CARET: (f64, f64) = (1.5, 16.0);
    /// From where the caret stands in an empty field to its hint.
    pub const AFTER_CARET: f64 = 4.0;
}

/// What the field says with no text in it, and in copy mode, by its sign.
const PROMPT: &str = "Find";
const FORWARD: &str = "Find forward";
const BACK: &str = "Find back";
/// What it says once nothing is found.
pub const MISSING: &str = "Not found";
/// What copy mode is called while nothing is selected in it, and for each
/// shape of a selection.
pub const COPY_NAMES: [&str; 4] = ["Copy mode", "Select", "Select lines", "Select block"];

/// What is on the card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The text looked for.
    Field,
    /// To the match above the one shown, and to the one below it.
    Up,
    Down,
    /// The list of copy mode's keys, and what its `y` does.
    Shortcuts,
    Copy,
    /// Puts the card away.
    Done,
}

impl Part {
    /// What a button says.
    fn words(self) -> &'static str {
        match self {
            Part::Field | Part::Up | Part::Down => "",
            Part::Shortcuts => "Shortcuts\u{2026}",
            Part::Copy => "Copy",
            Part::Done => "Done",
        }
    }

    /// How the control channel calls it.
    fn seam(self) -> &'static str {
        match self {
            Part::Field => "field",
            Part::Up => "up",
            Part::Down => "down",
            Part::Shortcuts => "shortcuts",
            Part::Copy => "copy",
            Part::Done => "done",
        }
    }
}

/// What the card says after the text or the words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// Which match of how many.
    Count(Count),
    /// That nothing was found, or a key that waits for another.
    Word(Cow<'static, str>),
}

impl Status {
    /// How it can be written, the one that says most first.
    fn forms(&self) -> Vec<String> {
        match self {
            Status::Count(count) => vec![count.written(), count.short()],
            Status::Word(word) => vec![word.to_string()],
        }
    }
}

impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Status::Count(count) => write!(f, "{}", count.label()),
            Status::Word(word) => write!(f, "{word}"),
        }
    }
}

/// What the card says, from its start to its end.
pub struct Says<'a> {
    /// The name of a mode, or the sign before a search within copy mode.
    pub name: &'static str,
    /// The text looked for, while it can be typed in.
    pub text: Option<&'a TextField>,
    /// A count, a pending key or a failed search, if any.
    pub status: Option<Status>,
    /// Whether there is a match for the arrows to go on from, or in copy
    /// mode something for Copy to copy.
    pub acts: bool,
}

impl Says<'_> {
    /// Whether `part` does something now.
    pub fn takes(&self, part: Part) -> bool {
        self.acts || !matches!(part, Part::Up | Part::Down | Part::Copy)
    }
}

/// Which part the pointer is over, and which is held down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lit {
    pub over: Option<Part>,
    pub held: Option<Part>,
}

/// The card, laid out over a Pane.
pub struct FindBar {
    rect: Rect,
    /// What is on it, from its start to its end.
    parts: Vec<(Part, Rect)>,
    /// What is before its buttons: the field, or copy mode's words.
    lead: Rect,
    scale: f64,
    /// One talks into it: the level stands where its hint would.
    pub talked: bool,
}

impl FindBar {
    /// The card over `area`, `scale` pixels to a point: at its top, or `low`
    /// at its foot. Where there is not the room for all of it, what is
    /// needed least goes: a find is ended by Escape too, and goes on by
    /// Return; copy mode has a key for each.
    pub fn new(area: Rect, low: bool, says: &Says, scale: f64) -> FindBar {
        let px = |points: f64| (points * scale).round() as i32;
        let wide = |words: &str, style: Style| (style.wide(words) * scale).ceil() as i32;
        let few = area.height < px(3.0 * size::HEIGHT);
        let (height, near) = if few { (px(size::SHORT), px(size::NEAR)) } else { (px(size::HEIGHT), px(size::TOP)) };
        let (pad, gap) = (px(size::PAD), px(size::GAP));
        let most = (area.width - 2 * px(size::SIDE)).max(0);
        let width_of = |part: Part| match part {
            Part::Up | Part::Down => px(size::ARROWS) / 2,
            part => look::small_wide(part.words(), scale),
        };
        // The room some buttons take, each with the gap before it: the two
        // arrows are one.
        let row = |parts: &[Part]| -> i32 { parts.iter().map(|&part| width_of(part) + if part == Part::Down { 0 } else { gap }).sum() };
        const COPYING: [&[Part]; 4] = [&[Part::Shortcuts, Part::Copy, Part::Done], &[Part::Copy, Part::Done], &[Part::Done], &[]];
        let longest = COPY_NAMES.iter().map(|name| wide(name, Style::Quiet)).max().unwrap_or(0);
        let (sets, least): (&[&[Part]], i32) = match says.text {
            None => (&COPYING, px(size::BEFORE_WORDS) + longest + px(size::AIR_LEAST)),
            Some(_) if says.name.is_empty() => (&[&[Part::Up, Part::Down, Part::Done], &[Part::Up, Part::Down], &[]], px(size::FIELD_LEAST)),
            Some(_) => (&[&[Part::Done], &[]], px(size::FIELD_LEAST)),
        };
        let buttons = sets.iter().copied().find(|set| 2 * pad + least + row(set) <= most).unwrap_or(&[]);
        // Copy mode's card has one width whatever its words are, and while a
        // search is typed in it: only what does not fit makes it wider.
        let copying = |words: i32, buttons: &[Part]| 2 * pad + px(size::BEFORE_WORDS) + words + row(buttons);
        let width = match (says.text, &says.status) {
            (Some(_), _) if says.name.is_empty() => px(size::WIDTH),
            (Some(_), _) => copying(longest + px(size::AIR), COPYING[0]),
            (None, None) => copying(longest + px(size::AIR), buttons),
            (None, Some(status)) => {
                let said = wide(says.name, Style::Quiet) + px(size::BEFORE_STATUS) + wide(&status.to_string(), Style::Message) + gap;
                copying((longest + px(size::AIR)).max(said), buttons)
            }
        }
        .min(most);
        let y = if low { area.y + area.height - near - height } else { area.y + near };
        let rect = Rect { x: area.x + area.width - px(size::SIDE) - width, y, width, height };
        let place = |x: i32, width: i32, high: i32| Rect { x, y: rect.y + (rect.height - high) / 2, width, height: high };
        let mut end = rect.x + rect.width - pad;
        let mut parts = Vec::new();
        for &part in buttons.iter().rev() {
            let high = if matches!(part, Part::Up | Part::Down) { size::FIELD_HIGH } else { size::BUTTON_HIGH };
            let at = place(end - width_of(part), width_of(part), px(high));
            parts.push((part, at));
            end = at.x - if part == Part::Down { 0 } else { gap };
        }
        let before = rect.x + pad + if says.text.is_none() { px(size::BEFORE_WORDS) } else { 0 };
        let lead = place(before, (end - before).max(0), px(size::FIELD_HIGH));
        if says.text.is_some() {
            parts.push((Part::Field, lead));
        }
        parts.reverse();
        FindBar { rect, parts, lead, scale, talked: false }
    }

    fn px(&self, points: f64) -> i32 {
        (points * self.scale).round() as i32
    }

    /// How wide `text` is drawn.
    fn wide(&self, text: &str, style: Style) -> i32 {
        (style.wide(text) * self.scale).ceil() as i32
    }

    /// Whether a pixel of the window is the card's.
    pub fn inside(&self, x: f64, y: f64) -> bool {
        self.rect.contains(x, y)
    }

    /// The part of it at a pixel of the window.
    pub fn part_at(&self, x: f64, y: f64) -> Option<Part> {
        self.parts.iter().find(|(_, at)| at.contains(x, y)).map(|&(part, _)| part)
    }

    /// Whether it lies over some of `places`.
    pub fn covers(&self, places: &[Rect]) -> bool {
        let r = self.rect;
        places.iter().any(|at| at.x < r.x + r.width && r.x < at.x + at.width && at.y < r.y + r.height && r.y < at.y + at.height)
    }

    /// Whether it has `part`.
    pub fn has(&self, part: Part) -> bool {
        self.parts.iter().any(|(one, _)| *one == part)
    }

    /// Where it is, in pixels of the window.
    pub fn rect(&self) -> Rect {
        self.rect
    }

    /// What the card says of a find at the end of its field: which match of
    /// how many, or that nothing was found; None before anything is looked
    /// for, or under a Core that does not count.
    pub fn status(finding: &Finding) -> Option<Status> {
        if finding.missing {
            Some(Status::Word(MISSING.into()))
        } else {
            finding.count.map(Status::Count)
        }
    }

    /// Whether the field has a lens: by its room alone, so that the text
    /// stays where it is as the count beside it changes.
    fn lens(&self, says: &Says) -> bool {
        says.name.is_empty() && self.lead.width >= self.px(size::FIELD_LENS)
    }

    /// Where the text looked for goes, and how its count is written after
    /// it: as long as the text keeps some room, in short if it must be.
    fn field(&self, says: &Says) -> (Place, Option<String>) {
        let start = match says.name {
            "" if self.lens(says) => self.px(size::AFTER_LENS),
            "" => self.px(size::AFTER_EDGE),
            sign => self.px(size::AFTER_EDGE) + self.wide(sign, Style::Quiet) + self.px(size::AFTER_SIGN),
        };
        let room = (self.lead.width - start - self.px(size::END)).max(0);
        let taken = |status: &str| self.wide(status, Style::Message) + self.px(size::BEFORE_STATUS);
        let status = says.status.iter().flat_map(Status::forms).find(|status| room - taken(status) >= self.px(size::TEXT_LEAST));
        let room = room - status.as_deref().map_or(0, taken);
        (Place { x: self.lead.x + start, room, style: Style::Quiet }, status)
    }

    /// Where the text looked for is.
    pub fn place(&self, says: &Says) -> Place {
        self.field(says).0
    }

    /// The room its text has, as high as the field.
    pub fn typed(&self, says: &Says) -> Rect {
        let place = self.place(says);
        Rect { x: place.x, width: place.room, ..self.lead }
    }

    /// The mouse in the text looked for, which is at `place`. Whether its
    /// cursor or what is selected changed.
    pub fn mouse(&self, glyphs: &mut Glyphs, place: Place, text: &mut TextField, mouse: &Mouse) -> bool {
        text.mouse(glyphs, place, self.lead, mouse)
    }

    /// The card of a find, a line: where it is, then what it found: `found`
    /// and its first and last cells as row and column (plus `N of M` when
    /// counted), or `missing`; then what is selected or where the cursor is,
    /// if not at the end; then `text` and the text it looks for. Under it a
    /// line for each part.
    pub fn describe(&self, finding: &Finding, says: &Says) -> String {
        let found = match (finding.place, finding.count, finding.missing) {
            (Some(((row, col), (last_row, last_col))), Some(count), _) => format!(" found {row} {col} {last_row} {last_col} {}", count.label()),
            (Some(((row, col), (last_row, last_col))), None, _) => format!(" found {row} {col} {last_row} {last_col}"),
            (None, _, true) => " missing".into(),
            // A chat counts its matches and has no cells.
            (None, Some(count), false) => format!(" found {}", count.label()),
            (None, _, false) => String::new(),
        };
        format!("find bar {}{found}{} text {}\n{}", self.rect, finding.text.describe(), finding.text.value, self.describe_parts("find-card", says))
    }

    /// Where the control channel can see copy mode and what it says.
    pub fn describe_copy(&self, text: &str, says: &Says) -> String {
        format!("copy bar {} {text}\n{}", self.rect, self.describe_parts("copy-card", says))
    }

    /// A line for each part of the card: where it is; what a field says at
    /// its end, as it is written there; `off` for one that does nothing now.
    fn describe_parts(&self, card: &str, says: &Says) -> String {
        let after = |part: Part| match part {
            Part::Field => self.field(says).1.map(|status| format!(" {status}")).unwrap_or_default(),
            part if says.takes(part) => String::new(),
            _ => " off".into(),
        };
        self.parts.iter().map(|&(part, at)| format!("{card} {} {at}{}\n", part.seam(), after(part))).collect()
    }

    /// Draws the card, with what an input method composes in the text looked
    /// for, and how much of that is before its cursor. The caret's place,
    /// where there is one.
    pub fn draw(&self, says: &Says, lit: Lit, composing: (&str, usize), theme: &Theme, glyphs: &mut Glyphs, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        card::small(self.rect, size::RADIUS, self.scale, theme, marks);
        let mut p = Paint { marks, scale: self.scale };
        for &(part, at) in &self.parts {
            let state = State { hover: lit.over == Some(part), pressed: lit.held == Some(part) && lit.over == lit.held, off: !says.takes(part), focus: false };
            match part {
                Part::Field | Part::Down => {}
                Part::Up => self.draw_arrows(&mut p, says, lit, theme),
                part => look::small(&mut p, at, part.words(), state, theme),
            }
        }
        match says.text {
            Some(text) => Some(self.draw_field(&mut p, text, says, composing, theme, glyphs)),
            None => {
                self.draw_words(&mut p, says, theme);
                None
            }
        }
    }

    /// The two arrows, one control with a rule between them.
    fn draw_arrows(&self, p: &mut Paint<'_, '_>, says: &Says, lit: Lit, theme: &Theme) {
        let at = |part: Part| self.parts.iter().find(|(one, _)| *one == part).map(|&(_, at)| at).unwrap_or_default();
        let (up, down) = (at(Part::Up), at(Part::Down));
        look::button(p, Rect { width: up.width + down.width, ..up }, "", None, Kind::Plain, State::REST, theme);
        for (part, icon, at) in [(Part::Up, Icon::Up, up), (Part::Down, Icon::Down, down)] {
            let off = !says.takes(part);
            if lit.over == Some(part) && !off {
                let inner = p.inset(at, 2., 2.);
                p.fill(inner, 5., theme.over());
                if lit.held == Some(part) {
                    p.fill(inner, 5., theme.over());
                }
            }
            p.sized(at, icon, 14., look::ink(theme.chrome.label, off, theme));
        }
        let line = p.px(1.).max(1);
        p.fill(Rect { x: down.x - line / 2, y: down.y + line, width: line, height: down.height - 2 * line }, 0., theme.edge());
    }

    /// The text looked for, and what is said of it at its end; the caret's
    /// place.
    fn draw_field(&self, p: &mut Paint<'_, '_>, text: &TextField, says: &Says, composing: (&str, usize), theme: &Theme, glyphs: &mut Glyphs) -> Rect {
        let chrome = &theme.chrome;
        let (field, focus) = (self.lead, State::REST.focused(true));
        if self.lens(says) {
            // Its lens in the words' ink, as it has the keys.
            let text = look::search(p, field, "", true, "", focus, theme);
            p.sized(Rect { x: field.x + p.px(9.), width: p.px(14.), ..text }, Icon::Search, 14., chrome.label);
        } else {
            look::field(p, field, focus, theme);
        }
        let (place, status) = self.field(says);
        let line = |x: i32, width: i32| Rect { x, width: width.max(0), ..field };
        if !says.name.is_empty() {
            let start = field.x + self.px(size::AFTER_EDGE);
            p.text(line(start, place.x - start), says.name, Style::Quiet, Align::Start, chrome.secondary);
        }
        let (width, height) = (self.px(size::CARET.0).max(1), self.px(size::CARET.1));
        let caret = Rect { x: place.x, y: field.y + (field.height - height) / 2, width, height };
        let shown = text.shown(glyphs, place, composing);
        shown.behind(caret, self.scale, theme, p.marks);
        if shown.text.is_empty() && self.talked {
            // Told by the words of the level.
        } else if shown.text.is_empty() {
            let hint = match says.name {
                "" => PROMPT,
                "?" => BACK,
                _ => FORWARD,
            };
            // After the caret, which would lie on its first letter.
            let after = self.px(size::AFTER_CARET);
            p.text(line(place.x + after, place.room - after), hint, place.style, Align::Start, chrome.tertiary);
        } else {
            p.text(line(place.x, place.room), &shown.text, place.style, Align::Start, chrome.label);
        }
        shown.caret(caret, self.scale, theme, p.marks);
        if let Some(status) = status {
            let (end, width) = (field.x + field.width - self.px(size::END), self.wide(&status, Style::Message));
            p.text(line(end - width, width), &status, Style::Message, Align::End, chrome.secondary);
        }
        Rect { x: caret.x + shown.caret, ..caret }
    }

    /// What copy mode is at, and what it says after that: that alone where
    /// there is no room for the two.
    fn draw_words(&self, p: &mut Paint<'_, '_>, says: &Says, theme: &Theme) {
        let chrome = &theme.chrome;
        let status = says.status.as_ref().map(Status::to_string).unwrap_or_default();
        let name = self.wide(says.name, Style::Quiet);
        let after = name + self.px(size::BEFORE_STATUS);
        if status.is_empty() || after + self.wide(&status, Style::Message) <= self.lead.width {
            p.text(self.lead, says.name, Style::Quiet, Align::Start, chrome.secondary);
            let rest = Rect { x: self.lead.x + after, width: self.lead.width - after, ..self.lead };
            p.text(rest, &status, Style::Message, Align::Start, chrome.label);
        } else {
            p.text(self.lead, &status, Style::Message, Align::Start, chrome.label);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::theme;

    fn glyphs() -> Glyphs {
        Glyphs::new(desktop::font::Font::monospaced(13.).unwrap(), 2.)
    }

    /// Part of a window `width` by `height` points, two pixels to a point.
    fn area(width: i32, height: i32) -> Rect {
        Rect { x: 600, y: 80, width: 2 * width, height: 2 * height }
    }

    /// The words a card draws, where each starts and the room it has, how it
    /// lies there and its ink; and the caret's place.
    type Drawn = (Vec<(String, i32, i32, Align, [u8; 3])>, Option<Rect>);

    fn drawn(card: &FindBar, says: &Says, theme: &theme::Theme, glyphs: &mut Glyphs) -> Drawn {
        let mut marks = Vec::new();
        let caret = card.draw(says, Lit::default(), ("", 0), theme, glyphs, &mut marks);
        let labels = marks.into_iter().filter_map(|mark| match mark {
            Mark::Label { text, x, width, align, color, .. } => Some((text.into_owned(), x, i32::from(width), align, color)),
            _ => None,
        });
        (labels.collect(), caret)
    }

    /// The parts of a card, and that they stand apart within it, in one row.
    fn parts(card: &FindBar) -> Vec<Part> {
        for (_, at) in &card.parts {
            assert!(at.x >= card.rect.x && at.x + at.width <= card.rect.x + card.rect.width, "{at:?} out of {:?}", card.rect);
            assert!(at.y > card.rect.y && at.y + at.height < card.rect.y + card.rect.height, "{at:?} out of {:?}", card.rect);
        }
        for pair in card.parts.windows(2) {
            let apart = pair[1].1.x - (pair[0].1.x + pair[0].1.width);
            assert!(if pair[1].0 == Part::Down { apart == 0 } else { apart >= 12 }, "{pair:?}");
        }
        card.parts.iter().map(|(part, _)| *part).collect()
    }

    /// How wide a word of copy mode's card is, in points.
    fn label_width(words: &str) -> f64 {
        if words == MISSING { Style::Message.wide(words) } else { Style::Quiet.wide(words) }
    }

    fn finds(text: &TextField, count: Option<(u32, u32)>) -> Says<'_> {
        let status = count.map(|(index, total)| Status::Count(Count { index, total }));
        Says { name: "", text: Some(text), acts: status.is_some(), status }
    }

    fn copies(name: &'static str, status: Option<&'static str>) -> Says<'static> {
        Says { name, text: None, status: status.map(|word| Status::Word(word.into())), acts: false }
    }

    #[test]
    fn a_find_has_its_field_the_two_arrows_and_done_as_far_as_there_is_room() {
        use Part::*;
        let text = TextField::new("idle".into(), false);
        let says = finds(&text, Some((3, 5)));
        let at = |width: i32, height: i32, low: bool| FindBar::new(area(width, height), low, &says, 2.);
        let card = at(880, 600, false);
        assert_eq!(card.rect, Rect { x: 600 + 1760 - 24 - 708, y: 80 + 20, width: 708, height: 76 });
        assert_eq!(parts(&card), [Field, Up, Down, Done]);
        let low = at(880, 600, true);
        assert_eq!(low.rect, Rect { y: 80 + 1200 - 20 - 76, ..card.rect });
        // A Pane 320 points wide has all of it; in narrower ones the field
        // keeps the room that Done, and then the arrows, would take.
        assert_eq!(parts(&at(320, 600, false)), [Field, Up, Down, Done]);
        assert_eq!(parts(&at(240, 600, false)), [Field, Up, Down]);
        assert_eq!(parts(&at(180, 600, false)), [Field]);
        for width in [320, 240, 180, 150] {
            let card = at(width, 600, false);
            assert!(card.lead.width >= 200 && card.rect.x >= 600 + 24, "{width}: {:?} in {:?}", card.lead, card.rect);
        }
        // In a Pane of a few lines it is lower, and nearer to the edge.
        assert_eq!(at(880, 80, false).rect, Rect { y: 80 + 8, height: 60, ..card.rect });
        parts(&at(880, 80, false));
        // Nothing breaks where there is no room at all.
        assert_eq!(at(10, 10, false).parts.len(), 1);
    }

    #[test]
    fn copy_modes_card_keeps_its_width_and_buttons_whatever_it_says() {
        use Part::*;
        let card = |width: i32, says: &Says| FindBar::new(area(width, 600), false, says, 2.);
        let rest = card(880, &copies("Copy mode", None));
        assert_eq!(parts(&rest), [Shortcuts, Copy, Done]);
        for name in COPY_NAMES {
            for status in [None, Some("f"), Some("12")] {
                let says = card(880, &copies(name, status));
                assert_eq!((says.rect, &says.parts), (rest.rect, &rest.parts), "{name} {status:?}");
            }
        }
        // What has no room makes it wider to the left; the buttons stay.
        let missing = card(880, &copies("Select block", Some(MISSING)));
        assert!(missing.rect.x < rest.rect.x);
        assert_eq!(missing.parts, rest.parts);
        // A search typed in it takes the words' place, as wide, with Done
        // where it was.
        let typed = TextField::default();
        let search = card(880, &Says { name: "/", text: Some(&typed), status: None, acts: false });
        assert_eq!(parts(&search), [Field, Done]);
        assert_eq!((search.rect, search.parts[1]), (rest.rect, rest.parts[2]));
        // In little room the list of keys goes first, and Copy next.
        assert_eq!(parts(&card(270, &copies("Copy mode", None))), [Copy, Done]);
        assert_eq!(parts(&card(200, &copies("Copy mode", None))), [Done]);
        assert_eq!(parts(&card(120, &copies("Copy mode", None))), []);
    }

    #[test]
    fn the_card_says_what_was_found_and_the_scene_tells_it() {
        let (theme, mut glyphs) = (theme::DARK, glyphs());
        let place = area(880, 600);
        let mut both = |finding: &Finding| {
            let says = Says { name: "", text: Some(&finding.text), status: FindBar::status(finding), acts: finding.place.is_some() };
            let card = FindBar::new(place, false, &says, 2.);
            let told = card.describe(finding, &says);
            assert!(told.starts_with(&format!("find bar {}", card.rect)), "{told}");
            let lines: Vec<String> = told.lines().map(str::to_owned).collect();
            (lines[0].clone(), lines[1..].join("\n"), drawn(&card, &says, &theme, &mut glyphs).0)
        };
        let ink = |labels: &[(String, i32, i32, Align, [u8; 3])], words: &str| labels.iter().find(|label| label.0 == words).map(|label| label.4);

        // Nothing looked for: what the field is for in place of its text,
        // and arrows that do nothing.
        let mut finding = Finding::default();
        let (line, lines, labels) = both(&finding);
        assert!(line.ends_with(" text "), "{line}");
        assert!(lines.contains("find-card up ") && lines.matches(" off").count() == 2, "{lines}");
        assert_eq!(ink(&labels, "Find"), Some(theme.chrome.tertiary));

        // Which match of how many.
        finding.text = TextField::new("apple".into(), false);
        finding.place = Some(((12, 3), (12, 7)));
        finding.count = Some(Count { index: 3, total: 2403 });
        let (line, lines, labels) = both(&finding);
        assert!(line.ends_with(" found 12 3 12 7 3 of 2403 text apple"), "{line}");
        assert!(lines.lines().next().unwrap().ends_with(" 3 of 2,403") && !lines.contains(" off"), "{lines}");
        assert_eq!((ink(&labels, "apple"), ink(&labels, "3 of 2,403")), (Some(theme.chrome.label), Some(theme.chrome.secondary)));

        // A Core that does not count.
        finding.count = None;
        assert_eq!(FindBar::status(&finding), None);
        assert!(both(&finding).0.ends_with(" found 12 3 12 7 text apple"));

        // Nothing found.
        finding.place = None;
        finding.missing = true;
        let (line, lines, labels) = both(&finding);
        assert!(line.ends_with(" missing text apple"), "{line}");
        assert!(lines.lines().next().unwrap().ends_with(" Not found"), "{lines}");
        assert_eq!(ink(&labels, "Not found"), Some(theme.chrome.secondary));
        // A cursor that is not at the end is told, and what is selected.
        finding.text.set_cursor(2, false);
        assert!(both(&finding).0.ends_with(" missing caret@2 text apple"));
        finding.text.select_all();
        assert!(both(&finding).0.ends_with(" missing selected@0-5 text apple"));
    }

    #[test]
    fn copy_mode_says_what_it_is_at_and_only_its_search_has_a_caret() {
        let mut glyphs = glyphs();
        for theme in [theme::LIGHT, theme::DARK] {
            let said = |labels: &[(String, i32, i32, Align, [u8; 3])]| labels.iter().map(|label| label.0.clone()).collect::<Vec<_>>();
            let says = copies("Select block", Some("12"));
            let (labels, caret) = drawn(&FindBar::new(area(880, 600), false, &says, 2.), &says, &theme, &mut glyphs);
            assert_eq!((said(&labels), caret), (vec!["Shortcuts…".into(), "Copy".into(), "Done".into(), "Select block".into(), "12".into()], None));
            assert_eq!((labels[3].4, labels[4].4), (theme.chrome.secondary, theme.chrome.label));
            // Where the two do not fit, what it says comes before its name.
            let says = copies("Copy mode", Some(MISSING));
            let named = |width: i32, glyphs: &mut Glyphs| {
                let card = FindBar::new(area(width, 600), false, &says, 2.);
                let (labels, _) = drawn(&card, &says, &theme, glyphs);
                let at = |words: &str| labels.iter().find(|label| label.0 == words).map(|label| (label.1, label.1 + (label_width(words) * 2.).ceil() as i32));
                let (status, end) = at(MISSING).unwrap_or_else(|| panic!("{width}: {labels:?}"));
                let buttons = card.parts.first().map_or(card.rect.x + card.rect.width, |(_, at)| at.x);
                assert!(status > card.rect.x && end < buttons, "{width}: {labels:?}");
                at("Copy mode").inspect(|name| assert!(name.1 < status, "{width}: {labels:?}")).is_some()
            };
            let widths: Vec<i32> = (0..40).map(|k| 150 + 10 * k).collect();
            let with: Vec<bool> = widths.iter().map(|&width| named(width, &mut glyphs)).collect();
            assert!(with.contains(&true) && with.contains(&false), "{with:?}");
            // A search stands after its sign, with the caret where it is
            // typed in; an empty one says which way it goes.
            for (sign, typed, shown) in [("/", "", "Find forward"), ("?", "", "Find back"), ("/", "tea", "tea")] {
                let text = TextField::new(typed.into(), false);
                let says = Says { name: sign, text: Some(&text), status: None, acts: false };
                let card = FindBar::new(area(880, 600), false, &says, 2.);
                let (labels, caret) = drawn(&card, &says, &theme, &mut glyphs);
                assert_eq!(said(&labels), ["Done", sign, shown]);
                let place = card.place(&says);
                // The hint of an empty one begins after the caret.
                assert!(place.x > labels[1].1 && labels[2].1 == place.x + if typed.is_empty() { 8 } else { 0 });
                assert_eq!(caret.unwrap().x, place.x + if typed.is_empty() { 0 } else { glyphs.measured(typed, place.style) });
            }
        }
    }

    #[test]
    fn a_long_text_shows_where_it_is_typed_in_and_a_great_count_goes_short_before_it_covers_it() {
        let (theme, mut glyphs) = (theme::DARK, glyphs());
        let mut text = TextField::new("a text far too long for the little field it is typed in".into(), false);
        for count in [None, Some((3, 14)), Some((12_403, 248_310))] {
            for (cursor, shows) in [(text.value.len(), "d in"), (0, "a te"), (30, "for the")] {
                text.set_cursor(cursor, false);
                let says = finds(&text, count);
                let card = FindBar::new(area(880, 600), false, &says, 2.);
                let place = card.place(&says);
                let (labels, caret) = drawn(&card, &says, &theme, &mut glyphs);
                let field = labels.iter().find(|label| label.1 == place.x).unwrap();
                assert!(field.0.contains(shows) || place.room < 160, "{:?} at {cursor}", field.0);
                assert_eq!(field.2, place.room);
                // The caret is within the room, which ends before the count.
                let caret = caret.unwrap();
                assert!(caret.x >= place.x && caret.x <= place.x + place.room, "{caret:?}");
                if let Some(status) = labels.iter().find(|label| label.0.contains(" of ")) {
                    assert!(place.x + place.room + 16 <= status.1 && status.1 + status.2 <= card.lead.x + card.lead.width, "{labels:?}");
                }
            }
        }
        // As much of the count is told as leaves the text its room, and the
        // text begins where it did whatever is counted.
        let field = |width: i32, count: (u32, u32)| {
            let says = finds(&text, Some(count));
            let card = FindBar::new(area(width, 600), false, &says, 2.);
            let (place, status) = card.field(&says);
            assert!(place.room >= 64, "{width}: {place:?}");
            (place.x - card.lead.x, status)
        };
        assert_eq!(field(880, (12_403, 248_310)), (60, Some("12,403 of 248,310".into())));
        assert_eq!(field(320, (12_403, 248_310)), (60, Some("12K of 248K".into())));
        assert_eq!(field(320, (3, 14)), (60, Some("3 of 14".into())));
        assert_eq!(field(240, (3, 14)), (20, Some("3 of 14".into())));
        assert_eq!(field(150, (12_403, 248_310)).1, None);
    }

    #[test]
    fn what_a_card_covers_is_told_by_its_edges() {
        let text = TextField::default();
        let card = FindBar::new(area(880, 600), false, &finds(&text, None), 2.);
        let r = card.rect;
        let at = |x: i32, y: i32| Rect { x, y, width: 20, height: 34 };
        assert!(card.covers(&[at(0, 0), at(r.x, r.y)]) && card.covers(&[at(r.x - 19, r.y + r.height - 1)]));
        assert!(!card.covers(&[at(r.x - 20, r.y), at(r.x, r.y + r.height), at(r.x, r.y - 34)]) && !card.covers(&[]));
    }
}

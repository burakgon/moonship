//! The switcher: ⌘P's card over the Main area, where the user types to
//! choose among the Sidebar's Terminals the one to show.

use std::borrow::Cow;

use super::card;
use super::glyphs::Style;
use super::renderer::{Align, Mark};
use super::sidebar::{Bar, Rect};
use super::theme::Theme;

/// Sizes, in points.
mod size {
    /// Its width at most, its gap from the Main area's top, and the least
    /// gap from the Main area's sides.
    pub const WIDTH: f64 = 540.0;
    pub const TOP: f64 = 56.0;
    pub const MARGIN: f64 = 24.0;
    /// The field the user types in: its height, its text's baseline, its
    /// text's gap from the card's edge, and the caret's width and height.
    pub const FIELD: f64 = 48.0;
    pub const FIELD_BASE: f64 = 30.0;
    pub const PAD: f64 = 18.0;
    pub const CARET: (f64, f64) = (1.5, 19.0);
    /// The list under it: its padding, and its rows' as the Sidebar's are.
    pub const LIST_PAD: f64 = 6.0;
    pub const ROW: f64 = 36.0;
    pub const ROW_GAP: f64 = 2.0;
    /// The most rows shown at once: more scroll with the one chosen.
    pub const ROWS: usize = 8;
}

/// What the field says with nothing typed, and the list with nothing found.
const PROMPT: &str = "Go to a Terminal";
const NONE: &str = "No Terminal matches";

/// The switcher's state: what is typed, and which of what it matches is
/// chosen, counted from the first.
#[derive(Debug, Default)]
pub struct Switcher {
    pub text: String,
    pub parent: Option<u32>,
    chosen: usize,
}

impl Switcher {
    pub fn helpers(parent: u32) -> Self {
        Self { parent: Some(parent), ..Self::default() }
    }

    /// What is typed is now `text`: the first match is chosen.
    pub fn set_text(&mut self, text: String) {
        self.text = text;
        self.chosen = 0;
    }

    /// Chooses the match `by` after the one chosen, or before it, among
    /// `count`, stopping at either end.
    pub fn step(&mut self, by: isize, count: usize) {
        self.chosen = (self.chosen as isize + by).clamp(0, count.saturating_sub(1) as isize) as usize;
    }

    /// Chooses the match at `index`.
    pub fn choose(&mut self, index: usize) {
        self.chosen = index;
    }

    /// The Terminal chosen among `matches`.
    pub fn chosen(&self, matches: &[u32]) -> Option<u32> {
        matches.get(self.chosen.min(matches.len().saturating_sub(1))).copied()
    }
}

/// The Terminals whose title, folder or Agent `query` names, best first:
/// each word of it must be found in one of them. Found at the start of the
/// title is best, then at the start of a word in it, then in it; then in the
/// folder or the Agent's name; then its letters in order in the title, or
/// in the folder. Among equals, the Sidebar's order, as `items` come.
pub fn rank<'a>(query: &str, items: impl Iterator<Item = (u32, &'a str, &'a str, &'a str)>) -> Vec<u32> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut found: Vec<(u32, usize)> = items
        .filter_map(|(id, title, folder, agent)| {
            let (title, folder, agent) = (title.to_lowercase(), folder.to_lowercase(), agent.to_lowercase());
            let mut total = 0;
            for word in &words {
                total += score(word, &title, &folder, &agent)?;
            }
            Some((id, total))
        })
        .collect();
    found.sort_by_key(|&(_, score)| score);
    found.into_iter().map(|(id, _)| id).collect()
}

/// How well `word` is found in a Terminal's title, folder or Agent's name,
/// all in lower case: the less, the better; None if it is not.
fn score(word: &str, title: &str, folder: &str, agent: &str) -> Option<usize> {
    let starts_a_word = |text: &str| text.split(|c: char| !c.is_alphanumeric()).any(|part| part.starts_with(word));
    if title.starts_with(word) {
        Some(0)
    } else if starts_a_word(title) {
        Some(1)
    } else if title.contains(word) {
        Some(2)
    } else if starts_a_word(folder) || starts_a_word(agent) {
        Some(3)
    } else if folder.contains(word) || agent.contains(word) {
        Some(4)
    } else if in_order(word, title) {
        Some(5)
    } else if in_order(word, folder) {
        Some(6)
    } else {
        None
    }
}

/// Whether the letters of `word` come in `text` in their order.
fn in_order(word: &str, text: &str) -> bool {
    let mut letters = text.chars();
    word.chars().all(|wanted| letters.any(|c| c == wanted))
}

/// The card, laid out over the Main area for the matches it lists.
pub struct Card {
    card: Rect,
    field: Rect,
    /// The matches shown, each with its row, and the index of the first.
    rows: Vec<(u32, Rect)>,
    first: usize,
    scale: f64,
    pub helpers: bool,
}

impl Card {
    /// The card over a Main area at `main`, `scale` pixels to a point,
    /// showing of `matches` those around the one `chosen`.
    pub fn new(main: Rect, scale: f64, matches: &[u32], chosen: usize) -> Card {
        let px = |points: f64| (points * scale).round() as i32;
        let width = px(size::WIDTH).min(main.width - 2 * px(size::MARGIN)).max(0);
        let (x, y) = (main.x + (main.width - width) / 2, main.y + px(size::TOP));
        let field = Rect { x, y, width, height: px(size::FIELD) };
        let shown = matches.len().clamp(1, size::ROWS);
        let first = chosen.saturating_sub(size::ROWS - 1).min(matches.len().saturating_sub(shown));
        let (left, top) = (x + px(size::LIST_PAD), y + px(size::FIELD) + px(size::LIST_PAD));
        let row = |i: usize| Rect { x: left, y: top + i as i32 * (px(size::ROW) + px(size::ROW_GAP)), width: width - 2 * px(size::LIST_PAD), height: px(size::ROW) };
        let rows: Vec<(u32, Rect)> = matches.iter().skip(first).take(shown).enumerate().map(|(i, &id)| (id, row(i))).collect();
        let height = px(size::FIELD) + 2 * px(size::LIST_PAD) + shown as i32 * px(size::ROW) + (shown as i32 - 1) * px(size::ROW_GAP);
        Card { card: Rect { x, y, width, height }, field, rows, first, scale, helpers: false }
    }

    fn px(&self, points: f64) -> i32 {
        (points * self.scale).round() as i32
    }

    /// Whether a pixel of the window is the card's.
    pub fn inside(&self, x: f64, y: f64) -> bool {
        self.card.contains(x, y)
    }

    /// The index among the matches of the row at a pixel, if a row is there.
    pub fn row_at(&self, x: f64, y: f64) -> Option<usize> {
        self.rows.iter().position(|(_, rect)| rect.contains(x, y)).map(|i| self.first + i)
    }

    /// Where the field's text starts, and the room it has.
    pub fn text_room(&self) -> (i32, i32) {
        let pad = self.px(size::PAD);
        (self.field.x + pad, (self.field.width - 2 * pad).max(0))
    }

    /// The caret, after text `width` pixels wide.
    pub fn caret(&self, width: i32) -> Rect {
        let (x, room) = self.text_room();
        let (caret_width, height) = (self.px(size::CARET.0).max(1), self.px(size::CARET.1));
        Rect { x: x + width.min(room), y: self.field.y + (self.field.height - height) / 2, width: caret_width, height }
    }

    /// The card, as lines: where it is and what is typed; then each row
    /// shown, its Terminal and where, the chosen one marked.
    pub fn describe(&self, text: &str, chosen: Option<u32>) -> String {
        let mut lines = format!("switcher card {} text {text}\n", self.card);
        for (id, rect) in &self.rows {
            let mark = if Some(*id) == chosen { " chosen" } else { "" };
            lines += &format!("choice {id} {rect}{mark}\n");
        }
        lines
    }

    /// What the card draws: the field, with `text` `width` pixels wide and
    /// the caret after it, or the prompt; a hairline under it; and each
    /// match shown as its row in the Sidebar is, the chosen one filled, or a
    /// note that none matches.
    pub fn marks<'a>(&self, bar: &'a Bar, theme: &Theme, text: Cow<'a, str>, width: i32, chosen: Option<u32>, marks: &mut Vec<Mark<'a>>) {
        let chrome = &theme.chrome;
        card::frame(self.card, self.scale, theme, marks);
        let (x, room) = self.text_room();
        let base = self.field.y + self.px(size::FIELD_BASE);
        let label = |text, color| Mark::Label { text, style: Style::Heading, x, y: base, width: room.max(0) as u16, align: Align::Start, color };
        match text.is_empty() {
            true => marks.push(label(Cow::Borrowed(if self.helpers { "Go to a Helper" } else { PROMPT }), chrome.secondary)),
            false => marks.push(label(text, chrome.label)),
        }
        let [r, g, b] = theme.cursor;
        marks.push(card::filled(self.caret(width), 0.0, self.scale, [r, g, b, 0xff]));
        let rule = self.px(0.5).max(1);
        marks.push(card::filled(Rect { x: self.card.x, y: self.field.y + self.field.height - rule, width: self.card.width, height: rule }, 0.0, self.scale, chrome.rule));
        if self.rows.is_empty() {
            let at = Rect { x: self.card.x, y: self.field.y + self.field.height + self.px(size::LIST_PAD), width: self.card.width, height: self.px(size::ROW) };
            marks.push(Mark::Label { text: Cow::Borrowed(NONE), style: Style::Title, x: at.x, y: at.y + self.px(size::ROW / 2.0 + 4.5), width: at.width.max(0) as u16, align: Align::Center, color: chrome.secondary });
            return;
        }
        for &(id, rect) in &self.rows {
            bar.choice(id, rect, Some(id) == chosen, chrome.card, theme, marks);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TERMINALS: [(u32, &str, &str, &str); 5] = [
        (1, "zsh", "moonship", ""),
        (2, "Fix the login page", "web", "claude"),
        (3, "npm run dev", "web", ""),
        (4, "Review the docs", "moonship", "codex"),
        (5, "htop", "~", ""),
    ];

    fn ranked(query: &str) -> Vec<u32> {
        rank(query, TERMINALS.iter().copied())
    }

    #[test]
    fn nothing_typed_lists_every_terminal_in_the_sidebars_order() {
        assert_eq!(ranked(""), [1, 2, 3, 4, 5]);
        assert_eq!(ranked("   "), [1, 2, 3, 4, 5]);
    }

    #[test]
    fn a_title_found_from_its_start_comes_before_one_found_within() {
        // "rev" starts "Review the docs"; "npm run dev" only has its
        // letters in order.
        assert_eq!(ranked("rev"), [4, 3]);
        // "dev" starts a word of "npm run dev", and is nowhere else.
        assert_eq!(ranked("dev"), [3]);
        // "the" starts a word in two titles: the Sidebar's order.
        assert_eq!(ranked("the"), [2, 4]);
        // "h" starts "htop", and is within three other titles.
        assert_eq!(ranked("h"), [5, 1, 2, 4]);
    }

    #[test]
    fn a_folder_or_an_agent_is_found_after_titles() {
        // "web" is two Terminals' folder; "moon" two others'.
        assert_eq!(ranked("web"), [2, 3]);
        assert_eq!(ranked("moon"), [1, 4]);
        assert_eq!(ranked("claude"), [2]);
        assert_eq!(ranked("Codex"), [4]);
    }

    #[test]
    fn letters_in_their_order_are_found_last() {
        // f-l-p: Fix the Login Page.
        assert_eq!(ranked("flp"), [2]);
        // "zsh" itself before what only has its letters.
        assert_eq!(ranked("zsh")[0], 1);
    }

    #[test]
    fn every_word_must_be_found() {
        assert_eq!(ranked("run web"), [3]);
        assert_eq!(ranked("login moonship"), Vec::<u32>::new());
        assert_eq!(ranked("nothing"), Vec::<u32>::new());
    }

    #[test]
    fn the_choice_steps_within_the_matches() {
        let mut switcher = Switcher::default();
        assert_eq!(switcher.chosen(&[]), None);
        assert_eq!(switcher.chosen(&[7, 8, 9]), Some(7));
        switcher.step(1, 3);
        switcher.step(1, 3);
        switcher.step(1, 3);
        assert_eq!(switcher.chosen(&[7, 8, 9]), Some(9), "it stops at the end");
        switcher.step(-5, 3);
        assert_eq!(switcher.chosen(&[7, 8, 9]), Some(7), "and at the start");
        switcher.step(2, 3);
        switcher.set_text("x".into());
        assert_eq!(switcher.chosen(&[7, 8, 9]), Some(7), "typing chooses the first again");
        switcher.choose(2);
        assert_eq!(switcher.chosen(&[7]), Some(7), "fewer matches than before: the last");
    }

    #[test]
    fn the_card_shows_eight_rows_at_most_scrolling_with_the_choice() {
        let main = Rect { x: 0, y: 0, width: 1200, height: 900 };
        let matches: Vec<u32> = (1..=12).collect();
        let card = Card::new(main, 1.0, &matches, 0);
        assert_eq!(card.rows.len(), 8);
        assert_eq!(card.rows[0].0, 1);
        let card = Card::new(main, 1.0, &matches, 10);
        assert_eq!(card.rows.first().unwrap().0, 4);
        assert_eq!(card.rows.last().unwrap().0, 11, "the chosen row is the last shown");
        assert_eq!(card.row_at(f64::from(card.rows[0].1.x + 1), f64::from(card.rows[0].1.y + 1)), Some(3));
        // Centered, under the Main area's top, and no wider than allowed.
        assert_eq!(card.card.width, 540);
        assert_eq!(card.card.x, (1200 - 540) / 2);
        assert_eq!(card.card.y, 56);
        // A narrow Main area: the card keeps its margins.
        let card = Card::new(Rect { x: 300, y: 10, width: 400, height: 600 }, 2.0, &matches, 0);
        assert_eq!((card.card.x, card.card.width), (300 + 48, 400 - 96));
    }
}

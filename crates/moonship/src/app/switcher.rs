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
    pub const FOOTER: f64 = 32.0;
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
    pub commands: bool,
    scroll: f64,
    chosen: usize,
}

impl Switcher {
    pub fn commands() -> Self {
        Self { commands: true, ..Self::default() }
    }

    pub fn scroll(&mut self, dy: f64, precise: bool, count: usize) {
        self.scroll -= if precise { dy / size::ROW } else { dy };
        let step = self.scroll.trunc();
        self.scroll -= step;
        self.step(step as isize, count);
    }

    pub fn helpers(parent: u32) -> Self {
        Self { parent: Some(parent), ..Self::default() }
    }

    /// What is typed is now `text`: the first match is chosen.
    pub fn set_text(&mut self, text: String) {
        self.text = text;
        self.chosen = 0;
        self.scroll = 0.0;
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
    total: usize,
    footer: i32,
    scale: f64,
    pub helpers: bool,
    pub commands: bool,
}

impl Card {
    /// The card over a Main area at `main`, `scale` pixels to a point,
    /// showing of `matches` those around the one `chosen`.
    pub fn new(main: Rect, scale: f64, matches: &[u32], chosen: usize) -> Card {
        let px = |points: f64| (points * scale).round() as i32;
        let width = px(size::WIDTH).min(main.width - 2 * px(size::MARGIN)).max(0);
        let (x, y) = (main.x + (main.width - width) / 2, main.y + px(size::TOP));
        let field = Rect { x, y, width, height: px(size::FIELD) };
        let room = main.height - px(size::TOP + size::FIELD + size::LIST_PAD * 2.0 + 12.0);
        let footer = if room >= px(size::FOOTER + size::ROW * 2.0) && width >= px(250.0) { px(size::FOOTER) } else { 0 };
        let capacity = ((room - footer) / px(size::ROW + size::ROW_GAP).max(1)).clamp(1, size::ROWS as i32) as usize;
        let shown = matches.len().clamp(1, capacity);
        let first = chosen.saturating_sub(capacity - 1).min(matches.len().saturating_sub(shown));
        let (left, top) = (x + px(size::LIST_PAD), y + px(size::FIELD) + px(size::LIST_PAD));
        let row = |i: usize| Rect { x: left, y: top + i as i32 * (px(size::ROW) + px(size::ROW_GAP)), width: width - 2 * px(size::LIST_PAD), height: px(size::ROW) };
        let rows: Vec<(u32, Rect)> = matches.iter().skip(first).take(shown).enumerate().map(|(i, &id)| (id, row(i))).collect();
        let height = px(size::FIELD) + 2 * px(size::LIST_PAD) + shown as i32 * px(size::ROW) + (shown as i32 - 1) * px(size::ROW_GAP);
        Card { card: Rect { x, y, width, height: height + footer }, field, rows, first, total: matches.len(), footer, scale, helpers: false, commands: false }
    }

    pub fn page_size(&self) -> isize {
        self.rows.len() as isize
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
            true => marks.push(label(Cow::Borrowed(if self.commands { "Search commands" } else if self.helpers { "Go to a Helper" } else { PROMPT }), chrome.secondary)),
            false => marks.push(label(text, chrome.label)),
        }
        let [r, g, b] = theme.cursor;
        marks.push(card::filled(self.caret(width), 0.0, self.scale, [r, g, b, 0xff]));
        let rule = self.px(0.5).max(1);
        marks.push(card::filled(Rect { x: self.card.x, y: self.field.y + self.field.height - rule, width: self.card.width, height: rule }, 0.0, self.scale, chrome.rule));
        if self.footer > 0 {
            let top = self.card.y + self.card.height - self.footer;
            marks.push(card::filled(Rect { x: self.card.x, y: top, width: self.card.width, height: rule }, 0.0, self.scale, chrome.rule));
            let y = top + self.footer / 2 + self.px(4.0);
            let position = self.rows.iter().position(|&(id, _)| chosen == Some(id)).map_or(0, |index| self.first + index + 1);
            let hint = if self.rows.is_empty() { "Esc  Close" }
                else if room < self.px(344.0) { "↑↓    ↩    Esc" }
                else if self.commands { "↑↓  Select      ↩  Run      Esc  Close" }
                else { "↑↓  Select      ↩  Open      Esc  Close" };
            let count = self.px(78.0);
            marks.push(Mark::Label { text: Cow::Borrowed(hint), style: Style::Note, x, y, width: (room-count).max(0) as u16, align: Align::Start, color: chrome.secondary });
            marks.push(Mark::Label { text: Cow::Owned(format!("{position} / {}", self.total)), style: Style::Note, x: x+room-count, y, width: count as u16, align: Align::End, color: chrome.secondary });
        }
        if self.rows.is_empty() {
            let at = Rect { x: self.card.x, y: self.field.y + self.field.height + self.px(size::LIST_PAD), width: self.card.width, height: self.px(size::ROW) };
            marks.push(Mark::Label { text: Cow::Borrowed(if self.commands { "No matching command" } else { NONE }), style: Style::Title, x: at.x, y: at.y + self.px(size::ROW / 2.0 + 4.5), width: at.width.max(0) as u16, align: Align::Center, color: chrome.secondary });
            return;
        }
        for &(id, rect) in &self.rows {
            if self.commands {
                if let Some(action) = actions().find(|a| a.id == id) {
                    self.action_row(action, rect, Some(id) == chosen, theme, marks);
                }
            } else {
                bar.choice(id, rect, Some(id) == chosen, chrome.card, theme, marks);
            }
        }
    }
}


/// Commands come from the menus so the labels and keyboard equivalents
/// stay in sync. A choice never forwards the search query to a Terminal.
struct Action {
    id: u32,
    title: &'static str,
    key: &'static str,
    flags: usize,
    menu: &'static str,
}

fn actions() -> impl Iterator<Item = Action> {
    use super::menus::{APP, Command};
    APP.into_iter().flat_map(|menu| menu.items.iter().filter_map(move |item| {
        let &desktop::window::MenuItem::Command(mut title, tag, key, flags) = item else { return None };
        match Command::numbered(tag)? {
            Command::Commands | Command::Quit | Command::ClearScrollback | Command::SecureKeyboardEntry => return None,
            command if command.browser_action().is_some() && !desktop::browser::available() => return None,
            Command::ToggleSidebar => title = "Toggle Sidebar",
            _ => {}
        }
        Some(Action { id: tag as u32, title, menu: menu.title, key, flags })
    }))
}

pub fn matching_actions(query: &str) -> Vec<u32> {
    use super::menus::Command;
    let rows: Vec<_> = actions().map(|a| {
        let aliases = match Command::numbered(a.id as isize) {
            Some(Command::Browser) => "chromium chrome web split panel",
            Some(Command::BrowserTab) => "chromium web open link url",
            Some(Command::Computers) => "bridge remote ssh connect network machines",
            Some(Command::MarkupBrowser) => "annotate feedback capture draw",
            Some(Command::RestoreBrowser) => "recover session group",
            Some(Command::NewPaneBelow) => "split bottom horizontal",
            Some(Command::NewPaneRight) => "split side vertical",
            Some(Command::SetUpAgents) => "skill install codex claude",
            Some(Command::GoToTerminal) => "switch search",
            Some(Command::Settings) => "preferences theme font",
            _ => "",
        };
        (a.id, a.title, a.menu, format!("{} {aliases}", a.key))
    }).collect();
    let mut matches = rank(query, rows.iter().map(|&(id, title, menu, ref keys)| (id, title, menu, keys.as_str())));
    if query.trim().is_empty() {
        let first = [Command::GoToTerminal, Command::NewTerminal, Command::NewHelper, Command::Browser,
                     Command::NewPaneRight, Command::NewPaneBelow, Command::ShowWaitingAgent, Command::Settings];
        matches.sort_by_key(|&id| first.iter().position(|&cmd| cmd as u32 == id).unwrap_or(first.len()));
    }
    matches
}

impl Action {
    #[cfg(target_os = "linux")]
    fn shortcut(&self) -> String {
        desktop::window::shortcut_label(self.key, self.flags)
    }

    #[cfg(target_os = "macos")]
    fn shortcut(&self) -> String {
        use desktop::window::modifiers::{COMMAND, CONTROL, OPTION, SHIFT};
        if self.key.is_empty() { return String::new(); }
        let mut text = String::new();
        for (mask, name) in [(CONTROL,"⌃"),(OPTION,"⌥"),(SHIFT,"⇧"),(COMMAND,"⌘")] {
            if self.flags & mask != 0 { text.push_str(name); }
        }
        text.push_str(match self.key {
            "\t" | "\u{19}" => "⇥",
            "\r" => "↩",
            "\u{f702}" => "←",
            "\u{f703}" => "→",
            "\u{f700}" => "↑",
            "\u{f701}" => "↓",
            "\u{f729}" => "↖",
            "\u{f72b}" => "↘",
            "\u{f72c}" => "⇞",
            "\u{f72d}" => "⇟",
            key => key,
        });
        text.make_ascii_uppercase();
        text
    }
}

impl Card {
    fn action_row(&self, action: Action, rect: Rect, chosen: bool, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let px = |n| self.px(n);
        let chrome = &theme.chrome;
        if chosen {
            let [r,g,b] = chrome.status[1];
            marks.push(card::filled(rect, 8.0, self.scale, [r,g,b,34]));
        }
        let detail = if chosen { chrome.label } else { chrome.secondary };
        let shortcut = action.shortcut();
        let end = rect.x + rect.width - px(12.0);
        let label = |text, x, width: i32, style, align, color| Mark::Label {
            text, x, y: rect.y + rect.height / 2 + px(4.5), width: width.max(0) as u16, style, align, color,
        };
        let mut left = rect.x + px(12.0);
        if rect.width > px(400.0) {
            marks.push(label(Cow::Borrowed(action.menu), left, px(76.0), Style::Note, Align::Start, detail));
            left += px(84.0);
        }
        let mut right = end;
        if !shortcut.is_empty() && rect.width > px(206.0) {
            let room = px(if cfg!(target_os = "linux") { 128.0 } else { 88.0 });
            right -= room;
            marks.push(label(Cow::Owned(shortcut), right, room, Style::Note, Align::End, detail));
        }
        marks.push(label(Cow::Borrowed(action.title), left, right-left, Style::Entry, Align::Start, chrome.label));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_search_uses_real_menu_tags_and_shortcuts() {
        use super::super::menus::Command;
        let results = matching_actions("pane below");
        assert_eq!(results[0], Command::NewPaneBelow as u32);
        assert_eq!(
            actions().find(|a| a.id == results[0]).unwrap().shortcut(),
            if cfg!(target_os = "linux") { "Ctrl+Alt+Shift+D" } else { "⇧⌘D" }
        );
        assert!(!matching_actions("").contains(&(Command::Quit as u32)));
        assert_eq!(matching_actions("rename term")[0], Command::RenameTerminal as u32);
        assert_eq!(matching_actions("split right")[0], Command::NewPaneRight as u32);
        assert_eq!(matching_actions("skill")[0], Command::SetUpAgents as u32);
        assert_eq!(matching_actions("preferences")[0], Command::Settings as u32);
    }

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

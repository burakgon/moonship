//! The switcher: ⌘P's card over the Main area, where the user types to
//! find a Terminal or reopen a saved workspace on any connected computer.

mod launcher;
pub(super) use launcher::{Launcher,Open};
mod ports;
mod servers;
mod terminals;

use super::forwards::Port;
pub(super) use ports::{Local, Menu, PortAction};

use super::connection::Connection;
use std::borrow::Cow;
use std::cell::OnceCell;
use std::sync::Arc;
pub(super) use terminals::{Destination, Jump};

use super::card;
use super::glyphs::Style;
use super::renderer::{Align, Mark};
use super::sidebar::{Bar, Rect};
use super::text_field::{Place, Shown, TextField};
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
    pub const PAD: f64 = 18.0;
    pub const CARET: (f64, f64) = (1.5, 19.0);
    /// The list under it: its padding, and its rows' as the Sidebar's are.
    pub const LIST_PAD: f64 = 6.0;
    pub const ROW: f64 = 36.0;
    pub const TERMINAL_ROW: f64 = 48.;
    pub const ROW_GAP: f64 = 2.0;
    /// The most rows shown at once: more scroll with the one chosen.
    pub const ROWS: usize = 8;
    pub const FOOTER: f64 = 32.0;
}

/// What the field says with nothing typed, and the list with nothing found.
const PROMPT: &str = "Find a terminal or project";
const NONE: &str = "No matching terminal or project";

/// The switcher's state: what is typed, and which of what it matches is
/// chosen, counted from the first.
#[derive(Default)]
pub struct Switcher {
    pub(super) launcher:Option<Box<Launcher>>,
    terminals: Vec<Jump>,
    servers: Option<servers::Servers>,
    ports: Option<Vec<Port>>,
    pub(super) details: Option<Menu>,
    pub(super) link: Option<(u16, String)>,
    unread: bool,
    filtered: OnceCell<Arc<[u32]>>,
    pub text: TextField,
    pub parent: Option<u32>,
    pub commands: bool,
    scroll: f64,
    chosen: usize,
}

impl Switcher {
    pub fn terminals(terminals: Vec<Jump>) -> Self {
        Self {
            terminals,
            ..Self::default()
        }
    }

    pub fn unread(terminals: Vec<Jump>) -> Self {
        Self {
            terminals,
            unread: true,
            ..Self::default()
        }
    }

    pub fn targets(&self) -> Arc<[u32]> {
        if let Some(menu) = &self.details {
            return menu.actions().into();
        }
        self.filtered
            .get_or_init(|| {
                if let Some(launch)=&self.launcher {
                    (0..launch.choices.len() as u32).collect()
                }else if let Some(servers) = &self.servers {
                    if let Some((port, _)) = &self.link {
                        servers.match_port(*port).into()
                    } else {
                        servers.matches(&self.text.value).into()
                    }
                } else if let Some(rows) = &self.ports {
                    ports::matches(rows, &self.text.value).into()
                } else {
                    Jump::rank(&self.terminals, &self.text.value).into()
                }
            })
            .clone()
    }

    pub fn target(&self, index: u32) -> Option<&Jump> {
        self.terminals.get(index as usize)
    }

    pub fn servers(
        route: Connection,
        unavailable: Option<&'static str>,
        wake: impl FnOnce() + Send + 'static,
    ) -> Self {
        Self {
            servers: Some(servers::Servers::new(route, unavailable, wake)),
            ..Self::default()
        }
    }

    pub(super) fn ports(rows: Vec<Port>) -> Self {
        Self {
            ports: Some(rows),
            ..Self::default()
        }
    }
    pub(super) fn has_ports(&self) -> bool {
        self.ports.is_some()
    }
    pub(super) fn refresh_ports(&mut self, rows: Vec<Port>) {
        if self.has_ports() {
            self.ports = Some(rows);
            self.filtered.take();
        }
    }
    pub(super) fn port(&self, index: u32) -> Option<&Port> {
        self.ports.as_ref()?.get(index as usize)
    }

    pub(super) fn source(&self, index: u32) -> Option<(&Connection, crate::bridge::preview::Server)> {
        let rows = self.servers.as_ref()?;
        Some((&rows.route, *rows.row(index)?))
    }

    pub(super) fn on_route(&self, route: &Connection) -> bool {
        self.servers.as_ref().is_some_and(|s| s.route.same(route))
    }

    pub(super) fn empty_services(&self)->&'static str{
        if let Some(s)=&self.servers{s.empty()}
        else if self.ports.as_ref().is_some_and(|p|p.is_empty()){"No forwarded ports"}
        else{"No matching ports"}
    }
    pub fn has_servers(&self) -> bool {
        self.servers.is_some()
    }

    pub fn can_reload_servers(&self) -> bool {
        self.details.is_none() && self.servers
            .as_ref()
            .is_some_and(servers::Servers::can_reload)
    }

    pub fn refresh_servers(&mut self) -> bool {
        if self.servers.as_mut().is_some_and(servers::Servers::poll) {
            self.filtered.take();
            return true;
        }
        false
    }

    pub fn https(&self) -> bool {
        self.servers.as_ref().is_some_and(|s| s.secure)
    }

    pub fn set_https(&mut self, secure: bool) {
        if let Some(servers) = &mut self.servers {
            servers.secure = secure;
        }
    }

    pub fn server_url(&self, id: u32) -> Option<String> {
        let servers = self.servers.as_ref()?;
        Some(servers.row(id)?.url(servers.secure))
    }

    pub fn commands() -> Self {
        Self { commands: true, ..Self::default() }
    }

    pub fn scroll(&mut self, dy: f64, precise: bool, count: usize) {
        let row = if self.commands || self.parent.is_some() {
            size::ROW
        } else {
            size::TERMINAL_ROW
        };
        self.scroll -= if precise {
            dy / (row + size::ROW_GAP)
        } else {
            dy
        };
        let step = self.scroll.trunc();
        self.scroll -= step;
        self.step(step as isize, count);
    }

    pub fn helpers(parent: u32) -> Self {
        Self { parent: Some(parent), ..Self::default() }
    }

    /// What is typed is now `text`.
    pub fn set_text(&mut self, text: String) {
        self.edit(|field| {
            *field = TextField::new(text, false);
            true
        });
    }

    /// Changes what is typed, or moves in it: the first match of another
    /// text is chosen. Nothing is typed while the details show.
    pub fn edit(&mut self, change: impl FnOnce(&mut TextField) -> bool) {
        if self.details.is_some() || !change(&mut self.text) {
            return;
        }
        self.link = None;
        if let Some(launch)=&mut self.launcher{launch.filter(&self.text.value);}
        self.filtered.take();
        self.chosen = 0;
        self.scroll = 0.0;
    }

    /// Chooses the match `by` after the one chosen, or before it, among
    /// `count`, stopping at either end.
    pub fn step(&mut self, by: isize, count: usize) {
        self.choose((self.chosen as isize + by).clamp(0, count.saturating_sub(1) as isize) as usize);
    }

    /// The details view returns to the same filtered row on Escape.
    pub(super) fn enter(&mut self, mut menu: Menu) {
        menu.previous = self.chosen;
        self.chosen = 0;
        self.scroll = 0.;
        self.details = Some(menu);
    }
    pub(super) fn back(&mut self) -> bool {
        let Some(menu) = self.details.take() else {
            return false;
        };
        if self.link.is_some() {
            return false;
        }
        self.chosen = menu.previous;
        self.scroll = 0.;
        true
    }

    /// Chooses the match at `index`.
    pub fn choose(&mut self, index: usize) {
        self.chosen = index;
        if let Some(launch)=&mut self.launcher {
            launch.enter=false;
            launch.picked=launch.choices.get(index).map(|c|c.action.clone());
        }
    }

    pub fn chosen_index(&self, count: usize) -> usize {
        self.chosen.min(count.saturating_sub(1))
    }

    /// The Terminal chosen among `matches`.
    pub fn chosen(&self, matches: &[u32]) -> Option<u32> {
        matches.get(self.chosen_index(matches.len())).copied()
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
    pub unavailable: Vec<u32>,
    https: Option<bool>,
    row_height: i32,
    quick:usize,
}

impl Card {
    // A narrow window can be almost entirely sidebar. In that case
    // center the same picker over the window without moving any panes.
    pub fn area(main: Rect, window: (usize, usize), scale: f64) -> Rect {
        if main.width >= (420. * scale).round() as i32 {
            return main;
        }
        Rect {
            x: 0,
            width: window.0 as i32,
            ..main
        }
    }

    /// The card over a Main area at `main`, `scale` pixels to a point,
    /// showing of `matches` those around the one `chosen`.
    pub fn new(main: Rect, scale: f64, matches: &[u32], chosen: usize, details: bool) -> Card {
        Self::layout(main, scale, matches, chosen, details, false)
    }

    pub fn preview(main: Rect, scale: f64, matches: &[u32], chosen: usize) -> Card {
        Self::layout(main, scale, matches, chosen, true, true)
    }

    fn layout(
        main: Rect,
        scale: f64,
        matches: &[u32],
        chosen: usize,
        details: bool,
        menu: bool,
    ) -> Card {
        let px = |points: f64| (points * scale).round() as i32;
        let row_height = px(if details {
            size::TERMINAL_ROW
        } else {
            size::ROW
        });
        let margin = px(if main.width < px(390.) {
            8.
        } else {
            size::MARGIN
        });
        let width = px(size::WIDTH).min(main.width - 2 * margin).max(0);
        let x = main.x + (main.width - width) / 2;
        let short = main.height < px(275.) || (menu && main.height < px(365.));
        let field_height = px(if menu && main.height < px(204.) {
            32.
        } else if short {
            38.
        } else {
            size::FIELD
        });
        // In a compact window the title strip takes another 32pt.
        // Spend the vertical margins before hiding a forwarding action.
        let tight = menu && main.height < px(154.);
        let inset = px(if tight { 3. } else { size::LIST_PAD });
        let gap = if tight { 0 } else { px(size::ROW_GAP) };
        let edge = px(if tight { 2. } else { 6. });
        let top = if short { edge } else { px(size::TOP) };
        let field = Rect {
            x,
            y: main.y + top,
            width,
            height: field_height,
        };
        let room = main.height - top - field_height - 2 * inset - edge;
        // Preview actions should all be discoverable by pointer, even
        // in a short split. Give up hints and secondary labels first.
        let count = matches.len().max(1) as i32;
        let full = count * row_height + (count - 1) * gap;
        let row_height = if menu && room < full {
            ((room + gap) / count - gap).clamp(px(23.), row_height)
        } else {
            row_height
        };
        let footer = if room >= px(size::FOOTER) + 2 * row_height + gap
            && width >= px(250.)
            && (!menu || room >= full + px(size::FOOTER))
        {
            px(size::FOOTER)
        } else {
            0
        };
        let capacity = ((room + gap - footer) / (row_height + gap).max(1))
            .clamp(1, size::ROWS as i32) as usize;
        let shown = matches.len().clamp(1, capacity);
        let first = chosen
            .saturating_sub(capacity - 1)
            .min(matches.len().saturating_sub(shown));
        let row = |i: usize| Rect {
            x: x + px(size::LIST_PAD),
            y: field.y + field.height + inset + i as i32 * (row_height + gap),
            width: (width - 2 * px(size::LIST_PAD)).max(0),
            height: row_height,
        };
        let rows = matches
            .iter()
            .skip(first)
            .take(shown)
            .enumerate()
            .map(|(i, &id)| (id, row(i)))
            .collect();
        let height = field_height + 2 * inset + shown as i32 * (row_height + gap) - gap + footer;
        Card {
            card: Rect { height, ..field },
            field,
            rows,
            first,
            total: matches.len(),
            footer,
            scale,
            helpers: false,
            commands: false,
            unavailable: Vec::new(),
            https: None,
            row_height,
            quick:0,
        }
    }

    pub fn visible(&self) -> std::ops::Range<usize> {
        self.first..self.first + self.rows.len()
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
        self.rows.iter().position(|(_, rect)| rect.contains(x, y)).map(|i| if self.quick>0{self.rows[i].0 as usize}else{self.first+i})
    }

    /// Where the field's text starts, and the room it has.
    pub fn show_protocol(&mut self, switcher: &Switcher) {
        self.https = switcher
            .servers
            .as_ref()
            .filter(|_| switcher.details.is_none())
            .map(|s| s.secure);
    }

    fn reload_button(&self) -> Option<Rect> {
        let protocol = self.protocol_button()?;
        if self.field.width < self.px(245.) {
            return None;
        }
        let width = self.px(32.);
        Some(Rect {
            x: protocol.x - width - self.px(5.),
            width,
            ..protocol
        })
    }

    pub fn reload_at(&self, x: f64, y: f64) -> bool {
        self.reload_button().is_some_and(|r| r.contains(x, y))
    }

    fn protocol_button(&self) -> Option<Rect> {
        self.https?;
        let width = self.px(78.);
        let height = self.px(29.);
        if self.field.width < self.px(150.) {
            return None;
        }
        Some(Rect {
            x: self.field.x + self.field.width - width - self.px(9.),
            y: self.field.y + (self.field.height - height) / 2,
            width,
            height,
        })
    }

    pub fn protocol_at(&self, x: f64, y: f64) -> Option<bool> {
        self.protocol_button()
            .filter(|r| r.contains(x, y))
            .and(self.https)
            .map(|s| !s)
    }

    /// Where the field's text is.
    pub fn text(&self) -> Place {
        let (field, pad) = (self.typed_in(), self.px(size::PAD));
        Place { x: field.x + pad, room: (field.width - pad).max(0), style: Style::Heading }
    }

    /// The part of the field that is typed in, before its buttons.
    pub fn typed_in(&self) -> Rect {
        let end = self
            .reload_button()
            .or_else(|| self.protocol_button())
            .map_or(self.field.x + self.field.width - self.px(size::PAD), |r| r.x - self.px(9.));
        Rect { width: (end - self.field.x).max(0), ..self.field }
    }

    /// The caret at the start of the text.
    fn caret(&self) -> Rect {
        let (width, height) = (self.px(size::CARET.0).max(1), self.px(size::CARET.1));
        Rect { x: self.text().x, y: self.field.y + (self.field.height - height) / 2, width, height }
    }

    /// Where input methods put their candidates: by the caret of the field
    /// showing `typed`.
    pub fn cursor(&self, typed: &Shown) -> Rect {
        let caret = self.caret();
        Rect { x: caret.x + typed.caret, ..caret }
    }

    /// The card, as lines: where it is and what is typed; then each row
    /// shown, its Terminal and where, the chosen one marked.
    pub fn describe(
        &self,
        switcher: &Switcher,
        active: &Connection,
        chosen: Option<u32>,
    ) -> String {
        let mut lines = format!("switcher card {}{} text {}\n", self.card, switcher.text.describe(), switcher.text.value);
        if let (Some(servers), Some(button)) = (&switcher.servers, self.protocol_button()) {
            lines += &format!("protocol {} {button}\n", servers.scheme());
            if let Some(reload) = self.reload_button() {
                lines += &format!("reload {reload}\n");
            }
        }
        if let Some(menu) = &switcher.details {
            lines += &format!(
                "preview {} {} {}\n",
                menu.route.name(),
                menu.server.port,
                menu.feedback.unwrap_or("")
            );
            for &(id, rect) in &self.rows {
                let mark = if chosen == Some(id) { " chosen" } else { "" };
                lines += &format!("port-action {id} {rect}{mark}\n");
            }
            return lines;
        }
        if self.rows.is_empty()
            && let Some(s) = &switcher.servers
        {
            lines += &format!("server-status {}\n", s.empty());
        }
        for (id, rect) in &self.rows {
            let mark = if Some(*id) == chosen { " chosen" } else { "" };
            let available = if self.unavailable.contains(id) {
                " unavailable"
            } else {
                ""
            };
            if let Some(op)=switcher.launcher.as_ref().and_then(|l|l.choices.get(*id as usize)){
                lines+=&format!("launch {} {rect}{mark}\n",op.key);
                continue;
            }
            if let Some(port) = switcher.port(*id) {
                lines += &format!(
                    "forward {} {rect} {}:{}{mark}\n",
                    port.local,
                    port.route.name(),
                    port.server.port
                );
                continue;
            }
            let key = switcher.server_url(*id).unwrap_or_else(|| {
                switcher
                    .target(*id)
                    .map_or_else(|| id.to_string(), |t| t.label(active))
            });
            lines += &format!("choice {key} {rect}{available}{mark}\n");
            if let Some(target) = switcher.target(*id) {
                lines += &format!("jump-context {key} {rect} {}\n",target.context());
            }
        }
        lines
    }

    /// What the card draws: the field, with what is `typed` in it, or the
    /// prompt; a hairline under it; and each match shown as its row in the
    /// Sidebar is, the chosen one filled, or a note that none matches.
    pub fn marks<'a>(
        &self,
        source: (&'a Bar, &Switcher),
        theme: &Theme,
        typed: Shown,
        chosen: Option<u32>,
        marks: &mut Vec<Mark<'a>>,
    ) {
        let (bar, switcher) = source;
        let chrome = &theme.chrome;
        card::frame(self.card, self.scale, theme, marks);
        if let Some(menu) = &switcher.details {
            return self.detail_marks(menu, theme, chosen, marks);
        }
        if let (Some(servers), Some(button)) = (&switcher.servers, self.protocol_button()) {
            let mut p = card::Paint {
                marks,
                scale: self.scale,
            };
            if let Some(reload) = self.reload_button() {
                p.fill(reload, 9., card::tint(chrome.secondary, 24));
                if servers.can_reload() {
                    p.text(reload, "↻", Style::Heading, Align::Center, chrome.label);
                } else {
                    p.text(reload, "…", Style::Title, Align::Center, chrome.secondary);
                }
            }
            p.fill(button, 9., card::tint(chrome.status[1], 30));
            p.text(
                button,
                &format!("{}  ⇄", servers.scheme()),
                Style::Caption,
                Align::Center,
                chrome.label,
            );
        }
        let Place { x, room, style } = self.text();
        let base = self.field.y + self.field.height / 2 + self.px(5.);
        let label = |text, color| Mark::Label { text, style, x, y: base, width: room.max(0) as u16, align: Align::Start, color };
        let caret = self.caret();
        typed.behind(caret, self.scale, theme, marks);
        match typed.text.is_empty() {
            true => {
                let hint = if let Some(launch)=&switcher.launcher {
                    if launch.route.remote()||!desktop::browser::available(){"Search tabs, files and agents"}else{"Search tabs, files, agents or a URL"}
                }else if switcher.has_servers() {
                    if room < self.px(249.) {
                        "App or port"
                    } else {
                        "Find a server by app or port"
                    }
                } else if switcher.has_ports() {
                    "Search forwarded ports"
                } else if self.commands {
                    "Search commands"
                } else if self.helpers {
                    "Go to a Helper"
                } else if switcher.unread {
                    "Search unread terminals"
                } else if room < self.px(315.) {
                    PROMPT
                } else {
                    "Find a terminal by computer, agent, folder or status"
                };
                marks.push(label(Cow::Borrowed(hint), chrome.secondary));
            }
            false => marks.push(label(Cow::Owned(typed.text.clone()), chrome.label)),
        }
        typed.caret(caret, self.scale, theme, marks);
        let rule = self.px(0.5).max(1);
        marks.push(card::filled(Rect { x: self.card.x, y: self.field.y + self.field.height - rule, width: self.card.width, height: rule }, 0.0, self.scale, chrome.rule));
        if self.footer > 0 {
            let room = (self.field.width - 2 * self.px(size::PAD)).max(0);
            let top = self.card.y + self.card.height - self.footer;
            marks.push(card::filled(Rect { x: self.card.x, y: top, width: self.card.width, height: rule }, 0.0, self.scale, chrome.rule));
            let y = top + self.footer / 2 + self.px(4.0);
            let position = self
                .rows
                .iter()
                .position(|&(id, _)| chosen == Some(id))
                .map_or(0, |index| if self.quick>0{self.rows[index].0 as usize+1}else{self.first + index + 1});
            let hint = if switcher.has_servers() && self.rows.is_empty() && room >= self.px(270.) {
                if cfg!(target_os = "linux") {
                    "Ctrl+R  Refresh    Esc  Close"
                } else {
                    "⌘R  Refresh    Esc  Close"
                }
            } else if self.rows.is_empty() {
                "Esc  Close"
            } else if chosen.is_some_and(|index| self.unavailable.contains(&index)) {
                if room < self.px(344.) {
                    "↑↓  Select another"
                } else {
                    "Choose another terminal      Esc  Close"
                }
            } else if switcher.has_ports() && room >= self.px(344.) {
                "↑↓  Select      ↩  Manage      Esc  Close"
            } else if switcher.has_servers()
                && self.card.width >= self.px(428.)
                && switcher.servers.as_ref().is_some_and(|s| s.route.remote())
            {
                "↑↓  Select    ←→  HTTP / HTTPS    ↩  Next"
            } else if switcher.has_servers() && self.card.width >= self.px(428.) {
                "↑↓  Select    ←→  HTTP / HTTPS    ↩  Open"
            } else if room < self.px(344.0) {
                "↑↓    ↩    Esc"
            } else if self.commands {
                "↑↓  Select      ↩  Run      Esc  Close"
            } else {
                "↑↓  Select      ↩  Open      Esc  Close"
            };
            let count = self.px(78.0);
            marks.push(Mark::Label { text: Cow::Borrowed(hint), style: Style::Note, x, y, width: (room-count).max(0) as u16, align: Align::Start, color: chrome.secondary });
            marks.push(Mark::Label { text: Cow::Owned(format!("{position} / {}", self.total)), style: Style::Note, x: x+room-count, y, width: count as u16, align: Align::End, color: chrome.secondary });
        }
        if self.rows.is_empty() {
            let at = Rect {
                x: self.card.x,
                y: self.field.y + self.field.height + self.px(size::LIST_PAD),
                width: self.card.width,
                height: self.row_height,
            };
            marks.push(Mark::Label {
                text: Cow::Borrowed(if let Some(launch)=&switcher.launcher {
                    launch.empty()
                }else if let Some(servers) = &switcher.servers {
                    servers.empty()
                } else if let Some(ports) = &switcher.ports {
                    if ports.is_empty() {
                        "No forwarded ports"
                    } else {
                        "No matching ports"
                    }
                } else if self.commands {
                    "No matching command"
                } else {
                    NONE
                }),
                style: Style::Title,
                x: at.x,
                y: at.y + self.row_height / 2 + self.px(4.5),
                width: at.width.max(0) as u16,
                align: Align::Center,
                color: chrome.secondary,
            });
            return;
        }
        for &(id, rect) in &self.rows {
            if self.commands {
                if let Some(action) = actions().find(|a| a.id == id) {
                    self.action_row(action, rect, Some(id) == chosen, theme, marks);
                }
            } else if let Some(choice)=switcher.launcher.as_ref().and_then(|l|l.choices.get(id as usize)){
                let mut p=card::Paint{marks,scale:self.scale};
                if (id as usize)<self.quick{choice.button(rect,Some(id)==chosen,theme,&mut p);}
                else{choice.draw(rect,Some(id)==chosen,theme,&mut p);}
            } else if let Some(port) = switcher.port(id) {
                ports::draw_port(
                    port,
                    rect,
                    Some(id) == chosen,
                    theme,
                    &mut card::Paint {
                        marks,
                        scale: self.scale,
                    },
                );
            } else if let Some((route, row)) = switcher.source(id) {
                row.draw(
                    rect,
                    route,
                    Some(id) == chosen,
                    theme,
                    &mut card::Paint {
                        marks,
                        scale: self.scale,
                    },
                );
            } else if let Some(terminal) = switcher.target(id) {
                terminal.draw(
                    rect,
                    Some(id) == chosen,
                    !self.unavailable.contains(&id),
                    theme,
                    &mut card::Paint {
                        marks,
                        scale: self.scale,
                    },
                );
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
    APP.into_iter().flat_map(|menu| {
        menu.items.iter().filter_map(move |item| {
            let &desktop::window::MenuItem::Command(mut title, tag, key, flags) = item else {
                return None;
            };
            match Command::numbered(tag)? {
                Command::Commands
                | Command::Quit
                | Command::ClearScrollback
                | Command::SecureKeyboardEntry => return None,
                command if command.browser_action().is_some() && !desktop::browser::available() => {
                    return None;
                }
                Command::ToggleSidebar => title = "Toggle Sidebar",
                _ => {}
            }
            Some(Action {
                id: tag as u32,
                title,
                menu: menu.title,
                key,
                flags,
            })
        })
    })
}

pub fn matching_actions(query: &str) -> Vec<u32> {
    use super::menus::Command;
    let rows: Vec<_> = actions()
        .map(|a| {
            let aliases = match Command::numbered(a.id as isize) {
                Some(Command::Browser) => "chromium chrome web split panel",
                Some(Command::BrowserTab) => "chromium web open link url",
                Some(Command::DevelopmentServers) => {
                    "find local remote dev servers localhost port preview vite node python"
                }
                Some(Command::ForwardedPorts) => "manage open copy stop close port forwards remote ssh tunnels",
                Some(Command::OpenFile) => "open file quick find project source code edit lines text search recent path",
                Some(Command::Projects) => "folders workspace tree projects jobs projeler",
                Some(Command::TerminalList) => "list tree helpers sessions pin order terminals",
                Some(Command::Board) => "kanban projects board stage review tasks durum pano",
                Some(Command::Tasks) => "github tasks issues pull requests board",
                Some(Command::Bots) => "bots assistants routines local schedules recurring",
                Some(Command::WhatsNew) => "what's new whats new changelog release notes version updates yenilikler sürüm",
                Some(Command::OpenFolder) => "browse directory files project open new terminal path git",
                Some(Command::NewTask) => "new task ask an agent send message assign compose prompt question ajan sor yeni görev",
                Some(Command::AgentTab) => "new agent tab interactive tools mcp claude codex opencode pi ajan araçları yeni sekme",
                Some(Command::AgentInbox) => "agents replies reply pending questions tasks results alerts attention approval sorular yanıt bekleyen görevler",
                Some(Command::Workspaces) => "git worktree project new workspace folder branch start agent switch",
                Some(Command::Review) => "git diff changes staged unstaged files patch review hunk history commit notes compare",
                Some(Command::Direct) => "quic sharing access permissions devices settings iphone mobile wifi tailscale",
                Some(Command::PairPhone) => "direct qr pair scan ios ipad iphone mobile device",
                Some(Command::Computers) => "bridge remote ssh connect network machines",
                Some(Command::MarkupBrowser) => "annotate feedback capture draw",
                Some(Command::RestoreBrowser) => "recover session group",
                Some(Command::NewPaneBelow) => "split bottom horizontal",
                Some(Command::NewPaneRight) => "split side vertical",
                Some(Command::SetUpAgents) => "skill install codex claude",
                Some(Command::GoToTerminal) => "switch search quick open saved project workspace",
                Some(Command::Settings) => "preferences theme font",
                _ => "",
            };
            (a.id, a.title, a.menu, format!("{} {aliases}", a.key))
        })
        .collect();
    let mut matches = rank(
        query,
        rows.iter()
            .map(|&(id, title, menu, ref keys)| (id, title, menu, keys.as_str())),
    );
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
    fn server_controls_stay_separate_from_text_and_from_the_first_result() {
        for width in [190, 270, 380, 490, 780] {
            let mut card = Card::new(
                Rect {
                    width,
                    height: 380,
                    ..Rect::default()
                },
                1.,
                &[0, 1],
                0,
                true,
            );
            let switcher = Switcher::servers(Connection::default(), Some("Unavailable"), || {
                panic!("must not query the socket table")
            });
            card.show_protocol(&switcher);
            let toggle = card.protocol_button().unwrap();
            let caret = card.cursor(&Shown { caret: card.text().room, ..Shown::default() });
            let right_edge = card.reload_button().unwrap_or(toggle).x;
            assert!(caret.x + caret.width < right_edge);
            let (x, y) = (toggle.x as f64 + 1., toggle.y as f64 + 1.);
            assert_eq!(card.protocol_at(x, y), Some(true));
            assert!(!card.reload_at(x, y));
            assert_eq!(card.row_at(x, y), None);
            if let Some(reload) = card.reload_button() {
                assert!(card.reload_at(reload.x as f64 + 1., y));
                assert!(reload.x + reload.width < toggle.x);
            }
        }
    }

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

    #[test]
    fn every_picker_keeps_the_active_row_and_the_caret_inside_a_small_window() {
        let choices: Vec<_> = (0..40).collect();
        for scale in [1., 1.25, 1.5, 2., 3.] {
            let px = |n: f64| (n * scale).round() as i32;
            for (w, h) in [
                (270., 175.),
                (320., 215.),
                (480., 230.),
                (720., 185.),
                (950., 620.),
            ] {
                let (width, height) = (px(w), px(h));
                let main = Rect {
                    x: px(260.),
                    y: px(8.),
                    width: width - px(270.),
                    height: height - px(16.),
                };
                let area = Card::area(main, (width as usize, height as usize), scale);
                for details in [true, false] {
                    for current in [0, 9, 21, 39] {
                        let card = Card::new(area, scale, &choices, current, details);
                        let bounds = card.card;
                        assert!(
                            bounds.x >= 0
                                && bounds.x + bounds.width <= width
                                && bounds.width > px(218.)
                        );
                        assert!(bounds.y >= 0 && bounds.y + bounds.height <= height);
                        assert!(card.visible().contains(&current));
                        assert!(card.page_size() >= 1 && card.page_size() <= 8);
                        let caret = card.cursor(&Shown { caret: card.text().room, ..Shown::default() });
                        assert!(caret.x + caret.width <= card.field.x + card.field.width);
                        for (_, row) in card.rows {
                            assert!(
                                row.y >= card.field.y + card.field.height
                                    && row.y + row.height <= bounds.y + bounds.height - card.footer
                            );
                            assert!(
                                row.x >= bounds.x && row.x + row.width <= bounds.x + bounds.width
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn stop_forwarding_stays_clickable_below_the_compact_window_strip() {
        for scale in [1., 1.25, 1.5, 1.75, 2., 3.] {
            let px = |n: f64| (n * scale).round() as i32;
            let main = Rect {
                x: px(8.),
                y: px(32.),
                width: px(194.),
                height: px(178.) - px(32.) - px(8.),
            };
            let area = Card::area(main, (px(210.) as usize, px(178.) as usize), scale);
            let card = Card::preview(area, scale, &[0, 1, 2, 3], 0);
            assert_eq!(card.visible(), 0..4, "scale {scale}");
            assert!(card.card.y + card.card.height <= main.y + main.height);
            let mut bottom = card.field.y + card.field.height;
            for (_, row) in card.rows {
                assert!(row.height >= px(23.) && row.y >= bottom);
                bottom = row.y + row.height;
            }
        }
    }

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
        let card = Card::new(main, 1.0, &matches, 0, false);
        assert_eq!(card.rows.len(), 8);
        assert_eq!(card.rows[0].0, 1);
        let card = Card::new(main, 1.0, &matches, 10, false);
        assert_eq!(card.rows.first().unwrap().0, 4);
        assert_eq!(card.rows.last().unwrap().0, 11, "the chosen row is the last shown");
        assert_eq!(card.row_at(f64::from(card.rows[0].1.x + 1), f64::from(card.rows[0].1.y + 1)), Some(3));
        // Centered, under the Main area's top, and no wider than allowed.
        assert_eq!(card.card.width, 540);
        assert_eq!(card.card.x, (1200 - 540) / 2);
        assert_eq!(card.card.y, 56);
        // On a narrow screen leave more of the width for the query.
        let card = Card::new(
            Rect {
                x: 300,
                y: 10,
                width: 400,
                height: 600,
            },
            2.0,
            &matches,
            0,
            false,
        );
        assert_eq!((card.card.x, card.card.width), (300 + 16, 400 - 32));
    }
}

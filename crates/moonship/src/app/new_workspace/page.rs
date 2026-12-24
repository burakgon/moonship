//! The page new work starts on, in the window's main area: over it the
//! project, whose name opens the menu of projects; the card that asks what,
//! who and where; what stands in the way or is worth knowing, under it; and
//! the project's conversations to go on with. A new branch's name opens the
//! card of its details over what is under the card. Low, the conversations
//! give way first; what still does not fit scrolls. Nothing is cut.
use super::*;
use super::card::Card;
use crate::app::{
    conversations::Conversation,
    look::{self as the},
    talk,
    theme::scale as size,
};

/// The column's widest, the room kept beside it, and the least kept over
/// and under what it shows, in points.
const COLUMN: f64 = 660.;
const SIDE: f64 = 28.;
const MARGIN: f64 = 16.;
/// How far down the middle of the card stands where there is room, as it is
/// with nothing written: so much of the main area; a little lower where the
/// computer has no project yet, and nothing is under it. What is written
/// grows down from there: the conversations under it give way, and the
/// heading rises only once none is left and the page still does not fit.
pub(super) const MIDDLE: f64 = 0.41;
const MIDDLE_ALONE: f64 = 0.46;
/// The heading's row, and what parts it from the card.
const LEAD: f64 = 40.;
const LEAD_GAP: f64 = 14.;
/// The project's tile and its corners, and what parts it from the name.
const TILE: f64 = 32.;
const TILE_ROUND: f64 = 9.;
const TILE_GAP: f64 = 12.;
/// What is said under the card: what parts it from the card, a line of it,
/// its sign and what parts the two.
const NOTE_GAP: f64 = 10.;
const NOTE: f64 = 19.;
const SIGN: f64 = 14.;
const SIGN_GAP: f64 = 8.;
/// The conversations: what parts them from what is over them, their
/// heading, and each one's row; three at most.
const RECENT_GAP: f64 = 26.;
const HEAD: f64 = 28.;
const RECENT: f64 = 36.;
const RECENT_MOST: usize = 3;
/// The card of a branch's details: what parts it from the card over it, and
/// its widest.
const CARD_GAP: f64 = 7.;
const CARD_WIDE: f64 = 470.;
/// What parts the menu of "@" from the words over it.
const MENU_GAP: f64 = 22.;
/// The corners of the card the Main area shows, as the Sidebar draws it.
const CORNER: f64 = 12.;
/// What the heading says where there is no project.
pub(super) const HEADING: &str = "New Work";

/// What the heading's link says, with the keys of Resume a Conversation.
fn all() -> String {
    crate::app::shortcuts::hint("All Conversations", crate::app::menus::Command::ResumeConversation).replace(['(', ')'], "")
}

/// What the page says under its card where the computer has no project yet:
/// the key that opens a Terminal, as the menus give it on this computer.
pub(super) fn shell_says() -> String {
    let key = crate::app::shortcuts::label(crate::app::menus::Command::NewTerminal);
    if key.is_empty() { "New Tab opens a Terminal in your home folder".into() } else { format!("{key} opens a Terminal in your home folder") }
}

/// Where the page is, in pixels: the window, the main area the page fills,
/// and its scale.
#[derive(Clone, Copy, Debug)]
pub struct Room {
    pub size: (usize, usize),
    pub area: Rect,
    pub scale: f64,
    /// Whether the page has the keys: not while a picker stands over it.
    pub keys: bool,
}

/// Where each part of the page is, in pixels.
pub(super) struct Form {
    pub area: Rect,
    /// The heading, and the part of it that opens the menu of projects.
    pub lead: Rect,
    pub project: Option<Rect>,
    /// The computer beside it, where that is another: as much as has room.
    pub on: Option<(Rect, String)>,
    pub card: Card,
    /// The menu of "@" and its rows, over the card.
    pub menu: Option<(Rect, Vec<Rect>)>,
    /// The card of a branch's details, under the card.
    pub options: Option<super::options::Opts>,
    /// What is said under the card, in its lines.
    pub note: Option<(Rect, Vec<String>)>,
    pub recent: Option<Recent>,
    /// How much further it can scroll, and how far it is.
    pub most: i32,
}

/// The conversations' heading, its link to all of them, and their rows: a
/// press on one resumes it.
pub(super) struct Recent {
    pub heading: Rect,
    pub all: Rect,
    pub rows: Vec<Rect>,
}

impl NewWorkspace {
    /// The conversations of the project's folders on its computer, the
    /// newest first: three at most.
    pub(super) fn recent(&self, bar: &Bar) -> Vec<&Conversation> {
        let Some(source) = &self.source else { return vec![] };
        let mut folders: Vec<&str> = bar.projects.saved().filter(|ws| ws.root == source.root).flat_map(|ws| bar.projects.held_in(ws)).collect();
        folders.push(&source.root);
        let here = |folder: &str| folders.iter().any(|here| folder == *here || folder.strip_prefix(here).is_some_and(|rest| rest.starts_with('/')));
        let mut rows: Vec<&Conversation> = self.recent.rows.iter().filter(|c| here(&c.folder)).collect();
        rows.sort_by_key(|c| std::cmp::Reverse(c.used));
        rows.truncate(RECENT_MOST);
        rows
    }

    /// What the heading says: the project.
    pub(super) fn heading(&self) -> String {
        self.source.as_ref().map_or_else(|| HEADING.into(), |source| visible(&source.project))
    }

    /// The computer the project is on, where it is another: `on studio`.
    fn heading_on(&self) -> Option<String> {
        (self.source.is_some() && self.connection.remote()).then(|| format!("on {}", self.computer()))
    }

    pub(super) fn form(&self, bar: &Bar, room: Room) -> Form {
        let (area, scale) = (room.area, room.scale);
        let px = |n: f64| (n * scale).round() as i32;
        let high = f64::from(area.height) / scale;
        let wide = (f64::from(area.width) / scale - 2. * SIDE).clamp(120., COLUMN);
        let column = Rect { x: area.x + (area.width - px(wide)) / 2, y: area.y, width: px(wide), height: area.height };
        let card_high = f64::from(self.lay_card(bar, column, 0, scale).rect.height) / scale;
        // Under it, where there is any: what stands in the way or is worth
        // knowing, on as many lines as it takes.
        let note = self.note(bar).map(|note| {
            let sign = if note.sign.is_some() { SIGN + SIGN_GAP } else { 0. };
            super::card::wrapped(Style::Quiet, &note.says, px(wide - 8. - sign), scale)
        });
        let row = note.as_ref().map_or(0., |lines| NOTE_GAP + NOTE * lines.len() as f64);
        let recent = |n: usize| if n == 0 { 0. } else { RECENT_GAP + HEAD + n as f64 * RECENT };
        let whole = LEAD + LEAD_GAP + card_high + row;
        let middle = if self.source.is_some() { MIDDLE } else { MIDDLE_ALONE };
        let anchor = (high * middle - (LEAD + LEAD_GAP + super::card::EMPTY / 2.)).max(MARGIN);
        // Low, the conversations give way first, the last of them first.
        let mut shown = self.recent(bar).len();
        while shown > 0 && anchor + whole + recent(shown) > high - MARGIN {
            shown -= 1;
        }
        let total = whole + recent(shown);
        // Lower still, the heading rises as far as the margin.
        let mut top = anchor;
        if top + total > high - MARGIN {
            top = (high - MARGIN - total).max(MARGIN);
        }
        // The card of the details stands over what is under the card, and
        // moves nothing: the page scrolls as far as its foot where it goes
        // further.
        let unfolded = self.unfolded();
        let details_wide = px(CARD_WIDE).min(area.width - 2 * px(MARGIN)).max(0);
        let details_high = if unfolded { f64::from(self.lay_options(Rect { width: details_wide, ..Rect::default() }, 0, scale).1) / scale } else { 0. };
        let reach = if unfolded { LEAD + LEAD_GAP + card_high + CARD_GAP + details_high } else { 0. };
        let most = px((top + total.max(reach) + MARGIN - high).max(0.));
        let shift = px(self.scrolled).clamp(0, most);
        let y = area.y + px(top) - shift;
        // The heading: the project's tile and name, and the arrow that says
        // there are others: a window of its own has that project alone.
        let lead = Rect { y, height: px(LEAD), ..column };
        let tile = if self.source.is_some() { TILE + TILE_GAP } else { 0. };
        let name = 4. + tile + Style::Display.wide(&self.heading());
        // The computer gives way to the project's name, as far as a third of
        // the line.
        let beside = self.heading_on().map_or(0., |on| (10. + Style::Body.wide(&on)).min(wide / 3.));
        let project = (bar.whole() && (self.source.is_some() || bar.projects.mains().next().is_some())).then(|| Rect { width: px((name + 9. + 14. + 8.).min(wide - beside).max(60.)), ..lead });
        let on = self.heading_on().map(|on| {
            let x = lead.x + project.map_or_else(|| px((name + 8.).min(wide - beside)), |project| project.width) + px(2.);
            let at = Rect { x, y: lead.y + px(1.), width: lead.x + lead.width - x, height: lead.height };
            // Cut in the name itself: as one long word it would go whole,
            // and "on…" says nothing.
            (at, crate::app::page::cut(Style::Body, &on, at.width, scale))
        });
        let card = self.lay_card(bar, column, y + px(LEAD + LEAD_GAP), scale);
        let foot = card.rect.y + card.rect.height;
        // The details hang from the card's right end, in the main area.
        let options = unfolded.then(|| {
            let x = (card.rect.x + card.rect.width - details_wide).max(area.x + px(MARGIN));
            self.lay_options(Rect { x, y: 0, width: details_wide, height: 0 }, foot + px(CARD_GAP), scale).0
        });
        let menu = self.composer.menu.as_ref().map(|menu| self.lay_menu(menu, &card, area, scale));
        let note = note.map(|lines| (Rect { x: column.x + px(4.), y: foot + px(NOTE_GAP), width: column.width - px(8.), height: px(NOTE * lines.len() as f64) }, lines));
        let below = foot + px(row);
        let recent = (shown > 0).then(|| {
            let heading = Rect { x: column.x + px(4.), y: below + px(RECENT_GAP), width: column.width - px(8.), height: px(HEAD) };
            let all = px(Style::Tab.wide(&all())) + 2;
            let all = Rect { x: heading.x + heading.width - all, width: all, ..heading };
            let rows = (0..shown).map(|n| Rect { x: column.x, y: heading.y + px(HEAD + RECENT * n as f64), width: column.width, height: px(RECENT) }).collect();
            Recent { heading, all, rows }
        });
        Form { area, lead, project, on, card, menu, options, note, recent, most }
    }

    /// Where the menu of "@" stands, as wide as the card: under the words
    /// written, over the buttons and the halves, none of them cut in two;
    /// over the words where the window ends before it would.
    fn lay_menu(&self, menu: &Menu, card: &Card, area: Rect, scale: f64) -> (Rect, Vec<Rect>) {
        let margin = (MARGIN * scale).round() as i32;
        let (scale, _size) = talk::grown(scale);
        let px = |n: f64| (n * scale).round() as i32;
        let (_, high) = composer::menu_size(menu, card.rect.width, scale);
        let under = (card.words.y + px(card.rows * super::card::ROW + MENU_GAP)).min(card.plus.y).min(card.start.y);
        let over = card.words.y - px(8.) - high;
        let y = if under + high <= area.y + area.height - margin || over < area.y + margin { under } else { over };
        let r = Rect { y, height: high, ..card.rect };
        let rows = (0..menu.items.len()).map(|n| Rect { x: r.x + px(6.), y: r.y + px(6. + 30. * n as f64), width: r.width - px(12.), height: px(30.) }).collect();
        (r, rows)
    }

    /// Whether the card of the branch's details is open: only where there
    /// is to be one.
    pub(super) fn unfolded(&self) -> bool {
        self.options && self.source.is_some() && self.branching() && self.place.branches()
    }

    /// Scrolls the page as far as it takes for the foot of the card to be
    /// in sight, with Start: as what is written or the files grow.
    pub(super) fn keep_in_view(&mut self, bar: &Bar, room: Room) {
        let form = self.form(bar, room);
        let px = |n: f64| (n * room.scale).round() as i32;
        let foot = form.card.rect.y + form.card.rect.height;
        let floor = form.area.y + form.area.height - px(MARGIN);
        if foot > floor {
            self.scrolled = ((self.scrolled * room.scale + f64::from(foot - floor)) / room.scale).min(f64::from(form.most) / room.scale);
        }
    }

    /// Scrolls the page as far as it takes for the details to be in sight,
    /// as they open: never so far that what opened them goes.
    pub(super) fn keep_card_in_view(&mut self, bar: &Bar, room: Room) {
        let form = self.form(bar, room);
        let Some(opts) = &form.options else { return };
        let line = form.card.halves.last().map_or(form.card.start.y, |half| half.rect.y);
        let px = |n: f64| (n * room.scale).round() as i32;
        let floor = form.area.y + form.area.height - px(MARGIN);
        let by = (opts.frame.y + opts.frame.height - floor).min(line - form.area.y - px(MARGIN));
        if by > 0 {
            self.scrolled = ((self.scrolled * room.scale + f64::from(by)) / room.scale).min(f64::from(form.most) / room.scale);
        }
    }

    /// The part at a pixel.
    pub(super) fn at(&self, form: &Form, x: f64, y: f64) -> Option<Part> {
        if !form.area.contains(x, y) {
            return None;
        }
        // The details lie over what is under them.
        if let Some(opts) = form.options.as_ref().filter(|opts| opts.frame.contains(x, y)) {
            if let Some(part) = opts.rows.as_ref().and_then(|rows| rows.at(x, y)) {
                return Some(part);
            }
            let fields = [(Part::From, opts.from), (Part::Name, Some(opts.name)), (Part::Branch, opts.branch), (Part::Default, opts.tick), (Part::Settings, opts.link)];
            return fields.into_iter().find(|(_, r)| r.is_some_and(|r| r.contains(x, y))).map(|(part, _)| part);
        }
        let card = &form.card;
        if let Some(n) = card.unfile.iter().position(|r| r.contains(x, y)) {
            return Some(Part::Unfile(n));
        }
        // While it listens, its strip lies over the line.
        let covered = crate::app::voice::covers(self.composer.editor.heard.is_some());
        let forms = card.forms.as_ref().map(|(_, each)| *each);
        let line = [
            (Part::Plus, Some(card.plus)),
            (Part::Agent, Some(card.agent)),
            (Part::Form(true), forms.map(|each| each[0])),
            (Part::Form(false), forms.map(|each| each[1])),
        ];
        let found = |parts: &[(Part, Option<Rect>)]| parts.iter().find(|(_, r)| r.is_some_and(|r| r.contains(x, y))).map(|(part, _)| *part);
        if let Some(part) = found(&line).filter(|_| !covered) {
            return Some(part);
        }
        if let Some(part) = found(&[(Part::Start, Some(card.start)), (Part::Project, form.project), (Part::Words, Some(card.words))]) {
            return Some(part);
        }
        if let Some(laid) = card.halves.iter().find(|laid| laid.rect.contains(x, y)) {
            if laid.clear.is_some_and(|r| r.contains(x, y)) {
                return Some(Part::Clear);
            }
            if laid.details.is_some_and(|r| r.contains(x, y)) {
                return Some(Part::Details);
            }
            // One that stands alone is no choice: only the folder still to
            // be chosen is pressed.
            return (!laid.half.alone || laid.half.part == Part::Choose).then_some(laid.half.part);
        }
        form.recent.as_ref().and_then(|recent| {
            if recent.all.contains(x, y) {
                return Some(Part::All);
            }
            recent.rows.iter().position(|row| row.contains(x, y)).map(Part::Resume)
        })
    }

    /// Whether a pixel is beside the card of the details, where it is open:
    /// neither on it nor on what opens it.
    pub(super) fn beside_card(form: &Form, x: f64, y: f64) -> bool {
        form.options.as_ref().is_some_and(|opts| !opts.frame.contains(x, y) && !form.card.halves.iter().any(|half| half.details.is_some_and(|r| r.contains(x, y))))
    }

    /// Draws the page over what is in front; tells where the caret is.
    pub fn draw(&self, bar: &Bar, room: Room, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let scale = room.scale;
        let c = &theme.chrome;
        let form = self.form(bar, room);
        let mut p = Paint { marks, scale };
        // The card's own ground, its corners at the bottom round.
        let area = form.area;
        let corner = p.px(CORNER + 2.);
        p.fill(Rect { height: corner.min(area.height), ..area }, 0., tint(theme.background, 0xff));
        p.fill(area, CORNER, tint(theme.background, 0xff));
        // What scrolls stays in the Main area.
        p.marks.push(Mark::Clip(Some(area)));
        self.draw_heading(&mut p, bar, theme, &form, room.keys);
        let caret = self.draw_card(&mut p, theme, &form.card, room.keys);
        if let (Some((r, lines)), Some(note)) = (&form.note, self.note(bar)) {
            let ink = if note.wrong { theme.status_label("blocked") } else { c.secondary };
            let mut x = r.x;
            if let Some(sign) = note.sign {
                p.sized(Rect { x, width: p.px(SIGN), height: p.px(NOTE), ..*r }, sign, SIGN, ink);
                x += p.px(SIGN + SIGN_GAP);
            }
            for (n, line) in lines.iter().enumerate() {
                let y = r.y + p.px(NOTE * n as f64);
                p.text(Rect { x, y, width: r.x + r.width - x + 1, height: p.px(NOTE) }, line, Style::Quiet, Align::Start, ink);
            }
        }
        // The conversations to go on with: the one under the pointer is
        // lit, and a press on it resumes it.
        if let Some(recent) = &form.recent {
            p.text(Rect { width: recent.all.x - recent.heading.x, ..recent.heading }, "Recent", Style::Tab, Align::Start, c.secondary);
            let ink = if self.hover == Some(Part::All) { c.label } else { c.secondary };
            p.text(recent.all, &all(), Style::Tab, Align::End, ink);
            let now = crate::app::new_tab::now();
            for (n, (row, conversation)) in recent.rows.iter().zip(self.recent(bar)).enumerate() {
                if self.hover == Some(Part::Resume(n)) {
                    p.fill(*row, TILE_ROUND, theme.over());
                }
                p.sized(Rect { x: row.x + p.px(4.), width: p.px(16.), ..*row }, Icon::agent(&conversation.agent), 15., c.secondary);
                let when = when(bar, conversation, now);
                let right = row.x + row.width - p.px(4.);
                let when_width = p.px(Style::Entry.wide(&when)) + 2;
                p.text(Rect { x: right - when_width, width: when_width, ..*row }, &when, Style::Entry, Align::End, c.secondary);
                let x = row.x + p.px(4. + 16. + 11.);
                p.text(Rect { x, width: right - when_width - p.px(12.) - x, ..*row }, &visible(&conversation.title), Style::Quiet, Align::Start, c.label);
            }
        }
        // The details over what is under the card, and the menu of "@" over
        // the card.
        let mut field = None;
        if let Some(opts) = &form.options {
            field = self.draw_options(&mut p, theme, opts, area, room.keys);
        }
        if let (Some(menu), Some((r, _))) = (&self.composer.menu, form.menu) {
            let (scale, _size) = talk::grown(scale);
            composer::paint_menu_in(&mut Paint { marks: p.marks, scale }, theme, menu, r, &self.menu_none());
        }
        p.marks.push(Mark::Clip(None));
        // Start from, hanging under its select.
        if self.branches.is_some() {
            return self.draw_from(room, theme, p.marks);
        }
        field.or(caret)
    }

    /// The heading: the project's tile, its name with the arrow of the menu
    /// of projects, and the computer it is on where that is another.
    fn draw_heading(&self, p: &mut Paint<'_, '_>, bar: &Bar, theme: &Theme, form: &Form, keys: bool) {
        let c = &theme.chrome;
        let lead = form.lead;
        let mut x = lead.x + p.px(4.);
        if let Some(r) = form.project {
            if the::lit(r, self.hover == Some(Part::Project)) || self.held == Some(Part::Project) {
                p.fill(r, size::GROUP, theme.over());
            }
            if keys && self.focus == Part::Project {
                the::ring(p, r, size::GROUP, theme);
            }
        }
        if let Some(source) = &self.source {
            let (letters, hue) = bar.tile(&source.root, &source.project);
            let (ink, under) = theme.hue(hue);
            let side = p.px(TILE);
            let tile = Rect { x, y: lead.y + (lead.height - side) / 2, width: side, height: side };
            p.fill(tile, TILE_ROUND, under);
            p.text(tile, &letters, Style::Heading, Align::Center, ink);
            x += side + p.px(TILE_GAP);
        }
        // The name as far as the arrow: the gap before it takes what its
        // pixels round up to. With none it goes as far as its computer's.
        let end = match (form.project, &form.on) {
            (Some(r), _) => r.x + r.width - p.px(8. + 14. + 9.) + p.px(4.),
            (None, Some((on, _))) => on.x - p.px(9.),
            (None, None) => lead.x + lead.width,
        };
        p.text(Rect { x, width: end - x, ..lead }, &self.heading(), Style::Display, Align::Start, c.label);
        if let Some(r) = form.project {
            let arrow = Rect { x: r.x + r.width - p.px(8. + 14.), width: p.px(14.), ..r };
            p.sized(Rect { y: arrow.y + p.px(1.), ..arrow }, Icon::Down, 14., c.secondary);
        }
        if let Some((at, on)) = &form.on {
            p.text(*at, on, Style::Body, Align::Start, c.secondary);
        }
    }

    pub fn describe(&self, bar: &Bar, room: Room) -> String {
        let mut out = String::new();
        if let Some(from) = self.describe_from(room) {
            return from;
        }
        let form = self.form(bar, room);
        let reading = if matches!(self.known, Known::Reading(_)) { " reading" } else { "" };
        let _ = writeln!(out, "new-workspace page {}{reading}", form.area);
        let _ = writeln!(out, "new-lead page {} {}{}", form.lead, self.heading(), form.on.as_ref().map(|(_, on)| format!(" {on}")).unwrap_or_default());
        if let Some(r) = form.project {
            let _ = writeln!(out, "chip project {r}{} {}", if self.focus == Part::Project { " focus" } else { "" }, self.heading());
        }
        self.describe_card(&mut out, &form.card, room.keys);
        if let (Some(menu), Some((r, rows))) = (&self.composer.menu, &form.menu) {
            for (n, ((name, aside, _), row)) in menu.items.iter().zip(rows).enumerate() {
                let _ = writeln!(out, "new-menu {n} {row} {name}{}", if aside.is_empty() { String::new() } else { format!(" | {aside}") });
                if n == menu.chosen {
                    let _ = writeln!(out, "new-menu-chosen {n} {row}");
                }
            }
            if menu.items.is_empty() {
                let _ = writeln!(out, "new-menu-none page {r} {}", self.menu_none());
            }
        }
        if let Some(opts) = &form.options {
            self.describe_options(&mut out, opts);
        }
        if let (Some((r, _)), Some(note)) = (&form.note, self.note(bar)) {
            let _ = match note.says == shell_says() {
                true => writeln!(out, "new-shell page {r} {}", note.says),
                false => writeln!(out, "new-note {} {r} {}", if note.wrong { "wrong" } else { "plain" }, note.says),
            };
        }
        if let Some(recent) = &form.recent {
            let _ = writeln!(out, "new-recent-heading page {} Recent", recent.heading);
            let _ = writeln!(out, "new-recent-all page {} {}", recent.all, all());
            let now = crate::app::new_tab::now();
            for (n, (row, conversation)) in recent.rows.iter().zip(self.recent(bar)).enumerate() {
                let _ = writeln!(out, "new-recent {n} {row} {} | {} | {}", conversation.agent, visible(&conversation.title), when(bar, conversation, now));
                // The one under the pointer is lit: a press resumes it.
                if self.hover == Some(Part::Resume(n)) {
                    let _ = writeln!(out, "new-recent-lit {n} {row}");
                }
            }
        }
        if form.most > 0 {
            let _ = writeln!(out, "new-scroll page {} {} of {}", form.area, (self.scrolled * room.scale).round().min(f64::from(form.most)) as i32, form.most);
        }
        out
    }
}

/// When a conversation was last used, as the Resume card says it, after
/// the account that keeps it where another one does.
fn when(bar: &Bar, conversation: &Conversation, now: u64) -> String {
    let age = match (conversation.terminal, conversation.elsewhere()) {
        (Some(_), _) => "Open".to_owned(),
        (None, true) => "Running".to_owned(),
        (None, false) => crate::app::shipping::age(now, conversation.used / 1000),
    };
    let profile = bar.projects.profiles.iter().flatten().find(|profile| !conversation.profile.is_empty() && profile.id == conversation.profile);
    match profile.map(|profile| if profile.name.is_empty() { profile.title.as_str() } else { profile.name.as_str() }) {
        Some(account) => format!("{account} · {age}"),
        None => age,
    }
}

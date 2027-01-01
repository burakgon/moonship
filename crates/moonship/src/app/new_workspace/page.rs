//! The page new work starts on, in the window's main area: over the card what
//! it is for, as `lead` tells it; the card that asks what, who and where; and
//! under it what there is to go on with, as `under` tells it. A new branch's
//! name opens the card of its details over what is under the card, and the
//! list of all there is opens over everything. Low, what is under the card
//! gives way first; what still does not fit scrolls. Nothing is cut.
use super::*;
use super::{card::Card, lead::Lead, list::Over, under::Under};
use crate::app::{new_work::{told::Reach, world::World}, talk};

/// The column's widest, the room kept beside it, and the least kept over
/// and under what it shows, in points.
const COLUMN: f64 = 660.;
const SIDE: f64 = 28.;
const MARGIN: f64 = 16.;
/// How far down the middle of the card stands where there is room, as it is
/// with nothing written: so much of the main area. What is written grows
/// down from there: what is under it gives way, and the page rises only once
/// none of that is left and it still does not fit.
pub(super) const MIDDLE: f64 = 0.41;
/// The card of a branch's details: what parts it from the card over it, and
/// its widest.
const CARD_GAP: f64 = 7.;
const CARD_WIDE: f64 = 470.;
/// What parts the menu of "@" from the words over it.
const MENU_GAP: f64 = 22.;
/// The corners of the card the Main area shows, as the Sidebar draws it.
const CORNER: f64 = 12.;
/// How much of the ground lies over the page while its list is open.
const UNDER_LIST: u8 = 0x94;

/// Where the page is, in pixels: the window, the main area the page fills,
/// and its scale.
#[derive(Clone, Copy, Debug)]
pub struct Room {
    pub size: (usize, usize),
    pub area: Rect,
    pub scale: f64,
    /// Whether the page has the keys: not while a picker stands over it.
    pub keys: bool,
    /// Whether the window has more than one project: one that holds a single
    /// one begins work in that, and in nothing else.
    pub whole: bool,
}

/// Where each part of the page is, in pixels.
pub(super) struct Form {
    pub area: Rect,
    /// What stands over the card.
    pub lead: Lead,
    pub card: Card,
    /// The menu of "@" and its rows, over the card.
    pub menu: Option<(Rect, Vec<Rect>)>,
    /// The card of a branch's details, under the card.
    pub options: Option<super::options::Opts>,
    /// What stands under the card.
    pub under: Option<Under>,
    /// The list, or the menu of the folder's way, over all of it.
    pub over: Option<Over>,
    /// How much further it can scroll, and how far it is.
    pub most: i32,
}

impl NewWorkspace {
    pub(super) fn form(&self, world: &World<'_>, room: Room) -> Form {
        let (area, scale) = (room.area, room.scale);
        let px = |n: f64| (n * scale).round() as i32;
        let high = f64::from(area.height) / scale;
        let wide = (f64::from(area.width) / scale - 2. * SIDE).clamp(120., COLUMN);
        let column = Rect { x: area.x + (area.width - px(wide)) / 2, y: area.y, width: px(wide), height: area.height };
        let card_high = f64::from(self.lay_card(world, column, 0, scale).rect.height) / scale;
        let lead_high = f64::from(self.lay_lead(world, room, column, 0).1) / scale;
        let (count, under_high) = self.under_high(world, room);
        let whole = lead_high + card_high;
        // The room of its three lines is always kept: only more than one line
        // to say moves the card.
        let anchor = (high * MIDDLE - (super::lead::high(room.whole) + super::card::EMPTY / 2.)).max(MARGIN);
        // Low, what is under the card gives way first, the last of it first.
        let mut shown = count;
        while shown > 0 && anchor + whole + under_high(shown) > high - MARGIN {
            shown -= 1;
        }
        let total = whole + under_high(shown);
        // Lower still, the page rises as far as the margin.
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
        let reach = if unfolded { whole + CARD_GAP + details_high } else { 0. };
        let most = px((top + total.max(reach) + MARGIN - high).max(0.));
        let shift = crate::between(px(self.scrolled), 0, most);
        let y = area.y + px(top) - shift;
        let (lead, down) = self.lay_lead(world, room, column, y);
        let card = self.lay_card(world, column, y + down, scale);
        let foot = card.rect.y + card.rect.height;
        // The details hang from the card's right end, in the main area.
        let options = unfolded.then(|| {
            let x = (card.rect.x + card.rect.width - details_wide).max(area.x + px(MARGIN));
            self.lay_options(Rect { x, y: 0, width: details_wide, height: 0 }, foot + px(CARD_GAP), scale).0
        });
        let menu = self.composer.menu.as_ref().map(|menu| self.lay_menu(menu, &card, area, scale));
        let under = self.lay_under(world, room, column, foot, shown);
        let over = self.lay_over(world, &lead, area, scale);
        Form { area, lead, card, menu, options, under, over, most }
    }

    /// Where the menu of "@" stands, as wide as the card: under the words
    /// written, over the buttons and the halves, none of them cut in two;
    /// over the words where the window ends before it would.
    fn lay_menu(&self, menu: &Menu, card: &Card, area: Rect, scale: f64) -> (Rect, Vec<Rect>) {
        let margin = (MARGIN * scale).round() as i32;
        let (scale, _size) = talk::grown(scale);
        let px = |n: f64| (n * scale).round() as i32;
        let (_, high) = composer::Menu::size(menu, card.rect.width, scale);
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
        self.options && self.aim.turn.is_none() && (self.source.is_some() && self.branch_there() || self.fresh_there())
    }

    /// Whether a new branch is chosen for what is no project of its computer
    /// yet. A name is all there is to say of it: its branch is called after
    /// that once the project is there.
    pub(super) fn fresh_there(&self) -> bool {
        self.source.is_none()
            && self.aim.fresh
            && match (self.aim.kind, &self.aim.on) {
                (Kind::Existing, On::Repository(_)) => !self.asked.look(&self.aim).is_some_and(|look| matches!(look.reach, Reach::Refused | Reach::NoGit | Reach::Empty)),
                (Kind::Existing, On::Folder(_) | On::Arriving(_)) => true,
                _ => false,
            }
    }

    /// Scrolls the page as far as it takes for the foot of the card to be
    /// in sight, with Start: as what is written or the files grow.
    pub(super) fn keep_in_view(&mut self, world: &World<'_>, room: Room) {
        let form = self.form(world, room);
        let px = |n: f64| (n * room.scale).round() as i32;
        let foot = form.card.rect.y + form.card.rect.height;
        let floor = form.area.y + form.area.height - px(MARGIN);
        if foot > floor {
            self.scrolled = ((self.scrolled * room.scale + f64::from(foot - floor)) / room.scale).min(f64::from(form.most) / room.scale);
        }
    }

    /// Scrolls the page as far as it takes for the details to be in sight,
    /// as they open: never so far that what opened them goes.
    pub(super) fn keep_card_in_view(&mut self, world: &World<'_>, room: Room) {
        let form = self.form(world, room);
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
        if let Some(n) = card.files.iter().position(|r| r.contains(x, y)) {
            return Some(Part::Filed(n));
        }
        // While it listens, its strip lies over the line.
        let covered = crate::app::voice::covers(self.composer.editor.heard.is_some());
        // Several agents stand over that line, each with its × at its end.
        if let Some(n) = card.less.iter().position(|r| r.contains(x, y)) {
            return Some(Part::LessOne(n));
        }
        let agents = std::iter::once((Part::Agent, card.agent)).chain(card.others.iter().zip(1..).map(|((r, _), n)| (Part::Other(n), *r)));
        if let Some((part, _)) = agents.chain([(Part::Plus, card.plus)]).find(|(_, r)| !card.less.is_empty() && r.contains(x, y)) {
            return Some(part);
        }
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
        let cancel = card.going.as_ref().map(|going| going.cancel);
        if let Some(part) = self.at_lead(&form.lead, x, y).or_else(|| found(&[(Part::Start, Some(card.start)), (Part::Cancel, cancel), (Part::Words, Some(card.words))])) {
            return Some(part);
        }
        if let Some(laid) = card.halves.iter().find(|laid| laid.rect.contains(x, y)) {
            if laid.clear.is_some_and(|r| r.contains(x, y)) {
                return Some(Part::Clear);
            }
            if laid.details.is_some_and(|r| r.contains(x, y)) {
                return Some(Part::Details);
            }
            // One that stands alone is no choice.
            return (!laid.half.alone).then_some(laid.half.part);
        }
        Self::at_under(form.under.as_ref()?, x, y)
    }

    /// Whether a pixel is beside the card of the details, where it is open:
    /// neither on it nor on what opens it.
    pub(super) fn beside_card(form: &Form, x: f64, y: f64) -> bool {
        form.options.as_ref().is_some_and(|opts| !opts.frame.contains(x, y) && !form.card.halves.iter().any(|half| half.details.is_some_and(|r| r.contains(x, y))))
    }

    /// Draws the page over what is in front; tells where the caret is.
    pub fn draw(&self, world: &World<'_>, room: Room, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let scale = room.scale;
        let form = self.form(world, room);
        let mut p = Paint { marks, scale };
        // The card's own ground, its corners at the bottom round.
        let area = form.area;
        let corner = p.px(CORNER + 2.);
        p.fill(Rect { height: corner.min(area.height), ..area }, 0., tint(theme.background, 0xff));
        p.fill(area, CORNER, tint(theme.background, 0xff));
        // What scrolls stays in the Main area.
        p.marks.push(Mark::Clip(Some(area)));
        // The keys are in the list while that is open.
        let keys = room.keys && form.over.is_none();
        let named = self.draw_lead(&mut p, world, theme, &form.lead, room);
        let caret = self.draw_card(&mut p, theme, &form.card, keys);
        if let Some(under) = &form.under {
            self.draw_under(&mut p, world, theme, under, keys);
        }
        // The details over what is under the card, and the menu of "@" over
        // the card.
        let mut field = None;
        if let Some(opts) = &form.options {
            field = self.draw_options(&mut p, theme, opts, area, keys);
        }
        if let (Some(menu), Some((r, _))) = (&self.composer.menu, form.menu) {
            let (scale, _size) = talk::grown(scale);
            menu.draw(&mut Paint { marks: p.marks, scale }, theme, r, r, &self.menu_none());
        }
        // What is behind the list steps back.
        let mut listed = None;
        if let Some(over) = &form.over {
            p.fill(area, CORNER, tint(theme.background, UNDER_LIST));
            listed = self.draw_over(&mut p, theme, over, room.keys);
        }
        p.marks.push(Mark::Clip(None));
        // Start from, hanging under its select.
        if self.branches.is_some() {
            return self.draw_from(room, theme, p.marks);
        }
        listed.or(field).or(named).or(caret)
    }

    pub fn describe(&self, world: &World<'_>, room: Room) -> String {
        let mut out = String::new();
        if let Some(from) = self.describe_from(room) {
            return from;
        }
        let form = self.form(world, room);
        let reading = if matches!(self.known, Known::Reading(_)) { " reading" } else { "" };
        let _ = writeln!(out, "new-workspace page {}{reading}", form.area);
        self.describe_lead(&mut out, world, &form.lead);
        self.describe_card(&mut out, &form.card, room.keys);
        if let (Some(menu), Some((r, rows))) = (&self.composer.menu, &form.menu) {
            for (n, (item, row)) in menu.items.iter().zip(rows).enumerate() {
                let _ = writeln!(out, "new-menu {n} {row} {}", item.describe());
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
        if let Some(under) = &form.under {
            self.describe_under(&mut out, world, under);
        }
        if let Some(over) = &form.over {
            self.describe_over(&mut out, over);
        }
        if form.most > 0 {
            let _ = writeln!(out, "new-scroll page {} {} of {}", form.area, (self.scrolled * room.scale).round().min(f64::from(form.most)) as i32, form.most);
        }
        out
    }
}

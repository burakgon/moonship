//! The page new work starts on, in the window's main area: a heading with
//! the project in it, the chat's own composer with the chip of where the
//! work goes on its line, and the conversations of the project to go on
//! with. The chip opens a card of the workspace's place, branch, name and
//! setup over what is under the composer (0.32). Low, the conversations
//! give way first; a line under the composer, where something is said
//! there, takes a second one where it is narrow; what still does not fit
//! scrolls. Nothing is cut.
use super::*;
use crate::app::{conversations::Conversation, talk::composer::{Dock, Where}};
use crate::app::look::{self as the};
use crate::app::sidebar::Panel;
use crate::app::theme::scale;

/// The column's widest, the room kept beside it, and the least kept over
/// and under what it shows, in points.
const COLUMN: f64 = 640.;
const SIDE: f64 = 28.;
const MARGIN: f64 = 16.;
/// How far down the middle of the composer stands where there is room, as
/// it is with nothing written: so much of the main area. What is written
/// grows down from there: the conversations under it give way, and the
/// heading rises only once none is left and the page still does not fit.
pub(super) const MIDDLE: f64 = 0.40;
/// The heading's row, and what parts it from the composer.
const LEAD: f64 = 32.;
const LEAD_GAP: f64 = 19.;
/// A line under the composer, where something is said there, and what
/// parts it from the composer.
const ROW: f64 = 26.;
const ROW_GAP: f64 = 8.;
/// The conversations: what parts them from what is over them, their
/// heading, and each one's row; three at most.
const RECENT_GAP: f64 = 24.;
const HEAD: f64 = 28.;
const RECENT: f64 = 34.;
const RECENT_MOST: usize = 3;
/// The card of where the work goes: what parts it from the composer, and
/// its widest.
const CARD_GAP: f64 = 6.;
const CARD_WIDE: f64 = 548.;
/// What parts the key of a Terminal from what is over it.
const SHELL_GAP: f64 = 6.;
/// What the heading's link says, with the keys of Resume a Conversation.
fn all() -> String {
    crate::app::shortcuts::hint("All Conversations", crate::app::menus::Command::ResumeConversation).replace(['(', ')'], "")
}
/// What the page says under its composer where the computer has no project
/// yet: the key that opens a Terminal, as the menus give it on this
/// computer.
fn shell_says() -> String {
    let key = crate::app::shortcuts::label(crate::app::menus::Command::NewTerminal);
    if key.is_empty() { "New Tab opens a Terminal in your home folder".into() } else { format!("{key} opens a Terminal in your home folder") }
}
/// What the heading says before the project's chip.
const HEADING: &str = "New Workspace in";
/// The corners of the card the Main area shows, as the Sidebar draws it.
const CORNER: f64 = 12.;
/// The project's chip: its corners, and the tile of the project in it.
const CHIP_ROUND: f64 = 9.;
const TILE: f64 = 22.;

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
    pub column: Rect,
    /// "New Workspace in", and the project's chip after it.
    pub lead: Rect,
    /// The project's chip, the composer's model chip, the chip of where the
    /// work goes, and the selects of its card while it is open.
    pub chips: Vec<(Part, Rect)>,
    pub dock: Dock,
    pub words: Rect,
    pub plus: Rect,
    pub start: Rect,
    /// The linked chip's ×, and the chip (0.31).
    pub unlink: Option<Rect>,
    pub linked: Option<Rect>,
    pub files: Vec<Rect>,
    pub unfile: Vec<Rect>,
    /// The menu of "@" and its rows, under the composer.
    pub menu: Option<(Rect, Vec<Rect>)>,
    /// The chip of where the work goes, on the composer's line, where the
    /// page has a project or reads the folder of one; the card it opens,
    /// under it over what stands there (0.32).
    pub place: Option<Rect>,
    pub options: Option<super::options::Opts>,
    /// The profile's own arguments.
    pub args: Option<Rect>,
    /// What the line under the composer says at its end: what went wrong,
    /// or without a project what Return does.
    pub note: Rect,
    pub recent: Option<Recent>,
    /// Where the computer has no project at all: that a Terminal is a key
    /// away, at the foot of the column, where there is room for it.
    pub shell: Option<Rect>,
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
        let mut folders: Vec<&str> = bar.projects.saved().filter(|ws| ws.root == source.root).map(|ws| ws.folder.as_str()).collect();
        folders.push(&source.root);
        let here = |folder: &str| folders.iter().any(|here| folder == *here || folder.strip_prefix(here).is_some_and(|rest| rest.starts_with('/')));
        let mut rows: Vec<&Conversation> = self.recent.rows.iter().filter(|c| here(&c.folder)).collect();
        rows.sort_by_key(|c| std::cmp::Reverse(c.used));
        rows.truncate(RECENT_MOST);
        rows
    }

    /// What the options of the composer say, as a chat's say them: the
    /// model chosen, or the agent where it starts with its own, and the
    /// effort. Chat or Terminal is above the page, in the strip.
    pub(super) fn options(&self) -> J {
        if self.agent.is_empty() {
            return J::obj().with("options", J::Arr(vec![J::obj().with("id", "model").with("shown", "Terminal only")]));
        }
        // Signed out, it names the profile: no model of it can be used.
        if let Some(profile) = self.signed_out() {
            return J::obj().with("options", J::Arr(vec![J::obj().with("id", "model").with("shown", profile.title.as_str())]));
        }
        let chosen = self.chosen();
        let models = self.connection.models(&self.agent).filter(|_| self.models);
        let model = models.and_then(|models| models.iter().find(|m| !chosen.model.is_empty() && m.id == chosen.model).map(|m| m.label.clone()));
        let effort = model.as_ref().filter(|_| !chosen.effort.is_empty()).map(|_| effort_label_of(&self.agent, &chosen.effort));
        let mut options = vec![J::obj().with("id", "model").with("shown", model.unwrap_or_else(|| title(&self.agent).to_owned()))];
        options.extend(effort.map(|effort| J::obj().with("id", "effort").with("shown", effort)));
        J::obj().with("options", J::Arr(options))
    }

    /// Who the start is held by, as a chat's chip says it: the agent, the
    /// account's own name and what its plan has left, where known.
    fn who(&self) -> Option<Who<'_>> {
        if let Some(profile) = self.signed_out() {
            return Some(Who { agent: profile.agent, account: "Sign in", left: None });
        }
        if let Some(profile) = self.chosen_profile() {
            let told = self.connection.reading(&profile.id);
            let left = told.as_ref().and_then(crate::app::new_tab::shown_window).map(crate::app::new_tab::left_of);
            return Some(Who { agent: profile.agent, account: &profile.name, left });
        }
        Agent::offered(&self.agent).map(|agent| Who { agent, account: "", left: None })
    }

    /// The chip of where the work goes, saying `says`: where the page has
    /// a project, or reads the folder of one, which it only says.
    fn where_chip<'a>(&self, says: &'a str) -> Option<Where<'a>> {
        if self.source.is_none() && !self.adding {
            return None;
        }
        let icon = if self.branching() && self.place != Place::Folder { Icon::Branch } else { Icon::Folder };
        let lit = self.hover == Some(Part::Options) || self.held == Some(Part::Options);
        Some(Where { says, icon, lit, open: self.options && self.source.is_some(), off: self.source.is_none() })
    }

    /// What the composer shows, with `place` the words of where the work
    /// goes. The one place it is told so.
    pub(super) fn shown<'a>(&'a self, options: &'a J, placeholder: &'a str, place: &'a str, scale: f64, can_send: bool) -> Shown<'a> {
        Shown {
            thumbs: self.thumbs(scale),
            fresh: false,
            can_send,
            stop: false,
            ways: None,
            field: None,
            options,
            full: None,
            placeholder,
            who: self.who(),
            over: 0.,
            place: self.where_chip(place),
        }
    }

    /// What Return does, under the composer, where the page has no project
    /// yet: it asks for the folder to start in, and waits while one is
    /// read. With a project nothing is said: Return starts.
    pub(super) fn opens_says(&self) -> Option<String> {
        if self.source.is_some() {
            return None;
        }
        match (self.adding, self.waiting) {
            (false, _) => Some("Return asks for the folder to start in".into()),
            (true, true) => Some("It starts once the folder is read".into()),
            (true, false) => None,
        }
    }

    /// The profile's own arguments, where it has some.
    fn arguments(&self) -> Option<String> {
        self.chosen_profile().map(|profile| profile.arguments.trim().to_owned()).filter(|own| !own.is_empty())
    }

    pub(super) fn form(&self, bar: &Bar, room: Room) -> Form {
        let (area, scale) = (room.area, room.scale);
        let px = |n: f64| (n * scale).round() as i32;
        let high = f64::from(area.height) / scale;
        let wide = (f64::from(area.width) / scale - 2. * SIDE).clamp(120., COLUMN);
        let column = Rect { x: area.x + (area.width - px(wide)) / 2, y: area.y, width: px(wide), height: area.height };
        let card = self.composer.card_height(wide, scale);
        let empty = Composer::new(None).card_height(wide, scale);
        // Under it, where there is any: the profile's own arguments, and
        // what went wrong or, without a project, what Return does; on a
        // line of their own, two where the column is narrow.
        let args = self.arguments().map(|args| Style::Code.wide(&args) + 16.);
        let end = match self.note() {
            Some((says, _)) => Style::Message.wide(&says) + 8.,
            None => self.opens_says().map_or(0., |says| Style::Message.wide(&says) + 8.),
        };
        let said = args.is_some() || end > 0.;
        let wraps = said && args.map_or(0., |w| w + 12.) + end > wide - 12.;
        let row = if said { ROW_GAP + ROW + if wraps { ROW } else { 0. } } else { 0. };
        let recent = |n: usize| if n == 0 { 0. } else { RECENT_GAP + HEAD + n as f64 * RECENT };
        let whole = LEAD + LEAD_GAP + card + row;
        let anchor = (high * MIDDLE - (LEAD + LEAD_GAP + empty / 2.)).max(MARGIN);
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
        // The card of where the work goes stands over what is under the
        // composer, and moves nothing: the page scrolls as far as its foot
        // where it goes further.
        let unfolded = self.options && self.source.is_some();
        let card_high = if unfolded { f64::from(self.lay_options(Rect::default(), 0, scale).1) / scale } else { 0. };
        let reach = if unfolded { LEAD + LEAD_GAP + card + CARD_GAP + card_high } else { 0. };
        let most = px((top + total.max(reach) + MARGIN - high).max(0.));
        let shift = px(self.scrolled).clamp(0, most);
        let y = area.y + px(top) - shift;
        // The heading, its chip as wide as the name in it, the whole of it
        // in the middle of the column.
        let says = Style::Display.wide(HEADING);
        let name = Style::Display.wide(&self.label(Part::Project));
        let tile = if self.source.is_some() { 6. + TILE + 9. } else { 12. };
        let chip = (tile + name + 9. + 13. + 10.).min(wide - says - 10.).max(60.);
        let lead_width = px(says + 10. + chip).min(column.width);
        let lead = Rect { x: column.x + (column.width - lead_width) / 2, y, width: lead_width, height: px(LEAD) };
        let project = Rect { x: lead.x + lead.width - px(chip), width: px(chip), ..lead };
        // The composer, as a chat draws it, with the chip of where the work
        // goes on its line.
        let options = self.options();
        let hint = self.hint();
        let place_says = self.place_words();
        let foot = y + px(LEAD + LEAD_GAP + card);
        let mut scratch = Vec::new();
        let mut p = Paint { marks: &mut scratch, scale };
        let (dock, hits, _) = self.composer.paint(&mut p, &crate::app::theme::DARK, column, foot, &self.shown(&options, &hint, &place_says, scale, true), None, false);
        let hit = |press: Press| hits.iter().find(|(pressed, _)| *pressed == press).map(|(_, r)| *r).unwrap_or_default();
        let files = if self.composer.files.is_empty() { vec![] } else { attached::tiles(&self.composer.files, dock.card.x + px(12.), dock.card.y + px(13.) + if self.composer.linked.is_some() { px(36.) } else { 0 }, dock.card.width - px(24.), scale) };
        let unfile = (0..self.composer.files.len()).map(|n| hit(Press::Unfile(n))).collect();
        let place = (dock.place.width > 0).then_some(dock.place);
        let row_y = dock.card.y + dock.card.height + px(ROW_GAP);
        let args = args.map(|w| Rect { x: column.x + px(6.), y: row_y, width: px(w).min(column.width - px(12.)), height: px(ROW) });
        let note = if wraps {
            Rect { x: column.x + px(10.), y: row_y + px(ROW), width: column.width - px(20.), height: px(ROW) }
        } else {
            Rect { x: column.x + column.width - px(end + 4.), y: row_y, width: px(end), height: px(ROW) }
        };
        // The card hangs under its chip, or from the composer's left where
        // the line had no room for the chip; as wide as it can be up to its
        // widest, and in the main area.
        let options = unfolded.then(|| {
            let width = px(CARD_WIDE).min(area.width - 2 * px(MARGIN)).max(0);
            let x = place.map_or(dock.card.x, |chip| chip.x).min(area.x + area.width - px(MARGIN) - width).max(area.x + px(MARGIN));
            self.lay_options(Rect { x, y: 0, width, height: 0 }, dock.card.y + dock.card.height + px(CARD_GAP), scale).0
        });
        let menu = self.composer.menu.as_ref().map(|menu| {
            let (w, h) = composer::menu_size(menu, column.width, scale);
            let r = Rect { x: column.x, y: dock.card.y + dock.card.height + px(4.), width: w, height: h };
            let rows = (0..menu.items.len()).map(|n| Rect { x: r.x + px(6.), y: r.y + px(6. + 30. * n as f64), width: r.width - px(12.), height: px(30.) }).collect();
            (r, rows)
        });
        let below = row_y - px(ROW_GAP) + px(row);
        let recent = (shown > 0).then(|| {
            let heading = Rect { x: column.x + px(6.), y: below + px(RECENT_GAP), width: column.width - px(12.), height: px(HEAD) };
            let all = px(Style::Message.wide(&all())) + 2;
            let all = Rect { x: heading.x + heading.width - all, width: all, ..heading };
            let rows = (0..shown).map(|n| Rect { x: column.x, y: heading.y + px(HEAD + RECENT * n as f64), width: column.width, height: px(RECENT) }).collect();
            Recent { heading, all, rows }
        });
        let mut chips = vec![(Part::Project, project), (Part::Agent, hit(Press::Model))];
        // The chip opens its card where there is a project: while the
        // folder of one is read it only says so.
        chips.extend(place.filter(|_| self.source.is_some()).map(|r| (Part::Options, r)));
        if let Some(opts) = &options {
            chips.extend(opts.goes.map(|r| (Part::Place, r)));
            chips.extend(opts.from.map(|r| (Part::From, r)));
        }
        // Without a project, under the composer, the key of a Terminal.
        let shell = Rect { x: column.x, y: below + px(SHELL_GAP), width: column.width, height: px(ROW) };
        let shell = (self.source.is_none() && bar.projects.saved().next().is_none() && shell.y + shell.height + px(MARGIN) <= area.y + area.height).then_some(shell);
        Form {
            area,
            column,
            lead,
            chips,
            words: dock.field,
            plus: hit(Press::Plus),
            start: hit(Press::Send),
            unlink: hits.iter().find(|(pressed, _)| *pressed == Press::Unlink).map(|(_, r)| *r),
            linked: hits.iter().find(|(pressed, _)| *pressed == Press::Linked).map(|(_, r)| *r),
            dock,
            files,
            unfile,
            menu,
            place,
            options,
            args,
            note,
            recent,
            shell,
            most,
        }
    }

    /// Scrolls the page as far as it takes for the foot of the composer to
    /// be in sight, with Start: as what is written or the files grow.
    pub(super) fn keep_in_view(&mut self, bar: &Bar, room: Room) {
        let form = self.form(bar, room);
        let px = |n: f64| (n * room.scale).round() as i32;
        let foot = form.dock.card.y + form.dock.card.height;
        let floor = form.area.y + form.area.height - px(MARGIN);
        if foot > floor {
            self.scrolled = ((self.scrolled * room.scale + f64::from(foot - floor)) / room.scale).min(f64::from(form.most) / room.scale);
        }
    }

    /// Scrolls the page as far as it takes for the card of where the work
    /// goes to be in sight, as it opens: never so far that its chip goes.
    pub(super) fn keep_card_in_view(&mut self, bar: &Bar, room: Room) {
        let form = self.form(bar, room);
        let Some(opts) = &form.options else { return };
        // Its chip, or the composer's line where the chip had no room.
        let line = form.place.map_or(form.start.y, |chip| chip.y);
        let px = |n: f64| (n * room.scale).round() as i32;
        let floor = form.area.y + form.area.height - px(MARGIN);
        let by = (opts.frame.y + opts.frame.height - floor).min(line - form.area.y - px(MARGIN));
        if by > 0 {
            self.scrolled = ((self.scrolled * room.scale + f64::from(by)) / room.scale).min(f64::from(form.most) / room.scale);
        }
    }

    /// The part at a pixel. A chip with nothing to choose only says
    /// something.
    pub(super) fn at(&self, form: &Form, x: f64, y: f64) -> Option<Part> {
        if !form.area.contains(x, y) {
            return None;
        }
        // The card of where the work goes lies over what is under it.
        if let Some(opts) = form.options.as_ref().filter(|opts| opts.frame.contains(x, y)) {
            let chip = form.chips.iter().find(|(part, rect)| matches!(part, Part::Place | Part::From) && rect.contains(x, y)).map(|(part, _)| *part);
            return chip.or_else(|| {
                if opts.name.contains(x, y) {
                    return Some(Part::Name);
                }
                if opts.branch.is_some_and(|r| r.contains(x, y)) {
                    return Some(Part::Branch);
                }
                if opts.tick.is_some_and(|r| r.contains(x, y)) {
                    return Some(Part::Default);
                }
                opts.link.filter(|r| r.contains(x, y)).map(|_| Part::Settings)
            });
        }
        // The arguments under the composer are the picker's too.
        let chip = form.chips.iter().find(|(part, rect)| rect.contains(x, y) && self.opens(*part)).map(|(part, _)| *part);
        let chip = chip.or_else(|| form.args.filter(|r| r.contains(x, y)).map(|_| Part::Agent));
        let unfile = form.unfile.iter().position(|r| r.contains(x, y)).map(Part::Unfile);
        let linked = form.unlink.filter(|r| r.contains(x, y)).map(|_| Part::Unlink).or_else(|| form.linked.filter(|r| r.contains(x, y)).map(|_| Part::Linked));
        let recent = form.recent.as_ref().and_then(|recent| {
            if recent.all.contains(x, y) {
                return Some(Part::All);
            }
            recent.rows.iter().position(|row| row.contains(x, y)).map(Part::Resume)
        });
        unfile
            .or(linked)
            .or(chip)
            .or_else(|| form.start.contains(x, y).then_some(Part::Start))
            .or_else(|| form.plus.contains(x, y).then_some(Part::Plus))
            .or_else(|| form.words.contains(x, y).then_some(Part::Words))
            .or(recent)
    }

    /// Whether a pixel is beside the card of where the work goes, where it
    /// is open: neither on it nor on its chip.
    pub(super) fn beside_card(form: &Form, x: f64, y: f64) -> bool {
        form.options.as_ref().is_some_and(|opts| !opts.frame.contains(x, y) && !form.place.is_some_and(|chip| chip.contains(x, y)))
    }

    /// What the composer lights: under the pointer, or the model's chip
    /// while the picker it opened stands under the card.
    fn pressed(&self, form: &Form) -> Option<Press> {
        if the::opened(form.dock.card) {
            return Some(Press::Model);
        }
        match self.hover? {
            Part::Agent => Some(Press::Model),
            Part::Plus => Some(Press::Plus),
            Part::Start => Some(Press::Send),
            Part::Unfile(n) => Some(Press::Unfile(n)),
            Part::Unlink => Some(Press::Unlink),
            Part::Linked => Some(Press::Linked),
            _ => None,
        }
    }

    /// Draws the page over the workspace in front, and over the panel what
    /// it will show; tells where the caret is.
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
        if let Some(panel) = bar.panel_area() {
            p.fill(panel, 0., tint(c.window, 0xff));
            let says = if bar.panel == Panel::Files { "Files show once the workspace is made." } else { "Changes show once the workspace is made." };
            let at = Rect { x: panel.x + p.px(12.), y: panel.y + panel.height * 2 / 5, width: panel.width - p.px(24.), height: p.px(20.) };
            p.text(at, says, Style::Message, Align::Center, c.tertiary);
        }
        // What scrolls stays in the Main area.
        p.marks.push(Mark::Clip(Some(area)));
        // The heading and the project's chip in it.
        let lead = form.lead;
        let chip = form.chips[0].1;
        p.text(Rect { width: chip.x - lead.x, ..lead }, HEADING, Style::Display, Align::Start, c.label);
        let lit = the::lit(chip, self.hover == Some(Part::Project)) || self.held == Some(Part::Project);
        // The chip: what floats' face and its edge, lit under the pointer.
        p.fill(chip, CHIP_ROUND, tint(theme.plane(2), 0xff));
        if lit {
            p.fill(chip, CHIP_ROUND, theme.over());
        }
        the::edge(&mut p, chip, CHIP_ROUND, theme.edge());
        if self.focus == Part::Project {
            the::ring(&mut p, chip, CHIP_ROUND, theme);
        }
        let end = chip.x + chip.width - p.px(10.);
        // The project's tile, and its name; or what is to be chosen.
        let x = match &self.source {
            Some(source) => {
                let (letters, hue) = bar.tile(&source.root, &source.project);
                let (ink, under) = theme.hue(hue);
                let side = p.px(TILE);
                let tile = Rect { x: chip.x + p.px(6.), y: chip.y + (chip.height - side) / 2, width: side, height: side };
                p.fill(tile, 6., under);
                p.text(tile, &letters, Style::Caption, Align::Center, ink);
                tile.x + side + p.px(9.)
            }
            None => chip.x + p.px(12.),
        };
        p.sized(Rect { x: end - p.px(13.), width: p.px(13.), ..chip }, Icon::Down, 13., c.secondary);
        // The name as far as the chevron: the gap before it takes what its
        // pixels round up to.
        let name = Rect { x, width: end - p.px(13.) - x, ..chip };
        let ink = if self.source.is_some() { c.label } else { c.secondary };
        p.text(name, &self.label(Part::Project), Style::Display, Align::Start, ink);
        // The composer, as a chat draws it: while it has the keys, its caret
        // says so, with no ring round it (0.32).
        let options = self.options();
        let hint = self.hint();
        let place_says = self.place_words();
        let writing = self.focus == Part::Words && room.keys;
        let foot = form.dock.card.y + form.dock.card.height;
        let pressed = self.pressed(&form);
        let (_, _, caret) = self.composer.paint(&mut p, theme, form.column, foot, &self.shown(&options, &hint, &place_says, scale, self.ready()), pressed.as_ref(), writing);
        for (part, r, radius) in [(Part::Agent, Some(form.chips[1].1), 8.), (Part::Options, form.place.filter(|_| self.source.is_some()), 8.), (Part::Start, Some(form.start), 16.)] {
            if let Some(r) = r.filter(|_| self.focus == part && room.keys) {
                the::ring(&mut p, r, radius, theme);
            }
        }
        if let (Some(r), Some(args)) = (form.args, self.arguments()) {
            if self.hover == Some(Part::Agent) {
                p.fill(r, scale::CONTROL, theme.over());
            }
            p.text(Rect { x: r.x + p.px(8.), width: r.width - p.px(8.), ..r }, &args, Style::Code, Align::Start, c.secondary);
        }
        let align = if form.note.x + form.note.width < form.column.x + form.column.width - p.px(8.) { Align::Start } else { Align::End };
        match self.note() {
            Some((says, wrong)) => p.text(form.note, &says, Style::Message, align, if wrong { c.status[2] } else { c.secondary }),
            None => {
                if let Some(says) = self.opens_says() {
                    p.text(form.note, &says, Style::Message, align, c.tertiary);
                }
            }
        }
        // The conversations to go on with: the one under the pointer is
        // lit, and a press on it resumes it.
        if let Some(recent) = &form.recent {
            // Nothing is in capitals but a key cap.
            let heading = format!("Recent in {}", self.label(Part::Project));
            p.text(Rect { width: recent.all.x - recent.heading.x, ..recent.heading }, &heading, Style::Message, Align::Start, c.secondary);
            let ink = if self.hover == Some(Part::All) { c.label } else { c.secondary };
            p.text(recent.all, &all(), Style::Message, Align::End, ink);
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            for (n, (row, conversation)) in recent.rows.iter().zip(self.recent(bar)).enumerate() {
                if self.hover == Some(Part::Resume(n)) {
                    p.fill(*row, 8., theme.over());
                }
                p.sized(Rect { x: row.x + p.px(6.), width: p.px(16.), ..*row }, Icon::agent(&conversation.agent), 15., c.secondary);
                let when = when(bar, conversation, now);
                let right = row.x + row.width - p.px(6.);
                let when_width = p.px(Style::Message.wide(&when)) + 2;
                p.text(Rect { x: right - when_width, width: when_width, ..*row }, &when, Style::Message, Align::End, c.tertiary);
                let x = row.x + p.px(32.);
                p.text(Rect { x, width: right - when_width - p.px(12.) - x, ..*row }, &visible(&conversation.title), Style::Quiet, Align::Start, c.label);
            }
        }
        if let Some(shell) = form.shell {
            p.text(shell, &shell_says(), Style::Message, Align::Center, c.tertiary);
        }
        // The card over what is under the composer; its menu, and the menu
        // of "@", over it.
        let mut field = None;
        if let Some(opts) = &form.options {
            field = self.draw_options(&mut p, theme, opts, room.keys);
        }
        let places = self.place_laid(&form, room);
        if let (Some(menu), Some((r, _))) = (&self.composer.menu, form.menu) {
            composer::paint_menu_in(&mut p, theme, menu, r, &self.menu_none());
            // What Return and ⌘Return do with an issue or a pull request.
            if self.hashing && !menu.items.is_empty() {
                let foot = Rect { x: r.x + p.px(14.), y: r.y + r.height + p.px(4.), width: r.width - p.px(28.), height: p.px(18.) };
                let says = if cfg!(target_os = "linux") { "Return links it · Ctrl+Return opens it" } else { "Return links it · ⌘Return opens it" };
                p.text(foot, says, Style::Note, Align::Start, c.tertiary);
            }
        }
        if let Some(laid) = places {
            self.draw_places(&mut p, theme, &laid);
        }
        p.marks.push(Mark::Clip(None));
        // Start from, hanging under its select.
        if self.branches.is_some() {
            return self.draw_from(room, theme, p.marks);
        }
        field.or(caret)
    }

    pub fn describe(&self, bar: &Bar, room: Room) -> String {
        let mut out = String::new();
        if let Some(from) = self.describe_from(room) {
            return from;
        }
        let form = self.form(bar, room);
        let reading = if matches!(self.known, Known::Reading(_)) { " reading" } else { "" };
        let _ = writeln!(out, "new-workspace page {}{reading}", form.area);
        let _ = writeln!(out, "new-lead page {} {HEADING} {}", form.lead, self.label(Part::Project));
        let words = self.composer.text();
        let _ = writeln!(out, "new-words field {}{} text {}", form.words, self.composer.editor.field.describe(), visible(&words.replace('\n', "⏎")));
        let _ = writeln!(out, "new-hint field {} {}", form.words, self.hint());
        let _ = writeln!(out, "new-composer page {}", form.dock.card);
        // Its caret, where it has the keys, as a chat's says.
        if self.focus == Part::Words && room.keys {
            let _ = writeln!(out, "new-caret page 0 0 0 0");
        }
        let _ = writeln!(out, "new-dock plus {}", form.plus);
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
        for (n, ((file, tile), unfile)) in self.composer.files.iter().zip(&form.files).zip(&form.unfile).enumerate() {
            let _ = writeln!(out, "new-file {n} {tile} {} | {}", file.name, file.says());
            let _ = writeln!(out, "new-unfile {n} {unfile}");
        }
        for (part, rect) in &form.chips {
            let name = match part {
                Part::Project => "project",
                Part::Agent => "agent",
                _ => continue,
            };
            let focus = if self.focus == *part { " focus" } else { "" };
            let _ = writeln!(out, "chip {name} {rect}{focus} {}", self.label(*part));
        }
        let _ = writeln!(out, "button start {}{}", form.start, if self.ready() { "" } else { " off" });
        let _ = writeln!(out, "button attach {} Attach", form.plus);
        if let (Some(linked), Some(r)) = (&self.composer.linked, form.linked) {
            let _ = writeln!(out, "new-linked {} {r} {}", if linked.pull { "pull" } else { "issue" }, linked.says());
        }
        if let Some(r) = form.unlink {
            let _ = writeln!(out, "button new-unlink {r}");
        }
        // Where the work goes, in the words the seam has used since 0.16,
        // on the composer's line; with a project its chip opens the card,
        // as Options did (0.32).
        if let Some(r) = form.place {
            let words = visible(&self.place_words());
            let _ = writeln!(out, "chip place {r}{} {words}", if self.focus == Part::Options { " focus" } else { "" });
            if self.source.is_some() {
                let _ = writeln!(out, "button new-options {r} {} {words}", if form.options.is_some() { "open" } else { "closed" });
            }
        }
        if let Some(opts) = &form.options {
            self.describe_options(&mut out, opts);
        }
        if let Some(laid) = self.place_laid(&form, room) {
            self.describe_places(&mut out, &laid);
        }
        if let (Some(rect), Some(args)) = (form.args, self.arguments()) {
            let _ = writeln!(out, "new-arguments page {rect} {args}");
        }
        match self.note() {
            Some((says, wrong)) => {
                let _ = writeln!(out, "new-note {} {} {says}", if wrong { "wrong" } else { "plain" }, form.note);
            }
            None => {
                if let Some(says) = self.opens_says() {
                    let _ = writeln!(out, "new-return page {} {says}", form.note);
                }
            }
        }
        if let Some(recent) = &form.recent {
            let _ = writeln!(out, "new-recent-heading page {} Recent in {}", recent.heading, self.label(Part::Project));
            let _ = writeln!(out, "new-recent-all page {} {}", recent.all, all());
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            for (n, (row, conversation)) in recent.rows.iter().zip(self.recent(bar)).enumerate() {
                let _ = writeln!(out, "new-recent {n} {row} {} | {} | {}", conversation.agent, visible(&conversation.title), when(bar, conversation, now));
                // The one under the pointer is lit: a press resumes it.
                if self.hover == Some(Part::Resume(n)) {
                    let _ = writeln!(out, "new-recent-lit {n} {row}");
                }
            }
        }
        if let Some(shell) = form.shell {
            let _ = writeln!(out, "new-shell page {shell} {}", shell_says());
        }
        if form.most > 0 {
            let _ = writeln!(out, "new-scroll page {} {} of {}", form.area, (self.scrolled * room.scale).round().min(f64::from(form.most)) as i32, form.most);
        }
        if let Some(panel) = bar.panel_area() {
            let says = if bar.panel == Panel::Files { "Files show once the workspace is made." } else { "Changes show once the workspace is made." };
            let _ = writeln!(out, "new-panel page {panel} {says}");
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

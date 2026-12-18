//! The page new work starts on, in the window's main area: a headline with
//! the project in it, the chat's own composer, one quiet row under it, and
//! the conversations of the project to go on with. Low, the conversations
//! give way first; narrow, the row takes a second line; what still does not
//! fit scrolls. Nothing is cut.
use super::*;
use crate::app::{conversations::Conversation, talk::composer::Dock};

/// The column's widest, the room kept beside it, and the least kept over
/// and under what it shows, in points.
const COLUMN: f64 = 640.;
const SIDE: f64 = 28.;
const MARGIN: f64 = 16.;
/// How far down the middle of the composer stands where there is room, as
/// it is with nothing written: so much of the main area. What is written
/// grows down from there; the headline does not move.
pub(super) const MIDDLE: f64 = 0.40;
/// The headline's row, and what parts it from the composer.
const LEAD: f64 = 30.;
const LEAD_GAP: f64 = 20.;
/// A line of the row under the composer, and what parts them.
const ROW: f64 = 26.;
const ROW_GAP: f64 = 8.;
/// The conversations: what parts them from the row, their heading, and
/// each one's row; three at most.
const RECENT_GAP: f64 = 30.;
const HEAD: f64 = 16.;
const HEAD_GAP: f64 = 6.;
const RECENT: f64 = 36.;
const RECENT_MOST: usize = 3;
/// What parts the key of a Terminal from the row over it.
const SHELL_GAP: f64 = 6.;
/// What the heading's link says.
const ALL: &str = "All conversations ⌘Y";
/// What the page says under its row where the computer has no project yet:
/// the key that opens a Terminal, as the menus give it on this computer.
fn shell_says() -> String {
    let key = crate::app::menus::APP.iter().flat_map(|menu| menu.items.iter()).find_map(|item| match *item {
        desktop::window::MenuItem::Command(_, tag, key, held) if tag == crate::app::menus::Command::NewTerminal as isize && !key.is_empty() => Some(crate::app::finder::shortcut(key, held)),
        _ => None,
    });
    key.map_or_else(|| "New Tab opens a Terminal in your home folder".into(), |key| format!("{key} opens a Terminal in your home folder"))
}
/// The corners of the card the Main area shows, as the Sidebar draws it.
const CORNER: f64 = 12.;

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
    /// "What's next in", and the project's chip after it.
    pub lead: Rect,
    /// The project's chip, the composer's model chip, and the branch's.
    pub chips: Vec<(Part, Rect)>,
    pub dock: Dock,
    pub words: Rect,
    pub plus: Rect,
    pub start: Rect,
    pub files: Vec<Rect>,
    pub unfile: Vec<Rect>,
    /// The menu of "@" and its rows, under the composer.
    pub menu: Option<(Rect, Vec<Rect>)>,
    /// The setup's line, or its field while it is open, and the line's
    /// "Edit…".
    pub setup: Option<Rect>,
    pub edit: Option<Rect>,
    /// The profile's own arguments.
    pub args: Option<Rect>,
    /// What the row says at its end: what went wrong, or what Return does.
    pub note: Rect,
    pub recent: Option<Recent>,
    /// Where the computer has no project at all: that a Terminal is a key
    /// away, at the foot of the column, where there is room for it.
    pub shell: Option<Rect>,
    /// How much further it can scroll, and how far it is.
    pub most: i32,
}

/// The conversations' heading, its link to all of them, and their rows,
/// each with its "Resume".
pub(super) struct Recent {
    pub heading: Rect,
    pub all: Rect,
    pub rows: Vec<(Rect, Rect)>,
}

impl NewWorkspace {
    /// The conversations of the project's folders on its computer, the
    /// newest first: three at most.
    pub(super) fn recent(&self, bar: &Bar) -> Vec<&Conversation> {
        let Some(source) = &self.source else { return vec![] };
        let mut folders: Vec<&str> = bar.projects.workspaces.iter().filter(|ws| ws.root == source.root).map(|ws| ws.folder.as_str()).collect();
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
        let effort = model.as_ref().filter(|_| !chosen.effort.is_empty()).map(|_| effort_label(&chosen.effort));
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

    /// What the composer shows. The one place it is told so.
    pub(super) fn shown<'a>(&'a self, options: &'a J, placeholder: &'a str, scale: f64, can_send: bool) -> Shown<'a> {
        Shown {
            queued: vec![],
            thumbs: self.thumbs(scale),
            queue_most: 0,
            held: None,
            fresh: false,
            can_send,
            stop: false,
            options,
            full: None,
            lost: None,
            placeholder,
            who: self.who(),
        }
    }

    /// What Return does with nothing written, at the row's end: nothing
    /// is said there once words are typed or a file is added.
    pub(super) fn opens_says(&self) -> Option<String> {
        // Without a project Return asks for its folder, and waits while it
        // is being read.
        if self.source.is_none() {
            return match (self.adding, self.waiting) {
                (false, _) => Some("Return asks for the folder to start in".into()),
                (true, true) => Some("It starts once the folder is read".into()),
                (true, false) => None,
            };
        }
        if !self.composer.editor.field.value.trim().is_empty() || !self.composer.files.is_empty() {
            return None;
        }
        if self.agent.is_empty() {
            return Some("Return with nothing typed just opens a Terminal".into());
        }
        Some(format!("Return with nothing typed just opens {}", title(&self.agent)))
    }

    /// The account's own arguments and this start's after them, where
    /// there are some.
    fn arguments(&self) -> Option<String> {
        let own = self.chosen_profile().map_or("", |profile| profile.arguments.trim());
        let this = if self.agent.is_empty() { "" } else { self.arguments.trim() };
        let both = [own, this].into_iter().filter(|said| !said.is_empty()).collect::<Vec<_>>().join(" ");
        Some(both).filter(|both| !both.is_empty())
    }

    /// What the place's room says: where the work goes, or that the folder
    /// chosen for it is being read.
    pub(super) fn place_says(&self) -> String {
        if self.source.is_none() { "Reading the folder…".into() } else { self.label(Part::Place) }
    }

    fn place_width(&self, label: &str) -> f64 {
        // A point more than measured: drawn at the screen's pixels, a line
        // that ends in "…" may need a fraction more and would be cut.
        8. + 14. + 6. + Style::Message.wide(label).ceil() + 1. + if self.opens(Part::Place) { 5. + 10. } else { 0. } + 8.
    }

    fn setup_width(&self, command: &str) -> f64 {
        14. + 8. + Style::Note.wide(&setup_says(command)) + 4.
    }

    pub(super) fn form(&self, bar: &Bar, room: Room) -> Form {
        let (area, scale) = (room.area, room.scale);
        let px = |n: f64| (n * scale).round() as i32;
        let high = f64::from(area.height) / scale;
        let wide = (f64::from(area.width) / scale - 2. * SIDE).clamp(120., COLUMN);
        let column = Rect { x: area.x + (area.width - px(wide)) / 2, y: area.y, width: px(wide), height: area.height };
        let card = self.composer.card_height(wide, scale);
        let empty = Composer::new(None).card_height(wide, scale);
        // The row: the branch, the setup's line, the profile's arguments,
        // and at its end what Return does or what went wrong; that goes on
        // a line of its own where the rest leaves it no room.
        // Without a project there is no place yet, but while its folder is
        // read, which the place's room says.
        let placed = self.source.is_some() || self.adding;
        let place = if placed { self.place_width(&self.place_says()) } else { 0. };
        let setup = self.setup_line().map(|line| self.setup_width(&line.command));
        let edit = Style::Note.wide("Edit…") + 8.;
        let args = self.arguments().map(|args| Style::Code.wide(&args) + 16.);
        let end = match self.note() {
            Some((says, _)) => Style::Message.wide(&says) + 8.,
            None => self.opens_says().map_or(0., |says| Style::Message.wide(&says) + 8.),
        };
        let left = place + setup.map_or(0., |w| 4. + w + edit) + args.map_or(0., |w| 4. + w);
        let wraps = left + 12. + end > wide - 12.;
        let row = if wraps { 2. * ROW } else { ROW };
        let field = self.editing().map(|editor| f64::from(editor.height(px(wide), scale)) / scale).map(|h| h.clamp(28., 5. * 18. + 10.));
        let below = field.map_or(0., |h| 10. + h);
        let recent = |n: usize| if n == 0 { 0. } else { RECENT_GAP + HEAD + HEAD_GAP + n as f64 * RECENT };
        let whole = LEAD + LEAD_GAP + card + ROW_GAP + row + below;
        let anchor = (high * MIDDLE - (LEAD + LEAD_GAP + empty / 2.)).max(MARGIN);
        // Low, the conversations give way first, the last of them first.
        let mut shown = self.recent(bar).len();
        while shown > 0 && anchor + whole + recent(shown) > high - MARGIN {
            shown -= 1;
        }
        let total = whole + recent(shown);
        // Lower still, the headline rises as far as the margin, as it
        // would with nothing written: what is written and the files grow
        // down, and the page scrolls to them.
        let still = whole - card + empty;
        let mut top = anchor;
        if top + still > high - MARGIN {
            top = (high - MARGIN - still).max(MARGIN);
        }
        let most = px((top + total + MARGIN - high).max(0.));
        let shift = px(self.scrolled).clamp(0, most);
        let y = area.y + px(top) - shift;
        // The headline, its chip as wide as the name in it, the whole of it
        // in the middle of the column.
        let says = Style::Display.wide("What’s next in");
        let name = Style::Display.wide(&self.label(Part::Project));
        let tile = if self.source.is_some() { 6. + 24. + 8. } else { 12. };
        let chip = (tile + name + 6. + 8. + 10. + 10.).min(wide - says - 9.).max(60.);
        let lead_width = px(says + 9. + chip).min(column.width);
        let lead = Rect { x: column.x + (column.width - lead_width) / 2, y, width: lead_width, height: px(LEAD) };
        let project = Rect { x: lead.x + lead.width - px(chip), width: px(chip), ..lead };
        // The composer, as a chat draws it.
        let options = self.options();
        let hint = self.hint();
        let foot = y + px(LEAD + LEAD_GAP + card);
        let mut scratch = Vec::new();
        let mut p = Paint { marks: &mut scratch, scale };
        let (dock, hits, _) = self.composer.paint(&mut p, &crate::app::theme::DARK, column, foot, &self.shown(&options, &hint, scale, true), None, false);
        let hit = |press: Press| hits.iter().find(|(pressed, _)| *pressed == press).map(|(_, r)| *r).unwrap_or_default();
        let files = if self.composer.files.is_empty() { vec![] } else { attached::tiles(&self.composer.files, dock.card.x + px(12.), dock.card.y + px(13.), dock.card.width - px(24.), scale) };
        let unfile = (0..self.composer.files.len()).map(|n| hit(Press::Unfile(n))).collect();
        let row_y = dock.card.y + dock.card.height + px(ROW_GAP);
        let mut x = column.x + px(6.);
        let line = |x: i32, width: f64| Rect { x, y: row_y, width: px(width), height: px(ROW) };
        let branch = line(x, place.min(wide - 12.));
        x += branch.width + px(4.);
        let (setup, edit) = match (field, setup) {
            (Some(h), _) => (Some(Rect { x: column.x, y: row_y + px(row + 10.), width: column.width, height: px(h) }), None),
            (None, Some(w)) => {
                let says = line(x, w);
                let edit = line(says.x + says.width, edit);
                x = edit.x + edit.width + px(4.);
                (Some(says), Some(edit))
            }
            (None, None) => (None, None),
        };
        let args = args.map(|w| line(x, w));
        let note = if wraps {
            Rect { x: column.x + px(10.), y: row_y + px(ROW), width: column.width - px(20.), height: px(ROW) }
        } else {
            Rect { x: column.x + column.width - px(end + 4.), y: row_y, width: px(end), height: px(ROW) }
        };
        let menu = self.composer.menu.as_ref().map(|menu| {
            let (w, h) = composer::menu_size(menu, column.width, scale);
            let r = Rect { x: column.x, y: dock.card.y + dock.card.height + px(4.), width: w, height: h };
            let rows = (0..menu.items.len()).map(|n| Rect { x: r.x + px(6.), y: r.y + px(6. + 30. * n as f64), width: r.width - px(12.), height: px(30.) }).collect();
            (r, rows)
        });
        let recent = (shown > 0).then(|| {
            let heading = Rect { x: column.x + px(8.), y: row_y + px(row + below + RECENT_GAP), width: column.width - px(16.), height: px(HEAD) };
            let all = px(Style::Message.wide(ALL) + 4.);
            let all = Rect { x: heading.x + heading.width - all, width: all, ..heading };
            let rows = (0..shown)
                .map(|n| {
                    let r = Rect { x: column.x, y: heading.y + px(HEAD + HEAD_GAP + RECENT * n as f64), width: column.width, height: px(RECENT) };
                    let resume = px(11. + Style::Tab.wide("Resume") + 11.);
                    (r, Rect { x: r.x + r.width - px(6.) - resume, y: r.y + (r.height - px(24.)) / 2, width: resume, height: px(24.) })
                })
                .collect();
            Recent { heading, all, rows }
        });
        let mut chips = vec![(Part::Project, project), (Part::Agent, hit(Press::Model))];
        chips.extend(placed.then_some((Part::Place, branch)));
        // Without a project, under the row, the key of a Terminal.
        let shell = Rect { x: column.x, y: row_y + px(row + below + SHELL_GAP), width: column.width, height: px(ROW) };
        let shell = (self.source.is_none() && bar.projects.workspaces.is_empty() && shell.y + shell.height + px(MARGIN) <= area.y + area.height).then_some(shell);
        Form {
            area,
            column,
            lead,
            chips,
            words: dock.field,
            plus: hit(Press::Plus),
            start: hit(Press::Send),
            dock,
            files,
            unfile,
            menu,
            setup,
            edit,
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

    /// The part at a pixel. A chip with nothing to choose only says
    /// something.
    pub(super) fn at(&self, form: &Form, x: f64, y: f64) -> Option<Part> {
        if !form.area.contains(x, y) {
            return None;
        }
        // The arguments under the composer are the picker's too.
        let chip = form.chips.iter().find(|(part, rect)| rect.contains(x, y) && self.opens(*part)).map(|(part, _)| *part);
        let chip = chip.or_else(|| form.args.filter(|r| r.contains(x, y)).map(|_| Part::Agent));
        let line = form.setup.filter(|r| self.command.is_none() && r.contains(x, y)).map(|_| Part::Setup);
        let edit = form.edit.filter(|r| r.contains(x, y)).map(|_| Part::Edit);
        let unfile = form.unfile.iter().position(|r| r.contains(x, y)).map(Part::Unfile);
        let recent = form.recent.as_ref().and_then(|recent| {
            if recent.all.contains(x, y) {
                return Some(Part::All);
            }
            recent.rows.iter().position(|(row, _)| row.contains(x, y)).map(Part::Resume)
        });
        unfile
            .or(chip)
            .or(line)
            .or(edit)
            .or_else(|| form.start.contains(x, y).then_some(Part::Start))
            .or_else(|| form.plus.contains(x, y).then_some(Part::Plus))
            .or_else(|| form.words.contains(x, y).then_some(Part::Words))
            .or(recent)
    }

    /// What the composer lights under the pointer.
    fn pressed(&self) -> Option<Press> {
        match self.hover? {
            Part::Agent => Some(Press::Model),
            Part::Plus => Some(Press::Plus),
            Part::Start => Some(Press::Send),
            Part::Unfile(n) => Some(Press::Unfile(n)),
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
            let says = if bar.panel == sidebar::Panel::Files { "Files show once the workspace is made." } else { "Changes show once the workspace is made." };
            let at = Rect { x: panel.x + p.px(12.), y: panel.y + panel.height * 2 / 5, width: panel.width - p.px(24.), height: p.px(20.) };
            p.text(at, says, Style::Message, Align::Center, c.tertiary);
        }
        // What scrolls stays in the Main area.
        p.marks.push(Mark::Clip(Some(area)));
        // The headline and the project's chip in it.
        let lead = form.lead;
        let chip = form.chips[0].1;
        p.text(Rect { width: chip.x - lead.x, ..lead }, "What’s next in", Style::Display, Align::Start, c.label);
        let lit = self.hover == Some(Part::Project) || self.held == Some(Part::Project);
        if self.focus == Part::Project {
            card::ring(&mut p, chip, 10., theme);
        }
        p.fill(chip, 10., if lit { c.tab } else { tint(c.label, 0x1c) });
        let end = chip.x + chip.width - p.px(10.);
        // The project's tile, and its name; or what is to be chosen.
        let x = match &self.source {
            Some(source) => {
                let (letters, hue) = bar.tile(&source.root, &source.project);
                let (ink, under) = theme.hue(hue);
                let side = p.px(24.);
                let tile = Rect { x: chip.x + p.px(6.), y: chip.y + (chip.height - side) / 2, width: side, height: side };
                p.fill(tile, 7., under);
                p.text(tile, &letters, Style::Caption, Align::Center, ink);
                tile.x + side + p.px(8.)
            }
            None => chip.x + p.px(12.),
        };
        p.sized(Rect { x: end - p.px(10.), width: p.px(10.), ..chip }, Icon::Down, 11., c.secondary);
        let name = Rect { x, width: end - p.px(16.) - x, ..chip };
        let ink = if self.source.is_some() { c.label } else { c.secondary };
        p.text(name, &self.label(Part::Project), Style::Display, Align::Start, ink);
        // The composer, as a chat draws it.
        let options = self.options();
        let hint = self.hint();
        let writing = self.focus == Part::Words && room.keys;
        let foot = form.dock.card.y + form.dock.card.height;
        // Round the composer while it has the keys, as round a field.
        if writing {
            let [r, g, b] = theme.accent();
            let around = |by: f64| {
                let by = p.px(by);
                Rect { x: form.dock.card.x - by, y: form.dock.card.y - by, width: form.dock.card.width + 2 * by, height: form.dock.card.height + 2 * by }
            };
            let (glow, line) = (around(3.5), around(1.));
            p.fill(glow, 21.5, [r, g, b, 0x38]);
            p.fill(line, 19., [r, g, b, 0xb3]);
        }
        let pressed = self.pressed();
        let (_, _, caret) = self.composer.paint(&mut p, theme, form.column, foot, &self.shown(&options, &hint, scale, self.ready()), pressed.as_ref(), writing);
        for (part, r, radius) in [(Part::Agent, form.chips[1].1, 8.), (Part::Start, form.start, 16.)] {
            if self.focus == part {
                card::ring(&mut p, r, radius, theme);
            }
        }
        // The row under it.
        let placed = form.chips.iter().find(|(part, _)| *part == Part::Place).map(|(_, r)| *r);
        if let Some(place) = placed {
            let lit = self.opens(Part::Place) && (self.hover == Some(Part::Place) || self.held == Some(Part::Place));
            if self.focus == Part::Place {
                card::ring(&mut p, place, 8., theme);
            }
            if lit {
                p.fill(place, 8., tint(c.label, 0x10));
            }
            let icon = if self.branching() && self.place != Place::Folder { Icon::Branch } else { Icon::Folder };
            p.sized(Rect { x: place.x + p.px(8.), width: p.px(14.), ..place }, icon, 14., c.secondary);
            let mut end = place.x + place.width - p.px(8.);
            if self.opens(Part::Place) {
                p.sized(Rect { x: end - p.px(10.), width: p.px(10.), ..place }, Icon::Down, 11., c.tertiary);
                end -= p.px(15.);
            }
            let x = place.x + p.px(28.);
            let ink = if lit { c.label } else if self.source.is_none() { c.tertiary } else { c.secondary };
            p.text(Rect { x, width: end - x, ..place }, &self.place_says(), Style::Message, Align::Start, ink);
        }
        let mut field = None;
        match (form.setup, self.editing(), self.setup_line()) {
            (Some(r), Some(editor), _) => {
                let focused = self.focus == Part::Edit;
                if focused {
                    card::ring(&mut p, r, 8., theme);
                }
                p.fill(r, 8., tint(c.label, 0x12));
                let caret = editor.draw_focused(&mut p, r, theme, "A command to run first, as in a shell", focused);
                field = focused.then_some(caret);
            }
            (Some(r), None, Some(setup)) => {
                let side = p.px(14.);
                let square = Rect { x: r.x + p.px(4.), y: r.y + (r.height - side) / 2, width: side, height: side };
                if self.focus == Part::Setup {
                    card::ring(&mut p, square, 4., theme);
                }
                let lit = matches!(self.hover, Some(Part::Setup));
                p.fill(square, 4., if setup.on { tint(theme.accent(), 255) } else { tint(c.label, if lit { 0x40 } else { 0x28 }) });
                if setup.on {
                    p.sized(square, Icon::Check, 12., [0xff; 3]);
                }
                let says = Rect { x: square.x + side + p.px(8.), width: r.x + r.width - square.x - side - p.px(8.), ..r };
                p.text(says, &setup_says(&setup.command), Style::Note, Align::Start, if setup.on || lit { c.label } else { c.secondary });
                if let Some(edit) = form.edit
                    && (matches!(self.hover, Some(Part::Setup | Part::Edit)) || self.focus == Part::Setup)
                {
                    let ink = if self.hover == Some(Part::Edit) { theme.accent() } else { c.secondary };
                    p.text(Rect { x: edit.x + p.px(4.), width: edit.width - p.px(4.), ..edit }, "Edit…", Style::Note, Align::Start, ink);
                }
            }
            _ => {}
        }
        if let (Some(r), Some(args)) = (form.args, self.arguments()) {
            if self.hover == Some(Part::Agent) {
                p.fill(r, 8., tint(c.label, 0x10));
            }
            p.text(Rect { x: r.x + p.px(8.), width: r.width - p.px(8.), ..r }, &args, Style::Code, Align::Start, c.secondary);
        }
        let row_y = placed.map_or(form.note.y, |place| place.y);
        let align = if form.note.x + form.note.width < form.column.x + form.column.width - p.px(8.) || form.note.y == row_y { Align::End } else { Align::Start };
        match self.note() {
            Some((says, wrong)) => p.text(form.note, &says, Style::Message, align, if wrong { c.status[2] } else { c.secondary }),
            None => {
                if let Some(says) = self.opens_says() {
                    p.text(form.note, &says, Style::Message, align, c.tertiary);
                }
            }
        }
        // The conversations to go on with: the first one and the one under
        // the pointer can be resumed.
        if let Some(recent) = &form.recent {
            let heading = format!("Recent in {}", self.label(Part::Project)).to_uppercase();
            p.text(Rect { width: recent.all.x - recent.heading.x, ..recent.heading }, &heading, Style::Caption, Align::Start, c.tertiary);
            let ink = if self.hover == Some(Part::All) { c.label } else { c.secondary };
            p.text(recent.all, ALL, Style::Message, Align::End, ink);
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let over = (0..recent.rows.len()).find(|&n| self.hover == Some(Part::Resume(n)));
            for (n, ((row, resume), conversation)) in recent.rows.iter().zip(self.recent(bar)).enumerate() {
                let offered = n == 0 || over == Some(n);
                if offered {
                    p.fill(*row, 9., c.hover);
                }
                p.sized(Rect { x: row.x + p.px(10.), width: p.px(16.), ..*row }, Icon::agent(&conversation.agent), 15., c.secondary);
                let when = when(bar, conversation, now);
                let right = if offered { resume.x - p.px(10.) } else { row.x + row.width - p.px(14.) };
                let when_width = p.px(Style::Message.wide(&when)) + 2;
                p.text(Rect { x: right - when_width, width: when_width, ..*row }, &when, Style::Message, Align::End, c.tertiary);
                let x = row.x + p.px(36.);
                p.text(Rect { x, width: right - when_width - p.px(12.) - x, ..*row }, &visible(&conversation.title), Style::Quiet, Align::Start, c.label);
                if offered {
                    p.fill(*resume, 7., if over == Some(n) { c.tab } else { tint(c.label, 0x1c) });
                    p.text(*resume, "Resume", Style::Tab, Align::Center, c.label);
                }
            }
        }
        if let Some(shell) = form.shell {
            p.text(shell, &shell_says(), Style::Message, Align::Center, c.tertiary);
        }
        if let (Some(menu), Some((r, _))) = (&self.composer.menu, form.menu) {
            composer::paint_menu_in(&mut p, theme, menu, r, self.menu_none());
        }
        p.marks.push(Mark::Clip(None));
        // The branches, over the window.
        if let Some(list) = &self.branches {
            picker::behind(room.size, theme, p.marks);
            let found = self.found(&list.text.value);
            let layout = list.lay_out(room.size, scale, (found.len(), self.found("").len()), None);
            return Some(list.draw(&layout, theme, "Start from which branch?", "No branch found", None, |at| branch(found[at]), p.marks));
        }
        field.or(caret)
    }

    pub fn describe(&self, bar: &Bar, room: Room) -> String {
        let mut out = String::new();
        if let Some(list) = &self.branches {
            let found = self.found(&list.text.value);
            let layout = list.lay_out(room.size, room.scale, (found.len(), self.found("").len()), None);
            return list.describe(&layout, |at| branch(found[at]));
        }
        let form = self.form(bar, room);
        let reading = if matches!(self.known, Known::Reading(_)) { " reading" } else { "" };
        let _ = writeln!(out, "new-workspace page {}{reading}", form.area);
        let _ = writeln!(out, "new-lead page {} What’s next in {}", form.lead, self.label(Part::Project));
        let words = self.composer.text();
        let _ = writeln!(out, "new-words field {}{} text {}", form.words, self.composer.editor.field.describe(), visible(&words.replace('\n', "⏎")));
        let _ = writeln!(out, "new-hint field {} {}", form.words, self.hint());
        let _ = writeln!(out, "new-composer page {}", form.dock.card);
        // The accent round it, and its caret, while it has the keys.
        let _ = writeln!(out, "new-ring {} {}", if self.focus == Part::Words && room.keys { "accent" } else { "quiet" }, form.dock.card);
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
                _ => "place",
            };
            let focus = if self.focus == *part { " focus" } else { "" };
            let says = if *part == Part::Place { self.place_says() } else { self.label(*part) };
            let _ = writeln!(out, "chip {name} {rect}{focus} {says}");
        }
        let _ = writeln!(out, "button start {}{}", form.start, if self.ready() { "" } else { " off" });
        match (form.setup, self.editing(), self.setup_line()) {
            (Some(rect), Some(editor), _) => {
                let _ = writeln!(out, "setup-field page {rect}{} text {}", editor.field.describe(), visible(&editor.field.value.replace('\n', "⏎")));
            }
            (Some(rect), None, Some(setup)) => {
                let (on, focus) = (if setup.on { "on" } else { "off" }, if self.focus == Part::Setup { " focus" } else { "" });
                let _ = writeln!(out, "setup-line page {rect} {on}{focus} {}", setup_says(&setup.command));
                if let Some(edit) = form.edit {
                    let _ = writeln!(out, "setup-edit page {edit}");
                }
            }
            _ => {}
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
            let _ = writeln!(out, "new-recent-all page {} {ALL}", recent.all);
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let over = (0..recent.rows.len()).find(|&n| self.hover == Some(Part::Resume(n)));
            for (n, ((row, resume), conversation)) in recent.rows.iter().zip(self.recent(bar)).enumerate() {
                let _ = writeln!(out, "new-recent {n} {row} {} | {} | {}", conversation.agent, visible(&conversation.title), when(bar, conversation, now));
                if n == 0 || over == Some(n) {
                    let _ = writeln!(out, "new-resume {n} {resume}");
                }
            }
        }
        if let Some(shell) = form.shell {
            let _ = writeln!(out, "new-shell page {shell} {}", shell_says());
        }
        if form.most > 0 {
            let _ = writeln!(out, "new-scroll page {} {} of {}", form.area, (self.scrolled * room.scale).round() as i32, form.most);
        }
        if let Some(panel) = bar.panel_area() {
            let says = if bar.panel == sidebar::Panel::Files { "Files show once the workspace is made." } else { "Changes show once the workspace is made." };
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

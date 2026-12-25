//! What a person drags in the list, and where it would land: a project among
//! the projects and groups of its computer, onto another for a new group,
//! into a group and out of one; a group among what stands by itself; a
//! workspace among those of its project; an agent among those of its folder,
//! with its tab. A line stands where it would go, a ring around what it would
//! be put together with. Neither is kept: both are told from where the rows
//! stand and where the pointer is now, so they are true too once the list was
//! scrolled or told anew under it.
use super::moving::Top;
use super::*;
use crate::app::look;
use std::time::{Duration, Instant};

/// How near one of the list's ends the pointer scrolls it, in points, and
/// how many points a second it does right at that end.
const EDGE: f64 = 28.;
const SPEED: f64 = 420.;
/// How much of a heading, from its top and from its foot, is beside it: the
/// rest is on it.
const BESIDE: f64 = 0.28;
/// The card under the pointer.
const CARD: (f64, f64) = (200., 34.);

/// What a press in the list holds: dragged once the pointer went far enough.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Grip {
    computer: String,
    thing: Thing,
    from: (f64, f64),
    at: (f64, f64),
    dragged: bool,
    /// When the list last scrolled for it.
    scrolled: Option<Instant>,
}

/// Where what is dragged goes when it is let go of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Landing {
    /// As this says, in the words of its computer's command.
    Moved(Vec<String>),
    /// In a new group with this project, where that one stands.
    With(String),
    /// Its tab right after that of this Terminal, or right before it.
    Beside { terminal: u32, after: bool },
}

/// A landing as the list shows it.
struct Aim {
    landing: Landing,
    mark: Rect,
    /// Around what it is put together with, or a line between others.
    ring: bool,
    /// The heading of the group it comes to stand in.
    into: Option<Rect>,
}

/// What stands in the list: its heading or row, and the room it takes with
/// all that is under it.
struct Block {
    word: String,
    head: Rect,
    room: Rect,
    /// Of a group, its place among those of its computer; and its projects,
    /// where it is open.
    band: Option<usize>,
    under: Vec<Block>,
}

/// Whether a height is in it.
fn spans(r: Rect, y: f64) -> bool {
    y >= f64::from(r.y) && y < f64::from(r.y + r.height)
}

/// Between which of them a height is, by the middle of each.
fn between(blocks: &[Block], y: f64) -> usize {
    blocks.iter().filter(|block| y >= f64::from(block.room.y) + f64::from(block.room.height) / 2.).count()
}

impl Bar {
    /// Remembers what a press is on, where that can be dragged: not while
    /// the list shows less than all, nor of a computer that is not there or
    /// keeps no order.
    pub fn take_hold(&mut self, x: f64, y: f64) {
        self.list.grip = self.thing_at(x, y).map(|(computer, thing)| Grip { computer, thing, from: (x, y), at: (x, y), dragged: false, scrolled: None });
    }

    fn thing_at(&self, x: f64, y: f64) -> Option<(String, Thing)> {
        let kind = self.place_at(x, y).filter(|_| self.shows_all())?.kind;
        let (Kind::Band(at, one) | Kind::Project(at, one) | Kind::Fold(at, one) | Kind::Entry(at, one) | Kind::Agent(at, one, _)) = kind else { return None };
        let group = self.list.groups.get(at).filter(|group| group.arranges && group.connected())?;
        let thing = match kind {
            Kind::Band(..) => Thing::Group(group.bands.get(one)?.id.clone()),
            // One that stands by the order of the pinned Terminals stays.
            Kind::Project(..) | Kind::Fold(..) => Thing::Project(group.project(one).filter(|entry| entry.top != Some(Top::Terminal))?.root.clone()),
            Kind::Agent(.., agent) => {
                let entry = group.rows.get(one).filter(|entry| !entry.archived && entry.put.is_none() && !self.in_folded_band(group, entry))?;
                Thing::Agent(entry.agents.get(agent).filter(|agent| agent.moves())?.terminal)
            }
            _ => {
                let entry = group.rows.get(one).filter(|entry| entry.moves() && !self.in_folded_band(group, entry))?;
                Thing::Workspace(entry.workspace.clone())
            }
        };
        Some((group.name.clone(), thing))
    }

    /// The pointer went on with the button held: whether it drags something.
    pub fn drag_on(&mut self, x: f64, y: f64, far: f64) -> bool {
        let Some(grip) = &mut self.list.grip else { return false };
        grip.at = (x, y);
        grip.dragged |= (x - grip.from.0).hypot(y - grip.from.1) >= far;
        grip.dragged
    }

    fn dragged(&self) -> Option<&Grip> {
        self.list.grip.as_ref().filter(|grip| grip.dragged)
    }

    /// The computer whose list something is dragged in.
    pub fn drags_in(&self) -> Option<&str> {
        self.dragged().map(|grip| grip.computer.as_str())
    }

    /// Whether what is dragged left its computer's list meanwhile, by a
    /// shell, another window or a phone: there is nothing to hold any more.
    pub fn drags_gone(&self) -> bool {
        let Some(grip) = self.dragged() else { return false };
        let Some(group) = self.list.groups.iter().find(|group| group.name == grip.computer) else { return true };
        !match &grip.thing {
            Thing::Project(root) => group.rows.iter().any(|entry| !entry.temp && entry.root == *root),
            Thing::Group(id) => group.bands.iter().any(|band| band.id == *id),
            Thing::Workspace(id) => group.rows.iter().any(|entry| entry.workspace == *id),
            Thing::Agent(id) => group.rows.iter().flat_map(|entry| &entry.agents).any(|agent| agent.terminal == *id && agent.moves()),
        }
    }

    /// Lets go of what is held where it was. Whether it was dragged.
    pub fn put_back(&mut self) -> bool {
        self.list.grip.take().is_some_and(|grip| grip.dragged)
    }

    /// Lets go of what is dragged: what it is, its computer, and where it
    /// lands, if that is anywhere else.
    pub fn let_fall(&mut self) -> Option<(String, Thing, Landing)> {
        let landing = self.aim().map(|aim| aim.landing);
        let grip = self.list.grip.take().filter(|grip| grip.dragged)?;
        Some((grip.computer, grip.thing, landing?))
    }

    /// Scrolls the list on while what is dragged is held near one of its
    /// ends, the faster the nearer. Whether it goes on.
    pub fn scroll_under(&mut self, now: Instant) -> bool {
        let Some(grip) = self.dragged() else { return false };
        let (top, bottom) = (f64::from(self.list_top()), f64::from(self.list_bottom()));
        let edge = (EDGE * self.scale).min((bottom - top) / 4.).max(1.);
        let over = (top + edge - grip.at.1).max(0.);
        let under = (grip.at.1 - (bottom - edge)).max(0.);
        let pace = ((under - over) / edge).clamp(-2., 2.) * SPEED * self.scale;
        // A frame that came late makes no leap.
        let passed = grip.scrolled.map_or(Duration::ZERO, |before| now.saturating_duration_since(before)).min(Duration::from_millis(50));
        let goes = if pace < 0. { self.list.scroll > 0. } else { pace > 0. && self.list.scroll < self.list.most };
        if let Some(grip) = &mut self.list.grip {
            grip.scrolled = goes.then_some(now);
        }
        let to = (self.list.scroll + pace * passed.as_secs_f64()).clamp(0., self.list.most);
        if goes && to != self.list.scroll {
            self.list.scroll = to;
            self.lay_out_list();
        }
        goes
    }

    /// The room a row or a heading takes with all that stands under it, by
    /// its place among those of the list.
    fn room(&self, from: usize) -> Rect {
        let first = self.list.places[from];
        let under = |kind: Kind| match (first.kind, kind) {
            (Kind::Entry(at, row), Kind::Agent(of, its, _) | Kind::Helper(of, its, _)) => (at, row) == (of, its),
            // What shares its tab, and their Helpers.
            (Kind::Agent(at, row, one), Kind::Agent(of, its, _) | Kind::Helper(of, its, _)) if (at, row) == (of, its) => {
                let entry = &self.list.groups[at].rows[row];
                let other = match kind {
                    Kind::Helper(.., helper) => entry.helpers[helper].under,
                    Kind::Agent(.., agent) => Some(entry.agents[agent].terminal),
                    _ => None,
                };
                entry.agents.iter().any(|agent| Some(agent.terminal) == other && agent.goes_with(&entry.agents[one]))
            }
            (Kind::Entry(..) | Kind::Agent(..), _) => false,
            (_, Kind::Entry(..) | Kind::Agent(..) | Kind::Helper(..) | Kind::Task(..) | Kind::Shelf(..)) => true,
            (Kind::Band(at, band), Kind::Project(of, row)) => at == of && self.list.groups[of].rows[row].grouped == Some(band),
            _ => false,
        };
        let last = self.list.places[from + 1..].iter().take_while(|place| under(place.kind)).last().unwrap_or(&first).rect;
        Rect { height: last.y + last.height - first.rect.y, ..first.rect }
    }

    /// What stands in a computer's list as it shows it, from the top down:
    /// what is on top of it for a pin, and the rest.
    fn blocks(&self, at: usize) -> [Vec<Block>; 2] {
        let (mut pinned, mut free) = (Vec::new(), Vec::<Block>::new());
        let Some(group) = self.list.groups.get(at) else { return [pinned, free] };
        for (n, place) in self.list.places.iter().enumerate() {
            let block = |word: &str, band| Block { word: word.to_owned(), head: place.rect, room: self.room(n), band, under: Vec::new() };
            match place.kind {
                Kind::Band(of, band) if of == at => free.push(block(&group.bands[band].id, Some(band))),
                Kind::Project(of, row) if of == at => {
                    let entry = &group.rows[row];
                    match (entry.top, entry.grouped) {
                        (Some(_), _) => pinned.push(block(&entry.root, None)),
                        (None, None) => free.push(block(&entry.root, None)),
                        // In a folded group it shows as it needs the person:
                        // that is no place to put one beside.
                        (None, Some(_)) if self.in_folded_band(group, entry) => {}
                        (None, Some(_)) => free.last_mut().into_iter().for_each(|band| band.under.push(block(&entry.root, None))),
                    }
                }
                _ => {}
            }
        }
        [pinned, free]
    }

    /// The workspaces one moves among, in its project.
    fn row_blocks(&self, at: usize, id: &str) -> Vec<Block> {
        let Some(group) = self.list.groups.get(at) else { return Vec::new() };
        let Some(of) = group.rows.iter().find(|entry| entry.workspace == id) else { return Vec::new() };
        let block = |(n, place): (usize, &Place)| {
            let Kind::Entry(computer, row) = place.kind else { return None };
            let entry = group.rows.get(row).filter(|entry| computer == at && entry.root == of.root && entry.moves())?;
            Some(Block { word: entry.workspace.clone(), head: place.rect, room: self.room(n), band: None, under: Vec::new() })
        };
        self.list.places.iter().enumerate().filter_map(block).collect()
    }

    /// The agents one moves among, in its folder: those pinned as it is,
    /// what is in one tab together.
    fn agent_blocks(&self, at: usize, id: u32) -> Vec<Block> {
        let Some(group) = self.list.groups.get(at) else { return Vec::new() };
        let is = |entry: &&Entry| entry.agents.iter().any(|agent| agent.terminal == id);
        let Some((of, me)) = group.rows.iter().find(is).and_then(|entry| Some((entry, entry.agents.iter().find(|agent| agent.terminal == id)?))) else { return Vec::new() };
        let mut tab = None;
        let block = |(n, place): (usize, &Place)| {
            let Kind::Agent(computer, row, one) = place.kind else { return None };
            let entry = group.rows.get(row).filter(|entry| computer == at && entry.workspace == of.workspace)?;
            let agent = entry.agents.get(one).filter(|agent| agent.moves() && agent.pinned == me.pinned)?;
            if std::mem::replace(&mut tab, agent.tab) == agent.tab {
                return None;
            }
            Some(Block { word: agent.terminal.to_string(), head: place.rect, room: self.room(n), band: None, under: Vec::new() })
        };
        self.list.places.iter().enumerate().filter_map(block).collect()
    }

    /// The one of a computer's agents that stands first of all in its tab.
    fn first_of_tab(&self, computer: &str, id: u32) -> Option<u32> {
        let group = self.list.groups.iter().find(|group| group.name == computer)?;
        let entry = group.rows.iter().find(|entry| entry.agents.iter().any(|agent| agent.terminal == id))?;
        let me = entry.agents.iter().find(|agent| agent.terminal == id)?;
        entry.agents.iter().find(|agent| agent.goes_with(me)).map(|agent| agent.terminal)
    }

    /// All of the list that goes along with a thing.
    fn thing_room(&self, computer: &str, thing: &Thing) -> Option<Rect> {
        let first = match thing {
            Thing::Agent(id) => Some(Thing::Agent(self.first_of_tab(computer, *id)?)),
            _ => None,
        };
        self.thing_place(computer, first.as_ref().unwrap_or(thing)).map(|at| self.room(at))
    }

    /// Where what is dragged would land now: nowhere where it stands, over
    /// another computer's list or beside the list.
    fn aim(&self) -> Option<Aim> {
        let grip = self.dragged()?;
        let at = self.list.groups.iter().position(|group| group.name == grip.computer)?;
        if grip.at.0 >= f64::from(self.side()) + EDGE * self.scale {
            return None;
        }
        let y = grip.at.1.clamp(f64::from(self.list_top()), f64::from(self.list_bottom() - 1));
        let heading = |of: usize| self.list.places.iter().find(|place| place.kind == Kind::Computer(of)).map(|place| f64::from(place.rect.y));
        // The list of a window of its own is all of one computer.
        let first = if self.whole() { heading(at)? } else { f64::from(self.list_top()) };
        if y < first || heading(at + 1).is_some_and(|next| y >= next) {
            return None;
        }
        if spans(self.thing_room(&grip.computer, &grip.thing)?, y) {
            return None;
        }
        let me = &grip.thing;
        match me {
            Thing::Agent(id) => {
                // It stays in its folder: past the row over its agents, and
                // under the last of them, it goes nowhere.
                let rows = self.agent_blocks(at, *id);
                let (first, last) = (rows.first()?.head, rows.last()?.room);
                let top = first.y - first.height;
                let near = Rect { y: top, height: last.y + last.height + self.px(12.) - top, ..first };
                let me = Thing::Agent(self.first_of_tab(&grip.computer, *id)?);
                spans(near, y).then(|| self.aim_between(&rows, &me, between(&rows, y), None)).flatten()
            }
            Thing::Workspace(id) => {
                // It stays in its project: past that it goes nowhere.
                let root = &self.list.groups[at].rows.iter().find(|entry| entry.workspace == *id)?.root;
                let project = self.thing_room(&grip.computer, &Thing::Project(root.clone()))?;
                let near = Rect { height: project.height + self.px(12.), ..project };
                let rows = self.row_blocks(at, id);
                spans(near, y).then(|| self.aim_between(&rows, me, between(&rows, y), None)).flatten()
            }
            Thing::Group(_) => {
                let [_, free] = self.blocks(at);
                self.aim_between(&free, me, between(&free, y), None)
            }
            Thing::Project(root) => {
                let [mut pinned, free] = self.blocks(at);
                let group = &self.list.groups[at];
                if pinned.iter().any(|block| block.word == *root) {
                    // Among those pinned like it, of its group or of none.
                    pinned.retain(|block| group.band_of(&block.word) == group.band_of(root));
                    return self.aim_between(&pinned, me, between(&pinned, y), None);
                }
                self.aim_project(group, me, &free, y)
            }
        }
    }

    /// Where a project lands that stands under no pin.
    fn aim_project(&self, group: &Group, me: &Thing, free: &[Block], y: f64) -> Option<Aim> {
        // What is pinned stays over the rest: it stops under that.
        let Some(at) = free.iter().rposition(|block| y >= f64::from(block.head.y)) else { return self.aim_between(free, me, 0, None) };
        let block = &free[at];
        let part = (y - f64::from(block.head.y)) / f64::from(block.head.height.max(1));
        let (over, past) = (|| self.aim_between(free, me, at, None), || self.aim_between(free, me, at + 1, None));
        if part < BESIDE {
            return over();
        }
        let ring = |landing| Some(Aim { landing, mark: block.head, ring: true, into: None });
        let Some(band) = block.band else {
            // Over the rows under a project it is past them.
            let on = if block.room.height > block.head.height { 1. } else { 1. - BESIDE };
            return if part < on && block.word != me.word() { ring(Landing::With(block.word.clone())) } else { past() };
        };
        let (inside, open) = (group.band_of(&me.word()) == Some(band), !block.under.is_empty());
        if part >= 1. {
            // Under its last project, or what else shows of it, is outside.
            return if open && spans(block.room, y) { self.aim_between(&block.under, me, between(&block.under, y), Some(block.head)) } else { past() };
        }
        match (inside, open) {
            (false, _) if part < 1. - BESIDE => ring(Landing::Moved(["groups", "put", &me.word(), &block.word].map(str::to_owned).to_vec())),
            (_, true) => self.aim_between(&block.under, me, 0, Some(block.head)),
            (false, false) => past(),
            (true, false) => None,
        }
    }

    /// Lands it in the `at`th place of these, in the group with this
    /// heading if any: nowhere where it is there already.
    fn aim_between(&self, blocks: &[Block], me: &Thing, at: usize, into: Option<Rect>) -> Option<Aim> {
        if blocks.iter().position(|block| block.word == me.word()).is_some_and(|own| at == own || at == own + 1) {
            return None;
        }
        let (above, below) = (at.checked_sub(1).and_then(|above| blocks.get(above)), blocks.get(at));
        let height = self.px(2.).max(1);
        let foot = |block: &Block| block.room.y + block.room.height;
        let y = match (above, below) {
            (Some(above), Some(below)) => foot(above) + (below.head.y - foot(above) - height) / 2,
            (Some(above), None) => foot(above) + self.px(1.),
            (None, below) => below?.head.y - height,
        };
        let (after, other) = match (above, below) {
            (Some(above), _) => (true, above),
            (None, below) => (false, below?),
        };
        let landing = match me {
            Thing::Agent(_) => Landing::Beside { terminal: other.word.parse().ok()?, after },
            _ => Landing::Moved(["order", &me.word(), if after { "after" } else { "before" }, &other.word].map(str::to_owned).to_vec()),
        };
        // As far in as the group's own name where it comes into one.
        let left = self.px(if into.is_some() { bands::NAME } else { 12. });
        let mark = Rect { x: left, y, width: self.side() - self.px(12.) - left, height };
        Some(Aim { landing, mark, ring: false, into })
    }

    /// What goes along steps back, and where it would land stands out.
    pub(super) fn aim_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let Some(grip) = self.dragged() else { return };
        let mut p = Paint { marks, scale: self.scale };
        if let Some(taken) = self.thing_room(&grip.computer, &grip.thing) {
            p.fill(taken, 0., tint(theme.chrome.window, 0xa6));
        }
        let Some(aim) = self.aim() else { return };
        if let Some(heading) = aim.into {
            p.fill(heading, 9., tint(theme.accent(), 0x24));
        }
        if aim.ring {
            p.fill(aim.mark, 9., tint(theme.accent(), 0x24));
            look::edge_of(&mut p, aim.mark, 9., 2., tint(theme.accent(), 0xff));
        } else {
            p.fill(aim.mark, 1., tint(theme.accent(), 0xff));
        }
    }

    /// Where the card of what is dragged is: under the pointer, and no
    /// further than the list goes.
    fn grip_card(&self, grip: &Grip) -> Rect {
        let side = self.side();
        let (width, height) = (self.px(CARD.0).min(side - self.px(20.)), self.px(CARD.1));
        let held = (grip.from.0 as i32 - self.px(10.)).clamp(0, width - self.px(20.));
        let x = (grip.at.0 as i32 - held).clamp(self.px(4.), (side - width - self.px(4.)).max(self.px(4.)));
        let y = (grip.at.1 as i32 + self.px(6.)).clamp(self.px(4.), (self.above() - height - self.px(4.)).max(self.px(4.)));
        Rect { x, y, width, height }
    }

    /// The card of what is dragged, over everything else.
    pub fn grip_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let Some(grip) = self.dragged() else { return };
        let Some(group) = self.list.groups.iter().find(|group| group.name == grip.computer) else { return };
        let r = self.grip_card(grip);
        let mut p = Paint { marks, scale: self.scale };
        look::float(&mut p, r, look::Float::Menu, theme);
        match &grip.thing {
            Thing::Project(root) => {
                let Some(entry) = group.rows.iter().find(|entry| !entry.temp && entry.root == *root) else { return };
                self.heading_marks(entry, &Beside { arrow: None, sum: None, adds: false }, r, theme, &mut p);
            }
            Thing::Group(id) => {
                let Some(band) = group.bands.iter().find(|band| band.id == *id) else { return };
                let side = p.px(8.);
                p.fill(Rect { x: r.x + p.px(MIDDLE) - side / 2, y: r.y + (r.height - side) / 2, width: side, height: side }, 4., tint(bands::dot(band.hue, theme), 0xff));
                let x = r.x + p.px(WORDS);
                self.name_marks(&band.name, 0, Rect { x, width: r.x + r.width - p.px(10.) - x, ..r }, Style::Name, theme.chrome.label, &mut p);
            }
            Thing::Workspace(id) => {
                let Some(entry) = group.rows.iter().find(|entry| entry.workspace == *id) else { return };
                p.sized(Rect { x: r.x + p.px(MIDDLE - 8.), width: p.px(16.), ..r }, entry.one().map_or(Icon::Branch, |agent| agent.icon), 15., theme.chrome.secondary);
                let x = r.x + p.px(WORDS);
                self.name_marks(&entry.name, entry.shared, Rect { x, width: r.x + r.width - p.px(10.) - x, ..r }, Style::Tab, theme.chrome.label, &mut p);
            }
            Thing::Agent(id) => {
                let Some(agent) = group.rows.iter().flat_map(|entry| &entry.agents).find(|agent| agent.terminal == *id) else { return };
                p.sized(Rect { x: r.x + p.px(MIDDLE - 8.), width: p.px(16.), ..r }, agent.icon, 15., theme.chrome.secondary);
                let x = r.x + p.px(WORDS);
                self.name_marks(&agent.name, agent.shared, Rect { x, width: r.x + r.width - p.px(10.) - x, ..r }, Style::Tab, theme.chrome.label, &mut p);
            }
        }
    }

    /// The lines the window's tests read: what is dragged with its card, and
    /// where it would land.
    pub(super) fn describe_grip(&self, out: &mut String) {
        let Some(grip) = self.dragged() else { return };
        let what = match grip.thing {
            Thing::Project(_) => "project",
            Thing::Group(_) => "group",
            Thing::Workspace(_) => "workspace",
            Thing::Agent(_) => "agent",
        };
        let _ = writeln!(out, "list-drag {what} {} {}", self.grip_card(grip), grip.computer);
        if let Some(Aim { mark, ring, into, .. }) = self.aim() {
            let _ = writeln!(out, "list-{} {mark}{}", if ring { "ring here" } else { "line here" }, if into.is_some() { " inside" } else { "" });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::bands::tests::{grouped, see};
    use super::super::tests::{agent, listing};
    use super::*;
    use crate::app::sidebar::tidy::{Filter, Seeing};

    const FAR: f64 = 4.;

    fn project(name: &str) -> Thing {
        Thing::Project(format!("/code/{name}"))
    }

    fn band(name: &str) -> Thing {
        Thing::Group(format!("id-{name}"))
    }

    fn task(name: &str) -> Thing {
        Thing::Workspace(format!("id-{name}"))
    }

    fn at(bar: &Bar, thing: &Thing) -> Rect {
        bar.thing_rect("local", thing).unwrap_or_else(|| panic!("no {thing:?} in the list"))
    }

    /// Takes hold of a thing by its heading or its row.
    fn take(bar: &mut Bar, thing: &Thing) {
        let r = at(bar, thing);
        bar.take_hold(f64::from(r.x + 60), f64::from(r.y + r.height / 2));
    }

    /// Where the pointer goes: this far down the heading or the row of a
    /// thing, 1 being its foot.
    fn over(bar: &mut Bar, thing: &Thing, part: f64) {
        let r = at(bar, thing);
        assert!(bar.drag_on(100., f64::from(r.y) + part * f64::from(r.height), FAR));
    }

    /// Where it would land: as the change says it, in names, with what of
    /// the list says so.
    fn lands(bar: &Bar) -> String {
        let Some(aim) = bar.aim() else { return "-".into() };
        let name = |word: &str| word.trim_start_matches("/code/").trim_start_matches("id-").to_owned();
        let words = match &aim.landing {
            Landing::Moved(words) => words[1..].iter().map(|word| name(word)).collect::<Vec<_>>().join(" "),
            Landing::With(root) => format!("with {}", name(root)),
            Landing::Beside { terminal, after } => format!("{} {terminal}", if *after { "after" } else { "before" }),
        };
        format!("{words}{}{}", if aim.ring { " ring" } else { "" }, if aim.into.is_some() { " inside" } else { "" })
    }

    fn drag(bar: &mut Bar, thing: &Thing, to: &Thing, part: f64) -> String {
        take(bar, thing);
        over(bar, to, part);
        let lands = lands(bar);
        bar.put_back();
        lands
    }

    #[test]
    fn a_project_goes_between_others_and_on_the_middle_of_one_makes_a_group() {
        // Orbit has a task under it, and every project an agent.
        let mut bar = grouped(&[]);
        assert_eq!(drag(&mut bar, &project("kite"), &project("atlas"), 0.1), "kite after orbit");
        assert_eq!(drag(&mut bar, &project("kite"), &project("atlas"), 0.5), "with atlas ring");
        assert_eq!(drag(&mut bar, &project("kite"), &project("atlas"), 0.95), "with atlas ring");
        // Over the rows under one it goes after it.
        assert_eq!(drag(&mut bar, &project("kite"), &project("atlas"), 1.5), "kite after atlas");
        assert_eq!(drag(&mut bar, &project("orbit"), &project("kite"), 1.5), "orbit after kite");
        // Above the first and beside what it stands beside already.
        assert_eq!(drag(&mut bar, &project("kite"), &project("orbit"), -0.5), "kite before orbit");
        assert_eq!(drag(&mut bar, &project("kite"), &project("lumen"), 1.5), "-");
        assert_eq!(drag(&mut bar, &project("orbit"), &project("atlas"), 0.1), "-");
        assert_eq!(drag(&mut bar, &project("orbit"), &project("orbit"), 0.9), "-");
        // One with nothing under it has an after of its own.
        bar.fold_project("local", "/code/atlas");
        assert_eq!(drag(&mut bar, &project("kite"), &project("atlas"), 0.9), "kite after atlas");
        assert_eq!(drag(&mut bar, &project("kite"), &project("atlas"), 0.6), "with atlas ring");
    }

    #[test]
    fn a_project_goes_into_a_group_and_out_of_it() {
        // Orbit, then Atlas and Lumen in Work, then Kite.
        let mut bar = grouped(&[("Work", &["atlas", "lumen"])]);
        assert_eq!(drag(&mut bar, &project("kite"), &band("Work"), 0.1), "kite after orbit");
        assert_eq!(drag(&mut bar, &project("kite"), &band("Work"), 0.5), "put kite Work ring");
        assert_eq!(drag(&mut bar, &project("kite"), &band("Work"), 0.9), "kite before atlas inside");
        assert_eq!(drag(&mut bar, &project("kite"), &project("atlas"), 0.5), "kite before atlas inside");
        assert_eq!(drag(&mut bar, &project("kite"), &project("lumen"), 0.2), "kite after atlas inside");
        assert_eq!(drag(&mut bar, &project("kite"), &project("lumen"), 2.5), "kite after lumen inside");
        // Among those of its group, and out over and under it.
        assert_eq!(drag(&mut bar, &project("lumen"), &project("atlas"), 0.2), "lumen before atlas inside");
        assert_eq!(drag(&mut bar, &project("atlas"), &project("lumen"), 2.5), "atlas after lumen inside");
        assert_eq!(drag(&mut bar, &project("atlas"), &band("Work"), 0.5), "-");
        assert_eq!(drag(&mut bar, &project("lumen"), &band("Work"), 0.5), "lumen before atlas inside");
        assert_eq!(drag(&mut bar, &project("lumen"), &band("Work"), 0.1), "lumen after orbit");
        assert_eq!(drag(&mut bar, &project("atlas"), &project("kite"), 0.1), "atlas after Work");
        assert_eq!(drag(&mut bar, &project("atlas"), &project("kite"), 0.5), "with kite ring");
        // Under the last project of a group that is last, it is out of it.
        let mut bar = grouped(&[("Work", &["lumen", "kite"])]);
        assert_eq!(drag(&mut bar, &project("lumen"), &project("kite"), 6.), "lumen after Work");
        // Folded, it takes one in or lets it pass.
        bar.fold_project("local", "id-Work");
        assert_eq!(drag(&mut bar, &project("orbit"), &band("Work"), 0.1), "orbit after atlas");
        assert_eq!(drag(&mut bar, &project("orbit"), &band("Work"), 0.5), "put orbit Work ring");
        assert_eq!(drag(&mut bar, &project("orbit"), &band("Work"), 0.9), "orbit after Work");
        // One that shows in it as it asks can be taken out, and is no place
        // for another.
        agent(&mut bar, 6, "blocked", "Allow edit?");
        see(&mut bar);
        assert_eq!(drag(&mut bar, &project("kite"), &project("atlas"), 0.1), "kite after orbit");
        assert_eq!(drag(&mut bar, &project("orbit"), &project("kite"), 0.5), "orbit after Work");
    }

    #[test]
    fn a_group_goes_past_what_stands_by_itself_and_into_nothing() {
        let mut bar = grouped(&[("Work", &["atlas", "lumen"])]);
        assert_eq!(drag(&mut bar, &band("Work"), &project("orbit"), 0.5), "Work before orbit");
        assert_eq!(drag(&mut bar, &band("Work"), &project("kite"), 0.3), "-");
        assert_eq!(drag(&mut bar, &band("Work"), &project("kite"), 2.), "Work after kite");
        assert_eq!(drag(&mut bar, &band("Work"), &project("lumen"), 0.5), "-");
        let mut bar = grouped(&[("Work", &["orbit", "atlas"]), ("Trials", &["kite"])]);
        assert_eq!(drag(&mut bar, &band("Trials"), &project("orbit"), 0.5), "Trials before Work");
        assert_eq!(drag(&mut bar, &band("Trials"), &project("atlas"), 1.5), "Trials after Work");
    }

    #[test]
    fn what_is_pinned_stays_over_the_rest() {
        let mut bar = grouped(&[("Work", &["atlas"])]);
        bar.projects.pinned_roots.extend(["/code/orbit".to_owned(), "/code/kite".to_owned()]);
        see(&mut bar);
        // Orbit and Kite, then Work with Atlas, then Lumen.
        assert_eq!(drag(&mut bar, &project("lumen"), &project("orbit"), 0.5), "lumen before Work");
        assert_eq!(drag(&mut bar, &project("orbit"), &project("lumen"), 0.5), "orbit after kite");
        assert_eq!(drag(&mut bar, &project("kite"), &project("lumen"), 0.5), "-");
        assert_eq!(drag(&mut bar, &project("kite"), &project("orbit"), 0.5), "kite before orbit");
        // One that a pinned Terminal lifts stands by the order of those.
        bar.sidebar.pinned = vec![4];
        see(&mut bar);
        take(&mut bar, &project("lumen"));
        assert!(!bar.drag_on(100., 0., FAR) && bar.aim().is_none());
    }

    #[test]
    fn a_workspace_goes_past_those_of_its_project_and_stays_in_it() {
        let mut bar = listing(&[
            ("orbit", "", "orbit", "main", &[1]),
            ("orbit", "/ws/a", "First", "ms/a", &[2]),
            ("orbit", "/ws/b", "Second", "ms/b", &[3, 4]),
            ("orbit", "/ws/c", "Third", "ms/c", &[5]),
            ("atlas", "", "atlas", "main", &[6]),
        ]);
        bar.projects.arranges = true;
        for id in 1..=6 {
            agent(&mut bar, id, "idle", "");
        }
        see(&mut bar);
        assert_eq!(drag(&mut bar, &task("Third"), &task("First"), 0.2), "Third before First");
        assert_eq!(drag(&mut bar, &task("Third"), &task("First"), 0.8), "Third after First");
        // One with rows of its own goes by the middle of all of it.
        assert_eq!(drag(&mut bar, &task("First"), &task("Second"), 0.9), "-");
        assert_eq!(drag(&mut bar, &task("First"), &task("Second"), 2.5), "First after Second");
        // Its project's own agents are over all of them.
        assert_eq!(drag(&mut bar, &task("Third"), &project("orbit"), 1.5), "Third before First");
        assert_eq!(drag(&mut bar, &task("First"), &task("Third"), 1.2), "First after Third");
        assert_eq!(drag(&mut bar, &task("First"), &project("atlas"), 0.9), "-");
        // It has all its rows with it.
        let (second, third) = (at(&bar, &task("Second")), at(&bar, &task("Third")));
        assert_eq!(bar.thing_room("local", &task("Second")).unwrap().height, third.y - second.y - 1);
    }

    /// `docs/cases/moving.txt` has the same for a finger on a phone.
    #[test]
    fn an_agent_goes_past_those_of_its_folder_and_stays_in_it() {
        let mut bar = listing(&[
            ("orbit", "", "orbit", "main", &[1, 2, 3]),
            ("orbit", "/ws/a", "First", "ms/a", &[4, 5]),
            ("atlas", "", "atlas", "main", &[6]),
        ]);
        bar.projects.arranges = true;
        for id in 1..=6 {
            agent(&mut bar, id, "idle", "");
        }
        see(&mut bar);
        let one = Thing::Agent;
        assert_eq!(drag(&mut bar, &one(3), &one(2), 0.2), "after 1");
        assert_eq!(drag(&mut bar, &one(3), &one(2), 0.8), "-");
        assert_eq!(drag(&mut bar, &one(3), &one(1), 0.2), "before 1");
        assert_eq!(drag(&mut bar, &one(1), &one(2), 0.8), "after 2");
        assert_eq!(drag(&mut bar, &one(1), &one(3), 0.8), "after 3");
        // Over its project's heading it is over the first of them. Among
        // those of a task it is in another folder, and so are those there.
        assert_eq!(drag(&mut bar, &one(3), &project("orbit"), 0.5), "before 1");
        assert_eq!(drag(&mut bar, &one(3), &one(4), 0.5), "-");
        assert_eq!(drag(&mut bar, &one(5), &one(4), 0.2), "before 4");
        assert_eq!(drag(&mut bar, &one(5), &task("First"), 0.5), "before 4");
        assert_eq!(drag(&mut bar, &one(5), &one(1), 0.5), "-");
        assert_eq!(drag(&mut bar, &one(1), &project("atlas"), 0.8), "-");
        // Its tab stands there at once, and its Core is told which one of all
        // it is to be: also of what is closed here and there still.
        crate::app::sidebar::lock(&bar.told).sidebar.rows = [7, 1, 2, 3, 4, 5, 6].map(Node::Terminal).to_vec();
        assert_eq!(bar.stand_beside(3, 1, false), Some(2));
        see(&mut bar);
        assert!(at(&bar, &one(3)).y < at(&bar, &one(1)).y && at(&bar, &one(1)).y < at(&bar, &one(2)).y);
        assert_eq!(bar.stand_beside(3, 2, true), Some(4));
        assert_eq!(bar.stand_beside(3, 9, true), None);
    }

    #[test]
    fn what_shares_an_agents_tab_goes_along_and_what_is_pinned_stays_among_its_own() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2, 3, 4])]);
        bar.projects.arranges = true;
        for id in 1..=4 {
            agent(&mut bar, id, "idle", "");
        }
        let half = |id| (Node::Terminal(id), 1);
        bar.sidebar.rows = vec![Node::Terminal(1), Node::Row(vec![half(2), half(3)]), Node::Terminal(4)];
        see(&mut bar);
        let one = Thing::Agent;
        // The two of a Split are gone past as one, and taken by either.
        assert_eq!(drag(&mut bar, &one(4), &one(2), 0.8), "after 1");
        assert_eq!(drag(&mut bar, &one(4), &one(3), 0.2), "-");
        assert_eq!(drag(&mut bar, &one(1), &one(2), 0.8), "-");
        assert_eq!(drag(&mut bar, &one(1), &one(3), 0.2), "after 2");
        assert_eq!(drag(&mut bar, &one(3), &one(1), 0.3), "before 1");
        assert_eq!(drag(&mut bar, &one(3), &one(4), 0.8), "after 4");
        assert_eq!(drag(&mut bar, &one(3), &one(2), 0.1), "-");
        let (second, fourth) = (at(&bar, &one(2)), at(&bar, &one(4)));
        assert_eq!(bar.thing_room("local", &one(3)).map(|room| (room.y, room.y + room.height)), Some((second.y, fourth.y - 1)));
        // A pin keeps it over the others, and among those that have one.
        bar.sidebar.pinned = vec![1, 3];
        see(&mut bar);
        assert_eq!(drag(&mut bar, &one(4), &one(3), 0.2), "-");
        assert_eq!(drag(&mut bar, &one(3), &one(1), 0.3), "before 1");
        assert_eq!(drag(&mut bar, &one(3), &one(4), 0.8), "-");
    }

    #[test]
    fn an_agent_takes_its_helpers_along_and_one_opened_from_another_folder_stays_with_its_opener() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2]), ("atlas", "", "atlas", "main", &[3, 4])]);
        bar.projects.arranges = true;
        let mut layout = crate::layout::Layout::default();
        (1..=3).for_each(|id| layout.add(id));
        layout.add_helper(4, 1);
        layout.add_helper(5, 2);
        bar.sidebar.helpers = layout.sidebar().helpers;
        bar.sidebar.rows.retain(|row| *row != Node::Terminal(4));
        for id in 1..=5 {
            agent(&mut bar, id, "working", "Reading");
        }
        see(&mut bar);
        let one = Thing::Agent;
        // The second one's Helper stands under it: the middle of both is
        // further down.
        let (second, atlas) = (at(&bar, &one(2)), at(&bar, &project("atlas")));
        let room = bar.thing_room("local", &one(2)).unwrap();
        assert!(room.height > second.height + 20 && room.y + room.height <= atlas.y, "{room:?}");
        assert_eq!(drag(&mut bar, &one(1), &one(2), 0.7), "-");
        assert_eq!(drag(&mut bar, &one(1), &one(2), 1.2), "after 2");
        // The other one's tab is that of the first here: it is not moved
        // from there, and nothing goes beside it.
        take(&mut bar, &one(4));
        assert!(!bar.drag_on(100., 0., FAR));
        assert_eq!(drag(&mut bar, &one(3), &one(4), 0.8), "-");
    }

    #[test]
    fn nothing_is_dragged_before_the_pointer_went_far_nor_where_it_cannot_be() {
        let mut bar = grouped(&[("Work", &["atlas", "lumen"])]);
        take(&mut bar, &project("kite"));
        let (x, y) = bar.list.grip.as_ref().unwrap().from;
        assert!(!bar.drag_on(x + 2., y - 3., FAR) && bar.drags_in().is_none() && !bar.put_back());
        take(&mut bar, &project("kite"));
        // Once it goes it goes on, also back where it was.
        assert!(bar.drag_on(x, y - 4., FAR) && bar.drag_on(x, y, FAR) && bar.drags_in() == Some("local"));
        // Beside the list and over nothing of its computer it lands nowhere.
        let orbit = f64::from(at(&bar, &project("orbit")).y);
        assert!(bar.drag_on(100., orbit, FAR) && bar.aim().is_some());
        assert!(bar.drag_on(f64::from(bar.side()) + 40., orbit, FAR) && bar.aim().is_none());
        assert!(bar.put_back() && !bar.put_back());
        let none = |bar: &mut Bar, what: &str| {
            take(bar, &project("kite"));
            assert!(!bar.drag_on(x, orbit, FAR), "{what}");
        };
        agent(&mut bar, 6, "working", "Reading");
        bar.see(Seeing { filter: Filter::Working, ..Seeing::default() });
        see(&mut bar);
        none(&mut bar, "with less than all shown");
        bar.see(Seeing::default());
        bar.projects.arranges = false;
        see(&mut bar);
        none(&mut bar, "of a computer that keeps no order");
    }

    #[test]
    fn a_list_told_anew_under_what_is_dragged_says_anew_where_it_lands() {
        let mut bar = grouped(&[]);
        take(&mut bar, &project("kite"));
        over(&mut bar, &project("atlas"), 0.1);
        assert_eq!(lands(&bar), "kite after orbit");
        // Orbit left the list at another window: the pointer is over what
        // came in its place.
        bar.projects.workspaces.retain(|ws| ws.root != "/code/orbit");
        bar.projects.index();
        see(&mut bar);
        assert_ne!(lands(&bar), "kite after orbit");
        // And with it gone itself there is nowhere to land.
        bar.projects.workspaces.retain(|ws| ws.root != "/code/kite");
        bar.projects.index();
        see(&mut bar);
        assert_eq!(lands(&bar), "-");
        assert_eq!(bar.let_fall(), None);
        assert!(bar.drags_in().is_none());
    }

    #[test]
    fn the_list_scrolls_under_what_is_held_near_its_ends_and_no_further_than_it_goes() {
        let mut bar = grouped(&[]);
        bar.lay_out((1280, 420), 1.);
        bar.lay_out_list();
        assert!(bar.list.most > 60., "{}", bar.list.most);
        take(&mut bar, &project("orbit"));
        let (top, bottom) = (f64::from(bar.list_top()), f64::from(bar.list_bottom()));
        let start = Instant::now();
        let frame = |n: u64| start + Duration::from_millis(16 * n);
        // In its middle it stands.
        assert!(bar.drag_on(100., (top + bottom) / 2., FAR) && !bar.scroll_under(frame(0)) && bar.list.scroll == 0.);
        // Nor does it go on where it is at its end.
        assert!(bar.drag_on(100., top + 2., FAR) && !bar.scroll_under(frame(1)));
        assert!(bar.drag_on(100., bottom - 14., FAR) && bar.scroll_under(frame(2)) && bar.scroll_under(frame(3)));
        let slow = bar.list.scroll;
        assert!(slow > 2. && slow < 5., "{slow}");
        // The nearer the end the faster; and a frame that came late is none
        // to leap by.
        assert!(bar.drag_on(100., bottom, FAR) && bar.scroll_under(frame(4)));
        assert!(bar.list.scroll - slow > 1.5 * slow, "{slow} then {}", bar.list.scroll);
        let before = bar.list.scroll;
        bar.scroll_under(frame(400));
        assert!(bar.list.scroll - before < 25., "{}", bar.list.scroll - before);
        for n in 401..600 {
            bar.scroll_under(frame(n));
        }
        assert_eq!(bar.list.scroll, bar.list.most);
        assert!(!bar.scroll_under(frame(601)));
        // And back up the same way.
        assert!(bar.drag_on(100., top, FAR));
        for n in 602..900 {
            bar.scroll_under(frame(n));
        }
        assert_eq!(bar.list.scroll, 0.);
    }
}

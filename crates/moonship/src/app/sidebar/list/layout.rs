//! Where everything in the list stands: the projects of all computers under
//! each other, an open one with its rows below it, and over them what is
//! pressed by itself.
use super::*;

/// Where the list begins, from the window's edge.
pub(super) const LEFT: f64 = 10.;
/// From the left edge of a heading or a row to the middle of what stands at
/// its head, a project's tile or an agent's mark, and to its name.
pub(in crate::app::sidebar) const MIDDLE: f64 = 18.;
pub(in crate::app::sidebar) const WORDS: f64 = 36.;
/// How much further in stands what belongs to what is above it: its head is
/// under that one's name. So stands all that is in a project, that nobody
/// takes a conversation for one, and a step more what belongs to a row.
pub(super) const STEP: f64 = 26.;
/// How high a heading is while its drawer is open and while it is shut; a
/// row; and each line under a name: the branch it is on, and what is said to
/// the person.
pub(super) const OPEN: f64 = 30.;
const SHUT: f64 = 28.;
const ROW: f64 = 28.;
pub(super) const UNDER: f64 = 14.;
/// The room over an open drawer, and over a shut one under an open one: what
/// is shut stands close together.
const OVER_OPEN: f64 = 9.;
const OVER_SHUT: f64 = 11.;
/// A button at a heading's end, and how far before a shut one's sign its "+"
/// stands: the sign stays where it is under the pointer, so that a press that
/// was on its way to it never meets the "+".
const BUTTON: f64 = 26.;
/// A line of why the projects of a computer did not come, and how many of them
/// there are at most.
pub(super) const UNREAD_LINE: f64 = 18.;
pub(super) const UNREAD_LINES: usize = 5;
pub(super) const SIGNED: f64 = 28.;

/// What of a project stands under its heading while that is open.
#[derive(Default)]
pub(super) struct Under {
    pub(super) rows: Vec<Kind>,
    /// How many more there are that were not written in for long.
    older: usize,
    tasks: Vec<usize>,
    /// Those that were put away, on the shelf at its foot.
    away: Vec<Kind>,
}

impl Under {
    fn none(&self) -> bool {
        self.rows.is_empty() && self.older == 0 && self.tasks.is_empty() && self.away.is_empty()
    }
}

impl List {
    /// How a row goes: a piece of work as the agent does that asks most, and an
    /// agent with the Helpers it has at work.
    pub(super) fn state_of(&self, kind: Kind) -> State {
        let Some((_, entry)) = self.entry(kind) else { return State::Quiet };
        match kind {
            Kind::Agent(_, _, at) => {
                let Some(agent) = entry.agents.get(at) else { return State::Quiet };
                let helpers = entry.helpers.iter().filter(|helper| helper.under == Some(agent.terminal)).map(|helper| helper.state);
                helpers.fold(agent.state, State::max)
            }
            Kind::Helper(_, _, at) => entry.helpers.get(at).map_or(State::Quiet, |helper| helper.state),
            _ => entry.helpers.iter().map(|helper| helper.state).fold(entry.state, State::max),
        }
    }

    /// What a row says to the person under its name: a question, an answer
    /// nobody read, a failure.
    pub(super) fn second(&self, kind: Kind) -> Option<&str> {
        // As high whether it says what it does or not, so that nothing under it
        // moves.
        if let Kind::Member(..) = kind {
            return Some(self.member(kind).map_or("", |member| &member.does));
        }
        let (_, entry) = self.entry(kind)?;
        let agent = match kind {
            Kind::Agent(_, _, at) => entry.agents.get(at)?,
            Kind::Helper(_, _, at) => entry.helpers.get(at)?,
            Kind::Entry(..) if let Some(first) = entry.one() => first,
            Kind::Entry(..) => return entry.told.then_some(&entry.line),
            Kind::Project(..) => return (entry.told && entry.coming.is_some() && entry.agents.is_empty()).then_some(&entry.line),
            _ => return None,
        };
        agent.told.then_some(&agent.line)
    }

    /// Which branch a row works on, in a line under its name: of work in a
    /// folder of its own, where the name is not the branch's already.
    pub(super) fn on(&self, kind: Kind) -> Option<&str> {
        let (_, entry) = self.entry(kind).filter(|_| matches!(kind, Kind::Entry(..)))?;
        (!entry.on.is_empty() && entry.on != entry.name).then_some(&entry.on)
    }

    /// How many lines stand under the name in a row.
    pub(super) fn lines(&self, kind: Kind) -> usize {
        usize::from(self.on(kind).is_some()) + usize::from(self.second(kind).is_some())
    }

    /// A row of a drawer, and those that belong to it, each with how many
    /// steps in it stands: under a branch its agents and what else wants the
    /// person there, in the order of the tabs, and under each agent the Helpers
    /// it opened. Several that work in the project's own folder stand beside
    /// each other: none is of another.
    pub(super) fn rows_of(&self, kind: Kind) -> Vec<(usize, Kind)> {
        let (Some((group, row)), Some((_, entry))) = (kind.of(), self.entry(kind)) else { return vec![] };
        let helpers = |of: Option<u32>, deep: usize| entry.helpers.iter().enumerate().filter(move |(_, helper)| helper.under == of).map(move |(n, _)| (deep, Kind::Helper(group, row, n)));
        let mut rows = vec![(0, kind)];
        // The sub-agents of one whose person wants them there come before the
        // Helpers it opened.
        let members = |of: Kind, deep: usize| self.members_of(of).into_iter().map(move |member| (deep, member));
        match kind {
            Kind::Agent(_, _, at) => {
                rows.extend(members(kind, 1));
                rows.extend(helpers(entry.agents.get(at).map(|agent| agent.terminal), 1));
            }
            Kind::Entry(..) => {
                rows.extend(members(kind, 1));
                rows.extend(entry.one().into_iter().flat_map(|first| helpers(Some(first.terminal), 1)));
                let deep = usize::from(entry.apart);
                for at in entry.others() {
                    let agent = Kind::Agent(group, row, at);
                    rows.push((deep, agent));
                    rows.extend(members(agent, deep + 1));
                    rows.extend(helpers(Some(entry.agents[at].terminal), deep + 1));
                }
                rows.extend(helpers(None, 1));
            }
            _ => {}
        }
        rows
    }
}

impl Bar {
    /// Whether the drawer of a project stands open now. While the list shows
    /// less than all, what it does show is in sight; and the window of one
    /// project has no other to look past.
    pub(super) fn stands_open(&self, drawer: &Drawer) -> bool {
        match self.list.seeing.filter {
            tidy::Filter::All if self.holds == Holds::Everything => drawer.open,
            _ => !self.list.shut_by_hand(drawer),
        }
    }

    /// What stands under the heading of a project while its drawer is open.
    pub(super) fn under(&self, drawer: &Drawer) -> Under {
        let (group, first) = (drawer.group, drawer.first);
        let seeing = self.list.seeing;
        if seeing.filter == tidy::Filter::All {
            let upper = drawer.rows.len() - drawer.older.min(drawer.rows.len());
            let away = if seeing.hide_done { vec![] } else { self.put_away(group, first) };
            return Under { rows: drawer.rows[..upper].to_vec(), older: drawer.older, tasks: self.tasks_in(group, first), away };
        }
        let midnight = tidy::midnight(crate::core::seconds());
        // What a program began is of later than they wrote in its project.
        let wrote = |kind: Kind| {
            let Some((_, entry)) = self.list.entry(kind) else { return 0 };
            let agent = if let Kind::Agent(_, _, at) = kind { entry.agents.get(at) } else { None };
            let wrote = agent.map_or(entry.times, |agent| agent.times).wrote;
            if wrote <= entry.whole.wrote { wrote } else { 0 }
        };
        let mut rows: Vec<Kind> = drawer.rows.iter().copied().filter(|&kind| seeing.filter.passes(self.list.state_of(kind), wrote(kind), midnight)).collect();
        // A question snoozed still needs the person: it stands with the rest.
        if seeing.filter == tidy::Filter::NeedsYou {
            rows.extend(self.put_away(group, first).into_iter().filter(|&kind| self.list.state_of(kind) == State::Waiting));
        }
        Under { rows, ..Under::default() }
    }

    pub(in crate::app::sidebar) fn lay_out_list(&mut self) {
        if let Some(at) = self.list.groups.iter().position(|group| group.name == self.list.active) {
            let mut group = self.own_group(&self.list.groups[at]);
            group.tell(crate::core::seconds());
            self.list.groups[at] = group;
        }
        self.take_order();
        self.list.forget_teams();
        self.list.places.clear();
        self.list.opened.clear();
        if !self.listed() {
            return;
        }
        let (px, side) = (|n: f64| (n * self.scale).round() as i32, self.side());
        let (top, bottom) = (self.list_top(), self.list_bottom());
        let mut places = Vec::new();
        let mut opened = HashSet::new();
        // A very low window has no room to spare over the first.
        let mut y = top + px(if top < px(120.) { 0. } else { 8. });
        let place = |y: i32, left: f64, height: f64, kind| Place { rect: Rect { x: px(left), y, width: side - px(left + 10.), height: px(height) }, kind };
        // Rows stand a point apart, so that two of them lit are two.
        let row = |places: &mut Vec<Place>, y: &mut i32, deep: usize, height: f64, kind| {
            places.push(place(*y, LEFT + STEP * (deep + 1) as f64, height, kind));
            *y += px(height) + px(1.);
        };
        // Why the projects of a computer did not come, before all that is
        // shown, with what asks for them again, and how a person goes on
        // without a list that does not read.
        for at in 0..self.list.groups.len() {
            let lines = self.unread_lines(at).len();
            if lines == 0 {
                continue;
            }
            let says = place(y, 10., UNREAD_LINE * lines as f64, Kind::Unread(at));
            y += says.rect.height + px(2.);
            places.push(says);
            // The middle of a window that has nothing else has them larger,
            // where there is room for them.
            if self.list.groups[at].name == self.list.active && self.unread_alone().is_some() && !self.middle_buttons().is_empty() {
                y += px(6.);
                continue;
            }
            let ways = self.list.groups[at].unread.as_ref().map_or_else(Recover::default, |(.., ways)| *ways);
            let without = [(ways.copy, false), (ways.new, true)].into_iter().filter(|(there, _)| *there).map(|(_, new)| (Kind::Recover(at, new), Recover::words(new)));
            for (kind, words) in std::iter::once((Kind::AskAgain(at), self.ask_again_words(at))).chain(without) {
                let way = place(y, 14., 24., kind);
                places.push(Place { rect: Rect { width: self.wide(Style::Tab, words) + px(12.), ..way.rect }, ..way });
                y += px(26.);
            }
            y += px(6.);
        }
        let all = self.list.seeing.filter == tidy::Filter::All;
        // Whether the one above is open, and how many projects what the list
        // shows left out.
        let (mut before, mut hidden) = (None, 0);
        for drawer in &self.list.drawers {
            let (at, first) = (drawer.group, drawer.first);
            let under = self.under(drawer);
            // While the list shows less than all, a project with none of it
            // shown has no heading either.
            if !all && under.rows.is_empty() {
                hidden += 1;
                continue;
            }
            let open = !under.none() && self.stands_open(drawer);
            // One that is on its way stands out as an open one does.
            let kind = Kind::Project(at, first);
            let bright = open || self.list.groups[at].rows[first].coming.is_some();
            y += px(match before {
                None => 0.,
                Some(_) if bright => OVER_OPEN,
                Some(true) => OVER_SHUT,
                Some(false) => 0.,
            });
            before = Some(bright);
            let height = if bright { OPEN } else { SHUT } + UNDER * self.list.lines(kind) as f64;
            let heading = place(y, 10., height, kind);
            places.push(heading);
            places.extend(self.heading_places(&heading, !under.none(), open));
            y += px(height);
            if !open {
                continue;
            }
            opened.insert((at, first));
            let rows = |lines: &[Kind]| -> Vec<(usize, f64, Kind)> {
                let all = lines.iter().flat_map(|&line| self.list.rows_of(line));
                all.map(|(deep, kind)| (deep, ROW + UNDER * self.list.lines(kind) as f64, kind)).collect()
            };
            for (deep, height, kind) in rows(&under.rows) {
                row(&mut places, &mut y, deep, height, kind);
            }
            for &task in &under.tasks {
                let failed = self.tasks.get(task).is_some_and(|task| task.failed);
                row(&mut places, &mut y, 0, if failed { ROW + UNDER } else { ROW }, Kind::Task(at, task));
            }
            if under.older > 0 {
                row(&mut places, &mut y, 0, ROW - 1., Kind::Older(at, first));
            }
            // What was put away waits at the project's foot.
            if !under.away.is_empty() {
                row(&mut places, &mut y, 0, ROW - 1., Kind::Shelf(at, first));
                let group = &self.list.groups[at];
                if self.shelf_open(&group.name, &group.rows[first].root) {
                    for (deep, height, kind) in rows(&under.away) {
                        row(&mut places, &mut y, deep, height, kind);
                    }
                }
            }
        }
        // None of the projects is shown: it says so, with the way back to all
        // of them, before what is archived.
        if hidden > 0 && before.is_none() {
            places.push(place(y, 10., 22., Kind::Nothing));
            // The way back is pressed on its words alone.
            let back = place(y + px(23.), 14., 24., Kind::ShowAll);
            places.push(Place { rect: Rect { width: self.wide(Style::Tab, tidy::SHOW_ALL) + px(12.), ..back.rect }, ..back });
            y += px(53.);
        }
        // An archived project is left out, unless they are shown (0.31): a
        // line at the list's end tells how many there are.
        let archived = self.list.groups.iter().map(|group| group.projects().filter(|&first| group.rows[first].archived).count()).sum();
        if archived > 0 {
            y += px(if before.is_some() { 6. } else { 0. });
            places.push(place(y, LEFT, 26., Kind::Archived(archived)));
            y += px(27.);
        }
        // No project anywhere yet: the way to the first, as soon as the
        // computer in front told that it has none. One that told nothing so
        // far, as this one where nothing of Moonship runs on it, has none to
        // show either.
        let tells = |group: &Group| group.told && group.connected();
        let none = |group: &Group| if tells(group) { group.bare } else { group.rows.is_empty() };
        let front = self.list.groups.iter().find(|group| group.name == self.list.active);
        if front.is_some_and(tells) && self.list.groups.iter().all(none) {
            places.push(place(y, 10., 34., Kind::Folder));
            y += px(35.);
        }
        self.list.opened = opened;
        let quick = self.quick_places(&places);
        places.extend(quick);
        let teams = self.team_places(&places);
        places.extend(teams);
        self.list.most = f64::from((y + px(8.) - bottom).max(0));
        // The row that is lit, with its project's name where that is right over
        // it. One that is not there yet, as of a chat begun a moment ago in no
        // project, comes into sight with it.
        if self.list.reveal
            && let Some(at) = places.iter().position(|place| self.in_front(place.kind))
        {
            // While one starts the rows around it are not those that stay.
            self.list.reveal = self.starting.iter().any(|start| start.failed.is_none());
            let (row, fade) = (places[at].rect, self.fade());
            let name = places[..at].iter().rfind(|place| matches!(place.kind, Kind::Project(..))).map(|place| place.rect);
            let from = name.filter(|name| name.y + name.height + px(2.) >= row.y).map_or(row.y, |name| name.y);
            let (start, end) = (from - top - fade, row.y + row.height + fade - bottom);
            self.list.scroll = self.list.scroll.max(f64::from(end)).min(f64::from(start));
        }
        self.list.scroll = crate::between(self.list.scroll, 0., self.list.most);
        let offset = self.list.scroll.round() as i32;
        for place in &mut places {
            place.rect.y -= offset;
        }
        self.list.places = places;
        self.keyed_follows();
    }

    /// What is pressed by itself in a project's heading: its tile, which opens
    /// and shuts the drawer where there is anything in it; the sign of a shut
    /// one that leads to who wants the person; and the "+". Nothing is begun in
    /// a project that is on its way.
    fn heading_places(&self, heading: &Place, holds: bool, open: bool) -> Vec<Place> {
        let Kind::Project(at, first) = heading.kind else { return vec![] };
        let group = &self.list.groups[at];
        let coming = group.rows[first].coming.is_some();
        let line = Rect { height: heading.rect.height.min(self.px(OPEN)), ..heading.rect };
        let square = self.px(BUTTON);
        let button = |back: f64| Rect { x: self.side() - self.px(back) - square / 2, y: line.y + (line.height - square) / 2, width: square, height: square };
        let sum = group.sum(first);
        let signed = !open && !coming && sum.state.signed();
        let mut places = Vec::new();
        if holds {
            places.push(Place { rect: Rect { width: self.px(WORDS - 4.), ..line }, kind: Kind::Arrow(at, first) });
        }
        if signed && sum.wants.is_some() {
            places.push(Place { rect: button(28.), kind: Kind::Sign(at, first) });
        }
        if !coming {
            places.push(Place { rect: button(if signed { 27. + SIGNED } else { 27. }), kind: Kind::Add(at, first) });
        }
        places
    }

    /// Whether a row is of what the Main area shows. That of an agent or of
    /// a Helper stands for itself; its workspace's does for everything else
    /// there, as a page or a shell, and a shut project's for all of it. What
    /// was put away is told by the line it is under, and what was archived,
    /// which has no row, by its project's name.
    pub(in crate::app::sidebar) fn in_front(&self, kind: Kind) -> bool {
        if !matches!(kind, Kind::Project(..) | Kind::Entry(..) | Kind::Agent(..) | Kind::Helper(..) | Kind::Shelf(..)) {
            return false;
        }
        let Some((group, entry)) = self.list.entry(kind) else { return false };
        if group.name != self.list.active {
            return false;
        }
        // The page new work is written on lights the row it is of, and none
        // of an agent there.
        let focus = self.session_in_front().filter(|_| self.new_work.is_none());
        let rest = |entry: &Entry| !focus.is_some_and(|focus| entry.has_row(focus)) && self.shows(&entry.workspace);
        match kind {
            Kind::Helper(_, _, at) => entry.helpers.get(at).is_some_and(|helper| focus == Some(helper.terminal)),
            Kind::Agent(_, _, at) => entry.agents.get(at).is_some_and(|agent| focus == Some(agent.terminal)),
            Kind::Project(at, first) if !self.list.opened.contains(&(at, first)) => group.block(first).iter().any(|entry| self.shows(&entry.workspace)),
            Kind::Shelf(_, first) => !self.shelf_open(&group.name, &entry.root) && self.front_put(group, first).is_some_and(|put| put != Put::Archived),
            Kind::Project(_, first) if self.front_put(group, first) == Some(Put::Archived) => true,
            Kind::Project(_, first) if entry.temp => group.block(first).iter().any(|entry| !entry.agents.is_empty() && rest(entry)),
            Kind::Project(..) if !entry.own => false,
            _ => rest(entry),
        }
    }

    /// How what is in front was put away, where it was: by itself, or with the
    /// work it is in.
    fn front_put(&self, group: &Group, first: usize) -> Option<Put> {
        let focus = self.session_in_front().filter(|_| self.new_work.is_none());
        let put = |entry: &Entry| {
            let agent = entry.agents.iter().find(|agent| Some(agent.terminal) == focus);
            entry.put.or_else(|| agent?.put)
        };
        group.block(first).iter().filter(|entry| self.shows(&entry.workspace)).find_map(put).map(|mark| mark.put)
    }

    /// Whether what is in front is in a row's workspace, whichever row of it
    /// is lit: not one of its Helpers, which has a row of its own.
    pub(super) fn holds_front(&self, entry: &Entry) -> bool {
        let helps = |id: u32| entry.helpers.iter().any(|helper| helper.terminal == id);
        self.shows(&entry.workspace) && (self.new_work.is_some() || self.session_in_front().is_some_and(|id| !helps(id)))
    }

    /// Where the name of a workspace of a computer stands.
    pub(in crate::app::sidebar) fn row_name(&self, computer: &str, id: &str) -> Option<Rect> {
        self.name_in(computer, |kind, entry| matches!(kind, Kind::Entry(..)) && entry.workspace == id)
    }

    /// And that of an agent's row, or of the piece of work it is first in.
    pub(in crate::app::sidebar) fn agent_name(&self, computer: &str, id: u32) -> Option<Rect> {
        self.name_in(computer, |kind, entry| match kind {
            Kind::Agent(_, _, at) => entry.agents[at].terminal == id,
            Kind::Helper(_, _, at) => entry.helpers[at].terminal == id,
            Kind::Entry(..) => entry.one().is_some_and(|first| first.terminal == id),
            _ => false,
        })
    }

    fn name_in(&self, computer: &str, wanted: impl Fn(Kind, &Entry) -> bool) -> Option<Rect> {
        let place = self.list.places.iter().find(|place| self.list.entry(place.kind).is_some_and(|(group, entry)| group.name == computer && wanted(place.kind, entry)))?;
        let x = place.rect.x + self.px(WORDS - 5.);
        let top = if place.rect.height > self.px(36.) { 3. } else { 4. };
        Some(Rect { x, y: place.rect.y + self.px(top), width: place.rect.x + place.rect.width - self.px(8.) - x, height: self.px(20.) })
    }
}

//! Where each project stands in the one list, whether its drawer is open and
//! in which order its rows are in it: as `order.rs` says of the times that
//! the computers tell. And what a hand did to a drawer, which is there again
//! in the next window.
use super::*;
use crate::app::kept;
use crate::app::sidebar::order::{self, Hand};
use crate::json;

/// When the person last wrote somewhere and last looked at it, by this
/// computer's clock: 0 where they never did, or nobody knows. The list goes by
/// what they wrote alone; which conversation of a project comes in front, also
/// by what they looked at.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Times {
    pub wrote: u64,
    pub looked: u64,
}

impl Times {
    pub fn or_later(self, other: Times) -> Times {
        Times { wrote: self.wrote.max(other.wrote), looked: self.looked.max(other.looked) }
    }

    /// A computer that does not tell when they wrote knows when they were at
    /// a row: that is the best there is.
    fn guessed(at: u64) -> Times {
        Times { wrote: at, looked: at }
    }
}

/// How long ago something was, as the list writes it: in minutes, in hours,
/// then in days. Nothing where that is not known.
pub(super) fn ago(now: u64, then: u64) -> String {
    let minutes = now.saturating_sub(then) / 60;
    match minutes {
        _ if then == 0 => String::new(),
        0 => "now".into(),
        1..60 => format!("{minutes}m"),
        60..1440 => format!("{}h", minutes / 60),
        _ => format!("{}d", minutes / 1440),
    }
}

/// A project as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::app::sidebar) struct Drawer {
    key: String,
    /// Its computer and its first workspace there, by their places.
    pub(super) group: usize,
    pub(super) first: usize,
    pub(super) open: bool,
    /// Its rows from the top, also while it is shut: each by its first line,
    /// whose Helpers and other agents go with it. The last `older` of them are
    /// under one line.
    pub(super) rows: Vec<Kind>,
    pub(super) older: usize,
    /// By what it stands, and how long ago that is. Its heading says it, also
    /// while it is open where none of its rows does.
    wrote: u64,
    pub(super) ago: String,
    pub(super) untold: bool,
}

impl Drawer {
    /// What it shows, whenever that was.
    fn shape(&self) -> (&str, usize, usize, bool, &[Kind], usize) {
        (&self.key, self.group, self.first, self.open, &self.rows, self.older)
    }
}

/// What a project goes by for good, among those of all computers.
fn key_of(computer: &str, root: &str) -> String {
    format!("{computer}\t{root}")
}

impl Entry {
    /// What it goes by among the rows of its project.
    fn key(&self) -> String {
        match self.start {
            Some(id) => format!("s{id}"),
            None => format!("w{}", self.workspace),
        }
    }
}

impl Group {
    /// Says how long ago everything was, now that the rows are known. Of a
    /// computer that does not answer nobody knows more: neither what goes on
    /// there, nor what an agent says.
    pub(super) fn tell(&mut self, now: u64) {
        if self.lost() {
            for entry in &mut self.rows {
                (entry.state, entry.told, entry.waiting) = (State::Quiet, false, 0);
                entry.line.clear();
                entry.age.clear();
                for agent in entry.agents.iter_mut().chain(entry.helpers.iter_mut().map(|helper| &mut helper.agent)) {
                    (agent.state, agent.told) = (State::Quiet, false);
                    agent.line.clear();
                    agent.age.clear();
                }
            }
        }
        for entry in &mut self.rows {
            entry.ago = ago(now, entry.times.wrote);
            let helpers = entry.helpers.iter_mut().map(|helper| &mut helper.agent);
            for agent in entry.agents.iter_mut().chain(helpers) {
                agent.ago = ago(now, agent.times.wrote);
            }
        }
    }
}

impl List {
    /// Whether a hand shut the drawer of a project, and it is so still.
    pub(super) fn shut_by_hand(&self, drawer: &Drawer) -> bool {
        self.order.hands().any(|(key, hand)| *key == drawer.key && matches!(hand, Hand::Shut(_)))
    }
}

impl Bar {
    /// When a person last wrote somewhere and looked at it, as its computer
    /// tells it.
    fn wrote(&self, kind: Of, key: &str) -> Times {
        let told = self.sidebar.wrote.iter().find(|one| one.kind == kind && one.key == key);
        told.map_or(Times::default(), |one| Times { wrote: one.wrote, looked: one.looked })
    }

    /// The same of a Terminal. A computer that does not tell when a person
    /// wrote knows when they looked at a row, or since when its agent is as
    /// it is.
    pub(super) fn agent_times(&self, id: u32) -> Times {
        if self.sidebar.tells_wrote {
            return self.wrote(Of::Terminal, &id.to_string());
        }
        let since = || self.sidebar.since.iter().find(|(terminal, _)| *terminal == id).map(|(_, since)| *since);
        Times::guessed(self.sidebar.list.touched(&Row::Terminal(self.root(id))).or_else(since).unwrap_or(0))
    }

    /// And of a workspace: by what is open in it, or where nothing is by
    /// itself. What was closed there counts for it as little as for its
    /// project. What was written to a Helper was written to its agent too, and
    /// one that nobody wrote to was begun by that.
    pub(super) fn workspace_times(&self, ws: &Workspace) -> Times {
        let open = ws.terminals.iter().filter(|&&id| self.root(id) == id).map(|&id| self.agent_times(id)).fold(Times::default(), Times::or_later);
        if self.sidebar.tells_wrote {
            let itself = self.wrote(Of::Workspace, &ws.id);
            return if open.wrote > 0 { Times { looked: open.looked.max(itself.looked), ..open } } else { itself.or_later(open) };
        }
        self.sidebar.list.touched(&Row::Workspace(ws.id.clone())).map_or(open, Times::guessed)
    }

    /// Tells each row when a person last wrote anywhere in its project, also
    /// in what was closed there since. What an agent or a task began there is
    /// later than that, and only where they never wrote is it by those. What
    /// they have on its way there, as a chat that starts, no computer tells
    /// yet.
    pub(super) fn tell_whole(&self, rows: &mut [Entry]) {
        let mut from = 0;
        while from < rows.len() {
            let root = rows[from].root.clone();
            let to = from + rows[from..].iter().take_while(|entry| entry.root == root).count();
            let of = |all: bool| rows[from..to].iter().filter(|entry| all || entry.start.is_some() || entry.coming.is_some()).map(|entry| entry.times).fold(Times::default(), Times::or_later);
            let told = if self.sidebar.tells_wrote { self.wrote(Of::Project, &root) } else { Times::default() };
            let whole = if told.wrote > 0 { told.or_later(of(false)) } else { of(true) };
            rows[from..to].iter_mut().for_each(|entry| entry.whole = whole);
            from = to;
        }
    }

    /// The rows of a project that stand in its drawer, or with `shelved` those
    /// that were put away, each as the order goes by it. What a scheduled
    /// task's row stands for has none (0.31), and what was archived has none
    /// either. Nor has work in the project's own folder of which nothing is
    /// open any more: a person who closed it is through with it, and it has no
    /// files of its own that a row would lead to, as a branch has.
    fn lines(&self, at: usize, first: usize, shelved: bool) -> Vec<(Kind, order::Line)> {
        let group = &self.list.groups[at];
        let hides_empty = self.list.seeing.hide_empty;
        let away = |put: Option<Placed>| match put.map(|mark| mark.put) {
            None => !shelved,
            Some(Put::Archived) => false,
            Some(_) => shelved,
        };
        let mut lines = Vec::new();
        let mut add = |kind: Kind, key: String, times: Times, pinned: bool| {
            let alive = self.list.state_of(kind).signed();
            // A Helper in front, or an agent of a branch, holds up all of it.
            let front = self.list.rows_of(kind).into_iter().any(|(_, kind)| self.in_front(kind));
            lines.push((kind, order::Line { key, wrote: times.wrote, alive, front, pinned }));
        };
        for (row, entry) in (first..).zip(group.block(first)).filter(|(_, entry)| !self.task_hides(at, entry)) {
            if entry.closed() {
                continue;
            }
            if !entry.each() || entry.temp && entry.agents.is_empty() {
                let empty = !entry.temp && entry.start.is_none() && entry.agents.is_empty() && entry.helpers.is_empty() && entry.state == State::Quiet;
                if away(entry.put) && !(hides_empty && empty) {
                    add(Kind::Entry(at, row), entry.key(), entry.times, entry.lifted);
                }
                continue;
            }
            for (n, agent) in entry.agents.iter().enumerate().filter(|(_, agent)| away(entry.put_of(agent))) {
                add(Kind::Agent(at, row, n), format!("t{}", agent.terminal), agent.times, agent.pinned);
            }
            // One whose opener has no row stands for itself.
            for (n, helper) in entry.helpers.iter().enumerate().filter(|(_, helper)| !shelved && helper.under.is_none()) {
                add(Kind::Helper(at, row, n), format!("t{}", helper.terminal), helper.times, false);
            }
        }
        lines
    }

    /// The rows of a project that were put away, the last written to first.
    pub(super) fn put_away(&self, at: usize, first: usize) -> Vec<Kind> {
        let mut lines = self.lines(at, first, true);
        lines.sort_by_key(|(_, line)| std::cmp::Reverse(line.wrote));
        lines.into_iter().map(|(kind, _)| kind).collect()
    }

    /// Takes in what every computer tells now: where its projects stand, the
    /// last written in on top, and which drawers are open.
    pub(super) fn take_order(&mut self) {
        let now = crate::core::seconds();
        if let Some(before) = self.list.kept.again(hand_of) {
            self.list.order.had_hands(before);
        }
        let (mut told, mut found) = (Vec::new(), HashMap::new());
        for (at, group) in self.list.groups.iter().enumerate() {
            for first in group.projects() {
                let entry = &group.rows[first];
                if entry.archived && !self.list.archived {
                    continue;
                }
                let lines = self.lines(at, first, false);
                let kinds: HashMap<String, Kind> = lines.iter().map(|(kind, line)| (line.key.clone(), *kind)).collect();
                let key = key_of(&group.name, &entry.root);
                told.push(order::Told {
                    key: key.clone(),
                    pinned: entry.pinned,
                    wrote: entry.whole.wrote,
                    shells: group.block(first).iter().filter(|entry| entry.put.is_none()).map(|entry| entry.shells).max().unwrap_or(0),
                    leeway: if group.name == "local" { 0 } else { MEASURED_ANEW },
                    rows: lines.into_iter().map(|(_, line)| line).collect(),
                });
                found.insert(key, (at, first, kinds));
            }
        }
        let shown = self.list.order.take(now, &told);
        let drawer = |one: order::Shown| {
            let (group, first, kinds) = found.get(&one.key)?;
            let rows = one.rows.iter().filter_map(|key| kinds.get(key).copied()).collect();
            Some(Drawer { key: one.key, group: *group, first: *first, open: one.open, rows, older: one.older, wrote: one.wrote, ago: ago(now, one.wrote), untold: one.untold })
        };
        let drawers: Vec<Drawer> = shown.into_iter().filter_map(drawer).collect();
        self.list.reveal |= self.front_moves(&drawers) || self.list.order.free(now) && !drawers.iter().map(Drawer::shape).eq(self.list.drawers.iter().map(Drawer::shape));
        self.list.drawers = drawers;
        self.list.taken = now;
        self.keep_hands();
    }

    /// Whether the project in front went up past others, as one does that is
    /// written in again, or comes into the list only now: it is brought into
    /// sight there. What comes and goes around it is none of its own.
    fn front_moves(&self, drawers: &[Drawer]) -> bool {
        let front = |drawer: &Drawer| {
            let group = &self.list.groups[drawer.group];
            group.name == self.list.active && group.block(drawer.first).iter().any(|entry| self.shows(&entry.workspace))
        };
        let Some(at) = drawers.iter().position(front) else { return false };
        let Some(was) = self.list.drawers.iter().position(|drawer| drawer.key == drawers[at].key) else { return true };
        self.list.drawers[..was].iter().any(|passed| drawers[at..].iter().any(|drawer| drawer.key == passed.key))
    }

    /// Whether time alone changed where something stands, as it does where
    /// nobody is at the window.
    pub(super) fn order_moves(&mut self) -> bool {
        let before = self.list.drawers.clone();
        self.take_order();
        self.list.drawers != before
    }

    /// The person uses the window: a key, a press, a scroll or the pointer
    /// that moves. From now on no drawer shuts under their hands, for as long
    /// as an hour does not pass without one. `aims` is a press, which was
    /// meant for what is under it: nothing moves for it.
    ///
    /// Whether the list is laid out anew: a computer that slept looked at no
    /// drawer meanwhile, and whoever comes back finds them as they are now.
    pub fn touch(&mut self, aims: bool) -> bool {
        const MISSED: u64 = 60;
        let now = crate::core::seconds();
        let late = !aims && self.list.order.free(now) && self.list.taken > 0 && now.saturating_sub(self.list.taken) > MISSED;
        if late {
            self.lay_out_list();
        }
        self.list.order.touch(now);
        late
    }

    /// Whether the drawer of a project is open, where it has one to open: by
    /// the project's computer and folder.
    pub fn drawer_open(&self, computer: &str, root: &str) -> Option<bool> {
        let key = key_of(computer, root);
        let drawer = self.list.drawers.iter().find(|drawer| drawer.key == key)?;
        self.holds_something(drawer).then(|| self.stands_open(drawer))
    }

    /// Whether a drawer has anything to show: with nothing in it, or with
    /// shells alone, it is neither open nor shut.
    fn holds_something(&self, drawer: &Drawer) -> bool {
        !drawer.rows.is_empty() || !self.put_away(drawer.group, drawer.first).is_empty() || !self.tasks_in(drawer.group, drawer.first).is_empty()
    }

    /// Opens the drawer of a project, or shuts it: the person's own hand, and
    /// it stays so until they write there or half a day went by.
    pub fn turn_drawer(&mut self, computer: &str, root: &str) {
        let open = self.drawer_open(computer, root) == Some(true);
        let key = key_of(computer, root);
        if open {
            self.list.order.shut(&key);
        } else {
            self.list.order.open(&key, crate::core::seconds());
        }
        self.lay_out(self.size, self.scale);
    }

    /// Opens the drawer of a project where it stands, if it is shut: they go
    /// to something in it.
    pub fn open_drawer(&mut self, computer: &str, root: &str) {
        if self.drawer_open(computer, root) == Some(false) {
            self.list.order.open(&key_of(computer, root), crate::core::seconds());
            self.lay_out(self.size, self.scale);
        }
    }

    /// The same of the project that a Terminal or a page of the computer in
    /// front is in.
    pub(in crate::app::sidebar) fn open_drawer_of(&mut self, id: u32) {
        let root = self.workspace_id(id).and_then(|ws| self.projects.row_of(ws)).map(|ws| if ws.temp { String::new() } else { ws.root.clone() });
        if let Some(root) = root {
            let computer = self.list.active.clone();
            self.open_drawer(&computer, &root);
        }
    }

    /// Shows the older rows of a project in their places.
    pub fn show_older(&mut self, computer: &str, root: &str) {
        self.list.order.more(&key_of(computer, root));
        self.lay_out(self.size, self.scale);
    }

    /// What the window before this one had opened and shut by hand. The file of
    /// what was folded before 0.50 goes: it does not say when that was done.
    pub fn drawers_as_before(&mut self) {
        let Some(path) = kept::place("drawers") else { return };
        let _ = std::fs::remove_file(path.with_file_name("folded"));
        let (lines, hands) = kept::Lines::at(Some(path), hand_of);
        (self.list.kept, self.list.order) = (lines, order::Order::with_hands(hands));
    }

    /// Keeps that for the next main window, whose list has all.
    fn keep_hands(&mut self) {
        if self.holds == Holds::Everything {
            self.list.kept.keep(&hand_lines(self.list.order.hands()));
        }
    }
}

/// So far a word of another computer can be told later than it was the last
/// time, as the two clocks were measured anew: a drawer shut by hand stays
/// shut for it.
const MEASURED_ANEW: u64 = 60;

/// What a hand did to a drawer, in a line of the file `drawers`: its computer,
/// its folder there, and what was done to it when.
fn hand_of(line: &str) -> Option<(String, Hand)> {
    let mut parts = line.split('\t');
    let (computer, root, did, at) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?.parse().ok()?);
    let hand = match did {
        "opened" => Hand::Opened(at),
        "shut" => Hand::Shut(at),
        _ => return None,
    };
    let quoted = if root.starts_with('"') { Some(json::parse(root)?.as_str()?.to_owned()) } else { None };
    Some((key_of(computer, quoted.as_deref().unwrap_or(root)), hand))
}

fn hand_lines<'a>(hands: impl Iterator<Item = (&'a String, &'a Hand)>) -> String {
    let line = |(key, hand): (&String, &Hand)| {
        let (computer, root) = key.split_once('\t')?;
        let (did, at) = match hand {
            Hand::Opened(at) => ("opened", at),
            Hand::Shut(at) => ("shut", at),
        };
        // A folder can have a line's end in its name; none begins with a quote.
        let root = if root.contains(char::is_control) { json::quoted(root) } else { root.to_owned() };
        Some(format!("{computer}\t{root}\t{did}\t{at}\n"))
    };
    let mut lines: Vec<String> = hands.filter_map(line).collect();
    lines.sort_unstable();
    lines.concat()
}

#[cfg(test)]
mod tests {
    use super::super::tests::{agent, listing, names, wrote};
    use super::*;

    /// Two projects, each with a conversation in its own folder.
    fn two() -> Bar {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1]), ("atlas", "", "atlas", "main", &[2])]);
        [1, 2].iter().for_each(|&id| agent(&mut bar, id, "idle", ""));
        wrote(&mut bar, &[(1, 600), (2, 60)]);
        names(&mut bar);
        bar
    }

    #[test]
    fn what_they_write_in_is_on_top_at_once_and_no_drawer_shuts_under_a_hand() {
        let mut bar = two();
        assert_eq!(names(&mut bar), ["workspace atlas", "agent 2", "workspace orbit", "agent 1"]);
        // They write in the lower one, while they use the window.
        bar.touch(false);
        wrote(&mut bar, &[(1, 5), (2, 60)]);
        assert_eq!(names(&mut bar), ["workspace orbit", "agent 1", "workspace atlas", "agent 2"]);
        // Half a day after they wrote in it one is still open under their
        // hands, and shut once no hand was on the window for an hour: the
        // window hears that something moved.
        let now = crate::core::seconds();
        wrote(&mut bar, &[(1, 5), (2, 50_000)]);
        assert_eq!(names(&mut bar), ["workspace orbit", "agent 1", "workspace atlas", "agent 2"]);
        bar.list.order.touch(now - 3601);
        assert!(bar.order_moves());
        bar.lay_out((1280, 1200), 1.);
        assert_eq!(names(&mut bar), ["workspace orbit", "agent 1", "workspace atlas"]);
        assert!(!bar.order_moves());
        // The computer slept for as long: the first move of the pointer finds
        // what is so now, but a press goes to what was under it.
        wrote(&mut bar, &[(1, 5), (2, 1)]);
        bar.list.taken = now - 7200;
        assert!(!bar.touch(true));
        let open = |bar: &Bar| bar.list.drawers.iter().map(|drawer| (drawer.key.clone(), drawer.open)).collect::<Vec<_>>();
        let (orbit, atlas) = ("local\t/code/orbit".to_owned(), "local\t/code/atlas".to_owned());
        assert_eq!(open(&bar), [(orbit.clone(), true), (atlas.clone(), false)]);
        bar.list.order.touch(now - 3601);
        bar.list.taken = now - 7200;
        assert!(bar.touch(false));
        assert_eq!(open(&bar), [(atlas, true), (orbit, true)]);
        // From then on they hold again.
        assert!(!bar.touch(false));
    }

    /// What was put away counts no more than what was closed, and comes back
    /// with its time: the project goes by what one sees in it.
    #[test]
    fn a_project_falls_to_what_is_left_in_it_as_the_newest_is_put_away() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2]), ("atlas", "", "atlas", "main", &[3])]);
        for id in 1..=3 {
            agent(&mut bar, id, "idle", "Ready");
        }
        wrote(&mut bar, &[(1, 60), (2, 36_000), (3, 7200)]);
        assert_eq!(names(&mut bar), ["workspace orbit", "agent 1", "agent 2", "workspace atlas", "agent 3"]);
        let done = Placed { put: Put::Done, at: 100, why: crate::rows::Why::Person };
        bar.sidebar.list.marks = vec![(Row::Terminal(1), done)];
        let left = names(&mut bar);
        assert_eq!(left[..3], ["workspace atlas", "agent 3", "workspace orbit"].map(str::to_owned), "{left:?}");
        assert!(left.contains(&"agent 2".to_owned()), "{left:?}");
        bar.sidebar.list.marks.clear();
        assert_eq!(names(&mut bar), ["workspace orbit", "agent 1", "agent 2", "workspace atlas", "agent 3"]);
    }

    #[test]
    fn a_drawer_opens_where_it_stands_for_what_is_gone_to_in_it_and_never_shuts_for_that() {
        let mut bar = two();
        bar.turn_drawer("local", "/code/orbit");
        assert_eq!(names(&mut bar), ["workspace atlas", "agent 2", "workspace orbit"]);
        assert_eq!((bar.drawer_open("local", "/code/orbit"), bar.drawer_open("local", "/code/atlas")), (Some(false), Some(true)));
        // By Search, by an alert or with a key.
        bar.look_at(1);
        assert_eq!(bar.drawer_open("local", "/code/orbit"), Some(true));
        bar.open_drawer("local", "/code/orbit");
        assert_eq!(names(&mut bar), ["workspace atlas", "agent 2", "workspace orbit", "agent 1"]);
        // One that is nowhere has none to open.
        assert_eq!(bar.drawer_open("workbench", "/code/orbit"), None);
        bar.open_drawer("workbench", "/code/orbit");
    }

    #[test]
    fn what_a_hand_did_to_the_drawers_reads_back() {
        let hands = [("local\t/code/orbit", Hand::Opened(50)), ("workbench\t", Hand::Shut(70)), ("local\t/srv/shop floor", Hand::Shut(90))].map(|(key, hand)| (key.to_owned(), hand));
        let lines = hand_lines(hands.iter().map(|(key, hand)| (key, hand)));
        assert_eq!(lines, "local\t/code/orbit\topened\t50\nlocal\t/srv/shop floor\tshut\t90\nworkbench\t\tshut\t70\n");
        assert_eq!(hands_from(&lines), [("local\t/code/orbit".to_owned(), Hand::Opened(50)), ("local\t/srv/shop floor".to_owned(), Hand::Shut(90)), ("workbench\t".to_owned(), Hand::Shut(70))]);
        // What a later version or a broken disk wrote says nothing here.
        assert_eq!(hands_from("local\t/code/orbit\nlocal\t/code/orbit\ttaken\t4\nlocal\t/code/orbit\tshut\tsoon\n\n"), []);
        // A folder is called as its person likes.
        let odd = ["local\t/code/a\nb", "desk\t/srv/\"c\"\td\\"].map(|key| (key.to_owned(), Hand::Shut(u64::MAX)));
        let mut read = hands_from(&hand_lines(odd.iter().map(|(key, hand)| (key, hand))));
        read.reverse();
        assert_eq!(read, odd);
    }

    fn hands_from(lines: &str) -> Vec<(String, Hand)> {
        lines.lines().filter_map(hand_of).collect()
    }

    /// The clocks of two computers are measured anew at each start: for the
    /// same word a drawer stays shut however often that is, and opens for the
    /// next one. Each start gave it another minute before.
    #[test]
    fn a_drawer_of_another_computer_opens_for_newer_work_after_any_number_of_starts() {
        let (mut lines, mut project) = (String::from("desk\t/repo\tshut\t1000\n"), order::Told { key: key_of("desk", "/repo"), wrote: 1000, leeway: MEASURED_ANEW, ..Default::default() });
        for measured in [1003, 998, 1060, 1000] {
            let mut order = order::Order::with_hands(hands_from(&lines));
            project.wrote = measured;
            assert!(!order.take(1100, &[project.clone()])[0].open, "{measured}");
            lines = hand_lines(order.hands());
            assert_eq!(lines, "desk\t/repo\tshut\t1000\n");
        }
        project.wrote = 1090;
        assert!(order::Order::with_hands(hands_from(&lines)).take(1100, &[project.clone()])[0].open);
        // Of this computer there is one clock.
        (project.wrote, project.leeway) = (1001, 0);
        assert!(order::Order::with_hands(hands_from(&lines)).take(1100, &[project])[0].open);
    }

    #[test]
    fn what_a_hand_did_stays_in_the_file_as_long_as_that_cannot_be_read() {
        let folder = std::env::temp_dir().join(format!("ms-drawers-{}", std::process::id()));
        kept::TESTS.with(|own| *own.borrow_mut() = Some(folder.clone()));
        let path = kept::place("drawers").unwrap();
        let reads = || std::fs::read_to_string(&path).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        // A line that a later version wrote, and one with a broken letter.
        std::fs::write(&path, b"local\t/code/orbit\tshut\t9000000000\nlocal\t/code/orbit\ttaken\t4\nlocal\t/code/caf\xc3\n").unwrap();
        let mut bar = two();
        bar.drawers_as_before();
        bar.lay_out(bar.size, bar.scale);
        assert_eq!(bar.drawer_open("local", "/code/orbit"), Some(false));
        bar.turn_drawer("local", "/code/atlas");
        kept::settle();
        let held = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
        assert!(held.starts_with("local\t/code/orbit\ttaken\t4\nlocal\t/code/caf\u{fffd}\nlocal\t/code/atlas\tshut\t") && held.ends_with("local\t/code/orbit\tshut\t9000000000\n"), "{held}");
        std::fs::rename(&path, folder.join("away")).unwrap();
        std::fs::create_dir(&path).unwrap();
        let mut bar = two();
        bar.drawers_as_before();
        bar.lay_out(bar.size, bar.scale);
        bar.turn_drawer("local", "/code/atlas");
        kept::settle();
        assert!(path.is_dir() && bar.drawer_open("local", "/code/orbit") == Some(true));
        std::fs::remove_dir(&path).unwrap();
        std::fs::write(&path, "local\t/code/orbit\tshut\t9000000000\n").unwrap();
        bar.list.kept.ask_now();
        bar.list.order.touch(0);
        bar.lay_out(bar.size, bar.scale);
        assert_eq!((bar.drawer_open("local", "/code/orbit"), bar.drawer_open("local", "/code/atlas")), (Some(false), Some(false)));
        kept::settle();
        assert_eq!(reads().lines().count(), 2);
        kept::TESTS.with(|own| *own.borrow_mut() = None);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn what_a_hand_did_more_costs_nothing_that_it_did_before_wherever_its_writing_ends() {
        let before = "local\t/code/orbit\tshut\t5\n";
        let shuts = || {
            let mut bar = two();
            bar.drawers_as_before();
            bar.list.order.had_hands([("local\t/code/atlas".to_owned(), Hand::Shut(7))]);
            bar.keep_hands();
        };
        kept::before_or_after(|| kept::place("drawers").unwrap(), before, &format!("local\t/code/atlas\tshut\t7\n{before}"), shuts);
    }

    #[test]
    fn a_time_is_told_in_minutes_hours_and_days() {
        let now = 1_000_000_000;
        let told = [0, 59, 60, 3599, 3600, 86_399, 86_400, 900_000].map(|seconds| ago(now, now - seconds));
        assert_eq!(told, ["now", "now", "1m", "59m", "1h", "23h", "1d", "10d"]);
        assert_eq!(ago(now, 0), "");
        // A clock that was put back since.
        assert_eq!(ago(now, now + 90), "now");
    }
}

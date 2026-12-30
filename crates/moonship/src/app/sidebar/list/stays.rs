//! What a person would hold against the list: that something moves in it, or
//! opens, though they did nothing there, or that it says what is not so. Then
//! lists of chance, on which many things happen one after the other.
use super::tests::{agent, listing, names, press, shown};
use super::*;

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

/// Its computer says how many seconds ago the person last wrote there.
fn told(bar: &mut Bar, kind: Of, key: &str, ago: u64) {
    let at = crate::core::seconds() - ago;
    bar.sidebar.wrote.retain(|one| !(one.kind == kind && one.key == key));
    bar.sidebar.wrote.push(crate::rows::Wrote { kind, key: key.into(), wrote: at, looked: at });
    bar.sidebar.tells_wrote = true;
}

/// Terminal `id` is one more of the workspace NAME.
fn opens(bar: &mut Bar, name: &str, id: u32) {
    let id_of = format!("id-{name}");
    bar.projects.workspaces.iter_mut().find(|ws| ws.id == id_of).unwrap().terminals.push(id);
    bar.projects.index();
    bar.sidebar.rows.push(Node::Terminal(id));
    agent(bar, id, "idle", "");
}

/// Terminal `id` is closed.
fn closes(bar: &mut Bar, id: u32) {
    bar.projects.workspaces.iter_mut().for_each(|ws| ws.terminals.retain(|one| *one != id));
    bar.projects.index();
    bar.sidebar.rows.retain(|node| !matches!(node, Node::Terminal(one) if *one == id));
    bar.sidebar.wrote.retain(|one| !(one.kind == Of::Terminal && one.key == id.to_string()));
    bar.facts.remove(&id);
}

/// How long ago the rows and headings say it was, from the top: what stands
/// before the name.
fn ages(bar: &mut Bar) -> Vec<(String, String)> {
    shown(bar);
    let scene = bar.describe();
    let mut all = Vec::new();
    for line in scene.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        match words[0] {
            "heading" => all.push((words[1].to_owned(), words[7].to_owned())),
            "agent" => all.push((words[1].to_owned(), words[8].to_owned())),
            _ => {}
        }
    }
    all
}

/// Orbit, written in ten minutes ago, and atlas, two days ago.
fn orbit_and_atlas() -> Bar {
    let mut bar = listing(&[("orbit", "", "orbit", "main", &[1]), ("atlas", "", "atlas", "main", &[2])]);
    [1, 2].iter().for_each(|&id| agent(&mut bar, id, "idle", ""));
    for (id, name, ago) in [(1, "orbit", 10 * MINUTE), (2, "atlas", 2 * DAY)] {
        told(&mut bar, Of::Terminal, &id.to_string(), ago);
        told(&mut bar, Of::Workspace, &format!("id-{name}"), ago);
        told(&mut bar, Of::Project, &format!("/code/{name}"), ago);
    }
    bar
}

/// The Core tells an agent that another agent or a scheduled task began by
/// when it was made, and leaves its project's time as it was
/// (`what_an_agent_does_or_begins_is_nothing_a_person_wrote` in the tests of
/// the Core).
#[test]
fn what_a_program_began_leaves_its_project_where_it_was() {
    let mut bar = orbit_and_atlas();
    bar.touch(false);
    assert_eq!(names(&mut bar)[..2], ["workspace orbit", "agent 1"]);
    opens(&mut bar, "atlas", 3);
    told(&mut bar, Of::Terminal, "3", 0);
    let now = names(&mut bar);
    assert_eq!(now[0], "workspace orbit", "nobody wrote in atlas for two days: {now:?} {:?}", ages(&mut bar));
}

#[test]
fn what_a_program_began_opens_no_drawer_that_a_hand_shut() {
    let mut bar = orbit_and_atlas();
    told(&mut bar, Of::Terminal, "2", 2 * HOUR);
    told(&mut bar, Of::Project, "/code/atlas", 2 * HOUR);
    bar.touch(false);
    names(&mut bar);
    bar.turn_drawer("local", "/code/atlas");
    assert_eq!(bar.drawer_open("local", "/code/atlas"), Some(false));
    opens(&mut bar, "atlas", 3);
    told(&mut bar, Of::Terminal, "3", 0);
    names(&mut bar);
    assert_eq!(bar.drawer_open("local", "/code/atlas"), Some(false), "shut by hand it stays shut until they write there");
}

#[test]
fn a_press_on_a_projects_name_leads_to_where_they_wrote_and_not_to_what_a_program_began() {
    let mut bar = orbit_and_atlas();
    opens(&mut bar, "atlas", 3);
    told(&mut bar, Of::Terminal, "3", 0);
    names(&mut bar);
    let leads = press(&bar, "heading local.atlas");
    assert_eq!(leads, Some(Action::Project { computer: "local".into(), project: "/code/atlas".into(), terminal: Some(2) }));
}

/// A branch with two conversations: the one of five minutes ago is closed, the
/// one left is of two days ago.
fn a_branch_whose_newer_was_closed() -> Bar {
    let mut bar = listing(&[("orbit", "", "orbit", "main", &[]), ("orbit", "/ws/flaky", "Flaky test", "ms/flaky-test", &[5, 6]), ("atlas", "", "atlas", "main", &[2])]);
    [2, 5, 6].iter().for_each(|&id| agent(&mut bar, id, "idle", ""));
    for (id, ago) in [(5, 2 * DAY), (6, 5 * MINUTE), (2, 3 * HOUR)] {
        told(&mut bar, Of::Terminal, &id.to_string(), ago);
    }
    told(&mut bar, Of::Workspace, "id-Flaky test", 5 * MINUTE);
    told(&mut bar, Of::Project, "/code/orbit", 5 * MINUTE);
    told(&mut bar, Of::Project, "/code/atlas", 3 * HOUR);
    bar.touch(false);
    assert_eq!(names(&mut bar)[0], "workspace orbit");
    closes(&mut bar, 6);
    bar
}

#[test]
fn a_branch_says_when_they_wrote_in_what_is_open_there() {
    let mut bar = a_branch_whose_newer_was_closed();
    shown(&mut bar);
    let entry = bar.list.groups[0].rows.iter().find(|entry| entry.name == "Flaky test").unwrap();
    assert_eq!((entry.agents.len(), entry.agents[0].ago.as_str(), entry.ago.as_str()), (1, "2d", "2d"));
}

#[test]
fn what_was_closed_on_a_branch_holds_its_project_up_no_more() {
    let mut bar = a_branch_whose_newer_was_closed();
    let now = names(&mut bar);
    assert_eq!(now[0], "workspace atlas", "what was closed holds its project up no more: {now:?} {:?}", ages(&mut bar));
}

/// The agent in Terminal `of` asks another one, which works beside it as its
/// Helper: its Core tells that one by when it was made.
fn asks_another(bar: &mut Bar, name: &str, of: u32, helper: u32) {
    let mut layout = crate::layout::Layout::default();
    for node in &bar.sidebar.rows {
        if let Node::Terminal(id) = node {
            layout.add(*id);
        }
    }
    layout.add_helper(helper, of);
    let id_of = format!("id-{name}");
    bar.projects.workspaces.iter_mut().find(|ws| ws.id == id_of).unwrap().terminals.push(helper);
    bar.projects.index();
    bar.sidebar.helpers = layout.sidebar().helpers;
    agent(bar, helper, "working", "");
    told(bar, Of::Terminal, &helper.to_string(), 0);
}

/// Orbit, written in ten minutes ago, and a branch of atlas, two days ago.
fn orbit_and_a_branch_of_atlas() -> Bar {
    let mut bar = listing(&[("orbit", "", "orbit", "main", &[1]), ("atlas", "", "atlas", "main", &[]), ("atlas", "/ws/flaky", "Flaky test", "ms/flaky-test", &[2])]);
    [1, 2].iter().for_each(|&id| agent(&mut bar, id, "idle", ""));
    for (id, name, project, ago) in [(1, "orbit", "orbit", 10 * MINUTE), (2, "Flaky test", "atlas", 2 * DAY)] {
        told(&mut bar, Of::Terminal, &id.to_string(), ago);
        told(&mut bar, Of::Workspace, &format!("id-{name}"), ago);
        told(&mut bar, Of::Project, &format!("/code/{project}"), ago);
    }
    bar
}

#[test]
fn an_agent_that_asks_another_moves_neither_its_branch_nor_its_project() {
    let mut bar = orbit_and_a_branch_of_atlas();
    bar.touch(false);
    assert_eq!(names(&mut bar)[0], "workspace orbit");
    asks_another(&mut bar, "Flaky test", 2, 3);
    let now = names(&mut bar);
    let row = bar.list.groups[0].rows.iter().find(|entry| entry.workspace == "id-Flaky test").unwrap().ago.clone();
    assert_eq!((now[0].as_str(), row.as_str()), ("workspace orbit", "2d"), "what an agent does moves nothing: {now:?} {:?}", ages(&mut bar));
}

#[test]
fn an_agent_that_asks_another_opens_no_drawer_that_a_hand_shut() {
    let mut bar = orbit_and_atlas();
    told(&mut bar, Of::Terminal, "2", 2 * HOUR);
    told(&mut bar, Of::Project, "/code/atlas", 2 * HOUR);
    bar.touch(false);
    names(&mut bar);
    bar.turn_drawer("local", "/code/atlas");
    asks_another(&mut bar, "atlas", 2, 3);
    names(&mut bar);
    assert_eq!(bar.drawer_open("local", "/code/atlas"), Some(false), "shut by hand it stays shut until they write there");
}

/// A scheduled task ran in a copy of atlas that it made: its row stands for
/// that one, in which nobody wrote.
fn a_task_ran_in(bar: &mut Bar) {
    let mut run = bar.projects.workspaces.iter().find(|ws| ws.root == "/code/atlas").unwrap().clone();
    (run.id, run.name, run.folder, run.branch, run.terminals) = ("id-run".into(), "Nightly".into(), "/ws/nightly".into(), "ms/nightly".into(), vec![7]);
    bar.projects.workspaces.push(run);
    bar.projects.index();
    bar.sidebar.rows.push(Node::Terminal(7));
    agent(bar, 7, "idle", "All tests pass");
    told(bar, Of::Terminal, "7", 0);
    told(bar, Of::Workspace, "id-run", 0);
    bar.tasks = vec![crate::app::sidebar::task_lines::TaskLine { name: "Nightly".into(), folder: "/code/atlas".into(), workspaces: vec!["id-run".into()], makes: true, terminal: Some(7), ..Default::default() }];
}

#[test]
fn a_scheduled_run_leaves_a_project_with_nothing_open_where_it_was() {
    let mut bar = orbit_and_atlas();
    closes(&mut bar, 2);
    bar.touch(false);
    assert_eq!(names(&mut bar)[0], "workspace orbit");
    a_task_ran_in(&mut bar);
    let now = names(&mut bar);
    assert_eq!(now[0], "workspace orbit", "nor does a scheduled task: {now:?} {:?}", ages(&mut bar));
}

#[test]
fn a_scheduled_run_opens_no_drawer_that_a_hand_shut() {
    let mut bar = orbit_and_atlas();
    told(&mut bar, Of::Terminal, "2", 2 * HOUR);
    told(&mut bar, Of::Project, "/code/atlas", 2 * HOUR);
    bar.touch(false);
    names(&mut bar);
    bar.turn_drawer("local", "/code/atlas");
    a_task_ran_in(&mut bar);
    names(&mut bar);
    assert_eq!(bar.drawer_open("local", "/code/atlas"), Some(false), "shut by hand it stays shut until they write there");
}

#[test]
fn a_press_on_a_projects_name_leads_into_no_scheduled_run() {
    let mut bar = orbit_and_atlas();
    a_task_ran_in(&mut bar);
    names(&mut bar);
    let leads = press(&bar, "heading local.atlas");
    assert_eq!(leads, Some(Action::Project { computer: "local".into(), project: "/code/atlas".into(), terminal: Some(2) }));
}

/// They mark the conversation in front as done, or go to one that was: the
/// window goes on showing it, and the line it is under says where they are.
/// One that was archived has no line, and its project's name says it.
#[test]
fn what_is_in_front_and_was_put_away_is_lit_by_the_line_it_is_under() {
    let mut bar = orbit_and_atlas();
    opens(&mut bar, "orbit", 3);
    told(&mut bar, Of::Terminal, "3", 5 * MINUTE);
    bar.look_at(1);
    let lit = |bar: &mut Bar| {
        names(bar);
        bar.list.places.iter().filter(|place| bar.in_front(place.kind)).count()
    };
    assert_eq!(lit(&mut bar), 1);
    bar.sidebar.list.marks = vec![(Row::Terminal(1), Placed { put: Put::Done, at: 100, why: crate::rows::Why::Person })];
    assert_eq!((bar.selection(), lit(&mut bar)), (Some(1), 1));
    let front = |bar: &Bar| bar.list.places.iter().find(|place| bar.in_front(place.kind)).map(|place| place.kind);
    assert_eq!(front(&bar), Some(Kind::Shelf(0, 0)));
    bar.shelf("local", "/code/orbit");
    assert_eq!((lit(&mut bar), front(&bar)), (1, Some(Kind::Agent(0, 0, 0))));
    bar.sidebar.list.marks = vec![(Row::Terminal(1), Placed { put: Put::Archived, at: 100, why: crate::rows::Why::Person })];
    assert_eq!((lit(&mut bar), front(&bar)), (1, Some(Kind::Project(0, 0))));
}

/// Numbers that look like chance and are the same each time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }

    fn of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.roll(all.len() as u64) as usize]
    }
}

/// A list like a person's: three projects with their own folders and branches,
/// conversations and shells in them, and what happens to it.
struct World {
    bar: Bar,
    dice: Dice,
    /// Terminal, workspace, project; and whether an agent is in it.
    all: Vec<(u32, String, String, bool)>,
    /// The drawers that a hand shut and nobody wrote in since.
    shut: Vec<String>,
    log: Vec<String>,
    /// Which drawers stood open before the last event, and the project that
    /// event was in, where it may open or shut one: "*" is all of them.
    open: Vec<(String, Option<bool>)>,
    cause: String,
}

impl World {
    fn new(seed: u64) -> Self {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let names = ["orbit", "atlas", "notes"];
        let mut rows: Vec<(String, String, String, String, Vec<u32>)> = Vec::new();
        let (mut all, mut next) = (Vec::new(), 1);
        for name in names {
            for branch in 0..=dice.roll(3) {
                let ids: Vec<u32> = (0..dice.roll(4)).map(|_| { next += 1; next - 1 }).collect();
                let (folder, ws, on) = if branch == 0 { (String::new(), name.to_owned(), "main".to_owned()) } else { (format!("/ws/{name}{branch}"), format!("{name}{branch}"), format!("ms/{name}{branch}")) };
                for &id in &ids {
                    all.push((id, format!("id-{ws}"), format!("/code/{name}"), dice.roll(4) > 0));
                }
                rows.push((name.to_owned(), folder, ws, on, ids));
            }
        }
        let rows: Vec<(&str, &str, &str, &str, &[u32])> = rows.iter().map(|(a, b, c, d, e)| (a.as_str(), b.as_str(), c.as_str(), d.as_str(), e.as_slice())).collect();
        let mut world = World { bar: listing(&rows), dice, all, shut: vec![], log: vec![], open: vec![], cause: "*".into() };
        world.bar.sidebar.tells_wrote = true;
        let ids: Vec<String> = world.bar.projects.workspaces.iter().map(|ws| ws.id.clone()).collect();
        for (id, root) in ids.iter().zip(world.bar.projects.workspaces.iter().map(|ws| ws.root.clone()).collect::<Vec<_>>()) {
            let ago = world.some_time();
            world.note(None, id, &root, ago);
        }
        for (id, ws, root, agent) in world.all.clone() {
            world.status(id, agent);
            let ago = world.some_time();
            world.note(Some(id), &ws, &root, ago);
        }
        if let Some(&(id, ..)) = world.all.first() {
            world.bar.look_at(id);
        }
        world
    }

    fn some_time(&mut self) -> u64 {
        let ago = self.dice.of(&[30, 5 * MINUTE, 59 * MINUTE, 2 * HOUR, 11 * HOUR, 13 * HOUR, 2 * DAY, 9 * DAY]);
        ago + self.dice.roll(29)
    }

    /// As the Core notes it: of the Terminal, its workspace and its project,
    /// each the later one.
    fn note(&mut self, id: Option<u32>, ws: &str, root: &str, ago: u64) {
        let at = crate::core::seconds() - ago;
        let places = id.map(|id| (Of::Terminal, id.to_string())).into_iter().chain([(Of::Workspace, ws.to_owned()), (Of::Project, root.to_owned())]);
        for (kind, key) in places {
            match self.bar.sidebar.wrote.iter_mut().find(|one| one.kind == kind && one.key == key) {
                Some(one) => one.wrote = one.wrote.max(at),
                None => self.bar.sidebar.wrote.push(crate::rows::Wrote { kind, key, wrote: at, looked: at }),
            }
        }
    }

    fn status(&mut self, id: u32, agent: bool) {
        if !agent {
            self.bar.facts.insert(id, Facts { id, program: "zsh".into(), ..Facts::default() });
            return;
        }
        let status = self.dice.of(&["idle", "idle", "idle", "working", "blocked", "done", "error"]);
        super::tests::agent(&mut self.bar, id, status, "Ready");
        self.bar.sidebar.unseen.retain(|one| *one != id);
        if matches!(status, "blocked" | "done") {
            self.bar.sidebar.unseen.push(id);
        }
    }

    /// They go to it: its drawer opens for that, as by a hand.
    fn goes_to(&mut self, id: u32) {
        self.bar.look_at(id);
        let root = self.all.iter().find(|one| one.0 == id).unwrap().2.clone();
        self.shut.retain(|one| *one != root);
        self.cause = root;
    }

    fn archived(&self, id: u32, ws: &str) -> bool {
        let put = |row: Row| self.bar.sidebar.list.mark(&row).is_some_and(|mark| mark.put == Put::Archived);
        put(Row::Terminal(id)) || put(Row::Workspace(ws.to_owned()))
    }

    fn drawers(&self) -> Vec<(String, Option<bool>)> {
        ["/code/orbit", "/code/atlas", "/code/notes"].map(|root| (root.to_owned(), self.bar.drawer_open("local", root))).to_vec()
    }

    fn happens(&mut self) {
        self.open = self.drawers();
        let what = self.dice.roll(12);
        if what != 10 {
            self.bar.touch(false);
        }
        self.cause = String::new();
        let one = if self.all.is_empty() { None } else { let at = self.dice.roll(self.all.len() as u64) as usize; Some(self.all[at].clone()) };
        let project = self.dice.of(&["/code/orbit", "/code/atlas", "/code/notes"]).to_owned();
        match (what, one) {
            (0..=2, Some((id, ws, root, _))) => {
                self.log.push(format!("they write in {id}"));
                self.note(Some(id), &ws, &root, 0);
                self.shut.retain(|one| *one != root);
                self.cause = root;
            }
            // What was archived has no row to press.
            (3, Some((id, ws, ..))) if !self.archived(id, &ws) => {
                self.log.push(format!("{id} comes in front"));
                self.goes_to(id);
            }
            (4 | 5, Some((id, _, _, agent))) => {
                self.status(id, agent);
                self.log.push(format!("{id} is {:?}", self.bar.facts[&id].status));
            }
            (6, Some((id, ..))) if self.all.len() > 2 => {
                self.log.push(format!("{id} is closed"));
                self.all.retain(|one| one.0 != id);
                closes(&mut self.bar, id);
                if self.bar.selection() == Some(id) || self.bar.selection().is_none() {
                    let next = self.all[0].0;
                    self.log.push(format!("{next} comes in front"));
                    self.goes_to(next);
                }
            }
            (7, Some((id, ws, _, _))) => {
                let row = if self.dice.roll(2) == 0 { Row::Terminal(id) } else { Row::Workspace(ws) };
                let put = self.dice.of(&[Put::Done, Put::Archived]);
                self.log.push(format!("{row:?} is put {put:?}"));
                self.bar.sidebar.list.marks.retain(|(one, _)| *one != row);
                if self.dice.roll(3) > 0 {
                    self.bar.sidebar.list.marks.push((row, Placed { put, at: 100, why: crate::rows::Why::Person }));
                }
            }
            (8, Some((id, ..))) => {
                self.log.push(format!("{id} is pinned or not"));
                if self.bar.sidebar.pinned.contains(&id) { self.bar.sidebar.pinned.retain(|one| *one != id) } else { self.bar.sidebar.pinned.push(id) }
            }
            (9, _) => {
                if let Some(open) = self.bar.drawer_open("local", &project) {
                    self.log.push(format!("a hand turns {project}, which is {}", if open { "open" } else { "shut" }));
                    self.bar.turn_drawer("local", &project);
                    self.cause.clone_from(&project);
                    self.shut.retain(|one| *one != project);
                    if open {
                        self.shut.push(project);
                    }
                }
            }
            (10, _) => {
                self.log.push("an hour goes by".into());
                self.cause = "*".into();
                self.bar.sidebar.wrote.iter_mut().for_each(|one| one.wrote -= HOUR);
                self.bar.list.order.touch(crate::core::seconds() - HOUR - 1);
            }
            _ => {
                self.log.push(format!("the older ones of {project} are shown"));
                self.bar.show_older("local", &project);
            }
        }
    }

    /// What a person would hold against the list as it stands now.
    fn faults(&mut self) -> Vec<String> {
        names(&mut self.bar);
        let bar = &self.bar;
        let mut faults = Vec::new();
        let rows: Vec<_> = bar.list.places.iter().filter(|place| matches!(place.kind, Kind::Project(..) | Kind::Entry(..) | Kind::Agent(..) | Kind::Helper(..) | Kind::Older(..) | Kind::Shelf(..))).collect();
        for pair in rows.windows(2) {
            if pair[0].rect.y + pair[0].rect.height > pair[1].rect.y {
                faults.push(format!("{:?} lies over {:?}", pair[0].kind, pair[1].kind));
            }
        }
        for (at, place) in rows.iter().enumerate() {
            if rows[..at].iter().any(|one| one.kind == place.kind) {
                faults.push(format!("{:?} is there twice", place.kind));
            }
        }
        // One is lit, whichever it is.
        let lit: Vec<_> = rows.iter().filter(|place| bar.in_front(place.kind)).map(|place| place.kind).collect();
        if lit.len() != 1 {
            faults.push(format!("{} are lit: {lit:?}", lit.len()));
        }
        // Each row that shows no sign says how long ago it was.
        for place in &rows {
            let Some(said) = matches!(place.kind, Kind::Entry(..) | Kind::Agent(..)).then(|| bar.row_says(place.kind, false)).flatten() else { continue };
            let branches = matches!(place.kind, Kind::Entry(..)) && bar.list.entry(place.kind).unwrap().1.branches();
            if said.age.is_empty() && !branches && !said.state.signed() {
                faults.push(format!("{} says no time", said.name));
            }
        }
        // A conversation is in the list once, under the line, or put away.
        for (id, ws, root, agent) in &self.all {
            if !agent || bar.drawer_open("local", root) != Some(true) {
                continue;
            }
            let has = |kind: Kind| match kind {
                Kind::Agent(at, row, n) => bar.list.groups[at].rows[row].agents[n].terminal == *id,
                Kind::Entry(at, row) => bar.list.groups[at].rows[row].one().is_some_and(|one| one.terminal == *id),
                _ => false,
            };
            let seen = rows.iter().filter(|place| has(place.kind)).count();
            let entry = bar.list.groups[0].rows.iter().find(|entry| entry.workspace == *ws).unwrap();
            let put = entry.agents.iter().find(|one| one.terminal == *id).and_then(|one| entry.put_of(one));
            let drawer = bar.list.drawers.iter().find(|drawer| bar.list.groups[drawer.group].rows[drawer.first].root == *root).unwrap();
            let under = drawer.rows[drawer.rows.len() - drawer.older..].iter().flat_map(|&kind| bar.list.rows_of(kind)).any(|(_, kind)| has(kind));
            if seen > 1 || seen == 0 && put.is_none() && !under {
                faults.push(format!("{id} is there {seen} times"));
            }
        }
        for ((root, was), (_, is)) in self.open.iter().zip(self.drawers()) {
            if let (Some(was), Some(is)) = (was, is)
                && *was != is
                && self.cause != "*"
                && self.cause != *root
            {
                faults.push(format!("{root} {} under their hands", if is { "opened" } else { "shut" }));
            }
        }
        for root in &self.shut {
            if bar.drawer_open("local", root) == Some(true) {
                faults.push(format!("{root} was shut by hand and stands open"));
            }
        }
        // Every heading stands by the last written of what one can find in it,
        // and where that is nothing by when they last wrote in it at all.
        let told = |kind: Of, key: &str| bar.sidebar.wrote.iter().find(|one| one.kind == kind && one.key == key).map_or(0, |one| one.wrote);
        let stands = |root: &str| {
            let (mut last, mut shells) = (0, 0);
            for entry in bar.list.groups[0].rows.iter().filter(|entry| entry.root == root && entry.put.is_none()) {
                let of = |agent: Option<bool>| self.all.iter().filter(move |one| one.1 == entry.workspace && agent.is_none_or(|agent| one.3 == agent));
                if entry.own {
                    let agents = of(Some(true)).filter(|one| bar.sidebar.list.mark(&Row::Terminal(one.0)).is_none());
                    last = agents.map(|one| told(Of::Terminal, &one.0.to_string())).fold(last, u64::max);
                    shells = of(Some(false)).map(|one| told(Of::Terminal, &one.0.to_string())).fold(shells, u64::max);
                } else {
                    // By what is open in it, and where nothing is by itself.
                    let open = of(None).map(|one| told(Of::Terminal, &one.0.to_string())).max().unwrap_or(0);
                    last = last.max(if open > 0 { open } else { told(Of::Workspace, &entry.workspace) });
                }
            }
            if last > 0 { last.max(shells) } else { told(Of::Project, root) }
        };
        let heads: Vec<_> = bar.list.drawers.iter().map(|drawer| bar.list.groups[drawer.group].rows[drawer.first].root.clone()).map(|root| (stands(&root), root)).collect();
        if heads.windows(2).any(|pair| pair[0].0 < pair[1].0) {
            let now = crate::core::seconds();
            faults.push(format!("the projects do not stand by their times: {:?}", heads.iter().map(|(at, root)| format!("{root} {}", ago(now, *at))).collect::<Vec<_>>()));
        }
        faults
    }
}

#[test]
fn a_list_of_chance_is_whole_in_every_order_of_events() {
    let (mut found, mut tries) = (std::collections::BTreeMap::<String, (usize, u64, String)>::new(), 0);
    for seed in 1..=150 {
        let mut world = World::new(seed);
        if world.all.is_empty() {
            continue;
        }
        for _ in 0..25 {
            tries += 1;
            let faults = world.faults();
            if !faults.is_empty() {
                let kind = |fault: &str| fault.chars().filter(|c| !c.is_ascii_digit()).collect::<String>().split(':').next().unwrap().to_owned();
                for fault in faults {
                    let entry = found.entry(kind(&fault)).or_insert_with(|| (0, seed, format!("{fault}\n    {}\n{}", world.log.join("; "), world.bar.describe().lines().filter(|line| ["heading", "agent", "workspace", "older", "shelf", "project"].iter().any(|word| line.starts_with(word))).collect::<Vec<_>>().join("\n"))));
                    entry.0 += 1;
                }
                break;
            }
            world.happens();
        }
    }
    let all: Vec<_> = found.iter().map(|(kind, (times, seed, first))| format!("{times} x {kind} (first in {seed}): {first}")).collect();
    assert!(all.is_empty(), "of {tries} lists:\n{}", all.join("\n\n"));
}

/// A scheduled task ran in a copy that it made on another computer. While that
/// one is in front its row stands for the copy; from here the copy has a row
/// of its own.
#[test]
fn a_scheduled_run_on_another_computer_leaves_its_project_where_it_was() {
    let mut here = listing(&[("orbit", "", "orbit", "main", &[1])]);
    agent(&mut here, 1, "idle", "");
    told(&mut here, Of::Terminal, "1", 10 * MINUTE);
    told(&mut here, Of::Project, "/code/orbit", 10 * MINUTE);
    let mut there = listing(&[("atlas", "", "atlas", "main", &[2])]);
    agent(&mut there, 2, "idle", "");
    told(&mut there, Of::Terminal, "2", 2 * DAY);
    told(&mut there, Of::Project, "/code/atlas", 2 * DAY);
    a_task_ran_in(&mut there);
    here.lay_out((1280, 1200), 1.);
    here.groups_changed("local", vec![Group::local(), there.group("workbench", "online", "")]);
    let heads: Vec<String> = here.describe().lines().filter(|line| line.starts_with("heading ")).map(str::to_owned).collect();
    assert!(heads[0].starts_with("heading local.orbit "), "{heads:?}");
}

/// They mark a conversation that failed as done: they have dealt with it, and
/// its project is not red for it once it is shut, where nothing in it is.
#[test]
fn a_failure_that_was_marked_as_done_is_no_sign_of_its_shut_project() {
    let mut bar = orbit_and_atlas();
    opens(&mut bar, "orbit", 3);
    told(&mut bar, Of::Terminal, "3", 5 * MINUTE);
    agent(&mut bar, 1, "error", "API error");
    bar.look_at(3);
    bar.sidebar.list.marks = vec![(Row::Terminal(1), Placed { put: Put::Done, at: 100, why: crate::rows::Why::Person })];
    bar.touch(false);
    names(&mut bar);
    let red = |bar: &Bar| bar.describe().lines().filter(|line| line.starts_with("project-sign local.orbit ") || line.starts_with("agent local.1 ")).map(str::to_owned).collect::<Vec<_>>();
    assert_eq!(red(&bar), [""; 0], "open, nothing there is red");
    bar.turn_drawer("local", "/code/orbit");
    assert_eq!(red(&bar), [""; 0], "shut");
}

/// Mine Today has what they wrote in today, and not what an agent or a
/// scheduled task began.
#[test]
fn mine_today_has_nothing_that_a_program_began() {
    let mut bar = orbit_and_atlas();
    // Now: ten minutes ago was yesterday, a while after midnight.
    [(Of::Terminal, "1"), (Of::Workspace, "id-orbit"), (Of::Project, "/code/orbit")].into_iter().for_each(|(kind, key)| told(&mut bar, kind, key, 0));
    opens(&mut bar, "atlas", 3);
    told(&mut bar, Of::Terminal, "3", 0);
    a_task_ran_in(&mut bar);
    bar.see(tidy::Seeing { filter: tidy::Filter::MineToday, ..tidy::Seeing::default() });
    assert_eq!(names(&mut bar), ["workspace orbit", "agent 1"]);
}

/// What was archived and closed since is not offered to be restored: it would
/// come back to no row.
#[test]
fn what_was_archived_and_closed_is_not_offered_to_be_restored() {
    let mut bar = listing(&[("orbit", "", "orbit", "main", &[1]), ("orbit", "", "Pick the colours", "main", &[2])]);
    [1, 2].iter().for_each(|&id| agent(&mut bar, id, "idle", ""));
    [(1, 10 * MINUTE), (2, 5 * MINUTE)].iter().for_each(|&(id, ago)| told(&mut bar, Of::Terminal, &id.to_string(), ago));
    told(&mut bar, Of::Project, "/code/orbit", 5 * MINUTE);
    bar.sidebar.list.marks = vec![(Row::Workspace("id-Pick the colours".into()), Placed { put: Put::Archived, at: 100, why: crate::rows::Why::Person })];
    assert_eq!(names(&mut bar), ["workspace orbit", "agent 1"]);
    assert_eq!(bar.archived().iter().map(|one| one.workspace.as_str()).collect::<Vec<_>>(), ["id-Pick the colours"]);
    closes(&mut bar, 2);
    names(&mut bar);
    assert!(bar.archived().is_empty());
}

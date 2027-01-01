//! What a window holds, and where a workspace is while several are open: in
//! a window of its own, else in its project's, else in the main one. Whoever
//! asks for it, from wherever, is led there. With one window open all of it
//! is in that one, and nothing here is asked.
use super::list::Entry;
use super::*;
use crate::app::projects::Workspace;

/// What a window holds. That of a project or of a workspace is of one
/// computer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Holds {
    /// All that no other window has: the main window, whose list tells of
    /// those too.
    #[default]
    Everything,
    /// A project, by its folder: all of its workspaces, also those to come.
    Project(String),
    /// A workspace, by its id: one made for a task, or a folder without a
    /// project.
    Workspace(String),
}

/// The windows that are open for projects and workspaces of a computer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Open {
    /// What each holds.
    pub windows: Vec<Holds>,
    /// The workspaces that were taken back into the main window while their
    /// project has one, by their ids.
    pub back: Vec<String>,
}

impl From<Vec<Holds>> for Open {
    fn from(windows: Vec<Holds>) -> Open {
        Open { windows, back: Vec::new() }
    }
}

impl Open {
    /// The window a workspace is in: its own, else its project's, else the
    /// main one. `project` is the folder of its project: none of a temp
    /// project, which is in no project, and of one that no listing told of
    /// yet.
    fn window_of(&self, workspace: &str, project: Option<&str>) -> &Holds {
        let own = self.windows.iter().find(|holds| matches!(holds, Holds::Workspace(id) if id == workspace));
        let shared = || self.windows.iter().find(|holds| matches!(holds, Holds::Project(root) if project == Some(root))).filter(|_| !self.back.iter().any(|id| id == workspace));
        own.or_else(shared).unwrap_or(&Holds::Everything)
    }

    fn none(&self) -> bool {
        self.windows.is_empty()
    }
}

impl Holds {
    /// Whether the window's list has a row: also that of a workspace of its
    /// project that has a window of its own.
    pub(super) fn lists(&self, row: &Entry) -> bool {
        match self {
            Holds::Everything => true,
            Holds::Project(root) => row.root == *root,
            Holds::Workspace(id) => row.workspace == *id,
        }
    }
}

impl Bar {
    /// Makes this the window of a project or of a workspace. Its list shows
    /// all there is of that: what the main window's leaves out is chosen
    /// there, and for that one.
    pub fn holding(mut self, holds: Holds) -> Bar {
        self.list.seeing = tidy::Seeing::default();
        self.windows = vec![holds.clone()].into();
        self.holds = holds;
        self
    }

    /// What a window that holds this is for from now on, as its project's
    /// folder moved: none where that is where it was, or gone.
    pub fn moved_to(&self, holds: &Holds) -> Option<Holds> {
        let Holds::Project(root) = holds else { return None };
        self.projects.moved_from(root).map(|to| Holds::Project(to.to_owned()))
    }

    /// This window goes along to where its project is now, with what is in
    /// front in it.
    pub fn go_along(&mut self, to: Holds) {
        for held in self.windows.windows.iter_mut().filter(|held| **held == self.holds) {
            held.clone_from(&to);
        }
        self.holds = to;
        self.lay_out(self.size, self.scale);
    }

    /// Tells which windows are open for a project or a workspace of this
    /// computer. What one of them has now is in front here no more, and does
    /// not come back in front as that window closes. Whether they are others
    /// than before.
    pub fn tell_windows(&mut self, windows: impl Into<Open>) -> bool {
        let mut windows = windows.into();
        if self.holds != Holds::Everything && !windows.windows.contains(&self.holds) {
            windows.windows.push(self.holds.clone());
        }
        if self.windows == windows {
            return false;
        }
        // What shows because nothing was looked at yet stays too, whatever
        // comes before it in the list.
        self.focus = self.focus();
        self.windows = windows;
        if self.browsers.selection().is_some_and(|key| self.has_here(key) == Some(false)) {
            self.browsers.active = None;
        }
        self.focus = self.focus();
        self.list.reveal = true;
        self.lay_out(self.size, self.scale);
        true
    }

    /// Whether a workspace is in this window.
    pub fn here(&self, workspace: &str) -> bool {
        *self.window_of(workspace) == self.holds
    }

    /// Whether a Terminal, a Helper or a page is: none while nothing tells
    /// yet which workspace it is in.
    pub(super) fn has_here(&self, id: u32) -> Option<bool> {
        self.window_with(id).map(|window| *window == self.holds)
    }

    /// The window a workspace is in, by its id or that of one of its
    /// repositories.
    pub fn window_of(&self, workspace: &str) -> &Holds {
        if self.windows.none() {
            return &Holds::Everything;
        }
        match self.projects.row_of(workspace) {
            Some(ws) => self.window_of_listed(ws),
            None => self.windows.window_of(workspace, None),
        }
    }

    fn window_of_listed(&self, ws: &Workspace) -> &Holds {
        self.windows.window_of(&ws.id, (!ws.temp).then_some(ws.root.as_str()))
    }

    /// The window that has a project, by its folder: the page its new work
    /// is written on is there.
    pub fn window_of_project(&self, root: &str) -> &Holds {
        self.windows.windows.iter().find(|holds| matches!(holds, Holds::Project(held) if held == root)).unwrap_or(&Holds::Everything)
    }

    /// What a project or a workspace is called in the list: none where it is
    /// not there.
    pub fn name_held(&self, holds: &Holds) -> Option<String> {
        match holds {
            Holds::Everything => None,
            Holds::Workspace(id) => self.work_name(id),
            Holds::Project(root) => self.projects.main(root).map(|ws| self.called(root, &ws.project)),
        }
    }

    /// The window a Terminal, a Helper or a page is in: none while nothing
    /// tells yet which workspace it is in.
    pub fn window_with(&self, id: u32) -> Option<&Holds> {
        if self.windows.none() {
            return Some(&Holds::Everything);
        }
        if self.browsers.page(id).is_some() {
            return match self.browsers.workspace(id) {
                Some(ws) => Some(self.window_of(ws)),
                None => self.window_with(self.browsers.opener(id)?),
            };
        }
        let root = self.sidebar.helpers.root(id);
        // Until the projects are read, rows of folders stand for them.
        match self.projects.workspace(root).filter(|_| self.projects.ready) {
            Some(ws) => Some(self.window_of_listed(ws)),
            None => self.projects.coming(root).map(|ws| self.window_of(ws)),
        }
    }

    /// The window that has what somebody asks for with a press: on a row of
    /// a list, by its number, in Search or in the bell's list. It comes
    /// forward. This is asked of the computer the row is of. What is about
    /// more than one project is the main window's, whoever asks. Of what a
    /// program asks for, as `moonship open` and `moonship focus`, the Core
    /// tells: the window that has it shows it, and none comes forward.
    pub fn leads_to(&self, action: &Action) -> &Holds {
        match action {
            Action::Open { workspace, .. } => self.window_of(workspace),
            Action::Agent { terminal, .. } | Action::Helper { terminal, .. } | Action::Member { terminal, .. } | Action::Project { terminal: Some(terminal), .. } => self.window_with(*terminal).unwrap_or(&Holds::Everything),
            Action::Add { project, .. } | Action::Project { project, .. } => self.window_of_project(project),
            // The page of its project, with its folder chosen there; a temp
            // project has one of its own.
            Action::Work { workspace, .. } => match self.projects.row_of(workspace) {
                Some(ws) if !ws.temp => self.window_of_project(&ws.root),
                _ => self.window_of(workspace),
            },
            Action::New => self.creation_source().map_or(&Holds::Everything, |ws| self.window_of_project(&ws.root)),
            Action::Starting(id) => self.starting.iter().find(|start| start.id == *id).map_or(&Holds::Everything, |start| self.window_of_project(&start.root)),
            Action::Task(at) => self.tasks.get(*at).map_or(&Holds::Everything, |task| self.window_of_run(task)),
            Action::Temp(_)
            | Action::Coming { .. }
            | Action::Folder(_)
            | Action::PullRequests
            | Action::Tasks
            | Action::Bell
            | Action::Notice
            | Action::Others
            | Action::OthersAway
            | Action::Computers
            | Action::Settings
            | Action::Agents
            | Action::Servers
            | Action::Awake
            | Action::Usage(_)
            | Action::CanWork => &Holds::Everything,
            Action::Hide
            | Action::Search
            | Action::Fold { .. }
            | Action::Older { .. }
            | Action::Shelf { .. }
            | Action::Team { .. }
            | Action::Archived
            | Action::AskAgain(_)
            | Action::Recover { .. }
            | Action::Filter
            | Action::See(_)
            | Action::Done { .. }
            | Action::Snooze { .. }
            | Action::Put { .. }
            | Action::Read { .. }
            | Action::ReadAll
            | Action::LetGo
            | Action::BlocksPresses
            | Action::ChosenMenu => &self.holds,
        }
    }

    /// That of a task's last run: where its Terminal is, or its folder,
    /// where its conversation goes on. The page of all tasks for one that
    /// has none to open.
    fn window_of_run(&self, task: &task_lines::TaskLine) -> &Holds {
        match task.terminal.filter(|&id| self.has_terminal(id)) {
            Some(id) => self.window_with(id).unwrap_or(&Holds::Everything),
            None => self.projects.holding(&task.folder).filter(|_| task.opens()).map_or(&Holds::Everything, |ws| self.window_of_listed(ws)),
        }
    }

    /// What comes in front here once the Terminal in front is not in `now`
    /// any more: of those in this window the one its Core would choose. That
    /// one has a single Terminal in front for all windows, and chooses for
    /// that.
    pub(super) fn next_here(&self, now: &Sidebar) -> Option<u32> {
        let Some(front) = self.focus.filter(|&id| !self.windows.none() && self.sidebar.contains(id) && !now.contains(id)) else { return now.focus };
        let open = self.ids().into_iter().filter(|&id| self.browsers.page(id).is_none());
        let (here, mut gone): (Vec<_>, Vec<_>) = open.partition(|&id| id == front || self.has_here(id) == Some(true));
        let workspaces = here.iter().filter_map(|&id| Some((id, self.workspace_id(id)?.to_owned()))).collect();
        gone.extend(here.into_iter().filter(|&id| !now.contains(id)));
        Sidebar { focus: Some(front), workspaces, ..self.sidebar.clone() }.without(&gone, &self.projects.stands()).focus
    }

    /// What one looks at here is to be in front for the Core too, where that
    /// has another Terminal of this window in front yet: one that a window
    /// showed which closed since. A program that asks for that one would be
    /// no news. Which one that is: the Core may have been asked for another
    /// meanwhile, that this window has not heard of yet, and keeps it.
    pub fn takes_front(&mut self, id: u32) -> Option<u32> {
        let was = self.told_focus.filter(|&told| told != id && self.has_here(told) == Some(true))?;
        self.asked.pop_back_if(|(asked, until)| *asked == id && until.is_some());
        self.waits_for(id, false);
        Some(was)
    }

    /// The same while nobody is at this window: what the Core's front is to
    /// go on to, and from what. A Core of before 0.42.2 does not do that.
    pub fn hands_front(&mut self) -> Option<(u32, u32)> {
        let (id, was) = self.focus().zip(self.told_focus)?;
        (was != id && self.has_here(was) == Some(true)).then(|| {
            self.waits_for(id, false);
            (id, was)
        })
    }

    /// A listing came: it may tell now which window the Core's front is in,
    /// where nothing did before, or where the one stands that is to be in
    /// front here. Whether that is to be taken again.
    pub(super) fn look_again(&self) -> bool {
        let waits = self.sidebar.focus != self.told_focus || self.front_at.is_some();
        lock(&self.told).changed |= waits;
        waits
    }

    /// Whether the Core only hands its front on, from a Terminal of another
    /// window that went: nobody asked for the one it puts there.
    pub(super) fn handed_on(&self, now: &Sidebar) -> bool {
        !self.windows.none() && self.told_focus.is_some_and(|old| self.focus != Some(old) && !now.contains(old))
    }
}

#[cfg(test)]
mod tests {
    use super::super::list::Group;
    use super::super::task_lines::TaskLine;
    use super::*;
    use crate::layout::Layout;

    const MAIN: Holds = Holds::Everything;

    fn project(name: &str) -> Holds {
        Holds::Project(format!("/code/{name}"))
    }

    fn own(id: &str) -> Holds {
        Holds::Workspace(id.into())
    }

    /// Orbit: its own folder with Terminals 1 and 2, Fix made for a task
    /// with 3, and Skip with 4, which is pinned. Atlas: its own folder with
    /// 5, and Port with 6. Without a project a folder of Orbit with 7, and
    /// one elsewhere with 8.
    fn listed() -> Vec<Workspace> {
        let rows: [(&str, &str, &str, &str, &[u32]); 7] = [
            ("orbit", "/code/orbit", "/code/orbit", "orbit", &[1, 2]),
            ("fix", "/code/orbit", "/w/fix", "orbit", &[3]),
            ("skip", "/code/orbit", "/w/skip", "orbit", &[4]),
            ("atlas", "/code/atlas", "/code/atlas", "atlas", &[5]),
            ("port", "/code/atlas", "/w/port", "atlas", &[6]),
            ("api", "/code/orbit", "/code/orbit/crates/api", "", &[7]),
            ("notes", "/home/notes", "/home/notes", "", &[8]),
        ];
        let row = |(added, (name, root, folder, project, terminals)): (usize, (&str, &str, &str, &str, &[u32]))| Workspace {
            id: format!("id-{name}"),
            added,
            root: root.into(),
            project: if project.is_empty() { name } else { project }.into(),
            shared_prefix: 0,
            name: name.into(),
            folder: folder.into(),
            branch: "main".into(),
            git: true,
            repositories: vec![],
            own: true,
            deletable: false,
            terminals: terminals.to_vec(),
            setup: None,
            temp: project.is_empty(),
            keep_in: (name == "api").then(|| "id-orbit".into()),
            checkout: None,
            named: false,
        };
        rows.into_iter().enumerate().map(row).collect()
    }

    /// What their Core has, the first Terminal in front.
    fn core() -> Layout {
        let mut core = Layout::default();
        for ws in listed() {
            for id in ws.terminals {
                core.add(id);
                core.workspaces.insert(id, ws.id.clone());
            }
        }
        core.pin(4, true).unwrap();
        core.focus(1).unwrap();
        core
    }

    /// The window that holds something, while those that hold `open` are.
    fn window(core: &Layout, holds: Holds, open: &[Holds]) -> Bar {
        let mut bar = Bar::new(Shared::default());
        if holds != MAIN {
            // As the main window's list was left.
            bar.list.seeing.filter = Filter::NeedsYou;
            bar = bar.holding(holds);
        }
        bar.projects.workspaces = listed();
        bar.projects.index();
        bar.projects.ready = true;
        bar.lay_out((1280, 1200), 1.);
        bar.tell_windows(open.to_vec());
        tell(core, &mut bar);
        bar
    }

    /// The person wrote in each of them a minute after the next.
    fn tell(core: &Layout, bar: &mut Bar) -> Option<Update> {
        let mut told = core.sidebar();
        let at = |id: u32| crate::core::seconds() - 60 * u64::from(id);
        told.wrote = (1..9).map(|id| crate::rows::Wrote { kind: crate::rows::Place::Terminal, key: id.to_string(), wrote: at(id), looked: at(id) }).collect();
        told.tells_wrote = true;
        lock(&bar.told).hears(told);
        bar.take()
    }

    /// The rows of its list from the top down, that of what is in front
    /// with a star.
    fn rows(bar: &mut Bar) -> Vec<String> {
        bar.groups_changed("local", vec![Group::local()]);
        bar.lay_out((1280, 1200), 1.);
        let row = |line: &str| {
            let (kind, rest) = line.split_once(' ')?;
            let name = rest.split(' ').next()?.trim_start_matches("local.");
            let star = if line.contains(" front ") { "*" } else { "" };
            ["project", "workspace", "temp", "starting", "task"].contains(&kind).then(|| format!("{kind} {name}{star}"))
        };
        bar.describe().lines().filter_map(row).collect()
    }

    /// Where the keys of the first nine rows go.
    fn numbers(bar: &Bar) -> Vec<String> {
        let goes = |action| match action {
            Action::Open { workspace, .. } => workspace,
            Action::Starting(id) => format!("start {id}"),
            other => format!("{other:?}"),
        };
        (0..9).map_while(|n| bar.row_action(n)).map(goes).collect()
    }

    fn source(bar: &Bar) -> Option<&str> {
        bar.creation_source().map(|ws| ws.id.as_str())
    }

    /// A window can hear of two Terminals in front at once: that of its own
    /// press, and the one a program asked for right after, which was in front
    /// before.
    #[test]
    fn what_a_program_asks_for_right_after_one_looked_elsewhere_comes_in_front() {
        let mut core = core();
        let mut bar = window(&core, MAIN, &[]);
        assert_eq!(bar.focus(), Some(1));
        bar.look_at(2);
        core.focus(2).unwrap();
        lock(&bar.told).hears(core.sidebar());
        core.focus(1).unwrap();
        tell(&core, &mut bar);
        assert_eq!((bar.focus(), bar.told_focus), (Some(1), Some(1)));
        // The press alone is no news as the Core tells of it, and what one
        // looked at since stays.
        bar.look_at(2);
        bar.look_at(5);
        core.focus(2).unwrap();
        tell(&core, &mut bar);
        assert_eq!((bar.focus(), bar.told_focus), (Some(5), Some(2)));
    }

    /// The main window shows a page right after another window asked for its
    /// own Terminal, which this one has not heard of yet: the Core tells of
    /// both, and nobody asked for the second one but this window.
    #[test]
    fn a_page_shown_here_stays_where_another_window_asked_for_its_own_just_before() {
        let mut core = core();
        let mut main = window(&core, MAIN, &[project("atlas")]);
        let (page, _) = main.open_page(700, 1, Opening::Tab);
        main.look_at(page);
        for front in [5, 1] {
            core.focus(front).unwrap();
            assert_eq!(tell(&core, &mut main), Some(Update::Refresh));
            assert_eq!((main.selection(), main.focus()), (Some(page), Some(1)), "{front}");
        }
        // Heard of at once, too.
        main.look_at(page);
        core.focus(5).unwrap();
        lock(&main.told).hears(core.sidebar());
        core.focus(1).unwrap();
        tell(&core, &mut main);
        assert_eq!(main.selection(), Some(page));
        // Another tab pressed right after it stays in front meanwhile.
        main.look_at(page);
        main.look_at(2);
        for front in [5, 1, 2] {
            core.focus(front).unwrap();
            assert_eq!((tell(&core, &mut main), main.selection()), (Some(Update::Refresh), Some(2)), "{front}");
        }
        // A program brings the Terminal in front of it: after another one of
        // this window, or later.
        core.focus(1).unwrap();
        tell(&core, &mut main);
        for (other, later) in [(2, false), (5, true)] {
            main.look_at(page);
            if later {
                main.asked.back_mut().unwrap().1 = Some(Instant::now());
            }
            for front in [other, 1] {
                core.focus(front).unwrap();
                tell(&core, &mut main);
            }
            assert_eq!(main.selection(), Some(1), "{other}");
        }
    }

    /// As a window closes and gives back what it had in front, the Core is to
    /// look at what stands here, and right after at what came. The first is
    /// no news as it tells of that: the window went back there for a moment,
    /// and a file that came along stayed behind its Terminal.
    #[test]
    fn what_a_window_that_closed_gives_back_stays_in_front_as_the_core_tells_of_what_stood_there() {
        for here in [true, false] {
            let mut core = core();
            let mut main = window(&core, MAIN, &[own("id-port")]);
            core.focus(6).unwrap();
            tell(&core, &mut main);
            assert_eq!((main.focus(), main.told_focus), (Some(1), Some(6)));
            main.tell_windows(vec![]);
            match here {
                true => assert_eq!(main.takes_front(1), Some(6)),
                false => assert_eq!(main.hands_front(), Some((1, 6))),
            }
            main.look_at(6);
            for front in [1, 6] {
                core.focus(front).unwrap();
                tell(&core, &mut main);
                assert_eq!(main.focus(), Some(6), "{here} {front}");
            }
            // Nothing is waited for any more: a program is heard.
            assert!(main.asked.is_empty(), "{here} {:?}", main.asked);
            for front in [1, 6] {
                core.focus(front).unwrap();
                tell(&core, &mut main);
                assert_eq!(main.focus(), Some(front), "{here}");
            }
        }
    }

    #[test]
    fn a_workspace_is_in_its_own_window_else_in_its_projects_else_in_the_main_one() {
        let (orbit, atlas) = (project("orbit"), project("atlas"));
        // What is open, and the window of each: of a project's own folder,
        // of what was made for a task there, of the same pinned, of a temp
        // project in the project's folder, and of one that is elsewhere.
        let all = ["id-orbit", "id-fix", "id-skip", "id-api", "id-notes"];
        let table = [
            (vec![], [&MAIN, &MAIN, &MAIN, &MAIN, &MAIN]),
            (vec![atlas.clone(), own("id-port")], [&MAIN, &MAIN, &MAIN, &MAIN, &MAIN]),
            (vec![orbit.clone()], [&orbit, &orbit, &orbit, &MAIN, &MAIN]),
            (vec![own("id-fix")], [&MAIN, &own("id-fix"), &MAIN, &MAIN, &MAIN]),
            (vec![own("id-skip"), own("id-api")], [&MAIN, &MAIN, &own("id-skip"), &own("id-api"), &MAIN]),
            // Its own goes before its project's, whichever opened first.
            (vec![orbit.clone(), own("id-fix")], [&orbit, &own("id-fix"), &orbit, &MAIN, &MAIN]),
            (vec![own("id-fix"), orbit.clone()], [&orbit, &own("id-fix"), &orbit, &MAIN, &MAIN]),
            (vec![own("id-notes"), orbit.clone(), atlas.clone()], [&orbit, &orbit, &orbit, &MAIN, &own("id-notes")]),
        ];
        let core = core();
        for (open, windows) in &table {
            let bar = window(&core, MAIN, open);
            for (ws, holds) in all.iter().zip(windows) {
                assert_eq!(bar.window_of(ws), *holds, "{ws} with {open:?}");
                assert_eq!(bar.here(ws), **holds == MAIN, "{ws} with {open:?}");
            }
        }
        // One that no listing told of yet is known by its id alone.
        let of = |project, open: &[Holds]| Open::from(open.to_vec()).window_of("new", project).clone();
        assert_eq!(of(None, &[orbit.clone(), own("new")]), own("new"));
        assert_eq!(of(None, std::slice::from_ref(&orbit)), MAIN);
        // One of the project that comes later is there too.
        assert_eq!(of(Some("/code/orbit"), std::slice::from_ref(&orbit)), orbit);
    }

    /// The window of a project whose folder moved has what it had at once,
    /// before it is told anew which windows are open.
    #[test]
    fn a_window_that_goes_along_with_its_project_lets_go_of_nothing() {
        let mut core = core();
        core.focus(3).unwrap();
        let mut bar = window(&core, project("orbit"), &[project("orbit"), own("id-skip")]);
        let before = rows(&mut bar);
        assert!(before.contains(&"workspace fix*".to_owned()), "{before:?}");
        for ws in bar.projects.workspaces.iter_mut().filter(|ws| ws.root == "/code/orbit") {
            ws.root = "/work/orbit".into();
        }
        bar.projects.index();
        let there = Holds::Project("/work/orbit".into());
        bar.go_along(there.clone());
        assert_eq!((rows(&mut bar), bar.window_holds()), (before, &there));
        assert_eq!(["id-orbit", "id-fix", "id-skip"].map(|ws| bar.window_of(ws).clone()), [there.clone(), there, own("id-skip")]);
    }

    #[test]
    fn what_shows_of_itself_stays_as_another_window_closes() {
        let orbit = project("orbit");
        let mut core = core();
        core.focus(2).unwrap();
        // The Core has one of the other window in front: the first row that
        // is here shows.
        let mut main = window(&core, MAIN, std::slice::from_ref(&orbit));
        assert_eq!(main.focus(), Some(5));
        assert!(main.tell_windows(vec![]));
        assert_eq!(main.focus(), Some(5));
    }

    #[test]
    fn a_workspace_taken_back_is_in_the_main_window_while_its_project_keeps_the_others() {
        let orbit = project("orbit");
        let back = |windows: &[Holds]| Open { windows: windows.to_vec(), back: vec!["id-fix".into()] };
        let core = core();
        let (mut main, mut other) = (window(&core, MAIN, std::slice::from_ref(&orbit)), window(&core, orbit.clone(), std::slice::from_ref(&orbit)));
        other.look_at(3);
        for bar in [&mut main, &mut other] {
            assert!(bar.tell_windows(back(std::slice::from_ref(&orbit))));
            assert_eq!(["id-orbit", "id-fix", "id-skip"].map(|id| bar.window_of(id).clone()), [orbit.clone(), MAIN, orbit.clone()]);
            // Its Terminal is there with it, and whoever asks is led there.
            assert_eq!(bar.window_with(3), Some(&MAIN));
            assert_eq!(bar.leads_to(&Action::Open { computer: "local".into(), workspace: "id-fix".into(), terminal: None }), &MAIN);
            // The page for new work stays with the project.
            assert_eq!(bar.leads_to(&Action::Work { computer: "local".into(), workspace: "id-fix".into() }), &orbit);
        }
        assert_eq!((main.here("id-fix"), other.here("id-fix"), other.focus()), (true, false, Some(4)));
        // A window of its own has it before all.
        main.tell_windows(back(&[orbit.clone(), own("id-fix")]));
        assert_eq!(main.window_of("id-fix"), &own("id-fix"));
        // Without the window of its project nothing is taken back.
        main.tell_windows(back(&[]));
        assert_eq!(main.window_of("id-fix"), &MAIN);
    }

    #[test]
    fn whoever_asks_for_something_is_led_to_the_window_that_has_it_from_every_window() {
        let (orbit, port, api) = (project("orbit"), own("id-port"), own("id-api"));
        let open = [orbit.clone(), port.clone(), api.clone()];
        let mut core = core();
        core.add_helper(9, 3);
        let computer = || "local".to_owned();
        let row = |ws: &str| Action::Open { computer: computer(), workspace: ws.into(), terminal: None };
        let work = |ws: &str| Action::Work { computer: computer(), workspace: ws.into() };
        for holds in [&MAIN, &orbit, &port, &api] {
            let mut bar = window(&core, holds.clone(), &open);
            bar.starting.push(starts::Row { id: 7, root: "/code/orbit".into(), project: "orbit".into(), name: "New".into(), folder: String::new(), agent: String::new(), profile: String::new(), far: None, failed: None });
            let task = |folder: &str, session: &str, terminal| TaskLine { folder: folder.into(), session: session.into(), terminal, ..TaskLine::default() };
            bar.tasks = vec![task("/code/orbit", "", Some(6)), task("/w/port", "kept", None), task("/code/orbit", "", None)];
            let (page, _) = bar.open_page(700, 6, Opening::Tab);
            let doors = [
                // A row of the list, or Search.
                (row("id-orbit"), &orbit),
                (row("id-fix"), &orbit),
                (row("id-port"), &port),
                (row("id-api"), &api),
                (row("id-atlas"), &MAIN),
                (row("id-notes"), &MAIN),
                (Action::Agent { computer: computer(), terminal: 2 }, &orbit),
                (Action::Helper { computer: computer(), terminal: 9 }, &orbit),
                (Action::Agent { computer: computer(), terminal: page }, &port),
                (Action::Starting(7), &orbit),
                // The page of new work: the project's, also at the folder
                // of a workspace that has a window.
                (Action::Add { computer: computer(), project: "/code/orbit".into() }, &orbit),
                (Action::Add { computer: computer(), project: "/code/atlas".into() }, &MAIN),
                (work("id-fix"), &orbit),
                (work("id-port"), &MAIN),
                (work("id-api"), &api),
                // A task's: its last run's, else all tasks.
                (Action::Task(0), &port),
                (Action::Task(1), &port),
                (Action::Task(2), &MAIN),
                (Action::Tasks, &MAIN),
                (Action::PullRequests, &MAIN),
                (Action::Settings, &MAIN),
                // What is about the list is done where it stands.
                (Action::Filter, holds),
                (Action::Fold { computer: computer(), project: "/code/orbit".into() }, holds),
            ];
            for (action, window) in &doors {
                assert_eq!(bar.leads_to(action), *window, "{action:?} in {holds:?}");
            }
            // A notification, the most urgent one, or a pressed link is of
            // a Terminal.
            for (id, window) in [(1, &orbit), (3, &orbit), (9, &orbit), (5, &MAIN), (6, &port), (7, &api), (8, &MAIN), (page, &port)] {
                assert_eq!(bar.window_with(id), Some(window), "{id} in {holds:?}");
            }
            // A folder let go of over the Dock's icon.
            let folder = |path: &str| bar.leads_to(&work(&bar.projects.main_of(path).unwrap().id));
            assert_eq!((folder("/code/orbit/src"), folder("/w/fix"), folder("/code/atlas")), (&orbit, &orbit, &MAIN));
            // New Work: here if this window has the project.
            assert_eq!(bar.leads_to(&Action::New), if [&orbit, &api].contains(&holds) { &orbit } else { &MAIN });
        }
    }

    #[test]
    fn each_window_lists_what_it_holds_and_shows_nothing_that_is_in_another() {
        let (orbit, port, api) = (project("orbit"), own("id-port"), own("id-api"));
        let core = core();
        let see = |holds: &Holds, open: &[Holds]| {
            let mut bar = window(&core, holds.clone(), open);
            bar.starting.push(starts::Row { id: 7, root: "/code/orbit".into(), project: "orbit".into(), name: "New".into(), folder: String::new(), agent: String::new(), profile: String::new(), far: None, failed: None });
            (rows(&mut bar), bar)
        };
        let all = ["workspace orbit", "workspace skip", "starting 7", "workspace fix", "workspace atlas", "workspace port", "project No_Project", "temp api", "temp notes"];
        let lit = |rows: &[&str], front: &str| rows.iter().map(|row| if *row == front { format!("{row}*") } else { row.to_string() }).collect::<Vec<_>>();
        // Alone, the main window has it all.
        let (listed, bar) = see(&MAIN, &[]);
        assert_eq!(listed, lit(&all, "workspace orbit"));
        assert_eq!((bar.focus(), bar.workspace_tabs(), source(&bar)), (Some(1), vec![vec![4], vec![1], vec![2], vec![3]], Some("id-orbit")));
        // Nothing moves in its list as others open, nor in its numbers; in
        // front is the first of what stayed.
        let open = [orbit.clone(), port.clone(), api.clone()];
        let (listed, bar) = see(&MAIN, &open);
        assert_eq!(listed, lit(&all, "workspace atlas"));
        assert_eq!(numbers(&bar), ["id-orbit", "id-skip", "start 7", "id-fix", "id-atlas", "id-port", "id-api", "id-notes"]);
        assert_eq!((bar.focus(), bar.workspace_tabs(), source(&bar)), (Some(5), vec![vec![5]], Some("id-atlas")));
        // The project's: its own folder, the pinned one and the others, and
        // nothing that is without a project, also in its own folder.
        let (listed, bar) = see(&orbit, &open);
        assert_eq!(listed, lit(&all[..4], "workspace orbit"));
        assert_eq!(numbers(&bar), ["id-orbit", "id-skip", "start 7", "id-fix"]);
        assert_eq!((bar.focus(), bar.workspace_tabs(), source(&bar)), (Some(1), vec![vec![4], vec![1], vec![2], vec![3]], Some("id-orbit")));
        // A workspace's: its row under the heading of its project.
        let (listed, bar) = see(&port, &open);
        assert_eq!(listed, ["project atlas", "workspace port*"]);
        assert_eq!(numbers(&bar), ["id-port"]);
        assert_eq!((bar.focus(), bar.workspace_tabs(), source(&bar)), (Some(6), vec![vec![6]], Some("id-atlas")));
        // That of a folder without a project: its row in the drawer of all
        // those. Work kept from it goes to the project its folder is in.
        let (listed, bar) = see(&api, &open);
        assert_eq!(listed, ["project No_Project", "temp api*"]);
        assert_eq!(numbers(&bar), ["id-api"]);
        assert_eq!((bar.focus(), bar.workspace_tabs(), source(&bar)), (Some(7), vec![vec![7]], Some("id-orbit")));
        // A workspace that left its project's window still has its row there.
        let (listed, bar) = see(&orbit, &[orbit.clone(), own("id-orbit"), own("id-skip")]);
        assert_eq!((listed, bar.focus()), (lit(&all[..4], "workspace fix"), Some(3)));
    }

    #[test]
    fn new_work_is_offered_for_no_project_that_has_a_window() {
        let core = core();
        let (orbit, atlas) = (project("orbit"), project("atlas"));
        let mut bar = window(&core, MAIN, std::slice::from_ref(&orbit));
        // Without a project in the folder of one that has: for the one
        // used last of the others, or the first.
        bar.look_at(7);
        assert_eq!(source(&bar), Some("id-atlas"));
        for id in [6, 3] {
            bar.projects.remember(id);
        }
        assert_eq!(source(&bar), Some("id-atlas"));
        // The page for one that has a window lights no row here and has no
        // tabs of it beside it.
        bar.show_new_work(Some(Page { of: Some("id-orbit".into()), behind: false }));
        assert!(!rows(&mut bar).iter().any(|row| row.ends_with('*')));
        assert_eq!(bar.workspace_tabs(), Vec::<Vec<u32>>::new());
        bar.show_new_work(Some(Page { of: Some("id-atlas".into()), behind: false }));
        assert!(rows(&mut bar).contains(&"workspace atlas*".to_owned()));
        assert_eq!(bar.workspace_tabs(), [vec![5], vec![6]]);
        bar.show_new_work(None);
        // Each has one: none is left to offer.
        bar.tell_windows(vec![orbit.clone(), atlas]);
        assert_eq!(source(&bar), None);
        // Whatever is in front in a project's window, it is for that one;
        // also with nothing open there.
        let mut own_window = window(&core, orbit.clone(), &[orbit]);
        own_window.look_at(3);
        assert_eq!(source(&own_window), Some("id-orbit"));
        tell(&Layout::default(), &mut own_window);
        assert_eq!((own_window.focus(), source(&own_window)), (None, Some("id-orbit")));
    }

    /// The Core has one Terminal in front for all windows.
    #[test]
    fn what_comes_in_front_in_one_window_moves_no_other() {
        let orbit = project("orbit");
        let open = std::slice::from_ref(&orbit);
        let mut core = core();
        let (mut main, mut other) = (window(&core, MAIN, open), window(&core, orbit.clone(), open));
        assert_eq!((main.focus(), other.focus()), (Some(5), Some(1)));
        // As with `moonship focus`: the window that has it shows it.
        core.focus(3).unwrap();
        assert_eq!((tell(&core, &mut main), tell(&core, &mut other)), (Some(Update::Refresh), Some(Update::Follow)));
        assert_eq!((main.focus(), other.focus()), (Some(5), Some(3)));
        core.focus(7).unwrap();
        assert_eq!((tell(&core, &mut main), tell(&core, &mut other)), (Some(Update::Follow), Some(Update::Refresh)));
        assert_eq!((main.focus(), other.focus()), (Some(7), Some(3)));
        // A page here gives way to a Terminal that comes in front here, and
        // to none that does elsewhere.
        let (page, _) = main.open_page(700, 5, Opening::Tab);
        main.look_at(page);
        core.focus(1).unwrap();
        tell(&core, &mut main);
        assert_eq!(main.selection(), Some(page));
        core.focus(8).unwrap();
        tell(&core, &mut main);
        assert_eq!(main.selection(), Some(8));
        // A new tab of an agent, in its workspace.
        core.add(9);
        core.workspaces.insert(9, "id-fix".into());
        core.focus(9).unwrap();
        tell(&core, &mut main);
        tell(&core, &mut other);
        assert_eq!((main.focus(), other.focus()), (Some(8), Some(9)));
        assert_eq!(other.workspace_tabs(), [vec![4], vec![1], vec![2], vec![3], vec![9]]);
        // Looking at what is in another window is no way to have it here.
        main.look_at(9);
        assert_eq!((main.focus(), main.asked_for(9)), (Some(8), None));
    }

    #[test]
    fn where_the_front_closes_the_next_of_the_same_window_comes_in_front_and_no_other_window_moves() {
        let orbit = project("orbit");
        let open = std::slice::from_ref(&orbit);
        let mut core = core();
        core.focus(3).unwrap();
        let (mut main, mut other) = (window(&core, MAIN, open), window(&core, orbit.clone(), open));
        main.look_at(8);
        assert_eq!((main.focus(), other.focus()), (Some(8), Some(3)));
        // The Core goes on with the nearest of all, which is the main
        // window's: nobody asked for that one.
        core.remove(3);
        assert_eq!(core.sidebar().focus, Some(5));
        tell(&core, &mut main);
        tell(&core, &mut other);
        assert_eq!((main.focus(), other.focus()), (Some(8), Some(2)));
        // One closed here while the Core has another window's in front.
        other.look_at(1);
        core.remove(1);
        tell(&core, &mut other);
        assert_eq!(other.focus(), Some(2));
        // The last ones: nothing is in front, and never what is elsewhere.
        for id in [2, 4] {
            core.remove(id);
        }
        tell(&core, &mut main);
        tell(&core, &mut other);
        assert_eq!((main.focus(), other.focus(), other.nothing()), (Some(8), None, true));
        assert!(other.workspace_tabs().is_empty());
        // One that comes later is shown as it comes.
        core.add(10);
        core.workspaces.insert(10, "id-fix".into());
        core.focus(10).unwrap();
        tell(&core, &mut other);
        assert_eq!(other.focus(), Some(10));
    }

    #[test]
    fn what_a_window_is_opened_for_leaves_the_front_of_the_others_and_does_not_come_back_with_its_close() {
        let (mut core, orbit) = (core(), project("orbit"));
        let mut bar = window(&core, MAIN, &[]);
        let before = rows(&mut bar);
        assert!(bar.tell_windows(vec![orbit.clone()]) && !bar.tell_windows(vec![orbit.clone()]));
        assert_eq!(bar.selection(), Some(5));
        // The list is as it was, with another row lit.
        let plain = |rows: Vec<String>| rows.iter().map(|row| row.trim_end_matches('*').to_owned()).collect::<Vec<_>>();
        assert_eq!(plain(rows(&mut bar)), plain(before));
        assert!(bar.tell_windows(vec![]));
        assert_eq!(bar.selection(), Some(5));
        // It can be gone to again. Where it leaves before the Core told that
        // it looks there too, that changes nothing here, nor later.
        bar.look_at(3);
        assert_eq!(bar.selection(), Some(3));
        bar.tell_windows(vec![orbit.clone()]);
        core.focus(3).unwrap();
        tell(&core, &mut bar);
        assert_eq!(bar.selection(), Some(5));
        bar.tell_windows(vec![]);
        assert_eq!(bar.selection(), Some(5));
        // A page of it leaves the front as well.
        let (page, _) = bar.open_page(700, 3, Opening::Tab);
        bar.look_at(page);
        assert_eq!(bar.selection(), Some(page));
        bar.tell_windows(vec![orbit]);
        assert_eq!((bar.selection(), bar.focus()), (Some(5), Some(5)));
    }

    /// A Core of before 0.29 tells no Terminal's workspace with it: the
    /// listing does, a moment later.
    #[test]
    fn a_new_terminal_waits_for_its_workspace_before_it_comes_in_front_of_a_window() {
        let orbit = project("orbit");
        let open = std::slice::from_ref(&orbit);
        let mut core = core();
        core.workspaces.clear();
        let mut bars = [window(&core, MAIN, open), window(&core, orbit.clone(), open)];
        core.add(9);
        core.focus(9).unwrap();
        for (bar, front) in bars.iter_mut().zip([5, 1]) {
            tell(&core, bar);
            assert_eq!((bar.window_with(9), bar.focus()), (None, Some(front)));
        }
        // The one that asked for it knows where it goes.
        let waiting = bars[1].projects.asking("id-fix".into(), vec![1, 2, 3]);
        assert_eq!(bars[1].window_with(9), Some(&orbit));
        drop(waiting);
        for (bar, front) in bars.iter_mut().zip([5, 9]) {
            bar.projects.workspaces[1].terminals.push(9);
            bar.projects.index();
            assert!(bar.look_again() && bar.take().is_some());
            assert_eq!((bar.window_with(9), bar.focus()), (Some(&orbit), Some(front)));
            assert!(!bar.look_again() && bar.take().is_none());
        }
    }

    #[test]
    fn a_window_of_its_own_shows_its_rows_whatever_the_main_list_leaves_out() {
        let (core, orbit, fix) = (core(), project("orbit"), own("id-fix"));
        let see = |holds: &Holds| {
            let mut bar = window(&core, holds.clone(), &[orbit.clone(), fix.clone()]);
            bar.projects.archived_roots.insert("/code/orbit".into());
            let task = TaskLine { id: "nightly".into(), folder: "/code/orbit".into(), workspaces: vec!["id-fix".into()], makes: true, ..TaskLine::default() };
            bar.tell_tasks(vec![task]);
            rows(&mut bar)
        };
        // Archived, its project is not in the main window's list.
        assert_eq!(see(&MAIN), ["workspace atlas*", "workspace port", "project No_Project", "temp api", "temp notes"]);
        // A task's row stands for the workspaces its runs made, but in the
        // window of one of them.
        assert_eq!(see(&orbit), ["workspace orbit*", "workspace skip", "task nightly"]);
        assert_eq!(see(&fix), ["project orbit", "workspace fix*"]);
    }
}

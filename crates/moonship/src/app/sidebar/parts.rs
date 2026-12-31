//! What a window's list knows by itself of a workspace, as that goes to
//! another window: its pages, where its Terminals were read last, what is
//! zoomed, what was closed a moment ago. What its computer tells of it, each
//! window hears on its own.
use super::*;
use crate::app::browser_pane;
use crate::app::windows::InFront;
use crate::app::projects::{Out, Workspace};

/// What goes to another window, as the list of the one it leaves has it.
#[derive(Debug, Clone, Default)]
pub struct Goes {
    /// All there is, also what belongs to nothing that is listed: its window
    /// closes.
    all: bool,
    /// By their ids, and by those of their repositories, also of the ones
    /// that were taken out of them and are not back: what is open of these
    /// waits for them where their workspace is.
    workspaces: HashSet<String>,
    /// The projects that go whole, by their folders: what is written for a
    /// new workspace of one is of the project.
    projects: HashSet<String>,
    /// Terminals, Helpers, and pages by their row keys.
    ids: HashSet<u32>,
    /// The folder of each workspace of the computer and those of its
    /// repositories, whether it has that to itself, and whether it goes.
    folders: Vec<(String, bool, bool)>,
}

impl Goes {
    /// The same, and with it all else its window has.
    pub fn with_all(self) -> Goes {
        Goes { all: true, ..self }
    }

    /// Whether all goes that its window has.
    pub fn all(&self) -> bool {
        self.all
    }

    pub fn workspace(&self, id: &str) -> bool {
        self.all || self.workspaces.contains(id)
    }

    pub fn project(&self, root: &str) -> bool {
        self.all || self.projects.contains(root)
    }

    /// A Terminal, a Helper or a page.
    pub fn has(&self, id: u32) -> bool {
        self.all || self.ids.contains(&id)
    }

    /// The same, where all goes too: whether it is among what the window
    /// left has. In the one it comes to there can be more.
    pub fn lists(&self, id: u32) -> bool {
        self.ids.contains(&id)
    }

    /// Where files are read: in a workspace itself, or through a Terminal,
    /// and once that closed in the workspace its folder is in.
    pub fn stands(&self, at: &Stand) -> bool {
        match &at.workspace {
            Some(workspace) => self.workspace(workspace),
            None => self.has(at.terminal) || self.folder(&at.folder),
        }
    }

    /// A folder, by the workspace it is in: the innermost, and of those that
    /// share it the one it belongs to.
    pub fn folder(&self, folder: &str) -> bool {
        let holds = |of: &&(String, bool, bool)| !of.0.is_empty() && std::path::Path::new(folder).starts_with(&of.0);
        self.all || self.folders.iter().rev().filter(holds).max_by_key(|(of, own, _)| (of.len(), *own)).is_some_and(|(.., goes)| *goes)
    }
}

/// What the list itself has of what goes.
#[derive(Default)]
pub struct Part {
    pages: browser_pane::Part,
    /// Where its Terminals were read that are not shown.
    reading: HashMap<u32, u64>,
    left_on: HashMap<String, u32>,
    /// The repositories taken out of what goes, which are not back.
    out: Vec<Out>,
    /// Those closed a moment ago.
    closing: Vec<u32>,
    /// Those keys went to, the last one last.
    used: Vec<u32>,
    front: Option<Front>,
}

/// Where a Terminal stands, which outlives its number: its workspace, its
/// tab among those there, and its Pane in that.
pub type TabPlace = (String, usize, usize);

/// What keys went to of it, where that was in front, and the Pane zoomed.
#[derive(Debug, Clone)]
pub struct Front {
    pub key: u32,
    zoomed: Option<(u32, Vec<u32>)>,
}

impl Part {
    /// Its pages, by the browser's numbers.
    pub fn pages(&self) -> Vec<u32> {
        self.pages.numbers()
    }

    /// One of them closed.
    pub fn page_gone(&mut self, number: u32) {
        self.pages.gone(number);
    }

    /// Whether there is nothing in it.
    pub fn is_empty(&self) -> bool {
        self.pages.numbers().is_empty() && self.out.is_empty()
    }

    /// What is left of it once its Terminals are gone and their numbers are
    /// others': the pages, and which repositories are out.
    pub fn without_terminals(self) -> Part {
        Part { pages: self.pages, out: self.out, ..Part::default() }
    }
}

impl Bar {
    /// What this window holds.
    pub fn window_holds(&self) -> &Holds {
        &self.holds
    }

    /// What of all there is here goes to a window that holds this. What
    /// another one has already does not.
    pub fn goes_to(&mut self, holds: &Holds) -> Goes {
        let mut windows = self.windows.clone();
        if !windows.windows.contains(holds) {
            windows.windows.push(holds.clone());
        }
        let before = std::mem::replace(&mut self.windows, windows);
        let goes = |workspace: &str| *self.window_of(workspace) == *holds;
        let its = |ws: &Workspace| std::iter::once(ws.id.clone()).chain(ws.repositories.iter().map(|of| of.id.clone())).collect::<Vec<_>>();
        let mut workspaces: HashSet<String> = self.projects.workspaces.iter().filter(|ws| goes(&ws.id)).flat_map(its).collect();
        workspaces.extend(self.projects.out_of(goes).into_iter().map(|out| out.id));
        // One of its repositories can be a project of its own.
        let folders = self.projects.workspaces.iter().flat_map(|ws| ws.folders().map(|folder| (folder.to_owned(), ws.own && folder == ws.folder, workspaces.contains(&ws.id))));
        let folders = folders.collect();
        // Of the Terminals also those closed here a moment ago.
        let (mut ids, told) = (Vec::new(), lock(&self.told).sidebar.clone());
        told.rows.iter().for_each(|row| row.terminals(&mut ids));
        let workspace = |id: u32| {
            let root = told.helpers.root(id);
            self.projects.workspace(root).map(|ws| ws.id.as_str()).or_else(|| self.projects.coming(root))
        };
        let mut ids: HashSet<u32> = told.helpers.in_order(ids).into_iter().filter(|&id| workspace(id).is_some_and(goes)).collect();
        let pages: Vec<u32> = self.browsers.all().filter(|(_, of, opener)| of.map_or_else(|| ids.contains(opener), goes)).map(|(key, ..)| key).collect();
        ids.extend(pages);
        let projects = match holds {
            Holds::Project(root) => HashSet::from([root.clone()]),
            Holds::Everything | Holds::Workspace(_) => HashSet::new(),
        };
        self.windows = before;
        Goes { all: false, workspaces, projects, ids, folders }
    }

    /// Takes out what the list itself has of what goes.
    pub fn part(&mut self, goes: &Goes) -> Part {
        let front = self.selection().filter(|&key| goes.has(key));
        front.into_iter().for_each(|key| self.leave(key));
        let front = front.map(|key| Front { key, zoomed: self.zoomed.clone() });
        let used = self.projects.in_turn(goes.ids.iter().copied());
        let closing: Vec<u32> = self.closing.ids().filter(|&id| goes.has(id)).collect();
        self.show_again(&closing);
        // Its browser stands there as it stood here.
        let strips: Vec<String> = self.projects.workspaces.iter().filter(|ws| goes.workspace(&ws.id)).map(|ws| self.strip_key_of(&ws.id)).collect();
        Part {
            pages: self.browsers.part(goes, &strips),
            reading: self.reading.extract_if(|&id, _| goes.has(id)).collect(),
            left_on: self.left_on.extract_if(|workspace, _| goes.workspace(workspace)).collect(),
            out: self.projects.out_of(|row| goes.workspace(row)),
            closing,
            used,
            front,
        }
    }

    /// Puts it in: which of the row keys of its pages are others here, and
    /// what was in front of it.
    pub fn join(&mut self, part: Part) -> (Vec<(u32, u32)>, Option<Front>) {
        let Part { pages, reading, left_on, out, closing, used, front } = part;
        let sidebar = &self.sidebar;
        let turned = self.browsers.join(pages, |id| sidebar.contains(id));
        let now = |key: u32| turned.iter().find(|(was, _)| *was == key).map_or(key, |(_, now)| *now);
        self.reading.extend(reading);
        self.left_on.extend(left_on);
        self.projects.were_taken_out(out);
        self.conceal(&closing);
        used.into_iter().for_each(|id| self.projects.remember(id));
        let zoomed = |(id, members): (u32, Vec<u32>)| (now(id), members.into_iter().map(now).collect());
        let front = front.map(|front| Front { key: now(front.key), zoomed: front.zoomed.map(zoomed) });
        self.lay_out(self.size, self.scale);
        (turned, front)
    }

    /// Where the Terminal in front stands: its workspace, its tab among
    /// those there, and its Pane in that. While another Keeper has yet to
    /// tell what is there, where the one stood that is to be in front.
    pub fn front_place(&self) -> Option<TabPlace> {
        if self.front_at.is_some() {
            return self.front_at.clone();
        }
        let front = self.sidebar.helpers.root(self.focus()?);
        let workspace = self.workspace_id(front)?.to_owned();
        let tabs = self.tabs_of(&workspace);
        let tab = tabs.iter().position(|ids| ids.contains(&front))?;
        let pane = tabs[tab].iter().position(|&id| id == front)?;
        Some((workspace, tab, pane))
    }

    /// The Terminal a window had in front as this says, where that is in
    /// this one: by its number while the Keeper it has that from runs, else
    /// by where it stood.
    pub fn had_in_front(&self, had: &InFront, keeper: &str) -> Option<u32> {
        let id = if had.keeper == keeper { Some(had.terminal) } else { had.place.as_ref().and_then(|place| self.terminal_at(place)) };
        id.filter(|&id| self.has_terminal(id) && self.window_with(id) == Some(&self.holds))
    }

    /// What stands there is in front, as after another Keeper brought the
    /// tabs back, with other numbers: at once, or as soon as that told them.
    /// Nobody pressed anything, so the Core is not asked to look at it.
    pub fn bring_front(&mut self, place: TabPlace) {
        self.front_at = Some(place);
        self.find_front();
        self.lay_out(self.size, self.scale);
    }

    /// The same, once there is what to go by.
    pub(super) fn find_front(&mut self) {
        let Some(place @ (workspace, tab, pane)) = &self.front_at else { return };
        let there = self.tabs_of(workspace).get(*tab).is_some_and(|ids| ids.len() > *pane);
        // Until a listing is in that was asked for since the tabs were told,
        // more of them can be of that workspace.
        if !there && (self.sidebar.rows.is_empty() || self.projects.busy()) {
            return;
        }
        if let Some(id) = self.terminal_at(place) {
            // What the Core has in front by itself is no news any more.
            (self.focus, self.told_focus) = (Some(id), self.sidebar.focus);
        }
        self.front_at = None;
    }

    /// What stands there, else the first of its tab, or of its workspace.
    fn terminal_at(&self, (workspace, tab, pane): &TabPlace) -> Option<u32> {
        let tabs = self.tabs_of(workspace);
        let ids = tabs.get(*tab).or(tabs.first())?;
        ids.get(*pane).or(ids.first()).copied()
    }

    /// The tabs of a workspace, in their order, by the Terminals of each.
    fn tabs_of(&self, workspace: &str) -> Vec<Vec<u32>> {
        let ids = self.sidebar.rows.iter().map(|row| {
            let mut ids = Vec::new();
            row.terminals(&mut ids);
            ids
        });
        ids.filter(|ids| ids.first().is_some_and(|&id| self.workspace_id(id) == Some(workspace))).collect()
    }

    /// Zooms the Pane again that was, once it is in front here.
    pub fn stand_as(&mut self, front: Front) {
        self.zoomed = front.zoomed;
        self.lay_out(self.size, self.scale);
    }
}

//! What is closed here while its close can still be taken back. Its
//! Terminals go on, and their Core tells of them as before: the window shows
//! everything as it will be without them, and as it was once they come back.
use super::*;
use crate::app::projects::Workspace;

/// The Terminals closed here that the Core still tells of.
#[derive(Default)]
pub(super) struct Closing {
    /// In the order they close: Helpers before the one that opened them.
    ids: Vec<u32>,
    /// Those of them that close with the one that opened them.
    along: HashSet<u32>,
    /// What the Core last told of each.
    facts: HashMap<u32, Facts>,
}

impl Closing {
    /// Goes by what the Core tells: what is gone there is no more, and a
    /// Helper that got a tab of its own meanwhile stays open, since the Core
    /// closes those alone that are under what was closed. So it is shown
    /// again, as is one whose opener ended by itself.
    pub fn follow(&mut self, told: &Sidebar) {
        let closes = |id: &u32| {
            let mut openers = std::iter::successors(told.helpers.parent(*id), |&opener| told.helpers.parent(opener));
            !self.along.contains(id) || openers.any(|opener| self.ids.contains(&opener) && !self.along.contains(&opener))
        };
        self.ids = self.ids.iter().copied().filter(|&id| told.contains(id) && closes(&id)).collect();
        self.along.retain(|id| self.ids.contains(id));
        self.facts.retain(|id, _| self.ids.contains(id));
    }

    pub fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.ids.iter().copied()
    }

    /// What the Core told without them. What comes in front of one that is
    /// in front here is told by what is in front here: the Core may not have
    /// heard of that yet.
    pub fn leave_out<'a>(&self, told: &'a Sidebar, front: Option<u32>) -> Cow<'a, Sidebar> {
        if self.ids.is_empty() {
            return Cow::Borrowed(told);
        }
        let focus = front.filter(|id| self.ids.contains(id)).or(told.focus);
        Cow::Owned(Sidebar { focus, ..told.clone() }.without(&self.ids))
    }

    /// How many of them are among what was told.
    pub fn told(&self, facts: &HashMap<u32, Facts>) -> usize {
        self.ids.iter().filter(|id| facts.contains_key(id)).count()
    }

    pub fn take_out(&mut self, facts: &mut HashMap<u32, Facts>) {
        for id in &self.ids {
            if let Some(told) = facts.remove(id) {
                self.facts.insert(*id, told);
            }
        }
    }

    /// How many times the agent of each has come to need the user.
    pub fn marks(&self) -> impl Iterator<Item = (u32, u64)> + '_ {
        self.facts.values().map(|facts| (facts.id, facts.marks))
    }
}

/// How what is closed stood, for it to come back as it was.
pub struct Stood {
    /// What was in front, if it closed or stood beside a Terminal that did.
    pub front: Option<u32>,
    /// The Pane zoomed among them, and its Split.
    zoomed: Option<(u32, Vec<u32>)>,
    /// The pages that stood beside its Terminals.
    beside: Vec<Was>,
}

impl Stood {
    /// Some pages have other row keys now: which had which.
    pub fn turn(&mut self, turned: &[(u32, u32)]) {
        let now = |key: &mut u32| *key = turned.iter().find(|(was, _)| was == key).map_or(*key, |(_, now)| *now);
        self.front.iter_mut().for_each(now);
        self.zoomed.iter_mut().for_each(|(id, members)| members.iter_mut().chain([id]).for_each(now));
    }
}

impl Bar {
    /// Whether Terminal `id` is closed here and can still come back, or its
    /// Core has not told yet that it is gone.
    pub fn closes(&self, id: u32) -> bool {
        self.closing.ids.contains(&id)
    }

    /// The Terminals its Core lists in a workspace, but for those closed
    /// here.
    pub fn open_in<'a>(&'a self, ws: &'a Workspace) -> impl Iterator<Item = u32> + 'a {
        ws.terminals.iter().copied().filter(|&id| !self.closes(id))
    }

    /// What Terminals that close together are called: each by its name, and
    /// a temp project that goes with more than one tab by the project's.
    pub fn closing_name(&self, ids: &[u32]) -> String {
        let project = ids.first().and_then(|&id| self.workspace_of(id)).filter(|ws| ws.temp && self.tabs_in(&ws.id) > 1);
        match project {
            Some(ws) if self.open_in(ws).all(|id| ids.contains(&id)) => ws.name.clone(),
            _ => ids.iter().map(|&id| self.name(id)).collect::<Vec<_>>().join(" · "),
        }
    }

    /// The project whose drafts take what was written in Terminal `id` and
    /// not sent, by its folder, once all of `closing` close. A temp project
    /// goes with its last tab: then it is the saved one its folder is in,
    /// if any.
    pub fn drafts_go_to(&self, id: u32, closing: &[u32]) -> Option<String> {
        let ws = self.workspace_of(id)?;
        let stays = !ws.temp || self.open_in(ws).any(|other| !closing.contains(&other));
        let ws = if stays { ws } else { self.projects.workspaces.iter().find(|saved| ws.keep_in.as_ref() == Some(&saved.id))? };
        Some(ws.root.clone())
    }

    /// How Terminals or a page stand that are about to close.
    pub fn stood(&self, closing: &[u32]) -> Stood {
        let front = self.selection().filter(|key| closing.contains(key) || self.browsers.host(*key).is_some_and(|host| closing.contains(&host)));
        let zoomed = self.zoomed.clone().filter(|(id, _)| closing.contains(id));
        let beside = closing.iter().filter_map(|&id| self.browsers.stands(self.browsers.beside(id)?)).collect();
        Stood { front, zoomed, beside }
    }

    /// Takes Terminals out of everything shown, in the order they close, as
    /// the next [`Bar::take`] has it.
    pub fn conceal(&mut self, ids: &[u32]) {
        for &id in ids {
            if !self.closes(id) {
                self.closing.ids.push(id);
            }
        }
        let along = ids.iter().filter(|id| self.sidebar.helpers.parent(**id).is_some_and(|opener| ids.contains(&opener)));
        self.closing.along.extend(along);
        lock(&self.told).changed = true;
    }

    /// The place a row goes to for its Core, counted from 1, whose list has
    /// what is closed here still: `at` counts the rows shown. The row of
    /// `id` itself is in neither, the `whole` of it or the Pane alone.
    pub(super) fn place_there(&self, id: u32, whole: bool, at: u32) -> u32 {
        if self.closing.ids.is_empty() {
            return at;
        }
        let told = lock(&self.told);
        let others = told.sidebar.rows.iter().filter(|row| **row != Node::Terminal(id) && !(whole && row.contains(id)));
        let (mut shown, mut there) = (1, 1);
        for row in others {
            if shown == at {
                break;
            }
            there += 1;
            let mut members = Vec::new();
            row.terminals(&mut members);
            shown += u32::from(members.iter().any(|&id| !self.closes(id)));
        }
        there
    }

    /// Puts the tab Terminal `id` is in right after that of another one, or
    /// right before it, as it is shown here from now on; and tells the place
    /// its Core is to give it, counted from 1. None where one of the two is
    /// gone.
    pub fn stand_beside(&mut self, id: u32, other: u32, after: bool) -> Option<u32> {
        let place = |rows: &[Node]| Some(rows.iter().filter(|row| !row.contains(id)).position(|row| row.contains(other))? + usize::from(after));
        let from = self.sidebar.rows.iter().position(|row| row.contains(id))?;
        let (here, there) = (place(&self.sidebar.rows)?, place(&lock(&self.told).sidebar.rows)?);
        let row = self.sidebar.rows.remove(from);
        self.sidebar.rows.insert(here, row);
        self.lay_out(self.size, self.scale);
        u32::try_from(there + 1).ok()
    }

    /// Shows Terminals again that were closed here, where their Core has
    /// them: as the next [`Bar::take`] has it.
    pub fn show_again(&mut self, ids: &[u32]) {
        self.closing.ids.retain(|id| !ids.contains(id));
        self.closing.along.retain(|id| !ids.contains(id));
        self.closing.facts.retain(|id, _| !ids.contains(id));
        lock(&self.told).changed = true;
    }

    /// Puts beside the Terminals that came back the pages that stood there,
    /// unless they were moved since.
    pub fn stand_again(&mut self, stood: &Stood) {
        for was in &stood.beside {
            let Dock::Beside(terminal) = was.dock else { continue };
            let left = self.browsers.key(was.number).and_then(|key| self.browsers.dock_of(key)) == Some(Dock::Tab(Place::Last));
            if left && self.sidebar.contains(terminal) && self.browsers.beside(terminal).is_none() {
                self.browsers.dock(was.number, was.dock);
                self.browsers.share_as(was.number, was);
            }
        }
        self.lay_out(self.size, self.scale);
    }

    /// Shows a page again that was closed here, where it was: its row key.
    pub fn page_again(&mut self, number: u32) -> Option<u32> {
        let sidebar = &self.sidebar;
        let key = self.browsers.show_again(number, |id| sidebar.contains(id))?;
        self.lay_out(self.size, self.scale);
        Some(key)
    }

    /// Zooms the Pane in front again, as it was: whether it did.
    pub fn zoom_again(&mut self, stood: Stood) -> bool {
        let Some((id, members)) = stood.zoomed else { return false };
        if self.selection() != Some(id) || self.split_of(id) != members {
            return false;
        }
        self.zoomed = Some((id, members));
        self.lay_out(self.size, self.scale);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::window;
    use super::*;

    /// Terminals 1 and 2 side by side, 3 with its Helper 4, and 5, as their
    /// Core told it; 1 in front.
    fn told() -> Bar {
        let mut bar = window(&[1, 2, 3, 4, 5], (1800, 900));
        let mut layout = crate::layout::Layout::default();
        [1, 2, 3, 5].into_iter().for_each(|id| layout.add(id));
        layout.join(2, 1, Side::Right).unwrap();
        layout.add_helper(4, 3);
        layout.focus(1).unwrap();
        lock(&bar.told).sidebar = Sidebar { chats: vec![(3, "a chat".into())], ..layout.sidebar() };
        take(&mut bar);
        bar
    }

    fn take(bar: &mut Bar) {
        lock(&bar.told).changed = true;
        assert!(bar.take().is_some());
    }

    /// While it can come back, what closed here is in nothing the window
    /// shows, whatever its Core tells of it meanwhile; the one that comes in
    /// front is worked out here, as the Core does it. Shown again it is where
    /// its Core has it.
    #[test]
    fn what_closes_here_is_gone_from_all_shown_until_it_comes_back_or_its_core_forgets_it() {
        let mut bar = told();
        let before = bar.sidebar.clone();
        assert_eq!((bar.focus(), bar.ids()), (Some(1), vec![1, 2, 3, 4, 5]));
        bar.conceal(&[1]);
        take(&mut bar);
        assert_eq!((bar.focus(), bar.ids(), bar.closes(1)), (Some(2), vec![2, 3, 4, 5], true));
        // Its Core still has it in front, and tells so again.
        take(&mut bar);
        assert_eq!((bar.focus(), bar.sidebar.rows[0].clone()), (Some(2), Node::Terminal(2)));
        // A tab with its Helper, on top of it: nothing says there is a chat.
        bar.conceal(&[4, 3]);
        take(&mut bar);
        assert_eq!((bar.ids(), bar.chat_of(3)), (vec![2, 5], None));
        bar.show_again(&[4, 3]);
        take(&mut bar);
        assert_eq!((bar.ids(), bar.chat_of(3), bar.sidebar.helpers.parent(4)), (vec![2, 3, 4, 5], Some("a chat"), Some(3)));
        bar.show_again(&[1]);
        take(&mut bar);
        assert_eq!(bar.sidebar, before);
        // Closed for good, it is one its Core does not know.
        bar.conceal(&[5]);
        take(&mut bar);
        lock(&bar.told).sidebar = before.without(&[5]);
        take(&mut bar);
        assert!(!bar.closes(5) && !bar.sidebar.contains(5));
    }

    /// Its Core closes the Helpers alone that are under what was closed, so
    /// one that got a tab of its own meanwhile is shown again, with those it
    /// opened, and so is one whose opener ended by itself.
    #[test]
    fn a_helper_that_got_a_tab_of_its_own_meanwhile_is_open_here_too() {
        let mut bar = window(&[1, 2, 3, 4, 5], (1800, 900));
        let mut layout = crate::layout::Layout::default();
        [1, 2].into_iter().for_each(|id| layout.add(id));
        [(3, 2), (4, 3), (5, 2)].into_iter().for_each(|(id, opener)| layout.add_helper(id, opener));
        let tells = |bar: &mut Bar, layout: &crate::layout::Layout| {
            lock(&bar.told).sidebar = layout.sidebar();
            take(bar);
            bar.ids()
        };
        assert_eq!(tells(&mut bar, &layout), [1, 2, 3, 4, 5]);
        bar.conceal(&[5, 4, 3, 2]);
        assert_eq!(tells(&mut bar, &layout), [1]);
        layout.tab(3, None).unwrap();
        assert_eq!(tells(&mut bar, &layout), [1, 3, 4]);
        assert!(bar.closes(2) && bar.closes(5) && !bar.closes(3));
        layout.remove(2);
        assert_eq!(tells(&mut bar, &layout), [1, 5, 3, 4]);
        // One closed by itself stays away from its opener all the same.
        bar.conceal(&[4]);
        assert_eq!(tells(&mut bar, &layout), [1, 5, 3]);
        layout.tab(4, None).unwrap();
        assert_eq!(tells(&mut bar, &layout), [1, 5, 3]);
    }

    /// What came in front as a tab closed is asked of the Core, which may
    /// tell so only once that tab is back: then it moves nothing.
    #[test]
    fn what_the_core_tells_late_of_a_close_taken_back_leaves_the_front_as_it_is() {
        let mut bar = told();
        bar.conceal(&[1]);
        take(&mut bar);
        assert_eq!(bar.focus(), Some(2));
        bar.wants_focus(2);
        bar.show_again(&[1]);
        take(&mut bar);
        bar.look_at(1);
        for told_back in [2, 1] {
            lock(&bar.told).sidebar.focus = Some(told_back);
            take(&mut bar);
            assert_eq!(bar.focus(), Some(1), "{told_back}");
        }
    }

    /// A tab moved while another is closed and can come back stands for its
    /// Core where it was let go of here: between the same tabs.
    #[test]
    fn a_tab_moved_past_one_that_can_come_back_stands_between_the_same_for_its_core() {
        let mut bar = told();
        assert_eq!(bar.place_there(1, true, 2), 2);
        bar.conceal(&[4, 3]);
        take(&mut bar);
        // Shown are the Split of 1 and 2, and then 5.
        assert_eq!((bar.place_there(1, true, 1), bar.place_there(1, true, 2)), (1, 3));
        assert_eq!((bar.place_there(5, true, 1), bar.place_there(5, true, 2)), (1, 2));
        // 2 out of its Split: before 5, and after it.
        assert_eq!((bar.place_there(2, false, 2), bar.place_there(2, false, 3)), (2, 4));
    }

    /// What was written in a chat goes into the drafts of a project that is
    /// there afterwards: a temp project goes with its last tab.
    #[test]
    fn the_drafts_of_a_closed_chat_go_to_a_project_that_stays() {
        let mut bar = told();
        let row = |id: &str, name: &str, terminals: Vec<u32>, temp: bool, keep_in: Option<&str>| {
            let (id, root, name, keep_in) = (id.to_owned(), format!("/work/{name}"), name.to_owned(), keep_in.map(str::to_owned));
            Workspace { id, root, project: name.clone(), name, terminals, temp, keep_in, ..bar.projects.workspaces[0].clone() }
        };
        // The folder of Scratch is in orbit.
        bar.projects.workspaces = vec![row("a", "orbit", vec![1, 2], false, None), row("b", "Scratch", vec![3, 4], true, Some("a")), row("c", "Loose", vec![5], true, None)];
        bar.projects.index();
        let goes = |id: u32, closing: &[u32]| bar.drafts_go_to(id, closing);
        assert_eq!(goes(1, &[1]).as_deref(), Some("/work/orbit"));
        assert_eq!(goes(3, &[3]).as_deref(), Some("/work/Scratch"));
        assert_eq!(goes(3, &[4, 3]).as_deref(), Some("/work/orbit"));
        assert_eq!(goes(5, &[5]), None);
    }
}

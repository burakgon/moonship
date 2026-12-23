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
    /// What the Core last told of each.
    facts: HashMap<u32, Facts>,
}

impl Closing {
    pub fn retain(&mut self, there: impl Fn(u32) -> bool) {
        self.ids.retain(|&id| there(id));
        self.facts.retain(|id, _| self.ids.contains(id));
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
        lock(&self.told).changed = true;
    }

    /// Shows Terminals again that were closed here, where their Core has
    /// them: as the next [`Bar::take`] has it.
    pub fn show_again(&mut self, ids: &[u32]) {
        self.closing.ids.retain(|id| !ids.contains(id));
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

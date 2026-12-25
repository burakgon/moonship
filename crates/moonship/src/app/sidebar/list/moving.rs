//! What a person moves in the list, and where to: a project among the
//! projects and groups of its computer, a group among what stands there by
//! itself, a workspace among those of its project, and an agent among those
//! of its folder. What is moved past is what the list shows: while it shows
//! less than all, nothing moves, as what lies between is not seen.
use super::*;
use std::borrow::Cow;

/// What is moved, by what its computer knows it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Thing {
    /// By its folder.
    Project(String),
    /// By their ids.
    Group(String),
    Workspace(String),
    /// By its Terminal: its tab goes along, with all that is in it.
    Agent(u32),
}

impl Thing {
    pub fn word(&self) -> Cow<'_, str> {
        match self {
            Thing::Project(word) | Thing::Group(word) | Thing::Workspace(word) => word.into(),
            Thing::Agent(id) => id.to_string().into(),
        }
    }
}

/// Why a project stands on top of its computer's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Top {
    /// It is pinned.
    Pinned,
    /// A Terminal in it is: it stands by the order of those.
    Terminal,
}

impl Entry {
    /// Whether it is a row a person moves: one of its project's, where it
    /// was added, and not on its way, put away or lifted by a pin.
    pub(super) fn moves(&self) -> bool {
        !self.own && !self.temp && !self.pinned && self.start.is_none() && self.put.is_none()
    }
}

impl Group {
    /// The group a project is in, by its place among them, also where it
    /// stands on top of the list.
    pub(super) fn band_of(&self, root: &str) -> Option<usize> {
        self.bands.iter().position(|band| band.projects.iter().any(|project| project == root))
    }

    /// The project whose heading is that of a row, where its computer has
    /// it: not one that is only on its way.
    pub(super) fn project(&self, first: usize) -> Option<&Entry> {
        self.block(first).iter().any(|entry| entry.start.is_none() && !entry.temp).then(|| &self.rows[first])
    }
}

impl Bar {
    /// Whether the list shows all there is of a computer, so that what
    /// stands beside another there is what it is moved past.
    pub fn shows_all(&self) -> bool {
        self.list.seeing.filter == tidy::Filter::All
    }

    pub(super) fn in_folded_band(&self, group: &Group, entry: &Entry) -> bool {
        entry.grouped.is_some_and(|band| self.list.away(&group.name, &group.bands[band].id))
    }

    /// What stands in one row with a thing, from the top down and with the
    /// thing itself: what it can be moved past.
    fn mates(&self, at: usize, thing: &Thing) -> Vec<String> {
        let Some(group) = self.list.groups.get(at).filter(|_| self.shows_all()) else { return Vec::new() };
        let places = self.list.places.iter().map(|place| place.kind);
        let headings = |stands: &dyn Fn(&Entry) -> bool, bands: bool| -> Vec<String> {
            let word = |kind| match kind {
                Kind::Band(of, band) if of == at && bands => Some(group.bands.get(band)?.id.clone()),
                Kind::Project(of, row) if of == at => group.project(row).filter(|entry| stands(entry)).map(|entry| entry.root.clone()),
                _ => None,
            };
            places.clone().filter_map(word).collect()
        };
        let alone = |entry: &Entry| entry.top.is_none() && entry.grouped.is_none();
        match thing {
            Thing::Group(_) => headings(&alone, true),
            Thing::Project(root) => {
                let Some(of) = group.rows.iter().find(|entry| !entry.temp && entry.root == *root) else { return Vec::new() };
                match (of.top, of.grouped) {
                    (Some(Top::Terminal), _) => Vec::new(),
                    (Some(Top::Pinned), _) => {
                        let band = group.band_of(root);
                        headings(&|entry| entry.top == Some(Top::Pinned) && group.band_of(&entry.root) == band, false)
                    }
                    (None, None) => headings(&alone, true),
                    (None, Some(_)) if self.in_folded_band(group, of) => Vec::new(),
                    (None, band) => headings(&|entry| entry.grouped == band, false),
                }
            }
            Thing::Workspace(id) => {
                let Some(of) = group.rows.iter().find(|entry| entry.workspace == *id && entry.moves()) else { return Vec::new() };
                if self.in_folded_band(group, of) {
                    return Vec::new();
                }
                let row = |kind| match kind {
                    Kind::Entry(of, row) if of == at => group.rows.get(row),
                    _ => None,
                };
                places.filter_map(row).filter(|entry| entry.root == of.root && entry.moves()).map(|entry| entry.workspace.clone()).collect()
            }
            // It is moved with the pointer: no menu and no key goes by its
            // tab one at a time.
            Thing::Agent(_) => Vec::new(),
        }
    }

    /// What a thing would be moved past, one step up and one down: none
    /// where it cannot go that way.
    pub fn steps(&self, computer: &str, thing: &Thing) -> [Option<String>; 2] {
        let Some(at) = self.list.groups.iter().position(|group| group.name == computer) else { return [None, None] };
        let mates = self.mates(at, thing);
        let Some(place) = mates.iter().position(|one| *one == thing.word()) else { return [None, None] };
        [place.checked_sub(1).and_then(|above| mates.get(above)).cloned(), mates.get(place + 1).cloned()]
    }

    /// Whether a project stands on top of the list for a pin: over every
    /// group, so that it shows none it is put in.
    pub fn on_top(&self, computer: &str, root: &str) -> bool {
        let group = self.list.groups.iter().find(|group| group.name == computer);
        group.is_some_and(|group| group.rows.iter().any(|entry| !entry.temp && entry.root == root && entry.top.is_some()))
    }

    /// Where the row or the heading of a thing stands.
    pub(super) fn thing_rect(&self, computer: &str, thing: &Thing) -> Option<Rect> {
        self.thing_place(computer, thing).map(|at| self.list.places[at].rect)
    }

    /// And which of the list's places that is.
    pub(super) fn thing_place(&self, computer: &str, thing: &Thing) -> Option<usize> {
        let is = |place: &&Place| {
            let of = |at: usize| self.list.groups.get(at).filter(|group| group.name == computer);
            match (place.kind, thing) {
                (Kind::Band(at, band), Thing::Group(id)) => of(at).and_then(|group| group.bands.get(band)).is_some_and(|band| band.id == *id),
                (Kind::Project(at, row), Thing::Project(root)) => of(at).and_then(|group| group.rows.get(row)).is_some_and(|entry| entry.root == *root),
                (Kind::Entry(at, row), Thing::Workspace(id)) => of(at).and_then(|group| group.rows.get(row)).is_some_and(|entry| entry.workspace == *id),
                (Kind::Agent(at, row, one), Thing::Agent(id)) => {
                    of(at).and_then(|group| group.rows.get(row)?.agents.get(one)).is_some_and(|agent| agent.terminal == *id)
                }
                _ => false,
            }
        };
        self.list.places.iter().position(|place| is(&place))
    }

    /// Scrolls the list no further than it takes to see where a thing
    /// stands.
    pub fn show_thing(&mut self, computer: &str, thing: &Thing) {
        let Some(r) = self.thing_rect(computer, thing) else { return };
        let fade = self.fade();
        let over = self.list_top() + fade - r.y;
        let under = r.y + r.height + fade - self.list_bottom();
        let by = if over > 0 { -over } else { under.max(0) };
        if by != 0 {
            self.list.scroll = (self.list.scroll + f64::from(by)).clamp(0., self.list.most);
            self.lay_out_list();
        }
    }

    /// What the lit row of the list is of: the key moves that.
    pub fn thing_in_front(&self) -> Option<Thing> {
        let lit = |place: &&Place| self.in_front(place.kind);
        let row = |place: &&Place| matches!(place.kind, Kind::Project(..) | Kind::Entry(..) | Kind::Agent(..) | Kind::Helper(..));
        let places = || self.list.places.iter();
        let kind = places().filter(row).find(lit).or_else(|| places().filter(|place| matches!(place.kind, Kind::Band(..))).find(lit))?.kind;
        if let Kind::Band(at, band) = kind {
            return Some(Thing::Group(self.list.groups.get(at)?.bands.get(band)?.id.clone()));
        }
        let (_, entry) = self.list.entry(kind)?;
        match (entry.temp, entry.own || matches!(kind, Kind::Project(..))) {
            (true, _) => None,
            (_, true) => Some(Thing::Project(entry.root.clone())),
            _ => Some(Thing::Workspace(entry.workspace.clone())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::bands::tests::{grouped, see};
    use super::super::tests::agent;
    use super::*;
    use crate::app::sidebar::tidy::{Filter, Seeing};

    fn project(name: &str) -> Thing {
        Thing::Project(format!("/code/{name}"))
    }

    /// What stands right over and right under it, of what it moves among.
    fn between(bar: &Bar, thing: &Thing) -> [String; 2] {
        bar.steps("local", thing).map(|word| word.map_or("-".into(), |word| word.trim_start_matches("/code/").trim_start_matches("id-").to_owned()))
    }

    #[test]
    fn a_project_goes_past_a_whole_group_and_one_of_a_group_stays_among_its_own() {
        // Orbit, then Atlas and Lumen in Work, then Kite.
        let mut bar = grouped(&[("Work", &["atlas", "lumen"])]);
        assert_eq!(between(&bar, &project("orbit")), ["-", "Work"]);
        assert_eq!(between(&bar, &Thing::Group("id-Work".into())), ["orbit", "kite"]);
        assert_eq!(between(&bar, &project("kite")), ["Work", "-"]);
        assert_eq!(between(&bar, &project("atlas")), ["-", "lumen"]);
        assert_eq!(between(&bar, &project("lumen")), ["atlas", "-"]);
        assert_eq!(bar.steps("studio", &project("lumen")), [None, None]);
        // An archived project is not seen, and passed with the one before.
        bar.projects.archived_roots.insert("/code/orbit".into());
        see(&mut bar);
        assert_eq!(between(&bar, &Thing::Group("id-Work".into())), ["-", "kite"]);
        // Where less than all is shown, what lies between is not seen.
        for id in 1..=6 {
            agent(&mut bar, id, "working", "");
        }
        bar.see(Seeing { filter: Filter::Working, ..Seeing::default() });
        see(&mut bar);
        for thing in [project("lumen"), project("kite"), Thing::Group("id-Work".into())] {
            assert_eq!(bar.steps("local", &thing), [None, None], "{thing:?}");
        }
        bar.see(Seeing { hide_done: true, hide_empty: true, ..Seeing::default() });
        see(&mut bar);
        assert_eq!(between(&bar, &project("lumen")), ["atlas", "-"]);
        // Nor in a folded group, where one shows because it asks.
        agent(&mut bar, 3, "blocked", "Allow edit?");
        bar.fold_project("local", "id-Work");
        see(&mut bar);
        assert!(bar.thing_rect("local", &project("atlas")).is_some());
        assert_eq!(bar.steps("local", &project("atlas")), [None, None]);
    }

    #[test]
    fn what_a_pin_lifts_goes_past_what_is_pinned_like_it() {
        let mut bar = grouped(&[("Work", &["atlas", "lumen"])]);
        bar.projects.pinned_roots.extend(["/code/orbit".to_owned(), "/code/atlas".to_owned(), "/code/kite".to_owned()]);
        see(&mut bar);
        // One of a group does not leave it for a step past one of none.
        assert_eq!(between(&bar, &project("orbit")), ["-", "kite"]);
        assert_eq!(between(&bar, &project("atlas")), ["-", "-"]);
        assert_eq!(between(&bar, &project("lumen")), ["-", "-"]);
        assert!(bar.on_top("local", "/code/atlas") && !bar.on_top("local", "/code/lumen"));
        // By the order of the pinned Terminals it stands where it is.
        bar.sidebar.pinned = vec![6];
        see(&mut bar);
        assert_eq!(between(&bar, &project("kite")), ["-", "-"]);
        assert_eq!(between(&bar, &project("orbit")), ["-", "-"]);
    }

    #[test]
    fn a_workspace_goes_past_those_of_its_project_and_never_above_the_projects_own_folder() {
        let mut bar = super::super::tests::listing(&[
            ("orbit", "", "orbit", "main", &[1]),
            ("orbit", "/ws/a", "First", "ms/a", &[2]),
            ("orbit", "/ws/b", "Second", "ms/b", &[]),
            ("orbit", "/ws/c", "Third", "ms/c", &[4, 5]),
            ("orbit", "/ws/d", "Fourth", "ms/d", &[6]),
            ("atlas", "", "atlas", "main", &[]),
        ]);
        for id in [1, 2, 4, 5, 6] {
            agent(&mut bar, id, "idle", "");
        }
        see(&mut bar);
        let of = |name: &str| Thing::Workspace(format!("id-{name}"));
        assert_eq!(between(&bar, &of("First")), ["-", "Second"]);
        assert_eq!(between(&bar, &of("Third")), ["Second", "Fourth"]);
        assert_eq!(between(&bar, &of("orbit")), ["-", "-"]);
        // One without a tab is not shown, and passed with the one before.
        bar.see(Seeing { hide_empty: true, ..Seeing::default() });
        see(&mut bar);
        assert_eq!(between(&bar, &of("First")), ["-", "Third"]);
        bar.see(Seeing::default());
        // A pin lifts one over the others.
        bar.sidebar.pinned = vec![6];
        see(&mut bar);
        assert_eq!(between(&bar, &of("Fourth")), ["-", "-"]);
        assert_eq!(between(&bar, &of("Third")), ["Second", "-"]);
    }

    #[test]
    fn the_key_moves_what_the_lit_row_is_of() {
        let mut bar = grouped(&[("Work", &["orbit", "atlas"])]);
        let front = |bar: &mut Bar, id: u32| {
            bar.look_at(id);
            see(bar);
            bar.thing_in_front()
        };
        assert_eq!(front(&mut bar, 2), Some(Thing::Workspace("id-Flaky test".into())));
        assert_eq!(front(&mut bar, 1), Some(project("orbit")));
        bar.fold_project("local", "/code/orbit");
        assert_eq!(front(&mut bar, 2), Some(project("orbit")));
        // Folded away with its group, it is the group.
        bar.fold_project("local", "id-Work");
        assert_eq!(front(&mut bar, 2), Some(Thing::Group("id-Work".into())));
        assert_eq!(front(&mut bar, 6), Some(project("kite")));
    }
}

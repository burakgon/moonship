//! The groups a person puts a computer's projects in, as the list shows
//! them: a heading with the arrow that folds it, a dot of its colour and
//! its name, over its projects. Folded, the heading tells how many agents
//! are under it and what goes on there, and only the rows that need the
//! person stay in sight, each under its project.
use super::*;

/// How tall a group's heading is, in points, and where its name begins.
pub(super) const HEIGHT: f64 = 30.;
pub(super) const NAME: f64 = 44.;
/// How far from its start its arrow stands, and from its end the middle of
/// its sign: right over those of the rows under it.
const PAD: f64 = 9.;
const SIGN: f64 = 18.;

/// The colour of a group's dot.
pub(super) fn dot(hue: Option<usize>, theme: &Theme) -> Rgb {
    hue.map_or(theme.chrome.secondary, |hue| theme.dot(hue))
}

/// A group's heading, as its menu is made from it: its computer, its id and
/// what it is called.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Banded {
    pub computer: String,
    pub id: String,
    pub name: String,
}

impl Group {
    /// All that goes on under a group's heading, told as one. What stands
    /// on top of the list for a pin tells it there, and an archived project
    /// nowhere unless those are shown.
    pub(super) fn band_sum(&self, band: usize, archived: bool) -> Sum {
        let under = |entry: &Entry| entry.grouped == Some(band) && (archived || !entry.archived);
        self.sum_of(self.rows.iter().enumerate().filter(|(_, entry)| under(entry)).map(|(at, _)| at))
    }
}

impl Bar {
    /// Why a project stands on top of the list, where it or a Terminal in
    /// it is pinned.
    pub(super) fn top_of(&self, root: &str, lifted: bool) -> Option<moving::Top> {
        match lifted {
            true => Some(moving::Top::Terminal),
            false => self.projects.pinned(root).then_some(moving::Top::Pinned),
        }
    }

    /// The group each project stands under, by its folder. One on top of
    /// the list stands there by itself: it is back in its group once its
    /// pin is taken away.
    pub(super) fn bands_of(&self, tops: &HashMap<&str, moving::Top>) -> HashMap<&str, usize> {
        let groups = self.projects.groups.iter().enumerate();
        groups.flat_map(|(at, group)| group.projects.iter().map(move |root| (root.as_str(), at))).filter(|(root, _)| !tops.contains_key(root)).collect()
    }

    /// Whether a group of a computer is folded.
    fn band_away(&self, at: usize, band: usize) -> bool {
        self.list.groups.get(at).and_then(|group| Some(self.list.away(&group.name, &group.bands.get(band)?.id))).unwrap_or(false)
    }

    /// What a folded group tells in its heading; nothing of an open one,
    /// whose rows tell it.
    fn band_told(&self, at: usize, band: usize) -> Option<Sum> {
        let group = self.list.groups.get(at)?;
        self.band_away(at, band).then(|| group.band_sum(band, self.list.archived.contains(&group.name)))
    }

    /// The group whose heading, or the sign at its end, is at a point.
    pub fn band_at(&self, x: f64, y: f64) -> Option<Banded> {
        let (Kind::Band(at, band) | Kind::BandSign(at, band)) = self.place_at(x, y)?.kind else { return None };
        let group = self.list.groups.get(at)?;
        let band = group.bands.get(band)?;
        Some(Banded { computer: group.name.clone(), id: band.id.clone(), name: band.name.clone() })
    }

    /// The group whose name is at a point: a second click there writes it
    /// anew.
    pub fn band_name_at(&self, x: f64, y: f64) -> Option<Banded> {
        let r = self.place_at(x, y).filter(|place| matches!(place.kind, Kind::Band(..)))?.rect;
        let band = self.band_at(x, y)?;
        let words = Rect { x: r.x + self.px(NAME), width: self.wide(Style::Name, &band.name), ..r };
        words.contains(x, y).then_some(band)
    }

    pub fn band_folded(&self, computer: &str, id: &str) -> bool {
        self.list.away(computer, id)
    }

    /// Takes back the fold the last press on a heading changed, where that
    /// was this one's. Whether it was.
    pub fn fold_back(&mut self, computer: &str, id: &str) -> bool {
        let this = self.list.turned.take().is_some_and(|(of, what)| of == computer && what == id);
        if this {
            self.fold_project(computer, id);
            self.list.turned = None;
        }
        this
    }

    /// A group made here goes by an id of this window's until its computer
    /// answers, and by the computer's own from `now` on: folded, if it was.
    pub(super) fn folds_follow(&mut self, now: &[Group]) {
        let List { groups, away, turned, .. } = &mut self.list;
        let mut followed = false;
        for (was, now) in groups.iter().filter_map(|was| Some((was, now.iter().find(|now| now.name == was.name)?))) {
            for band in was.bands.iter().filter(|band| band.id.starts_with(projects::NAMING) && now.bands.iter().all(|one| one.id != band.id)) {
                let Some(one) = now.bands.iter().find(|one| one.projects.iter().any(|root| band.projects.contains(root))) else { continue };
                let [before, after] = [&band.id, &one.id].map(|id| (was.name.clone(), id.clone()));
                if turned.as_ref() == Some(&before) {
                    *turned = Some(after.clone());
                }
                followed |= away.remove(&before) && away.insert(after);
            }
        }
        if followed {
            self.keep_folded();
        }
    }

    /// Whether what is in front is under a folded group's heading.
    pub(super) fn band_holds_front(&self, at: usize, band: usize) -> bool {
        let Some(group) = self.list.groups.get(at).filter(|group| group.name == self.list.active) else { return false };
        self.band_away(at, band) && group.rows.iter().any(|entry| entry.grouped == Some(band) && self.shows(&entry.workspace))
    }

    /// The sign at the end of each folded group that leads to someone.
    pub(super) fn band_signs(&self, places: &[Place]) -> Vec<Place> {
        let square = self.px(26.);
        let sign = |place: &Place| {
            let Kind::Band(at, band) = place.kind else { return None };
            self.band_told(at, band)?.wants?;
            let r = place.rect;
            let rect = Rect { x: r.x + r.width - self.px(SIGN) - square / 2, y: r.y + (r.height - square) / 2, width: square, height: square };
            Some(Place { rect, kind: Kind::BandSign(at, band) })
        };
        places.iter().filter_map(sign).collect()
    }

    /// Where a group's name is written while it is changed: from where it
    /// begins to the end of its heading.
    pub fn band_name(&self, computer: &str, id: &str) -> Option<Rect> {
        let place = self.list.places.iter().find(|place| {
            let Kind::Band(at, band) = place.kind else { return false };
            self.list.groups.get(at).is_some_and(|group| group.name == computer && group.bands.get(band).is_some_and(|band| band.id == id))
        })?;
        let r = place.rect;
        let height = self.px(22.);
        let x = r.x + self.px(NAME);
        Some(Rect { x, y: r.y + (r.height - height) / 2, width: r.x + r.width - self.px(PAD) - x, height })
    }

    /// The heading of a group: the arrow that folds it, the dot of its
    /// colour and its name; folded, the number of its agents and how it
    /// goes there.
    pub(super) fn band_marks(&self, at: usize, band: usize, r: Rect, over: bool, theme: &Theme, p: &mut Paint<'_, '_>) {
        let Some(group) = self.list.groups.get(at) else { return };
        let Some(told) = group.bands.get(band) else { return };
        let c = &theme.chrome;
        p.fill(r, 9., c.group);
        let own_row = |place: &Place| !matches!(place.kind, Kind::Band(..)) && self.in_front(place.kind);
        if self.band_holds_front(at, band) && !self.list.places.iter().any(own_row) {
            p.fill(r, 9., c.focus);
        } else if over {
            p.fill(r, 9., c.hover);
        }
        let sum = self.band_told(at, band);
        let arrow = if sum.is_some() { Icon::Right } else { Icon::Down };
        p.sized(Rect { x: r.x + p.px(PAD), width: p.px(11.), ..r }, arrow, 11., c.secondary);
        let side = p.px(8.);
        p.fill(Rect { x: r.x + p.px(28.), y: r.y + (r.height - side) / 2, width: side, height: side }, 4., tint(dot(told.hue, theme), 0xff));
        let mut end = r.x + r.width - p.px(SIGN - 8.);
        if let Some(sum) = &sum {
            if let Some((icon, ink)) = sum.state.icon(sum.inferred, self.spin, theme) {
                // One that leads to someone is drawn by itself.
                if sum.wants.is_none() {
                    p.sized(Rect { x: end - p.px(16.), width: p.px(16.), ..r }, icon, 15., ink);
                }
                end -= p.px(24.);
            }
            if sum.agents > 0 {
                let count = sum.agents.to_string();
                let width = p.px(8. * count.len() as f64 + 4.);
                p.text(Rect { x: end - width, width, ..r }, &count, Style::Message, Align::End, c.secondary);
                end -= width + p.px(6.);
            }
        }
        let x = r.x + p.px(NAME);
        self.name_marks(&told.name, 0, Rect { x, width: end - x, ..r }, Style::Name, c.label, p);
    }

    /// The sign at a folded group's end.
    pub(super) fn band_sign_marks(&self, at: usize, band: usize, r: Rect, over: bool, theme: &Theme, p: &mut Paint<'_, '_>) {
        let Some(sum) = self.band_told(at, band) else { return };
        if over {
            p.fill(r, 8., theme.chrome.hover);
        }
        if let Some((icon, ink)) = sum.state.icon(sum.inferred, self.spin, theme) {
            p.sized(r, icon, 15., ink);
        }
    }

    /// What is told of a group's heading, and of its sign: whom it leads to.
    pub(super) fn band_tip(&self, kind: Kind) -> Option<String> {
        match kind {
            Kind::Band(at, band) => {
                let name = &self.list.groups.get(at)?.bands.get(band)?.name;
                Some(format!("{} {name}", if self.band_away(at, band) { "Show what is in" } else { "Fold" }))
            }
            Kind::BandSign(at, band) => self.list.groups.get(at)?.leads_to(&self.band_told(at, band)?),
            _ => None,
        }
    }

    /// Whether the arc of a group's heading turns.
    pub(super) fn band_state(&self, kind: Kind) -> Option<State> {
        let Kind::Band(at, band) = kind else { return None };
        self.band_told(at, band).map(|sum| sum.state)
    }

    /// The lines the window's tests read of a group's heading.
    pub(super) fn describe_band(&self, place: &Place, out: &mut String) {
        let (Kind::Band(at, band) | Kind::BandSign(at, band)) = place.kind else { return };
        let Some((group, told)) = self.list.groups.get(at).and_then(|group| Some((group, group.bands.get(band)?))) else { return };
        let name = told.name.replace(char::is_whitespace, "_");
        let sum = self.band_told(at, band);
        if let Kind::BandSign(..) = place.kind {
            let _ = writeln!(out, "list-group-sign {}.{name} {} {}", group.name, place.rect, sum.map_or("quiet", |sum| sum.state.word()));
            return;
        }
        let color = told.hue.and_then(|hue| crate::projects::settings::COLORS.get(hue)).copied().unwrap_or("none");
        let says = sum.map_or("open".to_owned(), |sum| format!("folded {} {}", sum.agents, sum.state.word()));
        let _ = writeln!(out, "list-group {}.{name} {} {color} {says}", group.name, place.rect);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::tests::{agent, listing, middle, press};
    use super::*;
    use crate::app::projects::ProjectGroup;

    /// Orbit with a task, Atlas, Lumen and Kite, in groups as they are told:
    /// each by its name and its projects.
    pub(in super::super) fn grouped(groups: &[(&str, &[&str])]) -> Bar {
        let mut bar = listing(&[
            ("orbit", "", "orbit", "main", &[1]),
            ("orbit", "/ws/flaky", "Flaky test", "ms/flaky", &[2]),
            ("atlas", "", "atlas", "main", &[3]),
            ("lumen", "", "lumen", "main", &[4, 5]),
            ("kite", "", "kite", "main", &[6]),
        ]);
        for id in 1..=6 {
            agent(&mut bar, id, "idle", "");
        }
        let hues = [Some(0), Some(5), None];
        let told = groups.iter().zip(hues).map(|((name, projects), hue)| ProjectGroup {
            id: format!("id-{name}"),
            name: (*name).into(),
            hue,
            projects: projects.iter().map(|name| format!("/code/{name}")).collect(),
        });
        bar.projects.groups = told.collect();
        bar.projects.arranges = true;
        see(&mut bar);
        bar
    }

    pub(in super::super) fn see(bar: &mut Bar) {
        bar.lay_out((1280, 1200), 1.);
        bar.groups_changed("local", vec![Group::local()]);
    }

    /// The headings and rows from the top down, each by its first letter
    /// and its name, a group's in capitals with what it tells.
    fn stands(bar: &mut Bar) -> String {
        see(bar);
        let scene = bar.describe();
        let word = |line: &str| {
            let words: Vec<_> = line.split(' ').collect();
            let name = words.get(1)?.strip_prefix("local.")?;
            Some(match *words.first()? {
                "list-group" => format!("{}:{}", name.to_uppercase(), words[6..].join(",")),
                "workspace" if words[5] == "32" => name.to_owned(),
                "workspace" => format!("w:{name}"),
                "agent" => format!("a{name}"),
                _ => return None,
            })
        };
        scene.lines().filter_map(word).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn a_group_stands_over_its_projects_and_one_in_none_by_itself() {
        let mut bar = grouped(&[("Work", &["orbit", "atlas"]), ("Trials", &["kite"])]);
        assert_eq!(stands(&mut bar), "WORK:blue,open orbit a1 w:Flaky_test atlas a3 lumen a4 a5 TRIALS:green,open kite a6");
        let top = |bar: &Bar, what: &str| middle(bar, what).unwrap().1;
        // Right under its computer's, and a bit apart from what is before it.
        let (computer, first) = (top(&bar, "computer local"), top(&bar, "list-group local.Work"));
        assert_eq!(first - computer, 31.);
        assert_eq!(top(&bar, "workspace local.orbit") - first, 32.);
        let last = bar.list.places.iter().find(|place| place.kind == Kind::Agent(0, 3, 1)).unwrap().rect;
        let next = bar.list.places.iter().find(|place| place.kind == Kind::Band(0, 1)).unwrap().rect;
        assert_eq!(next.y - (last.y + last.height), 8);
        assert_eq!((next.x, next.width, next.height), (10, bar.side() - 20, 30));
    }

    /// A project in no group that comes right after a group's last one stood
    /// there as another of the group's.
    #[test]
    fn a_line_ends_a_group_before_a_project_in_none() {
        let mut bar = grouped(&[("Work", &["orbit", "atlas"])]);
        let ends = |bar: &Bar, what: &str| bar.describe().lines().find(|line| line.starts_with(&format!("workspace local.{what} "))).map(|line| line.split(' ').skip(2).take(4).map(|n| n.parse::<i32>().unwrap()).collect::<Vec<_>>()).unwrap();
        let line = bar.list.rules[..].to_vec();
        assert_eq!(line.len(), 1);
        let last = bar.list.places.iter().find(|place| place.kind == Kind::Agent(0, 2, 0)).unwrap().rect;
        assert!(last.y + last.height < line[0].y && line[0].y + line[0].height < ends(&bar, "lumen")[1], "{last:?} {line:?}");
        let theme = Theme::named("dark").unwrap();
        let mut marks = Vec::new();
        bar.list_marks(&theme, &mut marks);
        let drawn = |mark: &Mark| matches!(mark, Mark::Rect { x, y, width, height: 1, .. } if (*x, *y, i32::from(*width)) == (line[0].x, line[0].y, line[0].width));
        assert!(marks.iter().any(drawn));
        // None between two groups, whose headings part them, nor under a
        // folded one that shows nothing.
        bar.fold_project("local", "id-Work");
        see(&mut bar);
        assert!(bar.list.rules.is_empty());
        let mut bar = grouped(&[("Work", &["orbit", "atlas"]), ("Trials", &["lumen", "kite"])]);
        see(&mut bar);
        assert!(bar.list.rules.is_empty());
    }

    /// Nor does one part two projects in none, where a folded group stands
    /// over them and an open one over that.
    #[test]
    fn under_a_folded_group_no_line_parts_the_projects_in_none() {
        let mut bar = grouped(&[("Work", &["orbit"]), ("Trials", &["atlas"])]);
        see(&mut bar);
        assert_eq!(bar.list.rules.len(), 1);
        bar.fold_project("local", "id-Trials");
        see(&mut bar);
        assert!(middle(&bar, "workspace local.lumen").is_some() && middle(&bar, "workspace local.kite").is_some());
        assert!(bar.list.rules.is_empty(), "{:?}", bar.list.rules);
    }

    #[test]
    fn a_folded_group_tells_how_many_are_under_it_and_keeps_in_sight_only_who_needs_the_person() {
        let mut bar = grouped(&[("Side work", &["lumen", "orbit"])]);
        let ids = ["/code/atlas", "/code/lumen", "/code/orbit", "/code/kite"];
        bar.projects.workspaces.sort_by_key(|ws| ids.iter().position(|root| *root == ws.root));
        bar.projects.index();
        assert_eq!(stands(&mut bar), "atlas a3 SIDE_WORK:blue,open lumen a4 a5 orbit a1 w:Flaky_test kite a6");
        // A press on its heading folds it, as one on its arrow does.
        let folds = Some(Action::Fold { computer: "local".into(), project: "id-Side work".into() });
        assert_eq!(press(&bar, "list-group local.Side_work"), folds);
        bar.fold_project("local", "id-Side work");
        assert_eq!(stands(&mut bar), "atlas a3 SIDE_WORK:blue,folded,4,quiet kite a6");
        // What follows is not taken for one of it.
        let rect = |bar: &Bar, kind: Kind| bar.list.places.iter().find(|place| place.kind == kind).unwrap().rect;
        let heading = rect(&bar, Kind::Band(0, 0));
        assert_eq!(rect(&bar, Kind::Project(0, 4)).y - (heading.y + heading.height), 8);
        // One works: its arc turns there, and leads to nobody.
        agent(&mut bar, 1, "working", "Reading");
        assert_eq!(stands(&mut bar), "atlas a3 SIDE_WORK:blue,folded,4,working kite a6");
        assert!(bar.list_turns() && middle(&bar, "list-group-sign local.Side_work").is_none());
        // Two ask: each stands under its project, and nothing else does.
        agent(&mut bar, 5, "blocked", "Run npm install?");
        agent(&mut bar, 2, "blocked", "Allow edit?");
        assert_eq!(stands(&mut bar), "atlas a3 SIDE_WORK:blue,folded,4,waiting lumen a5 orbit w:Flaky_test kite a6");
        assert_eq!(press(&bar, "list-group-sign local.Side_work"), Some(Action::Agent { computer: "local".into(), terminal: 5 }));
        // A project folded in it keeps its own heading, with its own sign.
        bar.fold_project("local", "/code/lumen");
        assert_eq!(stands(&mut bar), "atlas a3 SIDE_WORK:blue,folded,4,waiting lumen orbit w:Flaky_test kite a6");
        assert_eq!(press(&bar, "project-sign local.lumen"), Some(Action::Agent { computer: "local".into(), terminal: 5 }));
        // Shown again it is as it was, the fold in it too.
        bar.fold_project("local", "id-Side work");
        assert_eq!(stands(&mut bar), "atlas a3 SIDE_WORK:blue,open lumen orbit a1 w:Flaky_test kite a6");
        assert!(middle(&bar, "list-group-sign local.Side_work").is_none());
    }

    #[test]
    fn a_pinned_project_stands_on_top_without_its_groups_heading_and_goes_back_to_it() {
        let mut bar = grouped(&[("Work", &["atlas", "lumen"])]);
        bar.projects.pinned_roots.insert("/code/lumen".into());
        assert_eq!(stands(&mut bar), "lumen a4 a5 orbit a1 w:Flaky_test WORK:blue,open atlas a3 kite a6");
        // A pinned Terminal lifts its project the same way, under those
        // that are pinned themselves.
        bar.sidebar.pinned = vec![3];
        assert_eq!(stands(&mut bar), "lumen a4 a5 atlas a3 orbit a1 w:Flaky_test kite a6");
        bar.projects.pinned_roots.clear();
        assert_eq!(stands(&mut bar), "atlas a3 orbit a1 w:Flaky_test WORK:blue,open lumen a4 a5 kite a6");
        bar.sidebar.pinned.clear();
        assert_eq!(stands(&mut bar), "orbit a1 w:Flaky_test WORK:blue,open atlas a3 lumen a4 a5 kite a6");
        // Folded, it counts only what stands under it.
        bar.projects.pinned_roots.insert("/code/lumen".into());
        agent(&mut bar, 4, "blocked", "Allow edit?");
        bar.fold_project("local", "id-Work");
        assert_eq!(stands(&mut bar), "lumen a4 a5 orbit a1 w:Flaky_test WORK:blue,folded,1,quiet kite a6");
    }

    /// It opened again by itself as the computer's word came, a moment after
    /// the press: longer on the way to another one.
    #[test]
    fn a_new_group_stays_folded_as_its_computer_gives_it_an_id() {
        let mut bar = grouped(&[("Work", &["orbit", "atlas"])]);
        bar.projects.groups[0].id = format!("{}1", projects::NAMING);
        see(&mut bar);
        assert_eq!(press(&bar, "list-group local.Work"), Some(Action::Fold { computer: "local".into(), project: "\u{1}1".into() }));
        bar.fold_project("local", "\u{1}1");
        assert_eq!(stands(&mut bar), "WORK:blue,folded,3,quiet lumen a4 a5 kite a6");
        bar.projects.groups[0].id = "id-Work".into();
        assert_eq!(stands(&mut bar), "WORK:blue,folded,3,quiet lumen a4 a5 kite a6");
        assert_eq!(bar.list.away, HashSet::from([("local".to_owned(), "id-Work".to_owned())]));
        // The second click of a double one takes back what the first did,
        // though the id came between them.
        assert!(bar.fold_back("local", "id-Work"));
        assert_eq!(stands(&mut bar), "WORK:blue,open orbit a1 w:Flaky_test atlas a3 lumen a4 a5 kite a6");
    }

    /// It said that one was at work under it, and the group opened showed
    /// nobody who was.
    #[test]
    fn a_folded_heading_counts_nobody_who_was_archived() {
        use crate::rows::{Mark as Placed, Row, Told, Why};
        let mut bar = grouped(&[("Work", &["orbit", "lumen"])]);
        let ids = ["/code/orbit", "/code/lumen", "/code/atlas", "/code/kite"];
        bar.projects.workspaces.sort_by_key(|ws| ids.iter().position(|root| *root == ws.root));
        bar.projects.index();
        agent(&mut bar, 2, "working", "Reading");
        agent(&mut bar, 5, "working", "Reading");
        bar.fold_project("local", "id-Work");
        assert_eq!(stands(&mut bar), "WORK:blue,folded,4,working atlas a3 kite a6");
        let flaky = bar.projects.workspaces.iter().find(|ws| ws.name == "Flaky test").unwrap().id.clone();
        let archived = |rows: &[Row]| Told { marks: rows.iter().map(|row| (row.clone(), Placed { put: Put::Archived, at: 100, why: Why::Person })).collect(), ..Told::default() };
        bar.sidebar.list = archived(&[Row::Workspace(flaky.clone())]);
        assert_eq!(stands(&mut bar), "WORK:blue,folded,3,working atlas a3 kite a6");
        // An agent in a project's own folder is a row of its own.
        bar.sidebar.list = archived(&[Row::Workspace(flaky), Row::Terminal(5)]);
        assert_eq!(stands(&mut bar), "WORK:blue,folded,2,quiet atlas a3 kite a6");
        // So does the heading of a folded project.
        bar.fold_project("local", "id-Work");
        bar.fold_project("local", "/code/lumen");
        see(&mut bar);
        assert_eq!(bar.list.groups[0].sum(2).agents, 1);
    }

    #[test]
    fn a_group_with_nothing_to_show_has_no_heading() {
        use crate::app::sidebar::tidy::{Filter, Seeing};
        let mut bar = grouped(&[("Work", &["orbit", "atlas"]), ("Trials", &["kite"])]);
        agent(&mut bar, 6, "working", "Reading");
        bar.see(Seeing { filter: Filter::Working, ..Seeing::default() });
        assert_eq!(stands(&mut bar), "TRIALS:green,open kite a6");
        // Folded, it is still told that something of it is at work.
        bar.fold_project("local", "id-Trials");
        assert_eq!(stands(&mut bar), "TRIALS:green,folded,1,working");
        bar.see(Seeing { filter: Filter::NeedsYou, ..Seeing::default() });
        assert_eq!(stands(&mut bar), "");
        bar.see(Seeing::default());
        // Nor has one whose projects are all archived, until those show.
        bar.projects.archived_roots.insert("/code/kite".into());
        assert_eq!(stands(&mut bar), "WORK:blue,open orbit a1 w:Flaky_test atlas a3 lumen a4 a5");
        bar.show_archived("local");
        assert_eq!(stands(&mut bar), "WORK:blue,open orbit a1 w:Flaky_test atlas a3 lumen a4 a5 TRIALS:green,folded,1,working");
    }

    #[test]
    fn the_number_keys_count_the_rows_in_the_persons_order_folded_or_not() {
        let mut bar = grouped(&[("Work", &["lumen", "orbit"])]);
        let ids = ["/code/lumen", "/code/orbit", "/code/atlas", "/code/kite"];
        bar.projects.workspaces.sort_by_key(|ws| ids.iter().position(|root| *root == ws.root));
        bar.projects.index();
        let numbered = |bar: &mut Bar| {
            see(bar);
            let of = |action: Option<Action>| if let Some(Action::Open { workspace, .. }) = action { workspace } else { String::new() };
            (0..9).map_while(|n| Some(of(bar.row_action(n))).filter(|id| !id.is_empty())).collect::<Vec<_>>()
        };
        let rows = ["id-lumen", "id-orbit", "id-Flaky test", "id-atlas", "id-kite"];
        assert_eq!(numbered(&mut bar), rows);
        bar.fold_project("local", "id-Work");
        assert_eq!(numbered(&mut bar), rows);
    }

    #[test]
    fn a_folded_groups_heading_is_lit_for_what_is_in_front_and_has_no_row() {
        let mut bar = grouped(&[("Work", &["orbit", "atlas"])]);
        bar.look_at(3);
        see(&mut bar);
        let band = Kind::Band(0, 0);
        assert!(!bar.in_front(band));
        bar.fold_project("local", "id-Work");
        see(&mut bar);
        assert!(bar.in_front(band));
        // A fold of what is gone is forgotten at the next one, a group's
        // that stands is not.
        bar.fold_project("local", "/code/gone");
        bar.fold_project("local", "/code/kite");
        let away = |bar: &Bar, what: &str| bar.list.away("local", what);
        assert!(away(&bar, "id-Work") && away(&bar, "/code/kite") && !away(&bar, "/code/gone"));
    }
}

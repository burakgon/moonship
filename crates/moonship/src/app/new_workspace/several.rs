//! New work in a project with several repositories: each that is ticked gets
//! the branch, from a starting point of its own. Their computer says which
//! can and where each starts (`projects bases`), and a person changes both in
//! the card of the branch's details, where they stand in the place of "Start
//! From". A project with one repository has none of this.
use super::options::Lists;
use super::place::{Starts, grouped};
use super::*;
use crate::app::{page::names, projects::GONE, shipping::short};

/// A repository of a project, as the list tells it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Each {
    /// Its id in the project, by which a start names it, and the one its
    /// starting points are asked by: that of the piece of work the page is
    /// of, where that has it.
    pub id: String,
    pub asks: String,
    /// Whether the row the page is of has it.
    pub there: bool,
    pub name: String,
    /// Its folder in the project, the way there from where an agent of the
    /// project starts, and what is checked out in it.
    pub folder: String,
    pub at: String,
    pub branch: String,
    pub missing: bool,
}

impl Each {
    /// Those of the project whose own row is `main`, for the page of the row
    /// `ws`: none where the project is one folder, as it always was.
    pub(super) fn all(main: &Workspace, ws: &Workspace) -> Vec<Self> {
        let each = main.repositories.iter().map(|one| {
            let mine = ws.repositories.iter().find(|mine| mine.source == one.source);
            Self {
                id: one.id.clone(),
                asks: mine.map_or(&one.id, |mine| &mine.id).clone(),
                there: mine.is_some(),
                name: one.name.clone(),
                folder: one.source.clone(),
                at: one.at.clone(),
                branch: one.branch.clone(),
                missing: one.missing,
            }
        });
        each.collect()
    }
}

/// One of several repositories a new branch is made in: its id, the one its
/// starting points are asked by, its name, and where it starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Takes {
    pub id: String,
    pub asks: String,
    pub name: String,
    pub place: Place,
}

/// What a computer tells of one: where it starts where nothing is said and
/// what is checked out where it is asked, or why no branch can start there.
struct Point {
    id: String,
    name: String,
    ticked: bool,
    from: Result<[Base; 2], String>,
    /// The way to it in the new work from where its agent starts.
    at: String,
}

/// What it tells of all of them, with the names of what stands beside them in
/// a folder without Git: what goes along into the work's folder, and what is
/// too large for that.
pub(super) struct Told {
    points: Vec<Point>,
    loose: Vec<String>,
    large: Vec<String>,
    /// How many files of the project's own folders are not committed.
    pub changed: Option<usize>,
}

impl Told {
    /// The way to the only one there is, as in a folder without Git that
    /// holds one: "" where there are several.
    pub fn only_at(&self) -> String {
        if let [only] = &self.points[..] { only.at.clone() } else { String::new() }
    }
}

/// A repository as the page has it.
pub(super) struct One {
    pub of: Each,
    /// Its name as a row or a button says it.
    pub short: String,
    /// The project's own, in which its agents start.
    pub own: bool,
    pub ticked: bool,
    /// Why no branch can start there.
    pub why: Option<String>,
    /// Where it starts until something else is chosen, and what is checked
    /// out where the page is of.
    usual: Option<Base>,
    here: Option<Base>,
    /// Where it stands in the new work, as its agent goes there.
    at: String,
    pub place: Place,
    /// What Start From offers of it.
    pub lists: Lists,
}

/// What a person ticked and chose of them before they were read anew.
#[derive(Default)]
pub(super) struct Kept {
    by_hand: bool,
    takes: Vec<Takes>,
}

/// The repositories of the project new work is for.
#[derive(Default)]
pub(super) struct Several {
    pub ones: Vec<One>,
    loose: Vec<String>,
    large: Vec<String>,
    /// Whether a tick was turned on this page.
    pub by_hand: bool,
    /// The one whose Start From is open.
    pub open: Option<usize>,
}

fn key(text: &str) -> Option<workspaces::Key> {
    let mut key = [0; 32];
    if text.len() != 64 || !text.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    for (n, byte) in key.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[n * 2..n * 2 + 2], 16).ok()?;
    }
    Some(key)
}

/// A branch new work can start from, by its key, as a start names it.
pub(crate) fn said_key(base: &Base) -> String {
    base.key.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// `projects bases`, read: the branches of the repository that was asked, or
/// of the first that takes part, and what is told of each where there are
/// several.
fn read(body: &str) -> Option<(Project, Option<Told>)> {
    let told = J::parse(body)?;
    let text = |j: &J, key: &str| j.str(key).unwrap_or_default().to_owned();
    let base = |j: &J| Some(Base { key: key(j.str("key")?)?, name: text(j, "name"), detail: text(j, "detail"), short: text(j, "short") });
    let bases = told.arr("bases").iter().map(base).collect::<Option<Vec<_>>>()?;
    let project = Project { name: text(&told, "name"), destination: text(&told, "destination"), checkouts: vec![], bases, agents: vec![] };
    let point = |one: &J| {
        let from = match (one.get("from").and_then(base), one.get("here").and_then(base)) {
            (Some(from), Some(here)) => Ok([from, here]),
            _ => Err(one.str("why").filter(|why| !why.is_empty())?.to_owned()),
        };
        Some(Point { id: text(one, "id"), name: text(one, "name"), ticked: one.flag("ticked") && from.is_ok(), from, at: text(one, "at") })
    };
    let points = told.arr("repositories").iter().map(point).collect::<Option<Vec<_>>>()?;
    let list = |key: &str| told.arr(key).iter().filter_map(|name| name.as_str().map(visible)).collect();
    let changed = told.num("changed").filter(|n| *n >= 0.).map(|n| n as usize);
    let told = (!points.is_empty()).then(|| Told { points, loose: list("loose"), large: list("large"), changed });
    Some((project, told))
}

/// What a start says of the repositories of a project it was pressed for
/// before they were read: those of the row where it goes on from what that
/// has committed. Without that nothing has to be said.
pub(crate) fn takes_of(connection: &Connection, order: &Order) -> Result<Vec<Takes>, String> {
    if !order.takes.is_empty() || order.place != Place::Here || order.source.each.is_empty() {
        return Ok(order.takes.clone());
    }
    let (project, told) = ask(connection, &order.source.id)?;
    let several = told.and_then(|told| Several::of(told, &project, &order.source, true, &Kept::default()));
    Ok(several.map(|several| several.takes()).unwrap_or_default())
}

/// The branches of the project a start is made in.
pub(crate) fn project_of(connection: &Connection, source: &Source, names: bool) -> Result<Project, String> {
    if source.each.is_empty() {
        return super::branches(connection, &source.id, &source.folder, names).map_err(|issue| issue.message().to_owned());
    }
    ask(connection, &source.id).map(|(project, _)| project)
}

/// Asks a computer where new work can start: in the project of a row, or in
/// the repository of an id.
pub(super) fn ask(connection: &Connection, id: &str) -> Result<(Project, Option<Told>), String> {
    let body = projects::request(connection, &["bases", id])?;
    read(&body).ok_or_else(|| Issue::Check.message().to_owned())
}

/// The branches of one repository, as Start From lists them.
pub(super) fn branches_of(body: &str) -> Result<Project, String> {
    read(body).map(|(project, _)| project).ok_or_else(|| Issue::Check.message().to_owned())
}

/// The words of a start that say where each of `takes` starts: nothing of one
/// that starts from its usual branch, which its computer takes at its newest.
/// The branches are read anew for it, each in its own repository.
pub(crate) fn starts_from(connection: &Connection, takes: &[Takes]) -> Result<Vec<String>, String> {
    let mut said = Vec::new();
    for one in takes {
        let from = match &one.place {
            Place::Fresh => continue,
            Place::Commit(hash, _) => hash.clone(),
            place => {
                let (project, _) = ask(connection, &one.asks)?;
                let base = place.find(&project).ok_or_else(|| format!("That branch of {} is gone. Choose another one to start from.", visible(&one.name)))?;
                said_key(base)
            }
        };
        said.extend(["--from".to_owned(), one.id.clone(), from]);
    }
    Ok(said)
}

/// Whether a start was refused for a name one of the repositories has a
/// branch of already: nothing was made then.
pub(crate) fn is_taken(why: &str) -> bool {
    why.contains(" already. Write another name")
}

/// The repositories to name so that new work is made in the one of `id` too,
/// beside those that are ticked, as `projects bases` tells them: none where
/// it is one of these, which need no naming.
pub(crate) fn named_beside(bases: &str, id: &str) -> Option<String> {
    let (_, told) = read(bases)?;
    let mut takes: Vec<String> = told?.points.into_iter().filter(|one| one.ticked).map(|one| one.id).collect();
    if takes.iter().any(|one| one == id) {
        return None;
    }
    takes.push(id.to_owned());
    Some(takes.join(","))
}

impl Kept {
    /// What was asked for before, to be asked for again: with its ticks,
    /// where the start named them.
    pub fn of(takes: Vec<Takes>, by_hand: bool) -> Option<Self> {
        (!takes.is_empty()).then_some(Self { by_hand, takes })
    }
}

impl One {
    /// Where it starts, by a branch's name or as short as a commit's hash is
    /// said, and whether that is a commit.
    fn starts(&self) -> (String, bool) {
        let base = |base: &Option<Base>| base.as_ref().map(|base| (visible(said(base)), base.name == "HEAD")).unwrap_or_default();
        match &self.place {
            Place::Commit(hash, _) => (hash.get(..7).unwrap_or(hash).to_owned(), true),
            Place::From(name, _) => (visible(name), false),
            Place::Here => base(&self.here),
            _ => base(&self.usual),
        }
    }

    /// The same, as its select says it.
    pub fn select_says(&self) -> String {
        format!("from {}", self.starts().0)
    }

    pub fn name(&self) -> String {
        visible(&self.of.name)
    }

    fn takes(&self) -> Takes {
        Takes { id: self.of.id.clone(), asks: self.of.asks.clone(), name: self.of.name.clone(), place: self.place.clone() }
    }

    /// The branch whose files it starts with: of a commit the one that is
    /// checked out, as nearly all of them are.
    fn base(&self) -> Option<&Base> {
        match &self.place {
            Place::Here | Place::Commit(..) => self.here.as_ref(),
            place => place.among(self.lists.branches()).or(self.usual.as_ref()),
        }
    }

    /// More of where it starts than its select says.
    pub fn select_tip(&self) -> String {
        let (from, commit) = self.starts();
        let what = match &self.place {
            Place::Commit(_, said) => return format!("The new branch of {} starts from the commit {}", self.name(), visible(said)),
            _ if commit => "the commit ",
            _ => "",
        };
        format!("The new branch of {} starts from {what}{from}", self.name())
    }
}

impl Several {
    /// What was told of the repositories of `source`, for a page that starts
    /// from what its row has committed where `here`: none where there is one
    /// alone. What a person ticked and chose holds for those that are
    /// there still.
    pub fn of(told: Told, project: &Project, source: &Source, here: bool, kept: &Kept) -> Option<Self> {
        if told.points.len() < 2 {
            return None;
        }
        // The branches that came along are those of the first that takes part.
        let first = told.points.iter().position(|one| one.ticked).unwrap_or(0);
        let ones = told.points.into_iter().enumerate().map(|(n, point)| {
            let known = source.each.iter().find(|one| one.id == point.id).or_else(|| source.each.iter().find(|one| one.name == point.name));
            let of = known.cloned().unwrap_or_else(|| Each { id: point.id.clone(), asks: point.id, name: point.name, ..Each::default() });
            let takes = kept.takes.iter().find(|one| one.id == of.id);
            let (usual, checked_out, why) = match point.from {
                Ok([usual, here]) => (Some(usual), Some(here), None),
                Err(why) => (None, None, Some(why)),
            };
            One {
                own: !of.folder.is_empty() && of.folder == source.root,
                ticked: why.is_none() && if kept.by_hand { takes.is_some() } else { point.ticked },
                why,
                usual,
                here: checked_out,
                at: point.at,
                place: takes.map_or(if here && of.there { Place::Here } else { Place::Fresh }, |one| one.place.clone()),
                lists: if n == first { Lists::with(project.bases.clone()) } else { Lists::default() },
                short: String::new(),
                of,
            }
        });
        let mut several = Self { ones: ones.collect(), loose: told.loose, large: told.large, by_hand: kept.by_hand, open: None };
        let names: Vec<String> = several.ones.iter().map(One::name).collect();
        for (one, name) in several.ones.iter_mut().zip(&names) {
            one.short = short(name, names.iter().map(String::as_str));
        }
        // The project's own takes part always, and somewhere it has to be.
        if let Some(own) = several.ones.iter_mut().find(|one| one.own && one.why.is_none()) {
            own.ticked = true;
        } else if several.taking().next().is_none()
            && let Some(first) = several.ones.iter_mut().find(|one| one.why.is_none())
        {
            first.ticked = true;
        }
        Some(several)
    }

    /// What the project's own checkout of one is on, where the page is of
    /// the project itself: a branch by its name, or the commit.
    pub fn on(&self, id: &str) -> Option<String> {
        let here = self.ones.iter().find(|one| one.of.id == id)?.here.as_ref()?;
        Some(if here.name == "HEAD" { format!("commit {}", here.short) } else { visible(said(here)) })
    }

    /// Whether the folder of one was found gone as its branches were read.
    pub fn gone(&self, id: &str) -> bool {
        self.ones.iter().any(|one| one.of.id == id && one.why.as_deref() == Some(GONE))
    }

    /// The one whose Start From is open.
    pub fn opened(&self) -> Option<&One> {
        self.ones.get(self.open?)
    }

    pub fn opened_mut(&mut self) -> Option<&mut One> {
        self.ones.get_mut(self.open?)
    }

    /// What the list of all one can start from says while nothing is typed
    /// in it. It stands over the names, so it says whose they are.
    pub fn searches(&self) -> Option<String> {
        self.ones.get(self.open?).map(|one| format!("Search branches, pull requests, commits in {}", one.short))
    }

    /// Those that are ticked.
    pub fn taking(&self) -> impl Iterator<Item = &One> {
        self.ones.iter().filter(|one| one.ticked)
    }

    /// What "@" names files of in the new work of the row `source`: of the
    /// repository its agent starts in, or in a folder without Git of the
    /// files that go along, and then of the others by the way there.
    pub fn named_from(&self, source: &str) -> Option<Naming> {
        let of = |one: &One, at: &str| Some((one.of.asks.clone(), said_key(one.base()?), at.to_owned()));
        let first = match self.ones.iter().find(|one| one.own) {
            Some(own) => of(own, "")?,
            None => (source.to_owned(), String::new(), String::new()),
        };
        let others = self.taking().filter(|one| !one.own).filter_map(|one| of(one, &one.at));
        Some(std::iter::once(first).chain(others).collect())
    }

    /// What a start says of them, and what stays of them when they are read
    /// anew.
    pub fn takes(&self) -> Vec<Takes> {
        self.taking().map(One::takes).collect()
    }

    /// Without a tick turned by hand the ticks are as they are told anew.
    pub fn kept(&self) -> Kept {
        Kept { by_hand: self.by_hand, takes: self.ones.iter().filter(|one| one.ticked || !self.by_hand).map(One::takes).collect() }
    }

    /// Why no new branch can be made, where the project's own repository, or
    /// each in a folder without Git, has nothing to start from.
    pub fn stuck(&self) -> Option<String> {
        match self.ones.iter().find(|one| one.own) {
            Some(own) => own.why.as_ref().map(|_| format!("Make the first commit in {} to start branches.", own.name())),
            None => self.ones.iter().all(|one| one.why.is_some()).then(|| "Make the first commit in one of its repositories to start branches.".into()),
        }
    }

    /// Why the tick of one stays as it is, where it does.
    pub fn stays(&self, at: usize) -> Option<String> {
        let one = self.ones.get(at)?;
        if one.why.is_some() {
            return one.why.clone();
        }
        if one.own {
            return Some(format!("{} is the project’s own: every new branch is made there", one.name()));
        }
        (one.ticked && self.taking().count() == 1).then(|| "A new branch is made in one repository at least".into())
    }

    /// Turns the tick of one, where it can be.
    pub fn turn(&mut self, at: usize) {
        if self.stays(at).is_none()
            && let Some(one) = self.ones.get_mut(at)
        {
            one.ticked = !one.ticked;
            self.by_hand = true;
        }
    }

    /// Where the branch starts in those that are ticked, as its half says it:
    /// "main, in web and server", "main in web, develop in server".
    pub fn starts(&self) -> Starts {
        let taking: Vec<&One> = self.taking().collect();
        let all: Vec<String> = taking.iter().map(|one| one.name()).collect();
        let from: Vec<(String, bool)> = taking.iter().map(|one| one.starts()).collect();
        let groups = grouped(from.iter().map(|(from, _)| from.clone()).zip(all.iter().cloned()));
        let name = |words: &str| (words.to_owned(), true);
        let rest = |words: String| (words, false);
        let within = match all.len() {
            1 => format!(", in {} alone", all[0]),
            2 | 3 => format!(", in {}", names(&all)),
            n => format!(", in {n} repositories"),
        };
        let counted = format!(", in {} repositories", all.len());
        let mut ways = Vec::new();
        match &groups[..] {
            [] => {}
            [(from, _)] => {
                ways.push(vec![name(from), rest(within)]);
                if matches!(all.len(), 2 | 3) {
                    ways.push(vec![name(from), rest(counted)]);
                }
                ways.push(vec![name(from)]);
            }
            _ => {
                if all.len() <= 3 {
                    let mut way = Vec::new();
                    for (n, (from, within)) in groups.iter().enumerate() {
                        way.push(name(from));
                        way.push(rest(format!(" in {}{}", names(within), if n + 1 < groups.len() { ", " } else { "" })));
                    }
                    ways.push(way);
                }
                if let [(one, _), (two, _)] = &groups[..] {
                    ways.push(vec![name(one), rest(" and ".into()), name(two), rest(counted.clone())]);
                }
                let what = if from.iter().any(|(_, commit)| *commit) { "starting points" } else { "branches" };
                let many = format!("{} {what}", groups.len());
                ways.push(vec![name(&many), rest(counted)]);
                ways.push(vec![name(&many)]);
            }
        }
        Starts(ways)
    }

    /// What is said under them in a folder without Git: what becomes of the
    /// files beside them.
    pub fn beside(&self) -> Vec<String> {
        let mut says = Vec::new();
        if !self.loose.is_empty() {
            says.push("Files beside the repositories are copied: a change to them stays in this work.".to_owned());
        }
        if !self.large.is_empty() {
            let (are, they) = if self.large.len() == 1 { ("is", "it is") } else { ("are", "they are") };
            says.push(format!("{} {are} not copied: {they} too large.", names(&self.large)));
        }
        says
    }

    /// What runs first in those that are ticked, as their setups are known.
    /// None where none of them has one.
    pub fn setups(&self, known: &HashMap<String, Setup>) -> Option<String> {
        let of = |on: bool| -> Vec<String> {
            let setups = self.taking().filter_map(|one| Some((one, known.get(&one.of.folder).filter(|setup| setup.on == on)?)));
            setups.map(|(one, setup)| format!("{} in {}", crate::projects::setup::short(&setup.command), one.name())).collect()
        };
        let (runs, proposed) = (of(true), of(false));
        let mut says = Vec::new();
        match runs.len() {
            0 if proposed.is_empty() => return None,
            0 => {}
            1 => says.push(format!("{} runs first.", runs[0])),
            2 | 3 => says.push(format!("{} run first.", names(&runs))),
            n => says.push(format!("{n} setups run first, one after the other.")),
        }
        match proposed.len() {
            0 => {}
            1 => says.push(format!("{} is proposed, not run.", proposed[0])),
            2 | 3 => says.push(format!("{} are proposed, not run.", names(&proposed))),
            n => says.push(format!("{n} setups are proposed, not run.")),
        }
        Some(says.join(" "))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::app::projects::told;

    /// The page's source for a row of the list, by its place in it.
    pub fn source(list: &str, row: usize) -> Source {
        let mut bar = Bar::new(super::super::super::sidebar::Shared::default());
        bar.projects.workspaces = told::rows(list);
        Source::of(&bar.projects.workspaces[row], &bar)
    }

    pub fn several(works: &str, source: &Source, here: bool) -> Several {
        let (project, told) = read(told::works(works)).unwrap();
        Several::of(told.unwrap(), &project, source, here, &Kept::default()).unwrap()
    }

    /// Two of a project with a branch each and one without a commit, and more
    /// after them that start as the project's own does.
    pub fn with_more(names: &[&str]) -> Several {
        let mut each = several("bases", &source("beside", 0), false);
        for name in names {
            let mut one = several("bases", &source("beside", 0), false).ones.swap_remove(0);
            (one.own, one.of.name) = (false, (*name).into());
            each.ones.push(one);
        }
        each
    }

    /// As its half says it, from the fullest way to the shortest.
    fn ways(several: &Several) -> Vec<String> {
        several.starts().0.iter().map(|way| way.iter().map(|(words, _)| words.as_str()).collect()).collect()
    }

    fn ticks(several: &Several) -> Vec<(String, bool)> {
        several.ones.iter().map(|one| (one.name(), one.ticked)).collect()
    }

    #[test]
    fn each_repository_is_told_with_where_it_starts_or_why_it_cannot() {
        let mut each = several("bases", &source("beside", 0), false);
        assert_eq!(ticks(&each), [("web".into(), true), ("server".into(), true), ("notes".into(), false)]);
        assert_eq!(each.ones.iter().map(|one| one.why.as_deref()).collect::<Vec<_>>(), [None, None, Some("Make the first commit there to start branches.")]);
        assert_eq!(ways(&each), ["main in web, develop in server", "main and develop, in 2 repositories", "2 branches, in 2 repositories", "2 branches"]);
        // The project's own is always in; one without a commit never.
        for (at, why) in [(0, "web is the project’s own: every new branch is made there"), (2, "Make the first commit there to start branches.")] {
            assert_eq!(each.stays(at).as_deref(), Some(why));
            each.turn(at);
        }
        assert!(!each.by_hand);
        each.turn(1);
        assert_eq!((ways(&each)[0].as_str(), each.by_hand), ("main, in web alone", true));
        assert_eq!(each.takes().iter().map(|one| one.name.as_str()).collect::<Vec<_>>(), ["web"]);
        // Ticked again it starts where it did.
        each.turn(1);
        each.ones[1].place = Place::From("main".into(), "Local branch".into());
        assert_eq!(ways(&each), ["main, in web and server", "main, in 2 repositories", "main"]);
        assert_eq!(each.stuck(), None);
        // The list it is chosen in says whose branches these are.
        assert_eq!(each.searches(), None);
        each.open = Some(1);
        assert_eq!(each.searches().as_deref(), Some("Search branches, pull requests, commits in server"));
    }

    /// The computer finds a folder gone as it reads where a branch can start,
    /// before the list tells it.
    #[test]
    fn one_whose_folder_is_gone_is_known_from_the_starting_points() {
        let mut each = several("bases", &source("beside", 0), false);
        let id = |n: usize| format!("{n:032}");
        assert!(!each.gone(&id(1)) && !each.gone(&id(2)));
        each.ones[1].why = Some("Make the first commit there to start branches.".into());
        assert!(!each.gone(&id(2)));
        each.ones[1].why = Some(GONE.into());
        assert_eq!([each.gone(&id(1)), each.gone(&id(2))], [false, true]);
    }

    /// The project's own row of the folder without Git: the list and what is
    /// told of its starting points number its repositories apart.
    fn in_a_folder() -> Source {
        let mut source = source("inside a folder", 0);
        for (n, one) in source.each.iter_mut().enumerate() {
            one.id = format!("{:032}", n + 1);
        }
        source
    }

    #[test]
    fn in_a_folder_without_git_the_last_one_that_is_ticked_stays_and_the_files_beside_them_are_named() {
        let mut each = several("bases in a folder", &in_a_folder(), false);
        assert_eq!(ticks(&each), [("api".into(), true), ("web".into(), true)]);
        assert!(each.ones.iter().all(|one| !one.own));
        assert_eq!(each.beside(), ["Files beside the repositories are copied: a change to them stays in this work.", "recording.mov is not copied: it is too large."]);
        each.turn(0);
        each.turn(1);
        assert_eq!(ticks(&each), [("api".into(), false), ("web".into(), true)]);
        assert_eq!(each.stays(1).as_deref(), Some("A new branch is made in one repository at least"));
        for one in &mut each.ones {
            one.why = Some("Make the first commit there to start branches.".into());
        }
        assert_eq!(each.stuck().as_deref(), Some("Make the first commit in one of its repositories to start branches."));
    }

    #[test]
    fn many_repositories_are_counted_and_so_are_their_branches() {
        let mut each = with_more(&["ui", "docs", "tools"]);
        assert_eq!(ways(&each), ["main and develop, in 5 repositories", "2 branches, in 5 repositories", "2 branches"]);
        each.ones[1].place = Place::From("main".into(), "Local branch".into());
        assert_eq!(ways(&each), ["main, in 5 repositories", "main"]);
        each.ones[1].place = Place::Commit("1f13b37c0aa".into(), "1f13b37 Start".into());
        each.ones[3].place = Place::From("dev".into(), "Local branch".into());
        assert_eq!(ways(&each), ["3 starting points, in 5 repositories", "3 starting points"]);
    }

    /// An "@" finds files in every repository the branch is made in, by the
    /// way its agent goes there.
    #[test]
    fn files_are_named_in_each_repository_by_the_way_from_where_the_agent_starts() {
        let mut each = several("bases", &source("beside", 0), false);
        let id = |n: usize| format!("{n:032}");
        let named = |each: &Several| each.named_from("row").unwrap().into_iter().map(|(id, _, at)| (id, at)).collect::<Vec<_>>();
        assert_eq!(named(&each), [(id(1), String::new()), (id(2), "../server".into())]);
        each.turn(1);
        assert_eq!(named(&each), [(id(1), String::new())]);
        // In a folder without Git the files that go along come first.
        let each = several("bases in a folder", &in_a_folder(), false);
        assert_eq!(named(&each).into_iter().map(|(_, at)| at).collect::<Vec<_>>(), ["", "api", "web"]);
    }

    /// The page of a piece of work goes on from the branch it has in each of
    /// its repositories, asked by the ids they have there.
    #[test]
    fn from_a_piece_of_work_each_goes_on_from_the_branch_it_has_there() {
        let source = source("beside", 1);
        let each = several("bases", &source, true);
        assert_eq!(each.ones.iter().map(|one| one.place.clone()).collect::<Vec<_>>(), [Place::Here, Place::Here, Place::Fresh]);
        assert_eq!(ways(&each)[0], "half-done in web, develop in server");
        let takes = each.takes();
        assert!(takes.iter().all(|one| one.id != one.asks), "{takes:?}");
    }

    #[test]
    fn what_a_person_chose_holds_when_they_are_read_anew() {
        let source = source("beside", 0);
        let mut each = several("bases", &source, false);
        each.ones[0].place = Place::From("half-done".into(), "Current branch".into());
        let (project, told) = read(told::works("bases")).unwrap();
        let anew = Several::of(told.unwrap(), &project, &source, false, &each.kept()).unwrap();
        assert_eq!((ways(&anew)[0].as_str(), anew.by_hand), ("half-done in web, develop in server", false));
        each.turn(1);
        let anew = Several::of(read(told::works("bases")).unwrap().1.unwrap(), &project, &source, false, &each.kept()).unwrap();
        assert_eq!((ways(&anew)[0].as_str(), anew.by_hand), ("half-done, in web alone", true));
        // A start that came to nothing is there again as it was.
        let again = Several::of(read(told::works("bases")).unwrap().1.unwrap(), &project, &source, false, &Kept::of(each.takes(), true).unwrap()).unwrap();
        assert_eq!(ticks(&again), ticks(&each));
    }

    #[test]
    fn what_runs_first_is_said_of_each_that_is_ticked() {
        let mut each = several("bases", &source("beside", 0), false);
        let folders: Vec<String> = each.ones.iter().map(|one| one.of.folder.clone()).collect();
        let setup = |command: &str, on: bool| Setup { command: command.into(), on, from: String::new() };
        let mut known = HashMap::new();
        assert_eq!(each.setups(&known), None);
        known.insert(folders[0].clone(), setup("pnpm install --frozen-lockfile", true));
        assert_eq!(each.setups(&known).unwrap(), "pnpm install in web runs first.");
        known.insert(folders[1].clone(), setup("uv sync", false));
        assert_eq!(each.setups(&known).unwrap(), "pnpm install in web runs first. uv sync in server is proposed, not run.");
        known.insert(folders[1].clone(), setup("uv sync", true));
        assert_eq!(each.setups(&known).unwrap(), "pnpm install in web and uv sync in server run first.");
        each.turn(1);
        assert_eq!(each.setups(&known).unwrap(), "pnpm install in web runs first.");
    }

    #[test]
    fn one_that_is_not_ticked_is_named_beside_those_that_are() {
        let bases = told::works("bases");
        let id = |n: usize| format!("{n:032}");
        assert_eq!(named_beside(bases, &id(2)), None);
        assert_eq!(named_beside(bases, &id(3)), Some([id(1), id(2), id(3)].join(",")));
        assert_eq!(named_beside("{}", &id(2)), None);
    }

    #[test]
    fn a_name_that_is_taken_is_told_from_what_else_can_be_wrong() {
        for why in ["server has a branch ms/fix already. Write another name, or untick server.", "web has a branch ms/fix already. Write another name."] {
            assert!(is_taken(why), "{why}");
        }
        assert!(!is_taken("server: No space left on the disk. Nothing was made."));
    }
}

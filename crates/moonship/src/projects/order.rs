//! The order a person gives the list, and the groups they put projects in.
//! The Core is its only writer and keeps it in a file of its own beside the
//! catalog: an earlier Moonship writes the catalog and the projects'
//! settings back without what it does not know, and leaves this file alone.
//!
//! Until something is moved there is none, and projects stand as they were
//! added. From then on it holds every project of the catalog with its
//! workspaces, each once: alone, or in one group.
//!
//! A window shows what a person moved before the Core answers, by the same
//! rules: it makes an [`Order`] of the list it was told and changes that.
use super::catalog::path_ok;
use super::settings::COLORS;
use crate::wire::{Reader, Writer};
use std::collections::{BTreeMap, BTreeSet};

const VERSION: u8 = 1;
/// More than a catalog has workspaces.
const MOST: usize = 1024;
/// How this part's commands go.
const USAGE: &str = "Use projects order or groups as projects help says.";
const NAMELESS: &str = "A group needs a name.";
const NAME_TAKEN: &str = "There is a group of that name.";
const NAME_LONG: &str = "Enter a group name on one line, up to 512 bytes.";
const NO_GROUP: &str = "This group is not in the list any more. Refresh Projects.";
const NO_WORKSPACE: &str = "This workspace is no longer saved. Refresh Projects.";
const OTHER_PROJECT: &str = "A workspace stays in its project.";
/// What a group is called until a person names it.
const NEW: &str = "New Group";

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Order(Vec<Top>);

/// What stands in the list by itself.
#[derive(Clone, Debug, PartialEq)]
enum Top {
    Project(Project),
    Group(Group),
}

/// One without a workspace is none: it goes at the end of every change.
#[derive(Clone, Debug, Default, PartialEq)]
struct Project {
    /// Its folder, by which the list knows it.
    root: String,
    /// The ids of its workspaces.
    rows: Vec<String>,
}

/// One without a project goes with its last.
#[derive(Clone, Debug, PartialEq)]
struct Group {
    id: String,
    name: String,
    /// One of the marks' colours, or none.
    color: String,
    projects: Vec<Project>,
}

/// A group as a list tells it: its projects by their folders.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Told {
    pub id: String,
    pub name: String,
    pub color: String,
    pub projects: Vec<String>,
}

impl Top {
    fn projects(&self) -> &[Project] {
        match self {
            Top::Project(project) => std::slice::from_ref(project),
            Top::Group(group) => &group.projects,
        }
    }

    fn projects_mut(&mut self) -> &mut [Project] {
        match self {
            Top::Project(project) => std::slice::from_mut(project),
            Top::Group(group) => &mut group.projects,
        }
    }
}

impl Project {
    fn write(&self, w: &mut Writer) {
        w.str(&self.root).u32(self.rows.len() as u32);
        for id in &self.rows {
            w.str(id);
        }
    }

    fn read(r: &mut Reader<'_>) -> Option<Self> {
        let root = r.str().filter(|root| path_ok(root))?;
        let n = r.u32()? as usize;
        let rows = (0..n.min(MOST + 1)).map(|_| r.str().filter(|id| super::valid_id(id))).collect::<Option<Vec<_>>>()?;
        (1..=MOST).contains(&n).then_some(Self { root, rows })
    }
}

/// `COLOR` as a group keeps it, where it is one or none.
fn color_ok(color: &str) -> bool {
    color.is_empty() || COLORS.contains(&color)
}

impl Order {
    /// The order of a list as it was told: its workspaces, each with the
    /// project it is of, and its groups.
    pub fn of_list<'a>(rows: impl Iterator<Item = (&'a str, &'a str)>, groups: impl Iterator<Item = Told>) -> Self {
        let mut alone = Self::default();
        let mut at = BTreeMap::new();
        for (id, root) in rows {
            let at = *at.entry(root).or_insert(alone.0.len());
            if at == alone.0.len() {
                alone.0.push(Top::Project(Project { root: root.to_owned(), rows: Vec::new() }));
            }
            alone.0[at].projects_mut()[0].rows.push(id.to_owned());
        }
        // A group stands where the first of its projects does.
        for told in groups {
            let places: Vec<_> = told.projects.iter().filter_map(|root| at.get(root.as_str()).copied()).filter(|&at| matches!(&alone.0[at], Top::Project(_))).collect();
            let Some(&first) = places.iter().min() else { continue };
            let projects = places.iter().map(|&at| alone.lift((at, None))).collect();
            alone.0[first] = Top::Group(Group { id: told.id, name: told.name, color: told.color, projects });
        }
        alone.settle();
        alone
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.tag(VERSION).u32(self.0.len() as u32);
        for top in &self.0 {
            match top {
                Top::Project(project) => project.write(w.u32(0)),
                Top::Group(group) => {
                    w.u32(1).str(&group.id).str(&group.name).str(&group.color).u32(group.projects.len() as u32);
                    group.projects.iter().for_each(|project| project.write(&mut w));
                }
            }
        }
        w.finish()
    }

    /// None where it does not read, or names something twice: it is then
    /// neither followed nor written over.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader(bytes);
        if r.u32()? as usize != r.0.len() || r.u8()? != VERSION {
            return None;
        }
        let n = r.u32().filter(|&n| n as usize <= MOST)?;
        let mut tops = Vec::new();
        for _ in 0..n {
            tops.push(match r.u32()? {
                0 => Top::Project(Project::read(&mut r)?),
                1 => {
                    let (id, name, color) = (r.str()?, r.str()?, r.str()?);
                    let n = r.u32().filter(|n| (1..=MOST).contains(&(*n as usize)))?;
                    let projects = (0..n).map(|_| Project::read(&mut r)).collect::<Option<_>>()?;
                    if !super::valid_id(&id) || !super::valid_title(&name) || !color_ok(&color) {
                        return None;
                    }
                    Top::Group(Group { id, name, color, projects })
                }
                _ => return None,
            });
        }
        let order = Self(tops);
        let mut seen = BTreeSet::new();
        let once = order.projects().all(|project| seen.insert(project.root.as_str()) && project.rows.iter().all(|id| seen.insert(id)))
            && order.groups().all(|group| seen.insert(&group.id));
        (r.0.is_empty() && once).then_some(order)
    }

    fn projects(&self) -> impl Iterator<Item = &Project> {
        self.0.iter().flat_map(Top::projects)
    }

    fn groups(&self) -> impl Iterator<Item = &Group> {
        self.0.iter().filter_map(|top| if let Top::Group(group) = top { Some(group) } else { None })
    }

    /// The groups in the order they stand in.
    pub fn told(&self) -> Vec<Told> {
        let projects = |group: &Group| group.projects.iter().map(|project| project.root.clone()).collect();
        self.groups().map(|group| Told { id: group.id.clone(), name: group.name.clone(), color: group.color.clone(), projects: projects(group) }).collect()
    }

    /// Each project by its folder, with the ids of its workspaces.
    pub fn by_project(&self) -> impl Iterator<Item = (&str, &[String])> {
        self.projects().map(|project| (project.root.as_str(), project.rows.as_slice()))
    }

    /// Every workspace by its id, with the project it was of when that was
    /// last looked at.
    pub fn rows(&self) -> impl Iterator<Item = (&str, &str)> {
        self.projects().flat_map(|project| project.rows.iter().map(|id| (id.as_str(), project.root.as_str())))
    }

    /// Follows the catalog, whose workspaces are `rows`, each with the
    /// project it is of. What left it goes; a new workspace comes last in
    /// its project, and a new project last of all, in no group.
    pub fn follow(&mut self, rows: &[(&str, String)]) {
        let of: BTreeMap<&str, &str> = rows.iter().map(|(id, root)| (*id, root.as_str())).collect();
        let mut known = BTreeSet::new();
        for project in self.0.iter_mut().flat_map(Top::projects_mut) {
            project.rows.retain(|id| of.get(id.as_str()) == Some(&project.root.as_str()) && known.insert(id.clone()));
        }
        // One that left and came back meanwhile is a new one.
        self.settle();
        for (id, root) in rows.iter().filter(|(id, _)| !known.contains(*id)) {
            let id = (*id).to_owned();
            match self.0.iter_mut().flat_map(Top::projects_mut).find(|project| project.root == *root) {
                Some(project) => project.rows.push(id),
                None => self.0.push(Top::Project(Project { root: root.clone(), rows: vec![id] })),
            }
        }
    }

    /// Changes it as the words of a command of this part say, `id` being a
    /// new group's; none for words that are none of its commands.
    pub fn change(&mut self, words: &[&str], id: &str) -> Option<Result<(), String>> {
        Some(match words {
            ["order", what, side @ ("before" | "after"), other] => self.place(what, *side == "after", other).map_err(Into::into),
            ["groups", "new", name, projects @ ..] if !projects.is_empty() => self.make(id, name, projects).map_err(Into::into),
            ["groups", "put", project, group] => self.put(project, (*group != "none").then_some(*group)).map_err(Into::into),
            ["groups", "rename", group, name] => self.rename(group, name).map_err(Into::into),
            ["groups", "color", group, color] => self.recolor(group, color),
            ["groups", "apart", group] => self.apart(group).map_err(Into::into),
            _ => return None,
        })
    }

    /// What nothing is left of goes: a project without a workspace, a
    /// group without a project.
    fn settle(&mut self) {
        self.0.retain_mut(|top| match top {
            Top::Project(project) => !project.rows.is_empty(),
            Top::Group(group) => {
                group.projects.retain(|project| !project.rows.is_empty());
                !group.projects.is_empty()
            }
        });
    }

    /// Where a project stands: in the list, and in its group if it has one.
    fn at(&self, root: &str) -> Result<(usize, Option<usize>), &'static str> {
        let find = |(top, one): (usize, &Top)| {
            let within = one.projects().iter().position(|project| project.root == root)?;
            Some((top, matches!(one, Top::Group(_)).then_some(within)))
        };
        self.0.iter().enumerate().find_map(find).ok_or(super::leaving::NOT_THERE)
    }

    fn group_at(&self, id: &str) -> Option<usize> {
        self.0.iter().position(|top| matches!(top, Top::Group(group) if group.id == id))
    }

    fn group(&mut self, id: &str) -> Result<&mut Group, &'static str> {
        let found = self.0.iter_mut().find_map(|top| match top {
            Top::Group(group) if group.id == id => Some(group),
            _ => None,
        });
        found.ok_or(NO_GROUP)
    }

    /// Takes a project from its place, which stays as one without a
    /// workspace: every other place is what it was until `settle`.
    fn lift(&mut self, (top, within): (usize, Option<usize>)) -> Project {
        std::mem::take(&mut self.0[top].projects_mut()[within.unwrap_or(0)])
    }

    /// Puts a project, a group or a workspace right before or `after`
    /// another. A project beside one of a group goes into that group, and
    /// beside a group stands in none; a group stands beside another's, and
    /// a workspace among those of its project.
    pub fn place(&mut self, what: &str, after: bool, other: &str) -> Result<(), &'static str> {
        let past = usize::from(after);
        if what.starts_with('/') {
            let from = self.at(what)?;
            let to = match self.group_at(other) {
                Some(top) => (top, None),
                None => self.at(other)?,
            };
            if from != to {
                let project = self.lift(from);
                match (&mut self.0[to.0], to.1) {
                    (Top::Group(group), Some(within)) => group.projects.insert(within + past, project),
                    _ => self.0.insert(to.0 + past, Top::Project(project)),
                }
            }
        } else if let Some(from) = self.group_at(what) {
            let to = match self.group_at(other) {
                Some(top) => top,
                None if other.starts_with('/') => self.at(other)?.0,
                None => return Err(NO_GROUP),
            };
            if from != to {
                let group = std::mem::replace(&mut self.0[from], Top::Project(Project::default()));
                self.0.insert(to + past, group);
            }
        } else {
            let project = self.0.iter_mut().flat_map(Top::projects_mut).find(|project| project.rows.iter().any(|id| id == what)).ok_or(NO_WORKSPACE)?;
            if what != other {
                if !project.rows.iter().any(|id| id == other) {
                    return Err(OTHER_PROJECT);
                }
                project.rows.retain(|id| id != what);
                let to = project.rows.iter().position(|id| id == other).unwrap_or_default();
                project.rows.insert(to + past, what.to_owned());
            }
        }
        self.settle();
        Ok(())
    }

    /// A group's name as it is kept, where it can be: another group than
    /// `except` may not have it.
    fn name_ok(&self, name: &str, except: &str) -> Result<String, &'static str> {
        let name = name.trim();
        if name.is_empty() {
            return Err(NAMELESS);
        }
        if !super::valid_title(name) {
            return Err(NAME_LONG);
        }
        if self.groups().any(|group| group.id != except && group.name.to_lowercase() == name.to_lowercase()) {
            return Err(NAME_TAKEN);
        }
        Ok(name.to_owned())
    }

    /// The first of "New Group", "New Group 2" and so on that no group is
    /// called.
    pub fn free_name(&self) -> String {
        let names = std::iter::once(NEW.to_owned()).chain((2..).map(|n| format!("{NEW} {n}")));
        names.into_iter().find(|name| self.name_ok(name, "").is_ok()).unwrap_or_default()
    }

    /// A new group of these projects, in the order they are named, where
    /// the first of them stands; beside its group, where that has one. It
    /// has a colour no other group has, while there is one.
    pub fn make(&mut self, id: &str, name: &str, roots: &[&str]) -> Result<(), &'static str> {
        let name = self.name_ok(name, "")?;
        let mut places = Vec::new();
        for root in roots {
            let at = self.at(root)?;
            if !places.contains(&at) {
                places.push(at);
            }
        }
        let &(top, within) = places.first().ok_or(super::leaving::NOT_THERE)?;
        let projects = places.into_iter().map(|at| self.lift(at)).collect();
        // One whose last project is lifted out goes, and its colour is free.
        let stands = |group: &&Group| group.projects.iter().any(|project| !project.rows.is_empty());
        let color = COLORS.into_iter().min_by_key(|color| self.groups().filter(stands).filter(|group| group.color == *color).count()).unwrap_or_default();
        self.0.insert(top + usize::from(within.is_some()), Top::Group(Group { id: id.to_owned(), name, color: color.to_owned(), projects }));
        self.settle();
        Ok(())
    }

    /// Puts a project into a group, as its last, or into none: it then
    /// stands right after the one it was in.
    pub fn put(&mut self, root: &str, group: Option<&str>) -> Result<(), &'static str> {
        let from = self.at(root)?;
        match group {
            Some(id) => {
                let to = self.group_at(id).ok_or(NO_GROUP)?;
                if from.0 != to {
                    let project = self.lift(from);
                    self.group(id)?.projects.push(project);
                }
            }
            None if from.1.is_some() => {
                let project = self.lift(from);
                self.0.insert(from.0 + 1, Top::Project(project));
            }
            None => {}
        }
        self.settle();
        Ok(())
    }

    pub fn rename(&mut self, id: &str, name: &str) -> Result<(), &'static str> {
        self.group(id)?;
        let name = self.name_ok(name, id)?;
        self.group(id)?.name = name;
        Ok(())
    }

    /// Gives a group another colour, or none.
    pub fn recolor(&mut self, id: &str, color: &str) -> Result<(), String> {
        let color = if color == "none" { "" } else { color };
        if !color_ok(color) {
            return Err(format!("A group’s colour is one of {}, or none.", COLORS.join(", ")));
        }
        color.clone_into(&mut self.group(id)?.color);
        Ok(())
    }

    /// The group goes, and its projects stand where they stood.
    pub fn apart(&mut self, id: &str) -> Result<(), &'static str> {
        let at = self.group_at(id).ok_or(NO_GROUP)?;
        let Top::Group(group) = self.0.remove(at) else { return Err(NO_GROUP) };
        self.0.splice(at..at, group.projects.into_iter().map(Top::Project));
        Ok(())
    }

    /// A project's folder is another one now: it stays where it stands,
    /// with what is of the new folder already.
    pub fn moved(&mut self, from: &str, to: &str) {
        let Ok(old) = self.at(from) else { return };
        let there = self.at(to).map(|at| self.lift(at)).unwrap_or_default();
        let project = &mut self.0[old.0].projects_mut()[old.1.unwrap_or(0)];
        to.clone_into(&mut project.root);
        project.rows.extend(there.rows);
        self.settle();
    }
}

/// Which words of a command of this part may name a project, by its
/// folder; none for a command that is not of this part.
pub(super) fn named(args: &[&str]) -> Option<Vec<usize>> {
    match args {
        ["order", _, "before" | "after", _] => Some(vec![1, 3]),
        ["groups", "new", _, _, ..] => Some((3..args.len()).collect()),
        ["groups", "put", _, _] => Some(vec![2]),
        ["groups", "rename" | "color", _, _] | ["groups", "apart", _] => Some(vec![]),
        _ => None,
    }
}

/// How this part's commands go, for `args` that begin with one of its words
/// and go on in no way it knows.
pub(super) fn usage(args: &[&str]) -> Option<&'static str> {
    (matches!(args.first(), Some(&("order" | "groups"))) && named(args).is_none()).then_some(USAGE)
}

/// Whether a word typed for a project, a group or a workspace is a folder
/// named from the current one.
pub(super) fn from_here(word: &str) -> bool {
    !word.starts_with('/') && !super::valid_id(word)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u32) -> String {
        format!("{n:032x}")
    }

    /// An order of `/a`, `/b` and so on, with a workspace each: `/a` has
    /// number 1.
    fn of(count: u32) -> Order {
        let mut order = Order::default();
        let ids: Vec<_> = (1..=count).map(id).collect();
        let rows: Vec<_> = ids.iter().zip('a'..).map(|(id, name)| (id.as_str(), format!("/{name}"))).collect();
        order.follow(&rows);
        order
    }

    /// What stands in it: `a [Work b c] d`.
    fn says(order: &Order) -> String {
        let name = |project: &Project| project.root.trim_start_matches('/').to_owned();
        let one = |top: &Top| match top {
            Top::Project(project) => name(project),
            Top::Group(group) => format!("[{} {}]", group.name, group.projects.iter().map(name).collect::<Vec<_>>().join(" ")),
        };
        order.0.iter().map(one).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn a_project_moves_among_the_projects_into_a_group_and_out_of_it_by_what_it_is_put_beside() {
        let mut order = of(5);
        order.place("/e", false, "/a").unwrap();
        assert_eq!(says(&order), "e a b c d");
        order.place("/a", true, "/b").unwrap();
        assert_eq!(says(&order), "e b a c d");
        // Beside itself it stays, and beside its neighbour too.
        order.place("/a", true, "/a").unwrap();
        order.place("/a", true, "/b").unwrap();
        assert_eq!(says(&order), "e b a c d");
        order.make(&id(90), " Work ", &["/b", "/c"]).unwrap();
        assert_eq!(says(&order), "e [Work b c] a d");
        // Beside one of a group it goes in; beside the group it stands
        // alone, one that was in it too.
        order.place("/d", false, "/c").unwrap();
        assert_eq!(says(&order), "e [Work b d c] a");
        order.place("/b", false, &id(90)).unwrap();
        assert_eq!(says(&order), "e b [Work d c] a");
        order.place("/c", true, &id(90)).unwrap();
        assert_eq!(says(&order), "e b [Work d] c a");
        // The last one that leaves takes the group with it.
        order.place("/d", true, &id(90)).unwrap();
        assert_eq!(says(&order), "e b d c a");
        assert_eq!(order.place("/gone", true, "/a"), Err(super::super::leaving::NOT_THERE));
        assert_eq!(order.place("/a", true, "/gone"), Err(super::super::leaving::NOT_THERE));
        assert_eq!(says(&order), "e b d c a");
    }

    #[test]
    fn a_group_moves_as_a_project_does_and_never_into_another() {
        let mut order = of(6);
        order.make(&id(90), "Work", &["/a", "/b"]).unwrap();
        order.make(&id(91), "Side", &["/d", "/e"]).unwrap();
        assert_eq!(says(&order), "[Work a b] c [Side d e] f");
        order.place(&id(90), true, "/f").unwrap();
        assert_eq!(says(&order), "c [Side d e] f [Work a b]");
        order.place(&id(90), false, "/e").unwrap();
        assert_eq!(says(&order), "c [Work a b] [Side d e] f");
        order.place(&id(90), true, &id(91)).unwrap();
        assert_eq!(says(&order), "c [Side d e] [Work a b] f");
        // Beside one of its own it stays.
        order.place(&id(90), false, "/b").unwrap();
        assert_eq!(says(&order), "c [Side d e] [Work a b] f");
        assert_eq!(order.place(&id(90), false, &id(7)), Err(NO_GROUP));
    }

    #[test]
    fn a_new_group_stands_where_its_first_project_did_with_the_others_after_it() {
        let mut order = of(5);
        order.make(&id(90), "Work", &["/d", "/b", "/d"]).unwrap();
        assert_eq!(says(&order), "a c [Work d b] e");
        // Of one that is in a group already, beside that group.
        order.make(&id(91), "Side", &["/d", "/e"]).unwrap();
        assert_eq!(says(&order), "a c [Work b] [Side d e]");
        // Of the only one of its group, in that group's place.
        order.make(&id(92), "Trials", &["/b"]).unwrap();
        assert_eq!(says(&order), "a c [Trials b] [Side d e]");
        // Each has a colour of its own, while there is one.
        let colors: Vec<_> = order.told().into_iter().map(|group| group.color).collect();
        assert_eq!(colors, ["blue", "orange"]);
        for (n, root) in ["/a", "/c", "/d", "/e"].into_iter().enumerate() {
            order.make(&id(100 + n as u32), &format!("G{n}"), &[root]).unwrap();
        }
        let colors: BTreeSet<_> = order.told().into_iter().map(|group| group.color).collect();
        assert_eq!(colors.len(), 5);
        assert_eq!(order.make(&id(99), "More", &["/gone"]), Err(super::super::leaving::NOT_THERE));
        assert_eq!(order.make(&id(99), "More", &[]), Err(super::super::leaving::NOT_THERE));
    }

    #[test]
    fn a_groups_name_is_its_own_and_its_colour_one_of_the_marks_or_none() {
        let mut order = of(3);
        order.make(&id(90), "Work", &["/a"]).unwrap();
        order.make(&id(91), "Side work", &["/b"]).unwrap();
        for (name, why) in [("", NAMELESS), ("  ", NAMELESS), ("side WORK", NAME_TAKEN), ("a\nb", NAME_LONG)] {
            assert_eq!(order.rename(&id(90), name), Err(why), "{name:?}");
            assert_eq!(order.make(&id(92), name, &["/c"]), Err(why), "{name:?}");
        }
        assert_eq!(order.rename(&id(90), &"x".repeat(513)), Err(NAME_LONG));
        // Its own name in other letters is no other group's.
        order.rename(&id(90), "work").unwrap();
        assert_eq!(says(&order), "[work a] [Side work b] c");
        assert_eq!(order.rename(&id(7), "Trials"), Err(NO_GROUP));
        order.recolor(&id(90), "pink").unwrap();
        assert_eq!(order.told()[0].color, "pink");
        order.recolor(&id(90), "none").unwrap();
        assert_eq!(order.told()[0].color, "");
        assert!(order.recolor(&id(90), "mauve").unwrap_err().starts_with("A group’s colour is one of blue, orange,"));
        assert_eq!(order.recolor(&id(7), "blue"), Err(NO_GROUP.to_owned()));
    }

    #[test]
    fn one_taken_out_stands_after_its_group_and_a_group_taken_apart_leaves_them_where_they_are() {
        let mut order = of(5);
        order.make(&id(90), "Work", &["/b", "/c", "/d"]).unwrap();
        order.put("/b", None).unwrap();
        assert_eq!(says(&order), "a [Work c d] b e");
        // One in no group stays, and so does one that is in it already.
        order.put("/e", None).unwrap();
        order.put("/c", Some(&id(90))).unwrap();
        assert_eq!(says(&order), "a [Work c d] b e");
        order.put("/a", Some(&id(90))).unwrap();
        assert_eq!(says(&order), "[Work c d a] b e");
        assert_eq!(order.put("/b", Some(&id(7))), Err(NO_GROUP));
        order.apart(&id(90)).unwrap();
        assert_eq!(says(&order), "c d a b e");
        assert_eq!(order.apart(&id(90)), Err(NO_GROUP));
        order.make(&id(90), "Work", &["/c"]).unwrap();
        order.put("/c", None).unwrap();
        assert_eq!(says(&order), "c d a b e");
    }

    #[test]
    fn a_workspace_moves_among_those_of_its_project_alone() {
        let mut order = Order::default();
        let ids: Vec<_> = (1..=5).map(id).collect();
        let of = |n: usize| if n < 3 { "/a" } else { "/b" }.to_owned();
        let rows: Vec<_> = ids.iter().enumerate().map(|(n, id)| (id.as_str(), of(n))).collect();
        order.follow(&rows);
        order.place(&ids[2], false, &ids[1]).unwrap();
        let listed = |order: &Order| order.rows().map(|(id, _)| ids.iter().position(|known| known == id).unwrap() + 1).collect::<Vec<_>>();
        assert_eq!(listed(&order), [1, 3, 2, 4, 5]);
        order.place(&ids[2], true, &ids[1]).unwrap();
        order.place(&ids[2], true, &ids[2]).unwrap();
        assert_eq!(listed(&order), [1, 2, 3, 4, 5]);
        assert_eq!(order.place(&ids[2], true, &ids[3]), Err(OTHER_PROJECT));
        assert_eq!(order.place(&ids[2], true, "/b"), Err(OTHER_PROJECT));
        assert_eq!(order.place(&id(9), true, &ids[1]), Err(NO_WORKSPACE));
    }

    #[test]
    fn it_follows_the_catalog_and_what_comes_back_comes_last_in_no_group() {
        let mut order = of(3);
        order.make(&id(90), "Work", &["/a", "/b"]).unwrap();
        let ids: Vec<_> = (1..=9).map(id).collect();
        let row = |n: usize, root: &str| (ids[n - 1].as_str(), root.to_owned());
        // A second workspace of a project, and a new project.
        order.follow(&[row(1, "/a"), row(2, "/b"), row(3, "/c"), row(4, "/d"), row(5, "/a")]);
        assert_eq!(says(&order), "[Work a b] c d");
        assert_eq!(order.rows().find(|(id, _)| *id == ids[4]), Some((ids[4].as_str(), "/a")));
        // Removed and added again, under an id of its own.
        order.follow(&[row(2, "/b"), row(3, "/c"), row(4, "/d")]);
        assert_eq!(says(&order), "[Work b] c d");
        order.follow(&[row(2, "/b"), row(3, "/c"), row(4, "/d"), row(6, "/a")]);
        assert_eq!(says(&order), "[Work b] c d a");
        order.follow(&[row(3, "/c"), row(4, "/d"), row(6, "/a")]);
        assert_eq!((says(&order).as_str(), order.told().len()), ("c d a", 0));
        // A checkout that is of another project now goes there.
        order.follow(&[row(3, "/c"), row(4, "/a"), row(6, "/a")]);
        assert_eq!(says(&order), "c a");
        assert_eq!(order.rows().map(|(id, _)| id).collect::<Vec<_>>(), [&ids[2], &ids[5], &ids[3]]);
        // Moved to another folder it keeps its place and its group.
        order.make(&id(90), "Work", &["/c"]).unwrap();
        order.follow(&[row(3, "/c"), row(4, "/a"), row(6, "/a"), row(7, "/new")]);
        order.moved("/c", "/new");
        order.follow(&[row(4, "/a"), row(6, "/a"), row(7, "/new")]);
        assert_eq!(says(&order), "[Work new] a");
        order.moved("/none", "/a");
        assert_eq!(says(&order), "[Work new] a");
    }

    #[test]
    fn it_reads_back_as_it_was_written_and_nothing_else_reads_as_one() {
        let mut order = of(4);
        order.make(&id(90), "Yan işler", &["/b", "/d"]).unwrap();
        order.recolor(&id(90), "none").unwrap();
        let bytes = order.encode();
        assert_eq!(Order::decode(&bytes), Some(order.clone()));
        assert_eq!(Order::decode(&Order::default().encode()), Some(Order::default()));
        for cut in 0..bytes.len() {
            assert_eq!(Order::decode(&bytes[..cut]), None, "{cut}");
        }
        let mut later = bytes.clone();
        later[4] = VERSION + 1;
        assert_eq!(Order::decode(&later), None);
        // The same project, workspace or group twice.
        let twice = |change: &dyn Fn(&mut Order)| {
            let mut order = order.clone();
            change(&mut order);
            Order::decode(&order.encode())
        };
        assert_eq!(twice(&|order| order.0.push(order.0[0].clone())), None);
        assert_eq!(twice(&|order| order.0.push(Top::Project(Project { root: "/z".into(), rows: vec![id(1)] }))), None);
        assert_eq!(twice(&|order| order.0.push(Top::Project(Project { root: "relative".into(), rows: vec![id(8)] }))), None);
        assert_eq!(twice(&|order| order.0.push(Top::Project(Project { root: "/z".into(), rows: vec![] }))), None);
    }

    #[test]
    fn the_order_of_a_list_as_it_was_told_changes_as_the_kept_one_does() {
        let mut kept = of(5);
        let told = |order: &Order| Order::of_list(order.rows(), order.told().into_iter());
        assert_eq!(told(&kept), kept);
        let ids = [id(90), id(91)];
        for (words, new) in [
            (vec!["groups", "new", "Work", "/b", "/d"], 0),
            (vec!["order", "/a", "after", "/d"], 0),
            (vec!["groups", "new", "Side", "/e"], 1),
            (vec!["order", &ids[1], "before", &ids[0]], 0),
            (vec!["groups", "put", "/b", "none"], 0),
            (vec!["groups", "rename", &ids[0], "Trials"], 0),
            (vec!["groups", "color", &ids[0], "none"], 0),
        ] {
            let mut shown = told(&kept);
            assert_eq!(shown.change(&words, &ids[new]), Some(Ok(())), "{words:?}");
            assert_eq!(kept.change(&words, &ids[new]), Some(Ok(())), "{words:?}");
            assert_eq!(shown, kept, "{words:?}");
            assert_eq!(told(&kept), kept, "{words:?}");
        }
        assert_eq!(says(&kept), "[Side e] [Trials d a] b c");
        // A list of a computer that tells a group of projects that stand
        // apart, or that are not there, still has each project once.
        let apart = Told { id: id(92), name: "Odd".into(), color: String::new(), projects: vec!["/c".into(), "/gone".into(), "/a".into()] };
        let twice = Told { id: id(93), name: "Twice".into(), color: String::new(), projects: vec!["/a".into()] };
        let odd = Order::of_list([("1", "/a"), ("2", "/b"), ("3", "/c")].into_iter(), [apart, twice].into_iter());
        assert_eq!(says(&odd), "[Odd c a] b");
        assert_eq!(kept.change(&["order", "/a", "beside", "/b"], ""), None);
        assert_eq!(kept.change(&["groups", "rename", &ids[0], " "], ""), Some(Err(NAMELESS.to_owned())));
    }

    #[test]
    fn a_group_nobody_named_yet_has_a_name_no_other_has() {
        let mut order = of(3);
        assert_eq!(order.free_name(), "New Group");
        order.make(&id(90), "new group", &["/a"]).unwrap();
        assert_eq!(order.free_name(), "New Group 2");
        order.make(&id(91), "New Group 2", &["/b"]).unwrap();
        order.rename(&id(90), "Work").unwrap();
        assert_eq!(order.free_name(), "New Group");
    }

    #[test]
    fn the_words_that_name_a_project_are_known_in_every_command() {
        assert_eq!(named(&["order", "/a", "before", "/b"]), Some(vec![1, 3]));
        assert_eq!(named(&["groups", "new", "Work", "/a", "/b"]), Some(vec![3, 4]));
        assert_eq!(named(&["groups", "put", "/a", "none"]), Some(vec![2]));
        assert_eq!(named(&["groups", "apart", "x"]), Some(vec![]));
        for other in [&["order", "/a", "beside", "/b"][..], &["groups"], &["groups", "new", "Work"], &["list"]] {
            assert_eq!(named(other), None, "{other:?}");
        }
    }
}

//! The order a person once gave the list by hand. Projects and their
//! workspaces could be moved in it, and projects put in groups; now every
//! window and phone orders its list by itself, by when the person last wrote
//! (ADR-0057). What was arranged still stands, for the listing and for all
//! that goes by it: what is added to the catalog comes last in it, what
//! leaves the catalog leaves it, and nothing else changes it. The projects of
//! a group stand where the group did, one after the other.
//!
//! The Core is its only writer and keeps it in a file of its own beside the
//! catalog, which an earlier Moonship reads too. Where nothing was ever moved
//! there is none, and projects stand as they were added.
use super::catalog::{path_ok, text};
use crate::wire::{Reader, Writer};
use std::collections::{BTreeMap, BTreeSet};

const VERSION: u8 = 1;
/// What stands in the file: a project, or a group that was made of some.
const PROJECT: u32 = 0;
const GROUP: u32 = 1;

/// Every project of the catalog with its workspaces, each once.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Order(Vec<Project>);

/// One without a workspace is none: it goes at the end of every change.
#[derive(Clone, Debug, PartialEq)]
struct Project {
    /// Its folder, by which the list knows it.
    root: String,
    /// The ids of its workspaces.
    rows: Vec<String>,
}

impl Project {
    fn write(&self, w: &mut Writer) {
        w.str(&self.root).u32(self.rows.len() as u32);
        for id in &self.rows {
            w.str(id);
        }
    }
}

impl Order {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.tag(VERSION).u32(self.0.len() as u32);
        self.0.iter().for_each(|project| project.write(w.u32(PROJECT)));
        w.finish()
    }

    /// None where it ends before it has said all, or is of another version: it
    /// is then neither followed nor written over. What can be no project or no
    /// workspace, or stood there before, is left out and costs nothing else:
    /// the catalog's rows come back into it as new ones.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader(bytes);
        if r.u32()? as usize != r.0.len() || r.u8()? != VERSION {
            return None;
        }
        let (mut projects, mut roots, mut ids) = (Vec::new(), BTreeSet::new(), BTreeSet::new());
        for _ in 0..r.u32()? {
            let many = match r.u32()? {
                PROJECT => 1,
                GROUP => {
                    let (_id, _name, _color) = (r.bytes()?, r.bytes()?, r.bytes()?);
                    r.u32()?
                }
                _ => return None,
            };
            for _ in 0..many {
                let root = text(r.bytes()?).filter(|root| path_ok(root) && roots.insert(root.clone()));
                let mut rows = Vec::new();
                for _ in 0..r.u32()? {
                    let id = text(r.bytes()?).filter(|id| super::valid_id(id));
                    rows.extend(id.filter(|id| root.is_some() && ids.insert(id.clone())));
                }
                projects.extend(root.filter(|_| !rows.is_empty()).map(|root| Project { root, rows }));
            }
        }
        r.0.is_empty().then_some(Self(projects))
    }

    /// Each project by its folder, with the ids of its workspaces.
    pub fn by_project(&self) -> impl Iterator<Item = (&str, &[String])> {
        self.0.iter().map(|project| (project.root.as_str(), project.rows.as_slice()))
    }

    /// Every workspace by its id, with the project it was of when that was
    /// last looked at.
    pub fn rows(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().flat_map(|project| project.rows.iter().map(|id| (id.as_str(), project.root.as_str())))
    }

    /// Follows the catalog, whose workspaces are `rows`, each with the
    /// project it is of. What left it goes; a new workspace comes last in
    /// its project, and a new project last of all.
    pub fn follow(&mut self, rows: &[(&str, String)]) {
        let of: BTreeMap<&str, &str> = rows.iter().map(|(id, root)| (*id, root.as_str())).collect();
        let mut known = BTreeSet::new();
        for project in &mut self.0 {
            project.rows.retain(|id| of.get(id.as_str()) == Some(&project.root.as_str()) && known.insert(id.clone()));
        }
        // One that left and came back meanwhile is a new one.
        self.settle();
        for (id, root) in rows.iter().filter(|(id, _)| !known.contains(*id)) {
            let id = (*id).to_owned();
            match self.0.iter_mut().find(|project| project.root == *root) {
                Some(project) => project.rows.push(id),
                None => self.0.push(Project { root: root.clone(), rows: vec![id] }),
            }
        }
    }

    /// A project's folder is another one now: it stays where it stands, with
    /// what is of the new folder already.
    pub fn moved(&mut self, from: &str, to: &str) {
        let at = |root: &str| self.0.iter().position(|project| project.root == root);
        let (Some(old), there) = (at(from), at(to)) else { return };
        let more = there.map(|there| std::mem::take(&mut self.0[there].rows)).unwrap_or_default();
        to.clone_into(&mut self.0[old].root);
        self.0[old].rows.extend(more);
        self.settle();
    }

    fn settle(&mut self) {
        self.0.retain(|project| !project.rows.is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u32) -> String {
        format!("{n:032x}")
    }

    fn of(projects: &[(&str, &[u32])]) -> Order {
        Order(projects.iter().map(|(root, rows)| Project { root: (*root).into(), rows: rows.iter().map(|n| id(*n)).collect() }).collect())
    }

    /// Its projects and the numbers of their workspaces: `/a 1 5, /b 2`.
    fn says(order: &Order) -> String {
        let number = |id: &String| u32::from_str_radix(id, 16).unwrap().to_string();
        let one = |(root, rows): (&str, &[String])| format!("{root} {}", rows.iter().map(number).collect::<Vec<_>>().join(" "));
        order.by_project().map(one).collect::<Vec<_>>().join(", ")
    }

    #[test]
    fn it_follows_the_catalog_and_what_comes_back_comes_last() {
        let mut order = of(&[("/b", &[2]), ("/a", &[1]), ("/c", &[3])]);
        let ids: Vec<_> = (0..9).map(id).collect();
        let row = |n: usize, root: &str| (ids[n].as_str(), root.to_owned());
        // A second workspace of a project, and a new project.
        order.follow(&[row(1, "/a"), row(2, "/b"), row(3, "/c"), row(4, "/d"), row(5, "/a")]);
        assert_eq!(says(&order), "/b 2, /a 1 5, /c 3, /d 4");
        assert_eq!(order.rows().last(), Some((ids[4].as_str(), "/d")));
        // Removed and added again, under an id of its own.
        order.follow(&[row(2, "/b"), row(3, "/c"), row(4, "/d")]);
        order.follow(&[row(2, "/b"), row(3, "/c"), row(4, "/d"), row(6, "/a")]);
        assert_eq!(says(&order), "/b 2, /c 3, /d 4, /a 6");
        // A checkout that is of another project now goes there.
        order.follow(&[row(3, "/c"), row(4, "/a"), row(6, "/a")]);
        assert_eq!(says(&order), "/c 3, /a 6 4");
        // Moved to another folder it keeps its place, with what is there.
        order.follow(&[row(3, "/c"), row(4, "/a"), row(6, "/a"), row(7, "/new")]);
        order.moved("/c", "/new");
        assert_eq!(says(&order), "/new 3 7, /a 6 4");
        order.moved("/none", "/a");
        assert_eq!(says(&order), "/new 3 7, /a 6 4");
    }

    #[test]
    fn it_reads_back_as_it_was_written_and_what_can_be_none_costs_no_other() {
        let order = of(&[("/work/yan işler", &[2, 4]), ("/work/orbit", &[1])]);
        let bytes = order.encode();
        assert_eq!(Order::decode(&bytes), Some(order.clone()));
        assert_eq!(Order::decode(&Order::default().encode()), Some(Order::default()));
        for cut in 0..bytes.len() {
            assert_eq!(Order::decode(&bytes[..cut]), None, "{cut}");
        }
        let mut later = bytes.clone();
        later[4] = VERSION + 1;
        assert_eq!(Order::decode(&later), None);
        // The same project or workspace twice, or what is no project, is left
        // out, wherever it stands, and no other for it.
        for more in [("/work/orbit", &[7][..]), ("/z", &[1]), ("relative", &[8]), ("/work\nx", &[8]), ("/z", &[])] {
            let mut last = order.clone();
            last.0.extend(of(&[more]).0);
            assert_eq!(Order::decode(&last.encode()), Some(order.clone()), "{more:?}");
        }
        let mut odd = of(&[("relative", &[9]), ("/new", &[5, 6])]);
        odd.0[1].rows.insert(1, "no id".into());
        odd.0.extend(order.0);
        assert_eq!(says(&Order::decode(&odd.encode()).unwrap()), "/new 5 6, /work/yan işler 2 4, /work/orbit 1");
    }

    /// The file as it was while projects could be put in groups: they stand
    /// where their group did, and the next change writes them so.
    #[test]
    fn the_projects_of_a_group_stand_where_the_group_did() {
        let mut w = Writer::default();
        let project = |w: &mut Writer, root: &str, n: u32| {
            w.str(root).u32(1).str(&id(n));
        };
        w.tag(VERSION).u32(3);
        project(w.u32(PROJECT), "/a", 1);
        w.u32(GROUP).str(&id(90)).str("Work").str("blue").u32(2);
        project(&mut w, "/d", 4);
        project(&mut w, "/b", 2);
        project(w.u32(PROJECT), "/c", 3);
        let kept = Order::decode(&w.finish()).unwrap();
        assert_eq!(says(&kept), "/a 1, /d 4, /b 2, /c 3");
        assert_eq!(Order::decode(&kept.encode()), Some(kept));
    }
}

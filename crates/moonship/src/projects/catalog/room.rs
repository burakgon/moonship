//! A list that is full. Work in a project's own folder leaves its row behind as
//! its last tab closes: no list shows that row, and nothing in a window takes
//! it out. So whoever works a lot came to the day on which nothing new could
//! begin, for all that they had finished before. Where a place is needed the
//! oldest of these rows gives way now: with the change that needs it, and none
//! for one that fails.
use super::*;

impl Catalog {
    /// Does what may need a place in the list. What is open is in `opened`, and
    /// the rows that somebody comes back to all the same are `awaited`: where
    /// that says none, as it cannot be told now, no row gives way. Nor does one
    /// that is `named` in what is asked.
    pub fn with_room<T>(
        &mut self,
        opened: &BTreeMap<u32, String>,
        named: &[&str],
        awaited: impl FnOnce() -> Option<BTreeSet<String>>,
        mut add: impl FnMut(&mut Self, &BTreeMap<u32, String>) -> Result<T, String>,
    ) -> Result<T, String> {
        // The second time it is made in the list that is there now.
        match add(self, opened).or_else(|why| if why == ANOTHER { add(self, opened) } else { Err(why) }) {
            Err(why) if why == FULL => {
                let mut stay = awaited().ok_or(why)?;
                // What names a row that became another one comes back to that.
                stay.extend(stay.iter().filter_map(|id| self.row_now(id)).collect::<Vec<_>>());
                stay.extend(opened.values().cloned().chain(named.iter().map(|id| (*id).to_owned())));
                self.gives_way = self.closed_long_ago(&stay);
                let done = add(self, opened);
                self.gives_way.clear();
                done
            }
            done => done,
        }
    }

    /// The closed work in the projects' own folders, the oldest first, without
    /// the rows that `stay`. What a person named comes after all the others:
    /// its name is shown nowhere any more, but it is theirs. Work of which
    /// nobody knows whether its folder is a project is none of it: it may be in
    /// a worktree, where the list shows it.
    fn closed_long_ago(&self, stay: &BTreeSet<String>) -> Vec<String> {
        let projects = self.projects();
        let own = |w: &Workspace| self.known(w).map_or_else(|| projects.contains(w.folder.as_str()), |root| root == w.folder);
        let goes = |w: &&Workspace| w.additional && own(w) && !stay.contains(&w.id) && self.stands(&w.id).is_ok();
        let (named, others): (Vec<&Workspace>, Vec<_>) = self.data.workspaces.iter().filter(goes).partition(|w| self.data.given.contains(&w.id));
        others.into_iter().chain(named).map(|w| w.id.clone()).collect()
    }

    /// The two files that say `data`, the names and the list. As many rows give
    /// way for it as it takes, where any do.
    pub(super) fn fits(&self, data: &mut Data) -> Result<[Vec<u8>; 2], String> {
        // A later version may have left more rows than this one writes, which
        // is no reason to take them out.
        let most = MAX_WORKSPACES.max(self.data.workspaces.len());
        let mut way = self.gives_way.iter();
        loop {
            let files = [data.encode_names(), data.encode()];
            if data.workspaces.len() <= most && files.iter().all(|bytes| bytes.len() <= MAX_BYTES) {
                return Ok(files);
            }
            let gone = way.next().ok_or(FULL)?;
            data.workspaces.retain(|w| w.id != *gone);
            data.keep_given();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::temps::tests::{lab, opened};
    use super::*;

    type Open = BTreeMap<u32, String>;

    fn id(n: usize) -> String {
        format!("{n:032x}")
    }

    /// A project at `/work/orbit` with `many` rows in all: 0 is its own, and the
    /// others are work in its folder, closed but for what a test says.
    fn full(lab: &Path, many: usize, title: &str) -> Catalog {
        let mut catalog = opened(lab);
        let row = |n: usize| Workspace { id: id(n), folder: "/work/orbit".into(), title: if n == 0 { String::new() } else { format!("{title} {n}") }, additional: n > 0, temp: false };
        catalog.save(Data { workspaces: (0..many).map(row).collect(), given: BTreeSet::new() }).unwrap();
        known(&mut catalog);
        catalog
    }

    /// As the worker tells it that looks at the rows.
    fn known(catalog: &mut Catalog) {
        let rows: Vec<String> = catalog.data.workspaces.iter().map(|w| w.id.clone()).collect();
        catalog.seen(&rows.iter().map(|id| [id.as_str(), "/work/orbit", "/work/orbit"]).collect::<Vec<_>>());
    }

    fn add(catalog: &mut Catalog, opened: &Open, awaited: Option<&[usize]>) -> Result<String, String> {
        let awaited = awaited.map(|rows| rows.iter().map(|&n| id(n)).collect());
        catalog.with_room(opened, &[], || awaited, |catalog, _| catalog.add("/work/orbit", "New", true, Some("/work/orbit".into())))
    }

    /// Which of the first `most` rows are gone.
    fn gone(catalog: &Catalog, most: usize) -> Vec<usize> {
        (0..most).filter(|&n| !catalog.contains(&id(n))).collect()
    }

    #[test]
    fn of_closed_work_the_oldest_gives_way_and_what_a_person_named_comes_last() {
        let lab = lab("room-oldest");
        let mut catalog = full(&lab, MAX_WORKSPACES, "Work");
        // 1 is open, 2 waits to be brought back, a person named 3, and 4 is in
        // a folder of which nobody knows yet whether it is a project.
        let mut data = catalog.data.clone();
        data.give(&id(3));
        data.workspaces[4].folder = "/trees/fix".into();
        catalog.save(data).unwrap();
        catalog.roots.remove(&id(4));
        let open = Open::from([(7, id(1))]);
        for n in 5..8 {
            let new = add(&mut catalog, &open, Some(&[2])).unwrap();
            assert!(catalog.contains(&new) && catalog.data.workspaces.len() == MAX_WORKSPACES);
            assert_eq!(gone(&catalog, 10), (5..=n).collect::<Vec<_>>());
        }
        // What is asked for stays as well, and what is being deleted.
        catalog.leave(&id(9), 5);
        catalog.with_room(&open, &[&id(8)], || Some(BTreeSet::new()), |catalog, _| catalog.add("/work/orbit", "New", true, None)).unwrap();
        assert_eq!(gone(&catalog, 12), [2, 5, 6, 7]);
        // The list and its names say the same to the next Core.
        assert!(opened(&lab).data == catalog.data);
        // With nothing else left, what a person named goes after all: no
        // list shows its name either.
        let all: Vec<usize> = (0..MAX_WORKSPACES).filter(|n| *n != 3).collect();
        let (open, none) = ((1..).zip(catalog.data.workspaces.iter().filter(|w| w.id != id(3)).map(|w| w.id.clone())).collect(), Open::new());
        add(&mut catalog, &open, Some(&all)).unwrap();
        assert!(!catalog.contains(&id(3)));
        // And where nothing may go it is said, with what can be done.
        let before = catalog.data.clone();
        let open = (1..).zip(catalog.data.workspaces.iter().map(|w| w.id.clone())).collect();
        assert_eq!(add(&mut catalog, &open, Some(&[])), Err(FULL.into()));
        // Nor does any where it cannot be told who comes back to one.
        assert_eq!(add(&mut catalog, &none, None), Err(FULL.into()));
        assert!(catalog.data == before && catalog.gives_way.is_empty());
        std::fs::remove_dir_all(lab).unwrap();
    }

    #[test]
    fn nothing_gives_way_before_it_is_needed_or_for_a_change_that_fails() {
        let lab = lab("room-fails");
        let mut catalog = full(&lab, MAX_WORKSPACES - 1, "Work");
        add(&mut catalog, &Open::new(), Some(&[])).unwrap();
        assert!(gone(&catalog, MAX_WORKSPACES - 1).is_empty());
        let before = catalog.data.clone();
        // Another reason, and the disk.
        let why = catalog.with_room(&Open::new(), &[], || Some(BTreeSet::new()), |_, _| Err::<(), _>(STALE.to_owned()));
        assert_eq!(why, Err(STALE.into()));
        std::fs::create_dir(lab.join("restore.projects.writing")).unwrap();
        std::fs::remove_file(lab.join("restore.projects")).unwrap();
        std::fs::create_dir(lab.join("restore.projects")).unwrap();
        assert!(add(&mut catalog, &Open::new(), Some(&[])).is_err());
        assert!(catalog.data == before && catalog.gives_way.is_empty());
        // That a place is promised takes none yet: whoever asked makes a
        // worktree first, which can go wrong.
        let orbit = lab.canonicalize().unwrap();
        catalog.data.workspaces[0].folder = orbit.to_str().unwrap().into();
        let before = catalog.data.clone();
        let asked = catalog.with_room(&Open::new(), &[], || Some(BTreeSet::new()), |catalog, opened| catalog.creation_slot(&id(0), "/work/new", "New", None, opened));
        assert!(asked == Ok(true) && catalog.data == before);
        std::fs::remove_dir_all(lab).unwrap();
    }

    #[test]
    fn a_list_that_is_full_in_bytes_gives_way_as_well() {
        let lab = lab("room-bytes");
        // Long folders below one project, as a worktree's can be.
        let mut catalog = opened(&lab);
        let deep = format!("/work/{}", "d".repeat(3000));
        let row = |n: usize| Workspace { id: id(n), folder: if n == 0 { "/work/orbit".into() } else { deep.clone() }, title: format!("Work {n}"), additional: n > 0, temp: false };
        let many = MAX_BYTES / (3000 + 100);
        catalog.save(Data { workspaces: (0..many).map(row).collect(), given: BTreeSet::new() }).unwrap();
        for n in 1..many {
            catalog.roots.insert(id(n), deep.clone());
        }
        for _ in 0..20 {
            catalog.with_room(&Open::new(), &[], || Some(BTreeSet::new()), |catalog, _| catalog.add(&deep, "New", true, Some(deep.clone()))).unwrap();
        }
        assert!(!catalog.contains(&id(1)) && catalog.contains(&id(many - 1)) && opened(&lab).data == catalog.data);
        std::fs::remove_dir_all(lab).unwrap();
    }

    /// More rows than this version writes are read, and the first change of
    /// them is no reason to take the surplus out.
    #[test]
    fn a_longer_list_of_a_later_version_gives_one_row_for_each_new_one() {
        let lab = lab("room-later");
        let many = MAX_WORKSPACES + 500;
        let later = Data { workspaces: (0..many).map(|n| Workspace { id: id(n), folder: "/work/orbit".into(), title: if n == 0 { String::new() } else { format!("Work {n}") }, additional: n > 0, temp: false }).collect(), given: BTreeSet::new() };
        restore::write(&lab.join("restore.projects.names"), &later.encode_names()).unwrap();
        restore::write(&lab.join("restore.projects"), &later.encode()).unwrap();
        let mut catalog = opened(&lab);
        assert_eq!(catalog.data.workspaces.len(), many);
        known(&mut catalog);
        add(&mut catalog, &Open::new(), Some(&[])).unwrap();
        assert_eq!((gone(&catalog, many), catalog.data.workspaces.len()), (vec![1], many));
        let mut w = Writer::default();
        catalog.list(&Open::new()).write(w.tag(1));
        assert_eq!(Snapshot::read(&mut Reader(&w.finish()[5..])).unwrap().saved().count(), many);
        std::fs::remove_dir_all(lab).unwrap();
    }

    /// Nothing of closed work is in the file of the repositories: where that one
    /// is full, work is no way out.
    #[test]
    fn a_file_of_repositories_that_is_full_costs_no_work() {
        let lab = lab("room-repositories");
        let mut catalog = full(&lab, 20, "Work");
        let asked = std::cell::Cell::new(0);
        let why = catalog.with_room(&Open::new(), &[], || Some(BTreeSet::new()), |_, _| { asked.set(asked.get() + 1); Err::<(), _>(FULL.to_owned()) });
        assert_eq!((why, asked.get(), gone(&catalog, 20)), (Err(FULL.into()), 2, vec![]));
        std::fs::remove_dir_all(lab).unwrap();
    }
}

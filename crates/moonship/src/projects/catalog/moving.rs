//! A project's folder is somewhere else now, with all that lies in it. Every
//! file that is kept here names it by that folder, and each is a write of its
//! own. What counts is the one of the list: before it the project is where it
//! was. So it is noted first where it goes, and where a Core ends in between,
//! the next one has the rest follow.
//!
//! So it is for a project that leaves with work in its folder. That stands in
//! the file of the names, and was alone in the list, without its project, where
//! something ended between the two.
use super::super::repositories::follow;
use super::*;

/// Where a project was, and where it is.
pub(super) type Way = (String, String);

/// Said where the folder is in the list: nothing of two projects is mixed.
pub(in crate::projects) const THERE: &str = "That folder is a project in Moonship already. Remove it from Moonship first, if it is the same.";

fn file(list: &Path) -> PathBuf {
    beside(list, ".moving")
}

/// The note of who leaves, by their ids.
fn leaving(list: &Path) -> PathBuf {
    beside(list, ".leaving")
}

/// What was noted is done, or was never begun.
fn over(note: &Path) {
    if note.symlink_metadata().is_ok() {
        let _ = mend::begin(note, None);
    }
}

/// The same of who leaves with the list at `list`.
pub(super) fn all_left(list: &Path) {
    over(&leaving(list));
}

/// Takes out of `data`, which is what the list at `list` and its names say, who
/// was noted as leaving and is in the list no more: whether there was anybody.
/// As long as it has one of them, none has begun to leave.
pub(super) fn left(list: &Path, data: &mut Data) -> bool {
    let noted = read_private(&leaving(list), MAX_BYTES).ok().flatten().unwrap_or_default();
    let noted: BTreeSet<&str> = std::str::from_utf8(&noted).unwrap_or_default().lines().collect();
    let (goes, before) = (|w: &Workspace| noted.contains(w.id.as_str()), data.workspaces.len());
    if !data.workspaces.iter().any(|w| goes(w) && !w.additional) {
        data.workspaces.retain(|w| !goes(w));
    }
    data.workspaces.len() < before
}

/// Whether `data` has a project's own row in `folder`.
fn own(data: &Data, folder: &str) -> bool {
    data.workspaces.iter().any(|w| w.folder == folder && !w.additional)
}

/// What the Core before this one did not come to the end of. A way that the
/// list, whose rows are `data`, does not tell of was never gone.
pub(super) fn noted(list: &Path, data: &Data) -> Option<Way> {
    let noted = read_private(&file(list), MAX_BYTES).ok()??;
    let way = std::str::from_utf8(&noted).ok().and_then(|noted| noted.split_once('\0'));
    let way = way.filter(|(from, to)| path_ok(from) && path_ok(to) && own(data, to) && !own(data, from));
    if way.is_none() {
        over(&file(list));
    }
    way.map(|(from, to)| (from.to_owned(), to.to_owned()))
}

/// Each row that lies in the folder is in it where it is now.
pub(super) fn went(data: &mut Data, (from, to): &Way) {
    data.workspaces.iter_mut().for_each(|w| follow(&mut w.folder, from, to));
}

impl Catalog {
    /// The project at `from` is at `to` now, with all of its rows, which stay
    /// what they are. Its own one is told.
    pub fn relocate(&mut self, from: &str, to: &str) -> Result<String, String> {
        self.looks();
        let list = self.file()?.to_owned();
        // There is one note: what went before is at its end first.
        if self.goes_along() && self.moving.is_some() {
            return Err(STORAGE.into());
        }
        let way = (from.to_owned(), to.to_owned());
        let mut data = self.data.clone();
        went(&mut data, &way);
        let goes = self.data.workspaces.iter().zip(&data.workspaces).filter(|(was, is)| was.folder != is.folder && !is.additional);
        if !path_ok(to) || goes.map(|(_, is)| is.folder.as_str()).chain([to]).any(|folder| own(&self.data, folder)) {
            return Err(THERE.into());
        }
        let row = match data.workspaces.iter().find(|w| w.folder == to && !w.additional) {
            Some(row) => row.id.clone(),
            // One that only work elsewhere stood for.
            None => {
                let id = crate::consult::receipt().map_err(|_| STORAGE)?;
                data.workspaces.push(Workspace { id: id.clone(), folder: to.into(), title: String::new(), additional: false, temp: false });
                id
            }
        };
        restore::keep(&file(&list), format!("{from}\0{to}").as_bytes()).map_err(|_| STORAGE)?;
        // What does not go along at once is tried again from a second on.
        (self.moving, self.since) = (Some(way), std::time::Instant::now());
        // What of it is on the disk after all the next Core finds.
        self.save(data).inspect_err(|_| self.moving = None)?;
        self.meant(&row)?;
        Ok(row)
    }

    /// Whether it is by `data` that the list says of a project that it moved.
    pub(super) fn moves(&self, data: &Data) -> bool {
        self.moving.as_ref().is_some_and(|(_, to)| own(data, to) && !own(&self.data, to))
    }

    /// What is kept beside the list goes along with a project that moved,
    /// before anything of it is taken for left behind. What the disk does not
    /// take now goes with the next change, or a moment later by itself.
    pub(super) fn goes_along(&mut self) -> bool {
        let Some((from, to)) = self.moving.clone() else { return false };
        // A worker of an earlier version tells of each row by itself: until then
        // a project in it, with what is kept of it, is where its own row is.
        let places: BTreeSet<(&str, &str)> = self.data.places().into_iter().collect();
        let others: BTreeSet<&str> = places.iter().map(|(_, folder)| *folder).filter(|folder| *folder != from).collect();
        let stays = |root: &str| others.contains(root);
        let goes = self.roots.iter_mut().filter(|(id, root)| !stays(root) && !places.contains(&(id.as_str(), root.as_str())));
        goes.for_each(|(_, root)| follow(root, &from, &to));
        let mut all = self.repositories.moved(&from, &to, stays) & self.ports.moved(&from, &to);
        all &= self.keep_roots();
        if let Some(mut order) = self.order.take() {
            order.moved(&from, &to);
            all &= self.write_order(&order).is_ok();
            self.order = Some(order);
        }
        if let Ok(list) = self.file().map(Path::to_owned) {
            let files = [(list.clone(), self.data.encode()), (names(&list), self.data.encode_names())];
            if all && self.write(&list, &files).is_ok() {
                over(&file(&list));
                self.moving = None;
            }
        }
        true
    }

    /// Notes who leaves once the list at `list` says what `data` has, where
    /// each of its two files loses somebody: whether it did. There is one note,
    /// so who left before is out of both first.
    pub(super) fn leaves(&mut self, list: &Path, data: &Data) -> Result<bool, String> {
        let stay: BTreeSet<&str> = data.workspaces.iter().map(|w| w.id.as_str()).collect();
        let leave: Vec<&Workspace> = self.data.workspaces.iter().filter(|w| !stay.contains(w.id.as_str())).collect();
        if [true, false].iter().any(|additional| leave.iter().all(|w| w.additional == *additional)) {
            return Ok(false);
        }
        let ids = leave.iter().map(|w| w.id.as_str()).collect::<Vec<_>>().join("\n");
        if leaving(list).symlink_metadata().is_ok() {
            self.write(list, &[(names(list), self.data.encode_names())])?;
        }
        mend::begin(&leaving(list), Some(ids.as_bytes())).map_err(|_| STORAGE)?;
        Ok(true)
    }

    /// The same of a folder whose rows are told one by one, as a worker of an
    /// earlier version does it, or that has none, as a repository of a project.
    pub fn moved(&mut self, from: &str, to: &str) {
        self.goes_along();
        self.moving = Some((from.to_owned(), to.to_owned()));
        self.goes_along();
        self.changed();
    }
}

#[cfg(test)]
mod tests {
    use super::super::temps::tests::{lab, opened};
    use super::*;

    /// Each row by its id: its folder and its project.
    fn rows(catalog: &Catalog) -> Vec<(String, String, String)> {
        let mut rows: Vec<_> = catalog.data.workspaces.iter().map(|w| (w.id.clone(), w.folder.clone(), catalog.known(w).unwrap_or(&w.folder).to_owned())).collect();
        rows.sort();
        rows
    }

    /// A project, work in its folder, a worktree elsewhere and one inside it, a
    /// project inside it, and another project.
    fn day(lab: &Path) -> (Catalog, Vec<String>) {
        let mut catalog = opened(lab);
        let all = [("/w/orbit", "", false, "/w/orbit"), ("/w/orbit", "Review", true, "/w/orbit"), ("/trees/fix", "", false, "/w/orbit"), ("/w/orbit/.trees/fix", "", false, "/w/orbit"), ("/w/orbit/site", "", false, "/w/orbit/site"), ("/w/atlas", "", false, "/w/atlas")];
        let ids = all.map(|(folder, title, additional, root)| catalog.add(folder, title, additional, Some(root.into())).unwrap());
        (catalog, ids.to_vec())
    }

    #[test]
    fn a_project_that_moved_has_all_of_its_rows_and_what_they_had() {
        let lab = lab("moving");
        let (mut catalog, ids) = day(&lab);
        let ten = catalog.ports.give("/w/orbit/.trees/fix", |_| false);
        assert_eq!(catalog.relocate("/w/orbit", "/disk/orbit"), Ok(ids[0].clone()));
        let of = |n: usize, folder: &str, root: &str| (ids[n].clone(), folder.to_owned(), root.to_owned());
        let mut now = vec![
            of(0, "/disk/orbit", "/disk/orbit"),
            of(1, "/disk/orbit", "/disk/orbit"),
            of(2, "/trees/fix", "/disk/orbit"),
            of(3, "/disk/orbit/.trees/fix", "/disk/orbit"),
            of(4, "/disk/orbit/site", "/disk/orbit/site"),
            of(5, "/w/atlas", "/w/atlas"),
        ];
        now.sort();
        for catalog in [&catalog, &opened(&lab)] {
            assert_eq!(rows(catalog), now);
            assert!(ten.is_some() && catalog.ports.tens().get("/disk/orbit/.trees/fix") == ten.as_ref());
        }
        assert!(!file(&lab.join("restore.projects")).exists() && catalog.moving.is_none());
        // Nothing of two projects is mixed, also where the other is inside it.
        for (from, to) in [("/disk/orbit", "/w/atlas"), ("/w/atlas", "/disk/orbit"), ("/disk", "/w")] {
            let (before, held) = (catalog.data.clone(), std::fs::read(lab.join("restore.projects")).unwrap());
            if from == "/disk" {
                catalog.add("/w/orbit", "", false, None).unwrap();
                assert_eq!(catalog.relocate(from, to), Err(THERE.into()));
                continue;
            }
            assert_eq!(catalog.relocate(from, to), Err(THERE.into()));
            assert!(catalog.data == before && std::fs::read(lab.join("restore.projects")).unwrap() == held);
        }
        std::fs::remove_dir_all(lab).unwrap();
    }

    /// What is kept beside the list did not get there, as where the disk is
    /// full. Nothing of it is taken for left behind, and the project does not go
    /// on from there before it did.
    #[test]
    fn a_project_goes_on_only_once_all_of_it_is_where_it_went() {
        for name in ["ports", "roots"] {
            let lab = lab(&format!("moving-twice-{name}"));
            let (mut catalog, ids) = day(&lab);
            let ten = catalog.ports.give("/w/orbit/.trees/fix", |_| false).unwrap();
            catalog.ports.give("/w/gone", |_| false).unwrap();
            let (list, beside) = (lab.join("restore.projects"), lab.join(format!("restore.projects.{name}")));
            // A folder in its place, which no file is written over.
            let held = std::fs::read(&beside).unwrap();
            std::fs::remove_file(&beside).unwrap();
            std::fs::create_dir(&beside).unwrap();
            assert_eq!(catalog.relocate("/w/orbit", "/disk/orbit"), Ok(ids[0].clone()));
            let once = rows(&catalog);
            assert!(file(&list).exists() && catalog.ports.tens().len() == 2, "{name}");
            assert_eq!(catalog.relocate("/disk/orbit", "/else/orbit"), Err(STORAGE.into()));
            assert_eq!((rows(&catalog), std::fs::read(file(&list)).unwrap()), (once, b"/w/orbit\0/disk/orbit".to_vec()));
            std::fs::remove_dir(&beside).unwrap();
            restore::write(&beside, &held).unwrap();
            assert_eq!(catalog.relocate("/disk/orbit", "/else/orbit"), Ok(ids[0].clone()));
            assert!(!file(&list).exists());
            for catalog in [&catalog, &opened(&lab)] {
                assert_eq!(*catalog.ports.tens(), [("/else/orbit/.trees/fix".to_owned(), ten)].into(), "{name}");
            }
            std::fs::remove_dir_all(lab).unwrap();
        }
    }

    /// A worker of an earlier version tells the rows one by one, and a person
    /// says of each project where it went.
    #[test]
    fn a_project_inside_one_that_moved_is_where_its_own_row_is() {
        let lab = lab("moving-inside");
        let ids = day(&lab).1;
        let kept = crate::projects::repositories::tests::of_one;
        restore::keep(&beside(&lab.join("restore.projects"), ".repositories"), &kept("/w/orbit/site")).unwrap();
        let mut catalog = opened(&lab);
        let moves = |catalog: &mut Catalog, from: &str, to: &str, rows: &[usize]| {
            catalog.add(to, "", false, Some(to.into())).unwrap();
            catalog.moved(from, to);
            let rows: Vec<&str> = rows.iter().map(|&n| ids[n].as_str()).collect();
            rows.iter().for_each(|id| catalog.leave(id, 7));
            catalog.deleted(&rows, 7).unwrap();
        };
        moves(&mut catalog, "/w/orbit", "/disk/orbit", &[0, 1]);
        let of = |n: usize| rows(&catalog).into_iter().find(|row| row.0 == ids[n]).unwrap().2;
        assert_eq!([of(2), of(4), of(5)], ["/disk/orbit", "/w/orbit/site", "/w/atlas"]);
        // With the repositories that it has.
        assert_eq!(catalog.repositories.kept().encode(), kept("/w/orbit/site"));
        moves(&mut catalog, "/w/orbit/site", "/disk/orbit/site", &[4]);
        for catalog in [&catalog, &opened(&lab)] {
            assert_eq!(catalog.repositories.kept().encode(), kept("/disk/orbit/site"));
        }
        std::fs::remove_dir_all(lab).unwrap();
    }

    /// A project leaves with the work in its folder, which is in the other
    /// file. Whatever ends in between, it has left with all of its rows or with
    /// none, and who stays is there.
    #[test]
    fn a_project_leaves_both_files_or_none() {
        let lab = lab("leaving");
        let (mut catalog, ids) = day(&lab);
        let (list, before) = (lab.join("restore.projects"), rows(&catalog));
        let files = || std::fs::read_dir(&lab).unwrap().map(|file| file.unwrap().path());
        let ends = |file: &Path, with: &str| file.to_str().unwrap().ends_with(with);
        let held: Vec<(PathBuf, Vec<u8>)> = files().filter(|file| file.is_file() && !ends(file, restore::FLUSHED)).map(|file| (file.clone(), std::fs::read(file).unwrap())).collect();
        let back = || held.iter().for_each(|(file, bytes)| restore::keep(file, bytes).unwrap());
        let notes = || files().filter(|file| file.to_str().unwrap().contains(".leaving")).count();
        let out = |catalog: &mut Catalog, some: &[usize]| {
            let some: Vec<&str> = some.iter().map(|&n| ids[n].as_str()).collect();
            some.iter().for_each(|id| catalog.leave(id, 7));
            catalog.deleted(&some, 7)
        };
        assert_eq!(out(&mut catalog, &[0, 1, 2]), Ok(()));
        let (after, listed) = (rows(&catalog), std::fs::read(&list).unwrap());
        assert_eq!((after.len(), rows(&opened(&lab)), notes(), names(&list).exists()), (3, after.clone(), 0, false));
        // It ended before the list was written, and after that.
        for (written, then) in [(false, &before), (true, &after)] {
            back();
            if written {
                restore::keep(&list, &listed).unwrap();
            }
            restore::keep(&leaving(&list), ids[..3].join("\n").as_bytes()).unwrap();
            assert_eq!(rows(&opened(&lab)), *then);
            assert_eq!((notes(), rows(&opened(&lab))), (0, then.clone()));
        }
        // The disk takes the list and not its names: it has left all the same.
        back();
        let (mut catalog, second) = (opened(&lab), beside(&names(&list), restore::FLUSHED));
        std::fs::remove_file(&second).unwrap();
        std::fs::create_dir(&second).unwrap();
        assert_eq!((out(&mut catalog, &[0, 1, 2]), rows(&catalog)), (Ok(()), after.clone()));
        assert!(notes() > 0 && names(&list).exists());
        std::fs::remove_dir(&second).unwrap();
        assert_eq!((rows(&opened(&lab)), notes(), names(&list).exists()), (after, 0, false));
        // Who takes out the project's own row alone has the work stay.
        back();
        let mut catalog = opened(&lab);
        assert_eq!(out(&mut catalog, &[0]), Ok(()));
        for catalog in [&catalog, &opened(&lab)] {
            assert!(!catalog.contains(&ids[0]) && catalog.contains(&ids[1]));
        }
        std::fs::remove_dir_all(lab).unwrap();
    }

    /// The program ends at any step of it, or the disk refuses that one. All of
    /// it is in one place, which is the one that was told, and though nobody
    /// changes anything after that this Core says the same as the next one.
    #[test]
    fn a_project_moves_with_all_that_is_kept_of_it_or_stays_where_it_was() {
        let says = |catalog: &Catalog| format!("{:?} {:?} {:?}", rows(catalog), catalog.repositories.kept(), catalog.ports.tens());
        let held = |file: PathBuf| std::fs::read_to_string(file).unwrap_or_default();
        let went = |was: &str| was.replace("/w/orbit", "/disk/orbit");
        crate::alone::at_every_step(
            |home| {
                day(home).0.ports.give("/w/orbit/.trees/fix", |_| false).unwrap();
                restore::keep(&home.join("restore.projects.repositories"), &crate::projects::repositories::tests::of_one("/w/orbit")).unwrap();
                std::fs::write(home.join("was"), says(&opened(home))).unwrap();
            },
            |home| {
                let (mut catalog, was) = (opened(home), held(home.join("was")));
                // A Core that has run for a while.
                catalog.since = catalog.since.checked_sub(std::time::Duration::from_secs(30)).unwrap();
                let moved = catalog.relocate("/w/orbit", "/disk/orbit").is_ok();
                // As it is asked for the list, or looks by itself a moment later.
                assert!(catalog.moving.is_none() || catalog.looks_in().is_some_and(|wait| wait.as_secs() < 30));
                catalog.look_again();
                assert_eq!(says(&catalog), if moved { went(&was) } else { was });
                std::fs::write(home.join("is"), says(&catalog)).unwrap();
            },
            |home, how| {
                let (was, is, next) = (held(home.join("was")), held(home.join("is")), says(&opened(home)));
                assert!(next == is || is.is_empty() && (next == was || next == went(&was)), "{how}: {next}\n{is}");
            },
        );
    }

    /// The Core ended before the list said it, or the disk did not take that.
    #[test]
    fn a_project_that_did_not_come_so_far_is_where_it_was() {
        let lab = lab("moving-not");
        let (catalog, _) = day(&lab);
        let (list, before) = (lab.join("restore.projects"), rows(&catalog));
        restore::write(&file(&list), b"/w/orbit\0/disk/orbit").unwrap();
        assert_eq!(rows(&opened(&lab)), before);
        assert!(!file(&list).exists());
        // One that cannot be noted does not go.
        std::fs::create_dir(file(&list)).unwrap();
        let mut catalog = opened(&lab);
        assert_eq!(catalog.relocate("/w/orbit", "/disk/orbit"), Err(STORAGE.into()));
        assert_eq!((rows(&catalog), rows(&opened(&lab))), (before.clone(), before));
        std::fs::remove_dir_all(lab).unwrap();
    }
}

//! The list as it is on the disk, looked at again. A Core reads it as it
//! starts. That can be before the disk is there that has the person's files,
//! or in the one moment in which it cannot be read, and somebody can put
//! another in its place, as out of a backup. A Core that found none went on
//! with none, and wrote that over the person's own with its first change; one
//! that could not read it said so until it was restarted.
use super::*;
use std::time::{Duration, Instant};

/// How often one is asked for that could not be read, and the longest that
/// nobody asks for it.
const AGAIN: Duration = Duration::from_secs(1);
const LATER: Duration = Duration::from_secs(60);

/// What tells a file from another that has its name.
pub(super) type Stamp = (u64, u64, u64, i64, i64);

/// The list and its names as they are on the disk: none where there is none.
pub(super) fn stamps(list: &Path) -> [Option<Stamp>; 2] {
    [list.to_owned(), names(list)].map(|file| match file.metadata() {
        Ok(meta) => Some((meta.dev(), meta.ino(), meta.size(), meta.mtime(), meta.mtime_nsec())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(_) => Some(Stamp::default()),
    })
}

impl Catalog {
    /// Whether the rows are others than they were when this was asked last, as
    /// another list is there by now or one that did not read before does. What
    /// the disk did not take as a project moved goes along now.
    pub fn look_again(&mut self) -> bool {
        self.looks();
        if self.moving.is_some() && !self.is_unread() {
            self.follow();
            if self.moving.is_none() {
                self.changed();
            }
        }
        std::mem::take(&mut self.others)
    }

    /// How long until the list is asked for again by itself, where there is
    /// none, it does not read, or a project that moved is not there with all
    /// that it has: as long as it has been so, and a minute at most.
    pub fn looks_in(&self) -> Option<Duration> {
        let waits = self.is_unread() || self.moving.is_some() || self.there[0].is_none() && self.list.is_some();
        waits.then(|| self.since.elapsed().clamp(AGAIN, LATER))
    }

    /// Reads the list again where another is on the disk than this Core read or
    /// wrote last, and one that did not read once a second at most. What was
    /// changed here meanwhile goes into it. Whether the rows are others now.
    pub(super) fn looks(&mut self) -> bool {
        let Some(list) = self.list.clone() else { return false };
        let there = stamps(&list);
        // One that was taken away is there again with the next change.
        let another = there != self.there && there[0].is_some();
        let again = (self.is_unread() || self.behind) && self.asked.is_none_or(|at| at.elapsed() >= AGAIN);
        if !another && !again && (!self.stays || self.asked.is_some()) {
            return false;
        }
        self.asked = Some(Instant::now());
        let read = Self::read(Some(list), self.held.clone());
        self.there = read.there;
        let was_unread = self.is_unread();
        self.unread = read.unread;
        if let Some(unread) = &self.unread {
            // What this Core has goes on, and is not written over that one. It
            // is no matter of a moment any more, and nothing else says why
            // there are no projects.
            if !was_unread {
                self.since = Instant::now();
            } else if !self.told && self.since.elapsed() >= AGAIN {
                (self.told, self.mended) = (true, Some(unread.tells()));
            }
            return false;
        }
        self.since = Instant::now();
        self.well |= std::mem::take(&mut self.told);
        let ours = std::mem::replace(&mut self.data, read.data);
        let others = was_unread || ours != self.data;
        if others || self.order != read.order || self.repositories.kept() != read.repositories.kept() {
            self.changed();
        }
        (self.path, self.stays, self.behind) = (read.path, read.stays, read.behind);
        (self.order, self.rooted, self.moving) = (read.order, read.rooted, read.moving);
        let (ports, repositories) = (std::mem::replace(&mut self.ports, read.ports), std::mem::replace(&mut self.repositories, read.repositories));
        self.roots = read.roots.into_iter().chain(std::mem::take(&mut self.roots)).collect();
        self.mended = read.mended.filter(|_| !self.stays).or(self.mended.take());
        self.well |= read.well;
        if others {
            let data = &self.data;
            self.temps.retain(|temp| data.workspaces.iter().all(|w| w.id != temp.id));
            self.take_along(ours);
        }
        // What is kept beside the list may be as it was before as well.
        self.ports.take_in(&ports, |folder| self.data.has(folder));
        if self.repositories.take_in(&repositories, &rows(&self.data, &self.roots, self.moving.as_ref())) {
            self.changed();
        }
        if others {
            self.settle();
            self.others = true;
        }
        others
    }

    /// What this Core had goes into the list that is there now: a folder's own
    /// row is the one that it has there.
    fn take_along(&mut self, ours: Data) {
        let mut data = self.data.clone();
        let own: BTreeMap<String, String> = data.workspaces.iter().filter(|w| !w.additional).map(|w| (w.folder.clone(), w.id.clone())).collect();
        for row in ours.workspaces {
            match own.get(&row.folder).filter(|_| !row.additional) {
                _ if self.contains(&row.id) => {}
                Some(there) => self.is_now(row, there),
                None => {
                    data.given.extend(ours.given.get(&row.id).cloned());
                    data.workspaces.push(row);
                }
            }
        }
        // A disk that does not take it has them with the next change.
        if self.save(data.clone()).is_err() {
            self.data = data;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::temps::tests::{lab, opened};
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// The ids of the rows that the files in `lab` have for a list of `folders`.
    fn kept(lab: &Path, folders: &[&str]) -> Vec<String> {
        let mut catalog = opened(lab);
        folders.iter().map(|folder| catalog.add(folder, "", false, Some((*folder).into())).unwrap()).collect()
    }

    fn folders(catalog: &Catalog) -> Vec<&str> {
        catalog.data.workspaces.iter().map(|w| w.folder.as_str()).collect()
    }

    #[test]
    fn a_list_that_comes_after_the_start_has_what_was_begun_before_it_came() {
        let lab = lab("again-late");
        let (state, away) = (lab.join("state"), lab.join("away"));
        std::fs::create_dir(&state).unwrap();
        let ids = kept(&state, &["/work/orbit", "/work/atlas"]);
        std::fs::rename(&state, &away).unwrap();
        // None is there, and two are begun: one in a folder that the person has
        // in the list that comes.
        std::fs::create_dir(&state).unwrap();
        let mut catalog = opened(&state);
        let orbit = catalog.add("/work/orbit", "", false, None).unwrap();
        let notes = catalog.add("/work/notes", "", false, None).unwrap();
        let shares = catalog.add("/work/orbit", "Review", true, None).unwrap();
        assert!(!catalog.look_again() && catalog.looks_in().is_none());
        std::fs::rename(&state, lab.join("hidden")).unwrap();
        std::fs::rename(&away, &state).unwrap();
        assert!(catalog.take_changed() && catalog.look_again() && catalog.take_changed() && !catalog.look_again());
        assert_eq!(folders(&catalog), ["/work/orbit", "/work/atlas", "/work/notes", "/work/orbit"]);
        let now = |id: &str| catalog.row_now(id);
        assert_eq!([now(&orbit), now(&notes), now(&shares), now(&ids[1])], [Some(ids[0].clone()), Some(notes), Some(shares), Some(ids[1].clone())]);
        assert!(opened(&state).data == catalog.data);
        std::fs::remove_dir_all(lab).unwrap();
    }

    #[test]
    fn a_list_put_in_the_place_of_the_one_it_has_is_the_list_from_then_on() {
        let lab = lab("again-backup");
        kept(&lab, &["/work/orbit", "/work/atlas"]);
        let backup = [".names", ""].map(|file| (beside(&lab.join("restore.projects"), file), std::fs::read(beside(&lab.join("restore.projects"), file)).ok()));
        let mut catalog = opened(&lab);
        for id in catalog.data.workspaces.iter().map(|w| w.id.clone()).collect::<Vec<_>>() {
            catalog.apply(&["forget", &id], &BTreeMap::new()).unwrap();
        }
        assert!(!catalog.look_again() && opened(&lab).data.workspaces.is_empty());
        for (file, bytes) in &backup {
            let _ = bytes.as_ref().map(|bytes| restore::write(file, bytes).unwrap());
        }
        assert!(catalog.look_again());
        assert_eq!(folders(&catalog), ["/work/orbit", "/work/atlas"]);
        // Written over by nothing but a change of it.
        catalog.add("/work/notes", "", false, None).unwrap();
        assert_eq!(folders(&opened(&lab)), ["/work/orbit", "/work/atlas", "/work/notes"]);
        // One that is taken away is there again with the next change.
        std::fs::remove_file(lab.join("restore.projects")).unwrap();
        assert!(!catalog.look_again());
        catalog.add("/work/more", "", false, None).unwrap();
        assert_eq!(folders(&opened(&lab)), ["/work/orbit", "/work/atlas", "/work/notes", "/work/more"]);
        std::fs::remove_dir_all(lab).unwrap();
    }

    /// One begun since, which the list of before does not have, is a row all the
    /// same: what is kept beside the list of it stays too, also where that was
    /// put back as it was before.
    #[test]
    fn a_project_that_such_a_list_does_not_have_keeps_its_repositories_and_its_ports() {
        for beside_too in [false, true] {
            let lab = lab("again-beside");
            let list = lab.join("restore.projects");
            let atlas = kept(&lab, &["/work/atlas"]).remove(0);
            let files = ["", ".names", ".repositories", ".ports"].map(|file| beside(&list, file)).into_iter().take(if beside_too { 4 } else { 2 });
            let before: Vec<_> = files.map(|file| (std::fs::read(&file).ok(), file)).collect();
            let orbit = kept(&lab, &["/work/orbit"]).remove(0);
            restore::keep(&beside(&list, ".repositories"), &crate::projects::repositories::tests::of_one("/work/orbit")).unwrap();
            let mut catalog = opened(&lab);
            catalog.seen(&[[&atlas, "/work/atlas", "/work/atlas"], [&orbit, "/work/orbit", "/work/orbit"]]);
            let first = catalog.ports.give("/work/orbit", |_| false).unwrap();
            let has = |catalog: &Catalog| (folders(catalog).join(" "), catalog.repositories.kept().folders().collect::<Vec<_>>().join(" "), catalog.ports.tens().get("/work/orbit").copied());
            let all = has(&catalog);
            assert_eq!(all, ("/work/atlas /work/orbit".into(), "/dev/server /dev/docs".into(), Some(first)));
            for (bytes, file) in &before {
                match bytes {
                    Some(bytes) => restore::write(file, bytes).unwrap(),
                    None => drop(std::fs::remove_file(file)),
                }
            }
            assert!(catalog.look_again());
            assert_eq!(has(&catalog), all, "{beside_too}");
            assert_eq!(has(&opened(&lab)), all, "and at the next start, {beside_too}");
            std::fs::remove_dir_all(lab).unwrap();
        }
    }

    #[test]
    fn one_that_does_not_read_is_asked_for_again_and_never_written_over() {
        let lab = lab("again-unread");
        kept(&lab, &["/work/orbit"]);
        let list = lab.join("restore.projects");
        let mode = |mode| std::fs::set_permissions(&list, std::fs::Permissions::from_mode(mode)).unwrap();
        let add = |catalog: &mut Catalog| catalog.add("/work/notes", "", false, None).map(drop);
        mode(0o200);
        let mut catalog = opened(&lab);
        assert!(catalog.is_unread() && !catalog.look_again() && add(&mut catalog).unwrap_err().contains("restore.projects"));
        // It may be over in a moment: nothing is told before that.
        assert!(catalog.looks_in() == Some(AGAIN) && catalog.take_mended().is_none());
        let earlier = Instant::now().checked_sub(AGAIN).unwrap();
        (catalog.since, catalog.asked) = (earlier, Some(earlier));
        assert!(!catalog.look_again());
        assert!(catalog.take_mended().is_some_and(|told| told.title == "Moonship cannot read your projects") && !catalog.take_well());
        mode(0o600);
        // Not with every request: a disk that does not answer would be asked
        // all day.
        assert!(!catalog.look_again() && catalog.is_unread());
        catalog.asked = Some(earlier);
        assert!(catalog.look_again() && !catalog.is_unread());
        assert!(catalog.take_well() && catalog.take_mended().is_none(), "what was told is taken back");
        assert_eq!(folders(&catalog), ["/work/orbit"]);
        // The same where this Core has read one before: what it has goes on
        // while another is there that does not read, and is not written.
        let later = [&5u32.to_le_bytes()[..], &[VERSION + 1], &[0; 4]].concat();
        restore::write(&list, &later).unwrap();
        assert!(add(&mut catalog).unwrap_err().contains("restore.projects"));
        assert_eq!((folders(&catalog), std::fs::read(&list).unwrap()), (vec!["/work/orbit"], later));
        std::fs::remove_dir_all(lab).unwrap();
    }
}

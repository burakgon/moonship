//! The home folder is no project by itself. Versions of before saved it as one
//! as soon as a Terminal opened there: that row goes on without a project,
//! under the id that its conversations and its times know. A person who adds
//! the folder, or keeps what is in it as a project, has it as one.
use super::*;

/// That a person made a project of it, beside the catalog: the row by which
/// they did. That one may be deleted since, and the others stay in the project.
fn file(path: &Path) -> PathBuf {
    beside(path, ".home")
}

/// The home folder by its real path.
pub(super) fn home() -> Option<String> {
    crate::review::workspaces::home()?.to_str().filter(|home| path_ok(home)).map(str::to_owned)
}

impl Catalog {
    /// Notes that a person made a project of the folder of row `id`, where
    /// that is their home folder.
    pub(super) fn meant(&self, id: &str) -> Result<(), String> {
        let home = home();
        if !self.data.workspaces.iter().any(|w| w.id == id && Some(&w.folder) == home.as_ref()) {
            return Ok(());
        }
        let path = self.path.as_ref().ok_or_else(|| self.unreadable())?;
        restore::keep(&file(path), id.as_bytes()).map_err(|_| STORAGE.into())
    }

    /// The rows in the home folder `home` become one without a project, called
    /// by the name a person gave the project, `name` in its settings. It stays
    /// a project where they made it one, and where they gave it repositories,
    /// which nothing without a project has. Where this cannot be written, or
    /// too much is open without a project, it is done at a later start.
    pub(super) fn leave_home(&mut self, home: &str, name: Option<&str>) {
        let there: Vec<Workspace> = self.data.workspaces.iter().filter(|w| w.folder == home).cloned().collect();
        let Some(first) = there.first() else { return };
        // Either of its two names says so, as does one that does not read now.
        let says = |file: &Path| !matches!(read_private(file, 64), Ok(None));
        let meant = self.path.as_deref().is_none_or(|path| says(&file(path)) || says(&beside(&file(path), restore::FLUSHED)));
        let has_repositories = self.repositories.kept().of_row(&first.id, home).beside().next().is_some();
        if has_repositories || meant {
            return;
        }
        let before = self.temps.clone();
        let (theirs, mut others): (Vec<_>, Vec<_>) = before.iter().cloned().partition(|temp| temp.folder == home);
        if others.len() >= MAX_TEMPS {
            return;
        }
        let named = [first.title.as_str(), name.unwrap_or_default()].into_iter().find(|name| super::super::valid_title(name)).unwrap_or("Home");
        others.push(Workspace { id: first.id.clone(), folder: home.to_owned(), title: named.to_owned(), additional: false, temp: true });
        self.temps = others;
        // Its ids first: a row in neither place would be a new one to its
        // Terminals.
        let mut data = self.data.clone();
        data.workspaces.retain(|w| w.folder != home);
        if self.keep_temps().is_err() || self.save(data).is_err() {
            self.temps = before;
            let _ = self.keep_temps();
            return;
        }
        for was in there[1..].iter().cloned().chain(theirs) {
            self.is_now(was, &first.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::temps::tests::{lab, opened, row};
    use super::*;

    const HOME: &str = "/home/ada";

    fn saved(id: char, folder: &str, title: &str) -> Workspace {
        Workspace { temp: false, additional: !title.is_empty(), ..row(id, folder, title) }
    }

    /// The home folder saved, with work that shares it, beside a project.
    fn of_before(lab: &Path) -> Catalog {
        let mut catalog = opened(lab);
        let mut data = catalog.data.clone();
        data.workspaces = vec![saved('a', HOME, ""), saved('b', "/work/orbit", ""), saved('c', HOME, "Review")];
        catalog.save(data).unwrap();
        catalog.temps = vec![row('d', HOME, "load test"), row('e', "/work/notes", "notes")];
        catalog.keep_temps().unwrap();
        catalog
    }

    #[test]
    fn a_home_that_was_a_project_is_one_row_without_one_under_its_id() {
        for (name, called) in [(None, "Home"), (Some(""), "Home"), (Some("Odds and ends"), "Odds and ends")] {
            let lab = lab("home");
            let mut catalog = of_before(&lab);
            catalog.leave_home(HOME, name);
            let now = |catalog: &Catalog| (catalog.data.workspaces.clone(), catalog.temps.clone());
            let wanted = (vec![saved('b', "/work/orbit", "")], vec![row('e', "/work/notes", "notes"), row('a', HOME, called)]);
            assert!(now(&catalog) == wanted, "{name:?}");
            // As the next Core finds it.
            assert!(now(&opened(&lab)) == wanted, "{name:?}");
            for was in ['a', 'c', 'd'] {
                assert_eq!(catalog.row_now(&was.to_string().repeat(32)), Some("a".repeat(32)));
            }
            assert_eq!(['a', 'c', 'd'].map(|was| catalog.take_name(&was.to_string().repeat(32))), [None, Some("Review".into()), Some("load test".into())]);
            std::fs::remove_dir_all(lab).unwrap();
        }
    }

    #[test]
    fn a_home_that_a_person_made_a_project_stays_one_and_so_does_what_cannot_be_written() {
        let lab = lab("meant");
        let mut catalog = of_before(&lab);
        let before = catalog.data.clone();
        // By whichever row: that one may be gone since.
        for row in ["a", "c", "f", ""] {
            restore::write(&file(&lab.join("restore.projects")), row.repeat(32).as_bytes()).unwrap();
            catalog.leave_home(HOME, None);
            assert!(catalog.data == before && catalog.temps.len() == 2, "{row}");
        }
        std::fs::remove_file(file(&lab.join("restore.projects"))).unwrap();
        catalog.held = lab.join("restore.projects/temps");
        catalog.leave_home(HOME, None);
        assert!(catalog.data == before && catalog.temps.len() == 2);
        catalog.held = lab.join("temps");
        // As many as a computer holds: one more would be read by no Core.
        let two = std::mem::take(&mut catalog.temps);
        catalog.temps = (0..MAX_TEMPS).map(|n| Workspace { id: format!("{n:032x}"), ..row('e', &format!("/work/{n}"), "notes") }).collect();
        catalog.leave_home(HOME, None);
        assert!(catalog.data == before && catalog.temps.len() == MAX_TEMPS);
        catalog.temps = two;
        catalog.leave_home(HOME, None);
        assert_eq!(catalog.data.workspaces.len(), 1);
        std::fs::remove_dir_all(lab).unwrap();
    }
}

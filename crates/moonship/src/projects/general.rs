//! The folders for files of all kinds: the home, those above it, those every
//! home has, and the one a person's projects are in. Work goes on in them as
//! in any other, and none of them becomes a project by it.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Whether `folder` is `home`, one above it, or one of those every home has.
pub(super) fn everyday(folder: &Path, home: &Path) -> bool {
    home.starts_with(folder) || ["Desktop", "Documents", "Downloads"].iter().any(|name| folder == home.join(name))
}

/// The folder a person's projects are in, and so where a new one goes that
/// nobody says another folder for: `said`, where Settings say one, else the
/// one that most of `projects` are in and that `can` be used, else `default`.
pub(super) fn usual<'a>(said: Option<PathBuf>, projects: impl Iterator<Item = &'a Path>, home: &Path, default: PathBuf, can: impl Fn(&Path) -> bool) -> PathBuf {
    if let Some(said) = said {
        return said;
    }
    let projects: Vec<&Path> = projects.filter(|project| !home.starts_with(project)).collect();
    let mut beside: BTreeMap<&Path, usize> = BTreeMap::new();
    // What lies in a project is a part of it, and no place for others.
    for above in projects.iter().filter_map(|project| project.parent()).filter(|above| !projects.iter().any(|project| above.starts_with(project))) {
        *beside.entry(above).or_default() += 1;
    }
    let mut beside: Vec<(&Path, usize)> = beside.into_iter().filter(|(above, _)| can(above)).collect();
    beside.sort_by_key(|(above, count)| (std::cmp::Reverse(*count), *above != default));
    beside.first().map_or(default, |(above, _)| above.to_path_buf())
}

/// The same of this computer.
pub(super) struct General {
    home: PathBuf,
    usual: PathBuf,
}

impl General {
    /// Of the computer whose `projects` are these. No folder of theirs is
    /// looked at: one on a drive that does not answer would keep whoever asks.
    pub fn here<'a>(projects: impl Iterator<Item = &'a Path>) -> Option<Self> {
        let real = |path: PathBuf| path.canonicalize().unwrap_or(path);
        let home = crate::review::workspaces::home()?;
        let said = Some(super::settings::load().all.projects).filter(|said| !said.is_empty()).and_then(|said| super::tools::expand(&said)).map(real);
        let default = super::tools::expand(&super::settings::projects_default()).map_or_else(|| home.clone(), real);
        let usual = usual(said, projects, &home, default, |_| true);
        Some(Self { home, usual })
    }

    /// Whether `folder`, by its real path, is for files of all kinds.
    pub fn has(&self, folder: &Path) -> bool {
        everyday(folder, &self.home) || folder == self.usual
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_home_what_is_above_it_and_what_every_home_has_is_for_files_of_all_kinds() {
        let home = Path::new("/home/ada");
        for folder in ["/", "/home", "/home/ada", "/home/ada/Desktop", "/home/ada/Documents", "/home/ada/Downloads"] {
            assert!(everyday(Path::new(folder), home), "{folder}");
        }
        for folder in ["/home/ada/Downloads/orbit", "/home/ada/notes", "/home/grace", "/srv", "/home/ada/documents"] {
            assert!(!everyday(Path::new(folder), home), "{folder}");
        }
    }

    #[test]
    fn projects_go_where_settings_say_else_where_most_are_else_to_the_usual_one() {
        let (home, default) = (Path::new("/home/ada"), PathBuf::from("/home/ada/Projects"));
        let at = |said: Option<&str>, projects: &[&str], can: &dyn Fn(&Path) -> bool| usual(said.map(PathBuf::from), projects.iter().map(Path::new), home, default.clone(), can);
        let any = |_: &Path| true;
        assert_eq!(at(None, &[], &any), default);
        let most = ["/srv/orbit", "/work/notes", "/work/atlas"];
        assert_eq!(at(None, &most, &any), Path::new("/work"));
        assert_eq!(at(Some("/srv"), &most, &any), Path::new("/srv"));
        assert_eq!(at(None, &most, &|above: &Path| above != Path::new("/work")), Path::new("/srv"));
        // As many in each: the usual one, where it is one of them.
        assert_eq!(at(None, &["/home/ada/Projects/orbit", "/a/notes"], &any), default);
        // One inside another says nothing, nor does a home that is one.
        assert_eq!(at(None, &["/work/orbit", "/work/orbit/apps/web", "/work/orbit/apps/api", "/home/ada"], &any), Path::new("/work"));
    }
}

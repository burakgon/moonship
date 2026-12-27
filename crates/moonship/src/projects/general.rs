//! The folders for files of all kinds: the home, those above it, those every
//! home has, and the one a person's projects are in. Work goes on in them as
//! in any other, and none of them becomes a project by it.
use std::path::{Path, PathBuf};

/// Whether `folder` is `home`, one above it, or one of those every home has.
pub(super) fn everyday(folder: &Path, home: &Path) -> bool {
    home.starts_with(folder) || ["Desktop", "Documents", "Downloads"].iter().any(|name| folder == home.join(name))
}

/// Those of one computer.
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
        let usual = super::places::usual(said, projects, &home, default, |_| true);
        Some(Self { home, usual })
    }

    #[cfg(test)]
    pub fn of(home: &Path, usual: &Path) -> Self {
        Self { home: home.to_owned(), usual: usual.to_owned() }
    }

    /// Whether `folder`, by its real path, is for files of all kinds.
    pub fn has(&self, folder: &Path) -> bool {
        everyday(folder, &self.home) || folder == self.usual
    }

    /// The home, and the folder a person's projects are in: a new one may be
    /// right in either.
    pub fn both(&self) -> [&Path; 2] {
        [&self.home, &self.usual]
    }

    pub fn home(&self) -> &Path {
        &self.home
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
}

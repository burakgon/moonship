//! The Git repositories of a project as a conversation has them: the one its
//! folder lies in first, then the others. Of a project with one repository
//! nothing here is asked, and nothing is said of it.

use std::path::{Path, PathBuf};

/// A repository of the project a conversation is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub folder: PathBuf,
}

/// The repositories of the project `folder` is of, as far as they are there:
/// the one `folder` lies in first, else the first that the project has. None
/// where the project's one repository is all there is.
#[cfg_attr(test, allow(unreachable_code, unused_variables))]
pub fn of(folder: &Path) -> Vec<Place> {
    // No unit test reads which projects this computer has.
    #[cfg(test)]
    return Vec::new();
    let Some(text) = folder.to_str().filter(|text| text.starts_with('/')) else { return Vec::new() };
    let project = crate::projects::repositories::of(text);
    if !project.several() {
        return Vec::new();
    }
    let all = project.repositories.into_iter().map(|one| Place { folder: one.folder.into() });
    first(folder, all.filter(|place| place.folder.is_dir()).collect())
}

/// `all` with the one `folder` lies in before the others.
fn first(folder: &Path, mut all: Vec<Place>) -> Vec<Place> {
    let own = (0..all.len()).filter(|&at| folder.starts_with(&all[at].folder)).max_by_key(|&at| all[at].folder.as_os_str().len());
    if let Some(own) = own {
        let own = all.remove(own);
        all.insert(0, own);
    }
    all
}

/// "web", "web and server", "web, server and docs".
pub fn named<'a>(names: impl IntoIterator<Item = &'a str>) -> String {
    let names: Vec<&str> = names.into_iter().collect();
    match names.split_last() {
        None => String::new(),
        Some((last, [])) => (*last).to_owned(),
        Some((last, others)) => format!("{} and {last}", others.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_repository_a_conversation_is_in_comes_first_and_the_others_as_the_project_lists_them() {
        let all = ["/dev/acme/api", "/dev/acme/web", "/dev/acme/web/engine"].map(|folder| Place { folder: folder.into() });
        let names = |folder: &str| first(Path::new(folder), all.to_vec()).iter().map(|place| place.folder.file_name().unwrap().to_str().unwrap().to_owned()).collect::<Vec<_>>();
        // Above them all, as an agent of a folder without Git starts.
        assert_eq!(names("/dev/acme"), ["api", "web", "engine"]);
        assert_eq!(names("/dev/acme/web/src"), ["web", "api", "engine"]);
        // In one inside another: the inner one's.
        assert_eq!(names("/dev/acme/web/engine/src"), ["engine", "api", "web"]);
        assert_eq!(names("/dev/acme/web-old"), ["api", "web", "engine"]);
    }

    #[test]
    fn names_are_told_as_a_person_says_them() {
        assert_eq!([named([]), named(["web"]), named(["web", "server"]), named(["web", "server", "docs"])], ["", "web", "web and server", "web, server and docs"]);
    }
}

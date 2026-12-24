//! A workspace of its own for a fork of a conversation in several
//! repositories: a piece of work as a person makes one, with a worktree of
//! each on a new branch, and in each the files as the turn left them.

use crate::chat::checkpoint::Repo;
use crate::chat::js::J;
use crate::chat::several::{self, Place};
use crate::projects;
use std::path::{Path, PathBuf};

/// A repository of the project the conversation is in.
struct Part<'a> {
    place: Place,
    repo: Repo,
    /// The commit its branch begins at.
    commit: String,
    /// The checkpoint of its files. None where the turn tells nothing of it,
    /// as where it joined the project since: it begins as it is committed.
    tree: Option<&'a str>,
}

/// Makes it under the name `label`, for the turn of `checkpoint` of a
/// conversation in `folder` whose files are kept as `kept`: where the fork
/// goes on, and its branch with the repositories that have it. None where
/// the project has one repository.
pub fn make(kept: &str, checkpoint: &J, folder: &str, label: &str) -> Result<Option<(PathBuf, String)>, String> {
    let of = projects::repositories::of(folder);
    let folder = Path::new(folder);
    let parts = parts(checkpoint, folder, several::of(folder))?;
    let Some(first) = parts.first() else { return Ok(None) };
    let mut args = vec!["create", &first.place.id, label];
    for part in &parts {
        // As much of it as names a commit in any repository.
        args.extend(["--from", &part.place.id, part.commit.get(..40).unwrap_or(&part.commit)]);
    }
    // A piece of work has a branch in each of its own; the project's folder
    // in those that are ticked.
    let all = parts.iter().map(|part| part.place.id.as_str()).collect::<Vec<_>>().join(",");
    if of.place.is_empty() {
        args.extend(["--repositories", &all]);
    }
    let made = ask(&args)?;
    let id = made.str("workspace").unwrap_or_default();
    let list = ask(&["list"])?;
    let row = list.arr("workspaces").iter().find(|row| row.str("id") == Some(id)).ok_or("The new workspace is not in the list.")?;
    let there = |part: &Part<'_>| {
        let source = of.repositories.iter().find(|one| one.id == part.place.id).map(|one| one.source.as_str());
        let of_it = row.arr("repositories").iter().find(|one| one.str("source") == source).or(Some(row).filter(|row| row.arr("repositories").is_empty()));
        of_it.and_then(|one| one.str("folder")).map(PathBuf::from).ok_or_else(|| format!("The new workspace {label} has no folder of {}.", part.place.name))
    };
    for part in &parts {
        if let Some(tree) = part.tree {
            part.repo.lay_in(kept, &there(part)?, &part.commit, tree).map_err(|why| format!("{}: {why} Its files in the new workspace {label} are as they were committed.", part.place.name))?;
        }
    }
    let inside = match folder.strip_prefix(&first.place.folder) {
        Ok(rest) => there(first)?.join(rest),
        // Above them all, or in what stands beside them.
        Err(_) => Path::new(row.str("folder").unwrap_or_default()).join(folder.strip_prefix(&of.start).unwrap_or(Path::new(""))),
    };
    std::fs::create_dir_all(&inside).map_err(|e| format!("The conversation's folder could not be made there ({e})."))?;
    let branch = row.arr("repositories").first().unwrap_or(row).str("branch").unwrap_or_default();
    Ok(Some((inside, format!("{branch} in {}", several::named(parts.iter().map(|part| part.place.name.as_str()))))))
}

/// The repositories in `places`, the one the conversation is in first, each
/// at the commit and with the files that `checkpoint` tells of it.
fn parts<'a>(checkpoint: &'a J, folder: &Path, places: Vec<Place>) -> Result<Vec<Part<'a>>, String> {
    let told: Vec<&J> = std::iter::once(checkpoint).chain(several::others(checkpoint)).collect();
    let mut parts = Vec::new();
    for (at, place) in places.into_iter().enumerate() {
        // A turn of before the project had several names none: it was in the
        // first.
        let is = |told: &&&J| match Place::of(told) {
            Some(was) => was.folder == place.folder || !was.id.is_empty() && was.id == place.id,
            None => at == 0,
        };
        let told = told.iter().find(is).copied();
        let own = if at == 0 && folder.starts_with(&place.folder) { folder } else { &place.folder };
        let repo = Repo::of(own).ok_or_else(|| format!("Git finds no repository in {}.", place.folder.display()))?;
        let (commit, tree) = match told {
            Some(told) => {
                let tree = told.str("after").ok_or_else(|| format!("That turn has no checkpoint of the files of {}.", place.name))?;
                let commit = told.str("then").ok_or_else(|| format!("{} had no commit at that turn, so a branch cannot begin there.", place.name))?;
                (commit.to_owned(), Some(tree))
            }
            None if at == 0 => return Err(super::NO_FILES.into()),
            None => match repo.head() {
                Some(head) => (head, None),
                None => continue,
            },
        };
        parts.push(Part { place, repo, commit, tree });
    }
    Ok(parts)
}

/// Has this computer's Moonship do `args`, one of `moonship projects`.
fn ask(args: &[&str]) -> Result<J, String> {
    let core = crate::cli::connect().map_err(|_| "Moonship does not answer on this computer.")?;
    J::parse(&projects::run(core, false, args)?).ok_or_else(|| "Moonship gave an answer that does not read.".to_owned())
}

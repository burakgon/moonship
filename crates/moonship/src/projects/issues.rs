//! A project's repository on GitHub and the issue a workspace works on, and
//! `issues pulls`: the open pull requests of a project, which this window and
//! the devices of before ask for by that word.
use super::github::{Github, Permit};
use crate::chat::js::J;
use std::path::Path;
use std::time::Duration;

pub(crate) const NO_REPO: &str = "This project has no GitHub repository among its remotes.";
const FAILED: &str = "GitHub did not answer about its issues. Check this computer's connection and try again.";
const UNREAD: &str = "GitHub gave an answer about its issues that could not be read.";

/// What `issues VERB FOLDER …` answers, the folder any of a project's.
pub(super) fn serve(args: &[&str]) -> Result<String, String> {
    match args {
        ["pulls", folder, options @ ..] => super::pull_list::list(folder, options),
        ["list", folder] => open(folder),
        _ => Err(super::UNKNOWN.into()),
    }
}

/// The open issues that “#” on the page of new work offers, the last
/// changed first, at most 50.
fn open(folder: &str) -> Result<String, String> {
    let _permit = Permit::acquire()?;
    let gh = Github::connect(repository_of(folder)?)?;
    let (owner, name) = gh.repo.split_once('/').unwrap_or_default();
    let query = "query($owner:String!,$name:String!){repository(owner:$owner,name:$name){issues(states:OPEN,first:50,orderBy:{field:UPDATED_AT,direction:DESC}){nodes{number title url}}}}";
    let variables = J::obj().with("owner", owner).with("name", name);
    let told = J::parse(&gh.graphql(&J::obj().with("query", query).with("variables", variables).text(), FAILED)?).ok_or(UNREAD)?;
    if let Some(error) = told.arr("errors").first() {
        let said: String = error.str("message").unwrap_or("it refused").chars().filter(|c| !c.is_control()).take(200).collect();
        return Err(format!("GitHub said: {said}"));
    }
    let found = told.get("data").and_then(|data| data.get("repository")).and_then(|repository| repository.get("issues")).ok_or(UNREAD)?.arr("nodes");
    Ok(J::obj().with("version", 1u64).with("issues", J::Arr(found.to_vec())).text())
}

/// The GitHub repository of a project's folder, by its remotes: upstream,
/// then origin, then the first that is on GitHub.
pub(super) fn repository_of(folder: &str) -> Result<String, String> {
    if !Path::new(folder).is_absolute() || !Path::new(folder).is_dir() {
        return Err(format!("{folder} is not a folder on this computer."));
    }
    // Git as every part of Moonship starts it: where the repository's
    // settings cannot be read, it says why.
    let mut git = crate::review::ship::programs::git(Path::new(folder)).map_err(str::to_owned)?;
    git.args(["--no-pager", "config", "--get-regexp", r"^remote\..*\.url$"]);
    let told = crate::review::capture(&mut git, None, Duration::from_secs(5), 64 << 10, false, NO_REPO).map_err(|_| NO_REPO)?;
    let told = String::from_utf8_lossy(&told);
    let remotes: Vec<(&str, String)> = told
        .lines()
        .filter_map(|line| {
            let (key, url) = line.split_once(' ')?;
            let name = key.strip_prefix("remote.")?.strip_suffix(".url")?;
            Some((name, super::github::repository(url.trim()).ok()?))
        })
        .collect();
    ["upstream", "origin"].iter().find_map(|wanted| remotes.iter().find(|(name, _)| name == wanted)).or(remotes.first()).map(|(_, repo)| repo.clone()).ok_or_else(|| NO_REPO.to_owned())
}

/// The issue a workspace works on, as its name or branch tells it: the
/// branch of one started from an issue is `…issue-123…`, its name
/// `Issue #123: …`.
pub(crate) fn of_workspace(name: &str, branch: &str) -> Option<u64> {
    let leading = |text: &str| -> Option<u64> {
        let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().ok().filter(|n| *n >= 1)
    };
    let branch = branch.rsplit('/').next().unwrap_or(branch);
    branch.strip_prefix("issue-").and_then(leading).or_else(|| name.strip_prefix("Issue #").and_then(leading))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_workspace_names_its_issue_by_its_name_or_its_branch() {
        assert_eq!(of_workspace("Issue #12: Crash on start", "ms/issue-12-crash-on-start"), Some(12));
        assert_eq!(of_workspace("Fix the crash", "ms/fix-the-crash"), None);
        assert_eq!(of_workspace("Issue #7 notes", "main"), Some(7));
    }
}

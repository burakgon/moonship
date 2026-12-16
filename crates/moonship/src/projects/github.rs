//! Identify the GitHub repository from Git's effective push destination.

const REPOSITORY: &str = "Choose a GitHub repository for this branch.";

fn repo_name(repo: &str) -> bool {
    let Some((owner, name)) = repo.split_once('/') else {
        return false;
    };
    (1..=39).contains(&owner.len())
        && !owner.starts_with('-')
        && !owner.ends_with('-')
        && owner.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && (1..=100).contains(&name.len())
        && !matches!(name, "." | "..")
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

pub(super) fn repository(origin: &str) -> Result<String, String> {
    let prefixes = ["https://github.com/", "git@github.com:", "ssh://git@github.com/"];
    let path = prefixes
        .iter()
        .find_map(|p| origin.get(..p.len()).filter(|s| s.eq_ignore_ascii_case(p)).map(|_| &origin[p.len()..]))
        .ok_or(REPOSITORY)?;
    let path = path.strip_suffix('/').unwrap_or(path);
    let repo = path.strip_suffix(".git").unwrap_or(path);
    if !repo_name(repo) {
        return Err(REPOSITORY.into());
    }
    Ok(repo.into())
}

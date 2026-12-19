//! A project made new: its folder, Git, a README and a `.gitignore`, the
//! first commit, and where asked a repository of its own on GitHub; later
//! a project with no remote published there. What a project's page shows
//! of it: its remote, branches and the folders it could bring along. And a
//! project whose folder moved, found again by its first commit. As T3
//! Code makes one (MIT): `ManagedProjectFolders.ts`.
use super::tools::{expand, gh, git, git_said, tilde};
use crate::json::quoted;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The `.gitignore` a new project can start with.
pub const IGNORES: [(&str, &str); 7] = [
    ("none", ""),
    ("general", ".DS_Store\n*.log\n.env\n.env.*\n!.env.example\n"),
    ("node", ".DS_Store\nnode_modules/\ndist/\nbuild/\ncoverage/\n*.log\n.env\n.env.*\n!.env.example\n"),
    ("python", ".DS_Store\n__pycache__/\n*.py[cod]\n.venv/\nvenv/\n.pytest_cache/\n*.egg-info/\ndist/\nbuild/\n.env\n"),
    ("rust", ".DS_Store\n/target\n**/*.rs.bk\n.env\n"),
    ("go", ".DS_Store\n/bin/\n*.test\n*.out\nvendor/\n.env\n"),
    ("swift", ".DS_Store\n.build/\nDerivedData/\n*.xcuserstate\nxcuserdata/\n.swiftpm/\nPods/\n"),
];

/// A folder's name of `name` as typed: itself where it is a fine one.
fn folder_name(name: &str) -> Option<String> {
    let name = name.trim();
    let fine = !name.is_empty() && name.len() <= 100 && !name.starts_with(['.', '-']) && !name.chars().any(|c| c.is_control() || "/\\:".contains(c));
    if fine {
        return Some(name.to_owned());
    }
    let slug = crate::review::workspaces::slug(name);
    (!slug.is_empty()).then_some(slug)
}

/// Makes a project called `name` in `parent`, adds it, and where asked
/// makes its repository on GitHub: `private` or `public`.
pub(super) fn new(core: &mut std::os::unix::net::UnixStream, name: &str, parent: &str, ignore: &str, github: Option<&str>) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || !super::valid_title(name) {
        return Err("Name the project, on one line.".into());
    }
    let ignored = IGNORES.iter().find(|(kind, _)| *kind == ignore).map(|(_, text)| *text).ok_or("Choose a .gitignore: none, general, node, python, rust, go or swift.")?;
    let base = expand(parent).ok_or("Choose a folder from / or from ~, as ~/Developer.")?;
    let folder = base.join(folder_name(name).ok_or("Name the project with a letter or a digit in it.")?);
    if folder.symlink_metadata().is_ok() {
        return Err(format!("{} is there already. Choose another name, or add that folder as it is.", tilde(&folder)));
    }
    fs::create_dir_all(&base).map_err(|_| format!("{} could not be made.", tilde(&base)))?;
    fs::create_dir(&folder).map_err(|_| format!("{} could not be made.", tilde(&folder)))?;
    let branch = git(&folder, &["config", "--get", "init.defaultBranch"], Duration::from_secs(5)).map(|b| b.trim().to_owned()).filter(|b| !b.is_empty()).unwrap_or_else(|| "main".into());
    let init = git_said(&folder, &["init", "--quiet", &format!("--initial-branch={branch}")], Duration::from_secs(20));
    if !init.ok {
        return Err(format!("Git could not start a repository: {}", init.err));
    }
    let _ = fs::write(folder.join("README.md"), format!("# {name}\n"));
    let mut files = vec!["README.md"];
    if !ignored.is_empty() {
        let _ = fs::write(folder.join(".gitignore"), ignored);
        files.push(".gitignore");
    }
    let mut add = vec!["add", "--force", "--"];
    add.extend(&files);
    let _ = git_said(&folder, &add, Duration::from_secs(20));
    let commit = git_said(&folder, &["commit", "--quiet", "--no-verify", "-m", "Initial commit"], Duration::from_secs(30));
    let mut note = String::new();
    if !commit.ok {
        note = if commit.err.contains("user.email") || commit.err.contains("identity") {
            "Made without a first commit: Git needs your name and email. Run git config --global user.name and user.email, then commit.".into()
        } else {
            format!("Made without a first commit: {}", commit.err)
        };
    }
    let root = folder.to_str().ok_or("Choose a UTF-8 folder name.")?.to_owned();
    let listing = super::exchange(core, false, &["add", &root])?;
    let workspace = workspace_of(&listing, &root).unwrap_or_default();
    let mut url = String::new();
    if let Some(visibility) = github {
        match publish_folder(&folder, visibility, name) {
            Ok(made) => url = made,
            Err(why) => note = if note.is_empty() { why } else { format!("{note} {why}") },
        }
    }
    if commit.ok {
        let first = git(&folder, &["rev-list", "--max-parents=0", "-n", "1", "HEAD"], Duration::from_secs(5)).unwrap_or_default();
        super::settings::note_identity(&root, first.trim(), &url);
    }
    Ok(format!(
        r#"{{"version":1,"workspace":{},"folder":{},"shown":{},"committed":{},"github":{},"note":{}}}"#,
        quoted(&workspace), quoted(&root), quoted(&tilde(&folder)), commit.ok, quoted(&url), quoted(&note)
    ))
}

fn workspace_of(listing: &str, folder: &str) -> Option<String> {
    use crate::json::{Kind, Value};
    let value = crate::json::parse(listing)?;
    let Value { kind: Kind::Array(items), .. } = value.get("workspaces")? else { return None };
    items.iter().find(|item| item.get("folder").and_then(Value::as_str) == Some(folder)).and_then(|item| item.get("id")?.as_str().map(str::to_owned))
}

/// A GitHub repository's name for `name`: letters, digits, `.`, `-`, `_`.
fn repo_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() || "._-".contains(c) {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').chars().take(100).collect()
}

/// Makes the repository of `folder` on GitHub, its `origin`, and pushes.
fn publish_folder(folder: &Path, visibility: &str, name: &str) -> Result<String, String> {
    let flag = match visibility {
        "private" => "--private",
        "public" => "--public",
        _ => return Err("Say private or public.".into()),
    };
    let repo = repo_name(name);
    if repo.is_empty() {
        return Err("Name the repository with letters or digits.".into());
    }
    let source = folder.to_str().ok_or("Choose a UTF-8 folder name.")?;
    let has_commit = git(folder, &["rev-parse", "--verify", "--quiet", "HEAD"], Duration::from_secs(5)).is_some();
    let mut args = vec!["repo", "create", repo.as_str(), flag, "--source", source, "--remote", "origin"];
    if has_commit {
        args.push("--push");
    }
    let said = gh(&args, Duration::from_secs(90)).ok_or("Install GitHub CLI (gh) on this computer to make the repository on GitHub.")?;
    if !said.ok {
        let why = if said.err.is_empty() { "GitHub did not say why.".to_owned() } else { said.err };
        // Made, and only the push failed: it is said as that.
        if let Some(url) = git(folder, &["remote", "get-url", "origin"], Duration::from_secs(5)).filter(|url| !url.trim().is_empty()) {
            return Err(format!("The repository was made at {}, but the push did not go: {why} Push from a Terminal with git push -u origin.", super::address::without_credentials(url.trim())));
        }
        return Err(format!("GitHub did not make the repository: {why}"));
    }
    let url = said.out.lines().map(str::trim).find(|line| line.starts_with("https://")).map(str::to_owned);
    Ok(url.unwrap_or_else(|| git(folder, &["remote", "get-url", "origin"], Duration::from_secs(5)).unwrap_or_default().trim().to_owned()))
}

/// Publishes the project at `root`, which has no remote yet.
pub(super) fn publish(root: &str, visibility: &str, name: Option<&str>) -> Result<String, String> {
    let folder = Path::new(root);
    if git(folder, &["remote"], Duration::from_secs(5)).is_some_and(|remotes| !remotes.trim().is_empty()) {
        return Err("This project has a remote already.".into());
    }
    let name = name.map(str::to_owned).unwrap_or_else(|| folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
    let url = publish_folder(folder, visibility, &name)?;
    let first = git(folder, &["rev-list", "--max-parents=0", "-n", "1", "HEAD"], Duration::from_secs(5)).unwrap_or_default();
    super::settings::note_identity(root, first.trim(), &url);
    Ok(format!(r#"{{"version":1,"github":{}}}"#, quoted(&url)))
}

/// What a project's page shows of the project at `root`: whether its folder
/// is there, its remote, default and other branches, the folders it could
/// bring along and how a copy of them would be made, the GitHub name a
/// branch can begin with, and where its workspaces go.
pub(super) fn about(root: &str) -> Result<String, String> {
    let folder = Path::new(root);
    let store = super::settings::load();
    if !folder.is_dir() {
        let found = find(root, &store);
        return Ok(format!(r#"{{"version":1,"root":{},"missing":true,"found":{}}}"#, quoted(root), found.map_or_else(|| "null".to_owned(), |f| quoted(&f))));
    }
    let limit = Duration::from_secs(8);
    let remote = git(folder, &["config", "--get", "remote.origin.url"], limit).map(|url| super::address::without_credentials(url.trim())).unwrap_or_default();
    let default = git(folder, &["symbolic-ref", "--quiet", "refs/remotes/origin/HEAD"], limit)
        .and_then(|name| name.trim().strip_prefix("refs/remotes/origin/").map(str::to_owned))
        .or_else(|| git(folder, &["symbolic-ref", "--quiet", "--short", "HEAD"], limit).map(|name| name.trim().to_owned()))
        .unwrap_or_default();
    let branches: Vec<String> = git(folder, &["for-each-ref", "--count=200", "--sort=-committerdate", "--format=%(refname:short)", "refs/heads", "refs/remotes"], limit)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|name| !name.is_empty() && !name.ends_with("/HEAD") && *name != "origin")
        .map(quoted)
        .collect();
    let first = git(folder, &["rev-list", "--max-parents=0", "-n", "1", "HEAD"], limit).unwrap_or_default();
    super::settings::note_identity(root, first.trim(), &remote);
    // Where the copies would go, Moonship's own folder too: whether that
    // disk shares blocks with the project's.
    let (workspaces, _) = store.workspaces_of(root);
    let base = super::tools::expand(&workspaces).unwrap_or_else(|| PathBuf::from(root));
    let copying = super::bring::copying(folder, &base);
    let candidates: Vec<String> = super::bring::candidates(folder)
        .into_iter()
        .map(|c| format!(r#"{{"path":{},"bytes":{},"more":{}}}"#, quoted(&c.path), c.bytes, c.more))
        .collect();
    let user = github_user(&store);
    Ok(format!(
        r#"{{"version":1,"root":{},"shown":{},"missing":false,"remote":{},"default":{},"branches":[{}],"candidates":[{}],"copying":"{}","user":{},"workspacesShown":{},"gh":{}}}"#,
        quoted(root), quoted(&tilde(folder)), quoted(&remote), quoted(&default), branches.join(","), candidates.join(","), copying.word(), quoted(&user), quoted(&super::settings::shown(&workspaces)), crate::agents::github_program().is_some()
    ))
}

/// The name of the person on GitHub, for a branch that begins with it:
/// as Git is told it, else as `gh` knows the one signed in, noted once.
pub(crate) fn github_user(store: &super::settings::Store) -> String {
    if !store.all.user.is_empty() {
        return store.all.user.clone();
    }
    let configured = git(Path::new("/"), &["config", "--get", "github.user"], Duration::from_secs(3)).map(|u| u.trim().to_owned()).filter(|u| !u.is_empty());
    let name = configured.or_else(|| {
        let said = gh(&["api", "--hostname", "github.com", "user", "--jq", ".login"], Duration::from_secs(6))?;
        said.ok.then(|| said.out.trim().to_owned()).filter(|login| !login.is_empty() && login.len() <= 39 && login.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
    });
    match name {
        Some(name) => {
            let mut changed = super::settings::load();
            name.clone_into(&mut changed.all.user);
            let _ = super::settings::store(&changed);
            name
        }
        None => String::new(),
    }
}

/// Where the folder of a project that moved is now: one with the same
/// first commit, else the same name, in the folders around where it was
/// and where projects go, a few deep.
pub(super) fn find(root: &str, store: &super::settings::Store) -> Option<String> {
    let old = Path::new(root);
    let name = old.file_name()?.to_str()?;
    let known = store.projects.get(root);
    let first = known.map(|p| p.first.as_str()).unwrap_or_default();
    let mut places: Vec<PathBuf> = old.ancestors().skip(1).take(2).map(Path::to_path_buf).collect();
    places.extend(expand(&store.projects_place()));
    places.extend(expand("~"));
    places.sort();
    places.dedup();
    let deadline = std::time::Instant::now() + Duration::from_secs(4);
    let mut by_name = None;
    for place in places {
        let mut stack = vec![(place, 0)];
        while let Some((dir, depth)) = stack.pop() {
            if std::time::Instant::now() > deadline {
                return by_name;
            }
            let Ok(entries) = fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                let Some(file) = path.file_name().and_then(|n| n.to_str()) else { continue };
                if file.starts_with('.') || matches!(file, "node_modules" | "target" | "Library" | "Moonship Workspaces") || !entry.file_type().is_ok_and(|t| t.is_dir()) || path == old {
                    continue;
                }
                if path.join(".git").is_dir() {
                    let same_first = !first.is_empty() && git(&path, &["rev-list", "--max-parents=0", "HEAD"], Duration::from_secs(3)).is_some_and(|roots| roots.lines().any(|line| line.trim() == first));
                    if same_first {
                        return path.to_str().map(str::to_owned);
                    }
                    if first.is_empty() && file == name && by_name.is_none() {
                        by_name = path.to_str().map(str::to_owned);
                    }
                } else if depth < 3 {
                    stack.push((path, depth + 1));
                }
            }
        }
    }
    by_name
}

/// The project's folder moved to `to`: its workspaces are joined to it
/// again, it is in the list there, and its settings go with it.
pub(super) fn relocate(core: &mut std::os::unix::net::UnixStream, root: &str, to: &str) -> Result<String, String> {
    let to_path = Path::new(to);
    if !to_path.join(".git").is_dir() {
        return Err("That folder holds no Git repository of its own.".into());
    }
    if Path::new(root).is_dir() {
        return Err("The project’s folder is still where it was.".into());
    }
    let store = super::settings::load();
    let first = store.projects.get(root).map(|p| p.first.clone()).unwrap_or_default();
    if !first.is_empty() && !git(to_path, &["rev-list", "--max-parents=0", "HEAD"], Duration::from_secs(5)).is_some_and(|roots| roots.lines().any(|line| line.trim() == first)) {
        return Err("That folder holds another repository: its first commit is not this project’s.".into());
    }
    // Git joins the workspaces to the folder where it is now.
    let listing = super::exchange(core, false, &["list"])?;
    let mut linked = Vec::new();
    let mut ids = Vec::new();
    let mut open = 0;
    if let Some(value) = crate::json::parse(&listing)
        && let Some(crate::json::Value { kind: crate::json::Kind::Array(items), .. }) = value.get("workspaces")
    {
        for item in items {
            let text = |key: &str| item.get(key).and_then(crate::json::Value::as_str).unwrap_or_default().to_owned();
            let folder = text("folder");
            if folder == root {
                ids.push(text("id"));
                if let Some(crate::json::Value { kind: crate::json::Kind::Array(terminals), .. }) = item.get("terminals") {
                    open += terminals.len();
                }
            } else if Path::new(&folder).join(".git").is_file() && fs::read_to_string(Path::new(&folder).join(".git")).is_ok_and(|link| link.contains(&format!("{root}/.git/worktrees/"))) {
                linked.push(folder);
            }
        }
    }
    // Its Terminals run in the folder it moved to: they keep the row it has.
    if open > 0 {
        return Err(if open == 1 { "Close the project’s Terminal first: 1 is open.".to_owned() } else { format!("Close the project’s Terminals first: {open} are open.") });
    }
    let mut repair = vec!["worktree", "repair", "--"];
    repair.extend(linked.iter().map(String::as_str));
    let repaired = linked.is_empty() || git_said(to_path, &repair, Duration::from_secs(30)).ok;
    let added = super::exchange(core, false, &["add", to])?;
    let workspace = workspace_of(&added, to).unwrap_or_default();
    for id in ids {
        let _ = super::exchange(core, false, &["forget", &id]);
    }
    super::settings::moved(root, to)?;
    let note = if repaired { String::new() } else { "Git could not join every workspace to the new folder: run git worktree repair in it.".to_owned() };
    Ok(format!(r#"{{"version":1,"workspace":{},"joined":{},"note":{}}}"#, quoted(&workspace), linked.len(), quoted(&note)))
}

/// Takes the project out of Moonship: every workspace of it leaves the
/// list, and its settings are forgotten. Nothing on the disk changes.
pub(super) fn remove(core: &mut std::os::unix::net::UnixStream, root: &str) -> Result<String, String> {
    let listing = super::exchange(core, false, &["list"])?;
    let value = crate::json::parse(&listing).ok_or(super::UPDATE)?;
    let Some(crate::json::Value { kind: crate::json::Kind::Array(items), .. }) = value.get("workspaces") else { return Err(super::UPDATE.into()) };
    let mut ids = Vec::new();
    let mut open = 0;
    for item in items {
        if item.get("root").and_then(crate::json::Value::as_str) != Some(root) {
            continue;
        }
        if let Some(crate::json::Value { kind: crate::json::Kind::Array(terminals), .. }) = item.get("terminals") {
            open += terminals.len();
        }
        ids.extend(item.get("id").and_then(crate::json::Value::as_str).map(str::to_owned));
    }
    if open > 0 {
        return Err(if open == 1 { "Close the project’s Terminal first: 1 is open.".to_owned() } else { format!("Close the project’s Terminals first: {open} are open.") });
    }
    // Workspaces that share a folder first, then the folders' own.
    for id in ids.iter().rev() {
        super::exchange(core, false, &["forget", id])?;
    }
    let mut store = super::settings::load();
    if store.projects.remove(root).is_some() {
        super::settings::store(&store)?;
    }
    Ok(format!(r#"{{"version":1,"removed":{}}}"#, ids.len()))
}

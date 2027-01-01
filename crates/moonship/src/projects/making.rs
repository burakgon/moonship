//! A project made new: its folder, Git and an empty first commit, and where
//! asked a repository of its own on GitHub; later a project with no remote
//! published there. What a project's page shows of it: its remote, branches
//! and the folders it could bring along. And a project whose folder moved,
//! found again by its first commit.
use super::catalog::gone;
use super::tools::{expand, gh, git, git_said, tilde};
use crate::json::quoted;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What Git leaves out of the commits of every new project, for this computer
/// alone (`.git/info/exclude`): a `.env` is not committed by accident, and
/// nothing of Moonship's stands in the folder.
const LEFT_OUT: &str = ".DS_Store\n*.log\n.env\n.env.*\n!.env.example\n";

/// The folder of a project called `name`, as tools accept one.
pub(crate) fn folder_name(name: &str) -> Option<String> {
    crate::app::new_work::spelling::folder(name)
}

/// What a new folder has.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Made {
    /// A repository, and its first commit.
    pub git: bool,
    pub commit: bool,
    /// Why it has not both, in one or two sentences.
    pub why: String,
}

/// Makes `folder`, where nothing is, and those above it, with Git and an
/// empty first commit that has `name` in it, so that branches and checkpoints
/// work in it from the first minute. Nothing else is put into it: what starts
/// a project refuses a folder that has something in it.
pub(crate) fn make(folder: &Path, name: &str) -> Result<Made, String> {
    let above = folder.parent().ok_or("Choose a folder from / or from ~, as ~/Developer.")?;
    fs::create_dir_all(above).map_err(|_| format!("{} could not be made.", tilde(above)))?;
    fs::create_dir(folder).map_err(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => is_there(folder),
        _ => format!("{} could not be made.", tilde(folder)),
    })?;
    Ok(with_git(folder, name))
}

/// Why no new project is made at `folder`.
pub(super) fn is_there(folder: &Path) -> String {
    format!("{} is there already.", tilde(folder))
}

/// Git and the first commit in `folder`, which is made: what is there of them
/// stays. A folder without either is a project all the same.
pub(crate) fn with_git(folder: &Path, name: &str) -> Made {
    if !super::tools::has_git() {
        return Made { why: "Made without Git, which is not on this computer: it has no branches and no checkpoints.".into(), ..Made::default() };
    }
    let branch = git(folder, &["config", "--get", "init.defaultBranch"], Duration::from_secs(5)).map(|b| b.trim().to_owned()).filter(|b| !b.is_empty()).unwrap_or_else(|| "main".into());
    let init = git_said(folder, &["init", "--quiet", &format!("--initial-branch={branch}")], Duration::from_secs(20));
    if !init.ok {
        return Made { why: format!("Made without Git: {}", init.err), ..Made::default() };
    }
    let info = folder.join(".git/info");
    let exclude = info.join("exclude");
    // What the person's own template of a repository says there stays.
    let mut left_out = fs::read_to_string(&exclude).unwrap_or_default();
    if !left_out.contains(LEFT_OUT) {
        if !left_out.is_empty() && !left_out.ends_with('\n') {
            left_out.push('\n');
        }
        let _ = fs::create_dir_all(&info).and_then(|()| super::tools::rewrite(&exclude, (left_out + LEFT_OUT).as_bytes()));
    }
    if git(folder, &["rev-parse", "--verify", "--quiet", "HEAD"], Duration::from_secs(5)).is_some() {
        return Made { git: true, commit: true, why: String::new() };
    }
    // Neither a key to sign it with nor a hook of the person's is asked: a
    // window waits for it, and there is nothing in it.
    let commit = git_said(folder, &["-c", "commit.gpgSign=false", "commit", "--quiet", "--allow-empty", "--no-verify", "-m", &format!("Begin {name}")], Duration::from_secs(30));
    let why = match &commit {
        said if said.ok => String::new(),
        said if said.err.contains("user.email") || said.err.contains("identity") => {
            "Made without a first commit: Git needs your name and email. Run git config --global user.name and user.email, then commit.".into()
        }
        said => format!("Made without a first commit: {}", said.err),
    };
    Made { git: true, commit: commit.ok, why }
}

/// Makes a project called `name` in `parent`, adds it, and where asked
/// makes its repository on GitHub: `private` or `public`.
pub(super) fn new(core: &mut std::os::unix::net::UnixStream, name: &str, parent: &str, github: Option<&str>) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || !super::valid_title(name) {
        return Err("Name the project, on one line.".into());
    }
    let base = expand(parent).ok_or("Choose a folder from / or from ~, as ~/Developer.")?;
    let folder = base.join(folder_name(name).ok_or("Name the project with a letter or a digit in it.")?);
    let folder = folder.to_str().ok_or("Choose a UTF-8 folder name.")?;
    let made = super::begin::new_project(core, folder, name).map_err(|why| if why == is_there(Path::new(folder)) { format!("{why} Choose another name, or add that folder as it is.") } else { why })?;
    let mut note = made.made.why;
    let mut url = String::new();
    if let Some(visibility) = github {
        match publish_folder(Path::new(&made.folder), visibility, name) {
            Ok(made) => url = made,
            Err(why) => note = if note.is_empty() { why } else { format!("{note} {why}") },
        }
        self::note(&made.folder);
    }
    Ok(format!(
        r#"{{"version":1,"workspace":{},"folder":{},"shown":{},"committed":{},"github":{},"note":{}}}"#,
        quoted(&made.id), quoted(&made.folder), quoted(&tilde(Path::new(&made.folder))), made.made.commit, quoted(&url), quoted(&note)
    ))
}

/// The workspace of `folder` in a list this computer's Core answered.
pub(super) fn workspace_of(listing: &str, folder: &str) -> Option<String> {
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
    let identity = identity(folder);
    if !identity.first.is_empty() {
        super::settings::note_identity(root, &identity);
    }
    Ok(format!(r#"{{"version":1,"github":{}}}"#, quoted(&url)))
}

/// What a project's page shows of the project at `root`: whether its folder
/// is there, its remote, default and other branches, the folders it could
/// bring along and how a copy of them would be made, the GitHub name a
/// branch can begin with, and where its workspaces go.
pub(super) fn about(core: &mut std::os::unix::net::UnixStream, root: &str) -> Result<String, String> {
    let folder = Path::new(root);
    let store = super::settings::load();
    if gone(root) || !folder.is_dir() {
        return Ok(format!(r#"{{"version":1,"root":{},"missing":true,{}}}"#, quoted(root), find(core, root, &store)?.json()));
    }
    let limit = Duration::from_secs(8);
    let identity = identity(folder);
    let remote = identity.remote.clone();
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
    if !identity.first.is_empty() {
        super::settings::note_identity(root, &identity);
    }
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
        quoted(root), quoted(&tilde(folder)), quoted(&remote), quoted(&default), branches.join(","), candidates.join(","), copying.word(), quoted(&user), quoted(&super::settings::shown(&workspaces)), crate::agents::github_program().is_ok_and(|gh| gh.is_some())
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
            let _ = super::settings::update(|store| {
                name.clone_into(&mut store.all.user);
                Ok(())
            });
            name
        }
        None => String::new(),
    }
}

/// What tells the repository at `folder` from another: its first commit,
/// its origin as the person set it, its Git folder on the disk, and where
/// its branches are.
pub(crate) fn identity(folder: &Path) -> super::settings::Identity {
    use std::os::unix::fs::MetadataExt;
    let limit = Duration::from_secs(8);
    let first = git(folder, &["rev-list", "--max-parents=0", "-n", "1", "HEAD"], limit).unwrap_or_default().trim().to_owned();
    let remote = git(folder, &["config", "--get", "remote.origin.url"], limit).map(|url| super::address::without_credentials(url.trim())).unwrap_or_default();
    let (device, inode) = folder.join(".git").symlink_metadata().map_or((0, 0), |meta| (meta.dev(), meta.ino()));
    let tips = git(folder, &["for-each-ref", "--format=%(objectname) %(refname)", "refs/heads"], limit)
        .map(|refs| crate::sys::sha256(refs.as_bytes()).iter().take(16).map(|b| format!("{b:02x}")).collect())
        .unwrap_or_default();
    super::settings::Identity { first, remote, device, inode, tips }
}

/// Notes what tells the repository at `folder` from a copy of it, as a
/// project's page does of the project's own: of one that is in a workspace
/// beside it, for the day its folder moved.
pub(super) fn note(folder: &str) {
    let identity = identity(Path::new(folder));
    if !identity.first.is_empty() {
        super::settings::note_identity(folder, &identity);
    }
}

/// Where a project whose folder moved may be now.
pub(super) enum Found {
    /// One folder holds its repository: the same first commit and origin;
    /// and whether it is the very folder that moved, which a copy is not.
    One(String, bool),
    /// Several do, and none is surely the one that moved: copies.
    Copies(Vec<String>),
    Nothing,
}

impl Found {
    pub fn json(&self) -> String {
        let (found, moved, copies) = match self {
            Found::One(path, moved) => (quoted(path), *moved, String::new()),
            Found::Copies(paths) => ("null".to_owned(), false, paths.iter().map(|path| quoted(path)).collect::<Vec<_>>().join(",")),
            Found::Nothing => ("null".to_owned(), false, String::new()),
        };
        format!(r#""found":{found},"moved":{moved},"copies":[{copies}]"#)
    }
}

/// The folders that are a project in Moonship already, or have settings of
/// one: never where another project moved. With each, whether it is in the
/// list itself, and not by a workspace alone that Git says is of it.
pub(super) fn listed(core: &mut std::os::unix::net::UnixStream, store: &super::settings::Store) -> Result<Vec<(String, bool)>, String> {
    let listing = super::exchange(core, false, &["list"])?;
    let value = crate::json::parse(&listing).ok_or(super::UPDATE)?;
    let Some(crate::json::Value { kind: crate::json::Kind::Array(items), .. }) = value.get("workspaces") else { return Err(super::UPDATE.into()) };
    let mut all: Vec<(String, bool)> = store.projects.keys().filter(|root| store.says_of(root)).map(|root| (root.clone(), false)).collect();
    for item in items {
        for (key, own) in [("root", false), ("folder", true)] {
            all.extend(item.get(key).and_then(crate::json::Value::as_str).map(|folder| (folder.to_owned(), own)));
        }
    }
    Ok(all)
}

/// How sure it is that `found` is the repository `known` tells of: none
/// where it is another, or nothing says it is the same.
fn same(known: &super::settings::Identity, found: &Path) -> Option<bool> {
    if known.first.is_empty() {
        return None;
    }
    let roots = git(found, &["rev-list", "--max-parents=0", "HEAD"], Duration::from_secs(3))?;
    if !roots.lines().any(|line| line.trim() == known.first) {
        return None;
    }
    let here = identity(found);
    if here.remote != known.remote {
        return None;
    }
    // A move keeps the Git folder; a copy is another, as a backup is. A
    // copy of a whole disk keeps the numbers, but is on another disk.
    let moved = known.inode != 0 && here.inode == known.inode && here.device == known.device;
    // Without an origin, the branches where they were, or the move itself.
    if known.remote.is_empty() && !moved && (known.tips.is_empty() || here.tips != known.tips) {
        return None;
    }
    Some(moved)
}

/// Where a link that was left in the place of the project at `root` leads,
/// which is where its folder is now.
fn led(root: &str) -> Option<String> {
    super::asked::real(root).filter(|now| now != root)
}

/// Whether the folder at `to` has the repository that the project at `root`
/// had, by the first commit; where that was never noted, any repository of
/// its own, or one of those that the project has inside it.
fn may_be(known: &super::settings::Identity, root: &str, to: &Path) -> bool {
    if known.first.is_empty() {
        return to.join(".git").is_dir() || super::repositories::inside(root).iter().any(|way| to.join(way).join(".git").exists());
    }
    git(to, &["rev-list", "--max-parents=0", "HEAD"], Duration::from_secs(5)).is_some_and(|roots| roots.lines().any(|line| line.trim() == known.first))
}

/// Where the folder of a project that moved is now: where a link in its
/// place leads; else the one folder with the same first commit and origin
/// around where it was and where projects go, a few deep; never one that is a
/// project already, and never one by its name alone.
pub(super) fn find(core: &mut std::os::unix::net::UnixStream, root: &str, store: &super::settings::Store) -> Result<Found, String> {
    let old = Path::new(root);
    let known = super::settings::identity_of(store, root);
    let led = led(root).filter(|now| may_be(&known, root, Path::new(now)));
    if known.first.is_empty() && led.is_none() {
        return Ok(Found::Nothing);
    }
    let mut listed = listed(core, store)?;
    listed.retain(|(folder, own)| *own || !store.came(root, folder));
    // Its own workspaces say already that it is there: Git goes by the link.
    if let Some(now) = led.filter(|now| !store.keeps_another(root, now) && !listed.iter().any(|(kept, own)| *own && kept == now)) {
        return Ok(Found::One(now, true));
    }
    let listed: Vec<String> = listed.into_iter().map(|(folder, _)| folder).collect();
    let mut places: Vec<PathBuf> = old.ancestors().skip(1).take(2).map(Path::to_path_buf).collect();
    places.extend(expand(&store.projects_place()));
    places.extend(expand("~"));
    places.sort();
    places.dedup();
    let deadline = std::time::Instant::now() + Duration::from_secs(4);
    let mut seen = std::collections::BTreeSet::new();
    let mut matched: Vec<(String, bool)> = Vec::new();
    'places: for place in places {
        let mut stack = vec![(place, 0)];
        while let Some((dir, depth)) = stack.pop() {
            if std::time::Instant::now() > deadline {
                break 'places;
            }
            let Ok(entries) = fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                let Some(file) = path.file_name().and_then(|n| n.to_str()) else { continue };
                if file.starts_with('.') || matches!(file, "node_modules" | "target" | "Library" | "Moonship Workspaces") || !entry.file_type().is_ok_and(|t| t.is_dir()) || path == old {
                    continue;
                }
                if path.join(".git").is_dir() {
                    let Some(text) = path.to_str() else { continue };
                    if !seen.insert(text.to_owned()) || listed.iter().any(|known| known == text) {
                        continue;
                    }
                    if let Some(moved) = same(&known, &path) {
                        matched.push((text.to_owned(), moved));
                    }
                } else if depth < 3 {
                    stack.push((path, depth + 1));
                }
            }
        }
    }
    let moved: Vec<&String> = matched.iter().filter(|(_, moved)| *moved).map(|(path, _)| path).collect();
    Ok(match (moved.as_slice(), matched.as_slice()) {
        ([one], _) => Found::One((*one).clone(), true),
        (_, [(one, moved)]) => Found::One(one.clone(), *moved),
        (_, []) => Found::Nothing,
        _ => Found::Copies(matched.into_iter().map(|(path, _)| path).take(4).collect()),
    })
}

/// Whether the repository at `to` is a copy of the one that stood at `from`,
/// and not that one moved: Git's own folder in it is another then. Its origin
/// may have another name since, as one has that was renamed there too. Of one
/// that was never noted nobody can say it.
pub(super) fn is_copy(known: &super::settings::Identity, from: &Path, to: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    if known.inode == 0 {
        return false;
    }
    let Ok(here) = to.join(".git").symlink_metadata() else { return true };
    // A disk can have another number once the computer has started again: that
    // of the place it stood in is the one to go by.
    let disk = || from.ancestors().find_map(|up| up.metadata().ok()).map(|meta| meta.dev());
    here.ino() != known.inode || here.dev() != known.device && Some(here.dev()) != disk()
}

/// How the repository at `to` differs from the one the project had, as a
/// person reads it before joining its workspaces to it; none where nothing
/// says it is another. Where the project's own name leads there by a link, as
/// it does after a move to another disk, all that was done by that name since
/// was done there: then only another origin says so.
fn difference(known: &super::settings::Identity, to: &Path, led: bool) -> Option<String> {
    if led && known.first.is_empty() {
        return None;
    }
    if known.first.is_empty() {
        return Some("Moonship never noted this project’s first commit, so it cannot tell whether that folder holds the same repository.".into());
    }
    let here = identity(to);
    let shown = |remote: &str| if remote.is_empty() { "none".to_owned() } else { remote.to_owned() };
    if here.remote != known.remote {
        return Some(format!("Its origin is {}; the project’s was {}.", shown(&here.remote), shown(&known.remote)));
    }
    if led {
        return None;
    }
    // A move keeps Git's folder; a copy, or a move to another disk, not.
    if known.inode != 0 && (here.inode != known.inode || here.device != known.device) {
        return Some("It is a copy of the project’s repository, not the folder that moved: Git’s own folder in it is another one. A move to another disk makes it so too.".into());
    }
    if known.remote.is_empty() && known.inode == 0 && (known.tips.is_empty() || here.tips != known.tips) {
        return Some("It has no origin, and its branches are not where the project’s were when Moonship last looked: it may be a copy.".into());
    }
    None
}

/// The workspaces Git keeps in `to` under the name of one in `linked`, but
/// for another folder: joined, it would be that one's. The first such, by
/// its folder.
fn in_the_way(to: &Path, linked: &[String], root: &str) -> Option<String> {
    for folder in linked {
        let Ok(link) = fs::read_to_string(Path::new(folder).join(".git")) else { continue };
        let Some(id) = link.trim().strip_prefix("gitdir:").map(str::trim).and_then(|dir| Path::new(dir).file_name()).and_then(|id| id.to_str()) else { continue };
        let Ok(kept) = fs::read_to_string(to.join(".git/worktrees").join(id).join("gitdir")) else { continue };
        let kept = Path::new(kept.trim());
        let ours = Path::new(folder).join(".git");
        // One inside the folder that moved went along with it.
        let same = kept == ours || kept.starts_with(root) || kept.canonicalize().ok().zip(ours.canonicalize().ok()).is_some_and(|(a, b)| a == b);
        if !same {
            return Some(folder.clone());
        }
    }
    None
}

/// What a person gave the project at `from`, beside its settings, goes along
/// to `to`. What they allowed in it does only where that is `surely` the same.
pub(super) fn follows(from: &str, to: &str, surely: bool) -> Result<(), String> {
    let all = [super::setup::moved(from, to), super::actions::moved(from, to, surely), super::started::moved(from, to), crate::tasks::store::moved(from, to)];
    all.into_iter().collect()
}

/// The folders by which something of that is kept, and their settings.
pub(super) fn given() -> std::collections::BTreeSet<String> {
    let kept = super::setup::load().into_keys().chain(super::actions::load().into_keys()).chain(super::started::load().projects.into_keys());
    kept.chain(crate::tasks::store::folders()).chain(super::settings::load().projects.into_keys()).collect()
}

/// The project's folder moved to `to`: its workspaces are joined to it
/// again, and those that have a worktree of a repository inside it; it is
/// in the list there, and its settings go with it. Where `to` may hold
/// another repository, nothing is done without `anyway`, and the answer
/// says how it differs. A project without Git is known by the repositories
/// it has in its folder.
pub(super) fn relocate(core: &mut std::os::unix::net::UnixStream, root: &str, to: &str, anyway: bool) -> Result<String, String> {
    let none = "That folder holds no Git repository of its own.";
    // As the list has it: its real path.
    let real = Path::new(to).canonicalize().map_err(|_| none)?;
    let to = real.to_str().ok_or(none)?;
    let to_path = real.as_path();
    let store = super::settings::read()?;
    let known = super::settings::identity_of(&store, root);
    let has = |way: &Path| to_path.join(way).join(".git").exists();
    let inside = if known.first.is_empty() { super::repositories::inside(root) } else { Vec::new() };
    let whole = to_path.join(".git").is_dir();
    if !to.starts_with('/') || !whole && !inside.iter().any(|way| has(way)) {
        return Err(if inside.is_empty() { none } else { "That folder holds none of the project’s repositories." }.into());
    }
    if !gone(root) {
        return Err("The project’s folder is still where it was.".into());
    }
    if store.keeps_another(root, to) {
        return Err(super::settings::TAKEN.into());
    }
    if !known.first.is_empty() && !may_be(&known, root, to_path) {
        return Err("That folder holds another repository: its first commit is not this project’s.".into());
    }
    // Git joins the workspaces to the folder where it is now, each worktree
    // in the repository it is of.
    let listing = super::exchange(core, false, &["list"])?;
    let mut linked: std::collections::BTreeMap<PathBuf, Vec<String>> = std::collections::BTreeMap::new();
    let mut open = 0;
    let by_link = led(root).as_deref() == Some(to);
    if let Some(value) = crate::json::parse(&listing)
        && let Some(crate::json::Value { kind: crate::json::Kind::Array(items), .. }) = value.get("workspaces")
    {
        for item in items {
            let text = |of: &crate::json::Value, key: &str| of.get(key).and_then(crate::json::Value::as_str).unwrap_or_default().to_owned();
            let folder = text(item, "folder");
            // Where a link in its old place leads there, its own workspaces say so.
            if folder == to || !by_link && text(item, "root") == to {
                return Err(super::catalog::moving::THERE.into());
            }
            if folder == root {
                if let Some(crate::json::Value { kind: crate::json::Kind::Array(terminals), .. }) = item.get("terminals") {
                    open += terminals.len();
                }
                continue;
            }
            let worktrees = match item.get("repositories") {
                Some(crate::json::Value { kind: crate::json::Kind::Array(several), .. }) => several.iter().map(|one| (text(one, "source"), text(one, "folder"))).collect(),
                _ => vec![(root.to_owned(), folder)],
            };
            for (source, mut folder) in worktrees {
                let Ok(way) = Path::new(&source).strip_prefix(root) else { continue };
                // One inside the folder is where that is now.
                super::repositories::follow(&mut folder, root, to);
                let link = Path::new(&folder).join(".git");
                if link.is_file() && fs::read_to_string(&link).is_ok_and(|link| link.contains(&format!("{source}/.git/worktrees/"))) {
                    let of = linked.entry(to_path.join(way)).or_default();
                    if !of.contains(&folder) {
                        of.push(folder);
                    }
                }
            }
        }
    }
    let differs = if whole {
        difference(&known, to_path, by_link)
    } else {
        let gone: Vec<&str> = inside.iter().filter(|way| !has(way)).filter_map(|way| way.to_str()).collect();
        (!gone.is_empty()).then(|| format!("Not in that folder: {}.", gone.join(", ")))
    };
    let surely = differs.is_none();
    if !anyway && let Some(differs) = differs {
        return Ok(format!(r#"{{"version":1,"differs":{}}}"#, quoted(&differs)));
    }
    // Never joined where that repository keeps a workspace of the same
    // name for another folder: its commits would go there.
    if let Some(folder) = linked.iter().find_map(|(of, folders)| in_the_way(of, folders, root)) {
        return Err(format!("The workspace at {} stands in the way: that folder’s Git keeps a workspace of the same name for another folder, so it is not the repository the project moved to.", tilde(Path::new(&folder))));
    }
    // Its Terminals run in the folder it moved to: they keep the row it has.
    if open > 0 {
        return Err(if open == 1 { "Close the project’s Terminal first: 1 is open.".to_owned() } else { format!("Close the project’s Terminals first: {open} are open.") });
    }
    let mut repaired = true;
    for (of, folders) in &linked {
        let mut repair = vec!["worktree", "repair", "--"];
        repair.extend(folders.iter().map(String::as_str));
        repaired &= git_said(of, &repair, Duration::from_secs(30)).ok;
        let was = Path::new(root).join(of.strip_prefix(to_path).unwrap_or(Path::new("")));
        for folder in folders {
            repaired &= says_where(Path::new(folder), &was, of);
        }
    }
    // Its settings are there before the list says that it is, and what else
    // is kept of it follows: where this ends in between, a Core that starts
    // sees to that.
    super::settings::goes(root, to)?;
    let older = |why: String| if why == super::UNKNOWN { super::UPDATE.to_owned() } else { why };
    let workspace = super::exchange(core, false, &["relocated", root, to]).map_err(older)?;
    let kept = follows(root, to, surely).and(super::settings::went(root));
    // Those in it are where they were in it, and are noted there.
    for way in super::repositories::inside(to) {
        note(&to_path.join(way).to_string_lossy());
    }
    let _ = super::exchange(core, false, &["list-changed"]);
    let mut note = if repaired { String::new() } else { "Git could not join every workspace to the new folder: run git worktree repair in it.".to_owned() };
    if let Err(why) = kept {
        note = [note, format!("Its settings stayed behind: {why}")].join(" ").trim().to_owned();
    }
    Ok(format!(r#"{{"version":1,"root":{},"workspace":{},"joined":{},"note":{}}}"#, quoted(to), quoted(&workspace), linked.values().map(Vec::len).sum::<usize>(), quoted(&note)))
}

/// Has the workspace in `folder` say that its repository, which was at `was`,
/// is at `is`. Git 2.54, which Macs have, repairs nothing where a link in the
/// old place leads to the new one: the workspace went on through the link, and
/// was in no repository any more once that was deleted.
fn says_where(folder: &Path, was: &Path, is: &Path) -> bool {
    let link = folder.join(".git");
    let at = |of: &Path| format!("gitdir: {}/", of.join(".git/worktrees").display());
    let Ok(said) = fs::read_to_string(&link) else { return false };
    said.strip_prefix(&at(was)).is_none_or(|name| super::tools::rewrite(&link, (at(is) + name).as_bytes()).is_ok())
}

#[cfg(test)]
mod tests {
    use super::super::settings::Identity;
    use super::*;
    use std::os::unix::fs::MetadataExt;

    /// Through the link that its repository left, as a Git that repairs
    /// nothing there leaves it, it stands; and without that link as well.
    #[test]
    fn a_workspace_needs_no_link_that_its_repository_left() {
        let dir = std::env::temp_dir().canonicalize().unwrap().join(format!("moonship-says-where-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let git = |at: &Path, args: &[&str]| {
            let mut git = std::process::Command::new(crate::review::ship::which::git());
            git.current_dir(at).args(["-c", "user.name=a", "-c", "user.email=a@example.com"]).args(args);
            git.env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_NOSYSTEM", "1").output().unwrap().status.success()
        };
        // One that is the project itself, and one in its folder.
        for way in ["", "server"] {
            let [was, is] = ["was", "is"].map(|name| dir.join(name).join(way));
            let workspace = dir.join(format!("work-{way}"));
            fs::create_dir_all(&was).unwrap();
            assert!(git(&was, &["init", "-q"]) && git(&was, &["commit", "-q", "--allow-empty", "-m", "Start"]) && git(&was, &["worktree", "add", "-q", workspace.to_str().unwrap()]));
            fs::rename(dir.join("was"), dir.join("is")).unwrap();
            std::os::unix::fs::symlink(dir.join("is"), dir.join("was")).unwrap();
            assert!(git(&workspace, &["status"]));
            assert!(says_where(&workspace, &was, &is));
            fs::remove_file(dir.join("was")).unwrap();
            assert!(git(&workspace, &["status"]), "{way:?}: {:?}", fs::read_to_string(workspace.join(".git")));
            // One that says so already, or is of another repository, stays as it is.
            let said = fs::read_to_string(workspace.join(".git")).unwrap();
            assert!(says_where(&workspace, &was, &dir) && fs::read_to_string(workspace.join(".git")).unwrap() == said);
            fs::remove_dir_all(&dir).unwrap();
        }
        assert!(!says_where(&dir, &dir, &dir), "there is no workspace");
    }

    #[test]
    fn a_copy_is_told_from_the_repository_that_moved_by_gits_own_folder() {
        let dir = std::env::temp_dir().join(format!("moonship-copy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let [old, moved, copy] = ["old", "moved", "copy"].map(|name| dir.join(name));
        [&moved, &copy].iter().for_each(|folder| fs::create_dir_all(folder.join(".git")).unwrap());
        let its = moved.join(".git").symlink_metadata().unwrap();
        let of = |device: u64, inode: u64| {
            let known = Identity { first: "9f3c".into(), remote: "git@example.com:o/old".into(), device, inode, ..Identity::default() };
            [&moved, &copy, &old].map(|to| is_copy(&known, &old, to))
        };
        assert_eq!(of(its.dev(), its.ino()), [false, true, true]);
        // The disk had another number before the computer started again.
        assert_eq!(of(its.dev() + 1, its.ino()), [false, true, true]);
        // One that was never noted.
        assert_eq!(of(0, 0), [false; 3]);
        let _ = fs::remove_dir_all(&dir);
    }
}

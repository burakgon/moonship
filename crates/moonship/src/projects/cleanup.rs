//! Workspaces that can go, proposed and never taken without a press: those
//! whose work was merged, and those untouched for a number of days, each
//! with why, what it holds and its size. What goes, goes by the Delete of
//! ADR 0014 with the key of its own plan: uncommitted files to Git's stash,
//! commits on their branch. A workspace with work nowhere else is shown
//! but not ticked. Only merged ones that hold nothing go by themselves, and
//! only where a person switched that on.
use super::deletion;
use super::tools::{gh, git};
use crate::json::{self, Kind, Value, quoted};
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// A workspace as the list tells it.
pub(super) struct Row {
    pub id: String,
    pub name: String,
    root: String,
    pub folder: String,
    pub branch: String,
    terminals: usize,
    /// Another workspace is in the same folder.
    shared: bool,
    /// The folder around the worktrees of a work of several repositories;
    /// else nothing.
    place: String,
    /// Each repository it has: the one its folder is, where it is no work of
    /// several.
    pub parts: Vec<Part>,
}

/// A worktree, and the folder of its repository in the project.
pub(super) struct Part {
    id: String,
    pub folder: String,
    pub source: String,
    pub branch: String,
}

impl Row {
    fn several(&self) -> bool {
        !self.place.is_empty()
    }

    /// Every folder it has files in, none inside another of them.
    fn folders(&self) -> Vec<&Path> {
        if !self.several() {
            return vec![Path::new(&self.folder)];
        }
        let place = Path::new(&self.place);
        let beside = self.parts.iter().map(|part| Path::new(&part.folder)).filter(|folder| !folder.starts_with(place));
        std::iter::once(place).chain(beside).collect()
    }
}

/// The workspaces of a list that Moonship made in a folder of their own, and
/// that no other is in.
fn rows(listing: &str) -> Vec<Row> {
    every(listing).into_iter().filter(|row| !row.shared).collect()
}

/// The same with those that share theirs.
pub(super) fn every(listing: &str) -> Vec<Row> {
    let Some(value) = json::parse(listing) else { return Vec::new() };
    let Some(Value { kind: Kind::Array(items), .. }) = value.get("workspaces") else { return Vec::new() };
    let flag = |item: &Value, key: &str| item.get(key).is_some_and(|v| matches!(v.kind, Kind::Bool) && &listing[v.start..v.end] == "true");
    items
        .iter()
        .filter(|item| flag(item, "deletable"))
        .filter_map(|item| {
            let text = |key: &str| item.get(key).and_then(Value::as_str).map(str::to_owned);
            let terminals = match item.get("terminals").map(|v| &v.kind) {
                Some(Kind::Array(ids)) => ids.len(),
                _ => 0,
            };
            let (id, root, folder, branch) = (text("id")?, text("root")?, text("folder")?, text("branch").unwrap_or_default());
            let place = text("place").unwrap_or_default();
            let parts = match item.get("repositories").map(|v| &v.kind) {
                Some(Kind::Array(all)) if !place.is_empty() => all.iter().filter_map(|one| {
                    let text = |key: &str| one.get(key).and_then(Value::as_str).map(str::to_owned);
                    Some(Part { id: text("id")?, folder: text("folder")?, source: text("source")?, branch: text("branch").unwrap_or_default() })
                }).collect(),
                _ => vec![Part { id: id.clone(), folder: folder.clone(), source: root.clone(), branch: branch.clone() }],
            };
            let row = Row { id, name: text("name")?, root, folder, branch, terminals, shared: flag(item, "shared"), place, parts };
            (row.root != row.folder).then_some(row)
        })
        .collect()
}

/// What one workspace holds and why it may go.
struct Found {
    row: Row,
    plan: Result<Plan, String>,
    merged: String,
    /// The repositories whose commits GitHub merged, by their ids.
    pushed: Vec<String>,
    /// When anything in it last changed: Git, a file Git sees, an agent's
    /// conversation; whether every file was looked at; whether an agent's
    /// program has a conversation of it open.
    touched: u64,
    whole: bool,
    talking: bool,
    bytes: u64,
    more: bool,
}

/// What Delete would do, as its first answer tells it.
struct Plan {
    key: String,
    fate: String,
    uncommitted: u64,
    /// The commits that are nowhere else, by the id of each repository.
    commits: Vec<(String, u64)>,
    lost: u64,
}

fn read_plan(answer: &str) -> Option<Plan> {
    let value = json::parse(answer)?;
    let of = |value: &Value, key: &str| value.get(key).filter(|v| matches!(v.kind, Kind::Number)).and_then(|v| answer[v.start..v.end].parse::<u64>().ok());
    let number = |key: &str| of(&value, key);
    let id = |value: &Value, key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
    let commits = match value.get("repositories").map(|v| &v.kind) {
        Some(Kind::Array(all)) => all.iter().map(|one| Some((id(one, "id")?, of(one, "commits")?))).collect::<Option<Vec<_>>>()?,
        _ => vec![(id(&value, "workspace")?, number("commits")?)],
    };
    let lost = match value.get("lost").map(|v| &v.kind) {
        Some(Kind::Array(names)) => names.len() as u64,
        _ => 0,
    } + number("more").unwrap_or(0);
    Some(Plan {
        key: value.get("key")?.as_str()?.to_owned(),
        fate: value.get("folder")?.as_str()?.to_owned(),
        uncommitted: number("uncommitted")?,
        commits,
        lost,
    })
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// When anything in Git last moved in `folder`: a commit, a checkout, a
/// file staged, or a file added or taken away at its top.
fn touched(folder: &Path) -> u64 {
    let modified = |path: &Path| path.metadata().ok().and_then(|meta| meta.modified().ok()).and_then(|at| at.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    let mut newest = modified(folder);
    if let Some(private) = git(folder, &["rev-parse", "--absolute-git-dir"], Duration::from_secs(5)) {
        let private = Path::new(private.trim());
        newest = newest.max(modified(&private.join("index"))).max(modified(&private.join("logs/HEAD"))).max(modified(&private.join("HEAD")));
    }
    if let Some(at) = git(folder, &["log", "-1", "--format=%ct", "HEAD"], Duration::from_secs(5)).and_then(|at| at.trim().parse::<u64>().ok()) {
        newest = newest.max(at);
    }
    newest
}

/// When what stands at the top of `folder` last changed.
fn modified_in(folder: &Path) -> u64 {
    let modified = |entry: std::fs::DirEntry| entry.path().symlink_metadata().ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok().map(|at| at.as_secs());
    std::fs::read_dir(folder).into_iter().flatten().flatten().filter_map(modified).max().unwrap_or(0)
}

/// When a file Git sees in `folder` last changed, those it keeps and those
/// it would: none where they could not all be read in time.
fn newest_file(folder: &Path, deadline: Instant) -> Option<u64> {
    let listed = git(folder, &["ls-files", "-z", "--cached", "--others", "--exclude-standard"], Duration::from_secs(10))?;
    let mut newest = 0;
    for (n, name) in listed.split('\0').filter(|name| !name.is_empty()).enumerate() {
        if n % 256 == 0 && Instant::now() > deadline {
            return None;
        }
        if let Some(at) = folder.join(name).symlink_metadata().ok().and_then(|meta| meta.modified().ok()).and_then(|at| at.duration_since(UNIX_EPOCH).ok()) {
            newest = newest.max(at.as_secs());
        }
    }
    Some(newest)
}

/// When an agent's conversation in `folder` was last used, as far as this
/// computer's agents keep them, and whether a program has one open now.
fn talked(folder: &Path, all: &[crate::conversations::Conversation]) -> (u64, bool) {
    all.iter().filter(|c| Path::new(&c.folder).starts_with(folder)).fold((0, false), |(at, open), c| (at.max(c.used / 1000), open || c.running))
}

/// The default branch of the project, as its remote names it; without one,
/// main or master as the project has it.
fn default_branch(root: &Path) -> Option<String> {
    let limit = Duration::from_secs(5);
    if let Some(name) = git(root, &["symbolic-ref", "--quiet", "refs/remotes/origin/HEAD"], limit) {
        return name.trim().strip_prefix("refs/remotes/origin/").map(str::to_owned);
    }
    ["main", "master"].into_iter().find(|name| git(root, &["show-ref", "--verify", "--quiet", &format!("refs/heads/{name}")], limit).is_some()).map(str::to_owned)
}

/// Where the commits a worktree was given are.
#[derive(Clone, Debug, PartialEq)]
enum Merged {
    /// In its own branch alone, as far as can be told.
    No,
    /// It was given none.
    Nothing,
    /// In the default branch, by its name.
    Here(String),
    /// GitHub merged them there.
    OnGithub(String),
}

/// Whether the work of `folder` is in the default branch of its repository:
/// its last commit is there, and it made one at all. Where Moonship did not
/// note where its branch began, as for a workspace made before 0.29, that
/// cannot be told, and it is not merged.
fn merged_here(root: &Path, folder: &Path, branch: &str, default: &str) -> Merged {
    if branch.is_empty() {
        return Merged::No;
    }
    let Some(head) = git(folder, &["rev-parse", "--verify", "--quiet", "HEAD"], Duration::from_secs(5)) else { return Merged::No };
    let Some(start) = git(root, &["config", "--local", "--get", &format!("branch.{branch}.moonshipStart")], Duration::from_secs(5)).filter(|start| !start.trim().is_empty()) else { return Merged::No };
    if head.trim() == start.trim() {
        return Merged::Nothing;
    }
    // On the remote's default branch, or on the project's own: either way
    // its commits are somewhere else than its branch.
    let there = [format!("refs/remotes/origin/{default}"), format!("refs/heads/{default}")].iter().any(|target| {
        git(root, &["show-ref", "--verify", "--quiet", target], Duration::from_secs(5)).is_some()
            && git(root, &["merge-base", "--is-ancestor", head.trim(), target], Duration::from_secs(10)).is_some()
    });
    if there { Merged::Here(default.to_owned()) } else { Merged::No }
}

/// Where a workspace as a whole was merged, in words: nowhere while one of
/// its repositories has commits that were not.
fn merged_whole(parts: &[Merged]) -> String {
    if parts.contains(&Merged::No) {
        return String::new();
    }
    let said = parts.iter().find_map(|part| match part {
        Merged::Here(default) => Some(default.clone()),
        Merged::OnGithub(default) => Some(format!("{default} on GitHub")),
        _ => None,
    });
    said.unwrap_or_default()
}

/// The branches GitHub merged, each with the last commit it merged: a
/// squash or a rebase counts only for that very commit.
fn merged_on_github(root: &Path) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    // As the person set it: an insteadOf of theirs may point elsewhere.
    let Some(origin) = git(root, &["config", "--get", "remote.origin.url"], Duration::from_secs(5)) else { return found };
    let Ok(repo) = super::github::repository(origin.trim()) else { return found };
    let Some(said) = gh(&["pr", "list", "--repo", &repo, "--state", "merged", "--limit", "100", "--json", "headRefName,headRefOid"], Duration::from_secs(12)) else { return found };
    if !said.ok {
        return found;
    }
    let Some(value) = json::parse(&said.out) else { return found };
    if let Kind::Array(items) = &value.kind {
        for item in items {
            if let (Some(name), Some(head)) = (item.get("headRefName").and_then(Value::as_str), item.get("headRefOid").and_then(Value::as_str)) {
                found.insert(name.to_owned(), head.to_owned());
            }
        }
    }
    found
}

/// The workspaces of the project at `of`, or of all with `all`, each with
/// what its Delete would do; and the rule each project has.
pub(super) fn propose(core: &mut UnixStream, of: &str) -> Result<String, String> {
    let listing = super::exchange(core, false, &["list"])?;
    let store = super::settings::load();
    let mut found = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(40);
    let wanted: Vec<Row> = rows(&listing).into_iter().filter(|row| of == "all" || row.root == of).collect();
    let roots: BTreeSet<String> = wanted.iter().map(|row| row.root.clone()).collect();
    let sources: BTreeSet<&str> = wanted.iter().flat_map(|row| &row.parts).map(|part| part.source.as_str()).collect();
    let defaults: BTreeMap<String, String> = sources.into_iter().map(|root| (root.to_owned(), default_branch(Path::new(root)).unwrap_or_else(|| "main".into()))).collect();
    let mut github: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    // Agents' conversations, wherever their programs run: a workspace one
    // was used in lately is not untouched.
    let conversations = if wanted.is_empty() { Vec::new() } else { super::resuming::homes(core).map(|others| crate::conversations::list(&others).0).unwrap_or_default() };
    for row in wanted {
        let plan = core.try_clone().map_err(|_| super::UPDATE.to_owned()).and_then(|stream| deletion::delete(stream, &row.id, None)).and_then(|answer| read_plan(&answer).ok_or_else(|| super::UPDATE.to_owned()));
        let mut look = |part: &Part| {
            let (source, folder) = (Path::new(&part.source), Path::new(&part.folder));
            let default = defaults.get(&part.source).cloned().unwrap_or_default();
            let here = merged_here(source, folder, &part.branch, &default);
            // Of several, one without a commit of its own has none to ask
            // for; one alone may be from before that was noted.
            if matches!(here, Merged::Here(_)) || part.branch.is_empty() || row.several() && here == Merged::Nothing {
                return here;
            }
            let on_github = github.entry(part.source.clone()).or_insert_with(|| merged_on_github(source));
            let head = git(folder, &["rev-parse", "--verify", "--quiet", "HEAD"], Duration::from_secs(5)).unwrap_or_default();
            if on_github.get(&part.branch).is_some_and(|merged| *merged == head.trim()) { Merged::OnGithub(default) } else { here }
        };
        let parts: Vec<Merged> = row.parts.iter().map(&mut look).collect();
        let folders = row.folders();
        let within = |most: u64| (Instant::now() + Duration::from_secs(most)).min(deadline.max(Instant::now()));
        let (mut bytes, mut more) = (0, false);
        for folder in folders.iter().filter(|folder| folder.is_dir()) {
            let (size, cut) = super::bring::size(folder, within(2));
            (bytes, more) = (bytes + size, more | cut);
        }
        let there: Vec<&Path> = row.parts.iter().map(|part| Path::new(&part.folder)).filter(|folder| !row.several() || folder.is_dir()).collect();
        let files: Option<Vec<u64>> = there.iter().map(|folder| if folder.is_dir() { newest_file(folder, within(3)) } else { None }).collect();
        let talks: Vec<(u64, bool)> = folders.iter().map(|folder| talked(folder, &conversations)).collect();
        let (used, talking) = (talks.iter().map(|(used, _)| *used).max().unwrap_or(0), talks.iter().any(|(_, talking)| *talking));
        // What stands beside the worktrees is in no repository.
        let beside = if row.several() { modified_in(Path::new(&row.place)) } else { 0 };
        let newest = files.iter().flatten().copied().max().unwrap_or(0);
        let touched = there.iter().map(|folder| touched(folder)).max().unwrap_or(0).max(newest).max(used).max(beside);
        // Commits GitHub merged as they are were pushed.
        let pushed = row.parts.iter().zip(&parts).filter(|(_, merged)| matches!(merged, Merged::OnGithub(_))).map(|(part, _)| part.id.clone()).collect();
        found.push(Found { touched, whole: files.is_some(), talking, plan, merged: merged_whole(&parts), pushed, row, bytes, more });
    }
    // Of several agents on one task, those whose work was not kept: a person
    // said so, whatever the rule is.
    let abreast = super::abreast::load();
    let all = every(&listing);
    let kept = |f: &Found| {
        let (folder, name) = abreast.kept_instead(&f.row.folder)?;
        Some(all.iter().find(|row| row.folder == folder).map_or(name, |row| row.name.as_str()))
    };
    let now = now();
    let items: Vec<String> = found
        .iter()
        .map(|f| {
            let (rule_merged, days, _) = store.rule_of(&f.row.root);
            let idle = now.saturating_sub(f.touched) / 86_400;
            let why = if rule_merged && !f.merged.is_empty() {
                format!("Merged into {}", f.merged)
            } else if let Some(kept) = kept(f) {
                format!("“{kept}” was kept")
            } else if days > 0 && f.touched > 0 && idle >= u64::from(days) {
                format!("Untouched for {idle} days")
            } else {
                String::new()
            };
            let (key, fate, holds, problem, safe, counts) = match &f.plan {
                Ok(plan) => {
                    let commits: u64 = plan.commits.iter().filter(|(id, _)| !f.pushed.contains(id)).map(|(_, commits)| commits).sum();
                    // Open Terminals are no work: Delete closes them, and
                    // says so. Only what would be gone keeps a tick off.
                    let mut holds = Vec::new();
                    if plan.uncommitted > 0 {
                        holds.push(if plan.uncommitted == 1 { "1 uncommitted file".to_owned() } else { format!("{} uncommitted files", plan.uncommitted) });
                    }
                    if commits > 0 {
                        holds.push(if commits == 1 { "1 commit only here".to_owned() } else { format!("{commits} commits only here") });
                    }
                    if plan.lost > 0 {
                        holds.push(if plan.lost == 1 { "1 ignored file only here".to_owned() } else { format!("{} ignored files only here", plan.lost) });
                    }
                    let safe = holds.is_empty() && plan.fate == "deleted";
                    (plan.key.clone(), plan.fate.clone(), holds.join(", "), String::new(), safe, (plan.uncommitted, commits, plan.lost))
                }
                Err(problem) => (String::new(), String::new(), String::new(), problem.clone(), false, (0, 0, 0)),
            };
            format!(
                r#"{{"id":{},"name":{},"root":{},"folder":{},"branch":{},"merged":{},"touched":{},"bytes":{},"more":{},"why":{},"holds":{},"terminals":{},"safe":{safe},"key":{},"fate":{},"problem":{},"uncommitted":{},"commits":{},"lost":{},"whole":{},"talking":{}}}"#,
                quoted(&f.row.id), quoted(&f.row.name), quoted(&f.row.root), quoted(&f.row.folder), quoted(&f.row.branch), quoted(&f.merged), f.touched, f.bytes, f.more, quoted(&why), quoted(&holds), f.row.terminals, quoted(&key), quoted(&fate), quoted(&problem), counts.0, counts.1, counts.2, f.whole, f.talking
            )
        })
        .collect();
    let rules: Vec<String> = roots
        .iter()
        .map(|root| {
            let (merged, days, auto) = store.rule_of(root);
            format!(r#"{}:{{"merged":{merged},"days":{days},"auto":{auto}}}"#, quoted(root))
        })
        .collect();
    Ok(format!(r#"{{"version":1,"now":{now},"rules":{{{}}},"workspaces":[{}],"last":{}}}"#, rules.join(","), items.join(","), last()))
}

/// Where the last cleanup that ran by itself is told.
fn last_path() -> Option<std::path::PathBuf> {
    let mut name = crate::restore::path()?.into_os_string();
    name.push(".projects.cleaned");
    Some(name.into())
}

fn last() -> String {
    let bytes = last_path().and_then(|path| super::catalog::read_private(&path, 64 << 10).ok().flatten()).unwrap_or_default();
    std::str::from_utf8(&bytes).ok().filter(|text| json::parse(text).is_some()).map_or_else(|| "null".to_owned(), |text| text.trim().to_owned())
}

/// The rows and the folders that tabs are in, by the files that bring them back
/// after a restart: of one that is not back yet the list shows nothing open.
/// None where one of these files cannot be read now.
fn in_tabs() -> Option<(BTreeSet<String>, Vec<PathBuf>)> {
    let (mut rows, mut folders) = (BTreeSet::new(), Vec::new());
    let Some(path) = crate::restore::path() else { return Some((rows, folders)) };
    let all = crate::restore::waits::waits(&path, (0, 0), &BTreeMap::new());
    for layout in all.sessions.iter().map(|session| &session.saved.layout) {
        rows.extend(layout.workspaces.values().cloned());
        folders.extend(layout.terminals().into_iter().filter_map(|id| layout.folder(id)).map(PathBuf::from));
    }
    all.unread.is_empty().then_some((rows, folders))
}

/// Deletes, one by one, the merged workspaces that hold nothing and in which
/// nothing changed for a day, of the projects whose rule says they go by
/// themselves, and notes what went.
pub(super) fn by_itself(core: &mut UnixStream) -> Result<String, String> {
    let store = super::settings::load();
    let any = store.projects.keys().any(|root| store.rule_of(root).2) || store.all.cleanup.auto == Some(true);
    // While the file does not read that says which repositories a workspace has,
    // the list shows one of them alone.
    let any = any && !super::repositories::unread();
    let (true, Some((rows, folders))) = (any, in_tabs()) else { return Ok(r#"{"version":1,"deleted":[]}"#.into()) };
    let proposed = propose(core, "all")?;
    let value = json::parse(&proposed).ok_or(super::UPDATE)?;
    let Some(Value { kind: Kind::Array(items), .. }) = value.get("workspaces") else { return Err(super::UPDATE.into()) };
    let mut deleted = Vec::new();
    for item in items {
        let text = |key: &str| item.get(key).and_then(Value::as_str).unwrap_or_default();
        let yes = |key: &str| item.get(key).is_some_and(|v| &proposed[v.start..v.end] == "true");
        // A Terminal a person has open is never closed by itself, and one that
        // is to come back finds its folder.
        let comes_back = rows.contains(text("id")) || folders.iter().any(|at| at.starts_with(text("folder")));
        let open = comes_back || item.get("terminals").is_none_or(|v| &proposed[v.start..v.end] != "0");
        // Nor a workspace someone worked in today, in Moonship or not: a
        // file, Git, or an agent's conversation; or one not looked at whole.
        let touched = item.get("touched").and_then(|v| proposed[v.start..v.end].parse::<u64>().ok()).unwrap_or(u64::MAX);
        let quiet = yes("whole") && !yes("talking") && now().saturating_sub(touched) >= 86_400;
        if !yes("safe") || open || !quiet || text("merged").is_empty() || !store.rule_of(text("root")).2 || !store.rule_of(text("root")).0 {
            continue;
        }
        // Nor one of several repositories where anything was written beside
        // them: nobody looks at what would be lost.
        let stream = || core.try_clone().map_err(|_| super::UPDATE);
        if deletion::untouched(stream()?, text("id")) && deletion::delete(stream()?, text("id"), Some(text("key"))).is_ok() {
            deleted.push(quoted(text("name")));
        }
    }
    let told = format!(r#"{{"at":{},"deleted":[{}]}}"#, now(), deleted.join(","));
    if !deleted.is_empty()
        && let Some(path) = last_path()
    {
        let _ = super::tools::write_whole(&path, told.as_bytes());
    }
    Ok(format!(r#"{{"version":1,{}"#, &told[1..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_workspace_moonship_made_in_a_folder_of_its_own_is_offered() {
        let listing = r#"{"version":1,"workspaces":[
            {"id":"a","name":"orbit","root":"/o","folder":"/o","branch":"main","terminals":[]},
            {"id":"b","name":"fix","root":"/o","folder":"/w/fix","branch":"ms/fix","terminals":[3,4],"deletable":true},
            {"id":"c","name":"mine","root":"/o","folder":"/elsewhere/mine","branch":"mine","terminals":[]},
            {"id":"d","name":"pair","root":"/o","folder":"/w/fix","branch":"ms/fix","terminals":[],"deletable":true,"shared":true},
            {"id":"e","name":"main twin","root":"/o","folder":"/o","branch":"main","terminals":[],"deletable":true,"shared":false}]}"#;
        let rows = rows(listing);
        assert_eq!(rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(), ["b"]);
        assert_eq!(rows[0].terminals, 2);
    }

    #[test]
    fn what_delete_would_keep_is_read_from_its_plan() {
        let plan = read_plan(r#"{"version":1,"key":"k","workspace":"w","name":"n","folder":"deleted","terminals":[],"uncommitted":2,"branch":"ms/n","commits":1,"lost":["a","b"],"more":3}"#).unwrap();
        assert_eq!((plan.key.as_str(), plan.fate.as_str(), plan.uncommitted, plan.commits, plan.lost), ("k", "deleted", 2, vec![("w".into(), 1)], 5));
        // Of several repositories, each one's.
        let plan = read_plan(r#"{"version":1,"key":"k","workspace":"w","name":"n","folder":"deleted","terminals":[],"uncommitted":2,"branch":"ms/n","commits":3,"lost":[],"more":0,"repositories":[{"id":"w","name":"web","commits":1},{"id":"s","name":"server","commits":2}],"loose":[]}"#).unwrap();
        assert_eq!(plan.commits, [("w".to_owned(), 1), ("s".to_owned(), 2)]);
    }

    #[test]
    fn a_workspace_is_merged_once_every_repository_with_commits_is() {
        let (here, github) = (Merged::Here("main".into()), Merged::OnGithub("trunk".into()));
        assert_eq!(merged_whole(&[Merged::Nothing]), "");
        assert_eq!(merged_whole(std::slice::from_ref(&here)), "main");
        assert_eq!(merged_whole(&[here.clone(), Merged::No]), "");
        assert_eq!(merged_whole(&[Merged::Nothing, github, here]), "trunk on GitHub");
        assert_eq!(merged_whole(&[Merged::Nothing, Merged::Nothing]), "");
    }

    #[test]
    fn the_worktrees_of_a_workspace_are_read_with_their_repositories() {
        let listing = r#"{"version":1,"workspaces":[{"id":"b","name":"fix","root":"/o/web","folder":"/w/fix/web","branch":"ms/fix","terminals":[],"deletable":true,"place":"/w/fix","repositories":[
            {"id":"b","name":"web","at":".","folder":"/w/fix/web","source":"/o/web","branch":"ms/fix"},{"id":"c","name":"server","at":"../server","folder":"/w/fix/server","source":"/o/server","branch":"ms/fix"}]}]}"#;
        let rows = rows(listing);
        assert_eq!(rows[0].parts.iter().map(|part| (part.id.as_str(), part.source.as_str())).collect::<Vec<_>>(), [("b", "/o/web"), ("c", "/o/server")]);
        assert_eq!(rows[0].folders(), [Path::new("/w/fix")]);
    }
}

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
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// A workspace as the list tells it.
struct Row {
    id: String,
    name: String,
    root: String,
    folder: String,
    branch: String,
    terminals: usize,
}

fn rows(listing: &str) -> Vec<Row> {
    let Some(value) = json::parse(listing) else { return Vec::new() };
    let Some(Value { kind: Kind::Array(items), .. }) = value.get("workspaces") else { return Vec::new() };
    let flag = |item: &Value, key: &str| item.get(key).is_some_and(|v| matches!(v.kind, Kind::Bool) && &listing[v.start..v.end] == "true");
    items
        .iter()
        .filter(|item| flag(item, "deletable") && !flag(item, "shared"))
        .filter_map(|item| {
            let text = |key: &str| item.get(key).and_then(Value::as_str).map(str::to_owned);
            let terminals = match item.get("terminals").map(|v| &v.kind) {
                Some(Kind::Array(ids)) => ids.len(),
                _ => 0,
            };
            let row = Row { id: text("id")?, name: text("name")?, root: text("root")?, folder: text("folder")?, branch: text("branch").unwrap_or_default(), terminals };
            (row.root != row.folder).then_some(row)
        })
        .collect()
}

/// What one workspace holds and why it may go.
struct Found {
    row: Row,
    plan: Result<Plan, String>,
    merged: String,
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
    commits: u64,
    lost: u64,
}

fn read_plan(answer: &str) -> Option<Plan> {
    let value = json::parse(answer)?;
    let number = |key: &str| value.get(key).filter(|v| matches!(v.kind, Kind::Number)).and_then(|v| answer[v.start..v.end].parse::<u64>().ok());
    let lost = match value.get("lost").map(|v| &v.kind) {
        Some(Kind::Array(names)) => names.len() as u64,
        _ => 0,
    } + number("more").unwrap_or(0);
    Some(Plan {
        key: value.get("key")?.as_str()?.to_owned(),
        fate: value.get("folder")?.as_str()?.to_owned(),
        uncommitted: number("uncommitted")?,
        commits: number("commits")?,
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

/// Whether the work of `folder` is in the project's default branch: its
/// last commit is there, and it made one at all. Where Moonship did not
/// note where its branch began, as for a workspace made before 0.29, that
/// cannot be told, and it is not merged.
fn merged_here(root: &Path, folder: &Path, branch: &str, default: &str) -> bool {
    if branch.is_empty() {
        return false;
    }
    let Some(head) = git(folder, &["rev-parse", "--verify", "--quiet", "HEAD"], Duration::from_secs(5)) else { return false };
    let Some(start) = git(root, &["config", "--local", "--get", &format!("branch.{branch}.moonshipStart")], Duration::from_secs(5)).filter(|start| !start.trim().is_empty()) else { return false };
    if head.trim() == start.trim() {
        return false;
    }
    // On the remote's default branch, or on the project's own: either way
    // its commits are somewhere else than its branch.
    [format!("refs/remotes/origin/{default}"), format!("refs/heads/{default}")].iter().any(|target| {
        git(root, &["show-ref", "--verify", "--quiet", target], Duration::from_secs(5)).is_some()
            && git(root, &["merge-base", "--is-ancestor", head.trim(), target], Duration::from_secs(10)).is_some()
    })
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
    let defaults: BTreeMap<String, String> = roots.iter().map(|root| (root.clone(), default_branch(Path::new(root)).unwrap_or_else(|| "main".into()))).collect();
    let mut github: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    // Agents' conversations, wherever their programs run: a workspace one
    // was used in lately is not untouched.
    let conversations = if wanted.is_empty() { Vec::new() } else { super::resuming::homes(core).map(|others| crate::conversations::list(&others).0).unwrap_or_default() };
    for row in wanted {
        let folder = Path::new(&row.folder);
        let plan = core.try_clone().map_err(|_| super::UPDATE.to_owned()).and_then(|stream| deletion::delete(stream, &row.id, None)).and_then(|answer| read_plan(&answer).ok_or_else(|| super::UPDATE.to_owned()));
        let default = defaults.get(&row.root).cloned().unwrap_or_default();
        let mut merged = if merged_here(Path::new(&row.root), folder, &row.branch, &default) { default.clone() } else { String::new() };
        if merged.is_empty() && !row.branch.is_empty() {
            let on_github = github.entry(row.root.clone()).or_insert_with(|| merged_on_github(Path::new(&row.root)));
            let head = git(folder, &["rev-parse", "--verify", "--quiet", "HEAD"], Duration::from_secs(5)).unwrap_or_default();
            if on_github.get(&row.branch).is_some_and(|merged| *merged == head.trim()) {
                merged = format!("{default} on GitHub");
            }
        }
        let (bytes, more) = if folder.is_dir() { super::bring::size(folder, (Instant::now() + Duration::from_secs(2)).min(deadline.max(Instant::now()))) } else { (0, false) };
        let files = if folder.is_dir() { newest_file(folder, (Instant::now() + Duration::from_secs(3)).min(deadline.max(Instant::now()))) } else { None };
        let (used, talking) = talked(folder, &conversations);
        let touched = touched(folder).max(files.unwrap_or(0)).max(used);
        found.push(Found { touched, whole: files.is_some(), talking, row, plan, merged, bytes, more });
    }
    let now = now();
    let items: Vec<String> = found
        .iter()
        .map(|f| {
            let (rule_merged, days, _) = store.rule_of(&f.row.root);
            let idle = now.saturating_sub(f.touched) / 86_400;
            let why = if rule_merged && !f.merged.is_empty() {
                format!("Merged into {}", f.merged)
            } else if days > 0 && f.touched > 0 && idle >= u64::from(days) {
                format!("Untouched for {idle} days")
            } else {
                String::new()
            };
            let (key, fate, holds, problem, safe, counts) = match &f.plan {
                Ok(plan) => {
                    // Open Terminals are no work: Delete closes them, and
                    // says so. Only what would be gone keeps a tick off.
                    let mut holds = Vec::new();
                    if plan.uncommitted > 0 {
                        holds.push(if plan.uncommitted == 1 { "1 uncommitted file".to_owned() } else { format!("{} uncommitted files", plan.uncommitted) });
                    }
                    // Commits GitHub merged as they are were pushed.
                    if plan.commits > 0 && !f.merged.ends_with("on GitHub") {
                        holds.push(if plan.commits == 1 { "1 commit only here".to_owned() } else { format!("{} commits only here", plan.commits) });
                    }
                    if plan.lost > 0 {
                        holds.push(if plan.lost == 1 { "1 ignored file only here".to_owned() } else { format!("{} ignored files only here", plan.lost) });
                    }
                    let safe = holds.is_empty() && plan.fate == "deleted";
                    let commits = if f.merged.ends_with("on GitHub") { 0 } else { plan.commits };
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

/// Deletes, one by one, the merged workspaces that hold nothing and in which
/// nothing changed for a day, of the projects whose rule says they go by
/// themselves, and notes what went.
pub(super) fn by_itself(core: &mut UnixStream) -> Result<String, String> {
    let store = super::settings::load();
    let any = store.projects.keys().any(|root| store.rule_of(root).2) || store.all.cleanup.auto == Some(true);
    if !any {
        return Ok(r#"{"version":1,"deleted":[]}"#.into());
    }
    let proposed = propose(core, "all")?;
    let value = json::parse(&proposed).ok_or(super::UPDATE)?;
    let Some(Value { kind: Kind::Array(items), .. }) = value.get("workspaces") else { return Err(super::UPDATE.into()) };
    let mut deleted = Vec::new();
    for item in items {
        let text = |key: &str| item.get(key).and_then(Value::as_str).unwrap_or_default();
        let yes = |key: &str| item.get(key).is_some_and(|v| &proposed[v.start..v.end] == "true");
        // A Terminal a person has open is never closed by itself.
        let open = item.get("terminals").is_none_or(|v| &proposed[v.start..v.end] != "0");
        // Nor a workspace someone worked in today, in Moonship or not: a
        // file, Git, or an agent's conversation; or one not looked at whole.
        let touched = item.get("touched").and_then(|v| proposed[v.start..v.end].parse::<u64>().ok()).unwrap_or(u64::MAX);
        let quiet = yes("whole") && !yes("talking") && now().saturating_sub(touched) >= 86_400;
        if !yes("safe") || open || !quiet || text("merged").is_empty() || !store.rule_of(text("root")).2 || !store.rule_of(text("root")).0 {
            continue;
        }
        let stream = core.try_clone().map_err(|_| super::UPDATE)?;
        if deletion::delete(stream, text("id"), Some(text("key"))).is_ok() {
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
        assert_eq!((plan.key.as_str(), plan.fate.as_str(), plan.uncommitted, plan.commits, plan.lost), ("k", "deleted", 2, 1, 5));
    }
}

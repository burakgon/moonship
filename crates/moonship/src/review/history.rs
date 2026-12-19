//! Historical patches are read-only. Only the host constructs Git
//! arguments. A selection identifies a revision in the current catalog.
//! Both endpoints are resolved before listing or reading files.
use super::*;
use crate::wire::Writer;
pub(super) const UNRELATED: &str = "These branches have no shared history. Choose another base.";
pub(super) const MISSING: &str = "The branch or commit moved. Open History and choose it again.";
pub(super) const NO_HISTORY: &str = "No commits yet. Make the first commit to see history.";
pub(super) const MAX_REFS: usize = 200;
pub(super) const MAX_COMMITS: usize = 100;
/// How far back a commit of a workspace is looked for, and how many of its
/// own are told.
const FAR: usize = 2000;
const OWN: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revision {
    pub key: [u8; 32],
    pub name: String,
    pub detail: String,
    pub short: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Catalog {
    pub branches: Vec<Revision>,
    pub commits: Vec<Revision>,
}

#[derive(Debug)]
pub(super) struct Version {
    pub(super) label: Revision,
    pub(super) head: String,
    pub(super) parent: Option<String>,
    pub(super) branch: bool,
    time: u64,
    /// Who wrote it, for a commit.
    author: String,
}
impl Version {
    fn new(
        root: &str,
        head: &str,
        parent: Option<&str>,
        name: &str,
        detail: &str,
        branch: bool,
    ) -> Self {
        let mut w = Writer::default();
        w.tag(if branch { 2 } else { 1 })
            .str(root)
            .str(head)
            .str(parent.unwrap_or(""));
        if branch {
            w.str(name).str(detail);
        }
        let key = sys::sha256(&w.finish());
        let short = if branch { parent.unwrap_or(head) } else { head };
        Self {
            label: Revision {
                key,
                name: name.chars().take(512).collect(),
                detail: detail.chars().take(320).collect(),
                short: short[..9].to_string(),
            },
            head: head.into(),
            parent: parent.map(str::to_string),
            branch,
            time: 0,
            author: String::new(),
        }
    }
}

pub(super) fn oid(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.bytes().all(|c| c.is_ascii_hexdigit())
}

fn commits(root: &str, most: usize, range: &str) -> Result<Vec<Version>> {
    let data = git(
        Path::new(root),
        &[
            "log",
            "--no-show-signature",
            "-z",
            &format!("--max-count={most}"),
            "--format=%H%x00%P%x00%an%x00%as%x00%s%x00%ct",
            range,
            "--",
        ],
        None,
        NO_HISTORY,
    )?;
    let text = String::from_utf8_lossy(&data);
    let mut fields = text.split_terminator('\0');
    let mut result = vec![];
    while let Some(id) = fields.next() {
        let parents = fields.next().ok_or(FAILED)?;
        let parent = parents.split_ascii_whitespace().next();
        let author = fields.next().ok_or(FAILED)?;
        let date = fields.next().ok_or(FAILED)?;
        let subject = fields.next().ok_or(FAILED)?;
        let time = fields.next().and_then(|time| time.parse().ok()).ok_or(FAILED)?;
        if !oid(id) || parent.is_some_and(|p| !oid(p)) || result.len() >= most {
            return Err(FAILED);
        }
        let title = if subject.is_empty() {
            "Untitled commit"
        } else {
            subject
        };
        let detail = format!("{author}  ·  {date}");
        result.push(Version { time, author: author.to_owned(), ..Version::new(root, id, parent, title, &detail, false) });
    }
    Ok(result)
}

/// The newest commits of what is checked out, `most` of them, newest
/// first: each one's whole hash, its subject, its author and when it was
/// made, in seconds. For "Start from" on the New workspace page (0.31).
pub(super) fn newest(root: &str, most: usize) -> Result<Vec<(String, String, String, u64)>> {
    Ok(commits(root, most, "HEAD")?
        .into_iter()
        .map(|v| {
            let author = v.label.detail.split("  ·  ").next().unwrap_or_default().to_owned();
            (v.head, v.label.name, author, v.time)
        })
        .collect())
}

pub(super) fn revisions(root: &str) -> Result<Vec<Version>> {
    let mut result = commits(root, MAX_COMMITS, "HEAD")?;
    let head = result.first().ok_or(NO_HISTORY)?.head.clone();
    result.extend(branches(root, &head)?);
    Ok(result)
}

pub(super) fn branches(root: &str, head: &str) -> Result<Vec<Version>> {
    let mut bases = references(root, head, &["refs/heads", "refs/remotes"])?;
    bases.sort_by_key(|v| match v.label.name.as_str() {
        "origin/main" => 0,
        "main" => 1,
        "origin/master" => 2,
        "master" => 3,
        _ => 4,
    });
    bases.truncate(MAX_REFS);
    Ok(bases)
}

fn references(root: &str, head: &str, places: &[&str]) -> Result<Vec<Version>> {
    let mut args = vec![
        "for-each-ref",
        "--format=%(objectname)%00%(refname)%00%(HEAD)%00%(symref)",
        "--sort=-committerdate",
    ];
    args.extend(places);
    let data = git(Path::new(root), &args, None, FAILED)?;
    let mut bases = Vec::new();
    for row in String::from_utf8_lossy(&data).lines() {
        let mut parts = row.split('\0');
        let id = parts.next().ok_or(FAILED)?;
        let reference = parts.next().ok_or(FAILED)?;
        let current = parts.next().ok_or(FAILED)?;
        let symref = parts.next().ok_or(FAILED)?;
        if !oid(id) || current == "*" || !symref.is_empty() {
            continue;
        }
        let (name, detail) = if let Some(n) = reference.strip_prefix("refs/heads/") {
            (n, "Local branch")
        } else if let Some(n) = reference.strip_prefix("refs/remotes/") {
            (n, "Remote branch")
        } else {
            continue;
        };
        if name.len() > 512 || name.contains('\u{fffd}') {
            continue;
        }
        bases.push(Version::new(root, head, Some(id), name, detail, true));
    }
    Ok(bases)
}

/// What a branch has of its own since the one it started from.
#[derive(Debug)]
pub(crate) struct Own {
    /// Of all of it together, for `Call::compare` like that of a commit.
    pub key: [u8; 32],
    /// Newest first.
    pub commits: Vec<Commit>,
    pub more: bool,
    pub added: usize,
    pub removed: usize,
}

#[derive(Debug)]
pub(crate) struct Commit {
    pub key: [u8; 32],
    pub subject: String,
    pub time: u64,
    /// Since 0.31: its whole hash and who wrote it.
    pub hash: String,
    pub author: String,
}

impl From<Version> for Commit {
    fn from(v: Version) -> Commit {
        Commit { key: v.label.key, subject: v.label.name, time: v.time, hash: v.head, author: v.author }
    }
}

/// The commits of what is checked out that no remote branch has, of the
/// newest 1000; none where the repository has no remote branch at all.
pub(crate) fn unpushed(root: &str) -> Option<std::collections::HashSet<String>> {
    let remotes = git(Path::new(root), &["for-each-ref", "--count=1", "--format=%(refname)", "refs/remotes"], None, FAILED).ok()?;
    if remotes.is_empty() {
        return None;
    }
    let data = git(Path::new(root), &["rev-list", "--max-count=1000", "HEAD", "--not", "--remotes"], None, FAILED).ok()?;
    Some(String::from_utf8_lossy(&data).lines().filter(|id| oid(id)).map(str::to_owned).collect())
}

/// The branch's commits after the newest `skip`, at most `count`: its own
/// since `base` where that is known, else all it has; and whether there are
/// more.
pub(crate) fn page(root: &str, head: &str, base: &str, skip: usize, count: usize) -> Result<(Vec<Commit>, bool)> {
    if head.is_empty() {
        return Ok((Vec::new(), false));
    }
    let names = [format!("refs/remotes/origin/{base}"), format!("refs/heads/{base}")];
    let mut found = if base.is_empty() { Vec::new() } else { references(root, head, &[&names[0], &names[1]])? };
    found.retain(|v| v.label.name == base || v.label.name.strip_prefix("origin/") == Some(base));
    let range = match found.into_iter().min_by_key(|v| v.label.name == base).and_then(|whole| whole.parent) {
        Some(start) => format!("{start}..{head}"),
        None => head.to_owned(),
    };
    let wanted = skip + count + 1;
    let mut all = commits(root, wanted, &range)?;
    let more = all.len() > skip + count;
    all.truncate(skip + count);
    Ok((all.into_iter().skip(skip).map(Commit::from).collect(), more))
}

/// None where the base is not in this clone, or before the first commit.
pub(crate) fn own(root: &str, head: &str, base: &str) -> Result<Option<Own>> {
    if head.is_empty() {
        return Ok(None);
    }
    let names = [format!("refs/remotes/origin/{base}"), format!("refs/heads/{base}")];
    let mut found = references(root, head, &[&names[0], &names[1]])?;
    // A name is also the folder of others: origin/main of origin/main/one.
    found.retain(|v| v.label.name == base || v.label.name.strip_prefix("origin/") == Some(base));
    let Some(whole) = found.into_iter().min_by_key(|v| v.label.name == base) else { return Ok(None) };
    let start = whole.parent.as_deref().ok_or(FAILED)?;
    let mut commits = commits(root, OWN + 1, &format!("{start}..{head}"))?;
    let more = commits.len() > OWN;
    commits.truncate(OWN);
    let range = format!("{start}...{head}");
    let args = ["diff", "--shortstat", "--no-ext-diff", "--no-textconv", "--find-renames", "--ignore-submodules=all", &range, "--"];
    let total = git(Path::new(root), &args, None, UNRELATED)?;
    let total = String::from_utf8_lossy(&total);
    let lines = |word: &str| {
        total.split(',').find(|part| part.contains(word)).and_then(|part| part.split_whitespace().next()?.parse().ok()).unwrap_or(0)
    };
    Ok(Some(Own {
        key: whole.label.key,
        commits: commits.into_iter().map(Commit::from).collect(),
        more,
        added: lines("insertion"),
        removed: lines("deletion"),
    }))
}

/// The newest commits of what is checked out, for a branch that has none of
/// its own: the "Recent commits" of Orca's change scope
/// (src/renderer/.../panel/change-scope-menu.tsx). Their keys are those
/// `Call::compare` knows, as `revisions` lists them.
pub(crate) fn recent(root: &str, head: &str) -> Result<Vec<Commit>> {
    if head.is_empty() {
        return Ok(Vec::new());
    }
    Ok(commits(root, OWN, "HEAD")?.into_iter().map(Commit::from).collect())
}

/// What a saved workspace's branch can be compared with (0.31): every
/// other branch, remote ones too, and its last commits, each as a base:
/// what changed since the two parted.
pub(super) fn bases(root: &str) -> Result<Catalog> {
    let known = commits(root, MAX_COMMITS, "HEAD")?;
    let head = known.first().ok_or(NO_HISTORY)?.head.clone();
    let branches = references(root, &head, &["refs/heads", "refs/remotes"])?;
    Ok(Catalog { branches: branches.into_iter().take(MAX_REFS).map(|v| v.label).collect(), commits: commit_bases(root, &head, &known).into_iter().map(|v| v.label).collect() })
}

/// Commits as bases to compare the branch with.
fn commit_bases(root: &str, head: &str, known: &[Version]) -> Vec<Version> {
    known.iter().skip(1).take(MAX_COMMITS).map(|v| Version::new(root, head, Some(&v.head), &v.label.name, "Commit", true)).collect()
}

pub(super) fn catalog(root: &str) -> Result<Catalog> {
    let mut menu = Catalog::default();
    for v in revisions(root)? {
        if v.branch {
            menu.branches.push(v.label)
        } else {
            menu.commits.push(v.label)
        }
    }
    Ok(menu)
}

fn changed(root: &str, name: String, bytes: &[u8]) -> Result<List> {
    let mut files = vec![];
    if !bytes.is_empty() {
        let text = std::str::from_utf8(bytes).map_err(|_| UNSUPPORTED)?;
        let mut fields = text.strip_suffix('\0').ok_or(FAILED)?.split('\0');
        while let Some(code) = fields.next() {
            let status = code.chars().next().ok_or(FAILED)?;
            if !"MADRTC".contains(status) || !code[1..].bytes().all(|b| b.is_ascii_digit()) {
                return Err(FAILED);
            }
            let mut take = || {
                fields
                    .next()
                    .filter(|s| valid_path(s))
                    .map(str::to_owned)
                    .ok_or(UNSUPPORTED)
            };
            let from = if matches!(status, 'R' | 'C') {
                Some(take()?)
            } else {
                None
            };
            let path = take()?;
            files.push(File {
                status,
                staged: false,
                path,
                from,
            });
            if files.len() > 10000 {
                return Err(MANY);
            }
        }
    }
    Ok(List {
        root: root.into(),
        branch: name,
        files,
    })
}

pub(super) struct Comparison {
    pub list: List,
    parent: Option<String>,
    head: String,
}

impl Comparison {
    fn args(&self, patch: bool) -> Vec<&str> {
        let mut args = if self.parent.is_some() {
            vec!["diff"]
        } else {
            vec!["diff-tree", "--no-commit-id", "--root", "-r"]
        };
        args.extend([
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--no-relative",
            "--ignore-submodules=all",
            "--find-renames",
        ]);
        if patch {
            args.extend([
                "--patch",
                "--full-index",
                "--unified=3",
                "--no-color-moved",
                "--src-prefix=a/",
                "--dst-prefix=b/",
            ]);
        } else {
            args.extend(["--name-status", "-z"]);
        }
        if let Some(base) = self.parent.as_deref() {
            args.push(base);
        }
        args.extend([self.head.as_str(), "--"]);
        args
    }
    pub fn resolve(root: &str, key: [u8; 32]) -> Result<Self> {
        Self::find(root, revisions(root)?, key)
    }
    /// Also beyond what the catalog offers.
    pub fn of_workspace(root: &str, key: [u8; 32]) -> Result<Self> {
        let mut known = commits(root, FAR, "HEAD")?;
        let head = known.first().ok_or(NO_HISTORY)?.head.clone();
        let bases = commit_bases(root, &head, &known[..known.len().min(MAX_COMMITS)]);
        known.extend(bases);
        known.extend(references(root, &head, &["refs/heads", "refs/remotes"])?);
        Self::find(root, known, key)
    }
    fn find(root: &str, known: Vec<Version>, key: [u8; 32]) -> Result<Self> {
        let v = known
            .into_iter()
            .find(|rev| rev.label.key == key)
            .ok_or(MISSING)?;
        let folder = Path::new(root);
        let (parent, name) = if v.branch {
            let base = git(
                folder,
                &["merge-base", &v.head, v.parent.as_deref().ok_or(MISSING)?],
                None,
                UNRELATED,
            )?;
            let base = std::str::from_utf8(&base).map_err(|_| FAILED)?.trim();
            if !oid(base) {
                return Err(FAILED);
            }
            (
                Some(base.to_owned()),
                format!("{} → {}", v.label.name, &v.head[..9]),
            )
        } else {
            (v.parent, format!("{}  ·  {}", v.label.short, v.label.name))
        };
        let mut comparison = Self {
            list: List {
                root: root.into(),
                branch: String::new(),
                files: vec![],
            },
            head: v.head,
            parent,
        };
        let data = git(folder, &comparison.args(false), None, FAILED)?;
        comparison.list = changed(root, name, &data)?;
        Ok(comparison)
    }
    /// What lies between two trees of the repository: what one turn of a
    /// chat changed, as its checkpoints kept the files (0.29).
    pub fn of_trees(root: &str, from: &str, to: &str) -> Result<Self> {
        let tree = |id: &str| oid(id) && git(Path::new(root), &["cat-file", "-t", id], None, MISSING).is_ok_and(|kind| kind.trim_ascii() == b"tree");
        if !tree(from) || !tree(to) {
            return Err(MISSING);
        }
        let mut comparison = Self { list: List { root: root.into(), branch: String::new(), files: vec![] }, parent: Some(from.to_owned()), head: to.to_owned() };
        let data = git(Path::new(root), &comparison.args(false), None, FAILED)?;
        comparison.list = changed(root, String::new(), &data)?;
        Ok(comparison)
    }
    /// A picture as the change found it, or left it (0.31): nothing where
    /// that side has no such file.
    pub fn blob(&self, file: &File, after: bool) -> Result<Vec<u8>> {
        let (gone, rev, path) = if after {
            (file.status == 'D', Some(self.head.as_str()), file.path.as_str())
        } else {
            (file.status == 'A', self.parent.as_deref(), file.from.as_deref().unwrap_or(&file.path))
        };
        let Some(rev) = rev.filter(|_| !gone) else { return Ok(Vec::new()) };
        super::changed::blob(Path::new(&self.list.root), rev, path)
    }
    pub fn preview(&self, file: &File, shape: u8) -> Result<Patch> {
        let mut args = self.args(true);
        // Before the revisions and their paths.
        let mut rest = args.split_off(args.iter().position(|arg| *arg == "--src-prefix=a/").map_or(args.len(), |at| at + 2));
        super::shape(&mut args, shape);
        args.append(&mut rest);
        if let Some(path) = file.from.as_deref() {
            args.push(path)
        }
        args.push(&file.path);
        let root = Path::new(&self.list.root);
        let data = git(root, &args, None, FAILED)?;
        super::shaped(root, file, data, shape)
    }
}

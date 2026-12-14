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
        }
    }
}

pub(super) fn oid(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.bytes().all(|c| c.is_ascii_hexdigit())
}

pub(super) fn revisions(root: &str) -> Result<Vec<Version>> {
    let folder = Path::new(root);
    let data = git(
        folder,
        &[
            "log",
            "--no-show-signature",
            "-z",
            "--max-count=100",
            "--format=%H%x00%P%x00%an%x00%as%x00%s",
            "HEAD",
            "--",
        ],
        None,
        NO_HISTORY,
    )?;
    let text = String::from_utf8_lossy(&data);
    let mut fields = text.strip_suffix('\0').ok_or(NO_HISTORY)?.split('\0');
    let mut result = vec![];
    while let Some(id) = fields.next() {
        let parents = fields.next().ok_or(FAILED)?;
        let parent = parents.split_ascii_whitespace().next();
        let author = fields.next().ok_or(FAILED)?;
        let date = fields.next().ok_or(FAILED)?;
        let subject = fields.next().ok_or(FAILED)?;
        if !oid(id) || parent.is_some_and(|p| !oid(p)) || result.len() >= MAX_COMMITS {
            return Err(FAILED);
        }
        let title = if subject.is_empty() {
            "Untitled commit"
        } else {
            subject
        };
        result.push(Version::new(
            root,
            id,
            parent,
            title,
            &format!("{author}  ·  {date}"),
            false,
        ));
    }
    let head = result.first().ok_or(NO_HISTORY)?.head.clone();
    result.extend(branches(root, &head)?);
    Ok(result)
}

pub(super) fn branches(root: &str, head: &str) -> Result<Vec<Version>> {
    let data = git(
        Path::new(root),
        &[
            "for-each-ref",
            "--format=%(objectname)%00%(refname)%00%(HEAD)%00%(symref)",
            "--sort=-committerdate",
            "refs/heads",
            "refs/remotes",
        ],
        None,
        FAILED,
    )?;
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
        let v = revisions(root)?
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
    pub fn preview(&self, file: &File) -> Result<Patch> {
        let mut args = self.args(true);
        if let Some(path) = file.from.as_deref() {
            args.push(path)
        }
        args.push(&file.path);
        let root = Path::new(&self.list.root);
        let data = git(root, &args, None, FAILED)?;
        finish_patch(root, file, data)
    }
}

//! Everything available without a network request. Work from the same
//! checkout and destination that a confirmation will have to pass.
use super::*;
use crate::sys::document;
use std::io::Read;

#[derive(Debug, Default)]
pub(crate) struct Progress {
    pub branch: String,
    pub head: String,
    pub base: String,
    pub chosen: bool,
    pub files: usize,
    pub lines_complete: bool,
    pub added: usize,
    pub removed: usize,
    pub ahead: usize,
    pub blocked: bool,
    pub behind: bool,
    pub published: bool,
    pub push: Option<Push>,
    pub reason: &'static str,
}

/// Prefer the recorded start. Without one, follow the same convention
/// as New workspace until GitHub can tell us its default.
fn base(root: &str, repo: &Checkout) -> Result<(String, String, bool)> {
    let setting = |name: &str| repo.config.get(&format!("branch.{}.{}", repo.branch, name));
    let start = setting("moonshipbase").filter(|s| safe(s));
    let cloned = read(root, &["symbolic-ref", "-q", "refs/remotes/origin/HEAD"]).unwrap_or_default();
    let cloned = cloned.trim().strip_prefix("refs/remotes/origin/");
    let names: Vec<_> = if let Some(name) = start {
        vec![name]
    } else {
        cloned.into_iter().chain(["main", "master", &repo.branch]).filter(|s| safe(s)).collect()
    };
    let refs: Vec<_> = names.iter().flat_map(|name| [
        format!("refs/remotes/origin/{name}"), format!("refs/heads/{name}"),
    ]).collect();
    let mut args = vec!["for-each-ref", "--format=%(refname)%00%(objectname)"];
    args.extend(refs.iter().map(String::as_str));
    let output = read(root, &args)?;
    for (pair, name) in refs.as_chunks::<2>().0.iter().zip(names) {
        for full in pair {
            if let Some(hash) = output.lines().find_map(|s| s.strip_prefix(full)?.strip_prefix('\0'))
                && oid(hash)
            {
                return Ok((name.into(), hash.into(), start.is_some()));
            }
        }
    }
    // A renamed or pruned local branch can still be the intended
    // destination on GitHub. Keep the name and count from creation.
    let first = setting("moonshipstart").filter(|s| oid(s)).unwrap_or_default();
    Ok((start.unwrap_or(&repo.branch).into(), first.into(), start.is_some()))
}

/// Whether Moonship made this branch and nothing was committed on it yet.
pub(super) fn untouched(root: &str, repo: &Checkout) -> Result<bool> {
    let (base, start, made) = base(root, repo)?;
    if !made || base == repo.branch || start.is_empty() || repo.state.head.is_empty() {
        return Ok(false);
    }
    let own = format!("{start}..{}", repo.state.head);
    Ok(read(root, &["rev-list", "--count", "--max-count=1", &own, "--"])?.trim() == "0")
}

pub(crate) fn progress(root: &str) -> Result<Progress> {
    let repo = inspect(root, publish::HOOKS)?;
    let (base, start, chosen) = base(root, &repo)?;
    let mut p = Progress {
        chosen,
        branch: repo.branch.clone(), head: repo.state.head.clone(), base, ..Progress::default()
    };
    p.changes(root)?;
    if repo.busy || p.blocked {
        p.blocked = true;
        p.reason = if repo.busy { IN_PROGRESS } else { CONFLICT };
        return Ok(p);
    }
    match publish::preview(root, repo) {
        Ok(push) => p.push = Some(push),
        Err(reason) => p.reason = reason,
    }
    let tracking = p.push.as_ref().and_then(|push| {
        let name = format!("refs/remotes/{}/{}\0", push.remote, push.target);
        push.tracking.lines().find_map(|s| s.strip_prefix(&name)).filter(|s| oid(s))
    });
    let tracking = tracking.map(str::to_owned);
    p.compare(root, tracking.as_deref(), &start)?;
    Ok(p)
}

impl Progress {
    /// An unfetched remote tip may not exist here. Never fetch implicitly
    /// or suggest overwriting it on the strength of a stale tracking ref.
    pub(crate) fn compare(&mut self, root: &str, tracking: Option<&str>, start: &str) -> Result<()> {
        self.published = tracking.is_some();
        self.behind = false;
        if self.head.is_empty() || tracking == Some(&self.head) {
            self.ahead = 0;
            return Ok(());
        }
        let relative = tracking.or_else(|| (self.base != self.branch).then_some(start));
        if let Some(other) = relative.filter(|s| !s.is_empty()) {
            let range = format!("{}...{other}", self.head);
            let counts = read(root, &["rev-list", "--left-right", "--count", &range, "--"])?;
            let (ahead, behind) = counts.trim().split_once('\t').ok_or(READ)?;
            self.ahead = ahead.parse().map_err(|_| READ)?;
            self.behind = self.published && behind != "0";
        } else {
            self.ahead = read(root, &["rev-list", "--count", &self.head, "--"])?.trim().parse().map_err(|_| READ)?;
        }
        Ok(())
    }

    pub(crate) fn already_in(&self, root: &str, base: &str) -> bool {
        base == self.head || read(root, &["merge-base", "--is-ancestor", &self.head, base]).is_ok()
    }

    /// Summarize only the commits in this proposal. If GitHub knows a
    /// newer base than this clone, offer just the tip instead of including
    /// unrelated history or fetching objects for a preview.
    pub(crate) fn subjects(&self, root: &str, start: &str) -> Result<Vec<String>> {
        let range = format!("{start}..{}", self.head);
        let log = |limit, revision: &str| read(root, &[
            "log", "--no-show-signature", "-z", "--format=%s", limit, revision, "--",
        ]);
        let text = log("-50", &range).or_else(|_| log("-1", &self.head))?;
        Ok(text.split_terminator('\0').filter(|s| safe(s)).map(str::to_owned).collect())
    }

    fn changes(&mut self, root: &str) -> Result<()> {
        let rows = read(root, &[
            "status", "--porcelain=v1", "-bz", "--untracked-files=all", "--renames", "--ignore-submodules=all",
        ])?;
        let list = super::super::status(root.into(), rows.as_bytes())?;
        let mut paths = std::collections::HashSet::new();
        self.lines_complete = true;
        let mut budget = 32 << 20;
        for file in &list.files {
            self.blocked |= file.status == 'U';
            paths.insert(&file.path);
            if file.status == '?' {
                match untracked(root, &file.path, &mut budget) {
                    Some(count) => self.added += count,
                    None => self.lines_complete = false,
                }
            }
        }
        self.files = paths.len();
        if self.files == 0 {
            return Ok(());
        }
        // One diff against the working copy. Summing two diffs would
        // count the same line again if edited after staging.
        let empty;
        let from = if self.head.is_empty() {
            empty = read(root, &["hash-object", "-t", "tree", "/dev/null"])?;
            empty.trim()
        } else {
            &self.head
        };
        let diff = read(root, &[
            "diff", "--numstat", "-z", "--no-ext-diff", "--no-textconv", "--find-renames",
            "--ignore-submodules=all", from, "--",
        ])?;
        let mut rows = diff.split_terminator('\0');
        while let Some(row) = rows.next() {
            let mut fields = row.splitn(3, '\t');
            for count in [&mut self.added, &mut self.removed] {
                let n = fields.next().ok_or(READ)?;
                if n != "-" {
                    *count += n.parse::<usize>().map_err(|_| READ)?;
                }
            }
            if fields.next().ok_or(READ)?.is_empty() {
                // With -z both paths of a rename come after the counts.
                rows.nth(1).ok_or(READ)?;
            }
        }
        Ok(())
    }
}

// Never follow a link or read a pipe to count new lines. As with Git's
// numstat, binary files count as files but contribute no lines.
fn untracked(root: &str, name: &str, budget: &mut u64) -> Option<usize> {
    let path = Path::new(root).join(name);
    let dir = document::folder(path.parent()?).ok()?;
    let mut file = document::read(&dir, path.file_name()?.to_str()?).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > *budget {
        return None;
    }
    let mut read = 0;
    let mut lines = 0;
    let mut partial = false;
    let mut bytes = [0; 16384];
    while read < meta.len() {
        let n = (meta.len() - read).min(bytes.len() as u64) as usize;
        file.read_exact(&mut bytes[..n]).ok()?;
        *budget -= n as u64;
        if read == 0 && bytes[..n.min(8000)].contains(&0) {
            return Some(0);
        }
        read += n as u64;
        lines += bytes[..n].iter().filter(|&&b| b == b'\n').count();
        partial = bytes[n - 1] != b'\n';
    }
    Some(lines + usize::from(partial))
}

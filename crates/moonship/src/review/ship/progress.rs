//! Everything available without a network request. Work from the same
//! checkout and destination that a confirmation will have to pass.
use super::*;
use crate::review::{Changes, changes};

#[derive(Debug, Default)]
pub(crate) struct Progress {
    pub branch: String,
    pub head: String,
    pub base: String,
    /// The tip of that in this clone, as far as it has one.
    pub start: String,
    pub chosen: bool,
    pub changes: Changes,
    pub ahead: usize,
    pub blocked: bool,
    pub behind: bool,
    pub published: bool,
    pub push: Option<Push>,
    pub reason: &'static str,
    /// How many commits its remote copy has that it does not, and whether
    /// those are this branch's own as they were before it was rewritten: a
    /// rebase or an amend leaves them so, and a push then replaces them.
    pub behind_count: usize,
    pub rewritten: bool,
    /// How many commits the branch it started from has that it does not,
    /// and that branch as Git names it here: origin/main.
    pub base_new: usize,
    pub base_from: String,
    /// The repository has no remote at all: no commit is pushed anywhere,
    /// and no step says it would be.
    pub remoteless: bool,
}

/// Prefer the recorded start. Without one, follow the same convention
/// as New workspace until GitHub can tell us its default.
pub(super) fn base(root: &str, repo: &Checkout) -> Result<(String, String, bool)> {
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
        branch: repo.branch.clone(), head: repo.state.head.clone(), base, start,
        changes: changes(root, &repo.state.head)?, ..Progress::default()
    };
    if repo.busy || p.changes.conflict() {
        p.blocked = true;
        p.reason = if repo.busy { IN_PROGRESS } else { CONFLICT };
        return Ok(p);
    }
    p.remoteless = !repo.config.0.iter().any(|(key, _)| key.strip_prefix("remote.").is_some_and(|rest| rest.contains('.')));
    match publish::preview(root, repo) {
        Ok(push) => p.push = Some(push),
        Err(reason) => p.reason = reason,
    }
    let tracking = p.push.as_ref().and_then(|push| {
        let name = format!("refs/remotes/{}/{}\0", push.remote, push.target);
        push.tracking.lines().find_map(|s| s.strip_prefix(&name)).filter(|s| oid(s))
    });
    let tracking = tracking.map(str::to_owned);
    let start = p.start.clone();
    p.compare(root, tracking.as_deref(), &start)?;
    if p.ahead > 0 && p.behind_count > 0
        && let Some(tip) = &tracking
    {
        p.rewritten = rewritten(root, &p.branch, &p.head, tip);
    }
    if p.base != p.branch && oid(&p.start) && !p.head.is_empty() {
        p.base_new = read(root, &["rev-list", "--count", &format!("{}..{}", p.head, p.start), "--"])
            .ok().and_then(|count| count.trim().parse().ok()).unwrap_or(0);
        let remote = format!("refs/remotes/origin/{}", p.base);
        let theirs = read(root, &["for-each-ref", "--format=%(objectname)", &remote]).unwrap_or_default();
        p.base_from = if theirs.trim() == p.start { format!("origin/{}", p.base) } else { p.base.clone() };
    }
    Ok(p)
}

/// Whether the commits only the remote's `tip` has are this branch's own as
/// they were before it was rewritten: the tip was this branch's once, as
/// Git's `--force-if-includes` asks, or each of those commits is here again
/// with the same patch, as after a rebase (Orca's test of twins,
/// src/main/git/source-control/upstream/diverged-upstream-probe.ts, made
/// with `git rev-list --cherry-pick`). A merge has no twin.
pub(crate) fn rewritten(root: &str, branch: &str, head: &str, tip: &str) -> bool {
    let reference = format!("refs/heads/{branch}");
    let before = read(root, &["reflog", "show", "--format=%H", "-n", "1000", &reference, "--"]).unwrap_or_default();
    before.lines().any(|line| line == tip)
        || read(root, &["rev-list", "--count", "--cherry-pick", "--right-only", &format!("{head}...{tip}"), "--"])
            .is_ok_and(|count| count.trim() == "0")
}

/// The commits a pull request takes in, by short hash and subject, and
/// its files with their lines added and removed.
pub(crate) type Going = (Vec<(String, String)>, Vec<(String, u64, u64)>);

impl Progress {
    /// Where no branch can be told, as in the middle of a rebase: what
    /// changed is still there to read.
    pub(crate) fn stuck(root: &str, branch: String, reason: &'static str) -> Self {
        let head = read(root, &["rev-parse", "--quiet", "--verify", "HEAD^{commit}"]).unwrap_or_default();
        let head = head.trim();
        let (changes, reason) = changes(root, head).map_or_else(|unread| (Changes::default(), unread), |changes| (changes, reason));
        Self { branch, head: head.into(), changes, blocked: true, reason, ..Self::default() }
    }

    /// Why nothing can be done here, once something waits for it: files to
    /// commit, or commits that are not where they belong.
    pub(crate) fn guidance(&self, root: &str) -> &'static str {
        // What Git cannot tell counts as there.
        let some = |args: &[&str]| read(root, args).map_or(true, |found| !found.is_empty());
        let waits = !self.changes.files.is_empty() || match self.reason {
            READ | IN_PROGRESS | CONFLICT | INVALID => true,
            // No Git runs here at all: said whatever is there.
            reason if super::programs::unread(reason) => true,
            DETACHED => some(&["rev-list", "--max-count=1", "HEAD", "--not", "--branches", "--remotes", "--tags"]),
            // Without a remote nobody asked to push the project's own branch.
            _ if self.blocked || self.base == self.branch => {
                !self.head.is_empty() && some(&["remote"])
                    && some(&["rev-list", "--max-count=1", &self.head, "--not", "--remotes"])
            }
            _ => self.ahead > 0,
        };
        if waits { self.reason } else { "" }
    }

    /// An unfetched remote tip may not exist here. Never fetch implicitly
    /// or suggest overwriting it on the strength of a stale tracking ref.
    pub(crate) fn compare(&mut self, root: &str, tracking: Option<&str>, start: &str) -> Result<()> {
        self.published = tracking.is_some();
        self.behind = false;
        self.behind_count = 0;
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
            self.behind_count = if self.published { behind.parse().map_err(|_| READ)? } else { 0 };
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
    /// What a pull request from `start` takes in (0.31, the form that opens
    /// one): its commits, newest first, by short hash and subject, and its
    /// files with their lines added and removed. Read with no program of
    /// the repository's: no external diff, no text conversion.
    pub(crate) fn going(&self, root: &str, start: &str) -> Result<Going> {
        let range = format!("{start}..{}", self.head);
        let log = read(root, &["log", "--no-show-signature", "-z", "--format=%h%x1f%s", "-50", &range, "--"])?;
        let commits = log
            .split_terminator('\0')
            .filter_map(|entry| entry.trim_start_matches('\n').split_once('\x1f'))
            .filter(|(short, subject)| short.bytes().all(|b| b.is_ascii_hexdigit()) && safe(subject))
            .map(|(short, subject)| (short.to_owned(), subject.to_owned()))
            .collect();
        let three = format!("{start}...{}", self.head);
        let stat = read(root, &["diff", "--no-ext-diff", "--no-textconv", "--no-renames", "--numstat", "-z", &three, "--"])?;
        let files = stat
            .split_terminator('\0')
            .take(500)
            .filter_map(|entry| {
                let mut parts = entry.trim_start_matches('\n').splitn(3, '\t');
                let added = parts.next()?.parse().unwrap_or(0);
                let removed = parts.next()?.parse().unwrap_or(0);
                let path = parts.next()?;
                (!path.is_empty() && safe(path)).then(|| (path.to_owned(), added, removed))
            })
            .collect();
        Ok((commits, files))
    }

    pub(crate) fn subjects(&self, root: &str, start: &str) -> Result<Vec<String>> {
        let range = format!("{start}..{}", self.head);
        let log = |limit, revision: &str| read(root, &[
            "log", "--no-show-signature", "-z", "--format=%s", limit, revision, "--",
        ]);
        let text = log("-50", &range).or_else(|_| log("-1", &self.head))?;
        Ok(text.split_terminator('\0').filter(|s| safe(s)).map(str::to_owned).collect())
    }
}

//! Commits that come in: from the branch's own copy on its remote (a pull)
//! or from the branch it started from (an update). And a look at the remote
//! that nobody has to ask for, which gives up quietly where it would ask.
use super::*;

const NO_REMOTE: &str = "This branch is not on a remote yet, so there is nothing to pull.";
const UP_TO_DATE: &str = "Nothing new to bring in: the branch has every commit already.";
const OWN_BASE: &str = "This is the branch others start from: there is nothing to update it from.";
const NO_BASE: &str = "The branch this one started from is not on this computer. Fetch it in Terminal.";
const PUBLISHED: &str = "This branch is on its remote already. Update by merging, so that nothing there is rewritten.";
const TOUCHING: &str = "Commit or discard the changed files that the incoming commits change too, then try again.";
const FAILED: &str = "Git did not bring the commits in. Look at the folder in Terminal.";
pub(crate) const UNREACHABLE: &str = "The remote did not answer without a password or a prompt.";
/// A look that did not reach the remote, for a reason that can pass: no
/// network, a name that did not resolve, a server that is down. Since 0.29.
pub(crate) const OFFLINE: &str = "The remote could not be reached.";
/// A look at the remote that took longer than it was given: the next one is
/// given more.
pub(crate) const SLOW: &str = "The remote took longer to answer than it was given.";

/// Where commits come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    /// The branch's own copy on its remote.
    Pull,
    /// The branch it started from.
    Update,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Bring {
    pub way: Way,
    pub branch: String,
    /// What the commits come from, as Git names it: origin/main.
    pub from: String,
    /// The base's own name, for an update.
    pub base: String,
    pub incoming: usize,
    /// The branch's commits that are not there.
    pub outgoing: usize,
    /// The branch has a copy on its remote: rewriting it is not offered.
    pub published: bool,
    /// A pull as the person set Git up to pull: by rebasing.
    pub rebases: bool,
    /// Changed files that the incoming commits change too.
    pub touching: Vec<String>,
    tip: String,
    state: State,
}

impl Bring {
    pub(crate) fn fingerprint(&self) -> [u8; 32] {
        let mut w = crate::wire::Writer::default();
        w.tag(1).str(if self.way == Way::Pull { "pull" } else { "update" }).str(&self.state.root).str(&self.state.head)
            .str(&self.branch).str(&self.from).str(&self.tip).u32(self.published as u32).u32(self.rebases as u32);
        for (dev, ino) in self.state.checkout {
            w.u64(dev).u64(ino);
        }
        self.state.settings.seal(&mut w);
        for path in &self.touching {
            w.str(path);
        }
        crate::sys::sha256(&w.finish())
    }

    /// The tip that comes in, short, for what is said of it.
    pub(crate) fn tip(&self) -> &str {
        self.tip.get(..10).unwrap_or_default()
    }
}

/// The hooks a merge or a rebase can run.
const HOOKS: &[&str] = &["pre-merge-commit", "prepare-commit-msg", "commit-msg", "post-merge", "pre-rebase", "post-rewrite", "post-checkout", "reference-transaction"];

fn count(root: &str, range: &str) -> Result<usize> {
    read(root, &["rev-list", "--count", range, "--"])?.trim().parse().map_err(|_| READ)
}

/// The remote copy of the branch, as this clone last saw it, and its name.
fn tracking(root: &str) -> Option<(String, String, bool)> {
    let push = push_preview(root).ok()?;
    let name = format!("refs/remotes/{}/{}\0", push.remote, push.target);
    let tip = push.tracking.lines().find_map(|line| line.strip_prefix(&name)).filter(|tip| oid(tip))?;
    Some((tip.to_owned(), format!("{}/{}", push.remote, push.target), !push.set_upstream))
}

pub(crate) fn bring_preview(root: &str, way: Way) -> Result<Bring> {
    let checkout = checkout(root, HOOKS)?;
    if checkout.state.head.is_empty() {
        return Err("Make a commit first.");
    }
    let own = tracking(root);
    let (tip, from, base) = match way {
        Way::Pull => {
            let (tip, from, _) = own.clone().ok_or(NO_REMOTE)?;
            (tip, from, String::new())
        }
        Way::Update => {
            let (base, start, _) = progress::base(root, &checkout)?;
            if base == checkout.branch {
                return Err(OWN_BASE);
            }
            if !oid(&start) {
                return Err(NO_BASE);
            }
            let remote = format!("refs/remotes/origin/{base}");
            let theirs = read(root, &["for-each-ref", "--format=%(objectname)", &remote]).unwrap_or_default();
            let from = if theirs.trim() == start { format!("origin/{base}") } else { base.clone() };
            (start, from, base)
        }
    };
    let head = checkout.state.head.clone();
    let incoming = count(root, &format!("{head}..{tip}"))?;
    if incoming == 0 {
        return Err(UP_TO_DATE);
    }
    let outgoing = count(root, &format!("{tip}..{head}"))?;
    let setting = |key: &str| checkout.config.get(key).map(str::to_ascii_lowercase);
    let rebase = setting(&format!("branch.{}.rebase", checkout.branch)).or_else(|| setting("pull.rebase"));
    let rebases = way == Way::Pull && outgoing > 0 && matches!(rebase.as_deref(), Some("true" | "merges" | "yes" | "on" | "1"));
    Ok(Bring {
        way,
        branch: checkout.branch.clone(),
        from,
        base,
        incoming,
        outgoing,
        published: own.is_some(),
        rebases,
        touching: touching(root, &head, &tip)?,
        tip,
        state: checkout.state,
    })
}

/// The changed files that the commits from `head` to `tip` change too.
fn touching(root: &str, head: &str, tip: &str) -> Result<Vec<String>> {
    let changed = super::super::changes(root, head)?;
    if changed.files.is_empty() {
        return Ok(Vec::new());
    }
    let theirs = read(root, &["diff", "--name-only", "-z", "--no-renames", "--no-ext-diff", "--no-textconv", &format!("{head}...{tip}"), "--"])?;
    let theirs: Vec<&str> = theirs.split_terminator('\0').collect();
    let mut both: Vec<String> = changed.files.iter().map(|change| change.file.path.clone()).filter(|path| theirs.contains(&path.as_str())).collect();
    both.truncate(200);
    Ok(both)
}

/// Brings the commits in: at once where the branch has none of its own,
/// else by a merge, or by a rebase where that was asked for and nothing of
/// it is on its remote. A conflict leaves Git paused, and that is said.
pub(crate) fn bring(preview: Bring, rebase: bool) -> Result<String> {
    let root = preview.state.root.clone();
    if bring_preview(&root, preview.way).map_err(|_| STALE)? != preview {
        return Err(STALE);
    }
    let rebase = rebase || preview.rebases;
    if rebase && preview.published && preview.way == Way::Update {
        return Err(PUBLISHED);
    }
    if !rebase && !preview.touching.is_empty() {
        return Err(TOUCHING);
    }
    let mut git = command(&root)?;
    git.env("GIT_EDITOR", "true").env("GIT_SEQUENCE_EDITOR", "true").args(["-c", "user.useConfigOnly=true"]);
    let remote = preview.from.contains('/') && preview.from != preview.base;
    let message = format!("Merge {}branch '{}' into {}", if remote { "remote-tracking " } else { "" }, preview.from, preview.branch);
    if preview.outgoing == 0 {
        git.args(["merge", "--ff-only", "--no-edit", &preview.tip]);
    } else if rebase {
        git.args(["rebase", "--autostash", &preview.tip]);
    } else {
        git.args(["merge", "--no-edit", "-m", &message, &preview.tip]);
    }
    let (went, said) = super::told(&mut git, None, Duration::from_secs(180));
    let stopped = paused::paused(&root);
    if went.is_err() {
        if stopped.operation.is_some() {
            let verb = if rebase { "rebase" } else { "merge" };
            let count = stopped.conflicts.len();
            return Ok(match count {
                0 => format!("The {verb} stopped before it ended. Continue or abort it."),
                1 => format!("The {verb} stopped at a conflict in 1 file."),
                count => format!("The {verb} stopped at conflicts in {count} files."),
            });
        }
        if said.to_ascii_lowercase().contains("hook") {
            super::refusal::keep(&root, &said);
            return Err(super::REFUSED);
        }
        return Err(FAILED);
    }
    let commits = if preview.incoming == 1 { "1 commit".to_owned() } else { format!("{} commits", preview.incoming) };
    Ok(match (preview.way, rebase, preview.outgoing) {
        (Way::Pull, _, 0) => format!("Pulled {commits} from {}.", preview.from),
        (Way::Pull, true, _) => format!("Pulled {commits} from {} and rebased onto them.", preview.from),
        (Way::Pull, false, _) => format!("Pulled {commits} from {} and merged them.", preview.from),
        (Way::Update, true, _) => format!("Rebased onto {}.", preview.from),
        (Way::Update, false, _) => format!("Brought in {commits} from {}.", preview.from),
    })
}

/// Asks the branch's remote what is new, as `git fetch` does, but never
/// waits for a person: a remote that would ask for a password, a key's
/// passphrase or a host's fingerprint is given up at once. It has `seconds`
/// to answer, from 30 to 180.
pub(crate) fn fetch(root: &str, seconds: u64) -> Result<String> {
    // A proxy program of the repository's own for every remote is never
    // left out by Git: nothing reaches the remote until it is allowed.
    if super::programs::proxied(root) {
        return Err(super::programs::PROXY);
    }
    let (_, config) = super::listing(root)?;
    let branch = read(root, &["symbolic-ref", "--quiet", "--short", "HEAD"]).unwrap_or_default();
    let branch = branch.trim();
    let remote = config.get(&format!("branch.{branch}.remote")).filter(|_| !branch.is_empty()).unwrap_or("origin").to_owned();
    if remote == "." || config.get(&format!("remote.{remote}.url")).is_none() {
        return Ok(String::new());
    }
    let valid = remote.starts_with(|c: char| c.is_ascii_alphanumeric()) && remote.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b));
    // A program the repository names for the remote's other end runs only
    // once a person allowed it: until then the look runs Git's own.
    if !valid {
        return Err(UNREACHABLE);
    }
    let url = read(root, &["remote", "get-url", "--", &remote]).map_err(|_| UNREACHABLE)?;
    let url = url.strip_suffix('\n').ok_or(UNREACHABLE)?;
    let local = publish::destination(url).map_err(|_| UNREACHABLE)?.is_some();
    let mut git = command(root)?;
    if !local {
        crate::agents::publishing_env(&mut git, false).map_err(|_| crate::agents::environment::SILENT)?;
    }
    git.env("GIT_ALLOW_PROTOCOL", if local { "file" } else { "ssh:https" })
        .env("GIT_SSH_COMMAND", "/usr/bin/ssh -oBatchMode=yes -oConnectTimeout=8")
        .env("GIT_SSH_VARIANT", "ssh")
        .env("GCM_INTERACTIVE", "never")
        .args([
            "-c", "core.hooksPath=/dev/null",
            "-c", "credential.interactive=false",
            "-c", "http.followRedirects=false",
            "-c", "fetch.recurseSubmodules=false",
            "fetch", "--quiet", "--no-tags", "--no-write-fetch-head", "--no-recurse-submodules", "--", &remote,
        ]);
    let (looked, said) = told(&mut git, None, Duration::from_secs(seconds.clamp(30, 180)));
    match looked {
        Ok(()) => Ok(format!("Looked at {remote}.")),
        Err(reason) if reason == super::super::BUSY => Err(SLOW),
        Err(_) if sign_in(&said) => Err(UNREACHABLE),
        Err(_) => Err(OFFLINE),
    }
}

/// Whether what Git said of a look is that the remote wants a sign-in, or
/// a key, that it did not have: asked again by itself, it would say the
/// same. Anything else, such as no network, can pass.
pub(crate) fn sign_in(said: &str) -> bool {
    let said = said.to_ascii_lowercase();
    [
        "permission denied",
        "could not read username",
        "could not read password",
        "terminal prompts disabled",
        "authentication failed",
        "invalid username or password",
        "host key verification failed",
        "returned error: 401",
        "returned error: 403",
        "repository not found",
        "access denied",
        "no such identity",
        "too many authentication failures",
    ]
    .iter()
    .any(|sign| said.contains(sign))
}

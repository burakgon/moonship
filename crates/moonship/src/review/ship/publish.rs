use super::*;

const TARGET: &str = "Choose one remote branch and push destination in Git first.";
pub(crate) const NO_ORIGIN: &str = "Add a Git remote named origin or set the upstream in Terminal.";
const DESTINATION: &str =
    "Use one HTTPS, SSH or local bare Git remote without embedded credentials.";
const REJECTED: &str =
    "Check push access, hooks and passwordless Git sign-in in a Terminal on this computer.";
const TRACKING: &str = "Pushed. Set the upstream branch in Terminal.";
const NOT_REWRITTEN: &str = "The remote branch has commits this one never had. Pull them first.";
pub(super) const MOVED: &str = "The remote branch moved: someone pushed to it since this computer last looked. Nothing was pushed. Fetch, then look again.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Push {
    pub branch: String,
    pub head: String,
    pub hooks: bool,
    pub signed: bool,
    pub remote: String,
    pub target: String,
    pub destination: String,
    pub set_upstream: bool,
    /// The remote branch has commits this one does not: a push would put
    /// this branch in their place, and does so only when asked, and only
    /// while the remote is still at `lease`.
    pub replaces: bool,
    pub lease: String,
    local: Option<Local>,
    pub(super) tracking: String,
    state: State,
}

impl Push {
    /// Where the remote branch was when this was read: its remote-tracking
    /// branch's commit, or nothing.
    pub fn tip(&self) -> &str {
        self.tracking.trim_end().split_once('\0').map(|(_, tip)| tip).filter(|tip| oid(tip)).unwrap_or_default()
    }

    /// How many commits of the remote branch a replacing push takes away
    /// from it.
    pub fn replacing(&self) -> usize {
        if !self.replaces {
            return 0;
        }
        read(&self.state.root, &["rev-list", "--count", &format!("{}..{}", self.state.head, self.lease), "--"])
            .ok().and_then(|count| count.trim().parse().ok()).unwrap_or(0)
    }

    /// Pruning a remote ref after a merge changes the push receipt,
    /// but not which commit GitHub says was merged.
    pub(crate) fn merged_tip(&self, workspace: &str) -> (&str, [u8; 32]) {
        let mut w = crate::wire::Writer::default();
        w.tag(1).str("merged").str(workspace).str(&self.state.root).str(&self.state.head)
            .str(&self.branch).str(&self.remote).str(&self.target).str(&self.destination);
        for (dev, ino) in self.state.checkout {
            w.u64(dev).u64(ino);
        }
        (&self.state.head, crate::sys::sha256(&w.finish()))
    }

    /// Include the private parts of the local preview in a portable receipt.
    pub(crate) fn fingerprint(&self) -> [u8; 32] {
        use crate::wire::Writer;
        fn settings(w: &mut Writer, s: &Settings) {
            w.bytes(&s.config).u32(s.hooks as u32).u32(s.stamps.len() as u32);
            for &(dev, ino, sec, nanos) in &s.stamps {
                w.u64(dev).u64(ino).u64(sec as u64).u64(nanos as u64);
            }
        }
        let mut w = Writer::default();
        w.tag(1).str("push").str(&self.state.root).str(&self.state.head)
            .str(&self.branch).str(&self.remote).str(&self.target).str(&self.destination)
            .str(&self.tracking).u32(self.set_upstream as u32).u32(self.signed as u32);
        for (dev, ino) in self.state.checkout {
            w.u64(dev).u64(ino);
        }
        settings(&mut w, &self.state.settings);
        if let Some(local) = &self.local {
            w.u64(local.directory.0).u64(local.directory.1);
            settings(&mut w, &local.settings);
        }
        crate::sys::sha256(&w.finish())
    }
}

impl Config {
    fn unique(&self, key: &str) -> Result<Option<&str>> {
        let mut matches = self.0.iter().filter(|(k, _)| k == key);
        let first = matches.next();
        if matches.next().is_some() {
            return Err(TARGET);
        }
        Ok(first.map(|(_, s)| s.as_str()))
    }
}

// Use the same effective push URL Git resolves, including pushurl and
// insteadOf. Display only unambiguous endpoints with no query or userinfo.
// A local destination is bound to its directory as well as its path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Local {
    directory: (u64, u64),
    settings: Settings,
}

pub(super) fn destination(url: &str) -> Result<Option<Local>> {
    if !safe(url) || url.contains(['?', '#']) {
        return Err(DESTINATION);
    }
    let path = url.strip_prefix("file://").unwrap_or(url);
    if Path::new(path).is_absolute() {
        // A file transport also executes the server's receive hooks on
        // this computer. Inspect and bind them before offering to push.
        if path.starts_with("//") || url.starts_with("file://") && path.contains('%') {
            return Err(DESTINATION);
        }
        let paths = read(
            path,
            &[
                "rev-parse",
                "--path-format=absolute",
                "--absolute-git-dir",
                "--is-bare-repository",
                "--git-path",
                "hooks",
            ],
        )
        .map_err(|_| DESTINATION)?;
        let mut fields = paths.lines();
        let git = fields.next().ok_or(DESTINATION)?;
        let directory = id(path)?;
        if fields.next() != Some("true") || id(git)? != directory {
            return Err(DESTINATION);
        }
        let hooks = fields.next().ok_or(DESTINATION)?;
        if fields.next().is_some() || !safe(hooks) {
            return Err(DESTINATION);
        }
        let (_, settings) = settings(
            path,
            hooks,
            &[
                "pre-receive",
                "proc-receive",
                "update",
                "post-receive",
                "post-update",
                "reference-transaction",
            ],
        )?;
        return Ok(Some(Local {
            directory,
            settings,
        }));
    }
    let (host, path) = if let Some(url) = url.strip_prefix("git@") {
        url.split_once(':')
    } else {
        url.strip_prefix("https://")
            .or_else(|| {
                url.strip_prefix("ssh://")
                    .map(|u| u.strip_prefix("git@").unwrap_or(u))
            })
            .and_then(|u| u.split_once('/'))
    }
    .ok_or(DESTINATION)?;
    let name = |n: &str| {
        n.starts_with(|c: char| c.is_ascii_alphanumeric())
            && n.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
    };
    let host = if let Some((host, port)) = host.split_once(':') {
        if !port.parse::<u16>().is_ok_and(|n| n > 0) {
            return Err(DESTINATION);
        }
        host
    } else {
        host
    };
    if !name(host) || !path.trim_end_matches('/').split('/').all(name) {
        return Err(DESTINATION);
    }
    Ok(None)
}

pub fn push_preview(root: &str) -> Result<Push> {
    preview(root, checkout(root, HOOKS)?)
}

pub(super) const HOOKS: &[&str] = &["pre-push", "reference-transaction"];

pub(super) fn preview(root: &str, checkout: Checkout) -> Result<Push> {
    let Checkout { branch, config, state, .. } = checkout;
    if state.head.is_empty() {
        return Err("Make a commit before pushing this branch.");
    }
    let (remote, target, set_upstream) = match (
        config.unique(&format!("branch.{branch}.remote"))?,
        config.unique(&format!("branch.{branch}.merge"))?,
    ) {
        (Some(name), Some(merge)) => (
            name,
            merge.strip_prefix("refs/heads/").ok_or(TARGET)?,
            false,
        ),
        (None, None) => ("origin", branch.as_str(), true),
        _ => return Err(TARGET),
    };
    if !safe(remote)
        || !remote.starts_with(|c: char| c.is_ascii_alphanumeric())
        || !remote
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
        || !safe(target)
        || config.enabled(&format!("remote.{remote}.mirror"))
        || config
            .get("remote.pushdefault")
            .is_some_and(|v| v != remote)
        || config
            .get(&format!("branch.{branch}.pushremote"))
            .is_some_and(|v| v != remote)
    {
        return Err(TARGET);
    }
    // After a push Git also writes local refs according to remote.fetch.
    // Accept only ordinary same-name tracking under this remote.
    let fetch = format!("remote.{remote}.fetch");
    for (_, spec) in config.0.iter().filter(|(key, _)| key == &fetch) {
        let rule = spec.strip_prefix('+').unwrap_or(spec);
        let (src, dst) = rule.split_once(':').ok_or(TARGET)?;
        let suffix = src.strip_prefix("refs/heads/").ok_or(TARGET)?;
        if dst != format!("refs/remotes/{remote}/{suffix}") {
            return Err(TARGET);
        }
    }
    read(root, &["check-ref-format", &format!("refs/heads/{target}")]).map_err(|_| TARGET)?;
    if config.get(&format!("remote.{remote}.url")).is_none() {
        return Err(NO_ORIGIN);
    }
    let urls = read(root, &["remote", "get-url", "--push", "--all", remote]).map_err(|_| TARGET)?;
    let url = urls.strip_suffix('\n').ok_or(DESTINATION)?;
    let local = destination(url)?;
    let reference = format!("refs/remotes/{remote}/{target}");
    let tracking = read(
        root,
        &[
            "for-each-ref",
            "--format=%(refname)%00%(objectname)",
            &reference,
        ],
    )?;
    let lease = tracking.trim_end().split_once('\0').map(|(_, tip)| tip.to_owned()).filter(|tip| oid(tip)).unwrap_or_default();
    let replaces = !lease.is_empty() && lease != state.head && read(root, &["merge-base", "--is-ancestor", &lease, &state.head]).is_err();
    Ok(Push {
        branch: branch.clone(),
        head: state.head[..10].into(),
        hooks: state.settings.hooks || local.as_ref().is_some_and(|server| server.settings.hooks),
        signed: config.enabled("push.gpgsign"),
        remote: remote.into(),
        target: target.into(),
        destination: url.into(),
        set_upstream,
        replaces,
        lease: if replaces { lease } else { String::new() },
        local,
        tracking,
        state,
    })
}

pub fn push(preview: Push) -> Result<String> {
    send(preview, false)
}

/// Pushes a branch whose remote copy has commits it does not, as a rewrite
/// of it leaves it: in their place, with a lease, so that a commit someone
/// else pushed since is never lost.
pub fn replace(preview: Push) -> Result<String> {
    if !preview.replaces {
        return Err(STALE);
    }
    // Only a branch that was rewritten replaces: a remote commit that is
    // not this branch's own, as it was before, is pulled, never dropped.
    if !super::progress::rewritten(&preview.state.root, &preview.branch, &preview.state.head, &preview.lease) {
        return Err(NOT_REWRITTEN);
    }
    send(preview, true)
}

fn send(preview: Push, replace: bool) -> Result<String> {
    let root = &preview.state.root;
    let mut git = command(root)?;
    if preview.local.is_none() {
        crate::agents::publishing_env(&mut git, false).map_err(|_| crate::agents::environment::SILENT)?;
    }
    if push_preview(root).map_err(|_| STALE)? != preview {
        return Err(STALE);
    }
    // Pin the source object itself. An explicit one-branch refspec also
    // prevents push.default and remote.<name>.push from choosing extras.
    let refspec = format!("{}:refs/heads/{}", preview.state.head, preview.target);
    git.env(
        "GIT_ALLOW_PROTOCOL",
        if preview.local.is_some() {
            "file"
        } else {
            "ssh:https"
        },
    );
    // A Bridge cannot answer a prompt. SSH may otherwise read /dev/tty
    // even though Git has no standard input and askpass is disabled.
    git.env("GIT_SSH_COMMAND", "/usr/bin/ssh -oBatchMode=yes -oConnectTimeout=8")
        .env("GIT_SSH_VARIANT", "ssh")
        .env("GCM_INTERACTIVE", "never");
    git.args([
        "-c",
        "credential.interactive=false",
        "-c",
        "push.pushOption=",
        "-c",
        "push.negotiate=false",
        "-c",
        "push.autoSetupRemote=false",
        "-c",
        "http.followRedirects=false",
        "push",
        "--porcelain",
    ]);
    let lease = format!("--force-with-lease=refs/heads/{}:{}", preview.target, preview.lease);
    git.arg(if replace { lease.as_str() } else { "--no-force" });
    git.args([
        "--no-follow-tags",
        "--recurse-submodules=no",
        "--",
        &preview.remote,
        &refspec,
    ]);
    let (pushed, said) = told(&mut git, None, Duration::from_secs(90));
    if pushed.is_err() {
        // The remote branch is not where this computer last saw it: Git's
        // lease or the remote said so for the one branch pushed.
        let moved = ["[rejected] (stale info)", "[rejected] (fetch first)", "[rejected] (non-fast-forward)"];
        return Err(if said.lines().any(|line| line.starts_with('!') && moved.iter().any(|why| line.contains(why))) { MOVED } else { REJECTED });
    }

    if preview.set_upstream {
        // Git cannot infer a local branch for -u when pushing a literal
        // object ID. Change tracking only after a successful push and
        // only while the original checkout, branch and config still match.
        let reference = format!("refs/remotes/{}/{}", preview.remote, preview.target);
        let ok = push_preview(root).is_ok_and(|new| {
            new.state == preview.state
                && new.local == preview.local
                && new.branch == preview.branch
                && new.tracking == format!("{reference}\0{}\n", preview.state.head)
        });
        if !ok
            || update(
                command(root)?.args([
                    "branch",
                    &format!("--set-upstream-to={reference}"),
                    "--",
                    &preview.branch,
                ]),
                None,
                10,
                TRACKING,
            )
            .is_err()
        {
            return Ok(TRACKING.into());
        }
    }
    Ok(format!("{} {}/{}.", if replace { "Replaced" } else { "Pushed to" }, preview.remote, preview.target))
}

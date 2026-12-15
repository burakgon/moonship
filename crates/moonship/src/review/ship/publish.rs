use super::*;

const TARGET: &str = "Choose one remote branch and push destination in Git first.";
const DESTINATION: &str =
    "Use one HTTPS, SSH or local bare Git remote without embedded credentials.";
const REJECTED: &str =
    "Git did not confirm the push. Check the remote, permissions and hooks in Terminal.";
const TRACKING: &str = "Pushed. Set the upstream branch in Terminal.";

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
    local: Option<Local>,
    tracking: String,
    state: State,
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
struct Local {
    directory: (u64, u64),
    settings: Settings,
}

fn destination(url: &str) -> Result<Option<Local>> {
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
    let Checkout {
        branch,
        config,
        state,
    } = checkout(root, &["pre-push", "reference-transaction"])?;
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
    Ok(Push {
        branch: branch.clone(),
        head: state.head[..10].into(),
        hooks: state.settings.hooks || local.as_ref().is_some_and(|server| server.settings.hooks),
        signed: config.enabled("push.gpgsign"),
        remote: remote.into(),
        target: target.into(),
        destination: url.into(),
        set_upstream,
        local,
        tracking,
        state,
    })
}

pub fn push(preview: Push) -> Result<String> {
    let root = &preview.state.root;
    if push_preview(root).map_err(|_| STALE)? != preview {
        return Err(STALE);
    }
    // Pin the source object itself. An explicit one-branch refspec also
    // prevents push.default and remote.<name>.push from choosing extras.
    let refspec = format!("{}:refs/heads/{}", preview.state.head, preview.target);
    let mut git = command(root);
    git.env(
        "GIT_ALLOW_PROTOCOL",
        if preview.local.is_some() {
            "file"
        } else {
            "ssh:https"
        },
    );
    git.args([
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
        "--no-force",
        "--no-follow-tags",
        "--recurse-submodules=no",
        "--",
        &preview.remote,
        &refspec,
    ]);
    update(&mut git, None, 90, REJECTED)?;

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
                command(root).args([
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
    Ok(format!("Pushed to {}/{}.", preview.remote, preview.target))
}

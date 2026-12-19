//! Resolve an explicitly requested remote tip on the worker. The picker
//! and a pinned key use only local information, even when a server is up.
use super::super::{FAILED, capture, git_command};
use super::history;
use std::path::Path;
use std::time::{Duration, Instant};

/// Use the configured fetch mapping, including single-branch clones and
/// remotes that keep a branch under a different name. An ambiguous or
/// non-branch mapping is not an invitation to guess at a network address.
fn source<'a>(tracking: &str, remotes: &'a str, mappings: impl FnOnce(&str) -> Option<String>) -> Option<(&'a str, String)> {
    let remote = remotes.lines().filter(|r| !r.starts_with('-'))
        .filter(|r| tracking.strip_prefix(r).is_some_and(|s| s.starts_with('/')))
        .max_by_key(|r| r.len())?;
    let reference = format!("refs/remotes/{tracking}");
    let specs = mappings(remote)?;
    let mut branch = None;
    for spec in specs.lines() {
        let Some((from, to)) = spec.trim_start_matches('+').split_once(':') else { continue };
        let Some(from) = from.strip_prefix("refs/heads/") else { continue };
        let name = if let Some((start, end)) = to.split_once('*') {
            let Some(part) = reference.strip_prefix(start).and_then(|s| s.strip_suffix(end)) else { continue };
            from.replace('*', part)
        } else if to == reference {
            from.to_owned()
        } else {
            continue;
        };
        if name.is_empty() || name.contains(['*', ':']) || branch.replace(name).is_some() {
            return None;
        }
    }
    Some((remote, branch?))
}

pub(super) fn fetch(dir: &Path, tracking: &str) -> Option<String> {
    // A proxy program of the repository's own for every remote is never
    // left out by Git: nothing reaches the remote until it is allowed.
    if crate::review::ship::programs::proxied(&dir.to_string_lossy()) {
        return None;
    }
    let end = Instant::now() + Duration::from_secs(3);
    let run = |args: &[&str]| -> Option<String> {
        let mut cmd = git_command(dir).ok()?;
        cmd.env("GIT_ALLOW_PROTOCOL", "file:ssh:https:http:git")
            .env("GIT_ASKPASS", "/usr/bin/false")
            .env("SSH_ASKPASS", "/usr/bin/false")
            .env("SSH_ASKPASS_REQUIRE", "never")
            .env("GIT_SSH_COMMAND", "/usr/bin/ssh -oBatchMode=yes -oConnectTimeout=2")
            .env("GCM_INTERACTIVE", "never")
            .args(["-c", "credential.interactive=false", "-c", "fetch.writeCommitGraph=false"])
            .args(args);
        let time = end.checked_duration_since(Instant::now())?;
        let bytes = capture(&mut cmd, None, time, 64 << 10, false, FAILED).ok()?;
        String::from_utf8(bytes).ok()
    };
    let remotes = run(&["remote"])?;
    let (remote, branch) = source(tracking, &remotes, |remote| {
        run(&["config", "--get-all", &format!("remote.{remote}.fetch")])
    })?;
    let reference = format!("refs/remotes/{tracking}");
    // Explicit refmap and destination: no other branches, tags, submodules
    // or FETCH_HEAD. In particular never pull into the user's checkout.
    run(&[
        "fetch", "--quiet", "--no-tags", "--no-prune", "--no-prune-tags",
        "--no-write-fetch-head", "--no-auto-maintenance", "--no-recurse-submodules",
        "--refmap=", "--", remote, &format!("+refs/heads/{branch}:{reference}"),
    ])?;
    let tip = run(&["rev-parse", "--verify", &format!("{reference}^{{commit}}")])?;
    history::oid(tip.trim()).then(|| tip.trim().to_owned())
}

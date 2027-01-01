//! What a start begins from where its address named a branch or a pull
//! request: brought from the server the repository came from, over the way it
//! came. No branch or tag of the repository is changed by it, but for what it
//! knows of the server's branch that is asked for.
use super::super::look;
use super::super::tools::{self, LONG, Said};
use super::super::{address, checkout};
use std::path::Path;
use std::time::Duration;

/// So long the server has while somebody waits for the answer, and so long
/// right after a clone.
pub(super) const ASKED: Duration = Duration::from_secs(20);
pub(super) const CLONED: Duration = Duration::from_secs(60);

/// What the repository in `folder` calls the server it came from, and that
/// server's own name.
fn server(folder: &Path) -> Option<(String, String)> {
    let remotes = checkout::remotes(folder.to_str()?);
    let (name, url) = remotes.iter().find(|(name, _)| name == "origin").or(remotes.first())?.clone();
    let server = address::place(&url).map_or_else(|| "The server".to_owned(), |place| place.server);
    Some((name, server))
}

fn asked(folder: &Path, args: &[&str], limit: Duration) -> Said {
    let mut command = match tools::git_command(folder) {
        Ok(command) => command,
        Err(why) => return Said { ok: false, out: String::new(), err: why.into() },
    };
    if let Err(silent) = look::to_a_server(&mut command) {
        return Said { ok: false, out: String::new(), err: silent.into() };
    }
    command.args(args);
    tools::run(&mut command, look::limit(limit))
}

/// Why the server did not give it, in one sentence.
fn why(said: &Said, server: &str) -> String {
    let silent = said.err == LONG || address::why_not(&said.err, address::Protocol::Https) == address::No::Silent;
    if silent || said.err.is_empty() { format!("{server} did not answer.") } else { said.err.clone() }
}

/// The commit of the branch `name` of the server, as the repository knows it,
/// or of one of that name that it has itself.
pub(super) fn commit(folder: &Path, name: &str) -> Option<String> {
    let refs = [server(folder).map(|(remote, _)| format!("refs/remotes/{remote}/{name}")), Some(format!("refs/heads/{name}"))];
    refs.iter().flatten().find_map(|name| tools::git(folder, &["rev-parse", "--verify", "--quiet", &format!("{name}^{{commit}}")], Duration::from_secs(5))).map(|commit| commit.trim().to_owned())
}

/// The branch that `said` is about, as the repository in `folder` knows them:
/// what stands behind `tree/` in a link may end with a folder in it.
fn meant(folder: &Path, said: &str) -> Option<String> {
    look::branches(said).into_iter().find(|name| commit(folder, name).is_some())
}

/// Has the repository in `folder` know the branch that `said` is about, as its
/// server has it: the longest of its names that is one there.
pub(super) fn branch(folder: &Path, said: &str, limit: Duration) -> Result<(), String> {
    if commit(folder, said).is_some() {
        return Ok(());
    }
    let (remote, server) = server(folder).ok_or("It has no server to ask.")?;
    let full = |name: &str| format!("refs/heads/{name}");
    let all = look::branches(said);
    let refs: Vec<String> = all.iter().map(|name| full(name)).collect();
    let told = asked(folder, &["ls-remote", "--", &remote].into_iter().chain(refs.iter().map(String::as_str)).collect::<Vec<_>>(), limit);
    if !told.ok {
        return Err(why(&told, &server));
    }
    let there = |name: &&String| told.out.lines().filter_map(|line| line.split_once('\t')).any(|(_, known)| known == full(name));
    let name = all.iter().find(there).ok_or_else(|| format!("It has no branch {said}."))?;
    let got = asked(folder, &["fetch", "--quiet", "--no-tags", "--", &remote, &format!("+refs/heads/{name}:refs/remotes/{remote}/{name}")], limit);
    if got.ok { Ok(()) } else { Err(why(&got, &server)) }
}

/// Brings what pull request `number` has, one of a fork too: its commit.
pub(super) fn pull(folder: &Path, number: u64, limit: Duration) -> Result<String, String> {
    let (remote, server) = server(folder).ok_or("It has no server to ask.")?;
    let places = look::pulls(number);
    let mut args = vec!["ls-remote", "--", &remote];
    args.extend(places.iter().map(String::as_str));
    let said = asked(folder, &args, limit);
    if !said.ok {
        return Err(why(&said, &server));
    }
    let told = said.out.lines().find_map(|line| line.split_once('\t')).filter(|(commit, _)| commit.bytes().all(|b| b.is_ascii_hexdigit()));
    let (commit, name) = told.ok_or_else(|| format!("It has no pull request #{number} that can be fetched."))?;
    let said = asked(folder, &["fetch", "--quiet", "--no-tags", "--", &remote, name], limit);
    if said.ok { Ok(commit.to_owned()) } else { Err(why(&said, &server)) }
}

/// Has the folder of a repository just cloned stand on the branch that `said`
/// is about.
pub(super) fn stand_on(folder: &Path, said: &str) -> Result<(), String> {
    let stands = |name: String| tools::git_said(folder, &["checkout", "--quiet", &name, "--"], Duration::from_secs(120)).ok;
    if meant(folder, said).is_some_and(stands) { Ok(()) } else { Err(format!("It has no branch {said}, so its folder stands on the usual one.")) }
}

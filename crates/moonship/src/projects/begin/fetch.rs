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
    look::to_a_server(&mut command);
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

/// Brings the branch `name` of the server.
pub(super) fn branch(folder: &Path, name: &str, limit: Duration) -> Result<(), String> {
    let (remote, server) = server(folder).ok_or("It has no server to ask.")?;
    let said = asked(folder, &["fetch", "--quiet", "--no-tags", "--", &remote, &format!("+refs/heads/{name}:refs/remotes/{remote}/{name}")], limit);
    match said.ok {
        true => Ok(()),
        false if said.err.contains("couldn't find remote ref") => Err(format!("It has no branch {name}.")),
        false => Err(why(&said, &server)),
    }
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

/// Has the folder of a repository just cloned stand on the branch `name`.
pub(super) fn stand_on(folder: &Path, name: &str) -> Result<(), String> {
    let said = tools::git_said(folder, &["checkout", "--quiet", name, "--"], Duration::from_secs(120));
    if said.ok { Ok(()) } else { Err(format!("It has no branch {name}, so its folder stands on the usual one.")) }
}

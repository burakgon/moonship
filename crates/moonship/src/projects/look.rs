//! What a repository's server says of it before anything is cloned (0.50):
//! whether this computer can read it, which branch it begins with, and the
//! branch or the pull request its address leads to. Asked on the computer that
//! would clone it and the way the clone would ask, so that what is told here is
//! what comes of the clone. Only a plain refusal, over both protocols, is one:
//! a server that is slow or silent has refused nothing.
use super::address::{self, Address, No, Place, Protocol};
use super::places::{self, Listed};
use super::tools::{self, Said};
use crate::chat::js::J;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// So long the first way to the server has, and the other one after it.
const FIRST: Duration = Duration::from_secs(9);
const SECOND: Duration = Duration::from_secs(7);

/// `usual`, and in a build for tests what the test says in its place.
pub(super) fn limit(usual: Duration) -> Duration {
    #[cfg(debug_assertions)]
    if let Some(said) = std::env::var("MOONSHIP_TEST_SILENCE_MS").ok().and_then(|ms| ms.parse().ok()) {
        return Duration::from_millis(said);
    }
    usual
}

/// Where servers keep the pull request of a number: GitHub's, Gitea's and
/// Codeberg's place, GitLab's, and that of Bitbucket on a server of one's own.
const PULLS: [&str; 3] = ["refs/pull/N/head", "refs/merge-requests/N/head", "refs/pull-requests/N/from"];

/// The ref of pull request `number` in each of those places.
pub(super) fn pulls(number: u64) -> Vec<String> {
    PULLS.iter().map(|place| place.replace('N', &number.to_string())).collect()
}

/// Has `command`, a Git that is to speak with a server, do it as every clone
/// does: over the transports a clone has always had, never with a question to
/// the person, with the SSH agent of their shell, and at GitHub with the
/// account `gh` is signed in with where Git knows no other. An error where the
/// login shell does not say as whom that is.
pub(super) fn to_a_server(command: &mut Command) -> Result<(), crate::agents::environment::Silent> {
    if let Some(gh) = crate::agents::github_program()? {
        // Asked after the helpers the person set up, and for GitHub alone.
        command.args(["-c", &format!("credential.https://github.com.helper=!{} auth git-credential", crate::mcp_list::given::quoted(&gh.to_string_lossy()))]);
        crate::agents::publishing_env(command, true)?;
    }
    command
        .env("GIT_ALLOW_PROTOCOL", "ssh:https:http:git:file")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LANGUAGE", "C")
        .env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes")
        .env("SSH_ASKPASS", "")
        .env("SSH_ASKPASS_REQUIRE", "never");
    crate::agents::publishing_env(command, false)
}

/// What a server told of a repository.
#[derive(Default)]
struct Told {
    /// The branch it begins with.
    default: Option<String>,
    /// The refs that were asked for and are there.
    refs: Vec<String>,
}

impl Told {
    fn read(text: &str) -> Told {
        let mut told = Told::default();
        for line in text.lines() {
            match line.split_once('\t') {
                Some((of, "HEAD")) => {
                    if let Some(branch) = of.strip_prefix("ref: refs/heads/") {
                        told.default = Some(branch.to_owned());
                    }
                }
                Some((_, name)) => told.refs.push(name.to_owned()),
                None => {}
            }
        }
        told
    }

    fn has(&self, name: &str) -> bool {
        self.refs.iter().any(|known| known == name)
    }
}

/// How asking ended.
enum End {
    Told(Told),
    /// Nothing is in it: no branch at all.
    Empty,
    Not(No, String),
}

/// Asks the server behind `url` for its default branch and for `refs`.
fn ask(url: &str, protocol: Option<Protocol>, refs: &[String], limit: Duration) -> End {
    let list = |what: &[&str]| -> Said {
        let mut command = match tools::git_command(Path::new("/")) {
            Ok(command) => command,
            Err(why) => return Said { ok: false, out: String::new(), err: why.into() },
        };
        if let Err(silent) = to_a_server(&mut command) {
            return Said { ok: false, out: String::new(), err: silent.into() };
        }
        command.args(["ls-remote", "--symref"]).args(what);
        tools::run(&mut command, limit)
    };
    let mut what = vec!["--", url, "HEAD"];
    what.extend(refs.iter().map(String::as_str));
    let said = list(&what);
    if !said.ok {
        let no = if said.err == tools::LONG { No::Silent } else { address::why_not(&said.err, protocol.unwrap_or(Protocol::Https)) };
        return End::Not(no, if said.err == tools::LONG { String::new() } else { said.err });
    }
    let told = Told::read(&said.out);
    // One that has branches, and none where its HEAD points, is not empty.
    if told.default.is_none() && told.refs.is_empty() && !said.out.contains("\tHEAD") && list(&["--heads", "--", url]).out.trim().is_empty() {
        return End::Empty;
    }
    End::Told(told)
}

/// Asks over the protocol of the address, then over the other one where that
/// one did not hand it out.
fn ask_both(address: &Address, refs: &[String]) -> End {
    match ask(&address.url, address.protocol, refs, limit(FIRST)) {
        End::Not(no, why) => {
            let Some((other, over)) = address::fallback(address, false) else { return End::Not(no, why) };
            match ask(&other, Some(over), refs, limit(SECOND)) {
                // Silence of one is no refusal of both, and a repository that
                // one of them does not show is there for neither.
                End::Not(second, said) => match (no, second) {
                    (No::Silent | No::Other, _) => End::Not(no, why),
                    (_, No::Missing) => End::Not(second, said),
                    _ => End::Not(no, why),
                },
                told => told,
            }
        }
        told => told,
    }
}

/// A pull request on GitHub, as `gh` tells it: its title, its branch and whose
/// repository that is in.
fn pull_on_github(place: &Place, number: u64) -> Option<J> {
    let asked = format!("repos/{}/{}/pulls/{number}", place.owner, place.name);
    let filter = r#"{title: .title, branch: .head.ref, from: (.head.repo.full_name // "")}"#;
    let said = tools::gh(&["api", "--hostname", "github.com", &asked, "--jq", filter], FIRST)?;
    J::parse(said.out.trim()).filter(|_| said.ok)
}

/// The branch of `/tree/a/b/c` that is there: the longest that is one, since
/// what stands behind it may be a folder in it.
pub(crate) fn branches(said: &str) -> Vec<String> {
    let mut all = Vec::new();
    let mut rest = said.trim_matches('/');
    while !rest.is_empty() && all.len() < 12 {
        all.push(rest.to_owned());
        rest = rest.rsplit_once('/').map_or("", |(before, _)| before);
    }
    all
}

/// Where a clone goes in `above`: below its own name, or in a folder of its
/// owner where another has that name there. One that is there already stays
/// where it is: whoever asks has it on this computer.
fn goes(listed: &Listed, above: &Path, address: &Address, place: Option<&Place>) -> (PathBuf, bool) {
    let plain = above.join(&address.name);
    let taken = plain.symlink_metadata().is_ok() || plain.to_str().is_some_and(|folder| listed.names(folder));
    let Some(place) = place.filter(|_| taken) else { return (plain, false) };
    let same = plain.to_str().and_then(|folder| places::addresses(folder).0).is_some_and(|origin| address::same(&origin, &place.origin()));
    let fine = |part: &str| !part.is_empty() && !part.starts_with(['.', '-']) && !part.contains(['\\', ':']) && !part.ends_with([' ', '.']);
    if same || !place.owner.split('/').all(fine) {
        return (plain, false);
    }
    (above.join(&place.owner).join(&address.name), true)
}

/// `projects look ADDRESS [FOLDER]`: the folder is the one it would go in.
pub(super) fn answer(core: &mut UnixStream, input: &str, above: Option<&str>) -> Result<String, String> {
    let address = address::read(input, super::cloning::preferred())?;
    let place = address::sought(input);
    let listed = Listed::read(core)?;
    let above = match above {
        Some(above) => places::named(above)?,
        None => places::usual_here(&listed),
    };
    let (folder, by_owner) = goes(&listed, &above, &address, place.as_ref());
    let git = tools::has_git();
    let wanted: Vec<String> = place.iter().flat_map(|place| place.branch.iter().flat_map(|said| branches(said)).map(|name| format!("refs/heads/{name}")).chain(place.pull.iter().flat_map(|number| pulls(*number)))).collect();
    let github = place.as_ref().filter(|place| git && place.server == "github.com").and_then(|place| Some((place.clone(), place.pull?)));
    let pull = github.map(|(place, number)| std::thread::spawn(move || pull_on_github(&place, number)));
    let end = if git { Some(ask_both(&address, &wanted)) } else { None };
    let state = match &end {
        None => "nogit",
        Some(End::Told(_)) => "open",
        Some(End::Empty) => "empty",
        Some(End::Not(No::Refused, _)) => "refused",
        Some(End::Not(No::Missing, _)) => "missing",
        Some(End::Not(..)) => "silent",
    };
    let mut answer = J::obj().with("version", 1u64).with("state", state);
    let server = place.as_ref().map_or(address.host.as_str(), |place| &place.server);
    let mut why = match &end {
        Some(End::Not(_, why)) if why.is_empty() => format!("{server} did not answer."),
        Some(End::Not(_, why)) => why.clone(),
        _ => String::new(),
    };
    let mut found = J::obj();
    if let (Some(End::Told(told)), Some(place)) = (&end, &place) {
        if let Some(said) = &place.branch {
            match branches(said).into_iter().find(|name| told.has(&format!("refs/heads/{name}"))) {
                Some(name) => found.set("branch", name),
                None => why = format!("It has no branch {said}."),
            }
        }
        if let Some(number) = place.pull {
            if pulls(number).iter().any(|name| told.has(name)) {
                let mut one = J::obj().with("number", number);
                let more = pull.and_then(|pull| pull.join().ok().flatten()).unwrap_or(J::Null);
                for key in ["title", "branch", "from"] {
                    if let Some(said) = more.str(key).filter(|said| !said.is_empty()) {
                        one.set(key, said);
                    }
                }
                found.set("pull", one);
            } else {
                why = format!("It has no pull request #{number} that can be fetched.");
            }
        }
    }
    if !why.is_empty() {
        answer.set("why", why);
    }
    if let Some(place) = &place {
        answer = answer.with("origin", place.origin()).with("server", place.server.as_str()).with("owner", place.owner.as_str());
    }
    answer = answer.with("name", address.name.as_str()).with("shown", address.shown.as_str());
    if let Some(End::Told(Told { default: Some(branch), .. })) = &end {
        answer.set("default", branch.as_str());
    }
    for key in ["branch", "pull"] {
        if let Some(one) = found.get(key) {
            answer.set(key, one.clone());
        }
    }
    let sign_in = match (state, server) {
        ("refused", "github.com") => "github",
        // Not shown to nobody: signed in, one may see it.
        ("missing", "github.com") if places::account(&super::settings::load()).is_none_or(|account| account.is_empty()) => "github",
        ("refused", _) if address.protocol == Some(Protocol::Ssh) => "key",
        _ => "",
    };
    answer = answer.with("signIn", sign_in).with("folder", folder.to_string_lossy().into_owned());
    if by_owner {
        answer.set("byOwner", true);
    }
    Ok(answer.text())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_branch_and_what_was_asked_for_are_read_from_git_s_list() {
        let told = Told::read("ref: refs/heads/trunk\tHEAD\n1111\tHEAD\n2222\trefs/heads/fix/login\n3333\trefs/pull/812/head\n");
        assert_eq!(told.default.as_deref(), Some("trunk"));
        assert!(told.has("refs/heads/fix/login") && told.has("refs/pull/812/head") && !told.has("refs/heads/fix"));
        assert_eq!(branches("fix/login/src/"), ["fix/login/src", "fix/login", "fix"]);
        assert_eq!(pulls(7), ["refs/pull/7/head", "refs/merge-requests/7/head", "refs/pull-requests/7/from"]);
    }
}

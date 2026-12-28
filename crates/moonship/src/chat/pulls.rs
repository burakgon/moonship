//! The pull requests that an agent's commands opened: found in what it ran
//! and in what that printed, never in what it says it did. Told on the turn
//! they were opened in, as `pulls` (docs/chat.md).

pub mod named;
mod shell;
#[cfg(test)]
mod shell_cases;

use super::js::J;
use shell::{Command, program};

/// The most of one turn that are told.
pub const MOST: usize = 12;

/// A pull request, or a merge request of GitLab's, by where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pull {
    /// `github.com`, or a server of one's own.
    pub host: String,
    /// `team/orbit`; on GitLab with every group it is in.
    pub repo: String,
    pub number: u64,
    /// Its page's address, without what leads further in.
    pub url: String,
}

/// Which program opened one, and so whose addresses are its.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Host {
    GitHub,
    GitLab,
}

impl Pull {
    /// The one that `url` leads to, or a page of: its files, one of its
    /// comments.
    pub fn at(url: &str) -> Option<Pull> {
        read(url).map(|(_, pull)| pull)
    }

    /// Whether both are the same one, however their addresses are written.
    pub fn is(&self, other: &Pull) -> bool {
        self.number == other.number && self.host == other.host && self.repo.eq_ignore_ascii_case(&other.repo)
    }

    /// As a client is told of it.
    pub fn json(&self) -> J {
        J::obj().with("url", self.url.as_str()).with("repo", self.repo.as_str()).with("number", self.number)
    }
}

/// The pull request at an address, and whose it is.
fn read(url: &str) -> Option<(Host, Pull)> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let (host, path) = rest.split_once('/')?;
    let host = host.to_ascii_lowercase();
    // No name and no password before it, which could pass for another place.
    if host.is_empty() || !host.bytes().all(|b| b.is_ascii_alphanumeric() || b".-:".contains(&b)) {
        return None;
    }
    let path = path.split(['?', '#']).next().unwrap_or(path);
    let named = |repo: &str| repo.split('/').all(|part| !part.is_empty() && part != "." && part != ".." && part.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)));
    let of = |by: &str| {
        let (repo, rest) = path.split_once(by)?;
        let number = rest.split('/').next().filter(|n| n.bytes().all(|b| b.is_ascii_digit()) && !n.starts_with('0') && n.len() < 11)?.parse().ok()?;
        Some((repo, number)).filter(|(repo, _)| repo.contains('/') && named(repo))
    };
    if let Some((repo, number)) = of("/-/merge_requests/") {
        return Some((Host::GitLab, Pull { url: format!("https://{host}/{repo}/-/merge_requests/{number}"), host, repo: repo.to_owned(), number }));
    }
    let (repo, number) = of("/pull/").filter(|(repo, _)| repo.matches('/').count() == 1)?;
    Some((Host::GitHub, Pull { url: format!("https://{host}/{repo}/pull/{number}"), host, repo: repo.to_owned(), number }))
}

/// The words of `gh` or `glab` that say what it does, its options left out:
/// `pr`, `create`.
fn asked(words: &[String]) -> Option<(Host, Vec<&str>)> {
    let host = match program(words) {
        "gh" => Host::GitHub,
        "glab" => Host::GitLab,
        _ => return None,
    };
    let mut asked = Vec::new();
    let mut words = words[1..].iter().map(String::as_str);
    while let Some(word) = words.next() {
        match word {
            "-R" | "--repo" | "--hostname" => drop(words.next()),
            word if word.starts_with('-') => {}
            word => asked.push(word),
        }
    }
    Some((host, asked))
}

/// Which host's program a command opens one with, if it does.
fn opens(command: &Command) -> Option<Host> {
    let (host, asked) = asked(&command.words)?;
    let kind = if host == Host::GitHub { "pr" } else { "mr" };
    matches!(asked[..], [of, "create" | "new", ..] if of == kind).then_some(host)
}

/// Whether what a command prints may be the addresses of others.
fn lists(command: &Command) -> bool {
    matches!(asked(&command.words), Some((_, asked)) if matches!(asked[..], ["api", ..] | ["pr" | "mr", "list" | "status" | "ls", ..] | ["search", "prs", ..]))
}

/// Whether a number stands in `text` by itself, as in `gh pr view 12`,
/// `#12` or `/pull/12`: that one was there before.
fn names(text: &str, number: u64) -> bool {
    let number = number.to_string();
    text.match_indices(&number).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + number.len()..].chars().next();
        before.is_none_or(|c| c.is_whitespace() || "#/=(\"'".contains(c)) && after.is_none_or(|c| c.is_whitespace() || ");&|/\"'".contains(c))
    })
}

/// The pull requests that `script`, which printed `out`, opened: those whose
/// address stands alone on a line of that, where a command of it opens one.
/// None where others may be meant: where another command of it lists some or
/// names that very number, or where there came more than it opens. One that
/// was there already, as `gh` says of a branch that has one, was not opened.
pub fn opened(script: &str, out: &str) -> Vec<Pull> {
    // Most scripts say nothing of either.
    if !["gh", "glab"].iter().any(|name| script.contains(name)) || !out.contains("://") {
        return Vec::new();
    }
    let commands = shell::commands(script);
    let creates: Vec<(usize, Host)> = commands.iter().enumerate().filter_map(|(n, command)| Some((n, opens(command)?))).collect();
    if creates.is_empty() {
        return Vec::new();
    }
    // What stands in the words of such a command is said of what it opens.
    let of_it = |mut n: usize| loop {
        if creates.iter().any(|(create, _)| *create == n) {
            return true;
        }
        match commands[n].within {
            Some(outer) => n = outer,
            None => return false,
        }
    };
    let others: Vec<&Command> = (0..commands.len()).filter(|n| !of_it(*n)).map(|n| &commands[n]).collect();
    if others.iter().any(|command| lists(command)) {
        return Vec::new();
    }
    let mut found: Vec<Pull> = Vec::new();
    let mut before = "";
    let out = super::printed::words(out);
    for line in out.lines() {
        let there = before.trim_end().ends_with("already exists:");
        before = line;
        let Some((host, pull)) = read(line.trim()).filter(|_| !there) else { continue };
        let ran = creates.iter().any(|(_, by)| *by == host);
        if ran && !others.iter().any(|command| names(&command.text, pull.number)) && !found.iter().any(|known| known.is(&pull)) {
            found.push(pull);
        }
    }
    // In a loop one command opens many.
    let most = if creates.iter().any(|(n, _)| commands[*n].again) { MOST } else { creates.len() };
    if found.len() > most { Vec::new() } else { found }
}

/// What `git` is asked for, past the options of Git itself: `push` and what
/// comes after it, of `git -C web push --force`.
fn git(words: &[String]) -> Option<&[String]> {
    if program(words) != "git" {
        return None;
    }
    let mut at = 1;
    loop {
        match words.get(at)?.as_str() {
            "-C" | "-c" | "--git-dir" | "--work-tree" => at += 2,
            word if word.starts_with('-') => at += 1,
            _ => return Some(&words[at..]),
        }
    }
}

/// Whether `script` may have changed how a pull request stands: commits went
/// up, or it was edited, merged or closed.
pub fn changes(script: &str) -> bool {
    if !["gh", "glab", "push"].iter().any(|word| script.contains(word)) {
        return false;
    }
    shell::commands(script).iter().any(|command| {
        git(&command.words).is_some_and(|asked| asked[0] == "push")
            || matches!(asked(&command.words), Some((_, asked)) if matches!(asked[..], ["pr" | "mr", "create" | "new" | "merge" | "edit" | "update" | "close" | "reopen" | "ready", ..]))
    })
}

/// The branches that `script`, which printed `out`, brought to a server, each
/// after the address of that as Git printed it. None where a push of it was
/// only tried, which prints the same; none that was turned away or taken off;
/// and none of a push that was told to say nothing.
pub fn pushed(script: &str, out: &str) -> Vec<(String, String)> {
    if !script.contains("push") || !out.contains("To ") {
        return Vec::new();
    }
    let commands = shell::commands(script);
    let mut pushes = commands.iter().filter_map(|command| git(&command.words).filter(|asked| asked[0] == "push")).peekable();
    // `-n` may stand among others: `-fn`. What comes after `-o` is its value.
    let tried = |word: &String| word == "--dry-run" || word.strip_prefix('-').is_some_and(|short| short.chars().all(|c| c.is_ascii_alphabetic()) && short.split('o').next().is_some_and(|flags| flags.contains('n')));
    if pushes.peek().is_none() || pushes.any(|asked| asked.iter().any(tried)) {
        return Vec::new();
    }
    let mut found: Vec<(String, String)> = Vec::new();
    let mut to = "";
    let out = super::printed::words(out);
    for line in out.lines() {
        if let Some(address) = line.strip_prefix("To ") {
            to = address.trim();
        } else if let Some(branch) = went_up(line).filter(|_| !to.is_empty())
            && !found.iter().any(|(there, known)| there == to && known == branch)
        {
            found.push((to.to_owned(), branch.to_owned()));
        }
    }
    found.truncate(MOST);
    found
}

/// The branch that a line of what `git push` prints says went up. Nothing did
/// where it begins with `-`, `!` or `=`, and what is no branch is none.
fn went_up(line: &str) -> Option<&str> {
    let (what, to) = if let Some((how, rest)) = line.split_once('\t') {
        // For programs: "*\trefs/heads/keep:refs/heads/keep\t[new branch]"
        let (refs, what) = rest.split_once('\t').filter(|_| matches!(how, " " | "+" | "*"))?;
        (what, refs.split_once(':')?.1)
    } else {
        // " + 8d5f74b...1a2b3c4 keep -> keep (forced update)"
        let rest = ["   ", " + ", " * "].iter().find_map(|how| line.strip_prefix(how))?;
        let (from, to) = rest.split_once(" -> ")?;
        (from.trim_end().rsplit_once(' ')?.0, to)
    };
    let [what, to] = [what, to].map(|words| words.split(" (").next().unwrap_or(words).trim_end());
    let commit = |name: &str| !name.is_empty() && name.bytes().all(|b| b.is_ascii_hexdigit());
    let is = what == "[new branch]" || what.split_once("..").is_some_and(|(from, to)| commit(from) && commit(to.trim_start_matches('.')));
    let to = to.strip_prefix("refs/heads/").unwrap_or(to);
    (is && !to.is_empty() && !to.starts_with("refs/")).then_some(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(script: &str, out: &str) -> Vec<String> {
        opened(script, out).into_iter().map(|pull| format!("{} {}#{}", pull.host, pull.repo, pull.number)).collect()
    }

    const THREE: &str = "https://github.com/team/orbit/pull/3";

    #[test]
    fn a_pull_request_is_known_by_its_address() {
        let at = |url: &str| Pull::at(url).map(|pull| (pull.repo, pull.number, pull.url));
        let orbit = Some(("team/orbit".to_owned(), 3, THREE.to_owned()));
        for url in [THREE, "https://github.com/team/orbit/pull/3/files", "https://github.com/team/orbit/pull/3#issuecomment-9", "http://GitHub.com/team/orbit/pull/3?w=1"] {
            assert_eq!(at(url), orbit, "{url}");
        }
        assert_eq!(at("https://git.orbit.dev/web/apps/list/-/merge_requests/12/diffs"), Some(("web/apps/list".into(), 12, "https://git.orbit.dev/web/apps/list/-/merge_requests/12".into())));
        for url in [
            "https://github.com/team/orbit/pull/new/keep", "https://github.com/team/orbit/issues/3", "https://github.com/team/orbit/pull/", "https://github.com/team/orbit/pull/03", "https://github.com/orbit/pull/3",
            "https://github.com/a/b/c/pull/3", "https://github.com/../b/pull/3", "https://github.com@evil.dev/team/orbit/pull/3", "https://user:pw@github.com/team/orbit/pull/3", "github.com/team/orbit/pull/3", "https://github.com/te am/orbit/pull/3",
        ] {
            assert_eq!(at(url), None, "{url}");
        }
        let one = Pull::at(THREE).unwrap();
        assert!(one.is(&Pull::at("https://github.com/Team/Orbit/pull/3/files").unwrap()) && !one.is(&Pull::at("https://git.orbit.dev/team/orbit/pull/3").unwrap()));
        assert_eq!(one.json().text(), r#"{"url":"https://github.com/team/orbit/pull/3","repo":"team/orbit","number":3}"#);
    }

    #[test]
    fn one_is_opened_by_the_command_that_opens_it_and_by_no_other() {
        let orbit = ["github.com team/orbit#3"];
        for script in [
            "gh pr create --fill",
            "git push -u origin keep && gh pr create --title 'Keep the list' --body \"$(cat <<'EOF'\nCloses #12, as gh pr list said.\nEOF\n)\"",
            "cd web && GH_REPO=team/orbit timeout 60 gh pr create --fill --draft 2>&1 | tail -1",
            "/opt/homebrew/bin/gh -R team/orbit pr new --fill",
            "url=\"$(gh pr create --fill)\" && echo \"$url\"",
            "bash -lc 'gh pr create --fill && gh pr checks --watch'",
            "if git push; then gh pr create --fill; fi",
        ] {
            assert_eq!(told(script, &format!("Creating pull request for keep into main in team/orbit\n\n{THREE}\n")), orbit, "{script}");
        }
        for (script, out) in [
            ("echo 'gh pr create'", THREE),
            ("gh pr create --help", "Create a pull request on GitHub.\n  https://github.com/team/orbit/pull/3 is one"),
            ("gh pr view 3 --web", THREE),
            ("gh pr create --fill; gh pr list", THREE),
            ("gh pr create --fill && gh api repos/team/orbit/pulls", THREE),
            ("gh pr view 3; gh pr create --fill", THREE),
            ("printf 'https://github.com/team/orbit/pull/3'; gh pr create --dry-run", THREE),
            ("gh pr create --fill", "https://github.com/team/orbit/pull/3\nhttps://github.com/team/orbit/pull/2"),
            ("glab mr create --fill", THREE),
            // It has one already: said as an error, with where it is.
            ("gh pr create --fill", "a pull request for branch \"keep\" into branch \"main\" already exists:\nhttps://github.com/team/orbit/pull/3"),
            ("gh pr create --fill", "Warning: 1 uncommitted change\n"),
        ] {
            assert_eq!(told(script, out), [] as [&str; 0], "{script}");
        }
        // Several, by several commands or by one in a loop, each once; and
        // one of GitLab's, whose line begins with blanks.
        let two = "https://github.com/team/orbit/pull/3\nhttps://github.com/team/server/pull/8\nhttps://github.com/team/orbit/pull/3\n";
        for script in ["gh pr create --fill && cd ../server && gh pr create --fill", "for d in orbit server; do (cd $d && gh pr create --fill); done"] {
            assert_eq!(told(script, two), ["github.com team/orbit#3", "github.com team/server#8"], "{script}");
        }
        assert_eq!(told("glab mr create --fill --yes", "\n!7 Keep the list (keep)\n https://git.orbit.dev/web/list/-/merge_requests/7\n"), ["git.orbit.dev web/list#7"]);
        // As a Terminal has it, with colours.
        assert_eq!(told("gh pr create --fill", &format!("\u{1b}[32m{THREE}\u{1b}[0m\r\n")), orbit);
    }

    #[test]
    fn what_may_have_changed_one_is_known_by_its_command() {
        for script in ["git push", "git add -A && git -C web -c push.default=current push --force-with-lease", "gh pr merge --squash", "gh pr ready 3 --undo", "glab mr update 7 --ready", "gh pr create"] {
            assert!(changes(script), "{script}");
        }
        for script in ["git stash push", "git commit -m 'gh pr merge'", "gh pr view 3", "gh pr checks", "npm run push", "echo git push"] {
            assert!(!changes(script), "{script}");
        }
    }

    #[test]
    fn a_branch_that_went_up_is_known_by_what_git_says_of_it() {
        let to = "git@github.com:team/orbit.git";
        let of = |script: &str, out: &str| pushed(script, out).into_iter().map(|(there, branch)| if there == to { branch } else { format!("{there} {branch}") }).collect::<Vec<_>>();
        let said = |lines: &str| format!("Enumerating objects: 5, done.\nTo {to}\n{lines}\nbranch 'keep' set up to track 'origin/keep'.\n");
        for line in [
            "   a1b2c3d..e4f5a6b  keep -> keep",
            " + a1b2c3d...e4f5a6b keep -> keep (forced update)",
            " * [new branch]      HEAD -> keep",
            " * [new branch]      keep -> refs/heads/keep",
            "*\trefs/heads/keep:refs/heads/keep\t[new branch]",
            " \trefs/heads/keep:refs/heads/keep\ta1b2c3d..e4f5a6b",
            "+\tHEAD:refs/heads/keep\ta1b2c3d...e4f5a6b (forced update)",
        ] {
            assert_eq!(of("git add -A && git push 2>&1", &said(line)), ["keep"], "{line}");
        }
        for line in [
            " * [new tag]         v1.0.0 -> v1.0.0",
            " * [new reference]   refs/notes/commits -> refs/notes/commits",
            " - [deleted]         keep",
            " ! [rejected]        keep -> keep (fetch first)",
            " = [up to date]      keep -> keep",
            "*\trefs/tags/v1:refs/tags/v1\t[new tag]",
            "-\t:refs/heads/keep\t[deleted]",
            "Everything up-to-date",
            "keep -> keep",
        ] {
            assert_eq!(of("git push", &said(line)), [""; 0], "{line}");
        }
        let line = said("   a1b2c3d..e4f5a6b  keep -> keep");
        assert_eq!(of("git -C ../orbit push origin keep", &line), ["keep"]);
        for script in ["git push --dry-run", "git push -fn", "git -C push status", "git stash push", "echo git push"] {
            assert_eq!(of(script, &line), [""; 0], "{script}");
        }
        // The value of an option of the server's is none of these.
        assert_eq!(of("git push -o none", &line), ["keep"]);
        // Two repositories in one command.
        let two = format!("{line}To https://github.com/team/server\n   1111111..2222222  keep -> keep\n");
        assert_eq!(of("git push && git -C ../server push", &two), ["keep", "https://github.com/team/server keep"]);
    }
}

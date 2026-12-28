//! The pull requests and issues that an answer names by their numbers:
//! `#12` of the repository the conversation works in, `team/orbit#12` of any
//! on GitHub. The program tells what each leads to (`paths` in docs/chat.md),
//! as it alone knows which repository that is; whoever shows the answer makes
//! links of them in plain words, never in code or within another link.

use super::Pull;
use crate::chat::js::J;
use crate::projects::pull_facts as facts;

const GITHUB: &str = "https://github.com/";
/// The most that are told of one answer.
const MOST: usize = 60;

/// One that is named: where its words begin, the words, the repository
/// before the number where one stands there, and the number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Named<'t> {
    pub at: usize,
    pub words: &'t str,
    repo: Option<&'t str>,
    number: u64,
}

/// Those that `text` names, in their order: none that is a part of something
/// longer, as in `&#39;`, `C#7`, `#1.5`, `#1/2` or `#316..#320`.
pub fn named(text: &str) -> Vec<Named<'_>> {
    let mut all: Vec<Named<'_>> = Vec::new();
    for (sign, _) in text.match_indices('#') {
        let digits = text[sign + 1..].bytes().take_while(u8::is_ascii_digit).count();
        let end = sign + 1 + digits;
        let Some(number) = text[sign + 1..end].parse().ok().filter(|_| digits < 11 && !text[sign + 1..].starts_with('0')) else { continue };
        let at = repository_before(text, sign).unwrap_or(sign);
        // After a slash only as the next of several: `#12/#13`.
        let next = all.last().is_some_and(|last| text.get(last.at + last.words.len()..at) == Some("/"));
        let within = text[..at].chars().next_back().is_some_and(|before| before.is_alphanumeric() || "_./#&-".contains(before));
        if within && !next || goes_on(&text[end..]) {
            continue;
        }
        all.push(Named { at, words: &text[at..end], repo: Some(&text[at..sign]).filter(|repo| !repo.is_empty()), number });
    }
    all
}

/// Where `team/orbit` begins that ends at `end`, if one does.
fn repository_before(text: &str, end: usize) -> Option<usize> {
    let part = |end: usize| text[..end].char_indices().rev().take_while(|(_, c)| c.is_ascii_alphanumeric() || "_.-".contains(*c)).last().map(|(at, _)| at);
    let name = part(end)?;
    part(name.checked_sub(1).filter(|&slash| text.as_bytes()[slash] == b'/')?)
}

/// Whether a number goes on in `rest`, which stands right after it. A full
/// stop ends it, unless more of a number or of a range comes behind.
fn goes_on(rest: &str) -> bool {
    let more = |c: char| c.is_alphanumeric() || "_#".contains(c);
    match rest.chars().next() {
        Some('.') => rest.trim_start_matches('.').starts_with(more),
        Some('/') => rest[1..].starts_with(|c: char| c.is_ascii_digit()),
        next => next.is_some_and(more),
    }
}

/// What is told of an answer that says `text`, of a conversation in `folder`:
/// the `words` as they stand there and the `url` they lead to. Of what
/// `known` has, the pull requests of the conversation, each with whether the
/// answer's own turn opened it, the address is that of a pull request; of all
/// others GitHub finds out what it is.
pub fn told(text: &str, folder: &str, known: &[(Pull, bool)]) -> Vec<J> {
    let all = named(text);
    if all.is_empty() {
        return Vec::new();
    }
    let (own, elsewhere) = facts::repository_of(folder);
    let known: Vec<&(Pull, bool)> = known.iter().filter(|(pull, _)| pull.host == "github.com").collect();
    let of = |repo: &str, number: u64| known.iter().find(|(pull, _)| pull.number == number && pull.repo.eq_ignore_ascii_case(repo)).map(|(pull, _)| pull.url.clone());
    let leads = |one: &Named<'_>| match one.repo {
        // On another host such words may be of a repository there.
        Some(_) if elsewhere => None,
        Some(repo) => of(repo, one.number).or_else(|| address(repo, one.number)),
        // What the turn opened itself, then what the conversation has of its
        // own repository, then of another of its project.
        None => {
            let same = || known.iter().filter(|(pull, _)| pull.number == one.number);
            let here = same().find(|(_, here)| *here).map(|(pull, _)| pull.url.clone());
            here.or_else(|| of(own.as_deref()?, one.number)).or_else(|| same().next_back().map(|(pull, _)| pull.url.clone())).or_else(|| address(own.as_deref()?, one.number))
        }
    };
    let mut told: Vec<J> = Vec::new();
    for one in &all {
        if told.len() < MOST && !told.iter().any(|told| told.str("words") == Some(one.words)) && let Some(url) = leads(one) {
            told.push(J::obj().with("words", one.words).with("url", url));
        }
    }
    told
}

/// The page of `number` in `repo`, an issue's or a pull request's: GitHub
/// leads from the one to the other.
fn address(repo: &str, number: u64) -> Option<String> {
    let url = format!("{GITHUB}{repo}/issues/{number}");
    at(&url).is_some().then_some(url)
}

/// The repository and the number of the issue or the pull request on GitHub
/// that `url` leads to, or to a page of.
pub fn at(url: &str) -> Option<(&str, u64)> {
    let rest = url.get(..GITHUB.len()).filter(|start| start.eq_ignore_ascii_case(GITHUB)).map(|_| &url[GITHUB.len()..])?;
    let (repo, page) = rest.split_once("/issues/").or_else(|| rest.split_once("/pull/"))?;
    let number = page.split(['/', '?', '#']).next().filter(|number| number.len() < 11 && number.bytes().all(|b| b.is_ascii_digit()) && !number.starts_with('0'))?;
    Some((repo, number.parse().ok()?)).filter(|(repo, _)| facts::is_repository(repo))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<&str> {
        let all = named(text);
        assert!(all.iter().all(|one| text[one.at..].starts_with(one.words)));
        all.iter().map(|one| one.words).collect()
    }

    #[test]
    fn a_number_is_named_by_itself_and_never_as_a_part_of_something_longer() {
        for (text, all) in [
            ("#42", &["#42"][..]),
            ("Fixed in #42.", &["#42"]),
            ("As in #42... and (#43), „#44“", &["#42", "#43", "#44"]),
            ("a #42-related change", &["#42"]),
            ("#42/#43/#44", &["#42", "#43", "#44"]),
            ("#12’yi kapattım, #13'te kaldı", &["#12", "#13"]),
            ("See team/orbit#7, team/web.app#8 and #9", &["team/orbit#7", "team/web.app#8", "#9"]),
        ] {
            assert_eq!(words(text), all, "{text}");
        }
        for text in ["#42#", "##42", "a#42", "ş#42", "_#42", "&#39;", "/#42", "x-#42", "#1.5", "#316..#320", "#1/2", "#42nd", "#42_a", "#042", "#0", "# 42", "#", "C#7", "a/b/c#12", "https://orbit.dev/a#12", "#12345678901"] {
            assert_eq!(words(text), [""; 0], "{text}");
        }
        assert_eq!(named("team/orbit#7")[0], Named { at: 0, words: "team/orbit#7", repo: Some("team/orbit"), number: 7 });
        assert_eq!(named("(#7)")[0], Named { at: 1, words: "#7", repo: None, number: 7 });
    }

    #[test]
    fn an_address_on_github_is_known_as_an_issue_or_a_pull_request() {
        for url in ["https://github.com/team/orbit/issues/12", "https://github.com/team/orbit/pull/12", "https://GitHub.com/team/orbit/pull/12/files#diff-a", "https://github.com/team/orbit/issues/12?a=b", "https://github.com/team/orbit/issues/12#issuecomment-1"] {
            assert_eq!(at(url), Some(("team/orbit", 12)), "{url}");
        }
        for url in ["https://github.com/team/orbit", "https://github.com/team/orbit/issues", "https://github.com/team/orbit/issues/new", "https://github.com/team/../issues/1", "https://github.com/a/b/c/issues/1", "https://git.orbit.dev/team/orbit/issues/12", "https://github.com.evil.dev/team/orbit/issues/1", "http://github.com/team/orbit/issues/12", "team/orbit#12"] {
            assert_eq!(at(url), None, "{url}");
        }
    }

    #[test]
    fn a_number_leads_to_what_the_conversation_has_and_else_to_its_own_repository() {
        let lab = std::env::temp_dir().join(format!("ms-named-pulls-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&lab);
        std::fs::create_dir_all(&lab).unwrap();
        let lab = lab.canonicalize().unwrap();
        let folder = |name: &str, remotes: &[(&str, &str)]| {
            let folder = lab.join(name);
            std::fs::create_dir_all(folder.join(".git")).unwrap();
            std::fs::create_dir_all(folder.join("src")).unwrap();
            let config: String = remotes.iter().map(|(name, url)| format!("[remote \"{name}\"]\n\turl = {url}\n")).collect();
            std::fs::write(folder.join(".git/config"), config).unwrap();
            folder.join("src").display().to_string()
        };
        let orbit = folder("orbit", &[("origin", "git@github.com:ada/orbit.git"), ("upstream", "https://github.com/team/orbit")]);
        let pull = |url: &str, here: bool| (Pull::at(url).unwrap(), here);
        let known = [pull("https://github.com/team/orbit/pull/3", false), pull("https://github.com/team/server/pull/8", false), pull("https://github.com/team/server/pull/3", false), pull("https://git.orbit.dev/web/list/-/merge_requests/5", true)];
        let leads = |text: &str, folder: &str, known: &[(Pull, bool)]| -> Vec<String> { told(text, folder, known).iter().map(|one| format!("{} > {}", one.str("words").unwrap(), one.str("url").unwrap().trim_start_matches("https://github.com/"))).collect() };
        // Where the repository came from, before the person's own copy.
        assert_eq!(leads("#3 and #4, #5 and #4 again", &orbit, &known), ["#3 > team/orbit/pull/3", "#4 > team/orbit/issues/4", "#5 > team/orbit/issues/5"]);
        assert_eq!(leads("#8, team/server#8, team/server#9", &orbit, &known), ["#8 > team/server/pull/8", "team/server#8 > team/server/pull/8", "team/server#9 > team/server/issues/9"]);
        // What its own turn opened comes before all.
        assert_eq!(leads("#3", &orbit, &[known[0].clone(), pull("https://github.com/team/server/pull/3", true)]), ["#3 > team/server/pull/3"]);
        // Without a repository only what says which; on another host nothing.
        let none = lab.join("none").display().to_string();
        assert_eq!(leads("#4 and team/orbit#4", &none, &[]), ["team/orbit#4 > team/orbit/issues/4"]);
        let lab_host = folder("lab", &[("origin", "git@git.orbit.dev:web/list.git")]);
        assert_eq!(leads("#4 and web/list#4", &lab_host, &[]), [""; 0]);
        std::fs::remove_dir_all(&lab).unwrap();
    }
}

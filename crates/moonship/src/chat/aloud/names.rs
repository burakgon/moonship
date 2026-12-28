//! What is said by a name of its own: the file a path leads to, a page's
//! address, the signs of keys; and what is not said at all, as a tag of HTML
//! is.
use super::languages::Words;
use crate::chat::paths::named;
use crate::projects::address::percent_decoded;
use std::ops::Range;

/// A file as it is said: its name and the lines after it, each by where it
/// stands in what was written, in characters.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct File {
    pub name: Range<usize>,
    pub lines: Vec<Range<usize>>,
}

/// Where files are on a computer of its own: a path from anywhere else, as
/// `/api/users.json`, may be one of a server.
const ROOTS: [&str; 24] = [
    "Users", "home", "tmp", "var", "etc", "opt", "mnt", "Volumes", "private", "root", "usr", "bin", "sbin", "lib", "lib64", "srv", "dev", "proc", "sys", "run", "boot", "media", "workspace", "workspaces",
];
/// What the name of a computer ends with, not that of a file.
const HOSTS: [&str; 24] = [
    "com", "net", "org", "io", "dev", "app", "ai", "co", "edu", "gov", "mil", "info", "biz", "xyz", "me", "tv", "gg", "chat", "cloud", "site", "online", "tech", "store", "link",
];

/// What `written` names, where it is the path of a file: whole, as in a pair
/// of backticks where it is `code`, else in plain words, where only what
/// cannot be anything else is one.
pub(super) fn file(written: &str, code: bool) -> Option<File> {
    let (end, lines) = placed(written);
    let path = &written[..end];
    let drive = path.as_bytes().get(1) == Some(&b':') && path.starts_with(|c: char| c.is_ascii_alphabetic()) && path[2..].starts_with(['/', '\\']);
    let divides: &[char] = if drive { &['/', '\\'] } else { &['/'] };
    let from = path.rfind(divides).map_or(0, |at| at + 1);
    let name = &path[from..];
    let folders: Vec<&str> = path[..from.saturating_sub(1)].split(divides).collect();
    let rooted = drive || ["/", "~/", "./", "../", "file://"].iter().any(|start| path.starts_with(start));
    let whole = if path.contains(char::is_whitespace) { code && spaced(path) } else { true };
    let odd = |c: char| c.is_control() || "`<>|*?\"#".contains(c) || (!rooted && ",;:=&!%'".contains(c));
    if !named(name) || !whole || path.contains(odd) || (path.contains("://") && !path.starts_with("file://")) {
        return None;
    }
    let first = path.split(divides).next().unwrap_or_default();
    let host = !rooted && first.rsplit_once('.').is_some_and(|(before, last)| !before.is_empty() && HOSTS.iter().any(|known| last.eq_ignore_ascii_case(known)));
    let is = match code {
        // A name alone is said as it is written in any case.
        true => !host && (from > 0 || !lines.is_empty()) && !first.starts_with('$'),
        false if path.starts_with('/') => !lines.is_empty() || folders.get(1).is_some_and(|root| ROOTS.contains(root)),
        false if rooted => true,
        // "Node.js/Bun.js", "1/2.5x" are two things and not a path.
        false => from > 0 && !host && folders.iter().all(|folder| folder.chars().any(char::is_alphabetic) && !folder.trim_start_matches('.').contains('.')),
    };
    if !is {
        return None;
    }
    let count = |at: usize| written[..at].chars().count();
    Some(File { name: count(from)..count(end), lines: lines.into_iter().map(|line| count(line.start)..count(line.end)).collect() })
}

/// Whether a path with blanks in it is one, and no command with what it is
/// given: below a person's folders, with no flag in it.
fn spaced(path: &str) -> bool {
    let blank = path.find(' ').unwrap_or(path.len());
    let own = ["/Users/", "/home/", "/Volumes/", "~/"].iter().any(|root| path.starts_with(root));
    own && !path.split(' ').any(|word| word.starts_with('-') && word.len() > 1) && !path[..blank].split('/').any(|folder| folder == "bin" || folder == "sbin")
}

/// Where the path in `written` ends, and the lines named after it: `:42`,
/// `:42:7`, whose column is not said, `:10-20`, `#L42`, `#L4-L9`.
fn placed(written: &str) -> (usize, Vec<Range<usize>>) {
    let digits = |end: usize| end - written[..end].bytes().rev().take_while(u8::is_ascii_digit).count();
    if let Some(at) = written.rfind(['#']).filter(|at| written[at + 1..].starts_with(['L', 'l'])) {
        let number = |from: usize| {
            let to = from + written[from..].bytes().take_while(u8::is_ascii_digit).count();
            let column = written[to..].strip_prefix(['C', 'c']).map_or(0, |rest| 1 + rest.bytes().take_while(u8::is_ascii_digit).count());
            (to > from).then_some((from..to, to + column))
        };
        if let Some((line, after)) = number(at + 2) {
            if after == written.len() {
                return (at, vec![line]);
            }
            let second = written[after..].strip_prefix('-').map(|rest| after + 1 + usize::from(rest.starts_with(['L', 'l'])));
            if let Some((last, _)) = second.and_then(number).filter(|(_, end)| *end == written.len()) {
                return (at, vec![line, last]);
            }
        }
        return (written.len(), vec![]);
    }
    let last = digits(written.len());
    if last == written.len() || last == 0 {
        return (written.len(), vec![]);
    }
    let before = digits(last - 1);
    let after_a_colon = |at: usize| at > 0 && written.as_bytes()[at - 1] == b':';
    match written.as_bytes()[last - 1] {
        b':' if before < last - 1 && after_a_colon(before) => (before - 1, std::iter::once(before..last - 1).collect()),
        b':' => (last - 1, std::iter::once(last..written.len()).collect()),
        b'-' if before < last - 1 && after_a_colon(before) => (before - 1, vec![before..last - 1, last..written.len()]),
        _ => (written.len(), vec![]),
    }
}

/// Whether a path may begin after `c`.
pub(super) fn before_a_path(c: char) -> bool {
    c.is_whitespace() || "([\"'“”‘’‚‛«»„‟‹›,;".contains(c) || of_china(c)
}

/// The marks of Chinese, Japanese and Arabic, which part words without a
/// blank.
fn of_china(c: char) -> bool {
    matches!(c, '\u{3001}'..='\u{3003}' | '\u{3008}'..='\u{3011}' | '\u{ff01}'..='\u{ff0f}' | '\u{ff1a}'..='\u{ff20}' | '،' | '؛' | '؟' | '۔')
}

/// The longest path there is on a computer, about.
const LONGEST: usize = 1024;

/// The word that `rest` begins with, as far as a path may go in it: without
/// the marks of the sentence after it. Nothing where no path can be in it.
pub(super) fn path_in(rest: &[char]) -> String {
    let long = rest.iter().take(LONGEST + 1).take_while(|c| !c.is_whitespace() && !"<>\"'“”‘’‚‛«»„‟‹›`".contains(**c) && !of_china(**c)).count();
    let word = &rest[..long];
    if long > LONGEST || !word.iter().any(|c| matches!(c, '/' | '\\')) {
        return String::new();
    }
    let more = |word: &[char], close: char, open: char| word.iter().filter(|c| **c == close).count() > word.iter().filter(|c| **c == open).count();
    let mut end = long;
    while end > 0 {
        let word = &word[..end];
        let goes = match word[end - 1] {
            ')' => more(word, ')', '('),
            ']' => more(word, ']', '['),
            c => ".,;!?:…".contains(c),
        };
        if !goes {
            break;
        }
        end -= 1;
    }
    word[..end].iter().collect()
}

/// The file that a link leads to, where its words name just that one: its
/// name, and its lines.
pub(super) fn linked(words: &str, to: &str) -> Option<(String, Vec<String>)> {
    if to.contains("://") && !to.starts_with("file://") {
        return None;
    }
    let to = to.strip_prefix("file://").unwrap_or(to);
    let to = percent_decoded(to).unwrap_or_else(|| to.to_owned());
    let (end, lines) = placed(&to);
    let (path, words) = (to[..end].trim_start_matches("./"), words.trim());
    let (last, said) = placed(words);
    let label = words[..last].trim_start_matches("./");
    let name = path.rsplit('/').next()?;
    let same = |(a, b): (&Range<usize>, &Range<usize>)| to[a.clone()] == words[b.clone()];
    let ends = path == label || path.strip_suffix(label).is_some_and(|before| before.ends_with('/'));
    let fits = named(name) && !label.is_empty() && ends && said.len() <= lines.len() && lines.iter().zip(&said).all(same);
    fits.then(|| (name.to_owned(), lines.iter().map(|line| to[line.clone()].to_owned()).collect()))
}

/// Whether a link's words are the address it leads to.
pub(super) fn bare(words: &str, to: &str) -> bool {
    let rest = to.strip_prefix("https://").or_else(|| to.strip_prefix("http://"));
    rest.is_some_and(|rest| words == to || words == rest)
}

/// The most of an address with one short part after its computer's name.
const SHORT: usize = 32;

/// What a page's address is said as: what it is of a repository, else the
/// name of its computer, with the one short part after it.
pub(super) fn address(to: &str, words: &Words) -> String {
    let Some((_, rest)) = to.split_once("://") else { return to.to_owned() };
    let (place, more) = rest.find(['?', '#']).map_or((rest, false), |at| (&rest[..at], true));
    let (host, path) = place.split_once('/').unwrap_or((place, ""));
    let host = host.rsplit('@').next().unwrap_or(host);
    // The port goes, but not a part of an address of numbers.
    let host = host.rsplit_once(':').filter(|(before, port)| port.bytes().all(|b| b.is_ascii_digit()) && (!before.contains('[') || before.ends_with(']'))).map_or(host, |(before, _)| before);
    let host = host.to_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    if let Some(said) = repository(host, &parts, words) {
        return said;
    }
    match parts[..] {
        [part] if !more && host.chars().count() + 1 + part.chars().count() <= SHORT => format!("{host}/{}", decoded(part)),
        _ => host.to_owned(),
    }
}

/// What an address is of a repository on GitHub or GitLab.
fn repository(host: &str, parts: &[&str], words: &Words) -> Option<String> {
    let site = match host {
        "github.com" => "GitHub",
        "gitlab.com" => "GitLab",
        _ => return None,
    };
    // GitLab has groups in groups, and "-" between a project and its pages.
    let dash = parts.iter().position(|part| *part == "-").filter(|at| site == "GitLab" && *at > 0);
    let (project, pages) = match dash {
        Some(at) => (&parts[..at], &parts[at + 1..]),
        None if site == "GitLab" => (parts, &parts[..0]),
        None => parts.split_at(parts.len().min(2)),
    };
    let project = project.last()?;
    let said = |words: &str, a: &str, b: &str| words.replace("{a}", a).replace("{b}", b);
    Some(match pages {
        ["pull", id, ..] => said(words.pull, project, id),
        ["merge_requests", id, ..] => said(words.merge, project, id),
        ["issues", id, ..] => said(words.issue, project, id),
        ["commit", id, ..] => said(words.commit, project, id.get(..7).unwrap_or(id)),
        ["blob", _, .., file] => said(words.within, &decoded(file), project),
        _ => said(words.site, project, site),
    })
}

fn decoded(part: &str) -> String {
    let said = percent_decoded(part).unwrap_or_else(|| part.to_owned());
    said.split(char::is_control).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
}

/// How many signs of keys `rest` begins with: those of one key or more held,
/// with the arrow after them, or one that is a key alone. An arrow alone is
/// none: "A → B".
pub(super) fn keys(rest: &[char]) -> usize {
    let held = rest.iter().take_while(|c| "⌘⌥⇧⌃".contains(**c)).count();
    match rest.get(held) {
        Some('↑' | '↓' | '←' | '→') if held > 0 => held + 1,
        _ if held > 0 => held,
        // With this after it, it is a picture and no key.
        Some('↩') if rest.get(1) == Some(&'\u{fe0f}') => 0,
        Some(c) if "⎋⏎↵↩⌤⌫⌦⇥⇪⇞⇟".contains(*c) => 1,
        _ => 0,
    }
}

/// What the sign of a key is called.
pub(super) fn key(sign: char, words: &Words) -> &'static str {
    match sign {
        '⌘' => "Command",
        '⌥' => "Option",
        '⇧' => "Shift",
        '⌃' => "Control",
        '⎋' => "Escape",
        '⏎' | '↵' | '↩' => "Return",
        '⌤' => "Enter",
        '⌫' => "Delete",
        '⌦' => "Forward Delete",
        '⇥' => "Tab",
        '⇪' => "Caps Lock",
        '⇞' => "Page Up",
        '⇟' => "Page Down",
        '↑' => words.arrows[0],
        '↓' => words.arrows[1],
        '←' => words.arrows[2],
        _ => words.arrows[3],
    }
}

/// The HTML that answers have in their words, which only marks: any other
/// word in angle brackets is one of the answer's, as `Vec<String>` is.
const TAGS: [&str; 30] = [
    "a", "abbr", "blockquote", "br", "center", "details", "div", "em", "font", "h1", "h2", "h3", "hr", "img", "ins", "li", "mark", "ol", "p", "picture", "small", "span", "strong", "sub", "summary", "sup", "table", "td", "u", "ul",
];

/// How much of `rest` is not said: a tag, the brackets of a secret's name.
pub(super) fn silent(rest: &[char]) -> Option<usize> {
    match rest.first()? {
        '<' => {
            let from = 1 + usize::from(rest.get(1) == Some(&'/'));
            let name: String = rest[from..].iter().take_while(|c| c.is_ascii_alphanumeric()).map(char::to_ascii_lowercase).collect();
            let end = from + rest[from..].iter().position(|c| matches!(c, '>' | '<' | '\n'))?;
            (rest[end] == '>' && TAGS.contains(&name.as_str())).then_some(end + 1)
        }
        '⟦' | '⟧' => Some(1),
        _ => None,
    }
}

/// The letter that an HTML name at the start of `rest` stands for, and how
/// long it is.
pub(super) fn entity(rest: &[char]) -> Option<(char, usize)> {
    const NAMES: [(&str, char); 7] = [("&nbsp;", '\u{a0}'), ("&amp;", '&'), ("&lt;", '<'), ("&gt;", '>'), ("&quot;", '"'), ("&#39;", '\''), ("&apos;", '\'')];
    let at = |name: &str| rest.first() == Some(&'&') && name.chars().enumerate().all(|(n, c)| rest.get(n) == Some(&c));
    NAMES.iter().find(|(name, _)| at(name)).map(|(name, c)| (*c, name.len()))
}

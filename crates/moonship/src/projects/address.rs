//! A repository's address as a person pastes it: a Git URL, the address of
//! its page, or `owner/name`; the folder it is cloned into, as ghq lays
//! them out; the same address over the other protocol; and what Git prints
//! of a clone's progress. The rules are ported from T3 Code (MIT):
//! `packages/shared/src/cloneUrl.ts`,
//! `packages/client-runtime/src/operations/projects.ts` and
//! `apps/server/src/project/gitCloneProgress.ts`.

/// How Git reaches a repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Protocol {
    Ssh,
    Https,
}

/// An address read: what Git is given, how it is shown, its host and the
/// path on it (`owner/name`, no `.git`), and the folder name it clones to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Address {
    pub url: String,
    pub shown: String,
    pub protocol: Option<Protocol>,
    pub host: String,
    pub path: String,
    pub name: String,
    /// A folder on this computer, or `file://`: no protocol to fall back to.
    pub local: bool,
}

/// What `owner/name` alone stands for: GitHub's, as `gh` clones it.
const SHORTHAND_HOST: &str = "github.com";

/// The parts of a URL Git reaches over SSH or HTTPS.
struct Parsed<'a> {
    protocol: Protocol,
    host: &'a str,
    path: &'a str,
    port: bool,
    scp: bool,
    /// It names a user and a password, or a token, for HTTPS.
    login: bool,
}

fn parse(url: &str) -> Option<Parsed<'_>> {
    let url = url.trim();
    for (scheme, protocol) in [("ssh://", Protocol::Ssh), ("git+ssh://", Protocol::Ssh), ("https://", Protocol::Https), ("http://", Protocol::Https)] {
        let Some(rest) = url.get(..scheme.len()).filter(|s| s.eq_ignore_ascii_case(scheme)).map(|_| &url[scheme.len()..]) else { continue };
        let (authority, path) = rest.split_once('/')?;
        // Userinfo may hold `@`: the last one before the first slash ends it.
        let (login, hostport) = match authority.rfind('@') {
            Some(at) => (Some(&authority[..at]), &authority[at + 1..]),
            None => (None, authority),
        };
        let (host, port) = match hostport.strip_prefix('[') {
            Some(v6) => {
                let (inner, after) = v6.split_once(']')?;
                (&hostport[..inner.len() + 2], !after.is_empty())
            }
            None => match hostport.split_once(':') {
                Some((host, _)) => (host, true),
                None => (hostport, false),
            },
        };
        if host.is_empty() || path.is_empty() || host.contains(char::is_whitespace) {
            return None;
        }
        let login = protocol == Protocol::Https && login.is_some_and(|login| !login.is_empty());
        return Some(Parsed { protocol, host, path, port, scp: false, login });
    }
    if url.contains("://") || url.starts_with('/') || url.starts_with('.') || url.starts_with('~') {
        return None;
    }
    // `[user@]host:path`, as scp writes it.
    let (before, path) = url.split_once(':')?;
    if path.starts_with("//") || path.is_empty() || before.contains('/') || before.contains(char::is_whitespace) {
        return None;
    }
    let host = before.rsplit_once('@').map_or(before, |(_, host)| host);
    (!host.is_empty()).then_some(Parsed { protocol: Protocol::Ssh, host, path, port: false, scp: true, login: false })
}

/// `owner/name`, as GitHub names one: the owner of up to 39 letters,
/// digits and `-`, not beginning with `-`.
fn shorthand(text: &str) -> Option<(&str, &str)> {
    let (owner, name) = text.split_once('/')?;
    let first = owner.chars().next()?;
    let name_ok = !name.is_empty() && name.len() <= 100 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) && !matches!(name, "." | "..");
    (first.is_ascii_alphanumeric() && owner.len() <= 39 && owner.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') && name_ok)
        .then_some((owner, name.strip_suffix(".git").unwrap_or(name)))
}

/// Where a repository's own page leads, for the address of a page in it:
/// `https://github.com/o/r/tree/main` is `https://github.com/o/r`. Git's own
/// address stays as it is.
fn from_page(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    let page = parse(trimmed).filter(|parsed| parsed.protocol == Protocol::Https).zip(place(trimmed));
    let Some((parsed, place)) = page else { return trimmed.to_owned() };
    let its = format!("{}/{}", place.owner, place.name);
    let path = parsed.path.trim_matches('/');
    let path = percent_decoded(path).unwrap_or_else(|| path.to_owned());
    if path == its || path.strip_suffix(".git") == Some(its.as_str()) {
        return trimmed.to_owned();
    }
    // With its login and its port, which the page of one is not on.
    let before = trimmed.find("://").and_then(|at| Some(&trimmed[..at + 3 + trimmed[at + 3..].find('/')?])).unwrap_or(trimmed);
    let before = before.strip_prefix("https://www.").map_or_else(|| before.to_owned(), |rest| format!("https://{rest}"));
    format!("{before}/{}", its.replace(' ', "%20"))
}

/// A repository by the server that has it, whichever way its address is
/// written, and what of it the address of one of its pages leads to.
/// `docs/cases/addresses.txt` has the rules, and the iPhone and Android read
/// the same.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Place {
    /// In small letters, without a login and without a port.
    pub server: String,
    /// With a slash in it where the server has groups in groups.
    pub owner: String,
    pub name: String,
    /// All that stands behind `/tree/`: a branch, or one and a folder in it.
    pub branch: Option<String>,
    /// The number of a pull request.
    pub pull: Option<u64>,
}

impl Place {
    /// `server/owner/name`, as the list tells a project's.
    pub fn origin(&self) -> String {
        format!("{}/{}/{}", self.server, self.owner, self.name)
    }
}

/// Whether two of [`Place::origin`] are one repository: capital and small
/// letters are alike.
pub(crate) fn same(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

/// These have an owner and a name, and never a group in a group.
fn flat(server: &str) -> bool {
    matches!(server, "github.com" | "bitbucket.org" | "codeberg.org")
}

/// The repository that the address `url` of Git's or of a page names: none
/// where it has no owner or no name, as a folder on a disk.
pub(crate) fn place(url: &str) -> Option<Place> {
    if url.chars().any(char::is_control) || url.len() > 2048 {
        return None;
    }
    let parsed = parse(url)?;
    let server = parsed.host.to_ascii_lowercase();
    let server = match server.strip_prefix("www.").unwrap_or(&server) {
        // What a server is called where port 22 is closed, or for SSH alone.
        "ssh.github.com" => "github.com",
        "altssh.gitlab.com" => "gitlab.com",
        "ssh.bitbucket.org" | "altssh.bitbucket.org" => "bitbucket.org",
        server => server,
    };
    let path = parsed.path.split(['?', '#']).next()?;
    // GitLab puts the page's own words after `/-/`.
    let (path, page) = path.split_once("/-/").map_or((path, None), |(path, page)| (path, Some(page)));
    let whole = |path: &str| -> Vec<String> { path.split('/').filter(|part| !part.is_empty()).map(|part| percent_decoded(part).unwrap_or_else(|| part.to_owned())).collect() };
    let mut parts = whole(path);
    let mut page = page.map(whole);
    let words = parts.len() > 3 && matches!(parts[2].as_str(), "tree" | "blob" | "pull" | "pull-requests");
    if page.is_none() && parts.len() > 2 && (flat(server) || words) {
        page = Some(parts.split_off(2));
    }
    let name = parts.pop()?;
    let name = name.strip_suffix(".git").unwrap_or(&name).to_owned();
    if name.is_empty() || parts.is_empty() || parts.iter().chain([&name]).any(|part| matches!(part.as_str(), "." | "..") || part.chars().any(char::is_control)) {
        return None;
    }
    let mut place = Place { server: server.to_owned(), owner: parts.join("/"), name, branch: None, pull: None };
    match page.unwrap_or_default().as_slice() {
        [tree, branch @ ..] if tree == "tree" && !branch.is_empty() => place.branch = Some(branch.join("/")),
        [word, number, ..] if matches!(word.as_str(), "pull" | "pull-requests" | "merge_requests") => place.pull = number.parse().ok(),
        _ => {}
    }
    Some(place)
}

/// The repository that a text a person pasted names, where it is an address
/// and no name: `://` or `git@` makes it one, and so does the name of a server
/// with two parts after it.
pub(crate) fn pasted(text: &str) -> Option<Place> {
    let text = text.trim();
    if text.contains("://") || text.contains("git@") {
        return place(text);
    }
    let (server, rest) = text.split_once('/')?;
    let named = server.contains('.') && !server.starts_with('.') && server.bytes().all(|b| b.is_ascii_alphanumeric() || b".-:".contains(&b));
    (named && rest.split('/').filter(|part| !part.is_empty()).count() > 1).then(|| place(&format!("https://{text}")))?
}

/// The same where a repository is looked for: `owner/name` alone is GitHub's.
pub(crate) fn sought(text: &str) -> Option<Place> {
    let short = || shorthand(text.trim()).map(|(owner, name)| Place { server: SHORTHAND_HOST.into(), owner: owner.into(), name: name.into(), ..Place::default() });
    pasted(text).or_else(short)
}

/// Takes out of `url` what may be a login: a password or token of HTTPS,
/// and a query, which no clone URL needs.
pub(crate) fn without_credentials(url: &str) -> String {
    let trimmed = url.trim_start();
    let Some(at) = trimmed.find("://") else { return trimmed.to_owned() };
    let (scheme, rest) = (&trimmed[..at + 3], &trimmed[at + 3..]);
    let (authority, path) = rest.split_once('/').map_or((rest, ""), |(a, p)| (a, p));
    let (login, host) = match authority.rfind('@') {
        Some(at) => (Some(&authority[..at]), &authority[at + 1..]),
        None => (None, authority),
    };
    let ssh = ["ssh://", "git+ssh://", "ssh+git://"].iter().any(|s| scheme.eq_ignore_ascii_case(s));
    let path = if ssh { path.to_owned() } else { path.split('?').next().unwrap_or("").to_owned() };
    let user = if ssh { login.and_then(|login| login.split(':').next()).filter(|user| !user.is_empty()).map(|user| format!("{user}@")).unwrap_or_default() } else { String::new() };
    if path.is_empty() && !rest.contains('/') {
        return format!("{scheme}{user}{host}");
    }
    format!("{scheme}{user}{host}/{path}")
}

/// The same for every URL in a line Git printed.
pub(crate) fn without_credentials_in(line: &str) -> String {
    line.split(' ')
        .map(|word| {
            let quote = word.starts_with(['\'', '"']);
            let inner = word.trim_matches(['\'', '"']);
            if inner.contains("://") {
                let clean = without_credentials(inner);
                if quote { word.replace(inner, &clean) } else { clean }
            } else {
                word.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Reads what a person pasted or typed. `prefer` is the protocol `owner/name`
/// is cloned over: `gh`'s own choice where it says one.
pub(crate) fn read(input: &str, prefer: Protocol) -> Result<Address, String> {
    let text = input.trim();
    if text.is_empty() {
        return Err("Paste a repository’s address, or type owner/name.".into());
    }
    if text.chars().any(char::is_control) || text.len() > 2048 {
        return Err("An address is one line.".into());
    }
    // A folder on this computer, or a bare repository there.
    let local = text.strip_prefix("file://").unwrap_or(text);
    if local.starts_with('/') {
        let path = local.trim_end_matches('/');
        let name = path.rsplit('/').next().unwrap_or(path);
        let name = name.strip_suffix(".git").unwrap_or(name).to_owned();
        if name.is_empty() || matches!(name.as_str(), "." | "..") {
            return Err("Name a repository, not a whole disk.".into());
        }
        return Ok(Address { url: text.to_owned(), shown: text.to_owned(), protocol: None, host: String::new(), path: name.clone(), name, local: true });
    }
    let owner_only = text.trim_end_matches('/');
    if !text.contains(':') && text.ends_with('/') && shorthand(&format!("{owner_only}/x")).is_some() && !owner_only.contains('/') {
        return Err("Type the whole name: owner/name.".into());
    }
    let url = if !text.contains(':') && let Some((owner, name)) = shorthand(text) {
        match prefer {
            Protocol::Ssh => format!("git@{SHORTHAND_HOST}:{owner}/{name}.git"),
            Protocol::Https => format!("https://{SHORTHAND_HOST}/{owner}/{name}.git"),
        }
    } else if !text.contains("://") && !text.contains("git@") && pasted(text).is_some() {
        // As a browser's address field shows one.
        from_page(&format!("https://{text}"))
    } else {
        from_page(text)
    };
    let parsed = parse(&url).ok_or("That is no repository address Git can clone: paste its HTTPS or SSH address, or type owner/name.")?;
    let path = parsed.path.split(['?', '#']).next().unwrap_or("").trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let path = percent_decoded(path).unwrap_or_else(|| path.to_owned());
    let segments: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    let name = segments.last().copied().unwrap_or_default().to_owned();
    if name.is_empty() || segments.iter().any(|part| matches!(*part, "." | "..")) {
        return Err("That address names no repository: it needs the repository’s name at its end.".into());
    }
    Ok(Address {
        shown: without_credentials(&url),
        protocol: Some(parsed.protocol),
        host: parsed.host.trim_matches(['[', ']']).to_ascii_lowercase(),
        path: segments.join("/"),
        name,
        url,
        local: false,
    })
}

/// `text` of an address with its `%2F` as what they stand for.
pub(crate) fn percent_decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let hex = text.get(at + 1..at + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The folder an address is cloned into below `base`: its name, or with
/// `by_owner` `host/owner/name`, as ghq lays them out. None where a part
/// could leave `base`.
pub(crate) fn folder_below(address: &Address, by_owner: bool) -> Option<String> {
    let unsafe_part = |part: &str| part.is_empty() || matches!(part, "." | "..") || part.chars().any(|c| c.is_control() || c == '\\') || part.ends_with(['.', ' ']);
    if by_owner && !address.local && !address.host.is_empty() {
        let mut parts = vec![address.host.as_str()];
        parts.extend(address.path.split('/'));
        if parts.len() >= 2 && !parts.iter().any(|part| unsafe_part(part)) {
            return Some(parts.join("/"));
        }
    }
    (!unsafe_part(&address.name)).then(|| address.name.clone())
}

/// The same repository over `protocol`, where it can be said safely: none
/// for a custom port, for a login in the URL, or a host whose two
/// addresses differ in ways not known here.
pub(crate) fn over(url: &str, protocol: Protocol) -> Option<String> {
    let parsed = parse(url)?;
    if parsed.protocol == protocol {
        return Some(url.trim().to_owned());
    }
    if parsed.port || parsed.login || parsed.scp && parsed.path.starts_with('/') {
        return None;
    }
    if parsed.protocol == Protocol::Https && url.contains(['?', '#']) {
        return None;
    }
    let host = parsed.host.to_ascii_lowercase();
    // Azure DevOps puts its parts in other places for each.
    if parsed.protocol == Protocol::Ssh && host == "ssh.dev.azure.com" {
        let parts: Vec<&str> = parsed.path.strip_prefix("v3/")?.split('/').collect();
        return (parts.len() == 3).then(|| format!("https://dev.azure.com/{}/{}/_git/{}", parts[0], parts[1], parts[2]));
    }
    if parsed.protocol == Protocol::Https && host == "dev.azure.com" {
        let parts: Vec<&str> = parsed.path.split('/').collect();
        return (parts.len() == 4 && parts[2] == "_git").then(|| format!("git@ssh.dev.azure.com:v3/{}/{}/{}", parts[0], parts[1], parts[3]));
    }
    if host.ends_with("visualstudio.com") {
        return None;
    }
    // Bitbucket serves SSH from one host and HTTPS from another.
    let bitbucket = matches!(host.as_str(), "bitbucket.org" | "ssh.bitbucket.org" | "altssh.bitbucket.org");
    let host = match (bitbucket, protocol) {
        (true, Protocol::Ssh) => "ssh.bitbucket.org".to_owned(),
        (true, Protocol::Https) => "bitbucket.org".to_owned(),
        _ => parsed.host.to_owned(),
    };
    Some(match protocol {
        Protocol::Ssh => format!("git@{host}:{}", percent_decoded(parsed.path)?),
        Protocol::Https => format!("https://{host}/{}", parsed.path.replace(' ', "%20")),
    })
}

/// Whether Git's words say the server refused who it was: over SSH a key
/// not taken or a host not trusted yet, over HTTPS a login not taken.
pub(crate) fn refused(said: &str, protocol: Protocol) -> bool {
    let said = said.to_ascii_lowercase();
    let login = ["authentication failed", "could not read username", "could not read password", "permission denied (", "permission denied, please try again"]
        .iter()
        .any(|words| said.contains(words));
    login || protocol == Protocol::Ssh && said.contains("host key verification failed")
}

/// Why a server did not hand a repository out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum No {
    /// It wants to know who asks, or does not let them in.
    Refused,
    /// It has none of that name, or none that it shows to whoever asks.
    Missing,
    /// It was not reached, or it stopped to answer.
    Silent,
    /// Anything else, as Git says it.
    Other,
}

/// The reason by Git's own words.
pub(crate) fn why_not(said: &str, protocol: Protocol) -> No {
    if refused(said, protocol) {
        return No::Refused;
    }
    let said = said.to_ascii_lowercase();
    let any = |words: &[&str]| words.iter().any(|words| said.contains(words));
    if any(&["repository not found", "' not found", "does not appear to be a git repository", "could not be found", "does not exist"]) {
        No::Missing
    } else if any(&["returned error: 401", "returned error: 403", "access denied"]) {
        No::Refused
    } else if any(&[
        "could not resolve", "timed out", "timeout", "connection refused", "unreachable", "no route to host", "couldn't connect", "could not connect", "failed to connect", "connection reset", "connection closed", "early eof", "hung up",
        "rpc failed", "network is down", "returned error: 5",
    ]) {
        No::Silent
    } else {
        No::Other
    }
}

/// The address to try when the first one was refused: SSH refused goes
/// over HTTPS, and HTTPS over SSH. None where the person chose the protocol,
/// or the URL holds a login.
pub(crate) fn fallback(address: &Address, chosen: bool) -> Option<(String, Protocol)> {
    if chosen || address.local {
        return None;
    }
    let other = match address.protocol? {
        Protocol::Ssh => Protocol::Https,
        Protocol::Https if address.url.starts_with("https://") => Protocol::Ssh,
        Protocol::Https => return None,
    };
    over(&address.url, other).filter(|url| *url != address.url).map(|url| (url, other))
}

/// What a line of a clone's progress says: its stage, how far in percent,
/// and the rest, as `12.3 MiB | 2.1 MiB/s`. Each redraw after a carriage
/// return is a line of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Progress {
    pub stage: &'static str,
    pub percent: Option<u8>,
    pub detail: String,
}

/// How far a clone is as a whole, in percent, by the stage Git says and how far
/// that is: what is brought from the server has most of it, as it takes most of
/// the time.
pub(crate) fn whole(stage: &str, percent: Option<u8>) -> i32 {
    let (from, share) = match stage {
        "counting" => (0, 5),
        "receiving" => (5, 80),
        "resolving" => (85, 10),
        "checkout" => (95, 4),
        _ => (0, 0),
    };
    from + share * i32::from(percent.unwrap_or(0).min(100)) / 100
}

pub(crate) fn progress(line: &str) -> Option<Progress> {
    const STAGES: [(&str, &str); 8] = [
        ("remote: Enumerating objects", "counting"),
        ("remote: Counting objects", "counting"),
        ("remote: Compressing objects", "counting"),
        ("Receiving objects", "receiving"),
        ("Resolving deltas", "resolving"),
        ("Updating files", "checkout"),
        ("Checking out files", "checkout"),
        ("Filtering content", "checkout"),
    ];
    let line = line.trim();
    let stage = STAGES.iter().find(|(start, _)| line.starts_with(start))?.1;
    let plain = Progress { stage, percent: None, detail: String::new() };
    // `: NN% (a/b)` and what follows, after whose line it is.
    let said = line.strip_prefix("remote: ").unwrap_or(line);
    let Some(colon) = said.find(": ") else { return Some(plain) };
    let rest = said[colon + 2..].trim_start();
    let Some((number, after)) = rest.split_once('%') else { return Some(plain) };
    let Ok(percent) = number.trim().parse::<u32>() else { return Some(plain) };
    let after = after.trim_start();
    let Some(after) = after.strip_prefix('(').and_then(|a| a.split_once(')')).map(|(_, rest)| rest) else { return Some(plain) };
    let mut tail = after.trim_end();
    if let Some(done) = tail.strip_suffix(", done.") {
        tail = done.trim_end();
    }
    if !tail.is_empty() && !tail.starts_with(',') {
        return Some(plain);
    }
    let detail = tail.trim_start_matches(',').trim();
    let detail = if detail == "done." { "" } else { detail };
    Some(Progress { stage, percent: Some(percent.min(100) as u8), detail: detail.chars().filter(|c| !c.is_control()).take(200).collect() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_read_as_pasted_from_a_url_a_page_or_owner_and_name() {
        let read = |text: &str| read(text, Protocol::Https).map(|a| (a.url, a.host, a.path, a.name));
        assert_eq!(read("ada/orbit"), Ok(("https://github.com/ada/orbit.git".into(), "github.com".into(), "ada/orbit".into(), "orbit".into())));
        assert_eq!(super::read("ada/orbit.git", Protocol::Ssh).map(|a| a.url), Ok("git@github.com:ada/orbit.git".into()));
        assert_eq!(read("https://github.com/ada/orbit/tree/main/src").map(|a| a.0), Ok("https://github.com/ada/orbit".into()));
        assert_eq!(read("https://gitlab.com/group/sub/app/-/tree/main").map(|a| (a.0, a.2)), Ok(("https://gitlab.com/group/sub/app".into(), "group/sub/app".into())));
        // Of any server's page, and as a browser shows an address.
        assert_eq!(read("https://git.example.com:8443/acme/orbit/pull/12/files").map(|a| a.0), Ok("https://git.example.com:8443/acme/orbit".into()));
        assert_eq!(read("https://www.github.com/ada/orbit?tab=readme#a").map(|a| a.0), Ok("https://github.com/ada/orbit".into()));
        assert_eq!(read("github.com/ada/orbit/pull/7").map(|a| (a.0, a.2)), Ok(("https://github.com/ada/orbit".into(), "ada/orbit".into())));
        assert_eq!(read("https://git.example.com/a/b/c/orbit.git").map(|a| a.0), Ok("https://git.example.com/a/b/c/orbit.git".into()));
        assert_eq!(read("git@github.com:ada/orbit.git").map(|a| (a.1, a.2)), Ok(("github.com".into(), "ada/orbit".into())));
        assert_eq!(read("ssh://git@host.example:2222/team/app.git").map(|a| a.3), Ok("app".into()));
        assert!(read("ada/").unwrap_err().contains("owner/name"));
        assert!(read("").is_err());
        assert!(read("https://github.com/").is_err());
        assert!(read("not an address").is_err());
        let local = super::read("/private/tmp/lab/orbit.git", Protocol::Https).unwrap();
        assert!(local.local);
        assert_eq!(local.name, "orbit");
    }

    /// Every row of the cases the iPhone and Android read too.
    #[test]
    fn an_address_names_the_repository_the_shared_cases_say() {
        let file = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/cases/addresses.txt"));
        let mut seen = std::collections::BTreeMap::new();
        for line in file.lines().filter(|line| !line.is_empty() && !line.starts_with('#')) {
            let words: Vec<&str> = line.split('\t').collect();
            *seen.entry(words[0]).or_insert(0) += 1;
            let some = |word: &str| (word != "-").then(|| word.to_owned());
            match words.as_slice() {
                [kind @ ("address" | "short"), text, server, owner, name, branch, pull] => {
                    let place = Place { server: (*server).into(), owner: (*owner).into(), name: (*name).into(), branch: some(branch), pull: some(pull).map(|n| n.parse().unwrap()) };
                    assert_eq!(sought(text).as_ref(), Some(&place), "{text}");
                    assert_eq!(pasted(text).is_some(), *kind == "address", "{text}");
                }
                ["not", text] => assert_eq!((pasted(text), sought(text)), (None, None), "{text}"),
                [kind @ ("same" | "other"), one, two] => {
                    let of = |text: &str| pasted(text).unwrap().origin();
                    assert_eq!(same(&of(one), &of(two)), *kind == "same", "{one} {two}");
                }
                _ => panic!("{line}"),
            }
        }
        assert!(seen["address"] > 15 && seen["short"] > 1 && seen["not"] > 8 && seen["same"] > 1 && seen["other"] > 2, "{seen:?}");
    }

    #[test]
    fn a_remote_of_any_shape_is_told_by_its_server_owner_and_name_and_a_folder_is_none() {
        let origin = |url: &str| place(url).map(|place| place.origin());
        assert_eq!(origin("dev@git.example.com:team/app.git").as_deref(), Some("git.example.com/team/app"));
        assert_eq!(origin("git@ssh.bitbucket.org:team/app.git").as_deref(), Some("bitbucket.org/team/app"));
        assert_eq!(origin("https://git.example.com/acme/orbit/pull/12"), Some("git.example.com/acme/orbit".into()));
        assert_eq!(place("https://git.example.com/acme/orbit/pull/12").and_then(|place| place.pull), Some(12));
        assert_eq!(origin("https://git.example.com/a/b/c/orbit.git").as_deref(), Some("git.example.com/a/b/c/orbit"));
        for none in ["/srv/git/orbit.git", "file:///srv/git/orbit.git", "../orbit", "git@host.example:orbit.git", "https://github.com/a/..", ""] {
            assert_eq!(origin(none), None, "{none}");
        }
    }

    #[test]
    fn a_login_in_an_address_is_never_shown_nor_tried_over_another_protocol() {
        assert_eq!(without_credentials("https://me:ghp_secret@github.com/a/b.git?x=1"), "https://github.com/a/b.git");
        assert_eq!(without_credentials("ssh://git:pw@host/a/b.git"), "ssh://git@host/a/b.git");
        assert_eq!(without_credentials_in("fatal: unable to access 'https://tok@github.com/a/b.git/': 403"), "fatal: unable to access 'https://github.com/a/b.git/': 403");
        let address = read("https://me:tok@github.com/a/b.git", Protocol::Https).unwrap();
        assert!(!address.shown.contains("tok"));
        assert_eq!(fallback(&address, false), None);
    }

    #[test]
    fn a_refused_ssh_clone_goes_over_https_and_githubs_https_over_ssh_unless_chosen() {
        let ssh = read("git@github.com:ada/orbit.git", Protocol::Https).unwrap();
        assert_eq!(fallback(&ssh, false), Some(("https://github.com/ada/orbit.git".into(), Protocol::Https)));
        assert_eq!(fallback(&ssh, true), None);
        let https = read("https://github.com/ada/orbit.git", Protocol::Https).unwrap();
        assert_eq!(fallback(&https, false), Some(("git@github.com:ada/orbit.git".into(), Protocol::Ssh)));
        // Any server's, but for one whose other address is not known.
        let other = |url: &str| fallback(&read(url, Protocol::Https).unwrap(), false).map(|(url, _)| url);
        assert_eq!(other("https://git.example.com/a/b.git").as_deref(), Some("git@git.example.com:a/b.git"));
        assert_eq!((other("https://git.example.com:8443/a/b.git"), other("http://git.example.com/a/b.git")), (None, None));
        assert_eq!(over("git@bitbucket.org:t/r.git", Protocol::Https).as_deref(), Some("https://bitbucket.org/t/r.git"));
        assert_eq!(over("ssh://git@host:2222/t/r.git", Protocol::Https), None);
        assert_eq!(over("git@ssh.dev.azure.com:v3/o/p/r", Protocol::Https).as_deref(), Some("https://dev.azure.com/o/p/_git/r"));
        assert!(refused("git@github.com: Permission denied (publickey).\nfatal: Could not read from remote repository.", Protocol::Ssh));
        assert!(refused("Host key verification failed.", Protocol::Ssh));
        assert!(!refused("fatal: repository 'x' not found", Protocol::Https));
    }

    #[test]
    fn why_a_server_hands_nothing_out_is_told_by_git_s_words_and_a_silent_one_refuses_nothing() {
        for (said, protocol, no) in [
            ("git@github.com: Permission denied (publickey). fatal: Could not read from remote repository.", Protocol::Ssh, No::Refused),
            ("fatal: could not read Username for 'https://github.com': terminal prompts disabled", Protocol::Https, No::Refused),
            ("fatal: unable to access 'https://git.example.com/a/b/': The requested URL returned error: 403", Protocol::Https, No::Refused),
            ("ERROR: Repository not found. fatal: Could not read from remote repository. Please make sure you have the correct access rights and the repository exists.", Protocol::Ssh, No::Missing),
            ("fatal: repository 'https://git.example.com/a/b/' not found", Protocol::Https, No::Missing),
            ("fatal: '/srv/none.git' does not appear to be a git repository", Protocol::Ssh, No::Missing),
            ("remote: The project you were looking for could not be found or you don't have permission to view it.", Protocol::Https, No::Missing),
            ("fatal: unable to access 'https://git.example.com/a/b/': Could not resolve host: git.example.com", Protocol::Https, No::Silent),
            ("ssh: connect to host git.example.com port 22: Operation timed out", Protocol::Ssh, No::Silent),
            ("fatal: unable to access 'https://git.example.com/a/b/': The requested URL returned error: 502", Protocol::Https, No::Silent),
            ("fatal: protocol 'ext' is not supported", Protocol::Https, No::Other),
        ] {
            assert_eq!(why_not(said, protocol), no, "{said}");
        }
    }

    #[test]
    fn a_clone_goes_under_its_name_or_its_host_and_owner_and_never_out_of_its_folder() {
        let address = read("git@github.com:ada/orbit.git", Protocol::Https).unwrap();
        assert_eq!(folder_below(&address, false).as_deref(), Some("orbit"));
        assert_eq!(folder_below(&address, true).as_deref(), Some("github.com/ada/orbit"));
        let mut odd = address.clone();
        odd.path = "../../etc".into();
        odd.name = "..".into();
        assert_eq!(folder_below(&odd, true), None);
        assert_eq!(folder_below(&odd, false), None);
    }

    #[test]
    fn a_line_of_progress_tells_its_stage_percent_and_speed() {
        assert_eq!(progress("Receiving objects:  45% (450/1000), 12.30 MiB | 2.10 MiB/s"), Some(Progress { stage: "receiving", percent: Some(45), detail: "12.30 MiB | 2.10 MiB/s".into() }));
        assert_eq!(progress("Resolving deltas: 100% (20/20), done."), Some(Progress { stage: "resolving", percent: Some(100), detail: String::new() }));
        assert_eq!(progress("remote: Enumerating objects: 12, done.").map(|p| p.stage), Some("counting"));
        assert_eq!(progress("Cloning into 'orbit'..."), None);
        assert_eq!(progress("Receiving objects:  9% (9/100) and more").map(|p| p.percent), Some(None));
    }

    /// One number that only grows, whichever stages a server and a Git tell,
    /// and none that says all while something is still to be done.
    #[test]
    fn a_clone_is_told_as_one_number_from_its_stages() {
        let lines = [
            "remote: Enumerating objects: 5",
            "remote: Counting objects:  50% (5/10)",
            "remote: Compressing objects: 100% (10/10)",
            "Receiving objects:   0% (0/10)",
            "Receiving objects:  50% (5/10), 1.00 MiB | 1.00 MiB/s",
            "Receiving objects: 100% (10/10), done.",
            "Resolving deltas:  50% (1/2)",
            "Resolving deltas: 100% (2/2)",
            "Updating files: 100% (4/4)",
        ];
        let told: Vec<i32> = lines.iter().map(|line| progress(line).map(|now| whole(now.stage, now.percent)).unwrap()).collect();
        assert_eq!(told, [0, 2, 5, 5, 45, 85, 90, 95, 99]);
        assert_eq!((whole("", Some(70)), whole("receiving", Some(200))), (0, 85));
    }
}

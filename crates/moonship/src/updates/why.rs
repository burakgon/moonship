//! Why an update or install did not go through, in one line a person can
//! act on, told from what its program printed: npm, Homebrew, curl and the
//! agents' own updaters each say it their own way, among much else.

use super::BY_HAND;

/// The reason in what was `printed`, where it is one Moonship knows: a
/// sentence that ends with what to do, without its point.
pub fn of(printed: &str) -> Option<String> {
    let lower = printed.to_lowercase();
    let any = |words: &[&str]| words.iter().any(|word| lower.contains(word));
    // The most telling first: a full disk also fails to write, and a
    // folder of another user's also fails to rename.
    if any(&["enospc", "no space left on device", "disk quota exceeded", "not enough space"]) {
        return Some("The disk is full. Make room, then try again".into());
    }
    if any(&["another active homebrew", "has already locked", "another `brew", "process has already locked"]) {
        return Some("Homebrew is busy with something else. Try again once it is done".into());
    }
    if any(&["enotfound", "eai_again", "etimedout", "econnrefused", "econnreset", "enetunreach", "err_socket_timeout", "network request failed", "could not resolve host", "failed to connect", "connection refused", "connection timed out", "network is unreachable", "temporary failure in name resolution", "error sending request", "dns error", "curl: (6)", "curl: (7)", "curl: (28)", "curl: (35)", "unable to connect", "network error", "no internet"]) {
        return Some("The network could not be reached. Check the connection, then try again".into());
    }
    if any(&["eacces", "eperm", "permission denied", "operation not permitted", "is not writable", "are not writable"]) {
        return Some(match folder(printed) {
            Some(folder) => format!("{folder} belongs to another user. {BY_HAND}"),
            None => format!("Its folder belongs to another user. {BY_HAND}"),
        });
    }
    if any(&["e404", "404 not found", "etarget", "no matching version", "http 404", "error: 404"]) {
        return Some("The new version is not there to download yet. Try again later".into());
    }
    if any(&["eintegrity", "checksum mismatch", "checksum does not match", "checksum verification failed", "sha256 mismatch", "signature mismatch"]) {
        return Some("The download came damaged. Try again".into());
    }
    if any(&["e403", "403 forbidden", "rate limit", "too many requests", "error: 429", "http 429"]) {
        return Some("The server refused the download for now. Try again later".into());
    }
    if any(&["502 bad gateway", "503 service unavailable", "504 gateway", "internal server error", "error: 500", "error: 502", "error: 503"]) {
        return Some("The server that has it does not answer now. Try again later".into());
    }
    // npm warns of this where it installs all the same: last.
    if any(&["ebadengine", "unsupported engine", "requires node", "requires a node version"]) {
        return Some("It needs a newer Node.js. Update Node.js, then try again".into());
    }
    None
}

/// What the program said last, where Moonship knows no reason in it: its
/// last line that says anything, without what npm puts before each.
pub fn last_line(printed: &str) -> Option<String> {
    let said = printed.lines().rev().map(|line| {
        let line = line.trim().trim_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '.' | ')' | '"' | '\'' | '/' | '~'));
        ["npm error", "npm err!", "error:", "error"].iter().find_map(|word| line.get(..word.len()).filter(|start| start.eq_ignore_ascii_case(word)).map(|_| line[word.len()..].trim())).unwrap_or(line).to_owned()
    });
    let mut rest = said.filter(|line| line.chars().filter(|c| c.is_alphabetic()).count() > 3 && !line.starts_with("A complete log of this run"));
    let line = rest.next()?;
    let mut chars = line.trim_end_matches('.').chars();
    let line: String = chars.next().into_iter().flat_map(char::to_uppercase).chain(chars).collect();
    Some(if line.chars().count() > 160 { line.chars().take(159).chain(std::iter::once('…')).collect() } else { line })
}

/// The folder npm could not write to, as its error names it: `npm error
/// path /usr/lib/node_modules/@openai/codex`, up to its `lib`.
fn folder(printed: &str) -> Option<String> {
    let path = printed.lines().find_map(|line| {
        let line = line.trim();
        let line = ["npm error ", "npm ERR! "].iter().find_map(|word| line.strip_prefix(word)).unwrap_or(line);
        line.strip_prefix("path ").map(str::trim).filter(|path| path.starts_with('/'))
    })?;
    let at = path.find("/node_modules/").or_else(|| path.ends_with("/node_modules").then(|| path.len() - "/node_modules".len()))?;
    Some(format!("{}/node_modules", &path[..at]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_npm_brew_and_curl_print_becomes_one_line_that_says_what_to_do() {
        for (printed, why) in [
            ("npm error code EACCES\nnpm error syscall mkdir\nnpm error path /usr/lib/node_modules/@openai\nnpm error errno -13\nnpm error Error: EACCES: permission denied, mkdir '/usr/lib/node_modules/@openai'", "/usr/lib/node_modules belongs to another user. Run the command yourself with sudo"),
            ("mv: cannot move 'a' to '/usr/local/bin/codex': Permission denied", "Its folder belongs to another user. Run the command yourself with sudo"),
            ("npm error code ENOTFOUND\nnpm error network request to https://registry.npmjs.org/ failed", "The network could not be reached. Check the connection, then try again"),
            ("curl: (6) Could not resolve host: chatgpt.com", "The network could not be reached. Check the connection, then try again"),
            ("Error: A `brew upgrade codex` process has already locked /opt/homebrew/Cellar/codex.\nPlease wait for it to finish or terminate it to continue.", "Homebrew is busy with something else. Try again once it is done"),
            ("npm error code ENOSPC\nnpm error syscall write\nnpm error nospc ENOSPC: no space left on device, write", "The disk is full. Make room, then try again"),
            ("npm error code ETARGET\nnpm error notarget No matching version found for @openai/codex@0.181.0.", "The new version is not there to download yet. Try again later"),
            ("npm warn EBADENGINE Unsupported engine { package: 'x' }", "It needs a newer Node.js. Update Node.js, then try again"),
        ] {
            assert_eq!(of(printed).as_deref(), Some(why), "{printed}");
        }
        // A full disk is a full disk, though what it stopped was refused too.
        assert!(of("EACCES: permission denied\nENOSPC: no space left on device").unwrap().starts_with("The disk is full"));
        assert_eq!(of("The download failed."), None);
    }

    #[test]
    fn an_unknown_reason_is_the_last_line_that_says_something() {
        assert_eq!(last_line("Updating…\nnpm error Something odd happened.\nnpm error A complete log of this run can be found in: /x/y.log\n\n").as_deref(), Some("Something odd happened"));
        assert_eq!(last_line("error: the lockfile is newer than this version\n---\n").as_deref(), Some("The lockfile is newer than this version"));
        assert_eq!(last_line("\n--\n 12 \n"), None);
    }
}

//! What a person sees of a server's command and of its address while they
//! write in neither: dots for each key, until its eye is pressed. The same
//! keys are hidden in what the server says.
use super::{looks_like_a_key, refers};
use crate::profiles::{hidden, looks_secret, password_of};

const DOTS: &str = "••••••••";

/// A command as it is shown to a person while they do not write in it: dots
/// for each key in its words. None where there is no key.
pub fn command_with_dots(words: &[String]) -> Option<Vec<String>> {
    command_with(words, DOTS)
}

/// The same of an address.
pub fn address_with_dots(address: &str) -> Option<String> {
    with(address, &keys_at(address), DOTS)
}

/// A command without the keys in its words, for a computer that is not given
/// them: nothing stands in their place. None where there is no key.
pub fn command_without_keys(words: &[String]) -> Option<Vec<String>> {
    command_with(words, "")
}

/// The same of an address.
pub fn address_without_keys(address: &str) -> Option<String> {
    with(address, &keys_at(address), "")
}

/// The keys in a command's words, each after what it is called: the option or
/// the name before it, nothing where it stands alone. One that is left empty
/// is there as well, where its name says that a key belongs there.
pub fn keys_of_command(words: &[String]) -> Vec<(String, &str)> {
    after_options(words).flat_map(|(option, word)| keys_in(option, word).into_iter().map(move |key| (called(option, word, key), key))).filter(|(_, key)| !refers(key)).collect()
}

/// The same of an address.
pub fn keys_of_address(address: &str) -> Vec<(String, &str)> {
    keys_at(address).into_iter().map(|key| (called("", address, key), key)).filter(|(_, key)| !refers(key)).collect()
}

/// What `key`, a part of `word`, is called there: by a name right before it,
/// or by the option before the word.
fn called(option: &str, word: &str, key: &str) -> String {
    let before = word[..key.as_ptr() as usize - word.as_ptr() as usize].trim_end_matches(['"', ' ']);
    let name = match before.strip_suffix(['=', ':']) {
        Some(before) => before.trim_end_matches(['"', ' ']).rsplit(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))).next().unwrap_or_default(),
        None if before.is_empty() => option,
        None => "",
    };
    if names_a_key(name) { name.to_owned() } else { String::new() }
}

fn command_with(words: &[String], instead: &str) -> Option<Vec<String>> {
    let mut any = false;
    let shown = after_options(words).map(|(option, word)| with(word, &keys_in(option, word), instead).inspect(|_| any = true).unwrap_or_else(|| word.to_owned())).collect::<Vec<_>>();
    any.then(|| words.iter().take(1).cloned().chain(shown).collect())
}

/// `text` with `instead` in place of each of `keys`, which are parts of it in
/// their order. What only names a variable is none: that is where the key does
/// not stand.
fn with(text: &str, keys: &[&str], instead: &str) -> Option<String> {
    let mut shown = String::new();
    let mut from = 0;
    for key in keys.iter().filter(|key| !key.is_empty() && !refers(key)) {
        let at = key.as_ptr() as usize - text.as_ptr() as usize;
        shown.push_str(&text[from..at]);
        shown.push_str(instead);
        from = at + key.len();
    }
    (from > 0).then(|| shown + &text[from..])
}

/// The words after a command's program, each with the option before it where
/// that may take it.
pub fn after_options(words: &[String]) -> impl Iterator<Item = (&str, &str)> {
    let mut option = "";
    words.iter().skip(1).map(move |word| (std::mem::replace(&mut option, if word.starts_with('-') && !word.contains('=') { word } else { "" }), word.as_str()))
}

/// The keys in a word of a command: what is called like one, by the option
/// before it or by a name within the word, or begins as one, and those of an
/// address.
pub fn keys_in<'a>(option: &str, word: &'a str) -> Vec<&'a str> {
    let mut keys = Vec::new();
    let (mut name, mut rest) = (option, word);
    loop {
        if let Some((inside, after)) = rest.trim_start().strip_prefix('"').and_then(|rest| rest.split_once('"')) {
            // In a block of settings a value ends with its quotes, and more
            // may come after it.
            keys.extend(keys_in(name, inside));
            let Some(next) = after.split_once(':') else { return keys };
            (name, rest) = next;
        } else if names_a_key(name) {
            keys.push(rest.trim());
            return keys;
        } else if let Some(within) = rest.split_once(['=', ':']).filter(|(name, value)| !name.contains("//") && !value.starts_with("//")) {
            // A name within, as in `--env=API_KEY=…`.
            (name, rest) = within;
        } else {
            if rest.contains("://") {
                keys.extend(keys_at(rest));
            } else if hidden("", rest) {
                keys.push(rest.trim());
            }
            return keys;
        }
    }
}

/// Whether what follows `name` is a key: an option, a variable or a header,
/// in a block of settings as well (`{"Authorization"`).
pub fn names_a_key(name: &str) -> bool {
    let is_of_a_name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
    let name = name.trim_end_matches(['"', ' ']).rsplit(|c| !is_of_a_name(c)).next().unwrap_or_default().trim_start_matches('-').to_ascii_lowercase();
    ["authorization", "proxy-authorization", "cookie"].contains(&name.as_str()) || name.contains("bearer") || looks_secret(&name.replace('-', "_"))
}

/// The keys in an address: the password of who asks, or who asks where that
/// looks like a key, and what of its path and of what it asks with is called
/// or looks like one. None in what is no address.
fn keys_at(address: &str) -> Vec<&str> {
    let Some((_, rest)) = address.split_once("://") else { return Vec::new() };
    let alone = || Some(rest.split(['/', '?', '#']).next()?.rsplit_once('@')?.0).filter(|who| looks_like_a_key(who));
    let who = password_of(address).or_else(alone);
    let after = who.map_or(rest, |who| &rest[who.as_ptr() as usize + who.len() - rest.as_ptr() as usize..]);
    let (place, asks) = after.split_once('?').unwrap_or((after, ""));
    let parts = place.split(['/', '#']).skip(1).filter(|part| looks_like_a_key(part));
    let asked = asks.split(['&', '#']).filter_map(|ask| ask.split_once('=')).filter(|(name, value)| looks_secret(name) || looks_like_a_key(value)).map(|(_, value)| value);
    who.into_iter().chain(parts).chain(asked).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key in a word of a command stood in its field for everyone who saw
    /// the screen.
    #[test]
    fn a_command_and_an_address_are_shown_without_their_keys() {
        let shown = |words: &[&str]| command_with_dots(&words.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>()).map(|words| words.join(" "));
        for (words, dotted) in [(&["npx", "-y", "@upstash/context7-mcp", "--api-key", "made-up"][..], "npx -y @upstash/context7-mcp --api-key ••••••••"), (&["serve", "--token=made-up", "--port", "80"], "serve --token=•••••••• --port 80"), (&["docker", "run", "-e", "API_KEY=made-up", "--env=GH_PAT=made-up", "image"], "docker run -e API_KEY=•••••••• --env=GH_PAT=•••••••• image"), (&["npx", "mcp-remote", "https://a.example/mcp?key=made-up&x=1", "--header", "Authorization: Bearer made-up"], "npx mcp-remote https://a.example/mcp?key=••••••••&x=1 --header Authorization: ••••••••"), (&["serve", "sk-made-up"], "serve ••••••••"), (&["npx", "server-postgres", "postgresql://reader:made/up@db.example.com/orbit"], "npx server-postgres postgresql://reader:••••••••@db.example.com/orbit")] {
            assert_eq!(shown(words).as_deref(), Some(dotted));
        }
        // One that has a `=` or a `:` itself, one within a block of settings
        // with what comes after it, and one that only a bearer is.
        for (option, word, dotted) in [("--api-key", "bWFkZTp1cA==", "••••••••"), ("--password", "made:up", "••••••••"), ("--headers", r#"{"Authorization": "Bearer made-up", "X-Region": "eu", "X-Api-Key":"made:up"}"#, r#"{"Authorization": "••••••••", "X-Region": "eu", "X-Api-Key":"••••••••"}"#), ("--config", r#"{"at":"https://me:made-up@a.example/mcp","all":true,"apiKey":1234}"#, r#"{"at":"https://me:••••••••@a.example/mcp","all":true,"apiKey":••••••••"#), ("--oauth2Bearer", "made-up", "••••••••")] {
            assert_eq!(shown(&["serve", option, word]).as_deref(), Some(&*format!("serve {option} {dotted}")));
        }
        // What only says where a key stands, and what is none.
        for words in [&["npx", "-y", "@playwright/mcp@latest"][..], &["serve", "--api-key", "$SERVICE_KEY", "--token=${TOKEN}"], &["mcp-remote", "https://a.example/mcp", "--header", "Authorization:${HEADER}"], &["docker", "run", "-i", "--rm", "-e", "GITHUB_TOKEN", "ghcr.io/github/github-mcp-server"], &["uvx", "--from", "git+ssh://git@github.com/made/up", "serve", "--url=http://localhost:3000/mcp"], &["serve", "--api-key"], &["docker", "run", "-v", "/run/secrets/data:/data", "image"], &["serve", "--headers", r#"{"Authorization":"Bearer ${TOKEN}","X-Region":"eu"}"#]] {
            assert_eq!(shown(words), None, "{words:?}");
        }
        // However long a word is.
        for long in ["=", "a:", "\"\":"].map(|part| part.repeat(100_000)) {
            assert_eq!(shown(&["serve", &long]), None);
        }
        for (address, dotted) in [("https://a.example/mcp?api_key=made-up&x=1#top", Some("https://a.example/mcp?api_key=••••••••&x=1#top")), ("https://me:made-up@a.example/mcp", Some("https://me:••••••••@a.example/mcp")), ("https://0123456789abcdef0123@a.example/mcp", Some("https://••••••••@a.example/mcp")), ("https://me@a.example/mcp", None), ("https://a.example/v1/0123456789abcdef0123/mcp", Some("https://a.example/v1/••••••••/mcp")), ("https://a.example/@scope/mcp?read_only=true", None), ("http://localhost:3845/mcp", None)] {
            assert_eq!(address_with_dots(address).as_deref(), dotted, "{address}");
        }
    }
}

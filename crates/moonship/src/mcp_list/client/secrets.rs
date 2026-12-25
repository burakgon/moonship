//! What of a server is told to nobody: its keys, as the list has them and as
//! those variables have them that it names.

use crate::mcp_list::{Runs, Server, looks_like_a_key, shown};
use crate::profiles::{hidden, looks_secret};
use std::ops::Range;

const DOTS: &str = "••••••••";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Secrets(Vec<String>);

impl Secrets {
    /// Those of `server`, where `variable` tells a variable.
    pub fn of(server: &Server, variable: &dyn Fn(&str) -> Option<String>) -> Secrets {
        let mut secrets = Secrets::default();
        // A name is the server's own variable before it is one of a shell.
        let own = |name: &str| server.values.iter().find(|(known, _)| known == name).map(|(_, value)| value.clone());
        let variable = &|name: &str| own(name).or_else(|| variable(name));
        for (name, value) in &server.values {
            let text = secrets.whole(value, variable);
            if server.hides(name, value) || hidden(name, &text) {
                secrets.hide(&text);
            }
        }
        match &server.runs {
            Runs::Command(words) => {
                for (option, word) in shown::after_options(words) {
                    let text = secrets.whole(word, variable);
                    shown::keys_in(option, &text).into_iter().for_each(|key| secrets.hide(key));
                }
            }
            Runs::Address(address) => keys_of(address).iter().for_each(|key| secrets.hide(key)),
        }
        secrets
    }

    /// `secret` is one, too.
    pub fn hide(&mut self, secret: &str) {
        // A word after a scheme's is the key itself: `Bearer …`.
        let parts = secret.split_whitespace().filter(|part| part.len() >= 8 && part.len() < secret.len());
        for secret in std::iter::once(secret).chain(parts) {
            if secret.trim().len() >= 4 && !self.0.iter().any(|known| known == secret) {
                self.0.push(secret.to_owned());
            }
        }
        // The longest first, as one may be a part of another.
        self.0.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
    }

    /// `text`, which the server or a program said, with dots for each of them
    /// in it.
    pub fn hidden(&self, text: &str) -> String {
        self.0.iter().fold(text.to_owned(), |text, secret| text.replace(secret, DOTS))
    }

    /// The same with dots for whatever else there looks like a key, too: a
    /// server may have one that nobody here ever saw.
    pub fn dotted(&self, text: &str) -> String {
        let is_of_a_word = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
        without_passwords(&self.hidden(text))
            .split_inclusive(|c| !is_of_a_word(c))
            .flat_map(|piece| {
                let word = piece.trim_end_matches(|c| !is_of_a_word(c));
                [if is_a_key(word) { DOTS } else { word }, &piece[word.len()..]]
            })
            .collect()
    }

    /// `text` with what its variables say in their place, and with what
    /// these name in turn.
    fn whole(&mut self, text: &str, variable: &dyn Fn(&str) -> Option<String>) -> String {
        (0..3).fold(text.to_owned(), |text, _| self.filled(&text, variable))
    }

    /// `text` with what its variables say in their place. The value of one
    /// that is called like a key is one.
    fn filled(&mut self, text: &str, variable: &dyn Fn(&str) -> Option<String>) -> String {
        let mut whole = String::with_capacity(text.len());
        let mut rest = text;
        while let Some((before, after)) = rest.split_once('$') {
            whole.push_str(before);
            let is_of_a_name = |c: char| c.is_ascii_alphanumeric() || c == '_';
            let (name, next) = match after.strip_prefix('{').and_then(|inside| inside.split_once('}')) {
                Some((inside, next)) => (inside.split_once(":-").map_or(inside, |(name, _)| name), next),
                None => after.split_at(after.find(|c| !is_of_a_name(c)).unwrap_or(after.len())),
            };
            match variable(name).filter(|_| !name.is_empty() && name.chars().all(is_of_a_name)) {
                Some(value) => {
                    if looks_secret(name) {
                        self.hide(&value);
                    }
                    whole.push_str(&value);
                    rest = next;
                }
                None => {
                    whole.push('$');
                    rest = after;
                }
            }
        }
        whole + rest
    }
}

/// Whether `word` of a text looks like a key: it begins as those of a service
/// do, or has a long row of letters and digits.
fn is_a_key(word: &str) -> bool {
    let row = |row: &str| row.len() >= 20 && row.bytes().filter(u8::is_ascii_digit).count() >= 3 && row.bytes().any(|c| c.is_ascii_alphabetic());
    word.len() >= 16 && hidden("", word) || word.split(['-', '_']).any(row)
}

/// `text` with dots for the password in every address there. A program writes
/// the one it was given in a form of its own, with a port for example.
fn without_passwords(text: &str) -> String {
    text.split_inclusive(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '<' | '>')).fold(String::with_capacity(text.len()), |mut whole, address| {
        let password = password_in(address);
        whole.push_str(&address[..password.start]);
        whole.push_str(if password.is_empty() { "" } else { DOTS });
        whole + &address[password.end..]
    })
}

/// Where the password of `address` stands, before its last @; nowhere where
/// it has none. One look over it is enough, however long it is.
fn password_in(address: &str) -> Range<usize> {
    let end = address.rfind('@').unwrap_or_default();
    let mut from = 0;
    while let Some(at) = address[from..end].find("://") {
        from += at + 3;
        let Some((name, word)) = address[from..end].split_once(':') else { break };
        // Where the @ belongs to a path, a port stands there, or the path
        // itself.
        let port = word.split(['/', '?', '#']).next().unwrap_or(word);
        if !(word.is_empty() || name.contains('/') || port.len() < word.len() && port.bytes().all(|c| c.is_ascii_digit())) {
            return end - word.len()..end;
        }
    }
    0..0
}

/// The parts of an address that may be a key.
fn keys_of(address: &str) -> Vec<String> {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let (place, asks) = rest.split_once('?').unwrap_or((rest, ""));
    let (at, path) = place.split_once('/').unwrap_or((place, ""));
    let user = at.rsplit_once('@').map(|(user, _)| user.split(':').map(str::to_owned).collect::<Vec<_>>()).unwrap_or_default();
    let asked = asks.split('&').filter_map(|ask| ask.split_once('=')).map(|(_, value)| value.to_owned());
    let parts = path.split('/').filter(|part| looks_like_a_key(part)).map(str::to_owned);
    user.into_iter().chain(asked).chain(parts).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shell(name: &str) -> Option<String> {
        let value = match name {
            "GITHUB_TOKEN" => "ghp_ofTheShell1234",
            "ORG" => "orbit",
            _ => return None,
        };
        Some(value.to_owned())
    }

    fn command(words: &[&str], values: &[(&str, &str)]) -> Server {
        let mut server = Server::new("one", Runs::Command(words.iter().map(|word| (*word).to_owned()).collect()));
        server.values = values.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
        server
    }

    #[test]
    fn no_key_of_a_server_is_left_in_what_it_said() {
        let of = |server: Server, said: &str| Secrets::of(&server, &shell).dotted(said);
        let values = [("GITHUB_TOKEN", "ghp_written12345"), ("FROM", "$GITHUB_TOKEN"), ("LEVEL", "debug"), ("AT", "https://${ORG}.example/${GITHUB_TOKEN}"), ("PASSWORD", "pa$$word$5")];
        assert_eq!(of(command(&["serve"], &values), "debug: ghp_written12345 and ghp_ofTheShell1234 of orbit, not pa$$word$5"), "debug: •••••••• and •••••••• of orbit, not ••••••••");
        // The key alone, without the word before it.
        let mut address = command(&[], &[("Authorization", "Bearer lin_abc12345"), ("X-Key", "$GITHUB_TOKEN")]);
        address.runs = Runs::Address("https://a.example/mcp?api_key=abcd9876&x=1".into());
        assert_eq!(of(address, "no lin_abc12345, no Bearer lin_abc12345, no ghp_ofTheShell1234 at /mcp?api_key=abcd9876"), "no ••••••••, no ••••••••, no •••••••• at /mcp?api_key=••••••••");
        assert_eq!(of(command(&["serve", "--api-key", "abcd9876", "--token=efgh5432", "--as=${GITHUB_TOKEN}", "--name", "orbit"], &[]), "serve --api-key abcd9876 --token=efgh5432 --as=ghp_ofTheShell1234 --name orbit"), "serve --api-key •••••••• --token=•••••••• --as=•••••••• --name orbit");
        // A header for a program to ask with, as it stands there or by
        // variables of the server's own, whatever these are called.
        let header = |word: &str| command(&["npx", "-y", "mcp-remote", "https://a.example/mcp", "--header", word], &[("HEADER", "Bearer ${LATER}"), ("LATER", "abcd9876")]);
        for (word, said, told) in [
            ("Authorization:${HEADER}", "Authorization: Bearer abcd9876", "Authorization: ••••••••"),
            ("Authorization: Bearer efgh5432", "Authorization: Bearer efgh5432, efgh5432", "Authorization: ••••••••, ••••••••"),
            ("X-Api-Key:$LATER", "X-Api-Key: abcd9876", "X-Api-Key: ••••••••"),
        ] {
            assert_eq!(of(header(word), &format!("Using custom headers for https://a.example/mcp: {said}")), format!("Using custom headers for https://a.example/mcp: {told}"));
        }
        // An address among its words, which a program that finds no such place
        // says whole.
        let postgres = command(&["npx", "-y", "server-postgres", "postgresql://reader:made-up@db.example.com/orbit"], &[]);
        assert_eq!(of(postgres, "no answer from postgresql://reader:made-up@db.example.com/orbit, not even to made-up"), "no answer from postgresql://reader:••••••••@db.example.com/orbit, not even to ••••••••");
        assert_eq!(of(command(&["mcp-remote", "https://a.example/mcp?api_key=abcd9876"], &[]), "Connecting to https://a.example/mcp?api_key=abcd9876"), "Connecting to https://a.example/mcp?api_key=••••••••");
        assert_eq!(of(command(&["docker", "run", "--env=API_KEY=abcd9876", "x"], &[]), "bad API_KEY=abcd9876"), "bad API_KEY=••••••••");
        assert_eq!(of(command(&["serve", "--api-key", "bWFkZTp1cA=="], &[]), "no such key: bWFkZTp1cA=="), "no such key: ••••••••");
        assert_eq!(of(command(&["serve", "--headers", r#"{"X-Region":"eu","Authorization":"made-up-9876"}"#], &[]), "eu refused made-up-9876"), "eu refused ••••••••");
        // The longer one whole, where one is the beginning of the other.
        assert_eq!(of(command(&["serve"], &[("A_KEY", "abcd1234"), ("B_KEY", "abcd1234efgh")]), "abcd1234efgh abcd1234"), "•••••••• ••••••••");
    }

    #[test]
    fn the_password_of_an_address_is_not_told_however_the_server_writes_it() {
        let server = command(&["serve", "postgresql://reader:word1@db.example/data"], &[("CACHE", "redis://:word2@cache.example/0")]);
        let dotted = |text: &str| Secrets::of(&server, &shell).dotted(text);
        for (said, told) in [
            ("No answer from postgresql://reader:word1@db.example:5432/data?sslmode=require.", "No answer from postgresql://reader:••••••••@db.example:5432/data?sslmode=require."),
            (r#"{"at":"redis://:word2@cache.example:6379/0","for":"a@b.example"}"#, r#"{"at":"redis://:••••••••@cache.example:6379/0","for":"a@b.example"}"#),
            ("mongodb+srv://u:p@ss/w@one.example, then amqp://u:w@two.example/x", "mongodb+srv://u:••••••••@one.example, then amqp://u:••••••••@two.example/x"),
        ] {
            assert_eq!(dotted(said), told);
        }
        // A server may write as many as it likes, and none ends the look.
        let began = crate::sys::worked();
        let many = "://a/:@".repeat(20_000);
        assert_eq!(dotted(&many), many);
        let worked = crate::sys::worked() - began;
        assert!(worked < std::time::Duration::from_secs(3), "{worked:?}");
        // None of these has one.
        for text in [
            "GET https://registry.npmjs.org/@modelcontextprotocol%2fserver-memry: 404",
            "Open http://127.0.0.1:6274/@scope/x or https://a.example:8443/x?mail=a@b.example",
            "https://user@a.example and file:///home/u/a:b@c",
        ] {
            assert_eq!(dotted(text), text);
        }
    }

    #[test]
    fn a_key_nobody_knew_of_is_not_told_either() {
        let dotted = |text: &str| Secrets::default().dotted(text);
        for key in [concat!("ghp_", "16C7e42F292c6912E7710c838347Ae178B4a"), "sk-ant-api03-Zk3hP0nL8wQ2xV5tR7yB1mC4", "AKIAIOSFODNN7EXAMPLE", "lin_api_9fKq2ZrT7wXb4mLp8sVc", "0123456789abcdef0123456789abcdef01234567"] {
            assert_eq!(dotted(&format!("Error: “{key}” is no key.")), "Error: “••••••••” is no key.");
            assert_eq!(dotted(&format!("GET https://a.example/v1?key={key}")), "GET https://a.example/v1?key=••••••••");
        }
        // What tells a person where to look stays.
        for text in [
            "npm error 404  '@modelcontextprotocol/server-memry@2025.11.25' is not in this registry.",
            "A complete log of this run can be found in: /home/u/.npm/_logs/2026-12-24T10_07_33_123Z-debug-0.log",
            "node:internal/modules/cjs/loader:1228 Cannot find module '/home/u/.npm/_npx/15b07286cbcc3329/node_modules/x'",
            "/usr/local/node-v22.11.0-darwin-arm64/bin/node: 7b3c8d2e-4f1a-4c9b-8e7d-1a2b3c4d5e6f",
        ] {
            assert_eq!(dotted(text), text);
        }
    }
}

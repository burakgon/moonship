//! A server as it is started or asked: each `$NAME` and `${NAME}` in it as
//! the variable has it that is meant, and a `~/` at a beginning as the home
//! folder. What a person wrote for a shell so works without one, and a `$` of
//! a password stays one.

use crate::mcp_list::{Runs, Server, looks_like_a_key, refers};
use crate::profiles::looks_secret;

/// What a server is started or asked with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filled {
    /// Its program and that one's arguments; none of an address.
    pub command: Vec<String>,
    /// Its variables or headers, in their order.
    pub values: Vec<(String, String)>,
    /// What of all this is told to nobody.
    secrets: Vec<String>,
}

impl Filled {
    /// `text`, which the server or a program said, with dots for each key and
    /// value of this server in it.
    pub fn dotted(&self, text: &str) -> String {
        self.secrets.iter().fold(text.to_owned(), |text, secret| text.replace(secret, "••••••••"))
    }

    fn hide(&mut self, secret: &str) {
        // A word after a scheme's is the key itself: `Bearer …`.
        let parts = secret.split_whitespace().filter(|part| part.len() >= 8 && part.len() < secret.len());
        for secret in std::iter::once(secret).chain(parts) {
            if secret.trim().len() >= 4 && !self.secrets.iter().any(|known| known == secret) {
                self.secrets.push(secret.to_owned());
            }
        }
    }
}

/// `server` filled in: `variable` tells a variable of where it is started,
/// `home` is the home folder there. Fails with what is missing.
pub fn filled(server: &Server, home: &str, variable: &dyn Fn(&str) -> Option<String>) -> Result<Filled, String> {
    let mut filled = Filled::default();
    let mut keys = Vec::new();
    let mut values = Vec::new();
    for (name, value) in &server.values {
        let mut hidden = server.hides(name, value);
        let mut text = fill(value, Missing::Fails, &mut |wanted| {
            let found = variable(wanted);
            hidden |= looks_secret(wanted);
            found
        })?;
        if !server.is_address() {
            text = homely(text, home);
        }
        if hidden || crate::profiles::hidden(name, &text) {
            keys.push(text.clone());
        }
        values.push((name.clone(), text));
    }
    match &server.runs {
        Runs::Command(words) => {
            let own = |name: &str| values.iter().find(|(known, _)| known == name).map(|(_, value)| value.clone());
            let program = words.first().map(|word| word.rsplit('/').next().unwrap_or(word)).unwrap_or_default();
            // A shell fills its script in itself, with its own quotes.
            let shell = ["sh", "bash", "zsh", "dash", "ksh", "fish"].contains(&program);
            // So does this one with the server's own variables, to keep a
            // header's key out of its arguments, where others can see it.
            let fills_itself = words.iter().any(|word| word == "mcp-remote" || word.starts_with("mcp-remote@"));
            let mut option = "";
            for (at, word) in words.iter().enumerate() {
                let mut text = word.clone();
                if at == 0 || !shell {
                    text = fill(word, Missing::Stays, &mut |wanted| {
                        let found = if fills_itself && own(wanted).is_some() { return None } else { own(wanted).or_else(|| variable(wanted)) };
                        keys.extend(found.iter().filter(|_| looks_secret(wanted)).cloned());
                        found
                    })?;
                    text = homely(text, home);
                }
                // A key among the arguments, after its option or in one word with it.
                let (name, value) = text.split_once(['=', ':']).filter(|(name, _)| !name.contains("//")).unwrap_or((option, &text));
                if at > 0 && crate::profiles::hidden(&name.trim_start_matches('-').replace('-', "_"), value) {
                    keys.push(value.trim().to_owned());
                }
                option = if word.starts_with('-') && !word.contains('=') { word } else { "" };
                filled.command.push(text);
            }
        }
        Runs::Address(address) => keys.extend(keys_of(address)),
    }
    filled.values = values;
    // The longest first, as one may be a part of another.
    keys.sort_unstable_by_key(|key| std::cmp::Reverse(key.len()));
    keys.iter().for_each(|key| filled.hide(key));
    filled.secrets.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
    Ok(filled)
}

/// The parts of an address that may be a key.
pub(in crate::mcp_list) fn keys_of(address: &str) -> Vec<String> {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let (place, asks) = rest.split_once('?').unwrap_or((rest, ""));
    let (at, path) = place.split_once('/').unwrap_or((place, ""));
    let user = at.rsplit_once('@').map(|(user, _)| user.split(':').map(str::to_owned).collect::<Vec<_>>()).unwrap_or_default();
    let asked = asks.split('&').filter_map(|ask| ask.split_once('=')).map(|(_, value)| value.to_owned());
    let parts = path.split('/').filter(|part| looks_like_a_key(part)).map(str::to_owned);
    user.into_iter().chain(asked).chain(parts).collect()
}

fn homely(text: String, home: &str) -> String {
    match text.strip_prefix("~/") {
        Some(rest) => format!("{}/{rest}", home.trim_end_matches('/')),
        None => text,
    }
}

/// What becomes of a name in a text that no variable has.
#[derive(Clone, Copy, PartialEq)]
enum Missing {
    /// The server cannot be started or asked without it.
    Fails,
    /// It stays as it is, as the program may know it, unless it is the whole
    /// text.
    Stays,
}

/// `text` with its variables filled in. `${NAME}` is one anywhere, and
/// `${NAME:-this}` is `this` without it. `$NAME` is one where it is all a
/// value says (`refers`), or in capital letters: else it is a part of a
/// password.
fn fill(text: &str, missing: Missing, variable: &mut dyn FnMut(&str) -> Option<String>) -> Result<String, String> {
    let whole = refers(text);
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('$') {
        let (before, after) = rest.split_at(at);
        out.push_str(before);
        let Some((name, instead, length)) = named(&after[1..], whole) else {
            out.push('$');
            rest = &after[1..];
            continue;
        };
        let (said, left) = after.split_at(1 + length);
        match (variable(name).filter(|value| instead.is_none() || !value.is_empty()), instead) {
            (Some(value), _) => out.push_str(&value),
            (None, Some(instead)) => out.push_str(instead),
            (None, None) if missing == Missing::Fails || whole => return Err(format!("The variable {name} is not set.")),
            (None, None) => out.push_str(said),
        }
        rest = left;
    }
    out.push_str(rest);
    Ok(out)
}

/// The variable that `text`, what follows a `$`, begins with: its name, what
/// stands in its place where it is not set, and how much of the text that is.
fn named(text: &str, whole: bool) -> Option<(&str, Option<&str>, usize)> {
    let is_name = |name: &str| !name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit()) && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_');
    if let Some(inner) = text.strip_prefix('{') {
        let inner = &inner[..inner.find('}')?];
        let (name, instead) = inner.split_once(":-").map_or((inner, None), |(name, instead)| (name, Some(instead)));
        return is_name(name).then_some((name, instead, inner.len() + 2));
    }
    let end = text.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(text.len());
    let name = &text[..end];
    (is_name(name) && (whole || !name.bytes().any(|c| c.is_ascii_lowercase()))).then_some((name, None, end))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shell(name: &str) -> Option<String> {
        let value = match name {
            "GITHUB_TOKEN" => "ghp_ofTheShell1234",
            "ORG" => "orbit",
            "lower" => "small",
            "EMPTY" => "",
            _ => return None,
        };
        Some(value.to_owned())
    }

    fn command(words: &[&str], values: &[(&str, &str)]) -> Server {
        let mut server = Server::new("one", Runs::Command(words.iter().map(|word| (*word).to_owned()).collect()));
        server.values = values.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
        server
    }

    fn address(address: &str, values: &[(&str, &str)]) -> Server {
        let mut server = command(&[], values);
        server.runs = Runs::Address(address.to_owned());
        server
    }

    #[test]
    fn a_variable_and_the_home_folder_are_filled_in_and_a_password_stays_as_it_is() {
        let values = [
            ("TOKEN", "$GITHUB_TOKEN", "ghp_ofTheShell1234"),
            ("BRACES", "${GITHUB_TOKEN}", "ghp_ofTheShell1234"),
            ("SMALL", "$lower", "small"),
            ("AT", "https://$ORG.example/${lower}/x", "https://orbit.example/small/x"),
            ("INSTEAD", "${NOBODY:-https://a.example}/v1", "https://a.example/v1"),
            ("UNLESS", "${EMPTY:-full}", "full"),
            ("NOTHING", "$EMPTY", ""),
            ("FOLDER", "~/notes", "/home/u/notes"),
            // None of these names a variable.
            ("PASSWORD", "pa$$word$5", "pa$$word$5"),
            ("HASH", "$2b$10$N9qo8uLOickgx2", "$2b$10$N9qo8uLOickgx2"),
            ("OPEN", "${ORG", "${ORG"),
            ("PLAIN", "a ~/b", "a ~/b"),
        ];
        let server = command(&["npx"], &values.map(|(name, value, _)| (name, value)));
        let done = filled(&server, "/home/u/", &shell).unwrap();
        for ((name, value), (known, _, wanted)) in done.values.iter().zip(values) {
            assert_eq!((name.as_str(), value.as_str()), (known, wanted));
        }
        // A header's tilde is a letter as any other.
        assert_eq!(filled(&address("https://a.example", &[("X-Way", "~/x")]), "/home/u", &shell).unwrap().values[0].1, "~/x");
        for value in ["$NOBODY", "${NOBODY}", "Bearer $NOBODY", "x${NOBODY}y", "at $NOBODY."] {
            assert_eq!(filled(&command(&["npx"], &[("A", value)]), "/home/u", &shell).unwrap_err(), "The variable NOBODY is not set.", "{value}");
        }
    }

    #[test]
    fn an_argument_is_filled_in_unless_its_program_does_that_itself() {
        let words = |words: &[&str], values: &[(&str, &str)]| filled(&command(words, values), "/home/u", &shell).map(|filled| filled.command.join(" "));
        assert_eq!(words(&["~/bin/serve", "--org", "$ORG", "--key=${KEY}", "~/notes", "$5"], &[("KEY", "own-key-1")]).unwrap(), "/home/u/bin/serve --org orbit --key=own-key-1 /home/u/notes $5");
        // What no one knows may be the program's own, unless it is all there is.
        assert_eq!(words(&["serve", "--as=$NOBODY/x"], &[]).unwrap(), "serve --as=$NOBODY/x");
        assert_eq!(words(&["serve", "--as", "$NOBODY"], &[]).unwrap_err(), "The variable NOBODY is not set.");
        assert_eq!(words(&["/bin/sh", "-c", "exec serve \"$ORG\" ~/x"], &[]).unwrap(), "/bin/sh -c exec serve \"$ORG\" ~/x");
        // This one fills in the server's own variables by itself, and they
        // stay out of its arguments.
        let remote = ["npx", "-y", "mcp-remote@latest", "https://a.example/$ORG", "--header", "Authorization:${HEADER}"];
        assert_eq!(words(&remote, &[("HEADER", "Bearer own-key-1")]).unwrap(), "npx -y mcp-remote@latest https://a.example/orbit --header Authorization:${HEADER}");
    }

    #[test]
    fn no_key_of_a_server_is_left_in_what_it_said() {
        let of = |server: Server, said: &str| filled(&server, "/home/u", &shell).unwrap().dotted(said);
        let token = [("GITHUB_TOKEN", "ghp_written12345"), ("FROM", "$GITHUB_TOKEN"), ("LEVEL", "debug"), ("HOME_OF", "~/notes")];
        assert_eq!(of(command(&["serve"], &token), "debug: ghp_written12345 and ghp_ofTheShell1234 in /home/u/notes"), "debug: •••••••• and •••••••• in /home/u/notes");
        // The key alone, without the word before it.
        let header = [("Authorization", "Bearer lin_abc12345"), ("X-Key", "$GITHUB_TOKEN")];
        assert_eq!(of(address("https://a.example/mcp?api_key=abcd9876&x=1", &header), "no lin_abc12345, no Bearer lin_abc12345, no ghp_ofTheShell1234 at /mcp?api_key=abcd9876"), "no ••••••••, no ••••••••, no •••••••• at /mcp?api_key=••••••••");
        assert_eq!(of(command(&["serve", "--api-key", "abcd9876", "--token=efgh5432", "--name", "orbit"], &[]), "serve --api-key abcd9876 --token=efgh5432 --name orbit"), "serve --api-key •••••••• --token=•••••••• --name orbit");
        // The longer one whole, where one is the beginning of the other.
        assert_eq!(of(command(&["serve"], &[("A_KEY", "abcd1234"), ("B_KEY", "abcd1234efgh")]), "abcd1234efgh abcd1234"), "•••••••• ••••••••");
    }
}

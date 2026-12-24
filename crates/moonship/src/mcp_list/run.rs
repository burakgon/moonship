//! What stands in an agent's settings in the place of a server: this program,
//! told the server's name and never a value. `moonship mcp run` becomes the
//! server, so that no process stands between it and its agent; `moonship mcp
//! headers` tells what an address is asked with. Both read the list
//! themselves and need no Core: they run as the person whose file it is.
//!
//! The revision in their words is not looked at. It stands there because an
//! agent keeps a server it has for as long as its settings read the same.

use super::{Runs, Server, own};
use crate::agents::environment;
use crate::chat::js::J;
use crate::sys;
use std::cell::Cell;
use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const USAGE: &str = "moonship mcp run NAME REVISION [--login] [--list FILE]
moonship mcp headers NAME REVISION [HEADER] [--login] [--list FILE]

What Moonship writes into an agent's settings for a server of your list.";

/// The words that stand in agents' settings, after `moonship mcp`.
pub fn is(args: &[&str]) -> bool {
    matches!(args.first(), Some(&("run" | "headers")))
}

/// Becomes the server, or tells its headers. Returns only with why not.
pub fn run(args: &[&str]) -> Result<(), String> {
    // A login shell asked for its variables ends with this one.
    sys::launcher_signals();
    let asked = Asked::read(args).ok_or(USAGE)?;
    let path = asked.list.or_else(super::usual).ok_or("There is no home folder to look for your MCP servers in.")?;
    let list = super::read_at(&path)?;
    let server = list.of(asked.name).ok_or_else(|| format!("{} is no longer in Moonship's list.", asked.name))?;
    let around = Around { login: Cell::new(asked.login) };
    match asked.headers {
        None => Err(becomes(server, &around)?),
        Some(one) => {
            let folder = std::env::current_dir().unwrap_or_default();
            // Codex puts a project's entry of the same name together with
            // this one, and asks for its headers here too: they are for the
            // address of the list and for no other.
            let told = if asked.login && own::codex_goes_elsewhere(&folder, server) { "{}".into() } else { headers(server, one, &around)? };
            let _ = writeln!(std::io::stdout(), "{told}");
            Ok(())
        }
    }
}

#[derive(Debug, PartialEq)]
struct Asked<'a> {
    name: &'a str,
    /// Asked for the headers: for the one named, or for all of them.
    headers: Option<Option<&'a str>>,
    /// By an agent that hands its servers next to nothing of its own
    /// environment: a login shell's is taken.
    login: bool,
    list: Option<PathBuf>,
}

impl<'a> Asked<'a> {
    fn read(args: &[&'a str]) -> Option<Asked<'a>> {
        let [what, name, _revision, rest @ ..] = args else { return None };
        let (one, mut rest) = match rest {
            [one, rest @ ..] if *what == "headers" && !matches!(*one, "--login" | "--list") => (Some(*one), rest),
            rest => (None, rest),
        };
        let mut asked = Asked { name, headers: (*what == "headers").then_some(one), login: false, list: None };
        loop {
            match rest {
                [] => return Some(asked),
                ["--login", more @ ..] => {
                    asked.login = true;
                    rest = more;
                }
                ["--list", path, more @ ..] if path.starts_with('/') => {
                    asked.list = Some(PathBuf::from(path));
                    rest = more;
                }
                _ => return None,
            }
        }
    }
}

/// Where a variable and a program are looked for: in this environment, which
/// is the agent's, and in a login shell's, as a Terminal opened now has it.
/// That one comes first where it is asked for, and else only for what the
/// agent has not; from then on the server has it whole.
struct Around {
    login: Cell<bool>,
}

impl Around {
    fn variable(&self, name: &str) -> Option<OsString> {
        let own = || std::env::var_os(name);
        if self.login.get() {
            return environment::login_variable(name).or_else(own);
        }
        own().or_else(|| environment::login_variable(name).inspect(|_| self.login.set(true)))
    }

    /// The program called `name`, in the folders of `path` where the server
    /// has a PATH of its own.
    fn program(&self, name: &OsStr, path: Option<&OsStr>) -> Option<PathBuf> {
        let within = |path: &OsStr| std::env::split_paths(path).filter(|dir| dir.is_absolute()).map(|dir| dir.join(name)).find(|file| sys::executable(file));
        if let Some(path) = path {
            return within(path);
        }
        let own = || within(&std::env::var_os("PATH")?);
        let shell = || within(&environment::login_path()?).inspect(|_| self.login.set(true));
        let usual = || crate::agents::program_path(name.to_str()?).inspect(|_| self.login.set(true));
        if self.login.get() { shell().or_else(own) } else { own().or_else(shell) }.or_else(usual)
    }
}

/// Becomes `server`: only why that cannot be comes back.
fn becomes(server: &Server, around: &Around) -> Result<String, String> {
    let Runs::Command(words) = &server.runs else { return Err(format!("{} is no longer a command in Moonship's list.", server.name)) };
    let words = words.iter().map(|word| filled(word, &|name| around.variable(name))).collect::<Result<Vec<_>, _>>()?;
    let values = server.values.iter().map(|(name, value)| Ok((name, filled(value, &|name| around.variable(name))?))).collect::<Result<Vec<_>, String>>()?;
    let first = words.first().ok_or("A command begins with its program.")?;
    // What a shell calls it, and nothing of where it lies: this is read on
    // other screens.
    let called = Path::new(first).file_name().unwrap_or(first).to_string_lossy().into_owned();
    let missing = || format!("{called} is not on this {}.", if cfg!(target_os = "macos") { "Mac" } else { "computer" });
    let path = values.iter().rev().find(|(name, _)| *name == "PATH").map(|(_, value)| value.as_os_str());
    let program = if first.as_bytes().contains(&b'/') { Some(PathBuf::from(first)).filter(|file| file.exists()) } else { around.program(first, path) };
    let mut command = Command::new(program.ok_or_else(missing)?);
    command.arg0(first).args(&words[1..]);
    if around.login.get() {
        environment::as_a_shell(&mut command);
    }
    Ok(format!("{called} could not be started: {}", command.envs(values).exec()))
}

/// The headers of `server` with what they name in its place, for an agent
/// that takes them only as they are.
pub fn filled_values(server: &Server) -> Result<Vec<(String, String)>, String> {
    let around = Around { login: Cell::new(false) };
    server.values.iter().map(|(name, text)| Ok((name.clone(), header(name, text, &around)?))).collect()
}

fn header(name: &str, text: &str, around: &Around) -> Result<String, String> {
    let filled = filled(text, &|name| around.variable(name))?;
    filled.into_string().ok().filter(|value| !value.contains(['\r', '\n', '\0'])).ok_or_else(|| format!("The value of {name} is one line."))
}

/// The headers of `server` as a JSON object, or the value of `one` of them.
fn headers(server: &Server, one: Option<&str>, around: &Around) -> Result<String, String> {
    if !server.is_address() {
        return Err(format!("{} is no longer at an address in Moonship's list.", server.name));
    }
    match one {
        Some(one) => {
            let (name, text) = server.values.iter().find(|(known, _)| known.eq_ignore_ascii_case(one)).ok_or_else(|| format!("{} has no {one}.", server.name))?;
            header(name, text, around)
        }
        None => Ok(J::Obj(server.values.iter().map(|(name, text)| Ok((name.clone(), J::from(header(name, text, around)?)))).collect::<Result<_, String>>()?).text()),
    }
}

/// `text` with what it names in its place: a variable as `$NAME`, `${NAME}`
/// or `${NAME:-otherwise}`, and the home folder where it begins with `~/`.
/// One that is not set is an error where the text says nothing else, or says
/// it in braces. Any other `$` stays as it is: a password may have one, and
/// what comes after it is nobody's to read in an error.
fn filled(text: &str, variable: &dyn Fn(&str) -> Option<OsString>) -> Result<OsString, String> {
    let missing = |name: &str| format!("The variable {name} is not set.");
    let is_name = |name: &str| !name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit()) && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_');
    let mut whole = OsString::new();
    let mut rest = text;
    if let Some(inside) = text.strip_prefix("~/")
        && let Some(home) = std::env::var_os("HOME").filter(|home| !home.is_empty())
    {
        whole.push(home);
        whole.push("/");
        rest = inside;
    }
    while let Some((before, after)) = rest.split_once('$') {
        whole.push(before);
        rest = after;
        let braced = after.strip_prefix('{').and_then(|inside| inside.split_once('}'));
        let (name, otherwise, next) = match braced {
            Some((inside, next)) => {
                let (name, otherwise) = inside.split_once(":-").map_or((inside, None), |(name, otherwise)| (name, Some(otherwise)));
                (name, otherwise, next)
            }
            None => {
                let end = after.bytes().position(|c| !c.is_ascii_alphanumeric() && c != b'_').unwrap_or(after.len());
                (&after[..end], None, &after[end..])
            }
        };
        if !is_name(name) {
            whole.push("$");
            continue;
        }
        match (variable(name), otherwise) {
            (Some(value), Some(_)) if !value.is_empty() => whole.push(value),
            (_, Some(otherwise)) => whole.push(otherwise),
            (Some(value), None) => whole.push(value),
            (None, None) if braced.is_some() || super::refers(text) => return Err(missing(name)),
            (None, None) => {
                whole.push("$");
                continue;
            }
        }
        rest = next;
    }
    whole.push(rest);
    Ok(whole)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_filled_from_its_variables_and_any_other_dollar_stays() {
        let variable = |name: &str| match name {
            "TOKEN" => Some(OsString::from("t0k")),
            "EMPTY" => Some(OsString::new()),
            _ => None,
        };
        let filled = |text: &str| filled(text, &variable).map(|text| text.into_string().unwrap());
        for (text, is) in [
            ("", ""),
            ("plain", "plain"),
            ("$TOKEN", "t0k"),
            ("${TOKEN}", "t0k"),
            ("Bearer $TOKEN", "Bearer t0k"),
            ("a${TOKEN}b$TOKEN.c", "at0kbt0k.c"),
            ("$EMPTY", ""),
            ("${EMPTY:-other}", "other"),
            ("${NONE:-}", ""),
            ("${NONE:-a b}", "a b"),
            // A password that has one, or looks like a name.
            ("pa$$word", "pa$$word"),
            ("$5", "$5"),
            ("a$NONE!", "a$NONE!"),
            ("${not a name}", "${not a name}"),
            ("${", "${"),
            ("$", "$"),
            ("a/~/b", "a/~/b"),
            ("~", "~"),
        ] {
            assert_eq!(filled(text).as_deref(), Ok(is), "{text}");
        }
        for text in ["$NONE", "${NONE}", "Bearer $NONE", "a${NONE}b"] {
            assert_eq!(filled(text), Err("The variable NONE is not set.".into()), "{text}");
        }
        let home = std::env::var("HOME").unwrap();
        assert_eq!(filled("~/x/$TOKEN"), Ok(format!("{home}/x/t0k")));
    }

    #[test]
    fn the_words_in_an_agents_settings_are_read_whole_or_not_at_all() {
        let read = |args: &[&'static str]| Asked::read(args);
        assert_eq!(read(&["run", "a", "1"]), Some(Asked { name: "a", headers: None, login: false, list: None }));
        assert_eq!(read(&["run", "a", "1", "--login", "--list", "/x"]), Some(Asked { name: "a", headers: None, login: true, list: Some("/x".into()) }));
        assert_eq!(read(&["headers", "a", "1"]), Some(Asked { name: "a", headers: Some(None), login: false, list: None }));
        assert_eq!(read(&["headers", "a", "1", "X-Key", "--login"]), Some(Asked { name: "a", headers: Some(Some("X-Key")), login: true, list: None }));
        for args in [&["run"][..], &["run", "a"], &["run", "a", "1", "X-Key"], &["headers", "a", "1", "X", "Y"], &["run", "a", "1", "--list"], &["run", "a", "1", "--list", "x"]] {
            assert_eq!(read(args), None, "{args:?}");
        }
    }
}

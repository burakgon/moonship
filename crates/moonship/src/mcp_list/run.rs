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
    let path = asked.list.clone().or_else(super::usual).ok_or("There is no home folder to look for your MCP servers in.")?;
    let list = super::read_at(&path)?;
    let server = list.of(asked.name).ok_or_else(|| format!("{} is no longer in Moonship's list.", asked.name))?;
    let around = Around { login: Cell::new(asked.login), silent: Cell::new(false) };
    let told = tells(&asked, server, &around);
    // What is not set here may be there: nothing is said of it then.
    told.map_err(|why| if around.silent.get() { environment::SILENT.into() } else { why })
}

fn tells(asked: &Asked, server: &Server, around: &Around) -> Result<(), String> {
    match asked.headers {
        None => Err(becomes(server, around)?),
        Some(one) => {
            // Codex puts a project's entry of the same name together with
            // this one, and asks for its headers here too: they are for the
            // address of the list and for no other.
            let elsewhere = match std::env::current_dir() {
                _ if !asked.login => None,
                Ok(folder) => own::codex_goes_elsewhere(&folder, std::env::var_os("HOME").as_deref().map(Path::new), server),
                Err(_) => Some(format!("Codex is not told the headers of {} here: its folder is gone.", server.name)),
            };
            let told = match elsewhere {
                Some(why) => {
                    eprintln!("moonship: {why}");
                    "{}".into()
                }
                None => headers(server, one, around)?,
            };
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
/// agent has not; from then on the server has it whole. It is noted where that
/// one does not answer (`silent`).
struct Around {
    login: Cell<bool>,
    silent: Cell<bool>,
}

impl Around {
    /// The login shell: none where it does not answer. One that did not once
    /// is not waited for again.
    fn shell(&self) -> Option<environment::Shell> {
        let shell = if self.silent.get() { None } else { environment::answers().ok() };
        self.silent.set(shell.is_none());
        shell
    }

    fn variable(&self, name: &str) -> Option<OsString> {
        let own = || std::env::var_os(name);
        if self.login.get() {
            return self.shell()?.exports(name).or_else(own);
        }
        own().or_else(|| self.shell()?.exports(name).inspect(|_| self.login.set(true)))
    }

    fn named(&self, name: &str) -> Named {
        self.variable(name).map_or(Named::Unset, Named::Is)
    }

    /// The program called `name`, in the folders of `path` where the server
    /// has a PATH of its own.
    fn program(&self, name: &OsStr, path: Option<&OsStr>) -> Option<PathBuf> {
        let within = |path: &OsStr| std::env::split_paths(path).filter(|dir| dir.is_absolute()).map(|dir| dir.join(name)).find(|file| sys::executable(file));
        if let Some(path) = path {
            return within(path);
        }
        let own = || within(&std::env::var_os("PATH")?);
        let shell = || within(&self.shell()?.path()?).inspect(|_| self.login.set(true));
        let usual = || crate::agents::program_path(name.to_str()?).inspect(|_| self.login.set(true));
        if self.login.get() { shell().or_else(own) } else { own().or_else(shell) }.or_else(usual)
    }
}

/// Becomes `server`: only why that cannot be comes back.
fn becomes(server: &Server, around: &Around) -> Result<String, String> {
    let Runs::Command(words) = &server.runs else { return Err(format!("{} is no longer a command in Moonship's list.", server.name)) };
    let values = server.values.iter().enumerate().map(|(at, (name, _))| Ok((name, value(server, at, around, &[])?))).collect::<Result<Vec<_>, String>>()?;
    let script = script(words);
    let read = |(at, word): (usize, &String)| {
        let filled = filled(word, &|name| {
            let own = values.iter().find(|(known, _)| *known == name).map(|(_, value)| value.clone());
            Ok(match own {
                // The program is looked for here, before it can read a word.
                Some(value) if at == 0 => Named::Is(value),
                Some(value) => Named::Stays(value),
                None => around.named(name),
            })
        });
        if script == Some(at) { Ok(word.into()) } else { filled }
    };
    let words = words.iter().enumerate().map(read).collect::<Result<Vec<OsString>, _>>()?;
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
        environment::as_a_shell(&mut command)?;
    }
    Ok(format!("{called} could not be started: {}", command.envs(values).exec()))
}

/// The server's variable at `at`, with what its value names in its place:
/// another of the server's own, or one of the environment. What is named
/// within itself, as in `~/bin:$PATH`, is the environment's.
fn value(server: &Server, at: usize, around: &Around, within: &[usize]) -> Result<OsString, String> {
    let within = [within, &[at]].concat();
    filled(&server.values[at].1, &|name| match server.values.iter().position(|(known, _)| known == name) {
        Some(own) if !within.contains(&own) => value(server, own, around, &within).map(Named::Is),
        _ => Ok(around.named(name)),
    })
}

/// Which of `words` a shell among them is to run, as in `sh -c '…'`: it reads
/// that itself, and what it names may come from there.
fn script(words: &[String]) -> Option<usize> {
    let is_shell = |word: &String| ["sh", "bash", "zsh", "dash", "ksh", "fish"].contains(&word.rsplit('/').next().unwrap_or(word));
    let mut rest = words.iter().enumerate().skip(words.iter().position(is_shell)? + 1);
    while let Some((at, option)) = rest.next().filter(|(_, word)| word.starts_with('-')) {
        match option {
            long if long.starts_with("--") => {}
            runs if runs.ends_with('c') => return Some(at + 1).filter(|at| *at < words.len()),
            // As in `-euo pipefail`.
            takes if takes.ends_with('o') => drop(rest.next()),
            _ => {}
        }
    }
    None
}

/// The headers of `server` with what they name in its place, for an agent
/// that takes them only as they are.
pub fn filled_values(server: &Server) -> Result<Vec<(String, String)>, String> {
    let around = Around { login: Cell::new(false), silent: Cell::new(false) };
    server.values.iter().map(|(name, text)| Ok((name.clone(), header(name, text, &|name| around.variable(name))?))).collect()
}

/// The same for a file that keeps them: by the variables of a login shell
/// alone, so that it says the same whichever Moonship wrote it, in whatever
/// project.
pub fn values_to_keep(server: &Server) -> Result<Vec<(String, String)>, String> {
    let shell = environment::shell()?;
    server.values.iter().map(|(name, text)| Ok((name.clone(), header(name, text, &|name| shell.exports(name))?))).collect()
}

fn header(name: &str, text: &str, variable: &dyn Fn(&str) -> Option<OsString>) -> Result<String, String> {
    let filled = filled(text, &|name| Ok(variable(name).map_or(Named::Unset, Named::Is)))?;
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
            header(name, text, &|name| around.variable(name))
        }
        None => Ok(J::Obj(server.values.iter().map(|(name, text)| Ok((name.clone(), J::from(header(name, text, &|name| around.variable(name))?)))).collect::<Result<_, String>>()?).text()),
    }
}

/// What a name in a text stands for.
enum Named {
    /// This, in its place.
    Is(OsString),
    /// A variable of the very program that reads the text, with this value:
    /// the name stays, in braces, as the programs that fill one in know it.
    /// Filled in here it would stand in the list of processes.
    Stays(OsString),
    Unset,
}

/// `text` with what it names in its place: a variable as `$NAME`, `${NAME}`
/// or `${NAME:-otherwise}`, and the home folder where it begins with `~/`.
/// One that is not set is an error where the text says nothing else, or says
/// it in braces. Any other `$` stays as it is: a password may have one, and
/// what comes after it is nobody's to read in an error.
fn filled(text: &str, named: &dyn Fn(&str) -> Result<Named, String>) -> Result<OsString, String> {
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
        match (named(name)?, otherwise) {
            (Named::Is(value) | Named::Stays(value), Some(otherwise)) if value.is_empty() => whole.push(otherwise),
            (Named::Unset, Some(otherwise)) => whole.push(otherwise),
            (Named::Is(value), _) => whole.push(value),
            // Neither without the braces nor with what is for an empty one:
            // few programs that fill in a name know those forms.
            (Named::Stays(_), _) => whole.push(format!("${{{name}}}")),
            (Named::Unset, None) if braced.is_some() || super::refers(text) => return Err(missing(name)),
            (Named::Unset, None) => {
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
        let named = |name: &str| {
            Ok(match name {
                "TOKEN" => Named::Is("t0k".into()),
                "EMPTY" => Named::Is(OsString::new()),
                "OWN" => Named::Stays("0wn".into()),
                "BARE" => Named::Stays(OsString::new()),
                _ => Named::Unset,
            })
        };
        let filled = |text: &str| filled(text, &named).map(|text| text.into_string().unwrap());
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
            // The program's own to fill in.
            ("$OWN", "${OWN}"),
            ("Authorization:$OWN", "Authorization:${OWN}"),
            ("Authorization:${OWN}", "Authorization:${OWN}"),
            ("${TOKEN}$OWN,${OWN}", "t0k${OWN},${OWN}"),
            ("a${OWN:-other}b", "a${OWN}b"),
            ("${BARE:-other}", "other"),
            ("${BARE}", "${BARE}"),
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
    fn a_value_names_another_of_its_server_and_never_itself() {
        let mut server = Server::new("a", Runs::Command(vec!["a".into()]));
        server.values = [("HEADER", "Bearer ${TOKEN}"), ("TOKEN", "t0k"), ("HOME", "$HOME/a"), ("ONE", "$TWO"), ("TWO", "$ONE")].map(|(name, value)| (name.to_owned(), value.to_owned())).to_vec();
        let around = Around { login: Cell::new(false), silent: Cell::new(false) };
        let value = |at: usize| value(&server, at, &around, &[]).map(|value| value.into_string().unwrap());
        assert_eq!([value(0), value(1), value(2)], ["Bearer t0k".to_owned(), "t0k".into(), format!("{}/a", std::env::var("HOME").unwrap())].map(Ok));
        // Two that name each other come to an end.
        assert_eq!(value(3), Err("The variable ONE is not set.".into()));
    }

    #[test]
    fn what_a_shell_is_to_run_is_its_own_to_read() {
        let script = |line: &str| script(&line.split(' ').map(str::to_owned).collect::<Vec<_>>());
        for (line, at) in
            [("sh -c x", Some(2)), ("/bin/bash -lc x y", Some(2)), ("bash --norc -euo pipefail -c x", Some(5)), ("docker run -i image sh -c x", Some(6)), ("bash x.sh -c y", None), ("bash -c", None), ("sh", None), ("npx -c x", None)]
        {
            assert_eq!(script(line), at, "{line}");
        }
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

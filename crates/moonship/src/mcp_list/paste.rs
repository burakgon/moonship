//! A server, from what its maker's page gives to paste: an address, a
//! command, the line that adds it to an agent, or the part of an agent's
//! settings that has it, in JSON or in TOML.
//!
//! It is read in the window it is pasted into, maybe for the list of another
//! computer. So `~/` and `$NAME` stay as they stand: the computer that starts
//! the server knows what they are there.

use super::own::{FILE, FOLDER, HELPER, SOCKET, SSE};
use super::{LONGEST_NAME, Runs, Server, cut, host, read as settings};
use crate::chat::js::J;

/// A server as a text says it, and what the text leaves open.
#[derive(Clone, Debug, PartialEq)]
pub struct Pasted {
    pub server: Server,
    /// The names of its variables or headers whose value is to be given yet:
    /// the text has none for them, or words that stand for one, as
    /// YOUR_API_KEY.
    pub missing: Vec<String>,
    /// Why the list cannot have it, in the words of `told::Found`; empty
    /// where it can.
    pub cannot: String,
}

/// What is said of a text that is none of these.
pub const NOT_UNDERSTOOD: &str = "Moonship cannot read this as a command, an address or a server's settings.";
/// What is said of an address for SSE.
pub const OLD_ADDRESS: &str = "This address is for SSE, an older way that most agents no longer take. The server's page may name a newer one, often ending in /mcp.";

impl Pasted {
    /// Why it cannot go into the list as the text has it, in whole sentences.
    pub fn objection(&self) -> Option<String> {
        match self.cannot.as_str() {
            "" => None,
            SSE => Some(OLD_ADDRESS.into()),
            why => Some(super::not_added(why)),
        }
    }
}

/// The servers `text` says, in its order, or why it says none. Their names
/// are the text's own, or made of it, and not looked at yet (`Server::check`).
pub fn read(text: &str) -> Result<Vec<Pasted>, String> {
    let text = bare(text);
    // Which of them it is shows in its first line that is no comment.
    let first = text.lines().map(str::trim).find(|line| !line.is_empty() && !["#", "//"].iter().any(|start| line.starts_with(start))).unwrap_or_default();
    let inside = first.trim_start_matches('[').trim_start();
    let settings = first.starts_with('{') || first.starts_with("/*") || first.starts_with('"') || first.starts_with('[') && (inside.is_empty() || inside.starts_with('{'));
    if settings {
        match json(&text) {
            Some(said) => return of_settings(&said),
            // What begins with a quote may be an address or a command, too.
            None if first.starts_with('"') => {}
            None => return Err(NOT_UNDERSTOOD.into()),
        }
    }
    let key = first.split_once('=').is_some_and(|(key, _)| key.ends_with([' ', '\t']) && key.trim_end().bytes().all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c)));
    if (first.starts_with('[') || key)
        && let Some(said) = settings::toml(&text)
    {
        return of_settings(&said);
    }
    of_lines(&text)
}

/// `text` without what a page puts around it: a byte-order mark, the fence
/// of a block of code, quotes a text program bent.
fn bare(text: &str) -> String {
    let around = |c: char| c.is_whitespace() || c == '\u{feff}' || c == '`';
    let text = match text.split_once("```") {
        Some((_, fenced)) => fenced.split_once('\n').map_or(fenced, |(_, block)| block).split("```").next().unwrap_or_default(),
        None => text,
    };
    let text = text.trim_matches(around);
    let straight = text.contains(['"', '\'']);
    text.chars()
        .map(|c| match c {
            '“' | '”' | '„' if !straight => '"',
            '‘' | '’' if !straight => '\'',
            '\u{a0}' => ' ',
            c => c,
        })
        .collect()
}

/// The JSON of `text`, which may be only a part of some settings: without
/// the braces around it, without some at its end, or with one too many.
fn json(text: &str) -> Option<J> {
    let text = text.trim().trim_end_matches(',');
    let whole = if text.starts_with('"') { format!("{{{text}}}") } else { text.to_owned() };
    if let Some(said) = settings::json(&whole) {
        return Some(said);
    }
    let (mut out, mut open) = (String::new(), Vec::new());
    let mut chars = whole.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                out.push(c);
                while let Some(c) = chars.next() {
                    out.push(c);
                    match c {
                        '\\' => out.extend(chars.next()),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            // A brace in a comment is none.
            '/' if chars.peek() == Some(&'/') => while chars.next_if(|c| *c != '\n').is_some() {},
            '/' if chars.next_if_eq(&'*').is_some() => {
                let mut before = ' ';
                for c in chars.by_ref() {
                    if (before, c) == ('*', '/') {
                        break;
                    }
                    before = c;
                }
            }
            '{' | '[' => {
                open.push(if c == '{' { '}' } else { ']' });
                out.push(c);
            }
            '}' | ']' => {
                if open.last() == Some(&c) {
                    open.pop();
                    out.push(c);
                }
            }
            c => out.push(c),
        }
    }
    out.extend(open.into_iter().rev());
    settings::json(&out)
}

/// The words agents and editors have their servers under.
const UNDER: [&str; 7] = ["mcpServers", "mcp_servers", "servers", "context_servers", "mcp", "mcp.servers", "amp.mcpServers"];

fn of_settings(said: &J) -> Result<Vec<Pasted>, String> {
    if let Some(one) = of_block(said.str("name").unwrap_or_default(), said) {
        return Ok(vec![one]);
    }
    if let Some(inside) = UNDER.iter().find_map(|under| said.get(under)).filter(|inside| !inside.members().is_empty()) {
        return of_settings(inside);
    }
    let mut read = Vec::new();
    let named = said.members().iter().map(|(name, one)| (name.as_str(), one)).chain(said.as_arr().iter().map(|one| (one.str("name").unwrap_or_default(), one)));
    let mut unread = None;
    for (name, one) in named.filter(|(_, one)| matches!(one, J::Obj(_))) {
        match of_block(name, one) {
            Some(one) => read.push(one),
            None => unread = unread.or(Some(name)),
        }
    }
    match unread {
        _ if read.is_empty() => Err(NOT_UNDERSTOOD.into()),
        // All of a paste, or none of it: a server left out without a word
        // would be missed later.
        Some(name) => Err(format!("Moonship cannot read “{name}” in this: it has no command and no address.")),
        None => Ok(read),
    }
}

/// The server called `name` that the settings `said` are of, in the words of
/// any of the agents; none where they have no command and no address.
fn of_block(name: &str, said: &J) -> Option<Pasted> {
    let text = |value: &J| match value {
        J::Str(text) => Some(text.clone()),
        J::Num(_) | J::Bool(_) => Some(value.text()),
        J::Null => Some(String::new()),
        _ => None,
    };
    let one_of = |keys: &[&str]| keys.iter().find_map(|key| said.get(key));
    let told = |keys: &[&str]| one_of(keys).and_then(J::as_str).map(str::trim).filter(|text| !text.is_empty());
    let more = || said.arr("args").iter().map(text).collect::<Option<Vec<_>>>();
    let runs = match said.get("command") {
        // Zed's older way has all of it under the command.
        Some(J::Obj(inside)) => {
            let mut inside = J::Obj(inside.clone());
            let program = inside.remove("path")?;
            inside.set("command", program);
            return of_block(name, &inside);
        }
        Some(J::Str(command)) if !command.trim().is_empty() => {
            let args = more()?;
            let line = args.is_empty() && command.contains(char::is_whitespace) && !command.starts_with(['/', '~', '.', '$']);
            Runs::Command(if line { words(command)? } else { std::iter::once(command.clone()).chain(args).collect() })
        }
        Some(J::Arr(command)) if !command.is_empty() => Runs::Command(command.iter().map(text).collect::<Option<Vec<_>>>()?.into_iter().chain(more()?).collect()),
        _ => Runs::Address(told(&["url", "httpUrl", "serverUrl"])?.to_owned()),
    };
    let address = matches!(runs, Runs::Address(_));
    let pairs = |keys: &[&str]| one_of(keys).map(J::members).unwrap_or_default().iter().map(|(name, value)| Some((name.clone(), text(value)?))).collect::<Option<Vec<_>>>();
    let mut values = pairs(if address { &["headers", "http_headers"] } else { &["env", "environment"] })?;
    if address {
        values.extend(told(&["bearer_token_env_var"]).map(bearer));
        values.extend(pairs(&["env_http_headers"])?.into_iter().map(|(name, from)| (name, format!("${{{from}}}"))));
    } else {
        values.extend(said.arr("env_vars").iter().filter_map(J::as_str).map(|name| (name.to_owned(), format!("${name}"))));
    }
    let speaks = told(&["type", "transport"]).unwrap_or_default();
    let cannot = match () {
        () if told(&["cwd"]).is_some_and(|folder| folder != ".") => FOLDER,
        () if one_of(&["headersHelper", "http_headers_helper"]).is_some() => HELPER,
        () if one_of(&["envFile", "env_file"]).is_some() => FILE,
        () => spoken(speaks),
    };
    Some(made(name, runs, values, cannot, speaks))
}

/// Why the list cannot have a server that speaks as `way` says.
fn spoken(way: &str) -> &'static str {
    match way.to_ascii_lowercase().as_str() {
        "sse" => SSE,
        "ws" | "wss" | "websocket" => SOCKET,
        _ => "",
    }
}

/// The header that carries the token the variable `from` holds.
fn bearer(from: &str) -> (String, String) {
    ("Authorization".into(), format!("Bearer ${{{from}}}"))
}

/// The server of all that was read of it. `name` is the text's own, empty
/// where it has none.
fn made(name: &str, runs: Runs, values: Vec<(String, String)>, cannot: &str, speaks: &str) -> Pasted {
    let runs = match runs {
        // As it is written for Windows, where `npx` is started by its shell.
        Runs::Command(words) if words.len() > 2 && ["cmd", "cmd.exe"].contains(&words[0].to_ascii_lowercase().as_str()) && words[1].eq_ignore_ascii_case("/c") => Runs::Command(words[2..].to_vec()),
        Runs::Command(words) => Runs::Command(words.iter().map(|word| referred(word)).collect()),
        Runs::Address(address) => Runs::Address(referred(&address)),
    };
    let cannot = match &runs {
        Runs::Address(address) if cannot.is_empty() => match () {
            () if ["ws://", "wss://"].iter().any(|start| address.starts_with(start)) => SOCKET,
            () if speaks.is_empty() && ends_in_sse(address) => SSE,
            () => "",
        },
        _ => cannot,
    };
    let own = fitting(if name.contains('/') { "" } else { name });
    let own = match own.as_str() {
        "" if name.contains('/') => short(name).unwrap_or_default(),
        _ => own,
    };
    let mut server = Server::new(&if own.is_empty() { name_of(&runs) } else { own }, runs);
    let mut missing = Vec::new();
    for (name, value) in values {
        let value = referred(&value);
        let value = match left_open(&name, &value) {
            Some(before) => {
                missing.push(name.clone());
                before
            }
            None => value,
        };
        server.values.push((name, value));
    }
    Pasted { server, missing, cannot: cannot.into() }
}

/// Whether the path of `address` says that SSE is spoken there.
pub fn ends_in_sse(address: &str) -> bool {
    address.split(['?', '#']).next().is_some_and(|place| place.trim_end_matches('/').ends_with("/sse"))
}

/// `text` with each variable it names said as a shell does: `${env:NAME}` of
/// editors and `{env:NAME}` of OpenCode are `${NAME}`.
fn referred(text: &str) -> String {
    text.replace("${env:", "${").replace("{env:", "${")
}

/// What stays of a value that only says that one belongs there, as
/// `<your token>`, `YOUR_API_KEY`, `${input:key}` or `ghp_xxxx`: the word
/// before it, as in `Bearer <token>`. None of a value that is one.
fn left_open(name: &str, value: &str) -> Option<String> {
    let value = value.trim();
    let scheme = match value.split_once(' ').map_or(value, |(scheme, _)| scheme) {
        word if word.eq_ignore_ascii_case("bearer") || word != value && ["basic", "token"].contains(&word.to_ascii_lowercase().as_str()) => word,
        _ => "",
    };
    let rest = value[scheme.len()..].trim().to_ascii_lowercase();
    let within = |open: &str, close: &str| {
        let inside = rest.strip_prefix(open).and_then(|rest| rest.strip_suffix(close));
        inside.is_some_and(|inside| inside.contains(char::is_alphabetic) && inside.chars().all(|c| c.is_alphanumeric() || " _-.:'’".contains(c)))
    };
    let words: Vec<&str> = rest.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect();
    let open = rest.is_empty() || rest == "<>" || within("<", ">") || within("[", "]") || within("{", "}") || within("{{", "}}") || rest.contains("${input:") || words.contains(&"your") || words.last() == Some(&"here") || ["changeme", "change-me", "change_me", "replace-me", "replace_me"].contains(&rest.as_str()) || rest.starts_with("/path/to/") || rest.contains("xxxx") || rest.ends_with("...") || rest.ends_with('…') || rest.len() > 2 && rest.chars().all(|c| "x*•".contains(c)) || rest == name.to_ascii_lowercase();
    let before = if scheme.is_empty() { String::new() } else { format!("{scheme} ") };
    open.then_some(before)
}

fn of_lines(text: &str) -> Result<Vec<Pasted>, String> {
    let lines = commands(text).ok_or(NOT_UNDERSTOOD)?;
    // What adds servers to an agent, whatever else stands there to be run.
    let added: Vec<Pasted> = lines.iter().filter_map(|words| of_adding(words)).collect::<Option<_>>().ok_or(NOT_UNDERSTOOD)?;
    if !added.is_empty() {
        return Ok(added);
    }
    let address = |words: &Vec<String>| match words.as_slice() {
        [one] => address(one).map(|address| made("", Runs::Address(address), Vec::new(), "", "")),
        _ => None,
    };
    if let Some(addresses) = lines.iter().map(address).collect::<Option<Vec<_>>>().filter(|read| !read.is_empty()) {
        return Ok(addresses);
    }
    // Variables may stand before the command, on its line or above it.
    let (mut values, mut command) = (Vec::new(), Vec::new());
    for words in lines {
        let mut words = words.into_iter().peekable();
        let sets = words.next_if(|word| word == "export" || word == "env").is_some();
        while let Some(value) = words.next_if(|word| variable(word).is_some()) {
            values.extend(variable(&value));
        }
        let rest: Vec<String> = words.collect();
        if !rest.is_empty() && (!command.is_empty() || sets && values.is_empty()) {
            return Err(NOT_UNDERSTOOD.into());
        }
        command.extend(rest);
    }
    match command.first() {
        Some(program) if program.contains("://") && command.len() == 1 => Err(Server::new("a", Runs::Address(program.clone())).check().err().unwrap_or_else(|| NOT_UNDERSTOOD.into())),
        Some(program) if is_program(program, &command) => Ok(vec![made("", Runs::Command(command), values, "", "")]),
        _ => Err(NOT_UNDERSTOOD.into()),
    }
}

/// `word` as an address of the web, `https://` put before one typed without.
fn address(word: &str) -> Option<String> {
    let word = word.trim_matches(['<', '>', ',']);
    if host(word).is_some() {
        return Some(word.to_owned());
    }
    let (at, _) = word.split_once('/')?;
    let (name, port) = at.split_once(':').unwrap_or((at, ""));
    let local = name == "localhost" || name == "127.0.0.1";
    let of_the_web = name.split('.').count() > 1 && name.split('.').all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')) && name.rsplit('.').next().is_some_and(|end| end.len() > 1 && end.bytes().all(|c| c.is_ascii_alphabetic()));
    (port.bytes().all(|c| c.is_ascii_digit()) && (local || of_the_web)).then(|| format!("{}://{word}", if local { "http" } else { "https" }))
}

/// Whether `command` reads as one that begins with `program`, and not as a
/// sentence, or as the beginning of an address that is being typed.
fn is_program(program: &str, command: &[String]) -> bool {
    let named = |c: char| c.is_alphanumeric() || "/._~+-$:{}\\ ".contains(c);
    let sentence = program.starts_with(char::is_uppercase) && program.len() > 1 && program.chars().skip(1).all(char::is_lowercase) && command.len() > 2;
    let ends = command.len() > 2 && command.last().is_some_and(|last| last.len() > 2 && last.ends_with(['.', '!', '?', ':']));
    !program.starts_with('-') && program.chars().all(named) && !sentence && !ends && !(command.len() == 1 && "https://".starts_with(program))
}

/// `NAME=value`, as it stands before a command.
fn variable(word: &str) -> Option<(String, String)> {
    let (name, value) = word.split_once('=')?;
    let named = !name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit()) && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_');
    named.then(|| (name.to_owned(), value.to_owned()))
}

/// `Name: value`, as a header is given on a line.
fn header(word: &str) -> Option<(String, String)> {
    let (name, value) = word.split_once(':').or_else(|| word.split_once('='))?;
    (!name.trim().is_empty() && !name.trim().contains(' ')).then(|| (name.trim().to_owned(), value.trim().to_owned()))
}

/// The server a line adds to an agent, as `claude mcp add linear …`: none of
/// a line that adds none, and none within where it does not read. The
/// options of all agents that have such a line hardly differ.
fn of_adding(words: &[String]) -> Option<Option<Pasted>> {
    if let Some(at) = words.iter().position(|word| word == "--add-mcp") {
        return Some(words.get(at + 1).and_then(|said| json(said)).and_then(|said| of_block(said.str("name").unwrap_or_default(), &said)));
    }
    let at = words.windows(2).take(6).position(|pair| pair[0] == "mcp" && (pair[1] == "add" || pair[1] == "add-json")).filter(|at| *at > 0)?;
    let rest = &words[at + 2..];
    if words[at + 1] == "add-json" {
        let said = rest.iter().position(|word| word.trim_start().starts_with('{'));
        return Some(said.and_then(|at| of_block(rest[..at].iter().rfind(|word| !word.starts_with('-')).map_or("", String::as_str), &json(&rest[at])?)));
    }
    Some(of_add(rest))
}

/// What stands after `mcp add`.
fn of_add(rest: &[String]) -> Option<Pasted> {
    // Options that say something of the agent, each with a word after it.
    const OTHERS: [&str; 17] = ["-s", "--scope", "--timeout", "--description", "--include-tools", "--exclude-tools", "--client-id", "--callback-port", "--oauth-client-id", "--oauth-resource", "-c", "--config", "--enable", "--disable", "--profile", "--startup-timeout-sec", "--tool-timeout-sec"];
    let (mut name, mut at, mut run) = (None, None, Vec::new());
    let (mut variables, mut headers, mut speaks, mut cannot) = (Vec::new(), Vec::new(), String::new(), "");
    let mut words = rest.iter().map(String::as_str).peekable();
    while let Some(word) = words.next() {
        if word == "--" {
            run.extend(words.map(str::to_owned));
            break;
        }
        let (option, joined) = word.split_once('=').filter(|(option, _)| option.starts_with("--")).map_or((word, None), |(option, value)| (option, Some(value)));
        // Once the server's own command began, an option is the agent's only
        // where what follows can be its value.
        let next = joined.or_else(|| words.peek().copied()).unwrap_or_default();
        let begun = !run.is_empty();
        let mut value = || joined.or_else(|| words.next());
        match option {
            "-e" | "--env" if !begun || variable(next).is_some() => {
                let first = value()?;
                variables.push(variable(first).unwrap_or_else(|| (first.to_owned(), format!("${first}"))));
                while let Some(more) = words.next_if(|word| variable(word).is_some()) {
                    variables.extend(variable(more));
                }
            }
            "-H" | "--header" if !begun || next.contains(':') => {
                headers.push(header(value()?)?);
                while let Some(more) = words.next_if(|word| word.contains(": ")) {
                    headers.extend(header(more));
                }
            }
            "-t" | "--transport" | "--type" if !begun || ["stdio", "http", "sse", "ws", "streamable-http"].contains(&next) => value()?.clone_into(&mut speaks),
            "-s" | "--scope" if begun && !["user", "local", "project"].contains(&next) => run.push(word.to_owned()),
            "--url" if !begun => at = Some(value()?.to_owned()),
            "--bearer-token-env-var" if !begun => headers.push(bearer(value()?)),
            "--cwd" if !begun => {
                value()?;
                cannot = FOLDER;
            }
            option if OTHERS.contains(&option) && (!begun || ["-s", "--scope"].contains(&option)) => drop(value()?),
            // One that takes nothing, as `--trust`.
            option if option.starts_with('-') && !begun => {}
            word if !begun && at.is_none() && address(word).is_some() => at = address(word),
            word if !begun && at.is_none() && name.is_none() => name = Some(word.to_owned()),
            _ if at.is_some() => {}
            _ => run.push(word.to_owned()),
        }
    }
    // The whole command as one word, as some pages quote it.
    if let [one] = run.as_slice() {
        run = match address(one) {
            Some(address) => {
                at = Some(address);
                Vec::new()
            }
            None if one.contains(' ') && !one.starts_with(['/', '~', '.']) => self::words(one)?,
            None => run,
        };
    }
    let name = name.unwrap_or_default();
    let cannot = if cannot.is_empty() { spoken(&speaks) } else { cannot };
    match at {
        Some(address) => Some(made(&name, Runs::Address(address), headers, cannot, &speaks)),
        None if run.is_empty() => None,
        None => {
            // `env NAME=value` before the program gives it variables, too.
            let mut run = run.into_iter().peekable();
            if run.next_if(|word| word == "env").is_some() {
                while let Some(value) = run.next_if(|word| variable(word).is_some()) {
                    variables.extend(variable(&value));
                }
            }
            let run: Vec<String> = run.collect();
            (!run.is_empty()).then(|| made(&name, Runs::Command(run), variables, cannot, &speaks))
        }
    }
}

/// The words of one command, as a shell splits them, but for `~` and
/// `$NAME`, which stay. None where a quote does not end, or where it is more
/// than one command.
pub fn words(line: &str) -> Option<Vec<String>> {
    let mut lines = commands(line)?.into_iter();
    lines.next().filter(|_| lines.next().is_none())
}

/// `words` as one line, which `words` splits into the same.
pub fn line(words: &[String]) -> String {
    let quoted = |word: &String| {
        let plain = !word.is_empty() && !word.contains(|c: char| c.is_whitespace() || "'\"\\".contains(c)) && !word.starts_with('#') && !word.ends_with(';') && !BETWEEN.contains(&word.as_str());
        match word {
            word if plain => word.clone(),
            word if !word.contains('\'') => format!("'{word}'"),
            word => format!("\"{}\"", word.replace('\\', "\\\\").replace('"', "\\\"")),
        }
    };
    words.iter().map(quoted).collect::<Vec<_>>().join(" ")
}

/// What stands between two commands on a line.
const BETWEEN: [&str; 5] = ["&&", "||", "|", "&", ";"];

/// The commands of `text`, each by its words: a line each, unless a `\` at
/// its end lets it go on, with the `$` or `%` a page puts before it left out.
fn commands(text: &str) -> Option<Vec<Vec<String>>> {
    let (mut all, mut words, mut word): (Vec<Vec<String>>, Vec<String>, Option<String>) = (Vec::new(), Vec::new(), None);
    // Whether the word was written without quotes: only then may it end the
    // command.
    let mut plain = true;
    let mut chars = text.chars().peekable();
    loop {
        let c = chars.next();
        match c {
            None | Some(' ' | '\t' | '\r' | '\n') => {
                let mut ends = matches!(c, None | Some('\n'));
                if let Some(mut word) = word.take() {
                    if plain && BETWEEN.contains(&word.as_str()) {
                        ends = true;
                    } else {
                        if plain && word.ends_with(';') {
                            word.pop();
                            ends = true;
                        }
                        words.push(word);
                    }
                }
                plain = true;
                if ends && !words.is_empty() {
                    if words.len() > 1 && ["$", "%", ">", "❯"].contains(&words[0].as_str()) {
                        words.remove(0);
                    }
                    all.push(std::mem::take(&mut words));
                }
                if c.is_none() {
                    return Some(all);
                }
            }
            Some('#') if word.is_none() => while chars.next_if(|c| *c != '\n').is_some() {},
            // “<your token>”, as a page writes what is to be filled in: one
            // word, where a shell would see two.
            Some('<') => {
                let word = word.get_or_insert_default();
                word.push('<');
                let inside: String = chars.clone().take(60).take_while(|c| c.is_alphanumeric() || " _-.'’".contains(*c)).collect();
                let long = inside.chars().count();
                if chars.clone().nth(long) == Some('>') {
                    word.push_str(&inside);
                    chars.by_ref().take(long).for_each(drop);
                }
            }
            Some('\'') => {
                plain = false;
                let word = word.get_or_insert_default();
                loop {
                    match chars.next()? {
                        '\'' => break,
                        c => word.push(c),
                    }
                }
            }
            Some('"') => {
                plain = false;
                let word = word.get_or_insert_default();
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => match chars.next()? {
                            '\n' => {}
                            c @ ('$' | '`' | '"' | '\\') => word.push(c),
                            c => word.extend(['\\', c]),
                        },
                        c => word.push(c),
                    }
                }
            }
            Some('\\') => {
                chars.next_if_eq(&'\r');
                match chars.next() {
                    Some('\n') | None => {}
                    Some(c) => word.get_or_insert_default().push(c),
                }
            }
            Some(c) => word.get_or_insert_default().push(c),
        }
    }
}

/// `name` as a server's name can be: what else stands in it is a dash.
fn fitting(name: &str) -> String {
    let mut fit = String::new();
    for c in name.trim().chars() {
        match c {
            c if c.is_ascii_alphanumeric() || c == '_' => fit.push(c),
            _ if !fit.is_empty() && !fit.ends_with('-') => fit.push('-'),
            _ => {}
        }
    }
    cut(fit.trim_end_matches('-'), LONGEST_NAME).to_owned()
}

/// A name for a server whose text has none.
fn name_of(runs: &Runs) -> String {
    let name = match runs {
        Runs::Address(address) => name_of_host(address),
        Runs::Command(words) => name_of_command(words),
    };
    if name.is_empty() { "server".into() } else { name }
}

/// `mcp.linear.app` as `linear`.
fn name_of_host(address: &str) -> String {
    let host = host(address).unwrap_or_default();
    let host = host.rsplit_once(':').filter(|(_, port)| port.bytes().all(|c| c.is_ascii_digit())).map_or(host, |(host, _)| host);
    if host == "localhost" || host.starts_with("127.") || host == "[::1]" {
        return "localhost".into();
    }
    if host.bytes().all(|c| c.is_ascii_digit() || c == b'.') {
        return fitting(host);
    }
    let mut parts: Vec<&str> = host.split('.').collect();
    let ending = parts.pop().filter(|_| !parts.is_empty()).unwrap_or(host);
    if parts.is_empty() {
        return fitting(ending);
    }
    // An ending of two, as `co.uk`.
    if ending.len() == 2 && parts.len() > 1 && ["co", "com", "net", "org", "gov", "edu", "ac"].contains(&parts[parts.len() - 1]) {
        parts.pop();
    }
    let said: Vec<&str> = parts.iter().copied().filter(|part| !["mcp", "api", "www"].contains(part)).collect();
    fitting(&if said.is_empty() { parts } else { said }.join("-"))
}

/// The package a command brings, the script it runs or its program, as one
/// would call the server: `npx -y @modelcontextprotocol/server-github` is
/// `github`.
fn name_of_command(words: &[String]) -> String {
    let plain = words.iter().map(|word| word.split("==").next().unwrap_or(word).to_owned()).collect();
    let shown = Server::new("", Runs::Command(plain)).shown();
    let package = shown.split_once(' ').and_then(|(_, package)| short(package));
    // A program that only passes on what stands at an address.
    if let Some(address) = words.iter().find(|word| host(word).is_some())
        && package.as_deref().is_none_or(|package| ["remote", "proxy", "supergateway"].contains(&package))
    {
        return name_of_host(address);
    }
    let module = || words.windows(2).find(|pair| pair[0] == "-m").and_then(|pair| short(&pair[1]));
    let script = || words.iter().skip(1).rfind(|word| SCRIPTS.iter().any(|end| word.ends_with(end))).and_then(|word| short(word));
    let program = || words.first().and_then(|word| short(word.rsplit('/').next()?));
    script().or(package).or_else(module).or_else(program).unwrap_or_default()
}

/// The endings of scripts, which are no part of a name.
const SCRIPTS: [&str; 9] = [".js", ".mjs", ".cjs", ".ts", ".py", ".rb", ".php", ".sh", ".jar"];

/// A package, an image or the path of a script by its own word: without the
/// scope, the version, the ending, and what says no more than that it is a
/// server for MCP. The word before it where nothing is left; never the path.
fn short(path: &str) -> Option<String> {
    const NOTHING: [&str; 24] = ["", "mcp", "server", "index", "main", "app", "cli", "start", "run", "src", "dist", "build", "out", "lib", "bin", "home", "Users", "root", "tmp", "opt", "usr", "local", "share", "modelcontextprotocol"];
    let mut parts = path.trim_start_matches('@').split('/').rev().peekable();
    while let Some(part) = parts.next() {
        let part = part.trim_start_matches('@');
        let part = part.split(['@', ':', '=', '[']).next().unwrap_or_default();
        let mut name = SCRIPTS.iter().find_map(|end| part.strip_suffix(end)).unwrap_or(part);
        // A host is no name, nor is the folder of a person.
        if name.contains('.') || parts.peek().is_some_and(|above| ["home", "Users"].contains(above)) {
            continue;
        }
        while let Some(rest) = ["mcp-", "mcp_", "server-", "server_"].iter().find_map(|start| name.strip_prefix(start)).or_else(|| ["-mcp", "_mcp", "-server", "_server"].iter().find_map(|end| name.strip_suffix(end))) {
            name = rest;
        }
        let name = fitting(name);
        if !NOTHING.contains(&name.as_str()) {
            return Some(name);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The one server `text` says: its name, what it runs, its variables or
    /// headers.
    fn one(text: &str) -> (String, Runs, Vec<(String, String)>) {
        let read = read(text).unwrap_or_else(|why| panic!("{why}\n{text}"));
        assert_eq!(read.len(), 1, "{text}");
        let Pasted { server, .. } = read.into_iter().next().unwrap();
        (server.name, server.runs, server.values)
    }

    fn command(words: &str) -> Runs {
        Runs::Command(words.split(' ').map(str::to_owned).collect())
    }

    fn values(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
    }

    #[test]
    fn reads_every_form() {
        let at = |address: &str| Runs::Address(address.to_owned());
        let github = || command("npx -y @modelcontextprotocol/server-github");
        let token = || values(&[("GITHUB_TOKEN", "ghp_1234567890ab")]);
        for (text, name, runs, given) in [
            // An address, as it is or as a page has it.
            ("https://mcp.linear.app/mcp", "linear", at("https://mcp.linear.app/mcp"), values(&[])),
            ("\u{feff} <https://mcp.linear.app/mcp>\n", "linear", at("https://mcp.linear.app/mcp"), values(&[])),
            ("`https://tools.example.co.uk/mcp?a=1&b=2`", "tools-example", at("https://tools.example.co.uk/mcp?a=1&b=2"), values(&[])),
            ("mcp.linear.app/mcp", "linear", at("https://mcp.linear.app/mcp"), values(&[])),
            ("localhost:3000/mcp", "localhost", at("http://localhost:3000/mcp"), values(&[])),
            // A command, with its variables before it, over several lines.
            ("npx -y @modelcontextprotocol/server-github", "github", github(), values(&[])),
            ("$ GITHUB_TOKEN=ghp_1234567890ab npx -y \\\n  @modelcontextprotocol/server-github", "github", github(), token()),
            ("export GITHUB_TOKEN=\"ghp_1234567890ab\"\nnpx -y @modelcontextprotocol/server-github", "github", github(), token()),
            ("~/bin/memory-server --file '~/my notes.json' $KEY", "memory", Runs::Command(["~/bin/memory-server", "--file", "~/my notes.json", "$KEY"].map(str::to_owned).to_vec()), values(&[])),
            // The line that adds it to an agent.
            ("claude mcp add --transport http linear https://mcp.linear.app/mcp", "linear", at("https://mcp.linear.app/mcp"), values(&[])),
            ("claude mcp add --transport http tracker https://tracker.example.com/mcp \\\n  --header \"Authorization: Bearer abc123\" --header 'X-Team: 7'", "tracker", at("https://tracker.example.com/mcp"), values(&[("Authorization", "Bearer abc123"), ("X-Team", "7")])),
            ("claude mcp add -e GITHUB_TOKEN=ghp_1234567890ab hub -s user -- npx -y @modelcontextprotocol/server-github", "hub", github(), token()),
            ("claude mcp add github npx -- -y @modelcontextprotocol/server-github", "github", github(), values(&[])),
            ("claude mcp add files npx some-files -s /srv --scope user", "files", command("npx some-files -s /srv"), values(&[])),
            (r#"claude mcp add-json weather '{"type":"http","url":"https://weather.example/mcp","headers":{"X-Key":"k1"}}'"#, "weather", at("https://weather.example/mcp"), values(&[("X-Key", "k1")])),
            ("codex mcp add github --env GITHUB_TOKEN=ghp_1234567890ab -- npx -y @modelcontextprotocol/server-github", "github", github(), token()),
            ("codex mcp add tracker --url https://tracker.example.com/mcp --bearer-token-env-var TRACKER_TOKEN", "tracker", at("https://tracker.example.com/mcp"), values(&[("Authorization", "Bearer ${TRACKER_TOKEN}")])),
            ("gemini mcp add --scope user --trust -e GITHUB_TOKEN=ghp_1234567890ab github npx -y @modelcontextprotocol/server-github", "github", github(), token()),
            ("pi mcp add linear https://mcp.linear.app/mcp", "linear", at("https://mcp.linear.app/mcp"), values(&[])),
            ("agy mcp add github --env=GITHUB_TOKEN=ghp_1234567890ab -- npx -y @modelcontextprotocol/server-github", "github", github(), token()),
            ("droid mcp add github \"npx -y @modelcontextprotocol/server-github\"", "github", github(), values(&[])),
            // An agent's settings: with comments, a comma after the last, a
            // byte-order mark, variables of the environment.
            ("\u{feff}```json\n// .mcp.json\n{\n  \"mcpServers\": {\n    /* the token is in the shell */\n    \"github\": {\n      \"command\": \"npx\",\n      \"args\": [\"-y\", \"@modelcontextprotocol/server-github\",],\n      \"env\": { \"GITHUB_TOKEN\": \"$GITHUB_TOKEN\", \"PORT\": 3000, },\n    },\n  },\n}\n```", "github", github(), values(&[("GITHUB_TOKEN", "$GITHUB_TOKEN"), ("PORT", "3000")])),
            // Only a part of them, as it is copied out of a page.
            ("\"github\": {\n  \"command\": \"npx\",\n  \"args\": [\"-y\", \"@modelcontextprotocol/server-github\"]\n},", "github", github(), values(&[])),
            ("\"mcpServers\": {\"github\": {\"command\": \"npx\", \"args\": [\"-y\", \"@modelcontextprotocol/server-github\"]}}}", "github", github(), values(&[])),
            ("{\"mcpServers\": {\"github\": { // not the end: }\n  \"command\": \"npx\", /* nor ] */\n  \"args\": [\"-y\", \"@modelcontextprotocol/server-github\",", "github", github(), values(&[])),
            ("{“url”: “https://mcp.linear.app/mcp”}", "linear", at("https://mcp.linear.app/mcp"), values(&[])),
            // Those of other programs.
            (r#"{"mcp":{"hub":{"type":"local","command":["npx","-y","@modelcontextprotocol/server-github"],"environment":{"GITHUB_TOKEN":"{env:GH}"}}}}"#, "hub", github(), values(&[("GITHUB_TOKEN", "${GH}")])),
            (r#"{"servers":{"hub":{"type":"stdio","command":"npx","args":["-y","@modelcontextprotocol/server-github"],"env":{"GITHUB_TOKEN":"${env:GH}"}}},"inputs":[]}"#, "hub", github(), values(&[("GITHUB_TOKEN", "${GH}")])),
            (r#"{"mcpServers":{"linear":{"serverUrl":"https://mcp.linear.app/mcp"}}}"#, "linear", at("https://mcp.linear.app/mcp"), values(&[])),
            (r#"{"command":"cmd","args":["/c","npx","-y","@modelcontextprotocol/server-github"]}"#, "github", github(), values(&[])),
            // TOML, as Codex has it.
            ("# ~/.codex/config.toml\n[mcp_servers.\"git hub\"]\ncommand = \"npx\"\nargs = [\n  \"-y\", # yes\n  '@modelcontextprotocol/server-github',\n]\nstartup_timeout_sec = 20\n\n[mcp_servers.\"git hub\".env]\nGITHUB_TOKEN = \"ghp_1234567890ab\"\n", "git-hub", github(), token()),
            ("[mcp_servers.tracker]\nurl = \"https://tracker.example.com/mcp\"\nbearer_token_env_var = \"TRACKER_TOKEN\"\nhttp_headers = { \"X-Team\" = \"7\" }", "tracker", at("https://tracker.example.com/mcp"), values(&[("X-Team", "7"), ("Authorization", "Bearer ${TRACKER_TOKEN}")])),
        ] {
            assert_eq!(one(text), (name.to_owned(), runs, given), "{text}");
        }

        // Three servers of one block, all of them, in its order.
        let block = r#"{"mcpServers":{"one":{"command":"one"},"two":{"url":"https://two.example/mcp"},"three":{"command":"npx","args":["three"]}}}"#;
        assert_eq!(read(block).unwrap().iter().map(|pasted| pasted.server.name.as_str()).collect::<Vec<_>>(), ["one", "two", "three"]);
        let lines = "npm install -g one\nclaude mcp add one -- one # the first\nclaude mcp add -t http two https://two.example/mcp && echo done";
        assert_eq!(read(lines).unwrap().iter().map(|pasted| pasted.server.name.as_str()).collect::<Vec<_>>(), ["one", "two"]);
        // None is left out without a word.
        assert_eq!(read(&block.replace("\"command\":\"one\"", "\"off\":true")).unwrap_err(), "Moonship cannot read “one” in this: it has no command and no address.");

        // What is no server.
        for text in ["", "  ", "Add this server to your settings.", "Use the Linear server", "{\"theme\": \"dark\"}", "claude mcp add linear", "cd here\nnpm install", "echo 'open", "{\"mcpServers\": {\"a\": }}", "[mcp_servers.a\nurl = 1", "https:", "--flag", "@playwright/mcp"] {
            assert_eq!(read(text).unwrap_err(), NOT_UNDERSTOOD, "{text}");
        }
        assert_eq!(read("wss://a.example/mcp").unwrap_err(), "An address begins with https://, or with http://, and names a host.");
    }

    #[test]
    fn a_value_that_only_says_one_belongs_there_is_missing() {
        let missing = |text: &str| {
            let read = read(text).unwrap();
            (read[0].missing.clone(), read[0].server.values.clone())
        };
        let (asked, given) = missing(r#"{"a":{"command":"a","env":{"A_KEY":"<your token>","B":"YOUR_API_KEY","C":"${input:key}","D":"","E":"ghp_xxxxxxxxxxxx","F":"F","G":"1","H":"$H","I":"[1]","J":"sk-..."}}}"#);
        assert_eq!(asked, ["A_KEY", "B", "C", "D", "E", "F", "J"]);
        assert!(given.iter().all(|(name, value)| value.is_empty() == asked.contains(name)), "{given:?}");
        // The word before a header's token stays: it is part of the value.
        assert_eq!(missing("claude mcp add -t http a https://a.example --header 'Authorization: Bearer YOUR_KEY'"), (vec!["Authorization".to_owned()], values(&[("Authorization", "Bearer ")])));
        // Also where nothing stands between its brackets, and what follows is
        // read as ever.
        for value in ["YOUR_KEY", "<your key>", "<>", "'<>'"] {
            let text = format!("claude mcp add --env AIRTABLE_API_KEY={value} airtable -- npx -y airtable-mcp-server");
            assert_eq!(missing(&text), (vec!["AIRTABLE_API_KEY".to_owned()], values(&[("AIRTABLE_API_KEY", "")])), "{text}");
            assert_eq!(read(&text).unwrap()[0].server.runs, command("npx -y airtable-mcp-server"), "{text}");
        }
    }

    /// As the page of mcp-remote writes it: its program fills the name in
    /// itself, so the word stays and the value is asked for once, by its
    /// variable.
    #[test]
    fn a_command_that_names_its_own_variable_stays_as_it_is() {
        let command = ["npx", "mcp-remote", "https://remote.example/sse", "--header", "Authorization:${AUTH_HEADER}"].map(str::to_owned).to_vec();
        for text in [r#"{"mcpServers": {"hub": {"command": "npx", "args": ["mcp-remote", "https://remote.example/sse", "--header", "Authorization:${AUTH_HEADER}"], "env": {"AUTH_HEADER": "Bearer <auth-token>"}}}}"#, "claude mcp add hub -e 'AUTH_HEADER=Bearer <auth-token>' -- npx mcp-remote https://remote.example/sse --header 'Authorization:${AUTH_HEADER}'", "[mcp_servers.hub]\ncommand = \"npx\"\nargs = [\"mcp-remote\", \"https://remote.example/sse\", \"--header\", \"Authorization:${AUTH_HEADER}\"]\nenv = { AUTH_HEADER = \"Bearer <auth-token>\" }"] {
            let read = &read(text).unwrap()[0];
            assert_eq!(read.server.runs, Runs::Command(command.clone()), "{text}");
            assert_eq!((read.missing.as_slice(), &read.server.values), (&["AUTH_HEADER".to_owned()][..], &values(&[("AUTH_HEADER", "Bearer ")])), "{text}");
            assert_eq!(read.objection(), None, "{text}");
        }
        assert_eq!(super::words(&line(&command)), Some(command));
    }

    #[test]
    fn what_the_list_cannot_keep_is_said() {
        let objection = |text: &str| read(text).unwrap()[0].objection();
        assert_eq!(objection("claude mcp add --transport sse a https://a.example/events").as_deref(), Some(OLD_ADDRESS));
        assert_eq!(objection("https://a.example/sse").as_deref(), Some(OLD_ADDRESS));
        assert_eq!(objection(r#"{"a":{"type":"http","url":"https://a.example/sse"}}"#), None);
        assert_eq!(objection(r#"{"a":{"url":"wss://a.example"}}"#).unwrap(), "Cannot be added: it speaks WebSocket, which not every agent does.");
        assert_eq!(objection(r#"{"a":{"command":"a","cwd":"/srv/a"}}"#).unwrap(), "Cannot be added: it starts in a folder of its own, and not every agent can start it there.");
        assert_eq!(objection(r#"{"a":{"url":"https://a.example","headersHelper":"key"}}"#).unwrap(), "Cannot be added: its headers come from a command, and not every agent takes them from one.");
        assert_eq!(objection("npx -y mcp-remote https://a.example/sse"), None);
    }

    #[test]
    fn a_path_is_never_a_name() {
        for (text, name) in [("node /Users/someone/github-mcp/dist/index.js", "github"), ("node /home/someone/index.js", "node"), ("/opt/tools/bin/serve --stdio", "serve"), ("./server", "server"), ("uv --directory /srv/weather run weather.py", "weather"), ("python3 -m mcp_server_git --repository ~/work", "git"), ("npx -y @playwright/mcp@latest", "playwright"), ("npx -y @upstash/context7-mcp@1.0.2", "context7"), ("uvx mcp-server-time==2.1", "time"), ("docker run -i --rm -e TOKEN ghcr.io/github/github-mcp-server:latest", "github"), ("npx -y mcp-remote https://mcp.linear.app/mcp", "linear"), ("https://docs.mcp.cloudflare.com/mcp", "docs-cloudflare"), ("https://10.0.0.5:8080/mcp", "10-0-0-5"), (r#"{"mcpServers":{"github.com/upstash/context7-mcp":{"command":"npx","args":["context7"]}}}"#, "context7"), (r#"{"mcpServers":{"My notes (home)":{"command":"notes"}}}"#, "My-notes-home"), (r#"{"mcpServers":{"/srv/tool":{"command":"/srv/tool/run"}}}"#, "tool")] {
            let named = one(text).0;
            assert_eq!(named, name, "{text}");
            assert_eq!(crate::mcp_list::check_name(&named), Ok(()), "{text}");
        }
        // One that is Moonship's own is proposed all the same, and refused in
        // words where it stands.
        assert_eq!(one(r#"{"mcpServers":{"moonship":{"command":"moonship","args":["mcp"]}}}"#).0, "moonship");
    }

    #[test]
    fn a_line_and_its_words_are_the_same() {
        for words in [&["npx", "-y", "a"][..], &["a b", "", "it's", "say \"it's\"", "#1", ";", "a;", "$KEY", "~/x", "back\\slash", "&&", "|"], &["-"]] {
            let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
            assert_eq!(super::words(&line(&words)), Some(words));
        }
        assert_eq!(line(&["npx".into(), "$KEY".into(), "~/my notes".into()]), "npx $KEY '~/my notes'");
        assert_eq!(super::words("a && b"), None);
        assert_eq!(super::words("a 'b"), None);
    }
}
